use super::{Scratch, action, advance, aim_at, aim_from_lab_floor, collect_ground, count, slot};
use engine_core::{
    AIR, Action, BlockEdit, BlockPosition, ControlAction, CraftingStation, CropKind, Game,
    InventorySlot, Motion, Outcome, SECTION_BLOCKS, SeedLine, SlotAction, SurvivalAction,
    TerrainEdit,
    content::{DIRT, FARMLAND, FluidKind, Item, SEED_WINNOWER, SHORT_AXLE, SIEVE, STONE, Stack},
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
fn cleaning_threshed_grain_keeps_seeds_and_straw_out_of_both_routes() {
    let line: SeedLine = serde_json::from_value(json!({
        "crop":"wheat", "selection":3, "abundant":true, "parents":{"primary":3000, "secondary":3001}
    }))
    .unwrap();
    let wheel = BlockPosition([8, 3, 8]);
    let winnower = BlockPosition([10, 3, 8]);
    let wheel_inlet = BlockPosition([8, 2, 6]);
    let screen = BlockPosition([5, 1, 5]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [6.5, 1.0, 8.5];
    let mut cells = flat_ground();
    let mut put = |position: BlockPosition, state| cells[position.split().1.offset()] = state;
    for (delta, state) in WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(delta).unwrap(), state);
    }
    crate::wheel_channel(wheel, -2, false, &mut put);
    put(BlockPosition([9, 3, 8]), SHORT_AXLE);
    put(winnower, SEED_WINNOWER);
    put(screen, SIEVE);
    fixture.sections.insert(wheel.split().0, cells);
    let mut mode = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    mode["inventory"]["slots"][9] = json!({
        "item": "sandbox:wheat_sheaf", "count": 2,
        "attributes": {"seed_line": line, "sheaf_yield":{"grain":5,"seeds":2}}
    });
    mode["inventory"]["slots"][10] = json!({
        "item": "sandbox:mixed_seed_batch", "count": 1, "attributes": {"seed_line": line}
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
    let thresh = fill_for(pocket, Item::WheatSheaf, Item::ChaffedWheat);
    let legacy = fill_for(pocket, Item::MixedSeedBatch, Item::Seeds);
    let clean = fill_for(powered, Item::ChaffedWheat, Item::Wheat);
    let take = SlotAction::Quick(InventorySlot::Result);
    panel(&mut game, pocket, SlotAction::FillRecipe(thresh), "");
    panel(&mut game, pocket, take, "Workbench order started");
    advance(&mut game, 40);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    advance(&mut game, 100);
    panel(&mut game, pocket, take, "Workbench output taken");
    assert_eq!(count(&game, Item::ChaffedWheat), 5);
    assert_eq!(count(&game, Item::Wheat), 0);
    assert_eq!(count(&game, Item::LongStraw), 1);
    assert_eq!(count(&game, Item::Seeds), 2);

    aim_from_lab_floor(&mut game, screen.0);
    let grain = slot(&game, Item::ChaffedWheat);
    let held = Motion {
        held_slot: Some(grain),
        use_held: true,
        ..Motion::default()
    };
    assert_eq!(
        game.step(held, &[Action::Survival(SurvivalAction::Load(grain))])
            .outcomes,
        [Outcome::SurvivalMessage("筛分中")]
    );
    for _ in 0..30 {
        game.step(held, &[]);
    }
    assert_eq!(count(&game, Item::ChaffedWheat), 4);
    collect_ground(&mut game, screen.0, Item::Wheat, 0);
    if count(&game, Item::WheatChaff) == 0 {
        collect_ground(&mut game, screen.0, Item::WheatChaff, 0);
    }
    assert_eq!(count(&game, Item::Wheat), 1);
    assert_eq!(count(&game, Item::WheatChaff), 1);
    assert!(
        game.survival()
            .unwrap()
            .farming_task_achieved(engine_core::FarmingTask::Sort)
    );

    panel(&mut game, powered, SlotAction::FillRecipe(clean), "");
    panel(&mut game, powered, take, "Workbench order started");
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
    panel(&mut game, powered, take, "Workbench output taken");
    assert_eq!(count(&game, Item::ChaffedWheat), 3);
    assert_eq!(count(&game, Item::Wheat), 2);
    assert_eq!(count(&game, Item::WheatChaff), 2);
    assert_eq!(count(&game, Item::Seeds), 2);
    assert_eq!(count(&game, Item::LongStraw), 1);

    panel(&mut game, pocket, SlotAction::FillRecipe(legacy), "");
    panel(&mut game, pocket, take, "Workbench order started");
    advance(&mut game, 90);
    panel(&mut game, pocket, take, "Workbench output taken");
    assert_eq!(count(&game, Item::MixedSeedBatch), 0);
    assert_eq!(count(&game, Item::WheatChaff), 2);
    assert!(
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .contains(&Some(Stack::seeds(line, 3)))
    );
    let mode = game.survival().unwrap();
    assert!(mode.farming_task_achieved(engine_core::FarmingTask::Thresh));
    assert!(mode.farming_task_achieved(engine_core::FarmingTask::Sort));
    assert!(mode.farming_task_achieved(engine_core::FarmingTask::Wind));
    assert_eq!(
        mode.stone_age_progress().unwrap().first_powered_product,
        Some(winnower)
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
