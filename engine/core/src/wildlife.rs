use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockPosition, DenseSection, Player, SoundCue, SurfaceBiome, TerrainSurface,
    WORLD_DAY_TICKS, World, WorldSound,
    content::{
        COARSE_DIRT, FluidKind, GRASS, Item, is_leaves, is_plant, is_solid, vertical_bounds,
    },
    player::aim_at_shape,
    terrain::hash,
};

const MOVE_INTERVAL: u64 = 10;
const NEARBY: [[i32; 2]; 9] = [
    [0, 0],
    [1, 0],
    [0, 1],
    [-1, 0],
    [0, -1],
    [1, 1],
    [-1, 1],
    [-1, -1],
    [1, -1],
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnimalSound {
    Ambient,
    Step,
    Hurt,
    Death,
    Milk,
    Shear,
    Egg,
    Flop,
}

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
    motion: Option<AnimalMove>,
    #[serde(default)]
    beached: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    herd: Option<BlockPosition>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct AnimalMove {
    from: BlockPosition,
    direction: u8,
    tick: u64,
    from_floor: u8,
    to_floor: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct AnimalPose {
    pub feet: [f32; 3],
    pub heading: f32,
    pub stride: f32,
    pub beached: bool,
}

impl Animal {
    pub fn pose(self, tick: u64, fraction: f32) -> AnimalPose {
        use std::f32::consts::{FRAC_PI_2, PI};
        let point = |position: BlockPosition, floor| {
            let [x, y, z] = position.0.map(|value| value as f32);
            [x + 0.5, y - f32::from(floor) / 16.0, z + 0.5]
        };
        let mut pose = AnimalPose {
            feet: point(
                self.position,
                self.motion.map_or(0, |motion| motion.to_floor),
            ),
            heading: -f32::from(self.direction) * FRAC_PI_2,
            stride: 0.0,
            beached: self.beached,
        };
        if let Some(motion) = self.motion {
            let progress = ((tick.saturating_sub(motion.tick) as f32 + fraction)
                / MOVE_INTERVAL as f32)
                .clamp(0.0, 1.0);
            let from = point(motion.from, motion.from_floor);
            let to = pose.feet;
            let ascent = self.position.0[1] - motion.from.0[1];
            let vertical = if self.kind == AnimalKind::Fish || ascent == 0 {
                progress
            } else if ascent > 0 {
                (progress * 2.0).min(1.0)
            } else {
                (progress * 2.0 - 1.0).max(0.0)
            };
            pose.feet = std::array::from_fn(|axis| {
                let part = if axis == 1 { vertical } else { progress };
                from[axis] + (to[axis] - from[axis]) * part
            });
            let turn =
                (i16::from(self.direction) - i16::from(motion.direction) + 2).rem_euclid(4) - 2;
            pose.heading = -(f32::from(motion.direction)
                + f32::from(turn) * (progress * 2.5).min(1.0))
                * FRAC_PI_2;
            pose.stride = if progress < 1.0 {
                (progress * PI).sin()
            } else {
                0.0
            };
        }
        pose
    }

    pub fn center_at(self, tick: u64) -> [f32; 3] {
        let [x, y, z] = self.pose(tick, 0.0).feet;
        [x, y + self.kind.height() * 0.45 * self.scale(), z]
    }

    pub fn scale(self) -> f32 {
        if self.young() { 0.65 } else { 1.0 }
    }

    pub fn shorn(self, tick: u64) -> bool {
        self.kind == AnimalKind::Sheep && tick < self.product_at
    }

    pub(crate) fn sound(self, tick: u64, event: AnimalSound) -> WorldSound {
        WorldSound {
            position: BlockPosition(self.pose(tick, 0.0).feet.map(|value| value.floor() as i32)),
            cue: SoundCue::Animal(self.kind, event),
        }
    }

    pub fn young(self) -> bool {
        self.age < WORLD_DAY_TICKS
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    recovery: Vec<WildRecovery>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct WildRecovery {
    anchor: BlockPosition,
    kind: AnimalKind,
    missing: u8,
    next_tick: u64,
}

impl Wildlife {
    pub(crate) fn animals(&self) -> &[Animal] {
        &self.animals
    }

    pub(crate) fn valid(&self) -> bool {
        let ids: BTreeSet<_> = self.animals.iter().map(|animal| animal.id).collect();
        ids.len() == self.animals.len()
            && self
                .recovery
                .iter()
                .map(|entry| entry.anchor)
                .collect::<BTreeSet<_>>()
                .len()
                == self.recovery.len()
            && self
                .recovery
                .iter()
                .all(|entry| (1..=5).contains(&entry.missing))
            && self.animals.iter().all(|animal| {
                animal.id <= self.sequence
                    && animal.direction < 4
                    && (1..=animal.kind.health()).contains(&animal.health)
                    && animal.motion.is_none_or(|motion| {
                        motion.direction < 4
                            && motion.from_floor <= 16
                            && motion.to_floor <= 16
                            && horizontal_distance(
                                motion.from,
                                [animal.position.0[0], animal.position.0[2]],
                            ) <= 1
                            && motion.from.0[1].abs_diff(animal.position.0[1]) <= 1
                    })
            })
    }

    fn spawn(
        &mut self,
        kind: AnimalKind,
        position: BlockPosition,
        now: u64,
        young: bool,
    ) -> &mut Animal {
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
            motion: None,
            beached: false,
            herd: None,
        });
        self.animals.last_mut().unwrap()
    }

    fn survey(
        &mut self,
        seed: u64,
        tick: u64,
        [x, z]: [i32; 2],
        world: &World<DenseSection>,
        surface_at: &impl Fn(i32, i32) -> Option<TerrainSurface>,
        occupied: &mut BTreeSet<BlockPosition>,
    ) {
        for cell_x in x.div_euclid(16) - 2..=x.div_euclid(16) + 2 {
            for cell_z in z.div_euclid(16) - 2..=z.div_euclid(16) + 2 {
                let cell = [cell_x, cell_z];
                if self.surveyed.contains(&cell) {
                    continue;
                }
                let roll = hash(seed ^ 0x61fa, cell_x, cell_z);
                let habitat_roll = (roll >> 24) % 100;
                let try_fish = hash(seed ^ 0x20ef, cell_x, cell_z).is_multiple_of(2);
                if habitat_roll >= 10 && !try_fish {
                    self.surveyed.insert(cell);
                    continue;
                }
                let mut land = None;
                let mut fish = None;
                let mut ready = true;
                for offset in 0..8 {
                    let x = cell_x * 16 + (roll.wrapping_add(offset * 5) % 16) as i32;
                    let z = cell_z * 16 + (((roll >> 8) + offset * 3) % 16) as i32;
                    let Some(surface) = surface_at(x, z) else {
                        continue;
                    };
                    let at = BlockPosition([x, surface.height + 1, z]);
                    if [-1, 0, 1].into_iter().any(|dy| {
                        at.checked_offset([0, dy, 0])
                            .and_then(|spot| world.block(spot))
                            .is_none()
                    }) {
                        ready = false;
                        break;
                    }
                    if try_fish && surface.wet && valid_spawn(world, at, AnimalKind::Fish) {
                        fish.get_or_insert(at);
                    } else if !surface.wet
                        && let Some((kind, count)) = land_group(surface.biome, habitat_roll, roll)
                        && valid_spawn(world, at, kind)
                    {
                        land.get_or_insert((kind, at, count));
                    }
                }
                if !ready {
                    continue;
                }
                self.surveyed.insert(cell);
                let fish = fish.map(|at| (AnimalKind::Fish, at, 1 + ((roll >> 32) % 5) as usize));
                for (kind, anchor, count) in land.into_iter().chain(fish) {
                    for at in spawn_sites(world, surface_at, anchor, kind)
                        .filter(|at| occupied.insert(*at))
                        .take(count)
                    {
                        self.spawn(kind, at, tick, false).herd = Some(anchor);
                    }
                }
            }
        }
    }

    fn replenish(
        &mut self,
        tick: u64,
        player: [i32; 2],
        world: &World<DenseSection>,
        surface_at: &impl Fn(i32, i32) -> Option<TerrainSurface>,
        occupied: &mut BTreeSet<BlockPosition>,
    ) {
        for index in 0..self.recovery.len() {
            let entry = self.recovery[index];
            if tick < entry.next_tick
                || !(22..=92).contains(&horizontal_distance(entry.anchor, player))
            {
                continue;
            }
            if let Some(at) = spawn_sites(world, surface_at, entry.anchor, entry.kind)
                .find(|&at| spawn_distance(at, player) && occupied.insert(at))
            {
                self.spawn(entry.kind, at, tick, false).herd = Some(entry.anchor);
                self.recovery[index].missing -= 1;
                self.recovery[index].next_tick = tick.saturating_add(WORLD_DAY_TICKS);
            }
        }
        self.recovery.retain(|entry| entry.missing > 0);
    }

    pub(crate) fn track(
        &mut self,
        seed: u64,
        tick: u64,
        player: Player,
        world: &World<DenseSection>,
        surface_at: impl Fn(i32, i32) -> Option<TerrainSurface>,
        sounds: &mut Vec<WorldSound>,
    ) -> Vec<BlockPosition> {
        if !tick.is_multiple_of(MOVE_INTERVAL) {
            return Vec::new();
        }
        let [x, _, z] = player.feet.map(|value| value.floor() as i32);
        let mut eggs = Vec::new();
        let mut occupied: BTreeSet<_> = self.animals.iter().map(|animal| animal.position).collect();
        if tick.is_multiple_of(20) {
            self.survey(seed, tick, [x, z], world, &surface_at, &mut occupied);
            self.replenish(tick, [x, z], world, &surface_at, &mut occupied);
        }
        for animal in &mut self.animals {
            if world.block(animal.position).is_none()
                || horizontal_distance(animal.position, [x, z]) > 64
            {
                continue;
            }
            animal.age = animal.age.saturating_add(MOVE_INTERVAL);
            let beat = (tick / MOVE_INTERVAL).wrapping_add(animal.id.wrapping_mul(17));
            animal.beached = animal.kind == AnimalKind::Fish
                && world.block(animal.position).and_then(FluidKind::at) != Some(FluidKind::Water);
            if animal.beached && beat.is_multiple_of(3) {
                sounds.push(animal.sound(tick, AnimalSound::Flop));
            } else if beat.is_multiple_of(29) {
                sounds.push(animal.sound(tick, AnimalSound::Ambient));
            }
            if animal.kind == AnimalKind::Chicken && !animal.young() && tick >= animal.product_at {
                eggs.push(animal.position);
                sounds.push(animal.sound(tick, AnimalSound::Egg));
                animal.product_at = tick.saturating_add(WORLD_DAY_TICKS / 8);
            }
            let [x, _, z] = animal.position.0;
            let next = hash(seed ^ tick ^ animal.id, x, z) % 9;
            let candidate =
                if let Some(&[dx, dz]) = [[1, 0], [0, 1], [-1, 0], [0, -1]].get(next as usize) {
                    [0, 1, -1]
                        .into_iter()
                        .filter_map(|dy| animal.position.checked_offset([dx, dy, dz]))
                        .find(|&at| {
                            horizontal_distance(at, [animal.home.0[0], animal.home.0[2]]) <= 10
                                && valid_home(world, at, animal.kind)
                        })
                } else if animal.kind == AnimalKind::Fish && matches!(next, 4 | 5) {
                    let dy = if next == 4 { -1 } else { 1 };
                    animal
                        .position
                        .checked_offset([0, dy, 0])
                        .filter(|&at| valid_home(world, at, animal.kind))
                } else {
                    None
                };
            if let Some(at) = candidate.filter(|&at| occupied.insert(at)) {
                if animal.kind != AnimalKind::Fish && beat.is_multiple_of(2) {
                    sounds.push(animal.sound(tick, AnimalSound::Step));
                }
                animal.motion = Some(AnimalMove {
                    from: animal.position,
                    direction: animal.direction,
                    tick,
                    from_floor: foot_drop(world, animal.position, animal.kind),
                    to_floor: foot_drop(world, at, animal.kind),
                });
                animal.position = at;
                if next < 4 {
                    animal.direction = next as u8;
                }
            }
        }
        eggs
    }

    pub(crate) fn target(
        &self,
        player: Player,
        world: &World<DenseSection>,
        tick: u64,
    ) -> Option<Animal> {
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
                let center = animal.center_at(tick);
                let offset: [f32; 3] = std::array::from_fn(|axis| center[axis] - eye[axis]);
                let depth: f32 = (0..3).map(|axis| offset[axis] * ray[axis]).sum();
                let miss: f32 = (0..3)
                    .map(|axis| (offset[axis] - ray[axis] * depth).powi(2))
                    .sum();
                (depth > 0.0
                    && depth < block_depth
                    && miss < (animal.kind.height() * 0.46 * animal.scale()).powi(2))
                .then_some((depth, *animal))
            })
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .map(|(_, animal)| animal)
    }

    pub(crate) fn strike(&mut self, id: u64, tick: u64) -> Option<Animal> {
        let index = self.animals.iter().position(|animal| animal.id == id)?;
        self.animals[index].health -= 1;
        if self.animals[index].health != 0 {
            return None;
        }
        let animal = self.animals.swap_remove(index);
        if let Some(anchor) = animal.herd {
            let days = if self.animals.iter().any(|alive| alive.herd == Some(anchor)) {
                2
            } else {
                3
            };
            let next_tick = tick.saturating_add(days * WORLD_DAY_TICKS);
            if let Some(entry) = self
                .recovery
                .iter_mut()
                .find(|entry| entry.anchor == anchor)
            {
                entry.missing += 1;
                entry.next_tick = next_tick;
            } else {
                self.recovery.push(WildRecovery {
                    anchor,
                    kind: animal.kind,
                    missing: 1,
                    next_tick,
                });
            }
        }
        Some(animal)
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

fn foot_drop(world: &World<DenseSection>, position: BlockPosition, kind: AnimalKind) -> u8 {
    if kind == AnimalKind::Fish {
        return 0;
    }
    position
        .checked_offset([0, -1, 0])
        .and_then(|at| world.block(at))
        .map_or(0, |state| ((1.0 - vertical_bounds(state)[1]) * 16.0) as u8)
}

fn horizontal_distance(at: BlockPosition, [x, z]: [i32; 2]) -> u32 {
    at.0[0].abs_diff(x).saturating_add(at.0[2].abs_diff(z))
}

fn spawn_distance(at: BlockPosition, [x, z]: [i32; 2]) -> bool {
    let dx = at.0[0].abs_diff(x);
    let dz = at.0[2].abs_diff(z);
    dx <= 64 && dz <= 64 && (24 * 24..=64 * 64).contains(&(dx * dx + dz * dz))
}

fn spawn_sites<'a>(
    world: &'a World<DenseSection>,
    surface_at: &'a impl Fn(i32, i32) -> Option<TerrainSurface>,
    anchor: BlockPosition,
    kind: AnimalKind,
) -> impl Iterator<Item = BlockPosition> + 'a {
    let [x, _, z] = anchor.0;
    let biome = surface_at(x, z).map(|surface| surface.biome);
    NEARBY.into_iter().filter_map(move |[dx, dz]| {
        let [cx, _, cz] = anchor.checked_offset([dx, 0, dz])?.0;
        if cx.div_euclid(16) != x.div_euclid(16) || cz.div_euclid(16) != z.div_euclid(16) {
            return None;
        }
        let surface = surface_at(cx, cz)?;
        if surface.wet != (kind == AnimalKind::Fish)
            || (kind != AnimalKind::Fish && Some(surface.biome) != biome)
        {
            return None;
        }
        let at = BlockPosition([cx, surface.height + 1, cz]);
        valid_spawn(world, at, kind).then_some(at)
    })
}

fn valid_spawn(world: &World<DenseSection>, at: BlockPosition, kind: AnimalKind) -> bool {
    if !valid_home(world, at, kind) {
        return false;
    }
    let block = |offset| at.checked_offset(offset).and_then(|spot| world.block(spot));
    if kind == AnimalKind::Fish {
        let water = |offset| block(offset).and_then(FluidKind::at) == Some(FluidKind::Water);
        water([0, 1, 0])
            && [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
                .into_iter()
                .any(water)
    } else {
        matches!(block([0, -1, 0]), Some(GRASS | COARSE_DIRT))
    }
}

fn valid_home(world: &World<DenseSection>, at: BlockPosition, kind: AnimalKind) -> bool {
    let Some(cell) = world.block(at) else {
        return false;
    };
    if kind == AnimalKind::Fish {
        return FluidKind::at(cell) == Some(FluidKind::Water);
    }
    (cell == AIR || is_plant(cell))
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

fn land_group(biome: SurfaceBiome, chance: u64, roll: u64) -> Option<(AnimalKind, usize)> {
    let threshold = match biome {
        SurfaceBiome::Snowfield | SurfaceBiome::Desert | SurfaceBiome::RockPeak => return None,
        SurfaceBiome::Scrub => 5,
        SurfaceBiome::Riverside => 8,
        _ => 10,
    };
    if chance >= threshold {
        return None;
    }
    if biome == SurfaceBiome::AlpineMeadow {
        return Some((AnimalKind::Sheep, 2 + ((roll >> 32) % 3) as usize));
    }
    let kind = match (roll >> 16) % 40 {
        0..12 => AnimalKind::Sheep,
        12..22 => AnimalKind::Pig,
        22..32 => AnimalKind::Chicken,
        _ => AnimalKind::Cow,
    };
    Some((kind, 4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wild_herds_replenish_one_at_a_time_away_from_the_player() {
        use crate::{BlockEdit, Landform, SectionPosition};
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let anchor = BlockPosition([7, 1, 7]);
        world
            .apply(&NEARBY.map(|[dx, dz]| BlockEdit {
                position: BlockPosition([7 + dx, 0, 7 + dz]),
                state: GRASS,
            }))
            .unwrap();
        let surface_at = |_, _| {
            Some(TerrainSurface {
                height: 0,
                wet: false,
                landform: Landform::Plain,
                biome: SurfaceBiome::Meadow,
            })
        };
        let mut wildlife = Wildlife::default();
        for x in 6..=8 {
            wildlife
                .spawn(AnimalKind::Chicken, BlockPosition([x, 1, 7]), 0, false)
                .herd = Some(anchor);
        }
        assert!(wildlife.strike(1, 0).is_some());
        assert_eq!(wildlife.recovery[0].next_tick, 2 * WORLD_DAY_TICKS);
        assert!(wildlife.strike(2, 0).is_some());
        assert!(wildlife.strike(3, 0).is_some());
        assert_eq!(wildlife.recovery[0].next_tick, 3 * WORLD_DAY_TICKS);
        let attempts = [
            (3 * WORLD_DAY_TICKS - 1, [32, 7], 0),
            (3 * WORLD_DAY_TICKS, [7, 7], 0),
            (3 * WORLD_DAY_TICKS, [90, 7], 0),
            (10 * WORLD_DAY_TICKS, [32, 7], 1),
            (10 * WORLD_DAY_TICKS, [32, 7], 1),
            (11 * WORLD_DAY_TICKS, [32, 7], 2),
            (12 * WORLD_DAY_TICKS, [32, 7], 3),
        ];
        for (tick, player, count) in attempts {
            let mut occupied = wildlife
                .animals
                .iter()
                .map(|animal| animal.position)
                .collect();
            wildlife.replenish(tick, player, &world, &surface_at, &mut occupied);
            assert_eq!(wildlife.animals.len(), count);
            assert_eq!(occupied.len(), count);
            assert!(wildlife.valid());
        }
        assert!(wildlife.recovery.is_empty());
    }

    #[test]
    fn fish_spawn_requires_water_above_and_a_water_neighbor() {
        use crate::{BlockEdit, SectionPosition};
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let at = BlockPosition([7, 1, 7]);
        for (offset, expected) in [([0, 0, 0], false), ([0, 1, 0], false), ([0, 0, 1], true)] {
            world
                .apply(&[BlockEdit {
                    position: at.checked_offset(offset).unwrap(),
                    state: FluidKind::Water.source(),
                }])
                .unwrap();
            assert_eq!(valid_spawn(&world, at, AnimalKind::Fish), expected);
        }
        world
            .apply(&[BlockEdit {
                position: at.checked_offset([0, 1, 0]).unwrap(),
                state: AIR,
            }])
            .unwrap();
        assert!(!valid_spawn(&world, at, AnimalKind::Fish));
    }

    #[test]
    fn wandering_animals_reserve_their_positions() {
        use crate::{BlockEdit, SectionPosition, content::GRASS};
        let section = SectionPosition::new([0, 0, 0]).unwrap();
        let mut world = World::new([section]);
        let edits: Vec<_> = (0..16)
            .flat_map(|x| {
                (0..16).map(move |z| BlockEdit {
                    position: BlockPosition([x, 0, z]),
                    state: GRASS,
                })
            })
            .collect();
        world.apply(&edits).unwrap();
        let player = crate::Game::courtyard().player();
        let mut wildlife = Wildlife::default();
        for x in 3..10 {
            wildlife.spawn(AnimalKind::Chicken, BlockPosition([x, 1, 7]), 0, false);
        }
        for tick in (0..600).step_by(MOVE_INTERVAL as usize) {
            wildlife.track(22, tick, player, &world, |_, _| None, &mut Vec::new());
            let positions: BTreeSet<_> = wildlife
                .animals
                .iter()
                .map(|animal| animal.position)
                .collect();
            assert_eq!(positions.len(), wildlife.animals.len());
        }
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
#[test]
fn a_stepping_cow_turns_and_passes_through_intermediate_positions() {
    let mut wildlife = Wildlife::default();
    let from = BlockPosition([0, 3, 0]);
    wildlife.spawn(AnimalKind::Cow, from, 20, false);
    let animal = &mut wildlife.animals[0];
    animal.position = BlockPosition([0, 4, 1]);
    animal.direction = 1;
    animal.motion = Some(AnimalMove {
        from,
        direction: 0,
        tick: 20,
        from_floor: 0,
        to_floor: 1,
    });
    assert_eq!(animal.pose(20, 0.0).feet, [0.5, 3.0, 0.5]);
    assert_eq!(animal.pose(25, 0.0).feet, [0.5, 3.9375, 1.0]);
    let end = animal.pose(30, 0.0);
    assert_eq!(end.feet, [0.5, 3.9375, 1.5]);
    assert_eq!(end.heading, -std::f32::consts::FRAC_PI_2);
    assert_eq!(end.stride, 0.0);
}
