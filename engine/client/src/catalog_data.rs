use std::sync::OnceLock;

use engine_core::content::Item;
use pinyin::{PinyinMulti, ToPinyinMulti};

pub(crate) const SECTIONS: &[&str] = &[
    "地形与自然",
    "资源与材料",
    "建材",
    "工具与装备",
    "农作与食物",
    "容器",
    "设施与信号",
    "厨房",
];

pub(crate) struct Group {
    pub section: usize,
    pub label: &'static str,
    items: &'static [(Item, &'static str, &'static str)],
}

pub(crate) const GROUPS: &[Group] = &[
    Group {
        section: 0,
        label: "土壤与松散地表",
        items: &[
            (Item::Dirt, "泥土", "Dirt"),
            (Item::GrassBlock, "草方块", "Grass Block"),
            (Item::CoarseDirt, "砂土", "Coarse Dirt"),
            (Item::Podzol, "灰化土", "Podzol"),
            (Item::Farmland, "耕地", "Farmland"),
            (Item::Mud, "泥巴", "Mud"),
            (Item::Clay, "黏土", "Clay"),
            (Item::Sand, "沙子", "Sand"),
            (Item::Gravel, "沙砾", "Gravel"),
            (Item::SaltySand, "含盐沙", "Salt-bearing sand"),
        ],
    },
    Group {
        section: 0,
        label: "岩石与冰雪",
        items: &[
            (Item::Stone, "石头", "Stone"),
            (Item::Obsidian, "黑曜石", "Obsidian"),
            (Item::Bedrock, "基岩", "Bedrock"),
            (Item::Snow, "雪", "Snow"),
            (Item::SnowBlock, "雪块", "Snow Block"),
            (Item::Snowball, "雪球", "Snowball"),
            (Item::Ice, "冰", "Ice"),
        ],
    },
    Group {
        section: 0,
        label: "植被与水生",
        items: &[
            (Item::Leaves, "橡树树叶", "Oak Leaves"),
            (Item::ShortGrass, "矮草丛", "Short Grass"),
            (Item::Fern, "蕨", "Fern"),
            (Item::Bush, "灌木丛", "Bush"),
            (Item::Seagrass, "海草", "Seagrass"),
            (Item::SeaPickle, "海泡菜", "Sea Pickle"),
            (Item::Sponge, "海绵", "Sponge"),
            (Item::WetSponge, "湿海绵", "Wet Sponge"),
        ],
    },
    Group {
        section: 0,
        label: "花卉",
        items: &[
            (Item::Dandelion, "蒲公英", "Dandelion"),
            (Item::Poppy, "虞美人", "罂粟 Poppy"),
            (Item::Daisy, "滨菊", "雏菊 Oxeye Daisy"),
            (Item::Cornflower, "矢车菊", "Cornflower"),
            (Item::Iris, "鸢尾", "Iris"),
            (Item::Gentian, "龙胆", "Gentian"),
        ],
    },
    Group {
        section: 0,
        label: "树苗与扦插",
        items: &[
            (Item::OakSapling, "橡树树苗", "Oak Sapling"),
            (Item::BirchSapling, "白桦树苗", "Birch Sapling"),
            (Item::SpruceSapling, "云杉树苗", "Spruce Sapling"),
            (Item::PoplarSapling, "杨树树苗", "Poplar Sapling"),
            (Item::AppleSapling, "苹果树苗", "Apple Sapling"),
            (Item::AcaciaSapling, "金合欢树苗", "Acacia Sapling"),
            (
                Item::TreeCutting,
                "带芽叶枝",
                "剪枝 扦插 木本 budded cutting",
            ),
        ],
    },
    Group {
        section: 1,
        label: "木材",
        items: &[
            (Item::Log, "橡木原木", "Oak Log 原木"),
            (Item::BirchLog, "白桦原木", "Birch Log"),
            (Item::SpruceLog, "云杉原木", "Spruce Log"),
            (Item::PoplarLog, "杨木原木", "Poplar Log"),
            (Item::AcaciaLog, "金合欢原木", "Acacia Log"),
            (Item::Lumber, "木材", "Lumber 板材 木板"),
            (Item::Stick, "木棍", "Stick"),
        ],
    },
    Group {
        section: 1,
        label: "去皮木段",
        items: &[
            (Item::StrippedLog, "去皮橡木段", "去皮原木"),
            (Item::StrippedBirchLog, "去皮白桦木段", "去皮原木"),
            (Item::StrippedSpruceLog, "去皮云杉木段", "去皮原木"),
            (Item::StrippedPoplarLog, "去皮杨木段", "去皮原木"),
            (Item::StrippedAcaciaLog, "去皮金合欢木段", "去皮原木"),
        ],
    },
    Group {
        section: 1,
        label: "植物与手作材料",
        items: &[
            (Item::GrassFiber, "植物纤维", "草纤维 Grass fiber 树皮纤维"),
            (Item::GrassCord, "绳子", "草绳 棉绳 羊毛绳 绳索"),
            (Item::T0Leaf, "叶片", "树叶"),
            (Item::Bark, "树皮", ""),
            (Item::DryGrass, "干草", ""),
            (Item::Wool, "羊毛", "Wool"),
            (Item::CottonLint, "棉絮", "棉花 纤维"),
            (Item::CottonThread, "棉线", "纺线 纺织"),
            (Item::CottonCloth, "棉布", "纺织 织布"),
            (Item::WoolYarn, "羊毛线", "羊毛 纺锭"),
            (Item::WoolCloth, "羊毛布", "羊毛 织机"),
            (Item::BoneBlank, "骨料", "骨头"),
            (Item::Paper, "纸", "Paper"),
            (Item::FiberPaper, "蔗纤维纸", "抄纸 纸"),
        ],
    },
    Group {
        section: 1,
        label: "矿物与燃料",
        items: &[
            (Item::Pebble, "小石头", "石子"),
            (Item::Limestone, "石灰岩", "矿料 煅烧 石灰"),
            (Item::NativeCopper, "自然铜", "矿料 矿脉 铜矿"),
            (Item::Coal, "煤炭", "Coal"),
            (Item::CoalBlock, "煤炭块", "Block of Coal"),
            (Item::Charcoal, "木炭", "Charcoal"),
            (Item::IronOre, "铁矿石", ""),
            (Item::Iron, "铁锭", "Iron Ingot"),
            (Item::IronBlock, "铁块", "Block of Iron"),
            (Item::CopperIngot, "铜锭", "Copper Ingot"),
            (Item::CopperBlock, "铜块", "Block of Copper"),
            (Item::GoldIngot, "金锭", "Gold Ingot"),
            (Item::GoldBlock, "金块", "Block of Gold"),
            (Item::DiamondBlock, "钻石块", "Block of Diamond"),
            (Item::Flint, "燧石", "Flint"),
        ],
    },
    Group {
        section: 1,
        label: "石灰与金工材料",
        items: &[
            (Item::Quicklime, "生石灰", "煅烧"),
            (Item::SlakedLime, "熟石灰", "熟化 砌筑"),
            (Item::LimeMortar, "石灰砂浆", "细砂 搅拌 砌筑"),
            (Item::CastingCrucible, "小坩埚", "陶制 铸造"),
            (Item::ChargedCrucible, "装铜坩埚", "试铜 铸造"),
            (Item::CopperToolTip, "铜凿尖", "铜刀头 铸造"),
        ],
    },
    Group {
        section: 1,
        label: "陶器与砖坯",
        items: &[
            (Item::ClayBall, "黏土球", "Clay Ball"),
            (Item::SievedClay, "筛净黏土", "细黏土 净泥 器坯"),
            (Item::SievedSand, "筛过的砂", "细砂 坯料"),
            (Item::CrushedCeramic, "熟陶料", "碎陶 耐热砖 泥料"),
            (Item::WetAdobe, "可塑土坯", "湿土坯 泥砖"),
            (
                Item::BrickMud,
                "砖泥",
                "混料 砖坯 普通砖泥 耐热砖泥 铺地砖泥",
            ),
            (Item::WetBrick, "砖湿坯", "湿砖 砖坯 阴干 普通砖"),
            (
                Item::DryBrick,
                "砖干坯",
                "干砖坯 普通干坯 耐热干坯 铺地干坯 阴干 烧砖",
            ),
            (Item::WetJar, "陶罐湿坯", "陶罐"),
            (Item::DryJar, "陶罐干坯", "陶罐"),
            (Item::WetPot, "陶锅湿坯", "陶锅"),
            (Item::DryPot, "陶锅干坯", "陶锅"),
            (Item::WetLargeGrainJar, "大陶罐湿坯", "陶器 胚 泥坯"),
            (Item::DryLargeGrainJar, "大陶罐干坯", "陶器 胚 泥坯"),
            (Item::WetDinnerPlate, "湿餐盘坯", "制陶 厨房"),
            (Item::DryDinnerPlate, "干餐盘坯", "制陶 厨房"),
            (Item::WetBakingTray, "湿烤盘坯", "制陶 厨房"),
            (Item::DryBakingTray, "干烤盘坯", "制陶 厨房"),
            (Item::WetRamekin, "湿烤盅坯", "制陶 厨房"),
            (Item::DryRamekin, "干烤盅坯", "制陶 厨房"),
        ],
    },
    Group {
        section: 1,
        label: "玻璃原料与模具",
        items: &[
            (Item::PlantAsh, "草木灰", "玻璃 Plant ash"),
            (
                Item::GlassCharge,
                "装玻璃料坩埚",
                "玻璃 Glass batch crucible",
            ),
            (Item::WetCupMold, "四联湿杯模", "玻璃 Wet cup molds"),
            (Item::DryCupMold, "四联干杯模", "玻璃 Dry cup molds"),
            (Item::FiredCupMold, "四联陶杯模", "玻璃 Fired cup molds"),
            (Item::WetBottleMold, "四联湿瓶模", "玻璃 Wet bottle molds"),
            (Item::DryBottleMold, "四联干瓶模", "玻璃 Dry bottle molds"),
            (
                Item::FiredBottleMold,
                "四联陶瓶模",
                "玻璃 Fired bottle molds",
            ),
        ],
    },
    Group {
        section: 1,
        label: "皮料与筛网",
        items: &[
            (Item::Leather, "皮革", "兽皮 皮料 Leather"),
            (Item::DriedHide, "晾干皮", "生皮 鞣制"),
            (Item::WetTannedHide, "湿鞣皮", "鞣制 皮料"),
            (Item::TannedLeather, "鞣制皮革", "熟皮 裁缝"),
            (Item::LeatherStrip, "皮革条", "皮条"),
            (Item::LeatherMesh, "皮革筛网", "编织 筛子"),
            (Item::FilterCloth, "滤布", "棉布 滤网 过滤"),
        ],
    },
    Group {
        section: 2,
        label: "砌块与构件",
        items: &[
            (Item::Cobblestone, "圆石", "Cobblestone"),
            (Item::WoodSlab, "橡木台阶", "Oak Slab"),
            (Item::RoughMasonry, "粗砌石", "石坝 砌石 石料"),
            (
                Item::MasonryBundle,
                "粗砌石捆",
                "石料 筑坝 水坝 打包 批量施工",
            ),
            (Item::FiredAdobe, "定型土坯", "窑壁"),
            (Item::FiredBrick, "烧成砖", "陶砖 普通砖 烧砖"),
            (Item::RefractoryBrick, "高温砖", "耐火砖"),
            (Item::PavingBrick, "铺地砖", "铺装 道路 地砖"),
            (Item::MortaredBricks, "勾缝砖", "墙砖 砂浆"),
            (Item::IrrigationBrick, "含管砖", "稻田 侧灌 砖路"),
        ],
    },
    Group {
        section: 2,
        label: "玻璃",
        items: &[
            (Item::Glass, "玻璃", "Glass"),
            (Item::GlassPane, "玻璃板", "Glass Pane"),
            (Item::TintedGlass, "遮光玻璃", "Tinted Glass"),
        ],
    },
    Group {
        section: 2,
        label: "围栏与棚屋",
        items: &[
            (Item::WoodFence, "木栅栏", "围栏 圈养"),
            (Item::FenceGate, "木栅栏门", "圈门"),
            (Item::FoldingShelter, "折叠木棚", "营地 避雨 庇护 顶盖"),
            (Item::WorkshopShelter, "高作业棚", "木棚 避雨 挂灯 屋顶"),
        ],
    },
    Group {
        section: 3,
        label: "采集与耕作",
        items: &[
            (Item::CrudeStoneTool, "小石工具", ""),
            (Item::StonePick, "石镐", "采矿 镐"),
            (Item::StoneAxe, "石斧", ""),
            (Item::StoneShovel, "石锹", ""),
            (Item::Hoe, "石锄", ""),
            (Item::StoneScythe, "石镰", "镰刀 留茬 收割"),
            (Item::StoneFishingSpear, "石尖鱼叉", "捕鱼"),
        ],
    },
    Group {
        section: 3,
        label: "切割与加工",
        items: &[
            (Item::StoneKnife, "小石刀", ""),
            (Item::StoneHammer, "石锤", "碎石 敲石"),
            (Item::StoneChisel, "石凿", "刻石 路标"),
            (Item::CopperChisel, "木工铜凿", "开槽 铜刀头"),
            (Item::ButcherKnife, "石屠刀", "屠宰 胴体"),
            (Item::HandSpindle, "手纺锭", "纺线 纺织"),
            (Item::FlourScreen, "磨坊筛框", "细筛 面粉 麸皮"),
        ],
    },
    Group {
        section: 3,
        label: "防具",
        items: &[
            (Item::WorkHelmet, "工装头盔", "头盔 防具"),
            (Item::WorkCoat, "工装上衣", "胸甲 防具"),
            (Item::WorkLeggings, "工装护腿", "护腿 防具"),
            (Item::WorkBoots, "工装靴", "靴子 防具"),
            (Item::WoolCoat, "羊毛外衣", "保暖 冬季 胸部"),
        ],
    },
    Group {
        section: 3,
        label: "营地与随身用具",
        items: &[
            (Item::FireDrill, "简易引火具", "火钻"),
            (Item::Igniter, "燧石引火器", "打火石 点火器 燧石"),
            (Item::Torch, "火把", "Torch"),
            (Item::ClayOilLamp, "陶油灯", "挂灯 照明 灯油"),
            (Item::Compass, "指南针", "Compass"),
            (Item::StoneWaymarker, "石路标", "刻石 指路"),
            (Item::Book, "书", "Book"),
            (Item::WritingStylus, "炭笔", "书写 记录"),
            (Item::PaperAndPen, "纸笔", "农作台 观察 研究记录"),
            (Item::StrawBed, "简易草床", "草席 睡眠"),
        ],
    },
    Group {
        section: 4,
        label: "种子与农产",
        items: &[
            (Item::Seeds, "种子", "小麦种子 野生种子"),
            (Item::MixedSeedBatch, "旧带糠麦种", "混杂 整理 旧种批"),
            (Item::ChaffedWheat, "带糠麦粮", "脱粒 筛粮 麦粒 风选"),
            (Item::Wheat, "小麦", "Wheat"),
            (Item::WheatSheaf, "带穗麦捆", "麦捆 脱粒"),
            (Item::Rice, "水稻", "rice"),
            (Item::Bean, "菜豆", "bean"),
            (Item::Soybean, "大豆", "黄豆"),
            (Item::Potato, "马铃薯", "土豆"),
            (Item::Cabbage, "卷心菜", "包菜"),
            (Item::Carrot, "胡萝卜", "carrot"),
            (Item::Tomato, "番茄", "tomato"),
            (Item::Cucumber, "黄瓜", "cucumber"),
            (Item::Onion, "洋葱", "onion"),
            (Item::Strawberry, "草莓", "strawberry"),
            (Item::Watermelon, "西瓜", "watermelon"),
            (Item::Peanut, "花生", "peanut"),
            (Item::Apple, "苹果", "Apple"),
            (Item::WhiteMushroom, "白蘑菇", "white mushroom"),
            (Item::Kelp, "海带", "kelp"),
            (Item::CottonBoll, "棉铃", "棉花 棉籽"),
            (Item::SugarCane, "甘蔗茎段", "甘蔗 蔗段 可播种"),
        ],
    },
    Group {
        section: 4,
        label: "生肉、鱼与蛋",
        items: &[
            (Item::CowCarcass, "牛胴体", "牛肉 皮革"),
            (Item::SheepCarcass, "羊胴体", "羊肉 皮革"),
            (Item::PigCarcass, "猪胴体", "猪肉 皮革"),
            (Item::ChickenCarcass, "鸡胴体", "鸡肉"),
            (Item::Beef, "牛肉", "Beef"),
            (Item::RawBeefSteak, "生牛排", "牛排"),
            (Item::BeefBrisket, "牛腩", "厨房"),
            (Item::Mutton, "羊肉", "Mutton"),
            (Item::BoneInMutton, "带骨羊肉", "分切"),
            (Item::Pork, "猪肉", "Pork"),
            (Item::LeanPork, "猪瘦肉", "厨房"),
            (Item::PorkBelly, "五花肉", "厨房"),
            (Item::RawPorkChop, "生猪排", "Raw pork chop"),
            (Item::PorkRibs, "猪肋排", "厨房"),
            (Item::RawChicken, "鸡肉", "Chicken meat"),
            (Item::ChickenLeg, "鸡腿肉", "厨房"),
            (Item::ChickenPieces, "生鸡块", "Raw chicken pieces"),
            (Item::Fish, "淡水鱼", "Freshwater fish"),
            (Item::CleanedWholeFish, "净整鱼", "厨房"),
            (Item::FishMeat, "鱼肉", "鱼片 鱼汤"),
            (Item::Egg, "鸡蛋", "Egg"),
        ],
    },
    Group {
        section: 4,
        label: "饮品",
        items: &[
            (Item::WaterCup, "杯装生水", "水杯"),
            (Item::BoiledWaterCup, "杯装熟水", "熟水 饮水 烧水 煮水"),
            (
                Item::GlassRawWater,
                "玻璃杯装生水",
                "玻璃 Raw water in glass",
            ),
            (
                Item::GlassBoiledWater,
                "玻璃杯装熟水",
                "玻璃 Boiled water in glass",
            ),
            (Item::MilkCup, "牛奶杯", "Cup of milk"),
            (Item::GlassMilk, "玻璃杯装牛奶", "玻璃 Milk in glass"),
        ],
    },
    Group {
        section: 4,
        label: "日常食物",
        items: &[
            (Item::CompressedBiscuit, "压缩饼干", "开局口粮"),
            (
                Item::EmergencyRation,
                "应急口粮",
                "Emergency ration biscuit 饼干",
            ),
            (Item::Bread, "面包", "Bread"),
            (Item::Flatbread, "麦饼", "熟食 火堆 面饼"),
            (Item::BakedPotato, "烤马铃薯", "烤土豆"),
            (Item::RoastedFish, "烤鱼", "整鱼 鱼片"),
            (Item::RoastedMeat, "烤肉", "牛 羊 猪 鸡"),
            (Item::RoastedEgg, "烤鸡蛋", ""),
            (Item::BoiledEgg, "水煮蛋", "厨房"),
            (Item::SteamedEgg, "葱花蒸蛋", "厨房"),
            (Item::MeatSoup, "肉汤", "牛 羊 猪 鸡"),
            (Item::FishSoup, "鱼汤", "鱼片 什锦鱼汤"),
            (Item::Porridge, "麦粥", ""),
            (Item::CookedRice, "白饭", "Cooked rice"),
            (Item::FreshFishPorridge, "生滚鱼片粥", "厨房"),
            (Item::GrainBeanBowl, "谷豆菜碗", "厨房"),
            (Item::MeatWrap, "麦饼卷熟肉", "厨房"),
            (Item::Potstickers, "锅贴", "厨房"),
            (Item::WhiteCutChicken, "白切鸡", "厨房"),
            (Item::BeefPotatoStew, "土豆炖牛肉", "厨房"),
            (Item::MashedPotatoes, "马铃薯泥", "厨房"),
            (Item::SeasonalFruitPlate, "时令果盘", "厨房"),
            (Item::CucumberSalad, "凉拌黄瓜", "厨房"),
            (Item::MushroomSoup, "白蘑菇汤", "厨房"),
            (Item::StrawberryPastry, "草莓点心", "烘焙 果酥 营养"),
            (Item::GrainPotatoCrisp, "谷薯脆饼", "配餐 口粮"),
            (Item::JamBread, "果酱面包", "配餐 口粮"),
            (Item::SugaredStrawberries, "糖渍草莓", "点心 水果 甜食"),
        ],
    },
    Group {
        section: 4,
        label: "腌制与风干食物",
        items: &[
            (Item::FreshCheese, "鲜奶酪", "牛奶 凝乳 滤布"),
            (Item::AgedCheese, "干酪", "厨房"),
            (Item::Tofu, "豆腐", "厨房"),
            (Item::CenturyEgg, "皮蛋", "厨房"),
            (Item::DriedVegetables, "菜干", "风干 晾晒 干蔬菜"),
            (Item::DriedFruit, "果干", "苹果 草莓"),
            (Item::CrispMixedBeans, "香脆豆", "配餐 口粮"),
            (Item::DriedVegetableMushrooms, "什锦蔬菌干", "配餐 口粮"),
            (Item::SaltedPork, "咸肉", "Salted pork"),
            (Item::PickledCabbage, "腌卷心菜", "Pickled cabbage"),
            (Item::CookedHam, "熟火腿", "厨房"),
            (Item::FermentedCabbage, "酸菜", "厨房"),
        ],
    },
    Group {
        section: 4,
        label: "名菜",
        items: &[
            (Item::HainanChickenRice, "海南鸡饭", "厨房"),
            (Item::SushiPlatter, "寿司拼盘", "厨房"),
            (Item::Burger, "汉堡", "厨房"),
            (Item::EightTreasureCongee, "八宝粥", "厨房"),
            (Item::SweetSourRibs, "糖醋排骨", "厨房"),
            (Item::PanFriedBuns, "生煎包", "厨房"),
            (Item::CenturyEggTofu, "皮蛋豆腐", "厨房"),
            (Item::LanzhouBeefNoodles, "兰州牛肉面", "厨房"),
            (Item::CenturyEggPorkCongee, "皮蛋瘦肉粥", "厨房"),
            (Item::ClaypotRice, "煲仔饭", "厨房"),
            (Item::YellowBraisedChicken, "黄焖鸡", "厨房"),
            (Item::TomatoBeefBrisket, "番茄牛腩", "厨房"),
            (Item::RedBraisedPork, "红烧肉", "厨房"),
            (Item::PickledCabbageFish, "酸菜鱼", "厨房"),
            (Item::SteamedFish, "清蒸鱼", "厨房"),
            (Item::CaramelPudding, "焦糖布丁", "厨房"),
            (Item::HomestyleTofu, "家常豆腐", "厨房"),
            (Item::TofuSoup, "豆腐汤", "厨房"),
            (Item::BeefCurryRice, "咖喱牛肉饭", "厨房"),
            (Item::CuminLamb, "孜然羊肉", "厨房"),
            (Item::SweetSourFish, "糖醋鱼", "厨房"),
            (Item::ApplePie, "苹果派", "厨房"),
            (Item::Cheesecake, "奶酪蛋糕", "厨房"),
            (Item::FruitCake, "水果蛋糕", "厨房"),
            (Item::ShepherdsPie, "牧羊人派", "厨房"),
            (Item::Pizza, "披萨", "厨房"),
            (Item::SoupDumplings, "小笼包", "厨房"),
            (Item::ScallionPancake, "葱油饼", "厨房"),
            (Item::DanDanNoodles, "担担面", "厨房"),
            (Item::ZhajiangNoodles, "炸酱面", "厨房"),
            (Item::OilSplashedNoodles, "油泼面", "厨房"),
        ],
    },
    Group {
        section: 5,
        label: "杯碗与餐具",
        items: &[
            (Item::Cup, "杯子", ""),
            (Item::Bowl, "碗", "Bowl"),
            (Item::GlassCup, "玻璃杯", "玻璃 Glass cup"),
            (Item::GlassBottle, "玻璃瓶", "Glass Bottle"),
            (Item::DinnerPlate, "餐盘", "厨房"),
            (Item::BakingTray, "烤盘", "厨房"),
            (Item::Ramekin, "烤盅", "厨房"),
        ],
    },
    Group {
        section: 5,
        label: "陶罐与水袋",
        items: &[
            (Item::CeramicJar, "陶罐", ""),
            (Item::Waterskin, "水袋", "饮水 皮袋 熟水"),
            (Item::DurableWaterskin, "鞣皮水袋", "饮水 耐用 熟水"),
        ],
    },
    Group {
        section: 5,
        label: "桶",
        items: &[
            (Item::WoodenBucket, "木提桶", "水桶 取水 供水"),
            (Item::Bucket, "铁桶", "Bucket"),
            (Item::WaterBucket, "水桶", "Water Bucket"),
            (Item::LavaBucket, "岩浆桶", "熔岩桶"),
        ],
    },
    Group {
        section: 5,
        label: "随身收纳",
        items: &[
            (Item::SeedBag, "种子袋", "种子 储存 背包"),
            (Item::MealBox, "餐盒", "随身装盒 熟食 盒饭"),
            (Item::GrainSack, "粮袋", "棉布 干粮 干料 周转"),
            (Item::CottonBackpack, "棉布背包", "负重 携行 运输 储物"),
        ],
    },
    Group {
        section: 6,
        label: "基础工位与热工",
        items: &[
            (Item::CraftingTable, "工作台", "Crafting Table"),
            (Item::AdvancedWorkbench, "高级工作台", "木作 工装"),
            (Item::SieveFrame, "手筛架", "筛砾 筛子"),
            (Item::Furnace, "熔炉", "Furnace"),
            (Item::KilnCore, "陶窑芯", "小陶窑 窑口"),
            (Item::LargeKilnCore, "大陶窑芯", "窑炉 烧砖 窑口"),
            (Item::BrickCharcoalPit, "大炭坑炉门", "砖砌大炭坑 烧炭"),
            (Item::BrickMold, "四联石模", "砖坯 模具"),
            (Item::BrickDryerCore, "烘干炉芯", "低温 干坯"),
        ],
    },
    Group {
        section: 6,
        label: "水力传动与加工",
        items: &[
            (Item::WoodenWaterwheel, "木水轮", "水力 提水 轮毂"),
            (Item::ShortAxle, "木制传动轴", "水力 木轴 短轴 立轴"),
            (Item::WoodenElbow, "木制转向箱", "木轴 传动 换向 齿轮箱"),
            (Item::WoodenSplitter, "木制分动箱", "木轴 传动 分流"),
            (Item::WoodenClutch, "木制离合器", "木轴 传动 通断"),
            (Item::WaterwheelBuckets, "提水斗", "水轮 提水"),
            (Item::WoodenBellows, "木风箱", "大陶窑 助燃 通风 水力"),
            (Item::WaterMill, "水力石磨", "干磨 湿磨 筛粉 麦粉 磨坊"),
            (Item::WaterThresher, "水力脱粒机", "麦捆 打麦 脱粒"),
            (Item::SeedWinnower, "水力风选机", "风选 手拣 净种 去糠"),
            (Item::WoodTimberMachine, "水力木料机", "劈板 木材 木棍 木渠"),
            (Item::WoodenLoom, "木织机", "织布 棉线"),
            (Item::WoodenPress, "木榨", "手榨 压榨 榨汁 滤布"),
        ],
    },
    Group {
        section: 6,
        label: "蓄水与管路",
        items: &[
            (Item::WoodenWaterTank, "木蓄水箱", "灌溉 水头 水压"),
            (Item::WoodenFlume, "木渠", "水槽 高差"),
            (Item::WoodenWaterPipe, "木水管", "灌溉 管线"),
            (Item::WideWoodenWaterPipe, "宽木管", "水管 供水"),
            (Item::WoodenWaterJunction, "木制分水口", "三通 分水"),
            (
                Item::WoodenWaterMerger,
                "木制汇流器",
                "合流 汇流 止回 双进单出",
            ),
            (Item::WoodenWaterValve, "木水阀", "阀门 分水"),
            (Item::WoodenDamGate, "木闸坝芯", "水坝 石坝 闸门 木坝芯"),
            (Item::DamOutlet, "坝顶出水口", "坝口 取水 水坝"),
        ],
    },
    Group {
        section: 6,
        label: "农田与肥料",
        items: &[
            (Item::BreedingTable, "农作台", "科研 农机 研究 观察 纸笔"),
            (Item::FieldHeater, "田间暖炉", "木炭 保温"),
            (Item::RootWaterOutlet, "林地根灌口", "树苗 浇灌 木管"),
            (Item::WoodenSprinkler, "木喷头", "喷灌 洒水"),
            (Item::CompostBin, "堆肥箱", "发酵 植物余料"),
            (Item::WaterMixer, "水力搅拌机", "水轮 混料 搅拌"),
            (Item::FertilizerVat, "肥液木缸", "母液 存液"),
            (Item::RawCompost, "原肥", "堆肥 灌溉"),
            (Item::Manure, "圈肥", "畜牧 肥料 堆肥"),
            (Item::WheatBran, "小麦麸皮", "麦麸 堆肥"),
            (Item::WheatChaff, "小麦秕壳", "麦糠 杂料 堆肥"),
            (Item::LongStraw, "长秆", "麦秆 秸秆"),
            (Item::SoyPulp, "豆渣", "大豆 堆肥"),
            (Item::PotatoPulp, "薯渣", "土豆 马铃薯 堆肥"),
            (Item::PeanutOilCake, "花生油饼", "榨油 油渣 堆肥"),
            (Item::CaneFiber, "蔗渣", "蔗纤维 抄纸"),
            (Item::RottenFood, "腐烂物", "Rotten food"),
        ],
    },
    Group {
        section: 6,
        label: "圈养与皮革加工",
        items: &[
            (Item::HayBundle, "干草捆", "饲草 草料 饲料"),
            (Item::FeedTrough, "食槽", "饲养 畜牧 饲料"),
            (Item::WaterTrough, "水槽", "饮水槽 供水 畜牧"),
            (Item::ChickenNest, "鸡窝", "鸡蛋 产蛋 畜牧"),
            (Item::ManureTray, "集肥托盘", "畜牧 圈舍 肥料"),
            (Item::ButcherRack, "木架钩", "胴体 分切"),
            (Item::DryingRack, "晾晒架", "风干 菜干 草料 生皮"),
            (Item::TanningVat, "鞣制槽", "皮料 鞣液 工位"),
        ],
    },
    Group {
        section: 6,
        label: "储存与物流",
        items: &[
            (Item::WoodenBox, "木盒", "滑盖 储物盒 收纳"),
            (
                Item::StoneBoundChest,
                "石框储物箱",
                "箱子 收纳 石箱 36格 Chest",
            ),
            (Item::LargeGrainJar, "带盖大陶罐", "农耕 仓储 种批 干粮"),
            (Item::GrainCabinet, "储粮柜", "农耕 仓储 种子"),
            (Item::CellarShelf, "窖架", "覆土地窖 食物 仓储"),
            (Item::Barrel, "木桶", "Barrel"),
            (Item::Hopper, "漏斗", "Hopper"),
            (Item::WoodenWheelHub, "木轮毂", "轮 轴"),
            (Item::WoodenWheel, "木轮", "轮 车 轴"),
            (Item::WoodenCartFrame, "木车架", "木车 车架"),
            (Item::WoodenCart, "木车", "牵引 运输 装卸"),
        ],
    },
    Group {
        section: 6,
        label: "控制与执行",
        items: &[
            (Item::SignalSwitch, "信号开关", ""),
            (Item::SignalWire, "信号线", ""),
            (Item::Actuator, "执行器", ""),
        ],
    },
    Group {
        section: 7,
        label: "灶具与烹饪工位",
        items: &[
            (Item::CookingRack, "木支架", "烤架 篝火"),
            (Item::CeramicPot, "陶锅", ""),
            (Item::StoneStove, "石灶", "陶锅 煮水 做饭"),
            (Item::BrickOven, "砖烤炉", "面包 烘焙 厨房"),
            (Item::KitchenBoilingPot, "厨房煮锅", "厨房"),
            (Item::KitchenStove, "厨房灶", "厨房"),
            (Item::KitchenOven, "厨房烤炉", "厨房"),
            (Item::KitchenSteamer, "蒸屉", "厨房"),
            (Item::KitchenTable, "简易厨台", "备料 配餐 抽屉"),
        ],
    },
    Group {
        section: 7,
        label: "备料与厨房储物",
        items: &[
            (Item::CuttingBoard, "分切板", "鱼片 羊肉 骨料"),
            (Item::KitchenCounter, "操作台面", "厨房"),
            (Item::KitchenCounterDrawer, "抽屉台面", "厨房"),
            (Item::KitchenCabinet, "厨柜", "厨房"),
            (Item::KitchenPrepBoard, "厨房切配板", "厨房"),
            (Item::KitchenMixingBowl, "和面盆", "厨房"),
            (Item::KitchenRollingBoard, "揉面板", "厨房"),
            (Item::KitchenSpiceRack, "调料架", "厨房"),
            (Item::KitchenDishRack, "餐具架", "厨房"),
            (Item::KitchenToolRack, "厨具挂架", "厨房"),
            (Item::KitchenCombinedRack, "厨房置物架", "厨房"),
            (Item::KitchenDiningTable, "餐桌", "厨房"),
        ],
    },
    Group {
        section: 7,
        label: "发酵与加工",
        items: &[
            (Item::KitchenFermenter, "发酵容器", "厨房"),
            (Item::KitchenBrewery, "酿造大桶", "厨房"),
            (Item::KitchenAgingRack, "熟成架", "厨房"),
            (Item::KitchenTofuPress, "压模器", "厨房"),
        ],
    },
    Group {
        section: 7,
        label: "厨具与食谱",
        items: &[
            (Item::KitchenFryingPan, "平煎盘", "厨房"),
            (Item::KitchenSkewers, "串烤架", "厨房"),
            (Item::KitchenCookbook, "食谱", "厨房"),
        ],
    },
    Group {
        section: 7,
        label: "面团、粉料与备料",
        items: &[
            (Item::FineFlour, "细麦粉", "面粉 筛粉"),
            (Item::CoarseFlour, "粗麦粉", "小麦 研磨"),
            (Item::PotatoStarch, "薯淀粉", "厨房"),
            (Item::WheatDough, "小麦面团", "细麦粉 厨台 面包"),
            (
                Item::StrawberryPastryDough,
                "草莓点心坯",
                "烘焙 面团 花生油",
            ),
            (Item::DirectDough, "直接面团", "厨房"),
            (Item::HalfRisenDough, "半发面团", "厨房"),
            (Item::RisenDough, "充分发面团", "厨房"),
            (Item::HandmadeNoodles, "手工面", "厨房"),
            (Item::GrainPotatoDough, "谷薯薄饼坯", "配餐 口粮"),
            (Item::GrainPotatoFlour, "谷薯熟粉", "配餐 口粮"),
            (Item::CookedBeanFlour, "熟豆粉", "配餐 口粮"),
            (Item::BreadCrumbs, "面包屑", "厨房"),
            (Item::VegetableMushroomMix, "蔬菌拼料", "配餐 口粮"),
            (Item::VegetableMushroomFlour, "蔬菌粉", "配餐 口粮"),
            (Item::MixedBeanPrep, "双豆烘料", "大豆 菜豆"),
            (Item::SoySlurry, "碗装生豆浆", "大豆 湿磨"),
            (Item::PotatoSlurry, "碗装生薯浆", "土豆 马铃薯 湿磨"),
            (Item::MincedBeef, "牛肉末", "厨房"),
            (Item::MincedPork, "猪肉末", "厨房"),
            (Item::BeefPatty, "牛肉饼", "厨房"),
            (Item::TofuCurds, "豆腐凝乳", "厨房"),
            (Item::ConcentratedFruitPaste, "浓果膏", "配餐 口粮"),
            (Item::ChickenStock, "鸡高汤", "厨房"),
            (Item::BeefStock, "牛高汤", "厨房"),
            (Item::PorkStock, "猪高汤", "厨房"),
            (Item::MuttonStock, "羊高汤", "厨房"),
            (Item::StockJelly, "汤冻", "厨房"),
            (Item::TenderBeanPod, "嫩菜豆荚", "厨房"),
        ],
    },
    Group {
        section: 7,
        label: "调味与烹调",
        items: &[
            (Item::CoarseSalt, "粗盐", "Coarse salt"),
            (Item::FineSalt, "精盐", "Fine salt"),
            (Item::CaneJuiceCup, "杯装蔗汁", "甘蔗 榨汁"),
            (Item::RawSugar, "粗糖", "蔗糖 蔗汁"),
            (Item::SpringOnion, "葱", "厨房"),
            (Item::Ginger, "姜", "厨房"),
            (Item::Garlic, "蒜", "厨房"),
            (Item::Chili, "辣椒", "厨房"),
            (Item::Cumin, "孜然", "厨房"),
            (Item::SichuanPepper, "花椒", "厨房"),
            (Item::StarAnise, "八角", "厨房"),
            (Item::DriedGinger, "干姜", "厨房"),
            (Item::DriedChili, "干辣椒", "厨房"),
            (Item::RawAnimalFat, "动物脂肪", "炼油 屠宰 副产"),
            (Item::RenderedAnimalOil, "动物油", "灯油 油脂"),
            (Item::PeanutOil, "杯装花生油", "花生 手榨 食用油"),
            (Item::CottonseedOil, "杯装棉籽油", "棉花 手榨 灯油"),
            (Item::ScallionOil, "葱油", "厨房"),
            (Item::ChiliOil, "辣椒油", "厨房"),
            (Item::CurryPowder, "咖喱粉", "厨房"),
            (Item::TomatoSauce, "番茄酱", "厨房"),
            (Item::BurgerSauce, "汉堡酱", "厨房"),
        ],
    },
    Group {
        section: 7,
        label: "发酵与酿造材料",
        items: &[
            (Item::YeastStarter, "酵种", "厨房"),
            (Item::BrewStarter, "酿引", "厨房"),
            (Item::RiceWine, "料酒", "厨房"),
            (Item::LightRiceVinegar, "清香米醋", "厨房"),
            (Item::AgedRiceVinegar, "醇厚米醋", "厨房"),
            (Item::SoySauce, "酱油", "厨房"),
            (Item::SoyBeanPaste, "黄豆酱", "厨房"),
            (Item::Nigari, "盐卤", "厨房"),
            (Item::BottledSoySauce, "瓶装酱油", "玻璃 Bottled soy sauce"),
            (
                Item::BottledLightVinegar,
                "瓶装清香米醋",
                "玻璃 Bottled light rice vinegar",
            ),
            (
                Item::BottledAgedVinegar,
                "瓶装醇厚米醋",
                "玻璃 Bottled aged rice vinegar",
            ),
            (Item::BottledRiceWine, "瓶装料酒", "玻璃 Bottled rice wine"),
            (
                Item::BottledPeanutOil,
                "瓶装花生油",
                "玻璃 Bottled peanut oil",
            ),
            (
                Item::BottledAnimalOil,
                "瓶装动物油",
                "玻璃 Bottled animal oil",
            ),
        ],
    },
];

pub(crate) fn chinese_name(item: Item) -> Option<&'static str> {
    GROUPS
        .iter()
        .flat_map(|group| group.items)
        .find_map(|&(known, name, _)| (known == item).then_some(name))
}

pub(crate) struct Entry {
    pub item: Item,
    pub name: &'static str,
    pub group: usize,
    pub id: &'static str,
    terms: String,
    pinyin: Vec<Vec<PinyinMulti>>,
}

pub(crate) fn normalize(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(ch as u32 - 0xfee0).unwrap_or(ch),
            _ if ch.is_whitespace() => ' ',
            _ => ch,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

fn pinyin_runs(text: &str) -> Vec<Vec<PinyinMulti>> {
    let mut runs = Vec::new();
    let mut run = Vec::new();
    for letter in text.chars() {
        if let Some(readings) = letter.to_pinyin_multi() {
            run.push(readings);
        } else if !run.is_empty() {
            runs.push(std::mem::take(&mut run));
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    runs
}

fn matches_pinyin(run: &[PinyinMulti], query: &str) -> bool {
    // Track the query positions reached at each character boundary so aliases
    // can mix full syllables and initials without enumerating every spelling.
    let mut positions = vec![false; query.len() + 1];
    let mut next = positions.clone();
    for &readings in run {
        positions[0] = true;
        for (index, &reached) in positions.iter().enumerate() {
            if !reached {
                continue;
            }
            let rest = &query[index..];
            for reading in readings {
                let syllable = reading.plain();
                if syllable.starts_with(rest) {
                    return true;
                }
                for part in [syllable, reading.first_letter()] {
                    if rest.starts_with(part) {
                        next[index + part.len()] = true;
                    }
                }
            }
        }
        std::mem::swap(&mut positions, &mut next);
        next.fill(false);
    }
    false
}

fn query_terms(query: &str) -> Vec<String> {
    let normalized = normalize(query);
    let mut terms = Vec::new();
    for word in normalized.split_whitespace() {
        let mut start = 0;
        let mut previous = None;
        for (index, letter) in word.char_indices() {
            let han = letter.to_pinyin_multi().is_some();
            if previous.is_some_and(|was_han| was_han != han) {
                terms.push(word[start..index].to_owned());
                start = index;
            }
            previous = Some(han);
        }
        terms.push(word[start..].to_owned());
    }
    terms
}

pub(crate) fn entries() -> &'static [Entry] {
    static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        let mut catalog = Vec::with_capacity(Item::ALL.len());
        for (index, group) in GROUPS.iter().enumerate() {
            for &(item, name, aliases) in group.items {
                if item.is_retired() {
                    continue;
                }
                let saved_id = serde_json::to_value(item).expect("item ID serializes");
                let saved_id = saved_id.as_str().expect("item ID is a string");
                let id = item.id();
                let search_alias = format!("sandbox:{saved_id}");
                let fuel = if item.fuel_ticks().is_some() {
                    "燃料 fuel"
                } else {
                    ""
                };
                let english = item.label();
                let section = SECTIONS[group.section];
                let group_name = group.label;
                let terms = normalize(&format!(
                    "{name} {aliases} {english} {section} {group_name} {fuel} {id} {search_alias} {}",
                    id.replace('_', " ")
                ));
                let pinyin = pinyin_runs(&terms);
                catalog.push(Entry {
                    item,
                    name,
                    group: index,
                    id,
                    terms,
                    pinyin,
                });
            }
        }
        catalog
    })
}

pub(crate) fn matching(
    query: &str,
    section: Option<usize>,
    group: Option<usize>,
) -> impl Iterator<Item = &'static Entry> {
    let terms = query_terms(query);
    entries().iter().filter(move |entry| {
        section.is_none_or(|section| section == GROUPS[entry.group].section)
            && group.is_none_or(|group| group == entry.group)
            && terms.iter().all(|token| {
                entry.terms.contains(token)
                    || (token.bytes().all(|letter| letter.is_ascii_lowercase())
                        && entry.pinyin.iter().any(|run| matches_pinyin(run, token)))
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinyin_full_spaced_initials_and_mixed_forms_find_the_same_item() {
        for query in ["shigao", "shi gao", "SG", "shig", "sgao", "石gao", "shi镐"] {
            assert!(
                matching(query, Some(3), None).any(|entry| entry.item == Item::StonePick),
                "{query}"
            );
        }
        for query in ["铁ingot", "tieding ingot", "ＴＩＥ ingot"] {
            let items: Vec<_> = matching(query, Some(1), None)
                .map(|entry| entry.item)
                .collect();
            assert_eq!(items, [Item::Iron], "{query}");
        }
        assert_eq!(
            matching("td ingot", Some(1), None)
                .map(|entry| entry.item)
                .collect::<Vec<_>>(),
            [Item::Iron, Item::CopperIngot],
        );
        assert_eq!(
            matching("muban", Some(1), None)
                .map(|entry| entry.item)
                .collect::<Vec<_>>(),
            [Item::Lumber],
        );
        assert!(matching("shigao", Some(1), None).next().is_none());
        assert!(matching("zzqjx", None, None).next().is_none());
    }

    #[test]
    fn browsing_and_search_keep_related_variants_in_catalog_order() {
        assert_eq!(
            matching(
                "",
                Some(1),
                GROUPS.iter().position(|group| group.label == "木材")
            )
            .map(|entry| entry.item)
            .collect::<Vec<_>>(),
            [
                Item::Log,
                Item::BirchLog,
                Item::SpruceLog,
                Item::PoplarLog,
                Item::AcaciaLog,
                Item::Lumber,
                Item::Stick
            ],
        );
        assert_eq!(
            matching("木板", Some(1), None)
                .map(|entry| entry.item)
                .collect::<Vec<_>>(),
            [Item::Lumber],
        );
        let drinks = GROUPS.iter().position(|group| group.label == "饮品");
        assert_eq!(
            matching("熟水", Some(4), drinks)
                .map(|entry| entry.item)
                .collect::<Vec<_>>(),
            [Item::BoiledWaterCup, Item::GlassBoiledWater],
        );
        assert_eq!(
            matching("iron", Some(1), None)
                .map(|entry| entry.item)
                .collect::<Vec<_>>(),
            [Item::IronOre, Item::Iron, Item::IronBlock],
        );
    }

    #[test]
    fn food_and_drink_keep_distinct_homes_and_specialties_match_the_kitchen() {
        use engine_core::{content::ItemCategory, kitchen};

        for entry in entries() {
            let group = &GROUPS[entry.group];
            if matches!(
                entry.item.category(),
                ItemCategory::Food | ItemCategory::Drink
            ) {
                assert_eq!(SECTIONS[group.section], "农作与食物", "{:?}", entry.item);
            }
            assert_eq!(
                group.label == "饮品",
                entry.item.category() == ItemCategory::Drink,
                "{:?}",
                entry.item
            );
            assert_eq!(
                group.label == "名菜",
                kitchen::specialty(entry.item),
                "{:?}",
                entry.item
            );
        }

        for (item, section, subgroup) in [
            (Item::RawAnimalFat, "厨房", "调味与烹调"),
            (Item::WoolCoat, "工具与装备", "防具"),
            (Item::WoolYarn, "资源与材料", "植物与手作材料"),
            (Item::GlassCharge, "资源与材料", "玻璃原料与模具"),
            (Item::GlassCup, "容器", "杯碗与餐具"),
            (Item::WoodenBucket, "容器", "桶"),
            (Item::StoneBoundChest, "设施与信号", "储存与物流"),
            (Item::FertilizerVat, "设施与信号", "农田与肥料"),
            (Item::WoodenWaterwheel, "设施与信号", "水力传动与加工"),
            (Item::KitchenPrepBoard, "厨房", "备料与厨房储物"),
            (Item::FreshCheese, "农作与食物", "腌制与风干食物"),
        ] {
            let entry = entries().iter().find(|entry| entry.item == item).unwrap();
            let group = &GROUPS[entry.group];
            assert_eq!((SECTIONS[group.section], group.label), (section, subgroup));
            assert!(
                matching(entry.id, Some(group.section), Some(entry.group))
                    .any(|result| result.item == item)
            );
        }
    }

    #[test]
    fn live_water_and_drive_parts_keep_their_categories_and_alternate_names() {
        for (item, label, query) in [
            (Item::GrassCord, "植物与手作材料", "棉绳"),
            (Item::GrassCord, "植物与手作材料", "草绳"),
            (Item::GrassCord, "植物与手作材料", "羊毛绳"),
            (Item::ShortAxle, "水力传动与加工", "短轴"),
            (Item::WoodenElbow, "水力传动与加工", "换向"),
            (Item::WoodenSplitter, "水力传动与加工", "分动箱"),
            (Item::WoodenClutch, "水力传动与加工", "离合器"),
            (Item::WoodenWaterMerger, "蓄水与管路", "合流"),
            (Item::DamOutlet, "蓄水与管路", "坝口"),
            (Item::MasonryBundle, "砌块与构件", "筑坝"),
        ] {
            let group = GROUPS.iter().position(|g| g.label == label).unwrap();
            assert!(
                matching(query, Some(GROUPS[group].section), Some(group)).any(|e| e.item == item),
                "{item:?} / {query}"
            );
        }
        assert_eq!(chinese_name(Item::ShortAxle), Some("木制传动轴"));
        assert_eq!(chinese_name(Item::GrassCord), Some("绳子"));
        assert!(matching("预制木闸石坝", None, None).next().is_none());
    }

    #[test]
    fn catalog_covers_every_item_once_and_filters_names_ids_and_tags() {
        let available = Item::ALL.iter().filter(|&&item| !item.is_retired());
        assert_eq!(entries().len(), available.clone().count());
        let mut desks = matching("农作台", None, None).map(|entry| entry.item);
        assert!(desks.any(|item| item == Item::BreedingTable));
        assert!(entries().iter().all(|entry| entry.item != Item::FarmTable));
        assert!(matching("石臼", None, None).next().is_none());
        assert!(entries().iter().all(|entry| !entry.item.is_retired()));
        for item in available {
            assert_eq!(
                entries().iter().filter(|entry| entry.item == *item).count(),
                1
            );
        }
        assert!(
            matching("石镐 sandbox:stone_pick", None, None)
                .any(|entry| entry.item == Item::StonePick)
        );
        assert!(
            matching("ＭＩＮＥＣＲＡＦＴ：oak_log", None, None)
                .any(|entry| entry.item == Item::Log)
        );
        assert!(matching("燃料 木", Some(1), None).any(|entry| entry.item == Item::Log));
        assert!(matching("铁矿", Some(4), None).next().is_none());
        assert!(
            matching("minecraft:birch_sapling 树苗", Some(0), None)
                .any(|entry| entry.item == Item::BirchSapling)
        );
        assert!(matching("鸢尾 sandbox:iris", Some(0), None).any(|entry| entry.item == Item::Iris));
    }
}
