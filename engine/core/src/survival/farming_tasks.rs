use super::{StoneAgeProgress, Survival};
use crate::{
    content::Item,
    research::{Observation, Project},
};
use serde::{Deserialize, Serialize};

pub const GRAIN_RESERVE: u32 = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FarmingTaskKind {
    Entry,
    Main,
    Optional,
    Alternate,
    Graduation,
    Guide,
}

#[derive(Clone, Copy)]
pub struct FarmingTaskInfo {
    pub kind: FarmingTaskKind,
    pub title: &'static str,
    pub note: &'static str,
}

macro_rules! farming_tasks {
    ($( $id:ident, $kind:ident, $title:literal, $note:literal; )+) => {
        #[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
        pub enum FarmingTask { $($id),+ }

        impl FarmingTask {
            pub const ALL: &[Self] = &[$(Self::$id),+];

            pub const fn id(self) -> &'static str {
                match self { $(Self::$id => stringify!($id)),+ }
            }

            pub fn from_id(id: &str) -> Option<Self> {
                match id { $(stringify!($id) => Some(Self::$id),)+ _ => None }
            }

            pub const fn info(self) -> FarmingTaskInfo {
                match self {
                    $(Self::$id => FarmingTaskInfo { kind: FarmingTaskKind::$kind, title: $title, note: $note }),+
                }
            }
        }
    }
}

farming_tasks! {
    Bench, Entry, "高级工作台", "小窑烧出的普通砖能做高级工作台。";
    ResearchDesk, Main, "农作台", "在农作台研究已记录的课题。";
    Paper, Main, "纸笔制作", "纸笔可记录现场观察。";
    FlowNote, Main, "记录流水", "手持纸笔对准流水，出现「记录」时按提示键。";
    RipeNote, Main, "记录熟麦", "熟麦记录可用于石磨和脱粒机研究。";
    SieveNote, Optional, "记录筛架", "装网的手筛能启发风选研究。";
    PeelNote, Optional, "记录去皮木", "去皮木段可用于研究木料机和树皮抄纸。";
    WaterwheelStudy, Main, "水车研究", "解锁木水轮和提水斗。离开农作台不会打断研究。";
    Parts, Main, "木轮毂", "木轮毂用于水轮和木车的车轮。";
    Wheel, Main, "木水轮", "流水推动水轮下缘。";
    Axle, Main, "短轴传动", "短轴把动力传给相邻设备。";
    Mill, Main, "水力石磨", "水力石磨能磨粮，也能湿磨豆薯。";
    Power, Graduation, "水力制粉", "从水力石磨取出粗麦粉。";
    FineFlour, Optional, "细粉与麸皮", "细粉可烘焙，麸皮可作饲料或堆肥。";
    WetMill, Optional, "湿磨", "接清水湿磨豆薯，渣料可堆肥。";
    Saw, Optional, "水力木料机", "整木可机切成木材、木棍或木渠。";
    BarkPaper, Optional, "树皮抄纸", "树皮也能抄纸。";
    WorkPowered, Optional, "工作台助力", "接入水力能加快部分木作。";
    Cart, Optional, "木车", "木车有 18 格货位。";
    Haul, Optional, "木车运输", "停车打开货箱，可从背包一键装车。";
    Road, Optional, "砖路", "平整砖路方便步行和拖车。";
    Store, Main, "储粮柜", "储粮柜能分存种子和农产。";
    JarShelf, Alternate, "大罐储粮", "大罐也能储粮留种。";
    Stock, Main, "农产入仓", "把农产或种子存入储粮柜或带盖大罐。";
    Reserve, Graduation, "粮食储备", "小麦、稻米、大豆、菜豆和花生共储备 64 份。";
    Sickle, Optional, "石镰", "石镰能收割同层 3×3 内的同种成熟作物。";
    Scythe, Optional, "留茬收割", "持镰右键收割，默认留茬。原株会再长。";
    Bundle, Optional, "连秆打捆", "蹲下右键切到打捆，再右键收下成熟小麦。";
    Thresh, Optional, "手工脱粒", "手打麦捆，分出带糠麦粮、麦种和长秆。";
    AutoThresh, Optional, "水力脱粒机", "水力脱粒机能整批处理麦捆。";
    Wind, Optional, "水力风选机", "水力风选机能批量清理带糠麦粮。";
    Sort, Optional, "麦粮除杂", "装网手筛和水力风选机都能从带糠麦粮分出麦粒和秕壳。";
    Shelter, Optional, "高作业棚", "高作业棚能遮雨，梁下可以挂灯。";
    DryRack, Optional, "晾晒架", "晾晒架可挂皮料和食材。";
    DryFood, Optional, "菜干", "菜干更易保存。";
    GateCore, Main, "木闸坝芯", "坝芯控制石坝出水。";
    CutStone, Main, "粗砌石", "粗砌石构成石坝的承重面。";
    Dam, Main, "木闸石坝", "木闸石坝能直接给管网供水。";
    Tank, Alternate, "高位水箱", "水箱要高过用水处。";
    Chisel, Optional, "石凿开渠", "石凿能把去皮木段开成木渠。";
    Ground, Alternate, "木渠引水", "用木渠把高处的水引入水箱。";
    Lift, Alternate, "提水斗", "带斗水轮能把低处的水提进水箱。";
    Supply, Main, "持续供水", "坝口或持续补水的水箱都能供水。";
    Spray, Main, "开阀喷灌", "喷头能浇到下方 3×3 的耕地。";
    Irrigated, Graduation, "灌溉收成", "收获一株生长期间接受过灌溉的作物。";
    Branch, Optional, "分水构件", "观察有水的木水箱可研究分水构件。";
    Zones, Optional, "分区灌溉", "用两只阀分别照料两块田。";
    Tailwater, Optional, "尾水利用", "轮后有落差时还能接水。";
    Trough, Optional, "水槽补水", "清水管可给圈舍水槽补水。";
    Root, Optional, "根灌与覆盖", "根灌给树苗供水，树皮覆盖有助生长。";
    Manure, Optional, "圈肥", "圈舍供养稳定后能收圈肥。";
    Compost, Optional, "堆肥", "长秆、麸皮、油饼和圈肥等都能堆肥。";
    WaterMix, Optional, "水力搅拌机", "一台搅拌机可轮换拌肥、拌泥和拌砂浆。";
    Fertilizer, Optional, "肥液入缸", "肥料母液存入专用木缸。";
    Dose, Optional, "兑肥灌溉", "阀门可按比例兑肥。";
    Soil, Guide, "地力", "连作消耗地力，薄肥能维持普通田。";
    Cellar, Optional, "覆土地窖", "覆土地窖能延缓鲜食腐败。";
    Preserve, Optional, "鲜食入窖", "把鲜食放进窖架。";
    Spindle, Optional, "手纺锭", "手纺锭能纺棉线和毛纱。";
    Cotton, Optional, "棉线", "把棉絮纺成棉线。";
    Weaver, Optional, "木织机", "木织机能织棉布和毛布。";
    Loom, Optional, "棉布", "棉布可做滤布、粮袋和背包。";
    WoolCoat, Optional, "羊毛外衣", "羊毛纺纱织布后可制保暖外衣。";
    GrainBag, Optional, "粮袋", "粮袋可分装同种干料。";
    Bag, Optional, "棉布背包", "背包内的大宗货物按半重计算。";
    Filter, Optional, "滤布", "滤布可用于榨油和沥乳清。";
    Press, Optional, "木榨", "木榨能榨蔗汁，装滤布还能榨油。";
    Cane, Optional, "甘蔗榨汁", "蔗汁可以熬糖。";
    Sugar, Optional, "粗糖", "熬浓蔗汁，冷却取糖。";
    Oil, Optional, "花生油", "花生油可烹饪、点灯，油饼可堆肥。";
    StoneStove, Optional, "石灶", "石灶上的陶锅能分次取熟水。";
    Cheese, Optional, "鲜奶酪", "温奶凝乳后，用滤布沥去乳清。";
    AnimalOil, Optional, "动物油", "动物脂肪能炼成灯油。";
    Lamp, Optional, "陶油灯", "动物油和植物油都能点灯。";
    Kitchen, Optional, "厨台", "厨台用于备料、配餐和拼盘。";
    DailyMeal, Optional, "家常饭", "谷薯配蔬果，再选肉蛋或豆粥。";
    MealBox, Optional, "餐盒", "餐盒能分装熟食。";
    Waterbag, Optional, "水袋", "普通水袋能装四杯水。";
    Tanning, Optional, "鞣皮水袋", "鞣皮水袋能装八杯水。";
    BakeOven, Optional, "砖烤炉", "砖烤炉能烤面包、点心和脆料。";
    Oven, Optional, "烤面包", "面团进砖烤炉就能烤面包。";
    Pastry, Optional, "草莓点心", "面团配草莓、糖和食用油做点心。";
    GrainPowder, Guide, "谷薯熟粉", "谷薯脆饼可磨成谷薯熟粉。";
    BeanPowder, Guide, "熟豆粉", "煮熟杂豆，烘脆后磨粉。";
    VegPowder, Guide, "蔬菌粉", "什锦蔬菌干可磨成蔬菌粉。";
    Paste, Guide, "浓果膏", "糖渍草莓与西瓜可熬成果膏。";
    Ration, Guide, "压缩饼干", "慢烘饼坯，用木榨压实封包。";
    SmallKiln, Guide, "窑场备砖", "普通砖砌炉身，高温砖用于受热面。";
    Pit, Main, "砖砌大炭坑", "砖砌大炭坑能成批装入原木。";
    CoalOut, Graduation, "批量烧炭", "从大炭坑取出冷却的木炭。";
    Kiln, Main, "大陶窑", "大陶窑独立搭建，窑室决定装量。";
    Mold, Optional, "四联石模", "一面石模能同时做四块砖坯。";
    Mix, Optional, "水力拌泥", "水力拌泥一次能填一副四联模。";
    Fill, Optional, "砖坯入模", "用同一种砖泥填满四腔。";
    Dryer, Optional, "低温烘干炉", "低温烘干炉能整模烘坯。";
    Dry, Optional, "干坯脱模", "砖坯干透后可取回石模。";
    Brick, Graduation, "大窑出炉", "从大陶窑取出烧成砖或带盖大罐。";
    OtherBrick, Optional, "铺地砖", "铺地砖可修整运输路面。";
    Jar, Alternate, "带盖大罐", "带盖大罐能储存谷物和种子。";
    Windbox, Optional, "木风箱", "木风箱能给大陶窑和低温炉送风。";
    Bellows, Optional, "鼓风增装", "鼓风能提高大陶窑的单炉装量。";
    Lime, Optional, "砂浆砌墙", "石灰砂浆可用于砖墙勾缝。";
    Warm, Optional, "农田供暖", "暖炉能减轻寒冷对作物的影响。";
    Coal, Guide, "标记煤层", "石路标可以标记煤层。";
}

impl FarmingTask {
    pub const GRADUATION: [Self; 5] = [
        Self::Reserve,
        Self::Irrigated,
        Self::Power,
        Self::Brick,
        Self::CoalOut,
    ];
}

impl StoneAgeProgress {
    pub fn farming_task_achieved(&self, task: FarmingTask) -> bool {
        use FarmingTask::*;
        let p = self;
        p.farming_events.contains(&task)
            || match task {
                Bench => p.first_advanced_workbench.is_some(),
                ResearchDesk => p.first_research_desk || p.first_farm_study,
                Parts => p.first_wheel_hub.is_some(),
                Wheel => p.first_turning_wheel.is_some(),
                Axle => p.first_driven_load.is_some(),
                Power => p.first_milled_flour.is_some(),
                Mill => p.first_milled_flour.is_some(),
                FineFlour => p.first_sifted_flour.is_some(),
                WetMill => p.first_wet_mill.is_some(),
                Saw => p.first_timber_product.is_some(),
                WorkPowered => p.first_assisted_work.is_some(),
                Cart => p.first_cart_placed.is_some(),
                Haul => p.first_cart_hauled.is_some(),
                Road => p.first_paved_road.is_some(),
                Store => p.first_grain_cabinet.is_some(),
                JarShelf => p.first_grain_jar_storage.is_some(),
                Stock => p.first_grain_storage.is_some(),
                Scythe => p.first_scythe_harvest.is_some(),
                Bundle => p.first_wheat_sheaf.is_some(),
                Shelter => p.first_workshop_shelter.is_some(),
                DryFood => p.first_dried_food.is_some(),
                Dam => p.first_operating_dam.is_some(),
                Tank => p.first_water_tank.is_some(),
                Ground => p.first_gravity_fill.is_some(),
                Lift => p.first_lifted_fill.is_some(),
                Supply => {
                    p.first_operating_dam.is_some()
                        || p.first_gravity_fill.is_some()
                        || p.first_lifted_fill.is_some()
                }
                Spray => p.first_sprinkler_delivery.is_some(),
                Zones => p.first_irrigation_zones.is_some(),
                Tailwater => p.first_used_tailwater.is_some(),
                Trough => p.first_plumbed_trough.is_some(),
                Manure => p.first_manure.is_some(),
                Fertilizer => p.first_fertilizer_vat.is_some(),
                Dose => p.first_fertilized_soil.is_some(),
                Cellar => p.first_cellar_shelf.is_some(),
                Preserve => p.first_cellar_food.is_some(),
                Cotton => p.first_cotton_thread.is_some(),
                Loom => p.first_woven_cloth.is_some(),
                WoolCoat => p.wore_wool_coat,
                GrainBag => p.first_grain_transfer,
                Filter => p.first_installed_filter.is_some(),
                Cane => p.first_cane_juice.is_some(),
                Sugar => p.first_raw_sugar.is_some(),
                Oil => p.first_peanut_oil.is_some(),
                StoneStove => p.first_stove_job.is_some(),
                Cheese => p.first_fresh_cheese.is_some(),
                AnimalOil => p.first_rendered_animal_oil.is_some(),
                Lamp => p.first_lit_oil_lamp.is_some(),
                Kitchen => p.first_kitchen_table.is_some(),
                DailyMeal => p.first_homestyle_meal.is_some(),
                MealBox => p.first_packed_meal,
                Waterbag => p.drank_from_waterskin,
                Tanning => p.drank_from_durable_waterskin,
                Oven => p.first_baked_bread.is_some(),
                Pastry => p.first_baked_pastry.is_some(),
                Ration => p.first_biscuit_press.is_some(),
                SmallKiln => p.first_fired_kiln.is_some(),
                Pit => p.first_brick_charcoal_pit.is_some(),
                CoalOut => p.first_large_charcoal.is_some(),
                Kiln => p.first_large_kiln.is_some(),
                Mold => p.first_mold_carved.is_some(),
                Mix => p.first_mixed_brick_mud.is_some(),
                Fill => p.first_filled_brick_mold.is_some(),
                Dryer => p.first_brick_dryer.is_some(),
                Dry => p.first_demolded_bricks.is_some(),
                Brick => p.first_large_kiln_bricks.is_some() || p.first_fired_grain_jar.is_some(),
                OtherBrick => p.first_paving_bricks.is_some(),
                Jar => p.first_fired_grain_jar.is_some(),
                Bellows => p.first_assisted_kiln_batch.is_some(),
                Lime => p.first_mortared_wall.is_some(),
                Warm => p.first_warmed_crop.is_some(),
                Coal => p.first_coal_waymarker.is_some(),
                _ => false,
            }
    }

    pub(super) fn record_farming(&mut self, task: FarmingTask) {
        self.farming_events.insert(task);
    }

    pub(super) fn record_farming_product(&mut self, item: Item) {
        use FarmingTask::*;
        self.record_farming(match item {
            Item::PaperAndPen => Paper,
            Item::StoneScythe => Sickle,
            Item::RoughMasonry => CutStone,
            Item::WoodenDamGate => GateCore,
            Item::HandSpindle => Spindle,
            Item::CottonBackpack => Bag,
            Item::FilterCloth => Filter,
            Item::GrainPotatoFlour => GrainPowder,
            Item::CookedBeanFlour => BeanPowder,
            Item::VegetableMushroomFlour => VegPowder,
            _ => return,
        });
    }

    pub(super) fn record_farming_placement(&mut self, item: Item) {
        use FarmingTask::*;
        self.record_farming(match item {
            Item::DryingRack => DryRack,
            Item::WoodenPress => Press,
            Item::WoodenLoom => Weaver,
            Item::BrickOven => BakeOven,
            _ => return,
        });
    }
}

impl Survival {
    pub fn farming_task_achieved(&self, task: FarmingTask) -> bool {
        use FarmingTask::*;
        self.stone_age_progress.farming_task_achieved(task)
            || match task {
                FlowNote => self
                    .farm_research
                    .has_observation(Observation::FlowingWater),
                RipeNote => self.farm_research.has_observation(Observation::RipeWheat),
                SieveNote => self.farm_research.has_observation(Observation::BuiltScreen),
                PeelNote => self.farm_research.has_observation(Observation::PeeledWood),
                WaterwheelStudy => self.farm_research.complete(Project::Waterwheel),
                Branch => self.farm_research.complete(Project::Junction),
                _ => false,
            }
    }
}
