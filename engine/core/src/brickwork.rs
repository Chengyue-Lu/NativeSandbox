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
            Self::Common | Self::Paving => Item::SievedSand,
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

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Dryer {
    pub position: BlockPosition,
    front: [i32; 3],
    mold: Option<MoldBatch>,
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

    fn facing(&self) -> HorizontalFacing {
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
            && self.mold.is_none_or(|batch| batch.valid() && batch.full())
            && self.remaining <= FUEL_SECONDS
            && self.temperature <= MAX_HEAT
            && self.draft_remainder < RATED_WHEEL_FLOW
            && (self.remaining == 0 || self.mold.is_some_and(|batch| !batch.dry()))
            && self
                .wood
                .is_none_or(|wood| matches!(wood, Item::Log | Item::BirchLog))
            && self
                .tinder
                .is_none_or(|item| matches!(item, Item::Bark | Item::T0Leaf))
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
                self.mold = Some(batch);
                Ok("湿模已放入")
            }
            Item::Log | Item::BirchLog if self.wood.is_none() => {
                self.wood = Some(stack.item);
                Ok("柴火已放入")
            }
            Item::Bark | Item::T0Leaf if self.tinder.is_none() => {
                self.tinder = Some(stack.item);
                Ok("引火料已放入")
            }
            _ => Err("烘干炉接收整副湿模、一段柴和引火料"),
        }
    }

    pub fn ignite(&mut self) -> Result<&'static str, &'static str> {
        if self.remaining != 0
            || !self.cool()
            || self.wood.is_none()
            || self.tinder.is_none()
            || !self.mold.is_some_and(|batch| !batch.dry())
        {
            return Err("先装湿模、一段木柴和引火料");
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

    pub fn take_mold(&mut self) {
        self.mold = None;
    }

    pub fn contents(&self) -> impl Iterator<Item = Stack> {
        [
            self.mold.map(Stack::filled_mold),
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
            (_, true, _) => "空手领取干坯与空模",
            (_, _, true) if self.temperature < DRYER_HEAT => "升温中",
            (_, _, true) if airflow != 0 => "鼓风烘干中",
            (_, _, true) => "低温烘干中",
            (Some(batch), _, false) if batch.dry() => "等冷却后领取",
            (Some(_), _, _) => "备柴与引火料，从炉口点火",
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
        "填四联石模",
        "brickwork.rs",
        vec![
            Part::one(Station, Item::BrickMold, 1),
            Part::one(Input, Item::BrickMud, u16::from(MOLD_SIZE)),
        ],
    );
    form.note = "把石模放在实心顶面，持同种砖泥逐腔右键。装满后整模避雨晾干，或者拿去烘干。";
    entries.push(form);

    let mut air = Entry::from_rule(
        Method::Processing,
        "避雨晾干并脱模",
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
    air.note = "整副石模放在遮雨处；干后空手右键领干坯，空模留在原位。打破可带走进度。";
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
    structure.note = "用普通砖砌炉体，炉口前留空。低温炉可独立工作。需加速时，将木风箱的风嘴贴向炉芯左侧或右侧的砖墙。";
    entries.push(structure);

    let mut oven = Entry::from_rule(
        Method::Processing,
        "整模低温烘干",
        "brickwork.rs",
        vec![
            Part::one(Station, Item::BrickDryerCore, 1),
            Part::one(Input, Item::BrickMold, 1),
            Part::options(Fuel, &[Item::Log, Item::BirchLog], 1),
            Part::options(Input, &[Item::Bark, Item::T0Leaf], 1),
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
    oven.note = "投一副装满的湿模。为炉子准备木柴和引火料，点火后达到低温档开始干燥。冷却后空手领取四块同配比干坯和空模。";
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
    draft.note = "木风箱底部垫实，风嘴贴向炉芯同层的侧墙，背面以一格同轴短轴接木水轮。达到烘干温档后按实际供风加速，断风时按普通速度继续。";
    entries.push(draft);
}
