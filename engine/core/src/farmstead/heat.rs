use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    BlockEdit, BlockPosition, BlockState, DenseSection, World,
    content::{FIELD_HEATER, FIELD_HEATER_LAST, FIELD_HEATER_LIT, Item},
    guide::{Entry, Method, Part, Role},
};

const RADIUS: i32 = 4;
const BURN_TICKS: u64 = 20 * 180;
pub(crate) const FUEL_CAPACITY: u8 = 4;

pub const fn is_heater(state: BlockState) -> bool {
    matches!(state, FIELD_HEATER..=FIELD_HEATER_LAST)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Heater {
    pub at: BlockPosition,
    pub reserve: u8,
    pub burns_until: Option<u64>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct FieldHeat {
    heaters: Vec<Heater>,
    #[serde(skip)]
    warm: BTreeSet<BlockPosition>,
    #[serde(skip)]
    active_centers: BTreeSet<BlockPosition>,
}

impl FieldHeat {
    pub(crate) fn is_empty(&self) -> bool {
        self.heaters.is_empty()
    }

    fn index(&self, at: BlockPosition) -> Result<usize, usize> {
        self.heaters.binary_search_by_key(&at, |heater| heater.at)
    }

    pub(crate) fn at(&self, at: BlockPosition) -> Option<Heater> {
        self.index(at).ok().map(|index| self.heaters[index])
    }

    pub(crate) fn at_mut(&mut self, at: BlockPosition) -> Option<&mut Heater> {
        let index = self.index(at).ok()?;
        self.heaters.get_mut(index)
    }

    pub(crate) fn place(&mut self, at: BlockPosition) {
        if let Err(index) = self.index(at) {
            self.heaters.insert(
                index,
                Heater {
                    at,
                    reserve: 0,
                    burns_until: None,
                },
            );
        }
    }

    pub(crate) fn remove(&mut self, at: BlockPosition) -> Option<Heater> {
        let index = self.index(at).ok()?;
        Some(self.heaters.remove(index))
    }

    pub(crate) fn covers(&self, crop: BlockPosition) -> bool {
        self.warm.contains(&crop)
    }

    pub(crate) fn valid(&self, world: &World<DenseSection>, tick: u64) -> bool {
        self.heaters.windows(2).all(|pair| pair[0].at < pair[1].at)
            && self.heaters.iter().all(|heater| {
                heater.reserve <= FUEL_CAPACITY
                    && heater
                        .burns_until
                        .is_none_or(|end| end <= tick.saturating_add(BURN_TICKS))
                    && world.block(heater.at).is_none_or(|state| {
                        is_heater(state)
                            && (state >= FIELD_HEATER_LIT) == heater.burns_until.is_some()
                    })
            })
    }

    pub(crate) fn refresh(&mut self, tick: u64, world: &World<DenseSection>) -> Vec<BlockEdit> {
        let mut edits = Vec::new();
        let mut changed = false;
        for heater in &mut self.heaters {
            let Some(state) = world.block(heater.at).filter(|&state| is_heater(state)) else {
                changed |= self.active_centers.contains(&heater.at);
                continue;
            };
            changed |= heater.burns_until.is_some() && !self.active_centers.contains(&heater.at);
            if let Some(end) = heater.burns_until
                && tick >= end
            {
                if heater.reserve != 0 {
                    heater.light(tick);
                } else {
                    heater.burns_until = None;
                    edits.push(BlockEdit {
                        position: heater.at,
                        state: FIELD_HEATER + (state - FIELD_HEATER) % 4,
                    });
                    changed = true;
                }
            }
        }
        if changed {
            self.rebuild_coverage(world);
        }
        edits
    }

    pub(crate) fn rebuild_coverage(&mut self, world: &World<DenseSection>) {
        self.warm.clear();
        self.active_centers.clear();
        for heater in &self.heaters {
            if heater.burns_until.is_none() || world.block(heater.at).is_none() {
                continue;
            }
            self.active_centers.insert(heater.at);
            for x in -RADIUS..=RADIUS {
                for z in -RADIUS..=RADIUS {
                    if let Some(crop) = heater.at.checked_offset([x, 0, z]) {
                        self.warm.insert(crop);
                    }
                }
            }
        }
    }
}

impl Heater {
    pub(crate) fn light(&mut self, now: u64) -> bool {
        if self.reserve == 0 {
            return false;
        }
        self.reserve -= 1;
        self.burns_until = Some(now.saturating_add(BURN_TICKS));
        true
    }
}

pub(super) fn guide(entries: &mut Vec<Entry>) {
    let mut entry = Entry::from_rule(
        Method::Processing,
        "让暖炉给作物补温",
        "farmstead/heat.rs",
        vec![
            Part::one(Role::Station, Item::FieldHeater, 1),
            Part::one(Role::Fuel, Item::Charcoal, 1),
            Part::options(Role::Tool, &[Item::FireDrill, Item::Igniter], 1),
        ],
    );
    entry.note =
        "把暖炉放在田边实心地面，装木炭后点火。寒季的同高 9×9 范围内，燃烧期间抵消作物的低温减速。";
    entry.ticks = Some(BURN_TICKS as u16);
    entries.push(entry);
}
