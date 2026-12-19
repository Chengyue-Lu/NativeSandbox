use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, DenseSection, World,
    content::{self, FluidKind, Inventory, Item, Stack},
    farmstead::breeding,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Project {
    Waterwheel,
    FlourMill,
    Thresher,
    Winnower,
    TimberMill,
    BarkPaper,
    RootIrrigation,
    Mixer,
    Junction,
    Bellows,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Observation {
    FlowingWater,
    RipeWheat,
    BuiltScreen,
    PeeledWood,
    PlantedTree,
    WetMixture,
    StoredWater,
    FiredKiln,
}

impl Observation {
    pub fn label(self) -> &'static str {
        match self {
            Self::FlowingWater => "有水平流向的水",
            Self::RipeWheat => "成熟麦穗",
            Self::BuiltScreen => "已装筛网的筛架",
            Self::PeeledWood => "放下的去皮木段",
            Self::PlantedTree => "栽下的树苗",
            Self::WetMixture => "堆肥箱或带泥石模",
            Self::StoredWater => "蓄有清水的木水箱",
            Self::FiredKiln => "已定型的小陶窑",
        }
    }

    pub(crate) fn from_target(state: u32, planted: bool, tank_has_water: bool) -> Option<Self> {
        use content::*;
        match state {
            WILD_WHEAT | RIPE_CROP => Some(Self::RipeWheat),
            SIEVE => Some(Self::BuiltScreen),
            state if log_item(state).is_some_and(Item::is_peeled_log) => Some(Self::PeeledWood),
            state if planted && is_sapling(state) => Some(Self::PlantedTree),
            COMPOST_BIN | BRICK_MOLD_WET..BRICK_MOLD_DRY => Some(Self::WetMixture),
            WOODEN_WATER_TANK if tank_has_water => Some(Self::StoredWater),
            KILN_CORE_FIRED..KILN_CORE_LIT => Some(Self::FiredKiln),
            _ => None,
        }
    }

    pub(crate) fn flowing_water(world: &World<DenseSection>, at: BlockPosition) -> bool {
        let Some(water) = world
            .fluid_at(at)
            .filter(|fluid| fluid.kind() == FluidKind::Water)
        else {
            return false;
        };
        [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
            .into_iter()
            .filter_map(|direction| at.checked_offset(direction))
            .filter_map(|at| world.fluid_at(at))
            .any(|neighbor| {
                neighbor.kind() == FluidKind::Water && neighbor.level() != water.level()
            })
    }

    const fn mask(self) -> u16 {
        1 << (self as u16)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unlock {
    Item(Item),
    BarkPaper,
    Mulch,
}

impl Unlock {
    pub const fn item(self) -> Item {
        match self {
            Self::Item(item) => item,
            Self::BarkPaper => Item::FiberPaper,
            Self::Mulch => Item::Bark,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ObservationPreview {
    pub observation: Observation,
    pub offhand: bool,
    pub recorded: bool,
}

#[derive(Clone, Copy)]
pub struct Study {
    pub project: Project,
    pub title: &'static str,
    pub observation: Observation,
    pub cost: &'static [(Item, u16)],
    pub unlocks: &'static [Unlock],
    pub seconds: u16,
}

pub const STUDIES: &[Study] = {
    use Item::*;
    use Observation::*;
    &[
        Study {
            project: Project::Waterwheel,
            title: "水车与提水斗",
            observation: FlowingWater,
            cost: &[(Lumber, 2), (Stick, 2)],
            unlocks: &[
                Unlock::Item(WoodenWaterwheel),
                Unlock::Item(WaterwheelBuckets),
            ],
            seconds: 120,
        },
        Study {
            project: Project::FlourMill,
            title: "水力石磨",
            observation: RipeWheat,
            cost: &[(Wheat, 1), (Stone, 1)],
            unlocks: &[Unlock::Item(WaterMill)],
            seconds: 60,
        },
        Study {
            project: Project::Thresher,
            title: "水力脱粒机",
            observation: RipeWheat,
            cost: &[(WheatSheaf, 1), (Stick, 2)],
            unlocks: &[Unlock::Item(WaterThresher)],
            seconds: 60,
        },
        Study {
            project: Project::Winnower,
            title: "水力风选机",
            observation: BuiltScreen,
            cost: &[(ChaffedWheat, 1), (Lumber, 1)],
            unlocks: &[Unlock::Item(SeedWinnower)],
            seconds: 60,
        },
        Study {
            project: Project::TimberMill,
            title: "水力木料机",
            observation: PeeledWood,
            cost: &[(Lumber, 2), (Stick, 1)],
            unlocks: &[Unlock::Item(WoodTimberMachine)],
            seconds: 60,
        },
        Study {
            project: Project::BarkPaper,
            title: "树皮抄纸",
            observation: PeeledWood,
            cost: &[(Bark, 2), (GrassFiber, 1)],
            unlocks: &[Unlock::BarkPaper],
            seconds: 60,
        },
        Study {
            project: Project::RootIrrigation,
            title: "林地根灌",
            observation: PlantedTree,
            cost: &[(WoodenWaterPipe, 1), (GrassCord, 1), (Bark, 1)],
            unlocks: &[Unlock::Item(RootWaterOutlet), Unlock::Mulch],
            seconds: 90,
        },
        Study {
            project: Project::Mixer,
            title: "水力搅拌机",
            observation: WetMixture,
            cost: &[(Lumber, 1), (GrassCord, 1), (WaterCup, 1)],
            unlocks: &[Unlock::Item(WaterMixer)],
            seconds: 90,
        },
        Study {
            project: Project::Junction,
            title: "分水构件",
            observation: StoredWater,
            cost: &[(WoodenWaterPipe, 2), (GrassCord, 1)],
            unlocks: &[
                Unlock::Item(WoodenWaterJunction),
                Unlock::Item(WoodenWaterMerger),
                Unlock::Item(WideWoodenWaterPipe),
            ],
            seconds: 60,
        },
        Study {
            project: Project::Bellows,
            title: "木风箱",
            observation: FiredKiln,
            cost: &[(LeatherStrip, 2), (Stick, 1)],
            unlocks: &[Unlock::Item(WoodenBellows)],
            seconds: 90,
        },
    ]
};

impl Project {
    pub fn study(self) -> &'static Study {
        &STUDIES[self as usize]
    }

    pub fn for_recipe(item: Item, bark: bool) -> Option<Self> {
        let result = if item == Item::FiberPaper && bark {
            Unlock::BarkPaper
        } else {
            Unlock::Item(item)
        };
        STUDIES
            .iter()
            .find(|study| study.unlocks.contains(&result))
            .map(|study| study.project)
    }

    const fn mask(self) -> u16 {
        1 << (self as u16)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Waiting,
    Running { seconds: u64 },
    Paused { seconds: u64 },
    Complete,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum Work {
    Active { desk: BlockPosition, due: u64 },
    Detached { remaining: u64 },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Order {
    project: Project,
    work: Work,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Notebook {
    observed: u16,
    completed: u16,
    orders: Vec<Order>,
}

impl Notebook {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn record(&mut self, observed: Observation) -> bool {
        let first = self.observed & observed.mask() == 0;
        self.observed |= observed.mask();
        first
    }

    pub(crate) fn has_observation(&self, observation: Observation) -> bool {
        self.observed & observation.mask() != 0
    }

    pub(crate) fn observed(&self, project: Project) -> bool {
        self.has_observation(project.study().observation)
    }

    pub(crate) fn complete(&self, project: Project) -> bool {
        Self::allows(self.completed, project)
    }

    pub(crate) fn completed(&self) -> u16 {
        self.completed
    }

    pub fn allows(mask: u16, project: Project) -> bool {
        mask & project.mask() != 0
    }

    pub(crate) fn active_at(&self, at: BlockPosition, tick: u64) -> Option<(Project, u64)> {
        self.orders.iter().find_map(|order| match order.work {
            Work::Active { desk, due } if desk == at => {
                Some((order.project, due.saturating_sub(tick).div_ceil(20)))
            }
            _ => None,
        })
    }

    pub(crate) fn status(&self, project: Project, tick: u64) -> Status {
        if self.complete(project) {
            return Status::Complete;
        }
        let Some(order) = self.orders.iter().find(|order| order.project == project) else {
            return Status::Waiting;
        };
        match order.work {
            Work::Active { due, .. } => Status::Running {
                seconds: due.saturating_sub(tick).div_ceil(20),
            },
            Work::Detached { remaining } => Status::Paused {
                seconds: remaining.div_ceil(20),
            },
        }
    }

    pub(crate) fn start(
        &mut self,
        project: Project,
        desk: BlockPosition,
        tick: u64,
        inventory: &mut Inventory,
    ) -> Result<&'static str, &'static str> {
        if !self.observed(project) {
            return Err("先用纸笔记录研究目标");
        }
        if self.complete(project) {
            return Err("该方案已研究完成");
        }
        if self
            .orders
            .iter()
            .any(|order| matches!(order.work, Work::Active { desk: used, .. } if desk == used))
        {
            return Err("这台农作台正在研究");
        }
        if let Some(order) = self
            .orders
            .iter_mut()
            .find(|order| order.project == project)
        {
            if let Work::Detached { remaining } = order.work {
                order.work = Work::Active {
                    desk,
                    due: tick.saturating_add(remaining),
                };
                return Ok("已继续研究");
            }
            return Err("同一课题已经在研究");
        }
        let study = project.study();
        let mut available = inventory.clone();
        for &(item, count) in study.cost {
            let consumed = if item == Item::WaterCup {
                available.consume(Item::WaterCup, count)
                    || available.consume(Item::BoiledWaterCup, count)
            } else {
                available.consume(item, count)
            };
            if !consumed {
                return Err("研究材料不足");
            }
            if item == Item::WaterCup && available.deposit(Stack::new(Item::Cup, count)) != 0 {
                return Err("需要可收空杯的位置");
            }
        }
        *inventory = available;
        self.orders.push(Order {
            project,
            work: Work::Active {
                desk,
                due: tick.saturating_add(u64::from(study.seconds) * 20),
            },
        });
        Ok("已开始研究")
    }

    pub(crate) fn advance(&mut self, world: &World<DenseSection>, tick: u64) -> bool {
        let old = self.completed;
        self.orders.retain_mut(|order| {
            if let Work::Active { desk, due } = order.work {
                match world.sample(desk) {
                    crate::BlockSample::Resident(state) if !breeding::is_part(state) => {
                        order.work = Work::Detached {
                            remaining: due.saturating_sub(tick).max(1),
                        };
                    }
                    crate::BlockSample::Outside => {
                        order.work = Work::Detached {
                            remaining: due.saturating_sub(tick).max(1),
                        };
                    }
                    _ if tick >= due => {
                        self.completed |= order.project.mask();
                        return false;
                    }
                    _ => (),
                }
            }
            true
        });
        old != self.completed
    }

    pub(crate) fn valid(&self, world: &World<DenseSection>, tick: u64) -> bool {
        let mut seen_projects = std::collections::BTreeSet::new();
        let mut seen_desks = std::collections::BTreeSet::new();
        self.completed < 1 << STUDIES.len()
            && self.observed < 1 << 8
            && STUDIES
                .iter()
                .all(|study| !self.complete(study.project) || self.observed(study.project))
            && self.orders.iter().all(|order| {
                let duration = u64::from(order.project.study().seconds) * 20;
                self.observed(order.project)
                    && !self.complete(order.project)
                    && seen_projects.insert(order.project)
                    && match order.work {
                        Work::Active { desk, due } => {
                            seen_desks.insert(desk)
                                && due > tick
                                && due - tick <= duration
                                && world
                                    .block(desk)
                                    .is_none_or(|state| breeding::is_part(state))
                        }
                        Work::Detached { remaining } => (1..=duration).contains(&remaining),
                    }
            })
    }
}

pub fn available(mask: Option<u16>, project: Project) -> bool {
    mask.is_none_or(|mask| Notebook::allows(mask, project))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AIR, BlockEdit, SectionPosition, content::BREEDING_TABLE};

    #[test]
    fn research_moves_from_observation_to_completion_without_double_spending() {
        let desk = BlockPosition([4, 2, 4]);
        let other = BlockPosition([8, 2, 4]);
        let mut world = World::new([SectionPosition::new([0; 3]).unwrap()]);
        world
            .apply(&[
                BlockEdit {
                    position: desk,
                    state: BREEDING_TABLE,
                },
                BlockEdit {
                    position: other,
                    state: BREEDING_TABLE,
                },
            ])
            .unwrap();
        let mut book = Notebook::default();
        let mut inventory = Inventory::default();
        assert!(
            book.start(Project::Waterwheel, desk, 0, &mut inventory)
                .is_err()
        );
        assert!(book.record(Observation::FlowingWater));
        assert!(!book.record(Observation::FlowingWater));
        assert!(
            book.start(Project::Waterwheel, desk, 0, &mut inventory)
                .is_err()
        );
        for (item, count) in [(Item::Lumber, 2), (Item::Stick, 2), (Item::PaperAndPen, 1)] {
            assert_eq!(inventory.deposit(Stack::new(item, count)), 0);
        }
        assert!(
            book.start(Project::Waterwheel, desk, 0, &mut inventory)
                .is_ok()
        );
        assert!(
            book.start(Project::Waterwheel, other, 1, &mut inventory)
                .is_err()
        );
        world
            .apply(&[BlockEdit {
                position: desk,
                state: AIR,
            }])
            .unwrap();
        assert!(!book.advance(&world, 800));
        assert_eq!(
            book.status(Project::Waterwheel, 900),
            Status::Paused { seconds: 80 }
        );
        assert!(book.valid(&world, 3_000));
        assert_eq!(
            book.start(Project::Waterwheel, other, 3_000, &mut inventory),
            Ok("已继续研究")
        );
        assert!(!book.advance(&world, 4599));
        assert!(book.advance(&world, 4600));
        assert_eq!(book.status(Project::Waterwheel, 4600), Status::Complete);
        assert_eq!(
            inventory
                .slots()
                .iter()
                .flatten()
                .map(|stack| stack.item)
                .collect::<Vec<_>>(),
            [Item::PaperAndPen]
        );
        assert!(available(Some(book.completed()), Project::Waterwheel));
        assert!(!available(Some(book.completed()), Project::FlourMill));
    }
}
