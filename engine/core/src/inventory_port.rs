use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, BlockSample, DenseSection, Furnace, GroundDrop, SmeltingRules, World,
    content::{
        HOPPER, Inventory, Item, SIGNAL_SWITCH_ON, SIGNAL_WIRE, SIGNAL_WIRE_MAX, Stack, deposit_to,
        is_solid,
    },
};

const TRANSFER_COOLDOWN: u8 = 8;
const LID_TICKS: u8 = 10;
pub(crate) const CHEST_SLOTS: usize = 4 * 9;

#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BinFacing {
    #[default]
    North,
    East,
    South,
    West,
}

impl BinFacing {
    pub fn toward_player([x, _, z]: [f32; 3]) -> Self {
        if x.abs() > z.abs() {
            if x > 0.0 { Self::West } else { Self::East }
        } else if z > 0.0 {
            Self::North
        } else {
            Self::South
        }
    }

    fn is_north(&self) -> bool {
        *self == Self::North
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
struct Lid {
    since: u64,
    from: u8,
    open: bool,
}

impl Lid {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn amount(self, tick: u64) -> u8 {
        let elapsed = tick.saturating_sub(self.since).min(u64::from(LID_TICKS)) as u8;
        if self.open {
            (self.from + elapsed).min(LID_TICKS)
        } else {
            self.from.saturating_sub(elapsed)
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct OutputBin {
    pub position: BlockPosition,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    wooden_box: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ceramic_jar: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pickle: Option<crate::preservation::PickleBatch>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    grain_cabinet: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    kitchen_drawer: bool,
    /// One non-exportable portion per physical drawer slot. The ordinary
    /// inventory contains None at the same index, never a surrogate item.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) preparations: BTreeMap<usize, crate::kitchen::Preparation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) kitchen_link: Option<(BlockPosition, u64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chef_storage: Option<crate::kitchen::Fixture>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cellar_shelf: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    large_grain_jar: bool,
    #[serde(
        default,
        rename = "ingots",
        skip_serializing_if = "Self::no_legacy_ingots"
    )]
    legacy_ingots: u16,
    #[serde(default = "OutputBin::vacant", skip_serializing_if = "Self::empty")]
    slots: Box<[Option<Stack>]>,
    cooldown: u8,
    #[serde(default, skip_serializing_if = "BinFacing::is_north")]
    pub facing: BinFacing,
    #[serde(default, skip_serializing_if = "Lid::is_default")]
    lid: Lid,
}

impl OutputBin {
    fn vacant() -> Box<[Option<Stack>]> {
        vec![None; CHEST_SLOTS].into_boxed_slice()
    }

    pub(crate) fn new(position: BlockPosition, facing: BinFacing) -> Self {
        Self {
            position,
            wooden_box: false,
            ceramic_jar: false,
            pickle: None,
            grain_cabinet: false,
            kitchen_drawer: false,
            preparations: BTreeMap::new(),
            kitchen_link: None,
            chef_storage: None,
            cellar_shelf: false,
            large_grain_jar: false,
            legacy_ingots: 0,
            slots: Self::vacant(),
            cooldown: 0,
            facing,
            lid: Lid::default(),
        }
    }

    pub(crate) fn wooden_box(position: BlockPosition, facing: BinFacing) -> Self {
        Self {
            wooden_box: true,
            ..Self::new(position, facing)
        }
    }

    pub(crate) fn ceramic_jar(position: BlockPosition) -> Self {
        Self {
            ceramic_jar: true,
            ..Self::new(position, BinFacing::North)
        }
    }

    pub fn is_ceramic_jar(&self) -> bool {
        self.ceramic_jar
    }

    pub(crate) fn stored_food(&self) -> crate::food_freshness::Storage {
        use crate::food_freshness::Storage;
        if self.ceramic_jar {
            Storage::Jar(self.position)
        } else {
            Storage::Sealed(self.position)
        }
    }

    pub(crate) fn carried_food(&self) -> crate::food_freshness::Storage {
        use crate::food_freshness::Storage;
        if self.ceramic_jar {
            Storage::Preserved
        } else {
            Storage::Packed
        }
    }

    pub(crate) fn replant(&mut self, position: BlockPosition, facing: BinFacing) {
        self.position = position;
        self.facing = facing;
        self.lid = Lid::default();
    }

    pub(crate) fn grain_cabinet(position: BlockPosition, facing: BinFacing) -> Self {
        Self {
            grain_cabinet: true,
            ..Self::new(position, facing)
        }
    }

    pub(crate) fn new_chef_storage(
        position: BlockPosition,
        fixture: crate::kitchen::Fixture,
        facing: crate::HorizontalFacing,
    ) -> Self {
        let facing = [
            BinFacing::North,
            BinFacing::East,
            BinFacing::South,
            BinFacing::West,
        ][facing as usize];
        Self {
            chef_storage: Some(fixture),
            ..Self::new(position, facing)
        }
    }

    /// A storage UI does not imply a chest mesh. Other fixtures have
    /// their own world geometry (including their own facing and openings).
    pub fn uses_chest_model(&self) -> bool {
        self.is_wooden_box() || self.state() == crate::content::STONE_BOUND_CHEST
    }

    pub fn spice_shelves(&self) -> Option<[Option<(Item, bool)>; 10]> {
        (self.chef_storage == Some(crate::kitchen::Fixture::SpiceRack)).then(|| {
            std::array::from_fn(|i| self.slots[i].map(|s| (s.item, crate::glass::low_fill(s))))
        })
    }
    pub(crate) fn uses_chest_sound(&self) -> bool {
        !self.is_ceramic_jar() && !self.is_large_grain_jar() && !self.requires_chef_front()
    }

    pub(crate) fn requires_chef_front(&self) -> bool {
        self.chef_storage.is_some()
    }

    pub(crate) fn kitchen_drawer(position: BlockPosition, facing: BinFacing) -> Self {
        Self {
            kitchen_drawer: true,
            ..Self::new(position, facing)
        }
    }

    pub(crate) fn cellar_shelf(position: BlockPosition, facing: BinFacing) -> Self {
        Self {
            cellar_shelf: true,
            ..Self::new(position, facing)
        }
    }

    pub fn is_cellar_shelf(&self) -> bool {
        self.cellar_shelf
    }

    pub(crate) fn large_grain_jar(position: BlockPosition) -> Self {
        Self {
            large_grain_jar: true,
            ..Self::new(position, BinFacing::North)
        }
    }

    pub fn is_large_grain_jar(&self) -> bool {
        self.large_grain_jar
    }

    pub(crate) fn toggles_block_state(&self) -> bool {
        self.is_kitchen_drawer() || self.is_large_grain_jar()
    }

    pub fn is_kitchen_drawer(&self) -> bool {
        self.kitchen_drawer
    }

    pub fn is_grain_cabinet(&self) -> bool {
        self.grain_cabinet
    }

    pub fn is_wooden_box(&self) -> bool {
        self.wooden_box
    }

    pub(crate) fn state(&self) -> crate::BlockState {
        if self.wooden_box {
            crate::content::WOODEN_BOX
        } else if self.ceramic_jar {
            crate::content::CERAMIC_JAR
        } else if self.grain_cabinet {
            crate::content::GRAIN_CABINET + self.facing as crate::BlockState
        } else if self.large_grain_jar {
            if self.lid.open {
                crate::content::LARGE_GRAIN_JAR_OPEN
            } else {
                crate::content::LARGE_GRAIN_JAR
            }
        } else if let Some(fixture) = self.chef_storage {
            fixture.state(crate::HorizontalFacing::ALL[self.facing as usize])
        } else if self.kitchen_drawer {
            crate::kitchen::Part::Drawer {
                open: self.lid.open,
            }
            .state(crate::HorizontalFacing::ALL[self.facing as usize])
        } else if self.cellar_shelf {
            crate::content::CELLAR_SHELF + self.facing as crate::BlockState
        } else {
            crate::content::STONE_BOUND_CHEST
        }
    }

    pub fn ingots(&self) -> u16 {
        self.slots
            .iter()
            .flatten()
            .filter(|slot| slot.item == Item::Iron)
            .map(|stack| stack.count)
            .sum()
    }

    pub(crate) fn rot_existing(&mut self, food: &crate::food_freshness::FoodBook) -> Vec<Stack> {
        let mut returned = Vec::new();
        self.preparations.retain(|_, part| {
            let keep = part.contents().iter().all(|&s| food.fresh_enough(s));
            if !keep {
                returned.extend(part.utensils());
            }
            keep
        });
        let station = self.station();
        crate::food_freshness::rot_slots(food, self.slots_mut())
            .into_iter()
            .chain(returned)
            .filter_map(|stack| {
                let remaining = if station.accepts_storage(stack.item) {
                    self.with_item_slots(|slots| crate::content::deposit_to(slots, stack))
                } else {
                    stack.count
                };
                (remaining > 0).then(|| stack.with_count(remaining))
            })
            .collect()
    }

    pub(crate) fn station(&self) -> crate::CraftingStation {
        crate::CraftingStation::storage(self.position, self.state()).expect("storage state")
    }

    pub fn slots(&self) -> &[Option<Stack>] {
        &self.slots[..self.station().storage_slots()]
    }

    pub(crate) fn slots_mut(&mut self) -> &mut [Option<Stack>] {
        let count = self.station().storage_slots();
        &mut self.slots[..count]
    }

    pub(crate) fn reserved_slots(&self) -> u64 {
        self.preparations
            .keys()
            .fold(0, |mask, &i| mask | (1u64 << i))
    }

    pub(crate) fn empty_slot(&self) -> Option<usize> {
        self.slots()
            .iter()
            .enumerate()
            .position(|(i, raw)| raw.is_none() && !self.preparations.contains_key(&i))
    }

    /// Bulk deposits (including hopper transfers) may fill holes but must
    /// never move a portion or an existing stack to make room.
    pub(crate) fn with_item_slots<T>(
        &mut self,
        apply: impl FnOnce(&mut [Option<Stack>]) -> T,
    ) -> T {
        if self.preparations.is_empty() {
            return apply(self.slots_mut());
        }
        let reserved = self.reserved_slots();
        let slots = self.slots_mut();
        let mut available = slots
            .iter()
            .enumerate()
            .filter(|(i, _)| reserved & (1 << i) == 0)
            .map(|(_, s)| *s)
            .collect::<Vec<_>>();
        let result = apply(&mut available);
        for ((_, slot), value) in slots
            .iter_mut()
            .enumerate()
            .filter(|(i, _)| reserved & (1 << i) == 0)
            .zip(available)
        {
            *slot = value;
        }
        result
    }

    fn empty(slots: &[Option<Stack>]) -> bool {
        slots.iter().all(Option::is_none)
    }

    fn no_legacy_ingots(count: &u16) -> bool {
        *count == 0
    }

    pub(crate) fn restore_contents(&mut self) -> Result<(), &'static str> {
        let capacity = self.station().storage_slots();
        if self.slots.len() == 27 && capacity > 27 {
            let mut slots = Self::vacant();
            slots[..27].copy_from_slice(&self.slots);
            self.slots = slots;
        }
        if self.slots.len() < capacity {
            return Err("Invalid storage size");
        }
        let count = self.legacy_ingots;
        if count != 0 {
            if count > Item::Iron.capacity() || !Self::empty(&self.slots) {
                return Err("invalid legacy chest contents");
            }
            self.slots[0] = Some(Stack::new(Item::Iron, count));
            self.legacy_ingots = 0;
        }
        Ok(())
    }

    pub fn cooldown_ticks(&self) -> u8 {
        self.cooldown
    }

    pub fn lid_is_open(&self) -> bool {
        self.lid.open
    }

    pub fn lid_progress(&self, tick: u64) -> [f32; 2] {
        [tick, tick.saturating_add(1)]
            .map(|tick| f32::from(self.lid.amount(tick)) / f32::from(LID_TICKS))
    }

    pub(crate) fn set_lid(
        &mut self,
        open: bool,
        tick: u64,
        world: &World<DenseSection>,
    ) -> Result<bool, &'static str> {
        if self.lid.open == open {
            return Ok(false);
        }
        if open
            && !self.wooden_box
            && !self.grain_cabinet
            && !self.kitchen_drawer
            && self.chef_storage.is_none()
            && !self.cellar_shelf
            && let Some(above) = self.position.checked_offset([0, 1, 0])
            && match world.sample(above) {
                BlockSample::Resident(state) => state != HOPPER && is_solid(state),
                BlockSample::Unresident => true,
                BlockSample::Outside => false,
            }
        {
            return Err("Output bin lid is obstructed");
        }
        self.lid = Lid {
            since: tick,
            from: self.lid.amount(tick),
            open,
        };
        Ok(true)
    }

    pub(crate) fn valid(&self, tick: u64) -> bool {
        u8::from(self.wooden_box)
            + u8::from(self.ceramic_jar)
            + u8::from(self.grain_cabinet)
            + u8::from(self.kitchen_drawer)
            + u8::from(self.chef_storage.is_some())
            + u8::from(self.cellar_shelf)
            + u8::from(self.large_grain_jar)
            <= 1
            && self.slots.len() >= self.station().storage_slots()
            && self.slots.len() <= CHEST_SLOTS
            && self.preparations.len() <= self.station().storage_slots()
            && (self.preparations.is_empty()
                || self.kitchen_drawer
                || self.chef_storage == Some(crate::kitchen::Fixture::Drawer))
            && self
                .preparations
                .iter()
                .all(|(&slot, p)| self.slots().get(slot) == Some(&None) && p.valid())
            && self.slots[self.slots().len()..].iter().all(Option::is_none)
            && self.slots().iter().flatten().all(|stack| {
                stack.valid()
                    && (self.station().accepts_storage(stack.item)
                        || self.wooden_box && stack.item == Item::WoodenBox)
            })
            && self.cooldown <= TRANSFER_COOLDOWN
            && self.lid.from <= LID_TICKS
            && self.lid.since <= tick
    }

    pub(crate) fn collect(
        &mut self,
        inventory: &mut Inventory,
    ) -> Result<&'static str, &'static str> {
        if Self::empty(&self.slots) {
            return Err("Output bin is empty");
        }
        let mut moved = false;
        let mut other_items = false;
        for entry in &mut self.slots {
            let Some(stack) = *entry else { continue };
            let left = inventory.deposit(stack);
            if left != stack.count {
                moved = true;
                other_items |= stack.item != Item::Iron;
                Stack::take_from(entry, stack.count - left);
            }
        }
        match (moved, other_items) {
            (false, _) => Err("Inventory is full"),
            (true, false) => Ok("Bin ingots collected"),
            (true, true) => Ok("Chest items collected"),
        }
    }

    pub(crate) fn tick(&mut self, furnaces: &mut [Furnace], rules: SmeltingRules) {
        if self.wooden_box || self.cellar_shelf {
            return;
        }
        self.cooldown = self.cooldown.saturating_sub(1);
        if self.cooldown != 0 {
            return;
        }
        self.cooldown = TRANSFER_COOLDOWN;
        // The fixed west inlet gives each furnace at most one automatic receiver.
        if let Some(inlet) = self.position.checked_offset([-1, 0, 0])
            && let Ok(index) = furnaces.binary_search_by_key(&inlet, |furnace| furnace.position)
            && let Some(source) = furnaces.get_mut(index)
            && source.next_cycle_ticks(rules).is_some()
            && source.output > 0
            && deposit_to(self.slots_mut(), Stack::new(Item::Iron, 1)) == 0
        {
            source.output -= 1;
        }
    }
}

const DIRECTIONS: [[i32; 3]; 6] = [
    [0, -1, 0],
    [1, 0, 0],
    [-1, 0, 0],
    [0, 0, 1],
    [0, 0, -1],
    [0, 1, 0],
];

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Hopper {
    pub position: BlockPosition,
    outlet: [i32; 3],
    slots: [Option<Stack>; 5],
    cooldown: u8,
}

impl Hopper {
    pub(crate) fn new(position: BlockPosition, face: [i32; 3]) -> Self {
        let outlet = if face[1] != 0 {
            [0, -1, 0]
        } else {
            face.map(|axis| -axis)
        };
        Self {
            position,
            outlet,
            slots: [None; 5],
            cooldown: 0,
        }
    }

    pub fn slots(&self) -> &[Option<Stack>; 5] {
        &self.slots
    }

    pub(crate) fn slots_mut(&mut self) -> &mut [Option<Stack>; 5] {
        &mut self.slots
    }

    pub fn outlet(&self) -> [i32; 3] {
        self.outlet
    }

    pub(crate) fn valid(&self) -> bool {
        DIRECTIONS[..5].contains(&self.outlet)
            && self.cooldown <= TRANSFER_COOLDOWN
            && self.slots.iter().flatten().all(|stack| stack.valid())
    }

    pub(crate) fn deposit(&mut self, stack: Stack) -> u16 {
        let mut remaining = stack.count;
        for slot in self
            .slots
            .iter_mut()
            .flatten()
            .filter(|slot| slot.can_merge(stack))
        {
            let moved = remaining.min(slot.item.capacity() - slot.count);
            remaining -= moved;
            slot.count += moved;
        }
        if remaining > 0
            && let Some(slot) = self.slots.iter_mut().find(|slot| slot.is_none())
        {
            let mut entry = stack;
            entry.count = remaining;
            *slot = Some(entry);
            remaining = 0;
        }
        remaining
    }

    pub(crate) fn collect(
        &mut self,
        inventory: &mut Inventory,
    ) -> Result<&'static str, &'static str> {
        let slot = self
            .slots
            .iter_mut()
            .find(|slot| slot.is_some())
            .ok_or("Hopper is empty")?;
        let mut stack = slot.unwrap();
        let remaining = inventory.deposit(stack);
        if remaining == stack.count {
            return Err("Inventory is full");
        }
        stack.count = remaining;
        *slot = (remaining > 0).then_some(stack);
        Ok("Hopper items collected")
    }
}

fn take_one(slot: &mut Option<Stack>) {
    let stack = slot.as_mut().expect("validated transfer source");
    stack.count -= 1;
    if stack.count == 0 {
        *slot = None;
    }
}

pub(crate) fn step_hoppers(
    hoppers: &mut [Hopper],
    furnaces: &mut [Furnace],
    bins: &mut [OutputBin],
    drops: &mut [GroundDrop],
    world: &World<DenseSection>,
    rules: SmeltingRules,
) -> u32 {
    let mut drop_index = None;
    let mut moved = 0;
    for index in 0..hoppers.len() {
        let hopper = &mut hoppers[index];
        hopper.cooldown = hopper.cooldown.saturating_sub(1);
        if hopper.cooldown != 0 {
            continue;
        }
        let position = hopper.position;
        if DIRECTIONS.iter().any(|&offset| {
            position
                .checked_offset(offset)
                .and_then(|neighbor| world.block(neighbor))
                .is_some_and(|state| {
                    state == SIGNAL_SWITCH_ON
                        || (SIGNAL_WIRE + 1..=SIGNAL_WIRE_MAX).contains(&state)
                })
        }) {
            continue;
        }
        let mut worked = false;
        let target = position.checked_offset(hoppers[index].outlet);
        if let Some(target) = target {
            let receiver = hoppers
                .binary_search_by_key(&target, |hopper| hopper.position)
                .ok();
            let bin = bins.binary_search_by_key(&target, |bin| bin.position).ok();
            let furnace = furnaces
                .binary_search_by_key(&target, |furnace| furnace.position)
                .ok();
            for slot in 0..5 {
                let Some(stack) = hoppers[index].slots[slot] else {
                    continue;
                };
                let accepted = if let Some(receiver) = receiver {
                    let dest = &mut hoppers[receiver];
                    let was_empty = dest.slots.iter().all(Option::is_none);
                    if dest.deposit(stack.single()) == 0 {
                        if was_empty && dest.cooldown == 0 {
                            dest.cooldown = TRANSFER_COOLDOWN - u8::from(receiver < index);
                        }
                        true
                    } else {
                        false
                    }
                } else if let Some(furnace) = furnace {
                    let furnace = &mut furnaces[furnace];
                    if furnace.next_cycle_ticks(rules).is_none() {
                        false
                    } else if hoppers[index].outlet == [0, -1, 0] && stack.item == Item::IronOre {
                        deposit_to(std::slice::from_mut(&mut furnace.input), stack.single()) == 0
                    } else if hoppers[index].outlet != [0, -1, 0]
                        && stack.item.fuel_ticks().is_some()
                        && furnace.fuel.is_none_or(|fuel| {
                            fuel.item == stack.item && fuel.count < stack.item.capacity()
                        })
                    {
                        let fuel = furnace.fuel.get_or_insert(Stack::new(stack.item, 0));
                        fuel.count += 1;
                        true
                    } else {
                        false
                    }
                } else {
                    bin.is_some_and(|bin| {
                        bins[bin].station().accepts_storage(stack.item)
                            && bins[bin].with_item_slots(|slots| deposit_to(slots, stack.single()))
                                == 0
                    })
                };
                if accepted {
                    take_one(&mut hoppers[index].slots[slot]);
                    worked = true;
                    moved += 1;
                    break;
                }
            }
        }
        if let Some(above) = position.checked_offset([0, 1, 0]) {
            if let Ok(source) = furnaces.binary_search_by_key(&above, |furnace| furnace.position) {
                let furnace = &mut furnaces[source];
                if furnace.output > 0
                    && furnace.next_cycle_ticks(rules).is_some()
                    && hoppers[index].deposit(Stack::new(Item::Iron, 1)) == 0
                {
                    furnace.output -= 1;
                    worked = true;
                    moved += 1;
                }
            } else if let Ok(source) =
                hoppers.binary_search_by_key(&above, |hopper| hopper.position)
            {
                for slot in 0..5 {
                    if let Some(stack) = hoppers[source].slots[slot]
                        && hoppers[index].deposit(stack.single()) == 0
                    {
                        take_one(&mut hoppers[source].slots[slot]);
                        worked = true;
                        moved += 1;
                        break;
                    }
                }
            } else if !drops.is_empty() {
                let by_position = drop_index.get_or_insert_with(|| {
                    let mut locations = BTreeMap::<_, Vec<_>>::new();
                    for (drop, entry) in drops.iter().enumerate() {
                        locations.entry(entry.position).or_default().push(drop);
                    }
                    locations
                });
                for &drop in [position, above]
                    .iter()
                    .filter_map(|block| by_position.get(block))
                    .flatten()
                {
                    let stack = &mut drops[drop].stack;
                    if stack.count > 0 {
                        let remaining = hoppers[index].deposit(*stack);
                        moved += u32::from(stack.count - remaining);
                        worked |= stack.count != remaining;
                        stack.count = remaining;
                    }
                }
            }
        }
        if worked {
            hoppers[index].cooldown = TRANSFER_COOLDOWN;
        }
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockEdit, SectionPosition};

    #[test]
    fn wooden_box_holds_nine_slots_and_keeps_seed_lines_separate() {
        let mut storage = OutputBin::wooden_box(BlockPosition([2, 1, 2]), BinFacing::North);
        assert_eq!(storage.slots().len(), 9);
        let soybean = crate::SeedLine::standard(crate::CropKind::Soybean).selected(0);
        let wheat = crate::SeedLine::standard(crate::CropKind::Wheat);
        storage.slots_mut()[0] = Some(Stack::seeds(soybean, 2));
        assert_eq!(deposit_to(storage.slots_mut(), Stack::seeds(soybean, 1)), 0);
        assert_eq!(deposit_to(storage.slots_mut(), Stack::seeds(wheat, 1)), 0);
        assert!(storage.valid(crate::WORLD_DAY_TICKS * 10));
        assert_eq!(storage.slots()[0], Some(Stack::seeds(soybean, 3)));
        assert_eq!(storage.slots()[1], Some(Stack::seeds(wheat, 1)));
    }

    #[test]
    fn hopper_outlet_points_down_on_vertical_placement_and_into_side_supports() {
        let position = BlockPosition([4, 2, 4]);
        for (face, outlet) in [
            ([0, -1, 0], [0, -1, 0]),
            ([0, 1, 0], [0, -1, 0]),
            ([1, 0, 0], [-1, 0, 0]),
            ([-1, 0, 0], [1, 0, 0]),
            ([0, 0, 1], [0, 0, -1]),
            ([0, 0, -1], [0, 0, 1]),
        ] {
            assert_eq!(
                Hopper::new(position, face).outlet(),
                outlet,
                "face {face:?}"
            );
        }
    }

    #[test]
    fn full_bin_and_dormant_source_preserve_untouched_ingots() {
        let mut source = [Furnace::new(BlockPosition([-1, 2, 0]), true)];
        source[0].output = 3;
        let module = crate::SmelterModule {
            revision: 1,
            state_schema: 1,
            cycle_ticks: 100,
        };
        let mut bin = OutputBin::new(BlockPosition([0, 2, 0]), BinFacing::North);
        let full = Item::Iron.capacity() * bin.slots.len() as u16;
        bin.slots
            .fill(Some(Stack::new(Item::Iron, Item::Iron.capacity())));
        bin.tick(&mut source, SmeltingRules::for_world(false, Some(module)));
        assert_eq!(source[0].output, 3);
        assert_eq!(bin.ingots(), full);

        let mut inventory = Inventory::default();
        assert_eq!(bin.collect(&mut inventory), Ok("Bin ingots collected"));
        bin.tick(&mut source, SmeltingRules::for_world(false, None));
        assert_eq!(source[0].output, 3);
        assert_eq!(bin.ingots(), 0);
        assert_eq!(inventory.count(Item::Iron), full);
        for _ in 0..TRANSFER_COOLDOWN {
            bin.tick(&mut source, SmeltingRules::for_world(false, Some(module)));
        }
        assert_eq!(source[0].output, 2);
        assert_eq!(bin.ingots(), 1);
    }

    #[test]
    fn hopper_feeds_furnace_after_unlock_and_keeps_cooldown() {
        let page = SectionPosition::new([0, 0, 0]).unwrap();
        let mut world = World::new([page]);
        let position = BlockPosition([4, 2, 4]);
        let switch = BlockPosition([5, 2, 4]);
        let mut hoppers = [Hopper::new(position, [0, 1, 0])];
        let mut furnaces = [Furnace::new(BlockPosition([4, 1, 4]), false)];
        assert_eq!(hoppers[0].deposit(Stack::new(Item::IronOre, 2)), 0);
        world
            .apply(&[BlockEdit {
                position: switch,
                state: SIGNAL_SWITCH_ON,
            }])
            .unwrap();
        assert_eq!(
            step_hoppers(
                &mut hoppers,
                &mut furnaces,
                &mut [],
                &mut [],
                &world,
                SmeltingRules::for_world(false, None)
            ),
            0
        );
        world
            .apply(&[BlockEdit {
                position: switch,
                state: crate::AIR,
            }])
            .unwrap();
        assert_eq!(
            step_hoppers(
                &mut hoppers,
                &mut furnaces,
                &mut [],
                &mut [],
                &world,
                SmeltingRules::for_world(false, None)
            ),
            1
        );
        assert_eq!(furnaces[0].input_count(), 1);
        for _ in 1..TRANSFER_COOLDOWN {
            assert_eq!(
                step_hoppers(
                    &mut hoppers,
                    &mut furnaces,
                    &mut [],
                    &mut [],
                    &world,
                    SmeltingRules::for_world(false, None)
                ),
                0
            );
        }
        assert_eq!(
            step_hoppers(
                &mut hoppers,
                &mut furnaces,
                &mut [],
                &mut [],
                &world,
                SmeltingRules::for_world(false, None)
            ),
            1
        );
        assert_eq!(furnaces[0].input_count(), 2);
        assert!(hoppers[0].slots().iter().all(Option::is_none));
    }
}

#[cfg(test)]
mod kitchen_models {
    use super::*;
    #[test]
    fn earthenware_is_silent_but_wood_and_stone_chests_keep_their_lid_sounds() {
        let at = BlockPosition([1, 1, 1]);
        assert!(!OutputBin::ceramic_jar(at).uses_chest_sound());
        assert!(!OutputBin::large_grain_jar(at).uses_chest_sound());
        assert!(OutputBin::new(at, BinFacing::North).uses_chest_sound());
        assert!(OutputBin::wooden_box(at, BinFacing::North).uses_chest_sound());
    }

    #[test]
    fn kitchen_bins_never_overlay_their_mesh_with_a_chest() {
        let at = BlockPosition([1, 1, 1]);
        assert!(OutputBin::new(at, BinFacing::North).uses_chest_model());
        assert!(OutputBin::wooden_box(at, BinFacing::North).uses_chest_model());
        assert!(!OutputBin::ceramic_jar(at).uses_chest_model());
        for &fixture in crate::kitchen::Fixture::ALL {
            if fixture.has_storage() {
                for facing in crate::HorizontalFacing::ALL {
                    let storage = OutputBin::new_chef_storage(at, fixture, facing);
                    assert!(!storage.uses_chest_model());
                }
            }
        }
    }
}
