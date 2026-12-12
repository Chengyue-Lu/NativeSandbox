use super::*;
use engine_core::content::{
    ADVANCED_WORKBENCH, DIRT, WORKSHOP_SHELTER_LAST, WORKSHOP_SHELTER_POST, WORKSHOP_SHELTER_ROOF,
};

#[test]
fn an_independent_workshop_shelter_places_as_one_body_and_stays_passable() {
    let at = |x, y, z| BlockPosition([x, y, z]);
    let bench = at(3, 1, 3);
    let base = at(8, 0, 7);
    let corner = at(6, 1, 7);
    let top = at(8, 4, 8);
    let mut scene = Game::stone_age_world(1122).snapshot();
    scene.stream = None;
    scene.player.feet = [3.5, 1.0, 5.0];
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            blocks[at(x, 0, z).split().1.offset()] = DIRT;
        }
    }
    blocks[bench.split().1.offset()] = ADVANCED_WORKBENCH;
    blocks[top.split().1.offset()] = STONE;
    scene.sections.insert(bench.split().0, blocks);
    let mut game = Game::restore(scene).unwrap();
    for (item, count) in [
        (Item::Lumber, 2),
        (Item::LongStraw, 3),
        (Item::GrassCord, 2),
        (Item::StrippedLog, 2),
        (Item::StoneAxe, 1),
    ] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }

    let book = engine_core::guide::entries(true, None);
    let station = CraftingStation::AdvancedTable(bench);
    let recipe = book
        .iter()
        .filter(|entry| entry.gets(Item::WorkshopShelter))
        .find_map(|entry| entry.transfer_for(station))
        .unwrap();
    let craft = |action| SurvivalAction::Inventory { station, action };
    aim_at(&mut game, bench.0);
    action(&mut game, craft(SlotAction::FillRecipe(recipe)), "");
    action(
        &mut game,
        craft(SlotAction::Quick(InventorySlot::Result)),
        "Workbench order started",
    );
    advance(&mut game, 130);
    aim_at(&mut game, bench.0);
    action(
        &mut game,
        craft(SlotAction::Quick(InventorySlot::Result)),
        "Workbench output taken",
    );

    assert_eq!(count(&game, Item::LongStraw), 0);
    assert_eq!(count(&game, Item::Lumber), 0);
    let place_stance = |game: &mut Game| {
        let mut scene = game.snapshot();
        scene.player.feet = [8.5, 2.5, 7.5];
        scene.player.yaw = std::f32::consts::PI;
        scene.player.pitch = -1.5;
        scene.player.vertical_speed = 0.0;
        *game = Game::restore(scene).unwrap();
        assert_eq!(game.aim().unwrap().block, base);
        assert_eq!(game.aim().unwrap().face, [0, 1, 0]);
    };
    let selected = slot(&game, Item::WorkshopShelter);
    // The blocked canopy intersects the vertical approach at x=8, z=8 only.
    place_stance(&mut game);
    action(
        &mut game,
        SurvivalAction::Place(selected),
        "木棚柱或顶盖的位置被占用",
    );
    assert_eq!(count(&game, Item::WorkshopShelter), 1);
    assert_eq!(game.world().block(corner), Some(AIR));

    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::EditTerrain(
            TerrainEdit::Set(BlockEdit {
                position: top,
                state: AIR,
            }),
        ))],
    );
    place_stance(&mut game);
    action(&mut game, SurvivalAction::Place(selected), "Block placed");
    assert_eq!(count(&game, Item::WorkshopShelter), 0);
    assert_eq!(game.world().block(corner), Some(WORKSHOP_SHELTER_POST));
    assert!(
        game.world()
            .block(top)
            .is_some_and(|state| state >= WORKSHOP_SHELTER_ROOF)
    );
    let expected_cells = || {
        let corners = [[0, 0], [5, 0], [0, 5], [5, 5]];
        let posts = (0..3).flat_map(move |y| {
            corners.into_iter().enumerate().map(move |(index, [x, z])| {
                (
                    [x, y, z],
                    WORKSHOP_SHELTER_POST + (4 * y) as u32 + index as u32,
                )
            })
        });
        let roof = (0..6).flat_map(|z| {
            (0..6).map(move |x| ([x, 3, z], WORKSHOP_SHELTER_ROOF + (6 * z + x) as u32))
        });
        posts.chain(roof)
    };
    assert_eq!(expected_cells().count(), 48);
    for (offset, state) in expected_cells() {
        assert_eq!(
            game.world().block(corner.checked_offset(offset).unwrap()),
            Some(state)
        );
    }
    for y in 1..4 {
        assert_eq!(game.world().block(at(8, y, 8)), Some(AIR));
    }
    assert!(engine_core::shelter::roof_beam(
        game.world().block(top).unwrap()
    ));
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_workshop_shelter,
        Some(corner)
    );

    let lamp = top.checked_offset([0, -1, 0]).unwrap();
    let stove = at(9, 1, 9);
    for item in [
        Item::ClayOilLamp,
        Item::StoneStove,
        Item::CeramicPot,
        Item::RawAnimalFat,
        Item::Log,
        Item::Bark,
        Item::FireDrill,
        Item::Cup,
    ] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count: 1,
            })],
        );
    }
    let mut scene = game.snapshot();
    scene.player.feet = [9.5, 2.35, 9.5];
    scene.player.yaw = 0.0;
    scene.player.pitch = -1.55;
    scene.player.vertical_speed = 0.0;
    game = Game::restore(scene).unwrap();
    assert_eq!(game.aim().unwrap().block, at(9, 0, 9));
    let held = slot(&game, Item::StoneStove);
    action(&mut game, SurvivalAction::Place(held), "Block placed");
    aim_at(&mut game, stove.0);
    let use_station = |game: &mut Game, station: BlockPosition, item, expected| {
        aim_at(game, station.0);
        let held = slot(game, item);
        action(game, SurvivalAction::Load(held), expected);
    };
    use_station(&mut game, stove, Item::CeramicPot, "Cooking pot mounted");
    use_station(&mut game, stove, Item::RawAnimalFat, "动物脂肪已放进陶锅");
    use_station(&mut game, stove, Item::Cup, "The vessel is empty");
    use_station(&mut game, stove, Item::Log, "Campfire fuel added");
    use_station(&mut game, stove, Item::Bark, "Campfire tinder added");
    use_station(&mut game, stove, Item::FireDrill, "Campfire lit");
    advance(&mut game, 620);
    aim_at(&mut game, stove.0);
    use_station(&mut game, stove, Item::Cup, "已用木杯取出动物油");
    assert_eq!(count(&game, Item::RenderedAnimalOil), 1);

    let mut scene = game.snapshot();
    scene.player.feet = [8.5, 1.0, 8.5];
    scene.player.yaw = 0.0;
    scene.player.pitch = 1.55;
    scene.player.vertical_speed = 0.0;
    game = Game::restore(scene).unwrap();
    assert_eq!(game.aim().unwrap().block, top);
    assert_eq!(game.aim().unwrap().face, [0, -1, 0]);
    let held = slot(&game, Item::ClayOilLamp);
    action(&mut game, SurvivalAction::Place(held), "Block placed");
    assert!(
        engine_core::lamp::LampState::for_block(game.world().block(lamp).unwrap())
            .unwrap()
            .hanging
    );
    aim_at(&mut game, lamp.0);
    use_station(
        &mut game,
        lamp,
        Item::RenderedAnimalOil,
        "已加灯油并返还木杯",
    );
    assert_eq!(game.survival().unwrap().oil_lamp_seconds(lamp), Some(300));
    assert_eq!(count(&game, Item::Cup), 1);
    use_station(&mut game, lamp, Item::FireDrill, "陶油灯已点燃");
    let lit = game.world().block(lamp).unwrap();
    assert_eq!(engine_core::lighting::emission(lit, false), 10);
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_rendered_animal_oil,
        Some(stove)
    );
    assert_eq!(
        game.survival()
            .unwrap()
            .stone_age_progress()
            .unwrap()
            .first_lit_oil_lamp,
        Some(lamp)
    );

    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut reopened = store.load().unwrap().unwrap();
    assert_eq!(reopened.world().block(lamp), Some(lit));
    let oil = reopened.survival().unwrap().oil_lamp_seconds(lamp).unwrap();
    advance(&mut reopened, 21);
    assert!(reopened.survival().unwrap().oil_lamp_seconds(lamp).unwrap() < oil);
    aim_at(&mut reopened, corner.0);
    action(
        &mut reopened,
        SurvivalAction::Load(BAG_SIZE - 1),
        "可用斧头拆下高作业棚",
    );
    let axe = slot(&reopened, Item::StoneAxe);
    action(
        &mut reopened,
        SurvivalAction::MineTarget {
            slot: axe,
            position: corner,
            state: WORKSHOP_SHELTER_POST,
        },
        "木棚已拆成一件掉落物",
    );
    assert_eq!(
        reopened
            .survival()
            .unwrap()
            .drops()
            .iter()
            .filter(|drop| drop.stack.item == Item::WorkshopShelter)
            .count(),
        1
    );
    assert!(expected_cells().all(|(offset, _)| {
        reopened
            .world()
            .block(corner.checked_offset(offset).unwrap())
            == Some(AIR)
    }));
    advance(&mut reopened, 20);
    assert_eq!(reopened.world().block(lamp), Some(AIR));
    assert!(reopened.survival().unwrap().drops().iter().any(|drop| {
        drop.stack.item == Item::ClayOilLamp
            && drop.stack.details().any(|detail| matches!(
                detail,
                engine_core::content::ItemDetail::Quantity { current, .. } if current > 0 && current < 300
            ))
    }));
    assert_eq!(WORKSHOP_SHELTER_LAST - WORKSHOP_SHELTER_POST + 1, 48);
}
