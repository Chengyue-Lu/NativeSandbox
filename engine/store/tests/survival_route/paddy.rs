use super::{Scratch, action, advance, aim_at, collect_ground, count, gather, slot};
use engine_core::{
    AIR, Action, BlockPosition, CraftingStation, CropKind, FarmingTask, Game, HorizontalFacing,
    InventorySlot, Motion, Outcome, SECTION_BLOCKS, SeedLine, SlotAction, SurvivalAction,
    content::{
        ADVANCED_WORKBENCH, BAG_SIZE, CROP, DIRT, FARMLAND, FluidKind, IRRIGATION_BRICK, Item,
        RIPE_RICE, Stack, WOODEN_FLUME, WOODEN_WATER_JUNCTION, WOODEN_WATER_PIPE_Y,
        WOODEN_WATER_PIPE_Z, WOODEN_WATER_TANK, WOODEN_WATER_VALVE_Z, farmland_moisture,
    },
    guide,
};
use engine_store::WorldStore;
use serde_json::json;

const OUTLET: BlockPosition = BlockPosition([10, 1, 8]);
const VALVE: BlockPosition = BlockPosition([10, 0, 12]);
const TANK: BlockPosition = BlockPosition([10, 4, 13]);
const BENCH: BlockPosition = BlockPosition([6, 1, 12]);
const DRY_PLOT: BlockPosition = BlockPosition([12, 1, 10]);
const UNCULTIVATED: BlockPosition = BlockPosition([11, 1, 11]);

fn soil() -> impl Iterator<Item = BlockPosition> {
    (9..=11).flat_map(|x| (9..=11).map(move |z| BlockPosition([x, 1, z])))
}

fn fixture() -> Game {
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    snapshot.player.feet = [7.5, 1.0, 13.5];
    let mut terrain = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: [i32; 3], state| terrain[BlockPosition(at).split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put([x, 0, z], DIRT);
        }
    }
    for field in soil() {
        put(field.0, FARMLAND);
    }
    put(DRY_PLOT.0, FARMLAND);
    put(UNCULTIVATED.0, DIRT);
    // Align the terminal with the tilled soil. The pipe enters only through its underside.
    put(OUTLET.0, DIRT);
    put(TANK.0, WOODEN_WATER_TANK);
    put([8, 4, 13], FluidKind::Water.source());
    put([9, 4, 13], WOODEN_FLUME);
    for y in 1..=3 {
        put([10, y, 13], WOODEN_WATER_PIPE_Y);
    }
    put(
        [10, 0, 13],
        WOODEN_WATER_JUNCTION + HorizontalFacing::East as u32,
    );
    for z in 9..=12 {
        put([10, 0, z], WOODEN_WATER_PIPE_Z);
    }
    put([10, 0, 8], WOODEN_WATER_JUNCTION);
    put(VALVE.0, WOODEN_WATER_VALVE_Z);
    put(BENCH.0, ADVANCED_WORKBENCH);
    let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    mode["climate_enabled"] = json!(false);
    mode["irrigation"] = json!({"tanks":[{"position": TANK, "amount": 0}], "buckets":[]});
    mode["inventory"]["slots"][9] = json!(Stack::seeds(SeedLine::standard(CropKind::Rice), 9));
    mode["inventory"]["slots"][10] = json!(Stack::new(Item::PavingBrick, 1));
    mode["inventory"]["slots"][11] = json!(Stack::new(Item::WoodenWaterPipe, 1));
    mode["inventory"]["slots"][12] = json!(Stack::seeds(SeedLine::standard(CropKind::Wheat), 2));
    mode["inventory"]["slots"][13] = json!(Stack::new(Item::Hoe, 1));
    snapshot.survival = Some(serde_json::from_value(mode).unwrap());
    snapshot.sections.insert(OUTLET.split().0, terrain);
    Game::restore(snapshot).unwrap()
}

fn stand_over_field(game: &mut Game, field: BlockPosition) {
    let [x, y, z] = field.0;
    let mut view = game.snapshot();
    view.player.feet = [x as f32 + 0.5, y as f32 + 1.0, z as f32 + 0.5];
    view.player.yaw = 0.0;
    view.player.pitch = -1.54;
    view.player.vertical_speed = 0.0;
    *game = Game::restore(view).unwrap();
    // Moving the test camera by restoring a snapshot clears transient route readings.
    advance(game, 20);
    assert_eq!(game.aim().unwrap().block, field);
}

#[test]
fn bottom_fed_paddy_only_waters_live_rice_and_resumes_after_dry_storage() {
    let mut game = fixture();
    let bench = CraftingStation::AdvancedTable(BENCH);
    let recipe = guide::entries(true, None)
        .into_iter()
        .filter(|entry| entry.gets(Item::IrrigationBrick))
        .find_map(|entry| entry.transfer_for(bench))
        .unwrap();
    let command = |action| SurvivalAction::Inventory {
        station: bench,
        action,
    };
    aim_at(&mut game, BENCH.0);
    action(&mut game, command(SlotAction::FillRecipe(recipe)), "");
    let take = command(SlotAction::Quick(InventorySlot::Result));
    action(&mut game, take, "Workbench order started");
    advance(&mut game, 150);
    aim_at(&mut game, BENCH.0);
    action(&mut game, take, "Workbench output taken");
    assert_eq!(count(&game, Item::PavingBrick), 0);
    assert_eq!(count(&game, Item::WoodenWaterPipe), 0);

    // Stand north of the outlet and look south so the installed side port faces the field.
    let mut view = game.snapshot();
    view.player.feet = [10.5, 3.05, 7.3];
    view.player.yaw = std::f32::consts::PI;
    view.player.pitch = -1.14;
    view.player.vertical_speed = 0.0;
    game = Game::restore(view).unwrap();
    assert_eq!(game.aim().unwrap().block, OUTLET);
    assert_eq!(game.aim().unwrap().face, [0, 1, 0]);
    let brick = slot(&game, Item::IrrigationBrick);
    action(&mut game, SurvivalAction::Place(brick), "Block placed");
    assert_eq!(
        game.world().block(OUTLET),
        Some(IRRIGATION_BRICK + HorizontalFacing::South as u32)
    );
    let center = BlockPosition([10, 1, 10]);
    aim_at(&mut game, center.0);
    action(
        &mut game,
        SurvivalAction::Sow(9),
        "Rice needs farmland beside water or a supplied irrigation brick",
    );
    aim_at(&mut game, VALVE.0);
    action(&mut game, SurvivalAction::Load(BAG_SIZE - 1), "水阀已打开");
    advance(&mut game, 40);
    let flow = |game: &Game| game.survival().unwrap().pipe_flow(OUTLET).unwrap();
    assert!(flow(&game).reachable);
    assert_eq!(flow(&game).received, 0);
    let done = |game: &Game, task| game.survival().unwrap().farming_task_achieved(task);
    assert!(!done(&game, FarmingTask::Paddy));
    let plant = center.checked_offset([0, 1, 0]).unwrap();
    let sow_wheat = SurvivalAction::Sow(12);
    let wheat = Stack::seeds(SeedLine::standard(CropKind::Wheat), 2);
    for field in soil() {
        stand_over_field(&mut game, field);
        if field == UNCULTIVATED {
            let outcomes = game
                .step(
                    Motion::default(),
                    &[
                        Action::Survival(SurvivalAction::Till(13)),
                        Action::Survival(sow_wheat),
                    ],
                )
                .outcomes;
            assert_eq!(
                outcomes,
                [
                    Outcome::SurvivalMessage("Soil tilled"),
                    Outcome::SurvivalMessage("侧灌中的稻田只能播种水稻"),
                ]
            );
        } else {
            action(&mut game, sow_wheat, "侧灌中的稻田只能播种水稻");
        }
        assert_eq!(
            game.survival().unwrap().inventory().slots()[12],
            Some(wheat)
        );
        action(&mut game, SurvivalAction::Sow(9), "Seeds planted");
    }
    stand_over_field(&mut game, DRY_PLOT);
    action(&mut game, sow_wheat, "Seeds planted");
    assert_eq!(
        game.world()
            .block(DRY_PLOT.checked_offset([0, 1, 0]).unwrap()),
        Some(CROP)
    );
    advance(&mut game, 750);
    assert_eq!(flow(&game).received, 9);
    assert!(done(&game, FarmingTask::Paddy));
    assert!(!done(&game, FarmingTask::Irrigated));
    assert!(soil().all(|at| game.world().block(at).and_then(farmland_moisture) == Some(7)));

    aim_at(&mut game, VALVE.0);
    action(&mut game, SurvivalAction::Load(BAG_SIZE - 1), "水阀已关闭");
    advance(&mut game, 7_060);
    assert_eq!(
        game.world().block(center).and_then(farmland_moisture),
        Some(0)
    );
    let growth = |game: &Game| game.survival().unwrap().crop_growth_at(plant).unwrap();
    let dry = growth(&game);
    assert!((0.0..1.0).contains(&dry));
    advance(&mut game, 60);
    assert_eq!(growth(&game), dry);

    let path = Scratch::new();
    let mut store = WorldStore::open(&path.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(growth(&game), dry);
    aim_at(&mut game, VALVE.0);
    action(&mut game, SurvivalAction::Load(BAG_SIZE - 1), "水阀已打开");
    advance(&mut game, 160);
    assert!(growth(&game) > dry);
    advance(&mut game, 6_050);
    assert_eq!(game.world().block(plant), Some(RIPE_RICE));
    assert_eq!(flow(&game).received, 0);
    gather(&mut game, plant.0, RIPE_RICE, Item::Rice, None);
    collect_ground(&mut game, plant.0, Item::LongStraw, 0);
    assert!(count(&game, Item::Rice) > 0);
    assert!(done(&game, FarmingTask::Irrigated));
    assert!(!done(&game, FarmingTask::Warm));

    stand_over_field(&mut game, center);
    action(&mut game, sow_wheat, "侧灌中的稻田只能播种水稻");
    aim_at(&mut game, VALVE.0);
    action(&mut game, SurvivalAction::Load(BAG_SIZE - 1), "水阀已关闭");
    stand_over_field(&mut game, center);
    action(&mut game, sow_wheat, "Seeds planted");
    assert_eq!(game.world().block(plant), Some(CROP));
}
