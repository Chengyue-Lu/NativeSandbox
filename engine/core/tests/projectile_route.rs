use engine_core::{
    AIR, Action, BlockPosition, Game, Motion, Outcome, SECTION_BLOCKS, SECTION_EDGE, SectionIndex,
    SurvivalAction,
    content::{Item, PLANKS, STONE},
};

#[test]
fn thrown_stone_falls_outside_the_wall_and_survives_snapshot_replay() {
    let target = BlockPosition([0, 2, 7]);
    let mut fixture = Game::runtime_lab().snapshot();
    fixture.player.feet = [-2.5, 1.0, 7.5];
    fixture.player.yaw = std::f32::consts::FRAC_PI_2;
    fixture.player.pitch = -0.15;
    let mut left = vec![AIR; SECTION_BLOCKS];
    for index in SectionIndex::all().filter(|index| index.coordinates()[1] == 0) {
        left[index.offset()] = STONE;
    }
    fixture
        .sections
        .insert(BlockPosition([-SECTION_EDGE, 0, 0]).split().0, left);
    let (section, index) = target.split();
    fixture.sections.get_mut(&section).unwrap()[index.offset()] = PLANKS;
    let mut game = Game::restore(fixture).unwrap();
    let inventory = game.survival().unwrap().inventory();
    let initial_stones = inventory.count(Item::Stone);
    let slot = inventory
        .slots()
        .iter()
        .position(|slot| slot.is_some_and(|item| item.item == Item::Stone))
        .unwrap();
    let denied = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::ThrowStone(usize::MAX))],
    );
    assert_eq!(
        denied.outcomes,
        [Outcome::SurvivalMessage("Select a stone to throw")]
    );
    assert!(game.survival().unwrap().projectiles().is_empty());
    let report = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::ThrowStone(slot))],
    );
    assert_eq!(report.outcomes, [Outcome::SurvivalMessage("Stone thrown")]);
    let flight = game.survival().unwrap().projectiles();
    assert_eq!(flight.len(), 1);
    assert!(flight[0].position()[0] < 0.0);
    let before_contact = flight[0].position();
    assert!((flight[0].drawn_position(0.0)[0] + 2.5).abs() < 0.001);
    assert_ne!(flight[0].drawn_position(0.5), before_contact);
    assert_eq!(flight[0].lodged_in(), None);
    assert_eq!(
        game.survival().unwrap().inventory().count(Item::Stone),
        initial_stones - 1
    );
    let mut resumed = Game::restore(game.snapshot()).unwrap();

    game.step(Motion::default(), &[]);
    resumed.step(Motion::default(), &[]);
    assert_eq!(game.snapshot(), resumed.snapshot());
    let survival = resumed.survival().unwrap();
    assert!(survival.projectiles().is_empty());
    let dropped = &survival.drops()[0];
    assert_eq!(dropped.position, BlockPosition([-1, 2, 7]));
    assert_eq!(dropped.landing_from(), Some(before_contact));
    assert!(dropped.center()[0] < -0.13);
    assert_eq!(resumed.world().block(target), Some(PLANKS));

    let mut saved_hit = resumed.snapshot();
    saved_hit.player.feet = [-0.32, 1.0, 7.5];
    let mut recovered = Game::restore(saved_hit).unwrap();
    for _ in 0..10 {
        recovered.step(Motion::default(), &[]);
    }
    assert!(recovered.survival().unwrap().projectiles().is_empty());
    assert_eq!(
        recovered.survival().unwrap().inventory().count(Item::Stone),
        initial_stones
    );
}

#[test]
fn dropping_upward_traces_an_arc_then_becomes_a_normal_drop() {
    let mut snapshot = Game::runtime_lab().snapshot();
    snapshot.player.feet = [5.5, 1.0, 11.5];
    snapshot.player.yaw = std::f32::consts::FRAC_PI_2;
    snapshot.player.pitch = 0.48;
    let mut game = Game::restore(snapshot).unwrap();
    let inventory = game.survival().unwrap().inventory();
    let count = inventory.count(Item::Stone);
    let index = inventory
        .slots()
        .iter()
        .position(|item| item.is_some_and(|item| item.item == Item::Stone))
        .unwrap();
    let result = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Drop(index))],
    );
    assert_eq!(result.outcomes, [Outcome::SurvivalMessage("Item dropped")]);
    let mut game = Game::restore(game.snapshot()).unwrap();
    let flight = game.survival().unwrap().drops()[0];
    let first = flight.center();
    let mut previous = first;
    let mut previous_phase = flight.animation_phase();
    let mut peak = first[1];
    for _ in 0..50 {
        game.step(Motion::default(), &[]);
        let drop = game.survival().unwrap().drops()[0];
        peak = peak.max(drop.center()[1]);
        assert!((drop.animation_phase() - previous_phase - 0.1).abs() < 0.0001);
        if let Some(start) = drop.flying_center(0.0) {
            assert_eq!(start, previous);
            assert_eq!(drop.flying_center(1.0), Some(drop.center()));
        } else {
            assert_eq!(drop.landing_from(), Some(previous));
            assert!(peak > first[1] + 0.5);
            assert!(drop.center()[0] > first[0] + 3.0);
            assert_eq!(drop.position.0[1], 1);
            assert_eq!(drop.stack.count, 1);
            assert_eq!(
                game.survival().unwrap().inventory().count(Item::Stone),
                count - 1
            );
            return;
        }
        previous = drop.center();
        previous_phase = drop.animation_phase();
    }
    panic!("the thrown item did not settle");
}

#[test]
fn dropping_a_whole_stack_keeps_its_count_through_reload() {
    let mut game = Game::runtime_lab();
    let (slot, stack) = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .enumerate()
        .find_map(|(slot, entry)| entry.filter(|item| item.count > 1).map(|item| (slot, item)))
        .unwrap();
    let result = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::DropStack(slot))],
    );
    assert_eq!(result.outcomes, [Outcome::SurvivalMessage("Item dropped")]);
    let game = Game::restore(game.snapshot()).unwrap();
    let mode = game.survival().unwrap();
    assert!(mode.inventory().slots()[slot].is_none());
    assert_eq!(mode.drops().len(), 1);
    assert_eq!(mode.drops()[0].stack, stack);
}
