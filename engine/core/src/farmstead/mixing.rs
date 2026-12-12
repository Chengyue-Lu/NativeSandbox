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

const COMPOST_INPUTS: u8 = 4;
const COMPOST_TICKS: u64 = 20 * 60;
const MIX_WATER: u16 = 10;
const MIX_TICKS: u16 = 160;
const MIX_CAPACITY: u16 = 100;
pub(crate) const VAT_CAPACITY: u16 = 400;
pub(crate) const LIQUID_UNIT: u16 = 100;
pub(crate) const FULL_DOSE: u16 = 6 * LIQUID_UNIT;
const VALVE_RATIOS: [u8; 4] = [0, 5, 10, 20];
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

const COMPOSTABLES: &[Item] = &[
    Item::Manure,
    Item::GrassFiber,
    Item::T0Leaf,
    Item::Cabbage,
    Item::Carrot,
    Item::Bean,
    Item::WheatBran,
    Item::SoyPulp,
    Item::PotatoPulp,
    Item::PeanutOilCake,
    Item::WheatChaff,
];

fn compost_input(item: Item) -> bool {
    COMPOSTABLES.contains(&item)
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
            Item::CrushedCeramic => self.ceramic,
            Item::SlakedLime => self.lime,
            _ => 0,
        }
    }

    fn stock(&mut self, item: Item) -> Option<&mut u8> {
        Some(match item {
            Item::SievedClay => &mut self.clay,
            Item::SievedSand => &mut self.sand,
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
    // Mother liquid is metered in hundredths of the base pipe flow unit.
    pub mother: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
struct Dose {
    soil: BlockPosition,
    received: u16,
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
                        order: MixOrder::default(),
                        masonry: MasonryInputs::default(),
                        product: None,
                    },
                );
            }
        } else if state == FERTILIZER_VAT
            && let Err(index) = self.vats.binary_search_by_key(&at, |stock| stock.at)
        {
            self.vats.insert(index, Vat { at, mother: 0 });
        }
    }

    pub(crate) fn filled_composters(&self) -> impl Iterator<Item = Composter> + '_ {
        self.composters
            .iter()
            .copied()
            .filter(|bin| bin.scraps() != 0)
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
        if let Ok(index) = self.doses.binary_search_by_key(&soil, |dose| dose.soil) {
            self.doses.remove(index);
        }
    }

    pub(crate) fn dose_zone(
        &mut self,
        vat: BlockPosition,
        requests: &[(BlockPosition, u16)],
    ) -> u16 {
        let Ok(index) = self.vats.binary_search_by_key(&vat, |tank| tank.at) else {
            return 0;
        };
        let total = requests
            .iter()
            .map(|&(_, amount)| u32::from(amount))
            .sum::<u32>();
        let removed = u32::from(self.vats[index].mother).min(total);
        if removed == 0 {
            return 0;
        }
        self.vats[index].mother -= removed as u16;
        let mut remainder = 0;
        for &(soil, requested) in requests {
            let share = u32::from(requested) * removed + remainder;
            remainder = share % total;
            let received = (share / total) as u16;
            if received == 0 {
                continue;
            }
            match self.doses.binary_search_by_key(&soil, |dose| dose.soil) {
                Ok(index) => self.doses[index].received += received,
                Err(index) => self.doses.insert(index, Dose { soil, received }),
            }
        }
        removed as u16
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
                    && mixer.compost <= INPUT_RESERVE
                    && mixer.masonry.clay <= CLAY_RESERVE
                    && mixer.masonry.sand <= INPUT_RESERVE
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
            && self.doses.iter().all(|dose| {
                (1..=FULL_DOSE).contains(&dose.received)
                    && world
                        .block(dose.soil)
                        .is_none_or(crate::content::is_farmland)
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
    let mut compost = Entry::from_rule(
        Method::Processing,
        "用余料或圈肥堆出原肥",
        "farmstead/mixing.rs",
        vec![
            Part::one(Role::Station, Item::CompostBin, 1),
            Part::options(Role::Input, COMPOSTABLES, u16::from(COMPOST_INPUTS)),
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
    mother.note = "清水从背面入机，水轮经短轴供力。前方出液口可直连或经水平木管接木缸正面左下方。水量足够后加入原肥，空手开工。工单使用机内存水，断力保留进度。";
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
        entry.note = "空手蹲下右键选择砖泥，投入固体材料和十份管路清水，接通短轴后空手开工。完成后空手取砖泥装模。";
        entries.push(entry);
    }
    let (inputs, output) = MixOrder::LimeMortar.masonry().expect("mortar recipe");
    let mut mortar = Entry::from_rule(
        Method::Processing,
        "水力搅拌砌筑砂浆",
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
    mortar.note = "用熟石灰、细砂和十份管路清水搅拌。领出的砂浆可用于砌筑砖。";
    entries.push(mortar);
    let mut tank = Entry::from_rule(
        Method::Processing,
        "安装肥液木缸",
        "farmstead/mixing.rs",
        vec![Part::one(Role::Station, Item::FertilizerVat, 1)],
    );
    tank.structure = Some(VAT.blueprint());
    tank.note = "预留 2×2 地面与两格高度。正面朝北，前左下方接液，缸满暂停进液。";
    entries.push(tank);
    let mut dose = Entry::from_rule(
        Method::Processing,
        "按分区向耕地兑肥",
        "farmstead/irrigation.rs",
        vec![
            Part::one(Role::Station, Item::FertilizerVat, 1),
            Part::one(Role::Station, Item::WoodenWaterValve, 1),
            Part::one(Role::Station, Item::WoodenSprinkler, 1),
        ],
    );
    dose.note = "肥液缸接入喷灌阀上游。空手蹲下右键依次调至 5%、10%、20% 或清水；同一块耕地每秒最多喷灌一次。";
    entries.push(dose);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AIR, SectionPosition,
        content::{
            FARMLAND, WOODEN_SPRINKLER, WOODEN_WATER_JUNCTION, WOODEN_WATER_PIPE,
            WOODEN_WATER_TANK, WOODEN_WATER_VALVE_OPEN_Z, WOODEN_WATER_VALVE_Z,
        },
        farmstead::RoutedWheel,
    };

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
        for _ in 0..COMPOST_INPUTS {
            bin.add(Stack::new(Item::T0Leaf, 1), 40);
        }
        assert!(!bin.ready(39 + COMPOST_TICKS));
        assert!(bin.ready(40 + COMPOST_TICKS));
        bin.clear();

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
        assert_eq!(mixes.soil_dose(left_soil), 20);
        assert_eq!(mixes.soil_dose(right_soil), 5);
        assert_eq!(mixes.vat(root).unwrap().mother, 975);
        let clean = irrigation.tank(tank).unwrap();
        assert_eq!(clean.amount, 96);
        assert_eq!(clean.stored_fraction_for_test(), 25);

        world
            .apply(&[BlockEdit {
                position: left,
                state: WOODEN_WATER_VALVE_Z,
            }])
            .unwrap();
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(mixes.soil_dose(left_soil), 20);
        assert_eq!(mixes.soil_dose(right_soil), 10);
        assert_eq!(mixes.vat(root).unwrap().mother, 970);
        mixes.vats[0].mother = 2;
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert_eq!(mixes.soil_dose(right_soil), 12);
        assert_eq!(mixes.vat(root).unwrap().mother, 0);
        irrigation.pulse(&world, &mut troughs, &mut mixes);
        assert!(irrigation.irrigated.contains(&right_soil));
        assert_eq!(mixes.soil_dose(right_soil), 12);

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
