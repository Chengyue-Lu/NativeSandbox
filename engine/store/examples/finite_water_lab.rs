use std::{env, fs, path::Path};

use engine_core::{
    AIR, Action, BlockPosition, BlockState, ControlAction, FiniteWaterSnapshot, Game, GameSnapshot,
    MIN_FLOWING_WATER, Motion, Outcome, SECTION_BLOCKS, SectionPosition, WATER_CAPACITY,
    WATER_UNITS_PER_DOSE, WaterBalance,
    content::{FROSTED_GLASS, STONE},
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
    let actual: u64 = water
        .cells_in_x(0, 31)
        .map(|(position, units)| {
            assert_eq!(game.world().block(position), Some(AIR));
            u64::from(units)
        })
        .sum();
    assert_eq!(
        balance.supplied,
        balance.collected + balance.thin_cutoff + actual
    );
    assert_eq!(balance.stored, actual);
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
    println!("{report:#}");
    Ok(())
}
