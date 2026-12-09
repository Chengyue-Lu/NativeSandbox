use engine_core::{AIR, Action, BlockPosition, Game, Motion, Outcome, RELAY, content::WILD_GRASS};

#[test]
fn disabled_relay_keeps_its_block_and_freezes_both_execution_paths() {
    let mut game = Game::courtyard();
    let relay = game.aim().unwrap().block;
    assert_eq!(game.world().block(relay), Some(RELAY));
    game.step(Motion::default(), &[]);
    let elapsed = game.relay_count(relay);
    let step = game.step(
        Motion::default(),
        &[Action::ToggleRelay, Action::Interact, Action::Pulse],
    );
    assert_eq!(
        step.outcomes,
        [
            Outcome::RelayEnabled(false),
            Outcome::RelayDisabled,
            Outcome::RelayDisabled
        ]
    );
    assert_eq!(game.world().block(relay), Some(RELAY));
    for _ in 0..10 {
        game.step(Motion::default(), &[]);
    }
    assert_eq!(game.relay_count(relay), elapsed);
    let expected = game.snapshot();
    let mut resumed = Game::restore(game.snapshot()).unwrap();
    assert_eq!(resumed.snapshot(), expected);
    assert_eq!(
        resumed.step(Motion::default(), &[Action::Mine]).outcomes,
        [Outcome::Edited]
    );
    resumed.step(Motion::default(), &[Action::ToggleRelay]);
    assert_eq!(resumed.world().block(relay), Some(AIR));
    assert_eq!(resumed.relay_count(relay), None);
}

#[test]
fn held_movement_crosses_section_boundary_and_stops_at_unloaded_space() {
    let mut game = Game::courtyard();
    let start = BlockPosition(game.player().feet.map(|value| value.floor() as i32))
        .split()
        .0;
    let motion = Motion {
        right: 1.0,
        ..Motion::default()
    };
    for _ in 0..150 {
        game.step(motion, &[]);
    }
    let finish = BlockPosition(game.player().feet.map(|value| value.floor() as i32))
        .split()
        .0;
    assert_ne!(start, finish);
    assert!(game.player().feet[0] > 15.6 && game.player().feet[0] < 15.73);
    assert!((game.player().feet[1] - 1.0).abs() < 0.001);
}

#[test]
fn jump_steps_onto_one_block_and_does_not_clip_through_two() {
    for height in [1, 2] {
        let mut fixture = Game::courtyard().snapshot();
        fixture.player.feet = [-0.5, 1.0, 8.5];
        for y in 1..=height {
            let (section, index) = BlockPosition([0, y, 8]).split();
            fixture.sections.get_mut(&section).unwrap()[index.offset()] = 2;
        }
        let mut game = Game::restore(fixture).unwrap();
        for tick in 0..20 {
            game.step(
                Motion {
                    right: 1.0,
                    jump: tick == 0,
                    ..Motion::default()
                },
                &[],
            );
            if game.player().feet[0] >= 0.4 {
                break;
            }
        }
        for _ in 0..20 {
            game.step(Motion::default(), &[]);
        }
        if height == 1 {
            assert!((0.4..0.7).contains(&game.player().feet[0]));
            assert!((game.player().feet[1] - 2.0).abs() < 0.001);
        } else {
            assert!((game.player().feet[0] + 0.28).abs() < 0.001);
            assert!((game.player().feet[1] - 1.0).abs() < 0.001);
        }
    }
}

#[test]
fn placement_uses_hit_face_and_world_round_trips_player_pose() {
    let mut game = Game::courtyard();
    let target = game.aim().unwrap().block;
    let report = game.step(Motion::default(), &[Action::Place(3)]);
    assert_eq!(report.outcomes, [Outcome::Edited]);
    assert_eq!(
        game.world()
            .block(target.checked_offset([0, 0, 1]).unwrap()),
        Some(3)
    );
    game.step(
        Motion {
            right: 1.0,
            look: [0.2, -0.3],
            jump: true,
            ..Motion::default()
        },
        &[],
    );
    assert_eq!(
        Game::restore(game.snapshot()).unwrap().snapshot(),
        game.snapshot()
    );
}

#[test]
fn geometry_matches_selected_1122_reference_samples() {
    // Expected values were observed from the original 1.12.2 server JAR.
    let point = [-0.01_f32, 15.99, 16.0].map(|value| value.floor() as i32);
    assert_eq!(point, [-1, 15, 16]);
    let (section, index) = BlockPosition(point).split();
    assert_eq!(section.coordinates(), [-1, 0, 1]);
    assert_eq!(index.coordinates(), [15, 15, 0]);

    let mut fixture = Game::courtyard().snapshot();
    fixture.player.feet = [3.7, 1.0, 3.5];
    let mut game = Game::restore(fixture).unwrap();
    for _ in 0..12 {
        game.step(
            Motion {
                right: 1.0,
                ..Motion::default()
            },
            &[],
        );
    }
    assert!((game.player().feet[0] - 4.72).abs() < 0.001);
    assert_eq!(Game::courtyard().aim().unwrap().face, [0, 0, 1]);
}

#[test]
fn grass_is_targetable_without_changing_the_walking_route() {
    let mut fixture = Game::runtime_lab().snapshot();
    fixture.player.feet = [4.5, 1.0, 12.5];
    fixture.player.yaw = std::f32::consts::FRAC_PI_2;
    fixture.player.pitch = -0.32;
    let at = BlockPosition([7, 1, 12]);
    let (page, cell) = at.split();
    let mut plain = Game::restore(fixture).unwrap();
    let mut fixture = plain.snapshot();
    fixture.sections.get_mut(&page).unwrap()[cell.offset()] = WILD_GRASS;
    let mut planted = Game::restore(fixture).unwrap();
    assert_eq!(planted.aim().unwrap().block, at);
    assert_ne!(plain.aim().unwrap().block, at);
    let mut high_ray = planted.snapshot();
    high_ray.player.pitch = -0.20;
    assert!(
        Game::restore(high_ray)
            .unwrap()
            .aim()
            .is_none_or(|hit| hit.block != at)
    );
    let walk = Motion {
        forward: 1.0,
        ..Motion::default()
    };
    for _ in 0..21 {
        planted.step(walk, &[]);
        plain.step(walk, &[]);
        assert_eq!(planted.player().feet, plain.player().feet);
    }
    assert!(planted.player().feet[0] > 8.5);
}
