use super::super::super::super::{Scratch, action, advance, chef, count, slot};
use super::super::super::{collect_materials, collect_seed, hand_water, plant, seed_slot};
use super::super::{
    animal, build_pen, butcher, empty_hand, find_pen, make_wood_stock, raw_log, tame_in_pen,
    use_item,
};
use super::{
    NaturalKitchen, aim, collect, collect_nearby_drop, craft, face_kiln, get_material, ignite_kiln,
    load_charcoal_pit, mine, nearby, nearby_patch, place, preserve_evidence,
    reach_connected_kitchen, refill_cup, screen,
};
use engine_core::{
    AIR, Action, AnimalKind, BlockPosition, BlockState, CraftingStation, CropKind, Game,
    InventorySlot, Motion, Outcome, SlotAction, SurvivalAction,
    content::{self, FluidKind, Item},
    kitchen::{
        self, Action as Cook, Area, Mode, PrepAction, PrepRecipe, Quality, Recipe, Technique,
    },
};
use engine_store::WorldStore;

#[path = "chef_sushi.rs"]
mod sushi;

fn vegetable_habitats(game: &Game, land: BlockPosition) -> Vec<(BlockPosition, BlockState)> {
    let mut samples = Vec::new();
    for at in [
        BlockPosition([12, 21, 18]),
        land,
        BlockPosition([-48, 21, 18]),
    ] {
        samples.extend(nearby(game, at));
    }
    samples
}

fn store_spares(world: &mut NaturalKitchen) {
    let game = &mut world.game;
    let land = nearby(game, world.basic);
    make_wood_stock(game, &land, 4, 0);
    craft(game, CraftingStation::Player, Item::WoodenBox);
    let chest = nearby_patch(game, world.advanced, 5, 1, 1);
    place(game, chest, Item::WoodenBox);
    assert!(aim(game, chest, false));
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(chest))]
        )
        .outcomes,
        [Outcome::ChestOpened(chest)]
    );
    for item in [
        Item::T0Leaf,
        Item::LeatherStrip,
        Item::TreeCutting,
        Item::Leather,
        Item::RawAnimalFat,
        Item::StoneFishingSpear,
    ] {
        while count(game, item) != 0 {
            let before = count(game, item);
            let bag = slot(game, item);
            action(
                game,
                SurvivalAction::Inventory {
                    station: CraftingStation::WoodenBox(chest),
                    action: SlotAction::Quick(InventorySlot::Bag(bag)),
                },
                "",
            );
            assert!(count(game, item) < before, "stored spare {item:?}");
        }
    }
    action(game, SurvivalAction::CloseChest(chest), "");
}

fn sow_rice(game: &mut Game, watercourse: &[(BlockPosition, BlockState)]) -> BlockPosition {
    let flooded = watercourse
        .iter()
        .copied()
        .find_map(|(at, state)| {
            if FluidKind::at(state) != Some(FluidKind::Water) {
                return None;
            }
            let support = at.checked_offset([0, -1, 0]).unwrap();
            let surface = at.checked_offset([0, 1, 0]).unwrap();
            let beside = |world: &Game| {
                [[0, 0, 1], [0, 0, -1], [1, 0, 0], [-1, 0, 0]]
                    .into_iter()
                    .any(|delta| {
                        world
                            .world()
                            .water_presence(at.checked_offset(delta).unwrap())
                            == Some(true)
                    })
            };
            (aim(game, support, true)
                && game.world().block(support).is_some_and(content::is_solid)
                && game.world().water_presence(at) == Some(true)
                && game.world().block(surface) == Some(AIR)
                && beside(game))
            .then_some(at)
        })
        .expect("a shallow open river tile beside retained water");
    // Replace one shallow tile with carried dirt. Its neighbouring water remains in the world.
    let dirt = slot(game, Item::Dirt);
    action(game, SurvivalAction::Place(dirt), "Block placed");
    assert_eq!(game.world().block(flooded), Some(content::DIRT));
    assert!(aim(game, flooded, true));
    let hoe = slot(game, Item::Hoe);
    action(game, SurvivalAction::Till(hoe), "Soil tilled");
    assert!(aim(game, flooded, true));
    let rice = seed_slot(game, CropKind::Rice).unwrap();
    action(game, SurvivalAction::Sow(rice), "Seeds planted");
    flooded.checked_offset([0, 1, 0]).unwrap()
}

fn discover_chickens(game: &mut Game, from: BlockPosition) -> Vec<u64> {
    let [x, _, z] = from.0;
    let offsets = [24, 48, 72, 96, 120, 144];
    for range in offsets {
        for [dx, dz] in [
            [range, 0],
            [0, range],
            [-range, 0],
            [0, -range],
            [range, range],
            [range, -range],
            [-range, range],
            [-range, -range],
        ] {
            let (sx, sz) = (x + dx, z + dz);
            let surface = game
                .terrain_preview()
                .unwrap()
                .geology_surface(sx, sz)
                .unwrap();
            if game
                .review_pose(
                    [
                        sx as f32 + 0.5,
                        surface.height as f32 + 3.0,
                        sz as f32 + 0.5,
                    ],
                    0.0,
                    0.0,
                )
                .is_err()
            {
                continue;
            }
            advance(game, 22);
            for bird in game
                .survival()
                .unwrap()
                .animals()
                .iter()
                .copied()
                .filter(|animal| animal.kind == AnimalKind::Chicken && !animal.young())
            {
                let flock: Vec<_> = game
                    .survival()
                    .unwrap()
                    .animals()
                    .iter()
                    .filter(|a| {
                        a.kind == AnimalKind::Chicken
                            && !a.young()
                            && a.position.0[0].abs_diff(bird.position.0[0]) <= 8
                            && a.position.0[2].abs_diff(bird.position.0[2]) <= 8
                    })
                    .map(|a| a.id)
                    .collect();
                if flock.len() >= 2 {
                    eprintln!(
                        "natural chicken flock {:?}, near {:?}",
                        flock, bird.position
                    );
                    return flock;
                }
            }
        }
    }
    panic!("could not find a flock of two naturally spawned adult chickens");
}

fn seasonings_and_rice(
    game: &mut Game,
    basic: BlockPosition,
) -> ([BlockPosition; 3], Vec<(BlockPosition, BlockState)>) {
    let map = vegetable_habitats(game, basic);
    let river = nearby(game, BlockPosition([12, 21, 18]));
    let wild_rice = collect_seed(game, &map, CropKind::Rice);
    let wild_ginger = collect_seed(game, &map, CropKind::Ginger);
    collect_seed(game, &map, CropKind::SpringOnion);
    let salt = mine(game, &map, |state| state == content::SALTY_SAND, None);
    let before = count(game, Item::SaltySand);
    collect(game, salt, |stack| stack.item == Item::SaltySand);
    if count(game, Item::SaltySand) == before {
        collect_nearby_drop(game, salt, Item::SaltySand, before);
    }
    assert!(count(game, Item::SaltySand) > before);
    let rice = sow_rice(game, &river);
    let ground = nearby(game, basic);
    let ginger = plant(game, &ground, CropKind::Ginger);
    let onion = plant(game, &ground, CropKind::SpringOnion);
    eprintln!(
        "wild rice {wild_rice:?}, wild ginger {wild_ginger:?}, salt sand {salt:?}, fields {rice:?} and {ginger:?}"
    );
    ([rice, ginger, onion], river)
}

fn keep_alive(game: &mut Game, river: &[(BlockPosition, BlockState)]) {
    let player = game.survival().unwrap();
    if player.hydration() > 9 && player.food() > 10.0 {
        return;
    }
    if count(game, Item::CompressedBiscuit) != 0 {
        let chosen = slot(game, Item::CompressedBiscuit);
        action(
            game,
            SurvivalAction::Eat(chosen),
            "Compressed biscuit eaten",
        );
    } else if player.hydration() <= 9
        && count(game, Item::Cup) == 0
        && count(game, Item::BoiledWaterCup) > 0
    {
        // A rain delay can consume the last provision before the first cooking step frees a cup.
        let cup = slot(game, Item::BoiledWaterCup);
        action(game, SurvivalAction::Eat(cup), "Boiled water drunk");
    } else if player.hydration() <= 9 {
        let pose = game.player();
        refill_cup(game, river);
        let cup = slot(game, Item::WaterCup);
        action(game, SurvivalAction::Eat(cup), "Water drunk");
        game.review_pose(pose.feet, pose.yaw, pose.pitch).unwrap();
    } else {
        let meal = [Item::RoastedFish, Item::RoastedMeat, Item::Porridge]
            .into_iter()
            .find(|&item| count(game, item) != 0)
            .expect("natural provisions for the cook");
        let chosen = slot(game, meal);
        let before = count(game, meal);
        game.step(
            engine_core::Motion::default(),
            &[engine_core::Action::Survival(SurvivalAction::Eat(chosen))],
        );
        assert_eq!(
            count(game, meal),
            before - 1,
            "the meal must still be edible"
        );
    }
}

fn wait_at(
    game: &mut Game,
    river: &[(BlockPosition, BlockState)],
    description: &str,
    ready: impl Fn(&Game) -> bool,
) {
    wait_until(game, description, 250, ready, |g| keep_alive(g, river));
}

fn wait_until(
    game: &mut Game,
    description: &str,
    steps: u32,
    ready: impl Fn(&Game) -> bool,
    mut provision: impl FnMut(&mut Game),
) {
    for _ in 0..steps {
        if ready(game) {
            return;
        }
        provision(game);
        advance(game, 100);
    }
    assert!(
        ready(game),
        "timed out waiting for {description} at tick {}",
        game.tick()
    );
}

fn prepare_at(
    game: &mut Game,
    at: BlockPosition,
    recipe: PrepRecipe,
    river: &[(BlockPosition, BlockState)],
) {
    assert!(aim(game, at, false));
    crate::chef::start_prep(game, at, recipe);
    wait_at(game, river, "kitchen preparation", |g| {
        g.survival()
            .unwrap()
            .chef_preparation(at)
            .is_some_and(|prep| prep.ready)
    });
    assert!(aim(game, at, false));
    action(
        game,
        SurvivalAction::ChefPrep {
            at,
            action: PrepAction::Collect(64),
        },
        "领取备料",
    );
}

fn fire_batch(
    game: &mut Game,
    basic: BlockPosition,
    kiln: BlockPosition,
    blanks: Item,
    quantity: u16,
    river: &[(BlockPosition, BlockState)],
) {
    ensure_drill(game, basic);
    face_kiln(game, kiln);
    let bricks = blanks == Item::DryBrick;
    for _ in 0..quantity {
        use_item(
            game,
            blanks,
            if bricks {
                "Dry brick loaded"
            } else {
                "Dry vessel loaded"
            },
        );
    }
    ignite_kiln(game, kiln);
    wait_at(game, river, "cooled cookware or bricks", |g| {
        g.survival()
            .unwrap()
            .kiln_at(kiln, g.world())
            .is_some_and(|view| view.status == "Batch ready to take")
    });
    face_kiln(game, kiln);
    let hand = empty_hand(game);
    action(
        game,
        SurvivalAction::Load(hand),
        if bricks {
            "Fired bricks taken"
        } else {
            "Ceramic vessel taken"
        },
    );
}

fn ensure_drill(game: &mut Game, basic: BlockPosition) {
    if count(game, Item::FireDrill) != 0 {
        return;
    }
    let land = nearby(game, basic);
    if count(game, Item::GrassCord) == 0 {
        collect_materials(game, &land, 2, 0, 0);
        craft(game, CraftingStation::Player, Item::GrassCord);
    }
    make_wood_stock(game, &land, 0, 2);
    assert!(aim(game, basic, false));
    craft(game, CraftingStation::Table(basic), Item::FireDrill);
}

fn make_second_stove(
    world: &mut NaturalKitchen,
    river: &[(BlockPosition, BlockState)],
) -> BlockPosition {
    let NaturalKitchen {
        game,
        basic,
        advanced,
        table,
        stove,
        sieve,
        kiln,
        pit,
    } = world;
    let land = nearby(game, *basic);
    get_material(game, river, |s| s == content::CLAY, Item::Clay, 7);
    get_material(game, river, |s| s == content::SAND, Item::Sand, 4);
    screen(game, *sieve, Item::Clay, Item::SievedClay, 7);
    screen(game, *sieve, Item::Sand, Item::SievedSand, 4);
    let pocket = CraftingStation::Player;
    for _ in 0..2 {
        craft(game, pocket, Item::WetPot);
        craft(game, pocket, Item::WetBrick);
    }
    assert!(aim(game, *table, false));
    let board = kitchen::Connection::from_fixture(game.world(), *table)
        .devices
        .into_iter()
        .find(|d| d.fixture == kitchen::Fixture::Board)
        .unwrap()
        .at;
    prepare_at(game, board, PrepRecipe::ShapeDinnerPlate, river);

    let grounds = nearby_patch(game, kiln.checked_offset([0, -1, 0]).unwrap(), 12, 3, 3);
    let wet = [
        (Item::WetPot, Item::DryPot),
        (Item::WetPot, Item::DryPot),
        (Item::WetBrick, Item::DryBrick),
        (Item::WetBrick, Item::DryBrick),
        (Item::WetBrick, Item::DryBrick),
        (Item::WetBrick, Item::DryBrick),
        (Item::WetDinnerPlate, Item::DryDinnerPlate),
    ];
    let blanks: Vec<_> = wet
        .into_iter()
        .enumerate()
        .map(|(i, (raw, dry))| {
            let at = grounds
                .checked_offset([(i % 3) as i32, 0, (i / 3) as i32])
                .unwrap();
            place(game, at, raw);
            (at, dry)
        })
        .collect();
    load_charcoal_pit(game, *pit, &land);
    assert!(aim(game, grounds, false));
    wait_at(game, river, "air-dried clay plate and pots", |g| {
        blanks
            .iter()
            .all(|&(at, item)| g.world().block(at) == item.block())
    });
    for (at, item) in blanks {
        assert!(aim(game, at, false));
        let hand = empty_hand(game);
        action(
            game,
            SurvivalAction::Mine(hand),
            "Block mined - move close to pick up",
        );
        collect(game, at, |stack| stack.item == item);
    }
    for (item, quantity) in [
        (Item::DryPot, 1),
        (Item::DryPot, 1),
        (Item::DryBrick, 4),
        (Item::DryDinnerPlate, 1),
    ] {
        fire_batch(game, *basic, *kiln, item, quantity, river);
    }
    assert!(aim(game, *advanced, false));
    craft(
        game,
        CraftingStation::AdvancedTable(*advanced),
        Item::KitchenStove,
    );
    craft(
        game,
        CraftingStation::AdvancedTable(*advanced),
        Item::KitchenBoilingPot,
    );
    let delta = std::array::from_fn(|axis| table.0[axis] - stove.0[axis]);
    let next = table.checked_offset(delta).unwrap();
    place(game, next, Item::KitchenStove);
    assert!(aim(game, next, false));
    use_item(game, Item::KitchenBoilingPot, "已装上厨房煮锅");
    assert_eq!(
        kitchen::Connection::from_fixture(game.world(), next).owner(),
        Some(*table)
    );
    assert_eq!(count(game, Item::CeramicPot), 1);
    assert_eq!(count(game, Item::DinnerPlate), 1);
    eprintln!(
        "natural second stew unit {next:?}, camp pot and fired plate at tick {}",
        game.tick()
    );
    board
}

fn collect_chicken(game: &mut Game, basic: BlockPosition, birds: &[u64]) -> BlockPosition {
    let land = nearby(game, basic);
    collect_materials(game, &land, 6, 1, 3);
    while count(game, Item::GrassCord) < 3 {
        craft(game, CraftingStation::Player, Item::GrassCord);
    }
    let bench = CraftingStation::Table(basic);
    assert!(aim(game, basic, false));
    craft(game, bench, Item::StoneAxe);
    make_wood_stock(game, &land, 19, 24);
    while count(game, Item::WoodFence) < 13 {
        assert!(aim(game, basic, false));
        craft(game, bench, Item::WoodFence);
    }
    for item in [Item::FenceGate, Item::ButcherRack] {
        assert!(aim(game, basic, false));
        craft(game, bench, item);
    }
    while count(game, Item::Seeds) < 2 {
        collect_seed(game, &land, CropKind::Wheat);
    }
    let first = animal(game, birds[0]);
    let corner = find_pen(game, first);
    let gate = build_pen(game, corner);
    let rack = gate.checked_offset([1, 0, -2]).unwrap();
    place(game, rack, Item::ButcherRack);
    for &id in &birds[..2] {
        tame_in_pen(game, id, gate, Item::Seeds);
        butcher(game, id, gate, rack);
    }
    assert_eq!(count(game, Item::RawChicken), 4);
    eprintln!(
        "raised and prepared two natural chickens in {gate:?}, tick {}",
        game.tick()
    );
    gate
}

fn harvest_produce(
    game: &mut Game,
    planted: [BlockPosition; 3],
    river: &[(BlockPosition, BlockState)],
) {
    for (at, item) in planted
        .into_iter()
        .zip([Item::Rice, Item::Ginger, Item::SpringOnion])
    {
        assert!(aim(game, at, false));
        let soil = at.checked_offset([0, -1, 0]).unwrap();
        for _ in 0..180 {
            if game.survival().unwrap().crop_growth_at(at) == Some(1.0) {
                break;
            }
            if item != Item::Rice
                && game
                    .world()
                    .block(soil)
                    .and_then(content::farmland_moisture)
                    .is_some_and(|moisture| moisture <= 2)
            {
                hand_water(game, river, soil);
            }
            keep_alive(game, river);
            advance(game, 100);
        }
        assert_eq!(
            game.survival().unwrap().crop_growth_at(at),
            Some(1.0),
            "{item:?} at {at:?}"
        );
        assert!(aim(game, at, false));
        let hand = empty_hand(game);
        let before = count(game, item);
        action(
            game,
            SurvivalAction::Mine(hand),
            "Block mined - move close to pick up",
        );
        collect(game, at, |stack| stack.item == item);
        if count(game, item) == before {
            collect_nearby_drop(game, at, item, before);
        }
        assert!(count(game, item) > before, "harvested natural {item:?}");
    }
    eprintln!(
        "harvested rice, ginger and spring onion from natural seed at tick {}",
        game.tick()
    );
}

fn prepare_cups(game: &mut Game, basic: BlockPosition) {
    let land = nearby(game, basic);
    if count(game, Item::StoneKnife) == 0 {
        collect_materials(game, &land, 2, 1, 1);
        craft(game, CraftingStation::Player, Item::GrassCord);
        assert!(aim(game, basic, false));
        craft(game, CraftingStation::Table(basic), Item::StoneKnife);
    }
    while count(game, Item::Cup) < 8 {
        let log = raw_log(game, &land);
        craft(game, CraftingStation::Player, log.peeled_log().unwrap());
        assert!(aim(game, basic, false));
        craft(game, CraftingStation::Table(basic), Item::Cup);
    }
}

fn heat_camp_pot(
    game: &mut Game,
    fire: BlockPosition,
    basic: BlockPosition,
    land: &[(BlockPosition, BlockState)],
) {
    ensure_drill(game, basic);
    let log = raw_log(game, land);
    assert!(aim(game, fire, false));
    use_item(game, log, "Campfire fuel added");
    if !game.world().block(fire).is_some_and(content::lit_campfire) {
        use_item(game, Item::Bark, "Campfire tinder added");
        use_item(game, Item::FireDrill, "Campfire lit");
    }
}

fn prepare_salt_and_water(world: &mut NaturalKitchen, river: &[(BlockPosition, BlockState)]) {
    let NaturalKitchen {
        game, basic, sieve, ..
    } = world;
    let fire = game
        .survival()
        .unwrap()
        .stone_age_progress()
        .unwrap()
        .first_hot_meal
        .unwrap();
    let land = nearby(game, *basic);
    prepare_cups(game, *basic);
    screen(game, *sieve, Item::SaltySand, Item::CoarseSalt, 1);
    heat_camp_pot(game, fire, *basic, &land);
    use_item(game, Item::CeramicPot, "Cooking pot mounted");
    refill_cup(game, river);
    assert!(aim(game, fire, false));
    use_item(game, Item::WaterCup, "Water poured into pot");
    use_item(game, Item::CoarseSalt, "Ingredient added to pot");
    // A faster kiln can move this outdoor batch into a rain shower.
    // Relight the existing pot once the weather clears, retaining its ingredients.
    wait_until(
        game,
        "refined salt",
        250,
        |g| {
            g.survival().unwrap().campfire(fire).unwrap().contents[5]
                .is_some_and(|stack| stack.item == Item::FineSalt)
        },
        |g| {
            keep_alive(g, river);
            if !g.world().block(fire).is_some_and(content::lit_campfire)
                && g.weather().kind == engine_core::WeatherKind::Clear
            {
                heat_camp_pot(g, fire, *basic, &land);
            }
        },
    );
    assert!(aim(game, fire, false));
    let hand = empty_hand(game);
    action(game, SurvivalAction::Load(hand), "已取出锅内成品");
    assert_eq!(count(game, Item::FineSalt), 1);
    for _ in 0..2 {
        if !game.world().block(fire).is_some_and(content::lit_campfire)
            || game
                .survival()
                .unwrap()
                .campfire(fire)
                .unwrap()
                .burn_seconds
                .unwrap_or(0)
                < 50
        {
            heat_camp_pot(game, fire, *basic, &land);
        }
        for _ in 0..4 {
            refill_cup(game, river);
            assert!(aim(game, fire, false));
            use_item(game, Item::WaterCup, "Water poured into pot");
        }
        wait_at(game, river, "boiled water", |g| {
            g.survival().unwrap().campfire(fire).unwrap().contents[2]
                .is_some_and(|water| water.item == Item::BoiledWaterCup && water.count == 4)
        });
        for _ in 0..4 {
            assert!(aim(game, fire, false));
            use_item(game, Item::Cup, "Cup filled from pot");
        }
    }
    assert!(count(game, Item::BoiledWaterCup) >= 5);
}

fn reserve_serving_materials(world: &mut NaturalKitchen) {
    let NaturalKitchen { game, table, .. } = world;
    assert!(aim(game, *table, false));
    for (item, area) in [
        (Item::Rice, Area::Staging),
        (Item::Ginger, Area::Staging),
        (Item::SpringOnion, Area::Staging),
        (Item::FineSalt, Area::Staging),
        (Item::DinnerPlate, Area::Staging),
    ] {
        assert!(count(game, item) > 0);
        while count(game, item) != 0 {
            let bag_slot = slot(game, item);
            chef::operation(game, *table, Cook::Put { bag_slot, area }, "");
        }
    }
}

fn provide_seasonings(world: &mut NaturalKitchen) {
    let NaturalKitchen {
        game,
        basic,
        advanced,
        table,
        ..
    } = world;
    let land = nearby(game, *basic);
    make_wood_stock(game, &land, 2, 2);
    assert!(aim(game, *advanced, false));
    craft(
        game,
        CraftingStation::AdvancedTable(*advanced),
        Item::KitchenSpiceRack,
    );
    let connection = kitchen::Connection::scan(game.world(), *table);
    let rack = connection
        .pantries
        .iter()
        .copied()
        .chain(std::iter::once(*table))
        .flat_map(|origin| {
            [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
                .into_iter()
                .filter_map(move |d| origin.checked_offset(d))
        })
        .find(|&at| {
            game.world()
                .block(at)
                .is_some_and(|state| state == AIR || content::is_plant(state))
                && at
                    .checked_offset([0, -1, 0])
                    .and_then(|floor| game.world().block(floor))
                    .is_some_and(content::is_solid)
        })
        .expect("flat surface beside actual kitchen");
    super::clear_vegetation(game, rack);
    place(game, rack, Item::KitchenSpiceRack);
    assert_eq!(
        kitchen::Connection::scan(game.world(), *table).spice_position(game.world()),
        Some(rack)
    );
    for item in [Item::Ginger, Item::SpringOnion, Item::FineSalt] {
        assert!(aim(game, *table, false));
        let slot = game
            .survival()
            .unwrap()
            .chef_staging_slots(game.world(), *table)
            .iter()
            .position(|stack| stack.is_some_and(|stack| stack.item == item))
            .unwrap();
        chef::operation(
            game,
            *table,
            Cook::Take {
                area: Area::Staging,
                slot,
            },
            "",
        );
        chef::fill_spice_rack(game, *table, item);
    }
}

fn plate_hainan(
    world: &mut NaturalKitchen,
    board: BlockPosition,
    river: &[(BlockPosition, BlockState)],
) {
    let NaturalKitchen {
        game,
        basic,
        table,
        stove,
        ..
    } = world;
    for _ in 0..3 {
        prepare_at(game, board, PrepRecipe::ChickenLeg, river);
    }
    let land = nearby(game, *basic);
    raw_log(game, &land);
    prepare_at(game, *stove, PrepRecipe::ChickenStock, river);
    assert_eq!(count(game, Item::ChickenLeg), 1);
    assert_eq!(count(game, Item::ChickenStock), 2);
    assert!(aim(game, *table, false));
    chef::train(game, *table, Technique::Heat);
    for (item, count_needed, area) in [
        (Item::ChickenLeg, 1, Area::Staging),
        (Item::ChickenStock, 2, Area::Staging),
        (Item::BoiledWaterCup, 2, Area::Staging),
    ] {
        for _ in 0..count_needed {
            let bag_slot = slot(game, item);
            chef::operation(game, *table, Cook::Put { bag_slot, area }, "");
        }
    }
    for _ in 0..2 {
        let log = raw_log(game, &land);
        assert!(aim(game, *table, false));
        let bag_slot = slot(game, log);
        chef::operation(
            game,
            *table,
            Cook::Put {
                bag_slot,
                area: Area::Staging,
            },
            "",
        );
    }
    chef::cook_order(
        game,
        *table,
        Recipe::HainanChickenRice,
        Mode::Challenge,
        [0, 40, 410, 540],
    );
    let serving = game
        .survival()
        .unwrap()
        .chef_room(*table)
        .unwrap()
        .served()
        .unwrap();
    assert_eq!(serving.item, Item::HainanChickenRice);
    assert_eq!(serving.kitchen_quality(), Some(Quality::Perfect));
    assert!(aim(game, *table, false));
    preserve_evidence(game, "CHEF_HAINAN_SERVED_WORLD");
    chef::operation(game, *table, Cook::Collect, "");
}

fn reach_hainan() -> (NaturalKitchen, BlockPosition) {
    let mut world = reach_connected_kitchen();
    store_spares(&mut world);
    let (planted, river) = seasonings_and_rice(&mut world.game, world.basic);
    let birds = discover_chickens(&mut world.game, world.basic);
    assert!(birds.len() >= 2);
    let board = make_second_stove(&mut world, &river);
    harvest_produce(&mut world.game, planted, &river);
    prepare_salt_and_water(&mut world, &river);
    reserve_serving_materials(&mut world);
    let gate = collect_chicken(&mut world.game, world.basic, &birds);
    provide_seasonings(&mut world);
    plate_hainan(&mut world, board, &river);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&world.game).unwrap();
    let game = store.load().unwrap().unwrap();
    let record = game
        .survival()
        .unwrap()
        .chef_progress()
        .dish(Recipe::HainanChickenRice);
    assert_eq!(count(&game, Item::HainanChickenRice), 1);
    assert_eq!(record.cooked, 1);
    assert!(record.first_perfect);
    eprintln!(
        "hainan plated naturally at tick {} with record {record:?}",
        game.tick()
    );
    world.game = game;
    (world, gate)
}

#[test]
fn natural_hainan_plates_from_its_own_world_and_kitchen() {
    preserve_evidence(&reach_hainan().0.game, "CHEF_HAINAN_WORLD");
}
