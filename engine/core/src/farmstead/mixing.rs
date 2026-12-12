use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    BlockEdit, BlockPosition, BlockState, DenseSection, HorizontalFacing, MultiblockDefinition,
    MultiblockPort, World,
    content::{
        COMPOST_BIN, FERTILIZER_VAT, FERTILIZER_VAT_LAST, Item, Stack, WATER_MIXER,
        WATER_MIXER_WEST,
    },
    guide::{Entry, Method, Part, Role},
};

use super::{RATED_WHEEL_FLOW, RoutedWheel, power_for_load};

const COMPOST_INPUTS: u8 = 4;
const COMPOST_TICKS: u64 = 20 * 60;
const MIX_WATER: u16 = 10;
const MIX_TICKS: u16 = 160;
const MIX_CAPACITY: u16 = 100;
pub(crate) const VAT_CAPACITY: u16 = 400;
pub(crate) const COMPOST_RESERVE: u8 = 4;

pub static VAT: MultiblockDefinition<7> = MultiblockDefinition {
    id: "sandbox:fertilizer_vat",
    controller_block: FERTILIZER_VAT,
    controller_item: Item::FertilizerVat,
    shell_block: FERTILIZER_VAT + 1,
    shell: [
        [1, 0, 0],
        [0, 0, 1],
        [1, 0, 1],
        [0, 1, 0],
        [1, 1, 0],
        [0, 1, 1],
        [1, 1, 1],
    ],
    ports: &[MultiblockPort {
        id: "mother_liquid",
        offset: [0; 3],
        face: [0, 0, -1],
        requires_air: false,
    }],
};

pub fn mixer_facing(state: BlockState) -> Option<HorizontalFacing> {
    (WATER_MIXER..=WATER_MIXER_WEST)
        .contains(&state)
        .then(|| HorizontalFacing::ALL[(state - WATER_MIXER) as usize])
}

pub const fn is_vat(state: BlockState) -> bool {
    matches!(state, FERTILIZER_VAT..=FERTILIZER_VAT_LAST)
}

pub(crate) fn vat_edits(at: BlockPosition) -> Option<[BlockEdit; 8]> {
    let mut edits = [BlockEdit {
        position: at,
        state: FERTILIZER_VAT,
    }; 8];
    for (index, part) in VAT
        .shell_cells(at, HorizontalFacing::North)?
        .into_iter()
        .enumerate()
    {
        edits[index + 1] = BlockEdit {
            position: part,
            state: FERTILIZER_VAT + index as BlockState + 1,
        };
    }
    Some(edits)
}

pub fn vat_controller(world: &World<DenseSection>, at: BlockPosition) -> Option<BlockPosition> {
    let state = world.block(at)?.checked_sub(FERTILIZER_VAT)?;
    let offset = [state as i32 & 1, state as i32 >> 2, (state as i32 >> 1) & 1];
    let root = at.checked_offset(offset.map(|part| -part))?;
    (state < 8
        && vat_edits(root)?
            .iter()
            .all(|part| world.block(part.position) == Some(part.state)))
    .then_some(root)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Composter {
    pub at: BlockPosition,
    inputs: [Option<Stack>; COMPOST_INPUTS as usize],
    pub ready_at: Option<u64>,
}

impl Composter {
    pub(crate) fn scraps(self) -> u8 {
        self.inputs.iter().flatten().count() as u8
    }

    pub(crate) fn accepts(&self, item: Item) -> bool {
        self.scraps() < COMPOST_INPUTS && compost_input(item)
    }

    pub(crate) fn add(&mut self, stack: Stack, tick: u64) {
        let slot = self
            .inputs
            .iter_mut()
            .find(|slot| slot.is_none())
            .expect("compost input capacity checked");
        *slot = Some(stack.with_count(1));
        if self.scraps() == COMPOST_INPUTS {
            self.ready_at = Some(tick.saturating_add(COMPOST_TICKS));
        }
    }

    pub(crate) fn ready(self, tick: u64) -> bool {
        self.ready_at.is_some_and(|ready| tick >= ready)
    }

    pub(crate) fn clear(&mut self) {
        self.inputs.fill(None);
        self.ready_at = None;
    }
}

fn compost_input(item: Item) -> bool {
    matches!(
        item,
        Item::GrassFiber | Item::T0Leaf | Item::Cabbage | Item::Carrot | Item::Bean
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Mixer {
    pub at: BlockPosition,
    pub compost: u8,
    pub water: u16,
    pub mother: u16,
    progress: u16,
    active: bool,
}

impl Mixer {
    pub(crate) fn runs(&self) -> bool {
        self.active
    }

    pub(crate) fn start(&mut self) -> Result<(), &'static str> {
        if self.active {
            return Err("搅拌机已有工单");
        }
        if self.compost == 0 {
            return Err("先放一份原肥");
        }
        if self.water < MIX_WATER {
            return Err("搅拌机缺清水");
        }
        if MIX_CAPACITY - self.mother < MIX_WATER {
            return Err("先把成品肥液接入木缸");
        }
        self.active = true;
        Ok(())
    }

    fn advance(&mut self, power: u8) -> bool {
        if !self.active
            || self.water < MIX_WATER
            || self.compost == 0
            || MIX_CAPACITY - self.mother < MIX_WATER
        {
            return false;
        }
        self.progress += u16::from(power);
        if self.progress < MIX_TICKS * u16::from(RATED_WHEEL_FLOW) {
            return false;
        }
        self.water -= MIX_WATER;
        self.compost -= 1;
        self.mother += MIX_WATER;
        self.progress = 0;
        self.active = false;
        true
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Vat {
    pub at: BlockPosition,
    pub mother: u16,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Mixing {
    composters: Vec<Composter>,
    mixers: Vec<Mixer>,
    vats: Vec<Vat>,
}

impl Mixing {
    pub(crate) fn is_empty(&self) -> bool {
        self.composters.is_empty() && self.mixers.is_empty() && self.vats.is_empty()
    }

    pub(crate) fn place(&mut self, at: BlockPosition, state: BlockState) {
        if state == COMPOST_BIN {
            if let Err(index) = self.composters.binary_search_by_key(&at, |stock| stock.at) {
                self.composters.insert(
                    index,
                    Composter {
                        at,
                        inputs: [None; COMPOST_INPUTS as usize],
                        ready_at: None,
                    },
                );
            }
        } else if mixer_facing(state).is_some() {
            if let Err(index) = self.mixers.binary_search_by_key(&at, |stock| stock.at) {
                self.mixers.insert(
                    index,
                    Mixer {
                        at,
                        water: 0,
                        compost: 0,
                        mother: 0,
                        progress: 0,
                        active: false,
                    },
                );
            }
        } else if state == FERTILIZER_VAT
            && let Err(index) = self.vats.binary_search_by_key(&at, |stock| stock.at)
        {
            self.vats.insert(index, Vat { at, mother: 0 });
        }
    }

    pub(crate) fn composter(&self, at: BlockPosition) -> Option<Composter> {
        self.composters
            .binary_search_by_key(&at, |stock| stock.at)
            .ok()
            .map(|index| self.composters[index])
    }

    pub(crate) fn composter_mut(&mut self, at: BlockPosition) -> Option<&mut Composter> {
        let index = self
            .composters
            .binary_search_by_key(&at, |stock| stock.at)
            .ok()?;
        self.composters.get_mut(index)
    }

    pub(crate) fn mixer(&self, at: BlockPosition) -> Option<Mixer> {
        self.mixers
            .binary_search_by_key(&at, |stock| stock.at)
            .ok()
            .map(|index| self.mixers[index])
    }

    pub(crate) fn mixer_mut(&mut self, at: BlockPosition) -> Option<&mut Mixer> {
        let index = self
            .mixers
            .binary_search_by_key(&at, |stock| stock.at)
            .ok()?;
        self.mixers.get_mut(index)
    }

    pub(crate) fn vats(&self) -> impl Iterator<Item = Vat> + '_ {
        self.vats.iter().copied()
    }

    pub(crate) fn vat(&self, at: BlockPosition) -> Option<Vat> {
        self.vats
            .binary_search_by_key(&at, |stock| stock.at)
            .ok()
            .map(|index| self.vats[index])
    }

    pub(crate) fn valid(&self, world: &World<DenseSection>) -> bool {
        self.composters
            .windows(2)
            .all(|pair| pair[0].at < pair[1].at)
            && self.mixers.windows(2).all(|pair| pair[0].at < pair[1].at)
            && self.vats.windows(2).all(|pair| pair[0].at < pair[1].at)
            && self.composters.iter().all(|bin| {
                world.block(bin.at).is_none_or(|state| state == COMPOST_BIN)
                    && bin
                        .inputs
                        .iter()
                        .flatten()
                        .all(|stack| stack.count == 1 && compost_input(stack.item) && stack.valid())
                    && (bin.ready_at.is_some() == (bin.scraps() == COMPOST_INPUTS))
            })
            && self.mixers.iter().all(|mixer| {
                world
                    .block(mixer.at)
                    .is_none_or(|state| mixer_facing(state).is_some())
                    && mixer.compost <= COMPOST_RESERVE
                    && mixer.water <= MIX_CAPACITY
                    && mixer.mother <= MIX_CAPACITY
                    && mixer.progress < MIX_TICKS * u16::from(RATED_WHEEL_FLOW)
                    && (mixer.active || mixer.progress == 0)
            })
            && self.vats.iter().all(|vat| {
                world
                    .block(vat.at)
                    .is_none_or(|state| state == FERTILIZER_VAT)
                    && vat.mother <= VAT_CAPACITY
            })
    }

    pub(crate) fn water_request(&self, at: BlockPosition) -> u16 {
        self.mixer(at)
            .map_or(0, |mixer| (MIX_CAPACITY - mixer.water).min(10))
    }

    pub(crate) fn add_water(&mut self, at: BlockPosition, offered: u16) -> u16 {
        let need = offered.min(self.water_request(at));
        if let Some(mixer) = self.mixer_mut(at) {
            mixer.water += need;
            need
        } else {
            0
        }
    }

    pub(crate) fn teardown(&mut self, at: BlockPosition) -> Vec<Stack> {
        let mut saved = Vec::new();
        if let Ok(index) = self.composters.binary_search_by_key(&at, |stock| stock.at) {
            let stock = self.composters.remove(index);
            saved.extend(stock.inputs.into_iter().flatten());
        }
        if let Ok(index) = self.mixers.binary_search_by_key(&at, |stock| stock.at) {
            let stock = self.mixers.remove(index);
            if stock.compost > 0 {
                saved.push(Stack::new(Item::RawCompost, u16::from(stock.compost)));
            }
        }
        if let Ok(index) = self.vats.binary_search_by_key(&at, |stock| stock.at) {
            self.vats.remove(index);
        }
        saved
    }

    pub(crate) fn tick(
        &mut self,
        world: &World<DenseSection>,
        buckets: &BTreeSet<BlockPosition>,
        drive: &BTreeMap<BlockPosition, RoutedWheel>,
    ) -> Option<BlockPosition> {
        let mut delivered = None;
        for mixer in &mut self.mixers {
            let Some(facing) = world.block(mixer.at).and_then(mixer_facing) else {
                continue;
            };
            if mixer.runs() {
                mixer.advance(power_for_load(world, mixer.at, buckets, drive));
            }
            let at = mixer.at.checked_offset(facing.front());
            if mixer.mother != 0
                && let Some(at) = at
                && vat_controller(world, at) == Some(at)
                && facing == HorizontalFacing::South
                && let Ok(index) = self.vats.binary_search_by_key(&at, |stock| stock.at)
            {
                let vat = &mut self.vats[index];
                let accepted = (VAT_CAPACITY - vat.mother).min(mixer.mother);
                if accepted != 0 {
                    mixer.mother -= accepted;
                    vat.mother += accepted;
                    delivered.get_or_insert(at);
                }
            }
        }
        delivered
    }
}

pub(super) fn guide(entries: &mut Vec<Entry>) {
    let mut compost = Entry::from_rule(
        Method::Processing,
        "把植物余料堆成原肥",
        "farmstead/mixing.rs",
        vec![
            Part::one(Role::Station, Item::CompostBin, 1),
            Part::options(
                Role::Input,
                &[
                    Item::GrassFiber,
                    Item::T0Leaf,
                    Item::Cabbage,
                    Item::Carrot,
                    Item::Bean,
                ],
                u16::from(COMPOST_INPUTS),
            ),
            Part::one(Role::Product, Item::RawCompost, 1),
        ],
    );
    compost.note = "把适用的余料逐份投入堆肥箱，完成后空手取用。";
    compost.ticks = Some(COMPOST_TICKS as u16);
    entries.push(compost);
    let mut mother = Entry::from_rule(
        Method::Processing,
        "水力搅拌肥液",
        "farmstead/mixing.rs",
        vec![
            Part::one(Role::Station, Item::WaterMixer, 1),
            Part::one(Role::Station, Item::ShortAxle, 1),
            Part::one(Role::Station, Item::FertilizerVat, 1),
            Part::one(Role::Input, Item::RawCompost, 1),
        ],
    );
    mother.note = "木管接搅拌机背面的清水口，短轴供力，前方出液口接大木缸的正面左下格。投入原肥后空手确认开工；停水或断力保留进度。";
    mother.ticks = Some(MIX_TICKS);
    entries.push(mother);
    let mut tank = Entry::from_rule(
        Method::Processing,
        "安装肥液木缸",
        "farmstead/mixing.rs",
        vec![Part::one(Role::Station, Item::FertilizerVat, 1)],
    );
    tank.structure = Some(VAT.blueprint());
    tank.note = "预留 2×2 地面与两格高度。正面朝北，前左下方接液，缸满暂停进液。";
    entries.push(tank);
}
