use super::super::load_charcoal_pit_with;
use super::{
    NaturalKitchen, aim, collect, collect_materials, collect_nearby_drop, craft, keep_alive,
    make_wood_stock, mine, nearby, nearby_patch, place, reach_hainan, refill_cup,
    vegetable_habitats,
};
use super::{
    chef, ensure_drill, fire_batch, get_material, heat_camp_pot, prepare_cups, screen, sow_rice,
};
use super::{hand_water, use_item, wait_at};
use crate::chef_opening::husbandry::clear_vegetation;
use crate::chef_opening::{craft_matching, look_at};
use crate::{action, advance, count, slot};
use engine_core::{
    Action, BlockPosition, BlockState, CraftingStation, Game, InventorySlot, Motion, Outcome,
    SlotAction, SurvivalAction,
    content::{self, Item},
    guide::Role,
    kitchen::{self, Action as Cook, Area, PrepAction, PrepRecipe},
};
use engine_core::{
    CropKind,
    research::{Observation, Project, Status},
};

fn gather_stone(game: &mut Game, hills: &[(BlockPosition, BlockState)], wanted: u16) {
    while count(game, Item::Stone) < wanted {
        let before = count(game, Item::Stone);
        let at = mine(
            game,
            hills,
            |state| matches!(state, content::STONE | content::ANDESITE | content::TUFF),
            Some(Item::StonePick),
        );
        collect(game, at, |stack| stack.item == Item::Stone);
        if count(game, Item::Stone) == before {
            collect_nearby_drop(game, at, Item::Stone, before);
        }
        assert!(count(game, Item::Stone) > before);
    }
}

fn store_finished_hainan_goods(world: &mut NaturalKitchen) -> BlockPosition {
    let NaturalKitchen {
        game,
        basic,
        advanced,
        ..
    } = world;
    let land = nearby(game, *basic);
    let surplus = [
        Item::HainanChickenRice,
        Item::RawChicken,
        Item::ChickenStock,
        Item::LongStraw,
        Item::TreeCutting,
        Item::Sand,
        Item::StarAnise,
        Item::ButcherKnife,
        Item::WoodFence,
        Item::WhiteMushroom,
        Item::Ginger,
        Item::SpringOnion,
        Item::CottonBoll,
        Item::LeatherStrip,
        Item::T0Leaf,
        Item::Wool,
    ];
    let mut pantry = None;
    for group in surplus.chunks(5) {
        if group.iter().all(|&item| count(game, item) == 0) {
            continue;
        }
        make_wood_stock(game, &land, 4, 0);
        craft(game, CraftingStation::Player, Item::WoodenBox);
        let chest = nearby_patch(game, *advanced, 7, 1, 1);
        place(game, chest, Item::WoodenBox);
        store_items(game, chest, group);
        pantry = Some(chest);
    }
    pantry.expect("a placed pantry for surplus")
}

fn store_items(game: &mut Game, chest: BlockPosition, items: &[Item]) {
    assert!(aim(game, chest, false));
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(chest))]
        )
        .outcomes,
        [Outcome::ChestOpened(chest)]
    );
    for &item in items {
        while count(game, item) != 0 {
            let before = count(game, item);
            let bag_slot = slot(game, item);
            action(
                game,
                SurvivalAction::Inventory {
                    station: CraftingStation::WoodenBox(chest),
                    action: SlotAction::Quick(InventorySlot::Bag(bag_slot)),
                },
                "",
            );
            assert!(count(game, item) < before, "stored {item:?}");
        }
    }
    action(game, SurvivalAction::CloseChest(chest), "");
}

fn prepare_research_and_cookbook(
    world: &mut NaturalKitchen,
    river: &[(BlockPosition, BlockState)],
) -> BlockPosition {
    let NaturalKitchen {
        game,
        basic,
        advanced,
        ..
    } = world;
    let land = nearby(game, *basic);
    let habitats = vegetable_habitats(game, *basic);
    collect_materials(game, &land, 8, 6, 3);
    while count(game, Item::GrassCord) < 4 {
        craft(game, CraftingStation::Player, Item::GrassCord);
    }

    assert!(aim(game, *basic, false));
    craft_matching(
        game,
        CraftingStation::Table(*basic),
        Item::StonePick,
        |rule| {
            rule.parts
                .iter()
                .any(|part| part.role == Role::Input && part.items.contains(&Item::Pebble))
        },
    );
    let mut hills = habitats.clone();
    for at in [BlockPosition([30, 22, 2]), BlockPosition([42, 29, 9])] {
        hills.extend(nearby(game, at));
    }
    gather_stone(game, &hills, 5);
    assert!(aim(game, *basic, false));
    craft(game, CraftingStation::Table(*basic), Item::StoneHammer);

    let advanced_station = CraftingStation::AdvancedTable(*advanced);
    for _ in 0..5 {
        if count(game, Item::SugarCane) >= 9 {
            break;
        }
        let at = mine(
            game,
            &habitats,
            |state| state == content::WILD_SUGAR_CANE,
            None,
        );
        collect(game, at, |stack| stack.item == Item::SugarCane);
    }
    assert!(
        count(game, Item::SugarCane) >= 9,
        "nine cane stems for the notebook and cookbook"
    );
    for _ in 0..9 {
        keep_alive(game, river);
        refill_cup(game, river);
        assert!(aim(game, *advanced, false));
        craft_matching(game, advanced_station, Item::FiberPaper, |rule| {
            rule.parts
                .iter()
                .any(|part| part.role == Role::Input && part.items.contains(&Item::SugarCane))
        });
    }
    if count(game, Item::Charcoal) < 2 {
        load_charcoal_pit_with(game, world.pit, &land, |g| keep_alive(g, river));
    }
    assert!(count(game, Item::Charcoal) >= 2);
    craft(game, CraftingStation::Player, Item::WritingStylus);
    assert!(aim(game, *advanced, false));
    craft(game, advanced_station, Item::PaperAndPen);
    craft(game, CraftingStation::Player, Item::WritingStylus);
    assert!(aim(game, *advanced, false));
    craft(game, advanced_station, Item::KitchenCookbook);
    assert_eq!(count(game, Item::FiberPaper), 0);
    let cookbook_slot = slot(game, Item::KitchenCookbook);
    for target in [InventorySlot::Bag(cookbook_slot), InventorySlot::Offhand] {
        action(
            game,
            SurvivalAction::Inventory {
                station: CraftingStation::Player,
                action: SlotAction::Click(target, false),
            },
            "",
        );
    }
    action(
        game,
        SurvivalAction::ChefBookChoice(kitchen::CookbookRequest {
            recipe: kitchen::Recipe::SushiPlatter,
            portions: 1,
            use_prepared: false,
        }),
        "菜谱已送到厨台",
    );
    assert_eq!(
        game.survival().unwrap().chef_requested_recipe(),
        Some(kitchen::CookbookRequest {
            recipe: kitchen::Recipe::SushiPlatter,
            portions: 1,
            use_prepared: false
        })
    );

    make_wood_stock(game, &land, 9, 6);
    assert!(aim(game, *advanced, false));
    craft(game, advanced_station, Item::BreedingTable);
    let desk = nearby_patch(game, *advanced, 7, 2, 2);
    let annex = desk.checked_offset([1, 0, 0]).unwrap();
    clear_vegetation(game, desk);
    clear_vegetation(game, annex);
    place_facing(game, desk, Item::BreedingTable, |[_, _, z]| z > 0.5);
    assert_eq!(
        engine_core::farmstead::breeding::controller_at(game.world(), desk),
        Some(desk)
    );
    eprintln!(
        "natural cane-paper, records, cookbook and desk ready at {desk:?}, tick {}",
        game.tick()
    );
    desk
}

fn start_study(
    game: &mut Game,
    desk: BlockPosition,
    project: Project,
    river: &[(BlockPosition, BlockState)],
) {
    assert_eq!(
        game.survival()
            .unwrap()
            .research_status(project, game.tick()),
        Some(Status::Waiting)
    );
    assert!(aim(game, desk, false));
    action(
        game,
        SurvivalAction::StartResearch { desk, project },
        "已开始研究",
    );
    wait_at(game, river, project.study().title, |game| {
        game.survival()
            .unwrap()
            .research_status(project, game.tick())
            == Some(Status::Complete)
    });
}

fn record(game: &mut Game, at: BlockPosition, observation: Observation) -> bool {
    let main_slot = slot(game, Item::PaperAndPen);
    if !look_at(game, at, |g| {
        g.research_observation(main_slot)
            .is_some_and(|preview| preview.observation == observation && !preview.recorded)
    }) {
        return false;
    }
    action(
        game,
        SurvivalAction::RecordResearch { main_slot },
        "已记录观察，请带材料到农作台",
    );
    true
}

fn place_axis_load(game: &mut Game, at: BlockPosition, item: Item) {
    place_facing(game, at, item, |[x, _, z]| x.abs() > z.abs());
}

fn place_facing(
    game: &mut Game,
    at: BlockPosition,
    item: Item,
    direction: impl Fn([f32; 3]) -> bool,
) {
    let floor = at.checked_offset([0, -1, 0]).unwrap();
    let aimed = |g: &Game| {
        direction(g.player().direction())
            && g.aim()
                .is_some_and(|hit| hit.block == floor && hit.face == [0, 1, 0])
    };
    // Stand at the inner edge of the raised bank and aim at the top of
    // the riverbed. The generic placement camera aims through the bank.
    let bank = if item == Item::WoodenWaterwheel {
        let [x, y, z] = at.0.map(|n| n as f32);
        let eye = game.player().eye()[1] - game.player().feet[1];
        game.review_pose(
            [x - 0.4, y + 1., z + 0.5],
            std::f32::consts::FRAC_PI_2,
            -(1. + eye).atan2(0.9),
        )
        .is_ok()
            && aimed(game)
    } else {
        false
    };
    assert!(
        bank || look_at(game, floor, aimed),
        "clear placement view for {item:?} at {at:?}"
    );
    let main = slot(game, item);
    action(game, SurvivalAction::Place(main), "Block placed");
}

fn power_the_flour_mill(
    world: &mut NaturalKitchen,
    desk: BlockPosition,
    river: &[(BlockPosition, BlockState)],
) -> (BlockPosition, BlockPosition) {
    let NaturalKitchen {
        game,
        basic,
        advanced,
        ..
    } = world;
    let land = nearby(game, *basic);
    let mill_yard = nearby_patch(game, *advanced, 14, 5, 6);
    let source = mill_yard.checked_offset([1, 0, 1]).unwrap();
    let wheel = mill_yard.checked_offset([1, 1, 3]).unwrap();
    let bottom = wheel.checked_offset([0, -1, 0]).unwrap();
    let axle = wheel.checked_offset([1, 0, 0]).unwrap();
    let mill = wheel.checked_offset([2, 0, 0]).unwrap();
    let advanced = CraftingStation::AdvancedTable(*advanced);
    let crops_box = world.sieve.checked_offset([1, 0, 0]).unwrap();
    let bin = game.survival().unwrap().output_bin(crops_box).unwrap();
    let wheat_seed = bin
        .slots()
        .iter()
        .position(|stack| {
            stack
                .and_then(content::Stack::seed_line)
                .is_some_and(|line| line.crop == CropKind::Wheat)
        })
        .expect("wheat seed stored after the opening harvest");
    assert!(aim(game, crops_box, false));
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(crops_box))]
        )
        .outcomes,
        [Outcome::ChestOpened(crops_box)]
    );
    action(
        game,
        SurvivalAction::Inventory {
            station: CraftingStation::WoodenBox(crops_box),
            action: SlotAction::Quick(InventorySlot::Container(wheat_seed)),
        },
        "",
    );
    action(game, SurvivalAction::CloseChest(crops_box), "");
    assert!(
        crate::chef_opening::seed_slot(game, CropKind::Wheat).is_some(),
        "retrieved the saved opening wheat seeds into the bag"
    );
    use crate::chef_opening::plant;
    let wheat = plant(game, river, CropKind::Wheat);
    make_wood_stock(game, &land, 30, 14);
    assert!(aim(game, *basic, false));
    craft(game, CraftingStation::Table(*basic), Item::WoodenBucket);
    let quiet_source = river.iter().find_map(|&(at, state)| {
        (state == content::SPRING
            && game.world().block(at) == Some(content::SPRING)
            && look_at(game, at, |g| g.water_target() == Some(at)))
        .then_some(at)
    });
    assert!(quiet_source.is_some());
    use_item(game, Item::WoodenBucket, "木提桶已装满水");

    let wheat_ground = wheat.checked_offset([0, -1, 0]).unwrap();
    for at in [axle, mill] {
        let [x, y, z] = at.0;
        for yy in mill_yard.0[1]..y {
            place(game, BlockPosition([x, yy, z]), Item::Lumber);
        }
    }
    // The side walls keep the bucket-fed current under the wheel, even on sloping terrain.
    get_material(
        game,
        river,
        |s| matches!(s, content::DIRT | content::GRASS),
        Item::Dirt,
        3,
    );
    for dz in 0..=3 {
        for dx in [-1, 1] {
            let wall = source.checked_offset([dx, 0, dz]).unwrap();
            if wall != axle.checked_offset([0, -1, 0]).unwrap() {
                place(game, wall, if dz >= 2 { Item::Dirt } else { Item::Lumber });
            }
        }
    }
    place(
        game,
        source.checked_offset([0, 0, -1]).unwrap(),
        Item::Lumber,
    );
    for dz in 1..=3 {
        clear_vegetation(game, source.checked_offset([0, 0, dz]).unwrap());
    }
    clear_vegetation(game, source);
    assert!(aim(game, source.checked_offset([0, -1, 0]).unwrap(), true));
    use_item(game, Item::WoodenBucket, "已倒出水源");
    advance(game, 35);
    assert!(
        record(game, source, Observation::FlowingWater)
            || record(
                game,
                source.checked_offset([0, 0, 1]).unwrap(),
                Observation::FlowingWater
            ),
        "placed source must sustain a real directional stream"
    );
    start_study(game, desk, Project::Waterwheel, river);
    assert!(aim(game, advanced.bench_position().unwrap(), false));
    craft(game, advanced, Item::WoodenWheelHub);
    craft(game, advanced, Item::WoodenWaterwheel);
    craft(game, advanced, Item::ShortAxle);
    for dz in -1..=1 {
        for dy in 0..=2 {
            clear_vegetation(game, bottom.checked_offset([0, dy, dz]).unwrap());
        }
    }
    place_axis_load(game, bottom, Item::WoodenWaterwheel);
    place_axis_load(game, axle, Item::ShortAxle);
    assert_eq!(game.world().block(wheel), Some(content::WOODEN_WATERWHEEL));
    assert_eq!(game.world().block(axle), Some(content::SHORT_AXLE));

    for _ in 0..180 {
        if game.world().block(wheat) == Some(content::RIPE_CROP) {
            break;
        }
        if game
            .world()
            .block(wheat_ground)
            .and_then(content::farmland_moisture)
            .is_some_and(|moisture| moisture <= 2)
        {
            hand_water(game, river, wheat_ground);
        }
        keep_alive(game, river);
        advance(game, 100);
    }
    assert_eq!(game.world().block(wheat), Some(content::RIPE_CROP));
    assert!(record(game, wheat, Observation::RipeWheat));
    let harvested = mine(game, &[(wheat, content::RIPE_CROP)], |_| true, None);
    collect(game, harvested, |stack| stack.item == Item::Wheat);
    assert!(count(game, Item::Wheat) >= 2);
    start_study(game, desk, Project::FlourMill, river);
    assert!(aim(game, advanced.bench_position().unwrap(), false));
    gather_stone(game, &vegetable_habitats(game, *basic), 1);
    make_wood_stock(game, &land, 5, 2);
    assert!(aim(game, advanced.bench_position().unwrap(), false));
    craft(game, advanced, Item::WaterMill);
    place_axis_load(game, mill, Item::WaterMill);
    advance(game, 100);
    let water_at_rim: Vec<_> = (-3..=3)
        .map(|dz| {
            let at = wheel.checked_offset([0, -1, dz]).unwrap();
            (at, game.world().block(at), game.world().fluid_at(at))
        })
        .collect();
    assert!(
        game.survival().unwrap().farm_powered(game.world(), mill),
        "wheel {wheel:?}, axle {:?}, mill {:?}, rim {water_at_rim:?}",
        game.world().block(axle),
        game.world().block(mill),
    );

    assert!(aim(game, mill, false));
    craft(game, CraftingStation::WaterMill(mill), Item::CoarseFlour);
    make_wood_stock(game, &land, 4, 2);
    collect_materials(game, &land, 2, 0, 0);
    assert!(aim(game, *basic, false));
    craft(game, CraftingStation::Table(*basic), Item::SieveFrame);
    assert!(aim(game, advanced.bench_position().unwrap(), false));
    craft(game, advanced, Item::FlourScreen);
    assert!(aim(game, mill, false));
    craft(game, CraftingStation::WaterMill(mill), Item::FineFlour);
    assert_eq!(count(game, Item::FineFlour), 1);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .is_some_and(|progress| progress.first_powered_product == Some(mill))
    );
    eprintln!(
        "natural study and wheel {wheel:?} powered the sieve-milled fine flour at {mill:?}, tick {}",
        game.tick()
    );
    (mill, wheat_ground)
}

fn start_preparation(game: &mut Game, at: BlockPosition, recipe: PrepRecipe) {
    assert!(aim(game, at, false));
    crate::chef::start_prep(game, at, recipe);
}

fn provision_while_brewing(
    game: &mut Game,
    river: &[(BlockPosition, BlockState)],
    produce: &[(BlockPosition, BlockState)],
) {
    let player = game.survival().unwrap();
    let food_needed = if player.health() < 12.0 { 19.0 } else { 10.0 };
    if player.hydration() <= 9 {
        keep_alive(game, river);
        return;
    }
    if player.food() > food_needed {
        return;
    }
    if player.food() <= 10.0
        && [
            Item::CompressedBiscuit,
            Item::RoastedFish,
            Item::RoastedMeat,
            Item::Porridge,
        ]
        .into_iter()
        .any(|item| count(game, item) != 0)
    {
        keep_alive(game, river);
        return;
    }
    forage_provisions(game, produce);
}

fn make_room_for_produce(game: &mut Game, required: usize) {
    while game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .filter(|entry| entry.is_none())
        .count()
        < required
    {
        let spare = game
            .survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .position(|entry| {
                entry
                    .and_then(engine_core::content::Stack::seed_line)
                    .is_some_and(|line| !matches!(line.crop, CropKind::Rice | CropKind::Wheat))
            });
        let Some(spare) = spare else { break };
        action(game, SurvivalAction::DropStack(spare), "Item dropped");
    }
}

fn forage_provisions(game: &mut Game, produce: &[(BlockPosition, BlockState)]) {
    let pose = game.player();
    make_room_for_produce(game, 3);
    let crops = [
        CropKind::Potato,
        CropKind::Carrot,
        CropKind::Cabbage,
        CropKind::Tomato,
        CropKind::Strawberry,
        CropKind::Cucumber,
    ];
    let safe_growth: Vec<_> = produce
        .iter()
        .copied()
        .filter(|&(at, state)| {
            crops.iter().any(|crop| state == crop.blocks()[0])
                && game.world().block(at) == Some(state)
                && [[0, 0, 1], [1, 0, 0], [0, 0, -1], [-1, 0, 0]]
                    .into_iter()
                    .all(|[x, _, z]| {
                        at.checked_offset([x, -1, z])
                            .and_then(|point| game.world().block(point))
                            .is_some_and(content::is_solid)
                    })
        })
        .collect();
    let at = mine(
        game,
        if safe_growth.is_empty() {
            produce
        } else {
            &safe_growth
        },
        |state| crops.iter().any(|crop| state == crop.blocks()[0]),
        None,
    );
    let kind = produce
        .iter()
        .find_map(|&(pos, state)| {
            (pos == at)
                .then(|| crops.iter().find(|crop| state == crop.blocks()[0]).copied())
                .flatten()
        })
        .unwrap();
    let food = kind.produce();
    let before = count(game, food);
    collect(game, at, |stack| stack.item == food);
    if count(game, food) == before {
        collect_nearby_drop(game, at, food, before);
    }
    let food_slot = slot(game, food);
    let before_meal = count(game, food);
    let step = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Eat(food_slot))],
    );
    assert_eq!(
        count(game, food),
        before_meal - 1,
        "foraged meal: {:?}",
        step.outcomes
    );
    game.review_pose(pose.feet, pose.yaw, pose.pitch).unwrap();
}

fn take_preparation(
    game: &mut Game,
    at: BlockPosition,
    recipe: PrepRecipe,
    river: &[(BlockPosition, BlockState)],
) {
    assert!(aim(game, at, false));
    let produce = vegetable_habitats(game, at);
    let ready = |g: &Game| {
        g.survival()
            .unwrap()
            .chef_preparation(at)
            .is_some_and(|batch| batch.ready)
    };
    for _ in 0..=(recipe.ticks() * 4 / 100) {
        if ready(game) {
            break;
        }
        provision_while_brewing(game, river, &produce);
        advance(game, 100);
        assert!(
            game.survival().unwrap().is_alive(),
            "survived while {recipe:?} matured"
        );
    }
    assert!(
        ready(game),
        "{recipe:?} at {at:?} must finish with natural ambient temperature"
    );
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

fn natural_rice_stock(world: &mut NaturalKitchen, river: &[(BlockPosition, BlockState)]) {
    let NaturalKitchen { game, table, .. } = world;
    let rice_slot = game
        .survival()
        .unwrap()
        .chef_staging_slots(game.world(), *table)
        .iter()
        .position(|stack| stack.is_some_and(|s| s.item == Item::Rice));
    if let Some(rice_slot) = rice_slot {
        assert!(aim(game, *table, false));
        chef::operation(
            game,
            *table,
            Cook::Take {
                area: Area::Staging,
                slot: rice_slot,
            },
            "",
        );
    }

    let mut planted = Vec::new();
    for _ in 0..2 {
        get_material(
            game,
            river,
            |s| matches!(s, content::DIRT | content::GRASS),
            Item::Dirt,
            1,
        );
        planted.push(sow_rice(game, river));
    }
    for at in planted {
        assert!(aim(game, world.basic, false));
        wait_at(game, river, "mature water rice", |g| {
            g.world().block(at) == Some(content::RIPE_RICE)
        });
        let before = count(game, Item::Rice);
        let harvested = mine(game, &[(at, content::RIPE_RICE)], |_| true, None);
        collect(game, harvested, |stack| stack.item == Item::Rice);
        if count(game, Item::Rice) == before {
            collect_nearby_drop(game, harvested, Item::Rice, before);
        }
        assert!(count(game, Item::Rice) > before);
    }
    assert!(count(game, Item::Rice) >= 4);
}

fn cook_rice_in_camp(world: &mut NaturalKitchen, river: &[(BlockPosition, BlockState)]) {
    let NaturalKitchen { game, basic, .. } = world;
    let fire = game
        .survival()
        .unwrap()
        .stone_age_progress()
        .unwrap()
        .first_hot_meal
        .unwrap();
    let land = nearby(game, *basic);
    if count(game, Item::Bowl) == 0 {
        make_wood_stock(game, &land, 1, 0);
        assert!(aim(game, *basic, false));
        craft(game, CraftingStation::Table(*basic), Item::Bowl);
    }
    heat_camp_pot(game, fire, *basic, &land);
    refill_cup(game, river);
    assert!(aim(game, fire, false));
    use_item(game, Item::WaterCup, "Water poured into pot");
    use_item(game, Item::Rice, "Ingredient added to pot");
    wait_at(game, river, "camp pot rice", |g| {
        g.survival().unwrap().campfire(fire).unwrap().contents[5]
            .is_some_and(|stack| stack.item == Item::CookedRice)
    });
    assert!(aim(game, fire, false));
    use_item(game, Item::Bowl, "Meal served");
}

fn boil_four_cups(world: &mut NaturalKitchen, river: &[(BlockPosition, BlockState)]) {
    let NaturalKitchen { game, basic, .. } = world;
    let fire = game
        .survival()
        .unwrap()
        .stone_age_progress()
        .unwrap()
        .first_hot_meal
        .unwrap();
    let land = nearby(game, *basic);
    prepare_cups(game, *basic);
    heat_camp_pot(game, fire, *basic, &land);
    for _ in 0..4 {
        refill_cup(game, river);
        assert!(aim(game, fire, false));
        use_item(game, Item::WaterCup, "Water poured into pot");
    }
    wait_at(game, river, "four cups of boiled water", |g| {
        g.survival().unwrap().campfire(fire).unwrap().contents[2]
            .is_some_and(|water| water.item == Item::BoiledWaterCup && water.count == 4)
    });
    for _ in 0..4 {
        assert!(aim(game, fire, false));
        use_item(game, Item::Cup, "Cup filled from pot");
    }
}

fn brew_vinegar(
    world: &mut NaturalKitchen,
    pantry: BlockPosition,
    river: &[(BlockPosition, BlockState)],
) {
    let NaturalKitchen {
        game,
        basic,
        advanced,
        sieve,
        kiln,
        pit,
        table,
        ..
    } = world;
    let land = nearby(game, *basic);
    store_items(
        game,
        pantry,
        &[
            Item::WheatBran,
            Item::T0Leaf,
            Item::LongStraw,
            Item::FlourScreen,
        ],
    );
    make_wood_stock(game, &land, 4, 0);
    craft(game, CraftingStation::Player, Item::WoodenBox);
    let tools_box = nearby_patch(game, *advanced, 9, 1, 1);
    place(game, tools_box, Item::WoodenBox);
    store_items(
        game,
        tools_box,
        &[
            Item::StonePick,
            Item::StoneHammer,
            Item::RottenFood,
            Item::TreeCutting,
        ],
    );
    get_material(game, river, |s| s == content::CLAY, Item::Clay, 1);
    screen(game, *sieve, Item::Clay, Item::SievedClay, 1);
    craft(game, CraftingStation::Player, Item::WetJar);
    let ground = nearby_patch(game, kiln.checked_offset([0, -1, 0]).unwrap(), 12, 1, 1);
    place(game, ground, Item::WetJar);
    if count(game, Item::Charcoal) == 0 {
        ensure_drill(game, *basic);
        load_charcoal_pit_with(game, *pit, &land, |g| keep_alive(g, river));
    }
    wait_at(game, river, "jar air-drying", |g| {
        g.world().block(ground) == Item::DryJar.block()
    });
    make_room_for_produce(game, 2);
    let dry_jar = mine(game, &[(ground, content::DRY_JAR_BLOCK)], |_| true, None);
    collect_nearby_drop(game, dry_jar, Item::DryJar, 0);
    assert_eq!(count(game, Item::DryJar), 1);
    fire_batch(game, *basic, *kiln, Item::DryJar, 1, river);
    assert_eq!(count(game, Item::CeramicJar), 1);

    while count(game, Item::Lumber) < 12 {
        let trunk = super::raw_log(game, &land);
        craft(game, CraftingStation::Player, trunk.peeled_log().unwrap());
        craft(game, CraftingStation::Player, Item::Lumber);
    }
    make_wood_stock(game, &land, 12, 2);
    collect_materials(game, &land, 4, 0, 0);
    while count(game, Item::GrassCord) < 2 {
        craft(game, CraftingStation::Player, Item::GrassCord);
    }
    craft(game, CraftingStation::Player, Item::WoodSlab);
    assert_eq!(count(game, Item::WoodSlab), 2);
    assert!(aim(game, *advanced, false));
    let station = CraftingStation::AdvancedTable(*advanced);
    assert!(aim(game, *advanced, false));
    craft(game, station, Item::KitchenFermenter);
    let fermenter = nearby_patch(game, *advanced, 12, 1, 1);
    place(game, fermenter, Item::KitchenFermenter);
    assert_eq!(
        kitchen::Fixture::at(game.world(), fermenter),
        Some(kitchen::Fixture::Fermenter)
    );
    // Independent fermentation has no assembly drill. Learn it at the actual counter.
    if !game
        .survival()
        .unwrap()
        .chef_progress()
        .mastered(kitchen::Technique::Assembly)
    {
        assert!(aim(game, *table, false));
        crate::chef::train(game, *table, kitchen::Technique::Assembly);
        assert!(aim(game, fermenter, false));
    }
    start_preparation(game, fermenter, PrepRecipe::FirstStarter);

    assert!(aim(game, *advanced, false));
    craft(game, station, Item::KitchenBrewery);
    let brewery = nearby_patch(game, *advanced, 12, 1, 1);
    place(game, brewery, Item::KitchenBrewery);
    assert_eq!(
        kitchen::Fixture::at(game.world(), brewery),
        Some(kitchen::Fixture::Brewery)
    );

    eprintln!(
        "placed fermenter {fermenter:?}, brewery {brewery:?}, yeast started at tick {}",
        world.game.tick()
    );
    natural_rice_stock(world, river);
    take_preparation(&mut world.game, fermenter, PrepRecipe::FirstStarter, river);
    cook_rice_in_camp(world, river);
    start_preparation(&mut world.game, fermenter, PrepRecipe::BrewStarter);
    boil_four_cups(world, river);
    take_preparation(&mut world.game, fermenter, PrepRecipe::BrewStarter, river);
    start_preparation(&mut world.game, brewery, PrepRecipe::RiceWine);
    advance(&mut world.game, 800);
    let before = world
        .game
        .survival()
        .unwrap()
        .chef_preparation(brewery)
        .unwrap();
    assert!(before.progress > 0.0 && !before.ready);
    let file = crate::Scratch::new();
    let mut store = engine_store::WorldStore::open(&file.0).unwrap();
    store.save(&world.game).unwrap();
    world.game = store.load().unwrap().unwrap();
    let after = world
        .game
        .survival()
        .unwrap()
        .chef_preparation(brewery)
        .unwrap();
    assert_eq!(after.recipe, before.recipe);
    assert_eq!(after.progress, before.progress);
    assert!(!after.ready);
    take_preparation(&mut world.game, brewery, PrepRecipe::RiceWine, river);
    start_preparation(&mut world.game, brewery, PrepRecipe::LightVinegar);
    take_preparation(&mut world.game, brewery, PrepRecipe::LightVinegar, river);
    assert_eq!(count(&world.game, Item::LightRiceVinegar), 4);
    eprintln!(
        "natural rice and fine flour brewed into vinegar at {brewery:?}, tick {}",
        world.game.tick()
    );
}

#[path = "chef_sushi_serving.rs"]
mod serving;

fn reach_sushi() -> (NaturalKitchen, BlockPosition, BlockPosition) {
    let (mut world, gate) = reach_hainan();
    let river = nearby(&world.game, BlockPosition([12, 21, 18]));
    let pantry = store_finished_hainan_goods(&mut world);
    let desk = prepare_research_and_cookbook(&mut world, &river);
    let (mill, wheat_ground) = power_the_flour_mill(&mut world, desk, &river);
    super::preserve_evidence(&world.game, "CHEF_SUSHI_MILL_WORLD");
    brew_vinegar(&mut world, pantry, &river);
    let file = crate::Scratch::new();
    let mut store = engine_store::WorldStore::open(&file.0).unwrap();
    store.save(&world.game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    assert_eq!(count(&reopened, Item::LightRiceVinegar), 4);
    super::preserve_evidence(&reopened, "CHEF_SUSHI_VINEGAR_WORLD");
    world.game = reopened;
    serving::complete_sushi(&mut world, gate, &river);
    store.save(&world.game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    assert_eq!(count(&reopened, Item::SushiPlatter), 1);
    assert!(
        reopened
            .survival()
            .unwrap()
            .chef_progress()
            .dish(kitchen::Recipe::SushiPlatter)
            .first_perfect
    );
    world.game = reopened;
    (world, mill, wheat_ground)
}

#[test]
fn natural_sushi_route_prepares_fine_flour_and_serves_sushi() {
    let (world, _, _) = reach_sushi();
    super::preserve_evidence(&world.game, "CHEF_SUSHI_WORLD");
}

#[test]
fn natural_burger_prepares_bread_and_beef_in_its_own_kitchen() {
    let (mut world, mill, wheat_ground) = reach_sushi();
    let river = nearby(&world.game, BlockPosition([12, 21, 18]));
    serving::burger::complete_burger(&mut world, mill, wheat_ground, &river);
    let file = crate::Scratch::new();
    let mut store = engine_store::WorldStore::open(&file.0).unwrap();
    store.save(&world.game).unwrap();
    let game = store.load().unwrap().unwrap();
    assert_eq!(count(&game, Item::Burger), 1);
    let book = game.survival().unwrap().chef_progress();
    for dish in [
        kitchen::Recipe::HainanChickenRice,
        kitchen::Recipe::SushiPlatter,
        kitchen::Recipe::Burger,
    ] {
        let record = book.dish(dish);
        assert_eq!(record.cooked, 1, "{dish:?}");
        assert!(record.first_perfect, "{dish:?}");
    }
    super::preserve_evidence(&game, "CHEF_BURGER_WORLD");
    world.game = game;
    serving::burger::next_supper(&mut world, &river);
}
