mod fire;
pub use fire::kitchen_burn_ticks;
mod exhibition;
pub(crate) use exhibition::Exhibition;
pub use exhibition::{Course, DiningAction, ExhibitSlots, MenuEntry, TableSummary};
mod records;
pub use records::{
    Award, BAKERY, CAMP_FOOD, MEAT_MENU, PANTRY, RAW_FOOD, REQUIRED_EQUIPMENT, advanced,
    daily_food, menu as chef_menu, table_food,
};
mod benefits;
pub use benefits::{Benefit, specialty};
mod ports;
pub use ports::{Inlet, Port, PortKind};
mod prep;
pub(crate) use prep::Preparations;
pub use prep::{
    Action as PrepAction, Operation as PrepOperation, Recipe as PrepRecipe, View as PrepView,
};
pub use prep::{RollingView, SHELF_SLOTS, ShelfAction, ShelfSlot, ShelfView};

pub use menu::{PreparationState, can_cut_raw};
pub use service::PreparationView;
pub(crate) use service::{Preparation, Service, tray::Ingredient as TrayIngredient};
mod service;
pub use service::{
    Action, Area, BoardSource, BoardView, CookbookRequest, DishRecord, HandSlot, HeatView,
    Progress, Room, SlotView, Source, StationJob, WorkAction, seasoning_capacity, serving_vessel,
    vessel,
};

mod rhythm;
pub use rhythm::CutRhythm;
mod run;
pub use run::{Gesture, Mode, Prompt, Quality, RunResult};

mod process;
pub use process::{ActionStep, Input, Output, Process, ProcessRule};
mod menu;
pub use menu::{
    Beat, CutStyle, Definition, Finish, Lane, Measure, Need, Recipe, Step, Technique, Worksite,
};

mod structure;

pub use structure::{ConnectedDevice, Connection, Fixture, GrillMount};

use crate::{
    AIR, BlockEdit, BlockPosition, BlockState, CraftingStation, DenseSection, HorizontalFacing,
    MultiblockDefinition, MultiblockPort, RayHit, World,
    content::{Item, KITCHEN_DRAWER, KITCHEN_DRAWER_OPEN, KITCHEN_TABLE},
};

pub static KITCHEN: MultiblockDefinition<1> = MultiblockDefinition {
    id: "sandbox:kitchen_table",
    controller_block: KITCHEN_TABLE,
    controller_item: Item::KitchenTable,
    shell_block: KITCHEN_DRAWER,
    shell: [[1, 0, 0]],
    ports: &[
        MultiblockPort {
            id: "drawer",
            offset: [1, 0, 0],
            face: [0, 0, -1],
            requires_air: false,
        },
        MultiblockPort {
            id: "worktop",
            offset: [0; 3],
            face: [0, 1, 0],
            requires_air: false,
        },
        MultiblockPort {
            id: "second_worktop",
            offset: [1, 0, 0],
            face: [0, 1, 0],
            requires_air: false,
        },
    ],
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Kitchen {
    pub anchor: BlockPosition,
    pub facing: HorizontalFacing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    Table,
    Drawer { open: bool },
}

impl Part {
    pub const fn decode(state: BlockState) -> Option<(Self, HorizontalFacing)> {
        if !is_kitchen(state) {
            return None;
        }
        let offset = state - KITCHEN_TABLE;
        let part = match offset / 4 {
            0 => Self::Table,
            1 => Self::Drawer { open: false },
            _ => Self::Drawer { open: true },
        };
        Some((part, HorizontalFacing::ALL[(offset % 4) as usize]))
    }

    pub const fn state(self, facing: HorizontalFacing) -> BlockState {
        let base = match self {
            Self::Table => KITCHEN_TABLE,
            Self::Drawer { open: false } => KITCHEN_DRAWER,
            Self::Drawer { open: true } => KITCHEN_DRAWER_OPEN,
        };
        base + facing as BlockState
    }
}

pub const fn is_kitchen(state: BlockState) -> bool {
    state >= KITCHEN_TABLE && state <= KITCHEN_DRAWER_OPEN + 3
}

pub const fn is_drawer(state: BlockState) -> bool {
    matches!(Part::decode(state), Some((Part::Drawer { .. }, _)))
}

impl Kitchen {
    pub fn from_part(at: BlockPosition, state: BlockState) -> Option<Self> {
        let (part, facing) = Part::decode(state)?;
        let anchor = match part {
            Part::Table => at,
            Part::Drawer { .. } => at.checked_offset(facing.rotate([-1, 0, 0]))?,
        };
        Some(Self { anchor, facing })
    }

    pub fn drawer(self) -> Option<BlockPosition> {
        let [drawer] = KITCHEN.shell_cells(self.anchor, self.facing)?;
        Some(drawer)
    }

    pub(crate) fn edits(self, removal: bool) -> Option<[BlockEdit; 2]> {
        let place = |position, part: Part| BlockEdit {
            position,
            state: if removal {
                AIR
            } else {
                part.state(self.facing)
            },
        };
        Some([
            place(self.anchor, Part::Table),
            place(self.drawer()?, Part::Drawer { open: false }),
        ])
    }

    pub fn intact(self, world: &World<DenseSection>) -> bool {
        world.block(self.anchor) == Some(Part::Table.state(self.facing))
            && self
                .drawer()
                .and_then(|at| world.block(at))
                .is_some_and(|state| {
                    Part::decode(state).is_some_and(|(part, facing)| {
                        matches!(part, Part::Drawer { .. }) && facing == self.facing
                    })
                })
    }

    pub fn station(world: &World<DenseSection>, hit: RayHit) -> Option<CraftingStation> {
        let state = world.block(hit.block)?;
        let (part, facing) = Part::decode(state)?;
        let kitchen = Self::from_part(hit.block, state)?;
        if !kitchen.intact(world) {
            return None;
        }
        if hit.face == [0, 1, 0] && hit.selection == worktop_bounds(part, facing) {
            Some(CraftingStation::Kitchen(kitchen.anchor))
        } else if let Part::Drawer { open } = part
            && hit.face == facing.front()
            && hit.selection == drawer_bounds(open, facing)
        {
            Some(CraftingStation::KitchenDrawer(hit.block))
        } else {
            None
        }
    }
}

fn bounds(
    [mut x0, y0, mut z0]: [i32; 3],
    [mut x1, y1, mut z1]: [i32; 3],
    facing: HorizontalFacing,
) -> [[f32; 3]; 2] {
    (x0, z0, x1, z1) = match facing {
        HorizontalFacing::North => (x0, z0, x1, z1),
        HorizontalFacing::East => (16 - z1, x0, 16 - z0, x1),
        HorizontalFacing::South => (16 - x1, 16 - z1, 16 - x0, 16 - z0),
        HorizontalFacing::West => (z0, 16 - x1, z1, 16 - x0),
    };
    [[x0, y0, z0], [x1, y1, z1]].map(|point| point.map(|v| v as f32 / 16.0))
}

fn worktop_bounds(part: Part, facing: HorizontalFacing) -> [[f32; 3]; 2] {
    match part {
        Part::Table => bounds([1, 15, 3], [16, 16, 15], facing),
        Part::Drawer { .. } => bounds([0, 15, 3], [15, 16, 15], facing),
    }
}

fn drawer_bounds(open: bool, facing: HorizontalFacing) -> [[f32; 3]; 2] {
    let depth = if open { 0 } else { 6 };
    bounds([0, 7, depth], [12, 11, depth + 2], facing)
}

pub(crate) fn selection_boxes(state: BlockState) -> impl Iterator<Item = [[f32; 3]; 2]> {
    let Some((part, facing)) = Part::decode(state) else {
        return [None; 3].into_iter().flatten();
    };
    let frame = match part {
        Part::Table => bounds([1, 0, 3], [16, 15, 15], facing),
        Part::Drawer { .. } => bounds([0, 0, 8], [15, 15, 15], facing),
    };
    [
        Some(worktop_bounds(part, facing)),
        Some(frame),
        match part {
            Part::Table => None,
            Part::Drawer { open } => Some(drawer_bounds(open, facing)),
        },
    ]
    .into_iter()
    .flatten()
}

/// Split a single physical seasoning unit. The bottle belongs to the
/// remainder until the final measure is spent. Loose seasoning has no cup.
fn split_measure(
    stack: crate::content::Stack,
    need: &mut u16,
) -> (crate::content::Stack, Option<crate::content::Stack>, bool) {
    let units = stack.seasoning_units().expect("measured seasoning");
    let used = u16::from(units).min(*need) as u8;
    *need -= u16::from(used);
    if let Some(flavor) = crate::glass::seasoning(stack.item) {
        let portion = crate::content::Stack::new(flavor, 1)
            .as_loose_seasoning()
            .with_seasoning_units(used);
        return (
            portion,
            (used < units).then(|| stack.with_seasoning_units(units - used)),
            used == units,
        );
    }
    if used == units {
        return (stack, None, stack.is_bottled_seasoning());
    }
    (
        stack.as_loose_seasoning().with_seasoning_units(used),
        Some(stack.with_seasoning_units(units - used)),
        false,
    )
}

pub(crate) fn stores(item: Item) -> bool {
    item.is_food()
        || item.is_raw_log()
        || item == Item::Charcoal
        || vessel(item)
        || seasoning_capacity(item).is_some()
        || Recipe::ALL.iter().any(|&recipe| {
            [Some(recipe.definition()), recipe.routine_variant()]
                .into_iter()
                .flatten()
                .any(|definition| {
                    definition
                        .needs
                        .iter()
                        .any(|need| need.options.contains(&item))
                })
        })
        || prep::uses_stock(item)
        || crate::CropKind::ALL
            .iter()
            .any(|crop| crop.produce() == item)
        || matches!(
            item,
            Item::CoarseFlour
                | Item::FineFlour
                | Item::SoySlurry
                | Item::PotatoSlurry
                | Item::Bowl
                | Item::Cup
                | Item::CeramicPot
                | Item::CeramicJar
                | Item::Waterskin
                | Item::WoodenBucket
                | Item::ChickenLeg
                | Item::MincedBeef
                | Item::MincedPork
                | Item::PorkRibs
                | Item::BeefPatty
                | Item::ChickenStock
                | Item::BeefStock
                | Item::MuttonStock
                | Item::PorkStock
                | Item::DirectDough
                | Item::HalfRisenDough
                | Item::RisenDough
        )
}

// Station roles describe physical blocks. Loose cookware also needs its
// base, and a mounted pan cannot be substituted with a bare grill.
fn guide_hearth(parts: &mut Vec<crate::guide::Part>, has_fire: bool) {
    use crate::guide::{Part, Role};
    if !has_fire {
        return;
    }
    let fuel = std::iter::once(Item::Charcoal)
        .chain(crate::content::ALL_LOGS)
        .filter(|&i| kitchen_burn_ticks(i).is_some())
        .collect::<Vec<_>>();
    parts.push(Part::options(Role::Fuel, &fuel, 0));
}
fn guide_tool(parts: &mut Vec<crate::guide::Part>, item: Item, role: crate::guide::Role) {
    use crate::guide::Part;
    if let Some(part) = parts
        .iter_mut()
        .find(|p| p.role == role && p.items == [item])
    {
        part.count += 1;
    } else {
        parts.push(Part::one(role, item, 1));
    }
}
pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method, Part, Role};
    let mut placement = Entry::from_rule(
        Method::Processing,
        "放置简易厨台",
        "kitchen.rs",
        vec![Part::one(Role::Station, Item::KitchenTable, 1)],
    );
    placement.note = "预留同层相邻两格，下方均需实心支撑。放下后从上方右键台面。";
    entries.push(placement);
    let mut drawer = Entry::from_rule(
        Method::Storage,
        "存取食材与器具",
        "kitchen.rs",
        vec![
            Part::one(Role::Station, Item::KitchenTable, 1),
            Part::options(
                Role::Input,
                &Item::ALL
                    .iter()
                    .copied()
                    .filter(|&item| stores(item))
                    .collect::<Vec<_>>(),
                0,
            ),
        ],
    );
    drawer.note = "从正面打开十格抽屉。每张抽屉台面增加五格暂存，厨柜单独收纳。";
    entries.push(drawer);
    prep::guide(entries);
    for &recipe in Recipe::ALL {
        let definition = recipe.definition();
        let mut parts = vec![Part::one(Role::Station, Item::KitchenTable, 1)];
        for lane in definition.lanes {
            match lane.site {
                Worksite::Table => {}
                Worksite::Stew | Worksite::Steam => {
                    guide_tool(&mut parts, Item::KitchenStove, Role::Station);
                    guide_tool(&mut parts, Item::KitchenBoilingPot, Role::Tool);
                    if lane.site == Worksite::Steam {
                        guide_tool(&mut parts, Item::KitchenSteamer, Role::Tool);
                    }
                }
                _ => {
                    guide_tool(&mut parts, lane.site.item(), Role::Station);
                    if let Some(m) = lane.site.mount() {
                        guide_tool(&mut parts, m.item(), Role::Tool);
                    }
                }
            }
        }
        if definition
            .needs
            .iter()
            .any(|need| need.measure == Measure::Seasoning)
        {
            guide_tool(&mut parts, Item::KitchenSpiceRack, Role::Station);
        }
        guide_hearth(&mut parts, definition.lanes.iter().any(|l| l.site.hot()));
        if let Some(vessel) = definition.vessel {
            parts.push(Part::one(Role::Input, vessel, 1));
        }
        for need in definition.needs {
            let mut input = Part::options(Role::Input, need.options, need.count);
            if need.optional {
                input.count = 0;
                input.quantity = crate::guide::Quantity::Range {
                    maximum: need.count,
                };
            }
            parts.push(input);
        }
        parts.push(Part::one(Role::Product, definition.product, 1));
        let mut entry =
            Entry::from_rule(Method::Processing, "在厨房出餐", "kitchen/menu.rs", parts);
        entry.note = if recipe == Recipe::EightTreasureCongee {
            "苹果干、草莓干各一份，一起下锅。"
        } else if recipe == Recipe::LanzhouBeefNoodles {
            "先做过手工面。熬牛高汤可得熟牛肉，挑战需两座装锅厨房灶。"
        } else if recipe == Recipe::CenturyEggTofu {
            "先做过豆腐。清香、醇厚米醋均可调汁。"
        } else if recipe == Recipe::SweetSourRibs {
            "肋排切段煨熟，用平煎盘翻煎收汁。"
        } else if recipe == Recipe::PanFriedBuns {
            "用半发面皮包汤冻肉馅，平煎盘煎底、加水盖焖。"
        } else if recipe == Recipe::BeefCurryRice {
            "现做挑战用两座装锅灶。日常也可用土豆炖牛肉和白饭，另加咖喱粉、细粉、餐盘。"
        } else if recipe == Recipe::CuminLamb {
            "厨房灶装串烤架。架上自带串签。"
        } else if recipe == Recipe::FruitCake {
            "冷却六秒后装饰。两侧是顶层，中间是夹层。"
        } else if recipe == Recipe::Cheesecake {
            "低档烘烤，出炉后静置六秒再脱模。"
        } else if recipe == Recipe::Pizza {
            "充分发面团擀底，铺料后高档烘烤。"
        } else if recipe.product_line() == Some(Item::HandmadeNoodles) {
            "先做过手工面。切配板可将面皮切成面条或宽面。"
        } else if recipe == Recipe::HainanChickenRice {
            "浸鸡和焖饭可共用一座灶。完美挑战需两座灶。"
        } else if recipe == Recipe::MeatWrap {
            "也可以将浸熟的鸡腿直接拆丝，配切片蔬菜卷饼。"
        } else {
            "在工位按食材加工。可选调料从调味架点选。"
        };
        entries.push(entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_worktops_and_the_drawer_follow_the_two_cells_across_section_edges() {
        let base = BlockPosition([15, 1, 15]);
        for facing in HorizontalFacing::ALL {
            let kitchen = Kitchen {
                anchor: base,
                facing,
            };
            let drawer = kitchen.drawer().unwrap();
            let mut world = World::new([base.split().0, drawer.split().0]);
            let edits = kitchen.edits(false).unwrap();
            world.apply(&edits).unwrap();
            assert!(kitchen.intact(&world));
            for edit in edits {
                assert_eq!(Kitchen::from_part(edit.position, edit.state), Some(kitchen));
                let (part, _) = Part::decode(edit.state).unwrap();
                assert_eq!(
                    Kitchen::station(
                        &world,
                        RayHit {
                            block: edit.position,
                            face: [0, 1, 0],
                            selection: worktop_bounds(part, facing),
                        }
                    ),
                    Some(CraftingStation::Kitchen(base)),
                );
            }
            let closed_front = RayHit {
                block: drawer,
                face: facing.front(),
                selection: drawer_bounds(false, facing),
            };
            assert_eq!(
                Kitchen::station(&world, closed_front),
                Some(CraftingStation::KitchenDrawer(drawer))
            );
            world
                .apply(&[BlockEdit {
                    position: drawer,
                    state: Part::Drawer { open: true }.state(facing),
                }])
                .unwrap();
            assert_eq!(Kitchen::station(&world, closed_front), None);
            assert_eq!(
                Kitchen::station(
                    &world,
                    RayHit {
                        selection: drawer_bounds(true, facing),
                        ..closed_front
                    }
                ),
                Some(CraftingStation::KitchenDrawer(drawer)),
            );
        }
    }
}
