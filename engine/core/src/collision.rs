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
            content::WOODEN_BOX => content::WOODEN_BOX_BOUNDS,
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

/// The shortest horizontal move that clears the occupied shapes and ends in free space.
fn separate(
    sample: impl Fn(BlockPosition) -> BlockSample,
    bounds: Bounds,
    can_stand: impl Fn([f32; 2]) -> bool,
) -> Separation {
    // Leave room for the fixed-point position used by animals.
    const CLEARANCE: f32 = 1.0 / 128.0;
    let [min, max] = bounds;
    let mut distances = [0.0_f32; 4];
    visit(&sample, bounds, |[lower, upper]| {
        distances[0] = distances[0].max(max[0] - lower[0] + CLEARANCE);
        distances[1] = distances[1].max(upper[0] - min[0] + CLEARANCE);
        distances[2] = distances[2].max(max[2] - lower[2] + CLEARANCE);
        distances[3] = distances[3].max(upper[2] - min[2] + CLEARANCE);
        false
    });
    if distances == [0.0; 4] {
        return Separation::Clear;
    }
    let mut axes = [0, 1, 2, 3];
    axes.sort_by(|&a, &b| distances[a].total_cmp(&distances[b]));
    for axis in axes {
        let distance = distances[axis];
        let offset = match axis {
            0 => [-distance, 0.0],
            1 => [distance, 0.0],
            2 => [0.0, -distance],
            _ => [0.0, distance],
        };
        let moved = bounds.map(|[x, y, z]| [x + offset[0], y, z + offset[1]]);
        if !visit(&sample, moved, |_| true) && can_stand(offset) {
            return Separation::Push(offset);
        }
    }
    Separation::Blocked
}
