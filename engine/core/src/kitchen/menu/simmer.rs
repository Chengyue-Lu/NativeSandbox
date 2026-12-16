//! Timed patterns for the pot, steamer and tofu dishes. The sequence inside a
//! pan is local to its clock. Only actual material handoffs add dependencies.
use super::*;
use Beat::*;
use CutStyle::{Dice, Slice};
use Item::*;
use Worksite::{Board, Pan, Stew, Table};
const WATER: Need = need(&[BoiledWaterCup], 2);
const GINGER: Need = spice(&[Ginger], 1, true);
const ONION: Need = spice(&[SpringOnion], 1, true);
const SALTED: Need = spice(SALT, 1, false);
const WINE: Need = spice(&[RiceWine], 1, false);
const OILED: Need = spice(OIL, 1, false);
const SOY: Need = spice(&[SoySauce], 1, false);
const fn named(action: &'static str, step: Step) -> Step {
    Step {
        action: Some(action),
        ..step
    }
}
const fn after(lane: u8, n: u8, step: Step) -> Step {
    Step {
        after: Some((lane, n)),
        ..step
    }
}
const fn pot(
    product: Item,
    needs: &'static [Need],
    vessel: Item,
    seconds: u32,
    lanes: &'static [Lane],
    finish: Finish,
) -> Definition {
    Definition {
        product,
        needs,
        vessel: Some(vessel),
        techniques: &[Technique::Heat],
        perfect_ms: Some(seconds * 1000),
        lanes,
        finish,
    }
}

pub(super) const PORK_CONGEE: Definition = pot(
    CenturyEggPorkCongee,
    needs![
        need(&[Rice], 1),
        need(&[BoiledWaterCup], 3),
        need(&[LeanPork], 1),
        need(&[CenturyEgg], 1),
        ONION,
        SALTED
    ],
    Bowl,
    40,
    lanes![
        lane(
            "切肉片与皮蛋",
            Board,
            steps![cut(&[LeanPork], Slice), cut(&[CenturyEgg], Slice)],
            0
        ),
        lane(
            "熬粥，先肉后蛋",
            Stew,
            steps![
                load(
                    heat(HeatLow, None),
                    needs![need(&[Rice], 1), need(&[BoiledWaterCup], 3)]
                ),
                after(
                    0,
                    1,
                    named(
                        "下肉片",
                        load(timed(Add, 14000), needs![need(&[LeanPork], 1)])
                    )
                ),
                after(
                    0,
                    2,
                    named(
                        "下皮蛋",
                        load(heat(Add, Some(20000)), needs![need(&[CenturyEgg], 1)])
                    )
                ),
                named("调味盛碗", timed(Serve, 4000))
            ],
            0
        )
    ],
    Finish::WithinPhase(4000),
);

pub(super) const CLAYPOT: Definition = pot(
    ClaypotRice,
    needs![
        need(&[Rice], 1),
        WATER,
        need(&[CookedHam], 1),
        need(&[TenderBeanPod], 1),
        SOY,
        OILED
    ],
    Bowl,
    42,
    lanes![lane(
        "焖饭铺料煎锅巴",
        Stew,
        steps![
            load(heat(HeatMedium, None), needs![need(&[Rice], 1), WATER]),
            named(
                "铺火腿豆荚",
                load(
                    timed(Add, 12000),
                    needs![need(&[CookedHam], 1), need(&[TenderBeanPod], 1)]
                )
            ),
            named("淋油转小火", heat(HeatLow, Some(18000))),
            named("盛饭淋汁", timed(Serve, 9000))
        ],
        0
    )],
    Finish::Standard,
);

pub(super) const CHICKEN: Definition = pot(
    YellowBraisedChicken,
    needs![
        need(&[RawChicken], 1),
        need(&[Potato], 1),
        need(&[WhiteMushroom], 1),
        GINGER,
        spice(&[SoyBeanPaste], 1, false),
        WINE,
        need(&[ChickenStock], 2)
    ],
    Bowl,
    47,
    lanes![
        lane(
            "鸡块薯块与菇片",
            Board,
            steps![
                cut(&[RawChicken], Dice),
                cut(&[Potato], Dice),
                cut(&[WhiteMushroom], Slice)
            ],
            0
        ),
        lane(
            "焖鸡、开盖收汁",
            Stew,
            steps![
                after(
                    0,
                    1,
                    load(
                        heat(HeatLow, None),
                        needs![need(&[RawChicken], 1), need(&[ChickenStock], 2)]
                    )
                ),
                after(
                    0,
                    3,
                    named(
                        "下薯块菇片",
                        load(
                            timed(Add, 12000),
                            needs![need(&[Potato], 1), need(&[WhiteMushroom], 1)]
                        )
                    )
                ),
                named("开盖转中火", heat(HeatMedium, Some(21000))),
                timed(Serve, 3000)
            ],
            0
        )
    ],
    Finish::Standard,
);

pub(super) const BRISKET: Definition = pot(
    TomatoBeefBrisket,
    needs![
        need(&[BeefBrisket], 1),
        need(&[Tomato], 2),
        need(&[Onion], 1),
        need(&[BeefStock], 2),
        spice(&[RiceWine], 1, true),
        SALTED
    ],
    Bowl,
    60,
    lanes![
        lane(
            "牛腩、两份番茄",
            Board,
            steps![
                cut(&[BeefBrisket], Dice),
                cut(&[Tomato], Dice),
                cut(&[Tomato], Slice)
            ],
            0
        ),
        lane(
            "熬底焖肉补番茄",
            Stew,
            steps![
                after(
                    0,
                    2,
                    named(
                        "熬底汁",
                        load(
                            heat(HeatMedium, None),
                            needs![need(&[Tomato], 1), need(&[Onion], 1)]
                        )
                    )
                ),
                named(
                    "加肉转小火",
                    load(
                        heat(HeatLow, Some(6000)),
                        needs![need(&[BeefBrisket], 1), need(&[BeefStock], 2)]
                    )
                ),
                after(
                    0,
                    3,
                    named(
                        "补番茄",
                        load(timed(Add, 22000), needs![need(&[Tomato], 1)])
                    )
                ),
                timed(Serve, 28000)
            ],
            0
        )
    ],
    Finish::Standard,
);

pub(super) const BELLY: Definition = pot(
    RedBraisedPork,
    needs![
        need(&[PorkBelly], 1),
        spice(&[RawSugar], 1, false),
        SOY,
        WINE,
        GINGER,
        spice(&[StarAnise], 1, true),
        WATER,
        OILED
    ],
    Bowl,
    61,
    lanes![
        lane("五花肉切块", Board, steps![cut(&[PorkBelly], Dice)], 0),
        lane(
            "化糖焖煮收汁",
            Stew,
            steps![
                named(
                    "油热化糖",
                    load(
                        heat(HeatMedium, None),
                        needs![need(&[RawSugar], 1), need(OIL, 1)]
                    )
                ),
                after(
                    0,
                    1,
                    named(
                        "下肉裹糖",
                        load(timed(Add, 6000), needs![need(&[PorkBelly], 1)])
                    )
                ),
                named("添水转小火", load(heat(HeatLow, Some(9000)), needs![WATER])),
                named("中火收汁", heat(HeatMedium, Some(24000))),
                timed(Serve, 6000)
            ],
            0
        )
    ],
    Finish::Standard,
);

pub(super) const PICKLED: Definition = pot(
    PickledCabbageFish,
    needs![
        need(&[FishMeat], 1),
        need(&[FermentedCabbage], 1),
        GINGER,
        spice(&[Garlic], 1, true),
        spice(&[Chili], 1, true),
        need(FISH_BROTH, 2),
        SALTED
    ],
    Bowl,
    30,
    lanes![
        lane("净鱼肉切片", Board, steps![cut(&[FishMeat], Slice)], 0),
        lane(
            "煮酸汤下鱼片",
            Stew,
            steps![
                load(
                    heat(HeatMedium, None),
                    needs![need(&[FermentedCabbage], 1), need(FISH_BROTH, 2)]
                ),
                after(
                    0,
                    1,
                    named(
                        "下鱼片",
                        load(timed(Add, 13000), needs![need(&[FishMeat], 1)])
                    )
                ),
                timed(Serve, 18000)
            ],
            0
        )
    ],
    Finish::Standard,
);

pub(super) const FISH: Definition = pot(
    SteamedFish,
    needs![
        need(&[CleanedWholeFish], 1),
        WATER,
        GINGER,
        spice(&[ScallionOil], 1, false),
        spice(&[RiceWine], 1, true),
        SALTED
    ],
    DinnerPlate,
    40,
    lanes![
        lane(
            "整鱼划刀调味",
            Board,
            steps![cut(&[CleanedWholeFish], Slice)],
            0
        ),
        lane(
            "上汽蒸鱼",
            Worksite::Steam,
            steps![
                load(heat(HeatHigh, None), needs![WATER]),
                load(
                    heat(Beat::Steam, Some(3000)),
                    needs![need(&[CleanedWholeFish], 1)]
                ),
                timed(Take, 16000)
            ],
            1
        ),
        lane(
            "出屉淋葱油",
            Table,
            steps![named("淋油装盘", act(Serve))],
            2
        )
    ],
    Finish::FinishAfterTake(3000),
);

pub(super) const PUDDING: Definition = pot(
    CaramelPudding,
    needs![
        spice(&[RawSugar], 2, false),
        need(&[Egg], 1),
        need(&[MilkCup], 1),
        need(&[BoiledWaterCup], 3),
        need(&[Ramekin], 1)
    ],
    DinnerPlate,
    45,
    lanes![
        lane(
            "熬糖、换水蒸盅",
            Worksite::Steam,
            steps![
                named(
                    "熬糖",
                    load(heat(HeatMedium, None), needs![need(&[BoiledWaterCup], 1)])
                ),
                named("取糖液", timed(Take, 8000)),
                after(
                    1,
                    2,
                    named("换水烧汽", load(heat(HeatHigh, None), needs![WATER]))
                ),
                named(
                    "布丁入屉",
                    load(
                        heat(Beat::Steam, Some(3000)),
                        needs![need(&[Egg], 1), need(&[MilkCup], 1), need(&[Ramekin], 1)]
                    )
                ),
                named("取盅", timed(Take, 18000))
            ],
            0
        ),
        lane(
            "倒糖盅、调蛋奶",
            Table,
            steps![after(0, 2, act(Arrange)), named("蛋奶入盅", act(Mix))],
            0
        ),
        lane("倒扣装盘", Table, steps![act(Arrange), act(Serve)], 3)
    ],
    Finish::Standard,
);

pub(super) const TOFU: Definition = Definition {
    techniques: &[Technique::Turning],
    ..pot(
        HomestyleTofu,
        needs![
            need(&[Tofu], 1),
            spice(&[Chili], 1, true),
            need(&[WhiteMushroom], 1),
            SOY,
            need(&[BoiledWaterCup], 1),
            need(&[PotatoStarch], 1),
            OILED
        ],
        DinnerPlate,
        55,
        lanes![
            lane(
                "厚片、椒片与菇",
                Board,
                steps![
                    cut(&[Tofu], Slice),
                    cut(&[Chili], Slice),
                    cut(&[WhiteMushroom], Slice)
                ],
                0
            ),
            lane(
                "煎豆腐勾芡盖焖",
                Pan,
                steps![
                    after(0, 1, load(heat(HeatMedium, None), needs![need(&[Tofu], 1)])),
                    timed(Turn, 7000),
                    after(
                        0,
                        3,
                        named(
                            "加汁盖焖",
                            load(
                                heat(Add, Some(14000)),
                                needs![
                                    need(&[Chili], 1),
                                    need(&[WhiteMushroom], 1),
                                    need(&[BoiledWaterCup], 1),
                                    need(&[PotatoStarch], 1)
                                ]
                            )
                        )
                    ),
                    timed(Serve, 8000)
                ],
                0
            )
        ],
        Finish::Standard,
    )
};

pub(super) const SOUP: Definition = pot(
    TofuSoup,
    needs![
        need(&[Tofu], 1),
        need(&[WhiteMushroom], 1),
        need(STOCK, 2),
        ONION,
        SALTED
    ],
    Bowl,
    45,
    lanes![
        lane(
            "切菇片与豆腐块",
            Board,
            steps![cut(&[WhiteMushroom], Slice), cut(&[Tofu], Dice)],
            0
        ),
        lane(
            "煮菇下豆腐",
            Stew,
            steps![
                load(heat(HeatMedium, None), needs![need(STOCK, 2)]),
                after(
                    0,
                    1,
                    named(
                        "下菇片",
                        load(timed(Add, 6000), needs![need(&[WhiteMushroom], 1)])
                    )
                ),
                after(
                    0,
                    2,
                    named(
                        "豆腐转小火",
                        load(heat(HeatLow, Some(12000)), needs![need(&[Tofu], 1)])
                    )
                ),
                timed(Serve, 8000)
            ],
            0
        )
    ],
    Finish::Standard,
);
