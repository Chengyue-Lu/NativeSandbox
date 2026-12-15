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
            Self::Cut => "沿引导线切配",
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
    pub(crate) before: u8,
    pub(crate) loads: &'static [Need],
}

const fn act(beat: Beat) -> Step {
    Step {
        beat,
        at_ms: None,
        new_phase: false,
        cut: None,
        before: 0,
        loads: &[],
    }
}

const fn timed(beat: Beat, at_ms: u32) -> Step {
    Step {
        beat,
        at_ms: Some(at_ms),
        new_phase: false,
        cut: None,
        before: 0,
        loads: &[],
    }
}

const fn heat(beat: Beat, at_ms: Option<u32>) -> Step {
    Step {
        beat,
        at_ms,
        new_phase: true,
        cut: None,
        before: 0,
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

const fn after(step: Step, before: u8) -> Step {
    Step { before, ..step }
}

#[derive(Clone, Copy, Debug)]
pub struct Lane {
    pub site: Worksite,
    pub steps: &'static [Step],
    /// Bit mask of lanes that must be complete before this lane accepts work.
    pub before: u8,
}

const fn lane(site: Worksite, steps: &'static [Step], before: u8) -> Lane {
    Lane {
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

    /// Standard single-serving replication time, in milliseconds, from the chapter timing table.
    pub const fn replication_ms(self, use_prepared: bool) -> Option<u64> {
        if use_prepared {
            return match self {
                Self::HainanChickenRice => Some(27_000),
                _ => None,
            };
        }
        Some(
            1_000
                * match self {
                    Self::GrainBeanBowl => 28,
                    Self::MeatWrap => 22,
                    Self::Potstickers => 47,
                    Self::WhiteCutChicken => 40,
                    Self::BeefPotatoStew => 30,
                    Self::FreshFishPorridge => 28,
                    Self::MashedPotatoes => 5,
                    Self::SeasonalFruitPlate => 15,
                    Self::CucumberSalad => 13,
                    Self::BoiledEgg => 12,
                    Self::SteamedEgg => 20,
                    Self::MushroomSoup => 17,
                    Self::HainanChickenRice => 42,
                    Self::SushiPlatter => 41,
                    Self::Burger => 48,
                },
        )
    }

    pub fn for_product(product: Item) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|recipe| recipe.definition().product == product)
    }

    pub const fn definition(self) -> Definition {
        use Beat::*;
        use CutStyle::{Dice, Shred, Slice};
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
                        lanes![
                            lane(Board, steps![cut(&[Carrot, Cabbage], Shred)], 0),
                            lane(
                                Stew,
                                steps![
                                    load(
                                        heat(HeatMedium, None),
                                        needs![
                                            need(&[Carrot, Cabbage], 1),
                                            need(&[Bean], 1),
                                            need(&[BoiledWaterCup], 1)
                                        ]
                                    ),
                                    load(
                                        heat(Add, Some(15_000)),
                                        needs![need(&[CookedRice], 1), spice(SALT, 1, false)]
                                    ),
                                    timed(Serve, 3_000),
                                ],
                                1,
                            ),
                        ],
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
                            lane(
                                Board,
                                steps![
                                    cut(&[RoastedMeat, WhiteCutChicken], Slice),
                                    cut(VEGETABLE, Slice)
                                ],
                                0
                            ),
                            lane(Table, steps![act(Arrange), act(Press), act(Serve)], 1)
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
                            lane(Board, steps![cut(&[Pork], Dice), cut(&[Cabbage], Dice)], 0),
                            lane(Rolling, steps![act(Press), act(Arrange)], 1),
                            lane(
                                Pan,
                                steps![
                                    load(
                                        heat(HeatHigh, None),
                                        needs![
                                            need(&[DirectDough], 1),
                                            need(&[Pork], 1),
                                            need(&[Cabbage], 1),
                                            spice(OIL, 1, false)
                                        ]
                                    ),
                                    load(
                                        heat(Add, Some(6_000)),
                                        needs![need(&[BoiledWaterCup], 1)]
                                    ),
                                    heat(HeatMedium, Some(9_000)),
                                    timed(Serve, 4_000),
                                ],
                                3,
                            ),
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
                            need(&[BoiledWaterCup], 3),
                            spice(&[Ginger], 1, false),
                            spice(&[SpringOnion], 1, false),
                            spice(VINEGAR, 1, false),
                            spice(SALT, 1, false),
                            spice(&[PeanutOil], 1, false),
                        ],
                        Some(DinnerPlate),
                        lanes![
                            lane(
                                Stew,
                                steps![
                                    load(
                                        heat(HeatLow, None),
                                        needs![need(&[ChickenLeg], 1), need(&[BoiledWaterCup], 3)]
                                    ),
                                    timed(Take, 22_000)
                                ],
                                0
                            ),
                            lane(Board, steps![cut(&[ChickenLeg], Slice)], 1),
                            lane(Table, steps![act(Mix), act(Serve)], 3),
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
                        lanes![
                            lane(Board, steps![cut(&[Potato], Dice)], 0),
                            lane(
                                Stew,
                                steps![
                                    load(
                                        heat(HeatLow, None),
                                        needs![
                                            need(&[Beef], 1),
                                            need(&[Onion], 1),
                                            need(&[BeefStock], 2)
                                        ]
                                    ),
                                    load(after(timed(Add, 16_000), 1), needs![need(&[Potato], 1)]),
                                    timed(Serve, 28_000),
                                ],
                                0,
                            ),
                        ],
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
                            lane(
                                Board,
                                steps![cut(&[FishMeat], Slice), cut(&[Ginger], Shred)],
                                0
                            ),
                            lane(
                                Stew,
                                steps![
                                    load(
                                        heat(HeatLow, None),
                                        needs![need(&[Rice], 1), need(&[BoiledWaterCup], 3)]
                                    ),
                                    after(heat(HeatHigh, Some(18_000)), 1),
                                    load(
                                        timed(Add, 3_000),
                                        needs![need(&[FishMeat], 1), spice(&[Ginger], 1, false)]
                                    ),
                                    timed(Serve, 7_000),
                                ],
                                0,
                            ),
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
                        lanes![lane(
                            Table,
                            steps![heat(Press, None), timed(Serve, 3_000)],
                            0
                        )],
                    )
                }
            }

            Self::SeasonalFruitPlate => {
                const {
                    daily(
                        SeasonalFruitPlate,
                        needs![need(FRUIT, 1), need(FRUIT, 1)],
                        Some(DinnerPlate),
                        lanes![
                            lane(Board, steps![cut(FRUIT, Slice)], 0),
                            lane(Table, steps![act(Arrange), act(Arrange), act(Serve)], 1),
                        ],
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
                        lanes![
                            lane(Board, steps![cut(&[Cucumber], Slice)], 0),
                            lane(Table, steps![act(Mix), act(Serve)], 1)
                        ],
                    )
                }
            }

            Self::BoiledEgg => {
                const {
                    daily(
                        BoiledEgg,
                        needs![need(&[Egg], 1), need(&[BoiledWaterCup], 1)],
                        None,
                        lanes![lane(
                            Stew,
                            steps![
                                load(
                                    heat(HeatMedium, None),
                                    needs![need(&[Egg], 1), need(&[BoiledWaterCup], 1)]
                                ),
                                timed(Serve, 10_000)
                            ],
                            0,
                        )],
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
                            lane(Table, steps![act(Mix)], 0),
                            lane(
                                Worksite::Steam,
                                steps![
                                    load(
                                        heat(Steam, None),
                                        needs![need(&[Egg], 1), need(&[BoiledWaterCup], 2)]
                                    ),
                                    timed(Serve, 12_000)
                                ],
                                1,
                            ),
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
                        lanes![lane(
                            Stew,
                            steps![
                                load(
                                    heat(HeatMedium, None),
                                    needs![
                                        need(&[WhiteMushroom], 1),
                                        need(&[Cabbage], 1),
                                        need(&[BoiledWaterCup], 2)
                                    ]
                                ),
                                timed(Serve, 14_000)
                            ],
                            0,
                        )],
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
                            lane(Board, steps![cut(&[ChickenLeg], Slice)], 1),
                            lane(Table, steps![act(Arrange), act(Serve)], 7),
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
                            lane(Table, steps![act(Mix)], 0),
                            lane(
                                Board,
                                steps![
                                    cut(&[RoastedFish], Slice),
                                    cut(&[BoiledEgg], Slice),
                                    cut(&[Cucumber], Shred)
                                ],
                                1
                            ),
                            lane(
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
                                Board,
                                steps![cut(&[Cabbage], Shred), cut(&[Bread], Slice)],
                                0
                            ),
                            lane(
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
                                Oven,
                                steps![
                                    load(heat(Bake, None), needs![need(&[Bread], 1)]),
                                    timed(Take, 13_000)
                                ],
                                1
                            ),
                            lane(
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
                        lane(
                            Worksite::Stew,
                            steps![
                                load(
                                    heat(Beat::HeatMedium, None),
                                    needs![need(&[Item::Rice], 1), need(&[Item::ChickenStock], 2)]
                                ),
                                timed(Beat::Take, 23_000)
                            ],
                            0,
                        ),
                        lane(
                            Worksite::Table,
                            steps![act(Beat::Arrange), act(Beat::Serve)],
                            1
                        ),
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
