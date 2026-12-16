//! Replays interact with one device at a time. There is deliberately no
//! API to submit the list of processes to the kitchen.
use super::*;
use kitchen::{BoardSource, CutStyle, Process as P, WorkAction as W};

pub(super) fn work(at: BlockPosition, action: W) -> Cook {
    Cook::Work { at, action }
}
pub(super) fn job(g: &Game, table: BlockPosition, at: BlockPosition) -> &kitchen::StationJob {
    g.survival()
        .unwrap()
        .chef_room(table)
        .unwrap()
        .job(at)
        .expect("independent work at device")
}
pub(super) fn device(game: &Game, table: BlockPosition, kind: kitchen::Fixture) -> BlockPosition {
    game.survival()
        .unwrap()
        .chef_connection(game.world(), table)
        .devices
        .iter()
        .find(|d| d.fixture == kind)
        .unwrap()
        .at
}
pub(super) fn load(g: &mut Game, table: BlockPosition, at: BlockPosition, p: P) {
    station_step(g, table, at, W::Load(p), "食材已放入工位");
    assert!(
        g.survival()
            .unwrap()
            .chef_room(table)
            .unwrap()
            .recipe()
            .is_none()
    );
}
pub(super) fn finish_task(g: &mut Game, table: BlockPosition, at: BlockPosition) {
    for _ in 0..16 {
        let current = job(g, table, at);
        let Some(step) = current.current() else {
            return;
        };
        let delay = current.remaining_ms().div_ceil(50);
        let is_last = current.index() + 1 == current.process().rule().steps.len();
        let zone = current.process().rule().steps[..current.index()]
            .iter()
            .filter(|s| s.beat == Beat::Arrange)
            .count()
            % 3;
        // A non-standard arrangement catches accidental fallback to the stock platter.
        let zone = if current.process() == P::Sushi {
            [2, 0, 1][zone]
        } else {
            zone
        };
        let outcome = if !is_last {
            "完成一步"
        } else if matches!(current.process().rule().result, kitchen::Output::Dish(_)) {
            "料理出餐"
        } else {
            "备料完成"
        };
        let gesture = match step.beat {
            Beat::Press => Gesture::Press { held_ms: 1250 },
            Beat::Arrange => Gesture::Drop {
                point: [[200, 500, 800][zone], 500],
                zone: zone as u8,
            },
            _ => Gesture::Key,
        };
        advance(g, delay as u16);
        station_step(g, table, at, W::Perform(step.beat, gesture), outcome);
    }
    panic!("operation did not finish")
}
pub(super) fn run_task(g: &mut Game, table: BlockPosition, p: P) -> BlockPosition {
    let at = p
        .rule()
        .site
        .fixture()
        .map_or(table, |f| device(g, table, f));
    load(g, table, at, p);
    finish_task(g, table, at);
    if matches!(p.rule().result, kitchen::Output::Intermediate(_)) {
        operation(g, table, work(at, W::Collect), "备料已留在本厨房");
    }
    at
}
pub(super) fn load_cut(g: &mut Game, table: BlockPosition, board: BlockPosition, item: Item) {
    let source = match item {
        Item::Ginger | Item::Chili | Item::Garlic | Item::DriedChili => BoardSource::Seasoning(
            g.survival()
                .unwrap()
                .chef_spice_rack(g.world(), table)
                .unwrap()
                .slots()
                .iter()
                .position(|s| s.is_some_and(|v| v.item == item))
                .unwrap(),
        ),
        Item::DirectDough => BoardSource::Preparation(
            g.survival()
                .unwrap()
                .chef_preparations(g.world(), table)
                .iter()
                .find(|p| p.state == kitchen::PreparationState::Sheet)
                .unwrap()
                .slot,
        ),
        Item::ChickenLeg => BoardSource::Preparation(
            g.survival()
                .unwrap()
                .chef_preparations(g.world(), table)
                .iter()
                .find(|v| v.state == kitchen::PreparationState::PoachedChicken)
                .unwrap()
                .slot,
        ),
        _ => BoardSource::Drawer(
            g.survival()
                .unwrap()
                .chef_staging_slots(g.world(), table)
                .iter()
                .position(|s| s.is_some_and(|v| v.item == item))
                .unwrap(),
        ),
    };
    operation(
        g,
        table,
        Cook::Board { at: board, source },
        "食材已放到切配板",
    );
}
pub(super) fn cut(g: &mut Game, table: BlockPosition, item: Item, style: CutStyle) {
    let at = device(g, table, kitchen::Fixture::Board);
    load_cut(g, table, at, item);
    operation(
        g,
        table,
        Cook::SelectCut { at, lane: 0, style },
        style.label(),
    );
    operation(
        g,
        table,
        Cook::StartCut {
            at,
            lane: 0,
            assisted: false,
        },
        "切配开始",
    );
    strike_cut(g, table, at, 0);
    operation(g, table, Cook::TakeCut { at, lane: 0 }, "切配件已收好");
}
pub(crate) fn collect(g: &mut Game, table: BlockPosition, at: BlockPosition) {
    operation(g, table, work(at, W::Collect), "已取出料理");
}
pub(super) fn sheet(g: &mut Game, table: BlockPosition) {
    let rolling = device(g, table, kitchen::Fixture::Rolling);
    let slot = g
        .survival()
        .unwrap()
        .chef_staging_slots(g.world(), table)
        .iter()
        .position(|v| v.is_some_and(|s| s.item == Item::DirectDough))
        .unwrap();
    operation(
        g,
        table,
        Cook::Take {
            area: Area::Staging,
            slot,
        },
        "",
    );
    set_dough(g, rolling, false);
    let act = |action| SurvivalAction::ChefPrep {
        at: rolling,
        action,
    };
    action(g, act(kitchen::PrepAction::Roll { all: false }), "开始擀皮");
    advance(g, 110);
    action(g, act(kitchen::PrepAction::StoreSheets), "面皮已收好");
}
pub(crate) fn daily(g: &mut Game, table: BlockPosition, r: Recipe) -> BlockPosition {
    use CutStyle::*;
    let terminal = match r {
        Recipe::BeefCurryRice => {
            for i in [Item::Beef, Item::Carrot, Item::Onion] {
                cut(g, table, i, Dice);
            }
            for p in [P::PlainRice, P::Slurry, P::Curry] {
                run_task(g, table, p);
            }
            P::PlateCurry
        }
        Recipe::CuminLamb => {
            cut(g, table, Item::Mutton, Dice);
            cut(g, table, Item::Onion, Slice);
            run_task(g, table, P::ThreadMeat);
            P::RoastSkewers
        }
        Recipe::SweetSourFish => {
            cut(g, table, Item::CleanedWholeFish, Slice);
            run_task(g, table, P::MixFishGlaze);
            P::GlazeFish
        }
        Recipe::ApplePie => {
            for _ in 0..2 {
                cut(g, table, Item::Apple, Slice);
            }
            for p in [P::MixPastry, P::RollShell, P::SweetenApples, P::FillPie] {
                run_task(g, table, p);
            }
            P::BakePie
        }
        Recipe::Cheesecake => {
            for p in [P::Crust, P::CheeseMix, P::PourCheese] {
                run_task(g, table, p);
            }
            P::BakeCheese
        }
        Recipe::FruitCake => {
            for p in [P::CakeMix, P::BakeCake] {
                run_task(g, table, p);
            }
            cut(g, table, Item::Strawberry, Slice);
            cut(g, table, Item::Apple, Slice);
            P::DecorateCake
        }
        Recipe::ShepherdsPie => {
            for i in [Item::Mutton, Item::Carrot, Item::Onion] {
                cut(g, table, i, Dice);
            }
            run_task(g, table, P::BrownMutton);
            run_task(g, table, P::TopWithMash);
            P::BakeMash
        }
        Recipe::Pizza => {
            run_task(g, table, P::RollPizza);
            cut(g, table, Item::WhiteMushroom, Slice);
            cut(g, table, Item::CookedHam, Slice);
            run_task(g, table, P::TopPizza);
            P::BakePizza
        }
        Recipe::SoupDumplings => {
            sheet(g, table);
            cut(g, table, Item::Pork, Dice);
            for p in [P::ThinSheet, P::Aspic, P::SealDumplings] {
                run_task(g, table, p);
            }
            P::SteamDumplings
        }
        Recipe::ScallionPancake => {
            sheet(g, table);
            run_task(g, table, P::LayerScallions);
            run_task(g, table, P::FlattenRoll);
            P::FryPancake
        }
        Recipe::DanDanNoodles => {
            for p in [P::PullNoodles, P::FryMince, P::SeasonBowl, P::BoilNoodles] {
                run_task(g, table, p);
            }
            P::DanDan
        }
        Recipe::ZhajiangNoodles => {
            sheet(g, table);
            for i in [Item::DirectDough, Item::Cucumber, Item::Carrot] {
                cut(g, table, i, Shred);
            }
            run_task(g, table, P::BoilNoodles);
            run_task(g, table, P::SlowSauce);
            P::PlateSauce
        }
        Recipe::OilSplashedNoodles => {
            sheet(g, table);
            cut(g, table, Item::DirectDough, Slice);
            cut(g, table, Item::Garlic, Dice);
            cut(g, table, Item::DriedChili, Dice);
            for p in [P::BoilWide, P::TopNoodles, P::HeatOil] {
                run_task(g, table, p);
            }
            P::Splash
        }
        Recipe::GrainBeanBowl => {
            cut(g, table, Item::Carrot, Shred);
            P::Beans
        }
        Recipe::MeatWrap => {
            cut(g, table, Item::RoastedMeat, Slice);
            cut(g, table, Item::Cabbage, Slice);
            P::Wrap
        }
        Recipe::Potstickers => {
            let rolling = device(g, table, kitchen::Fixture::Rolling);
            let slot = g
                .survival()
                .unwrap()
                .chef_staging_slots(g.world(), table)
                .iter()
                .position(|s| s.is_some_and(|v| v.item == Item::DirectDough))
                .unwrap();
            operation(
                g,
                table,
                Cook::Take {
                    area: Area::Staging,
                    slot,
                },
                "",
            );
            set_dough(g, rolling, false);
            action(
                g,
                SurvivalAction::ChefPrep {
                    at: rolling,
                    action: kitchen::PrepAction::Roll { all: false },
                },
                "开始擀皮",
            );
            cut(g, table, Item::Pork, Dice);
            cut(g, table, Item::Cabbage, Dice);
            action(
                g,
                SurvivalAction::ChefPrep {
                    at: rolling,
                    action: kitchen::PrepAction::StoreSheets,
                },
                "面皮已收好",
            );
            run_task(g, table, P::Fill);
            P::FryDumplings
        }
        Recipe::WhiteCutChicken => {
            run_task(g, table, P::Poach);
            cut(g, table, Item::ChickenLeg, Slice);
            run_task(g, table, P::Sauce);
            P::ChickenPlate
        }
        Recipe::BeefPotatoStew => {
            cut(g, table, Item::Potato, Dice);
            P::BeefStew
        }
        Recipe::FreshFishPorridge => {
            cut(g, table, Item::FishMeat, Slice);
            cut(g, table, Item::Ginger, Shred);
            let at = device(g, table, kitchen::Fixture::Stew);
            load(g, table, at, P::PorridgeBase);
            finish_task(g, table, at);
            operation(
                g,
                table,
                work(at, W::Continue(P::Sear)),
                "当前锅里的食材不能接续这道工序",
            );
            operation(
                g,
                table,
                work(at, W::Continue(P::FishPorridge)),
                "沿用原锅食材",
            );
            finish_task(g, table, at);
            return at;
        }
        Recipe::MashedPotatoes => {
            run_task(g, table, P::Mash);
            P::PlateMash
        }
        Recipe::SeasonalFruitPlate => {
            cut(g, table, Item::Apple, Slice);
            P::Fruit
        }
        Recipe::CucumberSalad => {
            cut(g, table, Item::Cucumber, Slice);
            P::Toss
        }
        Recipe::BoiledEgg => P::BoilEgg,
        Recipe::SteamedEgg => {
            run_task(g, table, P::BeatEgg);
            P::SteamEgg
        }
        Recipe::MushroomSoup => P::Soup,
        Recipe::HainanChickenRice => {
            run_task(g, table, P::Poach);
            cut(g, table, Item::ChickenLeg, Slice);
            run_task(g, table, P::RiceInStock);
            P::ChickenRice
        }
        Recipe::SushiPlatter => {
            run_task(g, table, P::VinegarRice);
            cut(g, table, Item::RoastedFish, Slice);
            cut(g, table, Item::BoiledEgg, Slice);
            cut(g, table, Item::Cucumber, Shred);
            P::Sushi
        }
        Recipe::CenturyEggPorkCongee => {
            run_task(g, table, P::PorridgeBase);
            cut(g, table, Item::LeanPork, Slice);
            cut(g, table, Item::CenturyEgg, Slice);
            P::EggMeatCongee
        }
        Recipe::ClaypotRice => P::Claypot,
        Recipe::YellowBraisedChicken => {
            cut(g, table, Item::RawChicken, Dice);
            cut(g, table, Item::Potato, Dice);
            cut(g, table, Item::WhiteMushroom, Slice);
            P::BraiseChicken
        }
        Recipe::TomatoBeefBrisket => {
            cut(g, table, Item::BeefBrisket, Dice);
            cut(g, table, Item::Tomato, Dice);
            cut(g, table, Item::Tomato, Slice);
            P::BraiseBeef
        }
        Recipe::RedBraisedPork => {
            cut(g, table, Item::PorkBelly, Dice);
            P::GlazePork
        }
        Recipe::PickledCabbageFish => {
            cut(g, table, Item::FishMeat, Slice);
            P::SourFish
        }
        Recipe::SteamedFish => {
            cut(g, table, Item::CleanedWholeFish, Slice);
            run_task(g, table, P::SteamWhole);
            P::DressFish
        }
        Recipe::CaramelPudding => {
            run_task(g, table, P::Caramel);
            run_task(g, table, P::FillCustard);
            run_task(g, table, P::SteamCustard);
            P::InvertCustard
        }
        Recipe::HomestyleTofu => {
            cut(g, table, Item::Tofu, Slice);
            cut(g, table, Item::Chili, Slice);
            cut(g, table, Item::WhiteMushroom, Slice);
            P::FryTofu
        }
        Recipe::TofuSoup => {
            cut(g, table, Item::WhiteMushroom, Slice);
            cut(g, table, Item::Tofu, Dice);
            P::TofuBroth
        }
        Recipe::EightTreasureCongee => P::Congee,
        Recipe::CenturyEggTofu => {
            cut(g, table, Item::Tofu, Slice);
            cut(g, table, Item::CenturyEgg, Slice);
            run_task(g, table, P::Dressing);
            P::TofuPlate
        }
        Recipe::SweetSourRibs => {
            cut(g, table, Item::PorkRibs, Dice);
            run_task(g, table, P::SimmerRibs);
            run_task(g, table, P::SweetSour);
            run_task(g, table, P::Glaze);
            P::PlateRibs
        }
        Recipe::PanFriedBuns => {
            run_task(g, table, P::RollBun);
            cut(g, table, Item::Pork, Dice);
            run_task(g, table, P::Aspic);
            run_task(g, table, P::SealBun);
            P::FryBun
        }
        Recipe::LanzhouBeefNoodles => {
            run_task(g, table, P::PullNoodles);
            cut(g, table, Item::RoastedMeat, Slice);
            run_task(g, table, P::HeatStock);
            run_task(g, table, P::BoilNoodles);
            P::BeefNoodles
        }
        Recipe::Burger => {
            cut(g, table, Item::Bread, Slice);
            run_task(g, table, P::Toast);
            cut(g, table, Item::Cabbage, Shred);
            run_task(g, table, P::Sear);
            P::StackBurger
        }
    };
    let finished = run_task(g, table, terminal);
    assert_eq!(
        job(g, table, finished).serving().unwrap().item,
        r.definition().product
    );
    finished
}

#[test]
fn two_stoves_and_a_board_advance_independently_across_notes_and_reload() {
    let mut g = camp();
    let (t, b) = kitchen(&mut g);
    let a = t.checked_offset([0, 0, 1]).unwrap();
    let second = t.checked_offset([0, 0, -1]).unwrap();
    for p in [a, second] {
        place(&mut g, p, Item::KitchenBoilingPot);
    }
    for item in [
        Item::Egg,
        Item::BoiledWaterCup,
        Item::Rice,
        Item::ChickenStock,
        Item::ChickenStock,
        Item::Charcoal,
        Item::Charcoal,
        Item::Cucumber,
    ] {
        put_pantry(&mut g, t, item);
    }
    load(&mut g, t, a, P::BoilEgg);
    operation(
        &mut g,
        t,
        work(a, W::Load(P::RiceInStock)),
        "这件厨具正在使用",
    );
    assert_eq!(drawer_count(&g, t, Item::Rice), 1);
    load(&mut g, t, second, P::RiceInStock);
    let heat = W::Perform(Beat::HeatMedium, Gesture::Key);
    station_step(&mut g, t, a, heat, "完成一步");
    assert_eq!(drawer_count(&g, t, Item::Charcoal), 1);
    advance(&mut g, 20);
    station_step(&mut g, t, second, heat, "完成一步");
    operation(
        &mut g,
        t,
        Cook::Pin(Some(kitchen::CookbookRequest {
            recipe: Recipe::Burger,
            portions: 2,
            use_prepared: false,
        })),
        "",
    );
    load_cut(&mut g, t, b, Item::Cucumber);
    cut_button(&mut g, t, b, false);
    strike_cut(&mut g, t, b, 0);
    operation(&mut g, t, Cook::Pin(None), "");
    assert_eq!(drawer_count(&g, t, Item::Charcoal), 0);
    let times = [
        job(&g, t, a).remaining_ms(),
        job(&g, t, second).remaining_ms(),
    ];
    assert!(times[0] > 0 && times[1] > times[0] + 12000);
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let p = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&p).unwrap();
        WorldStore::open(&p.join("parallel.sqlite3"))
            .unwrap()
            .save(&g)
            .unwrap();
    }
    let scratch = Scratch::new();
    let mut file = WorldStore::open(&scratch.0).unwrap();
    file.save(&g).unwrap();
    let mut g = file.load().unwrap().unwrap();
    assert_eq!(
        [
            job(&g, t, a).remaining_ms(),
            job(&g, t, second).remaining_ms()
        ],
        times
    );
    operation(&mut g, t, Cook::TakeCut { at: b, lane: 0 }, "切配件已收好");
    finish_task(&mut g, t, a);
    assert!(job(&g, t, second).remaining_ms() > 0);
    finish_task(&mut g, t, second);
    operation(&mut g, t, work(second, W::Collect), "备料已留在本厨房");
    assert_eq!(job(&g, t, a).serving().unwrap().item, Item::BoiledEgg);
    collect(&mut g, t, a);
    let player = g.survival().unwrap();
    assert_eq!(player.chef_preparations(g.world(), t).len(), 2);
    assert!(player.chef_requested_recipe().is_none());
    assert!(!player.chef_room(t).unwrap().in_use());
}

#[test]
fn same_ingredient_cannot_be_loaded_twice_and_a_missing_late_input_keeps_the_clock() {
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    let a = t.checked_offset([0, 0, 1]).unwrap();
    let b = t.checked_offset([0, 0, -1]).unwrap();
    for p in [a, b] {
        place(&mut g, p, Item::KitchenBoilingPot);
    }
    for item in [Item::Egg, Item::BoiledWaterCup, Item::BoiledWaterCup] {
        put_pantry(&mut g, t, item);
    }
    load(&mut g, t, a, P::BoilEgg);
    operation(
        &mut g,
        t,
        work(b, W::Load(P::BoilEgg)),
        "请把所需食材放到当前工位",
    );
    assert_eq!(drawer_count(&g, t, Item::BoiledWaterCup), 1);
    assert!(g.survival().unwrap().chef_room(t).unwrap().job(b).is_none());
    let ignite = work(a, W::Perform(Beat::HeatMedium, Gesture::Key));
    operation(&mut g, t, ignite, "灶火不足，请加原木或木炭");
    advance(&mut g, 210);
    assert_eq!(job(&g, t, a).index(), 0);
    put_pantry(&mut g, t, Item::Charcoal);
    station_step(
        &mut g,
        t,
        a,
        W::Perform(Beat::HeatMedium, Gesture::Key),
        "完成一步",
    );
    assert!(job(&g, t, a).remaining_ms() > 9900);
    finish_task(&mut g, t, a);
    collect(&mut g, t, a);
    assert_eq!(count(&g, Item::BoiledEgg), 1);
}

#[test]
fn a_pan_has_one_work_cost_and_sauce_is_not_a_property_of_the_patty() {
    let mut g = camp();
    let (table, _) = kitchen(&mut g);
    let grill = table.checked_offset([0, 0, 1]).unwrap();
    place(&mut g, grill, Item::KitchenStove);
    give(&mut g, Item::KitchenFryingPan, 1);
    aim_down(&mut g, grill);
    let pan = slot(&g, Item::KitchenFryingPan);
    action(&mut g, SurvivalAction::Load(pan), "已安装煎烤附件");
    let oven = table.checked_offset([0, 0, -1]).unwrap();
    place(&mut g, oven, Item::KitchenOven);
    install_spice_rack(&mut g, table);
    give(&mut g, Item::BurgerSauce, 2);
    fill_spice_rack(&mut g, table, Item::BurgerSauce);
    let sauce = |g: &Game| units(g, table, Item::BurgerSauce);
    let initial = sauce(&g);
    assert!(initial >= 2);
    for turn_second in [6, 9] {
        put_pantry(&mut g, table, Item::BeefPatty);
        put_pantry(&mut g, table, Item::Charcoal);
        load(&mut g, table, grill, P::Sear);
        station_step(
            &mut g,
            table,
            grill,
            W::Perform(Beat::HeatMedium, Gesture::Key),
            "完成一步",
        );
        advance(&mut g, turn_second * 20);
        let before = job(&g, table, grill).heat_left_ms();
        operation(
            &mut g,
            table,
            work(grill, W::Perform(Beat::Turn, Gesture::Key)),
            "完成一步",
        );
        assert_eq!(job(&g, table, grill).remaining_ms() + 50, before);
        finish_task(&mut g, table, grill);
        operation(&mut g, table, work(grill, W::Collect), "备料已留在本厨房");
    }
    let slots = g.survival().unwrap().chef_preparations(g.world(), table);
    assert_eq!(slots.len(), 2);
    for s in slots {
        assert_eq!(s.state, kitchen::PreparationState::SearedPatty);
        assert!(P::StackBurger.rule().accepts(s.state, s.item));
    }
    assert_eq!(
        g.survival()
            .unwrap()
            .chef_progress()
            .dish(Recipe::Burger)
            .cooked,
        0
    );

    assert_eq!(sauce(&g), initial);
    train(&mut g, table, kitchen::Technique::Assembly);
    train(&mut g, table, kitchen::Technique::Turning);
    for i in 0..2 {
        put_pantry(&mut g, table, Item::Bread);
        put_pantry(&mut g, table, Item::Charcoal);
        put_pantry(&mut g, table, Item::Cabbage);
        plate(&mut g, table);
        cut(&mut g, table, Item::Bread, CutStyle::Slice);
        load(&mut g, table, oven, P::Toast);
        station_step(
            &mut g,
            table,
            oven,
            W::Perform(Beat::Bake, Gesture::Key),
            "完成一步",
        );
        assert_eq!(job(&g, table, oven).remaining_ms(), 12950);
        if i == 1 {
            advance(&mut g, 480);
        }
        finish_task(&mut g, table, oven);
        operation(&mut g, table, work(oven, W::Collect), "备料已留在本厨房");
        cut(&mut g, table, Item::Cabbage, CutStyle::Shred);
        assert_eq!(sauce(&g), initial - i);
        load(&mut g, table, table, P::StackBurger);
        assert_eq!(sauce(&g), initial - i - 1);
        finish_task(&mut g, table, table);
        let served = job(&g, table, table).serving().unwrap();
        assert_eq!(served.item, Item::Burger);
        assert_eq!(served.kitchen_quality(), Some(Quality::Good));
        collect(&mut g, table, table);
    }
    assert_eq!(
        g.survival()
            .unwrap()
            .chef_progress()
            .dish(Recipe::Burger)
            .cooked,
        2
    );
}

fn plate(g: &mut Game, t: BlockPosition) {
    give(g, Item::DinnerPlate, 1);
    let bag_slot = slot(g, Item::DinnerPlate);
    operation(
        g,
        t,
        Cook::Put {
            bag_slot,
            area: Area::Staging,
        },
        "",
    );
}

fn units(g: &Game, t: BlockPosition, item: Item) -> u16 {
    g.survival()
        .unwrap()
        .chef_spice_rack(g.world(), t)
        .unwrap()
        .slots()
        .iter()
        .flatten()
        .filter(|s| s.item == item)
        .map(|s| u16::from(s.seasoning_units().unwrap()) * s.count)
        .sum()
}

#[test]
fn optional_seasoning_only_spends_the_players_choice_in_daily_cooking() {
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    supply_order(&mut g, t, Recipe::CucumberSalad);
    operation(
        &mut g,
        t,
        Cook::Pin(Some(kitchen::CookbookRequest {
            recipe: Recipe::Burger,
            portions: 1,
            use_prepared: false,
        })),
        "",
    );
    let vinegar = Item::LightRiceVinegar;
    let before = units(&g, t, vinegar);
    let garlic = units(&g, t, Item::Garlic);
    assert!(before > 0 && garlic > 0);
    let at = daily(&mut g, t, Recipe::CucumberSalad);
    collect(&mut g, t, at);
    assert_eq!(units(&g, t, vinegar), before);
    assert_eq!(units(&g, t, Item::Garlic), garlic);
    supply_order(&mut g, t, Recipe::CucumberSalad);
    let rack = g.survival().unwrap().chef_spice_rack(g.world(), t).unwrap();
    let slot = rack
        .slots()
        .iter()
        .position(|v| v.is_some_and(|s| s.item == vinegar))
        .unwrap();
    let rack = rack.position;
    operation(
        &mut g,
        t,
        Cook::ChooseSeasoning { at: t, rack, slot },
        "已选用调料，随对应工序投入",
    );
    daily(&mut g, t, Recipe::CucumberSalad);
    assert_eq!(units(&g, t, vinegar), before - 1);
    assert_eq!(units(&g, t, Item::Garlic), garlic);
}

#[test]
fn poach_once_then_choose_either_plate_on_a_single_stove() {
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    place(
        &mut g,
        t.checked_offset([0, 0, -1]).unwrap(),
        Item::KitchenBoilingPot,
    );
    for _ in 0..2 {
        for item in [
            Item::ChickenLeg,
            Item::BoiledWaterCup,
            Item::BoiledWaterCup,
            Item::Charcoal,
        ] {
            put_pantry(&mut g, t, item);
        }
        run_task(&mut g, t, P::Poach);
        cut(&mut g, t, Item::ChickenLeg, CutStyle::Slice);
    }
    train(&mut g, t, kitchen::Technique::Heat);
    for item in [
        Item::Rice,
        Item::ChickenStock,
        Item::ChickenStock,
        Item::Charcoal,
    ] {
        put_pantry(&mut g, t, item);
    }
    run_task(&mut g, t, P::RiceInStock);
    install_spice_rack(&mut g, t);
    for item in [
        Item::FineSalt,
        Item::Ginger,
        Item::SpringOnion,
        Item::LightRiceVinegar,
        Item::PeanutOil,
    ] {
        give(&mut g, item, 2);
        fill_spice_rack(&mut g, t, item);
    }
    plate(&mut g, t);
    run_task(&mut g, t, P::ChickenRice);
    assert_eq!(
        job(&g, t, t).serving().unwrap().item,
        Item::HainanChickenRice
    );
    collect(&mut g, t, t);
    if units(&g, t, Item::FineSalt) == 0 {
        give(&mut g, Item::FineSalt, 1);
        fill_spice_rack(&mut g, t, Item::FineSalt);
    }
    run_task(&mut g, t, P::Sauce);
    plate(&mut g, t);
    run_task(&mut g, t, P::ChickenPlate);
    assert_eq!(job(&g, t, t).serving().unwrap().item, Item::WhiteCutChicken);
}

#[test]
fn rice_and_water_can_be_saved_before_fish_is_even_available() {
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    let stove = t.checked_offset([0, 0, -1]).unwrap();
    place(&mut g, stove, Item::KitchenBoilingPot);
    for item in [
        Item::Rice,
        Item::BoiledWaterCup,
        Item::BoiledWaterCup,
        Item::BoiledWaterCup,
        Item::Charcoal,
    ] {
        put_pantry(&mut g, t, item);
    }
    run_task(&mut g, t, P::PorridgeBase);
    assert_eq!(
        g.survival().unwrap().chef_preparations(g.world(), t)[0].state,
        kitchen::PreparationState::RicePorridge
    );
    give(&mut g, Item::Rice, 1);
    operation(
        &mut g,
        t,
        Cook::StageMissing {
            recipe: Recipe::FreshFishPorridge,
            use_prepared: false,
            portions: 1,
        },
        "材料不足或暂存已满",
    );
    assert_eq!(count(&g, Item::Rice), 1);
    load(&mut g, t, stove, P::FishPorridge);
    assert_eq!(job(&g, t, stove).items().len(), 4);
    operation(
        &mut g,
        t,
        work(stove, W::Perform(Beat::HeatHigh, Gesture::Key)),
        "完成一步",
    );
    assert!(g.survival().unwrap().chef_fire_ticks(stove) > 0);
    assert_eq!(drawer_count(&g, t, Item::Rice), 0);
}

fn has_part(g: &Game, t: BlockPosition, state: kitchen::PreparationState) -> bool {
    g.survival()
        .unwrap()
        .chef_preparations(g.world(), t)
        .iter()
        .any(|p| p.local && p.state == state)
}

#[test]
fn prepare_filling_before_dough_and_reuse_it_once_without_seasoning_again() {
    use kitchen::{PrepAction, PreparationState as S};
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    let counter = t.checked_offset([0, 0, 1]).unwrap();
    let board = counter.checked_offset([0, 1, 0]).unwrap();
    place(&mut g, counter, Item::KitchenCounter);
    place(&mut g, board, Item::KitchenRollingBoard);
    install_spice_rack(&mut g, t);
    give(&mut g, Item::FineSalt, 1);
    fill_spice_rack(&mut g, t, Item::FineSalt);
    for item in [Item::Pork, Item::Cabbage] {
        put_pantry(&mut g, t, item);
        cut(&mut g, t, item, CutStyle::Dice);
    }
    let salt = units(&g, t, Item::FineSalt);
    run_task(&mut g, t, P::MixFilling);
    assert!(has_part(&g, t, S::MeatFilling));
    assert_eq!(units(&g, t, Item::FineSalt), salt - 1);
    operation(
        &mut g,
        t,
        work(board, W::Load(P::Fill)),
        "请把所需半成品放到当前工位",
    );
    assert!(has_part(&g, t, S::MeatFilling));
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&g).unwrap();
    let mut g = store.load().unwrap().unwrap();
    assert!(has_part(&g, t, S::MeatFilling));
    give(&mut g, Item::DirectDough, 1);
    aim_down(&mut g, board);
    set_dough(&mut g, board, false);
    action(
        &mut g,
        SurvivalAction::ChefPrep {
            at: board,
            action: PrepAction::Roll { all: false },
        },
        "开始擀皮",
    );
    advance(&mut g, 30);
    action(
        &mut g,
        SurvivalAction::ChefPrep {
            at: board,
            action: PrepAction::StoreSheets,
        },
        "面皮已收好",
    );
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let path = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&path).unwrap();
        WorldStore::open(&path.join("filling.sqlite3"))
            .unwrap()
            .save(&g)
            .unwrap();
    }
    for item in [Item::Pork, Item::Cabbage] {
        give(&mut g, item, 1);
    }
    operation(
        &mut g,
        t,
        Cook::StageMissing {
            recipe: Recipe::Potstickers,
            use_prepared: false,
            portions: 1,
        },
        "材料不足或暂存已满",
    );
    for item in [Item::Pork, Item::Cabbage] {
        assert_eq!(count(&g, item), 1);
    }
    run_task(&mut g, t, P::Fill);
    assert!(!has_part(&g, t, S::MeatFilling));
    assert!(!has_part(&g, t, S::Sheet));
    assert!(has_part(&g, t, S::Dumplings));
    assert_eq!(units(&g, t, Item::FineSalt), salt - 1);
}

#[test]
fn vinegar_blend_waits_for_rice_and_charges_no_second_measure() {
    use kitchen::PreparationState as S;
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    install_spice_rack(&mut g, t);
    let spices = [Item::AgedRiceVinegar, Item::RawSugar, Item::FineSalt];
    for item in spices {
        give(&mut g, item, 1);
        fill_spice_rack(&mut g, t, item);
    }
    let start = spices.map(|item| units(&g, t, item));
    run_task(&mut g, t, P::SeasonRiceVinegar);
    assert!(has_part(&g, t, S::SushiVinegar));
    assert_eq!(spices.map(|item| units(&g, t, item)), start.map(|q| q - 1));
    operation(
        &mut g,
        t,
        work(t, W::Load(P::VinegarRice)),
        "请把所需食材放到当前工位",
    );
    put_pantry(&mut g, t, Item::CookedRice);
    run_task(&mut g, t, P::VinegarRice);
    assert!(has_part(&g, t, S::VinegarRice));
    assert!(!has_part(&g, t, S::SushiVinegar));
    assert_eq!(spices.map(|item| units(&g, t, item)), start.map(|q| q - 1));
}

#[test]
fn whisked_egg_is_not_ready_for_steaming_and_uses_its_original_bowl() {
    use kitchen::PreparationState as S;
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    let stove = t.checked_offset([0, 0, 1]).unwrap();
    place(&mut g, stove, Item::KitchenBoilingPot);
    place(
        &mut g,
        stove.checked_offset([0, 1, 0]).unwrap(),
        Item::KitchenSteamer,
    );
    train(&mut g, t, kitchen::Technique::Heat);
    supply_order(&mut g, t, Recipe::SteamedEgg);
    let salt = units(&g, t, Item::FineSalt);
    run_task(&mut g, t, P::WhiskEgg);
    assert!(has_part(&g, t, S::PlainEgg));
    assert_eq!(drawer_count(&g, t, Item::BoiledWaterCup), 2);
    assert_eq!(units(&g, t, Item::FineSalt), salt);
    operation(
        &mut g,
        t,
        work(stove, W::Load(P::SteamEgg)),
        "请把所需半成品放到当前工位",
    );
    assert!(has_part(&g, t, S::PlainEgg));
    run_task(&mut g, t, P::BeatEgg);
    assert!(has_part(&g, t, S::BeatenEgg));
    assert_eq!(units(&g, t, Item::FineSalt), salt - 1);
    assert_eq!(drawer_count(&g, t, Item::BoiledWaterCup), 1);
    let basket = stove.checked_offset([0, 1, 0]).unwrap();
    load(&mut g, t, stove, P::SteamEgg);
    aim_down(&mut g, basket);
    let take = inputs::take_tool(&g, basket);
    action(&mut g, take, "请先完成并取走工位上的食材");
    assert_eq!(job(&g, t, stove).process(), P::SteamEgg);
    finish_task(&mut g, t, stove);
    aim_down(&mut g, basket);
    action(&mut g, take, "请先完成并取走工位上的食材");
    collect(&mut g, t, stove);
    action(&mut g, take, "已取下蒸屉");
    assert_eq!(count(&g, Item::KitchenSteamer), 1);
    assert_eq!(count(&g, Item::SteamedEgg), 1);
    assert_eq!(drawer_count(&g, t, Item::BoiledWaterCup), 0);
    assert_eq!(count(&g, Item::Bowl), 0);
    assert!(
        !g.survival()
            .unwrap()
            .chef_staging_slots(g.world(), t)
            .iter()
            .flatten()
            .any(|s| s.item == Item::Bowl)
    );
}

#[test]
fn plain_poached_chicken_can_be_shredded_and_wrapped_without_a_plate() {
    use kitchen::PreparationState as S;
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    place(
        &mut g,
        t.checked_offset([0, 0, 1]).unwrap(),
        Item::KitchenBoilingPot,
    );
    for item in [
        Item::BoiledWaterCup,
        Item::BoiledWaterCup,
        Item::ChickenLeg,
        Item::Charcoal,
        Item::Flatbread,
        Item::Cucumber,
    ] {
        put_pantry(&mut g, t, item);
    }
    run_task(&mut g, t, P::Poach);
    cut(&mut g, t, Item::ChickenLeg, CutStyle::Shred);
    cut(&mut g, t, Item::Cucumber, CutStyle::Slice);
    assert!(has_part(&g, t, S::ChickenShreds));
    assert!(!has_part(&g, t, S::ChickenPieces));
    give(&mut g, Item::RoastedMeat, 1);
    operation(
        &mut g,
        t,
        Cook::StageMissing {
            recipe: Recipe::MeatWrap,
            use_prepared: false,
            portions: 1,
        },
        "暂存里的食材已经备齐",
    );
    assert_eq!(count(&g, Item::RoastedMeat), 1);
    run_task(&mut g, t, P::Wrap);
    collect(&mut g, t, t);
    assert_eq!(count(&g, Item::MeatWrap), 1);
    assert_eq!(count(&g, Item::DinnerPlate), 0);
    assert!(
        g.survival()
            .unwrap()
            .chef_preparations(g.world(), t)
            .is_empty()
    );
    assert_eq!(
        g.survival()
            .unwrap()
            .chef_progress()
            .dish(Recipe::WhiteCutChicken)
            .cooked,
        0
    );
}
