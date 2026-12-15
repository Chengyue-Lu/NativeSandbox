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
    Oven,
}

impl Worksite {
    pub const fn fixture(self) -> Option<Fixture> {
        match self {
            Self::Table => None,
            Self::Board => Some(Fixture::Board),
            Self::Rolling => Some(Fixture::Rolling),
            Self::Stew | Self::Steam => Some(Fixture::Stew),
            Self::Pan => Some(Fixture::Grill),
            Self::Oven => Some(Fixture::Oven),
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
            Self::Bake => "开始烘烤",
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
    }
}

const fn timed(beat: Beat, at_ms: u32) -> Step {
    Step {
        beat,
        at_ms: Some(at_ms),
        new_phase: false,
        cut: None,
        loads: &[],
    }
}

const fn heat(beat: Beat, at_ms: Option<u32>) -> Step {
    Step {
        beat,
        at_ms,
        new_phase: true,
        cut: None,
        loads: &[],
    }
}

const fn cut(accepts: &'static [Item], style: CutStyle) -> Step {
    Step {
        cut: Some(CutSpec { accepts, style }),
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
}

const fn need(options: &'static [Item], count: u16) -> Need {
    Need {
        options,
        count,
        optional: false,
        measure: Measure::Piece,
    }
}

const fn spice(options: &'static [Item], count: u16, optional: bool) -> Need {
    Need {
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
}

#[derive(Clone, Copy, Debug)]
pub enum Finish {
    Standard,
    ChickenAndRice,
    ThreePlateZones,
    ToastAndPatty,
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
    ];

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
