use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::BlockPosition;

pub const WATER_CAPACITY: u8 = 128;
pub const MIN_FLOWING_WATER: u8 = WATER_CAPACITY / 16;
pub const MAX_WATER_FEED: u8 = 8;
pub const WATER_UNITS_PER_DOSE: u8 = WATER_CAPACITY / MAX_WATER_FEED;
// Leave time for two ordinary water propagation intervals before discarding a thin layer.
const THIN_SETTLE_TICKS: u64 = 10;
const DOWN: [i32; 3] = [0, -1, 0];
const SIDES: [[i32; 3]; 4] = [[-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1]];

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FiniteWaterSnapshot {
    #[serde(default = "legacy_water_capacity")]
    pub units_per_cell: u8,
    pub volumes: Vec<(BlockPosition, u8)>,
    pub feeds: Vec<(BlockPosition, u8)>,
    pub outlets: Vec<BlockPosition>,
    pub supplied: u64,
    pub collected: u64,
    #[serde(default)]
    pub thin_cutoff: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thin_until: Vec<(BlockPosition, u64)>,
}

fn legacy_water_capacity() -> u8 {
    MAX_WATER_FEED
}

impl Default for FiniteWaterSnapshot {
    fn default() -> Self {
        Self {
            units_per_cell: WATER_CAPACITY,
            volumes: Vec::new(),
            feeds: Vec::new(),
            outlets: Vec::new(),
            supplied: 0,
            collected: 0,
            thin_cutoff: 0,
            thin_until: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct WaterBalance {
    pub units_per_cell: u8,
    pub supplied: u64,
    pub collected: u64,
    pub thin_cutoff: u64,
    pub stored: u64,
    pub wet_cells: usize,
}

#[derive(Default)]
struct Transfer {
    incoming: u8,
    outgoing: u8,
}

#[derive(Debug)]
pub struct FiniteWater {
    volumes: BTreeMap<BlockPosition, u8>,
    feeds: BTreeMap<BlockPosition, u8>,
    outlets: BTreeSet<BlockPosition>,
    supplied: u64,
    collected: u64,
    thin_cutoff: u64,
    outlet_distance: Option<BTreeMap<BlockPosition, usize>>,
    open_floor: BTreeMap<BlockPosition, bool>,
    thin_until: BTreeMap<BlockPosition, u64>,
    next_cutoff: Option<u64>,
    active: bool,
}

impl FiniteWater {
    pub(crate) fn restore(
        snapshot: FiniteWaterSnapshot,
        open: impl Fn(BlockPosition) -> bool,
    ) -> Result<Self, &'static str> {
        let scale = match snapshot.units_per_cell {
            WATER_CAPACITY => 1,
            MAX_WATER_FEED => WATER_UNITS_PER_DOSE,
            _ => return Err("unsupported finite water precision"),
        };
        let unpack = |entries: Vec<(BlockPosition, u8)>| {
            let mut map = BTreeMap::new();
            for (position, units) in entries {
                if !(1..=snapshot.units_per_cell).contains(&units)
                    || !open(position)
                    || map.insert(position, units * scale).is_some()
                {
                    return Err("invalid finite water cell or rate");
                }
            }
            Ok(map)
        };
        let volumes = unpack(snapshot.volumes)?;
        let feeds = unpack(snapshot.feeds)?;
        let mut outlets = BTreeSet::new();
        for outlet in snapshot.outlets {
            if !open(outlet) || feeds.contains_key(&outlet) || !outlets.insert(outlet) {
                return Err("invalid finite water outlet");
            }
        }
        let scale_total = |total: u64| {
            total
                .checked_mul(u64::from(scale))
                .ok_or("finite water total overflows upgraded precision")
        };
        let supplied = scale_total(snapshot.supplied)?;
        let collected = scale_total(snapshot.collected)?;
        let thin_cutoff = scale_total(snapshot.thin_cutoff)?;
        if supplied
            .checked_sub(collected)
            .and_then(|remaining| remaining.checked_sub(thin_cutoff))
            != Some(volumes.values().map(|&units| u64::from(units)).sum())
        {
            return Err("finite water balance disagrees with the stored volume");
        }
        let mut thin_until = BTreeMap::new();
        for (position, deadline) in snapshot.thin_until {
            if !volumes
                .get(&position)
                .is_some_and(|units| (1..MIN_FLOWING_WATER).contains(units))
                || thin_until.insert(position, deadline).is_some()
            {
                return Err("invalid finite water cutoff candidate");
            }
        }
        let next_cutoff = thin_until.values().copied().min();
        Ok(Self {
            volumes,
            feeds,
            outlets,
            supplied,
            collected,
            thin_cutoff,
            outlet_distance: None,
            open_floor: BTreeMap::new(),
            thin_until,
            next_cutoff,
            active: true,
        })
    }

    pub(crate) fn snapshot(&self) -> FiniteWaterSnapshot {
        FiniteWaterSnapshot {
            units_per_cell: WATER_CAPACITY,
            volumes: self.volumes.iter().map(|(&p, &units)| (p, units)).collect(),
            feeds: self.feeds.iter().map(|(&p, &rate)| (p, rate)).collect(),
            outlets: self.outlets.iter().copied().collect(),
            supplied: self.supplied,
            collected: self.collected,
            thin_cutoff: self.thin_cutoff,
            thin_until: self
                .thin_until
                .iter()
                .map(|(&position, &deadline)| (position, deadline))
                .collect(),
        }
    }

    pub fn units(&self, position: BlockPosition) -> u8 {
        self.volumes.get(&position).copied().unwrap_or(0)
    }

    pub fn cells_in_x(&self, min: i32, max: i32) -> impl Iterator<Item = (BlockPosition, u8)> + '_ {
        self.volumes
            .range(
                BlockPosition([min, i32::MIN, i32::MIN])..=BlockPosition([max, i32::MAX, i32::MAX]),
            )
            .map(|(&position, &units)| (position, units))
    }

    pub fn balance(&self) -> WaterBalance {
        WaterBalance {
            units_per_cell: WATER_CAPACITY,
            supplied: self.supplied,
            collected: self.collected,
            thin_cutoff: self.thin_cutoff,
            stored: self.supplied - self.collected - self.thin_cutoff,
            wet_cells: self.volumes.len(),
        }
    }

    pub(crate) fn uses_cell(&self, position: BlockPosition) -> bool {
        self.volumes.contains_key(&position)
            || self.feeds.contains_key(&position)
            || self.outlets.contains(&position)
    }

    pub(crate) fn set_feed(
        &mut self,
        position: BlockPosition,
        rate: u8,
    ) -> Result<(), &'static str> {
        if rate > MAX_WATER_FEED || (rate > 0 && self.outlets.contains(&position)) {
            return Err("Water feed must be 0 to 8 and outside an open outlet");
        }
        if rate == 0 {
            self.feeds.remove(&position);
        } else {
            self.feeds.insert(position, rate * WATER_UNITS_PER_DOSE);
        }
        self.active = true;
        Ok(())
    }

    pub(crate) fn set_outlet(
        &mut self,
        position: BlockPosition,
        open: bool,
    ) -> Result<(), &'static str> {
        if open && self.feeds.contains_key(&position) {
            return Err("Stop the feed before opening an outlet at that cell");
        }
        let changed = if open {
            self.outlets.insert(position)
        } else {
            self.outlets.remove(&position)
        };
        if changed {
            self.terrain_changed();
        }
        Ok(())
    }

    pub(crate) fn terrain_changed(&mut self) {
        self.outlet_distance = None;
        self.open_floor.clear();
        self.active = true;
    }

    pub(crate) fn step(
        &mut self,
        tick: u64,
        open: impl Fn(BlockPosition) -> bool,
        outside: impl Fn(BlockPosition) -> bool,
    ) -> (Vec<BlockPosition>, Vec<BlockPosition>) {
        let cutoff_due = self.next_cutoff.is_some_and(|deadline| tick >= deadline);
        if !self.active && !cutoff_due {
            return (Vec::new(), Vec::new());
        }
        let distance = self
            .outlet_distance
            .get_or_insert_with(|| outlet_distances(&self.outlets, &open));
        let mut previous_presence = BTreeMap::new();
        let mut transfers = BTreeMap::<BlockPosition, Transfer>::new();
        let mut collected = 0;
        if self.active {
            for (&position, &rate) in &self.feeds {
                let units = self.volumes.get(&position).copied().unwrap_or(0);
                let accepted = (WATER_CAPACITY - units)
                    .min(rate)
                    .min((u64::MAX - self.supplied).min(u64::from(WATER_CAPACITY)) as u8);
                if accepted > 0 {
                    self.volumes.insert(position, units + accepted);
                    self.supplied += u64::from(accepted);
                    previous_presence.insert(position, units >= MIN_FLOWING_WATER);
                }
            }

            // Reserve gravity transfers from the same starting volumes before any lateral transfer.
            for (&from, &units) in &self.volumes {
                if self.outlets.contains(&from) {
                    transfers.entry(from).or_default().outgoing = units;
                    collected += u64::from(units);
                } else if let Some(to) = from.checked_offset(DOWN)
                    && open(to)
                {
                    let outlet = self.outlets.contains(&to);
                    let room = if outlet {
                        WATER_CAPACITY
                    } else {
                        WATER_CAPACITY - self.volumes.get(&to).copied().unwrap_or(0)
                    };
                    reserve(
                        &mut transfers,
                        from,
                        to,
                        units.min(room),
                        outlet,
                        &mut collected,
                    );
                }
            }
            for (&from, &units) in &self.volumes {
                let (outgoing, incoming) = transfers
                    .get(&from)
                    .map_or((0, 0), |entry| (entry.outgoing, entry.incoming));
                let mut available = units - outgoing;
                for offset in SIDES {
                    if available == 0 {
                        break;
                    }
                    let Some(to) = from.checked_offset(offset).filter(|&to| open(to)) else {
                        continue;
                    };
                    let outlet = self.outlets.contains(&to);
                    let target = if outlet {
                        0
                    } else {
                        let units = self.volumes.get(&to).copied().unwrap_or(0);
                        transfers
                            .get(&to)
                            .map_or(units, |entry| units - entry.outgoing + entry.incoming)
                    };
                    // Compare staged levels, but only send water that started the tick here.
                    let difference = (available + incoming).saturating_sub(target);
                    // The last part of a shallow gradient can still flow toward an outlet.
                    let amount = if difference == 1
                        && distance
                            .get(&from)
                            .zip(distance.get(&to))
                            .is_some_and(|(a, b)| b < a)
                    {
                        1
                    } else {
                        difference / 2
                    }
                    .min(available);
                    reserve(&mut transfers, from, to, amount, outlet, &mut collected);
                    available -= amount;
                }
            }
        }

        for (position, transfer) in transfers {
            let old = self.volumes.get(&position).copied().unwrap_or(0);
            let new = old - transfer.outgoing + transfer.incoming;
            // Register a short confirmation window after merging all incoming transfers.
            if (1..MIN_FLOWING_WATER).contains(&new)
                && thin_can_exit(&mut self.open_floor, distance, position, &open, &outside)
            {
                self.thin_until
                    .entry(position)
                    .or_insert(tick.saturating_add(THIN_SETTLE_TICKS));
            }
            if new == old {
                continue;
            }
            if new == 0 {
                self.volumes.remove(&position);
            } else {
                self.volumes.insert(position, new);
            }
            previous_presence
                .entry(position)
                .or_insert(old >= MIN_FLOWING_WATER);
        }
        self.collected += collected;
        self.thin_until.retain(|&position, &mut deadline| {
            let units = self.volumes.get(&position).copied().unwrap_or(0);
            if !(1..MIN_FLOWING_WATER).contains(&units) {
                return false;
            }
            if tick < deadline {
                return true;
            }
            if thin_can_exit(&mut self.open_floor, distance, position, &open, &outside) {
                self.volumes.remove(&position);
                self.thin_cutoff += u64::from(units);
                previous_presence.entry(position).or_insert(false);
            }
            false
        });
        self.next_cutoff = self.thin_until.values().copied().min();
        self.active = !previous_presence.is_empty();
        debug_assert!(self.volumes.values().all(|&units| units <= WATER_CAPACITY));
        debug_assert_eq!(
            self.balance().stored,
            self.volumes.values().map(|&units| u64::from(units)).sum()
        );
        let presence_changed = previous_presence
            .iter()
            .filter_map(|(&position, &before)| {
                (before != (self.units(position) >= MIN_FLOWING_WATER)).then_some(position)
            })
            .collect();
        (previous_presence.into_keys().collect(), presence_changed)
    }
}

fn thin_can_exit(
    open_floor: &mut BTreeMap<BlockPosition, bool>,
    distance: &BTreeMap<BlockPosition, usize>,
    position: BlockPosition,
    open: impl Fn(BlockPosition) -> bool,
    outside: impl Fn(BlockPosition) -> bool,
) -> bool {
    // A drain path can also pass through a falling column. Only trim supported layers.
    position
        .checked_offset(DOWN)
        .is_some_and(|below| !open(below) && !outside(below))
        && (distance.contains_key(&position) || open_floor_at(open_floor, position, open, outside))
}

fn open_floor_at(
    cache: &mut BTreeMap<BlockPosition, bool>,
    position: BlockPosition,
    open: impl Fn(BlockPosition) -> bool,
    outside: impl Fn(BlockPosition) -> bool,
) -> bool {
    if let Some(&exposed) = cache.get(&position) {
        return exposed;
    }
    let mut visited = BTreeSet::from([position]);
    let mut pending = VecDeque::from([position]);
    let mut exposed = false;
    'floor: while let Some(at) = pending.pop_front() {
        for offset in SIDES {
            let Some(next) = at.checked_offset(offset) else {
                continue;
            };
            if outside(next) {
                exposed = true;
                break 'floor;
            }
            if let Some(&known) = cache.get(&next) {
                exposed = known;
                break 'floor;
            }
            if open(next) && visited.insert(next) {
                pending.push_back(next);
            }
        }
    }
    cache.extend(visited.into_iter().map(|at| (at, exposed)));
    exposed
}

fn reserve(
    transfers: &mut BTreeMap<BlockPosition, Transfer>,
    from: BlockPosition,
    to: BlockPosition,
    amount: u8,
    outlet: bool,
    collected: &mut u64,
) {
    if amount == 0 {
        return;
    }
    transfers.entry(from).or_default().outgoing += amount;
    if outlet {
        *collected += u64::from(amount);
    } else {
        transfers.entry(to).or_default().incoming += amount;
    }
}

fn outlet_distances(
    outlets: &BTreeSet<BlockPosition>,
    open: impl Fn(BlockPosition) -> bool,
) -> BTreeMap<BlockPosition, usize> {
    let mut distance: BTreeMap<_, _> = outlets.iter().map(|&position| (position, 0)).collect();
    let mut queue: VecDeque<_> = outlets.iter().copied().collect();
    while let Some(position) = queue.pop_front() {
        let next_distance = distance[&position] + 1;
        // Traverse the reverse of the horizontal and downward paths water can use.
        for offset in SIDES.into_iter().chain([[0, 1, 0]]) {
            if let Some(next) = position.checked_offset(offset)
                && open(next)
                && let std::collections::btree_map::Entry::Vacant(entry) = distance.entry(next)
            {
                entry.insert(next_distance);
                queue.push_back(next);
            }
        }
    }
    distance
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_water_falls_at_most_one_cell_per_tick_and_stays_on_a_closed_floor() {
        let top = BlockPosition([0, 14, 0]);
        let floor = BlockPosition([0, 1, 0]);
        let open = |at: BlockPosition| {
            let [x, y, z] = at.0;
            x == 0 && z == 0 && (1..=top.0[1]).contains(&y)
        };
        let units = MIN_FLOWING_WATER / 2;
        let total = u64::from(units);
        let mut water = FiniteWater::restore(
            FiniteWaterSnapshot {
                volumes: vec![(top, units)],
                supplied: total,
                ..FiniteWaterSnapshot::default()
            },
            open,
        )
        .unwrap();

        for y in (floor.0[1]..top.0[1]).rev() {
            water.step((top.0[1] - y) as u64, open, |_| false);
            assert_eq!(
                water.snapshot().volumes,
                [(BlockPosition([0, y, 0]), units)]
            );
            assert_eq!(water.balance().stored, total);
        }
        for tick in 14..=40 {
            water.step(tick, open, |_| false);
        }
        assert_eq!(water.units(floor), units);
        assert_eq!(water.balance().thin_cutoff, 0);
    }

    #[test]
    fn a_thin_stream_reaches_a_downstream_outlet_without_cutoff_in_the_shaft() {
        let source = BlockPosition([0, 14, 0]);
        let outlet = BlockPosition([0, 0, 0]);
        let open = |at: BlockPosition| {
            let [x, y, z] = at.0;
            x == 0 && z == 0 && (0..=source.0[1]).contains(&y)
        };
        let units = MIN_FLOWING_WATER / 2;
        let mut water = FiniteWater::restore(
            FiniteWaterSnapshot {
                volumes: (1..=source.0[1])
                    .map(|y| (BlockPosition([0, y, 0]), units))
                    .collect(),
                outlets: vec![outlet],
                supplied: u64::from(units) * source.0[1] as u64,
                ..FiniteWaterSnapshot::default()
            },
            open,
        )
        .unwrap();
        for tick in 1..=source.0[1] as u64 {
            water.step(tick, open, |_| false);
            assert_eq!(water.balance().collected, tick * u64::from(units));
            assert_eq!(water.balance().thin_cutoff, 0);
        }
        assert_eq!(water.balance().stored, 0);
    }

    #[test]
    fn simultaneous_inlets_share_capacity_without_losing_water() {
        let center = BlockPosition([0, 1, 0]);
        let feeds: Vec<_> = SIDES
            .into_iter()
            .map(|offset| (center.checked_offset(offset).unwrap(), WATER_CAPACITY))
            .collect();
        let open = |position| position == center || feeds.iter().any(|&(at, _)| at == position);
        let mut water = FiniteWater::restore(
            FiniteWaterSnapshot {
                feeds: feeds.clone(),
                ..FiniteWaterSnapshot::default()
            },
            open,
        )
        .unwrap();
        water.step(0, open, |_| false);
        assert_eq!(water.units(center), 120);
        let total = u64::from(WATER_CAPACITY) * 4;
        assert_eq!(water.balance().supplied, total);
        assert_eq!(water.balance().stored, total);
        for &(at, _) in &feeds {
            water.set_feed(at, 0).unwrap();
        }
        for tick in 1..=50 {
            water.step(tick, open, |_| false);
            assert_eq!(water.balance().stored, total);
            assert_eq!(
                water
                    .volumes
                    .values()
                    .map(|&value| u64::from(value))
                    .sum::<u64>(),
                total
            );
            assert!(water.volumes.values().all(|&value| value <= WATER_CAPACITY));
        }
    }

    #[test]
    fn a_closed_sixteenth_layer_stays_and_opening_a_drain_clears_it() {
        let drop = BlockPosition([0, 0, 0]);
        let sealed = |position: BlockPosition| {
            let [x, y, z] = position.0;
            y == 1 && z == 0 && (0..16).contains(&x)
        };
        let open = |position: BlockPosition| position == drop || sealed(position);
        let total = u64::from(WATER_CAPACITY);
        let mut water = FiniteWater::restore(
            FiniteWaterSnapshot {
                volumes: (0..16)
                    .map(|x| (BlockPosition([x, 1, 0]), MIN_FLOWING_WATER))
                    .collect(),
                supplied: total,
                ..FiniteWaterSnapshot::default()
            },
            sealed,
        )
        .unwrap();
        assert!(water.step(0, sealed, |_| false).0.is_empty());
        assert_eq!(water.balance().stored, total);
        assert_eq!(water.balance().thin_cutoff, 0);
        assert!(
            water
                .step(1, |_| panic!("static water must stay asleep"), |_| false)
                .0
                .is_empty()
        );
        water.set_outlet(drop, true).unwrap();
        let mut ticks = 2;
        while water.balance().stored != 0 && ticks < 192 {
            water.step(ticks, open, |_| false);
            ticks += 1;
        }
        let balance = water.balance();
        assert_eq!(balance.stored, 0);
        assert!(balance.collected > 0);
        assert!(balance.thin_cutoff > 0);
        assert_eq!(balance.collected + balance.thin_cutoff, total);
    }

    #[test]
    fn two_thirty_seconds_form_one_live_sixteenth_before_cutoff() {
        let left = BlockPosition([0, 1, 0]);
        let middle = BlockPosition([1, 1, 0]);
        let right = BlockPosition([2, 1, 0]);
        let open = |position| [left, middle, right].contains(&position);
        let half = MIN_FLOWING_WATER / 2;
        let mut water = FiniteWater::restore(
            FiniteWaterSnapshot {
                volumes: vec![(left, MIN_FLOWING_WATER), (right, MIN_FLOWING_WATER + half)],
                supplied: u64::from(2 * MIN_FLOWING_WATER + half),
                ..FiniteWaterSnapshot::default()
            },
            open,
        )
        .unwrap();
        let (_, wetness) = water.step(0, open, |at| at.0[1] == 1 && at.0[2] != 0);
        assert_eq!(water.units(middle), MIN_FLOWING_WATER);
        assert_eq!(water.units(right), MIN_FLOWING_WATER);
        assert_eq!(water.balance().thin_cutoff, 0);
        assert!(wetness.contains(&middle));
    }

    #[test]
    fn subthreshold_flow_leaves_no_active_cell_or_transient_wetness() {
        let from = BlockPosition([0, 1, 0]);
        let to = BlockPosition([1, 1, 0]);
        let open = |position| position == from || position == to;
        let outside = |at: BlockPosition| at.0[1] == 1 && at.0[2] != 0;
        let mut water = FiniteWater::restore(
            FiniteWaterSnapshot {
                volumes: vec![(from, MIN_FLOWING_WATER)],
                supplied: u64::from(MIN_FLOWING_WATER),
                ..FiniteWaterSnapshot::default()
            },
            open,
        )
        .unwrap();
        let (_, wetness) = water.step(0, open, outside);
        assert_eq!(wetness, [from]);
        assert_eq!(water.units(to), MIN_FLOWING_WATER / 2);
        assert_eq!(water.balance().thin_cutoff, 0);
        let mut reopened = FiniteWater::restore(water.snapshot(), open).unwrap();
        for tick in 1..=THIN_SETTLE_TICKS {
            water.step(tick, open, outside);
            reopened.step(tick, open, outside);
            assert_eq!(water.snapshot(), reopened.snapshot());
            if tick < THIN_SETTLE_TICKS {
                assert_eq!(water.units(to), MIN_FLOWING_WATER / 2);
            }
        }
        assert_eq!(water.balance().wet_cells, 0);
        assert_eq!(water.balance().thin_cutoff, u64::from(MIN_FLOWING_WATER));
        assert!(
            water
                .step(THIN_SETTLE_TICKS + 1, open, outside)
                .0
                .is_empty()
        );
        assert!(
            water
                .step(
                    THIN_SETTLE_TICKS + 2,
                    |_| panic!("a discarded flow must not stay active"),
                    outside
                )
                .0
                .is_empty()
        );
    }

    #[test]
    fn a_later_feed_reaches_the_threshold_before_confirmation() {
        let from = BlockPosition([0, 1, 0]);
        let to = BlockPosition([1, 1, 0]);
        let open = |position| position == from || position == to;
        let outside = |at: BlockPosition| at.0[1] == 1 && at.0[2] != 0;
        let mut water = FiniteWater::restore(
            FiniteWaterSnapshot {
                volumes: vec![(from, MIN_FLOWING_WATER)],
                supplied: u64::from(MIN_FLOWING_WATER),
                ..FiniteWaterSnapshot::default()
            },
            open,
        )
        .unwrap();
        water.step(0, open, outside);
        for tick in 1..5 {
            water.step(tick, open, outside);
        }
        water.set_feed(to, 1).unwrap();
        let (_, wetness) = water.step(5, open, outside);
        water.set_feed(to, 0).unwrap();
        assert!(wetness.contains(&to));
        assert!(water.units(to) >= MIN_FLOWING_WATER);
        for tick in 6..=THIN_SETTLE_TICKS {
            water.step(tick, open, outside);
        }
        assert_eq!(water.balance().thin_cutoff, 0);
        assert_eq!(
            water.balance().stored,
            u64::from(MIN_FLOWING_WATER + WATER_UNITS_PER_DOSE)
        );
    }
}
