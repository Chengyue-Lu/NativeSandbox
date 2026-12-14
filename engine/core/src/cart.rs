use std::collections::BTreeMap;
use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockPosition, DenseSection, HorizontalFacing, Player, RayHit, World,
    content::{Stack, is_solid, replaceable_vegetation, vertical_bounds},
    player::aim_at_shape,
};

pub const CART_SLOTS: usize = 18;
const POSITION_SCALE: f32 = 256.0;
const ANGLE_SCALE: f32 = 65_536.0;
const HITCH_DISTANCE: f32 = 2.2;
const WHEEL_RADIUS: f32 = 5.0 / 16.0;
const SPEED: f32 = 0.23;
const HALF_WIDTH: f32 = 7.0 / 16.0;
const HALF_LENGTH: f32 = 15.0 / 16.0;
const HEIGHT: f32 = 0.75;
const REACH: f32 = 5.0;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Pose {
    center: [i64; 3],
    yaw: u16,
    wheel_turn: u16,
}

impl Pose {
    fn new(center: [f32; 3], yaw: f32) -> Self {
        Self {
            center: center.map(|value| (value * POSITION_SCALE).round() as i64),
            yaw: angle_units(yaw),
            wheel_turn: 0,
        }
    }

    fn center(self) -> [f32; 3] {
        self.center.map(|value| value as f32 / POSITION_SCALE)
    }

    fn heading(self) -> [f32; 2] {
        let (sine, cosine) = radians(self.yaw).sin_cos();
        [-sine, -cosine]
    }

    fn extents(self) -> [f32; 2] {
        let [x, z] = self.heading();
        [
            z.abs() * HALF_WIDTH + x.abs() * HALF_LENGTH,
            x.abs() * HALF_WIDTH + z.abs() * HALF_LENGTH,
        ]
    }

    fn cell(self) -> BlockPosition {
        BlockPosition(
            self.center
                .map(|value| value.div_euclid(POSITION_SCALE as i64) as i32),
        )
    }

    fn overlaps(self, other: Self) -> bool {
        let center = self.center();
        let other_center = other.center();
        if (center[1] - other_center[1]).abs() >= HEIGHT {
            return false;
        }
        let extent = self.extents();
        let other_extent = other.extents();
        [0, 2].into_iter().enumerate().all(|(axis, dimension)| {
            (center[dimension] - other_center[dimension]).abs() < extent[axis] + other_extent[axis]
        })
    }

    fn overlaps_player(self, player: Player) -> bool {
        let cell = self.cell();
        let [x, y, z] = std::array::from_fn(|axis| self.center()[axis] - cell.0[axis] as f32);
        let [width, length] = self.extents();
        player.overlaps_shape(
            cell,
            [
                [x - width, y, z - length],
                [x + width, y + HEIGHT, z + length],
            ],
        )
    }

    fn can_occupy(self, world: &World<DenseSection>) -> bool {
        let [x, y, z] = self.center();
        let [width, length] = self.extents();
        let [front_x, front_z] = self.heading();
        let y = y.floor() as i32;
        let supports = |at: BlockPosition| {
            at.checked_offset([0, -1, 0])
                .and_then(|below| world.block(below))
                .is_some_and(|state| is_solid(state) && vertical_bounds(state)[1] == 1.0)
        };
        ((x - width).floor() as i32..(x + width).ceil() as i32)
            .flat_map(|bx| {
                ((z - length).floor() as i32..(z + length).ceil() as i32).map(move |bz| (bx, bz))
            })
            .all(|(bx, bz)| {
                // Test the rotated footprint as well as the world-aligned extents.
                let dx = bx as f32 + 0.5 - x;
                let dz = bz as f32 + 0.5 - z;
                let projected_cell = (front_x.abs() + front_z.abs()) * 0.5;
                if (dx * front_x + dz * front_z).abs() >= HALF_LENGTH + projected_cell
                    || (dx * front_z - dz * front_x).abs() >= HALF_WIDTH + projected_cell
                {
                    return true;
                }
                let at = BlockPosition([bx, y, bz]);
                world
                    .block(at)
                    .is_some_and(|state| state == AIR || replaceable_vegetation(state))
                    && world.fluid_at(at).is_none()
                    && supports(at)
            })
    }

    fn reaches(self, player: Player) -> bool {
        let center = self.center();
        let [dx, dy, dz] = std::array::from_fn(|axis| player.eye()[axis] - center[axis]);
        let [front_x, front_z] = self.heading();
        let dist = [
            dx * -front_z + dz * front_x,
            dy,
            -dx * front_x - dz * front_z,
        ];
        dist.into_iter()
            .zip([
                (-HALF_WIDTH, HALF_WIDTH),
                (0.0, HEIGHT),
                (-HALF_LENGTH, HALF_LENGTH),
            ])
            .map(|(offset, (lo, hi))| (offset - offset.clamp(lo, hi)).powi(2))
            .sum::<f32>()
            <= REACH.powi(2)
    }

    fn ray(self, eye: [f32; 3], direction: [f32; 3]) -> Option<f32> {
        let center = self.center();
        let [front_x, front_z] = self.heading();
        let local =
            |[x, y, z]: [f32; 3]| [-front_z * x + front_x * z, y, -front_x * x - front_z * z];
        aim_at_shape(
            local(std::array::from_fn(|axis| eye[axis] - center[axis])),
            local(direction),
            [-HALF_WIDTH, 0.0, -HALF_LENGTH],
            [HALF_WIDTH, HEIGHT, HALF_LENGTH],
        )
        .map(|(depth, _)| depth)
    }

    fn valid(self) -> bool {
        self.center
            .iter()
            .all(|&at| i32::try_from(at.div_euclid(POSITION_SCALE as i64)).is_ok())
            && self.center[1].rem_euclid(POSITION_SCALE as i64) == 0
    }
}

fn angle_units(angle: f32) -> u16 {
    (angle.rem_euclid(TAU) * ANGLE_SCALE / TAU).round() as u32 as u16
}

fn radians(units: u16) -> f32 {
    f32::from(units) * TAU / ANGLE_SCALE
}

fn angle_between(before: u16, after: u16, blend: f32) -> f32 {
    let delta = after.wrapping_sub(before) as i16;
    radians(before) + (f32::from(delta) * blend) * TAU / ANGLE_SCALE
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WoodenCart {
    pose: Pose,
    previous: Pose,
    cargo: [Option<Stack>; CART_SLOTS],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    loaded_at: Option<Pose>,
}

impl WoodenCart {
    pub fn cell(&self) -> BlockPosition {
        self.pose.cell()
    }

    pub fn render_pose(&self, blend: f32) -> ([f32; 3], f32, f32) {
        let before = self.previous.center();
        let after = self.pose.center();
        (
            std::array::from_fn(|axis| before[axis] + (after[axis] - before[axis]) * blend),
            angle_between(self.previous.yaw, self.pose.yaw, blend),
            angle_between(self.previous.wheel_turn, self.pose.wheel_turn, blend),
        )
    }

    pub fn cargo(&self) -> &[Option<Stack>; CART_SLOTS] {
        &self.cargo
    }

    pub(crate) fn cargo_mut(&mut self) -> &mut [Option<Stack>; CART_SLOTS] {
        &mut self.cargo
    }

    pub(crate) fn load_count(&self) -> u32 {
        self.cargo
            .iter()
            .flatten()
            .map(|stack| u32::from(stack.count))
            .sum()
    }

    pub(crate) fn record_loading(&mut self, before: u32) -> bool {
        let after = self.load_count();
        if before == 0 && after != 0 {
            self.loaded_at = Some(self.pose);
        }
        let hauled = after < before
            && self.loaded_at.is_some_and(|start| {
                let center = self.pose.center();
                let origin = start.center();
                (center[0] - origin[0]).hypot(center[2] - origin[2]) >= 4.0
            });
        if after == 0 {
            self.loaded_at = None;
        }
        hauled
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Carts {
    carts: BTreeMap<u64, WoodenCart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    towing: Option<u64>,
    #[serde(skip)]
    open: Option<u64>,
}

impl Carts {
    pub(crate) fn is_empty(&self) -> bool {
        self.carts.is_empty()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (u64, &WoodenCart)> {
        self.carts.iter().map(|(&id, cart)| (id, cart))
    }

    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut WoodenCart> {
        self.carts.values_mut()
    }

    pub(crate) fn towing(&self) -> Option<u64> {
        self.towing
    }

    pub(crate) fn towing_cell(&self) -> Option<BlockPosition> {
        self.towing
            .and_then(|id| self.carts.get(&id))
            .map(WoodenCart::cell)
    }

    pub(crate) fn towing_cargo(&mut self) -> Option<&mut [Option<Stack>; CART_SLOTS]> {
        self.towing
            .and_then(|id| self.carts.get_mut(&id))
            .map(WoodenCart::cargo_mut)
    }

    pub(crate) fn slots(&self, id: u64) -> Option<&[Option<Stack>]> {
        self.carts.get(&id).map(|cart| cart.cargo().as_slice())
    }

    pub(crate) fn place(
        &mut self,
        player: Player,
        hit: RayHit,
        world: &World<DenseSection>,
    ) -> Result<BlockPosition, &'static str> {
        let foot = hit
            .block
            .checked_offset(hit.face)
            .ok_or("木车超出世界范围")?;
        if hit.face != [0, 1, 0] {
            return Err("木车需要放在平整地面上");
        }
        let center = [
            foot.0[0] as f32 + 0.5,
            foot.0[1] as f32,
            foot.0[2] as f32 + 0.5,
        ];
        let facing = HorizontalFacing::facing_player(std::array::from_fn(|axis| {
            center[axis] - player.feet[axis]
        }));
        let [x, _, z] = facing.front();
        let center = [
            center[0] - x as f32 * 0.5,
            center[1],
            center[2] - z as f32 * 0.5,
        ];
        let pose = Pose::new(center, (-(x as f32)).atan2(-(z as f32)));
        if !pose.can_occupy(world)
            || pose.overlaps_player(player)
            || self.carts.values().any(|cart| pose.overlaps(cart.pose))
        {
            return Err("木车需要两格空旷、齐平的实地");
        }
        let id = self
            .carts
            .last_key_value()
            .map_or(Some(1), |(&last, _)| last.checked_add(1))
            .ok_or("木车编号超出范围")?;
        self.carts.insert(
            id,
            WoodenCart {
                pose,
                previous: pose,
                cargo: [None; CART_SLOTS],
                loaded_at: None,
            },
        );
        Ok(foot)
    }

    pub(crate) fn target(
        &self,
        player: Player,
        world: &World<DenseSection>,
        terrain: Option<RayHit>,
    ) -> Option<u64> {
        let eye = player.eye();
        let ray = player.direction();
        let depth = terrain
            .and_then(|hit| {
                let local_eye = std::array::from_fn(|axis| eye[axis] - hit.block.0[axis] as f32);
                aim_at_shape(local_eye, ray, hit.selection[0], hit.selection[1])
                    .map(|(depth, _)| depth)
            })
            .unwrap_or(REACH)
            .min(REACH);
        self.iter()
            .filter(|(_, cart)| world.block(cart.cell()).is_some())
            .filter_map(|(id, cart)| {
                cart.pose
                    .ray(eye, ray)
                    .filter(|&hit| hit < depth)
                    .map(|hit| (id, hit))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(id, _)| id)
    }

    pub(crate) fn toggle(&mut self, id: u64) -> Result<&'static str, &'static str> {
        if self.towing == Some(id) {
            self.detach();
            Ok("已停好木车")
        } else if self.towing.is_some() {
            Err("先停好正在牵引的木车")
        } else {
            self.open = None;
            self.towing = Some(id);
            Ok("开始牵引木车")
        }
    }

    pub(crate) fn open(&mut self, id: u64) -> Result<(), &'static str> {
        if self.towing == Some(id) {
            return Err("停好木车再装卸");
        }
        self.open = Some(id);
        Ok(())
    }

    pub(crate) fn opened(&mut self, id: u64, player: Player) -> Option<&mut WoodenCart> {
        if self.open != Some(id) || self.towing == Some(id) {
            return None;
        }
        self.carts
            .get_mut(&id)
            .filter(|cart| cart.pose.reaches(player))
    }

    pub(crate) fn can_pack(&self, id: u64) -> Result<(), &'static str> {
        let cart = self.carts.get(&id).ok_or("找不到木车")?;
        if self.towing == Some(id) || cart.load_count() > 0 {
            return Err("停稳并卸完货才能收回木车");
        }
        Ok(())
    }

    pub(crate) fn remove(&mut self, id: u64) {
        self.carts.remove(&id);
        if self.open == Some(id) {
            self.open = None;
        }
    }

    pub(crate) fn close(&mut self) {
        self.open = None;
    }

    pub(crate) fn detach(&mut self) {
        if let Some(cart) = self.towing.take().and_then(|id| self.carts.get_mut(&id)) {
            cart.previous = cart.pose;
        }
    }

    pub(crate) fn advance(&mut self, player: Player, world: &World<DenseSection>) {
        let Some(id) = self.towing else { return };
        let pose = self.carts[&id].pose;
        let center = pose.center();
        let [dx, dy, dz] = std::array::from_fn(|axis| player.feet[axis] - center[axis]);
        let distance = dx.hypot(dz);
        if distance > 8.0 || dy.abs() > 2.5 {
            self.detach();
            return;
        }
        let floor = pose
            .cell()
            .checked_offset([0, -1, 0])
            .and_then(|at| world.block(at));
        let speed = if floor.is_some_and(crate::content::is_paved_road) {
            SPEED * crate::player::PAVING_SPEED
        } else {
            SPEED
        };
        let step = (distance - HITCH_DISTANCE).clamp(0.0, speed);
        let mut next = pose;
        if step >= 1.0 / POSITION_SCALE {
            let candidate = Pose::new(
                [
                    center[0] + dx / distance * step,
                    center[1],
                    center[2] + dz / distance * step,
                ],
                (-dx).atan2(-dz),
            );
            if candidate.can_occupy(world)
                && !self
                    .iter()
                    .any(|(other, cart)| other != id && candidate.overlaps(cart.pose))
            {
                let moved = candidate.center();
                let delta = (moved[0] - center[0]).hypot(moved[2] - center[2]);
                next = candidate;
                next.wheel_turn = pose
                    .wheel_turn
                    .wrapping_add(angle_units(delta / WHEEL_RADIUS));
            }
        }
        let cart = self.carts.get_mut(&id).expect("attached cart");
        cart.previous = pose;
        cart.pose = next;
    }

    pub(crate) fn valid(&self) -> bool {
        self.towing.is_none_or(|id| self.carts.contains_key(&id))
            && self.carts.iter().all(|(&id, cart)| {
                id != 0
                    && cart.pose.valid()
                    && cart.previous.valid()
                    && cart.loaded_at.is_none_or(Pose::valid)
                    && cart.cargo.iter().flatten().all(|stack| stack.valid())
            })
    }
}
