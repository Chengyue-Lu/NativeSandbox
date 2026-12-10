use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::Instant,
};

use serde::{Deserialize, Serialize};

use crate::{BlockPosition, content::FluidKind};

pub const WATER_CAPACITY: u8 = 128;
pub const MIN_FLOWING_WATER: u8 = WATER_CAPACITY / 16;
pub const MAX_WATER_FEED: u8 = 8;
pub const WATER_UNITS_PER_DOSE: u8 = WATER_CAPACITY / MAX_WATER_FEED;
// Leave time for two ordinary water propagation intervals before discarding a thin layer.
const THIN_SETTLE_TICKS: u64 = 10;
const LAVA_INTERVAL: u64 = 6;
const LAVA_SIDE_LIMIT: u8 = WATER_CAPACITY / 4;
pub const MIN_COOLING_LAVA: u8 = WATER_CAPACITY / 2;
pub const MIN_COOLING_WATER: u8 = WATER_CAPACITY / 8;
const DOWN: [i32; 3] = [0, -1, 0];
const UP: [i32; 3] = [0, 1, 0];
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lava: Option<LavaSnapshot>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LavaSnapshot {
    pub volumes: Vec<(BlockPosition, u8)>,
    pub supplied: u64,
    pub collected: u64,
    pub cooled: u64,
    pub cooling_water: u64,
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
            lava: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct WaterBalance {
    pub units_per_cell: u8,
    pub supplied: u64,
    pub collected: u64,
    pub thin_cutoff: u64,
    pub cooling_water: u64,
    pub stored: u64,
    pub wet_cells: usize,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct LavaBalance {
    pub supplied: u64,
    pub collected: u64,
    pub cooled: u64,
    pub stored: u64,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct FiniteFluidProfile {
    pub contact_us: u64,
    pub outlet_us: u64,
    pub movement_us: u64,
    pub thin_us: u64,
    pub volume_visits: usize,
}

fn lap(clock: &mut Option<Instant>) -> u64 {
    clock.as_mut().map_or(0, |start| {
        std::mem::replace(start, Instant::now())
            .elapsed()
            .as_micros() as u64
    })
}

#[derive(Clone, Copy, Debug)]
struct Liquid {
    kind: FluidKind,
    units: u8,
}

#[derive(Default)]
struct Transfer {
    incoming: Option<Liquid>,
    outgoing: u8,
}

impl Transfer {
    fn arrivals(&self) -> u8 {
        self.incoming.map_or(0, |liquid| liquid.units)
    }
}

#[derive(Default)]
pub(crate) struct FiniteStep {
    pub changed: BTreeMap<BlockPosition, FluidKind>,
    pub wetness_changed: Vec<BlockPosition>,
    pub rocks: BTreeSet<BlockPosition>,
    pub profile: FiniteFluidProfile,
}

#[derive(Debug)]
pub struct FiniteWater {
    volumes: BTreeMap<BlockPosition, Liquid>,
    feeds: BTreeMap<BlockPosition, u8>,
    outlets: BTreeSet<BlockPosition>,
    supplied: u64,
    collected: u64,
    thin_cutoff: u64,
    cooling_water: u64,
    lava_supplied: u64,
    lava_collected: u64,
    lava_cooled: u64,
    outlet_distance: Option<BTreeMap<BlockPosition, usize>>,
    water_outlet_distance: Option<BTreeMap<BlockPosition, usize>>,
    open_floor: BTreeMap<BlockPosition, bool>,
    thin_until: BTreeMap<BlockPosition, u64>,
    next_cutoff: Option<u64>,
    active: bool,
    lava_active: bool,
    profiling: bool,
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
        let water = unpack(snapshot.volumes)?;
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
        let mut volumes: BTreeMap<_, _> = water
            .into_iter()
            .map(|(at, units)| {
                (
                    at,
                    Liquid {
                        kind: FluidKind::Water,
                        units,
                    },
                )
            })
            .collect();
        let (mut lava_supplied, mut lava_collected, mut lava_cooled, mut cooling_water) =
            (0, 0, 0, 0);
        if let Some(lava) = snapshot.lava {
            if scale != 1 {
                return Err("finite lava requires 128-unit precision");
            }
            if lava.supplied == 0 || (lava.cooled == 0) != (lava.cooling_water == 0) {
                return Err("invalid finite lava ledger");
            }
            let cells = unpack(lava.volumes)?;
            if lava
                .supplied
                .checked_sub(lava.collected)
                .and_then(|remaining| remaining.checked_sub(lava.cooled))
                != Some(cells.values().map(|&units| u64::from(units)).sum())
            {
                return Err("finite lava balance disagrees with the stored volume");
            }
            for (at, units) in cells {
                if feeds.contains_key(&at)
                    || volumes
                        .insert(
                            at,
                            Liquid {
                                kind: FluidKind::Lava,
                                units,
                            },
                        )
                        .is_some()
                {
                    return Err("finite lava overlaps water or a water feed");
                }
            }
            (lava_supplied, lava_collected, lava_cooled, cooling_water) = (
                lava.supplied,
                lava.collected,
                lava.cooled,
                lava.cooling_water,
            );
        }
        if supplied
            .checked_sub(collected)
            .and_then(|remaining| remaining.checked_sub(thin_cutoff))
            .and_then(|remaining| remaining.checked_sub(cooling_water))
            != Some(
                volumes
                    .values()
                    .filter(|liquid| liquid.kind == FluidKind::Water)
                    .map(|liquid| u64::from(liquid.units))
                    .sum(),
            )
        {
            return Err("finite water balance disagrees with the stored volume");
        }
        let mut thin_until = BTreeMap::new();
        for (position, deadline) in snapshot.thin_until {
            if !volumes.get(&position).is_some_and(|liquid| {
                liquid.kind == FluidKind::Water && (1..MIN_FLOWING_WATER).contains(&liquid.units)
            }) || thin_until.insert(position, deadline).is_some()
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
            cooling_water,
            lava_supplied,
            lava_collected,
            lava_cooled,
            outlet_distance: None,
            water_outlet_distance: None,
            open_floor: BTreeMap::new(),
            thin_until,
            next_cutoff,
            active: true,
            lava_active: lava_supplied > lava_collected + lava_cooled,
            profiling: false,
        })
    }

    pub(crate) fn snapshot(&self) -> FiniteWaterSnapshot {
        FiniteWaterSnapshot {
            units_per_cell: WATER_CAPACITY,
            volumes: self.cells(FluidKind::Water).collect(),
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
            lava: (self.lava_supplied > 0).then(|| LavaSnapshot {
                volumes: self.cells(FluidKind::Lava).collect(),
                supplied: self.lava_supplied,
                collected: self.lava_collected,
                cooled: self.lava_cooled,
                cooling_water: self.cooling_water,
            }),
        }
    }

    pub fn units(&self, position: BlockPosition) -> u8 {
        water_units(&self.volumes, position)
    }

    pub fn liquid(&self, position: BlockPosition) -> Option<(FluidKind, u8)> {
        self.volumes
            .get(&position)
            .map(|cell| (cell.kind, cell.units))
    }

    fn cells(&self, kind: FluidKind) -> impl Iterator<Item = (BlockPosition, u8)> + '_ {
        self.volumes
            .iter()
            .filter(move |(_, cell)| cell.kind == kind)
            .map(|(&position, cell)| (position, cell.units))
    }

    pub fn cells_in_x(&self, min: i32, max: i32) -> impl Iterator<Item = (BlockPosition, u8)> + '_ {
        self.liquid_cells_in_x(min, max)
            .filter(|&(_, kind, _)| kind == FluidKind::Water)
            .map(|(position, _, units)| (position, units))
    }

    pub fn liquid_cells_in_x(
        &self,
        min: i32,
        max: i32,
    ) -> impl Iterator<Item = (BlockPosition, FluidKind, u8)> + '_ {
        self.volumes
            .range(
                BlockPosition([min, i32::MIN, i32::MIN])..=BlockPosition([max, i32::MAX, i32::MAX]),
            )
            .map(|(&position, cell)| (position, cell.kind, cell.units))
    }

    pub fn balance(&self) -> WaterBalance {
        WaterBalance {
            units_per_cell: WATER_CAPACITY,
            supplied: self.supplied,
            collected: self.collected,
            thin_cutoff: self.thin_cutoff,
            cooling_water: self.cooling_water,
            stored: self.supplied - self.collected - self.thin_cutoff - self.cooling_water,
            wet_cells: self.cells(FluidKind::Water).count(),
        }
    }

    pub fn lava_balance(&self) -> LavaBalance {
        LavaBalance {
            supplied: self.lava_supplied,
            collected: self.lava_collected,
            cooled: self.lava_cooled,
            stored: self.lava_supplied - self.lava_collected - self.lava_cooled,
        }
    }

    pub(crate) fn uses_cell(&self, position: BlockPosition) -> bool {
        self.volumes.contains_key(&position)
            || self.feeds.contains_key(&position)
            || self.outlets.contains(&position)
    }

    pub(crate) fn take_living_water(&mut self, at: BlockPosition) {
        let cell = self.volumes.get_mut(&at).expect("water dose was checked");
        debug_assert_eq!(cell.kind, FluidKind::Water);
        cell.units -= WATER_UNITS_PER_DOSE;
        if cell.units == 0 {
            self.volumes.remove(&at);
            self.thin_until.remove(&at);
        }
        self.collected += u64::from(WATER_UNITS_PER_DOSE);
        self.active = true;
    }

    pub(crate) fn set_feed(
        &mut self,
        position: BlockPosition,
        rate: u8,
    ) -> Result<(), &'static str> {
        if rate > MAX_WATER_FEED || (rate > 0 && self.outlets.contains(&position)) {
            return Err("Water feed must be 0 to 8 and outside an open outlet");
        }
        if rate > 0
            && self
                .liquid(position)
                .is_some_and(|(kind, _)| kind == FluidKind::Lava)
        {
            return Err("Water feed cannot overlap lava");
        }
        if rate == 0 {
            self.feeds.remove(&position);
        } else {
            self.feeds.insert(position, rate * WATER_UNITS_PER_DOSE);
        }
        self.active = true;
        Ok(())
    }

    pub(crate) fn pour_lava(
        &mut self,
        position: BlockPosition,
        units: u8,
    ) -> Result<(), &'static str> {
        let current = match self.liquid(position) {
            Some((FluidKind::Water, _)) => return Err("Pour lava into a separate cell"),
            Some((FluidKind::Lava, units)) => units,
            None => 0,
        };
        if units == 0 || units > WATER_CAPACITY - current || self.feeds.contains_key(&position) {
            return Err("Lava dose exceeds available capacity");
        }
        self.lava_supplied = self
            .lava_supplied
            .checked_add(u64::from(units))
            .ok_or("Lava supply overflow")?;
        self.volumes.insert(
            position,
            Liquid {
                kind: FluidKind::Lava,
                units: current + units,
            },
        );
        self.terrain_changed();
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
        self.water_outlet_distance = None;
        self.open_floor.clear();
        self.active = true;
        self.lava_active = true;
    }

    pub(crate) fn enable_profile(&mut self) {
        self.profiling = true;
    }

    pub(crate) fn step(
        &mut self,
        tick: u64,
        open: impl Fn(BlockPosition) -> bool,
        outside: impl Fn(BlockPosition) -> bool,
        occupied: impl Fn(BlockPosition) -> bool,
    ) -> FiniteStep {
        let lava_due = self.lava_active && tick.is_multiple_of(LAVA_INTERVAL);
        let cutoff_due = self.next_cutoff.is_some_and(|deadline| tick >= deadline);
        if !self.active && !lava_due && !cutoff_due {
            return FiniteStep::default();
        }
        let mut result = FiniteStep::default();
        let mut previous_presence = BTreeMap::new();
        if self.active {
            for (&position, &rate) in &self.feeds {
                let units = self.units(position);
                let accepted = (WATER_CAPACITY - units)
                    .min(rate)
                    .min((u64::MAX - self.supplied).min(u64::from(WATER_CAPACITY)) as u8);
                if accepted > 0 {
                    self.volumes.insert(
                        position,
                        Liquid {
                            kind: FluidKind::Water,
                            units: units + accepted,
                        },
                    );
                    self.supplied += u64::from(accepted);
                    previous_presence.insert(position, units >= MIN_FLOWING_WATER);
                    result.changed.insert(position, FluidKind::Water);
                }
            }
        }
        let mut clock = self.profiling.then(Instant::now);
        let check_contacts = (self.active || lava_due) && self.lava_balance().stored > 0;
        if self.profiling && check_contacts {
            result.profile.volume_visits += self.volumes.len();
        }
        let retry_cooling =
            check_contacts && self.cool(lava_due, &occupied, &mut result, &mut previous_presence);
        result.profile.contact_us = lap(&mut clock);
        if !result.rocks.is_empty() {
            self.outlet_distance = None;
            self.water_outlet_distance = None;
            self.open_floor.clear();
        }
        let open = |at| open(at) && !result.rocks.contains(&at);
        let distance = self
            .outlet_distance
            .get_or_insert_with(|| outlet_distances(&self.outlets, &open));
        result.profile.outlet_us = lap(&mut clock);
        if self.profiling {
            result.profile.volume_visits += 2 * self.volumes.len();
        }
        let mut transfers = BTreeMap::<BlockPosition, Transfer>::new();
        let due = |kind| match kind {
            FluidKind::Water => self.active,
            FluidKind::Lava => lava_due,
        };

        // Gravity reserves the first use of a destination. Arrivals may only move next round.
        for (&from, &liquid) in self.volumes.iter().filter(|(_, cell)| due(cell.kind)) {
            if self.outlets.contains(&from) {
                transfers.entry(from).or_default().outgoing = liquid.units;
                collect(liquid, &mut self.collected, &mut self.lava_collected);
            } else if let Some(to) = from.checked_offset(DOWN).filter(|&to| open(to))
                && let Some((_, outlet)) = flow_target(
                    &self.volumes,
                    &self.feeds,
                    &self.outlets,
                    &transfers,
                    to,
                    liquid.kind,
                )
            {
                let before = if outlet {
                    0
                } else {
                    self.volumes.get(&to).map_or(0, |cell| cell.units)
                };
                let amount = liquid.units.min(WATER_CAPACITY - before);
                reserve(
                    &mut transfers,
                    from,
                    to,
                    Liquid {
                        units: amount,
                        ..liquid
                    },
                    outlet,
                );
                if outlet {
                    collect(
                        Liquid {
                            units: amount,
                            ..liquid
                        },
                        &mut self.collected,
                        &mut self.lava_collected,
                    );
                }
            }
        }
        for (&from, &liquid) in self.volumes.iter().filter(|(_, cell)| due(cell.kind)) {
            let (outgoing, incoming) = transfers
                .get(&from)
                .map_or((0, 0), |entry| (entry.outgoing, entry.arrivals()));
            let mut available = liquid.units - outgoing;
            let mut quota = available.min(match liquid.kind {
                FluidKind::Water => WATER_CAPACITY,
                FluidKind::Lava => LAVA_SIDE_LIMIT,
            });
            for offset in SIDES {
                if quota == 0 {
                    break;
                }
                let Some(to) = from.checked_offset(offset).filter(|&to| open(to)) else {
                    continue;
                };
                let Some((target, outlet)) = flow_target(
                    &self.volumes,
                    &self.feeds,
                    &self.outlets,
                    &transfers,
                    to,
                    liquid.kind,
                ) else {
                    continue;
                };
                let difference = (available + incoming).saturating_sub(target);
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
                .min(quota);
                reserve(
                    &mut transfers,
                    from,
                    to,
                    Liquid {
                        units: amount,
                        ..liquid
                    },
                    outlet,
                );
                if outlet {
                    collect(
                        Liquid {
                            units: amount,
                            ..liquid
                        },
                        &mut self.collected,
                        &mut self.lava_collected,
                    );
                }
                available -= amount;
                quota -= amount;
            }
        }

        let mut thin_candidates = Vec::new();
        let mut lava_barrier_changed = false;
        for (position, transfer) in transfers {
            let before = self.volumes.get(&position).copied();
            let old = before.map_or(0, |cell| cell.units);
            let new = old - transfer.outgoing + transfer.arrivals();
            let kind = before
                .or(transfer.incoming)
                .expect("A transfer has a kind")
                .kind;
            if kind == FluidKind::Water && (1..MIN_FLOWING_WATER).contains(&new) {
                thin_candidates.push(position);
            }
            lava_barrier_changed |= kind == FluidKind::Lava && (old == 0) != (new == 0);
            if new != old {
                if new == 0 {
                    self.volumes.remove(&position);
                } else {
                    self.volumes.insert(position, Liquid { kind, units: new });
                }
                result.changed.insert(position, kind);
                if kind == FluidKind::Water {
                    previous_presence
                        .entry(position)
                        .or_insert(old >= MIN_FLOWING_WATER);
                }
            }
        }
        if lava_barrier_changed {
            self.water_outlet_distance = None;
            self.open_floor.clear();
        }
        if !result.rocks.is_empty() {
            // A reaction can leave a thin water remainder without a transfer.
            thin_candidates.extend(previous_presence.keys().copied());
        }
        result.profile.movement_us = lap(&mut clock);
        let water_path = |at| {
            open(at)
                && self
                    .volumes
                    .get(&at)
                    .is_none_or(|cell| cell.kind == FluidKind::Water)
        };
        let distance = if self.lava_supplied > self.lava_cooled + self.lava_collected
            && !self.outlets.is_empty()
            && (!thin_candidates.is_empty() || !self.thin_until.is_empty())
        {
            self.water_outlet_distance
                .get_or_insert_with(|| outlet_distances(&self.outlets, &water_path))
        } else {
            distance
        };
        result.profile.outlet_us += lap(&mut clock);
        for position in thin_candidates {
            if (1..MIN_FLOWING_WATER).contains(&water_units(&self.volumes, position))
                && thin_can_exit(
                    &mut self.open_floor,
                    distance,
                    position,
                    &open,
                    &water_path,
                    &outside,
                )
            {
                self.thin_until
                    .entry(position)
                    .or_insert(tick.saturating_add(THIN_SETTLE_TICKS));
            }
        }
        let mut discarded = Vec::new();
        self.thin_until.retain(|&position, &mut deadline| {
            let units = water_units(&self.volumes, position);
            if !(1..MIN_FLOWING_WATER).contains(&units) {
                return false;
            }
            if tick < deadline {
                return true;
            }
            if thin_can_exit(
                &mut self.open_floor,
                distance,
                position,
                &open,
                &water_path,
                &outside,
            ) {
                discarded.push((position, units));
            }
            false
        });
        for (position, units) in discarded {
            self.volumes.remove(&position);
            self.thin_cutoff += u64::from(units);
            result.changed.insert(position, FluidKind::Water);
            previous_presence.entry(position).or_insert(false);
        }
        self.next_cutoff = self.thin_until.values().copied().min();
        self.active = !result.changed.is_empty() || retry_cooling;
        self.lava_active =
            self.lava_balance().stored > 0 && (self.active || (self.lava_active && !lava_due));
        debug_assert_eq!(
            self.balance().stored,
            self.cells(FluidKind::Water)
                .map(|(_, units)| u64::from(units))
                .sum(),
        );
        debug_assert_eq!(
            self.lava_balance().stored,
            self.cells(FluidKind::Lava)
                .map(|(_, units)| u64::from(units))
                .sum(),
        );
        result.wetness_changed = previous_presence
            .into_iter()
            .filter_map(|(position, before)| {
                (before != (self.units(position) >= MIN_FLOWING_WATER)).then_some(position)
            })
            .collect();
        result.profile.thin_us = lap(&mut clock);
        result
    }

    fn cool(
        &mut self,
        lava_due: bool,
        occupied: impl Fn(BlockPosition) -> bool,
        result: &mut FiniteStep,
        previous_presence: &mut BTreeMap<BlockPosition, bool>,
    ) -> bool {
        let mut water_spent = BTreeMap::<BlockPosition, u8>::new();
        let mut cooled = Vec::new();
        let mut retry = false;
        for (lava, units) in self.cells(FluidKind::Lava) {
            if units < MIN_COOLING_LAVA {
                continue;
            }
            let side = SIDES
                .into_iter()
                .chain([UP])
                .filter_map(|offset| lava.checked_offset(offset))
                .find(|&at| {
                    self.units(at) - water_spent.get(&at).copied().unwrap_or(0) >= MIN_COOLING_WATER
                });
            let (water, rock, cost) = if let Some(water) = side {
                (water, lava, MIN_COOLING_WATER)
            } else if lava_due
                && let Some(water) = lava.checked_offset(DOWN)
                && !self.feeds.contains_key(&water)
                && !self.outlets.contains(&water)
                && !result.rocks.contains(&water)
                && let remaining = self.units(water) - water_spent.get(&water).copied().unwrap_or(0)
                && remaining >= MIN_COOLING_WATER
            {
                // The rock occupies the receiving water cell, including its residual volume.
                (water, water, remaining)
            } else {
                continue;
            };
            if occupied(rock) {
                retry = true;
                continue;
            }
            result.rocks.insert(rock);
            *water_spent.entry(water).or_default() += cost;
            cooled.push((lava, units));
        }
        for (lava, units) in cooled {
            self.volumes.remove(&lava);
            self.lava_cooled += u64::from(units);
            result.changed.insert(lava, FluidKind::Lava);
        }
        for (water, cost) in water_spent {
            let cell = self
                .volumes
                .get_mut(&water)
                .expect("Cooling reserved water");
            let was_wet = cell.units >= MIN_FLOWING_WATER;
            cell.units -= cost;
            if cell.units == 0 {
                self.volumes.remove(&water);
            }
            self.cooling_water += u64::from(cost);
            previous_presence.entry(water).or_insert(was_wet);
            result.changed.insert(water, FluidKind::Water);
        }
        retry
    }
}

fn water_units(volumes: &BTreeMap<BlockPosition, Liquid>, position: BlockPosition) -> u8 {
    volumes
        .get(&position)
        .filter(|cell| cell.kind == FluidKind::Water)
        .map_or(0, |cell| cell.units)
}

fn flow_target(
    volumes: &BTreeMap<BlockPosition, Liquid>,
    feeds: &BTreeMap<BlockPosition, u8>,
    outlets: &BTreeSet<BlockPosition>,
    transfers: &BTreeMap<BlockPosition, Transfer>,
    position: BlockPosition,
    kind: FluidKind,
) -> Option<(u8, bool)> {
    if outlets.contains(&position) {
        return Some((0, true));
    }
    let before = volumes.get(&position).copied();
    let staged = transfers.get(&position);
    let incoming = staged.and_then(|entry| entry.incoming);
    if before.or(incoming).is_some_and(|cell| cell.kind != kind)
        || (kind == FluidKind::Lava && feeds.contains_key(&position))
    {
        return None;
    }
    let units = before.map_or(0, |cell| cell.units);
    Some((
        staged.map_or(units, |entry| units - entry.outgoing + entry.arrivals()),
        false,
    ))
}

fn collect(liquid: Liquid, water: &mut u64, lava: &mut u64) {
    *match liquid.kind {
        FluidKind::Water => water,
        FluidKind::Lava => lava,
    } += u64::from(liquid.units);
}

fn thin_can_exit(
    open_floor: &mut BTreeMap<BlockPosition, bool>,
    distance: &BTreeMap<BlockPosition, usize>,
    position: BlockPosition,
    open: impl Fn(BlockPosition) -> bool,
    water_path: impl Fn(BlockPosition) -> bool,
    outside: impl Fn(BlockPosition) -> bool,
) -> bool {
    // A drain path can also pass through a falling column. Only trim supported layers.
    position
        .checked_offset(DOWN)
        .is_some_and(|below| !open(below) && !outside(below))
        && (distance.contains_key(&position)
            || open_floor_at(open_floor, position, water_path, outside))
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
    liquid: Liquid,
    outlet: bool,
) {
    if liquid.units == 0 {
        return;
    }
    transfers.entry(from).or_default().outgoing += liquid.units;
    if !outlet {
        let incoming = &mut transfers.entry(to).or_default().incoming;
        if let Some(existing) = incoming {
            debug_assert_eq!(existing.kind, liquid.kind);
            existing.units += liquid.units;
        } else {
            *incoming = Some(liquid);
        }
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
    fn lava_between_a_thin_layer_and_an_outlet_blocks_cutoff() {
        let water_cell = BlockPosition([0, 1, 0]);
        let lava_cell = BlockPosition([1, 1, 0]);
        let outlet = BlockPosition([2, 1, 0]);
        let units = MIN_FLOWING_WATER / 2;
        let mut water = FiniteWater::restore(
            FiniteWaterSnapshot {
                volumes: vec![(water_cell, units)],
                supplied: u64::from(units),
                outlets: vec![outlet],
                thin_until: vec![(water_cell, 1)],
                lava: Some(LavaSnapshot {
                    volumes: vec![(lava_cell, WATER_CAPACITY)],
                    supplied: u64::from(WATER_CAPACITY),
                    collected: 0,
                    cooled: 0,
                    cooling_water: 0,
                }),
                ..FiniteWaterSnapshot::default()
            },
            |at| [water_cell, lava_cell, outlet].contains(&at),
        )
        .unwrap();
        let step = water.step(
            1,
            |at| [water_cell, lava_cell, outlet].contains(&at),
            |_| false,
            |_| false,
        );
        assert!(step.rocks.is_empty());
        assert_eq!(water.units(water_cell), units);
        assert_eq!(water.balance().thin_cutoff, 0);
    }

    #[test]
    fn a_feed_consumed_in_the_same_tick_never_reports_a_wet_cell() {
        let water_cell = BlockPosition([0, 1, 0]);
        let lava_cell = BlockPosition([1, 1, 0]);
        let open = |at| [water_cell, lava_cell].contains(&at);
        let mut water = FiniteWater::restore(FiniteWaterSnapshot::default(), open).unwrap();
        water.set_feed(water_cell, 1).unwrap();
        water.pour_lava(lava_cell, MIN_COOLING_LAVA).unwrap();
        let step = water.step(0, open, |_| false, |_| false);
        assert_eq!(step.rocks, BTreeSet::from([lava_cell]));
        assert!(step.wetness_changed.is_empty());
        assert_eq!(water.balance().cooling_water, u64::from(MIN_COOLING_WATER));
    }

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
            water.step((top.0[1] - y) as u64, open, |_| false, |_| false);
            assert_eq!(
                water.snapshot().volumes,
                [(BlockPosition([0, y, 0]), units)]
            );
            assert_eq!(water.balance().stored, total);
        }
        for tick in 14..=40 {
            water.step(tick, open, |_| false, |_| false);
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
            water.step(tick, open, |_| false, |_| false);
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
        water.step(0, open, |_| false, |_| false);
        assert_eq!(water.units(center), 120);
        let total = u64::from(WATER_CAPACITY) * 4;
        assert_eq!(water.balance().supplied, total);
        assert_eq!(water.balance().stored, total);
        for &(at, _) in &feeds {
            water.set_feed(at, 0).unwrap();
        }
        for tick in 1..=50 {
            water.step(tick, open, |_| false, |_| false);
            assert_eq!(water.balance().stored, total);
            assert_eq!(
                water
                    .volumes
                    .values()
                    .map(|cell| u64::from(cell.units))
                    .sum::<u64>(),
                total
            );
            assert!(
                water
                    .volumes
                    .values()
                    .all(|cell| cell.units <= WATER_CAPACITY)
            );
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
        assert!(
            water
                .step(0, sealed, |_| false, |_| false)
                .changed
                .is_empty()
        );
        assert_eq!(water.balance().stored, total);
        assert_eq!(water.balance().thin_cutoff, 0);
        assert!(
            water
                .step(
                    1,
                    |_| panic!("static water must stay asleep"),
                    |_| false,
                    |_| false
                )
                .changed
                .is_empty()
        );
        water.set_outlet(drop, true).unwrap();
        let mut ticks = 2;
        while water.balance().stored != 0 && ticks < 192 {
            water.step(ticks, open, |_| false, |_| false);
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
        let wetness = water
            .step(0, open, |at| at.0[1] == 1 && at.0[2] != 0, |_| false)
            .wetness_changed;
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
        let wetness = water.step(0, open, outside, |_| false).wetness_changed;
        assert_eq!(wetness, [from]);
        assert_eq!(water.units(to), MIN_FLOWING_WATER / 2);
        assert_eq!(water.balance().thin_cutoff, 0);
        let mut reopened = FiniteWater::restore(water.snapshot(), open).unwrap();
        for tick in 1..=THIN_SETTLE_TICKS {
            water.step(tick, open, outside, |_| false);
            reopened.step(tick, open, outside, |_| false);
            assert_eq!(water.snapshot(), reopened.snapshot());
            if tick < THIN_SETTLE_TICKS {
                assert_eq!(water.units(to), MIN_FLOWING_WATER / 2);
            }
        }
        assert_eq!(water.balance().wet_cells, 0);
        assert_eq!(water.balance().thin_cutoff, u64::from(MIN_FLOWING_WATER));
        assert!(
            water
                .step(THIN_SETTLE_TICKS + 1, open, outside, |_| false)
                .changed
                .is_empty()
        );
        assert!(
            water
                .step(
                    THIN_SETTLE_TICKS + 2,
                    |_| panic!("a discarded flow must not stay active"),
                    outside,
                    |_| false,
                )
                .changed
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
        water.step(0, open, outside, |_| false);
        for tick in 1..5 {
            water.step(tick, open, outside, |_| false);
        }
        water.set_feed(to, 1).unwrap();
        let wetness = water.step(5, open, outside, |_| false).wetness_changed;
        water.set_feed(to, 0).unwrap();
        assert!(wetness.contains(&to));
        assert!(water.units(to) >= MIN_FLOWING_WATER);
        for tick in 6..=THIN_SETTLE_TICKS {
            water.step(tick, open, outside, |_| false);
        }
        assert_eq!(water.balance().thin_cutoff, 0);
        assert_eq!(
            water.balance().stored,
            u64::from(MIN_FLOWING_WATER + WATER_UNITS_PER_DOSE)
        );
    }
}
