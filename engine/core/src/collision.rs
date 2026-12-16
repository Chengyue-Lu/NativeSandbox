use crate::{
    BlockEdit, BlockPosition, BlockSample, DenseSection, World,
    content::{self, is_solid, vertical_bounds},
};

pub(crate) type Bounds = [[f32; 3]; 2];

pub(crate) fn body([x, y, z]: [f32; 3], radius: f32, height: f32) -> Bounds {
    [
        [x - radius, y, z - radius],
        [x + radius, y + height, z + radius],
    ]
}

fn hits([lower, upper]: Bounds, [other_lower, other_upper]: Bounds) -> bool {
    (0..3).all(|axis| lower[axis] < other_upper[axis] && upper[axis] > other_lower[axis])
}

fn visit(
    sample: impl Fn(BlockPosition) -> BlockSample,
    bounds: Bounds,
    mut overlapping: impl FnMut(Bounds) -> bool,
) -> bool {
    let [min, max] = bounds;
    let lo = min.map(|value| value.floor() as i32);
    let hi = max.map(|value| value.ceil() as i32);
    let mut at = |position: BlockPosition, lower_fence_only: bool| {
        let origin = position.0.map(|value| value as f32);
        let mut hit = |[lower, upper]: Bounds| {
            let translate =
                |point: [f32; 3]| std::array::from_fn(|axis| origin[axis] + point[axis]);
            let obstacle = [translate(lower), translate(upper)];
            hits(bounds, obstacle) && overlapping(obstacle)
        };
        let BlockSample::Resident(state) = sample(position) else {
            return !lower_fence_only && hit([[0.0; 3], [1.0; 3]]);
        };
        if crate::fence::is_fence(state) {
            let block = |at| match sample(at) {
                BlockSample::Resident(state) => Some(state),
                _ => None,
            };
            return crate::fence::boxes(block, position, state, true).any(hit);
        }
        if lower_fence_only {
            return false;
        }
        if crate::shelter::is_part(state) {
            return crate::shelter::boxes(state).any(hit);
        }
        let shape = match state {
            state if crate::cellar::is_shelf(state) => crate::cellar::shelf_bounds(state),
            content::WOODEN_BOX | content::STONE_BOUND_CHEST => {
                content::selection_bounds(state, None)
            }
            state if content::is_large_grain_jar(state) => content::GRAIN_JAR_BOUNDS,
            state if content::is_trough(state) => content::selection_bounds(state, None),
            state if is_solid(state) => {
                let [bottom, top] = vertical_bounds(state);
                [[0.0, bottom, 0.0], [1.0, top, 1.0]]
            }
            _ => return false,
        };
        hit(shape)
    };
    let check_below = min[1] - min[1].floor() < 0.5;
    for x in lo[0]..hi[0] {
        for z in lo[2]..hi[2] {
            for y in lo[1]..hi[1] {
                if at(BlockPosition([x, y, z]), false) {
                    return true;
                }
            }
            if check_below && at(BlockPosition([x, lo[1] - 1, z]), true) {
                return true;
            }
        }
    }
    false
}

pub(crate) fn collides(world: &World<DenseSection>, bounds: Bounds) -> bool {
    visit(|at| world.sample(at), bounds, |_| true)
}

pub(crate) fn exit(
    world: &World<DenseSection>,
    bounds: Bounds,
    can_stand: impl Fn([f32; 2]) -> bool,
) -> Option<[f32; 2]> {
    match separate(|at| world.sample(at), bounds, can_stand) {
        Separation::Push(offset) => Some(offset),
        Separation::Clear | Separation::Blocked => None,
    }
}

/// Check whether a terrain edit would leave a body trapped where it could previously move.
pub(crate) fn edit_traps(
    world: &World<DenseSection>,
    edit: BlockEdit,
    bounds: Bounds,
    can_stand: impl Fn([f32; 2]) -> bool,
) -> bool {
    let [x, y, z] = edit.position.0.map(|axis| axis as f32);
    // The edited shape can extend above the cell or change adjacent fence connections.
    if !hits(bounds, [[x - 1.0, y, z - 1.0], [x + 2.0, y + 1.5, z + 2.0]]) {
        return false;
    }
    let before = |at| world.sample(at);
    let after = |at| {
        if at == edit.position {
            BlockSample::Resident(edit.state)
        } else {
            before(at)
        }
    };
    matches!(separate(after, bounds, &can_stand), Separation::Blocked)
        && !matches!(separate(before, bounds, can_stand), Separation::Blocked)
}

enum Separation {
    Clear,
    Push([f32; 2]),
    Blocked,
}

/// The shortest horizontal move that clears the occupied shapes without crossing new ones.
fn separate(
    sample: impl Fn(BlockPosition) -> BlockSample,
    bounds: Bounds,
    can_stand: impl Fn([f32; 2]) -> bool,
) -> Separation {
    // Leave room for the fixed-point position used by animals.
    const CLEARANCE: f32 = 1.0 / 128.0;
    let [min, max] = bounds;
    let mut coordinates = [Vec::new(), Vec::new()];
    visit(&sample, bounds, |[lower, upper]| {
        for (candidates, axis) in coordinates.iter_mut().zip([0, 2]) {
            candidates.extend([
                lower[axis] - max[axis] - CLEARANCE,
                upper[axis] - min[axis] + CLEARANCE,
            ]);
        }
        false
    });
    if coordinates[0].is_empty() {
        return Separation::Clear;
    }
    for axis in &mut coordinates {
        axis.push(0.0);
        axis.sort_by(f32::total_cmp);
        axis.dedup();
    }
    let [xs, zs] = coordinates;
    // Each obstacle contributes its own clearance; two perpendicular faces
    // can require a short move along both axes to release the body.
    let mut candidates: Vec<_> = xs
        .into_iter()
        .flat_map(|x| zs.iter().map(move |&z| [x, z]))
        .filter(|&offset| offset != [0.0; 2])
        .collect();
    let length_squared = |[x, z]: [f32; 2]| x * x + z * z;
    candidates.sort_by(|&a, &b| length_squared(a).total_cmp(&length_squared(b)));
    for offset @ [x, z] in candidates {
        if !can_stand(offset) {
            continue;
        }
        let moved = bounds.map(|[px, y, pz]| [px + x, y, pz + z]);
        let swept = [
            [min[0].min(moved[0][0]), min[1], min[2].min(moved[0][2])],
            [max[0].max(moved[1][0]), max[1], max[2].max(moved[1][2])],
        ];
        if !visit(&sample, swept, |obstacle| {
            hits(moved, obstacle)
                || (!hits(bounds, obstacle) && crosses_during_exit(bounds, offset, obstacle))
        }) {
            return Separation::Push(offset);
        }
    }
    Separation::Blocked
}

fn crosses_during_exit([min, max]: Bounds, offset: [f32; 2], [lower, upper]: Bounds) -> bool {
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for (axis, delta) in [0, 2].into_iter().zip(offset) {
        if delta == 0.0 {
            if max[axis] <= lower[axis] || min[axis] >= upper[axis] {
                return false;
            }
        } else {
            let a = (lower[axis] - max[axis]) / delta;
            let b = (upper[axis] - min[axis]) / delta;
            enter = enter.max(a.min(b));
            leave = leave.min(a.max(b));
        }
    }
    enter < leave
}
