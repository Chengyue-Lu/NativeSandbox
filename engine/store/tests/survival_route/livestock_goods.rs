use super::{Scratch, action, advance, aim_at, collect_ground, count, slot};
use engine_core::{
    AIR, Action, BlockPosition, ControlAction, CraftingStation, Game, InventorySlot, Motion,
    Outcome, SECTION_BLOCKS, SlotAction, SurvivalAction, TroughContents, WORLD_DAY_TICKS,
    content::{
        ADVANCED_WORKBENCH, BAG_SIZE, CRAFTING_TABLE, DIRT, FEED_TROUGH, GATE_X, Item,
        WATER_TROUGH, WOOD_FENCE,
    },
    livestock_goods::TanningVat,
};
use engine_store::WorldStore;
use serde_json::json;

const TAILORING_BENCH: BlockPosition = BlockPosition([13, 1, 10]);
const ORDINARY_TABLE: BlockPosition = BlockPosition([13, 1, 12]);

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
    put(TAILORING_BENCH.0, ADVANCED_WORKBENCH);
    put(ORDINARY_TABLE.0, CRAFTING_TABLE);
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
fn livestock_fixtures_face_the_player_and_reopen_in_all_four_directions() {
    use engine_core::{
        HorizontalFacing,
        content::{BUTCHER_RACK_HOOK, butcher_rack_part, livestock_fixture, mining_ticks},
    };
    let spot = BlockPosition([8, 1, 8]);
    for item in [
        Item::FeedTrough,
        Item::WaterTrough,
        Item::ManureTray,
        Item::ButcherRack,
    ] {
        let base = item.block().unwrap();
        for facing in HorizontalFacing::ALL {
            let mut fixture = camp(false).snapshot();
            let [dx, _, dz] = facing.front().map(|v| v as f32);
            fixture.player.feet = [8.5 + 2.5 * dx, 1.0, 8.5 + 2.5 * dz];
            fixture.player.yaw = (-dx).atan2(dz);
            fixture.player.pitch = -0.60;
            let mut game = Game::restore(fixture).unwrap();
            give(&mut game, item, 1);
            let hit = game.aim().unwrap();
            assert_eq!(hit.block, BlockPosition([8, 0, 8]));
            assert_eq!(hit.face, [0, 1, 0]);
            let item_slot = slot(&game, item);
            action(&mut game, SurvivalAction::Place(item_slot), "Block placed");
            let state = game.world().block(spot).unwrap();
            if item == Item::ButcherRack {
                assert_eq!(butcher_rack_part(state), Some((base, facing)));
                assert_eq!(
                    game.world()
                        .block(BlockPosition([8, 2, 8]))
                        .and_then(butcher_rack_part),
                    Some((BUTCHER_RACK_HOOK, facing)),
                );
            } else {
                assert_eq!(livestock_fixture(state), Some((base, facing)));
            }
            assert_eq!(mining_ticks(state, None), 45);
            assert!(mining_ticks(state, Some(Item::StoneAxe)) < mining_ticks(state, None));

            let disk = Scratch::new();
            let mut store = WorldStore::open(&disk.0).unwrap();
            store.save(&game).unwrap();
            let restored = store.load().unwrap().unwrap();
            assert_eq!(restored.world().block(spot), Some(state));
        }
    }
}

#[test]
fn mixed_pen_pools_identical_feed_and_water_without_cross_feeding() {
    use engine_core::{
        FeedFamily, RayHit,
        content::{CHICKEN_NEST, CHICKEN_NEST_WITH_EGG},
        inspection::{InspectionDetail, inspect_block},
    };
    let feeders = [[5, 1, 5], [6, 1, 5], [7, 1, 5], [8, 1, 5]];
    let waters = [[5, 1, 6], [9, 1, 7]];
    let nest = [8, 1, 8];
    let gates = [[7, 1, 10], [7, 1, 3]];
    let mut snapshot = camp(true).snapshot();
    let cells = snapshot
        .sections
        .get_mut(&BlockPosition([0; 3]).split().0)
        .unwrap();
    for (at, state) in feeders
        .map(|at| (at, FEED_TROUGH))
        .into_iter()
        .chain(waters.map(|at| (at, WATER_TROUGH)))
        .chain([(nest, CHICKEN_NEST), (gates[1], GATE_X)])
    {
        cells[BlockPosition(at).split().1.offset()] = state;
    }
    let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    let animal = |id, kind, at, age| {
        json!({
            "id": id, "kind": kind, "position": at, "home": at, "age": age,
            "direction": 0, "health": 1, "product_at": 0, "pen": gates[0], "domesticated": true,
            "roam_after": 100000, "breed_after": 100000,
        })
    };
    mode["wildlife"]["animals"] = json!([
        animal(1, "sheep", [6, 1, 6], 6000),
        animal(2, "cow", [7, 1, 6], 6000),
        animal(3, "pig", [6, 1, 8], 0),
        animal(4, "chicken", [8, 1, 6], 6000),
    ]);
    mode["wildlife"]["sequence"] = json!(4);
    let feed = |family, points| TroughContents::Feed { family, points };
    mode["troughs"] = json!({ "stocks": [
        [feeders[0], feed(FeedFamily::Hay, 1)], [waters[0], TroughContents::Water(1)],
        [feeders[1], feed(FeedFamily::Hay, 10)], [feeders[2], feed(FeedFamily::Grain, 20)],
        [feeders[3], feed(FeedFamily::Mash, 1)], [waters[1], TroughContents::Water(9)],
    ] });
    snapshot.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(snapshot).unwrap();
    let stocks = |game: &Game| {
        let mode = game.survival().unwrap();
        let points = |at| {
            mode.trough_view(BlockPosition(at))
                .map_or(0, TroughContents::points)
        };
        (feeders.map(points), waters.map(points))
    };
    let pig_age = |game: &Game| game.survival().unwrap().animals()[2].age;

    advance(&mut game, 1_200);
    assert_eq!(stocks(&game), ([0, 9, 19, 0], [0, 6]));
    assert_eq!(pig_age(&game), 1_200);

    let disk = Scratch::new();
    let mut store = WorldStore::open(&disk.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    for gate in gates {
        let details = inspect_block(
            &game,
            RayHit {
                block: BlockPosition(gate),
                face: [0, 0, 1],
                selection: [[0.0; 3], [1.0; 3]],
            },
            true,
        )
        .unwrap()
        .details;
        for expected in ["圈内 4 只", "水量 6 点", "缺少根菜（猪）"] {
            assert!(
                details
                    .iter()
                    .any(|line| matches!(line, InspectionDetail::Text(text) if text == expected))
            );
        }
    }

    advance(&mut game, 1_200);
    assert_eq!(stocks(&game), ([0, 7, 18, 0], [0, 3]));
    assert_eq!(pig_age(&game), 1_200);
    assert_eq!(
        game.world().block(BlockPosition(nest)),
        Some(CHICKEN_NEST_WITH_EGG)
    );
    advance(&mut game, 1_200);
    assert_eq!(stocks(&game), ([0, 5, 17, 0], [0, 0]));
    assert_eq!(pig_age(&game), 1_200);
    advance(&mut game, 1_200);
    assert_eq!(stocks(&game), ([0, 5, 17, 0], [0, 0]));

    give(&mut game, Item::Wheat, 2);
    use_item(
        &mut game,
        feeders[1],
        Some(Item::Wheat),
        "这个食槽已有另一种口粮",
    );
    assert_eq!(count(&game, Item::Wheat), 2);
    use_item(&mut game, feeders[0], Some(Item::Wheat), "已向食槽加料");
    assert_eq!(stocks(&game).0, [30, 5, 17, 0]);
}

#[test]
fn paid_husbandry_stocks_one_manure_tray_and_composts_after_reopen() {
    use engine_core::{
        RayHit,
        inspection::{InspectionDetail, inspect_block},
    };

    let mut game = camp(true);
    let trays = [[5, 1, 7], [8, 1, 7]];
    let feed = [5, 1, 5];
    let compost = [13, 1, 6];
    give(&mut game, Item::Lumber, 2);
    give(&mut game, Item::Stick, 1);
    craft(
        &mut game,
        Item::ManureTray,
        CraftingStation::Table(ORDINARY_TABLE),
        60,
    );
    give(&mut game, Item::ManureTray, 1);
    give(&mut game, Item::HayBundle, 1);
    give(&mut game, Item::CompostBin, 1);
    for at in trays {
        place(&mut game, at, Item::ManureTray);
    }
    place(&mut game, compost, Item::CompostBin);
    let portions =
        |game: &Game| trays.map(|at| game.survival().unwrap().manure_at(BlockPosition(at)));
    let progress = |game: &Game| {
        inspect_block(
            game,
            RayHit {
                block: BlockPosition(trays[0]),
                face: [0, 1, 0],
                selection: [[0.0; 3], [1.0; 3]],
            },
            false,
        )
        .unwrap()
        .details
        .into_iter()
        .find_map(|line| match line {
            InspectionDetail::Progress {
                label: Some("下一份积肥"),
                fraction,
            } => Some(fraction),
            _ => None,
        })
    };
    advance(&mut game, 1200);
    assert_eq!(portions(&game), [0, 0]);
    assert_eq!(progress(&game), Some(0.0));
    use_item(&mut game, feed, Some(Item::HayBundle), "已向食槽加料");
    advance(&mut game, 1200);
    assert_eq!(portions(&game), [0, 0]);
    assert_eq!(progress(&game), Some(0.5));

    let path = Scratch::new();
    let mut store = WorldStore::open(&path.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(progress(&game), Some(0.5));
    advance(&mut game, 1200);
    assert_eq!(portions(&game), [1, 0]);
    assert_eq!(progress(&game), Some(0.0));
    assert_eq!(
        game.survival()
            .unwrap()
            .trough_view(BlockPosition(feed))
            .unwrap()
            .points(),
        156
    );

    use_item(&mut game, trays[0], None, "已收取圈肥");
    assert_eq!(count(&game, Item::Manure), 1);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .achieved(engine_core::StoneAgeTask::T0Manure)
    );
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
        craft(
            &mut game,
            Item::WoolYarn,
            CraftingStation::Table(ORDINARY_TABLE),
            80,
        );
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
    craft(
        &mut game,
        Item::WoolCoat,
        CraftingStation::AdvancedTable(TAILORING_BENCH),
        120,
    );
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
    for (item, amount) in [
        (Item::DryingRack, 1),
        (Item::Lumber, 3),
        (Item::GrassCord, 2),
        (Item::WaterCup, 2),
        (Item::Bark, 1),
        (Item::Leather, 1),
        (Item::Stick, 1),
        (Item::StoneKnife, 1),
    ] {
        give(&mut game, item, amount);
    }
    craft(
        &mut game,
        Item::TanningVat,
        CraftingStation::AdvancedTable(TAILORING_BENCH),
        60,
    );
    place(&mut game, rack, Item::DryingRack);
    place(&mut game, vat, Item::TanningVat);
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
        CraftingStation::AdvancedTable(TAILORING_BENCH),
        120,
    );
    let bag = |game: &Game| {
        game.survival().unwrap().inventory().slots()[slot(game, Item::DurableWaterskin)]
            .unwrap()
            .water_portions()
    };
    for amount in 1..=8 {
        give(&mut game, Item::BoiledWaterCup, 1);
        let cup = slot(&game, Item::BoiledWaterCup);
        for action in [
            SlotAction::Click(InventorySlot::Bag(cup), false),
            SlotAction::Click(InventorySlot::Offhand, false),
        ] {
            game.step(
                Motion::default(),
                &[Action::Survival(SurvivalAction::Inventory {
                    station: CraftingStation::Player,
                    action,
                })],
            );
        }
        let selected = slot(&game, Item::DurableWaterskin);
        action(
            &mut game,
            SurvivalAction::UseCarriedJar(selected),
            "Water poured into waterskin",
        );
        for action in [
            SlotAction::Click(InventorySlot::Offhand, false),
            SlotAction::Click(InventorySlot::Bag(cup), false),
        ] {
            game.step(
                Motion::default(),
                &[Action::Survival(SurvivalAction::Inventory {
                    station: CraftingStation::Player,
                    action,
                })],
            );
        }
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

#[test]
fn mixed_compost_counts_entire_stacks_and_keeps_the_last_half_stalk_on_reload() {
    let mut game = camp(false);
    let bin = [8, 1, 6];
    give(&mut game, Item::CompostBin, 1);
    give(&mut game, Item::LongStraw, 2);
    give(&mut game, Item::WheatBran, 5);
    give(&mut game, Item::Seeds, 28);
    place(&mut game, bin, Item::CompostBin);
    use_item(&mut game, bin, Some(Item::LongStraw), "已放入堆肥余料");
    use_item(&mut game, bin, Some(Item::WheatBran), "已放入堆肥余料");
    assert_eq!(count(&game, Item::LongStraw), 0);
    assert_eq!(count(&game, Item::WheatBran), 0);
    advance(&mut game, 1200);
    use_item(&mut game, bin, None, "已取出原肥");
    assert_eq!(count(&game, Item::RawCompost), 1);

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(
        game.survival().unwrap().compost_fills().collect::<Vec<_>>(),
        [BlockPosition(bin)]
    );
    use_item(&mut game, bin, Some(Item::Seeds), "已放入堆肥余料");
    assert_eq!(count(&game, Item::Seeds), 0);
    advance(&mut game, 1200);
    use_item(&mut game, bin, None, "已取出原肥");
    assert_eq!(count(&game, Item::RawCompost), 2);
    assert_eq!(
        game.survival()
            .unwrap()
            .compost_status(BlockPosition(bin), game.tick()),
        Some((0, None))
    );
}

#[test]
fn grain_seeds_are_selected_by_hand_and_each_full_ration_fills_twenty_points() {
    use engine_core::{CropKind, SeedLine, content::Stack};
    let mut view = camp(false).snapshot();
    let rice = SeedLine::standard(CropKind::Rice);
    let mut mode = serde_json::to_value(view.survival.take().unwrap()).unwrap();
    mode["inventory"]["slots"][9] = json!(Stack::seeds(rice, 7));
    mode["inventory"]["slots"][10] = json!(Stack::seeds(SeedLine::standard(CropKind::Carrot), 4));
    view.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(view).unwrap();
    let grain = [7, 1, 6];
    let mash = [9, 1, 6];
    for at in [grain, mash] {
        give(&mut game, Item::FeedTrough, 1);
        place(&mut game, at, Item::FeedTrough);
    }
    let points = |game: &Game, at| {
        game.survival()
            .unwrap()
            .trough_view(BlockPosition(at))
            .unwrap()
            .points()
    };
    aim_down(&mut game, grain);
    action(
        &mut game,
        SurvivalAction::Load(10),
        "可放草料、谷物、麦稻种子或根菜",
    );
    action(&mut game, SurvivalAction::Load(9), "已向食槽加料");
    assert_eq!(points(&game, grain), 20);
    action(
        &mut game,
        SurvivalAction::Load(9),
        "一份谷料需要同一批的四粒麦种或稻种",
    );
    assert_eq!(
        game.survival().unwrap().inventory().slots()[9],
        Some(Stack::seeds(rice, 3))
    );
    assert_eq!(count(&game, Item::Seeds), 7);
    give(&mut game, Item::Wheat, 7);
    for _ in 0..6 {
        use_item(&mut game, grain, Some(Item::Wheat), "已向食槽加料");
    }
    assert_eq!(points(&game, grain), 200);
    use_item(
        &mut game,
        grain,
        Some(Item::Wheat),
        "食槽剩余空间不足这份饲料的一半",
    );
    assert_eq!(count(&game, Item::Wheat), 1);
    give(&mut game, Item::Carrot, 1);
    use_item(&mut game, mash, Some(Item::Carrot), "已向食槽加料");
    assert_eq!(points(&game, mash), 30);
}

#[test]
fn selected_cotton_seeds_survive_cancellation_then_make_lamp_oil_and_return_the_cup() {
    use engine_core::{CropKind, SeedLine};
    let mut game = camp(false);
    let press = BlockPosition([7, 1, 6]);
    let lamp = [9, 1, 6];
    let station = CraftingStation::WoodenPress(press, true);
    for (item, amount) in [
        (Item::CottonBoll, 4),
        (Item::Seeds, 8),
        (Item::Cup, 1),
        (Item::WoodenPress, 1),
        (Item::FilterCloth, 1),
        (Item::ClayOilLamp, 1),
    ] {
        give(&mut game, item, amount);
    }
    for _ in 0..4 {
        craft(&mut game, Item::CottonLint, CraftingStation::Player, 40);
    }
    assert_eq!(count(&game, Item::CottonLint), 4);
    assert_eq!(count(&game, Item::Seeds), 16);
    place(&mut game, press.0, Item::WoodenPress);
    place(&mut game, lamp, Item::ClayOilLamp);
    use_item(
        &mut game,
        press.0,
        Some(Item::FilterCloth),
        "滤布已装入木榨",
    );
    let apply = |game: &mut Game, event, message| {
        aim_at(game, press.0);
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: event,
            },
            message,
        );
    };
    let catalog = engine_core::guide::entries(true, None);
    let (id, rule) = catalog
        .iter()
        .enumerate()
        .find(|(_, entry)| entry.gets(Item::CottonseedOil))
        .unwrap();
    assert!(rule.transfer_for(station).is_none());
    assert!(
        rule.parts
            .iter()
            .any(|part| part.items == [Item::Seeds] && part.count == 8)
    );
    apply(
        &mut game,
        SlotAction::FillRecipe(id),
        "这个工位无法填充该配方",
    );
    assert_eq!(count(&game, Item::Seeds), 16);
    let submit = |game: &mut Game| {
        let cotton = game
            .survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .position(|slot| {
                slot.is_some_and(|stack| {
                    stack.seed_line() == Some(SeedLine::standard(CropKind::Cotton))
                })
            })
            .unwrap();
        let cup = slot(game, Item::Cup);
        for (i, source) in [cotton, cup].into_iter().enumerate() {
            apply(
                game,
                SlotAction::Click(InventorySlot::Bag(source), false),
                "",
            );
            apply(game, SlotAction::Click(InventorySlot::Grid(i), false), "");
        }
        apply(
            game,
            SlotAction::Quick(InventorySlot::Result),
            "Workbench order started",
        );
    };
    submit(&mut game);
    advance(&mut game, 45);
    apply(
        &mut game,
        SlotAction::Click(InventorySlot::Result, true),
        "Workbench order cancelled",
    );
    assert_eq!(count(&game, Item::Seeds), 16);
    assert_eq!(count(&game, Item::Cup), 1);
    submit(&mut game);
    advance(&mut game, 120);
    apply(
        &mut game,
        SlotAction::Quick(InventorySlot::Result),
        "Workbench output taken",
    );
    assert_eq!(count(&game, Item::CottonseedOil), 1);
    assert_eq!(count(&game, Item::PeanutOilCake), 0);
    assert_eq!(count(&game, Item::Seeds), 8);
    assert_eq!(
        game.survival().unwrap().inventory().slots()[slot(&game, Item::Seeds)]
            .unwrap()
            .seed_line(),
        Some(SeedLine::default())
    );
    use_item(
        &mut game,
        lamp,
        Some(Item::CottonseedOil),
        "已加灯油并返还木杯",
    );
    assert_eq!(count(&game, Item::Cup), 1);
    assert_eq!(count(&game, Item::CottonseedOil), 0);
    assert_eq!(
        game.survival()
            .unwrap()
            .oil_lamp_seconds(BlockPosition(lamp)),
        Some(300)
    );
}
