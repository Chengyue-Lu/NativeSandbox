#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum NodeId {
    Start,
    Harvest,
    Sow,
    Store,
    Stock,
    Scythe,
    JarShelf,
    Bench,
    Parts,
    Wheel,
    Tank,
    Ground,
    Lift,
    Supply,
    Spray,
    Zones,
    Axle,
    Mill,
    Sort,
    Thresh,
    WorkPowered,
    Saw,
    Mix,
    Power,
    Pit,
    CoalOut,
    Mold,
    Fill,
    Dryer,
    Dry,
    Kiln,
    Jar,
    Brick,
    Bellows,
    Warm,
    Lime,
    Copper,
    Cart,
    Haul,
    Road,
    Trough,
    Parents,
    Paper,
    Records,
    Kitchen,
    Cheese,
    Cotton,
    Loom,
    Cane,
    Sugar,
    DryFood,
    Ore,
    Reserve,
    Coal,
}

pub(super) struct Node {
    pub id: NodeId,
    pub point: [f32; 2],
    pub label: &'static str,
}

impl Node {
    const fn new(id: NodeId, point: [f32; 2], label: &'static str) -> Self {
        Self { id, point, label }
    }
}

pub(super) const NODES: &[Node] = &[
    Node::new(NodeId::Start, [0.0, 145.0], "从这里开始"),
    Node::new(NodeId::Harvest, [276.0, -72.0], "收成熟作物"),
    Node::new(NodeId::Sow, [138.0, -72.0], "播下一畦"),
    Node::new(NodeId::Store, [138.0, 0.0], "设储粮点"),
    Node::new(NodeId::Stock, [414.0, 0.0], "把收成存进仓"),
    Node::new(NodeId::Scythe, [414.0, -72.0], "镰刀收一片田"),
    Node::new(NodeId::JarShelf, [552.0, -72.0], "大陶罐入仓"),
    Node::new(NodeId::Bench, [138.0, 145.0], "高级工作台"),
    Node::new(NodeId::Parts, [276.0, 145.0], "轮毂与短轴"),
    Node::new(NodeId::Wheel, [414.0, 145.0], "让水轮转起来"),
    Node::new(NodeId::Tank, [276.0, 305.0], "搭高位水箱"),
    Node::new(NodeId::Ground, [414.0, 370.0], "上游木渠"),
    Node::new(NodeId::Lift, [414.0, 225.0], "水轮提水"),
    Node::new(NodeId::Supply, [552.0, 305.0], "确认持续进水"),
    Node::new(NodeId::Spray, [690.0, 305.0], "接第一只喷头"),
    Node::new(NodeId::Zones, [828.0, 305.0], "两区实际受水"),
    Node::new(NodeId::Axle, [552.0, 145.0], "给机器接短轴"),
    Node::new(NodeId::Mill, [690.0, 64.0], "石磨出麦粉"),
    Node::new(NodeId::Sort, [828.0, 64.0], "风选出净种"),
    Node::new(NodeId::Thresh, [966.0, 64.0], "脱出谷粒"),
    Node::new(NodeId::WorkPowered, [1104.0, 64.0], "水力工作台"),
    Node::new(NodeId::Saw, [1104.0, 137.0], "水力木料机"),
    Node::new(NodeId::Mix, [1104.0, 219.0], "拌一批砖泥"),
    Node::new(NodeId::Power, [828.0, 145.0], "取任一水力成品"),
    Node::new(NodeId::Pit, [138.0, 590.0], "搭大炭坑"),
    Node::new(NodeId::CoalOut, [276.0, 590.0], "收一整炉炭"),
    Node::new(NodeId::Mold, [552.0, 735.0], "刻四联石模"),
    Node::new(NodeId::Fill, [690.0, 735.0], "往石模填泥"),
    Node::new(NodeId::Dryer, [690.0, 825.0], "搭烘干炉"),
    Node::new(NodeId::Dry, [828.0, 735.0], "烘干并脱模"),
    Node::new(NodeId::Kiln, [552.0, 590.0], "搭大陶窑"),
    Node::new(NodeId::Jar, [690.0, 515.0], "烧大陶罐"),
    Node::new(NodeId::Brick, [828.0, 590.0], "烧成一批砖"),
    Node::new(NodeId::Bellows, [690.0, 665.0], "给窑接风箱"),
    Node::new(NodeId::Warm, [414.0, 661.0], "给田地供暖"),
    Node::new(NodeId::Lime, [966.0, 650.0], "石灰做铺面"),
    Node::new(NodeId::Copper, [414.0, 745.0], "装上铜刃"),
    Node::new(NodeId::Cart, [276.0, 64.0], "装起木车"),
    Node::new(NodeId::Haul, [414.0, 64.0], "运回一车货"),
    Node::new(NodeId::Road, [552.0, 64.0], "铺一段砖路"),
    Node::new(NodeId::Trough, [690.0, 384.0], "给水槽补水"),
    Node::new(NodeId::Parents, [276.0, -154.0], "选一组亲本"),
    Node::new(NodeId::Paper, [276.0, -232.0], "抄一张纸"),
    Node::new(NodeId::Records, [414.0, -154.0], "记录试种"),
    Node::new(NodeId::Kitchen, [690.0, -154.0], "做一次配餐"),
    Node::new(NodeId::Cheese, [828.0, -154.0], "做鲜奶酪"),
    Node::new(NodeId::Cotton, [690.0, -232.0], "纺棉线"),
    Node::new(NodeId::Loom, [828.0, -232.0], "织一块布"),
    Node::new(NodeId::Cane, [690.0, -310.0], "压蔗汁"),
    Node::new(NodeId::Sugar, [828.0, -310.0], "收浓成粗糖"),
    Node::new(NodeId::DryFood, [552.0, -232.0], "晾一架菜干"),
    Node::new(NodeId::Ore, [138.0, 443.0], "从露头采铁"),
    Node::new(NodeId::Reserve, [414.0, 443.0], "留一份矿样"),
    Node::new(NodeId::Coal, [276.0, 510.0], "标记煤层"),
];

pub(super) struct Route {
    pub from: NodeId,
    pub to: NodeId,
    pub side: bool,
    pub bends: &'static [[f32; 2]],
}

impl Route {
    const fn main(from: NodeId, to: NodeId, bends: &'static [[f32; 2]]) -> Self {
        Self {
            from,
            to,
            side: false,
            bends,
        }
    }

    const fn side(from: NodeId, to: NodeId, bends: &'static [[f32; 2]]) -> Self {
        Self {
            from,
            to,
            side: true,
            bends,
        }
    }
}

// These routes only draw the map. Task availability and completion use their own facts.
pub(super) const ROUTES: &[Route] = &[
    Route::main(NodeId::Start, NodeId::Store, &[[0.0, 0.0]]),
    Route::main(NodeId::Store, NodeId::Stock, &[]),
    Route::main(NodeId::Start, NodeId::Bench, &[]),
    Route::main(NodeId::Bench, NodeId::Parts, &[]),
    Route::main(NodeId::Parts, NodeId::Wheel, &[]),
    Route::main(NodeId::Wheel, NodeId::Axle, &[]),
    Route::main(NodeId::Axle, NodeId::Power, &[]),
    Route::main(
        NodeId::Bench,
        NodeId::Tank,
        &[[138.0, 265.0], [276.0, 265.0]],
    ),
    Route::main(NodeId::Tank, NodeId::Supply, &[]),
    Route::main(NodeId::Supply, NodeId::Spray, &[]),
    Route::main(NodeId::Spray, NodeId::Zones, &[]),
    Route::main(NodeId::Start, NodeId::Ore, &[[0.0, 443.0]]),
    Route::main(NodeId::Ore, NodeId::Reserve, &[]),
    Route::side(NodeId::Store, NodeId::Sow, &[]),
    Route::side(NodeId::Sow, NodeId::Harvest, &[]),
    Route::side(NodeId::Harvest, NodeId::Scythe, &[]),
    Route::side(
        NodeId::Stock,
        NodeId::JarShelf,
        &[[485.0, 0.0], [485.0, -72.0]],
    ),
    Route::side(NodeId::Harvest, NodeId::Parents, &[]),
    Route::side(NodeId::Parents, NodeId::Records, &[]),
    Route::side(
        NodeId::Paper,
        NodeId::Records,
        &[[345.0, -232.0], [345.0, -154.0]],
    ),
    Route::side(NodeId::Parents, NodeId::Paper, &[]),
    Route::side(
        NodeId::Harvest,
        NodeId::Kitchen,
        &[[344.0, -72.0], [344.0, -112.0], [690.0, -112.0]],
    ),
    Route::side(NodeId::Kitchen, NodeId::Cheese, &[]),
    Route::side(
        NodeId::Harvest,
        NodeId::Cotton,
        &[
            [345.0, -72.0],
            [345.0, -195.0],
            [638.0, -195.0],
            [638.0, -232.0],
        ],
    ),
    Route::side(NodeId::Cotton, NodeId::Loom, &[]),
    Route::side(
        NodeId::Harvest,
        NodeId::Cane,
        &[[345.0, -72.0], [345.0, -310.0]],
    ),
    Route::side(NodeId::Cane, NodeId::Sugar, &[]),
    Route::side(
        NodeId::Kitchen,
        NodeId::DryFood,
        &[[621.0, -154.0], [621.0, -232.0]],
    ),
    Route::side(
        NodeId::Bench,
        NodeId::Cart,
        &[[205.0, 145.0], [205.0, 64.0]],
    ),
    Route::side(NodeId::Cart, NodeId::Haul, &[]),
    Route::side(NodeId::Haul, NodeId::Road, &[]),
    Route::side(
        NodeId::Tank,
        NodeId::Ground,
        &[[344.0, 305.0], [344.0, 370.0]],
    ),
    Route::side(
        NodeId::Ground,
        NodeId::Supply,
        &[[485.0, 370.0], [485.0, 305.0]],
    ),
    Route::side(NodeId::Wheel, NodeId::Lift, &[]),
    Route::side(
        NodeId::Lift,
        NodeId::Supply,
        &[[485.0, 225.0], [485.0, 305.0]],
    ),
    Route::side(NodeId::Spray, NodeId::Trough, &[]),
    Route::side(
        NodeId::Axle,
        NodeId::Mill,
        &[[613.0, 145.0], [613.0, 106.0], [690.0, 106.0]],
    ),
    Route::side(
        NodeId::Axle,
        NodeId::Sort,
        &[[613.0, 145.0], [613.0, 106.0], [828.0, 106.0]],
    ),
    Route::side(
        NodeId::Axle,
        NodeId::Thresh,
        &[[613.0, 145.0], [613.0, 106.0], [966.0, 106.0]],
    ),
    Route::side(
        NodeId::Axle,
        NodeId::WorkPowered,
        &[[613.0, 145.0], [613.0, 106.0], [1104.0, 106.0]],
    ),
    Route::side(
        NodeId::Axle,
        NodeId::Saw,
        &[
            [613.0, 145.0],
            [613.0, 106.0],
            [1041.0, 106.0],
            [1041.0, 137.0],
        ],
    ),
    Route::side(
        NodeId::Axle,
        NodeId::Mix,
        &[
            [613.0, 145.0],
            [613.0, 106.0],
            [1041.0, 106.0],
            [1041.0, 219.0],
        ],
    ),
    Route::side(NodeId::Ore, NodeId::Coal, &[[205.0, 443.0], [205.0, 510.0]]),
    Route::side(
        NodeId::Start,
        NodeId::Pit,
        &[[-59.0, 145.0], [-59.0, 590.0]],
    ),
    Route::side(NodeId::Pit, NodeId::CoalOut, &[]),
    Route::side(NodeId::CoalOut, NodeId::Kiln, &[]),
    Route::side(
        NodeId::CoalOut,
        NodeId::Warm,
        &[[345.0, 590.0], [345.0, 661.0]],
    ),
    Route::side(
        NodeId::CoalOut,
        NodeId::Copper,
        &[[348.0, 590.0], [348.0, 745.0]],
    ),
    Route::side(NodeId::Kiln, NodeId::Jar, &[[620.0, 590.0], [620.0, 515.0]]),
    Route::side(NodeId::Kiln, NodeId::Brick, &[]),
    Route::side(
        NodeId::Kiln,
        NodeId::Bellows,
        &[[620.0, 590.0], [620.0, 665.0]],
    ),
    Route::side(NodeId::Kiln, NodeId::Mold, &[]),
    Route::side(NodeId::Mold, NodeId::Fill, &[]),
    Route::side(NodeId::Fill, NodeId::Dry, &[]),
    Route::side(NodeId::Fill, NodeId::Dryer, &[]),
    Route::side(
        NodeId::Dryer,
        NodeId::Dry,
        &[[756.0, 825.0], [756.0, 735.0]],
    ),
    Route::side(NodeId::Dry, NodeId::Brick, &[]),
    Route::side(
        NodeId::Brick,
        NodeId::Lime,
        &[[897.0, 590.0], [897.0, 650.0]],
    ),
];

pub(super) fn node(id: NodeId) -> &'static Node {
    &NODES[id as usize]
}
