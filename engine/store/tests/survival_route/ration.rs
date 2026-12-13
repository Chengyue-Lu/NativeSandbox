use super::{Scratch, action, advance, aim_at, count, mount_cooking_rack, slot};
use engine_core::{
    AIR, Action, BlockPosition, ControlAction, CraftingStation, FieldAchievement, Game,
    HorizontalFacing, InventorySlot, Motion, Outcome, Player, SECTION_BLOCKS, SlotAction,
    SurvivalAction,
    content::{
        ADVANCED_WORKBENCH, DIRT, FluidKind, Item, SHORT_AXLE, WATER_MILL, wooden_press_filter,
    },
    farmstead::WATERWHEEL,
    guide, oven,
};
use engine_store::WorldStore;

const BENCH: BlockPosition = BlockPosition([3, 1, 6]);
const KITCHEN: BlockPosition = BlockPosition([4, 1, 10]);
const PRESS: BlockPosition = BlockPosition([12, 1, 12]);
const LOOM: BlockPosition = BlockPosition([7, 1, 12]);
const FIRE: BlockPosition = BlockPosition([10, 1, 3]);
const OVEN: BlockPosition = BlockPosition([11, 1, 7]);
const MILL: BlockPosition = BlockPosition([7, 3, 5]);

fn supply(game: &mut Game, item: Item, count: u16) {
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

fn at_view(game: &mut Game, player: Player) {
    let mut saved = game.snapshot();
    saved.player = player;
    *game = Game::restore(saved).unwrap();
}

fn empty(game: &Game) -> usize {
    game.survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .rposition(Option::is_none)
        .unwrap()
}

fn place_at(game: &mut Game, at: BlockPosition, item: Item) {
    supply(game, item, if item == Item::Stick { 3 } else { 1 });
    let [x, y, z] = at.0.map(|part| part as f32);
    let mut player = game.player();
    player.feet = [x + 0.5, y, z + 2.2];
    player.vertical_speed = 0.0;
    player.yaw = 0.0;
    player.pitch = (y - player.eye()[1]).atan2(1.7);
    at_view(game, player);
    assert_eq!(
        game.aim().unwrap().block,
        at.checked_offset([0, -1, 0]).unwrap()
    );
    let held = slot(game, item);
    action(game, SurvivalAction::Place(held), "Block placed");
}

fn setup() -> Game {
    let mut saved = Game::stone_age_world(1122).snapshot();
    saved.stream = None;
    let mut terrain = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| terrain[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    for (delta, state) in oven::blueprint().cells().skip(1) {
        put(
            OVEN.checked_offset(HorizontalFacing::South.rotate(delta))
                .unwrap(),
            state,
        );
    }
    let wheel = BlockPosition([5, 3, 5]);
    for (delta, state) in WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(delta).unwrap(), state);
    }
    put(BlockPosition([5, 1, 3]), FluidKind::Water.source());
    put(BlockPosition([5, 1, 4]), FluidKind::Water.flow_state(6));
    put(BlockPosition([6, 3, 5]), SHORT_AXLE);
    put(MILL, WATER_MILL);
    put(BENCH, ADVANCED_WORKBENCH);
    saved.sections.insert(OVEN.split().0, terrain);
    let mut game = Game::restore(saved).unwrap();
    place_at(&mut game, KITCHEN, Item::KitchenTable);
    place_at(&mut game, PRESS, Item::WoodenPress);
    place_at(&mut game, LOOM, Item::WoodenLoom);
    place_at(&mut game, OVEN, Item::BrickOven);
    place_at(&mut game, FIRE, Item::Stick);
    assert!(game.survival().unwrap().farm_powered(game.world(), MILL));
    game
}

fn face_station(game: &mut Game, station: CraftingStation) {
    if station == CraftingStation::Kitchen(KITCHEN) {
        at_view(
            game,
            Player {
                feet: [4.5, 3.5, 10.5],
                yaw: 0.0,
                pitch: -1.52,
                ..game.player()
            },
        );
    } else if let Some(at) = station.bench_position() {
        aim_at(game, at.0);
    }
}

fn begin_order(game: &mut Game, station: CraftingStation, output: Item) -> u16 {
    let recipe = guide::entries(true, None)
        .iter()
        .filter(|entry| entry.gets(output))
        .find_map(|entry| entry.transfer_for(station))
        .unwrap_or_else(|| panic!("missing guide for {output:?}"));
    face_station(game, station);
    action(
        game,
        SurvivalAction::Inventory {
            station,
            action: SlotAction::FillRecipe(recipe),
        },
        "",
    );
    action(
        game,
        SurvivalAction::Inventory {
            station,
            action: SlotAction::Click(InventorySlot::Result, false),
        },
        "Workbench order started",
    );
    game.survival()
        .unwrap()
        .craft_order(station)
        .unwrap()
        .duration()
}

fn get_order(game: &mut Game, station: CraftingStation) {
    face_station(game, station);
    action(
        game,
        SurvivalAction::Inventory {
            station,
            action: SlotAction::Quick(InventorySlot::Result),
        },
        "Workbench output taken",
    );
}

fn make(game: &mut Game, station: CraftingStation, item: Item) {
    let before = count(game, item);
    let ticks = begin_order(game, station, item);
    advance(game, ticks + 50);
    get_order(game, station);
    assert_eq!(count(game, item), before + 1, "{item:?}");
}

fn use_fire(game: &mut Game, item: Item, message: &str) {
    aim_at(game, FIRE.0);
    let used = slot(game, item);
    action(game, SurvivalAction::Load(used), message);
}

fn wait_for_meal(game: &mut Game, meal: Item) {
    for _ in 0..100 {
        let pot = game.survival().unwrap().campfire(FIRE).unwrap();
        if pot.contents[5].is_some_and(|s| s.item == meal) {
            return;
        }
        advance(game, 20);
    }
    panic!("no ready pot meal {meal:?}");
}

fn face_oven(game: &mut Game) {
    at_view(
        game,
        Player {
            feet: [11.5, 1.0, 10.35],
            yaw: 0.0,
            pitch: -0.34,
            ..game.player()
        },
    );
}

fn bake(game: &mut Game, input: Item, output: Item, min: u16) {
    face_oven(game);
    let ingredient = slot(game, input);
    action(game, SurvivalAction::Load(ingredient), "已送入一份面团");
    let start = game.tick();
    for _ in 0..190 {
        if game
            .survival()
            .unwrap()
            .oven_at(OVEN, game.world())
            .unwrap()
            .slots[3]
            .is_some_and(|s| s.item == output)
        {
            break;
        }
        advance(game, 20);
    }
    assert!(game.tick() - start >= u64::from(min - 1) * 20);
    face_oven(game);
    let hand = empty(game);
    action(game, SurvivalAction::Load(hand), "已取出烤好的面食");
    assert!(count(game, output) > 0);
}

#[test]
fn farm_ration_processes_twenty_harvest_units_and_counts_only_the_pressed_biscuit() {
    let mut game = setup();
    let plants = [
        (Item::Wheat, 1),
        (Item::Rice, 1),
        (Item::Potato, 1),
        (Item::Soybean, 1),
        (Item::Bean, 1),
        (Item::Carrot, 1),
        (Item::Cabbage, 1),
        (Item::Tomato, 1),
        (Item::Cucumber, 1),
        (Item::Onion, 1),
        (Item::WhiteMushroom, 1),
        (Item::Strawberry, 1),
        (Item::Watermelon, 1),
        (Item::SugarCane, 1),
        (Item::Peanut, 4),
        (Item::CottonBoll, 2),
    ];
    assert_eq!(plants.iter().map(|(_, n)| n).sum::<u16>(), 20);
    for (item, quantity) in plants {
        supply(&mut game, item, quantity);
    }
    supply(&mut game, Item::FlourScreen, 1);
    supply(&mut game, Item::CookingRack, 1);
    for (item, quantity) in [
        (Item::CeramicPot, 1),
        (Item::Cup, 2),
        (Item::Bowl, 1),
        (Item::WaterCup, 2),
        (Item::BoiledWaterCup, 1),
        (Item::Log, 8),
        (Item::Bark, 2),
        (Item::FireDrill, 1),
        (Item::FilterCloth, 1),
        (Item::HandSpindle, 1),
    ] {
        supply(&mut game, item, quantity);
    }
    assert_eq!(count(&game, Item::CompressedBiscuit), 3);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_biscuit_press
            .is_none()
    );
    aim_at(&mut game, PRESS.0);
    let filter = slot(&game, Item::FilterCloth);
    action(&mut game, SurvivalAction::Load(filter), "滤布已装入木榨");
    let press = CraftingStation::WoodenPress(PRESS, true);
    let kitchen = CraftingStation::Kitchen(KITCHEN);
    let mill = CraftingStation::WaterMill(MILL);
    let pocket = CraftingStation::Player;

    make(&mut game, mill, Item::CoarseFlour);
    make(&mut game, mill, Item::FineFlour);
    assert_eq!(count(&game, Item::WheatBran), 1);
    make(&mut game, press, Item::CaneJuiceCup);
    make(&mut game, press, Item::PeanutOil);
    assert_eq!(count(&game, Item::PeanutOilCake), 1);

    aim_at(&mut game, FIRE.0);
    mount_cooking_rack(&mut game);
    for (item, message) in [
        (Item::Log, "Campfire fuel added"),
        (Item::Bark, "Campfire tinder added"),
        (Item::FireDrill, "Campfire lit"),
        (Item::Potato, "Food placed on cooking rack"),
    ] {
        use_fire(&mut game, item, message);
    }
    wait_for_meal(&mut game, Item::BakedPotato);
    aim_at(&mut game, FIRE.0);
    let hand = empty(&game);
    action(&mut game, SurvivalAction::Load(hand), "Food or water taken");
    use_fire(&mut game, Item::CeramicPot, "Cooking pot mounted");
    use_fire(&mut game, Item::CaneJuiceCup, "蔗汁已倒入陶锅");
    wait_for_meal(&mut game, Item::RawSugar);
    advance(&mut game, 300);
    aim_at(&mut game, FIRE.0);
    let hand = empty(&game);
    action(&mut game, SurvivalAction::Load(hand), "已取出粗糖");
    make(
        &mut game,
        CraftingStation::AdvancedTable(BENCH),
        Item::SugaredStrawberries,
    );

    use_fire(&mut game, Item::Log, "Campfire fuel added");
    use_fire(&mut game, Item::WaterCup, "Water poured into pot");
    use_fire(&mut game, Item::Rice, "Ingredient added to pot");
    wait_for_meal(&mut game, Item::RicePorridge);
    use_fire(&mut game, Item::Bowl, "Meal served");
    make(&mut game, kitchen, Item::GrainPotatoDough);

    use_fire(&mut game, Item::WaterCup, "Water poured into pot");
    use_fire(&mut game, Item::Soybean, "Ingredient added to pot");
    use_fire(&mut game, Item::Bean, "Ingredient added to pot");
    wait_for_meal(&mut game, Item::BoiledMixedBeans);
    aim_at(&mut game, FIRE.0);
    let hand = empty(&game);
    action(&mut game, SurvivalAction::Load(hand), "已取出锅内成品");
    use_fire(
        &mut game,
        Item::SugaredStrawberries,
        "Ingredient added to pot",
    );
    use_fire(&mut game, Item::Watermelon, "Ingredient added to pot");
    wait_for_meal(&mut game, Item::ConcentratedFruitPaste);
    aim_at(&mut game, FIRE.0);
    let hand = empty(&game);
    action(&mut game, SurvivalAction::Load(hand), "已取出锅内成品");

    make(&mut game, kitchen, Item::VegetableMushroomMix);
    face_oven(&mut game);
    for _ in 0..4 {
        let log = slot(&game, Item::Log);
        action(&mut game, SurvivalAction::Load(log), "砖炉已装一份燃料");
    }
    let bark = slot(&game, Item::Bark);
    action(&mut game, SurvivalAction::Load(bark), "砖炉已装引火物");
    let igniter = slot(&game, Item::FireDrill);
    action(&mut game, SurvivalAction::Load(igniter), "砖炉已点燃");
    for (input, baked, powder, seconds) in [
        (
            Item::GrainPotatoDough,
            Item::GrainPotatoCrisp,
            Item::GrainPotatoFlour,
            60,
        ),
        (
            Item::BoiledMixedBeans,
            Item::CrispMixedBeans,
            Item::CookedBeanFlour,
            45,
        ),
        (
            Item::VegetableMushroomMix,
            Item::DriedVegetableMushrooms,
            Item::VegetableMushroomFlour,
            75,
        ),
    ] {
        bake(&mut game, input, baked, seconds);
        make(&mut game, mill, powder);
    }

    for _ in 0..2 {
        make(&mut game, pocket, Item::CottonLint);
        make(
            &mut game,
            CraftingStation::AdvancedTable(BENCH),
            Item::CottonThread,
        );
    }
    make(&mut game, CraftingStation::Loom(LOOM), Item::CottonCloth);
    let duration = begin_order(&mut game, kitchen, Item::RationDough);
    assert_eq!(duration, 200);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    advance(&mut game, 80);
    store.save(&game).unwrap();
    game = store.load().unwrap().unwrap();
    advance(&mut game, 125);
    let order = game.survival().unwrap().craft_order(kitchen).unwrap();
    let returns: Vec<_> = (0..9).filter_map(|slot| order.grid_stack(slot)).collect();
    assert_eq!(returns.len(), 2);
    assert!(
        returns
            .iter()
            .all(|stack| stack.item == Item::Cup && stack.count == 1)
    );
    get_order(&mut game, kitchen);
    bake(&mut game, Item::RationDough, Item::BakedRation, 120);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_biscuit_press
            .is_none()
    );
    assert_eq!(begin_order(&mut game, press, Item::CompressedBiscuit), 1200);
    advance(&mut game, 1201);
    assert_eq!(count(&game, Item::CompressedBiscuit), 3);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .field_achieved(FieldAchievement::PackedRation)
    );
    get_order(&mut game, press);
    assert_eq!(count(&game, Item::CompressedBiscuit), 4);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_biscuit_press,
        Some(PRESS)
    );
    assert_eq!(
        wooden_press_filter(game.world().block(PRESS).unwrap()),
        Some(true)
    );
    assert!(plants.iter().all(|&(item, _)| count(&game, item) == 0));
    store.save(&game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    assert!(
        reopened
            .survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .field_achieved(FieldAchievement::PackedRation)
    );
    println!(
        "Twenty crop units through all stations; 2 cups returned on reloaded dough, 1 pressed biscuit"
    );
}

#[test]
fn everyday_cooking_serves_all_eight_dishes_and_returns_the_used_bowl() {
    let mut game = setup();
    for (item, quantity) in [
        (Item::CookedBeanFlour, 2),
        (Item::GrainPotatoFlour, 2),
        (Item::VegetableMushroomFlour, 2),
        (Item::DriedVegetableMushrooms, 1),
        (Item::FishMeat, 1),
        (Item::RawSugar, 1),
        (Item::WaterCup, 2),
        (Item::BoiledWaterCup, 2),
        (Item::Bowl, 4),
        (Item::WheatDough, 2),
        (Item::PeanutOil, 2),
        (Item::Bread, 1),
        (Item::ConcentratedFruitPaste, 2),
        (Item::FreshCheese, 1),
        (Item::CeramicPot, 1),
        (Item::CookingRack, 1),
        (Item::Log, 5),
        (Item::Bark, 2),
        (Item::FireDrill, 1),
    ] {
        supply(&mut game, item, quantity);
    }

    let kitchen = CraftingStation::Kitchen(KITCHEN);
    for item in [
        Item::GrainPotatoMash,
        Item::SweetBeanMash,
        Item::JamBread,
        Item::JamFreshCheese,
        Item::BeanFlatbreadDough,
        Item::VegetableCrispDough,
    ] {
        make(&mut game, kitchen, item);
    }

    aim_at(&mut game, FIRE.0);
    mount_cooking_rack(&mut game);
    for (item, message) in [
        (Item::Log, "Campfire fuel added"),
        (Item::Bark, "Campfire tinder added"),
        (Item::FireDrill, "Campfire lit"),
        (Item::CeramicPot, "Cooking pot mounted"),
    ] {
        use_fire(&mut game, item, message);
    }
    for (inputs, soup) in [
        (
            [Item::GrainPotatoFlour, Item::VegetableMushroomFlour],
            Item::VegetableMushroomSoup,
        ),
        (
            [Item::DriedVegetableMushrooms, Item::FishMeat],
            Item::FishVegetableSoup,
        ),
    ] {
        use_fire(&mut game, Item::WaterCup, "Water poured into pot");
        for item in inputs {
            use_fire(&mut game, item, "Ingredient added to pot");
        }
        wait_for_meal(&mut game, soup);
        use_fire(&mut game, Item::Bowl, "Meal served");
        assert_eq!(count(&game, soup), 1);
    }

    face_oven(&mut game);
    for (item, message) in [
        (Item::Log, "砖炉已装一份燃料"),
        (Item::Log, "砖炉已装一份燃料"),
        (Item::Bark, "砖炉已装引火物"),
        (Item::FireDrill, "砖炉已点燃"),
    ] {
        let hand = slot(&game, item);
        action(&mut game, SurvivalAction::Load(hand), message);
    }
    bake(&mut game, Item::BeanFlatbreadDough, Item::BeanFlatbread, 50);
    bake(
        &mut game,
        Item::VegetableCrispDough,
        Item::VegetableCrisp,
        50,
    );

    assert_eq!(count(&game, Item::Bowl), 0);
    let hand = slot(&game, Item::FishVegetableSoup);
    action(&mut game, SurvivalAction::Eat(hand), "喝下什锦鱼汤");
    assert_eq!(count(&game, Item::Bowl), 1);
    println!("Eight distinct meals made via their own stations, soup returns exactly one bowl");
}
