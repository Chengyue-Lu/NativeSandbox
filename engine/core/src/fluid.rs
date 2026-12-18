use std::{
    collections::{BTreeMap, BTreeSet, HashMap, hash_map::Entry},
    ops::Bound::{Excluded, Unbounded},
};

use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockEdit, BlockPosition, BlockSample, BlockState, DenseSection, SectionPosition, World,
    content::{COBBLESTONE, FIRE, FluidKind, is_flow, is_solid},
};

const UPDATES_PER_TICK: usize = 1_024;
const READY_RESERVE: usize = UPDATES_PER_TICK / 4;
const READY_REGION_EDGE: i32 = 16;
const READY_REGION_BATCH: usize = 8;
const WATER_DELAY: u64 = 5;
const LAVA_DELAY: u64 = 30;
const HORIZONTAL: [[i32; 3]; 4] = [[-1, 0, 0], [0, 0, -1], [0, 0, 1], [1, 0, 0]];
const UP: [i32; 3] = [0, 1, 0];
const DOWN: [i32; 3] = [0, -1, 0];
const INPUT_FACES: [[i32; 3]; 5] = [
    UP,
    HORIZONTAL[0],
    HORIZONTAL[1],
    HORIZONTAL[2],
    HORIZONTAL[3],
];
const MAX_CACHED_INPUTS: usize = 65_536;
const WATER_REACH: u8 = 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FaceOffer {
    kind: Option<FluidKind>,
    strength: u8,
    source: bool,
}

impl From<BlockState> for FaceOffer {
    fn from(state: BlockState) -> Self {
        let kind = FluidKind::at(state);
        Self {
            kind,
            strength: kind.map_or(0, |kind| kind.strength(state) as u8),
            source: kind.is_some_and(|kind| kind.is_source(state)),
        }
    }
}

type IncomingOffers = [Option<FaceOffer>; INPUT_FACES.len()];

fn sample_offers(world: &World<DenseSection>, position: BlockPosition) -> IncomingOffers {
    INPUT_FACES.map(|offset| sample(world, position, offset).map(FaceOffer::from))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FluidActivity {
    pub water: usize,
    pub lava: usize,
    pub rock: usize,
    pub pending: usize,
    pub examined: usize,
    pub unchanged: usize,
    pub ready: usize,
    pub missing_terrain: usize,
    pub scheduled: usize,
    pub due: usize,
    pub max_ready_wait: u64,
    pub max_overdue_wait: u64,
    pub skipped_notices: usize,
    pub finite: crate::FiniteFluidProfile,
}

impl FluidActivity {
    pub fn total(self) -> usize {
        self.water + self.lava + self.rock
    }
}

#[derive(Debug, Default, Eq, PartialEq)]
struct FluidProfile {
    tick: u64,
    ready_since: HashMap<[i32; 3], u64>,
    ready_at: BTreeMap<u64, usize>,
    skipped_notices: usize,
}

impl FluidProfile {
    fn mark_ready(&mut self, position: BlockPosition) {
        self.ready_since.insert(position.0, self.tick);
        *self.ready_at.entry(self.tick).or_default() += 1;
    }

    fn take_ready(&mut self, position: BlockPosition) -> u64 {
        let Some(since) = self.ready_since.remove(&position.0) else {
            return 0;
        };
        let remaining = self
            .ready_at
            .get_mut(&since)
            .expect("ready age was counted");
        *remaining -= 1;
        if *remaining == 0 {
            self.ready_at.remove(&since);
        }
        self.tick.saturating_sub(since)
    }
}

#[derive(Clone, Debug, Default)]
struct ReadyFluids {
    regions: BTreeMap<[i32; 2], BTreeSet<(u64, BlockPosition)>>,
    arrival: HashMap<[i32; 3], u64>,
    next_arrival: u64,
}

impl ReadyFluids {
    fn iter(&self) -> impl Iterator<Item = &BlockPosition> {
        self.regions
            .values()
            .flatten()
            .map(|(_, position)| position)
    }

    fn len(&self) -> usize {
        self.arrival.len()
    }

    fn contains(&self, position: &BlockPosition) -> bool {
        self.arrival.contains_key(&position.0)
    }

    fn insert(&mut self, position: BlockPosition) -> bool {
        let Entry::Vacant(entry) = self.arrival.entry(position.0) else {
            return false;
        };
        entry.insert(self.next_arrival);
        self.regions
            .entry(ready_region(position))
            .or_default()
            .insert((self.next_arrival, position));
        self.next_arrival += 1;
        true
    }

    fn remove(&mut self, position: BlockPosition) {
        let Some(arrival) = self.arrival.remove(&position.0) else {
            return;
        };
        let key = ready_region(position);
        let region = self.regions.get_mut(&key).expect("ready region exists");
        region.remove(&(arrival, position));
        if region.is_empty() {
            self.regions.remove(&key);
        }
    }

    fn take_after(
        &mut self,
        last: Option<BlockPosition>,
        remaining: &mut usize,
    ) -> Option<BlockPosition> {
        let last = last.map(ready_region);
        let current = last
            .filter(|_| *remaining > 0)
            .and_then(|key| self.regions.get(&key));
        let region = match current {
            Some(region) => region,
            None => {
                *remaining = READY_REGION_BATCH;
                last.and_then(|key| self.regions.range((Excluded(key), Unbounded)).next())
                    .or_else(|| self.regions.first_key_value())?
                    .1
            }
        };
        let &(_, position) = region.first().expect("ready region has work");
        self.remove(position);
        *remaining -= 1;
        Some(position)
    }
}

impl PartialEq for ReadyFluids {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl Eq for ReadyFluids {}

impl Serialize for ReadyFluids {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Keep the flat coordinate list and write each region in its service order.
        serializer.collect_seq(self.iter())
    }
}

impl<'de> Deserialize<'de> for ReadyFluids {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut queued = Self::default();
        for position in Vec::<BlockPosition>::deserialize(deserializer)? {
            queued.insert(position);
        }
        Ok(queued)
    }
}

fn ready_region(BlockPosition([x, _, z]): BlockPosition) -> [i32; 2] {
    [
        x.div_euclid(READY_REGION_EDGE),
        z.div_euclid(READY_REGION_EDGE),
    ]
}

#[derive(Debug, Default, Deserialize, Serialize)]
pub(crate) struct FluidTicks {
    queued: ReadyFluids,
    waiting: BTreeSet<BlockPosition>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::simulation::deserialize_tick_buckets"
    )]
    deferred: BTreeMap<u64, BTreeSet<BlockPosition>>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::simulation::deserialize_tick_buckets"
    )]
    water_deferred: BTreeMap<u64, BTreeSet<BlockPosition>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ready_after: Option<BlockPosition>,
    #[serde(skip)]
    profile: Option<FluidProfile>,
    #[serde(skip)]
    incoming: HashMap<[i32; 3], IncomingOffers>,
}

impl PartialEq for FluidTicks {
    fn eq(&self, other: &Self) -> bool {
        self.queued == other.queued
            && self.waiting == other.waiting
            && self.deferred == other.deferred
            && self.water_deferred == other.water_deferred
            && self.ready_after == other.ready_after
            && self.profile == other.profile
    }
}

impl Eq for FluidTicks {}

impl Clone for FluidTicks {
    fn clone(&self) -> Self {
        Self {
            queued: self.queued.clone(),
            waiting: self.waiting.clone(),
            deferred: self.deferred.clone(),
            water_deferred: self.water_deferred.clone(),
            ready_after: self.ready_after,
            // World snapshots keep simulation state only.
            profile: None,
            incoming: HashMap::new(),
        }
    }
}

impl FluidTicks {
    fn offers_at(
        &mut self,
        world: &World<DenseSection>,
        position: BlockPosition,
    ) -> IncomingOffers {
        if let Some(&offers) = self.incoming.get(&position.0) {
            return offers;
        }
        let offers = sample_offers(world, position);
        if self.incoming.len() < MAX_CACHED_INPUTS {
            self.incoming.insert(position.0, offers);
        }
        offers
    }

    pub(crate) fn clear_incoming(&mut self) {
        self.incoming.clear();
    }

    pub(crate) fn enable_profile(&mut self, tick: u64) {
        let mut profile = FluidProfile {
            tick,
            ..FluidProfile::default()
        };
        for &position in self.queued.iter() {
            profile.mark_ready(position);
        }
        self.profile = Some(profile);
    }

    pub(crate) fn begin_tick(&mut self, tick: u64) {
        if let Some(profile) = &mut self.profile {
            profile.tick = tick;
            profile.skipped_notices = 0;
        }
    }

    pub(crate) fn observe(&self, activity: &mut FluidActivity) {
        let Some(profile) = &self.profile else { return };
        activity.ready = self.queued.len();
        activity.missing_terrain = self.waiting.len();
        activity.skipped_notices = profile.skipped_notices;
        if let Some((&oldest, _)) = profile.ready_at.first_key_value() {
            activity.max_ready_wait = activity.max_ready_wait.max(profile.tick - oldest);
        }
        for lane in [&self.deferred, &self.water_deferred] {
            for (&due, tasks) in lane {
                if due <= profile.tick {
                    activity.due += tasks.len();
                    activity.max_overdue_wait = activity.max_overdue_wait.max(profile.tick - due);
                } else {
                    activity.scheduled += tasks.len();
                }
            }
        }
        activity.pending =
            activity.ready + activity.missing_terrain + activity.due + activity.scheduled;
    }

    pub(crate) fn valid(&self, world: &World<DenseSection>) -> bool {
        self.queued
            .iter()
            .chain(&self.waiting)
            .chain(self.deferred.values().flatten())
            .chain(self.water_deferred.values().flatten())
            .all(|&position| world.sample(position) != BlockSample::Outside)
    }

    pub(crate) fn notice(&mut self, position: BlockPosition, world: &World<DenseSection>) {
        let offer = sample(world, position, [0; 3]).map(FaceOffer::from);
        for (face, [x, y, z]) in INPUT_FACES.into_iter().enumerate() {
            if let Some(target) = position.checked_offset([-x, -y, -z])
                && let Some(inputs) = self.incoming.get_mut(&target.0)
            {
                inputs[face] = offer;
            }
        }
        // Changing a cell can also change the sideways flow from the cell above it.
        let offsets = [[0, 0, 0], [0, -1, 0], [0, 1, 0]]
            .into_iter()
            .chain(HORIZONTAL)
            .chain(HORIZONTAL.map(|[x, _, z]| [x, 1, z]));
        for candidate in offsets.filter_map(|offset| position.checked_offset(offset)) {
            let current = flow_cell(world, candidate);
            if current == BlockSample::Outside {
                continue;
            }
            self.waiting.remove(&candidate);
            if let BlockSample::Resident(state) = current
                && FluidKind::at(state).is_none()
            {
                if matches!(state, AIR | FIRE) && self.queued.contains(&candidate) {
                    continue;
                }
                // Empty cells can only gain fluid from above or a horizontal neighbor.
                // Missing terrain might still contain a supply.
                if !matches!(state, AIR | FIRE)
                    || !std::iter::once(UP).chain(HORIZONTAL).any(|offset| {
                        sample(world, candidate, offset)
                            .is_none_or(|neighbor| FluidKind::at(neighbor).is_some())
                    })
                {
                    if let Some(profile) = &mut self.profile {
                        profile.skipped_notices += 1;
                    }
                    continue;
                }
            }
            self.enqueue(candidate);
        }
    }

    fn enqueue(&mut self, position: BlockPosition) {
        if self.queued.insert(position)
            && let Some(profile) = &mut self.profile
        {
            profile.mark_ready(position);
        }
    }

    pub(crate) fn outlet_topology_changed(
        &mut self,
        position: BlockPosition,
        world: &World<DenseSection>,
    ) {
        let reach = i32::from(WATER_REACH);
        for y in 0..=1 {
            for x in -reach..=reach {
                let remaining = reach - x.abs();
                for z in -remaining..=remaining {
                    let Some(provider) = position.checked_offset([x, y, z]) else {
                        continue;
                    };
                    if !world.block(provider).is_some_and(|state| {
                        FluidKind::at(crate::FluidState::flow_view(state)).is_some()
                    }) {
                        continue;
                    }
                    for offset in HORIZONTAL {
                        if let Some(target) = provider.checked_offset(offset)
                            && world
                                .block(target)
                                .map(crate::FluidState::flow_view)
                                .is_some_and(passable)
                        {
                            self.waiting.remove(&target);
                            self.enqueue(target);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn sections_loaded(&mut self, added: &[SectionPosition]) {
        if added.is_empty() {
            return;
        }
        self.clear_incoming();
        self.waiting.retain(|&position| {
            let coordinates = position.split().0.coordinates();
            let nearby = added.iter().any(|section| {
                section
                    .coordinates()
                    .into_iter()
                    .zip(coordinates)
                    .all(|(a, b)| a.abs_diff(b) <= 1)
            });
            if nearby
                && self.queued.insert(position)
                && let Some(profile) = &mut self.profile
            {
                profile.mark_ready(position);
            }
            !nearby
        });
    }

    pub(crate) fn updates(
        &mut self,
        world: &World<DenseSection>,
        tick: u64,
        occupied: impl Fn(BlockPosition) -> bool,
    ) -> (Vec<BlockEdit>, FluidActivity) {
        let mut edits = Vec::new();
        let mut activity = FluidActivity::default();
        let mut retry = Vec::new();
        let mut spread = BTreeMap::new();
        let mut edited = BTreeSet::new();
        // Serve nearby cells together to avoid rebuilding distant meshes on every update.
        let mut ready_remaining = 0;
        for slot in 0..UPDATES_PER_TICK {
            let ready = (slot >= UPDATES_PER_TICK - READY_RESERVE)
                .then(|| self.take_ready(&mut ready_remaining))
                .flatten();
            let due = if ready.is_none() {
                self.take_due(tick)
            } else {
                None
            };
            let Some(position) = ready
                .or(due.map(|(position, _, _)| position))
                .or_else(|| self.take_ready(&mut ready_remaining))
            else {
                break;
            };
            if let Some((_, _, deadline)) = due {
                self.queued.remove(position);
                activity.max_overdue_wait = activity.max_overdue_wait.max(tick - deadline);
            }
            activity.examined += 1;
            if let Some(profile) = &mut self.profile {
                activity.max_ready_wait = activity.max_ready_wait.max(profile.take_ready(position));
            }
            if edited.contains(&position) {
                continue;
            }
            let Some(current) = sample(world, position, [0; 3]) else {
                self.waiting.insert(position);
                continue;
            };
            let due_kind = due.map(|(_, kind, _)| kind);
            let next = match resolve(
                world,
                position,
                current,
                due_kind == Some(FluidKind::Lava),
                self.offers_at(world, position),
                &mut spread,
            ) {
                Some(change) => change,
                None => {
                    self.waiting.insert(position);
                    continue;
                }
            };
            // Only water can pass through the paddles. Recompose every change
            // with the same rim, including drainage and source renewal.
            let next = if !matches!(next, Change::Keep)
                && let Some(rim) = world
                    .terrain_block(position)
                    .filter(|&s| crate::content::is_wheel_rim(s))
            {
                match next {
                    Change::Flow(FluidKind::Water, state) => {
                        let (_, water) = crate::FluidState::split_block(state);
                        Change::Flow(FluidKind::Water, water.map_or(rim, |f| f.project(rim)))
                    }
                    _ => Change::Keep,
                }
            } else {
                next
            };
            if let Some(kind) = next.delay_kind()
                && due_kind != Some(kind)
            {
                let (lane, delay) = match kind {
                    // Neighbor edits become visible to this resolver on the next tick.
                    FluidKind::Water => (&mut self.water_deferred, WATER_DELAY - 1),
                    FluidKind::Lava => (&mut self.deferred, LAVA_DELAY),
                };
                if !lane.values().any(|positions| positions.contains(&position)) {
                    lane.entry(tick.saturating_add(delay))
                        .or_default()
                        .insert(position);
                }
                continue;
            }
            match next {
                Change::Keep => activity.unchanged += 1,
                Change::Rock { .. } => {
                    if occupied(position) {
                        if due_kind == Some(FluidKind::Lava) {
                            self.deferred
                                .entry(tick.saturating_add(1))
                                .or_default()
                                .insert(position);
                        } else {
                            retry.push(position);
                        }
                        continue;
                    }
                    activity.rock += 1;
                    edited.insert(position);
                    edits.push(BlockEdit {
                        position,
                        state: COBBLESTONE,
                    });
                }
                Change::Flow(kind, state) => {
                    match kind {
                        FluidKind::Water => activity.water += 1,
                        FluidKind::Lava => activity.lava += 1,
                    }
                    edited.insert(position);
                    edits.push(BlockEdit { position, state });
                }
            }
        }
        for position in retry {
            if self.queued.insert(position)
                && let Some(profile) = &mut self.profile
            {
                profile.mark_ready(position);
            }
        }
        activity.pending = self.queued.len()
            + self.waiting.len()
            + self.deferred.values().map(BTreeSet::len).sum::<usize>()
            + self
                .water_deferred
                .values()
                .map(BTreeSet::len)
                .sum::<usize>();
        (edits, activity)
    }

    fn take_ready(&mut self, remaining: &mut usize) -> Option<BlockPosition> {
        let next = self.queued.take_after(self.ready_after, remaining)?;
        self.ready_after = Some(next);
        Some(next)
    }

    fn take_due(&mut self, tick: u64) -> Option<(BlockPosition, FluidKind, u64)> {
        let water_first = self
            .water_deferred
            .first_key_value()
            .is_some_and(|(water, _)| {
                self.deferred
                    .first_key_value()
                    .is_none_or(|(lava, _)| water < lava)
            });
        let (lane, kind) = if water_first {
            (&mut self.water_deferred, FluidKind::Water)
        } else {
            (&mut self.deferred, FluidKind::Lava)
        };
        let mut first = lane.first_entry()?;
        let deadline = *first.key();
        if deadline > tick {
            return None;
        }
        let position = first.get_mut().pop_first();
        if first.get().is_empty() {
            first.remove();
        }
        position.map(|position| (position, kind, deadline))
    }
}

fn passable(state: BlockState) -> bool {
    matches!(state, AIR | FIRE) || is_flow(state)
}

fn flow_cell(world: &World<DenseSection>, at: BlockPosition) -> BlockSample {
    match world.sample(at) {
        BlockSample::Resident(state) => BlockSample::Resident(crate::FluidState::flow_view(state)),
        other => other,
    }
}

fn sample(
    world: &World<DenseSection>,
    position: BlockPosition,
    offset: [i32; 3],
) -> Option<BlockState> {
    match position
        .checked_offset(offset)
        .map_or(BlockSample::Outside, |target| flow_cell(world, target))
    {
        BlockSample::Resident(state) => Some(state),
        BlockSample::Outside => Some(AIR),
        BlockSample::Unresident => None,
    }
}

#[derive(Clone, Copy)]
enum Change {
    Keep,
    Flow(FluidKind, BlockState),
    Rock { downward: bool },
}

impl Change {
    fn delay_kind(self) -> Option<FluidKind> {
        match self {
            Self::Flow(kind, _) => Some(kind),
            Self::Rock { downward: true, .. } => Some(FluidKind::Lava),
            _ => None,
        }
    }
}

fn touches_water(offers: IncomingOffers) -> Option<bool> {
    let mut unknown = false;
    for offer in offers {
        match offer {
            Some(offer) if offer.kind == Some(FluidKind::Water) => return Some(true),
            None => unknown = true,
            _ => {}
        }
    }
    (!unknown).then_some(false)
}

fn resolve(
    world: &World<DenseSection>,
    position: BlockPosition,
    current: BlockState,
    lava_due: bool,
    offers: IncomingOffers,
    spread: &mut BTreeMap<BlockPosition, u8>,
) -> Option<Change> {
    let current_kind = FluidKind::at(current);
    if current_kind == Some(FluidKind::Lava) && touches_water(offers)? {
        return Some(Change::Rock { downward: false });
    }
    if current_kind == Some(FluidKind::Water)
        && offers[0]?.kind == Some(FluidKind::Lava)
        && let Some(above) = position.checked_offset(UP)
        && !touches_water(sample_offers(world, above))?
    {
        return Some(Change::Rock { downward: true });
    }
    if !passable(current) {
        return Some(Change::Keep);
    }
    if current_kind != Some(FluidKind::Lava)
        && offers[1..]
            .iter()
            .flatten()
            .filter(|offer| offer.source && offer.kind == Some(FluidKind::Water))
            .take(2)
            .count()
            == 2
    {
        let below = sample(world, position, DOWN)?;
        if is_solid(below) || FluidKind::Water.is_source(below) {
            return Some(Change::Flow(FluidKind::Water, FluidKind::Water.source()));
        }
    }
    let (kind, level) = if let Some(kind) = current_kind {
        (kind, supply(world, position, kind, offers, spread)?)
    } else {
        let (first, second) = if lava_due {
            (FluidKind::Lava, FluidKind::Water)
        } else {
            (FluidKind::Water, FluidKind::Lava)
        };
        let level = supply(world, position, first, offers, spread)?;
        if level > 0 {
            (first, level)
        } else {
            (second, supply(world, position, second, offers, spread)?)
        }
    };
    let state = if level == 0 {
        if current == FIRE { FIRE } else { AIR }
    } else {
        kind.flow_state(level)
    };
    Some(if state == current {
        Change::Keep
    } else {
        Change::Flow(kind, state)
    })
}

fn supply(
    world: &World<DenseSection>,
    position: BlockPosition,
    kind: FluidKind,
    offers: IncomingOffers,
    spread: &mut BTreeMap<BlockPosition, u8>,
) -> Option<u32> {
    if offers[0]?.kind == Some(kind) {
        return Some(FluidKind::FULL);
    }
    let mut level = 0;
    let loss = if kind == FluidKind::Lava { 2 } else { 1 };
    for ([x, _, z], offer) in HORIZONTAL.into_iter().zip(offers.into_iter().skip(1)) {
        let offer = offer?;
        if offer.kind != Some(kind) {
            continue;
        }
        let lateral = u32::from(offer.strength).saturating_sub(loss);
        if lateral > level {
            let from = position.checked_offset([x, 0, z])?;
            let below = sample(world, from, DOWN)?;
            let same_below = FluidKind::at(below) == Some(kind);
            let can_spread_sideways = if same_below {
                offer.source
            } else {
                !passable(below) && FluidKind::at(below).is_none()
            };
            if can_spread_sideways {
                let directions = *spread
                    .entry(from)
                    .or_insert_with(|| spread_directions(world, from, kind));
                let direction = HORIZONTAL
                    .iter()
                    .position(|&offset| offset == [-x, 0, -z])
                    .unwrap();
                if directions & (1 << direction) != 0 {
                    level = lateral;
                }
            }
        }
    }
    Some(level)
}

fn flow_path_cell(state: BlockState, kind: FluidKind) -> bool {
    matches!(state, AIR | FIRE) || FluidKind::flowing(state) == Some(kind)
}

fn spread_directions(world: &World<DenseSection>, from: BlockPosition, kind: FluidKind) -> u8 {
    const EDGE: usize = WATER_REACH as usize * 2 + 1;
    const CELLS: usize = EDGE * EDGE;
    const CENTER: usize = CELLS / 2;
    let reach = if kind == FluidKind::Water {
        WATER_REACH
    } else {
        3
    };
    let offset = |slot: usize, y| {
        let x = (slot % EDGE) as i32 - i32::from(WATER_REACH);
        let z = (slot / EDGE) as i32 - i32::from(WATER_REACH);
        [x, y, z]
    };
    let mut queue = [0; CELLS];
    let mut depth_at = [0; CELLS];
    let mut routes = [0; CELLS];
    queue[0] = CENTER;
    depth_at[CENTER] = u8::MAX;
    let (mut start, mut end) = (0, 1);
    let mut fallback = 0;

    // Every frontier collects all first directions that reach a cell at its shortest distance.
    for depth in 1..=reach {
        let next_start = end;
        for head in start..next_start {
            let slot = queue[head];
            for (direction, [dx, _, dz]) in HORIZONTAL.into_iter().enumerate() {
                let next = slot.wrapping_add_signed(dx as isize + dz as isize * EDGE as isize);
                if depth_at[next] == 0 {
                    if sample(world, from, offset(next, 0))
                        .is_some_and(|state| flow_path_cell(state, kind))
                    {
                        depth_at[next] = depth;
                        queue[end] = next;
                        end += 1;
                    } else {
                        depth_at[next] = u8::MAX;
                    }
                }
                if depth_at[next] == depth {
                    routes[next] |= if depth == 1 {
                        1 << direction
                    } else {
                        routes[slot]
                    };
                }
            }
        }
        let mut outlets = 0;
        for &slot in &queue[next_start..end] {
            let below = from
                .checked_offset(offset(slot, -1))
                .map_or(BlockSample::Outside, |position| flow_cell(world, position));
            if matches!(below, BlockSample::Resident(state) if
                matches!(state, AIR | FIRE) || FluidKind::at(state) == Some(kind))
            {
                outlets |= routes[slot];
            }
            if depth == 1 {
                fallback |= routes[slot];
            }
        }
        if outlets != 0 {
            return outlets;
        }
        if next_start == end {
            break;
        }
        start = next_start;
    }
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        WorldBounds,
        content::{LAVA_FLOW_MAX, LAVA_SOURCE, SHALLOW_FLOW_MAX, SPRING, STONE},
    };

    #[test]
    fn outlet_search_matches_the_recursive_reference() {
        fn distance(
            world: &World<DenseSection>,
            at: BlockPosition,
            previous: BlockPosition,
            kind: FluidKind,
            remaining: u8,
        ) -> u8 {
            if at
                .checked_offset(DOWN)
                .and_then(|below| world.block(below))
                .is_some_and(|state| {
                    matches!(state, AIR | FIRE) || FluidKind::at(state) == Some(kind)
                })
            {
                return 0;
            }
            if remaining == 0 {
                return u8::MAX;
            }
            HORIZONTAL
                .into_iter()
                .filter_map(|offset| {
                    let next = at.checked_offset(offset)?;
                    (next != previous
                        && sample(world, at, offset)
                            .is_some_and(|state| flow_path_cell(state, kind)))
                    .then(|| distance(world, next, at, kind, remaining - 1).saturating_add(1))
                })
                .min()
                .unwrap_or(u8::MAX)
        }

        let from = BlockPosition([8, 2, 8]);
        let mut world = World::<DenseSection>::new([from.split().0]);
        for seed in 0..96 {
            let mut edits = Vec::new();
            for z in -5..=5 {
                for x in -5..=5 {
                    let hash = crate::terrain::hash(seed, x, z);
                    let floor = match hash % 79 {
                        0 => AIR,
                        1 => LAVA_FLOW_MAX,
                        2 => SHALLOW_FLOW_MAX,
                        _ => STONE,
                    };
                    let path = match (hash >> 10) % 19 {
                        0..=2 => STONE,
                        3 => LAVA_FLOW_MAX,
                        4 => SHALLOW_FLOW_MAX,
                        5 => SPRING,
                        _ => AIR,
                    };
                    edits.push(BlockEdit {
                        position: from.checked_offset([x, -1, z]).unwrap(),
                        state: floor,
                    });
                    edits.push(BlockEdit {
                        position: from.checked_offset([x, 0, z]).unwrap(),
                        state: path,
                    });
                }
            }
            world.apply(&edits).unwrap();
            for kind in [FluidKind::Water, FluidKind::Lava] {
                let steps = if kind == FluidKind::Water { 4 } else { 2 };
                let mut best = u8::MAX;
                let mut expected = 0;
                for (direction, offset) in HORIZONTAL.into_iter().enumerate() {
                    if !sample(&world, from, offset)
                        .is_some_and(|state| flow_path_cell(state, kind))
                    {
                        continue;
                    }
                    let cost = distance(
                        &world,
                        from.checked_offset(offset).unwrap(),
                        from,
                        kind,
                        steps,
                    );
                    if cost < best {
                        best = cost;
                        expected = 0;
                    }
                    if cost == best {
                        expected |= 1 << direction;
                    }
                }
                assert_eq!(
                    spread_directions(&world, from, kind),
                    expected,
                    "seed {seed}, {kind:?}"
                );
            }
        }
    }

    #[test]
    fn fluid_profile_counts_work_and_keeps_queue_age_out_of_snapshots() {
        let at = BlockPosition([6, 6, 6]);
        let future = BlockPosition([7, 7, 7]);
        let mut fluid = FluidTicks::default();
        let world = World::<DenseSection>::new([at.split().0]);
        fluid.queued.insert(at);
        fluid.water_deferred.insert(50, BTreeSet::from([future]));
        fluid.enable_profile(10);
        fluid.begin_tick(17);

        let (edits, mut activity) = fluid.updates(&world, 17, |_| false);
        fluid.observe(&mut activity);
        assert!(edits.is_empty());
        assert_eq!((activity.examined, activity.unchanged), (1, 1));
        assert_eq!(activity.max_ready_wait, 7);
        assert_eq!(
            (
                activity.ready,
                activity.due,
                activity.scheduled,
                activity.pending
            ),
            (0, 0, 1, 1)
        );
        assert!(fluid.clone().profile.is_none());
    }

    #[test]
    fn notices_skip_dry_cells_but_keep_dependencies_on_unloaded_terrain() {
        let dry = BlockPosition([4, 4, 4]);
        let edge = BlockPosition([15, 4, 4]);
        let bounds =
            WorldBounds::new(BlockPosition([0, 0, 0]), BlockPosition([31, 15, 15])).unwrap();
        let mut world = World::<DenseSection>::with_bounds(bounds, [dry.split().0]).unwrap();
        world
            .apply(&[BlockEdit {
                position: dry,
                state: STONE,
            }])
            .unwrap();
        let mut fluid = FluidTicks::default();
        fluid.enable_profile(0);
        fluid.notice(dry, &world);
        let mut activity = FluidActivity::default();
        fluid.observe(&mut activity);
        assert_eq!(fluid.queued.len(), 0);
        assert_eq!(activity.skipped_notices, 11);

        fluid.notice(edge, &world);
        assert!(fluid.queued.contains(&edge));
        fluid.updates(&world, 0, |_| false);
        assert!(fluid.waiting.contains(&edge));
        let east = BlockPosition([16, 4, 4]).split().0;
        assert!(world.insert_section(east, DenseSection::default()));
        fluid.sections_loaded(&[east]);
        assert!(fluid.queued.contains(&edge));
    }

    #[test]
    fn ready_water_updates_cannot_keep_later_positions_waiting_indefinitely() {
        let low = BlockPosition([0, 0, 0]);
        let high = BlockPosition([5, 0, 0]);
        let mut fluid = FluidTicks::default();
        let mut remaining = 0;
        fluid.queued.insert(low);
        fluid.queued.insert(high);
        assert_eq!(fluid.take_ready(&mut remaining), Some(low));
        for _ in 0..10 {
            fluid.queued.insert(low);
            assert_eq!(fluid.take_ready(&mut remaining), Some(high));
            fluid.queued.insert(high);
            assert_eq!(fluid.take_ready(&mut remaining), Some(low));
        }
    }

    #[test]
    fn busy_region_and_due_work_leave_budget_for_a_separate_waterway() {
        let mut fluid = FluidTicks::default();
        for y in 0..UPDATES_PER_TICK as i32 {
            fluid.queued.insert(BlockPosition([-17, y, 0]));
        }
        let other = BlockPosition([-1, 0, 0]);
        fluid.queued.insert(other);
        let mut remaining = 0;
        for y in 0..READY_REGION_BATCH as i32 {
            assert_eq!(
                fluid.take_ready(&mut remaining),
                Some(BlockPosition([-17, y, 0]))
            );
        }
        assert_eq!(fluid.take_ready(&mut remaining), Some(other));
        fluid.queued.insert(other);
        let due = (0..UPDATES_PER_TICK as i32).map(|x| BlockPosition([x, 0, 0]));
        fluid.deferred.insert(1, due.collect());
        let world = World::<DenseSection>::new([other.split().0]);
        let (_, activity) = fluid.updates(&world, 1, |_| false);
        assert_eq!(activity.examined, UPDATES_PER_TICK);
        assert_eq!(fluid.deferred[&1].len(), READY_RESERVE);
        assert!(!fluid.queued.contains(&other));
    }

    #[test]
    fn water_contact_turns_either_lava_state_into_cobblestone_at_the_contact() {
        let lava = BlockPosition([5, 3, 5]);
        let side = BlockPosition([6, 3, 5]);
        let above = BlockPosition([5, 4, 5]);
        let below = BlockPosition([5, 2, 5]);
        for (water, state) in [
            (side, LAVA_SOURCE),
            (side, LAVA_FLOW_MAX),
            (above, LAVA_SOURCE),
        ] {
            let mut world = World::<DenseSection>::new([lava.split().0]);
            world
                .apply(&[
                    BlockEdit {
                        position: lava,
                        state,
                    },
                    BlockEdit {
                        position: water,
                        state: SPRING,
                    },
                    BlockEdit {
                        position: below,
                        state: SHALLOW_FLOW_MAX,
                    },
                ])
                .unwrap();
            let mut fluid = FluidTicks::default();
            fluid.notice(lava, &world);
            let (edits, activity) = fluid.updates(&world, 0, |_| false);
            assert_eq!(activity.rock, 1);
            assert_eq!(
                edits,
                [BlockEdit {
                    position: lava,
                    state: COBBLESTONE,
                }]
            );
        }
    }

    #[test]
    fn an_empty_cell_cannot_make_rock_before_the_fluids_touch() {
        let water = BlockPosition([3, 1, 4]);
        let meeting = BlockPosition([4, 1, 4]);
        let lava = BlockPosition([5, 1, 4]);
        let mut world = World::<DenseSection>::new([water.split().0]);
        world
            .apply(&[
                BlockEdit {
                    position: water,
                    state: SPRING,
                },
                BlockEdit {
                    position: water.checked_offset([0, -1, 0]).unwrap(),
                    state: STONE,
                },
                BlockEdit {
                    position: lava,
                    state: LAVA_FLOW_MAX,
                },
                BlockEdit {
                    position: lava.checked_offset([0, -1, 0]).unwrap(),
                    state: STONE,
                },
            ])
            .unwrap();
        assert!(matches!(
            resolve(
                &world,
                meeting,
                AIR,
                false,
                sample_offers(&world, meeting),
                &mut BTreeMap::new()
            ),
            Some(Change::Flow(FluidKind::Water, SHALLOW_FLOW_MAX))
        ));
        world
            .apply(&[BlockEdit {
                position: meeting,
                state: SHALLOW_FLOW_MAX,
            }])
            .unwrap();
        assert!(matches!(
            resolve(
                &world,
                lava,
                LAVA_FLOW_MAX,
                false,
                sample_offers(&world, lava),
                &mut BTreeMap::new()
            ),
            Some(Change::Rock { downward: false })
        ));
    }

    #[test]
    fn downward_cobblestone_waits_for_lava_to_spread_into_actual_water() {
        let lava = BlockPosition([5, 3, 5]);
        let water = BlockPosition([5, 2, 5]);
        let mut world = World::<DenseSection>::new([lava.split().0]);
        world
            .apply(&[
                BlockEdit {
                    position: lava,
                    state: LAVA_SOURCE,
                },
                BlockEdit {
                    position: water,
                    state: SPRING,
                },
            ])
            .unwrap();
        let mut fluid = FluidTicks::default();
        fluid.notice(lava, &world);
        assert!(
            fluid
                .updates(&world, 0, |_| false)
                .0
                .iter()
                .all(|edit| edit.position != water)
        );
        assert!(
            fluid
                .updates(&world, LAVA_DELAY - 1, |_| false)
                .0
                .iter()
                .all(|edit| edit.position != water)
        );
        let (edits, activity) = fluid.updates(&world, LAVA_DELAY, |_| false);
        assert_eq!(activity.rock, 1);
        assert!(edits.contains(&BlockEdit {
            position: water,
            state: COBBLESTONE
        }));
    }

    #[test]
    fn lava_moves_and_recedes_on_the_same_delayed_queue() {
        let lava = BlockPosition([5, 3, 5]);
        let below = BlockPosition([5, 2, 5]);
        let mut world = World::<DenseSection>::new([lava.split().0]);
        world
            .apply(&[BlockEdit {
                position: lava,
                state: LAVA_SOURCE,
            }])
            .unwrap();
        let mut fluid = FluidTicks::default();
        fluid.notice(lava, &world);
        assert!(fluid.updates(&world, 1, |_| false).0.is_empty());
        assert!(fluid.updates(&world, LAVA_DELAY, |_| false).0.is_empty());
        let (edits, activity) = fluid.updates(&world, LAVA_DELAY + 1, |_| false);
        assert_eq!(activity.lava, 1);
        assert_eq!(
            edits,
            [BlockEdit {
                position: below,
                state: LAVA_FLOW_MAX
            }]
        );
        world.apply(&edits).unwrap();
        world
            .apply(&[BlockEdit {
                position: lava,
                state: AIR,
            }])
            .unwrap();
        fluid.notice(lava, &world);
        let later = LAVA_DELAY + 2;
        assert!(fluid.updates(&world, later, |_| false).0.is_empty());
        assert!(
            fluid
                .updates(&world, later + LAVA_DELAY, |_| false)
                .0
                .contains(&BlockEdit {
                    position: below,
                    state: AIR
                })
        );
    }

    #[test]
    fn downward_precedence_and_floor_support_control_side_flow() {
        let source = BlockPosition([5, 2, 5]);
        let below = BlockPosition([5, 1, 5]);
        let side = BlockPosition([6, 2, 5]);
        let mut world = World::<DenseSection>::new([source.split().0]);
        world
            .apply(&[BlockEdit {
                position: source,
                state: SPRING,
            }])
            .unwrap();
        assert_eq!(
            supply(
                &world,
                below,
                FluidKind::Water,
                sample_offers(&world, below),
                &mut BTreeMap::new()
            ),
            Some(FluidKind::FULL)
        );
        assert_eq!(
            supply(
                &world,
                side,
                FluidKind::Water,
                sample_offers(&world, side),
                &mut BTreeMap::new()
            ),
            Some(0)
        );

        world
            .apply(&[BlockEdit {
                position: below,
                state: STONE,
            }])
            .unwrap();
        assert_eq!(
            supply(
                &world,
                side,
                FluidKind::Water,
                sample_offers(&world, side),
                &mut BTreeMap::new()
            ),
            Some(FluidKind::FULL - 1)
        );
    }

    #[test]
    fn two_neighboring_sources_renew_supported_water_but_never_lava() {
        let target = BlockPosition([15, 2, 6]);
        let left = target.checked_offset(HORIZONTAL[0]).unwrap();
        let right = target.checked_offset(HORIZONTAL[3]).unwrap();
        let below = target.checked_offset(DOWN).unwrap();
        let mut world = World::new([target.split().0, right.split().0]);
        let renews = |world: &World<DenseSection>| {
            matches!(
                resolve(
                    world,
                    target,
                    AIR,
                    false,
                    sample_offers(world, target),
                    &mut BTreeMap::new(),
                ),
                Some(Change::Flow(FluidKind::Water, SPRING))
            )
        };
        world
            .apply(&[
                BlockEdit {
                    position: left,
                    state: SPRING,
                },
                BlockEdit {
                    position: right,
                    state: SPRING,
                },
            ])
            .unwrap();
        assert!(!renews(&world));
        for support in [STONE, SPRING] {
            world
                .apply(&[BlockEdit {
                    position: below,
                    state: support,
                }])
                .unwrap();
            assert!(renews(&world));
        }
        world
            .apply(&[
                BlockEdit {
                    position: left,
                    state: LAVA_SOURCE,
                },
                BlockEdit {
                    position: right,
                    state: LAVA_SOURCE,
                },
                BlockEdit {
                    position: below,
                    state: STONE,
                },
            ])
            .unwrap();
        assert!(!matches!(
            resolve(
                &world,
                target,
                AIR,
                true,
                sample_offers(&world, target),
                &mut BTreeMap::new()
            ),
            Some(Change::Flow(FluidKind::Lava, LAVA_SOURCE))
        ));
    }

    #[test]
    fn removing_one_source_updates_its_face_and_keeps_the_other_offer() {
        let left = BlockPosition([5, 2, 6]);
        let right = BlockPosition([7, 2, 6]);
        let target = BlockPosition([6, 2, 6]);
        let mut world = World::<DenseSection>::new([target.split().0]);
        let mut edits: Vec<_> = (0..16)
            .flat_map(|x| {
                (0..16).map(move |z| BlockEdit {
                    position: BlockPosition([x, 1, z]),
                    state: STONE,
                })
            })
            .collect();
        edits.extend([
            BlockEdit {
                position: left,
                state: SPRING,
            },
            BlockEdit {
                position: right,
                state: FluidKind::Water.flow_state(4),
            },
        ]);
        world.apply(&edits).unwrap();
        let mut fluid = FluidTicks::default();
        let original = fluid.offers_at(&world, target);
        assert_eq!(
            supply(
                &world,
                target,
                FluidKind::Water,
                original,
                &mut BTreeMap::new()
            ),
            Some(7)
        );

        world
            .apply(&[BlockEdit {
                position: left,
                state: AIR,
            }])
            .unwrap();
        fluid.notice(left, &world);
        let remaining = fluid.offers_at(&world, target);
        assert_eq!(remaining[1].unwrap().strength, 0);
        assert_eq!(remaining[4].unwrap().strength, 4);
        assert_eq!(
            supply(
                &world,
                target,
                FluidKind::Water,
                remaining,
                &mut BTreeMap::new()
            ),
            Some(3)
        );
    }

    #[test]
    fn opening_a_distant_drop_changes_direction_without_changing_input_offers() {
        let origin = BlockPosition([6, 2, 6]);
        let west = BlockPosition([5, 2, 6]);
        let east = BlockPosition([7, 2, 6]);
        let gate = BlockPosition([9, 1, 6]);
        let mut world = World::<DenseSection>::new([origin.split().0]);
        let mut edits: Vec<_> = (1..=13)
            .flat_map(|x| {
                (1..=13).map(move |z| BlockEdit {
                    position: BlockPosition([x, 1, z]),
                    state: STONE,
                })
            })
            .collect();
        edits.push(BlockEdit {
            position: origin,
            state: SPRING,
        });
        world.apply(&edits).unwrap();
        let mut fluid = FluidTicks::default();
        let before = fluid.offers_at(&world, west);
        assert_eq!(
            supply(&world, west, FluidKind::Water, before, &mut BTreeMap::new()),
            Some(7)
        );

        world
            .apply(&[BlockEdit {
                position: gate,
                state: AIR,
            }])
            .unwrap();
        fluid.notice(gate, &world);
        fluid.outlet_topology_changed(gate, &world);
        assert!(fluid.queued.contains(&west));
        assert!(fluid.queued.contains(&east));
        let mut outlets = BTreeMap::new();
        let after = fluid.offers_at(&world, west);
        assert_eq!(before, after);
        assert_eq!(
            supply(&world, west, FluidKind::Water, after, &mut outlets),
            Some(0)
        );
        assert_eq!(
            supply(
                &world,
                east,
                FluidKind::Water,
                fluid.offers_at(&world, east),
                &mut outlets
            ),
            Some(7)
        );
    }

    #[test]
    fn water_waits_five_ticks_and_prefers_the_closest_drop() {
        let source = BlockPosition([6, 2, 6]);
        let east = BlockPosition([7, 2, 6]);
        let drop = BlockPosition([8, 1, 6]);
        let mut world = World::<DenseSection>::new([source.split().0]);
        let mut floor: Vec<_> = (2..=11)
            .flat_map(|x| (2..=11).map(move |z| BlockPosition([x, 1, z])))
            .filter(|&position| position != drop)
            .map(|position| BlockEdit {
                position,
                state: STONE,
            })
            .collect();
        floor.push(BlockEdit {
            position: source,
            state: SPRING,
        });
        world.apply(&floor).unwrap();
        let mut fluid = FluidTicks::default();
        fluid.notice(source, &world);
        for tick in 1..WATER_DELAY {
            assert!(fluid.updates(&world, tick, |_| false).0.is_empty());
        }
        let (edits, _) = fluid.updates(&world, WATER_DELAY, |_| false);
        assert_eq!(
            edits,
            [BlockEdit {
                position: east,
                state: SHALLOW_FLOW_MAX
            }]
        );
        world.apply(&edits).unwrap();
        fluid.notice(east, &world);
        for tick in WATER_DELAY + 1..=3 * (WATER_DELAY + 1) {
            let (edits, _) = fluid.updates(&world, tick, |_| false);
            world.apply(&edits).unwrap();
            for edit in edits {
                fluid.notice(edit.position, &world);
            }
        }
        assert_eq!(
            world.block(drop),
            Some(FluidKind::Water.flow_state(FluidKind::FULL))
        );
        assert_eq!(world.block(BlockPosition([5, 2, 6])), Some(AIR));
    }

    #[test]
    fn a_pending_edge_retries_when_neighbor_data_arrives() {
        let source = BlockPosition([-1, 1, 4]);
        let support = BlockPosition([-1, 0, 4]);
        let target = BlockPosition([0, 1, 4]);
        let bounds =
            WorldBounds::new(BlockPosition([-16, 0, 0]), BlockPosition([15, 15, 15])).unwrap();
        let mut world = World::with_bounds(bounds, [source.split().0]).unwrap();
        world
            .apply(&[
                BlockEdit {
                    position: source,
                    state: SPRING,
                },
                BlockEdit {
                    position: support,
                    state: STONE,
                },
            ])
            .unwrap();
        let mut fluid = FluidTicks::default();
        fluid.notice(source, &world);
        assert!(
            !fluid
                .updates(&world, 0, |_| false)
                .0
                .iter()
                .any(|edit| edit.position == target)
        );
        assert!(fluid.waiting.contains(&target));
        assert!(world.insert_section(target.split().0, DenseSection::default()));
        fluid.sections_loaded(&[target.split().0]);
        assert!(fluid.updates(&world, 1, |_| false).0.is_empty());
        assert!(
            fluid
                .updates(&world, WATER_DELAY, |_| false)
                .0
                .contains(&BlockEdit {
                    position: target,
                    state: SHALLOW_FLOW_MAX
                })
        );
    }
}
