use serde::{Deserialize, Serialize};

use crate::{
    BlockEdit, BlockPosition, BlockState, DenseSection, HorizontalFacing, MultiblockDefinition,
    MultiblockPort, World,
    brickwork::BrickKind,
    content::{
        COMPOST_BIN, FERTILIZER_VAT, FERTILIZER_VAT_LAST, Item, Stack, WATER_MIXER,
        WATER_MIXER_WEST,
    },
    guide::{Entry, Method, Part, Phase, Role},
};

use super::{RATED_WHEEL_FLOW, irrigation::Irrigation, power_for_load};

pub(crate) const UNITS_PER_STRAW: u16 = 8;
const BATCH_UNITS: u16 = 4 * UNITS_PER_STRAW;
const COMPOST_CAPACITY: u16 = 64;
const COMPOST_TICKS: u64 = 20 * 60;
const MIX_WATER: u16 = 10;
const MIX_TICKS: u16 = 160;
const MIX_CAPACITY: u16 = 100;
pub(crate) const VAT_CAPACITY: u16 = 400;
pub(crate) const LIQUID_UNIT: u16 = 100;
pub(crate) const FULL_DOSE: u16 = 4 * LIQUID_UNIT;
const VALVE_RATIOS: [u8; 4] = [0, 5, 10, 20];

pub(crate) const fn share_for_ratio(percent: u8) -> u16 {
    match percent {
        5 => LIQUID_UNIT,
        10 => 2 * LIQUID_UNIT,
        20 => FULL_DOSE,
        _ => 0,
    }
}
const INPUT_RESERVE: u8 = 4;
const CLAY_RESERVE: u8 = INPUT_RESERVE * BrickKind::CLAY_PER_BATCH;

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

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Composter {
    pub at: BlockPosition,
    inputs: Vec<Option<Stack>>,
    // Deadline of the last complete batch. Partial contributions have no timer.
    #[serde(rename = "ready_at")]
    last_ready_at: Option<u64>,
}

impl Composter {
    pub(crate) fn contents(&self) -> impl Iterator<Item = Stack> + '_ {
        self.inputs.iter().flatten().copied()
    }

    fn count(&self) -> u16 {
        self.contents().map(|stack| stack.count).sum()
    }

    pub(crate) fn units(&self) -> u16 {
        self.contents()
            .map(|stack| stack.count * compost_units(stack.item))
            .sum()
    }

    fn batches(&self) -> u16 {
        self.units() / BATCH_UNITS
    }

    pub(crate) fn next_ready(&self) -> Option<u64> {
        let end = self.last_ready_at?;
        Some(end.saturating_sub(u64::from(self.batches() - 1) * COMPOST_TICKS))
    }

    pub(crate) fn ready_count(&self, tick: u64) -> u16 {
        let Some(first) = self.next_ready().filter(|&first| first <= tick) else {
            return 0;
        };
        (1 + (tick - first) / COMPOST_TICKS).min(u64::from(self.batches())) as u16
    }

    pub(crate) fn add(&mut self, stack: Stack, tick: u64) -> Result<u16, &'static str> {
        let units = compost_units(stack.item);
        if units == 0 {
            return Err("可投入秆叶、圈肥、麸皮或选定的余种");
        }
        let count = stack.count.min(COMPOST_CAPACITY - self.count());
        if count == 0 {
            return Err("堆肥箱已满，待原肥熟成后收取");
        }
        let before = self.batches();
        self.inputs.retain(Option::is_some);
        self.inputs.push(Some(stack.with_count(count)));
        let added = self.batches() - before;
        if added != 0 {
            let start = self.last_ready_at.unwrap_or(tick).max(tick);
            self.last_ready_at = Some(start.saturating_add(u64::from(added) * COMPOST_TICKS));
        }
        Ok(count)
    }

    pub(crate) fn take(&mut self, batches: u16) {
        // Whole stalks, half-value bran and seeds divide the batch exactly when
        // drawn in descending order. Leftovers stay as their original item stacks.
        let mut due = batches * BATCH_UNITS;
        // A later load cannot replace material that had already finished fermenting.
        let mut available = 0;
        let end = self
            .inputs
            .iter()
            .position(|slot| {
                if let Some(stack) = slot {
                    available += stack.count * compost_units(stack.item);
                }
                available >= due
            })
            .expect("ready compost is backed by real inputs");
        let batch = &mut self.inputs[..=end];
        batch.sort_by_key(|entry| {
            std::cmp::Reverse(entry.map_or(0, |stack| compost_units(stack.item)))
        });
        for slot in batch {
            let Some(stack) = *slot else { continue };
            let units = compost_units(stack.item);
            let used = stack.count.min(due / units);
            Stack::take_from(slot, used);
            due -= used * units;
            if due == 0 {
                break;
            }
        }
        debug_assert_eq!(due, 0);
        self.inputs.retain(Option::is_some);
        if self.batches() == 0 {
            self.last_ready_at = None;
        }
    }

    fn valid(&self) -> bool {
        self.inputs.len() <= usize::from(COMPOST_CAPACITY)
            && self
                .contents()
                .all(|stack| stack.valid() && compost_units(stack.item) != 0)
            && self.count() <= COMPOST_CAPACITY
            && (self.last_ready_at.is_some() == (self.batches() != 0))
    }
}

const COMPOSTABLES: &[Item] = &[
    Item::RottenFood,
    Item::Manure,
    Item::LongStraw,
    Item::CaneFiber,
    Item::GrassFiber,
    Item::T0Leaf,
    Item::Cabbage,
    Item::Carrot,
    Item::Bean,
    Item::SoyPulp,
    Item::PotatoPulp,
    Item::PeanutOilCake,
    Item::WheatChaff,
];

fn compost_units(item: Item) -> u16 {
    match item {
        Item::WheatBran => UNITS_PER_STRAW / 2,
        Item::Seeds => 1,
        _ if COMPOSTABLES.contains(&item) => UNITS_PER_STRAW,
        _ => 0,
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MixOrder {
    #[default]
    Fertilizer,
    CommonBrick,
    RefractoryBrick,
    PavingBrick,
    LimeMortar,
}

impl MixOrder {
    fn is_fertilizer(&self) -> bool {
        *self == Self::Fertilizer
    }

    fn brick(self) -> Option<BrickKind> {
        match self {
            Self::Fertilizer | Self::LimeMortar => None,
            Self::CommonBrick => Some(BrickKind::Common),
            Self::RefractoryBrick => Some(BrickKind::Refractory),
            Self::PavingBrick => Some(BrickKind::Paving),
        }
    }

    fn masonry(self) -> Option<([(Item, u8); 2], Stack)> {
        if let Some(kind) = self.brick() {
            Some((
                [
                    (Item::SievedClay, BrickKind::CLAY_PER_BATCH),
                    (kind.aggregate(), kind.aggregate_count()),
                ],
                kind.wet_batch(),
            ))
        } else if self == Self::LimeMortar {
            Some((
                [(Item::SlakedLime, 1), (Item::SievedSand, 2)],
                Stack::new(Item::LimeMortar, 2),
            ))
        } else {
            None
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fertilizer => "母液",
            Self::CommonBrick => "普通砖泥",
            Self::RefractoryBrick => "耐热砖泥",
            Self::PavingBrick => "铺地砖泥",
            Self::LimeMortar => "石灰砂浆",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Mixer {
    pub at: BlockPosition,
    pub compost: u8,
    pub water: u16,
    pub mother: u16,
    progress: u16,
    active: bool,
    #[serde(default, skip_serializing_if = "MixOrder::is_fertilizer")]
    pub order: MixOrder,
    #[serde(default, skip_serializing_if = "MasonryInputs::empty")]
    masonry: MasonryInputs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<Stack>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
struct MasonryInputs {
    clay: u8,
    sand: u8,
    #[serde(default)]
    pebbles: u8,
    #[serde(alias = "fired")]
    ceramic: u8,
    #[serde(default, skip_serializing_if = "zero_lime")]
    lime: u8,
}

fn zero_lime(amount: &u8) -> bool {
    *amount == 0
}

impl MasonryInputs {
    fn empty(&self) -> bool {
        *self == Self::default()
    }

    fn count(self, item: Item) -> u8 {
        match item {
            Item::SievedClay => self.clay,
            Item::SievedSand => self.sand,
            Item::Pebble => self.pebbles,
            Item::CrushedCeramic => self.ceramic,
            Item::SlakedLime => self.lime,
            _ => 0,
        }
    }

    fn stock(&mut self, item: Item) -> Option<&mut u8> {
        Some(match item {
            Item::SievedClay => &mut self.clay,
            Item::SievedSand => &mut self.sand,
            Item::Pebble => &mut self.pebbles,
            Item::CrushedCeramic => &mut self.ceramic,
            Item::SlakedLime => &mut self.lime,
            _ => return None,
        })
    }
}

impl Mixer {
    pub(crate) fn runs(&self) -> bool {
        self.active
    }

    pub(crate) fn cycle_order(&mut self) -> Result<MixOrder, &'static str> {
        if self.active {
            return Err("搅拌工单完成后才能切换");
        }
        if self.product.is_some() || self.mother != 0 {
            return Err("先取出固体成品或排空机内母液");
        }
        self.order = match self.order {
            MixOrder::Fertilizer => MixOrder::CommonBrick,
            MixOrder::CommonBrick => MixOrder::RefractoryBrick,
            MixOrder::RefractoryBrick => MixOrder::PavingBrick,
            MixOrder::PavingBrick => MixOrder::LimeMortar,
            MixOrder::LimeMortar => MixOrder::Fertilizer,
        };
        Ok(self.order)
    }

    pub(crate) fn load(&mut self, item: Item) -> Result<(), &'static str> {
        let stock = if self.order.is_fertilizer() && item == Item::RawCompost {
            Some(&mut self.compost)
        } else if self
            .order
            .masonry()
            .is_some_and(|(inputs, _)| inputs.iter().any(|&(input, _)| input == item))
        {
            self.masonry.stock(item)
        } else {
            None
        }
        .ok_or("此物品与当前搅拌工单不符")?;
        let capacity = if item == Item::SievedClay {
            CLAY_RESERVE
        } else {
            INPUT_RESERVE
        };
        if *stock == capacity {
            return Err("该格已装满");
        }
        *stock += 1;
        Ok(())
    }

    pub(crate) fn solid_inputs(self) -> Option<[(Item, u8); 2]> {
        let (inputs, _) = self.order.masonry()?;
        Some(inputs.map(|(item, _)| (item, self.masonry.count(item))))
    }

    pub(crate) fn fraction(self) -> f32 {
        f32::from(self.progress) / f32::from(MIX_TICKS * u16::from(RATED_WHEEL_FLOW))
    }

    fn ready(self) -> Result<(), &'static str> {
        if self.water < MIX_WATER {
            return Err("搅拌机缺清水");
        }
        if let Some((inputs, _)) = self.order.masonry() {
            if self.product.is_some() {
                return Err("请先领取出料");
            }
            if inputs
                .into_iter()
                .any(|(item, count)| self.masonry.count(item) < count)
            {
                return Err("当前配方的固体原料不足");
            }
        } else {
            if self.compost == 0 {
                return Err("先放一份原肥");
            }
            if MIX_CAPACITY - self.mother < MIX_WATER {
                return Err("先把成品肥液接入木缸");
            }
        }
        Ok(())
    }

    pub(crate) fn start(&mut self) -> Result<(), &'static str> {
        if self.active {
            return Err("搅拌机已有工单");
        }
        self.ready()?;
        self.active = true;
        Ok(())
    }

    fn advance(&mut self, power: u8) {
        if !self.active || self.ready().is_err() {
            return;
        }
        self.progress += u16::from(power);
        if self.progress < MIX_TICKS * u16::from(RATED_WHEEL_FLOW) {
            return;
        }
        self.water -= MIX_WATER;
        if let Some((inputs, output)) = self.order.masonry() {
            for (item, count) in inputs {
                *self.masonry.stock(item).expect("registered masonry input") -= count;
            }
            self.product = Some(output);
        } else {
            self.compost -= 1;
            self.mother += MIX_WATER;
        }
        self.progress = 0;
        self.active = false;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Vat {
    pub at: BlockPosition,
    // Hundredths of a unit. Reserved liquid stays in the vat until harvest.
    pub mother: u16,
    #[serde(default)]
    reserved: u16,
}

impl Vat {
    pub(crate) fn available(self) -> u16 {
        self.mother - self.reserved
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
struct Dose {
    soil: BlockPosition,
    received: u16,
    // A share from a dismantled vat is already committed to this crop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<BlockPosition>,
}

pub(super) struct DoseRequest {
    soil: BlockPosition,
    requested: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
struct ValveMix {
    at: BlockPosition,
    percent: u8,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Mixing {
    composters: Vec<Composter>,
    mixers: Vec<Mixer>,
    vats: Vec<Vat>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    settings: Vec<ValveMix>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    doses: Vec<Dose>,
}

impl Mixing {
    #[cfg(test)]
    pub(crate) fn with_field_reservations(
        at: BlockPosition,
        mother: u16,
        soils: Vec<BlockPosition>,
    ) -> Self {
        let reserved = FULL_DOSE * soils.len() as u16;
        assert!(mother >= reserved);
        Self {
            vats: vec![Vat {
                at,
                mother,
                reserved,
            }],
            doses: soils
                .into_iter()
                .map(|soil| Dose {
                    soil,
                    received: FULL_DOSE,
                    source: Some(at),
                })
                .collect(),
            ..Self::default()
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.composters.is_empty()
            && self.mixers.is_empty()
            && self.vats.is_empty()
            && self.settings.is_empty()
            && self.doses.is_empty()
    }

    pub(crate) fn place(&mut self, at: BlockPosition, state: BlockState) {
        if state == COMPOST_BIN {
            if let Err(index) = self.composters.binary_search_by_key(&at, |stock| stock.at) {
                self.composters.insert(
                    index,
                    Composter {
                        at,
                        inputs: Vec::new(),
                        last_ready_at: None,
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
                        order: MixOrder::default(),
                        masonry: MasonryInputs::default(),
                        product: None,
                    },
                );
            }
        } else if state == FERTILIZER_VAT {
            self.place_vat(at, 0);
        }
    }

    pub(crate) fn place_vat(&mut self, at: BlockPosition, mother: u16) {
        if let Err(index) = self.vats.binary_search_by_key(&at, |stock| stock.at) {
            self.vats.insert(
                index,
                Vat {
                    at,
                    mother,
                    reserved: 0,
                },
            );
        }
    }

    pub(crate) fn filled_composters(&self) -> impl Iterator<Item = &Composter> + '_ {
        self.composters
            .iter()
            .filter(|bin| bin.contents().next().is_some())
    }

    pub(crate) fn composter(&self, at: BlockPosition) -> Option<&Composter> {
        self.composters
            .binary_search_by_key(&at, |stock| stock.at)
            .ok()
            .map(|index| &self.composters[index])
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

    pub(crate) fn valve_percent(&self, at: BlockPosition) -> u8 {
        self.settings
            .binary_search_by_key(&at, |setting| setting.at)
            .map_or(0, |index| self.settings[index].percent)
    }

    pub(crate) fn cycle_ratio(&mut self, at: BlockPosition) -> u8 {
        match self
            .settings
            .binary_search_by_key(&at, |setting| setting.at)
        {
            Ok(index) => {
                let current = self.settings[index].percent;
                if let Some(&next) = VALVE_RATIOS.iter().find(|&&candidate| candidate > current) {
                    self.settings[index].percent = next;
                    next
                } else {
                    self.settings.remove(index);
                    0
                }
            }
            Err(index) => {
                self.settings.insert(
                    index,
                    ValveMix {
                        at,
                        percent: VALVE_RATIOS[1],
                    },
                );
                VALVE_RATIOS[1]
            }
        }
    }

    pub(crate) fn metering_enabled(&self) -> bool {
        !self.settings.is_empty()
    }

    pub(crate) fn soil_dose(&self, soil: BlockPosition) -> u16 {
        self.doses
            .binary_search_by_key(&soil, |dose| dose.soil)
            .map_or(0, |index| self.doses[index].received)
    }

    pub(crate) fn clear_dose(&mut self, soil: BlockPosition) {
        self.settle_dose(soil, false);
    }

    pub(crate) fn harvest_dose(&mut self, soil: BlockPosition) -> u16 {
        self.settle_dose(soil, true)
    }

    fn settle_dose(&mut self, soil: BlockPosition, harvested: bool) -> u16 {
        let Ok(index) = self.doses.binary_search_by_key(&soil, |dose| dose.soil) else {
            return 0;
        };
        let dose = self.doses.remove(index);
        if let Some(at) = dose.source
            && let Ok(index) = self.vats.binary_search_by_key(&at, |vat| vat.at)
        {
            let vat = &mut self.vats[index];
            vat.reserved -= dose.received;
            if harvested {
                vat.mother -= dose.received;
            }
        }
        dose.received
    }

    pub(super) fn dose_request(
        &self,
        world: &World<DenseSection>,
        soil: BlockPosition,
        percent: u8,
    ) -> Option<DoseRequest> {
        let requested = share_for_ratio(percent);
        if requested == 0 || self.soil_dose(soil) != 0 {
            return None;
        }
        let crop = world.block(soil.checked_offset([0, 1, 0])?)?;
        let (kind, _) = crate::crop::crop_stage_for_block(crop)?;
        if !crate::is_cultivated_crop(crop)
            || crate::is_ripe_crop(crop)
            || (kind.requires_adjacent_water()
                && !crate::survival::has_adjacent_crop_water(world, soil))
        {
            return None;
        }
        Some(DoseRequest { soil, requested })
    }

    pub(super) fn dose_zone(
        &mut self,
        at: BlockPosition,
        requests: Vec<DoseRequest>,
    ) -> Option<BlockPosition> {
        let index = self.vats.binary_search_by_key(&at, |vat| vat.at).ok()?;
        let vat = &mut self.vats[index];
        let mut first = None;
        for request in requests {
            if request.requested > vat.available() {
                continue;
            }
            if let Err(index) = self
                .doses
                .binary_search_by_key(&request.soil, |dose| dose.soil)
            {
                vat.reserved += request.requested;
                self.doses.insert(
                    index,
                    Dose {
                        soil: request.soil,
                        received: request.requested,
                        source: Some(at),
                    },
                );
                first.get_or_insert(request.soil);
            }
        }
        first
    }

    fn dose_ledger_valid(&self, world: &World<DenseSection>) -> bool {
        let mut totals = vec![0_u32; self.vats.len()];
        for dose in &self.doses {
            if !(1..=FULL_DOSE).contains(&dose.received)
                || world
                    .block(dose.soil)
                    .is_some_and(|state| !crate::content::is_farmland(state))
            {
                return false;
            }
            if let Some(at) = dose.source {
                let Ok(index) = self.vats.binary_search_by_key(&at, |vat| vat.at) else {
                    return false;
                };
                if ![LIQUID_UNIT, 2 * LIQUID_UNIT, FULL_DOSE].contains(&dose.received) {
                    return false;
                }
                totals[index] += u32::from(dose.received);
            }
        }
        self.vats
            .iter()
            .zip(totals)
            .all(|(vat, reserved)| u32::from(vat.reserved) == reserved)
    }

    pub(crate) fn valid(&self, world: &World<DenseSection>) -> bool {
        self.composters
            .windows(2)
            .all(|pair| pair[0].at < pair[1].at)
            && self.mixers.windows(2).all(|pair| pair[0].at < pair[1].at)
            && self.vats.windows(2).all(|pair| pair[0].at < pair[1].at)
            && self.composters.iter().all(|bin| {
                world.block(bin.at).is_none_or(|state| state == COMPOST_BIN) && bin.valid()
            })
            && self.mixers.iter().all(|mixer| {
                world
                    .block(mixer.at)
                    .is_none_or(|state| mixer_facing(state).is_some())
                    && mixer.compost <= INPUT_RESERVE
                    && mixer.masonry.clay <= CLAY_RESERVE
                    && mixer.masonry.sand <= INPUT_RESERVE
                    && mixer.masonry.pebbles <= INPUT_RESERVE
                    && mixer.masonry.ceramic <= INPUT_RESERVE
                    && mixer.masonry.lime <= INPUT_RESERVE
                    && mixer.product.is_none_or(|stack| {
                        matches!(stack.item, Item::BrickMud | Item::LimeMortar)
                            && stack.count <= u16::from(crate::brickwork::MOLD_SIZE)
                            && stack.valid()
                    })
                    && (!mixer.active || mixer.ready().is_ok())
                    && mixer.water <= MIX_CAPACITY
                    && mixer.mother <= MIX_CAPACITY
                    && mixer.progress < MIX_TICKS * u16::from(RATED_WHEEL_FLOW)
                    && (mixer.active || mixer.progress == 0)
            })
            && self.vats.iter().all(|vat| {
                world
                    .block(vat.at)
                    .is_none_or(|state| state == FERTILIZER_VAT)
                    && vat.reserved <= vat.mother
                    && vat.mother <= VAT_CAPACITY * LIQUID_UNIT
            })
            && self.settings.windows(2).all(|pair| pair[0].at < pair[1].at)
            && self.settings.iter().all(|setting| {
                VALVE_RATIOS[1..].contains(&setting.percent)
                    && world
                        .block(setting.at)
                        .is_none_or(|state| super::irrigation::toggled_valve(state).is_some())
            })
            && self
                .doses
                .windows(2)
                .all(|pair| pair[0].soil < pair[1].soil)
            && self.dose_ledger_valid(world)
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
        if let Ok(index) = self
            .settings
            .binary_search_by_key(&at, |setting| setting.at)
        {
            self.settings.remove(index);
        }
        if let Ok(index) = self.composters.binary_search_by_key(&at, |stock| stock.at) {
            let stock = self.composters.remove(index);
            saved.extend(stock.inputs.into_iter().flatten());
        }
        if let Ok(index) = self.mixers.binary_search_by_key(&at, |stock| stock.at) {
            let stock = self.mixers.remove(index);
            saved.extend(stock.product);
            for (item, count) in [
                (Item::RawCompost, stock.compost),
                (Item::SievedClay, stock.masonry.clay),
                (Item::SievedSand, stock.masonry.sand),
                (Item::Pebble, stock.masonry.pebbles),
                (Item::CrushedCeramic, stock.masonry.ceramic),
                (Item::SlakedLime, stock.masonry.lime),
            ] {
                if count != 0 {
                    saved.push(Stack::new(item, u16::from(count)));
                }
            }
        }
        if let Ok(index) = self.vats.binary_search_by_key(&at, |stock| stock.at) {
            self.vats.remove(index);
            for dose in &mut self.doses {
                if dose.source == Some(at) {
                    dose.source = None;
                }
            }
        }
        saved
    }

    pub(crate) fn tick(
        &mut self,
        world: &World<DenseSection>,
        irrigation: &mut Irrigation,
    ) -> Option<BlockPosition> {
        let mut delivered = None;
        for mixer in &mut self.mixers {
            let Some(facing) = world.block(mixer.at).and_then(mixer_facing) else {
                continue;
            };
            if mixer.runs() {
                mixer.advance(power_for_load(
                    world,
                    mixer.at,
                    &irrigation.buckets,
                    &irrigation.routed_wheels,
                ));
            }
            if mixer.mother == 0 {
                continue;
            }
            if let Some((at, limit)) = irrigation.fertilizer_inlet(world, mixer.at, facing.front())
                && vat_controller(world, at) == Some(at)
                && let Ok(index) = self.vats.binary_search_by_key(&at, |stock| stock.at)
            {
                let vat = &mut self.vats[index];
                let remaining = VAT_CAPACITY * LIQUID_UNIT - vat.mother;
                let accepted = (remaining / LIQUID_UNIT).min(mixer.mother).min(limit);
                if accepted != 0 {
                    mixer.mother -= accepted;
                    vat.mother += accepted * LIQUID_UNIT;
                    delivered.get_or_insert(at);
                }
            }
        }
        delivered
    }
}

pub(super) fn guide(entries: &mut Vec<Entry>) {
    for (title, ingredients) in [
        ("堆制原肥", COMPOSTABLES),
        ("用麦麸堆肥", &[Item::WheatBran][..]),
        ("用种子堆肥", &[Item::Seeds][..]),
    ] {
        let mut compost = Entry::from_rule(
            Method::Processing,
            title,
            "farmstead/mixing.rs",
            vec![
                Part::one(Role::Station, Item::CompostBin, 1),
                Part::options(
                    Role::Input,
                    ingredients,
                    BATCH_UNITS / compost_units(ingredients[0]),
                ),
                Part::one(Role::Product, Item::RawCompost, 1),
            ],
        );
        compost.note = "手持余料右键整叠投入，最多存 64 件。两份小麦麸皮或八粒种子相当于一份长秆。每凑四份开始堆肥，剩料留箱，完成后空手取原肥。";
        compost.ticks = Some(COMPOST_TICKS as u16);
        entries.push(compost);
    }
    let mut mother = Entry::from_rule(
        Method::Processing,
        "水力搅拌肥液",
        "farmstead/mixing.rs",
        vec![
            Part::one(Role::Station, Item::WaterMixer, 1),
            Part::one(Role::Station, Item::WoodenWaterwheel, 1),
            Part::one(Role::Station, Item::ShortAxle, 1),
            Part::one(Role::Station, Item::FertilizerVat, 1),
            Part::options(
                Role::Station,
                &[Item::WoodenWaterPipe, Item::WideWoodenWaterPipe],
                0,
            ),
            Part::one(Role::Input, Item::RawCompost, 1),
        ],
    );
    mother.note = "水力搅拌机背面接清水，短轴接木水轮。前面的出液口直连或经水平木水管接肥液木缸正面左下方。用机内存水和原肥开工，空手右键启动，断力保留进度。";
    mother.phases.push(Phase::FertilizerMix {
        units: MIX_WATER,
        rated_ticks: MIX_TICKS,
    });
    entries.push(mother);
    for order in [
        MixOrder::CommonBrick,
        MixOrder::RefractoryBrick,
        MixOrder::PavingBrick,
    ] {
        let kind = order.brick().expect("masonry order");
        let title = match kind {
            BrickKind::Common => "水力搅拌普通砖泥",
            BrickKind::Refractory => "水力搅拌耐热砖泥",
            BrickKind::Paving => "水力搅拌铺地砖泥",
        };
        let mut entry = Entry::from_rule(
            Method::Processing,
            title,
            "farmstead/mixing.rs",
            vec![
                Part::one(Role::Station, Item::WaterMixer, 1),
                Part::one(Role::Station, Item::WoodenWaterwheel, 1),
                Part::one(Role::Station, Item::ShortAxle, 1),
                Part::one(
                    Role::Input,
                    Item::SievedClay,
                    u16::from(BrickKind::CLAY_PER_BATCH),
                ),
                Part::one(
                    Role::Input,
                    kind.aggregate(),
                    u16::from(kind.aggregate_count()),
                ),
                Part::one(Role::Product, Item::BrickMud, kind.wet_batch().count),
            ],
        );
        entry.ticks = Some(MIX_TICKS);
        entry.note = "空手蹲下右键切换砖泥配方。投料后从管路接入十份清水，用短轴供力，再空手右键启动。完成后空手取砖泥。";
        entries.push(entry);
    }
    let (inputs, output) = MixOrder::LimeMortar.masonry().expect("mortar recipe");
    let mut mortar = Entry::from_rule(
        Method::Processing,
        "水力搅拌石灰砂浆",
        "farmstead/mixing.rs",
        vec![
            Part::one(Role::Station, Item::WaterMixer, 1),
            Part::one(Role::Station, Item::ShortAxle, 1),
            Part::one(Role::Input, inputs[0].0, u16::from(inputs[0].1)),
            Part::one(Role::Input, inputs[1].0, u16::from(inputs[1].1)),
            Part::one(Role::Product, output.item, output.count),
        ],
    );
    mortar.ticks = Some(MIX_TICKS);
    mortar.note = "从管路接入十份清水。搅拌好的砂浆可用于砌砖。";
    entries.push(mortar);
    let mut tank = Entry::from_rule(
        Method::Processing,
        "安装肥液木缸",
        "farmstead/mixing.rs",
        vec![Part::one(Role::Station, Item::FertilizerVat, 1)],
    );
    tank.note = "放在 2×2 的实心地面上，上方留两格。正面朝北，从正面左下方接入母液。拆缸时可用母液随木缸带走，作物保留已预留的份额。";
    entries.push(tank);
    let mut dose = Entry::from_rule(
        Method::Processing,
        "给耕地分区施肥",
        "farmstead/irrigation.rs",
        vec![
            Part::one(Role::Station, Item::FertilizerVat, 1),
            Part::one(Role::Station, Item::WoodenWaterValve, 1),
            Part::one(Role::Station, Item::WoodenSprinkler, 1),
        ],
    );
    dose.note = "把肥液木缸接在木水阀上游。空手蹲下右键切换 5%、10%、20% 或清水。生长中的作物首次实际受水时按档预留 1、2、4 份母液，收割才扣除。余额不足先浇清水。三档增收一份主产物的概率为 50%、75%、100%。";
    entries.push(dose);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AIR, SectionPosition,
        content::{
            CROP, FARMLAND, RIPE_CROP, STRAWBERRY_CROP, WOODEN_SPRINKLER, WOODEN_WATER_JUNCTION,
            WOODEN_WATER_PIPE, WOODEN_WATER_TANK, WOODEN_WATER_VALVE_OPEN_Z, WOODEN_WATER_VALVE_Z,
        },
        farmstead::RoutedWheel,
    };

    #[test]
    fn bulk_compost_preserves_oldest_input_and_restarts_after_an_idle_gap() {
        let mut mixes = Mixing::default();
        mixes.place(ROOT, COMPOST_BIN);
        let bin = mixes.composter_mut(ROOT).unwrap();
        assert_eq!(bin.add(Stack::new(Item::Seeds, 32), 0), Ok(32));
        assert_eq!(
            bin.add(Stack::new(Item::LongStraw, 64), 5 * COMPOST_TICKS),
            Ok(32)
        );
        assert_eq!(bin.ready_count(5 * COMPOST_TICKS), 1);
        assert!(
            bin.add(Stack::new(Item::LongStraw, 1), 5 * COMPOST_TICKS)
                .is_err()
        );
        bin.take(1);
        assert_eq!(
            bin.contents().collect::<Vec<_>>(),
            [Stack::new(Item::LongStraw, 32)]
        );
        assert_eq!(bin.ready_count(6 * COMPOST_TICKS - 1), 0);
        assert_eq!(bin.ready_count(6 * COMPOST_TICKS), 1);
        assert_eq!(bin.ready_count(13 * COMPOST_TICKS), 8);
        bin.take(8);
        assert!(bin.next_ready().is_none() && bin.valid());
    }

    // A horizontal main at z=7. Each (x, sign) branch feeds a 3x3 plot to
    // its north or south. The far end can also have a second clean-water tank.
    const ROOT: BlockPosition = BlockPosition([1, 4, 8]);
    const TANK: BlockPosition = BlockPosition([1, 5, 7]);
    const VALVE: BlockPosition = BlockPosition([4, 4, 6]);

    fn fields(branches: &[(i32, i32)]) -> (World<DenseSection>, Irrigation, Mixing) {
        use crate::content::WIDE_WATER_PIPE;
        let mut world = World::new([SectionPosition::new([0; 3]).unwrap()]);
        let mut irrigation = Irrigation::default();
        let mut mixes = Mixing::default();
        let mut edits = vat_edits(ROOT).unwrap().to_vec();
        mixes.place(ROOT, FERTILIZER_VAT);
        let mut place = |position, state| edits.push(BlockEdit { position, state });
        place(TANK, WOODEN_WATER_TANK);
        irrigation.place_tank(TANK);
        irrigation.tank_mut(TANK).unwrap().amount = super::super::irrigation::TANK_CAPACITY;
        place(BlockPosition([1, 4, 7]), WOODEN_WATER_JUNCTION);
        for x in 2..=branches.last().unwrap().0 {
            let junction = BlockPosition([x, 4, 7]);
            let Some(&(_, dz)) = branches.iter().find(|&&(branch, _)| branch == x) else {
                place(junction, WIDE_WATER_PIPE);
                continue;
            };
            let (tee, head) = if dz < 0 { (2, 3) } else { (0, 1) };
            place(junction, WOODEN_WATER_JUNCTION + tee);
            place(BlockPosition([x, 4, 7 + dz]), WOODEN_WATER_VALVE_OPEN_Z);
            let nozzle_z = 7 + 2 * dz;
            place(BlockPosition([x, 4, nozzle_z]), WOODEN_SPRINKLER + head);
            for i in 0..9 {
                let x = x + i / 3 - 1;
                let z = nozzle_z + i % 3 - 1;
                place(BlockPosition([x, 1, z]), FARMLAND);
                place(
                    BlockPosition([x, 2, z]),
                    if i < 4 { CROP } else { STRAWBERRY_CROP },
                );
            }
        }
        world.apply(&edits).unwrap();
        (world, irrigation, mixes)
    }

    #[test]
    fn water_delivers_one_unit_per_plot_and_reserves_fertilizer_once() {
        for (turns, share) in [(0, 0), (1, 100), (2, 200), (3, FULL_DOSE)] {
            let (world, mut irrigation, mut mixes) = fields(&[(4, -1)]);
            let stock = 4000;
            mixes.vats[0].mother = stock;
            let mut troughs = crate::husbandry::Troughs::default();
            for _ in 0..turns {
                mixes.cycle_ratio(VALVE);
            }
            let water_before = irrigation.tank(TANK).unwrap().amount;
            let delivery = irrigation.pulse(&world, &mut troughs, &mut mixes);
            assert_eq!(delivery.fertilized.is_some(), share != 0);
            for _ in 1..20 {
                assert_eq!(
                    irrigation
                        .pulse(&world, &mut troughs, &mut mixes)
                        .fertilized,
                    None
                );
            }
            assert_eq!(irrigation.irrigated.len(), 9);
            let plots = irrigation.irrigated.clone();
            assert!(plots.iter().all(|&soil| mixes.soil_dose(soil) == share));
            assert_eq!(mixes.vat(ROOT).unwrap().mother, stock);
            assert_eq!(mixes.vat(ROOT).unwrap().available(), stock - 9 * share);
            assert_eq!(irrigation.tank(TANK).unwrap().amount, water_before - 180);
            for soil in plots {
                assert_eq!(mixes.harvest_dose(soil), share);
                assert_eq!(mixes.harvest_dose(soil), 0);
            }
            assert_eq!(mixes.vat(ROOT).unwrap().mother, stock - 9 * share);
            assert!(mixes.valid(&world));
        }
    }

    #[test]
    fn wheat_and_tomatoes_share_one_reservoir_and_settle_when_harvested() {
        let (mut world, mut irrigation, mut mixes) = fields(&[(4, -1), (9, 1)]);
        let other = BlockPosition([9, 5, 7]);
        let second_valve = BlockPosition([9, 4, 8]);
        world
            .apply(&[BlockEdit {
                position: other,
                state: WOODEN_WATER_TANK,
            }])
            .unwrap();
        irrigation.place_tank(other);
        irrigation.tank_mut(other).unwrap().amount = 400;
        let grain: Vec<_> = (3..=5)
            .flat_map(|x| (4..=6).map(move |z| BlockPosition([x, 1, z])))
            .collect();
        let fruit: Vec<_> = (8..=10)
            .flat_map(|x| (8..=10).map(move |z| BlockPosition([x, 1, z])))
            .collect();
        let edits: Vec<_> = grain
            .iter()
            .map(|at| BlockEdit {
                position: at.checked_offset([0, 1, 0]).unwrap(),
                state: CROP,
            })
            .chain(fruit.iter().map(|at| BlockEdit {
                position: at.checked_offset([0, 1, 0]).unwrap(),
                state: crate::content::TOMATO_CROP,
            }))
            .collect();
        world.apply(&edits).unwrap();
        for valve in [VALVE, second_valve] {
            for _ in 0..3 {
                mixes.cycle_ratio(valve);
            }
        }
        let mut troughs = crate::husbandry::Troughs::default();
        mixes.vats[0].mother = 10000;
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(irrigation.irrigated.len(), 18);
        assert!(
            grain
                .iter()
                .chain(&fruit)
                .all(|&at| mixes.soil_dose(at) == 400)
        );
        let balance = |mixes: &Mixing| {
            let vat = mixes.vat(ROOT).unwrap();
            (vat.mother, vat.reserved, vat.available())
        };
        assert_eq!(balance(&mixes), (10000, 7200, 2800));
        world
            .apply(&[BlockEdit {
                position: VALVE,
                state: WOODEN_WATER_VALVE_Z,
            }])
            .unwrap();
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(balance(&mixes), (10000, 7200, 2800));
        for at in grain {
            assert_eq!(mixes.harvest_dose(at), 400);
        }
        assert_eq!(balance(&mixes), (6400, 3600, 2800));
        for at in fruit {
            assert_eq!(mixes.harvest_dose(at), 400);
        }
        assert_eq!(balance(&mixes), (2800, 0, 2800));
        assert!(mixes.valid(&world));
    }

    #[test]
    fn empty_and_ripe_plots_keep_stock_and_switching_the_ratio_cannot_top_up() {
        let (mut world, mut irrigation, mut mixes) = fields(&[(4, -1)]);
        let plot = BlockPosition([4, 1, 5]);
        let plant = plot.checked_offset([0, 1, 0]).unwrap();
        let mut troughs = crate::husbandry::Troughs::default();
        let others: Vec<_> = (3..=5)
            .flat_map(|x| (4..=6).map(move |z| BlockPosition([x, 2, z])))
            .filter(|&at| at != plant)
            .map(|position| BlockEdit {
                position,
                state: AIR,
            })
            .collect();
        world.apply(&others).unwrap();
        mixes.vats[0].mother = 1000;
        mixes.cycle_ratio(VALVE);
        world
            .apply(&[BlockEdit {
                position: plant,
                state: RIPE_CROP,
            }])
            .unwrap();
        assert_eq!(
            irrigation
                .pulse(&world, &mut troughs, &mut mixes)
                .fertilized,
            None
        );
        assert_eq!(mixes.vat(ROOT).unwrap().available(), 1000);
        world
            .apply(&[BlockEdit {
                position: plant,
                state: CROP,
            }])
            .unwrap();
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(mixes.soil_dose(plot), 100);
        assert_eq!(mixes.cycle_ratio(VALVE), 10);
        assert_eq!(mixes.cycle_ratio(VALVE), 20);
        irrigation.reset_after_world_restore();
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(mixes.soil_dose(plot), 100);
        mixes.clear_dose(plot);
        assert_eq!(mixes.vat(ROOT).unwrap().available(), 1000);
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(mixes.soil_dose(plot), 400);
        assert!(mixes.valid(&world));
    }

    #[test]
    fn overlapping_heads_reserve_only_full_shares_for_unique_watered_crops() {
        let (world, mut irrigation, mut mixes) = fields(&[(4, -1), (6, -1)]);
        let mut troughs = crate::husbandry::Troughs::default();
        mixes.vats[0].mother = 1050;
        mixes.cycle_ratio(VALVE);
        mixes.cycle_ratio(BlockPosition([6, 4, 6]));
        irrigation.tank_mut(TANK).unwrap().amount = 3;
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(irrigation.irrigated.len(), 3);
        assert_eq!(mixes.doses.len(), 3);
        assert_eq!(mixes.vat(ROOT).unwrap().available(), 750);
        irrigation.tank_mut(TANK).unwrap().amount = 300;
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(irrigation.irrigated.len(), 15);
        assert_eq!(mixes.doses.len(), 10);
        assert!(mixes.doses.iter().all(|dose| dose.received == 100));
        assert_eq!(mixes.vat(ROOT).unwrap().mother, 1050);
        assert_eq!(mixes.vat(ROOT).unwrap().available(), 50);
        assert!(mixes.valid(&world));
    }

    #[test]
    fn moving_a_vat_keeps_only_unreserved_liquid_and_invalid_ledgers_are_rejected() {
        let (world, _, mut mixes) = fields(&[(4, -1)]);
        let soil = BlockPosition([4, 1, 5]);
        let other = BlockPosition([3, 1, 5]);
        mixes.vats[0].mother = 800;
        let request = mixes.dose_request(&world, soil, 20).unwrap();
        let request_other = mixes.dose_request(&world, other, 10).unwrap();
        assert_eq!(
            mixes.dose_zone(ROOT, vec![request, request_other]),
            Some(soil)
        );
        assert_eq!(mixes.vat(ROOT).unwrap().available(), 200);
        assert!(mixes.valid(&world));
        mixes.vats[0].reserved -= 1;
        assert!(!mixes.valid(&world));
        mixes.vats[0].reserved += 1;
        let portable = mixes.vat(ROOT).unwrap().available();
        mixes.teardown(ROOT);
        mixes.place_vat(ROOT, portable);
        assert_eq!(mixes.harvest_dose(soil), 400);
        mixes.clear_dose(other);
        assert_eq!(mixes.vat(ROOT).unwrap().mother, portable);
        assert_eq!(mixes.vat(ROOT).unwrap().available(), 200);
        assert!(mixes.valid(&world));
    }

    #[test]
    fn a_powered_mixer_and_one_vat_feed_two_zones_with_metered_water() {
        let at = |x, y, z| BlockPosition([x, y, z]);
        let mut world = World::new([SectionPosition::new([0; 3]).unwrap()]);
        let mut irrigation = Irrigation::default();
        let mut mixes = Mixing::default();
        let mut troughs = crate::husbandry::Troughs::default();
        let root = at(8, 4, 7);
        let mixer = at(8, 4, 5);
        let front_tee = at(8, 4, 6);
        let feed = at(8, 4, 4);
        let tank = at(8, 5, 6);
        let left = at(10, 4, 5);
        let right = at(10, 4, 7);
        let left_soil = at(10, 1, 4);
        let right_soil = at(10, 1, 8);

        world.apply(&vat_edits(root).unwrap()).unwrap();
        mixes.place(root, FERTILIZER_VAT);
        world
            .apply(&[
                BlockEdit {
                    position: mixer,
                    state: WATER_MIXER + 2,
                },
                BlockEdit {
                    position: front_tee,
                    state: WOODEN_WATER_JUNCTION + 3,
                },
                BlockEdit {
                    position: feed,
                    state: WOODEN_WATER_TANK,
                },
                BlockEdit {
                    position: tank,
                    state: WOODEN_WATER_TANK,
                },
                BlockEdit {
                    position: at(9, 4, 6),
                    state: WOODEN_WATER_PIPE,
                },
                BlockEdit {
                    position: at(10, 4, 6),
                    state: WOODEN_WATER_JUNCTION + 1,
                },
                BlockEdit {
                    position: left,
                    state: WOODEN_WATER_VALVE_OPEN_Z,
                },
                BlockEdit {
                    position: right,
                    state: WOODEN_WATER_VALVE_OPEN_Z,
                },
                BlockEdit {
                    position: at(10, 4, 4),
                    state: WOODEN_SPRINKLER + 3,
                },
                BlockEdit {
                    position: at(10, 4, 8),
                    state: WOODEN_SPRINKLER + 1,
                },
                BlockEdit {
                    position: left_soil,
                    state: FARMLAND,
                },
                BlockEdit {
                    position: right_soil,
                    state: FARMLAND,
                },
                BlockEdit {
                    position: left_soil.checked_offset([0, 1, 0]).unwrap(),
                    state: CROP,
                },
                BlockEdit {
                    position: right_soil.checked_offset([0, 1, 0]).unwrap(),
                    state: STRAWBERRY_CROP,
                },
            ])
            .unwrap();
        // Move the feed port out of the part that faces the output. This path is
        // deliberately separate from the circuit serving the sprinklers.
        irrigation.place_tank(feed);
        irrigation.place_tank(tank);
        irrigation.tank_mut(feed).unwrap().amount = 200;
        irrigation.tank_mut(tank).unwrap().amount = 100;
        mixes.place(mixer, WATER_MIXER + 2);
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(mixes.mixer(mixer).unwrap().water, MIX_WATER);

        let composter = at(12, 1, 4);
        world
            .apply(&[BlockEdit {
                position: composter,
                state: COMPOST_BIN,
            }])
            .unwrap();
        mixes.place(composter, COMPOST_BIN);
        let bin = mixes.composter_mut(composter).unwrap();
        assert_eq!(bin.add(Stack::new(Item::CaneFiber, 1), 40), Ok(1));
        assert_eq!(bin.add(Stack::new(Item::LongStraw, 3), 40), Ok(3));
        assert_eq!(bin.ready_count(39 + COMPOST_TICKS), 0);
        assert_eq!(bin.ready_count(40 + COMPOST_TICKS), 1);
        bin.take(1);

        let work = mixes.mixer_mut(mixer).unwrap();
        work.compost = 1;
        work.start().unwrap();

        let wheel = at(6, 4, 5);
        let mut edits = crate::farmstead::WATERWHEEL
            .blueprint()
            .cells()
            .map(|(offset, state)| BlockEdit {
                position: wheel.checked_offset(offset).unwrap(),
                state,
            })
            .collect::<Vec<_>>();
        edits.push(BlockEdit {
            position: at(7, 4, 5),
            state: crate::content::SHORT_AXLE,
        });
        world.apply(&edits).unwrap();
        for _ in 0..3 {
            assert_eq!(mixes.tick(&world, &mut irrigation), None);
        }
        assert_eq!(mixes.mixer(mixer).unwrap().progress, 0);

        irrigation.routed_wheels.insert(
            wheel,
            RoutedWheel {
                direction: 1,
                flow: RATED_WHEEL_FLOW,
            },
        );
        for _ in 0..MIX_TICKS - 1 {
            assert_eq!(mixes.tick(&world, &mut irrigation), None);
        }
        assert_eq!(vat_controller(&world, root), Some(root));
        assert_eq!(
            irrigation.fertilizer_inlet(&world, mixer, [0, 0, 1]),
            Some((root, 12))
        );
        assert_eq!(mixes.tick(&world, &mut irrigation), Some(root));
        assert_eq!(mixes.vat(root).unwrap().mother, MIX_WATER * LIQUID_UNIT);
        assert_eq!(mixes.mixer(mixer).unwrap().compost, 0);
        assert_eq!(mixes.mixer(mixer).unwrap().water, 0);

        assert_eq!(mixes.cycle_ratio(left), 5);
        assert_eq!(mixes.cycle_ratio(left), 10);
        assert_eq!(mixes.cycle_ratio(left), 20);
        assert_eq!(mixes.cycle_ratio(right), 5);
        let received = irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert!(received.fertilized.is_some());
        assert_eq!(mixes.soil_dose(left_soil), 400);
        assert_eq!(mixes.soil_dose(right_soil), 100);
        assert_eq!(mixes.vat(root).unwrap().mother, 1000);
        assert_eq!(mixes.vat(root).unwrap().available(), 500);
        assert_eq!(irrigation.tank(tank).unwrap().amount, 96);

        world
            .apply(&[BlockEdit {
                position: left,
                state: WOODEN_WATER_VALVE_Z,
            }])
            .unwrap();
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(mixes.soil_dose(left_soil), 400);
        assert_eq!(mixes.soil_dose(right_soil), 100);
        assert_eq!(mixes.harvest_dose(left_soil), 400);
        assert_eq!(mixes.vat(root).unwrap().mother, 600);
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert!(irrigation.irrigated.contains(&right_soil));
        assert_eq!(mixes.soil_dose(right_soil), 100);

        world
            .apply(&[BlockEdit {
                position: tank,
                state: AIR,
            }])
            .unwrap();
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert!(!irrigation.irrigated.contains(&right_soil));
    }
}
