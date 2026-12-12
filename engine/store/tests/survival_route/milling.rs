use super::{Scratch, action, advance, aim_at, count, slot};
use engine_core::{
    AIR, Action, BlockEdit, BlockPosition, ControlAction, CraftingStation, Game, InventorySlot,
    Motion, Outcome, SECTION_BLOCKS, SlotAction, SurvivalAction, TerrainEdit,
    content::{
        ADVANCED_WORKBENCH, BAG_SIZE, DIRT, FluidKind, Item, SHORT_AXLE, WATER_MILL,
        WOODEN_WATER_TANK, WOODEN_WATER_VALVE_Z,
    },
    farmstead::WATERWHEEL,
    guide,
};
use engine_store::WorldStore;
use serde_json::json;

#[test]
fn milling_meters_real_water_preserves_partial_work_and_holds_both_outputs() {
    let wheel = BlockPosition([8, 3, 8]);
    let axle = BlockPosition([9, 3, 8]);
    let wheel_inlet = BlockPosition([8, 1, 6]);
    let mill = BlockPosition([10, 3, 8]);
    let valve = BlockPosition([10, 3, 9]);
    let tank = BlockPosition([10, 3, 10]);
    let bench = BlockPosition([13, 1, 6]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [13.5, 1.0, 5.5];
    let mut cells = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| cells[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    for (offset, state) in WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(offset).unwrap(), state);
    }
    let water = FluidKind::Water;
    for (at, state) in [
        (wheel_inlet, water.source()),
        (BlockPosition([8, 1, 7]), water.flow_state(7)),
        (axle, SHORT_AXLE),
        (mill, WATER_MILL),
        (valve, WOODEN_WATER_VALVE_Z),
        (tank, WOODEN_WATER_TANK),
        (bench, ADVANCED_WORKBENCH),
    ] {
        put(at, state);
    }
    fixture.sections.insert(wheel.split().0, cells);
    let mut saved = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    saved["irrigation"] = json!({"tanks":[{"position":tank,"amount":240}], "buckets":[]});
    fixture.survival = Some(serde_json::from_value(saved).unwrap());
    let mut game = Game::restore(fixture).unwrap();

    let give = |game: &mut Game, item, count| {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        )
        .outcomes
    };
    for (item, amount) in [
        (Item::Wheat, 1),
        (Item::SieveFrame, 1),
        (Item::GrassFiber, 2),
        (Item::Bowl, 2),
        (Item::Soybean, 1),
        (Item::Potato, 1),
    ] {
        assert!(matches!(
            give(&mut game, item, amount).as_slice(),
            [Outcome::Control(Ok(_))]
        ));
    }
    let machine = CraftingStation::WaterMill(mill);
    let order = |game: &mut Game, station: CraftingStation, output| {
        if let Some(at) = station.bench_position() {
            aim_at(game, at.0);
        }
        let transfer = guide::entries(true, None)
            .iter()
            .filter(|rule| rule.gets(output))
            .find_map(|rule| rule.transfer_for(station))
            .expect("registered rule transfers to the actual station");
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: SlotAction::FillRecipe(transfer),
            },
            "",
        );
        if let Some(at) = station.bench_position() {
            aim_at(game, at.0);
        }
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: SlotAction::Quick(InventorySlot::Result),
            },
            "Workbench order started",
        );
    };
    let take = |game: &mut Game, station: CraftingStation, expected| {
        if let Some(at) = station.bench_position() {
            aim_at(game, at.0);
        }
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: SlotAction::Quick(InventorySlot::Result),
            },
            expected,
        );
    };
    let stock = |game: &Game| game.survival().unwrap().irrigation_tank(tank).unwrap().0;
    let elapsed = |game: &Game| game.survival().unwrap().workbench(mill).unwrap().elapsed;
    let turn_valve = |game: &mut Game, expected| {
        aim_at(game, valve.0);
        let empty = game
            .survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .position(Option::is_none)
            .unwrap();
        action(game, SurvivalAction::Load(empty), expected);
    };

    for (station, output, wait) in [
        (CraftingStation::AdvancedTable(bench), Item::FlourScreen, 80),
        (machine, Item::CoarseFlour, 120),
        (machine, Item::FineFlour, 160),
    ] {
        order(&mut game, station, output);
        advance(&mut game, wait);
        take(&mut game, station, "Workbench output taken");
    }
    action(&mut game, SurvivalAction::CloseInventory, "");
    let screen = slot(&game, Item::FlourScreen);
    assert_eq!(
        game.survival().unwrap().inventory().slots()[screen]
            .unwrap()
            .remaining_durability(),
        Some(63),
    );
    assert_eq!(count(&game, Item::CoarseFlour), 0);
    assert_eq!(count(&game, Item::FineFlour), 1);
    assert_eq!(count(&game, Item::WheatBran), 1);
    assert_eq!(stock(&game), 240);

    order(&mut game, machine, Item::SoySlurry);
    advance(&mut game, 100);
    assert_eq!(elapsed(&game), 0);
    assert_eq!(stock(&game), 240);
    turn_valve(&mut game, "水阀已打开");
    advance(&mut game, 60);
    assert!((1..160).contains(&elapsed(&game)));
    turn_valve(&mut game, "水阀已关闭");
    advance(&mut game, 30);
    let paused = elapsed(&game);
    let before = stock(&game);
    advance(&mut game, 80);
    assert_eq!(elapsed(&game), paused);
    assert_eq!(stock(&game), before);
    assert_eq!(count(&game, Item::SoyPulp), 0);

    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    let pending = game.survival().unwrap().workbench(mill).unwrap().clone();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    assert_eq!(game.survival().unwrap().workbench(mill), Some(&pending));
    assert_eq!(stock(&game), before);
    assert_eq!(game.world().block(valve), Some(WOODEN_WATER_VALVE_Z));

    let set_wheel_water = |game: &mut Game, state| {
        assert!(matches!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::EditTerrain(
                    TerrainEdit::Set(BlockEdit {
                        position: wheel_inlet,
                        state
                    }),
                ))]
            )
            .outcomes
            .as_slice(),
            [Outcome::Control(Ok(_))]
        ));
    };
    set_wheel_water(&mut game, AIR);
    advance(&mut game, 80);
    assert!(!game.survival().unwrap().farm_powered(game.world(), mill));
    turn_valve(&mut game, "水阀已打开");
    advance(&mut game, 80);
    assert_eq!(elapsed(&game), paused);
    assert!(stock(&game) >= before - 2);
    set_wheel_water(&mut game, water.source());
    advance(&mut game, 200);
    assert_eq!(stock(&game), 224);
    let ready = game.survival().unwrap().workbench(mill).unwrap();
    let slurry = ready.output.unwrap();
    assert_eq!(slurry.item, Item::SoySlurry);
    let tray_freshness = game.survival().unwrap().food_freshness(slurry).unwrap();

    let mut full = Game::restore(game.snapshot()).unwrap();
    for _ in 0..BAG_SIZE {
        if full
            .survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .all(Option::is_some)
        {
            break;
        }
        assert!(matches!(
            give(&mut full, Item::Dirt, 64).as_slice(),
            [Outcome::Control(Ok(_))]
        ));
    }
    assert!(
        full.survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .all(Option::is_some)
    );
    take(&mut full, machine, "No room for the other product");
    assert_eq!(
        full.survival().unwrap().workbench(mill).unwrap().output,
        ready.output
    );
    assert_eq!(count(&full, Item::SoySlurry), 0);
    assert_eq!(count(&full, Item::SoyPulp), 0);

    take(&mut game, machine, "Workbench output taken");
    assert_eq!(count(&game, Item::SoySlurry), 1);
    assert_eq!(count(&game, Item::SoyPulp), 1);
    let carried =
        game.survival().unwrap().inventory().slots()[slot(&game, Item::SoySlurry)].unwrap();
    assert_eq!(
        game.survival().unwrap().food_freshness(carried),
        Some(tray_freshness)
    );
    order(&mut game, machine, Item::PotatoSlurry);
    advance(&mut game, 200);
    take(&mut game, machine, "Workbench output taken");
    assert_eq!(stock(&game), 208);
    assert_eq!(count(&game, Item::PotatoSlurry), 1);
    assert_eq!(count(&game, Item::PotatoPulp), 1);
    assert_eq!(count(&game, Item::Bowl), 0);
    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    assert_eq!(progress.first_sifted_flour, Some(mill));
    assert_eq!(progress.first_wet_mill, Some(mill));

    let produce_slot = slot(&game, Item::PotatoSlurry);
    let mode = game.survival().unwrap();
    let potato_slurry = mode.inventory().slots()[produce_slot].unwrap();
    let freshness = mode.food_freshness(potato_slurry).unwrap();
    store.save(&game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    let mode = reopened.survival().unwrap();
    assert_eq!(mode.inventory().slots()[produce_slot], Some(potato_slurry));
    assert_eq!(mode.food_freshness(potato_slurry), Some(freshness));

    let mut game = reopened;
    for (item, amount) in [
        (Item::StoneStove, 1),
        (Item::CeramicPot, 1),
        (Item::Log, 1),
        (Item::Bark, 1),
        (Item::FireDrill, 1),
        (Item::WaterCup, 2),
        (Item::Wheat, 1),
        (Item::FishMeat, 1),
    ] {
        assert!(matches!(
            give(&mut game, item, amount).as_slice(),
            [Outcome::Control(Ok(_))]
        ));
    }
    aim_at(&mut game, [4, 0, 5]);
    let stove = slot(&game, Item::StoneStove);
    action(&mut game, SurvivalAction::Place(stove), "Block placed");
    let put = |game: &mut Game, item, expected| {
        aim_at(game, [4, 1, 5]);
        let index = slot(game, item);
        action(game, SurvivalAction::Load(index), expected);
    };
    put(&mut game, Item::CeramicPot, "Cooking pot mounted");
    put(&mut game, Item::Log, "Campfire fuel added");
    put(&mut game, Item::Bark, "Campfire tinder added");
    put(&mut game, Item::FireDrill, "Campfire lit");
    for (slurry, ingredient, product) in [
        (Item::SoySlurry, Item::Wheat, Item::SoyPorridge),
        (Item::PotatoSlurry, Item::FishMeat, Item::FishStew),
    ] {
        put(&mut game, slurry, "生浆入锅，已返还木碗");
        assert_eq!(count(&game, Item::Bowl), 1);
        put(&mut game, ingredient, "Ingredient added to pot");
        put(&mut game, Item::WaterCup, "Water poured into pot");
        store.save(&game).unwrap();
        game = store.load().unwrap().unwrap();
        advance(&mut game, 720);
        put(&mut game, Item::Bowl, "Meal served");
        assert_eq!(count(&game, product), 1);
        assert_eq!(count(&game, Item::Bowl), 0);
    }
    assert_eq!(count(&game, Item::SoyPulp), 1);
    assert_eq!(count(&game, Item::PotatoPulp), 1);
}
