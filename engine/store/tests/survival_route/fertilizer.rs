use super::*;
use engine_core::{
    HorizontalFacing,
    content::{
        DIRT, FluidKind, SHORT_AXLE, WOODEN_FLUME, WOODEN_SPRINKLER, WOODEN_WATER_JUNCTION,
        WOODEN_WATER_PIPE, WOODEN_WATER_PIPE_Z, WOODEN_WATER_VALVE_Z,
    },
    farmstead::WATERWHEEL,
};

#[test]
fn fertilizer_from_normal_station_actions_reopens_with_its_configured_zone() {
    let at = |x, y, z| BlockPosition([x, y, z]);
    let feed = at(10, 4, 6);
    let tank = at(10, 5, 9);
    let mixer = at(10, 4, 8);
    let vat = at(10, 4, 10);
    let bin = at(14, 1, 5);
    let wheel = at(8, 4, 8);
    let valve = at(12, 4, 10);
    let soil = at(12, 1, 11);
    let clear_valve = at(12, 4, 8);
    let clear_soil = at(12, 1, 7);
    let advanced = at(14, 1, 12);

    let mut view = Game::stone_age_world(1122).snapshot();
    view.stream = None;
    view.player.feet = [13.5, 1.0, 5.5];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    let mut put = |where_: BlockPosition, state| blocks[where_.split().1.offset()] = state;
    for x in 0..16 {
        for z in 0..16 {
            put(at(x, 0, z), DIRT);
        }
    }
    let water = FluidKind::Water;
    for (position, state) in [
        (at(8, 2, 6), water.source()),
        (at(8, 2, 7), water.flow_state(6)),
        (at(9, 4, 8), SHORT_AXLE),
        (at(8, 4, 6), water.source()),
        (at(9, 4, 6), WOODEN_FLUME),
        (at(10, 4, 7), WOODEN_WATER_PIPE_Z),
        (at(10, 3, 6), DIRT),
        (at(10, 3, 8), DIRT),
        (at(10, 3, 10), DIRT),
        (at(11, 3, 10), DIRT),
        (at(10, 3, 11), DIRT),
        (at(11, 3, 11), DIRT),
        (at(10, 4, 9), WOODEN_WATER_JUNCTION + 3),
        (at(11, 4, 9), WOODEN_WATER_PIPE),
        (at(12, 4, 9), WOODEN_WATER_JUNCTION + 1),
        (at(12, 5, 9), water.source()),
        (at(11, 5, 9), WOODEN_FLUME + 2),
    ] {
        put(position, state);
    }
    put(valve, WOODEN_WATER_VALVE_Z);
    put(at(12, 4, 11), WOODEN_SPRINKLER + 1);
    put(soil, DIRT);
    put(clear_valve, WOODEN_WATER_VALVE_Z);
    put(at(12, 4, 7), WOODEN_SPRINKLER + 3);
    put(clear_soil, DIRT);
    put(advanced, engine_core::content::ADVANCED_WORKBENCH);
    for (offset, state) in WATERWHEEL.blueprint().cells() {
        put(wheel.checked_offset(offset).unwrap(), state);
    }
    view.sections.insert(vat.split().0, blocks);
    let mut game = Game::restore(view).unwrap();
    for (item, count) in [
        (Item::CompostBin, 1),
        (Item::GrassFiber, 4),
        (Item::WaterMixer, 1),
        (Item::FertilizerVat, 1),
        (Item::WoodenWaterTank, 2),
        (Item::Hoe, 1),
        (Item::Seeds, 2),
    ] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }

    let place = |game: &mut Game, where_: BlockPosition, item: Item| {
        let below = where_.checked_offset([0, -1, 0]).unwrap();
        let [x, y, z] = where_.0.map(|n| n as f32);
        let mut snapshot = game.snapshot();
        snapshot.player.feet = [x + 0.5, y + 2.2, z + 0.5];
        snapshot.player.pitch = -1.5;
        snapshot.player.yaw = 0.0;
        snapshot.player.vertical_speed = 0.0;
        *game = Game::restore(snapshot).unwrap();
        let hit = game.aim().unwrap();
        assert_eq!(hit.block, below);
        assert_eq!(hit.face, [0, 1, 0]);
        let index = slot(game, item);
        action(game, SurvivalAction::Place(index), "Block placed");
    };

    place(&mut game, bin, Item::CompostBin);
    place(&mut game, vat, Item::FertilizerVat);
    place(&mut game, mixer, Item::WaterMixer);
    let placed_mixer = game.world().block(mixer).unwrap();
    assert_eq!(
        engine_core::farmstead::mixing::mixer_facing(placed_mixer),
        Some(HorizontalFacing::South)
    );
    place(&mut game, feed, Item::WoodenWaterTank);
    place(&mut game, tank, Item::WoodenWaterTank);

    aim_at(&mut game, bin.0);
    let scraps = slot(&game, Item::GrassFiber);
    action(&mut game, SurvivalAction::Load(scraps), "已放入堆肥余料");
    assert_eq!(count(&game, Item::GrassFiber), 0);
    advance(&mut game, 1200);
    aim_at(&mut game, bin.0);
    action(&mut game, SurvivalAction::Load(BAG_SIZE - 1), "已取出原肥");
    assert_eq!(count(&game, Item::RawCompost), 1);

    aim_at(&mut game, mixer.0);
    let compost = slot(&game, Item::RawCompost);
    action(&mut game, SurvivalAction::Load(compost), "已向搅拌机投原肥");
    action(
        &mut game,
        SurvivalAction::Load(BAG_SIZE - 1),
        "已启动肥液工单",
    );
    let installed = engine_core::farmstead::Waterwheel::from_part(
        game.world(),
        wheel,
        game.world().block(wheel).unwrap(),
    )
    .unwrap();
    assert!(
        installed.driven(game.world()),
        "wheel path: {:?}",
        (6..10)
            .map(|z| game.world().fluid_at(at(8, 2, z)))
            .collect::<Vec<_>>()
    );
    advance(&mut game, 180);
    let mode = game.survival().unwrap();
    assert_eq!(
        mode.fertilizer_amount(vat),
        Some(1000),
        "{:?}",
        mode.mixer_status(mixer)
    );
    assert_eq!(
        mode.stone_age_progress().unwrap().first_fertilizer_vat,
        Some(vat)
    );

    for field in [soil, clear_soil] {
        aim_at(&mut game, field.0);
        let hoe = slot(&game, Item::Hoe);
        action(&mut game, SurvivalAction::Till(hoe), "Soil tilled");
        let seed = slot(&game, Item::Seeds);
        action(&mut game, SurvivalAction::Sow(seed), "Seeds planted");
    }
    aim_at(&mut game, valve.0);
    action(&mut game, SurvivalAction::Load(BAG_SIZE - 1), "水阀已打开");
    let mut snapshot = game.snapshot();
    snapshot.player.crouched = true;
    game = Game::restore(snapshot).unwrap();
    aim_at(&mut game, valve.0);
    let outcomes = game
        .step(
            Motion {
                sneak: true,
                ..Motion::default()
            },
            &[Action::Survival(SurvivalAction::Load(BAG_SIZE - 1))],
        )
        .outcomes;
    assert!(matches!(
        outcomes.as_slice(),
        [Outcome::SurvivalMessage("支路母液比例 5%")]
    ));

    advance(&mut game, 21);
    let mode = game.survival().unwrap();
    assert_eq!(mode.fertilizer_dose(soil).0, 100);
    assert_eq!(
        mode.stone_age_progress().unwrap().first_fertilized_soil,
        Some(soil)
    );
    let before = mode.fertilizer_amount(vat).unwrap();
    assert_eq!(before, 1000);
    assert_eq!(mode.fertilizer_available(vat), Some(900));

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    drop(store);
    let mut reopened = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    let mode = reopened.survival().unwrap();
    assert_eq!(mode.fertilizer_ratio(valve), 5);
    assert_eq!(mode.fertilizer_amount(vat), Some(before));
    advance(&mut reopened, 20);
    assert_eq!(
        reopened.survival().unwrap().fertilizer_amount(vat),
        Some(before)
    );
    assert_eq!(
        reopened.survival().unwrap().fertilizer_available(vat),
        Some(900)
    );
    aim_at(&mut reopened, clear_valve.0);
    action(
        &mut reopened,
        SurvivalAction::Load(BAG_SIZE - 1),
        "水阀已打开",
    );
    for expected in ["支路母液比例 10%", "支路母液比例 20%"] {
        let mut snapshot = reopened.snapshot();
        snapshot.player.crouched = true;
        reopened = Game::restore(snapshot).unwrap();
        aim_at(&mut reopened, valve.0);
        let outcomes = reopened
            .step(
                Motion {
                    sneak: true,
                    ..Motion::default()
                },
                &[Action::Survival(SurvivalAction::Load(BAG_SIZE - 1))],
            )
            .outcomes;
        assert_eq!(outcomes, [Outcome::SurvivalMessage(expected)]);
    }
    advance(&mut reopened, 3800);
    let mode = reopened.survival().unwrap();
    assert_eq!(mode.fertilizer_ratio(clear_valve), 0);
    let (dose, maximum) = mode.fertilizer_dose(soil);
    // The first live pulse locked the 5% share, including across the later ratio change.
    assert_eq!(maximum, 400);
    assert_eq!(dose, 100);
    assert_eq!(mode.fertilizer_amount(vat), Some(1000));
    assert_eq!(mode.fertilizer_available(vat), Some(900));
    assert_eq!(mode.fertilizer_dose(clear_soil).0, 0);
    let moisture = |at| {
        reopened
            .world()
            .block(at)
            .and_then(engine_core::content::farmland_moisture)
    };
    assert_eq!(moisture(soil), moisture(clear_soil));
    assert!(moisture(soil).is_some_and(|level| level >= 6));
    for (field, allowed) in [(clear_soil, 2..=3), (soil, 2..=4)] {
        let crop = field.checked_offset([0, 1, 0]).unwrap();
        let wheat = count(&reopened, Item::Wheat);
        let seeds = count(&reopened, Item::Seeds);
        gather(&mut reopened, crop.0, RIPE_CROP, Item::Wheat, None);
        collect_ground(&mut reopened, crop.0, Item::Seeds, seeds);
        let grain = count(&reopened, Item::Wheat) - wheat;
        assert!(allowed.contains(&grain));
        assert_eq!(count(&reopened, Item::Seeds) - seeds, 2);
        assert_eq!(reopened.survival().unwrap().fertilizer_dose(field).0, 0);
        println!("Mature wheat at {:?}: {grain} grain, 2 seeds", field.0);
    }
    assert_eq!(
        reopened.survival().unwrap().fertilizer_amount(vat),
        Some(900)
    );
    assert_eq!(
        reopened.survival().unwrap().fertilizer_available(vat),
        Some(900)
    );
    println!("Same seed and soil moisture. Settled mother liquid in hundredths: 0 and {dose}");

    use engine_core::brickwork::BrickKind;
    let rules = engine_core::guide::entries(true, None);
    let craft = |game: &mut Game, item, uses| {
        let station = if item == Item::WoodenFlume {
            aim_at(game, advanced.0);
            CraftingStation::AdvancedTable(advanced)
        } else {
            CraftingStation::Player
        };
        let recipe = rules
            .iter()
            .filter(|entry| entry.gets(item) && entry.uses(uses))
            .find_map(|entry| entry.transfer_for(station))
            .unwrap_or_else(|| panic!("missing {item:?} recipe with {uses:?} at {station:?}"));
        let at_station = |action| SurvivalAction::Inventory { station, action };
        action(game, at_station(SlotAction::FillRecipe(recipe)), "");
        action(
            game,
            at_station(SlotAction::Quick(InventorySlot::Result)),
            "Workbench order started",
        );
        advance(game, 100);
        if matches!(station, CraftingStation::AdvancedTable(_)) {
            aim_at(game, advanced.0);
        }
        action(
            game,
            at_station(SlotAction::Quick(InventorySlot::Result)),
            "Workbench output taken",
        );
    };
    for (item, count) in [
        (Item::SievedClay, 6),
        (Item::SievedSand, 3),
        (Item::FiredBrick, 2),
        (Item::StoneHammer, 1),
    ] {
        reopened.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    assert_eq!(
        rules
            .iter()
            .filter(|rule| rule.gets(Item::BrickMud) && rule.uses(Item::CrushedCeramic))
            .count(),
        2
    );
    assert!(
        rules
            .iter()
            .all(|rule| !(rule.gets(Item::BrickMud) && rule.uses(Item::FiredBrick)))
    );
    craft(&mut reopened, Item::CrushedCeramic, Item::StoneHammer);
    assert_eq!(count(&reopened, Item::FiredBrick), 1);
    assert_eq!(count(&reopened, Item::CrushedCeramic), 1);
    let worn = reopened
        .survival()
        .unwrap()
        .crafting()
        .grid()
        .iter()
        .flatten()
        .find(|stack| stack.item == Item::StoneHammer)
        .unwrap();
    assert_eq!(
        worn.remaining_durability(),
        Item::StoneHammer
            .durability()
            .map(|durability| durability - 1)
    );

    for (label, kind, aggregate) in [
        ("普通砖泥", BrickKind::Common, Item::SievedSand),
        ("耐热砖泥", BrickKind::Refractory, Item::CrushedCeramic),
        ("铺地砖泥", BrickKind::Paving, Item::SievedSand),
    ] {
        let mut snapshot = reopened.snapshot();
        snapshot.player.crouched = true;
        reopened = Game::restore(snapshot).unwrap();
        aim_at(&mut reopened, mixer.0);
        action(&mut reopened, SurvivalAction::Load(BAG_SIZE - 1), label);

        aim_at(&mut reopened, mixer.0);
        let clay = slot(&reopened, Item::SievedClay);
        for _ in 0..2 {
            action(&mut reopened, SurvivalAction::Load(clay), "已投砖泥原料");
        }
        if kind == BrickKind::Refractory {
            let intact = slot(&reopened, Item::FiredBrick);
            action(
                &mut reopened,
                SurvivalAction::Load(intact),
                "此物品与当前搅拌工单不符",
            );
            assert_eq!(count(&reopened, Item::FiredBrick), 1);
        }
        let stock = slot(&reopened, aggregate);
        for _ in 0..if kind == BrickKind::Paving { 2 } else { 1 } {
            action(&mut reopened, SurvivalAction::Load(stock), "已投砖泥原料");
        }
        action(
            &mut reopened,
            SurvivalAction::Load(BAG_SIZE - 1),
            "已启动砖泥工单",
        );

        let stored_liquid = reopened.survival().unwrap().fertilizer_amount(vat).unwrap();
        if kind == BrickKind::Refractory {
            let mut store = WorldStore::open(&file.0).unwrap();
            store.save(&reopened).unwrap();
            reopened = store.load().unwrap().unwrap();
            assert!(reopened.survival().unwrap().mixer_status(mixer).unwrap().3);
        }
        advance(&mut reopened, 180);
        aim_at(&mut reopened, mixer.0);
        action(
            &mut reopened,
            SurvivalAction::Load(BAG_SIZE - 1),
            "已从搅拌机取砖泥",
        );
        let mode = reopened.survival().unwrap();
        assert!(mode.inventory().slots().iter().flatten().any(|stack| {
            stack.item == Item::BrickMud && stack.count == 4 && stack.brick_kind() == Some(kind)
        }));
        assert!(mode.fertilizer_amount(vat).unwrap() <= stored_liquid);
    }

    for (item, count) in [
        (Item::Quicklime, 1),
        (Item::WaterCup, 1),
        (Item::SievedSand, 2),
        (Item::FiredBrick, 2),
        (Item::CopperToolTip, 1),
        (Item::GrassCord, 1),
        (Item::Stick, 1),
        (Item::Lumber, 1),
    ] {
        reopened.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    craft(&mut reopened, Item::SlakedLime, Item::Quicklime);

    let mut snapshot = reopened.snapshot();
    snapshot.player.crouched = true;
    reopened = Game::restore(snapshot).unwrap();
    aim_at(&mut reopened, mixer.0);
    action(
        &mut reopened,
        SurvivalAction::Load(BAG_SIZE - 1),
        "石灰砂浆",
    );
    aim_at(&mut reopened, mixer.0);
    let lime = slot(&reopened, Item::SlakedLime);
    action(&mut reopened, SurvivalAction::Load(lime), "已投砂浆原料");
    let sand = slot(&reopened, Item::SievedSand);
    for _ in 0..2 {
        action(&mut reopened, SurvivalAction::Load(sand), "已投砂浆原料");
    }
    action(
        &mut reopened,
        SurvivalAction::Load(BAG_SIZE - 1),
        "已启动砂浆工单",
    );
    advance(&mut reopened, 180);
    aim_at(&mut reopened, mixer.0);
    action(
        &mut reopened,
        SurvivalAction::Load(BAG_SIZE - 1),
        "已从搅拌机取砂浆",
    );
    craft(&mut reopened, Item::MortaredBricks, Item::LimeMortar);
    let selected = slot(&reopened, Item::MortaredBricks);
    aim_at(&mut reopened, [12, 0, 13]);
    action(
        &mut reopened,
        SurvivalAction::Place(selected),
        "Block placed",
    );
    assert_eq!(
        reopened.world().block(at(12, 1, 13)),
        Some(engine_core::content::MORTARED_BRICKS)
    );

    craft(&mut reopened, Item::CopperChisel, Item::CopperToolTip);
    assert_eq!(
        reopened
            .step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item: Item::StrippedPoplarLog,
                    count: 1
                })]
            )
            .outcomes,
        [Outcome::Control(Ok(Item::StrippedPoplarLog.label()))]
    );
    craft(&mut reopened, Item::WoodenFlume, Item::CopperChisel);
    let progress = reopened.survival().unwrap().stone_age_progress().unwrap();
    assert_eq!(progress.first_mortared_wall, Some(at(12, 1, 13)));
    assert!(progress.first_copper_woodwork.is_some());
}
