//! A lit, playable kitchen review yard. Fixtures are installed through the same
//! placement and use actions as play, including containers, mounts and the drawer.
use super::*;
use Item::*;
use engine_core::{
    GameSnapshot, HorizontalFacing as Facing, content,
    kitchen::{Fixture as F, GrillMount},
    lighting,
};
use std::{
    f32::consts::{FRAC_PI_2, PI},
    path::PathBuf,
};

const HUB: BlockPosition = BlockPosition([32, 1, 10]);
const ROW: i32 = 22;

fn yard() -> Game {
    let mut snap = camp().snapshot();
    for x in 0..64_i32 {
        for z in 0..32_i32 {
            let (s, c) = BlockPosition([x, 0, z]).split();
            let cell = &mut snap
                .sections
                .entry(s)
                .or_insert_with(|| vec![AIR; SECTION_BLOCKS])[c.offset()];
            // Flush, fuel-free lights avoid posts, shadows across the counter,
            // and any furnace or environmental heat in the test.
            let light = ((10..=54).contains(&x) && x % 4 == 0 && matches!(z, 20 | 24))
                || ((26..=38).contains(&x) && x % 3 == 2 && matches!(z, 8 | 15))
                || (matches!(x, 25 | 29 | 35 | 39) && z == 12)
                || (x == 32 && z == 12);
            *cell = if light {
                content::LAMP
            } else if matches!(x, 0 | 63) || matches!(z, 0 | 31) {
                content::TUFF
            } else if (z == ROW && (9..=56).contains(&x))
                || (z == 10 && (27..=37).contains(&x))
                || (matches!(x, 27 | 37) && (11..=13).contains(&z))
            {
                content::PLANKS
            } else if (matches!(z, 8 | 15) && (25..=39).contains(&x))
                || (matches!(x, 25 | 39) && (8..=15).contains(&z))
                || (matches!(z, 20 | 24) && (8..=56).contains(&x))
            {
                content::ANDESITE
            } else {
                content::STONE
            };
        }
    }
    Game::restore(snap).unwrap()
}

fn pose(snap: &mut GameSnapshot, feet: [f32; 3], yaw: f32, pitch: f32) {
    snap.player.feet = feet;
    snap.player.yaw = yaw;
    snap.player.pitch = pitch;
    snap.player.vertical_speed = 0.;
    snap.player.horizontal_motion = [0.; 2];
}
fn look_down(g: &mut Game, at: BlockPosition, facing: Facing) {
    let [x, y, z] = at.0.map(|i| i as f32);
    let yaw = match facing {
        Facing::North => PI,
        Facing::South => 0.,
        Facing::East => -FRAC_PI_2,
        Facing::West => FRAC_PI_2,
    };
    let mut s = g.snapshot();
    pose(&mut s, [x + 0.5, y + 2.2, z + 0.5], yaw, -1.53);
    *g = Game::restore(s).unwrap();
    assert_eq!(g.aim().map(|a| a.block), Some(at));
}
fn install(g: &mut Game, at: BlockPosition, face: Facing, item: Item) {
    give(g, item, 1);
    look_down(g, at.checked_offset([0, -1, 0]).unwrap(), face);
    let hand = slot(g, item);
    action(g, SurvivalAction::Place(hand), "Block placed");
    if let Some((_, actual)) = g.world().block(at).and_then(F::decode) {
        assert_eq!(actual, face);
    }
}

#[derive(Clone, Copy)]
enum Unit {
    Base(Item),
    Top(Item, Item),
    Stove(Option<GrillMount>, bool),
}
use Unit::*;

fn build_unit(g: &mut Game, at: BlockPosition, facing: Facing, unit: Unit) {
    let above = at.checked_offset([0, 1, 0]).unwrap();
    match unit {
        Base(item) => install(g, at, facing, item),
        Top(base, tool) => {
            install(g, at, facing, base);
            install(g, above, facing, tool);
        }
        Stove(mount, steamer) => {
            install(g, at, facing, KitchenStove);
            if let Some(m) = mount {
                give(g, m.item(), 1);
                look_down(g, at, facing);
                let hand = slot(g, m.item());
                action(
                    g,
                    SurvivalAction::Load(hand),
                    if m == GrillMount::Pot {
                        "已装上厨房煮锅"
                    } else {
                        "已安装煎烤附件"
                    },
                );
            }
            if steamer {
                install(g, above, facing, KitchenSteamer);
            }
        }
    }
}

fn build_center(g: &mut Game) {
    use GrillMount::*;
    install(g, HUB, Facing::South, KitchenTable);
    for (x, unit) in [
        (27, Top(KitchenCounter, KitchenToolRack)),
        (28, Top(KitchenCounter, KitchenMixingBowl)),
        (29, Top(KitchenCounterDrawer, KitchenRollingBoard)),
        (30, Top(KitchenCounter, KitchenTofuPress)),
        (33, Top(KitchenCounter, KitchenPrepBoard)),
        (34, Top(KitchenCabinet, KitchenSpiceRack)),
        (35, Top(KitchenCounter, KitchenDishRack)),
        (36, Top(KitchenCounter, KitchenCombinedRack)),
        (37, Base(KitchenCounter)),
    ] {
        build_unit(g, BlockPosition([x, 1, 10]), Facing::South, unit);
    }
    for (i, (left, right)) in [
        (Stove(Some(Pot), false), Stove(Some(Pan), false)),
        (Stove(Some(Pot), true), Stove(Some(Skewers), false)),
        (Base(KitchenOven), Stove(None, false)),
    ]
    .into_iter()
    .enumerate()
    {
        let z = 11 + i as i32;
        build_unit(g, BlockPosition([27, 1, z]), Facing::East, left);
        build_unit(g, BlockPosition([37, 1, z]), Facing::West, right);
    }
}

const INDEPENDENT: &[Unit] = &[
    Base(KitchenTable),
    Base(KitchenCounter),
    Base(KitchenCounterDrawer),
    Base(KitchenCabinet),
    Top(KitchenCounter, KitchenPrepBoard),
    Top(KitchenCounter, KitchenMixingBowl),
    Top(KitchenCounter, KitchenRollingBoard),
    Base(KitchenTofuPress),
    Base(KitchenSpiceRack),
    Base(KitchenDishRack),
    Base(KitchenToolRack),
    Base(KitchenCombinedRack),
    Base(KitchenFermenter),
    Base(KitchenBrewery),
    Base(KitchenAgingRack),
    Base(KitchenDiningTable),
    Base(KitchenBoilingPot),
    Stove(None, false),
    Stove(Some(GrillMount::Pan), false),
    Stove(Some(GrillMount::Skewers), false),
    Stove(Some(GrillMount::Pot), false),
    Stove(Some(GrillMount::Pot), true),
    Base(KitchenOven),
];
fn station(i: usize) -> BlockPosition {
    BlockPosition([54 - i as i32 * 2, 1, ROW])
}

fn validate(g: &Game) {
    let player = g.survival().unwrap();
    let c = player.chef_connection(g.world(), HUB);
    assert_eq!(c.owner(), Some(HUB));
    assert_eq!(c.devices.len(), 10);
    assert_eq!(c.racks.len(), 4);
    assert_eq!(
        player
            .chef_spice_rack(g.world(), HUB)
            .unwrap()
            .slots()
            .iter()
            .flatten()
            .count(),
        10
    );
    assert_eq!(player.chef_staging_slots(g.world(), HUB).len(), 15);
    assert_eq!(
        c.spice_position(g.world()),
        Some(BlockPosition([34, 2, 10]))
    );
    for tool in [F::Board, F::Bowl, F::Rolling, F::TofuPress, F::Oven] {
        assert!(c.devices.iter().any(|d| d.fixture == tool), "{tool:?}");
    }
    for steam in [true, false] {
        assert!(
            c.devices
                .iter()
                .any(|d| d.fixture == F::Stew && d.steamer == steam)
        );
    }
    for mount in [None, Some(GrillMount::Pan), Some(GrillMount::Skewers)] {
        assert!(
            c.devices
                .iter()
                .any(|d| d.fixture == F::Grill && d.grill == mount)
        );
    }
    let mut found = vec![];
    for (i, unit) in INDEPENDENT.iter().enumerate() {
        let at = station(i);
        let above = at.checked_offset([0, 1, 0]).unwrap();
        if i == 0 {
            let hub = kitchen::Kitchen::from_part(at, g.world().block(at).unwrap()).unwrap();
            assert!(hub.intact(g.world()));
            assert!(player.chef_connection(g.world(), at).devices.is_empty());
        } else {
            assert_ne!(g.world().block(at), Some(AIR));
            for p in [at, above] {
                if let Some(f) = F::at(g.world(), p) {
                    found.push(f);
                    assert!(
                        kitchen::Connection::from_fixture(g.world(), p)
                            .owner()
                            .is_none(),
                        "{i} {p:?}"
                    );
                    if f.cooks() {
                        assert_eq!(player.kitchen_owner(g.world(), p), Some(p));
                    }
                }
            }
        }
        if let Stove(m, steam) = unit {
            assert_eq!(F::at(g.world(), above) == Some(F::Steamer), *steam);
            let local = player.chef_connection(g.world(), at);
            assert_eq!(local.devices[0].grill, m.filter(|m| *m != GrillMount::Pot));
        }
    }
    for f in F::ALL {
        assert!(found.contains(f), "missing independent fixture {f:?}");
    }
    // Every column must have a clear path to the sky above the tallest tool.
    // A missing page is unknown, even if the background sky looks sunny.
    for sx in 0..4 {
        for sz in 0..2 {
            let sky = lighting::sky_columns(g.world(), None, [sx, sz]);
            assert!(
                sky.iter().all(|column| column.exposed(3) == Some(true)),
                "missing daylight in {sx},{sz}"
            );
        }
    }
    let sun = g
        .solar_irradiance(BlockPosition([32, 3, 10]), [0., 1., 0.])
        .expect("open sky");
    assert!(sun.direct > 0.);
    println!("Sky: 2048/2048 clear columns above the fixtures, overhead irradiance {sun:?}");
    // Exclude sky light. At the two counter corners a neighboring stove covers
    // the front of the support. Measure the exposed outside end there instead.
    let idx = |x: i32, y: i32, z: i32| (x + 64 * y + 64 * 64 * z) as usize;
    let light = lighting::propagate(64, |i| {
        let p = BlockPosition([(i % 64) as i32, ((i / 64) % 64) as i32, (i / 4096) as i32]);
        let block = g.world().block(p);
        lighting::LightCell {
            block,
            direct_sky: false,
            emission: block.map_or(0, |v| lighting::emission(v, false)),
        }
    });
    let mut minimum = 15;
    for x in 0..64 {
        for z in 0..32 {
            for y in 1..=2 {
                let p = BlockPosition([x, y, z]);
                let b = g.world().block(p).unwrap();
                let face = if let Some((_, f)) = F::decode(b) {
                    f
                } else if let Some(k) = kitchen::Kitchen::from_part(p, b) {
                    k.facing
                } else {
                    continue;
                };
                let front = p.checked_offset(face.front()).unwrap();
                let [a, h, c] = if g.world().block(front).is_some_and(lighting::blocks_light) {
                    assert!(
                        matches!(p.0, [27 | 37, 1, 10]),
                        "workstation faces an obstruction at {p:?}"
                    );
                    [if x == 27 { 26 } else { 38 }, y, z]
                } else {
                    front.0
                };
                let level = light[idx(a, h, c)].block();
                assert!(level >= 9, "dim front at {p:?}: {level}");
                minimum = minimum.min(level);
            }
        }
    }
    println!(
        "Kitchen lab: {} fixture kinds, {} detached stations, {} devices, {} racks, exposed block light >= {minimum}/15 without sky",
        F::ALL.len(),
        INDEPENDENT.len(),
        c.devices.len(),
        c.racks.len()
    );
}

#[test]
fn complete_kitchen_and_lit_individual_stations_round_trip() {
    let mut g = yard();
    build_center(&mut g);
    for (i, &unit) in INDEPENDENT.iter().enumerate() {
        build_unit(&mut g, station(i), Facing::North, unit);
    }
    aim_down(&mut g, HUB);
    for t in kitchen::Technique::ALL {
        train(&mut g, HUB, t);
    }
    for item in [
        Flatbread,
        RoastedMeat,
        Cabbage,
        Cucumber,
        Egg,
        BoiledWaterCup,
        Charcoal,
        WheatDough,
        BeefPatty,
    ] {
        put_pantry(&mut g, HUB, item);
    }
    for spice in [
        FineSalt,
        SpringOnion,
        Ginger,
        Garlic,
        Chili,
        RawSugar,
        PeanutOil,
        LightRiceVinegar,
        SoySauce,
        SichuanPepper,
    ] {
        give(&mut g, spice, 1);
        fill_spice_rack(&mut g, HUB, spice);
    }
    for (item, count) in [
        (KitchenCookbook, 1),
        (Bowl, 4),
        (Charcoal, 8),
        (BoiledWaterCup, 4),
        (FineFlour, 6),
        (DirectDough, 3),
        (Pork, 3),
        (Egg, 3),
        (ChickenLeg, 3),
        (Rice, 3),
        (FilterCloth, 1),
        (FreshCheese, 3),
        (MeatSoup, 2),
        (ChickenStock, 3),
        (KitchenCounterDrawer, 4),
        (KitchenCabinet, 1),
        (BeefPatty, 3),
        (PeanutOil, 1),
        (SpringOnion, 2),
        (DriedChili, 1),
    ] {
        give(&mut g, item, count);
    }
    // A visible serving rack, plus a real sheet in the rolling board's
    // drawer. The extended-page capture is a separate copy of this yard.
    aim_down(&mut g, HUB);
    for item in [Bowl, DinnerPlate] {
        give(&mut g, item, 1);
        let bag_slot = slot(&g, item);
        operation(
            &mut g,
            HUB,
            Cook::Put {
                bag_slot,
                area: Area::Vessels,
            },
            "",
        );
    }
    let rolling = BlockPosition([29, 2, 10]);
    let prep = |action| SurvivalAction::ChefPrep {
        at: rolling,
        action,
    };
    set_dough(&mut g, rolling, false);
    action(
        &mut g,
        prep(kitchen::PrepAction::Roll { all: false }),
        "开始擀皮",
    );
    advance(&mut g, 26);
    action(&mut g, prep(kitchen::PrepAction::TakeSheet), "");
    operation(
        &mut g,
        HUB,
        Cook::Touch {
            slot: kitchen::HandSlot::Drawer(12),
            right: false,
        },
        "",
    );
    let mut snapshot = g.snapshot();
    pose(&mut snapshot, [32.5, 1., 19.7], 0., -0.14);
    let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    mode["vitals"]["spawn"] = serde_json::json!([32, 1, 19]);
    snapshot.survival = Some(serde_json::from_value(mode).unwrap());
    let g = Game::restore(snapshot).unwrap();
    validate(&g);
    let tmp = Scratch::new();
    let out = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR").map_or_else(
        || tmp.0.clone(),
        |dir| {
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            dir.join("kitchen-lab.sqlite3")
        },
    );
    let mut store = WorldStore::open(&out).unwrap();
    store.save(&g).unwrap();
    let mut loaded = store.load().unwrap().unwrap();
    validate(&loaded);
    let p = loaded.survival().unwrap();
    assert_eq!(p.chef_preparations(loaded.world(), HUB)[0].slot, 12);
    assert_eq!(
        p.chef_vessel_rack(loaded.world(), HUB).unwrap().slots()[0]
            .unwrap()
            .item,
        Bowl
    );
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let mut practice = Game::restore(loaded.snapshot()).unwrap();
        let pan = station(18);
        aim_down(&mut practice, pan);
        for _ in 0..2 {
            train(&mut practice, pan, kitchen::Technique::Turning);
        }
        assert!(
            practice
                .survival()
                .unwrap()
                .chef_progress()
                .fluent(kitchen::Technique::Turning)
        );
        WorldStore::open(&PathBuf::from(&dir).join("turning.sqlite3"))
            .unwrap()
            .save(&practice)
            .unwrap();
        for x in 29..33 {
            install(
                &mut loaded,
                BlockPosition([x, 1, 9]),
                Facing::North,
                KitchenCounterDrawer,
            );
        }
        aim_down(&mut loaded, HUB);
        for i in [12, 32] {
            operation(
                &mut loaded,
                HUB,
                Cook::Touch {
                    slot: kitchen::HandSlot::Drawer(i),
                    right: false,
                },
                "",
            );
        }
        assert_eq!(
            loaded
                .survival()
                .unwrap()
                .chef_preparations(loaded.world(), HUB)[0]
                .slot,
            32
        );
        WorldStore::open(&PathBuf::from(dir).join("extension-page.sqlite3"))
            .unwrap()
            .save(&loaded)
            .unwrap();
    }
}
