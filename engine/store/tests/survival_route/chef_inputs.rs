//! Replay a player's slot choices. The only way materials get to a
//! worksite is through the same per-slot commands as the client.
use super::*;
use kitchen::{Input, Measure, PrepAction as Prep, Source};
pub(super) fn replay(g: &mut Game, actions: Vec<SurvivalAction>, last: &'static str) {
    let actions: Vec<_> = actions.into_iter().map(Action::Survival).collect();
    let results = g.step(Motion::default(), &actions).outcomes;
    assert_eq!(results.len(), actions.len(), "{actions:?} {results:?}");
    for (i, result) in results.iter().enumerate() {
        if i + 1 == results.len() {
            assert_eq!(*result, Outcome::SurvivalMessage(last), "{actions:?}");
        } else {
            assert!(
                matches!(
                    result,
                    Outcome::SurvivalMessage("已放入工位" | "已选用调料，随对应工序投入")
                ),
                "{actions:?} {results:?}"
            );
        }
    }
}
fn pick(slots: &mut [Option<Stack>], matches: impl Fn(Item) -> bool) -> usize {
    let i = slots
        .iter()
        .position(|s| s.is_some_and(|v| matches(v.item)))
        .unwrap_or_else(|| panic!("ingredient absent: {slots:?}"));
    let s = slots[i].as_mut().unwrap();
    if s.count == 1 {
        slots[i] = None;
    } else {
        s.count -= 1;
    }
    i
}
fn burns(i: Item) -> bool {
    i == Item::Charcoal || i.is_raw_log()
}
pub(crate) fn start_prep(g: &mut Game, at: BlockPosition, r: kitchen::PrepRecipe) {
    if let Some(t) = r.skill()
        && !g.survival().unwrap().chef_progress().mastered(t)
    {
        let owner = g
            .survival()
            .unwrap()
            .kitchen_owner(g.world(), at)
            .unwrap_or(at);
        train(g, owner, t);
    }
    let prep = |action| SurvivalAction::ChefPrep { at, action };
    let mut bag = g.survival().unwrap().inventory().slots().to_vec();
    let mut actions = vec![];
    for (item, n) in r.ingredients().chain(r.tools().iter().map(|&v| (v, 1))) {
        for _ in 0..n {
            actions.push(prep(Prep::Put {
                bag_slot: pick(&mut bag, |i| i == item),
                all: false,
            }));
        }
    }
    if r.needs_fire() {
        actions.push(prep(Prep::Put {
            bag_slot: pick(&mut bag, burns),
            all: false,
        }));
    }
    actions.push(prep(Prep::Operate(r.operation())));
    replay(g, actions, "备料已开始");
}
pub(super) fn set_dough(g: &mut Game, at: BlockPosition, all: bool) {
    let bag_slot = slot(g, Item::DirectDough);
    action(
        g,
        SurvivalAction::ChefPrep {
            at,
            action: Prep::Put { bag_slot, all },
        },
        "已放入工位",
    );
}

pub(super) fn placements(
    g: &Game,
    t: BlockPosition,
    at: BlockPosition,
    needs: &[Input],
    fuel: usize,
    vessel: Option<Item>,
    challenge: bool,
) -> Vec<SurvivalAction> {
    let player = g.survival().unwrap();
    let room = player.chef_room(t);
    let mut food = player.chef_staging_slots(g.world(), t);
    let mut parts = player.chef_preparations(g.world(), t);
    let mut every = vec![];
    let mut portions = vec![];
    for &input in needs {
        match input {
            Input::Stock(n) if n.optional && !challenge => continue,
            Input::Stock(n) if n.measure == Measure::Seasoning => {
                let rack = player.chef_spice_rack(g.world(), t).expect("rack");
                if rack.slots().iter().enumerate().any(|(i, s)| {
                    s.is_some_and(|v| {
                        n.options.contains(&v.item)
                            && room.is_some_and(|r| r.chose_seasoning(at, rack.position, i, v.item))
                    })
                }) {
                    continue;
                }
                let slot = rack
                    .slots()
                    .iter()
                    .position(|v| {
                        v.is_some_and(|v| {
                            n.options.contains(&v.item)
                                && (!challenge || v.item != Item::AgedRiceVinegar)
                        })
                    })
                    .unwrap_or_else(|| panic!("unavailable seasoning {n:?}"));
                every.push(Cook::ChooseSeasoning {
                    at,
                    rack: rack.position,
                    slot,
                });
            }
            Input::Stock(n) => {
                for _ in 0..n.count {
                    let slot = pick(&mut food, |i| {
                        n.options.contains(&i)
                            && !room
                                .and_then(|r| r.job(at))
                                .is_some_and(|j| j.process() == P::Fruit && j.items()[0].item == i)
                    });
                    every.push(Cook::Place {
                        at,
                        source: Source::Drawer(slot),
                    });
                }
            }
            _ => {
                let i = parts
                    .iter()
                    .position(|p| p.local && input.accepts(p.state, p.item))
                    .unwrap_or_else(|| panic!("missing {input:?} in {parts:?}"));
                portions.push(parts.remove(i).slot);
            }
        }
    }
    for _ in 0..fuel {
        every.push(Cook::Place {
            at,
            source: Source::Drawer(pick(&mut food, burns)),
        });
    }
    if let Some(v) = vessel {
        let slot = room
            .unwrap()
            .slots(Area::Vessels)
            .iter()
            .position(|s| s.is_some_and(|s| s.item == v))
            .expect("dish on rack");
        every.push(Cook::Place {
            at,
            source: Source::Vessels(slot),
        });
    }
    portions.sort_unstable();
    every.extend(portions.into_iter().map(|slot| Cook::Place {
        at,
        source: Source::Portion(slot),
    }));
    every
        .into_iter()
        .map(|action| SurvivalAction::Chef { at: t, action })
        .collect()
}

pub(super) fn station_step(
    g: &mut Game,
    t: BlockPosition,
    at: BlockPosition,
    op: W,
    outcome: &'static str,
) {
    if let W::Load(process) = op
        && !g
            .survival()
            .unwrap()
            .chef_progress()
            .mastered(process.skill())
    {
        train(g, t, process.skill());
    }
    let rule = match op {
        W::Load(process) => process.rule(),
        W::Perform(_, _) => job(g, t, at).process().rule(),
        _ => unreachable!(),
    };
    let parts = g.survival().unwrap().chef_preparations(g.world(), t);
    let mut actions = match op {
        W::Load(process) => {
            let needs = rule.load_for(|state| parts.iter().any(|p| p.state == state));
            let bowl = (matches!(process, P::WhiskEgg | P::BeatEgg)
                && !needs
                    .iter()
                    .any(|i| matches!(i, Input::Ready(kitchen::PreparationState::PlainEgg))))
            .then_some(Item::Bowl);
            placements(g, t, at, &needs, 0, bowl, false)
        }
        W::Perform(beat, _) => {
            let job = job(g, t, at);
            let vessel = match rule.result {
                kitchen::Output::Dish(r)
                    if beat == Beat::Serve
                        && !matches!(job.process(), P::SteamEgg | P::PreparedRice) =>
                {
                    r.definition().vessel
                }
                _ => None,
            };
            placements(
                g,
                t,
                at,
                job.current().unwrap().inputs,
                usize::from(rule.hot() && job.index() == 0 && job.heat().is_none()),
                vessel,
                false,
            )
        }
        _ => unreachable!(),
    };
    actions.push(SurvivalAction::Chef {
        at: t,
        action: work(at, op),
    });
    replay(g, actions, outcome);
}

pub(super) fn challenge_load(g: &Game, t: BlockPosition, r: Recipe) -> Vec<SurvivalAction> {
    let def = r.definition();
    let needs: Vec<_> = def.needs.iter().copied().map(Input::Stock).collect();
    let fuel = def
        .lanes
        .iter()
        .filter(|lane| {
            matches!(
                lane.site,
                kitchen::Worksite::Stew
                    | kitchen::Worksite::Steam
                    | kitchen::Worksite::Pan
                    | kitchen::Worksite::Oven
            )
        })
        .count();
    placements(g, t, t, &needs, fuel, def.vessel, true)
        .into_iter()
        .map(|cmd| match cmd {
            SurvivalAction::Chef {
                at,
                action: Cook::Place { source, .. },
            } => SurvivalAction::Chef {
                at,
                action: Cook::Pack { recipe: r, source },
            },
            _ => cmd,
        })
        .collect()
}
pub(super) fn begin(g: &mut Game, t: BlockPosition, r: Recipe, mode: Mode) {
    let mut actions = if mode == Mode::Challenge {
        challenge_load(g, t, r)
    } else {
        vec![]
    };
    actions.push(SurvivalAction::Chef {
        at: t,
        action: Cook::Begin {
            recipe: r,
            mode,
            use_prepared: false,
            sub_tick_ms: 0,
        },
    });
    replay(g, actions, "开始料理");
}

#[test]
fn reject_extra_missing_and_wrong_vinegar_before_clock_and_keep_all_inputs() {
    let mut g = camp();
    let (table, _) = kitchen(&mut g);
    let r = Recipe::SushiPlatter;
    for &tech in r.definition().techniques {
        train(&mut g, table, tech);
    }
    for item in [Item::CookedRice, Item::BoiledEgg, Item::LightRiceVinegar] {
        give(&mut g, item, 1);
    }
    supply_order(&mut g, table, r);
    give(&mut g, Item::AgedRiceVinegar, 1);
    fill_spice_rack(&mut g, table, Item::AgedRiceVinegar);
    let start = Cook::Begin {
        recipe: r,
        mode: Mode::Challenge,
        use_prepared: false,
        sub_tick_ms: 0,
    };
    operation(&mut g, table, start, "请放齐一份挑战所需食材");
    assert!(
        g.survival()
            .unwrap()
            .chef_challenge_inputs(table)
            .is_empty()
    );
    let clicks = challenge_load(&g, table, r);
    let change = |g: &mut Game, item: Item, msg: &str| {
        let rack = g
            .survival()
            .unwrap()
            .chef_spice_rack(g.world(), table)
            .unwrap();
        let slot = rack
            .slots()
            .iter()
            .position(|s| s.is_some_and(|s| s.item == item))
            .unwrap();
        let rack = rack.position;
        operation(
            g,
            table,
            Cook::ChooseSeasoning {
                at: table,
                rack,
                slot,
            },
            msg,
        );
    };
    for click in clicks {
        let msg = if matches!(
            click,
            SurvivalAction::Chef {
                action: Cook::ChooseSeasoning { .. },
                ..
            }
        ) {
            "已选用调料，随对应工序投入"
        } else {
            "已放入工位"
        };
        action(&mut g, click, msg);
    }
    assert_eq!(g.survival().unwrap().chef_challenge_inputs(table).len(), 5);
    let untouched = |g: &Game| {
        let player = g.survival().unwrap();
        assert_eq!(player.chef_room(table).unwrap().active_mode(), None);
        assert_eq!(
            player
                .chef_room(table)
                .unwrap()
                .challenge_elapsed_ms(g.tick()),
            None
        );
        assert_eq!(player.chef_progress().dish(r).cooked, 0);
        assert_eq!(
            player
                .chef_spice_rack(g.world(), table)
                .unwrap()
                .slots()
                .iter()
                .flatten()
                .find(|s| s.item == Item::LightRiceVinegar)
                .unwrap()
                .seasoning_units(),
            Some(8)
        );
    };
    change(&mut g, Item::LightRiceVinegar, "已取消选用调料");
    operation(&mut g, table, start, "挑战调料需全部选齐");
    untouched(&g);
    change(&mut g, Item::AgedRiceVinegar, "已选用调料，随对应工序投入");
    operation(&mut g, table, start, "寿司完美挑战需要清香米醋");
    untouched(&g);
    change(&mut g, Item::AgedRiceVinegar, "已取消选用调料");
    change(&mut g, Item::LightRiceVinegar, "已选用调料，随对应工序投入");
    give(&mut g, Item::Cucumber, 1);
    let bag_slot = slot(&g, Item::Cucumber);
    operation(
        &mut g,
        table,
        Cook::Pack {
            recipe: r,
            source: Source::Bag(bag_slot),
        },
        "当前工序不收这件材料或份数已够",
    );
    untouched(&g);
    assert_eq!(count(&g, Item::Cucumber), 1);
    assert_eq!(g.survival().unwrap().chef_challenge_inputs(table).len(), 5);
    assert!(g.survival().unwrap().chef_inputs(table).is_empty());
    give(&mut g, Item::Ginger, 1);
    fill_spice_rack(&mut g, table, Item::Ginger);
    change(&mut g, Item::Ginger, "已选用调料，随对应工序投入");
    operation(
        &mut g,
        table,
        start,
        "挑战只收一份，请取回多余用料或取消多选的调料",
    );
    untouched(&g);
    change(&mut g, Item::Ginger, "已取消选用调料");
    put_pantry(&mut g, table, Item::Egg);
    operation(
        &mut g,
        table,
        Cook::Pin(Some(kitchen::CookbookRequest {
            recipe: r,
            portions: 1,
            use_prepared: false,
        })),
        "",
    );
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let p = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&p).unwrap();
        WorldStore::open(&p.join("challenge-inlet.sqlite3"))
            .unwrap()
            .save(&g)
            .unwrap();
    }
    let scratch = Scratch::new();
    let mut db = WorldStore::open(&scratch.0).unwrap();
    db.save(&g).unwrap();
    let mut g = db.load().unwrap().unwrap();
    operation(&mut g, table, start, "开始料理");
    assert!(
        g.survival()
            .unwrap()
            .chef_challenge_inputs(table)
            .is_empty()
    );
    assert_eq!(drawer_count(&g, table, Item::Egg), 1);
    assert_eq!(
        g.survival()
            .unwrap()
            .chef_room(table)
            .unwrap()
            .reserved_items()
            .count(),
        7
    );
    assert_eq!(count(&g, Item::Cucumber), 1);
}
#[test]
fn a_drawer_a_bag_and_another_stove_never_supply_a_daily_job() {
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    let a = t.checked_offset([0, 0, 1]).unwrap();
    let b = t.checked_offset([0, 0, -1]).unwrap();
    for stove in [a, b] {
        place(&mut g, stove, Item::KitchenBoilingPot);
    }
    train(&mut g, t, kitchen::Technique::Heat);
    for item in [Item::Egg, Item::BoiledWaterCup, Item::Charcoal] {
        put_pantry(&mut g, t, item);
    }
    give(&mut g, Item::Egg, 1);
    let egg = slot(&g, Item::Egg);
    let dry = work(a, W::Load(P::BoilEgg));
    operation(&mut g, t, dry, "请把所需食材放到当前工位");
    operation(
        &mut g,
        t,
        Cook::Place {
            at: b,
            source: Source::Bag(egg),
        },
        "已放入工位",
    );
    operation(
        &mut g,
        t,
        Cook::Place {
            at: a,
            source: Source::Drawer(1),
        },
        "已放入工位",
    );
    operation(&mut g, t, dry, "请把所需食材放到当前工位");
    assert_eq!(drawer_count(&g, t, Item::Egg), 1);
    let file = Scratch::new();
    let mut db = WorldStore::open(&file.0).unwrap();
    db.save(&g).unwrap();
    let mut g = db.load().unwrap().unwrap();
    assert_eq!(
        g.survival().unwrap().chef_inputs(a)[0].stack.item,
        Item::BoiledWaterCup
    );
    assert_eq!(
        g.survival().unwrap().chef_inputs(b)[0].stack.item,
        Item::Egg
    );
    operation(
        &mut g,
        t,
        Cook::Place {
            at: a,
            source: Source::Drawer(0),
        },
        "已放入工位",
    );
    operation(&mut g, t, dry, "食材已放入工位");
    operation(
        &mut g,
        t,
        work(a, W::Perform(Beat::HeatMedium, Gesture::Key)),
        "每座热工位需要一份原木或木炭",
    );
    assert_eq!(drawer_count(&g, t, Item::Charcoal), 1);
    operation(&mut g, t, Cook::Lift { at: b, slot: 0 }, "已取回材料");
    assert_eq!(count(&g, Item::Egg), 1);
    assert!(g.survival().unwrap().chef_inputs(b).is_empty());
}

#[test]
fn cutting_board_has_one_shared_position_and_failed_transfers_change_nothing() {
    let mut g = camp();
    let (t, board) = kitchen(&mut g);
    put_pantry(&mut g, t, Item::Cucumber);
    put_pantry(&mut g, t, Item::Beef);
    let beef = Cook::Place {
        at: board,
        source: Source::Drawer(1),
    };
    let cucumber = Cook::Board {
        at: board,
        source: kitchen::BoardSource::Drawer(0),
    };
    operation(&mut g, t, cucumber, "食材已放到切配板");
    operation(&mut g, t, beef, "切配板一次只能放一份");
    assert_eq!(drawer_count(&g, t, Item::Beef), 1);
    assert!(g.survival().unwrap().chef_inputs(board).is_empty());
    operation(
        &mut g,
        t,
        Cook::TakeCut { at: board, lane: 0 },
        "食材已放回暂存",
    );
    operation(&mut g, t, beef, "已放入工位");
    operation(&mut g, t, cucumber, "请先收好手头的食材");
    assert_eq!(drawer_count(&g, t, Item::Cucumber), 1);
    assert_eq!(g.survival().unwrap().chef_inputs(board).len(), 1);
    operation(&mut g, t, Cook::Lift { at: board, slot: 0 }, "已取回材料");
    assert_eq!(count(&g, Item::Beef), 1);
}

#[test]
fn oven_pan_and_pot_only_take_matching_inputs_from_the_same_drawer() {
    let mut game = camp();
    let (at, _) = kitchen(&mut game);
    let drawer = kitchen::Kitchen::from_part(at, game.world().block(at).unwrap())
        .unwrap()
        .drawer()
        .unwrap();
    let oven = drawer.checked_offset([0, 0, 1]).unwrap();
    let grill = drawer.checked_offset([0, 0, -1]).unwrap();
    let stove = at.checked_offset([0, 0, 1]).unwrap();
    for (p, item) in [
        (stove, Item::KitchenBoilingPot),
        (oven, Item::KitchenOven),
        (grill, Item::KitchenStove),
    ] {
        place(&mut game, p, item);
    }
    train(&mut game, at, kitchen::Technique::Heat);
    give(&mut game, Item::KitchenFryingPan, 1);
    aim_down(&mut game, grill);
    let pan = slot(&game, Item::KitchenFryingPan);
    action(&mut game, SurvivalAction::Load(pan), "已安装煎烤附件");
    train(&mut game, at, kitchen::Technique::Turning);
    for item in [
        Item::WheatDough,
        Item::BeefPatty,
        Item::Egg,
        Item::BoiledWaterCup,
        Item::Charcoal,
        Item::Charcoal,
        Item::Charcoal,
    ] {
        put_pantry(&mut game, at, item);
    }
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let p = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&p).unwrap();
        WorldStore::open(&p.join("hot-stations.sqlite3"))
            .unwrap()
            .save(&game)
            .unwrap();
    }
    let send = |at, slot| Cook::Place {
        at,
        source: Source::Drawer(slot),
    };
    operation(
        &mut game,
        at,
        send(oven, 1),
        "当前工序不收这件材料或份数已够",
    );
    assert_eq!(drawer_count(&game, at, Item::BeefPatty), 1);
    operation(&mut game, at, send(grill, 1), "已放入工位");
    operation(&mut game, at, send(oven, 0), "已放入工位");
    operation(&mut game, at, send(oven, 4), "已放入工位");
    operation(
        &mut game,
        at,
        send(oven, 4),
        "当前工序不收这件材料或份数已够",
    );
    assert_eq!(drawer_count(&game, at, Item::Charcoal), 2);
    action(
        &mut game,
        SurvivalAction::ChefPrep {
            at: oven,
            action: Prep::Operate(kitchen::PrepRecipe::Bread.operation()),
        },
        "备料已开始",
    );
    assert!(game.survival().unwrap().chef_inputs(oven).is_empty());
    assert_eq!(
        game.survival().unwrap().chef_inputs(grill)[0].stack.item,
        Item::BeefPatty
    );
    let out = run_task(&mut game, at, P::BoilEgg);
    assert_eq!(out, stove);
    assert_eq!(drawer_count(&game, at, Item::Charcoal), 1);
    assert!(game.survival().unwrap().chef_preparation(oven).is_some());
}

fn touch(g: &mut Game, t: BlockPosition, slot: kitchen::HandSlot, right: bool) {
    operation(g, t, Cook::Touch { slot, right }, "");
}
#[test]
fn lone_board_picks_up_splits_and_keeps_a_cut_when_the_counter_connects() {
    use kitchen::HandSlot as H;
    let mut g = camp();
    let counter = BlockPosition([7, 1, 8]);
    let board = BlockPosition([7, 2, 8]);
    place(&mut g, counter, Item::KitchenCounter);
    place(&mut g, board, Item::KitchenPrepBoard);
    give(&mut g, Item::Cucumber, 5);
    let bag = slot(&g, Item::Cucumber);
    touch(&mut g, board, H::Bag(bag), true);
    let hand = |g: &Game, at| g.survival().unwrap().chef_room(at).unwrap().cursor();
    assert_eq!(hand(&g, board).unwrap().stack.count, 3);
    assert_eq!(count(&g, Item::Cucumber), 2);
    touch(&mut g, board, H::Board(board), false);
    assert_eq!(hand(&g, board).unwrap().stack.count, 2);
    touch(&mut g, board, H::Bag(bag), false);
    assert_eq!(count(&g, Item::Cucumber), 4);
    cut_button(&mut g, board, board, false);
    strike_cut(&mut g, board, board, 0);
    let t = BlockPosition([7, 1, 7]);
    place(&mut g, t, Item::KitchenTable);
    advance(&mut g, 10);
    assert_eq!(
        g.survival().unwrap().kitchen_owner(g.world(), board),
        Some(t)
    );
    touch(&mut g, t, H::Board(board), false);
    let state = kitchen::PreparationState::Cut(kitchen::CutStyle::Slice);
    assert_eq!(hand(&g, t).unwrap().portion.unwrap().state, state);
    operation(
        &mut g,
        t,
        Cook::Touch {
            slot: H::Bag(bag),
            right: false,
        },
        "半成品只能放回本厨房",
    );
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&g).unwrap();
    let mut g = store.load().unwrap().unwrap();
    assert_eq!(hand(&g, t).unwrap().portion.unwrap().state, state);
    touch(&mut g, t, H::Inlet(t, None), false);
    assert_eq!(
        g.survival().unwrap().chef_inputs(t)[0]
            .portion
            .unwrap()
            .state,
        state
    );
    touch(&mut g, t, H::Inlet(t, Some(0)), false);
    operation(&mut g, t, Cook::Settle, "");
    assert!(hand(&g, t).is_none());
    assert_eq!(
        g.survival().unwrap().chef_preparations(g.world(), t).len(),
        1
    );
}

#[test]
fn a_bowl_matches_actual_materials_and_returns_output_to_the_hand() {
    use kitchen::HandSlot as H;
    let mut g = camp();
    let b = BlockPosition([7, 2, 8]);
    place(&mut g, BlockPosition([7, 1, 8]), Item::KitchenCounter);
    place(&mut g, b, Item::KitchenMixingBowl);
    let prep = |action| SurvivalAction::ChefPrep { at: b, action };
    let mix = prep(Prep::Operate(kitchen::PrepOperation::Mix));
    give(&mut g, Item::FineFlour, 2);
    give(&mut g, Item::BoiledWaterCup, 1);
    let add = |g: &mut Game, it| {
        let i = slot(g, it);
        touch(g, b, H::Bag(i), false);
        touch(g, b, H::Inlet(b, None), false);
    };
    add(&mut g, Item::FineFlour);
    action(&mut g, mix, "请核对工位上的用料");
    add(&mut g, Item::BoiledWaterCup);
    action(&mut g, mix, "请先练习对应技法");
    operation(
        &mut g,
        b,
        Cook::BeginPractice { at: b, cut: None },
        "当前工位没有练习",
    );
    let rolling = BlockPosition([8, 2, 8]);
    place(&mut g, BlockPosition([8, 1, 8]), Item::KitchenCounter);
    place(&mut g, rolling, Item::KitchenRollingBoard);
    train(&mut g, rolling, kitchen::Technique::Assembly);
    aim_down(&mut g, b);
    action(&mut g, mix, "备料已开始");
    advance(&mut g, 130);
    action(&mut g, prep(Prep::Pickup { right: true }), "");
    assert_eq!(count(&g, Item::DirectDough), 0);
    assert_eq!(
        g.survival()
            .unwrap()
            .chef_room(b)
            .unwrap()
            .cursor()
            .unwrap()
            .stack
            .item,
        Item::DirectDough
    );
    operation(&mut g, b, Cook::Settle, "");
    assert_eq!(count(&g, Item::DirectDough), 1);
    action(&mut g, prep(Prep::Pickup { right: false }), "");
    operation(&mut g, b, Cook::Settle, "");
    assert_eq!(count(&g, Item::DirectDough), 2);
}
#[test]
fn deep_pot_on_its_own_and_on_a_stove_has_distinct_bounds() {
    use kitchen::Fixture as F;
    let mut g = camp();
    let at = BlockPosition([7, 1, 7]);
    give(&mut g, Item::KitchenBoilingPot, 1);
    aim_down(&mut g, BlockPosition([7, 0, 7]));
    let s = slot(&g, Item::KitchenBoilingPot);
    action(&mut g, SurvivalAction::Place(s), "Block placed");
    assert_eq!(F::at(g.world(), at), Some(F::Pot));
    assert_eq!(F::Pot.height(), 0.5);
    let stove = BlockPosition([7, 1, 8]);
    place(&mut g, stove, Item::KitchenBoilingPot);
    assert_eq!(F::at(g.world(), stove), Some(F::Stew));
    assert_eq!(F::Stew.height(), 21. / 16.);
    place(&mut g, BlockPosition([7, 2, 8]), Item::KitchenSteamer);
    aim_down(&mut g, BlockPosition([7, 2, 8]));
    assert_eq!(F::at(g.world(), BlockPosition([7, 2, 8])), Some(F::Steamer));
}

#[test]
fn local_appliances_and_removable_mounts_need_no_hub_or_recipe() {
    use kitchen::Fixture as F;
    let mut game = camp();
    let counter = BlockPosition([7, 1, 6]);
    let board = BlockPosition([7, 2, 6]);
    let stove = BlockPosition([8, 1, 6]);
    place(&mut game, counter, Item::KitchenCounter);
    place(&mut game, board, Item::KitchenPrepBoard);
    place(&mut game, stove, Item::KitchenBoilingPot);
    give(&mut game, Item::KitchenFryingPan, 1);
    aim_down(&mut game, stove);
    let pan = slot(&game, Item::KitchenFryingPan);
    action(&mut game, SurvivalAction::Load(pan), "已安装煎烤附件");
    assert_eq!(count(&game, Item::KitchenBoilingPot), 1);
    assert_eq!(F::at(game.world(), stove), Some(F::Grill));
    let pot = slot(&game, Item::KitchenBoilingPot);
    action(&mut game, SurvivalAction::Load(pot), "已装上厨房煮锅");
    assert_eq!(count(&game, Item::KitchenFryingPan), 1);
    let separate = BlockPosition([6, 1, 6]);
    give(&mut game, Item::KitchenBoilingPot, 1);
    aim_down(&mut game, BlockPosition([6, 0, 6]));
    let pot = slot(&game, Item::KitchenBoilingPot);
    action(&mut game, SurvivalAction::Place(pot), "Block placed");
    assert_eq!(F::at(game.world(), separate), Some(F::Pot));
    place(&mut game, BlockPosition([9, 1, 6]), Item::KitchenBoilingPot);
    place(&mut game, BlockPosition([9, 2, 6]), Item::KitchenSteamer);
    train(&mut game, board, kitchen::Technique::Cutting);
    train(&mut game, stove, kitchen::Technique::Heat);
    for item in [
        Item::Pork,
        Item::Cucumber,
        Item::Egg,
        Item::BoiledWaterCup,
        Item::Charcoal,
        Item::KitchenSkewers,
    ] {
        give(&mut game, item, 1);
    }
    assert!(game.survival().unwrap().chef_requested_recipe().is_none());
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let out = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&out).unwrap();
        WorldStore::open(&out.join("modules.sqlite3"))
            .unwrap()
            .save(&game)
            .unwrap();
    }
    let pork = slot(&game, Item::Pork);
    use kitchen::HandSlot as H;
    touch(&mut game, board, H::Bag(pork), false);
    touch(&mut game, board, H::Board(board), false);
    action(
        &mut game,
        SurvivalAction::ChefPrep {
            at: board,
            action: Prep::Operate(kitchen::PrepOperation::Trim),
        },
        "备料已开始",
    );
    advance(&mut game, 66);
    assert_eq!(
        game.survival()
            .unwrap()
            .chef_preparation(board)
            .unwrap()
            .output
            .unwrap()
            .item,
        Item::PorkRibs
    );
    let egg = slot(&game, Item::Egg);
    touch(&mut game, stove, H::Bag(egg), false);
    touch(&mut game, stove, H::Inlet(stove, None), false);
    aim_down(&mut game, stove);
    let pan = slot(&game, Item::KitchenFryingPan);
    action(
        &mut game,
        SurvivalAction::Load(pan),
        "请先清空灶上用料和成品",
    );
    assert_eq!(F::at(game.world(), stove), Some(F::Stew));
    assert_eq!(count(&game, Item::KitchenFryingPan), 1);
}
