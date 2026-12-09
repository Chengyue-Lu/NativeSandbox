use block_mesh::ndshape::ConstShape3u32;
use engine_core::{BlockState, SECTION_EDGE, lighting::MAX_LIGHT};

pub const PADDING: u32 = MAX_LIGHT as u32;
pub const EDGE: u32 = SECTION_EDGE as u32 + 2 * PADDING;
const DAY_TICKS: u64 = 24_000;
pub type Halo = ConstShape3u32<EDGE, EDGE, EDGE>;

#[derive(Clone, Copy)]
pub struct Cell(pub Option<BlockState>);

pub fn daylight(tick: u64) -> f32 {
    let angle = (tick % DAY_TICKS) as f32 * std::f32::consts::TAU / DAY_TICKS as f32;
    0.18 + 0.82 * angle.cos().max(0.0).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daylight_cycles_without_changing_geometry() {
        assert_eq!(daylight(0), daylight(DAY_TICKS));
        assert!((daylight(0) - 1.0).abs() < 0.001);
        assert!((daylight(DAY_TICKS / 2) - 0.18).abs() < 0.001);
        assert!(daylight(DAY_TICKS / 8) > daylight(DAY_TICKS / 4));
    }
}
