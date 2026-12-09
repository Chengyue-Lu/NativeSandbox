use engine_core::{
    Action, BlockPosition, BlockSample, ControlAction, Game, Motion, Outcome, SectionPosition,
    SmelterModule, content::MODULE_SMELTER,
};

#[test]
fn streams_same_seed_by_coordinates_with_a_budget() {
    let mut game = Game::streaming_world(1122);
    let mut reference = Game::streaming_world(1122);
    assert!(game.is_streaming());
    assert_eq!(game.world().section_positions().count(), 18);
    let next_ring = BlockPosition([-47, 0, -31]);
    assert_eq!(game.world().sample(next_ring), BlockSample::Unresident);
    assert_eq!(
        game.world().sample(BlockPosition([2048, 0, 0])),
        BlockSample::Outside
    );
    for _ in 0..20 {
        let step = game.step(Motion::default(), &[]);
        let other = reference.step(Motion::default(), &[]);
        assert!(step.added_sections.len() <= 2);
        assert_eq!(step.added_sections, other.added_sections);
        assert!(step.removed_sections.is_empty());
    }
    assert!(matches!(
        game.world().sample(next_ring),
        BlockSample::Resident(_)
    ));
    assert_eq!(game.world().section_positions().count(), 50);
    assert_eq!(game.snapshot(), reference.snapshot());
    assert_eq!(
        Game::restore(game.snapshot()).unwrap().snapshot(),
        game.snapshot()
    );
    assert!(!Game::survival_world(1122).is_streaming());
}

#[test]
fn distant_preview_is_deterministic_and_does_not_make_a_section_simulate() {
    use engine_core::{SectionIndex, SectionStorage};
    let game = Game::streaming_world(1122);
    let before = game.snapshot();
    let distant = SectionPosition::new([32, 0, 0]).unwrap();
    let preview = game.terrain_preview().unwrap();
    let a = preview.section(distant).unwrap();
    let b = preview.section(distant).unwrap();
    assert!(SectionIndex::all().all(|index| a.get(index) == b.get(index)));
    assert_eq!(
        game.world().sample(distant.origin()),
        BlockSample::Unresident
    );
    assert_eq!(game.snapshot(), before);
}

#[test]
fn crossing_into_new_region_evicts_pristine_sections_and_keeps_machine_state() {
    let mut game = Game::streaming_world(1122);
    let pristine = SectionPosition::new([-2, 0, -1]).unwrap();
    let expected: Vec<_> = game.world().section_states(pristine).unwrap().collect();
    let machine = BlockPosition([-30, 14, 1]);
    let definition = SmelterModule {
        revision: 1,
        state_schema: 1,
        cycle_ticks: 100,
    };
    let applied = game.step(
        Motion::default(),
        &[
            Action::Control(ControlAction::SetSmelterModule(Some(definition))),
            Action::Control(ControlAction::DeployModuleSmelter(machine)),
        ],
    );
    assert!(matches!(
        applied.outcomes.as_slice(),
        [Outcome::Control(Ok(_)), Outcome::Control(Ok(_))]
    ));
    for _ in 0..20 {
        game.step(Motion::default(), &[]);
    }

    let mut near_edge = game.snapshot();
    near_edge.player.feet = [31.6, 14.0, 7.5];
    let mut game = Game::restore(near_edge).unwrap();
    let mut removals = Vec::new();
    for _ in 0..8 {
        let step = game.step(
            Motion {
                right: 1.0,
                ..Motion::default()
            },
            &[],
        );
        removals.extend(step.removed_sections);
    }
    assert!(game.player().feet[0] > 32.0);
    assert!(removals.contains(&pristine));
    assert!(!removals.contains(&machine.split().0));
    assert_eq!(
        game.world().sample(pristine.origin()),
        BlockSample::Unresident
    );
    assert_eq!(game.world().block(machine), Some(MODULE_SMELTER));
    assert!(game.survival().unwrap().furnace(machine).is_some());

    let mut walking_back = game.snapshot();
    walking_back.player.feet = [-0.5, 14.0, 7.5];
    walking_back.player.vertical_speed = 0.0;
    let mut game = Game::restore(walking_back).unwrap();
    let mut additions = Vec::new();
    for _ in 0..20 {
        additions.extend(game.step(Motion::default(), &[]).added_sections);
    }
    assert!(additions.contains(&pristine));
    assert!(game.world().section_states(pristine).unwrap().eq(expected));
    assert_eq!(game.world().block(machine), Some(MODULE_SMELTER));
}
