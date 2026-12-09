use engine_core::{
    AIR, BlockEdit, BlockPosition, BlockSample, DenseSection, SectionPosition, Simulation, World,
    WorldBounds,
};

#[test]
fn signed_coordinates_round_trip_at_boundaries() {
    for coordinates in [
        [0, 0, 0],
        [-1, -16, -17],
        [31, 16, 15],
        [i32::MIN, i32::MAX, -1],
    ] {
        let position = BlockPosition(coordinates);
        let (section, index) = position.split();
        assert_eq!(
            section.origin().checked_offset(index.coordinates()),
            Some(position)
        );
    }
    assert!(SectionPosition::new([i32::MAX, 0, 0]).is_none());
}

#[test]
fn cross_boundary_change_invalidates_both_loaded_sections() {
    for boundary_x in [0, 16] {
        let edge = BlockEdit {
            position: BlockPosition([boundary_x - 1, 4, 4]),
            state: 1,
        };
        let left = edge.position.split().0;
        let right = BlockPosition([boundary_x, 4, 4]).split().0;
        let mut simulation = Simulation::<DenseSection>::new(World::new([left, right]));
        let report = simulation.step(&[edge]).unwrap();
        assert!(report.dirty_sections.into_iter().eq([left, right]));
        assert_eq!(
            simulation.world().sample(edge.position),
            BlockSample::Resident(1)
        );
        assert!(simulation.step(&[edge]).unwrap().dirty_sections.is_empty());
        let interior = BlockEdit {
            position: BlockPosition([boundary_x - 2, 4, 4]),
            state: 1,
        };
        assert!(
            simulation
                .step(&[interior])
                .unwrap()
                .dirty_sections
                .into_iter()
                .eq([left])
        );
        assert_eq!(
            simulation.world().sample(interior.position),
            BlockSample::Resident(1)
        );
    }
}

#[test]
fn invalid_target_leaves_entire_step_unapplied() {
    let origin = SectionPosition::new([0, 0, 0]).unwrap();
    let mut simulation = Simulation::<DenseSection>::new(World::new([origin]));
    let first = BlockEdit {
        position: BlockPosition([0, 0, 0]),
        state: 1,
    };
    let missing = BlockEdit {
        position: BlockPosition([16, 0, 0]),
        state: 2,
    };
    assert_eq!(
        simulation.step(&[first, missing]).unwrap_err().position,
        missing.position
    );
    assert_eq!(simulation.world().block(first.position), Some(AIR));
    assert_eq!(simulation.step(&[first]).unwrap().step, 1);
}

#[test]
fn playable_extent_is_independent_of_section_residency() {
    let min = BlockPosition([-1, 0, 0]);
    let max = BlockPosition([17, 15, 15]);
    let bounds = WorldBounds::new(min, max).unwrap();
    assert!(WorldBounds::new(max, min).is_none());
    let outside_section = BlockPosition([32, 0, 0]).split().0;
    assert!(World::<DenseSection>::with_bounds(bounds, [outside_section]).is_none());
    let resident = min.split().0;
    let mut simulation =
        Simulation::<DenseSection>::new(World::with_bounds(bounds, [resident]).unwrap());
    let clipped_edge = BlockPosition([-2, 0, 0]);
    assert_eq!(simulation.world().bounds(), Some(bounds));
    assert_eq!(simulation.world().sample(min), BlockSample::Resident(AIR));
    assert_eq!(simulation.world().sample(max), BlockSample::Unresident);
    assert_eq!(
        simulation.world().sample(clipped_edge),
        BlockSample::Outside
    );
    assert_eq!(
        simulation.world().sample(BlockPosition([18, 15, 15])),
        BlockSample::Outside
    );

    let first = BlockEdit {
        position: min,
        state: 1,
    };
    for position in [max, clipped_edge] {
        assert_eq!(
            simulation
                .step(&[first, BlockEdit { position, state: 2 }])
                .unwrap_err()
                .position,
            position
        );
        assert_eq!(simulation.world().sample(min), BlockSample::Resident(AIR));
    }
    assert_eq!(simulation.step(&[first]).unwrap().step, 1);
    assert_eq!(simulation.world().sample(min), BlockSample::Resident(1));
}
