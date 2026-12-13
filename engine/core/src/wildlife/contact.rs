use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    Animal, AnimalKind, BlockedWalks, LAND_RADIUS, LeadAnchor, OFFSET_SCALE, foot_drop,
    horizontal_distance, land_body_fits, land_support, valid_home,
};
use crate::{
    BlockEdit, BlockPosition, DenseSection, Player, World, collision, content::WOOD_FENCE,
    terrain::hash,
};

const MAX_SPEED: f32 = 0.16;
const MAX_SHIFT: f32 = 1.5;
const DAMPING: f32 = 0.55;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct Motion {
    previous: [i16; 2],
    shift: [i16; 2],
    velocity: [i16; 2],
    tick: u64,
}

impl Motion {
    #[cfg(test)]
    pub(super) fn stationary_shift(shift: [i16; 2]) -> Self {
        Self {
            previous: shift,
            shift,
            ..Self::default()
        }
    }

    pub(super) fn valid(&self) -> bool {
        self.previous
            .into_iter()
            .chain(self.shift)
            .all(|value| f32::from(value).abs() <= MAX_SHIFT * OFFSET_SCALE)
            && self
                .velocity
                .into_iter()
                .all(|value| f32::from(value).abs() <= MAX_SPEED * OFFSET_SCALE + 1.0)
    }

    pub(super) fn is_idle(&self) -> bool {
        self.previous == [0; 2] && self.shift == [0; 2] && self.velocity == [0; 2]
    }

    pub(super) fn at(self, tick: u64) -> [f32; 2] {
        units(if tick < self.tick {
            self.previous
        } else {
            self.shift
        })
    }

    pub(super) fn interpolated(self, tick: u64, fraction: f32) -> [f32; 2] {
        if tick != self.tick {
            return self.at(tick);
        }
        let previous = units(self.previous);
        let shift = units(self.shift);
        std::array::from_fn(|axis| previous[axis] + (shift[axis] - previous[axis]) * fraction)
    }

    pub(super) fn anchor(&mut self, tick: u64) {
        self.previous = [0; 2];
        self.shift = [0; 2];
        self.tick = if self.is_idle() { 0 } else { tick };
    }
}

fn units(value: [i16; 2]) -> [f32; 2] {
    value.map(|component| f32::from(component) / OFFSET_SCALE)
}

fn fixed(value: [f32; 2]) -> [i16; 2] {
    value.map(|component| (component * OFFSET_SCALE).round() as i16)
}

fn limit([x, z]: [f32; 2], maximum: f32) -> [f32; 2] {
    let speed = x.hypot(z);
    if speed > maximum {
        [x * maximum / speed, z * maximum / speed]
    } else {
        [x, z]
    }
}

#[derive(Clone, Copy)]
struct Body {
    index: usize,
    id: u64,
    feet: [f32; 3],
    radius: f32,
    height: f32,
    aquatic: bool,
    walking: Option<[f32; 2]>,
}

fn supported(animal: &Animal, world: &World<DenseSection>, feet: [f32; 3]) -> bool {
    let (at, _) = animal.body_location(feet);
    if animal.kind == AnimalKind::Fish {
        world.water_presence(at) == Some(true)
    } else {
        land_support(world, at)
    }
}

fn shifted([x, y, z]: [f32; 3], [dx, dz]: [f32; 2]) -> [f32; 3] {
    [x + dx, y, z + dz]
}

pub(super) fn edit_traps(
    animal: &Animal,
    world: &World<DenseSection>,
    edit: BlockEdit,
    tick: u64,
) -> bool {
    let feet = animal.pose(tick, 0.0).feet;
    let scale = animal.scale();
    let body = collision::body(feet, LAND_RADIUS * scale, animal.kind.height() * scale);
    collision::edit_traps(world, edit, body, |offset| {
        supported(animal, world, shifted(feet, offset))
    })
}

pub(super) fn clear_overlap(
    animal: &mut Animal,
    world: &World<DenseSection>,
    tick: u64,
    blocked_walks: &mut BlockedWalks,
) {
    let feet = animal.pose(tick, 0.0).feet;
    let scale = animal.scale();
    let body = collision::body(feet, LAND_RADIUS * scale, animal.kind.height() * scale);
    let Some(offset) = collision::exit(world, body, |offset| {
        supported(animal, world, shifted(feet, offset))
    }) else {
        return;
    };
    animal.stop_at_obstacle(world, shifted(feet, offset), tick, blocked_walks);
}

pub(super) fn advance(
    animals: &mut [Animal],
    player: Player,
    world: &World<DenseSection>,
    tick: u64,
    blocked_walks: &mut BlockedWalks,
) -> [f32; 2] {
    if animals.is_empty() {
        return [0.0; 2];
    }
    let [x, _, z] = player.feet.map(|axis| axis.floor() as i32);
    let mut cells = BTreeMap::<_, Vec<Body>>::new();
    for (index, &animal) in animals.iter().enumerate() {
        if horizontal_distance(animal.position, [x, z]) > 64 {
            continue;
        }
        let feet = animal.pose(tick, 0.0).feet;
        let (cell, _) = animal.body_location(feet);
        if world.block(cell).is_none() {
            continue;
        }
        let [x, _, z] = cell.0;
        let scale = animal.scale();
        let radius = match animal.kind {
            AnimalKind::Cow => 0.42,
            AnimalKind::Sheep => 0.37,
            AnimalKind::Pig => 0.35,
            AnimalKind::Chicken => 0.22,
            AnimalKind::Fish => 0.18,
        };
        let body = Body {
            index,
            id: animal.id,
            feet,
            radius: radius * scale,
            height: animal.kind.height() * scale,
            aquatic: animal.kind == AnimalKind::Fish,
            walking: animal.walking_direction(tick),
        };
        cells.entry([x, z]).or_default().push(body);
    }

    let mut forces = vec![[0.0; 2]; animals.len()];
    let player_cell = [x, z];
    let player_pose = player;
    let (radius, height) = player.contact_size();
    let player = Body {
        index: animals.len(),
        id: 0,
        feet: player.feet,
        radius,
        height,
        aquatic: player.swimming,
        walking: None,
    };
    let mut player_force = [0.0; 2];
    for (&[x, z], bucket) in &cells {
        for &body in bucket {
            if x.abs_diff(player_cell[0]).max(z.abs_diff(player_cell[1])) <= 1 {
                let push = separation(body, player);
                for axis in 0..2 {
                    forces[body.index][axis] += push[axis];
                    player_force[axis] -= push[axis];
                }
            }
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if let Some(neighbors) = cells.get(&[x + dx, z + dz]) {
                        for &other in neighbors.iter().filter(|other| other.index > body.index) {
                            let [first, second] = animal_separation(body, other);
                            for axis in 0..2 {
                                forces[body.index][axis] += first[axis];
                                forces[other.index][axis] += second[axis];
                            }
                        }
                    }
                }
            }
        }
    }
    let next = tick.saturating_add(1);
    for bucket in cells.into_values() {
        for Body { index, feet, .. } in bucket {
            let animal = &mut animals[index];
            let pull = leash_pull(*animal, feet, player_pose, world);
            for axis in 0..2 {
                forces[index][axis] += pull[axis];
            }
            let contact = animal.contact;
            let stationary = contact.previous == contact.shift
                && contact.velocity == [0; 2]
                && animal.motion.is_none_or(|motion| motion.end() <= tick);
            if forces[index] != [0.0; 2] || (!contact.is_idle() && !stationary) {
                advance_one(animal, world, feet, forces[index], next, blocked_walks);
            }
            if animal.kind != AnimalKind::Fish
                && let Some(motion) = animal
                    .motion
                    .filter(|motion| motion.tick <= tick && tick < motion.end())
                && !land_body_fits(
                    world,
                    animal.pose(next, 0.0).feet,
                    animal.kind,
                    animal.scale(),
                )
            {
                animal.stop_at_obstacle(world, feet, next, blocked_walks);
                if motion.tick == tick {
                    animal.recenter_after_blockage(world, next);
                }
            }
        }
    }
    limit(player_force, MAX_SPEED)
}

fn height_overlap(a: Body, b: Body) -> f32 {
    (a.feet[1] + a.height).min(b.feet[1] + b.height) - a.feet[1].max(b.feet[1])
}

fn animal_separation(a: Body, b: Body) -> [[f32; 2]; 2] {
    let push = separation(a, b);
    if a.aquatic || push == [0.0; 2] {
        return [push, push.map(|axis| -axis)];
    }
    let weight = (height_overlap(a, b) / a.height.min(b.height)).clamp(0.0, 1.0);
    let push = push.map(|axis| axis * weight);
    let dot = |a: [f32; 2], b: [f32; 2]| a[0] * b[0] + a[1] * b[1];
    let crossing = match (a.walking, b.walking) {
        (Some(a), Some(b)) => dot(a, b) < 0.8,
        (a, b) => a.is_some() || b.is_some(),
    };
    let steer = |push, direction: Option<[f32; 2]>| {
        let Some([x, z]) = direction.filter(|&heading| crossing && dot(push, heading) < 0.0) else {
            return push;
        };
        // Walkers yield sideways instead of pushing back along each other's route.
        let side = [-z, x];
        let lateral = dot(push, side);
        let amount = lateral.abs().max(-0.5 * dot(push, [x, z]));
        let sign = if lateral < -0.001 { -1.0 } else { 1.0 };
        side.map(|axis| axis * amount * sign)
    };
    [
        steer(push, a.walking),
        steer(push.map(|axis| -axis), b.walking),
    ]
}

fn separation(a: Body, b: Body) -> [f32; 2] {
    if a.aquatic != b.aquatic || height_overlap(a, b) <= 0.0 {
        return [0.0; 2];
    }
    let [x, z] = [a.feet[0] - b.feet[0], a.feet[2] - b.feet[2]];
    let radius = a.radius + b.radius;
    let distance = x.hypot(z);
    if distance >= radius {
        return [0.0; 2];
    }
    let direction = if distance > 0.001 {
        [x / distance, z / distance]
    } else {
        let (first, second) = (a.id.min(b.id), a.id.max(b.id));
        let angle = (hash(first ^ second.rotate_left(17), 0, 0) & 255) as f32
            * (std::f32::consts::TAU / 256.0);
        let sign = if a.id == first { 1.0 } else { -1.0 };
        [angle.cos() * sign, angle.sin() * sign]
    };
    direction.map(|axis| axis * 0.075 * (1.0 - distance / radius))
}

fn leash_pull(
    animal: Animal,
    feet: [f32; 3],
    player: Player,
    world: &World<DenseSection>,
) -> [f32; 2] {
    let Some(anchor) = animal.lead else {
        return [0.0; 2];
    };
    let slack = anchor.slack();
    let point = match anchor {
        LeadAnchor::Player => player.feet,
        LeadAnchor::Fence(post) if world.block(post) == Some(WOOD_FENCE) => {
            let [x, y, z] = post.0.map(|axis| axis as f32);
            [x + 0.5, y, z + 0.5]
        }
        LeadAnchor::Fence(_) => return [0.0; 2],
    };
    let delta = [point[0] - feet[0], point[2] - feet[2]];
    let distance = delta[0].hypot(delta[1]);
    if distance <= slack {
        return [0.0; 2];
    }
    let force = ((distance - slack) * 0.065).min(0.13);
    delta.map(|axis| axis / distance * force)
}

fn advance_one(
    animal: &mut Animal,
    world: &World<DenseSection>,
    feet: [f32; 3],
    force: [f32; 2],
    tick: u64,
    blocked_walks: &mut BlockedWalks,
) {
    let old = animal.contact.shift;
    let shift = units(old);
    let velocity = units(animal.contact.velocity);
    let mut velocity = limit(
        std::array::from_fn(|axis| velocity[axis] * DAMPING + force[axis]),
        MAX_SPEED,
    );
    for axis in &mut velocity {
        if axis.abs() < 0.002 {
            *axis = 0.0;
        }
    }
    let target = limit(
        std::array::from_fn(|axis| shift[axis] + velocity[axis]),
        MAX_SHIFT,
    );
    let base = animal.walk_pose(tick, 0.0).feet;
    let (cell, _) = animal.body_location(base);
    let floor = foot_drop(world, cell, animal.kind);
    let fits = |offset| {
        let center = shifted(base, units(offset));
        let tile = |dx: f32, dz: f32| {
            BlockPosition([
                (center[0] + dx).floor() as i32,
                cell.0[1],
                (center[2] + dz).floor() as i32,
            ])
        };
        if animal.kind == AnimalKind::Fish {
            [-LAND_RADIUS, LAND_RADIUS].into_iter().all(|dx| {
                [-LAND_RADIUS, LAND_RADIUS]
                    .into_iter()
                    .all(|dz| valid_home(world, tile(dx, dz), animal.kind))
            })
        } else {
            let ground = tile(0.0, 0.0);
            land_support(world, ground)
                && foot_drop(world, ground, animal.kind) == floor
                && land_body_fits(world, center, animal.kind, animal.scale())
        }
    };
    // Test the stored coordinates. If rounding would push us into the wall,
    // keep the next representable point toward the previous displacement.
    let fitting_shift = |proposed: [f32; 2]| {
        let nearest = fixed(proposed);
        if fits(nearest) {
            return Some(nearest);
        }
        let toward_previous = std::array::from_fn(|axis| {
            let units = proposed[axis] * OFFSET_SCALE;
            let units = if proposed[axis] >= shift[axis] {
                units.floor()
            } else {
                units.ceil()
            };
            units as i16
        });
        (toward_previous != nearest && fits(toward_previous)).then_some(toward_previous)
    };
    // Try sliding along a wall, then keep the current footprint if the planned step is blocked.
    let hold = limit([feet[0] - base[0], feet[2] - base[2]], MAX_SHIFT);
    let crosses_step = animal.kind != AnimalKind::Fish
        && animal.motion.is_some_and(|motion| {
            motion.tick < tick && tick <= motion.end() && motion.changes_height(animal.position)
        });
    let resolved = if crosses_step {
        // The timed rise/drop belongs to the selected step. A sideways shift here
        // could reach the riser before lifting or leave the tread before landing.
        Some([0; 2])
    } else {
        [
            target,
            [target[0], shift[1]],
            [shift[0], target[1]],
            shift,
            hold,
        ]
        .into_iter()
        .find_map(fitting_shift)
    };
    let Some(shift) = resolved else {
        animal.stop_at_obstacle(world, feet, tick, blocked_walks);
        return;
    };
    let motion = Motion {
        previous: old,
        shift,
        tick,
        velocity: std::array::from_fn(|axis| {
            let moved = shift[axis] - old[axis];
            let max = (MAX_SPEED * OFFSET_SCALE).round() as i16;
            moved.clamp(-max, max)
        }),
    };
    animal.contact = if motion.is_idle() {
        Motion::default()
    } else {
        motion
    };
}
