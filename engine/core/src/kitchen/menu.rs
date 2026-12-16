use serde::{Deserialize, Serialize};

use crate::content::Item;

use super::Fixture;

macro_rules! needs {
    ($($value:expr),* $(,)?) => {{ static VALUES: &[Need] = &[$($value),*]; VALUES }};
}
macro_rules! lanes {
    ($($value:expr),* $(,)?) => {{ static VALUES: &[Lane] = &[$($value),*]; VALUES }};
}
macro_rules! steps {
    ($($value:expr),* $(,)?) => {{ static VALUES: &[Step] = &[$($value),*]; VALUES }};
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Technique {
    Cutting,
    Turning,
    Heat,
    Assembly,
}

impl Technique {
    pub const ALL: [Self; 4] = [Self::Cutting, Self::Turning, Self::Heat, Self::Assembly];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Cutting => "切配",
            Self::Turning => "翻动",
            Self::Heat => "控火",
            Self::Assembly => "成形装配",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Worksite {
    Table,
    Board,
    Rolling,
    Stew,
    Steam,
    Pan,
    Skewers,
    Basin,
    Oven,
}

impl Worksite {
    pub const fn fixture(self) -> Option<Fixture> {
        match self {
            Self::Table => None,
            Self::Board => Some(Fixture::Board),
            Self::Rolling => Some(Fixture::Rolling),
            Self::Stew | Self::Steam => Some(Fixture::Stew),
            Self::Pan | Self::Skewers => Some(Fixture::Grill),
            Self::Basin => Some(Fixture::Bowl),
            Self::Oven => Some(Fixture::Oven),
        }
    }

    pub const fn hot(self) -> bool {
        matches!(
            self,
            Self::Pan | Self::Stew | Self::Steam | Self::Oven | Self::Skewers
        )
    }
    pub const fn mount(self) -> Option<super::GrillMount> {
        match self {
            Self::Pan => Some(super::GrillMount::Pan),
            Self::Skewers => Some(super::GrillMount::Skewers),
            _ => None,
        }
    }
    pub fn item(self) -> Item {
        self.fixture().map_or(Item::KitchenTable, Fixture::item)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Beat {
    Cut,
    Mix,
    HeatLow,
    HeatMedium,
    HeatHigh,
    Steam,
    Bake,
    BakeLow,
    BakeHigh,
    Add,
    Turn,
    Brush,
    Take,
    Press,
    Arrange,
    Serve,
}

impl Beat {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Cut => "按节拍落刀",
            Self::Mix => "混合",
            Self::HeatLow => "调小火",
            Self::HeatMedium => "调中火",
            Self::HeatHigh => "调大火",
            Self::Steam => "上屉蒸制",
            Self::Bake => "中档烘烤",
            Self::BakeLow => "低档烘烤",
            Self::BakeHigh => "高档烘烤",
            Self::Add => "添料",
            Self::Turn => "翻面",
            Self::Brush => "刷酱",
            Self::Take => "取出",
            Self::Press => "蓄力压制",
            Self::Arrange => "摆放",
            Self::Serve => "出餐",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CutStyle {
    Slice,
    Shred,
    Dice,
}

impl CutStyle {
    pub fn for_item(self, item: Option<Item>) -> &'static str {
        match (item, self) {
            (Some(Item::DirectDough), Self::Slice) => "切宽面",
            (Some(Item::DirectDough), Self::Shred) => "切面条",
            (Some(Item::Garlic | Item::DriedChili), Self::Dice) => "切碎",
            (Some(Item::Tomato), Self::Dice) => "切碎",
            (Some(Item::Tomato), Self::Slice) => "切块",
            (Some(Item::CleanedWholeFish), Self::Slice) => "划刀",
            _ => self.label(),
        }
    }
    pub const ALL: [Self; 3] = [Self::Slice, Self::Shred, Self::Dice];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Slice => "切片",
            Self::Shred => "切丝",
            Self::Dice => "切丁",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CutSpec {
    pub(crate) accepts: &'static [Item],
    pub(crate) count: usize,
    style: CutStyle,
}

impl CutSpec {
    pub(crate) fn style(self, item: Item) -> CutStyle {
        if item == Item::WhiteCutChicken {
            CutStyle::Shred
        } else {
            self.style
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub beat: Beat,
    pub at_ms: Option<u32>,
    pub new_phase: bool,
    pub(crate) cut: Option<CutSpec>,
    pub(crate) loads: &'static [Need],
    /// Wait for a particular handoff, without serialising the whole lane.
    pub(crate) after: Option<(u8, u8)>,
    pub action: Option<&'static str>,
}

/// Food states, never recipe or work-order IDs. New producers and consumers
/// share the same token, independent of how the player got it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparationState {
    Cut(CutStyle),
    Sheet,
    PoachedChicken,
    RicePorridge,
    ChickenPieces,
    ChickenShreds,
    MeatFilling,
    SushiVinegar,
    PlainEgg,
    StockRice,
    PotatoMash,
    BeatenEgg,
    VinegarRice,
    SearedPatty,
    ToastedBread,
    Dumplings,
    DippingSauce,
    HalfRisenSheet,
    AspicFilling,
    SealedBun,
    SimmeredRibs,
    SweetSourSauce,
    ScallionDressing,
    GlazedRibs,
    PulledNoodles,
    BoiledNoodles,
    HotBeefStock,
    SteamedWholeFish,
    CaramelCup,
    FilledCustard,
    SteamedCustard,
    CookedGrains,
    FlourSlurry,
    CurryTopping,
    PotatoCurry,
    BoiledWideNoodles,
    SkeweredMeat,
    FishGlaze,
    Shortcrust,
    PieShell,
    SweetApples,
    ApplePieRaw,
    CrumbCrust,
    CheesecakeBatter,
    CheesecakeRaw,
    CakeBatter,
    CakeBase,
    ShepherdFilling,
    ShepherdPieRaw,
    PizzaRound,
    PizzaRaw,
    ThinSheet,
    SealedDumplings,
    ScallionRoll,
    PancakeRaw,
    MeatCrumbles,
    SeasonedBowl,
    SlicedNoodles,
    WideNoodles,
    BeanMeatSauce,
    HotOil,
    ToppedNoodles,
}
impl PreparationState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cut(c) => c.label(),
            Self::Sheet => "面皮",
            Self::RicePorridge => "白粥底",
            Self::PoachedChicken => "浸熟鸡腿",
            Self::ChickenPieces => "熟鸡件",
            Self::StockRice => "鸡汤饭",
            Self::PotatoMash => "薯泥",
            Self::ChickenShreds => "熟鸡丝",
            Self::MeatFilling => "肉菜馅",
            Self::SushiVinegar => "寿司醋",
            Self::PlainEgg => "净蛋液",
            Self::BeatenEgg => "调味蛋液",
            Self::VinegarRice => "醋饭",
            Self::SearedPatty => "煎肉饼",
            Self::ToastedBread => "烤面包片",
            Self::Dumplings => "包好的肉菜生坯",
            Self::DippingSauce => "蘸汁",
            Self::HalfRisenSheet => "半发面皮",
            Self::AspicFilling => "汤冻肉馅",
            Self::SealedBun => "收褶生坯",
            Self::SimmeredRibs => "煨熟肋排",
            Self::SweetSourSauce => "糖醋汁",
            Self::ScallionDressing => "葱油醋汁",
            Self::GlazedRibs => "挂汁肋排",
            Self::PulledNoodles => "拉面生条",
            Self::BoiledNoodles => "捞出面条",
            Self::HotBeefStock => "热牛汤",
            Self::SteamedWholeFish => "出屉整鱼",
            Self::CaramelCup => "挂焦糖的烤盅",
            Self::FilledCustard => "蛋奶布丁生坯",
            Self::SteamedCustard => "待倒扣布丁",
            Self::CookedGrains => "焖饭",
            Self::FlourSlurry => "粉浆",
            Self::CurryTopping => "咖喱浇头",
            Self::PotatoCurry => "土豆咖喱浇头",
            Self::BoiledWideNoodles => "捞出宽面",
            Self::SkeweredMeat => "穿好的肉串",
            Self::FishGlaze => "糖醋芡汁",
            Self::Shortcrust => "油酥面团",
            Self::PieShell => "派底与派盖",
            Self::SweetApples => "糖拌苹果",
            Self::ApplePieRaw => "派坯",
            Self::CrumbCrust => "饼屑底",
            Self::CheesecakeBatter => "乳酪糊",
            Self::CheesecakeRaw => "乳酪糕坯",
            Self::CakeBatter => "蛋糕糊",
            Self::CakeBase => "冷却糕体",
            Self::ShepherdFilling => "收干肉馅",
            Self::ShepherdPieRaw => "覆泥派坯",
            Self::PizzaRound => "披萨饼底",
            Self::PizzaRaw => "铺料面饼",
            Self::ThinSheet => "薄面皮",
            Self::SealedDumplings => "封口小笼包",
            Self::ScallionRoll => "葱油卷",
            Self::PancakeRaw => "葱油饼坯",
            Self::MeatCrumbles => "肉臊",
            Self::SeasonedBowl => "红油碗底",
            Self::SlicedNoodles => "切面生条",
            Self::WideNoodles => "宽面生条",
            Self::BeanMeatSauce => "肉酱",
            Self::HotOil => "热油",
            Self::ToppedNoodles => "铺料宽面",
        }
    }
}
const fn act(beat: Beat) -> Step {
    Step {
        beat,
        at_ms: None,
        new_phase: false,
        cut: None,
        loads: &[],
        after: None,
        action: None,
    }
}

const fn timed(beat: Beat, at_ms: u32) -> Step {
    Step {
        beat,
        at_ms: Some(at_ms),
        new_phase: false,
        cut: None,
        loads: &[],
        after: None,
        action: None,
    }
}

const fn heat(beat: Beat, at_ms: Option<u32>) -> Step {
    Step {
        beat,
        at_ms,
        new_phase: true,
        cut: None,
        loads: &[],
        after: None,
        action: None,
    }
}

const fn cut(accepts: &'static [Item], style: CutStyle) -> Step {
    Step {
        cut: Some(CutSpec {
            accepts,
            style,
            count: 1,
        }),
        ..act(Beat::Cut)
    }
}

const fn load(step: Step, loads: &'static [Need]) -> Step {
    Step { loads, ..step }
}

/// Only challenges have a schedule. Notes cannot start timers or impose a device order.
const fn note(title: &'static str, site: Worksite) -> Lane {
    lane(title, site, &[], 0)
}

#[derive(Clone, Copy, Debug)]
pub struct Lane {
    /// Player-facing operation shared by the cookbook, checklist and schedule.
    pub title: &'static str,
    pub site: Worksite,
    pub steps: &'static [Step],
    /// Bit mask of lanes that must be complete before this lane accepts work.
    pub before: u8,
}

const fn lane(title: &'static str, site: Worksite, steps: &'static [Step], before: u8) -> Lane {
    Lane {
        title,
        site,
        steps,
        before,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Measure {
    Piece,
    Seasoning,
}

#[derive(Clone, Copy, Debug)]
pub struct Need {
    pub options: &'static [Item],
    pub count: u16,
    pub optional: bool,
    pub measure: Measure,
    pub origin: Option<Item>,
}

impl Need {
    pub fn accepts(self, stack: crate::content::Stack) -> bool {
        self.options.contains(&stack.item)
            && self
                .origin
                .is_none_or(|origin| origin_of(stack) == Some(origin))
    }
    pub fn origin_label(self) -> Option<&'static str> {
        match self.origin {
            Some(Item::Beef) => Some("熟牛肉"),
            Some(Item::Apple) => Some("苹果干"),
            Some(Item::Strawberry) => Some("草莓干"),
            _ => None,
        }
    }
}
pub(super) fn origin_of(stack: crate::content::Stack) -> Option<Item> {
    match stack.food_sources()?[1]? {
        Item::RawBeefSteak => Some(Item::Beef),
        source => Some(source),
    }
}
pub(super) const fn sourced(options: &'static [Item], origin: Item) -> Need {
    Need {
        origin: Some(origin),
        ..need(options, 1)
    }
}
const fn need(options: &'static [Item], count: u16) -> Need {
    Need {
        origin: None,
        options,
        count,
        optional: false,
        measure: Measure::Piece,
    }
}

pub(super) const fn spice(options: &'static [Item], count: u16, optional: bool) -> Need {
    Need {
        origin: None,
        options,
        count,
        optional,
        measure: Measure::Seasoning,
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Recipe {
    GrainBeanBowl,
    MeatWrap,
    Potstickers,
    WhiteCutChicken,
    BeefPotatoStew,
    FreshFishPorridge,
    MashedPotatoes,
    SeasonalFruitPlate,
    CucumberSalad,
    BoiledEgg,
    SteamedEgg,
    MushroomSoup,
    HainanChickenRice,
    SushiPlatter,
    Burger,
    EightTreasureCongee,
    SweetSourRibs,
    PanFriedBuns,
    CenturyEggTofu,
    LanzhouBeefNoodles,
    CenturyEggPorkCongee,
    ClaypotRice,
    YellowBraisedChicken,
    TomatoBeefBrisket,
    RedBraisedPork,
    PickledCabbageFish,
    SteamedFish,
    CaramelPudding,
    HomestyleTofu,
    TofuSoup,
    BeefCurryRice,
    CuminLamb,
    SweetSourFish,
    ApplePie,
    Cheesecake,
    FruitCake,
    ShepherdsPie,
    Pizza,
    SoupDumplings,
    ScallionPancake,
    DanDanNoodles,
    ZhajiangNoodles,
    OilSplashedNoodles,
}

#[derive(Clone, Copy, Debug)]
pub enum Finish {
    Standard,
    ChickenAndRice,
    ThreePlateZones,
    ToastAndPatty,
    TofuPlating,
    StockAndNoodles,
    WithinPhase(u32),
    AgedVinegar,
    CurryAtEdge,
    TwoFruitTopping,
    SeasonBeforeBoiling,
    GarnishWhileSimmering,
    HotOilFinish,
    FinishAfterTake(u32),
}

#[derive(Clone, Copy, Debug)]
pub struct Definition {
    pub product: Item,
    pub needs: &'static [Need],
    pub vessel: Option<Item>,
    pub lanes: &'static [Lane],
    pub techniques: &'static [Technique],
    pub perfect_ms: Option<u32>,
    pub finish: Finish,
}

const SALT: &[Item] = &[Item::FineSalt];
const OIL: &[Item] = &[Item::PeanutOil, Item::RenderedAnimalOil];
const VEGETABLE: &[Item] = &[Item::Cabbage, Item::Cucumber];
const VINEGAR: &[Item] = &[Item::LightRiceVinegar, Item::AgedRiceVinegar];
pub(super) const STOCK: &[Item] = &[
    Item::ChickenStock,
    Item::BeefStock,
    Item::PorkStock,
    Item::MuttonStock,
];
pub(super) const FISH_BROTH: &[Item] = &[
    Item::FishSoup,
    Item::ChickenStock,
    Item::BeefStock,
    Item::PorkStock,
    Item::MuttonStock,
];
mod kitchen_menu;
mod simmer;
const FRUIT: &[Item] = &[Item::Apple, Item::Strawberry, Item::Watermelon];

impl Recipe {
    pub const ALL: &[Self] = &[
        Self::GrainBeanBowl,
        Self::MeatWrap,
        Self::Potstickers,
        Self::WhiteCutChicken,
        Self::BeefPotatoStew,
        Self::FreshFishPorridge,
        Self::MashedPotatoes,
        Self::SeasonalFruitPlate,
        Self::CucumberSalad,
        Self::BoiledEgg,
        Self::SteamedEgg,
        Self::MushroomSoup,
        Self::HainanChickenRice,
        Self::SushiPlatter,
        Self::Burger,
        Self::EightTreasureCongee,
        Self::SweetSourRibs,
        Self::PanFriedBuns,
        Self::CenturyEggTofu,
        Self::LanzhouBeefNoodles,
        Self::CenturyEggPorkCongee,
        Self::ClaypotRice,
        Self::YellowBraisedChicken,
        Self::TomatoBeefBrisket,
        Self::RedBraisedPork,
        Self::PickledCabbageFish,
        Self::SteamedFish,
        Self::CaramelPudding,
        Self::HomestyleTofu,
        Self::TofuSoup,
        Self::BeefCurryRice,
        Self::CuminLamb,
        Self::SweetSourFish,
        Self::ApplePie,
        Self::Cheesecake,
        Self::FruitCake,
        Self::ShepherdsPie,
        Self::Pizza,
        Self::SoupDumplings,
        Self::ScallionPancake,
        Self::DanDanNoodles,
        Self::ZhajiangNoodles,
        Self::OilSplashedNoodles,
    ];

    pub const fn mixing_options(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::SweetSourRibs => Some(("调汁留一份醋", "两份同调")),
            Self::BeefCurryRice => Some(("留到收汁", "随汤倒浆")),
            Self::DanDanNoodles => Some(("留一份红油", "两份同调")),
            _ => None,
        }
    }
    pub const fn product_line(self) -> Option<Item> {
        match self {
            Self::CenturyEggTofu | Self::HomestyleTofu | Self::TofuSoup => Some(Item::Tofu),
            Self::LanzhouBeefNoodles
            | Self::DanDanNoodles
            | Self::ZhajiangNoodles
            | Self::OilSplashedNoodles => Some(Item::HandmadeNoodles),
            _ => None,
        }
    }
    pub fn for_product(product: Item) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|recipe| recipe.definition().product == product)
    }

    pub const fn definition(self) -> Definition {
        use Beat::*;
        use CutStyle::{Shred, Slice};
        use Item::*;
        use Worksite::{Board, Oven, Pan, Rolling, Stew, Table};

        match self {
            Self::CenturyEggPorkCongee => simmer::PORK_CONGEE,
            Self::ClaypotRice => simmer::CLAYPOT,
            Self::YellowBraisedChicken => simmer::CHICKEN,
            Self::TomatoBeefBrisket => simmer::BRISKET,
            Self::RedBraisedPork => simmer::BELLY,
            Self::PickledCabbageFish => simmer::PICKLED,
            Self::SteamedFish => simmer::FISH,
            Self::CaramelPudding => simmer::PUDDING,
            Self::HomestyleTofu => simmer::TOFU,
            Self::TofuSoup => simmer::SOUP,
            Self::BeefCurryRice => kitchen_menu::BEEF_CURRY_RICE,
            Self::CuminLamb => kitchen_menu::CUMIN_LAMB,
            Self::SweetSourFish => kitchen_menu::SWEET_SOUR_FISH,
            Self::ApplePie => kitchen_menu::APPLE_PIE,
            Self::Cheesecake => kitchen_menu::CHEESECAKE,
            Self::FruitCake => kitchen_menu::FRUIT_CAKE,
            Self::ShepherdsPie => kitchen_menu::SHEPHERDS_PIE,
            Self::Pizza => kitchen_menu::PIZZA,
            Self::SoupDumplings => kitchen_menu::SOUP_DUMPLINGS,
            Self::ScallionPancake => kitchen_menu::SCALLION_PANCAKE,
            Self::DanDanNoodles => kitchen_menu::DAN_DAN_NOODLES,
            Self::ZhajiangNoodles => kitchen_menu::ZHAJIANG_NOODLES,
            Self::OilSplashedNoodles => kitchen_menu::OIL_SPLASHED_NOODLES,
            Self::GrainBeanBowl => {
                const {
                    daily(
                        GrainBeanBowl,
                        needs![
                            need(&[CookedRice], 1),
                            need(&[Bean], 1),
                            need(&[Carrot, Cabbage], 1),
                            need(&[BoiledWaterCup], 1),
                            spice(SALT, 1, false),
                        ],
                        Some(Bowl),
                        lanes![note("蔬菜切丝", Board), note("煮熟菜豆，加饭复热", Stew)],
                    )
                }
            }

            Self::MeatWrap => {
                const {
                    daily(
                        MeatWrap,
                        needs![
                            need(&[Flatbread], 1),
                            need(&[RoastedMeat, WhiteCutChicken], 1),
                            need(VEGETABLE, 1),
                        ],
                        None,
                        lanes![
                            note("肉切片或熟鸡拆丝，切菜", Board),
                            note("铺料卷饼", Table)
                        ],
                    )
                }
            }

            Self::Potstickers => {
                const {
                    daily(
                        Potstickers,
                        needs![
                            need(&[DirectDough], 1),
                            need(&[Pork], 1),
                            need(&[Cabbage], 1),
                            need(&[BoiledWaterCup], 1),
                            spice(OIL, 1, false),
                            spice(SALT, 1, false),
                            spice(&[Ginger], 1, true),
                        ],
                        Some(DinnerPlate),
                        lanes![
                            note("肉菜切丁", Board),
                            note("擀皮、包馅、压边", Rolling),
                            note("煎底、加水盖焖、收干", Pan)
                        ],
                    )
                }
            }

            Self::WhiteCutChicken => {
                const {
                    daily(
                        WhiteCutChicken,
                        needs![
                            need(&[ChickenLeg], 1),
                            need(&[BoiledWaterCup], 2),
                            spice(&[Ginger], 1, false),
                            spice(&[SpringOnion], 1, false),
                            spice(VINEGAR, 1, false),
                            spice(SALT, 1, false),
                            spice(&[PeanutOil], 1, false),
                        ],
                        Some(DinnerPlate),
                        lanes![
                            note("小火浸鸡", Stew),
                            note("熟鸡切件", Board),
                            note("调蘸汁，装盘", Table)
                        ],
                    )
                }
            }

            Self::BeefPotatoStew => {
                const {
                    daily(
                        BeefPotatoStew,
                        needs![
                            need(&[Beef], 1),
                            need(&[Potato], 1),
                            need(&[Onion], 1),
                            need(&[BeefStock], 2),
                            spice(SALT, 1, false),
                            spice(&[Ginger], 1, true),
                        ],
                        Some(Bowl),
                        lanes![note("土豆切块", Board), note("小火炖肉，加入土豆", Stew)],
                    )
                }
            }

            Self::FreshFishPorridge => {
                const {
                    daily(
                        FreshFishPorridge,
                        needs![
                            need(&[Rice], 1),
                            need(&[BoiledWaterCup], 3),
                            need(&[FishMeat], 1),
                            spice(&[Ginger], 1, false),
                            spice(SALT, 1, false),
                            spice(&[SpringOnion], 1, true),
                        ],
                        Some(Bowl),
                        lanes![
                            note("切鱼片和姜丝", Board),
                            note("熬白粥底，再下鱼片", Stew)
                        ],
                    )
                }
            }

            Self::MashedPotatoes => {
                const {
                    daily(
                        MashedPotatoes,
                        needs![need(&[BakedPotato], 1)],
                        Some(Bowl),
                        lanes![note("捣成薯泥，盛碗", Table)],
                    )
                }
            }

            Self::SeasonalFruitPlate => {
                const {
                    daily(
                        SeasonalFruitPlate,
                        needs![need(FRUIT, 1), need(FRUIT, 1)],
                        Some(DinnerPlate),
                        lanes![note("分切果料", Board), note("两种水果分区摆盘", Table)],
                    )
                }
            }

            Self::CucumberSalad => {
                const {
                    daily(
                        CucumberSalad,
                        needs![
                            need(&[Cucumber], 1),
                            spice(SALT, 1, false),
                            spice(&[Garlic], 1, true),
                            spice(&[LightRiceVinegar], 1, true),
                        ],
                        Some(DinnerPlate),
                        lanes![note("黄瓜切片", Board), note("调味拌匀", Table)],
                    )
                }
            }

            Self::BoiledEgg => {
                const {
                    daily(
                        BoiledEgg,
                        needs![need(&[Egg], 1), need(&[BoiledWaterCup], 1)],
                        None,
                        lanes![note("水沸入蛋，煮熟取出", Stew)],
                    )
                }
            }

            Self::SteamedEgg => {
                const {
                    daily(
                        SteamedEgg,
                        needs![
                            need(&[Egg], 1),
                            need(&[BoiledWaterCup], 2),
                            spice(SALT, 1, false),
                            spice(&[SpringOnion], 1, false),
                        ],
                        Some(Bowl),
                        lanes![
                            note("加水调匀蛋液", Table),
                            note("上汽蒸熟，撒葱", Worksite::Steam)
                        ],
                    )
                }
            }

            Self::MushroomSoup => {
                const {
                    daily(
                        MushroomSoup,
                        needs![
                            need(&[WhiteMushroom], 1),
                            need(&[Cabbage], 1),
                            need(&[BoiledWaterCup], 2),
                            spice(SALT, 1, false),
                        ],
                        Some(Bowl),
                        lanes![note("煮熟菇菜，调味盛碗", Stew)],
                    )
                }
            }

            Self::HainanChickenRice => {
                const {
                    Definition {
                        product: HainanChickenRice,
                        needs: needs![
                            need(&[ChickenLeg], 1),
                            need(&[ChickenStock], 2),
                            need(&[BoiledWaterCup], 2),
                            need(&[Rice], 1),
                            spice(&[Ginger], 1, true),
                            spice(&[SpringOnion], 1, true),
                            spice(SALT, 1, false),
                        ],
                        vessel: Some(DinnerPlate),
                        techniques: &[Technique::Heat],
                        perfect_ms: Some(52_000),
                        lanes: lanes![
                            lane(
                                "浸熟鸡腿",
                                Stew,
                                steps![
                                    load(
                                        heat(HeatMedium, None),
                                        needs![need(&[ChickenLeg], 1), need(&[BoiledWaterCup], 2)]
                                    ),
                                    heat(HeatLow, Some(10_000)),
                                    timed(Take, 10_000),
                                ],
                                0,
                            ),
                            lane(
                                "用鸡汤焖饭",
                                Stew,
                                steps![
                                    load(
                                        heat(HeatMedium, None),
                                        needs![need(&[Rice], 1), need(&[ChickenStock], 2)]
                                    ),
                                    timed(Take, 23_000)
                                ],
                                0
                            ),
                            lane("熟鸡切件", Board, steps![cut(&[ChickenLeg], Slice)], 1),
                            lane("鸡肉与米饭合盘", Table, steps![act(Arrange), act(Serve)], 7),
                        ],
                        finish: Finish::ChickenAndRice,
                    }
                }
            }
            Self::SushiPlatter => {
                const {
                    Definition {
                        product: SushiPlatter,
                        vessel: Some(DinnerPlate),
                        needs: needs![
                            need(&[CookedRice], 1),
                            need(&[RoastedFish], 1),
                            need(&[BoiledEgg], 1),
                            need(&[Cucumber], 1),
                            spice(VINEGAR, 1, false),
                            spice(&[RawSugar], 1, false),
                            spice(SALT, 1, false),
                        ],
                        techniques: &[Technique::Cutting, Technique::Assembly],
                        perfect_ms: Some(46_000),
                        lanes: lanes![
                            lane("拌寿司醋饭", Table, steps![act(Mix)], 0),
                            lane(
                                "分切鱼、蛋和黄瓜",
                                Board,
                                steps![
                                    cut(&[RoastedFish], Slice),
                                    cut(&[BoiledEgg], Slice),
                                    cut(&[Cucumber], Shred)
                                ],
                                1
                            ),
                            lane(
                                "握制三对，分区摆盘",
                                Table,
                                steps![
                                    act(Press),
                                    act(Arrange),
                                    act(Press),
                                    act(Arrange),
                                    act(Press),
                                    act(Arrange),
                                    act(Serve),
                                ],
                                3,
                            ),
                        ],
                        finish: Finish::ThreePlateZones,
                    }
                }
            }
            Self::EightTreasureCongee => {
                const {
                    Definition {
                        product: EightTreasureCongee,
                        vessel: Some(Bowl),
                        needs: needs![
                            need(&[Rice], 1),
                            need(&[Wheat], 1),
                            need(&[Soybean], 1),
                            need(&[Bean], 1),
                            need(&[Peanut], 1),
                            sourced(&[DriedFruit], Apple),
                            sourced(&[DriedFruit], Strawberry),
                            spice(&[RawSugar], 1, false),
                            need(&[BoiledWaterCup], 4)
                        ],
                        techniques: &[Technique::Heat],
                        perfect_ms: Some(40_000),
                        lanes: lanes![lane(
                            "煮粥、加果干和糖",
                            Stew,
                            steps![
                                load(
                                    heat(HeatLow, None),
                                    needs![
                                        need(&[Rice], 1),
                                        need(&[Wheat], 1),
                                        need(&[Soybean], 1),
                                        need(&[Bean], 1),
                                        need(&[Peanut], 1),
                                        need(&[BoiledWaterCup], 4)
                                    ]
                                ),
                                load(
                                    timed(Add, 22_000),
                                    needs![
                                        sourced(&[DriedFruit], Apple),
                                        sourced(&[DriedFruit], Strawberry)
                                    ]
                                ),
                                load(timed(Mix, 28_000), needs![need(&[RawSugar], 1)]),
                                timed(Serve, 30_000)
                            ],
                            0
                        )],
                        finish: Finish::Standard,
                    }
                }
            }
            Self::SweetSourRibs => {
                const {
                    Definition {
                        product: SweetSourRibs,
                        vessel: Some(DinnerPlate),
                        needs: needs![
                            need(&[PorkRibs], 1),
                            need(&[BoiledWaterCup], 2),
                            spice(SALT, 1, false),
                            spice(&[Ginger], 1, true),
                            spice(&[RawSugar], 2, false),
                            spice(VINEGAR, 2, false),
                            spice(&[SoySauce], 1, false),
                            spice(OIL, 1, false)
                        ],
                        techniques: &[Technique::Heat],
                        perfect_ms: Some(58_000),
                        lanes: lanes![
                            lane(
                                "肋排分段",
                                Board,
                                steps![cut(&[PorkRibs], CutStyle::Dice)],
                                0
                            ),
                            lane(
                                "加盐、姜煨肋排",
                                Stew,
                                steps![
                                    load(
                                        heat(HeatMedium, None),
                                        needs![need(&[PorkRibs], 1), need(&[BoiledWaterCup], 2)]
                                    ),
                                    timed(Take, 16_000)
                                ],
                                1
                            ),
                            lane("调糖醋汁", Table, steps![act(Mix)], 0),
                            lane(
                                "翻煎、合汁转小火",
                                Pan,
                                steps![
                                    load(heat(HeatHigh, None), needs![need(OIL, 1)]),
                                    timed(Turn, 5_000),
                                    heat(HeatLow, Some(10_000)),
                                    timed(Take, 8_000)
                                ],
                                6
                            ),
                            lane("拌入余醋、装盘", Table, steps![act(Add), act(Serve)], 8),
                        ],
                        finish: Finish::Standard,
                    }
                }
            }
            Self::PanFriedBuns => {
                const {
                    Definition {
                        product: PanFriedBuns,
                        vessel: Some(DinnerPlate),
                        needs: needs![
                            need(&[HalfRisenDough], 1),
                            need(&[Pork], 1),
                            need(&[StockJelly], 1),
                            spice(&[SpringOnion], 1, true),
                            spice(OIL, 1, false),
                            need(&[BoiledWaterCup], 1),
                            spice(SALT, 1, false)
                        ],
                        techniques: &[Technique::Assembly, Technique::Heat],
                        perfect_ms: Some(55_000),
                        lanes: lanes![
                            lane("擀半发面皮", Rolling, steps![act(Press)], 0),
                            lane("猪肉剁馅", Board, steps![cut(&[Pork], CutStyle::Dice)], 0),
                            lane("拌汤冻肉馅、收褶", Table, steps![act(Mix), act(Press)], 3),
                            lane(
                                "煎底、盖焖、收底",
                                Pan,
                                steps![
                                    load(
                                        heat(HeatHigh, None),
                                        needs![
                                            need(&[HalfRisenDough], 1),
                                            need(&[Pork], 1),
                                            need(&[StockJelly], 1)
                                        ]
                                    ),
                                    load(timed(Add, 6_000), needs![need(&[BoiledWaterCup], 1)]),
                                    heat(HeatMedium, Some(18_000)),
                                    timed(Serve, 5_000)
                                ],
                                4
                            )
                        ],
                        finish: Finish::Standard,
                    }
                }
            }
            Self::CenturyEggTofu => {
                const {
                    Definition {
                        product: CenturyEggTofu,
                        vessel: Some(DinnerPlate),
                        needs: needs![
                            need(&[Tofu], 1),
                            need(&[CenturyEgg], 1),
                            spice(&[SpringOnion], 1, true),
                            spice(VINEGAR, 1, false),
                            spice(&[SoySauce], 1, false),
                            spice(&[ScallionOil], 1, false)
                        ],
                        techniques: &[Technique::Cutting],
                        perfect_ms: Some(32_000),
                        lanes: lanes![
                            lane(
                                "豆腐切片、皮蛋切瓣",
                                Board,
                                steps![cut(&[Tofu], Slice), cut(&[CenturyEgg], Slice)],
                                0
                            ),
                            lane(
                                "豆腐居中，排蛋浇汁",
                                Table,
                                steps![act(Mix), act(Arrange), act(Arrange), act(Add), act(Serve)],
                                1
                            )
                        ],
                        finish: Finish::TofuPlating,
                    }
                }
            }
            Self::LanzhouBeefNoodles => {
                const {
                    Definition {
                        product: LanzhouBeefNoodles,
                        vessel: Some(Bowl),
                        needs: needs![
                            need(&[DirectDough], 1),
                            sourced(&[RoastedMeat], Beef),
                            need(&[BeefStock], 2),
                            need(&[BoiledWaterCup], 2),
                            spice(&[SpringOnion], 1, true),
                            spice(SALT, 1, false),
                            spice(&[ChiliOil], 1, false)
                        ],
                        techniques: &[Technique::Assembly],
                        perfect_ms: Some(49_000),
                        lanes: lanes![
                            lane("拉面", Rolling, steps![act(Press)], 0),
                            lane("熟牛肉切片", Board, steps![cut(&[RoastedMeat], Slice)], 0),
                            lane(
                                "甲锅复热牛汤",
                                Stew,
                                steps![
                                    load(heat(HeatMedium, None), needs![need(&[BeefStock], 2)]),
                                    timed(Take, 18_000)
                                ],
                                0
                            ),
                            lane(
                                "乙锅煮面、捞出",
                                Stew,
                                steps![
                                    load(
                                        heat(HeatHigh, None),
                                        needs![need(&[DirectDough], 1), need(&[BoiledWaterCup], 2)]
                                    ),
                                    timed(Take, 10_000)
                                ],
                                1
                            ),
                            lane(
                                "合汤摆肉淋辣油",
                                Table,
                                steps![act(Arrange), act(Serve)],
                                15
                            )
                        ],
                        finish: Finish::StockAndNoodles,
                    }
                }
            }
            Self::Burger => {
                const {
                    Definition {
                        product: Burger,
                        vessel: Some(DinnerPlate),
                        needs: needs![
                            need(&[BeefPatty], 1),
                            need(&[Cabbage], 1),
                            need(&[Bread], 1),
                            spice(&[BurgerSauce], 1, false),
                        ],
                        techniques: &[Technique::Assembly, Technique::Turning],
                        perfect_ms: Some(55_000),
                        lanes: lanes![
                            lane(
                                "切菜、横切面包",
                                Board,
                                steps![cut(&[Cabbage], Shred), cut(&[Bread], Slice)],
                                0
                            ),
                            lane(
                                "煎肉饼，翻面",
                                Pan,
                                steps![
                                    load(heat(HeatHigh, None), needs![need(&[BeefPatty], 1)]),
                                    timed(Turn, 13_000),
                                    heat(HeatLow, Some(20_000)),
                                    timed(Brush, 2_000),
                                    timed(Turn, 4_000),
                                    timed(Brush, 6_000),
                                    timed(Take, 11_500),
                                ],
                                0,
                            ),
                            lane(
                                "复烤两片面包",
                                Oven,
                                steps![
                                    load(heat(Bake, None), needs![need(&[Bread], 1)]),
                                    timed(Take, 13_000)
                                ],
                                1
                            ),
                            lane(
                                "加酱、叠放、压制、装盘",
                                Table,
                                steps![
                                    act(Arrange),
                                    act(Arrange),
                                    act(Arrange),
                                    act(Arrange),
                                    act(Press),
                                    act(Serve),
                                ],
                                7,
                            ),
                        ],
                        finish: Finish::ToastAndPatty,
                    }
                }
            }
        }
    }

    pub fn routine_variant(self) -> Option<Definition> {
        if self == Self::BeefCurryRice {
            return Some(kitchen_menu::CURRY_FROM_STEW);
        }

        (self == Self::HainanChickenRice).then_some(
            const {
                let mut definition = daily(
                    Item::HainanChickenRice,
                    needs![
                        need(&[Item::WhiteCutChicken], 1),
                        need(&[Item::Rice], 1),
                        need(&[Item::ChickenStock], 2),
                    ],
                    None,
                    lanes![
                        note("鸡汤焖饭", Worksite::Stew),
                        note("白切鸡与米饭合盘", Worksite::Table)
                    ],
                );
                definition.techniques = &[Technique::Heat];
                definition
            },
        )
    }
}

const fn daily(
    product: Item,
    needs: &'static [Need],
    vessel: Option<Item>,
    lanes: &'static [Lane],
) -> Definition {
    Definition {
        product,
        needs,
        vessel,
        lanes,
        techniques: &[],
        perfect_ms: None,
        finish: Finish::Standard,
    }
}

/// Raw stage only. Poached legs and measured spices come from their own operations.
pub fn can_cut_raw(item: Item) -> bool {
    matches!(
        item,
        Item::Apple
            | Item::Strawberry
            | Item::Watermelon
            | Item::PorkRibs
            | Item::LeanPork
            | Item::PorkBelly
            | Item::BeefBrisket
            | Item::CleanedWholeFish
            | Item::RawChicken
            | Item::Mutton
            | Item::Onion
            | Item::CookedHam
            | Item::WhiteMushroom
            | Item::Tomato
            | Item::Tofu
            | Item::CenturyEgg
            | Item::Pork
            | Item::Beef
            | Item::Potato
            | Item::Carrot
            | Item::Cabbage
            | Item::Cucumber
            | Item::Bread
            | Item::FishMeat
            | Item::RoastedMeat
            | Item::WhiteCutChicken
            | Item::BoiledEgg
            | Item::RoastedFish
    )
}
