use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusKind {
    Preview,
    WaterborneIllness,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct ActiveStatus {
    pub kind: StatusKind,
    pub remaining_ticks: Option<u64>,
}
