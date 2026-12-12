use super::{Scratch, action, advance, aim_at, count, slot};
use engine_core::{
    AIR, Action, BlockPosition, BlockState, ControlAction, CraftingStation, Game, InventorySlot,
    Motion, Outcome, SECTION_BLOCKS, SlotAction, StoneAgeProgress, StoneAgeTask, SurvivalAction,
    content::{
        BAG_SIZE, DIRT, DRY_ADOBE, FIRED_ADOBE, FluidKind, GATE_X, GATE_X_OPEN, Item, SHORT_AXLE,
        WATER_MILL, WOOD_FENCE, WOODEN_FLUME, WOODEN_SPRINKLER, WOODEN_WATER_VALVE,
        WOODEN_WATER_VALVE_OPEN,
    },
    farmstead, guide,
};
use engine_store::WorldStore;
use serde_json::json;

const KILN: BlockPosition = BlockPosition([8, 2, 8]);
const BACK_WALL: BlockPosition = BlockPosition([8, 2, 7]);
const GATE: BlockPosition = BlockPosition([22, 1, 4]);
const ANIMAL: u64 = 1;
const WHEEL: BlockPosition = BlockPosition([40, 3, 8]);
const MILL: BlockPosition = BlockPosition([42, 3, 8]);
const TANK: BlockPosition = BlockPosition([36, 4, 12]);
const VALVE: BlockPosition = BlockPosition([37, 4, 12]);
const NOZZLE: BlockPosition = BlockPosition([38, 4, 12]);
const FIELD: BlockPosition = BlockPosition([38, 1, 12]);
const CABINET: BlockPosition = BlockPosition([45, 1, 10]);

fn new_lab_world() -> Game {
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    snapshot.sections.clear();
    snapshot.player.feet = [8.5, 1.0, 11.5];
    let mut place = |at: BlockPosition, state: BlockState| {
        let (section, index) = at.split();
        snapshot
            .sections
            .entry(section)
            .or_insert_with(|| vec![AIR; SECTION_BLOCKS])[index.offset()] = state;
    };
    for x in 0..48 {
        for z in 0..16 {
            place(BlockPosition([x, 0, z]), DIRT);
        }
    }
    // A built but open enclosure, with a wild animal already standing inside.
    for x in 20..=25 {
        for z in 4..=9 {
            if x == 20 || x == 25 || z == 4 || z == 9 {
                let at = BlockPosition([x, 1, z]);
                place(at, if at == GATE { GATE_X_OPEN } else { WOOD_FENCE });
            }
        }
    }
    // Ready infrastructure for the powered mill and high-bank route.
    // The tank and cabinet start unplaced, the field untilled, and the valve shut.
    for (offset, state) in farmstead::WATERWHEEL.blueprint().cells() {
        place(WHEEL.checked_offset(offset).unwrap(), state);
    }
    let water = FluidKind::Water;
    for (at, state) in [
        ([40, 1, 6], water.source()),
        ([40, 1, 7], water.flow_state(7)),
        ([41, 3, 8], SHORT_AXLE),
        (MILL.0, WATER_MILL),
        ([34, 4, 12], water.source()),
        ([35, 4, 12], WOODEN_FLUME),
        ([36, 3, 12], DIRT),
        (VALVE.0, WOODEN_WATER_VALVE),
        (NOZZLE.0, WOODEN_SPRINKLER),
        (FIELD.0, DIRT),
    ] {
        place(BlockPosition(at), state);
    }
    let mut survival = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    survival["wildlife"]["animals"] = json!([{
        "id": ANIMAL, "kind": "cow", "position": [22, 1, 6], "home": [22, 1, 6],
        "direction": 0, "age": engine_core::WORLD_DAY_TICKS, "health": 3,
        "product_at": 0, "fed_at": null, "pen": null, "roam_after": 10000,
    }]);
    survival["wildlife"]["sequence"] = json!(ANIMAL);
    survival["vitals"]["spawn"] = json!([8, 1, 11]);
    snapshot.survival = Some(serde_json::from_value(survival).unwrap());
    Game::restore(snapshot).unwrap()
}

fn milestones(game: &Game) -> &StoneAgeProgress {
    game.survival().unwrap().stone_age_progress().unwrap()
}

fn place_on_support(game: &mut Game, at: BlockPosition, item: Item) {
    let [x, y, z] = at.0;
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [x as f32 + 0.5, y as f32 + 1.9, z as f32 + 0.5];
    snapshot.player.vertical_speed = 0.0;
    snapshot.player.horizontal_motion = [0.0; 2];
    snapshot.player.yaw = 0.0;
    snapshot.player.pitch = -1.5;
    *game = Game::restore(snapshot).unwrap();
    let hit = game.aim().unwrap();
    assert_eq!(hit.block.checked_offset(hit.face), Some(at));
    let selected = slot(game, item);
    action(game, SurvivalAction::Place(selected), "Block placed");
}

fn feed_the_wild_cow(game: &mut Game) {
    aim_at(game, GATE.0);
    action(
        game,
        SurvivalAction::Load(BAG_SIZE - 1),
        "Fence gate closed",
    );
    assert_eq!(game.world().block(GATE), Some(GATE_X));
    let animal = game
        .survival()
        .unwrap()
        .animals()
        .iter()
        .find(|animal| animal.id == ANIMAL)
        .unwrap();
    assert!(!animal.domesticated);
    let [x, y, z] = animal.center_at(game.tick());
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [x, 1.0, z + 1.35];
    snapshot.player.yaw = 0.0;
    snapshot.player.pitch = (y - snapshot.player.eye()[1]).atan2(1.35);
    snapshot.player.vertical_speed = 0.0;
    snapshot.player.horizontal_motion = [0.0; 2];
    *game = Game::restore(snapshot).unwrap();
    assert_eq!(game.target_animal().unwrap().id, ANIMAL);
    let bait = slot(game, Item::GrassFiber);
    action(
        game,
        SurvivalAction::UseAnimal {
            id: ANIMAL,
            slot: bait,
        },
        "已驯养",
    );
    assert!(milestones(game).achieved(StoneAgeTask::TameAnimal));
}

fn kiln_load(game: &mut Game, item: Item, expected: &str) {
    let selected = slot(game, item);
    action(game, SurvivalAction::Load(selected), expected);
}

fn reopen(store: &mut WorldStore, game: &Game) -> Game {
    store.save(game).unwrap();
    store.load().unwrap().unwrap()
}

#[test]
fn fresh_stone_age_world_reaches_artisan_through_six_live_milestones() {
    let mut game = new_lab_world();
    for task in StoneAgeTask::T0_GRADUATION {
        assert!(!milestones(&game).achieved(task));
    }
    assert_eq!(milestones(&game).first_grain_storage, None);
    assert_eq!(milestones(&game).first_powered_product, None);
    assert_eq!(milestones(&game).first_sprinkler_delivery, None);
    for (item, count) in [
        (Item::GrassFiber, 1),
        (Item::WetAdobe, 11),
        (Item::KilnCore, 1),
        (Item::Log, 5),
        (Item::Bark, 2),
        (Item::FireDrill, 1),
        (Item::DryJar, 1),
        (Item::GrainCabinet, 1),
        (Item::WoodenWaterTank, 1),
        (Item::Wheat, 2),
        (Item::Hoe, 1),
        (Item::Seeds, 1),
    ] {
        assert_eq!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count
                })]
            )
            .outcomes,
            [Outcome::Control(Ok(item.label()))],
        );
    }
    feed_the_wild_cow(&mut game);
    println!("T0 tamed animal at tick {}", game.tick());
    assert!(!milestones(&game).complete());

    for y in 1..=3 {
        for [x, z] in [[8, 7], [7, 8], [9, 8], [8, 8]] {
            let at = BlockPosition([x, y, z]);
            let item = if at == KILN {
                Item::KilnCore
            } else {
                Item::WetAdobe
            };
            place_on_support(&mut game, at, item);
        }
    }
    let aim_kiln = |game: &mut Game| {
        let mut snapshot = game.snapshot();
        snapshot.player.feet = [8.5, 1.0, 11.5];
        snapshot.player.horizontal_motion = [0.0; 2];
        snapshot.player.vertical_speed = 0.0;
        snapshot.player.yaw = 0.0;
        snapshot.player.pitch = 0.0;
        *game = Game::restore(snapshot).unwrap();
        assert_eq!(game.aim().unwrap().block, KILN);
    };
    aim_kiln(&mut game);
    advance(&mut game, 61 * 20);
    assert_eq!(game.world().block(BACK_WALL), Some(DRY_ADOBE));
    for round in 0..2 {
        if round == 1 {
            kiln_load(&mut game, Item::DryJar, "Dry vessel loaded");
        }
        for _ in 0..2 {
            kiln_load(&mut game, Item::Log, "Kiln fuel loaded");
        }
        kiln_load(&mut game, Item::Bark, "Kiln tinder loaded");
        kiln_load(&mut game, Item::FireDrill, "Kiln lit");
        if round == 0 {
            advance(&mut game, 154 * 20);
            assert_eq!(game.world().block(BACK_WALL), Some(FIRED_ADOBE));
            assert!(milestones(&game).achieved(StoneAgeTask::KilnBuilt));
            assert_eq!(milestones(&game).first_fired_kiln, Some(KILN));
            assert_eq!(milestones(&game).first_pottery, None);
            assert!(!milestones(&game).complete());
            println!("T0 kiln shell verified fired at tick {}", game.tick());
        }
    }
    advance(&mut game, 143 * 20);
    kiln_load(&mut game, Item::Log, "Kiln fuel loaded");
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    game = reopen(&mut store, &game);
    assert_eq!(milestones(&game).first_pottery, None);
    advance(&mut game, 180 * 20);
    assert_eq!(milestones(&game).first_pottery, None);
    advance(&mut game, 120 * 20);
    assert_eq!(milestones(&game).first_pottery, Some(KILN));
    kiln_load(&mut game, Item::FireDrill, "Ceramic vessel taken");
    assert_eq!(count(&game, Item::CeramicJar), 1);
    assert!(milestones(&game).complete());
    assert!(!milestones(&game).farming_complete());
    println!("T0 collected first ceramic at tick {}", game.tick());

    place_on_support(&mut game, CABINET, Item::GrainCabinet);
    aim_at(&mut game, CABINET.0);
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(CABINET))]
        )
        .outcomes,
        [Outcome::ChestOpened(CABINET)],
    );
    let inventory = |station, action| SurvivalAction::Inventory { station, action };
    let cabinet = CraftingStation::GrainCabinet(CABINET);
    let wheat = slot(&game, Item::Wheat);
    action(
        &mut game,
        inventory(cabinet, SlotAction::Quick(InventorySlot::Bag(wheat))),
        "",
    );
    assert_eq!(milestones(&game).first_grain_storage, Some(CABINET));
    assert!(!milestones(&game).farming_complete());
    action(
        &mut game,
        inventory(cabinet, SlotAction::Quick(InventorySlot::Chest(0))),
        "",
    );
    println!("T1 stored grain at tick {}", game.tick());

    aim_at(&mut game, MILL.0);
    let mill = CraftingStation::WaterMill(MILL);
    let recipe = guide::entries(true, None)
        .into_iter()
        .find_map(|entry| {
            (entry.gets(Item::CoarseFlour))
                .then(|| entry.transfer_for(mill))
                .flatten()
        })
        .unwrap();
    let result = inventory(mill, SlotAction::Quick(InventorySlot::Result));
    action(
        &mut game,
        inventory(mill, SlotAction::FillRecipe(recipe)),
        "",
    );
    action(&mut game, result, "Workbench order started");
    advance(&mut game, 100);
    assert_eq!(milestones(&game).first_powered_product, None);
    assert_eq!(count(&game, Item::CoarseFlour), 0);
    aim_at(&mut game, MILL.0);
    action(&mut game, result, "Workbench output taken");
    assert_eq!(count(&game, Item::CoarseFlour), 1);
    assert_eq!(milestones(&game).first_powered_product, Some(MILL));
    assert!(!milestones(&game).farming_complete());
    println!("T1 collected powered flour at tick {}", game.tick());

    place_on_support(&mut game, TANK, Item::WoodenWaterTank);
    aim_at(&mut game, FIELD.0);
    let hoe = slot(&game, Item::Hoe);
    action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    aim_at(&mut game, FIELD.0);
    let seed = slot(&game, Item::Seeds);
    action(&mut game, SurvivalAction::Sow(seed), "Seeds planted");
    advance(&mut game, 40);
    assert_eq!(milestones(&game).first_sprinkler_delivery, None);
    assert!(!milestones(&game).farming_complete());
    aim_at(&mut game, VALVE.0);
    action(&mut game, SurvivalAction::Load(BAG_SIZE - 1), "水阀已打开");
    for _ in 0..600 {
        if milestones(&game).first_sprinkler_delivery.is_some() {
            break;
        }
        advance(&mut game, 1);
    }
    assert_eq!(milestones(&game).first_sprinkler_delivery, Some(FIELD));
    assert!(game.survival().unwrap().sprinkler_active(NOZZLE));
    assert!(milestones(&game).farming_complete());
    println!(
        "T1 watered planted farmland and reached T2 at tick {}",
        game.tick()
    );

    let expected = milestones(&game).clone();
    game = reopen(&mut store, &game);
    assert_eq!(milestones(&game), &expected);
    assert!(milestones(&game).farming_complete());
    assert_eq!(milestones(&game).first_operating_dam, None);
    assert_eq!(count(&game, Item::IronOre), 0);
    assert_eq!(count(&game, Item::CeramicJar), 1);
    assert_eq!(game.world().block(VALVE), Some(WOODEN_WATER_VALVE_OPEN));
    assert_eq!(game.world().block(BACK_WALL), Some(FIRED_ADOBE));
    advance(&mut game, 20);
    assert!(game.survival().unwrap().sprinkler_active(NOZZLE));
    println!("SQLite reopened with the same six milestones, no mining or dam");
}
