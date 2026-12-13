use crate::{
    BlockPosition, BlockState,
    content::{GATE_X, GATE_X_OPEN, GATE_Z, GATE_Z_OPEN, WOOD_FENCE, is_solid},
};

pub const DIRECTIONS: [[i32; 3]; 4] = [[1, 0, 0], [0, 0, 1], [-1, 0, 0], [0, 0, -1]];
pub const POST: [[f32; 3]; 2] = [[0.375, 0.0, 0.375], [0.625, 1.0, 0.625]];
pub const RAILS: [[[f32; 3]; 2]; 2] = [
    [[0.625, 0.6875, 0.4375], [1.0, 0.8125, 0.5625]],
    [[0.625, 0.1875, 0.4375], [1.0, 0.3125, 0.5625]],
];

pub const fn is_fence(state: BlockState) -> bool {
    matches!(state, WOOD_FENCE..=GATE_Z_OPEN)
}

#[derive(Clone, Copy)]
pub struct Gate {
    pub along_z: bool,
    pub open: bool,
}

impl Gate {
    pub const fn at(state: BlockState) -> Option<Self> {
        match state {
            GATE_X => Some(Self {
                along_z: false,
                open: false,
            }),
            GATE_Z => Some(Self {
                along_z: true,
                open: false,
            }),
            GATE_X_OPEN => Some(Self {
                along_z: false,
                open: true,
            }),
            GATE_Z_OPEN => Some(Self {
                along_z: true,
                open: true,
            }),
            _ => None,
        }
    }

    pub const fn state(self) -> BlockState {
        match (self.along_z, self.open) {
            (false, false) => GATE_X,
            (true, false) => GATE_Z,
            (false, true) => GATE_X_OPEN,
            (true, true) => GATE_Z_OPEN,
        }
    }

    pub const fn normal(self) -> [i32; 3] {
        if self.along_z { [1, 0, 0] } else { [0, 0, 1] }
    }

    fn boxes(self, height: f32) -> [Option<[[f32; 3]; 2]>; 3] {
        let orient = |bounds| rotate(bounds, usize::from(self.along_z));
        if self.open {
            [
                Some(orient([[0.0, 0.0, 0.375], [0.2, height, 0.625]])),
                Some(orient([[0.8, 0.0, 0.375], [1.0, height, 0.625]])),
                Some(orient([[0.84, 0.15, 0.0], [0.95, 0.82, 0.375]])),
            ]
        } else {
            [
                Some(orient([[0.0, 0.0, 0.375], [1.0, height, 0.625]])),
                None,
                None,
            ]
        }
    }
}

pub fn connects(neighbor: Option<BlockState>, direction: usize) -> bool {
    neighbor.is_some_and(|state| {
        state == WOOD_FENCE
            || Gate::at(state).map_or_else(
                || is_solid(state),
                |gate| gate.along_z == !direction.is_multiple_of(2),
            )
    })
}

pub fn rotate(
    [[xmin, y, zmin], [xmax, top, zmax]]: [[f32; 3]; 2],
    direction: usize,
) -> [[f32; 3]; 2] {
    match direction {
        1 => [[1.0 - zmax, y, xmin], [1.0 - zmin, top, xmax]],
        2 => [[1.0 - xmax, y, 1.0 - zmax], [1.0 - xmin, top, 1.0 - zmin]],
        3 => [[zmin, y, 1.0 - xmax], [zmax, top, 1.0 - xmin]],
        _ => [[xmin, y, zmin], [xmax, top, zmax]],
    }
}

pub(crate) fn boxes(
    mut block_at: impl FnMut(BlockPosition) -> Option<BlockState>,
    at: BlockPosition,
    state: BlockState,
    colliding: bool,
) -> impl Iterator<Item = [[f32; 3]; 2]> {
    let height = if colliding { 1.5 } else { 1.0 };
    let mut boxes = [None; 5];
    if let Some(gate) = Gate::at(state) {
        if !colliding || !gate.open {
            boxes[..3].copy_from_slice(&gate.boxes(height));
        }
    } else {
        boxes[0] = Some([POST[0], [POST[1][0], height, POST[1][2]]]);
        for (i, offset) in DIRECTIONS.into_iter().enumerate() {
            if connects(at.checked_offset(offset).and_then(&mut block_at), i) {
                boxes[i + 1] = Some(rotate([[0.625, 0.0, 0.375], [1.0, height, 0.625]], i));
            }
        }
    }
    boxes.into_iter().flatten()
}
