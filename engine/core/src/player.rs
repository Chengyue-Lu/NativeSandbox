use crate::{
    AIR, BlockPosition, BlockSample, BlockState, DenseSection, Survival, TICK_INTERVAL, World,
    content::{
        CAMPFIRE_RACK, CAMPFIRE_RACK_LIT, FIRE, FluidKind, ICE, SPRING, default_crop_stage,
        is_flow, is_solid, selection_bounds, vertical_bounds,
    },
    fire::FireShape,
};

const HALF_WIDTH: f32 = 0.28;
const HEIGHT: f32 = 1.72;
const EYE_HEIGHT: f32 = 1.54;
const SWIM_HEIGHT: f32 = 0.6;
const SWIM_EYE_HEIGHT: f32 = 0.4;
pub(crate) const JUMP_DISPLACEMENT: f32 = 0.42;
pub(crate) const SATURATED_JUMP_SCALE: f32 = 1.05;
pub(crate) const JUMP_COOLDOWN: u8 = 10;
const GRAVITY_PER_TICK: f32 = 0.08;
const VERTICAL_DRAG: f32 = 0.98;
const AIR_DRAG: f32 = 0.91;
const GROUND_FRICTION: f32 = 0.6;
const ICE_FRICTION: f32 = 0.98;
const GROUND_DRAG: f32 = GROUND_FRICTION * AIR_DRAG;
const ICE_DRAG: f32 = ICE_FRICTION * AIR_DRAG;
const STOP_SPEED: f32 = 0.003;
const GROUND_PROBE: f32 = 0.015;
const FRICTION_PROBE: f32 = 0.500001;
const STEP_HEIGHT: f32 = 0.6;
pub(crate) const PAVING_SPEED: f32 = 1.10;

#[derive(Default)]
pub(crate) struct Movement {
    pub step_up: f32,
    pub jumped: bool,
    pub sprinting: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    pub feet: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub vertical_speed: f32,
    /// Horizontal displacement in blocks per tick, carried between moves.
    pub horizontal_motion: [f32; 2],
    /// Keep surface momentum until it settles after leaving ice.
    pub ice_inertia: bool,
    pub jump_cooldown: u8,
    pub crouched: bool,
    pub swimming: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    pub forward: f32,
    pub right: f32,
    pub look: [f32; 2],
    pub jump: bool,
    pub sprint: bool,
    pub sneak: bool,
    pub held_slot: Option<usize>,
    pub use_held: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    pub block: BlockPosition,
    pub face: [i32; 3],
    pub selection: [[f32; 3]; 2],
}

#[derive(Clone, Copy)]
enum TargetWater {
    Accessible,
    ExposedSource,
}

impl Player {
    pub fn eye(self) -> [f32; 3] {
        let height = if self.swimming {
            SWIM_EYE_HEIGHT
        } else if self.crouched {
            1.27
        } else {
            EYE_HEIGHT
        };
        [self.feet[0], self.feet[1] + height, self.feet[2]]
    }

    pub fn direction(self) -> [f32; 3] {
        let (yaw_sin, yaw_cos) = self.yaw.sin_cos();
        let (pitch_sin, pitch_cos) = self.pitch.sin_cos();
        [yaw_sin * pitch_cos, pitch_sin, -yaw_cos * pitch_cos]
    }

    pub(crate) fn advance(&mut self, motion: Motion, world: &World<DenseSection>) -> Movement {
        self.advance_with(motion, world, [1.0; 2])
    }

    pub(crate) fn advance_with(
        &mut self,
        motion: Motion,
        world: &World<DenseSection>,
        [travel, jump]: [f32; 2],
    ) -> Movement {
        self.yaw = (self.yaw + motion.look[0]).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + motion.look[1]).clamp(-1.55, 1.55);
        let fluid = self.feet_fluid(world);
        let sprint = motion.sprint && motion.forward > 0.0 && !motion.sneak;
        let swim =
            fluid == Some(FluidKind::Water) && sprint && (self.swimming || self.submerged(world));
        self.update_pose(world, motion.sneak && fluid.is_none(), swim);
        let (sine, cosine) = self.yaw.sin_cos();
        let norm = (motion.forward * motion.forward + motion.right * motion.right)
            .sqrt()
            .max(1.0);
        let dt = TICK_INTERVAL.as_secs_f32();
        let on_ground = self.grounded(world) && fluid.is_none();
        let sprint = sprint && !self.crouched && !self.swimming;
        self.jump_cooldown = if motion.jump {
            self.jump_cooldown.saturating_sub(1)
        } else {
            0
        };
        let jumped =
            on_ground && motion.jump && self.vertical_speed <= 0.0 && self.jump_cooldown == 0;
        let direction = [
            (sine * motion.forward + cosine * motion.right) / norm,
            (-cosine * motion.forward + sine * motion.right) / norm,
        ];
        if fluid == Some(FluidKind::Water) {
            self.ice_inertia = false;
            self.advance_water(motion, world, direction, travel, swim, dt);
            return Movement::default();
        }
        let support = on_ground.then(|| self.supporting_block(world)).flatten();
        let speed = match fluid {
            Some(FluidKind::Water) => unreachable!(),
            Some(FluidKind::Lava) => 1.1,
            None if self.crouched => 1.35,
            None if sprint => 5.5,
            None if !jumped
                && support.is_some_and(|(_, state)| crate::content::is_paved_road(state)) =>
            {
                4.2 * PAVING_SPEED
            }
            None => 4.2,
        } * travel;
        let on_ice = self.ice_contact(world, support);
        self.ice_inertia = fluid.is_none() && (on_ice || self.ice_inertia);
        if self.ice_inertia
            && self
                .horizontal_motion
                .iter()
                .map(|speed| speed * speed)
                .sum::<f32>()
                < STOP_SPEED * STOP_SPEED
        {
            self.horizontal_motion = [0.0; 2];
        }
        let target = direction.map(|component| component * speed * dt);
        let ground_acceleration = if on_ice {
            let gait = if self.crouched {
                0.3
            } else if sprint {
                1.3
            } else {
                1.0
            };
            0.1 * 0.98 * gait * travel * (GROUND_FRICTION / ICE_FRICTION).powi(3)
        } else {
            speed * dt * (1.0 - GROUND_DRAG)
        };
        let distance = if jumped {
            self.jump_cooldown = JUMP_COOLDOWN;
            self.vertical_speed = JUMP_DISPLACEMENT * jump / dt;
            let boost = if sprint { 0.2 * travel } else { 0.0 };
            [
                self.horizontal_motion[0] + direction[0] * ground_acceleration + sine * boost,
                self.horizontal_motion[1] + direction[1] * ground_acceleration - cosine * boost,
            ]
        } else if fluid.is_none() && !on_ground {
            let acceleration = if sprint { 0.026 } else { 0.02 } * 0.98 * travel;
            std::array::from_fn(|i| self.horizontal_motion[i] + direction[i] * acceleration)
        } else if on_ground && self.ice_inertia {
            std::array::from_fn(|i| self.horizontal_motion[i] + direction[i] * ground_acceleration)
        } else {
            target
        };
        let drag = if on_ice {
            ICE_DRAG
        } else if on_ground {
            GROUND_DRAG
        } else {
            AIR_DRAG
        };
        let dry_airborne = fluid.is_none() && (!on_ground || jumped);
        let mut can_step = on_ground && !jumped;
        if dry_airborne {
            self.move_dry_vertically(world, dt);
            can_step = !jumped && self.vertical_speed == 0.0 && self.grounded(world);
        }
        let before_horizontal = self.feet;
        let blocked = self.move_horizontal(world, distance, can_step);
        let step_up = self.feet[1] - before_horizontal[1];
        for (i, axis) in [0, 2].into_iter().enumerate() {
            self.horizontal_motion[i] = if blocked[i] {
                0.0
            } else {
                (self.feet[axis] - before_horizontal[axis]) * drag
            };
        }

        if self.feet_fluid(world).is_some() {
            self.horizontal_motion = [0.0; 2];
            self.ice_inertia = false;
            if !dry_airborne {
                self.vertical_speed = (self.vertical_speed * 0.77
                    + if motion.jump { 0.44 } else { -0.19 })
                .clamp(-2.2, 2.0);
                if self.move_axis(world, 1, self.vertical_speed * dt) {
                    self.vertical_speed = 0.0;
                }
            }
        } else if !dry_airborne {
            self.move_dry_vertically(world, dt);
            if self.ice_inertia
                && !on_ice
                && self
                    .horizontal_motion
                    .iter()
                    .zip(target)
                    .all(|(current, desired)| (current - desired * GROUND_DRAG).abs() < STOP_SPEED)
            {
                self.ice_inertia = false;
            }
        }
        Movement {
            step_up,
            jumped,
            sprinting: sprint,
        }
    }

    fn update_pose(&mut self, world: &World<DenseSection>, crouch: bool, swim: bool) {
        let crouched = crouch && !swim;
        if self.crouched == crouched && self.swimming == swim {
            return;
        }
        let mut pose = Self {
            crouched,
            swimming: swim,
            ..*self
        };
        if !pose.collides(world) {
            *self = pose;
        } else if self.swimming && !swim {
            pose.crouched = true;
            if !pose.collides(world) {
                *self = pose;
            }
        }
    }

    fn advance_water(
        &mut self,
        motion: Motion,
        world: &World<DenseSection>,
        direction: [f32; 2],
        travel: f32,
        swim: bool,
        dt: f32,
    ) {
        // Drag and pitch steering follow the 26.3 water-travel model.
        let (acceleration, drag) = if swim { (0.02, 0.90) } else { (0.025, 0.80) };
        let immersed = swim || self.submerged(world);
        let direction = direction.map(|value| value * travel);
        for (i, axis) in [0, 2].into_iter().enumerate() {
            let distance = if immersed {
                self.horizontal_motion[i] + direction[i] * acceleration
            } else {
                direction[i] * 2.1 * dt
            };
            let blocked = self.move_axis(world, axis, distance);
            self.horizontal_motion[i] = if blocked || !immersed {
                0.0
            } else {
                distance * drag
            };
        }
        let mut rise = self.vertical_speed * dt;
        if swim {
            let look_y = self.direction()[1] * travel;
            let mut above = self.feet;
            above[1] += 0.9;
            if look_y <= 0.0 || motion.jump || liquid_at(world, above) == Some(FluidKind::Water) {
                let response = if look_y < -0.2 { 0.085 } else { 0.06 };
                rise += (look_y - rise) * response;
            }
        }
        rise += 0.04 * travel * (f32::from(motion.jump) - f32::from(motion.sneak));
        self.vertical_speed = if self.move_axis(world, 1, rise) {
            0.0
        } else if self.feet_fluid(world) != Some(FluidKind::Water) {
            rise / dt
        } else {
            (rise * 0.80 - if swim { 0.0 } else { GRAVITY_PER_TICK / 16.0 }) / dt
        };
        if self.feet_fluid(world) != Some(FluidKind::Water) {
            self.update_pose(world, motion.sneak, false);
        }
    }

    fn move_dry_vertically(&mut self, world: &World<DenseSection>, dt: f32) {
        if self.vertical_speed == 0.0 {
            if self.grounded(world) {
                return;
            }
            self.vertical_speed = -GRAVITY_PER_TICK * VERTICAL_DRAG / dt;
        }
        if self.move_axis(world, 1, self.vertical_speed * dt) {
            self.vertical_speed = 0.0;
        } else {
            self.vertical_speed =
                ((self.vertical_speed - GRAVITY_PER_TICK / dt) * VERTICAL_DRAG).max(-15.0);
        }
    }

    pub fn feet_fluid(self, world: &World<DenseSection>) -> Option<FluidKind> {
        let mut point = self.feet;
        point[1] += 0.03;
        liquid_at(world, point)
    }

    pub fn submerged(self, world: &World<DenseSection>) -> bool {
        liquid_at(world, self.eye()) == Some(FluidKind::Water)
    }

    pub(crate) fn fully_submerged(self, world: &World<DenseSection>) -> bool {
        let mut crown = self.feet;
        crown[1] += self.height() - 0.02;
        self.feet_fluid(world) == Some(FluidKind::Water)
            && liquid_at(world, crown) == Some(FluidKind::Water)
    }

    fn move_horizontal(
        &mut self,
        world: &World<DenseSection>,
        mut distance: [f32; 2],
        grounded: bool,
    ) -> [bool; 2] {
        if grounded && self.crouched {
            distance = self.sneak_distance(world, distance);
        }
        let order = if grounded && distance[1].abs() > distance[0].abs() {
            [1, 0]
        } else {
            [0, 1]
        };
        let start = *self;
        let blocked = self.clip_horizontal(world, distance, order);
        if !grounded || !blocked.iter().any(|&axis| axis) {
            return blocked;
        }

        let travel_sq =
            |feet: [f32; 3]| (feet[0] - start.feet[0]).powi(2) + (feet[2] - start.feet[2]).powi(2);
        let clipped_travel = travel_sq(self.feet);
        for rise in start.step_heights(world, distance) {
            let mut step = start;
            if step.move_axis(world, 1, rise) {
                continue;
            }
            let step_blocked = step.clip_horizontal(world, distance, order);
            if travel_sq(step.feet) > clipped_travel + 0.000001 && step.grounded(world) {
                *self = step;
                return step_blocked;
            }
        }
        blocked
    }

    fn clip_horizontal(
        &mut self,
        world: &World<DenseSection>,
        distance: [f32; 2],
        order: [usize; 2],
    ) -> [bool; 2] {
        let mut blocked = [false; 2];
        for i in order {
            if distance[i] != 0.0 {
                blocked[i] = self.move_axis(world, 2 * i, distance[i]);
            }
        }
        blocked
    }

    fn sneak_distance(self, world: &World<DenseSection>, [mut x, mut z]: [f32; 2]) -> [f32; 2] {
        let supported = |x, z| {
            let mut probe = self;
            probe.feet[0] += x;
            probe.feet[1] -= STEP_HEIGHT;
            probe.feet[2] += z;
            probe.collides(world)
        };
        let reduce = |delta: f32| delta.signum() * (delta.abs() - 0.025).max(0.0);
        while x != 0.0 && !supported(x, 0.0) {
            x = reduce(x);
        }
        while z != 0.0 && !supported(0.0, z) {
            z = reduce(z);
        }
        while x != 0.0 && z != 0.0 && !supported(x, z) {
            x = reduce(x);
            z = reduce(z);
        }
        [x, z]
    }

    // Small surfaces can fit under a ceiling that rules out lifting the full step height.
    fn step_heights(self, world: &World<DenseSection>, [dx, dz]: [f32; 2]) -> Vec<f32> {
        let (min, max) = self.bounds();
        let x = (min[0] + dx.min(0.0)).floor() as i32..(max[0] + dx.max(0.0)).ceil() as i32;
        let z = (min[2] + dz.min(0.0)).floor() as i32..(max[2] + dz.max(0.0)).ceil() as i32;
        let y = self.feet[1].floor() as i32..(self.feet[1] + STEP_HEIGHT).ceil() as i32;
        let mut heights = Vec::new();
        for x in x {
            for z in z.clone() {
                for y in y.clone() {
                    if let Some(state) = world
                        .block(BlockPosition([x, y, z]))
                        .filter(|&state| is_solid(state) || crate::content::is_trough(state))
                    {
                        let rise = y as f32 + vertical_bounds(state)[1] - self.feet[1];
                        if rise > 0.0 && rise <= STEP_HEIGHT && !heights.contains(&rise) {
                            heights.push(rise);
                        }
                    }
                }
            }
        }
        heights.sort_unstable_by(f32::total_cmp);
        heights
    }

    pub(crate) fn grounded(self, world: &World<DenseSection>) -> bool {
        let mut below = self;
        below.feet[1] -= GROUND_PROBE;
        below.collides(world)
    }

    pub fn supporting_block(
        self,
        world: &World<DenseSection>,
    ) -> Option<(BlockPosition, BlockState)> {
        let [x, y, z] = self.feet;
        let below = y - GROUND_PROBE;
        let contact_y = below.floor() as i32;
        let (min, max) = self.bounds();
        let support_at = |bx, bz| {
            let position = BlockPosition([bx, contact_y, bz]);
            world
                .block(position)
                .filter(|&state| {
                    if (!is_solid(state) && !crate::content::is_trough(state))
                        || contact_y as f32 + vertical_bounds(state)[1] <= below
                    {
                        return false;
                    }
                    let [lower, upper] = match state {
                        crate::content::WOODEN_BOX | crate::content::STONE_BOUND_CHEST => {
                            crate::content::selection_bounds(state, None)
                        }
                        state if crate::content::is_large_grain_jar(state) => {
                            crate::content::GRAIN_JAR_BOUNDS
                        }
                        state if crate::content::is_trough(state) => {
                            crate::content::selection_bounds(state, None)
                        }
                        _ => return true,
                    };
                    [0, 2].into_iter().all(|axis| {
                        let origin = position.0[axis] as f32;
                        min[axis] < origin + upper[axis] && max[axis] > origin + lower[axis]
                    })
                })
                .map(|state| (position, state))
        };
        if let Some(contact) = support_at(x.floor() as i32, z.floor() as i32) {
            return Some(contact);
        }
        // When straddling an edge, use the closest block that actually supports the feet.
        let [min_x, _, min_z] = min.map(|axis| axis.floor() as i32);
        let [max_x, _, max_z] = max.map(|axis| axis.ceil() as i32 - 1);
        (min_x..=max_x)
            .flat_map(|bx| (min_z..=max_z).map(move |bz| (bx, bz)))
            .filter_map(|(bx, bz)| {
                let distance = (x - (bx as f32 + 0.5)).powi(2) + (z - (bz as f32 + 0.5)).powi(2);
                support_at(bx, bz).map(|contact| (distance, contact))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, contact)| contact)
    }

    #[cfg(test)]
    fn standing_on_ice(self, world: &World<DenseSection>) -> bool {
        self.ice_contact(world, self.supporting_block(world))
    }

    fn ice_contact(
        self,
        world: &World<DenseSection>,
        support: Option<(BlockPosition, BlockState)>,
    ) -> bool {
        support.is_some_and(|(position, contact)| {
            let [x, y, z] = position.0;
            let friction_y = (self.feet[1] - FRICTION_PROBE).floor() as i32;
            if friction_y == y {
                contact == ICE
            } else {
                world.block(BlockPosition([x, friction_y, z])) == Some(ICE)
            }
        })
    }

    fn move_axis(&mut self, world: &World<DenseSection>, axis: usize, distance: f32) -> bool {
        let mut moved = *self;
        moved.feet[axis] += distance;
        if !moved.collides(world) {
            *self = moved;
            return false;
        }
        let (mut clear, mut blocked) = (0.0, 1.0);
        for _ in 0..12 {
            let fraction = (clear + blocked) * 0.5;
            moved.feet[axis] = self.feet[axis] + distance * fraction;
            if moved.collides(world) {
                blocked = fraction;
            } else {
                clear = fraction;
            }
        }
        self.feet[axis] += distance * clear;
        true
    }

    fn bounds(self) -> ([f32; 3], [f32; 3]) {
        let [x, y, z] = self.feet;
        (
            [x - HALF_WIDTH, y, z - HALF_WIDTH],
            [x + HALF_WIDTH, y + self.height(), z + HALF_WIDTH],
        )
    }

    pub(crate) fn reaches_drop(self, position: [f32; 3]) -> bool {
        const PICKUP_REACH: f32 = 1.5;
        let (min, max) = self.bounds();
        position
            .into_iter()
            .enumerate()
            .map(|(axis, point)| (point - point.clamp(min[axis], max[axis])).powi(2))
            .sum::<f32>()
            <= PICKUP_REACH * PICKUP_REACH
    }

    fn height(self) -> f32 {
        if self.swimming {
            SWIM_HEIGHT
        } else if self.crouched {
            1.5
        } else {
            HEIGHT
        }
    }

    pub fn overlaps(self, block: BlockPosition) -> bool {
        self.overlaps_shape(block, [[0.0; 3], [1.0; 3]])
    }

    pub(crate) fn overlaps_shape(
        self,
        block: BlockPosition,
        [lower, upper]: [[f32; 3]; 2],
    ) -> bool {
        let (min, max) = self.bounds();
        (0..3).all(|axis| {
            let origin = block.0[axis] as f32;
            min[axis] < origin + upper[axis] && max[axis] > origin + lower[axis]
        })
    }

    pub(crate) fn collides(self, world: &World<DenseSection>) -> bool {
        let (min, max) = self.bounds();
        crate::collision::collides(world, [min, max])
    }

    pub(crate) fn clear_overlap(&mut self, world: &World<DenseSection>) {
        let (min, max) = self.bounds();
        if let Some([x, z]) = crate::collision::exit(world, [min, max], |_| true) {
            self.feet[0] += x;
            self.feet[2] += z;
        }
    }

    pub(crate) fn contact_size(self) -> (f32, f32) {
        (HALF_WIDTH, self.height())
    }

    pub(crate) fn apply_contact(&mut self, world: &World<DenseSection>, offset: [f32; 2]) {
        self.clip_horizontal(world, offset, [0, 1]);
    }

    pub(crate) fn body_blocks(self) -> impl Iterator<Item = BlockPosition> {
        let (min, max) = self.bounds();
        let min = min.map(|value| value.floor() as i32);
        let max = max.map(|value| value.ceil() as i32 - 1);
        (min[0]..=max[0]).flat_map(move |x| {
            (min[1]..=max[1])
                .flat_map(move |y| (min[2]..=max[2]).map(move |z| BlockPosition([x, y, z])))
        })
    }

    pub(crate) fn aim(
        self,
        world: &World<DenseSection>,
        survival: Option<&Survival>,
    ) -> Option<RayHit> {
        self.trace(world, survival, None)
    }

    pub(crate) fn hanging_apple(
        self,
        world: &World<DenseSection>,
        survival: &Survival,
        tick: u64,
    ) -> Option<RayHit> {
        let origin = self.eye();
        let direction = self.direction();
        let head = BlockPosition(origin.map(|coordinate| coordinate.floor() as i32));
        let local = |at: BlockPosition| std::array::from_fn(|i| origin[i] - at.0[i] as f32);
        let limit = self
            .aim(world, Some(survival))
            .and_then(|hit| {
                aim_at_shape(
                    local(hit.block),
                    direction,
                    hit.selection[0],
                    hit.selection[1],
                )
            })
            .map_or(6.0, |(distance, _)| distance);
        let selection = crate::forestry::HANGING_APPLE_BOUNDS;
        world
            .nearby_fruit_sites(head, 1)
            .filter(|&site| {
                survival.apple_ripe(site, tick) && crate::forestry::apple_can_hang(world, site)
            })
            .filter_map(|site| {
                let (distance, face) =
                    aim_at_shape(local(site), direction, selection[0], selection[1])?;
                (distance < limit).then_some((
                    distance,
                    RayHit {
                        block: site,
                        face,
                        selection,
                    },
                ))
            })
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .map(|(_, hit)| hit)
    }

    pub(crate) fn water_target(
        self,
        world: &World<DenseSection>,
        survival: Option<&Survival>,
    ) -> Option<BlockPosition> {
        let hit = self.trace(world, survival, Some(TargetWater::Accessible))?;
        (world.water_presence(hit.block) == Some(true)).then_some(hit.block)
    }

    pub(crate) fn water_source_target(
        self,
        world: &World<DenseSection>,
        survival: Option<&Survival>,
    ) -> Option<BlockPosition> {
        let hit = self.trace(world, survival, Some(TargetWater::ExposedSource))?;
        (world.block(hit.block) == Some(SPRING)).then_some(hit.block)
    }

    fn trace(
        self,
        world: &World<DenseSection>,
        survival: Option<&Survival>,
        target_water: Option<TargetWater>,
    ) -> Option<RayHit> {
        let origin = self.eye();
        let direction = self.direction();
        let mut cell = origin.map(|value| value.floor() as i32);
        let signs = direction.map(|value| if value < 0.0 { -1 } else { 1 });
        let stride = direction.map(|value| value.abs().recip());
        let mut next = std::array::from_fn::<_, 3, _>(|axis| {
            if direction[axis] == 0.0 {
                f32::INFINITY
            } else {
                let edge = cell[axis] as f32 + (if signs[axis] > 0 { 1.0 } else { 0.0 });
                (edge - origin[axis]) / direction[axis]
            }
        });
        let mut face = [0; 3];
        loop {
            let block = BlockPosition(cell);
            match world.sample(block) {
                BlockSample::Resident(state)
                    if target_water.is_some_and(|target| match target {
                        TargetWater::Accessible => world.water_presence(block) == Some(true),
                        TargetWater::ExposedSource => state == SPRING,
                    }) =>
                {
                    let fluid = world.fluid_at(block)?;
                    let height = if block
                        .checked_offset([0, 1, 0])
                        .is_some_and(|above| world.water_presence(above) == Some(true))
                    {
                        1.0
                    } else if let Some(water) = world.finite_water() {
                        f32::from(water.units(block)) / f32::from(crate::WATER_CAPACITY)
                    } else {
                        f32::from(fluid.level()) / 9.0
                    };
                    let selection = [[0.0; 3], [1.0, height, 1.0]];
                    let local = std::array::from_fn(|axis| origin[axis] - cell[axis] as f32);
                    if let Some((_, face)) =
                        aim_at_shape(local, direction, selection[0], selection[1])
                    {
                        return Some(RayHit {
                            block,
                            face,
                            selection,
                        });
                    }
                }
                BlockSample::Resident(AIR) => {
                    // Elevated cookware is selected as part of the stand underneath.
                    if let Some(owner) = block.checked_offset([0, -1, 0])
                        && let Some((crate::kitchen::Fixture::Grill, facing)) =
                            world.block(owner).and_then(crate::kitchen::Fixture::decode)
                        && survival.is_some_and(|mode| mode.has_frying_pan(owner))
                        && let Some(hit) = pan_hit(owner, facing, origin, direction)
                    {
                        return Some(hit);
                    }
                    if let Some(owner) = block.checked_offset([0, -1, 0])
                        && let Some(selection @ [min, max]) = match world.block(owner) {
                            Some(CAMPFIRE_RACK | CAMPFIRE_RACK_LIT) => {
                                survival.and_then(|mode| mode.rack_cup_selection(owner))
                            }
                            Some(state) if crate::content::stove_has_pot(state) => {
                                Some(crate::camp::STOVE_POT_BOUNDS)
                            }
                            _ => None,
                        }
                    {
                        let local = std::array::from_fn(|axis| origin[axis] - owner.0[axis] as f32);
                        if let Some((distance, face)) = aim_at_shape(local, direction, min, max)
                            && distance <= 6.0
                        {
                            return Some(RayHit {
                                block: owner,
                                face,
                                selection,
                            });
                        }
                    }
                }
                BlockSample::Resident(SPRING) => {}
                BlockSample::Resident(state) if is_flow(state) => {}
                BlockSample::Resident(FIRE) => {
                    let local = std::array::from_fn(|axis| origin[axis] - cell[axis] as f32);
                    if let Some((_, hit)) = FireShape::at(world, block)
                        .into_iter()
                        .flat_map(FireShape::selection_boxes)
                        .filter_map(|selection @ [min, max]| {
                            let (distance, face) = aim_at_shape(local, direction, min, max)?;
                            Some((
                                distance,
                                RayHit {
                                    block,
                                    face,
                                    selection,
                                },
                            ))
                        })
                        .min_by(|(a, _), (b, _)| a.total_cmp(b))
                    {
                        return Some(hit);
                    }
                }
                BlockSample::Resident(state)
                    if crate::fence::is_fence(state)
                        || crate::shelter::is_part(state)
                        || crate::lamp::is_lamp(state)
                        || crate::kitchen::is_kitchen(state) =>
                {
                    let local = std::array::from_fn(|axis| origin[axis] - cell[axis] as f32);
                    let fence = crate::fence::is_fence(state);
                    let shapes = crate::fence::boxes(|at| world.block(at), block, state, false)
                        .filter(|_| fence)
                        .chain(crate::shelter::boxes(state))
                        .chain(crate::lamp::LampState::for_block(state).map(|lamp| lamp.bounds()))
                        .chain(crate::kitchen::selection_boxes(state));
                    if let Some((_, hit)) = shapes
                        .filter_map(|selection @ [min, max]| {
                            let (distance, face) = aim_at_shape(local, direction, min, max)?;
                            Some((
                                distance,
                                RayHit {
                                    block,
                                    face,
                                    selection,
                                },
                            ))
                        })
                        .min_by(|(a, _), (b, _)| a.total_cmp(b))
                    {
                        return Some(hit);
                    }
                }
                BlockSample::Resident(state) => {
                    let stage = default_crop_stage(state).map(|stage| {
                        survival
                            .and_then(|mode| mode.crop_stage(block))
                            .unwrap_or(stage)
                    });
                    let selection @ [min, max] = selection_bounds(state, stage);
                    if min == [0.0; 3] && max == [1.0; 3] {
                        return Some(RayHit {
                            block,
                            face,
                            selection,
                        });
                    }
                    let local = std::array::from_fn(|axis| origin[axis] - cell[axis] as f32);
                    let bounds = [selection];
                    let cup = match state {
                        CAMPFIRE_RACK | CAMPFIRE_RACK_LIT => {
                            survival.and_then(|mode| mode.rack_cup_selection(block))
                        }
                        _ => None,
                    };
                    if let Some((_, hit)) = bounds
                        .into_iter()
                        .chain(cup)
                        .filter_map(|selection @ [min, max]| {
                            let (distance, face) = aim_at_shape(local, direction, min, max)?;
                            (distance <= 6.0).then_some((
                                distance,
                                RayHit {
                                    block,
                                    face,
                                    selection,
                                },
                            ))
                        })
                        .min_by(|(a, _), (b, _)| a.total_cmp(b))
                    {
                        return Some(hit);
                    }
                }
                BlockSample::Unresident | BlockSample::Outside => return None,
            }
            let axis = (0..3).min_by(|&a, &b| next[a].total_cmp(&next[b])).unwrap();
            if next[axis] > 6.0 {
                return None;
            }
            next[axis] += stride[axis];
            cell[axis] += signs[axis];
            face = [0; 3];
            face[axis] = -signs[axis];
        }
    }
}

/// Only the neck, grip and lip extend into the cell above the stove.
/// Local coordinates are 1/16 blocks, with the open side facing north.
/// Leave the centre open so a downward ray still reaches the plate.
fn pan_hit(
    owner: BlockPosition,
    facing: crate::HorizontalFacing,
    origin: [f32; 3],
    direction: [f32; 3],
) -> Option<RayHit> {
    // x0, z0, x1, z1, top. The near end of the wooden grip rises one step.
    const TOP: [[u8; 5]; 17] = [
        [5, 1, 9, 2, 17],
        [3, 2, 5, 3, 17],
        [9, 2, 11, 3, 17],
        [2, 3, 3, 5, 17],
        [11, 3, 12, 5, 17],
        [1, 5, 2, 11, 17],
        [12, 5, 13, 11, 17],
        [2, 11, 3, 13, 17],
        [11, 11, 12, 13, 17],
        [3, 13, 5, 14, 17],
        [9, 13, 11, 14, 17],
        [5, 14, 9, 15, 17],
        [13, 5, 14, 7, 17],
        [13, 4, 15, 5, 17],
        [14, 3, 15, 4, 17],
        [14, 2, 16, 3, 18],
        [15, 0, 16, 2, 18],
    ];
    let local = std::array::from_fn(|i| origin[i] - owner.0[i] as f32);
    TOP.iter()
        .filter_map(|&[x0, z0, x1, z1, h]| {
            let a = facing.rotate_in_cell([x0 as f32 / 16., 1., z0 as f32 / 16.]);
            let b = facing.rotate_in_cell([x1 as f32 / 16., h as f32 / 16., z1 as f32 / 16.]);
            let min = std::array::from_fn(|i| a[i].min(b[i]));
            let max = std::array::from_fn(|i| a[i].max(b[i]));
            aim_at_shape(local, direction, min, max)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, face)| RayHit {
            block: owner,
            face,
            selection: [[0.; 3], [1., 18. / 16., 1.]],
        })
}

#[cfg(test)]
#[test]
fn raised_pan_rim_and_sloping_handle_turn_with_the_stove() {
    let at = BlockPosition([0; 3]);
    for facing in crate::HorizontalFacing::ALL {
        let hit = |x: f32, z: f32| {
            pan_hit(
                at,
                facing,
                facing.rotate_in_cell([x / 16., 2., z / 16.]),
                [0., -1., 0.],
            )
        };
        for (x, z) in [(1.5, 8.), (6., 14.5), (13.5, 6.), (14.5, 3.5), (15.5, 0.5)] {
            let h = hit(x, z).unwrap();
            assert_eq!(h.block, at);
            assert_eq!(h.face, [0, 1, 0]);
        }
        assert!(hit(6., 8.).is_none());
        assert!(hit(1., 1.).is_none());
    }
}

pub(crate) fn aim_at_shape(
    origin: [f32; 3],
    direction: [f32; 3],
    min: [f32; 3],
    max: [f32; 3],
) -> Option<(f32, [i32; 3])> {
    let (mut near, mut far) = (0.0_f32, 6.0_f32);
    let mut face = [0; 3];
    for axis in 0..3 {
        let d = direction[axis];
        let origin = origin[axis];
        if d == 0.0 {
            if !(min[axis]..=max[axis]).contains(&origin) {
                return None;
            }
            continue;
        }
        let a = (min[axis] - origin) / d;
        let b = (max[axis] - origin) / d;
        let entry = a.min(b);
        if entry >= near {
            near = entry;
            face = [0; 3];
            face[axis] = if d > 0.0 { -1 } else { 1 };
        }
        far = far.min(a.max(b));
        if near > far {
            return None;
        }
    }
    Some((near, face))
}

fn liquid_at(world: &World<DenseSection>, point: [f32; 3]) -> Option<FluidKind> {
    let pos = BlockPosition(point.map(|axis| axis.floor() as i32));
    let fluid = world.fluid_at(pos)?;
    (point[1] < pos.0[1] as f32 + liquid_height(world, pos, fluid.kind(), fluid.level()))
        .then_some(fluid.kind())
}

fn liquid_height(
    world: &World<DenseSection>,
    pos: BlockPosition,
    kind: FluidKind,
    level: u8,
) -> f32 {
    if pos
        .checked_offset([0, 1, 0])
        .and_then(|p| world.fluid_at(p))
        .map(crate::FluidState::kind)
        == Some(kind)
    {
        1.0
    } else if let Some((_, units)) = world.finite_water().and_then(|liquid| liquid.liquid(pos)) {
        f32::from(units) / f32::from(crate::WATER_CAPACITY)
    } else {
        f32::from(level + 3) / 9.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockEdit, Game, SectionPosition, content::STONE};

    fn pool() -> (World<DenseSection>, Player) {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let edits: Vec<_> = (1..15)
            .flat_map(|x| {
                (0..8).map(move |y| BlockEdit {
                    position: BlockPosition([x, y, 7]),
                    state: if y == 0 { STONE } else { SPRING },
                })
            })
            .collect();
        world.apply(&edits).unwrap();
        let player = Player {
            feet: [2.5, 4.0, 7.5],
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: 0.0,
            ..Game::runtime_lab().player()
        };
        (world, player)
    }

    #[test]
    fn wooden_box_only_blocks_and_supports_inside_the_body_bounds() {
        let position = BlockPosition([5, 1, 5]);
        let mut world = World::<DenseSection>::new([position.split().0]);
        world
            .apply(&[crate::BlockEdit {
                position,
                state: crate::content::WOODEN_BOX,
            }])
            .unwrap();
        let mut player = crate::Game::runtime_lab().player();
        // The player overlaps the block cell but has not reached the narrow box body.
        player.feet = [4.82, 1.0, 5.5];
        assert!(player.overlaps(position));
        assert!(!player.collides(&world));
        player.feet[0] = 4.88;
        assert!(player.collides(&world));
        player.feet[1] = 1.5;
        assert_eq!(
            player.supporting_block(&world),
            Some((position, crate::content::WOODEN_BOX))
        );
        player.feet[0] = 4.82;
        assert!(player.supporting_block(&world).is_none());
    }

    #[test]
    fn trough_edges_collide_at_their_actual_height_and_footprint() {
        use crate::content::{FEED_TROUGH, WATER_TROUGH};
        let at = BlockPosition([5, 1, 5]);
        let mut world = World::new([at.split().0]);
        for state in [FEED_TROUGH, WATER_TROUGH] {
            world
                .apply(&[BlockEdit {
                    position: at,
                    state,
                }])
                .unwrap();
            let mut player = Player {
                feet: [5.5, 1.0, 5.5],
                ..Game::runtime_lab().player()
            };
            assert!(player.collides(&world));
            player.feet[2] = 4.85;
            assert!(!player.collides(&world));
            player.feet = [5.5, 1.0 + vertical_bounds(state)[1], 5.5];
            assert!(!player.collides(&world));
            assert_eq!(player.supporting_block(&world), Some((at, state)));
        }
    }

    #[test]
    fn fence_cannot_be_jumped_but_open_gate_has_a_passable_center() {
        use crate::content::{GATE_X, GATE_X_OPEN, WOOD_FENCE};
        let gate = BlockPosition([5, 1, 5]);
        let mut world = World::new([gate.split().0]);
        world
            .apply(&[
                BlockEdit {
                    position: gate,
                    state: GATE_X,
                },
                BlockEdit {
                    position: BlockPosition([4, 1, 5]),
                    state: WOOD_FENCE,
                },
            ])
            .unwrap();
        let player = Player {
            feet: [5.5, 1.0, 5.5],
            ..Game::runtime_lab().player()
        };
        assert!(player.collides(&world));
        let jumping = Player {
            feet: [4.5, 2.24, 5.5],
            ..player
        };
        assert!(jumping.collides(&world));
        let above = Player {
            feet: [4.5, 2.5, 5.5],
            ..player
        };
        assert!(!above.collides(&world));
        world
            .apply(&[BlockEdit {
                position: gate,
                state: GATE_X_OPEN,
            }])
            .unwrap();
        assert!(!player.collides(&world));
        let at_post = Player {
            feet: [5.15, 1.0, 5.5],
            ..player
        };
        assert!(at_post.collides(&world));
    }

    #[test]
    fn underwater_sprint_lowers_eye_and_follows_pitch() {
        let (world, start) = pool();
        let mut upright = start;
        let mut swim = start;
        let forward = Motion {
            forward: 1.0,
            ..Default::default()
        };
        let sprint = Motion {
            sprint: true,
            ..forward
        };
        for _ in 0..40 {
            upright.advance(forward, &world);
            swim.advance(sprint, &world);
        }
        assert!(!upright.swimming);
        assert!(swim.swimming);
        assert!((swim.eye()[1] - swim.feet[1] - 0.4).abs() < 0.001);
        assert!((upright.horizontal_motion[0] / 0.8 * 20.0 - 2.5).abs() < 0.01);
        assert!((swim.horizontal_motion[0] / 0.9 * 20.0 - 4.0).abs() < 0.07);
        let mut dive = swim;
        let mut rise = swim;
        dive.pitch = -0.35;
        rise.pitch = 0.35;
        for _ in 0..8 {
            dive.advance(sprint, &world);
            rise.advance(sprint, &world);
        }
        assert!(dive.feet[1] < swim.feet[1] - 0.5);
        assert!(rise.feet[1] > swim.feet[1] + 0.3);
        swim.advance(forward, &world);
        assert!(!swim.swimming);
        assert!(swim.eye()[1] - swim.feet[1] > 1.5);
    }

    #[test]
    fn swimming_clears_low_ceiling_and_stands_when_there_is_space() {
        let (mut world, mut player) = pool();
        world
            .apply(&[BlockEdit {
                position: BlockPosition([5, 2, 7]),
                state: STONE,
            }])
            .unwrap();
        player.feet = [4.5, 1.0, 7.5];
        let sprint = Motion {
            forward: 1.0,
            sprint: true,
            ..Default::default()
        };
        for _ in 0..12 {
            player.advance(sprint, &world);
        }
        assert!((5.2..5.9).contains(&player.feet[0]));
        player.advance(Motion::default(), &world);
        assert!(player.swimming && !player.collides(&world));
        for _ in 0..12 {
            player.advance(sprint, &world);
        }
        player.advance(Motion::default(), &world);
        assert!(player.feet[0] > 6.3 && !player.swimming && !player.collides(&world));
    }

    fn ice_runway() -> (World<DenseSection>, Player) {
        let mut world = World::new((0..=2).map(|x| SectionPosition::new([x, 0, 0]).unwrap()));
        let edits: Vec<_> = (0..48)
            .flat_map(|x| {
                (5..=9).map(move |z| BlockEdit {
                    position: BlockPosition([x, 0, z]),
                    state: if (5..32).contains(&x) { ICE } else { STONE },
                })
            })
            .collect();
        world.apply(&edits).unwrap();
        let player = Player {
            feet: [8.5, 1.0, 7.5],
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: 0.0,
            ..Game::runtime_lab().player()
        };
        (world, player)
    }

    #[test]
    fn ice_walk_glide_and_reversal_match_vanilla_tick_reference() {
        let (world, mut player) = ice_runway();
        let forward = Motion {
            forward: 1.0,
            ..Default::default()
        };
        let start = player.feet[0];
        for _ in 0..40 {
            player.advance(forward, &world);
        }
        assert!((player.feet[0] - start - 6.618799).abs() < 0.0002);
        assert!((player.horizontal_motion[0] - 0.183471).abs() < 0.0001);

        let mut reverse = player;
        for tick in 1..=7 {
            let prior = reverse.feet[0];
            reverse.advance(
                Motion {
                    forward: -1.0,
                    ..Default::default()
                },
                &world,
            );
            assert_eq!(reverse.feet[0] > prior, tick < 7);
        }

        let release = player.feet[0];
        let mut moved_ticks = 0;
        for _ in 0..40 {
            let prior = player.feet[0];
            player.advance(Motion::default(), &world);
            moved_ticks += usize::from(player.feet[0] != prior);
        }
        assert_eq!(moved_ticks, 36);
        assert!((player.feet[0] - release - 1.668189).abs() < 0.0002);
        assert_eq!(player.horizontal_motion, [0.0; 2]);
    }

    #[test]
    fn leaving_ice_brakes_on_stone_and_ends_the_slide() {
        let (world, mut player) = ice_runway();
        player.feet[0] = 31.92;
        player.horizontal_motion = [0.18, 0.0];
        player.advance(Motion::default(), &world);
        assert!((player.feet[0] - 32.1).abs() < 0.0001);
        assert!((player.horizontal_motion[0] - 0.160524).abs() < 0.0001);
        player.advance(Motion::default(), &world);
        assert!((player.feet[0] - 32.260524).abs() < 0.0001);
        assert!((player.horizontal_motion[0] - 0.087646).abs() < 0.0001);
        for _ in 0..10 {
            player.advance(Motion::default(), &world);
        }
        assert!(!player.ice_inertia && !player.standing_on_ice(&world));
        let stopped = player.feet;
        player.advance(Motion::default(), &world);
        assert_eq!(player.feet, stopped);
    }

    #[test]
    fn ice_support_extends_to_the_edge_of_the_players_footprint() {
        let (mut world, mut player) = ice_runway();
        world
            .apply(&[BlockEdit {
                position: BlockPosition([4, 0, 7]),
                state: AIR,
            }])
            .unwrap();
        player.feet[0] = 4.9;
        assert!(player.grounded(&world));
        assert!(player.standing_on_ice(&world));
    }

    #[test]
    fn shallow_cover_uses_the_friction_beneath_the_support() {
        let (mut world, mut player) = ice_runway();
        world
            .apply(&[BlockEdit {
                position: BlockPosition([8, 1, 7]),
                state: crate::content::SNOW,
            }])
            .unwrap();
        player.feet[1] = 1.125;
        assert!(player.grounded(&world) && player.standing_on_ice(&world));
    }

    fn step_course(extra: &[([i32; 3], crate::BlockState)]) -> (World<DenseSection>, Player) {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let floor: Vec<_> = (0..16)
            .flat_map(|x| {
                (0..16).map(move |z| BlockEdit {
                    position: BlockPosition([x, 0, z]),
                    state: STONE,
                })
            })
            .collect();
        world.apply(&floor).unwrap();
        let edits: Vec<_> = extra
            .iter()
            .map(|&(position, state)| BlockEdit {
                position: BlockPosition(position),
                state,
            })
            .collect();
        world.apply(&edits).unwrap();
        let player = Player {
            feet: [3.55, 1.0, 6.5],
            yaw: std::f32::consts::FRAC_PI_2,
            ..Game::runtime_lab().player()
        };
        (world, player)
    }

    #[test]
    fn paving_boosts_normal_walking_on_level_ground() {
        let (stone, start) = step_course(&[]);
        let paved = (3..12)
            .map(|x| ([x, 0, 6], crate::content::PAVING_BRICKS))
            .collect::<Vec<_>>();
        let (road, _) = step_course(&paved);
        let distance = |world, sprint, sneak| {
            let mut player = start;
            for _ in 0..20 {
                player.advance(
                    Motion {
                        forward: 1.0,
                        sprint,
                        sneak,
                        ..Motion::default()
                    },
                    world,
                );
            }
            player.feet[0] - start.feet[0]
        };
        let normal = distance(&stone, false, false);
        let fast = distance(&road, false, false);
        assert!((fast / normal - PAVING_SPEED).abs() < 0.0001);
        for (sprint, sneak) in [(true, false), (false, true)] {
            assert_eq!(
                distance(&stone, sprint, sneak),
                distance(&road, sprint, sneak)
            );
        }
    }

    #[test]
    fn walks_and_sprints_diagonally_up_slabs_at_full_horizontal_speed() {
        let (world, mut walker) = step_course(&[([4, 1, 6], crate::content::WOOD_SLAB)]);
        let mut sprinter = walker;
        sprinter.feet[2] = 5.65;
        let walking = Motion {
            forward: 1.0,
            ..Default::default()
        };
        assert_eq!(walker.advance(walking, &world).step_up, 0.5);
        assert!((walker.feet[0] - 3.76).abs() < 0.0001);
        assert_eq!(walker.feet[1], 1.5);
        let diagonal = Motion {
            right: 1.0,
            sprint: true,
            ..walking
        };
        let distance = 0.275 / 2.0_f32.sqrt();
        assert_eq!(sprinter.advance(diagonal, &world).step_up, 0.5);
        assert!((sprinter.feet[0] - (3.55 + distance)).abs() < 0.0001);
        assert!((sprinter.feet[2] - (5.65 + distance)).abs() < 0.0001);
        assert!(sprinter.grounded(&world) && sprinter.vertical_speed == 0.0);
    }

    #[test]
    fn a_low_ceiling_allows_shallow_steps_but_blocks_slabs_and_full_blocks() {
        use crate::content::{SNOW, WOOD_SLAB};
        let walking = Motion {
            forward: 1.0,
            ..Default::default()
        };
        for obstacle in [SNOW, WOOD_SLAB, STONE] {
            let (world, mut player) = step_course(&[
                ([4, 1, 6], obstacle),
                ([3, 3, 6], STONE),
                ([4, 3, 6], STONE),
            ]);
            let rise = player.advance(walking, &world).step_up;
            if obstacle == SNOW {
                assert_eq!(rise, 0.125);
                assert!(player.feet[0] > 3.75);
            } else {
                assert_eq!(rise, 0.0);
                assert!(player.feet[0] < 3.721);
            }
            assert!(!player.collides(&world));
        }
    }

    #[test]
    fn walking_off_a_slab_descends_with_gravity_and_sneaking_respects_cliffs() {
        let walking = Motion {
            forward: 1.0,
            ..Default::default()
        };
        let (world, mut player) = step_course(&[([4, 1, 6], crate::content::WOOD_SLAB)]);
        player.feet = [5.22, 1.5, 6.5];
        for height in [1.4216, 1.266368, 1.03584064, 1.0] {
            assert_eq!(player.advance(walking, &world).step_up, 0.0);
            assert!(
                (player.feet[1] - height).abs() < 0.0002,
                "{:?}",
                player.feet
            );
        }
        let (world, mut sneak) =
            step_course(&[([4, 1, 6], crate::content::WOOD_SLAB), ([5, 0, 6], AIR)]);
        sneak.feet[0] = 3.69;
        let crouching = Motion {
            sneak: true,
            ..walking
        };
        assert_eq!(sneak.advance(crouching, &world).step_up, 0.5);
        for _ in 0..35 {
            sneak.advance(crouching, &world);
        }
        assert!(sneak.feet[0] < 5.281 && sneak.feet[1] == 1.5);
    }

    #[test]
    fn dry_jump_matches_vanilla_height_and_landing_ticks() {
        let lab = Game::runtime_lab();
        let mut player = lab.player();
        let base = player.feet[1];
        let expected = [
            0.42, 0.7532, 1.00134, 1.16611, 1.24919, 1.25220, 1.17676, 1.02442, 0.79674, 0.49520,
            0.12130, 0.0,
        ];
        for (tick, height) in expected.into_iter().enumerate() {
            player.advance(
                Motion {
                    jump: tick == 0,
                    ..Default::default()
                },
                lab.world(),
            );
            assert!(
                (player.feet[1] - base - height).abs() < 0.001,
                "tick {}: feet at {}",
                tick + 1,
                player.feet[1]
            );
            assert_eq!(player.grounded(lab.world()), tick == 11);
        }
        assert_eq!(player.vertical_speed, 0.0);
    }

    #[test]
    fn sprint_jump_pushes_forward_and_keeps_motion_after_releasing_the_key() {
        let lab = Game::runtime_lab();
        let mut walking = lab.player();
        let mut sprinting = walking;
        let jump = Motion {
            forward: 1.0,
            jump: true,
            ..Default::default()
        };
        walking.advance(jump, lab.world());
        sprinting.advance(
            Motion {
                sprint: true,
                ..jump
            },
            lab.world(),
        );
        assert!((walking.feet[2] - sprinting.feet[2] - 0.22951).abs() < 0.001);
        let z = sprinting.feet[2];
        let motion = sprinting.horizontal_motion[1];
        sprinting.advance(Motion::default(), lab.world());
        assert!((sprinting.feet[2] - z - motion).abs() < 0.001);
        assert!((sprinting.horizontal_motion[1] - motion * 0.91).abs() < 0.001);
    }
}
