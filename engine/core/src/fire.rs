use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockEdit, BlockPosition, BlockSample, BlockState, DenseSection, World,
    content::{
        self, BIRCH_LEAVES, BIRCH_LOG, BIRCH_PLANKS, COAL_BLOCK, FIRE, FluidKind, GLASS_PANE,
        HOPPER, LEAVES, LOG, OUTPUT_BIN, PLANKS, WOOD_SLAB,
    },
};

const INTERVAL: u64 = 30;
const MAX_AGE: u8 = 15;
const UPDATES_PER_TICK: usize = 128;
const NEIGHBORS: [[i32; 3]; 6] = [
    [0, 1, 0],
    [-1, 0, 0],
    [1, 0, 0],
    [0, 0, -1],
    [0, 0, 1],
    [0, -1, 0],
];
const DOWN: [i32; 3] = [0, -1, 0];

fn fuel(state: BlockState) -> (u32, u32) {
    match state {
        LOG | BIRCH_LOG | COAL_BLOCK => (5, 5),
        PLANKS | BIRCH_PLANKS | WOOD_SLAB => (5, 20),
        LEAVES | BIRCH_LEAVES => (30, 60),
        _ => (0, 0),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FireShape([bool; 6]);

impl FireShape {
    pub fn from_neighbors(mut at: impl FnMut([i32; 3]) -> Option<BlockState>) -> Option<Self> {
        let below = at(DOWN);
        if below.is_some_and(|state| {
            fuel(state).0 != 0
                || (content::is_solid(state)
                    && !matches!(state, OUTPUT_BIN | HOPPER | GLASS_PANE)
                    && content::vertical_bounds(state)[1] == 1.0)
        }) {
            return Some(Self([false, false, false, false, false, true]));
        }
        let faces = NEIGHBORS
            .map(|offset| offset != DOWN && at(offset).is_some_and(|state| fuel(state).0 != 0));
        faces.contains(&true).then_some(Self(faces))
    }

    pub(crate) fn at(world: &World<DenseSection>, position: BlockPosition) -> Option<Self> {
        Self::from_neighbors(|offset| position.checked_offset(offset).and_then(|p| world.block(p)))
    }

    pub fn attached_faces(self) -> impl Iterator<Item = [i32; 3]> {
        NEIGHBORS
            .into_iter()
            .zip(self.0)
            .filter_map(|(face, on)| on.then_some(face))
    }

    pub(crate) fn selection_boxes(self) -> impl Iterator<Item = [[f32; 3]; 2]> {
        self.attached_faces().map(|face| {
            let axis = face.iter().position(|&component| component != 0).unwrap();
            let (mut min, mut max) = ([0.0; 3], [1.0; 3]);
            if face[axis] < 0 {
                max[axis] = 1.0 / 16.0;
            } else {
                min[axis] = 15.0 / 16.0;
            }
            [min, max]
        })
    }
}

pub fn can_ignite(world: &World<DenseSection>, position: BlockPosition) -> bool {
    world.block(position) == Some(AIR) && FireShape::at(world, position).is_some()
}

pub(crate) fn neighbors_of(position: BlockPosition) -> impl Iterator<Item = BlockPosition> {
    NEIGHBORS
        .into_iter()
        .filter_map(move |offset| position.checked_offset(offset))
}

pub(crate) fn lost_support(world: &World<DenseSection>, position: BlockPosition) -> bool {
    FireShape::at(world, position).is_none()
        && neighbors_of(position).all(|point| world.sample(point) != BlockSample::Unresident)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FireActivity {
    pub spread: usize,
    pub extinguished: usize,
    pub expired: usize,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct FireTicks {
    fresh: BTreeSet<BlockPosition>,
    #[serde(deserialize_with = "crate::simulation::deserialize_tick_buckets")]
    due: BTreeMap<u64, BTreeSet<(BlockPosition, u8)>>,
}

impl FireTicks {
    pub(crate) fn is_empty(&self) -> bool {
        self.fresh.is_empty() && self.due.is_empty()
    }

    pub(crate) fn valid(&self, world: &World<DenseSection>) -> bool {
        self.due.values().all(|entries| !entries.is_empty())
            && self
                .fresh
                .iter()
                .all(|&position| world.block(position) == Some(FIRE))
            && self
                .due
                .values()
                .flatten()
                .all(|&(position, age)| world.block(position) == Some(FIRE) && age <= MAX_AGE)
    }

    pub(crate) fn replace(&mut self, position: BlockPosition, burning: bool) {
        self.fresh.remove(&position);
        self.due.retain(|_, entries| {
            if let Some(entry) = entries
                .range((position, 0)..=(position, MAX_AGE))
                .next()
                .copied()
            {
                entries.remove(&entry);
            }
            !entries.is_empty()
        });
        if burning {
            self.fresh.insert(position);
        }
    }

    fn schedule(&mut self, tick: u64, seed: u64, position: BlockPosition, age: u8) {
        let [x, y, z] = position.0;
        let jitter = crate::terrain::hash(seed ^ tick ^ (y as u64).rotate_left(32), x, z) % 10;
        let due = tick.saturating_add(INTERVAL + jitter);
        self.due.entry(due).or_default().insert((position, age));
    }

    pub(crate) fn updates(
        &mut self,
        world: &World<DenseSection>,
        tick: u64,
        seed: u64,
    ) -> (Vec<BlockEdit>, FireActivity) {
        for position in std::mem::take(&mut self.fresh) {
            self.schedule(tick, seed, position, 0);
        }
        let mut edits = BTreeMap::new();
        let mut activity = FireActivity::default();
        for _ in 0..UPDATES_PER_TICK {
            let Some(mut next) = self.due.first_entry() else {
                break;
            };
            if *next.key() > tick {
                break;
            }
            let scheduled = *next.key();
            let (position, age) = next.get_mut().pop_first().expect("queued fire work");
            if next.get().is_empty() {
                next.remove();
            }
            debug_assert_eq!(world.block(position), Some(FIRE));
            let neighbors = || neighbors_of(position);
            if neighbors()
                .any(|point| world.block(point).and_then(FluidKind::at) == Some(FluidKind::Water))
            {
                edits.insert(position, AIR);
                activity.extinguished += 1;
                continue;
            }
            let [x, y, z] = position.0;
            let mut random =
                crate::terrain::hash(seed ^ scheduled ^ (y as u64).rotate_left(32), x, z);
            let mut roll = |limit| {
                random = crate::terrain::hash(random, x, z);
                (random % u64::from(limit)) as u32
            };
            let has_fuel = neighbors().any(|point| {
                let state = edits.get(&point).copied().or_else(|| world.block(point));
                state.is_some_and(|state| fuel(state).0 != 0)
            });
            if age == MAX_AGE || lost_support(world, position) || !has_fuel && age > 3 {
                edits.insert(position, AIR);
                activity.expired += 1;
                continue;
            }
            self.schedule(tick, seed, position, age + u8::from(roll(3) == 0));
            if !has_fuel {
                continue;
            }

            for target in neighbors() {
                let Some(state) = world.block(target) else {
                    continue;
                };
                let burn = fuel(state).1;
                let chance = if target.0[1] == y { 300 } else { 250 };
                if let Entry::Vacant(edit) = edits.entry(target)
                    && burn != 0
                    && roll(chance) < burn
                {
                    if roll(u32::from(age) + 10) < 5 {
                        edit.insert(FIRE);
                        self.schedule(tick, seed, target, age + u8::from(roll(5) == 0));
                        activity.spread += 1;
                    } else {
                        edit.insert(AIR);
                    }
                }
            }
            for dy in -1..=4 {
                for dx in -1..=1 {
                    for dz in -1..=1 {
                        let Some(target) = position.checked_offset([dx, dy, dz]) else {
                            continue;
                        };
                        if world.block(target) != Some(AIR) || edits.contains_key(&target) {
                            continue;
                        }
                        let encouragement = NEIGHBORS
                            .iter()
                            .filter_map(|&offset| target.checked_offset(offset))
                            .filter_map(|point| {
                                edits.get(&point).copied().or_else(|| world.block(point))
                            })
                            .map(|state| fuel(state).0)
                            .max()
                            .unwrap_or(0);
                        let chance = (encouragement + 54) / (u32::from(age) + 30);
                        let range = 100 * (1 + (dy - 1).max(0)) as u32;
                        if encouragement != 0 && chance != 0 && roll(range) <= chance {
                            edits.insert(target, FIRE);
                            self.schedule(tick, seed, target, age + u8::from(roll(5) == 0));
                            activity.spread += 1;
                        }
                    }
                }
            }
        }
        (
            edits
                .into_iter()
                .map(|(position, state)| BlockEdit { position, state })
                .collect(),
            activity,
        )
    }
}
