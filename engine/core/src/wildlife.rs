use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockPosition, DenseSection, Player, SoundCue, SurfaceBiome, TerrainSurface,
    WORLD_DAY_TICKS, World, WorldSound,
    content::{
        COARSE_DIRT, FluidKind, GRASS, Item, Stack, is_leaves, is_plant, is_solid, vertical_bounds,
    },
    player::aim_at_shape,
    terrain::hash,
};

const ROAM_TICKS_PER_BLOCK: f32 = 20.0;
const MIN_ROAM_RADIUS: i32 = 7;
const MAX_ROAM_RADIUS: i32 = 10;
const GRAZE_TICKS: u64 = 40;
const GRAZE_BITE_TICK: u64 = 9;
const ROAM_SEGMENT: f32 = 4.0;
const MAX_ROAM_SEGMENT: f32 = 5.0;
const MAX_ROUTE_CELLS: usize = 768;
const FOLLOW_TICKS: u8 = 8;
const STRIDE_BLEND_TICKS: f32 = 2.0;

fn legacy_move_ticks() -> u8 {
    10
}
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
    Graze,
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

    pub(crate) fn harvest(self, stone_age: bool) -> [Option<Stack>; 3] {
        let (meat, t0_count, cut) = match self {
            Self::Cow => (Item::Beef, 12, Some(Stack::new(Item::RawBeefSteak, 4))),
            Self::Sheep => (Item::Mutton, 4, Some(Stack::new(Item::BoneInMutton, 4))),
            Self::Pig => (Item::Pork, 12, None),
            Self::Chicken => (Item::RawChicken, 2, None),
            Self::Fish => (Item::Fish, 1, None),
        };
        let leather = match self {
            Self::Cow => 2,
            Self::Sheep | Self::Pig => 1,
            Self::Chicken | Self::Fish => 0,
        };
        [
            Some(Stack::new(meat, if stone_age { t0_count } else { 1 })),
            if stone_age { cut } else { None },
            (stone_age && leather > 0).then_some(Stack::new(Item::Leather, leather)),
        ]
    }

    pub(crate) fn carcass(self) -> Option<Item> {
        match self {
            Self::Cow => Some(Item::CowCarcass),
            Self::Sheep => Some(Item::SheepCarcass),
            Self::Pig => Some(Item::PigCarcass),
            Self::Chicken => Some(Item::ChickenCarcass),
            Self::Fish => None,
        }
    }

    pub(crate) fn from_carcass(item: Item) -> Option<Self> {
        [Self::Cow, Self::Sheep, Self::Pig, Self::Chicken]
            .into_iter()
            .find(|&kind| kind.carcass() == Some(item))
    }

    fn opening_bait(self, bait: Stack) -> bool {
        match self {
            Self::Cow | Self::Sheep => matches!(bait.item, Item::GrassFiber | Item::DryGrass),
            Self::Pig => matches!(
                bait.item,
                Item::Potato
                    | Item::Carrot
                    | Item::Apple
                    | Item::Strawberry
                    | Item::Cabbage
                    | Item::Tomato
                    | Item::Cucumber
                    | Item::Onion
                    | Item::Watermelon
            ),
            Self::Chicken => bait.item == Item::Seeds && bait.seed_line().is_some(),
            Self::Fish => false,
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub domesticated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    led_until: Option<u64>,
    fed_at: Option<u64>,
    #[serde(default)]
    paired: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pen: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lured_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    motion: Option<AnimalMove>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    roam_target: Option<BlockPosition>,
    #[serde(default)]
    roam_after: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grazing_since: Option<u64>,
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
    #[serde(default = "legacy_move_ticks")]
    duration: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from_heading: Option<i16>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    continues_stride: bool,
    from_floor: u8,
    to_floor: u8,
}

impl AnimalMove {
    fn end(self) -> u64 {
        self.tick.saturating_add(u64::from(self.duration))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AnimalPose {
    pub feet: [f32; 3],
    pub heading: f32,
    pub stride: f32,
    pub grazing: f32,
    pub beached: bool,
}

impl Animal {
    fn move_to(
        &mut self,
        world: &World<DenseSection>,
        at: BlockPosition,
        direction: u8,
        tick: u64,
        duration: u8,
    ) {
        let continues_stride = self.motion.is_some_and(|motion| motion.end() == tick);
        let from_heading = (self.pose(tick, 0.0).heading * 1_000.0).round() as i16;
        self.motion = Some(AnimalMove {
            from: self.position,
            direction: self.direction,
            tick,
            duration,
            from_heading: Some(from_heading),
            continues_stride,
            from_floor: foot_drop(world, self.position, self.kind),
            to_floor: foot_drop(world, at, self.kind),
        });
        self.position = at;
        self.direction = direction;
    }

    pub fn pose(self, tick: u64, fraction: f32) -> AnimalPose {
        use std::f32::consts::{FRAC_PI_2, PI, TAU};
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
            grazing: self
                .grazing_since
                .filter(|&started| self.kind == AnimalKind::Sheep && tick >= started)
                .map_or(0.0, |started| {
                    let elapsed = tick.saturating_sub(started) as f32 + fraction;
                    let lower = (elapsed / 4.0).clamp(0.0, 1.0);
                    let raise = ((GRAZE_TICKS as f32 - elapsed) / 4.0).clamp(0.0, 1.0);
                    let bend = lower.min(raise);
                    bend * bend * (3.0 - 2.0 * bend)
                }),
            beached: self.beached,
        };
        if let Some(motion) = self.motion {
            let elapsed = tick.saturating_sub(motion.tick) as f32 + fraction;
            let duration = f32::from(motion.duration);
            let progress = (elapsed / duration).clamp(0.0, 1.0);
            let smooth = |progress: f32| progress * progress * (3.0 - 2.0 * progress);
            let from = point(motion.from, motion.from_floor);
            let to = pose.feet;
            let ascent = self.position.0[1] - motion.from.0[1];
            let vertical = if self.kind == AnimalKind::Fish || ascent == 0 {
                progress
            } else if ascent > 0 {
                smooth((progress * 2.0).min(1.0))
            } else {
                smooth((progress * 2.0 - 1.0).max(0.0))
            };
            pose.feet = std::array::from_fn(|axis| {
                let part = if axis == 1 { vertical } else { progress };
                from[axis] + (to[axis] - from[axis]) * part
            });
            let from_heading = motion
                .from_heading
                .map_or(-f32::from(motion.direction) * FRAC_PI_2, |heading| {
                    f32::from(heading) / 1_000.0
                });
            let heading = (from[2] - to[2]).atan2(to[0] - from[0]);
            let turning = smooth((elapsed / 4.0).clamp(0.0, 1.0));
            let turn = (heading - from_heading + PI).rem_euclid(TAU) - PI;
            pose.heading = if turning == 1.0 {
                heading
            } else {
                from_heading + turn * turning
            };
            let startup = if motion.continues_stride {
                1.0
            } else {
                (elapsed / STRIDE_BLEND_TICKS).clamp(0.0, 1.0)
            };
            let stopping = (1.0 - (elapsed - duration) / STRIDE_BLEND_TICKS).clamp(0.0, 1.0);
            pose.stride = startup.min(stopping);
        }
        pose
    }

    fn roam_radius(self, seed: u64) -> i32 {
        let [x, _, z] = self.home.0;
        let range = (MAX_ROAM_RADIUS - MIN_ROAM_RADIUS + 1) as u64;
        MIN_ROAM_RADIUS + (hash(seed ^ 0x6d31, x, z) % range) as i32
    }

    fn can_graze(self, world: &World<DenseSection>) -> bool {
        self.kind == AnimalKind::Sheep
            && self
                .position
                .checked_offset([0, -1, 0])
                .and_then(|below| world.block(below))
                == Some(GRASS)
            && valid_home(world, self.position, self.kind)
    }

    pub(crate) fn cell_at(self, tick: u64) -> BlockPosition {
        let mut feet = self.pose(tick, 0.0).feet;
        if self.kind != AnimalKind::Fish {
            feet[1] = feet[1].ceil();
        }
        BlockPosition(feet.map(|axis| axis.floor() as i32))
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

    pub fn pen(self) -> Option<BlockPosition> {
        self.pen
    }

    fn likes_bait(self, bait: crate::content::Stack) -> bool {
        self.breeding_feed(bait)
            || (!self.domesticated
                && self.kind != AnimalKind::Chicken
                && self.kind.opening_bait(bait))
    }

    fn breeding_feed(self, bait: Stack) -> bool {
        if self.kind == AnimalKind::Chicken {
            bait.seed_line()
                .is_some_and(|line| line.crop == crate::CropKind::Wheat)
        } else {
            self.kind.feed() == Some(bait.item)
        }
    }

    fn can_feed(self, now: u64) -> bool {
        !self.young()
            && self
                .fed_at
                .is_none_or(|tick| now.saturating_sub(tick) >= 1200)
    }
}

pub(crate) enum FeedResult {
    Tamed,
    Fed,
    Bred,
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
                            && (1..=100).contains(&motion.duration)
                            && motion.from_floor <= 16
                            && motion.to_floor <= 16
                            && horizontal_span(motion.from, animal.position) <= MAX_ROAM_SEGMENT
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
            domesticated: false,
            led_until: None,
            fed_at: None,
            paired: false,
            pen: None,
            lured_at: None,
            motion: None,
            roam_target: None,
            roam_after: now.saturating_add(4 + self.sequence.wrapping_mul(37) % 53),
            grazing_since: None,
            beached: false,
            herd: None,
        });
        self.animals.last_mut().unwrap()
    }

    fn spawn_herd_member(
        &mut self,
        kind: AnimalKind,
        position: BlockPosition,
        anchor: BlockPosition,
        tick: u64,
    ) {
        let animal = self.spawn(kind, position, tick, false);
        animal.home = anchor;
        animal.herd = Some(anchor);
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
        for cell @ [cell_x, cell_z] in survey_cells([x, z]) {
            if self.surveyed.contains(&cell) {
                continue;
            }
            let (roll, habitat_roll) = survey_roll(seed, cell);
            let try_fish = hash(seed ^ 0x20ef, cell_x, cell_z).is_multiple_of(2);
            if habitat_roll >= 10 && !try_fish {
                self.surveyed.insert(cell);
                continue;
            }
            let mut land = None;
            let mut fish = None;
            let mut ready = true;
            for [x, z] in survey_sites(cell, roll) {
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
                    self.spawn_herd_member(kind, at, anchor, tick);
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
                self.spawn_herd_member(entry.kind, at, entry.anchor, tick);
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
        bait: Option<crate::content::Stack>,
        sounds: &mut Vec<WorldSound>,
    ) -> Vec<BlockPosition> {
        let second = tick.is_multiple_of(20);
        let following_tick = tick.is_multiple_of(u64::from(FOLLOW_TICKS));
        let step_start = tick.saturating_add(1);
        let player_cell = BlockPosition(player.feet.map(|value| value.floor() as i32));
        let [x, _, z] = player_cell.0;
        let follows = |animal: &Animal| {
            (animal.led_until.is_some_and(|until| tick < until)
                || bait.is_some_and(|stack| animal.likes_bait(stack)))
                && horizontal_distance(animal.position, [x, z]) <= 8
                && animal.position.0[1].abs_diff(player_cell.0[1]) <= 4
        };
        let biting = |animal: &Animal| {
            animal
                .grazing_since
                .is_some_and(|started| step_start == started.saturating_add(GRAZE_BITE_TICK))
        };
        let can_decide = |animal: &Animal| {
            let moving = animal
                .motion
                .is_some_and(|motion| motion.end() > step_start);
            let grazing = animal
                .grazing_since
                .is_some_and(|started| step_start < started.saturating_add(GRAZE_TICKS));
            !moving
                && !grazing
                && if follows(animal) {
                    following_tick
                } else {
                    animal.roam_after <= step_start
                }
        };
        let has_decisions = self
            .animals
            .iter()
            .any(|animal| horizontal_distance(animal.position, [x, z]) <= 64 && can_decide(animal));
        if !second && !has_decisions && !self.animals.iter().any(biting) {
            return Vec::new();
        }
        if second {
            let mut wild_cells = self.animals.iter().map(|animal| animal.position).collect();
            self.survey(seed, tick, [x, z], world, &surface_at, &mut wild_cells);
            self.replenish(tick, [x, z], world, &surface_at, &mut wild_cells);
        }
        let mut eggs = Vec::new();
        let mut pens = BTreeMap::new();
        let mut occupied = BTreeMap::<_, usize>::new();
        if has_decisions {
            for animal in &self.animals {
                *occupied.entry(animal.position).or_default() += 1;
                if let Some(motion) = animal.motion.filter(|motion| motion.end() > step_start) {
                    reserve_path(&mut occupied, motion.from, animal.position);
                }
            }
        }
        for animal in &mut self.animals {
            if world.block(animal.position).is_none()
                || horizontal_distance(animal.position, [x, z]) > 64
            {
                continue;
            }
            if second {
                animal.age = animal.age.saturating_add(20);
                let beat = (tick / 20).wrapping_add(animal.id.wrapping_mul(17));
                let occupied_cell = animal.cell_at(step_start);
                animal.beached = animal.kind == AnimalKind::Fish
                    && world.water_presence(occupied_cell) != Some(true);
                if animal.beached && beat.is_multiple_of(3) {
                    sounds.push(animal.sound(tick, AnimalSound::Flop));
                } else if beat.is_multiple_of(29) {
                    sounds.push(animal.sound(tick, AnimalSound::Ambient));
                }
                if animal.kind == AnimalKind::Chicken
                    && !animal.young()
                    && tick >= animal.product_at
                {
                    eggs.push(occupied_cell);
                    sounds.push(animal.sound(tick, AnimalSound::Egg));
                    animal.product_at = tick.saturating_add(WORLD_DAY_TICKS / 8);
                }
            }
            if biting(animal) && animal.can_graze(world) {
                sounds.push(animal.sound(step_start, AnimalSound::Graze));
            }
            if !has_decisions || !can_decide(animal) {
                continue;
            }
            animal.grazing_since = None;
            let follows_player = follows(animal);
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

            if follows_player {
                animal.roam_target = None;
                if let Some((next, direction)) =
                    lead_step(world, *animal, player_cell, region, &occupied)
                {
                    record_step(&mut occupied, animal.position, next);
                    reserve_path(&mut occupied, animal.position, next);
                    animal.move_to(world, next, direction, step_start, FOLLOW_TICKS);
                    animal.lured_at = Some(tick);
                    animal.roam_after = step_start.saturating_add(u64::from(FOLLOW_TICKS) + 16);
                }
                continue;
            }

            let [x, _, z] = animal.position.0;
            let roll = hash(seed ^ step_start ^ animal.id.wrapping_mul(79), x, z);
            if animal.roam_target == Some(animal.position) {
                animal.roam_target = None;
                let idle = 16 + roll % 55;
                let grazes = roll.rotate_left(7).is_multiple_of(3) && animal.can_graze(world);
                if grazes {
                    animal.grazing_since = Some(step_start);
                }
                animal.roam_after =
                    step_start.saturating_add(idle.max(if grazes { GRAZE_TICKS } else { 0 }));
                continue;
            }
            let radius = animal.roam_radius(seed);
            let allowed = |at| {
                at != player_cell
                    && !occupied.contains_key(&at)
                    && region.map_or_else(
                        || {
                            horizontal_distance(at, [animal.home.0[0], animal.home.0[2]])
                                <= radius as u32
                        },
                        |cells| cells.contains(&at),
                    )
                    && valid_home(world, at, animal.kind)
            };
            let goal = animal
                .roam_target
                .or_else(|| random_roam_target(*animal, region, radius, roll, &allowed));
            if let Some((goal, next)) = goal.and_then(|goal| {
                roam_waypoint(world, *animal, goal, &allowed).map(|next| (goal, next))
            }) {
                let from = animal.position;
                let duration = (horizontal_span(from, next) * ROAM_TICKS_PER_BLOCK).ceil() as u8;
                record_step(&mut occupied, from, next);
                reserve_path(&mut occupied, from, next);
                animal.roam_target = Some(goal);
                animal.move_to(
                    world,
                    next,
                    cardinal_direction(from, next),
                    step_start,
                    duration,
                );
            } else {
                animal.roam_target = None;
                animal.roam_after = step_start.saturating_add(8 + roll % 19);
            }
        }
        eggs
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
                animal.kind != AnimalKind::Fish && cells.contains(&animal.cell_at(tick))
            }) {
                animal.home = if cells.contains(&animal.position) {
                    animal.position
                } else {
                    animal.cell_at(tick)
                };
                animal.roam_target = None;
                animal.pen = Some(gate);
                animal.led_until = None;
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
            .filter(|animal| world.block(animal.cell_at(tick)).is_some())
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
        self.record_herd_departure(animal, tick);
        Some(animal)
    }

    fn record_herd_departure(&mut self, animal: Animal, tick: u64) {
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
    }

    pub(crate) fn lead_wild(&mut self, id: u64, now: u64) -> bool {
        if self
            .animals
            .iter()
            .any(|animal| animal.led_until.is_some_and(|until| now < until))
        {
            return false;
        }
        let Some(animal) = self.animals.iter_mut().find(|animal| {
            animal.id == id
                && !animal.domesticated
                && animal.kind.carcass().is_some()
                && !animal.young()
        }) else {
            return false;
        };
        animal.led_until = Some(now.saturating_add(600));
        animal.lured_at = Some(now);
        true
    }

    pub(crate) fn slaughter(&mut self, id: u64) -> Option<Animal> {
        let index = self.animals.iter().position(|animal| {
            animal.id == id
                && animal.domesticated
                && !animal.young()
                && animal.kind.carcass().is_some()
        })?;
        Some(self.animals.swap_remove(index))
    }

    pub(crate) fn feed_livestock(
        &mut self,
        id: u64,
        bait: Stack,
        player_cell: BlockPosition,
        now: u64,
        world: &World<DenseSection>,
    ) -> Result<FeedResult, &'static str> {
        let index = self
            .animals
            .iter()
            .position(|animal| animal.id == id)
            .ok_or("动物已离开")?;
        let parent = self.animals[index];
        if parent.young() {
            return Err("动物尚未长成");
        }
        let enclosed = parent
            .pen
            .and_then(|gate| {
                pens_at(world, gate)
                    .into_iter()
                    .find_map(|check| match check {
                        PenCheck::Enclosed(cells) if cells.contains(&parent.cell_at(now)) => {
                            Some(cells)
                        }
                        _ => None,
                    })
            })
            .ok_or("先将动物引入完整圈舍并关门")?;
        if !parent.domesticated {
            if !parent.kind.opening_bait(bait) && !parent.breeding_feed(bait) {
                return Err("需要适合这种动物的驯养饲料");
            }
            let animal = &mut self.animals[index];
            animal.domesticated = true;
            animal.led_until = None;
            animal.herd = None;
            self.record_herd_departure(parent, now);
            return Ok(FeedResult::Tamed);
        }
        if !parent.breeding_feed(bait) {
            return Err("需要适合这种动物的繁殖饲料");
        }
        if !parent.can_feed(now) {
            return Err("动物暂时不能再次喂食");
        }
        let mate = self.animals.iter().position(|animal| {
            animal.id != id
                && animal.domesticated
                && !animal.young()
                && animal.kind == parent.kind
                && !animal.paired
                && enclosed.contains(&animal.cell_at(now))
                && animal
                    .fed_at
                    .is_some_and(|tick| now.saturating_sub(tick) < 200)
        });
        let birth = if let Some(mate) = mate {
            let [x, _, z] = parent.cell_at(now).0;
            let at = enclosed
                .iter()
                .copied()
                .filter(|&at| {
                    at != player_cell
                        && valid_home(world, at, parent.kind)
                        && !self
                            .animals
                            .iter()
                            .any(|animal| animal.position == at || animal.cell_at(now) == at)
                })
                .min_by_key(|&at| horizontal_distance(at, [x, z]))
                .ok_or("圈舍没有容纳幼体的空间")?;
            Some((mate, at))
        } else {
            None
        };
        self.animals[index].fed_at = Some(now);
        self.animals[index].paired = birth.is_some();
        if let Some((mate, at)) = birth {
            self.animals[mate].paired = true;
            let young = self.spawn(parent.kind, at, now, true);
            young.domesticated = true;
            young.pen = parent.pen;
            return Ok(FeedResult::Bred);
        }
        Ok(FeedResult::Fed)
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
        let [x, _, z] = parent.cell_at(now).0;
        let mate = self.animals.iter_mut().find(|animal| {
            animal.id != id
                && animal.kind == parent.kind
                && !animal.paired
                && horizontal_distance(animal.cell_at(now), [x, z]) <= 4
                && animal
                    .fed_at
                    .is_some_and(|tick| now.saturating_sub(tick) < 200)
        });
        if let Some(mate) = mate {
            mate.paired = true;
            self.animals[index].paired = true;
            let young = self.spawn(parent.kind, parent.cell_at(now), now, true);
            young.home = parent.home;
            young.pen = parent.pen;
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
        return world.water_presence(at) == Some(true);
    }
    (cell == AIR || is_plant(cell) || crate::fence::Gate::at(cell).is_some_and(|gate| gate.open))
        && world.fluid_at(at).is_none()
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

fn horizontal_span(from: BlockPosition, to: BlockPosition) -> f32 {
    (from.0[0].abs_diff(to.0[0]) as f32).hypot(from.0[2].abs_diff(to.0[2]) as f32)
}

fn cardinal_direction(from: BlockPosition, to: BlockPosition) -> u8 {
    let dx = to.0[0] - from.0[0];
    let dz = to.0[2] - from.0[2];
    if dx.abs() >= dz.abs() {
        if dx >= 0 { 0 } else { 2 }
    } else if dz >= 0 {
        1
    } else {
        3
    }
}

fn random_roam_target(
    animal: Animal,
    region: Option<&BTreeSet<BlockPosition>>,
    radius: i32,
    roll: u64,
    allowed: &impl Fn(BlockPosition) -> bool,
) -> Option<BlockPosition> {
    let [hx, _, hz] = animal.home.0;
    (0..8).find_map(|attempt| {
        let roll = hash(roll ^ attempt, hx, hz);
        if let Some(region) = region {
            return region
                .iter()
                .nth((roll % region.len() as u64) as usize)
                .copied()
                .filter(|&target| target != animal.position && allowed(target));
        }
        let diameter = (radius * 2 + 1) as u64;
        let dx = (roll % diameter) as i32 - radius;
        let dz = ((roll >> 32) % diameter) as i32 - radius;
        if dx.abs() + dz.abs() > radius
            || [hx + dx, hz + dz] == [animal.position.0[0], animal.position.0[2]]
        {
            return None;
        }
        let y = animal.position.0[1];
        [0, 1, -1, 2, -2, 3, -3]
            .into_iter()
            .map(|dy| BlockPosition([hx + dx, y + dy, hz + dz]))
            .find(|&target| allowed(target))
    })
}

/// Visits all cells touched by a straight route, including both sides of an exact corner.
fn walk_flat(
    from: BlockPosition,
    to: BlockPosition,
    mut visit: impl FnMut(BlockPosition) -> bool,
) -> bool {
    let [mut x, y, mut z] = from.0;
    let dx = to.0[0] - x;
    let dz = to.0[2] - z;
    let [nx, nz] = [dx.abs(), dz.abs()];
    let (mut ix, mut iz) = (0, 0);
    while ix < nx || iz < nz {
        let cross_x = if ix < nx { (2 * ix + 1) * nz } else { i32::MAX };
        let cross_z = if iz < nz { (2 * iz + 1) * nx } else { i32::MAX };
        if cross_x == cross_z
            && (!visit(BlockPosition([x + dx.signum(), y, z]))
                || !visit(BlockPosition([x, y, z + dz.signum()])))
        {
            return false;
        }
        if cross_x <= cross_z {
            x += dx.signum();
            ix += 1;
        }
        if cross_z <= cross_x {
            z += dz.signum();
            iz += 1;
        }
        if !visit(BlockPosition([x, y, z])) {
            return false;
        }
    }
    true
}

fn roam_waypoint(
    world: &World<DenseSection>,
    animal: Animal,
    goal: BlockPosition,
    allowed: &impl Fn(BlockPosition) -> bool,
) -> Option<BlockPosition> {
    let start = animal.position;
    let floor = foot_drop(world, start, animal.kind);
    let clear = |to: BlockPosition| {
        start.0[1] == to.0[1]
            && walk_flat(start, to, |at| {
                allowed(at) && foot_drop(world, at, animal.kind) == floor
            })
    };
    if start == goal || !allowed(goal) {
        return None;
    }
    if clear(goal) {
        let scale = (ROAM_SEGMENT / horizontal_span(start, goal)).min(1.0);
        let leg = BlockPosition(std::array::from_fn(|axis| {
            start.0[axis] + ((goal.0[axis] - start.0[axis]) as f32 * scale).round() as i32
        }));
        if clear(leg) {
            return Some(leg);
        }
    }
    let mut came_from = BTreeMap::from([(start, start)]);
    let mut visit = VecDeque::from([start]);
    while let Some(at) = visit.pop_front() {
        if at == goal {
            let mut route = Vec::new();
            let mut at = goal;
            while at != start {
                route.push(at);
                at = came_from[&at];
            }
            let mut next = route.pop()?;
            for at in route.into_iter().rev() {
                if horizontal_span(start, at) > ROAM_SEGMENT || !clear(at) {
                    break;
                }
                next = at;
            }
            return Some(next);
        }
        if came_from.len() >= MAX_ROUTE_CELLS {
            break;
        }
        for [dx, _, dz] in crate::fence::DIRECTIONS {
            let neighbor = [0, 1, -1]
                .into_iter()
                .filter_map(|dy| at.checked_offset([dx, dy, dz]))
                .find(|&next| allowed(next));
            if let Some(neighbor) = neighbor
                && let std::collections::btree_map::Entry::Vacant(entry) = came_from.entry(neighbor)
            {
                entry.insert(at);
                visit.push_back(neighbor);
            }
        }
    }
    None
}

fn reserve_path(
    occupied: &mut BTreeMap<BlockPosition, usize>,
    start: BlockPosition,
    end: BlockPosition,
) {
    *occupied.entry(start).or_default() += 1;
    if start.0[1] == end.0[1] {
        walk_flat(start, end, |at| {
            if at != end {
                *occupied.entry(at).or_default() += 1;
            }
            true
        });
    }
}

fn record_step(
    occupied: &mut BTreeMap<BlockPosition, usize>,
    previous: BlockPosition,
    next: BlockPosition,
) {
    if let std::collections::btree_map::Entry::Occupied(mut entry) = occupied.entry(previous) {
        if *entry.get() == 1 {
            entry.remove();
        } else {
            *entry.get_mut() -= 1;
        }
    }
    *occupied.entry(next).or_default() += 1;
}

fn lead_step(
    world: &World<DenseSection>,
    animal: Animal,
    target: BlockPosition,
    region: Option<&BTreeSet<BlockPosition>>,
    occupied: &BTreeMap<BlockPosition, usize>,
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
            && !occupied.contains_key(&at)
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

fn survey_cells([x, z]: [i32; 2]) -> impl Iterator<Item = [i32; 2]> {
    let [cx, cz] = [x.div_euclid(16), z.div_euclid(16)];
    (cx - 2..=cx + 2).flat_map(move |x| (cz - 2..=cz + 2).map(move |z| [x, z]))
}

fn survey_roll(seed: u64, [cx, cz]: [i32; 2]) -> (u64, u64) {
    let roll = hash(seed ^ 0x61fa, cx, cz);
    (roll, (roll >> 24) % 100)
}

fn survey_sites([cx, cz]: [i32; 2], roll: u64) -> impl Iterator<Item = [i32; 2]> {
    (0..8).map(move |offset| {
        [
            cx * 16 + (roll.wrapping_add(offset * 5) % 16) as i32,
            cz * 16 + (((roll >> 8) + offset * 3) % 16) as i32,
        ]
    })
}

pub(crate) fn leather_habitat_near(
    seed: u64,
    location: [i32; 2],
    mut dry_ground: impl FnMut([i32; 2]) -> Option<SurfaceBiome>,
) -> bool {
    survey_cells(location).any(|cell| {
        let (roll, chance) = survey_roll(seed, cell);
        chance < 10
            && survey_sites(cell, roll)
                .find_map(|site| land_group(dry_ground(site)?, chance, roll))
                .is_some_and(|(kind, _)| {
                    kind.harvest(true)
                        .into_iter()
                        .flatten()
                        .any(|stack| stack.item == Item::Leather)
                })
    })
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
            wildlife.track(
                1122,
                tick,
                player,
                &world,
                |_, _| None,
                wheat,
                &mut Vec::new(),
            );
        }
        assert_eq!(wildlife.animals()[0].position, start);
        assert!(!wildlife.settle_pen(&world, gate, 32));

        world
            .apply(&[BlockEdit {
                position: gate,
                state: GATE_X_OPEN,
            }])
            .unwrap();
        wildlife.track(
            1122,
            40,
            player,
            &world,
            |_, _| None,
            wheat,
            &mut Vec::new(),
        );
        assert_eq!(wildlife.animals()[0].position, BlockPosition([6, 1, 3]));
        wildlife.track(1122, 48, player, &world, |_, _| None, None, &mut Vec::new());
        assert_eq!(wildlife.animals()[0].position, BlockPosition([6, 1, 3]));
        for tick in [56, 64, 72] {
            wildlife.track(
                1122,
                tick,
                player,
                &world,
                |_, _| None,
                wheat,
                &mut Vec::new(),
            );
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
            wildlife.track(
                1122,
                tick,
                outside,
                &world,
                |_, _| None,
                wheat,
                &mut Vec::new(),
            );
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
            wildlife.track(
                1122,
                tick,
                outside,
                &world,
                |_, _| None,
                wheat,
                &mut Vec::new(),
            );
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
    fn lured_steps_meet_at_the_same_pose_without_skipping_distance() {
        let world = flat_walkway();
        let mut player = crate::Game::courtyard().player();
        player.feet = [10.5, 1.0, 8.5];
        let mut wildlife = Wildlife::default();
        wildlife.spawn(AnimalKind::Cow, BlockPosition([3, 1, 8]), 0, false);
        let wheat = Some(crate::content::Stack::new(Item::Wheat, 1));
        wildlife.track(0, 0, player, &world, |_, _| None, wheat, &mut Vec::new());
        let first = wildlife.animals[0];
        let arriving = first.pose(9, 0.0).feet;
        wildlife.track(0, 8, player, &world, |_, _| None, wheat, &mut Vec::new());
        let second = wildlife.animals[0];
        assert_ne!(first.position, second.position);
        let starting = second.pose(9, 0.0).feet;
        assert_eq!(starting, arriving);
        assert_eq!(starting, [4.5, 1.0, 8.5]);
        assert_eq!(second.pose(9, 0.0).stride, first.pose(9, 0.0).stride);
        assert_eq!(second.pose(17, 0.0).feet, [5.5, 1.0, 8.5]);
    }

    #[test]
    fn roaming_moves_continuously_at_an_arbitrary_heading_until_the_goal() {
        let world = flat_walkway();
        let mut player = crate::Game::courtyard().player();
        player.feet = [11.5, 1.0, 8.5];
        let origin = BlockPosition([3, 1, 8]);
        let goal = BlockPosition([7, 1, 10]);
        let mut wildlife = Wildlife::default();
        let cow = wildlife.spawn(AnimalKind::Cow, origin, 0, false);
        cow.roam_after = 0;
        cow.roam_target = Some(goal);
        for tick in 0..60 {
            wildlife.track(0, tick, player, &world, |_, _| None, None, &mut Vec::new());
        }
        let animal = wildlife.animals[0];
        assert_eq!(animal.roam_target, Some(goal));
        assert_ne!(animal.position, origin);
        let pose = animal.pose(50, 0.0);
        assert!(pose.feet[0] > 5.0 && pose.feet[2] > 9.0);
        assert!((pose.heading + 0.46).abs() < 0.02);
        assert!(animal.pose(51, 0.0).feet[0] - pose.feet[0] > 0.04);
    }

    #[test]
    fn roaming_keeps_the_goal_and_goes_around_a_blocked_route() {
        let mut world = flat_walkway();
        let wall = BlockPosition([5, 1, 8]);
        world
            .apply(&[
                crate::BlockEdit {
                    position: wall,
                    state: GRASS,
                },
                crate::BlockEdit {
                    position: BlockPosition([5, 2, 8]),
                    state: GRASS,
                },
            ])
            .unwrap();
        let mut player = crate::Game::courtyard().player();
        player.feet = [11.5, 1.0, 8.5];
        let mut wildlife = Wildlife::default();
        let goal = BlockPosition([8, 1, 8]);
        let cow = wildlife.spawn(AnimalKind::Cow, BlockPosition([3, 1, 8]), 0, false);
        cow.roam_after = 0;
        cow.roam_target = Some(goal);
        let mut reached = false;
        for tick in 0..180 {
            wildlife.track(0, tick, player, &world, |_, _| None, None, &mut Vec::new());
            let animal = wildlife.animals[0];
            assert_ne!(animal.cell_at(tick + 1), wall);
            if animal.roam_target.is_none() {
                assert_eq!(animal.cell_at(tick + 1), goal);
                assert!(animal.roam_after > tick + 1);
                reached = true;
                break;
            }
            assert_eq!(animal.roam_target, Some(goal));
        }
        assert!(reached);
    }

    fn flat_walkway() -> World<DenseSection> {
        let mut world = World::new([crate::SectionPosition::new([0, 0, 0]).unwrap()]);
        let floor: Vec<_> = (0..16)
            .flat_map(|x| {
                (0..16).map(move |z| crate::BlockEdit {
                    position: BlockPosition([x, 0, z]),
                    state: GRASS,
                })
            })
            .collect();
        world.apply(&floor).unwrap();
        world
    }

    #[test]
    fn herd_range_is_shared_and_targets_stay_in_the_animals_medium() {
        let mut world = flat_walkway();
        let dry_home = BlockPosition([2, 1, 5]);
        let water_home = BlockPosition([8, 1, 8]);
        for x in 7..=9 {
            for z in 7..=9 {
                world
                    .apply(&[crate::BlockEdit {
                        position: BlockPosition([x, 1, z]),
                        state: FluidKind::Water.source(),
                    }])
                    .unwrap();
            }
        }
        let mut wildlife = Wildlife::default();
        wildlife.spawn_herd_member(AnimalKind::Cow, dry_home, dry_home, 0);
        wildlife.spawn_herd_member(AnimalKind::Cow, BlockPosition([3, 1, 5]), dry_home, 0);
        wildlife.spawn_herd_member(AnimalKind::Fish, water_home, water_home, 0);
        assert_eq!(wildlife.animals[0].home, wildlife.animals[1].home);
        let radius = wildlife.animals[0].roam_radius(0);
        assert_eq!(radius, wildlife.animals[1].roam_radius(0));
        let outside = BlockPosition([dry_home.0[0] + radius + 1, 1, dry_home.0[2]]);
        for (animal, goal) in wildlife
            .animals
            .iter_mut()
            .zip([outside, water_home, dry_home])
        {
            animal.roam_after = 0;
            animal.roam_target = Some(goal);
        }
        let mut player = crate::Game::courtyard().player();
        player.feet = [11.5, 1.0, 8.5];
        wildlife.track(0, 0, player, &world, |_, _| None, None, &mut Vec::new());
        assert!(
            wildlife
                .animals
                .iter()
                .all(|animal| animal.roam_target.is_none() && animal.motion.is_none())
        );
    }

    #[test]
    fn grazing_on_grass_lowers_the_head_and_plays_one_bite() {
        let world = flat_walkway();
        let at = BlockPosition([5, 1, 5]);
        let mut wildlife = Wildlife::default();
        let cow = wildlife.spawn(AnimalKind::Cow, at, 0, false);
        assert!(!cow.can_graze(&world));
        cow.grazing_since = Some(1);
        cow.roam_after = 100;
        let sheep = wildlife.spawn(AnimalKind::Sheep, BlockPosition([7, 1, 5]), 0, false);
        sheep.roam_after = 0;
        sheep.roam_target = Some(sheep.position);
        let seed = (0..64)
            .find(|seed| {
                hash(seed ^ 1 ^ sheep.id.wrapping_mul(79), 7, 5)
                    .rotate_left(7)
                    .is_multiple_of(3)
            })
            .unwrap();
        let mut player = crate::Game::courtyard().player();
        player.feet = [11.5, 1.0, 8.5];
        let mut sounds = Vec::new();
        for tick in 0..=10 {
            wildlife.track(seed, tick, player, &world, |_, _| None, None, &mut sounds);
        }
        assert_eq!(wildlife.animals[0].pose(8, 0.0).grazing, 0.0);
        assert_eq!(wildlife.animals[1].pose(5, 0.0).grazing, 1.0);
        assert_eq!(wildlife.animals[1].pose(41, 0.0).grazing, 0.0);
        let bites = sounds
            .iter()
            .filter(|sound| sound.cue == SoundCue::Animal(AnimalKind::Sheep, AnimalSound::Graze))
            .collect::<Vec<_>>();
        assert_eq!(bites.len(), 1);
        assert_eq!(bites[0].position, BlockPosition([7, 1, 5]));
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
        for tick in 0..600 {
            wildlife.track(22, tick, player, &world, |_, _| None, None, &mut Vec::new());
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
        duration: legacy_move_ticks(),
        from_heading: None,
        continues_stride: false,
        from_floor: 0,
        to_floor: 1,
    });
    assert_eq!(animal.pose(20, 0.0).feet, [0.5, 3.0, 0.5]);
    assert_eq!(animal.pose(25, 0.0).feet, [0.5, 3.9375, 1.0]);
    let end = animal.pose(30, 0.0);
    assert_eq!(end.feet, [0.5, 3.9375, 1.5]);
    assert_eq!(end.heading, -std::f32::consts::FRAC_PI_2);
    assert_eq!(animal.pose(32, 0.0).stride, 0.0);
}
