//! T1 menu with shared trays, simultaneous stations and optional seasoning order.
use super::*;
use Beat::*;
use CutStyle::{Dice, Shred, Slice};
use Item::*;
use Worksite::{Basin, Board, Oven, Pan, Rolling, Skewers, Stew, Table};

const WATER: Need = need(&[BoiledWaterCup], 1);
const TWO_WATER: Need = need(&[BoiledWaterCup], 2);
const SUGAR: Need = spice(&[RawSugar], 1, false);
const OILED: Need = spice(OIL, 1, false);
const PLANT_OIL: Need = spice(&[PeanutOil], 1, false);
const FAT: Need = spice(&[RenderedAnimalOil], 1, false);
const SALTED: Need = spice(SALT, 1, false);
const TRAY: Need = need(&[BakingTray], 1);
const DIRECT: Need = need(&[DirectDough], 1);
const SCALLION: Need = spice(&[SpringOnion], 1, true);
const SOY: Need = spice(&[SoySauce], 1, false);
const PASTE: Need = spice(&[SoyBeanPaste], 1, false);
const FLOUR: Need = need(&[FineFlour], 1);
const MILK: Need = need(&[MilkCup], 1);
const EGG: Need = need(&[Egg], 1);
const MINCE: Need = need(&[MincedPork], 1);
const SEASON: Need = spice(VINEGAR, 1, false);
const HEAT: &[Technique] = &[Technique::Heat];
const SHAPE: &[Technique] = &[Technique::Assembly];
const TURN: &[Technique] = &[Technique::Turning];
const fn dish(
    product: Item,
    needs: &'static [Need],
    vessel: Item,
    techniques: &'static [Technique],
    seconds: u32,
    lanes: &'static [Lane],
    finish: Finish,
) -> Definition {
    Definition {
        product,
        needs,
        vessel: Some(vessel),
        techniques,
        perfect_ms: Some(seconds * 1000),
        lanes,
        finish,
    }
}
const fn start(beat: Beat, items: &'static [Need]) -> Step {
    load(heat(beat, None), items)
}
const fn title(action: &'static str, step: Step) -> Step {
    Step {
        action: Some(action),
        ..step
    }
}
macro_rules! baking {
    ($setting:ident,$temp:literal,$items:expr,$seconds:literal,$mask:literal) => {
        lane(
            $temp,
            Oven,
            steps![
                title($temp, start($setting, $items)),
                title("取烤盘", timed(Take, $seconds * 1000))
            ],
            $mask,
        )
    };
}
const fn plate(mask: u8) -> Lane {
    lane("移盘出餐", Table, steps![act(Serve)], mask)
}
pub(super) const CURRY_FROM_STEW: Definition = Definition {
    techniques: HEAT,
    ..daily(
        BeefCurryRice,
        needs![
            need(&[BeefPotatoStew], 1),
            need(&[CookedRice], 1),
            need(&[CurryPowder], 1),
            FLOUR
        ],
        Some(DinnerPlate),
        lanes![note("炖肉加粉收浓", Stew), note("浇在饭边", Table)],
    )
};

pub(super) const BEEF_CURRY_RICE: Definition = dish(
    BeefCurryRice,
    needs![
        need(&[Beef], 1),
        need(&[Rice], 1),
        need(&[BoiledWaterCup], 4),
        need(&[Carrot], 1),
        need(&[Onion], 1),
        need(&[CurryPowder], 1),
        FLOUR,
        PLANT_OIL,
        SALTED
    ],
    DinnerPlate,
    HEAT,
    60,
    lanes![
        lane(
            "切牛肉和蔬菜",
            Board,
            steps![
                cut(&[Beef], Dice),
                cut(&[Carrot], Dice),
                cut(&[Onion], Dice)
            ],
            0
        ),
        lane(
            "另锅焖饭",
            Stew,
            steps![
                start(HeatMedium, needs![need(&[Rice], 1), TWO_WATER]),
                timed(Take, 23000)
            ],
            0
        ),
        lane("调粉浆", Table, steps![act(Mix)], 0),
        lane(
            "煸香、加汤焖煮",
            Stew,
            steps![
                start(
                    HeatMedium,
                    needs![
                        need(&[Beef], 1),
                        need(&[Carrot], 1),
                        need(&[Onion], 1),
                        need(&[CurryPowder], 1)
                    ]
                ),
                title("加汤转小火", load(heat(HeatLow, Some(6000)), needs![WATER])),
                title("开盖收汁", heat(HeatMedium, Some(16000))),
                title("倒入粉浆", act(Add)),
                timed(Take, 6000)
            ],
            5
        ),
        lane("饭边浇汁", Table, steps![act(Arrange), act(Serve)], 15)
    ],
    Finish::CurryAtEdge,
);

pub(super) const CUMIN_LAMB: Definition = dish(
    CuminLamb,
    needs![
        need(&[Mutton], 1),
        spice(&[Cumin], 1, false),
        SALTED,
        need(&[Onion], 1),
        OILED
    ],
    DinnerPlate,
    TURN,
    45,
    lanes![
        lane(
            "切肉块与洋葱",
            Board,
            steps![cut(&[Mutton], Dice), cut(&[Onion], Slice)],
            0
        ),
        lane("穿串抹油", Table, steps![act(Arrange), act(Brush)], 1),
        lane(
            "翻串、撒料",
            Skewers,
            steps![
                title(
                    "上架",
                    start(HeatMedium, needs![need(&[Mutton], 1), need(&[Onion], 1)])
                ),
                timed(Turn, 6000),
                timed(Turn, 12000),
                title("撒盐和孜然", timed(Add, 15000)),
                title("取串", timed(Serve, 18000))
            ],
            2
        )
    ],
    Finish::Standard,
);

pub(super) const SWEET_SOUR_FISH: Definition = dish(
    SweetSourFish,
    needs![
        need(&[CleanedWholeFish], 1),
        SEASON,
        SUGAR,
        SOY,
        need(&[PotatoStarch], 1),
        WATER,
        OILED,
        spice(&[Ginger], 1, true)
    ],
    DinnerPlate,
    HEAT,
    44,
    lanes![
        lane(
            "整鱼划刀",
            Board,
            steps![cut(&[CleanedWholeFish], Slice)],
            0
        ),
        lane("调糖醋芡汁", Table, steps![act(Mix)], 0),
        lane(
            "翻煎、合汁",
            Pan,
            steps![
                start(HeatMedium, needs![need(&[CleanedWholeFish], 1)]),
                timed(Turn, 8000),
                title("倒汁转小火", heat(HeatLow, Some(15000))),
                timed(Serve, 5000)
            ],
            3
        )
    ],
    Finish::AgedVinegar,
);

pub(super) const APPLE_PIE: Definition = dish(
    ApplePie,
    needs![
        need(&[FineFlour], 2),
        FAT,
        WATER,
        need(&[Apple], 2),
        SUGAR,
        TRAY
    ],
    DinnerPlate,
    HEAT,
    62,
    lanes![
        lane("拌酥面坯", Basin, steps![act(Mix)], 0),
        lane("擀底与盖", Rolling, steps![act(Press), act(Press)], 1),
        lane(
            "切两枚苹果",
            Board,
            steps![Step {
                cut: Some(CutSpec {
                    accepts: &[Apple],
                    style: Slice,
                    count: 2
                }),
                ..act(Beat::Cut)
            }],
            0
        ),
        lane(
            "拌糖、铺馅封边",
            Table,
            steps![act(Mix), act(Arrange), act(Press)],
            6
        ),
        baking!(
            Bake,
            "中档烤派",
            needs![need(&[Apple], 2), need(&[FineFlour], 2), WATER, TRAY],
            23,
            8
        ),
        plate(16)
    ],
    Finish::Standard,
);

pub(super) const CHEESECAKE: Definition = dish(
    Cheesecake,
    needs![
        need(&[FreshCheese], 2),
        EGG,
        SUGAR,
        MILK,
        need(&[BreadCrumbs], 1),
        FAT,
        TRAY
    ],
    DinnerPlate,
    HEAT,
    50,
    lanes![
        lane("压实饼屑底", Table, steps![act(Press)], 0),
        lane("调乳酪糊", Basin, steps![act(Mix)], 0),
        lane("装入烤盘", Table, steps![act(Arrange)], 3),
        baking!(
            BakeLow,
            "低档烤糕",
            needs![
                need(&[FreshCheese], 2),
                EGG,
                MILK,
                need(&[BreadCrumbs], 1),
                TRAY
            ],
            22,
            4
        ),
        lane("静置后脱模", Table, steps![act(Arrange), act(Serve)], 8)
    ],
    Finish::Standard,
);

pub(super) const FRUIT_CAKE: Definition = dish(
    FruitCake,
    needs![
        FLOUR,
        EGG,
        SUGAR,
        MILK,
        OILED,
        need(&[Strawberry], 1),
        need(&[Apple], 1),
        need(&[FreshCheese], 1),
        TRAY
    ],
    DinnerPlate,
    SHAPE,
    50,
    lanes![
        lane("拌糕糊", Basin, steps![act(Mix)], 0),
        baking!(Bake, "中档烤糕", needs![FLOUR, MILK, EGG, TRAY], 20, 1),
        lane(
            "分切两种水果",
            Board,
            steps![cut(&[Strawberry], Slice), cut(&[Apple], Slice)],
            0
        ),
        lane(
            "冷却抹酪摆果",
            Table,
            steps![
                title("抹鲜奶酪", act(Mix)),
                title("放草莓", act(Arrange)),
                title("放苹果", act(Arrange)),
                title("放草莓", act(Arrange)),
                act(Serve)
            ],
            6
        )
    ],
    Finish::TwoFruitTopping,
);

pub(super) const SHEPHERDS_PIE: Definition = dish(
    ShepherdsPie,
    needs![
        need(&[Mutton], 1),
        need(&[Carrot], 1),
        need(&[Onion], 1),
        need(&[MashedPotatoes], 2),
        need(STOCK, 1),
        SALTED,
        OILED,
        TRAY
    ],
    DinnerPlate,
    HEAT,
    75,
    lanes![
        lane(
            "肉菜切丁",
            Board,
            steps![
                cut(&[Mutton], Dice),
                cut(&[Carrot], Dice),
                cut(&[Onion], Dice)
            ],
            0
        ),
        lane(
            "加汤收干肉馅",
            Pan,
            steps![
                start(
                    HeatMedium,
                    needs![need(&[Mutton], 1), need(&[Carrot], 1), need(&[Onion], 1)]
                ),
                title("加高汤", load(timed(Add, 7000), needs![need(STOCK, 1)])),
                timed(Take, 15000)
            ],
            1
        ),
        lane("铺馅覆薯泥", Table, steps![act(Arrange), act(Press)], 2),
        baking!(
            Bake,
            "中档烤派",
            needs![need(&[MashedPotatoes], 2), TRAY],
            20,
            4
        ),
        plate(8)
    ],
    Finish::Standard,
);
pub(super) const PIZZA: Definition = dish(
    Pizza,
    needs![
        need(&[RisenDough], 1),
        spice(&[TomatoSauce], 1, false),
        need(&[AgedCheese], 1),
        need(&[WhiteMushroom], 1),
        need(&[CookedHam], 1),
        OILED,
        TRAY
    ],
    DinnerPlate,
    &[Technique::Assembly, Technique::Heat],
    55,
    lanes![
        lane("擀面饼", Rolling, steps![act(Press)], 0),
        lane(
            "切菇片与火腿",
            Board,
            steps![cut(&[WhiteMushroom], Slice), cut(&[CookedHam], Slice)],
            0
        ),
        lane(
            "抹酱铺料",
            Table,
            steps![act(Brush), act(Arrange), act(Arrange)],
            3
        ),
        baking!(
            BakeHigh,
            "高档烤披萨",
            needs![
                need(&[RisenDough], 1),
                need(&[AgedCheese], 1),
                need(&[WhiteMushroom], 1),
                need(&[CookedHam], 1),
                TRAY
            ],
            17,
            4
        ),
        plate(8)
    ],
    Finish::Standard,
);

pub(super) const SOUP_DUMPLINGS: Definition = dish(
    SoupDumplings,
    needs![
        DIRECT,
        need(&[Pork], 1),
        need(&[StockJelly], 1),
        spice(&[Ginger], 1, true),
        SALTED,
        TWO_WATER
    ],
    DinnerPlate,
    SHAPE,
    50,
    lanes![
        lane("擀薄皮", Rolling, steps![act(Press)], 0),
        lane("剁肉馅", Board, steps![cut(&[Pork], Dice)], 0),
        lane("拌汤冻封口", Table, steps![act(Mix), act(Press)], 3),
        lane(
            "上汽蒸包",
            Worksite::Steam,
            steps![
                title("烧水上汽", start(HeatHigh, needs![TWO_WATER])),
                title(
                    "入屉蒸包",
                    load(
                        heat(Beat::Steam, Some(3000)),
                        needs![DIRECT, need(&[Pork], 1), need(&[StockJelly], 1)]
                    )
                ),
                timed(Serve, 18000)
            ],
            4
        )
    ],
    Finish::Standard,
);
pub(super) const SCALLION_PANCAKE: Definition = dish(
    ScallionPancake,
    needs![
        DIRECT,
        spice(&[SpringOnion], 1, false),
        spice(&[ScallionOil], 1, false),
        SALTED
    ],
    DinnerPlate,
    TURN,
    37,
    lanes![
        lane(
            "擀皮抹油卷叠",
            Rolling,
            steps![
                act(Press),
                act(Brush),
                title("撒葱卷叠", act(Add)),
                act(Press)
            ],
            0
        ),
        lane(
            "两面翻烙",
            Pan,
            steps![
                start(HeatMedium, needs![DIRECT]),
                timed(Turn, 7000),
                timed(Serve, 14000)
            ],
            1
        )
    ],
    Finish::Standard,
);
pub(super) const DAN_DAN_NOODLES: Definition = dish(
    DanDanNoodles,
    needs![
        DIRECT,
        MINCE,
        PASTE,
        spice(&[ChiliOil], 2, false),
        SOY,
        TWO_WATER,
        SCALLION
    ],
    Bowl,
    SHAPE,
    45,
    lanes![
        lane("拉面", Rolling, steps![act(Press)], 0),
        lane(
            "炒香肉臊",
            Pan,
            steps![
                start(HeatMedium, needs![MINCE]),
                title("加黄豆酱", timed(Add, 5000)),
                timed(Take, 9000)
            ],
            0
        ),
        lane("调红油碗底", Table, steps![act(Mix)], 0),
        lane(
            "下面、捞出",
            Stew,
            steps![
                title("沸水下面", start(HeatHigh, needs![DIRECT, TWO_WATER])),
                title("捞面", timed(Take, 9000))
            ],
            1
        ),
        lane(
            "沥面、拌汁铺臊",
            Table,
            steps![title("拌余下红油", act(Add)), act(Arrange), act(Serve)],
            15
        )
    ],
    Finish::SeasonBeforeBoiling,
);

pub(super) const ZHAJIANG_NOODLES: Definition = dish(
    ZhajiangNoodles,
    needs![
        DIRECT,
        MINCE,
        PASTE,
        need(&[Cucumber], 1),
        need(&[Carrot], 1),
        need(&[BoiledWaterCup], 3),
        OILED
    ],
    Bowl,
    &[Technique::Cutting, Technique::Heat],
    65,
    lanes![
        lane("擀面片", Rolling, steps![act(Press)], 0),
        lane(
            "切面与两色菜码",
            Board,
            steps![
                cut(&[DirectDough], Shred),
                cut(&[Cucumber], Shred),
                cut(&[Carrot], Shred)
            ],
            1
        ),
        lane(
            "煸肉熬酱",
            Pan,
            steps![
                start(HeatMedium, needs![MINCE]),
                title("加酱转小火", load(heat(HeatLow, Some(5000)), needs![WATER])),
                timed(Take, 12000)
            ],
            0
        ),
        lane(
            "煮面、捞面",
            Stew,
            steps![
                Step {
                    after: Some((1, 1)),
                    ..start(HeatHigh, needs![DIRECT, TWO_WATER])
                },
                timed(Take, 10000)
            ],
            0
        ),
        lane(
            "浇酱分放菜码",
            Table,
            steps![act(Arrange), act(Arrange), act(Serve)],
            15
        )
    ],
    Finish::GarnishWhileSimmering,
);

pub(super) const OIL_SPLASHED_NOODLES: Definition = dish(
    OilSplashedNoodles,
    needs![
        DIRECT,
        TWO_WATER,
        spice(&[Garlic], 1, false),
        spice(&[DriedChili], 1, false),
        SCALLION,
        PLANT_OIL,
        SEASON,
        SALTED
    ],
    Bowl,
    &[Technique::Cutting],
    55,
    lanes![
        lane("擀面片", Rolling, steps![act(Press)], 0),
        lane(
            "宽面与蒜椒碎",
            Board,
            steps![
                cut(&[DirectDough], Slice),
                cut(&[Garlic], Dice),
                cut(&[DriedChili], Dice)
            ],
            1
        ),
        lane(
            "煮面、捞面",
            Stew,
            steps![
                Step {
                    after: Some((1, 1)),
                    ..start(HeatHigh, needs![DIRECT, TWO_WATER])
                },
                timed(Take, 10000)
            ],
            0
        ),
        lane("铺蒜椒葱", Table, steps![act(Arrange)], 6),
        lane(
            "烧热花生油",
            Pan,
            steps![
                title("热油", start(HeatHigh, needs![need(&[PeanutOil], 1)])),
                title("取油", timed(Take, 6000))
            ],
            0
        ),
        lane(
            "泼油调味",
            Table,
            steps![title("泼油", act(Add)), act(Serve)],
            24
        )
    ],
    Finish::HotOilFinish,
);
