use super::{Scratch, action, advance, aim_at, count, slot};
use engine_core::{
    AIR, Action, BlockPosition, ControlAction, CraftingStation, CropKind, Game, InventorySlot,
    Motion, Outcome, SECTION_BLOCKS, SeedLine, SlotAction, SurvivalAction,
    content::{
        BAG_SIZE, DIRT, FluidKind, Item, SHORT_AXLE, Stack, WOODEN_FLUME, WOODEN_SPRINKLER,
        WOODEN_WATER_JUNCTION, WOODEN_WATER_PIPE, WOODEN_WATER_PIPE_Z, WOODEN_WATER_VALVE_Z,
        farmland_moisture,
    },
    farmstead::WATERWHEEL,
    guide, is_ripe_crop,
};
use engine_store::WorldStore;
use serde_json::json;

const BIN: BlockPosition = BlockPosition([14, 1, 5]);
const MIXER: BlockPosition = BlockPosition([10, 4, 8]);
const VAT: BlockPosition = BlockPosition([10, 4, 10]);
const TANK: BlockPosition = BlockPosition([10, 5, 9]);
const INLET: BlockPosition = BlockPosition([10, 4, 6]);
const VALVE: BlockPosition = BlockPosition([13, 4, 11]);
const SPRINKLER: BlockPosition = BlockPosition([13, 4, 12]);
const EMPTY: usize = BAG_SIZE - 1;
const WHEAT: [BlockPosition; 4] = [
    BlockPosition([12, 1, 11]),
    BlockPosition([12, 1, 13]),
    BlockPosition([14, 1, 11]),
    BlockPosition([14, 1, 13]),
];
const BERRIES: [BlockPosition; 5] = [
    BlockPosition([13, 1, 11]),
    BlockPosition([12, 1, 12]),
    BlockPosition([13, 1, 12]),
    BlockPosition([14, 1, 12]),
    BlockPosition([13, 1, 13]),
];

fn plots() -> impl Iterator<Item = BlockPosition> {
    WHEAT.into_iter().chain(BERRIES)
}

fn mixed_farm(berry_seeds: u16) -> Game {
    let mut view = Game::stone_age_world(1122).snapshot();
    view.stream = None;
    view.player.feet = [13.5, 1.0, 5.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| blocks[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    for field in plots() {
        put(field, DIRT);
    }
    // The mixer has its own gravity feed behind it. At the front its outlet joins
    // the vat and the second elevated water line leading to the metering valve.
    let water = FluidKind::Water;
    for (position, state) in [
        ([9, 4, 8], SHORT_AXLE),
        ([7, 4, 6], water.source()),
        ([8, 4, 6], WOODEN_FLUME),
        ([6, 4, 6], DIRT),
        ([7, 4, 5], DIRT),
        ([7, 4, 7], DIRT),
        ([9, 4, 6], WOODEN_FLUME),
        ([10, 4, 7], WOODEN_WATER_PIPE_Z),
        ([10, 3, 6], DIRT),
        ([10, 3, 8], DIRT),
        ([11, 3, 8], DIRT),
        ([12, 3, 8], DIRT),
        ([10, 3, 10], DIRT),
        ([11, 3, 10], DIRT),
        ([10, 3, 11], DIRT),
        ([11, 3, 11], DIRT),
        ([10, 4, 9], WOODEN_WATER_JUNCTION + 3),
        ([11, 4, 9], WOODEN_WATER_PIPE),
        ([12, 4, 9], WOODEN_WATER_PIPE),
        ([13, 4, 9], WOODEN_WATER_JUNCTION + 1),
        ([13, 4, 10], WOODEN_WATER_PIPE_Z),
        ([12, 5, 9], water.source()),
        ([11, 5, 9], WOODEN_FLUME + 2),
        (VALVE.0, WOODEN_WATER_VALVE_Z),
        (SPRINKLER.0, WOODEN_SPRINKLER + 1),
    ] {
        put(BlockPosition(position), state);
    }
    for (offset, state) in WATERWHEEL.blueprint().cells() {
        put(
            BlockPosition([8, 4, 8]).checked_offset(offset).unwrap(),
            state,
        );
    }
    crate::wheel_channel(BlockPosition([8, 4, 8]), -2, true, &mut put);
    view.sections.insert(VAT.split().0, blocks);
    let mut survival = serde_json::to_value(view.survival.take().unwrap()).unwrap();
    survival["inventory"]["slots"][9] = json!(Stack::seeds(SeedLine::default(), 4));
    survival["inventory"]["slots"][10] = json!(Stack::seeds(
        SeedLine::standard(CropKind::Strawberry),
        berry_seeds
    ));
    view.survival = Some(serde_json::from_value(survival).unwrap());
    let mut game = Game::restore(view).unwrap();
    for (item, count) in [
        (Item::CompostBin, 1),
        (Item::WaterMixer, 1),
        (Item::FertilizerVat, 1),
        (Item::WoodenWaterTank, 2),
        (Item::Hoe, 1),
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
            [Outcome::Control(Ok(item.label()))],
        );
    }
    for (at, item) in [
        (BIN, Item::CompostBin),
        (VAT, Item::FertilizerVat),
        (MIXER, Item::WaterMixer),
        (INLET, Item::WoodenWaterTank),
        (TANK, Item::WoodenWaterTank),
    ] {
        let [x, y, z] = at.0.map(|n| n as f32);
        let mut view = game.snapshot();
        view.player.feet = [x + 0.5, y + 2.2, z + 0.5];
        view.player.pitch = -1.5;
        view.player.yaw = 0.0;
        view.player.vertical_speed = 0.0;
        game = Game::restore(view).unwrap();
        let support = game.aim().unwrap();
        assert_eq!(support.block.checked_offset(support.face), Some(at));
        let index = slot(&game, item);
        action(&mut game, SurvivalAction::Place(index), "Block placed");
    }
    let hoe = slot(&game, Item::Hoe);
    for field in plots() {
        stand_over(&mut game, field);
        action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    }
    aim_at(&mut game, VALVE.0);
    action(&mut game, SurvivalAction::Load(EMPTY), "水阀已打开");
    advance(&mut game, 740);
    let mode = game.survival().unwrap();
    let flow = mode.pipe_flow(SPRINKLER).unwrap();
    assert_eq!((flow.requested, flow.received), (9, 9));
    assert_eq!(mode.fertilizer_ratio(VALVE), 0);
    assert!(mode.farm_powered(game.world(), MIXER));
    assert_eq!(mode.fertilizer_amount(VAT), Some(0));
    for field in plots() {
        assert!(
            game.world()
                .block(field)
                .and_then(farmland_moisture)
                .unwrap()
                >= 6
        );
    }
    game
}

fn stand_over(game: &mut Game, field: BlockPosition) {
    let [x, _, z] = field.0.map(|v| v as f32);
    let mut view = game.snapshot();
    view.player.feet = [x + 0.5, 2.0, z + 0.5];
    view.player.pitch = -1.5;
    view.player.yaw = 0.0;
    view.player.crouched = false;
    view.player.vertical_speed = 0.0;
    *game = Game::restore(view).unwrap();
}

fn sow(game: &mut Game, fields: &[BlockPosition], crop: CropKind) {
    let previous = count(game, Item::Seeds);
    for &field in fields {
        let index = game
            .survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .position(|stack| {
                stack.is_some_and(|stack| stack.seed_line() == Some(SeedLine::standard(crop)))
            })
            .unwrap();
        stand_over(game, field);
        assert_eq!(game.aim().unwrap().block, field);
        action(game, SurvivalAction::Sow(index), "Seeds planted");
    }
    assert_eq!(previous - count(game, Item::Seeds), fields.len() as u16);
}

fn wait_for_crop(game: &mut Game, fields: &[BlockPosition]) {
    for _ in 0..=310 {
        if fields.iter().all(|at| {
            game.world()
                .block(at.checked_offset([0, 1, 0]).unwrap())
                .is_some_and(is_ripe_crop)
        }) {
            return;
        }
        advance(game, 20);
    }
    panic!("Crops did not mature with an active sprinkler");
}

fn harvest(game: &mut Game, fields: &[BlockPosition], product: Item) -> u16 {
    pull(game, fields, product, 2)
}

fn pull(game: &mut Game, fields: &[BlockPosition], product: Item, seeds_per_plant: u16) -> u16 {
    let before = count(game, product);
    let seeds = count(game, Item::Seeds);
    let straw = count(game, Item::LongStraw);
    for &field in fields {
        stand_over(game, field);
        let hit = game.aim().unwrap();
        assert_eq!(hit.block, field.checked_offset([0, 1, 0]).unwrap());
        action(
            game,
            SurvivalAction::Mine(EMPTY),
            "Block mined - move close to pick up",
        );
        advance(game, 16);
        assert!(game.survival().unwrap().drops().is_empty());
    }
    assert_eq!(
        count(game, Item::Seeds) - seeds,
        seeds_per_plant * fields.len() as u16
    );
    let expected_straw = if product == Item::Wheat {
        fields.len() as u16
    } else {
        0
    };
    assert_eq!(count(game, Item::LongStraw) - straw, expected_straw);
    count(game, product) - before
}

fn start_compost(game: &mut Game, material: Item) {
    let amount = if material == Item::WheatBran { 8 } else { 4 };
    assert_eq!(count(game, material), amount);
    aim_at(game, BIN.0);
    let index = slot(game, material);
    action(game, SurvivalAction::Load(index), "已放入堆肥余料");
    assert_eq!(count(game, material), 0);
    assert_eq!(
        game.survival()
            .unwrap()
            .compost_status(BIN, game.tick())
            .unwrap()
            .0,
        4
    );
}

fn finish_batch(game: &mut Game) {
    let (_, remaining) = game
        .survival()
        .unwrap()
        .compost_status(BIN, game.tick())
        .unwrap();
    advance(game, remaining.unwrap() as u16);
    aim_at(game, BIN.0);
    action(game, SurvivalAction::Load(EMPTY), "已取出原肥");
    assert_eq!(count(game, Item::RawCompost), 1);
    aim_at(game, MIXER.0);
    let compost = slot(game, Item::RawCompost);
    action(game, SurvivalAction::Load(compost), "已向搅拌机投原肥");
    assert_eq!(count(game, Item::RawCompost), 0);
    let before = game.survival().unwrap().mixer_status(MIXER).unwrap().0;
    let stored = game.survival().unwrap().fertilizer_amount(VAT).unwrap();
    assert!(game.survival().unwrap().farm_powered(game.world(), MIXER));
    assert!(before >= 10);
    action(game, SurvivalAction::Load(EMPTY), "已启动肥液工单");
    advance(game, 159);
    let mode = game.survival().unwrap();
    assert_eq!(
        mode.mixer_status(MIXER).unwrap(),
        (before - 10, 0, 0, false)
    );
    assert_eq!(mode.fertilizer_amount(VAT), Some(stored + 1000));
    assert!(mode.is_alive());
}

fn cycle_valve(game: &mut Game, expected: &'static str) {
    let mut view = game.snapshot();
    view.player.crouched = true;
    *game = Game::restore(view).unwrap();
    aim_at(game, VALVE.0);
    let changed = game.step(
        Motion {
            sneak: true,
            ..Default::default()
        },
        &[Action::Survival(SurvivalAction::Load(EMPTY))],
    );
    assert_eq!(changed.outcomes, [Outcome::SurvivalMessage(expected)]);
}

#[test]
fn mixed_farm_recycles_straw_in_time_for_replanted_wheat_and_five_berries() {
    let mut game = mixed_farm(5);
    let planted = game.tick();
    sow(&mut game, &WHEAT, CropKind::Wheat);
    sow(&mut game, &BERRIES, CropKind::Strawberry);
    assert_eq!(count(&game, Item::Seeds), 0);
    wait_for_crop(&mut game, &WHEAT);
    let first = game.tick();
    assert!(WHEAT.iter().all(|&at| reserve(&game, at) == (3, 2)));
    let wheat = harvest(&mut game, &WHEAT, Item::Wheat);
    assert!((8..=12).contains(&wheat));
    assert!(BERRIES.iter().all(|at| {
        let fruit = at.checked_offset([0, 1, 0]).unwrap();
        game.survival().unwrap().crop_growth_at(fruit).unwrap() < 1.0
    }));
    start_compost(&mut game, Item::LongStraw);
    sow(&mut game, &WHEAT, CropKind::Wheat);
    let resown = game.tick();
    finish_batch(&mut game);
    let mixed = game.tick();
    let until_next_pulse = 20 - (game.tick() % 20) as u16;
    advance(&mut game, until_next_pulse);
    cycle_valve(&mut game, "支路母液比例 5%");
    // The first pulse binds one portion to each of the nine plants.
    // Neither the pause nor an SQLite restart alters the reservations.
    let run_pulses = |game: &mut Game, pulses| {
        for _ in 0..pulses {
            advance(game, 20);
            let flow = game.survival().unwrap().pipe_flow(SPRINKLER).unwrap();
            assert_eq!((flow.requested, flow.received), (9, 9));
        }
    };
    run_pulses(&mut game, 8);
    assert_eq!(game.survival().unwrap().fertilizer_amount(VAT), Some(1000));
    assert_eq!(
        game.survival().unwrap().fertilizer_available(VAT),
        Some(100)
    );
    aim_at(&mut game, VALVE.0);
    action(&mut game, SurvivalAction::Load(EMPTY), "水阀已关闭");
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    advance(&mut game, 5 * 20);
    let paused = game.survival().unwrap();
    assert!(!paused.sprinkler_active(SPRINKLER));
    assert_eq!(paused.fertilizer_amount(VAT), Some(1000));
    assert_eq!(paused.fertilizer_available(VAT), Some(100));
    assert!(plots().all(|field| paused.fertilizer_dose(field).0 == 100));
    aim_at(&mut game, VALVE.0);
    action(&mut game, SurvivalAction::Load(EMPTY), "水阀已打开");
    run_pulses(&mut game, 12);
    let served = game.tick();
    assert_eq!(game.survival().unwrap().fertilizer_ratio(VALVE), 5);
    let mode = game.survival().unwrap();
    assert_eq!(mode.fertilizer_amount(VAT), Some(1000));
    assert_eq!(mode.fertilizer_available(VAT), Some(100));
    for field in plots() {
        assert_eq!(mode.fertilizer_dose(field).0, 100);
        assert!(
            mode.crop_growth_at(field.checked_offset([0, 1, 0]).unwrap())
                .unwrap()
                < 1.0
        );
    }

    wait_for_crop(&mut game, &WHEAT);
    wait_for_crop(&mut game, &BERRIES);
    let second = game.tick();
    assert!(WHEAT.iter().all(|&at| reserve(&game, at) == (2, 2)));
    assert!(BERRIES.iter().all(|&at| reserve(&game, at) == (3, 3)));
    let next_wheat = harvest(&mut game, &WHEAT, Item::Wheat);
    assert!((8..=16).contains(&next_wheat));
    assert_eq!(game.survival().unwrap().fertilizer_amount(VAT), Some(600));
    assert_eq!(
        game.survival().unwrap().fertilizer_available(VAT),
        Some(100)
    );
    let fruit = harvest(&mut game, &BERRIES, Item::Strawberry);
    assert!((15..=35).contains(&fruit));
    assert_eq!(count(&game, Item::Seeds), 22);
    assert_eq!(game.survival().unwrap().fertilizer_amount(VAT), Some(100));
    assert!(plots().all(|field| game.survival().unwrap().fertilizer_dose(field).0 == 0));
    start_compost(&mut game, Item::LongStraw);
    sow(&mut game, &WHEAT, CropKind::Wheat);
    advance(&mut game, 10 * 20);
    let mode = game.survival().unwrap();
    assert_eq!(mode.fertilizer_amount(VAT), Some(100));
    assert_eq!(mode.fertilizer_available(VAT), Some(0));
    let partial = WHEAT.map(|at| mode.fertilizer_dose(at).0);
    assert_eq!(partial.iter().filter(|&&dose| dose == 100).count(), 1);
    assert_eq!(partial.iter().filter(|&&dose| dose == 0).count(), 3);
    println!("One full share assigned while three replanted plants wait: {partial:?}");
    finish_batch(&mut game);
    stand_over(&mut game, WHEAT[0]);
    advance(&mut game, 21 * 20);
    let mode = game.survival().unwrap();
    assert_eq!(mode.fertilizer_amount(VAT), Some(1100));
    assert_eq!(mode.fertilizer_available(VAT), Some(700));
    for field in WHEAT {
        assert_eq!(mode.fertilizer_dose(field).0, 100);
    }
    assert!(BERRIES.iter().all(|&at| mode.fertilizer_dose(at).0 == 0));
    assert!(mode.is_alive());
    assert_eq!(count(&game, Item::Seeds), 18);
    assert_eq!(count(&game, Item::Wheat), wheat + next_wheat);
    assert_eq!(count(&game, Item::Strawberry), fruit);
    assert_eq!(count(&game, Item::LongStraw), 0);
    assert_eq!(count(&game, Item::RawCompost), 0);
    println!(
        "Clear-water first wheat at {} ticks ({wheat} grain), replanted at {}, first mother liquid at {}. Second wheat + berries at {} ticks ({next_wheat} grain + {fruit} berries).",
        first - planted,
        resown - planted,
        mixed - planted,
        second - planted
    );
    println!(
        "At 5%, nine reserved per crop, with clear-water hydraulics and a 5 s valve cutoff across SQLite. All nine locked {} ticks before harvest.",
        second - served
    );
    println!(
        "Recycled 8 straw into 2 batches with 20 fresh water; delivered 9 + 4 portions, 7 left in the vat."
    );
}

#[test]
fn moving_a_live_fertilizer_vat_carries_only_the_available_stock_and_keeps_each_crop_share() {
    let mut game = mixed_farm(5);
    let give = |game: &mut Game| {
        assert_eq!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item: Item::LongStraw,
                    count: 4,
                })]
            )
            .outcomes,
            [Outcome::Control(Ok(Item::LongStraw.label()))]
        );
    };
    give(&mut game);
    start_compost(&mut game, Item::LongStraw);
    finish_batch(&mut game);
    sow(&mut game, &WHEAT, CropKind::Wheat);
    sow(&mut game, &BERRIES, CropKind::Strawberry);
    cycle_valve(&mut game, "支路母液比例 5%");
    advance(&mut game, 20);
    let mode = game.survival().unwrap();
    assert_eq!(mode.fertilizer_amount(VAT), Some(1000));
    assert_eq!(mode.fertilizer_available(VAT), Some(100));
    assert!(plots().all(|at| mode.fertilizer_dose(at).0 == 100));

    aim_at(&mut game, VAT.0);
    action(
        &mut game,
        SurvivalAction::Mine(EMPTY),
        "Block mined - move close to pick up",
    );
    assert_eq!(game.survival().unwrap().fertilizer_amount(VAT), None);
    super::collect_ground(&mut game, VAT.0, Item::FertilizerVat, 0);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();

    let [x, y, z] = VAT.0.map(|n| n as f32);
    let mut view = game.snapshot();
    view.player.feet = [x + 0.5, y + 2.2, z + 0.5];
    view.player.pitch = -1.5;
    view.player.yaw = 0.0;
    view.player.vertical_speed = 0.0;
    game = Game::restore(view).unwrap();
    let support = game.aim().unwrap();
    assert_eq!(support.block.checked_offset(support.face), Some(VAT));
    let index = slot(&game, Item::FertilizerVat);
    action(&mut game, SurvivalAction::Place(index), "Block placed");
    assert_eq!(game.survival().unwrap().fertilizer_amount(VAT), Some(100));
    assert_eq!(
        game.survival().unwrap().fertilizer_available(VAT),
        Some(100)
    );

    let unripe = BERRIES[0].checked_offset([0, 1, 0]).unwrap();
    aim_at(&mut game, unripe.0);
    let seeds = count(&game, Item::Seeds);
    action(
        &mut game,
        SurvivalAction::Mine(EMPTY),
        "Block mined - move close to pick up",
    );
    assert_eq!(game.survival().unwrap().fertilizer_dose(BERRIES[0]).0, 0);
    super::collect_ground(&mut game, unripe.0, Item::Seeds, seeds);
    wait_for_crop(&mut game, &WHEAT);
    assert!(
        WHEAT
            .iter()
            .all(|&at| game.survival().unwrap().fertilizer_dose(at).0 == 100)
    );
    harvest(&mut game, &WHEAT, Item::Wheat);
    assert_eq!(game.survival().unwrap().fertilizer_amount(VAT), Some(100));
    assert_eq!(
        game.survival().unwrap().fertilizer_available(VAT),
        Some(100)
    );
}

const DONOR: [BlockPosition; 4] = [
    BlockPosition([4, 1, 11]),
    BlockPosition([4, 1, 12]),
    BlockPosition([5, 1, 11]),
    BlockPosition([5, 1, 12]),
];

fn mill_order(game: &mut Game, station: CraftingStation, output: Item) {
    let recipe = guide::entries(true, None)
        .iter()
        .filter(|entry| entry.gets(output))
        .find_map(|entry| entry.transfer_for(station))
        .expect("guide must expose the machine order");
    let apply = |game: &mut Game, event, expected| {
        if let Some(at) = station.bench_position() {
            aim_at(game, at.0);
        }
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: event,
            },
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
    action(game, SurvivalAction::CloseInventory, "");
}

fn strawberry_yields(game: &Game) -> Vec<u16> {
    let save = serde_json::to_value(game.survival().unwrap()).unwrap();
    let crops = save["crops"].as_array().unwrap();
    plots()
        .map(|field| {
            let pos = field.checked_offset([0, 1, 0]).unwrap();
            let crop = crops
                .iter()
                .find(|crop| crop["position"] == json!(pos))
                .unwrap();
            assert_eq!(crop["line"]["crop"], "strawberry");
            assert_eq!(crop["harvest"]["residue"], false);
            crop["harvest"]["units"].as_u64().unwrap() as u16
        })
        .collect()
}

#[test]
fn stubble_wheat_branches_into_bran_compost_for_a_separate_strawberry_plot() {
    let mill = BlockPosition([4, 2, 6]);
    let bench = BlockPosition([6, 1, 8]);
    let mut view = mixed_farm(9).snapshot();
    // The donor plot is outside sprinkler coverage. Its two furrows and the
    // mill's flowing water are independent of the berry field's metered feed.
    let mut put = |at: BlockPosition, state| {
        let (section, cell) = at.split();
        view.sections.get_mut(&section).unwrap()[cell.offset()] = state;
    };
    for x in 2..=7 {
        for z in 10..=13 {
            let trench = matches!(x, 3 | 6) && matches!(z, 11 | 12);
            put(
                BlockPosition([x, 1, z]),
                if trench {
                    FluidKind::Water.source()
                } else {
                    DIRT
                },
            );
        }
    }
    for (offset, state) in WATERWHEEL.blueprint().cells() {
        put(
            BlockPosition([2, 2, 6]).checked_offset(offset).unwrap(),
            state,
        );
    }
    crate::wheel_channel(BlockPosition([2, 2, 6]), -3, true, &mut put);
    put(BlockPosition([2, 1, 3]), FluidKind::Water.source());
    put(BlockPosition([2, 1, 4]), FluidKind::Water.flow_state(7));
    put(BlockPosition([3, 2, 6]), SHORT_AXLE);
    put(mill, engine_core::content::WATER_MILL);
    put(bench, engine_core::content::ADVANCED_WORKBENCH);
    let mut game = Game::restore(view).unwrap();
    for (item, count) in [
        (Item::StoneScythe, 1),
        (Item::SieveFrame, 1),
        (Item::GrassFiber, 2),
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
    let hoe = slot(&game, Item::Hoe);
    for field in DONOR {
        stand_over(&mut game, field);
        action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    }
    sow(&mut game, &DONOR, CropKind::Wheat);
    wait_for_crop(&mut game, &DONOR);
    stand_over(&mut game, DONOR[0]);
    let scythe = slot(&game, Item::StoneScythe);
    action(
        &mut game,
        SurvivalAction::Load(scythe),
        "留茬收成已收入背包",
    );
    for field in DONOR {
        let plant = field.checked_offset([0, 1, 0]).unwrap();
        assert!(game.survival().unwrap().crop_growth_at(plant).unwrap() < 0.1);
    }
    let grain = count(&game, Item::Wheat);
    assert!((8..=12).contains(&grain));
    assert_eq!(count(&game, Item::LongStraw), 0);
    assert_eq!(count(&game, Item::Seeds), 9);
    assert!(game.survival().unwrap().drops().is_empty());
    mill_order(
        &mut game,
        CraftingStation::AdvancedTable(bench),
        Item::FlourScreen,
    );
    assert_eq!(count(&game, Item::GrassFiber), 0);
    assert!(game.survival().unwrap().farm_powered(game.world(), mill));
    for batch in 1..=8 {
        mill_order(
            &mut game,
            CraftingStation::WaterMill(mill),
            Item::CoarseFlour,
        );
        assert_eq!(count(&game, Item::CoarseFlour), 1);
        mill_order(&mut game, CraftingStation::WaterMill(mill), Item::FineFlour);
        assert_eq!(count(&game, Item::Wheat), grain - batch);
        assert_eq!(count(&game, Item::CoarseFlour), 0);
        assert_eq!(count(&game, Item::FineFlour), batch);
        assert_eq!(count(&game, Item::WheatBran), batch);
    }
    let screen =
        game.survival().unwrap().inventory().slots()[slot(&game, Item::FlourScreen)].unwrap();
    assert_eq!(screen.remaining_durability(), Some(56));
    start_compost(&mut game, Item::WheatBran);
    finish_batch(&mut game);
    let field: Vec<_> = plots().collect();
    sow(&mut game, &field, CropKind::Strawberry);
    let mut clear = Game::restore(game.snapshot()).unwrap();
    cycle_valve(&mut game, "支路母液比例 5%");
    advance(&mut clear, 1);
    stand_over(&mut game, field[0]);
    stand_over(&mut clear, field[0]);
    advance(&mut game, 21 * 20);
    advance(&mut clear, 21 * 20);
    assert_eq!(game.survival().unwrap().fertilizer_amount(VAT), Some(1000));
    assert_eq!(
        game.survival().unwrap().fertilizer_available(VAT),
        Some(100)
    );
    assert_eq!(clear.survival().unwrap().fertilizer_amount(VAT), Some(1000));
    for at in plots() {
        assert_eq!(game.survival().unwrap().fertilizer_dose(at).0, 100);
        assert_eq!(clear.survival().unwrap().fertilizer_dose(at).0, 0);
    }
    wait_for_crop(&mut game, &field);
    wait_for_crop(&mut clear, &field);
    assert_eq!(game.tick(), clear.tick());
    let fed = strawberry_yields(&game);
    let plain = strawberry_yields(&clear);
    assert!(plain.iter().all(|yield_| (3..=6).contains(yield_)));
    assert!(
        fed.iter()
            .zip(&plain)
            .all(|(a, b)| *a == *b || *a == *b + 1)
    );
    assert!(fed.iter().sum::<u16>() > plain.iter().sum::<u16>());

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    advance(&mut reopened, 50);
    assert_eq!(strawberry_yields(&reopened), fed);
    for (&at, &expected) in field.iter().zip(&fed).rev() {
        assert_eq!(harvest(&mut reopened, &[at], Item::Strawberry), expected);
    }
    for (&at, &expected) in field.iter().zip(&plain) {
        assert_eq!(harvest(&mut clear, &[at], Item::Strawberry), expected);
    }
    assert_eq!(count(&clear, Item::Seeds), 18);
    assert_eq!(clear.survival().unwrap().fertilizer_amount(VAT), Some(1000));
    assert_eq!(count(&reopened, Item::Seeds), 18);
    assert_eq!(count(&reopened, Item::WheatBran), 0);
    assert_eq!(count(&reopened, Item::T0Leaf), 0);
    assert_eq!(count(&reopened, Item::LongStraw), 0);
    assert_eq!(
        reopened.survival().unwrap().fertilizer_amount(VAT),
        Some(100)
    );
    println!(
        "Stubble: {grain} wheat, 8 grain milled and sifted to 8 fine flour + 8 bran, 8 bran composted and mixed to 10 mother liquid."
    );
    println!(
        "External 5% berry field versus water only: {fed:?} vs {plain:?}; verified cell by cell after SQLite reload and reverse harvest, 1 portion remains."
    );
}

fn reserve(game: &Game, soil: BlockPosition) -> (u8, u8) {
    game.survival()
        .unwrap()
        .soil_fertility(game.world(), soil)
        .unwrap()
}

fn grow_wheat(game: &mut Game, field: &[BlockPosition], duration: u16) {
    sow(game, field, CropKind::Wheat);
    let last = field.last().unwrap().checked_offset([0, 1, 0]).unwrap();
    // Sowing accounts for the first tick of this plant.
    advance(game, duration - 2);
    assert!(!game.world().block(last).is_some_and(is_ripe_crop));
    advance(game, 1);
    assert!(game.world().block(last).is_some_and(is_ripe_crop));
}

#[test]
fn clear_water_exhausts_nine_plots_while_real_doses_maintain_and_rebuild_them() {
    let field: Vec<_> = plots().collect();
    let mut base = mixed_farm(5);
    let give = |game: &mut Game, item, count| {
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
    give(&mut base, Item::Seeds, 5);
    for _ in 0..4 {
        give(&mut base, Item::LongStraw, 4);
        start_compost(&mut base, Item::LongStraw);
        finish_batch(&mut base);
    }
    assert_eq!(base.survival().unwrap().fertilizer_amount(VAT), Some(4000));

    let mut thin = Game::restore(base.snapshot()).unwrap();
    cycle_valve(&mut thin, "支路母液比例 5%");
    let mut fed = 0;
    for _ in 0..4 {
        grow_wheat(&mut thin, &field, 2400);
        assert!(plots().all(|at| reserve(&thin, at) == (3, 3)));
        assert!(plots().all(|at| thin.survival().unwrap().fertilizer_dose(at).0 == 100));
        fed += harvest(&mut thin, &field, Item::Wheat);
    }
    assert_eq!(thin.survival().unwrap().fertilizer_amount(VAT), Some(400));

    let mut clear = base;
    let mut grain = 0;
    for next in [2, 1, 0] {
        grow_wheat(&mut clear, &field, 2400);
        assert!(plots().all(|at| reserve(&clear, at) == (next + 1, next)));
        let batch = harvest(&mut clear, &field, Item::Wheat);
        assert!(plots().all(|at| reserve(&clear, at) == (next, next)));
        assert!((18..=27).contains(&batch));
        grain += batch;
        if next == 1 {
            let mut partial = Game::restore(clear.snapshot()).unwrap();
            let mut regular = Game::restore(clear.snapshot()).unwrap();
            cycle_valve(&mut regular, "支路母液比例 5%");
            cycle_valve(&mut regular, "支路母液比例 10%");
            grow_wheat(&mut regular, &field, 2400);
            assert!(plots().all(|at| reserve(&regular, at) == (1, 2)));
            assert!(plots().all(|at| regular.survival().unwrap().fertilizer_dose(at).0 == 200));
            assert_eq!(
                regular.survival().unwrap().fertilizer_amount(VAT),
                Some(4000)
            );
            assert_eq!(
                regular.survival().unwrap().fertilizer_available(VAT),
                Some(2200)
            );
            harvest(&mut regular, &field, Item::Wheat);
            assert!(plots().all(|at| reserve(&regular, at) == (2, 2)));
            assert_eq!(
                regular.survival().unwrap().fertilizer_amount(VAT),
                Some(2200)
            );

            // Stopping the water once the share is locked preserves the soil dose.
            sow(&mut partial, &field, CropKind::Wheat);
            let wait = 20 - (partial.tick() % 20) as u16;
            advance(&mut partial, wait);
            cycle_valve(&mut partial, "支路母液比例 5%");
            advance(&mut partial, 8 * 20);
            aim_at(&mut partial, VALVE.0);
            action(&mut partial, SurvivalAction::Load(EMPTY), "水阀已关闭");
            assert!(plots().all(|at| reserve(&partial, at) == (1, 1)));
            wait_for_crop(&mut partial, &field);
            assert!(plots().all(|at| reserve(&partial, at) == (1, 1)));
            assert!(plots().all(|at| partial.survival().unwrap().fertilizer_dose(at).0 == 100));
            assert_eq!(
                partial.survival().unwrap().fertilizer_amount(VAT),
                Some(4000)
            );
            assert_eq!(
                partial.survival().unwrap().fertilizer_available(VAT),
                Some(3100)
            );
            harvest(&mut partial, &field, Item::Wheat);
            assert_eq!(
                partial.survival().unwrap().fertilizer_amount(VAT),
                Some(3100)
            );
        }
    }
    let mut restore = Game::restore(clear.snapshot()).unwrap();
    // Give both trials the same maturity ticks and therefore the same harvest rolls.
    advance(&mut clear, 3);
    grow_wheat(&mut clear, &field, 3600);
    let last = pull(&mut clear, &field, Item::Wheat, 1);
    assert!((9..=18).contains(&last));
    assert!(plots().all(|at| reserve(&clear, at) == (0, 0)));
    assert_eq!(clear.survival().unwrap().fertilizer_amount(VAT), Some(4000));

    for expected in ["支路母液比例 5%", "支路母液比例 10%", "支路母液比例 20%"] {
        cycle_valve(&mut restore, expected);
    }
    grow_wheat(&mut restore, &field, 3600);
    assert!(plots().all(|at| reserve(&restore, at) == (0, 4)));
    assert!(plots().all(|at| restore.survival().unwrap().fertilizer_dose(at).0 == 400));
    assert_eq!(
        restore.survival().unwrap().fertilizer_amount(VAT),
        Some(4000)
    );
    assert_eq!(
        restore.survival().unwrap().fertilizer_available(VAT),
        Some(400)
    );
    // The depleted cycle keeps its one returned seed when this harvest restores the plot.
    let repaired = pull(&mut restore, &field, Item::Wheat, 1);
    assert!(plots().all(|at| reserve(&restore, at) == (4, 4)));
    assert_eq!(
        restore.survival().unwrap().fertilizer_amount(VAT),
        Some(400)
    );
    assert_eq!(repaired, last + 9);
    cycle_valve(&mut restore, "支路清水供给");
    grow_wheat(&mut restore, &field, 2400);
    assert_eq!(harvest(&mut restore, &field, Item::Wheat), 27);
    assert!(plots().all(|at| reserve(&restore, at) == (3, 3)));
    println!(
        "36 wheat harvests: clear {} grain including {} on exhausted soil, thin {} grain using 36 concentrate. Strong dose restored nine plots and following clear harvest gave 27.",
        grain + last,
        last,
        fed
    );
}

#[test]
fn rebuilding_the_ground_does_not_replenish_it_and_an_unripe_legume_cannot_restore_it() {
    let mut game = mixed_farm(5);
    let at = WHEAT[0];
    grow_wheat(&mut game, &[at], 2400);
    harvest(&mut game, &[at], Item::Wheat);
    assert_eq!(reserve(&game, at), (2, 2));
    stand_over(&mut game, at);
    action(
        &mut game,
        SurvivalAction::Mine(EMPTY),
        "Block mined - move close to pick up",
    );
    advance(&mut game, 16);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let game = store.load().unwrap().unwrap();
    let mut view = game.snapshot();
    view.player.feet = [12.5, 2.7, 11.5];
    view.player.vertical_speed = 0.0;
    let mut game = Game::restore(view).unwrap();
    let dirt = slot(&game, Item::Dirt);
    action(&mut game, SurvivalAction::Place(dirt), "Block placed");
    stand_over(&mut game, at);
    let hoe = slot(&game, Item::Hoe);
    action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
    assert_eq!(reserve(&game, at), (2, 2));

    let mut view = game.snapshot();
    let mut mode = serde_json::to_value(view.survival.take().unwrap()).unwrap();
    mode["inventory"]["slots"][20] = json!(Stack::seeds(SeedLine::standard(CropKind::Bean), 1));
    view.survival = Some(serde_json::from_value(mode).unwrap());
    game = Game::restore(view).unwrap();
    advance(&mut game, 740);
    sow(&mut game, &[at], CropKind::Bean);
    assert_eq!(reserve(&game, at), (2, 3));
    advance(&mut game, 100);
    action(
        &mut game,
        SurvivalAction::Mine(EMPTY),
        "Block mined - move close to pick up",
    );
    advance(&mut game, 16);
    assert_eq!(reserve(&game, at), (2, 2));
    assert_eq!(count(&game, Item::Bean), 0);
    sow(&mut game, &[at], CropKind::Bean);
    advance(&mut game, 4799);
    assert_eq!(reserve(&game, at), (2, 3));
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    advance(&mut game, 100);
    assert_eq!(reserve(&game, at), (2, 3));
    harvest(&mut game, &[at], Item::Bean);
    assert_eq!(reserve(&game, at), (3, 3));
}
