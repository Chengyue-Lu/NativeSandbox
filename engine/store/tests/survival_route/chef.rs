#[path = "chef_banquet.rs"]
mod banquet;
#[path = "chef_execution.rs"]
mod execution;
#[path = "chef_gallery.rs"]
mod gallery;
#[path = "chef_inputs.rs"]
mod inputs;
#[path = "chef_storage.rs"]
mod physical_storage;
#[path = "chef_routes.rs"]
mod routes;
#[path = "chef_samples.rs"]
mod samples;
pub(crate) use inputs::start_prep;
use inputs::*;
#[path = "chef_work.rs"]
pub(super) mod workstations;
use super::{Scratch, action, advance, count, slot};
use engine_core::{
    AIR, Action, BlockPosition, ControlAction, CraftingStation, Game, InventorySlot, Motion,
    Outcome, SECTION_BLOCKS, SlotAction, SurvivalAction,
    content::{DIRT, Item, Stack},
    kitchen::{self, Action as Cook, Area, Beat, Gesture, Mode, Quality, Recipe},
};
use engine_store::WorldStore;
use kitchen::{Process as P, WorkAction as W};
use workstations::*;

fn camp() -> Game {
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    // The fixed lab has no terrain preview to fill missing pages. Keeping
    // distant generated sections would leave a gap overhead and suppress sky.
    snapshot.sections.clear();
    let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    mode["vitals"]["spawn"] = serde_json::json!([8, 1, 8]);
    snapshot.survival = Some(serde_json::from_value(mode).unwrap());
    snapshot.player.feet = [8.5, 1.0, 8.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[BlockPosition([x, 0, z]).split().1.offset()] = DIRT;
        }
    }
    snapshot
        .sections
        .insert(BlockPosition([0; 3]).split().0, blocks);
    Game::restore(snapshot).unwrap()
}

fn give(game: &mut Game, item: Item, count: u16) {
    let result = game.step(
        Motion::default(),
        &[Action::Control(ControlAction::GiveDirectItem {
            item,
            count,
        })],
    );
    assert_eq!(result.outcomes, [Outcome::Control(Ok(item.label()))]);
}

#[track_caller]
fn aim_down(game: &mut Game, at: BlockPosition) {
    let [x, y, z] = at.0.map(|v| v as f32);
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [x + 0.5, y + 2.2, z + 0.75];
    snapshot.player.yaw = 0.0;
    snapshot.player.pitch = -1.5;
    snapshot.player.horizontal_motion = [0.0; 2];
    snapshot.player.vertical_speed = 0.0;
    *game = Game::restore(snapshot).unwrap_or_else(|reason| {
        panic!("could not aim at {at:?} on tick {}: {reason}", game.tick())
    });
    assert_eq!(game.aim().unwrap().block, at);
}

fn place(game: &mut Game, at: BlockPosition, item: Item) {
    if item == Item::KitchenBoilingPot {
        place(game, at, Item::KitchenStove);
        give(game, item, 1);
        aim_down(game, at);
        let hand = slot(game, item);
        action(game, SurvivalAction::Load(hand), "已装上厨房煮锅");
        return;
    }
    give(game, item, 1);
    aim_down(game, at.checked_offset([0, -1, 0]).unwrap());
    let selected = slot(game, item);
    action(game, SurvivalAction::Place(selected), "Block placed");
}

fn kitchen(game: &mut Game) -> (BlockPosition, BlockPosition) {
    let at = BlockPosition([7, 1, 7]);
    place(game, at, Item::KitchenTable);
    let table = kitchen::Kitchen::from_part(at, game.world().block(at).unwrap()).unwrap();
    let side = if table.drawer().unwrap().0[0] < at.0[0] {
        1
    } else {
        -1
    };
    let counter = at.checked_offset([side, 0, 0]).unwrap();
    place(game, counter, Item::KitchenCounter);
    let board = counter.checked_offset([0, 1, 0]).unwrap();
    place(game, board, Item::KitchenPrepBoard);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_chef_connection,
        Some(at)
    );
    (at, board)
}

pub(super) fn operation(game: &mut Game, at: BlockPosition, event: Cook, message: &str) {
    action(game, SurvivalAction::Chef { at, action: event }, message);
}

pub(super) fn fill_spice_rack(game: &mut Game, at: BlockPosition, item: Item) {
    transfer_spice(game, at, InventorySlot::Bag(slot(game, item)));
}

pub(super) fn take_spice(game: &mut Game, at: BlockPosition, item: Item) {
    let rack = game
        .survival()
        .unwrap()
        .chef_spice_rack(game.world(), at)
        .unwrap();
    let index = rack
        .slots()
        .iter()
        .position(|cell| cell.is_some_and(|stack| stack.item == item))
        .expect("remaining batch in the spice rack");
    transfer_spice(game, at, InventorySlot::Container(index));
    assert!(count(game, item) > 0);
}

fn open_spice_rack(game: &mut Game, at: BlockPosition) -> (BlockPosition, engine_core::Player) {
    let rack = game
        .survival()
        .unwrap()
        .chef_spice_rack(game.world(), at)
        .unwrap()
        .position;
    let (_, facing) = kitchen::Fixture::decode(game.world().block(rack).unwrap()).unwrap();
    let [x, y, z] = rack.0.map(|coordinate| coordinate as f32 + 0.5);
    let [dx, _, dz] = facing.front().map(|axis| axis as f32);
    let mut snapshot = game.snapshot();
    let previous = snapshot.player.clone();
    let distance = 1.15;
    snapshot.player.feet = [x + dx * distance, y - 0.5, z + dz * distance];
    snapshot.player.yaw = (-dx).atan2(dz);
    snapshot.player.pitch = (y - 0.2 - snapshot.player.eye()[1]).atan2(distance - 0.49);
    snapshot.player.vertical_speed = 0.0;
    snapshot.player.horizontal_motion = [0.0; 2];
    *game = Game::restore(snapshot).unwrap();
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(rack))]
        )
        .outcomes,
        [Outcome::ChestOpened(rack)]
    );
    (rack, previous)
}

#[test]
fn glass_bottling_consumes_only_real_rack_stock_and_returns_each_cup() {
    let mut game = camp();
    let (table, _) = kitchen(&mut game);
    install_spice_rack(&mut game, table);
    give(&mut game, Item::GlassBottle, 1);
    give(&mut game, Item::PeanutOil, 2);
    fill_spice_rack(&mut game, table, Item::PeanutOil);
    let (rack, _) = open_spice_rack(&mut game, table);
    let station = CraftingStation::ChefStorage(rack, kitchen::Fixture::SpiceRack);
    let click = |s| SurvivalAction::Inventory {
        station,
        action: SlotAction::Click(s, false),
    };
    let idx = slot(&game, Item::GlassBottle);
    let before = count(&game, Item::Cup);
    action(&mut game, click(InventorySlot::Bag(idx)), "");
    action(&mut game, click(InventorySlot::Container(0)), "");
    assert_eq!(count(&game, Item::Cup), before + 2);
    let poured = game.survival().unwrap().crafting().cursor().unwrap();
    assert_eq!(poured.item, Item::BottledPeanutOil);
    assert_eq!(poured.seasoning_units(), Some(16));
    action(&mut game, click(InventorySlot::Container(0)), "");
    action(&mut game, SurvivalAction::CloseChest(rack), "");
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(
        game.survival().unwrap().output_bin(rack).unwrap().slots()[0],
        Some(poured)
    );
    for item in [
        Item::BottledLightVinegar,
        Item::BottledSoySauce,
        Item::BottledAgedVinegar,
        Item::BottledRiceWine,
        Item::BottledAnimalOil,
    ] {
        give(&mut game, item, 1);
        fill_spice_rack(&mut game, table, item);
    }
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        WorldStore::open(&dir.join("Glass-spices.sqlite3"))
            .unwrap()
            .save(&game)
            .unwrap();
    }
}

fn transfer_spice(game: &mut Game, at: BlockPosition, source: InventorySlot) {
    let (rack, previous) = open_spice_rack(game, at);
    action(
        game,
        SurvivalAction::Inventory {
            station: CraftingStation::ChefStorage(rack, kitchen::Fixture::SpiceRack),
            action: SlotAction::Quick(source),
        },
        "",
    );
    action(game, SurvivalAction::CloseChest(rack), "");
    let mut snapshot = game.snapshot();
    snapshot.player = previous;
    *game = Game::restore(snapshot).unwrap();
}

fn install_spice_rack(game: &mut Game, at: BlockPosition) {
    let connection = kitchen::Connection::scan(game.world(), at);
    if connection.spice_position(game.world()).is_some() {
        return;
    }
    let rack = connection
        .pantries
        .iter()
        .copied()
        .chain(std::iter::once(at))
        .flat_map(|origin| {
            [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
                .into_iter()
                .filter_map(move |d| origin.checked_offset(d))
        })
        .find(|&at| game.world().block(at) == Some(AIR))
        .expect("reachable open slot beside kitchen");
    place(game, rack, Item::KitchenSpiceRack);
    assert_eq!(
        kitchen::Connection::scan(game.world(), at).spice_position(game.world()),
        Some(rack)
    );
}

#[test]
fn chosen_vinegar_spends_one_measure_only_at_dipping_sauce_after_poaching_and_cutting() {
    let mut game = camp();
    let (table, _) = kitchen(&mut game);
    place(
        &mut game,
        table.checked_offset([0, 0, 1]).unwrap(),
        Item::KitchenBoilingPot,
    );
    let recipe = Recipe::WhiteCutChicken;
    supply_order(&mut game, table, recipe);
    give(&mut game, Item::AgedRiceVinegar, 1);
    let bag_slot = slot(&game, Item::AgedRiceVinegar);
    operation(
        &mut game,
        table,
        Cook::Put {
            bag_slot,
            area: Area::Seasoning,
        },
        "请从调味架正面补货",
    );
    fill_spice_rack(&mut game, table, Item::AgedRiceVinegar);

    let rack = game
        .survival()
        .unwrap()
        .chef_spice_rack(game.world(), table)
        .unwrap()
        .position;
    let amount = |game: &Game, target| {
        game.survival()
            .unwrap()
            .output_bin(rack)
            .unwrap()
            .slots()
            .iter()
            .flatten()
            .filter(|stack| stack.item == target)
            .map(|stack| u16::from(stack.seasoning_units().unwrap()) * stack.count)
            .sum::<u16>()
    };
    let aged_slot = game
        .survival()
        .unwrap()
        .output_bin(rack)
        .unwrap()
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item == Item::AgedRiceVinegar))
        .unwrap();
    let choose = Cook::ChooseSeasoning {
        at: table,
        rack,
        slot: aged_slot,
    };
    operation(&mut game, table, choose, "已选用调料，随对应工序投入");
    operation(&mut game, table, choose, "已取消选用调料");
    assert_eq!(amount(&game, Item::AgedRiceVinegar), 8);
    assert_eq!(amount(&game, Item::LightRiceVinegar), 8);

    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let output = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&output).unwrap();
        WorldStore::open(&output.join("spice-rack.sqlite3"))
            .unwrap()
            .save(&game)
            .unwrap();
    }
    operation(&mut game, table, choose, "已选用调料，随对应工序投入");
    let check = |g: &Game| {
        assert_eq!(amount(g, Item::LightRiceVinegar), 8);
        assert_eq!(amount(g, Item::AgedRiceVinegar), 8);
    };
    check(&game);
    run_task(&mut game, table, P::Poach);
    check(&game);
    cut(&mut game, table, Item::ChickenLeg, kitchen::CutStyle::Slice);
    check(&game);
    run_task(&mut game, table, P::Sauce);
    let selected = game.survival().unwrap().output_bin(rack).unwrap().slots()[aged_slot].unwrap();
    assert_eq!(selected.item, Item::AgedRiceVinegar);
    assert_eq!(selected.seasoning_units(), Some(7));
    assert_eq!(amount(&game, Item::LightRiceVinegar), 8);
    run_task(&mut game, table, P::ChickenPlate);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let game = store.load().unwrap().unwrap();
    assert_eq!(amount(&game, Item::AgedRiceVinegar), 7);
    assert_eq!(amount(&game, Item::LightRiceVinegar), 8);
}

fn prepare_cut(
    game: &mut Game,
    table: BlockPosition,
    board: BlockPosition,
    lane: usize,
    variation: Variant,
) {
    operation(
        game,
        table,
        Cook::LoadCut { at: board, lane },
        "食材已放到切配板",
    );
    let view = game
        .survival()
        .unwrap()
        .chef_room(table)
        .unwrap()
        .board(board)
        .unwrap();
    let style =
        if matches!(variation, Variant::BothDiced) && view.piece.unwrap().item == Item::Tomato {
            kitchen::CutStyle::Dice
        } else {
            view.expected.unwrap()
        };
    operation(
        game,
        table,
        Cook::SelectCut {
            at: board,
            lane,
            style,
        },
        style.label(),
    );
    operation(
        game,
        table,
        Cook::StartCut {
            at: board,
            lane,
            assisted: false,
        },
        "切配开始",
    );
}
fn strike_cut(game: &mut Game, at: BlockPosition, board: BlockPosition, lane: usize) {
    loop {
        let view = game
            .survival()
            .unwrap()
            .chef_room(at)
            .unwrap()
            .board(board)
            .unwrap();
        if view.ready {
            break;
        }
        let rhythm = view.rhythm.unwrap();
        let time = rhythm.next_ms().unwrap_or(rhythm.finish_ms());
        let wait = (time / 50).saturating_sub(game.tick());
        advance(game, wait as u16);
        if rhythm.next_ms().is_some() {
            operation(
                game,
                at,
                Cook::Operate {
                    lane,
                    at: board,
                    beat: Beat::Cut,
                    gesture: Gesture::Key,
                    sub_tick_ms: 0,
                },
                "落刀",
            );
        } else {
            advance(game, 1);
        }
    }
}

#[test]
fn a_connected_kitchen_resumes_the_same_meat_wrap_and_records_actual_service() {
    let mut game = camp();
    let (at, board) = kitchen(&mut game);
    for (item, area) in [
        (Item::Flatbread, Area::Staging),
        (Item::RoastedMeat, Area::Staging),
        (Item::Cabbage, Area::Staging),
    ] {
        give(&mut game, item, 1);
        let bag_slot = slot(&game, item);
        operation(&mut game, at, Cook::Put { bag_slot, area }, "");
    }
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let output = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&output).unwrap();
        WorldStore::open(&output.join("two-cuts.sqlite3"))
            .unwrap()
            .save(&game)
            .unwrap();
    }
    load_cut(&mut game, at, board, Item::RoastedMeat);
    cut_button(&mut game, at, board, false);
    strike_cut(&mut game, at, board, 0);
    assert_eq!(
        game.survival()
            .unwrap()
            .chef_progress()
            .dish(Recipe::MeatWrap)
            .cooked,
        0
    );

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    let ready = game
        .survival()
        .unwrap()
        .chef_room(at)
        .unwrap()
        .board(board)
        .unwrap();
    assert!(ready.ready);
    assert_eq!(ready.piece.unwrap().item, Item::RoastedMeat);
    operation(
        &mut game,
        at,
        Cook::TakeCut { at: board, lane: 0 },
        "切配件已收好",
    );
    load_cut(&mut game, at, board, Item::Cabbage);
    cut_button(&mut game, at, board, false);
    assert_eq!(
        game.survival()
            .unwrap()
            .chef_room(at)
            .unwrap()
            .board(board)
            .unwrap()
            .piece
            .unwrap()
            .item,
        Item::Cabbage
    );
    strike_cut(&mut game, at, board, 0);
    operation(
        &mut game,
        at,
        Cook::TakeCut { at: board, lane: 0 },
        "切配件已收好",
    );
    assert_eq!(
        game.survival()
            .unwrap()
            .chef_preparations(game.world(), at)
            .len(),
        2
    );
    run_task(&mut game, at, P::Wrap);
    assert_eq!(
        job(&game, at, at).serving().unwrap().kitchen_quality(),
        Some(Quality::Good)
    );
    collect(&mut game, at, at);
    assert_eq!(count(&game, Item::MeatWrap), 1);
    if let Some(dir) = std::env::var_os("CHEF_ACCEPTANCE_DIR") {
        let output = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&output).unwrap();
        let mut snapshot = game.snapshot();
        snapshot.player.feet = [7.5, 1.0, 9.9];
        snapshot.player.yaw = 0.0;
        snapshot.player.pitch = -0.24;
        snapshot.player.vertical_speed = 0.0;
        snapshot.player.horizontal_motion = [0.0; 2];
        let view = Game::restore(snapshot).unwrap();
        WorldStore::open(&output.join("first-kitchen.sqlite3"))
            .unwrap()
            .save(&view)
            .unwrap();
    }
    let cooked = game
        .survival()
        .unwrap()
        .chef_progress()
        .dish(Recipe::MeatWrap);
    assert_eq!(cooked.cooked, 1);
    assert_eq!(cooked.eaten, 0);
    assert_eq!(
        game.survival().unwrap().inventory().slots()[slot(&game, Item::MeatWrap)]
            .map(|stack: Stack| stack.item),
        Some(Item::MeatWrap)
    );
}

pub(super) fn train(game: &mut Game, at: BlockPosition, technique: kitchen::Technique) {
    use kitchen::Technique::*;
    let start = game.tick();
    let conn = game.survival().unwrap().chef_connection(game.world(), at);
    let site = std::iter::once(at)
        .chain(conn.devices.iter().map(|dev| dev.at))
        .find(|&p| conn.practice_at(p) == Some(technique))
        .unwrap_or_else(|| panic!("no local {technique:?} practice at {at:?}"));
    operation(
        game,
        at,
        Cook::BeginPractice {
            at: site,
            cut: (technique == Cutting).then_some(kitchen::CutStyle::Dice),
        },
        "已开始独立练习",
    );
    let actions: Vec<(u64, Beat, Gesture)> = match technique {
        Cutting => kitchen::CutStyle::Dice
            .beats()
            .iter()
            .map(|t| t / 50)
            .map(|i| (i, Beat::Cut, Gesture::Key))
            .collect(),
        Assembly => vec![
            (
                3,
                Beat::Arrange,
                Gesture::Drop {
                    point: [500, 500],
                    zone: 1,
                },
            ),
            (27, Beat::Press, Gesture::Press { held_ms: 1250 }),
        ],
        Heat => vec![
            (2, Beat::HeatMedium, Gesture::Key),
            (40, Beat::HeatLow, Gesture::Key),
            (80, Beat::Take, Gesture::Key),
        ],
        Turning => (0..4)
            .map(|i| (80 + i * 30, Beat::Turn, Gesture::Key))
            .collect(),
    };
    let n = actions.len();
    for (index, (time, beat, gesture)) in actions.into_iter().enumerate() {
        let ticks = start.saturating_add(time).saturating_sub(game.tick());
        advance(game, ticks as u16);
        operation(
            game,
            at,
            Cook::Practice {
                beat,
                gesture,
                sub_tick_ms: 0,
            },
            if index + 1 == n {
                "已掌握这项技法"
            } else {
                ""
            },
        );
    }
    assert!(game.survival().unwrap().chef_progress().mastered(technique));
}

fn supply_order(game: &mut Game, at: BlockPosition, recipe: Recipe) {
    let definition = recipe.definition();
    if definition
        .needs
        .iter()
        .any(|need| need.measure == kitchen::Measure::Seasoning)
    {
        install_spice_rack(game, at);
    }
    for (index, ingredient) in definition.needs.iter().enumerate() {
        let variety = usize::from(recipe == Recipe::SeasonalFruitPlate && index == 1);
        let item = if recipe == Recipe::SweetSourFish
            && ingredient.options.contains(&Item::AgedRiceVinegar)
        {
            Item::AgedRiceVinegar
        } else {
            ingredient.options[variety]
        };
        let area = match ingredient.measure {
            kitchen::Measure::Piece => Area::Staging,
            kitchen::Measure::Seasoning => Area::Seasoning,
        };
        let amount = match ingredient.measure {
            kitchen::Measure::Piece => ingredient.count,
            kitchen::Measure::Seasoning => {
                let already_stocked = game
                    .survival()
                    .unwrap()
                    .chef_spice_rack(game.world(), at)
                    .map_or(0, |rack| {
                        rack.slots()
                            .iter()
                            .flatten()
                            .filter(|stack| ingredient.options.contains(&stack.item))
                            .map(|stack| u16::from(stack.seasoning_units().unwrap()) * stack.count)
                            .sum()
                    });
                ingredient
                    .count
                    .saturating_sub(already_stocked)
                    .div_ceil(u16::from(kitchen::seasoning_capacity(item).unwrap()))
            }
        };
        if amount == 0 {
            continue;
        }
        let produced = matches!(
            item,
            Item::ChickenLeg
                | Item::ChickenStock
                | Item::CookedRice
                | Item::BoiledEgg
                | Item::LightRiceVinegar
                | Item::BeefPatty
                | Item::BurgerSauce
                | Item::Bread
        );
        let is_representative = matches!(
            recipe,
            Recipe::HainanChickenRice | Recipe::Burger | Recipe::SushiPlatter
        );
        let prepared = matches!(
            item,
            Item::RisenDough
                | Item::DriedFruit
                | Item::HalfRisenDough
                | Item::Tofu
                | Item::PorkRibs
                | Item::LeanPork
                | Item::PorkBelly
                | Item::BeefBrisket
                | Item::CleanedWholeFish
        ) || recipe == Recipe::LanzhouBeefNoodles
            && matches!(item, Item::BeefStock | Item::RoastedMeat)
            || recipe == Recipe::PickledCabbageFish && item == Item::FishMeat;
        if is_representative && produced
            || !is_representative && definition.perfect_ms.is_some() && prepared
        {
            assert!(count(game, item) >= amount, "missing prepared {item:?}");
        } else {
            give(game, item, amount);
        }
        if area == Area::Seasoning {
            fill_spice_rack(game, at, item);
            continue;
        }
        for _ in 0..amount {
            let bag_slot = game
                .survival()
                .unwrap()
                .inventory()
                .slots()
                .iter()
                .position(|s| s.is_some_and(|s| s.item == item && ingredient.accepts(s)))
                .unwrap();
            operation(game, at, Cook::Put { bag_slot, area }, "");
        }
    }
    if let Some(item) = definition.vessel {
        give(game, item, 1);
        let bag_slot = slot(game, item);
        operation(
            game,
            at,
            Cook::Put {
                bag_slot,
                area: Area::Staging,
            },
            "",
        );
    }
    for lane in definition.lanes {
        if lane.site.fixture().is_some_and(|kind| {
            matches!(
                kind,
                kitchen::Fixture::Stew | kitchen::Fixture::Oven | kitchen::Fixture::Grill
            )
        }) {
            give(game, Item::Charcoal, 1);
            let bag_slot = slot(game, Item::Charcoal);
            operation(
                game,
                at,
                Cook::Put {
                    bag_slot,
                    area: Area::Staging,
                },
                "",
            );
        }
    }
}

pub(super) fn cook_order(
    game: &mut Game,
    at: BlockPosition,
    recipe: Recipe,
    mode: Mode,
    start_after: [u64; 4],
) {
    play_challenge(game, at, recipe, mode, start_after, Variant::AsWritten);
}
#[derive(Clone, Copy)]
enum Variant {
    AsWritten,
    MixEarly,
    BothDiced,
    HideApple,
    LateSplash,
    LateFinish(u16),
}
fn play_challenge(
    game: &mut Game,
    at: BlockPosition,
    recipe: Recipe,
    mode: Mode,
    start_after: [u64; 4],
    variation: Variant,
) {
    if recipe == Recipe::Burger
        && mode == Mode::Challenge
        && let Some(path) = std::env::var_os("CHEF_BATCH5_BURGER_PLAN_WORLD")
    {
        WorldStore::open(std::path::Path::new(&path))
            .unwrap()
            .save(game)
            .unwrap();
    }
    let opened_at = game.tick();
    begin(game, at, recipe, mode);
    let now = game.survival().unwrap().chef_room(at).unwrap();
    let lanes: Vec<_> = now.stations().map(|(i, pos, _)| (i, pos)).collect();
    let mut ordinal = vec![0u8; lanes.len()];
    for _ in 0..80 {
        let Some(room) = game.survival().unwrap().chef_room(at) else {
            panic!("cook room disappeared");
        };
        if room.served().is_some() {
            break;
        }
        let (i, pos, prompt, target) = lanes
            .iter()
            .filter_map(|&(i, pos)| {
                let prompt = room.prompt(i)?;
                if prompt.needs_other_lane {
                    return None;
                }
                let start = if recipe == Recipe::OilSplashedNoodles && i == 4 {
                    300
                } else {
                    start_after.get(i).copied().unwrap_or(0)
                };
                let earliest = (opened_at + start)
                    .max(game.tick())
                    .max(room.ready_at(i).unwrap_or(0).div_ceil(50));
                let due = room
                    .board(pos)
                    .and_then(|v| v.rhythm)
                    .map(|clock| clock.next_ms().unwrap_or(clock.finish_ms()))
                    .or(prompt.due_ms);
                let when = due.map_or(earliest, |a| (a / 50).max(earliest));
                Some((i, pos, prompt, when))
            })
            .min_by_key(|(_, _, _, when)| *when)
            .expect("pending recipe step");
        let ticks = target.saturating_sub(game.tick());
        advance(game, ticks as u16);
        if prompt.beat == Beat::Cut {
            let v = game
                .survival()
                .unwrap()
                .chef_room(at)
                .unwrap()
                .board(pos)
                .unwrap();
            if let Some(clock) = v.rhythm {
                if clock.next_ms().is_some() {
                    operation(
                        game,
                        at,
                        Cook::Operate {
                            lane: i,
                            at: pos,
                            beat: Beat::Cut,
                            gesture: Gesture::Key,
                            sub_tick_ms: 0,
                        },
                        "落刀",
                    );
                } else {
                    advance(game, 1);
                }
            } else if !v.ready {
                prepare_cut(game, at, pos, i, variation);
            }
            if game
                .survival()
                .unwrap()
                .chef_room(at)
                .unwrap()
                .board(pos)
                .unwrap()
                .ready
            {
                operation(game, at, Cook::TakeCut { at: pos, lane: i }, "已收起切配件");
            }
            continue;
        }
        if game
            .survival()
            .unwrap()
            .chef_room(at)
            .unwrap()
            .heat(pos)
            .is_some_and(|heat| heat.waiting_for_load)
        {
            operation(
                game,
                at,
                Cook::LoadHeat { at: pos, lane: i },
                "已放入本工序用料",
            );
        }
        if prompt.beat == Beat::Serve
            && let Variant::LateFinish(ticks) = variation
        {
            advance(game, ticks);
        }
        if matches!(variation, Variant::LateSplash)
            && recipe == Recipe::OilSplashedNoodles
            && prompt.beat == Beat::Add
        {
            advance(game, 60);
        }
        let gesture = match prompt.beat {
            Beat::Mix if matches!(variation, Variant::MixEarly) => Gesture::MixAll,
            Beat::Cut => Gesture::Key,
            Beat::Press => Gesture::Press { held_ms: 1250 },
            Beat::Arrange => {
                let zone =
                    if recipe == Recipe::FruitCake && !matches!(variation, Variant::HideApple) {
                        [0, 2, 1][ordinal[i] as usize]
                    } else {
                        (ordinal[i] + u8::from(recipe == Recipe::CenturyEggTofu)) % 3
                    };
                ordinal[i] += 1;
                Gesture::Drop {
                    point: [[200, 500, 800][usize::from(zone)], 500],
                    zone,
                }
            }
            _ => Gesture::Key,
        };
        let outcomes = game
            .step(
                Motion::default(),
                &[Action::Survival(SurvivalAction::Chef {
                    at,
                    action: Cook::Operate {
                        lane: i,
                        at: pos,
                        beat: prompt.beat,
                        gesture,
                        sub_tick_ms: 0,
                    },
                })],
            )
            .outcomes;
        assert!(
            matches!(
                &outcomes[..],
                [Outcome::SurvivalMessage("完成一步" | "料理出餐")]
            ),
            "{recipe:?} {prompt:?} {outcomes:?}"
        );
    }
}

#[test]
fn staging_one_click_transfers_only_missing_food_and_can_be_retried() {
    let mut game = camp();
    let (table, _) = kitchen(&mut game);
    let prepare = Cook::StageMissing {
        recipe: Recipe::MeatWrap,
        use_prepared: false,
        portions: 2,
    };
    for (item, quantity) in [
        (Item::Flatbread, 3),
        (Item::RoastedMeat, 3),
        (Item::Cabbage, 1),
        (Item::Bowl, 1),
        (Item::Charcoal, 1),
    ] {
        give(&mut game, item, quantity);
    }
    let bag_slot = slot(&game, Item::Flatbread);
    operation(
        &mut game,
        table,
        Cook::Put {
            bag_slot,
            area: Area::Staging,
        },
        "",
    );
    operation(&mut game, table, prepare, "已转移可用食材，暂存还未备齐");
    assert_eq!(count(&game, Item::Flatbread), 1);
    assert_eq!(count(&game, Item::RoastedMeat), 1);
    assert_eq!(count(&game, Item::Cabbage), 0);
    assert_eq!(count(&game, Item::Bowl), 1);
    assert_eq!(count(&game, Item::Charcoal), 1);
    operation(&mut game, table, prepare, "材料不足或暂存已满");
    give(&mut game, Item::Cucumber, 2);
    operation(&mut game, table, prepare, "已补齐所选份数的食材");
    operation(&mut game, table, prepare, "暂存里的食材已经备齐");
    let slots = game
        .survival()
        .unwrap()
        .chef_staging_slots(game.world(), table);
    let staged = |item| {
        slots
            .iter()
            .flatten()
            .filter(|stack| stack.item == item)
            .map(|stack| stack.count)
            .sum::<u16>()
    };
    assert_eq!(staged(Item::Flatbread), 2);
    assert_eq!(staged(Item::RoastedMeat), 2);
    assert_eq!(staged(Item::Cabbage), 1);
    assert_eq!(staged(Item::Cucumber), 1);
    assert_eq!(count(&game, Item::Cucumber), 1);

    for ingredient in [
        Item::Potato,
        Item::Carrot,
        Item::Apple,
        Item::Tomato,
        Item::Egg,
        Item::ChickenLeg,
    ] {
        give(&mut game, ingredient, 1);
        let bag_slot = slot(&game, ingredient);
        operation(
            &mut game,
            table,
            Cook::Put {
                bag_slot,
                area: Area::Staging,
            },
            "",
        );
    }
    give(&mut game, Item::BakedPotato, 1);
    assert!(
        game.survival()
            .unwrap()
            .chef_staging_slots(game.world(), table)
            .iter()
            .all(Option::is_some)
    );
    operation(
        &mut game,
        table,
        Cook::StageMissing {
            recipe: Recipe::MashedPotatoes,
            use_prepared: false,
            portions: 1,
        },
        "材料不足或暂存已满",
    );
    assert_eq!(count(&game, Item::BakedPotato), 1);
}

#[test]
fn staging_adds_drawers_in_link_order_and_ignores_cabinets() {
    let mut game = camp();
    let (table, _) = kitchen(&mut game);
    let drawer = kitchen::Kitchen::from_part(table, game.world().block(table).unwrap())
        .unwrap()
        .drawer()
        .unwrap();
    let read = |game: &Game| {
        game.survival()
            .unwrap()
            .chef_staging_slots(game.world(), table)
    };
    assert_eq!(read(&game).len(), 10);
    give(&mut game, Item::Carrot, 1);
    let bag_slot = slot(&game, Item::Carrot);
    operation(
        &mut game,
        table,
        Cook::Put {
            bag_slot,
            area: Area::Staging,
        },
        "",
    );
    let carrot = |game: &Game| game.survival().unwrap().output_bin(drawer).unwrap().slots()[0];
    assert_eq!(read(&game)[0], carrot(&game));
    assert_eq!(carrot(&game).unwrap().item, Item::Carrot);

    let bridge = table.checked_offset([0, 0, -1]).unwrap();
    let far = table.checked_offset([0, 0, -2]).unwrap();
    let left = far.checked_offset([-1, 0, 0]).unwrap();
    place(&mut game, bridge, Item::KitchenCounter);
    place(&mut game, far, Item::KitchenCounterDrawer);
    assert_eq!(read(&game).len(), 15);
    place(&mut game, left, Item::KitchenCounterDrawer);
    assert_eq!(read(&game).len(), 20);
    for offset in [1, 2] {
        place(
            &mut game,
            far.checked_offset([offset, 0, 0]).unwrap(),
            Item::KitchenCabinet,
        );
        assert_eq!(read(&game).len(), 20);
    }
    let attached = game
        .survival()
        .unwrap()
        .chef_connection(game.world(), table);
    assert_eq!(
        attached.staging_positions(game.world()),
        [drawer, far, left]
    );
    let external = left;
    let (_, facing) = kitchen::Fixture::decode(game.world().block(external).unwrap()).unwrap();
    let [x, y, z] = external.0.map(|coordinate| coordinate as f32 + 0.5);
    let [dx, _, dz] = facing.front().map(|axis| axis as f32);
    let mut snapshot = game.snapshot();
    let distance = 1.15;
    snapshot.player.feet = [x + dx * distance, y - 0.5, z + dz * distance];
    snapshot.player.yaw = (-dx).atan2(dz);
    snapshot.player.pitch = (y - snapshot.player.eye()[1]).atan2(distance);
    snapshot.player.vertical_speed = 0.0;
    snapshot.player.horizontal_motion = [0.0; 2];
    game = Game::restore(snapshot).unwrap();
    give(&mut game, Item::Tomato, 1);
    assert_eq!(game.aim().unwrap().block, external);
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(external))]
        )
        .outcomes,
        [Outcome::ChestOpened(external)]
    );
    let tomato = slot(&game, Item::Tomato);
    action(
        &mut game,
        SurvivalAction::Inventory {
            station: CraftingStation::ChefStorage(external, kitchen::Fixture::Drawer),
            action: SlotAction::Quick(InventorySlot::Bag(tomato)),
        },
        "",
    );
    action(&mut game, SurvivalAction::CloseChest(external), "");
    assert_eq!(read(&game)[15].unwrap().item, Item::Tomato);
    assert_eq!(count(&game, Item::Tomato), 0);

    aim_down(&mut game, bridge);
    let empty = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(Option::is_none)
        .unwrap();
    action(
        &mut game,
        SurvivalAction::Mine(empty),
        "Block mined - move close to pick up",
    );
    assert_eq!(read(&game).len(), 10);
    assert_eq!(
        game.survival()
            .unwrap()
            .output_bin(external)
            .unwrap()
            .slots()[0]
            .unwrap()
            .item,
        Item::Tomato
    );

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(read(&game).len(), 10);
    place(&mut game, bridge, Item::KitchenCounter);
    assert_eq!(read(&game)[15].unwrap().item, Item::Tomato);
    aim_down(&mut game, table);
    operation(
        &mut game,
        table,
        Cook::Take {
            area: Area::Staging,
            slot: 15,
        },
        "",
    );
    assert!(read(&game)[15].is_none());
    assert!(
        game.survival()
            .unwrap()
            .output_bin(external)
            .unwrap()
            .slots()[0]
            .is_none()
    );
    assert_eq!(count(&game, Item::Tomato), 1);
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let output = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&output).unwrap();
        WorldStore::open(&output.join("staging-drawers.sqlite3"))
            .unwrap()
            .save(&game)
            .unwrap();
    }
}

#[test]
fn replication_requires_personal_perfect_and_keeps_its_clock_and_queue_across_reopen() {
    let mut game = camp();
    let (table, board) = kitchen(&mut game);
    let recipe = Recipe::SushiPlatter;
    let supply_sushi = |game: &mut Game| {
        give(game, Item::CookedRice, 1);
        give(game, Item::BoiledEgg, 1);
        give(game, Item::LightRiceVinegar, 1);
        supply_order(game, table, recipe);
    };
    train(&mut game, table, kitchen::Technique::Cutting);
    train(&mut game, table, kitchen::Technique::Assembly);
    let begin = |portions| Cook::BeginBatch {
        recipe,
        mode: Mode::Replica,
        use_prepared: false,
        portions,
        sub_tick_ms: 0,
    };
    let remaining = |game: &Game| {
        game.survival()
            .unwrap()
            .chef_room(table)
            .unwrap()
            .replication()
    };
    let credit = |game: &Game| game.survival().unwrap().chef_progress().dish(recipe);
    let serving = |game: &Game| game.survival().unwrap().chef_room(table).unwrap().served();

    give(&mut game, Item::SushiPlatter, 1);
    supply_sushi(&mut game);
    operation(&mut game, table, begin(2), "自动制作需要本人该菜的完美成绩");
    let outlet = daily(&mut game, table, recipe);
    collect(&mut game, table, outlet);
    operation(&mut game, table, begin(2), "自动制作需要本人该菜的完美成绩");
    supply_sushi(&mut game);
    cook_order(&mut game, table, recipe, Mode::Challenge, [0, 20, 80, 0]);
    operation(&mut game, table, Cook::Collect, "");
    assert_eq!(credit(&game).cooked, 2);

    supply_sushi(&mut game);
    operation(&mut game, table, begin(2), "开始料理");
    let (start, _) = remaining(&game).unwrap();
    let perfect = credit(&game).best_perfect_ms.unwrap();
    let standard = (u64::from(perfect) * 125).div_ceil(100_000) * 1_000;
    assert!((standard - 50..=standard).contains(&start));
    advance(&mut game, 80);
    let (progressed, working) = remaining(&game).unwrap();
    assert_eq!(start - progressed, 4_000);
    assert!(working);

    aim_down(&mut game, board);
    let empty = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(Option::is_none)
        .unwrap();
    let blocked = "挑战或代工正在使用这件厨具";
    let detach = inputs::take_tool(&game, board);
    action(&mut game, detach, blocked);
    action(&mut game, SurvivalAction::Mine(empty), blocked);
    assert!(remaining(&game).unwrap().1);
    assert_eq!(
        kitchen::Fixture::at(game.world(), board),
        Some(kitchen::Fixture::Board)
    );
    // An external loss of the tool must still pause the queue until reconnection.
    let mut broken = game.snapshot();
    let (section, cell) = board.split();
    broken.sections.get_mut(&section).unwrap()[cell.offset()] = AIR;
    game = Game::restore(broken).unwrap();
    advance(&mut game, 1);
    let (paused, working) = remaining(&game).unwrap();
    assert!(!working);
    advance(&mut game, 500);
    assert_eq!(remaining(&game), Some((paused, false)));

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(remaining(&game), Some((paused, false)));
    place(&mut game, board, Item::KitchenPrepBoard);
    let (left, _) = remaining(&game).unwrap();
    advance(&mut game, (left.div_ceil(50) - 1) as u16);
    assert!(serving(&game).is_none());
    advance(&mut game, 1);
    assert_eq!(
        serving(&game).unwrap().kitchen_quality(),
        Some(Quality::Good)
    );
    assert_eq!(credit(&game).cooked, 3);
    advance(&mut game, 500);
    assert_eq!(credit(&game).cooked, 3);

    aim_down(&mut game, table);
    operation(
        &mut game,
        table,
        Cook::Collect,
        "已取一份，备齐余下用料即可继续",
    );
    operation(
        &mut game,
        table,
        Cook::ResumeBatch,
        "暂存栏缺少需要的可用食材",
    );
    supply_sushi(&mut game);
    operation(&mut game, table, Cook::ResumeBatch, "开始下一份");
    advance(&mut game, standard.div_ceil(50) as u16);
    assert_eq!(
        serving(&game).unwrap().kitchen_quality(),
        Some(Quality::Good)
    );
    assert_eq!(credit(&game).cooked, 4);
    assert!(credit(&game).first_perfect);
    assert_eq!(credit(&game).best_perfect_ms, Some(perfect));
}

#[test]
fn practice_counts_whole_manual_gold_groups_independently_of_learning() {
    use kitchen::Technique::Cutting;
    let mut game = camp();
    let (table, board) = kitchen(&mut game);
    let reading = |game: &Game| {
        let progress = game.survival().unwrap().chef_progress();
        (
            progress.mastered(Cutting),
            progress.proficiency(Cutting),
            progress.fluent(Cutting),
        )
    };
    let start = game.tick();
    operation(
        &mut game,
        table,
        Cook::BeginPractice {
            at: board,
            cut: Some(kitchen::CutStyle::Dice),
        },
        "已开始独立练习",
    );
    for (index, time) in kitchen::CutStyle::Dice
        .beats()
        .iter()
        .map(|t| t / 50)
        .enumerate()
    {
        let time = time + if index == 2 { 5 } else { 0 };
        let ticks = (start + time).saturating_sub(game.tick());
        advance(&mut game, ticks as u16);
        operation(
            &mut game,
            table,
            Cook::Practice {
                beat: Beat::Cut,
                gesture: Gesture::Key,
                sub_tick_ms: 0,
            },
            if index == 3 {
                "已掌握这项技法"
            } else {
                ""
            },
        );
    }
    // The third beat arrived 250 ms late. Passing the lesson does not count this group.
    assert_eq!(reading(&game), (true, 0, false));
    for expected in [1, 2, 3, 3] {
        train(&mut game, table, Cutting);
        assert_eq!(reading(&game), (true, expected, expected == 3));
    }

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    assert_eq!(reading(&reopened), (true, 3, true));
}

#[test]
fn the_single_stove_chicken_rice_can_be_cooked_on_first_use_with_heat_qualification() {
    let mut game = camp();
    let (table, _) = kitchen(&mut game);
    let stove = table.checked_offset([0, 0, 1]).unwrap();
    place(&mut game, stove, Item::KitchenBoilingPot);
    for (item, count) in [
        (Item::WhiteCutChicken, 1),
        (Item::Rice, 1),
        (Item::ChickenStock, 2),
        (Item::Charcoal, 1),
    ] {
        give(&mut game, item, count);
        let bag_slot = slot(&game, item);
        operation(
            &mut game,
            table,
            Cook::QuickPut {
                bag_slot,
                area: Area::Staging,
            },
            "",
        );
    }
    let recipe = Recipe::HainanChickenRice;
    let begin = |mode| Cook::Begin {
        recipe,
        mode,
        use_prepared: true,
        sub_tick_ms: 0,
    };
    operation(
        &mut game,
        table,
        work(table, W::Load(P::PreparedRice)),
        "请先完成菜谱所需技法练习",
    );
    train(&mut game, table, kitchen::Technique::Heat);
    operation(
        &mut game,
        table,
        begin(Mode::Challenge),
        "完美挑战需要双灶现做",
    );
    load(&mut game, table, stove, P::RiceInStock);
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let output = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&output).unwrap();
        WorldStore::open(&output.join("single-stove.sqlite3"))
            .unwrap()
            .save(&game)
            .unwrap();
    }
    assert_eq!(
        job(&game, table, stove)
            .items()
            .iter()
            .map(|s| s.item)
            .collect::<Vec<_>>(),
        [Item::Rice, Item::ChickenStock, Item::ChickenStock]
    );
    assert_eq!(drawer_count(&game, table, Item::WhiteCutChicken), 1);
    assert_eq!(job(&game, table, stove).remaining_ms(), 0);
    finish_task(&mut game, table, stove);
    operation(
        &mut game,
        table,
        work(stove, W::Collect),
        "备料已留在本厨房",
    );
    run_task(&mut game, table, P::PreparedRice);
    let result = job(&game, table, table).serving().unwrap();
    assert_eq!(result.item, Item::HainanChickenRice);
    assert_eq!(result.kitchen_quality(), Some(Quality::Good));
    collect(&mut game, table, table);
    assert_eq!(count(&game, Item::DinnerPlate), 0);
    assert_eq!(count(&game, Item::HainanChickenRice), 1);
}

#[test]
fn first_service_and_subsequent_dishes_use_the_same_regular_workflow() {
    let mut game = camp();
    let (table, _) = kitchen(&mut game);
    let recipe = Recipe::SushiPlatter;
    for technique in [kitchen::Technique::Cutting, kitchen::Technique::Assembly] {
        train(&mut game, table, technique);
    }
    let restock = |game: &mut Game| {
        for item in [Item::CookedRice, Item::BoiledEgg, Item::LightRiceVinegar] {
            if count(game, item) == 0 {
                give(game, item, 1);
            }
        }
        supply_order(game, table, recipe);
    };
    restock(&mut game);
    for serving_no in 1..=2 {
        let outlet = daily(&mut game, table, recipe);
        let serving = job(&game, table, outlet).serving().unwrap();
        assert_eq!(serving.kitchen_quality(), Some(Quality::Good));
        assert_eq!(serving.plate_layout(), Some([2, 0, 1]));
        collect(&mut game, table, outlet);
        let record = game.survival().unwrap().chef_progress().dish(recipe);
        assert_eq!(record.cooked, serving_no);
        assert!(!record.first_perfect);
        if serving_no == 1 {
            let at = BlockPosition([7, 1, 11]);
            place(&mut game, at, Item::KitchenDiningTable);
            aim_down(&mut game, at);
            let from = slot(&game, Item::SushiPlatter);
            action(&mut game, SurvivalAction::Load(from), "料理已摆上餐桌");
            let mut scene = game.snapshot();
            let mut mode = serde_json::to_value(scene.survival.take().unwrap()).unwrap();
            mode["food"] = serde_json::json!(1);
            mode["saturation"] = serde_json::json!(0);
            scene.survival = Some(serde_json::from_value(mode).unwrap());
            game = Game::restore(scene).unwrap();
            banquet::save_demo(&game, "Plated-full", [7.5, 2.5, 13.2], -0.74);
            aim_down(&mut game, at);
            action(
                &mut game,
                SurvivalAction::Dining {
                    at,
                    command: kitchen::DiningAction::Eat,
                },
                "已享用一份，桌上还剩一份",
            );
            let file = Scratch::new();
            let mut store = WorldStore::open(&file.0).unwrap();
            store.save(&game).unwrap();
            game = store.load().unwrap().unwrap();
            assert_eq!(
                game.survival()
                    .unwrap()
                    .table_food_at(at)
                    .unwrap()
                    .plate_layout(),
                Some([2, 0, 1])
            );
            assert!(
                game.survival()
                    .unwrap()
                    .table_food_at(at)
                    .unwrap()
                    .half_serving()
            );
            banquet::save_demo(&game, "Plated-half", [7.5, 2.5, 13.2], -0.74);
            aim_down(&mut game, at);
            action(
                &mut game,
                SurvivalAction::Dining {
                    at,
                    command: kitchen::DiningAction::Take,
                },
                "已从餐桌取回料理",
            );
            let taken = game.survival().unwrap().inventory().slots()
                [slot(&game, Item::SushiPlatter)]
            .unwrap();
            assert!(taken.half_serving());
            assert_eq!(taken.plate_layout(), Some([2, 0, 1]));
            restock(&mut game);
        }
    }
}

#[test]
fn three_representative_recipes_use_one_kitchen_and_store_actual_challenge_results() {
    let mut game = camp();
    let (at, board) = kitchen(&mut game);
    let drawer = kitchen::Kitchen::from_part(at, game.world().block(at).unwrap())
        .unwrap()
        .drawer()
        .unwrap();
    let units = [
        (
            at.checked_offset([0, 0, -1]).unwrap(),
            Item::KitchenBoilingPot,
        ),
        (
            at.checked_offset([0, 0, 1]).unwrap(),
            Item::KitchenBoilingPot,
        ),
        (drawer.checked_offset([0, 0, 1]).unwrap(), Item::KitchenOven),
        (
            drawer.checked_offset([0, 0, -1]).unwrap(),
            Item::KitchenStove,
        ),
    ];
    for (position, item) in units {
        place(&mut game, position, item);
    }
    let grill = units[3].0;
    give(&mut game, Item::KitchenFryingPan, 1);
    aim_down(&mut game, grill);
    let held = slot(&game, Item::KitchenFryingPan);
    action(&mut game, SurvivalAction::Load(held), "已安装煎烤附件");
    for technique in kitchen::Technique::ALL {
        train(&mut game, at, technique);
    }
    prepare_representative_inputs(&mut game, at, board, [units[0].0, units[2].0]);
    for recipe in [
        Recipe::HainanChickenRice,
        Recipe::SushiPlatter,
        Recipe::Burger,
    ] {
        supply_order(&mut game, at, recipe);
        samples::sample_world(&game, at, recipe);
        let schedule = match recipe {
            Recipe::HainanChickenRice => [0, 40, 410, 540],
            Recipe::SushiPlatter => [0, 20, 80, 0],
            _ => [0, 80, 420, 735],
        };
        cook_order(&mut game, at, recipe, Mode::Challenge, schedule);
        let room = game.survival().unwrap().chef_room(at).unwrap();
        assert_eq!(
            room.served().unwrap().kitchen_quality(),
            Some(Quality::Perfect),
            "{recipe:?}"
        );
        operation(&mut game, at, Cook::Collect, "");
        let credit = game.survival().unwrap().chef_progress().dish(recipe);
        assert_eq!(credit.cooked, 1);
        assert!(credit.first_perfect);
        assert!(
            credit
                .best_ms
                .is_some_and(|ms| ms <= recipe.definition().perfect_ms.unwrap())
        );
    }
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        // Photograph the actual three servings without removing the originals
        // from the subsequent challenge-interruption regression.
        let mut scene = Game::restore(game.snapshot()).unwrap();
        for (x, item) in [
            (6, Item::HainanChickenRice),
            (7, Item::SushiPlatter),
            (8, Item::Burger),
        ] {
            let table = BlockPosition([x, 1, 11]);
            place(&mut scene, table, Item::KitchenDiningTable);
            aim_down(&mut scene, table);
            let held = slot(&scene, item);
            action(&mut scene, SurvivalAction::Load(held), "料理已摆上餐桌");
        }
        assert_eq!(scene.survival().unwrap().chef_displays().count(), 3);
        let mut camera = scene.snapshot();
        camera.player.feet = [7.5, 2.3, 14.1];
        camera.player.yaw = 0.0;
        camera.player.pitch = -0.55;
        camera.player.vertical_speed = 0.0;
        let scene = Game::restore(camera).unwrap();
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        WorldStore::open(&dir.join("served-table.sqlite3"))
            .unwrap()
            .save(&scene)
            .unwrap();
    }
    give(&mut game, Item::Beef, 1);
    make_patty(&mut game, BlockPosition([4, 2, 6]), board);
    bake_chef_bread(&mut game, at, units[2].0);
    supply_order(&mut game, at, Recipe::Burger);
    begin(&mut game, at, Recipe::Burger, Mode::Challenge);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    let reopened_room = reopened.survival().unwrap().chef_room(at).unwrap();
    assert!(reopened_room.recipe().is_none());
    assert_eq!(
        reopened
            .survival()
            .unwrap()
            .chef_staging_slots(reopened.world(), at)
            .iter()
            .flatten()
            .filter(|stack| stack.item == Item::DinnerPlate)
            .map(|stack| stack.count)
            .sum::<u16>(),
        1
    );
    assert_eq!(
        reopened
            .survival()
            .unwrap()
            .chef_progress()
            .dish(Recipe::Burger)
            .cooked,
        1
    );

    for item in [Item::HainanChickenRice, Item::SushiPlatter, Item::Burger] {
        assert_eq!(count(&reopened, item), 1);
    }
}

#[test]
fn all_daily_recipes_can_be_served_in_one_connected_kitchen() {
    let mut game = camp();
    let (table, _) = kitchen(&mut game);
    let drawer = kitchen::Kitchen::from_part(table, game.world().block(table).unwrap())
        .unwrap()
        .drawer()
        .unwrap();
    let stove = table.checked_offset([0, 0, -1]).unwrap();
    let grill = drawer.checked_offset([0, 0, -1]).unwrap();
    let counter = drawer.checked_offset([0, 0, 1]).unwrap();
    for (site, item) in [
        (stove, Item::KitchenBoilingPot),
        (grill, Item::KitchenStove),
        (counter, Item::KitchenCounter),
        (
            counter.checked_offset([0, 1, 0]).unwrap(),
            Item::KitchenRollingBoard,
        ),
        (
            stove.checked_offset([0, 1, 0]).unwrap(),
            Item::KitchenSteamer,
        ),
    ] {
        place(&mut game, site, item);
    }
    give(&mut game, Item::KitchenFryingPan, 1);
    aim_down(&mut game, grill);
    let pan = slot(&game, Item::KitchenFryingPan);
    action(&mut game, SurvivalAction::Load(pan), "已安装煎烤附件");
    let daily: Vec<_> = Recipe::ALL
        .iter()
        .copied()
        .filter(|recipe| recipe.definition().perfect_ms.is_none())
        .collect();
    assert_eq!(daily.len(), 12);
    for recipe in daily {
        supply_order(&mut game, table, recipe);
        let outlet = workstations::daily(&mut game, table, recipe);
        let product = recipe.definition().product;
        let serving = job(&game, table, outlet).serving().unwrap();
        assert_eq!(serving.item, product);
        assert_eq!(serving.kitchen_quality(), Some(Quality::Good), "{recipe:?}");
        collect(&mut game, table, outlet);
        assert_eq!(count(&game, product), 1);
        assert_eq!(
            game.survival().unwrap().chef_progress().dish(recipe).cooked,
            1
        );
    }

    let dinner = BlockPosition([7, 1, 11]);
    place(&mut game, dinner, Item::KitchenDiningTable);
    aim_down(&mut game, dinner);
    let dish = slot(&game, Item::SeasonalFruitPlate);
    action(&mut game, SurvivalAction::Load(dish), "料理已摆上餐桌");
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    let surfaces: Vec<_> = game.survival().unwrap().kitchen_surface_items().collect();
    assert!(surfaces.contains(&(grill, Item::KitchenFryingPan)));
    assert!(surfaces.contains(&(dinner, Item::SeasonalFruitPlate)));
    if let Some(dir) = std::env::var_os("CHEF_ACCEPTANCE_DIR") {
        let mut snapshot = game.snapshot();
        snapshot.player.feet = [7.5, 1.0, 13.15];
        snapshot.player.yaw = 0.0;
        snapshot.player.pitch = -0.37;
        let view = Game::restore(snapshot).unwrap();
        let path = std::path::PathBuf::from(dir).join("served-kitchen.sqlite3");
        let mut evidence = WorldStore::open(&path).unwrap();
        evidence.save(&view).unwrap();
    }
    aim_down(&mut game, dinner);
    let empty = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .rposition(Option::is_none)
        .unwrap();
    action(&mut game, SurvivalAction::Load(empty), "已从餐桌取回料理");
    assert_eq!(count(&game, Item::SeasonalFruitPlate), 1);
    assert!(
        !game
            .survival()
            .unwrap()
            .kitchen_surface_items()
            .any(|(site, _)| site == dinner)
    );
}

#[test]
fn culinary_onions_are_a_natural_seed_source_in_a_new_standard_world() {
    use engine_core::{CropKind, SectionPosition};
    let mut game = Game::stone_age_world(1122);
    let spawn = game.player().feet.map(|value| value.floor() as i32);
    let section = BlockPosition(spawn).split().0.coordinates();
    let wild = CropKind::SpringOnion.blocks()[0];
    let mut places = Vec::new();
    {
        let preview = game.terrain_preview().unwrap();
        for [dx, dz] in [[0, 0], [0, 1], [1, 0], [0, -1], [-1, 0], [1, 1], [-1, -1]] {
            for dy in [-1, 0, 1] {
                let coords = [section[0] + dx, section[1] + dy, section[2] + dz];
                let pos = SectionPosition::new(coords).unwrap();
                let blocks = preview.section(pos).unwrap();
                let origin = pos.origin().0;
                for (offset, &state) in blocks.states().iter().enumerate() {
                    if state == wild {
                        places.push(BlockPosition([
                            origin[0] + (offset % 16) as i32,
                            origin[1] + (offset / 256) as i32,
                            origin[2] + ((offset / 16) % 16) as i32,
                        ]));
                    }
                }
            }
        }
    }
    let selected = places
        .into_iter()
        .find(|&at| {
            let [x, y, z] = at.0.map(|v| v as f32);
            game.review_pose([x + 0.5, y + 1.2, z + 0.58], 0.0, -1.52)
                .is_ok()
                && game.aim().is_some_and(|hit| hit.block == at)
                && game.world().block(at) == Some(wild)
        })
        .expect("reachable natural spring onion near the seed 1122 camp");
    action(
        &mut game,
        SurvivalAction::Mine(35),
        "Block mined - move close to pick up",
    );
    assert_eq!(game.world().block(selected), Some(AIR));
    advance(&mut game, 36);
    let player = game.survival().unwrap();
    assert!(player.inventory().slots().iter().flatten().any(|stack| {
        stack
            .seed_line()
            .is_some_and(|line| line.crop == CropKind::SpringOnion)
    }));
}

fn prepare(game: &mut Game, at: BlockPosition, recipe: kitchen::PrepRecipe) {
    aim_down(game, at);
    start_prep(game, at, recipe);
}

fn complete_preparation(game: &mut Game, at: BlockPosition) {
    for _ in 0..512 {
        // A full day of fermenting is long enough to run out of water when
        // the replay waits in place. Consume real provisions as a player would.
        let player = game.survival().unwrap();
        if player.hydration() <= 10 || player.food() <= 10.0 {
            if count(game, Item::CompressedBiscuit) == 0 {
                give(game, Item::CompressedBiscuit, 1);
            }
            action(
                game,
                SurvivalAction::Eat(slot(game, Item::CompressedBiscuit)),
                "Compressed biscuit eaten",
            );
        }
        let view = game.survival().unwrap().chef_preparation(at).unwrap();
        if view.ready {
            action(
                game,
                SurvivalAction::ChefPrep {
                    at,
                    action: kitchen::PrepAction::Collect(64),
                },
                "领取备料",
            );
            return;
        }
        advance(game, 400);
    }
    panic!("preparation did not complete at {at:?}");
}

#[test]
fn cabinet_only_stores_food_and_cooling_uses_a_separate_aging_rack() {
    let mut game = camp();
    let (table, _) = kitchen(&mut game);
    let cabinet = table.checked_offset([0, 0, -1]).unwrap();
    place(&mut game, cabinet, Item::KitchenCabinet);
    aim_down(&mut game, cabinet);
    let top = game.aim().unwrap();
    assert_eq!(top.face, [0, 1, 0]);
    let reply = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::OpenChest(cabinet))],
    );
    assert!(!matches!(
        reply.outcomes.as_slice(),
        [Outcome::ChestOpened(_)]
    ));
    let board = cabinet.checked_offset([0, 1, 0]).unwrap();
    place(&mut game, board, Item::KitchenPrepBoard);
    let player = game.survival().unwrap();
    assert_eq!(player.chef_staging_slots(game.world(), table).len(), 10);
    assert_eq!(player.kitchen_owner(game.world(), cabinet), None);
    assert_eq!(player.kitchen_owner(game.world(), board), Some(table));
    assert_eq!(player.output_bin(cabinet).unwrap().slots().len(), 20);
    let rack = BlockPosition([9, 1, 9]);
    place(&mut game, rack, Item::KitchenAgingRack);
    let bowls = count(&game, Item::Bowl);
    give(&mut game, Item::MeatSoup, 1);
    let bag_slot = slot(&game, Item::MeatSoup);
    action(
        &mut game,
        SurvivalAction::ChefPrep {
            at: cabinet,
            action: kitchen::PrepAction::Put {
                bag_slot,
                all: false,
            },
        },
        "这里没有备料工位",
    );
    assert_eq!(count(&game, Item::MeatSoup), 1);
    let start = game.tick();
    action(
        &mut game,
        shelf_input(
            rack,
            kitchen::ShelfAction::Load {
                bag: bag_slot,
                slot: Some(3),
            },
        ),
        "",
    );
    // Loading the well advances the first tick.
    let ready = |g: &Game| g.survival().unwrap().chef_preparation(rack).unwrap().ready;
    advance(&mut game, 1198);
    assert_eq!(game.tick() - start, 1199);
    assert!(!ready(&game));
    advance(&mut game, 1);
    assert_eq!(game.tick() - start, 1200);
    assert!(ready(&game));
    action(
        &mut game,
        shelf_input(
            rack,
            kitchen::ShelfAction::Touch {
                slot: 3,
                quick: true,
            },
        ),
        "",
    );
    assert_eq!(count(&game, Item::StockJelly), 1);
    assert_eq!(count(&game, Item::Bowl), bowls + 1);
}

fn shelf_input(at: BlockPosition, input: kitchen::ShelfAction) -> SurvivalAction {
    SurvivalAction::ChefPrep {
        at,
        action: kitchen::PrepAction::Shelf(input),
    }
}

#[test]
fn shelf_keeps_six_independent_clocks_and_reuses_the_middle_well_after_reload() {
    use kitchen::ShelfAction::*;
    let mut g = camp();
    let at = BlockPosition([7, 1, 8]);
    place(&mut g, at, Item::KitchenAgingRack);
    aim_down(&mut g, at);
    let shelf = |g: &Game| g.survival().unwrap().chef_shelf(at);
    let take = |slot| shelf_input(at, Touch { slot, quick: true });
    let load = |g: &Game, item, slot| {
        shelf_input(
            at,
            Load {
                bag: super::slot(g, item),
                slot,
            },
        )
    };
    give(&mut g, Item::FreshCheese, 2);
    give(&mut g, Item::MeatSoup, 1);
    give(&mut g, Item::ChickenStock, 6);
    let first = load(&g, Item::FreshCheese, Some(5));
    action(&mut g, first, "");
    advance(&mut g, 123);
    let take_rack = inputs::take_tool(&g, at);
    action(&mut g, take_rack, "厨具正在加工，请先完成或停止加工");
    let soup = load(&g, Item::MeatSoup, Some(2));
    action(&mut g, soup, "");
    let second = load(&g, Item::FreshCheese, Some(0));
    action(&mut g, second, "");
    let fill = load(&g, Item::ChickenStock, None);
    action(&mut g, fill, "");
    assert_eq!(shelf(&g).iter().flatten().count(), 6);
    assert_eq!(count(&g, Item::ChickenStock), 3);
    action(&mut g, fill, "熟成架已满");
    let blocked = load(&g, Item::ChickenStock, Some(2));
    action(&mut g, blocked, "此格已有物品");
    assert_eq!(count(&g, Item::ChickenStock), 3);
    let before = shelf(&g).map(|cell| cell.unwrap().remaining_ticks);
    assert!(before[5] < before[0] && before[0] > before[1] && before[2] < before[1]);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&g).unwrap();
    let mut g = store.load().unwrap().unwrap();
    assert_eq!(before, shelf(&g).map(|cell| cell.unwrap().remaining_ticks));
    advance(&mut g, before[2] as u16);
    assert_eq!(shelf(&g)[2].unwrap().stack.item, Item::StockJelly);
    assert_eq!(shelf(&g)[1].unwrap().remaining_ticks, 2);
    let bowls = count(&g, Item::Bowl);
    action(&mut g, take(2), "");
    assert_eq!(count(&g, Item::Bowl), bowls + 1);
    assert!(shelf(&g)[2].is_none());
    action(&mut g, fill, "");
    assert_eq!(shelf(&g)[2].unwrap().remaining_ticks, 1199);
    assert_eq!(shelf(&g)[4].unwrap().stack.item, Item::StockJelly);
    assert_eq!(
        shelf(&g)[5].unwrap().remaining_ticks,
        before[5] - before[2] - 2
    );
    for slot in [1, 3, 4] {
        action(&mut g, take(slot), "");
    }
    advance(&mut g, 1200);
    action(&mut g, take(2), "");
    assert_eq!(count(&g, Item::StockJelly), 5);
    // Keep the player supplied during the two-day run.
    while shelf(&g)[5].unwrap().remaining_ticks > 0 {
        let p = g.survival().unwrap();
        if p.hydration() <= 10 || p.food() <= 10. {
            if count(&g, Item::CompressedBiscuit) == 0 {
                give(&mut g, Item::CompressedBiscuit, 1);
            }
            let eat = SurvivalAction::Eat(slot(&g, Item::CompressedBiscuit));
            action(&mut g, eat, "Compressed biscuit eaten");
        }
        let ticks = shelf(&g)[5].unwrap().remaining_ticks.min(400) as u16;
        advance(&mut g, ticks);
    }
    assert_eq!(shelf(&g)[5].unwrap().stack.item, Item::AgedCheese);
    assert_eq!(shelf(&g)[0].unwrap().stack.item, Item::FreshCheese);
    action(&mut g, take(5), "");
    advance(&mut g, 150);
    action(&mut g, take(0), "");
    assert_eq!(count(&g, Item::AgedCheese), 2);
    assert!(shelf(&g).iter().all(Option::is_none));
}

#[test]
fn shelf_hand_and_early_pickup_leave_only_the_correct_food_or_vessel() {
    use kitchen::ShelfAction::*;
    let mut g = camp();
    let at = BlockPosition([7, 1, 8]);
    place(&mut g, at, Item::KitchenAgingRack);
    aim_down(&mut g, at);
    give(&mut g, Item::MeatSoup, 2);
    let bag = slot(&g, Item::MeatSoup);
    let bowls = count(&g, Item::Bowl);
    let hand = |g: &Game| {
        g.survival()
            .unwrap()
            .chef_room(at)
            .unwrap()
            .cursor()
            .map(|s| s.stack.item)
    };
    let touch = |slot| shelf_input(at, Touch { slot, quick: false });
    operation(
        &mut g,
        at,
        Cook::Touch {
            slot: kitchen::HandSlot::Bag(bag),
            right: false,
        },
        "",
    );
    action(&mut g, touch(1), "");
    assert_eq!(hand(&g), Some(Item::MeatSoup));
    action(&mut g, touch(1), "此格已有物品");
    action(&mut g, touch(4), "");
    assert_eq!(hand(&g), None);
    action(&mut g, touch(1), "");
    assert_eq!(hand(&g), Some(Item::MeatSoup));
    operation(&mut g, at, Cook::Settle, "");
    assert_eq!(count(&g, Item::MeatSoup), 1);
    assert_eq!(count(&g, Item::Bowl), bowls);
    advance(&mut g, 1200);
    action(&mut g, touch(4), "");
    assert_eq!(hand(&g), Some(Item::StockJelly));
    operation(&mut g, at, Cook::Settle, "");
    assert_eq!(
        g.survival().unwrap().chef_shelf(at)[4].unwrap().stack.item,
        Item::Bowl
    );
    action(&mut g, touch(4), "");
    operation(&mut g, at, Cook::Settle, "");
    assert_eq!(count(&g, Item::Bowl), bowls + 1);
    assert_eq!(count(&g, Item::StockJelly), 1);
    assert!(g.survival().unwrap().chef_preparation(at).is_none());
}

#[test]
fn kitchen_makes_starter_vinegar_stock_and_burger_sauce_through_real_devices() {
    use kitchen::PrepRecipe as Prep;
    let mut game = camp();
    let fermenter = BlockPosition([4, 1, 5]);
    let brewery = BlockPosition([5, 1, 5]);
    let stove = BlockPosition([6, 1, 5]);
    let counter = BlockPosition([7, 1, 5]);
    let mixer = BlockPosition([7, 2, 5]);
    for (at, item) in [
        (fermenter, Item::KitchenFermenter),
        (brewery, Item::KitchenBrewery),
        (stove, Item::KitchenBoilingPot),
        (counter, Item::KitchenCounter),
        (mixer, Item::KitchenMixingBowl),
    ] {
        place(&mut game, at, item);
    }
    for (item, quantity) in [
        (Item::FineFlour, 1),
        (Item::BoiledWaterCup, 8),
        (Item::CookedRice, 1),
        (Item::Rice, 2),
        (Item::FineSalt, 1),
        (Item::RawSugar, 1),
        (Item::Charcoal, 3),
    ] {
        give(&mut game, item, quantity);
    }
    let (table, _) = kitchen(&mut game);
    train(&mut game, table, kitchen::Technique::Assembly);
    aim_down(&mut game, fermenter);
    prepare(&mut game, fermenter, Prep::FirstStarter);
    advance(&mut game, 400);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert!(
        game.survival()
            .unwrap()
            .chef_preparation(fermenter)
            .unwrap()
            .progress
            > 0.0
    );
    complete_preparation(&mut game, fermenter);
    assert_eq!(count(&game, Item::YeastStarter), 1);

    for (position, recipe) in [
        (fermenter, Prep::BrewStarter),
        (brewery, Prep::RiceWine),
        (brewery, Prep::LightVinegar),
        (stove, Prep::TomatoSauce),
        (mixer, Prep::BurgerSauce),
        (stove, Prep::ChickenStock),
    ] {
        match recipe {
            Prep::TomatoSauce => give(&mut game, Item::Tomato, 2),
            Prep::ChickenStock => give(&mut game, Item::ChickenLeg, 2),
            _ => {}
        }
        prepare(&mut game, position, recipe);
        complete_preparation(&mut game, position);
    }
    assert_eq!(count(&game, Item::RiceWine), 2);
    assert_eq!(count(&game, Item::LightRiceVinegar), 3);
    assert_eq!(count(&game, Item::BurgerSauce), 3);
    assert_eq!(count(&game, Item::ChickenStock), 2);
}

fn make_patty(game: &mut Game, rolling: BlockPosition, board: BlockPosition) {
    prepare(game, board, kitchen::PrepRecipe::BeefMince);
    complete_preparation(game, board);
    prepare(game, rolling, kitchen::PrepRecipe::BeefPatty);
    complete_preparation(game, rolling);
}

fn bake_chef_bread(game: &mut Game, table: BlockPosition, oven: BlockPosition) {
    give(game, Item::FineFlour, 1);
    give(game, Item::WaterCup, 1);
    let station = CraftingStation::Kitchen(table);
    let recipe = engine_core::guide::entries(true, None)
        .iter()
        .filter(|entry| entry.gets(Item::WheatDough))
        .find_map(|entry| entry.transfer_for(station))
        .expect("a kitchen recipe for bread dough");
    aim_down(game, table);
    for (slot_action, message) in [
        (SlotAction::FillRecipe(recipe), ""),
        (
            SlotAction::Click(InventorySlot::Result, false),
            "Workbench order started",
        ),
    ] {
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: slot_action,
            },
            message,
        );
    }
    advance(game, 300);
    aim_down(game, table);
    action(
        game,
        SurvivalAction::Inventory {
            station,
            action: SlotAction::Quick(InventorySlot::Result),
        },
        "Workbench output taken",
    );
    give(game, Item::Charcoal, 1);
    prepare(game, oven, kitchen::PrepRecipe::Bread);
    complete_preparation(game, oven);
}

fn cook_rice(game: &mut Game, fire: BlockPosition) {
    use super::{aim_at, mount_cooking_rack};
    give(game, Item::Stick, 3);
    aim_down(game, fire.checked_offset([0, -1, 0]).unwrap());
    action(
        game,
        SurvivalAction::Place(slot(game, Item::Stick)),
        "Block placed",
    );
    let loads = [
        (Item::CookingRack, ""),
        (Item::Charcoal, "Campfire fuel added"),
        (Item::Bark, "Campfire tinder added"),
        (Item::FireDrill, "Campfire lit"),
        (Item::CeramicPot, "Cooking pot mounted"),
        (Item::WaterCup, "Water poured into pot"),
        (Item::Rice, "Ingredient added to pot"),
    ];
    for (item, message) in loads {
        give(game, item, 1);
        aim_at(game, fire.0);
        if item == Item::CookingRack {
            mount_cooking_rack(game);
        } else {
            action(game, SurvivalAction::Load(slot(game, item)), message);
        }
    }
    for _ in 0..100 {
        if game.survival().unwrap().campfire(fire).unwrap().contents[5]
            .is_some_and(|stack| stack.item == Item::CookedRice)
        {
            give(game, Item::Bowl, 1);
            aim_at(game, fire.0);
            action(
                game,
                SurvivalAction::Load(slot(game, Item::Bowl)),
                "Meal served",
            );
            return;
        }
        advance(game, 20);
    }
    panic!("campfire did not cook the rice");
}

fn prepare_representative_inputs(
    game: &mut Game,
    table: BlockPosition,
    board: BlockPosition,
    [stove, oven]: [BlockPosition; 2],
) {
    use kitchen::PrepRecipe as Prep;
    let fermenter = BlockPosition([4, 1, 4]);
    let brewery = BlockPosition([5, 1, 4]);
    let rolling = BlockPosition([4, 2, 6]);
    let mixer = BlockPosition([5, 2, 6]);
    for (at, item) in [
        (fermenter, Item::KitchenFermenter),
        (brewery, Item::KitchenBrewery),
        (BlockPosition([4, 1, 6]), Item::KitchenCounter),
        (BlockPosition([5, 1, 6]), Item::KitchenCounter),
        (rolling, Item::KitchenRollingBoard),
        (mixer, Item::KitchenMixingBowl),
    ] {
        place(game, at, item);
    }
    for (item, count) in [
        (Item::FineFlour, 1),
        (Item::BoiledWaterCup, 4),
        (Item::Rice, 2),
        (Item::FineSalt, 1),
        (Item::RawSugar, 1),
        (Item::Charcoal, 2),
    ] {
        give(game, item, count);
    }
    prepare(game, fermenter, Prep::FirstStarter);
    complete_preparation(game, fermenter);
    cook_rice(game, BlockPosition([13, 1, 4]));
    for (site, order) in [
        (fermenter, Prep::BrewStarter),
        (brewery, Prep::RiceWine),
        (brewery, Prep::LightVinegar),
        (stove, Prep::TomatoSauce),
        (mixer, Prep::BurgerSauce),
    ] {
        if order == Prep::TomatoSauce {
            give(game, Item::Tomato, 2);
        }
        prepare(game, site, order);
        complete_preparation(game, site);
    }
    cook_rice(game, BlockPosition([13, 1, 5]));
    for (item, count) in [
        (Item::RawChicken, 3),
        (Item::BoiledWaterCup, 3),
        (Item::Egg, 1),
        (Item::Beef, 1),
    ] {
        give(game, item, count);
    }
    for _ in 0..3 {
        prepare(game, board, Prep::ChickenLeg);
        complete_preparation(game, board);
    }
    prepare(game, stove, Prep::ChickenStock);
    complete_preparation(game, stove);
    supply_order(game, table, Recipe::BoiledEgg);
    let outlet = daily(game, table, Recipe::BoiledEgg);
    collect(game, table, outlet);
    make_patty(game, rolling, board);
    bake_chef_bread(game, table, oven);
}

#[test]
fn ordinary_food_never_unlocks_whole_dish_automation() {
    let mut game = camp();
    let (at, _) = kitchen(&mut game);
    let recipe = Recipe::MeatWrap;
    supply_order(&mut game, at, recipe);
    let outlet = daily(&mut game, at, recipe);
    collect(&mut game, at, outlet);
    operation(
        &mut game,
        at,
        Cook::Begin {
            recipe,
            mode: Mode::Replica,
            use_prepared: false,
            sub_tick_ms: 0,
        },
        "自动制作需要本人该菜的完美成绩",
    );
}

#[test]
fn first_ingredient_starts_the_matching_worksite_but_staging_alone_does_not() {
    let mut game = camp();
    let (at, board) = kitchen(&mut game);
    let recipe = Recipe::MeatWrap;
    supply_order(&mut game, at, recipe);
    let contents = |g: &Game| g.survival().unwrap().chef_staging_slots(g.world(), at);
    let before = contents(&game);
    operation(
        &mut game,
        at,
        Cook::Board {
            at,
            source: kitchen::BoardSource::Drawer(1),
        },
        "需要连通的切配板",
    );
    assert_eq!(before, contents(&game));
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let output = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&output).unwrap();
        let mut demo = Game::restore(game.snapshot()).unwrap();
        train(&mut demo, at, kitchen::Technique::Assembly);
        train(&mut demo, at, kitchen::Technique::Cutting);
        WorldStore::open(&output.join("ready-to-cook.sqlite3"))
            .unwrap()
            .save(&demo)
            .unwrap();
    }
    load_cut(&mut game, at, board, Item::RoastedMeat);
    let room = game.survival().unwrap().chef_room(at).unwrap();
    assert_eq!(room.active_mode(), None);
    assert_eq!(
        room.board(board).unwrap().piece.unwrap().item,
        Item::RoastedMeat
    );
}

fn put_pantry(game: &mut Game, table: BlockPosition, item: Item) {
    give(game, item, 1);
    let bag_slot = slot(game, item);
    operation(
        game,
        table,
        Cook::Put {
            bag_slot,
            area: Area::Staging,
        },
        "",
    );
}
fn drawer_count(game: &Game, table: BlockPosition, item: Item) -> u16 {
    game.survival()
        .unwrap()
        .chef_staging_slots(game.world(), table)
        .iter()
        .flatten()
        .filter(|s| s.item == item)
        .map(|s| s.count)
        .sum()
}
fn cut_button(game: &mut Game, table: BlockPosition, board: BlockPosition, assisted: bool) {
    operation(
        game,
        table,
        Cook::SelectCut {
            at: board,
            lane: 0,
            style: kitchen::CutStyle::Slice,
        },
        "切片",
    );
    operation(
        game,
        table,
        Cook::StartCut {
            at: board,
            lane: 0,
            assisted,
        },
        "切配开始",
    );
}

#[test]
fn real_cut_and_lesson_share_credit_while_reused_slices_and_assistance_grant_none() {
    let mut g = camp();
    let (table, board) = kitchen(&mut g);
    let progress = |g: &Game| {
        g.survival()
            .unwrap()
            .chef_progress()
            .proficiency(kitchen::Technique::Cutting)
    };
    put_pantry(&mut g, table, Item::Cucumber);
    load_cut(&mut g, table, board, Item::Cucumber);
    operation(
        &mut g,
        table,
        Cook::StartCut {
            at: board,
            lane: 0,
            assisted: true,
        },
        "需要手动完成切配",
    );
    cut_button(&mut g, table, board, false);
    advance(&mut g, 52);
    assert_eq!(progress(&g), 0);
    assert!(
        g.survival()
            .unwrap()
            .chef_room(table)
            .unwrap()
            .board(board)
            .unwrap()
            .rhythm
            .is_none()
    );
    cut_button(&mut g, table, board, false);
    strike_cut(&mut g, table, board, 0);
    assert_eq!(progress(&g), 1);
    assert!(
        !g.survival()
            .unwrap()
            .chef_progress()
            .mastered(kitchen::Technique::Cutting)
    );
    operation(
        &mut g,
        table,
        Cook::TakeCut { at: board, lane: 0 },
        "切配件已收好",
    );
    let part = g.survival().unwrap().chef_preparations(g.world(), table)[0];
    assert_eq!(
        (part.item, part.state),
        (
            Item::Cucumber,
            kitchen::PreparationState::Cut(kitchen::CutStyle::Slice)
        )
    );
    assert_eq!(drawer_count(&g, table, Item::Cucumber), 0);
    operation(
        &mut g,
        table,
        Cook::Take {
            area: Area::Staging,
            slot: part.slot,
        },
        "无此栏位",
    );
    assert_eq!(count(&g, Item::Cucumber), 0);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&g).unwrap();
    let mut g = store.load().unwrap().unwrap();
    assert_eq!(
        g.survival().unwrap().chef_preparations(g.world(), table)[0],
        part
    );
    train(&mut g, table, kitchen::Technique::Cutting);
    assert_eq!(progress(&g), 2);
    put_pantry(&mut g, table, Item::Flatbread);
    put_pantry(&mut g, table, Item::RoastedMeat);
    load_cut(&mut g, table, board, Item::RoastedMeat);
    assert_eq!(drawer_count(&g, table, Item::Flatbread), 1);
    assert_eq!(drawer_count(&g, table, Item::RoastedMeat), 0);
    cut_button(&mut g, table, board, false);
    strike_cut(&mut g, table, board, 0);
    assert_eq!(progress(&g), 3);
    operation(
        &mut g,
        table,
        Cook::TakeCut { at: board, lane: 0 },
        "切配件已收好",
    );
    assert_eq!(drawer_count(&g, table, Item::Flatbread), 1);
    run_task(&mut g, table, P::Wrap);
    assert!(
        g.survival()
            .unwrap()
            .chef_preparations(g.world(), table)
            .is_empty()
    );
    assert_eq!(drawer_count(&g, table, Item::Flatbread), 0);
    collect(&mut g, table, table);
    assert_eq!(count(&g, Item::MeatWrap), 1);
    put_pantry(&mut g, table, Item::Cucumber);
    load_cut(&mut g, table, board, Item::Cucumber);
    // No recipe owns this cucumber. Choose the intended cut before asking
    // the fluent board to perform it.
    cut_button(&mut g, table, board, true);
    advance(&mut g, (kitchen::CutStyle::DURATION_MS / 50 - 10) as u16);
    let board_view = |g: &Game| {
        g.survival()
            .unwrap()
            .chef_room(table)
            .unwrap()
            .board(board)
            .unwrap()
    };
    assert!(!board_view(&g).ready);
    store.save(&g).unwrap();
    let mut g = store.load().unwrap().unwrap();
    advance(&mut g, 11);
    assert!(board_view(&g).ready);
    assert_eq!(progress(&g), 3);
}

#[test]
fn a_waiting_mixture_can_resume_and_late_vessels_do_not_restart_its_clock() {
    let mut g = camp();
    let (at, _) = kitchen(&mut g);
    put_pantry(&mut g, at, Item::BakedPotato);
    run_task(&mut g, at, P::Mash);
    let part = g.survival().unwrap().chef_preparations(g.world(), at)[0];
    assert_eq!(part.state, kitchen::PreparationState::PotatoMash);
    assert_eq!(drawer_count(&g, at, Item::BakedPotato), 0);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&g).unwrap();
    let mut g = store.load().unwrap().unwrap();
    load(&mut g, at, at, P::PlateMash);
    let serve = work(at, W::Perform(Beat::Serve, Gesture::Key));
    operation(&mut g, at, serve, "请把所需盛器放到当前工位");
    assert_eq!(job(&g, at, at).remaining_ms(), 0);
    give(&mut g, Item::Bowl, 1);
    let bag_slot = slot(&g, Item::Bowl);
    operation(
        &mut g,
        at,
        Cook::Put {
            bag_slot,
            area: Area::Staging,
        },
        "",
    );
    station_step(
        &mut g,
        at,
        at,
        W::Perform(Beat::Serve, Gesture::Key),
        "料理出餐",
    );
    collect(&mut g, at, at);
    assert_eq!(count(&g, Item::MashedPotatoes), 1);
    assert_eq!(count(&g, Item::Bowl), 0);
    assert!(
        g.survival()
            .unwrap()
            .chef_preparations(g.world(), at)
            .is_empty()
    );
}

#[test]
fn a_cookbook_checklist_is_private_persistent_and_never_advances_cooking() {
    let mut game = camp();
    let (table, board) = kitchen(&mut game);
    let r = Recipe::HainanChickenRice;
    let note = kitchen::CookbookRequest {
        recipe: r,
        use_prepared: true,
        portions: 4,
    };
    let mark = |row| Cook::Mark {
        recipe: r,
        prepared: true,
        row,
    };
    operation(&mut game, table, Cook::Pin(Some(note)), "");
    for i in 0..r.routine_variant().unwrap().lanes.len() {
        operation(&mut game, table, mark(i), "");
    }
    let player = game.survival().unwrap();
    assert!(player.chef_progress().marked(r, true, 0));
    assert!(!player.chef_progress().marked(r, false, 0));
    assert_eq!(player.chef_progress().dish(r).cooked, 0);
    assert!(!player.chef_progress().dish(r).first_perfect);
    assert!(
        player
            .chef_room(table)
            .is_none_or(|v| v.served().is_none() && v.recipe().is_none())
    );
    put_pantry(&mut game, table, Item::RoastedMeat);
    load_cut(&mut game, table, board, Item::RoastedMeat);
    operation(&mut game, table, mark(0), "");
    operation(&mut game, table, Cook::Pin(None), "");
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    let player = game.survival().unwrap();
    assert!(player.chef_requested_recipe().is_none());
    assert!(!player.chef_progress().marked(r, true, 0));
    assert!(player.chef_progress().marked(r, true, 1));
    let room = player.chef_room(table).unwrap();
    assert!(room.recipe().is_none());
    assert_eq!(
        room.board(board).unwrap().piece.unwrap().item,
        Item::RoastedMeat
    );
    assert!(room.lane_progress(0).is_none());
    operation(
        &mut game,
        table,
        Cook::EraseMarks {
            recipe: r,
            prepared: true,
        },
        "",
    );
    assert!(!game.survival().unwrap().chef_progress().marked(r, true, 1));
}
#[test]
fn one_board_rolls_before_connection_and_the_same_sheet_can_feed_two_different_operations() {
    use kitchen::PrepAction as Prep;
    let mut game = camp();
    let ground = BlockPosition([7, 1, 8]);
    let rolling = BlockPosition([7, 2, 8]);
    place(&mut game, ground, Item::KitchenCounter);
    place(&mut game, rolling, Item::KitchenRollingBoard);
    train(&mut game, rolling, kitchen::Technique::Assembly);
    give(&mut game, Item::DirectDough, 3);
    let run = |game: &mut Game, event, msg| {
        action(
            game,
            SurvivalAction::ChefPrep {
                at: rolling,
                action: event,
            },
            msg,
        )
    };
    set_dough(&mut game, rolling, true);
    run(&mut game, Prep::Roll { all: true }, "开始擀皮");
    advance(&mut game, 27);
    assert_eq!(
        game.survival()
            .unwrap()
            .rolling_board(rolling)
            .unwrap()
            .sheets,
        1
    );
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    advance(&mut game, 51);
    assert_eq!(
        game.survival()
            .unwrap()
            .rolling_board(rolling)
            .unwrap()
            .sheets,
        3
    );
    assert_eq!(count(&game, Item::DirectDough), 0);
    run(
        &mut game,
        Prep::StoreSheets,
        "面皮留在板上，接入厨房后可转存",
    );
    run(&mut game, Prep::CutNoodles, "已取一份面皮切面");
    complete_preparation(&mut game, rolling);
    assert_eq!(count(&game, Item::HandmadeNoodles), 1);
    let (table, _) = kitchen(&mut game);
    let drawer = kitchen::Kitchen::from_part(table, game.world().block(table).unwrap())
        .unwrap()
        .drawer()
        .unwrap();
    let grill = drawer.checked_offset([0, 0, -1]).unwrap();
    place(&mut game, grill, Item::KitchenStove);
    give(&mut game, Item::KitchenFryingPan, 1);
    aim_down(&mut game, grill);
    let pan = slot(&game, Item::KitchenFryingPan);
    action(&mut game, SurvivalAction::Load(pan), "已安装煎烤附件");
    aim_down(&mut game, rolling);
    run(&mut game, Prep::StoreSheets, "面皮已收好");
    let portions = game
        .survival()
        .unwrap()
        .chef_preparations(game.world(), table);
    assert_eq!(portions.len(), 2);
    assert!(
        portions
            .iter()
            .all(|s| s.state == kitchen::PreparationState::Sheet)
    );
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let p = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&p).unwrap();
        WorldStore::open(&p.join("sheets.sqlite3"))
            .unwrap()
            .save(&game)
            .unwrap();
    }
    run(&mut game, Prep::CutNoodles, "请把面皮放到揉面板");
    operation(
        &mut game,
        table,
        Cook::Place {
            at: rolling,
            source: kitchen::Source::Portion(portions[0].slot),
        },
        "已放入工位",
    );
    run(&mut game, Prep::CutNoodles, "已取一份面皮切面");
    complete_preparation(&mut game, rolling);
    assert_eq!(count(&game, Item::HandmadeNoodles), 2);
    operation(
        &mut game,
        table,
        work(rolling, W::Load(P::Fill)),
        "请把所需半成品放到当前工位",
    );
    assert_eq!(
        game.survival()
            .unwrap()
            .chef_preparations(game.world(), table)
            .len(),
        1
    );
    put_pantry(&mut game, table, Item::Pork);
    put_pantry(&mut game, table, Item::Cabbage);
    install_spice_rack(&mut game, table);
    give(&mut game, Item::FineSalt, 1);
    fill_spice_rack(&mut game, table, Item::FineSalt);
    cut(&mut game, table, Item::Pork, kitchen::CutStyle::Dice);
    cut(&mut game, table, Item::Cabbage, kitchen::CutStyle::Dice);
    run_task(&mut game, table, P::Fill);
    assert_eq!(
        game.survival()
            .unwrap()
            .chef_preparations(game.world(), table)[0]
            .state,
        kitchen::PreparationState::Dumplings
    );
    assert!(game.survival().unwrap().chef_requested_recipe().is_none());
}

#[test]
fn chicken_poached_for_one_dish_can_start_another_without_returning_a_raw_leg() {
    let mut g = camp();
    let (table, _) = kitchen(&mut g);
    let stove = table.checked_offset([0, 0, -1]).unwrap();
    let second = table.checked_offset([0, 0, 1]).unwrap();
    for p in [stove, second] {
        place(&mut g, p, Item::KitchenBoilingPot);
    }
    train(&mut g, table, kitchen::Technique::Heat);
    supply_order(&mut g, table, Recipe::WhiteCutChicken);
    run_task(&mut g, table, P::Poach);
    let state = g.survival().unwrap().chef_preparations(g.world(), table)[0].state;
    assert_eq!(state, kitchen::PreparationState::PoachedChicken);
    assert_eq!(drawer_count(&g, table, Item::ChickenLeg), 0);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&g).unwrap();
    let mut g = store.load().unwrap().unwrap();
    cut(&mut g, table, Item::ChickenLeg, kitchen::CutStyle::Slice);
    for item in [
        Item::Rice,
        Item::ChickenStock,
        Item::ChickenStock,
        Item::Charcoal,
    ] {
        put_pantry(&mut g, table, item);
    }
    run_task(&mut g, table, P::RiceInStock);
    load(&mut g, table, table, P::ChickenRice);
    let player = g.survival().unwrap();
    assert!(player.chef_preparations(g.world(), table).is_empty());
    assert!(
        job(&g, table, table)
            .part_states()
            .contains(&kitchen::PreparationState::ChickenPieces)
    );
    assert_eq!(
        player.chef_progress().dish(Recipe::WhiteCutChicken).cooked,
        0
    );
    assert_eq!(
        player
            .chef_progress()
            .dish(Recipe::HainanChickenRice)
            .cooked,
        0
    );
}

#[test]
fn free_cut_produces_a_state_before_any_course_or_book_is_chosen() {
    let mut game = camp();
    let (table, board) = kitchen(&mut game);
    put_pantry(&mut game, table, Item::Cucumber);
    operation(
        &mut game,
        table,
        Cook::Board {
            at: board,
            source: kitchen::BoardSource::Drawer(0),
        },
        "食材已放到切配板",
    );
    cut_button(&mut game, table, board, false);
    strike_cut(&mut game, table, board, 0);
    operation(
        &mut game,
        table,
        Cook::TakeCut { at: board, lane: 0 },
        "切配件已收好",
    );
    let player = game.survival().unwrap();
    assert!(player.chef_room(table).unwrap().recipe().is_none());
    assert_eq!(
        player
            .chef_progress()
            .proficiency(kitchen::Technique::Cutting),
        1
    );
    let saved = player.chef_preparations(game.world(), table)[0];
    assert_eq!(
        saved.state,
        kitchen::PreparationState::Cut(kitchen::CutStyle::Slice)
    );
    assert!(P::Toss.rule().accepts(saved.state, saved.item));
    assert!(P::Wrap.rule().accepts(saved.state, saved.item));
    install_spice_rack(&mut game, table);
    give(&mut game, Item::FineSalt, 1);
    fill_spice_rack(&mut game, table, Item::FineSalt);
    load(&mut game, table, table, P::Toss);
    let player = game.survival().unwrap();
    assert_eq!(
        player
            .chef_progress()
            .proficiency(kitchen::Technique::Cutting),
        1
    );
    assert!(player.chef_preparations(game.world(), table).is_empty());
}
