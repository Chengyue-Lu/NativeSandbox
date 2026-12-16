use engine_core::{
    AIR, Action, AnimalKind, BlockPosition, BlockState, CraftingStation, CropKind, Game,
    InventorySlot, Motion, Outcome, SectionPosition, SlotAction, SurvivalAction,
    content::{self, FluidKind, Item, WoodSpecies},
    guide,
};
use engine_store::WorldStore;

use super::{Scratch, action, advance, count, mount_cooking_rack, slot};

#[path = "chef_husbandry.rs"]
mod husbandry;

// Camera positioning only replaces walking between sites. Inventory, terrain and
// progression are produced by the same actions used in the survival client.
fn nearby(game: &Game, center: BlockPosition) -> Vec<(BlockPosition, BlockState)> {
    let origin = center.split().0.coordinates();
    let terrain = game.terrain_preview().expect("streamed survival");
    let mut found = Vec::new();
    for dz in -3..=3 {
        for dx in -3..=3 {
            let column = [origin[0] + dx, origin[2] + dz];
            let Some(source) = terrain.column(column) else {
                continue;
            };
            let prepared = source.prepare();
            for y in prepared.surface_mesh_sections() {
                let page = SectionPosition::new([column[0], y, column[1]]).unwrap();
                let Some(section) = prepared.section(y) else {
                    continue;
                };
                let [x, y, z] = page.origin().0;
                found.extend(
                    section
                        .states()
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &state)| {
                            (state != AIR).then_some((
                                BlockPosition([
                                    x + (i % 16) as i32,
                                    y + (i / 256) as i32,
                                    z + ((i / 16) % 16) as i32,
                                ]),
                                state,
                            ))
                        }),
                );
            }
        }
    }
    found.sort_by_key(|(at, _)| {
        at.0.into_iter()
            .zip(center.0)
            .map(|(a, b)| (a - b).pow(2))
            .sum::<i32>()
    });
    found
}

fn aim(game: &mut Game, at: BlockPosition, top: bool) -> bool {
    look_at(game, at, |game| {
        game.aim()
            .is_some_and(|hit| hit.block == at && (!top || hit.face == [0, 1, 0]))
    })
}

fn look_at(game: &mut Game, at: BlockPosition, target: impl Fn(&Game) -> bool) -> bool {
    let [x, y, z] = at.0.map(|i| i as f32 + 0.5);
    let eye_offset = game.player().eye()[1] - game.player().feet[1];
    for dy in [-0.5, 0.5, 1.5, -1.5] {
        for [dx, dz] in [[0.0_f32, 1.5], [1.5, 0.0], [0.0, -1.5], [-1.5, 0.0]] {
            let yaw = (-dx).atan2(dz);
            let pitch = (-dy - eye_offset).atan2(dx.hypot(dz));
            if game
                .review_pose([x + dx, y + dy, z + dz], yaw, pitch)
                .is_ok()
                && target(game)
            {
                return true;
            }
        }
    }
    game.review_pose([x, y + 2.0, z + 0.05], 0.0, -1.52).is_ok() && target(game)
}

fn mine(
    game: &mut Game,
    candidates: &[(BlockPosition, BlockState)],
    state: impl Fn(BlockState) -> bool,
    tool: Option<Item>,
) -> BlockPosition {
    let result = candidates
        .iter()
        .copied()
        .filter(|(_, s)| state(*s))
        .filter(|(at, _)| !game.world().block(*at).is_some_and(|block| block == AIR))
        .collect::<Vec<_>>();
    let candidate_count = result.len();
    let mut last_attempt = None;
    for (at, original) in result {
        if !aim(game, at, false) || game.world().block(at) != Some(original) {
            continue;
        }
        let selected = tool.map_or(35, |item| slot(game, item));
        let outcome = game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::MineTarget {
                slot: selected,
                position: at,
                state: original,
            })],
        );
        if matches!(
            outcome.outcomes.as_slice(),
            [Outcome::SurvivalMessage(
                "Block mined - move close to pick up"
            )]
        ) {
            return at;
        }
        assert!(
            game.survival().unwrap().is_alive(),
            "died while gathering at {at:?}, tick {}, damage {:?}, feet {:?}, outcomes {:?}",
            game.tick(),
            outcome.damage,
            game.player().feet,
            outcome.outcomes,
        );
        last_attempt = Some((at, original, outcome.outcomes));
    }
    panic!(
        "no reachable resource among {candidate_count} candidates with {tool:?} at tick {}: {last_attempt:?}",
        game.tick()
    );
}

fn collect(game: &mut Game, at: BlockPosition, item: impl Fn(content::Stack) -> bool) {
    advance(game, 28);
    for _ in 0..3 {
        let candidate = game
            .survival()
            .unwrap()
            .drops()
            .iter()
            .copied()
            .filter(|drop| item(drop.stack))
            .min_by_key(|drop| {
                (0..3)
                    .map(|i| (drop.position.0[i] - at.0[i]).pow(2))
                    .sum::<i32>()
            });
        let Some(drop) = candidate else { return };
        let [x, y, z] = drop.center();
        for height in [y - 0.15, y + 0.7, y + 1.45] {
            if game.review_pose([x, height, z], 0.0, 0.0).is_ok() {
                advance(game, 18);
                break;
            }
        }
    }
}

fn craft(game: &mut Game, station: CraftingStation, item: Item) {
    craft_matching(game, station, item, |_| true);
}

fn craft_matching(
    game: &mut Game,
    station: CraftingStation,
    item: Item,
    matches: impl Fn(&guide::Entry) -> bool,
) {
    let previous = count(game, item);
    let rule = guide::entries(true, None)
        .into_iter()
        .find(|entry| entry.gets(item) && entry.transfer_for(station).is_some() && matches(entry))
        .unwrap_or_else(|| panic!("missing {item:?} recipe at {station:?}"));
    let aim_for_result = |game: &mut Game| {
        let Some(at) = station.bench_position() else {
            return true;
        };
        if matches!(station, CraftingStation::Kitchen(_)) {
            return look_at(game, at, |g| {
                g.aim()
                    .and_then(|hit| engine_core::kitchen::Kitchen::station(g.world(), hit))
                    == Some(station)
            });
        }
        aim(game, at, false)
    };
    if matches!(station, CraftingStation::Kitchen(_)) {
        assert!(aim_for_result(game));
    }
    let command = |action| SurvivalAction::Inventory { station, action };
    let fill = command(SlotAction::FillRecipe(rule.transfer_for(station).unwrap()));
    assert_eq!(
        game.step(Motion::default(), &[Action::Survival(fill)])
            .outcomes,
        [Outcome::SurvivalMessage("")],
        "fill {item:?} at {station:?}, tick {}",
        game.tick()
    );
    action(
        game,
        command(SlotAction::Click(InventorySlot::Result, false)),
        "Workbench order started",
    );
    advance(game, rule.ticks.unwrap_or(500) + 20);
    assert!(
        game.survival().unwrap().is_alive(),
        "died while crafting {item:?} at {:?}, tick {}",
        game.player().feet,
        game.tick()
    );
    assert!(aim_for_result(game));
    let result = command(SlotAction::Quick(InventorySlot::Result));
    assert_eq!(
        game.step(Motion::default(), &[Action::Survival(result)])
            .outcomes,
        [Outcome::SurvivalMessage("Workbench output taken")],
        "collect {item:?} at {station:?}, tick {}",
        game.tick()
    );
    action(game, SurvivalAction::CloseInventory, "");
    assert!(count(game, item) > previous, "no {item:?} result");
}

fn process_log(game: &mut Game, site: BlockPosition) {
    for (message, ticks) in [("Peeling log", 40), ("Carving workbench", 80)] {
        assert!(aim(game, site, false));
        let selected = slot(game, Item::CrudeStoneTool);
        let motion = Motion {
            held_slot: Some(selected),
            use_held: true,
            ..Motion::default()
        };
        assert_eq!(
            game.step(motion, &[Action::Survival(SurvivalAction::Load(selected))])
                .outcomes,
            [Outcome::SurvivalMessage(message)]
        );
        for _ in 0..ticks {
            game.step(motion, &[]);
        }
    }
    assert_eq!(game.world().block(site), Some(content::CRAFTING_TABLE));
}

fn collect_materials(
    game: &mut Game,
    natural: &[(BlockPosition, BlockState)],
    fiber: u16,
    sticks: u16,
    pebbles: u16,
) {
    let needed: [(Item, u16, fn(BlockState) -> bool); 3] = [
        (Item::GrassFiber, fiber, |s| {
            matches!(s, content::WILD_GRASS | content::FERN)
        }),
        (Item::Stick, sticks, |s| {
            WoodSpecies::from_leaves(s).is_some()
        }),
        (Item::Pebble, pebbles, |s| {
            matches!(s, content::GRAVEL | content::SAND)
        }),
    ];
    for (want, target, matches_block) in needed {
        for _ in 0..48 {
            if count(game, want) >= target {
                break;
            }
            let at = mine(game, natural, matches_block, None);
            collect(game, at, |stack| stack.item == want);
        }
        assert!(count(game, want) >= target, "missing {want:?}");
    }
}

fn seed_slot(game: &Game, crop: CropKind) -> Option<usize> {
    game.survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| {
            stack
                .and_then(content::Stack::seed_line)
                .is_some_and(|line| line.crop == crop)
        })
}

fn collect_seed(
    game: &mut Game,
    natural: &[(BlockPosition, BlockState)],
    crop: CropKind,
) -> BlockPosition {
    let wild = mine(game, natural, |s| s == crop.blocks()[0], None);
    collect(game, wild, |stack| {
        stack.seed_line().is_some_and(|line| line.crop == crop)
    });
    assert!(
        seed_slot(game, crop).is_some(),
        "could not pick up the wild {crop:?} seed"
    );
    wild
}

fn hand_water(game: &mut Game, natural: &[(BlockPosition, BlockState)], soil: BlockPosition) {
    if count(game, Item::WaterCup) == 0 {
        for (water, _) in natural
            .iter()
            .copied()
            .filter(|&(_, state)| FluidKind::at(state) == Some(FluidKind::Water))
        {
            if look_at(game, water, |game| game.water_target() == Some(water)) {
                let cup = slot(game, Item::Cup);
                action(game, SurvivalAction::Load(cup), "Cup filled");
                break;
            }
        }
    }
    let crop = soil.checked_offset([0, 1, 0]).unwrap();
    assert!(aim(game, soil, false) || aim(game, crop, false));
    let cup = slot(game, Item::WaterCup);
    action(game, SurvivalAction::Load(cup), "已浇湿耕地");
}

fn plant(
    game: &mut Game,
    natural: &[(BlockPosition, BlockState)],
    crop: CropKind,
) -> BlockPosition {
    let (soil, above) = natural
        .iter()
        .copied()
        .find_map(|(soil, state)| {
            let above = soil.checked_offset([0, 1, 0]).unwrap();
            (matches!(state, content::DIRT | content::GRASS)
                && aim(game, soil, true)
                && game.world().block(soil) == Some(state)
                && game.world().block(above) == Some(AIR))
            .then_some((soil, above))
        })
        .unwrap_or_else(|| panic!("no free farmland for {crop:?}"));
    let hoe = slot(game, Item::Hoe);
    action(game, SurvivalAction::Till(hoe), "Soil tilled");
    hand_water(game, natural, soil);
    assert!(aim(game, soil, true));
    let seed = seed_slot(game, crop).unwrap();
    action(game, SurvivalAction::Sow(seed), "Seeds planted");
    above
}

fn harvest_log(game: &mut Game, natural: &[(BlockPosition, BlockState)]) -> Item {
    let at = mine(
        game,
        natural,
        |s| content::log_item(s).is_some_and(Item::is_raw_log),
        Some(Item::CrudeStoneTool),
    );
    collect(game, at, |stack| stack.item.is_raw_log());
    game.survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .flatten()
        .find(|stack| stack.item.is_raw_log())
        .expect("harvested raw timber")
        .item
}

fn catch_fish(game: &mut Game) {
    // The route uses the same river as the survival fishing replay.
    game.review_pose([9.5, 21.0, 20.5], 0.0, 0.0).unwrap();
    advance(game, 25);
    let fish = game
        .survival()
        .unwrap()
        .animals()
        .to_vec()
        .into_iter()
        .filter(|animal| animal.kind == AnimalKind::Fish)
        .find(|animal| {
            let at = BlockPosition(
                animal
                    .center_at(game.tick())
                    .map(|coordinate| coordinate.floor() as i32),
            );
            look_at(game, at, |game| {
                game.target_animal()
                    .is_some_and(|target| target.id == animal.id)
            })
        })
        .expect("a naturally spawned fish in reach");
    let spear = slot(game, Item::StoneFishingSpear);
    action(
        game,
        SurvivalAction::UseAnimal {
            id: fish.id,
            slot: spear,
        },
        "Fish caught - move close to pick up",
    );
    collect(game, fish.position, |stack| stack.item == Item::Fish);
    assert_eq!(count(game, Item::Fish), 1);
}

fn roast_catch(
    game: &mut Game,
    natural: &[(BlockPosition, BlockState)],
    bench: BlockPosition,
) -> BlockPosition {
    let site = natural
        .iter()
        .copied()
        .find_map(|(at, block)| {
            let fire = at.checked_offset([0, 1, 0]).unwrap();
            (matches!(block, content::DIRT | content::GRASS)
                && at.0[0].abs_diff(bench.0[0]) <= 3
                && at.0[2].abs_diff(bench.0[2]) <= 3
                && aim(game, at, true)
                && game.world().block(at) == Some(block)
                && game.world().block(fire) == Some(AIR))
            .then_some(fire)
        })
        .expect("an open dry spot for the campfire");
    let sticks = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item == Item::Stick && stack.count >= 3))
        .expect("three sticks of one type for the fire");
    action(game, SurvivalAction::Place(sticks), "Block placed");
    assert!(aim(game, site, false));
    mount_cooking_rack(game);
    let fuel = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item.is_raw_log()))
        .expect("harvested campfire fuel");
    action(game, SurvivalAction::Load(fuel), "Campfire fuel added");
    for (item, message) in [
        (Item::Bark, "Campfire tinder added"),
        (Item::FireDrill, "Campfire lit"),
        (Item::Fish, "Food placed on cooking rack"),
    ] {
        assert!(aim(game, site, false));
        let held = slot(game, item);
        action(game, SurvivalAction::Load(held), message);
    }
    for _ in 0..30 {
        let campfire = game.survival().unwrap().campfire(site).unwrap();
        if campfire
            .contents
            .iter()
            .flatten()
            .any(|stack| stack.item == Item::RoastedFish)
        {
            assert!(aim(game, site, false));
            let empty = game
                .survival()
                .unwrap()
                .inventory()
                .slots()
                .iter()
                .rposition(Option::is_none)
                .unwrap();
            action(game, SurvivalAction::Load(empty), "Food or water taken");
            return site;
        }
        advance(game, 20);
    }
    panic!("fish did not finish roasting on the self-built cooking rack");
}

fn open_naturally() -> Game {
    let mut game = Game::stone_age_world(1122);
    let start = BlockPosition(game.player().feet.map(|axis| axis.floor() as i32));
    eprintln!("new natural camp at {start:?}");
    let natural = nearby(&game, start);
    assert_eq!(count(&game, Item::CompressedBiscuit), 3);
    collect_materials(&mut game, &natural, 2, 1, 1);
    let pocket = CraftingStation::Player;
    craft(&mut game, pocket, Item::GrassCord);
    craft(&mut game, pocket, Item::CrudeStoneTool);

    let at = mine(
        &mut game,
        &natural,
        |s| content::log_item(s).is_some_and(Item::is_raw_log),
        Some(Item::CrudeStoneTool),
    );
    collect(&mut game, at, |stack| stack.item.is_raw_log());
    let log = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item.is_raw_log()))
        .expect("naturally harvested log");
    let ground = start.checked_offset([0, -1, 0]).unwrap();
    assert!(aim(&mut game, ground, true));
    action(&mut game, SurvivalAction::Place(log), "Block placed");
    process_log(&mut game, start);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .workbench_site,
        Some(start)
    );

    let wild = collect_seed(&mut game, &natural, CropKind::SpringOnion);
    collect_seed(&mut game, &natural, CropKind::Wheat);
    let scratch = Scratch::new();
    let mut store = WorldStore::open(&scratch.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert!(seed_slot(&game, CropKind::SpringOnion).is_some());
    assert_eq!(game.world().block(start), Some(content::CRAFTING_TABLE));

    collect_materials(&mut game, &natural, 4, 2, 3);
    for _ in 0..2 {
        craft(&mut game, pocket, Item::GrassCord);
    }
    let bench = CraftingStation::Table(start);
    for tool in [Item::Hoe, Item::StoneKnife] {
        assert!(aim(&mut game, start, false));
        craft(&mut game, bench, tool);
    }
    let at = mine(
        &mut game,
        &natural,
        |s| content::log_item(s).is_some_and(Item::is_raw_log),
        Some(Item::CrudeStoneTool),
    );
    collect(&mut game, at, |stack| stack.item.is_raw_log());
    let log = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .flatten()
        .find(|stack| stack.item.is_raw_log())
        .unwrap()
        .item;
    craft(&mut game, pocket, log.peeled_log().unwrap());
    assert!(aim(&mut game, start, false));
    craft(&mut game, bench, Item::Cup);
    assert_eq!(count(&game, Item::Cup), 2);

    let planted =
        [CropKind::SpringOnion, CropKind::Wheat].map(|crop| plant(&mut game, &natural, crop));
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    for (at, item) in planted.into_iter().zip([Item::SpringOnion, Item::Wheat]) {
        assert!(aim(&mut game, at, false));
        for _ in 0..140 {
            if game.survival().unwrap().crop_growth_at(at) == Some(1.0) {
                break;
            }
            let soil = at.checked_offset([0, -1, 0]).unwrap();
            if game
                .world()
                .block(soil)
                .and_then(content::farmland_moisture)
                .is_some_and(|moisture| moisture <= 2)
            {
                hand_water(&mut game, &natural, soil);
            }
            let player = game.survival().unwrap();
            if player.hydration() <= 10 || player.food() <= 10.0 {
                let biscuit = slot(&game, Item::CompressedBiscuit);
                action(
                    &mut game,
                    SurvivalAction::Eat(biscuit),
                    "Compressed biscuit eaten",
                );
            }
            advance(&mut game, 100);
        }
        assert_eq!(
            game.survival().unwrap().crop_growth_at(at),
            Some(1.0),
            "{item:?} at {at:?}"
        );
        assert!(aim(&mut game, at, false));
        let before = count(&game, item);
        action(
            &mut game,
            SurvivalAction::Mine(35),
            "Block mined - move close to pick up",
        );
        collect(&mut game, at, |stack| stack.item == item);
        assert!(
            count(&game, item) > before,
            "missing natural harvest {item:?}"
        );
    }
    if game.survival().unwrap().health() < 17.0 {
        let biscuit = slot(&game, Item::CompressedBiscuit);
        action(
            &mut game,
            SurvivalAction::Eat(biscuit),
            "Compressed biscuit eaten",
        );
    }
    collect_materials(&mut game, &natural, 6, 0, 1);
    for _ in 0..3 {
        craft(&mut game, pocket, Item::GrassCord);
    }
    while count(&game, Item::Stick) < 12 {
        if count(&game, Item::Lumber) < 2 {
            let log = harvest_log(&mut game, &natural);
            craft(&mut game, pocket, log.peeled_log().unwrap());
            craft(&mut game, pocket, Item::Lumber);
        }
        craft(&mut game, pocket, Item::Stick);
    }
    for gear in [Item::StoneFishingSpear, Item::FireDrill, Item::CookingRack] {
        assert!(aim(&mut game, start, false));
        craft(&mut game, bench, gear);
    }
    harvest_log(&mut game, &natural);
    catch_fish(&mut game);
    let fire = roast_catch(&mut game, &natural, start);
    store.save(&game).unwrap();
    let game = store.load().unwrap().unwrap();
    assert_eq!(count(&game, Item::RoastedFish), 1);
    let serving = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .flatten()
        .find(|stack| stack.item == Item::RoastedFish)
        .unwrap();
    assert!(serving.food_sources().unwrap().contains(&Some(Item::Fish)));
    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    assert!(progress.first_fish.is_some());
    assert_eq!(progress.first_hot_meal, Some(fire));

    eprintln!(
        "live workbench {start:?}, wild spring onion {wild:?}, harvests {planted:?}, campfire {fire:?}, tick {}",
        game.tick()
    );
    game
}

fn preserve_evidence(game: &Game, variable: &str) {
    if let Some(path) = std::env::var_os(variable) {
        WorldStore::open(std::path::Path::new(&path))
            .unwrap()
            .save(game)
            .unwrap();
    }
}

#[test]
fn natural_opening_reaches_kitchen_harvest_and_first_roasted_fish() {
    preserve_evidence(&open_naturally(), "CHEF_NATURAL_WORLD");
}

fn scout_crop(
    game: &Game,
    from: BlockPosition,
    crop: BlockState,
) -> Vec<(BlockPosition, BlockState)> {
    let center = from.split().0.coordinates();
    let terrain = game.terrain_preview().unwrap();
    let radius = if crop == content::WILD_WATERMELON {
        64
    } else {
        48
    };
    for ring in 0_i32..=radius {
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
    panic!("no natural {crop:?} within {radius} terrain columns of {from:?}");
}

#[test]
fn natural_culinary_garden_can_take_every_species_from_the_world() {
    // Start from the same seed as the kitchen route. Walk substitutes may
    // only move the observer. No item, crop, tool or terrain is injected.
    let initial = Game::stone_age_world(1122);
    let spawn = BlockPosition(initial.player().feet.map(|n| n.floor() as i32));
    let mut found = Vec::new();
    for crop in CropKind::ALL {
        let mut game = Game::restore(initial.snapshot()).unwrap();
        let wild = crop.blocks()[0];
        let at = (0..12)
            .find_map(|_| {
                let plants = scout_crop(&game, spawn, wild);
                let at = mine(&mut game, &plants, |s| s == wild, None);
                if crop == CropKind::Cotton {
                    collect(&mut game, at, |s| s.item == Item::CottonBoll);
                    if count(&game, Item::CottonBoll) == 0 {
                        return None;
                    }
                    craft(&mut game, CraftingStation::Player, Item::CottonLint);
                    assert_eq!(count(&game, Item::CottonLint), 1);
                }
                let planted = |s: content::Stack| match crop.planting_item() {
                    Item::Seeds => s.seed_line().is_some_and(|line| line.crop == crop),
                    item => s.item == item,
                };
                collect(&mut game, at, planted);
                game.survival()
                    .unwrap()
                    .inventory()
                    .slots()
                    .iter()
                    .flatten()
                    .copied()
                    .any(planted)
                    .then_some(at)
            })
            .unwrap_or_else(|| panic!("no seed: {crop:?}"));
        let [x, y, z] = at.0;
        eprintln!("HARVEST {crop:?} {x} {y} {z}");
        found.push(crop);
    }
    assert_eq!(found.len(), CropKind::ALL.len());
}
