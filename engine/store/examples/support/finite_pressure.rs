use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    time::Instant,
};

use engine_core::{
    AIR, Action, BlockEdit, BlockPosition, ControlAction, FiniteWaterSnapshot, Game, GameSnapshot,
    LavaSnapshot, Motion, Outcome, Survival, TerrainEdit,
    content::{COBBLESTONE, FROSTED_GLASS, FluidKind, STONE},
};
use engine_store::WorldStore;
use serde_json::{Value, json};

use super::{Result, put, target};

const WARMUP: u64 = 300;
const STOP: u64 = 380;
const END: u64 = 700;
const STOCK_CELLS: usize = 110 * 134 * 2;
type Schedule = BTreeMap<u64, Vec<ControlAction>>;

fn room(snapshot: &mut GameSnapshot, x: i32, y: i32, z: i32, width: i32, depth: i32) {
    for dz in -1..=depth {
        for dx in -1..=width {
            let wall = dx == -1 || dz == -1 || dx == width || dz == depth;
            put(snapshot, BlockPosition([x + dx, y - 1, z + dz]), STONE);
            put(
                snapshot,
                BlockPosition([x + dx, y, z + dz]),
                if wall { STONE } else { AIR },
            );
            if y == 6 {
                if wall {
                    put(
                        snapshot,
                        BlockPosition([x + dx, y + 1, z + dz]),
                        FROSTED_GLASS,
                    );
                } else {
                    put(snapshot, BlockPosition([x + dx, y + 1, z + dz]), AIR);
                }
                put(
                    snapshot,
                    BlockPosition([x + dx, y + 2, z + dz]),
                    FROSTED_GLASS,
                );
            }
        }
    }
}

fn fixture(wide: bool, stock: bool) -> Result<(Game, Schedule, Vec<BlockPosition>)> {
    let count = if wide { "1000" } else { "0" };
    let mut snapshot =
        target::fixture(target::Load::parse("mixed", count, "sync")?, wide)?.snapshot();
    if snapshot.survival.is_none() {
        snapshot.survival = Some(Survival::new(1122));
    }
    let mut water = Vec::new();
    let mut lava = Vec::new();
    let mut feeds = Vec::new();
    let mut outlets = Vec::new();
    let mut draining = Vec::new();
    let mut schedule = Schedule::new();
    let stop = schedule.entry(STOP).or_default();
    for lane in 0..32 {
        let z = -29 + 3 * lane;
        for (x, fluid) in [(-40, &mut water), (22, &mut lava)] {
            room(&mut snapshot, x, 6, z, 8, 1);
            for dx in 0..8 {
                let position = BlockPosition([x + dx, 6, z]);
                fluid.push((position, 64));
                draining.push(position);
            }
            for dx in [0, 7] {
                stop.push(ControlAction::SetWaterOutlet {
                    position: BlockPosition([x + dx, 6, z]),
                    open: true,
                });
            }
        }
        let inlet = BlockPosition([-39, 6, z]);
        feeds.push((inlet, 16));
        stop.push(ControlAction::SetWaterFeed {
            position: inlet,
            units: 0,
        });
    }
    for lane in 0..16 {
        let z = -29 + 3 * lane;
        room(&mut snapshot, -15, 6, z, 8, 1);
        feeds.push((BlockPosition([-15, 6, z]), 16));
        outlets.push(BlockPosition([-8, 6, z]));
        room(&mut snapshot, 6, 6, z, 2, 1);
        feeds.push((BlockPosition([6, 6, z]), 16));
        let position = BlockPosition([7, 6, z]);
        for tick in (0..END).step_by(12) {
            let actions = schedule.entry(tick).or_default();
            if tick != 0 {
                actions.push(ControlAction::EditTerrain(TerrainEdit::Set(BlockEdit {
                    position,
                    state: AIR,
                })));
            }
            actions.push(ControlAction::PourFiniteLava {
                position,
                units: 64,
            });
        }
    }
    for (x, fluid) in [(-90, &mut water), (24, &mut lava)] {
        room(&mut snapshot, x, 10, 52, 110, 134);
        if stock {
            fluid.extend(
                (x..x + 110).flat_map(|x| (52..186).map(move |z| (BlockPosition([x, 10, z]), 64))),
            );
        }
    }
    snapshot.finite_water = Some(FiniteWaterSnapshot {
        supplied: water.iter().map(|(_, units)| u64::from(*units)).sum(),
        volumes: water,
        feeds,
        outlets,
        lava: Some(LavaSnapshot {
            supplied: lava.iter().map(|(_, units)| u64::from(*units)).sum(),
            volumes: lava,
            collected: 0,
            cooled: 0,
            cooling_water: 0,
        }),
        ..FiniteWaterSnapshot::default()
    });
    Ok((Game::restore(snapshot)?, schedule, draining))
}

fn verify(game: &Game, stock: bool) -> (Value, Vec<(BlockPosition, FluidKind, u8)>) {
    let fluids = game.world().finite_water().unwrap();
    let water = fluids.balance();
    let lava = fluids.lava_balance();
    let mut totals = [0, 0];
    let mut static_cells = 0;
    let mut active = Vec::new();
    for (position, kind, units) in fluids.liquid_cells_in_x(i32::MIN, i32::MAX) {
        assert_eq!(game.world().terrain_block(position), Some(AIR));
        totals[usize::from(kind == FluidKind::Lava)] += u64::from(units);
        if position.0[1] == 10 {
            assert_eq!(units, 64);
            static_cells += 1;
        } else {
            active.push((position, kind, units));
        }
    }
    assert_eq!(static_cells, if stock { STOCK_CELLS } else { 0 });
    assert_eq!(
        water.supplied,
        totals[0] + water.collected + water.thin_cutoff + water.cooling_water
    );
    assert_eq!(lava.supplied, totals[1] + lava.collected + lava.cooled);
    (
        json!({"water": water, "lava": lava, "static_cells": static_cells}),
        active,
    )
}

pub fn simulate(directory: &Path) -> Result<()> {
    fs::create_dir_all(directory)?;
    let mut previous = None;
    for stock in [false, true] {
        let (mut game, schedule, draining) = fixture(false, stock)?;
        game.enable_fluid_profile();
        let mut output = BufWriter::new(File::create(directory.join(if stock {
            "large.csv"
        } else {
            "small.csv"
        }))?);
        writeln!(
            output,
            "tick,total_us,contact_us,outlet_us,movement_us,thin_us,volume_visits,water_edits,lava_edits,rocks"
        )?;
        let mut steps = Vec::new();
        let mut drained_at = None;
        let mut reaction_count = 0;
        for tick in 0..END {
            let actions: Vec<_> = schedule
                .get(&tick)
                .into_iter()
                .flatten()
                .copied()
                .map(Action::Control)
                .collect();
            let start = Instant::now();
            let step = game.step(Motion::default(), &actions);
            let elapsed = start.elapsed().as_micros();
            for (action, outcome) in actions.iter().zip(&step.outcomes) {
                assert!(
                    matches!(outcome, Outcome::Control(Ok(_))),
                    "tick {tick}: {action:?} returned {outcome:?}"
                );
            }
            let f = step.fluids;
            reaction_count += f.rock;
            steps.push([f.water, f.lava, f.rock]);
            if f.rock > 0 {
                assert_eq!(f.rock, 16);
                for lane in 0..16 {
                    assert_eq!(
                        game.world()
                            .terrain_block(BlockPosition([7, 6, -29 + lane * 3])),
                        Some(COBBLESTONE)
                    );
                }
            }
            if tick >= STOP
                && drained_at.is_none()
                && draining
                    .iter()
                    .all(|&position| game.world().fluid_at(position).is_none())
            {
                drained_at = Some(tick - STOP + 1);
            }
            if tick % 60 == 0 {
                verify(&game, stock);
            }
            if tick >= WARMUP {
                let p = f.finite;
                writeln!(
                    output,
                    "{tick},{elapsed},{},{},{},{},{},{},{},{}",
                    p.contact_us,
                    p.outlet_us,
                    p.movement_us,
                    p.thin_us,
                    p.volume_visits,
                    f.water,
                    f.lava,
                    f.rock
                )?;
            }
        }
        output.flush()?;
        let (mut report, active) = verify(&game, stock);
        if let Some((before, before_steps, before_drained)) = previous.take() {
            assert_eq!(active, before);
            assert_eq!(steps, before_steps);
            assert_eq!(drained_at, before_drained);
        } else {
            previous = Some((active, steps, drained_at));
        }
        report["drained_after_ticks"] = json!(drained_at);
        report["reaction_count"] = json!(reaction_count);
        report["stop_tick"] = json!(STOP);
        let label = if stock { "large" } else { "small" };
        fs::write(
            directory.join(format!("{label}.json")),
            serde_json::to_vec_pretty(&report)?,
        )?;
        let path = directory.join(format!("{label}.sqlite3"));
        let mut store = WorldStore::open(&path)?;
        store.save(&game)?;
        assert_eq!(store.load()?.unwrap().snapshot(), game.snapshot());
    }
    Ok(())
}

pub fn profile_fixture(directory: &Path) -> Result<()> {
    fs::create_dir_all(directory)?;
    let (game, schedule, _) = fixture(true, true)?;
    WorldStore::open(&directory.join("world.sqlite3"))?.save(&game)?;
    let events: Vec<_> = schedule
        .into_iter()
        .flat_map(|(tick, actions)| {
            actions.into_iter().map(move |action| {
                let (position, operation) = match action {
                    ControlAction::PourFiniteLava { position, units } => {
                        (position, format!("lava-pour:{units}"))
                    }
                    ControlAction::SetWaterFeed { position, units } => {
                        (position, format!("water-feed:{units}"))
                    }
                    ControlAction::SetWaterOutlet {
                        position,
                        open: true,
                    } => (position, "water-outlet-open".to_owned()),
                    ControlAction::EditTerrain(TerrainEdit::Set(edit)) if edit.state == AIR => {
                        (edit.position, "sandbox:air".to_owned())
                    }
                    _ => unreachable!("pressure replay action"),
                };
                (tick, position.0, operation)
            })
        })
        .collect();
    fs::write(directory.join("actions.json"), serde_json::to_vec(&events)?)?;
    Ok(())
}
