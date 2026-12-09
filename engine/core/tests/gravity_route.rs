use engine_core::{
    AIR, Action, BlockPosition, Game, GameSnapshot, Motion, Outcome, SurvivalAction,
    content::{DIRT, SAND, STONE},
};

#[test]
fn support_removal_schedules_sand_across_a_vertical_boundary_and_snapshot() {
    let support = BlockPosition([-1, 15, 7]);
    let source = BlockPosition([-1, 16, 7]);
    let landing = BlockPosition([-1, 14, 7]);
    let mut fixture = Game::streaming_world(1122).snapshot();
    fixture.player.feet = [-0.5, 14.0, 11.5];
    fixture.player.pitch = 0.0;
    fixture.player.yaw = 0.0;
    let put = |snapshot: &mut GameSnapshot, position: BlockPosition, state| {
        let (section, index) = position.split();
        snapshot.sections.get_mut(&section).unwrap()[index.offset()] = state;
    };
    put(&mut fixture, support, DIRT);
    put(&mut fixture, source, SAND);
    put(&mut fixture, BlockPosition([-1, 13, 7]), STONE);
    put(&mut fixture, landing, AIR);
    let mut game = Game::restore(fixture).unwrap();
    let report = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Mine(0))],
    );
    assert_eq!(
        report.outcomes,
        [Outcome::SurvivalMessage(
            "Block mined - move close to pick up"
        )]
    );
    assert_eq!(game.world().block(support), Some(AIR));
    assert_eq!(game.world().block(source), Some(SAND));

    game.step(Motion::default(), &[]);
    assert_eq!(game.world().block(source), Some(SAND));
    let restored = game.snapshot();
    let mut reopened = Game::restore(restored).unwrap();
    let falling = game.step(Motion::default(), &[]);
    reopened.step(Motion::default(), &[]);
    assert!(falling.changed_sections.contains(&source.split().0));
    assert!(falling.changed_sections.contains(&support.split().0));
    assert_eq!(game.snapshot(), reopened.snapshot());
    assert_eq!(game.world().block(source), Some(AIR));
    assert_eq!(game.world().block(support), Some(SAND));

    for _ in 0..4 {
        game.step(Motion::default(), &[]);
        reopened.step(Motion::default(), &[]);
    }
    assert_eq!(game.snapshot(), reopened.snapshot());
    assert_eq!(game.world().block(support), Some(AIR));
    assert_eq!(game.world().block(landing), Some(SAND));
}
