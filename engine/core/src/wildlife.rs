mod activity;
mod contact;
mod husbandry;
pub(crate) use husbandry::{GatePenInspection, PenStatus};

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use activity::{Activity, TroughAction, TroughVisit, VISIT_TICKS};

use crate::{
    AIR, BlockPosition, DenseSection, Player, SoundCue, SurfaceBiome, TerrainSurface,
    WORLD_DAY_TICKS, World, WorldSound,
    content::{
        COARSE_DIRT, FluidKind, GRASS, Item, Stack, is_leaves, is_plant, is_solid, vertical_bounds,
    },
    husbandry::{FeedFamily, Troughs},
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
const BLOCKED_WALK_RETRY_TICKS: u64 = 160;
const MAX_BLOCKED_WALKS: usize = 4;
const FOLLOW_TICKS_PER_BLOCK: f32 = 4.5;
const TEMPT_RANGE: f32 = 10.0;
const TEMPT_KEEP_RANGE: f32 = 14.0;
const LEAD_BREAK_RANGE: f32 = 12.0;
const FOLLOW_GAP: f32 = 2.25;
const OFFSET_SCALE: f32 = 1024.0;
const LAND_RADIUS: f32 = 0.14;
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

    pub fn chinese_name(self) -> &'static str {
        match self {
            Self::Cow => "牛",
            Self::Sheep => "羊",
            Self::Pig => "猪",
            Self::Chicken => "鸡",
            Self::Fish => "淡水鱼",
        }
    }

    pub(crate) fn fat(self) -> Option<Stack> {
        let count = match self {
            Self::Cow | Self::Pig => 2,
            Self::Sheep => 1,
            Self::Chicken | Self::Fish => return None,
        };
        Some(Stack::new(Item::RawAnimalFat, count))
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

    pub(crate) fn height(self) -> f32 {
        match self {
            Self::Cow => 1.35,
            Self::Sheep => 1.10,
            Self::Pig => 0.90,
            Self::Chicken => 0.72,
            Self::Fish => 0.42,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum LeadAnchor {
    Player,
    Fence(BlockPosition),
}

impl LeadAnchor {
    pub const fn slack(self) -> f32 {
        match self {
            Self::Player => 5.0,
            Self::Fence(_) => 3.25,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Animal {
    pub id: u64,
    pub kind: AnimalKind,
    pub position: BlockPosition,
    #[serde(default)]
    offset: [i16; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resting_floor: Option<u8>,
    #[serde(default, skip_serializing_if = "contact::Motion::is_idle")]
    contact: contact::Motion,
    pub direction: u8,
    pub age: u64,
    health: u8,
    home: BlockPosition,
    product_at: u64,
    #[serde(default)]
    fed_minutes_for_egg: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub domesticated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    breed_after: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    boost_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lead: Option<LeadAnchor>,
    fed_at: Option<u64>,
    #[serde(default)]
    paired: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pen: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lured_at: Option<u64>,
    #[serde(default)]
    follow_retry_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    motion: Option<AnimalMove>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    roam_target: Option<BlockPosition>,
    #[serde(default)]
    roam_after: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grazing_since: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trough_visit: Option<TroughVisit>,
    #[serde(default)]
    beached: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    herd: Option<BlockPosition>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct AnimalMove {
    from: BlockPosition,
    #[serde(default)]
    from_offset: [i16; 2],
    #[serde(default)]
    stride_start: u16,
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

    fn changes_height(self, to: BlockPosition) -> bool {
        self.from.0[1] != to.0[1] || self.from_floor != self.to_floor
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AnimalPose {
    pub feet: [f32; 3],
    pub heading: f32,
    pub stride: f32,
    pub gait: f32,
    pub grazing: f32,
    pub feeding: f32,
    pub drinking: f32,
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
        self.move_to_offset(world, at, [0; 2], direction, tick, duration);
    }

    fn move_to_offset(
        &mut self,
        world: &World<DenseSection>,
        at: BlockPosition,
        offset: [i16; 2],
        direction: u8,
        tick: u64,
        duration: u8,
    ) {
        let continues_stride = self.motion.is_some_and(|motion| motion.end() == tick);
        let pose = self.pose(tick, 0.0);
        let (from, from_offset) = self.body_location(pose.feet);
        let from_heading = (pose.heading * 1_000.0).round() as i16;
        self.motion = Some(AnimalMove {
            from,
            from_offset,
            stride_start: (pose.gait.rem_euclid(std::f32::consts::TAU) * 1_000.0) as u16,
            direction: self.direction,
            tick,
            duration,
            from_heading: Some(from_heading),
            continues_stride,
            from_floor: foot_drop(world, from, self.kind),
            to_floor: foot_drop(world, at, self.kind),
        });
        self.position = at;
        self.offset = offset;
        self.resting_floor = None;
        self.contact.anchor(tick);
        self.direction = direction;
    }

    pub fn pose(self, tick: u64, fraction: f32) -> AnimalPose {
        let mut pose = self.walk_pose(tick, fraction);
        let [x, z] = self.contact.at(tick);
        pose.feet[0] += x;
        pose.feet[2] += z;
        pose
    }

    pub fn render_pose(self, tick: u64, fraction: f32) -> AnimalPose {
        let mut pose = self.walk_pose(tick, fraction);
        let [x, z] = self.contact.interpolated(tick, fraction);
        pose.feet[0] += x;
        pose.feet[2] += z;
        pose
    }

    fn body_location(self, mut feet: [f32; 3]) -> (BlockPosition, [i16; 2]) {
        if self.kind != AnimalKind::Fish {
            feet[1] = feet[1].ceil();
        }
        let offset = |axis: f32| {
            ((axis.rem_euclid(1.0) - 0.5) * OFFSET_SCALE)
                .round()
                .clamp(-511.0, 511.0) as i16
        };
        (
            BlockPosition(feet.map(|axis| axis.floor() as i32)),
            [offset(feet[0]), offset(feet[2])],
        )
    }

    fn navigator(self, tick: u64) -> Self {
        let feet = self.pose(tick, 0.0).feet;
        let (position, offset) = self.body_location(feet);
        let floor = ((position.0[1] as f32 - feet[1]) * 16.0).round() as u8;
        Self {
            position,
            offset,
            resting_floor: (floor != 0).then_some(floor),
            motion: None,
            contact: contact::Motion::default(),
            ..self
        }
    }

    fn stop_on_terrain(&mut self, world: &World<DenseSection>, feet: [f32; 3], tick: u64) {
        let (position, offset) = self.body_location(feet);
        let (position, offset) = if self.kind == AnimalKind::Fish {
            (position, offset)
        } else {
            // While a step is in progress, the current height can be above the supporting tile.
            let can_stand = |(at, offset)| {
                if !land_support(world, at) {
                    return false;
                }
                let [x, z] = horizontal_point(at, offset);
                let y = at.0[1] as f32 - f32::from(foot_drop(world, at, self.kind)) / 16.0;
                y <= feet[1] + 1.0 / OFFSET_SCALE
                    && land_body_fits(world, [x, y, z], self.kind, self.scale())
            };
            std::iter::once((position, offset))
                .chain(
                    position
                        .checked_offset([0, -1, 0])
                        .map(|below| (below, offset)),
                )
                .chain(self.motion.map(|motion| (motion.from, motion.from_offset)))
                .find(|&spot| can_stand(spot))
                .unwrap_or((position, offset))
        };
        let floor = foot_drop(world, position, self.kind);
        self.position = position;
        self.offset = offset;
        self.resting_floor = (floor != 0).then_some(floor);
        self.motion = None;
        self.contact = contact::Motion::default();
        self.follow_retry_at = tick;
        self.roam_after = tick;
    }

    fn stop_at_obstacle(
        &mut self,
        world: &World<DenseSection>,
        feet: [f32; 3],
        tick: u64,
        blocked_walks: &mut BlockedWalks,
    ) {
        let goal = self
            .motion
            .filter(|motion| {
                self.kind != AnimalKind::Fish
                    && motion.tick < tick
                    && tick <= motion.end()
                    && !land_body_fits(
                        world,
                        self.walk_pose(tick, 0.0).feet,
                        self.kind,
                        self.scale(),
                    )
            })
            .map(|_| self.position);
        self.stop_on_terrain(world, feet, tick);
        if let Some(goal) = goal {
            let [x, _, z] = self.position.0;
            let [gx, gy, gz] = goal.0;
            let next = BlockPosition([x + (gx - x).signum(), gy, z + (gz - z).signum()]);
            if next != self.position {
                let rejected = blocked_walks.entry(self.id).or_default();
                rejected
                    .retain(|leg| leg.until > tick && (leg.from, leg.to) != (self.position, next));
                if rejected.len() == MAX_BLOCKED_WALKS {
                    rejected.remove(0);
                }
                rejected.push(BlockedWalk {
                    from: self.position,
                    to: next,
                    until: tick.saturating_add(BLOCKED_WALK_RETRY_TICKS),
                });
            }
        }
    }

    fn recenter_after_blockage(&mut self, world: &World<DenseSection>, tick: u64) {
        let [x, z] = self.offset.map(|units| f32::from(units) / OFFSET_SCALE);
        let distance = x.hypot(z);
        let cell = self.position;
        if self.kind != AnimalKind::Fish
            && distance >= 0.03125
            && land_support(world, cell)
            && clear_fractional_route(world, *self, cell, [0; 2], &|at| at == cell)
        {
            // Clear the inside corner at walking pace before starting the next leg.
            let duration = (distance * ROAM_TICKS_PER_BLOCK).ceil().max(2.0) as u8;
            self.move_to(world, cell, self.direction, tick, duration);
        }
    }

    fn walking_direction(self, tick: u64) -> Option<[f32; 2]> {
        let motion = self
            .motion
            .filter(|motion| motion.tick <= tick && tick < motion.end())?;
        let [x, z] = horizontal_point(motion.from, motion.from_offset);
        let [tx, tz] = horizontal_point(self.position, self.offset);
        let delta = [tx - x, tz - z];
        let length = delta[0].hypot(delta[1]);
        (length > 0.001).then(|| delta.map(|axis| axis / length))
    }

    fn walk_pose(self, tick: u64, fraction: f32) -> AnimalPose {
        use std::f32::consts::{FRAC_PI_2, PI, TAU};
        let point = |position: BlockPosition, offset, floor| {
            let [x, z] = horizontal_point(position, offset);
            [x, position.0[1] as f32 - f32::from(floor) / 16.0, z]
        };
        let smooth = |progress: f32| progress * progress * (3.0 - 2.0 * progress);
        let head_dip = |elapsed: f32, duration: u64, fade: f32| {
            let lower = (elapsed / fade).clamp(0.0, 1.0);
            let raise = ((duration as f32 - elapsed) / fade).clamp(0.0, 1.0);
            smooth(lower.min(raise))
        };
        let mut pose = AnimalPose {
            feet: point(
                self.position,
                self.offset,
                self.motion
                    .map_or(self.resting_floor.unwrap_or_default(), |motion| {
                        motion.to_floor
                    }),
            ),
            heading: -f32::from(self.direction) * FRAC_PI_2,
            stride: 0.0,
            gait: 0.0,
            grazing: self
                .grazing_since
                .filter(|&started| {
                    !self.domesticated && self.kind != AnimalKind::Fish && tick >= started
                })
                .map_or(0.0, |started| {
                    head_dip(
                        tick.saturating_sub(started) as f32 + fraction,
                        GRAZE_TICKS,
                        4.0,
                    )
                }),
            feeding: 0.0,
            drinking: 0.0,
            beached: self.beached,
        };
        if let Some(motion) = self.motion {
            let elapsed = tick.saturating_sub(motion.tick) as f32 + fraction;
            let duration = f32::from(motion.duration);
            let progress = (elapsed / duration).clamp(0.0, 1.0);
            let from = point(motion.from, motion.from_offset, motion.from_floor);
            let to = pose.feet;
            let [horizontal, vertical] = if self.kind == AnimalKind::Fish || from[1] == to[1] {
                [progress; 2]
            } else {
                let high = if from[1] < to[1] {
                    self.position
                } else {
                    motion.from
                };
                step_progress(from, to, high, LAND_RADIUS * self.scale(), progress)
            };
            pose.feet = std::array::from_fn(|axis| {
                let part = if axis == 1 { vertical } else { horizontal };
                from[axis] + (to[axis] - from[axis]) * part
            });
            let from_heading = motion
                .from_heading
                .map_or(-f32::from(motion.direction) * FRAC_PI_2, |heading| {
                    f32::from(heading) / 1_000.0
                });
            let dx = to[0] - from[0];
            let dz = to[2] - from[2];
            let heading = (-dz).atan2(dx);
            pose.gait = f32::from(motion.stride_start) / 1_000.0 + horizontal * dx.hypot(dz) * 7.0;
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
        if let Some(visit) = self.trough_visit
            && let Some(start) = visit.started.filter(|&start| tick >= start)
        {
            let elapsed = tick.saturating_sub(start) as f32 + fraction;
            let heading = -f32::from(self.direction) * FRAC_PI_2;
            let from = f32::from(visit.from_heading) / 1_000.0;
            let turn = (heading - from + PI).rem_euclid(TAU) - PI;
            pose.heading = from + turn * smooth((elapsed / 6.0).clamp(0.0, 1.0));
            let dip = head_dip(elapsed - 5.0, VISIT_TICKS - 5, 7.0);
            match visit.action {
                TroughAction::Feed => pose.feeding = dip,
                TroughAction::Drink => pose.drinking = dip,
            }
        }
        pose
    }

    fn roam_radius(self, seed: u64) -> i32 {
        let [x, _, z] = self.home.0;
        let range = (MAX_ROAM_RADIUS - MIN_ROAM_RADIUS + 1) as u64;
        MIN_ROAM_RADIUS + (hash(seed ^ 0x6d31, x, z) % range) as i32
    }

    fn outside_home(self, seed: u64, tick: u64) -> bool {
        self.pen.is_none()
            && self.lead.is_none()
            && !self.domesticated
            && self.kind != AnimalKind::Fish
            && horizontal_distance(self.cell_at(tick), [self.home.0[0], self.home.0[2]])
                > self.roam_radius(seed) as u32
    }

    fn can_graze(self, world: &World<DenseSection>) -> bool {
        if self.domesticated || !valid_home(world, self.position, self.kind) {
            return false;
        }
        let floor = self
            .position
            .checked_offset([0, -1, 0])
            .and_then(|below| world.block(below));
        match self.kind {
            AnimalKind::Cow | AnimalKind::Sheep => floor == Some(GRASS),
            AnimalKind::Pig | AnimalKind::Chicken => {
                matches!(floor, Some(GRASS | crate::content::DIRT | COARSE_DIRT))
            }
            AnimalKind::Fish => false,
        }
    }

    pub(crate) fn cell_at(self, tick: u64) -> BlockPosition {
        let mut feet = self.pose(tick, 0.0).feet;
        if self.kind != AnimalKind::Fish {
            feet[1] = feet[1].ceil();
        }
        BlockPosition(feet.map(|axis| axis.floor() as i32))
    }

    pub(crate) fn pen_cell_at(self, world: &World<DenseSection>, tick: u64) -> BlockPosition {
        let at = self.cell_at(tick);
        let Some(state) = world.block(at) else {
            return at;
        };
        if state != crate::content::WOOD_FENCE
            && !crate::fence::Gate::at(state).is_some_and(|gate| !gate.open)
        {
            return at;
        }

        // Contact can move the animal into the empty strip of a fence voxel.
        // Assign it to the nearest room cell it can reach without crossing the fence.
        let feet = self.pose(tick, 0.0).feet;
        let body = crate::collision::body(
            feet,
            LAND_RADIUS * self.scale(),
            self.kind.height() * self.scale(),
        );
        let inset = 1.0 / OFFSET_SCALE;
        NEARBY[1..]
            .iter()
            .filter_map(|&[dx, dz]| at.checked_offset([dx, 0, dz]))
            .filter(|&cell| {
                land_support(world, cell)
                    && world
                        .block(cell)
                        .is_some_and(|state| !crate::fence::is_fence(state))
            })
            .filter_map(|cell| {
                let [x, _, z] = cell.0.map(|axis| axis as f32);
                let goal = [
                    feet[0].clamp(x + inset, x + 1.0 - inset),
                    feet[1],
                    feet[2].clamp(z + inset, z + 1.0 - inset),
                ];
                let delta = std::array::from_fn::<_, 3, _>(|axis| goal[axis] - feet[axis]);
                let swept = [
                    std::array::from_fn(|axis| body[0][axis] + delta[axis].min(0.0)),
                    std::array::from_fn(|axis| body[1][axis] + delta[axis].max(0.0)),
                ];
                (!crate::collision::collides(world, swept))
                    .then_some((distance_squared(feet, goal), cell))
            })
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .map_or(at, |(_, cell)| cell)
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

    pub(crate) fn slaughterable(self) -> bool {
        self.domesticated && !self.young() && self.kind.carcass().is_some()
    }

    pub fn young(self) -> bool {
        self.age
            < if self.domesticated {
                husbandry::GROW_TICKS
            } else {
                WORLD_DAY_TICKS
            }
    }

    fn can_tie_to(self, post: BlockPosition, tick: u64) -> bool {
        self.lead == Some(LeadAnchor::Player)
            && horizontal_span(post, self.cell_at(tick)) <= 7.0
            && post.0[1].abs_diff(self.cell_at(tick).0[1]) <= 3
    }

    fn taut_post(self, world: &World<DenseSection>, tick: u64) -> Option<FollowPoint> {
        let Some(anchor @ LeadAnchor::Fence(post)) = self.lead else {
            return None;
        };
        if world.block(post) != Some(crate::content::WOOD_FENCE) {
            return None;
        }
        let [x, y, z] = post.0.map(|value| value as f32);
        let point = [x + 0.5, y, z + 0.5];
        let [sx, _, sz] = self.pose(tick, 0.0).feet;
        ((sx - point[0]).hypot(sz - point[2]) > anchor.slack()).then_some(FollowPoint {
            point,
            gap: anchor.slack(),
            press_fence: false,
        })
    }

    pub fn lead(self) -> Option<LeadAnchor> {
        self.lead
    }

    pub fn looks_at_player(self, tick: u64) -> bool {
        self.lured_at.is_some_and(|at| tick.saturating_sub(at) <= 2)
    }

    pub fn pen(self) -> Option<BlockPosition> {
        self.pen
    }

    fn likes_bait(self, bait: crate::content::Stack) -> bool {
        self.breeding_feed(bait)
            || (self.kind != AnimalKind::Chicken && self.kind.opening_bait(bait))
            || FeedFamily::for_animal(self.kind)
                .zip(crate::husbandry::FeedRation::from_stack(bait))
                .is_some_and(|(family, ration)| family == ration.family)
    }

    fn breeding_feed(self, bait: Stack) -> bool {
        if self.kind == AnimalKind::Chicken {
            bait.seed_line()
                .is_some_and(|line| line.crop == crate::CropKind::Wheat)
        } else {
            self.kind.feed() == Some(bait.item)
        }
    }

    fn can_tame_with(self, bait: Stack) -> bool {
        self.kind.opening_bait(bait) || self.likes_bait(bait)
    }

    fn can_boost_with(self, bait: Stack) -> bool {
        match self.kind {
            AnimalKind::Cow | AnimalKind::Sheep => bait.item == Item::Wheat,
            AnimalKind::Chicken => matches!(bait.item, Item::Wheat | Item::Rice),
            AnimalKind::Pig => bait.item == Item::Soybean,
            AnimalKind::Fish => false,
        }
    }

    pub(crate) fn accepts_hand_feed(self, bait: Stack) -> bool {
        match (self.domesticated, self.young()) {
            (false, _) => self.can_tame_with(bait),
            (true, true) => self.can_boost_with(bait),
            (true, false) => self.likes_bait(bait),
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
    Tamed(BlockPosition),
    Boosted,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Wildlife {
    animals: Vec<Animal>,
    surveyed: BTreeSet<[i32; 2]>,
    sequence: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    recovery: Vec<WildRecovery>,
    #[serde(default, skip_serializing_if = "husbandry::Husbandry::is_empty")]
    husbandry: husbandry::Husbandry,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    blocked_walks: BlockedWalks,
}

type BlockedWalks = BTreeMap<u64, Vec<BlockedWalk>>;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct BlockedWalk {
    from: BlockPosition,
    to: BlockPosition,
    until: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct WildRecovery {
    anchor: BlockPosition,
    kind: AnimalKind,
    missing: u8,
    next_tick: u64,
}

impl Wildlife {
    pub(crate) fn step_contacts(
        &mut self,
        player: Player,
        world: &World<DenseSection>,
        tick: u64,
    ) -> [f32; 2] {
        let [x, _, z] = player.feet.map(|axis| axis.floor() as i32);
        if tick.is_multiple_of(20) {
            self.blocked_walks.retain(|_, walks| {
                walks.retain(|walk| walk.until > tick);
                !walks.is_empty()
            });
        }
        for animal in &mut self.animals {
            if horizontal_distance(animal.position, [x, z]) <= 64 {
                contact::clear_overlap(animal, world, tick, &mut self.blocked_walks);
            }
        }
        contact::advance(
            &mut self.animals,
            player,
            world,
            tick,
            &mut self.blocked_walks,
        )
    }

    pub(crate) fn edit_traps(
        &self,
        world: &World<DenseSection>,
        edit: crate::BlockEdit,
        tick: u64,
    ) -> bool {
        self.animals
            .iter()
            .any(|animal| contact::edit_traps(animal, world, edit, tick))
    }

    pub(crate) fn animals(&self) -> &[Animal] {
        &self.animals
    }

    pub(crate) fn valid(&self) -> bool {
        let ids: BTreeSet<_> = self.animals.iter().map(|animal| animal.id).collect();
        ids.len() == self.animals.len()
            && self
                .blocked_walks
                .values()
                .all(|walks| walks.len() <= MAX_BLOCKED_WALKS)
            && self.husbandry.valid(&self.animals)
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
                    && animal
                        .offset
                        .into_iter()
                        .all(|value| value.unsigned_abs() < OFFSET_SCALE as u16 / 2)
                    && (animal.kind != AnimalKind::Fish || animal.lead.is_none())
                    && animal
                        .resting_floor
                        .is_none_or(|floor| (1..=16).contains(&floor))
                    && animal.contact.valid()
                    && (1..=animal.kind.health()).contains(&animal.health)
                    && animal
                        .trough_visit
                        .is_none_or(|visit| animal.domesticated && visit.valid())
                    && animal.motion.is_none_or(|motion| {
                        motion.direction < 4
                            && (1..=100).contains(&motion.duration)
                            && motion
                                .from_offset
                                .into_iter()
                                .all(|value| value.unsigned_abs() < OFFSET_SCALE as u16 / 2)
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
            offset: [0; 2],
            resting_floor: None,
            contact: contact::Motion::default(),
            direction: (self.sequence % 4) as u8,
            age: if young { 0 } else { WORLD_DAY_TICKS },
            health: kind.health(),
            home: position,
            fed_minutes_for_egg: 0,
            product_at: if kind == AnimalKind::Chicken {
                now.saturating_add(WORLD_DAY_TICKS / 8)
            } else {
                now
            },
            domesticated: false,
            breed_after: None,
            boost_at: None,
            lead: None,
            fed_at: None,
            paired: false,
            pen: None,
            lured_at: None,
            follow_retry_at: 0,
            motion: None,
            roam_target: None,
            roam_after: now.saturating_add(4 + self.sequence.wrapping_mul(37) % 53),
            grazing_since: None,
            trough_visit: None,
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
        baits: [Option<Stack>; 2],
        sounds: &mut Vec<WorldSound>,
        troughs: &Troughs,
        lay_ground_eggs: bool,
    ) -> Vec<BlockPosition> {
        let second = tick.is_multiple_of(20);
        let step_start = tick.saturating_add(1);
        let player_cell = BlockPosition(player.feet.map(|value| value.floor() as i32));
        let [x, _, z] = player_cell.0;
        let player_goal = follow_target(world, player.feet);
        let player_room = std::cell::OnceCell::new();
        let follows = |animal: &Animal| {
            if animal.lead == Some(LeadAnchor::Player) {
                return true;
            }
            if !baits
                .into_iter()
                .flatten()
                .any(|bait| animal.likes_bait(bait))
            {
                return false;
            }
            let range = if animal.looks_at_player(tick) {
                TEMPT_KEEP_RANGE
            } else {
                TEMPT_RANGE
            };
            distance_squared(animal.pose(tick, 0.0).feet, player.feet) <= range * range
        };
        let biting = |animal: &Animal| {
            animal
                .grazing_since
                .is_some_and(|started| step_start == started.saturating_add(GRAZE_BITE_TICK))
        };
        let can_decide = |animal: &Animal| {
            if animal
                .motion
                .is_some_and(|motion| motion.end() > step_start)
            {
                return false;
            }
            if follows(animal)
                || animal.taut_post(world, tick).is_some()
                || animal.outside_home(seed, tick)
            {
                return step_start >= animal.follow_retry_at;
            }
            !animal
                .grazing_since
                .is_some_and(|started| step_start < started.saturating_add(GRAZE_TICKS))
                && !animal
                    .trough_visit
                    .is_some_and(|visit| visit.animation_active(step_start))
                && animal.roam_after <= step_start
        };
        let has_decisions = self
            .animals
            .iter()
            .any(|animal| horizontal_distance(animal.position, [x, z]) <= 64 && can_decide(animal));
        if !second
            && !has_decisions
            && !self
                .animals
                .iter()
                .any(|animal| follows(animal) || biting(animal))
        {
            return Vec::new();
        }
        if second {
            let mut wild_cells = self.animals.iter().map(|animal| animal.position).collect();
            self.survey(seed, tick, [x, z], world, &surface_at, &mut wild_cells);
            self.replenish(tick, [x, z], world, &surface_at, &mut wild_cells);
        }
        let mut eggs = Vec::new();
        let mut pens = BTreeMap::new();
        for animal in &mut self.animals {
            if world.block(animal.position).is_none()
                || horizontal_distance(animal.position, [x, z]) > 64
            {
                continue;
            }
            let follows_player = follows(animal);
            let goal = follows_player
                .then_some(FollowPoint {
                    point: player_goal,
                    gap: FOLLOW_GAP,
                    press_fence: animal.lead.is_none(),
                })
                .or_else(|| animal.taut_post(world, tick));
            if follows_player {
                animal.lured_at = Some(tick);
            }
            if goal.is_some() {
                animal.roam_target = None;
                animal.trough_visit = None;
                animal.grazing_since = None;
            }
            if second {
                if !animal.domesticated {
                    animal.age = animal.age.saturating_add(20);
                }
                let beat = (tick / 20).wrapping_add(animal.id.wrapping_mul(17));
                let occupied_cell = animal.cell_at(step_start);
                animal.beached = animal.kind == AnimalKind::Fish
                    && world.water_presence(occupied_cell) != Some(true);
                if animal.beached && beat.is_multiple_of(3) {
                    sounds.push(animal.sound(tick, AnimalSound::Flop));
                } else if beat.is_multiple_of(29) {
                    sounds.push(animal.sound(tick, AnimalSound::Ambient));
                }
                if lay_ground_eggs
                    && animal.kind == AnimalKind::Chicken
                    && !animal.young()
                    && tick >= animal.product_at
                {
                    eggs.push(occupied_cell);
                    sounds.push(animal.sound(tick, AnimalSound::Egg));
                    animal.product_at = tick.saturating_add(WORLD_DAY_TICKS / 8);
                }
            }
            if second && let Some(visit) = animal.trough_visit {
                let pen_cell = animal.pen_cell_at(world, tick);
                let reachable_in_pen = if let Some(gate) = animal.pen {
                    pens.entry(gate).or_insert_with(|| pens_at(world, gate)).iter().any(|check| {
                        matches!(check, PenCheck::Enclosed(cells) if cells.contains(&pen_cell) && cells.contains(&visit.trough))
                    })
                } else {
                    matches!(enclosed(world, pen_cell), PenCheck::Enclosed(cells) if cells.contains(&visit.trough))
                };
                let cut_off = !visit.available(world, troughs, animal.kind) || !reachable_in_pen;
                let route_blocked = animal
                    .motion
                    .filter(|motion| motion.end() > tick)
                    .is_some_and(|_| {
                        !walk_flat(animal.cell_at(tick), animal.position, |at| {
                            valid_home(world, at, animal.kind)
                        })
                    });
                if cut_off || route_blocked {
                    if animal.motion.is_some_and(|motion| motion.end() > tick) {
                        animal.stop_on_terrain(world, animal.pose(tick, 0.0).feet, tick);
                    }
                    animal.trough_visit = None;
                    animal.roam_after = step_start.saturating_add(24);
                }
            }
            if biting(animal) && animal.can_graze(world) {
                sounds.push(animal.sound(step_start, AnimalSound::Graze));
            }
            if !has_decisions || !can_decide(animal) {
                continue;
            }
            animal.grazing_since = None;
            let blocked_walks = self.blocked_walks.get(&animal.id);
            let can_walk = |from, to| {
                blocked_walks.is_none_or(|walks| {
                    !walks
                        .iter()
                        .any(|walk| walk.until > step_start && (walk.from, walk.to) == (from, to))
                })
            };
            let navigator = animal.navigator(step_start);
            if let Some(motion) = animal.motion
                && motion.end() <= step_start
            {
                let from = horizontal_point(motion.from, motion.from_offset);
                let planned = horizontal_point(animal.position, animal.offset);
                let actual = horizontal_point(navigator.position, navigator.offset);
                let distance = |[x, z]: [f32; 2]| (x - from[0]).hypot(z - from[1]);
                if distance(planned) > 0.25 && distance(actual) < 0.12 {
                    animal.stop_on_terrain(world, animal.pose(step_start, 0.0).feet, step_start);
                    animal.recenter_after_blockage(world, step_start);
                    animal.roam_target = None;
                    animal.trough_visit = None;
                    animal.follow_retry_at = step_start.saturating_add(16);
                    animal.roam_after = step_start.saturating_add(20);
                    continue;
                }
            }
            let pen_cell = animal.pen_cell_at(world, step_start);
            if pen_cell != navigator.position
                && can_walk(navigator.position, pen_cell)
                && route_stand(world, pen_cell, animal.kind, animal.scale())
                && clear_fractional_route(world, navigator, pen_cell, [0; 2], &|at| {
                    land_support(world, at)
                })
            {
                // A fence corner can have an open diagonal pocket but no walkable cardinal tile.
                // Step out of that pocket before planning from the interior tile.
                let start = navigator.position;
                let [x, z] = horizontal_point(start, navigator.offset);
                let [tx, tz] = horizontal_point(pen_cell, [0; 2]);
                let duration = ((tx - x).hypot(tz - z) * ROAM_TICKS_PER_BLOCK)
                    .ceil()
                    .max(2.0) as u8;
                animal.move_to(
                    world,
                    pen_cell,
                    cardinal_direction(start, pen_cell),
                    step_start,
                    duration,
                );
                continue;
            }
            let region = animal.pen.and_then(|gate| {
                let checks = pens.entry(gate).or_insert_with(|| pens_at(world, gate));
                if let Some(region) = checks.iter().find_map(|check| match check {
                    PenCheck::Enclosed(region) if region.contains(&pen_cell) => Some(region),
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

            if let Some(goal) = goal {
                let region = region.or_else(|| {
                    if !follows_player {
                        return None;
                    }
                    let check =
                        player_room.get_or_init(|| enclosed(world, player_goal_cell(player_goal)));
                    check.outline().filter(|cells| cells.contains(&pen_cell))
                });
                if let Some((next, offset)) =
                    follow_step(world, navigator, goal, step_start, region, &can_walk)
                {
                    let [x, z] = horizontal_point(navigator.position, navigator.offset);
                    let [tx, tz] = horizontal_point(next, offset);
                    let distance = (tx - x).hypot(tz - z);
                    let pace = if distance_squared(goal.point, animal.pose(tick, 0.0).feet) > 25.0 {
                        3.6
                    } else {
                        FOLLOW_TICKS_PER_BLOCK
                    };
                    let duration = (distance * pace).ceil().max(2.0) as u8;
                    animal.move_to_offset(
                        world,
                        next,
                        offset,
                        cardinal_direction(animal.position, next),
                        step_start,
                        duration,
                    );
                    animal.roam_after = step_start.saturating_add(u64::from(duration) + 16);
                } else {
                    animal.follow_retry_at = step_start.saturating_add(8);
                }
                continue;
            }

            let [x, _, z] = animal.position.0;
            let roll = hash(seed ^ step_start ^ animal.id.wrapping_mul(79), x, z);
            let local_pen = if animal.domesticated && region.is_none() {
                match enclosed(world, pen_cell) {
                    PenCheck::Enclosed(cells) => Some(cells),
                    _ => None,
                }
            } else {
                None
            };
            let region = region.or(local_pen.as_ref());
            if animal.domesticated && region.is_none() {
                animal.trough_visit = None;
                animal.roam_target = None;
                animal.roam_after = step_start.saturating_add(activity::idle_ticks(false, roll));
                continue;
            }

            let radius = animal.roam_radius(seed);
            let returning = animal.outside_home(seed, step_start);
            let animal_kind = animal.kind;
            let home = [animal.home.0[0], animal.home.0[2]];
            let allowed = |at| {
                at != player_cell
                    && animal.lead.is_none_or(|anchor| match anchor {
                        LeadAnchor::Player => true,
                        LeadAnchor::Fence(fence) => horizontal_span(at, fence) <= 4.0,
                    })
                    && region.map_or_else(
                        || {
                            returning
                                || animal.lead.is_some()
                                || horizontal_distance(at, home) <= radius as u32
                        },
                        |cells| cells.contains(&at),
                    )
                    && route_stand(world, at, animal_kind, navigator.scale())
            };

            animal.trough_visit = animal.trough_visit.filter(|visit| {
                visit.started.is_none()
                    && region.is_some_and(|cells| cells.contains(&visit.trough))
                    && visit.available(world, troughs, animal_kind)
            });
            if animal.roam_target == Some(navigator.position) {
                animal.roam_target = None;
            }
            if returning {
                animal.trough_visit = None;
                animal.roam_target = [0, 1, -1, 2, -2, 3, -3]
                    .into_iter()
                    .filter_map(|dy| animal.home.checked_offset([0, dy, 0]))
                    .find(|&at| allowed(at))
                    .or(Some(animal.home));
            } else if animal.trough_visit.is_none() && animal.roam_target.is_none() {
                match activity::choose(*animal, animal.can_graze(world), roll) {
                    Activity::Rest => {
                        animal.roam_after = step_start.saturating_add(activity::idle_ticks(
                            animal_kind == AnimalKind::Fish,
                            roll,
                        ));
                        continue;
                    }
                    Activity::Graze => {
                        animal.grazing_since = Some(step_start);
                        animal.roam_after = step_start.saturating_add(GRAZE_TICKS + 20 + roll % 25);
                        continue;
                    }
                    Activity::VisitTrough => {
                        animal.trough_visit = region.and_then(|cells| {
                            activity::find_visit(navigator, world, troughs, cells, roll, &allowed)
                        });
                        if animal.trough_visit.is_none() {
                            animal.roam_after =
                                step_start.saturating_add(activity::idle_ticks(false, roll));
                            continue;
                        }
                    }
                    Activity::Roam => {
                        animal.roam_target =
                            random_roam_target(navigator, region, radius, roll, &allowed);
                    }
                }
            }

            if let Some(visit) = &mut animal.trough_visit
                && visit.approach == navigator.position
            {
                // Compute the turn from the finishing stride and keep the stance on its own tile.
                let previous_heading = animal.motion.map_or(
                    -f32::from(animal.direction) * std::f32::consts::FRAC_PI_2,
                    |motion| {
                        ((motion.from.0[2] - animal.position.0[2]) as f32)
                            .atan2((animal.position.0[0] - motion.from.0[0]) as f32)
                    },
                );
                visit.from_heading = (previous_heading * 1_000.0).round() as i16;
                visit.started = Some(step_start);
                animal.direction = cardinal_direction(animal.position, visit.trough);
                animal.roam_after = step_start.saturating_add(VISIT_TICKS + 20 + roll % 41);
                continue;
            }

            let target = animal
                .trough_visit
                .map(|visit| visit.approach)
                .or(animal.roam_target);
            if let Some(next) = target.and_then(|goal| {
                roam_waypoint(world, navigator, goal, &allowed, &can_walk, returning)
            }) {
                let from = navigator.position;
                let jitter = [roll as i16, (roll >> 16) as i16].map(|bits| bits % 205);
                let offset = if animal_kind != AnimalKind::Fish
                    && animal.trough_visit.is_none()
                    && clear_fractional_route(world, navigator, next, jitter, &allowed)
                {
                    jitter
                } else {
                    [0; 2]
                };
                let [x, z] = horizontal_point(from, navigator.offset);
                let [tx, tz] = horizontal_point(next, offset);
                let duration = ((tx - x).hypot(tz - z) * ROAM_TICKS_PER_BLOCK).ceil() as u8;
                if offset == [0; 2] {
                    animal.move_to(
                        world,
                        next,
                        cardinal_direction(from, next),
                        step_start,
                        duration,
                    );
                } else {
                    animal.move_to_offset(
                        world,
                        next,
                        offset,
                        cardinal_direction(from, next),
                        step_start,
                        duration,
                    );
                }
            } else {
                animal.trough_visit = None;
                animal.roam_target = None;
                animal.follow_retry_at = step_start.saturating_add(20);
                animal.roam_after = step_start.saturating_add(20 + roll % 41);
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
            for animal in self
                .animals
                .iter_mut()
                .filter(|animal| animal.kind != AnimalKind::Fish)
            {
                let at = animal.pen_cell_at(world, tick);
                if !cells.contains(&at) {
                    continue;
                }
                animal.home = if cells.contains(&animal.position) {
                    animal.position
                } else {
                    at
                };
                animal.roam_target = None;
                animal.trough_visit = None;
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
            animal.trough_visit = None;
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
        self.husbandry.remove_parent(id);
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

    pub(crate) fn attach_lead(&mut self, id: u64, now: u64) -> bool {
        let Some(animal) = self.animals.iter_mut().find(|animal| {
            animal.id == id && animal.kind != AnimalKind::Fish && animal.lead.is_none()
        }) else {
            return false;
        };
        animal.lead = Some(LeadAnchor::Player);
        animal.lured_at = Some(now);
        true
    }

    pub(crate) fn detach_lead(&mut self, id: u64) {
        if let Some(animal) = self.animals.iter_mut().find(|animal| animal.id == id) {
            animal.lead = None;
        }
    }

    pub(crate) fn can_use_lead_post(&self, post: BlockPosition, tick: u64) -> bool {
        self.animals.iter().any(|animal| {
            animal.lead == Some(LeadAnchor::Fence(post)) || animal.can_tie_to(post, tick)
        })
    }

    pub(crate) fn use_lead_post(&mut self, post: BlockPosition, tick: u64) -> (usize, u16) {
        let mut tied = 0;
        for animal in &mut self.animals {
            if animal.can_tie_to(post, tick) {
                animal.lead = Some(LeadAnchor::Fence(post));
                animal.roam_after = tick;
                tied += 1;
            }
        }
        if tied != 0 {
            return (tied, 0);
        }
        let mut released = 0_u16;
        for animal in &mut self.animals {
            if animal.lead == Some(LeadAnchor::Fence(post)) {
                animal.lead = None;
                released = released.saturating_add(1);
            }
        }
        (0, released)
    }

    pub(crate) fn broken_leads(
        &mut self,
        world: &World<DenseSection>,
        player: Player,
        tick: u64,
    ) -> Vec<BlockPosition> {
        let mut dropped = Vec::new();
        for animal in &mut self.animals {
            let Some(anchor) = animal.lead else {
                continue;
            };
            let cell = animal.cell_at(tick);
            if world.block(cell).is_none() {
                continue;
            }
            let snapped = match anchor {
                LeadAnchor::Player => {
                    distance_squared(animal.pose(tick, 0.0).feet, player.feet)
                        > LEAD_BREAK_RANGE * LEAD_BREAK_RANGE
                }
                LeadAnchor::Fence(post) => world.block(post).is_some_and(|state| {
                    let [x, y, z] = post.0.map(|axis| axis as f32);
                    state != crate::content::WOOD_FENCE
                        || distance_squared(animal.pose(tick, 0.0).feet, [x + 0.5, y, z + 0.5])
                            > LEAD_BREAK_RANGE * LEAD_BREAK_RANGE
                }),
            };
            if snapped {
                animal.lead = None;
                dropped.push(cell);
            }
        }
        dropped
    }

    pub(crate) fn slaughter(&mut self, id: u64) -> Option<Animal> {
        let index = self
            .animals
            .iter()
            .position(|animal| animal.id == id && animal.slaughterable())?;
        self.husbandry.remove_parent(id);
        Some(self.animals.swap_remove(index))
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
    route_stand(world, at, kind, 1.0)
}

fn route_stand(
    world: &World<DenseSection>,
    at: BlockPosition,
    kind: AnimalKind,
    scale: f32,
) -> bool {
    if kind == AnimalKind::Fish {
        return world.water_presence(at) == Some(true);
    }
    let [x, y, z] = at.0.map(|axis| axis as f32);
    land_support(world, at)
        && land_body_fits(
            world,
            [
                x + 0.5,
                y - f32::from(foot_drop(world, at, kind)) / 16.0,
                z + 0.5,
            ],
            kind,
            scale,
        )
}

fn land_body_fits(
    world: &World<DenseSection>,
    feet: [f32; 3],
    kind: AnimalKind,
    scale: f32,
) -> bool {
    !crate::collision::collides(
        world,
        crate::collision::body(feet, LAND_RADIUS * scale, kind.height() * scale),
    )
}

fn land_support(world: &World<DenseSection>, at: BlockPosition) -> bool {
    world.block(at).is_some()
        && world.fluid_at(at).is_none()
        && at
            .checked_offset([0, -1, 0])
            .and_then(|below| world.block(below))
            .is_some_and(|ground| is_solid(ground) && !is_leaves(ground))
}

enum PenCheck {
    Enclosed(BTreeSet<BlockPosition>),
    OpenGate(BTreeSet<BlockPosition>),
    Open,
    Unloaded,
}

impl PenCheck {
    fn outline(&self) -> Option<&BTreeSet<BlockPosition>> {
        match self {
            Self::Enclosed(cells) | Self::OpenGate(cells) => Some(cells),
            Self::Open | Self::Unloaded => None,
        }
    }
}

fn pens_at(world: &World<DenseSection>, gate: BlockPosition) -> [PenCheck; 2] {
    let Some(state) = world.block(gate) else {
        return [PenCheck::Unloaded, PenCheck::Unloaded];
    };
    let Some(gate_state) = crate::fence::Gate::at(state) else {
        return [PenCheck::Open, PenCheck::Open];
    };
    let front = gate_state.normal();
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
    let mut has_open_gate = false;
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
            has_open_gate |= gate.open;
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
        if !supported.is_some_and(is_solid)
            || !(state == AIR
                || is_plant(state)
                || crate::content::is_trough(state)
                || crate::content::is_manure_tray(state)
                || crate::content::is_chicken_nest(state))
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
        if has_open_gate {
            PenCheck::OpenGate(cells)
        } else {
            PenCheck::Enclosed(cells)
        }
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
    can_walk: &impl Fn(BlockPosition, BlockPosition) -> bool,
    approach_unreachable: bool,
) -> Option<BlockPosition> {
    let start = animal.position;
    let floor = foot_drop(world, start, animal.kind);
    let clear = |to: BlockPosition| {
        start.0[1] == to.0[1]
            && walk_flat(start, to, |at| {
                can_walk(start, at) && allowed(at) && foot_drop(world, at, animal.kind) == floor
            })
    };
    if start == goal || (!allowed(goal) && !approach_unreachable) {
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
            break;
        }
        if came_from.len() >= MAX_ROUTE_CELLS {
            break;
        }
        for [dx, dz] in NEARBY[1..].iter().copied() {
            let neighbor = navigation_neighbor(world, animal.kind, at, dx, dz, &|next| {
                allowed(next) && can_walk(at, next)
            });
            if let Some(neighbor) = neighbor
                && let std::collections::btree_map::Entry::Vacant(entry) = came_from.entry(neighbor)
            {
                entry.insert(at);
                visit.push_back(neighbor);
            }
        }
    }
    let destination = if came_from.contains_key(&goal) {
        goal
    } else if approach_unreachable {
        let score =
            |at: BlockPosition| horizontal_span(at, goal) + at.0[1].abs_diff(goal.0[1]) as f32;
        came_from
            .keys()
            .copied()
            .filter(|&at| score(at) < score(start))
            .min_by(|&a, &b| score(a).total_cmp(&score(b)))?
    } else {
        return None;
    };
    let mut route = Vec::new();
    let mut at = destination;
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
    Some(next)
}

// A rise must finish before the footprint reaches the upper tile. A drop
// starts after the trailing edge of the footprint has left that tile.
fn step_progress(
    from: [f32; 3],
    to: [f32; 3],
    high: BlockPosition,
    radius: f32,
    progress: f32,
) -> [f32; 2] {
    let radius = radius + 1.0 / OFFSET_SCALE;
    let mut enter = 0.0_f32;
    let mut leave = 1.0_f32;
    for axis in [0, 2] {
        let distance = to[axis] - from[axis];
        if distance.abs() > 0.001 {
            let low = high.0[axis] as f32;
            let a = (low - radius - from[axis]) / distance;
            let b = (low + 1.0 + radius - from[axis]) / distance;
            enter = enter.max(a.min(b));
            leave = leave.min(a.max(b));
        }
    }
    let rising = to[1] > from[1];
    let edge = (if rising { enter } else { leave }).clamp(0.0, 1.0);
    let split = edge.clamp(0.2, 0.8);
    let before = (progress / split).min(1.0);
    let after = ((progress - split) / (1.0 - split)).max(0.0);
    let height = if rising { before } else { after };
    [
        edge * before + (1.0 - edge) * after,
        height * height * (3.0 - 2.0 * height),
    ]
}

fn horizontal_point(position: BlockPosition, offset: [i16; 2]) -> [f32; 2] {
    let [x, _, z] = position.0;
    [
        x as f32 + 0.5 + f32::from(offset[0]) / OFFSET_SCALE,
        z as f32 + 0.5 + f32::from(offset[1]) / OFFSET_SCALE,
    ]
}

fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.into_iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum()
}

fn clear_fractional_route(
    world: &World<DenseSection>,
    animal: Animal,
    next: BlockPosition,
    offset: [i16; 2],
    allowed: &impl Fn(BlockPosition) -> bool,
) -> bool {
    if next.0[1] != animal.position.0[1] {
        return false;
    }
    let [x, z] = horizontal_point(animal.position, animal.offset);
    let [tx, tz] = horizontal_point(next, offset);
    let count = ((tx - x).hypot(tz - z) * 8.0).ceil().max(1.0) as u32;
    (1..=count).all(|index| {
        let t = index as f32 / count as f32;
        let x = x + (tx - x) * t;
        let z = z + (tz - z) * t;
        let at = BlockPosition([x.floor() as i32, next.0[1], z.floor() as i32]);
        let y = at.0[1] as f32 - f32::from(foot_drop(world, at, animal.kind)) / 16.0;
        (at == animal.position || allowed(at))
            && land_body_fits(world, [x, y, z], animal.kind, animal.scale())
    })
}

fn player_goal_cell(point: [f32; 3]) -> BlockPosition {
    BlockPosition(point.map(|axis| axis.floor() as i32))
}

/// Players can stand on the empty part of a fence tile. Move the navigation
/// target to a walkable spot on their side of its physical shape.
fn follow_target(world: &World<DenseSection>, point: [f32; 3]) -> [f32; 3] {
    let cell = player_goal_cell(point);
    let Some(state) = world.block(cell) else {
        return point;
    };
    if state != crate::content::WOOD_FENCE
        && !crate::fence::Gate::at(state).is_some_and(|gate| !gate.open)
    {
        return point;
    }
    let origin = std::array::from_fn(|axis| point[axis] - cell.0[axis] as f32);
    crate::fence::DIRECTIONS
        .into_iter()
        .filter_map(|side| cell.checked_offset(side))
        .filter(|&at| valid_home(world, at, AnimalKind::Cow))
        .map(|at| {
            let [x, y, z] = at.0.map(|axis| axis as f32);
            [
                point[0].clamp(x + 0.18, x + 0.82),
                y,
                point[2].clamp(z + 0.18, z + 0.82),
            ]
        })
        .filter(|&goal| {
            let delta = std::array::from_fn(|axis| goal[axis] - point[axis]);
            !crate::fence::boxes(|at| world.block(at), cell, state, true).any(|[min, max]| {
                aim_at_shape(origin, delta, min, max).is_some_and(|(hit, _)| hit <= 1.0)
            })
        })
        .min_by(|&a, &b| distance_squared(point, a).total_cmp(&distance_squared(point, b)))
        .unwrap_or(point)
}

#[derive(Clone, Copy)]
struct FollowPoint {
    point: [f32; 3],
    gap: f32,
    press_fence: bool,
}

fn follow_step(
    world: &World<DenseSection>,
    animal: Animal,
    target: FollowPoint,
    tick: u64,
    region: Option<&BTreeSet<BlockPosition>>,
    can_walk: &impl Fn(BlockPosition, BlockPosition) -> bool,
) -> Option<(BlockPosition, [i16; 2])> {
    let [x, y, z] = target.point;
    let [sx, sy, sz] = animal.pose(tick, 0.0).feet;
    let distance = (x - sx).hypot(z - sz);
    let target_cell = player_goal_cell(target.point);
    let across_fence = region.is_some_and(|cells| !cells.contains(&target_cell));
    let gap = if across_fence && target.press_fence {
        0.6
    } else {
        target.gap
    };
    let floor = foot_drop(world, animal.position, animal.kind);
    let post_limit = if let Some(LeadAnchor::Fence(post)) = animal.lead {
        Some((post, horizontal_span(animal.position, post).max(4.0)))
    } else {
        None
    };
    let allowed = |at| {
        at != target_cell
            && post_limit.is_none_or(|(post, range)| horizontal_span(at, post) <= range)
            && route_stand(world, at, animal.kind, animal.scale())
            && region.is_none_or(|cells| cells.contains(&at))
    };
    let direct = across_fence
        || (target_cell.0[1] == animal.position.0[1]
            && walk_flat(animal.position, target_cell, |at| {
                at == target_cell || (allowed(at) && foot_drop(world, at, animal.kind) == floor)
            }));
    if direct && distance <= gap && (y - sy).abs() <= 1.1 {
        return None;
    }
    if direct && distance > gap {
        let quantize = |value: f32| {
            ((value.rem_euclid(1.0) - 0.5) * OFFSET_SCALE)
                .round()
                .clamp(-511.0, 511.0) as i16
        };
        for fraction in [1.0, 0.5, 0.25, 0.125] {
            let step = (distance - gap).min(1.25) * fraction;
            let tx = sx + (x - sx) / distance * step;
            let tz = sz + (z - sz) / distance * step;
            let candidates = [[tx, tz], [tx, sz], [sx, tz]];
            let tested = if across_fence {
                candidates.as_slice()
            } else {
                &candidates[..1]
            };
            for &[tx, tz] in tested {
                let next =
                    BlockPosition([tx.floor() as i32, animal.position.0[1], tz.floor() as i32]);
                let offset = [quantize(tx), quantize(tz)];
                if (next != animal.position || offset != animal.offset)
                    && allowed(next)
                    && clear_fractional_route(world, animal, next, offset, &|at| {
                        can_walk(animal.position, at)
                            && allowed(at)
                            && foot_drop(world, at, animal.kind) == floor
                    })
                {
                    return Some((next, offset));
                }
            }
        }
    }

    let start = animal.position;
    let score = |at| {
        let [ax, az] = horizontal_point(at, [0; 2]);
        (ax - x).hypot(az - z)
    };
    let adjacent = NEARBY[1..]
        .iter()
        .copied()
        .filter_map(|[dx, dz]| {
            navigation_neighbor(world, animal.kind, start, dx, dz, &|next| {
                allowed(next) && can_walk(start, next)
            })
        })
        .filter(|&at| score(at) + 0.14 < distance)
        .min_by(|&a, &b| score(a).total_cmp(&score(b)));
    if across_fence {
        return adjacent.map(|at| (at, [0; 2]));
    }

    let near = |at: BlockPosition| {
        let [ax, az] = horizontal_point(at, [0; 2]);
        at != target_cell
            && (ax - x).hypot(az - z) <= gap
            && at.0[1] == target_cell.0[1]
            && walk_flat(at, target_cell, |cell| cell == target_cell || allowed(cell))
    };
    let mut visited = BTreeSet::from([start]);
    let mut queue = VecDeque::from([(start, start, 0)]);
    let mut closest = None;
    while let Some((at, first, depth)) = queue.pop_front() {
        if at != start && near(at) {
            return Some((first, [0; 2]));
        }
        let gap = score(at);
        if at != start && gap + 0.15 < distance && closest.is_none_or(|(_, best)| gap < best) {
            closest = Some((first, gap));
        }
        if depth >= 16 || visited.len() >= MAX_ROUTE_CELLS {
            continue;
        }
        for [dx, dz] in NEARBY[1..].iter().copied() {
            if let Some(next) = navigation_neighbor(world, animal.kind, at, dx, dz, &|next| {
                allowed(next) && can_walk(at, next)
            }) && visited.insert(next)
            {
                queue.push_back((next, if at == start { next } else { first }, depth + 1));
            }
        }
    }
    closest.map(|(first, _)| (first, [0; 2]))
}

fn navigation_neighbor(
    world: &World<DenseSection>,
    kind: AnimalKind,
    at: BlockPosition,
    dx: i32,
    dz: i32,
    allowed: &impl Fn(BlockPosition) -> bool,
) -> Option<BlockPosition> {
    let horizontal = at.checked_offset([dx, 0, dz])?;
    if dx != 0 && dz != 0 {
        let floor = foot_drop(world, at, kind);
        let level = |cell| allowed(cell) && foot_drop(world, cell, kind) == floor;
        return walk_flat(at, horizontal, level).then_some(horizontal);
    }
    [0, 1, -1]
        .into_iter()
        .filter_map(|dy| at.checked_offset([dx, dy, dz]))
        .find(|&next| allowed(next))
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
        for tick in 0..32 {
            wildlife.track(
                1122,
                tick,
                player,
                &world,
                |_, _| None,
                [wheat, None],
                &mut Vec::new(),
                &Troughs::default(),
                true,
            );
        }
        assert!(!matches!(
            enclosed(&world, wildlife.animals()[0].cell_at(32)),
            PenCheck::Enclosed(_)
        ));
        assert!(!wildlife.settle_pen(&world, gate, 32));

        world
            .apply(&[BlockEdit {
                position: gate,
                state: GATE_X_OPEN,
            }])
            .unwrap();
        for tick in 32..160 {
            wildlife.track(
                1122,
                tick,
                player,
                &world,
                |_, _| None,
                [wheat, None],
                &mut Vec::new(),
                &Troughs::default(),
                true,
            );
        }
        let inside = wildlife.animals()[0].cell_at(160);
        assert!((5..=7).contains(&inside.0[2]));
        world
            .apply(&[BlockEdit {
                position: gate,
                state: GATE_X,
            }])
            .unwrap();
        assert!(wildlife.settle_pen(&world, gate, 160));
        let settled = wildlife.animals()[0];
        assert_eq!(settled.id, id);
        assert_eq!(settled.pen(), Some(gate));
        assert_eq!(settled.home, inside);
        let hay = Some(Stack::new(Item::DryGrass, 1));

        for x in [5, 7] {
            let sheep = wildlife.spawn(AnimalKind::Sheep, BlockPosition([x, 1, 7]), 160, false);
            sheep.pen = Some(gate);
            sheep.domesticated = true;
        }
        let outside = Player {
            feet: [6.5, 1.0, 0.8],
            ..player
        };
        for tick in 161..=250 {
            wildlife.step_contacts(outside, &world, tick);
            wildlife.track(
                1122,
                tick,
                outside,
                &world,
                |_, _| None,
                [hay, None],
                &mut Vec::new(),
                &Troughs::default(),
                true,
            );
        }
        let crowd = wildlife
            .animals()
            .iter()
            .map(|sheep| sheep.pose(251, 0.0).feet);
        assert!(crowd.clone().any(|[_, _, z]| z < 5.5));
        assert!(
            crowd
                .clone()
                .all(|[x, _, z]| (x - 6.5).abs() < 1.1 && (4.765..=6.55).contains(&z)),
            "{:?}",
            crowd.clone().collect::<Vec<_>>()
        );
        assert!(
            crowd
                .clone()
                .skip(1)
                .any(|feet| distance_squared(feet, crowd.clone().next().unwrap()) > 0.04)
        );
        world
            .apply(&[BlockEdit {
                position: gate,
                state: GATE_X_OPEN,
            }])
            .unwrap();
        wildlife.release_gate(gate);
        for tick in 251..=320 {
            wildlife.track(
                1122,
                tick,
                outside,
                &world,
                |_, _| None,
                [wheat, None],
                &mut Vec::new(),
                &Troughs::default(),
                true,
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
        wildlife.track(
            0,
            0,
            player,
            &world,
            |_, _| None,
            [wheat, None],
            &mut Vec::new(),
            &Troughs::default(),
            true,
        );
        let first = wildlife.animals[0];
        let end = first.motion.unwrap().end();
        let arriving = first.pose(end, 0.0);
        wildlife.track(
            0,
            end - 1,
            player,
            &world,
            |_, _| None,
            [wheat, None],
            &mut Vec::new(),
            &Troughs::default(),
            true,
        );
        let second = wildlife.animals[0];
        let starting = second.pose(end, 0.0);
        assert_eq!(starting.feet, arriving.feet);
        assert_ne!(starting.feet[0].fract(), 0.5);
        assert_eq!(starting.stride, arriving.stride);
        assert!((starting.gait - arriving.gait.rem_euclid(std::f32::consts::TAU)).abs() < 0.002);
        assert!(second.pose(second.motion.unwrap().end(), 0.0).feet[0] > starting.feet[0]);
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
            wildlife.track(
                0,
                tick,
                player,
                &world,
                |_, _| None,
                [None, None],
                &mut Vec::new(),
                &Troughs::default(),
                true,
            );
        }
        let animal = wildlife.animals[0];
        assert_eq!(animal.roam_target, Some(goal));
        assert_ne!(animal.position, origin);
        let pose = animal.pose(50, 0.0);
        assert!(pose.feet[0] > 5.0 && pose.feet[2] > 9.0);
        assert!(pose.heading < -0.2 && pose.heading > -0.7);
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
            wildlife.track(
                0,
                tick,
                player,
                &world,
                |_, _| None,
                [None, None],
                &mut Vec::new(),
                &Troughs::default(),
                true,
            );
            let animal = wildlife.animals[0];
            assert_ne!(animal.cell_at(tick + 1), wall);
            if animal.cell_at(tick + 1) == goal {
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
    fn pigs_pass_below_a_low_canopy_and_replan_when_home_is_blocked() {
        let mut world = flat_walkway();
        let home = BlockPosition([5, 1, 5]);
        let start = BlockPosition([4, 1, 5]);
        let leaves = crate::content::LEAVES;
        world
            .apply(&[crate::BlockEdit {
                position: home.checked_offset([0, 1, 0]).unwrap(),
                state: leaves,
            }])
            .unwrap();

        let mut wildlife = Wildlife::default();
        let pig = *wildlife.spawn(AnimalKind::Pig, start, 0, false);
        assert!(valid_home(&world, home, AnimalKind::Pig));
        assert!(!valid_home(&world, home, AnimalKind::Cow));
        assert_eq!(
            roam_waypoint(
                &world,
                pig,
                home,
                &|at| valid_home(&world, at, AnimalKind::Pig),
                &|_, _| true,
                false
            ),
            Some(home)
        );

        world
            .apply(&[crate::BlockEdit {
                position: home,
                state: crate::content::LOG,
            }])
            .unwrap();
        let away = BlockPosition([2, 1, 5]);
        let pig = *wildlife.spawn(AnimalKind::Pig, away, 0, false);
        let next = roam_waypoint(
            &world,
            pig,
            home,
            &|at| valid_home(&world, at, AnimalKind::Pig),
            &|_, _| true,
            true,
        )
        .expect("reachable approach");
        assert_ne!(next, home);
        assert!(horizontal_span(next, home) < horizontal_span(away, home));
        assert!(valid_home(&world, next, AnimalKind::Pig));
    }

    #[test]
    fn lured_animal_stays_on_the_players_side_of_the_fence_with_open_gate() {
        use crate::{
            BlockEdit,
            content::{GATE_X_OPEN, WOOD_FENCE},
        };
        let mut world = flat_walkway();
        let gate = BlockPosition([6, 1, 4]);
        let mut perimeter = Vec::new();
        for x in 4..=8 {
            for z in 4..=8 {
                if x == 4 || x == 8 || z == 4 || z == 8 {
                    let position = BlockPosition([x, 1, z]);
                    let state = if position == gate {
                        GATE_X_OPEN
                    } else {
                        WOOD_FENCE
                    };
                    perimeter.push(BlockEdit { position, state });
                }
            }
        }
        world.apply(&perimeter).unwrap();

        let mut player = crate::Game::courtyard().player();
        player.feet = [8.06, 1.0, 6.50];
        assert_eq!(
            player_goal_cell(follow_target(&world, player.feet)),
            BlockPosition([7, 1, 6])
        );
        assert_eq!(
            player_goal_cell(follow_target(&world, [8.93, 1.0, 6.50])),
            BlockPosition([9, 1, 6])
        );
        let mut wildlife = Wildlife::default();
        wildlife.spawn(AnimalKind::Sheep, BlockPosition([5, 1, 5]), 0, false);

        for tick in 0..100 {
            wildlife.track(
                1122,
                tick,
                player,
                &world,
                |_, _| None,
                [Some(Stack::new(Item::DryGrass, 1)), None],
                &mut Vec::new(),
                &Troughs::default(),
                true,
            );
            let [x, _, z] = wildlife.animals()[0].cell_at(tick + 1).0;
            assert!((5..=7).contains(&x) && (5..=7).contains(&z));
        }
        let sheep = wildlife.animals()[0];
        let goal = follow_target(&world, player.feet);
        let reached = distance_squared(sheep.pose(100, 0.0).feet, goal).sqrt();
        assert!(reached <= FOLLOW_GAP + 0.01, "{reached}");
        assert!(sheep.pose(100, 0.0).feet[0] > 5.7);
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
        wildlife.track(
            0,
            0,
            player,
            &world,
            |_, _| None,
            [None, None],
            &mut Vec::new(),
            &Troughs::default(),
            true,
        );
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
        assert!(cow.can_graze(&world));
        cow.grazing_since = Some(1);
        cow.roam_after = 100;
        let sheep = wildlife.spawn(AnimalKind::Sheep, BlockPosition([7, 1, 5]), 0, false);
        sheep.roam_after = 0;
        sheep.roam_target = Some(sheep.position);
        let seed = (0..64)
            .find(|seed| hash(seed ^ 1 ^ sheep.id.wrapping_mul(79), 7, 5) % 100 >= 76)
            .unwrap();
        let mut player = crate::Game::courtyard().player();
        player.feet = [11.5, 1.0, 8.5];
        let mut sounds = Vec::new();
        for tick in 0..=10 {
            wildlife.track(
                seed,
                tick,
                player,
                &world,
                |_, _| None,
                [None, None],
                &mut sounds,
                &Troughs::default(),
                true,
            );
        }
        assert_eq!(wildlife.animals[0].pose(8, 0.0).grazing, 1.0);
        assert_eq!(wildlife.animals[0].pose(8, 0.0).stride, 0.0);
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
    fn idle_is_an_independent_activity_with_a_visible_pause() {
        let world = flat_walkway();
        let mut wildlife = Wildlife::default();
        let animal = wildlife.spawn(AnimalKind::Cow, BlockPosition([7, 1, 5]), 0, false);
        animal.roam_after = 0;
        let seed = (0..64)
            .find(|seed| {
                (55..76).contains(&(hash(seed ^ 1 ^ animal.id.wrapping_mul(79), 7, 5) % 100))
            })
            .unwrap();
        let mut player = crate::Game::courtyard().player();
        player.feet = [11.5, 1.0, 8.5];
        for tick in 0..59 {
            wildlife.track(
                seed,
                tick,
                player,
                &world,
                |_, _| None,
                [None, None],
                &mut Vec::new(),
                &Troughs::default(),
                true,
            );
            assert_eq!(wildlife.animals[0].position, BlockPosition([7, 1, 5]));
            assert_eq!(wildlife.animals[0].pose(tick, 0.0).stride, 0.0);
            assert_eq!(wildlife.animals[0].pose(tick, 0.0).grazing, 0.0);
        }
        assert!(wildlife.animals[0].roam_after >= 61);
    }

    #[test]
    fn adult_visits_only_a_reachable_match_and_never_spends_trough_stock() {
        use crate::{
            BlockEdit,
            content::{FEED_TROUGH, GATE_X, WATER_TROUGH, WOOD_FENCE},
            husbandry::{FeedFamily, TroughContents},
        };
        let mut world = flat_walkway();
        let gate = BlockPosition([6, 1, 3]);
        let feed = BlockPosition([8, 1, 7]);
        let wrong_feed = BlockPosition([6, 1, 5]);
        let outside_water = BlockPosition([7, 1, 11]);
        let start = BlockPosition([5, 1, 6]);
        let mut edits = Vec::new();
        for x in 3..=10 {
            for z in 3..=10 {
                if x == 3 || x == 10 || z == 3 || z == 10 {
                    let position = BlockPosition([x, 1, z]);
                    edits.push(BlockEdit {
                        position,
                        state: if position == gate { GATE_X } else { WOOD_FENCE },
                    });
                }
            }
        }
        edits.extend([
            BlockEdit {
                position: feed,
                state: FEED_TROUGH,
            },
            BlockEdit {
                position: wrong_feed,
                state: FEED_TROUGH,
            },
            BlockEdit {
                position: outside_water,
                state: WATER_TROUGH,
            },
        ]);
        world.apply(&edits).unwrap();
        let mut troughs = Troughs::default();
        troughs.set(
            feed,
            Some(TroughContents::Feed {
                family: FeedFamily::Hay,
                points: 50,
            }),
        );
        troughs.set(
            wrong_feed,
            Some(TroughContents::Feed {
                family: FeedFamily::Mash,
                points: 50,
            }),
        );
        troughs.set(outside_water, Some(TroughContents::Water(100)));
        let initial_stock = troughs.clone();
        let mut wildlife = Wildlife::default();
        let animal = wildlife.spawn(AnimalKind::Cow, start, 0, false);
        animal.domesticated = true;
        animal.pen = Some(gate);
        animal.roam_after = 0;
        let seed = (0..64)
            .find(|seed| {
                hash(
                    seed ^ 1 ^ animal.id.wrapping_mul(79),
                    start.0[0],
                    start.0[2],
                ) % 100
                    >= 75
            })
            .unwrap();
        let mut player = crate::Game::courtyard().player();
        player.feet = [12.5, 1.0, 12.5];
        let region = match enclosed(&world, start) {
            PenCheck::Enclosed(region) => region,
            _ => panic!("test pen should be closed"),
        };
        let mut arrival = None;
        for tick in 0..260 {
            wildlife.track(
                seed,
                tick,
                player,
                &world,
                |_, _| None,
                [None, None],
                &mut Vec::new(),
                &troughs,
                true,
            );
            let animal = wildlife.animals[0];
            assert!(region.contains(&animal.cell_at(tick)));
            if let Some(visit) = animal.trough_visit {
                assert_eq!(visit.trough, feed);
                assert_eq!(visit.action, TroughAction::Feed);
                if let Some(started) = visit.started {
                    assert_eq!(animal.direction, cardinal_direction(visit.approach, feed));
                    assert_eq!(animal.position, visit.approach);
                    assert_eq!(animal.pose(started + 15, 0.0).stride, 0.0);
                    assert_eq!(animal.pose(started + 15, 0.0).feeding, 1.0);
                    assert_eq!(animal.pose(started + 15, 0.0).drinking, 0.0);
                    arrival = Some(started);
                    break;
                }
            }
        }
        let arrival = arrival.expect("animal reaches the matching feed sector");
        assert_eq!(troughs, initial_stock);
        world
            .apply(&[BlockEdit {
                position: feed,
                state: AIR,
            }])
            .unwrap();
        let next_second = (arrival + 15).div_ceil(20) * 20;
        wildlife.track(
            seed,
            next_second,
            player,
            &world,
            |_, _| None,
            [None, None],
            &mut Vec::new(),
            &troughs,
            true,
        );
        assert!(wildlife.animals[0].trough_visit.is_none());
        assert_eq!(wildlife.animals[0].pose(next_second + 1, 0.0).feeding, 0.0);
        assert_eq!(troughs, initial_stock);
    }

    #[test]
    fn a_contact_shifted_animal_chooses_the_mixed_pens_reachable_feeder() {
        use crate::{
            BlockEdit,
            content::{FEED_TROUGH, GATE_X, WOOD_FENCE},
            husbandry::{FeedFamily, TroughContents},
        };
        let mut world = flat_walkway();
        let gate = BlockPosition([5, 1, 3]);
        let near = BlockPosition([4, 1, 6]);
        let far = BlockPosition([8, 1, 6]);
        let mut edits: Vec<_> = (3..=10)
            .flat_map(|x| {
                (3..=10).filter_map(move |z| {
                    (x == 3 || x == 10 || z == 3 || z == 10).then(|| {
                        let position = BlockPosition([x, 1, z]);
                        BlockEdit {
                            position,
                            state: if position == gate { GATE_X } else { WOOD_FENCE },
                        }
                    })
                })
            })
            .collect();
        edits.extend((4..10).map(|z| BlockEdit {
            position: BlockPosition([6, 1, z]),
            state: FEED_TROUGH,
        }));
        edits.extend([near, far].map(|position| BlockEdit {
            position,
            state: FEED_TROUGH,
        }));
        world.apply(&edits).unwrap();

        let mut troughs = Troughs::default();
        for (at, family) in [
            (near, FeedFamily::Hay),
            (far, FeedFamily::Hay),
            (BlockPosition([6, 1, 6]), FeedFamily::Mash),
        ] {
            troughs.set(at, Some(TroughContents::Feed { family, points: 20 }));
        }
        let mut wildlife = Wildlife::default();
        let animal = wildlife.spawn(AnimalKind::Cow, BlockPosition([7, 1, 6]), 0, false);
        animal.domesticated = true;
        animal.pen = Some(gate);
        animal.roam_after = 0;
        // The saved route anchor remains on the other side after the player
        // installs troughs between it and the animal's displaced body.
        animal.offset = [-410, 0];
        animal.contact = contact::Motion::stationary_shift([-1350, 0]);
        assert_eq!(animal.cell_at(0), BlockPosition([5, 1, 6]));
        let seed = (0..128)
            .find(|seed| hash(seed ^ 1 ^ animal.id.wrapping_mul(79), 7, 6) % 100 >= 75)
            .unwrap();
        let mut player = crate::Game::courtyard().player();
        player.feet = [12.5, 1.0, 12.5];
        wildlife.track(
            seed,
            0,
            player,
            &world,
            |_, _| None,
            [None, None],
            &mut Vec::new(),
            &troughs,
            true,
        );
        let visit = wildlife.animals[0]
            .trough_visit
            .expect("reachable feed remains on the animal's side");
        assert_eq!(visit.trough, near);
        assert_eq!(visit.action, TroughAction::Feed);
        assert_eq!(visit.started, Some(1));
    }

    #[test]
    fn an_animal_inside_a_closed_gate_is_displaced_and_contacts_push_both_bodies() {
        let mut world = flat_walkway();
        let at = BlockPosition([5, 1, 5]);
        world
            .apply(&[crate::BlockEdit {
                position: at,
                state: crate::content::GATE_X,
            }])
            .unwrap();
        let mut wildlife = Wildlife::default();
        wildlife.spawn(AnimalKind::Sheep, at, 0, false);
        let mut player = crate::Game::courtyard().player();
        player.feet = [8.5, 1.0, 5.5];
        wildlife.step_contacts(player, &world, 0);
        let moved = wildlife.animals[0].pose(1, 0.0).feet;
        assert_ne!(moved, [5.5, 1.0, 5.5]);
        assert!(!crate::collision::collides(
            &world,
            crate::collision::body(moved, 0.14, AnimalKind::Sheep.height()),
        ));

        let bare = flat_walkway();
        let mut crowd = Wildlife::default();
        crowd.spawn(AnimalKind::Sheep, at, 0, false);
        player.feet = [5.2, 1.0, 5.5];
        let response = crowd.step_contacts(player, &bare, 0);
        assert!(response[0] < 0.0);
        assert!(crowd.animals[0].pose(1, 0.0).feet[0] > 5.5);
    }

    #[test]
    fn a_terrain_edit_is_blocked_when_it_would_trap_an_animal() {
        let mut world = flat_walkway();
        let at = BlockPosition([5, 1, 5]);
        let mut wildlife = Wildlife::default();
        wildlife.spawn(AnimalKind::Sheep, at, 0, false);
        let edit = crate::BlockEdit {
            position: at,
            state: crate::content::STONE,
        };
        assert!(!wildlife.edit_traps(&world, edit, 0));
        let walls = crate::fence::DIRECTIONS.map(|dir| crate::BlockEdit {
            position: at.checked_offset(dir).unwrap(),
            state: crate::content::STONE,
        });
        world.apply(&walls).unwrap();
        assert!(wildlife.edit_traps(&world, edit, 0));
    }

    #[test]
    fn tempted_animals_can_share_a_diagonal_route_and_push_each_other_apart() {
        let world = flat_walkway();
        let mut wildlife = Wildlife::default();
        let start = BlockPosition([5, 1, 5]);
        for _ in 0..6 {
            wildlife.spawn(AnimalKind::Sheep, start, 0, false);
        }
        let mut player = crate::Game::courtyard().player();
        player.feet = [10.7, 1.0, 8.9];
        let bait = Some(Stack::new(Item::DryGrass, 1));
        wildlife.step_contacts(player, &world, 0);
        let first = wildlife.animals[0].pose(1, 0.0).feet;
        let second = wildlife.animals[1].pose(1, 0.0).feet;
        let distance = distance_squared(first, second);
        assert!(distance > 0.0 && distance < 0.74_f32.powi(2));
        let interpolated = wildlife.animals[0].render_pose(1, 0.5).feet;
        assert!(
            distance_squared(interpolated, [5.5, 1.0, 5.5])
                < distance_squared(first, [5.5, 1.0, 5.5])
        );
        for tick in 1..100 {
            wildlife.step_contacts(player, &world, tick);
            wildlife.track(
                22,
                tick,
                player,
                &world,
                |_, _| None,
                [None, bait],
                &mut Vec::new(),
                &Troughs::default(),
                true,
            );
        }
        for animal in &wildlife.animals {
            let feet = animal.pose(100, 0.0).feet;
            assert!(feet[0] > 7.5 && feet[2] > 6.7, "{feet:?}");
        }
        assert!(wildlife.animals.iter().any(|animal| {
            distance_squared(
                wildlife.animals[0].pose(100, 0.0).feet,
                animal.pose(100, 0.0).feet,
            ) > 0.04
        }));
    }

    #[test]
    fn contact_cannot_push_animals_into_a_fence_and_a_taut_post_reels_in_idle_livestock() {
        let mut world = flat_walkway();
        use crate::content::WOOD_FENCE;
        let fence = BlockPosition([6, 1, 4]);
        let post = BlockPosition([12, 1, 8]);
        world
            .apply(&[fence, post].map(|position| crate::BlockEdit {
                position,
                state: WOOD_FENCE,
            }))
            .unwrap();
        let player = Player {
            feet: [9.5, 1.0, 4.5],
            ..crate::Game::runtime_lab().player()
        };
        let mut crowd = Wildlife::default();
        let a = crowd.spawn(AnimalKind::Cow, BlockPosition([5, 1, 4]), 0, false);
        a.offset = [365, 0];
        let b = crowd.spawn(AnimalKind::Cow, BlockPosition([5, 1, 4]), 0, false);
        b.offset = [128, 0];
        for tick in 0..24 {
            crowd.step_contacts(player, &world, tick);
            for animal in &crowd.animals {
                let feet = animal.pose(tick + 1, 0.0).feet;
                assert!(feet[0] <= 6.375 - 0.14 * animal.scale(), "{feet:?}");
            }
        }
        assert!(crowd.animals[1].pose(24, 0.0).feet[0] < 5.5);

        let mut wildlife = Wildlife::default();
        let sheep = wildlife.spawn(AnimalKind::Sheep, BlockPosition([6, 1, 8]), 0, false);
        sheep.domesticated = true;
        sheep.lead = Some(LeadAnchor::Fence(post));
        sheep.roam_after = 9_000;
        for tick in 0..90 {
            wildlife.step_contacts(player, &world, tick);
            wildlife.track(
                22,
                tick,
                player,
                &world,
                |_, _| None,
                [None; 2],
                &mut Vec::new(),
                &Troughs::default(),
                true,
            );
        }
        let sheep = wildlife.animals[0];
        assert!(sheep.pose(90, 0.0).feet[0] > 8.75);
        assert_eq!(sheep.lead(), Some(LeadAnchor::Fence(post)));
        assert!(wildlife.valid());
    }

    #[test]
    fn opposing_animals_keep_walking_through_a_narrow_crossing() {
        let mut world = flat_walkway();
        let walls = (2..=10)
            .flat_map(|x| {
                [5, 7].map(move |z| crate::BlockEdit {
                    position: BlockPosition([x, 1, z]),
                    state: crate::content::STONE,
                })
            })
            .collect::<Vec<_>>();
        world.apply(&walls).unwrap();
        let west = BlockPosition([4, 1, 6]);
        let east = BlockPosition([8, 1, 6]);
        let mut wildlife = Wildlife::default();
        wildlife
            .spawn(AnimalKind::Sheep, west, 0, false)
            .move_to(&world, east, 0, 0, 80);
        wildlife
            .spawn(AnimalKind::Sheep, east, 0, false)
            .move_to(&world, west, 2, 0, 80);
        let mut player = crate::Game::courtyard().player();
        player.feet = [12.5, 1.0, 12.5];

        let mut before = [4.5, 8.5];
        let mut consecutive_stopped = [0; 2];
        let mut max_stopped = [0; 2];
        for tick in 0..80 {
            wildlife.step_contacts(player, &world, tick);
            for (index, animal) in wildlife.animals().iter().enumerate() {
                let after = animal.pose(tick + 1, 0.0).feet[0];
                let sign = if index == 0 { 1.0 } else { -1.0 };
                consecutive_stopped[index] = if (after - before[index]) * sign < 0.01 {
                    consecutive_stopped[index] + 1
                } else {
                    0
                };
                max_stopped[index] = max_stopped[index].max(consecutive_stopped[index]);
                before[index] = after;
            }
        }
        assert!(
            max_stopped.into_iter().all(|ticks| ticks <= 5),
            "{max_stopped:?}, x={before:?}"
        );
        assert!(before[0] >= 8.2 && before[1] <= 4.8, "{before:?}");
    }

    #[test]
    fn two_walkers_cross_right_angles_at_the_same_time() {
        let world = flat_walkway();
        let mut wildlife = Wildlife::default();
        wildlife
            .spawn(AnimalKind::Sheep, BlockPosition([4, 1, 6]), 0, false)
            .move_to(&world, BlockPosition([8, 1, 6]), 0, 0, 80);
        wildlife
            .spawn(AnimalKind::Sheep, BlockPosition([6, 1, 4]), 0, false)
            .move_to(&world, BlockPosition([6, 1, 8]), 1, 0, 80);
        let player = Player {
            feet: [12.5, 1.0, 12.5],
            ..crate::Game::courtyard().player()
        };
        let mut moved_sideways = false;
        for tick in 0..80 {
            wildlife.step_contacts(player, &world, tick);
            let feet = |index: usize, t| wildlife.animals()[index].pose(t, 0.0).feet;
            moved_sideways |= (feet(0, tick + 1)[2] - 6.5).abs() > 0.03;
            moved_sideways |= (feet(1, tick + 1)[0] - 6.5).abs() > 0.03;
            assert!(
                feet(0, tick + 1)[0] > feet(0, tick)[0],
                "first animal stalled at tick {tick}"
            );
            assert!(
                feet(1, tick + 1)[2] > feet(1, tick)[2],
                "second animal stalled at tick {tick}"
            );
        }
        assert!(moved_sideways);
    }

    #[test]
    fn a_chicken_tries_another_step_when_low_leaves_block_the_climb() {
        let mut world = flat_walkway();
        let floor = (6..=10).flat_map(|x| {
            (3..=9).map(move |z| crate::BlockEdit {
                position: BlockPosition([x, 1, z]),
                state: GRASS,
            })
        });
        let start = BlockPosition([5, 1, 6]);
        let blocked = BlockPosition([6, 2, 6]);
        let foil = crate::BlockEdit {
            position: BlockPosition([5, 2, 6]),
            state: crate::content::LEAVES,
        };
        world
            .apply(&floor.chain([foil]).collect::<Vec<_>>())
            .unwrap();
        let player = Player {
            feet: [9.5, 2.0, 6.5],
            ..crate::Game::courtyard().player()
        };
        let seeds = Stack::seeds(crate::SeedLine::standard(crate::CropKind::Wheat), 1);

        for bait in [None, Some(seeds)] {
            let mut wildlife = Wildlife::default();
            let chicken = wildlife.spawn(AnimalKind::Chicken, start, 0, false);
            let id = chicken.id;
            chicken.move_to(&world, blocked, 0, 0, 20);
            chicken.roam_target = Some(BlockPosition([8, 2, 6]));
            chicken.roam_after = 0;

            let mut rejected_climb = false;
            let used_detour =
                (0..120).any(|tick| {
                    wildlife.step_contacts(player, &world, tick);
                    wildlife.track(
                        1122,
                        tick,
                        player,
                        &world,
                        |_, _| None,
                        [bait, None],
                        &mut Vec::new(),
                        &Troughs::default(),
                        true,
                    );
                    if wildlife.blocked_walks.get(&id).is_some_and(|walks| {
                        walks
                            .iter()
                            .any(|walk| walk.from == start && walk.to == blocked)
                    }) {
                        rejected_climb = true;
                        let chicken = wildlife.animals()[0];
                        assert!(!chicken.motion.is_some_and(|leg| {
                            leg.from == start && chicken.position == blocked
                        }));
                    }
                    let [x, y, _] = wildlife.animals()[0].pose(tick + 1, 0.0).feet;
                    x > 6.2 && y == 2.0
                });
            assert!(
                rejected_climb && used_detour,
                "failed to go around for bait={bait:?}"
            );
        }
    }

    #[test]
    fn crossing_a_one_block_step_reaches_both_landing_tiles() {
        let mut world = flat_walkway();
        let upper = (6..=10)
            .flat_map(|x| {
                (3..=10).map(move |z| crate::BlockEdit {
                    position: BlockPosition([x, 1, z]),
                    state: GRASS,
                })
            })
            .collect::<Vec<_>>();
        world.apply(&upper).unwrap();
        let low = BlockPosition([5, 1, 6]);
        let high = BlockPosition([6, 2, 6]);
        let mut wildlife = Wildlife::default();
        wildlife
            .spawn(AnimalKind::Sheep, low, 0, false)
            .move_to(&world, high, 0, 0, 20);
        wildlife
            .spawn(AnimalKind::Sheep, high, 0, false)
            .move_to(&world, low, 2, 0, 20);
        let mut player = crate::Game::courtyard().player();
        player.feet = [12.5, 1.0, 12.5];
        let mut intersected = false;
        for tick in 0..20 {
            wildlife.step_contacts(player, &world, tick);
            for animal in wildlife.animals() {
                for fraction in [0.0, 0.5] {
                    let feet = animal.render_pose(tick + 1, fraction).feet;
                    intersected |= !land_body_fits(&world, feet, animal.kind, animal.scale());
                }
            }
        }
        let upward = wildlife.animals()[0].pose(20, 0.0).feet;
        let downward = wildlife.animals()[1].pose(20, 0.0).feet;
        assert!(
            !intersected
                && upward[0] > 6.2
                && upward[1] == 2.0
                && downward[0] < 5.8
                && downward[1] == 1.0,
            "up={upward:?} down={downward:?} intersected={intersected}"
        );
    }

    #[test]
    fn an_animal_at_the_corner_of_a_step_centers_before_trying_the_exit_again() {
        let mut world = flat_walkway();
        world
            .apply(&[crate::BlockEdit {
                position: BlockPosition([6, 1, 5]),
                state: GRASS,
            }])
            .unwrap();
        let start = BlockPosition([5, 1, 6]);
        let exit = BlockPosition([5, 1, 5]);
        let mut wildlife = Wildlife::default();
        let animal = wildlife.spawn(AnimalKind::Sheep, start, 0, false);
        animal.offset = [442, -336];
        animal.move_to(&world, exit, 3, 0, 16);
        animal.roam_target = Some(exit);
        animal.roam_after = 0;
        let player = Player {
            feet: [12.5, 1.0, 12.5],
            ..crate::Game::courtyard().player()
        };
        wildlife.step_contacts(player, &world, 0);
        assert_eq!(wildlife.animals()[0].position, start);
        assert!(wildlife.animals()[0].motion.is_some());
        for tick in 1..55 {
            wildlife.step_contacts(player, &world, tick);
            wildlife.track(
                1122,
                tick,
                player,
                &world,
                |_, _| None,
                [None; 2],
                &mut Vec::new(),
                &Troughs::default(),
                true,
            );
            let animal = wildlife.animals()[0];
            let feet = animal.pose(tick + 1, 0.0).feet;
            assert!(
                land_body_fits(&world, feet, animal.kind, animal.scale()),
                "{tick}: {feet:?}"
            );
        }
        assert!(wildlife.animals()[0].pose(55, 0.0).feet[2] < 6.0);
    }

    #[test]
    fn fractional_step_keeps_support_and_stops_before_a_new_obstacle() {
        let mut world = flat_walkway();
        let lower = BlockPosition([5, 1, 6]);
        let upper = BlockPosition([6, 1, 6]);
        world
            .apply(&[crate::BlockEdit {
                position: BlockPosition([5, 0, 6]),
                state: crate::content::WOOD_SLAB,
            }])
            .unwrap();
        let mut wildlife = Wildlife::default();
        let animal = wildlife.spawn(AnimalKind::Sheep, lower, 0, false);
        animal.resting_floor = Some(8);
        animal.offset = [340, 0];
        animal.move_to(&world, upper, 0, 0, 20);
        let player = Player {
            feet: [12.5, 1.0, 12.5],
            ..crate::Game::courtyard().player()
        };
        let mut unblocked = wildlife.clone();
        for tick in 0..20 {
            unblocked.step_contacts(player, &world, tick);
            let animal = unblocked.animals()[0];
            for fraction in [0.0, 0.5] {
                let feet = animal.render_pose(tick + 1, fraction).feet;
                assert!(
                    land_body_fits(&world, feet, animal.kind, animal.scale()),
                    "{tick}: {feet:?}"
                );
            }
        }
        assert_eq!(unblocked.animals()[0].pose(20, 0.0).feet, [6.5, 1.0, 6.5]);

        world
            .apply(&[crate::BlockEdit {
                position: upper,
                state: crate::content::STONE,
            }])
            .unwrap();
        for tick in 0..20 {
            wildlife.step_contacts(player, &world, tick);
        }
        let animal = wildlife.animals()[0];
        let feet = animal.pose(20, 0.0).feet;
        assert_eq!(feet[1], 0.5);
        assert!(feet[0] < 6.0 && animal.motion.is_none());
        assert!(land_body_fits(&world, feet, animal.kind, animal.scale()));
        assert!(wildlife.valid());
    }

    #[test]
    fn a_gate_closed_mid_stride_stops_animal_at_its_current_position() {
        let mut world = flat_walkway();
        let gate = BlockPosition([6, 1, 6]);
        let start = BlockPosition([6, 1, 5]);
        let end = BlockPosition([6, 1, 7]);
        let mut wildlife = Wildlife::default();
        let animal = wildlife.spawn(AnimalKind::Sheep, start, 0, false);
        animal.move_to(&world, end, 1, 0, 10);
        world
            .apply(&[crate::BlockEdit {
                position: gate,
                state: crate::content::GATE_X,
            }])
            .unwrap();
        let player = Player {
            feet: [6.5, 1.0, 8.5],
            ..crate::Game::runtime_lab().player()
        };
        for tick in 0..10 {
            wildlife.step_contacts(player, &world, tick);
        }
        let animal = wildlife.animals[0];
        let feet = animal.pose(10, 0.0).feet;
        assert!(feet[2] < 6.375 - LAND_RADIUS * animal.scale(), "{feet:?}");
        assert!(land_body_fits(&world, feet, animal.kind, animal.scale()));
        assert!(animal.motion.is_none());
    }

    #[test]
    fn a_wild_animal_returns_toward_home_after_losing_its_bait() {
        let world = flat_walkway();
        let mut wildlife = Wildlife::default();
        let home = BlockPosition([2, 1, 2]);
        let player = crate::Game::courtyard().player();
        let animal = wildlife.spawn(AnimalKind::Sheep, home, 0, false);
        let lured = BlockPosition([13, 1, 13]);
        animal.position = lured;
        animal.lured_at = Some(0);
        animal.roam_after = 900;
        for tick in 0..120 {
            wildlife.track(
                22,
                tick,
                player,
                &world,
                |_, _| None,
                [None; 2],
                &mut Vec::new(),
                &Troughs::default(),
                true,
            );
        }
        let sheep = wildlife.animals[0];
        assert_eq!(sheep.home, home);
        assert_eq!(sheep.roam_target, Some(home));
        assert!(horizontal_span(sheep.cell_at(120), home) < horizontal_span(lured, home));
    }

    #[test]
    fn leads_keep_their_anchor_and_release_when_the_post_is_gone() {
        let mut world = flat_walkway();
        let mut player = crate::Game::courtyard().player();
        player.feet = [3.0, 1.0, 4.0];
        let post = BlockPosition([6, 1, 4]);
        let cell = BlockPosition([5, 1, 4]);
        world
            .apply(&[crate::BlockEdit {
                position: post,
                state: crate::content::WOOD_FENCE,
            }])
            .unwrap();
        let mut wildlife = Wildlife::default();
        let id = wildlife.spawn(AnimalKind::Sheep, cell, 0, false).id;
        assert!(wildlife.attach_lead(id, 1));
        assert!(wildlife.broken_leads(&world, player, 1200).is_empty());
        assert_eq!(wildlife.use_lead_post(post, 1200), (1, 0));
        assert_eq!(wildlife.animals()[0].lead(), Some(LeadAnchor::Fence(post)));
        player.feet = [1.0, 1.0, 14.0];
        assert!(wildlife.broken_leads(&world, player, 1201).is_empty());
        world
            .apply(&[crate::BlockEdit {
                position: post,
                state: AIR,
            }])
            .unwrap();
        assert_eq!(wildlife.broken_leads(&world, player, 1202), [cell]);
        assert!(wildlife.broken_leads(&world, player, 1203).is_empty());
        assert!(wildlife.attach_lead(id, 1204));
        player.feet = [1.0, 1.0, 18.0];
        assert_eq!(wildlife.broken_leads(&world, player, 1205), [cell]);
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
        from_offset: [0; 2],
        stride_start: 0,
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
