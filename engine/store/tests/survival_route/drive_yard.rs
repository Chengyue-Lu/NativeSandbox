//! Reproducible, fixed, lit survival yard. No writes to the shared playtest.
use super::*;
#[path = "water_lab.rs"]
mod water_lab;
use engine_core::{
    GameSnapshot,
    content::*,
    farmstead::{WATERWHEEL, transmission as drive},
};
use serde_json::json;

fn at(x: i32, y: i32, z: i32) -> BlockPosition {
    BlockPosition([x, y, z])
}
fn put(scene: &mut GameSnapshot, p: BlockPosition, state: engine_core::BlockState) {
    let (s, i) = p.split();
    scene
        .sections
        .entry(s)
        .or_insert_with(|| vec![AIR; SECTION_BLOCKS])[i.offset()] = state;
}
fn board(scene: &mut GameSnapshot, x: i32, z: i32, y: i32) {
    for h in 1..y {
        put(
            scene,
            at(x, h, z),
            if h + 1 == y { PLANKS } else { ROUGH_MASONRY },
        );
    }
}
fn wheel(scene: &mut GameSnapshot, p: BlockPosition, dir: i32) {
    for (d, s) in WATERWHEEL.blueprint().cells() {
        put(scene, p.checked_offset(d).unwrap(), s);
    }
    if dir == 0 {
        return;
    }
    let [x, y, z] = p.0;
    let water = FluidKind::Water;
    for i in -3..=3 {
        let pos = z + dir * i;
        for dx in [-1, 1] {
            board(scene, x + dx, pos, y)
        }
        board(scene, x, pos, y - 1);
        let state = match i {
            -3 | 3 => ROUGH_MASONRY,
            -2 => water.source(),
            _ => {
                let level = water.flow_state((6 - i) as u32);
                let f = engine_core::FluidState::split_block(level).1.unwrap();
                f.project(if i <= 1 { WATERWHEEL_PART } else { AIR })
            }
        };
        put(scene, at(x, y - 1, pos), state)
    }
}
// Crest and adjacent river have different bank tests. Leave both crest ends in air.
fn cross_section(
    s: &mut GameSnapshot,
    x: i32,
    y: i32,
    z: i32,
    depths: &[i32],
    built: bool,
) -> BlockPosition {
    let half = depths.len() as i32 / 2;
    let gate = at(x - 1, y, z);
    for u in x - half - 1..=x + half + 1 {
        let edge = (u - x).abs() > half;
        let d = if edge {
            0
        } else {
            depths[(u - x + half) as usize]
        };
        for v in z - 3..=z {
            for h in y - 5..=y {
                let state = if h == y {
                    if v != z || edge {
                        AIR
                    } else if u == x - 1 {
                        WOODEN_DAM_GATE
                    } else if u == x {
                        DAM_OUTLET + 2
                    } else {
                        ROUGH_MASONRY
                    }
                } else if edge || v == z - 3 || h < y - d {
                    if h == y - 1 { GRASS } else { STONE }
                } else if v == z && built {
                    ROUGH_MASONRY
                } else {
                    FluidKind::Water.source()
                };
                if h >= 0 || d >= y {
                    put(s, at(u, h, v), state);
                }
            }
        }
    }
    gate
}
fn yard() -> Game {
    let mut s = Game::stone_age_world(1122).snapshot();
    s.stream = None;
    s.sections.clear();
    for x in 0..48 {
        for z in 0..32 {
            put(&mut s, at(x, 0, z), STONE);
            let path =
                matches!(x, 1 | 14 | 20 | 29 | 42 | 46) || matches!(z, 1 | 12 | 14 | 16 | 28 | 30);
            let ground = if path && (x + z) % 5 == 0 {
                LAMP
            } else if path {
                ANDESITE
            } else if matches!(x, 0 | 47) || matches!(z, 0 | 31) {
                ROUGH_MASONRY
            } else if (3..=19).contains(&x) && (3..=11).contains(&z) {
                PLANKS
            } else {
                GRASS
            };
            put(&mut s, at(x, 1, z), ground);
        }
    }
    // The entrance overlooks both wheels. Players can walk down on either side.
    for x in 7_i32..=13 {
        for z in 15..=16 {
            board(&mut s, x, z, 5 - (x - 10).abs());
        }
    }
    // A. Opposite flows share a 20-piece line, including all five branches.
    wheel(&mut s, at(5, 2, 7), 1);
    wheel(&mut s, at(18, 2, 7), -1);
    for x in 6..18 {
        put(
            &mut s,
            at(x, 2, 7),
            if [8, 12, 16].contains(&x) {
                WOODEN_SPLITTER
            } else {
                SHORT_AXLE
            },
        );
    }
    for (x, d, load) in [
        (8, 1, WATER_MILL_Z),
        (8, -1, ADVANCED_WORKBENCH + 1),
        (12, 1, WATER_THRESHER_Z),
        (12, -1, WATER_MILL_Z),
        (16, 1, SEED_WINNOWER_Z),
    ] {
        put(&mut s, at(x, 2, 7 + d), WOODEN_CLUTCH + 2);
        put(
            &mut s,
            at(x, 2, 7 + 2 * d),
            if d > 0 { SHORT_AXLE_Z } else { load },
        );
        if d > 0 {
            put(&mut s, at(x, 2, 10), load);
        }
    }
    // Water entering the back of the Z mill comes from its west side.
    for (x, state) in [
        (9, WOODEN_WATER_TANK),
        (10, WOODEN_WATER_VALVE_OPEN),
        (11, WOODEN_WATER_PIPE),
    ] {
        put(&mut s, at(x, 2, 5), state);
    }
    // B. Raised mill and branch, driven through two right-angle fittings.
    wheel(&mut s, at(5, 2, 21), 1);
    let up = drive::placement(
        Item::WoodenElbow,
        SHORT_AXLE,
        [1, 0, 0],
        [0., 1., 0.],
        false,
    );
    let across = drive::placement(
        Item::WoodenElbow,
        SHORT_AXLE_Y,
        [0, 1, 0],
        [1., 0., 0.],
        false,
    );
    for x in 8..=13 {
        for z in 19..=25 {
            board(&mut s, x, z, 4);
        }
    }
    for x in 10..=12 {
        board(&mut s, x, 26, 3);
    }
    for (x, y, z, block) in [
        (6, 2, 21, up),
        (6, 3, 21, SHORT_AXLE_Y),
        (6, 4, 21, across),
        (7, 4, 21, SHORT_AXLE),
        (8, 4, 21, WOODEN_CLUTCH),
        (9, 4, 21, WOODEN_SPLITTER),
        (10, 4, 21, SHORT_AXLE),
        (11, 4, 21, WATER_MILL),
        (9, 4, 22, SHORT_AXLE_Z),
        (9, 4, 23, SEED_WINNOWER_Z),
    ] {
        put(&mut s, at(x, y, z), block);
    }
    // C. The outlet feeds the entire wheel row before the tail sprinkler.
    let dam = cross_section(&mut s, 24, 4, 4, &[1, 2, 2, 2, 2], true);
    wheel(&mut s, at(24, 5, 8), 0);
    for x in 24..=28 {
        board(&mut s, x, 8, 4);
    }
    for z in 6..=9 {
        board(&mut s, 26, z, 5);
    }
    for (x, y, z, b) in [
        (24, 4, 5, WIDE_WATER_PIPE_Z),
        (24, 4, 6, WOODEN_WATER_VALVE_OPEN_Z),
        (25, 5, 8, SHORT_AXLE),
        (26, 5, 8, WOODEN_CLUTCH),
        (27, 5, 8, WATER_MILL),
        (24, 4, 10, WOODEN_WATER_PIPE_Z),
        (24, 4, 11, WOODEN_SPRINKLER + 1),
    ] {
        put(&mut s, at(x, y, z), b);
    }
    for x in 27..=29 {
        board(&mut s, x, 8, 5 - (x - 27));
    }
    for x in 23..=25 {
        for z in 10..=12 {
            put(&mut s, at(x, 1, z), FARMLAND);
        }
    }
    // D. Dedicated bucket lift, flume, tank, valve and overhead sprinkler.
    let lift = at(24, 3, 20);
    wheel(&mut s, lift, 1);
    board(&mut s, 24, 23, 4);
    for (z, b) in [
        (22, WOODEN_FLUME + 1),
        (23, WOODEN_WATER_TANK),
        (24, WOODEN_WATER_VALVE_OPEN_Z),
        (25, WOODEN_WATER_PIPE_Z),
        (26, WOODEN_SPRINKLER + 1),
    ] {
        put(&mut s, at(24, 4, z), b);
    }
    for x in 23..=25 {
        for z in 25..=27 {
            put(&mut s, at(x, 1, z), FARMLAND);
        }
    }
    // E. Separate process water for a mixer. The front outlet feeds a vat.
    wheel(&mut s, at(33, 2, 20), 1);
    for (x, y, z, b) in [
        (34, 2, 20, WOODEN_CLUTCH),
        (35, 2, 20, WATER_MIXER + 2),
        (35, 2, 19, WOODEN_WATER_VALVE_OPEN_Z),
        (35, 2, 18, WOODEN_WATER_TANK),
        (35, 2, 21, WOODEN_WATER_PIPE_Z),
    ] {
        put(&mut s, at(x, y, z), b);
    }
    for n in 0..8 {
        put(
            &mut s,
            at(35 + (n & 1), 2 + (n >> 2), 22 + ((n >> 1) & 1)),
            FERTILIZER_VAT + n as u32,
        );
    }
    // F. One wheel, three stone mills. Two can run; the third waits.
    wheel(&mut s, at(33, 2, 7), 1);
    for (x, z, b) in [
        (34, 7, SHORT_AXLE),
        (35, 7, WOODEN_SPLITTER),
        (36, 7, WOODEN_CLUTCH),
        (37, 7, WATER_MILL),
        (35, 6, WOODEN_CLUTCH + 2),
        (35, 5, WATER_MILL_Z),
        (35, 8, WOODEN_CLUTCH + 2),
        (35, 9, WATER_MILL_Z),
    ] {
        put(&mut s, at(x, 2, z), b);
    }
    // G. A separate wheel powers the two-block timber machine.
    wheel(&mut s, at(40, 2, 20), 1);
    for (x, z, b) in [
        (41, 20, WOODEN_CLUTCH),
        (42, 20, SHORT_AXLE),
        (43, 20, WOOD_TIMBER_MACHINE),
        (43, 21, WOOD_TIMBER_MACHINE_PART),
    ] {
        put(&mut s, at(x, 2, z), b);
    }
    // H. Gravity-fed trough and down-facing tee under the tank for tree roots.
    use engine_core::HorizontalFacing as Face;
    for (x, y, z, b) in [
        (16, 2, 21, WOODEN_WATER_TANK),
        (15, 2, 21, WOODEN_FLUME),
        (14, 2, 21, FluidKind::Water.source()),
        (16, 1, 21, WOODEN_WATER_JUNCTION),
        (17, 1, 21, WOODEN_WATER_VALVE_OPEN),
        (18, 1, 21, ROOT_WATER_OUTLET),
        (16, 2, 22, WOODEN_WATER_PIPE_Z),
        (16, 2, 23, WATER_TROUGH),
        (18, 2, 22, OAK_SAPLING),
        (19, 2, 20, BIRCH_SAPLING),
        (18, 2, 19, SPRUCE_SAPLING),
    ] {
        put(&mut s, at(x, y, z), b);
    }
    for (x, z) in [(13, 21), (14, 20), (14, 22)] {
        put(&mut s, at(x, 2, z), ROUGH_MASONRY);
    }
    // I. A side-fed rice plot. Valve left visible at the service trench.
    for x in 39..=41 {
        for z in 25..=27 {
            put(&mut s, at(x, 1, z), FARMLAND);
        }
    }
    for x in 37..40 {
        board(&mut s, x, 29, 4);
    }
    for (x, z) in [(37, 29), (38, 28), (38, 30)] {
        board(&mut s, x, z, 5);
    }
    for (x, y, z, b) in [
        (38, 4, 29, FluidKind::Water.source()),
        (39, 4, 29, WOODEN_FLUME),
        (40, 4, 29, WOODEN_WATER_TANK),
        (40, 0, 29, WOODEN_WATER_JUNCTION + Face::East as u32),
        (40, 0, 24, WOODEN_WATER_JUNCTION),
        (40, 1, 24, IRRIGATION_BRICK + Face::South as u32),
    ] {
        put(&mut s, at(x, y, z), b);
    }
    for y in 1..4 {
        put(&mut s, at(40, y, 29), WOODEN_WATER_PIPE_Y);
    }
    for z in 25..29 {
        put(&mut s, at(40, 0, z), WOODEN_WATER_PIPE_Z);
    }
    put(&mut s, at(40, 1, 28), AIR);
    put(&mut s, at(40, 0, 28), WOODEN_WATER_VALVE_OPEN_Z);
    let mut m = serde_json::to_value(s.survival.take().unwrap()).unwrap();
    m["vitals"]["spawn"] = json!([10, 5, 16]);
    m["irrigation"] = json!({"tanks":[
        {"position":[9,2,5],"amount":360},
        {"position":[16,2,21],"amount":200},
        {"position":[24,4,23],"amount":0},
        {"position":[35,2,18],"amount":300},
        {"position":[40,4,29],"amount":220}
    ],"buckets":[lift],"dams":[dam]});
    m["mixing"] = json!({"composters":[],"mixers":[{"at":[35,2,20],"compost":0,"water":0,"mother":0,"active":false,"progress":0}],"vats":[{"at":[35,2,22],"mother":0}]});
    m["inventory"]["slots"][32] = json!(Stack::seeds(
        engine_core::SeedLine::standard(engine_core::CropKind::Rice),
        12
    ));
    s.survival = Some(serde_json::from_value(m).unwrap());
    s.player.feet = [10.5, 5., 16.5];
    s.player.yaw = 0.;
    s.player.pitch = -0.40;
    let mut g = Game::restore(s).expect("valid drive yard");
    for (item, count) in [
        (Item::Wheat, 14),
        (Item::ShortAxle, 12),
        (Item::WoodenElbow, 4),
        (Item::WoodenSplitter, 3),
        (Item::WoodenClutch, 5),
        (Item::Soybean, 3),
        (Item::Bowl, 4),
        (Item::RawCompost, 3),
        (Item::Log, 2),
        (Item::Lumber, 18),
        (Item::Stick, 4),
        (Item::WoodenWheelHub, 3),
        (Item::Leather, 1),
        (Item::GrassCord, 2),
        (Item::WaterMill, 1),
        (Item::WoodenWaterwheel, 1),
        (Item::WaterwheelBuckets, 1),
        (Item::WoodenWaterPipe, 6),
        (Item::WoodenWaterValve, 2),
        (Item::WheatSheaf, 6),
        (Item::ChaffedWheat, 4),
        (Item::StoneAxe, 1),
        (Item::StonePick, 1),
        (Item::AdvancedWorkbench, 1),
    ] {
        let report = g.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
        assert!(
            matches!(report.outcomes.as_slice(), [Outcome::Control(Ok(_))]),
            "{item:?}: {:?}",
            report.outcomes
        );
    }
    advance(&mut g, 480);
    for (x, z) in [(39, 25), (40, 25), (41, 25), (39, 26), (40, 26), (41, 26)] {
        let mut shot = g.snapshot();
        shot.player.feet = [x as f32 + 0.5, 2., z as f32 + 0.5];
        shot.player.pitch = -1.54;
        shot.player.vertical_speed = 0.;
        g = Game::restore(shot).unwrap();
        advance(&mut g, 20);
        assert_eq!(g.aim().unwrap().block, at(x, 1, z));
        action(&mut g, SurvivalAction::Sow(32), "Seeds planted");
    }
    let mut shot = g.snapshot();
    shot.player.feet = [10.5, 5., 16.5];
    shot.player.pitch = -0.40;
    shot.player.vertical_speed = 0.;
    g = Game::restore(shot).unwrap();
    advance(&mut g, 40);
    g
}

fn start(g: &mut Game, at: BlockPosition, out: Item) {
    let station = CraftingStation::WaterMill(at);
    order(g, station, out, None);
}
fn order(g: &mut Game, station: CraftingStation, out: Item, input: Option<Item>) {
    let at = station.bench_position().unwrap();
    let id = engine_core::guide::entries(true, None)
        .iter()
        .filter(|e| e.gets(out) && input.is_none_or(|i| e.uses(i)))
        .find_map(|e| e.transfer_for(station))
        .unwrap();
    for (a, msg) in [
        (SlotAction::FillRecipe(id), ""),
        (
            SlotAction::Quick(InventorySlot::Result),
            "Workbench order started",
        ),
    ] {
        aim_at(g, at.0);
        action(g, SurvivalAction::Inventory { station, action: a }, msg);
    }
}
fn toggle(g: &mut Game, at: BlockPosition, msg: &str) {
    aim_at(g, at.0);
    let i = g
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .rposition(Option::is_none)
        .unwrap();
    action(g, SurvivalAction::Load(i), msg);
}
fn powered(g: &Game, p: BlockPosition) -> bool {
    g.survival().unwrap().farm_powered(g.world(), p)
}
fn output(g: &Game, p: BlockPosition) -> Option<Item> {
    g.survival().unwrap().workbench(p)?.output.map(|it| it.item)
}
#[test]
fn hydraulic_yard() {
    let mut g = yard();
    let mode = g.survival().unwrap();
    let dam = at(23, 4, 4);
    let lift = at(24, 4, 23);
    let mixer = at(35, 2, 20);
    let vat = at(35, 2, 22);
    eprintln!(
        "intake {:?}; lift {:?}; mix {:?}",
        mode.dam_reading(dam),
        mode.irrigation_tank(lift),
        mode.mixer_status(mixer)
    );
    for p in [
        at(8, 2, 10),
        at(12, 2, 10),
        at(16, 2, 10),
        at(8, 2, 5),
        at(12, 2, 5),
        at(11, 4, 21),
        at(9, 4, 23),
        at(27, 5, 8),
        mixer,
        at(43, 2, 20),
    ] {
        assert!(powered(&g, p), "no power at {p:?}");
    }
    assert!(mode.irrigation_tank(lift).unwrap().0 > 0);
    for p in [
        at(24, 4, 7),
        at(24, 4, 8),
        at(24, 4, 9),
        at(24, 4, 11),
        at(24, 4, 26),
    ] {
        assert!(
            mode.pipe_flow(p).is_some_and(|r| r.received > 0),
            "no water at {p:?}"
        );
    }
    assert!(mode.trough_view(at(16, 2, 23)).unwrap().points() > 0);
    assert!(
        mode.pipe_flow(at(18, 1, 21))
            .is_some_and(|r| r.received > 0),
        "dry roots"
    );
    assert!(
        mode.pipe_flow(at(40, 1, 24))
            .is_some_and(|r| r.received > 0),
        "dry paddy"
    );
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&g).unwrap();
    g = store.load().unwrap().unwrap();
    advance(&mut g, 40);
    if let Some(path) = std::env::var_os("DRIVE_YARD") {
        WorldStore::open(&PathBuf::from(path))
            .unwrap()
            .save(&g)
            .unwrap();
    }
    // On the two-wheel line a dry machine can run while wet milling
    // waits separately for water and for its shaft clutch.
    let wet = at(12, 2, 5);
    let valve = at(10, 2, 5);
    let water_stock = |g: &Game| {
        g.survival()
            .unwrap()
            .irrigation_tank(at(9, 2, 5))
            .unwrap()
            .0
    };
    let progress = |g: &Game| g.survival().unwrap().workbench(wet).unwrap().elapsed;
    toggle(&mut g, valve, "水阀已关闭");
    start(&mut g, wet, Item::SoySlurry);
    start(&mut g, at(8, 2, 10), Item::CoarseFlour);
    order(
        &mut g,
        CraftingStation::WaterThresher(at(12, 2, 10)),
        Item::ChaffedWheat,
        Some(Item::WheatSheaf),
    );
    order(
        &mut g,
        CraftingStation::SeedWinnower(at(16, 2, 10)),
        Item::Wheat,
        Some(Item::ChaffedWheat),
    );
    order(
        &mut g,
        CraftingStation::AdvancedTable(at(8, 2, 5)),
        Item::ShortAxle,
        None,
    );
    advance(&mut g, 150);
    assert_eq!(progress(&g), 0);
    assert_eq!(water_stock(&g), 360);
    for (p, item) in [
        (at(8, 2, 10), Item::CoarseFlour),
        (at(12, 2, 10), Item::ChaffedWheat),
        (at(16, 2, 10), Item::Wheat),
        (at(8, 2, 5), Item::ShortAxle),
    ] {
        assert_eq!(output(&g, p), Some(item), "{p:?}");
    }
    toggle(&mut g, valve, "水阀已打开");
    advance(&mut g, 50);
    assert!(progress(&g) > 0 && water_stock(&g) < 360);
    toggle(&mut g, at(12, 2, 6), "离合器已断开");
    let before = progress(&g);
    advance(&mut g, 100);
    assert_eq!(progress(&g), before);
    toggle(&mut g, at(12, 2, 6), "离合器已接合");
    advance(&mut g, 180);
    assert_eq!(output(&g, wet), Some(Item::SoySlurry));
    assert_eq!(water_stock(&g), 344);
    order(
        &mut g,
        CraftingStation::TimberMachine(at(43, 2, 20)),
        Item::Lumber,
        Some(Item::Log),
    );
    advance(&mut g, 170);
    assert_eq!(output(&g, at(43, 2, 20)), Some(Item::Lumber));
    let mill = at(11, 4, 21);
    start(&mut g, mill, Item::CoarseFlour);
    advance(&mut g, 35);
    let clutch = at(8, 4, 21);
    toggle(&mut g, clutch, "离合器已断开");
    assert!(!powered(&g, mill));
    let work = |g: &Game, p| g.survival().unwrap().workbench(p).unwrap().elapsed;
    let stopped = work(&g, mill);
    assert!(stopped > 0);
    advance(&mut g, 50);
    assert_eq!(work(&g, mill), stopped);
    toggle(&mut g, clutch, "离合器已接合");
    advance(&mut g, 140);
    assert_eq!(output(&g, mill), Some(Item::CoarseFlour));
    toggle(&mut g, at(24, 4, 6), "水阀已关闭");
    advance(&mut g, 40);
    assert!(!powered(&g, at(27, 5, 8)));
    assert!(
        !g.survival()
            .unwrap()
            .pipe_flow(at(24, 4, 11))
            .is_some_and(|r| r.received > 0)
    );
    toggle(&mut g, at(24, 4, 6), "水阀已打开");
    advance(&mut g, 40);
    assert!(powered(&g, at(27, 5, 8)));
    aim_at(&mut g, mixer.0);
    let compost = slot(&g, Item::RawCompost);
    action(&mut g, SurvivalAction::Load(compost), "已向搅拌机投原肥");
    toggle(&mut g, mixer, "已启动肥液工单");
    advance(&mut g, 200);
    assert_eq!(g.survival().unwrap().fertilizer_amount(vat), Some(1000));
    let a = at(37, 2, 7);
    let b = at(35, 2, 9);
    let late = at(35, 2, 5);
    for p in [a, b, late] {
        start(&mut g, p, Item::CoarseFlour);
    }
    advance(&mut g, 20);
    assert!(work(&g, a) > 0 && work(&g, b) > 0);
    assert_eq!(work(&g, late), 0);
    store.save(&g).unwrap();
    g = store.load().unwrap().unwrap();
    advance(&mut g, 15);
    assert_eq!(work(&g, late), 0);
    advance(&mut g, 270);
    for p in [a, b, late] {
        assert_eq!(output(&g, p), Some(Item::CoarseFlour));
    }
}

#[test]
fn drive_workshop_and_length_guard() {
    let mut g = yard();
    let work = at(8, 2, 5);
    let station = CraftingStation::AdvancedTable(work);
    for item in [Item::WoodenElbow, Item::WoodenSplitter, Item::WoodenClutch] {
        let recipe = engine_core::guide::entries(true, None)
            .into_iter()
            .find(|e| e.gets(item) && e.transfer_for(station).is_some())
            .unwrap();
        assert!(recipe.transfer_for(CraftingStation::Table(work)).is_none());
        let previous = count(&g, item);
        order(&mut g, station, item, None);
        advance(&mut g, 200);
        assert_eq!(output(&g, work), Some(item));
        aim_at(&mut g, work.0);
        action(
            &mut g,
            SurvivalAction::Inventory {
                station,
                action: SlotAction::Quick(InventorySlot::Result),
            },
            "Workbench output taken",
        );
        assert_eq!(count(&g, item), previous + 1);
    }
    let mut view = g.snapshot();
    view.player.feet = [21.5, 2.0, 7.5];
    view.player.yaw = std::f32::consts::PI * 1.5;
    view.player.pitch = -0.36;
    view.player.vertical_speed = 0.;
    view.player.horizontal_motion = [0.; 2];
    g = Game::restore(view).unwrap();
    assert_eq!(g.aim().unwrap().block, at(18, 2, 7));
    let n = count(&g, Item::ShortAxle);
    let index = slot(&g, Item::ShortAxle);
    action(
        &mut g,
        SurvivalAction::Place(index),
        "木制传动网最多连接 20 件传动构件",
    );
    assert_eq!(count(&g, Item::ShortAxle), n);
    assert_eq!(g.world().block(at(19, 2, 7)), Some(AIR));
    assert!(powered(&g, work));
}
