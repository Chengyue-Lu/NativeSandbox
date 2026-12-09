use engine_core::{
    AIR, Action, BlockPosition, DamageKind, Game, Motion, Outcome, SECTION_BLOCKS, SectionPosition,
    SurvivalAction,
    content::{Item, SHALLOW_FLOW_MAX, SPRING, STONE},
};

#[test]
fn lethal_fall_drops_inventory_once_and_reopens_before_safe_respawn() {
    let mut fixture = Game::runtime_lab().snapshot();
    let spawn = fixture.player.feet;
    fixture.sections.insert(
        SectionPosition::new([0, 1, 0]).unwrap(),
        vec![AIR; SECTION_BLOCKS],
    );
    fixture.player.feet = [3.5, 30.0, 8.5];
    let initial_stones = fixture
        .survival
        .as_ref()
        .unwrap()
        .inventory()
        .count(Item::Stone);
    let mut game = Game::restore(fixture).unwrap();
    let mut effects = Vec::new();
    for _ in 0..80 {
        effects.extend(game.step(Motion::default(), &[]).damage);
        if game.survival().unwrap().health() == 0.0 {
            break;
        }
    }
    let mode = game.survival().unwrap();
    assert_eq!(effects, [DamageKind::Fall { large: true }]);
    assert_eq!(mode.health(), 0.0);
    assert_eq!(mode.inventory().count(Item::Stone), 0);
    assert_eq!(
        mode.drops()
            .iter()
            .filter(|drop| drop.stack.item == Item::Stone)
            .map(|drop| drop.stack.count)
            .sum::<u16>(),
        initial_stones
    );
    let first_furnace = game.aim().map(|hit| hit.block);
    let death = game.player().feet;
    let death_snapshot = game.snapshot();
    let mut reopened = Game::restore(death_snapshot).unwrap();
    let station = engine_core::BlockPosition([5, 1, 5]);
    let before = reopened
        .survival()
        .unwrap()
        .furnace(station)
        .unwrap()
        .progress;
    let no_action = reopened.step(
        Motion {
            forward: 1.0,
            jump: true,
            ..Motion::default()
        },
        &[Action::Survival(SurvivalAction::Mine(0))],
    );
    assert_eq!(
        no_action.outcomes,
        [Outcome::SurvivalMessage("Respawn before acting")]
    );
    assert_eq!(reopened.player().feet, death);
    assert_eq!(no_action.damage, None);
    assert_eq!(reopened.aim().map(|hit| hit.block), first_furnace);
    assert!(
        reopened
            .survival()
            .unwrap()
            .furnace(station)
            .unwrap()
            .progress
            > before
    );
    assert_eq!(
        reopened.survival().unwrap().drops().len(),
        mode.drops().len()
    );

    let mut obstructed = reopened.snapshot();
    let spawn_block = BlockPosition(spawn.map(|axis| axis.floor() as i32));
    let (section, index) = spawn_block.split();
    obstructed.sections.get_mut(&section).unwrap()[index.offset()] = STONE;
    let mut fallback = Game::restore(obstructed).unwrap();
    let report = fallback.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Respawn)],
    );
    assert_eq!(report.outcomes, [Outcome::SurvivalMessage("Respawned")]);
    assert!(fallback.survival().unwrap().is_alive());
    assert_ne!(
        fallback.player().feet.map(|axis| axis.floor()),
        spawn.map(|axis| axis.floor())
    );
    assert!(Game::restore(fallback.snapshot()).is_ok());

    let report = reopened.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::Respawn)],
    );
    assert_eq!(report.outcomes, [Outcome::SurvivalMessage("Respawned")]);
    assert_eq!(reopened.survival().unwrap().health(), 20.0);
    assert_eq!(reopened.survival().unwrap().food(), 20.0);
    assert_eq!(
        reopened.player().feet.map(|axis| axis.floor()),
        spawn.map(|axis| axis.floor())
    );

    let mut returning = reopened.snapshot();
    returning.player.feet = death;
    let mut reopened = Game::restore(returning).unwrap();
    for _ in 0..41 {
        reopened.step(Motion::default(), &[]);
    }
    let mode = reopened.survival().unwrap();
    assert_eq!(mode.inventory().count(Item::Stone), initial_stones);
    assert!(mode.drops().is_empty());
}

#[test]
fn sprint_crouching_and_water_breath_follow_the_player_state() {
    let mut fixture = Game::runtime_lab().snapshot();
    fixture.player.feet = [1.5, 1.0, 13.5];
    let mut dry = Game::restore(fixture).unwrap();
    let mut fast = Game::restore(dry.snapshot()).unwrap();
    let mut low = Game::restore(dry.snapshot()).unwrap();
    dry.step(
        Motion {
            forward: 1.0,
            ..Motion::default()
        },
        &[],
    );
    fast.step(
        Motion {
            forward: 1.0,
            sprint: true,
            ..Motion::default()
        },
        &[],
    );
    low.step(
        Motion {
            forward: 1.0,
            sneak: true,
            ..Motion::default()
        },
        &[],
    );
    assert!(fast.player().feet[2] < dry.player().feet[2]);
    assert!(low.player().feet[2] > dry.player().feet[2]);
    assert!(low.player().eye()[1] < dry.player().eye()[1]);

    let mut wet = dry.snapshot();
    wet.player.horizontal_motion = [0.0; 2];
    for y in 1..=3 {
        let (page, index) = BlockPosition([1, y, 13]).split();
        wet.sections.get_mut(&page).unwrap()[index.offset()] = SPRING;
    }
    let mut wet = Game::restore(wet).unwrap();
    let mut effects = Vec::new();
    for _ in 0..320 {
        effects.extend(wet.step(Motion::default(), &[]).damage);
    }
    assert_eq!(effects, [DamageKind::Drown]);
    assert_eq!(wet.survival().unwrap().air(), 0);
    assert_eq!(wet.survival().unwrap().health(), 18.0);
    let mut wet = Game::restore(wet.snapshot()).unwrap();
    for _ in 0..30 {
        wet.step(
            Motion {
                jump: true,
                ..Motion::default()
            },
            &[],
        );
    }
    assert!(wet.survival().unwrap().air() > 0);
}

#[test]
fn three_block_fall_is_safe_and_the_next_block_costs_health() {
    for (height, health) in [(4.0, 20.0), (5.0, 19.0)] {
        let mut fixture = Game::runtime_lab().snapshot();
        fixture.player.feet = [9.5, height, 10.5];
        let mut game = Game::restore(fixture).unwrap();
        let mut landed = false;
        let mut effects = Vec::new();
        for _ in 0..40 {
            effects.extend(game.step(Motion::default(), &[]).damage);
            let player = game.player();
            if (player.feet[1] - 1.0).abs() < 0.001 && player.vertical_speed == 0.0 {
                landed = true;
                break;
            }
        }
        assert!(landed);
        assert_eq!(
            effects.first().copied(),
            (health < 20.0).then_some(DamageKind::Fall { large: false })
        );
        assert_eq!(effects.len(), usize::from(health < 20.0));
        assert_eq!(game.survival().unwrap().health(), health);
    }
}

#[test]
fn shallow_flow_slows_horizontal_travel_without_becoming_a_solid_wall() {
    let mut open = Game::runtime_lab().snapshot();
    open.player.feet = [1.5, 1.0, 10.5];
    let mut dry = Game::restore(open).unwrap();
    let mut wet = dry.snapshot();
    let (section, index) = BlockPosition([1, 1, 10]).split();
    wet.sections.get_mut(&section).unwrap()[index.offset()] = SHALLOW_FLOW_MAX;
    let mut wet = Game::restore(wet).unwrap();
    let right = Motion {
        right: 1.0,
        ..Motion::default()
    };
    dry.step(right, &[]);
    wet.step(right, &[]);
    let dry_distance = dry.player().feet[0] - 1.5;
    let wet_distance = wet.player().feet[0] - 1.5;
    assert!(wet_distance > 0.0);
    assert!((wet_distance * 2.0 - dry_distance).abs() < 0.001);
}
