//! Five advanced recipes. Reuse one prepared pantry for two independent
//! replays so a diary entry can never be a prerequisite for daily service.
use super::*;
use kitchen::PrepRecipe as Prep;

fn stocked(r: Recipe) -> (Game, BlockPosition) {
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
    match r {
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
        Recipe::CenturyEggTofu => {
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
    (g, t)
}
fn check(r: Recipe) {
    let (mut g, t) = stocked(r);
    if matches!(
        r,
        Recipe::SweetSourRibs | Recipe::LanzhouBeefNoodles | Recipe::CenturyEggTofu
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
            r == Recipe::SweetSourRibs,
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
            challenge_load(&g, t, r).len()
        );
    }
    cook_order(&mut g, t, r, Mode::Challenge, [0, 0, 0, 160]);
    let result = g
        .survival()
        .unwrap()
        .chef_room(t)
        .unwrap()
        .served()
        .unwrap();
    assert_eq!(result.item, expected);
    assert_eq!(result.kitchen_quality(), Some(Quality::Perfect), "{r:?}");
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
