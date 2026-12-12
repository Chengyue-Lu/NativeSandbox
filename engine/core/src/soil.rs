use serde::{Deserialize, Serialize};

use crate::{BlockPosition, BlockState, CropKind, content::is_degraded_farmland};

pub(crate) const NATURAL: u8 = 3;
pub(crate) const RICH: u8 = 4;

/// Only non-natural sites are stored. Digging up a plot removes its moisture
/// timer but leaves the soil reserve at its original coordinates.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Fertility(Vec<(BlockPosition, u8)>);

impl Fertility {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn valid(&self) -> bool {
        self.0.windows(2).all(|pair| pair[0].0 < pair[1].0)
            && self
                .0
                .iter()
                .all(|&(_, value)| value <= RICH && value != NATURAL)
    }

    fn find(&self, at: BlockPosition) -> Result<usize, usize> {
        self.0.binary_search_by_key(&at, |&(position, _)| position)
    }

    pub(crate) fn rich_positions(&self) -> impl Iterator<Item = BlockPosition> + '_ {
        self.0
            .iter()
            .filter_map(|&(position, level)| (level == RICH).then_some(position))
    }

    pub(crate) fn get(&self, at: BlockPosition, state: BlockState) -> u8 {
        self.find(at).map_or_else(
            |_| {
                if is_degraded_farmland(state) {
                    0
                } else {
                    NATURAL
                }
            },
            |i| self.0[i].1,
        )
    }

    pub(crate) fn set(&mut self, at: BlockPosition, value: u8) {
        debug_assert!(value <= RICH);
        match (self.find(at), value) {
            (Ok(i), NATURAL) => {
                self.0.remove(i);
            }
            (Err(_), NATURAL) => {}
            (Ok(i), _) => self.0[i].1 = value,
            (Err(i), _) => self.0.insert(i, (at, value)),
        }
    }
}

/// Soil recovery depends on the amount that reached this crop, not the valve setting.
pub(crate) fn after_crop(current: u8, crop: CropKind, moisture: u8, dose: u16) -> u8 {
    let fertilized = match dose / crate::farmstead::mixing::LIQUID_UNIT {
        0 => current.saturating_sub(1),
        1 => current.min(NATURAL),
        2..=3 => current.max((current + 1).min(NATURAL)),
        _ => RICH,
    };
    if moisture >= 4 && matches!(crop, CropKind::Bean | CropKind::Soybean) {
        fertilized.max((current + 1).min(NATURAL))
    } else {
        fertilized
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actual_dose_sets_the_next_crop_and_legumes_replenish_only_moist_fields() {
        for (dose, expected) in [
            (0, [0, 0, 1, 2, 3]),
            (99, [0, 0, 1, 2, 3]),
            (100, [0, 1, 2, 3, 3]),
            (199, [0, 1, 2, 3, 3]),
            (200, [1, 2, 3, 3, 4]),
            (399, [1, 2, 3, 3, 4]),
            (400, [4, 4, 4, 4, 4]),
        ] {
            assert_eq!(
                [0, 1, 2, 3, 4].map(|level| after_crop(level, CropKind::Wheat, 7, dose)),
                expected
            );
        }
        for crop in [CropKind::Bean, CropKind::Soybean] {
            assert_eq!(after_crop(1, crop, 3, 0), 0);
            assert_eq!(after_crop(1, crop, 4, 0), 2);
            assert_eq!(after_crop(1, crop, 4, 200), 2);
            assert_eq!(after_crop(3, crop, 7, 100), 3);
            assert_eq!(after_crop(4, crop, 7, 200), 4);
            assert_eq!(after_crop(0, crop, 7, 400), 4);
        }
    }
}
