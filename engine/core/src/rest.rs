use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockPosition, DenseSection, Player, WORLD_DAY_TICKS, World,
    content::{self, STRAW_BED},
};

pub const BED_HEIGHT: f32 = 0.25;
pub const SLEEP_REAL_TIME: Duration = Duration::from_secs(5);
pub(crate) const SLEEP_METABOLISM_DIVISOR: u32 = 8;
pub(crate) const HOUR: u64 = WORLD_DAY_TICKS / 24;
const MAX_AWAKE: u32 = 36 * HOUR as u32;
const TIRED: u32 = 18 * HOUR as u32;
const EXHAUSTED: u32 = 28 * HOUR as u32;
const RECOVERY_RATE: u32 = 9;
pub(crate) const WELL_RESTED_TICKS: u64 = 6 * HOUR;
const DIRECTIONS: [[i32; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SleepHours {
    Two,
    Four,
    Six,
}

impl SleepHours {
    pub const fn hours(self) -> u8 {
        match self {
            Self::Two => 2,
            Self::Four => 4,
            Self::Six => 6,
        }
    }

    fn fatigue_floor(self, awake: u32) -> u32 {
        if self == Self::Two && awake >= EXHAUSTED {
            TIRED
        } else {
            0
        }
    }

    pub const fn ticks(self) -> u64 {
        self.hours() as u64 * HOUR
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
    #[serde(default)]
    fatigue_floor: u32,
}

impl SleepSession {
    pub fn elapsed_real_time(self, tick: u64) -> Duration {
        let span = self.wake_at - self.started_at;
        let elapsed = tick.saturating_sub(self.started_at).min(span);
        Duration::from_nanos(
            (SLEEP_REAL_TIME.as_nanos() * u128::from(elapsed) / u128::from(span)) as u64,
        )
    }

    pub(crate) fn tick_interval(self, tick: u64) -> Duration {
        self.elapsed_real_time(tick.saturating_add(1)) - self.elapsed_real_time(tick)
    }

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
        if self.awake_ticks >= EXHAUSTED {
            2
        } else {
            usize::from(self.awake_ticks >= TIRED)
        }
    }

    pub fn expected_relief(&self, hours: SleepHours) -> u32 {
        let possible = hours.ticks() as u32 * RECOVERY_RATE;
        self.awake_ticks
            .saturating_sub(hours.fatigue_floor(self.awake_ticks))
            .min(possible)
    }

    pub fn start(&mut self, tick: u64, bed: Bed, hours: SleepHours) -> Result<(), &'static str> {
        let wake_at = tick
            .checked_add(hours.ticks())
            .ok_or("The world clock cannot hold another sleep period")?;
        self.sleep = Some(SleepSession {
            bed,
            started_at: tick,
            wake_at,
            fatigue_floor: hours.fatigue_floor(self.awake_ticks),
        });
        Ok(())
    }

    pub fn advance(&mut self, next_tick: u64) -> bool {
        if let Some(sleep) = self.sleep {
            if next_tick <= sleep.started_at {
                return false;
            }
            self.awake_ticks = self
                .awake_ticks
                .saturating_sub(RECOVERY_RATE)
                .max(sleep.fatigue_floor);
            if next_tick >= sleep.wake_at {
                self.sleep = None;
                return sleep.wake_at - sleep.started_at == SleepHours::Six.ticks();
            }
        } else {
            self.awake_ticks = (self.awake_ticks + 1).min(MAX_AWAKE);
        }
        false
    }

    pub fn valid(&self, tick: u64) -> bool {
        self.awake_ticks <= MAX_AWAKE
            && self.sleep.is_none_or(|sleep| {
                let duration = sleep.wake_at.checked_sub(sleep.started_at);
                sleep.bed.cells().is_some()
                    && sleep.started_at <= tick
                    && tick < sleep.wake_at
                    && (sleep.fatigue_floor == 0
                        || sleep.fatigue_floor == TIRED
                            && duration == Some(SleepHours::Two.ticks()))
                    && [SleepHours::Two, SleepHours::Four, SleepHours::Six]
                        .into_iter()
                        .any(|hours| duration == Some(hours.ticks()))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_sleep_options_map_exactly_to_five_real_seconds() {
        for hours in [SleepHours::Two, SleepHours::Four, SleepHours::Six] {
            let mut rest = Rest::default();
            let start = 1234;
            rest.start(
                start,
                Bed {
                    foot: BlockPosition([0; 3]),
                    facing: 0,
                },
                hours,
            )
            .unwrap();
            let session = rest.sleep.unwrap();
            let time: Duration = (start..session.wake_at)
                .map(|tick| session.tick_interval(tick))
                .sum();
            assert_eq!(session.elapsed_real_time(start), Duration::ZERO);
            assert_eq!(
                session.elapsed_real_time(start + hours.ticks() / 2),
                Duration::from_millis(2500)
            );
            assert_eq!(time, Duration::from_secs(5));
        }
    }

    #[test]
    fn two_hours_can_leave_fatigue_four_clears_it_and_six_grants_a_bonus() {
        for (hours, final_level, bonus) in [
            (SleepHours::Two, 1, false),
            (SleepHours::Four, 0, false),
            (SleepHours::Six, 0, true),
        ] {
            let mut rest = Rest {
                awake_ticks: EXHAUSTED,
                sleep: None,
            };
            let relief = rest.expected_relief(hours);
            rest.start(
                0,
                Bed {
                    foot: BlockPosition([0, 0, 0]),
                    facing: 0,
                },
                hours,
            )
            .unwrap();
            for tick in 1..hours.ticks() {
                assert!(!rest.advance(tick));
            }
            assert_eq!(rest.advance(hours.ticks()), bonus);
            assert_eq!(rest.awake_ticks, EXHAUSTED - relief);
            assert_eq!(rest.tiredness(), final_level);
            assert_eq!(rest.sleep, None);
        }
    }
}
