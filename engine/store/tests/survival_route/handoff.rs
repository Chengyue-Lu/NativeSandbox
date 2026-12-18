use super::{Scratch, action, advance, aim_at, collect_ground, count, gather, slot};
use engine_core::{
    AIR, Action, BRICK_CHARCOAL_PIT_STRUCTURE, BlockPosition, BlockState, ControlAction,
    CraftingStation, FarmingTask, Game, HorizontalFacing, InventorySlot, Motion, Outcome,
    SECTION_BLOCKS, SlotAction, StoneAgeProgress, StoneAgeTask, SurvivalAction,
    content::{
        BAG_SIZE, CRAFTING_TABLE, DIRT, DRY_ADOBE, FIRED_ADOBE, FluidKind, GATE_X, GATE_X_OPEN,
        Item, RIPE_CROP, SHORT_AXLE, WATER_MILL, WOOD_FENCE, WOODEN_FLUME, WOODEN_SPRINKLER,
        WOODEN_WATER_VALVE, WOODEN_WATER_VALVE_OPEN,
    },
    farmstead, guide,
    large_kiln::Chamber,
};
use engine_store::WorldStore;
use serde_json::json;

const KILN: BlockPosition = BlockPosition([8, 2, 8]);
const BACK_WALL: BlockPosition = BlockPosition([8, 2, 7]);
const GATE: BlockPosition = BlockPosition([22, 1, 4]);
const ANIMAL: u64 = 1;
const WHEEL: BlockPosition = BlockPosition([36, 3, 9]);
const MILL: BlockPosition = BlockPosition([38, 3, 9]);
const TANK: BlockPosition = BlockPosition([36, 4, 12]);
const VALVE: BlockPosition = BlockPosition([37, 4, 12]);
const NOZZLE: BlockPosition = BlockPosition([38, 4, 12]);
const FIELD: BlockPosition = BlockPosition([38, 1, 12]);
const CABINET: BlockPosition = BlockPosition([45, 1, 10]);
const TABLE: BlockPosition = BlockPosition([4, 1, 5]);
const ADVANCED: BlockPosition = BlockPosition([6, 1, 5]);
const LARGE_KILN: BlockPosition = BlockPosition([14, 2, 10]);
const LARGE_PIT: BlockPosition = BlockPosition([29, 2, 7]);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bank {
    High,
    Flat,
}

fn new_lab_world(bank: Bank) -> Game {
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
    // The flat bank takes all its water from the same stream that drives the mill.
    // The tank and cabinet start unplaced, the field untilled, and the valve shut.
    for (offset, state) in farmstead::WATERWHEEL.blueprint().cells() {
        place(WHEEL.checked_offset(offset).unwrap(), state);
    }
    let water = FluidKind::Water;
    for (at, state) in [
        ([36, 1, 7], water.source()),
        ([36, 1, 8], water.flow_state(7)),
        ([37, 3, 9], SHORT_AXLE),
        (MILL.0, WATER_MILL),
        ([36, 3, 12], DIRT),
        (VALVE.0, WOODEN_WATER_VALVE),
        (NOZZLE.0, WOODEN_SPRINKLER),
        (FIELD.0, DIRT),
    ] {
        place(BlockPosition(at), state);
    }
    let (species, health) = match bank {
        Bank::High => {
            for (offset, state) in Chamber::One.blueprint().cells().skip(1) {
                if offset != [0, 1, 0] {
                    place(
                        LARGE_KILN
                            .checked_offset(HorizontalFacing::South.rotate(offset))
                            .unwrap(),
                        state,
                    );
                }
            }
            for (offset, state) in BRICK_CHARCOAL_PIT_STRUCTURE.blueprint().cells().skip(1) {
                place(
                    LARGE_PIT
                        .checked_offset(HorizontalFacing::South.rotate(offset))
                        .unwrap(),
                    state,
                );
            }
            place(BlockPosition([34, 4, 12]), water.source());
            place(BlockPosition([35, 4, 12]), WOODEN_FLUME);
            ("cow", 3)
        }
        Bank::Flat => {
            place(TABLE, CRAFTING_TABLE);
            place(BlockPosition([36, 4, 11]), WOODEN_FLUME + 1);
            ("chicken", 1)
        }
    };
    let mut survival = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    survival["wildlife"]["animals"] = json!([{
        "id": ANIMAL, "kind": species, "position": [22, 1, 6], "home": [22, 1, 6],
        "direction": 0, "age": engine_core::WORLD_DAY_TICKS, "health": health,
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

fn tame_animal(game: &mut Game, bait: Item) {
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
    let kind = animal.kind;
    let [x, y, z] = animal.center_at(game.tick());
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [x, 1.0, z + 1.35];
    snapshot.player.yaw = 0.0;
    snapshot.player.pitch = (y - snapshot.player.eye()[1]).atan2(1.35);
    snapshot.player.vertical_speed = 0.0;
    snapshot.player.horizontal_motion = [0.0; 2];
    *game = Game::restore(snapshot).unwrap();
    assert_eq!(game.target_animal().unwrap().id, ANIMAL);
    let bait = slot(game, bait);
    action(
        game,
        SurvivalAction::UseAnimal {
            id: ANIMAL,
            slot: bait,
        },
        "已驯养",
    );
    assert!(milestones(game).achieved(StoneAgeTask::TameAnimal));
    println!("T0 tamed {kind:?} at tick {}", game.tick());
}

fn kiln_load(game: &mut Game, item: Item, expected: &str) {
    let selected = slot(game, item);
    action(game, SurvivalAction::Load(selected), expected);
}

fn reopen(store: &mut WorldStore, game: &Game) -> Game {
    store.save(game).unwrap();
    store.load().unwrap().unwrap()
}

fn make_lift_before_farming(game: &mut Game) {
    let recipes = guide::entries(true, None);
    for (station, item) in [
        (CraftingStation::Table(TABLE), Item::AdvancedWorkbench),
        (
            CraftingStation::AdvancedTable(ADVANCED),
            Item::WaterwheelBuckets,
        ),
    ] {
        let at = station.bench_position().unwrap();
        let recipe = recipes
            .iter()
            .find(|entry| entry.gets(item) && entry.transfer_for(station).is_some())
            .unwrap();
        let use_station = |action| SurvivalAction::Inventory { station, action };
        let result = use_station(SlotAction::Quick(InventorySlot::Result));
        aim_at(game, at.0);
        action(
            game,
            use_station(SlotAction::FillRecipe(
                recipe.transfer_for(station).unwrap(),
            )),
            "",
        );
        action(game, result, "Workbench order started");
        advance(game, recipe.ticks.unwrap() + 1);
        aim_at(game, at.0);
        action(game, result, "Workbench output taken");
        assert_eq!(count(game, item), 1);
        if item == Item::AdvancedWorkbench {
            place_on_support(game, ADVANCED, item);
        }
    }
    assert_eq!(milestones(game).first_advanced_workbench, Some(TABLE));
    println!(
        "Advanced bench and lift buckets ready before T0 graduation at tick {}",
        game.tick()
    );
    assert!(!milestones(game).complete());
}

fn reach_farming(bank: Bank, store: &mut WorldStore) -> Game {
    let mut game = new_lab_world(bank);
    for task in StoneAgeTask::T0_GRADUATION {
        assert!(!milestones(&game).achieved(task));
    }
    assert_eq!(milestones(&game).first_grain_storage, None);
    assert_eq!(milestones(&game).first_powered_product, None);
    assert_eq!(milestones(&game).first_sprinkler_delivery, None);
    let common = [
        (Item::WetAdobe, 11),
        (Item::KilnCore, 1),
        (Item::Log, 5),
        (Item::Charcoal, 3),
        (Item::Bark, 3),
        (Item::DryBrick, 1),
        (Item::FireDrill, 1),
        (Item::DryJar, 1),
        (Item::GrainCabinet, 1),
        (Item::WoodenWaterTank, 1),
        (Item::Hoe, 1),
        (Item::Seeds, 1),
    ];
    let supplies: &[(Item, u16)] = match bank {
        Bank::High => &[(Item::GrassFiber, 1), (Item::Wheat, 2)],
        Bank::Flat => &[
            (Item::Seeds, 1),
            (Item::Lumber, 9),
            (Item::FiredBrick, 2),
            (Item::GrassCord, 2),
        ],
    };
    for (item, count) in common.into_iter().chain(supplies.iter().copied()) {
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
    match bank {
        Bank::High => assert!(!milestones(&game).achieved(StoneAgeTask::TameAnimal)),
        Bank::Flat => {
            tame_animal(&mut game, Item::Seeds);
            make_lift_before_farming(&mut game);
        }
    }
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
        kiln_load(&mut game, Item::Charcoal, "Kiln fuel loaded");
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
    advance(&mut game, 120 * 20);
    game = reopen(store, &game);
    assert_eq!(milestones(&game).first_pottery, None);
    advance(&mut game, 140 * 20);
    assert_eq!(milestones(&game).first_pottery, None);
    advance(&mut game, 220 * 20);
    assert_eq!(milestones(&game).first_pottery, None);
    kiln_load(&mut game, Item::FireDrill, "Ceramic vessel taken");
    assert_eq!(count(&game, Item::CeramicJar), 1);
    assert_eq!(milestones(&game).first_pottery, Some(KILN));
    assert!(!milestones(&game).complete());
    kiln_load(&mut game, Item::DryBrick, "Dry brick loaded");
    kiln_load(&mut game, Item::Charcoal, "Kiln fuel loaded");
    kiln_load(&mut game, Item::Bark, "Kiln tinder loaded");
    kiln_load(&mut game, Item::FireDrill, "Kiln lit");
    advance(&mut game, 160 * 20);
    game = reopen(store, &game);
    assert!(!milestones(&game).complete());
    assert_eq!(milestones(&game).first_small_kiln_bricks, None);
    aim_kiln(&mut game);
    kiln_load(&mut game, Item::FireDrill, "Fired bricks taken");
    assert_eq!(milestones(&game).first_small_kiln_bricks, Some(KILN));
    assert!(milestones(&game).complete());
    assert!(!milestones(&game).farming_complete());
    println!("T0 collected first ceramic at tick {}", game.tick());

    assert_eq!(milestones(&game).first_sown, None);
    assert_eq!(game.world().block(FIELD), Some(DIRT));
    game
}

fn store_and_mill(game: &mut Game) {
    place_on_support(game, CABINET, Item::GrainCabinet);
    aim_at(game, CABINET.0);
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
    let wheat = slot(game, Item::Wheat);
    action(
        game,
        inventory(cabinet, SlotAction::Quick(InventorySlot::Bag(wheat))),
        "",
    );
    assert_eq!(milestones(game).first_grain_cabinet, Some(CABINET));
    assert_eq!(milestones(game).first_grain_storage, Some(CABINET));
    assert_eq!(count(game, Item::Wheat), 0);
    assert!(!milestones(game).farming_complete());
    println!("T1 stored grain at tick {}", game.tick());
    action(
        game,
        inventory(cabinet, SlotAction::Quick(InventorySlot::Container(0))),
        "",
    );
    assert!(count(game, Item::Wheat) > 0);

    aim_at(game, MILL.0);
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
    action(game, inventory(mill, SlotAction::FillRecipe(recipe)), "");
    action(game, result, "Workbench order started");
    advance(game, 100);
    assert_eq!(milestones(game).first_powered_product, None);
    assert_eq!(count(game, Item::CoarseFlour), 0);
    aim_at(game, MILL.0);
    action(game, result, "Workbench output taken");
    assert_eq!(count(game, Item::CoarseFlour), 1);
    assert_eq!(milestones(game).first_powered_product, Some(MILL));
    println!("T1 collected powered flour at tick {}", game.tick());
}

fn install_buckets(game: &mut Game) {
    let buckets = slot(game, Item::WaterwheelBuckets);
    aim_at(game, WHEEL.0);
    action(game, SurvivalAction::Load(buckets), "已安装提水斗");
    let mode = game.survival().unwrap();
    assert!(mode.wheel_buckets(WHEEL));
    assert!(!mode.farm_powered(game.world(), MILL));
}

fn sow_and_irrigate(game: &mut Game, bank: Bank) {
    place_on_support(game, TANK, Item::WoodenWaterTank);
    aim_at(game, FIELD.0);
    let hoe = slot(game, Item::Hoe);
    action(game, SurvivalAction::Till(hoe), "Soil tilled");
    aim_at(game, FIELD.0);
    let seed = slot(game, Item::Seeds);
    action(game, SurvivalAction::Sow(seed), "Seeds planted");
    advance(game, 40);
    assert_eq!(milestones(game).first_sprinkler_delivery, None);
    assert!(!milestones(game).farming_complete());
    if bank == Bank::Flat {
        let (amount, _, supplied) = game.survival().unwrap().irrigation_tank(TANK).unwrap();
        assert_eq!(amount, 0);
        assert!(!supplied);
        install_buckets(game);
        advance(game, 40);
        let (amount, _, supplied) = game.survival().unwrap().irrigation_tank(TANK).unwrap();
        assert!(supplied && amount > 0);
        assert_eq!(milestones(game).first_sprinkler_delivery, None);
    }
    aim_at(game, VALVE.0);
    action(game, SurvivalAction::Load(BAG_SIZE - 1), "水阀已打开");
    for _ in 0..600 {
        if milestones(game).first_sprinkler_delivery.is_some() {
            break;
        }
        advance(game, 1);
    }
    assert_eq!(milestones(game).first_sprinkler_delivery, Some(FIELD));
    assert!(game.survival().unwrap().sprinkler_active(NOZZLE));
    assert_eq!(milestones(game).first_water_tank, Some(TANK));
    match bank {
        Bank::High => assert_eq!(milestones(game).first_gravity_fill, Some(TANK)),
        Bank::Flat => assert_eq!(milestones(game).first_lifted_fill, Some(TANK)),
    }
    println!("T1 watered planted farmland at tick {}", game.tick());
}

fn reopen_farming(store: &mut WorldStore, game: Game) -> Game {
    assert!(!milestones(&game).farming_complete());
    let expected = milestones(&game).clone();
    let mut game = reopen(store, &game);
    assert_eq!(milestones(&game), &expected);
    assert!(!milestones(&game).farming_complete());
    assert_eq!(milestones(&game).first_operating_dam, None);
    assert_eq!(count(&game, Item::IronOre), 0);
    assert_eq!(count(&game, Item::CeramicJar), 1);
    assert_eq!(game.world().block(VALVE), Some(WOODEN_WATER_VALVE_OPEN));
    assert_eq!(game.world().block(BACK_WALL), Some(FIRED_ADOBE));
    advance(&mut game, 20);
    assert!(game.survival().unwrap().sprinkler_active(NOZZLE));
    assert!(game.survival().unwrap().irrigation_tank(TANK).unwrap().2);
    println!("SQLite reopened with the same six milestones, no mining or dam");
    game
}

fn face_hearth(game: &mut Game, center: BlockPosition) {
    let [x, y, z] = center.0;
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [x as f32 + 0.5, y as f32 - 1.0, z as f32 + 3.5];
    snapshot.player.vertical_speed = 0.0;
    snapshot.player.horizontal_motion = [0.0; 2];
    snapshot.player.yaw = 0.0;
    snapshot.player.pitch = 0.0;
    *game = Game::restore(snapshot).unwrap();
}

#[test]
fn farming_handoff_requires_five_live_milestones_instead_of_original_three() {
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    let mut game = reach_farming(Bank::High, &mut store);
    store_and_mill(&mut game);
    assert!(!milestones(&game).farming_complete());
    sow_and_irrigate(&mut game, Bank::High);
    let mut game = reopen_farming(&mut store, game);
    assert!(milestones(&game).farming_task_achieved(FarmingTask::Power));
    assert!(!milestones(&game).farming_task_achieved(FarmingTask::Irrigated));

    let crop = FIELD.checked_offset([0, 1, 0]).unwrap();
    advance(&mut game, 3_200);
    gather(&mut game, crop.0, RIPE_CROP, Item::Wheat, None);
    assert!(milestones(&game).farming_task_achieved(FarmingTask::Irrigated));

    for (item, count) in [
        (Item::Rice, 64),
        (Item::LargeKilnCore, 1),
        (Item::FiredBrick, 1),
        (Item::DryBrick, 1),
        (Item::Charcoal, 1),
        (Item::BrickCharcoalPit, 1),
        (Item::Log, 3),
        (Item::Bark, 1),
        (Item::DryGrass, 1),
    ] {
        assert_eq!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count
                })],
            )
            .outcomes,
            [Outcome::Control(Ok(item.label()))],
        );
    }

    assert!(!milestones(&game).farming_task_achieved(FarmingTask::Reserve));
    aim_at(&mut game, CABINET.0);
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(CABINET))]
        )
        .outcomes,
        [Outcome::ChestOpened(CABINET)],
    );
    let rice = slot(&game, Item::Rice);
    action(
        &mut game,
        SurvivalAction::Inventory {
            station: CraftingStation::GrainCabinet(CABINET),
            action: SlotAction::Quick(InventorySlot::Bag(rice)),
        },
        "",
    );
    assert!(milestones(&game).farming_task_achieved(FarmingTask::Reserve));
    action(&mut game, SurvivalAction::CloseInventory, "");

    place_on_support(&mut game, LARGE_KILN, Item::LargeKilnCore);
    place_on_support(
        &mut game,
        LARGE_KILN.checked_offset([0, 1, 0]).unwrap(),
        Item::FiredBrick,
    );
    face_hearth(&mut game, LARGE_KILN);
    assert_eq!(game.aim().unwrap().block, LARGE_KILN);
    kiln_load(&mut game, Item::DryBrick, "Dry brick loaded");
    for (item, expected) in [
        (Item::Charcoal, "Kiln fuel loaded"),
        (Item::Bark, "Kiln tinder loaded"),
        (Item::FireDrill, "Kiln lit"),
    ] {
        kiln_load(&mut game, item, expected);
    }
    advance(&mut game, 20 * 430);
    assert!(!milestones(&game).farming_task_achieved(FarmingTask::Brick));
    action(
        &mut game,
        SurvivalAction::Inventory {
            station: CraftingStation::Kiln(LARGE_KILN),
            action: SlotAction::Quick(InventorySlot::Container(2)),
        },
        "Fired bricks taken",
    );
    assert!(milestones(&game).farming_task_achieved(FarmingTask::Brick));
    assert!(!milestones(&game).farming_complete());

    face_hearth(&mut game, LARGE_PIT);
    let door = slot(&game, Item::BrickCharcoalPit);
    action(&mut game, SurvivalAction::Place(door), "Block placed");
    assert_eq!(game.aim().unwrap().block, LARGE_PIT);
    for (item, expected) in [
        (Item::Log, "已放入第一段原木"),
        (Item::DryGrass, "已装入引火物"),
        (Item::FireDrill, "已点火，空手右键封门"),
    ] {
        kiln_load(&mut game, item, expected);
    }
    let hand = SurvivalAction::Load(BAG_SIZE - 1);
    action(&mut game, hand, "已封门，等待炭化");
    advance(&mut game, 20 * 704);
    action(&mut game, hand, "炭坑门已打开");
    assert!(!milestones(&game).farming_complete());
    action(&mut game, hand, "Charcoal collected");
    assert!(milestones(&game).farming_complete());
    assert!(!milestones(&game).farming_task_achieved(FarmingTask::Research));
    let mut game = reopen(&mut store, &game);
    assert!(milestones(&game).farming_complete());
    assert!(
        FarmingTask::GRADUATION
            .into_iter()
            .all(|task| milestones(&game).farming_task_achieved(task))
    );
    assert_eq!(count(&game, Item::IronOre), 0);
    assert_eq!(count(&game, Item::CopperChisel), 0);
    advance(&mut game, 20);
    assert!(game.survival().unwrap().sprinkler_active(NOZZLE));
    println!(
        "T2 opened after all five earned results, SQLite reopen at tick {}",
        game.tick()
    );
}

#[test]
fn flat_bank_chicken_farm_lifts_water_then_mills_its_first_harvest() {
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    let mut game = reach_farming(Bank::Flat, &mut store);
    assert_eq!(milestones(&game).first_advanced_workbench, Some(TABLE));
    assert_eq!(count(&game, Item::Wheat), 0);
    sow_and_irrigate(&mut game, Bank::Flat);
    assert_eq!(milestones(&game).first_grain_storage, None);
    assert_eq!(milestones(&game).first_powered_product, None);
    assert!(!milestones(&game).farming_complete());

    let crop = FIELD.checked_offset([0, 1, 0]).unwrap();
    advance(&mut game, 3_200);
    gather(&mut game, crop.0, RIPE_CROP, Item::Wheat, None);
    collect_ground(&mut game, crop.0, Item::Seeds, 0);
    let grain = count(&game, Item::Wheat);
    assert!((2..=3).contains(&grain));
    assert_eq!(count(&game, Item::Seeds), 2);
    collect_ground(&mut game, crop.0, Item::LongStraw, 0);
    assert_eq!(count(&game, Item::LongStraw), 1);
    aim_at(&mut game, WHEEL.0);
    action(
        &mut game,
        SurvivalAction::Load(BAG_SIZE - 1),
        "已取下提水斗",
    );
    assert!(game.survival().unwrap().farm_powered(game.world(), MILL));
    let before = game.survival().unwrap().irrigation_tank(TANK).unwrap().0;
    store_and_mill(&mut game);
    let (after, _, supplied) = game.survival().unwrap().irrigation_tank(TANK).unwrap();
    assert!(!supplied && after < before);
    assert_eq!(count(&game, Item::Wheat), grain - 1);
    assert!(!milestones(&game).farming_complete());
    println!("T1 route reached at tick {}", game.tick());
    install_buckets(&mut game);
    let mut game = reopen_farming(&mut store, game);
    let mode = game.survival().unwrap();
    assert!(mode.wheel_buckets(WHEEL));
    assert!(!mode.farm_powered(game.world(), MILL));
    assert!(mode.irrigation_tank(TANK).unwrap().0 > after);
    assert_eq!(count(&game, Item::CoarseFlour), 1);
    aim_at(&mut game, FIELD.0);
    let seed = slot(&game, Item::Seeds);
    action(&mut game, SurvivalAction::Sow(seed), "Seeds planted");
    advance(&mut game, 40);
    assert!(game.survival().unwrap().crop_growth_at(crop).unwrap() > 0.0);
    assert_eq!(count(&game, Item::Seeds), 1);
}
