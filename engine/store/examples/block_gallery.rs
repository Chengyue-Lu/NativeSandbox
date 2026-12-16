use std::{collections::BTreeSet, env, fs, path::PathBuf};

use engine_core::{
    AIR, BlockPosition, BlockState, Game, GameSnapshot, SECTION_BLOCKS, Survival, block_name,
    content::*,
};
use engine_store::WorldStore;
use serde::Serialize;
use serde_json::{Value, json};

const PER_ROW: usize = 6;
const ROW_SPACING: i32 = 16;

#[derive(Clone, Copy, Default)]
enum Detail {
    #[default]
    Standard,
    FurnaceLit,
    Lid(&'static str, u8),
    HopperEast,
    LeafCluster,
    Panes,
    WaterSlope,
    LavaSlope,
    CropStage(u16),
}

#[derive(Serialize)]
struct Card {
    code: String,
    state: BlockState,
    id: &'static str,
    label: &'static str,
    position: BlockPosition,
}

#[derive(Serialize)]
struct Row {
    group: &'static str,
    title: &'static str,
    feet: [f32; 3],
    pitch: f32,
    cards: Vec<Card>,
}

type Sample = (BlockState, &'static str, Detail);

fn base(states: &[(BlockState, &'static str)]) -> Vec<Sample> {
    states
        .iter()
        .map(|&(state, label)| (state, label, Detail::Standard))
        .collect()
}

fn groups() -> Vec<(&'static str, &'static str, Vec<Sample>)> {
    vec![
        (
            "land",
            "地形与岩层",
            base(&[
                (AIR, "空气"),
                (1, "试验板岩"),
                (2, "试验白垩岩"),
                (FOUNDATION, "基岩"),
                (STONE, "石头"),
                (COBBLESTONE, "圆石"),
                (ANDESITE, "安山岩"),
                (TUFF, "凝灰岩"),
                (OBSIDIAN, "黑曜石"),
                (DIRT, "泥土"),
                (GRASS, "草方块"),
                (COARSE_DIRT, "砂土"),
                (PODZOL, "灰化土"),
                (MUD, "泥巴"),
                (SAND, "沙子"),
                (GRAVEL, "沙砾"),
                (CLAY, "黏土块"),
            ]),
        ),
        (
            "plants",
            "木材、植物与作物",
            base(&[
                (LOG, "原木"),
                (PLANKS, "木板"),
                (LEAVES, "单块树叶"),
                (WOOD_SLAB, "木台阶"),
                (WILD_GRASS, "矮草丛"),
                (BUSH, "灌木"),
                (FERN, "蕨"),
                (SEAGRASS, "海草"),
                (RIVER_GRASS, "水下河草"),
                (SEA_PICKLE, "海泡菜"),
                (FARMLAND, "耕地"),
                (CROP, "小麦幼苗"),
                (YOUNG_CROP, "小麦生长期"),
                (RIPE_CROP, "成熟小麦"),
            ]),
        ),
        (
            "building",
            "储料、建筑与容器",
            base(&[
                (3, "试验铜块"),
                (COAL_ORE, "煤矿石"),
                (IRON_ORE, "铁矿石"),
                (COAL_BLOCK, "煤炭块"),
                (IRON_BLOCK, "铁块"),
                (COPPER_BLOCK, "铜块"),
                (GOLD_BLOCK, "金块"),
                (DIAMOND_BLOCK, "钻石块"),
                (GLASS, "玻璃"),
                (TINTED_GLASS, "遮光玻璃"),
                (FROSTED_GLASS, "磨砂玻璃"),
                (GLASS_PANE, "玻璃板"),
                (SPONGE, "海绵"),
                (WET_SPONGE, "湿海绵"),
                (BARREL, "木桶"),
                (CRAFTING_TABLE, "工作台"),
                (FURNACE, "熔炉"),
                (MODULE_SMELTER, "试验熔炉"),
                (STONE_BOUND_CHEST, "石框储物箱"),
                (HOPPER, "漏斗"),
                (LAMP, "灯"),
                (TORCH, "火把"),
            ]),
        ),
        (
            "fluids",
            "水、岩浆、火与冰雪",
            base(&[
                (SPRING, "水源"),
                (SHALLOW_FLOW_MIN, "水流 1"),
                (SHALLOW_FLOW_MIN + 1, "水流 2"),
                (SHALLOW_FLOW_MIN + 2, "水流 3"),
                (SHALLOW_FLOW_MAX, "水流 4"),
                (ICE, "冰"),
                (LAVA_SOURCE, "岩浆源"),
                (LAVA_FLOW_MIN, "岩浆流 1"),
                (LAVA_FLOW_MIN + 1, "岩浆流 2"),
                (LAVA_FLOW_MIN + 2, "岩浆流 3"),
                (LAVA_FLOW_MAX, "岩浆流 4"),
                (FIRE, "火"),
                (SNOW, "雪层"),
                (SNOW_BLOCK, "雪块"),
            ]),
        ),
        (
            "signals",
            "机关和信号状态",
            base(&[
                (RELAY, "试验继电器"),
                (SIGNAL_SWITCH, "开关关闭"),
                (SIGNAL_SWITCH_ON, "开关打开"),
                (ACTUATOR, "执行器未通电"),
                (ACTUATOR_ON, "执行器通电"),
                (SIGNAL_WIRE, "信号线 0"),
                (SIGNAL_WIRE + 1, "信号线 1"),
                (SIGNAL_WIRE + 2, "信号线 2"),
                (SIGNAL_WIRE + 3, "信号线 3"),
                (SIGNAL_WIRE + 4, "信号线 4"),
                (SIGNAL_WIRE + 5, "信号线 5"),
                (SIGNAL_WIRE + 6, "信号线 6"),
                (SIGNAL_WIRE + 7, "信号线 7"),
                (SIGNAL_WIRE + 8, "信号线 8"),
                (SIGNAL_WIRE + 9, "信号线 9"),
                (SIGNAL_WIRE + 10, "信号线 10"),
                (SIGNAL_WIRE + 11, "信号线 11"),
                (SIGNAL_WIRE + 12, "信号线 12"),
                (SIGNAL_WIRE + 13, "信号线 13"),
                (SIGNAL_WIRE + 14, "信号线 14"),
                (SIGNAL_WIRE_MAX, "信号线 15"),
            ]),
        ),
        (
            "details",
            "朝向、开合与连接",
            vec![
                (STONE_BOUND_CHEST, "箱盖关闭 · 北", Detail::Lid("north", 0)),
                (STONE_BOUND_CHEST, "箱盖打开 · 北", Detail::Lid("north", 10)),
                (STONE_BOUND_CHEST, "箱盖半开 · 北", Detail::Lid("north", 5)),
                (STONE_BOUND_CHEST, "箱盖打开 · 东", Detail::Lid("east", 10)),
                (STONE_BOUND_CHEST, "箱盖打开 · 南", Detail::Lid("south", 10)),
                (STONE_BOUND_CHEST, "箱盖打开 · 西", Detail::Lid("west", 10)),
                (FURNACE, "熔炉点燃", Detail::FurnaceLit),
                (HOPPER, "漏斗向东", Detail::HopperEast),
                (LEAVES, "树叶相邻", Detail::LeafCluster),
                (GLASS_PANE, "玻璃板连接", Detail::Panes),
                (SPRING, "相邻水面坡度", Detail::WaterSlope),
                (LAVA_SOURCE, "相邻岩浆坡度", Detail::LavaSlope),
            ],
        ),
        (
            "wheat",
            "小麦八阶段",
            vec![
                (CROP, "小麦 0 · 播种", Detail::CropStage(0)),
                (CROP, "小麦 1", Detail::CropStage(60)),
                (CROP, "小麦 2", Detail::CropStage(120)),
                (CROP, "小麦 3", Detail::CropStage(180)),
                (YOUNG_CROP, "小麦 4", Detail::CropStage(240)),
                (YOUNG_CROP, "小麦 5", Detail::CropStage(300)),
                (YOUNG_CROP, "小麦 6", Detail::CropStage(360)),
                (RIPE_CROP, "小麦 7 · 成熟", Detail::CropStage(480)),
            ],
        ),
    ]
}

fn put(snapshot: &mut GameSnapshot, position: BlockPosition, state: BlockState) {
    let (page, index) = position.split();
    snapshot
        .sections
        .entry(page)
        .or_insert_with(|| vec![AIR; SECTION_BLOCKS])[index.offset()] = state;
}

#[derive(Default)]
struct Devices {
    furnaces: Vec<Value>,
    bins: Vec<Value>,
    hoppers: Vec<Value>,
    crops: Vec<Value>,
}

impl Devices {
    fn exhibit(
        &mut self,
        snapshot: &mut GameSnapshot,
        p: BlockPosition,
        state: BlockState,
        detail: Detail,
    ) {
        let [x, y, z] = p.0;
        let support = match state {
            CROP | YOUNG_CROP | RIPE_CROP => FARMLAND,
            FIRE => PLANKS,
            SEAGRASS | SEA_PICKLE => SAND,
            _ => SNOW_BLOCK,
        };
        put(snapshot, BlockPosition([x, y - 1, z]), support);
        put(snapshot, p, state);
        match state {
            RELAY => {
                snapshot.relays.insert(p, 0);
            }
            FURNACE | MODULE_SMELTER => {
                let heat = if matches!(detail, Detail::FurnaceLit) {
                    1500
                } else {
                    0
                };
                self.furnaces
                    .push(json!({"position":p, "input":0, "fuel":null, "output":0,
                    "heat_left":heat, "progress":0, "module_owned":state == MODULE_SMELTER}));
            }
            STONE_BOUND_CHEST => {
                let (facing, amount) = if let Detail::Lid(facing, amount) = detail {
                    (facing, amount)
                } else {
                    ("north", 0)
                };
                self.bins.push(
                    json!({"position":p, "ingots":0, "cooldown":0, "facing":facing,
                    "lid":{"since":0, "from":amount, "open":amount != 0}}),
                );
            }
            HOPPER => {
                let outlet = if matches!(detail, Detail::HopperEast) {
                    [1, 0, 0]
                } else {
                    [0, -1, 0]
                };
                self.hoppers.push(json!({"position":p, "outlet":outlet, "slots":[null,null,null,null,null], "cooldown":0}));
            }
            CROP | YOUNG_CROP | RIPE_CROP => {
                let age = if let Detail::CropStage(age) = detail {
                    age
                } else {
                    match state {
                        CROP => 0,
                        YOUNG_CROP => 240,
                        _ => 480,
                    }
                };
                self.crops.push(json!({"position": p, "age": age}));
            }
            _ => {}
        }
        match detail {
            Detail::LeafCluster => {
                put(snapshot, BlockPosition([x, y, z + 1]), LEAVES);
                put(snapshot, BlockPosition([x - 1, y, z]), LEAVES);
                put(snapshot, BlockPosition([x, y + 1, z]), LEAVES);
            }
            Detail::Panes => {
                put(snapshot, BlockPosition([x, y, z + 1]), GLASS_PANE);
                put(snapshot, BlockPosition([x - 1, y, z]), GLASS_PANE);
            }
            Detail::WaterSlope | Detail::LavaSlope => {
                let flow = if matches!(detail, Detail::WaterSlope) {
                    SHALLOW_FLOW_MIN
                } else {
                    LAVA_FLOW_MIN
                };
                for (dx, level) in [(-1, 2), (1, 1)] {
                    put(snapshot, BlockPosition([x + dx, y - 1, z]), SNOW_BLOCK);
                    put(snapshot, BlockPosition([x + dx, y, z]), flow + level);
                }
            }
            _ => {}
        }
    }
}

fn write_gallery(path: &PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let mut snapshot = Game::courtyard().snapshot();
    snapshot.sections.clear();
    snapshot.relays.clear();
    snapshot.relay_enabled = false;
    snapshot.player.feet = [10.0, 1.0, 1.5];
    snapshot.player.yaw = std::f32::consts::PI;
    snapshot.player.pitch = -0.12;
    let mut devices = Devices::default();
    let mut rows = Vec::new();
    let mut registry = BTreeSet::new();
    for (group, title, samples) in groups() {
        for (subrow, samples) in samples.chunks(PER_ROW).enumerate() {
            let z = 12 + rows.len() as i32 * ROW_SPACING;
            let cards = samples
                .iter()
                .enumerate()
                .map(|(col, &(state, label, detail))| {
                    if !matches!(group, "details" | "wheat") {
                        assert!(registry.insert(state), "Duplicate registered state {state}");
                    }
                    let p = BlockPosition([17 - col as i32 * 3, 2, z]);
                    devices.exhibit(&mut snapshot, p, state, detail);
                    Card {
                        code: if group == "wheat" {
                            format!("W{}", subrow * PER_ROW + col)
                        } else if group == "details" {
                            format!("V{:02}", subrow * PER_ROW + col + 1)
                        } else {
                            format!("{:02}", state)
                        },
                        state,
                        id: block_name(state).unwrap(),
                        label,
                        position: p,
                    }
                })
                .collect();
            rows.push(Row {
                group,
                title,
                feet: [10.0, 6.3, z as f32 - 10.5],
                pitch: -0.455,
                cards,
            });
        }
    }
    assert!(
        registry.into_iter().eq(0..=LAST_BLOCK),
        "Every registered state needs a card"
    );
    for z in -6..12 + rows.len() as i32 * ROW_SPACING {
        for x in -1..=20 {
            put(&mut snapshot, BlockPosition([x, 0, z]), STONE);
        }
    }
    let mut survival = serde_json::to_value(Survival::new(1122))?;
    survival["furnaces"] = json!(devices.furnaces);
    survival["bins"] = json!(devices.bins);
    survival["hoppers"] = json!(devices.hoppers);
    survival["crops"] = json!(devices.crops);
    snapshot.survival = Some(serde_json::from_value(survival)?);
    let game = Game::restore(snapshot)?;
    fs::File::create_new(path)?;
    let mut store = WorldStore::open(path)?;
    store.save(&game)?;
    let reloaded = store.load()?.ok_or("Missing gallery save")?;
    assert_eq!(game.snapshot(), reloaded.snapshot());
    for card in rows.iter().flat_map(|row| &row.cards) {
        assert_eq!(
            reloaded.world().block(card.position),
            Some(card.state),
            "{}",
            card.code
        );
    }
    println!("{}", serde_json::to_string_pretty(&rows)?);
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args_os()
        .nth(1)
        .ok_or("Expected a new gallery save path")?;
    write_gallery(&PathBuf::from(path))
}
