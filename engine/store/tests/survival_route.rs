use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use engine_core::{
    AIR, Action, BlockEdit, BlockPosition, ControlAction, Furnace, Game, Motion, Outcome,
    SECTION_BLOCKS, SectionIndex, SectionStorage, SmelterModule, SurvivalAction, TerrainEdit,
    content::{
        ACTUATOR, ACTUATOR_ON, BAG_SIZE, COAL_ORE, CROP, DIRECT_ITEMS, FARMLAND, FURNACE, GRASS,
        IRON_ORE, Item, LOG, RIPE_CROP, SIGNAL_SWITCH, SIGNAL_WIRE, STONE, WILD_GRASS,
        recipe_entries,
    },
};
use engine_core::{CraftingStation, InventorySlot, SlotAction};
use engine_store::WorldStore;

// Place a short, level millrace through the bottom row of an installed wheel.
// The source is outside the rotor. Dry fixtures can open the inlet later.
fn wheel_channel(
    center: BlockPosition,
    inlet: i32,
    running: bool,
    put: &mut impl FnMut(BlockPosition, engine_core::BlockState),
) {
    use engine_core::content::{FluidKind, WATERWHEEL_PART};
    let direction = -inlet.signum();
    for n in 0..=inlet.abs() + 1 {
        let z = inlet + direction * n;
        let at = |x, y| center.checked_offset([x, y, z]).unwrap();
        put(at(0, -2), STONE);
        for x in [-1, 1] {
            put(at(x, -1), STONE);
        }
        if !running {
            continue;
        }
        let water = FluidKind::Water;
        let state = if n == 0 {
            water.source()
        } else {
            water.flow_state(8 - n as u32)
        };
        let fluid = engine_core::FluidState::split_block(state).1.unwrap();
        put(
            at(0, -1),
            fluid.project(if z.abs() <= 1 { WATERWHEEL_PART } else { AIR }),
        );
    }
    put(
        center.checked_offset([0, -1, inlet - direction]).unwrap(),
        STONE,
    );
}

#[path = "survival_route/brick_piles.rs"]
mod brick_piles;
#[path = "survival_route/carrying.rs"]
mod carrying;
#[path = "survival_route/chef.rs"]
mod chef;
#[path = "survival_route/chef_opening.rs"]
mod chef_opening;
#[path = "survival_route/drive_yard.rs"]
mod drive_yard;
#[path = "survival_route/fertilizer.rs"]
mod fertilizer;
#[path = "survival_route/forestry.rs"]
mod forestry;
#[path = "survival_route/handoff.rs"]
mod handoff;
#[path = "survival_route/livestock_goods.rs"]
mod livestock_goods;
#[path = "survival_route/milling.rs"]
mod milling;
#[path = "survival_route/mixed_farm.rs"]
mod mixed_farm;
#[path = "survival_route/nutrition.rs"]
mod nutrition;
#[path = "survival_route/paddy.rs"]
mod paddy;
#[path = "survival_route/ration.rs"]
mod ration;
#[path = "survival_route/research_route.rs"]
mod research_route;
#[path = "survival_route/wheat_harvest.rs"]
mod wheat_harvest;
#[path = "survival_route/winnowing.rs"]
mod winnowing;
#[path = "survival_route/workshop_shelter.rs"]
mod workshop_shelter;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self(std::env::temp_dir().join(format!(
            "native-sandbox-p2-{}-{unique}.sqlite3",
            std::process::id()
        )))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for ending in ["", "-wal", "-shm"] {
            let mut file = self.0.as_os_str().to_owned();
            file.push(ending);
            let _ = std::fs::remove_file(file);
        }
    }
}

#[test]
fn t1_a_charcoal_heater_restores_growth_only_inside_its_cold_field() {
    use engine_core::content::{
        ADVANCED_WORKBENCH, DIRT, FIELD_HEATER_LAST, FIELD_HEATER_LIT, PAVING_BRICKS,
        REFRACTORY_BRICKS, SPRING,
    };
    let heater = BlockPosition([7, 0, 7]);
    let table = BlockPosition([5, 1, 11]);
    let crop_inside = BlockPosition([9, 1, 9]);
    let crop_outside = BlockPosition([13, 1, 9]);
    let mut view = Game::stone_age_world(1122).snapshot();
    view.stream = None;
    view.tick = 24 * engine_core::WORLD_DAY_TICKS;
    view.player.feet = [5.5, 1.0, 13.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[table.split().1.offset()] = ADVANCED_WORKBENCH;
    for [dx, dz] in [[1, 0], [0, 1]] {
        for step in 1..=3 {
            let at = heater.checked_offset([dx * step, 0, dz * step]).unwrap();
            blocks[at.split().1.offset()] = if step == 1 {
                REFRACTORY_BRICKS
            } else {
                PAVING_BRICKS
            };
        }
    }
    for soil in [crop_inside, crop_outside] {
        let water = soil.checked_offset([0, -1, -1]).unwrap();
        blocks[water.split().1.offset()] = SPRING;
    }
    view.sections.insert(heater.split().0, blocks);
    let mut game = Game::restore(view).unwrap();
    for (item, count) in [
        (Item::Stone, 5),
        (Item::FiredBrick, 1),
        (Item::Hoe, 1),
        (Item::Seeds, 2),
        (Item::Charcoal, 1),
        (Item::FireDrill, 1),
    ] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    let station = CraftingStation::AdvancedTable(table);
    let entry = engine_core::guide::entries(true, None)
        .into_iter()
        .filter(|r| r.gets(Item::FieldHeater))
        .find_map(|r| r.transfer_for(station))
        .unwrap();
    let inventory = |action| SurvivalAction::Inventory { station, action };
    aim_at(&mut game, table.0);
    action(&mut game, inventory(SlotAction::FillRecipe(entry)), "");
    action(
        &mut game,
        inventory(SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut game, 65);
    aim_at(&mut game, table.0);
    action(
        &mut game,
        inventory(SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );

    let found = slot(&game, Item::FieldHeater);
    aim_from_lab_floor(&mut game, [7, 0, 7]);
    action(&mut game, SurvivalAction::Place(found), "Block placed");
    for at in [crop_inside, crop_outside] {
        aim_from_lab_floor(&mut game, at.checked_offset([0, -1, 0]).unwrap().0);
        let hoe = slot(&game, Item::Hoe);
        let seed = slot(&game, Item::Seeds);
        action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
        action(&mut game, SurvivalAction::Sow(seed), "Seeds planted");
    }

    aim_from_lab_floor(&mut game, heater.0);
    let fuel = slot(&game, Item::Charcoal);
    action(&mut game, SurvivalAction::Load(fuel), "已给暖炉添炭");
    let igniter = slot(&game, Item::FireDrill);
    action(&mut game, SurvivalAction::Load(igniter), "田间暖炉已点燃");
    assert!(matches!(
        game.world().block(heater),
        Some(FIELD_HEATER_LIT..=FIELD_HEATER_LAST)
    ));
    let growth = |game: &Game, at| game.survival().unwrap().crop_growth_at(at).unwrap();
    let before = [crop_inside, crop_outside].map(|at| growth(&game, at));
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    advance(&mut game, 400);
    let after = [crop_inside, crop_outside].map(|at| growth(&game, at));
    assert!(
        after[0] - before[0] > 1.6 * (after[1] - before[1]),
        "{before:?} -> {after:?}"
    );
    let mode = game.survival().unwrap();
    assert_eq!(
        mode.stone_age_progress().unwrap().first_warmed_crop,
        Some(crop_inside)
    );
    assert!(mode.heater_status(heater, game.tick()).unwrap().1 > 0);
    aim_from_lab_floor(&mut game, [9, 0, 7]);
    action(
        &mut game,
        SurvivalAction::Mine(0),
        "Block mined - move close to pick up",
    );
    advance(&mut game, 20);
    let before = [crop_inside, crop_outside].map(|at| growth(&game, at));
    advance(&mut game, 400);
    let after = [crop_inside, crop_outside].map(|at| growth(&game, at));
    assert!(((after[0] - before[0]) - (after[1] - before[1])).abs() < 0.01);
    assert!(
        game.survival()
            .unwrap()
            .heater_status(heater, game.tick())
            .unwrap()
            .1
            > 0
    );
}

#[test]
fn t1_pack_fills_from_dry_crest_and_a_valved_dam_remains_a_real_source_after_reopen() {
    use engine_core::content::{
        ADVANCED_WORKBENCH, DIRT, FluidKind, ROUGH_MASONRY, WOODEN_DAM_GATE, WOODEN_SPRINKLER,
        WOODEN_WATER_VALVE_Z,
    };
    let gate = BlockPosition([5, 4, 6]);
    let valve = BlockPosition([6, 4, 7]);
    let field = BlockPosition([6, 1, 8]);
    let bench = BlockPosition([10, 1, 10]);
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    snapshot.player.feet = [10.5, 1.0, 12.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| blocks[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    for x in 4..=8 {
        for z in [5, 6] {
            put(BlockPosition([x, 1, z]), DIRT);
            for y in 2..=3 {
                put(BlockPosition([x, y, z]), FluidKind::Water.source());
            }
        }
        if x != 5 && x != 6 {
            put(BlockPosition([x, 4, 6]), ROUGH_MASONRY);
        }
    }
    for x in [3, 9] {
        put(BlockPosition([x, 3, 6]), DIRT);
    }
    put(bench, ADVANCED_WORKBENCH);
    put(valve, WOODEN_WATER_VALVE_Z);
    put(BlockPosition([6, 4, 8]), WOODEN_SPRINKLER + 1);
    put(field, DIRT);
    snapshot.sections.insert(gate.split().0, blocks);
    let mut game = Game::restore(snapshot).unwrap();
    for (item, count) in [
        (Item::Lumber, 5),
        (Item::WoodenWaterPipe, 1),
        (Item::Stone, 3),
        (Item::Cobblestone, 2),
        (Item::StoneChisel, 1),
        (Item::StonePick, 1),
        (Item::Stick, 2),
        (Item::GrassCord, 1),
        (Item::Hoe, 1),
    ] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    let station = CraftingStation::AdvancedTable(bench);
    let command = |action| SurvivalAction::Inventory { station, action };
    let entries = engine_core::guide::entries(true, None);
    for part in [
        Item::RoughMasonry,
        Item::WoodenDamGate,
        Item::DamOutlet,
        Item::MasonryBundle,
    ] {
        aim_at(&mut game, bench.0);
        let recipe = entries
            .iter()
            .filter(|r| r.gets(part) && !r.uses(Item::MasonryBundle))
            .find_map(|r| r.transfer_for(station))
            .unwrap();
        action(&mut game, command(SlotAction::FillRecipe(recipe)), "");
        action(
            &mut game,
            command(SlotAction::Quick(InventorySlot::Result)),
            "Workbench order started",
        );
        advance(&mut game, 70);
        aim_at(&mut game, bench.0);
        action(
            &mut game,
            command(SlotAction::Quick(InventorySlot::Result)),
            "Workbench output taken",
        );
        if part == Item::RoughMasonry {
            assert_eq!(count(&game, Item::RoughMasonry), 5);
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item: Item::RoughMasonry,
                    count: 32,
                })],
            );
            assert_eq!(count(&game, Item::Stone), 0);
            assert_eq!(count(&game, Item::Cobblestone), 0);
            action(&mut game, SurvivalAction::CloseInventory, "");
            let chisel = game.survival().unwrap().inventory().slots()
                [slot(&game, Item::StoneChisel)]
            .unwrap();
            assert_eq!(
                chisel.remaining_durability(),
                Item::StoneChisel.durability().map(|n| n - 1)
            );
        }
    }

    assert!(
        game.survival()
            .unwrap()
            .farming_task_achieved(engine_core::FarmingTask::GateCore)
    );
    assert!(
        !game
            .survival()
            .unwrap()
            .farming_task_achieved(engine_core::FarmingTask::Dam)
    );
    let outlet = BlockPosition([6, 4, 6]);
    for (p, item) in [(gate, Item::WoodenDamGate), (outlet, Item::DamOutlet)] {
        let x = p.0[0] as f32;
        let mut view = game.snapshot();
        view.player.feet = [x + 1.20, 5.1, 8.65];
        view.player.vertical_speed = 0.;
        view.player.yaw = (-1.25_f32).atan2(2.15);
        view.player.pitch = (-1.90_f32).atan2(2.49);
        game = Game::restore(view).unwrap();
        let hit = game.aim().unwrap();
        assert_eq!(hit.block.checked_offset(hit.face), Some(p), "{hit:?}");
        let held = slot(&game, item);
        action(&mut game, SurvivalAction::Place(held), "Block placed");
    }
    assert!(
        game.world()
            .block(gate)
            .is_some_and(|s| s >= WOODEN_DAM_GATE)
    );
    assert_eq!(
        game.world().block(outlet),
        Some(engine_core::content::DAM_OUTLET + 2)
    );
    let held = slot(&game, Item::MasonryBundle);
    aim_at(&mut game, gate.0);
    action(&mut game, SurvivalAction::Place(held), "Block placed");
    assert_eq!(count(&game, Item::MasonryBundle), 22);
    assert_eq!(
        game.world().block(BlockPosition([5, 2, 6])),
        Some(ROUGH_MASONRY)
    );
    let hoe = slot(&game, Item::Hoe);
    aim_at(&mut game, field.0);
    action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    advance(&mut game, 22);
    let mode = game.survival().unwrap();
    assert!(mode.dam_reading(gate).is_some_and(|dam| dam.supply > 0));
    assert_eq!(
        mode.stone_age_progress().unwrap().first_sprinkler_delivery,
        None
    );
    aim_at(&mut game, valve.0);
    action(&mut game, SurvivalAction::Load(BAG_SIZE - 1), "水阀已打开");
    advance(&mut game, 30);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_sprinkler_delivery,
        Some(field)
    );

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    advance(&mut game, 25);
    let mode = game.survival().unwrap();
    assert_eq!(
        mode.stone_age_progress().unwrap().first_operating_dam,
        Some(gate)
    );
    assert!(mode.sprinkler_active(BlockPosition([6, 4, 8])));

    let pickaxe = slot(&game, Item::StonePick);
    let before = count(&game, Item::DamOutlet);
    aim_at(&mut game, outlet.0);
    action(
        &mut game,
        SurvivalAction::Mine(pickaxe),
        "Block mined - move close to pick up",
    );
    collect_ground(&mut game, outlet.0, Item::DamOutlet, before);
    advance(&mut game, 25);
    assert_eq!(
        game.survival().unwrap().dam_reading(gate).unwrap().supply,
        0
    );
}

#[test]
fn advanced_workbench_guide_can_fill_and_make_the_table_before_t0_graduation() {
    use engine_core::{
        content::{CRAFTING_TABLE, DIRT},
        guide::{self, Role},
    };

    let at = BlockPosition([5, 1, 9]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [5.5, 1.0, 6.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[at.split().1.offset()] = CRAFTING_TABLE;
    fixture.sections.insert(at.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    let station = CraftingStation::Table(at);
    let recipe = guide::entries(true, None)
        .into_iter()
        .find(|rule| rule.gets(Item::AdvancedWorkbench))
        .unwrap();
    for part in recipe.parts.iter().filter(|part| part.role == Role::Input) {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item: part.items[0],
                count: part.count,
            })],
        );
    }
    aim_at(&mut game, at.0);
    let inventory = |action| SurvivalAction::Inventory { station, action };
    let finished = inventory(SlotAction::Quick(InventorySlot::Result));
    action(
        &mut game,
        inventory(SlotAction::FillRecipe(
            recipe.transfer_for(station).unwrap(),
        )),
        "",
    );
    action(&mut game, finished, "Workbench order started");
    advance(&mut game, recipe.ticks.unwrap() + 1);
    aim_at(&mut game, at.0);
    action(&mut game, finished, "Workbench output taken");
    assert_eq!(count(&game, Item::AdvancedWorkbench), 1);
    assert!(
        !game
            .survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .complete()
    );
}

#[test]
fn t1_timber_machine_keeps_log_origin_and_only_credits_collected_powered_output() {
    use engine_core::{
        content::{DIRT, SHORT_AXLE, Stack, WoodSpecies},
        farmstead,
    };
    let wheel = BlockPosition([8, 3, 8]);
    let axle = BlockPosition([9, 3, 8]);
    let machine = BlockPosition([10, 3, 8]);
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| blocks[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    for (offset, state) in farmstead::WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(offset).unwrap(), state);
    }
    crate::wheel_channel(wheel, -2, true, &mut put);
    put(axle, SHORT_AXLE);
    snapshot.sections.insert(wheel.split().0, blocks);

    // From the east the axle end, rather than a neighboring wheel cell, is selected.
    snapshot.player.feet = [12.25, 1.96, 8.5];
    snapshot.player.yaw = -std::f32::consts::FRAC_PI_2;
    snapshot.player.pitch = 0.0;
    let mut game = Game::restore(snapshot).unwrap();
    for (item, count) in [
        (Item::WoodTimberMachine, 1),
        (Item::BirchLog, 1),
        (Item::StrippedLog, 1),
    ] {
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
    assert_eq!(
        (game.aim().unwrap().block, game.aim().unwrap().face),
        (axle, [1, 0, 0])
    );
    let item = slot(&game, Item::WoodTimberMachine);
    action(&mut game, SurvivalAction::Place(item), "Block placed");
    let annex = [1, -1]
        .into_iter()
        .filter_map(|dz| machine.checked_offset([0, 0, dz]))
        .find(|&part| farmstead::timber::controller_at(game.world(), part) == Some(machine))
        .unwrap();
    let station = CraftingStation::TimberMachine(machine);
    let command = |action| SurvivalAction::Inventory { station, action };
    let guide = engine_core::guide::entries(true, None);
    let output = |product, input| {
        guide
            .iter()
            .filter(|entry| entry.gets(product) && entry.uses(input))
            .find_map(|entry| entry.transfer_for(station))
            .unwrap()
    };

    aim_at(&mut game, annex.0);
    action(
        &mut game,
        command(SlotAction::FillRecipe(output(Item::Stick, Item::BirchLog))),
        "",
    );
    action(
        &mut game,
        command(SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut game, 40);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    assert!(game.survival().unwrap().farm_powered(game.world(), machine));
    advance(&mut game, 70);
    let progress = |game: &Game| {
        let p = game.survival().unwrap().stone_age_progress().unwrap();
        (p.first_powered_product, p.first_timber_product)
    };
    assert_eq!(progress(&game), (None, None));
    assert_eq!(count(&game, Item::Bark), 0);
    aim_at(&mut game, annex.0);
    action(
        &mut game,
        command(SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );
    assert_eq!(progress(&game), (Some(machine), Some(machine)));
    assert_eq!(count(&game, Item::BirchLog), 0);
    assert_eq!(count(&game, Item::Bark), 1);
    let crafted = game.survival().unwrap().inventory().slots()[slot(&game, Item::Stick)].unwrap();
    assert_eq!(
        (crafted.count, crafted.wood_species()),
        (12, Some(WoodSpecies::Birch))
    );

    action(
        &mut game,
        command(SlotAction::FillRecipe(output(
            Item::WoodenFlume,
            Item::StrippedLog,
        ))),
        "",
    );
    action(
        &mut game,
        command(SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut game, 150);
    aim_at(&mut game, annex.0);
    action(
        &mut game,
        command(SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );
    assert_eq!(count(&game, Item::WoodenFlume), 5);
    assert_eq!(count(&game, Item::Bark), 1);

    let empty = BAG_SIZE - 1;
    action(
        &mut game,
        SurvivalAction::Mine(empty),
        "Block mined - move close to pick up",
    );
    assert_eq!(game.world().block(machine), Some(AIR));
    assert_eq!(game.world().block(annex), Some(AIR));
    assert_eq!(
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .filter(|drop| drop.stack == Stack::new(Item::WoodTimberMachine, 1))
            .count(),
        1
    );
}

#[test]
fn wheel_assistance_finishes_real_woodwork_and_never_grants_an_independent_product() {
    use engine_core::{
        content::{ADVANCED_WORKBENCH, DIRT, SHORT_AXLE},
        farmstead::WATERWHEEL,
    };

    let wheel = BlockPosition([8, 3, 8]);
    let axle = BlockPosition([9, 3, 8]);
    let bench = BlockPosition([10, 3, 8]);
    let station = CraftingStation::AdvancedTable(bench);
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| blocks[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    for (offset, state) in WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(offset).unwrap(), state);
    }
    crate::wheel_channel(wheel, -2, true, &mut put);
    put(bench, ADVANCED_WORKBENCH);
    snapshot.sections.insert(wheel.split().0, blocks);
    snapshot.player.feet = [10.5, 1.0, 10.5];
    let mut game = Game::restore(snapshot).unwrap();
    for (item, count) in [(Item::Lumber, 8), (Item::Stone, 1), (Item::Stick, 5)] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    let work = |action| SurvivalAction::Inventory { station, action };
    let start = |game: &mut Game, output| {
        let recipe = engine_core::guide::entries(true, None)
            .iter()
            .filter(|entry| entry.gets(output))
            .find_map(|entry| entry.transfer_for(station))
            .unwrap();
        aim_at(game, bench.0);
        action(game, work(SlotAction::FillRecipe(recipe)), "");
        action(
            game,
            work(SlotAction::Click(InventorySlot::Result, false)),
            "Workbench order started",
        );
    };
    let collect = |game: &mut Game| {
        aim_at(game, bench.0);
        action(
            game,
            work(SlotAction::Quick(InventorySlot::Result)),
            "Workbench output taken",
        );
    };
    let set_axle = |game: &Game, state| {
        let mut snapshot = game.snapshot();
        let (page, cell) = axle.split();
        snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = state;
        Game::restore(snapshot).unwrap()
    };
    let wait_for_output = |game: &mut Game| -> u16 {
        let mut ticks = 1;
        while game
            .survival()
            .unwrap()
            .workbench(bench)
            .unwrap()
            .output
            .is_none()
        {
            assert!(ticks < 80);
            advance(game, 1);
            ticks += 1;
        }
        ticks
    };
    start(&mut game, Item::WoodenWheelHub);
    let mut manual = Game::restore(game.snapshot()).unwrap();
    let mut powered = set_axle(&game, SHORT_AXLE);
    let has_status = |game: &Game, expected: &str| {
        use engine_core::inspection::{InspectionDetail, inspect_block};
        let mut observer = Game::restore(game.snapshot()).unwrap();
        aim_at(&mut observer, bench.0);
        let hit = observer.aim().unwrap();
        assert_eq!(hit.block, bench);
        inspect_block(&observer, hit, false)
            .unwrap()
            .details
            .iter()
            .any(|line| matches!(line, InspectionDetail::Text(text) if text.contains(expected)))
    };
    assert!(has_status(&manual, "未接动力"));
    assert!(has_status(&powered, "木作助力中 ×2.00"));
    let mut disconnected = Game::restore(powered.snapshot()).unwrap();
    let manual_ticks = wait_for_output(&mut manual);
    let powered_ticks = wait_for_output(&mut powered);
    assert_eq!(manual_ticks, 60);
    assert!(powered_ticks.abs_diff(30_u16) <= 1);
    assert!(has_status(&powered, "木作可助力"));
    let progress = |game: &Game| {
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .clone()
    };
    assert_eq!(progress(&manual).first_assisted_work, None);
    assert_eq!(progress(&powered).first_assisted_work, Some(bench));
    advance(&mut disconnected, 10);
    assert_eq!(progress(&disconnected).first_assisted_work, None);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&set_axle(&disconnected, AIR)).unwrap();
    let mut resumed = store.load().unwrap().unwrap();
    let finish_ticks = wait_for_output(&mut resumed) + 10;
    assert!(finish_ticks > powered_ticks && finish_ticks < manual_ticks);
    assert_eq!(progress(&resumed).first_assisted_work, Some(bench));
    collect(&mut resumed);
    assert_eq!(count(&resumed, Item::WoodenWheelHub), 1);
    for output in [Item::WoodenWaterwheel, Item::ShortAxle] {
        start(&mut resumed, output);
        wait_for_output(&mut resumed);
        collect(&mut resumed);
    }
    let progress = progress(&resumed);
    assert_eq!(progress.first_wheel_hub, Some(bench));
    assert_eq!(progress.first_wheel_built, Some(bench));
    assert_eq!(progress.first_axle_built, Some(bench));
    assert_eq!(progress.first_powered_product, None);
    println!(
        "Wheel hub: manual {manual_ticks}, powered {powered_ticks}, interrupted {finish_ticks} ticks"
    );
}

#[test]
fn t1_watermill_pauses_on_detached_power_and_records_only_taken_output() {
    use engine_core::{
        content::{DIRT, SHORT_AXLE, WATER_MILL},
        farmstead,
    };

    let wheel = BlockPosition([8, 3, 8]);
    let axle = BlockPosition([9, 3, 8]);
    let mill = BlockPosition([10, 3, 8]);
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| blocks[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    for (offset, state) in farmstead::WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(offset).unwrap(), state);
    }
    crate::wheel_channel(wheel, -2, true, &mut put);
    put(mill, WATER_MILL);
    snapshot.sections.insert(wheel.split().0, blocks);
    snapshot.player.feet = [10.5, 1.0, 10.5];
    let mut game = Game::restore(snapshot).unwrap();
    aim_at(&mut game, mill.0);
    let station = CraftingStation::WaterMill(mill);
    let step = |game: &mut Game, n| {
        for _ in 0..n {
            game.step(Motion::default(), &[]);
        }
    };
    let set_axle = |game: &Game, state| {
        let mut snapshot = game.snapshot();
        let (page, cell) = axle.split();
        snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = state;
        Game::restore(snapshot).unwrap()
    };
    let command = |action| SurvivalAction::Inventory { station, action };
    let progress = |game: &Game| {
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_powered_product
    };
    let recipe = engine_core::guide::entries(true, None)
        .into_iter()
        .find(|entry| entry.gets(Item::CoarseFlour) && entry.uses(Item::WaterMill))
        .and_then(|entry| entry.transfer_for(station))
        .unwrap();
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::Wheat,
            count: 2,
        })],
    );
    action(&mut game, command(SlotAction::FillRecipe(recipe)), "");
    action(
        &mut game,
        command(SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    step(&mut game, 120);
    let job = |game: &Game| game.survival().unwrap().workbench(mill).unwrap().elapsed;
    assert_eq!(job(&game), 0);
    assert_eq!(progress(&game), None);

    game = set_axle(&game, SHORT_AXLE);
    assert!(game.survival().unwrap().farm_powered(game.world(), mill));
    step(&mut game, 20);
    assert_eq!(job(&game), 20);
    game = set_axle(&game, AIR);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    step(&mut game, 120);
    assert_eq!(job(&game), 20);
    game = set_axle(&game, SHORT_AXLE);
    step(&mut game, 80);
    assert_eq!(progress(&game), None);
    assert_eq!(count(&game, Item::CoarseFlour), 0);
    aim_at(&mut game, mill.0);
    action(
        &mut game,
        command(SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );
    assert_eq!(count(&game, Item::CoarseFlour), 1);
    assert_eq!(progress(&game), Some(mill));
    let records = game.survival().unwrap().stone_age_progress().unwrap();
    assert_eq!(records.first_milled_flour, Some(mill));
    assert_eq!(records.first_driven_load, Some(mill));
    assert_eq!(records.first_turning_wheel, Some(wheel));
}

#[test]
fn farm_table_breeds_without_paper_and_notebook_follows_real_field_trial_after_move() {
    exercise_breeding_trial(false);
}

#[test]
fn abundant_fertilized_harvest_reopens_with_the_full_yield_in_the_notebook() {
    exercise_breeding_trial(true);
}

fn exercise_breeding_trial(abundant: bool) {
    use engine_core::{
        SeedLine,
        content::{
            ADVANCED_WORKBENCH, BREEDING_TABLE, BREEDING_TABLE_PART, DIRT, SPRING, Stack,
            farmland_moisture,
        },
        farmstead::breeding,
        guide,
    };
    use serde_json::json;

    let advanced = BlockPosition([5, 1, 11]);
    let original = BlockPosition([7, 1, 8]);
    let annex = BlockPosition([8, 1, 8]);
    let relocated = BlockPosition([10, 1, 8]);
    let soil = BlockPosition([5, 1, 6]);
    let plant = soil.checked_offset([0, 1, 0]).unwrap();
    let parent_a = if abundant {
        serde_json::from_value(json!({"crop":"wheat","selection":3,"abundant":true})).unwrap()
    } else {
        SeedLine::default()
    };
    let parent_b: SeedLine =
        serde_json::from_value(json!({"crop":"wheat", "selection":1})).unwrap();
    let child = parent_a.cross(parent_b).unwrap();
    assert_ne!(child, parent_a);
    assert_ne!(child, parent_b);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [7.5, 1.0, 12.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    for (at, state) in [
        (advanced, ADVANCED_WORKBENCH),
        (soil, DIRT),
        (BlockPosition([4, 1, 6]), SPRING),
    ] {
        blocks[at.split().1.offset()] = state;
    }
    fixture.sections.insert(advanced.split().0, blocks);
    let mut mode = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    // Two orders with the same pair are used to distinguish an unrecorded and a recorded offspring.
    for (slot, line) in [(9, parent_a), (10, parent_b)] {
        mode["inventory"]["slots"][slot] = json!(Stack::seeds(line, 2));
    }
    fixture.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [
        (Item::Lumber, 4),
        (Item::Stone, 2),
        (Item::GrassCord, 1),
        (Item::SugarCane, 1),
        (Item::WaterCup, 1),
        (Item::StoneHammer, 1),
        (Item::Stick, 1),
        (Item::Charcoal, 1),
        (Item::Hoe, 1),
    ] {
        assert!(matches!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count
                })]
            )
            .outcomes
            .as_slice(),
            [Outcome::Control(Ok(_))]
        ));
    }

    let make =
        |game: &mut Game, output: Item, station: CraftingStation, at: Option<BlockPosition>| {
            let recipe = guide::entries(true, None)
                .into_iter()
                .filter(|entry| entry.gets(output))
                .find_map(|entry| entry.transfer_for(station))
                .unwrap_or_else(|| panic!("Recipe for {output:?} should work at {station:?}"));
            if let Some(at) = at {
                aim_at(game, at.0);
            }
            let inv = |action| SurvivalAction::Inventory { station, action };
            let take = inv(SlotAction::Quick(InventorySlot::Result));
            action(game, inv(SlotAction::FillRecipe(recipe)), "");
            action(game, take, "Workbench order started");
            advance(game, 170);
            if let Some(at) = at {
                aim_at(game, at.0);
            }
            action(game, take, "Workbench output taken");
            // Return a retained tool and the empty cup from their original input slots.
            action(game, SurvivalAction::CloseInventory, "");
        };
    make(
        &mut game,
        Item::BreedingTable,
        CraftingStation::AdvancedTable(advanced),
        Some(advanced),
    );

    let place = |game: &mut Game, at: BlockPosition| {
        let mut view = game.snapshot();
        let [x, y, z] = at.0;
        view.player.feet = [x as f32 + 0.5, y as f32 + 1.7, z as f32 - 0.45];
        view.player.yaw = std::f32::consts::PI;
        view.player.pitch = -1.32;
        view.player.vertical_speed = 0.0;
        view.player.horizontal_motion = [0.0; 2];
        *game = Game::restore(view).unwrap();
        let hit = game.aim().unwrap();
        assert_eq!(hit.face, [0, 1, 0]);
        assert_eq!(hit.block.checked_offset(hit.face), Some(at));
        let table = slot(game, Item::BreedingTable);
        action(game, SurvivalAction::Place(table), "Block placed");
    };
    place(&mut game, original);
    assert_eq!(game.world().block(original), Some(BREEDING_TABLE));
    assert_eq!(game.world().block(annex), Some(BREEDING_TABLE_PART));
    assert_eq!(breeding::controller_at(game.world(), annex), Some(original));

    let stand_at_desk = |game: &mut Game, part: BlockPosition| {
        let [x, y, z] = part.0;
        let mut view = game.snapshot();
        view.player.feet = [x as f32 + 0.5, y as f32, z as f32 + 2.9];
        view.player.yaw = 0.0;
        view.player.pitch = -0.34;
        view.player.vertical_speed = 0.0;
        view.player.horizontal_motion = [0.0; 2];
        *game = Game::restore(view).unwrap();
        assert_eq!(game.aim().map(|hit| hit.block), Some(part));
    };
    let cross = |game: &mut Game, from: BlockPosition| {
        let inv = |action| SurvivalAction::Inventory {
            station: CraftingStation::BreedingTable(original),
            action,
        };
        stand_at_desk(game, from);
        for (parent, index) in [(parent_a, 0), (parent_b, 1)] {
            let bag = game
                .survival()
                .unwrap()
                .inventory()
                .slots()
                .iter()
                .position(|stack| stack.is_some_and(|stack| stack.seed_line() == Some(parent)))
                .unwrap();
            action(
                game,
                inv(SlotAction::Click(InventorySlot::Bag(bag), false)),
                "",
            );
            action(
                game,
                inv(SlotAction::Click(InventorySlot::Grid(index), false)),
                "",
            );
        }
        let take = inv(SlotAction::Click(InventorySlot::Result, false));
        action(game, take, "Workbench order started");
        advance(game, 41);
        stand_at_desk(game, from);
        action(
            game,
            inv(SlotAction::Quick(InventorySlot::Result)),
            "Workbench output taken",
        );
        action(game, SurvivalAction::CloseInventory, "");
    };
    cross(&mut game, annex);
    assert!(game.survival().unwrap().breeding_trials(original).is_none());
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_crossbreeding,
        Some(original)
    );
    assert!(
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .contains(&Some(Stack::seeds(child, 1)))
    );

    let hammer_slot = slot(&game, Item::StoneHammer);
    let hammer = game.survival().unwrap().inventory().slots()[hammer_slot]
        .unwrap()
        .remaining_durability()
        .unwrap();
    make(
        &mut game,
        Item::FiberPaper,
        CraftingStation::AdvancedTable(advanced),
        Some(advanced),
    );
    assert_eq!(count(&game, Item::SugarCane), 0);
    assert_eq!(count(&game, Item::WaterCup), 0);
    assert_eq!(count(&game, Item::Cup), 1);
    let hammer_slot = slot(&game, Item::StoneHammer);
    assert_eq!(
        game.survival().unwrap().inventory().slots()[hammer_slot]
            .unwrap()
            .remaining_durability(),
        Some(hammer - 1)
    );
    make(
        &mut game,
        Item::WritingStylus,
        CraftingStation::Player,
        None,
    );
    make(
        &mut game,
        Item::PaperAndPen,
        CraftingStation::AdvancedTable(advanced),
        Some(advanced),
    );
    aim_at(&mut game, annex.0);
    let writing_set = slot(&game, Item::PaperAndPen);
    action(
        &mut game,
        SurvivalAction::Load(writing_set),
        "农作台已装入纸笔",
    );
    assert!(
        game.world()
            .block(original)
            .is_some_and(breeding::is_recording)
    );
    cross(&mut game, original);

    let trials = game.survival().unwrap().breeding_trials(original).unwrap();
    assert_eq!(trials.len(), 1);
    assert_eq!(trials[0].parents, [parent_a, parent_b]);
    assert_eq!(trials[0].offspring, child);
    assert_eq!(trials[0].planting, None);
    assert_eq!(trials[0].harvest, None);

    aim_at(&mut game, soil.0);
    let hoe = slot(&game, Item::Hoe);
    action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    advance(&mut game, 403);
    aim_at(&mut game, soil.0);
    let seed_slot = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.seed_line() == Some(child)))
        .unwrap();
    let moisture = farmland_moisture(game.world().block(soil).unwrap()).unwrap();
    action(&mut game, SurvivalAction::Sow(seed_slot), "Seeds planted");
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    let report = game.survival().unwrap().breeding_trials(original).unwrap()[0];
    let planted = report.planting.unwrap();
    assert_eq!(planted.at, plant);
    assert_eq!(planted.conditions.moisture, moisture);
    assert_eq!(report.harvest, None);

    if abundant {
        // Seed only the physical dose on the existing field. Harvest,
        // observation and recording must all run through player actions.
        let mut view = game.snapshot();
        let mut mode = serde_json::to_value(view.survival.take().unwrap()).unwrap();
        let full = game.survival().unwrap().fertilizer_dose(soil).1;
        mode["mixing"] = json!({
            "composters": [], "mixers": [], "vats": [],
            "doses": [{"soil":soil,"received":full,"mixed":2000}]
        });
        view.survival = Some(serde_json::from_value(mode).unwrap());
        game = Game::restore(view).unwrap();
    }
    advance(&mut game, 3100);
    gather(&mut game, plant.0, RIPE_CROP, Item::Wheat, None);
    let completed = game.survival().unwrap().breeding_trials(original).unwrap()[0];
    let expected = completed.harvest.unwrap().units;
    assert!(if abundant {
        (4..=5).contains(&expected)
    } else {
        (2..=3).contains(&expected)
    });
    assert_eq!(count(&game, Item::Wheat), expected);
    assert_eq!(
        game.survival()
            .unwrap()
            .observed_line(child)
            .unwrap()
            .largest_yield,
        expected
    );
    assert_eq!(completed.harvest.unwrap().conditions.moisture, 4);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_recorded_trial,
        Some(original)
    );

    aim_at(&mut game, annex.0);
    action(
        &mut game,
        SurvivalAction::Mine(BAG_SIZE - 1),
        "农作台已整件收回",
    );
    assert_eq!(game.world().block(original), Some(AIR));
    assert_eq!(game.world().block(annex), Some(AIR));
    collect_ground(&mut game, annex.0, Item::BreedingTable, 0);
    if count(&game, Item::PaperAndPen) == 0 {
        collect_ground(&mut game, annex.0, Item::PaperAndPen, 0);
    }
    assert!(
        game.survival().unwrap().inventory().slots()[slot(&game, Item::PaperAndPen)]
            .unwrap()
            .notebook_id()
            .is_some()
    );
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    place(&mut game, relocated);
    aim_at(&mut game, relocated.0);
    let writing_set = slot(&game, Item::PaperAndPen);
    action(
        &mut game,
        SurvivalAction::Load(writing_set),
        "农作台已装入纸笔",
    );
    assert_eq!(
        game.survival().unwrap().breeding_trials(relocated),
        Some(&[completed][..])
    );
    assert_eq!(game.survival().unwrap().breeding_trials(original), None);
    assert_eq!(
        game.survival()
            .unwrap()
            .observed_line(child)
            .unwrap()
            .largest_yield,
        expected
    );
}

#[test]
fn t1_water_thresher_retains_three_outputs_when_power_is_lost_and_restored() {
    use engine_core::{
        content::{DIRT, SHORT_AXLE, WATER_THRESHER},
        farmstead, guide,
    };
    let wheel = BlockPosition([8, 3, 8]);
    let axle = BlockPosition([9, 3, 8]);
    let machine = BlockPosition([10, 3, 8]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [10.5, 1.0, 10.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| blocks[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    for (offset, state) in farmstead::WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(offset).unwrap(), state);
    }
    crate::wheel_channel(wheel, -2, true, &mut put);
    put(machine, WATER_THRESHER);
    fixture.sections.insert(wheel.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();

    let power = |game: &Game, state| {
        let mut snapshot = game.snapshot();
        let (page, cell) = axle.split();
        snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = state;
        Game::restore(snapshot).unwrap()
    };
    let station = CraftingStation::WaterThresher(machine);
    let cmd = |action| SurvivalAction::Inventory { station, action };
    let job = |game: &Game| game.survival().unwrap().workbench(machine).unwrap().elapsed;
    let recipe = guide::entries(true, None)
        .into_iter()
        .find_map(|entry| {
            entry
                .uses(Item::WheatSheaf)
                .then(|| entry.transfer_for(station))
                .flatten()
        })
        .expect("actual mechanical threshing recipe");
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::WheatSheaf,
            count: 2,
        })],
    );
    aim_at(&mut game, machine.0);
    action(&mut game, cmd(SlotAction::FillRecipe(recipe)), "");
    let sheaf = slot(&game, Item::WheatSheaf);
    for item_slot in [InventorySlot::Bag(sheaf), InventorySlot::Grid(0)] {
        action(&mut game, cmd(SlotAction::Click(item_slot, false)), "");
    }
    assert_eq!(count(&game, Item::WheatSheaf), 0);
    let take = cmd(SlotAction::Quick(InventorySlot::Result));
    action(&mut game, take, "Workbench order started");
    advance(&mut game, 45);
    assert_eq!(job(&game), 0);

    game = power(&game, SHORT_AXLE);
    advance(&mut game, 20);
    assert_eq!(job(&game), 20);
    game = power(&game, AIR);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    advance(&mut game, 45);
    assert_eq!(job(&game), 20);
    game = power(&game, SHORT_AXLE);
    advance(&mut game, 60);
    assert_eq!(count(&game, Item::ChaffedWheat), 0);
    assert_eq!(count(&game, Item::Seeds), 0);
    assert_eq!(count(&game, Item::LongStraw), 0);
    aim_at(&mut game, machine.0);
    action(&mut game, take, "Workbench output taken");
    assert_eq!(count(&game, Item::ChaffedWheat), 2);
    assert_eq!(count(&game, Item::Seeds), 4);
    assert_eq!(count(&game, Item::LongStraw), 2);
    assert_eq!(count(&game, Item::WheatSheaf), 0);
    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    assert_eq!(progress.first_powered_product, Some(machine));
    assert_eq!(progress.first_wheat_threshed, Some(machine));
}

#[test]
fn early_t1_storage_milling_and_irrigation_persist_without_graduating() {
    use engine_core::{
        StoneAgeProgress, StoneAgeTask,
        content::{
            DIRT, FluidKind, SHORT_AXLE, WATER_MILL, WOODEN_FLUME, WOODEN_SPRINKLER,
            WOODEN_WATER_TANK, WOODEN_WATER_VALVE,
        },
        farmstead, guide,
    };
    use serde_json::json;

    let wheel = BlockPosition([8, 3, 8]);
    let mill = BlockPosition([10, 3, 8]);
    let tank = BlockPosition([4, 4, 12]);
    let valve = BlockPosition([5, 4, 12]);
    let field = BlockPosition([6, 1, 12]);
    let cabinet = BlockPosition([13, 1, 10]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [13.5, 2.1, 10.5];
    fixture.player.pitch = -1.5;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| blocks[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    for (offset, state) in farmstead::WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(offset).unwrap(), state);
    }
    crate::wheel_channel(wheel, -2, true, &mut put);
    let water = FluidKind::Water;
    for (at, state) in [
        ([9, 3, 8], SHORT_AXLE),
        (mill.0, WATER_MILL),
        ([2, 4, 12], water.source()),
        ([3, 4, 12], WOODEN_FLUME),
        (tank.0, WOODEN_WATER_TANK),
        (valve.0, WOODEN_WATER_VALVE),
        ([6, 4, 12], WOODEN_SPRINKLER),
        (field.0, FARMLAND),
    ] {
        put(BlockPosition(at), state);
    }
    fixture.sections.insert(wheel.split().0, blocks);
    let mut saved = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    saved["stone_age_progress"]["checkpoints"] = json!(1u64 << StoneAgeTask::TameAnimal as u8);
    saved["stone_age_progress"]["first_fired_kiln"] = json!(cabinet);
    saved["stone_age_progress"]["first_pottery"] = json!(cabinet);
    saved["stone_age_progress"]["first_small_kiln_bricks"] = json!(cabinet);
    saved["irrigation"] = json!({"tanks":[{"position":tank,"amount":0}], "buckets":[]});
    fixture.survival = Some(serde_json::from_value(saved).unwrap());
    let mut game = Game::restore(fixture).unwrap();
    fn milestones(game: &Game) -> &StoneAgeProgress {
        game.survival().unwrap().stone_age_progress().unwrap()
    }
    assert!(milestones(&game).complete());
    assert!(!milestones(&game).farming_complete());
    for (item, count) in [(Item::GrainCabinet, 1), (Item::Wheat, 2)] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    let cabinet_slot = slot(&game, Item::GrainCabinet);
    let mut placement = game.snapshot();
    placement.player.feet = [13.5, 2.1, 10.5];
    placement.player.vertical_speed = 0.0;
    placement.player.pitch = -1.5;
    game = Game::restore(placement).unwrap();
    let placed = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Place(cabinet_slot))],
    );
    assert!(
        game.world()
            .block(cabinet)
            .is_some_and(engine_core::content::is_grain_cabinet),
        "{:?}",
        placed.outcomes
    );
    aim_at(&mut game, cabinet.0);
    let opened = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::OpenChest(cabinet))],
    );
    assert_eq!(opened.outcomes, [Outcome::ChestOpened(cabinet)]);
    let cabinet_station = CraftingStation::GrainCabinet(cabinet);
    let wheat = slot(&game, Item::Wheat);
    let inventory = |station, action| SurvivalAction::Inventory { station, action };
    action(
        &mut game,
        inventory(
            cabinet_station,
            SlotAction::Quick(InventorySlot::Bag(wheat)),
        ),
        "",
    );
    assert_eq!(milestones(&game).first_grain_storage, Some(cabinet));
    assert!(!milestones(&game).farming_complete());
    action(
        &mut game,
        inventory(
            cabinet_station,
            SlotAction::Quick(InventorySlot::Container(0)),
        ),
        "",
    );

    aim_at(&mut game, mill.0);
    let mill_station = CraftingStation::WaterMill(mill);
    let recipe = guide::entries(true, None)
        .into_iter()
        .find_map(|entry| entry.transfer_for(mill_station))
        .unwrap();
    let result = inventory(mill_station, SlotAction::Quick(InventorySlot::Result));
    action(
        &mut game,
        inventory(mill_station, SlotAction::FillRecipe(recipe)),
        "",
    );
    action(&mut game, result, "Workbench order started");
    for _ in 0..100 {
        game.step(Motion::default(), &[]);
    }
    assert_eq!(milestones(&game).first_powered_product, None);
    aim_at(&mut game, mill.0);
    action(&mut game, result, "Workbench output taken");
    assert_eq!(milestones(&game).first_powered_product, Some(mill));
    assert!(!milestones(&game).farming_complete());

    aim_at(&mut game, valve.0);
    action(&mut game, SurvivalAction::Load(8), "水阀已打开");
    advance(&mut game, 600);
    assert_eq!(milestones(&game).first_sprinkler_delivery, Some(field));
    assert!(!milestones(&game).farming_complete());
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    assert!(!milestones(&store.load().unwrap().unwrap()).farming_complete());
}

#[test]
fn stone_bound_chest_requires_the_advanced_table_and_preserves_the_last_row() {
    use engine_core::content::{ADVANCED_WORKBENCH, DIRT, STONE_BOUND_CHEST};
    let bench = BlockPosition([5, 1, 9]);
    let at = BlockPosition([7, 1, 6]);
    let mut scene = Game::stone_age_world(1122).snapshot();
    scene.stream = None;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[bench.split().1.offset()] = ADVANCED_WORKBENCH;
    scene.sections.insert(bench.split().0, blocks);
    scene.player.feet = [5.5, 1.0, 6.5];
    let mut game = Game::restore(scene).unwrap();
    for (item, count) in [
        (Item::Lumber, 3),
        (Item::RoughMasonry, 5),
        (Item::Wheat, 64),
        (Item::StonePick, 1),
    ] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    let table = CraftingStation::AdvancedTable(bench);
    let entries = engine_core::guide::entries(true, None);
    let mut recipes = entries
        .iter()
        .filter(|entry| entry.gets(Item::StoneBoundChest));
    let recipe = recipes.next().unwrap();
    assert!(recipes.next().is_none());
    for station in [CraftingStation::Player, CraftingStation::Table(bench)] {
        assert!(recipe.transfer_for(station).is_none());
    }
    let inv = |station, action| SurvivalAction::Inventory { station, action };
    aim_at(&mut game, bench.0);
    action(
        &mut game,
        inv(
            table,
            SlotAction::FillRecipe(recipe.transfer_for(table).unwrap()),
        ),
        "",
    );
    let take = inv(table, SlotAction::Quick(InventorySlot::Result));
    action(&mut game, take, "Workbench order started");
    advance(&mut game, recipe.ticks.unwrap() + 1);
    aim_at(&mut game, bench.0);
    action(&mut game, take, "Workbench output taken");
    assert_eq!(count(&game, Item::Lumber), 0);
    assert_eq!(count(&game, Item::RoughMasonry), 0);
    let mut scene = game.snapshot();
    scene.player.feet = [7.5, 2.1, 6.5];
    scene.player.vertical_speed = 0.0;
    scene.player.horizontal_motion = [0.0; 2];
    scene.player.pitch = -1.5;
    game = Game::restore(scene).unwrap();
    let selected = slot(&game, Item::StoneBoundChest);
    let chest_task = engine_core::FarmingTask::StoneChest;
    assert!(!game.survival().unwrap().farming_task_achieved(chest_task));
    action(&mut game, SurvivalAction::Place(selected), "Block placed");
    assert_eq!(game.world().block(at), Some(STONE_BOUND_CHEST));
    assert!(game.survival().unwrap().farming_task_achieved(chest_task));
    aim_at(&mut game, at.0);
    let open = Action::Survival(SurvivalAction::OpenChest(at));
    assert_eq!(
        game.step(Motion::default(), &[open]).outcomes,
        [Outcome::ChestOpened(at)]
    );
    let chest = CraftingStation::Chest(at);
    assert_eq!((chest.storage_rows(), chest.storage_columns()), (4, 9));
    let wheat = slot(&game, Item::Wheat);
    let click = |slot| inv(chest, SlotAction::Click(slot, false));
    action(&mut game, click(InventorySlot::Bag(wheat)), "");
    action(
        &mut game,
        inv(
            chest,
            SlotAction::Drag {
                bag: 0,
                grid: 0,
                container: (1 << 31) | (1 << 35),
                one_each: false,
            },
        ),
        "",
    );
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    let mode = game.survival().unwrap();
    assert_eq!(mode.stone_age_progress().unwrap().first_grain_storage, None);
    assert!(mode.farming_task_achieved(chest_task));
    assert!(!mode.farming_task_achieved(engine_core::FarmingTask::Reserve));
    let slots = mode.output_bin(at).unwrap().slots();
    assert_eq!(slots.len(), 36);
    for index in [31, 35] {
        let stack = slots[index].unwrap();
        assert_eq!((stack.item, stack.count), (Item::Wheat, 32));
    }
    action(
        &mut game,
        inv(chest, SlotAction::Quick(InventorySlot::Container(35))),
        "",
    );
    assert_eq!(count(&game, Item::Wheat), 32);
    action(&mut game, SurvivalAction::CloseChest(at), "");
    assert!(
        !game
            .survival()
            .unwrap()
            .output_bin(at)
            .unwrap()
            .lid_is_open()
    );
    aim_at(&mut game, at.0);
    let pick = slot(&game, Item::StonePick);
    action(
        &mut game,
        SurvivalAction::Mine(pick),
        "Block mined - move close to pick up",
    );
    let mode = game.survival().unwrap();
    assert!(mode.output_bin(at).is_none());
    let dropped = |item| {
        mode.drops()
            .iter()
            .filter(|drop| drop.stack.item == item)
            .map(|drop| drop.stack.count)
            .sum::<u16>()
    };
    assert_eq!(dropped(Item::StoneBoundChest), 1);
    assert_eq!(dropped(Item::Wheat), 32);
}

#[test]
fn t1_cabinet_recipe_stores_farm_produce_and_records_only_a_real_deposit() {
    use engine_core::content::{ADVANCED_WORKBENCH, DIRT, is_grain_cabinet};

    let bench = BlockPosition([5, 1, 9]);
    let cabinet = BlockPosition([7, 1, 6]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[bench.split().1.offset()] = ADVANCED_WORKBENCH;
    fixture.sections.insert(bench.split().0, blocks);
    fixture.player.feet = [5.5, 1.0, 6.5];
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [
        (Item::Lumber, 7),
        (Item::GrassCord, 1),
        (Item::Wheat, 2),
        (Item::Pebble, 1),
    ] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    aim_at(&mut game, bench.0);
    let table = CraftingStation::AdvancedTable(bench);
    let recipe = engine_core::guide::entries(true, None)
        .iter()
        .find(|entry| entry.gets(Item::GrainCabinet))
        .and_then(|entry| entry.transfer_for(table))
        .unwrap();
    let inventory = |station, action| SurvivalAction::Inventory { station, action };
    action(
        &mut game,
        inventory(table, SlotAction::FillRecipe(recipe)),
        "",
    );
    let result = inventory(table, SlotAction::Quick(InventorySlot::Result));
    action(&mut game, result, "Workbench order started");
    for _ in 0..60 {
        game.step(Motion::default(), &[]);
    }
    aim_at(&mut game, bench.0);
    action(&mut game, result, "Workbench output taken");
    assert_eq!(count(&game, Item::Lumber), 0);
    let mut fixture = game.snapshot();
    fixture.player.feet = [7.5, 2.1, 6.5];
    fixture.player.vertical_speed = 0.0;
    fixture.player.horizontal_motion = [0.0; 2];
    fixture.player.pitch = -1.5;
    game = Game::restore(fixture).unwrap();
    let target = game.aim().unwrap();
    assert_eq!(target.block.checked_offset(target.face), Some(cabinet));
    let item = slot(&game, Item::GrainCabinet);
    let placed = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Place(item))],
    );
    assert!(
        game.world().block(cabinet).is_some_and(is_grain_cabinet),
        "{:?}",
        placed.outcomes
    );
    aim_at(&mut game, cabinet.0);
    let opened = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::OpenChest(cabinet))],
    );
    assert_eq!(opened.outcomes, [Outcome::ChestOpened(cabinet)]);
    let station = CraftingStation::GrainCabinet(cabinet);
    let pebble = slot(&game, Item::Pebble);
    game.step(
        Motion::default(),
        &[Action::Survival(inventory(
            station,
            SlotAction::Quick(InventorySlot::Bag(pebble)),
        ))],
    );
    let progress = |game: &Game| {
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_grain_storage
    };
    assert_eq!(progress(&game), None);
    assert_eq!(count(&game, Item::Pebble), 1);
    assert!(
        game.survival()
            .unwrap()
            .output_bin(cabinet)
            .unwrap()
            .slots()
            .iter()
            .all(Option::is_none)
    );
    let wheat = slot(&game, Item::Wheat);
    action(
        &mut game,
        inventory(station, SlotAction::Quick(InventorySlot::Bag(wheat))),
        "",
    );
    assert_eq!(count(&game, Item::Wheat), 0);
    assert_eq!(progress(&game), Some(cabinet));
    let reserve = |game: &Game| {
        game.survival()
            .unwrap()
            .farming_task_achieved(engine_core::FarmingTask::Reserve)
    };
    assert!(!reserve(&game));
    for (item, count) in [
        (Item::Seeds, 64),
        (Item::ChaffedWheat, 64),
        (Item::Bean, 62),
    ] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
        let at = slot(&game, item);
        let expected = if item == Item::ChaffedWheat {
            "储粮柜可存种子和农产"
        } else {
            ""
        };
        action(
            &mut game,
            inventory(station, SlotAction::Quick(InventorySlot::Bag(at))),
            expected,
        );
        assert_eq!(reserve(&game), item == Item::Bean);
    }

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    assert_eq!(progress(&reopened), Some(cabinet));
    assert!(reserve(&reopened));
    let bin = reopened.survival().unwrap().output_bin(cabinet).unwrap();
    assert_eq!(bin.slots().len(), 18);
    let wheat = bin
        .slots()
        .iter()
        .position(|item| item.is_some_and(|stack| stack.item == Item::Wheat && stack.count == 2))
        .unwrap();
    action(
        &mut reopened,
        inventory(station, SlotAction::Quick(InventorySlot::Container(wheat))),
        "",
    );
    assert_eq!(count(&reopened, Item::Wheat), 2);
    assert_eq!(progress(&reopened), Some(cabinet));
}

#[test]
fn stone_axe_mines_a_natural_trunk_through_the_player_action_and_reopens_once() {
    use engine_core::content::{BIRCH_LEAVES, BIRCH_LOG, DIRT};

    let base = BlockPosition([7, 1, 6]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    for dy in 0..6 {
        let block = base.checked_offset([0, dy, 0]).unwrap();
        blocks[block.split().1.offset()] = BIRCH_LOG;
    }
    let foliage = base.checked_offset([0, 6, 0]).unwrap();
    blocks[foliage.split().1.offset()] = BIRCH_LEAVES;
    fixture.sections.insert(base.split().0, blocks);
    fixture.player.feet = [7.5, 1.0, 9.5];
    let mut game = Game::restore(fixture).unwrap();
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::StoneAxe,
            count: 1,
        })],
    );
    aim_at(&mut game, base.0);
    let axe = slot(&game, Item::StoneAxe);
    let mode = game.survival().unwrap();
    assert_eq!(
        mode.mining_duration(game.world(), base, BIRCH_LOG, axe),
        Ok(90)
    );
    action(&mut game, SurvivalAction::Mine(axe), "Tree felled");
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    let survival = reopened.survival().unwrap();
    assert_eq!(
        survival
            .drops()
            .iter()
            .filter(|drop| drop.stack.item == Item::BirchLog)
            .map(|drop| u32::from(drop.stack.count))
            .sum::<u32>(),
        6
    );
    let cutting: Vec<_> = survival
        .drops()
        .iter()
        .filter(|drop| drop.stack.item == Item::TreeCutting)
        .map(|drop| drop.stack)
        .collect();
    assert_eq!(
        cutting,
        [engine_core::content::Stack::tree_cutting(
            engine_core::content::WoodSpecies::Birch,
            1
        )]
    );
    for dy in 0..6 {
        assert_eq!(
            reopened
                .world()
                .block(base.checked_offset([0, dy, 0]).unwrap()),
            Some(AIR)
        );
    }
    assert_eq!(
        survival.inventory().slots()[axe]
            .unwrap()
            .remaining_durability(),
        Some(Item::StoneAxe.durability().unwrap() - 6)
    );
}

#[test]
fn start_handbook_reading_persists_and_is_independent_of_milestones() {
    use engine_core::IntroTopic;

    let file = Scratch::new();
    let mut game = Game::stone_age_world(1122);
    for topic in [IntroTopic::Basics, IntroTopic::Wet, IntroTopic::Wet] {
        action(&mut game, SurvivalAction::ReadIntro(topic), "");
    }
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let loaded = store.load().unwrap().unwrap();
    let progress = loaded.survival().unwrap().stone_age_progress().unwrap();
    let read: Vec<_> = IntroTopic::ALL
        .into_iter()
        .filter(|&topic| progress.intro_read(topic))
        .collect();
    assert_eq!(read, [IntroTopic::Basics, IntroTopic::Wet]);
    assert!(!progress.complete());
}

#[test]
fn status_preview_is_timed_and_resumes_from_sqlite() {
    use engine_core::{ActiveStatus, StatusKind};

    fn preview(game: &Game) -> Vec<ActiveStatus> {
        game.survival()
            .unwrap()
            .active_statuses(game.tick())
            .collect()
    }
    let command = |ticks| Action::Control(ControlAction::SetStatusPreview(ticks));
    let mut game = Game::runtime_lab();
    assert!(preview(&game).is_empty());
    let step = game.step(Motion::default(), &[command(10)]);
    assert!(matches!(
        step.outcomes.as_slice(),
        [Outcome::Control(Ok(_))]
    ));
    assert_eq!(
        preview(&game),
        [ActiveStatus {
            kind: StatusKind::Preview,
            remaining_ticks: Some(10)
        }]
    );
    game.step(Motion::default(), &[command(3)]);
    assert_eq!(preview(&game).len(), 1);
    assert_eq!(preview(&game)[0].remaining_ticks, Some(3));

    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut restored = store.load().unwrap().unwrap();
    assert_eq!(restored.snapshot(), game.snapshot());
    for ticks in [2, 1] {
        restored.step(Motion::default(), &[]);
        assert_eq!(preview(&restored)[0].remaining_ticks, Some(ticks));
    }
    restored.step(Motion::default(), &[]);
    assert!(preview(&restored).is_empty());
    restored.step(Motion::default(), &[command(8)]);
    restored.step(Motion::default(), &[command(0)]);
    assert!(preview(&restored).is_empty());
}

#[test]
fn finite_water_reaches_farmland_across_sections_and_drying_resumes_after_drain() {
    use engine_core::{
        FiniteWaterSnapshot, SectionPosition, WORLD_DAY_TICKS, content::farmland_moisture,
    };
    let water = BlockPosition([16, 1, 6]);
    let adjacent = BlockPosition([15, 1, 6]);
    let diagonal_four = BlockPosition([12, 1, 10]);
    let fifth = BlockPosition([11, 1, 6]);
    let above = BlockPosition([16, 2, 9]);
    let mut fixture = Game::survival_world(1122).snapshot();
    fixture.survival = Some(engine_core::Survival::new(1122));
    fixture.sections = (0..=1)
        .map(|x| {
            (
                SectionPosition::new([x, 0, 0]).unwrap(),
                vec![AIR; SECTION_BLOCKS],
            )
        })
        .collect();
    fixture.player.feet = [4.5, 1.0, 4.5];
    fixture.finite_water = Some(FiniteWaterSnapshot::default());
    let put = |fixture: &mut engine_core::GameSnapshot, position: BlockPosition, state| {
        let (section, index) = position.split();
        fixture.sections.get_mut(&section).unwrap()[index.offset()] = state;
    };
    for x in 0..32 {
        for z in 0..16 {
            put(&mut fixture, BlockPosition([x, 0, z]), STONE);
        }
    }
    for position in [
        BlockPosition([16, 1, 5]),
        BlockPosition([16, 1, 7]),
        BlockPosition([17, 1, 6]),
        BlockPosition([16, 1, 9]),
    ] {
        put(&mut fixture, position, STONE);
    }
    for position in [adjacent, diagonal_four, fifth, above] {
        put(&mut fixture, position, FARMLAND);
    }
    let mut game = Game::restore(fixture).unwrap();
    let feed = |units| {
        Action::Control(ControlAction::SetWaterFeed {
            position: water,
            units,
        })
    };
    let outlet = |open| {
        Action::Control(ControlAction::SetWaterOutlet {
            position: water,
            open,
        })
    };
    let moisture = |game: &Game, position| {
        farmland_moisture(game.world().terrain_block(position).unwrap()).unwrap()
    };
    game.step(Motion::default(), &[]);
    assert_eq!(moisture(&game, adjacent), 0);
    assert_eq!(moisture(&game, diagonal_four), 0);
    let step = game.step(Motion::default(), &[feed(1)]);
    assert_eq!(step.water_presence_changed, [water]);
    assert_eq!(moisture(&game, adjacent), 0);
    assert_eq!(moisture(&game, diagonal_four), 0);
    game.step(Motion::default(), &[feed(0)]);
    advance(&mut game, 100);
    assert_eq!(moisture(&game, adjacent), 1);
    assert_eq!(moisture(&game, diagonal_four), 0);
    advance(&mut game, 120);
    let file_during_rise = Scratch::new();
    let mut persisted = WorldStore::open(&file_during_rise.0).unwrap();
    persisted.save(&game).unwrap();
    game = persisted.load().unwrap().unwrap();
    advance(&mut game, 179);
    assert_eq!(moisture(&game, adjacent), 4);
    assert_eq!(moisture(&game, diagonal_four), 1);
    advance(&mut game, 2_400);
    assert_eq!(moisture(&game, adjacent), 4);
    assert_eq!(moisture(&game, diagonal_four), 1);
    assert_eq!(moisture(&game, fifth), 0);
    assert_eq!(moisture(&game, above), 0);
    assert_eq!(game.world().terrain_block(water), Some(AIR));
    let dose = u64::from(engine_core::WATER_UNITS_PER_DOSE);
    assert_eq!(game.world().finite_water().unwrap().balance().stored, dose);

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut restored = store.load().unwrap().unwrap();
    assert_eq!(restored.snapshot(), game.snapshot());
    let drain = restored.step(Motion::default(), &[outlet(true)]);
    assert_eq!(drain.water_presence_changed, [water]);
    assert_eq!(restored.world().water_presence(water), Some(false));
    assert_eq!(
        restored.world().finite_water().unwrap().balance().collected,
        dose
    );
    assert_eq!(moisture(&restored, adjacent), 4);
    for _ in 0..WORLD_DAY_TICKS / 24 {
        restored.step(Motion::default(), &[]);
    }
    assert_eq!(moisture(&restored, adjacent), 3);
    assert_eq!(moisture(&restored, diagonal_four), 1);
    advance(&mut restored, 800);
    assert_eq!(moisture(&restored, adjacent), 3);
    assert_eq!(moisture(&restored, diagonal_four), 0);
    let wet = restored.step(Motion::default(), &[outlet(false), feed(1)]);
    assert_eq!(wet.water_presence_changed, [water]);
    assert_eq!(moisture(&restored, adjacent), 3);
    assert_eq!(moisture(&restored, diagonal_four), 0);
    restored.step(Motion::default(), &[feed(0)]);
    advance(&mut restored, 400);
    assert_eq!(moisture(&restored, adjacent), 4);
    assert_eq!(moisture(&restored, diagonal_four), 1);
}

#[test]
fn discarded_thin_water_only_wets_farmland_if_two_inputs_reach_the_threshold() {
    use engine_core::{
        FiniteWaterSnapshot, MIN_FLOWING_WATER, SectionPosition, content::farmland_moisture,
    };

    let soil = BlockPosition([11, 1, 6]);
    let fringe = BlockPosition([15, 1, 10]);
    let first = BlockPosition([15, 1, 11]);
    let second = BlockPosition([16, 1, 10]);
    let channel = [fringe, first, second];
    let check = |join: bool| {
        let mut fixture = Game::survival_world(1122).snapshot();
        fixture.survival = Some(engine_core::Survival::new(1122));
        fixture.sections = (0..=1)
            .map(|x| {
                (
                    SectionPosition::new([x, 0, 0]).unwrap(),
                    vec![AIR; SECTION_BLOCKS],
                )
            })
            .collect();
        fixture.player.feet = [4.5, 1.0, 4.5];
        let mut put = |position: BlockPosition, state| {
            let (section, index) = position.split();
            fixture.sections.get_mut(&section).unwrap()[index.offset()] = state;
        };
        for x in 0..32 {
            for z in 0..16 {
                put(BlockPosition([x, 0, z]), STONE);
            }
        }
        for position in channel {
            for offset in [[-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1]] {
                let side = position.checked_offset(offset).unwrap();
                if !channel.contains(&side) && side != BlockPosition([17, 1, 10]) {
                    put(side, STONE);
                }
            }
        }
        put(soil, FARMLAND);
        let mut volumes = vec![(first, MIN_FLOWING_WATER)];
        if join {
            volumes.push((second, MIN_FLOWING_WATER + MIN_FLOWING_WATER / 2));
        }
        fixture.finite_water = Some(FiniteWaterSnapshot {
            supplied: volumes.iter().map(|(_, units)| u64::from(*units)).sum(),
            volumes,
            ..FiniteWaterSnapshot::default()
        });
        let mut game = Game::restore(fixture).unwrap();
        let step = game.step(Motion::default(), &[]);
        assert_eq!(game.world().terrain_block(fringe), Some(AIR));
        assert_eq!(step.water_presence_changed.contains(&fringe), join);
        assert_eq!(game.world().water_presence(fringe), Some(join));
        assert_eq!(
            farmland_moisture(game.world().terrain_block(soil).unwrap()),
            Some(0)
        );
        assert_eq!(
            game.world().finite_water().unwrap().balance().thin_cutoff,
            0
        );
        if !join {
            let file = Scratch::new();
            let mut store = WorldStore::open(&file.0).unwrap();
            store.save(&game).unwrap();
            let mut reopened = store.load().unwrap().unwrap();
            for _ in 0..48 {
                let step = reopened.step(Motion::default(), &[]);
                assert!(!step.water_presence_changed.contains(&fringe));
                if reopened.world().finite_water().unwrap().balance().stored == 0 {
                    break;
                }
            }
            assert_eq!(
                reopened
                    .world()
                    .finite_water()
                    .unwrap()
                    .balance()
                    .thin_cutoff,
                u64::from(MIN_FLOWING_WATER)
            );
            assert_eq!(
                farmland_moisture(reopened.world().terrain_block(soil).unwrap()),
                Some(0)
            );
        }
    };
    check(false);
    check(true);
}
#[test]
fn finite_lava_cooling_notifies_farmland_after_a_water_cell_is_replaced() {
    use engine_core::{
        FiniteWaterSnapshot, MIN_COOLING_LAVA, SectionPosition, SoundCue, WORLD_DAY_TICKS,
        content::{COBBLESTONE, farmland_moisture},
    };
    let water = BlockPosition([10, 1, 9]);
    let lava = BlockPosition([10, 2, 9]);
    let soil = BlockPosition([11, 1, 9]);
    let mut fixture = Game::survival_world(1122).snapshot();
    fixture.survival = Some(engine_core::Survival::new(1122));
    fixture.sections = [(
        SectionPosition::new([0, 0, 0]).unwrap(),
        vec![AIR; SECTION_BLOCKS],
    )]
    .into_iter()
    .collect();
    fixture.player.feet = [4.5, 1.0, 4.5];
    fixture.finite_water = Some(FiniteWaterSnapshot::default());
    let mut put = |position: BlockPosition, state| {
        let (section, index) = position.split();
        fixture.sections.get_mut(&section).unwrap()[index.offset()] = state;
    };
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), STONE);
        }
    }
    for at in [
        BlockPosition([9, 1, 9]),
        BlockPosition([10, 1, 8]),
        BlockPosition([10, 1, 10]),
    ] {
        put(at, STONE);
    }
    put(soil, FARMLAND);
    let mut game = Game::restore(fixture).unwrap();
    let feed = |units| {
        Action::Control(ControlAction::SetWaterFeed {
            position: water,
            units,
        })
    };
    let moisture = |game: &Game| farmland_moisture(game.world().terrain_block(soil).unwrap());
    assert_eq!(
        game.step(Motion::default(), &[feed(1)])
            .water_presence_changed,
        [water]
    );
    assert_eq!(moisture(&game), Some(0));
    game.step(Motion::default(), &[feed(0)]);
    advance(&mut game, 700);
    assert_eq!(moisture(&game), Some(4));
    let pour = Action::Control(ControlAction::PourFiniteLava {
        position: lava,
        units: MIN_COOLING_LAVA,
    });
    let poured = game.step(Motion::default(), &[pour]);
    assert!(matches!(
        poured.outcomes.as_slice(),
        [Outcome::Control(Ok(_))]
    ));
    let reaction = if poured.fluids.rock == 1 {
        poured
    } else {
        (0..32)
            .find_map(|_| {
                let step = game.step(Motion::default(), &[]);
                (step.fluids.rock == 1).then_some(step)
            })
            .unwrap()
    };
    assert_eq!(reaction.water_presence_changed, [water]);
    assert!(
        reaction
            .sounds
            .iter()
            .any(|sound| sound.position == water && sound.cue == SoundCue::Fizz)
    );
    assert_eq!(game.world().terrain_block(water), Some(COBBLESTONE));
    assert_eq!(game.world().water_presence(water), Some(false));
    for _ in 0..WORLD_DAY_TICKS / 24 {
        game.step(Motion::default(), &[]);
    }
    assert_eq!(moisture(&game), Some(3));
}

#[test]
fn planted_tree_resumes_growth_after_sqlite_and_waits_for_clearance() {
    use engine_core::{
        WORLD_DAY_TICKS,
        content::{SPRUCE_LEAVES, SPRUCE_LOG, SPRUCE_SAPLING},
    };

    let root = BlockPosition([11, 1, 7]);
    let ground = BlockPosition([11, 0, 7]);
    let obstruction = BlockPosition([11, 4, 7]);
    let mut snapshot = Game::runtime_lab().snapshot();
    snapshot.player.feet = [11.5, 1.0, 10.5];
    snapshot.player.pitch = -0.51;
    let mut game = Game::restore(snapshot).unwrap();
    let edit = |position, state| {
        Action::Control(ControlAction::EditTerrain(TerrainEdit::Set(BlockEdit {
            position,
            state,
        })))
    };
    game.step(Motion::default(), &[edit(ground, GRASS)]);
    assert_eq!(game.aim().map(|hit| hit.block), Some(ground));
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::SpruceSapling,
            count: 1,
        })],
    );
    let slot = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item == Item::SpruceSapling))
        .unwrap();
    let planted_at = game.tick();
    let ready_at = planted_at + 2 * WORLD_DAY_TICKS;
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Place(slot))],
    );
    assert_eq!(game.world().block(root), Some(SPRUCE_SAPLING));
    while game.tick() < planted_at + WORLD_DAY_TICKS {
        game.step(Motion::default(), &[]);
    }

    let path = Scratch::new();
    let mut store = WorldStore::open(&path.0).unwrap();
    store.save(&game).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    while reopened.tick() < ready_at {
        reopened.step(Motion::default(), &[]);
    }
    assert_eq!(reopened.world().block(root), Some(SPRUCE_SAPLING));
    reopened.step(Motion::default(), &[edit(obstruction, STONE)]);
    for _ in 0..20 {
        reopened.step(Motion::default(), &[]);
    }
    assert_eq!(reopened.world().block(root), Some(SPRUCE_SAPLING));
    assert_eq!(reopened.world().block(obstruction), Some(STONE));
    reopened.step(Motion::default(), &[edit(obstruction, AIR)]);
    for _ in 0..20 {
        reopened.step(Motion::default(), &[]);
    }
    assert_eq!(reopened.world().block(root), Some(SPRUCE_LOG));
    assert!(reopened.world().section_positions().any(|page| {
        reopened
            .world()
            .section_states(page)
            .unwrap()
            .any(|state| state == SPRUCE_LEAVES)
    }));
    store.save(&reopened).unwrap();
    assert_eq!(
        store.load().unwrap().unwrap().snapshot(),
        reopened.snapshot()
    );
}

#[test]
fn legacy_sqlite_sapling_age_restores_the_elapsed_time() {
    use engine_core::content::SPRUCE_SAPLING;

    let root = BlockPosition([11, 1, 7]);
    let ground = BlockPosition([11, 0, 7]);
    let mut snapshot = Game::runtime_lab().snapshot();
    snapshot.tick = 750;
    for (position, state) in [(root, SPRUCE_SAPLING), (ground, GRASS)] {
        let (page, cell) = position.split();
        snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = state;
    }
    let path = Scratch::new();
    let game = Game::restore(snapshot).unwrap();
    WorldStore::open(&path.0).unwrap().save(&game).unwrap();
    {
        let db = rusqlite::Connection::open(&path.0).unwrap();
        db.execute(
            r#"UPDATE world SET metadata = json_set(metadata, '$.survival.saplings[0]',
              json('{"position":[11,1,7],"age":600}'))"#,
            [],
        )
        .unwrap();
    }

    let mut store = WorldStore::open(&path.0).unwrap();
    let restored = store.load().unwrap().unwrap();
    assert_eq!(restored.world().block(root), Some(SPRUCE_SAPLING));
    store.save(&restored).unwrap();
    drop(store);
    let db = rusqlite::Connection::open(&path.0).unwrap();
    let planted_at: i64 = db
        .query_row(
            "SELECT json_extract(metadata, '$.survival.saplings[0].planted_at') FROM world",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(planted_at, 170);
}

#[test]
fn catalog_cheats_default_to_off_and_remain_specific_to_each_world() {
    let first = Scratch::new();
    let second = Scratch::new();
    let mut game = Game::survival_world(1122);
    assert!(!game.survival().unwrap().catalog_cheats_enabled());
    WorldStore::open(&second.0).unwrap().save(&game).unwrap();

    game.set_catalog_cheats_enabled(true);
    WorldStore::open(&first.0).unwrap().save(&game).unwrap();
    let mut first_store = WorldStore::open(&first.0).unwrap();
    let mut restored = first_store.load().unwrap().unwrap();
    assert!(restored.survival().unwrap().catalog_cheats_enabled());

    let other = WorldStore::open(&second.0)
        .unwrap()
        .load()
        .unwrap()
        .unwrap();
    assert!(!other.survival().unwrap().catalog_cheats_enabled());

    restored.set_catalog_cheats_enabled(false);
    first_store.save(&restored).unwrap();
    drop(first_store);
    let restored = WorldStore::open(&first.0).unwrap().load().unwrap().unwrap();
    assert!(!restored.survival().unwrap().catalog_cheats_enabled());
}

#[test]
fn cheating_passes_handbook_tasks_only_when_enabled_and_persists_without_real_milestones() {
    use engine_core::{FarmingTask, HandbookTask, StoneAgeTask};

    let path = Scratch::new();
    let mut store = WorldStore::open(&path.0).unwrap();
    let mut game = Game::stone_age_world(1122);
    let stone = |task| SurvivalAction::PassHandbookTask(HandbookTask::Stone(task));
    let farm = |task| SurvivalAction::PassHandbookTask(HandbookTask::Farming(task));

    action(&mut game, stone(StoneAgeTask::Tool), "需要开启作弊模式");
    assert!(
        !game
            .survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .achieved(StoneAgeTask::Tool)
    );
    game.set_catalog_cheats_enabled(true);
    action(&mut game, farm(FarmingTask::Bench), "当前任务未开放");
    for task in StoneAgeTask::T0_GRADUATION {
        action(&mut game, stone(task), "已通过任务");
    }
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .complete()
    );
    for task in FarmingTask::GRADUATION {
        action(&mut game, farm(task), "已通过任务");
    }
    game.set_catalog_cheats_enabled(false);
    store.save(&game).unwrap();
    let game = store.load().unwrap().unwrap();
    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    assert!(progress.farming_complete());
    assert!(progress.first_fired_kiln.is_none());
    assert_eq!(count(&game, Item::CeramicJar), 0);
}

#[test]
fn catalog_grant_keeps_exact_durability_after_reopen_and_rejects_partial_deposits() {
    let path = Scratch::new();
    let mut store = WorldStore::open(&path.0).unwrap();
    let mut game = Game::survival_world(1122);
    let grant = |item, count, remaining_durability| {
        Action::Control(ControlAction::GiveCatalogItem {
            item,
            count,
            remaining_durability,
        })
    };
    let actions = [
        grant(Item::StonePick, 1, Some(7)),
        grant(Item::StonePick, 1, Some(0)),
        grant(Item::StonePick, 1, Some(132)),
        grant(Item::Paper, 1, Some(7)),
    ];
    let outcomes = game.step(Motion::default(), &actions).outcomes;
    assert!(matches!(outcomes[0], Outcome::Control(Ok(_))));
    assert!(
        outcomes[1..]
            .iter()
            .all(|o| matches!(o, Outcome::Control(Err("Invalid remaining durability"))))
    );
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    let bag = game.survival().unwrap().inventory();
    assert_eq!(bag.count(Item::StonePick), 1);
    assert_eq!(bag.slots()[0].unwrap().remaining_durability(), Some(7));
    assert_eq!(bag.count(Item::Paper), 0);

    aim_at(&mut game, [3, 6, -2]);
    action(
        &mut game,
        SurvivalAction::Mine(0),
        "Block mined - move close to pick up",
    );
    let bag = game.survival().unwrap().inventory();
    assert_eq!(bag.slots()[0].unwrap().remaining_durability(), Some(6));
    let free = bag.slots().iter().filter(|slot| slot.is_none()).count();
    let fill = vec![grant(Item::Stone, 64, None); free - 1];
    game.step(Motion::default(), &fill);
    let before = game.survival().unwrap().inventory().slots().to_vec();
    assert_eq!(before.iter().filter(|slot| slot.is_none()).count(), 1);
    let outcome = game
        .step(Motion::default(), &[grant(Item::StonePick, 2, Some(8))])
        .outcomes;
    assert_eq!(outcome, [Outcome::Control(Err("Inventory is full"))]);
    assert_eq!(game.survival().unwrap().inventory().slots(), before);
}

#[test]
fn saving_after_leaving_ice_keeps_the_same_braking_trajectory() {
    let path = Scratch::new();
    let mut snapshot = Game::runtime_lab().snapshot();
    snapshot.player.ice_inertia = true;
    snapshot.player.horizontal_motion = [0.16, 0.0];
    let mut active = Game::restore(snapshot).unwrap();
    let mut store = WorldStore::open(&path.0).unwrap();
    store.save(&active).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    let initial_x = active.player().feet[0];
    for _ in 0..12 {
        active.step(Motion::default(), &[]);
        reopened.step(Motion::default(), &[]);
        assert_eq!(active.snapshot(), reopened.snapshot());
    }
    assert!(active.player().feet[0] > initial_x + 0.2);
    assert!(!active.player().ice_inertia);
}

#[test]
fn saved_swimming_pose_round_trips_and_legacy_water_items_return_iron() {
    let path = Scratch::new();
    let mut snapshot = Game::runtime_lab().snapshot();
    let feet = BlockPosition(snapshot.player.feet.map(|axis| axis.floor() as i32));
    let (page, cell) = feet.split();
    snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = engine_core::content::SPRING;
    snapshot.player.swimming = true;
    let game = Game::restore(snapshot).unwrap();
    {
        let mut store = WorldStore::open(&path.0).unwrap();
        store.save(&game).unwrap();
        assert_eq!(store.load().unwrap().unwrap().player(), game.player());
    }

    let db = rusqlite::Connection::open(&path.0).unwrap();
    db.execute(
        r#"UPDATE world SET metadata = json_set(json_remove(metadata, '$.swimming'),
          '$.survival.inventory.slots[8]', json('{"item":"spring","count":2}'))"#,
        [],
    )
    .unwrap();
    drop(db);
    let restored = WorldStore::open(&path.0).unwrap().load().unwrap().unwrap();
    assert!(!restored.player().swimming);
    assert_eq!(
        restored.survival().unwrap().inventory().count(Item::Iron),
        2
    );
    assert_eq!(
        restored.world().block(feet),
        Some(engine_core::content::SPRING)
    );
}

#[test]
fn geology_generator_and_terrain_edits_survive_sqlite() {
    let mut game = Game::geology_world(1122);
    let before = game.snapshot();
    let ore = game.locate_iron().unwrap().unwrap();
    let (position, index) = ore.split();
    let preview = game.terrain_preview().unwrap().section(position).unwrap();
    assert_eq!(preview.get(index), IRON_ORE);
    assert_eq!(game.snapshot(), before);

    let adjacent_stone = game
        .world()
        .section_positions()
        .find_map(|section| {
            let index = game
                .world()
                .section_states(section)
                .unwrap()
                .position(|block| block == STONE)?;
            let index = SectionIndex::all().nth(index)?;
            section.origin().checked_offset(index.coordinates())
        })
        .unwrap();
    let edit = Action::Control(ControlAction::EditTerrain(TerrainEdit::Set(BlockEdit {
        position: adjacent_stone,
        state: AIR,
    })));
    assert!(matches!(
        game.step(Motion::default(), &[edit]).outcomes.as_slice(),
        [Outcome::Control(Ok(_))]
    ));
    let file = Scratch::new();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let reopen = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert!(reopen.is_geology());
    assert_eq!(reopen.world().block(adjacent_stone), Some(AIR));
    assert_eq!(reopen.locate_iron().unwrap(), Some(ore));
    assert_eq!(reopen.snapshot(), game.snapshot());
}

#[test]
fn seed_bag_recipe_and_contents_follow_the_carried_item_across_sqlite_saves() {
    use InventorySlot::{Bag, Container, Result};

    let mut game = Game::stone_age_world(1122);
    for (item, count) in [(Item::Leather, 2), (Item::GrassCord, 1), (Item::Seeds, 4)] {
        let result = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
        assert_eq!(result.outcomes, [Outcome::Control(Ok(item.label()))]);
    }

    let apply = |game: &mut Game, station, movement, expected| {
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: movement,
            },
            expected,
        );
    };
    let player = CraftingStation::Player;
    let recipe = engine_core::guide::entries(true, None)
        .into_iter()
        .filter(|entry| entry.gets(Item::SeedBag))
        .find_map(|entry| entry.transfer_for(player))
        .unwrap();
    apply(&mut game, player, SlotAction::FillRecipe(recipe), "");
    apply(
        &mut game,
        player,
        SlotAction::Quick(Result),
        "Workbench order started",
    );
    advance(&mut game, 40);
    apply(
        &mut game,
        player,
        SlotAction::Quick(Result),
        "Workbench output taken",
    );
    assert_eq!(count(&game, Item::Leather), 0);
    assert_eq!(count(&game, Item::SeedBag), 1);

    let open = |game: &mut Game, slot| {
        let step = game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenSeedBag(slot))],
        );
        let [Outcome::SeedBagOpened(id)] = step.outcomes.as_slice() else {
            panic!("opening the held seed bag returned {:?}", step.outcomes);
        };
        *id
    };
    let bag_index = slot(&game, Item::SeedBag);
    let id = open(&mut game, bag_index);
    let bag = CraftingStation::SeedBag(id);
    let seeds = slot(&game, Item::Seeds);
    apply(&mut game, bag, SlotAction::Quick(Bag(seeds)), "");
    assert_eq!(count(&game, Item::Seeds), 0);
    let food = slot(&game, Item::CompressedBiscuit);
    apply(
        &mut game,
        bag,
        SlotAction::Quick(Bag(food)),
        "种子袋只能装种子",
    );
    assert_eq!(count(&game, Item::CompressedBiscuit), 3);
    assert_eq!(
        game.survival()
            .unwrap()
            .pack_stack_at(bag, Container(0))
            .unwrap()
            .count,
        4
    );

    let mut older = game.snapshot();
    older.tick += engine_core::WORLD_DAY_TICKS * 10;
    let mut state = serde_json::to_value(older.survival.take().unwrap()).unwrap();
    let original = &mut state["seed_bags"]["contents"][id.get().to_string()][0];
    original["attributes"]["seed_expiry"] = serde_json::json!(engine_core::WORLD_DAY_TICKS * 8);
    let mut pedigree = serde_json::to_value(engine_core::SeedLine::standard(
        engine_core::CropKind::Wheat,
    ))
    .unwrap();
    pedigree["selection"] = serde_json::json!(2);
    pedigree["parents"] = serde_json::json!({"primary": 2, "secondary": 4});
    let line: engine_core::SeedLine = serde_json::from_value(pedigree.clone()).unwrap();
    original["attributes"]["seed_line"] = pedigree;
    older.survival = Some(serde_json::from_value(state).unwrap());
    game = Game::restore(older).unwrap();

    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut loaded = store.load().unwrap().unwrap();
    assert_eq!(loaded.snapshot(), game.snapshot());
    assert_eq!(open(&mut loaded, bag_index), id);
    apply(&mut loaded, bag, SlotAction::Quick(Container(0)), "");
    assert_eq!(count(&loaded, Item::Seeds), 4);
    assert_eq!(
        loaded.survival().unwrap().inventory().slots()[slot(&loaded, Item::Seeds)]
            .unwrap()
            .seed_line(),
        Some(line)
    );
    assert!(
        loaded
            .survival()
            .unwrap()
            .seed_bag_slots(id)
            .unwrap()
            .iter()
            .all(Option::is_none)
    );
}

#[test]
fn stone_age_world_keeps_its_player_recipes_and_reports_new_tasks_once() {
    use InventorySlot::{Bag, Grid, Result};
    let mut game = Game::stone_age_world(1122);
    assert!(game.is_stone_age());
    assert_eq!(count(&game, Item::CompressedBiscuit), 3);
    assert_eq!(
        count(&Game::geology_world(1122), Item::CompressedBiscuit),
        0
    );
    let give_fiber = Action::Control(ControlAction::GiveDirectItem {
        item: Item::GrassFiber,
        count: 2,
    });
    game.step(Motion::default(), &[give_fiber]);
    let fiber = slot(&game, Item::GrassFiber);
    let apply = |game: &mut Game, action| {
        let step = game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Inventory {
                station: CraftingStation::Player,
                action,
            })],
        );
        assert!(matches!(
            step.outcomes.as_slice(),
            [Outcome::SurvivalMessage(
                "" | "Workbench order started" | "Workbench output taken"
            )]
        ));
        step.completed_tasks
    };
    apply(&mut game, SlotAction::Click(Bag(fiber), false));
    apply(&mut game, SlotAction::Click(Grid(0), true));
    apply(&mut game, SlotAction::Click(Grid(3), true));
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    assert_eq!(reopened.snapshot(), game.snapshot());
    assert!(reopened.is_stone_age());
    apply(&mut reopened, SlotAction::Quick(Result));
    assert_eq!(count(&reopened, Item::GrassCord), 0);
    for _ in 0..60 {
        reopened.step(Motion::default(), &[]);
    }
    apply(&mut reopened, SlotAction::Quick(Result));
    assert_eq!(count(&reopened, Item::GrassCord), 1);
    assert_eq!(count(&reopened, Item::CompressedBiscuit), 3);

    for item in [Item::Pebble, Item::Stick] {
        reopened.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count: 1,
            })],
        );
    }
    for (item, cell) in [(Item::Pebble, 0), (Item::GrassCord, 1), (Item::Stick, 3)] {
        let from = slot(&reopened, item);
        apply(&mut reopened, SlotAction::Click(Bag(from), false));
        apply(&mut reopened, SlotAction::Click(Grid(cell), false));
    }
    apply(&mut reopened, SlotAction::Quick(Result));
    for _ in 0..60 {
        reopened.step(Motion::default(), &[]);
    }
    let food = slot(&reopened, Item::CompressedBiscuit);
    apply(&mut reopened, SlotAction::Click(Bag(food), false));
    action(
        &mut reopened,
        SurvivalAction::Inventory {
            station: CraftingStation::Player,
            action: SlotAction::Click(Result, false),
        },
        "Cursor cannot hold the result",
    );
    assert!(
        reopened
            .survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_tool
            .is_none()
    );
    assert!(apply(&mut reopened, SlotAction::Click(Bag(food), false)).is_empty());
    assert_eq!(
        apply(&mut reopened, SlotAction::Quick(Result)),
        [engine_core::StoneAgeTask::Tool]
    );
    assert!(
        reopened
            .step(Motion::default(), &[])
            .completed_tasks
            .is_empty()
    );
    assert_eq!(count(&reopened, Item::CrudeStoneTool), 1);
    store.save(&reopened).unwrap();
    let mut loaded = store.load().unwrap().unwrap();
    assert!(
        loaded
            .survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_tool
            .is_some()
    );
    assert!(
        loaded
            .step(Motion::default(), &[])
            .completed_tasks
            .is_empty()
    );
}

#[test]
fn bench_delivers_bark_and_reopens_inputs_while_finished_output_waits() {
    use InventorySlot::{Bag, Grid, Result};
    use engine_core::content::CRAFTING_TABLE;

    let table = BlockPosition([5, 1, 8]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [5.5, 1.0, 5.5];
    fixture.player.yaw = std::f32::consts::PI;
    fixture.player.pitch = -0.35;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    blocks[..256].fill(GRASS);
    blocks[table.split().1.offset()] = CRAFTING_TABLE;
    fixture.sections.insert(table.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [(Item::Log, 3), (Item::StoneAxe, 1)] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    let apply = |game: &mut Game, slot, expected| {
        action(
            game,
            SurvivalAction::Inventory {
                station: CraftingStation::Table(table),
                action: slot,
            },
            expected,
        );
    };
    for (item, grid) in [(Item::Log, 0), (Item::StoneAxe, 1)] {
        let index = slot(&game, item);
        apply(&mut game, SlotAction::Click(Bag(index), false), "");
        apply(&mut game, SlotAction::Click(Grid(grid), false), "");
    }
    apply(
        &mut game,
        SlotAction::Click(Result, false),
        "Workbench order started",
    );
    for _ in 0..40 {
        game.step(Motion::default(), &[]);
    }
    assert_eq!(count(&game, Item::Bark), 1);
    assert_eq!(count(&game, Item::StrippedLog), 0);
    let work = game.survival().unwrap().workbench(table).unwrap();
    assert_eq!(work.remaining, 0);
    assert_eq!(work.output.unwrap().count, 1);

    apply(&mut game, SlotAction::Quick(Grid(0)), "");
    apply(&mut game, SlotAction::Quick(Grid(1)), "");
    assert_eq!(count(&game, Item::Log), 2);
    let axe = slot(&game, Item::StoneAxe);
    apply(&mut game, SlotAction::Click(Bag(axe), false), "");
    apply(&mut game, SlotAction::Click(Grid(1), false), "");

    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    let tool = game.survival().unwrap().workbench(table).unwrap().grid()[1].unwrap();
    assert_eq!(
        tool.remaining_durability(),
        Item::StoneAxe.durability().map(|uses| uses - 1)
    );
    apply(
        &mut game,
        SlotAction::Quick(Result),
        "Workbench output taken",
    );
    assert_eq!(count(&game, Item::StrippedLog), 1);
    assert_eq!(count(&game, Item::Bark), 1);
}

#[test]
fn stone_age_bench_resumes_a_batch_and_stops_when_the_tray_is_full() {
    use InventorySlot::{Bag, Grid, Result};
    use engine_core::content::{BIRCH_PLANKS, CRAFTING_TABLE, WoodSpecies};

    let table = BlockPosition([5, 1, 8]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [5.5, 1.0, 5.5];
    fixture.player.yaw = std::f32::consts::PI;
    fixture.player.pitch = -0.35;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            let (_, index) = BlockPosition([x, 0, z]).split();
            blocks[index.offset()] = GRASS;
        }
    }
    let (section, index) = table.split();
    blocks[index.offset()] = CRAFTING_TABLE;
    fixture.sections.insert(section, blocks);
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [(Item::StrippedBirchLog, 18), (Item::CrudeStoneTool, 1)] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    let apply = |game: &mut Game, action| {
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Inventory {
                station: CraftingStation::Table(table),
                action,
            })],
        )
        .outcomes
    };
    for (item, index) in [(Item::StrippedBirchLog, 0), (Item::CrudeStoneTool, 1)] {
        let source = slot(&game, item);
        for cell in [Bag(source), Grid(index)] {
            let outcomes = apply(&mut game, SlotAction::Click(cell, false));
            assert_eq!(outcomes, [Outcome::SurvivalMessage("")]);
        }
    }
    assert_eq!(
        apply(&mut game, SlotAction::Quick(Result)),
        [Outcome::SurvivalMessage("Workbench order started")]
    );
    for _ in 0..19 {
        game.step(Motion::default(), &[]);
    }
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    let work = game.survival().unwrap().workbench(table).unwrap();
    assert_eq!(work.elapsed, 20);
    assert!(work.output.is_none());
    for _ in 0..700 {
        game.step(Motion::default(), &[]);
    }
    let work = game.survival().unwrap().workbench(table).unwrap();
    assert_eq!((work.completed, work.remaining, work.elapsed), (16, 2, 0));
    let lumber = work.output.unwrap();
    assert_eq!(lumber.count, 64);
    assert_eq!(lumber.wood_species(), Some(WoodSpecies::Birch));
    assert_eq!(lumber.block(), Some(BIRCH_PLANKS));
    assert_eq!(
        apply(&mut game, SlotAction::Quick(Result)),
        [Outcome::SurvivalMessage("Workbench output taken")]
    );
    for _ in 0..39 {
        game.step(Motion::default(), &[]);
    }
    assert_eq!(
        apply(&mut game, SlotAction::Click(Result, true)),
        [Outcome::SurvivalMessage("Workbench order cancelled")]
    );
    assert_eq!(count(&game, Item::StrippedBirchLog), 1);
    let tool =
        game.survival().unwrap().inventory().slots()[slot(&game, Item::CrudeStoneTool)].unwrap();
    assert_eq!(tool.remaining_durability(), Some(7));
    assert_eq!(
        apply(&mut game, SlotAction::Quick(Result)),
        [Outcome::SurvivalMessage("Workbench output taken")]
    );
    assert_eq!(count(&game, Item::Lumber), 68);
    assert!(game.survival().unwrap().workbench(table).is_none());

    let floor = [8, 0, 6];
    aim_at(&mut game, floor);
    assert_eq!(game.aim().unwrap().face, [0, 1, 0]);
    let picked = slot(&game, Item::Lumber);
    action(&mut game, SurvivalAction::Place(picked), "Block placed");
    assert_eq!(
        game.world().block(BlockPosition([8, 1, 6])),
        Some(BIRCH_PLANKS)
    );
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    gather(&mut game, [8, 1, 6], BIRCH_PLANKS, Item::Lumber, None);
    let bag = game.survival().unwrap().inventory();
    assert_eq!(bag.count(Item::Lumber), 68);
    assert!(
        bag.slots()
            .iter()
            .flatten()
            .filter(|stack| stack.item == Item::Lumber)
            .all(|stack| stack.wood_species() == Some(WoodSpecies::Birch))
    );

    let station = CraftingStation::Table(table);
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [5.5, 1.0, 5.5];
    snapshot.player.yaw = std::f32::consts::PI;
    snapshot.player.pitch = -0.35;
    snapshot.player.vertical_speed = 0.0;
    snapshot.player.horizontal_motion = [0.0; 2];
    let mut game = Game::restore(snapshot).unwrap();
    let make = |game: &mut Game, item, ticks| {
        let recipe = engine_core::guide::entries(true, None)
            .iter()
            .find_map(|entry| {
                entry
                    .gets(item)
                    .then(|| entry.transfer_for(station))
                    .flatten()
            })
            .unwrap();
        assert_eq!(
            apply(game, SlotAction::FillRecipe(recipe)),
            [Outcome::SurvivalMessage("")]
        );
        assert_eq!(
            apply(game, SlotAction::Click(Result, false)),
            [Outcome::SurvivalMessage("Workbench order started")]
        );
        for _ in 0..ticks {
            game.step(Motion::default(), &[]);
        }
        assert_eq!(
            apply(game, SlotAction::Quick(Result)),
            [Outcome::SurvivalMessage("Workbench output taken")]
        );
    };
    make(&mut game, Item::Stick, 40);
    let sticks = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .flatten()
        .find(|stack| stack.item == Item::Stick)
        .unwrap();
    assert_eq!(
        (sticks.count, sticks.wood_species()),
        (2, Some(WoodSpecies::Birch))
    );
    let retained = game
        .survival()
        .unwrap()
        .crafting()
        .grid()
        .iter()
        .flatten()
        .find(|stack| stack.item == Item::CrudeStoneTool)
        .unwrap();
    assert_eq!(retained.remaining_durability(), Some(6));
    assert_eq!(count(&game, Item::Lumber), 67);
    for item in [Item::Pebble, Item::GrassCord] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count: 1,
            })],
        );
    }
    make(&mut game, Item::CrudeStoneTool, 60);
    store.save(&game).unwrap();
    let game = store.load().unwrap().unwrap();
    let tool = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .flatten()
        .find(|stack| {
            stack.item == Item::CrudeStoneTool && stack.wood_species() == Some(WoodSpecies::Birch)
        })
        .unwrap();
    assert_eq!(tool.remaining_durability(), Some(22));
}

#[test]
fn stone_age_sieve_crafts_installs_resumes_and_uses_gravel_only_when_done() {
    use engine_core::content::{CRAFTING_TABLE, SIEVE, SIEVE_FRAME};

    let table_at = BlockPosition([3, 1, 4]);
    let floor = BlockPosition([6, 0, 4]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = GRASS;
        }
    }
    blocks[table_at.split().1.offset()] = CRAFTING_TABLE;
    fixture.sections.insert(table_at.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [
        (Item::Leather, 1),
        (Item::StoneKnife, 1),
        (Item::GrassCord, 1),
        (Item::Lumber, 3),
        (Item::Stick, 2),
        (Item::Gravel, 2),
        (Item::Sand, 1),
        (Item::CoarseDirt, 1),
        (Item::Clay, 1),
        (Item::SaltySand, 1),
    ] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    let look = |game: &mut Game, at: BlockPosition, y: f32| {
        let mut snapshot = game.snapshot();
        snapshot.player.feet = [at.0[0] as f32 + 0.5, 1.0, at.0[2] as f32 + 2.75];
        snapshot.player.vertical_speed = 0.0;
        snapshot.player.horizontal_motion = [0.0; 2];
        snapshot.player.yaw = 0.0;
        snapshot.player.pitch = (y - snapshot.player.eye()[1]).atan2(2.25);
        *game = Game::restore(snapshot).unwrap();
        assert_eq!(game.aim().unwrap().block, at);
    };
    look(&mut game, table_at, 1.5);
    let station = CraftingStation::Table(table_at);
    let guide = engine_core::guide::entries(true, None);
    let order = |game: &mut Game, item| {
        let recipe = guide
            .iter()
            .filter(|entry| entry.gets(item))
            .find_map(|entry| entry.transfer_for(station))
            .unwrap();
        let apply = |game: &mut Game, action, expected| {
            self::action(
                game,
                SurvivalAction::Inventory { station, action },
                expected,
            );
        };
        apply(game, SlotAction::FillRecipe(recipe), "");
        apply(
            game,
            SlotAction::Quick(InventorySlot::Result),
            "Workbench order started",
        );
        advance(game, 120);
        apply(
            game,
            SlotAction::Quick(InventorySlot::Result),
            "Workbench output taken",
        );
    };
    order(&mut game, Item::LeatherStrip);
    assert_eq!(count(&game, Item::LeatherStrip), 4);
    let knife = game
        .survival()
        .unwrap()
        .crafting()
        .grid()
        .iter()
        .flatten()
        .find(|stack| stack.item == Item::StoneKnife)
        .unwrap();
    assert_eq!(
        knife.remaining_durability(),
        Some(Item::StoneKnife.durability().unwrap() - 1)
    );
    order(&mut game, Item::LeatherMesh);
    order(&mut game, Item::SieveFrame);
    assert_eq!(count(&game, Item::LeatherStrip), 2);

    look(&mut game, floor, 0.95);
    let frame_slot = slot(&game, Item::SieveFrame);
    action(&mut game, SurvivalAction::Place(frame_slot), "Block placed");
    let sieve = BlockPosition([6, 1, 4]);
    assert_eq!(game.world().block(sieve), Some(SIEVE_FRAME));
    look(&mut game, sieve, 1.72);
    let mesh = slot(&game, Item::LeatherMesh);
    action(&mut game, SurvivalAction::Load(mesh), "筛网已装上");
    assert_eq!(game.world().block(sieve), Some(SIEVE));
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .achieved(engine_core::StoneAgeTask::SieveReady)
    );

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    look(&mut game, sieve, 1.72);
    for input in [Item::Sand, Item::CoarseDirt, Item::Clay, Item::SaltySand] {
        let input_slot = slot(&game, input);
        let held = Motion {
            held_slot: Some(input_slot),
            use_held: true,
            ..Motion::default()
        };
        game.step(held, &[Action::Survival(SurvivalAction::Load(input_slot))]);
        for _ in 0..30 {
            game.step(held, &[]);
        }
        assert_eq!(count(&game, input), 0);
    }
    assert_eq!(
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .filter(|drop| drop.stack.item == Item::SievedSand)
            .count(),
        2
    );
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .achieved(engine_core::StoneAgeTask::ScreenSand)
    );
    assert!(
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .any(|drop| drop.stack.item == Item::SievedClay)
    );
    assert_eq!(
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .filter(|drop| drop.stack.item == Item::CoarseSalt)
            .map(|drop| drop.stack.count)
            .sum::<u16>(),
        1
    );
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .achieved(engine_core::StoneAgeTask::ScreenClay)
    );
    let gravel = slot(&game, Item::Gravel);
    let held = Motion {
        held_slot: Some(gravel),
        use_held: true,
        ..Motion::default()
    };
    game.step(held, &[Action::Survival(SurvivalAction::Load(gravel))]);
    assert_eq!(
        game.survival().unwrap().active_screening(),
        Some((sieve, Item::Gravel))
    );
    for _ in 0..9 {
        game.step(held, &[]);
    }
    advance(&mut game, 1);
    assert_eq!(count(&game, Item::Gravel), 2);
    assert_eq!(game.survival().unwrap().active_screening(), None);
    game.step(held, &[Action::Survival(SurvivalAction::Load(gravel))]);
    for _ in 0..36 {
        game.step(held, &[]);
    }
    assert_eq!(count(&game, Item::Gravel), 1);
    assert!(
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .any(|drop| drop.stack.item == Item::Pebble)
    );
    for _ in 0..36 {
        game.step(held, &[]);
    }
    assert_eq!(count(&game, Item::Gravel), 0);
    assert_eq!(game.survival().unwrap().active_screening(), None);
    action(&mut game, SurvivalAction::Load(BAG_SIZE - 1), "筛网已取下");
    assert_eq!(game.world().block(sieve), Some(SIEVE_FRAME));
    assert_eq!(count(&game, Item::LeatherMesh), 1);

    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::Flint,
            count: 1,
        })],
    );
    collect_ground(&mut game, sieve.0, Item::Pebble, 0);
    collect_ground(&mut game, sieve.0, Item::SievedClay, 0);
    look(&mut game, table_at, 1.5);
    order(&mut game, Item::WetJar);
    assert_eq!(count(&game, Item::WetJar), 1);
    assert_eq!(count(&game, Item::SievedClay), 0);
    order(&mut game, Item::Igniter);
    assert_eq!(count(&game, Item::Igniter), 1);
    assert_eq!(count(&game, Item::Iron), 0);
    assert_eq!(Item::FireDrill.durability(), Some(8));
    for (item, count) in [(Item::Stick, 3), (Item::Bark, 1)] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    let camp_floor = BlockPosition([9, 0, 4]);
    look(&mut game, camp_floor, 0.95);
    let sticks = slot(&game, Item::Stick);
    action(&mut game, SurvivalAction::Place(sticks), "Block placed");
    let camp = BlockPosition([9, 1, 4]);
    look(&mut game, camp, 1.16);
    let bark = slot(&game, Item::Bark);
    let igniter = slot(&game, Item::Igniter);
    action(
        &mut game,
        SurvivalAction::Load(bark),
        "Campfire tinder added",
    );
    action(&mut game, SurvivalAction::Load(igniter), "Campfire lit");
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .achieved(engine_core::StoneAgeTask::Campfire)
    );
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::CookingRack,
            count: 1,
        })],
    );
    let rack = slot(&game, Item::CookingRack);
    action(
        &mut game,
        SurvivalAction::CampfireShortcut(rack),
        "Cooking rack mounted",
    );
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .achieved(engine_core::StoneAgeTask::CookingRack)
    );
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .achieved(engine_core::StoneAgeTask::FlintIgnition)
    );
    assert!(engine_core::content::lit_campfire(
        game.world().block(camp).unwrap()
    ));
    assert_eq!(
        game.survival().unwrap().inventory().slots()[igniter]
            .unwrap()
            .remaining_durability(),
        Some(63)
    );
}

#[test]
fn retired_farm_table_cannot_be_crafted_placed_or_used() {
    use engine_core::content::FARM_TABLE;

    let old_table = BlockPosition([3, 1, 4]);
    let floor = BlockPosition([6, 0, 4]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = GRASS;
        }
    }
    blocks[old_table.split().1.offset()] = FARM_TABLE;
    fixture.sections.insert(old_table.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    assert!(CraftingStation::bench(old_table, FARM_TABLE).is_none());
    assert!(
        !engine_core::guide::entries(true, None)
            .iter()
            .any(|recipe| recipe.gets(Item::FarmTable) || recipe.uses(Item::FarmTable))
    );
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::FarmTable,
            count: 1,
        })],
    );
    aim_at(&mut game, floor.0);
    let item_slot = slot(&game, Item::FarmTable);
    action(
        &mut game,
        SurvivalAction::Place(item_slot),
        "The old farm table cannot be placed",
    );
    assert_eq!(game.world().block(BlockPosition([6, 1, 4])), Some(AIR));
    assert_eq!(count(&game, Item::FarmTable), 1);

    aim_at(&mut game, old_table.0);
    action(
        &mut game,
        SurvivalAction::Inventory {
            station: CraftingStation::FarmTable(old_table),
            action: SlotAction::Quick(InventorySlot::Result),
        },
        "Workbench is outside reach",
    );
    action(
        &mut game,
        SurvivalAction::Mine(BAG_SIZE - 1),
        "Block mined - move close to pick up",
    );
    assert_eq!(game.world().block(old_table), Some(AIR));
}

#[test]
fn stone_age_selected_soybean_harvest_keeps_its_line_across_sqlite() {
    use engine_core::content::{RIPE_SOYBEAN, WILD_SOYBEAN};

    let soil = BlockPosition([9, 0, 4]);
    let crop = BlockPosition([9, 1, 4]);
    let wild = BlockPosition([4, 1, 5]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [5.5, 1.0, 5.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = GRASS;
        }
    }
    blocks[wild.split().1.offset()] = WILD_SOYBEAN;
    blocks[BlockPosition([10, 0, 4]).split().1.offset()] = engine_core::content::SPRING;
    fixture.sections.insert(crop.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::Hoe,
            count: 1,
        })],
    );

    let wait = |game: &mut Game, ticks| {
        for _ in 0..ticks {
            game.step(Motion::default(), &[]);
        }
    };
    let pose = |game: &mut Game, feet, yaw, pitch| {
        let mut snapshot = game.snapshot();
        snapshot.player.feet = feet;
        snapshot.player.vertical_speed = 0.0;
        snapshot.player.horizontal_motion = [0.0; 2];
        snapshot.player.yaw = yaw;
        snapshot.player.pitch = pitch;
        *game = Game::restore(snapshot).unwrap();
    };
    let pick_up = |game: &mut Game, at: BlockPosition| {
        let [x, _, z] = at.0;
        pose(game, [x as f32 + 0.5, 1.0, z as f32 + 0.5], 0.0, 0.0);
        wait(game, 35);
        let nearby = game
            .survival()
            .unwrap()
            .drops()
            .iter()
            .map(|drop| drop.center())
            .filter(|[dx, _, dz]| (dx - x as f32 - 0.5).hypot(dz - z as f32 - 0.5) < 4.0)
            .collect::<Vec<_>>();
        for [x, y, z] in nearby {
            pose(game, [x, y.floor().max(1.0), z], 0.0, 0.0);
            wait(game, 2);
        }
    };
    aim_at(&mut game, wild.0);
    action(
        &mut game,
        SurvivalAction::Mine(BAG_SIZE - 1),
        "Block mined - move close to pick up",
    );
    pick_up(&mut game, wild);
    let normal = game.survival().unwrap().inventory().slots()[slot(&game, Item::Soybean)]
        .unwrap()
        .soybean_line()
        .unwrap();
    aim_at(&mut game, soil.0);
    let hoe = slot(&game, Item::Hoe);
    action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    let first_seed = slot(&game, Item::Seeds);
    action(&mut game, SurvivalAction::Sow(first_seed), "Seeds planted");

    let mature = |game: &mut Game| {
        for _ in 0..engine_core::WORLD_DAY_TICKS {
            if game.world().block(crop) == Some(RIPE_SOYBEAN) {
                break;
            }
            wait(game, 1);
        }
        assert_eq!(game.world().block(crop), Some(RIPE_SOYBEAN));
        aim_at(game, crop.0);
    };
    mature(&mut game);
    action(
        &mut game,
        SurvivalAction::Load(hoe),
        "Selected seeds - move close to pick up",
    );
    pick_up(&mut game, crop);
    let selected = game.survival().unwrap().inventory().slots()[slot(&game, Item::Seeds)]
        .unwrap()
        .seed_line()
        .unwrap();
    assert_ne!(selected, normal);
    aim_at(&mut game, soil.0);
    let next_seed = slot(&game, Item::Seeds);
    action(&mut game, SurvivalAction::Sow(next_seed), "Seeds planted");
    mature(&mut game);
    action(
        &mut game,
        SurvivalAction::Mine(BAG_SIZE - 1),
        "Block mined - move close to pick up",
    );
    pick_up(&mut game, crop);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let restored = store.load().unwrap().unwrap();
    assert_eq!(restored.snapshot(), game.snapshot());
    let survival = restored.survival().unwrap();
    let harvested = survival.inventory().slots().iter().flatten();
    assert!(
        harvested
            .clone()
            .any(|stack| stack.soybean_line() == Some(selected))
    );
    assert!(
        harvested
            .clone()
            .any(|stack| stack.soybean_line() == Some(normal))
    );
    let selected_units = survival.observed_line(selected).unwrap().largest_yield;
    assert!((2..=4).contains(&selected_units));
    assert_eq!(count(&restored, Item::Soybean), 1 + selected_units);
    assert_eq!(
        survival.stone_age_progress().unwrap().first_sown,
        Some(crop)
    );
    assert_eq!(survival.observed_line(selected).unwrap().harvests, 1);
}

#[test]
fn stone_age_clay_blank_keeps_drying_progress_when_moved_and_reopened() {
    use engine_core::content::{DRY_JAR_BLOCK, WET_JAR_BLOCK};

    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [5.5, 1.0, 5.5];
    fixture.player.yaw = std::f32::consts::PI;
    fixture.player.pitch = -0.7;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = GRASS;
        }
    }
    fixture
        .sections
        .insert(BlockPosition([0, 0, 0]).split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::WetJar,
            count: 1,
        })],
    );
    let place = |game: &mut Game| {
        let at = game.aim().unwrap().block.checked_offset([0, 1, 0]).unwrap();
        let slot = slot(game, Item::WetJar);
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Place(slot))],
        );
        assert_eq!(game.world().block(at), Some(WET_JAR_BLOCK));
        at
    };
    let at = place(&mut game);
    let progress = |g: &Game| g.survival().unwrap().drying_ware_progress(at);
    for _ in 0..600 {
        game.step(Motion::default(), &[]);
    }
    let before = progress(&game).unwrap();
    assert!(before > 0.2 && before < 0.3);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(progress(&game), Some(before));

    let mut fixture = game.snapshot();
    fixture.player.feet[2] = at.0[2] as f32 - 1.5;
    fixture.player.pitch = -0.60;
    game = Game::restore(fixture).unwrap();
    assert_eq!(game.aim().map(|hit| hit.block), Some(at));
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Mine(8))],
    );
    assert_eq!(game.world().block(at), Some(AIR));
    let carried = game
        .survival()
        .unwrap()
        .drops()
        .iter()
        .find(|drop| drop.stack.item == Item::WetJar)
        .unwrap();
    assert_eq!(
        carried.stack.drying_ticks(),
        (before * 2400.0).round() as u16
    );

    let mut restored = store.load().unwrap().unwrap();
    for _ in 0..1800 {
        restored.step(Motion::default(), &[]);
    }
    assert_eq!(restored.world().block(at), Some(DRY_JAR_BLOCK));
    assert_eq!(progress(&restored), None);
}

#[test]
fn stone_age_sowing_and_first_cool_vessel_are_saved_in_either_order() {
    use engine_core::content::{
        DIRT, DRY_ADOBE, FIRED_ADOBE, KILN_CORE, KILN_CORE_DRY, KILN_CORE_FIRED, KILN_CORE_LIT,
        WET_ADOBE,
    };
    use engine_core::{CraftingStation, InventorySlot, SlotAction};

    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [8.5, 1.0, 11.5];
    fixture.player.yaw = 0.0;
    fixture.player.pitch = 0.0;
    let kiln_center = BlockPosition([8, 2, 8]);
    let back_wall = BlockPosition([8, 2, 7]);
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| blocks[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    // No scaffold blocks. Each piece goes on the previous layer through normal placement.
    fixture.sections.insert(back_wall.split().0, blocks);

    let at_kiln = fixture.player;
    let give = |game: &mut Game, item, count| {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    };
    let act = |game: &mut Game, action| {
        game.step(Motion::default(), &[Action::Survival(action)])
            .outcomes
    };
    let move_view = |game: &mut Game, player| {
        let mut snapshot = game.snapshot();
        snapshot.player = player;
        *game = Game::restore(snapshot).unwrap();
    };
    let progress = |game: &Game| {
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .clone()
    };
    let sow = |game: &mut Game| {
        move_view(
            game,
            engine_core::Player {
                feet: [4.5, 1.0, 11.5],
                pitch: -0.65,
                ..at_kiln
            },
        );
        let soil = game.aim().unwrap().block;
        assert_eq!(game.world().block(soil), Some(DIRT));
        let hoe = slot(game, Item::Hoe);
        assert_eq!(
            act(game, SurvivalAction::Till(hoe)),
            [Outcome::SurvivalMessage("Soil tilled")]
        );
        let seeds = slot(game, Item::Seeds);
        assert_eq!(
            act(game, SurvivalAction::Sow(seeds)),
            [Outcome::SurvivalMessage("Seeds planted")]
        );
        assert_eq!(progress(game).first_sown, soil.checked_offset([0, 1, 0]));
        move_view(game, at_kiln);
    };
    let wait = |game: &mut Game, seconds| {
        for _ in 0..seconds * 20 {
            game.step(Motion::default(), &[]);
        }
    };
    let bench = Game::restore(fixture).unwrap();
    for (sow_first, dry_vessel, fired_vessel, extra_firing_seconds) in [
        (true, Item::DryJar, Item::CeramicJar, 0),
        (false, Item::DryJar, Item::CeramicJar, 0),
        (true, Item::DryPot, Item::CeramicPot, 40),
        (false, Item::DryPot, Item::CeramicPot, 40),
    ] {
        let mut game = Game::restore(bench.snapshot()).unwrap();
        for (item, count) in [
            (Item::KilnCore, 1),
            (Item::WetAdobe, 11),
            (Item::Log, 5),
            (Item::Charcoal, 2),
            (Item::Bark, 2),
            (Item::FireDrill, 1),
            (dry_vessel, 1),
            (Item::Hoe, 1),
            (Item::Seeds, 1),
        ] {
            give(&mut game, item, count);
        }
        let place_at = |game: &mut Game, [x, y, z]: [i32; 3], item| {
            move_view(
                game,
                engine_core::Player {
                    feet: [x as f32 + 0.5, y as f32 + 1.9, z as f32 + 0.5],
                    pitch: -1.5,
                    ..at_kiln
                },
            );
            assert_eq!(game.aim().unwrap().block, BlockPosition([x, y - 1, z]));
            let selected = slot(game, item);
            assert_eq!(
                act(game, SurvivalAction::Place(selected)),
                [Outcome::SurvivalMessage("Block placed")]
            );
        };
        for y in 1..=3 {
            for at in [[8, y, 7], [7, y, 8], [9, y, 8]] {
                place_at(&mut game, at, Item::WetAdobe);
            }
            let item = if y == 2 {
                Item::KilnCore
            } else {
                Item::WetAdobe
            };
            place_at(&mut game, [8, y, 8], item);
            if y == 2 {
                move_view(&mut game, at_kiln);
                let inspection =
                    engine_core::inspection::inspect_block(&game, game.aim().unwrap(), false)
                        .unwrap();
                assert!(inspection.details.iter().any(|detail| matches!(
                    detail,
                    engine_core::inspection::InspectionDetail::Ratio {
                        label: "Structure incomplete",
                        current: 8,
                        maximum: 12,
                    }
                )));
            }
        }
        assert_eq!(count(&game, Item::WetAdobe), 0);
        assert_eq!(count(&game, Item::KilnCore), 0);
        move_view(&mut game, at_kiln);
        assert_eq!(game.world().block(back_wall), Some(WET_ADOBE));
        assert_eq!(game.aim().unwrap().block, kiln_center);
        assert_eq!(game.world().block(kiln_center), Some(KILN_CORE + 2));
        let inspection =
            engine_core::inspection::inspect_block(&game, game.aim().unwrap(), false).unwrap();
        assert!(inspection.details.iter().any(|detail| matches!(detail, engine_core::inspection::InspectionDetail::Text(status) if status == "Air drying")));
        if sow_first {
            sow(&mut game);
        }
        wait(&mut game, 61);
        assert_eq!(game.world().block(back_wall), Some(DRY_ADOBE));
        assert_eq!(game.world().block(kiln_center), Some(KILN_CORE_DRY + 2));
        let gui = |game: &mut Game, action, expected| {
            assert_eq!(
                act(
                    game,
                    SurvivalAction::Inventory {
                        station: CraftingStation::Kiln(kiln_center),
                        action,
                    }
                ),
                [Outcome::SurvivalMessage(expected)]
            );
        };
        let load = |game: &mut Game, item, expected| {
            if fired_vessel == Item::CeramicPot && expected != "Kiln lit" {
                let input = match expected {
                    "Ceramic vessel taken" => SlotAction::Quick(InventorySlot::Container(2)),
                    _ => SlotAction::Quick(InventorySlot::Bag(slot(game, item))),
                };
                gui(game, input, expected);
            } else {
                let held = slot(game, item);
                assert_eq!(
                    act(game, SurvivalAction::Load(held)),
                    [Outcome::SurvivalMessage(expected)]
                );
            }
        };
        if fired_vessel == Item::CeramicPot {
            let held = slot(&game, Item::Log);
            gui(
                &mut game,
                SlotAction::Click(InventorySlot::Bag(held), false),
                "",
            );
            gui(
                &mut game,
                SlotAction::Click(InventorySlot::Container(1), false),
                "This item does not fit in that slot",
            );
            assert_eq!(
                game.survival().unwrap().crafting().cursor().unwrap().count,
                5
            );
            gui(
                &mut game,
                SlotAction::Click(InventorySlot::Bag(held), false),
                "",
            );
        }
        load(&mut game, Item::Charcoal, "Kiln fuel loaded");
        load(&mut game, Item::Bark, "Kiln tinder loaded");
        load(&mut game, Item::FireDrill, "Kiln lit");
        assert_eq!(game.world().block(kiln_center), Some(KILN_CORE_LIT + 2));
        wait(&mut game, 165);
        assert_eq!(game.world().block(back_wall), Some(FIRED_ADOBE));
        assert_eq!(game.world().block(kiln_center), Some(KILN_CORE_FIRED + 2));
        assert!(progress(&game).achieved(engine_core::StoneAgeTask::KilnBuilt));
        assert_eq!(progress(&game).first_fired_kiln, Some(kiln_center));
        assert_eq!(progress(&game).first_pottery, None);
        assert!(!progress(&game).complete());
        load(&mut game, dry_vessel, "Dry vessel loaded");
        if fired_vessel == Item::CeramicPot {
            // Quick transfer stocked both pieces before the shell was fired.
            assert_eq!(count(&game, Item::Charcoal), 0);
            let kiln = game
                .survival()
                .unwrap()
                .kiln_at(kiln_center, game.world())
                .unwrap();
            assert_eq!(
                kiln.contents[0],
                Some(engine_core::content::Stack::new(Item::Charcoal, 1))
            );
        } else {
            load(&mut game, Item::Charcoal, "Kiln fuel loaded");
        }
        load(&mut game, Item::Bark, "Kiln tinder loaded");
        load(&mut game, Item::FireDrill, "Kiln lit");
        assert_eq!(game.world().block(kiln_center), Some(KILN_CORE_LIT + 2));
        wait(&mut game, 120);
        let file = Scratch::new();
        let mut store = WorldStore::open(&file.0).unwrap();
        store.save(&game).unwrap();
        let mut game = store.load().unwrap().unwrap();
        wait(&mut game, 140 + extra_firing_seconds);
        assert_eq!(progress(&game).first_pottery, None);
        assert_eq!(count(&game, fired_vessel), 0);
        wait(&mut game, 220);
        assert_eq!(progress(&game).first_pottery, None);
        assert!(!progress(&game).complete());
        assert_eq!(progress(&game).first_sown.is_some(), sow_first);
        assert_eq!(count(&game, fired_vessel), 0);
        store.save(&game).unwrap();
        let mut game = store.load().unwrap().unwrap();
        assert_eq!(progress(&game).first_pottery, None);
        load(&mut game, Item::FireDrill, "Ceramic vessel taken");
        assert_eq!(progress(&game).first_pottery, Some(kiln_center));
        assert_eq!(count(&game, fired_vessel), 1);
        if !sow_first {
            sow(&mut game);
        }
        assert!(!progress(&game).complete());
        store.save(&game).unwrap();
        let reopen = store.load().unwrap().unwrap();
        assert_eq!(progress(&reopen), progress(&game));
        assert_eq!(count(&reopen, fired_vessel), 1);
    }
}

#[test]
fn stone_age_fishing_spear_catches_one_natural_fish_and_saves_the_catch() {
    use engine_core::AnimalKind;

    let mut game = Game::stone_age_world(1122);
    game.review_pose([9.5, 21.0, 20.5], 0.0, 0.0).unwrap();
    for _ in 0..25 {
        game.step(Motion::default(), &[]);
    }
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::StoneFishingSpear,
            count: 1,
        })],
    );
    let fish = game
        .survival()
        .unwrap()
        .animals()
        .to_vec()
        .into_iter()
        .filter(|animal| animal.kind == AnimalKind::Fish)
        .find(|animal| {
            let [x, y, z] = animal.center_at(game.tick());
            for dy in [0.0_f32, -0.6, 0.7] {
                for [dx, dz] in [[0.0_f32, 2.4], [2.4, 0.0], [0.0, -2.4], [-2.4, 0.0]] {
                    let yaw = (-dx).atan2(dz);
                    let pitch = (-1.62 - dy).atan2(dx.hypot(dz));
                    if game
                        .review_pose([x + dx, y + dy, z + dz], yaw, pitch)
                        .is_ok()
                        && game
                            .target_animal()
                            .is_some_and(|target| target.id == animal.id)
                    {
                        return true;
                    }
                }
            }
            false
        })
        .expect("naturally spawned fish in reach");
    action(
        &mut game,
        SurvivalAction::StrikeAnimal(fish.id),
        "Use a stone fishing spear on the fish",
    );
    let spear = slot(&game, Item::StoneFishingSpear);
    let cast = SurvivalAction::UseAnimal {
        id: fish.id,
        slot: spear,
    };
    action(&mut game, cast, "Fish caught - move close to pick up");
    action(&mut game, cast, "Animal is out of reach");

    let mode = game.survival().unwrap();
    assert!(!mode.animals().iter().any(|animal| animal.id == fish.id));
    let catches: Vec<_> = mode
        .drops()
        .iter()
        .filter(|drop| drop.stack.item == Item::Fish)
        .collect();
    assert_eq!(catches.len(), 1);
    assert_eq!(catches[0].stack.count, 1);
    assert_eq!(
        mode.inventory().slots()[spear]
            .unwrap()
            .remaining_durability(),
        Some(31)
    );
    assert_eq!(
        mode.stone_age_progress().unwrap().first_fish,
        Some(fish.position)
    );
    let wet = catches[0].center();
    // Enter pickup range from above the catch, where the riverbed can support the player.
    assert!([0.0, 0.5, 1.0].into_iter().any(|rise| {
        game.review_pose([wet[0], wet[1] + rise, wet[2]], 0.0, 0.0)
            .is_ok()
    }));
    for _ in 0..40 {
        game.step(Motion::default(), &[]);
    }
    assert_eq!(count(&game, Item::Fish), 1);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    assert_eq!(store.load().unwrap().unwrap().snapshot(), game.snapshot());
}

#[test]
fn stone_age_husbandry_reopens_and_only_self_raised_livestock_provide_leather() {
    use engine_core::{
        HorizontalFacing, StoneAgeTask,
        content::{
            BUTCHER_RACK, BUTCHER_RACK_HOOK, COW_CARCASS, CRAFTING_TABLE, DIRT, FEED_TROUGH,
            GATE_X, GATE_X_OPEN, HANGING_COW, SPRING, WATER_TROUGH, WOOD_FENCE, butcher_rack_part,
        },
        inspection::{InspectionDetail, inspect_animal, inspect_block},
    };
    use serde_json::json;

    let gate = BlockPosition([6, 1, 4]);
    let table = BlockPosition([2, 1, 12]);
    let feed = BlockPosition([5, 1, 7]);
    let water = BlockPosition([8, 1, 7]);
    let source = BlockPosition([1, 0, 8]);
    let refill = BlockPosition([2, 0, 8]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.sections.clear();
    let mut cells = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            cells[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    for x in 4..=9 {
        for z in 4..=9 {
            if x == 4 || x == 9 || z == 4 || z == 9 {
                let at = BlockPosition([x, 1, z]);
                cells[at.split().1.offset()] = if at == gate { GATE_X } else { WOOD_FENCE };
            }
        }
    }
    cells[table.split().1.offset()] = CRAFTING_TABLE;
    cells[source.split().1.offset()] = SPRING;
    cells[refill.split().1.offset()] = SPRING;
    fixture.sections.insert(gate.split().0, cells);
    fixture.player.feet = [6.5, 1.0, 7.5];
    let mut survival = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    let animal = |id, at: [i32; 3], pen: Option<BlockPosition>| {
        json!({
            "id": id, "kind": "cow", "position": at, "home": at, "direction": 0,
            "age": engine_core::WORLD_DAY_TICKS, "health": 3, "product_at": 0,
            "fed_at": null, "pen": pen, "roam_after": 10000,
        })
    };
    survival["wildlife"]["animals"] = json!([
        animal(1, [6, 1, 5], Some(gate)),
        animal(2, [7, 1, 6], Some(gate)),
        animal(3, [12, 1, 10], None),
    ]);
    survival["wildlife"]["sequence"] = json!(3);
    survival["stone_age_progress"]["first_fired_kiln"] = json!(table);
    survival["stone_age_progress"]["first_pottery"] = json!(table);
    survival["vitals"]["spawn"] = json!([6, 1, 7]);
    survival["nutrition"]["water"] = json!(12);
    fixture.survival = Some(serde_json::from_value(survival).unwrap());
    let mut game = Game::restore(fixture).unwrap();
    for (item, number) in [
        (Item::Pebble, 2),
        (Item::GrassCord, 5),
        (Item::Stick, 5),
        (Item::GrassFiber, 3),
        (Item::BoiledWaterCup, 1),
        (Item::DryGrass, 4),
        (Item::StoneKnife, 1),
        (Item::Lumber, 21),
    ] {
        assert_eq!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count: number,
                })]
            )
            .outcomes,
            [Outcome::Control(Ok(item.label()))]
        );
    }
    let craft = |game: &mut Game, item, station| {
        let recipe = engine_core::guide::entries(true, None)
            .iter()
            .filter(|entry| entry.gets(item))
            .find_map(|entry| entry.transfer_for(station))
            .unwrap();
        for (command, expected) in [
            (SlotAction::FillRecipe(recipe), ""),
            (
                SlotAction::Quick(InventorySlot::Result),
                "Workbench order started",
            ),
        ] {
            action(
                game,
                SurvivalAction::Inventory {
                    station,
                    action: command,
                },
                expected,
            );
        }
        advance(game, 120);
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: SlotAction::Quick(InventorySlot::Result),
            },
            "Workbench output taken",
        );
    };
    craft(&mut game, Item::ButcherKnife, CraftingStation::Player);
    let bench = CraftingStation::Table(table);
    aim_from_lab_floor(&mut game, table.0);
    for item in [
        Item::ButcherRack,
        Item::WoodenBucket,
        Item::FeedTrough,
        Item::WaterTrough,
        Item::HayBundle,
    ] {
        craft(&mut game, item, bench);
    }

    let aim_animal = |game: &mut Game, id| {
        let animal = game
            .survival()
            .unwrap()
            .animals()
            .iter()
            .find(|a| a.id == id)
            .unwrap();
        let [x, y, z] = animal.center_at(game.tick());
        for [dx, dz] in [[0.0, 1.35], [0.0, -1.35], [1.35, 0.0], [-1.35, 0.0]] {
            let mut snapshot = game.snapshot();
            snapshot.player.feet = [x + dx, 1.0, z + dz];
            snapshot.player.yaw = (-dx).atan2(dz);
            snapshot.player.pitch = (y - snapshot.player.eye()[1]).atan2(dx.hypot(dz));
            snapshot.player.vertical_speed = 0.0;
            snapshot.player.horizontal_motion = [0.0; 2];
            if let Ok(candidate) = Game::restore(snapshot)
                && candidate.target_animal().is_some_and(|a| a.id == id)
            {
                *game = candidate;
                return;
            }
        }
        panic!("no clear view of animal {id}");
    };
    let use_on = |game: &mut Game, id, item, message| {
        aim_animal(game, id);
        let selected = slot(game, item);
        action(
            game,
            SurvivalAction::UseAnimal { id, slot: selected },
            message,
        );
    };
    aim_animal(&mut game, 3);
    let drinking = slot(&game, Item::BoiledWaterCup);
    let bait = slot(&game, Item::GrassFiber);
    assert_eq!(game.target_animal().unwrap().id, 3);
    assert!(game.target_animal_for_use(drinking).is_none());
    assert_eq!(game.target_animal_for_use(bait).unwrap().id, 3);
    action(
        &mut game,
        SurvivalAction::Eat(drinking),
        "Boiled water drunk",
    );
    assert_eq!(count(&game, Item::BoiledWaterCup), 0);
    assert_eq!(count(&game, Item::GrassFiber), 3);
    let cords = count(&game, Item::GrassCord);
    use_on(
        &mut game,
        3,
        Item::GrassCord,
        "已牵住动物，保持距离并引回圈内",
    );
    assert_eq!(count(&game, Item::GrassCord), cords - 1);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    assert_eq!(
        game.survival()
            .unwrap()
            .animals()
            .iter()
            .find(|animal| animal.id == 3)
            .unwrap()
            .lead(),
        Some(engine_core::LeadAnchor::Player)
    );
    aim_animal(&mut game, 3);
    let empty_slot = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(Option::is_none)
        .unwrap();
    action(
        &mut game,
        SurvivalAction::UseAnimal {
            id: 3,
            slot: empty_slot,
        },
        "已解开并收回绳子",
    );
    assert_eq!(count(&game, Item::GrassCord), cords);
    use_on(&mut game, 3, Item::ButcherKnife, "屠刀只用于自己驯养的成体");
    action(
        &mut game,
        SurvivalAction::StrikeAnimal(3),
        "野生动物可引诱或捕捉",
    );
    use_on(&mut game, 3, Item::GrassFiber, "先将动物引入完整圈舍并关门");
    assert_eq!(count(&game, Item::GrassFiber), 3);
    let graduated = |game: &Game| {
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .complete()
    };
    assert!(!graduated(&game));
    use_on(&mut game, 1, Item::GrassFiber, "已驯养");
    assert!(!graduated(&game));
    use_on(&mut game, 2, Item::GrassFiber, "已驯养");
    assert_eq!(game.survival().unwrap().animals().len(), 3);
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    assert!(!graduated(&game));
    assert!(
        game.survival()
            .unwrap()
            .animals()
            .iter()
            .filter(|animal| animal.id <= 2)
            .all(|animal| animal.domesticated)
    );

    let look = |game: &mut Game, at: BlockPosition, height: f32, placed: bool| {
        let [x, y, z] = at.0;
        for [dx, dz] in [
            [0.0_f32, -1.3],
            [0.0, 1.3],
            [1.3, 0.0],
            [-1.3, 0.0],
            [0.5, -0.9],
        ] {
            let mut view = game.snapshot();
            view.player.feet = [x as f32 + 0.5 + dx, 1.0, z as f32 + 0.5 + dz];
            view.player.vertical_speed = 0.0;
            view.player.horizontal_motion = [0.0; 2];
            view.player.yaw = (-dx).atan2(dz);
            view.player.pitch = (y as f32 + height - view.player.eye()[1]).atan2(dx.hypot(dz));
            if let Ok(candidate) = Game::restore(view)
                && candidate
                    .aim()
                    .is_some_and(|hit| hit.block == at && (!placed || hit.face == [0, 1, 0]))
            {
                *game = candidate;
                return;
            }
        }
        panic!("no line of sight to {at:?}");
    };
    for (at, item, state) in [
        (feed, Item::FeedTrough, FEED_TROUGH),
        (water, Item::WaterTrough, WATER_TROUGH),
    ] {
        look(&mut game, at.checked_offset([0, -1, 0]).unwrap(), 1.0, true);
        let held = slot(&game, item);
        action(&mut game, SurvivalAction::Place(held), "Block placed");
        assert_eq!(game.world().block(at), Some(state));
    }
    look(&mut game, feed, 0.24, false);
    let hay = slot(&game, Item::HayBundle);
    action(&mut game, SurvivalAction::Load(hay), "已向食槽加料");
    let bucket = slot(&game, Item::WoodenBucket);
    let mut view = game.snapshot();
    view.player.feet = [1.5, 1.0, 10.0];
    view.player.yaw = 0.0;
    view.player.pitch = (0.72 - view.player.eye()[1]).atan2(1.5);
    game = Game::restore(view).unwrap();
    assert_eq!(game.water_target(), Some(source));
    action(&mut game, SurvivalAction::Load(bucket), "木提桶已装满水");
    assert_eq!(game.world().block(source), Some(AIR));
    look(&mut game, water, 0.25, false);
    action(&mut game, SurvivalAction::Load(bucket), "已向水槽补水");
    let provision = |game: &Game, at| {
        game.survival()
            .unwrap()
            .trough_view(at)
            .map_or(0, |stock| stock.points())
    };
    assert_eq!(provision(&game, feed), 160);
    assert_eq!(provision(&game, water), 100);
    let until = |game: &mut Game, tick: u64| {
        let remaining = (tick - game.tick()) as u16;
        advance(game, remaining);
    };
    until(&mut game, 1_200);
    assert_eq!(provision(&game, feed), 158);
    assert_eq!(provision(&game, water), 98);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .achieved(StoneAgeTask::StockTroughs)
    );
    look(&mut game, gate, 0.72, false);
    let hit = game.aim().unwrap();
    let gate_reports = |game: &Game, expanded, expected: &[&str]| {
        let view = inspect_block(game, hit, expanded).unwrap();
        for &row in expected {
            assert!(
                view.details
                    .iter()
                    .any(|detail| matches!(detail, InspectionDetail::Text(text) if text == row)),
                "{row}"
            );
        }
    };
    gate_reports(
        &game,
        false,
        &["圈舍已闭合", "圈内 2 只", "水量 98 点", "草料 158 点"],
    );
    gate_reports(&game, true, &["牛 2 只  养育中 2"]);
    let mut open = game.snapshot();
    let (section, index) = gate.split();
    open.sections.get_mut(&section).unwrap()[index.offset()] = GATE_X_OPEN;
    let open = Game::restore(open).unwrap();
    gate_reports(&open, false, &["圈舍有门未关闭", "圈内 2 只", "水量 98 点"]);
    // The first seeded draw succeeds. A dry minute pauses the existing pair.
    look(&mut game, water, 0.25, false);
    action(&mut game, SurvivalAction::Load(bucket), "已从水槽装水");
    until(&mut game, 2_400);
    assert_eq!(provision(&game, feed), 158);
    assert_eq!(provision(&game, water), 0);
    aim_animal(&mut game, 1);
    let brief = inspect_animal(&game, false).unwrap();
    assert!(brief.animal.domesticated && brief.details.is_empty());
    let details = inspect_animal(&game, true).unwrap().details;
    assert!(
        details
            .iter()
            .any(|d| matches!(d, InspectionDetail::Text(message) if message == "缺水"))
    );
    assert!(details.iter().any(|d| matches!(
        d,
        InspectionDetail::Duration {
            label: "养育剩余",
            seconds: 300,
        }
    )));
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    assert_eq!(
        game.survival().unwrap().inventory().slots()[bucket]
            .unwrap()
            .bucket_water(),
        98
    );
    look(&mut game, water, 0.25, false);
    action(
        &mut game,
        SurvivalAction::Load(bucket),
        "装满木提桶后再补水",
    );
    let mut view = game.snapshot();
    view.player.feet = [2.5, 1.0, 10.0];
    view.player.yaw = 0.0;
    view.player.pitch = (0.72 - view.player.eye()[1]).atan2(1.5);
    game = Game::restore(view).unwrap();
    assert_eq!(game.water_target(), Some(refill));
    action(&mut game, SurvivalAction::Load(bucket), "木提桶已装满水");
    look(&mut game, water, 0.25, false);
    action(&mut game, SurvivalAction::Load(bucket), "已向水槽补水");
    until(&mut game, 7_200);
    assert_eq!(game.survival().unwrap().animals().len(), 3);
    until(&mut game, 8_400);
    assert_eq!(provision(&game, water), 90);
    assert_eq!(provision(&game, feed), 148);
    gate_reports(&game, true, &["牛 3 只  幼体 1  繁殖冷却 2"]);
    let young = game
        .survival()
        .unwrap()
        .animals()
        .iter()
        .find(|a| a.young())
        .unwrap();
    assert!(young.domesticated);
    let young_id = young.id;
    aim_animal(&mut game, young_id);
    let details = inspect_animal(&game, true).unwrap().details;
    assert!(details.iter().any(|d| matches!(
        d,
        InspectionDetail::Ratio {
            label: "成长",
            current: 0,
            maximum: 100,
        }
    )));
    aim_animal(&mut game, 2);
    assert!(
        inspect_animal(&game, true)
            .unwrap()
            .details
            .iter()
            .any(|d| matches!(
                d,
                InspectionDetail::Duration {
                    label: "繁殖冷却",
                    seconds: 300,
                }
            ))
    );
    use_on(
        &mut game,
        young_id,
        Item::ButcherKnife,
        "屠刀只用于自己驯养的成体",
    );
    aim_animal(&mut game, 1);
    let knife = slot(&game, Item::ButcherKnife);
    let held = Motion {
        held_slot: Some(knife),
        use_held: true,
        ..Motion::default()
    };
    let use_knife = Action::Survival(SurvivalAction::UseAnimal { id: 1, slot: knife });
    let durability = |game: &Game| {
        game.survival().unwrap().inventory().slots()[knife]
            .unwrap()
            .remaining_durability()
            .unwrap()
    };
    let initial_wear = durability(&game);
    let start_slaughter = |game: &mut Game| {
        assert_eq!(
            game.step(held, &[use_knife]).outcomes,
            [Outcome::SurvivalMessage("屠宰中")]
        );
    };
    let slaughter_progress =
        |game: &Game| game.survival().unwrap().slaughter_progress(1, game.tick());
    start_slaughter(&mut game);
    assert!(slaughter_progress(&game).is_some());
    game.step(Motion::default(), &[]);
    assert_eq!(slaughter_progress(&game), None);
    assert_eq!(durability(&game), initial_wear);

    start_slaughter(&mut game);
    game.step(
        Motion {
            look: [1.2, 0.0],
            ..held
        },
        &[],
    );
    assert_eq!(slaughter_progress(&game), None);
    assert_eq!(durability(&game), initial_wear);
    aim_animal(&mut game, 1);

    start_slaughter(&mut game);
    for _ in 0..58 {
        game.step(held, &[]);
    }
    assert!(slaughter_progress(&game).is_some_and(|fraction| fraction > 0.98));
    assert!(
        game.survival()
            .unwrap()
            .animals()
            .iter()
            .any(|animal| animal.id == 1)
    );
    assert_eq!(durability(&game), initial_wear);
    assert_eq!(
        game.step(held, &[]).outcomes,
        [Outcome::SurvivalMessage("已屠宰，可把胴体抱到木架钩")]
    );
    assert_eq!(slaughter_progress(&game), None);
    assert_eq!(durability(&game), initial_wear - 1);
    assert_eq!(count(&game, Item::Leather), 0);
    let body = BlockPosition([6, 1, 5]);
    assert_eq!(game.world().block(body), Some(COW_CARCASS));

    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    let mut view = game.snapshot();
    view.player.feet = [6.5, 1.0, 7.5];
    view.player.yaw = 0.0;
    view.player.pitch = (1.28 - view.player.eye()[1]).atan2(2.0);
    game = Game::restore(view).unwrap();
    assert_eq!(game.aim().unwrap().block, body);
    let empty = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(Option::is_none)
        .unwrap();
    action(&mut game, SurvivalAction::Load(empty), "已抱起胴体");
    assert_eq!(game.world().block(body), Some(AIR));
    assert_eq!(count(&game, Item::CowCarcass), 1);

    let processing = BlockPosition([3, 2, 8]);
    let base = BlockPosition([3, 1, 8]);
    let assert_rack_part = |game: &Game, at, part| {
        assert_eq!(
            game.world().block(at).and_then(butcher_rack_part),
            Some((part, HorizontalFacing::South)),
        );
    };
    aim_from_lab_floor(&mut game, [3, 0, 8]);
    let rack = slot(&game, Item::ButcherRack);
    action(&mut game, SurvivalAction::Place(rack), "Block placed");
    assert_rack_part(&game, base, BUTCHER_RACK);
    assert_rack_part(&game, processing, BUTCHER_RACK_HOOK);
    let carcass = slot(&game, Item::CowCarcass);
    aim_from_lab_floor(&mut game, processing.0);
    action(&mut game, SurvivalAction::Load(carcass), "胴体已挂上木架");
    assert_rack_part(&game, processing, HANGING_COW);
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    assert_rack_part(&game, processing, HANGING_COW);
    let mut dismantled = Game::restore(game.snapshot()).unwrap();
    aim_at(&mut dismantled, base.0);
    action(
        &mut dismantled,
        SurvivalAction::Mine(0),
        "Block mined - move close to pick up",
    );
    assert_eq!(dismantled.world().block(base), Some(AIR));
    assert_eq!(dismantled.world().block(processing), Some(AIR));
    let fallen: Vec<_> = dismantled
        .survival()
        .unwrap()
        .drops()
        .iter()
        .map(|drop| drop.stack.item)
        .collect();
    assert!(fallen.contains(&Item::ButcherRack) && fallen.contains(&Item::CowCarcass));
    assert_eq!(
        fallen
            .iter()
            .filter(|&&item| item == Item::CowCarcass)
            .count(),
        1
    );
    aim_from_lab_floor(&mut game, processing.0);
    let knife = slot(&game, Item::ButcherKnife);
    let held = Motion {
        held_slot: Some(knife),
        use_held: true,
        ..Motion::default()
    };
    let start = |game: &mut Game| {
        assert_eq!(
            game.step(held, &[Action::Survival(SurvivalAction::Load(knife))])
                .outcomes,
            [Outcome::SurvivalMessage("分切胴体中")]
        );
    };
    start(&mut game);
    game.step(Motion::default(), &[]);
    assert_rack_part(&game, processing, HANGING_COW);
    start(&mut game);
    for _ in 0..60 {
        game.step(held, &[]);
    }
    assert_rack_part(&game, processing, BUTCHER_RACK_HOOK);
    for (item, units) in [
        (Item::Beef, 12),
        (Item::RawBeefSteak, 4),
        (Item::Leather, 2),
    ] {
        let drop_count: u16 = game
            .survival()
            .unwrap()
            .drops()
            .iter()
            .filter(|drop| drop.stack.item == item)
            .map(|drop| drop.stack.count)
            .sum();
        assert_eq!(drop_count + count(&game, item), units);
    }
    collect_ground(&mut game, base.0, Item::Leather, 0);
    assert_eq!(count(&game, Item::Leather), 2);
    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    for task in [
        StoneAgeTask::Pen,
        StoneAgeTask::TameAnimal,
        StoneAgeTask::BreedAnimals,
        StoneAgeTask::ButcherLeather,
    ] {
        assert!(progress.achieved(task), "{task:?}");
    }
    aim_from_lab_floor(&mut game, table.0);
    for item in [Item::LeatherStrip, Item::LeatherMesh, Item::SieveFrame] {
        craft(&mut game, item, bench);
    }
    assert_eq!(count(&game, Item::SieveFrame), 1);
    assert_eq!(count(&game, Item::LeatherMesh), 1);
}

#[test]
fn an_animals_contact_motion_survives_save_and_continues_after_reopen() {
    let mut fixture = Game::stone_age_world(42).snapshot();
    fixture.stream = None;
    fixture.sections.clear();
    let mut cells = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            cells[BlockPosition([x, 0, z]).split().1.offset()] = engine_core::content::DIRT;
        }
    }
    fixture
        .sections
        .insert(BlockPosition([0, 0, 0]).split().0, cells);
    fixture.player.feet = [7.5, 1.0, 10.0];
    let mut survival = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    let cow = |id| {
        serde_json::json!({
            "id": id, "kind": "cow", "position": [7, 1, 6], "home": [7, 1, 6],
            "direction": 0, "age": engine_core::WORLD_DAY_TICKS, "health": 3,
            "product_at": 0, "fed_at": null,
        })
    };
    survival["wildlife"]["animals"] = serde_json::json!([cow(1), cow(2)]);
    survival["wildlife"]["sequence"] = serde_json::json!(2);
    survival["vitals"]["spawn"] = serde_json::json!([7, 1, 10]);
    fixture.survival = Some(serde_json::from_value(survival).unwrap());

    let feet = |world: &Game| -> Vec<_> {
        world
            .survival()
            .unwrap()
            .animals()
            .iter()
            .map(|animal| animal.pose(world.tick(), 0.0).feet)
            .collect()
    };
    let mut game = Game::restore(fixture).unwrap();
    assert_eq!(feet(&game)[0], feet(&game)[1]);
    game.step(Motion::default(), &[]);
    assert_ne!(feet(&game)[0], feet(&game)[1]);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    assert_eq!(reopened.snapshot(), game.snapshot());
    for _ in 0..12 {
        game.step(Motion::default(), &[]);
        reopened.step(Motion::default(), &[]);
        assert_eq!(feet(&reopened), feet(&game));
    }
}

#[test]
fn fed_adult_chickens_lay_in_nests_independently_of_breeding() {
    use engine_core::{
        StoneAgeTask, TroughContents,
        content::{
            CHICKEN_NEST, CHICKEN_NEST_WITH_EGG, DIRT, FEED_TROUGH, GATE_X, WATER_TROUGH,
            WOOD_FENCE,
        },
    };
    use serde_json::json;

    let gate = BlockPosition([6, 1, 4]);
    let feed = BlockPosition([5, 1, 5]);
    let water = BlockPosition([5, 1, 6]);
    let nest = BlockPosition([7, 1, 6]);
    let mut fixture = Game::stone_age_world(42).snapshot();
    fixture.stream = None;
    fixture.sections.clear();
    let mut cells = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            cells[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
            if (4..=9).contains(&x)
                && (4..=9).contains(&z)
                && (x == 4 || x == 9 || z == 4 || z == 9)
            {
                let at = BlockPosition([x, 1, z]);
                cells[at.split().1.offset()] = if at == gate { GATE_X } else { WOOD_FENCE };
            }
        }
    }
    cells[feed.split().1.offset()] = FEED_TROUGH;
    cells[water.split().1.offset()] = WATER_TROUGH;
    fixture.sections.insert(gate.split().0, cells);
    fixture.player.feet = [7.5, 1.0, 8.5];
    let mut mode = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    let chicken = |id, at, age| {
        json!({
            "id": id, "kind": "chicken", "position": at, "home": at, "direction": 0,
            "age": age, "health": 1, "product_at": 0, "fed_at": null,
            "pen": gate, "domesticated": true, "breed_after": 10_000,
        })
    };
    mode["wildlife"]["animals"] = json!([chicken(1, [6, 1, 5], 6000), chicken(2, [7, 1, 5], 0),]);
    mode["wildlife"]["sequence"] = json!(2);
    mode["vitals"]["spawn"] = json!([7, 1, 8]);
    mode["troughs"] = json!({ "stocks": [[water, TroughContents::Water(100)]] });
    fixture.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(fixture).unwrap();
    for (item, quantity) in [(Item::Lumber, 2), (Item::DryGrass, 1), (Item::Wheat, 1)] {
        assert_eq!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count: quantity
                })]
            )
            .outcomes,
            [Outcome::Control(Ok(item.label()))],
        );
    }

    // The one-row recipe uses the normal workbench transfer and timed craft route.
    let station = CraftingStation::Table(BlockPosition([0, 1, 0]));
    let recipe = engine_core::guide::entries(true, None)
        .iter()
        .find_map(|entry| {
            entry
                .gets(Item::ChickenNest)
                .then(|| entry.transfer_for(station))
                .flatten()
        })
        .expect("chicken nest recipe");
    assert!(
        engine_core::guide::entries(true, None)
            .iter()
            .any(|entry| { entry.gets(Item::Egg) && entry.uses(Item::ChickenNest) })
    );
    let mut view = game.snapshot();
    view.sections.get_mut(&gate.split().0).unwrap()[BlockPosition([0, 1, 0]).split().1.offset()] =
        engine_core::content::CRAFTING_TABLE;
    view.player.feet = [0.5, 1.0, 2.5];
    view.player.yaw = 0.0;
    view.player.pitch = -0.4;
    game = Game::restore(view).unwrap();
    action(
        &mut game,
        SurvivalAction::Inventory {
            station,
            action: SlotAction::FillRecipe(recipe),
        },
        "",
    );
    action(
        &mut game,
        SurvivalAction::Inventory {
            station,
            action: SlotAction::Quick(InventorySlot::Result),
        },
        "Workbench order started",
    );
    advance(&mut game, 120);
    action(
        &mut game,
        SurvivalAction::Inventory {
            station,
            action: SlotAction::Quick(InventorySlot::Result),
        },
        "Workbench output taken",
    );

    let look = |game: &mut Game, at: BlockPosition, y: f32| {
        let [x, _, z] = at.0;
        let mut view = game.snapshot();
        view.player.feet = [x as f32 + 0.5, 1.0, z as f32 + 2.5];
        view.player.yaw = 0.0;
        view.player.pitch = (y - view.player.eye()[1]).atan2(2.0);
        *game = Game::restore(view).unwrap();
        assert_eq!(game.aim().unwrap().block, at);
    };
    look(&mut game, BlockPosition([7, 0, 6]), 0.99);
    let held = slot(&game, Item::ChickenNest);
    action(&mut game, SurvivalAction::Place(held), "Block placed");
    assert_eq!(game.world().block(nest), Some(CHICKEN_NEST));
    let minute = |game: &mut Game, number: u64| {
        let mut view = game.snapshot();
        view.tick = number * 1200 - 1;
        *game = Game::restore(view).unwrap();
        game.step(Motion::default(), &[]);
    };
    minute(&mut game, 1); // No grain.
    assert_eq!(game.world().block(nest), Some(CHICKEN_NEST));
    look(&mut game, feed, 1.25);
    let grain = slot(&game, Item::Wheat);
    action(&mut game, SurvivalAction::Load(grain), "已向食槽加料");
    minute(&mut game, 2);
    assert_eq!(game.world().block(nest), Some(CHICKEN_NEST));

    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    minute(&mut game, 3);
    assert_eq!(game.world().block(nest), Some(CHICKEN_NEST_WITH_EGG));
    assert_eq!(count(&game, Item::Egg), 0);
    assert!(
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .all(|drop| drop.stack.item != Item::Egg)
    );
    assert!(
        game.survival()
            .unwrap()
            .animals()
            .iter()
            .any(|animal| animal.id == 2 && animal.young())
    );
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    look(&mut game, nest, 1.18);
    let inspection =
        engine_core::inspection::inspect_block(&game, game.aim().unwrap(), true).unwrap();
    assert!(inspection.details.iter().any(|detail| matches!(detail,
        engine_core::inspection::InspectionDetail::Items { slots, .. }
            if slots == &[Some(engine_core::content::Stack::new(Item::Egg, 1))]
    )));
    action(&mut game, SurvivalAction::Load(grain), "已从鸡窝取出鸡蛋");
    action(&mut game, SurvivalAction::Load(grain), "鸡窝里还没有蛋");
    assert_eq!(count(&game, Item::Egg), 1);
    assert_eq!(game.world().block(nest), Some(CHICKEN_NEST));
    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    assert!(progress.achieved(StoneAgeTask::CollectNestEgg));
    assert!(!progress.achieved(StoneAgeTask::BreedAnimals));
}

#[test]
fn stone_age_cutting_board_reopens_loaded_and_yields_a_served_fish_stew_once() {
    use InventorySlot::{Bag, Grid, Result};
    use engine_core::content::{
        CRAFTING_TABLE, CUTTING_BOARD, CUTTING_BOARD_FISH, CUTTING_BOARD_MUTTON, DIRT,
    };

    let bench = BlockPosition([5, 1, 9]);
    let board = BlockPosition([5, 1, 6]);
    let fire = BlockPosition([8, 1, 6]);
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[bench.split().1.offset()] = CRAFTING_TABLE;
    snapshot.sections.insert(bench.split().0, blocks);
    snapshot.stream = None;
    snapshot.player.feet = [5.5, 1.0, 6.5];
    snapshot.player.yaw = std::f32::consts::PI;
    snapshot.player.pitch = -0.35;
    let mut game = Game::restore(snapshot).unwrap();
    for (item, count) in [
        (Item::Lumber, 2),
        (Item::GrassCord, 1),
        (Item::StoneKnife, 1),
        (Item::Fish, 1),
        (Item::BoneInMutton, 1),
        (Item::Stick, 3),
        (Item::Log, 1),
        (Item::CookingRack, 1),
        (Item::CeramicPot, 1),
        (Item::WaterCup, 1),
        (Item::Cabbage, 1),
        (Item::FireDrill, 1),
        (Item::Bark, 1),
        (Item::Bowl, 1),
    ] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    let wait = |game: &mut Game, ticks| {
        for _ in 0..ticks {
            game.step(Motion::default(), &[]);
        }
    };
    let apply = |game: &mut Game, movement, expected| {
        action(
            game,
            SurvivalAction::Inventory {
                station: CraftingStation::Table(bench),
                action: movement,
            },
            expected,
        );
    };
    let planks = slot(&game, Item::Lumber);
    apply(&mut game, SlotAction::Click(Bag(planks), false), "");
    for index in [0, 1] {
        apply(&mut game, SlotAction::Click(Grid(index), true), "");
    }
    let cord = slot(&game, Item::GrassCord);
    apply(&mut game, SlotAction::Click(Bag(cord), false), "");
    apply(&mut game, SlotAction::Click(Grid(3), false), "");
    apply(
        &mut game,
        SlotAction::Quick(Result),
        "Workbench order started",
    );
    wait(&mut game, 60);
    apply(
        &mut game,
        SlotAction::Quick(Result),
        "Workbench output taken",
    );
    let pose = |game: &mut Game, x, pitch| {
        let mut snapshot = game.snapshot();
        snapshot.player.feet = [x, 1.0, 4.5];
        snapshot.player.horizontal_motion = [0.0; 2];
        snapshot.player.vertical_speed = 0.0;
        snapshot.player.yaw = std::f32::consts::PI;
        snapshot.player.pitch = pitch;
        *game = Game::restore(snapshot).unwrap();
    };
    let load = |game: &mut Game, item, expected| {
        let at = slot(game, item);
        action(game, SurvivalAction::Load(at), expected);
    };
    pose(&mut game, 5.5, -0.68);
    let held = slot(&game, Item::CuttingBoard);
    action(&mut game, SurvivalAction::Place(held), "Block placed");
    assert_eq!(game.world().block(board), Some(CUTTING_BOARD));
    pose(&mut game, 5.5, -(1.59_f32 / 2.0).atan());
    assert_eq!(game.aim().map(|hit| hit.block), Some(board));
    load(&mut game, Item::Fish, "Ingredient set on cutting board");
    assert_eq!(game.world().block(board), Some(CUTTING_BOARD_FISH));
    assert_eq!(count(&game, Item::Fish), 0);

    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(game.world().block(board), Some(CUTTING_BOARD_FISH));
    let cut = |game: &mut Game, interrupt: bool| {
        let slot = slot(game, Item::StoneKnife);
        let held = Motion {
            use_held: true,
            held_slot: Some(slot),
            ..Motion::default()
        };
        let step = game.step(held, &[Action::Survival(SurvivalAction::Load(slot))]);
        assert_eq!(
            step.outcomes,
            [Outcome::SurvivalMessage("Cutting ingredient")]
        );
        let raw = game.world().block(board);
        for _ in 1..59 {
            game.step(held, &[]);
        }
        assert_eq!(game.world().block(board), raw);
        game.step(if interrupt { Motion::default() } else { held }, &[]);
        assert_eq!(
            game.world().block(board),
            if interrupt { raw } else { Some(CUTTING_BOARD) }
        );
    };
    cut(&mut game, true);
    assert_eq!(count(&game, Item::FishMeat), 0);
    cut(&mut game, false);
    load(
        &mut game,
        Item::StoneKnife,
        "Place a whole fish or bone-in mutton on the board",
    );
    assert_eq!(count(&game, Item::FishMeat), 2);
    load(
        &mut game,
        Item::BoneInMutton,
        "Ingredient set on cutting board",
    );
    assert_eq!(game.world().block(board), Some(CUTTING_BOARD_MUTTON));
    action(
        &mut game,
        SurvivalAction::Load(BAG_SIZE - 1),
        "Ingredient taken from cutting board",
    );
    assert_eq!(count(&game, Item::BoneInMutton), 1);
    load(
        &mut game,
        Item::BoneInMutton,
        "Ingredient set on cutting board",
    );
    cut(&mut game, false);
    assert_eq!(count(&game, Item::Mutton), 1);
    assert_eq!(count(&game, Item::BoneBlank), 1);
    let knife = slot(&game, Item::StoneKnife);
    assert_eq!(
        game.survival().unwrap().inventory().slots()[knife]
            .unwrap()
            .remaining_durability(),
        Some(30)
    );

    pose(&mut game, 8.5, -0.68);
    let stick = slot(&game, Item::Stick);
    action(&mut game, SurvivalAction::Place(stick), "Block placed");
    pose(&mut game, 8.5, -0.63);
    assert_eq!(game.aim().map(|hit| hit.block), Some(fire));
    load(&mut game, Item::Log, "Campfire fuel added");
    load(&mut game, Item::Bark, "Campfire tinder added");
    load(&mut game, Item::FireDrill, "Campfire lit");
    mount_cooking_rack(&mut game);
    load(&mut game, Item::CeramicPot, "Cooking pot mounted");
    load(&mut game, Item::WaterCup, "Water poured into pot");
    load(&mut game, Item::FishMeat, "Ingredient added to pot");
    load(&mut game, Item::Cabbage, "Ingredient added to pot");
    wait(&mut game, 240);
    let progress = game
        .survival()
        .unwrap()
        .campfire(fire)
        .unwrap()
        .progress
        .unwrap();
    assert!(progress > 0.3 && progress < 0.4);
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(
        game.survival().unwrap().campfire(fire).unwrap().progress,
        Some(progress)
    );
    wait(&mut game, 480);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_hot_meal
            .is_none()
    );
    load(&mut game, Item::Bowl, "Meal served");
    assert_eq!(count(&game, Item::FishSoup), 1);
    assert_eq!(count(&game, Item::Cup), 1);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_hot_meal,
        Some(fire)
    );
    let meal = slot(&game, Item::FishSoup);
    action(&mut game, SurvivalAction::Eat(meal), "喝了鱼汤");
    assert_eq!(count(&game, Item::Bowl), 1);
    load(&mut game, Item::Bowl, "The pot has no ready meal");
    store.save(&game).unwrap();
    assert_eq!(store.load().unwrap().unwrap().snapshot(), game.snapshot());
}

#[test]
fn stone_age_camp_boils_water_after_reopening_and_serves_food_into_a_bowl() {
    use engine_core::content::{CAMPFIRE, CAMPFIRE_POT_LIT, CERAMIC_JAR, DIRT};

    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [5.5, 1.0, 3.5];
    fixture.player.yaw = std::f32::consts::PI;
    fixture.player.pitch = -0.6;
    let at_fire = fixture.player;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    fixture
        .sections
        .insert(BlockPosition([0, 0, 0]).split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    let act = |game: &mut Game, action| {
        game.step(Motion::default(), &[Action::Survival(action)])
            .outcomes
    };
    let use_item = |game: &mut Game, item, expected| {
        let at = slot(game, item);
        assert_eq!(
            act(game, SurvivalAction::Load(at)),
            [Outcome::SurvivalMessage(expected)]
        );
    };
    let move_view = |game: &mut Game, player| {
        let mut snapshot = game.snapshot();
        snapshot.player = player;
        *game = Game::restore(snapshot).unwrap();
    };
    let wait = |game: &mut Game, seconds| {
        for _ in 0..seconds * 20 {
            game.step(Motion::default(), &[]);
        }
    };
    for (item, count) in [
        (Item::Stick, 3),
        (Item::Log, 1),
        (Item::Pebble, 1),
        (Item::WaterCup, 10),
        (Item::Waterskin, 1),
        (Item::Bark, 3),
        (Item::FireDrill, 1),
        (Item::CookingRack, 1),
        (Item::CeramicPot, 1),
        (Item::CeramicJar, 1),
        (Item::Wheat, 2),
        (Item::Soybean, 1),
        (Item::Bowl, 1),
        (Item::CoarseSalt, 1),
        (Item::Pork, 1),
        (Item::Beef, 1),
        (Item::StonePick, 1),
    ] {
        let step = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
        assert!(
            matches!(step.outcomes.as_slice(), [Outcome::Control(Ok(_))]),
            "{item:?}"
        );
    }
    let fire = game.aim().unwrap().block.checked_offset([0, 1, 0]).unwrap();
    let stick = slot(&game, Item::Stick);
    act(&mut game, SurvivalAction::Place(stick));
    assert_eq!(count(&game, Item::Stick), 0);
    assert_eq!(game.world().block(fire), Some(CAMPFIRE));
    assert_eq!(game.aim().unwrap().block, fire);
    use_item(
        &mut game,
        Item::Pebble,
        "This item has no use at the campfire",
    );
    use_item(&mut game, Item::WaterCup, "先在火堆上装烤架");
    assert_eq!(count(&game, Item::Pebble), 1);
    assert_eq!(count(&game, Item::WaterCup), 10);
    use_item(&mut game, Item::CookingRack, "蹲下右键装烤架");
    assert_eq!(count(&game, Item::CookingRack), 1);
    mount_cooking_rack(&mut game);
    use_item(
        &mut game,
        Item::WaterCup,
        "Water cup placed on cooking rack",
    );
    use_item(&mut game, Item::Bark, "Campfire tinder added");
    use_item(&mut game, Item::FireDrill, "Campfire lit");
    wait(&mut game, 7);
    let camp = |game: &Game| game.survival().unwrap().campfire(fire).unwrap();
    let before = camp(&game).progress.unwrap();
    assert!(before > 0.25 && before < 0.5);
    assert_eq!(
        act(&mut game, SurvivalAction::Mine(BAG_SIZE - 1)),
        [Outcome::SurvivalMessage("Campfire extinguished")]
    );
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    wait(&mut game, 25);
    assert_eq!(camp(&game).progress, Some(before));
    assert_eq!(count(&game, Item::BoiledWaterCup), 0);
    use_item(&mut game, Item::Bark, "Campfire tinder added");
    use_item(&mut game, Item::FireDrill, "Campfire lit");
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_boiled_water
            .is_none()
    );
    wait(&mut game, 12);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_boiled_water,
        Some(fire)
    );
    assert_eq!(count(&game, Item::BoiledWaterCup), 0);
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_boiled_water,
        Some(fire)
    );
    assert_eq!(
        act(&mut game, SurvivalAction::Load(BAG_SIZE - 1)),
        [Outcome::SurvivalMessage("Food or water taken")]
    );
    assert_eq!(count(&game, Item::BoiledWaterCup), 1);
    assert!(camp(&game).contents[2].is_none());
    assert_eq!(count(&game, Item::CookingRack), 0);
    action(
        &mut game,
        SurvivalAction::Load(BAG_SIZE - 1),
        "Campfire is lit",
    );
    assert_eq!(count(&game, Item::CookingRack), 0);

    use_item(&mut game, Item::Log, "Campfire fuel added");
    let prior_view = game.player();
    let [x, y, z] = fire.0.map(|value| value as f32);
    let mut view = engine_core::Player {
        feet: [x + 0.5, y, z + 2.5],
        yaw: 0.0,
        ..prior_view
    };
    view.pitch = (y + 0.85 - view.eye()[1]).atan2(2.0);
    move_view(&mut game, view);
    assert_eq!(game.aim().unwrap().block, fire);
    action(
        &mut game,
        SurvivalAction::CampfireShortcut(BAG_SIZE - 1),
        "Cooking rack removed",
    );
    assert_eq!(count(&game, Item::CookingRack), 1);
    view.pitch = (y + 0.10 - view.eye()[1]).atan2(1.52);
    move_view(&mut game, view);
    assert_eq!(game.aim().unwrap().block, fire);
    mount_cooking_rack(&mut game);
    assert_eq!(game.aim().unwrap().block, fire);
    assert!(matches!(
        act(&mut game, SurvivalAction::CampfireShortcut(BAG_SIZE - 1)).as_slice(),
        [Outcome::SurvivalMessage("Campfire fuel collected")]
    ));
    assert_eq!(count(&game, Item::CookingRack), 0);
    assert_eq!(count(&game, Item::Log), 1);
    use_item(&mut game, Item::Log, "Campfire fuel added");
    move_view(&mut game, prior_view);
    if !game
        .world()
        .block(fire)
        .is_some_and(engine_core::content::lit_campfire)
    {
        use_item(&mut game, Item::Bark, "Campfire tinder added");
        use_item(&mut game, Item::FireDrill, "Campfire lit");
    }
    use_item(&mut game, Item::CeramicPot, "Cooking pot mounted");
    assert_eq!(game.world().block(fire), Some(CAMPFIRE_POT_LIT));
    for _ in 0..4 {
        use_item(&mut game, Item::WaterCup, "Water poured into pot");
    }
    assert_eq!(count(&game, Item::Cup), 4);
    assert_eq!(camp(&game).contents[2].unwrap().count, 4);
    wait(&mut game, 12);
    assert_eq!(camp(&game).contents[2].unwrap().item, Item::WaterCup);
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    wait(&mut game, 2);
    assert_eq!(camp(&game).contents[2].unwrap().item, Item::BoiledWaterCup);
    for _ in 0..4 {
        use_item(&mut game, Item::Waterskin, "Waterskin filled from pot");
    }
    let bag = slot(&game, Item::Waterskin);
    let water = |game: &Game| {
        game.survival().unwrap().inventory().slots()[bag]
            .unwrap()
            .water_portions()
    };
    assert_eq!(water(&game).amount(), 4);
    assert!(water(&game).is_boiled());
    assert!(camp(&game).contents[2].is_none());

    for _ in 0..2 {
        use_item(&mut game, Item::WaterCup, "Water poured into pot");
    }
    wait(&mut game, 14);
    use_item(&mut game, Item::Waterskin, "The vessel is full");
    assert_eq!(camp(&game).contents[2].unwrap().count, 2);
    let hydration = game.survival().unwrap().hydration();
    assert_eq!(
        act(&mut game, SurvivalAction::DiscardWater(bag)),
        [Outcome::SurvivalMessage("已把水倒掉")]
    );
    assert!(water(&game).is_empty());
    assert_eq!(game.survival().unwrap().hydration(), hydration);
    use_item(&mut game, Item::Waterskin, "Waterskin filled from pot");
    use_item(&mut game, Item::Waterskin, "Waterskin filled from pot");
    assert!(camp(&game).contents[2].is_none());

    use_item(&mut game, Item::WaterCup, "Water poured into pot");
    use_item(&mut game, Item::Wheat, "Ingredient added to pot");
    use_item(&mut game, Item::Soybean, "Ingredient added to pot");
    wait(&mut game, 36);
    use_item(&mut game, Item::Bowl, "Meal served");
    assert_eq!(count(&game, Item::Porridge), 1);
    let meal = slot(&game, Item::Porridge);
    assert_eq!(
        act(&mut game, SurvivalAction::Eat(meal)),
        [Outcome::SurvivalMessage("吃了加豆麦粥")]
    );
    assert_eq!(count(&game, Item::Bowl), 1);

    use_item(&mut game, Item::WaterCup, "Water poured into pot");
    use_item(&mut game, Item::CoarseSalt, "Ingredient added to pot");
    wait(&mut game, 31);
    act(&mut game, SurvivalAction::Load(BAG_SIZE - 1));
    assert_eq!(count(&game, Item::FineSalt), 1);

    use_item(&mut game, Item::WaterCup, "Water poured into pot");
    use_item(&mut game, Item::Beef, "Ingredient added to pot");
    wait(&mut game, 36);
    use_item(&mut game, Item::Bowl, "Meal served");
    let beef_soup = slot(&game, Item::MeatSoup);
    act(&mut game, SurvivalAction::Eat(beef_soup));
    assert_eq!(count(&game, Item::MeatSoup), 0);
    assert_eq!(count(&game, Item::Bowl), 1);

    move_view(
        &mut game,
        engine_core::Player {
            feet: [8.5, 1.0, 3.5],
            ..at_fire
        },
    );
    let position = game.aim().unwrap().block.checked_offset([0, 1, 0]).unwrap();
    let jar = slot(&game, Item::CeramicJar);
    act(&mut game, SurvivalAction::Place(jar));
    assert_eq!(game.world().block(position), Some(CERAMIC_JAR));
    aim_at(&mut game, position.0);
    assert_eq!(
        act(&mut game, SurvivalAction::OpenChest(position)),
        [Outcome::ChestOpened(position)]
    );
    let station = CraftingStation::CeramicJar(position);
    for item in [Item::Wheat, Item::Pork, Item::FineSalt] {
        let input = slot(&game, item);
        action(
            &mut game,
            SurvivalAction::Inventory {
                station,
                action: SlotAction::Quick(InventorySlot::Bag(input)),
            },
            "",
        );
    }
    fn sees(game: &Game) -> &engine_core::Survival {
        game.survival().unwrap()
    }
    assert!(
        sees(&game)
            .stone_age_progress()
            .unwrap()
            .achieved(engine_core::StoneAgeTask::JarWater)
    );
    wait(&mut game, 15);
    assert!(sees(&game).jar_progress(position, game.tick()).is_some());
    gather(
        &mut game,
        position.0,
        CERAMIC_JAR,
        Item::CeramicJar,
        Some(Item::StonePick),
    );
    let carried = sees(&game).inventory().slots()[slot(&game, Item::CeramicJar)].unwrap();
    assert_ne!(
        carried,
        engine_core::content::Stack::new(Item::CeramicJar, 1)
    );

    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    wait(&mut game, 50);
    let other = BlockPosition([10, 1, 6]);
    aim_at(&mut game, [10, 0, 6]);
    let slot = slot(&game, Item::CeramicJar);
    action(&mut game, SurvivalAction::Place(slot), "Block placed");
    let bin = sees(&game).output_bin(other).unwrap();
    assert_eq!(bin.slots().len(), 9);
    let contents: Vec<_> = bin
        .slots()
        .iter()
        .flatten()
        .map(|stack| stack.item)
        .collect();
    assert_eq!(contents, [Item::Wheat, Item::SaltedPork]);
    assert!(sees(&game).jar_progress(other, game.tick()).is_none());
}

#[test]
fn scythe_order_and_same_species_harvest_reopen_with_the_original_lines() {
    use engine_core::{
        CropKind, SeedLine,
        content::{CRAFTING_TABLE, DEGRADED_FARMLAND, DIRT, RIPE_CARROT},
        guide,
    };
    use serde_json::json;

    let station = BlockPosition([7, 1, 11]);
    let center = BlockPosition([5, 2, 6]);
    let neighbor = BlockPosition([6, 2, 6]);
    let young = BlockPosition([4, 2, 6]);
    let higher = BlockPosition([5, 3, 7]);
    let carrot = BlockPosition([5, 2, 5]);
    let far = BlockPosition([7, 2, 6]);
    let wheat = SeedLine::default();
    let selected: SeedLine = serde_json::from_value(json!({
        "crop": "wheat", "selection": 2,
        "parents": {"primary": 5401, "secondary": 5402}
    }))
    .unwrap();
    let plants = [
        (center, wheat, 480, RIPE_CROP),
        (neighbor, selected, 480, RIPE_CROP),
        (young, wheat, 40, CROP),
        (higher, wheat, 480, RIPE_CROP),
        (
            carrot,
            SeedLine::standard(CropKind::Carrot),
            6000,
            RIPE_CARROT,
        ),
        (far, wheat, 480, RIPE_CROP),
    ];
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.tick = 6000;
    fixture.player.feet = [7.5, 1.0, 13.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[station.split().1.offset()] = CRAFTING_TABLE;
    for (at, _, _, state) in plants {
        let soil = at.checked_offset([0, -1, 0]).unwrap();
        blocks[soil.split().1.offset()] = if at == neighbor {
            DEGRADED_FARMLAND + 4
        } else {
            FARMLAND
        };
        blocks[at.split().1.offset()] = state;
    }
    fixture.sections.insert(station.split().0, blocks);
    let mut mode = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    mode["crops"] = json!(
        plants
            .iter()
            .map(|&(at, line, age, _)| { json!({"position": at, "line": line, "age": age}) })
            .collect::<Vec<_>>()
    );
    fixture.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(fixture).unwrap();

    for (item, count) in [(Item::Pebble, 2), (Item::GrassCord, 1), (Item::Stick, 2)] {
        assert!(matches!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count
                })]
            )
            .outcomes
            .as_slice(),
            [Outcome::Control(Ok(_))]
        ));
    }
    aim_at(&mut game, station.0);
    let site = CraftingStation::Table(station);
    let rule = guide::entries(true, None)
        .into_iter()
        .find(|entry| entry.gets(Item::StoneScythe) && entry.transfer_for(site).is_some())
        .expect("the ordinary workbench recipe");
    assert!(rule.transfer_for(CraftingStation::Player).is_none());
    let work = |action| SurvivalAction::Inventory {
        station: site,
        action,
    };
    let take_result = work(SlotAction::Quick(InventorySlot::Result));
    action(
        &mut game,
        work(SlotAction::FillRecipe(rule.transfer_for(site).unwrap())),
        "",
    );
    action(&mut game, take_result, "Workbench order started");
    advance(&mut game, 80);
    aim_at(&mut game, station.0);
    action(&mut game, take_result, "Workbench output taken");
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_scythe_harvest,
        None
    );

    let slot = slot(&game, Item::StoneScythe);
    let durability = |game: &Game| {
        game.survival().unwrap().inventory().slots()[slot]
            .unwrap()
            .remaining_durability()
            .unwrap()
    };
    let full = durability(&game);
    let before_harvest = game.snapshot();
    aim_at(&mut game, center.0);
    action(
        &mut game,
        SurvivalAction::MineTarget {
            slot,
            position: center,
            state: RIPE_CROP,
        },
        "留茬收成已收入背包",
    );
    assert_eq!(durability(&game), full - 2);
    for (at, _, _, old) in plants {
        let expected = if [center, neighbor].contains(&at) {
            CROP
        } else {
            old
        };
        assert_eq!(
            game.world().block(at),
            Some(expected),
            "changed unexpected plot {at:?}"
        );
    }
    assert!(game.survival().unwrap().drops().is_empty());
    assert!((3..=5).contains(&count(&game, Item::Wheat)));
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_scythe_harvest,
        Some(center)
    );

    aim_at(&mut game, center.0);
    action(
        &mut game,
        SurvivalAction::MineTarget {
            slot,
            position: center,
            state: CROP,
        },
        "附近没有可收的同种成熟作物",
    );
    assert_eq!(durability(&game), full - 2);
    action(
        &mut game,
        SurvivalAction::Load(slot),
        "附近没有可收的同种成熟作物",
    );
    assert!(
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .all(|drop| drop.stack.item == Item::Wheat)
    );
    assert_eq!(durability(&game), full - 2);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let loaded = store.load().unwrap().unwrap();
    let save = serde_json::to_value(loaded.snapshot().survival.unwrap()).unwrap();
    for (index, expected) in [(0, wheat), (1, selected)] {
        assert_eq!(save["crops"][index]["line"], json!(expected));
        assert_eq!(save["crops"][index]["age"], json!(0));
    }
    assert_eq!(durability(&loaded), full - 2);
    assert_eq!(
        loaded
            .survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_scythe_harvest,
        Some(center)
    );

    // Switching to whole stalks only succeeds on the original ripe crop, not immediately after a cut.
    let mut stocks = Game::restore(before_harvest).unwrap();
    aim_at(&mut stocks, center.0);
    let sneak = Motion {
        sneak: true,
        ..Motion::default()
    };
    assert_eq!(
        stocks
            .step(sneak, &[Action::Survival(SurvivalAction::Load(slot))])
            .outcomes,
        [Outcome::SurvivalMessage("连秆打捆")]
    );
    assert_eq!(
        stocks
            .survival()
            .unwrap()
            .scythe_selection(slot, center, stocks.world()),
        [center, neighbor]
    );
    advance(&mut stocks, 1);
    aim_at(&mut stocks, center.0);
    action(&mut stocks, SurvivalAction::Load(slot), "麦捆已收入背包");
    action(
        &mut stocks,
        SurvivalAction::MineTarget {
            slot,
            position: center,
            state: RIPE_CROP,
        },
        "Mining target changed",
    );
    assert_eq!(stocks.world().block(center), Some(AIR));
    assert_eq!(stocks.world().block(neighbor), Some(AIR));
    assert_eq!(stocks.world().block(carrot), Some(RIPE_CARROT));
    assert_eq!(durability(&stocks), full - 2);
    assert!(stocks.survival().unwrap().drops().is_empty());
    assert_eq!(count(&stocks, Item::WheatSheaf), 2);
    assert_eq!(count(&stocks, Item::Wheat), 0);
    assert_eq!(count(&stocks, Item::Seeds), 0);
    let selected_bundle = stocks
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| {
            stack.is_some_and(|stack| {
                stack.item == Item::WheatSheaf && stack.details().any(|detail| {
            matches!(detail, engine_core::content::ItemDetail::CropLine(line) if line == selected)
        })
            })
        })
        .unwrap();
    let hand = |action| SurvivalAction::Inventory {
        station: CraftingStation::Player,
        action,
    };
    action(
        &mut stocks,
        hand(SlotAction::Click(
            InventorySlot::Bag(selected_bundle),
            false,
        )),
        "",
    );
    action(
        &mut stocks,
        hand(SlotAction::Click(InventorySlot::Grid(1), false)),
        "",
    );
    action(
        &mut stocks,
        hand(SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut stocks, 47);
    store.save(&stocks).unwrap();
    stocks = store.load().unwrap().unwrap();
    assert_eq!(count(&stocks, Item::Wheat), 0);
    assert_eq!(count(&stocks, Item::LongStraw), 0);
    advance(&mut stocks, 60);
    action(
        &mut stocks,
        hand(SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );
    assert_eq!(count(&stocks, Item::WheatSheaf), 1);
    assert!((1..=2).contains(&count(&stocks, Item::ChaffedWheat)));
    assert_eq!(count(&stocks, Item::Seeds), 1);
    assert_eq!(count(&stocks, Item::LongStraw), 1);
    assert!(
        stocks
            .survival()
            .unwrap()
            .inventory()
            .slots()
            .contains(&Some(engine_core::content::Stack::seeds(selected, 1),))
    );
    let progress = stocks.survival().unwrap().stone_age_progress().unwrap();
    assert_eq!(progress.first_wheat_sheaf, Some(center));
    assert!(progress.first_wheat_threshed.is_some());
    assert_eq!(progress.first_powered_product, None);
}

#[test]
fn cotton_ginning_reopens_mid_order_and_replants_the_same_line() {
    use engine_core::{
        CropKind, SeedLine,
        content::{COTTON_CROP, DIRT, RIPE_COTTON},
        guide,
    };
    use serde_json::json;

    let source = BlockPosition([5, 2, 6]);
    let soil = BlockPosition([7, 1, 6]);
    let line: SeedLine = serde_json::from_value(json!({
        "crop": "cotton",
        "selection": 2,
        "parents": {"primary": 3000, "secondary": 3001}
    }))
    .unwrap();
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.tick = 6_000;
    fixture.player.feet = [8.5, 1.0, 10.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    for (at, state) in [
        (source, RIPE_COTTON),
        (BlockPosition([5, 1, 6]), FARMLAND),
        (soil, DIRT),
    ] {
        blocks[at.split().1.offset()] = state;
    }
    fixture.sections.insert(source.split().0, blocks);
    let mut mode = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    mode["crops"] = json!([{"position": source, "age": 6_000, "line": line}]);
    fixture.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(fixture).unwrap();

    gather(&mut game, source.0, RIPE_COTTON, Item::CottonBoll, None);
    let bolls = count(&game, Item::CottonBoll);
    assert!((2..=4).contains(&bolls));
    assert_eq!(count(&game, Item::Seeds), 0);
    let station = CraftingStation::Player;
    let recipe = guide::entries(true, None)
        .into_iter()
        .find(|entry| entry.gets(Item::CottonLint) && entry.uses(Item::CottonBoll))
        .and_then(|entry| entry.transfer_for(station))
        .expect("cotton processing has an actual fillable recipe");
    let work = |action| SurvivalAction::Inventory { station, action };
    action(&mut game, work(SlotAction::FillRecipe(recipe)), "");
    action(
        &mut game,
        work(SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut game, 13);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    advance(&mut game, 40);
    action(
        &mut game,
        work(SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );
    assert_eq!(count(&game, Item::CottonBoll), bolls - 1);
    assert_eq!(count(&game, Item::CottonLint), 1);
    assert_eq!(count(&game, Item::Seeds), 2);
    let seeds = slot(&game, Item::Seeds);
    assert_eq!(
        game.survival().unwrap().inventory().slots()[seeds]
            .unwrap()
            .seed_line(),
        Some(line)
    );

    assert!(matches!(
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item: Item::Hoe,
                count: 1
            })]
        )
        .outcomes
        .as_slice(),
        [Outcome::Control(Ok(_))]
    ));
    aim_at(&mut game, soil.0);
    let hoe = slot(&game, Item::Hoe);
    action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    action(&mut game, SurvivalAction::Sow(seeds), "Seeds planted");
    let plant = soil.checked_offset([0, 1, 0]).unwrap();
    assert_eq!(game.world().block(plant), Some(COTTON_CROP));
    assert_eq!(count(&game, Item::Seeds), 1);
    let growth = serde_json::to_value(game.snapshot().survival.unwrap()).unwrap();
    assert_eq!(growth["crops"][0]["line"], json!(line));
    assert_eq!(
        engine_core::crop_stage_for_block(COTTON_CROP),
        Some((CropKind::Cotton, 0))
    );
}

#[test]
fn textile_and_sugar_orders_use_real_crops_tools_fire_and_saved_work() {
    use engine_core::{
        content::{
            ADVANCED_WORKBENCH, DIRT, SPRING, WILD_COTTON, WILD_SUGAR_CANE, wooden_press_filter,
        },
        guide,
    };

    let advanced = BlockPosition([11, 1, 11]);
    let loom = BlockPosition([7, 1, 6]);
    let press = BlockPosition([10, 1, 6]);
    let fire = BlockPosition([13, 1, 5]);
    let cotton = [[2, 1, 4], [2, 1, 7]];
    let cane = [2, 1, 10];
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [8.5, 1.0, 10.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    for (at, state) in [
        (advanced, ADVANCED_WORKBENCH),
        (BlockPosition(cotton[0]), WILD_COTTON),
        (BlockPosition(cotton[1]), WILD_COTTON),
        (BlockPosition(cane), WILD_SUGAR_CANE),
        (BlockPosition([3, 0, 10]), SPRING),
    ] {
        blocks[at.split().1.offset()] = state;
    }
    fixture.sections.insert(advanced.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();

    for (item, count) in [
        (Item::Stick, 12),
        (Item::Pebble, 2),
        (Item::GrassCord, 5),
        (Item::Lumber, 12),
        (Item::StoneKnife, 1),
        (Item::StoneHammer, 1),
        (Item::CookingRack, 1),
        (Item::CeramicPot, 1),
        (Item::Cup, 2),
        (Item::WaterCup, 1),
        (Item::Bark, 2),
        (Item::FireDrill, 1),
        (Item::Strawberry, 1),
        (Item::Peanut, 4),
    ] {
        assert!(matches!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count
                })],
            )
            .outcomes
            .as_slice(),
            [Outcome::Control(Ok(_))]
        ));
    }
    let order_action = |station, action| SurvivalAction::Inventory { station, action };
    let open_order = |game: &mut Game, station: CraftingStation, product| {
        if let Some(at) = station.bench_position() {
            aim_at(game, at.0);
        }
        let recipe = guide::entries(true, None)
            .iter()
            .filter(|rule| rule.gets(product))
            .find_map(|rule| rule.transfer_for(station))
            .expect("real T1 order must be fillable");
        action(
            game,
            order_action(station, SlotAction::FillRecipe(recipe)),
            "",
        );
        action(
            game,
            order_action(station, SlotAction::Quick(InventorySlot::Result)),
            "Workbench order started",
        );
        let work = game.survival().unwrap().craft_order(station).unwrap();
        let primary = if product == Item::CottonLint {
            Item::Seeds
        } else {
            product
        };
        assert_eq!(work.planned_result().unwrap().item, primary);
        work.duration()
    };
    let take_order = |game: &mut Game, station: CraftingStation| {
        if let Some(at) = station.bench_position() {
            aim_at(game, at.0);
        }
        action(
            game,
            order_action(station, SlotAction::Quick(InventorySlot::Result)),
            "Workbench output taken",
        );
    };
    let craft_one = |game: &mut Game, station, product| {
        let duration = open_order(game, station, product);
        advance(game, duration);
        take_order(game, station);
        duration
    };
    let use_at = |game: &mut Game, position: BlockPosition, item, expected| {
        aim_at(game, position.0);
        let item_slot = slot(game, item);
        action(game, SurvivalAction::Load(item_slot), expected);
    };
    let place_at = |game: &mut Game, position: BlockPosition, item| {
        aim_at(game, position.checked_offset([0, -1, 0]).unwrap().0);
        let item_slot = slot(game, item);
        action(game, SurvivalAction::Place(item_slot), "Block placed");
    };

    let pocket = CraftingStation::Player;
    let table = CraftingStation::AdvancedTable(advanced);
    for source in cotton {
        gather(&mut game, source, WILD_COTTON, Item::CottonBoll, None);
        craft_one(&mut game, pocket, Item::CottonLint);
    }
    assert_eq!(count(&game, Item::CottonLint), 2);
    assert_eq!(count(&game, Item::Seeds), 4);
    craft_one(&mut game, table, Item::HandSpindle);
    for _ in 0..2 {
        assert_eq!(craft_one(&mut game, table, Item::CottonThread), 80);
    }
    assert_eq!(count(&game, Item::CottonLint), 0);
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::CloseInventory)],
    );
    let spindle = slot(&game, Item::HandSpindle);
    assert_eq!(
        game.survival().unwrap().inventory().slots()[spindle]
            .unwrap()
            .remaining_durability(),
        Some(46)
    );
    for (at, item) in [(loom, Item::WoodenLoom), (press, Item::WoodenPress)] {
        craft_one(&mut game, table, item);
        place_at(&mut game, at, item);
    }
    let loom = CraftingStation::bench(loom, game.world().block(loom).unwrap()).unwrap();
    assert_eq!(craft_one(&mut game, loom, Item::CottonCloth), 120);
    assert_eq!(count(&game, Item::CottonThread), 0);
    craft_one(&mut game, table, Item::FilterCloth);

    gather(&mut game, cane, WILD_SUGAR_CANE, Item::SugarCane, None);
    assert_eq!(count(&game, Item::SugarCane), 2);
    let bare = CraftingStation::WoodenPress(press, false);
    assert_eq!(open_order(&mut game, bare, Item::CaneJuiceCup), 120);
    use_at(&mut game, press, Item::FilterCloth, "请先收完木榨工单");
    assert_eq!(
        wooden_press_filter(game.world().block(press).unwrap()),
        Some(false)
    );
    assert_eq!(count(&game, Item::FilterCloth), 1);
    advance(&mut game, 120);
    take_order(&mut game, bare);
    assert_eq!(count(&game, Item::CaneFiber), 0);
    assert_eq!(count(&game, Item::CaneJuiceCup), 1);

    use_at(&mut game, press, Item::FilterCloth, "滤布已装入木榨");
    assert_eq!(count(&game, Item::FilterCloth), 0);
    let filtered = CraftingStation::WoodenPress(press, true);
    assert_eq!(open_order(&mut game, filtered, Item::CaneJuiceCup), 120);
    advance(&mut game, 37);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    let snapshot = game.snapshot();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    assert_eq!(game.snapshot(), snapshot);
    assert_eq!(
        wooden_press_filter(game.world().block(press).unwrap()),
        Some(true)
    );
    advance(&mut game, 120);
    take_order(&mut game, filtered);
    assert_eq!(count(&game, Item::CaneFiber), 1);
    assert_eq!(count(&game, Item::CaneJuiceCup), 2);
    assert_eq!(count(&game, Item::SugarCane), 0);
    assert_eq!(count(&game, Item::Cup), 0);

    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::Log,
            count: 1,
        })],
    );
    place_at(&mut game, fire, Item::Stick);
    use_at(&mut game, fire, Item::Log, "Campfire fuel added");
    aim_at(&mut game, fire.0);
    mount_cooking_rack(&mut game);
    use_at(&mut game, fire, Item::CeramicPot, "Cooking pot mounted");
    use_at(&mut game, fire, Item::CaneJuiceCup, "蔗汁已倒入陶锅");
    assert_eq!(count(&game, Item::Cup), 1);
    assert_eq!(count(&game, Item::CaneJuiceCup), 1);
    let cooking = |game: &Game| {
        game.survival()
            .unwrap()
            .campfire_progress(fire, game.tick(), 0.0)
            .unwrap()
    };
    assert_eq!(cooking(&game), 0.0);
    advance(&mut game, 200);
    assert_eq!(cooking(&game), 0.0);
    use_at(&mut game, fire, Item::Bark, "Campfire tinder added");
    use_at(&mut game, fire, Item::FireDrill, "Campfire lit");
    advance(&mut game, 200);
    let heated = cooking(&game);
    assert!((0.20..0.28).contains(&heated));
    aim_at(&mut game, fire.0);
    action(&mut game, SurvivalAction::Mine(0), "Campfire extinguished");
    let paused = cooking(&game);
    assert!((paused - heated).abs() <= 1.0 / 44.0);
    advance(&mut game, 200);
    assert_eq!(cooking(&game), paused);
    let snapshot = game.snapshot();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    assert_eq!(game.snapshot(), snapshot);
    use_at(&mut game, fire, Item::Bark, "Campfire tinder added");
    use_at(&mut game, fire, Item::FireDrill, "Campfire lit");
    advance(&mut game, 560);
    assert!((0.82..1.0).contains(&cooking(&game)));
    aim_at(&mut game, fire.0);
    action(&mut game, SurvivalAction::Mine(0), "Campfire extinguished");
    let empty_slot = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(Option::is_none)
        .unwrap();
    action(&mut game, SurvivalAction::Load(empty_slot), "粗糖正在冷却");
    assert_eq!(count(&game, Item::RawSugar), 0);

    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    advance(&mut game, 160);
    aim_at(&mut game, fire.0);
    action(&mut game, SurvivalAction::Load(empty_slot), "已取出粗糖");
    assert_eq!(count(&game, Item::RawSugar), 1);
    craft_one(&mut game, table, Item::SugaredStrawberries);
    assert_eq!(count(&game, Item::RawSugar), 0);
    assert_eq!(count(&game, Item::Strawberry), 0);
    let dessert = slot(&game, Item::SugaredStrawberries);
    action(
        &mut game,
        SurvivalAction::Eat(dessert),
        "Sugared strawberries eaten",
    );
    assert_eq!(count(&game, Item::SugaredStrawberries), 0);

    craft_one(
        &mut game,
        CraftingStation::AdvancedTable(advanced),
        Item::FiberPaper,
    );
    assert_eq!(count(&game, Item::CaneFiber), 0);
    assert_eq!(count(&game, Item::FiberPaper), 1);
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::CloseInventory)],
    );
    assert_eq!(count(&game, Item::Cup), 2);
    aim_at(&mut game, press.0);
    let empty_slot = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(Option::is_none)
        .unwrap();
    let motion = Motion {
        sneak: true,
        ..Motion::default()
    };
    game.step(motion, &[]);
    assert_eq!(
        game.step(
            motion,
            &[Action::Survival(SurvivalAction::Load(empty_slot))]
        )
        .outcomes,
        [Outcome::SurvivalMessage("已取回滤布")]
    );
    assert_eq!(
        wooden_press_filter(game.world().block(press).unwrap()),
        Some(false)
    );
    assert_eq!(count(&game, Item::FilterCloth), 1);

    let oil_rule = guide::entries(true, None)
        .into_iter()
        .find(|entry| entry.gets(Item::PeanutOil) && entry.uses(Item::Peanut))
        .unwrap();
    assert_eq!(oil_rule.transfer_for(bare), None);
    assert!(oil_rule.transfer_for(filtered).is_some());
    assert!(oil_rule.gets(Item::PeanutOilCake));
    for (index, item) in [Item::Peanut, Item::Cup].into_iter().enumerate() {
        let source = slot(&game, item);
        aim_at(&mut game, press.0);
        action(
            &mut game,
            order_action(bare, SlotAction::Click(InventorySlot::Bag(source), true)),
            "",
        );
        aim_at(&mut game, press.0);
        action(
            &mut game,
            order_action(bare, SlotAction::Click(InventorySlot::Grid(index), false)),
            "",
        );
    }
    assert_eq!(game.survival().unwrap().crafting().result(bare), None);
    action(&mut game, SurvivalAction::CloseInventory, "");
    assert_eq!(count(&game, Item::Peanut), 4);
    assert_eq!(count(&game, Item::Cup), 2);

    use_at(&mut game, press, Item::FilterCloth, "滤布已装入木榨");
    assert_eq!(open_order(&mut game, filtered, Item::PeanutOil), 120);
    advance(&mut game, 43);
    let reserved = game
        .survival()
        .unwrap()
        .craft_order(filtered)
        .unwrap()
        .clone();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    assert_eq!(
        game.survival().unwrap().craft_order(filtered),
        Some(&reserved)
    );
    advance(&mut game, 120);
    take_order(&mut game, filtered);
    assert_eq!(count(&game, Item::Peanut), 0);
    assert_eq!(count(&game, Item::Cup), 1);
    assert_eq!(count(&game, Item::PeanutOil), 1);
    assert_eq!(count(&game, Item::PeanutOilCake), 1);
    assert_eq!(count(&game, Item::CaneFiber), 0);
    assert_eq!(
        wooden_press_filter(game.world().block(press).unwrap()),
        Some(true)
    );

    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    assert_eq!(progress.first_peanut_oil, Some(press));
    assert!(progress.first_cotton_thread.is_some());
    assert_eq!(progress.first_woven_cloth, loom.bench_position());
    assert_eq!(progress.first_installed_filter, Some(press));
    assert_eq!(progress.first_cane_juice, Some(press));
    assert_eq!(progress.first_raw_sugar, Some(fire));
    assert_eq!(progress.first_fiber_paper, Some(advanced));
}

#[test]
fn sugar_cane_stem_plants_only_beside_real_water_and_regrows_after_harvest() {
    use engine_core::content::{
        DIRT, RIPE_SUGAR_CANE, SAND, SPRING, SUGAR_CANE_CROP, WILD_SUGAR_CANE,
    };

    let wild = BlockPosition([5, 1, 6]);
    let dry = BlockPosition([8, 0, 9]);
    let soil = BlockPosition([5, 0, 9]);
    let plant = soil.checked_offset([0, 1, 0]).unwrap();
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [8.5, 1.0, 10.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    for (at, state) in [
        (wild, WILD_SUGAR_CANE),
        (BlockPosition([6, 0, 6]), SPRING),
        (BlockPosition([6, 0, 9]), SPRING),
        (soil, SAND),
    ] {
        blocks[at.split().1.offset()] = state;
    }
    fixture.sections.insert(wild.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    gather(&mut game, wild.0, WILD_SUGAR_CANE, Item::SugarCane, None);
    assert_eq!(game.world().block(wild), Some(SUGAR_CANE_CROP));
    assert_eq!(count(&game, Item::SugarCane), 2);
    assert_eq!(count(&game, Item::Seeds), 0);

    aim_at(&mut game, dry.0);
    let held = slot(&game, Item::SugarCane);
    action(
        &mut game,
        SurvivalAction::Sow(held),
        "Sugar cane needs soil beside water",
    );
    assert_eq!(count(&game, Item::SugarCane), 2);
    aim_at(&mut game, soil.0);
    action(&mut game, SurvivalAction::Sow(held), "Seeds planted");
    assert_eq!(count(&game, Item::SugarCane), 1);
    assert_eq!(game.world().block(plant), Some(SUGAR_CANE_CROP));

    advance(&mut game, 2_400);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    advance(&mut game, 3_600);
    gather(&mut game, plant.0, RIPE_SUGAR_CANE, Item::SugarCane, None);
    assert_eq!(game.world().block(plant), Some(SUGAR_CANE_CROP));
    assert!((3..=5).contains(&count(&game, Item::SugarCane)));
    gather(&mut game, soil.0, SAND, Item::Sand, None);
    assert_eq!(game.world().block(plant), Some(AIR));
    store.save(&game).unwrap();
    assert!(store.load().unwrap().is_some());
}

#[test]
fn t1_stove_crafts_and_boils_a_batch_that_a_waterskin_keeps_through_reopen() {
    use engine_core::content::{CRAFTING_TABLE, DIRT, SPRING, lit_campfire, stove_has_pot};

    let table = BlockPosition([3, 1, 6]);
    let stove = BlockPosition([5, 1, 6]);
    let source = BlockPosition([8, 1, 5]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [5.5, 1.0, 3.5];
    let mut mode = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    mode["nutrition"]["water"] = serde_json::json!(8);
    fixture.survival = Some(serde_json::from_value(mode).unwrap());
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[table.split().1.offset()] = CRAFTING_TABLE;
    blocks[source.split().1.offset()] = SPRING;
    fixture.sections.insert(stove.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [
        (Item::Stone, 7),
        (Item::LeatherStrip, 2),
        (Item::GrassCord, 1),
        (Item::Stick, 1),
        (Item::Log, 1),
        (Item::Bark, 1),
        (Item::FireDrill, 1),
        (Item::CeramicPot, 1),
        (Item::WoodenBucket, 1),
        (Item::Cup, 1),
        (Item::Wheat, 1),
        (Item::Bowl, 1),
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
            [Outcome::Control(Ok(item.label()))]
        );
    }

    let guides = engine_core::guide::entries(true, None);
    for (item, station) in [
        (Item::StoneStove, CraftingStation::Table(table)),
        (Item::Waterskin, CraftingStation::Player),
    ] {
        aim_at(&mut game, table.0);
        let recipe = guides
            .iter()
            .find_map(|rule| {
                rule.gets(item)
                    .then(|| rule.transfer_for(station))
                    .flatten()
            })
            .expect("crafting guide supplies the actual recipe");
        let apply = |game: &mut Game, event, message| {
            action(
                game,
                SurvivalAction::Inventory {
                    station,
                    action: event,
                },
                message,
            );
        };
        apply(&mut game, SlotAction::FillRecipe(recipe), "");
        apply(
            &mut game,
            SlotAction::Quick(InventorySlot::Result),
            "Workbench order started",
        );
        advance(&mut game, 80);
        aim_at(&mut game, table.0);
        apply(
            &mut game,
            SlotAction::Quick(InventorySlot::Result),
            "Workbench output taken",
        );
    }

    aim_at(&mut game, [5, 0, 6]);
    assert_eq!(game.aim().unwrap().face, [0, 1, 0]);
    let stove_slot = slot(&game, Item::StoneStove);
    action(&mut game, SurvivalAction::Place(stove_slot), "Block placed");
    aim_at(&mut game, stove.0);
    let use_item = |game: &mut Game, item, expected| {
        let held = slot(game, item);
        action(game, SurvivalAction::Load(held), expected);
    };
    use_item(&mut game, Item::CeramicPot, "Cooking pot mounted");
    assert!(game.world().block(stove).is_some_and(stove_has_pot));

    let mut by_source = game.snapshot();
    let [x, _, z] = source.0;
    by_source.player.feet = [x as f32 + 0.5, 1.0, z as f32 + 2.5];
    by_source.player.yaw = 0.0;
    by_source.player.pitch = -0.43;
    game = Game::restore(by_source).unwrap();
    assert_eq!(game.water_target(), Some(source));
    use_item(&mut game, Item::WoodenBucket, "木提桶已装满水");
    assert_eq!(game.world().block(source), Some(AIR));
    aim_at(&mut game, stove.0);
    use_item(&mut game, Item::WoodenBucket, "Water poured into pot");
    let held =
        |game: &Game, item| game.survival().unwrap().inventory().slots()[slot(game, item)].unwrap();
    assert_eq!(held(&game, Item::WoodenBucket).bucket_water(), 40);
    let pot = |game: &Game| {
        game.survival()
            .unwrap()
            .campfire(stove)
            .unwrap()
            .stove_pot
            .unwrap()
    };
    assert_eq!(pot(&game).water.amount(), 6);
    assert!(!pot(&game).water.is_boiled());

    use_item(&mut game, Item::Log, "Campfire fuel added");
    use_item(&mut game, Item::Bark, "Campfire tinder added");
    use_item(&mut game, Item::FireDrill, "Campfire lit");
    assert!(game.world().block(stove).is_some_and(lit_campfire));
    let progress = |game: &Game| {
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .clone()
    };
    advance(&mut game, 240);
    assert!(!progress(&game).achieved(engine_core::StoneAgeTask::T0Waterskin));
    assert!(progress(&game).first_stove_job.is_none());
    let path = Scratch::new();
    let mut store = WorldStore::open(&path.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(pot(&game).water.amount(), 6);
    advance(&mut game, 440);
    assert!(pot(&game).water.is_boiled());
    assert_eq!(progress(&game).first_stove_job, Some(stove));

    aim_at(&mut game, stove.0);
    for remaining in (2..6).rev() {
        use_item(&mut game, Item::Waterskin, "Waterskin filled from pot");
        assert_eq!(pot(&game).water.amount(), remaining);
    }
    use_item(&mut game, Item::Waterskin, "The vessel is full");
    assert_eq!(pot(&game).water.amount(), 2);
    let skin = slot(&game, Item::Waterskin);
    assert_eq!(held(&game, Item::Waterskin).water_portions().amount(), 4);
    action(&mut game, SurvivalAction::Eat(skin), "Boiled water drunk");
    assert!(progress(&game).drank_from_waterskin);
    assert!(progress(&game).achieved(engine_core::StoneAgeTask::T0Waterskin));
    let saved = held(&game, Item::Waterskin);
    assert_eq!(saved.water_portions().amount(), 3);
    assert!(saved.water_portions().is_boiled());
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(held(&game, Item::Waterskin), saved);
    aim_at(&mut game, stove.0);
    use_item(&mut game, Item::Wheat, "Ingredient added to pot");
    advance(&mut game, 720);
    aim_at(&mut game, stove.0);
    use_item(&mut game, Item::Bowl, "Meal served");
    assert_eq!(count(&game, Item::Porridge), 1);
    use_item(&mut game, Item::Cup, "Cup filled from pot");
    assert_eq!(count(&game, Item::BoiledWaterCup), 1);
    assert!(pot(&game).water.is_empty());
}

#[test]
fn stone_age_waters_wheat_by_hand_and_reopens_a_short_sleep_without_losing_growth() {
    use engine_core::{
        SleepHours, TICK_INTERVAL,
        content::{DIRT, SPRING, STRAW_BED, farmland_moisture},
    };

    let soil = BlockPosition([7, 1, 7]);
    let plant = BlockPosition([7, 2, 7]);
    let bed = BlockPosition([10, 1, 10]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [8.5, 1.0, 10.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    for (at, state) in [
        (soil, DIRT),
        (BlockPosition([6, 1, 7]), SPRING),
        (bed, STRAW_BED),
        (BlockPosition([10, 1, 9]), STRAW_BED + 1),
    ] {
        blocks[at.split().1.offset()] = state;
    }
    fixture.sections.insert(soil.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    for item in [Item::Hoe, Item::Seeds, Item::WaterCup] {
        assert!(matches!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count: 1
                })]
            )
            .outcomes
            .as_slice(),
            [Outcome::Control(Ok(_))]
        ));
    }

    aim_at(&mut game, soil.0);
    let hoe = slot(&game, Item::Hoe);
    action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    let seeds = slot(&game, Item::Seeds);
    action(&mut game, SurvivalAction::Sow(seeds), "Seeds planted");
    advance(&mut game, 1200);
    let moisture = |game: &Game| farmland_moisture(game.world().block(soil).unwrap()).unwrap();
    let growth = |game: &Game| game.survival().unwrap().crop_growth_at(plant).unwrap();
    assert_eq!(moisture(&game), 4);
    assert!(growth(&game) > 0.3 && growth(&game) < 0.4);

    aim_at(&mut game, plant.0);
    let cup = slot(&game, Item::WaterCup);
    action(&mut game, SurvivalAction::Load(cup), "已浇湿耕地");
    assert_eq!(moisture(&game), 5);
    assert_eq!(count(&game, Item::WaterCup), 0);
    assert_eq!(count(&game, Item::Cup), 1);

    let mut in_front_of_bed = game.snapshot();
    in_front_of_bed.player.feet = [10.5, 1.0, 13.5];
    in_front_of_bed.player.yaw = 0.0;
    in_front_of_bed.player.pitch = -0.44;
    in_front_of_bed.player.vertical_speed = 0.0;
    in_front_of_bed.player.horizontal_motion = [0.0; 2];
    game = Game::restore(in_front_of_bed).unwrap();
    assert_eq!(game.aim().map(|hit| hit.block), Some(bed));
    action(
        &mut game,
        SurvivalAction::Sleep(SleepHours::Two),
        "Resting in the straw bed",
    );
    advance(&mut game, 349);
    assert_eq!(game.tick_interval(), TICK_INTERVAL / 20);
    let before = game.snapshot();
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    assert_eq!(reopened.snapshot(), before);
    let wake = reopened
        .survival()
        .unwrap()
        .sleep_session()
        .unwrap()
        .wake_at;
    let remaining = (wake - reopened.tick()) as u16;
    advance(&mut reopened, remaining);
    assert!(reopened.survival().unwrap().sleep_session().is_none());
    assert_eq!(reopened.world().block(plant), Some(RIPE_CROP));
    assert_eq!(moisture(&reopened), 4);
    gather(&mut reopened, plant.0, RIPE_CROP, Item::Wheat, None);
    assert!((2..=3).contains(&count(&reopened, Item::Wheat)));
    collect_ground(&mut reopened, plant.0, Item::Seeds, 0);
    assert_eq!(count(&reopened, Item::Seeds), 2);
}

#[test]
fn stone_age_short_sleep_resumes_after_sqlite_and_advances_placed_clay() {
    use engine_core::{
        Player, SleepHours, StatusKind, TICK_INTERVAL,
        content::{CAMPFIRE_LIT, DIRT, DRY_JAR_BLOCK, WET_JAR_BLOCK, straw_bed},
    };

    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [5.5, 1.0, 3.5];
    fixture.player.yaw = std::f32::consts::PI;
    fixture.player.pitch = -0.58;
    let at_bed = fixture.player;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
            blocks[BlockPosition([x, 3, z]).split().1.offset()] = DIRT;
        }
    }
    fixture
        .sections
        .insert(BlockPosition([0, 0, 0]).split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    let act = |game: &mut Game, action| {
        game.step(Motion::default(), &[Action::Survival(action)])
            .outcomes
    };
    let move_view = |game: &mut Game, player| {
        let mut snapshot = game.snapshot();
        snapshot.player = player;
        *game = Game::restore(snapshot).unwrap();
    };
    let wait = |game: &mut Game, ticks| {
        for _ in 0..ticks {
            game.step(Motion::default(), &[]);
        }
    };
    let status = |game: &Game, kind| {
        game.survival()
            .unwrap()
            .active_statuses(game.tick())
            .any(|status| status.kind == kind)
    };

    wait(&mut game, 17_999);
    assert!(!status(&game, StatusKind::Tired));
    wait(&mut game, 1);
    assert!(status(&game, StatusKind::Tired));
    wait(&mut game, 10_000);
    assert!(!status(&game, StatusKind::Tired));
    assert!(status(&game, StatusKind::Exhausted));
    assert_eq!(
        game.survival()
            .unwrap()
            .mining_ticks(STONE, Some(Item::StonePick)),
        15
    );

    for (item, count) in [
        (Item::StrawBed, 1),
        (Item::WetJar, 1),
        (Item::Stick, 3),
        (Item::Bark, 1),
        (Item::FireDrill, 1),
    ] {
        let step = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
        assert!(matches!(
            step.outcomes.as_slice(),
            [Outcome::Control(Ok(_))]
        ));
    }
    let foot = game.aim().unwrap().block.checked_offset([0, 1, 0]).unwrap();
    let bed = slot(&game, Item::StrawBed);
    assert_eq!(
        act(&mut game, SurvivalAction::Place(bed)),
        [Outcome::SurvivalMessage("Block placed")]
    );
    let head = foot.checked_offset([0, 0, 1]).unwrap();
    assert_eq!(
        straw_bed(game.world().block(foot).unwrap()),
        Some((2, false))
    );
    assert_eq!(
        straw_bed(game.world().block(head).unwrap()),
        Some((2, true))
    );

    move_view(
        &mut game,
        Player {
            feet: [8.5, 1.0, 3.5],
            ..at_bed
        },
    );
    let jar = game.aim().unwrap().block.checked_offset([0, 1, 0]).unwrap();
    let jar_slot = slot(&game, Item::WetJar);
    act(&mut game, SurvivalAction::Place(jar_slot));
    assert_eq!(game.world().block(jar), Some(WET_JAR_BLOCK));

    move_view(
        &mut game,
        Player {
            feet: [3.5, 1.0, 3.5],
            ..at_bed
        },
    );
    let fire = game.aim().unwrap().block.checked_offset([0, 1, 0]).unwrap();
    let fuel = slot(&game, Item::Stick);
    act(&mut game, SurvivalAction::Place(fuel));
    for item in [Item::Bark, Item::FireDrill] {
        let held = slot(&game, item);
        act(&mut game, SurvivalAction::Load(held));
    }
    assert_eq!(game.world().block(fire), Some(CAMPFIRE_LIT));

    move_view(&mut game, at_bed);
    assert_eq!(game.aim().unwrap().block, foot);
    let set_burning = |game: &mut Game| {
        let mut snapshot = game.snapshot();
        let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
        mode["vitals"]["burn_left"] = serde_json::json!(12);
        mode["vitals"]["burn_wait"] = serde_json::json!(0);
        snapshot.survival = Some(serde_json::from_value(mode).unwrap());
        *game = Game::restore(snapshot).unwrap();
    };
    set_burning(&mut game);
    let health = game.survival().unwrap().health();
    let awake_before = game.survival().unwrap().awake_ticks();
    let started = game.tick() + 1;
    assert_eq!(
        act(&mut game, SurvivalAction::Sleep(SleepHours::Two)),
        [Outcome::SurvivalMessage("Resting in the straw bed")]
    );
    assert_eq!(game.tick_interval(), TICK_INTERVAL / 20);
    assert_eq!(game.survival().unwrap().health(), health);
    let position = game.player().feet;
    wait(&mut game, 229);
    game.step(
        Motion {
            forward: 1.0,
            jump: true,
            ..Motion::default()
        },
        &[],
    );
    assert_eq!(game.player().feet, position);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(game.tick_interval(), TICK_INTERVAL / 20);
    assert_eq!(game.survival().unwrap().health(), health);
    let sleep = game.survival().unwrap().sleep_session().unwrap();
    assert_eq!((sleep.started_at, sleep.wake_at), (started, started + 2000));
    let elapsed = (game.tick() - started) as u32;
    assert_eq!(
        act(&mut game, SurvivalAction::Wake),
        [Outcome::SurvivalMessage("Woke up")]
    );
    assert_eq!(
        game.survival().unwrap().awake_ticks(),
        awake_before - 9 * elapsed + 1
    );
    assert_eq!(game.tick_interval(), TICK_INTERVAL);

    move_view(&mut game, at_bed);
    assert_eq!(
        act(&mut game, SurvivalAction::Sleep(SleepHours::Four)),
        [Outcome::SurvivalMessage("Resting in the straw bed")]
    );
    let wake_at = game.survival().unwrap().sleep_session().unwrap().wake_at;
    let remaining = wake_at - game.tick();
    let water_before = game.survival().unwrap().hydration();
    let food_before = game.survival().unwrap().food();
    wait(&mut game, remaining - 1);
    set_burning(&mut game);
    assert!(game.survival().unwrap().sleep_session().is_some());
    assert_eq!(game.step(Motion::default(), &[]).damage, None);
    assert_eq!(game.survival().unwrap().health(), health);
    assert_eq!(game.tick(), wake_at);
    assert!(game.survival().unwrap().sleep_session().is_none());
    assert!(game.survival().unwrap().hydration() >= water_before.saturating_sub(1));
    assert!(game.survival().unwrap().food() >= food_before - 3.0);
    assert_eq!(game.survival().unwrap().awake_ticks(), 0);
    assert_eq!(game.world().block(jar), Some(DRY_JAR_BLOCK));
    assert_ne!(game.world().block(fire), Some(CAMPFIRE_LIT));
    move_view(&mut game, at_bed);
    act(&mut game, SurvivalAction::Mine(BAG_SIZE - 1));
    assert_eq!(game.world().block(foot), Some(AIR));
    assert_eq!(game.world().block(head), Some(AIR));
    assert_eq!(
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .filter(|drop| drop.stack.item == Item::StrawBed)
            .count(),
        1
    );
}

#[test]
fn stone_age_immersion_and_heat_survive_sqlite() {
    use engine_core::{
        Player, StatusKind, WORLD_DAY_TICKS,
        content::{CAMPFIRE_LIT, DIRT, SPRING},
    };

    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.tick = WORLD_DAY_TICKS / 2;
    fixture.player.feet = [4.5, 1.0, 6.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut put = |x, y, z, state| blocks[BlockPosition([x, y, z]).split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(x, 0, z, DIRT);
            put(x, 3, z, DIRT);
        }
    }
    for (x, depth) in [(4, 1), (7, 2)] {
        for y in 1..=depth {
            put(x, y, 6, SPRING);
            for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                put(x + dx, y, 6 + dz, DIRT);
            }
        }
    }
    fixture
        .sections
        .insert(BlockPosition([0, 0, 0]).split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    let wait = |game: &mut Game, ticks| {
        for _ in 0..ticks {
            game.step(Motion::default(), &[]);
        }
    };
    let status = |game: &Game, kind| {
        game.survival()
            .unwrap()
            .active_statuses(game.tick())
            .any(|status| status.kind == kind)
    };
    let move_player = |game: &mut Game, feet| {
        let mut snapshot = game.snapshot();
        snapshot.player = Player {
            feet,
            yaw: std::f32::consts::PI,
            pitch: -0.58,
            vertical_speed: 0.0,
            horizontal_motion: [0.0; 2],
            ..snapshot.player
        };
        *game = Game::restore(snapshot).unwrap();
    };

    wait(&mut game, 1);
    assert!(!status(&game, StatusKind::Wet), "wading is insufficient");
    move_player(&mut game, [7.5, 1.0, 6.5]);
    wait(&mut game, 1);
    assert!(status(&game, StatusKind::Wet));
    move_player(&mut game, [11.5, 1.0, 3.5]);
    wait(&mut game, 199);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    wait(&mut game, 800);
    assert!(status(&game, StatusKind::Wet));
    assert!(!status(&game, StatusKind::ColdIllness));
    wait(&mut game, 2);
    assert!(
        !status(&game, StatusKind::ColdIllness),
        "a brief soaking is not prolonged cold exposure"
    );

    for (item, count) in [(Item::Stick, 3), (Item::Bark, 1), (Item::FireDrill, 1)] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    let fire = game.aim().unwrap().block.checked_offset([0, 1, 0]).unwrap();
    let fuel = slot(&game, Item::Stick);
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Place(fuel))],
    );
    for item in [Item::Bark, Item::FireDrill] {
        let held = slot(&game, item);
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Load(held))],
        );
    }
    assert_eq!(game.world().block(fire), Some(CAMPFIRE_LIT));
    wait(&mut game, 900);
    assert!(status(&game, StatusKind::Warm));
    assert!(!status(&game, StatusKind::Wet));
    assert!(!status(&game, StatusKind::ColdIllness));
}

// Start each comparison with the same filled mold, fuel and lit, south-facing oven.
fn compare_dryer_bellows(lit: &Game, dryer: BlockPosition) {
    use engine_core::{
        HorizontalFacing,
        content::{BRICK_DRYER_CORE_DRY, FluidKind, SHORT_AXLE, WOODEN_BELLOWS},
        farmstead::WATERWHEEL,
        guide::Phase,
        inspection::{InspectionDetail, inspect_block},
    };
    let east = HorizontalFacing::East;
    let fan = dryer.checked_offset([-2, 0, 0]).unwrap();
    let axle = dryer.checked_offset([-3, 0, 0]).unwrap();
    let wheel = dryer.checked_offset([-4, 0, 0]).unwrap();
    let mut view = lit.snapshot();
    let mut put = |at: BlockPosition, state| {
        let (section, cell) = at.split();
        view.sections.get_mut(&section).unwrap()[cell.offset()] = state;
    };
    for (offset, state) in WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(offset).unwrap(), state);
    }
    crate::wheel_channel(wheel, 3, true, &mut put);
    put(fan.checked_offset([0, -1, 0]).unwrap(), STONE);
    put(fan, WOODEN_BELLOWS + east as u32);
    put(axle, SHORT_AXLE);
    let water = FluidKind::Water;
    put(wheel.checked_offset([0, -1, 3]).unwrap(), water.source());
    put(
        wheel.checked_offset([0, -1, 2]).unwrap(),
        water.flow_state(7),
    );
    for offset in [[1, -1, 2], [-1, -1, 2], [1, -1, 3], [-1, -1, 3], [0, -1, 4]] {
        put(wheel.checked_offset(offset).unwrap(), STONE);
    }
    let mut driven = Game::restore(view).unwrap();
    let set = |game: &Game, at: BlockPosition, state| {
        let mut copy = game.snapshot();
        let (section, cell) = at.split();
        copy.sections.get_mut(&section).unwrap()[cell.offset()] = state;
        Game::restore(copy).unwrap()
    };
    let mut wrong = set(&driven, fan, WOODEN_BELLOWS + HorizontalFacing::West as u32);
    let mut natural = set(&driven, axle, AIR);
    let probe = |game: &Game| {
        let hit = game.aim().unwrap();
        assert_eq!(hit.block, dryer);
        let details = inspect_block(game, hit, true).unwrap().details;
        let wet = details
            .iter()
            .find_map(|detail| match detail {
                InspectionDetail::Progress {
                    label: Some("干燥"),
                    fraction,
                } => Some(*fraction),
                _ => None,
            })
            .unwrap();
        let supplied = details
            .iter()
            .any(|detail| matches!(detail, InspectionDetail::Text(text) if text == "鼓风烘干中"));
        (wet, supplied)
    };
    let initial = probe(&driven).0;
    advance(&mut driven, 20);
    assert_eq!(probe(&driven), (initial, false));
    advance(&mut driven, 11 * 20);
    advance(&mut natural, 12 * 20);
    advance(&mut wrong, 12 * 20);
    let (progress, assisted) = probe(&driven);
    let (normal, unpowered) = probe(&natural);
    assert!(assisted && !unpowered);
    assert_eq!(probe(&wrong), probe(&natural));
    assert!((progress - initial - 2.0 * (normal - initial)).abs() < 0.0001);
    let mut stopped = set(&driven, axle, AIR);
    assert_eq!(probe(&stopped), (progress, false));

    let seconds_to_dry = |game: &mut Game| {
        for elapsed in 0_i32..=60 {
            if game.world().block(dryer)
                == Some(BRICK_DRYER_CORE_DRY + HorizontalFacing::South as u32)
            {
                return elapsed;
            }
            advance(game, 20);
        }
        panic!("dryer did not finish the loaded batch");
    };
    let boosted = seconds_to_dry(&mut driven);
    let interrupted = seconds_to_dry(&mut stopped);
    let plain = seconds_to_dry(&mut natural);
    assert_eq!(seconds_to_dry(&mut wrong), plain);
    assert!(boosted < interrupted && interrupted < plain);
    assert!((2 * boosted - interrupted).abs() <= 1);
    advance(&mut driven, 20 * 30);
    action(
        &mut driven,
        SurvivalAction::Load(BAG_SIZE - 1),
        "已领取干坯与空模",
    );
    assert_eq!(count(&driven, Item::DryBrick), 4);
    assert_eq!(count(&driven, Item::BrickMold), 1);
    let guide = engine_core::guide::entries(true, None);
    assert!(guide.iter().any(|entry| {
        entry.uses(Item::BrickDryerCore)
            && entry.uses(Item::WoodenBellows)
            && entry.uses(Item::ShortAxle)
    }));
    assert!(guide.iter().any(|entry| {
        entry.uses(Item::BrickDryerCore)
            && entry.phases.contains(&Phase::HeatedDry {
                seconds: 60,
                assisted_seconds: 30,
            })
    }));
    println!(
        "Dryer seconds including warm-up: regular {}, rated {}, disconnected after 12s {}, backwards {}",
        12 + plain,
        12 + boosted,
        12 + interrupted,
        12 + plain
    );
}

#[test]
fn brick_molds_air_dry_or_heat_dry_and_return_typed_blanks_and_the_mold() {
    use engine_core::{
        HorizontalFacing, KILN_STRUCTURE, Player,
        brickwork::{BrickKind, DRYER_STRUCTURE},
        content::{ADVANCED_WORKBENCH, BRICK_DRYER_CORE_LIT, BRICK_MOLD, DIRT, FIRED_BRICKS},
        large_kiln::Chamber,
    };
    let mold_a = BlockPosition([4, 1, 6]);
    let mold_b = BlockPosition([7, 1, 6]);
    let dryer = BlockPosition([11, 2, 9]);
    let small_kiln = BlockPosition([6, 2, 2]);
    let large_kiln = BlockPosition([11, 2, 3]);
    let bench = BlockPosition([4, 1, 12]);
    let facing = HorizontalFacing::South;
    let table = CraftingStation::AdvancedTable(bench);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    let pose = fixture.player;
    fixture.player.feet = [4.5, 1.0, 14.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[bench.split().1.offset()] = ADVANCED_WORKBENCH;
    blocks[BlockPosition([4, 6, 6]).split().1.offset()] = DIRT;
    for (local, state) in DRYER_STRUCTURE.blueprint().cells().skip(1) {
        if local != [0, 1, 0] {
            let at = dryer.checked_offset(facing.rotate(local)).unwrap();
            blocks[at.split().1.offset()] = state;
        }
    }
    for (center, structure) in [
        (small_kiln, KILN_STRUCTURE.blueprint()),
        (large_kiln, Chamber::One.blueprint()),
    ] {
        for (local, state) in structure.cells().skip(1) {
            if local != [0, 1, 0] {
                let at = center.checked_offset(facing.rotate(local)).unwrap();
                blocks[at.split().1.offset()] = state;
            }
        }
    }
    fixture.sections.insert(dryer.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    let grant = |game: &mut Game, item: Item, count| {
        let step = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
        assert_eq!(step.outcomes, [Outcome::Control(Ok(item.label()))]);
    };
    let craft = |game: &mut Game, item: Item, refractory: bool| {
        aim_at(game, bench.0);
        let recipe = engine_core::guide::entries(true, None)
            .iter()
            .filter(|rule| {
                rule.gets(item)
                    && (item != Item::BrickMud || rule.uses(Item::CrushedCeramic) == refractory)
            })
            .find_map(|rule| rule.transfer_for(table))
            .unwrap();
        let panel = |action| SurvivalAction::Inventory {
            station: table,
            action,
        };
        action(game, panel(SlotAction::FillRecipe(recipe)), "");
        let result = panel(SlotAction::Quick(InventorySlot::Result));
        action(game, result, "Workbench order started");
        advance(game, 125);
        aim_at(game, bench.0);
        action(game, result, "Workbench output taken");
    };
    let look = |game: &mut Game, player: Player| {
        let mut view = game.snapshot();
        view.player = player;
        *game = Game::restore(view).unwrap();
    };
    let look_down = |game: &mut Game, [x, y, z]: [i32; 3]| {
        look(
            game,
            Player {
                feet: [x as f32 + 0.5, y as f32 + 2.7, z as f32 + 0.5],
                pitch: -1.5,
                yaw: 0.0,
                ..pose
            },
        );
    };
    let place = |game: &mut Game, item| {
        let selected = slot(game, item);
        action(game, SurvivalAction::Place(selected), "Block placed");
    };
    let load = |game: &mut Game, item, msg| {
        let selected = slot(game, item);
        action(game, SurvivalAction::Load(selected), msg);
    };
    let empty = BAG_SIZE - 1;
    for (item, amount) in [
        (Item::Stone, 3),
        (Item::StoneChisel, 1),
        (Item::StoneHammer, 1),
        (Item::SievedClay, 4),
        (Item::SievedSand, 1),
        (Item::FiredBrick, 5),
        (Item::WaterCup, 2),
        (Item::Log, 5),
        (Item::Bark, 4),
        (Item::Charcoal, 3),
        (Item::KilnCore, 1),
        (Item::WetAdobe, 1),
        (Item::LargeKilnCore, 1),
        (Item::FireDrill, 1),
    ] {
        grant(&mut game, item, amount);
    }

    for (at, kind) in [(mold_a, BrickKind::Common), (mold_b, BrickKind::Refractory)] {
        craft(&mut game, Item::BrickMold, false);
        if kind == BrickKind::Refractory {
            let bricks = count(&game, Item::FiredBrick);
            craft(&mut game, Item::CrushedCeramic, false);
            assert_eq!(count(&game, Item::CrushedCeramic), 1);
            assert_eq!(count(&game, Item::FiredBrick), bricks - 1);
        }
        craft(&mut game, Item::BrickMud, kind == BrickKind::Refractory);
        assert_eq!(count(&game, Item::CrushedCeramic), 0);
        look_down(&mut game, at.0);
        place(&mut game, Item::BrickMold);
        assert_eq!(game.world().block(at), Some(BRICK_MOLD));
        for i in 1..=4 {
            load(
                &mut game,
                Item::BrickMud,
                if i == 4 {
                    "石模已装满，可避雨晾干或烘干"
                } else {
                    "一腔砖泥已填"
                },
            );
            let batch = game.survival().unwrap().mold_batch(at).unwrap();
            assert_eq!((batch.count, batch.kind), (i, kind));
        }
        assert_eq!(count(&game, Item::BrickMud), 0);
    }

    look_down(&mut game, mold_b.0);
    action(
        &mut game,
        SurvivalAction::Load(empty),
        "等整副石模干透再脱模",
    );
    let taken = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Mine(empty))],
    );
    assert!(!taken.outcomes.is_empty());
    assert_eq!(game.world().block(mold_b), Some(AIR));
    collect_ground(&mut game, mold_b.0, Item::BrickMold, 0);
    let packed =
        game.survival().unwrap().inventory().slots()[slot(&game, Item::BrickMold)].unwrap();
    assert_eq!(packed.mold_batch().unwrap().kind, BrickKind::Refractory);

    craft(&mut game, Item::BrickDryerCore, false);
    look_down(&mut game, dryer.0);
    place(&mut game, Item::BrickDryerCore);
    look_down(&mut game, dryer.checked_offset([0, 1, 0]).unwrap().0);
    place(&mut game, Item::FiredBrick);
    let front = Player {
        feet: [11.5, 1.0, 12.5],
        yaw: 0.0,
        pitch: 0.0,
        ..pose
    };
    look(&mut game, front);
    assert_eq!(game.aim().unwrap().block, dryer);
    assert!(
        !game
            .survival()
            .unwrap()
            .farming_task_achieved(engine_core::FarmingTask::Mold)
    );
    assert!(
        !game
            .survival()
            .unwrap()
            .farming_task_achieved(engine_core::FarmingTask::Dryer)
    );
    // The same tray can dry a single four-cavity set, without granting
    // the player an extra stone brick mold or demolding credit.
    let mut glass = Game::restore(game.snapshot()).unwrap();
    grant(&mut glass, Item::WetCupMold, 1);
    let prior = count(&glass, Item::BrickMold);
    load(&mut glass, Item::WetCupMold, "四联湿陶模已放入");
    load(&mut glass, Item::Log, "柴火已放入");
    load(&mut glass, Item::Bark, "引火物已放入");
    load(&mut glass, Item::FireDrill, "烘干炉已点火");
    advance(&mut glass, 200);
    let cache = Scratch::new();
    let mut glass_store = WorldStore::open(&cache.0).unwrap();
    glass_store.save(&glass).unwrap();
    let mut glass = glass_store.load().unwrap().unwrap();
    advance(&mut glass, 1100);
    let free = glass
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .rposition(Option::is_none)
        .unwrap();
    action(&mut glass, SurvivalAction::Load(free), "已领取干陶模");
    assert_eq!(count(&glass, Item::DryCupMold), 1);
    assert_eq!(count(&glass, Item::BrickMold), prior);
    assert!(
        !glass
            .survival()
            .unwrap()
            .farming_task_achieved(engine_core::FarmingTask::Mold)
    );
    load(&mut game, Item::BrickMold, "湿模已放入");
    load(&mut game, Item::Log, "柴火已放入");
    load(&mut game, Item::Bark, "引火物已放入");
    load(&mut game, Item::FireDrill, "烘干炉已点火");
    assert_eq!(
        game.world().block(dryer),
        Some(BRICK_DRYER_CORE_LIT + facing as u32)
    );
    compare_dryer_bellows(&game, dryer);
    advance(&mut game, 20 * 30);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    assert_eq!(count(&game, Item::DryBrick), 0);
    advance(&mut game, 20 * 65);
    assert!(
        game.survival()
            .unwrap()
            .farming_task_achieved(engine_core::FarmingTask::Dryer)
    );
    assert!(
        !game
            .survival()
            .unwrap()
            .farming_task_achieved(engine_core::FarmingTask::Mold)
    );
    action(&mut game, SurvivalAction::Load(empty), "已领取干坯与空模");
    assert!(
        game.survival()
            .unwrap()
            .farming_task_achieved(engine_core::FarmingTask::Mold)
    );
    assert_eq!(count(&game, Item::BrickMold), 1);
    assert_eq!(count(&game, Item::DryBrick), 4);
    assert!(!game.survival().unwrap().mold_batch(mold_a).unwrap().dry());
    advance(&mut game, 20 * 120);
    look_down(&mut game, mold_a.0);
    action(
        &mut game,
        SurvivalAction::Load(empty),
        "已脱模，空模留在原位",
    );
    assert_eq!(game.world().block(mold_a), Some(BRICK_MOLD));
    let mode = game.survival().unwrap();
    let blanks: Vec<_> = mode
        .inventory()
        .slots()
        .iter()
        .flatten()
        .filter(|stack| stack.item == Item::DryBrick)
        .map(|stack| (stack.brick_kind(), stack.count))
        .collect();
    assert_eq!(
        blanks,
        [
            (Some(BrickKind::Refractory), 4),
            (Some(BrickKind::Common), 4)
        ]
    );
    let progress = mode.stone_age_progress().unwrap();
    assert_eq!(progress.first_filled_brick_mold, Some(mold_a));
    assert_eq!(progress.first_brick_dryer, Some(dryer));
    assert_eq!(progress.first_demolded_bricks, Some(dryer));

    assert_eq!(FIRED_BRICKS, DRYER_STRUCTURE.shell_block);
    assert_eq!(count(&game, Item::Cup), 2);

    let look_at_kiln_front = |game: &mut Game, kiln: BlockPosition| {
        let [x, _, z] = kiln.0;
        look(
            game,
            Player {
                feet: [x as f32 + 0.5, 1.0, z as f32 + 3.5],
                yaw: 0.0,
                pitch: 0.0,
                ..pose
            },
        );
        assert_eq!(game.aim().unwrap().block, kiln);
    };
    look_down(&mut game, small_kiln.0);
    place(&mut game, Item::KilnCore);
    look_down(&mut game, small_kiln.checked_offset([0, 1, 0]).unwrap().0);
    place(&mut game, Item::WetAdobe);
    look_at_kiln_front(&mut game, small_kiln);
    advance(&mut game, 20 * 63);
    for (item, expected) in [
        (Item::Charcoal, "Kiln fuel loaded"),
        (Item::Bark, "Kiln tinder loaded"),
        (Item::FireDrill, "Kiln lit"),
    ] {
        load(&mut game, item, expected);
    }
    advance(&mut game, 20 * 165);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_fired_kiln,
        Some(small_kiln)
    );
    let typed_slot = |game: &Game, kind| {
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .position(|slot| {
                slot.is_some_and(|stack| {
                    stack.item == Item::DryBrick && stack.brick_kind() == Some(kind)
                })
            })
            .unwrap()
    };
    let charge = |game: &mut Game, at, kind, message| {
        let selected = typed_slot(game, kind);
        action(
            game,
            SurvivalAction::Inventory {
                station: CraftingStation::Kiln(at),
                action: SlotAction::Quick(InventorySlot::Bag(selected)),
            },
            message,
        );
    };
    charge(&mut game, small_kiln, BrickKind::Common, "Dry brick loaded");
    charge(
        &mut game,
        small_kiln,
        BrickKind::Refractory,
        "同炉使用同种干坯",
    );
    for (item, expected) in [
        (Item::Charcoal, "Kiln fuel loaded"),
        (Item::Bark, "Kiln tinder loaded"),
        (Item::FireDrill, "Kiln lit"),
    ] {
        load(&mut game, item, expected);
    }
    advance(&mut game, 20 * 300);
    action(&mut game, SurvivalAction::Load(empty), "Fired bricks taken");
    assert_eq!(count(&game, Item::FiredBrick), 4);

    look_down(&mut game, large_kiln.0);
    place(&mut game, Item::LargeKilnCore);
    look_down(&mut game, large_kiln.checked_offset([0, 1, 0]).unwrap().0);
    place(&mut game, Item::FiredBrick);
    look_at_kiln_front(&mut game, large_kiln);
    advance(&mut game, 20);
    charge(
        &mut game,
        large_kiln,
        BrickKind::Refractory,
        "Dry brick loaded",
    );
    for (item, expected) in [
        (Item::Charcoal, "Kiln fuel loaded"),
        (Item::Bark, "Kiln tinder loaded"),
        (Item::FireDrill, "Kiln lit"),
    ] {
        load(&mut game, item, expected);
    }
    advance(&mut game, 20 * 380);
    action(&mut game, SurvivalAction::Load(empty), "Fired bricks taken");
    assert_eq!(count(&game, Item::RefractoryBrick), 4);
    assert_eq!(count(&game, Item::DryBrick), 0);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_large_kiln_bricks,
        Some(large_kiln)
    );
}

#[test]
fn independently_built_large_kilns_fire_real_brick_loads_under_natural_draft() {
    use engine_core::{
        HorizontalFacing, Player,
        content::{DIRT, LARGE_KILN_CORE, LARGE_KILN_CORE_LIT, Stack},
        large_kiln::Chamber,
    };

    let center = BlockPosition([8, 2, 8]);
    let facing = HorizontalFacing::South;
    let bench = BlockPosition([4, 1, 13]);
    let kiln_station = CraftingStation::Kiln(center);
    let proof = |game: &Game| {
        let progress = game.survival().unwrap().stone_age_progress().unwrap();
        (progress.first_large_kiln, progress.first_large_kiln_bricks)
    };
    let inspect = |game: &Game| {
        game.survival()
            .unwrap()
            .kiln_at(center, game.world())
            .unwrap()
    };

    for (chamber, charged) in [(Chamber::One, 8u16), (Chamber::Two, 3)] {
        let output = Item::FiredBrick;
        let mut fixture = Game::stone_age_world(1122).snapshot();
        fixture.stream = None;
        let mut cells = vec![AIR; SECTION_BLOCKS];
        for x in 0..16 {
            for z in 0..16 {
                cells[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
            }
        }
        let mut last = None;
        for (local, state) in chamber.blueprint().cells().skip(1) {
            let world = center.checked_offset(facing.rotate(local)).unwrap();
            if local == [0, 1, 0] {
                last = Some(world);
            } else {
                cells[world.split().1.offset()] = state;
            }
        }
        cells[bench.split().1.offset()] = engine_core::content::ADVANCED_WORKBENCH;
        fixture.sections.insert(center.split().0, cells);
        let top = Player {
            feet: [8.5, 5.0, 8.5],
            yaw: 0.0,
            pitch: -1.5,
            ..fixture.player
        };
        let front = Player {
            feet: [8.5, 1.0, 11.5],
            yaw: 0.0,
            pitch: 0.0,
            ..fixture.player
        };
        fixture.player = top;
        let mut game = Game::restore(fixture).unwrap();
        let control = |game: &mut Game, item: Item, count| {
            let step = game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count,
                })],
            );
            assert_eq!(step.outcomes, [Outcome::Control(Ok(item.label()))]);
        };
        for (item, quantity) in [
            (Item::FiredBrick, 3),
            (Item::Stone, 1),
            (Item::Bark, 1),
            (Item::FireDrill, 1),
        ] {
            control(&mut game, item, quantity);
        }
        let table = CraftingStation::AdvancedTable(bench);
        aim_at(&mut game, bench.0);
        let recipe = engine_core::guide::entries(true, None)
            .iter()
            .filter(|entry| entry.gets(Item::LargeKilnCore))
            .find_map(|entry| entry.transfer_for(table))
            .unwrap();
        let recipe_action = |command| SurvivalAction::Inventory {
            station: table,
            action: command,
        };
        action(&mut game, recipe_action(SlotAction::FillRecipe(recipe)), "");
        let result = recipe_action(SlotAction::Quick(InventorySlot::Result));
        action(&mut game, result, "Workbench order started");
        advance(&mut game, 80);
        aim_at(&mut game, bench.0);
        action(&mut game, result, "Workbench output taken");
        control(&mut game, Item::Charcoal, 64);
        control(
            &mut game,
            Item::DryBrick,
            charged + u16::from(chamber == Chamber::One),
        );
        let place = |game: &mut Game, item| {
            let held = slot(game, item);
            action(game, SurvivalAction::Place(held), "Block placed");
        };
        let look = |game: &mut Game, player| {
            let mut checkpoint = game.snapshot();
            checkpoint.player = player;
            *game = Game::restore(checkpoint).unwrap();
        };
        look(&mut game, top);
        assert_eq!(
            game.aim().unwrap().block,
            center.checked_offset([0, -1, 0]).unwrap()
        );
        place(&mut game, Item::LargeKilnCore);
        assert_eq!(
            game.world().block(center),
            Some(LARGE_KILN_CORE + facing as u32)
        );
        assert_eq!(proof(&game), (None, None));
        assert_eq!(inspect(&game).brick_load, None);

        look(&mut game, top);
        place(&mut game, Item::FiredBrick);
        assert_eq!(
            game.world().block(last.unwrap()),
            Some(engine_core::content::FIRED_BRICKS)
        );
        look(&mut game, front);
        advance(&mut game, 20);
        assert_eq!(proof(&game), (Some(center), None));
        assert_eq!(
            inspect(&game).chamber_capacity,
            Some((chamber.volume_capacity(), chamber.firing_capacity()))
        );
        assert_eq!(game.aim().unwrap().block, center);
        assert_eq!(
            game.survival()
                .unwrap()
                .kiln_position(game.aim().unwrap(), game.world()),
            Some(center)
        );
        let panel = |command| SurvivalAction::Inventory {
            station: kiln_station,
            action: command,
        };
        let dry = slot(&game, Item::DryBrick);
        action(
            &mut game,
            panel(SlotAction::Quick(InventorySlot::Bag(dry))),
            "Dry brick loaded",
        );
        assert_eq!(
            inspect(&game).contents[2],
            Some(Stack::new(Item::DryBrick, charged))
        );
        if chamber == Chamber::One {
            assert_eq!(count(&game, Item::DryBrick), 1);
            action(
                &mut game,
                panel(SlotAction::Quick(InventorySlot::Bag(dry))),
                "Kiln brick space is full",
            );
            assert_eq!(count(&game, Item::DryBrick), 1);
        }
        let fuel = slot(&game, Item::Charcoal);
        action(
            &mut game,
            panel(SlotAction::Quick(InventorySlot::Bag(fuel))),
            "Kiln fuel loaded",
        );
        assert_eq!(count(&game, Item::Charcoal), 0);
        assert_eq!(
            inspect(&game).contents[0],
            Some(Stack::new(Item::Charcoal, 64))
        );
        for (item, expected) in [
            (Item::Bark, "Kiln tinder loaded"),
            (Item::FireDrill, "Kiln lit"),
        ] {
            let selected = slot(&game, item);
            action(&mut game, SurvivalAction::Load(selected), expected);
        }
        assert_eq!(
            game.world().block(center),
            Some(LARGE_KILN_CORE_LIT + facing as u32)
        );
        advance(&mut game, 20 * 60);
        assert!(
            inspect(&game)
                .progress
                .is_some_and(|progress| progress > 0.0 && progress < 1.0)
        );
        let file = Scratch::new();
        let mut save = WorldStore::open(&file.0).unwrap();
        save.save(&game).unwrap();
        let mut reopened = save.load().unwrap().unwrap();
        assert_eq!(inspect(&reopened).progress, inspect(&game).progress);
        let unused = 64 - charged.div_ceil(4);
        assert_eq!(
            inspect(&reopened).contents[0],
            Some(Stack::new(Item::Charcoal, unused))
        );
        advance(&mut reopened, 20 * 370);
        assert_eq!(proof(&reopened), (Some(center), None));
        assert_eq!(count(&reopened, output), 0);
        assert_eq!(
            inspect(&reopened).contents[2],
            Some(Stack::new(output, charged))
        );
        action(
            &mut reopened,
            panel(SlotAction::Click(InventorySlot::Container(2), true)),
            "Fired bricks taken",
        );
        let mut held = charged.div_ceil(2);
        assert_eq!(
            reopened.survival().unwrap().crafting().cursor(),
            Some(Stack::new(output, held))
        );
        assert_eq!(count(&reopened, output), 0);
        assert_eq!(
            inspect(&reopened).contents[2],
            Some(Stack::new(output, charged - held))
        );
        if charged > 4 {
            action(
                &mut reopened,
                panel(SlotAction::Click(InventorySlot::Container(2), true)),
                "Fired bricks taken",
            );
            held += 1;
            assert_eq!(
                reopened.survival().unwrap().crafting().cursor(),
                Some(Stack::new(output, held))
            );
        }
        let hotbar = reopened.survival().unwrap().inventory().slots()[..9]
            .iter()
            .position(Option::is_none)
            .unwrap();
        action(
            &mut reopened,
            panel(SlotAction::Swap(InventorySlot::Container(2), hotbar)),
            "Fired bricks taken",
        );
        assert_eq!(
            reopened.survival().unwrap().inventory().slots()[hotbar],
            Some(Stack::new(output, charged - held))
        );
        assert_eq!(count(&reopened, output), charged - held);
        action(
            &mut reopened,
            panel(SlotAction::Quick(InventorySlot::Container(0))),
            "Unused kiln fuel taken",
        );
        assert_eq!(count(&reopened, Item::Charcoal), unused);
        action(&mut reopened, SurvivalAction::CloseInventory, "");
        assert_eq!(count(&reopened, output), charged);
        assert_eq!(proof(&reopened), (Some(center), Some(center)));
        let age = reopened.survival().unwrap().stone_age_progress().unwrap();
        assert_eq!(age.first_fired_kiln, None);
        assert_eq!(age.first_pottery, None);
        assert_eq!(age.first_refractory_bricks, None);
    }
}

#[test]
fn brick_charcoal_pit_persists_a_full_batch_and_collects_it_once_through_the_door() {
    use engine_core::{
        BRICK_CHARCOAL_PIT_STRUCTURE, HorizontalFacing,
        content::{
            BRICK_CHARCOAL_PIT, BRICK_CHARCOAL_PIT_COVERED, BRICK_CHARCOAL_PIT_SEALED, DIRT,
        },
    };

    let center = BlockPosition([8, 2, 8]);
    let facing = HorizontalFacing::South;
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [8.5, 1.0, 11.5];
    fixture.player.yaw = 0.0;
    fixture.player.pitch = 0.0;
    let mut cells = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            cells[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    for (offset, state) in BRICK_CHARCOAL_PIT_STRUCTURE.blueprint().cells().skip(1) {
        let at = center.checked_offset(facing.rotate(offset)).unwrap();
        cells[at.split().1.offset()] = state;
    }
    fixture.sections.insert(center.split().0, cells);
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [
        (Item::BrickCharcoalPit, 1),
        (Item::Log, 17),
        (Item::DryGrass, 1),
        (Item::FireDrill, 1),
    ] {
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
    let front = |state| state + facing as u32;
    let progress = |game: &Game| {
        let current = game.survival().unwrap().stone_age_progress().unwrap();
        (
            current.first_brick_charcoal_pit,
            current.first_large_charcoal,
        )
    };
    assert_eq!(progress(&game), (None, None));
    let door = slot(&game, Item::BrickCharcoalPit);
    action(&mut game, SurvivalAction::Place(door), "Block placed");
    assert_eq!(game.world().block(center), Some(front(BRICK_CHARCOAL_PIT)));
    assert_eq!(progress(&game), (Some(center), None));
    assert_eq!(game.aim().unwrap().block, center);

    let load = |game: &mut Game, item, status| {
        let source = slot(game, item);
        action(game, SurvivalAction::Load(source), status);
    };
    load(&mut game, Item::Log, "已放入第一段原木");
    for _ in 1..16 {
        load(&mut game, Item::Log, "Log loaded in the charcoal pit");
    }
    load(&mut game, Item::Log, "砖砌大炭坑已经装满");
    assert_eq!(count(&game, Item::Log), 1);
    {
        let kiln = game
            .survival()
            .unwrap()
            .charcoal_pit(center, game.world())
            .unwrap();
        assert_eq!(kiln.brick_load, Some((16, 16)));
    }
    load(&mut game, Item::DryGrass, "已装入引火物");
    load(&mut game, Item::FireDrill, "已点火，空手右键封门");
    let empty = BAG_SIZE - 1;
    action(&mut game, SurvivalAction::Load(empty), "已封门，等待炭化");
    assert_eq!(
        game.world().block(center),
        Some(front(BRICK_CHARCOAL_PIT_COVERED))
    );
    assert_eq!(count(&game, Item::Dirt), 0);

    let pit_progress = |game: &Game| {
        game.survival()
            .unwrap()
            .charcoal_pit(center, game.world())
            .unwrap()
            .progress
    };
    advance(&mut game, 20 * 24);
    assert!(pit_progress(&game).is_some_and(|progress| progress > 0.0 && progress < 1.0));
    let elapsed = pit_progress(&game);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(elapsed, pit_progress(&game));
    assert_eq!(count(&game, Item::Charcoal), 0);
    assert_eq!(progress(&game), (Some(center), None));

    advance(&mut game, 20 * 680);
    assert_eq!(
        game.world().block(center),
        Some(front(BRICK_CHARCOAL_PIT_SEALED))
    );
    assert_eq!(progress(&game), (Some(center), None));
    action(&mut game, SurvivalAction::Load(empty), "炭坑门已打开");
    assert_eq!(count(&game, Item::Dirt), 0);
    assert_eq!(count(&game, Item::Charcoal), 0);
    action(&mut game, SurvivalAction::Load(empty), "Charcoal collected");
    assert_eq!(count(&game, Item::Charcoal), 16);
    assert_eq!(progress(&game), (Some(center), Some(center)));
    assert_eq!(game.world().block(center), Some(front(BRICK_CHARCOAL_PIT)));
    action(&mut game, SurvivalAction::Load(empty), "持原木从正面装料");
    assert_eq!(count(&game, Item::Charcoal), 16);
    store.save(&game).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    assert_eq!(progress(&reopened), (Some(center), Some(center)));
    load(&mut reopened, Item::Log, "已放入第一段原木");
    assert_eq!(
        reopened
            .survival()
            .unwrap()
            .charcoal_pit(center, reopened.world())
            .unwrap()
            .brick_load,
        Some((1, 16))
    );
}

#[test]
fn stone_age_pit_charcoal_fires_bricks_after_a_kiln_wall_repair_and_reload() {
    use engine_core::{
        Player,
        content::{
            CHARCOAL_COVER, CHARCOAL_EXPOSED, CHARCOAL_LOGS, DIRT, FIRED_ADOBE, KILN_CORE_LIT,
            PLANKS, WET_ADOBE,
        },
    };

    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    let pit_view = Player {
        feet: [4.5, 2.0, 4.8],
        yaw: std::f32::consts::PI,
        pitch: -1.20,
        ..fixture.player
    };
    let kiln_view = Player {
        feet: [9.5, 1.0, 11.5],
        yaw: 0.0,
        pitch: 0.0,
        ..fixture.player
    };
    fixture.player = pit_view;
    let pit = BlockPosition([4, 1, 5]);
    let chamber = BlockPosition([9, 2, 8]);
    let back = BlockPosition([9, 2, 7]);
    let patch = BlockPosition([8, 2, 8]);
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut set = |at: [i32; 3], state| blocks[BlockPosition(at).split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            set([x, 0, z], DIRT);
            set([x, 5, z], DIRT);
        }
    }
    for at in [
        [4, 1, 5],
        [3, 1, 5],
        [5, 1, 5],
        [4, 1, 4],
        [4, 1, 6],
        [8, 1, 8],
    ] {
        set(at, DIRT);
    }
    for y in 1..=3 {
        for at in [[9, y, 7], [8, y, 8], [10, y, 8]] {
            set(at, WET_ADOBE);
        }
        if y != 2 {
            set([9, y, 8], WET_ADOBE);
        }
    }
    set([9, 2, 6], PLANKS);
    fixture.sections.insert(pit.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    let act = |game: &mut Game, action| {
        game.step(Motion::default(), &[Action::Survival(action)])
            .outcomes
    };
    let load = |game: &mut Game, item, expected| {
        let source = slot(game, item);
        assert_eq!(
            act(game, SurvivalAction::Load(source)),
            [Outcome::SurvivalMessage(expected)]
        );
    };
    let move_view = |game: &mut Game, player| {
        let mut snapshot = game.snapshot();
        snapshot.player = player;
        *game = Game::restore(snapshot).unwrap();
    };
    let wait = |game: &mut Game, seconds| {
        for _ in 0..seconds * 20 {
            game.step(Motion::default(), &[]);
        }
    };
    let empty = BAG_SIZE - 1;
    for (item, count) in [
        (Item::Log, 8),
        (Item::DryGrass, 1),
        (Item::FireDrill, 1),
        (Item::Dirt, 1),
        (Item::WetAdobe, 1),
        (Item::KilnCore, 1),
        (Item::Bark, 5),
        (Item::WetBrick, 5),
    ] {
        let step = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
        assert!(matches!(
            step.outcomes.as_slice(),
            [Outcome::Control(Ok(_))]
        ));
    }
    assert_eq!(game.aim().unwrap().block, pit);
    act(&mut game, SurvivalAction::Mine(empty));
    assert_eq!(game.world().block(pit), Some(AIR));
    load(&mut game, Item::Log, "First log added to the charcoal pit");
    assert_eq!(game.world().block(pit), Some(CHARCOAL_LOGS));
    for _ in 0..3 {
        load(&mut game, Item::Log, "Log loaded in the charcoal pit");
    }
    load(&mut game, Item::DryGrass, "已装入引火物");
    load(&mut game, Item::FireDrill, "Pit lit - cover it with dirt");
    let cover_before = count(&game, Item::Dirt);
    load(&mut game, Item::Dirt, "Charcoal pit covered");
    assert_eq!(count(&game, Item::Dirt), cover_before - 1);
    assert_eq!(game.world().block(pit), Some(CHARCOAL_COVER));

    let mut brick_cells = Vec::new();
    for x in [6.5, 7.5, 8.5, 12.5, 13.5] {
        move_view(
            &mut game,
            Player {
                feet: [x, 1.0, 4.5],
                pitch: -0.7,
                ..pit_view
            },
        );
        let at = game.aim().unwrap().block.checked_offset([0, 1, 0]).unwrap();
        let brick = slot(&game, Item::WetBrick);
        assert_eq!(
            act(&mut game, SurvivalAction::Place(brick)),
            [Outcome::SurvivalMessage("Block placed")]
        );
        brick_cells.push(at);
    }
    wait(&mut game, 110);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(game.world().block(pit), Some(CHARCOAL_COVER));
    assert_eq!(count(&game, Item::Charcoal), 0);
    wait(&mut game, 240);
    move_view(&mut game, pit_view);
    assert_eq!(
        act(&mut game, SurvivalAction::Load(empty)),
        [Outcome::SurvivalMessage("Cover soil reclaimed")]
    );
    assert_eq!(count(&game, Item::Dirt), cover_before);
    assert_eq!(game.world().block(pit), Some(CHARCOAL_EXPOSED));
    assert_eq!(
        act(&mut game, SurvivalAction::Load(empty)),
        [Outcome::SurvivalMessage("Charcoal collected")]
    );
    assert_eq!(game.world().block(pit), Some(AIR));
    assert_eq!(count(&game, Item::Charcoal), 4);

    for cell in brick_cells {
        move_view(
            &mut game,
            Player {
                feet: [cell.0[0] as f32 + 0.5, 1.0, 4.5],
                pitch: -0.62,
                ..pit_view
            },
        );
        assert_eq!(
            game.world().block(cell),
            Some(engine_core::content::DRY_BRICKS)
        );
        assert_eq!(game.aim().unwrap().block, cell);
        act(&mut game, SurvivalAction::Mine(empty));
        wait(&mut game, 2);
        let drop = game
            .survival()
            .unwrap()
            .drops()
            .iter()
            .find(|drop| drop.stack.item == Item::DryBrick)
            .unwrap();
        let [x, _, z] = drop.center();
        move_view(
            &mut game,
            Player {
                feet: [x, 1.0, z],
                ..pit_view
            },
        );
        wait(&mut game, 1);
    }
    assert_eq!(count(&game, Item::DryBrick), 5);

    move_view(&mut game, kiln_view);
    let core = slot(&game, Item::KilnCore);
    act(&mut game, SurvivalAction::Place(core));
    assert_eq!(game.world().block(back), Some(WET_ADOBE));
    wait(&mut game, 61);
    load(&mut game, Item::Charcoal, "Kiln fuel loaded");
    load(&mut game, Item::Bark, "Kiln tinder loaded");
    load(&mut game, Item::FireDrill, "Kiln lit");
    wait(&mut game, 165);
    assert_eq!(game.world().block(back), Some(FIRED_ADOBE));
    let panel = |game: &mut Game, action: SlotAction| {
        act(
            game,
            SurvivalAction::Inventory {
                station: CraftingStation::Kiln(chamber),
                action,
            },
        )
    };
    let input = slot(&game, Item::DryBrick);
    assert_eq!(
        panel(&mut game, SlotAction::Quick(InventorySlot::Bag(input))),
        [Outcome::SurvivalMessage("Dry brick loaded")]
    );
    assert_eq!(count(&game, Item::DryBrick), 1);
    assert_eq!(
        panel(&mut game, SlotAction::Quick(InventorySlot::Bag(input))),
        [Outcome::SurvivalMessage("Kiln brick space is full")]
    );
    assert_eq!(count(&game, Item::DryBrick), 1);
    let kiln = game
        .survival()
        .unwrap()
        .kiln_at(chamber, game.world())
        .unwrap();
    assert_eq!(kiln.brick_load, Some((4, 4)));
    assert_eq!(
        kiln.contents[2],
        Some(engine_core::content::Stack::new(Item::DryBrick, 4))
    );
    let inspection =
        engine_core::inspection::inspect_block(&game, game.aim().unwrap(), true).unwrap();
    assert!(inspection.details.iter().any(|detail| matches!(
        detail,
        engine_core::inspection::InspectionDetail::Ratio {
            label: "砖坯装量",
            current: 4,
            maximum: 4,
        }
    )));
    let charcoal = slot(&game, Item::Charcoal);
    let fuel_port = InventorySlot::Container(0);
    assert_eq!(
        panel(&mut game, SlotAction::Quick(InventorySlot::Bag(charcoal))),
        [Outcome::SurvivalMessage("Kiln fuel loaded")]
    );
    assert_eq!(count(&game, Item::Charcoal), 0);
    assert_eq!(
        panel(&mut game, SlotAction::Click(fuel_port, false)),
        [Outcome::SurvivalMessage("Unused kiln fuel taken")]
    );
    let cursor = |game: &Game| {
        game.survival()
            .unwrap()
            .crafting()
            .cursor()
            .map(|stack| stack.count)
    };
    assert_eq!(cursor(&game), Some(3));
    assert_eq!(count(&game, Item::Charcoal), 0);
    assert_eq!(
        panel(&mut game, SlotAction::Click(fuel_port, true)),
        [Outcome::SurvivalMessage("Kiln fuel loaded")]
    );
    assert_eq!(cursor(&game), Some(2));
    assert_eq!(
        panel(&mut game, SlotAction::Click(fuel_port, false)),
        [Outcome::SurvivalMessage("Kiln fuel loaded")]
    );
    assert_eq!(cursor(&game), None);
    let fuel = |game: &Game| {
        game.survival()
            .unwrap()
            .kiln_at(chamber, game.world())
            .unwrap()
            .contents[0]
    };
    assert_eq!(fuel(&game).unwrap().count, 3);
    assert_eq!(
        panel(&mut game, SlotAction::Click(fuel_port, true)),
        [Outcome::SurvivalMessage("Unused kiln fuel taken")]
    );
    assert_eq!(cursor(&game), Some(2));
    assert_eq!(fuel(&game).unwrap().count, 1);
    panel(&mut game, SlotAction::Click(fuel_port, true));
    panel(
        &mut game,
        SlotAction::Click(InventorySlot::Bag(charcoal), false),
    );
    assert_eq!(count(&game, Item::Charcoal), 1);
    assert_eq!(fuel(&game).unwrap().count, 2);
    load(&mut game, Item::Bark, "Kiln tinder loaded");
    load(&mut game, Item::FireDrill, "Kiln lit");
    let mut cancelled = Game::restore(game.snapshot()).unwrap();
    assert_eq!(
        panel(&mut cancelled, SlotAction::CancelOrder),
        [Outcome::SurvivalMessage("停火且窑冷却后才能取消烧制")]
    );
    assert_eq!(
        act(&mut cancelled, SurvivalAction::Load(empty)),
        [Outcome::SurvivalMessage("Kiln extinguished")]
    );
    wait(&mut cancelled, 20);
    assert_eq!(
        panel(&mut cancelled, SlotAction::CancelOrder),
        [Outcome::SurvivalMessage("烧制已取消，可取回坯料")]
    );
    assert_eq!(
        panel(
            &mut cancelled,
            SlotAction::Quick(InventorySlot::Container(2))
        ),
        [Outcome::SurvivalMessage("已取回待烧材料")]
    );
    assert_eq!(count(&cancelled, Item::DryBrick), 5);
    assert_eq!(count(&cancelled, Item::FiredBrick), 0);
    assert_eq!(fuel(&cancelled).unwrap().count, 1);

    wait(&mut game, 70);
    let view = |game: &Game| {
        game.survival()
            .unwrap()
            .kiln(game.aim().unwrap(), game.world())
            .unwrap()
    };
    assert_eq!(view(&game).target_temperature, Some(620));
    assert_eq!(
        game.survival().unwrap().formed_parts(game.world()).count(),
        12
    );
    let recover_fuel = SlotAction::Quick(InventorySlot::Container(0));
    assert_eq!(
        panel(&mut game, recover_fuel),
        [Outcome::SurvivalMessage(
            "No unburned fuel to take from the cool kiln"
        )]
    );
    let progress = view(&game).progress.unwrap();
    assert!(progress > 0.1);
    move_view(
        &mut game,
        Player {
            feet: [6.5, 1.0, 8.5],
            yaw: std::f32::consts::FRAC_PI_2,
            ..kiln_view
        },
    );
    assert_eq!(game.aim().unwrap().block, patch);
    act(&mut game, SurvivalAction::Mine(empty));
    assert_eq!(game.world().block(patch), Some(AIR));
    assert_eq!(
        game.survival().unwrap().formed_parts(game.world()).count(),
        0
    );
    let patch_view = Player {
        feet: [6.5, 1.0, 8.5],
        yaw: std::f32::consts::FRAC_PI_2,
        ..kiln_view
    };
    move_view(&mut game, patch_view);
    let wet = slot(&game, Item::WetAdobe);
    assert_eq!(
        act(&mut game, SurvivalAction::Place(wet)),
        [Outcome::SurvivalMessage(
            "Let the kiln cool before repairing the wall"
        )]
    );
    move_view(&mut game, kiln_view);
    wait(&mut game, 200);
    assert_eq!(view(&game).progress, Some(progress));
    move_view(&mut game, patch_view);
    act(&mut game, SurvivalAction::Place(wet));
    assert_eq!(game.world().block(patch), Some(WET_ADOBE));
    assert_eq!(
        game.survival().unwrap().formed_parts(game.world()).count(),
        0
    );
    move_view(&mut game, kiln_view);
    wait(&mut game, 29);
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(view(&game).status, "Repair patches air drying");
    wait(&mut game, 35);
    load(&mut game, Item::Charcoal, "Repair fuel loaded");
    load(&mut game, Item::Bark, "Repair tinder loaded");
    load(&mut game, Item::FireDrill, "Kiln repair lit");
    assert_eq!(game.world().block(chamber), Some(KILN_CORE_LIT + 2));
    wait(&mut game, 105);
    assert_eq!(game.world().block(patch), Some(FIRED_ADOBE));
    assert_eq!(
        game.survival().unwrap().formed_parts(game.world()).count(),
        12
    );
    assert_eq!(view(&game).progress, Some(progress));
    assert_eq!(view(&game).status, "Add fuel and relight");
    load(&mut game, Item::Bark, "Kiln tinder loaded");
    load(&mut game, Item::FireDrill, "Kiln lit");
    wait(&mut game, 325);
    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    assert_eq!(progress.first_charcoal, Some(pit));
    assert_eq!(progress.first_refractory_bricks, None);
    assert_eq!(progress.first_pottery, None);
    assert_eq!(
        act(&mut game, SurvivalAction::Load(empty)),
        [Outcome::SurvivalMessage("Fired bricks taken")]
    );
    assert_eq!(count(&game, Item::FiredBrick), 4);
    assert_eq!(
        panel(&mut game, recover_fuel),
        [Outcome::SurvivalMessage("Unused kiln fuel taken")]
    );
    assert_eq!(count(&game, Item::Charcoal), 1);

    load(&mut game, Item::DryBrick, "Dry brick loaded");
    assert_eq!(view(&game).brick_load, Some((1, 4)));
    load(&mut game, Item::Charcoal, "Kiln fuel loaded");
    load(&mut game, Item::Bark, "Kiln tinder loaded");
    load(&mut game, Item::FireDrill, "Kiln lit");
    wait(&mut game, 40);
    let held = view(&game).progress.unwrap();
    assert!(held > 0.0 && held < 1.0);
    store.save(&game).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    assert_eq!(view(&reopened).progress, Some(held));
    wait(&mut reopened, 270);
    assert_eq!(
        view(&reopened).contents[2],
        Some(engine_core::content::Stack::new(Item::FiredBrick, 1))
    );
    assert_eq!(
        panel(
            &mut reopened,
            SlotAction::Quick(InventorySlot::Container(2))
        ),
        [Outcome::SurvivalMessage("Fired bricks taken")]
    );
    assert_eq!(count(&reopened, Item::FiredBrick), 5);
    assert!(view(&reopened).contents[2].is_none());
}

fn slot(game: &Game, item: Item) -> usize {
    game.survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|slot| slot.is_some_and(|held| held.item == item))
        .unwrap_or_else(|| panic!("inventory must contain {item:?}"))
}

fn count(game: &Game, item: Item) -> u16 {
    game.survival().unwrap().inventory().count(item)
}

#[test]
fn open_crafting_grid_and_cursor_round_trip_before_taking_result() {
    use InventorySlot::{Bag, Grid, Result};
    let mut game = Game::runtime_lab();
    let give = Action::Control(ControlAction::GiveDirectItem {
        item: Item::Log,
        count: 3,
    });
    game.step(Motion::default(), &[give]);
    let log_slot = slot(&game, Item::Log);
    let act = |game: &mut Game, action| {
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Inventory {
                station: CraftingStation::Player,
                action,
            })],
        );
    };
    act(&mut game, SlotAction::Click(Bag(log_slot), true));
    act(&mut game, SlotAction::Click(Grid(4), true));
    let before = game.snapshot();
    let scratch = Scratch::new();
    WorldStore::open(&scratch.0).unwrap().save(&game).unwrap();
    let mut game = WorldStore::open(&scratch.0)
        .unwrap()
        .load()
        .unwrap()
        .unwrap();
    assert_eq!(game.snapshot(), before);
    assert_eq!(
        game.survival().unwrap().crafting().cursor().unwrap().count,
        1
    );
    act(&mut game, SlotAction::Click(Bag(log_slot), false));
    act(&mut game, SlotAction::Click(Result, false));
    assert_eq!(
        game.survival().unwrap().crafting().cursor().unwrap().count,
        4
    );
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::CloseInventory)],
    );
    assert_eq!(count(&game, Item::Log), 2);
    assert_eq!(count(&game, Item::Lumber), 6);
    assert!(
        game.survival()
            .unwrap()
            .crafting()
            .grid()
            .iter()
            .all(Option::is_none)
    );
}

fn action(game: &mut Game, action: SurvivalAction, expected: &str) {
    let outcomes = game
        .step(Motion::default(), &[Action::Survival(action)])
        .outcomes;
    let [Outcome::SurvivalMessage(message)] = outcomes.as_slice() else {
        panic!("unexpected outcomes {outcomes:?}");
    };
    assert_eq!(*message, expected, "{action:?}");
}

fn mount_cooking_rack(game: &mut Game) {
    let rack = slot(game, Item::CookingRack);
    action(
        game,
        SurvivalAction::CampfireShortcut(rack),
        "Cooking rack mounted",
    );
}

fn aim_at(game: &mut Game, position: [i32; 3]) {
    let [x, y, z] = position.map(|value| value as f32 + 0.5);
    for [dx, dz] in [
        [0.0, 2.25],
        [2.25, 0.0],
        [0.0, -2.25],
        [-2.25, 0.0],
        [1.5, 1.5],
        [0.2, 0.2],
    ] {
        for height in [y + 0.55, y + 1.55, y - 0.25] {
            let mut snapshot = game.snapshot();
            snapshot.player.feet = [x + dx, height, z + dz];
            snapshot.player.vertical_speed = 0.0;
            snapshot.player.horizontal_motion = [0.0; 2];
            snapshot.player.yaw = (-dx).atan2(dz);
            snapshot.player.pitch = (y - height - 1.54).atan2(dx.hypot(dz)).clamp(-1.5, 1.5);
            if let Ok(candidate) = Game::restore(snapshot)
                && candidate.aim().is_some_and(|hit| hit.block.0 == position)
            {
                *game = candidate;
                return;
            }
        }
    }
    panic!("no clear test ray to {position:?}");
}

fn collect_ground(game: &mut Game, position: [i32; 3], item: Item, previous: u16) {
    let [x, y, z] = position.map(|value| value as f32 + 0.5);
    if count(game, item) > previous {
        return;
    }
    for [dx, dz] in [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]] {
        for height in [y - 0.4, y + 0.55] {
            let mut snapshot = game.snapshot();
            snapshot.player.feet = [x + dx, height, z + dz];
            snapshot.player.vertical_speed = 0.0;
            snapshot.player.horizontal_motion = [0.0; 2];
            if let Ok(mut candidate) = Game::restore(snapshot) {
                for _ in 0..16 {
                    candidate.step(Motion::default(), &[]);
                    if count(&candidate, item) > previous {
                        *game = candidate;
                        return;
                    }
                }
            }
        }
    }
    panic!("could not pick up {item:?} near {position:?}");
}

fn gather(game: &mut Game, position: [i32; 3], state: u32, item: Item, tool: Option<Item>) {
    assert_eq!(
        game.world().block(BlockPosition(position)),
        Some(state),
        "{position:?}"
    );
    aim_at(game, position);
    let previous = count(game, item);
    let slot = tool.map_or(0, |item| slot(game, item));
    action(
        game,
        SurvivalAction::Mine(slot),
        "Block mined - move close to pick up",
    );
    collect_ground(game, position, item, previous);
}

fn craft(game: &mut Game, item: Item) {
    let index = recipe_entries(Some(item))
        .find_map(|(id, recipe)| (recipe.result.item == item).then_some(id))
        .unwrap();
    action(game, SurvivalAction::Craft(index), item.label());
}

#[test]
fn old_crop_fraction_keeps_its_exact_age_and_stage_on_reopen() {
    use engine_core::{
        SectionPosition,
        content::{DIRT, YOUNG_CROP},
    };
    use serde_json::json;
    let mut fixture = Game::survival_world(1122).snapshot();
    fixture.stream = None;
    fixture.survival = Some(engine_core::Survival::new(1122));
    fixture.sections.clear();
    fixture.player.feet = [4.5, 1.0, 4.5];
    let page = SectionPosition::new([0, 0, 0]).unwrap();
    let at = BlockPosition([4, 2, 6]);
    let soil = BlockPosition([4, 1, 6]);
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[soil.split().1.offset()] = FARMLAND;
    blocks[at.split().1.offset()] = YOUNG_CROP;
    fixture.sections.insert(page, blocks);

    let mut mode = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    mode["crops"] = json!([{
        "position": at,
        "age": 312,
        "growth_remainder": 4,
        "growth_half": true
    }]);
    fixture.survival = Some(serde_json::from_value(mode).unwrap());
    let game = Game::restore(fixture).unwrap();
    assert_eq!(game.world().block(at), Some(YOUNG_CROP));
    let snapshot = game.snapshot();
    let mode = serde_json::to_value(snapshot.survival.as_ref().unwrap()).unwrap();
    assert_eq!(mode["crops"][0]["growth_fraction"], json!(900));
    assert_eq!(mode["crops"][0]["age"], json!(312));
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let loaded = store.load().unwrap().unwrap();
    assert_eq!(loaded.snapshot(), snapshot);
}

#[test]
fn seeded_world_starter_bag_to_iron_and_a_crop_with_sqlite_reopen() {
    let seed = 1122;
    let mut game = Game::survival_world(seed);
    assert_eq!(game.snapshot(), Game::survival_world(seed).snapshot());
    assert_ne!(
        game.snapshot().sections,
        Game::survival_world(seed + 1).snapshot().sections
    );
    assert_eq!(
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .flatten()
            .copied()
            .collect::<Vec<_>>(),
        [engine_core::content::Stack::new(Item::EmergencyRation, 1)]
    );

    gather(&mut game, [-6, 5, 1], LOG, Item::Log, None);
    gather(&mut game, [-6, 6, 1], LOG, Item::Log, None);
    craft(&mut game, Item::Lumber);
    craft(&mut game, Item::Lumber);
    craft(&mut game, Item::Stick);

    let mut mined = 0;
    for (x, z) in [(-3, 2), (-6, -5)] {
        for y in [6, 5] {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let position = [x + dx, y, z + dz];
                    if mined < 13 && game.world().block(BlockPosition(position)) == Some(STONE) {
                        gather(&mut game, position, STONE, Item::Stone, None);
                        mined += 1;
                    }
                }
            }
        }
    }
    assert_eq!(mined, 13);
    craft(&mut game, Item::StonePick);
    craft(&mut game, Item::Furnace);
    craft(&mut game, Item::Stick);
    craft(&mut game, Item::Hoe);
    gather(
        &mut game,
        [4, 6, 2],
        COAL_ORE,
        Item::Coal,
        Some(Item::StonePick),
    );
    gather(
        &mut game,
        [3, 6, -2],
        IRON_ORE,
        Item::IronOre,
        Some(Item::StonePick),
    );
    gather(&mut game, [2, 5, 8], WILD_GRASS, Item::Seeds, None);

    let grass = [0, 4, 8];
    assert_eq!(game.world().block(BlockPosition(grass)), Some(GRASS));
    aim_at(&mut game, grass);
    let hit = game.aim().unwrap();
    let furnace = hit.block.checked_offset(hit.face).unwrap().0;
    let select = slot(&game, Item::Furnace);
    action(&mut game, SurvivalAction::Place(select), "Block placed");
    assert_eq!(count(&game, Item::Furnace), 0);
    assert_eq!(game.world().block(BlockPosition(furnace)), Some(FURNACE));
    aim_at(&mut game, furnace);
    let ore = slot(&game, Item::IronOre);
    action(&mut game, SurvivalAction::Load(ore), "Furnace loaded");
    let coal = slot(&game, Item::Coal);
    action(&mut game, SurvivalAction::Load(coal), "Furnace loaded");

    let soil = [1, 4, 8];
    aim_at(&mut game, soil);
    let hoe = slot(&game, Item::Hoe);
    action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    assert_eq!(game.world().block(BlockPosition(soil)), Some(FARMLAND));
    aim_at(&mut game, soil);
    let seeds = slot(&game, Item::Seeds);
    let sow = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Sow(seeds))],
    );
    assert_eq!(sow.outcomes, [Outcome::SurvivalMessage("Seeds planted")]);
    let [x, y, z] = soil;
    assert_eq!(
        sow.placed_blocks,
        [BlockEdit {
            position: BlockPosition([x, y + 1, z]),
            state: CROP
        }]
    );

    let station = game
        .survival()
        .unwrap()
        .furnace(BlockPosition(furnace))
        .unwrap();
    assert!(station.progress > 0 && station.progress < Furnace::REQUIRED_TICKS);
    let before = game.snapshot();
    let file = Scratch::new();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut restored = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert_eq!(before, restored.snapshot());
    // A full former dry growth interval still leaves the crop where it started.
    let plant = BlockPosition([1, 5, 8]);
    advance(&mut restored, 5_400);
    assert_eq!(restored.world().block(plant), Some(CROP));
    assert_eq!(
        restored.survival().unwrap().crop_growth_at(plant),
        Some(0.0)
    );
    assert!(matches!(
        restored
            .step(
                Motion::default(),
                &[Action::Control(ControlAction::EditTerrain(
                    TerrainEdit::Set(BlockEdit {
                        position: BlockPosition([2, 4, 8]),
                        state: engine_core::content::SPRING,
                    }),
                ))]
            )
            .outcomes
            .as_slice(),
        [Outcome::Control(Ok(_))]
    ));
    for _ in 0..80 {
        if restored.world().block(plant) == Some(RIPE_CROP) {
            break;
        }
        advance(&mut restored, 100);
    }
    assert_eq!(restored.world().block(plant), Some(RIPE_CROP));
    aim_at(&mut restored, furnace);
    action(&mut restored, SurvivalAction::Collect, "Iron collected");
    assert_eq!(count(&restored, Item::Iron), 1);
    action(
        &mut restored,
        SurvivalAction::Collect,
        "Furnace has no output",
    );
    gather(&mut restored, [1, 5, 8], RIPE_CROP, Item::Wheat, None);
    assert!((2..=3).contains(&count(&restored, Item::Wheat)));
}

fn advance(game: &mut Game, ticks: u16) {
    for _ in 0..ticks {
        game.step(Motion::default(), &[]);
    }
}

fn station(game: &Game, position: BlockPosition) -> &Furnace {
    game.survival().unwrap().furnace(position).unwrap()
}

fn aim_from_lab_floor(game: &mut Game, position: [i32; 3]) {
    let [x, y, z] = position.map(|value| value as f32 + 0.5);
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [x, 1.0, z + 2.25];
    snapshot.player.vertical_speed = 0.0;
    snapshot.player.yaw = 0.0;
    let target_y = if position[1] == 0 { 1.0 } else { y };
    snapshot.player.pitch = (target_y - snapshot.player.eye()[1]).atan2(2.25);
    *game = Game::restore(snapshot).unwrap();
    assert_eq!(game.aim().unwrap().block, BlockPosition(position));
}

#[test]
fn folding_shelter_crafts_deploys_covers_and_folds_as_one_item() {
    use engine_core::{
        content::{CORNER_SHELTER_LAST, CORNER_SHELTER_POST, CRAFTING_TABLE, DIRT},
        precipitation_floor,
    };

    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.sections.clear();
    for x in 0..32 {
        for z in 0..16 {
            let (section, cell) = BlockPosition([x, 0, z]).split();
            fixture
                .sections
                .entry(section)
                .or_insert_with(|| vec![AIR; SECTION_BLOCKS])[cell.offset()] = DIRT;
        }
    }
    let bench = BlockPosition([4, 1, 4]);
    let furniture = BlockPosition([14, 1, 7]);
    let obstruction = BlockPosition([16, 3, 8]);
    for (at, state) in [
        (bench, CRAFTING_TABLE),
        (furniture, CRAFTING_TABLE),
        (obstruction, STONE),
    ] {
        let (section, cell) = at.split();
        fixture.sections.get_mut(&section).unwrap()[cell.offset()] = state;
    }
    fixture.player.feet = [4.5, 1.0, 6.5];
    let mut mode = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    mode["vitals"]["spawn"] = serde_json::json!([4, 1, 6]);
    fixture.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [(Item::Lumber, 3), (Item::GrassCord, 2), (Item::Stick, 4)] {
        let outcome = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
        assert_eq!(outcome.outcomes, [Outcome::Control(Ok(item.label()))]);
    }
    let station = CraftingStation::Table(bench);
    let recipe = engine_core::guide::entries(true, None)
        .iter()
        .filter(|entry| entry.gets(Item::FoldingShelter))
        .find_map(|entry| entry.transfer_for(station))
        .unwrap();
    aim_from_lab_floor(&mut game, bench.0);
    let order = |game: &mut Game, command, expected| {
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: command,
            },
            expected,
        )
    };
    order(&mut game, SlotAction::FillRecipe(recipe), "");
    order(
        &mut game,
        SlotAction::Quick(InventorySlot::Result),
        "Workbench order started",
    );
    advance(&mut game, 120);
    let completed = |game: &Game| {
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .achieved(engine_core::StoneAgeTask::FoldingShelter)
    };
    assert!(!completed(&game));
    order(
        &mut game,
        SlotAction::Quick(InventorySlot::Result),
        "Workbench output taken",
    );
    assert!(completed(&game));

    let aim_at_entrance = |game: &mut Game| {
        let mut view = game.snapshot();
        view.player.feet = [13.5, 1.0, 2.2];
        view.player.yaw = std::f32::consts::PI;
        view.player.pitch = (1.0 - view.player.eye()[1]).atan2(3.3);
        *game = Game::restore(view).unwrap();
        assert_eq!(game.aim().unwrap().block, BlockPosition([13, 0, 5]));
    };
    aim_at_entrance(&mut game);
    let held = slot(&game, Item::FoldingShelter);
    action(
        &mut game,
        SurvivalAction::Place(held),
        "木棚柱或顶盖的位置被占用",
    );
    assert_eq!(count(&game, Item::FoldingShelter), 1);
    assert_eq!(game.world().block(BlockPosition([13, 1, 5])), Some(AIR));

    let mut clear = game.snapshot();
    let (section, cell) = obstruction.split();
    clear.sections.get_mut(&section).unwrap()[cell.offset()] = AIR;
    game = Game::restore(clear).unwrap();
    action(&mut game, SurvivalAction::Place(held), "Block placed");
    assert_eq!(count(&game, Item::FoldingShelter), 0);
    assert_eq!(
        game.world().block(BlockPosition([13, 1, 5])),
        Some(CORNER_SHELTER_POST)
    );
    assert_eq!(game.world().block(obstruction), Some(CORNER_SHELTER_LAST));
    for x in 13..17 {
        for z in 5..9 {
            assert_eq!(precipitation_floor(game.world(), x, z, 1), 4);
        }
    }
    assert_eq!(precipitation_floor(game.world(), 17, 8, 1), 1);
    assert_eq!(game.world().block(furniture), Some(CRAFTING_TABLE));

    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    let mut view = game.snapshot();
    view.player.feet = [16.875, 1.0, 10.25];
    view.player.yaw = 0.0;
    view.player.pitch = (1.5 - view.player.eye()[1]).atan2(1.375);
    game = Game::restore(view).unwrap();
    assert_eq!(game.aim().unwrap().block, BlockPosition([16, 1, 8]));
    action(&mut game, SurvivalAction::Load(held), "已整件收起木棚");
    assert_eq!(count(&game, Item::FoldingShelter), 1);
    assert_eq!(game.world().block(BlockPosition([13, 1, 5])), Some(AIR));
    assert_eq!(game.world().block(obstruction), Some(AIR));
    assert_eq!(game.world().block(furniture), Some(CRAFTING_TABLE));
    assert_eq!(precipitation_floor(game.world(), 16, 8, 1), 1);
}

#[test]
fn ordinary_blocks_displace_water_sources_and_submerged_plants_through_normal_placement() {
    use engine_core::content::{DIRT, RIVER_GRASS, SPRING};

    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.sections.clear();
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    let source = BlockPosition([7, 1, 5]);
    let plant = BlockPosition([10, 1, 5]);
    blocks[source.split().1.offset()] = SPRING;
    blocks[plant.split().1.offset()] = RIVER_GRASS;
    fixture.sections.insert(source.split().0, blocks);
    fixture.player.feet = [7.5, 1.0, 7.75];
    let mut mode = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    mode["vitals"]["spawn"] = serde_json::json!([7, 1, 7]);
    fixture.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(fixture).unwrap();
    let outcome = game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::Stone,
            count: 2,
        })],
    );
    assert_eq!(
        outcome.outcomes,
        [Outcome::Control(Ok(Item::Stone.label()))]
    );
    let held = slot(&game, Item::Stone);
    for (at, target) in [(source, [7, 0, 5]), (plant, plant.0)] {
        assert_eq!(game.world().water_presence(at), Some(true));
        aim_from_lab_floor(&mut game, target);
        action(&mut game, SurvivalAction::Place(held), "Block placed");
        assert_eq!(game.world().block(at), Some(STONE));
        assert_eq!(game.world().water_presence(at), Some(false));
    }
    assert_eq!(count(&game, Item::Stone), 0);
}

#[test]
fn direct_catalog_inventory_and_placement_reopen_in_sqlite() {
    let catalog: Vec<_> = DIRECT_ITEMS.iter().filter_map(|&(_, item)| item).collect();
    assert_eq!(catalog.len(), 58);
    assert!(!DIRECT_ITEMS.iter().any(|(id, _)| *id == "minecraft:chest"));
    assert!(!catalog.contains(&Item::StoneBoundChest));
    for batch in catalog.chunks(BAG_SIZE) {
        let mut game = Game::survival_world(1122);
        let ration = slot(&game, Item::EmergencyRation);
        action(&mut game, SurvivalAction::Drop(ration), "Item dropped");
        for &item in batch {
            let outcome = game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count: 1,
                })],
            );
            assert_eq!(outcome.outcomes, [Outcome::Control(Ok(item.label()))]);
        }
        let scratch = Scratch::new();
        let mut store = WorldStore::open(&scratch.0).unwrap();
        store.save(&game).unwrap();
        let reopened = store.load().unwrap().unwrap();
        assert_eq!(count(&reopened, Item::EmergencyRation), 0);
        for &item in batch {
            assert_eq!(count(&reopened, item), 1, "{item:?}");
        }
    }

    for (item, state) in catalog
        .into_iter()
        .filter_map(|item| item.block().map(|state| (item, state)))
    {
        let mut game = Game::runtime_lab();
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count: 1,
            })],
        );
        aim_from_lab_floor(&mut game, [6, 0, 5]);
        let position = BlockPosition([6, 1, 5]);
        let selected = slot(&game, item);
        action(&mut game, SurvivalAction::Place(selected), "Block placed");
        let scratch = Scratch::new();
        let mut store = WorldStore::open(&scratch.0).unwrap();
        store.save(&game).unwrap();
        let reopened = store.load().unwrap().unwrap();
        assert_eq!(reopened.world().block(position), Some(state), "{item:?}");
    }
}

#[test]
fn placed_cups_keep_contents_when_reopened_and_taken() {
    let support = [6, 0, 5];
    let cup_at = BlockPosition([6, 1, 5]);
    for item in [
        Item::Cup,
        Item::WaterCup,
        Item::BoiledWaterCup,
        Item::MilkCup,
    ] {
        let mut game = Game::runtime_lab();
        assert_eq!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count: 1
                })],
            )
            .outcomes,
            [Outcome::Control(Ok(item.label()))],
        );
        let selected = slot(&game, item);
        aim_from_lab_floor(&mut game, support);
        action(&mut game, SurvivalAction::Place(selected), "Block placed");
        let state = item.placed_cup().unwrap();
        assert_eq!(game.world().block(cup_at), Some(state));
        assert_eq!(count(&game, item), 0);
        let scratch = Scratch::new();
        let mut store = WorldStore::open(&scratch.0).unwrap();
        store.save(&game).unwrap();
        let mut game = store.load().unwrap().unwrap();
        assert_eq!(game.world().block(cup_at), Some(state));
        let mut snapshot = game.snapshot();
        let distance = snapshot.player.feet[2] - 5.5;
        snapshot.player.pitch = (1.16 - snapshot.player.eye()[1]).atan2(distance);
        game = Game::restore(snapshot).unwrap();
        assert_eq!(game.aim().unwrap().block, cup_at);
        action(&mut game, SurvivalAction::Load(selected), "Cup taken");
        assert_eq!(game.world().block(cup_at), Some(AIR));
        assert_eq!(count(&game, item), 1);
    }
}

#[test]
fn offhand_placement_uses_its_own_stack_and_survives_reopen() {
    let mut game = Game::runtime_lab();
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::Stone,
            count: 2,
        })],
    );
    let selected = slot(&game, Item::Stone);
    let before = game.survival().unwrap().inventory().slots()[selected]
        .unwrap()
        .count;
    aim_from_lab_floor(&mut game, [6, 0, 5]);
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Inventory {
            station: CraftingStation::Player,
            action: SlotAction::Swap(InventorySlot::Offhand, selected),
        })],
    );
    action(
        &mut game,
        SurvivalAction::UseOffhand(engine_core::HeldUse::Place),
        "Block placed",
    );
    assert!(game.survival().unwrap().inventory().slots()[selected].is_none());

    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    assert_eq!(
        reopened.world().block(BlockPosition([6, 1, 5])),
        Some(STONE)
    );
    assert_eq!(
        reopened
            .survival()
            .unwrap()
            .crafting()
            .offhand()
            .unwrap()
            .count,
        before - 1
    );
}

#[test]
fn native_strategy_changes_one_furnace_after_its_current_batch() {
    let mut game = Game::runtime_lab();
    let trial = BlockPosition([5, 1, 5]);
    let control = BlockPosition([7, 1, 5]);
    aim_from_lab_floor(&mut game, trial.0);
    advance(&mut game, 37);
    action(
        &mut game,
        SurvivalAction::ToggleFurnaceStrategy,
        "Native policy: fast",
    );
    assert_eq!(station(&game, trial).batch_ticks(), Some(200));
    let smelting = game.survival().unwrap().smelting_rules();
    assert_eq!(station(&game, trial).next_cycle_ticks(smelting), Some(100));
    assert_eq!(
        station(&game, control).next_cycle_ticks(smelting),
        Some(200)
    );
    advance(&mut game, 162);
    assert_eq!(game.tick(), 200);
    assert_eq!(station(&game, trial).output, 1);
    assert_eq!(station(&game, control).output, 1);
    advance(&mut game, 100);
    assert_eq!(station(&game, trial).output, 2);
    assert_eq!(station(&game, control).output, 1);
    action(
        &mut game,
        SurvivalAction::ToggleFurnaceStrategy,
        "Native policy: original",
    );
    assert_eq!(station(&game, trial).batch_ticks(), Some(200));
    assert_eq!(
        station(&game, trial).input_count() + station(&game, trial).output,
        12
    );
}

#[test]
fn module_unload_freezes_the_machine_and_reload_resumes_its_saved_batch() {
    let mut game = Game::runtime_lab();
    let original = SmelterModule {
        revision: 1,
        state_schema: 1,
        cycle_ticks: 80,
    };
    action(
        &mut game,
        SurvivalAction::SetSmelterModule(Some(original)),
        "Smelter module active",
    );
    aim_from_lab_floor(&mut game, [6, 0, 6]);
    let hit = game.aim().unwrap();
    let machine = hit.block.checked_offset(hit.face).unwrap();
    action(
        &mut game,
        SurvivalAction::DeployModuleSmelter,
        "Module smelter placed",
    );
    aim_from_lab_floor(&mut game, machine.0);
    let ore = slot(&game, Item::IronOre);
    action(&mut game, SurvivalAction::Load(ore), "Furnace loaded");
    let coal = slot(&game, Item::Coal);
    action(&mut game, SurvivalAction::Load(coal), "Furnace loaded");
    advance(&mut game, 96);
    let frozen = station(&game, machine).clone();
    assert_eq!((frozen.progress, frozen.output), (17, 1));
    assert_eq!(frozen.batch_ticks(), Some(80));
    action(
        &mut game,
        SurvivalAction::SetSmelterModule(None),
        "Smelter module unloaded",
    );
    action(
        &mut game,
        SurvivalAction::Collect,
        "Smelter module is unloaded",
    );
    action(
        &mut game,
        SurvivalAction::Load(ore),
        "Smelter module is unloaded",
    );
    advance(&mut game, 120);
    assert_eq!(station(&game, machine), &frozen);
    assert_eq!(station(&game, BlockPosition([5, 1, 5])).output, 1);
    assert_eq!(station(&game, BlockPosition([7, 1, 5])).output, 1);

    let before = game.snapshot();
    let file = Scratch::new();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut restored = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert_eq!(restored.snapshot(), before);
    assert_eq!(restored.survival().unwrap().smelter_module(), None);

    let candidate = SmelterModule {
        revision: 2,
        cycle_ticks: 20,
        ..original
    };
    for world in [&mut game, &mut restored] {
        action(
            world,
            SurvivalAction::SetSmelterModule(Some(candidate)),
            "Smelter module active",
        );
        let invalid = SmelterModule {
            state_schema: 2,
            ..candidate
        };
        action(
            world,
            SurvivalAction::SetSmelterModule(Some(invalid)),
            "Smelter state schema must be 1",
        );
        assert_eq!(world.survival().unwrap().smelter_module(), Some(candidate));
        assert_eq!(station(world, machine).batch_ticks(), Some(80));
        advance(world, 61);
        assert_eq!(
            (
                station(world, machine).output,
                station(world, machine).progress
            ),
            (2, 0)
        );
        action(world, SurvivalAction::Collect, "Iron collected");
        action(world, SurvivalAction::Collect, "Furnace has no output");
        assert_eq!(count(world, Item::Iron), 2);
        advance(world, 18);
        assert_eq!(station(world, machine).output, 1);
        assert_eq!(station(world, machine).input_count(), 13);
    }
    assert_eq!(game.snapshot(), restored.snapshot());
}

#[test]
fn world_coordinate_control_has_the_same_results_at_section_boundaries() {
    for offset_x in [0, 10, -6] {
        let mut snapshot = Game::runtime_lab().snapshot();
        let offset = [offset_x, 0, 0];
        snapshot.player.feet[0] += offset_x as f32;
        for (section, values) in std::mem::take(&mut snapshot.sections) {
            for (index, state) in SectionIndex::all().zip(values) {
                let source = section
                    .origin()
                    .checked_offset(index.coordinates())
                    .unwrap();
                let (target, local) = source.checked_offset(offset).unwrap().split();
                snapshot
                    .sections
                    .entry(target)
                    .or_insert_with(|| vec![AIR; SECTION_BLOCKS])[local.offset()] = state;
            }
        }
        let mut survival = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
        for furnace in survival["furnaces"].as_array_mut().unwrap() {
            let x = furnace["position"][0].as_i64().unwrap();
            furnace["position"][0] = serde_json::json!(x + i64::from(offset_x));
        }
        snapshot.survival = Some(serde_json::from_value(survival).unwrap());
        let mut game = Game::restore(snapshot).unwrap();
        let trial = BlockPosition([5 + offset_x, 1, 5]);
        let control = BlockPosition([7 + offset_x, 1, 5]);
        let machine = BlockPosition([6 + offset_x, 1, 6]);
        let step = game.step(
            Motion::default(),
            &[
                Action::Control(ControlAction::ToggleFurnaceStrategy(trial)),
                Action::Control(ControlAction::SetSmelterModule(Some(SmelterModule {
                    revision: 1,
                    state_schema: 1,
                    cycle_ticks: 80,
                }))),
                Action::Control(ControlAction::DeployModuleSmelter(machine)),
            ],
        );
        assert!(
            step.outcomes
                .iter()
                .all(|outcome| matches!(outcome, Outcome::Control(Ok(_))))
        );
        assert!(step.changed_sections.contains(&machine.split().0));
        advance(&mut game, 199);
        assert_eq!(station(&game, trial).output, 2);
        assert_eq!(station(&game, control).output, 1);
        assert!(station(&game, machine).is_module_owned());
        assert_eq!(game.player().feet[1], 1.0);
    }
}

#[test]
fn output_bin_keeps_contents_and_transfer_timing_in_sqlite() {
    let mut game = Game::runtime_lab();
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveCatalogItem {
            item: Item::StoneBoundChest,
            count: 1,
            remaining_durability: None,
        })],
    );
    aim_from_lab_floor(&mut game, [6, 0, 5]);
    let bin = game
        .aim()
        .unwrap()
        .block
        .checked_offset(game.aim().unwrap().face)
        .unwrap();
    let slot = slot(&game, Item::StoneBoundChest);
    action(&mut game, SurvivalAction::Place(slot), "Block placed");
    advance(&mut game, 220);
    let output_bin = |game: &Game| {
        let bin = game.survival().unwrap().output_bin(bin).unwrap();
        (bin.ingots(), bin.cooldown_ticks())
    };
    assert_eq!(output_bin(&game).0, 1);
    let file = Scratch::new();
    let before = game.snapshot();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut restored = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert_eq!(restored.snapshot(), before);
    for world in [&mut game, &mut restored] {
        advance(world, 200);
        assert_eq!(output_bin(world).0, 2);
        aim_from_lab_floor(world, bin.0);
        action(world, SurvivalAction::Collect, "Bin ingots collected");
        assert_eq!(count(world, Item::Iron), 2);
        assert_eq!(output_bin(world).0, 0);
    }
    assert_eq!(restored.snapshot(), game.snapshot());
}

#[test]
fn output_bin_interaction_reverses_and_restores_lid_motion() {
    let mut game = Game::runtime_lab();
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveCatalogItem {
            item: Item::StoneBoundChest,
            count: 1,
            remaining_durability: None,
        })],
    );
    aim_from_lab_floor(&mut game, [6, 0, 5]);
    let hit = game.aim().unwrap();
    let target = hit.block.checked_offset(hit.face).unwrap();
    let selected = slot(&game, Item::StoneBoundChest);
    action(&mut game, SurvivalAction::Place(selected), "Block placed");
    aim_from_lab_floor(&mut game, target.0);
    action(&mut game, SurvivalAction::Load(0), "Output bin opened");
    let progress = |game: &Game| {
        game.survival()
            .unwrap()
            .output_bin(target)
            .unwrap()
            .lid_progress(game.tick())
    };
    assert_eq!(progress(&game), [0.1, 0.2]);
    action(&mut game, SurvivalAction::Load(0), "Output bin closed");
    assert_eq!(progress(&game), [0.0, 0.0]);
    action(&mut game, SurvivalAction::Load(0), "Output bin opened");
    advance(&mut game, 1);
    let file = Scratch::new();
    let before = game.snapshot();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut reopened = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert_eq!(reopened.snapshot(), before);
    assert_eq!(progress(&reopened), [0.2, 0.3]);
    advance(&mut reopened, 10);
    assert_eq!(progress(&reopened), [1.0, 1.0]);
}

#[test]
fn signal_waiting_in_a_save_moves_each_block_once() {
    let mut snapshot = Game::runtime_lab().snapshot();
    let switch = BlockPosition([8, 1, 10]);
    let wire = BlockPosition([9, 1, 10]);
    let actuator = BlockPosition([10, 1, 10]);
    let source = BlockPosition([11, 1, 10]);
    let destination = BlockPosition([12, 1, 10]);
    for (position, state) in [
        (switch, SIGNAL_SWITCH),
        (wire, SIGNAL_WIRE),
        (actuator, ACTUATOR),
        (source, STONE),
    ] {
        let (section, index) = position.split();
        snapshot.sections.get_mut(&section).unwrap()[index.offset()] = state;
    }
    let mut game = Game::restore(snapshot).unwrap();
    aim_from_lab_floor(&mut game, switch.0);
    action(&mut game, SurvivalAction::Load(0), "Signal enabled");
    assert_eq!(game.world().block(actuator), Some(ACTUATOR));

    let file = Scratch::new();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut restored = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert_eq!(game.snapshot(), restored.snapshot());
    for world in [&mut game, &mut restored] {
        advance(world, 12);
        assert_eq!(world.world().block(actuator), Some(ACTUATOR_ON));
        assert_eq!(world.world().block(source), Some(AIR));
        assert_eq!(world.world().block(destination), Some(STONE));
        assert_eq!(world.world().block(BlockPosition([13, 1, 10])), Some(AIR));
    }
    assert_eq!(game.snapshot(), restored.snapshot());
}

#[test]
fn stonework_reopens_and_a_retired_mortar_returns_flour_without_processing_more() {
    use InventorySlot::{Bag, Grid, Result};
    use engine_core::content::{CRAFTING_TABLE, DIRT, STONE_MORTAR, WAYMARKER_NORTH};

    let bench = BlockPosition([5, 1, 9]);
    let mortar = BlockPosition([8, 1, 6]);
    let marker = BlockPosition([10, 1, 6]);
    let fire = BlockPosition([6, 1, 6]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[bench.split().1.offset()] = CRAFTING_TABLE;
    blocks[mortar.split().1.offset()] = STONE_MORTAR;
    fixture.sections.insert(bench.split().0, blocks);
    fixture.player.feet = [5.5, 1.0, 7.5];
    let mut legacy = serde_json::to_value(fixture.survival.take().unwrap()).unwrap();
    legacy["bench_work"] = serde_json::json!([{
        "position": mortar,
        "inputs": {
            "grid": [engine_core::content::Stack::new(Item::Wheat, 1), null, null, null, null, null, null, null, null],
            "cursor": null,
            "stone_age": true,
        },
        "result": engine_core::content::Stack::new(Item::CoarseFlour, 1),
        "output": engine_core::content::Stack::new(Item::CoarseFlour, 1),
        "remaining": 1,
        "completed": 1,
        "elapsed": 28,
        "mortar": true,
    }]);
    fixture.survival = Some(serde_json::from_value(legacy).unwrap());
    let mut game = Game::restore(fixture).unwrap();
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();

    for (item, count) in [
        (Item::Stone, 4),
        (Item::Cobblestone, 2),
        (Item::Pebble, 1),
        (Item::GrassCord, 3),
        (Item::Stick, 6),
        (Item::Log, 1),
        (Item::WaterCup, 1),
        (Item::BoiledWaterCup, 1),
        (Item::FireDrill, 1),
        (Item::Bark, 1),
        (Item::CookingRack, 1),
    ] {
        let result = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
        assert_eq!(result.outcomes, [Outcome::Control(Ok(item.label()))]);
    }
    let apply = |game: &mut Game, station, movement, expected| {
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: movement,
            },
            expected,
        );
    };
    let put = |game: &mut Game, station, index, item| {
        let bag_slot = slot(game, item);
        apply(game, station, SlotAction::Click(Bag(bag_slot), false), "");
        apply(game, station, SlotAction::Click(Grid(index), true), "");
        if game.survival().unwrap().crafting().cursor().is_some() {
            apply(game, station, SlotAction::Click(Bag(bag_slot), false), "");
        }
    };
    let table = CraftingStation::Table(bench);
    for output in [
        Item::StoneHammer,
        Item::Pebble,
        Item::StoneChisel,
        Item::StoneWaymarker,
    ] {
        aim_from_lab_floor(&mut game, bench.0);
        let grid = engine_core::stoneworking_grid(output).unwrap();
        for (index, item) in grid.into_iter().enumerate() {
            if let Some(item) = item {
                let material = if item == Item::Stone
                    && matches!(output, Item::Pebble | Item::StoneWaymarker)
                {
                    Item::Cobblestone
                } else {
                    item
                };
                put(&mut game, table, index, material);
            }
        }
        apply(
            &mut game,
            table,
            SlotAction::Quick(Result),
            "Workbench order started",
        );
        let duration = game
            .survival()
            .unwrap()
            .workbench(bench)
            .unwrap()
            .duration();
        advance(&mut game, duration / 2);
        if output == Item::Pebble {
            let worn = game
                .survival()
                .unwrap()
                .workbench(bench)
                .unwrap()
                .grid()
                .iter()
                .flatten()
                .find(|stack| stack.item == Item::StoneHammer)
                .unwrap();
            assert_eq!(worn.remaining_durability(), Item::StoneHammer.durability());
            store.save(&game).unwrap();
            game = store.load().unwrap().unwrap();
            assert!(game.survival().unwrap().workbench(bench).unwrap().elapsed > 0);
        }
        advance(&mut game, duration - duration / 2);
        if matches!(output, Item::Pebble | Item::StoneWaymarker) {
            apply(&mut game, table, SlotAction::Quick(Grid(1)), "");
        }
        apply(
            &mut game,
            table,
            SlotAction::Quick(Result),
            "Workbench output taken",
        );
    }
    for item in [Item::StoneHammer, Item::StoneChisel] {
        let tool = game.survival().unwrap().inventory().slots()[slot(&game, item)].unwrap();
        assert_eq!(
            tool.remaining_durability(),
            item.durability().map(|n| n - 1)
        );
    }

    let [x, y, z] = marker.0;
    aim_from_lab_floor(&mut game, [x, y - 1, z]);
    let selected = slot(&game, Item::StoneWaymarker);
    action(&mut game, SurvivalAction::Place(selected), "Block placed");

    let guide = engine_core::guide::entries(true, None);
    assert!(
        guide
            .iter()
            .all(|entry| !entry.uses(Item::StoneMortar) && !entry.gets(Item::StoneMortar))
    );
    assert!(
        guide
            .iter()
            .filter(|entry| entry.gets(Item::CoarseFlour))
            .all(|entry| entry.uses(Item::WaterMill))
    );
    assert!(
        guide
            .iter()
            .any(|entry| entry.uses(Item::Wheat) && entry.gets(Item::Porridge))
    );
    assert!(engine_core::stoneworking_grid(Item::StoneMortar).is_none());

    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(game.world().block(marker), Some(WAYMARKER_NORTH));
    advance(&mut game, 120);
    assert_eq!(
        game.survival().unwrap().workbench(mortar).unwrap().elapsed,
        28
    );
    aim_from_lab_floor(&mut game, mortar.0);
    apply(
        &mut game,
        CraftingStation::Mortar(mortar),
        SlotAction::Quick(Result),
        "Workbench is outside reach",
    );
    action(
        &mut game,
        SurvivalAction::Mine(BAG_SIZE - 1),
        "Block mined - move close to pick up",
    );
    assert!(game.survival().unwrap().workbench(mortar).is_none());
    collect_ground(&mut game, mortar.0, Item::Wheat, 0);
    collect_ground(&mut game, mortar.0, Item::CoarseFlour, 0);
    collect_ground(&mut game, mortar.0, Item::StoneMortar, 0);
    assert_eq!(count(&game, Item::Wheat), 1);
    assert_eq!(count(&game, Item::CoarseFlour), 1);
    let old_mortar = slot(&game, Item::StoneMortar);
    action(
        &mut game,
        SurvivalAction::Place(old_mortar),
        "This retired workstation cannot be placed",
    );

    let [x, y, z] = fire.0;
    aim_from_lab_floor(&mut game, [x, y - 1, z]);
    let stick = slot(&game, Item::Stick);
    action(&mut game, SurvivalAction::Place(stick), "Block placed");
    assert_eq!(game.aim().unwrap().block, fire);
    let load = |game: &mut Game, item, expected| {
        let held = slot(game, item);
        action(game, SurvivalAction::Load(held), expected);
    };
    load(&mut game, Item::Log, "Campfire fuel added");
    load(&mut game, Item::Bark, "Campfire tinder added");
    load(&mut game, Item::FireDrill, "Campfire lit");
    load(&mut game, Item::CoarseFlour, "先在火堆上装烤架");
    mount_cooking_rack(&mut game);
    load(&mut game, Item::CoarseFlour, "Food placed on cooking rack");
    load(&mut game, Item::WaterCup, "Use a cup of boiled water");
    advance(&mut game, 100);
    assert!(
        game.survival()
            .unwrap()
            .campfire(fire)
            .unwrap()
            .progress
            .is_none()
    );
    load(
        &mut game,
        Item::BoiledWaterCup,
        "Boiled water added to flour",
    );
    assert_eq!(count(&game, Item::Cup), 1);
    assert_eq!(count(&game, Item::WaterCup), 1);
    advance(&mut game, 100);
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    advance(&mut game, 500);
    let empty = BAG_SIZE - 1;
    assert!(game.survival().unwrap().inventory().slots()[empty].is_none());
    action(
        &mut game,
        SurvivalAction::Load(empty),
        "Food or water taken",
    );
    assert_eq!(count(&game, Item::Flatbread), 1);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_hot_meal,
        Some(fire)
    );
    action(
        &mut game,
        SurvivalAction::Mine(empty),
        "Campfire extinguished",
    );
    assert_eq!(count(&game, Item::Flatbread), 1);
    store.save(&game).unwrap();
    assert_eq!(store.load().unwrap().unwrap().snapshot(), game.snapshot());
}

#[test]
fn handbook_remembers_collected_wild_seed_without_a_return_trip_task() {
    use engine_core::{
        CropKind, StoneAgeTask,
        content::{DIRT, STRIPPED_LOG, WILD_ONION},
    };

    let bench = BlockPosition([4, 1, 12]);
    let crop = BlockPosition([12, 1, 3]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [4.5, 1.0, 14.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[bench.split().1.offset()] = STRIPPED_LOG;
    blocks[crop.split().1.offset()] = WILD_ONION;
    let soil = crop.checked_offset([0, -1, 0]).unwrap();
    let open_face = soil.checked_offset([0, 0, 1]).unwrap();
    blocks[open_face.split().1.offset()] = AIR;
    fixture.sections.insert(bench.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    for item in [Item::CrudeStoneTool, Item::Seeds] {
        let result = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count: 1,
            })],
        );
        assert_eq!(result.outcomes, [Outcome::Control(Ok(item.label()))]);
    }
    aim_from_lab_floor(&mut game, bench.0);
    let tool = slot(&game, Item::CrudeStoneTool);
    let hold = Motion {
        held_slot: Some(tool),
        use_held: true,
        ..Motion::default()
    };
    let start = |game: &mut Game| {
        let step = game.step(hold, &[Action::Survival(SurvivalAction::Load(tool))]);
        assert_eq!(
            step.outcomes,
            [Outcome::SurvivalMessage("Carving workbench")]
        );
    };
    let fraction = |game: &Game| {
        game.survival()
            .unwrap()
            .handwork_progress(bench, game.tick())
    };
    let original = game.world().block(bench);
    start(&mut game);
    game.step(Motion::default(), &[]);
    assert_eq!(fraction(&game), None);
    assert_eq!(game.world().block(bench), original);

    start(&mut game);
    assert_eq!(fraction(&game), Some(1.0 / 80.0));
    game.step(
        Motion {
            look: [std::f32::consts::PI, 0.0],
            ..hold
        },
        &[],
    );
    assert_eq!(fraction(&game), None);
    assert_eq!(game.world().block(bench), original);

    aim_from_lab_floor(&mut game, bench.0);
    start(&mut game);
    for _ in 1..79 {
        game.step(hold, &[]);
    }
    assert_eq!(game.world().block(bench), original);
    game.step(hold, &[]);
    assert_eq!(fraction(&game), None);
    let progress = |game: &Game| {
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .clone()
    };
    assert_eq!(progress(&game).workbench_site, Some(bench));
    assert!(!progress(&game).achieved(StoneAgeTask::Tool));
    assert!(progress(&game).foraged_seed().is_none());
    assert!(!progress(&game).achieved(StoneAgeTask::SeedTrip));

    let mut view = game.snapshot();
    view.player.feet = [12.5, 1.0, 5.75];
    view.player.yaw = 0.0;
    view.player.pitch = (0.60 - view.player.eye()[1]).atan2(1.75);
    game = Game::restore(view).unwrap();
    assert_eq!(game.aim().unwrap().block, soil);
    action(
        &mut game,
        SurvivalAction::Mine(BAG_SIZE - 1),
        "Block mined - move close to pick up",
    );
    assert_eq!(game.world().block(soil), Some(AIR));
    assert_eq!(game.world().block(crop), Some(AIR));
    let loot = game.survival().unwrap().drops();
    assert!(
        loot.iter()
            .any(|drop| drop.position == crop && drop.stack.item == Item::Onion)
    );
    assert!(
        loot.iter()
            .any(|drop| drop.position == crop && drop.stack.seed_line().is_some())
    );
    assert!(progress(&game).foraged_seed().is_none());
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    collect_ground(&mut game, crop.0, Item::Seeds, 1);
    let source = progress(&game).foraged_seed().unwrap();
    assert_eq!(source.crop, CropKind::Onion);
    assert_eq!(source.source, crop);
    assert_eq!(progress(&game).seed_source(CropKind::Onion), Some(source));
    assert_eq!(progress(&game).seed_source(CropKind::Wheat), None);
    assert!(!progress(&game).achieved(StoneAgeTask::SeedTrip));
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(progress(&game).foraged_seed(), Some(source));

    let mut view = game.snapshot();
    view.player.feet = [12.5, 1.0, 5.75];
    view.player.vertical_speed = 0.0;
    view.player.horizontal_motion = [0.0; 2];
    game = Game::restore(view).unwrap();
    for _ in 0..160 {
        let player = game.player();
        let dx = 4.5 - player.feet[0];
        let dz = 10.5 - player.feet[2];
        let yaw = dx.atan2(-dz);
        game.step(
            Motion {
                forward: 1.0,
                look: [yaw - player.yaw, -player.pitch],
                ..Motion::default()
            },
            &[],
        );
    }
    assert!(!progress(&game).achieved(StoneAgeTask::SeedTrip));
    store.save(&game).unwrap();
    let game = store.load().unwrap().unwrap();
    assert_eq!(progress(&game).seed_source(CropKind::Onion), Some(source));
    assert!(!progress(&game).achieved(StoneAgeTask::SeedTrip));
}

#[test]
fn stack_uses_the_registry_id_and_nested_attributes_without_losing_old_data() {
    use engine_core::{CropKind, SeedLine, content::Stack};
    let old: engine_core::content::Stack =
        serde_json::from_str(r#"{"item":"stone_pick","count":1,"damage":7}"#).unwrap();
    let saved = serde_json::to_value(old).unwrap();
    assert_eq!(saved["item"], "minecraft:stone_pickaxe");
    assert_eq!(saved["attributes"]["damage"], 7);
    assert!(saved.get("damage").is_none());
    assert_eq!(serde_json::from_value::<Stack>(saved).unwrap(), old);
    let seed = Stack::seeds(SeedLine::standard(CropKind::Rice), 3);
    let saved = serde_json::to_value(seed).unwrap();
    assert_eq!(saved["item"], "sandbox:seeds");
    assert_eq!(serde_json::from_value::<Stack>(saved).unwrap(), seed);
    assert!(
        serde_json::from_str::<Stack>(
            r#"{"item":"sandbox:nonexistent","count":1,"attributes":{}}"#
        )
        .is_err()
    );
}

#[test]
fn fresh_cheese_requires_heat_then_filter_drain_and_returns_cup_and_cloth() {
    use engine_core::{
        content::DIRT,
        dairy::{CURD_SECONDS, DRAIN_SECONDS, REST_SECONDS},
    };
    let stove = BlockPosition([5, 1, 6]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.tick = 5400;
    fixture.player.feet = [5.5, 1.0, 8.25];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    fixture.sections.insert(stove.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [
        (Item::StoneStove, 1),
        (Item::CeramicPot, 1),
        (Item::MilkCup, 2),
        (Item::Apple, 1),
        (Item::FilterCloth, 1),
        (Item::Log, 1),
        (Item::Bark, 1),
        (Item::FireDrill, 1),
    ] {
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
    aim_at(&mut game, [5, 0, 6]);
    let place = slot(&game, Item::StoneStove);
    action(&mut game, SurvivalAction::Place(place), "Block placed");
    let use_at = |game: &mut Game, item, message| {
        aim_at(game, stove.0);
        let held = slot(game, item);
        action(game, SurvivalAction::Load(held), message);
    };
    use_at(&mut game, Item::CeramicPot, "Cooking pot mounted");
    let mut aged = game.snapshot();
    aged.tick += engine_core::WORLD_DAY_TICKS / 2;
    let mut game = Game::restore(aged).unwrap();
    advance(&mut game, 1);

    let stored =
        |game: &Game, item| game.survival().unwrap().inventory().slots()[slot(game, item)].unwrap();
    let reading = |game: &Game, item| {
        game.survival()
            .unwrap()
            .food_freshness(stored(game, item))
            .unwrap()
    };
    let milk_age = reading(&game, Item::MilkCup).spoilage;
    assert!((35..75).contains(&milk_age));
    use_at(&mut game, Item::MilkCup, "牛奶倒入陶锅，空杯已返还");
    assert_eq!(count(&game, Item::Cup), 1);
    assert_eq!(count(&game, Item::MilkCup), 1);
    use_at(&mut game, Item::FilterCloth, "锅中牛奶，点火温热");
    assert_eq!(count(&game, Item::FilterCloth), 1);
    use_at(&mut game, Item::Apple, "锅中牛奶，点火温热");
    assert_eq!(count(&game, Item::Apple), 1);
    let view = |game: &Game| game.survival().unwrap().campfire(stove).unwrap();
    assert_eq!(view(&game).progress, Some(0.0));
    advance(&mut game, 45);
    assert_eq!(view(&game).progress, Some(0.0));

    use_at(&mut game, Item::Log, "Campfire fuel added");
    use_at(&mut game, Item::Bark, "Campfire tinder added");
    use_at(&mut game, Item::FireDrill, "Campfire lit");
    advance(&mut game, CURD_SECONDS * 20 + 20);
    assert_eq!(view(&game).status, "静置凝乳中，可熄火");
    aim_at(&mut game, stove.0);
    action(
        &mut game,
        SurvivalAction::Mine(BAG_SIZE - 1),
        "Campfire extinguished",
    );
    assert!(
        !game
            .world()
            .block(stove)
            .is_some_and(engine_core::content::lit_campfire)
    );

    advance(&mut game, REST_SECONDS * 20);
    assert_eq!(view(&game).status, "凝乳成型，装滤布");
    use_at(&mut game, Item::FilterCloth, "已装滤布，开始沥水");
    assert_eq!(count(&game, Item::FilterCloth), 0);
    advance(&mut game, DRAIN_SECONDS * 10);
    let progress = view(&game).progress;
    assert!(progress.is_some_and(|value| (0.35..0.65).contains(&value)));
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(view(&game).progress, progress);
    assert_eq!(count(&game, Item::FreshCheese), 0);
    advance(&mut game, DRAIN_SECONDS * 20);
    assert_eq!(view(&game).status, "鲜奶酪已成，用空手取出");
    let mut blocked = Game::restore(game.snapshot()).unwrap();
    let empty_slots = |game: &Game| {
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .filter(|x| x.is_none())
            .count()
    };
    while empty_slots(&blocked) > 1 {
        let outcome = blocked.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item: Item::Dirt,
                count: 64,
            })],
        );
        assert_eq!(outcome.outcomes, [Outcome::Control(Ok(Item::Dirt.label()))]);
    }
    let only_empty = blocked
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(Option::is_none)
        .unwrap();
    aim_at(&mut blocked, stove.0);
    action(
        &mut blocked,
        SurvivalAction::Load(only_empty),
        "背包需要给奶酪和滤布留位置",
    );
    assert_eq!(count(&blocked, Item::FreshCheese), 0);
    assert_eq!(count(&blocked, Item::FilterCloth), 0);
    assert_eq!(view(&blocked).status, "鲜奶酪已成，用空手取出");

    aim_at(&mut game, stove.0);
    action(
        &mut game,
        SurvivalAction::Load(BAG_SIZE - 1),
        "已取鲜奶酪和滤布",
    );
    assert_eq!(count(&game, Item::FilterCloth), 1);
    assert_eq!(count(&game, Item::FreshCheese), 1);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_fresh_cheese,
        Some(stove)
    );
    assert!((milk_age..=milk_age + 6).contains(&reading(&game, Item::FreshCheese).spoilage));
    let cheese = slot(&game, Item::FreshCheese);
    action(&mut game, SurvivalAction::Eat(cheese), "Fresh cheese eaten");

    let mut spoiled = game.snapshot();
    spoiled.tick += engine_core::WORLD_DAY_TICKS;
    let mut game = Game::restore(spoiled).unwrap();
    advance(&mut game, 1);
    assert_eq!(
        reading(&game, Item::MilkCup).stage,
        engine_core::food_freshness::Stage::Spoiled
    );
    use_at(&mut game, Item::MilkCup, "腐败食材无法烹煮");
    assert_eq!(count(&game, Item::MilkCup), 1);
    assert_eq!(count(&game, Item::Cup), 1);
}

#[test]
fn grain_sack_moves_three_stacks_of_one_dry_grain_through_sqlite_and_into_the_cabinet() {
    use engine_core::content::{ADVANCED_WORKBENCH, DIRT};
    let bench = BlockPosition([6, 1, 6]);
    let cabinet = BlockPosition([9, 1, 8]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.tick = 5400;
    fixture.player.feet = [6.5, 1.0, 8.25];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[bench.split().1.offset()] = ADVANCED_WORKBENCH;
    fixture.sections.insert(bench.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [
        (Item::CottonCloth, 2),
        (Item::CottonThread, 1),
        (Item::Wheat, 64),
        (Item::Wheat, 64),
        (Item::Wheat, 64),
        (Item::Wheat, 10),
        (Item::Rice, 2),
        (Item::Seeds, 1),
        (Item::GrainCabinet, 1),
    ] {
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
    aim_at(&mut game, bench.0);
    let stage = CraftingStation::AdvancedTable(bench);
    let recipe = engine_core::guide::entries(true, None)
        .iter()
        .find_map(|entry| {
            entry
                .gets(Item::GrainSack)
                .then(|| entry.transfer_for(stage))
                .flatten()
        })
        .unwrap();
    let click = |station, action| SurvivalAction::Inventory { station, action };
    action(&mut game, click(stage, SlotAction::FillRecipe(recipe)), "");
    action(
        &mut game,
        click(stage, SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut game, 100);
    aim_at(&mut game, bench.0);
    action(
        &mut game,
        click(stage, SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );
    assert_eq!(count(&game, Item::CottonCloth), 0);

    let hand = slot(&game, Item::GrainSack);
    let open = |game: &mut Game| {
        let step = game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenGrainSack(hand))],
        );
        match step.outcomes.as_slice() {
            [Outcome::GrainSackOpened(id)] => *id,
            other => panic!("unexpected grain sack response {other:?}"),
        }
    };
    let id = open(&mut game);
    let station = CraftingStation::GrainSack(id);
    let rice = slot(&game, Item::Rice);
    let seeds = slot(&game, Item::Seeds);
    let quick = |i| click(station, SlotAction::Quick(InventorySlot::Bag(i)));
    let wheat = slot(&game, Item::Wheat);
    action(&mut game, quick(wheat), "");
    action(&mut game, quick(rice), "一只粮袋只能装同种干料");
    action(&mut game, quick(seeds), "粮袋可装干谷、干豆、干粉和干秆");
    assert_eq!(count(&game, Item::Rice), 2);
    assert_eq!(count(&game, Item::Seeds), 1);
    for _ in 0..3 {
        let wheat = slot(&game, Item::Wheat);
        action(&mut game, quick(wheat), "");
    }
    let slots = |game: &Game| *game.survival().unwrap().grain_sack_slots(id).unwrap();
    assert_eq!(slots(&game).map(|slot| slot.unwrap().count), [64; 3]);
    assert_eq!(count(&game, Item::Wheat), 10);
    let transferred = |game: &Game| {
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_grain_transfer
    };
    assert!(!transferred(&game));

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(open(&mut game), id);
    let sample = slots(&game)[0].unwrap();
    action(
        &mut game,
        click(
            station,
            SlotAction::QuickMatching(InventorySlot::Container(0), sample),
        ),
        "",
    );
    assert_eq!(count(&game, Item::Wheat), 202);
    assert!(slots(&game).iter().all(Option::is_none));
    assert!(transferred(&game));
    action(&mut game, SurvivalAction::CloseInventory, "");

    aim_at(&mut game, [9, 0, 8]);
    let item = slot(&game, Item::GrainCabinet);
    action(&mut game, SurvivalAction::Place(item), "Block placed");
    aim_at(&mut game, cabinet.0);
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(cabinet))]
        )
        .outcomes,
        [Outcome::ChestOpened(cabinet)]
    );
    let wheat = slot(&game, Item::Wheat);
    action(
        &mut game,
        click(
            CraftingStation::GrainCabinet(cabinet),
            SlotAction::Quick(InventorySlot::Bag(wheat)),
        ),
        "",
    );
    let stored = game
        .survival()
        .unwrap()
        .output_bin(cabinet)
        .unwrap()
        .slots()[0]
        .unwrap();
    assert_eq!((stored.item, stored.count), (Item::Wheat, 64));
    assert_eq!(count(&game, Item::Wheat), 138);
    store.save(&game).unwrap();
    assert!(transferred(&store.load().unwrap().unwrap()));
}

#[test]
fn meal_box_opens_in_hand_limits_four_portions_and_keeps_freshness_through_a_save() {
    use engine_core::{
        content::{ADVANCED_WORKBENCH, DIRT},
        meal_box::CAPACITY,
    };
    let bench = BlockPosition([6, 1, 6]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.tick = 5400;
    fixture.player.feet = [6.5, 1.0, 8.25];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[bench.split().1.offset()] = ADVANCED_WORKBENCH;
    fixture.sections.insert(bench.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [
        (Item::Lumber, 3),
        (Item::GrassCord, 1),
        (Item::MeatSoup, 6),
        (Item::Beef, 1),
    ] {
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
    aim_at(&mut game, bench.0);
    let station = CraftingStation::AdvancedTable(bench);
    let recipe = engine_core::guide::entries(true, None)
        .iter()
        .find_map(|entry| {
            entry
                .gets(Item::MealBox)
                .then(|| entry.transfer_for(station))
                .flatten()
        })
        .unwrap();
    let click = |station, action| SurvivalAction::Inventory { station, action };
    action(
        &mut game,
        click(station, SlotAction::FillRecipe(recipe)),
        "",
    );
    action(
        &mut game,
        click(station, SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut game, 100);
    aim_at(&mut game, bench.0);
    action(
        &mut game,
        click(station, SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );

    let hand = slot(&game, Item::MealBox);
    let mut snapshot = game.snapshot();
    snapshot.tick += engine_core::WORLD_DAY_TICKS;
    let mut game = Game::restore(snapshot).unwrap();
    let open = |game: &mut Game, slot| {
        let step = game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenMealBox(slot))],
        );
        match step.outcomes.as_slice() {
            [Outcome::MealBoxOpened(id)] => *id,
            other => panic!("unexpected meal box response {other:?}"),
        }
    };
    let id = open(&mut game, hand);
    let station = CraftingStation::MealBox(id);
    let rations = slot(&game, Item::MeatSoup);
    let raw = slot(&game, Item::Beef);
    let reading = |game: &Game, stack| game.survival().unwrap().food_freshness(stack).unwrap();
    let bag_stack =
        |game: &Game, slot: usize| game.survival().unwrap().inventory().slots()[slot].unwrap();
    let stock = |game: &Game| game.survival().unwrap().meal_box_slots(id).unwrap()[0];
    let before = reading(&game, bag_stack(&game, rations));
    assert!(before.spoilage >= 25);
    action(
        &mut game,
        click(station, SlotAction::Quick(InventorySlot::Bag(raw))),
        "餐盒只能装已做好的食物",
    );
    action(
        &mut game,
        click(station, SlotAction::Quick(InventorySlot::Bag(rations))),
        "",
    );
    assert_eq!(count(&game, Item::MeatSoup), 2);
    assert_eq!(stock(&game).unwrap().count, CAPACITY);
    assert_eq!(reading(&game, stock(&game).unwrap()), before);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_packed_meal
    );
    action(
        &mut game,
        click(
            station,
            SlotAction::Click(InventorySlot::Container(1), false),
        ),
        "Inventory slot unavailable",
    );

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(open(&mut game, hand), id);
    assert_eq!(reading(&game, stock(&game).unwrap()), before);

    let mut snapshot = game.snapshot();
    snapshot.tick += engine_core::WORLD_DAY_TICKS;
    let mut game = Game::restore(snapshot).unwrap();
    assert_eq!(open(&mut game, hand), id);
    let same = reading(&game, stock(&game).unwrap());
    assert!(same.spoilage > before.spoilage);
    assert!(same.spoilage < reading(&game, bag_stack(&game, rations)).spoilage);

    action(
        &mut game,
        click(
            station,
            SlotAction::Click(InventorySlot::Container(0), true),
        ),
        "",
    );
    assert_eq!(stock(&game).unwrap().count, CAPACITY / 2);
    let portion = game.survival().unwrap().crafting().cursor().unwrap();
    assert_eq!(portion.count, CAPACITY / 2);
    assert_eq!(reading(&game, portion), same);
    action(&mut game, SurvivalAction::CloseInventory, "");
    assert_eq!(count(&game, Item::MeatSoup), 4);
    assert_eq!(stock(&game).unwrap().count, 2);
}

#[test]
fn cellar_shelf_recognizes_the_room_and_preserves_actual_inventory() {
    use engine_core::{
        cellar::Survey,
        content::{CELLAR_SHELF, DIRT, GATE_X},
    };

    let act = |game: &mut Game, event| {
        game.step(Motion::default(), &[Action::Survival(event)])
            .outcomes[0]
            .clone()
    };
    let shelf = BlockPosition([6, 1, 6]);
    let gate = BlockPosition([7, 1, 4]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.tick = 5400;
    fixture.player.feet = [6.5, 1.0, 8.25];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut block = |at: [i32; 3], state| {
        blocks[BlockPosition(at).split().1.offset()] = state;
    };
    for x in 4..=10 {
        for z in 4..=10 {
            for y in 0..=3 {
                if [0, 3].contains(&y) || [4, 10].contains(&x) || [4, 10].contains(&z) {
                    block([x, y, z], DIRT);
                }
            }
        }
    }
    block(gate.0, GATE_X);
    block([7, 2, 4], AIR);
    fixture.sections.insert(shelf.split().0, blocks);

    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [(Item::CellarShelf, 1), (Item::Beef, 3), (Item::Stone, 1)] {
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
    aim_at(&mut game, [6, 0, 6]);
    let place = slot(&game, Item::CellarShelf);
    action(&mut game, SurvivalAction::Place(place), "Block placed");
    let state = game.world().block(shelf).unwrap();
    assert!(engine_core::cellar::is_shelf(state));
    assert_ne!(state, CELLAR_SHELF);
    assert_eq!(
        game.world().cellar_survey(shelf),
        Survey::Formed { entrance: gate }
    );
    aim_at(&mut game, shelf.0);
    assert_eq!(
        act(&mut game, SurvivalAction::OpenChest(shelf)),
        Outcome::ChestOpened(shelf)
    );
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_cellar_shelf,
        Some(shelf)
    );

    let station = CraftingStation::CellarShelf(shelf);
    let beef = slot(&game, Item::Beef);
    let stone = slot(&game, Item::Stone);
    let put = |slot| SurvivalAction::Inventory {
        station,
        action: SlotAction::Quick(InventorySlot::Bag(slot)),
    };
    action(&mut game, put(stone), "窖架用来存食物");
    assert_eq!(count(&game, Item::Stone), 1);
    action(&mut game, put(beef), "");
    assert_eq!(count(&game, Item::Beef), 0);
    let stock = |game: &Game| game.survival().unwrap().output_bin(shelf).unwrap().slots()[0];
    let food = |game: &Game| {
        game.survival()
            .unwrap()
            .food_freshness(stock(game).unwrap())
            .unwrap()
    };
    let amount = |game: &Game| stock(game).map(|stack| (stack.item, stack.count));
    let day = engine_core::WORLD_DAY_TICKS;
    let skip = |game: &Game| {
        let mut fixture = game.snapshot();
        fixture.tick += day;
        let mut game = Game::restore(fixture).unwrap();
        advance(&mut game, 1);
        game
    };
    assert_eq!(amount(&game), Some((Item::Beef, 3)));
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_cellar_food,
        Some(shelf)
    );
    let game = skip(&game);
    let preserved = food(&game);
    assert!((2..20).contains(&preserved.spoilage));

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(amount(&game), Some((Item::Beef, 3)));
    assert_eq!(food(&game), preserved);
    assert_eq!(
        game.world().cellar_survey(shelf),
        Survey::Formed { entrance: gate }
    );

    let close = SurvivalAction::CloseChest(shelf);
    act(&mut game, close);
    let hole = [6, 3, 8];
    aim_at(&mut game, hole);
    act(&mut game, SurvivalAction::Mine(BAG_SIZE - 1));
    assert_eq!(game.world().block(BlockPosition(hole)), Some(AIR));
    assert!(!matches!(
        game.world().cellar_survey(shelf),
        Survey::Formed { .. }
    ));
    assert_eq!(amount(&game), Some((Item::Beef, 3)));
    assert_eq!(food(&game), preserved);
    let mut game = skip(&game);
    assert!(food(&game).spoilage >= preserved.spoilage + 20);

    aim_at(&mut game, shelf.0);
    assert_eq!(
        act(&mut game, SurvivalAction::OpenChest(shelf)),
        Outcome::ChestOpened(shelf)
    );
    action(
        &mut game,
        SurvivalAction::Inventory {
            station,
            action: SlotAction::Quick(InventorySlot::Container(0)),
        },
        "",
    );
    assert_eq!(stock(&game), None);
    assert_eq!(count(&game, Item::Beef), 3);
}

#[test]
fn drying_rack_keeps_progress_and_gives_one_collectible_batch() {
    use engine_core::content::{ADVANCED_WORKBENCH, DIRT, DRYING_RACK};

    let at = BlockPosition([8, 1, 8]);
    let bench = BlockPosition([5, 1, 8]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [8.5, 1.0, 10.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[BlockPosition([8, 4, 8]).split().1.offset()] = DIRT;
    blocks[bench.split().1.offset()] = ADVANCED_WORKBENCH;
    fixture.sections.insert(at.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [
        (Item::Lumber, 2),
        (Item::Stick, 2),
        (Item::GrassCord, 1),
        (Item::Carrot, 2),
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
            [Outcome::Control(Ok(item.label()))]
        );
    }
    aim_at(&mut game, bench.0);
    let station = CraftingStation::AdvancedTable(bench);
    let rule = engine_core::guide::entries(true, None)
        .iter()
        .find_map(|entry| {
            entry
                .gets(Item::DryingRack)
                .then(|| entry.transfer_for(station))
                .flatten()
        })
        .unwrap();
    let apply = |game: &mut Game, event, message| {
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: event,
            },
            message,
        );
    };
    apply(&mut game, SlotAction::FillRecipe(rule), "");
    apply(
        &mut game,
        SlotAction::Quick(InventorySlot::Result),
        "Workbench order started",
    );
    advance(&mut game, 65);
    aim_at(&mut game, bench.0);
    apply(
        &mut game,
        SlotAction::Quick(InventorySlot::Result),
        "Workbench output taken",
    );
    aim_at(&mut game, [8, 0, 8]);
    assert_eq!(game.aim().unwrap().face, [0, 1, 0]);
    let rack = slot(&game, Item::DryingRack);
    action(&mut game, SurvivalAction::Place(rack), "Block placed");
    assert_eq!(game.world().block(at), Some(DRYING_RACK));
    aim_at(&mut game, at.0);
    let carrot = slot(&game, Item::Carrot);
    action(
        &mut game,
        SurvivalAction::Load(carrot),
        "Material hung on drying rack",
    );
    action(
        &mut game,
        SurvivalAction::Load(carrot),
        "Use an empty hand to take the material off the rack",
    );
    assert_eq!(count(&game, Item::Carrot), 1);

    advance(&mut game, 20 * 31);
    let progress = |game: &Game| game.survival().unwrap().drying_at(at).unwrap();
    let before = progress(&game);
    assert!(before.progress > 0.0 && before.progress < 1.0 && !before.ready);
    assert_eq!(before.item.item, Item::Carrot);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(progress(&game).progress, before.progress);
    advance(&mut game, 20 * 75);
    assert!(progress(&game).ready);
    assert_eq!(progress(&game).item.item, Item::DriedVegetables);
    assert_eq!(count(&game, Item::DriedVegetables), 0);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_dried_food
            .is_none()
    );
    aim_at(&mut game, at.0);
    let hand = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(Option::is_none)
        .unwrap();
    action(
        &mut game,
        SurvivalAction::Load(hand),
        "Dried goods collected",
    );
    assert_eq!(count(&game, Item::DriedVegetables), 1);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_dried_food,
        Some(at)
    );
    assert!(game.survival().unwrap().drying_at(at).is_none());
}

#[test]
fn t1_kitchen_keeps_two_parts_drawer_and_reserved_meals_through_save() {
    use engine_core::{
        HorizontalFacing,
        content::{ADVANCED_WORKBENCH, DIRT},
        kitchen::{Kitchen, Part},
    };

    let anchor = BlockPosition([8, 1, 8]);
    let drawer = BlockPosition([9, 1, 8]);
    let table = BlockPosition([5, 1, 5]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [7.5, 1.0, 5.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    blocks[table.split().1.offset()] = ADVANCED_WORKBENCH;
    blocks[drawer.split().1.offset()] = DIRT;
    fixture.sections.insert(table.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    for (item, count) in [
        (Item::Lumber, 6),
        (Item::GrassCord, 2),
        (Item::Stone, 1),
        (Item::BakedPotato, 2),
        (Item::Carrot, 2),
        (Item::RoastedEgg, 1),
        (Item::Bowl, 2),
        (Item::Porridge, 1),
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
            [Outcome::Control(Ok(item.label()))]
        );
    }
    let apply = |game: &mut Game, station, event, message| {
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: event,
            },
            message,
        );
    };
    let table_station = CraftingStation::AdvancedTable(table);
    let entries = engine_core::guide::entries(true, None);
    let recipe = entries
        .iter()
        .find_map(|entry| {
            entry
                .gets(Item::KitchenTable)
                .then(|| entry.transfer_for(table_station))
                .flatten()
        })
        .unwrap();
    aim_at(&mut game, table.0);
    apply(&mut game, table_station, SlotAction::FillRecipe(recipe), "");
    apply(
        &mut game,
        table_station,
        SlotAction::Quick(InventorySlot::Result),
        "Workbench order started",
    );
    advance(&mut game, 100);
    aim_at(&mut game, table.0);
    apply(
        &mut game,
        table_station,
        SlotAction::Quick(InventorySlot::Result),
        "Workbench output taken",
    );

    let view = |game: &mut Game, feet: [f32; 3], target: [f32; 3]| {
        let mut snapshot = game.snapshot();
        snapshot.player.feet = feet;
        snapshot.player.vertical_speed = 0.0;
        snapshot.player.horizontal_motion = [0.0; 2];
        let [x, y, z] = snapshot.player.eye();
        snapshot.player.yaw = (target[0] - x).atan2(z - target[2]);
        snapshot.player.pitch = (target[1] - y).atan2((target[0] - x).hypot(target[2] - z));
        *game = Game::restore(snapshot).unwrap();
    };
    let aim_site = |game: &mut Game| {
        view(game, [8.5, 1.0, 6.4], [8.5, 1.0, 8.5]);
        let hit = game.aim().unwrap();
        assert_eq!(hit.block.checked_offset(hit.face), Some(anchor));
    };
    aim_site(&mut game);
    let table_slot = slot(&game, Item::KitchenTable);
    action(
        &mut game,
        SurvivalAction::Place(table_slot),
        "The kitchen table needs two clear blocks on flat support",
    );
    assert_eq!(count(&game, Item::KitchenTable), 1);
    assert_eq!(game.world().block(anchor), Some(AIR));
    aim_at(&mut game, drawer.0);
    action(
        &mut game,
        SurvivalAction::Mine(BAG_SIZE - 1),
        "Block mined - move close to pick up",
    );
    aim_site(&mut game);
    action(&mut game, SurvivalAction::Place(table_slot), "Block placed");
    assert_eq!(count(&game, Item::KitchenTable), 0);
    assert_eq!(
        game.world().block(anchor),
        Some(Part::Table.state(HorizontalFacing::North))
    );
    let drawer_state = |open| Part::Drawer { open }.state(HorizontalFacing::North);
    assert_eq!(game.world().block(drawer), Some(drawer_state(false)));

    let kitchen = CraftingStation::Kitchen(anchor);
    let aim_top = |game: &mut Game| {
        view(game, [9.5, 2.1, 10.6], [9.5, 2.0, 8.5]);
        assert_eq!(
            Kitchen::station(game.world(), game.aim().unwrap()),
            Some(kitchen)
        );
    };
    aim_top(&mut game);
    action(
        &mut game,
        SurvivalAction::OpenChest(drawer),
        "Aim at the front of the kitchen drawer",
    );
    view(&mut game, [9.4, 1.0, 6.4], [9.4, 1.55, 8.4]);
    let storage = CraftingStation::KitchenDrawer(drawer);
    assert_eq!(
        Kitchen::station(game.world(), game.aim().unwrap()),
        Some(storage)
    );
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(drawer))]
        )
        .outcomes,
        [Outcome::ChestOpened(drawer)]
    );
    assert_eq!(game.world().block(drawer), Some(drawer_state(true)));
    let stored_bowls = slot(&game, Item::Bowl);
    apply(
        &mut game,
        storage,
        SlotAction::Quick(InventorySlot::Bag(stored_bowls)),
        "",
    );
    assert_eq!(count(&game, Item::Bowl), 0);
    let stone = slot(&game, Item::Stone);
    apply(
        &mut game,
        storage,
        SlotAction::Quick(InventorySlot::Bag(stone)),
        "厨台抽屉可存食材和器具",
    );
    assert_eq!(count(&game, Item::Stone), 1);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(
        game.survival().unwrap().output_bin(drawer).unwrap().slots()[0]
            .unwrap()
            .count,
        2
    );
    apply(
        &mut game,
        storage,
        SlotAction::Quick(InventorySlot::Container(0)),
        "",
    );
    action(&mut game, SurvivalAction::CloseChest(drawer), "");
    assert_eq!(game.world().block(drawer), Some(drawer_state(false)));

    let recipe = entries
        .iter()
        .find(|entry| entry.gets(Item::WheatDough))
        .unwrap();
    assert_eq!(recipe.transfer_for(CraftingStation::Player), None);
    assert_eq!(recipe.transfer_for(table_station), None);
    for item in [Item::FineFlour, Item::WaterCup] {
        let outcome = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count: 1,
            })],
        );
        assert_eq!(outcome.outcomes, [Outcome::Control(Ok(item.label()))]);
    }
    aim_top(&mut game);
    apply(
        &mut game,
        kitchen,
        SlotAction::FillRecipe(recipe.transfer_for(kitchen).unwrap()),
        "",
    );
    apply(
        &mut game,
        kitchen,
        SlotAction::Quick(InventorySlot::Result),
        "Workbench order started",
    );
    advance(&mut game, 20);
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    assert_eq!(count(&game, Item::WheatDough), 0);
    advance(&mut game, 85);
    aim_top(&mut game);
    apply(
        &mut game,
        kitchen,
        SlotAction::Quick(InventorySlot::Result),
        "Workbench output taken",
    );
    assert_eq!(count(&game, Item::WheatDough), 1);
    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    assert_eq!(progress.first_kitchen_table, Some(anchor));
    assert_eq!(progress.first_powered_product, None);

    aim_top(&mut game);
    action(
        &mut game,
        SurvivalAction::Mine(BAG_SIZE - 1),
        "Kitchen table taken down",
    );
    assert_eq!(game.world().block(drawer), Some(AIR));
    assert_eq!(game.world().block(anchor), Some(AIR));
    let drops = game.survival().unwrap().drops();
    assert_eq!(
        drops
            .iter()
            .filter(|drop| drop.stack.item == Item::KitchenTable)
            .count(),
        1
    );
}

#[test]
fn cart_crafts_tows_and_preserves_cargo_across_a_save() {
    use engine_core::content::{ADVANCED_WORKBENCH, DIRT};

    let bench = BlockPosition([4, 1, 8]);
    let ground = BlockPosition([7, 0, 8]);
    let barrier = BlockPosition([7, 1, 7]);
    let table = CraftingStation::AdvancedTable(bench);
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    snapshot.sections.clear();
    for page_z in 0..2 {
        let page = engine_core::SectionPosition::new([0, 0, page_z]).unwrap();
        let mut terrain = vec![AIR; SECTION_BLOCKS];
        for x in 0..16 {
            for z in (page_z * 16)..((page_z + 1) * 16) {
                terrain[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
            }
        }
        snapshot.sections.insert(page, terrain);
    }
    for (at, state) in [(bench, ADVANCED_WORKBENCH), (barrier, STONE)] {
        let (page, cell) = at.split();
        snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = state;
    }
    snapshot.player.feet = [4.5, 1.0, 10.5];
    let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    mode["vitals"]["spawn"] = serde_json::json!([4, 1, 10]);
    snapshot.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(snapshot).unwrap();
    for (item, count) in [
        (Item::Lumber, 17),
        (Item::Stone, 2),
        (Item::GrassCord, 1),
        (Item::Wheat, 17),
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
            [Outcome::Control(Ok(item.label()))]
        );
    }
    for item in [
        Item::WoodenWheelHub,
        Item::WoodenWheelHub,
        Item::WoodenWheel,
        Item::WoodenWheel,
        Item::WoodenCartFrame,
        Item::WoodenCart,
    ] {
        aim_at(&mut game, bench.0);
        let recipe = engine_core::guide::entries(true, None)
            .iter()
            .find_map(|entry| {
                entry
                    .gets(item)
                    .then(|| entry.transfer_for(table))
                    .flatten()
            })
            .unwrap();
        let work = |action| SurvivalAction::Inventory {
            station: table,
            action,
        };
        action(&mut game, work(SlotAction::FillRecipe(recipe)), "");
        action(
            &mut game,
            work(SlotAction::Quick(InventorySlot::Result)),
            "Workbench order started",
        );
        advance(&mut game, 200);
        aim_at(&mut game, bench.0);
        action(
            &mut game,
            work(SlotAction::Quick(InventorySlot::Result)),
            "Workbench output taken",
        );
    }

    aim_from_lab_floor(&mut game, ground.0);
    let selected = slot(&game, Item::WoodenCart);
    action(
        &mut game,
        SurvivalAction::Place(selected),
        "木车需要两格空旷、齐平的实地",
    );
    assert_eq!(count(&game, Item::WoodenCart), 1);
    let mut snapshot = game.snapshot();
    snapshot.sections.get_mut(&barrier.split().0).unwrap()[barrier.split().1.offset()] = AIR;
    game = Game::restore(snapshot).unwrap();
    action(&mut game, SurvivalAction::Place(selected), "木车已放置");
    assert_eq!(count(&game, Item::WoodenCart), 0);
    let get_pose = |game: &Game| {
        let mode = game.survival().unwrap();
        let (id, cart) = mode.wooden_carts().next().unwrap();
        (id, cart.render_pose(1.0))
    };
    let aim_cart = |game: &mut Game| {
        let (id, (center, _, _)) = get_pose(game);
        let mut snapshot = game.snapshot();
        snapshot.player.feet = [center[0], center[1], center[2] + 2.65];
        snapshot.player.yaw = 0.0;
        snapshot.player.pitch = (center[1] + 0.38 - snapshot.player.eye()[1]).atan2(2.65);
        snapshot.player.horizontal_motion = [0.0; 2];
        snapshot.player.vertical_speed = 0.0;
        *game = Game::restore(snapshot).unwrap();
        assert_eq!(game.target_wooden_cart(), Some(id));
    };

    aim_cart(&mut game);
    let (id, (origin, _, _)) = get_pose(&game);
    let open = SurvivalAction::UseWoodenCart { id, hitch: false };
    let toggle = SurvivalAction::UseWoodenCart { id, hitch: true };
    let quick = |slot| SurvivalAction::Inventory {
        station: CraftingStation::WoodenCart(id),
        action: SlotAction::Quick(slot),
    };
    assert_eq!(
        game.step(Motion::default(), &[Action::Survival(open)])
            .outcomes,
        [Outcome::WoodenCartOpened(id)]
    );
    {
        use engine_core::content::Stack;
        use serde_json::json;

        let mut saved = game.snapshot();
        let mut mode = serde_json::to_value(saved.survival.take().unwrap()).unwrap();
        let cart = &mut mode["carts"]["carts"][id.to_string()];
        cart["loaded_at"] = cart["pose"].clone();
        for slot in cart["cargo"].as_array_mut().unwrap() {
            *slot = json!(Stack::new(Item::Stone, 64));
        }
        cart["cargo"][0] = json!(Stack::new(Item::Wheat, 60));
        mode["inventory"]["slots"][8] = json!(Stack::new(Item::Log, 1));
        mode["inventory"]["slots"][9] = json!(Stack::new(Item::Wheat, 3));
        mode["inventory"]["slots"][10] = json!(Stack::new(Item::StoneKnife, 1));
        mode["crafting"]["backpack"] = json!({
            "item": "sandbox:cotton_backpack", "count": 1,
            "attributes": { "seed_bag_id": 1 },
        });
        let mut pack = [None; 9];
        pack[0] = Some(Stack::new(Item::Wheat, 7));
        mode["seed_bags"] = json!({"sequence": 1, "contents": {}, "backpacks": {"1": pack}});
        saved.survival = Some(serde_json::from_value(mode).unwrap());
        let mut full = Game::restore(saved).unwrap();
        action(&mut full, SurvivalAction::CloseInventory, "");
        let load = SurvivalAction::LoadWoodenCart(id);
        action(&mut full, load, "木车未打开或不在附近");
        assert_eq!(
            full.step(Motion::default(), &[Action::Survival(open)])
                .outcomes,
            [Outcome::WoodenCartOpened(id)]
        );
        action(&mut full, load, "散货已装车");
        action(&mut full, load, "车厢无空位或背包里没有散货");
        let scratch = Scratch::new();
        let mut store = WorldStore::open(&scratch.0).unwrap();
        store.save(&full).unwrap();
        let restored = store.load().unwrap().unwrap();
        let mode = restored.survival().unwrap();
        assert_eq!(
            mode.wooden_carts().next().unwrap().1.cargo()[0],
            Some(Stack::new(Item::Wheat, 64))
        );
        assert_eq!(mode.inventory().slots()[8], Some(Stack::new(Item::Log, 1)));
        assert_eq!(mode.inventory().slots()[9], None);
        assert_eq!(
            mode.inventory().slots()[10],
            Some(Stack::new(Item::StoneKnife, 1))
        );
        let pack = mode
            .backpack_slots(std::num::NonZeroU64::new(1).unwrap())
            .unwrap();
        assert_eq!(pack[0], Some(Stack::new(Item::Wheat, 6)));
        assert!(!mode.farming_task_achieved(engine_core::FarmingTask::Haul));
    }
    let wheat = slot(&game, Item::Wheat);
    action(&mut game, quick(InventorySlot::Bag(wheat)), "");
    assert_eq!(count(&game, Item::Wheat), 0);
    action(
        &mut game,
        SurvivalAction::PackWoodenCart(id),
        "停稳并卸完货才能收回木车",
    );
    action(&mut game, SurvivalAction::CloseInventory, "");
    action(&mut game, toggle, "开始牵引木车");
    action(&mut game, open, "停好木车再装卸");
    action(
        &mut game,
        quick(InventorySlot::Container(0)),
        "木车未打开或不在附近",
    );

    game.step(
        Motion {
            look: [std::f32::consts::PI, 0.0],
            ..Motion::default()
        },
        &[],
    );
    let mut paved_snapshot = game.snapshot();
    for z in 4..28 {
        let (page, cell) = BlockPosition([7, 0, z]).split();
        paved_snapshot.sections.get_mut(&page).unwrap()[cell.offset()] =
            engine_core::content::PAVING_BRICKS;
    }
    let mut road = Game::restore(paved_snapshot).unwrap();
    for scenario in [&mut game, &mut road] {
        for _ in 0..32 {
            scenario.step(
                Motion {
                    forward: 1.0,
                    ..Motion::default()
                },
                &[],
            );
        }
    }
    let unpaved_distance = get_pose(&game).1.0[2] - origin[2];
    let paved_distance = get_pose(&road).1.0[2] - origin[2];
    assert!(
        paved_distance > unpaved_distance * 1.08,
        "Loaded cart in 32 ticks: paved {paved_distance}, dirt {unpaved_distance}"
    );
    assert_eq!(road.survival().unwrap().towing_cart(), Some(id));
    aim_cart(&mut game);
    action(&mut game, toggle, "已停好木车");
    let (center, _, spin) = get_pose(&game).1;
    assert!(center[2] - origin[2] >= 4.0, "{origin:?} -> {center:?}");
    assert_ne!(spin, 0.0);
    let snap = game.snapshot();
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(game.snapshot(), snap);
    assert_eq!(get_pose(&game).1.0, center);
    assert_eq!(game.survival().unwrap().towing_cart(), None);
    action(
        &mut game,
        quick(InventorySlot::Container(0)),
        "木车未打开或不在附近",
    );
    aim_cart(&mut game);
    assert_eq!(
        game.step(Motion::default(), &[Action::Survival(open)])
            .outcomes,
        [Outcome::WoodenCartOpened(id)]
    );
    let mode = game.survival().unwrap();
    let progress = mode.stone_age_progress().unwrap();
    assert!(progress.first_cart_placed.is_some());
    assert!(progress.first_cart_hauled.is_none());
    assert!(progress.first_grain_storage.is_none());
    let (_, cart) = mode.wooden_carts().next().unwrap();
    assert_eq!(cart.cargo().len(), 18);
    assert_eq!(cart.cargo()[0].unwrap().count, 17);
    assert_eq!(cart.cargo()[0].unwrap().item, Item::Wheat);

    action(&mut game, quick(InventorySlot::Container(0)), "");
    assert_eq!(count(&game, Item::Wheat), 17);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_cart_hauled
            .is_some()
    );
    action(&mut game, SurvivalAction::CloseInventory, "");
    action(&mut game, SurvivalAction::PackWoodenCart(id), "已收回木车");
    assert_eq!(count(&game, Item::WoodenCart), 1);
    assert!(game.survival().unwrap().wooden_carts().next().is_none());
}

#[test]
fn grain_jar_dries_fires_and_keeps_only_dry_goods() {
    use engine_core::{
        HorizontalFacing, Player,
        content::{
            CRAFTING_TABLE, DIRT, DRY_GRAIN_JAR, LARGE_GRAIN_JAR, LARGE_GRAIN_JAR_OPEN,
            WET_GRAIN_JAR,
        },
        large_kiln::Chamber,
    };

    let bench = BlockPosition([4, 1, 13]);
    let shade_ground = BlockPosition([4, 0, 7]);
    let kiln = BlockPosition([11, 2, 6]);
    let facing = HorizontalFacing::South;
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    let mut ground = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            ground[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    let roof = shade_ground.checked_offset([0, 6, 0]).unwrap();
    ground[roof.split().1.offset()] = DIRT;
    ground[bench.split().1.offset()] = CRAFTING_TABLE;
    for (part, state) in Chamber::One.blueprint().cells().skip(1) {
        if part != [0, 1, 0] {
            let at = kiln.checked_offset(facing.rotate(part)).unwrap();
            ground[at.split().1.offset()] = state;
        }
    }
    snapshot.sections.insert(bench.split().0, ground);
    snapshot.player.feet = [4.5, 1.0, 11.5];
    let pose = snapshot.player;
    let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    mode["vitals"]["spawn"] = serde_json::json!([4, 1, 11]);
    snapshot.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(snapshot).unwrap();
    for (item, count) in [
        (Item::SievedClay, 4),
        (Item::SievedSand, 1),
        (Item::LargeKilnCore, 1),
        (Item::FiredBrick, 1),
        (Item::Charcoal, 3),
        (Item::Bark, 1),
        (Item::FireDrill, 1),
        (Item::Wheat, 7),
        (Item::Seeds, 1),
        (Item::Carrot, 1),
    ] {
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
    aim_at(&mut game, bench.0);
    let table = CraftingStation::Table(bench);
    let order = engine_core::guide::entries(true, None)
        .iter()
        .filter(|entry| entry.gets(Item::WetLargeGrainJar))
        .find_map(|entry| entry.transfer_for(table))
        .unwrap();
    let craft = |action| SurvivalAction::Inventory {
        station: table,
        action,
    };
    action(&mut game, craft(SlotAction::FillRecipe(order)), "");
    action(
        &mut game,
        craft(SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut game, 160);
    aim_at(&mut game, bench.0);
    action(
        &mut game,
        craft(SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );
    let place = |game: &mut Game, item| {
        let held = slot(game, item);
        action(game, SurvivalAction::Place(held), "Block placed");
    };
    let dried_position = shade_ground.checked_offset([0, 1, 0]).unwrap();
    aim_from_lab_floor(&mut game, shade_ground.0);
    place(&mut game, Item::WetLargeGrainJar);
    assert_eq!(game.world().block(dried_position), Some(WET_GRAIN_JAR));
    advance(&mut game, 2_400);

    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(game.world().block(dried_position), Some(WET_GRAIN_JAR));
    assert!(
        game.survival()
            .unwrap()
            .drying_ware_progress(dried_position)
            .unwrap()
            > 0.45
    );
    advance(&mut game, 2_420);
    assert_eq!(game.world().block(dried_position), Some(DRY_GRAIN_JAR));
    gather(
        &mut game,
        dried_position.0,
        DRY_GRAIN_JAR,
        Item::DryLargeGrainJar,
        None,
    );
    assert_eq!(count(&game, Item::DryLargeGrainJar), 1);

    let look = |game: &mut Game, player: Player| {
        let mut snapshot = game.snapshot();
        snapshot.player = player;
        *game = Game::restore(snapshot).unwrap();
    };
    let top = Player {
        feet: [11.5, 5.0, 6.5],
        pitch: -1.5,
        yaw: 0.0,
        ..pose
    };
    let front = Player {
        feet: [11.5, 1.0, 9.5],
        pitch: 0.0,
        yaw: 0.0,
        ..pose
    };
    look(&mut game, top);
    place(&mut game, Item::LargeKilnCore);
    look(&mut game, top);
    place(&mut game, Item::FiredBrick);
    look(&mut game, front);
    advance(&mut game, 20);
    let load = |game: &mut Game, item, label| {
        let held = slot(game, item);
        action(game, SurvivalAction::Load(held), label);
    };
    load(&mut game, Item::DryLargeGrainJar, "Dry vessel loaded");
    for _ in 0..3 {
        load(&mut game, Item::Charcoal, "Kiln fuel loaded");
    }
    load(&mut game, Item::Bark, "Kiln tinder loaded");
    load(&mut game, Item::FireDrill, "Kiln lit");
    advance(&mut game, 12_000);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_fired_grain_jar
            .is_none()
    );
    let take = SurvivalAction::Inventory {
        station: CraftingStation::Kiln(kiln),
        action: SlotAction::Quick(InventorySlot::Container(2)),
    };
    action(&mut game, take, "Ceramic vessel taken");
    assert_eq!(count(&game, Item::LargeGrainJar), 1);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_fired_grain_jar,
        Some(kiln)
    );

    aim_from_lab_floor(&mut game, shade_ground.0);
    place(&mut game, Item::LargeGrainJar);
    assert_eq!(game.world().block(dried_position), Some(LARGE_GRAIN_JAR));
    aim_at(&mut game, dried_position.0);
    let open = SurvivalAction::OpenChest(dried_position);
    assert_eq!(
        game.step(Motion::default(), &[Action::Survival(open)])
            .outcomes,
        [Outcome::ChestOpened(dried_position)]
    );
    assert_eq!(
        game.world().block(dried_position),
        Some(LARGE_GRAIN_JAR_OPEN)
    );
    let quick = |slot| SurvivalAction::Inventory {
        station: CraftingStation::LargeGrainJar(dried_position),
        action: SlotAction::Quick(slot),
    };
    let carrot = slot(&game, Item::Carrot);
    let wheat = slot(&game, Item::Wheat);
    let seeds = slot(&game, Item::Seeds);
    let seed_line = game.survival().unwrap().inventory().slots()[seeds]
        .unwrap()
        .seed_line();
    action(
        &mut game,
        quick(InventorySlot::Bag(carrot)),
        "大罐可存种批、干谷、豆和粗粉",
    );
    assert_eq!(count(&game, Item::Carrot), 1);
    action(&mut game, quick(InventorySlot::Bag(wheat)), "");
    action(&mut game, quick(InventorySlot::Bag(seeds)), "");
    action(&mut game, SurvivalAction::CloseChest(dried_position), "");
    assert_eq!(game.world().block(dried_position), Some(LARGE_GRAIN_JAR));
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    let mode = game.survival().unwrap();
    let progress = mode.stone_age_progress().unwrap();
    assert_eq!(progress.first_grain_jar_storage, Some(dried_position));
    assert_eq!(progress.first_grain_storage, Some(dried_position));
    let bin = mode.output_bin(dried_position).unwrap();
    assert!(!bin.lid_is_open());
    assert_eq!(bin.slots().len(), 27);
    assert_eq!(
        (bin.slots()[0].unwrap().item, bin.slots()[0].unwrap().count),
        (Item::Wheat, 7)
    );
    assert_eq!(bin.slots()[1].unwrap().seed_line(), seed_line);

    aim_at(&mut game, dried_position.0);
    assert_eq!(
        game.step(Motion::default(), &[Action::Survival(open)])
            .outcomes,
        [Outcome::ChestOpened(dried_position)]
    );
    action(&mut game, quick(InventorySlot::Container(0)), "");
    action(&mut game, quick(InventorySlot::Container(1)), "");
    assert_eq!(count(&game, Item::Wheat), 7);
    assert_eq!(count(&game, Item::Seeds), 1);
}

fn large_kiln_and_waterwheel() -> (Game, BlockPosition, BlockPosition, BlockPosition) {
    use engine_core::{
        HorizontalFacing, Player,
        content::{ADVANCED_WORKBENCH, DIRT, FluidKind, WOODEN_BELLOWS},
        farmstead::WATERWHEEL,
        large_kiln::Chamber,
    };

    let table_at = BlockPosition([4, 1, 14]);
    let center = BlockPosition([7, 2, 8]);
    let bellows = BlockPosition([9, 2, 8]);
    let axle = BlockPosition([10, 2, 8]);
    let wheel = BlockPosition([11, 2, 8]);
    let face = HorizontalFacing::South;
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    let mut terrain = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| terrain[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    for (part, state) in Chamber::Two.blueprint().cells().skip(1) {
        if part != [0, 1, 0] {
            put(center.checked_offset(face.rotate(part)).unwrap(), state);
        }
    }
    for (part, state) in WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(part).unwrap(), state);
    }
    crate::wheel_channel(wheel, -3, true, &mut put);
    put(table_at, ADVANCED_WORKBENCH);
    put(BlockPosition([9, 1, 8]), STONE);
    put(BlockPosition([11, 1, 5]), FluidKind::Water.source());
    put(BlockPosition([11, 1, 6]), FluidKind::Water.flow_state(7));
    for at in [[10, 1, 5], [12, 1, 5], [11, 1, 4], [10, 1, 6], [12, 1, 6]] {
        put(BlockPosition(at), STONE);
    }
    snapshot.sections.insert(center.split().0, terrain);
    snapshot.player.feet = [4.5, 1.0, 12.5];
    let pose = snapshot.player;
    let mut game = Game::restore(snapshot).unwrap();
    let look = |game: &mut Game, player: Player| {
        let mut snapshot = game.snapshot();
        snapshot.player = player;
        *game = Game::restore(snapshot).unwrap();
    };
    let top = Player {
        feet: [7.5, 5.0, 8.5],
        yaw: 0.0,
        pitch: -1.5,
        ..pose
    };
    let front = Player {
        feet: [7.5, 1.0, 11.0],
        yaw: 0.0,
        pitch: 0.0,
        ..pose
    };
    let grant = |game: &mut Game, item: Item, count| {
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
    };
    for (item, count) in [
        (Item::Lumber, 4),
        (Item::Leather, 1),
        (Item::Stick, 1),
        (Item::GrassCord, 1),
        (Item::FiredBrick, 1),
        (Item::LargeKilnCore, 1),
        (Item::DryBrick, 16),
        (Item::Charcoal, 4),
        (Item::Bark, 1),
        (Item::FireDrill, 1),
    ] {
        grant(&mut game, item, count);
    }
    aim_at(&mut game, table_at.0);
    let table = CraftingStation::AdvancedTable(table_at);
    let pattern = engine_core::guide::entries(true, None)
        .iter()
        .filter(|entry| entry.gets(Item::WoodenBellows))
        .find_map(|entry| entry.transfer_for(table))
        .unwrap();
    let craft = |action| SurvivalAction::Inventory {
        station: table,
        action,
    };
    action(&mut game, craft(SlotAction::FillRecipe(pattern)), "");
    action(
        &mut game,
        craft(SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut game, 80);
    aim_at(&mut game, table_at.0);
    action(
        &mut game,
        craft(SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );

    let place = |game: &mut Game, item| {
        let held = slot(game, item);
        action(game, SurvivalAction::Place(held), "Block placed");
    };
    for item in [Item::LargeKilnCore, Item::FiredBrick] {
        look(&mut game, top);
        place(&mut game, item);
    }
    let [dx, dz] = [8.99_f32 - 10.6, 8.55_f32 - 10.75];
    look(
        &mut game,
        Player {
            feet: [10.6, 1.0, 10.75],
            yaw: dx.atan2(-dz),
            pitch: 0.0,
            ..pose
        },
    );
    let hit = game.aim().unwrap();
    assert_eq!(hit.block, BlockPosition([8, 2, 8]));
    assert_eq!(hit.face, [1, 0, 0]);
    place(&mut game, Item::WoodenBellows);
    assert_eq!(
        game.world().block(bellows),
        Some(WOODEN_BELLOWS + HorizontalFacing::West as u32)
    );
    look(&mut game, front);
    advance(&mut game, 20);

    (game, center, bellows, axle)
}

#[test]
fn glass_bottle_batch_runs_from_refractory_mud_to_a_split_sqlite_pickup() {
    use engine_core::content::{DRY_BOTTLE_MOLD, SHORT_AXLE};
    let (mut game, center, _, axle) = large_kiln_and_waterwheel();
    let table = BlockPosition([4, 1, 14]);
    let original = game.player();
    let mut scene = game.snapshot();
    let (page, cell) = axle.split();
    scene.sections.get_mut(&page).unwrap()[cell.offset()] = SHORT_AXLE;
    let shade = BlockPosition([3, 1, 10]);
    scene.sections.get_mut(&page).unwrap()[BlockPosition([3, 6, 10]).split().1.offset()] = STONE;
    game = Game::restore(scene).unwrap();
    for (item, count) in [
        (Item::SievedClay, 3),
        (Item::CrushedCeramic, 1),
        (Item::WaterCup, 1),
        (Item::SievedSand, 4),
        (Item::PlantAsh, 1),
        (Item::Quicklime, 1),
        (Item::FiredBrick, 1),
    ] {
        let report = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
        assert_eq!(report.outcomes, [Outcome::Control(Ok(item.label()))]);
    }
    let station = CraftingStation::AdvancedTable(table);
    let entries = engine_core::guide::entries(true, None);
    for output in [
        Item::BrickMud,
        Item::WetBottleMold,
        Item::CastingCrucible,
        Item::GlassCharge,
    ] {
        let rule = entries
            .iter()
            .find(|e| {
                e.gets(output)
                    && e.transfer_for(station).is_some()
                    && (output != Item::BrickMud || e.uses(Item::CrushedCeramic))
            })
            .unwrap();
        aim_at(&mut game, table.0);
        let inv = |action| SurvivalAction::Inventory { station, action };
        action(
            &mut game,
            inv(SlotAction::FillRecipe(rule.transfer_for(station).unwrap())),
            "",
        );
        let take = inv(SlotAction::Quick(InventorySlot::Result));
        action(&mut game, take, "Workbench order started");
        advance(&mut game, rule.ticks.unwrap() + 1);
        aim_at(&mut game, table.0);
        action(&mut game, take, "Workbench output taken");
    }
    assert_eq!(count(&game, Item::BrickMud), 0);
    assert_eq!(count(&game, Item::SievedSand), 0);
    assert_eq!(count(&game, Item::CastingCrucible), 0);
    let mut scene = game.snapshot();
    scene.player.feet = [3.5, 2.1, 10.5];
    scene.player.vertical_speed = 0.;
    scene.player.horizontal_motion = [0.; 2];
    scene.player.pitch = -1.5;
    game = Game::restore(scene).unwrap();
    let wet = slot(&game, Item::WetBottleMold);
    action(&mut game, SurvivalAction::Place(wet), "Block placed");
    aim_at(&mut game, shade.0);
    advance(&mut game, 1220);
    assert_eq!(game.world().block(shade), Some(DRY_BOTTLE_MOLD));
    aim_at(&mut game, shade.0);
    action(
        &mut game,
        SurvivalAction::Mine(BAG_SIZE - 1),
        "Block mined - move close to pick up",
    );
    collect_ground(&mut game, shade.0, Item::DryBottleMold, 0);
    let mut scene = game.snapshot();
    scene.player = original;
    game = Game::restore(scene).unwrap();
    let station = CraftingStation::Kiln(center);
    let inv = |action| SurvivalAction::Inventory { station, action };
    for (item, msg) in [
        (Item::DryBottleMold, "已装入陶模"),
        (Item::GlassCharge, "玻璃料已装入"),
        (Item::Charcoal, "Kiln fuel loaded"),
        (Item::Bark, "Kiln tinder loaded"),
    ] {
        let idx = slot(&game, item);
        action(
            &mut game,
            inv(SlotAction::Quick(InventorySlot::Bag(idx))),
            msg,
        );
    }
    let view = |game: &Game| {
        game.survival()
            .unwrap()
            .kiln_at(center, game.world())
            .unwrap()
    };
    assert_eq!(view(&game).contents[3].unwrap().item, Item::GlassCharge);
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut store = WorldStore::open(&dir.join("Glass-kiln.sqlite3")).unwrap();
        store.save(&game).unwrap();
    }
    let drill = slot(&game, Item::FireDrill);
    action(&mut game, SurvivalAction::Load(drill), "Kiln lit");
    advance(&mut game, 20 * 58);
    assert_eq!(view(&game).target_temperature, Some(980));
    assert_eq!(view(&game).contents[2].unwrap().item, Item::FiredBottleMold);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    advance(&mut game, 20 * 300);
    assert_eq!(view(&game).contents[2].unwrap().count, 4);
    let glass_task = engine_core::FarmingTask::GlassCasting;
    assert!(!game.survival().unwrap().farming_task_achieved(glass_task));
    action(
        &mut game,
        inv(SlotAction::Click(InventorySlot::Container(2), true)),
        "已取出玻璃器皿",
    );
    assert_eq!(count(&game, Item::CastingCrucible), 0);
    assert_eq!(view(&game).contents[2].unwrap().count, 2);
    assert!(game.survival().unwrap().farming_task_achieved(glass_task));
    assert!(
        !game
            .survival()
            .unwrap()
            .farming_task_achieved(engine_core::FarmingTask::Brick)
    );
    action(&mut game, SurvivalAction::CloseInventory, "");
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    action(
        &mut game,
        inv(SlotAction::Quick(InventorySlot::Container(2))),
        "已取出玻璃器皿",
    );
    assert!(game.survival().unwrap().farming_task_achieved(glass_task));
    assert_eq!(count(&game, Item::GlassBottle), 4);
    assert_eq!(count(&game, Item::CastingCrucible), 1);
    assert!(view(&game).contents[2..].iter().all(Option::is_none));
    assert_eq!(count(&game, Item::FiredBottleMold), 0);
    assert_eq!(count(&game, Item::GlassCharge), 0);
}

#[test]
fn wheel_driven_bellows_increases_real_firing_capacity_and_pauses_after_heat_is_lost() {
    use engine_core::{
        HorizontalFacing,
        content::{SHORT_AXLE, WOODEN_BELLOWS},
    };
    let (mut game, center, bellows, axle) = large_kiln_and_waterwheel();
    let set_block = |game: &mut Game, at: BlockPosition, state| {
        let mut snapshot = game.snapshot();
        let (page, cell) = at.split();
        snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = state;
        *game = Game::restore(snapshot).unwrap();
    };
    let view = |game: &Game| {
        game.survival()
            .unwrap()
            .kiln_at(center, game.world())
            .unwrap()
    };
    let kiln = CraftingStation::Kiln(center);
    let quick = |slot| SurvivalAction::Inventory {
        station: kiln,
        action: SlotAction::Quick(slot),
    };
    assert_eq!(view(&game).chamber_capacity, Some((16, 12)));
    assert_eq!(view(&game).draft_capacity, None);
    let dry = slot(&game, Item::DryBrick);
    action(
        &mut game,
        quick(InventorySlot::Bag(dry)),
        "Dry brick loaded",
    );
    assert_eq!(view(&game).brick_load, Some((12, 12)));
    assert_eq!(count(&game, Item::DryBrick), 4);

    set_block(&mut game, axle, SHORT_AXLE);
    set_block(
        &mut game,
        bellows,
        WOODEN_BELLOWS + HorizontalFacing::East as u32,
    );
    assert!(!game.survival().unwrap().farm_powered(game.world(), bellows));
    set_block(
        &mut game,
        bellows,
        WOODEN_BELLOWS + HorizontalFacing::West as u32,
    );
    assert!(game.survival().unwrap().farm_powered(game.world(), bellows));
    assert_eq!(view(&game).draft_capacity, Some(16));
    action(
        &mut game,
        quick(InventorySlot::Bag(dry)),
        "Dry brick loaded",
    );
    assert_eq!(view(&game).brick_load, Some((16, 16)));
    assert_eq!(count(&game, Item::DryBrick), 0);
    let fuel = slot(&game, Item::Charcoal);
    action(
        &mut game,
        quick(InventorySlot::Bag(fuel)),
        "Kiln fuel loaded",
    );
    let tinder = slot(&game, Item::Bark);
    action(
        &mut game,
        SurvivalAction::Load(tinder),
        "Kiln tinder loaded",
    );
    let drill = slot(&game, Item::FireDrill);
    set_block(&mut game, axle, AIR);
    action(
        &mut game,
        SurvivalAction::Load(drill),
        "本炉装量需要更足的实际供风",
    );
    set_block(&mut game, axle, SHORT_AXLE);
    action(&mut game, SurvivalAction::Load(drill), "Kiln lit");
    advance(&mut game, 600);
    let hot = view(&game);
    assert_eq!(hot.target_temperature, Some(950));
    assert!(hot.temperature >= hot.target_temperature.unwrap());
    assert!(hot.progress.unwrap() > 0.05);

    set_block(&mut game, axle, AIR);
    advance(&mut game, 280);
    let paused = view(&game);
    assert_eq!(paused.draft_capacity, None);
    assert_eq!(paused.status, "供风不足");
    assert!(
        paused.progress > hot.progress,
        "real residual heat should still count before the temperature drops"
    );
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    advance(&mut game, 360);
    assert_eq!(view(&game).progress, paused.progress);
    assert_eq!(view(&game).brick_load, Some((16, 16)));

    set_block(&mut game, axle, SHORT_AXLE);
    advance(&mut game, 6800);
    let proof = |game: &Game| {
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_assisted_kiln_batch
    };
    assert!(proof(&game).is_none());
    action(
        &mut game,
        quick(InventorySlot::Container(2)),
        "Fired bricks taken",
    );
    assert_eq!(count(&game, Item::FiredBrick), 16);
    assert_eq!(proof(&game), Some(center));
}

#[test]
fn paving_replaces_the_existing_surfaces_and_marks_an_optional_road() {
    use engine_core::content::{DIRT, PAVING_BRICKS};
    let first = BlockPosition([7, 0, 6]);
    let second = BlockPosition([8, 0, 6]);
    let mut fixture = Game::stone_age_world(1122).snapshot();
    fixture.stream = None;
    fixture.player.feet = [7.5, 1.0, 8.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    fixture.sections.insert(first.split().0, blocks);
    let mut game = Game::restore(fixture).unwrap();
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item: Item::PavingBrick,
            count: 2,
        })],
    );
    for at in [first, second] {
        aim_at(&mut game, at.0);
        assert_eq!(game.aim().unwrap().face, [0, 1, 0]);
        let held = slot(&game, Item::PavingBrick);
        action(&mut game, SurvivalAction::Place(held), "Block placed");
        assert_eq!(game.world().block(at), Some(PAVING_BRICKS));
        assert_eq!(
            game.world().block(at.checked_offset([0, 1, 0]).unwrap()),
            Some(AIR)
        );
    }
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_paved_road,
        Some(second)
    );
    assert_eq!(count(&game, Item::PavingBrick), 0);
}

#[test]
fn brick_oven_bakes_bread_and_strawberry_pastry_and_returns_each_cup_before_collection() {
    use engine_core::{
        HorizontalFacing, Player,
        content::{ADVANCED_WORKBENCH, BRICK_OVEN, BRICK_OVEN_LIT, DIRT, FIRED_BRICKS},
        kitchen::Kitchen,
        oven,
    };
    let clay = BlockPosition([11, 1, 7]);
    let approach = HorizontalFacing::South;
    let pantry = BlockPosition([4, 1, 7]);
    let workbench = BlockPosition([7, 1, 12]);
    let missing_roof = [0, 1, 0];
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    snapshot.player.feet = [6.5, 1.0, 11.5];
    let initial = snapshot.player;
    let mut terrain = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            terrain[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    terrain[workbench.split().1.offset()] = ADVANCED_WORKBENCH;
    for (part, state) in oven::blueprint().cells().skip(1) {
        if part != missing_roof {
            let at = clay.checked_offset(approach.rotate(part)).unwrap();
            terrain[at.split().1.offset()] = state;
        }
    }
    snapshot.sections.insert(clay.split().0, terrain);
    let mut game = Game::restore(snapshot).unwrap();
    for (item, count) in [
        (Item::KitchenTable, 1),
        (Item::FineFlour, 1),
        (Item::WaterCup, 1),
        (Item::FiredBrick, 3),
        (Item::RefractoryBrick, 1),
        (Item::Log, 1),
        (Item::Bark, 1),
        (Item::FireDrill, 1),
    ] {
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

    let at_view = |game: &mut Game, player: Player| {
        let mut snapshot = game.snapshot();
        snapshot.player = player;
        *game = Game::restore(snapshot).unwrap();
    };
    let place = |game: &mut Game, item| {
        let hand = slot(game, item);
        action(game, SurvivalAction::Place(hand), "Block placed");
    };
    aim_from_lab_floor(&mut game, [4, 0, 7]);
    place(&mut game, Item::KitchenTable);
    let top_eye = Player {
        feet: [4.5, 3.5, 7.5],
        yaw: 0.0,
        pitch: -1.52,
        ..initial
    };
    at_view(&mut game, top_eye);
    let kitchen = CraftingStation::Kitchen(pantry);
    assert_eq!(
        Kitchen::station(game.world(), game.aim().unwrap()),
        Some(kitchen)
    );
    let order = |station, action| SurvivalAction::Inventory { station, action };
    let entries = engine_core::guide::entries(true, None);
    let dough_recipe = entries
        .iter()
        .filter(|entry| entry.gets(Item::WheatDough))
        .find_map(|entry| entry.transfer_for(kitchen))
        .unwrap();
    action(
        &mut game,
        order(kitchen, SlotAction::FillRecipe(dough_recipe)),
        "",
    );
    let recipe_slots = game.survival().unwrap().crafting().grid();
    let cup = recipe_slots
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item == Item::WaterCup))
        .unwrap();
    action(
        &mut game,
        order(kitchen, SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut game, 105);
    at_view(&mut game, top_eye);
    let mode = game.survival().unwrap();
    assert_eq!(
        mode.workbench(pantry)
            .unwrap()
            .grid_stack(cup)
            .unwrap()
            .item,
        Item::Cup
    );
    assert_eq!(count(&game, Item::WheatDough), 0);
    action(
        &mut game,
        order(kitchen, SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );
    assert_eq!(count(&game, Item::WheatDough), 1);
    assert_eq!(count(&game, Item::FineFlour), 0);

    let advanced = CraftingStation::AdvancedTable(workbench);
    let controller_recipe = entries
        .iter()
        .filter(|entry| entry.gets(Item::BrickOven))
        .find_map(|entry| entry.transfer_for(advanced))
        .unwrap();
    aim_at(&mut game, workbench.0);
    action(
        &mut game,
        order(advanced, SlotAction::FillRecipe(controller_recipe)),
        "",
    );
    action(
        &mut game,
        order(advanced, SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut game, 70);
    aim_at(&mut game, workbench.0);
    action(
        &mut game,
        order(advanced, SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );

    aim_from_lab_floor(&mut game, [11, 0, 7]);
    place(&mut game, Item::BrickOven);
    assert_eq!(game.world().block(clay), Some(BRICK_OVEN + approach as u32));
    let front = Player {
        feet: [11.5, 1.0, 10.35],
        yaw: 0.0,
        pitch: -0.34,
        ..initial
    };
    let load = |game: &mut Game, item, expected| {
        let held = slot(game, item);
        action(game, SurvivalAction::Load(held), expected);
    };
    at_view(&mut game, front);
    load(&mut game, Item::WheatDough, "检查炉壳、支撑、炉口和烟道");
    assert_eq!(count(&game, Item::WheatDough), 1);

    at_view(
        &mut game,
        Player {
            feet: [11.5, 4.0, 7.5],
            yaw: 0.0,
            pitch: -1.52,
            ..initial
        },
    );
    place(&mut game, Item::FiredBrick);
    assert_eq!(
        game.world()
            .block(clay.checked_offset(missing_roof).unwrap()),
        Some(FIRED_BRICKS)
    );
    at_view(&mut game, front);
    load(&mut game, Item::WheatDough, "已送入一份面团");
    load(&mut game, Item::Log, "砖炉已装一份燃料");
    load(&mut game, Item::Bark, "砖炉已装引火物");
    load(&mut game, Item::FireDrill, "砖炉已点燃");
    assert_eq!(
        game.world().block(clay),
        Some(BRICK_OVEN_LIT + approach as u32)
    );
    let view = |game: &Game| {
        game.survival()
            .unwrap()
            .oven_at(clay, game.world())
            .unwrap()
    };
    advance(&mut game, 560);
    let mid = view(&game);
    assert_eq!(mid.shell, (9, 9));
    assert_eq!(mid.status, "烘烤中");
    assert!(mid.progress.is_some_and(|value| value > 0.2 && value < 0.6));

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(view(&game).progress, mid.progress);
    advance(&mut game, 700);
    assert_eq!(view(&game).status, "已烤好，空手右键取出");
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_baked_bread
            .is_none()
    );
    let hand = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .rposition(Option::is_none)
        .unwrap();
    action(&mut game, SurvivalAction::Load(hand), "已取出烤好的面食");
    assert_eq!(count(&game, Item::Bread), 1);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_baked_bread,
        Some(clay)
    );
    assert!(view(&game).slots[3].is_none());

    for oil in [Item::PeanutOil, Item::RenderedAnimalOil] {
        let mut game = Game::restore(game.snapshot()).unwrap();
        for item in [Item::WheatDough, Item::Strawberry, Item::RawSugar, oil] {
            assert_eq!(
                game.step(
                    Motion::default(),
                    &[Action::Control(ControlAction::GiveDirectItem {
                        item,
                        count: 1,
                    })]
                )
                .outcomes,
                [Outcome::Control(Ok(item.label()))],
            );
        }
        let pastry_recipe = entries
            .iter()
            .filter(|entry| entry.gets(Item::StrawberryPastryDough))
            .find_map(|entry| entry.transfer_for(kitchen))
            .unwrap();
        at_view(&mut game, top_eye);
        action(
            &mut game,
            order(kitchen, SlotAction::FillRecipe(pastry_recipe)),
            "",
        );
        let oil_slot = game
            .survival()
            .unwrap()
            .crafting()
            .grid()
            .iter()
            .position(|stack| stack.is_some_and(|stack| stack.item == oil))
            .unwrap();
        action(
            &mut game,
            order(kitchen, SlotAction::Quick(InventorySlot::Result)),
            "Workbench order started",
        );
        advance(&mut game, 105);
        at_view(&mut game, top_eye);
        assert_eq!(
            game.survival()
                .unwrap()
                .workbench(pantry)
                .unwrap()
                .grid_stack(oil_slot)
                .unwrap()
                .item,
            Item::Cup
        );
        assert_eq!(count(&game, Item::StrawberryPastryDough), 0);
        action(
            &mut game,
            order(kitchen, SlotAction::Quick(InventorySlot::Result)),
            "Workbench output taken",
        );
        assert_eq!(count(&game, oil), 0);
        assert_eq!(count(&game, Item::StrawberryPastryDough), 1);
        at_view(&mut game, front);
        load(&mut game, Item::StrawberryPastryDough, "已送入一份面团");
        advance(&mut game, 560);
        assert_eq!(view(&game).status, "烘烤中");
        store.save(&game).unwrap();
        let mut game = store.load().unwrap().unwrap();
        advance(&mut game, 600);
        assert!(
            game.survival()
                .unwrap()
                .stone_age_progress()
                .unwrap()
                .first_baked_pastry
                .is_none()
        );
        action(&mut game, SurvivalAction::Load(hand), "已取出烤好的面食");
        let mode = game.survival().unwrap();
        let pastry = mode.inventory().slots()[slot(&game, Item::StrawberryPastry)].unwrap();
        assert_eq!(pastry.count, 1);
        assert!(pastry.item.is_food());
        assert!(mode.food_freshness(pastry).is_some());
        assert_eq!(
            mode.stone_age_progress().unwrap().first_baked_pastry,
            Some(clay)
        );
    }
}
