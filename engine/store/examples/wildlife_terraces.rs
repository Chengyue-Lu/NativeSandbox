use std::{
    collections::BTreeSet,
    env, fs,
    io::{BufWriter, Write},
    path::PathBuf,
};

use engine_core::{
    AIR, BlockPosition, BlockState, Game, Motion, SECTION_BLOCKS, SectionIndex, SectionStorage,
    WORLD_DAY_TICKS,
    content::{ANDESITE, CLAY, COARSE_DIRT, COBBLESTONE, GLASS, PLANKS, STONE, WOOD_SLAB},
};
use engine_store::WorldStore;
use serde::Serialize;
use serde_json::json;

const SEED: u64 = 1122;
const START: u64 = 2_400;
const TICKS: u64 = 24_000;
const RESUME_WINDOW: u64 = 300;
const SIZE: i32 = 9;
// Floor elevations in half-blocks. Walls create narrow links between the terraces.
const TERRACES: [&[u8; SIZE as usize]; SIZE as usize] = [
    b"22#000#44",
    b"221001234",
    b"#110#1234",
    b"00020122#",
    b"00#121222",
    b"0000110##",
    b"#01112234",
    b"1122#0344",
    b"11#212344",
];

#[derive(Clone, Copy)]
struct Arena {
    origin: [i32; 3],
}

impl Arena {
    fn block(self, x: i32, y: i32, z: i32) -> BlockPosition {
        let [ax, ay, az] = self.origin;
        BlockPosition([ax + x, ay + y, az + z])
    }

    fn floor(self, [x, z]: [i32; 2]) -> Option<u8> {
        let tile = *TERRACES.get(z as usize)?.get(x as usize)?;
        (tile != b'#').then_some(tile.saturating_sub(b'0'))
    }

    fn tile(self, [x, _, z]: [f32; 3]) -> [i32; 2] {
        [
            x.floor() as i32 - self.origin[0],
            z.floor() as i32 - self.origin[2],
        ]
    }

    fn touches_floor(self, feet: [f32; 3]) -> Option<u8> {
        let floor = self.floor(self.tile(feet))?;
        let y = self.origin[1] as f32 + f32::from(floor) * 0.5;
        assert!(
            feet[1] >= y - 0.01,
            "feet below the terrace surface: {feet:?}"
        );
        ((feet[1] - y).abs() < 0.01).then_some(floor)
    }
}

fn make_world() -> Result<(Game, Arena), Box<dyn std::error::Error>> {
    let game = Game::stone_age_world(SEED);
    let [px, _, pz] = game.player().feet.map(|axis| axis.floor() as i32);
    let [x, z] = [px.div_euclid(16) * 16 + 3, pz.div_euclid(16) * 16 + 1];
    let preview = game.terrain_preview().ok_or("missing terrain preview")?;
    let top = (-1..=SIZE + 1)
        .flat_map(|dx| (-1..=SIZE + 5).map(move |dz| [x + dx, z + dz]))
        .filter_map(|[x, z]| preview.geology_surface(x, z).map(|surface| surface.height))
        .max()
        .ok_or("missing terrain under the test site")?;
    let arena = Arena {
        origin: [x, top + 8, z],
    };
    let mut snapshot = game.snapshot();
    let mut put = |position: BlockPosition, state: BlockState| {
        let (section, index) = position.split();
        let cells = snapshot.sections.entry(section).or_insert_with(|| {
            preview.section(section).map_or_else(
                || vec![AIR; SECTION_BLOCKS],
                |data| SectionIndex::all().map(|index| data.get(index)).collect(),
            )
        });
        cells[index.offset()] = state;
    };

    for z in -1..=SIZE {
        for x in -1..=SIZE {
            put(arena.block(x, -1, z), STONE);
            let Some(floor) = arena.floor([x, z]) else {
                for y in 0..4 {
                    let material = if y == 0 { COBBLESTONE } else { GLASS };
                    put(arena.block(x, y, z), material);
                }
                continue;
            };
            let full = i32::from(floor / 2);
            for y in 0..full {
                put(arena.block(x, y, z), ANDESITE);
            }
            if floor % 2 == 1 {
                put(arena.block(x, full, z), WOOD_SLAB);
            } else {
                let layer = [COARSE_DIRT, ANDESITE, CLAY][full as usize];
                put(arena.block(x, full - 1, z), layer);
            }
        }
    }

    // The fixed camera stays outside the roaming area and never becomes part of a crossing.
    for z in SIZE + 3..=SIZE + 5 {
        for x in 3..=5 {
            put(arena.block(x, 7, z), PLANKS);
        }
    }
    let camera = arena.block(4, 8, SIZE + 3);
    snapshot.player.feet = camera.0.map(|axis| axis as f32);
    snapshot.player.feet[0] += 0.5;
    snapshot.player.feet[2] += 0.35;
    snapshot.player.yaw = 0.0;
    snapshot.player.pitch = -0.86;
    snapshot.player.vertical_speed = 0.0;
    snapshot.player.horizontal_motion = [0.0; 2];
    snapshot.tick = START;

    let [cx, cz] = [camera.0[0].div_euclid(16), camera.0[2].div_euclid(16)];
    let surveyed: Vec<_> = (-3..=3)
        .flat_map(|dx| (-3..=3).map(move |dz| [cx + dx, cz + dz]))
        .collect();
    let home = arena.block(4, 1, 4);
    let sheep = |id, at: BlockPosition, next, shorn| {
        json!({
            "id": id, "kind": "sheep", "position": at, "home": home,
            "direction": 0, "age": WORLD_DAY_TICKS, "health": 2,
            "product_at": if shorn { START + TICKS * 2 } else { 0 }, "fed_at": null,
            "roam_after": START + next,
        })
    };
    let mut survival = serde_json::to_value(snapshot.survival.take().ok_or("missing survival")?)?;
    survival["wildlife"] = json!({
        "animals": [sheep(1, arena.block(3, 0, 1), 10, false),
                    sheep(2, arena.block(6, 1, 4), 21, true)],
        "surveyed": surveyed, "sequence": 2,
    });
    survival["vitals"]["spawn"] = json!(camera);
    snapshot.survival = Some(serde_json::from_value(survival)?);
    let game = Game::restore(snapshot)?;
    Ok((game, arena))
}

#[derive(Serialize)]
struct Encounter {
    tick: u64,
    tile: [i32; 2],
    feet: [[f32; 3]; 2],
    both_walking: bool,
    height_span: f32,
    resumed: [bool; 2],
}

fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.into_iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = PathBuf::from(env::args_os().nth(1).ok_or("expected output directory")?);
    fs::create_dir_all(&directory)?;
    let world_path = directory.join("terraces.sqlite3");
    let preview_path = directory.join("near-crossing.sqlite3");
    if world_path.try_exists()? || preview_path.try_exists()? {
        return Err(
            "terraces.sqlite3 already exists; use a new output directory for a fresh run".into(),
        );
    }
    let (game, arena) = make_world()?;
    let mut store = WorldStore::open(&world_path)?;
    store.save(&game)?;
    store.set_display_name("动物台阶交汇测试")?;
    let mut game = store.load()?.ok_or("generated world did not reopen")?;
    let mut trace = BufWriter::new(fs::File::create(directory.join("tracks.csv"))?);
    writeln!(trace, "tick,animal,x,y,z")?;

    let mut heights = [BTreeSet::new(), BTreeSet::new()];
    let mut visited = [BTreeSet::new(), BTreeSet::new()];
    let mut previous = None;
    let mut encounters: Vec<Encounter> = Vec::new();
    let mut close = false;
    let mut stalled = 0;
    let mut longest_stall = 0;
    for tick in 0..=TICKS {
        let now = game.tick();
        let [first, second] = game.survival().ok_or("missing survival")?.animals() else {
            return Err("the test scene must contain exactly two animals".into());
        };
        let poses = [first.pose(now, 0.0), second.pose(now, 0.0)];
        let feet = poses.map(|pose| pose.feet);
        for (index, [x, y, z]) in feet.into_iter().enumerate() {
            let tile = arena.tile([x, y, z]);
            assert!(
                arena.floor(tile).is_some(),
                "animal {} entered a wall or left the arena at {tick}: {tile:?}",
                index + 1
            );
            visited[index].insert(tile);
            heights[index].extend(arena.touches_floor([x, y, z]));
            writeln!(trace, "{tick},{},{x:.5},{y:.5},{z:.5}", index + 1)?;
        }

        let [a, b] = feet;
        let horizontal = (a[0] - b[0]).hypot(a[2] - b[2]);
        let vertical = (a[1] - b[1]).abs();
        let moving = previous.map_or([false; 2], |prev: [[f32; 3]; 2]| {
            std::array::from_fn(|index| distance_squared(feet[index], prev[index]) >= 0.0001)
        });
        if horizontal < 0.74 && vertical < 1.0 && moving.into_iter().any(|moves| moves) && !close {
            close = true;
            encounters.push(Encounter {
                tick,
                tile: arena.tile(std::array::from_fn(|axis| (a[axis] + b[axis]) * 0.5)),
                feet,
                both_walking: moving.into_iter().all(|moves| moves),
                height_span: vertical,
                resumed: [false; 2],
            });
        } else if horizontal >= 1.1 || vertical >= 1.1 {
            close = false;
        }

        for encounter in encounters
            .iter_mut()
            .rev()
            .take_while(|event| tick - event.tick <= RESUME_WINDOW)
        {
            for (index, current) in feet.into_iter().enumerate() {
                encounter.resumed[index] |=
                    distance_squared(current, encounter.feet[index]) >= 0.25;
            }
        }
        if close && poses.iter().all(|pose| pose.stride > 0.65) && moving == [false; 2] {
            stalled += 1;
            longest_stall = longest_stall.max(stalled);
        } else {
            stalled = 0;
        }
        previous = Some(feet);
        if tick < TICKS {
            game.step(Motion::default(), &[]);
        }
    }
    trace.flush()?;

    let completed = encounters
        .iter()
        .filter(|event| event.resumed == [true; 2])
        .count();
    let both_walking = encounters.iter().filter(|event| event.both_walking).count();
    let stepped = encounters
        .iter()
        .filter(|event| event.height_span >= 0.25)
        .count();
    let simultaneous: Vec<_> = encounters
        .iter()
        .filter(|event| event.both_walking && event.tick + RESUME_WINDOW <= TICKS)
        .collect();
    let cells: BTreeSet<_> = encounters.iter().map(|event| event.tile).collect();
    let preview_tick = simultaneous
        .iter()
        .find(|event| event.height_span >= 0.25)
        .map(|event| event.tick.saturating_sub(75));
    if let Some(tick) = preview_tick {
        let mut preview = store.load()?.ok_or("missing starting arena")?;
        for _ in 0..tick {
            preview.step(Motion::default(), &[]);
        }
        let mut preview_store = WorldStore::open(&preview_path)?;
        preview_store.save(&preview)?;
        preview_store.set_display_name("动物台阶交汇测试 · 台阶会车前")?;
    }
    let enough_heights = heights.iter().all(|levels| levels.len() >= 4);
    let report = json!({
        "seed": SEED, "ticks": TICKS, "origin": arena.origin,
        "height_map": TERRACES.map(|row| std::str::from_utf8(row).unwrap()),
        "visited_tiles": visited.map(|cells| cells.len()),
        "visited_half_block_levels": heights,
        "encounter_tiles": cells,
        "encounters": encounters,
        "both_walking_encounters": both_walking,
        "resumed_encounters": completed,
        "different_height_encounters": stepped,
        "preview_tick": preview_tick,
        "longest_stall_ticks": longest_stall,
    });
    fs::write(
        directory.join("verified.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!(
        "{} encounters in {} tiles, {} with both moving, {} resumed, longest stall {} ticks",
        encounters.len(),
        cells.len(),
        both_walking,
        completed,
        longest_stall
    );

    assert!(
        enough_heights,
        "a walker missed most of the elevation levels"
    );
    assert!(
        cells.len() >= 4 && simultaneous.len() >= 3 && completed >= 4 && preview_tick.is_some(),
        "insufficient roaming coverage"
    );
    assert!(
        simultaneous.iter().all(|event| event.resumed == [true; 2]),
        "an encounter with both animals moving failed to clear"
    );
    assert!(longest_stall < 20, "the pair got stuck while walking");
    Ok(())
}
