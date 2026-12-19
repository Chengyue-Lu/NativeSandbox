use super::{dam, irrigation::Irrigation, mixing::Mixing};
use crate::{
    AIR, BlockEdit, BlockPosition as P, DenseSection, SectionPosition, World, content::*,
    husbandry::Troughs,
};
type W = World<DenseSection>;
fn level() -> W {
    W::new([SectionPosition::new([0; 3]).unwrap()])
}
fn put(w: &mut W, p: P, state: crate::BlockState) {
    w.apply(&[BlockEdit { position: p, state }]).unwrap();
}
fn pulse(w: &W, f: &mut Irrigation) {
    f.pulse(w, &mut Troughs::default(), &mut Mixing::default());
}
fn pos(d: i32, h: i32, z: i32, rot: bool) -> P {
    if rot { P([z, h, d]) } else { P([d, h, z]) }
}
fn river(v: &[i32], rot: bool) -> (W, P) {
    let mut w = level();
    let end = 2 + v.len() as i32;
    for x in [1, end] {
        put(&mut w, pos(x, 9, 6, rot), STONE);
    }
    for (dx, &d) in v.iter().enumerate() {
        let x = 2 + dx as i32;
        put(
            &mut w,
            pos(x, 10, 6, rot),
            match dx {
                0 => WOODEN_DAM_GATE,
                1 => DAM_OUTLET + if rot { 1 } else { 2 },
                _ => ROUGH_MASONRY,
            },
        );
        for i in 1..=d {
            put(&mut w, pos(x, 10 - i, 6, rot), ROUGH_MASONRY);
            put(&mut w, pos(x, 10 - i, 5, rot), FluidKind::Water.source());
        }
        put(&mut w, pos(x, 9 - d, 6, rot), STONE);
    }
    (w, pos(2, 10, 6, rot))
}
#[test]
fn surface_banks_on_both_axes_not_crest_sides() {
    for rot in [false, true] {
        let (mut w, g) = river(&[1, 2, 3, 3, 4, 3, 3, 2, 1], rot);
        let ok = |w: &W| {
            let r = dam::survey(w, g).reading;
            assert_eq!(
                (r.wetted, r.depth, r.supply, r.pressure),
                (22, 3, 44, 8),
                "{r:?}"
            );
        };
        ok(&w);
        for x in [1, 11] {
            put(&mut w, pos(x, 10, 6, rot), STONE);
            ok(&w);
        }
        for (x, y, state) in [
            (1, 9, AIR),
            (11, 9, AIR),
            (6, 6, AIR),
            (4, 9, AIR),
            (6, 10, WOODEN_DAM_GATE),
            (6, 11, ROUGH_MASONRY),
            (3, 10, ROUGH_MASONRY),
            (3, 10, FluidKind::Water.source()),
        ] {
            let p = pos(x, y, 6, rot);
            let old = w.block(p).unwrap();
            put(&mut w, p, state);
            let r = dam::survey(&w, g).reading;
            assert_eq!(r.supply, 0, "{p:?} {r:?}");
            put(&mut w, p, old);
            ok(&w);
        }
    }
}
#[test]
fn single_face_thresholds_and_three_contiguous_columns() {
    for (ds, q, p) in [
        (&[2, 2, 2, 2][..], 0, 0),
        (&[1; 9], 0, 0),
        (&[1, 2, 2, 2, 2], 18, 6),
        (&[1, 2, 3, 3, 6, 3, 3, 2, 1], 48, 8),
        (&[6; 6], 72, 14),
        (&[4, 1, 4, 1, 4], 0, 0),
    ] {
        let (w, g) = river(ds, false);
        let r = dam::survey(&w, g).reading;
        assert_eq!((r.supply, r.pressure), (q, p), "{ds:?} {r:?}");
    }
    let (mut w, g) = river(&[2; 9], false);
    for x in 2..11 {
        put(&mut w, P([x, 8, 5]), AIR);
    }
    for x in 2..6 {
        for y in 8..10 {
            put(&mut w, P([x, y, 7]), FluidKind::Water.source());
        }
    }
    let r = dam::survey(&w, g).reading;
    assert_eq!((r.wetted, r.depth, r.supply), (9, 1, 0));
    put(&mut w, P([6, 9, 7]), FluidKind::Water.source());
    let r = dam::survey(&w, g).reading;
    assert_eq!((r.wetted, r.depth, r.supply), (9, 2, 18));
}
#[test]
fn partial_stone_bundles_resume_without_replacing_ground() {
    let (mut w, g) = river(&[1, 2, 3, 3, 4, 3, 3, 2, 1], false);
    for x in 2..11 {
        for y in 6..10 {
            let p = P([x, y, 6]);
            if w.block(p) == Some(ROUGH_MASONRY) {
                put(&mut w, p, FluidKind::Water.source());
            }
        }
    }
    for (n, expect) in [(5, 5), (32, 17)] {
        let edits = dam::fill(&w, g, n).unwrap();
        assert_eq!(edits.len(), expect);
        w.apply(&edits).unwrap();
        assert_eq!(
            dam::survey(&w, g).reading.supply,
            if n == 5 { 0 } else { 44 }
        );
    }
    assert!(dam::fill(&w, g, 32).is_err());
}
#[test]
fn long_runs_and_reachable_crest() {
    for (len, p, flow) in [
        (16, 8, 9),
        (17, 7, 9),
        (32, 7, 9),
        (33, 6, 9),
        (112, 2, 9),
        (113, 1, 0),
        (140, 0, 0),
    ] {
        let mut w = W::new((0..11).map(|x| SectionPosition::new([x, 0, 0]).unwrap()));
        let t = P([1, 12, 5]);
        let mut f = Irrigation::default();
        f.place_tank(t);
        f.tank_mut(t).unwrap().amount = 200;
        put(&mut w, t, WOODEN_WATER_TANK);
        for y in 7..12 {
            put(&mut w, P([1, y, 5]), WOODEN_WATER_PIPE_Y);
        }
        put(&mut w, P([1, 6, 5]), WOODEN_WATER_JUNCTION);
        let x = len - 4;
        for k in 2..x {
            put(
                &mut w,
                P([k, 6, 5]),
                if k == 7 {
                    WOODEN_WATER_VALVE_OPEN
                } else {
                    WOODEN_WATER_PIPE
                },
            );
        }
        let end = P([x, 6, 5]);
        put(&mut w, end, WOODEN_SPRINKLER);
        for i in x - 1..=x + 1 {
            for z in 4..=6 {
                put(&mut w, P([i, 3, z]), FARMLAND);
            }
        }
        pulse(&w, &mut f);
        let r = f.flow_readings[&end];
        assert_eq!((r.length, r.pressure, r.received), (len as u32, p, flow));
    }
}
#[test]
fn same_dam_multiple_ports_never_duplicate_flow() {
    let (mut w, g) = river(&[1, 2, 2, 2, 2], false);
    let mut f = Irrigation::default();
    f.dams.insert(g);
    for x in [3, 5] {
        put(&mut w, P([x, 10, 6]), DAM_OUTLET + 2);
        put(
            &mut w,
            P([x, 10, 7]),
            WOODEN_WATER_JUNCTION + if x == 3 { 3 } else { 1 },
        );
    }
    put(&mut w, P([4, 10, 7]), WOODEN_WATER_MERGER + 2);
    put(&mut w, P([4, 10, 8]), WIDE_WATER_PIPE_Z);
    put(&mut w, P([4, 10, 9]), WOODEN_WATER_JUNCTION + 2);
    for dx in [-1, 1] {
        for i in [1, 2] {
            put(&mut w, P([4 + i * dx, 10, 9]), WOODEN_WATER_PIPE);
        }
        let x = 4 + dx * 3;
        put(
            &mut w,
            P([x, 10, 9]),
            WOODEN_SPRINKLER + if dx < 0 { 2 } else { 0 },
        );
        for a in x - 1..=x + 1 {
            for z in 8..=10 {
                put(&mut w, P([a, 7, z]), FARMLAND);
            }
        }
    }
    // Third nozzle taps the same source outside the merger.
    put(&mut w, P([6, 10, 6]), DAM_OUTLET + 1);
    put(&mut w, P([7, 10, 6]), WOODEN_WATER_PIPE);
    put(&mut w, P([8, 10, 6]), WOODEN_SPRINKLER);
    for a in 7..=9 {
        for z in 5..=7 {
            put(&mut w, P([a, 7, z]), FARMLAND);
        }
    }
    pulse(&w, &mut f);
    assert_eq!(f.irrigated.len(), 18);
    assert_eq!(f.dam_readings[&g].delivered, 18);
    assert_eq!(f.flow_readings[&P([4, 10, 7])].received, 12);
    let same = f.irrigated.clone();
    pulse(&w, &mut f);
    assert_eq!(same, f.irrigated);
}

#[test]
fn over_the_ridge_requires_a_reachable_high_point() {
    for rise in [2, 3] {
        let mut w = level();
        let mut f = Irrigation::default();
        let t = P([2, 5, 5]);
        put(&mut w, t, WOODEN_WATER_TANK);
        f.place_tank(t);
        f.tank_mut(t).unwrap().amount = 30;
        for x in [2, 4] {
            for y in 6..5 + rise {
                put(&mut w, P([x, y, 5]), WOODEN_WATER_PIPE_Y);
            }
            put(&mut w, P([x, 5 + rise, 5]), WOODEN_WATER_JUNCTION);
        }
        put(&mut w, P([3, 5 + rise, 5]), WOODEN_WATER_PIPE);
        put(&mut w, P([4, 5, 5]), WOODEN_WATER_JUNCTION);
        let spray = P([5, 5, 5]);
        put(&mut w, spray, WOODEN_SPRINKLER);
        put(&mut w, P([5, 2, 5]), FARMLAND);
        pulse(&w, &mut f);
        let r = f.flow_readings[&spray];
        assert_eq!(
            (r.received, r.shortage),
            if rise == 2 { (1, 0) } else { (0, 1) }
        );
    }
}

#[test]
fn pressure_clamps_to_wood_even_at_deep_dam_and_non_return_ports_do_not_backfeed() {
    let (mut w, g) = river(&[6; 6], false);
    let mut f = Irrigation::default();
    f.dams.insert(g);
    let p = P([3, 10, 7]);
    put(&mut w, p, WOODEN_WATER_PIPE_Z);
    pulse(&w, &mut f);
    assert_eq!(f.dam_readings[&g].pressure, 14);
    assert_eq!(f.flow_readings[&p].pressure, 12);
    // A merger looking back at the source must not pass water out of a side port.
    let m = P([3, 10, 8]);
    put(&mut w, m, WOODEN_WATER_MERGER);
    let spray = P([4, 10, 8]);
    put(&mut w, spray, WOODEN_SPRINKLER);
    put(&mut w, P([4, 7, 8]), FARMLAND);
    pulse(&w, &mut f);
    assert!(f.irrigated.is_empty());
    assert_eq!(f.dam_readings[&g].delivered, 0);
}
#[test]
fn merger_loop_cannot_replenish_its_own_input() {
    let mut w = level();
    let mut f = Irrigation::default();
    let tank = P([1, 6, 3]);
    put(&mut w, tank, WOODEN_WATER_TANK);
    f.place_tank(tank);
    f.tank_mut(tank).unwrap().amount = 200;
    for (x, z, s) in [
        (2, 3, WOODEN_WATER_PIPE),
        (3, 3, WOODEN_WATER_MERGER + 2),
        (3, 4, WOODEN_WATER_JUNCTION + 3),
        (4, 4, WOODEN_WATER_JUNCTION + 1),
        (4, 3, WOODEN_WATER_JUNCTION + 1),
        (3, 5, WOODEN_SPRINKLER + 1),
    ] {
        put(&mut w, P([x, 6, z]), s);
    }
    put(&mut w, P([3, 3, 5]), FARMLAND);
    pulse(&w, &mut f);
    assert!(f.irrigated.is_empty());
    assert_eq!(f.tank(tank).unwrap().amount, 200);
    put(&mut w, P([4, 6, 3]), AIR);
    pulse(&w, &mut f);
    assert_eq!(f.irrigated.len(), 1);
    assert_eq!(f.tank(tank).unwrap().amount, 199);
}

#[test]
fn race_ends_follow_ports_even_after_closing_and_disconnect_when_removed() {
    use super::Waterwheel;
    for facing in [
        crate::HorizontalFacing::North,
        crate::HorizontalFacing::East,
    ] {
        let mut w = level();
        let wh = Waterwheel {
            center: P([6, 6, 6]),
            facing,
        };
        w.apply(&wh.edits().unwrap()).unwrap();
        let p = |sign| {
            wh.center
                .checked_offset(facing.rotate([0, -1, 2 * sign]))
                .unwrap()
        };
        let axis = u32::from(facing == crate::HorizontalFacing::North);
        assert_eq!(wh.race_ends(&w), [false, false]);
        put(&mut w, p(-1), WOODEN_WATER_PIPE + (1 - axis));
        assert_eq!(wh.race_ends(&w), [false, false]);
        put(&mut w, p(-1), WOODEN_WATER_VALVE + axis);
        assert_eq!(wh.race_ends(&w), [true, false]);
        put(&mut w, p(-1), WOODEN_WATER_VALVE_OPEN + axis);
        put(&mut w, p(1), WIDE_WATER_PIPE + axis);
        assert_eq!(wh.race_ends(&w), [true, true]);
        put(&mut w, p(-1), AIR);
        assert_eq!(wh.race_ends(&w), [false, true]);
    }
}
