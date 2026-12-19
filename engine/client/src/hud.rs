use std::{
    cell::Cell,
    sync::OnceLock,
    time::{Duration, Instant},
};

use bytemuck::{Pod, Zeroable};
use engine_core::{
    ActiveStatus, BlockState, CraftingStation, Game, HotbarPickup, InventorySlot, RayHit, Season,
    SmelterModule, StatusKind, TICK_INTERVAL, WORLD_DAY_TICKS, Weather, WeatherKind, block_name,
    content::{FIRE, FluidKind, Item, MODULE_SMELTER, STONE_BOUND_CHEST, Stack, is_plant},
};
use winit::{dpi::PhysicalPosition, keyboard::KeyCode};

use crate::cartography::{Cartography, MapView, TILE_EDGE, player_xz};
use crate::catalog::{self, Catalog, Placement, WidgetKind};
use crate::catalog_data;
use crate::font::{self, Glyph};
use crate::materials::VitalIcon;

pub(crate) mod chef;
pub(crate) mod chrome;
#[path = "handbook.rs"]
pub(crate) mod handbook;
pub(crate) mod key_bindings;
#[path = "lookup.rs"]
pub(crate) mod lookup;
pub(crate) mod research;
#[path = "status_info.rs"]
mod status_info;
pub(crate) mod water;
pub(crate) mod world_menu;

use chrome::{Button as UiButton, Tone};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct HudVertex {
    pub position: [f32; 2],
    pub color: [f32; 4],
    pub uv: [f32; 2],
    pub tile: u32,
}

const PANEL: [f32; 4] = [0.021, 0.027, 0.037, 0.9];
const TEXT: [f32; 4] = [0.92, 0.95, 0.98, 1.0];
const MUTED: [f32; 4] = [0.59, 0.65, 0.73, 1.0];
const ACTIVE: [f32; 4] = [0.49, 0.77, 0.96, 1.0];
mod guide_theme {
    pub const BACKDROP: [f32; 4] = [0.009, 0.014, 0.027, 1.0];
    pub const PANEL: [f32; 4] = [0.016, 0.026, 0.049, 0.94];
    pub const BOARD: [f32; 4] = [0.014, 0.022, 0.038, 0.98];
    pub const SURFACE: [f32; 4] = [0.042, 0.061, 0.097, 0.96];
    pub const RECESS: [f32; 4] = [0.008, 0.015, 0.029, 0.93];
    pub const SELECTED: [f32; 4] = [0.069, 0.119, 0.211, 0.97];
    pub const LINE: [f32; 4] = [0.097, 0.133, 0.190, 0.86];
    pub const COMPLETE: [f32; 4] = [0.29, 0.50, 0.82, 1.0];
    // White-yellow hover, amber pins and the charcoal widget border from FTB Quests.
    pub const HOVER: [f32; 4] = [1.0, 1.0, 0.352, 1.0];
    pub const GOLD: [f32; 4] = [0.939, 0.509, 0.012, 1.0];
    pub const BORDER: [f32; 4] = [0.011, 0.012, 0.013, 1.0];
}

const MINING_BLUE: [f32; 4] = [0.20, 0.59, 1.0, 1.0];
const MINING_RED: [f32; 4] = [0.96, 0.28, 0.27, 1.0];
pub(crate) struct MiningProgress {
    pub fraction: f32,
    pub blocked: bool,
}
const VIGNETTE_TILE: u32 = u32::MAX - 2;
const FURNACE_SLOT_COLORS: [[f32; 4]; 3] = [
    [0.19, 0.30, 0.42, 1.0],
    [0.42, 0.27, 0.13, 1.0],
    [0.16, 0.37, 0.29, 1.0],
];
const DEBUG_ACTIONS: [(KeyCode, &str); 7] = [
    (KeyCode::F7, "F7  Switch aimed policy"),
    (KeyCode::F8, "F8  Load smelter file"),
    (KeyCode::F9, "F9  Unload smelter"),
    (KeyCode::F10, "F10 Place smelter"),
    (KeyCode::F2, "F2  Pause / run"),
    (KeyCode::F3, "F3  Step paused world"),
    (KeyCode::F6, "F6  Reload materials"),
];
const WORLD_ACTIONS: [(KeyCode, &str); 5] = [
    (KeyCode::Tab, "Catalog"),
    (KeyCode::F4, "Uses"),
    (KeyCode::F5, "Save"),
    (KeyCode::KeyE, "Pack"),
    (KeyCode::KeyR, "Collect"),
];
const STATUS_ICON_SIZE: f32 = 16.0;
const STATUS_LIFT: f32 = 20.0;
const HOTBAR_HEIGHT: f32 = 22.0;
const VITAL_HEIGHT: f32 = 15.0;
const VITAL_BOTTOM: f32 = VITAL_HEIGHT + 2.0;
const VITAL_TOP: f32 = VITAL_BOTTOM + VITAL_HEIGHT + 3.0;
const HELD_LABEL_HEIGHT: f32 = 12.0;
const HELD_LABEL_TOP: f32 = VITAL_TOP + HELD_LABEL_HEIGHT + 3.0;
const AUX_METER_HEIGHT: f32 = 9.0;
const AUX_METER_TOP: f32 = HELD_LABEL_TOP + AUX_METER_HEIGHT + 4.0;
const NOTICE_TOP: f32 = AUX_METER_TOP + 16.0;

#[derive(Clone, Copy)]
pub(crate) struct DebugView {
    pub frame_ms: Option<f32>,
    pub step_us: Option<u64>,
    pub paused: bool,
}

struct Probe {
    state: BlockState,
    name: String,
    status: String,
    icon_tile: Option<u32>,
    progress: Vec<f32>,
    slots: Vec<(Option<Stack>, Option<usize>)>,
}

struct TooltipLine {
    text: String,
    color: [f32; 4],
    size: f32,
}

fn chinese_stack_name(stack: Stack) -> Option<String> {
    if matches!(stack.item, Item::DryBrick | Item::BrickMud) {
        let grade = stack
            .brick_kind()
            .unwrap_or(engine_core::brickwork::BrickKind::Common);
        let form = if stack.item == Item::DryBrick {
            "干坯"
        } else {
            "砖泥"
        };
        return Some(format!("{}{form}", grade.label()));
    }
    let line = stack.seed_line();
    let name_item = line.map_or(stack.item, |line| line.crop.produce());
    catalog_data::chinese_name(name_item).map(|name| match line.map(|line| line.crop) {
        Some(engine_core::CropKind::Cotton) => "棉籽".to_owned(),
        Some(_) => format!("{name}种子"),
        None => name.to_owned(),
    })
}

fn item_tooltip(
    player: &engine_core::Survival,
    stack: Stack,
    details: bool,
    station: CraftingStation,
    slot: InventorySlot,
) -> Vec<TooltipLine> {
    let line = stack.seed_line();
    let english = line.map_or_else(
        || stack.item.label().to_owned(),
        |line| format!("{} Seeds", line.crop.label()),
    );
    let chinese = chinese_stack_name(stack);
    let mut lines = Vec::new();
    if let Some(chinese) = chinese {
        lines.push(TooltipLine {
            text: chinese,
            color: TEXT,
            size: 1.12,
        });
        lines.push(TooltipLine {
            text: english,
            color: MUTED,
            size: 0.86,
        });
    } else {
        lines.push(TooltipLine {
            text: english,
            color: TEXT,
            size: 1.12,
        });
    }
    if let Some(units) = stack.seasoning_units() {
        lines.push(TooltipLine {
            text: format!(
                "调味用量  {} 小份",
                u32::from(units) * u32::from(stack.count)
            ),
            color: [0.63, 0.87, 0.72, 1.],
            size: 1.,
        });
    }
    if stack.item == Item::CottonBackpack {
        lines.push(TooltipLine {
            text: if slot == InventorySlot::Backpack {
                "右键打开  左键卸下".into()
            } else {
                "在随身界面按 Shift 点击装备".into()
            },
            color: MUTED,
            size: 0.86,
        });
    }
    if stack.item == Item::SeedBag {
        lines.push(TooltipLine {
            text: "主手持有时右键打开".into(),
            color: MUTED,
            size: 0.86,
        });
    }
    if stack.item == Item::SugarCane && details {
        lines.push(TooltipLine {
            text: "可播在同层共边有水的土、沙或耕地".into(),
            color: MUTED,
            size: 0.86,
        });
    }
    if !details {
        lines.push(TooltipLine {
            text: "Shift 查看详情".into(),
            color: MUTED,
            size: 0.86,
        });
        return lines;
    }
    use engine_core::content::{ItemCategory, ItemDetail};
    let definition = stack.definition();
    let category = match definition.category {
        ItemCategory::Terrain => "地形",
        ItemCategory::Plant => "植物",
        ItemCategory::Seed => "种子",
        ItemCategory::Produce => "农产",
        ItemCategory::Material => "材料",
        ItemCategory::Building => "建材",
        ItemCategory::Tool => "工具",
        ItemCategory::Armor => "防具",
        ItemCategory::Food => "食物",
        ItemCategory::Drink => "饮品",
        ItemCategory::Container => "容器",
        ItemCategory::Workstation => "工位",
        ItemCategory::Mechanism => "机械与信号",
    };
    lines.extend([
        TooltipLine {
            text: format!("{category}   堆叠上限 {}", definition.max_stack),
            color: TEXT,
            size: 0.92,
        },
        TooltipLine {
            text: definition.id.to_owned(),
            color: MUTED,
            size: 0.82,
        },
    ]);
    let mut facts = Vec::new();
    let contribution = player.stack_load(stack, station, slot);
    if contribution.points() > 0.0 {
        facts.push(format!("负重  {} 点", contribution.points()));
    }
    if stack.half_serving() {
        facts.push("剩余一份 · 半盘".into());
    }
    if let Some(effect) = engine_core::kitchen::Benefit::of(stack.item) {
        let quality = stack
            .kitchen_quality()
            .unwrap_or(engine_core::kitchen::Quality::Ordinary);
        facts.push(format!(
            "{}  {}  {} 秒",
            quality.label(),
            effect.label(),
            engine_core::kitchen::Benefit::duration(stack) / 20
        ));
        facts.push(effect.description().into());
    }
    if stack.thick_sauce() {
        facts.push("咖喱汁偏厚".into());
    }
    if stack.item == Item::FruitCake
        && let Some([a, b, c]) = stack.plate_layout()
    {
        let fruit = match (a != 1 || c != 1, b != 1) {
            (true, true) => "草莓和苹果",
            (true, false) => "草莓",
            (false, true) => "苹果",
            _ => "无水果",
        };
        facts.push(format!("顶层  {fruit}"));
    }
    if matches!(stack.item, Item::HalfRisenDough | Item::RisenDough) {
        facts.push(
            if stack.proofed_in_range() {
                "发酵料温适宜"
            } else {
                "发酵料温偏离"
            }
            .into(),
        );
    }
    if let Some(sources) = stack.food_sources() {
        let ingredients = sources
            .into_iter()
            .flatten()
            .map(|item| crate::catalog_data::chinese_name(item).unwrap_or_else(|| item.label()))
            .collect::<Vec<_>>();
        facts.push(format!("用料  {}", ingredients.join("、")));
    }
    for detail in stack.details() {
        match detail {
            ItemDetail::UseHint(text) => facts.push(text.into()),
            ItemDetail::Food {
                recovery: [food, saturation, water],
                nutrients: [protein, fat, vitamins, minerals],
            } => {
                let meal = player
                    .meal_preview(stack)
                    .expect("food has a serving profile");
                let description = match meal.group {
                    engine_core::FoodGroup::Water => "饮水不计餐次".to_owned(),
                    engine_core::FoodGroup::Mixed => "跨类配餐，解除偏食，可连续吃".to_owned(),
                    group if meal.reduced() => {
                        format!("{}偏食，本份饱和度减半（原 +{saturation}）", group.label())
                    }
                    group if meal.prior > 0 => {
                        format!(
                            "{}已连吃 {} 份，第四份起饱和度减半",
                            group.label(),
                            meal.prior
                        )
                    }
                    group => format!("{}，同类第四份起饱和度减半", group.label()),
                };
                lines.extend([
                    TooltipLine {
                        text: String::new(),
                        color: TEXT,
                        size: 0.40,
                    },
                    TooltipLine {
                        text: format!("饱食度 +{food}   饱和度 +{}", meal.saturation()),
                        color: [1.0, 0.76, 0.48, 1.0],
                        size: 1.0,
                    },
                    TooltipLine {
                        text: format!("水分 +{water}"),
                        color: [0.54, 0.83, 1.0, 1.0],
                        size: 1.0,
                    },
                ]);
                lines.push(TooltipLine {
                    text: description,
                    color: if meal.reduced() {
                        [1.0, 0.56, 0.38, 1.0]
                    } else {
                        MUTED
                    },
                    size: 0.9,
                });
                facts.push(format!(
                    "蛋白 {protein}  脂肪 {fat}  维生素 {vitamins}  微量元素 {minerals}"
                ));
            }
            ItemDetail::Durability { remaining, maximum } => {
                facts.push(format!("耐久  {remaining} / {maximum}"));
            }
            ItemDetail::Quantity {
                label,
                current,
                maximum,
            } => {
                facts.push(format!("{label}  {current} / {maximum}"));
            }
            ItemDetail::Wood(species) => {
                let properties = species.properties();
                let source = if stack.max_durability().is_some() {
                    "木柄"
                } else {
                    "树种"
                };
                let species_name = if stack.item == Item::TreeCutting
                    && species == engine_core::content::WoodSpecies::Apple
                {
                    "结果橡树"
                } else {
                    species.chinese_name()
                };
                facts.push(format!("{source}  {species_name}"));
                if stack.item == Item::Lumber {
                    facts.push(format!(
                        "硬度  {}%    重量  {}%",
                        properties.hardness, properties.weight
                    ));
                }
            }
            ItemDetail::Seed(line) => {
                let ground = if line.crop == engine_core::CropKind::Rice {
                    "紧邻水格的耕地"
                } else {
                    "耕地"
                };
                facts.push(format!("适种地  {ground}"));
                if let Some(parents) = line.parents {
                    facts.push(format!(
                        "配种  主 {:04X} × 副 {:04X}",
                        parents.primary & 0xffff,
                        parents.secondary & 0xffff,
                    ));
                }
                if let Some(name) = crate::catalog_data::chinese_name(line.crop.produce()) {
                    facts.push(format!("收获物  {name}"));
                }
                append_seed_observations(player, line, &mut facts);
            }
            ItemDetail::CropLine(line) => append_seed_observations(player, line, &mut facts),
            ItemDetail::SheafYield { grain, seeds } => {
                facts.push(format!("每捆脱粒  麦粮 {grain}  麦种 {seeds}  长秆 1"));
            }
            ItemDetail::BrickKind(kind) => facts.push(format!("砖种 {}", kind.label())),
            ItemDetail::Drying { elapsed, total } => {
                facts.push(format!(
                    "阴干进度  {}%",
                    u32::from(elapsed) * 100 / u32::from(total)
                ));
            }
            ItemDetail::VesselContents { water, capacity } => {
                let kind = if water.is_empty() {
                    "水量"
                } else if water.is_boiled() {
                    "熟水"
                } else {
                    "生水"
                };
                facts.push(format!("{kind}  {}/{capacity} 杯", water.amount()));
            }
        }
    }
    if let Some(reading) = player.food_freshness(stack) {
        facts.push(format!(
            "鲜度  {}　变质 {}%",
            reading.stage.label(),
            reading.spoilage
        ));
    }
    if !facts.is_empty() {
        lines.push(TooltipLine {
            text: String::new(),
            color: TEXT,
            size: 0.40,
        });
        lines.extend(facts.into_iter().map(|text| TooltipLine {
            text,
            color: TEXT,
            size: 0.96,
        }));
    }
    lines
}

fn append_seed_observations(
    player: &engine_core::Survival,
    line: engine_core::SeedLine,
    facts: &mut Vec<String>,
) {
    if let Some(observed) = player.observed_line(line) {
        facts.push(format!(
            "田间观察  {} 次采收，单株最多 {} 份",
            observed.harvests, observed.largest_yield
        ));
    } else {
        facts.push("采收成熟作物后可查看田间观察".into());
    }
}

fn kiln_phase_label(status: &str) -> &str {
    match status {
        "Air drying" => "窑体阴干中",
        "Relight the shell firing" => "窑火已熄，可重新点火",
        "Setting the kiln shell" => "干烧中",
        "Kiln shell cooling" => "窑体冷却中",
        "Load fuel and light the batch" => "装燃料，从窑口点火",
        "Ready for a dry vessel or bricks" => "可装干器坯、砖坯或陶模",
        "Add fuel and relight" => "补燃料后重新点火",
        "Heating" => "升温中",
        "Holding residual heat" => "余温保温中",
        "High-temperature firing" => "高温烧制中",
        "Firing" => "烧制中",
        "Batch cooling" => "冷却中",
        "Batch ready to take" => "可以取出成品",
        "Check the kiln walls and opening" | "Check the patched walls and opening" => {
            "检查窑壁和窑口"
        }
        "Repair patches air drying" => "补土阴干中",
        "Relight the repair" => "补烧已熄，可重新点火",
        "Firing the repair" => "补烧中",
        "Repair cooling" => "修补面冷却中",
        _ => status,
    }
}

const HEAT_LABELS: [&str; 6] = ["冰冷", "冷", "常温", "温暖", "热", "滚烫"];

fn heat_band(celsius: f32) -> usize {
    [2.0, 12.0, 24.0, 50.0, 220.0].partition_point(|&limit| celsius >= limit)
}

fn heat_label(celsius: f32) -> &'static str {
    HEAT_LABELS[heat_band(celsius)]
}

pub(crate) fn probe_item(state: BlockState) -> Option<Item> {
    use engine_core::content as blocks;
    match state {
        blocks::DAM_OUTLET..=blocks::DAM_OUTLET_WEST => return Some(Item::DamOutlet),
        blocks::WOODEN_WATER_MERGER..=blocks::WOODEN_WATER_MERGER_WEST => {
            return Some(Item::WoodenWaterMerger);
        }
        blocks::WOODEN_DAM_GATE..=blocks::WOODEN_DAM_GATE_WEST => return Some(Item::WoodenDamGate),
        _ => {}
    }
    if let Some((fixture, _)) = engine_core::kitchen::Fixture::decode(state) {
        return Some(fixture.item());
    }
    if engine_core::large_kiln::bellows_facing(state).is_some() {
        return Some(Item::WoodenBellows);
    }
    if engine_core::oven::facing(state).is_some() {
        return Some(Item::BrickOven);
    }
    if engine_core::content::is_brick_mold(state) {
        return Some(Item::BrickMold);
    }
    if engine_core::content::brick_dryer_core(state).is_some() {
        return Some(Item::BrickDryerCore);
    }
    if engine_core::content::is_large_grain_jar(state) {
        return Some(Item::LargeGrainJar);
    }
    if engine_core::content::large_kiln_core(state).is_some() {
        return Some(Item::LargeKilnCore);
    }
    if engine_core::content::WoodSpecies::from_lumber_block(state).is_some() {
        return Some(Item::Lumber);
    }
    if let Some(pile) = engine_core::brickwork::BrickPile::decode(state) {
        return Some(if pile.wet > 0 {
            Item::WetBrick
        } else {
            Item::DryBrick
        });
    }
    if state == engine_core::content::SIEVE {
        return Some(Item::SieveFrame);
    }
    if engine_core::content::is_butcher_rack(state) {
        return Some(Item::ButcherRack);
    }
    if engine_core::content::is_chicken_nest(state) {
        return Some(Item::ChickenNest);
    }
    if let Some(item) = engine_core::shelter::item_for(state) {
        return Some(item);
    }
    if engine_core::lamp::is_lamp(state) {
        return Some(Item::ClayOilLamp);
    }
    if let Some(part) = engine_core::farmstead::transmission::part_item(state) {
        return Some(part);
    }
    static BLOCK_ITEMS: std::sync::OnceLock<Vec<Option<Item>>> = std::sync::OnceLock::new();
    let items = BLOCK_ITEMS.get_or_init(|| {
        let mut items = vec![None; engine_core::content::LAST_BLOCK as usize + 1];
        for &item in Item::ALL {
            if let Some(state) = item.block().or_else(|| item.placed_cup()) {
                items[state as usize].get_or_insert(item);
            }
        }
        items
    });
    items.get(state as usize).copied().flatten()
}

fn probe_block_name(state: BlockState) -> &'static str {
    use engine_core::content as block;
    if engine_core::content::kiln_core(state).is_some() {
        return "陶窑芯";
    }
    if state == engine_core::content::DRY_ADOBE {
        return "阴干土坯";
    }
    match state {
        STONE_BOUND_CHEST => "石框储物箱",
        block::SIEVE_FRAME => "空筛架",
        block::SIEVE => "手筛",
        state if block::is_butcher_rack(state) => "木架钩",
        block::CHICKEN_NEST | block::CHICKEN_NEST_WITH_EGG => "鸡窝",
        state if engine_core::shelter::item_for(state) == Some(Item::FoldingShelter) => "折叠木棚",
        block::WORKSHOP_SHELTER_POST..=block::WORKSHOP_SHELTER_LAST => "高作业棚",
        block::PAVING_BRICKS => "铺地砖",
        block::LIMESTONE => "石灰岩",
        block::NATIVE_COPPER_ORE => "含自然铜的岩石",
        block::MORTARED_BRICKS => "勾缝砖",
        block::CLAY_OIL_LAMP..=block::CLAY_OIL_LAMP_LAST => "陶油灯",
        state if block::is_grain_cabinet(state) => "储粮柜",
        state if engine_core::cellar::is_shelf(state) => "窖架",
        state if block::is_large_grain_jar(state) => "带盖大陶罐",
        block::WET_GRAIN_JAR => "大陶罐湿坯",
        block::DRY_GRAIN_JAR => "大陶罐干坯",
        state if block::is_advanced_workbench(state) => "高级工作台",
        state if engine_core::farmstead::is_waterwheel(state) => "木水轮",
        s if engine_core::farmstead::transmission::is_shaft(s) => "木制传动轴",
        s if engine_core::farmstead::transmission::fitting(s) => {
            match engine_core::farmstead::transmission::base(s) {
                block::WOODEN_ELBOW => "木制转向箱",
                block::WOODEN_SPLITTER => "木制分动箱",
                _ if s >= block::CLUTCH_OPEN => "木制离合器 · 断开",
                _ => "木制离合器 · 接合",
            }
        }
        state if block::is_water_mill(state) => "水力石磨",
        state if block::is_water_thresher(state) => "水力脱粒机",
        state if block::is_seed_winnower(state) => "水力风选机",
        state if engine_core::farmstead::breeding::is_part(state) => "农作台",
        block::WOODEN_WATER_TANK => "木蓄水箱",
        block::COMPOST_BIN => "堆肥箱",
        block::WATER_MIXER..=block::WATER_MIXER_WEST => "水力搅拌机",
        block::FERTILIZER_VAT..=block::FERTILIZER_VAT_LAST => "肥液木缸",
        block::WOODEN_FLUME..=block::WOODEN_FLUME_WEST => "木渠",
        block::WOODEN_WATER_PIPE..=block::WOODEN_WATER_PIPE_Y => "木水管",
        block::WOODEN_WATER_VALVE..=block::WOODEN_WATER_VALVE_OPEN_Z => "木水阀",
        block::WOODEN_SPRINKLER..=block::WOODEN_SPRINKLER_WEST => "木喷头",
        block::LEAVES => "橡树树叶",
        block::BIRCH_LEAVES => "白桦树叶",
        block::SPRUCE_LEAVES => "云杉树叶",
        block::POPLAR_LEAVES => "杨树树叶",
        block::APPLE_LEAVES => "苹果树叶",
        block::ACACIA_LEAVES => "金合欢树叶",
        block::COAL_ORE => "煤矿石",
        block::ANDESITE => "安山岩",
        block::TUFF => "凝灰岩",
        block::RIVER_GRASS => "河草",
        block::KELP => "海带",
        FIRE => "火",
        MODULE_SMELTER => "模块熔炉",
        _ if block::is_signal_wire(state) => "信号线",
        block::SIGNAL_SWITCH_ON => "信号开关",
        block::ACTUATOR_ON => "执行器",
        _ if block::straw_bed(state).is_some() => "草床",
        _ if block::is_brick_mold(state) => "四联石模",
        _ if block::brick_dryer_core(state).is_some() => "低温烘干炉",
        _ if block::brick_charcoal_pit(state).is_some() => "砖砌大炭坑",
        _ if block::is_charcoal_pit(state) => "炭坑",
        block::CERAMIC_JAR => "陶罐",
        _ if engine_core::brickwork::BrickPile::decode(state).is_some() => "砖坯",
        _ if block::is_cutting_board(state) => "分切板",
        block::STONE_MORTAR => "旧石臼",
        _ if block::waymarker_direction(state).is_some() => "石路标",
        _ if engine_core::fence::Gate::at(state).is_some() => "栅栏门",
        _ if block::is_stone_stove(state) => "石灶",
        _ if engine_core::kitchen::is_kitchen(state) => "简易厨台",
        _ if block::is_campfire(state) => {
            if block::lit_campfire(state) {
                "火堆"
            } else {
                "木堆"
            }
        }
        _ => match FluidKind::at(state) {
            Some(FluidKind::Water) => "水",
            Some(FluidKind::Lava) => "岩浆",
            None => probe_item(state)
                .and_then(crate::catalog_data::chinese_name)
                .unwrap_or_else(|| match block_name(state) {
                    Some("sandbox:slate") => "板岩",
                    Some("sandbox:chalk") => "白垩",
                    Some("sandbox:copper") => "铜",
                    Some("sandbox:relay") => "继电器",
                    Some("sandbox:lamp") => "灯",
                    _ => "方块",
                }),
        },
    }
}

fn probe_status(status: &str) -> &str {
    match status {
        "Seed source" => "种源",
        "Mature" => "已成熟",
        "Growth" => "生长",
        "Moisture" => "湿度",
        "Structure incomplete" => "未成型",
        "Structure complete" => "已成型",
        "Kiln mouth blocked" => "窑口堵塞",
        "Drying" => "阴干",
        "Right-click to rest" => "右键休息",
        "Right-click to open" => "右键开门",
        "Right-click to close" => "右键关门",
        "Hold right-click with a stone knife" => "持小石刀按住右键分切",
        "Place whole fish or bone-in mutton" => "可放整鱼或带骨羊肉",
        "North" => "朝向北",
        "East" => "朝向东",
        "South" => "朝向南",
        "West" => "朝向西",
        "Flour ready" => "面粉可取",
        "Grinding" => "研磨中",
        "Empty jar" => "空罐",
        "Empty" => "空",
        "Lit" => "燃烧中",
        "Burn time left" => "剩余燃烧时间",
        "Heat paused" => "加热暂停",
        "Unlit" => "未点燃",
        "Meal ready" => "熟食可取",
        "Add a cup of boiled water" => "加入一杯熟水",
        "Ready to take" | "Ready to collect" => "可以取出",
        "Use the fire drill" => "可用火钻点火",
        "Burning - cover with dirt" => "燃烧中，可覆土",
        "Check the earth walls and opening" => "检查土壁和开口",
        "Covered - heating" => "覆土加热中",
        "Carbonizing" => "炭化中",
        "Cold - uncover to relight" => "已冷却，掀盖后可复火",
        "Cooling under cover" => "覆土冷却中",
        "Cool - right-click to remove the cover" => "已冷却，右键掀盖",
        "No matching recipe" => "无匹配配方",
        "Dormant" => "待机",
        "Output full" => "产物格已满",
        "Waiting for ore" => "等待矿料",
        "Waiting for fuel" => "等待燃料",
        "Processing" => "加工中",
        "Peeling log" => "去皮中",
        "Carving workbench" => "雕刻工作台",
        "Cutting ingredient" => "分切食材",
        _ => kiln_phase_label(status),
    }
}

impl Probe {
    fn read_wooden_cart(game: &Game, details: bool) -> Option<(Self, Option<MiningProgress>)> {
        let id = game.target_wooden_cart()?;
        let mode = game.survival()?;
        let (_, cart) = mode
            .wooden_carts()
            .find(|(candidate, _)| *candidate == id)?;
        let towed = mode.towing_cart() == Some(id);
        let mut probe = Self {
            state: engine_core::AIR,
            name: "木车".into(),
            status: if towed { "牵引中" } else { "已停车" }.into(),
            icon_tile: crate::materials::inventory_sprite(Stack::new(Item::WoodenCart, 1)),
            progress: Vec::new(),
            slots: Vec::new(),
        };
        if details {
            probe.status = if towed {
                "牵引中  Shift 右键停车"
            } else {
                "右键装卸  Shift 右键牵引"
            }
            .into();
            probe.slots = cart
                .cargo()
                .iter()
                .flatten()
                .map(|&stack| (Some(stack), None))
                .collect();
        }
        Some((probe, None))
    }

    fn read_animal(game: &Game, details: bool) -> Option<(Self, Option<MiningProgress>)> {
        use engine_core::inspection::inspect_animal;
        let inspection = inspect_animal(game, details)?;
        let animal = inspection.animal;
        let name = animal.kind.chinese_name();
        let stage = if animal.young() { "幼体" } else { "成体" };
        let status = if animal.domesticated {
            "已驯养"
        } else {
            "野生"
        };
        let mut probe = Self {
            state: engine_core::AIR,
            name: name.to_owned(),
            status: String::new(),
            icon_tile: None,
            progress: Vec::new(),
            slots: Vec::new(),
        };
        let fraction = game.survival()?.slaughter_progress(animal.id, game.tick());
        let mut status = vec![format!("{status}  {stage}")];
        if fraction.is_some() {
            status.push("屠宰中".to_owned());
        }
        probe.add_details(status, inspection.details);
        let progress = fraction.map(|fraction| MiningProgress {
            fraction,
            blocked: false,
        });
        Some((probe, progress))
    }

    fn read(game: &Game, hit: RayHit, details: bool) -> Option<Self> {
        use engine_core::inspection::{InspectionKind, inspect_block};
        if hit.selection == engine_core::forestry::HANGING_APPLE_BOUNDS {
            return Some(Self {
                state: engine_core::content::APPLE_FRUIT_SITE,
                name: "苹果".into(),
                status: "熟果，右键摘取".into(),
                icon_tile: crate::materials::inventory_sprite(Stack::new(Item::Apple, 1)),
                progress: Vec::new(),
                slots: Vec::new(),
            });
        }
        let inspection = inspect_block(game, hit, details)?;
        let state = inspection.state;
        let mut probe = Self {
            state,
            name: probe_block_name(state).into(),
            status: String::new(),
            icon_tile: probe_item(state)
                .and_then(|item| crate::materials::inventory_sprite(Stack::new(item, 1))),
            progress: Vec::new(),
            slots: Vec::new(),
        };
        if engine_core::content::is_farmland(state) {
            probe.name = if engine_core::content::is_degraded_farmland(state) {
                "退化耕地"
            } else {
                "耕地"
            }
            .into();
            probe.icon_tile = Some(crate::materials::surface_layer(state, [0, 1, 0], false));
        } else if state == FIRE || is_plant(state) || FluidKind::at(state).is_some() {
            probe.icon_tile = Some(crate::materials::surface_layer(state, [0, 0, 1], false));
        }
        match inspection.kind {
            InspectionKind::Block => {}
            InspectionKind::Crop { kind, stage, wild } => {
                let name = crate::catalog_data::chinese_name(kind.produce()).unwrap_or("作物");
                probe.name = if wild {
                    format!("野生{name}")
                } else {
                    name.into()
                };
                probe.icon_tile = Some(crate::materials::crop_layer(kind, stage));
            }
            InspectionKind::Bed => probe.icon_tile = None,
            InspectionKind::Kiln => {
                probe.name = if engine_core::content::large_kiln_core(state).is_some() {
                    "大陶窑"
                } else {
                    "小陶窑"
                }
                .into();
            }
            InspectionKind::Camp(_) if engine_core::content::is_stone_stove(state) => {
                probe.icon_tile = None;
            }
            InspectionKind::Camp(title) => {
                probe.name = match title {
                    "Campfire and pot" => "炊煮火堆",
                    "Campfire and rack" => "烤架火堆",
                    "Campfire" => "火堆",
                    _ => "木堆",
                }
                .into();
                probe.icon_tile = Some(crate::materials::face_layer(
                    engine_core::content::CAMPFIRE,
                    1,
                ));
            }
            InspectionKind::CharcoalPit
                if engine_core::content::brick_charcoal_pit(state).is_none() =>
            {
                probe.icon_tile = crate::materials::item_sprite(Item::Charcoal)
            }
            InspectionKind::CharcoalPit => {}
        }
        let mut rows = Vec::new();
        if let Some(item) = engine_core::content::hanging_carcass(state)
            .and_then(engine_core::content::carcass_item)
        {
            let name = crate::catalog_data::chinese_name(item).unwrap_or(item.label());
            rows.push(name.to_owned());
        }
        if details
            && let Some(species) = engine_core::content::WoodSpecies::from_lumber_block(state)
        {
            rows.push(format!("树种 {}", species.chinese_name()));
        }
        probe.add_details(rows, inspection.details);
        Some(probe)
    }

    fn add_details(
        &mut self,
        mut rows: Vec<String>,
        details: Vec<engine_core::inspection::InspectionDetail>,
    ) {
        use engine_core::inspection::InspectionDetail;
        for detail in details {
            match detail {
                InspectionDetail::Text(text) => rows.push(probe_status(&text).into()),
                InspectionDetail::Ratio {
                    label,
                    current,
                    maximum,
                } => {
                    rows.push(format!("{} {current}/{maximum}", probe_status(label)));
                }
                InspectionDetail::Temperature(celsius) => {
                    rows.push(format!("温度 {}", heat_label(celsius)))
                }
                InspectionDetail::Duration { label, seconds } => {
                    let minutes = seconds / 60;
                    let seconds = seconds % 60;
                    let time = if minutes == 0 {
                        format!("{seconds} 秒")
                    } else {
                        format!("{minutes} 分 {seconds} 秒")
                    };
                    rows.push(format!("{} {time}", probe_status(label)));
                }
                InspectionDetail::Progress { label, fraction } => {
                    let fraction = fraction.clamp(0.0, 1.0);
                    if let Some(label) = label {
                        rows.push(format!(
                            "{} {}%",
                            probe_status(label),
                            (fraction * 100.0).floor() as u8
                        ));
                    }
                    self.progress.push(fraction);
                }
                InspectionDetail::Items {
                    slots,
                    furnace_roles,
                } => {
                    self.slots.extend(
                        slots
                            .into_iter()
                            .enumerate()
                            .map(|(index, stack)| (stack, furnace_roles.then_some(index))),
                    );
                }
            }
        }
        self.status = rows.join("\n");
    }
}

#[derive(Default)]
pub struct DamageTrail {
    health: f32,
    loss: Option<(f32, Instant)>,
}

fn wound_vignette(health: f32) -> [f32; 4] {
    let missing = (1.0 - health / 20.0).clamp(0.0, 1.0);
    let critical = ((4.0 - health) / 4.0).clamp(0.0, 1.0);
    [0.35 * critical, 0.0, 0.0, 0.74 * missing.powf(1.35)]
}

impl DamageTrail {
    fn amount(&self, now: Instant) -> f32 {
        self.loss.map_or(self.health, |(before, at)| {
            let time = now.saturating_duration_since(at).as_secs_f32();
            let remaining = (1.0 - (time - 0.16).max(0.0) / 0.45).max(0.0);
            self.health + (before - self.health) * remaining.powi(2)
        })
    }

    pub fn update(&mut self, health: f32, now: Instant) -> f32 {
        if health < self.health {
            self.loss = Some((self.amount(now), now));
        } else if health > self.health {
            self.loss = None;
        }
        self.health = health;
        self.amount(now)
    }
}

struct PackLayout {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    scale: f32,
}

impl PackLayout {
    // The inventory uses two layout units per GUI pixel.
    const SLOT: usize = 32;
    const PITCH: usize = 36;
    const GRID_WIDTH: usize = 8 * Self::PITCH + Self::SLOT;
    const WIDTH: usize = 352;
    const BAG_TOP: usize = 168;
    const HOTBAR_TOP: usize = 284;
    const MACHINE_BAG_TOP: usize = 141;
    const MACHINE_HOTBAR_TOP: usize = Self::MACHINE_BAG_TOP + 2 * Self::PITCH + Self::SLOT + 9;
    const PREVIEW_WIDTH: usize = 83;
    const PREVIEW_GAP: usize = 4;
    const STORAGE_TOP: usize = 28;
    const STORAGE_BAG_GAP: usize = 14;
    const STORAGE_HOTBAR_GAP: usize = 12;

    fn storage_tops(station: CraftingStation) -> (usize, usize) {
        let bag_top = Self::STORAGE_TOP
            + (station.storage_rows() - 1) * Self::PITCH
            + Self::SLOT
            + Self::STORAGE_BAG_GAP;
        let hotbar_top = bag_top + 2 * Self::PITCH + Self::SLOT + Self::STORAGE_HOTBAR_GAP;
        (bag_top, hotbar_top)
    }

    fn new([window_width, window_height]: [f32; 2], station: CraftingStation) -> Self {
        let scale = inventory_gui_scale([window_width, window_height]) / 2.0;
        let width = Self::WIDTH as f32;
        let height = if station.storage_rows() != 0 {
            (Self::storage_tops(station).1 + Self::SLOT + 16) as f32
        } else if matches!(
            station,
            CraftingStation::Kiln(_) | CraftingStation::Furnace(_)
        ) {
            (Self::MACHINE_HOTBAR_TOP + Self::SLOT + 14) as f32
        } else {
            332.0
        };
        Self {
            left: (window_width - width * scale) / 2.0,
            top: (window_height - height * scale) / 2.0,
            width,
            height,
            scale,
        }
    }

    fn sort_buttons(
        &self,
        station: CraftingStation,
    ) -> impl Iterator<Item = ([f32; 4], &'static str, engine_core::SlotAction)> {
        let s = self.scale;
        let button = |x: f32| [self.left + x * s, self.top + 4. * s, 55. * s, 19. * s];
        let storage = station.sortable_storage();
        let label = match station {
            CraftingStation::WoodenBox(_) => "整理木盒",
            CraftingStation::Chest(_) => "整理箱子",
            CraftingStation::CottonBackpack(_) => "整理包内",
            CraftingStation::GrainCabinet(_) => "整理粮柜",
            CraftingStation::LargeGrainJar(_) => "整理罐内",
            CraftingStation::CellarShelf(_) => "整理窖架",
            _ => "整理容器",
        };
        [
            storage.then_some((button(222.), label, engine_core::SlotAction::SortStorage)),
            (storage || station == CraftingStation::Player).then_some((
                button(281.),
                "整理背包",
                engine_core::SlotAction::SortBag,
            )),
        ]
        .into_iter()
        .flatten()
    }

    fn cart_load_rect(&self) -> [f32; 4] {
        [
            self.left + (self.width - 112.0) * self.scale,
            self.top + 4.0 * self.scale,
            96.0 * self.scale,
            20.0 * self.scale,
        ]
    }

    fn slot(&self, station: CraftingStation, slot: InventorySlot) -> [f32; 4] {
        let pitch = Self::PITCH;
        let left = (Self::WIDTH - Self::GRID_WIDTH) / 2;
        let machine = matches!(
            station,
            CraftingStation::Kiln(_) | CraftingStation::Furnace(_)
        );
        let storage = station.storage_rows() != 0;
        let (bag_top, hotbar_top) = if storage {
            Self::storage_tops(station)
        } else if machine {
            (Self::MACHINE_BAG_TOP, Self::MACHINE_HOTBAR_TOP)
        } else {
            (Self::BAG_TOP, Self::HOTBAR_TOP)
        };
        let (x, y) = match slot {
            InventorySlot::Bag(i) if i < 9 => (left + i * pitch, hotbar_top),
            InventorySlot::Bag(i) => (left + (i - 9) % 9 * pitch, bag_top + (i - 9) / 9 * pitch),
            InventorySlot::Container(i) if matches!(station, CraftingStation::Kiln(_)) => {
                (29 + i * 65, 53)
            }
            InventorySlot::Container(i) if machine => (42 + i * 73, 53),
            InventorySlot::Container(i) if storage => {
                let columns = station.storage_columns();
                let column = match station {
                    CraftingStation::MealBox(_) => 4,
                    CraftingStation::GrainSack(_) => i + 3,
                    _ => i % columns + (9 - columns) / 2,
                };
                (
                    left + column * pitch,
                    Self::STORAGE_TOP + i / columns * pitch,
                )
            }
            InventorySlot::Grid(_) | InventorySlot::Result => {
                let (grid_left, grid_top, result_left, result_y) = match station {
                    CraftingStation::Player => (196, 36, 308, 56),
                    CraftingStation::BreedingTable(_) => (188, 48, 307, 48),
                    CraftingStation::Loom(_)
                    | CraftingStation::WoodenPress(_, _)
                    | CraftingStation::WaterMill(_) => (130, 56, 260, 56),
                    CraftingStation::Table(_)
                    | CraftingStation::AdvancedTable(_)
                    | CraftingStation::Kitchen(_) => {
                        let grid_width = 2 * pitch + Self::SLOT;
                        let left = (Self::WIDTH - grid_width) / 2;
                        (
                            left,
                            30,
                            left + grid_width + 30,
                            30 + (station.edge() - 1) * pitch / 2,
                        )
                    }
                    _ => (192, 30, 316, 30 + (station.edge().max(1) - 1) * pitch / 2),
                };
                if let InventorySlot::Grid(i) = slot {
                    (grid_left + i % 3 * pitch, grid_top + i / 3 * pitch)
                } else {
                    (result_left, result_y)
                }
            }
            InventorySlot::Equipment(i) => (left, 16 + i * pitch),
            InventorySlot::Offhand => (154, 124),
            InventorySlot::Backpack => (154, 88),
            _ => unreachable!("Slot is outside the inventory layout"),
        };
        let span = Self::SLOT as f32 * self.scale;
        [
            self.left + x as f32 * self.scale,
            self.top + y as f32 * self.scale,
            span,
            span,
        ]
    }

    fn shows_player(station: CraftingStation) -> bool {
        station == CraftingStation::Player
    }

    fn slots(station: CraftingStation) -> impl Iterator<Item = InventorySlot> {
        let container_slots = station.container_slots();
        let container = container_slots != 0;
        let player_slots = Self::shows_player(station);
        (0..36)
            .map(InventorySlot::Bag)
            .chain((0..container_slots).map(InventorySlot::Container))
            .chain(
                (0..9)
                    .filter(move |&slot| station.has_grid_slot(slot))
                    .map(InventorySlot::Grid),
            )
            .chain((0..if player_slots { 4 } else { 0 }).map(InventorySlot::Equipment))
            .chain(player_slots.then_some(InventorySlot::Offhand))
            .chain(player_slots.then_some(InventorySlot::Backpack))
            .chain((!container).then_some(InventorySlot::Result))
    }

    fn timber_mode_rect(&self, index: usize) -> [f32; 4] {
        let s = self.scale;
        [
            self.left + (111 + index * 59) as f32 * s,
            self.top + 106.0 * s,
            55.0 * s,
            20.0 * s,
        ]
    }

    fn kiln_cancel_rect(&self) -> [f32; 4] {
        [
            self.left + 200.0 * self.scale,
            self.top + 101.0 * self.scale,
            66.0 * self.scale,
            17.0 * self.scale,
        ]
    }

    fn kiln_guide_rect(&self, help: bool) -> [f32; 4] {
        [
            self.left + 273.0 * self.scale,
            self.top + if help { 12.0 } else { 105.0 } * self.scale,
            61.0 * self.scale,
            20.0 * self.scale,
        ]
    }

    fn slot_at(
        &self,
        station: CraftingStation,
        cursor: PhysicalPosition<f64>,
    ) -> Option<InventorySlot> {
        Self::slots(station).find(|&slot| inside(self.slot_hit_rect(station, slot), cursor))
    }

    fn slot_hit_rect(&self, station: CraftingStation, slot: InventorySlot) -> [f32; 4] {
        let padding = 2.0 * self.scale;
        let [x, y, w, h] = self.slot(station, slot);
        let left = (x - padding).round();
        let top = (y - padding).round();
        [
            left,
            top,
            (x + w + padding).round() - left,
            (y + h + padding).round() - top,
        ]
    }
}

pub(crate) fn kiln_cancel_hit(
    size: (u32, u32),
    station: CraftingStation,
    cursor: PhysicalPosition<f64>,
) -> bool {
    inside(
        PackLayout::new([size.0 as f32, size.1 as f32], station).kiln_cancel_rect(),
        cursor,
    )
}

pub(crate) fn kiln_guide_hit(
    size: (u32, u32),
    station: CraftingStation,
    cursor: PhysicalPosition<f64>,
    help: bool,
) -> bool {
    let layout = PackLayout::new([size.0 as f32, size.1 as f32], station);
    inside(layout.kiln_guide_rect(help), cursor)
}

fn inside([x, y, w, h]: [f32; 4], cursor: PhysicalPosition<f64>) -> bool {
    (x..x + w).contains(&(cursor.x as f32)) && (y..y + h).contains(&(cursor.y as f32))
}

pub fn sort_button_at(
    size: (u32, u32),
    station: CraftingStation,
    cursor: PhysicalPosition<f64>,
) -> Option<engine_core::SlotAction> {
    let layout = PackLayout::new([size.0 as f32, size.1 as f32], station);
    layout
        .sort_buttons(station)
        .find_map(|(rect, _, action)| inside(rect, cursor).then_some(action))
}

pub fn cart_load_hit(
    size: (u32, u32),
    station: CraftingStation,
    cursor: PhysicalPosition<f64>,
) -> bool {
    matches!(station, CraftingStation::WoodenCart(_))
        && inside(
            PackLayout::new([size.0 as f32, size.1 as f32], station).cart_load_rect(),
            cursor,
        )
}

const TIMBER_MODES: [(Item, &str); 3] = [
    (Item::Lumber, "木材"),
    (Item::Stick, "木棍"),
    (Item::WoodenFlume, "木渠"),
];

pub fn timber_mode_at(
    size: (u32, u32),
    station: CraftingStation,
    cursor: PhysicalPosition<f64>,
) -> Option<Item> {
    let layout = PackLayout::new([size.0 as f32, size.1 as f32], station);
    TIMBER_MODES
        .iter()
        .enumerate()
        .find_map(|(i, &(item, _))| inside(layout.timber_mode_rect(i), cursor).then_some(item))
}

pub fn pack_slot_at(
    size: (u32, u32),
    station: CraftingStation,
    cursor: PhysicalPosition<f64>,
) -> Option<InventorySlot> {
    PackLayout::new([size.0 as f32, size.1 as f32], station).slot_at(station, cursor)
}

pub(super) fn pack_slots_crossed(
    size: (u32, u32),
    station: CraftingStation,
    from: PhysicalPosition<f64>,
    to: PhysicalPosition<f64>,
) -> Vec<(InventorySlot, PhysicalPosition<f64>)> {
    let layout = PackLayout::new([size.0 as f32, size.1 as f32], station);
    let delta = [to.x - from.x, to.y - from.y];
    let mut hits = Vec::new();
    for slot in PackLayout::slots(station) {
        let [x, y, w, h] = layout.slot_hit_rect(station, slot).map(f64::from);
        let Some((enter, exit)) = [(from.x, delta[0], x, x + w), (from.y, delta[1], y, y + h)]
            .into_iter()
            .try_fold(
                (0.0_f64, 1.0_f64),
                |(enter, exit), (start, step, min, max)| {
                    if step == 0.0 {
                        return (min..max).contains(&start).then_some((enter, exit));
                    }
                    let a = (min - start) / step;
                    let b = (max - start) / step;
                    let (enter, exit) = (enter.max(a.min(b)), exit.min(a.max(b)));
                    (enter < exit).then_some((enter, exit))
                },
            )
        else {
            continue;
        };
        let middle = (enter + exit) * 0.5;
        hits.push((
            enter,
            slot,
            PhysicalPosition::new(from.x + middle * delta[0], from.y + middle * delta[1]),
        ));
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    hits.into_iter()
        .map(|(_, slot, point)| (slot, point))
        .collect()
}

thread_local! {
    // Rendering and pointer hit-testing share the window event thread.
    static GUI_SCALE: Cell<crate::pause::GuiScale> = const { Cell::new(crate::pause::GuiScale::Normal) };
}

pub(crate) fn set_gui_scale(scale: crate::pause::GuiScale) {
    GUI_SCALE.set(scale);
}

pub(crate) fn gui_scale(base: f32) -> f32 {
    base * GUI_SCALE.get().factor()
}

fn inventory_gui_scale([width, height]: [f32; 2]) -> f32 {
    gui_scale((width.min(height * 16.0 / 9.0) / 480.0).max(1.0))
}

// Both side panels use GUI pixels, including at stations that omit the
// right-hand catalog. PackLayout uses two layout units per GUI pixel.
pub(crate) fn catalog_placement((width, height): (u32, u32)) -> Placement {
    let size = [width as f32, height as f32];
    Placement::new(size, inventory_gui_scale(size))
}

pub(crate) fn has_catalog(station: CraftingStation) -> bool {
    station == CraftingStation::Player || station.bench_position().is_some()
}

fn overlay_scale(width: f32) -> f32 {
    gui_scale((width / 535.0).floor().clamp(1.0, 2.0))
}

#[derive(Clone, Copy)]
pub(crate) struct MapLayout {
    pub field: [f32; 4],
    sidebar: [f32; 4],
    list_top: f32,
    editor: [f32; 4],
    pub scale: f32,
    pub rows: usize,
}

impl MapLayout {
    pub fn new((width, height): (u32, u32)) -> Self {
        let [width, height] = [width as f32, height as f32];
        let s = overlay_scale(width);
        let bar = 27.0 * s;
        let side_width = (205.0 * s).min(width * 0.44);
        let field_width = width - side_width;
        let view_height = (height - 2.0 * bar).max(0.0);
        let editor_width = (272.0 * s).min((width - 12.0).max(0.0));
        let editor_height = 142.0 * s;
        Self {
            field: [0.0, bar, field_width, view_height],
            sidebar: [field_width, bar, side_width, view_height],
            list_top: bar + 39.0 * s,
            editor: [
                (width - editor_width) * 0.5,
                (height - editor_height).max(0.0) * 0.5,
                editor_width,
                editor_height,
            ],
            scale: s,
            rows: ((view_height - 142.0 * s) / (21.0 * s)).max(0.0).floor() as usize,
        }
    }

    fn buttons(
        self,
        editing: bool,
        selected: bool,
    ) -> Vec<(winit::keyboard::KeyCode, &'static str, [f32; 4])> {
        use winit::keyboard::KeyCode;
        let s = self.scale;
        if editing {
            let [x, y, width, _] = self.editor;
            let w = ((width - 32.0 * s) * 0.5).min(70.0 * s);
            let right = x + width - 12.0 * s;
            return vec![
                (
                    KeyCode::Escape,
                    "取消",
                    [right - 2.0 * w - 6.0 * s, y + 111.0 * s, w, 20.0 * s],
                ),
                (
                    KeyCode::Enter,
                    "保存",
                    [right - w, y + 111.0 * s, w, 20.0 * s],
                ),
            ];
        }
        let [x, y, width, height] = self.sidebar;
        let mut buttons = vec![
            (
                KeyCode::Escape,
                "关闭地图",
                [x + width - 77.0 * s, 4.0 * s, 69.0 * s, 19.0 * s],
            ),
            (
                KeyCode::KeyR,
                "回到玩家",
                [8.0 * s, y + height + 4.0 * s, 69.0 * s, 19.0 * s],
            ),
        ];
        if selected && height >= 135.0 * s {
            let w = (width - 27.0 * s) / 3.0;
            for (i, (key, label)) in [
                (KeyCode::Enter, "定位"),
                (KeyCode::KeyE, "编辑"),
                (KeyCode::Delete, "删除"),
            ]
            .into_iter()
            .enumerate()
            {
                buttons.push((
                    key,
                    label,
                    [
                        x + 7.0 * s + i as f32 * (w + 5.0 * s),
                        y + height - 24.0 * s,
                        w,
                        18.0 * s,
                    ],
                ));
            }
        }
        buttons
    }

    pub fn button_at(
        self,
        cursor: PhysicalPosition<f64>,
        editing: bool,
        selected: bool,
    ) -> Option<winit::keyboard::KeyCode> {
        self.buttons(editing, selected)
            .into_iter()
            .find_map(|(key, _, rect)| inside(rect, cursor).then_some(key))
    }

    pub fn projection(self) -> [f32; 2] {
        [self.field[2], self.field[3] + self.field[1] * 2.0]
    }

    pub fn contains_map(self, cursor: PhysicalPosition<f64>) -> bool {
        inside(self.field, cursor)
    }

    pub fn contains_sidebar(self, cursor: PhysicalPosition<f64>) -> bool {
        inside(self.sidebar, cursor)
    }

    fn row(self, index: usize) -> [f32; 4] {
        let [x, _, width, _] = self.sidebar;
        let s = self.scale;
        [
            x + 7.0 * s,
            self.list_top + index as f32 * 21.0 * s,
            width - 14.0 * s,
            19.0 * s,
        ]
    }

    pub fn marker_row(self, cursor: PhysicalPosition<f64>) -> Option<usize> {
        (0..self.rows).find(|&index| inside(self.row(index), cursor))
    }

    pub fn editor_field(self, which: usize) -> [f32; 4] {
        let [x, y, width, _] = self.editor;
        let s = self.scale;
        [
            x + 12.0 * s,
            y + (38.0 + which as f32 * 39.0) * s,
            width - 24.0 * s,
            20.0 * s,
        ]
    }

    pub fn editor_target(self, cursor: PhysicalPosition<f64>) -> Option<usize> {
        (0..2).find(|&which| inside(self.editor_field(which), cursor))
    }
}

const MINIMAP_DOTS: usize = 32;

fn minimap_rect(size: (u32, u32)) -> [f32; 4] {
    let s = overlay_scale(size.0 as f32);
    let side = (112.0 * s).min(size.1 as f32 * 0.24);
    [size.0 as f32 - side - 10.0 * s, 10.0 * s, side, side]
}

fn minimap_footer(size: (u32, u32)) -> [f32; 4] {
    let [x, y, side, _] = minimap_rect(size);
    let scale = overlay_scale(size.0 as f32);
    [x, y + side + 4.0 * scale, side, 15.0 * scale]
}

fn world_clock(tick: u64) -> (u64, String) {
    let within_day = tick % WORLD_DAY_TICKS;
    let day = 1 + tick / WORLD_DAY_TICKS + u64::from(within_day >= WORLD_DAY_TICKS / 2);
    let minute = (720 + within_day * 1_440 / WORLD_DAY_TICKS) % 1_440;
    (day, format!("{:02}:{:02}", minute / 60, minute % 60))
}

fn season_name(season: Season) -> &'static str {
    match season {
        Season::Spring => "春季",
        Season::Summer => "夏季",
        Season::Autumn => "秋季",
        Season::Winter => "冬季",
    }
}

const MINIMAP_RIM_SEGMENTS: usize = 64;

fn minimap_circle([x, y]: [f32; 2], radius: f32) -> [[f32; 2]; MINIMAP_RIM_SEGMENTS] {
    std::array::from_fn(|index| {
        let angle = std::f32::consts::TAU * index as f32 / MINIMAP_RIM_SEGMENTS as f32;
        let (sin, cos) = angle.sin_cos();
        [x + cos * radius, y + sin * radius]
    })
}

fn minimap_clip(circle: &[[f32; 2]], [x, y, w, h]: [f32; 4]) -> Vec<[f32; 2]> {
    let mut points = circle.to_vec();
    let mut clipped = Vec::with_capacity(circle.len() + 4);
    for (axis, line, sign) in [(0, x, 1.0), (0, x + w, -1.0), (1, y, 1.0), (1, y + h, -1.0)] {
        clipped.clear();
        let Some(&last) = points.last() else {
            break;
        };
        let mut previous = last;
        let mut before = (previous[axis] - line) * sign;
        for &point in &points {
            let after = (point[axis] - line) * sign;
            if (before >= 0.0) != (after >= 0.0) {
                let fraction = before / (before - after);
                clipped.push(std::array::from_fn(|i| {
                    previous[i] + (point[i] - previous[i]) * fraction
                }));
            }
            if after >= 0.0 {
                clipped.push(point);
            }
            previous = point;
            before = after;
        }
        std::mem::swap(&mut points, &mut clipped);
    }
    points
}

fn minimap_inside([x, y]: [f32; 2], [cx, cy]: [f32; 2], radius: f32) -> bool {
    (x - cx).powi(2) + (y - cy).powi(2) <= radius.powi(2)
}

pub fn minimap_terrain(size: (u32, u32), map: &Cartography, center: [i32; 2]) -> Vec<HudVertex> {
    let mut canvas = Canvas {
        size: [size.0 as f32, size.1 as f32],
        vertices: Vec::new(),
        scale: overlay_scale(size.0 as f32),
    };
    let [x, y, w, h] = minimap_rect(size);
    let s = canvas.scale;
    let step = w / MINIMAP_DOTS as f32;
    let origin = [x + w * 0.5, y + h * 0.5];
    let radius = w * 0.5 - 1.5 * s;
    let disk = minimap_circle(origin, radius);
    let inside_radius = radius * (std::f32::consts::PI / MINIMAP_RIM_SEGMENTS as f32).cos();
    canvas.polygon(
        &minimap_circle(origin, w * 0.5 + s),
        [0.013, 0.020, 0.028, 0.95],
    );
    canvas.polygon(&minimap_circle(origin, w * 0.5), [0.26, 0.33, 0.39, 1.0]);
    canvas.polygon(&disk, [0.015, 0.028, 0.036, 0.94]);
    for row in 0..MINIMAP_DOTS {
        let sample = |column| {
            let [wx, wz] = [column, row].map(|index| (index as i32 - 16) * 3);
            map.pixel([center[0] + wx, center[1] + wz])
        };
        let mut start = 0;
        while start < MINIMAP_DOTS {
            let pixel = sample(start);
            let mut end = start + 1;
            while end < MINIMAP_DOTS && sample(end) == pixel {
                end += 1;
            }
            if pixel[3] != 0 {
                let [r, g, b] =
                    [pixel[0], pixel[1], pixel[2]].map(|value| (f32::from(value) / 255.0).powi(2));
                let [left, top, width, height] = [
                    x + start as f32 * step,
                    y + row as f32 * step,
                    (end - start) as f32 * step,
                    step,
                ];
                let right = left + width;
                let bottom = top + height;
                let far_x = if (left - origin[0]).abs() > (right - origin[0]).abs() {
                    left
                } else {
                    right
                };
                let far_y = if (top - origin[1]).abs() > (bottom - origin[1]).abs() {
                    top
                } else {
                    bottom
                };
                let tint = [r, g, b, 1.0];
                if minimap_inside([far_x, far_y], origin, inside_radius) {
                    canvas.rect(left, top, width, height, tint);
                } else if minimap_inside(
                    [origin[0].clamp(left, right), origin[1].clamp(top, bottom)],
                    origin,
                    radius,
                ) {
                    let points = minimap_clip(&disk, [left, top, width, height]);
                    if points.len() >= 3 {
                        canvas.polygon(&points, tint);
                    }
                }
            }
            start = end;
        }
    }
    for &position in map.markers.keys() {
        let [mx, mz] = std::array::from_fn(|axis| {
            ((position[axis] - center[axis]) as f32 / 3.0 + 16.5) * step
        });
        if minimap_inside([x + mx, y + mz], origin, radius - 3.0 * s) {
            canvas.rect(
                x + mx - 1.5 * s,
                y + mz - 1.5 * s,
                3.0 * s,
                3.0 * s,
                if map.pin == Some(position) {
                    [0.98, 0.65, 0.23, 1.0]
                } else {
                    TEXT
                },
            );
        }
    }
    canvas.vertices
}

pub fn minimap_overlay(
    size: (u32, u32),
    player: engine_core::Player,
    center: [i32; 2],
    map: &Cartography,
    game: &Game,
    blend: f32,
    overlay: &mut Vec<HudVertex>,
) {
    let mut canvas = Canvas {
        size: [size.0 as f32, size.1 as f32],
        vertices: std::mem::take(overlay),
        scale: overlay_scale(size.0 as f32),
    };
    let s = canvas.scale;
    let [left, top, w, h] = minimap_rect(size);
    let step = w / MINIMAP_DOTS as f32;
    let origin = [left + w * 0.5, top + h * 0.5];
    draw_map_animals(&mut canvas, map, game, blend, |[wx, wz]| {
        let dx = (wx - center[0] as f32) * step / 3.0;
        let dz = (wz - center[1] as f32) * step / 3.0;
        let at = [origin[0] + dx, origin[1] + dz];
        minimap_inside(at, origin, w * 0.5 - 8.0 * s).then_some(at)
    });
    let [x, z] = player_xz(player);
    let x = left + w * 0.5 + (x - center[0] as f32) / 3.0 * step;
    let z = top + h * 0.5 + (z - center[1] as f32) / 3.0 * step;
    let (sin, cos) = player.yaw.sin_cos();
    let arrow = |scale: f32| {
        [[0.0, -5.0], [3.5, 4.0], [0.0, 2.0], [-3.5, 4.0]].map(|[dx, dz]| {
            [
                x + (dx * cos - dz * sin) * scale,
                z + (dx * sin + dz * cos) * scale,
            ]
        })
    };
    canvas.polygon(&arrow(s * 1.25), [0.015, 0.028, 0.036, 1.0]);
    canvas.polygon(&arrow(s), [0.75, 0.95, 1.0, 1.0]);
    for (letter, at) in [
        ("N", [origin[0], top + 8.0 * s]),
        ("E", [left + w - 8.0 * s, origin[1]]),
        ("S", [origin[0], top + h - 8.0 * s]),
        ("W", [left + 8.0 * s, origin[1]]),
    ] {
        let left = at[0] - canvas.text_width(letter) * 0.5;
        let y = at[1] - 5.0 * s;
        canvas.text(left + s, y + s, letter, [0.024, 0.033, 0.041, 0.9]);
        canvas.text(left, y, letter, TEXT);
    }

    let [left, y, width, height] = minimap_footer(size);
    let (_, clock) = world_clock(game.tick());
    let season = season_name(Season::at(game.tick()));
    let label = format!("{clock}  {season}");
    canvas.rect(left, y, width, height, PANEL);
    let margin = ((width - canvas.text_width(&label)) * 0.5).max(4.0 * s);
    canvas.catalog_text(
        [left + margin, y + 2.0 * s, width - 2.0 * margin, height],
        &label,
        TEXT,
    );
    *overlay = canvas.vertices;
}

fn draw_map_animals(
    canvas: &mut Canvas,
    map: &Cartography,
    game: &Game,
    blend: f32,
    project: impl Fn([f32; 2]) -> Option<[f32; 2]>,
) {
    let Some(mode) = game.survival() else { return };
    for animal in mode.animals() {
        let [x, _, z] = animal.pose(game.tick(), blend).feet;
        if let Some(at) = project([x, z])
            && map.explored([x.floor() as i32, z.floor() as i32])
            && game.world().block(animal.position).is_some()
        {
            draw_map_portrait(canvas, at, animal.kind, animal.domesticated);
        }
    }
}

fn draw_map_portrait(
    canvas: &mut Canvas,
    [x, y]: [f32; 2],
    kind: engine_core::AnimalKind,
    tame: bool,
) {
    const WILD_OUTLINE: [f32; 4] = [0.026, 0.021, 0.015, 1.0];
    const TAME_OUTLINE: [f32; 4] = [0.487, 0.179, 0.045, 1.0];
    if kind == engine_core::AnimalKind::Fish {
        draw_minimap_fish(canvas, [x, y], WILD_OUTLINE);
        return;
    }
    let s = canvas.scale;
    let portrait = crate::animal_art::minimap_portrait(kind);
    let outline = if tame { TAME_OUTLINE } else { WILD_OUTLINE };
    for &(_, [ox, oy, w, h]) in portrait {
        canvas.rect(
            x + (ox - 1.0) * s,
            y + (oy - 1.0) * s,
            (w + 2.0) * s,
            (h + 2.0) * s,
            outline,
        );
    }
    for &(part, [ox, oy, w, h]) in portrait {
        let forward_face = crate::materials::animal_tile(part) + 3;
        canvas.quad(
            [x + ox * s, y + oy * s, w * s, h * s],
            [1.0; 4],
            forward_face,
        );
    }
}

fn draw_minimap_fish(canvas: &mut Canvas, [x, y]: [f32; 2], outline: [f32; 4]) {
    use crate::animal_art::AnimalPart::{FishBody, FishHead};

    // The studio's side-view mask samples its colors from the active salmon texture.
    let rows: [(usize, &[u8]); 4] = [(4, b"b"), (2, b"gbrbb.y"), (1, b"gobrrby"), (2, b"psppp.y")];
    let pixels = rows
        .into_iter()
        .enumerate()
        .flat_map(|(row, (left, values))| {
            values
                .iter()
                .copied()
                .enumerate()
                .filter_map(move |(column, value)| {
                    (value != b'.')
                        .then_some(([(left + column) as f32 - 5.0, row as f32 - 2.0], value))
                })
        });
    let s = canvas.scale;
    for ([dx, dy], _) in pixels.clone() {
        canvas.rect(
            x + (dx - 1.0) * s,
            y + (dy - 1.0) * s,
            3.0 * s,
            3.0 * s,
            outline,
        );
    }
    for ([dx, dy], sample) in pixels {
        let (part, side, pixel, extent) = match sample {
            b'r' => (FishBody, 2, [3, 1], [8, 5]),
            b'b' => (FishBody, 2, [1, 0], [8, 5]),
            b's' => (FishBody, 2, [3, 3], [8, 5]),
            b'p' => (FishBody, 1, [1, 4], [3, 8]),
            b'g' => (FishHead, 2, [0, 0], [3, 4]),
            b'o' => (FishHead, 2, [1, 1], [3, 4]),
            _ => (FishHead, 2, [1, 0], [3, 4]),
        };
        let uv = std::array::from_fn(|axis| (pixel[axis] as f32 + 0.5) / extent[axis] as f32);
        canvas.quad_uv(
            [x + dx * s, y + dy * s, s, s],
            [1.0; 4],
            crate::materials::animal_tile(part) + side,
            uv,
            [0.0; 2],
        );
    }
}

fn draw_map_buttons(canvas: &mut Canvas, layout: MapLayout, editing: bool, selected: bool) {
    let s = canvas.scale;
    for (key, label, [x, y, w, h]) in layout.buttons(editing, selected) {
        let primary = editing && key == winit::keyboard::KeyCode::Enter;
        canvas.rect(
            x,
            y,
            w,
            h,
            if primary {
                [0.15, 0.28, 0.26, 1.0]
            } else {
                [0.07, 0.12, 0.15, 1.0]
            },
        );
        canvas.rect(
            x,
            y,
            w,
            s,
            if primary {
                ACTIVE
            } else {
                [0.23, 0.34, 0.36, 1.0]
            },
        );
        let text = canvas.text_width(label);
        canvas.catalog_text(
            [
                x + ((w - text) * 0.5).max(2.0 * s),
                y + (h - 11.0 * s) * 0.5,
                (w - 4.0 * s).max(0.0),
                h,
            ],
            label,
            TEXT,
        );
    }
}

pub(crate) fn map_frame(
    size: (u32, u32),
    view: &MapView,
    map: &Cartography,
    game: &Game,
) -> (Vec<HudVertex>, usize) {
    let viewport = [size.0 as f32, size.1 as f32];
    let [width, height] = viewport;
    let player = game.player();
    let layout = MapLayout::new(size);
    let [_, top, field_width, field_height] = layout.field;
    let bottom = top + field_height;
    let s = layout.scale;
    let projection = layout.projection();
    let mut canvas = Canvas {
        size: viewport,
        vertices: Vec::new(),
        scale: s,
    };
    canvas.rect(0.0, 0.0, width, height, [0.013, 0.024, 0.033, 1.0]);

    let min = view.unproject([0.0, top], projection);
    let max = view.unproject([field_width, bottom], projection);
    let step = if view.scale >= 2.0 { 32 } else { 128 };
    let grid = [0.026, 0.045, 0.055, 1.0];
    for axis in 0..2 {
        let first = (min[axis].ceil() as i32).div_euclid(step) * step;
        for coordinate in (first..=max[axis] as i32).step_by(step as usize) {
            let mut point = [0.0; 2];
            point[axis] = coordinate as f32;
            let projected = view.project(point, projection)[axis];
            if axis == 0 {
                canvas.rect(projected, top, 1.0, field_height, grid);
            } else if projected >= top {
                canvas.rect(0.0, projected, field_width, 1.0, grid);
            }
        }
    }

    let [min_x, min_z] = min.map(|coordinate| (coordinate.floor() as i32).div_euclid(TILE_EDGE));
    let [max_x, max_z] = max.map(|coordinate| (coordinate.floor() as i32).div_euclid(TILE_EDGE));
    for (&[tile_x, tile_z], tile) in map.tiles.range([min_x, i32::MIN]..=[max_x, i32::MAX]) {
        if !(min_z..=max_z).contains(&tile_z) {
            continue;
        }
        let [x, y] = view.project(
            [(tile_x * TILE_EDGE) as f32, (tile_z * TILE_EDGE) as f32],
            projection,
        );
        for (row, pixels) in tile.chunks_exact(TILE_EDGE as usize * 4).enumerate() {
            let y1 = (y + row as f32 * view.scale).round().max(top);
            let y2 = (y + (row + 1) as f32 * view.scale).round().min(bottom);
            if y1 >= y2 {
                continue;
            }
            let mut column = 0;
            while column < TILE_EDGE as usize {
                let start = column;
                let pixel = &pixels[start * 4..start * 4 + 4];
                column += 1;
                while column < TILE_EDGE as usize && &pixels[column * 4..column * 4 + 4] == pixel {
                    column += 1;
                }
                if pixel[3] == 0 {
                    continue;
                }
                let x1 = (x + start as f32 * view.scale).round().max(0.0);
                let x2 = (x + column as f32 * view.scale).round().min(field_width);
                if x1 < x2 {
                    let [r, g, b] = [pixel[0], pixel[1], pixel[2]]
                        .map(|value| (f32::from(value) / 255.0).powi(2));
                    canvas.rect(x1, y1, x2 - x1, y2 - y1, [r, g, b, 1.0]);
                }
            }
        }
    }

    let animal_layer = canvas.vertices.len();
    for (&position, marker) in &map.markers {
        let [x, y] = view.project(position.map(|value| value as f32 + 0.5), projection);
        if !layout.contains_map(PhysicalPosition::new(f64::from(x), f64::from(y))) {
            continue;
        }
        let selected = map.pin == Some(position);
        let span = if selected { 7.0 * s } else { 4.0 * s };
        let tint = if selected {
            [0.94, 0.62, 0.23, 1.0]
        } else {
            [0.73, 0.80, 0.72, 1.0]
        };
        canvas.polygon(
            &[[x, y - span], [x + span, y], [x, y + span], [x - span, y]],
            tint,
        );
        if selected {
            canvas.rect(x - s, y - s, 2.0 * s, 2.0 * s, [0.23, 0.11, 0.03, 1.0]);
            let label_width = (canvas.text_width(&marker.name) + 12.0 * s).min(field_width * 0.45);
            let left = (x + 10.0 * s).min(field_width - label_width);
            let label_y = (y + 9.0 * s).min(bottom - 18.0 * s);
            canvas.rect(left, label_y, label_width, 17.0 * s, PANEL);
            canvas.catalog_text(
                [
                    left + 5.0 * s,
                    label_y + 3.0 * s,
                    label_width - 10.0 * s,
                    17.0 * s,
                ],
                &marker.name,
                TEXT,
            );
        }
    }
    let [x, y] = view.project(player_xz(player), projection);
    if layout.contains_map(PhysicalPosition::new(f64::from(x), f64::from(y))) {
        let (sin, cos) = player.yaw.sin_cos();
        let arrow = |scale: f32| {
            [[0.0, -7.0], [5.0, 5.0], [0.0, 3.0], [-5.0, 5.0]].map(|[dx, dy]| {
                [
                    x + (dx * cos - dy * sin) * scale,
                    y + (dx * sin + dy * cos) * scale,
                ]
            })
        };
        canvas.polygon(&arrow(s * 1.26), [0.028, 0.045, 0.061, 1.0]);
        canvas.polygon(&arrow(s), [0.75, 0.95, 1.0, 1.0]);
    }

    let chrome = [0.019, 0.033, 0.045, 1.0];
    canvas.rect(0.0, 0.0, width, top, chrome);
    canvas.rect(0.0, bottom, width, height - bottom, chrome);
    canvas.rect(0.0, top - 1.0, width, 1.0, grid);
    canvas.rect(0.0, bottom, width, 1.0, grid);
    canvas.text(11.0 * s, 9.0 * s, "World map", TEXT);
    let [x, z] = player_xz(player).map(|value| value.floor() as i32);
    if width >= 325.0 * s {
        let position = format!("X {x}   Z {z}");
        canvas.text(
            (width - canvas.text_width(&position)) * 0.5,
            9.0 * s,
            &position,
            MUTED,
        );
    }
    canvas.text(field_width - 19.0 * s, top + 10.0 * s, "N", ACTIVE);
    let help = "拖动平移   滚轮缩放";
    canvas.catalog_text(
        [
            86.0 * s,
            bottom + 9.0 * s,
            (field_width - 92.0 * s).max(0.0),
            18.0 * s,
        ],
        help,
        TEXT,
    );
    if width >= 620.0 * s {
        let blocks = if view.scale >= 5.0 { 16.0 } else { 32.0 };
        let span = blocks * view.scale;
        let end = width - 11.0 * s;
        canvas.rect(end - span, bottom + 21.0 * s, span, s, ACTIVE);
        let label = format!("{blocks:.0} blocks");
        canvas.text(
            end - canvas.text_width(&label),
            bottom + 5.0 * s,
            &label,
            MUTED,
        );
    }
    draw_markers(&mut canvas, layout, view, map, game);
    draw_map_buttons(
        &mut canvas,
        layout,
        view.editor.is_some(),
        map.pin.is_some(),
    );
    (canvas.vertices, animal_layer)
}

pub(crate) fn world_map_animals(
    size: (u32, u32),
    view: &MapView,
    map: &Cartography,
    game: &Game,
) -> Vec<HudVertex> {
    let layout = MapLayout::new(size);
    let projection = layout.projection();
    let [left, top, width, height] = layout.field;
    let margin = 6.0 * layout.scale;
    let mut canvas = Canvas {
        size: [size.0 as f32, size.1 as f32],
        vertices: Vec::new(),
        scale: layout.scale,
    };
    draw_map_animals(&mut canvas, map, game, 1.0, |world_position| {
        let [x, y] = view.project(world_position, projection);
        (x >= left + margin
            && x <= left + width - margin
            && y >= top + margin
            && y <= top + height - margin)
            .then_some([x, y])
    });
    canvas.vertices
}

fn draw_markers(
    canvas: &mut Canvas,
    layout: MapLayout,
    view: &MapView,
    map: &Cartography,
    game: &Game,
) {
    let [x, y, width, height] = layout.sidebar;
    let s = layout.scale;
    let left = x + 11.0 * s;
    let text_width = (width - 22.0 * s).max(0.0);
    canvas.rect(x, y, width, height, [0.036, 0.055, 0.062, 1.0]);
    canvas.rect(x, y, 1.0, height, [0.16, 0.23, 0.24, 1.0]);
    canvas.text(left, y + 8.0 * s, "Waypoints", TEXT);
    canvas.catalog_text(
        [left, y + 22.0 * s, text_width, 14.0 * s],
        "Right-click to add or edit",
        MUTED,
    );
    for (i, (&position, marker)) in map
        .markers
        .iter()
        .skip(view.first_row)
        .take(layout.rows)
        .enumerate()
    {
        let selected = map.pin == Some(position);
        let rect = layout.row(i);
        if selected {
            canvas.rect(rect[0], rect[1], rect[2], rect[3], [0.20, 0.29, 0.26, 1.0]);
            canvas.rect(rect[0], rect[1], 2.0 * s, rect[3], ACTIVE);
        }
        canvas.catalog_text(
            [
                left + 3.0 * s,
                rect[1] + 4.0 * s,
                text_width - 3.0 * s,
                rect[3],
            ],
            &marker.name,
            if selected { TEXT } else { MUTED },
        );
    }

    if height >= 135.0 * s {
        let detail = y + height - 111.0 * s;
        if let Some(key @ [wx, wz]) = map.pin
            && let Some(marker) = map.markers.get(&key)
        {
            let [px, pz] = player_xz(game.player());
            let distance = (wx as f32 + 0.5 - px).hypot(wz as f32 + 0.5 - pz);
            let line = |row| [left, detail + row * s, text_width, 14.0 * s];
            canvas.catalog_text(line(0.0), &marker.name, ACTIVE);
            canvas.catalog_text(
                line(15.0),
                &format!("X {wx}   Z {wz}   {distance:.0} blocks"),
                TEXT,
            );
            let biome = if map.explored(key) {
                game.terrain_preview()
                    .and_then(|terrain| terrain.geology_surface(wx, wz))
                    .map(|surface| match surface.biome {
                        engine_core::SurfaceBiome::Meadow => "Meadow",
                        engine_core::SurfaceBiome::Woodland => "Woodland",
                        engine_core::SurfaceBiome::Scrub => "Scrub",
                        engine_core::SurfaceBiome::Snowfield => "Snowfield",
                        engine_core::SurfaceBiome::Riverside => "Riverside",
                        engine_core::SurfaceBiome::Desert => "Desert",
                        engine_core::SurfaceBiome::ColdForest => "Cold forest",
                        engine_core::SurfaceBiome::AlpineMeadow => "Alpine meadow",
                        engine_core::SurfaceBiome::RockPeak => "Rock peak",
                    })
                    .unwrap_or("Explored")
            } else {
                "Unexplored"
            };
            canvas.catalog_text(line(29.0), biome, MUTED);
            for (row, line_text) in marker_note_lines(canvas, &marker.note, text_width)
                .into_iter()
                .enumerate()
            {
                canvas.catalog_text(line(43.0 + row as f32 * 13.0), line_text, TEXT);
            }
        } else if map.markers.is_empty() {
            canvas.catalog_text(
                [left, detail, text_width, 14.0 * s],
                "Mark a place you've explored.",
                MUTED,
            );
        }
        if let Some(message) = view.message {
            canvas.catalog_text(
                [left, y + height - 38.0 * s, text_width, 14.0 * s],
                message,
                MUTED,
            );
        }
    }

    if let Some(edit) = &view.editor {
        canvas.rect(
            0.0,
            0.0,
            canvas.size[0],
            canvas.size[1],
            [0.004, 0.009, 0.012, 0.48],
        );
        let [x, y, width, height] = layout.editor;
        let left = x + 12.0 * s;
        canvas.rect(x, y, width, height, PANEL);
        canvas.text(left, y + 9.0 * s, "编辑标记", ACTIVE);
        for (i, label) in ["名称", "备注"].into_iter().enumerate() {
            let field = layout.editor_field(i);
            canvas.text(left, field[1] - 13.0 * s, label, TEXT);
            let entry = &edit.fields[i];
            let mut display = entry.text.clone();
            let focused = i == edit.focus;
            if focused {
                display.insert_str(entry.caret, &edit.composition);
            }
            canvas.catalog_field(
                field,
                &display,
                focused.then_some(entry.caret + if focused { edit.composition.len() } else { 0 }),
                focused && edit.composition.is_empty() && entry.all_selected,
                s,
            );
        }
        if edit.name_required {
            canvas.text(left, y + 116.0 * s, "请输入名称", MUTED);
        }
    }
}

fn marker_note_lines<'a>(canvas: &Canvas, note: &'a str, width: f32) -> Vec<&'a str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut used = 0.0;
    for (index, ch) in note.char_indices() {
        let glyph = font::interface(canvas.scale, ch);
        if used + glyph.advance > width && index != start {
            lines.push(&note[start..index]);
            if lines.len() == 2 {
                lines.push(&note[index..]);
                return lines;
            }
            start = index;
            used = 0.0;
        }
        used += glyph.advance;
    }
    if start < note.len() {
        lines.push(&note[start..]);
    }
    lines
}

fn respawn_panel([width, height]: [f32; 2], scale: f32) -> [f32; 2] {
    [width / 2.0 - 92.0 * scale, height / 2.0 - 27.0 * scale]
}

pub fn respawn_at(size: (u32, u32), cursor: PhysicalPosition<f64>) -> bool {
    let scale = overlay_scale(size.0 as f32);
    let [left, top] = respawn_panel([size.0 as f32, size.1 as f32], scale);
    (left + 14.0 * scale..left + 170.0 * scale).contains(&(cursor.x as f32))
        && (top + 27.0 * scale..top + 46.0 * scale).contains(&(cursor.y as f32))
}

pub fn control_at(
    size: (u32, u32),
    cursor: PhysicalPosition<f64>,
    worlds: bool,
    debug: bool,
    survival: bool,
    status_visible: bool,
) -> Option<KeyCode> {
    let scale = overlay_scale(size.0 as f32);
    let x = cursor.x as f32;
    let y = cursor.y as f32;
    if worlds
        && (12.0 + 140.0 * scale..12.0 + 211.0 * scale).contains(&x)
        && (15.0..15.0 + 17.0 * scale).contains(&y)
    {
        return Some(KeyCode::F1);
    }
    if debug && (size.0 as f32 - 222.0 * scale - 12.0..size.0 as f32 - 12.0).contains(&x) {
        let line = 11.0 * scale;
        let offset = y - (20.0 + line);
        if offset >= 0.0
            && let Some(&(key, _)) = DEBUG_ACTIONS.get((offset / line) as usize)
        {
            return Some(key);
        }
    }
    if survival && debug {
        let [left, top] =
            world_actions_origin([size.0 as f32, size.1 as f32], scale, status_visible);
        if (top..top + 14.0 * scale).contains(&y) && x >= left {
            let row = (x - left) / (79.0 * scale);
            return WORLD_ACTIONS.get(row as usize).map(|&(key, _)| key);
        }
    }
    None
}

fn world_actions_origin([width, height]: [f32; 2], scale: f32, status_visible: bool) -> [f32; 2] {
    [
        (width - WORLD_ACTIONS.len() as f32 * 79.0 * scale) / 2.0,
        vitals_anchor(height, inventory_gui_scale([width, height]))
            - (NOTICE_TOP + 19.0 + STATUS_LIFT * f32::from(status_visible)) * scale,
    ]
}

fn vitals_anchor(height: f32, hotbar_scale: f32) -> f32 {
    // The selected-slot border rises one GUI unit above the hotbar.
    height - (HOTBAR_HEIGHT + 1.0) * hotbar_scale
}

fn hotbar_frame([width, height]: [f32; 2], scale: f32) -> [f32; 4] {
    let w = 182.0 * scale;
    let h = HOTBAR_HEIGHT * scale;
    [((width - w) * 0.5).floor(), height - h, w, h]
}

fn vital_columns(size: [f32; 2], hotbar_scale: f32) -> [f32; 3] {
    let [x, _, w, _] = hotbar_frame(size, hotbar_scale);
    let inset = 2.0 * hotbar_scale;
    let gap = 6.0 * hotbar_scale;
    let column = (w - 2.0 * inset - gap) * 0.5;
    let left = x + inset;
    [left, left + column + gap, column]
}

fn world_status_band([width, height]: [f32; 2], scale: f32) -> [f32; 4] {
    let top = vitals_anchor(height, inventory_gui_scale([width, height]))
        - (AUX_METER_TOP + STATUS_ICON_SIZE + 5.0) * scale;
    [8.0, top, (width - 16.0).max(0.0), STATUS_ICON_SIZE * scale]
}

pub(crate) fn backpack_status_at(
    size: (u32, u32),
    game: &Game,
    point: PhysicalPosition<f64>,
) -> Option<StatusKind> {
    let size = [size.0 as f32, size.1 as f32];
    let statuses: Vec<_> = game.survival()?.active_statuses(game.tick()).collect();
    let band = pack_status_band(size)?;
    status_slots(band, inventory_gui_scale(size), statuses.len())
        .zip(statuses)
        .find_map(|(rect, status)| inside(rect, point).then_some(status.kind))
}

fn pack_status_band(size: [f32; 2]) -> Option<[f32; 4]> {
    let pack = PackLayout::new(size, CraftingStation::Player);
    let scale = pack.scale * 2.0;
    let top = pack.top + pack.height * pack.scale + 4.0 * scale;
    let height = (STATUS_ICON_SIZE * scale).min(size[1] - top - 2.0);
    (height > 0.0).then_some([pack.left, top, pack.width * pack.scale, height])
}

fn status_slots(
    [left, top, width, height]: [f32; 4],
    scale: f32,
    count: usize,
) -> impl Iterator<Item = [f32; 4]> {
    let units = count as f32 * STATUS_ICON_SIZE + count.saturating_sub(1) as f32 * 4.0;
    let scale = scale.min(height / STATUS_ICON_SIZE).min(width / units);
    let chip = STATUS_ICON_SIZE * scale;
    let x = left + (width - units * scale) * 0.5;
    let y = top + (height - chip) * 0.5;
    (0..count).map(move |index| [x + index as f32 * (chip + 4.0 * scale), y, chip, chip])
}

fn launcher_panel((width, height): (u32, u32), rows: usize) -> [f32; 4] {
    let width = width as f32;
    let height = height as f32;
    let panel_height = 94.0 + 29.0 * rows as f32;
    let normal = (width / 480.0)
        .min(height / (panel_height + 12.0))
        .clamp(0.7, 2.5);
    let scale = gui_scale(normal)
        .min((width - 24.0) / 432.0)
        .min((height - 8.0) / panel_height);
    let x = ((width - 432.0 * scale) / 2.0).max(12.0);
    let y = ((height - panel_height * scale) / 2.0).max(4.0);
    [x, y, 432.0 * scale, scale]
}

pub fn launcher(
    size: (u32, u32),
    world: &str,
    rows: &[(usize, &str)],
    selected: usize,
    notice: &str,
    skin: crate::materials::PlayerSkin,
) -> Vec<HudVertex> {
    let [x, y, panel_width, scale] = launcher_panel(size, rows.len());
    let row_top = 53.0;
    let after_rows = row_top + 29.0 * rows.len() as f32;
    let mut canvas = Canvas {
        size: [size.0 as f32, size.1 as f32],
        vertices: Vec::new(),
        scale,
    };
    canvas.rect(
        x,
        y,
        panel_width,
        (after_rows + 41.0) * scale,
        [0.029, 0.042, 0.053, 1.0],
    );
    canvas.text(x + 16.0 * scale, y + 13.0 * scale, "NATIVE SANDBOX", ACTIVE);
    let left = x + 16.0 * scale;
    if !world.is_empty() {
        let world: String = world.chars().take(41).collect();
        canvas.text(left, y + 33.0 * scale, &world, TEXT);
    }
    for (index, &(id, label)) in rows.iter().enumerate() {
        let row = y + (row_top + index as f32 * 29.0) * scale;
        let fill = if id == selected {
            [0.16, 0.21, 0.23, 1.0]
        } else {
            [0.076, 0.11, 0.13, 1.0]
        };
        canvas.rect(
            x + 12.0 * scale,
            row,
            panel_width - 24.0 * scale,
            25.0 * scale,
            fill,
        );
        let label = if id == crate::launcher::SKIN_OPTION {
            format!("{label}  {}", skin.label())
        } else {
            label.to_owned()
        };
        canvas.text(x + 21.0 * scale, row + 9.0 * scale, &label, TEXT);
    }
    canvas.text(
        left,
        y + (after_rows + 9.0) * scale,
        "Enter Select   ← / → Change world",
        MUTED,
    );
    if !notice.is_empty() {
        canvas.text(left, y + (after_rows + 25.0) * scale, notice, ACTIVE);
    }
    canvas.vertices
}

pub fn launcher_hit(
    size: (u32, u32),
    rows: &[(usize, &str)],
    cursor_x: f64,
    cursor_y: f64,
) -> Option<usize> {
    let [x, y, panel_width, scale] = launcher_panel(size, rows.len());
    let x = (cursor_x as f32 - x) / scale;
    let y = (cursor_y as f32 - y) / scale - 53.0;
    if !(12.0..panel_width / scale - 12.0).contains(&x) || y < 0.0 || y % 29.0 >= 25.0 {
        return None;
    }
    rows.get((y / 29.0).floor() as usize).map(|row| row.0)
}

fn pause_layout((width, height): (u32, u32), rows: usize) -> [f32; 4] {
    let size = [width as f32, height as f32];
    let normal = (size[0] / 490.0).min(size[1] / 310.0).clamp(0.75, 2.5);
    let panel_height = 94.0 + 32.0 * rows as f32;
    let scale = gui_scale(normal)
        .min((size[0] - 16.0) / 322.0)
        .min((size[1] - 12.0) / panel_height);
    let w = 322.0 * scale;
    let h = panel_height * scale;
    [(size[0] - w) * 0.5, (size[1] - h) * 0.5, w, scale]
}

fn pause_row([x, y, w, s]: [f32; 4], index: usize) -> [f32; 4] {
    [
        x + 16.0 * s,
        y + (43.0 + index as f32 * 32.0) * s,
        w - 32.0 * s,
        27.0 * s,
    ]
}

pub(crate) fn pause_hit(
    size: (u32, u32),
    menu: crate::pause::Menu,
    world: crate::pause::WorldActions,
    cursor: PhysicalPosition<f64>,
) -> Option<usize> {
    if let crate::pause::Page::Bindings(keys) = menu.page {
        return key_bindings::hit(size, keys, cursor);
    }
    let rows = menu.len(world);
    let layout = pause_layout(size, rows);
    (0..rows).find(|&index| inside(pause_row(layout, index), cursor))
}

fn pause_slider_track(layout: [f32; 4], slider: crate::pause::Slider) -> catalog::Rect {
    let [x, y, width, height] = pause_row(layout, slider.row());
    let scale = layout[3];
    let (left, right) = if matches!(slider, crate::pause::Slider::Volume(_)) {
        (116.0, 55.0)
    } else {
        (102.0, 96.0)
    };
    [x + left * scale, y, width - (left + right) * scale, height]
}

pub(crate) fn pause_slider_at(
    size: (u32, u32),
    slider: crate::pause::Slider,
    cursor: PhysicalPosition<f64>,
    allow_outside: bool,
) -> Option<u8> {
    let rows = if matches!(slider, crate::pause::Slider::Volume(_)) {
        crate::audio::VolumeChannel::ALL.len() + 1
    } else {
        crate::pause::SETTINGS_BACK + 1
    };
    let track @ [x, _, width, _] = pause_slider_track(pause_layout(size, rows), slider);
    (allow_outside || inside(track, cursor)).then(|| slider.step_at((cursor.x as f32 - x) / width))
}

pub(crate) fn pause_screen(
    size: (u32, u32),
    menu: crate::pause::Menu,
    video: crate::pause::Video,
    world: crate::pause::WorldActions,
    notice: &str,
    cursor: Option<PhysicalPosition<f64>>,
) -> Vec<HudVertex> {
    if let crate::pause::Page::Bindings(keys) = menu.page {
        return key_bindings::screen(size, menu.selected, keys, video.controls, notice, cursor);
    }
    let rows = menu.rows(video, world);
    let layout @ [x, y, w, s] = pause_layout(size, rows.len());
    let size = [size.0 as f32, size.1 as f32];
    let mut canvas = Canvas {
        size,
        vertices: Vec::new(),
        scale: s,
    };
    canvas.rect(0.0, 0.0, size[0], size[1], [0.016, 0.021, 0.027, 0.62]);
    canvas.guide_panel(
        [x, y, w, (94.0 + rows.len() as f32 * 32.0) * s],
        guide_theme::PANEL,
        chrome::PANEL_GRAIN,
    );
    canvas.rect(
        x + 16.0 * s,
        y + 39.0 * s,
        w - 32.0 * s,
        s,
        guide_theme::LINE,
    );
    canvas.text(
        x + 16.0 * s,
        y + 16.0 * s,
        match menu.page {
            crate::pause::Page::Pause => "游戏已暂停",
            crate::pause::Page::Video => "画面设置",
            crate::pause::Page::Audio => "音量设置",
            crate::pause::Page::Bindings(_) => unreachable!(),
        },
        TEXT,
    );
    for (index, label) in rows.iter().enumerate() {
        let area @ [a, row_y, width, _] = pause_row(layout, index);
        let focused = menu.selected == index;
        let offset = canvas.button_surface(
            area,
            UiButton {
                tone: if menu.page == crate::pause::Page::Pause && index == 0 {
                    Tone::Primary
                } else {
                    Tone::Secondary
                },
                hovered: cursor.is_some_and(|point| inside(area, point)),
                focused,
                selected: match menu.page {
                    crate::pause::Page::Pause => {
                        index == crate::pause::CHEATS_ROW && world.catalog_cheats == Some(true)
                    }
                    crate::pause::Page::Video => match index {
                        2 => !video.flat,
                        3 => video.expanded_probe,
                        crate::pause::FULLSCREEN_ROW => video.fullscreen,
                        _ => false,
                    },
                    _ => false,
                },
                ..UiButton::default()
            },
        );
        let b = row_y + offset;
        canvas.text(a + 9.0 * s, b + 8.0 * s, label, TEXT);
        if let Some(slider) = crate::pause::Slider::at(menu.page, index) {
            let [track_x, _, track_width, _] = pause_slider_track(layout, slider);
            let fill = track_width * slider.position(video);
            canvas.recess([track_x, b + 11.0 * s, track_width, 5.0 * s], false);
            if fill > 0.0 {
                canvas.soft_rect([track_x, b + 12.0 * s, fill, 3.0 * s], 1.0 * s, ACTIVE);
            }
            canvas.soft_rect(
                [track_x + fill - 2.0 * s, b + 8.0 * s, 4.0 * s, 11.0 * s],
                s,
                TEXT,
            );
            let caption = slider.caption(video);
            canvas.text(
                a + width - 10.0 * s - canvas.text_width(&caption),
                b + 8.0 * s,
                &caption,
                MUTED,
            );
        } else if menu.page == crate::pause::Page::Video && index == 2 {
            canvas.text(
                a + width - 10.0 * s - canvas.text_width("切换"),
                b + 8.0 * s,
                "切换",
                MUTED,
            );
        }
    }
    let after = y + (52.0 + 32.0 * rows.len() as f32) * s;
    let help = match menu.page {
        crate::pause::Page::Pause => (menu.selected == crate::pause::CHEATS_ROW
            && world.catalog_cheats.is_some())
        .then_some("开启后，在图鉴物品上按 Shift + 左键领取 1 件"),
        crate::pause::Page::Video => Some("拖动滑块或用左右键调整"),
        crate::pause::Page::Audio => Some("拖动滑块或用左右键调整"),
        crate::pause::Page::Bindings(_) => unreachable!(),
    };
    if let Some(help) = help {
        canvas.text(x + 16.0 * s, after, help, MUTED);
    }
    if !notice.is_empty() {
        canvas.text(x + 16.0 * s, after + 15.0 * s, notice, ACTIVE);
    }
    canvas.vertices
}

pub(crate) fn entering_world(size: (u32, u32), progress: f32) -> Vec<HudVertex> {
    let size = [size.0 as f32, size.1 as f32];
    let s = gui_scale((size[0] / 520.0).clamp(0.8, 2.0));
    let mut canvas = Canvas {
        size,
        vertices: Vec::new(),
        scale: s,
    };
    let dirt = crate::materials::surface_layer(engine_core::content::DIRT, [0, 1, 0], false);
    canvas.rect(0.0, 0.0, size[0], size[1], [0.024, 0.019, 0.016, 1.0]);
    canvas.tiled_quad(
        [0.0, 0.0, size[0], size[1]],
        [0.47, 0.40, 0.34, 0.42],
        dirt,
        (48.0 * s).max(36.0),
    );
    let label = "加载中...";
    let x = (size[0] - canvas.text_width(label)) * 0.5;
    let y = size[1] * 0.5 - 15.0 * s;
    canvas.text(x + 1.0, y + 1.0, label, [0.04, 0.03, 0.02, 1.0]);
    canvas.text(x, y, label, TEXT);

    let width = (176.0 * s).min(size[0] * 0.74);
    let bar_x = (size[0] - width) * 0.5;
    let bar_y = y + 23.0 * s;
    canvas.soft_rect([bar_x, bar_y, width, 5.0 * s], s, [0.12, 0.10, 0.086, 1.0]);
    if progress > 0.0 {
        let fill = (width - 2.0 * s) * progress.clamp(0.0, 1.0);
        canvas.rect(bar_x + s, bar_y + s, fill, 3.0 * s, ACTIVE);
    }
    canvas.vertices
}

struct Canvas {
    size: [f32; 2],
    vertices: Vec<HudVertex>,
    scale: f32,
}

#[derive(Clone, Copy)]
enum ItemIconSize {
    Regular,
    GuiSlot,
    Compact,
}

impl Canvas {
    fn polygon(&mut self, points: &[[f32; 2]], color: [f32; 4]) {
        for pair in points[1..].windows(2) {
            self.vertices
                .extend([points[0], pair[0], pair[1]].map(|[x, y]| HudVertex {
                    position: [2.0 * x / self.size[0] - 1.0, 1.0 - 2.0 * y / self.size[1]],
                    color,
                    uv: [0.0; 2],
                    tile: u32::MAX,
                }));
        }
    }

    fn soft_rect(&mut self, [x, y, w, h]: [f32; 4], radius: f32, color: [f32; 4]) {
        if radius == 0.0 {
            self.rect(x, y, w, h, color);
            return;
        }
        let centers = [
            [x + w - radius, y + radius],
            [x + w - radius, y + h - radius],
            [x + radius, y + h - radius],
            [x + radius, y + radius],
        ];
        let mut points = [[0.0; 2]; 20];
        for (index, [cx, cy]) in centers.into_iter().enumerate() {
            for step in 0..5 {
                let angle = (index as f32 - 1.0 + step as f32 * 0.25) * std::f32::consts::FRAC_PI_2;
                points[index * 5 + step] = [cx + radius * angle.cos(), cy + radius * angle.sin()];
            }
        }
        self.polygon(&points, color);
    }

    fn well(&mut self, [x, y, w, h]: [f32; 4], s: f32, ready: bool) {
        let border = if ready {
            [0.49, 0.44, 0.32, 1.0]
        } else {
            [0.088, 0.108, 0.131, 1.0]
        };
        self.rect(x, y, w, h, border);
        self.rect(
            x + s,
            y + s,
            w - 2.0 * s,
            h - 2.0 * s,
            [0.245, 0.263, 0.275, 1.0],
        );
        let highlight = [0.66, 0.695, 0.72, 0.95];
        self.rect(x + s, y + h - s, w - s, s, highlight);
        self.rect(x + w - s, y + s, s, h - 2.0 * s, highlight);
    }

    fn hotbar_selection(&mut self, [x, y, w, h]: [f32; 4]) {
        let s = self.scale;
        let [l, t, r, b] = [x, y, x + w, y + h];
        let edge = 4.0 * s;
        let shadow = [0.025, 0.030, 0.026, 1.0];
        let outer = [[l, t], [r, t], [r, b], [l, b]];
        let inner = [
            [l + edge, t + edge],
            [r - edge, t + edge],
            [r - edge, b - edge],
            [l + edge, b - edge],
        ];
        let faces = [
            [0.87, 0.92, 0.88, 1.0],
            [0.29, 0.39, 0.35, 1.0],
            [0.36, 0.49, 0.42, 1.0],
            [0.64, 0.77, 0.70, 1.0],
        ];
        for (i, color) in faces.into_iter().enumerate() {
            let next = (i + 1) % outer.len();
            self.polygon(&[outer[i], outer[next], inner[next], inner[i]], color);
        }
        self.rect(l + edge, t + edge, r - l - 2.0 * edge, s * 0.7, shadow);
        self.rect(
            l + edge,
            t + edge + s * 0.7,
            s * 0.7,
            b - t - 2.0 * edge - s * 0.7,
            shadow,
        );
    }

    fn hotbar(
        &mut self,
        slots: &[Option<Stack>],
        position: f32,
        gui_scale: f32,
        pickups: [Option<(HotbarPickup, f32)>; 9],
    ) {
        let s = gui_scale;
        let frame @ [x, y, _, _] = hotbar_frame(self.size, s);
        self.soft_rect(frame, 2.0 * s, [0.019, 0.027, 0.041, 0.94]);
        self.rect(x + 2.0 * s, y + s, 178.0 * s, s, [0.14, 0.20, 0.26, 0.88]);
        self.rect(
            x + 2.0 * s,
            y + 21.0 * s,
            178.0 * s,
            s,
            [0.044, 0.067, 0.094, 0.93],
        );
        let slot_rect = |i: usize| {
            [
                x + (2.0 + i as f32 * 20.0) * s,
                y + 2.0 * s,
                18.0 * s,
                18.0 * s,
            ]
        };
        let frame_scale = self.scale;
        self.scale = s;
        for i in 0..9 {
            self.recess(slot_rect(i), false);
        }
        self.scale = frame_scale;

        let old_scale = self.scale;
        self.scale = s * 0.5;
        self.hotbar_selection([x + (position * 20.0 - 1.0) * s, y - s, 24.0 * s, 23.0 * s]);
        for (i, (stack, pickup)) in slots.iter().zip(pickups).enumerate() {
            if let Some(stack) = stack {
                self.stack_with_size(slot_rect(i), *stack, ItemIconSize::GuiSlot, pickup);
            }
        }
        self.scale = old_scale;
    }

    fn slot_hover_back(&mut self, [x, y, w, h]: [f32; 4]) {
        let s = self.scale;
        self.rect(
            x - 2.0 * s,
            y - 2.0 * s,
            w + 4.0 * s,
            h + 4.0 * s,
            [0.06, 0.19, 0.17, 0.52],
        );
        self.rect(
            x + s,
            y + s,
            w - 2.0 * s,
            h - 2.0 * s,
            [0.64, 0.85, 0.77, 0.35],
        );
    }

    fn slot_hover_front(&mut self, [x, y, w, h]: [f32; 4]) {
        let s = self.scale;
        let x = x - 2.0 * s;
        let y = y - 2.0 * s;
        let right = x + w + 4.0 * s;
        let bottom = y + h + 4.0 * s;
        let arm = 7.0 * s;
        let tint = [0.68, 0.91, 0.83, 1.0];
        for [corner_x, edge_x] in [[x, x], [right - arm, right - s]] {
            self.rect(corner_x, y, arm, s, tint);
            self.rect(corner_x, bottom - s, arm, s, tint);
            self.rect(edge_x, y + s, s, arm - s, tint);
            self.rect(edge_x, bottom - arm, s, arm - s, tint);
        }
    }

    fn probe_furnace_slot(&mut self, rect @ [x, y, w, h]: [f32; 4], index: usize) {
        self.well(rect, self.scale, false);
        let s = self.scale;
        self.rect(
            x + s,
            y + s,
            w - 2.0 * s,
            h - 2.0 * s,
            FURNACE_SLOT_COLORS[index],
        );
    }

    fn slot_hint(&mut self, rect: [f32; 4], slot: InventorySlot, size: ItemIconSize) {
        if slot == InventorySlot::Backpack
            && let Some(tile) = crate::materials::item_tile(Item::CottonBackpack)
        {
            self.quad(
                self.item_rect(rect, false, size),
                [0.16, 0.16, 0.16, 0.62],
                tile,
            );
        } else if let Some(tile) = crate::materials::slot_hint_tile(slot) {
            self.quad(
                self.item_rect(rect, matches!(slot, InventorySlot::Equipment(_)), size),
                [1.0; 4],
                tile,
            );
        }
    }

    fn worlds_button(&mut self) {
        let x = 12.0 + 140.0 * self.scale;
        self.rect(
            x,
            15.0,
            71.0 * self.scale,
            17.0 * self.scale,
            [0.16, 0.21, 0.23, 1.0],
        );
        self.text(x + 6.0 * self.scale, 19.0, "Worlds", TEXT);
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.quad([x, y, w, h], color, u32::MAX);
    }

    fn quad(&mut self, rect: [f32; 4], color: [f32; 4], tile: u32) {
        self.quad_uv(rect, color, tile, [0.0; 2], [1.0; 2]);
    }

    fn quad_uv(
        &mut self,
        [x, y, w, h]: [f32; 4],
        color: [f32; 4],
        tile: u32,
        [atlas_x, atlas_y]: [f32; 2],
        [atlas_w, atlas_h]: [f32; 2],
    ) {
        self.vertices.extend(
            [
                [0.0, 0.0],
                [1.0, 0.0],
                [0.0, 1.0],
                [0.0, 1.0],
                [1.0, 0.0],
                [1.0, 1.0],
            ]
            .map(|[u, v]| HudVertex {
                position: [
                    2.0 * (x + u * w) / self.size[0] - 1.0,
                    1.0 - 2.0 * (y + v * h) / self.size[1],
                ],
                color,
                uv: [atlas_x + u * atlas_w, atlas_y + v * atlas_h],
                tile,
            }),
        );
    }

    fn tiled_quad(
        &mut self,
        [x, y, width, height]: [f32; 4],
        color: [f32; 4],
        tile: u32,
        period: f32,
    ) {
        let mut top = y;
        while top < y + height {
            let h = (y + height - top).min(period);
            let mut left = x;
            while left < x + width {
                let w = (x + width - left).min(period);
                self.quad_uv(
                    [left, top, w, h],
                    color,
                    tile,
                    [0.0; 2],
                    [w / period, h / period],
                );
                left += w;
            }
            top += h;
        }
    }

    fn guide_panel(&mut self, [x, y, width, height]: [f32; 4], fill: [f32; 4], grain: f32) {
        if width <= 2.0 || height <= 2.0 {
            return;
        }
        let edge = self.scale.round().clamp(1.0, 3.0);
        self.rect(
            x + edge,
            y + 2.0 * edge,
            width,
            height,
            [0.005, 0.009, 0.018, 0.52],
        );
        self.rect(x, y, width, height, fill);
        if grain > 0.0 {
            let tile =
                crate::materials::surface_layer(engine_core::content::PLANKS, [0, 1, 0], false);
            self.tiled_quad(
                [x + edge, y + edge, width - 2.0 * edge, height - 2.0 * edge],
                [0.15, 0.22, 0.33, grain],
                tile,
                (64.0 * self.scale).max(32.0),
            );
        }
        self.rect(x, y, width, edge, guide_theme::LINE);
        self.rect(x, y + edge, edge, height - 2.0 * edge, guide_theme::LINE);
        self.rect(x, y + height - edge, width, edge, guide_theme::BORDER);
        self.rect(
            x + width - edge,
            y + edge,
            edge,
            height - 2.0 * edge,
            guide_theme::BORDER,
        );
    }

    fn glyph(&mut self, x: f32, baseline: f32, glyph: Glyph, color: [f32; 4]) {
        let [w, h] = glyph.size;
        if w != 0.0 && h != 0.0 {
            let [left, top] = glyph.bearing;
            self.quad_uv(
                [(x + left).round(), (baseline + top).round(), w, h],
                color,
                font::GLYPH_TILE,
                glyph.atlas,
                glyph.size,
            );
        }
    }

    fn text(&mut self, mut x: f32, y: f32, text: &str, color: [f32; 4]) {
        let baseline = y + 9.0 * self.scale;
        for letter in text.chars() {
            let glyph = font::interface(self.scale, letter);
            if x + glyph.advance > self.size[0] - 4.0 {
                break;
            }
            self.glyph(x, baseline, glyph, color);
            x += glyph.advance;
        }
    }

    fn text_width(&self, text: &str) -> f32 {
        text.chars()
            .map(|letter| font::interface(self.scale, letter).advance)
            .sum::<f32>()
    }

    fn catalog_text(&mut self, [x, y, w, _]: catalog::Rect, text: &str, color: [f32; 4]) {
        let fitted = self.fit_catalog_text(text, w);
        self.text(x, y, &fitted, color);
    }

    fn fit_catalog_text<'a>(&self, text: &'a str, width: f32) -> std::borrow::Cow<'a, str> {
        if self.text_width(text) <= width {
            return text.into();
        }
        let available = width - self.text_width("…");
        if available < 0.0 {
            return "".into();
        }
        let mut width = 0.0;
        let mut end = 0;
        for (index, letter) in text.char_indices() {
            width += font::interface(self.scale, letter).advance;
            if width > available {
                break;
            }
            end = index + letter.len_utf8();
        }
        format!("{}…", &text[..end]).into()
    }

    fn catalog_field(
        &mut self,
        [x, y, w, h]: catalog::Rect,
        text: &str,
        caret: Option<usize>,
        selected: bool,
        s: f32,
    ) {
        self.recess([x, y, w, h], caret.is_some());
        let left = x + 4.0 * s;
        let width = (w - 8.0 * s).max(0.0);
        let top = y + (h - 10.0 * self.scale) * 0.5;
        let Some(caret) = caret else {
            self.catalog_text([left, top, width, h], text, MUTED);
            return;
        };
        let mut used = 0.0;
        let mut start = caret;
        for (index, letter) in text[..caret].char_indices().rev() {
            used += font::interface(self.scale, letter).advance;
            if used + s > width {
                break;
            }
            start = index;
        }
        let caret_x = self.text_width(&text[start..caret]);
        let mut visible = caret_x;
        let mut end = caret;
        for (index, letter) in text[caret..].char_indices() {
            visible += font::interface(self.scale, letter).advance;
            if visible > width {
                break;
            }
            end = caret + index + letter.len_utf8();
        }
        if selected && end > start {
            self.rect(
                left,
                y + 2.0 * s,
                self.text_width(&text[start..end]),
                h - 4.0 * s,
                guide_theme::SELECTED,
            );
        }
        self.text(left, top, &text[start..end], TEXT);
        self.rect(left + caret_x, y + 4.0 * s, s, h - 8.0 * s, TEXT);
    }

    fn catalog(
        &mut self,
        state: &Catalog,
        authorized: bool,
        cursor: Option<PhysicalPosition<f64>>,
    ) {
        let placement = catalog_placement((self.size[0] as u32, self.size[1] as u32));
        let view = state.view(placement, authorized);
        if view.widgets.is_empty() {
            return;
        }
        let old_scale = self.scale;
        let s = placement.scale;
        self.scale = (s * 0.5).max(1.0);
        self.guide_panel(placement.panel, guide_theme::PANEL, chrome::PANEL_GRAIN);
        let mut tooltip = None;
        for widget in view.widgets {
            let rect @ [x, y, w, h] = widget.rect;
            let hovered = cursor.is_some_and(|pos| catalog::contains(rect, pos));
            let focused = view.focus.is_some() && widget.target() == view.focus;
            match widget.kind {
                WidgetKind::Label(label) => {
                    self.catalog_text(rect, &label, TEXT);
                }
                WidgetKind::Heading(label) => self.aligned_label(rect, &label, false, TEXT),
                WidgetKind::Category(target, label) => {
                    let down = self.button_surface(
                        rect,
                        UiButton {
                            hovered,
                            focused,
                            ..UiButton::default()
                        },
                    );
                    let [x, y, w, h] = self.button_face(rect, down);
                    let opens_menu = matches!(
                        target,
                        catalog::Target::Categories | catalog::Target::Section(_)
                    );
                    let trailing = if opens_menu { 11.0 * s } else { 4.0 * s };
                    self.aligned_label(
                        [x + 4.0 * s, y, w - 4.0 * s - trailing, h],
                        &label,
                        false,
                        TEXT,
                    );
                    if opens_menu {
                        let cx = x + w - 7.0 * s;
                        let cy = y + h * 0.5;
                        for side in [-1.0, 1.0] {
                            self.polygon(
                                &[
                                    [cx + side * 3.0 * s, cy - s],
                                    [cx + side * 2.2 * s, cy - 1.8 * s],
                                    [cx, cy + 0.4 * s],
                                    [cx, cy + 2.0 * s],
                                ],
                                TEXT,
                            );
                        }
                    }
                }
                WidgetKind::Divider => {
                    let mut start = 0.0;
                    while start < w {
                        self.rect(
                            x + start,
                            y,
                            (3.0 * s).min(w - start),
                            h.max(1.0),
                            [0.65, 0.75, 0.88, 0.28],
                        );
                        start += 6.0 * s;
                    }
                }
                WidgetKind::Notice(label, success) => {
                    let tint = if success {
                        guide_theme::HOVER
                    } else {
                        [1.0, 0.56, 0.39, 1.0]
                    };
                    self.catalog_text(rect, label, tint);
                }
                WidgetKind::Button(
                    target @ (catalog::Target::Back | catalog::Target::Clear),
                    _,
                ) => self.navigation_button(
                    rect,
                    if target == catalog::Target::Back {
                        chrome::Navigation::Back
                    } else {
                        chrome::Navigation::Close
                    },
                    UiButton {
                        hovered,
                        focused,
                        ..UiButton::default()
                    },
                ),
                WidgetKind::Button(target, label) => {
                    let tone = match target {
                        catalog::Target::Inspect(_)
                        | catalog::Target::Confirm
                        | catalog::Target::Give => Tone::Primary,
                        _ => Tone::Secondary,
                    };
                    let down = self.button_surface(
                        rect,
                        UiButton {
                            tone,
                            hovered,
                            focused,
                            ..UiButton::default()
                        },
                    );
                    let [x, y, w, h] = self.button_face(rect, down);
                    self.aligned_label([x + 3.0 * s, y, w - 6.0 * s, h], &label, true, TEXT);
                }
                WidgetKind::Field(_, label, caret, selected) => {
                    self.catalog_field(rect, &label, caret, selected, s);
                }
                WidgetKind::Tile(item) => {
                    if hovered || focused {
                        self.soft_rect(rect, 1.5 * s, guide_theme::SELECTED);
                    }
                    if focused {
                        self.rect(
                            x + 2.0 * s,
                            y + h - s,
                            w - 4.0 * s,
                            0.5 * s,
                            guide_theme::HOVER,
                        );
                    }
                    self.catalog_icon(rect, item);
                    if hovered {
                        tooltip = Some(item);
                    }
                }
                WidgetKind::Preview(item) => self.catalog_icon(rect, item),
            }
        }
        if let Some(rect) = view.thumb {
            self.scroll_thumb(rect);
        }
        if let Some((pos, item)) = cursor.zip(tooltip)
            && let Some(entry) = catalog_data::entries()
                .iter()
                .find(|entry| entry.item == item)
        {
            let english = item.label();
            let quick = authorized.then(|| match state.quick_grant_feedback(item) {
                Some((label, true)) => (label, ACTIVE),
                Some((label, false)) => (label, [1.0, 0.56, 0.39, 1.0]),
                None => ("Shift + 左键领取 1 件", MUTED),
            });
            let w = self
                .text_width(entry.name)
                .max(self.text_width(english))
                .max(quick.map_or(0.0, |(label, _)| self.text_width(label)))
                + 8.0 * s;
            let h = if quick.is_some() { 34.0 * s } else { 24.0 * s };
            let x = (pos.x as f32 + 9.0 * s).min(self.size[0] - w - s);
            let y = (pos.y as f32 + 10.0 * s).min(self.size[1] - h - s);
            self.soft_rect([x, y, w, h], 2.0 * s, guide_theme::RECESS);
            self.text(x + 4.0 * s, y + 3.0 * s, entry.name, TEXT);
            self.text(x + 4.0 * s, y + 13.0 * s, english, MUTED);
            if let Some((label, color)) = quick {
                self.text(x + 4.0 * s, y + 23.0 * s, label, color);
            }
        }
        self.scale = old_scale;
    }

    fn catalog_icon(&mut self, [x, y, w, h]: catalog::Rect, item: Item) {
        let size = h * 0.79;
        let pos = [x + (w - size) * 0.5, y + (h - size) * 0.5];
        if let Some(tile) = crate::materials::inventory_sprite(Stack::new(item, 1)) {
            self.quad([pos[0], pos[1], size, size], [1.0; 4], tile);
        } else if let Some(state) = crate::materials::item_preview_block(item) {
            self.block_icon([pos[0], pos[1], size], state);
        } else {
            self.catalog_text(
                [x + 2.0 * self.scale, pos[1], w - 3.0 * self.scale, h],
                item.label(),
                TEXT,
            );
        }
    }

    fn probe(&mut self, probe: Probe, corner_panel: bool, mining: Option<MiningProgress>) {
        let s = self.scale;
        let lines = probe.status.lines();
        let text = lines
            .clone()
            .fold(self.text_width(&probe.name), |width, line| {
                width.max(self.text_width(line))
            });
        let status_height = lines.clone().count().saturating_sub(1) as f32 * 12.0;
        let columns = probe.slots.len().min(9);
        let rows = probe.slots.len().div_ceil(9);
        let blocked_label = mining.as_ref().filter(|m| m.blocked).map(|_| "不可挖掘");
        let text = if let Some(label) = &blocked_label {
            text.max(self.text_width(label))
        } else {
            text
        };
        let show_icon = probe.state != engine_core::AIR || probe.icon_tile.is_some();
        let inset = if show_icon { 33.0 } else { 8.0 };
        let width = (text + (inset + 9.0) * s)
            .max((18.0 + 24.0 * columns as f32) * s)
            .min(self.size[0] - 24.0);
        let content_height =
            (32.0 + status_height + 5.0 * probe.progress.len() as f32 + 26.0 * rows as f32) * s;
        let height = content_height
            + mining.as_ref().map_or(
                0.0,
                |mining| {
                    if mining.blocked { 20.0 * s } else { 7.0 * s }
                },
            );
        let x = (self.size[0] - width) / 2.0;
        let y = if x > 234.0 * s || !corner_panel {
            12.0
        } else {
            134.0 * s
        };
        self.soft_rect([x, y, width, height], 4.0 * s, [0.23, 0.27, 0.28, 0.92]);
        self.soft_rect(
            [x + s, y + s, width - 2.0 * s, height - 2.0 * s],
            3.0 * s,
            [0.026, 0.035, 0.040, 0.97],
        );
        if let Some(tile) = probe.icon_tile {
            self.quad(
                [x + 4.0 * s, y + 3.0 * s, 26.0 * s, 26.0 * s],
                [1.0; 4],
                tile,
            );
        } else if show_icon {
            self.block_icon([x + 4.0 * s, y + 3.0 * s, 26.0 * s], probe.state);
        }
        let has_status = !probe.status.is_empty();
        self.text(
            x + inset * s,
            y + if has_status { 6.0 } else { 11.0 } * s,
            &probe.name,
            TEXT,
        );
        for (index, line) in lines.enumerate() {
            self.text(
                x + inset * s,
                y + (18.0 + index as f32 * 12.0) * s,
                line,
                MUTED,
            );
        }
        for (index, progress) in probe.progress.into_iter().enumerate() {
            let width = width - 14.0 * s;
            let top = y + (30.0 + status_height + index as f32 * 5.0) * s;
            self.rect(x + 7.0 * s, top, width, 2.0 * s, PANEL);
            self.rect(x + 7.0 * s, top, width * progress, 2.0 * s, ACTIVE);
        }
        for (i, (stack, role)) in probe.slots.into_iter().enumerate() {
            let rect = [
                x + (8.0 + 24.0 * (i % 9) as f32) * s,
                y + content_height - (26.0 * (rows - i / 9) as f32 - 1.0) * s,
                22.0 * s,
                21.0 * s,
            ];
            if let Some(role) = role {
                self.probe_furnace_slot(rect, role);
            } else {
                self.well(rect, self.scale, false);
            }
            if let Some(stack) = stack {
                self.stack_with_size(rect, stack, ItemIconSize::Compact, None);
            }
        }
        if let Some(progress) = mining {
            let [left, top, track_width, track_height] =
                [x + 4.0 * s, y + content_height, width - 8.0 * s, 3.0 * s];
            let (track, fill) = if progress.blocked {
                self.text(
                    left,
                    top + 6.0 * s,
                    blocked_label.unwrap_or_default(),
                    MINING_RED,
                );
                ([0.30, 0.09, 0.085, 1.0], MINING_RED)
            } else {
                (PANEL, MINING_BLUE)
            };
            self.rect(left, top, track_width, track_height, track);
            let fill_width = track_width * progress.fraction;
            if progress.blocked || fill_width > 0.0 {
                self.rect(
                    left,
                    top,
                    if progress.blocked {
                        fill_width.max(2.0 * s)
                    } else {
                        fill_width
                    },
                    track_height,
                    fill,
                );
            }
        }
    }

    fn runtime_lab(&mut self, module: Option<SmelterModule>) {
        let line = 11.0 * self.scale;
        let width = 222.0 * self.scale;
        let x = self.size[0] - width - 12.0;
        self.rect(x, 12.0, width, 104.0 * self.scale, PANEL);
        let label = module.map_or_else(
            || "Smelter module unloaded".into(),
            |module| format!("Smelter r{} / {} t", module.revision, module.cycle_ticks),
        );
        self.text(x + 8.0, 21.0, &label, ACTIVE);
        for (index, &(_, text)) in DEBUG_ACTIONS.iter().enumerate() {
            let y = 20.0 + (index + 1) as f32 * line;
            self.rect(
                x + 4.0,
                y,
                width - 8.0,
                line - 1.0,
                [0.078, 0.114, 0.135, 1.0],
            );
            self.text(x + 8.0, y + 1.0, text, TEXT);
        }
    }

    fn debug_panel(&mut self, game: &Game, view: DebugView) {
        let player = game.player();
        let [x, y, z] = player.feet;
        let yaw = player.yaw.to_degrees().rem_euclid(360.0);
        let pitch = player.pitch.to_degrees();
        let facing = ["North", "East", "South", "West"][((yaw + 45.0) / 90.0) as usize % 4];
        let frame = view.frame_ms.filter(|time| *time > 0.0).map_or_else(
            || "Frame --".into(),
            |time| format!("Frame {time:.2} ms  ({:.0} FPS)", 1000.0 / time),
        );
        let step = view
            .step_us
            .map_or_else(|| "--".into(), |us| format!("{:.3} ms", us as f64 / 1000.0));
        let lines = [
            format!("XYZ  {x:.2}  {y:.2}  {z:.2}"),
            format!("{facing}  Yaw {yaw:.1}  Pitch {pitch:.1}"),
            frame,
            format!("Tick {}  ({step})", game.tick()),
        ];
        let s = self.scale;
        let width = (222.0 * s).min(self.size[0] - 24.0);
        let water_pose = if player.swimming {
            Some("Swim")
        } else if player.feet_fluid(game.world()) == Some(FluidKind::Water) {
            Some("Upright in water")
        } else {
            None
        };
        self.rect(
            12.0,
            12.0,
            width,
            (65.0 + 11.0 * f32::from(water_pose.is_some())) * s,
            PANEL,
        );
        self.text(
            22.0,
            21.0,
            if view.paused {
                "DEBUG  PAUSED"
            } else {
                "DEBUG"
            },
            ACTIVE,
        );
        for (row, line) in lines.iter().enumerate() {
            self.text(22.0, 21.0 + (row + 1) as f32 * 11.0 * s, line, TEXT);
        }
        if let Some(pose) = water_pose {
            self.text(22.0, 21.0 + 5.0 * 11.0 * s, pose, TEXT);
        }
    }
}

impl Canvas {
    fn icon_rotation() -> glam::Mat3 {
        // Orthographic GUI transform from the base-block display settings.
        glam::Mat3::from_rotation_x(30.0_f32.to_radians())
            * glam::Mat3::from_rotation_y(225.0_f32.to_radians())
    }

    fn custom_block_icon<M: AsRef<[crate::mesh::Vertex]>>(
        &mut self,
        rect: [f32; 3],
        model: impl FnOnce() -> M,
        height: f32,
        cache: &'static OnceLock<Vec<HudVertex>>,
    ) {
        self.project_model_icon(rect, model, height, Self::icon_rotation(), cache);
    }

    fn project_model_icon<M: AsRef<[crate::mesh::Vertex]>>(
        &mut self,
        [x, y, size]: [f32; 3],
        model: impl FnOnce() -> M,
        height: f32,
        rotation: glam::Mat3,
        cache: &'static OnceLock<Vec<HudVertex>>,
    ) {
        use glam::Vec3;
        let vertices = cache.get_or_init(|| {
            let mut faces = Vec::new();
            for face in model().as_ref().chunks_exact(6) {
                let face: &[crate::mesh::Vertex; 6] = face.try_into().expect("a quad");
                let points = face.map(|v| {
                    rotation * (Vec3::from_slice(&v.position) - Vec3::new(0.5, height * 0.5, 0.5))
                });
                let normal = (points[1] - points[0]).cross(points[2] - points[0]);
                if normal.z <= 0.0 {
                    continue;
                }
                let depth = points.iter().map(|p| p.z).sum::<f32>() / 6.0;
                let tint = 0.69
                    + 0.31
                        * normal
                            .normalize()
                            .dot(Vec3::new(-0.42, 0.85, 0.32))
                            .max(0.0);
                let vertices: [HudVertex; 6] = std::array::from_fn(|i| HudVertex {
                    position: [0.5 + points[i].x * 0.625, 0.5 - points[i].y * 0.625],
                    color: [tint, tint, tint, 1.0],
                    uv: face[i].uv,
                    tile: face[i].layer,
                });
                faces.push((depth, vertices));
            }
            faces.sort_by(|(a, _), (b, _)| a.total_cmp(b));
            faces
                .into_iter()
                .flat_map(|(_, vertices)| vertices)
                .collect()
        });
        self.vertices.extend(vertices.iter().map(|v| {
            let [u, w] = v.position;
            HudVertex {
                position: [
                    2.0 * (x + size * u) / self.size[0] - 1.0,
                    1.0 - 2.0 * (y + size * w) / self.size[1],
                ],
                ..*v
            }
        }));
    }

    fn structure_preview(
        &mut self,
        [x, y, width, height]: [f32; 4],
        blueprint: engine_core::MultiblockBlueprint,
        layer: Option<i32>,
    ) {
        if let Some(layer) = layer {
            let xs = blueprint.axis_bounds(0);
            let zs = blueprint.axis_bounds(2);
            let columns = (xs.end() - xs.start() + 1) as f32;
            let rows = (zs.end() - zs.start() + 1) as f32;
            let size = ((width - 6.0) / columns)
                .min((height - 12.0) / rows)
                .max(1.0);
            let left = x + (width - size * columns) * 0.5;
            let top = y + (height - size * rows) * 0.5;
            for z in zs.clone() {
                for cell_x in xs.clone() {
                    let rect = [
                        left + (cell_x - xs.start()) as f32 * size,
                        top + (z - zs.start()) as f32 * size,
                        size - 1.0,
                        size - 1.0,
                    ];
                    let at = [cell_x, layer, z];
                    if at == [0; 3] {
                        self.rect(rect[0], rect[1], rect[2], rect[3], ACTIVE);
                        self.catalog_icon(rect, blueprint.controller_item);
                    } else if let Some((_, state)) =
                        blueprint.cells().find(|(position, _)| *position == at)
                    {
                        if engine_core::farmstead::is_waterwheel(state) {
                            self.rect(rect[0], rect[1], rect[2], rect[3], guide_theme::SELECTED);
                        } else {
                            self.quad(
                                rect,
                                [1.0; 4],
                                crate::materials::surface_layer(state, [0, 1, 0], false),
                            );
                        }
                    } else {
                        self.rect(rect[0], rect[1], rect[2], rect[3], [0.035, 0.05, 0.07, 1.0]);
                    }
                }
            }
            self.text(x + 3.0, y + 2.0, "前", MUTED);
            return;
        }
        use glam::Vec3;
        let model = crate::mesh::structure_preview_model(blueprint);
        let rotation = Self::icon_rotation();
        let mut min = glam::Vec2::splat(f32::INFINITY);
        let mut max = glam::Vec2::splat(f32::NEG_INFINITY);
        let mut faces: Vec<_> = model
            .chunks_exact(6)
            .filter_map(|face| {
                let face: &[crate::mesh::Vertex; 6] = face.try_into().ok()?;
                let points = face.map(|vertex| rotation * Vec3::from_slice(&vertex.position));
                let normal = (points[1] - points[0]).cross(points[2] - points[0]);
                if normal.z <= 0.0 {
                    return None;
                }
                for point in points {
                    min = min.min(point.truncate());
                    max = max.max(point.truncate());
                }
                let depth = points.iter().map(|point| point.z).sum::<f32>() / 6.0;
                let light = 0.7
                    + 0.3
                        * normal
                            .normalize()
                            .dot(Vec3::new(-0.42, 0.85, 0.32))
                            .max(0.0);
                Some((depth, face, points, light))
            })
            .collect();
        let span = max - min;
        let scale = ((width - 6.0) / span.x).min((height - 6.0) / span.y);
        if !scale.is_finite() || scale <= 0.0 {
            return;
        }
        let center = (max + min) * 0.5;
        faces.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, face, points, light) in faces {
            self.vertices
                .extend(std::array::from_fn::<_, 6, _>(|index| {
                    let point = (points[index].truncate() - center) * scale;
                    HudVertex {
                        position: [
                            2.0 * (x + width * 0.5 + point.x) / self.size[0] - 1.0,
                            1.0 - 2.0 * (y + height * 0.5 - point.y) / self.size[1],
                        ],
                        color: [light, light, light, 1.0],
                        uv: face[index].uv,
                        tile: face[index].layer,
                    }
                }));
        }
    }

    fn model_face(
        &mut self,
        points: [[f32; 2]; 4],
        uvs: [[f32; 2]; 4],
        color: [f32; 4],
        tile: u32,
        uv_scale: [f32; 2],
    ) {
        self.vertices.extend([0, 1, 2, 2, 1, 3].map(|i| {
            let [x, y] = points[i];
            HudVertex {
                position: [2.0 * x / self.size[0] - 1.0, 1.0 - 2.0 * y / self.size[1]],
                color,
                uv: [uvs[i][0] * uv_scale[0], uvs[i][1] * uv_scale[1]],
                tile,
            }
        }));
    }

    fn block_icon(&mut self, [x, y, size]: [f32; 3], state: engine_core::BlockState) {
        let state = engine_core::farmstead::transmission::base(state);
        let state = if engine_core::content::is_chicken_nest(state) {
            engine_core::content::CHICKEN_NEST
        } else if let Some((base, _)) = engine_core::content::livestock_fixture(state) {
            base
        } else if engine_core::content::brick_charcoal_pit(state).is_some() {
            engine_core::content::BRICK_CHARCOAL_PIT
        } else if engine_core::content::is_stone_stove(state) {
            engine_core::content::STONE_STOVE
        } else if engine_core::content::large_kiln_core(state).is_some() {
            engine_core::content::LARGE_KILN_CORE
        } else if engine_core::kitchen::is_kitchen(state) {
            engine_core::content::KITCHEN_TABLE
        } else if let Some((fixture, _)) = engine_core::kitchen::Fixture::decode(state) {
            fixture.state(engine_core::HorizontalFacing::North)
        } else if engine_core::content::is_brick_mold(state) {
            engine_core::content::BRICK_MOLD
        } else if engine_core::oven::facing(state).is_some() {
            engine_core::content::BRICK_OVEN
        } else if engine_core::content::brick_dryer_core(state).is_some() {
            engine_core::content::BRICK_DRYER_CORE
        } else if engine_core::large_kiln::bellows_facing(state).is_some() {
            engine_core::content::WOODEN_BELLOWS
        } else if engine_core::content::is_large_grain_jar(state) {
            engine_core::content::LARGE_GRAIN_JAR
        } else {
            state
        };
        use block_mesh::{RIGHT_HANDED_Y_UP_CONFIG, UnorientedQuad};
        use glam::Vec3;
        static CHEST: OnceLock<Vec<HudVertex>> = OnceLock::new();
        static WOODEN_BOX: OnceLock<Vec<HudVertex>> = OnceLock::new();
        static STRAW_BED: OnceLock<Vec<HudVertex>> = OnceLock::new();
        static FARM_TABLE: OnceLock<Vec<HudVertex>> = OnceLock::new();
        static SIEVE_FRAME: OnceLock<Vec<HudVertex>> = OnceLock::new();
        const BLOCK_STATES: usize = engine_core::content::LAST_BLOCK as usize + 1;
        static BOUND_ICONS: [OnceLock<Vec<HudVertex>>; BLOCK_STATES] =
            [const { OnceLock::new() }; BLOCK_STATES];
        static CUTTING_BOARD: OnceLock<Vec<HudVertex>> = OnceLock::new();
        static STONE_MORTAR: OnceLock<Vec<HudVertex>> = OnceLock::new();
        static FENCE: OnceLock<Vec<HudVertex>> = OnceLock::new();
        static GATE: OnceLock<Vec<HudVertex>> = OnceLock::new();
        match state {
            block if engine_core::farmstead::breeding::is_part(block) => {
                let (canonical, model) = crate::mesh::research_table_model(block);
                self.custom_block_icon(
                    [x, y, size],
                    || crate::mesh::double_table_icon(model),
                    0.5,
                    &BOUND_ICONS[canonical as usize],
                );
                return;
            }
            engine_core::content::KITCHEN_TABLE => {
                self.custom_block_icon(
                    [x, y, size],
                    crate::mesh::kitchen_inventory_model,
                    0.5,
                    &BOUND_ICONS[state as usize],
                );
                return;
            }
            engine_core::content::WOOD_FENCE => {
                self.custom_block_icon(
                    [x, y, size],
                    || {
                        let mut mesh = Vec::new();
                        let fence = Some(engine_core::content::WOOD_FENCE);
                        crate::mesh::fence_geometry(
                            &mut mesh,
                            [0.0; 3],
                            [fence, None, fence, None],
                        );
                        mesh
                    },
                    1.0,
                    &FENCE,
                );
                return;
            }
            block if engine_core::fence::Gate::at(block).is_some() => {
                self.custom_block_icon([x, y, size], || crate::mesh::gate_model(false), 1.0, &GATE);
                return;
            }
            block if engine_core::content::carcass_item(block).is_some() => {
                let model = crate::mesh::carcass_model(block);
                let height = crate::mesh::mesh_bounds(model)[1][1];
                self.project_model_icon(
                    [x, y, size],
                    || model,
                    height,
                    glam::Mat3::from_rotation_x(32.0_f32.to_radians())
                        * glam::Mat3::from_rotation_y(-19.0_f32.to_radians()),
                    &BOUND_ICONS[block as usize],
                );
                return;
            }
            block if engine_core::content::is_cutting_board(block) => {
                self.custom_block_icon(
                    [x, y, size],
                    crate::mesh::cutting_board_model,
                    1.0 / 16.0,
                    &CUTTING_BOARD,
                );
                return;
            }
            engine_core::content::STONE_MORTAR => {
                self.custom_block_icon(
                    [x, y, size],
                    crate::mesh::stone_mortar_model,
                    0.625,
                    &STONE_MORTAR,
                );
                return;
            }
            STONE_BOUND_CHEST => {
                self.custom_block_icon([x, y, size], crate::mesh::stone_chest_model, 0.875, &CHEST);
                return;
            }
            engine_core::content::WOODEN_BOX => {
                let zoom = size * 0.08;
                self.custom_block_icon(
                    [x - zoom, y - zoom, size + 2.0 * zoom],
                    crate::mesh::wooden_box_model,
                    engine_core::content::vertical_bounds(state)[1],
                    &WOODEN_BOX,
                );
                return;
            }
            bed if engine_core::content::straw_bed(bed).is_some() => {
                self.custom_block_icon(
                    [x, y, size],
                    crate::mesh::straw_bed_inventory_model,
                    engine_core::content::vertical_bounds(state)[1],
                    &STRAW_BED,
                );
                return;
            }
            engine_core::content::SIEVE_FRAME => {
                self.custom_block_icon(
                    [x, y, size],
                    || crate::mesh::sieve_model(state),
                    engine_core::content::vertical_bounds(state)[1],
                    &SIEVE_FRAME,
                );
                return;
            }
            engine_core::content::FARM_TABLE => {
                self.custom_block_icon(
                    [x, y, size],
                    crate::mesh::farm_table_model,
                    1.0,
                    &FARM_TABLE,
                );
                return;
            }
            _ => {}
        }
        let height = engine_core::content::vertical_bounds(state)[1];
        if state == engine_core::content::FERTILIZER_VAT {
            self.custom_block_icon(
                [x, y, size],
                crate::mesh::fertilizer_vat_item_model,
                1.0,
                &BOUND_ICONS[state as usize],
            );
            return;
        }
        if state == engine_core::content::WOOD_TIMBER_MACHINE {
            self.custom_block_icon(
                [x, y, size],
                crate::mesh::timber_item_model,
                0.5,
                &BOUND_ICONS[state as usize],
            );
            return;
        }
        if crate::visual_assets::world_model(state).is_some() {
            self.custom_block_icon(
                [x, y, size],
                || {
                    crate::mesh::bound_model_or_box(
                        state,
                        crate::materials::face_layer(state, 0),
                        [0.0; 3],
                        [1.0, height, 1.0],
                    )
                },
                height,
                &BOUND_ICONS[state as usize],
            );
            return;
        }
        let rotation = Self::icon_rotation();
        let quad = UnorientedQuad {
            minimum: [0; 3],
            width: 1,
            height: 1,
        };
        for face in RIGHT_HANDED_Y_UP_CONFIG.faces {
            let normal = face.signed_normal().to_array();
            let view_normal =
                rotation * Vec3::new(normal[0] as f32, normal[1] as f32, normal[2] as f32);
            if view_normal.z <= 0.0 {
                continue;
            }
            let vertices = face.quad_mesh_positions(&quad, 1.0).map(|[px, py, pz]| {
                let point = rotation * Vec3::new(px - 0.5, py * height - 0.5, pz - 0.5);
                [
                    x + size * (0.5 + point.x * 0.625),
                    y + size * (0.5 - point.y * 0.625),
                ]
            });
            let uvs = face.tex_coords(RIGHT_HANDED_Y_UP_CONFIG.u_flip_face, true, &quad);
            let tint = 0.67
                + 0.29 * view_normal.dot(Vec3::new(-0.42, 0.85, 0.32)).max(0.0)
                + 0.08 * view_normal.dot(Vec3::new(0.55, 0.72, 0.42)).max(0.0);
            let tile = crate::materials::surface_layer(state, normal, false);
            let tint = tint.min(1.0);
            self.model_face(vertices, uvs, [tint, tint, tint, 1.0], tile, [1.0; 2]);
        }
    }

    fn quantity(&mut self, [right, bottom]: [f32; 2], count: u16, digit_size: f32) {
        let text = count.to_string();
        let size = digit_size * self.scale;
        let advances = text
            .bytes()
            .map(|digit| font::digit(size, digit).advance)
            .sum::<f32>();
        for (offset, color) in [
            (0.55 * self.scale, [0.008, 0.012, 0.019, 0.95]),
            (0.0, TEXT),
        ] {
            let mut x = right - advances + offset;
            for digit in text.bytes() {
                let glyph = font::digit(size, digit);
                self.glyph(x, bottom + offset, glyph, color);
                x += glyph.advance;
            }
        }
    }

    fn status_icon(&mut self, area @ [x, y, size, _]: [f32; 4], kind: StatusKind) {
        let scale = size / STATUS_ICON_SIZE;
        let tint = status_info::info(kind).tint;
        self.rect(x, y, area[2], area[3], PANEL);
        self.rect(
            x + 2.0 * scale,
            y + 2.0 * scale,
            size - 4.0 * scale,
            size - 4.0 * scale,
            [0.10, 0.23, 0.31, 1.0],
        );
        if let Some(tile) = crate::materials::status_icon(kind) {
            self.quad(
                [x + 2.5 * scale, y + 2.5 * scale, 11.0 * scale, 11.0 * scale],
                tint,
                tile,
            );
        } else {
            for (row, w) in [1.0, 3.0, 5.0, 7.0, 5.0, 3.0, 1.0].into_iter().enumerate() {
                self.rect(
                    x + (STATUS_ICON_SIZE - w) * 0.5 * scale,
                    y + (4.5 + row as f32) * scale,
                    w * scale,
                    scale,
                    tint,
                );
            }
        }
    }

    fn player_statuses(
        &mut self,
        statuses: &[ActiveStatus],
        player: &engine_core::Survival,
        band: [f32; 4],
        cursor: Option<PhysicalPosition<f64>>,
    ) {
        let scale = self.scale;
        let mut hover = None;
        for (area, status) in status_slots(band, scale, statuses.len()).zip(statuses) {
            self.status_icon(area, status.kind);
            if let Some(pos) = cursor.filter(|&pos| inside(area, pos)) {
                self.slot_hover_front(area);
                hover = Some((pos, status));
            }
        }
        if let Some((pos, status)) = hover {
            let name = status_info::info(status.kind).name;
            let detail = status
                .remaining_ticks
                .map(|ticks| {
                    let seconds = ticks.div_ceil(1000 / TICK_INTERVAL.as_millis() as u64);
                    format!("剩余 {seconds} 秒")
                })
                .or_else(|| status_info::detail(status.kind, player));
            let width = self.text_width(name).max(
                detail
                    .as_deref()
                    .map_or(0.0, |detail| self.text_width(detail)),
            ) + 10.0 * scale;
            let height = if detail.is_some() { 29.0 } else { 17.0 } * scale;
            let x = (pos.x as f32 + 9.0 * scale)
                .min(self.size[0] - width - 2.0)
                .max(2.0);
            let y = (band[1] - height - 3.0 * scale).max(2.0);
            self.soft_rect(
                [x, y, width, height],
                2.0 * scale,
                [0.021, 0.031, 0.053, 0.98],
            );
            self.text(x + 5.0 * scale, y + 4.0 * scale, name, TEXT);
            if let Some(detail) = detail {
                self.text(x + 5.0 * scale, y + 16.0 * scale, &detail, MUTED);
            }
        }
    }

    fn status_track(&mut self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let s = self.scale;
        self.soft_rect([x, y, w, h], 1.9 * s, [0.23, 0.28, 0.32, 0.96]);
        self.rect(
            x + s,
            y + s,
            w - 2.0 * s,
            h - 2.0 * s,
            [0.043, 0.055, 0.071, 0.96],
        );
        [x + s, y + s, w - 2.0 * s, h - 2.0 * s]
    }

    fn vital_bar(
        &mut self,
        area @ [x, y, w, h]: [f32; 4],
        icon: VitalIcon,
        value: f32,
        tint: [f32; 4],
    ) -> [f32; 4] {
        let s = self.scale;
        self.soft_rect([x, y + s, w, h], 2.3 * s, [0.008, 0.012, 0.018, 0.84]);
        self.soft_rect(area, 2.3 * s, [0.064, 0.083, 0.095, 0.97]);
        self.rect(
            x + 2.0 * s,
            y + 0.6 * s,
            w - 4.0 * s,
            s,
            [0.42, 0.49, 0.52, 0.72],
        );
        self.rect(
            x + 2.0 * s,
            y + h - 1.5 * s,
            w - 4.0 * s,
            s,
            [0.018, 0.026, 0.034, 0.93],
        );

        let icon_y = y + (h - 13.0 * s) * 0.5;
        let tile = icon.tile();
        self.quad(
            [x + 3.0 * s, icon_y + 0.6 * s, 13.0 * s, 13.0 * s],
            [0.005, 0.009, 0.013, 0.9],
            tile,
        );
        self.quad([x + 3.0 * s, icon_y, 13.0 * s, 13.0 * s], tint, tile);

        let label = format!("{value:.1}");
        let label_x = x + w - 4.0 * s - self.text_width(&label);
        let label_y = y + (h - 9.0 * s) * 0.5;
        self.text(label_x, label_y, &label, TEXT);

        self.status_track([x + 19.0 * s, y + 2.0 * s, w - 47.0 * s, h - 4.0 * s])
    }

    fn meter_fill(&mut self, [x, y, w, h]: [f32; 4], fraction: f32, color: [f32; 4]) {
        let filled = w * fraction.clamp(0.0, 1.0);
        if filled <= 0.0 {
            return;
        }
        let bevel = (1.15 * self.scale).min(h * 0.25);
        self.rect(x, y, filled, h, color);
        self.rect(x, y, filled, bevel, [1.0, 1.0, 1.0, 0.28 * color[3]]);
        self.rect(
            x,
            y + h - bevel,
            filled,
            bevel,
            [0.012, 0.019, 0.027, 0.43 * color[3]],
        );
        self.rect(
            x + filled - bevel.min(filled),
            y + bevel,
            bevel.min(filled),
            h - 2.0 * bevel,
            [1.0, 1.0, 1.0, 0.16 * color[3]],
        );
    }

    fn labeled_track(&mut self, [x, y, w, h]: [f32; 4], label: &str, color: [f32; 4]) -> [f32; 4] {
        let text_x = x + w - self.text_width(label);
        self.text(text_x, y + (h - 9.0 * self.scale) * 0.5, label, color);
        self.status_track([x, y, text_x - x - 6.0 * self.scale, h])
    }

    fn item_rect(&self, [x, y, w, h]: [f32; 4], equipment: bool, mode: ItemIconSize) -> [f32; 4] {
        if matches!(mode, ItemIconSize::GuiSlot) {
            // The pack and HUD use two canvas units per GUI pixel.
            let size = (16.0 * 2.0 * self.scale).min(w).min(h);
            let left = (x + (w - size) * 0.5).round();
            let top = (y + (h - size) * 0.5).round();
            return [left, top, size, size];
        }
        let (size, lift) = if matches!(mode, ItemIconSize::Compact) {
            (h * 0.86, self.scale)
        } else {
            (
                (h * if equipment { 0.81 } else { 0.69 }).min(w - 5.0),
                1.7 * self.scale,
            )
        };
        let left = x + (w - size) / 2.0;
        let top = y + (h - size) / 2.0 - lift;
        [left, top, size, size]
    }

    fn stack(&mut self, rect: [f32; 4], stack: Stack) {
        self.stack_with_size(rect, stack, ItemIconSize::Regular, None);
    }

    fn stack_with_size(
        &mut self,
        rect @ [x, y, w, h]: [f32; 4],
        stack: Stack,
        mode: ItemIconSize,
        pickup: Option<(HotbarPickup, f32)>,
    ) {
        let [left, top, size, _] =
            self.item_rect(rect, stack.item.equipment_slot().is_some(), mode);
        let gui_slot = matches!(mode, ItemIconSize::GuiSlot);
        let gui_pixel = 2.0 * self.scale;
        let icon_start = self.vertices.len();
        if let Some(tile) = crate::materials::inventory_sprite(stack) {
            self.quad([left, top, size, size], [1.0; 4], tile);
        } else if let Some(state) = crate::materials::stack_preview_block(stack) {
            self.block_icon([left, top, size], state);
        } else {
            let count = ((w - 3.0) / (8.0 * self.scale)) as usize;
            self.text(
                x + 3.0,
                y + h * 0.35,
                &stack.item.label().chars().take(count).collect::<String>(),
                TEXT,
            );
        }
        if let Some((HotbarPickup::NewStack, amount)) = pickup {
            let pivot_x = 2.0 * (left + size * 0.5) / self.size[0] - 1.0;
            let pivot_y = 1.0 - 2.0 * (top + size * 0.75) / self.size[1];
            let stretch = 1.0 + 0.26 * amount;
            let lift = 3.4 * self.scale * amount / self.size[1];
            for vertex in &mut self.vertices[icon_start..] {
                vertex.position[0] = pivot_x + (vertex.position[0] - pivot_x) / stretch;
                vertex.position[1] =
                    pivot_y + (vertex.position[1] - pivot_y) * (stretch + 1.0) * 0.5 + lift;
            }
        }
        if let (Some(remaining), Some(maximum)) =
            (stack.remaining_durability(), stack.max_durability())
            && remaining < maximum
        {
            let fraction = f32::from(remaining) / f32::from(maximum);
            if gui_slot {
                let bar_x = left + 2.0 * gui_pixel;
                let bar_y = top + 13.0 * gui_pixel;
                let color = [
                    (2.0 * (1.0 - fraction)).min(1.0),
                    (2.0 * fraction).min(1.0),
                    0.0,
                    1.0,
                ];
                self.rect(
                    bar_x,
                    bar_y,
                    13.0 * gui_pixel,
                    2.0 * gui_pixel,
                    [0.0, 0.0, 0.0, 1.0],
                );
                let width = (13.0 * fraction).round() * gui_pixel;
                if width > 0.0 {
                    self.rect(bar_x, bar_y, width, gui_pixel, color);
                }
            } else {
                let bar_x = x + 3.0;
                let bar_y = y + h - 4.0 * self.scale;
                let bar_width = w - 6.0;
                self.rect(bar_x, bar_y, bar_width, gui_pixel, PANEL);
                self.rect(
                    bar_x,
                    bar_y,
                    bar_width * fraction,
                    gui_pixel,
                    [0.44, 0.8, 0.39, 1.0],
                );
            }
        } else if stack.count > 1 {
            let compact = matches!(mode, ItemIconSize::Compact);
            let [right, bottom] = if gui_slot {
                // Keep the wider DejaVu digits inside the bright rim of the slot.
                [left + 16.0 * gui_pixel, top + 16.0 * gui_pixel]
            } else {
                let [dx, dy] = if compact { [2.3, 2.4] } else { [4.6, 4.3] };
                [x + w - dx * self.scale, y + h - dy * self.scale]
            };
            let lift = match pickup {
                Some((HotbarPickup::StackIncreased, amount)) => 3.0 * amount,
                _ => 0.0,
            };
            self.quantity(
                [right, bottom - lift * self.scale],
                stack.count,
                if compact { 9.5 } else { 13.0 },
            );
        }
    }

    fn inventory_surface(&mut self, layout: &PackLayout) {
        let PackLayout {
            left: x,
            top: y,
            width,
            height,
            scale: s,
        } = *layout;
        self.rect(
            0.0,
            0.0,
            self.size[0],
            self.size[1],
            [0.012, 0.018, 0.021, 0.50],
        );
        let radius = 5.0 * s;
        self.soft_rect(
            [
                x - 2.0 * s,
                y + 4.0 * s,
                (width + 4.0) * s,
                (height + 4.0) * s,
            ],
            radius,
            [0.004, 0.008, 0.017, 0.34],
        );
        self.soft_rect(
            [x, y, width * s, height * s],
            radius,
            [0.038, 0.049, 0.066, 0.99],
        );
        self.soft_rect(
            [x + s, y + s, (width - 2.0) * s, (height - 2.0) * s],
            (radius - s).max(0.0),
            [0.65, 0.69, 0.72, 1.0],
        );
        self.soft_rect(
            [
                x + 2.0 * s,
                y + 2.0 * s,
                (width - 4.0) * s,
                (height - 4.0) * s,
            ],
            (radius - 2.0 * s).max(0.0),
            [0.43, 0.47, 0.50, 1.0],
        );
    }

    fn kiln_page_button(
        &mut self,
        layout: &PackLayout,
        help: bool,
        cursor: Option<PhysicalPosition<f64>>,
    ) {
        let s = layout.scale;
        let rect @ [x, y, width, _] = layout.kiln_guide_rect(help);
        let over = cursor.is_some_and(|cursor| inside(rect, cursor));
        let down = self.button_surface(
            rect,
            UiButton {
                hovered: over,
                ..UiButton::default()
            },
        );
        let label = if help { "返回" } else { "说明" };
        self.text(
            x + (width - self.text_width(label)) / 2.0,
            y + 6.0 * s + down,
            label,
            TEXT,
        );
    }

    fn kiln_help_page(
        &mut self,
        station: CraftingStation,
        kiln: &engine_core::KilnView,
        cursor: Option<PhysicalPosition<f64>>,
    ) {
        let layout = PackLayout::new(self.size, station);
        let PackLayout {
            left: x,
            top: y,
            scale: s,
            width,
            ..
        } = layout;
        self.inventory_surface(&layout);
        self.scale = s * 0.82;
        let ink = [0.053, 0.058, 0.052, 1.0];
        let soft = [0.090, 0.100, 0.094, 1.0];
        let rule = [0.29, 0.31, 0.30, 1.0];
        let left = x + 21.0 * s;
        let large = kiln.chamber_capacity.is_some();
        self.text(
            left,
            y + 16.0 * s,
            if large {
                "大陶窑说明"
            } else {
                "陶窑说明"
            },
            ink,
        );
        self.kiln_page_button(&layout, true, cursor);
        self.rect(left, y + 43.0 * s, (width - 42.0) * s, s, rule);
        self.text(left, y + 56.0 * s, "用途", ink);
        self.text(
            left,
            y + 76.0 * s,
            if large {
                "烧陶器、砖及陶模，也可鼓风灌注玻璃。"
            } else {
                "装同种干坯、木炭和引火物。点火后自动升温保温。"
            },
            soft,
        );
        for (index, line) in lookup::structure_lines(kiln.structure).iter().enumerate() {
            self.text(left, y + (105.0 + index as f32 * 16.0) * s, line, soft);
        }
        self.text(
            left,
            y + 180.0 * s,
            if large {
                "耐代表高温砖。窑室和烟道留空。"
            } else {
                "窑壳阴干后先空烧定型，再装干坯。"
            },
            soft,
        );
        self.text(left, y + 203.0 * s, "当前状态", ink);
        self.text(left, y + 220.0 * s, kiln_phase_label(kiln.status), soft);
        self.rect(left, y + 242.0 * s, (width - 42.0) * s, s, rule);
        let tips = if large {
            [
                "普通、耐热、铺地干坯分炉烧制。",
                "灌注时放一副干模或陶模，另装玻璃料坩埚。",
            ]
        } else {
            [
                "小窑每炉一至四块。高温砖要用耐热干坯。",
                "熟陶料拌耐热砖泥，装入四联石模，阴干后脱模。",
            ]
        };
        for (i, line) in tips.into_iter().enumerate() {
            self.text(left, y + (253.0 + 17.0 * i as f32) * s, line, soft);
        }
    }

    fn crafting_arrow(&mut self, [start, y, tip]: [f32; 3], progress: f32) {
        let s = self.scale;
        if tip <= start {
            return;
        }
        let head = tip - (5.0 * s).min((tip - start) * 0.48);
        let half_height = 4.5 * s;
        let shaft = 3.0 * s;
        let base = [0.205, 0.202, 0.190, 1.0];
        self.rect(start, y - shaft * 0.5, head - start, shaft, base);
        self.polygon(
            &[[head, y - half_height], [tip, y], [head, y + half_height]],
            base,
        );

        let filled = start + (tip - start) * progress.clamp(0.0, 1.0);
        if filled > start {
            self.rect(
                start,
                y - shaft * 0.5,
                filled.min(head) - start,
                shaft,
                ACTIVE,
            );
        }
        if filled > head {
            let edge = half_height * (tip - filled) / (tip - head);
            self.polygon(
                &[
                    [head, y - half_height],
                    [filled, y - edge],
                    [filled, y + edge],
                    [head, y + half_height],
                ],
                ACTIVE,
            );
        }
    }

    fn carry_panel(&mut self, layout: &PackLayout, load: engine_core::CarryLoad) {
        use engine_core::CarryLoad;
        let scale = self.scale;
        let s = scale.min((layout.top - 2.0) / 31.0);
        if s <= 0.0 {
            return;
        }
        self.scale = s;
        let width = layout.width * scale;
        let x = layout.left;
        let top = layout.top - 31.0 * s;
        let color = if load.over_limit() {
            [1.0, 0.48, 0.40, 1.0]
        } else if load.points() > CarryLoad::NORMAL {
            [1.0, 0.81, 0.41, 1.0]
        } else {
            TEXT
        };
        self.soft_rect([x, top, width, 28.0 * s], 3.0 * s, PANEL);
        let title = format!("负重  {} / {}", load.points(), CarryLoad::NORMAL);
        self.text(x + 6.0 * s, top + 3.0 * s, &title, color);
        let status = if load.over_limit() {
            format!("至少卸下 {} 点", load.points() - CarryLoad::LIMIT)
        } else {
            format!(
                "移速 {:.0}%  行进消耗 ×{:.2}",
                load.speed_factor() * 100.0,
                load.exertion_factor()
            )
        };
        self.text(
            x + width - 6.0 * s - self.text_width(&status),
            top + 3.0 * s,
            &status,
            color,
        );
        let mut pen = x + 6.0 * s;
        for (name, amount) in load.sources() {
            let label = format!("{name} {amount}");
            self.text(pen, top + 15.0 * s, &label, MUTED);
            pen += self.text_width(&label) + 12.0 * s;
        }
        self.scale = scale;
    }

    fn pack(
        &mut self,
        game: &Game,
        station: CraftingStation,
        selected: usize,
        cursor: Option<PhysicalPosition<f64>>,
        hurt: f32,
        skin: crate::materials::PlayerSkin,
        drag: Option<&engine_core::DragPreview>,
    ) -> Option<(Stack, InventorySlot, f32)> {
        let player = game.survival()?;
        let work = player.crafting();
        let bench = player.craft_order(station);
        let furnace = match station {
            CraftingStation::Furnace(at) => player.furnace(at),
            _ => None,
        };
        let kiln = match station {
            CraftingStation::Kiln(at) => player.kiln_at(at, game.world()),
            _ => None,
        };
        let layout = PackLayout::new(self.size, station);
        let old_scale = self.scale;
        self.scale = layout.scale;
        let [x, y, width, s] = [layout.left, layout.top, layout.width, layout.scale];
        let player_pack = station == CraftingStation::Player;
        self.inventory_surface(&layout);
        if work.is_stone_age() {
            self.carry_panel(&layout, player.carry_load());
        }
        let machine_panel = matches!(
            station,
            CraftingStation::Kiln(_) | CraftingStation::Furnace(_)
        );
        let grid_width = PackLayout::GRID_WIDTH as f32;
        let grid_x = x + (width - grid_width) * 0.5 * s;
        let box_inventory = station.storage_rows() != 0;
        let dividers: &[f32] = if player_pack {
            &[]
        } else if box_inventory {
            let (bag_top, hotbar_top) = PackLayout::storage_tops(station);
            &[
                bag_top as f32 - (PackLayout::STORAGE_BAG_GAP as f32 + 1.0) / 2.0,
                hotbar_top as f32 - (PackLayout::STORAGE_HOTBAR_GAP as f32 + 1.0) / 2.0,
            ]
        } else if machine_panel {
            &[134.0, PackLayout::MACHINE_HOTBAR_TOP as f32 - 6.0]
        } else {
            &[
                PackLayout::BAG_TOP as f32 - 8.0,
                PackLayout::HOTBAR_TOP as f32 - 9.0,
            ]
        };
        for (i, &offset) in dividers.iter().enumerate() {
            let color = if box_inventory && i == 0 {
                [0.24, 0.24, 0.22, 1.0]
            } else {
                [0.32, 0.32, 0.30, 0.82]
            };
            self.rect(grid_x, y + offset * s, grid_width * s, s, color);
        }
        for (rect, label, _) in layout.sort_buttons(station) {
            let appearance = UiButton {
                hovered: cursor.is_some_and(|point| inside(rect, point)),
                ..UiButton::default()
            };
            let down = self.button_surface(rect, appearance);
            self.aligned_label(
                self.button_face(rect, down),
                label,
                true,
                appearance.label(),
            );
        }
        if box_inventory {
            let title = match station {
                CraftingStation::WoodenBox(_) => "木盒",
                CraftingStation::CeramicJar(_) => "陶罐",
                CraftingStation::GrainCabinet(_) => "储粮柜",
                CraftingStation::LargeGrainJar(_) => "带盖大陶罐",
                CraftingStation::WoodenCart(_) => "木车货箱",
                CraftingStation::KitchenDrawer(_) => "厨台抽屉",
                CraftingStation::ChefStorage(_, fixture) => fixture.label(),
                CraftingStation::CellarShelf(_) => "窖架",
                CraftingStation::SeedBag(_) => "种子袋  仅存种子",
                CraftingStation::MealBox(_) => "餐盒  最多四份",
                CraftingStation::GrainSack(_) => "粮袋  同种干料",
                CraftingStation::CottonBackpack(id) if player.backpack_equipped(id) => {
                    "棉布背包  已装备，包内减重一半"
                }
                CraftingStation::CottonBackpack(_) => "棉布背包  装备后减重",
                CraftingStation::Chest(_) => "石框储物箱",
                _ => "储物",
            };
            self.text(grid_x, y + 12.0 * s, title, [0.10, 0.10, 0.09, 1.0]);
            if let CraftingStation::CeramicJar(at) = station
                && let Some(progress) = player.jar_progress(at, game.tick())
            {
                let label = if progress >= 1.0 {
                    "腌制完成".to_owned()
                } else {
                    format!("腌制中 {:.0}%", 100.0 * progress)
                };
                self.text(
                    grid_x + 90.0 * s,
                    y + 12.0 * s,
                    &label,
                    [0.30, 0.19, 0.11, 1.0],
                );
            }
            if matches!(station, CraftingStation::WoodenCart(_)) {
                let rect = layout.cart_load_rect();
                let focused = cursor.is_some_and(|point| inside(rect, point));
                self.well(rect, s, focused);
                let [bx, by, _, _] = rect;
                self.text(
                    bx + 7.0 * s,
                    by + 3.0 * s,
                    "一键装车",
                    [0.94, 0.95, 0.96, 1.0],
                );
            }
        } else if let Some(kiln) = &kiln {
            let label = [0.10, 0.10, 0.09, 1.0];
            self.scale = s * 0.82;
            self.text(
                grid_x,
                y + 12.0 * s,
                if kiln.chamber_capacity.is_some() {
                    "大陶窑"
                } else {
                    "陶窑"
                },
                label,
            );
            let status = match (kiln.brick_kind, kiln.status, kiln.brick_hold_left) {
                (Some(_), "Heating", _) => format!(
                    "升温 {} / {}°C",
                    kiln.temperature,
                    kiln.target_temperature.unwrap_or_default()
                ),
                (Some(_), "Firing" | "High-temperature firing", Some(left)) => {
                    format!("保温剩余 {left} 秒")
                }
                (Some(_), "Batch cooling", _) => {
                    format!("冷却中 {}°C · 40°C 取件", kiln.temperature)
                }
                _ => kiln_phase_label(kiln.status).to_owned(),
            };
            self.text(grid_x, y + 29.0 * s, &status, label);
            for (i, name) in ["木炭", "引火物", "装料", "坩埚"].into_iter().enumerate() {
                if i == 3 && kiln.chamber_capacity.is_none() {
                    continue;
                }
                let [sx, sy, sw, sh] = layout.slot(station, InventorySlot::Container(i));
                self.text(
                    sx + (sw - self.text_width(name)) / 2.,
                    sy + sh + 3. * s,
                    name,
                    label,
                );
            }
            if let Some((loaded, cap)) = kiln.mold_load {
                self.text(
                    x + 155. * s,
                    y + 12. * s,
                    &format!("陶模 {loaded}/{cap} 副"),
                    label,
                );
            }
            if let Some((loaded, capacity)) = kiln.brick_load {
                self.text(
                    x + 155.0 * s,
                    y + 12.0 * s,
                    &format!(
                        "{} {loaded}/{capacity}",
                        kiln.brick_kind.map_or("砖坯", |kind| kind.label())
                    ),
                    label,
                );
            }
            if let Some((volume, natural)) = kiln.chamber_capacity {
                let draft = kiln.draft_capacity.map_or_else(
                    || format!("自然通风 {natural} 坯"),
                    |capacity| format!("当前供风 {capacity} 坯"),
                );
                self.text(
                    grid_x,
                    y + 104.0 * s,
                    &if kiln.mold_load.is_some() || kiln.contents[3].is_some() {
                        let sets = kiln.draft_capacity.unwrap_or(natural) / 4;
                        if kiln.contents[3].is_some() {
                            "每副四件　灌注需持续鼓风".to_owned()
                        } else {
                            format!("空模快烧容量 {sets} 副　每副四腔")
                        }
                    } else {
                        format!("窑室 {volume} 坯　{draft}")
                    },
                    label,
                );
            }
            let band = heat_band(f32::from(kiln.temperature));
            let heat_x = x + 303.0 * s;
            self.text(
                heat_x - self.text_width("温度") / 2.0,
                y + 12.0 * s,
                "温度",
                label,
            );
            let bands = [
                [0.37, 0.66, 0.85, 1.0],
                [0.45, 0.72, 0.85, 1.0],
                [0.50, 0.68, 0.54, 1.0],
                [0.76, 0.70, 0.42, 1.0],
                [0.80, 0.45, 0.24, 1.0],
                [0.74, 0.26, 0.18, 1.0],
            ];
            for (index, color) in bands.into_iter().enumerate() {
                self.rect(
                    heat_x - 13.0 * s,
                    y + (32.0 + (5 - index) as f32 * 8.0) * s,
                    26.0 * s,
                    6.0 * s,
                    if index <= band {
                        color
                    } else {
                        [0.29, 0.29, 0.27, 1.0]
                    },
                );
            }
            let temperature = HEAT_LABELS[band];
            self.text(
                heat_x - self.text_width(temperature) / 2.0,
                y + 86.0 * s,
                temperature,
                label,
            );
            self.kiln_page_button(&layout, false, cursor);
            if kiln.can_cancel_firing {
                let rect = layout.kiln_cancel_rect();
                let appearance = UiButton {
                    hovered: cursor.is_some_and(|point| inside(rect, point)),
                    ..UiButton::default()
                };
                let down = self.button_surface(rect, appearance);
                self.aligned_label(
                    self.button_face(rect, down),
                    "取消烧制",
                    true,
                    appearance.label(),
                );
            }
            self.scale = s;
            if let Some(progress) = kiln.progress {
                self.rect(
                    grid_x,
                    y + 120.0 * s,
                    245.0 * s,
                    4.0 * s,
                    [0.25, 0.27, 0.26, 1.0],
                );
                self.rect(grid_x, y + 120.0 * s, 245.0 * s * progress, 4.0 * s, ACTIVE);
            }
        } else if let Some(furnace) = furnace {
            let label = [0.10, 0.10, 0.09, 1.0];
            let smelting = player.smelting_rules();
            self.scale = s * 0.82;
            self.text(grid_x, y + 12.0 * s, "熔炉", label);
            let status = probe_status(furnace.condition(smelting));
            self.text(
                x + (width - 16.0) * s - self.text_width(status),
                y + 12.0 * s,
                status,
                label,
            );
            for (i, name) in ["原料", "燃料", "产物"].into_iter().enumerate() {
                let [left, top, width, _] = layout.slot(station, InventorySlot::Container(i));
                self.text(
                    left + (width - self.text_width(name)) * 0.5,
                    top - 16.0 * s,
                    name,
                    label,
                );
            }
            let seconds = f32::from(furnace.heat_left) * TICK_INTERVAL.as_secs_f32();
            self.text(
                grid_x,
                y + 101.0 * s,
                &format!("燃烧剩余 {seconds:.1} 秒"),
                label,
            );
            let progress = furnace.progress_fraction(smelting).unwrap_or(0.0);
            self.rect(
                grid_x,
                y + 120.0 * s,
                245.0 * s,
                4.0 * s,
                [0.25, 0.27, 0.26, 1.0],
            );
            self.rect(grid_x, y + 120.0 * s, 245.0 * s * progress, 4.0 * s, ACTIVE);
            self.scale = s;
        } else if station.edge() > 0 {
            let [result_x, result_y, _, result_h] = layout.slot(station, InventorySlot::Result);
            let grid_title = match station {
                CraftingStation::Player => Some("Crafting"),
                CraftingStation::Loom(_) => Some("木织机"),
                CraftingStation::WoodenPress(_, false) => Some("木榨"),
                CraftingStation::WoodenPress(_, true) => Some("木榨 · 已装滤布"),
                CraftingStation::WaterMill(_) => Some("水力石磨"),
                _ => None,
            };
            if let Some(title) = grid_title {
                let [craft_x, craft_y, _, _] = layout.slot(station, InventorySlot::Grid(0));
                self.text(craft_x, craft_y - 18.0 * s, title, [0.10, 0.10, 0.09, 1.0]);
            }
            let [input_x, _, input_w, _] =
                layout.slot(station, InventorySlot::Grid(station.edge() - 1));
            let input_edge = input_x + input_w;
            let arrow_y = result_y + result_h * 0.5;
            let arrow_center = (input_edge + result_x) * 0.5;
            let half_arrow = ((result_x - input_edge) * 0.5 - 2.0 * s).min(8.5 * s);
            let progress = bench.map_or(0.0, |job| {
                if job.remaining == 0 {
                    if job.output.is_some() { 1.0 } else { 0.0 }
                } else {
                    f32::from(job.elapsed) / f32::from(job.duration())
                }
            });
            self.crafting_arrow(
                [
                    arrow_center - half_arrow,
                    arrow_y,
                    arrow_center + half_arrow,
                ],
                progress,
            );
        }
        if let CraftingStation::BreedingTable(at) = station {
            let ink = [0.14, 0.14, 0.12, 1.0];
            let labels = ["亲本甲", "亲本乙"];
            for (index, label) in labels.into_iter().enumerate() {
                let [sx, sy, ..] = layout.slot(station, InventorySlot::Grid(index));
                self.text(sx, sy - 15.0 * s, label, ink);
            }
            let left = x + 15.0 * s;
            self.text(left, y + 15.0 * s, "试种记录", ink);
            if let Some(trials) = player.breeding_trials(at) {
                if trials.is_empty() {
                    self.text(left, y + 36.0 * s, "领出后代时生成试样", ink);
                }
                let planted = trials.iter().rev().filter(|trial| trial.planting.is_some());
                let pending = trials.iter().rev().filter(|trial| trial.planting.is_none());
                for (index, trial) in planted.chain(pending).take(2).enumerate() {
                    let line_y = y + (38.0 + index as f32 * 53.0) * s;
                    let species = crate::catalog_data::chinese_name(trial.offspring.crop.produce())
                        .unwrap_or(trial.offspring.crop.label());
                    self.text(
                        left,
                        line_y,
                        &format!("{species}　{:04X}", trial.offspring.identity() & 0xffff),
                        ink,
                    );
                    if let Some(planting) = trial.planting {
                        let [px, _, pz] = planting.at.0;
                        self.text(
                            left,
                            line_y + 13.0 * s,
                            &format!("播种 {px}, {pz}　湿 {}", planting.conditions.moisture),
                            ink,
                        );
                    } else {
                        self.text(left, line_y + 13.0 * s, "待播种", ink);
                    }
                    if let Some(harvest) = trial.harvest {
                        let fertilizer = harvest.conditions.fertilizer_dose.map_or_else(
                            || "肥未记".to_owned(),
                            |dose| format!("母液 {:.2}", f32::from(dose) / 100.0),
                        );
                        self.text(
                            left,
                            line_y + 26.0 * s,
                            &format!(
                                "收成 {}　湿 {}　{fertilizer}",
                                harvest.units, harvest.conditions.moisture
                            ),
                            ink,
                        );
                        let water = if harvest.conditions.irrigated {
                            "采收时有喷灌"
                        } else {
                            "采收时无喷灌"
                        };
                        self.text(left, line_y + 39.0 * s, water, ink);
                    } else if trial.planting.is_some() {
                        self.text(left, line_y + 26.0 * s, "待成熟采收", ink);
                    }
                }
            } else {
                self.text(left, y + 36.0 * s, "装入纸笔即可记录", ink);
            }
        }
        if PackLayout::shows_player(station) {
            let [equipment_x, preview_y, slot_width, _] =
                layout.slot(station, InventorySlot::Equipment(0));
            let preview_x = equipment_x + slot_width + PackLayout::PREVIEW_GAP as f32 * s;
            let [preview_width, preview_height] = if player_pack {
                [94.0 * s, 140.0 * s]
            } else {
                [PackLayout::PREVIEW_WIDTH as f32 * s, 122.0 * s]
            };
            self.soft_rect(
                [preview_x, preview_y, preview_width, preview_height],
                3.0 * s,
                [0.21, 0.21, 0.19, 1.0],
            );
            self.soft_rect(
                [
                    preview_x + s,
                    preview_y + s,
                    preview_width - 2.0 * s,
                    preview_height - 2.0 * s,
                ],
                2.0 * s,
                [0.008, 0.011, 0.014, 1.0],
            );
            let [cx, cy] = [
                preview_x + preview_width * 0.5,
                preview_y + preview_height * 0.5,
            ];
            let eye_y = cy - 32.0 * s;
            let look = cursor.map_or([0.18, 0.0], |pos| {
                [
                    ((pos.x as f32 - cx) / (115.0 * s)).atan(),
                    ((pos.y as f32 - eye_y) / (88.0 * s)).atan(),
                ]
            });
            let held = [player.inventory().slots()[selected], work.offhand()];
            let mut faces = crate::actor::preview(look, work.equipment(), held, skin);
            faces.retain(|face| face.normal.z > 0.0);
            let depth = |face: &crate::actor::Face| face.points.iter().map(|p| p.z).sum::<f32>();
            faces.sort_by(|a, b| depth(a).total_cmp(&depth(b)));
            for face in faces {
                self.model_face(
                    face.points
                        .map(|p| [cx + p.x * 51.0 * s, cy - p.y * 51.0 * s]),
                    face.uv,
                    face.color(1.0, hurt),
                    face.tile,
                    [1.0; 2],
                );
            }
        }
        let bench_preview = work.bench_preview(station);
        let (result, ghost_result) = if let Some(job) = bench {
            match job.output {
                Some(stack) => (Some(stack), false),
                None => (job.planned_result(), true),
            }
        } else {
            let result = work.result(station);
            (result, result.is_some() && bench_preview.is_some())
        };
        let order_x = if matches!(
            station,
            CraftingStation::Table(_)
                | CraftingStation::AdvancedTable(_)
                | CraftingStation::Kitchen(_)
        ) {
            layout.slot(station, InventorySlot::Grid(0))[0]
        } else {
            x + 193.0 * s
        };
        let baseline = y + 138.0 * s;
        let text_color = [0.10, 0.10, 0.09, 1.0];
        if let Some(job) = bench {
            let caption = format!("{}/{} done", job.completed, job.completed + job.remaining);
            self.text(order_x, baseline, &caption, text_color);
            if job.remaining != 0 {
                self.text(order_x + 64.0 * s, baseline, "RMB cancel", text_color);
            }
        } else if let Some((batches, ticks)) = bench_preview {
            let seconds = f32::from(ticks) / 20.0;
            let count = result.map_or(0, |stack| stack.count);
            let caption = format!("{count} in {seconds:.0}s   Shift: ×{batches}");
            self.text(order_x, baseline, &caption, text_color);
        }
        if matches!(station, CraftingStation::TimberMachine(_)) && bench.is_none() {
            for (index, (item, label)) in TIMBER_MODES.into_iter().enumerate() {
                let rect = layout.timber_mode_rect(index);
                let appearance = UiButton {
                    hovered: cursor.is_some_and(|point| inside(rect, point)),
                    selected: item == work.timber_output(),
                    ..UiButton::default()
                };
                let down = self.button_surface(rect, appearance);
                self.aligned_label(
                    self.button_face(rect, down),
                    label,
                    true,
                    appearance.label(),
                );
            }
        }
        let visible_slot = |slot: &InventorySlot| {
            *slot != InventorySlot::Container(3)
                || kiln.as_ref().is_none_or(|k| k.chamber_capacity.is_some())
        };
        let hovered_slot = cursor
            .and_then(|pos| layout.slot_at(station, pos))
            .filter(visible_slot);
        let highlight = hovered_slot.map(|slot| layout.slot(station, slot));
        for slot in PackLayout::slots(station).filter(visible_slot) {
            self.well(
                layout.slot_hit_rect(station, slot),
                2.0 * s,
                slot == InventorySlot::Result && result.is_some(),
            );
        }
        if let Some(rect) = highlight {
            self.slot_hover_back(rect);
        }
        let mut hover = None;
        let icon_size = ItemIconSize::GuiSlot;
        for slot in PackLayout::slots(station).filter(visible_slot) {
            let rect = layout.slot(station, slot);
            let preview = drag.and_then(|drag| drag.slots.iter().find(|&&(at, _, _)| at == slot));
            let stack = if let Some(&(_, stack, _)) = preview {
                self.rect(rect[0], rect[1], rect[2], rect[3], [0.28, 0.59, 0.94, 0.32]);
                Some(stack)
            } else {
                match slot {
                    InventorySlot::Bag(i) => player.inventory().slots()[i],
                    InventorySlot::Grid(i) => {
                        bench.map_or_else(|| work.grid()[i], |job| job.grid_stack(i))
                    }
                    InventorySlot::Container(_) => player.pack_stack_at(station, slot),
                    InventorySlot::Equipment(i) => work.equipment()[i],
                    InventorySlot::Offhand => work.offhand(),
                    InventorySlot::Backpack => work.backpack(),
                    InventorySlot::Result => result,
                }
            };
            if let Some(stack) = stack {
                let start = self.vertices.len();
                self.stack_with_size(rect, stack, icon_size, None);
                if slot == InventorySlot::Result && ghost_result {
                    for vertex in &mut self.vertices[start..] {
                        vertex.color[3] *= 0.42;
                    }
                }
                if let Some(&(_, _, added)) = preview {
                    let badge = format!("+{added}");
                    self.scale = s * 0.72;
                    let width = self.text_width(&badge);
                    self.rect(
                        rect[0],
                        rect[1],
                        width + 3.0 * s,
                        9.0 * s,
                        [0.014, 0.030, 0.062, 0.95],
                    );
                    self.text(rect[0] + s, rect[1] + s, &badge, ACTIVE);
                    self.scale = s;
                }
                if hovered_slot == Some(slot) {
                    hover = Some((stack, slot));
                }
            } else if let InventorySlot::Container(i) = slot
                && let CraftingStation::KitchenDrawer(at)
                | CraftingStation::ChefStorage(at, engine_core::kitchen::Fixture::Drawer) =
                    station
                && let Some(part) = player.drawer_portion(at, i)
            {
                chef::drawer_portion(self, rect, part);
                if hovered_slot == Some(slot) {
                    let label = format!(
                        "{}   鲜度 {}%",
                        part.state.label(),
                        100u8.saturating_sub(part.spoilage)
                    );
                    self.text(
                        grid_x + 112. * s,
                        y + 12. * s,
                        &label,
                        [0.10, 0.26, 0.20, 1.],
                    );
                }
            } else {
                self.slot_hint(rect, slot, icon_size);
            }
        }
        if let Some(rect) = highlight {
            self.slot_hover_front(rect);
        }
        if let Some(pos) = cursor {
            let [cx, cy] = [pos.x as f32, pos.y as f32];
            if let Some(drag) = drag {
                if let Some(stack) = drag.cursor {
                    self.stack([cx - 10.0 * s, cy - 12.0 * s, 28.0 * s, 28.0 * s], stack);
                }
                let label = format!(
                    "已选 {} 格   剩余 {}",
                    drag.slots.len(),
                    drag.cursor.map_or(0, |stack| stack.count)
                );
                let width = self.text_width(&label) + 10.0 * s;
                let left = (cx + 13.0 * s).min(self.size[0] - width);
                let top = (cy + 20.0 * s).min(self.size[1] - 15.0 * s);
                self.rect(left, top, width, 15.0 * s, [0.021, 0.031, 0.053, 0.98]);
                self.text(left + 5.0 * s, top + 3.0 * s, &label, TEXT);
            } else if let Some(stack) = work.cursor() {
                self.stack([cx - 10.0 * s, cy - 12.0 * s, 28.0 * s, 28.0 * s], stack);
            }
        }
        self.scale = old_scale;
        hover
            .filter(|_| drag.is_none() && work.cursor().is_none())
            .map(|(stack, slot)| (stack, slot, s))
    }

    fn stack_tooltip(
        &mut self,
        player: &engine_core::Survival,
        stack: Stack,
        pos: PhysicalPosition<f64>,
        details: bool,
        s: f32,
        location: (CraftingStation, InventorySlot),
    ) {
        let (cx, cy) = (pos.x as f32, pos.y as f32);
        let old_scale = self.scale;
        let lines = item_tooltip(player, stack, details, location.0, location.1);
        let width = lines
            .iter()
            .map(|line| {
                self.scale = s * line.size;
                self.text_width(&line.text)
            })
            .fold(0.0, f32::max)
            + 10.0 * s;
        let height = (8.0 + 11.0 * lines.iter().map(|line| line.size).sum::<f32>()) * s;
        let x = if cx + width + 17.0 * s <= self.size[0] {
            cx + 16.0 * s
        } else {
            (cx - width - 16.0 * s).max(s)
        };
        let y = if cy + height + 12.0 * s <= self.size[1] {
            cy + 11.0 * s
        } else {
            (cy - height - 11.0 * s).max(s)
        };
        self.soft_rect([x, y, width, height], 2.0 * s, [0.17, 0.30, 0.26, 1.0]);
        self.soft_rect(
            [x + s, y + s, width - 2.0 * s, height - 2.0 * s],
            s,
            [0.021, 0.031, 0.035, 0.98],
        );
        let mut top = y + 5.0 * s;
        for line in lines {
            self.scale = s * line.size;
            if !line.text.is_empty() {
                self.text(x + 5.0 * s, top, &line.text, line.color);
            }
            top += 11.0 * self.scale;
        }
        self.scale = old_scale;
    }
}

const REST_OPTIONS: [engine_core::SleepHours; 3] = [
    engine_core::SleepHours::Two,
    engine_core::SleepHours::Four,
    engine_core::SleepHours::Six,
];

const REST_PANEL_HEIGHT: f32 = 208.0;

fn rest_layout((width, height): (u32, u32)) -> ([f32; 2], f32, f32) {
    let (width, height) = (width as f32, height as f32);
    let top = (height * 0.24).max(9.0);
    let scale = overlay_scale(width).min((height - top - 8.0) / REST_PANEL_HEIGHT);
    let panel_width = (260.0 * scale).min(width - 24.0);
    ([(width - panel_width) * 0.5, top], panel_width, scale)
}

fn rest_rows(size: (u32, u32)) -> [[f32; 4]; 3] {
    let ([x, y], width, s) = rest_layout(size);
    std::array::from_fn(|i| {
        [
            x + 13.0 * s,
            y + (36.0 + i as f32 * 45.0) * s,
            width - 26.0 * s,
            42.0 * s,
        ]
    })
}

pub fn rest_option(
    size: (u32, u32),
    cursor: PhysicalPosition<f64>,
) -> Option<engine_core::SleepHours> {
    rest_rows(size)
        .into_iter()
        .zip(REST_OPTIONS)
        .find_map(|([x, y, w, h], hours)| {
            let inside =
                (x..x + w).contains(&(cursor.x as f32)) && (y..y + h).contains(&(cursor.y as f32));
            inside.then_some(hours)
        })
}

fn rest_footer(size: (u32, u32)) -> [f32; 4] {
    let ([x, y], width, s) = rest_layout(size);
    [x + width - 95.0 * s, y + 176.0 * s, 82.0 * s, 20.0 * s]
}

pub fn rest_footer_at(size: (u32, u32), cursor: PhysicalPosition<f64>) -> bool {
    inside(rest_footer(size), cursor)
}

pub fn rest_panel(
    size: (u32, u32),
    game: &Game,
    menu: bool,
    pending: Duration,
    cursor: Option<PhysicalPosition<f64>>,
) -> Vec<HudVertex> {
    let sleep = game.survival().and_then(|mode| mode.sleep_session());
    if !menu && sleep.is_none() {
        return Vec::new();
    }
    let (width, height) = (size.0 as f32, size.1 as f32);
    let ([x, y], panel_width, scale) = rest_layout(size);
    let mut canvas = Canvas {
        size: [width, height],
        vertices: Vec::new(),
        scale,
    };
    let left = x + 13.0 * scale;
    let clock = |tick| {
        let minutes = (tick % engine_core::WORLD_DAY_TICKS) * 1440 / engine_core::WORLD_DAY_TICKS;
        let hour = (minutes / 60 + 12) % 24;
        format!("{hour:02}:{:02}", minutes % 60)
    };
    let shade = if sleep.is_some() {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        [0.012, 0.02, 0.04, 0.56]
    };
    canvas.rect(0.0, 0.0, width, height, shade);
    canvas.guide_panel(
        [x, y, panel_width, REST_PANEL_HEIGHT * scale],
        guide_theme::PANEL,
        chrome::PANEL_GRAIN,
    );
    if let Some(sleep) = sleep {
        canvas.text(left, y + 13.0 * scale, "睡眠中", ACTIVE);
        canvas.text(
            left,
            y + 34.0 * scale,
            &format!(
                "当前 {}   预计起床 {}",
                clock(game.tick()),
                clock(sleep.wake_at)
            ),
            TEXT,
        );
        let elapsed = sleep.elapsed_real_time(game.tick()).saturating_add(pending);
        let progress =
            (elapsed.as_secs_f32() / engine_core::SLEEP_REAL_TIME.as_secs_f32()).min(1.0);
        canvas.recess(
            [
                left,
                y + 55.0 * scale,
                panel_width - 26.0 * scale,
                6.0 * scale,
            ],
            false,
        );
        canvas.rect(
            left + scale,
            y + 56.0 * scale,
            (panel_width - 28.0 * scale) * progress,
            4.0 * scale,
            ACTIVE,
        );
        let awake = game
            .survival()
            .map_or(0.0, engine_core::Survival::awake_hours);
        canvas.text(
            left,
            y + 73.0 * scale,
            &format!("剩余疲劳 {:.1} 小时", awake),
            MUTED,
        );
    } else {
        canvas.text(left, y + 13.0 * scale, "草床休息 · 世界已暂停", ACTIVE);
        let hovered = cursor.and_then(|cursor| rest_option(size, cursor));
        for (([x, y, w, h], hours), label) in rest_rows(size).into_iter().zip(REST_OPTIONS).zip([
            "1  睡 2 小时",
            "2  睡 4 小时",
            "3  睡 6 小时",
        ]) {
            let wake = game.tick().saturating_add(hours.ticks());
            let down = canvas.button_surface(
                [x, y, w, h],
                UiButton {
                    hovered: hovered == Some(hours),
                    ..UiButton::default()
                },
            );
            let y = y + down;
            canvas.text(
                x + 6.0 * scale,
                y + 4.0 * scale,
                &format!("{label}   {} 起床", clock(wake)),
                TEXT,
            );
            let relieved = game
                .survival()
                .map_or(0.0, |mode| mode.sleep_recovery(hours));
            canvas.text(
                x + 6.0 * scale,
                y + 16.0 * scale,
                &format!("预计消除 {:.1} 小时疲劳", relieved),
                MUTED,
            );
            let benefit = match hours {
                engine_core::SleepHours::Two => "缓解初步疲劳",
                engine_core::SleepHours::Four => "清除重度疲劳",
                engine_core::SleepHours::Six => "休息充分：6 小时内挖掘耗时 −10%",
            };
            canvas.text(
                x + 6.0 * scale,
                y + 28.0 * scale,
                benefit,
                if hours == engine_core::SleepHours::Six {
                    ACTIVE
                } else {
                    MUTED
                },
            );
        }
    }
    let [x, y, w, h] = rest_footer(size);
    let active = cursor.is_some_and(|cursor| rest_footer_at(size, cursor));
    let down = canvas.button_surface(
        [x, y, w, h],
        UiButton {
            tone: if sleep.is_some() {
                Tone::Primary
            } else {
                Tone::Secondary
            },
            hovered: active,
            ..UiButton::default()
        },
    );
    canvas.text(
        x + 8.0 * scale,
        y + 4.0 * scale + down,
        if sleep.is_some() {
            "立即起床"
        } else {
            "退出"
        },
        TEXT,
    );
    canvas.vertices
}

fn t0_status_guide(
    canvas: &mut Canvas,
    survival: &engine_core::Survival,
    tick: u64,
    weather: Weather,
    statuses: &[ActiveStatus],
    top: f32,
) {
    let scale = canvas.scale;
    let width = (184.0 * scale).min(canvas.size[0] - 24.0);
    let [x, y] = [12.0, top];
    let left = x + 8.0 * scale;
    canvas.rect(x, y, width, 140.0 * scale, [0.014, 0.024, 0.032, 0.43]);
    canvas.text(left, y + 10.0 * scale, "世界与体感", ACTIVE);
    let (day, clock) = world_clock(tick);
    let season = season_name(weather.season.unwrap_or_else(|| Season::at(tick)));
    let sky = match weather.kind {
        WeatherKind::Clear => "晴",
        WeatherKind::Overcast => "多云",
        WeatherKind::Rain if weather.thunder => "雷雨",
        WeatherKind::Rain => "下雨",
        WeatherKind::Snow => "下雪",
    };
    let ambient = survival
        .ambient_temperature()
        .map(|value| heat_label(f32::from(value)))
        .unwrap_or("感知中");
    let felt = survival
        .felt_temperature()
        .map(heat_label)
        .unwrap_or("感知中");
    let conditions: Vec<_> = statuses
        .iter()
        .filter_map(|status| {
            matches!(
                status.kind,
                StatusKind::Wet | StatusKind::Chilled | StatusKind::Warm | StatusKind::ColdIllness
            )
            .then(|| status_info::info(status.kind).name)
        })
        .collect();
    let climate_status = if conditions.is_empty() {
        "平稳".to_owned()
    } else {
        conditions.join("  ")
    };
    for (index, (label, color)) in [
        (format!("第 {day} 天  {clock}  {season}"), TEXT),
        (format!("天气  {sky}"), TEXT),
        (format!("环境温度  {ambient}"), TEXT),
        (
            format!(
                "空气湿度  {}",
                survival.air_humidity().map_or("感知中", |air| air.label())
            ),
            TEXT,
        ),
        (format!("个人体感  {felt}"), TEXT),
        (format!("状态  {climate_status}"), MUTED),
    ]
    .into_iter()
    .enumerate()
    {
        canvas.catalog_text(
            [
                left,
                y + (29.0 + index as f32 * 18.0) * scale,
                width - 20.0 * scale,
                15.0 * scale,
            ],
            &label,
            color,
        );
    }
}

pub fn compose(
    (width, height): (u32, u32),
    game: &Game,
    weather: Weather,
    hit: Option<RayHit>,
    probe_details: bool,
    slot: usize,
    hotbar_position: f32,
    hotbar_pickups: [Option<(HotbarPickup, f32)>; 9],
    climate_panel: bool,
    notice: &str,
    runtime_lab: bool,
    debug: Option<DebugView>,
    return_to_launcher: bool,
    inventory: Option<(
        CraftingStation,
        Option<PhysicalPosition<f64>>,
        crate::materials::PlayerSkin,
        bool,
        bool,
        research::Navigation,
    )>,
    catalog: (&Catalog, bool),
    lookup: &lookup::Lookup,
    controls: crate::bindings::Bindings,
    drag: Option<&engine_core::DragPreview>,
    mining: Option<MiningProgress>,
    damage_trail: f32,
    hurt: f32,
    submerged: bool,
) -> Vec<HudVertex> {
    let [width, height] = [width as f32, height as f32];
    let scale = overlay_scale(width);
    let mut canvas = Canvas {
        size: [width, height],
        vertices: Vec::new(),
        scale,
    };
    let Some(survival) = game.survival() else {
        if return_to_launcher {
            canvas.worlds_button();
        }
        return canvas.vertices;
    };
    let statuses: Vec<_> = if survival.is_alive() {
        survival.active_statuses(game.tick()).collect()
    } else {
        Vec::new()
    };
    if survival.health() < 20.0 {
        canvas.quad(
            [0.0, 0.0, width, height],
            wound_vignette(survival.health()),
            VIGNETTE_TILE,
        );
    }
    if let Some((station, cursor, skin, details, station_help, research_navigation)) = inventory
        && survival.is_alive()
    {
        if let CraftingStation::BreedingTable(desk) = station
            && survival.research_enabled()
        {
            research::Book::new(
                (width as u32, height as u32),
                survival,
                desk,
                game.tick(),
                research_navigation,
                station_help,
            )
            .draw(&mut canvas, cursor, controls, notice);
            return canvas.vertices;
        }
        if station_help
            && let CraftingStation::Kiln(at) = station
            && let Some(kiln) = survival.kiln_at(at, game.world())
        {
            canvas.kiln_help_page(station, &kiln, cursor);
            return canvas.vertices;
        }
        let lookup_place = catalog_placement((width as u32, height as u32));
        let lookup_cursor = cursor.filter(|&point| {
            lookup
                .panel(lookup_place)
                .is_some_and(|panel| catalog::contains(panel, point))
        });
        let player_pack = station == CraftingStation::Player;
        let catalog_open = has_catalog(station);
        let sidebar_cursor = cursor.filter(|&pos| catalog_open && lookup_place.contains(pos));
        let tooltip = canvas.pack(
            game,
            station,
            slot,
            cursor.filter(|_| sidebar_cursor.is_none() && lookup_cursor.is_none()),
            hurt,
            skin,
            drag,
        );
        if catalog_open {
            let (state, authorized) = catalog;
            canvas.catalog(state, authorized, cursor);
        }
        lookup::draw(&mut canvas, lookup, lookup_place, station, lookup_cursor);
        if player_pack && let Some(band) = pack_status_band([width, height]) {
            canvas.scale = lookup_place.scale;
            canvas.player_statuses(
                &statuses,
                survival,
                band,
                cursor.filter(|_| sidebar_cursor.is_none() && lookup_cursor.is_none()),
            );
        }
        // Draw the hovered stack above both sidebars and the status strip.
        if let Some((pos, (stack, slot, s))) = cursor.zip(tooltip) {
            canvas.stack_tooltip(survival, stack, pos, details, s, (station, slot));
        }
        if let Some((pos, stack)) = sidebar_cursor
            .or(lookup_cursor)
            .zip(survival.crafting().cursor())
        {
            let s = if catalog_open {
                lookup_place.scale * 0.5
            } else {
                lookup_place.scale
            };
            canvas.scale = s;
            canvas.stack(
                [
                    pos.x as f32 - 10.0 * s,
                    pos.y as f32 - 12.0 * s,
                    28.0 * s,
                    28.0 * s,
                ],
                stack,
            );
        }
        return canvas.vertices;
    }
    if let Some(view) = debug {
        canvas.debug_panel(game, view);
    }
    if return_to_launcher {
        canvas.worlds_button();
    }
    let lab_controls = runtime_lab && debug.is_some();
    if lab_controls {
        canvas.runtime_lab(survival.smelter_module());
    }
    if survival.is_alive()
        && let Some((mut probe, mining)) = Probe::read_wooden_cart(game, probe_details)
            .or_else(|| Probe::read_animal(game, probe_details))
            .or_else(|| {
                hit.and_then(|target| Probe::read(game, target, probe_details))
                    .map(|probe| (probe, mining))
            })
    {
        if let std::borrow::Cow::Owned(status) = controls.world_prompt(&probe.status) {
            probe.status = status;
        }
        canvas.probe(probe, debug.is_some() || return_to_launcher, mining);
    }

    let hotbar_scale = inventory_gui_scale([width, height]);
    let [left, right, column] = vital_columns([width, height], hotbar_scale);
    let y = vitals_anchor(height, hotbar_scale);
    let status_visible = !statuses.is_empty();
    let status_lift = STATUS_LIFT * scale * f32::from(status_visible);
    canvas.player_statuses(
        &statuses,
        survival,
        world_status_band([width, height], scale),
        None,
    );
    if survival.is_alive() {
        let mut row = 0.;
        for effect in engine_core::kitchen::Benefit::ALL {
            let seconds = survival.meal_seconds(effect);
            if seconds == 0 {
                continue;
            }
            let text = format!("{}  {}:{:02}", effect.label(), seconds / 60, seconds % 60);
            let w = canvas.text_width(&text) + 16. * scale;
            let top = y - (58. + row * 19.) * scale;
            let x = width - w - 10. * scale;
            canvas.rect(x, top, w, 17. * scale, [0.025, 0.067, 0.060, 0.87]);
            canvas.rect(x, top, 2. * scale, 17. * scale, [0.86, 0.62, 0.21, 1.]);
            canvas.text(
                x + 7. * scale,
                top + 3. * scale,
                &text,
                [1., 0.90, 0.64, 1.],
            );
            row += 1.;
        }
    }
    let load = survival.carry_load();
    let overload = (load.over_limit() && survival.is_alive()).then(|| {
        format!(
            "负重 {}　至少卸下 {} 点才能移动",
            load.points(),
            load.points() - engine_core::CarryLoad::LIMIT
        )
    });
    let notice = overload.as_deref().unwrap_or(notice);
    let scythe_mode_changed = matches!(notice, "留茬收割" | "连秆打捆");
    if (debug.is_some() || overload.is_some() || scythe_mode_changed)
        && !notice.is_empty()
        && survival.is_alive()
    {
        let text_width = canvas.text_width(notice).min(width - 32.0);
        let left = (width - text_width) / 2.0;
        canvas.rect(
            left - 5.0 * scale,
            y - NOTICE_TOP * scale - status_lift,
            text_width + 10.0 * scale,
            13.0 * scale,
            PANEL,
        );
        canvas.text(
            left,
            y - (NOTICE_TOP - 2.0) * scale - status_lift,
            notice,
            TEXT,
        );
    }
    let upper = y - VITAL_TOP * scale;
    let lower = y - VITAL_BOTTOM * scale;
    let meter_height = VITAL_HEIGHT * scale;

    let nutrition = survival.condition();
    let track = canvas.vital_bar(
        [left, upper, column, meter_height],
        VitalIcon::Condition,
        nutrition,
        [0.56, 0.93, 0.54, 1.0],
    );
    canvas.meter_fill(track, nutrition / 20.0, [0.24, 0.55, 0.27, 1.0]);

    let water = f32::from(survival.hydration());
    let track = canvas.vital_bar(
        [right, upper, column, meter_height],
        VitalIcon::Hydration,
        water,
        [0.46, 0.82, 1.0, 1.0],
    );
    canvas.meter_fill(track, water / 20.0, [0.16, 0.49, 0.74, 1.0]);

    let health = survival.health();
    let track = canvas.vital_bar(
        [left, lower, column, meter_height],
        VitalIcon::Health,
        health,
        [1.0, 0.60, 0.66, 1.0],
    );
    canvas.meter_fill(track, damage_trail / 20.0, [0.93, 0.58, 0.40, 1.0]);
    canvas.meter_fill(track, health / 20.0, [0.77, 0.19, 0.30, 1.0]);

    let food = survival.food();
    let track = canvas.vital_bar(
        [right, lower, column, meter_height],
        VitalIcon::Food,
        food,
        [1.0, 0.79, 0.50, 1.0],
    );
    canvas.meter_fill(track, food / 20.0, [0.78, 0.39, 0.15, 1.0]);
    canvas.meter_fill(track, survival.saturation() / 20.0, [1.0, 0.83, 0.51, 0.43]);

    if submerged || survival.air() < 300 {
        let seconds = f32::from(survival.air()) * TICK_INTERVAL.as_secs_f32();
        let air = canvas.labeled_track(
            [
                left,
                y - AUX_METER_TOP * scale,
                column,
                AUX_METER_HEIGHT * scale,
            ],
            &format!("{seconds:.1}s"),
            TEXT,
        );
        let tint = if survival.air() < 60 {
            [1.0, 0.49, 0.27, 1.0]
        } else {
            [0.20, 0.68, 1.0, 1.0]
        };
        canvas.meter_fill(air, f32::from(survival.air()) / 300.0, tint);
    }
    if survival.burning() {
        canvas.text(
            right,
            y - AUX_METER_TOP * scale,
            "Burning",
            [1.0, 0.48, 0.25, 1.0],
        );
    }
    canvas.hotbar(
        &survival.inventory().slots()[..9],
        hotbar_position,
        hotbar_scale,
        hotbar_pickups,
    );
    if let Some(stack) = survival.inventory().slots()[slot] {
        let label = chinese_stack_name(stack).unwrap_or_else(|| stack.label());
        let text_width = canvas.text_width(&label);
        let left = (width - text_width) / 2.0;
        let top = y - HELD_LABEL_TOP * scale;
        canvas.rect(
            left - 5.0 * scale,
            top,
            text_width + 10.0 * scale,
            HELD_LABEL_HEIGHT * scale,
            PANEL,
        );
        canvas.text(left, top + scale, &label, TEXT);
    }
    if lab_controls {
        let [x, y] = world_actions_origin([width, height], scale, status_visible);
        for (index, &(_, label)) in WORLD_ACTIONS.iter().enumerate() {
            let x = x + index as f32 * 79.0 * scale;
            canvas.rect(x, y, 77.0 * scale, 14.0 * scale, PANEL);
            canvas.text(x + 8.0 * scale, y + 3.0 * scale, label, TEXT);
        }
    }

    if climate_panel && game.is_stone_age() && debug.is_none() {
        let top = if return_to_launcher {
            32.0 * scale
        } else {
            12.0
        };
        t0_status_guide(&mut canvas, survival, game.tick(), weather, &statuses, top);
    }

    if !survival.is_alive() {
        let [x, y] = respawn_panel(canvas.size, scale);
        canvas.rect(x, y, 184.0 * scale, 55.0 * scale, PANEL);
        canvas.text(x + 14.0 * scale, y + 12.0 * scale, "Player down", ACTIVE);
        canvas.rect(
            x + 14.0 * scale,
            y + 27.0 * scale,
            156.0 * scale,
            19.0 * scale,
            [0.16, 0.21, 0.23, 1.0],
        );
        canvas.text(x + 21.0 * scale, y + 32.0 * scale, "Respawn", TEXT);
    }
    canvas.vertices
}

#[cfg(test)]
mod icon_tests {
    use super::*;
    use engine_core::content::{FURNACE, STONE};

    fn canvas() -> Canvas {
        Canvas {
            size: [480.0, 300.0],
            vertices: Vec::new(),
            scale: 2.0,
        }
    }

    #[test]
    fn probe_appends_a_single_blue_row_without_moving_the_icon_or_title() {
        let render = |mining| {
            let mut canvas = canvas();
            canvas.probe(
                Probe {
                    state: STONE,
                    name: "Stone".into(),
                    status: String::new(),
                    icon_tile: None,
                    progress: Vec::new(),
                    slots: Vec::new(),
                },
                false,
                mining,
            );
            canvas.vertices
        };
        let idle = render(None);
        let working = render(Some(MiningProgress {
            fraction: 0.4,
            blocked: false,
        }));
        let finished = render(Some(MiningProgress {
            fraction: 1.0,
            blocked: false,
        }));
        let blocked = render(Some(MiningProgress {
            fraction: 0.0,
            blocked: true,
        }));
        assert!(blocked.iter().any(|vertex| vertex.color == MINING_RED));
        assert!(!blocked.iter().any(|vertex| vertex.color == MINING_BLUE));
        assert!(!idle.iter().any(|vertex| vertex.color == MINING_BLUE));
        assert_eq!(working.len(), idle.len() + 12);
        let fill_width = |vertices: &[HudVertex]| {
            let fill = &vertices[vertices.len() - 6..];
            assert!(fill.iter().all(|vertex| vertex.color == MINING_BLUE));
            [
                fill[0].position[0],
                fill[1].position[0] - fill[0].position[0],
            ]
        };
        let [left, partial] = fill_width(&working);
        let [full_left, full] = fill_width(&finished);
        assert_eq!(left, full_left);
        assert!((partial - full * 0.4).abs() < 0.0001);
        let icon_and_text = idle.iter().filter(|v| v.tile != u32::MAX);
        assert!(
            icon_and_text
                .zip(working.iter().filter(|v| v.tile != u32::MAX))
                .all(|(a, b)| a.position == b.position && a.tile == b.tile)
        );
    }

    #[test]
    fn animal_probe_keeps_compact_status_and_expands_aimed_livestock_details() {
        use engine_core::{AIR, BlockPosition, SECTION_BLOCKS, WORLD_DAY_TICKS, content::DIRT};

        let mut fixture = Game::stone_age_world(1122).snapshot();
        fixture.stream = None;
        fixture.sections.clear();
        let mut cells = vec![AIR; SECTION_BLOCKS];
        for x in 0..16 {
            for z in 0..16 {
                cells[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
            }
        }
        let behind = BlockPosition([6, 1, 4]);
        cells[behind.split().1.offset()] = STONE;
        fixture.sections.insert(behind.split().0, cells);
        fixture.player.feet = [6.5, 1.0, 7.5];
        fixture.player.yaw = 0.0;
        fixture.player.pitch = -0.41;
        let mut survival = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
        survival["wildlife"]["animals"] = serde_json::json!([{
            "id": 1, "kind": "cow", "position": [6, 1, 5], "home": [6, 1, 5],
            "direction": 0, "age": WORLD_DAY_TICKS, "health": 3, "product_at": 0,
            "fed_at": null, "domesticated": true, "breed_after": 1400, "roam_after": 10000,
        }]);
        survival["wildlife"]["sequence"] = serde_json::json!(1);
        survival["vitals"]["spawn"] = serde_json::json!([6, 1, 7]);
        fixture.survival = Some(serde_json::from_value(survival).unwrap());
        let game = Game::restore(fixture).unwrap();

        assert_eq!(game.aim().unwrap().block, behind);
        let (compact, progress) = Probe::read_animal(&game, false).unwrap();
        let (expanded, _) = Probe::read_animal(&game, true).unwrap();
        assert!(progress.is_none());
        assert_eq!(compact.name, "牛");
        assert_eq!(compact.status, "已驯养  成体");
        assert_eq!(expanded.name, compact.name);
        assert_eq!(
            expanded.status,
            "已驯养  成体\n等待闭合圈舍\n繁殖冷却 1 分 10 秒"
        );
        assert!(expanded.slots.is_empty());
        assert!(expanded.progress.is_empty());
    }

    #[test]
    fn probe_shows_furnace_slots_and_keeps_empty_output_blank() {
        let mut snapshot = Game::runtime_lab().snapshot();
        let furnace = engine_core::BlockPosition([5, 1, 5]);
        let target = |block| RayHit {
            block,
            face: [0, 0, 1],
            selection: [[0.0; 3], [1.0; 3]],
        };
        let running = Game::runtime_lab();
        let probe = Probe::read(&running, target(furnace), true).unwrap();
        assert_eq!(probe.name, "熔炉");
        let compact = Probe::read(&running, target(furnace), false).unwrap();
        assert_eq!(compact.name, probe.name);
        assert!(
            compact.slots.is_empty() && compact.status.is_empty() && compact.progress.is_empty()
        );
        assert!(probe.status.contains("加工中"));
        assert_eq!(probe.slots.len(), 3);
        assert_eq!(probe.slots[0].0.unwrap().item, Item::IronOre);
        assert_eq!(probe.slots[1].0.unwrap().item, Item::Coal);
        assert!(probe.slots[2].0.is_none());
        assert!(!probe.status.contains("产物"));

        snapshot.player.crouched = true;
        let mut viewing = Game::restore(snapshot).unwrap();
        viewing.step(
            engine_core::Motion {
                sneak: true,
                ..Default::default()
            },
            &[],
        );
        let probe = Probe::read(&viewing, target(furnace), true).unwrap();
        assert!(probe.progress[0] > 0.0);
        assert_eq!(probe.slots[0].0.unwrap().item, Item::IronOre);
        assert_eq!(probe.slots[1].0.unwrap().item, Item::Coal);
        assert_eq!(
            Probe::read(
                &viewing,
                target(engine_core::BlockPosition([0, 0, 0])),
                false
            )
            .unwrap()
            .name,
            "石头"
        );
        assert!(
            Probe::read(
                &viewing,
                target(engine_core::BlockPosition([0, 1, 0])),
                false
            )
            .is_none()
        );
    }

    #[test]
    fn chest_grid_shares_slot_borders_but_keeps_inventory_groups_separate() {
        let size = (976, 730);
        let station = CraftingStation::Chest(engine_core::BlockPosition([0; 3]));
        let layout = PackLayout::new([976.0, 730.0], station);
        let [x, y, w, h] = layout.slot_hit_rect(station, InventorySlot::Container(0));
        let seam = layout.slot_hit_rect(station, InventorySlot::Container(1))[0];
        assert_eq!(x + w, seam);
        assert_eq!(
            pack_slot_at(
                size,
                station,
                PhysicalPosition::new(f64::from(seam), f64::from(y + h * 0.5))
            ),
            Some(InventorySlot::Container(1))
        );

        for (above, below) in [
            (InventorySlot::Container(27), InventorySlot::Bag(9)),
            (InventorySlot::Bag(27), InventorySlot::Bag(0)),
        ] {
            let [x, y, w, h] = layout.slot_hit_rect(station, above);
            let next_top = layout.slot_hit_rect(station, below)[1];
            let cursor =
                PhysicalPosition::new(f64::from(x + w * 0.5), f64::from((y + h + next_top) * 0.5));
            assert_eq!(pack_slot_at(size, station, cursor), None);
        }
    }

    #[test]
    fn quick_sweep_crosses_intermediate_storage_slots_in_pointer_order() {
        let size = (1280, 720);
        let station = CraftingStation::WoodenBox(engine_core::BlockPosition([0, 0, 0]));
        let layout = PackLayout::new([1280.0, 720.0], station);
        let slot_center = |slot| {
            let [x, y, w, h] = layout.slot(station, slot);
            PhysicalPosition::new(f64::from(x + w * 0.5), f64::from(y + h * 0.5))
        };
        for row in [[0, 1, 2, 3], [3, 2, 1, 0]] {
            let expected = row.map(InventorySlot::Container);
            let swept = pack_slots_crossed(
                size,
                station,
                slot_center(expected[0]),
                slot_center(expected[3]),
            );
            assert!(swept.iter().map(|(slot, _)| *slot).eq(expected));
        }
    }

    #[test]
    fn storage_panels_share_player_slot_geometry_and_keep_groups_separate() {
        use crate::pause::GuiScale;

        let stations = [
            (
                CraftingStation::WoodenBox(engine_core::BlockPosition([0; 3])),
                9,
            ),
            (CraftingStation::SeedBag(std::num::NonZeroU64::MIN), 18),
            (
                CraftingStation::Chest(engine_core::BlockPosition([0; 3])),
                36,
            ),
        ];
        for scale in [
            GuiScale::ExtraSmall,
            GuiScale::Small,
            GuiScale::Normal,
            GuiScale::Large,
        ] {
            set_gui_scale(scale);
            for size in [(480, 300), (976, 610), (1280, 720), (1856, 1160)] {
                let window = [size.0 as f32, size.1 as f32];
                let player = PackLayout::new(window, CraftingStation::Player);
                for (station, slots) in stations {
                    let layout = PackLayout::new(window, station);
                    assert_eq!(layout.width, player.width);
                    assert_eq!(layout.scale, player.scale);
                    assert_eq!(station.container_slots(), slots);
                    for slot in PackLayout::slots(station) {
                        let col = match slot {
                            InventorySlot::Bag(i) | InventorySlot::Container(i) => i % 9,
                            _ => panic!("unexpected storage slot: {slot:?}"),
                        };
                        let [x, y, w, h] = layout.slot(station, slot);
                        let [player_x, _, player_w, player_h] =
                            player.slot(CraftingStation::Player, InventorySlot::Bag(9 + col));
                        assert!((x - player_x).abs() < 0.001);
                        assert_eq!([w, h], [player_w, player_h]);
                        let [left, top, width, height] = layout.slot_hit_rect(station, slot);
                        assert!(
                            left <= x && top <= y && left + width >= x + w && top + height >= y + h
                        );
                        let rim = PhysicalPosition::new(
                            f64::from(left + width - 0.25),
                            f64::from(y + h / 2.0),
                        );
                        assert_eq!(pack_slot_at(size, station, rim), Some(slot));
                    }

                    let bottom = |slot| {
                        let [_, y, _, h] = layout.slot(station, slot);
                        y + h
                    };
                    let first_bag_row = layout.slot(station, InventorySlot::Bag(9))[1];
                    let hotbar = layout.slot(station, InventorySlot::Bag(0))[1];
                    assert!(
                        first_bag_row - bottom(InventorySlot::Container(slots - 1))
                            > 4.0 * layout.scale
                    );
                    assert!(hotbar - bottom(InventorySlot::Bag(27)) > 4.0 * layout.scale);
                }
            }
        }
        set_gui_scale(GuiScale::Normal);
    }

    #[test]
    fn open_inventories_draw_the_same_slots_when_the_active_hotbar_index_changes() {
        let game = Game::survival_world(1122);
        assert!(
            game.survival().unwrap().inventory().slots()[7..9]
                .iter()
                .all(Option::is_none)
        );
        for station in [
            CraftingStation::Player,
            CraftingStation::Chest(engine_core::BlockPosition([0, 0, 0])),
        ] {
            let mut first = canvas();
            let mut last = canvas();
            first.pack(&game, station, 7, None, 0.0, Default::default(), None);
            last.pack(&game, station, 8, None, 0.0, Default::default(), None);
            assert_eq!(
                bytemuck::cast_slice::<HudVertex, u8>(&first.vertices),
                bytemuck::cast_slice::<HudVertex, u8>(&last.vertices)
            );
        }
    }

    #[test]
    fn minimap_clips_tiles_to_the_round_rim() {
        let disk = minimap_circle([0.0; 2], 16.0);
        let corner = minimap_clip(&disk, [10.0, 10.0, 6.0, 6.0]);
        assert!(corner.len() >= 3);
        assert!(corner.iter().all(|&point| {
            (10.0..=16.0).contains(&point[0])
                && (10.0..=16.0).contains(&point[1])
                && minimap_inside(point, [0.0; 2], 16.001)
        }));
        assert!(minimap_clip(&disk, [14.0, 14.0, 2.0, 2.0]).is_empty());
    }

    #[test]
    fn world_clock_uses_the_simulation_noon_and_rolls_the_date_at_midnight() {
        assert_eq!(world_clock(0), (1, "12:00".into()));
        assert_eq!(world_clock(WORLD_DAY_TICKS / 2 - 1), (1, "23:59".into()));
        assert_eq!(world_clock(WORLD_DAY_TICKS / 2), (2, "00:00".into()));
        assert_eq!(world_clock(WORLD_DAY_TICKS), (2, "12:00".into()));
    }

    #[test]
    fn sleep_options_and_map_editor_buttons_share_their_hit_rectangles() {
        let size = (1060, 680);
        for (rect, hours) in rest_rows(size).into_iter().zip(REST_OPTIONS) {
            let cursor = PhysicalPosition::new(
                f64::from(rect[0] + rect[2] * 0.5),
                f64::from(rect[1] + rect[3] * 0.5),
            );
            assert_eq!(rest_option(size, cursor), Some(hours));
        }
        let layout = MapLayout::new(size);
        for (key, _, [x, y, w, h]) in layout.buttons(true, true) {
            let cursor = PhysicalPosition::new(f64::from(x + w * 0.5), f64::from(y + h * 0.5));
            assert_eq!(layout.button_at(cursor, true, true), Some(key));
        }
    }

    #[test]
    fn pack_slots_and_hit_testing_follow_each_layout() {
        let size = (976, 730);
        for station in [
            CraftingStation::Player,
            CraftingStation::Table(engine_core::BlockPosition([0, 0, 0])),
        ] {
            let layout = PackLayout::new([976.0, 730.0], station);
            let result = layout.slot(station, InventorySlot::Result);
            let first_input = layout.slot(station, InventorySlot::Grid(0));
            if PackLayout::shows_player(station) {
                let equipment = layout.slot(station, InventorySlot::Equipment(0));
                let offhand = layout.slot(station, InventorySlot::Offhand);
                assert_eq!(equipment[0], layout.slot(station, InventorySlot::Bag(9))[0]);
                assert!(offhand[0] + offhand[2] + 3.0 * layout.scale <= first_input[0]);
            } else {
                let last_input = layout.slot(station, InventorySlot::Grid(2));
                let grid_center = (first_input[0] + last_input[0] + last_input[2]) * 0.5;
                let panel_center = layout.left + layout.width * layout.scale * 0.5;
                assert!((grid_center - panel_center).abs() < 0.001);
                assert!(result[0] > last_input[0] + last_input[2]);
                assert!(!PackLayout::slots(station).any(|slot| matches!(
                    slot,
                    InventorySlot::Equipment(_) | InventorySlot::Offhand
                )));
            }
            for slot in PackLayout::slots(station) {
                let [x, y, w, h] = layout.slot(station, slot);
                let pointer = PhysicalPosition::new(f64::from(x + w / 2.0), f64::from(y + h / 2.0));
                assert_eq!(pack_slot_at(size, station, pointer), Some(slot));
            }
        }
    }

    #[test]
    fn gui_size_applies_to_inventory_and_hud_with_matching_pause_hit_testing() {
        use crate::pause::{GUI_SCALE_ROW, GuiScale, Menu};
        let size = (1500_u32, 900_u32);
        let menu = Menu {
            page: crate::pause::Page::Video,
            selected: GUI_SCALE_ROW,
            restore_capture: false,
        };
        for selection in [
            GuiScale::ExtraSmall,
            GuiScale::Small,
            GuiScale::Normal,
            GuiScale::Large,
        ] {
            set_gui_scale(selection);
            assert_eq!(
                inventory_gui_scale([1500.0, 900.0]),
                (1500.0 / 480.0) * selection.factor()
            );
            assert_eq!(overlay_scale(1500.0), 2.0 * selection.factor());
            let world = crate::pause::WorldActions {
                can_return: true,
                catalog_cheats: None,
            };
            let layout = pause_layout(size, menu.len(world));
            let track @ [x, y, w, h] = pause_slider_track(layout, crate::pause::Slider::GuiScale);
            let point = |x| PhysicalPosition::new(f64::from(x), f64::from(y + h * 0.5));
            assert_eq!(pause_hit(size, menu, world, point(x)), Some(GUI_SCALE_ROW));
            assert_eq!(
                pause_slider_at(size, crate::pause::Slider::GuiScale, point(x), false),
                Some(0)
            );
            assert_eq!(
                pause_slider_at(size, crate::pause::Slider::GuiScale, point(x + w), true),
                Some(3)
            );
            assert!(!inside(track, point(x - 1.0)));
        }
        set_gui_scale(GuiScale::Normal);
    }

    #[test]
    fn player_panel_uses_gui_units_at_both_window_scales() {
        let station = CraftingStation::Player;
        for (size, gui_scale) in [((480, 300), 1.0), ((976, 610), 976.0 / 480.0)] {
            let layout = PackLayout::new([size.0 as f32, size.1 as f32], station);
            assert_eq!(layout.width * layout.scale, 176.0 * gui_scale);
            assert_eq!(layout.height * layout.scale, 166.0 * gui_scale);
            let [x, y, w, h] = layout.slot(station, InventorySlot::Bag(9));
            assert_eq!([w, h], [16.0 * gui_scale; 2]);
            let adjacent = layout.slot(station, InventorySlot::Bag(10))[0] - x;
            let hotbar = layout.slot(station, InventorySlot::Bag(0))[1] - y;
            assert!((adjacent - 18.0 * gui_scale).abs() < 0.001);
            assert!((hotbar - 58.0 * gui_scale).abs() < 0.001);
            let point = |dx| PhysicalPosition::new(f64::from(x + w + dx), f64::from(y + h / 2.0));
            assert_eq!(
                pack_slot_at(size, station, point(-0.125)),
                Some(InventorySlot::Bag(9))
            );
            assert_eq!(
                pack_slot_at(size, station, point(1.125 * gui_scale)),
                Some(InventorySlot::Bag(10))
            );
        }
    }

    #[test]
    fn vital_bars_fit_the_hotbar_and_leave_room_for_auxiliary_status() {
        use crate::pause::GuiScale;
        for gui in [
            GuiScale::ExtraSmall,
            GuiScale::Small,
            GuiScale::Normal,
            GuiScale::Large,
        ] {
            set_gui_scale(gui);
            for size in [
                [320.0, 240.0],
                [984.0, 748.0],
                [1920.0, 1080.0],
                [3840.0, 2160.0],
            ] {
                let scale = overlay_scale(size[0]);
                let gui_scale = inventory_gui_scale(size);
                let [hotbar_left, hotbar_top, width, _] = hotbar_frame(size, gui_scale);
                let [left, right, column] = vital_columns(size, gui_scale);
                assert!((left - hotbar_left - 2.0 * gui_scale).abs() < 0.001);
                assert!((hotbar_left + width - right - column - 2.0 * gui_scale).abs() < 0.001);
                assert!(left + column < right && column > 47.0 * scale);

                let base = vitals_anchor(size[1], gui_scale);
                let [_, status_top, _, status_height] = world_status_band(size, scale);
                assert!(status_top + status_height < base - AUX_METER_TOP * scale);
                assert!(
                    base - (AUX_METER_TOP - AUX_METER_HEIGHT) * scale
                        < base - HELD_LABEL_TOP * scale
                );
                assert!(
                    base - (HELD_LABEL_TOP - HELD_LABEL_HEIGHT) * scale < base - VITAL_TOP * scale
                );
                assert!(base - (VITAL_TOP - VITAL_HEIGHT) * scale < base - VITAL_BOTTOM * scale);
                let lower_edge = base - (VITAL_BOTTOM - VITAL_HEIGHT) * scale;
                assert!((hotbar_top - lower_edge - gui_scale - 2.0 * scale).abs() < 0.001);
                assert!(lower_edge + scale < hotbar_top - gui_scale);
            }
        }
        set_gui_scale(GuiScale::Normal);
    }

    #[test]
    fn runtime_actions_remain_clickable_above_the_hotbar() {
        for size in [(480, 300), (976, 730), (1920, 1080)] {
            let viewport = [size.0 as f32, size.1 as f32];
            let scale = overlay_scale(viewport[0]);
            let base = vitals_anchor(viewport[1], inventory_gui_scale(viewport));
            for status_visible in [false, true] {
                let [x, y] = world_actions_origin(viewport, scale, status_visible);
                assert!(y + 14.0 * scale < base - NOTICE_TOP * scale);
                for (index, &(key, _)) in WORLD_ACTIONS.iter().enumerate() {
                    let pointer = PhysicalPosition::new(
                        f64::from(x + (index as f32 * 79.0 + 38.0) * scale),
                        f64::from(y + 7.0 * scale),
                    );
                    assert_eq!(
                        control_at(size, pointer, false, true, true, status_visible),
                        Some(key)
                    );
                }
            }
        }
    }

    #[test]
    fn every_status_has_a_distinct_hover_target_at_small_backpack_sizes() {
        for size in [[320.0, 240.0], [480.0, 300.0], [984.0, 748.0]] {
            let band = pack_status_band(size).unwrap();
            let scale = PackLayout::new(size, CraftingStation::Player).scale * 2.0;
            let slots: Vec<_> = status_slots(band, scale, 10).collect();
            assert_eq!(slots.len(), 10);
            assert!(slots[0][0] >= band[0] - 0.01);
            assert!(slots[9][0] + slots[9][2] <= band[0] + band[2] + 0.01);
            for (index, [x, y, w, h]) in slots.iter().copied().enumerate() {
                let cursor = PhysicalPosition::new(f64::from(x + w / 2.0), f64::from(y + h / 2.0));
                assert_eq!(
                    slots.iter().position(|&area| inside(area, cursor)),
                    Some(index)
                );
            }
        }
    }

    #[test]
    fn player_status_band_preserves_backpack_and_both_sidebar_boundaries() {
        for size in [
            [320.0, 240.0],
            [480.0, 300.0],
            [984.0, 748.0],
            [1855.0, 1190.0],
        ] {
            let pack = PackLayout::new(size, CraftingStation::Player);
            let gui_scale = pack.scale * 2.0;
            let placement = Placement::new(size, gui_scale);
            let [left, top, width, height] = pack_status_band(size).unwrap();
            let pack_right = pack.left + pack.width * pack.scale;
            assert!(top > pack.top + pack.height * pack.scale);
            assert!(top + height <= size[1]);
            assert!(left >= pack.left && left + width <= pack_right);
            // M12 reserves the future left query up to eight GUI pixels from the pack.
            assert!(left > pack.left - 8.0 * gui_scale);
            assert!(left + width <= placement.panel[0]);
            let scale = overlay_scale(size[0]);
            let [x, y, w, h] = world_status_band(size, scale);
            assert!(x >= 0.0 && x + w <= size[0]);
            assert!(y + h < vitals_anchor(size[1], gui_scale) - AUX_METER_TOP * scale);
        }
    }

    #[test]
    fn armor_and_its_placeholder_share_the_item_quad() {
        let mut hint = canvas();
        let mut gear = canvas();
        let layout = PackLayout::new(hint.size, CraftingStation::Player);
        let slot = InventorySlot::Equipment(0);
        let rect = layout.slot(CraftingStation::Player, slot);
        assert_eq!(
            &rect[2..],
            &layout.slot(CraftingStation::Player, InventorySlot::Bag(9))[2..]
        );
        hint.slot_hint(rect, slot, ItemIconSize::GuiSlot);
        gear.stack_with_size(
            rect,
            Stack::new(Item::WorkHelmet, 1),
            ItemIconSize::GuiSlot,
            None,
        );
        assert_eq!(hint.vertices.len(), 6);
        assert!(
            hint.vertices
                .iter()
                .map(|v| v.position)
                .eq(gear.vertices.iter().map(|v| v.position))
        );
        assert_ne!(hint.vertices[0].tile, gear.vertices[0].tile);
    }

    #[test]
    fn personal_inventory_and_world_hotbar_use_sixteen_gui_pixel_item_quads() {
        let station = CraftingStation::Player;
        let mut game = Game::runtime_lab();
        let tile = crate::materials::item_sprite(Item::StonePick).unwrap();
        let scale = inventory_gui_scale(canvas().size);

        let mut bar = canvas();
        bar.hotbar(
            &game.survival().unwrap().inventory().slots()[..9],
            0.0,
            scale,
            [None; 9],
        );
        let bar_left = ((bar.size[0] - 182.0 * scale) * 0.5).floor();
        let bar_icon = [bar_left + 43.0 * scale, bar.size[1] - 19.0 * scale];

        game.step(
            engine_core::Motion::default(),
            &[engine_core::Action::Survival(
                engine_core::SurvivalAction::Inventory {
                    station,
                    action: engine_core::SlotAction::Swap(InventorySlot::Bag(9), 2),
                },
            )],
        );
        let mut pack = canvas();
        pack.pack(&game, station, 0, None, 0.0, Default::default(), None);
        let [pack_x, pack_y, _, _] =
            PackLayout::new(pack.size, station).slot(station, InventorySlot::Bag(9));
        let screen_position = |v: &HudVertex, size: [f32; 2]| {
            [
                (v.position[0] + 1.0) * size[0] * 0.5,
                (1.0 - v.position[1]) * size[1] * 0.5,
            ]
        };
        let [pack_x, pack_y] = [pack_x.round(), pack_y.round()];
        let mut frame = canvas();
        frame.rect(
            pack_x - scale,
            pack_y - scale,
            18.0 * scale,
            18.0 * scale,
            [0.0; 4],
        );
        let geometry = |v: &HudVertex| (v.position, v.tile);
        assert!(pack.vertices.windows(6).any(|quad| {
            quad.iter()
                .map(geometry)
                .eq(frame.vertices.iter().map(geometry))
        }));

        for (layer, [x, y]) in [(bar, bar_icon), (pack, [pack_x, pack_y])] {
            let pixels: Vec<_> = layer
                .vertices
                .iter()
                .filter(|v| v.tile == tile)
                .map(|v| screen_position(v, layer.size))
                .collect();
            assert_eq!(pixels.len(), 6);
            for (axis, start) in [x, y].into_iter().enumerate() {
                let low = pixels.iter().map(|p| p[axis]).reduce(f32::min).unwrap();
                let high = pixels.iter().map(|p| p[axis]).reduce(f32::max).unwrap();
                assert!((low - start).abs() < 0.001);
                assert!((high - start - 16.0 * scale).abs() < 0.001);
            }
        }
    }

    #[test]
    fn sort_targets_are_above_slots_and_only_present_in_free_storage() {
        use engine_core::SlotAction;
        let at = engine_core::BlockPosition([0; 3]);
        for size in [(960, 600), (1440, 900), (2560, 1369)] {
            for station in [
                CraftingStation::Player,
                CraftingStation::Chest(at),
                CraftingStation::WoodenBox(at),
                CraftingStation::CellarShelf(at),
                CraftingStation::Kiln(at),
                CraftingStation::CeramicJar(at),
            ] {
                let layout = PackLayout::new([size.0 as f32, size.1 as f32], station);
                let mut actions = vec![];
                for ([x, y, w, h], _, action) in layout.sort_buttons(station) {
                    let point = PhysicalPosition::new((x + w * 0.5) as f64, (y + h * 0.5) as f64);
                    assert_eq!(sort_button_at(size, station, point), Some(action));
                    for slot in PackLayout::slots(station) {
                        let [sx, sy, sw, sh] = layout.slot_hit_rect(station, slot);
                        assert!(x + w <= sx || sx + sw <= x || y + h <= sy || sy + sh <= y);
                    }
                    actions.push(action);
                }
                if station == CraftingStation::Player {
                    assert_eq!(actions, [SlotAction::SortBag]);
                } else if station.sortable_storage() {
                    assert_eq!(actions, [SlotAction::SortStorage, SlotAction::SortBag]);
                } else {
                    assert!(actions.is_empty());
                }
            }
        }
    }

    #[test]
    fn furnace_and_four_slot_kiln_share_backpack_scale_and_hit_all_inputs() {
        let at = engine_core::BlockPosition([1, 1, 1]);
        let furnace = CraftingStation::Furnace(at);
        let kiln = CraftingStation::Kiln(at);
        let size = [1440.0, 920.0];
        let player = PackLayout::new(size, CraftingStation::Player);
        let layout = PackLayout::new(size, furnace);
        let kiln_layout = PackLayout::new(size, kiln);
        assert_eq!(player.scale, layout.scale);
        assert_eq!(player.scale, kiln_layout.scale);
        assert_eq!(kiln.container_slots(), 4);
        assert_eq!(furnace.container_slots(), 3);
        for slot in PackLayout::slots(kiln) {
            let rect @ [x, y, w, h] = kiln_layout.slot(kiln, slot);
            if matches!(slot, InventorySlot::Bag(_)) {
                assert_eq!(rect, layout.slot(furnace, slot));
            }
            assert_eq!(
                kiln_layout.slot_at(
                    kiln,
                    PhysicalPosition::new(f64::from(x + w * 0.5), f64::from(y + h * 0.5))
                ),
                Some(slot)
            );
        }
        for slot in PackLayout::slots(furnace) {
            let [x, y, w, h] = layout.slot(furnace, slot);
            assert_eq!(w, 32.0 * player.scale);
            assert_eq!(
                layout.slot_at(
                    furnace,
                    PhysicalPosition::new(f64::from(x + w * 0.5), f64::from(y + h * 0.5)),
                ),
                Some(slot)
            );
        }
    }

    #[test]
    fn gui_slot_decorations_follow_the_item_origin() {
        let worn: Stack =
            serde_json::from_str(r#"{"item":"stone_pick","count":1,"damage":101}"#).unwrap();
        let mut actual = canvas();
        let mut expected = canvas();
        let slot = [20.0, 16.0, 72.0, 72.0];
        let mode = ItemIconSize::GuiSlot;
        actual.stack_with_size(slot, worn, mode, None);
        expected.rect(32.0, 72.0, 52.0, 8.0, [0.0, 0.0, 0.0, 1.0]);
        expected.rect(32.0, 72.0, 12.0, 4.0, [1.0, 60.0 / 131.0, 0.0, 1.0]);
        let appearance = |v: &HudVertex| (v.position, v.color);
        assert!(
            actual.vertices[6..]
                .iter()
                .map(appearance)
                .eq(expected.vertices.iter().map(appearance))
        );

        actual.vertices.clear();
        expected.vertices.clear();
        actual.stack_with_size(slot, Stack::new(Item::StonePick, 1), mode, None);
        assert_eq!(actual.vertices.len(), 6);
        actual.vertices.clear();
        actual.stack_with_size(slot, Stack::new(Item::Coal, 32), mode, None);
        expected.quantity([88.0, 84.0], 32, 13.0);
        assert!(
            actual.vertices[6..]
                .iter()
                .map(appearance)
                .eq(expected.vertices.iter().map(appearance))
        );
    }

    #[test]
    fn block_icon_projects_front_east_and_top_faces() {
        let mut hud = canvas();
        hud.block_icon([5.0, 5.0, 24.0], FURNACE);
        let front = crate::materials::surface_layer(FURNACE, [0, 0, -1], false);
        let east = crate::materials::surface_layer(FURNACE, [1, 0, 0], false);
        let top = crate::materials::surface_layer(FURNACE, [0, 1, 0], false);
        let average_x = |layer| {
            hud.vertices
                .iter()
                .filter(|v| v.tile == layer)
                .map(|v| v.position[0])
                .sum::<f32>()
                / 6.0
        };
        assert_eq!(hud.vertices.len(), 18);
        assert_eq!(hud.vertices.iter().filter(|v| v.tile == top).count(), 6);
        assert!(average_x(east) < average_x(front));
    }

    #[test]
    fn kiln_core_projects_its_world_model_in_the_inventory_and_catalog() {
        let state = engine_core::content::KILN_CORE;
        let stack = Stack::new(Item::KilnCore, 1);
        assert_eq!(crate::materials::stack_sprite(stack), None);
        assert!(crate::materials::item_sprite(Item::Cup).is_some());
        let core = crate::materials::face_layer(state, 0);
        let adobe = crate::materials::face_layer(engine_core::content::WET_ADOBE, 1);
        assert_eq!(
            crate::materials::surface_layer(state, [0, 0, -1], false),
            core
        );
        assert_eq!(
            crate::materials::surface_layer(state, [0, 1, 0], false),
            adobe
        );
        let mut slot = canvas();
        let mut entry = canvas();
        let rect = [4.0, 4.0, 36.0, 36.0];
        slot.stack(rect, stack);
        entry.catalog_icon(rect, Item::KilnCore);
        assert!(slot.vertices.len() > 18);
        assert_eq!(slot.vertices.len(), entry.vertices.len());
        assert!(slot.vertices.iter().all(|vertex| vertex.tile == core));
    }

    #[test]
    fn wooden_box_projects_the_closed_wooden_model_in_both_item_views() {
        use engine_core::content::{PLANKS, WOODEN_BOX};
        let item = Item::WoodenBox;
        let stack = Stack::new(item, 1);
        assert!(crate::materials::stack_sprite(stack).is_none());
        let mut slot = canvas();
        let mut entry = canvas();
        let rect = [4.0, 4.0, 36.0, 36.0];
        slot.stack(rect, stack);
        entry.catalog_icon(rect, item);
        assert!(slot.vertices.len() > 18);
        assert_eq!(slot.vertices.len(), entry.vertices.len());
        let plank = crate::materials::face_layer(PLANKS, 1);
        assert!(entry.vertices.iter().any(|vertex| vertex.tile == plank));
        assert_eq!(
            crate::materials::stack_preview_block(stack),
            Some(WOODEN_BOX)
        );
    }

    #[test]
    fn straw_bed_projects_both_halves_with_the_head_on_the_left() {
        use engine_core::content::STRAW_BED;
        let stack = Stack::new(Item::StrawBed, 1);
        assert!(crate::materials::inventory_sprite(stack).is_none());
        assert!(crate::materials::stack_sprite(stack).is_some());
        let rect = [4.0, 4.0, 36.0, 36.0];
        let mut slot = canvas();
        let mut entry = canvas();
        slot.stack(rect, stack);
        entry.catalog_icon(rect, Item::StrawBed);
        for view in [&entry, &slot] {
            let center_x = |layer| {
                let points: Vec<_> = view.vertices.iter().filter(|v| v.tile == layer).collect();
                assert_eq!(points.len(), 6);
                points.iter().map(|v| v.position[0]).sum::<f32>() / points.len() as f32
            };
            let foot = crate::materials::face_layer(STRAW_BED + 4, 1);
            let head = crate::materials::face_layer(STRAW_BED + 5, 1);
            assert!(center_x(head) < center_x(foot));
        }
    }

    #[test]
    fn stone_chest_preview_uses_the_same_atlas_as_the_hinged_model() {
        let stack = Stack::new(Item::StoneBoundChest, 1);
        assert_eq!(probe_item(STONE_BOUND_CHEST), Some(stack.item));
        assert!(crate::materials::inventory_sprite(stack).is_none());
        let atlas = crate::materials::face_layer(STONE_BOUND_CHEST, 0);
        let rect = [4.0, 4.0, 36.0, 36.0];
        let mut probe = canvas();
        probe.block_icon([5.0, 5.0, 24.0], STONE_BOUND_CHEST);
        let mut entry = canvas();
        entry.catalog_icon(rect, stack.item);
        let mut bag = canvas();
        bag.stack(rect, stack);
        let mut hotbar = canvas();
        hotbar.stack_with_size(rect, stack, ItemIconSize::Regular, None);
        let projected = probe.vertices.iter().filter(|v| v.tile == atlas).count();
        assert!(projected > 18);
        for view in [entry, bag, hotbar] {
            assert_eq!(
                view.vertices.iter().filter(|v| v.tile == atlas).count(),
                projected
            );
        }
    }

    #[test]
    fn pickup_bounces_the_icon_or_the_count_for_the_matching_slot_change() {
        let render = |count, pickup| {
            let mut hud = canvas();
            hud.stack_with_size(
                [4.0, 4.0, 40.0, 40.0],
                Stack::new(Item::Stone, count),
                ItemIconSize::Regular,
                pickup,
            );
            hud.vertices
        };
        let idle_single = render(1, None);
        let new = render(1, Some((HotbarPickup::NewStack, 1.0)));
        assert_eq!(new.len(), idle_single.len());
        assert_ne!(new[0].position, idle_single[0].position);
        assert!(new.iter().all(|v| v.tile != font::GLYPH_TILE));

        let idle_stack = render(12, None);
        let split = idle_single.len();
        let grown = render(12, Some((HotbarPickup::StackIncreased, 1.0)));
        assert!(
            grown[..split]
                .iter()
                .zip(&idle_stack[..split])
                .all(|(a, b)| a.position == b.position)
        );
        assert!(
            grown[split..]
                .iter()
                .zip(&idle_stack[split..])
                .all(|(a, b)| { a.position[0] == b.position[0] && a.position[1] > b.position[1] })
        );

        let new_stack = render(12, Some((HotbarPickup::NewStack, 1.0)));
        assert!(
            new_stack[split..]
                .iter()
                .zip(&idle_stack[split..])
                .all(|(a, b)| a.position == b.position)
        );
    }

    #[test]
    fn stack_count_draws_two_native_size_digits_and_their_shadows() {
        let mut hud = canvas();
        let rect = [4.0, 4.0, 40.0, 40.0];
        hud.stack(rect, Stack::new(Item::Stone, 64));
        let mut single = canvas();
        single.stack(rect, Stack::new(Item::Stone, 1));
        let coordinates = |v: &HudVertex| (v.position, v.tile);
        assert!(
            single.vertices.iter().map(coordinates).eq(hud
                .vertices
                .iter()
                .take(single.vertices.len())
                .map(coordinates))
        );
        assert_eq!(
            hud.vertices
                .iter()
                .filter(|v| v.tile == font::GLYPH_TILE)
                .count(),
            24
        );
        assert!(
            hud.vertices
                .iter()
                .any(|v| v.tile == crate::materials::surface_layer(STONE, [0, 1, 0], false))
        );
    }

    #[test]
    fn text_glyph_uses_one_screen_pixel_per_atlas_texel() {
        let mut hud = canvas();
        hud.text(12.4, 7.3, "A", TEXT);
        let [first, right, bottom, ..] = hud.vertices.as_slice() else {
            panic!("a glyph quad")
        };
        assert_eq!(first.tile, font::GLYPH_TILE);
        let screen_width = (right.position[0] - first.position[0]) * hud.size[0] / 2.0;
        let screen_height = (first.position[1] - bottom.position[1]) * hud.size[1] / 2.0;
        assert!((screen_width - (right.uv[0] - first.uv[0])).abs() < 0.001);
        assert!((screen_height - (bottom.uv[1] - first.uv[1])).abs() < 0.001);
    }

    #[test]
    fn health_loss_holds_then_retracts_and_healing_resets_the_trail() {
        use std::time::Duration;
        let start = Instant::now();
        let mut trail = DamageTrail::default();
        assert_eq!(trail.update(19.5, start), 19.5);
        assert_eq!(trail.update(17.3, start + Duration::from_millis(10)), 19.5);
        let mid = trail.update(17.3, start + Duration::from_millis(350));
        assert!((17.3..19.5).contains(&mid));
        assert_eq!(trail.update(17.3, start + Duration::from_secs(1)), 17.3);
        assert_eq!(trail.update(19.1, start + Duration::from_secs(1)), 19.1);
    }

    #[test]
    fn wound_vignette_darkens_with_loss_and_reddens_below_four_health() {
        let full = wound_vignette(20.0);
        let half = wound_vignette(10.0);
        let boundary = wound_vignette(4.0);
        let critical = wound_vignette(1.0);
        assert_eq!(full, [0.0; 4]);
        assert!(0.0 < half[3] && half[3] < boundary[3] && boundary[3] < critical[3]);
        assert_eq!(boundary[0], 0.0);
        assert!(critical[0] > 0.0);
    }
}

#[cfg(test)]
#[test]
fn shift_tooltip_uses_registered_item_properties_and_observed_seed_information() {
    let player = engine_core::Survival::new(1122);
    let pick: Stack = serde_json::from_str(
        r#"{"item":"minecraft:stone_pickaxe","count":1,"attributes":{"damage":1}}"#,
    )
    .unwrap();
    let tooltip = |stack, details| {
        item_tooltip(
            &player,
            stack,
            details,
            CraftingStation::Player,
            InventorySlot::Bag(0),
        )
    };
    let short = tooltip(pick, false);
    assert!(
        short
            .iter()
            .all(|line| !line.text.contains("minecraft:stone_pickaxe"))
    );
    let full = tooltip(pick, true);
    assert!(full.iter().all(|line| !line.text.contains("负重")));
    assert!(
        tooltip(Stack::new(Item::Log, 16), true)
            .iter()
            .any(|line| line.text == "负重  96 点")
    );
    assert!(full.iter().any(|line| line.text == pick.definition().id));
    assert!(full.iter().any(|line| line.text.contains("堆叠上限 1")));
    assert!(full.iter().any(|line| line.text.contains("耐久")));
    let seeds = Stack::seeds(
        engine_core::SeedLine::standard(engine_core::CropKind::Rice),
        1,
    );
    let detail = tooltip(seeds, true);
    assert!(detail.iter().any(|line| line.text.contains("紧邻水格")));
    assert!(detail.iter().any(|line| line.text.contains("采收成熟作物")));
    assert!(detail.iter().all(|line| !line.text.contains("丰产迹象")));
}

#[cfg(test)]
#[test]
fn food_tooltip_previews_the_actual_next_serving_without_eating_it() {
    use engine_core::{Action, ControlAction, Motion, SurvivalAction};
    let mut game = Game::stone_age_world(1122);
    let item = Item::Flatbread;
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item,
            count: 4,
        })],
    );
    let slot = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|slot| slot.is_some_and(|s| s.item == item))
        .unwrap();
    for _ in 0..3 {
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Eat(slot))],
        );
    }
    let player = game.survival().unwrap();
    let stack = player.inventory().slots()[slot].unwrap();
    for _ in 0..2 {
        let lines = item_tooltip(
            player,
            stack,
            true,
            CraftingStation::Player,
            InventorySlot::Bag(0),
        );
        assert!(
            lines
                .iter()
                .any(|line| line.text == "饱食度 +4   饱和度 +2.5")
        );
        assert!(lines.iter().any(|line| line.text.contains("偏食")));
    }
    let mixed = item_tooltip(
        player,
        Stack::new(Item::GrainBeanBowl, 1),
        true,
        CraftingStation::Player,
        InventorySlot::Bag(0),
    );
    assert!(
        mixed
            .iter()
            .any(|line| line.text == "饱食度 +8   饱和度 +8")
    );
    assert!(mixed.iter().any(|line| line.text.contains("解除偏食")));
    assert!(
        item_tooltip(
            player,
            stack,
            false,
            CraftingStation::Player,
            InventorySlot::Bag(0)
        )
        .iter()
        .all(|line| !line.text.contains("饱和度"))
    );
}
