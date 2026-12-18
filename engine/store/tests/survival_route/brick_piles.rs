use super::*;
use engine_core::{
    brickwork::{BrickKind, BrickPile},
    content::{DIRT, Stack},
};

const AT: BlockPosition = BlockPosition([7, 1, 7]);

fn fixture() -> Game {
    let mut scene = Game::stone_age_world(1122).snapshot();
    scene.stream = None;
    let mut blocks = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            for y in [0, 6] {
                blocks[BlockPosition([x, y, z]).split().1.offset()] = DIRT;
            }
        }
    }
    scene.sections.insert(AT.split().0, blocks);
    scene.player.feet = [7.5, 1.0, 10.0];
    scene.player.yaw = 0.;
    scene.player.pitch = -0.55;
    let mut game = Game::restore(scene).unwrap();
    for (item, count) in [(Item::WetBrick, 7), (Item::CeramicJar, 1), (Item::Wheat, 5)] {
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count,
            })],
        );
    }
    game
}

fn aim(game: &mut Game, at: BlockPosition, top: f32, sneak: bool) {
    let [x, y, z] = at.0.map(|v| v as f32);
    let mut scene = game.snapshot();
    scene.player.feet = [x + 0.5, 1., z + 3.0];
    scene.player.yaw = 0.;
    scene.player.crouched = sneak;
    scene.player.pitch = (y + top - scene.player.eye()[1]).atan2(2.5);
    *game = Game::restore(scene).unwrap();
    assert_eq!(game.aim().unwrap().block, at);
}

fn pile(game: &Game) -> BrickPile {
    BrickPile::decode(game.world().block(AT).unwrap()).unwrap()
}

fn save_frame(game: &Game, name: &str) {
    if let Some(dir) = std::env::var_os("CERAMICS_ACCEPTANCE_DIR") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        WorldStore::open(&dir.join(format!("{name}.sqlite3")))
            .unwrap()
            .save(game)
            .unwrap();
    }
}

fn lay(game: &mut Game, slot: usize, bulk: bool) {
    if game.world().block(AT) == Some(AIR) {
        aim(game, BlockPosition([7, 0, 7]), 1., bulk)
    } else {
        aim(game, AT, 0.12, bulk)
    }
    let report = game.step(
        Motion {
            sneak: bulk,
            ..Default::default()
        },
        &[Action::Survival(SurvivalAction::Place(slot))],
    );
    assert_eq!(report.outcomes, [Outcome::SurvivalMessage("Block placed")]);
}

#[test]
fn jar_and_sheltered_bricks_are_independent() {
    let mut game = fixture();
    aim(&mut game, BlockPosition([5, 0, 7]), 1., false);
    let jar = slot(&game, Item::CeramicJar);
    action(&mut game, SurvivalAction::Place(jar), "Block placed");
    let spot = BlockPosition([5, 1, 7]);
    aim(&mut game, spot, 0.3, false);
    save_frame(&game, "jar");
    let opened = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::OpenChest(spot))],
    );
    assert_eq!(opened.outcomes, [Outcome::ChestOpened(spot)]);
    assert!(
        !opened
            .sounds
            .iter()
            .any(|s| matches!(s.cue, engine_core::SoundCue::Chest { .. }))
    );
    let station = CraftingStation::CeramicJar(spot);
    assert_eq!(station.storage_slots(), 9);
    let wheat = slot(&game, Item::Wheat);
    action(
        &mut game,
        SurvivalAction::Inventory {
            station,
            action: SlotAction::Quick(InventorySlot::Bag(wheat)),
        },
        "",
    );
    let closed = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::CloseChest(spot))],
    );
    assert_eq!(closed.outcomes, [Outcome::SurvivalMessage("")]);
    assert!(
        !closed
            .sounds
            .iter()
            .any(|s| matches!(s.cue, engine_core::SoundCue::Chest { .. }))
    );
    let wet = slot(&game, Item::WetBrick);
    lay(&mut game, wet, false);
    advance(&mut game, 20 * 100);
    lay(&mut game, wet, true);
    assert_eq!((pile(&game).wet, count(&game, Item::WetBrick)), (4, 3));
    action(&mut game, SurvivalAction::Place(wet), "每格最多四块砖坯");
    assert_eq!(count(&game, Item::WetBrick), 3);
    advance(&mut game, 20 * 82);
    assert_eq!((pile(&game).dry, pile(&game).wet), (1, 3));
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    assert_eq!(
        game.survival().unwrap().output_bin(spot).unwrap().slots()[0]
            .unwrap()
            .count,
        5
    );
    aim(&mut game, AT, 0.35, false);
    save_frame(&game, "mixed");
    action(
        &mut game,
        SurvivalAction::Load(BAG_SIZE - 1),
        "已取走一块砖干坯",
    );
    assert_eq!(count(&game, Item::DryBrick), 1);
    assert_eq!(pile(&game).wet, 3);
    aim(&mut game, AT, 0.22, false);
    action(
        &mut game,
        SurvivalAction::Load(BAG_SIZE - 1),
        "已取走一块砖湿坯",
    );
    let (i, rest) = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .enumerate()
        .find_map(|(i, v)| {
            v.filter(|s| s.item == Item::WetBrick && s.drying_ticks() > 0)
                .map(|s| (i, s))
        })
        .unwrap();
    assert!((1600..1800).contains(&rest.drying_ticks()));
    lay(&mut game, i, false);
    advance(&mut game, 20 * 100);
    assert_eq!((pile(&game).dry, pile(&game).wet), (3, 0));
    aim(&mut game, AT, 0.20, false);
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Mine(BAG_SIZE - 1))],
    );
    advance(&mut game, 4);
    assert_eq!(game.world().block(AT), Some(AIR));
    assert_eq!(
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .filter(|d| d.stack.item == Item::DryBrick)
            .map(|d| d.stack.count)
            .sum::<u16>(),
        3
    );
}

#[test]
fn removing_brick_support_returns_each_wet_blank_with_its_own_progress() {
    let mut game = fixture();
    let wet = slot(&game, Item::WetBrick);
    lay(&mut game, wet, false);
    advance(&mut game, 400);
    lay(&mut game, wet, true);
    aim(&mut game, BlockPosition([7, 0, 7]), 0.65, false);
    game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Mine(BAG_SIZE - 1))],
    );
    advance(&mut game, 4);
    assert_eq!(game.world().block(AT), Some(AIR));
    let mut clocks = vec![];
    for drop in game
        .survival()
        .unwrap()
        .drops()
        .iter()
        .filter(|d| d.stack.item == Item::WetBrick)
    {
        clocks.extend(std::iter::repeat_n(
            drop.stack.drying_ticks(),
            drop.stack.count as usize,
        ));
    }
    clocks.sort();
    assert_eq!(clocks.len(), 4);
    assert_eq!(clocks[3] - clocks[0], 400);
    assert!(game.survival().unwrap().drying_ware_progress(AT).is_none());
}

#[test]
fn molded_bricks_keep_their_grade_after_ground_storage() {
    for kind in [BrickKind::Common, BrickKind::Refractory, BrickKind::Paving] {
        let mut scene = fixture().snapshot();
        let mut mode = serde_json::to_value(scene.survival.as_ref().unwrap()).unwrap();
        mode["inventory"]["slots"][0] = serde_json::json!(Stack::dry_bricks(kind, 4));
        scene.survival = Some(serde_json::from_value(mode).unwrap());
        let mut game = Game::restore(scene).unwrap();
        lay(&mut game, 0, true);
        assert_eq!((pile(&game).kind, pile(&game).dry), (Some(kind), 4));
        for n in (0..4).rev() {
            aim(&mut game, AT, 0.11, false);
            action(
                &mut game,
                SurvivalAction::Load(BAG_SIZE - 1),
                "已取走一块砖干坯",
            );
            assert!(
                game.survival()
                    .unwrap()
                    .inventory()
                    .slots()
                    .iter()
                    .flatten()
                    .any(|s| s.brick_kind() == Some(kind) && s.count == 4 - n)
            );
        }
        assert_eq!(game.world().block(AT), Some(AIR));
    }
}
