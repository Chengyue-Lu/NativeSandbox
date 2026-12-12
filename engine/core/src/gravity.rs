use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockEdit, BlockPosition, BlockSample, DenseSection, Player, SectionPosition, World,
    content::SAND,
};

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct SandTicks {
    queued: BTreeSet<BlockPosition>,
    ready: BTreeSet<BlockPosition>,
}

impl SandTicks {
    pub(crate) fn valid(&self, world: &World<DenseSection>) -> bool {
        self.queued
            .iter()
            .chain(&self.ready)
            .all(|&position| world.sample(position) != BlockSample::Outside)
    }

    pub(crate) fn apply(
        &mut self,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        edits: &[BlockEdit],
    ) {
        changed.extend(world.apply(edits).expect("survival target was checked"));
        for edit in edits {
            self.notice(edit.position, world);
        }
    }

    pub(crate) fn notice(&mut self, position: BlockPosition, world: &World<DenseSection>) {
        if world.block(position) == Some(SAND) {
            self.schedule(position);
        } else if world.block(position) == Some(AIR)
            && let Some(above) = position.checked_offset([0, 1, 0])
            && world.block(above) == Some(SAND)
        {
            self.schedule(above);
        }
    }

    fn schedule(&mut self, position: BlockPosition) {
        if !self.ready.contains(&position) {
            self.queued.insert(position);
        }
    }

    pub(crate) fn falling<'a>(
        &'a self,
        world: &'a World<DenseSection>,
    ) -> impl Iterator<Item = (BlockPosition, bool)> + 'a {
        self.queued
            .iter()
            .map(|&position| (position, false))
            .chain(self.ready.iter().map(|&position| (position, true)))
            .filter(|&(position, _)| {
                world.block(position) == Some(SAND)
                    && position
                        .checked_offset([0, -1, 0])
                        .and_then(|below| world.block(below))
                        == Some(AIR)
            })
    }

    pub(crate) fn tick(
        &mut self,
        player: Player,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Vec<BlockPosition> {
        // Changes made this tick cannot execute until two simulation steps have elapsed.
        let due = std::mem::replace(&mut self.ready, std::mem::take(&mut self.queued));
        let mut moved = Vec::new();
        for position in due {
            match world.sample(position) {
                BlockSample::Resident(SAND) => {}
                BlockSample::Unresident => {
                    self.schedule(position);
                    continue;
                }
                _ => continue,
            }
            let Some(below) = position.checked_offset([0, -1, 0]) else {
                continue;
            };
            match world.sample(below) {
                BlockSample::Resident(AIR) if !player.overlaps(below) => {
                    self.apply(
                        world,
                        changed,
                        &[
                            BlockEdit {
                                position,
                                state: AIR,
                            },
                            BlockEdit {
                                position: below,
                                state: SAND,
                            },
                        ],
                    );
                    moved.extend([position, below]);
                }
                BlockSample::Resident(AIR) | BlockSample::Unresident => self.schedule(position),
                _ => {}
            }
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldBounds;

    #[test]
    fn each_sand_step_exposes_both_halves_of_its_visible_fall() {
        let start = BlockPosition([4, 4, 4]);
        let mut world = World::new([start.split().0]);
        let mut sand = SandTicks::default();
        let mut changed = BTreeSet::new();
        sand.apply(
            &mut world,
            &mut changed,
            &[BlockEdit {
                position: start,
                state: SAND,
            }],
        );
        assert_eq!(sand.falling(&world).collect::<Vec<_>>(), [(start, false)]);
        let mut player = crate::Game::runtime_lab().player();
        player.feet = [12.0, 1.0, 12.0];
        sand.tick(player, &mut world, &mut changed);
        assert_eq!(sand.falling(&world).collect::<Vec<_>>(), [(start, true)]);
        sand.tick(player, &mut world, &mut changed);
        let below = BlockPosition([4, 3, 4]);
        assert_eq!(world.block(below), Some(SAND));
        assert_eq!(sand.falling(&world).collect::<Vec<_>>(), [(below, false)]);
    }

    #[test]
    fn sand_waits_for_the_adjacent_section_without_disappearing() {
        let origin = BlockPosition([4, 16, 4]);
        let below = BlockPosition([4, 15, 4]);
        let bounds =
            WorldBounds::new(BlockPosition([0, 0, 0]), BlockPosition([15, 31, 15])).unwrap();
        let mut world = World::with_bounds(bounds, [origin.split().0]).unwrap();
        let mut ticks = SandTicks::default();
        let mut changed = BTreeSet::new();
        let player = Player {
            feet: [10.0, 20.0, 10.0],
            yaw: 0.0,
            pitch: 0.0,
            vertical_speed: 0.0,
            horizontal_motion: [0.0; 2],
            ice_inertia: false,
            jump_cooldown: 0,
            crouched: false,
            swimming: false,
        };
        ticks.apply(
            &mut world,
            &mut changed,
            &[BlockEdit {
                position: origin,
                state: SAND,
            }],
        );
        changed.clear();
        ticks.tick(player, &mut world, &mut changed);
        ticks.tick(player, &mut world, &mut changed);
        assert!(changed.is_empty());
        assert_eq!(world.block(origin), Some(SAND));
        assert_eq!(world.sample(below), BlockSample::Unresident);

        assert!(world.insert_section(below.split().0, DenseSection::default()));
        ticks.tick(player, &mut world, &mut changed);
        ticks.tick(player, &mut world, &mut changed);
        assert_eq!(world.block(origin), Some(AIR));
        assert_eq!(world.block(below), Some(SAND));
    }
}
