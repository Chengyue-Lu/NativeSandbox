use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::BlockPosition;

pub const WATER_CAPACITY: u8 = 8;
const DOWN: [i32; 3] = [0, -1, 0];
const SIDES: [[i32; 3]; 4] = [[-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1]];

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct FiniteWaterSnapshot {
    pub volumes: Vec<(BlockPosition, u8)>,
    pub feeds: Vec<(BlockPosition, u8)>,
    pub outlets: Vec<BlockPosition>,
    pub supplied: u64,
    pub collected: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct WaterBalance {
    pub supplied: u64,
    pub collected: u64,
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
    outlet_distance: Option<BTreeMap<BlockPosition, usize>>,
}

impl FiniteWater {
    pub(crate) fn restore(
        snapshot: FiniteWaterSnapshot,
        open: impl Fn(BlockPosition) -> bool,
    ) -> Result<Self, &'static str> {
        let unpack = |entries: Vec<(BlockPosition, u8)>| {
            let mut map = BTreeMap::new();
            for (position, units) in entries {
                if !(1..=WATER_CAPACITY).contains(&units)
                    || !open(position)
                    || map.insert(position, units).is_some()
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
        if snapshot.supplied.checked_sub(snapshot.collected)
            != Some(volumes.values().map(|&units| u64::from(units)).sum())
        {
            return Err("finite water balance disagrees with the stored volume");
        }
        Ok(Self {
            volumes,
            feeds,
            outlets,
            supplied: snapshot.supplied,
            collected: snapshot.collected,
            outlet_distance: None,
        })
    }

    pub(crate) fn snapshot(&self) -> FiniteWaterSnapshot {
        FiniteWaterSnapshot {
            volumes: self.volumes.iter().map(|(&p, &units)| (p, units)).collect(),
            feeds: self.feeds.iter().map(|(&p, &rate)| (p, rate)).collect(),
            outlets: self.outlets.iter().copied().collect(),
            supplied: self.supplied,
            collected: self.collected,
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
            supplied: self.supplied,
            collected: self.collected,
            stored: self.supplied - self.collected,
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
        if rate > WATER_CAPACITY || (rate > 0 && self.outlets.contains(&position)) {
            return Err("Water feed must be 0 to 8 and outside an open outlet");
        }
        if rate == 0 {
            self.feeds.remove(&position);
        } else {
            self.feeds.insert(position, rate);
        }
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
    }

    pub(crate) fn step(
        &mut self,
        open: impl Fn(BlockPosition) -> bool,
    ) -> (Vec<BlockPosition>, Vec<BlockPosition>) {
        let distance = self
            .outlet_distance
            .get_or_insert_with(|| outlet_distances(&self.outlets, &open));
        let mut previous_presence = BTreeMap::new();
        for (&position, &rate) in &self.feeds {
            let units = self.volumes.get(&position).copied().unwrap_or(0);
            let accepted = (WATER_CAPACITY - units)
                .min(rate)
                .min((u64::MAX - self.supplied).min(u64::from(WATER_CAPACITY)) as u8);
            if accepted > 0 {
                self.volumes.insert(position, units + accepted);
                self.supplied += u64::from(accepted);
                previous_presence.insert(position, units > 0);
            }
        }

        let mut transfers = BTreeMap::<BlockPosition, Transfer>::new();
        let mut collected = 0;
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
            let mut available = units - transfers.get(&from).map_or(0, |entry| entry.outgoing);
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
                    self.volumes.get(&to).copied().unwrap_or(0)
                        + transfers.get(&to).map_or(0, |entry| entry.incoming)
                };
                let difference = available.saturating_sub(target);
                // A one-unit film can follow an outlet without bouncing between equal-height cells.
                let amount = if difference == 1
                    && distance
                        .get(&from)
                        .zip(distance.get(&to))
                        .is_some_and(|(a, b)| b < a)
                {
                    1
                } else {
                    difference / 2
                };
                reserve(&mut transfers, from, to, amount, outlet, &mut collected);
                available -= amount;
            }
        }

        for (position, transfer) in transfers {
            let old = self.units(position);
            let new = old - transfer.outgoing + transfer.incoming;
            if new == old {
                continue;
            }
            if new == 0 {
                self.volumes.remove(&position);
            } else {
                self.volumes.insert(position, new);
            }
            previous_presence.entry(position).or_insert(old > 0);
        }
        self.collected += collected;
        debug_assert!(self.volumes.values().all(|&units| units <= WATER_CAPACITY));
        debug_assert_eq!(
            self.balance().stored,
            self.volumes.values().map(|&units| u64::from(units)).sum()
        );
        let presence_changed = previous_presence
            .iter()
            .filter_map(|(&position, &before)| {
                (before != (self.units(position) > 0)).then_some(position)
            })
            .collect();
        (previous_presence.into_keys().collect(), presence_changed)
    }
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
        water.step(open);
        assert_eq!(water.units(center), 7);
        assert_eq!(water.balance().supplied, 32);
        assert_eq!(water.balance().stored, 32);
        for &(at, _) in &feeds {
            water.set_feed(at, 0).unwrap();
        }
        for _ in 0..50 {
            water.step(open);
            assert_eq!(water.balance().stored, 32);
            assert_eq!(
                water
                    .volumes
                    .values()
                    .map(|&value| u64::from(value))
                    .sum::<u64>(),
                32
            );
            assert!(water.volumes.values().all(|&value| value <= WATER_CAPACITY));
        }
    }

    #[test]
    fn a_single_unit_reaches_a_connected_outlet_across_a_flat_floor() {
        let drop = BlockPosition([5, 0, 0]);
        let start = BlockPosition([0, 1, 0]);
        let open = |position: BlockPosition| {
            let [x, y, z] = position.0;
            position == drop || y == 1 && z == 0 && (0..=5).contains(&x)
        };
        let mut water = FiniteWater::restore(
            FiniteWaterSnapshot {
                volumes: vec![(start, 1)],
                supplied: 1,
                ..FiniteWaterSnapshot::default()
            },
            open,
        )
        .unwrap();
        for _ in 0..6 {
            water.step(open);
        }
        assert_eq!(water.units(start), 1);
        water.set_outlet(drop, true).unwrap();
        for _ in 0..6 {
            water.step(open);
        }
        assert_eq!(water.balance().stored, 0);
        assert_eq!(water.balance().collected, 1);
    }
}
