use std::collections::{BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, BlockState, DenseSection, HorizontalFacing, TroughContents, World,
    content::{
        FluidKind, WATER_TROUGH, WOODEN_FLUME, WOODEN_FLUME_WEST, WOODEN_SPRINKLER,
        WOODEN_SPRINKLER_WEST, WOODEN_WATER_PIPE, WOODEN_WATER_PIPE_Y, WOODEN_WATER_PIPE_Z,
        WOODEN_WATER_TANK, WOODEN_WATER_VALVE, WOODEN_WATER_VALVE_OPEN, WOODEN_WATER_VALVE_OPEN_Z,
        is_farmland, is_solid,
    },
    husbandry::Troughs,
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
const HEAD_UNITS: i64 = 1024;
const HEAD_MINIMUM: i64 = HEAD_UNITS / 2;
const SURFACE_BOTTOM: i64 = 200; // The inside of the authored tank is just above 3/16.
const SURFACE_TOP: i64 = 880;
const TROUGH_FLOW_PER_SECOND: u16 = 6;

fn surface_offset(amount: u16) -> i64 {
    SURFACE_BOTTOM + (SURFACE_TOP - SURFACE_BOTTOM) * i64::from(amount) / i64::from(TANK_CAPACITY)
}

impl Tank {
    pub fn surface(self) -> f32 {
        surface_offset(self.amount) as f32 / HEAD_UNITS as f32
    }

    fn reaches(self, end: Outlet) -> bool {
        let rise = i64::from(end.position.0[1]) - i64::from(self.position.0[1]);
        let port = match end.kind {
            OutletKind::Sprinkler => HEAD_UNITS / 8,
            OutletKind::Trough => HEAD_UNITS / 4,
        };
        surface_offset(self.amount) - (rise * HEAD_UNITS + port) >= HEAD_MINIMUM
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OutletKind {
    Sprinkler,
    Trough,
}

#[derive(Clone, Copy, Debug)]
struct Outlet {
    position: BlockPosition,
    valve: Option<BlockPosition>,
    kind: OutletKind,
}

#[derive(Default)]
pub(crate) struct Delivery {
    pub field: Option<BlockPosition>,
    pub zones: Option<BlockPosition>,
    pub trough: Option<BlockPosition>,
}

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

    pub fn pulse(&mut self, world: &World<DenseSection>, troughs: &mut Troughs) -> Delivery {
        self.outlets.clear();
        self.irrigated.clear();
        let mut delivered = Delivery::default();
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
            let mut zones: Vec<(BlockPosition, Vec<BlockPosition>)> = Vec::new();
            for outlet in connected_outlets(world, tank.position) {
                if !tank.reaches(outlet) || self.outlets.contains(&outlet.position) {
                    continue;
                }
                match outlet.kind {
                    OutletKind::Trough => {
                        let stock = troughs
                            .at(outlet.position)
                            .unwrap_or(TroughContents::Water(0));
                        if !matches!(stock, TroughContents::Water(_)) {
                            continue;
                        }
                        let transfer = (stock.capacity() - stock.points())
                            .min(tank.amount)
                            .min(TROUGH_FLOW_PER_SECOND);
                        if transfer > 0 {
                            troughs.set(
                                outlet.position,
                                Some(TroughContents::Water(stock.points() + transfer)),
                            );
                            tank.amount -= transfer;
                            delivered.trough.get_or_insert(outlet.position);
                        }
                    }
                    OutletKind::Sprinkler => {
                        let footprint: Vec<_> = coverage(world, outlet.position).collect();
                        for &soil in &footprint {
                            if tank.amount == 0 {
                                break;
                            }
                            if self.irrigated.insert(soil) {
                                tank.amount -= 1;
                                self.outlets.insert(outlet.position);
                                if tank.supplied && outlet.valve.is_some() {
                                    delivered.field.get_or_insert(soil);
                                }
                            }
                        }
                        if let Some(valve) = outlet.valve
                            && self.outlets.contains(&outlet.position)
                            && tank.supplied
                            && delivered.zones.is_none()
                        {
                            if zones.iter().any(|(other_valve, other)| {
                                *other_valve != valve
                                    && other.iter().any(|at| !footprint.contains(at))
                                    && footprint.iter().any(|at| !other.contains(at))
                            }) {
                                delivered.zones = Some(tank.position);
                            }
                            zones.push((valve, footprint));
                        }
                    }
                }
            }
        }
        delivered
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
        WATER_TROUGH => direction[1] == 0,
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

fn connected_outlets(world: &World<DenseSection>, tank: BlockPosition) -> Vec<Outlet> {
    let mut outlets = Vec::new();
    let mut queue = VecDeque::from([(tank, WOODEN_WATER_TANK, None)]);
    let mut visited = BTreeSet::from([tank]);
    while let Some((position, state, valve)) = queue.pop_front() {
        let kind = match state {
            WOODEN_SPRINKLER..=WOODEN_SPRINKLER_WEST => Some(OutletKind::Sprinkler),
            WATER_TROUGH => Some(OutletKind::Trough),
            _ => None,
        };
        if let Some(kind) = kind {
            outlets.push(Outlet {
                position,
                valve,
                kind,
            });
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
            if has_port(next_state, step.map(|n| -n))
                && visited.len() < MAX_PIPE_NODES
                && visited.insert(next)
            {
                let next_valve = valve.or_else(|| {
                    matches!(
                        next_state,
                        WOODEN_WATER_VALVE_OPEN | WOODEN_WATER_VALVE_OPEN_Z
                    )
                    .then_some(next)
                });
                queue.push_back((next, next_state, next_valve));
            }
        }
    }
    outlets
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
            "Supply drinking water to a trough",
            &[WoodenWaterTank, WoodenWaterPipe, WaterTrough][..],
            "把木管接到水槽的同层侧面。箱内水面够高时按实际缺口补水，满槽停止耗水。",
        ),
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
        let mut troughs = Troughs::default();
        farm.place_tank(tank);
        assert_eq!(farm.pulse(&world, &mut troughs).field, None);
        assert!(farm.tank(tank).unwrap().supplied);
        assert_eq!(farm.tank(tank).unwrap().amount, FILL_PER_SECOND);

        world
            .apply(&[BlockEdit {
                position: valve,
                state: WOODEN_WATER_VALVE_OPEN,
            }])
            .unwrap();
        assert_eq!(farm.pulse(&world, &mut troughs).field, None);
        assert!((0..25).any(|_| farm.pulse(&world, &mut troughs).field == Some(field)));
        assert!(farm.outlets.contains(&nozzle));
        assert!(farm.irrigated.contains(&field));

        world
            .apply(&[BlockEdit {
                position: source,
                state: AIR,
            }])
            .unwrap();
        let retained = farm.tank(tank).unwrap().amount;
        assert_eq!(farm.pulse(&world, &mut troughs).field, None);
        assert!(!farm.tank(tank).unwrap().supplied);
        assert_eq!(farm.tank(tank).unwrap().amount, retained - 1);
        world
            .apply(&[BlockEdit {
                position: valve,
                state: WOODEN_WATER_VALVE,
            }])
            .unwrap();
        assert_eq!(farm.pulse(&world, &mut troughs).field, None);
        assert!(!farm.outlets.contains(&nozzle));
        assert_eq!(farm.tank(tank).unwrap().amount, retained - 1);
    }

    #[test]
    fn independently_valved_zones_and_trough_receive_only_their_actual_share() {
        let mut world = level_world();
        let tank = BlockPosition([7, 4, 7]);
        let west = BlockPosition([5, 4, 7]);
        let east = BlockPosition([9, 4, 7]);
        let west_valve = BlockPosition([6, 4, 7]);
        let east_valve = BlockPosition([8, 4, 7]);
        let trough = BlockPosition([7, 4, 9]);
        let cells = [
            (tank, WOODEN_WATER_TANK),
            (BlockPosition([7, 4, 5]), FluidKind::Water.source()),
            (BlockPosition([7, 4, 6]), WOODEN_FLUME + 1),
            (BlockPosition([7, 4, 8]), WOODEN_WATER_PIPE_Z),
            (trough, WATER_TROUGH),
            (west, WOODEN_SPRINKLER + 2),
            (east, WOODEN_SPRINKLER),
            (west_valve, WOODEN_WATER_VALVE_OPEN),
            (east_valve, WOODEN_WATER_VALVE_OPEN),
            (west.checked_offset([0, -3, 0]).unwrap(), FARMLAND),
            (east.checked_offset([0, -3, 0]).unwrap(), FARMLAND),
        ];
        world
            .apply(&cells.map(|(position, state)| BlockEdit { position, state }))
            .unwrap();
        let mut farm = Irrigation::default();
        farm.place_tank(tank);
        let mut troughs = Troughs::default();
        let capacity = TroughContents::Water(0).capacity();
        troughs.set(trough, Some(TroughContents::Water(capacity)));
        farm.tank_mut(tank).unwrap().amount = TANK_CAPACITY;
        let delivery = farm.pulse(&world, &mut troughs);
        assert_eq!(delivery.zones, Some(tank));
        assert_eq!(delivery.trough, None);
        assert_eq!(farm.outlets, BTreeSet::from([west, east]));
        assert_eq!(farm.tank(tank).unwrap().amount, TANK_CAPACITY - 2);

        let drank = 3;
        troughs.consume(&BTreeSet::from([trough]), [drank, 0, 0]);
        world
            .apply(&[BlockEdit {
                position: west_valve,
                state: WOODEN_WATER_VALVE,
            }])
            .unwrap();
        let delivery = farm.pulse(&world, &mut troughs);
        assert_eq!(delivery.zones, None);
        assert_eq!(delivery.trough, Some(trough));
        assert_eq!(farm.outlets, BTreeSet::from([east]));
        assert_eq!(troughs.at(trough), Some(TroughContents::Water(capacity)));
        assert_eq!(farm.tank(tank).unwrap().amount, TANK_CAPACITY - 1 - drank);

        world
            .apply(&[
                BlockEdit {
                    position: west_valve,
                    state: WOODEN_WATER_VALVE_OPEN,
                },
                BlockEdit {
                    position: east_valve,
                    state: WOODEN_WATER_VALVE,
                },
            ])
            .unwrap();
        assert_eq!(farm.pulse(&world, &mut troughs).zones, None);
        assert_eq!(farm.outlets, BTreeSet::from([west]));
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
        let mut troughs = Troughs::default();
        farm.place_tank(tank);
        assert_eq!(farm.pulse(&world, &mut troughs).field, None);
        assert_eq!(farm.tank(tank).unwrap().amount, 0);

        farm.buckets.insert(center);
        assert!((0..30).any(|_| farm.pulse(&world, &mut troughs).field == Some(field)));
        assert!(farm.tank(tank).unwrap().supplied);
        farm.buckets.remove(&center);
        let retained = farm.tank(tank).unwrap().amount;
        assert_eq!(farm.pulse(&world, &mut troughs).field, None);
        assert_eq!(farm.tank(tank).unwrap().amount, retained - 1);
    }
}
