use super::{Scratch, action, advance, count, slot};
use engine_core::{
    AIR, Action, BlockPosition, ControlAction, Game, Motion, Outcome, SECTION_BLOCKS,
    SurvivalAction,
    content::{DIRT, Item, Stack},
    kitchen::{self, Action as Cook, Area, Beat, Gesture, Mode, Quality, Recipe},
};
use engine_store::WorldStore;

fn camp() -> Game {
    let mut snapshot = Game::stone_age_world(1122).snapshot();
    snapshot.stream = None;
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

fn aim_down(game: &mut Game, at: BlockPosition) {
    let [x, y, z] = at.0.map(|v| v as f32);
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [x + 0.5, y + 2.2, z + 0.75];
    snapshot.player.yaw = 0.0;
    snapshot.player.pitch = -1.5;
    snapshot.player.horizontal_motion = [0.0; 2];
    snapshot.player.vertical_speed = 0.0;
    *game = Game::restore(snapshot).unwrap();
    assert_eq!(game.aim().unwrap().block, at);
}

fn place(game: &mut Game, at: BlockPosition, item: Item) {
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

fn operation(game: &mut Game, at: BlockPosition, event: Cook, message: &str) {
    action(game, SurvivalAction::Chef { at, action: event }, message);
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
    operation(
        &mut game,
        at,
        Cook::Begin {
            recipe: Recipe::MeatWrap,
            mode: Mode::Daily,
            use_prepared: false,
            sub_tick_ms: 0,
        },
        "开始料理",
    );
    operation(
        &mut game,
        at,
        Cook::Operate {
            lane: 0,
            at: board,
            beat: Beat::Cut,
            gesture: Gesture::Stroke {
                from: [30, 510],
                to: [960, 500],
            },
            sub_tick_ms: 0,
        },
        "完成一步",
    );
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
    assert_eq!(
        game.survival()
            .unwrap()
            .chef_room(at)
            .unwrap()
            .prompt(1)
            .unwrap()
            .beat,
        Beat::Arrange
    );
    for (beat, gesture) in [
        (
            Beat::Arrange,
            Gesture::Drop {
                point: [500, 500],
                zone: 1,
            },
        ),
        (Beat::Press, Gesture::Press { held_ms: 1250 }),
        (Beat::Serve, Gesture::Key),
    ] {
        operation(
            &mut game,
            at,
            Cook::Operate {
                lane: 1,
                at,
                beat,
                gesture,
                sub_tick_ms: 0,
            },
            if beat == Beat::Serve {
                "料理出餐"
            } else {
                "完成一步"
            },
        );
    }
    let room = game.survival().unwrap().chef_room(at).unwrap();
    assert_eq!(
        room.served().unwrap().kitchen_quality(),
        Some(Quality::Good)
    );
    operation(&mut game, at, Cook::Collect, "");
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

fn train(game: &mut Game, at: BlockPosition, technique: kitchen::Technique) {
    use kitchen::Technique::*;
    let start = game.tick();
    operation(game, at, Cook::BeginPractice(technique), "已开始独立练习");
    let actions: Vec<(u64, Beat, Gesture)> = match technique {
        Cutting => (0..3)
            .map(|i| {
                (
                    i + 2,
                    Beat::Cut,
                    Gesture::Stroke {
                        from: [10, 500],
                        to: [980, 500],
                    },
                )
            })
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
    for ingredient in definition.needs {
        let item = ingredient.options[0];
        let area = match ingredient.measure {
            kitchen::Measure::Piece => Area::Staging,
            kitchen::Measure::Seasoning => Area::Seasoning,
        };
        let amount = match ingredient.measure {
            kitchen::Measure::Piece => ingredient.count,
            kitchen::Measure::Seasoning => ingredient
                .count
                .div_ceil(u16::from(kitchen::seasoning_capacity(item).unwrap())),
        };
        give(game, item, amount);
        for _ in 0..amount {
            let bag_slot = slot(game, item);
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
                area: Area::Vessels,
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

#[test]
fn three_representative_recipes_use_one_kitchen_and_store_actual_challenge_results() {
    let mut game = camp();
    let (at, _board) = kitchen(&mut game);
    let drawer = kitchen::Kitchen::from_part(at, game.world().block(at).unwrap())
        .unwrap()
        .drawer()
        .unwrap();
    let units = [
        (
            at.checked_offset([0, 0, -1]).unwrap(),
            Item::KitchenStewStove,
        ),
        (
            at.checked_offset([0, 0, 1]).unwrap(),
            Item::KitchenStewStove,
        ),
        (drawer.checked_offset([0, 0, 1]).unwrap(), Item::KitchenOven),
        (
            drawer.checked_offset([0, 0, -1]).unwrap(),
            Item::KitchenGrillStove,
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
    for recipe in [
        Recipe::HainanChickenRice,
        Recipe::SushiPlatter,
        Recipe::Burger,
    ] {
        supply_order(&mut game, at, recipe);
        let opened_at = game.tick();
        operation(
            &mut game,
            at,
            Cook::Begin {
                recipe,
                mode: Mode::Challenge,
                use_prepared: false,
                sub_tick_ms: 0,
            },
            "开始料理",
        );
        let now = game.survival().unwrap().chef_room(at).unwrap();
        let lanes: Vec<_> = now.stations().map(|(i, pos, _)| (i, pos)).collect();
        let take_sites = |recipe| match recipe {
            Recipe::HainanChickenRice => vec![(0, 0), (1, 40), (2, 410), (3, 540)],
            Recipe::SushiPlatter => vec![(0, 0), (1, 20), (2, 80)],
            _ => vec![(0, 0), (1, 80), (2, 420), (3, 735)],
        };
        let mut ordinal = [0u8; 4];
        for _ in 0..40 {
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
                    let start = take_sites(recipe)
                        .into_iter()
                        .find(|&(lane, _)| lane == i)
                        .unwrap()
                        .1;
                    let earliest = (opened_at + start).max(game.tick());
                    let when = prompt.due_ms.map_or(earliest, |a| (a / 50).max(earliest));
                    Some((i, pos, prompt, when))
                })
                .min_by_key(|(_, _, _, when)| *when)
                .expect("pending recipe step");
            let ticks = target.saturating_sub(game.tick());
            advance(&mut game, ticks as u16);
            let gesture = match prompt.beat {
                Beat::Cut => Gesture::Stroke {
                    from: [12, 504],
                    to: [960, 495],
                },
                Beat::Press => Gesture::Press { held_ms: 1250 },
                Beat::Arrange => {
                    let zone = ordinal[i] % 3;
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
    supply_order(&mut game, at, Recipe::Burger);
    operation(
        &mut game,
        at,
        Cook::Begin {
            recipe: Recipe::Burger,
            mode: Mode::Challenge,
            use_prepared: false,
            sub_tick_ms: 0,
        },
        "开始料理",
    );
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let reopened = store.load().unwrap().unwrap();
    let reopened_room = reopened.survival().unwrap().chef_room(at).unwrap();
    assert!(reopened_room.recipe().is_none());
    assert_eq!(
        reopened_room
            .slots(Area::Vessels)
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
    action(
        game,
        SurvivalAction::ChefPrep {
            at,
            action: kitchen::PrepAction::Start(recipe),
        },
        "备料已开始",
    );
}

fn complete_preparation(game: &mut Game, at: BlockPosition) {
    for _ in 0..512 {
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
        (stove, Item::KitchenStewStove),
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
