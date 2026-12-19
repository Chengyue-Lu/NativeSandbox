//! Side-by-side water intakes. Extend the drive fixture without changing
//! the player's test yard or the production rules.
use super::*;
use engine_core::{CropKind, HorizontalFacing as Face, SeedLine};
use serde_json::Value;

const LINES: [i32; 3] = [5, 16, 27];
const MIX: BlockPosition = BlockPosition([40, 4, -10]);
const VAT: BlockPosition = BlockPosition([40, 4, -8]);

fn head_pool(s: &mut GameSnapshot, x: i32, y: i32, z: i32, exit: [i32; 2]) {
    board(s, x, z, y);
    put(s, at(x, y, z), FluidKind::Water.source());
    for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
        if [dx, dz] != exit {
            board(s, x + dx, z + dz, y);
            put(s, at(x + dx, y, z + dz), ROUGH_MASONRY);
        }
    }
}

// Northern works: live construction, pressure ladder, directed merge, distance gauges.
fn annex(s: &mut GameSnapshot, mode: &mut Value) {
    for x in 0..48 {
        for z in -48..-16 {
            put(s, at(x, 0, z), STONE);
            let path =
                matches!(x, 0 | 12 | 24 | 26 | 46 | 47) || matches!(z, -47 | -28 | -24 | -16);
            put(
                s,
                at(x, 1, z),
                if path && (x + z) % 5 == 0 {
                    LAMP
                } else if path {
                    ANDESITE
                } else {
                    GRASS
                },
            );
        }
    }
    let mut dams = Vec::new();
    for (x, built) in [(6, false), (19, true), (32, true)] {
        dams.push(cross_section(
            s,
            x,
            5,
            -41,
            &[1, 2, 3, 3, 4, 3, 3, 2, 1],
            built,
        ));
        for i in 1..=3 {
            board(s, x - 5, -41 + i, 5 - i);
        }
        for dx in [-5, 5] {
            for z in -44..=-41 {
                put(s, at(x + dx, 4, z), ANDESITE);
            }
        }
    }
    // Easy path onto the incomplete crest. Open water under it is filled by the player.
    for i in 1..=3 {
        board(s, 1, -41 + i, 5 - i);
    }
    let plot = |s: &mut GameSnapshot, x, y, z, dir| {
        put(s, at(x, y, z), WOODEN_SPRINKLER + dir);
        for u in x - 1..=x + 1 {
            for v in z - 1..=z + 1 {
                board(s, u, v, y - 3);
                put(s, at(u, y - 3, v), FARMLAND);
            }
        }
    };
    for z in -40..=-28 {
        put(s, at(19, 5, z), WOODEN_WATER_PIPE_Z);
    }
    put(s, at(19, 5, -40), WOODEN_WATER_VALVE_OPEN_Z);
    for z in [-38, -34, -30] {
        wheel(s, at(19, 6, z), 0);
        for x in 19..=22 {
            board(s, x, z, 5);
        }
        put(s, at(20, 6, z), SHORT_AXLE);
        put(s, at(21, 6, z), WOODEN_CLUTCH);
        put(s, at(22, 6, z), WATER_MILL);
        for i in 1..=3 {
            board(s, 22 + i, z, 6 - i);
        }
    }
    plot(s, 19, 5, -27, 1);
    for z in -40..=-37 {
        put(s, at(32, 5, z), WOODEN_WATER_PIPE_Z);
    }
    put(s, at(32, 5, -36), WOODEN_WATER_JUNCTION + 3);
    for x in 33..40 {
        put(s, at(x, 5, -36), WOODEN_WATER_PIPE);
    }
    for x in [33, 39] {
        put(s, at(x, 5, -36), WOODEN_WATER_VALVE_OPEN);
        board(s, x, -36, 5);
        for n in 1..=3 {
            board(s, x, -36 + n, 5 - n);
        }
    }
    put(s, at(36, 5, -36), WOODEN_WATER_MERGER + 2);
    for z in -35..=-33 {
        put(s, at(36, 5, z), WIDE_WATER_PIPE_Z);
    }
    put(s, at(36, 5, -32), WOODEN_WATER_JUNCTION + 2);
    for dx in [-1, 1] {
        put(s, at(36 + dx, 5, -32), WOODEN_WATER_VALVE_OPEN);
        put(s, at(36 + 2 * dx, 5, -32), WOODEN_WATER_PIPE);
        plot(s, 36 + 3 * dx, 5, -32, if dx < 0 { 2 } else { 0 });
    }
    for (x, y, z) in [(40, 5, -36), (3, 4, -22), (3, 4, -18)] {
        let along_x = x == 3;
        let (dx, dz) = if along_x { (1, 0) } else { (0, 1) };
        head_pool(s, x - 2 * dx, y, z - 2 * dz, [dx, dz]);
        board(s, x - dx, z - dz, y);
        put(s, at(x - dx, y, z - dz), WOODEN_FLUME + u32::from(!along_x));
        board(s, x, z, y);
        put(s, at(x, y, z), WOODEN_WATER_TANK);
        mode["irrigation"]["tanks"]
            .as_array_mut()
            .unwrap()
            .push(json!({"position":at(x,y,z),"amount":200}));
        if along_x {
            let len = if z == -22 { 16 } else { 17 };
            for u in 1..=len {
                put(
                    s,
                    at(x + u, y, z),
                    if u == 1 {
                        WOODEN_WATER_VALVE_OPEN
                    } else {
                        WOODEN_WATER_PIPE
                    },
                );
                if u % 6 == 1 {
                    board(s, x + u, z, y);
                }
            }
            plot(s, x + len + 1, y, z, 0);
        }
    }
    // Unserved dry plot below the unfilled dam.
    put(s, at(6, 5, -40), WOODEN_WATER_VALVE_OPEN_Z);
    for z in -39..=-36 {
        put(s, at(6, 5, z), WOODEN_WATER_PIPE_Z);
    }
    plot(s, 6, 5, -35, 1);
    for gate in dams {
        mode["irrigation"]["dams"]
            .as_array_mut()
            .unwrap()
            .push(json!(gate));
    }
    mode["inventory"]["slots"][27] = json!(Stack::new(Item::MasonryBundle, 32));
    mode["inventory"]["slots"][28] = json!(Stack::new(Item::DamOutlet, 2));
    mode["inventory"]["slots"][29] = json!(Stack::new(Item::WoodenWaterMerger, 2));
    mode["inventory"]["slots"][30] = json!(Stack::new(Item::WoodenWaterJunction, 4));
    mode["inventory"]["slots"][31] = json!(Stack::new(Item::WoodenSprinkler, 2));
}
fn check_annex(g: &Game) -> Value {
    let m = g.survival().unwrap();
    let f = |x, y, z| {
        let r = m
            .pipe_flow(at(x, y, z))
            .unwrap_or_else(|| panic!("no reading at {x},{y},{z}"));
        [r.received, r.pressure, r.length, r.shortage]
    };
    let mut rows = Vec::new();
    for (z, p) in [(-38, 8), (-34, 6), (-30, 4)] {
        let q = f(19, 5, z);
        assert_eq!([q[0], q[1]], [9, p]);
        rows.push(q);
    }
    let tail = f(19, 5, -27);
    assert_eq!([tail[0], tail[1]], [9, 2]);
    let near = f(20, 4, -22);
    let far = f(21, 4, -18);
    assert_eq!(near, [9, 2, 16, 0]);
    assert_eq!(far, [0, 1, 17, 1]);
    let merged = f(36, 5, -36);
    assert_eq!([merged[0], merged[1]], [18, 2]);
    assert_eq!(f(33, 5, -36)[0], 9);
    assert_eq!(f(39, 5, -36)[0], 9);
    assert_eq!(m.dam_reading(at(5, 5, -41)).unwrap().supply, 0);
    let mut flows = Vec::new();
    for (a, b, rate, p) in [
        (true, true, 18, 2),
        (true, false, 12, 8),
        (false, true, 12, 2),
        (false, false, 0, 0),
    ] {
        let mut snap = g.snapshot();
        for (x, on) in [(33, a), (39, b)] {
            if !on {
                put(&mut snap, at(x, 5, -36), WOODEN_WATER_VALVE);
            }
        }
        let mut variant = Game::restore(snap).unwrap();
        pulse(&mut variant);
        let v = variant
            .survival()
            .unwrap()
            .pipe_flow(at(36, 5, -36))
            .map_or([0, 0], |r| [r.received, r.pressure]);
        assert_eq!(v, [rate, p]);
        flows.push(v);
    }
    let mut copy = Game::restore(g.snapshot()).unwrap();
    aim_at(&mut copy, [5, 5, -41]);
    let bag = slot(&copy, Item::MasonryBundle);
    action(&mut copy, SurvivalAction::Place(bag), "Block placed");
    assert_eq!(count(&copy, Item::MasonryBundle), 10);
    advance(&mut copy, 42);
    let core = copy.survival().unwrap().dam_reading(at(5, 5, -41)).unwrap();
    assert_eq!(
        (core.supply, core.pressure, core.delivered),
        (44, 8, 9),
        "{core:?}"
    );
    json!({"wheels":rows,"after_wheels":tail,"length16":near,"length17":far,"merge":flows,"packed_remaining":10})
}

fn make_lab() -> Game {
    let mut s = yard().snapshot();
    for x in 0..48 {
        for z in -16..0 {
            put(&mut s, at(x, 0, z), STONE);
            let walkway = matches!(x, 0 | 10 | 11 | 21 | 22 | 32 | 33 | 46 | 47)
                || matches!(z, -16 | -2 | -1);
            put(
                &mut s,
                at(x, 1, z),
                if walkway {
                    if (x + z) % 5 == 0 { LAMP } else { ANDESITE }
                } else if z <= -8 {
                    PLANKS
                } else {
                    GRASS
                },
            );
        }
    }
    // Three identical pairs of 3x3 plots, outlets at Y4. Face south from the inlets.
    for x in LINES {
        for z in -8..=-6 {
            put(
                &mut s,
                at(x, 4, z),
                if x == 5 {
                    WOODEN_WATER_PIPE_Z
                } else {
                    WIDE_WATER_PIPE_Z
                },
            );
        }
        put(
            &mut s,
            at(x, 4, -5),
            WOODEN_WATER_JUNCTION + Face::South as u32,
        );
        for dx in [-1, 1] {
            put(&mut s, at(x + dx, 4, -5), WOODEN_WATER_VALVE_OPEN);
            put(&mut s, at(x + 2 * dx, 4, -5), WOODEN_WATER_PIPE);
            put(
                &mut s,
                at(x + 3 * dx, 4, -5),
                WOODEN_SPRINKLER + if dx < 0 { 2 } else { 0 },
            );
            for xx in -1..=1 {
                for zz in -1..=1 {
                    put(&mut s, at(x + dx * 3 + xx, 1, -5 + zz), FARMLAND);
                }
            }
        }
        for dx in [-2, 2] {
            board(&mut s, x + dx, -9, 3);
        }
        board(&mut s, x, -9, 4);
    }
    head_pool(&mut s, 5, 5, -13, [0, 1]);
    for z in -12..=-10 {
        board(&mut s, 5, z, 4);
        put(&mut s, at(5, 4, z), WOODEN_FLUME + 1);
    }
    let lift = at(16, 3, -12);
    wheel(&mut s, lift, 1);
    put(&mut s, at(16, 4, -10), WOODEN_FLUME + 1);
    for x in [5, 16] {
        put(&mut s, at(x, 4, -9), WOODEN_WATER_TANK);
    }
    let dam = cross_section(&mut s, 27, 4, -9, &[1, 2, 3, 3, 4, 3, 3, 2, 1], true);
    // Raised mixer. Its mother liquor outlet joins the irrigation branch;
    // the upper tank supplies clean water to both plots.
    wheel(&mut s, at(38, 4, -10), 1);
    for x in 40..=42 {
        for z in -11..=-7 {
            if x < 41 || z == -9 {
                board(&mut s, x, z, 4);
            }
        }
    }
    head_pool(&mut s, 40, 4, -14, [0, 1]);
    for z in [-13, -12] {
        board(&mut s, 40, z, 4);
    }
    for (x, y, z, b) in [
        (40, 4, -13, WOODEN_FLUME + 1),
        (40, 4, -12, WOODEN_WATER_TANK),
        (40, 4, -11, WOODEN_WATER_VALVE_OPEN_Z),
        (39, 4, -10, WOODEN_CLUTCH),
        (40, 4, -10, WATER_MIXER + 2),
        (40, 4, -9, WOODEN_WATER_JUNCTION + 3),
        (41, 4, -9, WIDE_WATER_PIPE),
        (42, 4, -9, WOODEN_WATER_JUNCTION + 1),
        (42, 5, -9, FluidKind::Water.source()),
        (41, 5, -9, WOODEN_FLUME + 2),
        (40, 5, -9, WOODEN_WATER_TANK),
        (42, 4, -10, WOODEN_WATER_VALVE_OPEN_Z),
        (42, 4, -11, WOODEN_SPRINKLER + 3),
        (42, 4, -8, WOODEN_WATER_VALVE_OPEN_Z),
        (42, 4, -7, WOODEN_SPRINKLER + 1),
        (42, 5, -10, ROUGH_MASONRY),
        (42, 5, -8, ROUGH_MASONRY),
        (43, 5, -9, ROUGH_MASONRY),
    ] {
        put(&mut s, at(x, y, z), b);
    }
    for n in 0..8 {
        put(
            &mut s,
            at(40 + (n & 1), 4 + (n >> 2), -8 + ((n >> 1) & 1)),
            FERTILIZER_VAT + n as u32,
        );
    }
    for x in 41..=43 {
        for z in [-12, -11, -10, -8, -7, -6] {
            put(&mut s, at(x, 1, z), FARMLAND);
        }
    }
    for x in 35..=37 {
        board(&mut s, x, -7, x - 33);
    }
    // Access steps and an observation deck looking north along the three branches.
    for x in 0_i32..=32 {
        let floor = (7 - (x - 16).abs().saturating_sub(11).max(0)).max(2);
        for z in -1..=0 {
            if floor <= 2 {
                continue;
            }
            for y in 2..floor - 1 {
                if x % 4 == 0 || floor < 7 {
                    put(&mut s, at(x, y, z), ROUGH_MASONRY);
                }
            }
            put(
                &mut s,
                at(x, floor - 1, z),
                if z == 0 && x % 4 == 0 { LAMP } else { PLANKS },
            );
        }
    }
    for x in [5, 16] {
        for (n, y) in [(3, 3), (2, 4)] {
            board(&mut s, x + n, -9, y);
        }
    }
    // Top up the southern wet mill and mixer from real channels, rather than
    // leaving them with only the test stock.
    for (x, z) in [(9, 3), (35, 16)] {
        head_pool(&mut s, x, 2, z, [0, 1]);
        put(&mut s, at(x, 2, z + 1), WOODEN_FLUME + 1);
    }
    let mut m = serde_json::to_value(s.survival.take().unwrap()).unwrap();
    annex(&mut s, &mut m);
    m["vitals"]["spawn"] = json!([16, 7, -1]);
    let tanks = m["irrigation"]["tanks"].as_array_mut().unwrap();
    for p in [at(5, 4, -9), at(16, 4, -9), at(40, 4, -12), at(40, 5, -9)] {
        tanks.push(json!({"position":p,"amount":0}));
    }
    tanks.sort_by_key(|t| serde_json::from_value::<BlockPosition>(t["position"].clone()).unwrap());
    m["irrigation"]["buckets"]
        .as_array_mut()
        .unwrap()
        .push(json!(lift));
    m["irrigation"]["dams"]
        .as_array_mut()
        .unwrap()
        .push(json!(dam));
    m["mixing"]["mixers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"at":MIX,"water":0,"mother":0,"compost":0,"progress":0,"active":false}));
    m["mixing"]["vats"]
        .as_array_mut()
        .unwrap()
        .push(json!({"at":VAT,"mother":0}));
    m["inventory"]["slots"][33] = json!(Stack::seeds(SeedLine::standard(CropKind::Wheat), 30));
    m["inventory"]["slots"][34] = json!(Stack::new(Item::WideWoodenWaterPipe, 10));
    s.survival = Some(serde_json::from_value(m).unwrap());
    s.player.feet = [16.5, 7., -0.5];
    s.player.pitch = -0.55;
    Game::restore(s).unwrap()
}

fn pulse(g: &mut Game) {
    let n = 20 - (g.tick() % 20);
    advance(g, n as _);
}

fn read(g: &Game, x: i32, y: i32, z: i32) -> [u32; 3] {
    let r = g
        .survival()
        .unwrap()
        .pipe_flow(at(x, y, z))
        .unwrap_or_else(|| panic!("missing port {x} {y} {z}"));
    [r.received, r.requested, r.reachable as u32]
}

fn dist(g: &Game, x: i32) -> [u32; 3] {
    [
        read(g, x, 4, -7)[0],
        read(g, x - 3, 4, -5)[0],
        read(g, x + 3, 4, -5)[0],
    ]
}

fn stock(g: &Game, x: i32, y: i32, z: i32) -> u16 {
    g.survival()
        .unwrap()
        .irrigation_tank(at(x, y, z))
        .unwrap()
        .0
}

fn planted(g: &mut Game, x: i32, z: i32) {
    let mut s = g.snapshot();
    s.player.feet = [x as f32 + 0.5, 2., z as f32 + 0.5];
    s.player.pitch = -1.54;
    s.player.vertical_speed = 0.;
    *g = Game::restore(s).unwrap();
    assert_eq!(g.aim().unwrap().block, at(x, 1, z));
    action(g, SurvivalAction::Sow(33), "Seeds planted");
}

#[test]
fn compare_water_routes() {
    let mut g = make_lab();
    let mut trace = Vec::<Value>::new();
    for second in 1..=28 {
        pulse(&mut g);
        trace.push(json!({
            "s": second,
            "a": stock(&g, 5, 4, -9),
            "b": stock(&g, 16, 4, -9),
            "flows": LINES.map(|x| dist(&g, x)),
            "mix": g.survival().unwrap().mixer_status(MIX),
        }));
    }
    for (step, flow) in [(1, 18), (15, 18)] {
        assert_eq!(trace[step - 1]["flows"][1][0], flow);
    }
    assert_eq!(dist(&g, 5), [12, 6, 6]);
    assert_eq!(dist(&g, 16), [18, 9, 9]);
    assert_eq!(dist(&g, 27), [18, 9, 9]);

    let mut scenarios = Vec::new();
    for x in LINES {
        for wide in [false, true] {
            for open in 0..4 {
                let mut snapshot = g.snapshot();
                for z in -8..=-6 {
                    put(
                        &mut snapshot,
                        at(x, 4, z),
                        if wide {
                            WIDE_WATER_PIPE_Z
                        } else {
                            WOODEN_WATER_PIPE_Z
                        },
                    );
                }
                for (dx, mask) in [(-1, 1), (1, 2)] {
                    if open & mask == 0 {
                        put(&mut snapshot, at(x + dx, 4, -5), WOODEN_WATER_VALVE);
                    }
                }
                let mut variant = Game::restore(snapshot).unwrap();
                pulse(&mut variant);
                let get = |dx| {
                    variant
                        .survival()
                        .unwrap()
                        .pipe_flow(at(x + dx, 4, -5))
                        .map_or(0, |r| r.received)
                };
                let amounts = [get(-3), get(3)];
                let limit = if !wide { 12 } else { 24 };
                assert_eq!(
                    amounts.iter().sum::<u32>(),
                    limit.min(9 * (open as u32).count_ones())
                );
                assert_eq!(get(0), amounts.iter().sum::<u32>());
                scenarios
                    .push(json!({"x":x,"wide":wide,"mask":open,"sides":amounts,"total":get(0)}));
            }
        }
    }
    // Stored volume limits discharge but no longer changes pressure.
    for n in [0, 5, 258, 259] {
        let mut snapshot = g.snapshot();
        put(&mut snapshot, at(5, 4, -10), AIR);
        let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
        let tank = mode["irrigation"]["tanks"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|tank| tank["position"] == json!(at(5, 4, -9)))
            .unwrap();
        tank["amount"] = json!(n);
        snapshot.survival = Some(serde_json::from_value(mode).unwrap());
        let mut variant = Game::restore(snapshot).unwrap();
        pulse(&mut variant);
        assert_eq!(
            variant
                .survival()
                .unwrap()
                .pipe_flow(at(2, 4, -5))
                .map_or(0, |r| r.received),
            (n / 2).min(6)
        );
    }

    // Produce the mother liquor in a working machine, and feed only the
    // southern plot. The clean northern branch is the control.
    aim_at(&mut g, MIX.0);
    let compost = slot(&g, Item::RawCompost);
    action(&mut g, SurvivalAction::Load(compost), "已向搅拌机投原肥");
    toggle(&mut g, MIX, "已启动肥液工单");
    advance(&mut g, 180);
    assert_eq!(g.survival().unwrap().fertilizer_amount(VAT), Some(1000));
    for x in 41..=43 {
        for z in [-12, -11, -10, -8, -7, -6] {
            planted(&mut g, x, z);
        }
    }
    let valve = at(42, 4, -8);
    aim_at(&mut g, valve.0);
    let mut snapshot = g.snapshot();
    snapshot.player.crouched = true;
    g = Game::restore(snapshot).unwrap();
    aim_at(&mut g, valve.0);
    let reply = g.step(
        Motion {
            sneak: true,
            ..Motion::default()
        },
        &[Action::Survival(SurvivalAction::Load(BAG_SIZE - 1))],
    );
    assert!(
        matches!(
            reply.outcomes.as_slice(),
            [Outcome::SurvivalMessage("支路母液比例 5%")]
        ),
        "{:?}",
        reply.outcomes
    );
    advance(&mut g, 42);
    let mut snap = g.snapshot();
    snap.player.feet = [16.5, 7., -0.5];
    snap.player.pitch = -0.55;
    snap.player.yaw = 0.;
    snap.player.crouched = false;
    snap.player.vertical_speed = 0.;
    snap.player.horizontal_motion = [0.; 2];
    g = Game::restore(snap).unwrap();
    advance(&mut g, 40);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&g).unwrap();
    g = store.load().unwrap().unwrap();
    advance(&mut g, 240);
    let m = g.survival().unwrap();
    eprintln!(
        "fertilizer {:?}, available {:?}, ratio {}",
        m.fertilizer_amount(VAT),
        m.fertilizer_available(VAT),
        m.fertilizer_ratio(valve)
    );
    assert_eq!(m.fertilizer_available(VAT), Some(100));
    for x in 41..=43 {
        for z in [-12, -11, -10, -8, -7, -6] {
            assert_eq!(
                m.fertilizer_dose(at(x, 1, z)).0,
                if z <= -10 { 0 } else { 100 }
            );
        }
    }
    let head = m.dam_reading(at(26, 4, -9)).unwrap();
    let other = m.dam_reading(at(23, 4, 4)).unwrap();
    let moist = |x: i32| -> Vec<_> {
        (-6..=-4)
            .flat_map(|z| (x - 1..=x + 1).map(move |dx| at(dx, 1, z)))
            .map(|p| farmland_moisture(g.world().block(p).unwrap()).unwrap())
            .collect()
    };
    let lines = LINES.map(|x| {
        json!({
            "x": x,
            "dist": dist(&g, x),
            "areas": [moist(x - 3), moist(x + 3)],
            "left": read(&g, x - 3, 4, -5),
            "right": read(&g, x + 3, 4, -5),
            "inlet": read(&g, x, 4, -7),
        })
    });
    assert_eq!(moist(2), [7, 7, 0, 7, 7, 0, 7, 7, 0]);
    assert_eq!(moist(24), [7; 9]);
    let rest = json!({
        "tail_in": read(&g, 24, 4, 8),
        "tail_out": read(&g, 24, 4, 11),
        "tail_dam": other.supply,
        "paddy": read(&g, 40, 1, 24),
        "roots": read(&g, 18, 1, 21),
        "trough": m.trough_view(at(16, 2, 23)).unwrap().points(),
        "clean": read(&g, 42, 4, -11),
        "dose": read(&g, 42, 4, -7),
        "fert_available": m.fertilizer_available(VAT),
        "fert_total": m.fertilizer_amount(VAT),
        "dam": head.supply,
        "wet": head.wetted,
        "tank": [stock(&g, 5, 4, -9), stock(&g, 16, 4, -9)],
    });
    eprintln!("other {rest}");
    assert_eq!((head.supply, head.pressure), (44, 8));
    assert_eq!((other.supply, other.pressure), (18, 6));
    assert_eq!(read(&g, 24, 4, 8)[0], 9);
    assert_eq!(read(&g, 24, 4, 11)[0], 9);
    assert_eq!(read(&g, 40, 1, 24)[0], 6);
    assert_eq!(read(&g, 18, 1, 21)[0], 3);
    assert_eq!(read(&g, 42, 4, -11)[0], 9);
    assert_eq!(read(&g, 42, 4, -7)[0], 9);
    // Wet milling is a separate replay, leaving the playable sample ready for input.
    let annex = check_annex(&g);
    let mut other = Game::restore(g.snapshot()).unwrap();
    start(&mut other, at(12, 2, 5), Item::SoySlurry);
    let mut used = Vec::new();
    for _ in 0..14 {
        pulse(&mut other);
        used.push(read(&other, 12, 2, 5)[0]);
    }
    assert_eq!(used.iter().sum::<u32>(), 16);
    assert_eq!(output(&other, at(12, 2, 5)), Some(Item::SoySlurry));
    if let Some(dir) = std::env::var_os("WATER_LAB_DIR") {
        let dir = PathBuf::from(dir);
        WorldStore::open(&dir.join("Water-Lab.sqlite3"))
            .unwrap()
            .save(&g)
            .unwrap();
        let payload = json!({"annex":annex,"trace":trace,"lines":lines,"cases":scenarios,"sinks":rest,"wet_mill":used});
        std::fs::write(
            dir.join("measurements.json"),
            serde_json::to_vec_pretty(&payload).unwrap(),
        )
        .unwrap();
    }
}
