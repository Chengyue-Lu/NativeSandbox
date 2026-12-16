//! Advanced recipes. Reuse one prepared pantry for two independent
//! replays so a diary entry can never be a prerequisite for daily service.
use super::*;
use kitchen::PrepRecipe as Prep;

pub(super) fn stocked(r: Recipe) -> (Game, BlockPosition) {
    let mut g = camp();
    let (t, board) = kitchen(&mut g);
    let d = kitchen::Kitchen::from_part(t, g.world().block(t).unwrap())
        .unwrap()
        .drawer()
        .unwrap();
    let pot = t.checked_offset([0, 0, -1]).unwrap();
    let grill = d.checked_offset([0, 0, -1]).unwrap();
    let base = d.checked_offset([0, 0, 1]).unwrap();
    let roll = base.checked_offset([0, 1, 0]).unwrap();
    for (at, i) in [
        (pot, Item::KitchenBoilingPot),
        (
            t.checked_offset([0, 0, 1]).unwrap(),
            Item::KitchenBoilingPot,
        ),
        (grill, Item::KitchenStove),
        (base, Item::KitchenCounterDrawer),
        (roll, Item::KitchenRollingBoard),
    ] {
        place(&mut g, at, i);
    }
    give(&mut g, Item::KitchenFryingPan, 1);
    aim_down(&mut g, grill);
    let held = slot(&g, Item::KitchenFryingPan);
    action(&mut g, SurvivalAction::Load(held), "已安装煎烤附件");
    for skill in kitchen::Technique::ALL {
        train(&mut g, t, skill);
    }
    if r == Recipe::CuminLamb {
        give(&mut g, Item::KitchenSkewers, 1);
        aim_down(&mut g, grill);
        let held = slot(&g, Item::KitchenSkewers);
        action(&mut g, SurvivalAction::Load(held), "已安装煎烤附件");
    }
    if r.definition()
        .lanes
        .iter()
        .any(|l| l.site == kitchen::Worksite::Oven)
    {
        let oven = board.checked_offset([0, -1, -1]).unwrap();
        place(&mut g, oven, Item::KitchenOven);
        let station = board.checked_offset([0, -1, 1]).unwrap();
        place(&mut g, station, Item::KitchenCounter);
        place(
            &mut g,
            station.checked_offset([0, 1, 0]).unwrap(),
            Item::KitchenMixingBowl,
        );
    }
    if r.product_line().is_some() {
        assert!(
            g.survival()
                .unwrap()
                .chef_progress()
                .check_recipe(r)
                .is_err()
        );
    }
    let work = BlockPosition([4, 1, 4]);
    let worktop = BlockPosition([4, 2, 4]);
    if matches!(
        r,
        Recipe::SteamedFish | Recipe::CaramelPudding | Recipe::SoupDumplings
    ) {
        place(
            &mut g,
            pot.checked_offset([0, 1, 0]).unwrap(),
            Item::KitchenSteamer,
        );
    }
    match r {
        Recipe::CenturyEggPorkCongee
        | Recipe::RedBraisedPork
        | Recipe::TomatoBeefBrisket
        | Recipe::SteamedFish
        | Recipe::SweetSourFish
        | Recipe::PickledCabbageFish => {
            let (item, prep) = match r {
                Recipe::CenturyEggPorkCongee => (Item::Pork, Prep::LeanPork),
                Recipe::RedBraisedPork => (Item::Pork, Prep::PorkBelly),
                Recipe::TomatoBeefBrisket => (Item::Beef, Prep::BeefBrisket),
                Recipe::SteamedFish | Recipe::SweetSourFish => (Item::Fish, Prep::CleanFish),
                _ => (Item::Fish, Prep::FilletFish),
            };
            give(&mut g, item, 1);
            prepare(&mut g, board, prep);
            complete_preparation(&mut g, board);
            assert_eq!(count(&g, item), 0);
            assert_eq!(
                count(&g, prep.product()),
                if prep == Prep::FilletFish { 2 } else { 1 }
            );
        }
        Recipe::ClaypotRice | Recipe::YellowBraisedChicken | Recipe::CaramelPudding => {}
        Recipe::EightTreasureCongee => {
            place(&mut g, work, Item::DryingRack);
            for item in [Item::Apple, Item::Strawberry] {
                give(&mut g, item, 1);
                aim_down(&mut g, work);
                let bag = slot(&g, item);
                action(
                    &mut g,
                    SurvivalAction::Load(bag),
                    "Material hung on drying rack",
                );
                for _ in 0..120 {
                    if g.survival().unwrap().drying_at(work).unwrap().ready {
                        break;
                    }
                    advance(&mut g, 100);
                }
                aim_down(&mut g, work);
                let empty = g
                    .survival()
                    .unwrap()
                    .inventory()
                    .slots()
                    .iter()
                    .position(Option::is_none)
                    .unwrap();
                action(&mut g, SurvivalAction::Load(empty), "Dried goods collected");
            }
        }
        Recipe::CenturyEggTofu | Recipe::HomestyleTofu | Recipe::TofuSoup => {
            place(&mut g, work, Item::KitchenCounter);
            place(&mut g, worktop, Item::KitchenTofuPress);
            give(&mut g, Item::TofuCurds, 2);
            give(&mut g, Item::FilterCloth, 1);
            prepare(&mut g, worktop, Prep::Tofu);
            complete_preparation(&mut g, worktop);
        }
        Recipe::PanFriedBuns => {
            place(&mut g, work, Item::KitchenFermenter);
            give(&mut g, Item::DirectDough, 2);
            give(&mut g, Item::YeastStarter, 1);
            prepare(&mut g, work, Prep::HalfRisen);
            complete_preparation(&mut g, work);
            assert!(
                g.survival()
                    .unwrap()
                    .inventory()
                    .slots()
                    .iter()
                    .flatten()
                    .any(|s| s.proofed_in_range())
            );
        }
        Recipe::DanDanNoodles | Recipe::ZhajiangNoodles | Recipe::OilSplashedNoodles => {
            give(&mut g, Item::DirectDough, 1);
            prepare(&mut g, roll, Prep::HandmadeNoodles);
            complete_preparation(&mut g, roll);
        }
        Recipe::Pizza => {
            place(&mut g, work, Item::KitchenFermenter);
            give(&mut g, Item::DirectDough, 2);
            prepare(&mut g, work, Prep::NaturallyRisen);
            complete_preparation(&mut g, work);
            assert!(
                g.survival()
                    .unwrap()
                    .inventory()
                    .slots()
                    .iter()
                    .flatten()
                    .any(|s| s.item == Item::RisenDough && s.proofed_in_range())
            );
        }
        Recipe::BeefCurryRice
        | Recipe::CuminLamb
        | Recipe::ApplePie
        | Recipe::Cheesecake
        | Recipe::FruitCake
        | Recipe::ShepherdsPie
        | Recipe::SoupDumplings
        | Recipe::ScallionPancake => {}
        Recipe::LanzhouBeefNoodles => {
            give(&mut g, Item::DirectDough, 1);
            prepare(&mut g, roll, Prep::HandmadeNoodles);
            complete_preparation(&mut g, roll);
            give(&mut g, Item::Beef, 2);
            give(&mut g, Item::BoiledWaterCup, 3);
            give(&mut g, Item::Charcoal, 1);
            prepare(&mut g, pot, Prep::BeefStock);
            complete_preparation(&mut g, pot);
        }
        Recipe::SweetSourRibs => {
            give(&mut g, Item::Pork, 1);
            prepare(&mut g, board, Prep::PorkRibs);
            complete_preparation(&mut g, board);
        }
        _ => unreachable!(),
    }
    g.survival()
        .unwrap()
        .chef_progress()
        .check_recipe(r)
        .unwrap();
    supply_order(&mut g, t, r);
    // A fresh stove run uses fuel to reheat the saved rice base or steam a filled cup.
    if matches!(r, Recipe::CaramelPudding | Recipe::CenturyEggPorkCongee) {
        put_pantry(&mut g, t, Item::Charcoal);
    }
    (g, t)
}
pub(super) fn sample_world(g: &Game, t: BlockPosition, r: Recipe) -> Option<std::path::PathBuf> {
    let dir = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR").map(std::path::PathBuf::from);
    if let Some(path) = &dir {
        std::fs::create_dir_all(path).unwrap();
        let mut demo = Game::restore(g.snapshot()).unwrap();
        give(&mut demo, Item::KitchenCookbook, 1);
        operation(
            &mut demo,
            t,
            Cook::Pin(Some(kitchen::CookbookRequest {
                recipe: r,
                use_prepared: false,
                portions: 1,
            })),
            "",
        );
        let mut cam = demo.snapshot();
        cam.player.feet = [7.5, 2.01, 8.55];
        cam.player.yaw = 0.;
        cam.player.pitch = -1.0;
        cam.player.vertical_speed = 0.;
        let demo = Game::restore(cam).unwrap();
        let mut db = WorldStore::open(&path.join(format!("{r:?}.sqlite3"))).unwrap();
        db.save(&demo).unwrap();
        let restored = db.load().unwrap().unwrap();
        assert_eq!(
            challenge_load(&restored, t, r).len(),
            challenge_load(g, t, r).len()
        );
    }
    dir
}
fn check(r: Recipe) {
    let (mut g, t) = stocked(r);
    if matches!(
        r,
        Recipe::SweetSourRibs
            | Recipe::LanzhouBeefNoodles
            | Recipe::CenturyEggTofu
            | Recipe::TomatoBeefBrisket
            | Recipe::CenturyEggPorkCongee
            | Recipe::SteamedFish
    ) {
        let mut alt = Game::restore(g.snapshot()).unwrap();
        if r == Recipe::CenturyEggTofu {
            take_spice(&mut alt, t, Item::LightRiceVinegar);
            give(&mut alt, Item::AgedRiceVinegar, 1);
            fill_spice_rack(&mut alt, t, Item::AgedRiceVinegar);
        }
        play_challenge(
            &mut alt,
            t,
            r,
            Mode::Challenge,
            [0; 4],
            match r {
                Recipe::SweetSourRibs => Variant::MixEarly,
                Recipe::TomatoBeefBrisket => Variant::BothDiced,
                Recipe::CenturyEggPorkCongee => Variant::LateFinish(4),
                Recipe::SteamedFish => Variant::LateFinish(62),
                _ => Variant::AsWritten,
            },
        );
        assert_eq!(
            alt.survival()
                .unwrap()
                .chef_room(t)
                .unwrap()
                .served()
                .unwrap()
                .kitchen_quality(),
            Some(Quality::Good)
        );
        assert!(
            alt.survival()
                .unwrap()
                .chef_progress()
                .automation_ms(r)
                .is_none()
        );
    }
    if matches!(
        r,
        Recipe::BeefCurryRice
            | Recipe::DanDanNoodles
            | Recipe::OilSplashedNoodles
            | Recipe::FruitCake
            | Recipe::SweetSourFish
            | Recipe::ZhajiangNoodles
    ) {
        let mut alt = Game::restore(g.snapshot()).unwrap();
        if r == Recipe::SweetSourFish {
            take_spice(&mut alt, t, Item::AgedRiceVinegar);
            give(&mut alt, Item::LightRiceVinegar, 1);
            fill_spice_rack(&mut alt, t, Item::LightRiceVinegar);
        }
        let variant = match r {
            Recipe::BeefCurryRice | Recipe::DanDanNoodles => Variant::MixEarly,
            Recipe::FruitCake => Variant::HideApple,
            Recipe::OilSplashedNoodles => Variant::LateSplash,
            _ => Variant::AsWritten,
        };
        let times = if r == Recipe::ZhajiangNoodles {
            [0, 0, 300, 0]
        } else {
            [0, 0, 0, 80]
        };
        play_challenge(&mut alt, t, r, Mode::Challenge, times, variant);
        let served = alt
            .survival()
            .unwrap()
            .chef_room(t)
            .unwrap()
            .served()
            .unwrap();
        assert_eq!(served.kitchen_quality(), Some(Quality::Good), "{r:?}");
        assert_eq!(served.thick_sauce(), r == Recipe::BeefCurryRice);
        assert!(
            alt.survival()
                .unwrap()
                .chef_progress()
                .automation_ms(r)
                .is_none()
        );
    }
    let mut daily_game = Game::restore(g.snapshot()).unwrap();
    let expected = r.definition().product;
    let at = daily(&mut daily_game, t, r);
    assert_eq!(
        job(&daily_game, t, at).serving().unwrap().kitchen_quality(),
        Some(Quality::Good)
    );
    collect(&mut daily_game, t, at);
    assert_eq!(count(&daily_game, expected), 1);
    assert!(
        !daily_game
            .survival()
            .unwrap()
            .chef_progress()
            .dish(r)
            .first_perfect
    );
    if r == Recipe::CaramelPudding {
        assert_eq!(staged(&daily_game, t, Item::Ramekin), 1);
    }
    let dir = sample_world(&g, t, r);
    let schedule = match r {
        Recipe::OilSplashedNoodles => [0, 0, 0, 0],
        Recipe::DanDanNoodles => [0, 0, 0, 80],
        _ => [0, 0, 0, 160],
    };
    cook_order(&mut g, t, r, Mode::Challenge, schedule);
    if r.definition()
        .needs
        .iter()
        .any(|n| n.options == [Item::BakingTray])
    {
        for game in [&g, &daily_game] {
            assert_eq!(staged(game, t, Item::BakingTray), 1, "{r:?}");
        }
    }
    let result = g
        .survival()
        .unwrap()
        .chef_room(t)
        .unwrap()
        .served()
        .unwrap();
    assert_eq!(result.item, expected);
    assert_eq!(result.kitchen_quality(), Some(Quality::Perfect), "{r:?}");
    if r == Recipe::CaramelPudding {
        assert_eq!(staged(&g, t, Item::Ramekin), 1);
    }
    operation(&mut g, t, Cook::Collect, "");
    assert!(
        g.survival()
            .unwrap()
            .chef_progress()
            .automation_ms(r)
            .is_some()
    );
    let table = BlockPosition([7, 1, 11]);
    place(&mut g, table, Item::KitchenDiningTable);
    aim_down(&mut g, table);
    let held = slot(&g, expected);
    action(&mut g, SurvivalAction::Load(held), "料理已摆上餐桌");
    assert_eq!(g.survival().unwrap().chef_displays().count(), 1);
    if let Some(path) = dir {
        let mut camera = g.snapshot();
        camera.player.feet = [7.5, 1.45, 13.5];
        camera.player.yaw = 0.;
        camera.player.pitch = -0.53;
        camera.player.vertical_speed = 0.;
        let scene = Game::restore(camera).unwrap();
        WorldStore::open(&path.join(format!("served-{r:?}.sqlite3")))
            .unwrap()
            .save(&scene)
            .unwrap();
    }
}
#[test]
fn two_dried_fruits() {
    check(Recipe::EightTreasureCongee)
}
#[test]
fn split_vinegar() {
    check(Recipe::SweetSourRibs)
}
#[test]
fn sealed_buns() {
    check(Recipe::PanFriedBuns)
}
#[test]
fn light_vinegar_and_tofu() {
    check(Recipe::CenturyEggTofu)
}
#[test]
fn two_pots() {
    check(Recipe::LanzhouBeefNoodles)
}

fn staged(g: &Game, t: BlockPosition, item: Item) -> usize {
    g.survival()
        .unwrap()
        .chef_staging_slots(g.world(), t)
        .iter()
        .flatten()
        .filter(|s| s.item == item)
        .map(|s| usize::from(s.count))
        .sum()
}

#[test]
fn century_egg_pork_congee() {
    check(Recipe::CenturyEggPorkCongee);
}

#[test]
fn claypot_rice() {
    check(Recipe::ClaypotRice);
}

#[test]
fn yellow_braised_chicken() {
    check(Recipe::YellowBraisedChicken);
}

#[test]
fn tomato_beef_brisket() {
    check(Recipe::TomatoBeefBrisket);
}

#[test]
fn red_braised_pork() {
    check(Recipe::RedBraisedPork);
}

#[test]
fn pickled_cabbage_fish() {
    check(Recipe::PickledCabbageFish);
}

#[test]
fn steamed_fish() {
    check(Recipe::SteamedFish);
}

#[test]
fn caramel_pudding() {
    check(Recipe::CaramelPudding);
}

#[test]
fn homestyle_tofu() {
    check(Recipe::HomestyleTofu);
}

#[test]
fn tofu_soup() {
    check(Recipe::TofuSoup);
}

#[test]
fn cancelled_pudding_returns_utensils_once_but_not_food() {
    let (mut g, t) = stocked(Recipe::CaramelPudding);
    begin(&mut g, t, Recipe::CaramelPudding, Mode::Challenge);
    assert_eq!(staged(&g, t, Item::Ramekin), 0);
    operation(&mut g, t, Cook::Cancel, "");
    advance(&mut g, 21);
    for (item, n) in [
        (Item::Ramekin, 1),
        (Item::DinnerPlate, 1),
        (Item::Cup, 4),
        (Item::Egg, 0),
        (Item::MilkCup, 0),
    ] {
        assert_eq!(staged(&g, t, item), n, "{item:?}");
    }
}
#[test]
fn pudding_mould_travels_with_food_until_plating_even_if_storage_fills() {
    use kitchen::HandSlot as H;
    let (mut g, t) = stocked(Recipe::CaramelPudding);
    for p in [P::Caramel, P::FillCustard, P::SteamCustard] {
        run_task(&mut g, t, p);
        assert_eq!(staged(&g, t, Item::Ramekin), 0);
        g = Game::restore(g.snapshot()).unwrap();
    }
    load(&mut g, t, t, P::InvertCustard);
    station_step(
        &mut g,
        t,
        t,
        W::Perform(
            Beat::Arrange,
            Gesture::Drop {
                zone: 1,
                point: [500, 500],
            },
        ),
        "完成一步",
    );
    let slot_of_plate = g
        .survival()
        .unwrap()
        .chef_staging_slots(g.world(), t)
        .iter()
        .position(|v| v.is_some_and(|s| s.item == Item::DinnerPlate))
        .unwrap();
    operation(
        &mut g,
        t,
        Cook::Place {
            at: t,
            source: kitchen::Source::Drawer(slot_of_plate),
        },
        "已放入工位",
    );
    let empty: Vec<_> = g
        .survival()
        .unwrap()
        .chef_staging_slots(g.world(), t)
        .iter()
        .enumerate()
        .filter_map(|(i, s)| s.is_none().then_some(i))
        .collect();
    give(&mut g, Item::Tomato, empty.len() as u16);
    let from = slot(&g, Item::Tomato);
    operation(
        &mut g,
        t,
        Cook::Touch {
            slot: H::Bag(from),
            right: false,
        },
        "",
    );
    for i in empty {
        operation(
            &mut g,
            t,
            Cook::Touch {
                slot: H::Drawer(i),
                right: true,
            },
            "",
        );
    }
    operation(
        &mut g,
        t,
        work(t, W::Perform(Beat::Serve, Gesture::Key)),
        "料理出餐",
    );
    assert_eq!(
        g.survival()
            .unwrap()
            .chef_room(t)
            .unwrap()
            .pending_returns(),
        1
    );
    g = Game::restore(g.snapshot()).unwrap();
    operation(&mut g, t, Cook::ClaimReturns, "");
    operation(&mut g, t, Cook::ClaimReturns, "");
    assert_eq!(count(&g, Item::Ramekin), 1);
    collect(&mut g, t, t);
    assert_eq!(count(&g, Item::CaramelPudding), 1);
}
#[test]
fn two_fillets_from_a_single_fish_can_feed_two_distinct_dishes_after_reload() {
    use kitchen::CutStyle::{Shred, Slice};
    let (mut g, t) = stocked(Recipe::PickledCabbageFish);
    let spare = slot(&g, Item::FishMeat);
    operation(
        &mut g,
        t,
        Cook::Put {
            bag_slot: spare,
            area: Area::Staging,
        },
        "",
    );
    for _ in 0..2 {
        cut(&mut g, t, Item::FishMeat, Slice);
    }
    g = Game::restore(g.snapshot()).unwrap();
    let fish = |g: &Game| {
        g.survival()
            .unwrap()
            .chef_preparations(g.world(), t)
            .iter()
            .filter(|v| v.item == Item::FishMeat)
            .count()
    };
    assert_eq!(fish(&g), 2);
    let at = run_task(&mut g, t, P::SourFish);
    collect(&mut g, t, at);
    assert_eq!(fish(&g), 1);
    for item in [
        Item::Rice,
        Item::BoiledWaterCup,
        Item::BoiledWaterCup,
        Item::BoiledWaterCup,
        Item::Bowl,
        Item::Charcoal,
    ] {
        put_pantry(&mut g, t, item);
    }
    cut(&mut g, t, Item::Ginger, Shred);
    load(&mut g, t, at, P::PorridgeBase);
    finish_task(&mut g, t, at);
    operation(
        &mut g,
        t,
        work(at, W::Continue(P::FishPorridge)),
        "沿用原锅食材",
    );
    finish_task(&mut g, t, at);
    collect(&mut g, t, at);
    assert_eq!(fish(&g), 0);
    assert_eq!(count(&g, Item::PickledCabbageFish), 1);
    assert_eq!(count(&g, Item::FreshFishPorridge), 1);
}

#[test]
fn daily_tofu_can_omit_pepper_and_saves_its_entire_spice_slot() {
    let (mut g, t) = stocked(Recipe::HomestyleTofu);
    let chili = |g: &Game| {
        g.survival()
            .unwrap()
            .chef_spice_rack(g.world(), t)
            .unwrap()
            .slots()
            .iter()
            .flatten()
            .find(|s| s.item == Item::Chili)
            .copied()
            .unwrap()
    };
    let before = chili(&g);
    for item in [Item::Tofu, Item::WhiteMushroom] {
        cut(&mut g, t, item, kitchen::CutStyle::Slice);
    }
    let at = run_task(&mut g, t, P::FryTofu);
    collect(&mut g, t, at);
    assert_eq!(count(&g, Item::HomestyleTofu), 1);
    assert_eq!(chili(&g), before);
}
#[test]
fn uncooked_to_cooked_handoff_waits_for_the_correct_board_step() {
    let r = Recipe::YellowBraisedChicken;
    let (mut g, t) = stocked(r);
    begin(&mut g, t, r, Mode::Challenge);
    let board = device(&g, t, kitchen::Fixture::Board);
    let pot = device(&g, t, kitchen::Fixture::Stew);
    let blocked = |g: &Game| {
        g.survival()
            .unwrap()
            .chef_room(t)
            .unwrap()
            .heat(pot)
            .unwrap()
            .blocked
    };
    assert!(blocked(&g));
    prepare_cut(&mut g, t, board, 0, Variant::AsWritten);
    strike_cut(&mut g, t, board, 0);
    operation(
        &mut g,
        t,
        Cook::TakeCut { at: board, lane: 0 },
        "已收起切配件",
    );
    assert!(!blocked(&g));
    operation(
        &mut g,
        t,
        Cook::LoadHeat { at: pot, lane: 1 },
        "已放入本工序用料",
    );
    operation(
        &mut g,
        t,
        Cook::Operate {
            lane: 1,
            at: pot,
            beat: Beat::HeatLow,
            gesture: Gesture::Key,
            sub_tick_ms: 0,
        },
        "完成一步",
    );
    assert!(blocked(&g));
    operation(
        &mut g,
        t,
        Cook::LoadHeat { at: pot, lane: 1 },
        "当前工序还不能向这个热工位投料",
    );
}

#[test]
fn beef_curry_rice() {
    check(Recipe::BeefCurryRice);
}

#[test]
fn cumin_lamb() {
    check(Recipe::CuminLamb);
}

#[test]
fn sweet_sour_fish() {
    check(Recipe::SweetSourFish);
}

#[test]
fn apple_pie() {
    check(Recipe::ApplePie);
}

#[test]
fn cheesecake() {
    check(Recipe::Cheesecake);
}

#[test]
fn fruit_cake() {
    check(Recipe::FruitCake);
}

#[test]
fn shepherds_pie() {
    check(Recipe::ShepherdsPie);
}

#[test]
fn pizza() {
    check(Recipe::Pizza);
}

#[test]
fn soup_dumplings() {
    check(Recipe::SoupDumplings);
}

#[test]
fn scallion_pancake() {
    check(Recipe::ScallionPancake);
}

#[test]
fn dan_dan_noodles() {
    check(Recipe::DanDanNoodles);
}

#[test]
fn zhajiang_noodles() {
    check(Recipe::ZhajiangNoodles);
}

#[test]
fn oil_splashed_noodles() {
    check(Recipe::OilSplashedNoodles);
}

#[test]
fn prepared_curry_returns_both_bowls_and_cannot_start_a_challenge() {
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    let pot = BlockPosition([7, 1, 6]);
    place(&mut g, pot, Item::KitchenBoilingPot);
    train(&mut g, t, kitchen::Technique::Heat);
    let r = Recipe::BeefCurryRice;
    assert!(r.routine_variant().unwrap().perfect_ms.is_none());
    for item in [
        Item::BeefPotatoStew,
        Item::CookedRice,
        Item::CurryPowder,
        Item::FineFlour,
        Item::DinnerPlate,
        Item::Charcoal,
    ] {
        put_pantry(&mut g, t, item);
    }
    run_task(&mut g, t, P::FinishStew);
    let site = run_task(&mut g, t, P::CurryOnRice);
    collect(&mut g, t, site);
    assert_eq!(staged(&g, t, Item::Bowl), 2);
    assert_eq!(count(&g, Item::BeefCurryRice), 1);
    assert!(!g.survival().unwrap().chef_progress().dish(r).first_perfect);
}

#[test]
fn cooled_cake_keeps_the_tray_until_served_and_recovers_on_discard() {
    let (mut g, t) = stocked(Recipe::Cheesecake);
    for p in [P::Crust, P::CheeseMix, P::PourCheese] {
        run_task(&mut g, t, p);
    }
    let oven = device(&g, t, kitchen::Fixture::Oven);
    load(&mut g, t, oven, P::BakeCheese);
    station_step(
        &mut g,
        t,
        oven,
        W::Perform(Beat::BakeLow, Gesture::Key),
        "完成一步",
    );
    advance(&mut g, 440);
    station_step(
        &mut g,
        t,
        oven,
        W::Perform(Beat::Take, Gesture::Key),
        "完成一步",
    );
    operation(
        &mut g,
        t,
        work(oven, W::Perform(Beat::Serve, Gesture::Key)),
        "这一段还在加工",
    );
    advance(&mut g, 40);
    let remaining = job(&g, t, oven).remaining_ms();
    assert!((3700..=4000).contains(&remaining));
    g = Game::restore(g.snapshot()).unwrap();
    assert_eq!(job(&g, t, oven).remaining_ms(), remaining);
    assert_eq!(staged(&g, t, Item::BakingTray), 0);
    operation(&mut g, t, work(oven, W::Discard), "已清理当前工位");
    assert_eq!(staged(&g, t, Item::BakingTray), 1);
    assert_eq!(staged(&g, t, Item::DinnerPlate), 1);
}
