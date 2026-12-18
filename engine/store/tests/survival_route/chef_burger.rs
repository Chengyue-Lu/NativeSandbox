use super::*;

fn recover(
    game: &mut Game,
    reference: BlockPosition,
    item: Item,
    crop: Option<CropKind>,
) -> BlockPosition {
    let store = (-12..=12)
        .find_map(|dx| {
            (-12..=12).find_map(|dz| {
                let at = reference.checked_offset([dx, 0, dz]).unwrap();
                if game.world().block(at) != Some(content::WOODEN_BOX) {
                    return None;
                }
                game.survival()
                    .unwrap()
                    .output_bin(at)?
                    .slots()
                    .iter()
                    .position(|stack| {
                        stack.is_some_and(|stack| {
                            stack.item == item
                                && crop.is_none_or(|crop| {
                                    stack.seed_line().is_some_and(|line| line.crop == crop)
                                })
                        })
                    })
                    .map(|slot| (at, slot))
            })
        })
        .unwrap_or_else(|| panic!("{item:?} was stored earlier"));
    let (at, index) = store;
    let old = count(game, item);
    assert!(aim(game, at, false));
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(at))]
        )
        .outcomes,
        [Outcome::ChestOpened(at)]
    );
    action(
        game,
        SurvivalAction::Inventory {
            station: CraftingStation::WoodenBox(at),
            action: SlotAction::Quick(InventorySlot::Container(index)),
        },
        "",
    );
    action(game, SurvivalAction::CloseChest(at), "");
    assert!(count(game, item) > old);
    at
}

// The four heat-resistant bricks are one typed stone-mold batch.
fn bake_ordinary_bricks_and_a_pan_blank(
    world: &mut NaturalKitchen,
    river: &[(BlockPosition, BlockState)],
) {
    let NaturalKitchen {
        game,
        basic,
        advanced,
        sieve,
        kiln,
        pit,
        ..
    } = world;
    let land = nearby(game, *basic);
    let dry_ground = nearby_patch(game, *advanced, 9, 2, 2);
    let [x, y, z] = dry_ground.0.map(|n| n as f32);
    let resting_pose = [x + 0.5, y, z + 0.5];
    let mut clay: Vec<_> = [
        BlockPosition([145, 21, -72]),
        BlockPosition([205, 21, -118]),
        BlockPosition([27, 21, 18]),
    ]
    .into_iter()
    .flat_map(|bank| nearby(game, bank))
    .filter(|&(_, state)| state == content::CLAY)
    .collect();
    clay.sort_by_key(|(at, _)| std::cmp::Reverse(at.0[1]));
    for n in 1..=7 {
        get_material(game, &clay, |s| s == content::CLAY, Item::Clay, n);
        game.review_pose(resting_pose, 0.0, 0.0).unwrap();
        advance(game, 80);
        assert!(
            game.survival().unwrap().is_alive(),
            "surfaced after clay yield {n}"
        );
    }
    eprintln!(
        "gathered clay for the grill and oven at tick {}",
        game.tick()
    );
    get_material(game, river, |s| s == content::SAND, Item::Sand, 6);
    screen(game, *sieve, Item::Clay, Item::SievedClay, 7);
    screen(game, *sieve, Item::Sand, Item::SievedSand, 6);

    let pocket = CraftingStation::Player;
    for _ in 0..5 {
        craft(game, pocket, Item::WetBrick);
    }
    craft(game, pocket, Item::WetPot);
    let ground = nearby_patch(game, kiln.checked_offset([0, -1, 0]).unwrap(), 16, 4, 3);
    let drying: Vec<_> = (0..11)
        .map(|i| {
            let cell = ground.checked_offset([i % 4, 0, i / 4]).unwrap();
            let (wet, dry) = if i < 10 {
                (Item::WetBrick, Item::DryBrick)
            } else {
                (Item::WetPot, Item::DryPot)
            };
            place(game, cell, wet);
            (cell, dry)
        })
        .collect();
    if count(game, Item::Charcoal) < 4 {
        ensure_drill(game, *basic);
        get_material(
            game,
            &land,
            |s| matches!(s, content::DIRT | content::GRASS),
            Item::Dirt,
            1,
        );
        load_charcoal_pit_with(game, *pit, &land, |g| {
            let crops = vegetable_habitats(g, *basic);
            provision_while_brewing(g, river, &crops);
        });
    }
    wait_for_sushi(
        game,
        river,
        "ten ordinary bricks and one pot to air dry",
        |g| {
            drying
                .iter()
                .all(|&(cell, dry)| g.world().block(cell) == dry.block())
        },
    );
    for (cell, item) in drying {
        let at = mine(game, &[(cell, item.block().unwrap())], |_| true, None);
        collect(game, at, |stack| stack.item == item);
    }
    for (item, count) in [
        (Item::DryBrick, 4),
        (Item::DryBrick, 4),
        (Item::DryBrick, 2),
        (Item::DryPot, 1),
    ] {
        fire_batch(game, *basic, *kiln, item, count, river);
        eprintln!(
            "fired {count} {item:?}; cook health {} at tick {}",
            game.survival().unwrap().health(),
            game.tick()
        );
    }
}

fn store_in_camp_boxes(game: &mut Game, origin: BlockPosition, items: &[Item]) {
    for &item in items {
        if count(game, item) == 0 {
            continue;
        }
        let chest = (-12..=12)
            .flat_map(|dx| (-12..=12).filter_map(move |dz| origin.checked_offset([dx, 0, dz])))
            .filter(|&at| game.world().block(at) == Some(content::WOODEN_BOX))
            .max_by_key(|&at| {
                game.survival()
                    .unwrap()
                    .output_bin(at)
                    .map_or(0, |bin| bin.slots().iter().filter(|s| s.is_none()).count())
            })
            .expect("camp storage for construction supplies");
        store_items(game, chest, &[item]);
    }
}

fn make_refractory_batch(world: &mut NaturalKitchen, river: &[(BlockPosition, BlockState)]) {
    let NaturalKitchen {
        game,
        basic,
        advanced,
        sieve,
        kiln,
        pit,
        ..
    } = world;
    let land = nearby(game, *basic);
    let raw_material = vegetable_habitats(game, *basic);
    let meadow = nearby(game, BlockPosition([56, 45, 104]));
    collect_materials(game, &meadow, 4, 4, 0);
    collect_materials(game, river, 0, 0, 2);
    while count(game, Item::GrassCord) < 2 {
        craft(game, CraftingStation::Player, Item::GrassCord);
    }
    let basic_station = CraftingStation::Table(*basic);
    assert!(aim(game, *basic, false));
    craft(game, basic_station, Item::StoneChisel);
    let tools_box = recover(game, *advanced, Item::StonePick, None);
    // Keep an inventory slot for the mined stone. Return the pick before taking
    // the hammer so we can collect the clay and sift it without dropping tools.
    gather_stone(game, &raw_material, 1);
    store_items(game, tools_box, &[Item::StonePick]);
    assert!(aim(game, *basic, false));
    craft(game, basic_station, Item::BrickMold);
    store_items(game, tools_box, &[Item::StoneChisel]);
    get_material(game, river, |s| s == content::CLAY, Item::Clay, 2);
    screen(game, *sieve, Item::Clay, Item::SievedClay, 2);
    recover(game, *advanced, Item::StoneHammer, None);
    let advanced_station = CraftingStation::AdvancedTable(*advanced);
    assert!(aim(game, *advanced, false));
    craft(game, advanced_station, Item::CrushedCeramic);
    refill_cup(game, river);
    assert!(aim(game, *advanced, false));
    craft_matching(game, advanced_station, Item::BrickMud, |entry| {
        entry.uses(Item::CrushedCeramic)
    });
    let mold = nearby_patch(game, *advanced, 12, 1, 1);
    place(game, mold, Item::BrickMold);
    for index in 0..4 {
        assert!(aim(game, mold, false));
        use_item(
            game,
            Item::BrickMud,
            if index == 3 {
                "石模已装满，可避雨晾干或烘干"
            } else {
                "一腔砖泥已填"
            },
        );
    }
    assert!(game.survival().unwrap().mold_batch(mold).is_some());
    if count(game, Item::Charcoal) == 0 {
        ensure_drill(game, *basic);
        let crops = vegetable_habitats(game, *basic);
        get_material(
            game,
            &land,
            |s| matches!(s, content::DIRT | content::GRASS),
            Item::Dirt,
            1,
        );
        load_charcoal_pit_with(game, *pit, &land, |g| {
            provision_while_brewing(g, river, &crops)
        });
    }
    wait_for_sushi(game, river, "the refractory brick mold to dry", |g| {
        g.survival()
            .unwrap()
            .mold_batch(mold)
            .is_some_and(|batch| batch.dry())
    });
    store_items(game, tools_box, &[Item::StoneHammer, Item::Sand]);
    assert!(aim(game, mold, false));
    let hand = empty_hand(game);
    action(game, SurvivalAction::Load(hand), "已脱模，空模留在原位");
    fire_batch(game, *basic, *kiln, Item::DryBrick, 4, river);
    assert_eq!(count(game, Item::RefractoryBrick), 4);
}

struct BurgerKitchen {
    board: BlockPosition,
    rolling: BlockPosition,
    bowl: BlockPosition,
    oven: BlockPosition,
}

fn install_burger_kitchen(world: &mut NaturalKitchen) -> BurgerKitchen {
    let NaturalKitchen {
        game,
        basic,
        advanced,
        table,
        kiln,
        ..
    } = world;
    let land = nearby(game, *basic);
    // Put leftover building supplies in the camp's real boxes. Several new
    // appliances must fit in the bag before we extend the counter.
    store_in_camp_boxes(
        game,
        *advanced,
        &[
            Item::SievedClay,
            Item::SievedSand,
            Item::Clay,
            Item::Sand,
            Item::Dirt,
            Item::Stone,
            Item::Pebble,
            Item::T0Leaf,
            Item::TreeCutting,
            Item::LongStraw,
            Item::Bark,
            Item::Rice,
        ],
    );
    // Make room before mining the old kiln lining too. Seasonal byproducts
    // can fill the last slot before we collect the adobe.
    assert!(
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .any(Option::is_none)
    );
    let shell = BlockPosition([kiln.0[0] + 1, kiln.0[1] + 1, kiln.0[2]]);
    let at = mine(game, &[(shell, content::FIRED_ADOBE)], |_| true, None);
    collect(game, at, |stack| stack.item == Item::FiredAdobe);
    assert_eq!(count(game, Item::FiredAdobe), 1);
    place(game, shell, Item::FiredBrick);

    make_wood_stock(game, &land, 10, 6);
    let meadow = nearby(game, BlockPosition([56, 45, 104]));
    collect_materials(game, &meadow, 10, 0, 0);
    while count(game, Item::GrassCord) < 5 {
        craft(game, CraftingStation::Player, Item::GrassCord);
    }
    let actual_oak = mine(
        game,
        &land,
        |state| content::log_item(state) == Some(Item::Log),
        Some(Item::StoneAxe),
    );
    collect(game, actual_oak, |stack| stack.item == Item::Log);
    craft(game, CraftingStation::Player, Item::StrippedLog);
    let advanced_station = CraftingStation::AdvancedTable(*advanced);
    for item in [
        Item::KitchenStove,
        Item::KitchenOven,
        Item::KitchenFryingPan,
        Item::KitchenRollingBoard,
        Item::KitchenMixingBowl,
    ] {
        assert!(aim(game, *advanced, false));
        craft(game, advanced_station, item);
    }
    for _ in 0..2 {
        assert!(aim(game, *advanced, false));
        craft(game, advanced_station, Item::KitchenCounter);
    }
    assert!(aim(game, *table, false));
    let connection = kitchen::Connection::from_fixture(game.world(), *table);
    let mut frontier = std::collections::VecDeque::from([*table]);
    frontier.extend(
        connection
            .devices
            .iter()
            .map(|device| device.at)
            .filter(|at| at.0[1] == table.0[1]),
    );
    frontier.extend(
        connection
            .pantries
            .iter()
            .copied()
            .filter(|at| at.0[1] == table.0[1]),
    );
    let mut visited: std::collections::BTreeSet<_> = frontier.iter().copied().collect();
    // Leave the approach to the spice rack free when extending the counter.
    let rack = connection.spice_position(game.world()).unwrap();
    let (_, facing) = kitchen::Fixture::decode(game.world().block(rack).unwrap()).unwrap();
    visited.insert(rack.checked_offset(facing.front()).unwrap());
    let mut extension = Vec::new();
    while let Some(origin) = frontier.pop_front() {
        for direction in [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]] {
            let at = origin.checked_offset(direction).unwrap();
            let floor = at.checked_offset([0, -1, 0]).unwrap();
            let top = at.checked_offset([0, 1, 0]).unwrap();
            if visited.insert(at)
                && game.world().block(floor).is_some_and(|state| {
                    content::is_solid(state) && content::vertical_bounds(state)[1] == 1.0
                })
                && game
                    .world()
                    .block(at)
                    .is_some_and(|state| state == engine_core::AIR || content::is_plant(state))
                && game.world().block(top) == Some(engine_core::AIR)
                && aim(game, floor, true)
            {
                extension.push(at);
                frontier.push_back(at);
            }
            if extension.len() == 4 {
                break;
            }
        }
        if extension.len() == 4 {
            break;
        }
    }
    let [first, second, grill, oven] = <[BlockPosition; 4]>::try_from(extension)
        .expect("reachable floor beside the original kitchen");
    let rolling = first.checked_offset([0, 1, 0]).unwrap();
    let bowl = second.checked_offset([0, 1, 0]).unwrap();
    for (at, item) in [
        (first, Item::KitchenCounter),
        (second, Item::KitchenCounter),
        (rolling, Item::KitchenRollingBoard),
        (bowl, Item::KitchenMixingBowl),
        (grill, Item::KitchenStove),
        (oven, Item::KitchenOven),
    ] {
        place(game, at, item);
        assert_eq!(
            kitchen::Connection::from_fixture(game.world(), at).owner(),
            Some(*table)
        );
    }
    assert!(aim(game, grill, false));
    use_item(game, Item::KitchenFryingPan, "已安装煎烤附件");
    let board = kitchen::Connection::from_fixture(game.world(), *table)
        .devices
        .into_iter()
        .find(|device| device.fixture == kitchen::Fixture::Board)
        .unwrap()
        .at;
    BurgerKitchen {
        board,
        rolling,
        bowl,
        oven,
    }
}

fn make_fresh_bread(
    world: &mut NaturalKitchen,
    mill: BlockPosition,
    soil: BlockPosition,
    river: &[(BlockPosition, BlockState)],
    oven: BlockPosition,
) {
    let NaturalKitchen {
        game,
        advanced,
        table,
        basic,
        ..
    } = world;
    assert!(aim(game, *advanced, false));
    recover(game, *advanced, Item::Seeds, Some(CropKind::Wheat));
    recover(game, *advanced, Item::FlourScreen, None);
    assert!(aim(game, soil, true));
    assert!(game.world().block(soil).is_some_and(content::is_farmland));
    let seed = crate::chef_opening::seed_slot(game, CropKind::Wheat).unwrap();
    action(game, SurvivalAction::Sow(seed), "Seeds planted");
    let wheat = soil.checked_offset([0, 1, 0]).unwrap();
    let food = vegetable_habitats(game, *basic);
    for _ in 0..180 {
        if game.world().block(wheat) == Some(content::RIPE_CROP) {
            break;
        }
        if game
            .world()
            .block(soil)
            .and_then(content::farmland_moisture)
            .is_some_and(|moisture| moisture <= 2)
        {
            hand_water(game, river, soil);
        }
        assert!(aim(game, *advanced, false));
        provision_while_brewing(game, river, &food);
        advance(game, 100);
    }
    let at = mine(game, &[(wheat, content::RIPE_CROP)], |_| true, None);
    collect(game, at, |stack| stack.item == Item::Wheat);
    assert!(aim(game, mill, false));
    craft(game, CraftingStation::WaterMill(mill), Item::CoarseFlour);
    craft(game, CraftingStation::WaterMill(mill), Item::FineFlour);

    refill_cup(game, river);
    assert!(aim(game, *table, false));
    craft(game, CraftingStation::Kitchen(*table), Item::WheatDough);
    let land = nearby(game, *basic);
    super::super::super::raw_log(game, &land);
    super::super::super::prepare_at(game, oven, PrepRecipe::Bread, river);
    assert_eq!(count(game, Item::Bread), 1);
}

fn fresh_beef(
    world: &mut NaturalKitchen,
    kitchen: &BurgerKitchen,
    river: &[(BlockPosition, BlockState)],
) {
    let NaturalKitchen {
        game,
        basic,
        advanced,
        sieve,
        ..
    } = world;
    assert!(aim(game, *advanced, false));
    recover(game, *advanced, Item::ButcherKnife, None);
    let land = nearby(game, *basic);
    collect_materials(game, &land, 3, 0, 0);
    if count(game, Item::GrassCord) == 0 {
        craft(game, CraftingStation::Player, Item::GrassCord);
    }
    let gate = sieve.checked_offset([1, 0, 2]).unwrap();
    let rack = gate.checked_offset([1, 0, -2]).unwrap();
    assert!(aim(game, gate, false));
    let cow = game
        .survival()
        .unwrap()
        .animals()
        .iter()
        .filter(|animal| animal.kind == AnimalKind::Cow && !animal.domesticated)
        .min_by_key(|animal| {
            animal
                .position
                .0
                .into_iter()
                .zip(gate.0)
                .map(|(x, y)| x.abs_diff(y))
                .sum::<u32>()
        })
        .expect("one of the remaining cows from the opening herd")
        .id;
    tame_in_pen(game, cow, gate, Item::GrassFiber);
    // Use the animal's visible position, not just pen ownership. A crossing
    // or a nudge can leave the body behind the fence for several seconds.
    let [x, y, z] = gate.0.map(|v| v as f32);
    let outside = [-1.45, -0.7, -2.5].into_iter().any(|dz| {
        game.review_pose([x + 0.5, y, z + dz], std::f32::consts::PI, 0.0)
            .is_ok()
    });
    assert!(outside);
    for _ in 0..60 {
        advance(game, 10);
        let animal = game
            .survival()
            .unwrap()
            .animals()
            .iter()
            .find(|a| a.id == cow)
            .unwrap();
        let center = animal.center_at(game.tick());
        let [cx, _, cz] = center;
        if (x + 0.1..x + 1.9).contains(&cx)
            && (z + 1.1..z + 3.9).contains(&cz)
            && animal.center_at(game.tick() + 1) == center
        {
            break;
        }
    }
    assert!(
        game.survival()
            .unwrap()
            .animals()
            .iter()
            .any(|a| a.id == cow && a.pen() == Some(gate) && a.domesticated)
    );
    crate::chef_opening::husbandry::butcher(game, cow, gate, rack);
    assert!(count(game, Item::Beef) > 0);
    assert!(aim(game, *advanced, false));
    store_in_camp_boxes(
        game,
        *advanced,
        &[
            Item::RawBeefSteak,
            Item::Leather,
            Item::RawAnimalFat,
            Item::ButcherKnife,
        ],
    );
    super::super::super::prepare_at(game, kitchen.board, PrepRecipe::BeefMince, river);
    super::super::super::prepare_at(game, kitchen.rolling, PrepRecipe::BeefPatty, river);
}

fn burger_sauce(
    world: &mut NaturalKitchen,
    fixtures: &BurgerKitchen,
    river: &[(BlockPosition, BlockState)],
) {
    sushi_seasonings(world, river);
    let NaturalKitchen {
        game, basic, stove, ..
    } = world;
    let land = nearby(game, *basic);
    for target in 1..=2 {
        let tomatoes = scout_crop(game, *basic, content::WILD_TOMATO);
        get_material(
            game,
            &tomatoes,
            |s| s == content::WILD_TOMATO,
            Item::Tomato,
            target,
        );
    }
    super::super::super::raw_log(game, &land);
    super::super::super::prepare_at(game, *stove, PrepRecipe::TomatoSauce, river);
    // The sushi used only one portion of the vinegar. Its remaining portions
    // are now in the physical rack, not in the player's inventory.
    if count(game, Item::LightRiceVinegar) == 0 {
        chef::take_spice(game, world.table, Item::LightRiceVinegar);
    }
    super::super::super::prepare_at(game, fixtures.bowl, PrepRecipe::BurgerSauce, river);
    assert_eq!(count(game, Item::BurgerSauce), 3);
}

pub(in super::super) fn complete_burger(
    world: &mut NaturalKitchen,
    mill: BlockPosition,
    wheat_ground: BlockPosition,
    river: &[(BlockPosition, BlockState)],
) {
    {
        let NaturalKitchen {
            game,
            basic,
            advanced,
            ..
        } = world;
        let food = slot(game, Item::SushiPlatter);
        action(game, SurvivalAction::Eat(food), "吃了名菜");
        let water = slot(game, Item::BoiledWaterCup);
        action(game, SurvivalAction::Eat(water), "Boiled water drunk");
        let dry_ground = nearby_patch(game, *advanced, 9, 2, 2);
        let [x, y, z] = dry_ground.0.map(|n| n as f32);
        game.review_pose([x + 0.5, y, z + 0.5], 0.0, 0.0).unwrap();
        advance(game, 600);
        assert!(
            game.survival().unwrap().is_alive(),
            "recovered on dry footing before burger preparations"
        );
        eprintln!(
            "starting burger preparations at tick {} with {} health",
            game.tick(),
            game.survival().unwrap().health()
        );
        let land = nearby(game, *basic);
        collect_materials(game, &land, 4, 2, 6);
        eprintln!("gathered supplies for replacement stone axes");
        while count(game, Item::GrassCord) < 2 {
            craft(game, CraftingStation::Player, Item::GrassCord);
        }
        for _ in 0..2 {
            assert!(aim(game, *basic, false));
            craft(game, CraftingStation::Table(*basic), Item::StoneAxe);
        }
        make_wood_stock(game, &land, 4, 0);
        craft(game, CraftingStation::Player, Item::WoodenBox);
        let box_at = nearby_patch(game, *advanced, 12, 1, 1);
        place(game, box_at, Item::WoodenBox);
        store_items(
            game,
            box_at,
            &[
                Item::StoneFishingSpear,
                Item::WoodSlab,
                Item::Seeds,
                Item::Rice,
                Item::TreeCutting,
            ],
        );
    }
    eprintln!(
        "prepared the burger worksite stores at tick {}",
        world.game.tick()
    );
    bake_ordinary_bricks_and_a_pan_blank(world, river);
    if world.game.survival().unwrap().food() < 18.0 {
        assert!(aim(&mut world.game, world.advanced, false));
        recover(&mut world.game, world.advanced, Item::Rice, None);
    }
    for _ in 0..3 {
        if world.game.survival().unwrap().food() >= 18.0 {
            break;
        }
        cook_rice_in_camp(world, river);
        let cooked = slot(&world.game, Item::CookedRice);
        action(&mut world.game, SurvivalAction::Eat(cooked), "吃了白饭");
    }
    let ground = nearby_patch(&mut world.game, world.advanced, 9, 2, 2);
    let [x, y, z] = ground.0.map(|n| n as f32);
    world
        .game
        .review_pose([x + 0.5, y, z + 0.5], 0.0, 0.0)
        .unwrap();
    advance(&mut world.game, 1200);
    eprintln!(
        "rested after the kiln batches with {} health",
        world.game.survival().unwrap().health()
    );
    store_in_camp_boxes(
        &mut world.game,
        world.advanced,
        &[
            Item::TreeCutting,
            Item::T0Leaf,
            Item::Seeds,
            Item::LongStraw,
            Item::Rice,
            Item::Dirt,
            Item::Sand,
            Item::SievedSand,
        ],
    );
    make_refractory_batch(world, river);
    let fixtures = install_burger_kitchen(world);
    eprintln!(
        "natural oven and frying pan connected at tick {}",
        world.game.tick()
    );
    super::super::super::preserve_evidence(&world.game, "CHEF_BURGER_KITCHEN_WORLD");
    make_fresh_bread(world, mill, wheat_ground, river, fixtures.oven);
    eprintln!(
        "baked bread from the second farmed wheat harvest at tick {}",
        world.game.tick()
    );
    {
        let NaturalKitchen {
            game,
            basic,
            advanced,
            ..
        } = world;
        let land = nearby(game, *basic);
        make_wood_stock(game, &land, 4, 0);
        craft(game, CraftingStation::Player, Item::WoodenBox);
        let tools = nearby_patch(game, *advanced, 12, 1, 1);
        place(game, tools, Item::WoodenBox);
        store_items(game, tools, &[Item::Cup, Item::FlourScreen]);
        recover(game, *advanced, Item::Cup, None);
    }
    burger_sauce(world, &fixtures, river);
    // Sauce now uses one measure rather than deleting a whole salt or
    // sugar stack. Put the remainder on the real rack before foraging.
    for item in [Item::FineSalt, Item::RawSugar] {
        if count(&world.game, item) > 0 {
            assert!(aim(&mut world.game, world.table, false));
            chef::fill_spice_rack(&mut world.game, world.table, item);
        }
    }
    eprintln!(
        "prepared fresh tomato and rice-vinegar sauce at tick {}",
        world.game.tick()
    );
    // Free a hand and room for the carcass drops before going to the pen.
    store_in_camp_boxes(
        &mut world.game,
        world.advanced,
        &[
            Item::WheatBran,
            Item::LongStraw,
            Item::FiredBrick,
            Item::RefractoryBrick,
            Item::Bark,
        ],
    );
    fresh_beef(world, &fixtures, river);

    let NaturalKitchen {
        game, basic, table, ..
    } = world;
    let cabbages = scout_crop(game, *basic, content::WILD_CABBAGE);
    get_material(
        game,
        &cabbages,
        |s| s == content::WILD_CABBAGE,
        Item::Cabbage,
        1,
    );
    assert!(aim(game, *table, false));
    chef::train(game, *table, Technique::Turning);
    action(
        game,
        SurvivalAction::ChefBookChoice(kitchen::CookbookRequest {
            recipe: Recipe::Burger,
            portions: 1,
            use_prepared: false,
        }),
        "菜谱已送到厨台",
    );
    let land = nearby(game, *basic);
    for (item, area) in [
        (Item::BeefPatty, Area::Staging),
        (Item::Cabbage, Area::Staging),
        (Item::Bread, Area::Staging),
        (Item::BurgerSauce, Area::Seasoning),
        (Item::DinnerPlate, Area::Staging),
    ] {
        if area == Area::Seasoning {
            chef::fill_spice_rack(game, *table, item);
            continue;
        }
        assert!(aim(game, *table, false));
        let bag_slot = slot(game, item);
        chef::operation(game, *table, Cook::Put { bag_slot, area }, "");
    }
    for _ in 0..2 {
        let log = super::super::super::raw_log(game, &land);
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
        Recipe::Burger,
        Mode::Challenge,
        [0, 80, 420, 735],
    );
    let result = game
        .survival()
        .unwrap()
        .chef_room(*table)
        .unwrap()
        .served()
        .unwrap();
    assert_eq!(result.item, Item::Burger);
    assert_eq!(result.kitchen_quality(), Some(Quality::Perfect));
    assert!(aim(game, *table, false));
    super::super::super::preserve_evidence(game, "CHEF_BURGER_SERVED_WORLD");
    chef::operation(game, *table, Cook::Collect, "");
    let record = game
        .survival()
        .unwrap()
        .chef_progress()
        .dish(Recipe::Burger);
    assert_eq!(record.cooked, 1);
    assert!(record.first_perfect);
    eprintln!(
        "burger plated naturally at tick {} with record {record:?}",
        game.tick()
    );
}

// Reuse the beef, seasoning rack, cooking equipment and rice wine that
// remain after making a burger. No additional items enter this world.
pub(in super::super) fn next_supper(
    world: &mut NaturalKitchen,
    river: &[(BlockPosition, BlockState)],
) {
    let NaturalKitchen {
        game,
        table,
        basic,
        advanced,
        ..
    } = world;
    assert!(aim(game, *table, false));
    recover(game, *advanced, Item::RiceWine, None);
    let land = nearby(game, *basic);
    make_wood_stock(game, &land, 4, 0);
    craft(game, CraftingStation::Player, Item::WoodenBox);
    let chest = nearby_patch(game, *advanced, 14, 1, 1);
    place(game, chest, Item::WoodenBox);
    store_items(
        game,
        chest,
        &[
            Item::Seeds,
            Item::WheatBran,
            Item::LongStraw,
            Item::Wheat,
            Item::RefractoryBrick,
            Item::FiredBrick,
        ],
    );
    assert!(aim(game, *table, false));
    chef::fill_spice_rack(game, *table, Item::RiceWine);
    super::super::boil_four_cups(world, river);
    let NaturalKitchen {
        game,
        table,
        basic,
        stove,
        ..
    } = world;
    let board = game
        .survival()
        .unwrap()
        .chef_connection(game.world(), *table)
        .devices
        .iter()
        .find(|d| d.fixture == kitchen::Fixture::Board)
        .unwrap()
        .at;
    for (crop, target) in [
        (CropKind::Tomato, 1),
        (CropKind::Tomato, 2),
        (CropKind::Onion, 1),
    ] {
        let wild = crop.blocks()[0];
        let places = scout_crop(game, *basic, wild);
        get_material(game, &places, |s| s == wild, crop.produce(), target);
    }
    super::super::super::prepare_at(game, board, PrepRecipe::BeefBrisket, river);
    super::super::super::prepare_at(game, *stove, PrepRecipe::BeefStock, river);
    if game.survival().unwrap().chef_preparation(*stove).is_some() {
        action(
            game,
            SurvivalAction::ChefPrep {
                at: *stove,
                action: PrepAction::Collect(64),
            },
            "领取备料",
        );
    }
    let recipe = Recipe::TomatoBeefBrisket;
    assert!(aim(game, *table, false));
    let mut to_stage = vec![
        Item::BeefBrisket,
        Item::Tomato,
        Item::Tomato,
        Item::Onion,
        Item::BeefStock,
        Item::BeefStock,
        Item::Bowl,
    ];
    let n = game
        .survival()
        .unwrap()
        .chef_cold_sites(game.world(), *table, recipe)
        .unwrap();
    for _ in 0..n {
        let land = nearby(game, *basic);
        to_stage.push(super::super::super::raw_log(game, &land));
    }
    assert!(aim(game, *table, false));
    for item in to_stage {
        let bag_slot = slot(game, item);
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
    action(
        game,
        SurvivalAction::ChefBookChoice(kitchen::CookbookRequest {
            recipe,
            portions: 1,
            use_prepared: false,
        }),
        "菜谱已送到厨台",
    );
    super::super::super::preserve_evidence(game, "CHEF_BRISKET_READY_WORLD");
    chef::cook_order(game, *table, recipe, Mode::Challenge, [0; 4]);
    chef::operation(game, *table, Cook::Collect, "");
    assert_eq!(count(game, Item::TomatoBeefBrisket), 1);
    assert!(
        game.survival()
            .unwrap()
            .chef_progress()
            .dish(recipe)
            .first_perfect
    );
    super::super::super::preserve_evidence(game, "CHEF_BRISKET_WORLD");
}
