use super::{Scratch, action, advance, aim_at, collect_ground, count, slot};
use engine_core::{
    AIR, Action, BlockPosition, ControlAction, CraftingStation, Game, InventorySlot, Motion,
    Outcome, SECTION_BLOCKS, SlotAction, SurvivalAction, TroughContents, WORLD_DAY_TICKS,
    content::{BAG_SIZE, DIRT, FEED_TROUGH, GATE_X, Item, WATER_TROUGH, WOOD_FENCE},
    livestock_goods::TanningVat,
};
use engine_store::WorldStore;
use serde_json::json;

fn camp(pen: bool) -> Game {
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    snapshot.player.feet = [9.5, 1.0, 11.5];
    let mut cells = vec![AIR; SECTION_BLOCKS];
    let mut put = |at, state| cells[BlockPosition(at).split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put([x, 0, z], DIRT);
        }
    }
    let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    mode["climate_enabled"] = json!(false);
    mode["nutrition"]["water"] = json!(8);
    if pen {
        for x in 3..=10 {
            for z in 3..=10 {
                if x == 3 || x == 10 || z == 3 || z == 10 {
                    put([x, 1, z], WOOD_FENCE);
                }
            }
        }
        let gate = [7, 1, 10];
        put(gate, GATE_X);
        put([5, 1, 5], FEED_TROUGH);
        put([5, 1, 6], WATER_TROUGH);
        let animal = |id, kind, at| {
            json!({
                "id": id, "kind": kind, "position": at, "home": at, "direction": 0,
                "age": 6000, "health": 1, "product_at": 0, "fed_at": null, "pen": gate,
                "domesticated": true, "roam_after": 100000, "breed_after": 100000,
            })
        };
        mode["wildlife"]["animals"] =
            json!([animal(1, "sheep", [6, 1, 6]), animal(2, "cow", [7, 1, 6]),]);
        mode["wildlife"]["sequence"] = json!(2);
        mode["troughs"] = json!({ "stocks": [[[5, 1, 6], TroughContents::Water(100)]] });
    }
    snapshot
        .sections
        .insert(BlockPosition([0; 3]).split().0, cells);
    snapshot.survival = Some(serde_json::from_value(mode).unwrap());
    Game::restore(snapshot).unwrap()
}

fn give(game: &mut Game, item: Item, count: u16) {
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

fn aim_down(game: &mut Game, [x, y, z]: [i32; 3]) {
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [x as f32 + 0.5, y as f32 + 2.2, z as f32 + 0.75];
    snapshot.player.yaw = 0.0;
    snapshot.player.pitch = -1.5;
    snapshot.player.vertical_speed = 0.0;
    snapshot.player.horizontal_motion = [0.0; 2];
    *game = Game::restore(snapshot).unwrap();
    assert_eq!(game.aim().unwrap().block, BlockPosition([x, y, z]));
}

fn place(game: &mut Game, [x, y, z]: [i32; 3], item: Item) {
    aim_down(game, [x, y - 1, z]);
    let selected = slot(game, item);
    action(game, SurvivalAction::Place(selected), "Block placed");
}

fn use_item(game: &mut Game, at: [i32; 3], item: Option<Item>, result: &str) {
    aim_down(game, at);
    let selected = item.map_or(BAG_SIZE - 1, |item| slot(game, item));
    action(game, SurvivalAction::Load(selected), result);
}

fn craft(game: &mut Game, output: Item, station: CraftingStation, ticks: u16) {
    let id = engine_core::guide::entries(true, None)
        .iter()
        .filter(|entry| entry.gets(output))
        .find_map(|entry| entry.transfer_for(station))
        .unwrap_or_else(|| panic!("missing live recipe for {output:?}"));
    let apply = |game: &mut Game, event, message| {
        if let Some(at) = station.bench_position() {
            aim_at(game, at.0);
        }
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: event,
            },
            message,
        );
    };
    apply(game, SlotAction::FillRecipe(id), "");
    apply(
        game,
        SlotAction::Quick(InventorySlot::Result),
        "Workbench order started",
    );
    advance(game, ticks);
    apply(
        game,
        SlotAction::Quick(InventorySlot::Result),
        "Workbench output taken",
    );
}

#[test]
fn paid_husbandry_stocks_one_manure_tray_and_composts_after_reopen() {
    let mut game = camp(true);
    let trays = [[5, 1, 7], [8, 1, 7]];
    let feed = [5, 1, 5];
    let compost = [13, 1, 6];
    give(&mut game, Item::Lumber, 2);
    give(&mut game, Item::Stick, 1);
    craft(&mut game, Item::ManureTray, CraftingStation::Player, 60);
    give(&mut game, Item::ManureTray, 1);
    give(&mut game, Item::HayBundle, 1);
    give(&mut game, Item::CompostBin, 1);
    for at in trays {
        place(&mut game, at, Item::ManureTray);
    }
    place(&mut game, compost, Item::CompostBin);
    let portions =
        |game: &Game| trays.map(|at| game.survival().unwrap().manure_at(BlockPosition(at)));
    advance(&mut game, 1200);
    assert_eq!(portions(&game), [0, 0]);
    use_item(&mut game, feed, Some(Item::HayBundle), "已向食槽加料");
    advance(&mut game, 1200);
    assert_eq!(portions(&game), [0, 0]);

    let path = Scratch::new();
    let mut store = WorldStore::open(&path.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    advance(&mut game, 1200);
    assert_eq!(portions(&game), [1, 0]);
    assert_eq!(
        game.survival()
            .unwrap()
            .trough_view(BlockPosition(feed))
            .unwrap()
            .points(),
        96
    );

    use_item(&mut game, trays[0], None, "已收取圈肥");
    assert_eq!(count(&game, Item::Manure), 1);
    assert_eq!(portions(&game), [0, 0]);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_manure,
        Some(BlockPosition(trays[0]))
    );
    use_item(&mut game, compost, Some(Item::Manure), "已放入堆肥余料");
    assert_eq!(
        game.survival()
            .unwrap()
            .compost_status(BlockPosition(compost), game.tick())
            .unwrap()
            .0,
        1
    );
}

#[test]
fn shear_regrowth_and_shared_wool_workstations_make_a_wearable_warm_layer() {
    let mut game = camp(true);
    give(&mut game, Item::StoneKnife, 1);
    let shear = |game: &mut Game, result| {
        let sheep = game
            .survival()
            .unwrap()
            .animals()
            .iter()
            .find(|animal| animal.id == 1)
            .unwrap();
        let [x, y, z] = sheep.center_at(game.tick());
        let mut snapshot = game.snapshot();
        snapshot.player.feet = [x, 1.0, z + 1.4];
        snapshot.player.yaw = 0.0;
        snapshot.player.pitch = (y - snapshot.player.eye()[1]).atan2(1.4);
        snapshot.player.vertical_speed = 0.0;
        snapshot.player.horizontal_motion = [0.0; 2];
        *game = Game::restore(snapshot).unwrap();
        assert_eq!(game.target_animal().unwrap().id, 1);
        let selected = slot(game, Item::StoneKnife);
        action(
            game,
            SurvivalAction::UseAnimal {
                id: 1,
                slot: selected,
            },
            result,
        );
        [x, y, z].map(|axis| axis.floor() as i32)
    };
    let at = shear(&mut game, "Wool trimmed");
    collect_ground(&mut game, at, Item::Wool, 0);
    shear(&mut game, "Sheep is not ready to shear");
    advance(&mut game, (WORLD_DAY_TICKS / 8) as u16);
    let at = shear(&mut game, "Wool trimmed");
    collect_ground(&mut game, at, Item::Wool, 1);

    give(&mut game, Item::Wool, 3);
    give(&mut game, Item::HandSpindle, 1);
    give(&mut game, Item::WoodenLoom, 1);
    for _ in 0..5 {
        craft(&mut game, Item::WoolYarn, CraftingStation::Player, 80);
    }
    let loom = [12, 1, 6];
    place(&mut game, loom, Item::WoodenLoom);
    for _ in 0..2 {
        craft(
            &mut game,
            Item::WoolCloth,
            CraftingStation::Loom(BlockPosition(loom)),
            120,
        );
    }
    craft(&mut game, Item::WoolCoat, CraftingStation::Player, 120);
    let mut uncoated = Game::restore(game.snapshot()).unwrap();
    let selected = slot(&game, Item::WoolCoat);
    action(
        &mut game,
        SurvivalAction::Inventory {
            station: CraftingStation::Player,
            action: SlotAction::Quick(InventorySlot::Bag(selected)),
        },
        "",
    );
    advance(&mut game, 600);
    advance(&mut uncoated, 601);
    let actual = |game: &Game| game.survival().unwrap().felt_temperature().unwrap();
    assert!((actual(&game) - actual(&uncoated) - 4.0).abs() < 0.1);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .wore_wool_coat
    );
}

#[test]
fn tanning_keeps_both_work_stages_and_the_eight_cup_waterskin_through_reload() {
    let mut game = camp(false);
    let rack = [7, 1, 6];
    let vat = [9, 1, 6];
    let jar = [11, 1, 6];
    for (item, amount) in [
        (Item::DryingRack, 1),
        (Item::Lumber, 3),
        (Item::GrassCord, 2),
        (Item::WaterCup, 2),
        (Item::Bark, 1),
        (Item::Leather, 1),
        (Item::Stick, 1),
        (Item::StoneKnife, 1),
        (Item::CeramicJar, 1),
    ] {
        give(&mut game, item, amount);
    }
    craft(&mut game, Item::TanningVat, CraftingStation::Player, 60);
    place(&mut game, rack, Item::DryingRack);
    place(&mut game, vat, Item::TanningVat);
    place(&mut game, jar, Item::CeramicJar);
    use_item(
        &mut game,
        rack,
        Some(Item::Leather),
        "Material hung on drying rack",
    );
    use_item(&mut game, vat, Some(Item::WaterCup), "已倒入清水");
    use_item(&mut game, vat, Some(Item::WaterCup), "已倒入清水");
    assert_eq!(count(&game, Item::Cup), 2);
    use_item(&mut game, vat, Some(Item::Bark), "开始备鞣液");
    let phase = |game: &Game| game.survival().unwrap().tanning_vat_at(BlockPosition(vat));
    assert!(matches!(phase(&game), TanningVat::Extracting(_)));
    advance(&mut game, 2400);
    assert_eq!(phase(&game), TanningVat::Liquor(2));
    use_item(&mut game, rack, None, "Dried goods collected");
    use_item(&mut game, vat, Some(Item::DriedHide), "开始浸鞣");
    advance(&mut game, 600);
    let working = phase(&game);
    assert!(matches!(working, TanningVat::Soaking { remaining: 1, .. }));
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(phase(&game), working);
    advance(&mut game, 1200);
    assert_eq!(phase(&game), TanningVat::Ready(1));
    use_item(&mut game, vat, None, "已取出湿鞣皮");
    assert_eq!(phase(&game), TanningVat::Liquor(1));
    use_item(
        &mut game,
        rack,
        Some(Item::WetTannedHide),
        "Material hung on drying rack",
    );
    advance(&mut game, 3200);
    use_item(&mut game, rack, None, "Dried goods collected");
    craft(
        &mut game,
        Item::DurableWaterskin,
        CraftingStation::Player,
        120,
    );
    let bag = |game: &Game| {
        game.survival().unwrap().inventory().slots()[slot(game, Item::DurableWaterskin)]
            .unwrap()
            .water_portions()
    };
    for amount in 1..=8 {
        give(&mut game, Item::BoiledWaterCup, 1);
        use_item(
            &mut game,
            jar,
            Some(Item::BoiledWaterCup),
            "Water poured into jar",
        );
        use_item(
            &mut game,
            jar,
            Some(Item::DurableWaterskin),
            "Waterskin filled from jar",
        );
        assert_eq!(bag(&game).amount(), amount);
    }
    let selected = slot(&game, Item::DurableWaterskin);
    action(
        &mut game,
        SurvivalAction::Eat(selected),
        "Boiled water drunk",
    );
    store.save(&game).unwrap();
    let game = store.load().unwrap().unwrap();
    assert_eq!(bag(&game).amount(), 7);
    assert!(bag(&game).is_boiled());
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .drank_from_durable_waterskin
    );
}
