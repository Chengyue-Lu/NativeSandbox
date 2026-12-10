use serde::{Deserialize, Serialize};

use crate::{BlockPosition, BlockSample, DenseSection, Player, World, content::is_solid};

// Fixed-point coordinates keep saved and replayed positions exact.
const UNITS_PER_BLOCK: i64 = 4096;
const THROW_SPEED: f32 = 1.5 * UNITS_PER_BLOCK as f32;
const GRAVITY: i32 = 123; // Approximately 0.03 blocks per tick squared.
const DROP_GRAVITY: i32 = 164; // 0.04 blocks per tick squared.
const DROP_RADIUS: i64 = UNITS_PER_BLOCK / 8;
const DROP_REST_SPEED: i32 = 20;
const SPEED_LIMIT: i32 = 6 * UNITS_PER_BLOCK as i32;
const LIFETIME: u16 = 200;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Flight {
    Moving,
    Dropped(BlockPosition, u16),
    Gone,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Projectile {
    position: [i64; 3],
    velocity: [i32; 3],
    remaining_ticks: u16,
    lodged: Option<BlockPosition>,
    #[serde(
        default,
        alias = "previous_drop_position",
        skip_serializing_if = "Option::is_none"
    )]
    previous_position: Option<[i64; 3]>,
    #[serde(default)]
    ballistic: bool,
}

impl Projectile {
    pub(crate) fn launch(player: Player) -> Self {
        let position = player
            .eye()
            .map(|coordinate| (f64::from(coordinate) * UNITS_PER_BLOCK as f64).round() as i64);
        Self {
            position,
            velocity: player
                .direction()
                .map(|axis| (axis * THROW_SPEED).round() as i32),
            remaining_ticks: LIFETIME,
            lodged: None,
            previous_position: Some(position),
            ballistic: true,
        }
    }

    pub(crate) fn discard(player: Player) -> Self {
        let mut tossed = Self::launch(player);
        tossed.position[1] -= (0.3 * UNITS_PER_BLOCK as f32).round() as i64;
        tossed.previous_position = Some(tossed.position);
        tossed.velocity = player
            .direction()
            .map(|axis| (axis * 0.3 * UNITS_PER_BLOCK as f32).round() as i32);
        tossed.velocity[1] += (0.1 * UNITS_PER_BLOCK as f32).round() as i32;
        tossed
    }

    pub(crate) fn from_mined_block(block: BlockPosition, random: u64) -> Self {
        let position = std::array::from_fn(|axis| {
            let fraction = ((random >> (axis * 10)) & 1023) as i64;
            i64::from(block.0[axis]) * UNITS_PER_BLOCK + UNITS_PER_BLOCK / 4 + fraction * 2
        });
        let drift = |shift| {
            let fraction = ((random >> shift) & 1023_u64) as i32;
            (fraction - 512) * (UNITS_PER_BLOCK as i32 / 5) / 1024
        };
        Self {
            position,
            velocity: [drift(32), UNITS_PER_BLOCK as i32 / 5, drift(48)],
            remaining_ticks: LIFETIME,
            lodged: None,
            previous_position: Some(position),
            ballistic: false,
        }
    }

    pub(crate) fn from_block_face(block: BlockPosition, face: [i32; 3], random: u64) -> Self {
        let mut drop = Self::from_mined_block(block, random);
        for (axis, direction) in face.into_iter().enumerate() {
            if direction != 0 {
                let edge = i64::from(block.0[axis] + i32::from(direction > 0));
                drop.position[axis] =
                    edge * UNITS_PER_BLOCK + i64::from(direction) * (DROP_RADIUS + 1);
                drop.velocity[axis] = direction * (UNITS_PER_BLOCK as i32 / 8);
            }
        }
        drop.previous_position = Some(drop.position);
        drop
    }

    pub(crate) fn cell(&self) -> Option<BlockPosition> {
        block_at(self.position)
    }

    pub(crate) fn interpolation_origin(&self) -> [i64; 3] {
        self.previous_position.unwrap_or(self.position)
    }

    pub fn drawn_position(&self, fraction: f32) -> [f32; 3] {
        let previous = self.interpolation_origin();
        std::array::from_fn(|axis| {
            ((previous[axis] as f64
                + (self.position[axis] - previous[axis]) as f64 * f64::from(fraction))
                / UNITS_PER_BLOCK as f64) as f32
        })
    }

    pub fn position(&self) -> [f32; 3] {
        position_in_blocks(self.position)
    }

    pub fn lodged_in(&self) -> Option<BlockPosition> {
        self.lodged
    }

    pub(crate) fn valid(&self, world: &World<DenseSection>) -> bool {
        let Some(cell) = self.cell() else {
            return false;
        };
        (1..=LIFETIME).contains(&self.remaining_ticks)
            && self
                .velocity
                .iter()
                .all(|axis| axis.unsigned_abs() <= SPEED_LIMIT as u32)
            && world.sample(cell) != BlockSample::Outside
            && self.previous_position.is_none_or(|previous| {
                previous
                    .into_iter()
                    .zip(self.position)
                    .all(|(from, to)| from.abs_diff(to) <= SPEED_LIMIT as u64)
            })
            && self
                .lodged
                .is_none_or(|support| self.velocity == [0; 3] && support == cell)
    }

    pub(crate) fn tick(&mut self, world: &World<DenseSection>) -> Flight {
        // Legacy saves only had a previous position for drops spawned by mining.
        self.ballistic |= self.previous_position.is_none();
        self.previous_position = Some(self.position);
        self.remaining_ticks -= 1;
        if self.remaining_ticks == 0 {
            return Flight::Gone;
        }
        if !self.ballistic {
            return self.move_drop(world);
        }
        if let Some(cell) = self.lodged {
            return match world.sample(cell) {
                BlockSample::Resident(state) if is_solid(state) => {
                    open_side(world, cell, self.position)
                        .map_or(Flight::Moving, |at| dropped(at, self.position))
                }
                BlockSample::Resident(_) => dropped(cell, self.position),
                BlockSample::Unresident => Flight::Moving,
                BlockSample::Outside => Flight::Gone,
            };
        }
        match sweep(world, self.position, self.velocity) {
            Sweep::Clear => {
                for (position, velocity) in self.position.iter_mut().zip(self.velocity) {
                    *position += i64::from(velocity);
                }
                self.velocity = self.velocity.map(|axis| axis * 99 / 100);
                self.velocity[1] = (self.velocity[1] - GRAVITY).max(-SPEED_LIMIT);
                Flight::Moving
            }
            Sweep::Hit {
                cell,
                previous,
                time,
            } => {
                let contact = std::array::from_fn(|axis| {
                    self.position[axis] + (f64::from(self.velocity[axis]) * time).round() as i64
                });
                previous
                    .or_else(|| open_side(world, cell, contact))
                    .map_or(Flight::Gone, |at| dropped(at, contact))
            }
            Sweep::Unresident => Flight::Moving,
            Sweep::Outside => Flight::Gone,
        }
    }

    fn move_drop(&mut self, world: &World<DenseSection>) -> Flight {
        self.velocity[1] = (self.velocity[1] - DROP_GRAVITY).max(-SPEED_LIMIT);
        let mut feet = self.position;
        feet[1] -= DROP_RADIUS;
        let mut landed = false;
        for axis in [1, 0, 2] {
            let speed = self.velocity[axis];
            if speed == 0 {
                continue;
            }
            let mut motion = [0; 3];
            motion[axis] = speed;
            match sweep(world, feet, motion) {
                Sweep::Clear => feet[axis] += i64::from(speed),
                Sweep::Hit {
                    previous: Some(_),
                    time,
                    ..
                } => {
                    let distance = (f64::from(speed) * time).round() as i64;
                    feet[axis] += (distance.abs() - 1).max(0) * i64::from(speed.signum());
                    landed |= axis == 1 && speed < 0;
                    self.velocity[axis] = 0;
                }
                Sweep::Hit { cell, .. } => {
                    return open_side(world, cell, self.position)
                        .map_or(Flight::Gone, |at| dropped(at, self.position));
                }
                Sweep::Unresident | Sweep::Outside => self.velocity[axis] = 0,
            }
        }
        self.position = feet;
        self.position[1] += DROP_RADIUS;
        let friction = if landed { 59 } else { 98 };
        self.velocity[0] = self.velocity[0] * friction / 100;
        self.velocity[2] = self.velocity[2] * friction / 100;
        self.velocity[1] = self.velocity[1] * 98 / 100;
        if landed
            && self.velocity[0].abs().max(self.velocity[2].abs()) <= DROP_REST_SPEED
            && let Some(cell) = self.cell()
        {
            let scatter = [feet[0], feet[2]]
                .map(|value| (value.rem_euclid(UNITS_PER_BLOCK) * 256 / UNITS_PER_BLOCK) as u8);
            return Flight::Dropped(cell, u16::from_le_bytes(scatter));
        }
        Flight::Moving
    }
}

fn open_side(
    world: &World<DenseSection>,
    cell: BlockPosition,
    position: [i64; 3],
) -> Option<BlockPosition> {
    (0..3)
        .flat_map(|axis| [-1, 1].map(move |sign| (axis, sign)))
        .filter_map(|(axis, sign)| {
            let mut offset = [0; 3];
            offset[axis] = sign;
            let at = cell.checked_offset(offset)?;
            let edge = (i64::from(cell.0[axis]) + i64::from(sign > 0)) * UNITS_PER_BLOCK;
            matches!(world.sample(at), BlockSample::Resident(state) if !is_solid(state))
                .then_some(((position[axis] - edge).abs(), at))
        })
        .min_by_key(|&(distance, _)| distance)
        .map(|(_, at)| at)
}

fn dropped(cell: BlockPosition, point: [i64; 3]) -> Flight {
    let scatter = [0, 2].map(|axis| {
        let local = point[axis] - i64::from(cell.0[axis]) * UNITS_PER_BLOCK;
        // Loose stones fall clear of the contact face.
        (local * 256 / UNITS_PER_BLOCK).clamp(96, 159) as u8
    });
    Flight::Dropped(cell, u16::from_le_bytes(scatter))
}

pub(crate) fn position_in_blocks(position: [i64; 3]) -> [f32; 3] {
    position.map(|coordinate| (coordinate as f64 / UNITS_PER_BLOCK as f64) as f32)
}

pub(crate) fn valid_landing_origin(previous: [i64; 3], at: BlockPosition) -> bool {
    let reach = SPEED_LIMIT as u32 / UNITS_PER_BLOCK as u32 + 1;
    block_at(previous).is_some_and(|block| {
        block
            .0
            .into_iter()
            .zip(at.0)
            .all(|(from, to)| from.abs_diff(to) <= reach)
    })
}

fn block_at(position: [i64; 3]) -> Option<BlockPosition> {
    let [x, y, z] = position.map(|axis| i32::try_from(axis.div_euclid(UNITS_PER_BLOCK)).ok());
    Some(BlockPosition([x?, y?, z?]))
}

#[derive(Debug, PartialEq)]
enum Sweep {
    Clear,
    Hit {
        cell: BlockPosition,
        previous: Option<BlockPosition>,
        time: f64,
    },
    Unresident,
    Outside,
}

fn sweep(world: &World<DenseSection>, start: [i64; 3], velocity: [i32; 3]) -> Sweep {
    let Some(mut cell) = block_at(start) else {
        return Sweep::Outside;
    };
    let signs = velocity.map(i32::signum);
    let mut distance: [i64; 3] = std::array::from_fn(|axis| {
        let local = start[axis].rem_euclid(UNITS_PER_BLOCK);
        if signs[axis] > 0 {
            UNITS_PER_BLOCK - local
        } else {
            local
        }
    });
    let mut fraction = 0.0;
    let mut previous = None;
    loop {
        match world.sample(cell) {
            BlockSample::Resident(state) if is_solid(state) => {
                return Sweep::Hit {
                    cell,
                    previous,
                    time: fraction,
                };
            }
            BlockSample::Resident(_) => {}
            BlockSample::Unresident => return Sweep::Unresident,
            BlockSample::Outside => return Sweep::Outside,
        }
        let next = std::array::from_fn::<_, 3, _>(|axis| {
            if signs[axis] == 0 {
                f64::INFINITY
            } else {
                distance[axis] as f64 / f64::from(velocity[axis].unsigned_abs())
            }
        });
        fraction = next[0].min(next[1]).min(next[2]);
        if fraction > 1.0 {
            return Sweep::Clear;
        }
        previous = Some(cell);
        // Advance tied axes together when the segment passes exactly through an edge.
        for axis in 0..3 {
            if next[axis] == fraction {
                let Some(coordinate) = cell.0[axis].checked_add(signs[axis]) else {
                    return Sweep::Outside;
                };
                cell.0[axis] = coordinate;
                distance[axis] += UNITS_PER_BLOCK;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockEdit, WorldBounds, content::STONE};

    #[test]
    fn mined_drop_rises_from_the_block_and_settles_with_lateral_motion() {
        let block = BlockPosition([6, 3, 6]);
        let mut world = World::new([block.split().0]);
        let floor: Vec<_> = (0..16)
            .flat_map(|x| {
                (0..16).map(move |z| BlockEdit {
                    position: BlockPosition([x, 0, z]),
                    state: STONE,
                })
            })
            .collect();
        world.apply(&floor).unwrap();
        let mut flight = Projectile::from_mined_block(block, 0x1234_5678_abcd_ef98);
        let spawn = flight.position();
        assert!((3.25..3.75).contains(&spawn[1]));
        assert_eq!(flight.tick(&world), Flight::Moving);
        assert!(flight.position()[1] - spawn[1] > 0.15);
        assert_eq!(flight.drawn_position(0.0), spawn);
        assert_eq!(flight.drawn_position(1.0), flight.position());
        for _ in 0..40 {
            if let Flight::Dropped(at, scatter) = flight.tick(&world) {
                assert_eq!(at.0[1], 1);
                let [x, z] = scatter.to_le_bytes();
                assert!(flight.position()[0] != spawn[0] || flight.position()[2] != spawn[2]);
                assert!(
                    (at.0[0] as f32 + (f32::from(x) + 0.5) / 256.0 - flight.position()[0]).abs()
                        <= 0.002
                );
                assert!(
                    (at.0[2] as f32 + (f32::from(z) + 0.5) / 256.0 - flight.position()[2]).abs()
                        <= 0.002
                );
                return;
            }
        }
        panic!("mined drop never settled");
    }

    #[test]
    fn sweep_hits_the_first_solid_after_crossing_negative_section_boundary() {
        let start = [-1, 4, 5].map(|axis| axis * UNITS_PER_BLOCK + UNITS_PER_BLOCK / 2);
        let wall = BlockPosition([1, 4, 5]);
        let sections = [BlockPosition([-1, 4, 5]).split().0, wall.split().0];
        let mut world = World::new(sections);
        world
            .apply(&[BlockEdit {
                position: wall,
                state: STONE,
            }])
            .unwrap();
        let mut projectile = Projectile {
            position: start,
            velocity: [3 * UNITS_PER_BLOCK as i32, 0, 0],
            remaining_ticks: 3,
            lodged: None,
            previous_position: None,
            ballistic: false,
        };
        assert_eq!(
            projectile.tick(&world),
            Flight::Dropped(BlockPosition([0, 4, 5]), u16::from_le_bytes([159, 128])),
        );
        assert_eq!(projectile.lodged_in(), None);
    }

    #[test]
    fn saved_lodged_stone_recovers_to_the_impact_side() {
        let wall = BlockPosition([2, 4, 5]);
        let mut world = World::new([wall.split().0]);
        world
            .apply(&[BlockEdit {
                position: wall,
                state: STONE,
            }])
            .unwrap();
        let mut saved = Projectile {
            position: [8192, 18432, 22528],
            velocity: [0; 3],
            remaining_ticks: 120,
            lodged: Some(wall),
            previous_position: None,
            ballistic: false,
        };
        assert!(saved.valid(&world));
        assert_eq!(
            saved.tick(&world),
            Flight::Dropped(BlockPosition([1, 4, 5]), u16::from_le_bytes([159, 128])),
        );
    }

    #[test]
    fn sweep_distinguishes_waiting_for_data_from_leaving_the_world() {
        let bounds =
            WorldBounds::new(BlockPosition([-16, 0, 0]), BlockPosition([15, 15, 15])).unwrap();
        let left = BlockPosition([-1, 0, 0]).split().0;
        let world = World::with_bounds(bounds, [left]).unwrap();
        let start = [-1, 4, 5].map(|axis| axis * UNITS_PER_BLOCK + UNITS_PER_BLOCK / 2);
        let speed = (2 * UNITS_PER_BLOCK) as i32;
        assert_eq!(sweep(&world, start, [speed, 0, 0]), Sweep::Unresident);
        let edge = [-16, 4, 5].map(|axis| axis * UNITS_PER_BLOCK + UNITS_PER_BLOCK / 2);
        assert_eq!(sweep(&world, edge, [-speed, 0, 0]), Sweep::Outside);
    }
}
