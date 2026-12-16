use super::*;
use kitchen::{Fixture as F, HandSlot as H, PrepAction as A, PreparationState as State};

fn click(g: &mut Game, hub: BlockPosition, s: H) {
    operation(
        g,
        hub,
        Cook::Touch {
            slot: s,
            right: false,
        },
        "",
    );
}

fn reload(g: &Game) -> Game {
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(g).unwrap();
    store.load().unwrap().unwrap()
}

#[test]
fn portions_keep_their_exact_physical_slot_across_pages_and_reload() {
    let mut g = camp();
    let (hub, _) = kitchen(&mut g);
    let row = |n| BlockPosition([7, 1, 6 - n]);
    for n in 0..5 {
        place(&mut g, row(n), Item::KitchenCounterDrawer);
    }
    aim_down(&mut g, hub);
    put_pantry(&mut g, hub, Item::BakedPotato);
    run_task(&mut g, hub, P::Mash);
    let part = |g: &Game| g.survival().unwrap().chef_preparations(g.world(), hub)[0];
    assert_eq!(part(&g).state, State::PotatoMash);
    let original = part(&g).slot;
    click(&mut g, hub, H::Drawer(original));
    click(&mut g, hub, H::Drawer(32));
    assert_eq!(part(&g).slot, 32);
    let mut g = reload(&g);
    assert_eq!(part(&g).slot, 32);
    let p = g.survival().unwrap();
    let real = p.drawer_portion(row(4), 2).unwrap();
    assert_eq!(real.state, State::PotatoMash);
    assert_eq!(p.output_bin(row(4)).unwrap().slots().len(), 5);
    give(&mut g, Item::Tomato, 1);
    let bag = slot(&g, Item::Tomato);
    click(&mut g, hub, H::Bag(bag));
    operation(
        &mut g,
        hub,
        Cook::Touch {
            slot: H::Drawer(32),
            right: false,
        },
        "半成品占用该格",
    );
    click(&mut g, hub, H::Drawer(33));
    click(&mut g, hub, H::Drawer(32));
    click(&mut g, hub, H::Drawer(13));
    assert_eq!(part(&g).slot, 13);
    let p = g.survival().unwrap();
    assert_eq!(
        p.output_bin(row(4)).unwrap().slots()[3].unwrap().item,
        Item::Tomato
    );
    assert!(p.drawer_portion(row(4), 2).is_none());
    assert_eq!(
        p.drawer_portion(row(0), 3).unwrap().state,
        State::PotatoMash
    );
    click(&mut g, hub, H::Drawer(13));
    operation(&mut g, hub, Cook::Settle, "");
    assert_eq!(part(&g).slot, 13);
}

#[test]
fn tableware_only_appears_if_linked_and_is_the_same_stack() {
    for kind in [F::DishRack, F::CombinedRack] {
        let mut g = camp();
        let (t, _) = kitchen(&mut g);
        give(&mut g, Item::Bowl, 3);
        let bag_slot = slot(&g, Item::Bowl);
        let put = Cook::Put {
            bag_slot,
            area: Area::Vessels,
        };
        operation(&mut g, t, put, "请接入餐具架，或将餐具直接放入工位");
        assert_eq!(count(&g, Item::Bowl), 3);
        let r = BlockPosition([7, 1, 6]);
        place(&mut g, r, kind.item());
        operation(&mut g, t, put, "");
        let p = g.survival().unwrap();
        assert_eq!(p.chef_vessel_rack(g.world(), t).unwrap().position, r);
        assert_eq!(
            p.output_bin(r).unwrap().slots()[0].unwrap().item,
            Item::Bowl
        );
        aim_down(&mut g, r);
        let take = inputs::take_tool(&g, r);
        action(&mut g, take, "请先清空并关好架子");
        click(&mut g, t, H::Vessel(0));
        click(&mut g, t, H::Bag(bag_slot));
        assert_eq!(count(&g, Item::Bowl), 3);
        assert!(g.survival().unwrap().output_bin(r).unwrap().slots()[0].is_none());
        action(&mut g, take, "已取下厨具");
        assert!(
            g.survival()
                .unwrap()
                .chef_vessel_rack(g.world(), t)
                .is_none()
        );
    }
}

#[test]
fn connecting_a_busy_rolling_board_adopts_a_stranded_sheet() {
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    let r = BlockPosition([7, 2, 5]);
    place(&mut g, BlockPosition([7, 1, 5]), Item::KitchenCounter);
    place(&mut g, r, Item::KitchenRollingBoard);
    train(&mut g, r, kitchen::Technique::Assembly);
    give(&mut g, Item::DirectDough, 2);
    set_dough(&mut g, r, true);
    let prep = |action| SurvivalAction::ChefPrep { at: r, action };
    action(&mut g, prep(A::Roll { all: false }), "开始擀皮");
    advance(&mut g, 26);
    action(&mut g, prep(A::TakeSheet), "");
    operation(&mut g, r, Cook::Settle, "未放下的物品保留在厨房光标");
    place(&mut g, BlockPosition([7, 1, 6]), Item::KitchenCounter);
    let mut g = reload(&g);
    let p = g.survival().unwrap();
    assert_eq!(p.kitchen_owner(g.world(), r), Some(t));
    assert!(p.chef_room(r).is_none_or(|r| r.cursor().is_none()));
    let parts = p.chef_preparations(g.world(), t);
    assert_eq!(parts.len(), 1);
    assert!(parts[0].local && parts[0].state == State::Sheet);
    assert_eq!(p.chef_inputs(r).len(), 1);
    aim_down(&mut g, r);
    action(&mut g, prep(A::Take(0)), "已取回材料");
    let take = inputs::take_tool(&g, r);
    action(&mut g, take, "已取下厨具");
    assert_eq!(count(&g, Item::DirectDough), 1);
    assert_eq!(
        g.survival().unwrap().chef_preparations(g.world(), t).len(),
        1
    );
}

#[test]
fn full_drawers_keep_returns_until_the_player_claims_them_once() {
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    let stove = BlockPosition([7, 1, 6]);
    place(&mut g, stove, Item::KitchenBoilingPot);
    train(&mut g, t, kitchen::Technique::Heat);
    give(&mut g, Item::Tomato, 10);
    let bag = slot(&g, Item::Tomato);
    click(&mut g, t, H::Bag(bag));
    for i in 0..10 {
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
    assert_eq!(drawer_count(&g, t, Item::Tomato), 10);
    let cups = count(&g, Item::Cup);
    for item in [Item::BoiledWaterCup, Item::Egg] {
        give(&mut g, item, 1);
        let source = kitchen::Source::Bag(slot(&g, item));
        operation(&mut g, t, Cook::Place { at: stove, source }, "已放入工位");
    }
    operation(
        &mut g,
        t,
        work(stove, W::Load(P::BoilEgg)),
        "食材已放入工位",
    );
    let mut g = reload(&g);
    assert_eq!(
        g.survival()
            .unwrap()
            .chef_room(t)
            .unwrap()
            .pending_returns(),
        1
    );
    operation(&mut g, t, Cook::ClaimReturns, "");
    operation(&mut g, t, Cook::ClaimReturns, "");
    assert_eq!(count(&g, Item::Cup), cups + 1);
    assert_eq!(drawer_count(&g, t, Item::Tomato), 10);
}

#[test]
fn cabinet_and_drawer_do_not_share_stock_or_reassign_occupied_positions() {
    let mut g = camp();
    let (t, _) = kitchen(&mut g);
    place(&mut g, BlockPosition([7, 1, 6]), Item::KitchenCabinet);
    place(&mut g, BlockPosition([7, 1, 5]), Item::KitchenCabinet);
    let base = BlockPosition([6, 1, 5]);
    place(&mut g, base, Item::KitchenCounterDrawer);
    aim_down(&mut g, t);
    put_pantry(&mut g, t, Item::BakedPotato);
    run_task(&mut g, t, P::Mash);
    let n = g.survival().unwrap().chef_preparations(g.world(), t)[0].slot;
    click(&mut g, t, H::Drawer(n));
    click(&mut g, t, H::Drawer(10));
    // Try to quick-move ordinary food through the front into a row whose first slot is occupied.
    let drawer = CraftingStation::ChefStorage(base, F::Drawer);
    give(&mut g, Item::Carrot, 2);
    let carrot = slot(&g, Item::Carrot);
    let mut view = g.snapshot();
    view.player.feet = [6.5, 1., 6.65];
    view.player.yaw = 0.;
    view.player.pitch = -0.77;
    view.player.vertical_speed = 0.;
    view.player.horizontal_motion = [0.; 2];
    g = Game::restore(view).unwrap();
    assert_eq!(
        g.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::OpenChest(base))]
        )
        .outcomes,
        [Outcome::ChestOpened(base)]
    );
    action(
        &mut g,
        SurvivalAction::Inventory {
            station: drawer,
            action: SlotAction::Quick(InventorySlot::Bag(carrot)),
        },
        "",
    );
    let p = g.survival().unwrap();
    assert!(p.drawer_portion(base, 0).is_some());
    assert!(p.output_bin(base).unwrap().slots()[0].is_none());
    assert_eq!(
        p.output_bin(base).unwrap().slots()[1].unwrap().item,
        Item::Carrot
    );
    assert_eq!(drawer_count(&g, t, Item::Carrot), 2);
}
