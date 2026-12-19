use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, BlockState, DenseSection, HorizontalFacing, MultiblockDefinition,
    MultiblockPort, RayHit, World,
    content::{
        BRICK_DRYER_CORE, BRICK_DRYER_CORE_DRY, BRICK_DRYER_CORE_LIT, BRICK_DRYER_CORE_WET,
        BRICK_MOLD, BRICK_MOLD_DRY, BRICK_MOLD_WET, FIRED_BRICKS, Item, Stack, brick_dryer_core,
    },
    environment::cool_worksite,
    farmstead::{RATED_WHEEL_FLOW, irrigation::Irrigation},
    large_kiln::{BELLOWS_PORTS, bellows_airflow},
};

pub const MOLD_SIZE: u8 = 4;
pub const BRICK_HEIGHT: f32 = 3.0 / 16.0;

/// Ground-drying blanks share a footprint. Dry pieces are displayed below wet
/// pieces. The block stores the counts, each wet piece retains its own clock.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BrickPile {
    pub wet: u8,
    pub dry: u8,
    pub kind: Option<BrickKind>,
}

impl BrickPile {
    // Hand-formed piles: one wet or dry piece keeps its original block ID.
    // Two through four have 3, 4 and 5 possible dry counts. Molded bricks
    // start dry and have four sizes per grade, never losing their recipe tag.
    const OFFSETS: [u32; 3] = [0, 3, 7];
    const GRADES: [BrickKind; 3] = [BrickKind::Common, BrickKind::Refractory, BrickKind::Paving];

    pub fn decode(state: BlockState) -> Option<Self> {
        use crate::content::{BRICK_PILE_FIRST, BRICK_PILE_LAST, DRY_BRICKS, WET_BRICKS};
        let (count, dry, kind) = match state {
            WET_BRICKS => (1, 0, None),
            DRY_BRICKS => (1, 1, None),
            BRICK_PILE_FIRST..=BRICK_PILE_LAST => {
                let i = state - BRICK_PILE_FIRST;
                if i < 12 {
                    let group = Self::OFFSETS.partition_point(|&first| first <= i) - 1;
                    (group as u8 + 2, (i - Self::OFFSETS[group]) as u8, None)
                } else {
                    let n = (i - 12) as u8;
                    let count = n % 4 + 1;
                    (count, count, Some(Self::GRADES[(n / 4) as usize]))
                }
            }
            _ => return None,
        };
        Some(Self {
            wet: count - dry,
            dry,
            kind,
        })
    }

    pub fn count(self) -> u8 {
        self.wet + self.dry
    }

    pub(crate) fn state(self) -> BlockState {
        use crate::content::{BRICK_PILE_FIRST, DRY_BRICKS, WET_BRICKS};
        let count = self.count();
        if count == 0 {
            return crate::AIR;
        }
        if let Some(kind) = self.kind {
            let grade = Self::GRADES.iter().position(|&k| k == kind).unwrap();
            return BRICK_PILE_FIRST + 12 + grade as u32 * 4 + u32::from(count - 1);
        }
        if count == 1 {
            return if self.dry == 1 {
                DRY_BRICKS
            } else {
                WET_BRICKS
            };
        }
        BRICK_PILE_FIRST + Self::OFFSETS[usize::from(count - 2)] + u32::from(self.dry)
    }

    pub(crate) fn bounds(self) -> [[f32; 3]; 2] {
        let z = if self.count() > 1 {
            3.0 / 16.0
        } else {
            4.0 / 16.0
        };
        [
            [3.0 / 16.0, 0., z],
            [13.0 / 16.0, BRICK_HEIGHT * f32::from(self.count()), 1. - z],
        ]
    }

    pub(crate) fn add(
        old: Option<Self>,
        input: Stack,
        bulk: bool,
    ) -> Result<(Self, u16), &'static str> {
        let mut pile = old.unwrap_or(Self {
            wet: 0,
            dry: 0,
            kind: input.brick_kind(),
        });
        if pile.kind != input.brick_kind() {
            return Err("不同配比的砖坯请分开放");
        }
        let space = MOLD_SIZE - pile.count();
        if space == 0 {
            return Err("每格最多四块砖坯");
        }
        let count = if bulk {
            input.count.min(u16::from(space))
        } else {
            1
        };
        match input.item {
            Item::WetBrick => pile.wet += count as u8,
            Item::DryBrick => pile.dry += count as u8,
            _ => return Err("需要砖坯"),
        }
        Ok((pile, count))
    }

    pub(crate) fn dry_stack(self, count: u16) -> Stack {
        self.kind.map_or_else(
            || Stack::new(Item::DryBrick, count),
            |kind| Stack::dry_bricks(kind, count),
        )
    }
}

pub const AIR_DRY_SECONDS: u16 = 180;
const DRYER_RATE: u16 = 3;
const EXTRA_DRYER_RATE: u16 = DRYER_RATE;
const DRYER_HEAT: u16 = 60;
const MAX_HEAT: u16 = 105;
const HANDLING: u16 = 40;
const FUEL_SECONDS: u16 = 100;

pub const DRYER_STRUCTURE: MultiblockDefinition<17> = MultiblockDefinition {
    id: "sandbox:brick_dryer",
    controller_block: BRICK_DRYER_CORE,
    controller_item: Item::BrickDryerCore,
    shell_block: FIRED_BRICKS,
    shell: crate::BRICK_CHARCOAL_PIT_STRUCTURE.shell,
    ports: &[
        MultiblockPort {
            id: "drying_tray",
            offset: [0; 3],
            face: [0, 0, -1],
            requires_air: true,
        },
        BELLOWS_PORTS[0],
        BELLOWS_PORTS[1],
    ],
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BrickKind {
    Common,
    Refractory,
    Paving,
}

impl BrickKind {
    pub(crate) const CLAY_PER_BATCH: u8 = 2;

    pub(crate) const fn aggregate(self) -> Item {
        match self {
            Self::Common => Item::SievedSand,
            Self::Paving => Item::Pebble,
            Self::Refractory => Item::CrushedCeramic,
        }
    }

    pub(crate) const fn aggregate_count(self) -> u8 {
        match self {
            Self::Common | Self::Refractory => 1,
            Self::Paving => 2,
        }
    }

    pub(crate) const fn wet_batch(self) -> Stack {
        Stack::brick_mud(self, MOLD_SIZE as u16)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Common => "普通",
            Self::Refractory => "耐热",
            Self::Paving => "铺地",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MoldBatch {
    pub kind: BrickKind,
    pub count: u8,
    pub elapsed: u16,
}

impl MoldBatch {
    pub(crate) fn new(kind: BrickKind) -> Self {
        Self {
            kind,
            count: 1,
            elapsed: 0,
        }
    }

    pub fn full(self) -> bool {
        self.count == MOLD_SIZE
    }

    pub fn dry(self) -> bool {
        self.elapsed == AIR_DRY_SECONDS
    }

    pub fn state(self) -> BlockState {
        if self.count == 0 {
            BRICK_MOLD
        } else {
            let phase = if self.dry() {
                BRICK_MOLD_DRY
            } else {
                BRICK_MOLD_WET
            };
            phase + BlockState::from(self.count - 1)
        }
    }

    pub(crate) fn fill(&mut self, kind: BrickKind) -> Result<(), &'static str> {
        if self.full() {
            return Err("四腔已装满");
        }
        if self.kind != kind {
            return Err("一副石模只能装同种砖泥");
        }
        self.count += 1;
        Ok(())
    }

    pub(crate) fn dry_for(&mut self, seconds: u16) {
        if self.full() {
            self.elapsed = (self.elapsed + seconds).min(AIR_DRY_SECONDS);
        }
    }

    pub(crate) fn product(self) -> Option<Stack> {
        self.dry()
            .then(|| Stack::dry_bricks(self.kind, u16::from(self.count)))
    }

    pub(crate) fn valid(self) -> bool {
        (1..=MOLD_SIZE).contains(&self.count)
            && self.elapsed <= AIR_DRY_SECONDS
            && (self.full() || self.elapsed == 0)
    }

    pub fn describe(self, view: &mut crate::inspection::BlockInspection) {
        view.text(format!("砖种 {}", self.kind.label()));
        view.details
            .push(crate::inspection::InspectionDetail::Ratio {
                label: "石模装量",
                current: u32::from(self.count),
                maximum: u32::from(MOLD_SIZE),
            });
        view.progress(
            Some("干燥"),
            self.full()
                .then_some(f32::from(self.elapsed) / f32::from(AIR_DRY_SECONDS)),
        );
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Mold {
    pub position: BlockPosition,
    pub batch: MoldBatch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
enum DryerLoad {
    Bricks(MoldBatch),
    Glass { wet: Item, elapsed: u16 },
}
impl DryerLoad {
    fn dry(self) -> bool {
        match self {
            Self::Bricks(b) => b.dry(),
            Self::Glass { elapsed, .. } => elapsed == crate::glass::DRY_SECONDS,
        }
    }
    fn valid(self) -> bool {
        match self {
            Self::Bricks(b) => b.valid() && b.full(),
            Self::Glass { wet, elapsed } => {
                crate::glass::dry(wet).is_some() && elapsed <= crate::glass::DRY_SECONDS
            }
        }
    }
    fn dry_for(&mut self, t: u16) {
        match self {
            Self::Bricks(b) => b.dry_for(t),
            Self::Glass { elapsed, .. } => *elapsed = (*elapsed + t).min(crate::glass::DRY_SECONDS),
        }
    }
    fn product(self) -> Option<Stack> {
        match self {
            Self::Bricks(b) => b.product(),
            Self::Glass { wet, .. } if self.dry() => Some(Stack::new(crate::glass::dry(wet)?, 1)),
            _ => None,
        }
    }
    fn contents(self) -> Stack {
        match self {
            Self::Bricks(b) => Stack::filled_mold(b),
            Self::Glass { wet, .. } => self.product().unwrap_or(Stack::new(wet, 1)),
        }
    }
    fn describe(self, view: &mut crate::inspection::BlockInspection) {
        match self {
            Self::Bricks(b) => b.describe(view),
            Self::Glass { elapsed, .. } => view.progress(
                Some("陶模干燥"),
                Some(elapsed as f32 / crate::glass::DRY_SECONDS as f32),
            ),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Dryer {
    pub position: BlockPosition,
    front: [i32; 3],
    mold: Option<DryerLoad>,
    wood: Option<Item>,
    tinder: Option<Item>,
    remaining: u16,
    temperature: u16,
    #[serde(default)]
    draft_remainder: u8,
}

impl Dryer {
    pub fn new(position: BlockPosition, facing: HorizontalFacing) -> Self {
        Self {
            position,
            front: facing.front(),
            mold: None,
            wood: None,
            tinder: None,
            remaining: 0,
            temperature: 20,
            draft_remainder: 0,
        }
    }

    pub(crate) fn facing(&self) -> HorizontalFacing {
        HorizontalFacing::from_front(self.front).expect("validated dryer direction")
    }

    pub fn mouth(&self, hit: RayHit) -> bool {
        DRYER_STRUCTURE
            .clicked_port(self.position, self.facing(), hit)
            .is_some_and(|port| port.id == "drying_tray")
    }

    pub fn shell_count(&self, world: &World<DenseSection>) -> u32 {
        DRYER_STRUCTURE.matching_shell(self.position, self.facing(), |at| {
            world.block(at) == Some(FIRED_BRICKS)
        })
    }

    pub fn intact(&self, world: &World<DenseSection>) -> bool {
        world
            .block(self.position)
            .and_then(brick_dryer_core)
            .is_some_and(|(_, facing)| facing == self.facing())
            && self.shell_count(world) as usize == DRYER_STRUCTURE.shell.len()
            && DRYER_STRUCTURE.ports_clear(self.position, self.facing(), world)
    }

    fn loaded(&self, world: &World<DenseSection>) -> bool {
        DRYER_STRUCTURE
            .shell_cells(self.position, self.facing())
            .is_some_and(|cells| {
                cells
                    .into_iter()
                    .chain(self.position.checked_offset(self.front))
                    .all(|at| world.block(at).is_some())
            })
    }

    pub fn state(&self, intact: bool) -> BlockState {
        let phase = match self.mold {
            Some(batch) if batch.dry() => BRICK_DRYER_CORE_DRY,
            Some(_) if intact && self.remaining != 0 => BRICK_DRYER_CORE_LIT,
            Some(_) => BRICK_DRYER_CORE_WET,
            None => BRICK_DRYER_CORE,
        };
        phase + self.facing() as BlockState
    }

    pub fn valid(&self, world: &World<DenseSection>) -> bool {
        HorizontalFacing::from_front(self.front).is_some()
            && self.mold.is_none_or(DryerLoad::valid)
            && self.remaining <= FUEL_SECONDS
            && self.temperature <= MAX_HEAT
            && self.draft_remainder < RATED_WHEEL_FLOW
            && (self.remaining == 0 || self.mold.is_some_and(|batch| !batch.dry()))
            && self.wood.is_none_or(Item::is_raw_log)
            && self.tinder.is_none_or(Item::is_tinder)
            && world.block(self.position).is_none_or(|state| {
                brick_dryer_core(state).is_some_and(|(_, facing)| facing == self.facing())
            })
    }

    pub(crate) fn airflow(&self, world: &World<DenseSection>, irrigation: &Irrigation) -> u8 {
        bellows_airflow(self.position, self.facing(), world, irrigation)
    }

    pub fn advance(&mut self, world: &World<DenseSection>, ambient: i16, irrigation: &Irrigation) {
        if !self.loaded(world) {
            return;
        }
        if self.remaining == 0 || !self.intact(world) {
            self.temperature = cool_worksite(self.temperature, ambient);
            return;
        }
        self.temperature = (self.temperature + 18).min(MAX_HEAT);
        self.remaining -= 1;
        if self.temperature < DRYER_HEAT {
            return;
        }
        let flow = self.airflow(world, irrigation);
        let rated = u16::from(RATED_WHEEL_FLOW);
        let extra = u16::from(self.draft_remainder) + u16::from(flow) * EXTRA_DRYER_RATE;
        self.draft_remainder = (extra % rated) as u8;
        if let Some(mold) = &mut self.mold {
            mold.dry_for(DRYER_RATE + extra / rated);
            if mold.dry() {
                self.remaining = 0;
                self.draft_remainder = 0;
            }
        }
    }

    pub fn insert(&mut self, stack: Stack) -> Result<&'static str, &'static str> {
        if self.remaining != 0 || !self.cool() {
            return Err("等烘干炉冷却后再装料");
        }
        match stack.item {
            Item::BrickMold if self.mold.is_none() => {
                let batch = stack
                    .mold_batch()
                    .filter(|batch| batch.full() && !batch.dry())
                    .ok_or("需放入一副装满湿泥的石模")?;
                self.mold = Some(DryerLoad::Bricks(batch));
                Ok("湿模已放入")
            }
            wet if crate::glass::dry(wet).is_some() && self.mold.is_none() => {
                self.mold = Some(DryerLoad::Glass { wet, elapsed: 0 });
                Ok("四联湿陶模已放入")
            }
            wood if wood.is_raw_log() && self.wood.is_none() => {
                self.wood = Some(stack.item);
                Ok("柴火已放入")
            }
            item if item.is_tinder() && self.tinder.is_none() => {
                self.tinder = Some(stack.item);
                Ok("引火物已放入")
            }
            _ => Err("烘干炉接收整副湿模、一段柴和引火物"),
        }
    }

    pub fn ignite(&mut self) -> Result<&'static str, &'static str> {
        if self.remaining != 0
            || !self.cool()
            || self.wood.is_none()
            || self.tinder.is_none()
            || !self.mold.is_some_and(|batch| !batch.dry())
        {
            return Err("先装湿模、一段木柴和引火物");
        }
        self.wood = None;
        self.tinder = None;
        self.remaining = FUEL_SECONDS;
        Ok("烘干炉已点火")
    }

    pub fn cool(&self) -> bool {
        self.temperature <= HANDLING
    }

    pub fn active(&self) -> bool {
        self.remaining != 0
    }

    pub fn product(&self) -> Option<Stack> {
        self.cool().then(|| self.mold?.product()).flatten()
    }

    pub fn dried_mold(&self) -> bool {
        self.mold.is_some_and(DryerLoad::dry)
    }

    pub fn take_mold(&mut self) {
        self.mold = None;
    }

    pub fn contents(&self) -> impl Iterator<Item = Stack> {
        [
            self.mold.map(DryerLoad::contents),
            self.wood.map(|item| Stack::new(item, 1)),
            self.tinder.map(|item| Stack::new(item, 1)),
        ]
        .into_iter()
        .flatten()
    }

    pub fn describe(
        &self,
        world: &World<DenseSection>,
        view: &mut crate::inspection::BlockInspection,
        expanded: bool,
        airflow: u8,
    ) {
        let count = self.shell_count(world);
        if count as usize != DRYER_STRUCTURE.shell.len() {
            view.details
                .push(crate::inspection::InspectionDetail::Ratio {
                    label: "未成型",
                    current: count + 1,
                    maximum: DRYER_STRUCTURE.shell.len() as u32 + 1,
                });
            return;
        }
        if !self.intact(world) {
            view.text("清空炉口");
            return;
        }
        view.text(match (self.mold, self.product().is_some(), self.active()) {
            (Some(DryerLoad::Glass { .. }), true, _) => "空手领取干陶模",
            (_, true, _) => "空手领取干坯与空模",
            (_, _, true) if self.temperature < DRYER_HEAT => "升温中",
            (_, _, true) if airflow != 0 => "鼓风烘干中",
            (_, _, true) => "低温烘干中",
            (Some(batch), _, false) if batch.dry() => "等冷却后领取",
            (Some(_), _, _) => "备柴与引火物，从炉口点火",
            _ => "从炉口放入整副湿模",
        });
        if expanded {
            view.temperature(f32::from(self.temperature));
            if airflow != 0 {
                view.details
                    .push(crate::inspection::InspectionDetail::Ratio {
                        label: "供风",
                        current: u32::from(airflow),
                        maximum: u32::from(RATED_WHEEL_FLOW),
                    });
            }
            if let Some(batch) = self.mold {
                batch.describe(view);
            }
            view.items(self.contents().map(Some), false);
        }
    }
}

pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method, Part, Phase, Role::*};
    let mut form = Entry::from_rule(
        Method::Processing,
        "给四联石模填砖泥",
        "brickwork.rs",
        vec![
            Part::one(Station, Item::BrickMold, 1),
            Part::one(Input, Item::BrickMud, u16::from(MOLD_SIZE)),
        ],
    );
    form.note = "放下四联石模，填四份同种砖泥。普通、耐热和铺地砖泥分别得到对应的干坯。";
    entries.push(form);

    let mut air = Entry::from_rule(
        Method::Processing,
        "晾干砖坯并脱模",
        "brickwork.rs",
        vec![
            Part::one(Station, Item::BrickMold, 1),
            Part::one(Input, Item::BrickMud, u16::from(MOLD_SIZE)),
            Part::one(Product, Item::DryBrick, u16::from(MOLD_SIZE)),
        ],
    );
    air.phases = vec![Phase::AirDry {
        seconds: AIR_DRY_SECONDS,
    }];
    air.note =
        "整模避雨阴干。空手右键取四块同种干坯，石模可复用。耐热坯能烧高温砖，铺地坯要用大陶窑。";
    entries.push(air);

    let mut structure = Entry::from_rule(
        Method::Processing,
        "搭建砖坯烘干炉",
        "brickwork.rs",
        vec![
            Part::one(Station, Item::BrickDryerCore, 1),
            Part::one(Input, Item::FiredBrick, DRYER_STRUCTURE.shell.len() as u16),
        ],
    );
    structure.structure = Some(DRYER_STRUCTURE.blueprint());
    structure.note = "用烧成砖砌炉体，炉口前留空。加装木风箱可加快烘干。";
    entries.push(structure);

    let mut oven = Entry::from_rule(
        Method::Processing,
        "低温烘干砖坯",
        "brickwork.rs",
        vec![
            Part::one(Station, Item::BrickDryerCore, 1),
            Part::one(Input, Item::BrickMold, 1),
            Part::options(Fuel, crate::content::RAW_LOGS, 1),
            Part::tinder(),
            Part::options(Tool, &[Item::FireDrill, Item::Igniter], 1),
            Part::one(Product, Item::DryBrick, u16::from(MOLD_SIZE)),
            Part::one(Returned, Item::BrickMold, 1),
        ],
    );
    oven.phases = vec![
        Phase::HeatedDry {
            seconds: AIR_DRY_SECONDS.div_ceil(DRYER_RATE),
            assisted_seconds: AIR_DRY_SECONDS.div_ceil(DRYER_RATE + EXTRA_DRYER_RATE),
        },
        Phase::Cool {
            max_celsius: HANDLING,
        },
    ];
    oven.note =
        "把装满砖泥的四联石模放进炉内。点火达到低温档后开始烘干。冷却后空手领出同种干坯和空模。";
    entries.push(oven);

    let mut draft = Entry::from_rule(
        Method::Processing,
        "给烘干炉鼓风",
        "brickwork.rs",
        [
            Item::BrickDryerCore,
            Item::WoodenBellows,
            Item::ShortAxle,
            Item::WoodenWaterwheel,
        ]
        .map(|item| Part::one(Station, item, 1))
        .to_vec(),
    );
    draft.note = "木风箱下方要有实心支撑，出风口贴同层炉墙，背面经传动轴接木水轮。达温后供风可加速，断风则恢复普通速度。";
    entries.push(draft);
}
