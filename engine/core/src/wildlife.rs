use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockPosition, DenseSection, Player, SurfaceBiome, TerrainSurface, WORLD_DAY_TICKS, World,
    content::{FluidKind, Item, is_leaves, is_plant, is_solid},
    player::aim_at_shape,
    terrain::hash,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimalKind {
    Cow,
    Sheep,
    Pig,
    Chicken,
    Fish,
}

impl AnimalKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cow => "Cow",
            Self::Sheep => "Sheep",
            Self::Pig => "Pig",
            Self::Chicken => "Chicken",
            Self::Fish => "Freshwater fish",
        }
    }

    pub(crate) fn meat(self) -> Item {
        match self {
            Self::Cow => Item::Beef,
            Self::Sheep => Item::Mutton,
            Self::Pig => Item::Pork,
            Self::Chicken => Item::RawChicken,
            Self::Fish => Item::Fish,
        }
    }

    pub(crate) fn feed(self) -> Option<Item> {
        match self {
            Self::Cow | Self::Sheep => Some(Item::Wheat),
            Self::Pig => Some(Item::Potato),
            Self::Chicken => Some(Item::Seeds),
            Self::Fish => None,
        }
    }

    fn health(self) -> u8 {
        match self {
            Self::Cow => 3,
            Self::Sheep | Self::Pig => 2,
            Self::Chicken | Self::Fish => 1,
        }
    }

    fn height(self) -> f32 {
        match self {
            Self::Cow => 1.35,
            Self::Sheep | Self::Pig => 1.10,
            Self::Chicken => 0.72,
            Self::Fish => 0.42,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Animal {
    pub id: u64,
    pub kind: AnimalKind,
    pub position: BlockPosition,
    pub direction: u8,
    pub age: u64,
    health: u8,
    home: BlockPosition,
    product_at: u64,
    fed_at: Option<u64>,
    #[serde(default)]
    paired: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pen: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lured_at: Option<u64>,
}

impl Animal {
    pub fn center(self) -> [f32; 3] {
        let [x, y, z] = self.position.0.map(|value| value as f32);
        [x + 0.5, y + self.kind.height() * 0.45, z + 0.5]
    }

    pub fn young(self) -> bool {
        self.age < WORLD_DAY_TICKS
    }

    pub fn pen(self) -> Option<BlockPosition> {
        self.pen
    }

    fn likes_bait(self, bait: crate::content::Stack) -> bool {
        match self.kind {
            AnimalKind::Cow | AnimalKind::Sheep => bait.item == Item::Wheat,
            AnimalKind::Chicken => bait
                .seed_line()
                .is_some_and(|line| line.crop == crate::CropKind::Wheat),
            _ => false,
        }
    }

    fn can_feed(self, now: u64) -> bool {
        !self.young()
            && self
                .fed_at
                .is_none_or(|tick| now.saturating_sub(tick) >= 1200)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Wildlife {
    animals: Vec<Animal>,
    surveyed: BTreeSet<[i32; 2]>,
    sequence: u64,
}

impl Wildlife {
    pub(crate) fn animals(&self) -> &[Animal] {
        &self.animals
    }

    pub(crate) fn valid(&self) -> bool {
        let ids: BTreeSet<_> = self.animals.iter().map(|animal| animal.id).collect();
        ids.len() == self.animals.len()
            && self.animals.iter().all(|animal| {
                animal.id <= self.sequence
                    && animal.direction < 4
                    && (1..=animal.kind.health()).contains(&animal.health)
            })
    }

    fn spawn(&mut self, kind: AnimalKind, position: BlockPosition, now: u64, young: bool) {
        self.sequence += 1;
        self.animals.push(Animal {
            id: self.sequence,
            kind,
            position,
            direction: (self.sequence % 4) as u8,
            age: if young { 0 } else { WORLD_DAY_TICKS },
            health: kind.health(),
            home: position,
            product_at: if kind == AnimalKind::Chicken {
                now.saturating_add(WORLD_DAY_TICKS / 8)
            } else {
                now
            },
            fed_at: None,
            paired: false,
            pen: None,
            lured_at: None,
        });
    }

    pub(crate) fn track(
        &mut self,
        seed: u64,
        tick: u64,
        player: Player,
        world: &World<DenseSection>,
        surface_at: impl Fn(i32, i32) -> Option<TerrainSurface>,
        bait: Option<crate::content::Stack>,
    ) -> Vec<BlockPosition> {
        let second = tick.is_multiple_of(20);
        let following_tick = tick.is_multiple_of(8) && bait.is_some();
        if !second && !following_tick {
            return Vec::new();
        }
        let [x, _, z] = player.feet.map(|value| value.floor() as i32);
        if second {
            self.survey(seed, tick, [x, z], world, surface_at);
        }
        let mut eggs = Vec::new();
        let mut pens = BTreeMap::new();
        let mut occupied =
            (following_tick || self.animals.iter().any(|animal| animal.pen.is_some())).then(|| {
                let mut cells = BTreeMap::<_, usize>::new();
                for animal in &self.animals {
                    *cells.entry(animal.position).or_default() += 1;
                }
                cells
            });
        let player_cell = BlockPosition(player.feet.map(|value| value.floor() as i32));
        for animal in &mut self.animals {
            if world.block(animal.position).is_none()
                || horizontal_distance(animal.position, [x, z]) > 64
            {
                continue;
            }
            if second {
                animal.age = animal.age.saturating_add(20);
                if animal.kind == AnimalKind::Chicken
                    && !animal.young()
                    && tick >= animal.product_at
                {
                    eggs.push(animal.position);
                    animal.product_at = tick.saturating_add(WORLD_DAY_TICKS / 8);
                }
            }
            let region = animal.pen.and_then(|gate| {
                let checks = pens.entry(gate).or_insert_with(|| pens_at(world, gate));
                if let Some(region) = checks.iter().find_map(|check| match check {
                    PenCheck::Enclosed(region) if region.contains(&animal.position) => Some(region),
                    _ => None,
                }) {
                    return Some(region);
                }
                if !checks
                    .iter()
                    .any(|check| matches!(check, PenCheck::Unloaded))
                {
                    animal.pen = None;
                }
                None
            });
            if region.is_none() && animal.pen.is_some() {
                // Preserve the home while adjacent streamed sections are absent.
                continue;
            }

            if bait.is_some_and(|stack| animal.likes_bait(stack))
                && horizontal_distance(animal.position, [x, z]) <= 8
                && animal.position.0[1].abs_diff(player_cell.0[1]) <= 4
            {
                if following_tick
                    && let Some((next, direction)) =
                        lead_step(world, *animal, player_cell, region, occupied.as_ref())
                {
                    record_step(occupied.as_mut(), animal.position, next);
                    animal.position = next;
                    animal.direction = direction;
                    animal.lured_at = Some(tick);
                }
                continue;
            }

            if !second {
                continue;
            }
            let [x, _, z] = animal.position.0;
            let next = hash(seed ^ tick ^ animal.id, x, z) % 7;
            let Some([dx, dz]) = [[1, 0], [0, 1], [-1, 0], [0, -1]]
                .get(next as usize)
                .copied()
            else {
                continue;
            };
            let candidate = [0, 1, -1]
                .into_iter()
                .filter_map(|dy| animal.position.checked_offset([dx, dy, dz]))
                .find(|&at| {
                    region.map_or_else(
                        || horizontal_distance(at, [animal.home.0[0], animal.home.0[2]]) <= 10,
                        |cells| {
                            cells.contains(&at)
                                && occupied
                                    .as_ref()
                                    .is_none_or(|counts| !counts.contains_key(&at))
                        },
                    ) && valid_home(world, at, animal.kind)
                });
            if let Some(at) = candidate {
                record_step(occupied.as_mut(), animal.position, at);
                animal.position = at;
                animal.direction = next as u8;
            }
        }
        eggs
    }

    fn survey(
        &mut self,
        seed: u64,
        tick: u64,
        [x, z]: [i32; 2],
        world: &World<DenseSection>,
        surface_at: impl Fn(i32, i32) -> Option<TerrainSurface>,
    ) {
        for cell_x in x.div_euclid(16) - 2..=x.div_euclid(16) + 2 {
            for cell_z in z.div_euclid(16) - 2..=z.div_euclid(16) + 2 {
                if self.surveyed.contains(&[cell_x, cell_z]) {
                    continue;
                }
                let roll = hash(seed ^ 0x61fa, cell_x, cell_z);
                let mut ready = false;
                let mut land = None;
                let mut fish = None;
                for offset in 0..8 {
                    let x = cell_x * 16 + (roll.wrapping_add(offset * 5) % 16) as i32;
                    let z = cell_z * 16 + (((roll >> 8) + offset * 3) % 16) as i32;
                    let Some(surface) = surface_at(x, z) else {
                        continue;
                    };
                    let at = BlockPosition([x, surface.height + 1, z]);
                    ready |= world.block(at).is_some();
                    if surface.wet && valid_home(world, at, AnimalKind::Fish) {
                        fish.get_or_insert(at);
                    } else if let Some(kind) = land_kind(surface.biome, roll)
                        && valid_home(world, at, kind)
                    {
                        land.get_or_insert((kind, at));
                    }
                }
                if ready {
                    self.surveyed.insert([cell_x, cell_z]);
                    if let Some((kind, at)) = land.filter(|_| roll.is_multiple_of(4)) {
                        self.spawn(kind, at, tick, false);
                        let mate = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
                            .into_iter()
                            .filter_map(|offset| at.checked_offset(offset))
                            .find(|&neighbor| valid_home(world, neighbor, kind));
                        if let Some(mate) = mate {
                            self.spawn(kind, mate, tick, false);
                        }
                    }
                    if let Some(at) = fish.filter(|_| !roll.is_multiple_of(3)) {
                        self.spawn(AnimalKind::Fish, at, tick, false);
                    }
                }
            }
        }
    }

    pub(crate) fn settle_pen(
        &mut self,
        world: &World<DenseSection>,
        gate: BlockPosition,
        tick: u64,
    ) -> bool {
        let mut led_inside = false;
        for check in pens_at(world, gate) {
            let PenCheck::Enclosed(cells) = check else {
                continue;
            };
            for animal in self.animals.iter_mut().filter(|animal| {
                animal.kind != AnimalKind::Fish && cells.contains(&animal.position)
            }) {
                animal.home = animal.position;
                animal.pen = Some(gate);
                led_inside |= animal
                    .lured_at
                    .is_some_and(|time| tick.saturating_sub(time) <= 200);
            }
        }
        led_inside
    }

    pub(crate) fn release_gate(&mut self, gate: BlockPosition) {
        for animal in self
            .animals
            .iter_mut()
            .filter(|animal| animal.pen == Some(gate))
        {
            animal.pen = None;
        }
    }

    pub(crate) fn target(&self, player: Player, world: &World<DenseSection>) -> Option<Animal> {
        let eye = player.eye();
        let ray = player.direction();
        let block_depth = player
            .aim(world, None)
            .and_then(|hit| {
                let local_eye = std::array::from_fn(|axis| eye[axis] - hit.block.0[axis] as f32);
                aim_at_shape(local_eye, ray, hit.selection[0], hit.selection[1])
                    .map(|(depth, _)| depth)
            })
            .unwrap_or(5.0)
            .min(5.0);
        self.animals
            .iter()
            .filter(|animal| world.block(animal.position).is_some())
            .filter_map(|animal| {
                let offset: [f32; 3] =
                    std::array::from_fn(|axis| animal.center()[axis] - eye[axis]);
                let depth: f32 = (0..3).map(|axis| offset[axis] * ray[axis]).sum();
                let miss: f32 = (0..3)
                    .map(|axis| (offset[axis] - ray[axis] * depth).powi(2))
                    .sum();
                (depth > 0.0 && depth < block_depth && miss < (animal.kind.height() * 0.46).powi(2))
                    .then_some((depth, *animal))
            })
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .map(|(_, animal)| animal)
    }

    pub(crate) fn strike(&mut self, id: u64) -> Option<Animal> {
        let index = self.animals.iter().position(|animal| animal.id == id)?;
        self.animals[index].health -= 1;
        (self.animals[index].health == 0).then(|| self.animals.swap_remove(index))
    }

    pub(crate) fn take_product(&mut self, id: u64, kind: AnimalKind, tick: u64) -> bool {
        let Some(animal) = self.animals.iter_mut().find(|animal| animal.id == id) else {
            return false;
        };
        if animal.kind != kind || animal.young() || tick < animal.product_at {
            return false;
        }
        animal.product_at = tick.saturating_add(WORLD_DAY_TICKS / 8);
        true
    }

    pub(crate) fn feed(&mut self, id: u64, now: u64) -> bool {
        let Some(index) = self
            .animals
            .iter()
            .position(|animal| animal.id == id && animal.can_feed(now))
        else {
            return false;
        };
        self.animals[index].fed_at = Some(now);
        self.animals[index].paired = false;
        let parent = self.animals[index];
        let [x, _, z] = parent.position.0;
        let mate = self.animals.iter_mut().find(|animal| {
            animal.id != id
                && animal.kind == parent.kind
                && !animal.paired
                && horizontal_distance(animal.position, [x, z]) <= 4
                && animal
                    .fed_at
                    .is_some_and(|tick| now.saturating_sub(tick) < 200)
        });
        if let Some(mate) = mate {
            mate.paired = true;
            self.animals[index].paired = true;
            self.spawn(parent.kind, parent.position, now, true);
        }
        true
    }
}

fn horizontal_distance(at: BlockPosition, [x, z]: [i32; 2]) -> u32 {
    at.0[0].abs_diff(x) + at.0[2].abs_diff(z)
}

fn valid_home(world: &World<DenseSection>, at: BlockPosition, kind: AnimalKind) -> bool {
    let Some(cell) = world.block(at) else {
        return false;
    };
    if kind == AnimalKind::Fish {
        return FluidKind::at(cell) == Some(FluidKind::Water);
    }
    (cell == AIR || is_plant(cell) || crate::fence::Gate::at(cell).is_some_and(|gate| gate.open))
        && FluidKind::at(cell).is_none()
        && at
            .checked_offset([0, -1, 0])
            .and_then(|below| world.block(below))
            .is_some_and(|ground| is_solid(ground) && !is_leaves(ground))
        && at
            .checked_offset([0, 1, 0])
            .and_then(|above| world.block(above))
            == Some(AIR)
}

enum PenCheck {
    Enclosed(BTreeSet<BlockPosition>),
    Open,
    Unloaded,
}

fn pens_at(world: &World<DenseSection>, gate: BlockPosition) -> [PenCheck; 2] {
    let Some(state) = world.block(gate) else {
        return [PenCheck::Unloaded, PenCheck::Unloaded];
    };
    let Some(closed) = crate::fence::Gate::at(state).filter(|gate| !gate.open) else {
        return [PenCheck::Open, PenCheck::Open];
    };
    let front = closed.normal();
    [front, front.map(|axis| -axis)].map(|offset| {
        gate.checked_offset(offset)
            .map_or(PenCheck::Open, |start| enclosed(world, start))
    })
}

fn enclosed(world: &World<DenseSection>, start: BlockPosition) -> PenCheck {
    const LIMIT: usize = 256;
    let mut cells = BTreeSet::new();
    let mut todo = VecDeque::from([start]);
    let mut has_fence = false;
    let mut unloaded = false;
    while let Some(at) = todo.pop_front() {
        let Some(state) = world.block(at) else {
            unloaded = true;
            continue;
        };
        if state == crate::content::WOOD_FENCE {
            has_fence = true;
            continue;
        }
        if let Some(gate) = crate::fence::Gate::at(state) {
            if gate.open {
                return PenCheck::Open;
            }
            continue;
        }
        let supported = at
            .checked_offset([0, -1, 0])
            .and_then(|floor| world.block(floor));
        let clear = at
            .checked_offset([0, 1, 0])
            .and_then(|head| world.block(head));
        if supported.is_none() || clear.is_none() {
            unloaded = true;
            continue;
        }
        if !matches!(clear, Some(AIR))
            || !supported.is_some_and(is_solid)
            || !(state == AIR || is_plant(state))
        {
            return PenCheck::Open;
        }
        if !cells.insert(at) {
            continue;
        }
        if cells.len() > LIMIT {
            return PenCheck::Open;
        }
        todo.extend(
            crate::fence::DIRECTIONS
                .into_iter()
                .filter_map(|offset| at.checked_offset(offset)),
        );
    }
    if unloaded {
        PenCheck::Unloaded
    } else if has_fence && !cells.is_empty() {
        PenCheck::Enclosed(cells)
    } else {
        PenCheck::Open
    }
}

fn record_step(
    occupied: Option<&mut BTreeMap<BlockPosition, usize>>,
    previous: BlockPosition,
    next: BlockPosition,
) {
    if let Some(cells) = occupied {
        if let std::collections::btree_map::Entry::Occupied(mut entry) = cells.entry(previous) {
            if *entry.get() == 1 {
                entry.remove();
            } else {
                *entry.get_mut() -= 1;
            }
        }
        *cells.entry(next).or_default() += 1;
    }
}

fn lead_step(
    world: &World<DenseSection>,
    animal: Animal,
    target: BlockPosition,
    region: Option<&BTreeSet<BlockPosition>>,
    occupied: Option<&BTreeMap<BlockPosition, usize>>,
) -> Option<(BlockPosition, u8)> {
    let [x, y, z] = target.0;
    let near = |at: BlockPosition| horizontal_distance(at, [x, z]) == 1 && at.0[1].abs_diff(y) <= 1;
    if near(animal.position) {
        return None;
    }
    let allowed = |at: BlockPosition| {
        at != target
            && valid_home(world, at, animal.kind)
            && region.is_none_or(|region| region.contains(&at))
            && occupied.is_none_or(|counts| !counts.contains_key(&at))
    };
    let mut visited = BTreeSet::from([animal.position]);
    let mut todo = VecDeque::new();
    for (direction, [dx, _, dz]) in crate::fence::DIRECTIONS.into_iter().enumerate() {
        let Some(next) = [0, 1, -1]
            .into_iter()
            .filter_map(|dy| animal.position.checked_offset([dx, dy, dz]))
            .find(|&at| allowed(at))
        else {
            continue;
        };
        if visited.insert(next) {
            todo.push_back((next, (next, direction as u8), 1));
        }
    }
    while let Some((at, first, depth)) = todo.pop_front() {
        if near(at) {
            return Some(first);
        }
        if depth >= 12 {
            continue;
        }
        for [dx, _, dz] in crate::fence::DIRECTIONS {
            if let Some(neighbor) = [0, 1, -1]
                .into_iter()
                .filter_map(|dy| at.checked_offset([dx, dy, dz]))
                .find(|&next| allowed(next))
                && visited.insert(neighbor)
            {
                todo.push_back((neighbor, first, depth + 1));
            }
        }
    }
    None
}

fn land_kind(biome: SurfaceBiome, roll: u64) -> Option<AnimalKind> {
    match biome {
        SurfaceBiome::Snowfield | SurfaceBiome::ColdForest | SurfaceBiome::AlpineMeadow => {
            Some(AnimalKind::Sheep)
        }
        SurfaceBiome::Desert | SurfaceBiome::RockPeak => None,
        _ => Some(
            [
                AnimalKind::Cow,
                AnimalKind::Sheep,
                AnimalKind::Pig,
                AnimalKind::Chicken,
            ][((roll >> 16) % 4) as usize],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheat_leads_the_same_animal_through_the_open_gate_before_settling() {
        use crate::{
            BlockEdit, Game,
            content::{DIRT, GATE_X, GATE_X_OPEN, Stack, WOOD_FENCE},
        };
        let gate = BlockPosition([6, 1, 4]);
        let mut world = World::new([gate.split().0]);
        let mut edits: Vec<_> = (0..16)
            .flat_map(|x| {
                (0..16).map(move |z| BlockEdit {
                    position: BlockPosition([x, 0, z]),
                    state: DIRT,
                })
            })
            .collect();
        for x in 4..=8 {
            for z in 4..=8 {
                let position = BlockPosition([x, 1, z]);
                if x == 4 || x == 8 || z == 4 || z == 8 {
                    edits.push(BlockEdit {
                        position,
                        state: if position == gate { GATE_X } else { WOOD_FENCE },
                    });
                }
            }
        }
        world.apply(&edits).unwrap();

        let mut wildlife = Wildlife::default();
        let start = BlockPosition([6, 1, 2]);
        wildlife.spawn(AnimalKind::Sheep, start, 0, false);
        let id = wildlife.animals()[0].id;
        let player = Player {
            feet: [6.5, 1.0, 7.5],
            ..Game::runtime_lab().player()
        };
        let wheat = Some(Stack::new(Item::Wheat, 1));
        for tick in [8, 16, 24, 32] {
            wildlife.track(1122, tick, player, &world, |_, _| None, wheat);
        }
        assert_eq!(wildlife.animals()[0].position, start);
        assert!(!wildlife.settle_pen(&world, gate, 32));

        world
            .apply(&[BlockEdit {
                position: gate,
                state: GATE_X_OPEN,
            }])
            .unwrap();
        wildlife.track(1122, 40, player, &world, |_, _| None, wheat);
        assert_eq!(wildlife.animals()[0].position, BlockPosition([6, 1, 3]));
        wildlife.track(1122, 48, player, &world, |_, _| None, None);
        assert_eq!(wildlife.animals()[0].position, BlockPosition([6, 1, 3]));
        for tick in [56, 64, 72] {
            wildlife.track(1122, tick, player, &world, |_, _| None, wheat);
        }
        let inside = BlockPosition([6, 1, 6]);
        assert_eq!(wildlife.animals()[0].position, inside);
        world
            .apply(&[BlockEdit {
                position: gate,
                state: GATE_X,
            }])
            .unwrap();
        assert!(wildlife.settle_pen(&world, gate, 72));
        let settled = wildlife.animals()[0];
        assert_eq!(settled.id, id);
        assert_eq!(settled.pen(), Some(gate));
        assert_eq!(settled.home, inside);

        let outside = Player {
            feet: [6.5, 1.0, 2.5],
            ..player
        };
        for tick in 73..=200 {
            wildlife.track(1122, tick, outside, &world, |_, _| None, wheat);
        }
        assert!(wildlife.animals()[0].position.0[2] >= 5);
        world
            .apply(&[BlockEdit {
                position: gate,
                state: GATE_X_OPEN,
            }])
            .unwrap();
        wildlife.release_gate(gate);
        for tick in 201..=260 {
            wildlife.track(1122, tick, outside, &world, |_, _| None, wheat);
        }
        assert_eq!(wildlife.animals()[0].pen(), None);
        assert!(wildlife.animals()[0].position.0[2] < 4);
    }

    #[test]
    fn only_wheat_seed_lures_chickens() {
        use crate::{CropKind, SeedLine, content::Stack};
        let mut wildlife = Wildlife::default();
        wildlife.spawn(AnimalKind::Chicken, BlockPosition([2, 1, 2]), 0, false);
        let chicken = wildlife.animals()[0];
        assert!(!chicken.likes_bait(Stack::seeds(SeedLine::standard(CropKind::Onion), 1)));
        assert!(chicken.likes_bait(Stack::seeds(SeedLine::standard(CropKind::Wheat), 1)));
    }

    #[test]
    fn adults_pair_once_and_products_require_a_cooldown() {
        let mut wildlife = Wildlife::default();
        for x in [0, 1, 2] {
            wildlife.spawn(AnimalKind::Cow, BlockPosition([x, 2, 0]), 20, false);
        }
        assert!(wildlife.feed(1, 20));
        assert!(wildlife.feed(2, 21));
        assert!(wildlife.feed(3, 22));
        assert_eq!(
            wildlife
                .animals()
                .iter()
                .filter(|animal| animal.young())
                .count(),
            1
        );
        assert!(!wildlife.feed(4, 23));
        assert!(wildlife.take_product(1, AnimalKind::Cow, 50));
        assert!(!wildlife.take_product(1, AnimalKind::Cow, 51));
        assert!(wildlife.take_product(1, AnimalKind::Cow, 50 + WORLD_DAY_TICKS / 8));
    }
}
