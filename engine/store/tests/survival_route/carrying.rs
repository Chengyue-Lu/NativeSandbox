use super::{Scratch, action, advance, aim_at, aim_from_lab_floor, count, slot};
use engine_core::{
    AIR, Action, BlockPosition, CarryLoad, ControlAction, CraftingStation, Game, InventorySlot,
    Motion, Outcome, SECTION_BLOCKS, SlotAction, SurvivalAction,
    content::{ADVANCED_WORKBENCH, DIRT, Item, SPRING, Stack},
    guide,
};
use engine_store::WorldStore;
use serde_json::json;

const TABLE: BlockPosition = BlockPosition([4, 1, 7]);
const PLAYER: CraftingStation = CraftingStation::Player;

fn level(floor: u32) -> Game {
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [7.5, 1.0, 13.5];
    fixture.player.yaw = 0.0;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = floor;
        }
    }
    blocks[TABLE.split().1.offset()] = ADVANCED_WORKBENCH;
    fixture.sections.insert(TABLE.split().0, blocks);
    Game::restore(fixture).unwrap()
}

fn give(game: &mut Game, item: Item, mut count: u16) {
    while count > 0 {
        let amount = count.min(64);
        let result = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count: amount,
            })],
        );
        assert_eq!(result.outcomes, [Outcome::Control(Ok(item.label()))]);
        count -= amount;
    }
}

fn load(game: &Game) -> CarryLoad {
    game.survival().unwrap().carry_load()
}

fn transfer(game: &mut Game, station: CraftingStation, command: SlotAction) {
    action(
        game,
        SurvivalAction::Inventory {
            station,
            action: command,
        },
        "",
    );
}

fn quick(game: &mut Game, station: CraftingStation, item: Item) {
    let index = slot(game, item);
    transfer(game, station, SlotAction::Quick(InventorySlot::Bag(index)));
}

fn reopen(game: &Game) -> Game {
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    assert_eq!(load(&reopened), load(game));
    reopened
}

#[test]
fn real_steps_obey_bulk_thresholds_and_charge_only_distance_once() {
    for (units, slowed, heavy, blocked) in [
        (21, false, false, false),
        (22, true, false, false),
        (42, true, false, false),
        (43, true, true, false),
        (85, true, true, false),
        (86, true, true, true),
    ] {
        let mut game = level(DIRT);
        give(&mut game, Item::Log, units);
        let load = load(&game);
        assert_eq!(load.points(), f32::from(units * 6));
        assert_eq!(load.speed_factor() < 1.0, slowed);
        assert_eq!(load.speed_factor() < 0.8, heavy);
        assert_eq!(load.over_limit(), blocked);
    }

    for (points, speed, cost) in [
        (128, 1.0, 1.0),
        (192, 0.9, 1.25),
        (256, 0.8, 1.5),
        (320, 0.68125, 1.84375),
        (384, 0.525, 2.375),
        (448, 0.33125, 3.09375),
        (512, 0.1, 4.0),
    ] {
        for (floor, road, sprint) in [
            (DIRT, 1.0, false),
            (Item::PavingBrick.block().unwrap(), 1.1, false),
            (DIRT, 1.0, true),
        ] {
            let mut game = level(floor);
            give(&mut game, Item::Stone, points / 4);
            assert!((load(&game).speed_factor() - speed).abs() < 0.0001);
            assert!((load(&game).exertion_factor() - cost).abs() < 0.0001);
            let before = game.player().feet[2];
            let saturation = game.survival().unwrap().saturation();
            let mut traveled_cm = 0.0;
            for _ in 0..20 {
                let previous = game.player().feet[2];
                game.step(
                    Motion {
                        forward: 1.0,
                        sprint,
                        ..Motion::default()
                    },
                    &[],
                );
                traveled_cm += ((previous - game.player().feet[2]) * 100.0).round();
            }
            let distance = before - game.player().feet[2];
            let rate = if sprint { 5.5 } else { 4.2 * road };
            assert!(
                (distance - rate * speed).abs() < 0.0001,
                "weight {points}, actual {distance}"
            );
            let spent = saturation - game.survival().unwrap().saturation();
            let units = if sprint {
                distance * 1000.0 * cost
            } else {
                distance * 100.0 * (cost - 1.0)
            };
            let expected = if points == 128 && sprint {
                // Light sprinting retains the existing rounded-centimetre rule.
                traveled_cm * 10.0 / 40000.0
            } else {
                units / 40000.0
            };
            assert!(
                (spent - expected).abs() < 0.00003,
                "weight {points}, sprint {sprint}, actual {spent}, expected {expected}"
            );
        }
    }
}

#[test]
fn mixed_overload_blocks_input_in_water_and_on_land_until_unloaded() {
    let mut game = level(DIRT);
    give(&mut game, Item::IronOre, 42);
    give(&mut game, Item::FiredBrick, 1);
    assert_eq!(load(&game).points(), 256.0);
    give(&mut game, Item::Stone, 64);
    assert_eq!(load(&game).points(), 512.0);
    give(&mut game, Item::Wheat, 1);
    assert_eq!(load(&game).points(), 513.0);
    let mut game = reopen(&game);
    let motion = Motion {
        forward: 1.0,
        right: 1.0,
        sprint: true,
        jump: true,
        look: [0.3, 0.3],
        ..Motion::default()
    };
    let start = game.player();
    game.step(motion, &[]);
    assert_eq!(game.player().feet, start.feet);
    assert_ne!(game.player().yaw, start.yaw);
    let mut lake = game.snapshot();
    let cells = lake.sections.get_mut(&TABLE.split().0).unwrap();
    for y in 1..=3 {
        cells[BlockPosition([7, y, 13]).split().1.offset()] = SPRING;
    }
    let mut floating = Game::restore(lake).unwrap();
    floating.step(motion, &[]);
    assert_eq!(floating.player().feet, start.feet);
    assert!(!floating.player().swimming);
    let wheat = slot(&game, Item::Wheat);
    action(&mut game, SurvivalAction::Drop(wheat), "Item dropped");
    assert_eq!(load(&game).points(), 512.0);
    game.step(motion, &[]);
    assert!(game.player().feet[1] > start.feet[1]);
}

#[test]
fn pickup_splits_a_drop_at_the_limit_and_retains_its_remainder() {
    let mut game = level(DIRT);
    give(&mut game, Item::BirchLog, 84);
    give(&mut game, Item::Rice, 2);
    let mut snap = game.snapshot();
    let mut mode = serde_json::to_value(snap.survival.take().unwrap()).unwrap();
    mode["drops"] = json!([
        {"position":[7,1,13], "stack":Stack::new(Item::Log,3), "lockout":0},
        {"position":[7,1,13], "stack":Stack::new(Item::Wheat,5), "lockout":0}
    ]);
    snap.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(snap).unwrap();
    let step = game.step(Motion::default(), &[]);
    assert!(step.picked_up_item);
    assert_eq!(count(&game, Item::Log), 1);
    assert_eq!(count(&game, Item::Wheat), 0);
    assert_eq!(load(&game).points(), 512.0);
    let mut game = reopen(&game);
    advance(&mut game, 3);
    let drops = game.survival().unwrap().drops();
    assert_eq!(drops.len(), 2);
    assert_eq!(drops[0].stack.count, 2);
    assert_eq!(drops[1].stack.count, 5);
    let index = slot(&game, Item::BirchLog);
    action(&mut game, SurvivalAction::Drop(index), "Item dropped");
    assert_eq!(count(&game, Item::Log), 2);
    assert_eq!(load(&game).points(), 512.0);
}

#[test]
fn cursor_grid_personal_orders_and_offhand_keep_their_actual_load() {
    let mut game = level(DIRT);
    give(&mut game, Item::SeedBag, 1);
    give(&mut game, Item::IronBlock, 1);
    give(&mut game, Item::Seeds, 64);
    give(&mut game, Item::LongStraw, 64);
    give(&mut game, Item::Bread, 64);
    give(&mut game, Item::StoneAxe, 1);
    assert_eq!(load(&game).points(), 54.0);
    let metal = slot(&game, Item::IronBlock);
    assert!(metal < 9);
    transfer(
        &mut game,
        PLAYER,
        SlotAction::Swap(InventorySlot::Offhand, metal),
    );
    assert_eq!(load(&game).points(), 54.0);
    for slot in [InventorySlot::Offhand, InventorySlot::Grid(0)] {
        transfer(&mut game, PLAYER, SlotAction::Click(slot, false));
        assert_eq!(load(&game).points(), 54.0);
    }
    let mut game = reopen(&game);
    action(&mut game, SurvivalAction::CloseInventory, "");
    assert_eq!(load(&game).points(), 54.0);
    let mut snap = game.snapshot();
    let mut mode = serde_json::to_value(snap.survival.take().unwrap()).unwrap();
    mode["inventory"]["slots"][18] = json!({
        "item": "sandbox:wheat_sheaf", "count": 2,
        "attributes": {
            "seed_line": {"crop":"wheat","selection":3,"abundant":true},
            "sheaf_yield":{"grain":5,"seeds":2}
        }
    });
    snap.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(snap).unwrap();
    assert_eq!(load(&game).points(), 64.0);
    let recipe = guide::entries(true, None)
        .iter()
        .filter(|entry| entry.gets(Item::ChaffedWheat) && entry.uses(Item::WheatSheaf))
        .find_map(|entry| entry.transfer_for(PLAYER))
        .unwrap();
    transfer(&mut game, PLAYER, SlotAction::FillRecipe(recipe));
    let order = SurvivalAction::Inventory {
        station: PLAYER,
        action: SlotAction::Quick(InventorySlot::Result),
    };
    action(&mut game, order, "Workbench order started");
    assert_eq!(load(&game).points(), 64.0);
    advance(&mut game, 100);
    assert_eq!(load(&game).points(), 64.0);
    action(&mut game, order, "Workbench output taken");
    assert_eq!(load(&game).points(), 64.0);
}

#[test]
fn equipped_pack_halves_whole_logs_and_nested_grain_once_and_survives_removal() {
    let mut game = level(DIRT);
    for (item, n) in [
        (Item::CottonCloth, 3),
        (Item::CottonThread, 1),
        (Item::LeatherStrip, 2),
        (Item::GrainSack, 1),
        (Item::Log, 16),
    ] {
        give(&mut game, item, n);
    }
    let table = CraftingStation::AdvancedTable(TABLE);
    let recipe = guide::entries(true, None)
        .iter()
        .filter(|entry| entry.gets(Item::CottonBackpack))
        .find_map(|entry| entry.transfer_for(table))
        .unwrap();
    aim_at(&mut game, TABLE.0);
    transfer(&mut game, table, SlotAction::FillRecipe(recipe));
    let result = SurvivalAction::Inventory {
        station: table,
        action: SlotAction::Quick(InventorySlot::Result),
    };
    action(&mut game, result, "Workbench order started");
    advance(&mut game, 120);
    aim_at(&mut game, TABLE.0);
    action(&mut game, result, "Workbench output taken");
    quick(&mut game, PLAYER, Item::CottonBackpack);
    let open = SurvivalAction::OpenCottonBackpack(InventorySlot::Backpack);
    let [Outcome::CottonBackpackOpened(id)] = game
        .step(Motion::default(), &[Action::Survival(open)])
        .outcomes[..]
    else {
        panic!("equipped pack did not open")
    };
    let backpack = CraftingStation::CottonBackpack(id);
    assert_eq!(load(&game).points(), 96.0);
    quick(&mut game, backpack, Item::Log);
    assert_eq!(load(&game).points(), 48.0);
    give(&mut game, Item::Wheat, 9);
    let idx = slot(&game, Item::GrainSack);
    let [Outcome::GrainSackOpened(sack_id)] = game
        .step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenGrainSack(idx))],
        )
        .outcomes[..]
    else {
        panic!("grain sack did not open")
    };
    quick(&mut game, CraftingStation::GrainSack(sack_id), Item::Wheat);
    assert_eq!(load(&game).points(), 57.0);
    quick(&mut game, backpack, Item::GrainSack);
    assert_eq!(load(&game).points(), 52.5);
    let mut game = reopen(&game);
    assert_eq!(
        game.survival().unwrap().backpack_slots(id).unwrap()[0]
            .unwrap()
            .count,
        16
    );
    give(&mut game, Item::Stone, 112);
    assert_eq!(load(&game).points(), 500.5);
    transfer(
        &mut game,
        PLAYER,
        SlotAction::Quick(InventorySlot::Backpack),
    );
    assert_eq!(load(&game).points(), 553.0);
    let mut game = reopen(&game);
    let index = slot(&game, Item::CottonBackpack);
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenCottonBackpack(
                InventorySlot::Bag(index)
            ))]
        )
        .outcomes,
        [Outcome::CottonBackpackOpened(id)]
    );
    action(
        &mut game,
        SurvivalAction::Inventory {
            station: backpack,
            action: SlotAction::Quick(InventorySlot::Bag(index)),
        },
        "棉布背包不能装入另一个棉布背包",
    );
    quick(&mut game, PLAYER, Item::CottonBackpack);
    assert_eq!(load(&game).points(), 500.5);
    transfer(
        &mut game,
        backpack,
        SlotAction::Quick(InventorySlot::Container(1)),
    );
    assert_eq!(load(&game).points(), 505.0);
    assert_eq!(
        game.survival().unwrap().grain_sack_slots(sack_id).unwrap()[0]
            .unwrap()
            .count,
        9
    );
}

#[test]
fn unloading_wood_at_a_nearby_cart_restores_motion() {
    let mut game = level(DIRT);
    give(&mut game, Item::WoodenCart, 1);
    aim_from_lab_floor(&mut game, [7, 0, 8]);
    let selected = slot(&game, Item::WoodenCart);
    action(&mut game, SurvivalAction::Place(selected), "木车已放置");
    let (id, cart) = game.survival().unwrap().wooden_carts().next().unwrap();
    let (center, _, _) = cart.render_pose(1.0);
    let mut snap = game.snapshot();
    snap.player.feet = [center[0], center[1], center[2] + 2.65];
    snap.player.yaw = 0.0;
    snap.player.pitch = (center[1] + 0.38 - snap.player.eye()[1]).atan2(2.65);
    let mut game = Game::restore(snap).unwrap();
    give(&mut game, Item::Log, 64);
    give(&mut game, Item::Stone, 64);
    assert!(load(&game).over_limit());
    let open = Action::Survival(SurvivalAction::UseWoodenCart { id, hitch: false });
    assert_eq!(
        game.step(Motion::default(), &[open]).outcomes,
        [Outcome::WoodenCartOpened(id)]
    );
    let station = CraftingStation::WoodenCart(id);
    quick(&mut game, station, Item::Log);
    assert_eq!(load(&game).points(), 256.0);
    assert_eq!(
        game.survival()
            .unwrap()
            .wooden_carts()
            .next()
            .unwrap()
            .1
            .cargo()[0]
            .unwrap()
            .count,
        64
    );
    action(&mut game, SurvivalAction::CloseInventory, "");
    let mut game = reopen(&game);
    assert_eq!(
        game.step(Motion::default(), &[open]).outcomes,
        [Outcome::WoodenCartOpened(id)]
    );
    transfer(
        &mut game,
        station,
        SlotAction::Quick(InventorySlot::Container(0)),
    );
    assert_eq!(load(&game).points(), 640.0);
    quick(&mut game, station, Item::Log);
    action(&mut game, SurvivalAction::CloseInventory, "");
    let before = game.player().feet[2];
    game.step(
        Motion {
            forward: 1.0,
            ..Motion::default()
        },
        &[],
    );
    assert!(game.player().feet[2] < before);
}
