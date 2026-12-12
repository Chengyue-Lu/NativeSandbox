use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockEdit, BlockPosition, BlockState, DenseSection, HorizontalFacing, World,
    content::{
        CLAY_OIL_LAMP, CLAY_OIL_LAMP_HANGING, CLAY_OIL_LAMP_LAST, Item, Stack, is_solid,
        vertical_bounds,
    },
    guide::{Entry, Method, Part, Role},
};

pub(crate) const SECONDS_PER_CUP: u16 = 300;
pub const CAPACITY_SECONDS: u16 = 2 * SECONDS_PER_CUP;

#[derive(Clone, Copy)]
pub struct LampState {
    pub facing: HorizontalFacing,
    pub hanging: bool,
    pub lit: bool,
}

pub const fn is_lamp(state: BlockState) -> bool {
    matches!(state, CLAY_OIL_LAMP..=CLAY_OIL_LAMP_LAST)
}

impl LampState {
    pub const fn for_block(state: BlockState) -> Option<Self> {
        if !is_lamp(state) {
            return None;
        }
        let offset = state - CLAY_OIL_LAMP;
        Some(Self {
            facing: HorizontalFacing::ALL[(offset & 3) as usize],
            hanging: offset & 4 != 0,
            lit: offset & 8 != 0,
        })
    }

    pub(crate) const fn block(self) -> BlockState {
        CLAY_OIL_LAMP
            + self.facing as BlockState
            + 4 * self.hanging as BlockState
            + 8 * self.lit as BlockState
    }

    pub const fn model(self) -> BlockState {
        if self.hanging {
            CLAY_OIL_LAMP_HANGING
        } else {
            CLAY_OIL_LAMP
        }
    }

    pub fn bounds(self) -> [[f32; 3]; 2] {
        let top = if self.hanging { 1.0 } else { 7.0 / 16.0 };
        let (x, z) = if (self.facing as usize).is_multiple_of(2) {
            (3.0 / 16.0, 2.0 / 16.0)
        } else {
            (2.0 / 16.0, 3.0 / 16.0)
        };
        [[x, 0.0, z], [1.0 - x, top, 1.0 - z]]
    }

    pub(crate) fn support(self, at: BlockPosition, world: &World<DenseSection>) -> Option<bool> {
        let offset = if self.hanging { [0, 1, 0] } else { [0, -1, 0] };
        let state = world.block(at.checked_offset(offset)?)?;
        Some(match self.hanging {
            true => {
                crate::shelter::roof_beam(state)
                    || (!crate::shelter::is_part(state)
                        && is_solid(state)
                        && vertical_bounds(state)[0] == 0.0)
            }
            false => is_solid(state) && vertical_bounds(state)[1] == 1.0,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Lamp {
    pub at: BlockPosition,
    pub seconds: u16,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Lamps(Vec<Lamp>);

impl Lamps {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn place(&mut self, at: BlockPosition, seconds: u16) {
        if let Err(index) = self.0.binary_search_by_key(&at, |lamp| lamp.at) {
            self.0.insert(index, Lamp { at, seconds });
        }
    }

    pub(crate) fn get(&self, at: BlockPosition) -> Option<Lamp> {
        self.0
            .binary_search_by_key(&at, |lamp| lamp.at)
            .ok()
            .map(|i| self.0[i])
    }

    pub(crate) fn get_mut(&mut self, at: BlockPosition) -> Option<&mut Lamp> {
        let index = self.0.binary_search_by_key(&at, |lamp| lamp.at).ok()?;
        self.0.get_mut(index)
    }

    pub(crate) fn remove(&mut self, at: BlockPosition) -> Stack {
        let seconds = self
            .0
            .binary_search_by_key(&at, |lamp| lamp.at)
            .ok()
            .map_or(0, |i| self.0.remove(i).seconds);
        Stack::new(Item::ClayOilLamp, 1).with_lamp_oil(seconds)
    }

    pub(crate) fn valid(&self, world: &World<DenseSection>) -> bool {
        self.0.windows(2).all(|pair| pair[0].at < pair[1].at)
            && self.0.iter().all(|lamp| {
                lamp.seconds <= CAPACITY_SECONDS
                    && world.block(lamp.at).is_none_or(|state| {
                        LampState::for_block(state)
                            .is_some_and(|state| !state.lit || lamp.seconds != 0)
                    })
            })
    }

    pub(crate) fn tick(
        &mut self,
        world: &World<DenseSection>,
        edits: &mut Vec<BlockEdit>,
        dropped: &mut Vec<(BlockPosition, Stack)>,
    ) {
        self.0.retain_mut(|lamp| {
            let Some(block) = world.block(lamp.at) else {
                return true;
            };
            let Some(mut state) = LampState::for_block(block) else {
                return false;
            };
            if state.support(lamp.at, world) == Some(false) {
                edits.push(BlockEdit {
                    position: lamp.at,
                    state: AIR,
                });
                dropped.push((
                    lamp.at,
                    Stack::new(Item::ClayOilLamp, 1).with_lamp_oil(lamp.seconds),
                ));
                return false;
            }
            if state.lit {
                lamp.seconds = lamp.seconds.saturating_sub(1);
                if lamp.seconds == 0 {
                    state.lit = false;
                    edits.push(BlockEdit {
                        position: lamp.at,
                        state: state.block(),
                    });
                }
            }
            true
        });
    }
}

pub(crate) const OILS: &[Item] = &[
    Item::RenderedAnimalOil,
    Item::PeanutOil,
    Item::CottonseedOil,
];

pub(crate) fn guide(entries: &mut Vec<Entry>) {
    let mut entry = Entry::from_rule(
        Method::Processing,
        "给陶油灯添油并点燃",
        "lamp.rs",
        vec![
            Part::one(Role::Station, Item::ClayOilLamp, 1),
            Part::options(Role::Input, OILS, 1),
            Part::options(Role::Tool, &[Item::FireDrill, Item::Igniter], 1),
            Part::one(Role::Returned, Item::Cup, 1),
        ],
    );
    entry.note = "放在平整台面，或从下方对准高棚的横梁挂装。添油返杯，用引火具点灯，空手熄灯。";
    entries.push(entry);
}
