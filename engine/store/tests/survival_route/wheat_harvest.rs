use super::{Scratch, action, advance, aim_at, collect_ground, count, slot};
use engine_core::{
    AIR, Action, BlockPosition, CraftingStation, Game, InventorySlot, Motion, Outcome,
    SECTION_BLOCKS, SeedLine, SlotAction, SurvivalAction,
    content::{
        BAG_SIZE, CROP, DIRT, FARMLAND, FERTILIZER_VAT, FluidKind, Item, ItemDetail, RIPE_CROP,
        SHORT_AXLE, Stack, WATER_THRESHER, WOODEN_FLUME, WOODEN_SPRINKLER, WOODEN_WATER_JUNCTION,
        WOODEN_WATER_PIPE, WOODEN_WATER_TANK, WOODEN_WATER_VALVE_OPEN, farmland_moisture,
    },
    farmstead::{WATERWHEEL, mixing::VAT},
    guide,
};
use engine_store::WorldStore;
use serde_json::json;

const CENTER: BlockPosition = BlockPosition([6, 2, 6]);
const THRESHER: BlockPosition = BlockPosition([12, 3, 8]);
const VALVE: BlockPosition = BlockPosition([5, 4, 6]);
const VAT_AT: BlockPosition = BlockPosition([2, 4, 7]);
const HARVESTED: &str = "Block mined - move close to pick up";

fn field() -> impl Iterator<Item = BlockPosition> {
    (5..=7).flat_map(|x| (5..=7).map(move |z| BlockPosition([x, 2, z])))
}

fn soil(plant: BlockPosition) -> BlockPosition {
    plant.checked_offset([0, -1, 0]).unwrap()
}

fn grow_nine_plants(line: SeedLine) -> Game {
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
    snapshot.player.feet = [6.5, 1.0, 10.5];
    let mut cells = vec![AIR; SECTION_BLOCKS];
    let mut put = |at: BlockPosition, state| cells[at.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(BlockPosition([x, 0, z]), DIRT);
        }
    }
    for plant in field() {
        put(soil(plant), FARMLAND);
    }
    let wheel = BlockPosition([10, 3, 8]);
    for (delta, state) in WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(delta).unwrap(), state);
    }
    let water = FluidKind::Water;
    put(BlockPosition([10, 1, 6]), water.source());
    put(BlockPosition([10, 1, 7]), water.flow_state(7));
    put(BlockPosition([11, 3, 8]), SHORT_AXLE);
    put(THRESHER, WATER_THRESHER);
    let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    mode["inventory"]["slots"][9] = json!(Stack::seeds(line, 9));
    mode["inventory"]["slots"][10] = json!(Stack::new(Item::StoneScythe, 1));
    mode["inventory"]["slots"][12] = json!(Stack::new(Item::Hoe, 1));
    if line.abundant {
        // Start with a full supply circuit and unplanted soil. Only actual pulses can fertilize it.
        let tank = BlockPosition([2, 5, 6]);
        put(BlockPosition([2, 5, 4]), water.source());
        put(BlockPosition([2, 5, 5]), WOODEN_FLUME + 1);
        put(tank, WOODEN_WATER_TANK);
        put(BlockPosition([2, 4, 6]), WOODEN_WATER_JUNCTION);
        put(BlockPosition([3, 4, 6]), WOODEN_WATER_PIPE);
        put(BlockPosition([4, 4, 6]), WOODEN_WATER_PIPE);
        put(VALVE, WOODEN_WATER_VALVE_OPEN);
        put(BlockPosition([6, 4, 6]), WOODEN_SPRINKLER);
        for (index, (offset, _)) in VAT.blueprint().cells().enumerate() {
            put(
                VAT_AT.checked_offset(offset).unwrap(),
                FERTILIZER_VAT + index as u32,
            );
        }
        mode["irrigation"] = json!({"tanks":[{"position":tank,"amount":300}],"buckets":[]});
        mode["mixing"] = json!({"composters":[],"mixers":[],"vats":[{"at":VAT_AT,"mother":4000}]});
    } else {
        for z in 5..=7 {
            put(BlockPosition([4, 1, z]), water.source());
            put(BlockPosition([8, 1, z]), water.source());
        }
        mode["inventory"]["slots"][11] = json!(Stack::new(Item::WaterCup, 9));
    }
    snapshot.sections.insert(CENTER.split().0, cells);
    snapshot.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(snapshot).unwrap();
    let sneak = Motion {
        sneak: true,
        ..Motion::default()
    };
    if line.abundant {
        game.step(sneak, &[]);
        for expected in ["支路母液比例 5%", "支路母液比例 10%", "支路母液比例 20%"]
        {
            aim_at(&mut game, VALVE.0);
            assert_eq!(
                game.step(
                    sneak,
                    &[Action::Survival(SurvivalAction::Load(BAG_SIZE - 1))]
                )
                .outcomes,
                [Outcome::SurvivalMessage(expected)]
            );
        }
    }
    aim_at(&mut game, soil(CENTER).0);
    assert_eq!(
        game.step(sneak, &[Action::Survival(SurvivalAction::Sow(9))])
            .outcomes,
        [Outcome::SurvivalMessage("已扫播可用田格")]
    );
    assert_eq!(count(&game, Item::Seeds), 0);
    assert!(field().all(|at| game.world().block(at) == Some(CROP)));
    for _ in 0..6_000 {
        if field().all(|at| game.world().block(at) == Some(RIPE_CROP)) {
            break;
        }
        advance(&mut game, 1);
    }
    assert!(field().all(|at| game.world().block(at) == Some(RIPE_CROP)));
    if line.abundant {
        let mode = game.survival().unwrap();
        assert_eq!(mode.fertilizer_amount(VAT_AT), Some(4000));
        assert_eq!(mode.fertilizer_available(VAT_AT), Some(400));
        assert!(field().all(|at| mode.fertilizer_dose(soil(at)).0 == 400));
    }
    game
}

fn collect_all(game: &mut Game) {
    while let Some(drop) = game.survival().unwrap().drops().first() {
        let item = drop.stack.item;
        collect_ground(game, drop.position.0, item, count(game, item));
    }
}

fn harvest_separately(game: &mut Game) -> Vec<u16> {
    field()
        .map(|plant| {
            aim_at(game, plant.0);
            let before = count(game, Item::Wheat);
            action(game, SurvivalAction::Mine(BAG_SIZE - 1), HARVESTED);
            assert_eq!(game.survival().unwrap().fertilizer_dose(soil(plant)).0, 0);
            collect_all(game);
            count(game, Item::Wheat) - before
        })
        .collect()
}

fn harvest_patch(game: &mut Game, whole: bool) {
    aim_at(game, CENTER.0);
    let scythe = slot(game, Item::StoneScythe);
    assert_eq!(
        game.survival()
            .unwrap()
            .wheat_sheaf_targets(scythe, CENTER, game.world())
            .len(),
        9
    );
    let cut = if whole {
        SurvivalAction::Load(scythe)
    } else {
        SurvivalAction::Mine(scythe)
    };
    action(game, cut, HARVESTED);
    assert!(field().all(|at| game.world().block(at) == Some(if whole { AIR } else { CROP })));
    assert!(field().all(|at| game.survival().unwrap().fertilizer_dose(soil(at)).0 == 0));
    let item = if whole { Item::WheatSheaf } else { Item::Wheat };
    assert!(
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .all(|drop| drop.stack.item == item)
    );
}

fn check_grain_seed_straw(game: &Game, line: SeedLine, grain: u16) {
    assert_eq!(count(game, Item::Wheat), grain);
    assert_eq!(count(game, Item::Seeds), 18);
    assert!(
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .contains(&Some(Stack::seeds(line, 18)))
    );
    assert_eq!(count(game, Item::LongStraw), 9);
    assert_eq!(count(game, Item::WheatSheaf), 0);
}

fn thresh(game: &mut Game, station: CraftingStation, line: SeedLine, expected: &[u16]) {
    let rule = guide::entries(true, None)
        .into_iter()
        .find(|entry| {
            entry.gets(Item::Wheat)
                && entry.uses(Item::WheatSheaf)
                && entry.transfer_for(station).is_some()
        })
        .unwrap();
    let input = rule.transfer_for(station).unwrap();
    let panel = |game: &mut Game, command, expected| {
        if let Some(at) = station.bench_position() {
            aim_at(game, at.0);
        }
        action(
            game,
            SurvivalAction::Inventory {
                station,
                action: command,
            },
            expected,
        );
    };
    let result = SlotAction::Quick(InventorySlot::Result);
    let mut grain = Vec::new();
    for _ in 0..9 {
        panel(game, SlotAction::FillRecipe(input), "");
        let held = game
            .survival()
            .unwrap()
            .crafting()
            .grid()
            .iter()
            .flatten()
            .next()
            .copied()
            .unwrap();
        assert_eq!(held.item, Item::WheatSheaf);
        let units = held
            .details()
            .find_map(|detail| match detail {
                ItemDetail::SheafYield { grain, seeds: 2 } => Some(grain),
                _ => None,
            })
            .unwrap();
        let before = count(game, Item::Wheat);
        panel(game, result, "Workbench order started");
        advance(game, rule.ticks.unwrap());
        panel(game, result, "Workbench output taken");
        assert_eq!(count(game, Item::Wheat) - before, units);
        grain.push(units);
    }
    grain.sort_unstable();
    assert_eq!(grain, expected);
    check_grain_seed_straw(game, line, grain.iter().sum());
}

#[test]
fn wheat_harvest_conserves_each_plant_across_pull_stubble_and_both_threshers() {
    let abundant: SeedLine = serde_json::from_value(json!({
        "crop":"wheat","selection":3,"abundant":true,"parents":{"primary":345,"secondary":678}
    }))
    .unwrap();
    for line in [SeedLine::default(), abundant] {
        let mut pulled = grow_nine_plants(line);
        let file = Scratch::new();
        let mut store = WorldStore::open(&file.0).unwrap();
        store.save(&pulled).unwrap();

        let each = harvest_separately(&mut pulled);
        let total = each.iter().sum();
        check_grain_seed_straw(&pulled, line, total);
        if line.abundant {
            assert!(each.contains(&5));
            assert_eq!(
                pulled.survival().unwrap().fertilizer_amount(VAT_AT),
                Some(400)
            );
            let mut selected = store.load().unwrap().unwrap();
            aim_at(&mut selected, CENTER.0);
            let hoe = slot(&selected, Item::Hoe);
            action(
                &mut selected,
                SurvivalAction::Load(hoe),
                "Selected seeds - move close to pick up",
            );
            assert_eq!(selected.world().block(CENTER), Some(AIR));
            let mode = selected.survival().unwrap();
            assert_eq!(mode.fertilizer_dose(soil(CENTER)).0, 0);
            assert_eq!(mode.fertilizer_amount(VAT_AT), Some(3600));
            assert!(
                field()
                    .filter(|&at| at != CENTER)
                    .all(|at| mode.fertilizer_dose(soil(at)).0 == 400)
            );
            assert_eq!(
                mode.drops()
                    .iter()
                    .filter(|drop| drop.stack.item == Item::Seeds)
                    .count(),
                1
            );
        } else {
            let mut watered = store.load().unwrap().unwrap();
            for at in field() {
                let before = farmland_moisture(watered.world().block(soil(at)).unwrap()).unwrap();
                aim_at(&mut watered, at.0);
                let cup = slot(&watered, Item::WaterCup);
                action(&mut watered, SurvivalAction::Load(cup), "已浇湿耕地");
                assert!(
                    farmland_moisture(watered.world().block(soil(at)).unwrap()).unwrap() > before
                );
            }
            assert_eq!(harvest_separately(&mut watered), each);
        }
        // Replant the harvested seeds individually to catch missed or duplicated deductions.
        for at in field() {
            aim_at(&mut pulled, soil(at).0);
            let selected = slot(&pulled, Item::Seeds);
            action(&mut pulled, SurvivalAction::Sow(selected), "Seeds planted");
        }
        assert_eq!(count(&pulled, Item::Seeds), 9);
        assert!(field().all(|at| pulled.world().block(at) == Some(CROP)));

        let mut stubble = store.load().unwrap().unwrap();
        harvest_patch(&mut stubble, false);
        let drops = stubble.survival().unwrap().drops();
        assert_eq!(drops.len(), 9);
        for (plant, &units) in field().zip(&each) {
            let drop = drops.iter().find(|drop| drop.position == plant).unwrap();
            assert_eq!(drop.stack.count, units);
        }
        collect_all(&mut stubble);
        assert_eq!(count(&stubble, Item::Wheat), total);
        assert_eq!(count(&stubble, Item::Seeds), 0);
        assert_eq!(count(&stubble, Item::LongStraw), 0);
        assert_eq!(count(&stubble, Item::WheatSheaf), 0);
        advance(&mut stubble, 6_000);
        assert!(field().all(|at| stubble.world().block(at) == Some(RIPE_CROP)));

        let mut sheaves = store.load().unwrap().unwrap();
        harvest_patch(&mut sheaves, true);
        collect_all(&mut sheaves);
        assert_eq!(count(&sheaves, Item::Seeds), 0);
        assert_eq!(count(&sheaves, Item::LongStraw), 0);
        assert_eq!(count(&sheaves, Item::Wheat), 0);
        assert_eq!(count(&sheaves, Item::WheatSheaf), 9);
        store.save(&sheaves).unwrap();
        let mut expected = each.clone();
        expected.sort_unstable();
        for station in [
            CraftingStation::Player,
            CraftingStation::WaterThresher(THRESHER),
        ] {
            let mut branch = store.load().unwrap().unwrap();
            thresh(&mut branch, station, line, &expected);
        }
        println!(
            "Abundant={}, nine ripened plants {each:?}, all routes returned {total} grain",
            line.abundant
        );
    }
}
