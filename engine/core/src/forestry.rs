use std::collections::{BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

// Integral rates for 40/35/30/25 minutes, with a 4/5 winter multiplier.
pub(crate) const FULL_GROWTH: u32 = 21_000 * 60 * 20;
pub(crate) const NATURAL_RATE: u32 = 525;

pub(crate) fn growth_rate(
    species: WoodSpecies,
    neighbor_water: bool,
    piped: bool,
    mulched: bool,
    winter: bool,
) -> u32 {
    let supplied = piped || species == WoodSpecies::Poplar && neighbor_water;
    let rate = if supplied && mulched {
        840
    } else if supplied {
        700
    } else if neighbor_water || species == WoodSpecies::Acacia {
        600
    } else {
        NATURAL_RATE
    };
    if winter && species != WoodSpecies::Spruce {
        rate * 4 / 5
    } else {
        rate
    }
}

use crate::{
    AIR, BlockEdit, BlockPosition, BlockSample, BlockState, DenseSection, World,
    content::{Item, LOG, WoodSpecies},
    guide::{Entry, Method, Part, Role},
    research::Project,
    terrain::{hash, vegetation::tree_for},
};

pub(crate) fn guide_entries(entries: &mut Vec<Entry>) {
    let mut mulch = Entry::from_rule(
        Method::Processing,
        "用树皮覆盖树苗根部",
        "forestry.rs",
        vec![Part::one(Role::Input, Item::Bark, 2)],
    );
    mulch.research = Some(Project::RootIrrigation);
    mulch.note = "手持树皮右键已栽下的树苗。覆盖后，供水时树苗长得更快。";
    entries.push(mulch);

    let mut water = Entry::from_rule(
        Method::Processing,
        "给树苗根灌",
        "forestry.rs",
        vec![
            Part::one(Role::Station, Item::RootWaterOutlet, 1),
            Part::one(Role::Station, Item::WoodenWaterPipe, 0),
        ],
    );
    water.research = Some(Project::RootIrrigation);
    water.note = "把林地根灌口接到清水管线，可同时给附近同层最多四株正在生长的树苗供水。";
    entries.push(water);
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct LeafDecay {
    position: BlockPosition,
    state: Option<BlockState>,
    ready_at: u64,
}

pub const HANGING_APPLE_BOUNDS: [[f32; 3]; 2] = [
    [5.0 / 16.0, -6.0 / 16.0, 5.0 / 16.0],
    [11.0 / 16.0, 0.0, 11.0 / 16.0],
];

pub fn apple_can_hang(world: &World<DenseSection>, site: BlockPosition) -> bool {
    world.block(site) == Some(crate::content::APPLE_FRUIT_SITE)
        && site
            .checked_offset([0, -1, 0])
            .and_then(|at| world.block(at))
            == Some(AIR)
        && [[-2, 0, 0], [-1, 0, 0], [1, 0, 0], [2, 0, 0]]
            .into_iter()
            .filter_map(|offset| site.checked_offset(offset))
            .any(|trunk| world.block(trunk) == Some(LOG))
}

pub(crate) fn tree_at_trunk_top(
    world: &World<DenseSection>,
    placed_leaves: &BTreeSet<BlockPosition>,
    top: BlockPosition,
    trunk: BlockState,
) -> Option<WoodSpecies> {
    if placed_leaves.contains(&top) {
        return None;
    }
    let state = world.block(top)?;
    let tree = tree_for(state)?;
    // The older terrain profiles used an oak trunk for several deciduous canopies.
    (tree.log == trunk || trunk == LOG)
        .then(|| WoodSpecies::from_leaves(state))
        .flatten()
}

pub(crate) fn queue_canopy(
    pending: &mut VecDeque<LeafDecay>,
    world: &World<DenseSection>,
    top: BlockPosition,
    tick: u64,
    seed: u64,
) {
    // No leaf in the registered crowns can extend beyond these local bounds.
    for y in -3..=0 {
        for x in -2..=2 {
            for z in -2..=2 {
                let Some(position) = top.checked_offset([x, y, z]) else {
                    continue;
                };
                let state = match world.sample(position) {
                    BlockSample::Resident(state) if WoodSpecies::from_leaves(state).is_some() => {
                        Some(state)
                    }
                    BlockSample::Unresident => None,
                    _ => continue,
                };
                let [px, py, pz] = position.0;
                pending.push_back(LeafDecay {
                    position,
                    state,
                    ready_at: tick.saturating_add(20 + hash(seed ^ py as u64, px, pz) % 81),
                });
            }
        }
    }
}

fn supported(
    world: &World<DenseSection>,
    trunks: &BTreeSet<BlockPosition>,
    position: BlockPosition,
    state: BlockState,
) -> Option<bool> {
    let Some(tree) = tree_for(state) else {
        return Some(false);
    };
    let mut complete = true;
    for [dx, dy, dz] in tree.leaf_offsets() {
        let Some(top) = position.checked_offset([-dx, -dy, -dz]) else {
            continue;
        };
        let Some(tip) = top.checked_offset([0, -1, 0]) else {
            continue;
        };
        if trunks.contains(&tip) {
            continue;
        }
        match world.sample(tip) {
            BlockSample::Unresident => complete = false,
            BlockSample::Resident(log) if log == tree.log || log == LOG => {
                match world.sample(top) {
                    BlockSample::Unresident => complete = false,
                    BlockSample::Resident(next) if next == log => (),
                    _ => return Some(true),
                }
            }
            _ => (),
        }
    }
    complete.then_some(false)
}

pub(crate) fn decay(
    pending: &mut VecDeque<LeafDecay>,
    world: &World<DenseSection>,
    placed_logs: &BTreeSet<BlockPosition>,
    placed_leaves: &BTreeSet<BlockPosition>,
    tick: u64,
) -> Vec<BlockEdit> {
    if pending.is_empty() || !tick.is_multiple_of(20) {
        return Vec::new();
    }
    let mut edits = Vec::new();
    for _ in 0..pending.len().min(128) {
        let leaf = pending.pop_front().expect("bounded by pending length");
        if placed_leaves.contains(&leaf.position) {
            continue;
        }
        if leaf.ready_at > tick || matches!(world.sample(leaf.position), BlockSample::Unresident) {
            pending.push_back(leaf);
        } else if let Some(state) = world.block(leaf.position)
            && leaf.state.is_none_or(|queued| queued == state)
            && WoodSpecies::from_leaves(state).is_some()
        {
            match supported(world, placed_logs, leaf.position, state) {
                Some(false) => edits.push(BlockEdit {
                    position: leaf.position,
                    state: AIR,
                }),
                None => pending.push_back(leaf),
                Some(true) => (),
            }
        }
    }
    edits
}
