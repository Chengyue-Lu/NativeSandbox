//! One board clock used by the real utensil, its lesson and the HUD.
use super::CutStyle;
use serde::{Deserialize, Serialize};

impl CutStyle {
    pub const DURATION_MS: u64 = 6500;
    pub const fn beats(self) -> &'static [u64] {
        match self {
            Self::Slice => &[1500, 3500, 5500],
            Self::Shred => &[1300, 2700, 4100, 5500],
            Self::Dice => &[1300, 2500, 4300, 5500],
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
        self.next_ms().is_some_and(|target| now > target + 1000)
    }
    pub(crate) fn strike(&mut self, now: u64) -> bool {
        let Some(target) = self.next_ms() else {
            return false;
        };
        let delta = now.abs_diff(target);
        if delta > 1000 {
            return false;
        }
        if delta <= 500 {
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
            let mut clock = CutRhythm::new(style, 3000, false);
            assert!(!clock.strike(clock.next_ms().unwrap() - 1001));
            while let Some(due) = clock.next_ms() {
                assert!(!clock.gold());
                assert!(clock.strike(due + 500));
            }
            assert!(clock.gold());
            assert_eq!(clock.finish_ms(), 9500);
            let mut ordinary = CutRhythm::new(style, 0, false);
            while let Some(due) = ordinary.next_ms() {
                assert!(!ordinary.missed(due + 1000));
                assert!(ordinary.missed(due + 1001));
                assert!(ordinary.strike(due + 1000));
            }
            assert!(!ordinary.gold());
            assert!(!CutRhythm::new(style, 0, true).gold());
        }
    }
}
