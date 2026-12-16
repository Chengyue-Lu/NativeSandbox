use std::{env, fs, path::Path, str::FromStr, time::Instant};

use engine_core::{
    AIR, BlockPosition, BlockState, Game, GameSnapshot, Motion, SECTION_BLOCKS, SectionPosition,
    Survival,
    content::{DIRT, FURNACE, GRASS, Item, LEAVES, LOG, STONE, STONE_BOUND_CHEST, Stack},
};
use engine_store::WorldStore;
use serde_json::{Value, json};

#[path = "support/finite_pressure.rs"]
mod finite_pressure;
#[path = "support/generator.rs"]
mod generator;
#[path = "support/runtime_pressure.rs"]
mod runtime_pressure;
#[path = "support/target.rs"]
mod target;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy)]
enum Work {
    Active,
    Blocked,
    Idle,
}

impl FromStr for Work {
    type Err = &'static str;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        match value {
            "active" => Ok(Self::Active),
            "blocked" => Ok(Self::Blocked),
            "idle" => Ok(Self::Idle),
            _ => Err("expected active, blocked or idle"),
        }
    }
}

fn put(snapshot: &mut GameSnapshot, position: BlockPosition, state: BlockState) {
    let (section, index) = position.split();
    snapshot.sections.get_mut(&section).unwrap()[index.offset()] = state;
}

fn fixture(count: usize, machines: usize, work: Work) -> Result<(Game, Vec<BlockPosition>)> {
    let mut snapshot = Game::courtyard().snapshot();
    snapshot.sections.clear();
    snapshot.relays.clear();
    snapshot.player.feet = [8.5, 1.0, 8.5];
    snapshot.player.yaw = std::f32::consts::FRAC_PI_2;
    snapshot.player.pitch = -0.12;
    for index in 0..count as i32 {
        let section = SectionPosition::new([index % 10, 0, index / 10]).unwrap();
        let mut cells = vec![AIR; SECTION_BLOCKS];
        for z in 0..16 {
            for x in 0..16 {
                let offset = x + 16 * z;
                cells[offset] = if z == 8 { STONE } else { GRASS };
                if z <= 4 || z >= 12 {
                    match (index as usize + x + 3 * z) % 11 {
                        0 => cells[offset + 256] = DIRT,
                        1 => cells[offset + 256] = STONE,
                        2 if x.is_multiple_of(3) => {
                            cells[offset + 256] = LOG;
                            cells[offset + 512] = LEAVES;
                        }
                        _ => {}
                    }
                }
            }
        }
        snapshot.sections.insert(section, cells);
    }
    let mut positions = Vec::new();
    if machines != 0 {
        let mut furnaces = Vec::new();
        let mut bins = Vec::new();
        let capacity = Item::Iron.capacity();
        for index in 0..machines as i32 {
            let furnace = BlockPosition([2 + index % 32 * 4, 1, 16 + index / 32 * 3]);
            let bin = furnace.checked_offset([1, 0, 0]).unwrap();
            put(&mut snapshot, furnace, FURNACE);
            put(&mut snapshot, bin, STONE_BOUND_CHEST);
            positions.push(furnace);
            let output = if matches!(work, Work::Blocked) {
                capacity
            } else {
                0
            };
            furnaces.push(json!({
                "position": furnace, "input": if matches!(work, Work::Idle) { 0 } else { 64 },
                "fuel": if matches!(work, Work::Idle) { None } else { Some(Stack::new(Item::Coal, 4)) },
                "output": output, "heat_left": 0, "progress": 0,
            }));
            bins.push(json!({"position":bin, "ingots":output, "cooldown":0}));
        }
        let mut survival = serde_json::to_value(Survival::new(1122))?;
        survival["furnaces"] = json!(furnaces);
        survival["bins"] = json!(bins);
        snapshot.survival = Some(serde_json::from_value(survival)?);
    }
    Ok((Game::restore(snapshot)?, positions))
}

fn fresh_store(path: &Path) -> Result<WorldStore> {
    fs::File::create_new(path)?;
    WorldStore::open(path)
}

fn save_runs(path: &Path, count: usize) -> Result<()> {
    let (game, _) = fixture(count, 0, Work::Idle)?;
    let mut store = fresh_store(path)?;
    store.save(&game)?;
    let mut edited = game.snapshot();
    for states in edited.sections.values_mut().take(16) {
        states[0] = STONE;
    }
    let edited = Game::restore(edited)?;
    for (case, world, changed) in [("unchanged", game, 0), ("edited", edited, 16)] {
        assert_eq!(world.world().section_positions().count(), count);
        store.save(&world)?;
        let stats = store.last_save().unwrap();
        assert_eq!(stats.encoded_sections, count);
        assert_eq!(stats.changed_section_rows, changed);
        let mut wal_path = path.as_os_str().to_owned();
        wal_path.push("-wal");
        let wal_bytes = fs::metadata(wal_path)?.len();
        let start = Instant::now();
        let reopened = WorldStore::open(path)?
            .load()?
            .ok_or("missing saved world")?;
        let reopen_us = start.elapsed().as_micros() as u64;
        assert_eq!(reopened.snapshot(), world.snapshot());
        println!(
            "{}",
            json!({"case":case, "sections":count, "save":stats, "reopen_us":reopen_us, "wal_bytes":wal_bytes})
        );
    }
    Ok(())
}

fn simulate(machines: usize, work: Work) -> Result<Value> {
    let (mut game, positions) = fixture(50, machines, work)?;
    for _ in 0..300 {
        game.step(Motion::default(), &[]);
    }
    let mut samples_ns = Vec::with_capacity(1_200);
    for _ in 0..1_200 {
        let start = Instant::now();
        game.step(Motion::default(), &[]);
        samples_ns.push(start.elapsed().as_nanos() as u64);
    }
    let mut produced = 0;
    let survival = game.survival().unwrap();
    for position in positions {
        let furnace = survival.furnace(position).unwrap();
        let bin = survival
            .output_bin(position.checked_offset([1, 0, 0]).unwrap())
            .unwrap();
        let capacity = Item::Iron.capacity();
        let iron = furnace.output + bin.ingots();
        match work {
            Work::Active => {
                assert_eq!(furnace.input_count() + iron, 64);
                assert_eq!(iron, 1_500 / engine_core::Furnace::REQUIRED_TICKS);
                produced += usize::from(iron);
            }
            Work::Blocked => assert_eq!(
                (furnace.input_count(), furnace.output, bin.ingots()),
                (64, capacity, capacity)
            ),
            Work::Idle => assert_eq!((furnace.input_count(), iron), (0, 0)),
        }
    }
    Ok(json!({"machines":machines, "ticks":game.tick(), "produced":produced, "tick_ns":samples_ns}))
}

fn main() -> Result<()> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    let values: Vec<_> = arguments.iter().map(String::as_str).collect();
    match values.as_slice() {
        ["fixture", file, machines @ ("0" | "64")] => {
            let (game, _) = fixture(50, machines.parse()?, Work::Active)?;
            fresh_store(Path::new(file))?.save(&game)?;
        }
        ["save", file, count @ ("50" | "200" | "500")] => save_runs(Path::new(file), count.parse()?)?,
        ["sim", count @ ("1" | "64" | "256"), work] => {
            println!("{}", simulate(count.parse()?, work.parse()?)?);
        }
        ["target-fixture", file, load, count, timing] => {
            let config = target::Load::parse(load, count, timing)?;
            fresh_store(Path::new(file))?.save(&target::fixture(config, true)?)?;
        }
        ["target-fixture", file, "chests", count, timing, kind, quantity] => {
            let config = target::Load::parse("chests", count, timing)?.scaled(kind, quantity.parse()?)?;
            fresh_store(Path::new(file))?.save(&target::fixture(config, true)?)?;
        }
        ["runtime-fixture", file, name] => {
            let game = runtime_pressure::fixture_for(name)?;
            println!("{}", json!({"tick": game.tick(), "feet": game.player().feet}));
            fresh_store(Path::new(file))?.save(&game)?;
        }
        ["target-stream", file] => {
            fresh_store(Path::new(file))?.save(&Game::streaming_world(1122))?;
        }
        ["generator-stage", file, stage @ ("before" | "formed" | "harvested" | "regrown")] => {
            let (game, summary) = generator::frame(stage)?;
            fresh_store(Path::new(file))?.save(&game)?;
            println!("{summary}");
        }
        ["terrain-script", through_tick, count @ ("0" | "500" | "1000")] => {
            println!("{}", target::terrain_script(through_tick.parse()?, count.parse()?, false, 0));
        }
        ["terrain-script", through_tick, count @ ("500" | "1000"), "chests", area] => {
            println!("{}", target::terrain_script(through_tick.parse()?, count.parse()?, true, area.parse()?));
        }
        ["target-sim", load, count, timing] => {
            println!("{}", target::simulate(target::Load::parse(load, count, timing)?)?);
        }
        ["finite-sim", directory] => finite_pressure::simulate(Path::new(directory))?,
        ["finite-profile", directory] => finite_pressure::profile_fixture(Path::new(directory))?,
        ["check", file] => {
            let game = WorldStore::open(Path::new(file))?.load()?.ok_or("missing saved world")?;
            println!("{}", json!({
                "tick": game.tick(),
                "sections": game.world().section_positions().count(),
                "streaming": game.is_streaming(),
            }));
        }
        _ => return Err("usage: baseline fixture FILE 0|64 | save FILE 50|200|500 | sim 1|64|256 active|blocked|idle | target-fixture FILE LOAD COUNT TIMING | target-sim LOAD COUNT TIMING | target-stream FILE | runtime-fixture FILE NAME | terrain-script END_TICK COUNT | finite-sim DIRECTORY | finite-profile DIRECTORY | check FILE".into()),
    }
    Ok(())
}
