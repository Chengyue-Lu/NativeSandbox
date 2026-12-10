use super::*;
use engine_core::{
    Action, BlockSample, ControlAction, Motion, Outcome, SmelterModule, content::MODULE_SMELTER,
};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self(env::temp_dir().join(format!(
            "native-sandbox-p1-{}-{unique}.sqlite3",
            std::process::id()
        )))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let mut path = self.0.as_os_str().to_owned();
            path.push(suffix);
            let _ = fs::remove_file(path);
        }
    }
}

fn change_world(game: &mut Game) {
    game.step(Motion::default(), &[Action::ToggleRelay, Action::Place(3)]);
    game.step(
        Motion {
            right: 1.0,
            ..Motion::default()
        },
        &[],
    );
}

#[test]
fn inline_legacy_liquids_upgrade_to_separate_section_data() {
    use engine_core::{
        SECTION_BLOCKS,
        content::{KELP, LAVA_SOURCE, SPRING},
    };

    let file = Scratch::new();
    let mut snapshot = Game::courtyard().snapshot();
    let points = [
        BlockPosition([2, 1, 7]),
        BlockPosition([3, 1, 7]),
        BlockPosition([4, 1, 7]),
    ];
    let section = points[0].split().0;
    for (at, state) in points.into_iter().zip([SPRING, LAVA_SOURCE, KELP]) {
        snapshot.sections.get_mut(&section).unwrap()[at.split().1.offset()] = state;
    }
    let game = Game::restore(snapshot).unwrap();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();

    let snapshot = game.snapshot();
    let mut palette = Vec::new();
    let mut indices = BTreeMap::new();
    let cells: Vec<u8> = snapshot.sections[&section]
        .iter()
        .map(|&state| palette_index(state, &mut palette, &mut indices).unwrap())
        .collect();
    assert_eq!(cells.len(), SECTION_BLOCKS);
    let legacy = serde_json::json!({"palette": palette, "cells": cells});
    let [x, y, z] = section.coordinates();
    store
        .connection
        .execute(
            "UPDATE section SET data=? WHERE x=? AND y=? AND z=?",
            params![legacy.to_string(), x, y, z],
        )
        .unwrap();
    store
        .connection
        .pragma_update(None, "user_version", 1)
        .unwrap();
    drop(store);

    let mut store = WorldStore::open(&file.0).unwrap();
    let restored = store.load().unwrap().unwrap();
    assert_eq!(restored.snapshot(), snapshot);
    store.save(&restored).unwrap();
    let version: i64 = store
        .connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, SECTION_SCHEMA_VERSION);
    let data: String = store
        .connection
        .query_row(
            "SELECT data FROM section WHERE x=? AND y=? AND z=?",
            params![x, y, z],
            |row| row.get(0),
        )
        .unwrap();
    let separated: SectionData = serde_json::from_str(&data).unwrap();
    assert_eq!(separated.liquids.len(), 3);
    for (at, terrain) in points.into_iter().zip([AIR, AIR, KELP]) {
        assert_eq!(
            separated.palette[usize::from(separated.cells[at.split().1.offset()])],
            block_name(terrain).unwrap()
        );
    }
    assert_eq!(store.load().unwrap().unwrap().snapshot(), snapshot);
}

#[test]
fn a_legacy_finite_water_save_scales_the_volume_and_ledger_together() {
    use engine_core::{WATER_CAPACITY, WATER_UNITS_PER_DOSE};

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&Game::courtyard()).unwrap();
    let at = BlockPosition([2, 2, 7]);
    let mut data: serde_json::Value = serde_json::from_str(
        &store
            .connection
            .query_row::<String, _, _>("SELECT metadata FROM world", [], |row| row.get(0))
            .unwrap(),
    )
    .unwrap();
    data["finite_water"] = serde_json::json!({
        "volumes": [[at.0, 5]], "feeds": [], "outlets": [], "supplied": 6, "collected": 1,
    });
    store
        .connection
        .execute("UPDATE world SET metadata=?", [data.to_string()])
        .unwrap();
    let game = store.load().unwrap().unwrap();
    let water = game.world().finite_water().unwrap();
    assert_eq!(water.units(at), 5 * WATER_UNITS_PER_DOSE);
    assert_eq!(
        water.balance().supplied,
        6 * u64::from(WATER_UNITS_PER_DOSE)
    );
    assert_eq!(water.balance().collected, u64::from(WATER_UNITS_PER_DOSE));
    assert_eq!(water.balance().thin_cutoff, 0);
    store.save(&game).unwrap();
    let version: i64 = store
        .connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, FINITE_WATER_SCHEMA_VERSION);
    let restored = store.load().unwrap().unwrap();
    assert_eq!(
        restored
            .world()
            .finite_water()
            .unwrap()
            .balance()
            .units_per_cell,
        WATER_CAPACITY
    );
    assert_eq!(restored.snapshot(), game.snapshot());
}

#[test]
fn airborne_player_resumes_with_the_same_jump_momentum_after_save() {
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    let mut game = Game::runtime_lab();
    game.step(
        Motion {
            forward: 1.0,
            jump: true,
            sprint: true,
            ..Motion::default()
        },
        &[],
    );
    assert!(game.player().vertical_speed > 0.0);
    assert!(game.player().horizontal_motion[1] < 0.0);
    store.save(&game).unwrap();
    let mut resumed = store.load().unwrap().unwrap();
    assert_eq!(resumed.player(), game.player());
    game.step(Motion::default(), &[]);
    resumed.step(Motion::default(), &[]);
    assert_eq!(resumed.player(), game.player());
}

#[test]
fn map_tiles_and_pin_are_saved_with_the_world_revision() {
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    let game = Game::runtime_lab();
    store.save(&game).unwrap();
    assert!(store.load_map().unwrap().tiles.is_empty());

    let mut stale = WorldStore::open(&file.0).unwrap();
    let tile = [13; MAP_TILE_BYTES];
    store
        .save_with_map(
            &game,
            std::iter::once(([-2, 1], &tile)),
            Some(Some([-23, 28])),
        )
        .unwrap();
    assert!(
        stale
            .save_with_map(&game, std::iter::empty(), Some(None))
            .is_err()
    );
    store.save(&game).unwrap();
    drop(store);

    let mut reopened = WorldStore::open(&file.0).unwrap();
    let archive = reopened.load_map().unwrap();
    assert_eq!(archive.pin, Some([-23, 28]));
    assert_eq!(archive.tiles[&[-2, 1]], tile);
    reopened
        .save_with_map(&game, std::iter::empty(), Some(None))
        .unwrap();
    assert!(reopened.load_map().unwrap().pin.is_none());
}

#[test]
fn named_map_markers_migrate_legacy_pin_and_save_with_the_world_revision() {
    let scratch = Scratch::new();
    let game = Game::runtime_lab();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store
        .save_with_map(&game, std::iter::empty(), Some(Some([-23, 28])))
        .unwrap();
    let archive = store.load_map().unwrap();
    assert_eq!(archive.pin, Some([-23, 28]));
    assert_eq!(archive.markers[&[-23, 28]].name, "Waypoint");
    let mut markers = archive.markers;
    markers.insert(
        [-23, 28],
        MapMarker {
            name: "河边营地".into(),
            note: "窑口旁".into(),
        },
    );
    markers.insert(
        [44, 18],
        MapMarker {
            name: "草甸种源".into(),
            note: "野生洋葱".into(),
        },
    );
    let mut stale = WorldStore::open(&scratch.0).unwrap();
    let tile = [81; MAP_TILE_BYTES];
    store
        .save_with_map_markers(
            &game,
            std::iter::once(([2, 1], &tile)),
            Some(MapMarkerChanges {
                selected: Some([44, 18]),
                markers: &markers,
            }),
        )
        .unwrap();
    assert!(
        stale
            .save_with_map_markers(
                &game,
                std::iter::empty(),
                Some(MapMarkerChanges {
                    selected: None,
                    markers: &BTreeMap::new(),
                })
            )
            .is_err()
    );

    let mut reopened = WorldStore::open(&scratch.0).unwrap();
    let archive = reopened.load_map().unwrap();
    assert_eq!(archive.markers, markers);
    assert_eq!(archive.pin, Some([44, 18]));
    assert_eq!(archive.tiles[&[2, 1]], tile);
    markers.remove(&[44, 18]);
    reopened
        .save_with_map_markers(
            &game,
            std::iter::empty(),
            Some(MapMarkerChanges {
                selected: None,
                markers: &markers,
            }),
        )
        .unwrap();
    reopened.save(&game).unwrap();
    let archive = reopened.load_map().unwrap();
    assert_eq!(archive.markers, markers);
    assert_eq!(archive.pin, None);
    assert_eq!(archive.tiles[&[2, 1]], tile);
}

#[test]
fn round_trip_persists_edits_player_rules_and_relay_count() {
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    assert!(store.load().unwrap().is_none());
    let mut game = Game::courtyard();
    game.step(Motion::default(), &[]);
    change_world(&mut game);
    assert_eq!(store.save(&game).unwrap(), 1);
    drop(store);
    assert_eq!(
        WorldStore::open(&file.0)
            .unwrap()
            .load()
            .unwrap()
            .unwrap()
            .snapshot(),
        game.snapshot()
    );
}

#[test]
fn player_drop_reopens_with_its_fractional_position() {
    let file = Scratch::new();
    let mut game = Game::runtime_lab();
    game.step(
        Motion::default(),
        &[Action::Survival(engine_core::SurvivalAction::Drop(0))],
    );
    let drop = game.survival().unwrap().drops()[0];
    assert_ne!(drop.center()[2], drop.position.0[2] as f32 + 0.5);
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let reopened = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert_eq!(reopened.survival().unwrap().drops(), &[drop]);
}

#[test]
fn fluid_queue_reopens_and_contact_rock_uses_the_harvest_lifecycle() {
    use engine_core::{
        BlockEdit, SoundCue, TerrainEdit, WorldSound,
        content::{COBBLESTONE, FluidKind, Item, LAVA_SOURCE, SPRING, STONE},
    };
    let lava = BlockPosition([11, 1, 11]);
    let contact = BlockPosition([12, 1, 11]);
    let spring = BlockPosition([13, 1, 11]);
    let cap = BlockPosition([11, 2, 11]);
    let set = |position, state| {
        Action::Control(ControlAction::EditTerrain(TerrainEdit::Set(BlockEdit {
            position,
            state,
        })))
    };
    let harvest =
        |position| Action::Control(ControlAction::EditTerrain(TerrainEdit::Harvest(position)));
    let mut game = Game::runtime_lab();
    game.step(Motion::default(), &[set(lava, LAVA_SOURCE)]);
    for _ in 0..5 {
        game.step(Motion::default(), &[]);
    }
    assert_eq!(game.world().block(contact), Some(engine_core::AIR));
    let file = Scratch::new();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut reopened = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    for _ in 0..30 {
        game.step(Motion::default(), &[]);
        reopened.step(Motion::default(), &[]);
    }
    assert_eq!(game.snapshot(), reopened.snapshot());
    assert_eq!(
        reopened.world().block(contact).and_then(FluidKind::flowing),
        Some(FluidKind::Lava)
    );
    reopened.step(Motion::default(), &[set(spring, SPRING)]);
    let reaction = reopened.step(Motion::default(), &[]);
    assert_eq!(reaction.fluids.rock, 1);
    assert_eq!(
        reaction.sounds,
        [WorldSound {
            position: contact,
            cue: SoundCue::Fizz
        }]
    );
    assert_eq!(reopened.world().block(contact), Some(COBBLESTONE));
    let removed = reopened.step(
        Motion::default(),
        &[harvest(contact), set(cap, STONE), harvest(cap)],
    );
    assert_eq!((removed.terrain_placed, removed.terrain_removed), (1, 2));
    assert_eq!((removed.drops_spawned, removed.drops_burned), (2, 0));
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&reopened).unwrap();
    let midair = store.load().unwrap().unwrap();
    assert_eq!(midair.snapshot(), reopened.snapshot());
    assert!(
        midair
            .survival()
            .unwrap()
            .drops()
            .iter()
            .all(|drop| drop.flying_center(0.5).is_some())
    );
    let mut reopened = midair;
    let at = reopened
        .survival()
        .unwrap()
        .drops()
        .iter()
        .find(|drop| drop.stack.item == Item::Stone)
        .unwrap()
        .position;
    let above = at.checked_offset([0, 1, 0]).unwrap();
    let burned = reopened.step(
        Motion::default(),
        &[set(at, LAVA_SOURCE), set(above, LAVA_SOURCE)],
    );
    assert_eq!(burned.drops_burned, 1);
    assert_eq!(
        reopened.survival().unwrap().drops()[0].stack.item,
        Item::Cobblestone
    );
}

#[test]
fn fire_spreads_after_reopening_and_water_stops_it() {
    use engine_core::content::{FIRE, PLANKS, SPRING};
    use engine_core::{AIR, BlockEdit, BlockPosition, TerrainEdit};

    let mut game = Game::runtime_lab();
    let ignition = BlockPosition([10, 1, 12]);
    let fuel = BlockPosition([11, 1, 12]);
    let source = BlockPosition([10, 2, 12]);
    let edit = |position, state| {
        Action::Control(ControlAction::EditTerrain(TerrainEdit::Set(BlockEdit {
            position,
            state,
        })))
    };
    let mut deck = vec![edit(ignition, FIRE)];
    for x in 11..=13 {
        for z in 10..=14 {
            deck.push(edit(BlockPosition([x, 1, z]), PLANKS));
        }
    }
    game.step(Motion::default(), &deck);
    assert_eq!(game.world().block(fuel), Some(PLANKS));
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    assert_eq!(game.snapshot(), reopened.snapshot());

    for _ in 0..29 {
        assert_eq!(reopened.step(Motion::default(), &[]).fire.spread, 0);
    }
    assert_eq!(reopened.world().block(fuel), Some(PLANKS));
    let until_spread =
        |game: &mut Game| (0..400).find(|_| game.step(Motion::default(), &[]).fire.spread > 0);
    let delay = until_spread(&mut reopened).expect("deck eventually catches fire");
    for _ in 0..29 {
        game.step(Motion::default(), &[]);
    }
    assert_eq!(until_spread(&mut game), Some(delay));
    assert_eq!(game.snapshot(), reopened.snapshot());
    store.save(&reopened).unwrap();
    let restored = store.load().unwrap().unwrap();
    assert_eq!(reopened.snapshot(), restored.snapshot());
    let mut reopened = restored;

    let mut wet = 0;
    let mut natural = Game::restore(reopened.snapshot()).unwrap();
    reopened.step(Motion::default(), &[edit(source, SPRING)]);
    for _ in 0..80 {
        wet += reopened.step(Motion::default(), &[]).fire.extinguished;
    }
    assert!(wet > 0);
    assert_ne!(reopened.world().block(ignition), Some(FIRE));

    let expired: usize = (0..1_500)
        .map(|_| natural.step(Motion::default(), &[]).fire.expired)
        .sum();
    assert!(expired > 0);
    assert_eq!(natural.world().block(ignition), Some(AIR));
}

#[test]
fn cobblestone_appears_in_the_due_lava_gap_instead_of_consuming_the_source() {
    use engine_core::{
        BlockEdit, TerrainEdit,
        content::{COBBLESTONE, LAVA_SOURCE, SPRING, STONE},
    };
    let mut game = Game::runtime_lab();
    let water = BlockPosition([3, 1, 12]);
    let gap = BlockPosition([4, 1, 12]);
    let lava = BlockPosition([5, 1, 12]);
    let set = |position, state| {
        Action::Control(ControlAction::EditTerrain(TerrainEdit::Set(BlockEdit {
            position,
            state,
        })))
    };
    let mut walls = vec![
        set(BlockPosition([2, 1, 12]), STONE),
        set(BlockPosition([6, 1, 12]), STONE),
        set(lava, LAVA_SOURCE),
    ];
    for x in 3..=5 {
        walls.push(set(BlockPosition([x, 1, 11]), STONE));
        walls.push(set(BlockPosition([x, 1, 13]), STONE));
    }
    game.step(Motion::default(), &walls);
    for _ in 0..29 {
        game.step(Motion::default(), &[]);
    }
    assert_eq!(game.tick(), 30);
    assert_eq!(game.world().block(gap), Some(engine_core::AIR));
    // Both fluids can now enter the gap, but the already-scheduled lava arrival is due.
    game.step(Motion::default(), &[set(water, SPRING)]);
    game.step(Motion::default(), &[]);
    game.step(Motion::default(), &[]);
    assert_eq!(game.world().block(gap), Some(COBBLESTONE));
    assert_eq!(game.world().block(lava), Some(LAVA_SOURCE));
    assert_eq!(game.world().block(water), Some(SPRING));
}

#[test]
fn saves_write_only_changed_or_removed_sections() {
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    let mut game = Game::courtyard();
    store.save(&game).unwrap();

    let baseline = store.connection.total_changes();
    assert_eq!(store.save(&game).unwrap(), 2);
    assert_eq!(store.connection.total_changes() - baseline, 1);
    let unchanged = store.last_save().unwrap();
    assert_eq!(unchanged.encoded_sections, 2);
    assert_eq!(unchanged.changed_section_rows, 0);
    assert!(unchanged.encoded_section_bytes > 0);

    change_world(&mut game);
    let baseline = store.connection.total_changes();
    assert_eq!(store.save(&game).unwrap(), 3);
    assert_eq!(store.connection.total_changes() - baseline, 2);
    assert_eq!(store.last_save().unwrap().changed_section_rows, 1);

    let mut snapshot = game.snapshot();
    let removed = SectionPosition::new([0, 0, 0]).unwrap();
    assert!(snapshot.sections.remove(&removed).is_some());
    let game = Game::restore(snapshot).unwrap();
    let baseline = store.connection.total_changes();
    assert_eq!(store.save(&game).unwrap(), 4);
    assert_eq!(store.connection.total_changes() - baseline, 2);
    assert_eq!(store.last_save().unwrap().deleted_section_rows, 1);

    drop(store);
    assert_eq!(
        WorldStore::open(&file.0)
            .unwrap()
            .load()
            .unwrap()
            .unwrap()
            .snapshot(),
        game.snapshot()
    );
}

#[test]
fn streaming_save_keeps_edits_and_regenerates_evicted_terrain() {
    fn cross_stream_edge(game: &mut Game, edge: f32, forward: f32) {
        // Cross at altitude with resident neighbors so terrain elevation does not affect eviction.
        for _ in 0..25 {
            game.step(Motion::default(), &[]);
        }
        let mut pose = game.snapshot();
        pose.player.feet = [-0.5, 30.0, edge + forward * 0.1];
        pose.player.vertical_speed = 0.0;
        pose.player.horizontal_motion = [0.0, -forward * 0.2];
        *game = Game::restore(pose).unwrap();
        game.step(
            Motion {
                forward,
                ..Motion::default()
            },
            &[],
        );
        assert!(
            (game.player().feet[2] - edge) * forward < 0.0,
            "edge {edge}, forward {forward}, player {:?}",
            game.player()
        );
    }

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    let mut game = Game::streaming_world(1122);
    let edited = BlockPosition([-3, 5, 8]);
    let generated = BlockPosition([0, 4, 8]);
    let generated_state = game.world().block(generated).unwrap();
    let step = game.step(
        Motion::default(),
        &[
            Action::Control(ControlAction::SetSmelterModule(Some(SmelterModule {
                revision: 1,
                state_schema: 1,
                cycle_ticks: 80,
            }))),
            Action::Control(ControlAction::DeployModuleSmelter(edited)),
        ],
    );
    assert!(matches!(
        step.outcomes.as_slice(),
        [Outcome::Control(Ok(_)), Outcome::Control(Ok(_))]
    ));
    store.save(&game).unwrap();

    for edge in [16.0, 32.0, 48.0, 64.0] {
        cross_stream_edge(&mut game, edge, -1.0);
    }
    assert_eq!(
        game.world().sample(generated),
        BlockSample::Unresident,
        "player: {:?}",
        game.player()
    );
    assert_eq!(game.world().block(edited), Some(MODULE_SMELTER));
    let relocated = game.snapshot();
    assert_eq!(store.save(&game).unwrap(), 2);
    drop(store);

    let mut reopened = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert!(reopened.is_streaming());
    assert_eq!(reopened.snapshot(), relocated);
    for edge in [64.0, 48.0, 32.0] {
        cross_stream_edge(&mut reopened, edge, 1.0);
    }
    assert_eq!(reopened.world().block(generated), Some(generated_state));
    assert_eq!(reopened.world().block(edited), Some(MODULE_SMELTER));
}

#[test]
fn failed_section_update_rolls_back_and_can_be_retried() {
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    let mut game = Game::courtyard();
    let previous = game.snapshot();
    store.save(&game).unwrap();
    change_world(&mut game);
    let mut snapshot = game.snapshot();
    assert!(
        snapshot
            .sections
            .remove(&SectionPosition::new([0, 0, 0]).unwrap())
            .is_some()
    );
    let game = Game::restore(snapshot).unwrap();
    store
        .connection
        .execute_batch(
            "CREATE TEMP TRIGGER fail_section BEFORE UPDATE ON section BEGIN
         SELECT RAISE(ABORT, 'injected section failure'); END;",
        )
        .unwrap();
    assert!(
        store
            .save(&game)
            .unwrap_err()
            .to_string()
            .contains("injected section failure")
    );
    assert_eq!(
        WorldStore::open(&file.0)
            .unwrap()
            .load()
            .unwrap()
            .unwrap()
            .snapshot(),
        previous
    );
    store
        .connection
        .execute_batch("DROP TRIGGER fail_section;")
        .unwrap();
    assert_eq!(store.save(&game).unwrap(), 2);
    assert_eq!(store.load().unwrap().unwrap().snapshot(), game.snapshot());
}

#[test]
fn stale_writer_cannot_overwrite_a_newer_revision() {
    let file = Scratch::new();
    let mut first = WorldStore::open(&file.0).unwrap();
    let mut second = WorldStore::open(&file.0).unwrap();
    let mut game = Game::courtyard();
    first.save(&game).unwrap();
    change_world(&mut game);
    assert!(
        second
            .save(&game)
            .unwrap_err()
            .to_string()
            .contains("another session")
    );
    assert!(second.load().unwrap().unwrap().relay_enabled());
    assert_eq!(second.save(&game).unwrap(), 2);
}

#[test]
fn process_interruption_preserves_complete_world_revisions() {
    for phase in ["before", "after"] {
        let file = Scratch::new();
        let mut game = Game::courtyard();
        WorldStore::open(&file.0).unwrap().save(&game).unwrap();
        let previous = game.snapshot();
        change_world(&mut game);

        let mut child = Command::new(env::current_exe().unwrap())
            .args(["--exact", "tests::interrupted_writer_child", "--nocapture"])
            .env("NATIVE_SANDBOX_P1_TEST_WORLD", &file.0)
            .env("NATIVE_SANDBOX_P1_TEST_PHASE", phase)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            let ready = BufReader::new(stdout)
                .lines()
                .any(|line| line.is_ok_and(|line| line == "ready to interrupt"));
            let _ = send.send(ready);
        });
        let ready = receive.recv_timeout(Duration::from_secs(10));
        if child.try_wait().unwrap().is_none() {
            child.kill().unwrap();
        }
        child.wait().unwrap();
        reader.join().unwrap();
        assert_eq!(ready, Ok(true), "{phase}");
        let after = WorldStore::open(&file.0)
            .unwrap()
            .load()
            .unwrap()
            .unwrap()
            .snapshot();
        assert_eq!(
            after,
            if phase == "before" {
                previous
            } else {
                game.snapshot()
            }
        );
    }
}

#[test]
fn interrupted_writer_child() {
    let Some(path) = env::var_os("NATIVE_SANDBOX_P1_TEST_WORLD") else {
        return;
    };
    let phase = env::var("NATIVE_SANDBOX_P1_TEST_PHASE").unwrap();
    let mut store = WorldStore::open(Path::new(&path)).unwrap();
    let mut game = store.load().unwrap().unwrap();
    change_world(&mut game);
    let wait = || {
        println!("ready to interrupt");
        std::io::stdout().flush().unwrap();
        let _ = std::io::stdin().read_line(&mut String::new());
    };
    if phase == "before" {
        store.save_before_commit(&game, wait).unwrap();
    } else {
        store.save(&game).unwrap();
        wait();
    }
}
