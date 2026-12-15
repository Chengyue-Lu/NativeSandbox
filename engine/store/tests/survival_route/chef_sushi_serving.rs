use super::*;

#[path = "chef_burger.rs"]
pub(super) mod burger;

fn wait_for_sushi(
    game: &mut Game,
    river: &[(BlockPosition, BlockState)],
    waiting_for: &str,
    ready: impl Fn(&Game) -> bool,
) {
    let location = BlockPosition(game.player().feet.map(|axis| axis.floor() as i32));
    let produce = vegetable_habitats(game, location);
    super::super::wait_until(game, waiting_for, 250, ready, |g| {
        provision_while_brewing(g, river, &produce)
    });
}

fn sushi_seasonings(world: &mut NaturalKitchen, river: &[(BlockPosition, BlockState)]) {
    let NaturalKitchen {
        game,
        basic,
        advanced,
        sieve,
        ..
    } = world;
    let land = nearby(game, *basic);
    let crops = vegetable_habitats(game, *basic);
    let fire = game
        .survival()
        .unwrap()
        .stone_age_progress()
        .unwrap()
        .first_hot_meal
        .unwrap();
    if count(game, Item::SugarCane) == 0 {
        let cane = mine(
            game,
            &crops,
            |state| state == content::WILD_SUGAR_CANE,
            None,
        );
        collect(game, cane, |stack| stack.item == Item::SugarCane);
    }
    make_wood_stock(game, &land, 6, 2);
    if count(game, Item::GrassCord) == 0 {
        collect_materials(game, &land, 2, 0, 0);
        craft(game, CraftingStation::Player, Item::GrassCord);
    }
    assert!(aim(game, *advanced, false));
    craft(
        game,
        CraftingStation::AdvancedTable(*advanced),
        Item::WoodenPress,
    );
    let press = nearby_patch(game, *advanced, 10, 1, 1);
    place(game, press, Item::WoodenPress);
    assert!(count(game, Item::Cup) > 0);
    assert!(aim(game, press, false));
    craft(
        game,
        CraftingStation::WoodenPress(press, false),
        Item::CaneJuiceCup,
    );
    heat_camp_pot(game, fire, *basic, &land);
    use_item(game, Item::CaneJuiceCup, "蔗汁已倒入陶锅");
    wait_for_sushi(game, river, "raw sugar to cool", |g| {
        g.survival().unwrap().campfire(fire).unwrap().status == "粗糖可用空手取出"
    });
    assert!(aim(game, fire, false));
    let hand = empty_hand(game);
    action(game, SurvivalAction::Load(hand), "已取出粗糖");

    get_material(
        game,
        river,
        |s| s == content::SALTY_SAND,
        Item::SaltySand,
        1,
    );
    screen(game, *sieve, Item::SaltySand, Item::CoarseSalt, 1);
    assert!(aim(game, fire, false));
    refill_cup(game, river);
    assert!(aim(game, fire, false));
    use_item(game, Item::WaterCup, "Water poured into pot");
    use_item(game, Item::CoarseSalt, "Ingredient added to pot");
    wait_for_sushi(game, river, "new batch of fine salt", |g| {
        g.survival().unwrap().campfire(fire).unwrap().contents[5]
            .is_some_and(|stack| stack.item == Item::FineSalt)
    });
    assert!(aim(game, fire, false));
    let hand = empty_hand(game);
    action(game, SurvivalAction::Load(hand), "已取出锅内成品");
    assert_eq!(count(game, Item::RawSugar), 1);
    assert_eq!(count(game, Item::FineSalt), 1);
}

use crate::chef_opening::husbandry::{empty_hand, tame_in_pen};
use crate::chef_opening::{catch_fish, roast_catch};
use engine_core::{
    AnimalKind,
    kitchen::{Mode, Quality, Recipe, Technique},
};

fn cook_egg_from_the_pen(
    world: &mut NaturalKitchen,
    gate: BlockPosition,
    river: &[(BlockPosition, BlockState)],
) {
    let NaturalKitchen {
        game, basic, table, ..
    } = world;
    let land = nearby(game, *basic);
    make_wood_stock(game, &land, 18, 5);
    collect_materials(game, &land, 7, 0, 0);
    while count(game, Item::GrassCord) < 3 {
        craft(game, CraftingStation::Player, Item::GrassCord);
    }
    let bench = CraftingStation::Table(*basic);
    assert!(aim(game, *basic, false));
    craft(game, bench, Item::DryingRack);
    let rack = nearby_patch(game, *basic, 8, 1, 1);
    place(game, rack, Item::DryingRack);
    assert!(aim(game, rack, false));
    use_item(game, Item::GrassFiber, "Material hung on drying rack");
    wait_for_sushi(game, river, "grass drying for the nest", |g| {
        g.survival()
            .unwrap()
            .drying_at(rack)
            .is_some_and(|view| view.ready)
    });
    assert!(aim(game, rack, false));
    let hand = empty_hand(game);
    action(game, SurvivalAction::Load(hand), "Dried goods collected");
    assert!(count(game, Item::DryGrass) >= 1);
    for item in [Item::FeedTrough, Item::WaterTrough, Item::ChickenNest] {
        assert!(aim(game, *basic, false));
        craft(game, bench, item);
    }
    let feeder = gate.checked_offset([1, 0, 1]).unwrap();
    let water = gate.checked_offset([1, 0, 2]).unwrap();
    let nest = gate.checked_offset([1, 0, 3]).unwrap();
    for (at, item) in [
        (feeder, Item::FeedTrough),
        (water, Item::WaterTrough),
        (nest, Item::ChickenNest),
    ] {
        place(game, at, item);
    }
    assert!(aim(game, gate, false));
    let chicken = game
        .survival()
        .unwrap()
        .animals()
        .iter()
        .filter(|a| a.kind == AnimalKind::Chicken && !a.domesticated)
        .min_by_key(|a| {
            a.position
                .0
                .into_iter()
                .zip(gate.0)
                .map(|(x, y)| x.abs_diff(y))
                .sum::<u32>()
        })
        .expect("wild chicken near the opening flock")
        .id;
    assert!(count(game, Item::Wheat) >= 2);
    tame_in_pen(game, chicken, gate, Item::Wheat);
    assert!(aim(game, feeder, false));
    use_item(game, Item::Wheat, "已向食槽加料");

    let reachable_spring = river.iter().any(|&(at, state)| {
        state == content::SPRING
            && game.world().block(at) == Some(content::SPRING)
            && look_at(game, at, |g| g.water_target() == Some(at))
    });
    assert!(reachable_spring);
    use_item(game, Item::WoodenBucket, "木提桶已装满水");
    assert!(aim(game, water, false));
    use_item(game, Item::WoodenBucket, "已向水槽补水");
    assert!(aim(game, gate, false));
    wait_for_sushi(game, river, "the fed adult chicken's egg", |g| {
        g.world().block(nest) == Some(content::CHICKEN_NEST_WITH_EGG)
    });
    assert!(aim(game, nest, false));
    let hand = empty_hand(game);
    action(game, SurvivalAction::Load(hand), "已从鸡窝取出鸡蛋");

    let fuel = super::super::raw_log(game, &land);
    assert!(aim(game, *table, false));
    for item in [Item::Egg, Item::BoiledWaterCup, fuel] {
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
    let outlet = chef::workstations::daily(game, *table, Recipe::BoiledEgg);
    chef::workstations::collect(game, *table, outlet);
    assert_eq!(count(game, Item::BoiledEgg), 1);
}

fn cook_fresh_fish(world: &mut NaturalKitchen) {
    let NaturalKitchen { game, basic, .. } = world;
    let land = nearby(game, *basic);
    make_room_for_produce(game, 4);
    collect_materials(game, &land, 4, 1, 3);
    while count(game, Item::GrassCord) < 1 {
        craft(game, CraftingStation::Player, Item::GrassCord);
    }
    assert!(aim(game, *basic, false));
    craft(game, CraftingStation::Table(*basic), Item::StoneAxe);
    make_wood_stock(game, &land, 10, 0);
    make_wood_stock(game, &land, 3, 12);
    collect_materials(game, &land, 4, 0, 1);
    while count(game, Item::GrassCord) < 2 {
        craft(game, CraftingStation::Player, Item::GrassCord);
    }
    let table = CraftingStation::Table(*basic);
    for item in [Item::StoneFishingSpear, Item::CookingRack] {
        assert!(aim(game, *basic, false));
        craft(game, table, item);
    }
    ensure_drill(game, *basic);
    super::super::raw_log(game, &land);
    catch_fish(game);
    roast_catch(game, &land, *basic);
    assert_eq!(count(game, Item::RoastedFish), 1);
}

fn fire_serving_plate(world: &mut NaturalKitchen, river: &[(BlockPosition, BlockState)]) {
    let NaturalKitchen {
        game,
        basic,
        table,
        sieve,
        kiln,
        pit,
        ..
    } = world;
    let land = nearby(game, *basic);
    get_material(game, river, |s| s == content::CLAY, Item::Clay, 1);
    screen(game, *sieve, Item::Clay, Item::SievedClay, 1);
    let board = kitchen::Connection::from_fixture(game.world(), *table)
        .devices
        .into_iter()
        .find(|d| d.fixture == kitchen::Fixture::Board)
        .unwrap()
        .at;
    super::super::prepare_at(game, board, PrepRecipe::ShapeDinnerPlate, river);
    let ground = nearby_patch(game, kiln.checked_offset([0, -1, 0]).unwrap(), 12, 1, 1);
    place(game, ground, Item::WetDinnerPlate);
    if count(game, Item::Charcoal) == 0 {
        ensure_drill(game, *basic);
        load_charcoal_pit_with(game, *pit, &land, |g| keep_alive(g, river));
    }
    wait_for_sushi(game, river, "dry dinner plate", |g| {
        g.world().block(ground) == Item::DryDinnerPlate.block()
    });
    make_room_for_produce(game, 3);
    let at = mine(
        game,
        &[(ground, Item::DryDinnerPlate.block().unwrap())],
        |_| true,
        None,
    );
    collect(game, at, |stack| stack.item == Item::DryDinnerPlate);
    if count(game, Item::DryDinnerPlate) == 0 {
        collect_nearby_drop(game, at, Item::DryDinnerPlate, 0);
    }
    fire_batch(game, *basic, *kiln, Item::DryDinnerPlate, 1, river);
    assert_eq!(count(game, Item::DinnerPlate), 1);
}

fn scout_crop(
    game: &Game,
    from: BlockPosition,
    crop: BlockState,
) -> Vec<(BlockPosition, BlockState)> {
    let center = from.split().0.coordinates();
    let terrain = game.terrain_preview().unwrap();
    for ring in 0_i32..=48 {
        for dz in -ring..=ring {
            for dx in -ring..=ring {
                if dx.abs().max(dz.abs()) != ring {
                    continue;
                }
                let [x, z] = [center[0] + dx, center[2] + dz];
                let Some(column) = terrain.column([x, z]) else {
                    continue;
                };
                let prepared = column.prepare();
                let mut found = Vec::new();
                for y in prepared.surface_mesh_sections() {
                    let section = prepared.section(y).unwrap();
                    let [wx, wy, wz] = engine_core::SectionPosition::new([x, y, z])
                        .unwrap()
                        .origin()
                        .0;
                    for (i, &state) in section.states().iter().enumerate() {
                        if state == crop {
                            let at = BlockPosition([
                                wx + (i % 16) as i32,
                                wy + (i / 256) as i32,
                                wz + ((i / 16) % 16) as i32,
                            ]);
                            if game.world().block(at).is_none_or(|actual| actual == state) {
                                found.push((at, state));
                            }
                        }
                    }
                }
                if !found.is_empty() {
                    return found;
                }
            }
        }
    }
    panic!("no natural {crop:?} within 48 terrain columns of {from:?}");
}

pub(super) fn complete_sushi(
    world: &mut NaturalKitchen,
    gate: BlockPosition,
    river: &[(BlockPosition, BlockState)],
) {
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
        let pantry = nearby_patch(game, *advanced, 11, 1, 1);
        place(game, pantry, Item::WoodenBox);
        store_items(
            game,
            pantry,
            &[Item::Seeds, Item::RiceWine, Item::PaperAndPen],
        );
    }
    sushi_seasonings(world, river);
    eprintln!(
        "pressed raw sugar and refined salt at tick {}",
        world.game.tick()
    );
    fire_serving_plate(world, river);
    cook_egg_from_the_pen(world, gate, river);
    eprintln!(
        "boiled egg from the stocked chicken pen at tick {}",
        world.game.tick()
    );
    cook_rice_in_camp(world, river);
    cook_fresh_fish(world);
    eprintln!(
        "cooked white rice and roasted river fish at tick {}",
        world.game.tick()
    );

    let NaturalKitchen {
        game, basic, table, ..
    } = world;
    let cucumber_sites = scout_crop(game, *basic, content::WILD_CUCUMBER);
    eprintln!("natural cucumber patch near {:?}", cucumber_sites[0].0);
    get_material(
        game,
        &cucumber_sites,
        |state| state == content::WILD_CUCUMBER,
        Item::Cucumber,
        1,
    );
    assert!(aim(game, *table, false));
    chef::train(game, *table, Technique::Cutting);
    chef::train(game, *table, Technique::Assembly);
    for (item, area) in [
        (Item::CookedRice, Area::Staging),
        (Item::RoastedFish, Area::Staging),
        (Item::BoiledEgg, Area::Staging),
        (Item::Cucumber, Area::Staging),
        (Item::LightRiceVinegar, Area::Seasoning),
        (Item::RawSugar, Area::Seasoning),
        (Item::FineSalt, Area::Seasoning),
        (Item::DinnerPlate, Area::Vessels),
    ] {
        if area == Area::Seasoning {
            chef::fill_spice_rack(game, *table, item);
            continue;
        }
        let bag_slot = slot(game, item);
        chef::operation(game, *table, Cook::Put { bag_slot, area }, "");
    }
    chef::cook_order(
        game,
        *table,
        Recipe::SushiPlatter,
        Mode::Challenge,
        [0, 20, 80, 0],
    );
    let serving = game
        .survival()
        .unwrap()
        .chef_room(*table)
        .unwrap()
        .served()
        .unwrap();
    assert_eq!(serving.item, Item::SushiPlatter);
    assert_eq!(serving.kitchen_quality(), Some(Quality::Perfect));
    assert!(aim(game, *table, false));
    super::super::preserve_evidence(game, "CHEF_SUSHI_SERVED_WORLD");
    chef::operation(game, *table, Cook::Collect, "");
    let record = game
        .survival()
        .unwrap()
        .chef_progress()
        .dish(Recipe::SushiPlatter);
    assert_eq!(record.cooked, 1);
    assert!(record.first_perfect);
    eprintln!(
        "sushi plated naturally at tick {} with record {record:?}",
        game.tick()
    );
}
