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
    for (item, mut n) in r.ingredients().chain(r.tools().iter().map(|&v| (v, 1))) {
        while n > 0 {
            let available = bag
                .iter()
                .flatten()
                .find(|s| s.item == item)
                .and_then(|s| s.seasoning_units())
                .unwrap_or(1);
            let bag_slot = pick(&mut bag, |i| i == item);
            n = n.saturating_sub(u16::from(available));
            actions.push(prep(Prep::Put {
                bag_slot,
                all: false,
            }));
        }
    }
    if r.needs_fire() && g.survival().unwrap().chef_fire_ticks(at) <= r.ticks() {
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
            Input::OptionalChili if !parts.iter().any(|p| p.item == Item::Chili) => continue,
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
                                && (!challenge
                                    || v.item != Item::AgedRiceVinegar
                                    || !rack
                                        .slots()
                                        .iter()
                                        .flatten()
                                        .any(|s| s.item == Item::LightRiceVinegar))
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
        let source = if let Some(i) = player.chef_vessel_rack(g.world(), t).and_then(|b| {
            b.slots()
                .iter()
                .position(|s| s.is_some_and(|s| s.item == v))
        }) {
            Source::Vessels(i)
        } else if let Some(i) = food.iter().position(|s| s.is_some_and(|s| s.item == v)) {
            Source::Drawer(i)
        } else {
            Source::Bag(slot(g, v))
        };
        every.push(Cook::Place { at, source });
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
    if let W::Load(process) | W::LoadManual(process) = op
        && !g
            .survival()
            .unwrap()
            .chef_progress()
            .mastered(process.skill())
    {
        train(g, t, process.skill());
    }
    let rule = match op {
        W::Load(process) | W::LoadManual(process) => process.rule(),
        W::Perform(_, _) => job(g, t, at).process().rule(),
        _ => unreachable!(),
    };
    let parts = g.survival().unwrap().chef_preparations(g.world(), t);
    let mut actions = match op {
        W::Load(process) | W::LoadManual(process) => {
            let needs = rule.load_for(|state| parts.iter().any(|p| p.state == state));
            let bowl = process.initial_vessel(&needs);
            placements(g, t, at, &needs, 0, bowl, false)
        }
        W::Perform(beat, _) => {
            let job = job(g, t, at);
            let vessel = match rule.result {
                kitchen::Output::Dish(r)
                    if beat == Beat::Serve
                        && !matches!(job.process(), P::SteamEgg | P::PreparedRice | P::DanDan) =>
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
                usize::from(
                    job.heat_needed_ticks()
                        > g.survival().unwrap().chef_fire_ticks(at).saturating_sub(1),
                ),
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
    let fuel = g
        .survival()
        .unwrap()
        .chef_cold_sites(g.world(), t, r)
        .unwrap_or_else(|| def.lanes.iter().filter(|v| v.site.hot()).count());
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
        "灶火不足，请加原木或木炭",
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
    action(&mut game, SurvivalAction::Load(pan), "请先取走工位上的用料");
    assert_eq!(F::at(game.world(), stove), Some(F::Stew));
    assert_eq!(count(&game, Item::KitchenFryingPan), 1);
}

fn aim_at_base(g: &mut Game, base: BlockPosition) {
    let [x, y, z] = base.0.map(|v| v as f32);
    let mut snap = g.snapshot();
    snap.player.feet = [x + 0.5, y, z + 2.5];
    snap.player.yaw = 0.;
    snap.player.pitch = -0.53;
    snap.player.horizontal_motion = [0.; 2];
    snap.player.vertical_speed = 0.;
    *g = Game::restore(snap).unwrap();
    assert_eq!(g.aim().unwrap().block, base);
}

pub(super) fn take_tool(g: &Game, hit: BlockPosition) -> SurvivalAction {
    let (at, item) = g
        .survival()
        .unwrap()
        .kitchen_tool_at(g.world(), hit)
        .expect("removable tool");
    SurvivalAction::TakeKitchenTool { at, item }
}
#[test]
fn kitchen_detach_top_first_revalidates_the_layer_and_keeps_the_base() {
    use kitchen::Fixture as F;
    let mut g = camp();
    let stove = BlockPosition([7, 1, 8]);
    let basket = BlockPosition([7, 2, 8]);
    place(&mut g, stove, Item::KitchenBoilingPot);
    let before = g.world().block(stove);
    place(&mut g, basket, Item::KitchenSteamer);
    let take = take_tool(&g, stove);
    assert_eq!(take, take_tool(&g, basket));
    aim_down(&mut g, basket);
    action(&mut g, take, "已取下蒸屉");
    assert_eq!(count(&g, Item::KitchenSteamer), 1);
    assert_eq!(count(&g, Item::KitchenBoilingPot), 0);
    assert_eq!(g.world().block(stove), before);
    assert_eq!(g.world().block(basket), Some(AIR));
    aim_down(&mut g, stove);
    action(&mut g, take, "请重新对准要取下的厨具");
    assert_eq!(count(&g, Item::KitchenSteamer), 1);
    aim_down(&mut g, stove);
    let selected = slot(&g, Item::KitchenSteamer);
    action(&mut g, SurvivalAction::Place(selected), "Block placed");
    aim_at_base(&mut g, stove);
    assert_eq!(g.aim().unwrap().block, stove);
    action(&mut g, take, "已取下蒸屉");
    assert_eq!(g.world().block(stove), before);
    let take = take_tool(&g, stove);
    action(&mut g, take, "已取下厨具");
    assert_eq!(count(&g, Item::KitchenBoilingPot), 1);
    assert_eq!(F::at(g.world(), stove), Some(F::Grill));
    for item in [Item::KitchenFryingPan, Item::KitchenSkewers] {
        give(&mut g, item, 1);
        aim_down(&mut g, stove);
        let hand = slot(&g, item);
        action(&mut g, SurvivalAction::Load(hand), "已安装煎烤附件");
        let take = take_tool(&g, stove);
        action(&mut g, take, "已取下厨具");
        assert_eq!(count(&g, item), 1);
        assert_eq!(F::at(g.world(), stove), Some(F::Grill));
        assert!(
            g.survival()
                .unwrap()
                .kitchen_tool_at(g.world(), stove)
                .is_none()
        );
    }
}
#[test]
fn kitchen_detach_never_interrupts_steam_or_charges_a_full_bag() {
    let mut g = camp();
    let stove = BlockPosition([7, 1, 8]);
    let basket = BlockPosition([7, 2, 8]);
    place(&mut g, stove, Item::KitchenBoilingPot);
    place(&mut g, basket, Item::KitchenSteamer);
    give(&mut g, Item::Egg, 1);
    let egg = slot(&g, Item::Egg);
    operation(
        &mut g,
        stove,
        Cook::Place {
            at: stove,
            source: Source::Bag(egg),
        },
        "已放入工位",
    );
    let take = take_tool(&g, basket);
    aim_down(&mut g, basket);
    action(&mut g, take, "请先取走工位上的用料");
    action(&mut g, SurvivalAction::Mine(35), "请先取走工位上的用料");
    assert_eq!(g.survival().unwrap().chef_inputs(stove).len(), 1);
    operation(
        &mut g,
        stove,
        Cook::Lift { at: stove, slot: 0 },
        "已取回材料",
    );
    while g
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .any(Option::is_none)
    {
        give(&mut g, Item::Dirt, Item::Dirt.capacity().min(64));
    }
    aim_down(&mut g, basket);
    action(&mut g, take, "背包已满，厨具留在原位");
    assert_eq!(count(&g, Item::KitchenSteamer), 0);
    assert_eq!(
        kitchen::Fixture::at(g.world(), basket),
        Some(kitchen::Fixture::Steamer)
    );
}
#[test]
fn kitchen_detach_protects_a_working_bowl_and_its_support_until_every_output_is_taken() {
    let mut g = camp();
    let base = BlockPosition([7, 1, 8]);
    let bowl = BlockPosition([7, 2, 8]);
    let (hub, _) = kitchen(&mut g);
    place(&mut g, base, Item::KitchenCounter);
    place(&mut g, bowl, Item::KitchenMixingBowl);
    train(&mut g, hub, kitchen::Technique::Assembly);
    give(&mut g, Item::FineFlour, 2);
    give(&mut g, Item::BoiledWaterCup, 1);
    aim_down(&mut g, bowl);
    start_prep(&mut g, bowl, kitchen::PrepRecipe::DirectDough);
    let take = take_tool(&g, base);
    assert_eq!(take, take_tool(&g, bowl));
    action(&mut g, take, "厨具正在加工，请先完成或停止加工");
    aim_at_base(&mut g, base);
    assert_eq!(g.aim().unwrap().block, base);
    action(
        &mut g,
        SurvivalAction::Mine(35),
        "厨具正在加工，请先完成或停止加工",
    );
    advance(&mut g, 130);
    aim_down(&mut g, bowl);
    action(&mut g, take, "请先取走成品和返还的器具");
    let prep = |action| SurvivalAction::ChefPrep { at: bowl, action };
    action(&mut g, prep(Prep::Pickup { right: false }), "");
    operation(&mut g, hub, Cook::Settle, "");
    assert_eq!(count(&g, Item::DirectDough), 2);
    action(&mut g, take, "请先取走成品和返还的器具");
    action(&mut g, prep(Prep::Pickup { right: false }), "");
    operation(&mut g, hub, Cook::Settle, "");
    action(&mut g, take, "已取下厨具");
    assert_eq!(count(&g, Item::KitchenMixingBowl), 1);
    assert_eq!(count(&g, Item::Cup), 1);
    assert_eq!(
        kitchen::Fixture::at(g.world(), base),
        Some(kitchen::Fixture::Counter)
    );
    assert!(
        !g.survival()
            .unwrap()
            .chef_connection(g.world(), hub)
            .devices
            .iter()
            .any(|d| d.at == bowl)
    );
}

#[test]
fn kitchen_detach_respects_rack_stock_and_only_the_tool_being_practised() {
    let mut g = camp();
    let (hub, board) = kitchen(&mut g);
    install_spice_rack(&mut g, hub);
    give(&mut g, Item::FineSalt, 1);
    fill_spice_rack(&mut g, hub, Item::FineSalt);
    let rack = g
        .survival()
        .unwrap()
        .chef_spice_rack(g.world(), hub)
        .unwrap()
        .position;
    aim_down(&mut g, rack);
    let take = take_tool(&g, rack);
    action(&mut g, take, "请先清空并关好架子");
    assert_eq!(count(&g, Item::KitchenSpiceRack), 0);
    take_spice(&mut g, hub, Item::FineSalt);
    aim_down(&mut g, board);
    operation(
        &mut g,
        hub,
        Cook::BeginPractice {
            at: board,
            cut: Some(kitchen::CutStyle::Slice),
        },
        "已开始独立练习",
    );
    let board_take = take_tool(&g, board);
    action(&mut g, board_take, "请先结束这件厨具的练习");
    aim_down(&mut g, rack);
    action(&mut g, take, "已取下厨具");
    assert_eq!(count(&g, Item::KitchenSpiceRack), 1);
    assert!(g.survival().unwrap().output_bin(rack).is_none());
    assert!(
        g.survival()
            .unwrap()
            .chef_room(hub)
            .unwrap()
            .lesson()
            .is_some()
    );
}

#[test]
fn empty_stoves_spend_ticks_not_dishes_and_keep_their_own_fire_on_reload() {
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    let a = t.checked_offset([0, 0, -1]).unwrap();
    let b = t.checked_offset([0, 0, 1]).unwrap();
    place(&mut g, a, Item::KitchenBoilingPot);
    place(&mut g, b, Item::KitchenOven);
    let fire = |g: &Game, at| g.survival().unwrap().chef_fire_ticks(at);
    let ignite = |at| SurvivalAction::ChefPrep {
        at,
        action: Prep::Ignite,
    };
    action(&mut g, ignite(a), "请放入原木或木炭");
    for (at, item, full) in [
        (a, engine_core::content::ALL_LOGS[0], 3000),
        (b, Item::Charcoal, 6000),
    ] {
        give(&mut g, item, 1);
        let bag_slot = slot(&g, item);
        action(
            &mut g,
            SurvivalAction::ChefPrep {
                at,
                action: Prep::Put {
                    bag_slot,
                    all: false,
                },
            },
            "已放入工位",
        );
        assert_eq!(fire(&g, at), 0);
        action(&mut g, ignite(at), "已点火");
        assert!((full - 1..=full).contains(&fire(&g, at)));
        action(&mut g, ignite(at), "灶火尚未熄灭");
        assert_eq!(count(&g, item), 0);
    }
    let (left, right) = (fire(&g, a), fire(&g, b));
    let mut g = Game::restore(g.snapshot()).unwrap();
    advance(&mut g, left as u16);
    assert_eq!(fire(&g, a), 0);
    assert_eq!(fire(&g, b), right - left);
}
