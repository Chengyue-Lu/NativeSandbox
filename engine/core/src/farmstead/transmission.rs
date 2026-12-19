//! Equal-speed wooden shafts. Only edits change connectivity. Running the
//! machines reads cached port groups and reserves whole points of capacity.
use super::{Drive, RATED_WHEEL_FLOW, RoutedWheel, Waterwheel, accepts_axle, load_axis};
use crate::{
    BlockPosition as Pos, BlockState as State, DenseSection, SectionPosition, World, content::*,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

pub const MAX_PARTS: usize = 20;
pub const MAX_WHEELS: usize = 2;
pub const DIR: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];
const fn ends(axis: usize) -> u8 {
    3 << (axis * 2)
}
const HORIZONTAL: u8 = ends(0) | ends(2);
pub const fn is_shaft(s: State) -> bool {
    matches!(s, SHORT_AXLE | SHORT_AXLE_Z | SHORT_AXLE_Y)
}
pub const fn fitting(s: State) -> bool {
    matches!(s, WOODEN_ELBOW..=DRIVE_LAST)
}
pub(crate) fn node(s: State) -> bool {
    s >= ADVANCED_WORKBENCH && (part(s) || wheel(s) || load_axis(s).is_some())
}
pub const fn part(s: State) -> bool {
    is_shaft(s) || fitting(s)
}
pub const fn item(i: Item) -> bool {
    matches!(
        i,
        Item::ShortAxle | Item::WoodenElbow | Item::WoodenClutch | Item::WoodenSplitter
    )
}
pub const fn wheel(s: State) -> bool {
    matches!(s, WOODEN_WATERWHEEL | WOODEN_WATERWHEEL_Z)
}
pub fn base(s: State) -> State {
    if is_shaft(s) {
        SHORT_AXLE
    } else if !fitting(s) {
        s
    } else if s < WOODEN_SPLITTER {
        WOODEN_ELBOW
    } else if s < WOODEN_CLUTCH {
        WOODEN_SPLITTER
    } else {
        WOODEN_CLUTCH
    }
}
pub fn part_item(s: State) -> Option<Item> {
    match base(s) {
        SHORT_AXLE => Some(Item::ShortAxle),
        WOODEN_ELBOW => Some(Item::WoodenElbow),
        WOODEN_SPLITTER => Some(Item::WoodenSplitter),
        WOODEN_CLUTCH => Some(Item::WoodenClutch),
        _ => None,
    }
}
pub fn axis(s: State) -> usize {
    match s {
        SHORT_AXLE | WOODEN_WATERWHEEL => 0,
        SHORT_AXLE_Y => 1,
        SHORT_AXLE_Z | WOODEN_WATERWHEEL_Z => 2,
        _ => (s - WOODEN_CLUTCH) as usize % 3,
    }
}
pub fn elbow(s: State) -> (usize, usize) {
    let n = (s - WOODEN_ELBOW) as usize;
    let a = n / 4;
    let b = n % 4;
    (a, if b / 2 >= a / 2 { b + 2 } else { b })
}
pub fn ports(s: State) -> u8 {
    if is_shaft(s) || wheel(s) || matches!(s, WOODEN_CLUTCH..=DRIVE_LAST) {
        return ends(axis(s));
    }
    if fitting(s) {
        if s >= WOODEN_SPLITTER {
            return [HORIZONTAL, ends(0) | ends(1), ends(1) | ends(2)]
                [(s - WOODEN_SPLITTER) as usize];
        }
        let (a, b) = elbow(s);
        return (1 << a) | (1 << b);
    }
    if let Some(facing) = load_axis(s) {
        let mut bits = 0;
        for sign in [-1, 1] {
            let d = facing.rotate([sign, 0, 0]);
            if accepts_axle(s, d) {
                bits |= 1 << index(d)
            }
        }
        return bits;
    }
    0
}
fn index(face: [i32; 3]) -> usize {
    DIR.iter()
        .position(|&d| d == face)
        .expect("axis-aligned face")
}
pub fn connects(s: State, face: [i32; 3]) -> bool {
    ports(s) & (1 << index(face)) != 0
}
pub fn placement(i: Item, target: State, face: [i32; 3], look: [f32; 3], sneak: bool) -> State {
    let input = index(face) ^ 1;
    let along = if face[1] != 0 && !sneak && !part(target) {
        if look[0].abs() > look[2].abs() { 0 } else { 2 }
    } else {
        input / 2
    };
    match i {
        Item::ShortAxle => [SHORT_AXLE, SHORT_AXLE_Y, SHORT_AXLE_Z][along],
        Item::WoodenClutch => WOODEN_CLUTCH + along as State,
        Item::WoodenSplitter => {
            WOODEN_SPLITTER
                + if face[1] == 0 {
                    0
                } else if look[0].abs() > look[2].abs() {
                    1
                } else {
                    2
                }
        }
        Item::WoodenElbow => {
            let start = WOODEN_ELBOW + 4 * input as State;
            (start..start + 4)
                .max_by(|&a, &b| {
                    let dot = |s| {
                        let d = DIR[elbow(s).1];
                        (0..3).map(|n| look[n] * d[n] as f32).sum::<f32>()
                    };
                    dot(a).total_cmp(&dot(b))
                })
                .unwrap()
        }
        _ => unreachable!(),
    }
}
pub fn switched(s: State) -> State {
    match base(s) {
        WOODEN_ELBOW => {
            let first = s - (s - WOODEN_ELBOW) % 4;
            first + (s - first + 1) % 4
        }
        WOODEN_SPLITTER => WOODEN_SPLITTER + (s - WOODEN_SPLITTER + 1) % 3,
        WOODEN_CLUTCH => WOODEN_CLUTCH + (s - WOODEN_CLUTCH + 3) % 6,
        _ => s,
    }
}

#[derive(Default)]
pub(crate) struct Index {
    nodes: BTreeMap<Pos, State>,
    version: u64,
    layout: OnceLock<Layout>,
}
impl Index {
    pub(crate) fn edit(&mut self, at: Pos, state: State) {
        if part(state) || wheel(state) || load_axis(state).is_some() {
            if self.nodes.insert(at, state) != Some(state) {
                self.layout.take();
                self.version = self.version.wrapping_add(1);
            }
        } else if self.nodes.remove(&at).is_some() {
            self.layout.take();
            self.version = self.version.wrapping_add(1);
        }
    }
    // A level change affects supply, but not the cached graph of shaft ports.
    pub(crate) fn water_changed(&mut self) {
        self.version = self.version.wrapping_add(1);
    }
    pub(crate) fn unload(&mut self, page: SectionPosition) {
        let n = self.nodes.len();
        self.nodes.retain(|at, _| at.split().0 != page);
        if self.nodes.len() != n {
            self.layout.take();
            self.version = self.version.wrapping_add(1);
        }
    }
    pub(crate) fn layout(&self) -> &Layout {
        self.layout.get_or_init(|| Layout::build(&self.nodes))
    }
    pub(crate) fn validate(&self, at: Pos, state: State) -> Result<(), &'static str> {
        // Check a prospective join before committing any terrain or inventory edits.
        let mut shafts = 0;
        let mut wheels = 0;
        let mut seen = BTreeSet::new();
        let mut stack = vec![(at, state)];
        while let Some((p, s)) = stack.pop() {
            if !seen.insert(p) {
                continue;
            }
            if wheel(s) {
                wheels += 1
            } else {
                shafts += 1
            }
            if shafts > MAX_PARTS {
                return Err("木制传动网最多连接 20 件传动构件");
            }
            if wheels > MAX_WHEELS {
                return Err("木制传动网最多接入两台水轮");
            }
            for (q, t) in neighbors(&self.nodes, p, s) {
                if q != at && (part(t) || wheel(t)) {
                    stack.push((q, t))
                }
            }
        }
        Ok(())
    }
}
fn neighbors(
    nodes: &BTreeMap<Pos, State>,
    p: Pos,
    s: State,
) -> impl Iterator<Item = (Pos, State)> + '_ {
    let mask = ports(s);
    DIR.into_iter().enumerate().filter_map(move |(i, d)| {
        if mask & (1 << i) == 0 {
            return None;
        }
        let q = p.checked_offset(d)?;
        let &t = nodes.get(&q)?;
        if ports(t) & (1 << (i ^ 1)) == 0 || (wheel(s) && !part(t)) {
            return None;
        }
        Some((q, t))
    })
}

#[derive(Default)]
pub(crate) struct Layout {
    pub groups: Vec<Group>,
    by_node: BTreeMap<Pos, usize>,
    // End flags are in local shaft order (-X, +X), before orienting the model.
    parts: Vec<(Pos, State, [bool; 2])>,
}
#[derive(Default)]
pub(crate) struct Group {
    pub nodes: Vec<(Pos, State)>,
    pub wheels: Vec<Waterwheel>,
    pub loads: Vec<(Pos, u8)>,
    pub length: usize,
    pub sources: usize,
    pub boxes: u8,
    physical: usize,
}
pub fn cost(state: State) -> u8 {
    if is_advanced_workbench(state) || is_seed_winnower(state) {
        2
    } else if is_water_thresher(state) || crate::large_kiln::bellows_facing(state).is_some() {
        3
    } else if super::timber::is_controller(state) {
        6
    } else {
        4
    }
}
impl Layout {
    fn build(nodes: &BTreeMap<Pos, State>) -> Self {
        let mut result = Self::default();
        let mut used = BTreeSet::new();
        for (&start, &state) in nodes {
            if !(part(state) || wheel(state)) || used.contains(&start) {
                continue;
            }
            let mut todo = vec![(start, state)];
            let mut physical = BTreeMap::new();
            let mut length = 0;
            let mut sources = 0;
            while let Some((p, s)) = todo.pop() {
                if !used.insert(p) {
                    continue;
                }
                physical.insert(p, s);
                if part(s) {
                    length += 1
                } else {
                    sources += 1
                }
                todo.extend(neighbors(nodes, p, s).filter(|&(_, t)| part(t) || wheel(t)));
            }
            let id = result.groups.len();
            while let Some((p, s)) = physical.pop_first() {
                let mut group = Group {
                    length,
                    sources,
                    physical: id,
                    ..Default::default()
                };
                let mut todo = vec![(p, s)];
                while let Some((p, s)) = todo.pop() {
                    group.nodes.push((p, s));
                    if part(s) {
                        let mut joined = [false; 2];
                        if is_shaft(s) {
                            let offset = 2 * axis(s);
                            joined = [DIR[offset + 1], DIR[offset]].map(|d| {
                                p.checked_offset(d).and_then(|q| nodes.get(&q)).copied() == Some(s)
                            });
                        }
                        result.parts.push((p, s, joined));
                    }
                    result.by_node.insert(p, result.groups.len());
                    if let Some(w) = Waterwheel::from_controller(p, s) {
                        group.wheels.push(w)
                    }
                    if matches!(base(s), WOODEN_ELBOW | WOODEN_SPLITTER) {
                        group.boxes += 1
                    }
                    if s >= CLUTCH_OPEN {
                        continue;
                    }
                    for (q, t) in neighbors(nodes, p, s) {
                        if t >= CLUTCH_OPEN {
                            continue;
                        }
                        if part(t) || wheel(t) {
                            if physical.remove(&q).is_some() {
                                todo.push((q, t))
                            }
                        } else if part(s) {
                            group.loads.push((q, cost(t)));
                        }
                    }
                }
                group.loads.sort();
                group.loads.dedup();
                group.wheels.sort_by_key(|wheel| wheel.center);
                result.groups.push(group);
            }
        }
        // A machine is an endpoint, not a bridge between its two possible inputs.
        for connected in [true, false] {
            for (i, group) in result.groups.iter_mut().enumerate() {
                if group.wheels.is_empty() == connected {
                    continue;
                }
                group.loads.retain(|&(p, _)| {
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        result.by_node.entry(p)
                    {
                        entry.insert(i);
                        true
                    } else {
                        false
                    }
                });
            }
        }
        result
    }
    pub(crate) fn at(&self, p: Pos) -> Option<&Group> {
        self.by_node.get(&p).map(|&i| &self.groups[i])
    }
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reading {
    pub count: usize,
    pub wheels: usize,
    pub supply: u8,
    pub loss: u8,
    pub load: u8,
    pub speed: u8,
    pub direction: i8,
    pub driver: Option<Pos>,
    pub missing: u8,
}
type Level = World<DenseSection>;
use super::irrigation::Irrigation;

impl Group {
    fn source(&self, world: &Level, irr: &Irrigation) -> (Drive, Option<(Pos, RoutedWheel)>) {
        if self.length > MAX_PARTS || self.sources > MAX_WHEELS {
            return (Drive::Incomplete, None);
        }
        let mut flow = None;
        let mut status = if self.sources != 0 {
            Drive::Disconnected
        } else {
            Drive::NoWheel
        };
        for &w in &self.wheels {
            if irr.buckets.contains(&w.center) {
                status = status.max(Drive::Lifting);
                continue;
            }
            if !w.intact(world) {
                status = status.max(Drive::Incomplete);
                continue;
            }
            let (wet, direction) = w.rim_flow(world);
            let current = if direction != 0 {
                RoutedWheel {
                    direction,
                    flow: RATED_WHEEL_FLOW,
                }
            } else if let Some(&r) = irr.routed_wheels.get(&w.center).filter(|r| r.flow != 0) {
                r
            } else {
                status = status.max(Drive::Stopped(wet));
                continue;
            };
            if flow.is_none_or(|(_, r): (_, RoutedWheel)| r.flow < current.flow) {
                flow = Some((w.center, current))
            }
        }
        (status, flow)
    }
    fn incoming(&self, world: &Level, irr: &Irrigation) -> (Drive, Reading) {
        let (status, driver) = self.source(world, irr);
        let mut r = Reading {
            count: self.length,
            wheels: self.sources,
            ..Default::default()
        };
        let Some((at, drive)) = driver else {
            return (status, r);
        };
        r.driver = Some(at);
        r.speed = drive.flow;
        r.direction = drive.direction;
        r.supply = drive.flow * 2;
        for &wheel in &self.wheels {
            if wheel.center == at || irr.buckets.contains(&wheel.center) || !wheel.intact(world) {
                continue;
            }
            let rate = if wheel.driven(world) {
                RATED_WHEEL_FLOW
            } else {
                irr.routed_wheels.get(&wheel.center).map_or(0, |v| v.flow)
            };
            r.supply += 2 * rate;
        }
        // A clutch can split a physical assembly. Bill its length once, to
        // the first live segment. Each segment pays for its own rotating boxes.
        r.loss = self.boxes;
        if self.length > 10 {
            let others = &world.drives.layout().groups[self.physical..];
            if others
                .iter()
                .take_while(|g| !std::ptr::eq(*g, self))
                .all(|g| g.source(world, irr).1.is_none())
            {
                r.loss += 1;
            }
        }
        (Drive::Powered(r.speed), r)
    }
}

#[derive(Debug, Default, Clone, Eq, PartialEq)]
pub(crate) struct Dispatch {
    readings: BTreeMap<Pos, (Drive, Reading)>,
    requests: BTreeSet<Pos>,
    buckets: BTreeSet<Pos>,
    routed: BTreeMap<Pos, RoutedWheel>,
    version: u64,
}

impl Irrigation {
    pub(crate) fn allocate(&mut self, world: &Level, mut requests: BTreeSet<Pos>) {
        let current = &self.dispatch;
        if current.version == world.drives.version
            && current.requests == requests
            && current.buckets == self.buckets
            && current.routed == self.routed_wheels
        {
            return;
        }
        let mut dispatch = std::mem::take(&mut self.dispatch);
        dispatch.requests.clone_from(&requests);
        dispatch.buckets.clone_from(&self.buckets);
        dispatch.routed.clone_from(&self.routed_wheels);
        self.priority.retain(|at| requests.remove(at));
        self.priority.extend(requests);
        dispatch.version = world.drives.version;
        dispatch.readings.clear();
        let mut running = BTreeSet::new();
        for group in &world.drives.layout().groups {
            let (status, mut r) = group.incoming(world, self);
            let mut free = r.supply.saturating_sub(r.loss);
            if r.speed != 0 {
                for at in &self.priority {
                    if let Ok(i) = group.loads.binary_search_by_key(at, |&(p, _)| p) {
                        let n = group.loads[i].1;
                        if n <= free {
                            running.insert(*at);
                            free -= n;
                            r.load += n;
                        }
                    }
                }
            }
            for &(p, _) in &group.nodes {
                dispatch.readings.insert(p, (status, r));
            }
            for &(p, n) in &group.loads {
                let mut data = r;
                let state = if r.speed > 0 && !running.contains(&p) && n > free {
                    data.missing = n - free;
                    Drive::Waiting(n - free)
                } else {
                    status
                };
                dispatch.readings.insert(p, (state, data));
            }
        }
        self.priority.sort_by_key(|at| !running.contains(at));
        self.dispatch = dispatch;
    }
    pub(crate) fn read_drive(&self, world: &Level, p: Pos) -> (Drive, Reading) {
        if self.dispatch.version == world.drives.version
            && let Some(&result) = self.dispatch.readings.get(&p)
        {
            return result;
        }
        if let Some(group) = world.drives.layout().at(p) {
            let (state, mut reading) = group.incoming(world, self);
            if let Some(&(_, n)) = group.loads.iter().find(|&&(at, _)| at == p)
                && reading.speed > 0
                && reading.supply < reading.loss + n
            {
                reading.missing = reading.loss + n - reading.supply;
                return (Drive::Waiting(reading.missing), reading);
            }
            return (state, reading);
        }
        let state = if DIR.iter().any(|&d| {
            p.checked_offset(d)
                .and_then(|p| world.block(p))
                .is_some_and(part)
        }) {
            Drive::Misaligned
        } else {
            Drive::NoAxle
        };
        (state, Reading::default())
    }
    pub(crate) fn power(&self, world: &Level, at: Pos) -> u8 {
        self.read_drive(world, at).0.power()
    }
}
impl Level {
    pub fn transmission_parts(&self) -> impl Iterator<Item = (Pos, State, [bool; 2])> + '_ {
        self.drives.layout().parts.iter().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AIR, BlockEdit, HorizontalFacing, SectionPosition};
    fn at(x: i32, y: i32, z: i32) -> Pos {
        Pos([x, y, z])
    }
    fn scene() -> Level {
        World::new((0..3).map(|x| SectionPosition::new([x, 0, 0]).unwrap()))
    }
    fn put(world: &mut Level, p: Pos, state: State) {
        world.apply(&[BlockEdit { position: p, state }]).unwrap();
    }
    fn wheel_at(world: &mut Level, x: i32, reversed: bool) -> Pos {
        let center = at(x, 4, 6);
        let wheel = Waterwheel {
            center,
            facing: HorizontalFacing::North,
        };
        for z in -1..=1 {
            let n = if reversed { 6 + z } else { 6 - z };
            put(
                world,
                at(x, 3, 6 + z),
                FluidKind::Water.flow_state(n as u32),
            );
        }
        world.apply(&wheel.placement(world).unwrap()).unwrap();
        center
    }
    #[test]
    fn connected_shaft_ends_follow_the_local_axis_and_reappear_on_removal() {
        let mut world = scene();
        for state in [SHORT_AXLE, SHORT_AXLE_Y, SHORT_AXLE_Z] {
            let p = at(15, 6, 6);
            let a = p.checked_offset(DIR[2 * axis(state) + 1]).unwrap();
            let b = p.checked_offset(DIR[2 * axis(state)]).unwrap();
            let flags =
                |w: &Level, at| w.transmission_parts().find(|(p, _, _)| *p == at).unwrap().2;
            for pos in [a, p, b] {
                put(&mut world, pos, state);
            }
            assert_eq!(flags(&world, p), [true, true]);
            assert_eq!(flags(&world, a), [false, true]);
            assert_eq!(flags(&world, b), [true, false]);
            put(&mut world, a, WOODEN_SPLITTER);
            assert_eq!(flags(&world, p), [false, true]);
            put(&mut world, b, AIR);
            assert_eq!(flags(&world, p), [false, false]);
            put(
                &mut world,
                b,
                if state == SHORT_AXLE {
                    SHORT_AXLE_Z
                } else {
                    SHORT_AXLE
                },
            );
            assert_eq!(flags(&world, p), [false, false]);
            for pos in [a, p, b] {
                put(&mut world, pos, AIR);
            }
        }
    }

    #[test]
    fn length_cap_applies_across_closed_branches_and_two_network_joins() {
        let mut world = scene();
        let w = wheel_at(&mut world, 2, false);
        let mut irr = Irrigation::default();
        for i in 1..=20 {
            let p = at(2 + i, 4, 6);
            world.drives.validate(p, SHORT_AXLE).unwrap();
            put(&mut world, p, SHORT_AXLE);
            let r = irr.read_drive(&world, w).1;
            assert_eq!(r.count, i as usize);
            assert_eq!(r.loss, u8::from(i > 10));
        }
        put(&mut world, at(13, 4, 6), CLUTCH_OPEN);
        assert!(world.drives.validate(at(23, 4, 6), SHORT_AXLE).is_err());
        assert_eq!(irr.read_drive(&world, w).1.count, 20);
        put(&mut world, at(8, 4, 6), AIR);
        put(&mut world, at(23, 4, 6), SHORT_AXLE);
        assert!(world.drives.validate(at(8, 4, 6), SHORT_AXLE).is_err());
        put(&mut world, at(23, 4, 6), AIR);
        put(&mut world, at(8, 4, 6), SHORT_AXLE);
        let last = wheel_at(&mut world, 23, true);
        irr.allocate(&world, BTreeSet::new());
        assert_eq!(irr.read_drive(&world, last).1.wheels, 2);
        put(&mut world, at(8, 4, 6), AIR);
        assert_eq!(
            world.drives.validate(at(8, 4, 6), WOODEN_WATERWHEEL),
            Err("木制传动网最多接入两台水轮")
        );
        put(&mut world, at(8, 4, 6), SHORT_AXLE);
        put(&mut world, at(13, 4, 6), WOODEN_CLUTCH);
        let r = irr.read_drive(&world, last).1;
        assert_eq!((r.supply, r.loss, r.direction), (24, 1, 1));
        assert_eq!(r.driver, Some(w));
    }

    #[test]
    fn one_wheel_shares_capacity_in_start_order_and_clutch_releases_the_branch() {
        let mut world = scene();
        let w = wheel_at(&mut world, 2, false);
        let mut irr = Irrigation::default();
        let first = at(7, 4, 6);
        let second = at(4, 4, 9);
        let next = at(4, 4, 3);
        for (p, s) in [
            (at(3, 4, 6), SHORT_AXLE),
            (at(4, 4, 6), WOODEN_SPLITTER),
            (at(5, 4, 6), SHORT_AXLE),
            (at(6, 4, 6), WOODEN_CLUTCH),
            (first, WATER_MILL),
            (at(4, 4, 7), SHORT_AXLE_Z),
            (at(4, 4, 8), SHORT_AXLE_Z),
            (second, WATER_MILL_Z),
            (at(4, 4, 5), SHORT_AXLE_Z),
            (at(4, 4, 4), SHORT_AXLE_Z),
            (next, WATER_MILL_Z),
        ] {
            put(&mut world, p, s);
        }
        irr.allocate(&world, [first, second].into());
        irr.allocate(&world, [next, first, second].into());
        let (drive, r) = irr.read_drive(&world, next);
        assert_eq!((r.supply, r.load, r.loss), (12, 8, 1));
        assert_eq!(drive, Drive::Waiting(1));
        assert_eq!(irr.power(&world, first), 6);
        let clutch = at(6, 4, 6);
        put(&mut world, clutch, CLUTCH_OPEN);
        irr.allocate(&world, [first, second, next].into());
        assert_eq!(irr.power(&world, next), 6);
        assert_eq!(irr.power(&world, first), 0);
        assert_eq!(irr.read_drive(&world, next).1.count, r.count);
        put(&mut world, clutch, WOODEN_CLUTCH);
        irr.allocate(&world, [first, second, next].into());
        assert_eq!(irr.power(&world, first), 0);
        irr.allocate(&world, [first, second].into());
        assert_eq!(irr.power(&world, first), 6);
        irr.buckets.insert(w);
        irr.allocate(&world, [first].into());
        assert_eq!(irr.read_drive(&world, first).0, Drive::Lifting);
        assert_eq!(irr.read_drive(&world, first).1.load, 0);
    }
    #[test]
    fn vertical_shaft_and_pair_of_elbows_route_to_horizontal_machine() {
        let mut world = scene();
        wheel_at(&mut world, 2, false);
        let mut irr = Irrigation::default();
        let low = placement(
            Item::WoodenElbow,
            SHORT_AXLE,
            [1, 0, 0],
            [0., 1., 0.],
            false,
        );
        let high = placement(
            Item::WoodenElbow,
            SHORT_AXLE_Y,
            [0, 1, 0],
            [1., 0., 0.],
            false,
        );
        for (p, s) in [
            (at(3, 4, 6), low),
            (at(3, 5, 6), SHORT_AXLE_Y),
            (at(3, 6, 6), high),
            (at(4, 6, 6), SHORT_AXLE),
            (at(5, 6, 6), WATER_MILL),
        ] {
            put(&mut world, p, s)
        }
        let mill = at(5, 6, 6);
        irr.allocate(&world, [mill].into());
        let (d, r) = irr.read_drive(&world, mill);
        assert_eq!((d, r.loss, r.load), (Drive::Powered(6), 2, 4));
        put(&mut world, at(3, 6, 6), switched(high));
        assert_eq!(irr.power(&world, mill), 0);
        let layout = std::ptr::from_ref(world.drives.layout());
        put(&mut world, at(2, 3, 6), WATERWHEEL_PART);
        assert!(world.drives.layout.get().is_some());
        assert_eq!(std::ptr::from_ref(world.drives.layout()), layout);
        irr.allocate(&world, [mill].into());
        assert_eq!(irr.power(&world, at(3, 4, 6)), 0);
        for code in WOODEN_ELBOW..WOODEN_SPLITTER {
            let (a, b) = elbow(code);
            assert_ne!(a / 2, b / 2);
            assert_eq!(ports(code).count_ones(), 2);
            assert_eq!(code, (0..4).fold(code, |s, _| switched(s)));
        }
    }
}
