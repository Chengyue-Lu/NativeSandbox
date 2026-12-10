use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use engine_core::{
    AIR, Action, BlockEdit, BlockPosition, ControlAction, Furnace, Game, Motion, Outcome,
    SECTION_BLOCKS, SectionIndex, SectionStorage, SmelterModule, SurvivalAction, TerrainEdit,
    content::{
        ACTUATOR, ACTUATOR_ON, BAG_SIZE, COAL_ORE, CROP, DIRECT_ITEMS, FARMLAND, FURNACE, GRASS,
        IRON_ORE, Item, LOG, RIPE_CROP, SIGNAL_SWITCH, SIGNAL_WIRE, STONE, WILD_GRASS,
        recipe_entries,
    },
};
use engine_core::{CraftingStation, InventorySlot, SlotAction};
use engine_store::WorldStore;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self(std::env::temp_dir().join(format!(
            "native-sandbox-p2-{}-{unique}.sqlite3",
            std::process::id()
        )))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for ending in ["", "-wal", "-shm"] {
            let mut file = self.0.as_os_str().to_owned();
            file.push(ending);
            let _ = std::fs::remove_file(file);
        }
    }
}

#[test]
fn finite_water_reaches_farmland_across_sections_and_drying_resumes_after_drain() {
    use engine_core::{
        FiniteWaterSnapshot, SectionPosition, WORLD_DAY_TICKS, content::farmland_moisture,
    };
    let water = BlockPosition([16, 1, 6]);
    let adjacent = BlockPosition([15, 1, 6]);
    let diagonal_four = BlockPosition([12, 1, 10]);
    let fifth = BlockPosition([11, 1, 6]);
    let above = BlockPosition([16, 2, 9]);
    let mut fixture = Game::survival_world(1122).snapshot();
    fixture.survival = Some(engine_core::Survival::new(1122));
    fixture.sections = (0..=1)
        .map(|x| {
            (
                SectionPosition::new([x, 0, 0]).unwrap(),
                vec![AIR; SECTION_BLOCKS],
            )
        })
        .collect();
    fixture.player.feet = [4.5, 1.0, 4.5];
    fixture.finite_water = Some(FiniteWaterSnapshot::default());
    let put = |fixture: &mut engine_core::GameSnapshot, position: BlockPosition, state| {
        let (section, index) = position.split();
        fixture.sections.get_mut(&section).unwrap()[index.offset()] = state;
    };
    for x in 0..32 {
        for z in 0..16 {
            put(&mut fixture, BlockPosition([x, 0, z]), STONE);
        }
    }
    for position in [
        BlockPosition([16, 1, 5]),
        BlockPosition([16, 1, 7]),
        BlockPosition([17, 1, 6]),
        BlockPosition([16, 1, 9]),
    ] {
        put(&mut fixture, position, STONE);
    }
    for position in [adjacent, diagonal_four, fifth, above] {
        put(&mut fixture, position, FARMLAND);
    }
    let mut game = Game::restore(fixture).unwrap();
    let feed = |units| {
        Action::Control(ControlAction::SetWaterFeed {
            position: water,
            units,
        })
    };
    let outlet = |open| {
        Action::Control(ControlAction::SetWaterOutlet {
            position: water,
            open,
        })
    };
    let moisture = |game: &Game, position| {
        farmland_moisture(game.world().terrain_block(position).unwrap()).unwrap()
    };
    game.step(Motion::default(), &[]);
    assert_eq!(moisture(&game, adjacent), 0);
    assert_eq!(moisture(&game, diagonal_four), 0);
    let step = game.step(Motion::default(), &[feed(1)]);
    assert_eq!(step.water_presence_changed, [water]);
    assert_eq!(moisture(&game, adjacent), 7);
    assert_eq!(moisture(&game, diagonal_four), 7);
    assert_eq!(moisture(&game, fifth), 0);
    assert_eq!(moisture(&game, above), 0);
    game.step(Motion::default(), &[feed(0)]);
    assert_eq!(game.world().terrain_block(water), Some(AIR));
    let dose = u64::from(engine_core::WATER_UNITS_PER_DOSE);
    assert_eq!(game.world().finite_water().unwrap().balance().stored, dose);

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut restored = store.load().unwrap().unwrap();
    assert_eq!(restored.snapshot(), game.snapshot());
    let drain = restored.step(Motion::default(), &[outlet(true)]);
    assert_eq!(drain.water_presence_changed, [water]);
    assert_eq!(restored.world().water_presence(water), Some(false));
    assert_eq!(
        restored.world().finite_water().unwrap().balance().collected,
        dose
    );
    assert_eq!(moisture(&restored, adjacent), 7);
    for _ in 0..WORLD_DAY_TICKS / 24 {
        restored.step(Motion::default(), &[]);
    }
    assert_eq!(moisture(&restored, adjacent), 6);
    assert_eq!(moisture(&restored, diagonal_four), 6);
    let wet = restored.step(Motion::default(), &[outlet(false), feed(1)]);
    assert_eq!(wet.water_presence_changed, [water]);
    assert_eq!(moisture(&restored, adjacent), 7);
    assert_eq!(moisture(&restored, diagonal_four), 7);
}

#[test]
fn discarded_thin_water_only_wets_farmland_if_two_inputs_reach_the_threshold() {
    use engine_core::{
        FiniteWaterSnapshot, MIN_FLOWING_WATER, SectionPosition, content::farmland_moisture,
    };

    let soil = BlockPosition([11, 1, 6]);
    let fringe = BlockPosition([15, 1, 10]);
    let first = BlockPosition([15, 1, 11]);
    let second = BlockPosition([16, 1, 10]);
    let channel = [fringe, first, second];
    let check = |join: bool| {
        let mut fixture = Game::survival_world(1122).snapshot();
        fixture.survival = Some(engine_core::Survival::new(1122));
        fixture.sections = (0..=1)
            .map(|x| {
                (
                    SectionPosition::new([x, 0, 0]).unwrap(),
                    vec![AIR; SECTION_BLOCKS],
                )
            })
            .collect();
        fixture.player.feet = [4.5, 1.0, 4.5];
        let mut put = |position: BlockPosition, state| {
            let (section, index) = position.split();
            fixture.sections.get_mut(&section).unwrap()[index.offset()] = state;
        };
        for x in 0..32 {
            for z in 0..16 {
                put(BlockPosition([x, 0, z]), STONE);
            }
        }
        for position in channel {
            for offset in [[-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1]] {
                let side = position.checked_offset(offset).unwrap();
                if !channel.contains(&side) && side != BlockPosition([17, 1, 10]) {
                    put(side, STONE);
                }
            }
        }
        put(soil, FARMLAND);
        let mut volumes = vec![(first, MIN_FLOWING_WATER)];
        if join {
            volumes.push((second, MIN_FLOWING_WATER + MIN_FLOWING_WATER / 2));
        }
        fixture.finite_water = Some(FiniteWaterSnapshot {
            supplied: volumes.iter().map(|(_, units)| u64::from(*units)).sum(),
            volumes,
            ..FiniteWaterSnapshot::default()
        });
        let mut game = Game::restore(fixture).unwrap();
        let step = game.step(Motion::default(), &[]);
        assert_eq!(game.world().terrain_block(fringe), Some(AIR));
        assert_eq!(step.water_presence_changed.contains(&fringe), join);
        assert_eq!(game.world().water_presence(fringe), Some(join));
        assert_eq!(
            farmland_moisture(game.world().terrain_block(soil).unwrap()),
            Some(if join { 7 } else { 0 })
        );
        assert_eq!(
            game.world().finite_water().unwrap().balance().thin_cutoff,
            0
        );
        if !join {
            let file = Scratch::new();
            let mut store = WorldStore::open(&file.0).unwrap();
            store.save(&game).unwrap();
            let mut reopened = store.load().unwrap().unwrap();
            for _ in 0..48 {
                let step = reopened.step(Motion::default(), &[]);
                assert!(!step.water_presence_changed.contains(&fringe));
                if reopened.world().finite_water().unwrap().balance().stored == 0 {
                    break;
                }
            }
            assert_eq!(
                reopened
                    .world()
                    .finite_water()
                    .unwrap()
                    .balance()
                    .thin_cutoff,
                u64::from(MIN_FLOWING_WATER)
            );
            assert_eq!(
                farmland_moisture(reopened.world().terrain_block(soil).unwrap()),
                Some(0)
            );
        }
    };
    check(false);
    check(true);
}
#[test]
fn finite_lava_cooling_notifies_farmland_after_a_water_cell_is_replaced() {
    use engine_core::{
        FiniteWaterSnapshot, MIN_COOLING_LAVA, SectionPosition, SoundCue, WORLD_DAY_TICKS,
        content::{COBBLESTONE, farmland_moisture},
    };
    let water = BlockPosition([10, 1, 9]);
    let lava = BlockPosition([10, 2, 9]);
    let soil = BlockPosition([11, 1, 9]);
    let mut fixture = Game::survival_world(1122).snapshot();
    fixture.survival = Some(engine_core::Survival::new(1122));
    fixture.sections = [(
        SectionPosition::new([0, 0, 0]).unwrap(),
        vec![AIR; SECTION_BLOCKS],
    )]
    .into_iter()
    .collect();
    fixture.player.feet = [4.5, 1.0, 4.5];
    fixture.finite_water = Some(FiniteWaterSnapshot::default());
    let mut put = |position: BlockPosition, state| {
        let (section, index) = position.split();
        fixture.sections.get_mut(&section).unwrap()[index.offset()] = state;
    };
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), STONE);
        }
    }
    for at in [
        BlockPosition([9, 1, 9]),
        BlockPosition([10, 1, 8]),
        BlockPosition([10, 1, 10]),
    ] {
        put(at, STONE);
    }
    put(soil, FARMLAND);
    let mut game = Game::restore(fixture).unwrap();
    let feed = |units| {
        Action::Control(ControlAction::SetWaterFeed {
            position: water,
            units,
        })
    };
    let moisture = |game: &Game| farmland_moisture(game.world().terrain_block(soil).unwrap());
    assert_eq!(
        game.step(Motion::default(), &[feed(1)])
            .water_presence_changed,
        [water]
    );
    assert_eq!(moisture(&game), Some(7));
    game.step(Motion::default(), &[feed(0)]);
    let pour = Action::Control(ControlAction::PourFiniteLava {
        position: lava,
        units: MIN_COOLING_LAVA,
    });
    assert!(matches!(
        game.step(Motion::default(), &[pour]).outcomes.as_slice(),
        [Outcome::Control(Ok(_))]
    ));
    let reaction = (0..32)
        .find_map(|_| {
            let step = game.step(Motion::default(), &[]);
            (step.fluids.rock == 1).then_some(step)
        })
        .unwrap();
    assert_eq!(reaction.water_presence_changed, [water]);
    assert!(
        reaction
            .sounds
            .iter()
            .any(|sound| sound.position == water && sound.cue == SoundCue::Fizz)
    );
    assert_eq!(game.world().terrain_block(water), Some(COBBLESTONE));
    assert_eq!(game.world().water_presence(water), Some(false));
    for _ in 0..WORLD_DAY_TICKS / 24 {
        game.step(Motion::default(), &[]);
    }
    assert_eq!(moisture(&game), Some(6));
}

#[test]
fn planted_tree_resumes_growth_after_sqlite_and_waits_for_clearance() {
    use engine_core::{
        WORLD_DAY_TICKS,
        content::{SPRUCE_LEAVES, SPRUCE_SAPLING},
    };

    let root = BlockPosition([11, 1, 7]);
    let ground = BlockPosition([11, 0, 7]);
    let obstruction = BlockPosition([11, 4, 7]);
    let mut snapshot = Game::runtime_lab().snapshot();
    snapshot.player.feet = [11.5, 1.0, 10.5];
    snapshot.player.pitch = -0.51;
    let mut game = Game::restore(snapshot).unwrap();
    let edit = |position, state| {
        Action::Control(ControlAction::EditTerrain(TerrainEdit::Set(BlockEdit {
            position,
            state,
        })))
    };
    game.step(Motion::default(), &[edit(ground, GRASS)]);
    assert_eq!(game.aim().map(|hit| hit.block), Some(ground));
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::SpruceSapling,
            count: 1,
        })],
    );
    let slot = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item == Item::SpruceSapling))
        .unwrap();
    let planted_at = game.tick();
    let ready_at = planted_at + 2 * WORLD_DAY_TICKS;
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Place(slot))],
    );
    assert_eq!(game.world().block(root), Some(SPRUCE_SAPLING));
    while game.tick() < planted_at + WORLD_DAY_TICKS {
        game.step(Motion::default(), &[]);
    }

    let path = Scratch::new();
    let mut store = WorldStore::open(&path.0).unwrap();
    store.save(&game).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    while reopened.tick() < ready_at {
        reopened.step(Motion::default(), &[]);
    }
    assert_eq!(reopened.world().block(root), Some(SPRUCE_SAPLING));
    reopened.step(Motion::default(), &[edit(obstruction, STONE)]);
    for _ in 0..20 {
        reopened.step(Motion::default(), &[]);
    }
    assert_eq!(reopened.world().block(root), Some(SPRUCE_SAPLING));
    assert_eq!(reopened.world().block(obstruction), Some(STONE));
    reopened.step(Motion::default(), &[edit(obstruction, AIR)]);
    for _ in 0..20 {
        reopened.step(Motion::default(), &[]);
    }
    assert_eq!(reopened.world().block(root), Some(LOG));
    assert!(reopened.world().section_positions().any(|page| {
        reopened
            .world()
            .section_states(page)
            .unwrap()
            .any(|state| state == SPRUCE_LEAVES)
    }));
    store.save(&reopened).unwrap();
    assert_eq!(
        store.load().unwrap().unwrap().snapshot(),
        reopened.snapshot()
    );
}

#[test]
fn legacy_sqlite_sapling_age_restores_the_elapsed_time() {
    use engine_core::content::SPRUCE_SAPLING;

    let root = BlockPosition([11, 1, 7]);
    let ground = BlockPosition([11, 0, 7]);
    let mut snapshot = Game::runtime_lab().snapshot();
    snapshot.tick = 750;
    for (position, state) in [(root, SPRUCE_SAPLING), (ground, GRASS)] {
        let (page, cell) = position.split();
        snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = state;
    }
    let path = Scratch::new();
    let game = Game::restore(snapshot).unwrap();
    WorldStore::open(&path.0).unwrap().save(&game).unwrap();
    {
        let db = rusqlite::Connection::open(&path.0).unwrap();
        db.execute(
            r#"UPDATE world SET metadata = json_set(metadata, '$.survival.saplings[0]',
              json('{"position":[11,1,7],"age":600}'))"#,
            [],
        )
        .unwrap();
    }

    let mut store = WorldStore::open(&path.0).unwrap();
    let restored = store.load().unwrap().unwrap();
    assert_eq!(restored.world().block(root), Some(SPRUCE_SAPLING));
    store.save(&restored).unwrap();
    drop(store);
    let db = rusqlite::Connection::open(&path.0).unwrap();
    let planted_at: i64 = db
        .query_row(
            "SELECT json_extract(metadata, '$.survival.saplings[0].planted_at') FROM world",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(planted_at, 170);
}

#[test]
fn catalog_grant_keeps_exact_durability_after_reopen_and_rejects_partial_deposits() {
    let path = Scratch::new();
    let mut store = WorldStore::open(&path.0).unwrap();
    let mut game = Game::survival_world(1122);
    let grant = |item, count, remaining_durability| {
        Action::Control(ControlAction::GiveCatalogItem {
            item,
            count,
            remaining_durability,
        })
    };
    let actions = [
        grant(Item::StonePick, 1, Some(7)),
        grant(Item::StonePick, 1, Some(0)),
        grant(Item::StonePick, 1, Some(132)),
        grant(Item::Paper, 1, Some(7)),
    ];
    let outcomes = game.step(Motion::default(), &actions).outcomes;
    assert!(matches!(outcomes[0], Outcome::Control(Ok(_))));
    assert!(
        outcomes[1..]
            .iter()
            .all(|o| matches!(o, Outcome::Control(Err("Invalid remaining durability"))))
    );
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    let bag = game.survival().unwrap().inventory();
    assert_eq!(bag.count(Item::StonePick), 1);
    assert_eq!(bag.slots()[0].unwrap().remaining_durability(), Some(7));
    assert_eq!(bag.count(Item::Paper), 0);

    aim_at(&mut game, [3, 6, -2]);
    action(
        &mut game,
        SurvivalAction::Mine(0),
        "Block mined - move close to pick up",
    );
    let bag = game.survival().unwrap().inventory();
    assert_eq!(bag.slots()[0].unwrap().remaining_durability(), Some(6));
    let free = bag.slots().iter().filter(|slot| slot.is_none()).count();
    let fill = vec![grant(Item::Stone, 64, None); free - 1];
    game.step(Motion::default(), &fill);
    let before = game.survival().unwrap().inventory().slots().to_vec();
    assert_eq!(before.iter().filter(|slot| slot.is_none()).count(), 1);
    let outcome = game
        .step(Motion::default(), &[grant(Item::StonePick, 2, Some(8))])
        .outcomes;
    assert_eq!(outcome, [Outcome::Control(Err("Inventory is full"))]);
    assert_eq!(game.survival().unwrap().inventory().slots(), before);
}

#[test]
fn saving_after_leaving_ice_keeps_the_same_braking_trajectory() {
    let path = Scratch::new();
    let mut snapshot = Game::runtime_lab().snapshot();
    snapshot.player.ice_inertia = true;
    snapshot.player.horizontal_motion = [0.16, 0.0];
    let mut active = Game::restore(snapshot).unwrap();
    let mut store = WorldStore::open(&path.0).unwrap();
    store.save(&active).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    let initial_x = active.player().feet[0];
    for _ in 0..12 {
        active.step(Motion::default(), &[]);
        reopened.step(Motion::default(), &[]);
        assert_eq!(active.snapshot(), reopened.snapshot());
    }
    assert!(active.player().feet[0] > initial_x + 0.2);
    assert!(!active.player().ice_inertia);
}

#[test]
fn saved_swimming_pose_round_trips_and_legacy_water_items_return_iron() {
    let path = Scratch::new();
    let mut snapshot = Game::runtime_lab().snapshot();
    let feet = BlockPosition(snapshot.player.feet.map(|axis| axis.floor() as i32));
    let (page, cell) = feet.split();
    snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = engine_core::content::SPRING;
    snapshot.player.swimming = true;
    let game = Game::restore(snapshot).unwrap();
    {
        let mut store = WorldStore::open(&path.0).unwrap();
        store.save(&game).unwrap();
        assert_eq!(store.load().unwrap().unwrap().player(), game.player());
    }

    let db = rusqlite::Connection::open(&path.0).unwrap();
    db.execute(
        r#"UPDATE world SET metadata = json_set(json_remove(metadata, '$.swimming'),
          '$.survival.inventory.slots[8]', json('{"item":"spring","count":2}'))"#,
        [],
    )
    .unwrap();
    drop(db);
    let restored = WorldStore::open(&path.0).unwrap().load().unwrap().unwrap();
    assert!(!restored.player().swimming);
    assert_eq!(
        restored.survival().unwrap().inventory().count(Item::Iron),
        2
    );
    assert_eq!(
        restored.world().block(feet),
        Some(engine_core::content::SPRING)
    );
}

#[test]
fn geology_generator_and_terrain_edits_survive_sqlite() {
    let mut game = Game::geology_world(1122);
    let before = game.snapshot();
    let ore = game.locate_iron().unwrap().unwrap();
    let (position, index) = ore.split();
    let preview = game.terrain_preview().unwrap().section(position).unwrap();
    assert_eq!(preview.get(index), IRON_ORE);
    assert_eq!(game.snapshot(), before);

    let adjacent_stone = game
        .world()
        .section_positions()
        .find_map(|section| {
            let index = game
                .world()
                .section_states(section)
                .unwrap()
                .position(|block| block == STONE)?;
            let index = SectionIndex::all().nth(index)?;
            section.origin().checked_offset(index.coordinates())
        })
        .unwrap();
    let edit = Action::Control(ControlAction::EditTerrain(TerrainEdit::Set(BlockEdit {
        position: adjacent_stone,
        state: AIR,
    })));
    assert!(matches!(
        game.step(Motion::default(), &[edit]).outcomes.as_slice(),
        [Outcome::Control(Ok(_))]
    ));
    let file = Scratch::new();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let reopen = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert!(reopen.is_geology());
    assert_eq!(reopen.world().block(adjacent_stone), Some(AIR));
    assert_eq!(reopen.locate_iron().unwrap(), Some(ore));
    assert_eq!(reopen.snapshot(), game.snapshot());
}

fn slot(game: &Game, item: Item) -> usize {
    game.survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|slot| slot.is_some_and(|held| held.item == item))
        .unwrap_or_else(|| panic!("inventory must contain {item:?}"))
}

fn count(game: &Game, item: Item) -> u16 {
    game.survival().unwrap().inventory().count(item)
}

#[test]
fn open_crafting_grid_and_cursor_round_trip_before_taking_result() {
    use InventorySlot::{Bag, Grid, Result};
    let mut game = Game::runtime_lab();
    let give = Action::Control(ControlAction::GiveDirectItem {
        item: Item::Log,
        count: 3,
    });
    game.step(Motion::default(), &[give]);
    let log_slot = slot(&game, Item::Log);
    let act = |game: &mut Game, action| {
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Inventory {
                station: CraftingStation::Player,
                action,
            })],
        );
    };
    act(&mut game, SlotAction::Click(Bag(log_slot), true));
    act(&mut game, SlotAction::Click(Grid(4), true));
    let before = game.snapshot();
    let scratch = Scratch::new();
    WorldStore::open(&scratch.0).unwrap().save(&game).unwrap();
    let mut game = WorldStore::open(&scratch.0)
        .unwrap()
        .load()
        .unwrap()
        .unwrap();
    assert_eq!(game.snapshot(), before);
    assert_eq!(
        game.survival().unwrap().crafting().cursor().unwrap().count,
        1
    );
    act(&mut game, SlotAction::Click(Bag(log_slot), false));
    act(&mut game, SlotAction::Click(Result, false));
    assert_eq!(
        game.survival().unwrap().crafting().cursor().unwrap().count,
        4
    );
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::CloseInventory)],
    );
    assert_eq!(count(&game, Item::Log), 2);
    assert_eq!(count(&game, Item::Planks), 6);
    assert!(
        game.survival()
            .unwrap()
            .crafting()
            .grid()
            .iter()
            .all(Option::is_none)
    );
}

fn action(game: &mut Game, action: SurvivalAction, expected: &str) {
    let outcomes = game
        .step(Motion::default(), &[Action::Survival(action)])
        .outcomes;
    let [Outcome::SurvivalMessage(message)] = outcomes.as_slice() else {
        panic!("unexpected outcomes {outcomes:?}");
    };
    assert_eq!(*message, expected, "{action:?}");
}

fn aim_at(game: &mut Game, position: [i32; 3]) {
    let [x, y, z] = position.map(|value| value as f32 + 0.5);
    for [dx, dz] in [
        [0.0, 2.25],
        [2.25, 0.0],
        [0.0, -2.25],
        [-2.25, 0.0],
        [1.5, 1.5],
        [0.2, 0.2],
    ] {
        for height in [y + 0.55, y + 1.55, y - 0.25] {
            let mut snapshot = game.snapshot();
            snapshot.player.feet = [x + dx, height, z + dz];
            snapshot.player.vertical_speed = 0.0;
            snapshot.player.horizontal_motion = [0.0; 2];
            snapshot.player.yaw = (-dx).atan2(dz);
            snapshot.player.pitch = (y - height - 1.54).atan2(dx.hypot(dz)).clamp(-1.5, 1.5);
            if let Ok(candidate) = Game::restore(snapshot)
                && candidate.aim().is_some_and(|hit| hit.block.0 == position)
            {
                *game = candidate;
                return;
            }
        }
    }
    panic!("no clear test ray to {position:?}");
}

fn collect_ground(game: &mut Game, position: [i32; 3], item: Item, previous: u16) {
    let [x, y, z] = position.map(|value| value as f32 + 0.5);
    if count(game, item) > previous {
        return;
    }
    for [dx, dz] in [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]] {
        for height in [y - 0.4, y + 0.55] {
            let mut snapshot = game.snapshot();
            snapshot.player.feet = [x + dx, height, z + dz];
            snapshot.player.vertical_speed = 0.0;
            snapshot.player.horizontal_motion = [0.0; 2];
            if let Ok(mut candidate) = Game::restore(snapshot) {
                for _ in 0..16 {
                    candidate.step(Motion::default(), &[]);
                    if count(&candidate, item) > previous {
                        *game = candidate;
                        return;
                    }
                }
            }
        }
    }
    panic!("could not pick up {item:?} near {position:?}");
}

fn gather(game: &mut Game, position: [i32; 3], state: u32, item: Item, tool: Option<Item>) {
    assert_eq!(
        game.world().block(BlockPosition(position)),
        Some(state),
        "{position:?}"
    );
    aim_at(game, position);
    let previous = count(game, item);
    let slot = tool.map_or(0, |item| slot(game, item));
    action(
        game,
        SurvivalAction::Mine(slot),
        "Block mined - move close to pick up",
    );
    collect_ground(game, position, item, previous);
}

fn craft(game: &mut Game, item: Item) {
    let index = recipe_entries(Some(item))
        .find_map(|(id, recipe)| (recipe.result.item == item).then_some(id))
        .unwrap();
    action(game, SurvivalAction::Craft(index), item.label());
}

#[test]
fn seeded_world_starter_bag_to_iron_and_a_crop_with_sqlite_reopen() {
    let seed = 1122;
    let mut game = Game::survival_world(seed);
    assert_eq!(game.snapshot(), Game::survival_world(seed).snapshot());
    assert_ne!(
        game.snapshot().sections,
        Game::survival_world(seed + 1).snapshot().sections
    );
    assert_eq!(
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .flatten()
            .copied()
            .collect::<Vec<_>>(),
        [engine_core::content::Stack::new(Item::EmergencyRation, 1)]
    );

    gather(&mut game, [-6, 5, 1], LOG, Item::Log, None);
    gather(&mut game, [-6, 6, 1], LOG, Item::Log, None);
    craft(&mut game, Item::Planks);
    craft(&mut game, Item::Planks);
    craft(&mut game, Item::Stick);
    craft(&mut game, Item::WoodPick);

    let mut mined = 0;
    for (x, z) in [(-3, 2), (-6, -5)] {
        for y in [6, 5] {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let position = [x + dx, y, z + dz];
                    if mined < 13 && game.world().block(BlockPosition(position)) == Some(STONE) {
                        gather(
                            &mut game,
                            position,
                            STONE,
                            Item::Stone,
                            Some(Item::WoodPick),
                        );
                        mined += 1;
                    }
                }
            }
        }
    }
    assert_eq!(mined, 13);
    craft(&mut game, Item::StonePick);
    craft(&mut game, Item::Furnace);
    craft(&mut game, Item::Stick);
    craft(&mut game, Item::Hoe);
    gather(
        &mut game,
        [4, 6, 2],
        COAL_ORE,
        Item::Coal,
        Some(Item::WoodPick),
    );
    gather(
        &mut game,
        [3, 6, -2],
        IRON_ORE,
        Item::IronOre,
        Some(Item::StonePick),
    );
    gather(&mut game, [2, 5, 8], WILD_GRASS, Item::Seeds, None);

    let grass = [0, 4, 8];
    assert_eq!(game.world().block(BlockPosition(grass)), Some(GRASS));
    aim_at(&mut game, grass);
    let hit = game.aim().unwrap();
    let furnace = hit.block.checked_offset(hit.face).unwrap().0;
    let select = slot(&game, Item::Furnace);
    action(&mut game, SurvivalAction::Place(select), "Block placed");
    assert_eq!(count(&game, Item::Furnace), 0);
    assert_eq!(game.world().block(BlockPosition(furnace)), Some(FURNACE));
    aim_at(&mut game, furnace);
    let ore = slot(&game, Item::IronOre);
    action(&mut game, SurvivalAction::Load(ore), "Furnace loaded");
    let coal = slot(&game, Item::Coal);
    action(&mut game, SurvivalAction::Load(coal), "Furnace loaded");

    let soil = [1, 4, 8];
    aim_at(&mut game, soil);
    let hoe = slot(&game, Item::Hoe);
    action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    assert_eq!(game.world().block(BlockPosition(soil)), Some(FARMLAND));
    aim_at(&mut game, soil);
    let seeds = slot(&game, Item::Seeds);
    let sow = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Sow(seeds))],
    );
    assert_eq!(sow.outcomes, [Outcome::SurvivalMessage("Seeds planted")]);
    let [x, y, z] = soil;
    assert_eq!(
        sow.placed_blocks,
        [BlockEdit {
            position: BlockPosition([x, y + 1, z]),
            state: CROP
        }]
    );

    let station = game
        .survival()
        .unwrap()
        .furnace(BlockPosition(furnace))
        .unwrap();
    assert!(station.progress > 0 && station.progress < Furnace::REQUIRED_TICKS);
    let before = game.snapshot();
    let file = Scratch::new();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut restored = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert_eq!(before, restored.snapshot());
    for _ in 0..798 {
        restored.step(Motion::default(), &[]);
    }
    assert_eq!(
        restored.world().block(BlockPosition([1, 5, 8])),
        Some(engine_core::content::YOUNG_CROP)
    );
    restored.step(Motion::default(), &[]);
    assert_eq!(
        restored.world().block(BlockPosition([1, 5, 8])),
        Some(RIPE_CROP)
    );
    aim_at(&mut restored, furnace);
    action(&mut restored, SurvivalAction::Collect, "Iron collected");
    assert_eq!(count(&restored, Item::Iron), 1);
    action(
        &mut restored,
        SurvivalAction::Collect,
        "Furnace has no output",
    );
    gather(&mut restored, [1, 5, 8], RIPE_CROP, Item::Wheat, None);
    assert_eq!(count(&restored, Item::Wheat), 1);
}

fn advance(game: &mut Game, ticks: u16) {
    for _ in 0..ticks {
        game.step(Motion::default(), &[]);
    }
}

fn station(game: &Game, position: BlockPosition) -> &Furnace {
    game.survival().unwrap().furnace(position).unwrap()
}

fn aim_from_lab_floor(game: &mut Game, position: [i32; 3]) {
    let [x, y, z] = position.map(|value| value as f32 + 0.5);
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [x, 1.0, z + 2.25];
    snapshot.player.vertical_speed = 0.0;
    snapshot.player.yaw = 0.0;
    let target_y = if position[1] == 0 { 1.0 } else { y };
    snapshot.player.pitch = (target_y - snapshot.player.eye()[1]).atan2(2.25);
    *game = Game::restore(snapshot).unwrap();
    assert_eq!(game.aim().unwrap().block, BlockPosition(position));
}

#[test]
fn direct_catalog_inventory_and_placement_reopen_in_sqlite() {
    let catalog: Vec<_> = DIRECT_ITEMS.iter().filter_map(|&(_, item)| item).collect();
    assert_eq!(catalog.len(), 59);
    for batch in catalog.chunks(BAG_SIZE) {
        let mut game = Game::survival_world(1122);
        let ration = slot(&game, Item::EmergencyRation);
        action(&mut game, SurvivalAction::Drop(ration), "Item dropped");
        for &item in batch {
            let outcome = game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count: 1,
                })],
            );
            assert_eq!(outcome.outcomes, [Outcome::Control(Ok(item.label()))]);
        }
        let scratch = Scratch::new();
        let mut store = WorldStore::open(&scratch.0).unwrap();
        store.save(&game).unwrap();
        let reopened = store.load().unwrap().unwrap();
        assert_eq!(count(&reopened, Item::EmergencyRation), 0);
        for &item in batch {
            assert_eq!(count(&reopened, item), 1, "{item:?}");
        }
    }

    for (item, state) in catalog
        .into_iter()
        .filter_map(|item| item.block().map(|state| (item, state)))
    {
        let mut game = Game::runtime_lab();
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count: 1,
            })],
        );
        aim_from_lab_floor(&mut game, [6, 0, 5]);
        let position = BlockPosition([6, 1, 5]);
        let selected = slot(&game, item);
        action(&mut game, SurvivalAction::Place(selected), "Block placed");
        let scratch = Scratch::new();
        let mut store = WorldStore::open(&scratch.0).unwrap();
        store.save(&game).unwrap();
        let reopened = store.load().unwrap().unwrap();
        assert_eq!(reopened.world().block(position), Some(state), "{item:?}");
    }
}

#[test]
fn offhand_placement_uses_its_own_stack_and_survives_reopen() {
    let mut game = Game::runtime_lab();
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::Stone,
            count: 2,
        })],
    );
    let selected = slot(&game, Item::Stone);
    let before = game.survival().unwrap().inventory().slots()[selected]
        .unwrap()
        .count;
    aim_from_lab_floor(&mut game, [6, 0, 5]);
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Inventory {
            station: CraftingStation::Player,
            action: SlotAction::Swap(InventorySlot::Offhand, selected),
        })],
    );
    action(
        &mut game,
        SurvivalAction::UseOffhand(engine_core::HeldUse::Place),
        "Block placed",
    );
    assert!(game.survival().unwrap().inventory().slots()[selected].is_none());

    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    assert_eq!(
        reopened.world().block(BlockPosition([6, 1, 5])),
        Some(STONE)
    );
    assert_eq!(
        reopened
            .survival()
            .unwrap()
            .crafting()
            .offhand()
            .unwrap()
            .count,
        before - 1
    );
}

#[test]
fn native_strategy_changes_one_furnace_after_its_current_batch() {
    let mut game = Game::runtime_lab();
    let trial = BlockPosition([5, 1, 5]);
    let control = BlockPosition([7, 1, 5]);
    aim_from_lab_floor(&mut game, trial.0);
    advance(&mut game, 37);
    action(
        &mut game,
        SurvivalAction::ToggleFurnaceStrategy,
        "Native policy: fast",
    );
    assert_eq!(station(&game, trial).batch_ticks(), Some(200));
    assert_eq!(station(&game, trial).next_cycle_ticks(None), Some(100));
    assert_eq!(station(&game, control).next_cycle_ticks(None), Some(200));
    advance(&mut game, 162);
    assert_eq!(game.tick(), 200);
    assert_eq!(station(&game, trial).output, 1);
    assert_eq!(station(&game, control).output, 1);
    advance(&mut game, 100);
    assert_eq!(station(&game, trial).output, 2);
    assert_eq!(station(&game, control).output, 1);
    action(
        &mut game,
        SurvivalAction::ToggleFurnaceStrategy,
        "Native policy: original",
    );
    assert_eq!(station(&game, trial).batch_ticks(), Some(200));
    assert_eq!(
        station(&game, trial).input_count() + station(&game, trial).output,
        12
    );
}

#[test]
fn module_unload_freezes_the_machine_and_reload_resumes_its_saved_batch() {
    let mut game = Game::runtime_lab();
    let original = SmelterModule {
        revision: 1,
        state_schema: 1,
        cycle_ticks: 80,
    };
    action(
        &mut game,
        SurvivalAction::SetSmelterModule(Some(original)),
        "Smelter module active",
    );
    aim_from_lab_floor(&mut game, [6, 0, 6]);
    let hit = game.aim().unwrap();
    let machine = hit.block.checked_offset(hit.face).unwrap();
    action(
        &mut game,
        SurvivalAction::DeployModuleSmelter,
        "Module smelter placed",
    );
    aim_from_lab_floor(&mut game, machine.0);
    let ore = slot(&game, Item::IronOre);
    action(&mut game, SurvivalAction::Load(ore), "Furnace loaded");
    let coal = slot(&game, Item::Coal);
    action(&mut game, SurvivalAction::Load(coal), "Furnace loaded");
    advance(&mut game, 96);
    let frozen = station(&game, machine).clone();
    assert_eq!((frozen.progress, frozen.output), (17, 1));
    assert_eq!(frozen.batch_ticks(), Some(80));
    action(
        &mut game,
        SurvivalAction::SetSmelterModule(None),
        "Smelter module unloaded",
    );
    action(
        &mut game,
        SurvivalAction::Collect,
        "Smelter module is unloaded",
    );
    action(
        &mut game,
        SurvivalAction::Load(ore),
        "Smelter module is unloaded",
    );
    advance(&mut game, 120);
    assert_eq!(station(&game, machine), &frozen);
    assert_eq!(station(&game, BlockPosition([5, 1, 5])).output, 1);
    assert_eq!(station(&game, BlockPosition([7, 1, 5])).output, 1);

    let before = game.snapshot();
    let file = Scratch::new();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut restored = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert_eq!(restored.snapshot(), before);
    assert_eq!(restored.survival().unwrap().smelter_module(), None);

    let candidate = SmelterModule {
        revision: 2,
        cycle_ticks: 20,
        ..original
    };
    for world in [&mut game, &mut restored] {
        action(
            world,
            SurvivalAction::SetSmelterModule(Some(candidate)),
            "Smelter module active",
        );
        let invalid = SmelterModule {
            state_schema: 2,
            ..candidate
        };
        action(
            world,
            SurvivalAction::SetSmelterModule(Some(invalid)),
            "Smelter state schema must be 1",
        );
        assert_eq!(world.survival().unwrap().smelter_module(), Some(candidate));
        assert_eq!(station(world, machine).batch_ticks(), Some(80));
        advance(world, 61);
        assert_eq!(
            (
                station(world, machine).output,
                station(world, machine).progress
            ),
            (2, 0)
        );
        action(world, SurvivalAction::Collect, "Iron collected");
        action(world, SurvivalAction::Collect, "Furnace has no output");
        assert_eq!(count(world, Item::Iron), 2);
        advance(world, 18);
        assert_eq!(station(world, machine).output, 1);
        assert_eq!(station(world, machine).input_count(), 13);
    }
    assert_eq!(game.snapshot(), restored.snapshot());
}

#[test]
fn world_coordinate_control_has_the_same_results_at_section_boundaries() {
    for offset_x in [0, 10, -6] {
        let mut snapshot = Game::runtime_lab().snapshot();
        let offset = [offset_x, 0, 0];
        snapshot.player.feet[0] += offset_x as f32;
        for (section, values) in std::mem::take(&mut snapshot.sections) {
            for (index, state) in SectionIndex::all().zip(values) {
                let source = section
                    .origin()
                    .checked_offset(index.coordinates())
                    .unwrap();
                let (target, local) = source.checked_offset(offset).unwrap().split();
                snapshot
                    .sections
                    .entry(target)
                    .or_insert_with(|| vec![AIR; SECTION_BLOCKS])[local.offset()] = state;
            }
        }
        let mut survival = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
        for furnace in survival["furnaces"].as_array_mut().unwrap() {
            let x = furnace["position"][0].as_i64().unwrap();
            furnace["position"][0] = serde_json::json!(x + i64::from(offset_x));
        }
        snapshot.survival = Some(serde_json::from_value(survival).unwrap());
        let mut game = Game::restore(snapshot).unwrap();
        let trial = BlockPosition([5 + offset_x, 1, 5]);
        let control = BlockPosition([7 + offset_x, 1, 5]);
        let machine = BlockPosition([6 + offset_x, 1, 6]);
        let step = game.step(
            Motion::default(),
            &[
                Action::Control(ControlAction::ToggleFurnaceStrategy(trial)),
                Action::Control(ControlAction::SetSmelterModule(Some(SmelterModule {
                    revision: 1,
                    state_schema: 1,
                    cycle_ticks: 80,
                }))),
                Action::Control(ControlAction::DeployModuleSmelter(machine)),
            ],
        );
        assert!(
            step.outcomes
                .iter()
                .all(|outcome| matches!(outcome, Outcome::Control(Ok(_))))
        );
        assert!(step.changed_sections.contains(&machine.split().0));
        advance(&mut game, 199);
        assert_eq!(station(&game, trial).output, 2);
        assert_eq!(station(&game, control).output, 1);
        assert!(station(&game, machine).is_module_owned());
        assert_eq!(game.player().feet[1], 1.0);
    }
}

#[test]
fn output_bin_keeps_contents_and_transfer_timing_in_sqlite() {
    let mut game = Game::runtime_lab();
    craft(&mut game, Item::OutputBin);
    aim_from_lab_floor(&mut game, [6, 0, 5]);
    let bin = game
        .aim()
        .unwrap()
        .block
        .checked_offset(game.aim().unwrap().face)
        .unwrap();
    let slot = slot(&game, Item::OutputBin);
    action(&mut game, SurvivalAction::Place(slot), "Block placed");
    advance(&mut game, 220);
    let output_bin = |game: &Game| {
        let bin = game.survival().unwrap().output_bin(bin).unwrap();
        (bin.ingots(), bin.cooldown_ticks())
    };
    assert_eq!(output_bin(&game).0, 1);
    let file = Scratch::new();
    let before = game.snapshot();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut restored = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert_eq!(restored.snapshot(), before);
    for world in [&mut game, &mut restored] {
        advance(world, 200);
        assert_eq!(output_bin(world).0, 2);
        aim_from_lab_floor(world, bin.0);
        action(world, SurvivalAction::Collect, "Bin ingots collected");
        assert_eq!(count(world, Item::Iron), 2);
        assert_eq!(output_bin(world).0, 0);
    }
    assert_eq!(restored.snapshot(), game.snapshot());
}

#[test]
fn output_bin_interaction_reverses_and_restores_lid_motion() {
    let mut game = Game::runtime_lab();
    craft(&mut game, Item::OutputBin);
    aim_from_lab_floor(&mut game, [6, 0, 5]);
    let hit = game.aim().unwrap();
    let target = hit.block.checked_offset(hit.face).unwrap();
    let selected = slot(&game, Item::OutputBin);
    action(&mut game, SurvivalAction::Place(selected), "Block placed");
    aim_from_lab_floor(&mut game, target.0);
    action(&mut game, SurvivalAction::Load(0), "Output bin opened");
    let progress = |game: &Game| {
        game.survival()
            .unwrap()
            .output_bin(target)
            .unwrap()
            .lid_progress(game.tick())
    };
    assert_eq!(progress(&game), [0.1, 0.2]);
    action(&mut game, SurvivalAction::Load(0), "Output bin closed");
    assert_eq!(progress(&game), [0.0, 0.0]);
    action(&mut game, SurvivalAction::Load(0), "Output bin opened");
    advance(&mut game, 1);
    let file = Scratch::new();
    let before = game.snapshot();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut reopened = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert_eq!(reopened.snapshot(), before);
    assert_eq!(progress(&reopened), [0.2, 0.3]);
    advance(&mut reopened, 10);
    assert_eq!(progress(&reopened), [1.0, 1.0]);
}

#[test]
fn signal_waiting_in_a_save_moves_each_block_once() {
    let mut snapshot = Game::runtime_lab().snapshot();
    let switch = BlockPosition([8, 1, 10]);
    let wire = BlockPosition([9, 1, 10]);
    let actuator = BlockPosition([10, 1, 10]);
    let source = BlockPosition([11, 1, 10]);
    let destination = BlockPosition([12, 1, 10]);
    for (position, state) in [
        (switch, SIGNAL_SWITCH),
        (wire, SIGNAL_WIRE),
        (actuator, ACTUATOR),
        (source, STONE),
    ] {
        let (section, index) = position.split();
        snapshot.sections.get_mut(&section).unwrap()[index.offset()] = state;
    }
    let mut game = Game::restore(snapshot).unwrap();
    aim_from_lab_floor(&mut game, switch.0);
    action(&mut game, SurvivalAction::Load(0), "Signal enabled");
    assert_eq!(game.world().block(actuator), Some(ACTUATOR));

    let file = Scratch::new();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut restored = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert_eq!(game.snapshot(), restored.snapshot());
    for world in [&mut game, &mut restored] {
        advance(world, 12);
        assert_eq!(world.world().block(actuator), Some(ACTUATOR_ON));
        assert_eq!(world.world().block(source), Some(AIR));
        assert_eq!(world.world().block(destination), Some(STONE));
        assert_eq!(world.world().block(BlockPosition([13, 1, 10])), Some(AIR));
    }
    assert_eq!(game.snapshot(), restored.snapshot());
}
