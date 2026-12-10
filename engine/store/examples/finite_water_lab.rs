use std::{collections::BTreeSet, env, fs, path::Path};

use engine_core::{
    AIR, Action, BlockPosition, BlockState, ControlAction, FiniteWaterSnapshot, Game, GameSnapshot,
    MIN_COOLING_LAVA, MIN_COOLING_WATER, MIN_FLOWING_WATER, Motion, Outcome, SECTION_BLOCKS,
    SectionIndex, SectionPosition, WATER_CAPACITY, WATER_UNITS_PER_DOSE, WaterBalance,
    content::{COBBLESTONE, FROSTED_GLASS, FluidKind, STONE},
};
use engine_store::WorldStore;
use serde_json::json;

const LEFT: BlockPosition = BlockPosition([14, 2, 4]);
const RIGHT: BlockPosition = BlockPosition([16, 2, 4]);
const MERGE: BlockPosition = BlockPosition([15, 2, 4]);
const OPEN_FEED: BlockPosition = BlockPosition([4, 2, 9]);
const SEALED_FEED: BlockPosition = BlockPosition([22, 2, 9]);
const OUTLET: BlockPosition = BlockPosition([9, 1, 10]);

fn feed(position: BlockPosition, units: u8) -> Action {
    Action::Control(ControlAction::SetWaterFeed { position, units })
}

fn advance(game: &mut Game, commands: &[Action]) -> usize {
    let step = game.step(Motion::default(), commands);
    assert!(
        step.outcomes
            .iter()
            .all(|outcome| matches!(outcome, Outcome::Control(Ok(_))))
    );
    let water = game.world().finite_water().unwrap();
    let balance = water.balance();
    let mut actual = [0_u64; 2];
    for (position, kind, units) in water.liquid_cells_in_x(i32::MIN, i32::MAX) {
        assert_eq!(game.world().terrain_block(position), Some(AIR));
        assert_eq!(game.world().fluid_at(position).unwrap().kind(), kind);
        assert!((1..=WATER_CAPACITY).contains(&units));
        actual[usize::from(kind == FluidKind::Lava)] += u64::from(units);
    }
    assert_eq!(
        balance.supplied,
        balance.collected + balance.thin_cutoff + balance.cooling_water + actual[0]
    );
    assert_eq!(balance.stored, actual[0]);
    let lava = water.lava_balance();
    assert_eq!(lava.supplied, lava.collected + lava.cooled + actual[1]);
    assert_eq!(lava.stored, actual[1]);
    step.fluid_edits
}

fn basin(game: &Game, min_x: i32) -> u64 {
    game.world()
        .finite_water()
        .unwrap()
        .cells_in_x(min_x, min_x + 7)
        .map(|(_, units)| u64::from(units))
        .sum()
}

fn save(directory: &Path, name: &str, game: &Game) -> Result<(), Box<dyn std::error::Error>> {
    WorldStore::open(&directory.join(format!("{name}.sqlite3")))?.save(game)?;
    Ok(())
}

fn put(snapshot: &mut GameSnapshot, at: BlockPosition, state: BlockState) {
    let (section, index) = at.split();
    snapshot.sections.get_mut(&section).unwrap()[index.offset()] = state;
}

fn fixture() -> GameSnapshot {
    let mut snapshot = Game::courtyard().snapshot();
    snapshot.sections = (0..=1)
        .map(|x| {
            (
                SectionPosition::new([x, 0, 0]).unwrap(),
                vec![AIR; SECTION_BLOCKS],
            )
        })
        .collect();
    snapshot.relays.clear();
    snapshot.relay_enabled = false;
    snapshot.player.feet = [16.0, 11.0, 2.5];
    snapshot.player.yaw = std::f32::consts::PI;
    snapshot.player.pitch = -0.91;
    snapshot.finite_water = Some(FiniteWaterSnapshot::default());
    for x in 0..32 {
        for z in 0..16 {
            put(&mut snapshot, BlockPosition([x, 0, z]), STONE);
        }
    }
    for y in 1..=4 {
        put(&mut snapshot, BlockPosition([16, y, 7]), STONE);
    }
    for y in 1..=10 {
        for x in [15, 16] {
            put(&mut snapshot, BlockPosition([x, y, 2]), STONE);
        }
    }
    for x in 13..=17 {
        for z in 3..=5 {
            put(&mut snapshot, BlockPosition([x, 1, z]), STONE);
            if z != 4 || matches!(x, 13 | 17) {
                put(&mut snapshot, BlockPosition([x, 2, z]), FROSTED_GLASS);
            }
        }
    }
    for min in [3, 21] {
        for x in min - 1..=min + 8 {
            for z in 7..=13 {
                let floor = BlockPosition([x, 1, z]);
                if floor != OUTLET {
                    put(&mut snapshot, floor, STONE);
                }
                if x < min || x > min + 7 || z == 7 || z == 13 {
                    put(&mut snapshot, BlockPosition([x, 2, z]), FROSTED_GLASS);
                }
            }
        }
    }
    snapshot
}

fn verify_thin_sheet(directory: &Path) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let mut snapshot = fixture();
    snapshot.player.pitch = -1.14;
    let cells: Vec<_> = (8..24).map(|x| BlockPosition([x, 2, 6])).collect();
    let outlet = BlockPosition([8, 1, 6]);
    for x in 7..=24 {
        put(&mut snapshot, BlockPosition([x, 1, 6]), STONE);
        for z in [5, 7] {
            put(&mut snapshot, BlockPosition([x, 2, z]), FROSTED_GLASS);
        }
    }
    for x in [7, 24] {
        put(&mut snapshot, BlockPosition([x, 2, 6]), FROSTED_GLASS);
    }
    snapshot.finite_water = Some(FiniteWaterSnapshot {
        volumes: cells
            .into_iter()
            .map(|at| (at, MIN_FLOWING_WATER))
            .collect(),
        supplied: u64::from(WATER_CAPACITY),
        ..FiniteWaterSnapshot::default()
    });
    let mut sealed = Game::restore(snapshot)?;
    for _ in 0..8 {
        assert_eq!(advance(&mut sealed, &[]), 0);
    }
    let closed = sealed.world().finite_water().unwrap().balance();
    assert_eq!(
        (closed.stored, closed.wet_cells),
        (u64::from(WATER_CAPACITY), 16)
    );
    save(directory, "sheet-closed", &sealed)?;

    let mut opened = sealed.snapshot();
    put(&mut opened, outlet, AIR);
    let mut game = Game::restore(opened)?;
    let started_at = game.tick();
    advance(
        &mut game,
        &[Action::Control(ControlAction::SetWaterOutlet {
            position: outlet,
            open: true,
        })],
    );
    while game.world().finite_water().unwrap().balance().wet_cells > 0
        && game.tick() - started_at < 192
    {
        advance(&mut game, &[]);
    }
    let drained = game.world().finite_water().unwrap().balance();
    assert_eq!(drained.stored, 0);
    assert_eq!(drained.collected + drained.thin_cutoff, closed.stored);
    save(directory, "sheet-drained", &game)?;
    Ok(
        json!({ "closed": closed, "after_opening": drained, "ticks_until_clear": game.tick() - started_at }),
    )
}

fn verify_mixed_contacts(directory: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let at = |x, y, z| BlockPosition([x, y, z]);
    let thin = at(4, 1, 3);
    let lava_at_thin = at(5, 1, 3);
    let small_lava = at(10, 1, 3);
    let deep_water = at(11, 1, 3);
    let falling_start = at(16, 19, 6);
    let landing = at(16, 1, 6);
    let lateral_lava = at(15, 1, 9);
    let lateral_join = at(16, 1, 9);
    let lateral_water = at(17, 1, 9);
    let racing_lava = at(15, 2, 12);
    let racing_join = at(16, 2, 12);
    let racing_water = at(16, 3, 12);
    let shared_water = at(25, 1, 4);
    let west_lava = at(24, 1, 4);
    let east_lava = at(26, 1, 4);
    let walled_lava = at(31, 1, 7);
    let walled_water = at(33, 1, 7);
    let outlet_lava = at(38, 1, 4);
    let outlet = at(39, 1, 4);
    let joined_coolant = at(6, 1, 14);
    let joining_lava = at(7, 1, 14);
    let shelf = at(16, 1, 12);
    let mut snapshot = Game::courtyard().snapshot();
    snapshot.relays.clear();
    snapshot.player.feet = [1.5, 1.0, 0.5];
    snapshot.sections = (0..3)
        .flat_map(|x| {
            (0..2).map(move |y| {
                (
                    SectionPosition::new([x, y, 0]).unwrap(),
                    vec![AIR; SECTION_BLOCKS],
                )
            })
        })
        .collect();
    let water = vec![
        (thin, MIN_COOLING_WATER - 1),
        (deep_water, 64),
        (landing, 40),
        (lateral_water, 64),
        (racing_water, 64),
        (shared_water, MIN_COOLING_WATER),
        (walled_water, WATER_CAPACITY),
        (at(6, 2, 14), MIN_COOLING_WATER / 2),
        (at(5, 1, 14), MIN_COOLING_WATER + MIN_COOLING_WATER / 2),
    ];
    let lava = [
        (lava_at_thin, WATER_CAPACITY),
        (small_lava, MIN_COOLING_LAVA - 1),
        (falling_start, WATER_CAPACITY),
        (lateral_lava, WATER_CAPACITY),
        (racing_lava, WATER_CAPACITY),
        (west_lava, MIN_COOLING_LAVA),
        (east_lava, MIN_COOLING_LAVA),
        (walled_lava, WATER_CAPACITY),
        (outlet_lava, 64),
        (joining_lava, MIN_COOLING_LAVA),
    ];
    let room: BTreeSet<_> = water
        .iter()
        .chain(lava.iter())
        .map(|&(pos, _)| pos)
        .chain([lateral_join, racing_join, outlet, joined_coolant])
        .chain((2..falling_start.0[1]).map(|y| at(16, y, 6)))
        .collect();
    for x in 0..48 {
        for z in 0..16 {
            put(&mut snapshot, at(x, 0, z), STONE);
        }
    }
    for position in room.iter().copied() {
        for offset in [[-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1]] {
            let wall = position.checked_offset(offset).unwrap();
            if !room.contains(&wall) && wall.0[1] <= 4 {
                put(&mut snapshot, wall, FROSTED_GLASS);
            }
        }
    }
    put(&mut snapshot, shelf, STONE);
    put(&mut snapshot, at(15, 1, 12), STONE);
    snapshot.finite_water = Some(FiniteWaterSnapshot {
        supplied: water.iter().map(|(_, units)| u64::from(*units)).sum(),
        volumes: water,
        outlets: vec![outlet],
        ..FiniteWaterSnapshot::default()
    });

    let pour = |position, units| Action::Control(ControlAction::PourFiniteLava { position, units });
    let mut game = Game::restore(snapshot)?;
    let mut reversed = Game::restore(game.snapshot())?;
    let commands: Vec<_> = lava
        .map(|(position, units)| pour(position, units))
        .into_iter()
        .collect();
    let mut reverse_commands = commands.clone();
    reverse_commands.reverse();
    advance(&mut game, &commands);
    advance(&mut reversed, &reverse_commands);
    assert_eq!(game.snapshot(), reversed.snapshot());
    let layer = game.world().finite_water().unwrap();
    assert_eq!(layer.liquid(lateral_join), Some((FluidKind::Lava, 32)));
    assert_eq!(layer.liquid(racing_join), Some((FluidKind::Water, 64)));
    assert_eq!(layer.units(joined_coolant), MIN_COOLING_WATER);
    assert_eq!(game.world().terrain_block(joining_lava), Some(AIR));
    assert_eq!(game.world().terrain_block(landing), Some(AIR));
    assert_eq!(game.world().terrain_block(west_lava), Some(COBBLESTONE));
    assert_eq!(game.world().terrain_block(east_lava), Some(AIR));

    for _ in 1..18 {
        advance(&mut game, &[]);
        advance(&mut reversed, &[]);
        assert_eq!(game.snapshot(), reversed.snapshot());
    }
    assert_eq!(game.world().terrain_block(racing_lava), Some(COBBLESTONE));
    assert_eq!(game.world().terrain_block(lateral_join), Some(COBBLESTONE));
    assert_eq!(game.world().terrain_block(joining_lava), Some(COBBLESTONE));
    for position in [lava_at_thin, small_lava, landing, walled_lava] {
        assert_eq!(game.world().terrain_block(position), Some(AIR));
    }
    let before = game.world().finite_water().unwrap();
    assert_eq!(before.units(thin), MIN_COOLING_WATER - 1);
    assert_eq!(
        before.liquid(small_lava),
        Some((FluidKind::Lava, MIN_COOLING_LAVA - 1))
    );
    let mut view = game.snapshot();
    view.player.feet = [17.5, 24.0, 1.75];
    view.player.yaw = std::f32::consts::PI;
    view.player.pitch = -1.28;
    save(directory, "mixed-before", &Game::restore(view)?)?;
    save(directory, "mixed-checkpoint", &game)?;
    let mut reopened = WorldStore::open(&directory.join("mixed-checkpoint.sqlite3"))?
        .load()?
        .ok_or("missing mixed checkpoint")?;
    assert_eq!(reopened.snapshot(), game.snapshot());

    let expected = BTreeSet::from([
        lava_at_thin,
        small_lava,
        landing,
        lateral_join,
        racing_lava,
        west_lava,
        joining_lava,
    ]);
    let mut land_tick = None;
    for frame in 0..132 {
        let commands: &[_] = match frame {
            0 => &[feed(thin, 1), pour(small_lava, 1)],
            1 => &[feed(thin, 0)],
            _ => &[],
        };
        advance(&mut game, commands);
        advance(&mut reopened, commands);
        assert_eq!(game.snapshot(), reopened.snapshot());
        if game.world().terrain_block(landing) == Some(COBBLESTONE) {
            land_tick.get_or_insert(game.tick());
        }
    }
    let actual = game
        .snapshot()
        .sections
        .into_iter()
        .flat_map(|(section, states)| {
            SectionIndex::all()
                .zip(states)
                .filter(|&(_, state)| state == COBBLESTONE)
                .map(move |(index, _)| {
                    section
                        .origin()
                        .checked_offset(index.coordinates())
                        .unwrap()
                })
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(actual, expected);
    let layer = game.world().finite_water().unwrap();
    assert_eq!(layer.units(thin), MIN_COOLING_WATER - 1);
    assert_eq!(layer.units(deep_water), 64 - MIN_COOLING_WATER);
    assert_eq!(layer.units(shared_water), 0);
    assert_eq!(layer.units(landing), 0);
    assert_eq!(
        layer.liquid(walled_lava),
        Some((FluidKind::Lava, WATER_CAPACITY))
    );
    assert_eq!(layer.units(walled_water), WATER_CAPACITY);
    assert!(land_tick.unwrap() > 18);
    assert_eq!(layer.lava_balance().collected, 64);
    let report = json!({
        "cooling_thresholds": { "lava": MIN_COOLING_LAVA, "water": MIN_COOLING_WATER },
        "cobblestone": actual,
        "cases": {
            "shallow_water_then_refilled": lava_at_thin,
            "small_lava_then_topped_up": small_lava,
            "coolant_only_after_join": joining_lava,
            "lava_falls_into_water": landing,
            "water_falls_next_to_lava": racing_lava,
            "two_side_flows_contest_empty_cell": lateral_join,
            "one_water_cell_two_lava_cells": west_lava,
        },
        "falling_lava_landed_at_tick": land_tick,
        "water": layer.balance(),
        "lava": layer.lava_balance(),
        "input_order_equal": true,
        "resume_equal": true,
    });
    let mut view = game.snapshot();
    view.player.feet = [17.5, 24.0, 1.75];
    view.player.yaw = std::f32::consts::PI;
    view.player.pitch = -1.28;
    save(directory, "mixed-settled", &Game::restore(view)?)?;
    fs::write(
        directory.join("mixed-verified.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = env::args_os()
        .nth(1)
        .ok_or("expected a new output directory")?;
    let directory = Path::new(&directory);
    if let Some(parent) = directory
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(directory)?;

    let mut game = Game::restore(fixture())?;
    advance(&mut game, &[feed(LEFT, 4), feed(RIGHT, 8)]);
    let water = game.world().finite_water().unwrap();
    let left_sent = 4 * WATER_UNITS_PER_DOSE - water.units(LEFT);
    let right_sent = 8 * WATER_UNITS_PER_DOSE - water.units(RIGHT);
    let merged = water.units(MERGE);
    assert_eq!(
        [left_sent, right_sent, merged],
        [2, 3, 5].map(|doses| doses * WATER_UNITS_PER_DOSE)
    );
    let merge_balance = water.balance();
    let mut merge_view = game.snapshot();
    merge_view.player.feet = [16.5, 5.0, 7.5];
    merge_view.player.yaw = -0.31;
    merge_view.player.pitch = -0.84;
    save(directory, "merge", &Game::restore(merge_view)?)?;

    advance(
        &mut game,
        &[
            feed(LEFT, 0),
            feed(RIGHT, 0),
            feed(OPEN_FEED, 5),
            feed(SEALED_FEED, 5),
        ],
    );
    for _ in 0..31 {
        advance(&mut game, &[]);
    }
    save(directory, "live", &game)?;
    advance(&mut game, &[feed(OPEN_FEED, 0), feed(SEALED_FEED, 0)]);
    assert!(
        (0..240).any(|_| advance(&mut game, &[]) == 0),
        "closed basins did not settle"
    );
    let (open_before, sealed_before) = (basin(&game, 3), basin(&game, 21));
    assert!(open_before > 0 && sealed_before > 0);
    let cutoff_before = game.world().finite_water().unwrap().balance().thin_cutoff;
    save(directory, "closed", &game)?;
    advance(
        &mut game,
        &[Action::Control(ControlAction::SetWaterOutlet {
            position: OUTLET,
            open: true,
        })],
    );
    let stopped_at = game.tick();
    assert!(basin(&game, 3) > 0);
    save(directory, "draining", &game)?;
    let mut reopened = WorldStore::open(&directory.join("draining.sqlite3"))?
        .load()?
        .ok_or("missing lab checkpoint")?;
    assert_eq!(game.snapshot(), reopened.snapshot());

    let mut drained_at = None;
    for _ in 0..300 {
        advance(&mut game, &[]);
        advance(&mut reopened, &[]);
        assert_eq!(basin(&game, 21), sealed_before);
        if basin(&game, 3) == 0 {
            drained_at = Some(game.tick());
            break;
        }
    }
    let drained_at = drained_at.ok_or("open basin did not empty")?;
    for _ in 0..40 {
        advance(&mut game, &[]);
        advance(&mut reopened, &[]);
        assert_eq!((basin(&game, 3), basin(&game, 21)), (0, sealed_before));
    }
    assert_eq!(game.snapshot(), reopened.snapshot());
    let balance: WaterBalance = game.world().finite_water().unwrap().balance();
    let drain_cutoff = balance.thin_cutoff - cutoff_before;
    assert_eq!(balance.collected + drain_cutoff, open_before);
    save(directory, "settled", &game)?;
    let thin_sheet = verify_thin_sheet(directory)?;
    let report = json!({
        "merge": { "left_out": left_sent, "right_out": right_sent, "received": merged, "balance": merge_balance },
        "open_basin": { "before": open_before, "after": 0, "collected": balance.collected,
            "thin_cutoff": drain_cutoff, "ticks_after_opening": drained_at - stopped_at },
        "sealed_basin": { "before": sealed_before, "after": basin(&game, 21), "extra_ticks": 40 },
        "final_balance": balance,
        "thin_sheet": thin_sheet,
        "save_resume_equal": true,
    });
    fs::write(
        directory.join("verified.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    verify_mixed_contacts(directory)?;
    println!("{report:#}");
    Ok(())
}
