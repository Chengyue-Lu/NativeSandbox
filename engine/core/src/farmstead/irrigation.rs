use std::collections::{BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, BlockState, DenseSection, HorizontalFacing, World,
    content::{
        FluidKind, WOODEN_FLUME, WOODEN_FLUME_WEST, WOODEN_SPRINKLER, WOODEN_SPRINKLER_WEST,
        WOODEN_WATER_PIPE, WOODEN_WATER_PIPE_Y, WOODEN_WATER_PIPE_Z, WOODEN_WATER_TANK,
        WOODEN_WATER_VALVE, WOODEN_WATER_VALVE_OPEN, WOODEN_WATER_VALVE_OPEN_Z, is_farmland,
        is_solid,
    },
};

use super::Waterwheel;

const NEIGHBORS: [[i32; 3]; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];
pub(crate) const TANK_CAPACITY: u16 = 400;
const FILL_PER_SECOND: u16 = 18;
const MAX_FLUMES: usize = 40;
const MAX_PIPE_NODES: usize = 128;
const HEAD_MINIMUM: f32 = 0.5;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Tank {
    pub position: BlockPosition,
    pub amount: u16,
    #[serde(skip)]
    pub supplied: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Irrigation {
    pub tanks: Vec<Tank>,
    pub buckets: BTreeSet<BlockPosition>,
    #[serde(skip)]
    pub outlets: BTreeSet<BlockPosition>,
    #[serde(skip)]
    pub irrigated: BTreeSet<BlockPosition>,
}

impl Irrigation {
    pub fn empty(&self) -> bool {
        self.tanks.is_empty() && self.buckets.is_empty()
    }

    pub fn tank(&self, position: BlockPosition) -> Option<Tank> {
        self.tanks
            .binary_search_by_key(&position, |tank| tank.position)
            .ok()
            .map(|index| self.tanks[index])
    }

    pub fn tank_mut(&mut self, position: BlockPosition) -> Option<&mut Tank> {
        let index = self
            .tanks
            .binary_search_by_key(&position, |tank| tank.position)
            .ok()?;
        Some(&mut self.tanks[index])
    }

    pub fn place_tank(&mut self, position: BlockPosition) {
        if let Err(index) = self
            .tanks
            .binary_search_by_key(&position, |tank| tank.position)
        {
            self.tanks.insert(
                index,
                Tank {
                    position,
                    amount: 0,
                    supplied: false,
                },
            );
        }
    }

    pub fn remove_tank(&mut self, position: BlockPosition) {
        if let Ok(index) = self
            .tanks
            .binary_search_by_key(&position, |tank| tank.position)
        {
            self.tanks.remove(index);
        }
    }

    pub fn valid(&self, world: &World<DenseSection>, tanks: &BTreeSet<BlockPosition>) -> bool {
        self.tanks
            .iter()
            .map(|tank| tank.position)
            .eq(tanks.iter().copied())
            && self.tanks.iter().all(|tank| tank.amount <= TANK_CAPACITY)
            && self.buckets.iter().all(|&at| {
                world
                    .block(at)
                    .and_then(|state| Waterwheel::from_part(world, at, state))
                    .is_some_and(|wheel| wheel.center == at)
            })
    }

    pub fn pulse(&mut self, world: &World<DenseSection>) -> Option<BlockPosition> {
        self.outlets.clear();
        self.irrigated.clear();
        let mut proof = None;
        for tank in &mut self.tanks {
            tank.supplied = supply(world, tank.position, &self.buckets);
            if tank.supplied {
                tank.amount = tank
                    .amount
                    .saturating_add(FILL_PER_SECOND)
                    .min(TANK_CAPACITY);
            }
            if tank.amount == 0 || world.block(tank.position) != Some(WOODEN_WATER_TANK) {
                continue;
            }
            for (outlet, controlled) in connected_outlets(world, tank.position) {
                let surface = tank.position.0[1] as f32
                    + 0.125
                    + 0.75 * f32::from(tank.amount) / f32::from(TANK_CAPACITY);
                let nozzle = outlet.0[1] as f32 + 0.125;
                if surface - nozzle < HEAD_MINIMUM || self.outlets.contains(&outlet) {
                    continue;
                }
                for soil in coverage(world, outlet) {
                    if tank.amount == 0 {
                        break;
                    }
                    if self.irrigated.insert(soil) {
                        tank.amount -= 1;
                        self.outlets.insert(outlet);
                        if tank.supplied && controlled {
                            proof.get_or_insert(soil);
                        }
                    }
                }
            }
        }
        proof
    }
}

fn flume_flow(state: BlockState) -> Option<[i32; 3]> {
    (WOODEN_FLUME..=WOODEN_FLUME_WEST)
        .contains(&state)
        .then(|| HorizontalFacing::ALL[(state - WOODEN_FLUME) as usize].rotate([1, 0, 0]))
}

fn source_at(world: &World<DenseSection>, at: BlockPosition) -> bool {
    world
        .fluid_at(at)
        .is_some_and(|water| water.kind() == FluidKind::Water && water.level() >= 2)
}

fn supply(
    world: &World<DenseSection>,
    tank: BlockPosition,
    buckets: &BTreeSet<BlockPosition>,
) -> bool {
    NEIGHBORS
        .into_iter()
        .filter(|offset| offset[1] == 0)
        .any(|direction| {
            let Some(end) = tank.checked_offset(direction) else {
                return false;
            };
            let downstream = direction.map(|value| -value);
            flume_feeds(world, end, downstream, buckets)
                || end
                    .checked_offset([0, 1, 0])
                    .is_some_and(|raised| flume_feeds(world, raised, downstream, buckets))
        })
}

fn flume_feeds(
    world: &World<DenseSection>,
    end: BlockPosition,
    downstream: [i32; 3],
    buckets: &BTreeSet<BlockPosition>,
) -> bool {
    let Some(mut at) = world
        .block(end)
        .and_then(flume_flow)
        .filter(|&flow| flow == downstream)
        .map(|_| end)
    else {
        return false;
    };
    for _ in 0..MAX_FLUMES {
        let Some(flow) = world.block(at).and_then(flume_flow) else {
            return false;
        };
        let [dx, _, dz] = flow;
        let mut next = None;
        for rise in [0, 1] {
            let Some(upstream) = at.checked_offset([-dx, rise, -dz]) else {
                continue;
            };
            if source_at(world, upstream) {
                return true;
            }
            if let Some(center) = at.checked_offset([-2 * dx, rise - 1, -2 * dz])
                && buckets.contains(&center)
                && let Some(wheel) = world
                    .block(center)
                    .and_then(|state| Waterwheel::from_controller(center, state))
                && wheel.facing.rotate([0, 0, 1]) == flow
                && wheel.driven(world)
            {
                return true;
            }
            if world.block(upstream).and_then(flume_flow) == Some(flow) {
                next = Some(upstream);
                break;
            }
        }
        let Some(upstream) = next else { return false };
        at = upstream;
    }
    false
}

fn has_port(state: BlockState, direction: [i32; 3]) -> bool {
    match state {
        WOODEN_WATER_TANK => true,
        WOODEN_WATER_PIPE | WOODEN_WATER_VALVE_OPEN => direction[0] != 0,
        WOODEN_WATER_PIPE_Z | WOODEN_WATER_VALVE_OPEN_Z => direction[2] != 0,
        WOODEN_WATER_PIPE_Y => direction[1] != 0,
        WOODEN_SPRINKLER..=WOODEN_SPRINKLER_WEST => {
            HorizontalFacing::ALL[(state - WOODEN_SPRINKLER) as usize].rotate([-1, 0, 0])
                == direction
        }
        _ => false,
    }
}

fn connected_outlets(
    world: &World<DenseSection>,
    tank: BlockPosition,
) -> Vec<(BlockPosition, bool)> {
    let mut outlets = std::collections::BTreeMap::new();
    let mut queue = VecDeque::from([(tank, WOODEN_WATER_TANK, false)]);
    let mut visited = BTreeSet::from([(tank, false)]);
    while let Some((position, state, valved)) = queue.pop_front() {
        if matches!(state, WOODEN_SPRINKLER..=WOODEN_SPRINKLER_WEST) {
            outlets
                .entry(position)
                .and_modify(|covered| *covered |= valved)
                .or_insert(valved);
            continue;
        }
        for step in NEIGHBORS {
            if !has_port(state, step) {
                continue;
            }
            let Some(next) = position.checked_offset(step) else {
                continue;
            };
            let Some(next_state) = world
                .block(next)
                .filter(|&state| state != WOODEN_WATER_TANK)
            else {
                continue;
            };
            if !has_port(next_state, step.map(|n| -n)) {
                continue;
            }
            let controlled = valved
                || matches!(
                    next_state,
                    WOODEN_WATER_VALVE_OPEN | WOODEN_WATER_VALVE_OPEN_Z
                );
            if visited.len() < MAX_PIPE_NODES && visited.insert((next, controlled)) {
                queue.push_back((next, next_state, controlled));
            }
        }
    }
    outlets.into_iter().collect()
}

fn coverage(
    world: &World<DenseSection>,
    outlet: BlockPosition,
) -> impl Iterator<Item = BlockPosition> + '_ {
    (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dz| [dx, dz]))
        .filter_map(move |[dx, dz]| {
            let soil = outlet.checked_offset([dx, -3, dz])?;
            if world.block(soil).is_some_and(is_farmland)
                && [-2, -1].into_iter().all(|dy| {
                    outlet
                        .checked_offset([dx, dy, dz])
                        .and_then(|at| world.block(at))
                        .is_some_and(|state| !is_solid(state))
                })
            {
                Some(soil)
            } else {
                None
            }
        })
}

pub(crate) fn toggled_valve(state: BlockState) -> Option<BlockState> {
    match state {
        WOODEN_WATER_VALVE..=crate::content::WOODEN_WATER_VALVE_Z => Some(state + 2),
        WOODEN_WATER_VALVE_OPEN..=WOODEN_WATER_VALVE_OPEN_Z => Some(state - 2),
        _ => None,
    }
}

pub(super) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::{
        content::Item::*,
        guide::{Entry, Method, Part, Role},
    };
    for (title, fixtures, note) in [
        (
            "Feed a tank from upstream",
            &[WoodenFlume, WoodenWaterTank][..],
            "槽首接高岸有水深的来水。连成同向直槽，逐段等高或降一格。末段朝箱，从箱侧同高或高一格接入。",
        ),
        (
            "Lift water with buckets",
            &[
                WoodenWaterwheel,
                WaterwheelBuckets,
                WoodenFlume,
                WoodenWaterTank,
            ][..],
            "持提水斗右键木水轮装上，空手右键取下。水轮转动时，在上缘出水端接木槽，顺轮面向外引水至箱。停轮后可继续使用箱内存水。",
        ),
        (
            "Irrigate from a tank",
            &[
                WoodenWaterTank,
                WoodenWaterPipe,
                WoodenWaterValve,
                WoodenSprinkler,
            ][..],
            "水箱有水，且水面比喷口高至少半格时才能喷洒。喷头装在耕地上方第三格，下方避开实心遮挡。木管按轴向接通，右键开阀。持续来水经开阀支路浇到实际耕地后，记为结业成果。",
        ),
    ] {
        let mut entry = Entry::from_rule(
            Method::Processing,
            title,
            "farmstead/irrigation.rs",
            fixtures
                .iter()
                .copied()
                .map(|item| Part::one(Role::Station, item, 0))
                .collect(),
        );
        entry.note = note;
        entries.push(entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AIR, BlockEdit, SectionPosition, content::FARMLAND, farmstead::WATERWHEEL};

    fn level_world() -> World<DenseSection> {
        World::new([SectionPosition::new([0; 3]).unwrap()])
    }

    #[test]
    fn gravity_supply_wets_only_a_controlled_link_with_enough_head() {
        let mut world = level_world();
        let tank = BlockPosition([6, 4, 7]);
        let valve = BlockPosition([7, 4, 7]);
        let nozzle = BlockPosition([8, 4, 7]);
        let field = BlockPosition([8, 1, 7]);
        let source = BlockPosition([4, 4, 7]);
        world
            .apply(&[
                BlockEdit {
                    position: source,
                    state: FluidKind::Water.source(),
                },
                BlockEdit {
                    position: BlockPosition([5, 4, 7]),
                    state: WOODEN_FLUME,
                },
                BlockEdit {
                    position: tank,
                    state: WOODEN_WATER_TANK,
                },
                BlockEdit {
                    position: valve,
                    state: WOODEN_WATER_VALVE,
                },
                BlockEdit {
                    position: nozzle,
                    state: WOODEN_SPRINKLER,
                },
                BlockEdit {
                    position: field,
                    state: FARMLAND,
                },
            ])
            .unwrap();
        let mut farm = Irrigation::default();
        farm.place_tank(tank);
        assert_eq!(farm.pulse(&world), None);
        assert!(farm.tank(tank).unwrap().supplied);
        assert_eq!(farm.tank(tank).unwrap().amount, FILL_PER_SECOND);

        world
            .apply(&[BlockEdit {
                position: valve,
                state: WOODEN_WATER_VALVE_OPEN,
            }])
            .unwrap();
        assert_eq!(farm.pulse(&world), None);
        assert!((0..25).any(|_| farm.pulse(&world) == Some(field)));
        assert!(farm.outlets.contains(&nozzle));
        assert!(farm.irrigated.contains(&field));

        world
            .apply(&[BlockEdit {
                position: source,
                state: AIR,
            }])
            .unwrap();
        let retained = farm.tank(tank).unwrap().amount;
        assert_eq!(farm.pulse(&world), None);
        assert!(!farm.tank(tank).unwrap().supplied);
        assert_eq!(farm.tank(tank).unwrap().amount, retained - 1);
        world
            .apply(&[BlockEdit {
                position: valve,
                state: WOODEN_WATER_VALVE,
            }])
            .unwrap();
        assert_eq!(farm.pulse(&world), None);
        assert!(!farm.outlets.contains(&nozzle));
        assert_eq!(farm.tank(tank).unwrap().amount, retained - 1);
    }

    #[test]
    fn buckets_raise_lower_world_water_to_a_higher_sprinkler() {
        let mut world = level_world();
        let center = BlockPosition([6, 3, 6]);
        let tank = BlockPosition([6, 4, 9]);
        let field = BlockPosition([6, 1, 12]);
        let water = FluidKind::Water;
        let mut edits: Vec<_> = WATERWHEEL
            .blueprint()
            .cells()
            .map(|(offset, state)| BlockEdit {
                position: center.checked_offset(offset).unwrap(),
                state,
            })
            .collect();
        edits.extend([
            BlockEdit {
                position: BlockPosition([6, 1, 4]),
                state: water.source(),
            },
            BlockEdit {
                position: BlockPosition([6, 1, 5]),
                state: water.flow_state(6),
            },
            BlockEdit {
                position: BlockPosition([6, 4, 8]),
                state: WOODEN_FLUME + 1,
            },
            BlockEdit {
                position: tank,
                state: WOODEN_WATER_TANK,
            },
            BlockEdit {
                position: BlockPosition([6, 4, 10]),
                state: WOODEN_WATER_VALVE_OPEN_Z,
            },
            BlockEdit {
                position: BlockPosition([6, 4, 11]),
                state: WOODEN_WATER_PIPE_Z,
            },
            BlockEdit {
                position: BlockPosition([6, 4, 12]),
                state: WOODEN_SPRINKLER + 1,
            },
            BlockEdit {
                position: field,
                state: FARMLAND,
            },
        ]);
        world.apply(&edits).unwrap();
        let mut farm = Irrigation::default();
        farm.place_tank(tank);
        assert_eq!(farm.pulse(&world), None);
        assert_eq!(farm.tank(tank).unwrap().amount, 0);

        farm.buckets.insert(center);
        assert!((0..30).any(|_| farm.pulse(&world) == Some(field)));
        assert!(farm.tank(tank).unwrap().supplied);
        farm.buckets.remove(&center);
        let retained = farm.tank(tank).unwrap().amount;
        assert_eq!(farm.pulse(&world), None);
        assert_eq!(farm.tank(tank).unwrap().amount, retained - 1);
    }
}
