use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, BlockState, DenseSection, HorizontalFacing, TroughContents, World,
    content::{
        FluidKind, WOODEN_FLUME, WOODEN_FLUME_WEST, WOODEN_SPRINKLER, WOODEN_SPRINKLER_WEST,
        WOODEN_WATER_PIPE, WOODEN_WATER_PIPE_Y, WOODEN_WATER_PIPE_Z, WOODEN_WATER_TANK,
        WOODEN_WATER_VALVE, WOODEN_WATER_VALVE_OPEN, WOODEN_WATER_VALVE_OPEN_Z,
        irrigation_brick_facing, is_farmland, is_solid, is_water_trough,
    },
    husbandry::Troughs,
};

use super::{
    RATED_WHEEL_FLOW, RoutedWheel, Waterwheel,
    dam::{self, DamReading, is_gate},
    hydraulics::{Node, allocate, reachability},
    mixing::{self, DoseRequest, LIQUID_UNIT, Mixing, VAT_CAPACITY},
};
use crate::content::{
    WIDE_WATER_PIPE, WIDE_WATER_PIPE_Y, WIDE_WATER_PIPE_Z, WOODEN_WATER_JUNCTION,
    WOODEN_WATER_JUNCTION_WEST,
};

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

const HEAD_UNITS: i64 = 1024;

const SURFACE_BOTTOM: i64 = 200; // The inside of the authored tank is just above 3/16.
const SURFACE_TOP: i64 = 880;
const TROUGH_FLOW_PER_SECOND: u16 = 6;
const NARROW_LIMIT: u32 = 12;
const WIDE_LIMIT: u32 = 24;

fn surface_offset(amount: u16) -> i64 {
    SURFACE_BOTTOM + (SURFACE_TOP - SURFACE_BOTTOM) * i64::from(amount) / i64::from(TANK_CAPACITY)
}

impl Tank {
    pub(crate) fn whole_room(self) -> u16 {
        TANK_CAPACITY - self.amount
    }

    pub fn surface(self) -> f32 {
        surface_offset(self.amount) as f32 / HEAD_UNITS as f32
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OutletKind {
    Sprinkler,
    Paddy,
    Trough,
    Mixer,
    Mill,
    MotherVat,
    TreeRoots,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Outlet {
    position: BlockPosition,
    valve: Option<BlockPosition>,
    kind: OutletKind,
}

#[derive(Default)]
pub(crate) struct Delivery {
    pub gravity_fill: Option<BlockPosition>,
    pub lifted_fill: Option<BlockPosition>,
    pub valved_soils: BTreeSet<BlockPosition>,
    pub watered_paddy: bool,
    pub zones: Option<BlockPosition>,
    pub trough: Option<BlockPosition>,
    pub tailwater: Option<BlockPosition>,
    pub watered_trees: bool,
    pub fertilized: Option<BlockPosition>,
    pub mill_water: BTreeMap<BlockPosition, u16>,
    mill_requests: BTreeMap<BlockPosition, u16>,
    tree_requests: BTreeSet<BlockPosition>,
    fertilizer: BTreeMap<(BlockPosition, BlockPosition), BlockPosition>,
    dosing: BTreeMap<BlockPosition, Vec<DoseRequest>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FlowReading {
    pub received: u32,
    pub requested: u32,
    pub reachable: bool,
    pub pressure: u32,
    pub shortage: u32,
    pub length: u32,
    pub capacity: u32,
}

#[derive(Default)]
struct SourceDelivery {
    consumed: u32,
    outlets: BTreeSet<BlockPosition>,
    fields: BTreeSet<BlockPosition>,
}

fn head_at(at: BlockPosition) -> i64 {
    i64::from(at.0[1]) * HEAD_UNITS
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
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub dams: BTreeSet<BlockPosition>,
    #[serde(skip)]
    pub dam_readings: BTreeMap<BlockPosition, DamReading>,
    #[serde(skip)]
    pub flow_readings: BTreeMap<BlockPosition, FlowReading>,
    #[serde(skip)]
    pub dam_ports: BTreeMap<BlockPosition, Vec<BlockPosition>>,
    #[serde(skip)]
    pub tank_fill: BTreeMap<BlockPosition, u16>,
    #[serde(skip)]
    pub routed_wheels: BTreeMap<BlockPosition, RoutedWheel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) priority: Vec<BlockPosition>,
    #[serde(skip)]
    pub(crate) dispatch: super::transmission::Dispatch,
    #[serde(skip)]
    circuits: BTreeMap<BlockPosition, CachedNetwork>,
    #[serde(skip)]
    pub outlets: BTreeSet<BlockPosition>,
    #[serde(skip)]
    pub irrigated: BTreeSet<BlockPosition>,
    #[serde(skip)]
    pub paddy_ready: BTreeSet<BlockPosition>,
    #[serde(skip)]
    pub watered_roots: BTreeSet<BlockPosition>,
}

impl Irrigation {
    pub fn empty(&self) -> bool {
        self.tanks.is_empty()
            && self.buckets.is_empty()
            && self.dams.is_empty()
            && self.priority.is_empty()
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
            self.circuits.remove(&position);
        }
    }

    pub fn remove_dam(&mut self, at: BlockPosition) {
        self.dams.remove(&at);
        self.circuits.remove(&at);
    }

    pub fn valid(
        &self,
        world: &World<DenseSection>,
        tanks: &BTreeSet<BlockPosition>,
        dams: &BTreeSet<BlockPosition>,
    ) -> bool {
        self.tanks
            .iter()
            .map(|tank| tank.position)
            .eq(tanks.iter().copied())
            && self.tanks.iter().all(|tank| tank.amount <= TANK_CAPACITY)
            && &self.dams == dams
            && self.buckets.iter().all(|&at| {
                world
                    .block(at)
                    .and_then(|state| Waterwheel::from_part(world, at, state))
                    .is_some_and(|wheel| wheel.center == at)
            })
    }

    pub(crate) fn reset_after_world_restore(&mut self) {
        // A rebuilt world's pipe revision is a new counter, not the old graph's generation.
        self.circuits.clear();
        self.dispatch = Default::default();
        self.reset_readings();
        for tank in &mut self.tanks {
            tank.supplied = false;
        }
    }

    fn reset_readings(&mut self) {
        self.outlets.clear();
        self.irrigated.clear();
        self.paddy_ready.clear();
        self.watered_roots.clear();
        self.dam_readings.clear();
        self.dam_ports.clear();
        self.tank_fill.clear();
        self.flow_readings.clear();
        self.routed_wheels.clear();
    }

    #[cfg(test)]
    pub fn pulse(
        &mut self,
        world: &World<DenseSection>,
        troughs: &mut Troughs,
        mixes: &mut Mixing,
    ) -> Delivery {
        self.pulse_worksites(world, troughs, mixes, BTreeMap::new(), BTreeSet::new(), 0)
    }

    pub(crate) fn pulse_worksites(
        &mut self,
        world: &World<DenseSection>,
        troughs: &mut Troughs,
        mixes: &mut Mixing,
        mill_requests: BTreeMap<BlockPosition, u16>,
        tree_requests: BTreeSet<BlockPosition>,
        _root_phase: usize,
    ) -> Delivery {
        self.reset_readings();
        let mut delivered = Delivery {
            fertilizer: self.fertilizer_routes(world, mixes),
            mill_requests,
            tree_requests,

            ..Default::default()
        };

        let mut sources = Vec::new();
        for index in 0..self.tanks.len() {
            let tank = &mut self.tanks[index];
            let old = tank.amount;
            let inlet = supply(world, tank.position, &self.buckets);
            tank.supplied = inlet.is_some();
            if let Some(inlet) = inlet {
                if tank.amount < TANK_CAPACITY {
                    match inlet {
                        Inlet::Gravity => delivered.gravity_fill.get_or_insert(tank.position),
                        Inlet::Lift => delivered.lifted_fill.get_or_insert(tank.position),
                    };
                }
                tank.amount = tank
                    .amount
                    .saturating_add(FILL_PER_SECOND)
                    .min(TANK_CAPACITY);
            }
            self.tank_fill.insert(tank.position, tank.amount - old);
            let tank = *tank;
            if tank.amount > 0 && world.block(tank.position) == Some(WOODEN_WATER_TANK) {
                let tree = self.circuit(
                    world,
                    tank.position,
                    NEIGHBORS.map(|face| (tank.position, face)),
                );
                sources.push((
                    Source {
                        at: tank.position,
                        limit: tank.amount.into(),
                        pressure: 2,
                        continuous: tank.supplied,
                    },
                    tree,
                ));
            }
        }
        for at in self.dams.clone() {
            if !world.block(at).is_some_and(is_gate) {
                continue;
            }
            let scan = dam::survey(world, at);
            let r = scan.reading;
            self.dam_readings.insert(at, r);
            self.dam_ports
                .insert(at, scan.ports.iter().map(|t| t.0).collect());
            if r.supply > 0 {
                let tree = self.circuit(world, at, scan.ports);
                sources.push((
                    Source {
                        at,
                        limit: r.supply,
                        pressure: r.pressure,
                        continuous: true,
                    },
                    tree,
                ));
            }
        }
        self.route_water(world, sources, troughs, mixes, &mut delivered);
        for (vat, requests) in std::mem::take(&mut delivered.dosing) {
            if let Some(soil) = mixes.dose_zone(vat, requests) {
                delivered.fertilized.get_or_insert(soil);
            }
        }
        delivered
    }

    fn prepare(
        &mut self,
        world: &World<DenseSection>,
        job: &mut Job,
        troughs: &Troughs,
        mixes: &Mixing,
        delivered: &Delivery,
        claims: &mut Claims,
    ) {
        let tree = &job.tree;
        let nodes = &mut job.nodes;
        let grounds = &mut job.grounds;
        let roots = &mut job.roots;
        let requested_soils = &mut claims.soils;
        let shared_roots = &mut claims.roots;
        for (index, port) in tree.ports.iter().enumerate().skip(1) {
            if job.trace[index].missing > 0 || job.trace[index].capacity == 0 {
                continue;
            }
            if let Some((wheel, _)) = port.wheel
                && wheel.attached_load(world).is_some()
            {
                nodes[index].demand = u32::from(RATED_WHEEL_FLOW);
            }
            let Some(terminal) = port.outlet else {
                continue;
            };
            if !claims.terminals.insert(terminal.position) {
                continue;
            }
            nodes[index].demand = match terminal.kind {
                OutletKind::MotherVat => 0,
                OutletKind::Mixer => u32::from(mixes.water_request(terminal.position)),
                OutletKind::Mill => delivered
                    .mill_requests
                    .get(&terminal.position)
                    .map_or(0, |&need| u32::from(need)),
                OutletKind::Sprinkler | OutletKind::Paddy => {
                    let footprint: Vec<_> = if terminal.kind == OutletKind::Paddy {
                        paddy_coverage(world, terminal.position)
                            .inspect(|&soil| {
                                self.paddy_ready.insert(soil);
                            })
                            .filter(|&soil| {
                                let plant = soil
                                    .checked_offset([0, 1, 0])
                                    .and_then(|at| world.block(at));
                                world.block(soil).is_some_and(is_farmland)
                                    && (plant == Some(crate::AIR) || rice_at(world, soil).is_some())
                            })
                            .collect()
                    } else {
                        coverage(world, terminal.position).collect()
                    };
                    let soils: Vec<_> = footprint
                        .iter()
                        .copied()
                        .filter(|soil| {
                            let intended_crop = if terminal.kind == OutletKind::Paddy {
                                growing_rice(world, *soil)
                            } else {
                                rice_at(world, *soil).is_none()
                            };
                            intended_crop
                                && !self.irrigated.contains(soil)
                                && requested_soils.insert(*soil)
                        })
                        .collect();
                    let demand = soils.len() as u32;
                    grounds.insert(index, (soils, footprint));
                    demand
                }
                OutletKind::Trough => {
                    let stock = troughs
                        .at(terminal.position)
                        .unwrap_or(TroughContents::Water(0));
                    u32::from((stock.capacity() - stock.points()).min(TROUGH_FLOW_PER_SECOND))
                }
                OutletKind::TreeRoots => {
                    let mut eligible: Vec<_> = (-3..=3)
                        .flat_map(|dx: i32| {
                            (-3..=3).filter_map(move |dz: i32| {
                                terminal
                                    .position
                                    .checked_offset([dx, 1, dz])
                                    .map(|root| (dx.unsigned_abs() + dz.unsigned_abs(), root))
                            })
                        })
                        .filter(|&(_, root)| {
                            delivered.tree_requests.contains(&root)
                                && !self.watered_roots.contains(&root)
                        })
                        .collect();
                    eligible.sort_unstable();
                    let customers: Vec<_> = eligible
                        .into_iter()
                        .filter_map(|(_, root)| shared_roots.insert(root).then_some(root))
                        .take(4)
                        .collect();
                    let count = customers.len();
                    roots.insert(index, customers);
                    count as u32
                }
            };
        }
    }
    fn deliver(
        &mut self,
        world: &World<DenseSection>,
        job: &mut Job,
        plan: super::hydraulics::FlowPlan,
        troughs: &mut Troughs,
        mixes: &mut Mixing,
        delivered: &mut Delivery,
    ) {
        let Job {
            tree,
            nodes,
            source,
            grounds,
            roots,
            trace,
            ..
        } = job;
        let mut result = SourceDelivery::default();
        let mut downstream = vec![0; nodes.len()];
        for (index, node) in nodes.iter().enumerate() {
            if let Some(parent) = node.parent {
                downstream[parent] += plan.supplied[index];
            }
        }
        let mut zones: Vec<(BlockPosition, Vec<BlockPosition>)> = Vec::new();

        for (index, port) in tree.ports.iter().enumerate() {
            let reading = FlowReading {
                received: plan.supplied[index],
                requested: plan.requested[index],
                reachable: plan.reachable[index],
                pressure: trace[index].p,
                shortage: trace[index].missing,
                length: trace[index].len,
                capacity: if index == 0 {
                    source.limit
                } else {
                    nodes[index].limit
                },
            };
            for position in &port.cells {
                if index == 0 {
                    self.flow_readings.insert(*position, reading);
                } else if !world.block(*position).is_some_and(|s| merger(s).is_some()) {
                    self.flow_readings
                        .entry(*position)
                        .and_modify(|old| {
                            if old.received < reading.received {
                                *old = reading;
                            }
                        })
                        .or_insert(reading);
                }
            }
            if let Some((wheel, direction)) = port.wheel
                && reading.received != 0
            {
                // The hub reports the delivered flow but is not a pipe cell.
                self.flow_readings.insert(wheel.center, reading);
                self.routed_wheels.insert(
                    wheel.center,
                    RoutedWheel {
                        direction,
                        flow: reading.received.min(u32::from(RATED_WHEEL_FLOW)) as u8,
                    },
                );
                // The part not requested by lower outlets leaves the upstream stock as tailwater.
                result.consumed += reading.received - downstream[index];
            }
            let Some(terminal) = port.outlet.filter(|_| reading.received != 0) else {
                continue;
            };
            let before = result.consumed;
            match terminal.kind {
                OutletKind::MotherVat => {}
                OutletKind::TreeRoots => {
                    for root in roots
                        .remove(&index)
                        .unwrap_or_default()
                        .into_iter()
                        .take(reading.received as usize)
                    {
                        if self.watered_roots.insert(root) {
                            result.consumed += 1;
                            delivered.watered_trees |=
                                source.continuous && terminal.valve.is_some();
                        }
                    }
                }
                OutletKind::Mixer => {
                    result.consumed +=
                        u32::from(mixes.add_water(terminal.position, reading.received as u16));
                }
                OutletKind::Mill => {
                    let need = delivered
                        .mill_requests
                        .get_mut(&terminal.position)
                        .expect("mill allocation requires an active request");
                    let received = (*need).min(reading.received as u16);
                    *need -= received;
                    *delivered.mill_water.entry(terminal.position).or_default() += received;
                    result.consumed += u32::from(received);
                }
                OutletKind::Trough => {
                    let stock = troughs
                        .at(terminal.position)
                        .unwrap_or(TroughContents::Water(0));
                    if !matches!(stock, TroughContents::Water(_)) {
                        continue;
                    }
                    let received = (reading.received as u16).min(stock.capacity() - stock.points());
                    if received != 0 {
                        troughs.set(
                            terminal.position,
                            Some(TroughContents::Water(stock.points() + received)),
                        );
                        result.consumed += u32::from(received);
                        delivered.trough.get_or_insert(terminal.position);
                    }
                }
                OutletKind::Sprinkler | OutletKind::Paddy => {
                    let (soils, footprint) =
                        grounds.remove(&index).expect("outlet has eligible fields");
                    let mut received = 0;
                    let mix = terminal.valve.and_then(|valve| {
                        let ratio = mixes.valve_percent(valve);
                        if ratio == 0 {
                            return None;
                        }
                        let vat = delivered.fertilizer.get(&(valve, terminal.position))?;
                        Some((*vat, ratio))
                    });
                    for soil in soils {
                        if received == reading.received {
                            break;
                        }
                        if result.fields.insert(soil) {
                            received += 1;
                            result.consumed += 1;
                            result.outlets.insert(terminal.position);
                            if let Some((vat, ratio)) = mix
                                && let Some(request) = mixes.dose_request(world, soil, ratio)
                            {
                                delivered.dosing.entry(vat).or_default().push(request);
                            }
                            if source.continuous && terminal.valve.is_some() {
                                delivered.valved_soils.insert(soil);
                            }
                            if terminal.kind == OutletKind::Paddy && terminal.valve.is_some() {
                                delivered.watered_paddy = true;
                            }
                        }
                    }
                    if let Some(valve) = terminal.valve
                        && received != 0
                        && source.continuous
                        && delivered.zones.is_none()
                    {
                        if zones.iter().any(|(other_valve, other)| {
                            *other_valve != valve
                                && other.iter().any(|at| !footprint.contains(at))
                                && footprint.iter().any(|at| !other.contains(at))
                        }) {
                            delivered.zones = Some(source.at);
                        }
                        zones.push((valve, footprint));
                    }
                }
            }
            if result.consumed != before
                && let Some(wheel) = port.upstream_wheel
                && wheel.attached_load(world).is_some()
                && self.routed_wheels.contains_key(&wheel.center)
            {
                delivered.tailwater.get_or_insert(terminal.position);
            }
        }
        self.outlets.extend(result.outlets);
        self.irrigated.extend(result.fields);
        if let Some(tank) = self.tank_mut(source.at) {
            tank.amount -= plan.supplied[0] as u16;
        }
        if let Some(dam) = self.dam_readings.get_mut(&source.at) {
            dam.delivered = plan.supplied[0];
        }
    }

    fn fertilizer_routes(
        &mut self,
        world: &World<DenseSection>,
        mixes: &Mixing,
    ) -> BTreeMap<(BlockPosition, BlockPosition), BlockPosition> {
        let mut routes = BTreeMap::new();
        if !mixes.metering_enabled() {
            return routes;
        }
        for vat in mixes.vats().filter(|vat| vat.available() != 0) {
            if mixing::vat_controller(world, vat.at) != Some(vat.at) {
                continue;
            }
            let graph = self.circuit(world, vat.at, [(vat.at, [0, 0, -1])]);
            let height = head_at(vat.at)
                + 10 * HEAD_UNITS / 16
                + 19 * HEAD_UNITS / 16 * i64::from(vat.mother)
                    / i64::from(VAT_CAPACITY * LIQUID_UNIT);
            for (connected, pipe) in reachability(&graph.nodes, height)
                .into_iter()
                .zip(&graph.ports)
            {
                if connected
                    && let Some(Outlet {
                        kind: OutletKind::Sprinkler | OutletKind::Paddy,
                        valve: Some(valve),
                        position,
                    }) = pipe.outlet
                    && mixes.valve_percent(valve) != 0
                    && vat.available() >= mixing::share_for_ratio(mixes.valve_percent(valve))
                {
                    routes.entry((valve, position)).or_insert(vat.at);
                }
            }
        }
        routes
    }

    pub(super) fn fertilizer_inlet(
        &mut self,
        world: &World<DenseSection>,
        mixer: BlockPosition,
        out: [i32; 3],
    ) -> Option<(BlockPosition, u16)> {
        let graph = self.circuit(world, mixer, [(mixer, out)]);
        reachability(&graph.nodes, head_at(mixer) + 7 * HEAD_UNITS / 16)
            .into_iter()
            .zip(graph.ports.iter().zip(&graph.nodes))
            .find_map(|(connected, (pipe, node))| {
                let outlet = pipe.outlet?;
                (connected && outlet.kind == OutletKind::MotherVat)
                    .then_some((outlet.position, node.limit.min(NARROW_LIMIT) as u16))
            })
    }

    fn circuit(
        &mut self,
        world: &World<DenseSection>,
        source: BlockPosition,
        ports: impl IntoIterator<Item = (BlockPosition, [i32; 3])>,
    ) -> Arc<PipeNetwork> {
        let ports: Vec<_> = ports.into_iter().collect();
        let excluded: BTreeSet<_> = self
            .buckets
            .iter()
            .copied()
            .chain(self.routed_wheels.keys().copied())
            .collect();
        let revision = world.pipe_revision();
        if let Some(entry) = self.circuits.get(&source)
            && (entry.revision, &entry.ports, &entry.excluded) == (revision, &ports, &excluded)
        {
            return Arc::clone(&entry.tree);
        }
        let tree = Arc::new(network(world, source, ports.iter().copied(), &excluded));
        self.circuits.insert(
            source,
            CachedNetwork {
                revision,
                ports,
                excluded,
                tree: Arc::clone(&tree),
            },
        );
        tree
    }
}

pub(crate) fn is_network_cell(state: BlockState) -> bool {
    matches!(
        state,
        WOODEN_WATER_TANK..=WOODEN_SPRINKLER_WEST | WIDE_WATER_PIPE..=WOODEN_WATER_JUNCTION_WEST
    ) || is_water_trough(state)
        || super::is_waterwheel(state)
        || crate::content::is_water_mill(state)
        || is_gate(state)
        || dam::is_outlet(state)
        || merger(state).is_some()
        || mixing::mixer_facing(state).is_some()
        || mixing::is_vat(state)
        || crate::content::root_water_outlet(state).is_some()
        || irrigation_brick_facing(state).is_some()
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

enum Inlet {
    Gravity,
    Lift,
}

fn supply(
    world: &World<DenseSection>,
    tank: BlockPosition,
    buckets: &BTreeSet<BlockPosition>,
) -> Option<Inlet> {
    NEIGHBORS
        .into_iter()
        .filter(|offset| offset[1] == 0)
        .find_map(|direction| {
            let end = tank.checked_offset(direction)?;
            let downstream = direction.map(|value| -value);
            flume_feeds(world, end, downstream, buckets).or_else(|| {
                let raised = end.checked_offset([0, 1, 0])?;
                flume_feeds(world, raised, downstream, buckets)
            })
        })
}

fn flume_feeds(
    world: &World<DenseSection>,
    end: BlockPosition,
    downstream: [i32; 3],
    buckets: &BTreeSet<BlockPosition>,
) -> Option<Inlet> {
    let mut at = world
        .block(end)
        .and_then(flume_flow)
        .filter(|&flow| flow == downstream)
        .map(|_| end)?;
    for _ in 0..MAX_FLUMES {
        let flow = world.block(at).and_then(flume_flow)?;
        let [dx, _, dz] = flow;
        let mut next = None;
        for rise in [0, 1] {
            let Some(upstream) = at.checked_offset([-dx, rise, -dz]) else {
                continue;
            };
            if source_at(world, upstream) {
                return Some(Inlet::Gravity);
            }
            if let Some(center) = at.checked_offset([-2 * dx, rise - 1, -2 * dz])
                && buckets.contains(&center)
                && let Some(wheel) = world
                    .block(center)
                    .and_then(|state| Waterwheel::from_controller(center, state))
                && wheel.facing.rotate([0, 0, 1]) == flow
                && wheel.driven(world)
            {
                return Some(Inlet::Lift);
            }
            if world.block(upstream).and_then(flume_flow) == Some(flow) {
                next = Some(upstream);
                break;
            }
        }
        at = next?;
    }
    None
}

fn merger(s: BlockState) -> Option<HorizontalFacing> {
    use crate::content::{WOODEN_WATER_MERGER as FIRST, WOODEN_WATER_MERGER_WEST as LAST};
    (FIRST..=LAST)
        .contains(&s)
        .then(|| HorizontalFacing::ALL[(s - FIRST) as usize])
}
// A closed valve remains mechanically attached. Do not infer a connection from
// proximity: a pipe crossing the wheel at right angles has no matching end.
pub(super) fn race_port(state: BlockState, direction: [i32; 3]) -> bool {
    use crate::content::*;
    match state {
        WOODEN_WATER_VALVE | WOODEN_WATER_VALVE_Z => has_port(state + 2, direction),
        DAM_OUTLET..=DAM_OUTLET_WEST => {
            HorizontalFacing::ALL[(state - DAM_OUTLET) as usize].front() == direction
        }
        s if merger(s).is_some_and(|m| m.front() == direction) => true,
        WOODEN_WATER_PIPE..=WOODEN_SPRINKLER_WEST
        | WIDE_WATER_PIPE..=WOODEN_WATER_JUNCTION_WEST
        | WOODEN_WATER_MERGER..=WOODEN_WATER_MERGER_WEST
        | WOODEN_WATER_TANK => has_port(state, direction),
        _ => false,
    }
}
fn has_port(state: BlockState, direction: [i32; 3]) -> bool {
    match state {
        WOODEN_WATER_TANK => true,
        s if merger(s).is_some() => {
            let v = merger(s).unwrap().rotate([1, 0, 0]);
            direction == v || direction == v.map(|c| -c)
        }
        state if irrigation_brick_facing(state).is_some() => direction == [0, -1, 0],
        state if is_water_trough(state) => direction[1] == 0,
        state if let Some(z) = crate::content::root_water_outlet(state) => {
            direction[if z { 2 } else { 0 }] != 0
        }
        crate::content::WATER_MILL => direction == [0, 0, 1],
        crate::content::WATER_MILL_Z => direction == [-1, 0, 0],
        crate::content::FERTILIZER_VAT => direction == [0, 0, -1],
        state if mixing::mixer_facing(state).is_some() => {
            mixing::mixer_facing(state).is_some_and(|facing| direction == facing.rotate([0, 0, 1]))
        }
        WOODEN_WATER_PIPE | WIDE_WATER_PIPE | WOODEN_WATER_VALVE_OPEN => direction[0] != 0,
        WOODEN_WATER_PIPE_Z | WIDE_WATER_PIPE_Z | WOODEN_WATER_VALVE_OPEN_Z => direction[2] != 0,
        WOODEN_WATER_PIPE_Y | WIDE_WATER_PIPE_Y => direction[1] != 0,
        WOODEN_WATER_JUNCTION..=WOODEN_WATER_JUNCTION_WEST => {
            let facing = HorizontalFacing::ALL[(state - WOODEN_WATER_JUNCTION) as usize];
            direction != facing.front()
        }
        WOODEN_SPRINKLER..=WOODEN_SPRINKLER_WEST => {
            HorizontalFacing::ALL[(state - WOODEN_SPRINKLER) as usize].rotate([-1, 0, 0])
                == direction
        }
        _ => false,
    }
}

#[derive(Clone, Copy)]
struct Source {
    at: BlockPosition,
    limit: u32,
    pressure: u32,
    continuous: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Connection {
    cells: Vec<BlockPosition>,
    outlet: Option<Outlet>,
    wheel: Option<(Waterwheel, i8)>,
    upstream_wheel: Option<Waterwheel>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct PipeNetwork {
    nodes: Vec<Node>,
    ports: Vec<Connection>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CachedNetwork {
    revision: u64,
    ports: Vec<(BlockPosition, [i32; 3])>,
    excluded: BTreeSet<BlockPosition>,
    tree: Arc<PipeNetwork>,
}

fn network(
    world: &World<DenseSection>,
    source: BlockPosition,
    ports: impl IntoIterator<Item = (BlockPosition, [i32; 3])>,
    excluded: &BTreeSet<BlockPosition>,
) -> PipeNetwork {
    let mut tree = PipeNetwork {
        nodes: vec![Node {
            parent: None,
            limit: u32::MAX,
            elevation: i64::MIN,
            drop: 0,
            demand: 0,
        }],
        ports: vec![Connection {
            cells: vec![source],
            outlet: None,
            wheel: None,
            upstream_wheel: None,
        }],
    };
    let mut visited = BTreeSet::from([source]);
    let mut queue = VecDeque::new();
    for (at, face) in ports {
        let root = if at != source && world.block(at).is_some_and(dam::is_outlet) {
            tree.nodes.push(Node {
                parent: Some(0),
                limit: WIDE_LIMIT,
                elevation: head_at(at),
                drop: 0,
                demand: 0,
            });
            tree.ports.push(Connection {
                cells: vec![at],
                outlet: None,
                wheel: None,
                upstream_wheel: None,
            });
            tree.nodes.len() - 1
        } else {
            0
        };
        queue.push_back((root, at, face, None, None));
    }
    let mut wheels = BTreeSet::new();
    while let Some((parent, inlet, direction, valve, upstream_wheel)) = queue.pop_front() {
        let Some(at) = inlet.checked_offset(direction) else {
            continue;
        };
        let Some(state) = world
            .block(at)
            .filter(|&s| s != WOODEN_WATER_TANK && !is_gate(s))
        else {
            continue;
        };
        let mut cells = Vec::new();
        let mut wheel_port = None;
        let limit = if matches!(state, WOODEN_WATER_PIPE..=WOODEN_WATER_PIPE_Y) {
            NARROW_LIMIT
        } else {
            WIDE_LIMIT
        };
        let elevation = head_at(at) + 7 * HEAD_UNITS / 16;
        if let Some((wheel, row, flow)) = Waterwheel::pipe_passage(world, at, state, direction) {
            if excluded.contains(&wheel.center) || !wheels.insert(wheel.center) {
                continue;
            }
            cells.extend(row);
            visited.extend(row);
            wheel_port = Some((wheel, row[2], flow));
        } else {
            if !has_port(state, direction.map(|a| -a))
                || (!visited.insert(at) && merger(state).is_none())
            {
                continue;
            }
            cells.push(at);
        }
        let valve = valve.or_else(|| {
            matches!(state, WOODEN_WATER_VALVE_OPEN | WOODEN_WATER_VALVE_OPEN_Z).then_some(at)
        });
        let outlet = match state {
            state if is_water_trough(state) => Some(OutletKind::Trough),
            state if crate::content::root_water_outlet(state).is_some() => {
                Some(OutletKind::TreeRoots)
            }
            crate::content::FERTILIZER_VAT => Some(OutletKind::MotherVat),
            state if mixing::mixer_facing(state).is_some() => Some(OutletKind::Mixer),
            state if crate::content::is_water_mill(state) => Some(OutletKind::Mill),
            WOODEN_SPRINKLER..=WOODEN_SPRINKLER_WEST => Some(OutletKind::Sprinkler),
            state if irrigation_brick_facing(state).is_some() => Some(OutletKind::Paddy),
            _ => None,
        }
        .map(|kind| Outlet {
            position: at,
            valve,
            kind,
        });
        let index = tree.nodes.len();
        tree.nodes.push(Node {
            parent: Some(parent),
            limit,
            elevation,
            drop: if wheel_port.is_some() {
                2 * HEAD_UNITS
            } else {
                0
            },
            demand: 0,
        });
        tree.ports.push(Connection {
            cells,
            outlet,
            wheel: wheel_port.map(|(wheel, _, flow)| (wheel, flow)),
            upstream_wheel,
        });
        if let Some((wheel, exit, _)) = wheel_port {
            queue.push_back((index, exit, direction, valve, Some(wheel)));
        } else if outlet.is_none() && merger(state).is_none() {
            for face in NEIGHBORS {
                if has_port(state, face) && face != direction.map(|n| -n) {
                    queue.push_back((index, at, face, valve, upstream_wheel));
                }
            }
        }
    }
    tree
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

fn rice_at(world: &World<DenseSection>, soil: BlockPosition) -> Option<BlockState> {
    soil.checked_offset([0, 1, 0])
        .and_then(|plant| world.block(plant))
        .filter(|&state| matches!(state, crate::content::RICE_CROP..=crate::content::RIPE_RICE))
}

fn growing_rice(world: &World<DenseSection>, soil: BlockPosition) -> bool {
    rice_at(world, soil).is_some_and(|state| !crate::is_ripe_crop(state))
}

fn paddy_coverage(
    world: &World<DenseSection>,
    outlet: BlockPosition,
) -> impl Iterator<Item = BlockPosition> + '_ {
    world
        .block(outlet)
        .and_then(irrigation_brick_facing)
        .into_iter()
        .flat_map(move |facing| {
            (1..=3).flat_map(move |forward| {
                (-1..=1).filter_map(move |across| {
                    outlet.checked_offset(facing.rotate([across, 0, -forward]))
                })
            })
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
            "向稻田侧灌",
            &[
                IrrigationBrick,
                WoodenWaterTank,
                WoodenWaterPipe,
                WoodenWaterValve,
                Rice,
            ][..],
            "含管砖与田面齐平，侧口朝同层 3×3 田，从下方接现有管网。来水后覆盖区的耕地只接受稻种，停供后空田可改种。每秒每株生长期水稻耗 1 份水，每口至多 9 份。",
        ),
        (
            "Supply drinking water to a trough",
            &[WoodenWaterTank, WoodenWaterPipe, WaterTrough][..],
            "把木水管接到水槽同层的侧面。木蓄水箱水位够高时自动补水，水槽补满后停止。",
        ),
        (
            "Feed a tank from upstream",
            &[WoodenFlume, WoodenWaterTank][..],
            "让有一定深度的水流入高岸的第一段木渠。木渠沿同一方向直铺，每段可同高或低一格，末段从木蓄水箱侧面同高或高一格接入。",
        ),
        (
            "Lift water with buckets",
            &[
                WoodenWaterwheel,
                WaterwheelBuckets,
                WoodenFlume,
                WoodenWaterTank,
            ][..],
            "持提水斗右键装到木水轮，空手右键取下。在转动水轮的上缘出水端接木渠，沿轮面向外引水到木蓄水箱。停轮后仍可使用箱内存水。",
        ),
        (
            "Irrigate from a tank",
            &[
                WoodenWaterTank,
                WoodenWaterPipe,
                WoodenWaterValve,
                WoodenSprinkler,
            ][..],
            "水箱出口 2P，同层前 16 格管路可直接带喷头。把木喷头装在耕地上方第三格，下方留空。沿轴向接木水管，再右键打开木水阀。",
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
    #[test]
    fn pad_coverage_follows_the_side_port_and_respects_each_edge() {
        use super::*;
        use crate::SectionPosition;
        use crate::content::{FARMLAND, IRRIGATION_BRICK, RICE_CROP, RIPE_RICE};

        let outlet = BlockPosition([7, 3, 7]);
        let mut world = World::<DenseSection>::new([SectionPosition::new([0; 3]).unwrap()]);
        let field: Vec<_> = (-3..=3)
            .flat_map(|x| (-3..=3).map(move |z| BlockPosition([7 + x, 3, 7 + z])))
            .map(|position| crate::BlockEdit {
                position,
                state: FARMLAND,
            })
            .collect();
        world.apply(&field).unwrap();
        for facing in HorizontalFacing::ALL {
            world
                .apply(&[crate::BlockEdit {
                    position: outlet,
                    state: IRRIGATION_BRICK + facing as u32,
                }])
                .unwrap();
            let same_layer: Vec<_> = paddy_coverage(&world, outlet).collect();
            assert_eq!(same_layer.len(), 9);
            for depth in 1..=3 {
                for across in -1..=1 {
                    let at = outlet
                        .checked_offset(facing.rotate([across, 0, -depth]))
                        .unwrap();
                    assert!(same_layer.contains(&at));
                }
            }
            let behind = outlet.checked_offset(facing.rotate([0, 0, 1])).unwrap();
            assert!(!same_layer.contains(&behind));
            let crop = same_layer[0].checked_offset([0, 1, 0]).unwrap();
            assert!(!growing_rice(&world, same_layer[0]));
            world
                .apply(&[crate::BlockEdit {
                    position: crop,
                    state: RICE_CROP,
                }])
                .unwrap();
            assert!(growing_rice(&world, same_layer[0]));
            world
                .apply(&[crate::BlockEdit {
                    position: crop,
                    state: RIPE_RICE,
                }])
                .unwrap();
            assert!(!growing_rice(&world, same_layer[0]));
            world
                .apply(&[crate::BlockEdit {
                    position: crop,
                    state: crate::AIR,
                }])
                .unwrap();
        }
    }

    use super::*;
    use crate::{AIR, BlockEdit, SectionPosition, content::FARMLAND, farmstead::WATERWHEEL};

    fn level_world() -> World<DenseSection> {
        World::new([SectionPosition::new([0; 3]).unwrap()])
    }

    #[test]
    fn roots_use_clean_water_take_four_at_most_and_hold_partial_supply_stable() {
        let mut world = level_world();
        let tank = BlockPosition([3, 5, 5]);
        let junction = BlockPosition([3, 4, 5]);
        let valve = BlockPosition([4, 4, 5]);
        let outlet = BlockPosition([5, 4, 5]);
        let trees = BTreeSet::from([
            BlockPosition([4, 5, 4]),
            BlockPosition([4, 5, 6]),
            BlockPosition([5, 5, 6]),
            BlockPosition([6, 5, 5]),
            BlockPosition([7, 5, 7]),
        ]);
        world
            .apply(&[
                BlockEdit {
                    position: tank,
                    state: WOODEN_WATER_TANK,
                },
                BlockEdit {
                    position: valve,
                    state: WOODEN_WATER_VALVE_OPEN,
                },
                BlockEdit {
                    position: junction,
                    state: WOODEN_WATER_JUNCTION,
                },
                BlockEdit {
                    position: outlet,
                    state: crate::content::ROOT_WATER_OUTLET,
                },
            ])
            .unwrap();
        let mut net = Irrigation::default();
        net.place_tank(tank);
        let mut troughs = Troughs::default();
        let mut mixes = Mixing::default();
        net.tank_mut(tank).unwrap().amount = 10;
        let full = net.pulse_worksites(
            &world,
            &mut troughs,
            &mut mixes,
            BTreeMap::new(),
            trees.clone(),
            0,
        );
        assert!(full.valved_soils.is_empty());
        assert!(full.fertilized.is_none());
        assert_eq!(net.watered_roots.len(), 4);
        assert_eq!(net.tank(tank).unwrap().amount, 6);
        let mut selected = BTreeSet::new();
        for step in 0..4 {
            net.tank_mut(tank).unwrap().amount = 1;
            net.pulse_worksites(
                &world,
                &mut troughs,
                &mut mixes,
                BTreeMap::new(),
                trees.clone(),
                step,
            );
            assert_eq!(net.watered_roots.len(), 1);
            selected.extend(net.watered_roots.iter().copied());
        }
        assert_eq!(selected.len(), 1);
        world
            .apply(&[BlockEdit {
                position: valve,
                state: WOODEN_WATER_VALVE,
            }])
            .unwrap();
        net.tank_mut(tank).unwrap().amount = 10;
        net.pulse_worksites(&world, &mut troughs, &mut mixes, BTreeMap::new(), trees, 5);
        assert!(net.watered_roots.is_empty());
        assert_eq!(net.tank(tank).unwrap().amount, 10);
    }

    #[test]
    fn pipe_topology_stays_cached_across_soil_edits_and_rebuilds_at_a_valve() {
        let mut world = level_world();
        let tank = BlockPosition([6, 4, 6]);
        let valve = BlockPosition([7, 4, 6]);
        for (position, state) in [
            (tank, WOODEN_WATER_TANK),
            (valve, WOODEN_WATER_VALVE_OPEN),
            (BlockPosition([8, 4, 6]), WOODEN_SPRINKLER),
        ] {
            world.apply(&[BlockEdit { position, state }]).unwrap();
        }
        let ports = [(tank, [1, 0, 0])];
        let mut farm = Irrigation::default();
        let live = farm.circuit(&world, tank, ports);
        assert_eq!(live.nodes.len(), 3);

        world
            .apply(&[BlockEdit {
                position: BlockPosition([8, 1, 6]),
                state: FARMLAND,
            }])
            .unwrap();
        assert!(Arc::ptr_eq(&live, &farm.circuit(&world, tank, ports)));

        world
            .apply(&[BlockEdit {
                position: valve,
                state: WOODEN_WATER_VALVE,
            }])
            .unwrap();
        let closed = farm.circuit(&world, tank, ports);
        assert!(!Arc::ptr_eq(&live, &closed));
        assert_eq!(closed.nodes.len(), 1);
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
        let mut mixes = Mixing::default();
        farm.place_tank(tank);
        assert_eq!(
            farm.pulse(&world, &mut troughs, &mut mixes)
                .valved_soils
                .first(),
            None
        );
        assert!(farm.tank(tank).unwrap().supplied);
        assert_eq!(farm.tank(tank).unwrap().amount, FILL_PER_SECOND);

        world
            .apply(&[BlockEdit {
                position: valve,
                state: WOODEN_WATER_VALVE_OPEN,
            }])
            .unwrap();
        assert!(
            farm.pulse(&world, &mut troughs, &mut mixes)
                .valved_soils
                .contains(&field)
        );
        assert!(farm.outlets.contains(&nozzle));
        assert!(farm.irrigated.contains(&field));

        world
            .apply(&[BlockEdit {
                position: source,
                state: AIR,
            }])
            .unwrap();
        let retained = farm.tank(tank).unwrap().amount;
        assert_eq!(
            farm.pulse(&world, &mut troughs, &mut mixes)
                .valved_soils
                .first(),
            None
        );
        assert!(!farm.tank(tank).unwrap().supplied);
        assert_eq!(farm.tank(tank).unwrap().amount, retained - 1);
        world
            .apply(&[BlockEdit {
                position: valve,
                state: WOODEN_WATER_VALVE,
            }])
            .unwrap();
        assert_eq!(
            farm.pulse(&world, &mut troughs, &mut mixes)
                .valved_soils
                .first(),
            None
        );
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
            (
                trough,
                crate::content::face_livestock_fixture(
                    crate::content::WATER_TROUGH,
                    HorizontalFacing::East,
                ),
            ),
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
        let mut mixes = Mixing::default();
        let capacity = TroughContents::Water(0).capacity();
        troughs.set(trough, Some(TroughContents::Water(capacity)));
        farm.tank_mut(tank).unwrap().amount = TANK_CAPACITY;
        let delivery = farm.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(delivery.zones, Some(tank));
        assert_eq!(delivery.valved_soils.len(), 2);
        assert_eq!(delivery.trough, None);
        assert_eq!(farm.outlets, BTreeSet::from([west, east]));
        assert_eq!(farm.tank(tank).unwrap().amount, TANK_CAPACITY - 2);

        let drank = 3;
        let feeder = trough.checked_offset([1, 0, 0]).unwrap();
        troughs.set(
            feeder,
            Some(TroughContents::Feed {
                family: crate::FeedFamily::Hay,
                points: drank,
            }),
        );
        troughs.consume(&BTreeSet::from([trough, feeder]), [drank, 0, 0]);
        world
            .apply(&[BlockEdit {
                position: west_valve,
                state: WOODEN_WATER_VALVE,
            }])
            .unwrap();
        let delivery = farm.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(delivery.zones, None);
        assert_eq!(delivery.valved_soils.len(), 1);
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
        assert_eq!(farm.pulse(&world, &mut troughs, &mut mixes).zones, None);
        assert_eq!(farm.outlets, BTreeSet::from([west]));
    }

    fn flat_dam(w: &mut World<DenseSection>, x: i32, y: i32) -> BlockPosition {
        use crate::content::*;
        let mut edits = Vec::new();
        let mut place = |a, b, c, state| {
            edits.push(BlockEdit {
                position: BlockPosition([a, b, c]),
                state,
            })
        };
        for xx in x - 2..=x + 2 {
            place(
                xx,
                y,
                3,
                if xx == x - 1 {
                    WOODEN_DAM_GATE
                } else if xx == x {
                    DAM_OUTLET + 2
                } else {
                    ROUGH_MASONRY
                },
            );
            for j in 1..=2 {
                place(xx, y - j, 3, ROUGH_MASONRY);
                place(xx, y - j, 2, FluidKind::Water.source());
            }
            place(xx, y - 3, 3, STONE);
        }
        for xx in [x - 3, x + 3] {
            place(xx, y - 1, 3, STONE);
        }
        w.apply(&edits).unwrap();
        BlockPosition([x - 1, y, 3])
    }
    #[test]
    fn a_wetted_dam_runs_both_outlets_through_a_common_pipe_and_uses_each_soil_once() {
        let mut world = level_world();
        let at = flat_dam(&mut world, 4, 4);
        let junction = BlockPosition([4, 4, 5]);
        let mut terrain = vec![
            BlockEdit {
                position: BlockPosition([4, 3, 2]),
                state: FluidKind::Water.source(),
            },
            BlockEdit {
                position: BlockPosition([4, 4, 4]),
                state: WOODEN_WATER_PIPE_Z,
            },
            BlockEdit {
                position: junction,
                state: WOODEN_WATER_JUNCTION + 2,
            },
            BlockEdit {
                position: BlockPosition([5, 4, 5]),
                state: WOODEN_SPRINKLER,
            },
            BlockEdit {
                position: BlockPosition([3, 4, 5]),
                state: WOODEN_SPRINKLER + 2,
            },
        ];
        for x in 2..=6 {
            for z in 4..=6 {
                terrain.push(BlockEdit {
                    position: BlockPosition([x, 1, z]),
                    state: FARMLAND,
                });
            }
        }
        world.apply(&terrain).unwrap();
        let mut farm = Irrigation::default();
        let mut troughs = Troughs::default();
        let mut mixes = Mixing::default();
        farm.dams.insert(at);
        let proof = farm.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(proof.valved_soils.first(), None); // Finished hydraulic route has no control valve.
        assert_eq!(farm.dam_readings[&at].supply, 20);
        assert_eq!(farm.flow_readings[&junction].received, 12);
        assert_eq!(farm.irrigated.len(), 12);
        assert_eq!(farm.outlets.len(), 2);

        world
            .apply(&[BlockEdit {
                position: BlockPosition([4, 3, 3]),
                state: AIR,
            }])
            .unwrap();
        farm.pulse(&world, &mut troughs, &mut mixes);
        assert!(farm.irrigated.is_empty());
        assert_eq!(farm.dam_readings[&at].supply, 0);
    }

    #[test]
    fn dam_flow_turns_an_axle_and_reaches_a_lower_plot_as_tailwater() {
        use crate::content::{SHORT_AXLE, WATER_MILL};
        let mut world = level_world();
        let at = flat_dam(&mut world, 6, 5);
        let wheel = BlockPosition([6, 6, 7]);
        let load = BlockPosition([8, 6, 7]);
        let valve = BlockPosition([6, 5, 5]);
        let soil = BlockPosition([6, 2, 10]);

        let mut edits: Vec<_> = WATERWHEEL
            .blueprint()
            .cells()
            .map(|(offset, state)| BlockEdit {
                position: wheel.checked_offset(offset).unwrap(),
                state,
            })
            .collect();
        edits.extend([
            BlockEdit {
                position: BlockPosition([6, 5, 4]),
                state: WOODEN_WATER_PIPE_Z,
            },
            BlockEdit {
                position: valve,
                state: WOODEN_WATER_VALVE_OPEN_Z,
            },
            BlockEdit {
                position: BlockPosition([7, 6, 7]),
                state: SHORT_AXLE,
            },
            BlockEdit {
                position: load,
                state: WATER_MILL,
            },
            BlockEdit {
                position: BlockPosition([6, 5, 9]),
                state: WOODEN_WATER_PIPE_Z,
            },
            BlockEdit {
                position: BlockPosition([6, 5, 10]),
                state: WOODEN_SPRINKLER + 1,
            },
            BlockEdit {
                position: soil,
                state: FARMLAND,
            },
        ]);
        world.apply(&edits).unwrap();
        let mut farm = Irrigation::default();
        farm.dams.insert(at);
        let mut troughs = Troughs::default();
        let mut mixes = Mixing::default();
        let result = farm.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(result.valved_soils.first(), Some(&soil));
        assert_eq!(result.tailwater, Some(BlockPosition([6, 5, 10])));
        assert_eq!(
            farm.flow_readings[&wheel].received,
            u32::from(RATED_WHEEL_FLOW)
        );
        assert_eq!(farm.power(&world, load), RATED_WHEEL_FLOW);

        for z in 6..=8 {
            assert_eq!(
                farm.flow_readings[&BlockPosition([6, 5, z])].received,
                u32::from(RATED_WHEEL_FLOW)
            );
        }
        let covered = BlockPosition([6, 5, 3]);
        world
            .apply(&[BlockEdit {
                position: covered,
                state: AIR,
            }])
            .unwrap();
        let result = farm.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(result.tailwater, None);
        assert!(!farm.routed_wheels.contains_key(&wheel));
        assert_eq!(farm.dam_readings[&at].supply, 0);

        world
            .apply(&[BlockEdit {
                position: valve,
                state: crate::content::WOODEN_WATER_VALVE_Z,
            }])
            .unwrap();
        farm.pulse(&world, &mut troughs, &mut mixes);
        assert!(farm.routed_wheels.is_empty());
        assert!(farm.irrigated.is_empty());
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
        for edit in &mut edits {
            let [_, y, z] = edit.position.0;
            if y == 2 {
                let flow = crate::FluidState::split_block(water.flow_state((12 - z) as u32))
                    .1
                    .unwrap();
                edit.state = flow.project(edit.state);
            }
        }
        edits.extend([
            BlockEdit {
                position: BlockPosition([6, 2, 4]),
                state: water.source(),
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
        let mut mixes = Mixing::default();
        farm.place_tank(tank);
        assert_eq!(
            farm.pulse(&world, &mut troughs, &mut mixes)
                .valved_soils
                .first(),
            None
        );
        assert_eq!(farm.tank(tank).unwrap().amount, 0);

        farm.buckets.insert(center);
        assert!((0..30).any(|_| {
            farm.pulse(&world, &mut troughs, &mut mixes)
                .valved_soils
                .contains(&field)
        }));
        assert!(farm.tank(tank).unwrap().supplied);
        farm.buckets.remove(&center);
        let retained = farm.tank(tank).unwrap().amount;
        assert_eq!(
            farm.pulse(&world, &mut troughs, &mut mixes)
                .valved_soils
                .first(),
            None
        );
        assert_eq!(farm.tank(tank).unwrap().amount, retained - 1);
    }
}

mod route;
use route::{Claims, Job};
