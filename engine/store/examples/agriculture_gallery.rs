use std::{env, f32::consts::PI, fs, path::Path};

use engine_core::{
    AIR, BlockPosition, BlockState, CropKind, Game, GameSnapshot, SECTION_BLOCKS, SeedLine,
    Survival, WORLD_DAY_TICKS, content::*,
};
use engine_store::WorldStore;
use serde_json::json;

const FLOWERS: [BlockState; 6] = [DANDELION, POPPY, DAISY, CORNFLOWER, IRIS, GENTIAN];
const SAPLINGS: [BlockState; 6] = [
    OAK_SAPLING,
    BIRCH_SAPLING,
    SPRUCE_SAPLING,
    POPLAR_SAPLING,
    APPLE_SAPLING,
    ACACIA_SAPLING,
];
const COVER: [BlockState; 3] = [WILD_GRASS, FERN, BUSH];

fn put(snapshot: &mut GameSnapshot, position: BlockPosition, state: BlockState) {
    let (section, index) = position.split();
    snapshot
        .sections
        .entry(section)
        .or_insert_with(|| vec![AIR; SECTION_BLOCKS])[index.offset()] = state;
}

fn sample_x(count: usize, column: usize) -> i32 {
    10 + count as i32 - 1 - column as i32 * 2
}

fn display_row(snapshot: &mut GameSnapshot, z: i32, blocks: &[BlockState]) {
    for (column, &state) in blocks.iter().enumerate() {
        put(
            snapshot,
            BlockPosition([sample_x(blocks.len(), column), 1, z]),
            state,
        );
    }
}

fn camera(snapshot: &mut GameSnapshot, y: f32, z: f32, pitch: f32) {
    snapshot.player.feet = [10.5, y, z];
    snapshot.player.yaw = PI;
    snapshot.player.pitch = pitch;
}

fn save(snapshot: GameSnapshot, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let game = Game::restore(snapshot)?;
    fs::File::create_new(path)?;
    let mut store = WorldStore::open(path)?;
    store.save(&game)?;
    assert_eq!(
        game.snapshot(),
        store.load()?.ok_or("gallery save missing")?.snapshot()
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let world = args.next().ok_or("expected new gallery world path")?;
    let frames = args.next().ok_or("expected a capture directory")?;
    let world = Path::new(&world);
    let frames = Path::new(&frames);
    fs::create_dir_all(
        world
            .parent()
            .ok_or("world path needs a parent directory")?,
    )?;
    fs::create_dir_all(frames)?;

    let mut snapshot = Game::courtyard().snapshot();
    snapshot.sections.clear();
    snapshot.relays.clear();
    snapshot.relay_enabled = false;
    let mut mode = serde_json::to_value(Survival::new(1122))?;
    // Keep labelled specimens available in the bag as well as on the seed benches.
    let seed_stack = |crop: CropKind| {
        if crop.planting_item() == Item::Seeds {
            Stack::seeds(SeedLine::standard(crop), 1)
        } else {
            Stack::new(crop.planting_item(), 1)
        }
    };
    for (slot, crop) in CropKind::ALL.into_iter().enumerate() {
        mode["inventory"]["slots"][slot] = json!(seed_stack(crop));
    }
    let mut samples = Vec::new();
    let mut drops = Vec::new();
    let mut coordinates = Vec::new();
    let mut irrigation = Vec::new();

    for z in -4..116 {
        for x in 0..=20 {
            let surface = if x <= 3 || x >= 17 || z < 7 || z % 16 == 0 {
                PLANKS
            } else {
                GRASS
            };
            put(&mut snapshot, BlockPosition([x, -1, z]), DIRT);
            put(&mut snapshot, BlockPosition([x, 0, z]), surface);
        }
    }
    display_row(&mut snapshot, 10, &FLOWERS);
    display_row(&mut snapshot, 26, &SAPLINGS);
    display_row(&mut snapshot, 38, &COVER);
    for (row, states) in [
        [FARMLAND, FARMLAND_DAMP, FARMLAND_WET],
        [
            DEGRADED_FARMLAND,
            DEGRADED_FARMLAND + 1,
            DEGRADED_FARMLAND + 4,
        ],
    ]
    .into_iter()
    .enumerate()
    {
        for (column, state) in states.into_iter().enumerate() {
            let x = 13 - column as i32 * 3;
            let z = 42 + row as i32 * 3;
            for dx in 0..2 {
                for dz in 0..2 {
                    put(&mut snapshot, BlockPosition([x + dx, 0, z + dz]), state);
                }
            }
        }
    }

    let mut viewpoints = vec![
        ("flowers".to_owned(), 1.0, 4.5, -0.18),
        ("saplings".to_owned(), 1.0, 20.5, -0.18),
        ("ground_cover".to_owned(), 1.0, 34.3, -0.26),
        ("farmland".to_owned(), 5.2, 39.0, -0.84),
    ];
    for (row, crops) in CropKind::ALL.chunks(5).enumerate() {
        let z = 52 + row as i32 * 16;
        for (column, &crop) in crops.iter().enumerate() {
            let x = sample_x(crops.len(), column);
            let [wild, sprout, _, mature] = crop.blocks();
            let plant = |z| BlockPosition([x, 1, z]);
            let line = SeedLine::standard(crop);
            put(&mut snapshot, plant(z), wild);
            for (offset, state) in [(2, sprout), (4, mature)] {
                let root = BlockPosition([x, 0, z + offset]);
                put(&mut snapshot, root, FARMLAND);
                if crop.requires_adjacent_water() {
                    let water = BlockPosition([x + 1, 0, z + offset]);
                    put(&mut snapshot, water, SPRING);
                    irrigation.push(water);
                }
                put(&mut snapshot, plant(z + offset), state);
                let mature_age = if crop == CropKind::Wheat {
                    480
                } else {
                    WORLD_DAY_TICKS / 4
                };
                let age = if state == mature { mature_age } else { 0 };
                samples.push(json!({"position": plant(z + offset), "age": age, "line": line}));
            }
            put(&mut snapshot, BlockPosition([x, 1, z - 3]), PLANKS);
            let seed = BlockPosition([x, 2, z - 3]);
            drops.push(json!({"position": seed, "stack": seed_stack(crop), "lockout": 0, "animation_seed": 0}));
            coordinates.push(json!({"crop": crop.label(), "wild": plant(z), "sprout": plant(z + 2), "mature": plant(z + 4), "seed": seed}));
        }
        viewpoints.push((format!("crops_{}", row + 1), 4.7, z as f32 - 3.2, -0.61));
        viewpoints.push((format!("seeds_{}", row + 1), 1.45, z as f32 - 7.5, -0.15));
    }
    mode["crops"] = json!(samples);
    mode["drop_sequence"] = json!(drops.len());
    mode["drops"] = json!(drops);
    snapshot.survival = Some(serde_json::from_value::<Survival>(mode)?);
    camera(&mut snapshot, 1.0, 4.5, -0.18);
    save(snapshot, world)?;
    let original = WorldStore::open(world)?
        .load()?
        .ok_or("gallery save missing")?;
    assert_eq!(irrigation.len(), 4);
    for water in irrigation {
        assert_eq!(original.world().block(water), Some(SPRING));
        let bed = water.checked_offset([0, -1, 0]).unwrap();
        assert_eq!(original.world().block(bed), Some(DIRT));
    }
    for (name, y, z, pitch) in viewpoints {
        let mut sample = original.snapshot();
        camera(&mut sample, y, z, pitch);
        save(sample, &frames.join(format!("{name}.sqlite3")))?;
    }
    for (name, x, y, z, pitch) in [
        ("irrigation", 7.5, 1.0, 52.4, -0.86),
        ("watermelon", 11.5, 1.2, 85.6, -0.59),
    ] {
        let mut sample = original.snapshot();
        camera(&mut sample, y, z, pitch);
        sample.player.feet[0] = x;
        save(sample, &frames.join(format!("{name}.sqlite3")))?;
    }
    fs::write(
        frames.join("positions.json"),
        serde_json::to_vec_pretty(&coordinates)?,
    )?;
    Ok(())
}
