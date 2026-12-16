use super::*;
use kitchen::{PrepAction as A, PrepRecipe as R, Technique as T};
fn reload(g: &Game) -> Game {
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(g).unwrap();
    store.load().unwrap().unwrap()
}
fn pan(g: &mut Game, at: BlockPosition) {
    place(g, at, Item::KitchenStove);
    give(g, Item::KitchenFryingPan, 1);
    aim_down(g, at);
    let bag = slot(g, Item::KitchenFryingPan);
    action(g, SurvivalAction::Load(bag), "已安装煎烤附件");
}
fn qty(g: &Game, item: Item) -> u16 {
    g.survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .flatten()
        .filter(|s| s.item == item)
        .map(|s| u16::from(s.seasoning_units().unwrap()) * s.count)
        .sum()
}
fn level(g: &Game, t: T) -> u8 {
    g.survival().unwrap().chef_progress().proficiency(t)
}

#[test]
fn four_oil_batches_use_one_cup_and_return_it_once_even_across_save() {
    for (aromatic, recipe, result) in [
        (Item::SpringOnion, R::ScallionOil, Item::ScallionOil),
        (Item::DriedChili, R::ChiliOil, Item::ChiliOil),
    ] {
        let mut g = camp();
        let at = BlockPosition([7, 1, 8]);
        pan(&mut g, at);
        train(&mut g, at, T::Turning);
        give(&mut g, Item::PeanutOil, 1);
        give(&mut g, aromatic, 1);
        give(&mut g, Item::Charcoal, 5);
        let cups = count(&g, Item::Cup);
        start_prep(&mut g, at, recipe);
        action(
            &mut g,
            SurvivalAction::ChefPrep {
                at,
                action: A::Cancel,
            },
            "已收回本批",
        );
        assert_eq!(qty(&g, Item::PeanutOil), 8);
        assert_eq!(count(&g, Item::Cup), cups);
        for i in 1..=4 {
            if qty(&g, aromatic) == 0 {
                give(&mut g, aromatic, 1);
            }
            let available = qty(&g, aromatic);
            start_prep(&mut g, at, recipe);
            if i == 2 {
                g = reload(&g);
            }
            complete_preparation(&mut g, at);
            assert_eq!(qty(&g, Item::PeanutOil), 8 - 2 * i);
            assert_eq!(qty(&g, aromatic), available - 1);
            assert_eq!(qty(&g, result), 2 * i);
            assert_eq!(count(&g, Item::Cup), cups + u16::from(i == 4));
            assert!(g.survival().unwrap().chef_inputs(at).is_empty());
        }
        assert_eq!(count(&g, Item::Charcoal), 0);
    }
}

#[test]
fn both_noodle_routes_require_assembly_before_using_the_input() {
    let mut g = camp();
    let at = BlockPosition([7, 2, 8]);
    place(&mut g, BlockPosition([7, 1, 8]), Item::KitchenCounter);
    place(&mut g, at, Item::KitchenRollingBoard);
    give(&mut g, Item::DirectDough, 2);
    set_dough(&mut g, at, false);
    let prep = |action| SurvivalAction::ChefPrep { at, action };
    action(
        &mut g,
        prep(A::Operate(R::HandmadeNoodles.operation())),
        "请先练习对应技法",
    );
    assert_eq!(g.survival().unwrap().chef_inputs(at).len(), 1);
    action(&mut g, prep(A::Roll { all: false }), "开始擀皮");
    advance(&mut g, 25);
    action(&mut g, prep(A::CutNoodles), "请先练习对应技法");
    assert_eq!(g.survival().unwrap().rolling_board(at).unwrap().sheets, 1);
    assert!(
        !g.survival()
            .unwrap()
            .chef_progress()
            .made_product_line(Item::HandmadeNoodles)
    );
    train(&mut g, at, T::Assembly);
    action(&mut g, prep(A::CutNoodles), "已取一份面皮切面");
    complete_preparation(&mut g, at);
    start_prep(&mut g, at, R::HandmadeNoodles);
    complete_preparation(&mut g, at);
    assert_eq!(count(&g, Item::HandmadeNoodles), 2);
    assert!(
        g.survival()
            .unwrap()
            .chef_progress()
            .made_product_line(Item::HandmadeNoodles)
    );
}

#[test]
fn searing_is_manual_until_three_groups_then_turns_in_background_without_skipping_heat() {
    let mut g = camp();
    let (hub, _) = kitchen(&mut g);
    let at = BlockPosition([7, 1, 6]);
    pan(&mut g, at);
    train(&mut g, hub, T::Turning);
    place(&mut g, BlockPosition([7, 1, 8]), Item::KitchenBoilingPot);
    for _ in 0..3 {
        train(&mut g, hub, T::Heat);
    }
    for (i, turn) in [120, 315, 315, 0, 315].into_iter().enumerate() {
        put_pantry(&mut g, hub, Item::BeefPatty);
        put_pantry(&mut g, hub, Item::Charcoal);
        let load = if i == 4 {
            W::LoadManual(P::Sear)
        } else {
            W::Load(P::Sear)
        };
        station_step(&mut g, hub, at, load, "食材已放入工位");
        let start = g.tick();
        station_step(
            &mut g,
            hub,
            at,
            W::Perform(Beat::HeatMedium, Gesture::Key),
            "完成一步",
        );
        if turn == 0 {
            assert!(job(&g, hub, at).assisted());
            advance(&mut g, 313);
            g = reload(&g);
            assert_eq!(job(&g, hub, at).current().unwrap().beat, Beat::Turn);
            advance(&mut g, 1);
            assert_eq!(job(&g, hub, at).current().unwrap().beat, Beat::Take);
            assert_eq!(job(&g, hub, at).remaining_ms(), 15750);
        } else {
            assert!(!job(&g, hub, at).assisted());
            advance(&mut g, turn - 1);
            operation(
                &mut g,
                hub,
                work(at, W::Perform(Beat::Turn, Gesture::Key)),
                "完成一步",
            );
        }
        assert_eq!(level(&g, T::Turning), [1, 2, 3, 3, 3][i]);
        finish_task(&mut g, hub, at);
        assert_eq!(g.tick() - start, 631);
        operation(&mut g, hub, work(at, W::Collect), "备料已留在本厨房");
        assert_eq!(drawer_count(&g, hub, Item::Charcoal), 0);
    }
}

#[test]
fn assembly_scores_one_group_per_wrap_then_preserves_placement_and_serving() {
    let mut g = camp();
    let (hub, _) = kitchen(&mut g);
    train(&mut g, hub, T::Assembly);
    for i in 0..4 {
        supply_order(&mut g, hub, Recipe::MeatWrap);
        cut(&mut g, hub, Item::RoastedMeat, kitchen::CutStyle::Slice);
        cut(&mut g, hub, Item::Cabbage, kitchen::CutStyle::Slice);
        load(&mut g, hub, hub, P::Wrap);
        let drop = Gesture::Drop {
            point: [if i == 0 { 610 } else { 500 }, 500],
            zone: 1,
        };
        operation(
            &mut g,
            hub,
            work(hub, W::Perform(Beat::Arrange, drop)),
            "完成一步",
        );
        assert_eq!(level(&g, T::Assembly), [1, 1, 2, 3][i]);
        if i == 3 {
            assert!(job(&g, hub, hub).assisted());
            advance(&mut g, 24);
            assert_eq!(job(&g, hub, hub).current().unwrap().beat, Beat::Press);
            advance(&mut g, 1);
            assert_eq!(job(&g, hub, hub).current().unwrap().beat, Beat::Serve);
        } else {
            operation(
                &mut g,
                hub,
                work(
                    hub,
                    W::Perform(Beat::Press, Gesture::Press { held_ms: 1300 }),
                ),
                "完成一步",
            );
        }
        assert_eq!(level(&g, T::Assembly), [1, 2, 3, 3][i]);
        finish_task(&mut g, hub, hub);
        collect(&mut g, hub, hub);
    }
    assert_eq!(count(&g, Item::MeatWrap), 4);
}

#[test]
fn heat_assist_waits_for_real_water_then_changes_fire_once_without_a_second_fuel() {
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    let stove = BlockPosition([7, 1, 6]);
    place(&mut g, stove, Item::KitchenBoilingPot);
    let drawer = kitchen::Kitchen::from_part(t, g.world().block(t).unwrap())
        .unwrap()
        .drawer()
        .unwrap();
    let at = drawer.checked_offset([0, 0, -1]).unwrap();
    pan(&mut g, at);
    let base = drawer.checked_offset([0, 0, 1]).unwrap();
    let board = base.checked_offset([0, 1, 0]).unwrap();
    place(&mut g, base, Item::KitchenCounter);
    place(&mut g, board, Item::KitchenRollingBoard);
    train(&mut g, t, T::Heat);
    train(&mut g, t, T::Heat);
    train(&mut g, t, T::Turning);
    for assisted in [false, true] {
        supply_order(&mut g, t, Recipe::Potstickers);
        let dough = g
            .survival()
            .unwrap()
            .chef_staging_slots(g.world(), t)
            .iter()
            .position(|s| s.is_some_and(|s| s.item == Item::DirectDough))
            .unwrap();
        operation(
            &mut g,
            t,
            Cook::Take {
                area: Area::Staging,
                slot: dough,
            },
            "",
        );
        set_dough(&mut g, board, false);
        let prep = |action| SurvivalAction::ChefPrep { at: board, action };
        action(&mut g, prep(A::Roll { all: false }), "开始擀皮");
        cut(&mut g, t, Item::Pork, kitchen::CutStyle::Dice);
        cut(&mut g, t, Item::Cabbage, kitchen::CutStyle::Dice);
        action(&mut g, prep(A::StoreSheets), "面皮已收好");
        run_task(&mut g, t, P::Fill);
        load(&mut g, t, at, P::FryDumplings);
        station_step(
            &mut g,
            t,
            at,
            W::Perform(Beat::HeatHigh, Gesture::Key),
            "完成一步",
        );
        advance(&mut g, 340);
        assert_eq!(job(&g, t, at).current().unwrap().beat, Beat::Add);
        assert_eq!(drawer_count(&g, t, Item::BoiledWaterCup), 1);
        assert_eq!(drawer_count(&g, t, Item::Charcoal), 0);
        station_step(
            &mut g,
            t,
            at,
            W::Perform(Beat::Add, Gesture::Key),
            "完成一步",
        );
        assert_eq!(drawer_count(&g, t, Item::BoiledWaterCup), 0);
        assert_eq!(job(&g, t, at).assisted(), assisted);
        advance(&mut g, 178);
        assert_eq!(job(&g, t, at).heat(), Some(Beat::HeatHigh));
        advance(&mut g, 1);
        if !assisted {
            assert_eq!(level(&g, T::Heat), 2);
            operation(
                &mut g,
                t,
                work(at, W::Perform(Beat::HeatMedium, Gesture::Key)),
                "完成一步",
            );
        }
        assert_eq!(level(&g, T::Heat), 3);
        assert_eq!(job(&g, t, at).heat(), Some(Beat::HeatMedium));
        assert_eq!(job(&g, t, at).current().unwrap().beat, Beat::Serve);
        finish_task(&mut g, t, at);
        collect(&mut g, t, at);
    }
    assert_eq!(count(&g, Item::Potstickers), 2);
}
