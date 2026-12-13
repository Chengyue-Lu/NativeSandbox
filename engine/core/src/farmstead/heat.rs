use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    BlockEdit, BlockPosition, BlockState, DenseSection, World,
    content::{
        FIELD_HEATER, FIELD_HEATER_LAST, FIELD_HEATER_LIT, Item, PAVING_BRICKS, REFRACTORY_BRICKS,
        irrigation_brick_facing,
    },
    guide::{Entry, Method, Part, Role},
};

const DIRECTIONS: [[i32; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];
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
        if changed || (tick.is_multiple_of(20) && !self.active_centers.is_empty()) {
            self.rebuild_coverage(world);
        }
        edits
    }

    pub(crate) fn rebuild_coverage(&mut self, world: &World<DenseSection>) {
        self.warm.clear();
        self.active_centers.clear();
        for heater in &self.heaters {
            if heater.burns_until.is_none() || !world.block(heater.at).is_some_and(is_heater) {
                continue;
            }
            self.active_centers.insert(heater.at);
            let arms = DIRECTIONS.map(|[x, z]| {
                let at = |step| {
                    heater
                        .at
                        .checked_offset([x * step, 0, z * step])
                        .and_then(|cell| world.block(cell))
                };
                at(1) == Some(REFRACTORY_BRICKS)
                    && at(2).is_some_and(|state| {
                        state == PAVING_BRICKS || irrigation_brick_facing(state).is_some()
                    })
                    && at(3) == Some(PAVING_BRICKS)
            });
            for (index, [x, z]) in DIRECTIONS.into_iter().enumerate() {
                let next = (index + 1) % DIRECTIONS.len();
                if !arms[index] || !arms[next] {
                    continue;
                }
                let [u, v] = DIRECTIONS[next];
                for a in 1..=3 {
                    for b in 1..=3 {
                        if let Some(crop) =
                            heater.at.checked_offset([x * a + u * b, 1, z * a + v * b])
                        {
                            self.warm.insert(crop);
                        }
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
        "用田间暖炉保温",
        "farmstead/heat.rs",
        vec![
            Part::one(Role::Station, Item::FieldHeater, 1),
            Part::one(Role::Input, Item::RefractoryBrick, 2),
            Part::one(Role::Input, Item::PavingBrick, 4),
            Part::one(Role::Fuel, Item::Charcoal, 1),
            Part::options(Role::Tool, &[Item::FireDrill, Item::Igniter], 1),
        ],
    );
    entry.note = "首畦需要相邻两臂。炉芯与田面齐平，每臂从内向外铺一块高温砖和两块铺地砖。每臂中段可换含管砖。点火后抵消夹角内 3×3 作物的冬季减速。每块炭燃烧 180 秒，可另备四块。";
    entry.ticks = Some(BURN_TICKS as u16);
    entries.push(entry);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AIR, SectionPosition};

    #[test]
    fn guide_lists_materials_for_the_first_warmed_plot() {
        let mut entries = Vec::new();
        guide(&mut entries);
        let materials: Vec<_> = entries[0]
            .parts
            .iter()
            .filter(|part| part.role == Role::Input)
            .map(|part| (part.items[0], part.count))
            .collect();
        assert_eq!(
            materials,
            [(Item::RefractoryBrick, 2), (Item::PavingBrick, 4)]
        );
    }

    #[test]
    fn consecutive_brick_arms_heat_only_their_quadrants() {
        let mut world = World::<DenseSection>::new([SectionPosition::new([0; 3]).unwrap()]);
        let at = BlockPosition([7, 3, 7]);
        world
            .apply(&[BlockEdit {
                position: at,
                state: FIELD_HEATER_LIT,
            }])
            .unwrap();
        let mut heat = FieldHeat::default();
        heat.place(at);
        heat.at_mut(at).unwrap().reserve = FUEL_CAPACITY;
        assert!(heat.at_mut(at).unwrap().light(0));
        let arm = |world: &mut World<DenseSection>, [x, z]: [i32; 2]| {
            let blocks = [
                REFRACTORY_BRICKS,
                crate::content::IRRIGATION_BRICK,
                PAVING_BRICKS,
            ];
            let blocks = std::array::from_fn::<_, 3, _>(|i| BlockEdit {
                position: at
                    .checked_offset([x * (i as i32 + 1), 0, z * (i as i32 + 1)])
                    .unwrap(),
                state: blocks[i],
            });
            world.apply(&blocks).unwrap();
        };
        for (index, direction) in DIRECTIONS.into_iter().enumerate() {
            arm(&mut world, direction);
            heat.refresh(index as u64 * 20, &world);
            assert_eq!(heat.warm.len(), [0, 9, 18, 36][index]);
        }
        assert!(heat.covers(BlockPosition([10, 4, 10])));
        assert!(!heat.covers(BlockPosition([10, 3, 10])));
        assert!(!heat.covers(BlockPosition([11, 4, 10])));
        world
            .apply(&[BlockEdit {
                position: BlockPosition([7, 3, 5]),
                state: AIR,
            }])
            .unwrap();
        heat.refresh(80, &world);
        assert_eq!(heat.warm.len(), 18);
        assert!(!heat.covers(BlockPosition([8, 4, 6])));
        assert!(heat.covers(BlockPosition([8, 4, 8])));
        heat.refresh(BURN_TICKS, &world);
        let heater = heat.at(at).unwrap();
        assert_eq!(heater.reserve, FUEL_CAPACITY - 2);
        assert_eq!(heater.burns_until, Some(2 * BURN_TICKS));
    }
}
