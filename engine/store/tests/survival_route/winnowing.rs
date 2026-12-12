use super::{Scratch, action, advance, aim_at, count, slot};
use engine_core::{
    AIR, Action, BlockEdit, BlockPosition, ControlAction, CraftingStation, CropKind, Game,
    InventorySlot, Motion, Outcome, SECTION_BLOCKS, SeedLine, SlotAction, SurvivalAction,
    TerrainEdit,
    content::{
        DIRT, FARMLAND, FluidKind, Item, ItemDetail, SEED_WINNOWER, SHORT_AXLE, STONE, Stack,
    },
    farmstead::WATERWHEEL,
    guide,
};
use engine_store::WorldStore;
use serde_json::json;

fn flat_ground() -> Vec<u32> {
    let mut cells = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            cells[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    cells
}

#[test]
fn optional_chaff_preserves_the_whole_seed_batch_through_both_cleaning_routes() {
    let line: SeedLine = serde_json::from_value(json!({
        "crop":"wheat", "selection":3, "abundant":true, "parents":{"primary":3000, "secondary":3001}
    }))
    .unwrap();
    let wheel = BlockPosition([8, 3, 8]);
    let winnower = BlockPosition([10, 3, 8]);
    let wheel_inlet = BlockPosition([8, 1, 6]);
    let soil = BlockPosition([4, 1, 9]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [6.5, 1.0, 8.5];
    let mut cells = flat_ground();
    let mut put = |position: BlockPosition, state| cells[position.split().1.offset()] = state;
    for (delta, state) in WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(delta).unwrap(), state);
    }
    put(BlockPosition([9, 3, 8]), SHORT_AXLE);
    put(winnower, SEED_WINNOWER);
    put(soil, FARMLAND);
    fixture.sections.insert(wheel.split().0, cells);
    let mut mode = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    mode["inventory"]["slots"][9] = json!({
        "item": "sandbox:wheat_sheaf", "count": 2,
        "attributes": {"seed_line": line, "sheaf_yield":{"grain":5,"seeds":2}}
    });
    fixture.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(fixture).unwrap();

    let pocket = CraftingStation::Player;
    let powered = CraftingStation::SeedWinnower(winnower);
    let panel = |game: &mut Game, station: CraftingStation, slot_action, expected| {
        if let Some(at) = station.bench_position() {
            aim_at(game, at.0);
        }
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: slot_action,
            },
            expected,
        );
    };
    let fill_for = |station, input, output| {
        guide::entries(true, None)
            .iter()
            .filter(|entry| entry.uses(input) && entry.gets(output))
            .find_map(|entry| entry.transfer_for(station))
            .expect("rule has an available fill entry")
    };
    let dry = fill_for(pocket, Item::WheatSheaf, Item::Wheat);
    let hand_pick = fill_for(pocket, Item::MixedSeedBatch, Item::Seeds);
    let batch_pick = fill_for(powered, Item::MixedSeedBatch, Item::Seeds);
    let result = SlotAction::Quick(InventorySlot::Result);
    panel(&mut game, pocket, SlotAction::FillRecipe(dry), "");
    assert_eq!(
        game.survival()
            .unwrap()
            .crafting()
            .thresh_keeps_chaff(pocket),
        Some(false)
    );
    panel(
        &mut game,
        pocket,
        SlotAction::Click(InventorySlot::Result, true),
        "",
    );
    assert_eq!(
        game.survival()
            .unwrap()
            .crafting()
            .thresh_keeps_chaff(pocket),
        Some(true)
    );
    panel(&mut game, pocket, result, "Workbench order started");
    advance(&mut game, 40);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    advance(&mut game, 100);
    panel(&mut game, pocket, result, "Workbench output taken");
    assert_eq!(count(&game, Item::Wheat), 5);
    assert_eq!(count(&game, Item::LongStraw), 1);
    assert_eq!(count(&game, Item::Seeds), 0);
    assert_eq!(count(&game, Item::MixedSeedBatch), 2);
    let batch_index = slot(&game, Item::MixedSeedBatch);
    let batch = game.survival().unwrap().inventory().slots()[batch_index].unwrap();
    assert!(
        batch
            .details()
            .any(|detail| matches!(detail, ItemDetail::CropLine(actual) if actual == line))
    );
    aim_at(&mut game, soil.0);
    action(
        &mut game,
        SurvivalAction::Sow(batch_index),
        "Select seeds or a cane stem",
    );
    assert_eq!(count(&game, Item::MixedSeedBatch), 2);

    panel(&mut game, pocket, SlotAction::FillRecipe(dry), "");
    assert_eq!(
        game.survival()
            .unwrap()
            .crafting()
            .thresh_keeps_chaff(pocket),
        Some(false)
    );
    panel(&mut game, pocket, result, "Workbench order started");
    advance(&mut game, 105);
    panel(&mut game, pocket, result, "Workbench output taken");
    assert_eq!(count(&game, Item::Seeds), 2);
    assert_eq!(count(&game, Item::MixedSeedBatch), 2);
    assert_eq!(count(&game, Item::Wheat), 10);
    assert_eq!(count(&game, Item::LongStraw), 2);

    panel(&mut game, pocket, SlotAction::FillRecipe(hand_pick), "");
    panel(&mut game, pocket, result, "Workbench order started");
    advance(&mut game, 90);
    panel(&mut game, pocket, result, "Workbench output taken");
    assert_eq!(count(&game, Item::MixedSeedBatch), 1);
    assert_eq!(count(&game, Item::WheatChaff), 1);
    assert_eq!(count(&game, Item::Seeds), 3);

    panel(&mut game, powered, SlotAction::FillRecipe(batch_pick), "");
    panel(&mut game, powered, result, "Workbench order started");
    advance(&mut game, 60);
    assert_eq!(
        game.survival()
            .unwrap()
            .workbench(winnower)
            .unwrap()
            .elapsed,
        0
    );
    let steps = game.step(
        Motion::default(),
        &[Action::Control(ControlAction::EditTerrain(
            TerrainEdit::Set(BlockEdit {
                position: wheel_inlet,
                state: FluidKind::Water.source(),
            }),
        ))],
    );
    assert!(matches!(
        steps.outcomes.as_slice(),
        [Outcome::Control(Ok(_))]
    ));
    advance(&mut game, 160);
    panel(&mut game, powered, result, "Workbench output taken");
    assert_eq!(count(&game, Item::MixedSeedBatch), 0);
    assert_eq!(count(&game, Item::WheatChaff), 2);
    assert_eq!(count(&game, Item::Seeds), 4);
    assert!(
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .contains(&Some(Stack::seeds(line, 4)))
    );
    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    assert!(progress.first_seed_winnowed.is_some());
    assert_eq!(progress.first_powered_product, Some(winnower));
    assert!(
        guide::entries(true, None)
            .iter()
            .any(|rule| { rule.gets(Item::RawCompost) && rule.uses(Item::WheatChaff) })
    );
}

#[test]
fn sweeping_uses_center_priority_and_the_normal_planting_requirements_per_cell() {
    let wheat = BlockPosition([5, 1, 5]);
    let rice = BlockPosition([10, 1, 10]);
    let river = BlockPosition([10, 1, 9]);
    let near_river = BlockPosition([9, 1, 9]);
    let blocked_rice = BlockPosition([11, 1, 9]);
    let dry = BlockPosition([11, 1, 10]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [5.5, 1.0, 9.5];
    let mut blocks = flat_ground();
    for at in [wheat, rice] {
        for x in -1..=1 {
            for z in -1..=1 {
                blocks[at.checked_offset([x, 0, z]).unwrap().split().1.offset()] = FARMLAND;
            }
        }
    }
    blocks[river.split().1.offset()] = FluidKind::Water.source();
    blocks[blocked_rice
        .checked_offset([0, 1, 0])
        .unwrap()
        .split()
        .1
        .offset()] = STONE;
    fixture.sections.insert(wheat.split().0, blocks);
    let mut saved = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    saved["inventory"]["slots"][9] = json!(Stack::seeds(SeedLine::standard(CropKind::Wheat), 3));
    saved["inventory"]["slots"][10] = json!(Stack::seeds(SeedLine::standard(CropKind::Rice), 3));
    fixture.survival = Some(serde_json::from_value(saved).unwrap());
    let mut game = Game::restore(fixture).unwrap();
    let sweep = |game: &mut Game, soil: BlockPosition, slot| {
        aim_at(game, soil.0);
        let motion = Motion {
            sneak: true,
            ..Motion::default()
        };
        assert_eq!(
            game.step(motion, &[Action::Survival(SurvivalAction::Sow(slot))])
                .outcomes,
            [Outcome::SurvivalMessage("已扫播可用田格")],
        );
    };
    let planted = |game: &Game, soil: BlockPosition| {
        game.world()
            .block(soil.checked_offset([0, 1, 0]).unwrap())
            .and_then(engine_core::crop_stage_for_block)
            .map(|(crop, _)| crop)
    };

    sweep(&mut game, wheat, 9);
    assert_eq!(game.survival().unwrap().inventory().slots()[9], None);
    for shift in [[0, 0, 0], [0, 0, -1], [1, 0, 0]] {
        assert_eq!(
            planted(&game, wheat.checked_offset(shift).unwrap()),
            Some(CropKind::Wheat)
        );
    }
    assert_eq!(
        planted(&game, wheat.checked_offset([0, 0, 1]).unwrap()),
        None
    );
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_sown,
        wheat.checked_offset([0, 1, 0]),
    );

    let mut stand = game.snapshot();
    stand.player.crouched = false;
    game = Game::restore(stand).unwrap();
    aim_at(&mut game, rice.0);
    action(&mut game, SurvivalAction::Sow(10), "Seeds planted");
    assert_eq!(planted(&game, rice), Some(CropKind::Rice));
    assert_eq!(planted(&game, near_river), None);
    sweep(&mut game, rice.checked_offset([0, 1, 0]).unwrap(), 10);
    assert_eq!(planted(&game, near_river), Some(CropKind::Rice));
    assert_eq!(planted(&game, dry), None);
    assert_eq!(planted(&game, blocked_rice), None);
    assert_eq!(
        game.survival().unwrap().inventory().slots()[10],
        Some(Stack::seeds(SeedLine::standard(CropKind::Rice), 1)),
    );

    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    assert_eq!(planted(&reopened, near_river), Some(CropKind::Rice));
    assert_eq!(
        reopened.survival().unwrap().inventory().slots()[10],
        Some(Stack::seeds(SeedLine::standard(CropKind::Rice), 1))
    );
}
