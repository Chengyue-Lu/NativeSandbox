use block_mesh::ndshape::ConstShape3u32;
use engine_core::{
    BlockPosition, BlockState, SECTION_EDGE, WORLD_DAY_TICKS,
    lighting::{LightLevel, MAX_LIGHT},
};

pub const PADDING: u32 = MAX_LIGHT as u32;
pub const EDGE: u32 = SECTION_EDGE as u32 + 2 * PADDING;
pub type Halo = ConstShape3u32<EDGE, EDGE, EDGE>;

#[derive(Clone, Copy)]
pub struct Cell(pub Option<BlockState>);

// These directions also index the lighting samples used by the instanced model shader.
pub const MODEL_FACES: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

pub fn model_face_lights(
    position: BlockPosition,
    sample: impl Fn(BlockPosition) -> Option<LightLevel>,
) -> [u32; 2] {
    let ambient = sample(position);
    let mut packed = [0_u32; 2];
    for (face, normal) in MODEL_FACES.into_iter().enumerate() {
        let outside = position.checked_offset(normal).and_then(&sample);
        // Open space inside a partial block can be lit even when the next cell
        // is solid. A roof or another model above must not black out every face.
        let level = match (ambient, outside) {
            (Some(cell), Some(outside)) => LightLevel::new(
                cell.sky().max(outside.sky()),
                cell.block().max(outside.block()),
            ),
            (Some(level), None) | (None, Some(level)) => level,
            (None, None) => LightLevel::SKY,
        };
        packed[face / 4] |= level.packed() << (8 * (face % 4));
    }
    packed
}

pub fn daylight(tick: u64) -> f32 {
    let angle = (tick % WORLD_DAY_TICKS) as f32 * std::f32::consts::TAU / WORLD_DAY_TICKS as f32;
    0.18 + 0.82 * angle.cos().max(0.0).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daylight_cycles_without_changing_geometry() {
        assert_eq!(daylight(0), daylight(WORLD_DAY_TICKS));
        assert!((daylight(0) - 1.0).abs() < 0.001);
        assert!((daylight(WORLD_DAY_TICKS / 2) - 0.18).abs() < 0.001);
        assert!(daylight(WORLD_DAY_TICKS / 8) > daylight(WORLD_DAY_TICKS / 4));
    }
}
