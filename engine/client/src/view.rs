use std::time::{Duration, Instant};

use engine_core::{
    BlockPosition, BlockSample, DenseSection, Player, SECTION_EDGE, SectionPosition, World, content,
};
use glam::{Mat4, Vec3, Vec4};

pub const DEFAULT_RADIUS: u32 = 12;
pub const MAX_RADIUS: u32 = 32;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Perspective {
    #[default]
    First,
    Rear,
    Front,
}

impl Perspective {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "first" => Some(Self::First),
            "rear" => Some(Self::Rear),
            "front" => Some(Self::Front),
            _ => None,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::First => Self::Rear,
            Self::Rear => Self::Front,
            Self::Front => Self::First,
        }
    }

    pub fn camera(self, player: Player, world: &World<DenseSection>) -> Player {
        if self == Self::First {
            return player;
        }
        let mut camera = player;
        if self == Self::Front {
            camera.yaw += std::f32::consts::PI;
            camera.pitch = -camera.pitch;
        }
        let eye = Vec3::from_slice(&player.eye());
        let away = -Vec3::from_slice(&camera.direction());
        let distance = camera_clearance(world, eye, away);
        camera.feet = (Vec3::from_slice(&player.feet) + away * distance).to_array();
        camera
    }
}

fn camera_clearance(world: &World<DenseSection>, eye: Vec3, away: Vec3) -> f32 {
    const DISTANCE: f32 = 4.0;
    const PADDING: f32 = 0.12;
    let end = eye + away * DISTANCE;
    let low = (eye.min(end) - Vec3::splat(PADDING)).floor().as_ivec3();
    let high = (eye.max(end) + Vec3::splat(PADDING)).floor().as_ivec3();
    let mut distance = DISTANCE;
    for x in low.x..=high.x {
        for y in low.y..=high.y {
            for z in low.z..=high.z {
                let bounds = match world.sample(BlockPosition([x, y, z])) {
                    BlockSample::Resident(state) if content::is_solid(state) => {
                        content::vertical_bounds(state)
                    }
                    BlockSample::Unresident => [0.0, 1.0],
                    _ => continue,
                };
                let base = Vec3::new(x as f32, y as f32, z as f32);
                let min = base + Vec3::new(0.0, bounds[0], 0.0) - PADDING;
                let max = base + Vec3::new(1.0, bounds[1], 1.0) + PADDING;
                if let Some(hit) = ray_box_distance(eye, away, min, max) {
                    distance = distance.min(hit);
                }
            }
        }
    }
    distance
}

fn ray_box_distance(origin: Vec3, direction: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut near = 0.0_f32;
    let mut far = f32::INFINITY;
    for axis in 0..3 {
        if direction[axis].abs() < 1e-6 {
            if !(min[axis]..=max[axis]).contains(&origin[axis]) {
                return None;
            }
            continue;
        }
        let a = (min[axis] - origin[axis]) / direction[axis];
        let b = (max[axis] - origin[axis]) / direction[axis];
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (near <= far).then_some(near)
}

pub fn parse_radius(value: &str) -> Option<u32> {
    value
        .parse::<u32>()
        .ok()
        .filter(|&radius| radius <= MAX_RADIUS)
}

pub fn interpolate_yaw(from: f32, to: f32, fraction: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let delta = (to - from + PI).rem_euclid(TAU) - PI;
    from + delta * fraction
}

#[derive(Clone, Copy)]
pub struct StepCamera {
    started: Instant,
    rise: f32,
    initial_lag: f32,
}

impl StepCamera {
    const DURATION: Duration = Duration::from_millis(100);

    pub fn start(now: Instant, rise: f32, previous: Option<Self>) -> Self {
        Self {
            started: now,
            rise,
            initial_lag: rise + previous.map_or(0.0, |step| step.lag(now)),
        }
    }

    fn lag(self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.started).as_secs_f32()
            / Self::DURATION.as_secs_f32())
        .min(1.0);
        self.initial_lag * (1.0 - t * t * (3.0 - 2.0 * t))
    }

    pub fn height_offset(self, now: Instant, tick: Instant, blend: f32) -> f32 {
        let interpolated_lag = if self.started == tick {
            self.rise * (1.0 - blend)
        } else {
            0.0
        };
        interpolated_lag - self.lag(now)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Interest {
    pub center: [i32; 2],
    pub radius: u32,
}

impl Interest {
    pub fn around(player: Player, radius: u32) -> Self {
        let eye = BlockPosition(player.eye().map(|coordinate| coordinate.floor() as i32));
        let [x, _, z] = eye.split().0.coordinates();
        Self {
            center: [x, z],
            radius,
        }
    }

    pub fn priority(self, section: SectionPosition) -> (u32, u32, SectionPosition) {
        let [x, _, z] = section.coordinates();
        let [cx, cz] = self.center;
        let [dx, dz] = [x.abs_diff(cx), z.abs_diff(cz)];
        (dx.max(dz), dx.saturating_add(dz), section)
    }

    pub fn includes(self, section: SectionPosition) -> bool {
        self.priority(section).0 <= self.radius
    }

    pub fn keeps(self, section: SectionPosition) -> bool {
        self.priority(section).0 <= self.radius + 1
    }
}

#[derive(Clone, Copy)]
pub struct DistanceFog {
    pub eye: [f32; 3],
    pub start: f32,
    pub end: f32,
}

impl DistanceFog {
    pub fn new(eye: [f32; 3], radius: u32) -> Self {
        let end = (radius * SECTION_EDGE as u32) as f32;
        Self {
            eye,
            start: end - (end * 0.25).clamp(8.0, 64.0).min(end),
            end,
        }
    }

    pub fn includes(self, section: SectionPosition) -> bool {
        if self.end == 0.0 {
            return true;
        }
        let min = section.origin().0;
        let nearest = |axis: usize| {
            let lower = min[axis] as f32;
            let upper = lower + SECTION_EDGE as f32;
            self.eye[axis] - self.eye[axis].clamp(lower, upper)
        };
        let (x, z) = (nearest(0), nearest(2));
        x * x + z * z < self.end * self.end
    }
}

pub struct Frustum([Vec4; 6]);

impl Frustum {
    pub fn new(projection_view: Mat4) -> Self {
        let rows = projection_view.transpose();
        let (x, y, z, w) = (rows.x_axis, rows.y_axis, rows.z_axis, rows.w_axis);
        Self([w + x, w - x, w + y, w - y, z, w - z])
    }

    pub fn includes(&self, section: SectionPosition) -> bool {
        let min = section.origin().0.map(|v| v as f32);
        let edge = SECTION_EDGE as f32;
        self.includes_bounds(min, min.map(|axis| axis + edge))
    }

    pub fn includes_bounds(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        self.0.iter().all(|plane| {
            let corner = Vec4::new(
                if plane.x > 0.0 { max[0] } else { min[0] },
                if plane.y > 0.0 { max[1] } else { min[1] },
                if plane.z > 0.0 { max[2] } else { min[2] },
                1.0,
            );
            plane.dot(corner) >= 0.0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn rear_camera_stays_in_front_of_a_wall_and_front_camera_faces_the_player() {
        let mut snapshot = engine_core::Game::courtyard().snapshot();
        snapshot
            .sections
            .values_mut()
            .for_each(|cells| cells.fill(engine_core::AIR));
        snapshot.relays.clear();
        let mut player = snapshot.player;
        player.feet = [8.5, 1.0, 7.5];
        player.yaw = 0.0;
        player.pitch = 0.0;
        snapshot.player = player;
        let (section, index) = BlockPosition([8, 2, 9]).split();
        snapshot.sections.get_mut(&section).unwrap()[index.offset()] = engine_core::content::STONE;
        let world = engine_core::Game::restore(snapshot).unwrap();
        let rear = Perspective::Rear.camera(player, world.world());
        let front = Perspective::Front.camera(player, world.world());
        assert!((rear.eye()[2] - 8.88).abs() < 1e-5);
        assert!((front.eye()[2] - 3.5).abs() < 1e-5);
        assert!(front.direction()[2] > 0.99);
        assert_eq!(Perspective::Front.next(), Perspective::First);
    }

    #[test]
    fn frustum_culls_behind_the_camera_and_keeps_a_crossing_section() {
        let eye = Vec3::new(8.0, 8.0, 8.0);
        let projection = Mat4::perspective_rh(1.1, 1.0, 0.06, 80.0);
        let view = Mat4::look_at_rh(eye, eye - Vec3::Z, Vec3::Y);
        let frustum = Frustum::new(projection * view);
        assert!(frustum.includes(SectionPosition::new([0, 0, 0]).unwrap()));
        assert!(frustum.includes(SectionPosition::new([0, 0, -1]).unwrap()));
        assert!(!frustum.includes(SectionPosition::new([0, 0, 1]).unwrap()));
    }

    #[test]
    fn yaw_interpolates_across_the_short_arc() {
        let halfway = interpolate_yaw(std::f32::consts::TAU - 0.1, 0.1, 0.5);
        assert!((halfway - std::f32::consts::TAU).abs() < 0.001);
    }

    #[test]
    fn stepping_camera_finishes_over_two_ticks_and_continues_a_second_step() {
        let start = Instant::now();
        let step = StepCamera::start(start, 0.5, None);
        let halfway = start + Duration::from_millis(50);
        let end = start + Duration::from_millis(100);
        assert_eq!(1.0 + step.height_offset(start, start, 0.0), 1.0);
        assert_eq!(1.5 + step.height_offset(halfway, halfway, 0.0), 1.25);
        assert_eq!(1.5 + step.height_offset(end, end, 0.0), 1.5);
        let second = StepCamera::start(halfway, 0.5, Some(step));
        assert_eq!(1.5 + second.height_offset(halfway, halfway, 0.0), 1.25);
        assert_eq!(2.0 + second.height_offset(end, end, 0.0), 1.625);
    }

    #[test]
    fn distance_fog_finishes_before_a_section_leaves_render_interest() {
        let section = |x, z| SectionPosition::new([x, 0, z]).unwrap();
        for x in [-16.0, -0.01, 0.0, 8.0, 15.99, 16.0] {
            let eye = [x, 8.0, 2.5];
            let center = (x / SECTION_EDGE as f32).floor() as i32;
            let fog = DistanceFog::new(eye, 4);
            assert_eq!([fog.start, fog.end], [48.0, 64.0]);
            assert!(fog.includes(section(center + 3, 0)));
            assert!(!fog.includes(section(center + 5, 0)));
            assert!(!fog.includes(section(center - 5, 0)));
        }
    }
}
