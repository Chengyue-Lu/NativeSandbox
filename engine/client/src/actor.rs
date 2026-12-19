use bytemuck::{Pod, Zeroable};
use engine_core::{
    BlockState, GroundDrop, Player, TICK_INTERVAL,
    content::{Item, Stack, vertical_bounds},
};
use glam::{Mat4, Quat, Vec3};
use std::{
    f32::consts::{PI, TAU},
    time::Instant,
};

use crate::materials::{self, PlayerSkin};

const CUFF: [f32; 3] = [0.65, 0.29, 0.08];
const STEEL: [f32; 3] = [0.39, 0.47, 0.52];
const HELMET: [f32; 3] = [0.58, 0.68, 0.72];
const HELMET_EDGE: [f32; 3] = [0.075, 0.105, 0.12];
const UPPER_ARM: f32 = 0.25;
const FOREARM_TO_GRIP: f32 = 0.294;
const SOLID: u32 = u32::MAX;
const UV: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [0.0, 0.0], [1.0, 0.0]];
pub const TRIANGLES: [usize; 6] = [0, 1, 2, 2, 1, 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Main = 0,
    Off = 1,
}

impl Hand {
    const BOTH: [Self; 2] = [Self::Main, Self::Off];

    fn side(self) -> f32 {
        if self == Self::Main { 1.0 } else { -1.0 }
    }
}

#[derive(Clone, Copy)]
pub enum Gesture {
    Swing,
    Use,
    Eat,
    Drink,
}

impl Gesture {
    pub const CONSUME_TICKS: u64 = 32;

    pub fn seconds(self) -> f32 {
        match self {
            Self::Swing => 0.30,
            Self::Use => 0.22,
            Self::Eat => Self::CONSUME_TICKS as f32 * TICK_INTERVAL.as_secs_f32(),
            // Keep the rim at the mouth through the tick that actually draws a portion.
            Self::Drink => (Self::CONSUME_TICKS + 8) as f32 * TICK_INTERVAL.as_secs_f32(),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Travel {
    phase: f32,
    stride: f32,
    crouch: f32,
    swim: f32,
    air: f32,
    landing: f32,
    sprint: f32,
    run: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct HeldItem {
    item: Item,
    half: bool,
    layout: Option<[u8; 3]>,
    block: Option<BlockState>,
    sprite: Option<u32>,
}

impl HeldItem {
    fn from_stack(stack: Stack) -> Self {
        Self {
            item: stack.item,
            half: stack.half_serving(),
            layout: stack.plate_layout(),
            block: stack.block(),
            sprite: if stack.item == Item::Lumber {
                None
            } else {
                materials::stack_sprite(stack)
            },
        }
    }
}

#[derive(Clone, Copy)]
struct EquipChange {
    old: Option<HeldItem>,
    depth: f32,
    since: Instant,
}

#[derive(Default)]
struct Grip {
    item: Option<HeldItem>,
    change: Option<EquipChange>,
    action: Option<(Gesture, Instant)>,
    interrupted: Option<(GesturePose, Instant)>,
}

#[derive(Clone, Copy, Default)]
struct GesturePose {
    windup: f32,
    strike: f32,
    use_item: f32,
    eat: f32,
    bite: f32,
    drink: f32,
    tip: f32,
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Grip {
    fn update(&mut self, item: Option<HeldItem>, now: Instant, snap: bool) {
        // Sipping empties the same vessel already raised in the hand.
        let emptied = self.item.zip(item).is_some_and(|(old, new)| {
            (matches!(new.item, Item::Cup | Item::GlassCup)
                && old.item.category() == engine_core::content::ItemCategory::Drink)
                || (new.item == Item::Bowl && old.item.is_sipped_from_bowl())
        }) && self.gesture(now).drink > 0.0;
        if snap || emptied {
            self.item = item;
            self.change = None;
        } else if self.item != item {
            let (visible, depth) = self.model(now);
            self.item = item;
            self.change = Some(EquipChange {
                old: visible,
                depth,
                since: now,
            });
        }
    }

    fn model(&self, now: Instant) -> (Option<HeldItem>, f32) {
        let Some(change) = self.change else {
            return (self.item, 0.0);
        };
        let elapsed = now.saturating_duration_since(change.since).as_secs_f32();
        let lower = 0.125;
        let raise = 0.14;
        if change.old == self.item {
            return (self.item, (change.depth - elapsed / raise).max(0.0));
        }
        let switch = (1.0 - change.depth) * lower;
        if elapsed < switch {
            (change.old, (change.depth + elapsed / lower).min(1.0))
        } else {
            (self.item, (1.0 - (elapsed - switch) / raise).max(0.0))
        }
    }

    fn gesture(&self, now: Instant) -> GesturePose {
        if let Some((pose, from)) = self.interrupted {
            let remaining = 1.0 - ease(now.saturating_duration_since(from).as_secs_f32() / 0.20);
            return GesturePose {
                eat: pose.eat * remaining,
                bite: pose.bite * remaining,
                drink: pose.drink * remaining,
                tip: pose.tip * remaining,
                ..Default::default()
            };
        }
        let Some((action, from)) = self.action else {
            return GesturePose::default();
        };
        let elapsed = now.saturating_duration_since(from).as_secs_f32();
        let t = elapsed / action.seconds();
        if t >= 1.0 {
            return GesturePose::default();
        }
        match action {
            Gesture::Swing => GesturePose {
                windup: ease(t / 0.15) * ease((0.31 - t) / 0.16),
                strike: ease((t - 0.10) / 0.28) * ease((1.0 - t) / 0.62),
                ..Default::default()
            },
            Gesture::Use => GesturePose {
                use_item: ease(t / 0.34) * ease((1.0 - t) / 0.66),
                ..Default::default()
            },
            Gesture::Drink => GesturePose {
                drink: ease(t / 0.32) * ease((1.0 - t) / 0.17),
                tip: ease((t - 0.25) / 0.21) * ease((0.94 - t) / 0.13),
                ..Default::default()
            },
            Gesture::Eat => {
                let eat = ease(t / 0.09) * ease((1.0 - t) / 0.12);
                GesturePose {
                    eat,
                    bite: eat
                        * ease((t - 0.20) / 0.07)
                        * (0.5 - 0.5 * (elapsed * TAU / 0.20).cos()),
                    ..Default::default()
                }
            }
        }
    }
}

#[derive(Default)]
pub struct Animation {
    pub skin: PlayerSkin,
    hands: [Grip; 2],
    travel: Travel,
    previous: Travel,
    last_look: Option<([f32; 2], Instant)>,
    sway: [f32; 2],
    hurt_at: Option<Instant>,
}

impl Animation {
    pub fn with_skin(skin: PlayerSkin) -> Self {
        Self {
            skin,
            ..Self::default()
        }
    }

    pub fn hurt(&mut self, now: Instant) {
        self.hurt_at = Some(now);
    }

    pub fn clear_hurt(&mut self) {
        self.hurt_at = None;
    }

    pub fn hurt_tint(&self, now: Instant) -> f32 {
        self.hurt_at.map_or(0.0, |at| {
            let elapsed = now.saturating_duration_since(at).as_secs_f32();
            0.66 * (1.0 - (elapsed - 0.11).max(0.0) / 0.26).max(0.0)
        })
    }

    pub fn look(&mut self, player: Player, now: Instant) {
        let current = [player.yaw, player.pitch];
        if let Some((before, at)) = self.last_look.replace((current, now)) {
            let seconds = now.saturating_duration_since(at).as_secs_f32();
            let follow = 1.0 - (-seconds * 14.0).exp();
            for axis in 0..2 {
                let delta = (current[axis] - before[axis] + PI).rem_euclid(TAU) - PI;
                let target = (-delta / seconds.max(0.001) * 0.007).clamp(-0.052, 0.052);
                self.sway[axis] += (target - self.sway[axis]) * follow;
            }
        }
    }

    pub fn update_items(&mut self, items: [Option<Stack>; 2], now: Instant, snap: bool) {
        for (grip, item) in self.hands.iter_mut().zip(items) {
            grip.update(item.map(HeldItem::from_stack), now, snap);
        }
    }

    pub fn play(&mut self, hand: Hand, action: Gesture, now: Instant) {
        let grip = &mut self.hands[hand as usize];
        grip.interrupted = None;
        grip.action = Some((action, now));
    }

    pub fn swing_if_ready(&mut self, now: Instant) {
        let grip = &self.hands[Hand::Main as usize];
        if grip.action.is_none_or(|(action, from)| {
            let repeat_after = match action {
                Gesture::Swing => (TICK_INTERVAL * 4).as_secs_f32(),
                _ => action.seconds(),
            };
            now.saturating_duration_since(from).as_secs_f32() >= repeat_after
        }) {
            self.play(Hand::Main, Gesture::Swing, now);
        }
    }

    pub fn cancel(&mut self, hand: Hand, now: Instant) {
        let grip = &mut self.hands[hand as usize];
        if matches!(grip.action, Some((Gesture::Eat | Gesture::Drink, _))) {
            grip.interrupted = Some((grip.gesture(now), now));
            grip.action = None;
        }
    }

    pub fn travel(&mut self, before: Player, after: Player, wet: bool, sprinting: bool) {
        self.previous = self.travel;
        let distance = (after.feet[0] - before.feet[0]).hypot(after.feet[2] - before.feet[2]);
        if distance > 0.9 || (before.feet[1] - after.feet[1]).abs() > 1.0 {
            self.travel = Travel::default();
            self.previous = self.travel;
            return;
        }
        let t = &mut self.travel;
        let on_ground = after.vertical_speed == 0.0 && !wet;
        let stride = if on_ground || wet {
            (distance / 0.23).min(1.2)
        } else {
            0.0
        };
        t.phase += distance * if after.swimming { 1.65 } else { 0.6 * PI };
        if t.phase > TAU {
            t.phase -= TAU;
            self.previous.phase -= TAU;
        }
        t.stride += (stride - t.stride) * 0.35;
        t.crouch += (f32::from(after.crouched) - t.crouch) * 0.44;
        t.swim += (f32::from(after.swimming && wet) - t.swim) * 0.35;
        let sprint = if wet || after.crouched {
            0.0
        } else {
            ((distance / TICK_INTERVAL.as_secs_f32() - 4.2) / 1.3).clamp(0.0, 1.0)
        };
        t.sprint += (sprint - t.sprint) * 0.26;
        let run = if sprinting && on_ground && !after.crouched {
            (distance / 0.22).min(1.0)
        } else {
            0.0
        };
        t.run += (run - t.run) * 0.32;
        let air = if wet {
            0.0
        } else {
            (after.vertical_speed / 8.0).clamp(-0.9, 0.8)
        };
        t.air += (air - t.air) * 0.40;
        t.landing = if on_ground && before.vertical_speed < -1.6 {
            (-before.vertical_speed / 10.0).min(0.8)
        } else {
            t.landing * 0.52
        };
    }

    pub fn sprint_fov(&self, fraction: f32) -> f32 {
        6.0 * (self.previous.sprint + (self.travel.sprint - self.previous.sprint) * fraction)
    }

    pub fn world_model(
        &self,
        player: Player,
        now: Instant,
        fraction: f32,
        equipment: &[Option<Stack>; 4],
        light: f32,
    ) -> (Vec<ActorVertex>, [[f32; 3]; 2]) {
        let previous = self.previous;
        let travel = self.travel;
        let sample = |a, b| a + (b - a) * fraction;
        let phase = sample(previous.phase, travel.phase);
        let stride = phase.sin() * sample(previous.stride, travel.stride);
        let crouch = f32::from(player.crouched);
        let swim = f32::from(player.swimming);
        let run = sample(previous.run, travel.run) * (1.0 - crouch) * (1.0 - swim);
        let dip = 0.045 * run * phase.sin().abs();
        let root =
            Mat4::from_translation(Vec3::from_slice(&player.feet) + Vec3::Y * (0.29 * swim - dip))
                * Mat4::from_rotation_y(PI - player.yaw)
                * Mat4::from_rotation_x((PI * 0.5 + player.pitch) * swim)
                * Mat4::from_translation(-Vec3::Y * (0.78 * swim))
                * Mat4::from_scale(Vec3::new(1.0, 1.04 - 0.16 * crouch, 1.0));
        let hands = self
            .hands
            .each_ref()
            .map(|hand| (hand.model(now).0, hand.gesture(now)));
        let lift = hands[0].1.drink.max(hands[1].1.drink);
        let tilt = (-player.pitch * (1.0 - swim) - 0.20 * swim) * (1.0 - 0.80 * lift) - 0.10 * lift;
        let (faces, hands) = avatar(
            root,
            [0.0, tilt],
            equipment,
            hands,
            self.skin,
            AvatarGait {
                stride,
                crouch,
                run,
                phase,
            },
        );
        let hurt = self.hurt_tint(now);
        let vertices = faces
            .into_iter()
            .flat_map(|face| face.vertices(Mat4::IDENTITY, 0.45 + light * 0.55, hurt))
            .collect();
        (vertices, hands)
    }

    pub fn view_mesh(
        &self,
        aspect: f32,
        now: Instant,
        tick_fraction: f32,
        equipment: &[Option<Stack>; 4],
        light: f32,
        items: &HeldItemMeshes,
    ) -> Vec<ActorVertex> {
        let a = self.previous;
        let b = self.travel;
        let sample = |from, to| from + (to - from) * tick_fraction;
        let phase = sample(a.phase, b.phase);
        let stride = sample(a.stride, b.stride);
        let crouch = sample(a.crouch, b.crouch);
        let swim = sample(a.swim, b.swim);
        let air = sample(a.air, b.air);
        let landing = sample(a.landing, b.landing);
        let sway = phase.sin() * stride;
        let step = phase.cos().abs() * stride;
        let mut faces = Vec::with_capacity(60);
        let carried = self
            .hands
            .iter()
            .find_map(|hand| carcass_state(hand.model(now).0));
        if let Some(state) = carried {
            let small = state == engine_core::content::CHICKEN_CARCASS;
            let center = Vec3::new(
                self.sway[0] * 0.5,
                if small { -0.76 } else { -0.88 } - landing * 0.04 + self.sway[1],
                if small { -1.26 } else { -1.76 },
            );
            let span = if small { 0.32 } else { 0.42 };
            let depth = if small { -0.54 } else { -0.65 };
            for hand in Hand::BOTH {
                let side = hand.side();
                let shoulder =
                    Mat4::from_translation(Vec3::new(side * span, center.y + 0.12, depth))
                        * Mat4::from_rotation_x(1.92)
                        * Mat4::from_rotation_z(-side * 0.10);
                arm(
                    &mut faces,
                    hand,
                    self.skin,
                    shoulder,
                    -0.10,
                    equipment[1].is_some(),
                );
            }
            carried_carcass_faces(
                &mut faces,
                state,
                Mat4::from_translation(center) * Mat4::from_rotation_x(0.30),
            );
        }
        for hand in Hand::BOTH.into_iter().filter(|_| carried.is_none()) {
            let side = hand.side();
            let grip = &self.hands[hand as usize];
            let (item, depth) = grip.model(now);
            if let Some(mesh) = item.and_then(|held| items.get(held.item)) {
                let swing = match grip.action {
                    Some((Gesture::Swing, started)) => {
                        (now.saturating_duration_since(started).as_secs_f32()
                            / Gesture::Swing.seconds())
                        .clamp(0.0, 1.0)
                    }
                    _ => 0.0,
                };
                let pose = first_person_item(side, ease(depth), swing, self.sway, aspect);
                faces.extend(mesh.iter().map(|face| Face {
                    points: face.points.map(|point| pose.transform_point3(point)),
                    normal: pose.transform_vector3(face.normal).normalize(),
                    tint: face.tint,
                    uv: face.uv,
                    tile: face.tile,
                }));
                continue;
            }
            let GesturePose {
                windup,
                strike,
                use_item,
                eat,
                bite,
                drink,
                tip,
            } = grip.gesture(now);
            if hand == Hand::Off
                && item.is_none()
                && use_item == 0.0
                && eat == 0.0
                && drink == 0.0
                && swim < 0.08
            {
                continue;
            }
            let dip = ease(depth);
            let row = 0.5 * (1.0 + phase.sin() * side) * stride * swim;
            let off = if hand == Hand::Off { 0.036 } else { 0.0 };
            let position = Vec3::new(
                side * (0.55 + 0.022 * windup - 0.145 * strike - 0.046 * use_item)
                    + 0.031 * sway
                    + self.sway[0],
                -0.635
                    - off
                    - 0.43 * dip
                    - 0.028 * crouch
                    - 0.036 * landing
                    - 0.040 * step
                    - 0.025 * air
                    + 0.065 * row
                    + 0.052 * windup
                    + 0.064 * strike
                    + 0.028 * use_item
                    + self.sway[1],
                -0.53 - 0.13 * row + 0.028 * windup - 0.16 * strike - 0.09 * use_item,
            );
            let rotation = Mat4::from_rotation_y(side * (0.18 + strike * 0.44 + use_item * 0.14))
                * Mat4::from_rotation_x(
                    1.91 + windup * 0.42 - strike * 0.31 + use_item * 0.12 + row * 0.42
                        - dip * 0.24
                        - 0.035 * air,
                )
                * Mat4::from_rotation_z(-side * (0.14 + strike * 0.32 - windup * 0.17));
            let mut shoulder = Mat4::from_translation(position) * rotation;
            let mut elbow = elbow_joint(
                shoulder,
                -0.06 + strike * 0.24 + use_item * 0.16 - row * 0.14,
            );
            let held = item.map(|item| {
                let sprite = item.sprite.is_some();
                let mount = if sprite {
                    Vec3::new(0.0, -0.022, -0.044)
                } else {
                    Vec3::new(0.0, 0.017, 0.039)
                };
                let mut grip = wrist_joint(elbow)
                    * Mat4::from_translation(mount)
                    * Mat4::from_rotation_x(-1.78)
                    * Mat4::from_rotation_y(side * 0.17)
                    * Mat4::from_rotation_z(-side * 0.14);
                let size = if let Some((model, _)) = supported_item_model(item) {
                    let support = palm_support(
                        model, item.item, side, aspect, position, dip, windup, strike, use_item,
                    );
                    let pole = position + Vec3::new(side * 0.14, -0.17, -0.12);
                    (shoulder, elbow) =
                        reach_joints(shoulder, elbow, position, pole, support.wrist);
                    grip = support.grip;
                    support.size
                } else if livestock_item_model(item.item).is_some() {
                    grip = Mat4::from_translation(Vec3::new(
                        side * (0.43 - 0.14 * strike) + self.sway[0],
                        -0.38 - 0.34 * dip + self.sway[1],
                        -0.99 - 0.10 * use_item,
                    )) * Mat4::from_rotation_x(0.22);
                    0.40
                } else if sprite {
                    0.223
                } else {
                    0.179
                };
                if drink > 0.0 {
                    grip = drink_at_mouth(
                        grip,
                        item,
                        size,
                        Vec3::new(0.026 * side, -0.105, -0.48),
                        side,
                        drink,
                        tip,
                    );
                    let wrist = drinking_wrist(item, grip, size, side, drink);
                    (shoulder, elbow) = eating_joints(shoulder, elbow, wrist, side, drink);
                } else if sprite && eat > 0.0 {
                    grip = food_at_mouth(grip, side, size, eat, bite);
                    (shoulder, elbow) =
                        eating_joints(shoulder, elbow, grip.w_axis.truncate(), side, eat);
                }
                (item, grip, size)
            });
            if item.is_none() && drink > 0.0 {
                // Bare hands bring water from the bank without conjuring a cup.
                let mouth = Vec3::new(0.091 * side, -0.15 + tip * 0.03, -0.38);
                let target = wrist_joint(elbow).w_axis.truncate().lerp(mouth, drink);
                (shoulder, elbow) = eating_joints(shoulder, elbow, target, side, drink);
            }
            arm_parts(
                &mut faces,
                hand,
                self.skin,
                shoulder,
                elbow,
                equipment[1].is_some(),
            );
            if let Some((item, grip, size)) = held {
                item_faces(&mut faces, grip, item, size);
            }
        }
        // Camera-local geometry has its own depth range and never clips against nearby terrain.
        let projection = Mat4::perspective_rh(56.0_f32.to_radians(), aspect.max(0.65), 0.06, 6.0);
        let hurt = self.hurt_tint(now);
        faces
            .into_iter()
            .flat_map(|face| face.vertices(projection, 0.45 + light * 0.55, hurt))
            .collect()
    }
}

#[cfg(test)]
#[test]
fn hurt_tints_the_arm_mesh_without_moving_it() {
    let mut animation = Animation::default();
    let at = Instant::now();
    let mesh = |animation: &Animation, now| {
        animation.view_mesh(1.56, now, 0.0, &[None; 4], 1.0, &HeldItemMeshes::default())
    };
    let normal = mesh(&animation, at);
    animation.hurt(at);
    let tinted = mesh(&animation, at);
    assert!(!normal.is_empty());
    assert_eq!(normal.len(), tinted.len());
    assert!(
        normal
            .iter()
            .zip(&tinted)
            .all(|(a, b)| a.position == b.position)
    );
    assert!(
        normal
            .iter()
            .zip(&tinted)
            .any(|(a, b)| a.color[0] < b.color[0] && a.color[1] > b.color[1])
    );
    assert_eq!(
        animation.hurt_tint(at + std::time::Duration::from_millis(380)),
        0.0
    );
}

// World models that sit on the palm need the same orientation and
// material in the first-person pose and in the shared item renderer.
fn supported_item_model(held: HeldItem) -> Option<(&'static [crate::mesh::Vertex], u32)> {
    if engine_core::glass::VESSELS.contains(&held.item) {
        let model = crate::mesh::placed_cup_model(held.item.placed_cup()?);
        return Some((model, model.first()?.layer));
    }
    if let Some(model) = palm_block_model(held.item) {
        return Some((model, model.first()?.layer));
    }
    if let Some(portable) = crate::mesh::portable_kitchen_model(held.item, held.half, held.layout) {
        return Some(portable);
    }
    if uses_wooden_bowl(held.item) {
        return Some((crate::mesh::wooden_bowl_model(), materials::BOWL_WOOD));
    }
    // Preserve sprites, dedicated vessels, fences, and livestock equipment.
    if held.sprite.is_some()
        || held.item == Item::CeramicJar
        || dropped_block_model(held.item).is_some()
    {
        return None;
    }
    let model = crate::mesh::carried_block_model(held.block?)?;
    Some((model, model.first()?.layer))
}

fn uses_wooden_bowl(item: Item) -> bool {
    item == Item::Bowl || engine_core::pot_meal_items().any(|meal| meal == item)
}

const SUPPORTED_BASE_LIFT: f32 = 0.14;

struct PalmSupport {
    grip: Mat4,
    wrist: Vec3,
    size: f32,
}

fn supported_bounds(model: &[crate::mesh::Vertex]) -> (Vec3, Vec3, f32) {
    let [lo, hi] = crate::mesh::mesh_bounds(model).map(Vec3::from);
    let base = Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
    let span = hi - lo;
    (base, span, span.max_element().max(1.))
}

// Put the model base on top of the palm. A low board tips towards the
// camera to expose its working surface. Tall pots stay close to upright.
// Derive the elbow from that contact point rather than rotating the load
// through the forearm. Only the first-person camera uses this pose.
fn palm_support(
    model: &[crate::mesh::Vertex],
    item: Item,
    side: f32,
    aspect: f32,
    shoulder: Vec3,
    dip: f32,
    windup: f32,
    strike: f32,
    use_item: f32,
) -> PalmSupport {
    let (_, span, extent) = supported_bounds(model);
    let height = span.y / extent;
    let board = matches!(
        item,
        Item::CuttingBoard | Item::KitchenPrepBoard | Item::KitchenRollingBoard
    );
    let wide_flat = board
        || (height <= 0.26 && span.x.max(span.z) > 0.6)
        || engine_core::kitchen::serving_vessel(item) == Some(Item::DinnerPlate);
    let glass = engine_core::glass::VESSELS.contains(&item);
    let framing = (aspect / 1.42).clamp(0.5, 1.);
    let size = (0.37 - height * 0.045) * framing.sqrt();
    // Thin boards and plates overhang the palm. Keep the near edge above
    // the forearm without changing the stance for bowls or taller tools.
    let angle = 0.08 + 0.32 * (1. - height);
    let tilt = if wide_flat { angle.min(0.23) } else { angle } + 0.06 * use_item - 0.10 * strike;
    let facing =
        Mat4::from_rotation_x(tilt) * Mat4::from_rotation_y(PI - side * (0.34 + 0.13 * strike));
    let rest = Vec3::new(side * 0.55, -0.635, -0.53);
    let motion = shoulder - rest;
    let base = Vec3::new(
        side * (0.48 * framing - 0.06 * strike),
        -0.259 - 0.105 * height,
        -1.02,
    ) + Vec3::new(
        motion.x * 0.86,
        motion.y * 0.80 - 0.12 * dip + 0.018 * windup,
        motion.z * 0.68,
    );
    // The socket sits inside the hand. A taller, level load needs more palm
    // under its center than a flat tray that already tips down at the rim.
    let palm_depth = 0.064 - 0.020 * height;
    let wrist = base
        + if glass {
            Vec3::new(side * 0.015, -palm_depth + 0.006, 0.036)
        } else if wide_flat {
            Vec3::new(
                side * 0.017,
                -palm_depth - if board { 0.041 } else { 0.026 },
                0.035,
            )
        } else if uses_wooden_bowl(item) {
            Vec3::new(side * 0.017, -palm_depth - 0.018, 0.032)
        } else if span.z / extent >= 0.90 && span.x / extent >= 0.80 {
            // A deep base projects over the forearm, not just the wrist.
            Vec3::new(side * 0.022, -palm_depth - 0.028, 0.035)
        } else {
            Vec3::new(side * 0.035, -palm_depth, 0.058)
        };
    let grip = Mat4::from_translation(base)
        * facing
        * Mat4::from_translation(-Vec3::Y * (SUPPORTED_BASE_LIFT * size))
        * Mat4::from_rotation_y(-HELD_VESSEL_TURN);
    PalmSupport { grip, wrist, size }
}

fn first_person_item(side: f32, equip: f32, swing: f32, sway: [f32; 2], aspect: f32) -> Mat4 {
    let swing_arc = PI * swing.sqrt();
    let attack = swing_arc.sin();
    let yaw = side * (45.0 - 20.0 * (PI * swing * swing).sin());
    let translation = Vec3::new(
        side * (0.42 - 0.4 * attack) + sway[0],
        -0.52 - 0.6 * equip + 0.2 * (2.0 * swing_arc).sin() + sway[1],
        -0.86 - 0.2 * (PI * swing).sin(),
    );
    // Use the held-item field of view without changing the arm pipeline's projection.
    let framing = (28.0_f32.to_radians().tan()) / (35.0_f32.to_radians().tan());
    let horizontal = (aspect / 1.45).clamp(0.45, 1.0);
    Mat4::from_scale(Vec3::new(framing * horizontal, framing, 1.0))
        * Mat4::from_translation(translation)
        * Mat4::from_rotation_y(yaw.to_radians())
        * Mat4::from_rotation_z((-20.0 * side * attack).to_radians())
        * Mat4::from_rotation_x((-80.0 * attack).to_radians())
        * Mat4::from_rotation_y((-45.0 * side).to_radians())
        * Mat4::from_translation(Vec3::new(side * 1.13, 3.2, 1.13) / 16.0)
        * Mat4::from_rotation_y(-side * PI * 0.5)
        * Mat4::from_rotation_z((side * 25.0).to_radians())
        * Mat4::from_scale(Vec3::splat(0.60))
}

fn food_at_mouth(grip: Mat4, side: f32, size: f32, eat: f32, bite: f32) -> Mat4 {
    let (_, rotation, anchor) = grip.to_scale_rotation_translation();
    let toward_mouth = Quat::from_rotation_y(side * 0.18)
        * Quat::from_rotation_x(-0.10 + 0.12 * bite)
        * Quat::from_rotation_z(-side * 0.22);
    let rotation = rotation.slerp(toward_mouth, eat);
    let item_center = anchor + rotation * (Vec3::Y * (0.49 * size));
    let mouth = Vec3::new(0.0, -0.02 + 0.025 * bite, -0.51 + 0.021 * bite);
    Mat4::from_rotation_translation(rotation, anchor + (mouth - item_center) * eat)
}

// The local +Y axis runs from the palm to the rim. Pivot around the rim while
// tipping so the vessel stays at the lips. A flexible bag needs less rotation.
fn drink_at_mouth(
    rest: Mat4,
    item: HeldItem,
    size: f32,
    mouth: Vec3,
    side: f32,
    lift: f32,
    tip: f32,
) -> Mat4 {
    let (_, rotation, anchor) = rest.to_scale_rotation_translation();
    let bag = item.item.is_waterskin();
    let bowl = item.item == Item::Bowl || item.item.is_sipped_from_bowl();
    let direction = -mouth.z.signum();
    let tilt = if bag {
        0.40
    } else if bowl {
        0.53
    } else {
        0.68
    };
    let pitch = direction * (0.12 + tip * tilt);
    let raised = Quat::from_rotation_z(if bag { 0.25 + side * 0.44 } else { side * 0.15 })
        * Quat::from_rotation_x(pitch)
        * Quat::from_rotation_y(side * 0.12);
    // Both waterskin sprites put the spout at pixel (11, 2) of a 16x16 tile.
    let rim = if bag {
        Vec3::new(0.255, 1.0075, 0.0)
    } else if bowl || engine_core::glass::VESSELS.contains(&item.item) {
        let (model, _) = supported_item_model(item).expect("carried vessel");
        let (_, span, extent) = supported_bounds(model);
        let rim = Vec3::new(
            0.,
            span.y / extent + SUPPORTED_BASE_LIFT,
            direction * (span.z * 0.5 - 0.5 / 16.) / extent,
        );
        Quat::from_rotation_y(HELD_VESSEL_TURN) * rim
    } else {
        Vec3::Y
    } * size;
    Mat4::from_rotation_translation(
        rotation.slerp(raised, lift),
        anchor.lerp(mouth - raised * rim, lift),
    )
}

fn drinking_wrist(item: HeldItem, grip: Mat4, size: f32, side: f32, lift: f32) -> Vec3 {
    if item.item == Item::Bowl || item.item.is_sipped_from_bowl() {
        // A wide bowl rests on the outer palm below its rim as it tips.
        let support = Quat::from_rotation_y(HELD_VESSEL_TURN) * Vec3::new(side * 0.21, -0.11, 0.14);
        grip.transform_point3(support * (size * lift))
    } else {
        grip.w_axis.truncate()
    }
}

fn eating_joints(shoulder: Mat4, elbow: Mat4, grip: Vec3, side: f32, eat: f32) -> (Mat4, Mat4) {
    let shoulder_point = shoulder
        .w_axis
        .truncate()
        .lerp(Vec3::new(side * 0.365, -0.28, -0.31), eat);
    let elbow_pole = elbow
        .w_axis
        .truncate()
        .lerp(Vec3::new(side * 0.73, -0.31, -0.61), eat);
    reach_joints(shoulder, elbow, shoulder_point, elbow_pole, grip)
}

fn reach_joints(
    shoulder: Mat4,
    elbow: Mat4,
    shoulder_point: Vec3,
    elbow_pole: Vec3,
    grip: Vec3,
) -> (Mat4, Mat4) {
    let hand = grip - shoulder_point;
    let axis = hand.normalize();
    let reach = hand
        .length()
        .clamp(0.05, UPPER_ARM + FOREARM_TO_GRIP - 0.001);
    let along = (UPPER_ARM.powi(2) - FOREARM_TO_GRIP.powi(2) + reach.powi(2)) / (2.0 * reach);
    let outward = elbow_pole - shoulder_point;
    let perpendicular = (outward - axis * outward.dot(axis)).normalize();
    let elbow_point = shoulder_point
        + axis * along
        + perpendicular * (UPPER_ARM.powi(2) - along.powi(2)).max(0.0).sqrt();
    let hand_point = shoulder_point + axis * reach;
    (
        point_bone(shoulder, shoulder_point, elbow_point),
        point_bone(elbow, elbow_point, hand_point),
    )
}

fn point_bone(rest: Mat4, from: Vec3, to: Vec3) -> Mat4 {
    let (_, rotation, _) = rest.to_scale_rotation_translation();
    let adjust = Quat::from_rotation_arc(rotation * -Vec3::Y, (to - from).normalize());
    Mat4::from_rotation_translation(adjust * rotation, from)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ActorVertex {
    pub position: [f32; 4],
    pub color: [f32; 4],
    pub uv: [f32; 2],
    pub tile: u32,
}

pub struct Face {
    pub points: [Vec3; 4],
    pub normal: Vec3,
    tint: [f32; 3],
    pub uv: [[f32; 2]; 4],
    pub tile: u32,
}

#[derive(Default)]
pub(crate) struct HeldItemMeshes {
    stone: Vec<Face>,
    stone_axe: Vec<Face>,
    stone_shovel: Vec<Face>,
    stone_hoe: Vec<Face>,
    igniter: Vec<Face>,
    crude_tool: Vec<Face>,
    stone_knife: Vec<Face>,
    stone_scythe: Vec<Face>,
    butcher_knife: Vec<Face>,
    fishing_spear: Vec<Face>,
    stone_hammer: Vec<Face>,
    stone_chisel: Vec<Face>,
    copper_chisel: Vec<Face>,
    fire_drill: Vec<Face>,
}

impl HeldItemMeshes {
    pub(crate) fn from_pixels(pixels: &[u8], large_icons: &materials::LargeIcons) -> Self {
        let build = |item| {
            let tile = materials::item_sprite(item).expect("registered held sprite");
            let start = tile as usize * materials::TILE_BYTES;
            extrude_sprite(
                tile,
                materials::large_icon_or(
                    large_icons,
                    tile,
                    &pixels[start..start + materials::TILE_BYTES],
                ),
            )
        };
        Self {
            stone: build(Item::StonePick),
            stone_axe: build(Item::StoneAxe),
            stone_shovel: build(Item::StoneShovel),
            stone_hoe: build(Item::Hoe),
            igniter: build(Item::Igniter),
            crude_tool: build(Item::CrudeStoneTool),
            stone_knife: build(Item::StoneKnife),
            stone_scythe: build(Item::StoneScythe),
            butcher_knife: build(Item::ButcherKnife),
            fishing_spear: build(Item::StoneFishingSpear),
            stone_hammer: build(Item::StoneHammer),
            stone_chisel: build(Item::StoneChisel),
            copper_chisel: build(Item::CopperChisel),
            fire_drill: build(Item::FireDrill),
        }
    }

    fn get(&self, item: Item) -> Option<&[Face]> {
        let faces = match item {
            Item::StonePick => &self.stone,
            Item::StoneAxe => &self.stone_axe,
            Item::StoneShovel => &self.stone_shovel,
            Item::Hoe => &self.stone_hoe,
            Item::Igniter => &self.igniter,
            Item::CrudeStoneTool => &self.crude_tool,
            Item::StoneKnife => &self.stone_knife,
            Item::StoneScythe => &self.stone_scythe,
            Item::ButcherKnife => &self.butcher_knife,
            Item::StoneFishingSpear => &self.fishing_spear,
            Item::StoneHammer => &self.stone_hammer,
            Item::StoneChisel => &self.stone_chisel,
            Item::CopperChisel => &self.copper_chisel,
            Item::FireDrill => &self.fire_drill,
            _ => return None,
        };
        (!faces.is_empty()).then_some(faces)
    }
}

pub(crate) fn extrude_sprite(tile: u32, pixels: &[u8]) -> Vec<Face> {
    const HALF_DEPTH: f32 = 0.5 / materials::TILE_EDGE as f32;
    let edge = match pixels.len() {
        materials::TILE_BYTES => materials::TILE_EDGE as i32,
        materials::LARGE_ICON_BYTES => materials::LARGE_ICON_EDGE as i32,
        _ => unreachable!("item sprite must have a supported RGBA size"),
    };
    let opaque = |x, y| {
        (0..edge).contains(&x)
            && (0..edge).contains(&y)
            && pixels[((y * edge + x) * 4 + 3) as usize] != 0
    };
    let point = |x: i32, y: i32, z| {
        Vec3::new(
            x as f32 / edge as f32 - 0.5,
            0.5 - y as f32 / edge as f32,
            z,
        )
    };
    let mut faces = [-HALF_DEPTH, HALF_DEPTH]
        .map(|z| Face {
            points: [
                point(0, edge, z),
                point(edge, edge, z),
                point(0, 0, z),
                point(edge, 0, z),
            ],
            normal: Vec3::Z * z.signum(),
            tint: [1.0; 3],
            uv: UV,
            tile,
        })
        .into_iter()
        .collect::<Vec<_>>();
    for y in 0..edge {
        for x in 0..edge {
            if !opaque(x, y) {
                continue;
            }
            let pixel_uv = [
                (x as f32 + 0.5) / edge as f32,
                (y as f32 + 0.5) / edge as f32,
            ];
            for (dx, dy, from, to, normal) in [
                (-1, 0, [x, y], [x, y + 1], -Vec3::X),
                (1, 0, [x + 1, y], [x + 1, y + 1], Vec3::X),
                (0, -1, [x, y], [x + 1, y], Vec3::Y),
                (0, 1, [x, y + 1], [x + 1, y + 1], -Vec3::Y),
            ] {
                if !opaque(x + dx, y + dy) {
                    faces.push(Face {
                        points: [
                            point(from[0], from[1], -HALF_DEPTH),
                            point(to[0], to[1], -HALF_DEPTH),
                            point(from[0], from[1], HALF_DEPTH),
                            point(to[0], to[1], HALF_DEPTH),
                        ],
                        normal,
                        tint: [1.0; 3],
                        uv: [pixel_uv; 4],
                        tile,
                    });
                }
            }
        }
    }
    faces
}

impl Face {
    fn vertices(&self, transform: Mat4, light: f32, hurt: f32) -> [ActorVertex; 6] {
        let color = self.color(light, hurt);
        TRIANGLES.map(|i| ActorVertex {
            position: (transform * self.points[i].extend(1.0)).to_array(),
            color,
            uv: self.uv[i],
            tile: self.tile,
        })
    }

    pub fn color(&self, light: f32, hurt: f32) -> [f32; 4] {
        let shade = light * (0.64 + 0.34 * self.normal.dot(Vec3::new(-0.36, 0.79, 0.47)).max(0.0));
        let mut tint = self.tint;
        if (self.tile == SOLID || self.tile >= materials::CHARACTER_MODEL_START) && hurt > 0.0 {
            tint = std::array::from_fn(|i| tint[i] + ([1.0, 0.035, 0.03][i] - tint[i]) * hurt);
        }
        [tint[0] * shade, tint[1] * shade, tint[2] * shade, 1.0]
    }
}

fn box_faces(
    faces: &mut Vec<Face>,
    joint: Mat4,
    min: [f32; 3],
    max: [f32; 3],
    tint: [f32; 3],
    tile: impl Fn([i32; 3]) -> (u32, [f32; 2]),
) {
    use block_mesh::{RIGHT_HANDED_Y_UP_CONFIG as QUADS, UnorientedQuad};
    let quad = UnorientedQuad {
        minimum: [0; 3],
        width: 1,
        height: 1,
    };
    for face in QUADS.faces {
        let normal = face.signed_normal().to_array();
        let (tile, scale) = tile(normal);
        faces.push(Face {
            points: face.quad_mesh_positions(&quad, 1.0).map(|point| {
                joint.transform_point3(Vec3::from_slice(&std::array::from_fn::<_, 3, _>(|axis| {
                    min[axis] + (max[axis] - min[axis]) * point[axis]
                })))
            }),
            normal: joint
                .transform_vector3(Vec3::from_slice(&normal.map(|v| v as f32)))
                .normalize(),
            tint,
            uv: face
                .tex_coords(QUADS.u_flip_face, true, &quad)
                .map(|uv| [uv[0] * scale[0], uv[1] * scale[1]]),
            tile,
        });
    }
}

fn part(faces: &mut Vec<Face>, joint: Mat4, min: [f32; 3], max: [f32; 3], tint: [f32; 3]) {
    box_faces(faces, joint, min, max, tint, |_| (SOLID, [1.0; 2]));
}

#[derive(Clone, Copy)]
enum SkinPart {
    Head,
    Torso,
    RightArm,
    LeftArm,
    RightLeg,
    LeftLeg,
}

impl SkinPart {
    fn first_tile(self, skin: PlayerSkin) -> u32 {
        skin.first_tile() + self as u32 * 6
    }
}

fn appearance(skin: PlayerSkin) -> Option<&'static crate::character_model::CharacterModel> {
    let PlayerSkin::Model(index) = skin else {
        return None;
    };
    crate::character_assets::models().get(index)
}

fn pivot(skin: PlayerSkin, part: SkinPart, default: Vec3) -> Vec3 {
    appearance(skin).map_or(default, |model| Vec3::from(model.pivots[part as usize]))
}

fn append_character_part(
    faces: &mut Vec<Face>,
    model: &crate::character_model::CharacterModel,
    part: SkinPart,
    transform: impl Fn(Vec3) -> Vec3,
) {
    for face in model
        .faces
        .iter()
        .filter(|face| face.joint == part as usize)
    {
        let points = face.points.map(|point| transform(Vec3::from(point)));
        let cross = (points[1] - points[0]).cross(points[2] - points[0]);
        let normal = cross.try_normalize().unwrap_or(Vec3::from(face.normal));
        faces.push(Face {
            points,
            normal,
            tint: [0.92; 3],
            uv: face.uv,
            tile: materials::CHARACTER_MODEL_START + face.tile,
        });
    }
}

fn skin_part(
    faces: &mut Vec<Face>,
    piece: SkinPart,
    skin: PlayerSkin,
    joint: Mat4,
    min: [f32; 3],
    max: [f32; 3],
    [top, bottom]: [f32; 2],
) {
    if let Some(model) = appearance(skin) {
        append_character_part(faces, model, piece, |point| joint.transform_point3(point));
        return;
    }
    let start = faces.len();
    let layer = piece.first_tile(skin);
    box_faces(faces, joint, min, max, [0.92; 3], |normal| {
        let index = match normal {
            [0, 0, 1] => 0,
            [0, 0, -1] => 1,
            [1, 0, 0] => 2,
            [-1, 0, 0] => 3,
            [0, 1, 0] => 4,
            _ => 5,
        };
        (layer + index, [1.0; 2])
    });
    let inverse = joint.inverse();
    let low = Vec3::from_slice(&min);
    let size = Vec3::from_slice(&max) - low;
    for face in &mut faces[start..] {
        face.uv = face.points.map(|point| {
            let p = (inverse.transform_point3(point) - low) / size;
            let y = top + (1.0 - p.y) * (bottom - top);
            match face.tile - layer {
                0 => [p.x, y],
                1 => [1.0 - p.x, y],
                2 => [1.0 - p.z, y],
                3 => [p.z, y],
                4 => [p.x, p.z],
                _ => [p.x, 1.0 - p.z],
            }
            .map(|v| v.clamp(0.0, 1.0))
        });
    }
}

fn arm(
    faces: &mut Vec<Face>,
    hand: Hand,
    skin: PlayerSkin,
    shoulder: Mat4,
    bend: f32,
    armored: bool,
) -> Mat4 {
    let elbow = elbow_joint(shoulder, bend);
    arm_parts(faces, hand, skin, shoulder, elbow, armored);
    wrist_joint(elbow)
}

fn elbow_joint(shoulder: Mat4, bend: f32) -> Mat4 {
    shoulder * Mat4::from_translation(-Vec3::Y * UPPER_ARM) * Mat4::from_rotation_x(bend)
}

fn wrist_joint(elbow: Mat4) -> Mat4 {
    elbow * Mat4::from_translation(Vec3::new(0.0, -0.272, 0.036))
}

fn arm_parts(
    faces: &mut Vec<Face>,
    hand: Hand,
    skin: PlayerSkin,
    shoulder: Mat4,
    elbow: Mat4,
    armored: bool,
) {
    let piece = if hand == Hand::Main {
        SkinPart::RightArm
    } else {
        SkinPart::LeftArm
    };
    if armored {
        part(
            faces,
            shoulder,
            [-0.103, -0.219, -0.104],
            [0.103, 0.025, 0.104],
            STEEL,
        );
    }
    if let Some(model) = appearance(skin) {
        append_character_part(faces, model, piece, |mut point| {
            if point.y < -UPPER_ARM {
                point.y += UPPER_ARM;
                elbow.transform_point3(point)
            } else {
                shoulder.transform_point3(point)
            }
        });
        return;
    }
    skin_part(
        faces,
        piece,
        skin,
        shoulder,
        [-0.090, -0.258, -0.090],
        [0.090, 0.005, 0.090],
        [0.0, 0.45],
    );
    skin_part(
        faces,
        piece,
        skin,
        elbow,
        [-0.089, -0.302, -0.089],
        [0.089, 0.012, 0.089],
        [0.45, 1.0],
    );
}

pub fn preview(
    look: [f32; 2],
    equipment: &[Option<Stack>; 4],
    held: [Option<Stack>; 2],
    skin: PlayerSkin,
) -> Vec<Face> {
    let [turn, tilt] = look;
    let root = Mat4::from_rotation_x(tilt * 0.16)
        * Mat4::from_rotation_y(turn * 0.52)
        * Mat4::from_translation(-Vec3::Y * 0.86);
    avatar(
        root,
        [turn * 0.55, tilt * 0.55],
        equipment,
        held.map(|item| (item.map(HeldItem::from_stack), GesturePose::default())),
        skin,
        AvatarGait::default(),
    )
    .0
}

#[derive(Default)]
struct AvatarGait {
    stride: f32,
    crouch: f32,
    run: f32,
    phase: f32,
}

fn avatar(
    root: Mat4,
    [turn, tilt]: [f32; 2],
    equipment: &[Option<Stack>; 4],
    held: [(Option<HeldItem>, GesturePose); 2],
    skin: PlayerSkin,
    AvatarGait {
        stride,
        crouch,
        run,
        phase,
    }: AvatarGait,
) -> (Vec<Face>, [[f32; 3]; 2]) {
    let mut faces = Vec::with_capacity(145);
    let mut hands = [[0.0; 3]; 2];
    let carried = held.into_iter().find_map(|(item, _)| carcass_state(item));
    let lean = (0.16 + 0.025 * phase.cos().abs()) * run;
    let twist = 0.11 * stride * run;
    let pelvis = Vec3::Y * 0.653;
    let torso = root
        * Mat4::from_translation(pelvis)
        * Mat4::from_rotation_x(lean)
        * Mat4::from_rotation_y(twist)
        * Mat4::from_translation(-pelvis);
    let hips = root
        * Mat4::from_translation(pelvis)
        * Mat4::from_rotation_y(-0.55 * twist)
        * Mat4::from_translation(-pelvis);
    skin_part(
        &mut faces,
        SkinPart::Torso,
        skin,
        torso,
        [-0.222, 0.652, -0.130],
        [0.222, 1.246, 0.130],
        [0.0, 1.0],
    );
    if equipment[1].is_some() {
        part(
            &mut faces,
            torso,
            [-0.238, 0.82, -0.149],
            [0.238, 1.244, 0.149],
            STEEL,
        );
    }
    let head = torso
        * Mat4::from_translation(pivot(skin, SkinPart::Head, Vec3::new(0.0, 1.241, 0.0)))
        * Mat4::from_rotation_y(turn - twist)
        * Mat4::from_rotation_x(tilt - 0.85 * lean);
    skin_part(
        &mut faces,
        SkinPart::Head,
        skin,
        head,
        [-0.203, 0.0, -0.185],
        [0.203, 0.404, 0.185],
        [0.0, 1.0],
    );
    if equipment[0].is_some() {
        part(
            &mut faces,
            head,
            [-0.220, 0.296, -0.199],
            [0.220, 0.416, 0.199],
            HELMET,
        );
        part(
            &mut faces,
            head,
            [-0.230, 0.278, -0.207],
            [0.230, 0.301, 0.221],
            HELMET_EDGE,
        );
        part(
            &mut faces,
            head,
            [-0.220, 0.299, 0.195],
            [0.220, 0.314, 0.206],
            CUFF,
        );
    }
    for hand in Hand::BOTH {
        let side = -hand.side();
        let (item, pose) = held[hand as usize];
        let gesture = pose.strike + pose.use_item + pose.eat;
        let leg = if hand == Hand::Main {
            SkinPart::RightLeg
        } else {
            SkinPart::LeftLeg
        };
        const UPPER_LEG: f32 = 0.327;
        let hip = hips
            * Mat4::from_translation(pivot(skin, leg, Vec3::new(side * 0.111, 0.653, 0.0)))
            * Mat4::from_rotation_x(side * (0.62 + 0.20 * run) * stride - crouch * 0.17);
        let bend = run * (0.09 + 0.65 * (0.5 + 0.5 * side * phase.cos()).powi(2));
        let knee = hip * Mat4::from_translation(-Vec3::Y * UPPER_LEG) * Mat4::from_rotation_x(bend);
        if bend < 0.01 {
            skin_part(
                &mut faces,
                leg,
                skin,
                hip,
                [-0.108, -0.653, -0.108],
                [0.108, 0.001, 0.108],
                [0.0, 1.0],
            );
        } else if let Some(model) = appearance(skin) {
            append_character_part(&mut faces, model, leg, |mut point| {
                if point.y < -UPPER_LEG {
                    point.y += UPPER_LEG;
                    knee.transform_point3(point)
                } else {
                    hip.transform_point3(point)
                }
            });
        } else {
            skin_part(
                &mut faces,
                leg,
                skin,
                hip,
                [-0.108, -UPPER_LEG, -0.108],
                [0.108, 0.001, 0.108],
                [0.0, 0.5],
            );
            skin_part(
                &mut faces,
                leg,
                skin,
                knee,
                [-0.108, -0.326, -0.108],
                [0.108, 0.014, 0.108],
                [0.5, 1.0],
            );
        }
        if equipment[2].is_some() {
            part(
                &mut faces,
                hip,
                [-0.110, -UPPER_LEG, -0.122],
                [0.110, -0.018, 0.122],
                STEEL,
            );
            part(
                &mut faces,
                knee,
                [-0.110, -0.163, -0.122],
                [0.110, 0.004, 0.122],
                STEEL,
            );
        }
        if equipment[3].is_some() {
            part(
                &mut faces,
                knee,
                [-0.110, -0.327, -0.115],
                [0.110, -0.168, 0.135],
                STEEL,
            );
        }
        let arm_part = if hand == Hand::Main {
            SkinPart::RightArm
        } else {
            SkinPart::LeftArm
        };
        let pivot = pivot(skin, arm_part, Vec3::new(side * 0.309, 1.220, 0.0));
        let shoulder = torso * Mat4::from_translation(pivot);
        if let Some(state) = carried {
            let (reach, flexion) = if state == engine_core::content::CHICKEN_CARCASS {
                (-0.86, -0.29)
            } else {
                (-0.42, -0.53)
            };
            let pose =
                shoulder * Mat4::from_rotation_x(reach) * Mat4::from_rotation_z(-side * 0.13);
            let wrist = arm(
                &mut faces,
                hand,
                skin,
                pose,
                flexion,
                equipment[1].is_some(),
            );
            hands[hand as usize] = wrist.w_axis.truncate().to_array();
            continue;
        }
        let pump = run * (1.0 - gesture.max(pose.drink).min(1.0));
        let shoulder = shoulder
            * Mat4::from_rotation_z(side * (0.025 + 0.06 * pump))
            * Mat4::from_rotation_x(
                (if item.is_some() { -0.29 } else { -0.04 })
                    - side * (0.47 + 0.23 * pump) * stride
                    - 0.90 * gesture,
            );
        // In third person a rigid load rests above a bent forearm. Keep
        // the cutting board's separate grip through the hole in its end.
        let supported = item.is_some_and(|held| {
            held.item != Item::CuttingBoard && supported_item_model(held).is_some()
        });
        let bend = (if supported {
            -1.16 - 0.08 * pump
        } else if item.is_some() {
            -0.49 - 0.24 * pump
        } else {
            -0.07 - 0.74 * pump
        }) - 0.36 * gesture;
        let grip_at = |wrist: Mat4| {
            if supported {
                let size = 0.32;
                let grip = wrist
                    * Mat4::from_rotation_x(1.45)
                    * Mat4::from_translation(Vec3::new(side * 0.022, 0.073, 0.053))
                    * Mat4::from_rotation_x(0.12)
                    * Mat4::from_rotation_y(PI + side * 0.24)
                    * Mat4::from_translation(-Vec3::Y * (SUPPORTED_BASE_LIFT * size))
                    * Mat4::from_rotation_y(-HELD_VESSEL_TURN);
                (grip, size)
            } else {
                (
                    wrist * Mat4::from_rotation_x(0.70) * Mat4::from_rotation_z(side * 0.22),
                    0.20,
                )
            }
        };
        if pose.drink > 0.0 {
            let inverse = torso.inverse();
            let local = inverse * shoulder;
            let elbow = elbow_joint(local, bend);
            let wrist = wrist_joint(elbow);
            let mouth = (inverse * head).transform_point3(Vec3::new(
                side * if item.is_some() { 0.045 } else { 0.093 },
                0.11,
                0.25,
            ));
            let (rest, size) = grip_at(wrist);
            let grip = match item {
                Some(item) => drink_at_mouth(rest, item, size, mouth, side, pose.drink, pose.tip),
                None => Mat4::from_translation(wrist.w_axis.truncate().lerp(mouth, pose.drink)),
            };
            let pole = elbow
                .w_axis
                .truncate()
                .lerp(pivot + Vec3::new(side * 0.21, -0.16, 0.26), pose.drink);
            let wrist = item.map_or_else(
                || grip.w_axis.truncate(),
                |worn| drinking_wrist(worn, grip, size, side, pose.drink),
            );
            let (upper, forearm) = reach_joints(local, elbow, pivot, pole, wrist);
            arm_parts(
                &mut faces,
                hand,
                skin,
                torso * upper,
                torso * forearm,
                equipment[1].is_some(),
            );
            hands[hand as usize] = (torso * wrist_joint(forearm)).w_axis.truncate().to_array();
            if let Some(item) = item {
                item_faces(&mut faces, torso * grip, item, size);
            }
            continue;
        }
        let wrist = arm(
            &mut faces,
            hand,
            skin,
            shoulder,
            bend,
            equipment[1].is_some(),
        );
        hands[hand as usize] = wrist.w_axis.truncate().to_array();
        if let Some(item) = item {
            let (grip, size) = if item.item == Item::CuttingBoard {
                // Hang the board by its slotted +X end. The ordinary block grip
                // points the thin edge at the camera and buries it in the arm.
                let size = 0.32;
                let slot = Vec3::new(4.5 / 16.0, SUPPORTED_BASE_LIFT + 0.5 / 16.0, 0.0);
                let grip = wrist
                    * Mat4::from_translation(Vec3::new(side * 0.025, -0.046, 0.053))
                    * Mat4::from_rotation_x(1.9)
                    * Mat4::from_rotation_y(PI * 0.5)
                    * Mat4::from_translation(-slot * size)
                    * Mat4::from_rotation_y(-HELD_VESSEL_TURN);
                (grip, size)
            } else {
                grip_at(wrist)
            };
            item_faces(&mut faces, grip, item, size);
        }
    }
    if let Some(state) = carried {
        let (height, distance) = if state == engine_core::content::CHICKEN_CARCASS {
            (0.77, 0.67)
        } else {
            (0.58, 0.82)
        };
        carried_carcass_faces(
            &mut faces,
            state,
            torso
                * Mat4::from_translation(Vec3::new(0.0, height, distance))
                * Mat4::from_rotation_y(PI)
                * Mat4::from_rotation_x(-0.22),
        );
    }
    (faces, hands)
}

fn carcass_state(held: Option<HeldItem>) -> Option<BlockState> {
    held?
        .block
        .filter(|&state| engine_core::content::carcass_item(state).is_some())
}

fn carried_carcass_faces(faces: &mut Vec<Face>, state: BlockState, pose: Mat4) {
    carcass_faces(faces, crate::mesh::carried_carcass_model(state), pose);
}

fn carcass_faces(faces: &mut Vec<Face>, mesh: &[crate::mesh::Vertex], pose: Mat4) {
    vessel_faces(
        faces,
        mesh,
        |[x, y, z]| pose.transform_point3(Vec3::new(x - 0.5, y, z - 0.5)),
        [1.0; 3],
        |layer| layer,
    );
}

fn fence_item_model(item: Item) -> Option<&'static [crate::mesh::Vertex]> {
    static FENCE: std::sync::OnceLock<Vec<crate::mesh::Vertex>> = std::sync::OnceLock::new();
    match item {
        Item::WoodFence => Some(FENCE.get_or_init(|| {
            let mut mesh = Vec::new();
            let fence = Some(engine_core::content::WOOD_FENCE);
            crate::mesh::fence_geometry(&mut mesh, [0.0; 3], [fence, None, fence, None]);
            mesh
        })),
        Item::FenceGate => Some(crate::mesh::gate_model(false)),
        _ => None,
    }
}

fn livestock_item_model(item: Item) -> Option<&'static [crate::mesh::Vertex]> {
    match item {
        Item::FeedTrough | Item::WaterTrough | Item::ManureTray | Item::TanningVat => {
            item.block().map(crate::mesh::livestock_fixture_model)
        }
        _ => None,
    }
}

fn palm_block_model(item: Item) -> Option<&'static [crate::mesh::Vertex]> {
    match item {
        Item::CuttingBoard => Some(crate::mesh::cutting_board_model()),
        Item::WoodenWaterwheel => Some(crate::mesh::waterwheel_item_model()),
        Item::ShortAxle => Some(crate::mesh::short_axle_model()),
        Item::StoneBoundChest => Some(crate::mesh::stone_chest_model()),
        _ => None,
    }
}

pub(crate) fn dropped_block_model(item: Item) -> Option<&'static [crate::mesh::Vertex]> {
    match item {
        Item::WoodenBox => Some(crate::mesh::wooden_box_model()),
        Item::SieveFrame => Some(crate::mesh::sieve_model(engine_core::content::SIEVE_FRAME)),
        _ => palm_block_model(item)
            .or_else(|| fence_item_model(item))
            .or_else(|| livestock_item_model(item)),
    }
}

pub(crate) fn append_dropped_block(
    vertices: &mut Vec<ActorVertex>,
    item: Item,
    model: &[crate::mesh::Vertex],
    pose: crate::mesh::EntityInstance,
    light: f32,
) {
    let mut faces = Vec::new();
    let height = item.block().map_or(1.0, |state| vertical_bounds(state)[1]);
    let transform = pose.block_model_transform();
    vessel_faces(
        &mut faces,
        model,
        |point| transform.transform_point3(Vec3::from(point) - Vec3::new(0.5, height * 0.5, 0.5)),
        [1.0; 3],
        |layer| layer,
    );
    vertices.extend(
        faces
            .into_iter()
            .flat_map(|face| face.vertices(Mat4::IDENTITY, 0.45 + 0.55 * light, 0.0)),
    );
}

pub(crate) fn dropped_models(
    drops: &[GroundDrop],
    eye: [f32; 3],
    blend: f32,
    light: impl Fn([f32; 3]) -> f32,
) -> Vec<ActorVertex> {
    let mut vertices = Vec::new();
    for drop in drops {
        let block = dropped_block_model(drop.stack.item);
        let carcass = drop
            .stack
            .block()
            .filter(|&state| engine_core::content::carcass_item(state).is_some());
        if block.is_none() && carcass.is_none() {
            continue;
        }
        let center = drop
            .flying_center(blend)
            .unwrap_or_else(|| drop.settled_center(blend));
        let range = Vec3::from(center).distance_squared(Vec3::from(eye));
        if range > 48.0 * 48.0 {
            continue;
        }
        if let Some(state) = carcass {
            let mut faces = Vec::new();
            let pose = Mat4::from_translation(Vec3::from(center) - 0.5 * Vec3::Y);
            carcass_faces(&mut faces, crate::mesh::carcass_model(state), pose);
            let illumination = 0.45 + light(center) * 0.55;
            vertices.extend(
                faces
                    .into_iter()
                    .flat_map(|face| face.vertices(Mat4::IDENTITY, illumination, 0.0)),
            );
        } else if let Some(model) = block
            && let Some(pose) = crate::mesh::dropping_block_pose(drop, blend)
        {
            append_dropped_block(
                &mut vertices,
                drop.stack.item,
                model,
                pose,
                light(pose.position()),
            );
        }
    }
    vertices
}

fn vessel_faces(
    faces: &mut Vec<Face>,
    mesh: &[crate::mesh::Vertex],
    point: impl Fn([f32; 3]) -> Vec3,
    tint: [f32; 3],
    tile: impl Fn(u32) -> u32,
) {
    for face in mesh.chunks_exact(6) {
        let opposite = face[3..]
            .iter()
            .copied()
            .find(|vertex| {
                face[..3]
                    .iter()
                    .all(|corner| corner.position != vertex.position)
            })
            .unwrap_or(face[4]);
        let vertices = [face[0], face[1], face[2], opposite];
        let points = vertices.map(|vertex| point(vertex.position));
        let normal = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalize();
        faces.push(Face {
            points,
            normal,
            tint,
            uv: vertices.map(|vertex| vertex.uv),
            tile: tile(vertices[0].layer),
        });
    }
}

fn wooden_cup_faces(faces: &mut Vec<Face>, joint: Mat4, item: Item, size: f32) {
    // Match the placed cups (handle and all), using the same liquid colour and
    // UVs in the player's hand. Unplaceable oils and juice use the empty shell.
    let state = item
        .placed_cup()
        .unwrap_or(engine_core::content::PLACED_CUP);
    let point = |[x, y, z]: [f32; 3]| {
        joint.transform_point3(
            (Vec3::new(x - 7.5 / 16.0, y, z - 0.5) * 2.15 + Vec3::Y * 0.32) * size,
        )
    };
    vessel_faces(
        faces,
        crate::mesh::placed_cup_model(state),
        point,
        [1.0; 3],
        |layer| layer,
    );
    let tint = match item {
        Item::CaneJuiceCup => [0.72, 0.68, 0.37],
        Item::RenderedAnimalOil => [0.80, 0.58, 0.23],
        Item::PeanutOil => [0.94, 0.64, 0.26],
        Item::CottonseedOil => [0.79, 0.70, 0.27],
        _ => return,
    };
    let [left, right, front, back] = [5.0, 10.0, 6.0, 10.0].map(|p| p / 16.0);
    let y = 3.0 / 16.0;
    faces.push(Face {
        points: [
            [left, y, back],
            [right, y, back],
            [left, y, front],
            [right, y, front],
        ]
        .map(point),
        normal: joint.transform_vector3(Vec3::Y).normalize(),
        tint,
        uv: UV,
        tile: SOLID,
    });
}

const HELD_VESSEL_TURN: f32 = 0.45;

fn held_bowl_point([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x - 0.5, y + SUPPORTED_BASE_LIFT, z - 0.5)
}

fn item_faces(faces: &mut Vec<Face>, grip: Mat4, held: HeldItem, size: f32) {
    let joint = grip * Mat4::from_rotation_y(HELD_VESSEL_TURN);
    if held.item == Item::CeramicJar {
        vessel_faces(
            faces,
            crate::mesh::held_jar_model(),
            |[x, y, z]| joint.transform_point3(Vec3::new(x - 0.5, y, z - 0.5) * size * 2.0),
            [1.0; 3],
            |layer| layer,
        );
        return;
    }
    if let Some((model, layer)) = supported_item_model(held) {
        let (base, _, extent) = supported_bounds(model);
        vessel_faces(
            faces,
            model,
            |p| {
                joint.transform_point3(
                    ((Vec3::from(p) - base) / extent + Vec3::Y * SUPPORTED_BASE_LIFT) * size,
                )
            },
            [1.; 3],
            |original| {
                if matches!(held.item, Item::FruitCake | Item::WoodSlab | Item::Snow) {
                    original
                } else {
                    layer
                }
            },
        );
        if uses_wooden_bowl(held.item) && held.item != Item::Bowl {
            let [lo, hi] = [3.8 / 16.0, 12.2 / 16.0];
            let y = 3.25 / 16.0;
            let (tile, tint) = match materials::meal_surface_layer(held.item) {
                Some(tile) => (tile, [1.; 3]),
                None if held.item == Item::FineSalt => (SOLID, [0.96, 0.94, 0.87]),
                None => (SOLID, [0.65, 0.08, 0.06]),
            };
            faces.push(Face {
                points: [[lo, y, hi], [hi, y, hi], [lo, y, lo], [hi, y, lo]]
                    .map(|p| joint.transform_point3(held_bowl_point(p) * size)),
                normal: joint.transform_vector3(Vec3::Y).normalize(),
                tint,
                uv: UV,
                tile,
            });
        }
        return;
    }
    if let Some(model) = dropped_block_model(held.item) {
        let lift = if matches!(held.item, Item::WoodenBox | Item::SieveFrame) {
            0.50
        } else {
            0.14
        };
        let point = |[x, y, z]: [f32; 3]| {
            joint.transform_point3(Vec3::new(x - 0.5, y + lift, z - 0.5) * size)
        };
        vessel_faces(faces, model, point, [1.0; 3], |layer| layer);
        return;
    }
    if matches!(
        held.item,
        Item::Cup
            | Item::WaterCup
            | Item::BoiledWaterCup
            | Item::MilkCup
            | Item::CaneJuiceCup
            | Item::RenderedAnimalOil
            | Item::PeanutOil
            | Item::CottonseedOil
    ) {
        wooden_cup_faces(faces, joint, held.item, size);
        return;
    }
    if let Some(tile) = held.sprite {
        let span = size * 0.68;
        let points = [
            [-span, -size * 0.20, 0.0],
            [span, -size * 0.20, 0.0],
            [-span, size * 1.18, 0.0],
            [span, size * 1.18, 0.0],
        ];
        let normal = grip.transform_vector3(Vec3::Z);
        faces.push(Face {
            points: points.map(|p| grip.transform_point3(Vec3::from_slice(&p))),
            normal: if normal.z < 0.0 { -normal } else { normal },
            tint: [1.0; 3],
            uv: UV,
            tile,
        });
    } else if let Some(state) = held.block {
        let edge = size * 0.50;
        let height = vertical_bounds(state)[1];
        box_faces(
            faces,
            joint,
            [-edge, size * 0.14, -edge],
            [edge, size * (height + 0.14), edge],
            [1.0; 3],
            |normal| (materials::surface_layer(state, normal, false), [1.0; 2]),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_seeds_use_their_inventory_sprites_and_the_wooden_box_uses_its_model() {
        let mut faces = Vec::new();
        for crop in engine_core::CropKind::ALL {
            if crop.planting_item() != Item::Seeds {
                continue;
            }
            let stack = Stack::seeds(engine_core::SeedLine::standard(crop), 1);
            faces.clear();
            item_faces(&mut faces, Mat4::IDENTITY, HeldItem::from_stack(stack), 0.2);
            assert_eq!(faces.len(), 1);
            assert_eq!(faces[0].tile, materials::seed_layer(crop));
        }

        faces.clear();
        item_faces(&mut faces, Mat4::IDENTITY, held(Item::StoneBoundChest), 0.2);
        let (model, layer) = supported_item_model(held(Item::StoneBoundChest)).unwrap();
        assert_eq!(model.len(), faces.len() * 6);
        assert!(faces.iter().all(|face| face.tile == layer));

        faces.clear();
        item_faces(&mut faces, Mat4::IDENTITY, held(Item::WoodenBox), 0.2);
        let box_model = crate::mesh::wooden_box_model();
        assert!(faces.len() > 6);
        assert_eq!(faces.len() * 6, box_model.len());
        for (face, mesh) in faces.iter().zip(box_model.chunks_exact(6)) {
            assert_eq!(face.tile, mesh[0].layer);
        }
    }

    #[test]
    fn carried_workstations_and_dishes_keep_their_geometry_in_both_hands() {
        use Item::*;
        for kind in [
            WoodSlab,
            Snow,
            AdvancedWorkbench,
            BreedingTable,
            BrickCharcoalPit,
            BrickDryerCore,
            BrickMold,
            BrickOven,
            CellarShelf,
            ChickenNest,
            ClayOilLamp,
            CompostBin,
            DryBakingTray,
            DryDinnerPlate,
            DryRamekin,
            DryingRack,
            FertilizerVat,
            FieldHeater,
            GrainCabinet,
            LargeGrainJar,
            LargeKilnCore,
            RootWaterOutlet,
            SeedWinnower,
            StoneStove,
            WaterMill,
            WaterMixer,
            WaterThresher,
            WetBakingTray,
            WetDinnerPlate,
            WetRamekin,
            WideWoodenWaterPipe,
            WoodTimberMachine,
            WoodenBellows,
            WoodenDamGate,
            DamOutlet,
            WoodenWaterMerger,
            WoodenFlume,
            WoodenLoom,
            WoodenPress,
            WoodenSprinkler,
            WoodenWaterJunction,
            WoodenWaterPipe,
            WoodenWaterTank,
            WoodenWaterValve,
            Bowl,
            GlassBottle,
            ConcentratedFruitPaste,
            CookedRice,
            FineSalt,
            FishSoup,
            GlassBoiledWater,
            GlassCup,
            GlassMilk,
            GlassRawWater,
            MeatSoup,
            Porridge,
            CuttingBoard,
            KitchenPrepBoard,
            KilnCore,
            KitchenBoilingPot,
            KitchenFryingPan,
        ] {
            let item = held(kind);
            let (model, layer) = supported_item_model(item)
                .unwrap_or_else(|| panic!("missing hand geometry: {kind:?}"));
            let (_, span, extent) = supported_bounds(model);
            assert!(span.min_element() > 0. && extent.is_finite(), "{kind:?}");
            if !matches!(kind, WoodSlab | Snow) {
                assert!(model.len() > 36, "{kind:?} fell back to a box");
            }
            let mut faces = Vec::new();
            item_faces(&mut faces, Mat4::IDENTITY, item, 0.2);
            let extra = usize::from(uses_wooden_bowl(kind) && kind != Bowl);
            assert_eq!(faces.len(), model.len() / 6 + extra, "{kind:?}");
            for (face, src) in faces.iter().zip(model.chunks_exact(6)) {
                assert_eq!(
                    &face.uv[..3],
                    &[src[0].uv, src[1].uv, src[2].uv],
                    "{kind:?}"
                );
                assert!(face.normal.is_finite(), "{kind:?}");
                if !matches!(kind, WoodSlab | Snow) {
                    assert_eq!(face.tile, layer, "{kind:?}");
                }
            }
            let stack = Some(Stack::new(kind, 1));
            let now = Instant::now();
            for hands in [[stack, None], [None, stack]] {
                let mut animation = Animation::default();
                animation.update_items(hands, now, true);
                let mesh =
                    animation.view_mesh(1.6, now, 0., &[None; 4], 1., &HeldItemMeshes::default());
                let mut visible = 0;
                for v in mesh.iter().filter(|v| v.tile == layer) {
                    let [x, y, _, w] = v.position;
                    assert!(w > 0.06 && x.abs() < w && y.abs() < w, "{kind:?}");
                    visible += 1;
                }
                assert!(visible > 0, "{kind:?}");
                let (world, wrists) = animation.world_model(
                    engine_core::Game::courtyard().player(),
                    now,
                    1.0,
                    &[None; 4],
                    1.0,
                );
                let wrist = Vec3::from(wrists[usize::from(hands[0].is_none())]);
                let mut count = 0;
                for v in world.iter().filter(|v| v.tile == layer) {
                    let p = Vec3::from_slice(&v.position);
                    assert!(p.is_finite() && p.distance(wrist) < 0.65, "{kind:?}");
                    count += 1;
                }
                assert!(count > 0, "missing third-person model for {kind:?}");
            }
        }
    }

    #[test]
    fn filled_bowls_share_the_open_wooden_mesh_and_add_their_own_surface() {
        let mut empty = Vec::new();
        item_faces(&mut empty, Mat4::IDENTITY, held(Item::Bowl), 0.2);
        assert!(empty.len() > 6);
        assert!(empty.iter().all(|face| face.tile == materials::BOWL_WOOD));
        for meal in engine_core::pot_meal_items()
            .filter(|item| !matches!(item, Item::FineSalt | Item::ConcentratedFruitPaste))
        {
            let mut filled = Vec::new();
            item_faces(&mut filled, Mat4::IDENTITY, held(meal), 0.2);
            assert_eq!(filled.len(), empty.len() + 1);
            for (left, right) in empty.iter().zip(&filled) {
                assert_eq!(left.points, right.points);
                assert_eq!(left.tile, right.tile);
            }
            assert_eq!(
                Some(filled.last().unwrap().tile),
                materials::meal_surface_layer(meal)
            );
        }
    }

    #[test]
    fn held_sprite_uses_32_texel_edges_with_the_existing_tool_depth() {
        let mut icon = [0u8; materials::LARGE_ICON_BYTES];
        let edge = materials::LARGE_ICON_EDGE as usize;
        icon[(7 * edge + 5) * 4 + 3] = 255;
        let faces = extrude_sprite(0, &icon);
        let sides = &faces[2..];
        assert_eq!(sides.len(), 4);
        let extent = |dimension: usize| {
            let coordinates = sides
                .iter()
                .flat_map(|face| face.points.iter().map(|point| point[dimension]));
            coordinates.clone().fold(f32::NEG_INFINITY, f32::max)
                - coordinates.fold(f32::INFINITY, f32::min)
        };
        assert_eq!(extent(0), 1.0 / 32.0);
        assert_eq!(extent(1), 1.0 / 32.0);
        assert_eq!(extent(2), 1.0 / 16.0);
    }

    #[test]
    fn registered_appearances_draw_pack_models_and_first_person_sleeves() {
        let items = HeldItemMeshes::from_pixels(
            &materials::default_pixels(),
            &materials::default_large_icons(),
        );
        for (index, model) in crate::character_assets::models().iter().enumerate() {
            let skin = PlayerSkin::Model(index);
            let pack = preview([0.3, -0.2], &[None; 4], [None; 2], skin);
            assert_eq!(pack.len(), model.faces.len());
            assert!(pack.iter().all(|face| {
                (materials::CHARACTER_MODEL_START..materials::PLAYER_SKIN_START)
                    .contains(&face.tile)
            }));
            let now = Instant::now();
            let first_person =
                Animation::with_skin(skin).view_mesh(1.6, now, 1.0, &[None; 4], 1.0, &items);
            let arm_faces = model
                .faces
                .iter()
                .filter(|face| face.joint == SkinPart::RightArm as usize)
                .count();
            assert!(arm_faces > 0);
            assert_eq!(first_person.len(), arm_faces * 6);
            assert!(first_person.iter().all(|vertex| {
                vertex
                    .position
                    .iter()
                    .all(|coordinate| coordinate.is_finite())
                    && (materials::CHARACTER_MODEL_START..materials::PLAYER_SKIN_START)
                        .contains(&vertex.tile)
            }));
        }
    }

    #[test]
    fn generated_items_have_front_back_and_only_exposed_texel_edges() {
        let mut pixels = vec![0; materials::TILE_BYTES];
        let size = materials::TILE_EDGE as usize;
        for x in [4, 5] {
            pixels[(12 * size + x) * 4 + 3] = 255;
        }
        let faces = extrude_sprite(1, &pixels);
        assert_eq!(faces.len(), 8);
        assert_eq!(faces.iter().filter(|face| face.normal.z == 0.0).count(), 6);
        assert_eq!(faces[1].points[0].z - faces[0].points[0].z, 1.0 / 16.0);
        let meshes = HeldItemMeshes::from_pixels(
            &materials::default_pixels(),
            &materials::default_large_icons(),
        );
        for item in [
            Item::StonePick,
            Item::StoneAxe,
            Item::StoneShovel,
            Item::Hoe,
            Item::Igniter,
        ] {
            let faces = meshes.get(item).unwrap();
            assert!(faces.len() > 8);
            assert_eq!(faces[1].points[0].z - faces[0].points[0].z, 1.0 / 16.0);
        }
    }

    fn held(item: Item) -> HeldItem {
        HeldItem::from_stack(Stack::new(item, 1))
    }

    #[test]
    fn cutting_board_preserves_the_placed_board_shape_and_uvs_in_both_hands_and_in_flight() {
        check_portable_model(Item::CuttingBoard, crate::mesh::cutting_board_model());
    }

    #[test]
    fn waterwheel_faces_the_player_in_both_hands_and_keeps_its_axle_and_uvs() {
        let model = crate::mesh::waterwheel_item_model();
        let (_, span, extent) = supported_bounds(model);
        assert!(span.x > 0.9 && span.y > 0.9 && span.z < 0.4 && extent == 1.);
        check_portable_model(Item::WoodenWaterwheel, model);
    }

    #[test]
    fn short_axle_is_a_supported_model_with_visible_ends() {
        let shaft = crate::mesh::short_axle_model();
        let (_, span, _) = supported_bounds(shaft);
        assert!(span.x > 0.9 && span.y < 0.4 && span.z < 0.4);
        check_portable_model(Item::ShortAxle, shaft);
    }

    fn check_portable_model(kind: Item, model: &[crate::mesh::Vertex]) {
        let item = held(kind);
        let (supported, tile) = supported_item_model(item).unwrap();
        assert!(std::ptr::eq(model, supported));
        assert!(std::ptr::eq(model, dropped_block_model(item.item).unwrap()));
        let mut faces = Vec::new();
        item_faces(&mut faces, Mat4::IDENTITY, item, 0.2);
        assert!(faces.len() > 6);
        assert_eq!(faces.len() * 6, model.len());
        for (face, src) in faces.iter().zip(model.chunks_exact(6)) {
            assert_eq!(face.tile, src[0].layer);
            assert_eq!(&face.uv[..3], &[src[0].uv, src[1].uv, src[2].uv]);
        }
        let now = Instant::now();
        let stack = Some(Stack::new(kind, 1));
        for items in [[stack, None], [None, stack]] {
            let mut animation = Animation::default();
            animation.update_items(items, now, true);
            let vertices =
                animation.view_mesh(1.6, now, 0., &[None; 4], 1., &HeldItemMeshes::default());
            let visible = vertices
                .iter()
                .filter(|v| v.tile == tile)
                .collect::<Vec<_>>();
            assert_eq!(visible.len(), model.len());
            assert!(visible.iter().all(|v| {
                let [x, y, _, w] = v.position;
                x.abs() < w && y.abs() < w
            }));
        }
    }

    #[test]
    fn idle_world_board_hangs_below_the_gripping_hand() {
        let now = Instant::now();
        let player = engine_core::Game::courtyard().player();
        let tile = crate::mesh::cutting_board_model()[0].layer;
        for hand in Hand::BOTH {
            let mut items = [None; 2];
            items[hand as usize] = Some(Stack::new(Item::CuttingBoard, 1));
            let mut animation = Animation::default();
            animation.update_items(items, now, true);
            let (mesh, hands) = animation.world_model(player, now, 1.0, &[None; 4], 1.0);
            let wrist_y = hands[hand as usize][1];
            assert!(
                mesh.iter()
                    .any(|v| v.tile == tile && v.position[1] < wrist_y - 0.15)
            );
        }
    }

    #[test]
    fn held_sieve_frame_uses_the_same_open_model_and_uvs_as_a_placed_frame() {
        let model = crate::mesh::sieve_model(engine_core::content::SIEVE_FRAME);
        let mut faces = Vec::new();
        item_faces(&mut faces, Mat4::IDENTITY, held(Item::SieveFrame), 0.179);
        assert!(faces.len() > 6);
        assert_eq!(faces.len(), model.len() / 6);
        for (actual, world) in faces.iter().zip(model.chunks_exact(6)) {
            assert_eq!(actual.tile, world[0].layer);
            assert_eq!(&actual.uv[..3], &[world[0].uv, world[1].uv, world[2].uv]);
        }
    }

    #[test]
    fn livestock_fixtures_use_their_model_and_are_in_the_first_person_view() {
        let now = Instant::now();
        for item in [
            Item::FeedTrough,
            Item::WaterTrough,
            Item::ManureTray,
            Item::TanningVat,
        ] {
            let model = dropped_block_model(item).unwrap();
            assert!(model.len() > 36);
            let texture = model[0].layer;
            let mut animation = Animation::default();
            animation.update_items([Some(Stack::new(item, 1)), None], now, true);
            for aspect in [1.6, 16.0 / 9.0] {
                let vertices = animation.view_mesh(
                    aspect,
                    now,
                    0.0,
                    &[None; 4],
                    1.0,
                    &HeldItemMeshes::default(),
                );
                let projected: Vec<_> = vertices.iter().filter(|v| v.tile == texture).collect();
                assert_eq!(projected.len(), model.len());
                assert!(
                    projected
                        .iter()
                        .filter(|vertex| {
                            let [x, y, _, w] = vertex.position;
                            w > 0.0 && x.abs() < w && y.abs() < w
                        })
                        .count()
                        * 2
                        > projected.len()
                );
            }
        }
    }

    #[test]
    fn animated_world_hand_moves_with_the_sprinting_body() {
        let now = Instant::now();
        let mut animation = Animation::default();
        let mut player = engine_core::Game::courtyard().player();
        animation.travel.phase = -PI * 0.5;
        animation.travel.stride = 0.9;
        animation.travel.run = 1.0;
        let (_, backstroke) = animation.world_model(player, now, 1.0, &[None; 4], 1.0);
        animation.travel.phase = PI * 0.5;
        let (_, running) = animation.world_model(player, now, 1.0, &[None; 4], 1.0);
        assert!(Vec3::from(backstroke[0]).distance(Vec3::from(running[0])) > 0.15);
        let shift = Vec3::new(3.0, 0.0, -2.0);
        player.feet = (Vec3::from(player.feet) + shift).to_array();
        let (_, after) = animation.world_model(player, now, 1.0, &[None; 4], 1.0);
        assert!(Vec3::from(after[0]).distance(Vec3::from(running[0]) + shift) < 0.001);
    }

    #[test]
    fn first_person_pick_uses_its_own_full_size_pose() {
        let now = Instant::now();
        let mut animation = Animation::default();
        animation.update_items([Some(Stack::new(Item::StonePick, 1)), None], now, true);
        let picks = HeldItemMeshes::from_pixels(
            &materials::default_pixels(),
            &materials::default_large_icons(),
        );
        let tile = materials::item_sprite(Item::StonePick).unwrap();
        for aspect in [0.80, 1.56] {
            let view = animation.view_mesh(aspect, now, 0.0, &[None; 4], 1.0, &picks);
            assert!(!view.is_empty() && view.iter().all(|v| v.tile == tile));
            let blade: Vec<_> = view
                .iter()
                .filter(|v| v.uv[1] > 0.0 && v.uv[1] < 0.48)
                .collect();
            assert!(!blade.is_empty());
            assert!(blade.iter().all(|v| {
                let [x, y, _, w] = v.position;
                w > 0.0 && x.abs() < w && y.abs() < w
            }));
        }
        assert_ne!(
            first_person_item(1.0, 0.0, 0.0, [0.0; 2], 1.56),
            first_person_item(1.0, 0.0, 0.4, [0.0; 2], 1.56)
        );
    }

    #[test]
    fn igniter_is_a_separate_held_mesh_that_swings() {
        let now = Instant::now();
        let mut animation = Animation::default();
        animation.update_items([Some(Stack::new(Item::Igniter, 1)), None], now, true);
        let meshes = HeldItemMeshes::from_pixels(
            &materials::default_pixels(),
            &materials::default_large_icons(),
        );
        let view = |animation: &Animation, time| {
            animation.view_mesh(1.56, time, 0.0, &[None; 4], 1.0, &meshes)
        };
        let rest = view(&animation, now);
        let tile = materials::item_sprite(Item::Igniter).unwrap();
        assert!(!rest.is_empty() && rest.iter().all(|v| v.tile == tile));
        animation.play(Hand::Main, Gesture::Swing, now);
        let moving = view(&animation, now + Duration::from_millis(100));
        assert_ne!(rest[0].position, moving[0].position);
    }

    #[test]
    fn inventory_head_turns_toward_all_four_cursor_quadrants() {
        let eyes = |look| {
            preview(look, &[None; 4], [None; 2], PlayerSkin::Explorer)
                .into_iter()
                .filter(|face| face.tile == SkinPart::Head.first_tile(PlayerSkin::Explorer))
                .max_by(|a, b| a.normal.z.total_cmp(&b.normal.z))
                .unwrap()
                .normal
        };
        assert_eq!(eyes([0.0, 0.0]), Vec3::Z);
        for x in [-0.45, 0.45] {
            for y in [-0.45, 0.45] {
                let gaze = eyes([x, y]);
                assert!(gaze.x * x > 0.0 && -gaze.y * y > 0.0, "{gaze:?}");
            }
        }
    }

    #[test]
    fn each_preset_has_its_own_tiles_in_the_inventory_and_both_world_views() {
        let now = Instant::now();
        let player = engine_core::Game::courtyard().player();
        let equipment = [None; 4];
        for skin in [
            PlayerSkin::Explorer,
            PlayerSkin::Prospector,
            PlayerSkin::Technician,
            PlayerSkin::Steve,
            PlayerSkin::Local,
        ] {
            let animation = Animation::with_skin(skin);
            let tiles = skin.first_tile()..skin.first_tile() + materials::PLAYER_SKIN_TILES;
            let preview = preview([0.0; 2], &equipment, [None; 2], skin);
            let (world, _) = animation.world_model(player, now, 1.0, &equipment, 1.0);
            let hands =
                animation.view_mesh(1.56, now, 1.0, &equipment, 1.0, &HeldItemMeshes::default());
            assert!(!preview.is_empty() && !world.is_empty() && !hands.is_empty());
            assert!(preview.iter().all(|face| tiles.contains(&face.tile)));
            assert!(
                world
                    .iter()
                    .chain(&hands)
                    .all(|vertex| tiles.contains(&vertex.tile))
            );
        }
    }
    use std::time::Duration;

    #[test]
    fn changing_one_hand_preserves_the_other_and_swaps_at_the_dip() {
        let now = Instant::now();
        let mut animation = Animation::default();
        animation.update_items(
            [
                Some(Stack::new(Item::Stone, 1)),
                Some(Stack::new(Item::Bread, 1)),
            ],
            now,
            true,
        );
        animation.update_items([None, Some(Stack::new(Item::Bread, 1))], now, false);
        assert_eq!(animation.hands[0].model(now).0, Some(held(Item::Stone)));
        let middle = now + Duration::from_millis(125);
        assert_eq!(animation.hands[0].model(middle), (None, 1.0));
        assert_eq!(
            animation.hands[1].model(middle),
            (Some(held(Item::Bread)), 0.0)
        );
        animation.play(Hand::Off, Gesture::Eat, middle);
        assert!(
            animation.hands[1]
                .gesture(now + Duration::from_millis(650))
                .eat
                > 0.7
        );
        assert_eq!(animation.hands[0].gesture(middle).eat, 0.0);
    }

    #[test]
    fn reselecting_during_a_switch_keeps_the_visible_pose_continuous() {
        let now = Instant::now();
        let mut grip = Grip::default();
        grip.update(Some(held(Item::Stone)), now, true);
        grip.update(Some(held(Item::Bread)), now, false);
        let halfway = now + Duration::from_millis(67);
        let pose = grip.model(halfway);
        grip.update(Some(held(Item::StonePick)), halfway, false);
        assert_eq!(grip.model(halfway), pose);
        assert_eq!(
            grip.model(now + Duration::from_millis(400)),
            (Some(held(Item::StonePick)), 0.0)
        );
    }

    #[test]
    fn first_person_shows_the_offhand_when_it_holds_an_item() {
        let now = Instant::now();
        let mut animation = Animation::default();
        let hands = animation.view_mesh(1.6, now, 0.0, &[None; 4], 1.0, &HeldItemMeshes::default());
        assert!(hands.iter().all(|v| v.position[0] > 0.0));
        animation.update_items([None, Some(Stack::new(Item::Bread, 1))], now, true);
        let hands = animation.view_mesh(1.6, now, 0.0, &[None; 4], 1.0, &HeldItemMeshes::default());
        assert!(hands.iter().any(|v| v.position[0] < 0.0));
    }

    #[test]
    fn drinking_holds_the_rim_at_the_lips_and_returns_without_an_equip_dip() {
        let now = Instant::now();
        for hand in Hand::BOTH {
            let side = hand.side();
            for item in [
                Item::WaterCup,
                Item::BoiledWaterCup,
                Item::MilkCup,
                Item::GlassRawWater,
                Item::GlassBoiledWater,
                Item::GlassMilk,
                Item::FishSoup,
                Item::Porridge,
                Item::CeramicJar,
                Item::Waterskin,
                Item::DurableWaterskin,
            ] {
                let mut animation = Animation::default();
                let index = hand as usize;
                let mut stacks = [None; 2];
                stacks[index] = Some(Stack::new(item, 1));
                animation.update_items(stacks, now, true);
                animation.play(hand, Gesture::Drink, now);
                let at = |t| now + Duration::from_millis(t);
                for t in [0, 350, 750, 1050, 1250, 1600, 1760, 2000] {
                    let pose = animation.hands[index].gesture(at(t));
                    assert_eq!(pose.eat + pose.bite, 0.0);
                    if (1050..=1600).contains(&t) {
                        assert_eq!((pose.drink, pose.tip), (1.0, 1.0));
                    }
                    let vertices = animation.view_mesh(
                        1.6,
                        at(t),
                        0.0,
                        &[None; 4],
                        1.0,
                        &HeldItemMeshes::default(),
                    );
                    assert!(
                        vertices
                            .iter()
                            .all(|v| v.position.iter().all(|p| p.is_finite())
                                && v.position[3] > 0.06)
                    );
                }
                for mouth in [
                    Vec3::new(0.026 * side, -0.105, -0.48),
                    Vec3::new(-side * 0.045, 1.35, 0.25),
                ] {
                    let rim = if item.is_waterskin() {
                        Vec3::new(1.36 * (11.0 / 16.0 - 0.5), 1.18 - 1.38 * 2.0 / 16.0, 0.0)
                    } else if item.is_sipped_from_bowl()
                        || engine_core::glass::VESSELS.contains(&item)
                    {
                        let (height, radius) = if item.is_sipped_from_bowl() {
                            (5., 5.5)
                        } else {
                            (7., 2.5)
                        };
                        Quat::from_rotation_y(HELD_VESSEL_TURN)
                            * Vec3::new(
                                0.,
                                height / 16. + SUPPORTED_BASE_LIFT,
                                -mouth.z.signum() * radius / 16.,
                            )
                    } else {
                        Vec3::Y
                    } * 0.2;
                    for tip in [0.0, 0.5, 1.0] {
                        let grip =
                            drink_at_mouth(Mat4::IDENTITY, held(item), 0.2, mouth, side, 1.0, tip);
                        assert!(grip.transform_point3(rim).distance(mouth) < 0.001);
                        assert!(grip.transform_vector3(Vec3::Y).z * mouth.z < 0.0);
                    }
                }
                if item.placed_cup().is_some() || item.is_sipped_from_bowl() {
                    let empty = if item.is_sipped_from_bowl() {
                        Item::Bowl
                    } else if engine_core::glass::VESSELS.contains(&item) {
                        Item::GlassCup
                    } else {
                        Item::Cup
                    };
                    stacks[index] = Some(Stack::new(empty, 1));
                    animation.update_items(stacks, at(1600), false);
                    assert_eq!(
                        animation.hands[index].model(at(1650)),
                        (Some(held(empty)), 0.0)
                    );
                }
                assert_eq!(animation.hands[index].gesture(at(2000)).drink, 0.0);
                animation.cancel(hand, at(1250));
                assert!((animation.hands[index].gesture(at(1350)).drink - 0.5).abs() < 0.001);
                assert_eq!(animation.hands[index].gesture(at(1450)).drink, 0.0);
            }
        }
    }

    #[test]
    fn food_reaches_the_center_from_either_hand() {
        let now = Instant::now();
        for hand in Hand::BOTH {
            let mut animation = Animation::default();
            let mut held = [None; 2];
            held[hand as usize] = Some(Stack::new(Item::Bread, 1));
            animation.update_items(held, now, true);
            animation.play(hand, Gesture::Eat, now);
            let mesh = animation.view_mesh(
                1.6,
                now + Duration::from_millis(750),
                0.0,
                &[None; 4],
                1.0,
                &HeldItemMeshes::default(),
            );
            let tile = materials::item_sprite(Item::Bread).unwrap();
            let vertices: Vec<_> = mesh.iter().filter(|v| v.tile == tile).collect();
            assert_eq!(vertices.len(), 6);
            let center = |axis| {
                vertices
                    .iter()
                    .map(|v| v.position[axis] / v.position[3])
                    .sum::<f32>()
                    / 6.0
            };
            let [x, y] = [center(0), center(1)];
            assert!(
                x.abs() < 0.025 && y.abs() < 0.065,
                "projected center: {x}, {y}"
            );
        }
    }

    #[test]
    fn eating_holds_the_food_close_and_folds_the_forearm_inward() {
        for hand in Hand::BOTH {
            let side = hand.side();
            let rest = Mat4::from_translation(Vec3::new(side * 0.55, -0.635, -0.53))
                * Mat4::from_rotation_x(1.91);
            let rest_elbow = elbow_joint(rest, -0.06);
            let grip = food_at_mouth(wrist_joint(rest_elbow), side, 0.223, 1.0, 0.5);
            let anchor = grip.w_axis.truncate();
            let (shoulder, elbow) = eating_joints(rest, rest_elbow, anchor, side, 1.0);
            let elbow_point = elbow.w_axis.truncate();
            let tip = elbow.transform_point3(-Vec3::Y * FOREARM_TO_GRIP);
            assert!((anchor - tip).length() < 0.003);
            assert!(side * (elbow_point.x - anchor.x) > 0.20);
            assert!(elbow_point.y < anchor.y && anchor.z > -0.55);
            assert!((elbow_point.distance(shoulder.w_axis.truncate()) - UPPER_ARM).abs() < 0.002);
        }
    }
}
