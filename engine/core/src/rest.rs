use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockPosition, DenseSection, Player, WORLD_DAY_TICKS, World,
    content::{self, STRAW_BED},
};

pub const BED_HEIGHT: f32 = 0.25;
pub(crate) const HOUR: u64 = WORLD_DAY_TICKS / 24;
const MAX_AWAKE: u32 = 36 * HOUR as u32;
const DIRECTIONS: [[i32; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SleepHours {
    Two,
    Four,
}

impl SleepHours {
    pub const fn ticks(self) -> u64 {
        (match self {
            Self::Two => 2,
            Self::Four => 4,
        }) * HOUR
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Bed {
    pub foot: BlockPosition,
    pub facing: u8,
}

impl Bed {
    pub fn toward(foot: BlockPosition, player: Player) -> Self {
        let [x, _, z] = player.direction();
        let facing = if x.abs() > z.abs() {
            if x > 0.0 { 1 } else { 3 }
        } else if z > 0.0 {
            2
        } else {
            0
        };
        Self { foot, facing }
    }

    pub fn from_part(position: BlockPosition, state: crate::BlockState) -> Option<Self> {
        let (facing, head) = content::straw_bed(state)?;
        let direction = DIRECTIONS[facing as usize];
        let foot = if head {
            position.checked_offset(direction.map(|n| -n))?
        } else {
            position
        };
        Some(Self {
            foot,
            facing: facing as u8,
        })
    }

    pub fn cells(self) -> Option<[BlockPosition; 2]> {
        let direction = *DIRECTIONS.get(usize::from(self.facing))?;
        Some([self.foot, self.foot.checked_offset(direction)?])
    }

    pub fn edits(self) -> Option<[crate::BlockEdit; 2]> {
        let [foot, head] = self.cells()?;
        let first = STRAW_BED + u32::from(self.facing) * 2;
        Some([
            crate::BlockEdit {
                position: foot,
                state: first,
            },
            crate::BlockEdit {
                position: head,
                state: first + 1,
            },
        ])
    }

    pub fn supported(self, world: &World<DenseSection>) -> bool {
        self.cells().is_some_and(|cells| {
            cells.into_iter().all(|cell| {
                cell.checked_offset([0, -1, 0])
                    .and_then(|position| world.block(position))
                    .is_some_and(|state| {
                        content::is_solid(state) && content::vertical_bounds(state)[1] == 1.0
                    })
                    && cell
                        .checked_offset([0, 1, 0])
                        .and_then(|position| world.block(position))
                        == Some(AIR)
            })
        })
    }

    pub fn intact(self, world: &World<DenseSection>) -> bool {
        self.edits().is_some_and(|edits| {
            edits
                .into_iter()
                .all(|part| world.block(part.position) == Some(part.state))
        }) && self.supported(world)
    }

    pub fn pose(self) -> Player {
        let [x, y, z] = self.foot.0;
        let facing = f32::from(self.facing) * std::f32::consts::FRAC_PI_2;
        Player {
            feet: [x as f32 + 0.5, y as f32 + BED_HEIGHT, z as f32 + 0.5],
            yaw: facing,
            pitch: 0.0,
            vertical_speed: 0.0,
            horizontal_motion: [0.0; 2],
            ice_inertia: false,
            jump_cooldown: 0,
            swimming: false,
            crouched: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SleepSession {
    bed: Bed,
    pub started_at: u64,
    pub wake_at: u64,
}

impl SleepSession {
    pub(crate) fn bed(self) -> Bed {
        self.bed
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Rest {
    pub awake_ticks: u32,
    pub sleep: Option<SleepSession>,
}

impl Rest {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn tiredness(&self) -> usize {
        let hours = u64::from(self.awake_ticks) / HOUR;
        if hours >= 28 {
            2
        } else {
            usize::from(hours >= 18)
        }
    }

    pub fn start(&mut self, tick: u64, bed: Bed, hours: SleepHours) -> Result<(), &'static str> {
        let wake_at = tick
            .checked_add(hours.ticks())
            .ok_or("The world clock cannot hold another sleep period")?;
        self.sleep = Some(SleepSession {
            bed,
            started_at: tick,
            wake_at,
        });
        Ok(())
    }

    pub fn advance(&mut self, next_tick: u64) {
        if let Some(sleep) = self.sleep {
            self.awake_ticks = self.awake_ticks.saturating_sub(9);
            if next_tick >= sleep.wake_at {
                self.sleep = None;
            }
        } else {
            self.awake_ticks = (self.awake_ticks + 1).min(MAX_AWAKE);
        }
    }

    pub fn valid(&self, tick: u64) -> bool {
        self.awake_ticks <= MAX_AWAKE
            && self.sleep.is_none_or(|sleep| {
                let duration = sleep.wake_at.checked_sub(sleep.started_at);
                sleep.bed.cells().is_some()
                    && sleep.started_at <= tick
                    && tick < sleep.wake_at
                    && (duration == Some(SleepHours::Two.ticks())
                        || duration == Some(SleepHours::Four.ticks()))
            })
    }
}
