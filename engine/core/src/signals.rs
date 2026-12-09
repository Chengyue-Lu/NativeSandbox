use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockEdit, BlockPosition, BlockSample, BlockState, DenseSection, Player, SectionPosition,
    SoundCue, World, WorldSound,
    content::{
        ACTUATOR, ACTUATOR_ON, COAL_ORE, DIRT, FROSTED_GLASS, GRASS, IRON_ORE, LAMP, LEAVES, LOG,
        PLANKS, SAND, SIGNAL_SWITCH, SIGNAL_SWITCH_ON, SIGNAL_WIRE, SIGNAL_WIRE_MAX, STONE,
        is_signal_wire,
    },
};

const MAX_STRENGTH: BlockState = SIGNAL_WIRE_MAX - SIGNAL_WIRE;
const UPDATES_PER_TICK: usize = 256;
const NEIGHBORS: [[i32; 3]; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];

pub(crate) fn toggle_switch(state: BlockState) -> Option<BlockState> {
    match state {
        SIGNAL_SWITCH => Some(SIGNAL_SWITCH_ON),
        SIGNAL_SWITCH_ON => Some(SIGNAL_SWITCH),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct SignalTicks {
    #[serde(default)]
    queued: BTreeSet<BlockPosition>,
    #[serde(default)]
    waiting: BTreeSet<BlockPosition>,
}

impl SignalTicks {
    pub(crate) fn valid(&self, world: &World<DenseSection>) -> bool {
        self.queued
            .iter()
            .chain(&self.waiting)
            .all(|&position| world.sample(position) != BlockSample::Outside)
    }

    pub(crate) fn notice(&mut self, position: BlockPosition, world: &World<DenseSection>) {
        for target in std::iter::once(position).chain(neighbors(position)) {
            match world.sample(target) {
                BlockSample::Resident(state) if needs_update(state) => {
                    self.waiting.remove(&target);
                    self.queued.insert(target);
                }
                BlockSample::Unresident => {
                    self.queued.remove(&target);
                    self.waiting.insert(target);
                }
                _ => {
                    self.queued.remove(&target);
                    self.waiting.remove(&target);
                }
            }
        }
    }

    pub(crate) fn sections_loaded(&mut self, added: &[SectionPosition]) {
        if added.is_empty() {
            return;
        }
        self.waiting.retain(|position| {
            let coordinates = position.split().0.coordinates();
            let nearby = added.iter().any(|section| {
                section
                    .coordinates()
                    .into_iter()
                    .zip(coordinates)
                    .all(|(a, b)| a.abs_diff(b) <= 1)
            });
            if nearby {
                self.queued.insert(*position);
            }
            !nearby
        });
    }

    pub(crate) fn tick(
        &mut self,
        player: Player,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        sounds: &mut Vec<WorldSound>,
    ) -> Vec<BlockPosition> {
        // Every input is sampled before applying this tick's output edits.
        let mut updates = Vec::new();
        for _ in 0..UPDATES_PER_TICK {
            let Some(position) = self.queued.pop_first() else {
                break;
            };
            let current = match world.sample(position) {
                BlockSample::Resident(state) if needs_update(state) => state,
                BlockSample::Unresident => {
                    self.waiting.insert(position);
                    continue;
                }
                _ => continue,
            };
            match next_state(world, position, current) {
                Some(state) if state != current => updates.push(BlockEdit { position, state }),
                Some(_) => {}
                None => {
                    self.waiting.insert(position);
                }
            }
        }

        let mut modified = Vec::new();
        for update in updates {
            let staged;
            let edits = if update.state == ACTUATOR_ON {
                match push_east(world, player, update.position) {
                    Push::Wait => {
                        self.waiting.insert(update.position);
                        continue;
                    }
                    Push::Blocked => std::slice::from_ref(&update),
                    Push::Move([clear, place]) => {
                        staged = [update, clear, place];
                        &staged
                    }
                }
            } else {
                std::slice::from_ref(&update)
            };
            changed.extend(
                world
                    .apply(edits)
                    .expect("signal edits target checked resident blocks"),
            );
            if matches!(update.state, ACTUATOR | ACTUATOR_ON) {
                sounds.push(WorldSound {
                    position: update.position,
                    cue: SoundCue::Actuator {
                        extended: update.state == ACTUATOR_ON,
                    },
                });
            }
            for edit in edits {
                modified.push(edit.position);
                self.notice(edit.position, world);
            }
        }
        modified
    }
}

fn neighbors(position: BlockPosition) -> impl Iterator<Item = BlockPosition> {
    NEIGHBORS
        .into_iter()
        .filter_map(move |offset| position.checked_offset(offset))
}

fn needs_update(state: BlockState) -> bool {
    is_signal_wire(state) || matches!(state, ACTUATOR | ACTUATOR_ON)
}

fn next_state(
    world: &World<DenseSection>,
    position: BlockPosition,
    current: BlockState,
) -> Option<BlockState> {
    let wire = is_signal_wire(current);
    let mut strength = 0;
    let mut waiting = false;
    for neighbor in neighbors(position) {
        match world.sample(neighbor) {
            BlockSample::Resident(SIGNAL_SWITCH_ON) => strength = MAX_STRENGTH,
            BlockSample::Resident(state) if is_signal_wire(state) => {
                let incoming = (state - SIGNAL_WIRE).saturating_sub(BlockState::from(wire));
                strength = strength.max(incoming);
            }
            BlockSample::Unresident => waiting = true,
            _ => {}
        }
    }
    if wire {
        (!waiting || strength == MAX_STRENGTH).then_some(SIGNAL_WIRE + strength)
    } else if strength != 0 {
        Some(ACTUATOR_ON)
    } else {
        (!waiting).then_some(ACTUATOR)
    }
}

enum Push {
    Wait,
    Blocked,
    Move([BlockEdit; 2]),
}

fn push_east(world: &World<DenseSection>, player: Player, actuator: BlockPosition) -> Push {
    let (Some(from), Some(to)) = (
        actuator.checked_offset([1, 0, 0]),
        actuator.checked_offset([2, 0, 0]),
    ) else {
        return Push::Blocked;
    };
    let state = match world.sample(from) {
        BlockSample::Resident(state) if movable(state) => state,
        BlockSample::Unresident => return Push::Wait,
        _ => return Push::Blocked,
    };
    match world.sample(to) {
        BlockSample::Resident(AIR) if !player.overlaps(from) && !player.overlaps(to) => {
            Push::Move([
                BlockEdit {
                    position: from,
                    state: AIR,
                },
                BlockEdit {
                    position: to,
                    state,
                },
            ])
        }
        BlockSample::Unresident => Push::Wait,
        _ => Push::Blocked,
    }
}

fn movable(state: BlockState) -> bool {
    // Move world-only states so block data and growing crops stay with their owners.
    matches!(
        state,
        1..=3
            | STONE
            | DIRT
            | GRASS
            | LOG
            | LEAVES
            | COAL_ORE
            | IRON_ORE
            | PLANKS
            | SAND
            | FROSTED_GLASS
            | LAMP
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldBounds;

    const DISTANT_PLAYER: Player = Player {
        feet: [5.5, 6.0, 5.5],
        yaw: 0.0,
        pitch: 0.0,
        vertical_speed: 0.0,
        horizontal_motion: [0.0; 2],
        ice_inertia: false,
        jump_cooldown: 0,
        crouched: false,
        swimming: false,
    };

    fn edit(
        world: &mut World<DenseSection>,
        ticks: &mut SignalTicks,
        position: BlockPosition,
        state: BlockState,
    ) {
        world.apply(&[BlockEdit { position, state }]).unwrap();
        ticks.notice(position, world);
    }

    #[test]
    fn signal_crosses_a_section_edge_and_loop_deenergizes_without_its_source() {
        let wires = [[-1, 1, 2], [0, 1, 2], [0, 1, 3], [-1, 1, 3]].map(BlockPosition);
        let mut world = World::new(wires[..2].iter().map(|position| position.split().0));
        let mut ticks = SignalTicks::default();
        let mut changed = BTreeSet::new();
        for wire in wires {
            edit(&mut world, &mut ticks, wire, SIGNAL_WIRE);
        }
        let source = BlockPosition([-2, 1, 2]);
        edit(
            &mut world,
            &mut ticks,
            source,
            toggle_switch(SIGNAL_SWITCH).unwrap(),
        );

        ticks.tick(DISTANT_PLAYER, &mut world, &mut changed, &mut Vec::new());
        assert_eq!(world.block(wires[0]), Some(SIGNAL_WIRE_MAX));
        assert_eq!(world.block(wires[1]), Some(SIGNAL_WIRE));
        ticks.tick(DISTANT_PLAYER, &mut world, &mut changed, &mut Vec::new());
        assert_eq!(world.block(wires[1]), Some(SIGNAL_WIRE_MAX - 1));
        assert!(changed.contains(&wires[1].split().0));

        edit(
            &mut world,
            &mut ticks,
            source,
            toggle_switch(SIGNAL_SWITCH_ON).unwrap(),
        );
        for _ in 0..32 {
            ticks.tick(DISTANT_PLAYER, &mut world, &mut changed, &mut Vec::new());
        }
        assert!(
            wires
                .into_iter()
                .all(|position| world.block(position) == Some(SIGNAL_WIRE))
        );
        assert!(ticks.queued.is_empty() && ticks.waiting.is_empty());
    }

    #[test]
    fn a_residency_gap_cannot_clear_a_wire_using_unknown_inputs() {
        let source = BlockPosition([14, 1, 2]);
        let wire = BlockPosition([15, 1, 2]);
        let bounds =
            WorldBounds::new(BlockPosition([0, 0, 0]), BlockPosition([31, 15, 15])).unwrap();
        let mut world = World::with_bounds(bounds, [source.split().0]).unwrap();
        let mut ticks = SignalTicks::default();
        let mut changed = BTreeSet::new();
        edit(&mut world, &mut ticks, wire, SIGNAL_WIRE);
        edit(&mut world, &mut ticks, source, SIGNAL_SWITCH_ON);
        ticks.tick(DISTANT_PLAYER, &mut world, &mut changed, &mut Vec::new());
        assert_eq!(world.block(wire), Some(SIGNAL_WIRE_MAX));

        edit(&mut world, &mut ticks, source, SIGNAL_SWITCH);
        ticks.tick(DISTANT_PLAYER, &mut world, &mut changed, &mut Vec::new());
        assert_eq!(world.block(wire), Some(SIGNAL_WIRE_MAX));
        assert!(ticks.waiting.contains(&wire) && ticks.valid(&world));

        let added = SectionPosition::new([1, 0, 0]).unwrap();
        assert!(world.insert_section(added, DenseSection::default()));
        ticks.sections_loaded(&[added]);
        ticks.tick(DISTANT_PLAYER, &mut world, &mut changed, &mut Vec::new());
        assert_eq!(world.block(wire), Some(SIGNAL_WIRE));
    }

    #[test]
    fn actuator_moves_exactly_one_block_per_rise_and_respects_player_occupancy() {
        let [source, actuator, from, to] =
            [[0, 1, 2], [1, 1, 2], [2, 1, 2], [3, 1, 2]].map(BlockPosition);
        let mut world = World::new([source.split().0]);
        let mut ticks = SignalTicks::default();
        let mut changed = BTreeSet::new();
        for (position, state) in [
            (actuator, ACTUATOR),
            (from, STONE),
            (source, SIGNAL_SWITCH_ON),
        ] {
            edit(&mut world, &mut ticks, position, state);
        }

        let blocked = Player {
            feet: [3.5, 1.0, 2.5],
            ..DISTANT_PLAYER
        };
        assert_eq!(
            ticks.tick(blocked, &mut world, &mut changed, &mut Vec::new()),
            [actuator]
        );
        assert_eq!(world.block(from), Some(STONE));
        assert_eq!(world.block(to), Some(AIR));
        ticks.tick(DISTANT_PLAYER, &mut world, &mut changed, &mut Vec::new());
        assert_eq!(world.block(to), Some(AIR));

        edit(&mut world, &mut ticks, source, SIGNAL_SWITCH);
        ticks.tick(DISTANT_PLAYER, &mut world, &mut changed, &mut Vec::new());
        assert_eq!(world.block(actuator), Some(ACTUATOR));
        edit(&mut world, &mut ticks, source, SIGNAL_SWITCH_ON);
        assert_eq!(
            ticks.tick(DISTANT_PLAYER, &mut world, &mut changed, &mut Vec::new()),
            [actuator, from, to]
        );
        assert_eq!(world.block(from), Some(AIR));
        assert_eq!(world.block(to), Some(STONE));
    }

    #[test]
    fn actuator_waits_for_the_destination_section_and_preserves_the_source_block() {
        let [source, actuator, from, to] =
            [[13, 1, 2], [14, 1, 2], [15, 1, 2], [16, 1, 2]].map(BlockPosition);
        let bounds =
            WorldBounds::new(BlockPosition([0, 0, 0]), BlockPosition([31, 15, 15])).unwrap();
        let mut world = World::with_bounds(bounds, [source.split().0]).unwrap();
        let mut ticks = SignalTicks::default();
        let mut changed = BTreeSet::new();
        for (position, state) in [
            (actuator, ACTUATOR),
            (from, STONE),
            (source, SIGNAL_SWITCH_ON),
        ] {
            edit(&mut world, &mut ticks, position, state);
        }
        assert!(
            ticks
                .tick(DISTANT_PLAYER, &mut world, &mut changed, &mut Vec::new())
                .is_empty()
        );
        assert_eq!(world.block(actuator), Some(ACTUATOR));
        assert_eq!(world.block(from), Some(STONE));
        assert_eq!(world.sample(to), BlockSample::Unresident);
        let added = to.split().0;
        assert!(world.insert_section(added, DenseSection::default()));
        ticks.sections_loaded(&[added]);
        assert_eq!(
            ticks.tick(DISTANT_PLAYER, &mut world, &mut changed, &mut Vec::new()),
            [actuator, from, to]
        );
        assert_eq!(world.block(to), Some(STONE));
    }
}
