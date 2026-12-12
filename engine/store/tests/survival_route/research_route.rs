use super::{Scratch, action, advance, aim_at, count, slot};
use engine_core::{
    AIR, Action, BlockEdit, BlockPosition, ControlAction, CraftingStation, Game, InventorySlot,
    Motion, Outcome, SlotAction, SurvivalAction, TerrainEdit,
    content::{DIRT, FluidKind, Item, STONE},
    guide,
    research::{Observation, Project, Status},
};
use engine_store::WorldStore;

fn setup() -> (Game, BlockPosition) {
    let mut game = Game::stone_age_world(1122);
    let [x, y, z] = game.player().feet.map(|f| f.floor() as i32);
    let at = BlockPosition([x, (y + 23).min(140), z]);
    game.review_pose([x as f32 + 0.5, at.0[1] as f32, z as f32 + 6.5], 0.0, 0.0)
        .unwrap();
    let mut terrain = Vec::new();
    for dx in -6..=6 {
        for dz in -2..=7 {
            for layer in -1..4 {
                let position = at.checked_offset([dx, layer, dz]).unwrap();
                let state = if layer == -1 { DIRT } else { AIR };
                terrain.push(Action::Control(ControlAction::EditTerrain(
                    TerrainEdit::Set(BlockEdit { position, state }),
                )));
            }
        }
    }
    game.step(Motion::default(), &terrain);
    (game, at)
}

fn edit(game: &mut Game, position: BlockPosition, state: u32) {
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::EditTerrain(
            TerrainEdit::Set(BlockEdit { position, state }),
        ))],
    );
    assert_eq!(game.world().block(position), Some(state));
}

fn supplies(game: &mut Game, item: Item, count: u16) {
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count
            })]
        )
        .outcomes,
        [Outcome::Control(Ok(item.label()))]
    );
}

#[test]
fn forestry_world_requires_a_live_water_observation_and_a_saved_research_order() {
    let (mut game, base) = setup();
    assert!(game.survival().unwrap().research_enabled());
    let desk = base;
    let bench = base.checked_offset([-4, 0, 0]).unwrap();
    let water = base.checked_offset([4, 0, 0]).unwrap();
    let south = base.checked_offset([4, 0, 1]).unwrap();
    supplies(&mut game, Item::AdvancedWorkbench, 1);
    aim_at(&mut game, bench.checked_offset([0, -1, 0]).unwrap().0);
    let advanced = slot(&game, Item::AdvancedWorkbench);
    action(&mut game, SurvivalAction::Place(advanced), "Block placed");
    assert!(
        game.world()
            .block(bench)
            .is_some_and(engine_core::content::is_advanced_workbench)
    );
    for delta in [
        [-1, 0, 0],
        [0, 0, -1],
        [0, 0, 1],
        [2, 0, 0],
        [1, 0, -1],
        [1, 0, 1],
    ] {
        edit(&mut game, water.checked_offset(delta).unwrap(), STONE);
    }
    edit(&mut game, water, FluidKind::Water.source());
    advance(&mut game, 20);
    assert!(
        game.world()
            .fluid_at(water.checked_offset([1, 0, 0]).unwrap())
            .is_some()
    );
    assert_eq!(game.world().block(south), Some(STONE));
    supplies(&mut game, Item::BreedingTable, 1);
    supplies(&mut game, Item::PaperAndPen, 1);
    aim_at(&mut game, desk.checked_offset([0, -1, 0]).unwrap().0);
    let desk_item = slot(&game, Item::BreedingTable);
    action(&mut game, SurvivalAction::Place(desk_item), "Block placed");
    let station = CraftingStation::AdvancedTable(bench);
    aim_at(&mut game, desk.0);
    let inspection =
        engine_core::inspection::inspect_block(&game, game.aim().unwrap(), true).unwrap();
    assert!(inspection.details.iter().any(|detail| matches!(
        detail,
        engine_core::inspection::InspectionDetail::Text(text) if text == "农耕时代科研"
    )));
    let rules = guide::entries_for_profile(true, None, game.survival().unwrap().research_enabled());
    assert!(rules.iter().any(|entry| {
        entry.title == "记录观察并研究"
            && entry.uses(Item::BreedingTable)
            && entry.uses(Item::PaperAndPen)
    }));
    assert!(!rules.iter().any(|entry| {
        entry.uses(Item::BreedingTable) && (entry.gets(Item::Seeds) || entry.uses(Item::Seeds))
    }));
    let wheel = rules
        .iter()
        .find(|entry| entry.gets(Item::WoodenWaterwheel) && entry.transfer_for(station).is_some())
        .unwrap();
    let transfer = wheel.transfer_for(station).unwrap();
    assert_eq!(wheel.required_research(), Some(Project::Waterwheel));
    let fill = SurvivalAction::Inventory {
        station,
        action: SlotAction::FillRecipe(transfer),
    };
    aim_at(&mut game, bench.0);
    action(&mut game, fill, "请先在农作台完成对应研究");

    let [x, y, z] = water.0.map(|axis| axis as f32);
    let pitch = (0.85_f32 - 2.54).atan2(0.6);
    game.review_pose([x + 0.5, y + 1.0, z + 1.1], 0.0, pitch)
        .unwrap();
    assert_eq!(
        game.survival()
            .unwrap()
            .observation(game.world(), game.player()),
        Some(Observation::FlowingWater)
    );
    let paper = slot(&game, Item::PaperAndPen);
    action(
        &mut game,
        SurvivalAction::Load(paper),
        "已记录观察，请带材料到农作台",
    );
    action(
        &mut game,
        SurvivalAction::Load(paper),
        "这类目标已记在研究记录",
    );
    assert_eq!(count(&game, Item::PaperAndPen), 1);
    assert_eq!(
        game.survival()
            .unwrap()
            .research_status(Project::Waterwheel, game.tick()),
        Some(Status::Waiting)
    );

    aim_at(&mut game, desk.0);
    let start = SurvivalAction::StartResearch {
        desk,
        project: Project::Waterwheel,
    };
    action(&mut game, start, "研究材料不足");
    supplies(&mut game, Item::Lumber, 2);
    supplies(&mut game, Item::Stick, 2);
    action(&mut game, start, "已开始研究");
    action(&mut game, start, "这台农作台正在研究");
    assert_eq!(count(&game, Item::Lumber), 0);
    assert_eq!(count(&game, Item::Stick), 0);
    advance(&mut game, 800);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert!(matches!(
        game.survival()
            .unwrap()
            .research_status(Project::Waterwheel, game.tick()),
        Some(Status::Running { seconds: 80 })
    ));
    // Both halves refer to the same running order after a save and reload.
    let other = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
        .into_iter()
        .filter_map(|offset| desk.checked_offset(offset))
        .find(|&part| {
            engine_core::farmstead::breeding::controller_at(game.world(), part) == Some(desk)
        })
        .unwrap();
    for part in [desk, other] {
        aim_at(&mut game, part.0);
        let probe =
            engine_core::inspection::inspect_block(&game, game.aim().unwrap(), false).unwrap();
        assert!(probe.details.iter().any(|detail| matches!(detail,
            engine_core::inspection::InspectionDetail::Text(text) if text.contains("水车与提水斗") && text.contains("80 秒")
        )));
        assert!(probe.details.iter().any(|detail| matches!(detail,
            engine_core::inspection::InspectionDetail::Progress {fraction, .. } if (*fraction - 1.0 / 3.0).abs() < 0.001
        )));
    }
    advance(&mut game, 1_600);
    assert_eq!(
        game.survival()
            .unwrap()
            .research_status(Project::Waterwheel, game.tick()),
        Some(Status::Complete)
    );
    aim_at(&mut game, desk.0);
    let idle = engine_core::inspection::inspect_block(&game, game.aim().unwrap(), false).unwrap();
    assert!(
        matches!(idle.details.as_slice(), [engine_core::inspection::InspectionDetail::Text(text)] if text == "农耕时代科研")
    );
    for ingredient in wheel.grid.unwrap().cells.into_iter().flatten() {
        let stack = ingredient.sample();
        supplies(&mut game, stack.item, stack.count);
    }
    aim_at(&mut game, bench.0);
    action(&mut game, fill, "");
    let order = SurvivalAction::Inventory {
        station,
        action: SlotAction::Quick(InventorySlot::Result),
    };
    action(&mut game, order, "Workbench order started");
    advance(&mut game, 200);
    aim_at(&mut game, bench.0);
    action(&mut game, order, "Workbench output taken");
    assert_eq!(count(&game, Item::WoodenWaterwheel), 1);
    assert_eq!(count(&game, Item::PaperAndPen), 1);
    println!(
        "Normal Forestry world, water observed through raw-use ray, research recorded and reopened, wheel crafted after {} ticks",
        game.tick()
    );
}
