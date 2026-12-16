//! One board clock used by the real utensil, its lesson and the HUD.
use super::CutStyle;
use serde::{Deserialize, Serialize};

impl CutStyle {
    pub const DURATION_MS: u64 = 4000;
    pub const fn beats(self) -> &'static [u64] {
        match self {
            Self::Slice => &[900, 2100, 3300],
            Self::Shred => &[900, 1700, 2500, 3300],
            Self::Dice => &[900, 1550, 2650, 3300],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutRhythm {
    pub style: CutStyle,
    pub start_ms: u64,
    pub assisted: bool,
    pub hits: u8,
    pub gold_mask: u8,
}
impl CutRhythm {
    // The kitchen's other timing windows are independent of the knife.
    pub const GOLD_MS: u64 = 150;
    pub const HIT_MS: u64 = 300;

    pub(crate) fn new(style: CutStyle, start_ms: u64, assisted: bool) -> Self {
        Self {
            style,
            start_ms,
            assisted,
            hits: 0,
            gold_mask: 0,
        }
    }
    pub fn next_ms(self) -> Option<u64> {
        (!self.assisted)
            .then(|| {
                self.style
                    .beats()
                    .get(self.hits as usize)
                    .map(|b| self.start_ms + b)
            })
            .flatten()
    }
    pub fn finish_ms(self) -> u64 {
        self.start_ms + CutStyle::DURATION_MS
    }
    pub(crate) fn missed(self, now: u64) -> bool {
        self.next_ms()
            .is_some_and(|target| now > target + Self::HIT_MS)
    }
    pub(crate) fn strike(&mut self, now: u64) -> bool {
        let Some(target) = self.next_ms() else {
            return false;
        };
        let delta = now.abs_diff(target);
        if delta > Self::HIT_MS {
            return false;
        }
        if delta <= Self::GOLD_MS {
            self.gold_mask |= 1 << self.hits;
        }
        self.hits += 1;
        true
    }
    pub(crate) fn gold(self) -> bool {
        !self.assisted && self.gold_mask.count_ones() as usize == self.style.beats().len()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cut_windows_are_inclusive_and_a_partial_combo_never_counts() {
        for style in CutStyle::ALL {
            assert!(
                style
                    .beats()
                    .windows(2)
                    .all(|w| w[1] - w[0] > 2 * CutRhythm::HIT_MS)
            );
            assert!(style.beats().last().unwrap() + CutRhythm::HIT_MS <= CutStyle::DURATION_MS);
            for (offset, hit, gold) in [
                (-301, false, false),
                (-300, true, false),
                (-151, true, false),
                (-150, true, true),
                (0, true, true),
                (150, true, true),
                (151, true, false),
                (300, true, false),
                (301, false, false),
            ] {
                let mut clock = CutRhythm::new(style, 3000, false);
                assert_eq!(clock.finish_ms(), 7000);
                while let Some(due) = clock.next_ms() {
                    assert!(!clock.gold());
                    assert!(!clock.missed(due + 300));
                    assert!(clock.missed(due + 301));
                    assert_eq!(clock.strike(due.saturating_add_signed(offset)), hit);
                    if !hit {
                        break;
                    }
                }
                assert_eq!(clock.gold(), gold);
            }
            assert!(!CutRhythm::new(style, 0, true).gold());
        }
    }
}
