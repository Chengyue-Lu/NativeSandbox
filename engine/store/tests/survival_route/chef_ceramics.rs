use super::super::super::{Scratch, action, advance, count, slot};
use super::super::collect_materials;
use super::{
    aim, clear_vegetation, collect, craft, empty_hand, look_at, make_wood_stock, mine, nearby,
    place, preserve_evidence, reach_leather_sieve, use_item,
};
use engine_core::{
    AIR, Action, BlockPosition, BlockState, CraftingStation, Game, InventorySlot, KILN_STRUCTURE,
    Motion, Outcome, SlotAction, StoneAgeTask, SurvivalAction,
    content::{self, FluidKind, Item},
    kitchen,
};
use engine_store::WorldStore;

#[path = "chef_hainan.rs"]
mod hainan;

struct NaturalKitchen {
    game: Game,
    basic: BlockPosition,
    advanced: BlockPosition,
    table: BlockPosition,
    stove: BlockPosition,
    sieve: BlockPosition,
    kiln: BlockPosition,
    pit: BlockPosition,
}

fn get_material(
    game: &mut Game,
    sources: &[(BlockPosition, BlockState)],
    matches: impl Fn(BlockState) -> bool,
    item: Item,
    target: u16,
) {
    for _ in 0..target.saturating_mul(2) {
        if count(game, item) >= target {
            return;
        }
        let before = count(game, item);
        let at = mine(game, sources, &matches, None);
        collect(game, at, |stack| stack.item == item);
        if count(game, item) == before {
            collect_nearby_drop(game, at, item, before);
        }
    }
    assert!(
        count(game, item) >= target,
        "natural stock short of {item:?}"
    );
}

pub(super) fn collect_nearby_drop(game: &mut Game, at: BlockPosition, item: Item, previous: u16) {
    // The loose clay can settle against a riverbed step. Approach from its clear side.
    for _ in 0..3 {
        let drop = game
            .survival()
            .unwrap()
            .drops()
            .iter()
            .copied()
            .filter(|drop| drop.stack.item == item)
            .min_by_key(|drop| {
                (0..3)
                    .map(|i| (drop.position.0[i] - at.0[i]).pow(2))
                    .sum::<i32>()
            });
        let Some(drop) = drop else { break };
        let [x, y, z] = drop.center();
        for dy in [0.1, 0.55, 1.35, -0.65] {
            for [dx, dz] in [
                [0.0, 0.0],
                [0.7, 0.0],
                [0.0, 0.7],
                [-0.7, 0.0],
                [0.0, -0.7],
                [0.7, 0.7],
                [-0.7, 0.7],
                [0.7, -0.7],
                [-0.7, -0.7],
            ] {
                if game.review_pose([x + dx, y + dy, z + dz], 0.0, 0.0).is_ok() {
                    advance(game, 4);
                    if count(game, item) > previous {
                        return;
                    }
                }
            }
        }
    }
    eprintln!(
        "left {item:?} near {at:?}, feet {:?}, nearby drops {:?}",
        game.player().feet,
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .filter(|drop| (0..3)
                .map(|i| drop.position.0[i].abs_diff(at.0[i]))
                .sum::<u32>()
                <= 8)
            .map(|drop| (drop.stack.item, drop.center()))
            .collect::<Vec<_>>()
    );
}

fn refill_cup(game: &mut Game, river: &[(BlockPosition, BlockState)]) {
    if count(game, Item::WaterCup) != 0 {
        return;
    }
    let found = river.iter().copied().find(|&(at, block)| {
        FluidKind::at(block) == Some(FluidKind::Water)
            && look_at(game, at, |game| game.water_target() == Some(at))
    });
    assert!(found.is_some(), "quiet river water must be reachable");
    use_item(game, Item::Cup, "Cup filled");
}

fn store_opening_goods(
    game: &mut Game,
    land: &[(BlockPosition, BlockState)],
    sieve: BlockPosition,
) {
    make_wood_stock(game, land, 4, 0);
    craft(game, CraftingStation::Player, Item::WoodenBox);
    let at = sieve.checked_offset([1, 0, 0]).unwrap();
    place(game, at, Item::WoodenBox);
    assert!(aim(game, at, false));
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(at))]
        )
        .outcomes,
        [Outcome::ChestOpened(at)]
    );
    for item in [
        Item::Seeds,
        Item::SpringOnion,
        Item::LongStraw,
        Item::Cornflower,
        Item::TreeCutting,
        Item::Beef,
        Item::RawBeefSteak,
    ] {
        while count(game, item) != 0 {
            let before = count(game, item);
            let bag = slot(game, item);
            action(
                game,
                SurvivalAction::Inventory {
                    station: CraftingStation::WoodenBox(at),
                    action: SlotAction::Quick(InventorySlot::Bag(bag)),
                },
                "",
            );
            assert!(count(game, item) < before, "box needs room for {item:?}");
        }
    }
    action(game, SurvivalAction::CloseChest(at), "");
}

fn screen(game: &mut Game, sieve: BlockPosition, input: Item, output: Item, quantity: u16) {
    for _ in 0..quantity {
        let before = count(game, output);
        assert!(aim(game, sieve, false));
        let selected = slot(game, input);
        let held = Motion {
            held_slot: Some(selected),
            use_held: true,
            ..Motion::default()
        };
        assert_eq!(
            game.step(held, &[Action::Survival(SurvivalAction::Load(selected))])
                .outcomes,
            [Outcome::SurvivalMessage("筛分中")]
        );
        for _ in 0..30 {
            game.step(held, &[]);
        }
        collect(game, sieve, |stack| stack.item == output);
        assert_eq!(count(game, output), before + 1, "screening {input:?}");
    }
}

fn wait_for(game: &mut Game, description: &str, chunks: u16, ready: impl Fn(&Game) -> bool) {
    for _ in 0..chunks {
        if ready(game) {
            return;
        }
        let player = game.survival().unwrap();
        if player.hydration() <= 10 || player.food() <= 10.0 {
            let food = slot(game, Item::CompressedBiscuit);
            action(game, SurvivalAction::Eat(food), "Compressed biscuit eaten");
        }
        advance(game, 100);
    }
    assert!(
        ready(game),
        "timed out waiting for {description} at tick {}",
        game.tick()
    );
}

fn nearby_patch(
    game: &mut Game,
    reference: BlockPosition,
    radius: i32,
    width: i32,
    height: i32,
) -> BlockPosition {
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            let [x, y, z] = reference.0;
            let base = BlockPosition([x + dx, y, z + dz]);
            if game
                .review_pose(
                    [
                        x as f32 + dx as f32 + 0.5,
                        y as f32 + 5.0,
                        z as f32 + dz as f32 + 0.5,
                    ],
                    0.0,
                    0.0,
                )
                .is_err()
            {
                continue;
            }
            let usable = (0..width).all(|xx| {
                (0..height).all(|zz| {
                    let floor = base.checked_offset([xx, -1, zz]).unwrap();
                    game.world()
                        .block(floor)
                        .is_some_and(|s| matches!(s, content::GRASS | content::DIRT))
                        && (0..3).all(|dy| {
                            let at = base.checked_offset([xx, dy, zz]).unwrap();
                            game.world()
                                .block(at)
                                .is_some_and(|s| s == AIR || content::is_plant(s))
                        })
                })
            });
            if usable {
                return base;
            }
        }
    }
    panic!("missing natural {width}×{height} ground near {reference:?}");
}

fn charcoal(
    game: &mut Game,
    reference: BlockPosition,
    timber: &[(BlockPosition, BlockState)],
) -> BlockPosition {
    let yard = nearby_patch(game, reference, 9, 3, 3);
    let pit = yard.checked_offset([1, -1, 1]).unwrap();
    if game
        .world()
        .block(yard.checked_offset([1, 0, 1]).unwrap())
        .is_some_and(content::is_plant)
    {
        let plant = yard.checked_offset([1, 0, 1]).unwrap();
        assert!(aim(game, plant, false));
        let empty = empty_hand(game);
        action(
            game,
            SurvivalAction::Mine(empty),
            "Block mined - move close to pick up",
        );
    }
    assert!(aim(game, pit, true));
    let empty = empty_hand(game);
    action(
        game,
        SurvivalAction::Mine(empty),
        "Block mined - move close to pick up",
    );
    collect(game, pit, |stack| stack.item == Item::Dirt);
    load_charcoal_pit(game, pit, timber);
    pit
}

fn load_charcoal_pit(game: &mut Game, pit: BlockPosition, timber: &[(BlockPosition, BlockState)]) {
    load_charcoal_pit_with(game, pit, timber, |game| {
        let player = game.survival().unwrap();
        if player.hydration() <= 10 || player.food() <= 10.0 {
            let food = slot(game, Item::CompressedBiscuit);
            action(game, SurvivalAction::Eat(food), "Compressed biscuit eaten");
        }
    });
}

fn load_charcoal_pit_with(
    game: &mut Game,
    pit: BlockPosition,
    timber: &[(BlockPosition, BlockState)],
    mut provision: impl FnMut(&mut Game),
) {
    let below = pit.checked_offset([0, -1, 0]).unwrap();
    let previous = count(game, Item::Charcoal);

    let raw_logs = |game: &Game| {
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .flatten()
            .filter(|stack| stack.item.is_raw_log())
            .map(|stack| stack.count)
            .sum::<u16>()
    };
    let mut stock = raw_logs(game);
    for _ in 0..8 {
        if stock >= 4 {
            break;
        }
        let tree = mine(
            game,
            timber,
            |s| content::log_item(s).is_some_and(Item::is_raw_log),
            Some(Item::StoneAxe),
        );
        collect(game, tree, |stack| stack.item.is_raw_log());
        if raw_logs(game) == stock {
            let drop = game
                .survival()
                .unwrap()
                .drops()
                .iter()
                .filter(|drop| drop.stack.item.is_raw_log())
                .min_by_key(|drop| {
                    drop.position
                        .0
                        .into_iter()
                        .zip(tree.0)
                        .map(|(p, q)| p.abs_diff(q))
                        .sum::<u32>()
                })
                .copied();
            if let Some(drop) = drop {
                let previous = count(game, drop.stack.item);
                collect_nearby_drop(game, drop.position, drop.stack.item, previous);
            }
        }
        stock = raw_logs(game);
    }
    assert!(stock >= 4, "could not gather four logs for {pit:?}");
    for index in 0..4 {
        assert!(aim(game, if index == 0 { below } else { pit }, index == 0));
        let selected = game
            .survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .position(|stack| stack.is_some_and(|s| s.item.is_raw_log()))
            .unwrap();
        action(
            game,
            SurvivalAction::Load(selected),
            if index == 0 {
                "First log added to the charcoal pit"
            } else {
                "Log loaded in the charcoal pit"
            },
        );
    }
    for (item, message) in [
        (Item::Bark, "已装入引火物"),
        (Item::FireDrill, "Pit lit - cover it with dirt"),
        (Item::Dirt, "Charcoal pit covered"),
    ] {
        assert!(aim(game, pit, false));
        use_item(game, item, message);
    }
    let cooled = |game: &Game| {
        game.survival()
            .unwrap()
            .charcoal_pit(pit, game.world())
            .is_some_and(|view| view.status == "Cool - right-click to remove the cover")
    };
    for _ in 0..130 {
        if cooled(game) {
            break;
        }
        provision(game);
        advance(game, 100);
    }
    assert!(cooled(game), "charcoal pit did not cool");
    assert!(aim(game, pit, false));
    let empty = empty_hand(game);
    action(game, SurvivalAction::Load(empty), "Cover soil reclaimed");
    let empty = empty_hand(game);
    action(game, SurvivalAction::Load(empty), "Charcoal collected");
    assert_eq!(count(game, Item::Charcoal), previous + 4);
    eprintln!(
        "took four charcoal from the dug pit at {pit:?}, tick {}",
        game.tick()
    );
}

fn face_kiln(game: &mut Game, core: BlockPosition) {
    let [x, y, z] = core.0.map(|i| i as f32);
    game.review_pose([x + 0.5, y - 1.0, z - 2.1], std::f32::consts::PI, -0.04)
        .unwrap();
    assert_eq!(game.aim().map(|hit| hit.block), Some(core), "kiln mouth");
}

fn build_kiln(game: &mut Game, base: BlockPosition) -> BlockPosition {
    let core = base.checked_offset([1, 1, 1]).unwrap();
    let mut cells: Vec<_> = KILN_STRUCTURE.blueprint().cells().collect();
    cells.sort_by_key(|&([_, y, _], _)| y);
    for (delta, state) in cells {
        let at = core.checked_offset(delta).unwrap();
        if state == content::KILN_CORE {
            let support = core.checked_offset([0, -1, 0]).unwrap();
            assert!(look_at(game, support, |g| {
                let [dx, _, dz] = g.player().direction();
                dz > dx.abs()
                    && g.aim()
                        .is_some_and(|hit| hit.block.checked_offset(hit.face) == Some(core))
            }));
            let item = slot(game, Item::KilnCore);
            action(game, SurvivalAction::Place(item), "Block placed");
            assert_eq!(game.world().block(core), Some(content::KILN_CORE));
        } else {
            place(game, at, Item::WetAdobe);
        }
    }
    core
}

fn ignite_kiln(game: &mut Game, core: BlockPosition) {
    for (item, message) in [
        (Item::Charcoal, "Kiln fuel loaded"),
        (Item::Bark, "Kiln tinder loaded"),
        (Item::FireDrill, "Kiln lit"),
    ] {
        face_kiln(game, core);
        use_item(game, item, message);
    }
}

fn install_first_kitchen(
    game: &mut Game,
    advanced: BlockPosition,
    natural: &[(BlockPosition, BlockState)],
) -> (BlockPosition, BlockPosition) {
    collect_materials(game, natural, 10, 0, 0);
    while count(game, Item::GrassCord) < 5 {
        craft(game, CraftingStation::Player, Item::GrassCord);
    }
    make_wood_stock(game, natural, 12, 0);
    let station = CraftingStation::AdvancedTable(advanced);
    for item in [
        Item::KitchenTable,
        Item::KitchenCounter,
        Item::KitchenPrepBoard,
        Item::KitchenStove,
        Item::KitchenBoilingPot,
    ] {
        assert!(aim(game, advanced, false));
        craft(game, station, item);
    }
    assert_eq!(count(game, Item::FiredBrick), 0);
    assert_eq!(count(game, Item::CeramicPot), 0);

    let pad = nearby_patch(game, advanced, 10, 4, 4);
    let table = pad.checked_offset([1, 0, 1]).unwrap();
    for delta in [[0, 0, 1], [0, 0, -1], [-1, 0, 0], [1, 0, 0]] {
        clear_vegetation(game, table.checked_offset(delta).unwrap());
    }
    place(game, table, Item::KitchenTable);
    let drawer = kitchen::Kitchen::from_part(table, game.world().block(table).unwrap())
        .and_then(|kitchen| kitchen.drawer())
        .unwrap();
    let [dx, _, dz] = std::array::from_fn(|i| drawer.0[i] - table.0[i]);
    let counter = table.checked_offset([-dx, 0, -dz]).unwrap();
    let board = counter.checked_offset([0, 1, 0]).unwrap();
    let stove = table.checked_offset([-dz, 0, dx]).unwrap();
    place(game, counter, Item::KitchenCounter);
    place(game, board, Item::KitchenPrepBoard);
    place(game, stove, Item::KitchenStove);
    assert!(aim(game, stove, false));
    use_item(game, Item::KitchenBoilingPot, "已装上厨房煮锅");
    for fixture in [board, stove] {
        assert_eq!(
            kitchen::Connection::from_fixture(game.world(), fixture).owner(),
            Some(table)
        );
    }
    (table, stove)
}

fn reach_connected_kitchen() -> NaturalKitchen {
    let (mut game, sieve) = reach_leather_sieve();
    let bench = game
        .survival()
        .unwrap()
        .stone_age_progress()
        .unwrap()
        .workbench_site
        .unwrap();
    let shore = nearby(&game, BlockPosition([12, 21, 18]));
    let land = nearby(&game, bench);
    store_opening_goods(&mut game, &land, sieve);
    get_material(&mut game, &shore, |s| s == content::CLAY, Item::Clay, 5);
    get_material(&mut game, &shore, |s| s == content::SAND, Item::Sand, 10);
    get_material(
        &mut game,
        &land,
        |s| matches!(s, content::DIRT | content::GRASS),
        Item::Dirt,
        7,
    );
    screen(&mut game, sieve, Item::Sand, Item::SievedSand, 10);
    screen(&mut game, sieve, Item::Clay, Item::SievedClay, 5);
    eprintln!(
        "screened sand and clay on the natural sieve at tick {}",
        game.tick()
    );

    make_wood_stock(&mut game, &land, 6, 0);
    let pocket = CraftingStation::Player;
    for _ in 0..6 {
        refill_cup(&mut game, &shore);
        assert!(
            aim(&mut game, bench, false),
            "return with the full cup to dry land"
        );
        craft(&mut game, pocket, Item::WetAdobe);
    }
    craft(&mut game, pocket, Item::KilnCore);
    craft(&mut game, pocket, Item::WetPot);
    for _ in 0..3 {
        craft(&mut game, pocket, Item::WetBrick);
    }
    eprintln!(
        "formed the shell, pot and six brick blanks at tick {}",
        game.tick()
    );

    let yard = nearby_patch(&mut game, sieve, 11, 4, 6);
    let kiln_base = yard.checked_offset([0, 0, 2]).unwrap();
    let core = build_kiln(&mut game, kiln_base);
    let pot_ground = yard.checked_offset([3, 0, 0]).unwrap();
    place(&mut game, pot_ground, Item::WetPot);
    let bricks = [
        [0, 0, 0],
        [2, 0, 0],
        [3, 0, 1],
        [3, 0, 2],
        [3, 0, 3],
        [3, 0, 4],
    ]
    .map(|delta| yard.checked_offset(delta).unwrap());
    for &at in &bricks {
        place(&mut game, at, Item::WetBrick);
    }
    let pit = charcoal(&mut game, sieve, &land);
    let back = core.checked_offset([0, 0, 1]).unwrap();
    face_kiln(&mut game, core);
    wait_for(&mut game, "dried small-kiln shell and blanks", 60, |g| {
        g.world().block(back) == Some(content::DRY_ADOBE)
            && g.world().block(pot_ground) == Item::DryPot.block()
            && bricks
                .iter()
                .all(|&at| g.world().block(at) == Item::DryBrick.block())
    });
    ignite_kiln(&mut game, core);
    wait_for(&mut game, "fired and cooled small-kiln shell", 100, |g| {
        g.world().block(back) == Some(content::FIRED_ADOBE)
            && g.survival()
                .unwrap()
                .kiln_at(core, g.world())
                .is_some_and(|kiln| kiln.status == "Ready for a dry vessel or bricks")
    });
    eprintln!(
        "set the natural kiln shell at {core:?}, tick {}",
        game.tick()
    );
    let blanks = std::iter::once((pot_ground, Item::DryPot))
        .chain(bricks.into_iter().map(|at| (at, Item::DryBrick)));
    for (at, input) in blanks {
        assert!(aim(&mut game, at, false));
        let hand = empty_hand(&game);
        action(
            &mut game,
            SurvivalAction::Mine(hand),
            "Block mined - move close to pick up",
        );
        collect(&mut game, at, |stack| stack.item == input);
    }
    assert_eq!(count(&game, Item::DryPot), 1);
    assert_eq!(count(&game, Item::DryBrick), 6);
    face_kiln(&mut game, core);
    use_item(&mut game, Item::DryPot, "Dry vessel loaded");
    ignite_kiln(&mut game, core);
    advance(&mut game, 2_000);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_pottery
            .is_none()
    );
    wait_for(&mut game, "first cooled ceramic pot", 200, |g| {
        g.survival()
            .unwrap()
            .kiln_at(core, g.world())
            .is_some_and(|view| view.status == "Batch ready to take")
    });
    face_kiln(&mut game, core);
    let empty = empty_hand(&game);
    action(
        &mut game,
        SurvivalAction::Load(empty),
        "Ceramic vessel taken",
    );
    assert_eq!(count(&game, Item::CeramicPot), 1);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_pottery,
        Some(core)
    );
    assert!(
        !game
            .survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .complete()
    );
    for (load, completed) in [(4, 4), (2, 6)] {
        face_kiln(&mut game, core);
        for _ in 0..load {
            use_item(&mut game, Item::DryBrick, "Dry brick loaded");
        }
        ignite_kiln(&mut game, core);
        wait_for(&mut game, "first common bricks", 200, |g| {
            g.survival()
                .unwrap()
                .kiln_at(core, g.world())
                .is_some_and(|kiln| kiln.status == "Batch ready to take")
        });
        face_kiln(&mut game, core);
        let hand = empty_hand(&game);
        action(&mut game, SurvivalAction::Load(hand), "Fired bricks taken");
        assert_eq!(count(&game, Item::FiredBrick), completed);
        assert!(
            game.survival()
                .unwrap()
                .stone_age_progress()
                .unwrap()
                .complete()
        );
    }
    assert!(aim(&mut game, bench, false));
    craft(
        &mut game,
        CraftingStation::Table(bench),
        Item::AdvancedWorkbench,
    );
    let next = nearby_patch(&mut game, bench, 5, 1, 1);
    place(&mut game, next, Item::AdvancedWorkbench);
    assert!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .achieved(StoneAgeTask::KilnBuilt)
    );
    assert!(
        game.world()
            .block(next)
            .is_some_and(content::is_advanced_workbench)
    );
    preserve_evidence(&game, "CHEF_CERAMICS_WORLD");
    eprintln!(
        "natural pot and four remaining bricks, advanced table {next:?}, tick {}",
        game.tick()
    );

    let (table, stove) = install_first_kitchen(&mut game, next, &land);
    store.save(&game).unwrap();
    let game = store.load().unwrap().unwrap();
    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    assert_eq!(progress.first_chef_connection, Some(table));
    assert_eq!(
        kitchen::Connection::from_fixture(game.world(), stove).owner(),
        Some(table)
    );
    eprintln!(
        "self-built kitchen {table:?} and stew unit {stove:?}, tick {}",
        game.tick()
    );
    NaturalKitchen {
        game,
        basic: bench,
        advanced: next,
        table,
        stove,
        sieve,
        kiln: core,
        pit,
    }
}

#[test]
fn natural_ceramics_builds_the_advanced_workbench_and_connected_kitchen() {
    preserve_evidence(&reach_connected_kitchen().game, "CHEF_CONNECTED_WORLD");
}
