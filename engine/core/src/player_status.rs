use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusKind {
    Preview,
    WaterborneIllness,
    Tired,
    Exhausted,
    Wet,
    Chilled,
    Warm,
    ColdIllness,
    Saturated,
    WellRested,
    Thirsty,
    Dehydrated,
    Malnourished,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct ActiveStatus {
    pub kind: StatusKind,
    pub remaining_ticks: Option<u64>,
}

/// Stable progress bits for the reading cards in the Start chapter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntroTopic {
    Basics = 0,
    Vitals = 1,
    Tired = 2,
    Exhausted = 3,
    Wet = 4,
    Chilled = 5,
    Warm = 6,
    ColdIllness = 7,
    WaterborneIllness = 8,
    Saturated = 9,
    WellRested = 10,
    Thirsty = 11,
    Dehydrated = 12,
    Malnourished = 13,
}

impl IntroTopic {
    pub const ALL: [Self; 14] = [
        Self::Basics,
        Self::Vitals,
        Self::Tired,
        Self::Exhausted,
        Self::Wet,
        Self::Chilled,
        Self::Warm,
        Self::ColdIllness,
        Self::WaterborneIllness,
        Self::Saturated,
        Self::WellRested,
        Self::Thirsty,
        Self::Dehydrated,
        Self::Malnourished,
    ];

    pub(crate) const fn bit(self) -> u16 {
        1 << self as u16
    }
}
