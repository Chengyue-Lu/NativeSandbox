use super::*;
use kitchen::{Award, Benefit, DiningAction as D};

fn table(x: i32, z: i32) -> BlockPosition {
    BlockPosition([x, 1, z])
}
fn dine(g: &mut Game, t: BlockPosition, command: D, msg: &'static str) {
    aim_down(g, t);
    action(g, SurvivalAction::Dining { at: t, command }, msg);
}
fn serve(g: &mut Game, t: BlockPosition, i: Item) {
    give(g, i, 1);
    aim_down(g, t);
    let from = slot(g, i);
    action(g, SurvivalAction::Load(from), "料理已摆上餐桌");
}
pub(super) fn save_demo(g: &Game, name: &str, feet: [f32; 3], pitch: f32) {
    if let Some(dir) = std::env::var_os("CHEF_BATCH5_ACCEPTANCE_DIR") {
        let mut s = g.snapshot();
        s.player.feet = feet;
        s.player.yaw = 0.;
        s.player.pitch = pitch;
        s.player.vertical_speed = 0.;
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut store = WorldStore::open(&dir.join(format!("{name}.sqlite3"))).unwrap();
        let game = Game::restore(s).unwrap();
        store.save(&game).unwrap();
        assert_eq!(
            store
                .load()
                .unwrap()
                .unwrap()
                .survival()
                .unwrap()
                .chef_progress(),
            game.survival().unwrap().chef_progress()
        );
    }
}
#[test]
fn all_specialties_keep_real_portions_and_visible_glassware() {
    let foods = [
        Item::SteamedFish,
        Item::SoupDumplings,
        Item::LanzhouBeefNoodles,
        Item::SweetSourRibs,
        Item::FruitCake,
        Item::HainanChickenRice,
    ];
    let mut g = sample_table(&foods, "Six");
    let others = kitchen::advanced()
        .map(|r| r.definition().product)
        .filter(|i| !foods.contains(i))
        .collect::<Vec<_>>();
    assert_eq!(others.len(), 25);
    for (n, dishes) in others.chunks(5).enumerate() {
        let mut sample = sample_table(dishes, &format!("Servings-{}", n + 1));
        for (i, &item) in dishes.iter().enumerate() {
            let at = table(5 + i as i32, 8);
            dine(&mut sample, at, D::Take, "已从餐桌取回料理");
            let hand = slot(&sample, item);
            let held = sample.survival().unwrap().inventory().slots()[hand].unwrap();
            assert!(held.half_serving());
            aim_down(&mut sample, at);
            action(&mut sample, SurvivalAction::Load(hand), "料理已摆上餐桌");
            assert!(
                sample
                    .survival()
                    .unwrap()
                    .table_food_at(at)
                    .unwrap()
                    .half_serving()
            );
        }
    }
    for (i, item) in engine_core::glass::VESSELS.into_iter().enumerate() {
        let at = table(5 + i as i32, 11);
        place(&mut g, at, item);
        assert_eq!(g.world().block(at), item.placed_cup());
    }
    save_demo(&g, "Glassware", [7.5, 1., 14.6], -0.46);
    for (i, item) in engine_core::glass::VESSELS.into_iter().enumerate() {
        let at = table(5 + i as i32, 11);
        aim_down(&mut g, at);
        action(
            &mut g,
            SurvivalAction::Load(engine_core::content::BAG_SIZE - 1),
            "Cup taken",
        );
        assert_eq!(count(&g, item), 1);
        g = Game::restore(g.snapshot()).unwrap();
    }
}

fn sample_table(foods: &[Item], name: &str) -> Game {
    let mut g = camp();
    for (i, item) in foods.iter().copied().enumerate() {
        let t = table(5 + i as i32, 8);
        place(&mut g, t, Item::KitchenDiningTable);
        serve(&mut g, t, item);
        let stack = g.survival().unwrap().table_food_at(t).unwrap();
        assert_eq!(stack.item, item);
        assert!(!stack.half_serving());
    }
    let camera = [5. + foods.len() as f32 * 0.5, 3.5, 11.4];
    save_demo(&g, &format!("{name}-full"), camera, -0.835);
    for (i, item) in foods.iter().copied().enumerate() {
        let mut scene = g.snapshot();
        let mut v = serde_json::to_value(scene.survival.take().unwrap()).unwrap();
        v["food"] = serde_json::json!(1);
        v["saturation"] = serde_json::json!(0);
        scene.survival = Some(serde_json::from_value(v).unwrap());
        g = Game::restore(scene).unwrap();
        let t = table(5 + i as i32, 8);
        dine(&mut g, t, D::Eat, "已享用一份，桌上还剩一份");
        let stack = g.survival().unwrap().table_food_at(t).unwrap();
        assert_eq!(stack.item, item);
        assert!(stack.half_serving());
    }
    save_demo(&g, &format!("{name}-half"), camera, -0.835);
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&g).unwrap();
    let g = store.load().unwrap().unwrap();
    for (i, item) in foods.iter().copied().enumerate() {
        let food = g
            .survival()
            .unwrap()
            .table_food_at(table(5 + i as i32, 8))
            .unwrap();
        assert!(food.half_serving() && food.item == item);
    }
    g
}

#[test]
fn two_portions_can_travel_with_a_meal_and_refund_the_plate_once() {
    let mut g = camp();
    let t = table(8, 9);
    place(&mut g, t, Item::KitchenDiningTable);
    serve(&mut g, t, Item::Burger);
    assert_eq!(g.survival().unwrap().meal_seconds(Benefit::Labor), 0);
    assert!(!g.survival().unwrap().chef_progress().has_made(Item::Burger));
    dine(
        &mut g,
        t,
        D::Exhibit {
            slot: 0,
            recipe: Recipe::Burger,
        },
        "请先取回真菜",
    );
    let mut save = g.snapshot();
    let mut v = serde_json::to_value(save.survival.take().unwrap()).unwrap();
    v["food"] = serde_json::json!(2);
    v["saturation"] = serde_json::json!(0);
    save.survival = Some(serde_json::from_value(v).unwrap());
    let mut g = Game::restore(save).unwrap();
    save_demo(&g, "Tasting", [8.5, 1.0, 11.45], -0.56);
    let plates = count(&g, Item::DinnerPlate);
    dine(&mut g, t, D::Eat, "已享用一份，桌上还剩一份");
    assert!(
        g.survival()
            .unwrap()
            .table_food_at(t)
            .unwrap()
            .half_serving()
    );
    assert_eq!(count(&g, Item::DinnerPlate), plates);
    assert_eq!(g.survival().unwrap().meal_seconds(Benefit::Labor), 90);
    let mut g = Game::restore(g.snapshot()).unwrap();
    dine(&mut g, t, D::Take, "已从餐桌取回料理");
    let held = slot(&g, Item::Burger);
    assert!(
        g.survival().unwrap().inventory().slots()[held]
            .unwrap()
            .half_serving()
    );
    aim_down(&mut g, t);
    action(&mut g, SurvivalAction::Load(held), "料理已摆上餐桌");
    dine(&mut g, t, D::Eat, "已吃完这道菜");
    dine(&mut g, t, D::Eat, "没有可分的菜");
    assert_eq!(count(&g, Item::DinnerPlate), plates + 1);
    dine(
        &mut g,
        t,
        D::Exhibit {
            slot: 0,
            recipe: Recipe::Burger,
        },
        "亲手做到完美后可陈列",
    );
}
#[test]
fn a_connected_six_course_table_has_a_position_based_menu() {
    let mut g = camp();
    kitchen(&mut g);
    let foods = [
        Item::CookedRice,
        Item::SteamedEgg,
        Item::CucumberSalad,
        Item::MushroomSoup,
        Item::StrawberryPastry,
        Item::SeasonalFruitPlate,
    ];
    let t = table(4, 11);
    for (i, food) in foods.into_iter().enumerate() {
        let at = table(4 + i as i32, 11);
        place(&mut g, at, Item::KitchenDiningTable);
        serve(&mut g, at, food);
    }
    dine(&mut g, t, D::SaveMenu, "已记下这桌菜的位置和份数");
    let s = g.survival().unwrap();
    assert!(s.chef_progress().earned(Award::Feast));
    assert!(s.table_summary(g.world(), t).feast());
    assert!(s.table_summary(g.world(), t).missing.is_empty());
    assert!(!s.chef_progress().earned(Award::EveryDish));
    save_demo(&g, "Banquet", [6.5, 1.6, 14.2], -0.46);

    dine(&mut g, t, D::Take, "已从餐桌取回料理");
    let g = Game::restore(g.snapshot()).unwrap();
    let s = g.survival().unwrap();
    let summary = s.table_summary(g.world(), t);
    assert!(!summary.feast());
    assert_eq!(summary.missing.len(), 1);
    assert_eq!(summary.missing[0].item, Item::CookedRice);
    assert!(s.chef_progress().earned(Award::Feast));
}

#[test]
fn full_exhibition_needs_one_contiguous_table_and_never_grants_food() {
    // This layout fixture seeds previous personal scores, not successful
    // playthroughs. The final recipe, display controls and joins use game actions.
    let last = Recipe::EightTreasureCongee;
    let (g, t) = samples::stocked(last);
    let mut snapshot = g.snapshot();
    let mut m = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
    let prev = kitchen::advanced()
        .filter(|&r| r != last)
        .map(|r| {
            (
                r,
                kitchen::DishRecord {
                    cooked: 1,
                    first_perfect: true,
                    best_ms: Some(30000),
                    best_perfect_ms: Some(30000),
                    ..Default::default()
                },
            )
        })
        .collect::<Vec<_>>();
    m["chef"]["progress"]["records"] = serde_json::to_value(prev).unwrap();
    m["chef"]["progress"]["product_lines"] = serde_json::json!(3);
    snapshot.survival = Some(serde_json::from_value(m).unwrap());
    let mut g = Game::restore(snapshot).unwrap();
    let score = g.survival().unwrap().chef_progress().points();
    cook_order(&mut g, t, last, Mode::Challenge, [0; 4]);
    operation(&mut g, t, Cook::Collect, "");
    assert_eq!(
        g.survival().unwrap().chef_progress().points(),
        score + 2 + Award::Michelin.points()
    );
    let positions = [
        (4, 11),
        (5, 11),
        (6, 11),
        (7, 11),
        (4, 12),
        (5, 12),
        (6, 12),
        (8, 12),
    ];
    for (x, z) in positions {
        place(&mut g, table(x, z), Item::KitchenDiningTable);
    }
    for (i, r) in kitchen::advanced().enumerate() {
        let (x, z) = positions[i / 4];
        dine(
            &mut g,
            table(x, z),
            D::Exhibit {
                slot: (i % 4) as u8,
                recipe: r,
            },
            "展品已摆放",
        );
    }
    assert!(!g.survival().unwrap().chef_progress().earned(Award::Banquet));
    let bridge = table(7, 12);
    place(&mut g, bridge, Item::KitchenDiningTable);
    let player = g.survival().unwrap();
    assert!(player.chef_progress().earned(Award::Banquet));
    assert_eq!(player.table_summary(g.world(), bridge).models.len(), 31);
    assert_eq!(player.chef_displays().count(), 0);
    assert_eq!(count(&g, Item::EightTreasureCongee), 1);
    let score = player.chef_progress().points();
    save_demo(&g, "Exhibition", [6.55, 2.4, 15.5], -0.52);
    let mut g = Game::restore(g.snapshot()).unwrap();
    let t = table(4, 11);
    dine(&mut g, t, D::Clear(0), "已收起展品");
    assert!(!g.survival().unwrap().table_summary(g.world(), t).complete());
    dine(
        &mut g,
        t,
        D::Exhibit {
            slot: 0,
            recipe: kitchen::advanced().next().unwrap(),
        },
        "展品已摆放",
    );
    dine(&mut g, t, D::Eat, "没有可分的菜");
    assert_eq!(g.survival().unwrap().chef_progress().points(), score);
}

#[test]
fn first_perfect_unlocks_only_the_cooks_model_and_full_saturation_bonus() {
    let r = Recipe::EightTreasureCongee;
    let (mut g, t) = samples::stocked(r);
    let old = g.survival().unwrap().chef_progress().points();
    cook_order(&mut g, t, r, Mode::Challenge, [0; 4]);
    operation(&mut g, t, Cook::Collect, "");
    assert_eq!(g.survival().unwrap().chef_progress().points(), old + 2);
    let pos = table(7, 11);
    place(&mut g, pos, Item::KitchenDiningTable);
    let held = slot(&g, Item::EightTreasureCongee);
    aim_down(&mut g, pos);
    action(&mut g, SurvivalAction::Load(held), "料理已摆上餐桌");
    let mut s = g.snapshot();
    let mut v = serde_json::to_value(s.survival.take().unwrap()).unwrap();
    v["food"] = serde_json::json!(8);
    v["saturation"] = serde_json::json!(0);
    s.survival = Some(serde_json::from_value(v).unwrap());
    let mut g = Game::restore(s).unwrap();
    save_demo(&g, "PerfectMeal", [7.5, 1., 13.45], -0.55);
    dine(&mut g, pos, D::Eat, "已享用一份，桌上还剩一份");
    assert_eq!(g.survival().unwrap().meal_seconds(Benefit::Fullness), 180);
    let remain = g.survival().unwrap().table_food_at(pos).unwrap();
    assert_eq!(remain.kitchen_quality(), Some(Quality::Perfect));
    assert!(
        (g.survival()
            .unwrap()
            .meal_preview(remain)
            .unwrap()
            .saturation()
            - 7.15)
            .abs()
            < 0.001
    );
    dine(&mut g, pos, D::Eat, "已吃完这道菜");
    assert_eq!(g.survival().unwrap().meal_seconds(Benefit::Fullness), 360);
    assert!((g.survival().unwrap().saturation() - 14.3).abs() < 0.01);
    dine(&mut g, pos, D::Exhibit { slot: 3, recipe: r }, "展品已摆放");
    assert_eq!(count(&g, Item::EightTreasureCongee), 0);
    assert_eq!(g.survival().unwrap().chef_progress().points(), old + 2);
    assert_eq!(g.survival().unwrap().table_models(pos)[3], Some(r));
}
