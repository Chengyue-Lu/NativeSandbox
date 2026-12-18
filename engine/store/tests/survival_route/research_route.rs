use super::{Scratch, action, advance, aim_at, collect_ground, count, slot};
use engine_core::{
    AIR, Action, BlockEdit, BlockPosition, ControlAction, CraftingStation, Game, InventorySlot,
    Motion, Outcome, SlotAction, SurvivalAction, TerrainEdit,
    content::{BAG_SIZE, DIRT, FluidKind, Item, RIPE_CROP, SHORT_AXLE, STONE, WATER_MILL},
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

fn recipe(rules: &[guide::Entry], station: CraftingStation, item: Item) -> &guide::Entry {
    rules
        .iter()
        .find(|entry| entry.gets(item) && entry.transfer_for(station).is_some())
        .unwrap_or_else(|| panic!("missing guide recipe for {item:?} at {station:?}"))
}

fn bench_action(station: CraftingStation, action: SlotAction) -> SurvivalAction {
    SurvivalAction::Inventory { station, action }
}

fn stock_grid(game: &mut Game, entry: &guide::Entry) {
    let mut needed = std::collections::BTreeMap::new();
    for ingredient in entry.grid.unwrap().cells.into_iter().flatten() {
        let sample = ingredient.sample();
        needed
            .entry(sample.item.id())
            .and_modify(|(_, quantity): &mut (Item, u16)| *quantity += sample.count)
            .or_insert((sample.item, sample.count));
    }
    for (item, quantity) in needed.into_values() {
        let missing = quantity.saturating_sub(count(game, item));
        if missing > 0 {
            supplies(game, item, missing);
        }
    }
}

fn craft_registered(game: &mut Game, at: BlockPosition, entry: &guide::Entry) {
    let station = CraftingStation::AdvancedTable(at);
    stock_grid(game, entry);
    aim_at(game, at.0);
    action(
        game,
        bench_action(
            station,
            SlotAction::FillRecipe(entry.transfer_for(station).unwrap()),
        ),
        "",
    );
    let result = bench_action(station, SlotAction::Quick(InventorySlot::Result));
    action(game, result, "Workbench order started");
    advance(game, entry.ticks.unwrap());
    aim_at(game, at.0);
    action(game, result, "Workbench output taken");
    action(game, SurvivalAction::CloseInventory, "");
}

fn place_on_top(game: &mut Game, at: BlockPosition, item: Item) {
    let [x, y, z] = at.0.map(|axis| axis as f32);
    game.review_pose(
        [x + 0.5, y + 3.12, z + 0.5],
        std::f32::consts::FRAC_PI_2,
        -1.5,
    )
    .unwrap();
    assert_eq!(
        game.aim()
            .and_then(|hit| hit.block.checked_offset(hit.face)),
        Some(at)
    );
    let held = slot(game, item);
    action(game, SurvivalAction::Place(held), "Block placed");
}

#[test]
fn reading_the_research_guide_requires_actual_preparation_and_persists_without_starting_research() {
    use engine_core::{FarmingTask, StoneAgeTask};
    use serde_json::json;

    let (game, desk) = setup();
    let mut snapshot = game.snapshot();
    let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    // This fixture begins at the farming chapter boundary. The two preparations below are live.
    mode["stone_age_progress"]["checkpoints"] = json!(1_u64 << StoneAgeTask::TameAnimal as u8);
    mode["stone_age_progress"]["first_fired_kiln"] = json!(desk);
    mode["stone_age_progress"]["first_pottery"] = json!(desk);
    mode["stone_age_progress"]["first_small_kiln_bricks"] = json!(desk);
    snapshot.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(snapshot).unwrap();
    let bench = desk.checked_offset([-4, 0, 0]).unwrap();
    supplies(&mut game, Item::AdvancedWorkbench, 1);
    place_on_top(&mut game, bench, Item::AdvancedWorkbench);
    let station = CraftingStation::AdvancedTable(bench);
    let rules = guide::entries_for_profile(true, None, true);
    let read = SurvivalAction::ConfirmFarmResearchGuide;
    let done = |game: &Game, task| game.survival().unwrap().farming_task_achieved(task);
    action(&mut game, read, "");
    assert!(!done(&game, FarmingTask::Research));
    craft_registered(&mut game, bench, recipe(&rules, station, Item::PaperAndPen));
    assert!(done(&game, FarmingTask::Paper));
    action(&mut game, read, "");
    assert!(!done(&game, FarmingTask::Research));

    craft_registered(
        &mut game,
        bench,
        recipe(&rules, station, Item::BreedingTable),
    );
    assert!(!done(&game, FarmingTask::ResearchDesk));
    place_on_top(&mut game, desk, Item::BreedingTable);
    assert!(done(&game, FarmingTask::ResearchDesk));
    assert!(!done(&game, FarmingTask::Research));
    action(&mut game, read, "");
    action(&mut game, read, "");
    assert!(done(&game, FarmingTask::Research));
    assert_eq!(count(&game, Item::PaperAndPen), 1);
    assert_eq!(
        game.survival()
            .unwrap()
            .research_status(Project::Waterwheel, game.tick()),
        None,
    );

    let model = Scratch::new();
    let mut store = WorldStore::open(&model.0).unwrap();
    store.save(&game).unwrap();
    let mut same = store.load().unwrap().unwrap();
    assert!(done(&same, FarmingTask::Research));
    let wheel = recipe(&rules, station, Item::WoodenWaterwheel);
    aim_at(&mut same, bench.0);
    action(
        &mut same,
        bench_action(
            station,
            SlotAction::FillRecipe(wheel.transfer_for(station).unwrap()),
        ),
        "请先在农作台完成对应研究",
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
    let station = CraftingStation::AdvancedTable(bench);
    let rules = guide::entries_for_profile(true, None, true);
    let cane_paper = rules
        .iter()
        .find(|entry| entry.gets(Item::FiberPaper) && entry.uses(Item::SugarCane))
        .unwrap();
    assert_eq!(cane_paper.required_research(), None);
    for entry in [
        cane_paper,
        recipe(&rules, station, Item::WritingStylus),
        recipe(&rules, station, Item::PaperAndPen),
        recipe(&rules, station, Item::BreedingTable),
        recipe(&rules, station, Item::WoodenWheelHub),
        recipe(&rules, station, Item::ShortAxle),
    ] {
        craft_registered(&mut game, bench, entry);
    }
    place_on_top(&mut game, desk, Item::BreedingTable);

    let soil = base.checked_offset([2, -1, 2]).unwrap();
    edit(
        &mut game,
        soil.checked_offset([1, 0, 0]).unwrap(),
        FluidKind::Water.source(),
    );
    supplies(&mut game, Item::Hoe, 1);
    supplies(&mut game, Item::Seeds, 1);
    aim_at(&mut game, soil.0);
    let hoe = slot(&game, Item::Hoe);
    action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    let seed = slot(&game, Item::Seeds);
    action(&mut game, SurvivalAction::Sow(seed), "Seeds planted");
    aim_at(&mut game, desk.0);
    let inspection =
        engine_core::inspection::inspect_block(&game, game.aim().unwrap(), true).unwrap();
    assert!(inspection.details.iter().any(|detail| matches!(
        detail,
        engine_core::inspection::InspectionDetail::Text(text) if text == "农耕时代科研"
    )));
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
    let paper = slot(&game, Item::PaperAndPen);
    let preview = game.research_observation(paper).unwrap();
    assert_eq!(preview.observation, Observation::FlowingWater);
    assert!(!preview.offhand && !preview.recorded);
    let swap = bench_action(
        CraftingStation::Player,
        SlotAction::Swap(InventorySlot::Offhand, paper),
    );
    action(&mut game, swap, "");
    let occupied = slot(&game, Item::CompressedBiscuit);
    assert!(game.research_observation(occupied).is_none());
    action(
        &mut game,
        SurvivalAction::RecordResearch {
            main_slot: occupied,
        },
        "",
    );
    let preview = game.research_observation(paper).unwrap();
    assert!(preview.offhand && !preview.recorded);
    let record = SurvivalAction::RecordResearch { main_slot: paper };
    action(&mut game, record, "已记录观察，请带材料到农作台");
    assert!(game.research_observation(paper).unwrap().recorded);
    action(&mut game, record, "已记录");
    action(&mut game, swap, "");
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
    craft_registered(&mut game, bench, wheel);
    let crop = soil.checked_offset([0, 1, 0]).unwrap();
    for _ in 0..80 {
        if game.world().block(crop) == Some(RIPE_CROP) {
            break;
        }
        advance(&mut game, 100);
    }
    assert_eq!(game.world().block(crop), Some(RIPE_CROP));
    aim_at(&mut game, crop.0);
    let paper = slot(&game, Item::PaperAndPen);
    action(
        &mut game,
        SurvivalAction::RecordResearch { main_slot: paper },
        "已记录观察，请带材料到农作台",
    );
    assert!(matches!(
        game.survival()
            .unwrap()
            .research_status(Project::FlourMill, game.tick()),
        Some(Status::Waiting)
    ));
    action(
        &mut game,
        SurvivalAction::Mine(BAG_SIZE - 1),
        "Block mined - move close to pick up",
    );
    collect_ground(&mut game, crop.0, Item::Wheat, 0);
    assert!(count(&game, Item::Wheat) >= 2);
    supplies(&mut game, Item::Stone, 1);
    aim_at(&mut game, desk.0);
    action(
        &mut game,
        SurvivalAction::StartResearch {
            desk,
            project: Project::FlourMill,
        },
        "已开始研究",
    );
    advance(&mut game, Project::FlourMill.study().seconds * 20);
    craft_registered(&mut game, bench, recipe(&rules, station, Item::WaterMill));

    let bottom = base.checked_offset([0, 0, 5]).unwrap();
    let center = bottom.checked_offset([0, 1, 0]).unwrap();
    let axle = center.checked_offset([1, 0, 0]).unwrap();
    let mill = center.checked_offset([2, 0, 0]).unwrap();
    assert_eq!(game.world().block(center), Some(AIR));
    place_on_top(&mut game, bottom, Item::WoodenWaterwheel);
    for (at, item) in [(axle, Item::ShortAxle), (mill, Item::WaterMill)] {
        edit(&mut game, at.checked_offset([0, -1, 0]).unwrap(), DIRT);
        place_on_top(&mut game, at, item);
    }
    assert_eq!(game.world().block(axle), Some(SHORT_AXLE));
    assert_eq!(game.world().block(mill), Some(WATER_MILL));

    for offset in [
        [0, -2, 3],
        [0, -2, 4],
        [-1, -1, 3],
        [1, -1, 3],
        [-1, -1, 4],
        [1, -1, 4],
        [0, -1, 2],
    ] {
        edit(&mut game, base.checked_offset(offset).unwrap(), STONE);
    }
    edit(&mut game, base.checked_offset([0, -1, 4]).unwrap(), AIR);
    edit(
        &mut game,
        base.checked_offset([0, -1, 3]).unwrap(),
        FluidKind::Water.source(),
    );
    advance(&mut game, 25);
    let completion = game.survival().unwrap().stone_age_progress().unwrap();
    assert_eq!(completion.first_powered_product, None);
    let mill_station = CraftingStation::WaterMill(mill);
    let fill = recipe(&rules, mill_station, Item::CoarseFlour)
        .transfer_for(mill_station)
        .unwrap();
    aim_at(&mut game, mill.0);
    action(
        &mut game,
        bench_action(mill_station, SlotAction::FillRecipe(fill)),
        "",
    );
    let output = bench_action(mill_station, SlotAction::Quick(InventorySlot::Result));
    action(&mut game, output, "Workbench order started");
    advance(&mut game, 180);
    aim_at(&mut game, mill.0);
    action(&mut game, output, "Workbench output taken");
    assert_eq!(count(&game, Item::CoarseFlour), 1);

    store.save(&game).unwrap();
    let game = store.load().unwrap().unwrap();
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_powered_product,
        Some(mill)
    );
    assert_eq!(count(&game, Item::PaperAndPen), 1);
    println!(
        "Version 17: live observations unlocked the crafted wheel and mill, producing flour at tick {}",
        game.tick()
    );
}

fn set_grid_by_hand(game: &mut Game, station: CraftingStation, entry: &guide::Entry) {
    stock_grid(game, entry);
    let bench = station.bench_position().unwrap();
    let [x, y, z] = bench.0.map(|axis| axis as f32);
    game.review_pose([x + 0.5, y, z + 2.5], 0.0, (-1.04_f32).atan2(2.0))
        .unwrap();
    assert_eq!(game.aim().map(|hit| hit.block), Some(bench));
    for (index, ingredient) in entry.grid.unwrap().cells.into_iter().enumerate() {
        let Some(ingredient) = ingredient else {
            continue;
        };
        let stack = ingredient.sample();
        let bag = InventorySlot::Bag(slot(game, stack.item));
        let grid = InventorySlot::Grid(index);
        action(
            game,
            bench_action(station, SlotAction::Click(bag, false)),
            "",
        );
        for _ in 0..stack.count {
            action(
                game,
                bench_action(station, SlotAction::Click(grid, true)),
                "",
            );
        }
        if game.survival().unwrap().crafting().cursor().is_some() {
            action(
                game,
                bench_action(station, SlotAction::Click(bag, false)),
                "",
            );
        }
    }
}

#[test]
fn every_study_gates_manual_and_guide_recipes_and_survives_reload() {
    use engine_core::research::{STUDIES, Unlock};

    let (mut template, desk) = setup();
    let bench = desk.checked_offset([-4, 0, 0]).unwrap();
    for (at, item) in [
        (bench, Item::AdvancedWorkbench),
        (desk, Item::BreedingTable),
    ] {
        supplies(&mut template, item, 1);
        place_on_top(&mut template, at, item);
    }
    supplies(&mut template, Item::PaperAndPen, 1);
    let mut fixture = template.snapshot();
    let mut survival = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    // Begin with observations for all subjects; the actual desk still charges and runs every order.
    survival["farm_research"] = serde_json::json!({"observed": 255, "completed": 0, "orders": []});
    fixture.survival = Some(serde_json::from_value(survival).unwrap());
    let template = Game::restore(fixture).unwrap();

    let station = CraftingStation::AdvancedTable(bench);
    let rules = guide::entries_for_profile(true, None, true);
    assert_eq!(STUDIES.len(), 10);
    for study in STUDIES {
        let mut game = Game::restore(template.snapshot()).unwrap();
        let recipes: Vec<_> = study
            .unlocks
            .iter()
            .filter_map(|unlock| {
                (*unlock != Unlock::Mulch).then(|| {
                    rules
                        .iter()
                        .find(|entry| {
                            entry.gets(unlock.item())
                                && entry.required_research() == Some(study.project)
                                && entry.transfer_for(station).is_some()
                        })
                        .unwrap_or_else(|| panic!("missing gated recipe for {unlock:?}"))
                })
            })
            .collect();
        assert!(!recipes.is_empty());
        let tree = if study.project == Project::RootIrrigation {
            let root = desk.checked_offset([3, 0, 3]).unwrap();
            supplies(&mut game, Item::OakSapling, 1);
            place_on_top(&mut game, root, Item::OakSapling);
            supplies(&mut game, Item::Bark, 2);
            aim_at(&mut game, root.0);
            let bark = slot(&game, Item::Bark);
            action(
                &mut game,
                SurvivalAction::Load(bark),
                "先在农作台完成林地根灌研究",
            );
            assert_eq!(count(&game, Item::Bark), 2);
            Some(root)
        } else {
            None
        };

        for entry in &recipes {
            let fill = bench_action(
                station,
                SlotAction::FillRecipe(entry.transfer_for(station).unwrap()),
            );
            stock_grid(&mut game, entry);
            aim_at(&mut game, bench.0);
            action(&mut game, fill, "请先在农作台完成对应研究");
            set_grid_by_hand(&mut game, station, entry);
            assert!(
                game.survival()
                    .unwrap()
                    .crafting()
                    .result(station)
                    .is_none(),
                "{:?}",
                study.project
            );
            action(&mut game, SurvivalAction::CloseInventory, "");
        }

        for &(item, quantity) in study.cost {
            supplies(&mut game, item, quantity);
        }
        aim_at(&mut game, desk.0);
        action(
            &mut game,
            SurvivalAction::StartResearch {
                desk,
                project: study.project,
            },
            "已开始研究",
        );
        advance(&mut game, study.seconds * 20);
        let file = Scratch::new();
        let mut store = WorldStore::open(&file.0).unwrap();
        store.save(&game).unwrap();
        game = store.load().unwrap().unwrap();
        assert_eq!(
            game.survival()
                .unwrap()
                .research_status(study.project, game.tick()),
            Some(Status::Complete)
        );
        let unlocked = game.survival().unwrap().crafting().research_mask().unwrap();
        assert_eq!(unlocked.count_ones(), 1);
        if let Some(root) = tree {
            aim_at(&mut game, root.0);
            let bark = slot(&game, Item::Bark);
            action(&mut game, SurvivalAction::Load(bark), "已覆盖树苗根土");
            assert_eq!(count(&game, Item::Bark), 0);
        }
        for entry in recipes {
            let product = entry
                .parts
                .iter()
                .find(|part| part.role == guide::Role::Product)
                .unwrap()
                .items[0];
            set_grid_by_hand(&mut game, station, entry);
            assert!(
                game.survival()
                    .unwrap()
                    .crafting()
                    .result(station)
                    .is_some_and(|item| item.item == product)
            );
            action(&mut game, SurvivalAction::CloseInventory, "");
            aim_at(&mut game, bench.0);
            let fill = bench_action(
                station,
                SlotAction::FillRecipe(entry.transfer_for(station).unwrap()),
            );
            action(&mut game, fill, "");
            assert!(
                game.survival()
                    .unwrap()
                    .crafting()
                    .result(station)
                    .is_some_and(|item| item.item == product)
            );
            action(&mut game, SurvivalAction::CloseInventory, "");
        }
    }
}
