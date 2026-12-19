use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, BlockState, DenseSection, HorizontalFacing, MultiblockDefinition,
    MultiblockPort, RayHit, World,
    brickwork::BrickKind,
    content::{
        DRY_ADOBE, FIRED_ADOBE, Item, KILN_CORE, KILN_CORE_DRY, KILN_CORE_FIRED, KILN_CORE_LIT,
        LARGE_KILN_CORE, LARGE_KILN_CORE_LIT, Stack, WET_ADOBE, kiln_core, large_kiln_core,
    },
    environment::cool_worksite,
    large_kiln::{Chamber, bellows_airflow},
};

const DRY_SECONDS: u16 = 60;
const CHARCOAL_LOAD: u16 = 64;
const BRICKS_PER_CHARCOAL: u16 = 4;
const BRICK_CAPACITY: u8 = 4;
const LIME_TEMPERATURE: u16 = 830;
const CASTING_TEMPERATURE: u16 = 950;

fn firing_duration(vessel: Option<Item>, refractory: bool) -> u16 {
    match (vessel, refractory) {
        (Some(Item::DryBrick), true) => 140,
        (Some(Item::DryBrick), false) => 90,
        (Some(Item::DryPot | Item::DryLargeGrainJar), _) => 280,
        (Some(Item::Limestone), _) => 100,
        (Some(Item::ChargedCrucible), _) => 90,
        _ => 240,
    }
}

fn fired_output(vessel: Item, refractory: bool) -> Item {
    match vessel {
        Item::DryBrick if refractory => Item::RefractoryBrick,
        Item::DryBrick => Item::FiredBrick,
        Item::DryPot => Item::CeramicPot,
        Item::DryDinnerPlate => Item::DinnerPlate,
        Item::DryBakingTray => Item::BakingTray,
        Item::DryRamekin => Item::Ramekin,

        Item::DryLargeGrainJar => Item::LargeGrainJar,
        Item::Limestone => Item::Quicklime,
        Item::ChargedCrucible => Item::CopperToolTip,
        _ => Item::CeramicJar,
    }
}
const SET_SECONDS: u16 = 120;
const AMBIENT: u16 = 20;
const HANDLING: u16 = 40;
const FIRING_TEMPERATURE: u16 = 620;
const REFRACTORY_TEMPERATURE: u16 = 880;
const PAVING_TEMPERATURE: u16 = 760;
const PAVING_SECONDS: u16 = 110;
const BRICK_COOLING_RATE: u16 = 5;
const LOG_FUEL_SECONDS: u16 = 130;
const CHARCOAL_FUEL_SECONDS: u16 = 400;
const HEAT_PER_SECOND: u16 = 50;
const FORCED_DRAFT_HEADROOM: u16 = 80;
const OVERSIZE_HOLD_OFFSET: u16 = 30;

fn natural_fire_limit(charcoal: bool) -> u16 {
    if charcoal { 920 } else { 760 }
}

fn oversized_temperature(charcoal: bool) -> u16 {
    natural_fire_limit(charcoal) + OVERSIZE_HOLD_OFFSET
}

fn firing_temperature(refractory: bool) -> u16 {
    if refractory {
        REFRACTORY_TEMPERATURE
    } else {
        FIRING_TEMPERATURE
    }
}

fn charge_temperature(vessel: Option<Item>, refractory: bool) -> u16 {
    match vessel {
        Some(Item::Limestone) => LIME_TEMPERATURE,
        Some(Item::ChargedCrucible) => CASTING_TEMPERATURE,
        _ => firing_temperature(refractory),
    }
}

fn fuel_seconds(charcoal: bool) -> u16 {
    if charcoal {
        CHARCOAL_FUEL_SECONDS
    } else {
        LOG_FUEL_SECONDS
    }
}

fn batch_fuel(bricks: u16) -> u16 {
    bricks.max(1).div_ceil(BRICKS_PER_CHARCOAL)
}

const REPAIR_FIRE_SECONDS: u16 = 60;
pub(crate) const SHELL_BLOCKS: usize = 11;

pub const KILN_STRUCTURE: MultiblockDefinition<SHELL_BLOCKS> = MultiblockDefinition {
    id: "sandbox:small_kiln",
    controller_block: KILN_CORE,
    controller_item: Item::KilnCore,
    shell_block: WET_ADOBE,
    shell: [
        [-1, -1, 0],
        [0, -1, 0],
        [1, -1, 0],
        [0, -1, 1],
        [-1, 0, 0],
        [1, 0, 0],
        [0, 0, 1],
        [-1, 1, 0],
        [0, 1, 0],
        [1, 1, 0],
        [0, 1, 1],
    ],
    ports: &[MultiblockPort {
        id: "mouth",
        offset: [0; 3],
        face: [0, 0, -1],
        requires_air: true,
    }],
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum Stage {
    Drying,
    SetReady,
    Setting,
    SetCooling,
    Ready,
    Firing,
    Cooling,
    Finished,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum KilnChange {
    SetWalls,
    FinishVessel,
    FinishBricks { refractory: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum RepairStage {
    Drying,
    Ready,
    Setting,
    Cooling,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Repair {
    walls: u16,
    stage: RepairStage,
    elapsed: u16,
    tinder: Option<Item>,
    burning: bool,
}

impl Repair {
    fn new(walls: u16) -> Self {
        Self {
            walls,
            stage: RepairStage::Drying,
            elapsed: 0,
            tinder: None,
            burning: false,
        }
    }

    fn valid(&self) -> bool {
        self.walls != 0
            && self.walls < 1 << SHELL_BLOCKS
            && self.tinder.is_none_or(Item::is_tinder)
            && (!self.burning || self.stage == RepairStage::Setting)
            && match self.stage {
                RepairStage::Drying => self.elapsed < DRY_SECONDS,
                RepairStage::Setting => self.elapsed < REPAIR_FIRE_SECONDS,
                _ => self.elapsed == 0,
            }
    }

    fn insert(&mut self, item: Item) -> Result<&'static str, &'static str> {
        match (self.stage, item) {
            (RepairStage::Ready | RepairStage::Setting, item)
                if item.is_tinder() && !self.burning && self.tinder.is_none() =>
            {
                self.tinder = Some(item);
                Ok("Repair tinder loaded")
            }
            _ => Err("修补面阴干后，装一块木炭和引火物"),
        }
    }

    fn ignite(&mut self, charcoal: &mut u8) -> Result<&'static str, &'static str> {
        if self.tinder.is_none() || self.burning {
            return Err("Load tinder before firing the repair");
        }
        match self.stage {
            RepairStage::Ready if *charcoal > 0 => {
                *charcoal -= 1;
                self.stage = RepairStage::Setting;
            }
            RepairStage::Setting => {}
            _ => return Err("先让修补面阴干，再装一块木炭"),
        }
        self.tinder = None;
        self.burning = true;
        Ok("Kiln repair lit")
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Kiln {
    pub center: BlockPosition,
    front: [i32; 3],
    stage: Stage,
    elapsed: u16,
    temperature: u16,
    fuel: Option<Item>,
    queued: u8,
    burn_left: u16,
    burning: bool,
    tinder: Option<Item>,
    vessel: Option<Item>,
    #[serde(default)]
    mold_sets: u8,
    #[serde(default)]
    glass_charge: bool,
    #[serde(default)]
    pieces_taken: u8,
    #[serde(default)]
    bricks: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brick_kind: Option<BrickKind>,
    #[serde(default)]
    refractory: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    repair: Option<Repair>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chamber: Option<Chamber>,
}

pub struct KilnView {
    pub status: &'static str,
    pub temperature: u16,
    pub progress: Option<f32>,
    pub target_temperature: Option<u16>,
    pub brick_load: Option<(u8, u8)>,
    pub brick_kind: Option<BrickKind>,
    pub brick_hold_left: Option<u16>,
    pub chamber_capacity: Option<(u8, u8)>,
    pub draft_capacity: Option<u8>,
    pub structure: crate::MultiblockBlueprint,
    pub contents: [Option<Stack>; 4],
    pub mold_load: Option<(u8, u8)>,
    pub can_cancel_firing: bool,
}

pub(crate) enum KilnFormation {
    Incomplete { current: u32, maximum: u32 },
    Blocked,
    Formed,
}

impl KilnView {
    pub(crate) fn describe(self, view: &mut crate::inspection::BlockInspection) {
        view.temperature(f32::from(self.temperature));
        view.progress(None, self.progress);
        if let Some((volume, natural)) = self.chamber_capacity {
            view.text(format!("窑室 {volume} 坯 · 自然通风 {natural} 坯"));
            if let Some(assisted) = self.draft_capacity {
                view.text(format!("当前供风可烧 {assisted} 坯"));
            }
        }
        if let Some((current, maximum)) = self.mold_load {
            view.text(format!("陶模 {current}/{maximum} 副"));
        }
        if let Some((current, maximum)) = self.brick_load {
            view.details
                .push(crate::inspection::InspectionDetail::Ratio {
                    label: "砖坯装量",
                    current: u32::from(current),
                    maximum: u32::from(maximum),
                });
        }
        view.items(self.contents, false);
    }
}

impl Kiln {
    pub(crate) fn worksite_temperature(&self) -> u16 {
        self.temperature
    }

    pub fn detect(placed: BlockPosition, world: &World<DenseSection>) -> Option<Self> {
        let (center, facing) = KILN_STRUCTURE.detect(
            placed,
            |center| {
                world
                    .block(center)
                    .and_then(kiln_core)
                    .is_some_and(|(state, _)| state == KILN_CORE)
            },
            |wall| world.block(wall) == Some(WET_ADOBE),
        )?;
        Some(Self::new(center, facing, None))
    }

    pub fn placed_large_core(
        center: BlockPosition,
        state: BlockState,
        world: &World<DenseSection>,
    ) -> Option<Self> {
        let (_, facing) = large_kiln_core(state)?;
        let chamber = Chamber::at(center, facing, world).unwrap_or(Chamber::One);
        Some(Self::new(center, facing, Some(chamber)))
    }

    fn new(center: BlockPosition, facing: HorizontalFacing, chamber: Option<Chamber>) -> Self {
        Self {
            center,
            front: facing.front(),
            stage: if chamber.is_some() {
                Stage::Ready
            } else {
                Stage::Drying
            },
            elapsed: 0,
            temperature: AMBIENT,
            fuel: None,
            queued: 0,
            burn_left: 0,
            burning: false,
            tinder: None,
            vessel: None,
            mold_sets: 0,
            glass_charge: false,
            pieces_taken: 0,
            bricks: 0,
            brick_kind: None,
            refractory: false,
            repair: None,
            chamber,
        }
    }

    pub fn is_large(&self) -> bool {
        self.chamber.is_some()
    }

    pub fn refresh_large_extent(&mut self, world: &World<DenseSection>) {
        if self.is_large()
            && self.stage == Stage::Ready
            && self.vessel.is_none()
            && let Some(chamber) = Chamber::at(self.center, self.facing(), world)
        {
            self.chamber = Some(chamber);
        }
    }

    pub fn can_take_down(&self) -> bool {
        !self.is_large() || self.temperature <= HANDLING
    }

    pub fn loaded(&self, world: &World<DenseSection>) -> bool {
        self.chamber
            .is_none_or(|chamber| chamber.loaded(self.center, self.facing(), world))
    }

    pub fn footprint(&self) -> impl Iterator<Item = BlockPosition> + '_ {
        self.blueprint()
            .cells()
            .filter_map(|(local, _)| self.center.checked_offset(self.facing().rotate(local)))
    }

    pub fn contains_wall(&self, position: BlockPosition) -> bool {
        self.chamber.map_or_else(
            || self.walls().contains(&position),
            |chamber| chamber.matches_wall(self.center, self.facing(), position),
        )
    }

    fn blueprint(&self) -> crate::MultiblockBlueprint {
        self.chamber
            .map_or_else(|| KILN_STRUCTURE.blueprint(), Chamber::blueprint)
    }

    fn brick_capacity(&self, airflow: u8) -> u8 {
        self.chamber
            .map_or(BRICK_CAPACITY, |size| size.usable_capacity(airflow))
    }

    fn physical_brick_capacity(&self) -> u8 {
        self.chamber
            .map_or(BRICK_CAPACITY, Chamber::volume_capacity)
    }

    pub(crate) fn over_natural_capacity(&self) -> bool {
        self.bricks > self.brick_capacity(0)
    }

    pub(crate) fn airflow(
        &self,
        world: &World<DenseSection>,
        irrigation: &crate::farmstead::irrigation::Irrigation,
    ) -> u8 {
        if self.is_large() {
            bellows_airflow(self.center, self.facing(), world, irrigation)
        } else {
            0
        }
    }

    pub(crate) fn needs_air(&self) -> bool {
        self.is_large() && self.stage == Stage::Firing && self.burning
    }
    pub(crate) fn facing(&self) -> HorizontalFacing {
        HorizontalFacing::from_front(self.front).expect("validated kiln front")
    }

    pub fn walls(&self) -> [BlockPosition; SHELL_BLOCKS] {
        KILN_STRUCTURE
            .shell_cells(self.center, self.facing())
            .expect("validated kiln bounds")
    }

    pub fn roof_cells(&self) -> impl Iterator<Item = BlockPosition> + '_ {
        self.walls()
            .into_iter()
            .filter(|at| at.0[1] > self.center.0[1])
    }

    pub fn has_fired_shell(&self) -> bool {
        !matches!(self.stage, Stage::Drying | Stage::SetReady | Stage::Setting)
    }

    pub fn wall_states(&self) -> [BlockState; SHELL_BLOCKS] {
        std::array::from_fn(|wall| {
            if let Some(repair) = &self.repair
                && repair.walls & (1 << wall) != 0
            {
                return match repair.stage {
                    RepairStage::Drying => WET_ADOBE,
                    RepairStage::Ready | RepairStage::Setting => DRY_ADOBE,
                    RepairStage::Cooling => FIRED_ADOBE,
                };
            }
            match self.stage {
                Stage::Drying => WET_ADOBE,
                Stage::SetReady | Stage::Setting => DRY_ADOBE,
                _ => FIRED_ADOBE,
            }
        })
    }

    pub fn core_state(&self, intact: bool) -> BlockState {
        let burning = self
            .repair
            .as_ref()
            .map_or(self.burning, |repair| repair.burning);
        let phase = if self.is_large() {
            if intact && burning {
                LARGE_KILN_CORE_LIT
            } else {
                LARGE_KILN_CORE
            }
        } else if intact && burning {
            KILN_CORE_LIT
        } else {
            match self.stage {
                Stage::Drying => KILN_CORE,
                Stage::SetReady | Stage::Setting => KILN_CORE_DRY,
                _ => KILN_CORE_FIRED,
            }
        };
        phase + self.facing() as BlockState
    }

    pub fn intact(&self, world: &World<DenseSection>) -> bool {
        if let Some(chamber) = self.chamber {
            return world
                .block(self.center)
                .and_then(large_kiln_core)
                .is_some_and(|(_, facing)| facing == self.facing())
                && chamber.formed(self.center, self.facing(), world);
        }
        world.block(self.center).and_then(kiln_core).is_some()
            && KILN_STRUCTURE.ports_clear(self.center, self.facing(), world)
            && self
                .walls()
                .into_iter()
                .zip(self.wall_states())
                .all(|(wall, state)| world.block(wall) == Some(state))
    }

    pub(crate) fn formed_appearance(
        &self,
        world: &World<DenseSection>,
    ) -> Option<(BlockState, HorizontalFacing)> {
        if self.is_large() || self.repair.is_some() {
            return None;
        }
        let (palette, _) = world.block(self.center).and_then(kiln_core)?;
        self.walls()
            .into_iter()
            .zip(self.wall_states())
            .all(|(position, state)| world.block(position) == Some(state))
            .then_some((palette, self.facing()))
    }

    pub fn formation(&self, world: &World<DenseSection>) -> KilnFormation {
        if let Some(chamber) = self.chamber {
            return Self::large_formation(self.center, self.facing(), chamber, world);
        }
        let count = self
            .walls()
            .into_iter()
            .zip(self.wall_states())
            .filter(|&(wall, state)| world.block(wall) == Some(state))
            .count();
        if count != SHELL_BLOCKS {
            KilnFormation::Incomplete {
                current: count as u32 + 1,
                maximum: SHELL_BLOCKS as u32 + 1,
            }
        } else if !KILN_STRUCTURE.ports_clear(self.center, self.facing(), world) {
            KilnFormation::Blocked
        } else {
            KilnFormation::Formed
        }
    }

    pub fn large_formation(
        center: BlockPosition,
        facing: HorizontalFacing,
        chamber: Chamber,
        world: &World<DenseSection>,
    ) -> KilnFormation {
        let walls = chamber.wall_count(center, facing, world);
        let total = chamber.blueprint().shell.len() as u32;
        if walls < total {
            KilnFormation::Incomplete {
                current: walls + 1,
                maximum: total + 1,
            }
        } else if chamber.formed(center, facing, world) {
            KilnFormation::Formed
        } else {
            KilnFormation::Blocked
        }
    }

    pub fn accessed_by(&self, hit: RayHit) -> bool {
        if self.is_large() {
            return crate::large_kiln::mouth(self.center, self.facing(), hit);
        }
        KILN_STRUCTURE
            .clicked_port(self.center, self.facing(), hit)
            .is_some()
    }

    pub fn check_patch(&self) -> Result<(), &'static str> {
        if self.temperature > HANDLING {
            return Err("Let the kiln cool before repairing the wall");
        }
        Ok(())
    }

    pub fn patch(&mut self, at: BlockPosition) {
        if matches!(self.stage, Stage::Drying | Stage::SetReady | Stage::Setting) {
            self.stage = Stage::Drying;
            self.elapsed = 0;
            self.burning = false;
            return;
        }
        let Some(index) = self.walls().iter().position(|&wall| wall == at) else {
            return;
        };
        let previous = self
            .repair
            .take()
            .filter(|repair| repair.stage != RepairStage::Cooling);
        let mut repair =
            Repair::new(previous.as_ref().map_or(0, |repair| repair.walls) | (1 << index));
        if let Some(previous) = previous {
            repair.tinder = previous.tinder;
        }
        self.repair = Some(repair);
        self.burning = false;
    }

    fn mold_capacity(&self, airflow: u8) -> u8 {
        self.brick_capacity(airflow) / crate::glass::CAVITIES
    }

    fn mold_batch(&self) -> bool {
        self.vessel.and_then(crate::glass::casts).is_some()
    }
    fn firing_molds(&self) -> bool {
        self.vessel.and_then(crate::glass::bisque).is_some()
    }
    fn casting(&self) -> bool {
        self.glass_charge && !self.firing_molds()
    }
    fn valid_molds(&self) -> bool {
        (!self.glass_charge
            || (self.is_large()
                && self.mold_sets <= 1
                && (self.vessel.is_none() || self.mold_batch())))
            && (self.pieces_taken == 0
                || (self.casting()
                    && self.stage == Stage::Finished
                    && self.pieces_taken < crate::glass::CAVITIES))
            && if self.mold_batch() {
                (1..=self.physical_brick_capacity() / crate::glass::CAVITIES)
                    .contains(&self.mold_sets)
                    && (self.firing_molds()
                        || self.is_large() && (self.stage == Stage::Ready || self.glass_charge))
                    && !(self.firing_molds()
                        && self.glass_charge
                        && matches!(self.stage, Stage::Finished | Stage::Cooling))
            } else {
                self.mold_sets == 0
            }
    }
    fn load_molds(&mut self, item: Item, offered: u16, airflow: u8) -> Result<u16, &'static str> {
        if self.stage != Stage::Ready
            || self.repair.is_some()
            || self.vessel.is_some_and(|v| v != item)
        {
            return Err("同一炉只装同种、同阶段的陶模");
        }
        let ready = crate::glass::bisque(item).is_none();
        if ready && !self.is_large() {
            return Err("烧成陶模需在大陶窑中灌注");
        }
        let cap = if ready || self.glass_charge {
            1
        } else {
            self.mold_capacity(airflow)
        };
        let n = offered.min(u16::from(cap.saturating_sub(self.mold_sets)));
        if n == 0 {
            return Err("窑内没有多余模位");
        }
        self.vessel = Some(item);
        self.mold_sets += n as u8;
        Ok(n)
    }
    fn fits_ceramic(&self, item: Item) -> bool {
        if crate::glass::casts(item).is_some() {
            return true;
        }
        if self.glass_charge {
            return false;
        }
        matches!(
            item,
            Item::DryJar
                | Item::DryPot
                | Item::DryBrick
                | Item::DryDinnerPlate
                | Item::DryBakingTray
                | Item::DryRamekin
        ) || (self.is_large()
            && matches!(
                item,
                Item::DryLargeGrainJar | Item::Limestone | Item::ChargedCrucible
            ))
    }

    pub fn valid(&self) -> bool {
        HorizontalFacing::from_front(self.front).is_some()
            && self
                .center
                .0
                .iter()
                .all(|&coordinate| coordinate > i32::MIN && coordinate < i32::MAX)
            && self.valid_molds()
            && u16::from(self.queued) <= CHARCOAL_LOAD
            && self.burn_left <= fuel_seconds(self.fuel == Some(Item::Charcoal))
            && self.temperature
                <= 920
                    + if self.is_large() {
                        FORCED_DRAFT_HEADROOM
                    } else {
                        0
                    }
            && self.repair.as_ref().is_none_or(Repair::valid)
            && (!self.is_large()
                || (self.repair.is_none()
                    && matches!(
                        self.stage,
                        Stage::Ready | Stage::Firing | Stage::Cooling | Stage::Finished
                    )))
            && if self.vessel == Some(Item::DryBrick) {
                (1..=self.physical_brick_capacity()).contains(&self.bricks)
                    && self.brick_kind.is_none_or(|kind| {
                        (self.is_large() || kind != BrickKind::Paving)
                            && (self.stage == Stage::Ready
                                || self.refractory == (kind == BrickKind::Refractory))
                    })
            } else {
                self.bricks == 0 && self.brick_kind.is_none() && !self.refractory
            }
            && self
                .fuel
                .is_none_or(|fuel| fuel.is_raw_log() || fuel == Item::Charcoal)
            && self.tinder.is_none_or(Item::is_tinder)
            && match self.stage {
                Stage::Ready => self.vessel.is_none_or(|item| self.fits_ceramic(item)),
                Stage::Firing | Stage::Cooling | Stage::Finished => {
                    self.vessel.is_some_and(|item| self.fits_ceramic(item))
                }
                _ => self.vessel.is_none(),
            }
    }

    pub(crate) fn input_slot(item: Item) -> Option<usize> {
        match item {
            Item::GlassCharge => Some(3),
            item if crate::glass::casts(item).is_some() => Some(2),
            Item::Charcoal => Some(0),
            item if item.is_tinder() => Some(1),
            Item::DryJar
            | Item::DryPot
            | Item::DryDinnerPlate
            | Item::DryBakingTray
            | Item::DryRamekin
            | Item::DryLargeGrainJar
            | Item::DryBrick
            | Item::Limestone
            | Item::ChargedCrucible => Some(2),
            _ => None,
        }
    }

    pub fn insert(&mut self, item: Item) -> Result<&'static str, &'static str> {
        // The fuel slot belongs to the kiln. A repair only changes the job,
        // so switching between repair and firing must not hide stored charcoal.
        if let Some(repair) = &mut self.repair
            && item != Item::Charcoal
        {
            return repair.insert(item);
        }
        match item {
            Item::GlassCharge => {
                if !self.is_large()
                    || self.stage != Stage::Ready
                    || self.glass_charge
                    || self.mold_sets > 1
                    || (self.vessel.is_some() && !self.mold_batch())
                {
                    return Err("大陶窑灌注每炉装一副陶模和一个装料坩埚");
                }
                self.glass_charge = true;
                Ok("玻璃料已装入")
            }
            mold if crate::glass::casts(mold).is_some() => {
                self.load_molds(mold, 1, 0)?;
                Ok("已放入四联陶模")
            }
            Item::Charcoal => {
                let message = match &self.repair {
                    Some(repair) if repair.stage == RepairStage::Ready => "Repair fuel loaded",
                    None if matches!(
                        self.stage,
                        Stage::SetReady | Stage::Ready | Stage::Firing
                    ) =>
                    {
                        "Kiln fuel loaded"
                    }
                    _ => return Err("The kiln cannot accept that fuel now"),
                };
                if self.fuel.is_some_and(|fuel| fuel != Item::Charcoal)
                    && (self.queued != 0 || self.burn_left != 0)
                {
                    return Err("请先取回剩余原木，再装木炭");
                }
                if u16::from(self.queued) >= CHARCOAL_LOAD {
                    return Err("Kiln fuel space is full");
                }
                self.fuel = Some(item);
                self.queued += 1;
                Ok(message)
            }
            fuel if fuel.is_raw_log() || fuel.is_peeled_log() || fuel == Item::Coal => {
                Err("陶窑统一使用木炭")
            }
            item if item.is_tinder() => {
                if !matches!(
                    self.stage,
                    Stage::SetReady | Stage::Setting | Stage::Ready | Stage::Firing
                ) || self.tinder.is_some()
                    || self.burning
                {
                    return Err("The kiln cannot accept tinder now");
                }
                self.tinder = Some(item);
                Ok("Kiln tinder loaded")
            }
            Item::DryJar
            | Item::DryPot
            | Item::DryDinnerPlate
            | Item::DryBakingTray
            | Item::DryRamekin
            | Item::DryLargeGrainJar
            | Item::Limestone
            | Item::ChargedCrucible => {
                if !self.fits_ceramic(item) {
                    return Err(match item {
                        Item::DryLargeGrainJar => "大罐坯需要使用大陶窑",
                        _ => "该批矿料需要独立大陶窑处理",
                    });
                }
                if self.stage != Stage::Ready || self.vessel.is_some() {
                    return Err("The kiln must be set, cool and empty");
                }
                self.vessel = Some(item);
                Ok("Dry vessel loaded")
            }
            Item::DryBrick => {
                self.insert_bricks(None, 1, 0)?;
                Ok("Dry brick loaded")
            }
            _ => Err("Select fuel, tinder, a dry blank or the fire drill"),
        }
    }

    pub fn insert_stack(&mut self, item: Stack, airflow: u8) -> Result<&'static str, &'static str> {
        if crate::glass::casts(item.item).is_some() {
            self.load_molds(item.item, 1, airflow)?;
            return Ok("已放入四联陶模");
        }
        if item.item == Item::DryBrick {
            self.insert_bricks(item.brick_kind(), 1, airflow)?;
            Ok("Dry brick loaded")
        } else {
            self.insert(item.item)
        }
    }

    pub(crate) fn insert_amount(
        &mut self,
        stack: Stack,
        offered: u16,
        airflow: u8,
    ) -> Result<(u16, &'static str), &'static str> {
        if crate::glass::casts(stack.item).is_some() {
            return Ok((self.load_molds(stack.item, offered, airflow)?, "已装入陶模"));
        }
        if stack.item == Item::DryBrick {
            let moved = self.insert_bricks(stack.brick_kind(), offered, airflow)?;
            return Ok((moved, "Dry brick loaded"));
        }
        let message = self.insert(stack.item)?;
        let mut moved = 1;
        while moved < offered && self.insert(stack.item).is_ok() {
            moved += 1;
        }
        Ok((moved, message))
    }

    pub fn insert_bricks(
        &mut self,
        kind: Option<BrickKind>,
        offered: u16,
        airflow: u8,
    ) -> Result<u16, &'static str> {
        if self.stage != Stage::Ready || self.repair.is_some() {
            return Err("The kiln must be set and cool");
        }
        if self.glass_charge || self.vessel.is_some_and(|item| item != Item::DryBrick) {
            return Err("Keep vessels and bricks in separate batches");
        }
        if matches!(kind, Some(BrickKind::Paving)) && !self.is_large() {
            return Err("铺地干坯在大陶窑烧制");
        }
        if self.bricks != 0
            && self.brick_kind.unwrap_or(BrickKind::Common) != kind.unwrap_or(BrickKind::Common)
        {
            return Err("同炉使用同种干坯");
        }
        let added = offered.min(u16::from(
            self.brick_capacity(airflow).saturating_sub(self.bricks),
        ));
        if added == 0 {
            return Err("Kiln brick space is full");
        }
        self.vessel = Some(Item::DryBrick);
        self.bricks += added as u8;
        self.brick_kind = self.brick_kind.or(kind);
        Ok(added)
    }

    pub fn ignite(&mut self, airflow: u8) -> Result<&'static str, &'static str> {
        if let Some(repair) = &mut self.repair {
            if repair.stage == RepairStage::Ready && self.fuel != Some(Item::Charcoal) {
                return Err("先让修补面阴干，再装一块木炭");
            }
            return repair.ignite(&mut self.queued);
        }
        if self.tinder.is_none() || self.burning {
            return Err("Load tinder before igniting");
        }
        let charcoal = self.fuel == Some(Item::Charcoal);
        if self.glass_charge
            && (!self.mold_batch() || airflow * 2 < crate::farmstead::RATED_WHEEL_FLOW)
        {
            return Err("玻璃灌注需要一副陶模和持续鼓风");
        }
        if self.mold_batch() && !self.glass_charge && !self.firing_molds() {
            return Err("烧成陶模需要装玻璃料的坩埚");
        }
        if self.mold_sets > self.mold_capacity(airflow)
            || self.bricks > self.brick_capacity(airflow)
        {
            return Err("本炉装量需要更足的实际供风");
        }
        if matches!(self.stage, Stage::SetReady | Stage::Ready) && !charcoal {
            return Err("陶窑需要木炭");
        }
        if self.stage == Stage::Ready
            && self.vessel == Some(Item::ChargedCrucible)
            && airflow * 2 < crate::farmstead::RATED_WHEEL_FLOW
        {
            return Err("铜坩埚需要持续供风");
        }
        let required = batch_fuel(u16::from(self.bricks)).max(self.mold_sets.into());
        match self.stage {
            Stage::SetReady if self.queued > 0 => {
                self.stage = Stage::Setting;
                self.queued -= 1;
            }
            Stage::Ready if self.vessel.is_some() && u16::from(self.queued) >= required => {
                self.refractory = self.brick_kind == Some(BrickKind::Refractory);
                self.queued -= required as u8;
                self.burn_left = CHARCOAL_FUEL_SECONDS;
                self.stage = Stage::Firing;
            }
            Stage::Setting => {}
            Stage::Firing if self.queued > 0 || self.burn_left > 0 => {}
            _ => return Err("The kiln needs fuel and the current stage's load"),
        }
        self.tinder = None;
        self.burning = true;
        Ok("Kiln lit")
    }

    pub fn extinguish(&mut self) -> bool {
        let burning = self
            .repair
            .as_mut()
            .map_or(&mut self.burning, |repair| &mut repair.burning);
        std::mem::take(burning)
    }

    fn duration(&self) -> u16 {
        if self.firing_molds() {
            return crate::glass::BISQUE_SECONDS;
        }
        if self.casting() {
            return crate::glass::CAST_SECONDS;
        }
        if self.brick_kind == Some(BrickKind::Paving) {
            return PAVING_SECONDS;
        }
        firing_duration(self.vessel, self.refractory)
    }

    fn firing_temperature(&self) -> u16 {
        if self.firing_molds() {
            return crate::glass::BISQUE_HEAT;
        }
        if self.casting() {
            return crate::glass::CAST_HEAT;
        }
        if self.over_natural_capacity() {
            oversized_temperature(
                self.fuel == Some(Item::Charcoal) || self.brick_kind == Some(BrickKind::Refractory),
            )
        } else if self.brick_kind == Some(BrickKind::Paving) {
            PAVING_TEMPERATURE
        } else {
            charge_temperature(self.vessel, self.refractory)
        }
    }

    fn holding_heat(&self) -> bool {
        self.temperature >= self.firing_temperature()
            && (self.burning || self.vessel == Some(Item::DryBrick))
    }

    pub fn advance(
        &mut self,
        intact: bool,
        rain: bool,
        ambient: i16,
        airflow: u8,
    ) -> Option<KilnChange> {
        if !intact {
            self.cool(ambient);
            if self.temperature <= HANDLING
                && (self.repair.is_some() || matches!(self.stage, Stage::Setting | Stage::Firing))
            {
                self.extinguish();
            }
            return None;
        }
        if let Some(repair) = self.repair.take() {
            return self.advance_repair(repair, rain, ambient);
        }
        match self.stage {
            Stage::Drying if !rain => {
                self.elapsed += 1;
                if self.elapsed == DRY_SECONDS {
                    self.elapsed = 0;
                    self.stage = Stage::SetReady;
                }
            }
            Stage::Setting => {
                if !self.burning {
                    self.cool(ambient);
                    return None;
                }
                self.temperature = (self.temperature + 50).min(220);
                self.elapsed += 1;
                if self.elapsed == SET_SECONDS {
                    self.elapsed = 0;
                    self.stage = Stage::SetCooling;
                    self.burning = false;
                    return Some(KilnChange::SetWalls);
                }
            }
            Stage::Firing => {
                if self.burning && self.burn_left == 0 && self.queued != 0 {
                    self.queued -= 1;
                    self.burn_left = fuel_seconds(self.fuel == Some(Item::Charcoal));
                }
                if self.burning && self.burn_left != 0 {
                    self.burn_left -= 1;
                    let boosted = (self.over_natural_capacity()
                        && self.bricks <= self.brick_capacity(airflow))
                        || ((self.vessel == Some(Item::ChargedCrucible) || self.casting())
                            && airflow * 2 >= crate::farmstead::RATED_WHEEL_FLOW);
                    let ceiling = natural_fire_limit(self.fuel == Some(Item::Charcoal))
                        + if boosted { FORCED_DRAFT_HEADROOM } else { 0 };
                    if self.temperature > ceiling {
                        // Expended fuel can still sustain the natural fire, while stored heat
                        // from earlier blower power decays at the same rate as an unlit chamber.
                        self.cool(ambient);
                        self.temperature = self.temperature.max(ceiling);
                    } else {
                        self.temperature = (self.temperature + HEAT_PER_SECOND).min(ceiling);
                    }
                } else {
                    self.burning = false;
                    self.cool(ambient);
                }
                let supported = self.mold_sets <= self.mold_capacity(airflow)
                    && (!self.casting() || airflow * 2 >= crate::farmstead::RATED_WHEEL_FLOW);
                if self.holding_heat() && supported {
                    self.elapsed += 1;
                    if self.elapsed >= self.duration() {
                        self.elapsed = 0;
                        // Bisque and melt share one fire. Crossing this boundary also
                        // commits the dry molds, even if the next stage is cancelled.
                        if self.glass_charge
                            && let Some(fired) = self.vessel.and_then(crate::glass::bisque)
                        {
                            self.vessel = Some(fired);
                            return None;
                        }
                        self.stage = Stage::Cooling;
                        self.burn_left = 0;
                        self.burning = false;
                    }
                }
            }
            Stage::SetCooling | Stage::Cooling => {
                // Only a completed brick firing cools with the vents open.
                // Interrupted firing, shell setting and fragile ware use normal heat loss.
                let rate = if self.stage == Stage::Cooling && self.bricks > 0 {
                    BRICK_COOLING_RATE
                } else {
                    1
                };
                for _ in 0..rate {
                    self.cool(ambient);
                }
                if self.temperature <= HANDLING {
                    if self.stage == Stage::Cooling {
                        self.stage = Stage::Finished;
                        return Some(if self.bricks != 0 {
                            KilnChange::FinishBricks {
                                refractory: self.refractory,
                            }
                        } else {
                            KilnChange::FinishVessel
                        });
                    }
                    self.stage = Stage::Ready;
                }
            }
            _ => self.cool(ambient),
        }
        None
    }

    fn advance_repair(
        &mut self,
        mut repair: Repair,
        rain: bool,
        ambient: i16,
    ) -> Option<KilnChange> {
        let mut change = None;
        match repair.stage {
            RepairStage::Drying if !rain => {
                repair.elapsed += 1;
                if repair.elapsed == DRY_SECONDS {
                    repair.elapsed = 0;
                    repair.stage = RepairStage::Ready;
                }
            }
            RepairStage::Setting if repair.burning => {
                self.temperature = (self.temperature + 50).min(220);
                repair.elapsed += 1;
                if repair.elapsed == REPAIR_FIRE_SECONDS {
                    repair.elapsed = 0;
                    repair.burning = false;
                    repair.stage = RepairStage::Cooling;
                    change = Some(KilnChange::SetWalls);
                }
            }
            RepairStage::Cooling => {
                self.cool(ambient);
                if self.temperature <= HANDLING {
                    return None;
                }
            }
            _ => self.cool(ambient),
        }
        self.repair = Some(repair);
        change
    }

    fn cool(&mut self, ambient: i16) {
        self.temperature = cool_worksite(self.temperature, ambient);
    }

    pub fn radiant_output(&self) -> i16 {
        (self.temperature.saturating_sub(40) / 24).min(16) as i16
    }

    pub fn output(&self) -> Option<Item> {
        if self.stage != Stage::Finished || self.repair.is_some() {
            return None;
        }
        self.batch_result()
    }

    fn batch_result(&self) -> Option<Item> {
        if self.mold_batch() {
            return self.vessel.and_then(if self.glass_charge {
                crate::glass::casts
            } else {
                crate::glass::bisque
            });
        }
        self.vessel.map(|vessel| {
            if vessel == Item::DryBrick && self.brick_kind == Some(BrickKind::Paving) {
                Item::PavingBrick
            } else {
                fired_output(vessel, self.refractory)
            }
        })
    }

    fn output_count(&self) -> u16 {
        if self.glass_charge {
            u16::from(crate::glass::CAVITIES - self.pieces_taken)
        } else {
            u16::from(self.bricks.max(self.mold_sets).max(1))
        }
    }
    pub fn output_stack(&self) -> Option<Stack> {
        self.output()
            .map(|item| Stack::new(item, self.output_count()))
    }

    pub fn reclaimable_fuel(&self) -> Option<Stack> {
        if self.repair.is_some()
            || self.temperature > HANDLING
            || self.burning
            || !matches!(self.stage, Stage::SetReady | Stage::Ready | Stage::Finished)
        {
            return None;
        }
        self.queued_fuel()
    }

    pub fn reclaimable_input(&self, slot: usize) -> Option<Stack> {
        if self.temperature > HANDLING || self.burning {
            return None;
        }
        if let Some(repair) = &self.repair {
            if repair.stage != RepairStage::Ready || repair.burning {
                return None;
            }
            return match slot {
                0 => self.queued_fuel(),
                1 => repair.tinder.map(|item| Stack::new(item, 1)),
                _ => None,
            };
        }
        match slot {
            0 => self.reclaimable_fuel(),
            1 if matches!(self.stage, Stage::SetReady | Stage::Ready | Stage::Finished) => {
                self.tinder.map(|item| Stack::new(item, 1))
            }
            2 if self.stage == Stage::Ready => self.raw_charge(),
            3 if self.stage == Stage::Ready && self.glass_charge => {
                Some(Stack::new(Item::GlassCharge, 1))
            }
            _ => None,
        }
    }

    pub(crate) fn take_input_amount(&mut self, slot: usize, count: u16) {
        if self
            .reclaimable_input(slot)
            .is_some_and(|stack| count < stack.count)
        {
            match slot {
                0 => self.queued -= count as u8,
                2 if self.mold_batch() => self.mold_sets -= count as u8,
                2 => self.bricks -= count as u8,
                _ => (),
            }
        } else {
            self.take_input(slot);
        }
    }

    pub fn take_input(&mut self, slot: usize) {
        if let Some(repair) = &mut self.repair {
            match slot {
                0 => self.take_queued_fuel(),
                1 => repair.tinder = None,
                _ => (),
            }
        } else {
            match slot {
                0 => self.take_queued_fuel(),
                1 => self.tinder = None,
                2 => self.clear_charge(),
                3 => self.glass_charge = false,
                _ => (),
            }
        }
    }

    pub fn take_queued_fuel(&mut self) {
        self.queued = 0;
        if self.burn_left == 0 {
            self.fuel = None;
        }
    }

    fn queued_fuel(&self) -> Option<Stack> {
        self.fuel
            .filter(|_| self.queued != 0)
            .map(|item| Stack::new(item, u16::from(self.queued)))
    }

    fn raw_charge(&self) -> Option<Stack> {
        let item = self.vessel?;
        let count = u16::from(self.bricks.max(self.mold_sets).max(1));
        Some(self.brick_kind.map_or_else(
            || Stack::new(item, count),
            |kind| Stack::dry_bricks(kind, count),
        ))
    }

    pub(crate) fn returned_vessel(&self) -> Option<Stack> {
        (self.stage == Stage::Finished
            && (self.glass_charge || self.vessel == Some(Item::ChargedCrucible)))
        .then_some(Stack::new(Item::CastingCrucible, 1))
    }

    pub fn contents_on_teardown(&self) -> impl Iterator<Item = Stack> {
        let charge = if self.stage == Stage::Finished {
            self.batch_result()
                .map(|item| Stack::new(item, self.output_count()))
        } else {
            self.raw_charge()
        };
        let repair_tinder = self
            .repair
            .as_ref()
            .and_then(|repair| repair.tinder)
            .map(|item| Stack::new(item, 1));
        [
            charge,
            self.returned_vessel().or_else(|| {
                self.glass_charge
                    .then_some(Stack::new(Item::GlassCharge, 1))
            }),
            self.queued_fuel(),
            self.tinder.map(|item| Stack::new(item, 1)),
            repair_tinder,
        ]
        .into_iter()
        .flatten()
    }

    fn clear_charge(&mut self) {
        self.mold_sets = 0;
        self.vessel = None;
        self.bricks = 0;
        self.brick_kind = None;
        self.refractory = false;
    }

    pub(crate) fn take_output_amount(&mut self, count: u16) {
        if count < self.output_count() && self.glass_charge {
            self.pieces_taken += count as u8;
        } else if count < u16::from(self.mold_sets) {
            self.mold_sets -= count as u8;
        } else if count < u16::from(self.bricks) {
            self.bricks -= count as u8;
        } else {
            self.take_output();
        }
    }

    pub fn take_output(&mut self) {
        self.glass_charge = false;
        self.pieces_taken = 0;
        self.clear_charge();
        self.stage = Stage::Ready;
        if self.queued == 0 {
            self.fuel = None;
        }
    }

    fn can_cancel_firing(&self) -> bool {
        self.repair.is_none()
            && self.stage == Stage::Firing
            && self.temperature <= HANDLING
            && !self.burning
    }

    pub(crate) fn cancel_firing(&mut self) -> Result<&'static str, &'static str> {
        if !self.can_cancel_firing() {
            return Err("停火且窑冷却后才能取消烧制");
        }
        self.stage = Stage::Ready;
        self.elapsed = 0;
        self.burn_left = 0;
        self.refractory = false;
        if self.queued == 0 {
            self.fuel = None;
        }
        Ok("烧制已取消，可取回坯料")
    }

    pub(crate) fn slots(&self) -> [Option<Stack>; 4] {
        let charge = self.output_stack().or_else(|| self.raw_charge());
        if let Some(repair) = &self.repair {
            [
                self.queued_fuel(),
                repair.tinder.map(|item| Stack::new(item, 1)),
                charge,
                None,
            ]
        } else {
            [
                self.queued_fuel(),
                self.tinder.map(|item| Stack::new(item, 1)),
                charge,
                self.glass_charge.then(|| {
                    self.returned_vessel()
                        .unwrap_or(Stack::new(Item::GlassCharge, 1))
                }),
            ]
        }
    }

    pub(crate) fn with_port_rules<T>(
        &self,
        airflow: u8,
        apply: impl FnOnce(&crate::workbench::ContainerRules<'_>) -> T,
    ) -> T {
        apply(&crate::workbench::ContainerRules {
            output: &|i| i == 2 && self.output_stack().is_some(),
            take: &|i| {
                if (i == 2 && self.output_stack().is_some()) || self.reclaimable_input(i).is_some()
                {
                    Ok(())
                } else {
                    Err(match i {
                        0 => "No unburned fuel to take from the cool kiln",
                        1 => "冷窑里没有可取回的引火物",
                        _ => "Wait until the batch is cool",
                    })
                }
            },
            put: &|i, stack, replace| {
                if Self::input_slot(stack.item) != Some(i) {
                    return Err("This item does not fit in that slot");
                }
                let mut trial = self.clone();
                if replace {
                    if trial.reclaimable_input(i).is_none() {
                        return Err("请先等窑口冷却");
                    }
                    trial.take_input(i);
                }
                let existing = trial.slots()[i].map_or(0, |stack| stack.count);
                let (added, _) = trial.insert_amount(stack, stack.item.capacity(), airflow)?;
                Ok(existing + added)
            },
        })
    }

    pub fn view(&self, world: &World<DenseSection>, airflow: u8) -> KilnView {
        let intact = self.intact(world);
        let fraction = |elapsed: u16, total| Some(f32::from(elapsed.min(total)) / f32::from(total));
        if let Some(repair) = &self.repair {
            let (status, progress) = match repair.stage {
                RepairStage::Drying => (
                    "Repair patches air drying",
                    fraction(repair.elapsed, DRY_SECONDS),
                ),
                RepairStage::Ready => ("装一块木炭和引火物修补", None),
                RepairStage::Setting if !repair.burning => (
                    "Relight the repair",
                    fraction(repair.elapsed, REPAIR_FIRE_SECONDS),
                ),
                RepairStage::Setting => (
                    "Firing the repair",
                    fraction(repair.elapsed, REPAIR_FIRE_SECONDS),
                ),
                RepairStage::Cooling => ("Repair cooling", None),
            };
            return KilnView {
                status: if intact {
                    status
                } else {
                    "Check the patched walls and opening"
                },
                temperature: self.temperature,
                draft_capacity: None,
                target_temperature: (repair.stage == RepairStage::Setting).then_some(220),
                brick_load: None,
                brick_kind: None,
                brick_hold_left: None,
                mold_load: None,
                chamber_capacity: None,
                structure: self.blueprint(),
                progress,
                contents: self.slots(),
                can_cancel_firing: false,
            };
        }
        let status = if !intact {
            "Check the kiln walls and opening"
        } else {
            match self.stage {
                Stage::Drying => "Air drying",
                Stage::SetReady => "装一块木炭，准备空烧",
                Stage::Setting if !self.burning => "Relight the shell firing",
                Stage::Setting => "Setting the kiln shell",
                Stage::SetCooling => "Kiln shell cooling",
                Stage::Ready if self.glass_charge && self.vessel.is_none() => "待装四联陶模",
                Stage::Ready if self.mold_batch() && !self.firing_molds() && !self.glass_charge => {
                    "待装玻璃料"
                }
                Stage::Ready if self.glass_charge => "玻璃灌注 · 待点火",
                Stage::Ready if self.mold_batch() => "陶模快烧 · 待点火",
                Stage::Ready if self.vessel.is_some() => "Load fuel and light the batch",
                Stage::Ready => "Ready for a dry vessel or bricks",
                Stage::Firing if !self.burning && self.holding_heat() => "Holding residual heat",
                Stage::Firing if !self.burning => "Add fuel and relight",
                Stage::Firing
                    if (self.bricks > self.brick_capacity(airflow)
                        || self.vessel == Some(Item::ChargedCrucible)
                            && airflow * 2 < crate::farmstead::RATED_WHEEL_FLOW)
                        && self.temperature < self.firing_temperature() =>
                {
                    "供风不足"
                }
                Stage::Firing
                    if self.mold_sets > self.mold_capacity(airflow)
                        || self.casting() && airflow * 2 < crate::farmstead::RATED_WHEEL_FLOW =>
                {
                    "供风不足"
                }
                Stage::Firing if self.temperature < self.firing_temperature() => "Heating",
                Stage::Firing if self.firing_molds() => "陶模快烧",
                Stage::Firing if self.casting() => "熔制灌注",
                Stage::Cooling if self.glass_charge => "玻璃缓冷",
                Stage::Finished if self.glass_charge => "取完返还坩埚",
                Stage::Firing if self.refractory => "High-temperature firing",
                Stage::Firing => "Firing",
                Stage::Cooling => "Batch cooling",
                Stage::Finished => "Batch ready to take",
            }
        };
        let progress = match self.stage {
            Stage::Drying => fraction(self.elapsed, DRY_SECONDS),
            Stage::Setting => fraction(self.elapsed, SET_SECONDS),
            Stage::Firing => fraction(self.elapsed, self.duration()),
            _ => None,
        };
        KilnView {
            status,
            temperature: self.temperature,
            target_temperature: match self.stage {
                Stage::Setting => Some(220),
                Stage::Ready if self.over_natural_capacity() => Some(self.firing_temperature()),
                Stage::Ready if self.brick_kind == Some(BrickKind::Paving) => {
                    Some(PAVING_TEMPERATURE)
                }
                Stage::Ready if self.brick_kind == Some(BrickKind::Refractory) => {
                    Some(REFRACTORY_TEMPERATURE)
                }
                Stage::Ready if self.vessel.is_some() => {
                    Some(charge_temperature(self.vessel, false))
                }
                Stage::Firing => Some(self.firing_temperature()),
                _ => None,
            },
            progress,
            mold_load: self.mold_batch().then(|| {
                (
                    self.mold_sets,
                    if self.glass_charge || !self.firing_molds() {
                        1
                    } else {
                        self.mold_capacity(airflow)
                    },
                )
            }),
            brick_kind: (self.bricks > 0).then_some(self.brick_kind.unwrap_or(BrickKind::Common)),
            brick_hold_left: (self.stage == Stage::Firing && self.bricks > 0)
                .then(|| self.duration().saturating_sub(self.elapsed)),
            brick_load: (intact
                && !self.glass_charge
                && (self.bricks != 0 || (self.stage == Stage::Ready && self.vessel.is_none())))
            .then_some((self.bricks, self.brick_capacity(airflow).max(self.bricks))),
            chamber_capacity: self
                .chamber
                .map(|chamber| (chamber.volume_capacity(), chamber.firing_capacity())),
            draft_capacity: self
                .chamber
                .filter(|_| airflow != 0)
                .map(|size| size.usable_capacity(airflow)),
            structure: self.blueprint(),
            contents: self.slots(),
            can_cancel_firing: intact && self.can_cancel_firing(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AIR, BlockEdit, SectionPosition};

    #[test]
    fn convex_kiln_needs_every_cell_and_lights_only_while_burning() {
        for (rotation, facing) in HorizontalFacing::ALL.into_iter().enumerate() {
            let front = facing.front();
            let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
            let center = BlockPosition([6, 2, 6]);
            let walls = KILN_STRUCTURE
                .shell_cells(center, facing)
                .unwrap()
                .map(|position| BlockEdit {
                    position,
                    state: WET_ADOBE,
                });
            world.apply(&walls).unwrap();
            assert!(Kiln::detect(walls[10].position, &world).is_none());
            world
                .apply(&[BlockEdit {
                    position: center,
                    state: KILN_CORE,
                }])
                .unwrap();
            let mut kiln = Kiln::detect(center, &world).unwrap();
            assert_eq!(kiln.front, front);
            assert_eq!(kiln.formed_appearance(&world), Some((KILN_CORE, facing)));
            assert_eq!(kiln.core_state(true), KILN_CORE + rotation as u32);
            assert_eq!(
                kiln.walls()
                    .iter()
                    .map(|p| p.0[1])
                    .filter(|&y| y == 2)
                    .count(),
                3
            );
            for wall in walls {
                world.apply(&[BlockEdit { state: AIR, ..wall }]).unwrap();
                assert!(Kiln::detect(center, &world).is_none());
                assert_eq!(kiln.formed_appearance(&world), None);
                world.apply(&[wall]).unwrap();
                assert_eq!(kiln.formed_appearance(&world), Some((KILN_CORE, facing)));
            }
            for _ in 0..59 {
                kiln.advance(true, false, 20, 0);
            }
            assert_eq!(kiln.wall_states(), [WET_ADOBE; SHELL_BLOCKS]);
            kiln.advance(true, false, 20, 0);
            assert_eq!(kiln.wall_states(), [DRY_ADOBE; SHELL_BLOCKS]);
            assert_eq!(crate::lighting::emission(kiln.core_state(true), false), 0);
            for item in [Item::Charcoal, Item::Bark] {
                kiln.insert(item).unwrap();
            }
            kiln.ignite(0).unwrap();
            assert_eq!(crate::lighting::emission(kiln.core_state(true), false), 12);
            assert_eq!(crate::lighting::emission(kiln.core_state(false), false), 0);
            for _ in 0..SET_SECONDS {
                kiln.advance(true, false, 20, 0);
            }
            assert_eq!(kiln.wall_states(), [FIRED_ADOBE; SHELL_BLOCKS]);
            assert_eq!(kiln.core_state(true), KILN_CORE_FIRED + rotation as u32);
        }
    }

    #[test]
    fn dry_firing_the_shell_and_repairs_consumes_one_charcoal() {
        let mut kiln = Kiln::new(BlockPosition([6, 2, 6]), HorizontalFacing::South, None);
        kiln.stage = Stage::SetReady;
        for fuel in [Item::Coal, Item::Log, Item::StrippedLog] {
            assert!(kiln.insert(fuel).is_err());
        }
        assert_eq!(
            kiln.insert_amount(Stack::new(Item::Charcoal, 64), 64, 0)
                .unwrap()
                .0,
            64
        );
        assert!(kiln.insert(Item::Charcoal).is_err());
        kiln.insert(Item::Bark).unwrap();
        kiln.ignite(0).unwrap();
        assert_eq!(kiln.stage, Stage::Setting);
        assert!(kiln.reclaimable_fuel().is_none());
        for _ in 0..SET_SECONDS {
            kiln.advance(true, false, AMBIENT as i16, 0);
        }
        assert_eq!(kiln.wall_states(), [FIRED_ADOBE; SHELL_BLOCKS]);

        let mut repair = Repair::new(1);
        repair.stage = RepairStage::Ready;
        for _ in 0..40 {
            kiln.advance(true, false, 20, 0);
        }
        assert_eq!(kiln.stage, Stage::Ready);
        assert_eq!(
            kiln.reclaimable_input(0),
            Some(Stack::new(Item::Charcoal, 63))
        );
        kiln.repair = Some(repair);
        assert!(kiln.insert(Item::Log).is_err());
        kiln.insert(Item::Charcoal).unwrap();
        assert!(kiln.insert(Item::Charcoal).is_err());
        assert_eq!(kiln.slots()[0], Some(Stack::new(Item::Charcoal, 64)));
        kiln.take_input_amount(0, 3);
        kiln.insert(Item::Bark).unwrap();
        kiln.ignite(0).unwrap();
        assert_eq!(kiln.repair.as_ref().unwrap().stage, RepairStage::Setting);
        for _ in 0..100 {
            kiln.advance(true, false, 20, 0);
        }
        assert!(kiln.repair.is_none());
        assert_eq!(kiln.slots()[0], Some(Stack::new(Item::Charcoal, 60)));
        assert_eq!(
            kiln.contents_on_teardown()
                .filter(|s| s.item == Item::Charcoal)
                .map(|s| s.count)
                .sum::<u16>(),
            60
        );
    }

    #[test]
    fn the_kiln_returns_unfired_inputs_with_their_brick_kind_and_count() {
        let mut kiln = Kiln::new(BlockPosition([6, 2, 6]), HorizontalFacing::South, None);
        kiln.stage = Stage::SetReady;
        kiln.insert(Item::Charcoal).unwrap();
        kiln.insert(Item::Bark).unwrap();
        assert_eq!(
            kiln.reclaimable_input(0),
            Some(Stack::new(Item::Charcoal, 1))
        );
        assert_eq!(kiln.reclaimable_input(1), Some(Stack::new(Item::Bark, 1)));
        kiln.take_input(0);
        kiln.take_input(1);
        assert_eq!(kiln.reclaimable_input(0), None);
        assert_eq!(kiln.reclaimable_input(1), None);
        kiln.stage = Stage::Ready;
        kiln.insert_bricks(Some(BrickKind::Refractory), 3, 0)
            .unwrap();
        let bricks = Stack::dry_bricks(BrickKind::Refractory, 3);
        assert_eq!(kiln.reclaimable_input(2), Some(bricks));
        kiln.take_input(2);
        assert_eq!(kiln.reclaimable_input(2), None);
        kiln.insert_bricks(bricks.brick_kind(), bricks.count, 0)
            .unwrap();
        kiln.stage = Stage::Firing;
        assert_eq!(kiln.reclaimable_input(2), None);
        kiln.stage = Stage::Ready;
        assert_eq!(kiln.reclaimable_input(2), Some(bricks));
    }

    #[test]
    fn the_same_set_shell_cools_sooner_in_a_cold_camp() {
        let template = Kiln {
            center: BlockPosition([6, 2, 6]),
            front: [0, 0, 1],
            stage: Stage::SetCooling,
            elapsed: 0,
            temperature: 220,
            fuel: None,
            queued: 0,
            burn_left: 0,
            burning: false,
            tinder: None,
            vessel: None,
            mold_sets: 0,
            glass_charge: false,
            pieces_taken: 0,
            bricks: 0,
            brick_kind: None,
            refractory: false,
            repair: None,
            chamber: None,
        };
        let seconds = |ambient| {
            let mut kiln = template.clone();
            (1..=60)
                .find(|_| {
                    kiln.advance(true, false, ambient, 0);
                    kiln.stage == Stage::Ready
                })
                .unwrap()
        };
        assert_eq!(seconds(2), 23);
        assert_eq!(seconds(20), 30);
        assert_eq!(seconds(30), 36);
    }

    #[test]
    fn wood_kiln_keeps_work_across_a_blocked_mouth_and_gives_one_cool_vessel() {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let center = BlockPosition([6, 2, 6]);
        let walls = KILN_STRUCTURE
            .shell_cells(center, HorizontalFacing::South)
            .unwrap()
            .map(|position| BlockEdit {
                position,
                state: WET_ADOBE,
            });
        world.apply(&walls).unwrap();
        world
            .apply(&[BlockEdit {
                position: center,
                state: KILN_CORE,
            }])
            .unwrap();
        let mut kiln = Kiln::detect(walls[1].position, &world).unwrap();
        assert_eq!(kiln.center, center);
        assert_eq!(kiln.front, [0, 0, 1]);
        for _ in 0..DRY_SECONDS {
            kiln.advance(true, true, 20, 0);
        }
        assert_eq!(kiln.elapsed, 0);
        for _ in 0..DRY_SECONDS {
            kiln.advance(true, false, 20, 0);
        }
        assert_eq!(kiln.stage, Stage::SetReady);
        assert!(kiln.insert(Item::DryJar).is_err());
        kiln.insert(Item::Bark).unwrap();
        assert!(kiln.ignite(0).is_err());
        kiln.insert(Item::Charcoal).unwrap();
        kiln.ignite(0).unwrap();
        assert!(
            (0..SET_SECONDS)
                .filter_map(|_| kiln.advance(true, false, 20, 0))
                .eq([KilnChange::SetWalls])
        );
        assert!(kiln.output().is_none());
        world
            .apply(&walls.map(|edit| BlockEdit {
                state: FIRED_ADOBE,
                ..edit
            }))
            .unwrap();
        for _ in 0..31 {
            kiln.advance(true, false, 20, 0);
        }
        kiln.insert(Item::DryJar).unwrap();
        assert!(kiln.valid());
        for item in [Item::Charcoal, Item::T0Leaf] {
            kiln.insert(item).unwrap();
        }
        kiln.ignite(0).unwrap();
        for _ in 0..140 {
            kiln.advance(true, false, 20, 0);
        }
        let before = kiln.clone();
        for _ in 0..400 {
            kiln.advance(false, false, 20, 0);
        }
        assert_eq!(kiln.elapsed, before.elapsed);
        assert_eq!(
            (kiln.queued, kiln.burn_left),
            (before.queued, before.burn_left)
        );
        assert!(kiln.temperature < before.temperature);
        assert!(!kiln.burning);
        kiln.insert(Item::Bark).unwrap();
        kiln.ignite(0).unwrap();
        for _ in 0..100 {
            kiln.advance(true, false, 20, 0);
        }
        assert!(kiln.output().is_none());
        let mut finished = 0;
        for _ in 0..500 {
            finished +=
                usize::from(kiln.advance(true, false, 20, 0) == Some(KilnChange::FinishVessel));
        }
        assert_eq!(finished, 1);
        assert_eq!(kiln.output(), Some(Item::CeramicJar));
        kiln.take_output();
        assert!(kiln.output().is_none());
    }

    #[test]
    fn dry_bricks_use_the_selected_heat_and_fire_in_any_batch_size() {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let center = BlockPosition([6, 2, 6]);
        let walls = KILN_STRUCTURE
            .shell_cells(center, HorizontalFacing::South)
            .unwrap()
            .map(|position| BlockEdit {
                position,
                state: WET_ADOBE,
            });
        world.apply(&walls).unwrap();
        world
            .apply(&[BlockEdit {
                position: center,
                state: KILN_CORE,
            }])
            .unwrap();
        let mut template = Kiln::detect(walls[0].position, &world).unwrap();
        template.stage = Stage::Ready;
        for (kind, refractory, result, hold) in [
            (None, false, Item::FiredBrick, 90),
            (
                Some(BrickKind::Refractory),
                true,
                Item::RefractoryBrick,
                140,
            ),
        ] {
            for amount in 1..=u16::from(BRICK_CAPACITY) {
                let mut kiln = template.clone();
                kiln.insert(Item::Charcoal).unwrap();
                kiln.insert(Item::Bark).unwrap();
                assert!(kiln.ignite(0).is_err());
                assert_eq!(kiln.insert_bricks(kind, amount, 0), Ok(amount));
                assert!(kiln.insert(Item::DryPot).is_err());
                kiln.ignite(0).unwrap();
                assert!(kiln.valid());
                assert!(kiln.reclaimable_fuel().is_none());
                assert!(kiln.insert(Item::DryBrick).is_err());
                assert_eq!(
                    kiln.view(&world, 0).target_temperature,
                    Some(if refractory { 880 } else { 620 })
                );

                let mut held = 0;
                for _ in 0..2 * LOG_FUEL_SECONDS {
                    kiln.advance(true, false, AMBIENT as i16, 0);
                    if kiln.temperature >= kiln.firing_temperature() {
                        held += 1;
                    }
                    if kiln.stage != Stage::Firing {
                        break;
                    }
                }
                assert_eq!(held, hold);
                assert_eq!(kiln.stage, Stage::Cooling);
                assert!(kiln.output_stack().is_none());
                for _ in 0..29 {
                    assert_eq!(kiln.advance(true, false, 20, 0), None);
                    assert!(kiln.output_stack().is_none());
                }
                assert_eq!(
                    kiln.advance(true, false, 20, 0),
                    Some(KilnChange::FinishBricks { refractory })
                );
                assert_eq!(kiln.output_stack(), Some(Stack::new(result, amount)));
                kiln.take_output();
                assert!(kiln.valid());
                assert!(kiln.output_stack().is_none());
            }
        }
    }

    #[test]
    fn brick_cycles_report_their_own_hold_and_cool_without_manual_stoking() {
        for (kind, target, hold, expected) in [
            (BrickKind::Common, 620, 90, 131),
            (BrickKind::Paving, 760, 110, 154),
            (BrickKind::Refractory, 880, 140, 187),
        ] {
            let mut k = Kiln::new(
                BlockPosition([6, 2, 6]),
                HorizontalFacing::North,
                Some(Chamber::One),
            );
            k.stage = Stage::Ready;
            k.insert_stack(Stack::dry_bricks(kind, 4), 0).unwrap();
            k.insert(Item::Charcoal).unwrap();
            k.insert(Item::DryGrass).unwrap();
            k.ignite(0).unwrap();
            assert_eq!((k.firing_temperature(), k.duration()), (target, hold));
            let mut seconds = 0;
            while k.stage != Stage::Cooling && seconds < 400 {
                k.advance(true, false, 20, 0);
                seconds += 1;
            }
            assert_eq!(k.stage, Stage::Cooling);
            for (ambient, wait) in [(5, 22), (20, 30), (30, 36)] {
                let mut cooled = k.clone();
                for _ in 0..wait - 1 {
                    cooled.advance(true, false, ambient, 0);
                    assert!(cooled.output_stack().is_none());
                }
                cooled.advance(true, false, ambient, 0);
                assert!(cooled.temperature <= HANDLING);
                assert!(cooled.output_stack().is_some());
            }
            assert_eq!(seconds + 30, expected);
        }
    }

    #[test]
    fn typed_brick_blanks_keep_their_kind_in_small_and_large_kilns() {
        let position = BlockPosition([6, 2, 6]);
        for chamber in [None, Some(Chamber::One)] {
            let mut kiln = Kiln::new(position, HorizontalFacing::North, chamber);
            kiln.stage = Stage::Ready;
            kiln.insert_stack(Stack::dry_bricks(BrickKind::Common, 1), 0)
                .unwrap();
            assert_eq!(
                kiln.insert_stack(Stack::dry_bricks(BrickKind::Refractory, 1), 0),
                Err("同炉使用同种干坯")
            );
            assert_eq!(kiln.insert_bricks(Some(BrickKind::Common), 3, 0), Ok(3));
            for item in [Item::Charcoal, Item::Charcoal, Item::Bark] {
                kiln.insert(item).unwrap();
            }
            kiln.ignite(0).unwrap();
            for _ in 0..380 {
                kiln.advance(true, false, 20, 0);
            }
            assert_eq!(kiln.output_stack(), Some(Stack::new(Item::FiredBrick, 4)));
            kiln.take_output();
            kiln.insert_bricks(Some(BrickKind::Refractory), 4, 0)
                .unwrap();
            assert_eq!(kiln.insert(Item::Log), Err("陶窑统一使用木炭"));
            kiln.insert(Item::Charcoal).unwrap();
            kiln.insert(Item::Bark).unwrap();
            kiln.ignite(0).unwrap();
            for _ in 0..380 {
                kiln.advance(true, false, 20, 0);
            }
            assert_eq!(
                kiln.output_stack(),
                Some(Stack::new(Item::RefractoryBrick, 4))
            );
            assert!(kiln.valid());
        }
    }

    #[test]
    fn paving_blanks_use_the_large_kiln_and_keep_their_product_with_charcoal() {
        for chamber in [None, Some(Chamber::One)] {
            let mut kiln = Kiln::new(BlockPosition([6, 2, 6]), HorizontalFacing::North, chamber);
            kiln.stage = Stage::Ready;
            let charge = kiln.insert_bricks(Some(BrickKind::Paving), 4, 0);
            if chamber.is_none() {
                assert_eq!(charge, Err("铺地干坯在大陶窑烧制"));
                assert!(kiln.raw_charge().is_none());
                continue;
            }
            assert_eq!(charge, Ok(4));
            assert_eq!(
                kiln.insert_bricks(Some(BrickKind::Common), 1, 0),
                Err("同炉使用同种干坯")
            );
            for item in [Item::Charcoal, Item::Charcoal, Item::Bark] {
                kiln.insert(item).unwrap();
            }
            kiln.ignite(0).unwrap();
            for _ in 0..380 {
                kiln.advance(true, false, 20, 0);
            }
            assert_eq!(kiln.output_stack(), Some(Stack::new(Item::PavingBrick, 4)));
            assert!(kiln.valid());
        }
    }

    #[test]
    fn glass_bisque_respects_physical_room_and_fuel_per_set() {
        let rated = crate::farmstead::RATED_WHEEL_FLOW;
        for (room, flow, limit) in [
            (None, 0, 1),
            (Some(Chamber::One), 0, 2),
            (Some(Chamber::Two), 0, 3),
            (Some(Chamber::Two), rated, 4),
        ] {
            let mut k = Kiln::new(BlockPosition([6, 2, 6]), HorizontalFacing::North, room);
            k.stage = Stage::Ready;
            let molds = Stack::new(Item::DryBottleMold, 5);
            assert_eq!(k.insert_amount(molds, 5, flow).unwrap().0, limit);
            assert!(k.insert(Item::DryCupMold).is_err());
            assert!(k.insert(Item::DryBrick).is_err());
            if limit != 1 || room.is_none() {
                assert!(k.insert(Item::GlassCharge).is_err());
            }
            k.insert(Item::DryGrass).unwrap();
            for _ in 0..limit {
                assert!(k.ignite(flow).is_err());
                k.insert(Item::Charcoal).unwrap();
            }
            k.ignite(flow).unwrap();
            for _ in 0..42 {
                k.advance(true, false, 20, flow);
            }
            assert_eq!(k.stage, Stage::Cooling);
            assert_eq!(k.output_stack(), None);
            for _ in 0..180 {
                k.advance(true, false, 20, flow);
            }
            assert_eq!(
                k.output_stack(),
                Some(Stack::new(Item::FiredBottleMold, limit))
            );
            assert_eq!(k.returned_vessel(), None);
            assert!(k.valid());
        }
    }

    #[test]
    fn glass_casting_never_duplicates_its_crucible_or_demolds_a_hot_batch() {
        let rated = crate::farmstead::RATED_WHEEL_FLOW;
        for (_, dry, fired, product) in crate::glass::MOLDS {
            for input in [dry, fired] {
                let mut k = Kiln::new(
                    BlockPosition([6, 2, 6]),
                    HorizontalFacing::North,
                    Some(Chamber::One),
                );
                k.insert(Item::GlassCharge).unwrap();
                assert!(k.insert(Item::DryBrick).is_err());
                assert!(k.insert(Item::DryJar).is_err());
                k.insert(Item::DryGrass).unwrap();
                k.insert(Item::Charcoal).unwrap();
                assert!(k.ignite(rated).is_err());
                k.insert(input).unwrap();
                assert!(k.ignite(0).is_err());
                k.ignite(rated).unwrap();
                assert!(k.reclaimable_input(3).is_none());
                for _ in 0..60 {
                    k.advance(true, false, 20, rated);
                }
                assert_eq!(k.vessel, Some(fired));
                assert!(k.valid());
                let progress = k.elapsed;
                for _ in 0..16 {
                    k.advance(true, false, 20, 0);
                }
                assert_eq!(k.elapsed, progress);
                for _ in 0..300 {
                    k.advance(true, false, 20, rated);
                }
                assert_eq!(k.output_stack(), Some(Stack::new(product, 4)));
                k.take_output_amount(1);
                assert_eq!(
                    k.contents_on_teardown().collect::<Vec<_>>(),
                    [Stack::new(product, 3), Stack::new(Item::CastingCrucible, 1)]
                );
                assert!(k.valid());
                k.take_output_amount(3);
                assert_eq!(k.contents_on_teardown().count(), 0);
                assert!(!k.glass_charge && k.valid());
            }
        }
    }

    #[test]
    fn trial_minerals_require_their_heat_and_copper_returns_its_crucible() {
        let center = BlockPosition([6, 2, 6]);
        let rated = crate::farmstead::RATED_WHEEL_FLOW;
        for (load, product, airflow) in [
            (Item::Limestone, Item::Quicklime, 0),
            (Item::ChargedCrucible, Item::CopperToolTip, rated),
        ] {
            let mut small = Kiln::new(center, HorizontalFacing::North, None);
            small.stage = Stage::Ready;
            assert!(small.insert(load).is_err());
            let mut large = Kiln::new(center, HorizontalFacing::North, Some(Chamber::One));
            large.insert(load).unwrap();
            assert!(large.insert(Item::Log).is_err());
            large.insert(Item::Bark).unwrap();
            assert_eq!(large.ignite(airflow), Err("陶窑需要木炭"));
            large.insert(Item::Charcoal).unwrap();
            if airflow != 0 {
                assert_eq!(large.ignite(0), Err("铜坩埚需要持续供风"));
            }
            large.ignite(airflow).unwrap();
            for _ in 0..350 {
                large.advance(true, false, 20, airflow);
            }
            assert_eq!(large.output_stack(), Some(Stack::new(product, 1)));
            assert_eq!(
                large.returned_vessel(),
                (airflow != 0).then_some(Stack::new(Item::CastingCrucible, 1))
            );
            assert!(large.valid());
        }
    }

    #[test]
    fn forced_refractory_batch_retains_only_real_residual_heat() {
        let mut kiln = Kiln::new(
            BlockPosition([8, 2, 8]),
            HorizontalFacing::South,
            Some(Chamber::Two),
        );
        let rated = crate::farmstead::RATED_WHEEL_FLOW;
        assert_eq!(
            kiln.insert_bricks(Some(BrickKind::Refractory), 16, rated),
            Ok(16)
        );
        for item in [
            Item::Charcoal,
            Item::Charcoal,
            Item::Charcoal,
            Item::Charcoal,
            Item::Bark,
        ] {
            kiln.insert(item).unwrap();
        }
        kiln.ignite(rated).unwrap();
        for _ in 0..30 {
            kiln.advance(true, false, 20, rated);
        }
        assert_eq!(kiln.firing_temperature(), 950);
        assert_eq!(kiln.temperature, 1000);
        assert!(kiln.valid());

        for _ in 0..18 {
            kiln.advance(true, false, 20, 0);
        }
        assert_eq!(kiln.temperature, 920);
        let hold = kiln.elapsed;
        for _ in 0..25 {
            kiln.advance(true, false, 20, 0);
        }
        assert_eq!(kiln.elapsed, hold);
        assert!(kiln.output().is_none());
        for _ in 0..350 {
            kiln.advance(true, false, 20, rated);
        }
        assert_eq!(
            kiln.output_stack(),
            Some(Stack::new(Item::RefractoryBrick, 16))
        );
    }

    #[test]
    fn a_brick_batch_counts_residual_heat_then_pauses_below_temperature() {
        let mut kiln = Kiln {
            center: BlockPosition([6, 2, 6]),
            front: [0, 0, 1],
            stage: Stage::Ready,
            elapsed: 0,
            temperature: AMBIENT,
            fuel: None,
            queued: 0,
            burn_left: 0,
            burning: false,
            tinder: None,
            vessel: None,
            mold_sets: 0,
            glass_charge: false,
            pieces_taken: 0,
            bricks: 0,
            brick_kind: None,
            refractory: false,
            repair: None,
            chamber: None,
        };
        kiln.insert_bricks(None, 3, 0).unwrap();
        for item in [Item::Charcoal, Item::Bark] {
            kiln.insert(item).unwrap();
        }
        kiln.ignite(0).unwrap();
        for _ in 0..30 {
            kiln.advance(true, false, 20, 0);
        }
        assert!(kiln.temperature >= kiln.firing_temperature());
        let elapsed = kiln.elapsed;
        kiln.extinguish();
        kiln.advance(true, false, 20, 0);
        assert_eq!(kiln.elapsed, elapsed + 1);
        for _ in 0..60 {
            kiln.advance(true, false, 20, 0);
        }
        assert!(kiln.temperature < kiln.firing_temperature());
        let elapsed = kiln.elapsed;
        kiln.advance(true, false, 20, 0);
        assert_eq!(kiln.elapsed, elapsed);
        kiln.insert(Item::Bark).unwrap();
        kiln.ignite(0).unwrap();
        kiln.advance(true, false, 20, 0);
        assert_eq!(kiln.elapsed, elapsed);
        for _ in 0..380 {
            kiln.advance(true, false, 20, 0);
        }
        assert_eq!(kiln.output_stack(), Some(Stack::new(Item::FiredBrick, 3)));
    }

    #[test]
    fn a_full_charcoal_slot_only_spends_the_fired_batch_and_can_be_reclaimed() {
        let unit = Stack::new(Item::Charcoal, 64);
        assert_eq!(Item::Charcoal.capacity(), unit.count);
        for (chamber, bricks) in [(None, 4), (Some(Chamber::One), 8), (Some(Chamber::Two), 12)] {
            let mut kiln = Kiln::new(BlockPosition([6, 2, 6]), HorizontalFacing::North, chamber);
            kiln.stage = Stage::Ready;
            kiln.insert(Item::Charcoal).unwrap();
            assert_eq!(kiln.insert_amount(unit, 64, 0).unwrap().0, 63);
            assert!(kiln.insert(Item::Charcoal).is_err());
            assert_eq!(kiln.reclaimable_input(0), Some(unit));
            kiln.insert_bricks(None, bricks, 0).unwrap();
            kiln.insert(Item::DryGrass).unwrap();
            kiln.ignite(0).unwrap();
            let remaining = 64 - batch_fuel(bricks);
            assert!(kiln.valid());
            assert_eq!(kiln.slots()[0].unwrap().count, remaining);
            let mut cancelled = kiln.clone();
            cancelled.extinguish();
            cancelled.cancel_firing().unwrap();
            assert_eq!(cancelled.reclaimable_input(0).unwrap().count, remaining);
            for _ in 0..200 {
                kiln.advance(true, false, 20, 0);
            }
            assert_eq!(
                kiln.output_stack(),
                Some(Stack::new(Item::FiredBrick, bricks))
            );
            kiln.take_output();
            assert_eq!(kiln.reclaimable_input(0).unwrap().count, remaining);
            kiln.take_input_amount(0, remaining);
            assert!(kiln.slots()[0].is_none());
        }
    }

    #[test]
    fn one_charcoal_fires_a_vessel_and_bricks_charge_per_four() {
        assert_eq!([0, 1, 4, 5, 12, 16].map(batch_fuel), [1, 1, 1, 2, 3, 4]);
        let center = BlockPosition([6, 2, 6]);
        let mut kiln = Kiln::new(center, HorizontalFacing::North, None);
        kiln.stage = Stage::Ready;
        kiln.insert(Item::DryPot).unwrap();
        kiln.insert(Item::Charcoal).unwrap();
        kiln.insert(Item::Bark).unwrap();
        kiln.ignite(0).unwrap();
        for _ in 0..520 {
            kiln.advance(true, false, 20, 0);
        }
        assert_eq!(kiln.output(), Some(Item::CeramicPot));
        assert_eq!(kiln.queued, 0);

        let mut kiln = Kiln::new(center, HorizontalFacing::North, Some(Chamber::One));
        assert_eq!(kiln.insert_bricks(None, 8, 0), Ok(8));
        kiln.insert(Item::Charcoal).unwrap();
        kiln.insert(Item::Bark).unwrap();
        assert!(kiln.ignite(0).is_err());
        kiln.insert(Item::Charcoal).unwrap();
        kiln.ignite(0).unwrap();
        assert_eq!(kiln.queued, 0);
        for _ in 0..320 {
            kiln.advance(true, false, 20, 0);
        }
        assert_eq!(kiln.output_stack(), Some(Stack::new(Item::FiredBrick, 8)));
    }

    #[test]
    fn all_guide_fuel_loads_produce_the_advertised_batch() {
        use crate::guide::{Phase, Role};
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let center = BlockPosition([6, 2, 6]);
        let walls = KILN_STRUCTURE
            .shell_cells(center, HorizontalFacing::South)
            .unwrap()
            .map(|position| BlockEdit {
                position,
                state: WET_ADOBE,
            });
        world.apply(&walls).unwrap();
        world
            .apply(&[BlockEdit {
                position: center,
                state: KILN_CORE,
            }])
            .unwrap();
        let mut template = Kiln::detect(walls[0].position, &world).unwrap();
        template.stage = Stage::Ready;

        let mut rules = Vec::new();
        guide_entries(&mut rules);
        let holds = |rule: &crate::guide::Entry| {
            rule.phases
                .iter()
                .any(|phase| matches!(phase, Phase::Hold { .. }))
        };
        let outputs: Vec<_> = rules
            .iter()
            .filter(|rule| holds(rule))
            .map(|rule| {
                rule.parts
                    .iter()
                    .find(|part| part.role == Role::Product)
                    .unwrap()
                    .items[0]
            })
            .collect();
        assert_eq!(
            outputs,
            [
                Item::CeramicJar,
                Item::CeramicPot,
                Item::DinnerPlate,
                Item::BakingTray,
                Item::Ramekin,
                Item::FiredBrick,
                Item::RefractoryBrick,
            ]
        );
        for rule in rules.iter().filter(|rule| holds(rule)) {
            let fuel = rule
                .parts
                .iter()
                .find(|part| part.role == Role::Fuel)
                .unwrap();
            let expected = rule
                .parts
                .iter()
                .find(|part| part.role == Role::Product)
                .unwrap();
            let mut kiln = template.clone();
            for part in rule
                .parts
                .iter()
                .filter(|part| matches!(part.role, Role::Input | Role::Tinder))
            {
                if part.items[0] == Item::DryBrick {
                    let kind = (expected.items[0] == Item::RefractoryBrick)
                        .then_some(BrickKind::Refractory);
                    assert_eq!(kiln.insert_bricks(kind, part.count, 0), Ok(part.count));
                } else {
                    for _ in 0..part.count {
                        kiln.insert(part.items[0]).unwrap();
                    }
                }
            }
            for _ in 0..fuel.count {
                kiln.insert(fuel.items[0]).unwrap();
            }
            kiln.ignite(0).unwrap();
            for _ in 0..900 {
                kiln.advance(true, false, 20, 0);
                if kiln.output().is_some() {
                    break;
                }
            }
            assert_eq!(
                kiln.output_stack(),
                Some(Stack::new(expected.items[0], expected.count))
            );
            assert!(rule.phases.contains(&Phase::Hold {
                seconds: kiln.duration(),
                min_celsius: kiln.firing_temperature(),
            }));
            assert!(kiln.temperature <= HANDLING);
        }
    }
}

pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method::Processing, Part, Phase, Role::*};
    const SOURCE: &str = "kiln.rs";
    let tinder = Part::tinder();
    let drill = Part::options(Tool, &[Item::FireDrill, Item::Igniter], 1);
    let mut shell = Entry::from_rule(
        Processing,
        "Set the kiln walls",
        SOURCE,
        vec![
            Part::one(Input, Item::WetAdobe, SHELL_BLOCKS as u16),
            Part::one(Station, Item::KilnCore, 1),
            Part::one(Fuel, Item::Charcoal, 1),
            tinder.clone(),
            drill.clone(),
            Part::one(Product, Item::FiredAdobe, SHELL_BLOCKS as u16),
        ],
    );
    let cool = Phase::Cool {
        max_celsius: HANDLING,
    };
    shell.phases = vec![
        Phase::AirDry {
            seconds: DRY_SECONDS,
        },
        Phase::DryFire {
            seconds: SET_SECONDS,
        },
        cool,
    ];
    shell.structure = Some(KILN_STRUCTURE.blueprint());
    shell.note = "窑壳阴干后装一块木炭和引火物，空烧并冷却后定型。";
    entries.push(shell);

    let mut repair = Entry::from_rule(
        Processing,
        "Repair a kiln wall",
        SOURCE,
        vec![
            Part::one(Station, Item::FiredAdobe, 0),
            Part::one(Input, Item::WetAdobe, 0),
            Part::one(Fuel, Item::Charcoal, 1),
            tinder.clone(),
            drill.clone(),
            Part::one(Product, Item::FiredAdobe, 0),
        ],
    );
    repair.phases = vec![
        cool,
        Phase::AirDry {
            seconds: DRY_SECONDS,
        },
        Phase::DryFire {
            seconds: REPAIR_FIRE_SECONDS,
        },
        cool,
    ];
    repair.note = "每个缺口补一块可塑土坯。修补面阴干、干烧并冷却后，再点火可继续原批次。";
    entries.push(repair);

    firing_guide(
        entries,
        Item::FiredAdobe,
        SHELL_BLOCKS as u16,
        BRICK_CAPACITY,
    );
}

pub(crate) fn large_firing_guide(entries: &mut Vec<crate::guide::Entry>) {
    firing_guide(
        entries,
        Item::LargeKilnCore,
        1,
        Chamber::Two.firing_capacity(),
    );
    use crate::guide::{Entry, Method, Part, Phase, Role};
    let quantity = u16::from(Chamber::Two.firing_capacity());
    let tinder = Part::tinder();
    let igniter = Part::options(Role::Tool, &[Item::FireDrill, Item::Igniter], 1);
    let mut paving = Entry::from_rule(
        Method::Processing,
        "烧制铺地砖",
        "kiln.rs",
        vec![
            Part::one(Role::Input, Item::DryBrick, quantity),
            Part::one(Role::Station, Item::LargeKilnCore, 1),
            tinder.clone(),
            igniter.clone(),
            Part::one(Role::Fuel, Item::Charcoal, batch_fuel(quantity)),
            Part::one(Role::Product, Item::PavingBrick, quantity),
        ],
    );
    paving.kiln_batch = Some(crate::guide::KilnBatch::LargeBricks);
    paving.phases = vec![
        Phase::Hold {
            seconds: PAVING_SECONDS,
            min_celsius: PAVING_TEMPERATURE,
        },
        Phase::Cool {
            max_celsius: HANDLING,
        },
    ];
    paving.note = "铺地砖泥须先装模，干后脱模。铺地干坯只进大陶窑。";
    entries.push(paving);
    for (title, charge, output) in [
        ("用大陶窑烧生石灰", Item::Limestone, Item::Quicklime),
        ("浇铸铜凿尖", Item::ChargedCrucible, Item::CopperToolTip),
    ] {
        let cast = charge == Item::ChargedCrucible;
        let mut rule = Entry::from_rule(
            Method::Processing,
            title,
            "kiln.rs",
            vec![
                Part::one(Role::Station, Item::LargeKilnCore, 1),
                Part::one(Role::Input, charge, 1),
                tinder.clone(),
                igniter.clone(),
                Part::one(Role::Fuel, Item::Charcoal, 1),
                Part::one(Role::Product, output, 1),
            ],
        );
        rule.phases = vec![
            Phase::Hold {
                seconds: firing_duration(Some(charge), false),
                min_celsius: charge_temperature(Some(charge), false),
            },
            Phase::Cool {
                max_celsius: HANDLING,
            },
        ];
        rule.note = if cast {
            rule.parts
                .push(Part::one(Role::Station, Item::WoodenBellows, 1));
            rule.parts
                .push(Part::one(Role::Returned, Item::CastingCrucible, 1));
            rule.parts.extend(
                [Item::ShortAxle, Item::WoodenWaterwheel]
                    .map(|item| Part::one(Role::Station, item, 1)),
            );
            "装入装铜坩埚、木炭和引火物。接通木风箱的传动轴再点火，冷却后领出铜凿尖和原坩埚。"
        } else {
            "把石灰岩单独装入大陶窑，用木炭煅成生石灰，冷却后再与杯水熟化。"
        };
        entries.push(rule);
    }
}

fn firing_guide(
    entries: &mut Vec<crate::guide::Entry>,
    station: Item,
    station_count: u16,
    brick_limit: u8,
) {
    use crate::guide::{Entry, KilnBatch, Method::Processing, Part, Phase, Role::*};
    let tinder = Part::tinder();
    let drill = Part::options(Tool, &[Item::FireDrill, Item::Igniter], 1);
    let cool = Phase::Cool {
        max_celsius: HANDLING,
    };
    let large = station == Item::LargeKilnCore;
    let natural = [
        (Item::DryJar, false),
        (Item::DryPot, false),
        (Item::DryDinnerPlate, false),
        (Item::DryBakingTray, false),
        (Item::DryRamekin, false),
        (Item::DryBrick, false),
        (Item::DryBrick, true),
        (Item::DryLargeGrainJar, false),
    ]
    .into_iter()
    .map(|(item, refractory)| (item, refractory, false));
    let with_bellows = [false, true]
        .into_iter()
        .filter(|_| large)
        .map(|refractory| (Item::DryBrick, refractory, true));
    for (input, refractory, assisted) in natural.chain(with_bellows) {
        if input == Item::DryLargeGrainJar && !large {
            continue;
        }
        let brick = input == Item::DryBrick;
        let quantity = if assisted {
            u16::from(Chamber::Two.usable_capacity(crate::farmstead::RATED_WHEEL_FLOW))
        } else if brick {
            u16::from(brick_limit)
        } else {
            1
        };
        let output = fired_output(input, refractory);
        let total_fuel = batch_fuel(quantity);
        let (title, note) = if refractory {
            (
                "Fire refractory bricks",
                "用熟陶料拌耐热砖泥，装模阴干后取耐热干坯。普通坯多加炭也不能烧成高温砖。",
            )
        } else if brick {
            (
                "Fire common bricks",
                "手捏砖湿坯落地阴干即可。也可用普通砖泥装模，干后脱模。",
            )
        } else {
            (
                "Fire a vessel with charcoal",
                "用一块木炭烧一件干坯，冷却以后取出。",
            )
        };
        let mut entry = Entry::from_rule(
            Processing,
            title,
            "kiln.rs",
            vec![
                Part::one(Input, input, quantity),
                Part::one(Station, station, station_count),
                tinder.clone(),
                drill.clone(),
                Part::one(Fuel, Item::Charcoal, total_fuel),
                Part::one(Product, output, quantity),
            ],
        );
        entry.kiln_batch = Some(match (large, brick) {
            (false, true) => KilnBatch::Bricks,
            (false, false) => KilnBatch::Pottery,
            (true, true) => KilnBatch::LargeBricks,
            (true, false) => KilnBatch::LargePottery,
        });
        entry.phases = vec![
            Phase::Hold {
                seconds: firing_duration(Some(input), refractory),
                min_celsius: if assisted {
                    oversized_temperature(true)
                } else {
                    firing_temperature(refractory)
                },
            },
            cool,
        ];
        entry.note = if assisted {
            entry.parts.extend(
                [Item::WoodenBellows, Item::ShortAxle, Item::WoodenWaterwheel]
                    .map(|item| Part::one(Station, item, 1)),
            );
            if refractory {
                "长窑鼓风烧高温砖，放耐热干坯和木炭。供风不足、跌出温档后暂停保温。"
            } else {
                "长窑鼓风烧普通砖，放普通或未分型干坯和木炭。供风不足、跌出温档后暂停保温。"
            }
        } else if large && brick {
            if refractory {
                "高温砖用耐热干坯，加木炭。接长后的自然通风上限见图，实际装量看窑口。"
            } else {
                "普通砖用普通干坯或未分型干坯，加木炭。接长后的自然通风上限见图，实际装量看窑口。"
            }
        } else {
            note
        };
        entries.push(entry);
    }
}
