use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU64,
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use crate::{
    AirHumidity, BlockPosition, WORLD_DAY_TICKS,
    content::{Item, Stack},
};

const NORMAL_RATE: u64 = 100;
const CLOCK_INTERVAL: u64 = WORLD_DAY_TICKS / 4;
const SLICE_BITS: u32 = 7;
const SLICE_MASK: u64 = (1 << SLICE_BITS) - 1;
const BATCHES_PER_PAGE: u64 = 128;

fn limit(item: Item) -> Option<u64> {
    let days = match item {
        Item::MilkCup
        | Item::FreshCheese
        | Item::SoySlurry
        | Item::PotatoSlurry
        | Item::WheatDough
        | Item::GrainPotatoDough
        | Item::RationDough
        | Item::BeanFlatbreadDough
        | Item::VegetableCrispDough
        | Item::VegetableMushroomMix
        | Item::JamFreshCheese
        | Item::StrawberryPastryDough => 1,
        Item::Beef
        | Item::RawBeefSteak
        | Item::Mutton
        | Item::BoneInMutton
        | Item::Pork
        | Item::RawChicken
        | Item::Fish
        | Item::FishMeat => 2,
        Item::HomestyleMeal
        | Item::Porridge
        | Item::RicePorridge
        | Item::SoyPorridge
        | Item::FruitPlate
        | Item::FishStew
        | Item::GrainPotatoMash
        | Item::SweetBeanMash
        | Item::VegetableMushroomSoup
        | Item::FishVegetableSoup
        | Item::BoiledMixedBeans
        | Item::CookedBeef
        | Item::CookedPork
        | Item::CookedChicken
        | Item::RoastedBeefSteak
        | Item::RoastedMutton
        | Item::RoastedBoneInMutton
        | Item::RoastedFish
        | Item::RoastedFishFillet
        | Item::RoastedEgg
        | Item::Strawberry
        | Item::WhiteMushroom => 3,
        Item::Bread
        | Item::JamBread
        | Item::StrawberryPastry
        | Item::BakedPotato
        | Item::Apple
        | Item::Egg
        | Item::Potato
        | Item::Carrot
        | Item::Cabbage
        | Item::Tomato
        | Item::Cucumber
        | Item::Onion => 4,
        Item::SugaredStrawberries => 6,
        Item::GrainPotatoFlour
        | Item::CookedBeanFlour
        | Item::VegetableMushroomFlour
        | Item::DriedVegetableMushrooms
        | Item::GrainPotatoCrisp
        | Item::CrispMixedBeans
        | Item::ConcentratedFruitPaste
        | Item::BakedRation
        | Item::BeanFlatbread
        | Item::VegetableCrisp => 8,
        _ => return None,
    };
    Some(days * WORLD_DAY_TICKS * NORMAL_RATE)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    Fresh,
    Usable,
    NearSpoiling,
    Spoiled,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fresh => "新鲜",
            Self::Usable => "尚可",
            Self::NearSpoiling => "将坏",
            Self::Spoiled => "腐败",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reading {
    pub stage: Stage,
    pub spoilage: u8,
}

impl Reading {
    fn new(age: u64, limit: u64) -> Self {
        let spoilage = (age.min(limit) * 100 / limit) as u8;
        let stage = match spoilage {
            0..=34 => Stage::Fresh,
            35..=79 => Stage::Usable,
            80..=99 => Stage::NearSpoiling,
            _ => Stage::Spoiled,
        };
        Self { stage, spoilage }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Storage {
    #[default]
    Carried,
    Packed,
    Air(BlockPosition),
    Sealed(BlockPosition),
    Cellar(BlockPosition),
}

fn rate(temperature: i16, humidity: AirHumidity, storage: Storage) -> u64 {
    let temperature_factor = match temperature {
        ..=4 => 55,
        5..=14 => 75,
        15..=24 => 100,
        _ => 140,
    };
    let humidity_factor = match (storage, humidity) {
        (Storage::Sealed(_) | Storage::Packed, _) | (_, AirHumidity::Normal) => 100,
        (_, AirHumidity::Dry) => 85,
        (_, AirHumidity::Damp) => 120,
    };
    let storage_factor = match storage {
        Storage::Carried | Storage::Air(_) => 100,
        Storage::Sealed(_) | Storage::Packed => 75,
        Storage::Cellar(_) => 20,
    };
    temperature_factor * humidity_factor * storage_factor / 10_000
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct BatchSlice(NonZeroU64);

impl BatchSlice {
    fn new(id: u64) -> Option<Self> {
        (id <= (u64::MAX >> SLICE_BITS))
            .then(|| NonZeroU64::new(id << SLICE_BITS))
            .flatten()
            .map(Self)
    }

    fn id(self) -> u64 {
        self.0.get() >> SLICE_BITS
    }

    fn offset(self) -> u16 {
        (self.0.get() & SLICE_MASK) as u16
    }

    pub(crate) fn skip(self, count: u16) -> Self {
        let offset = u64::from(self.offset()) + u64::from(count);
        assert!(offset <= SLICE_MASK);
        Self(NonZeroU64::new((self.id() << SLICE_BITS) | offset).expect("valid batch ID"))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Lot {
    age: u64,
    count: u16,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Batch {
    item: Item,
    storage: Storage,
    since: u64,
    lots: Vec<Lot>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct FoodBook {
    enabled: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    shelves_used: bool,
    next: u64,
    tick: u64,
    carried_time: u64,
    carried_rate: u64,
    #[serde(default)]
    packed_time: u64,
    #[serde(default)]
    packed_rate: u64,
    seed: u64,
    pages: BTreeMap<u64, Arc<Vec<Batch>>>,
}

impl FoodBook {
    pub(crate) fn is_disabled(&self) -> bool {
        !self.enabled
    }

    pub(crate) fn shelves_used(&self) -> bool {
        self.shelves_used
    }

    pub(crate) fn note_shelf(&mut self) {
        self.shelves_used = true;
    }

    pub(crate) fn enable(&mut self, seed: u64) {
        self.enabled = true;
        self.seed = seed;
    }

    pub(crate) fn deposit_whole(
        &mut self,
        slots: &mut [Option<Stack>],
        stack: Stack,
        storage: Storage,
    ) -> bool {
        let capacity = stack.item.capacity();
        let perishable = self.enabled && limit(stack.item).is_some();
        let available: u32 = slots
            .iter()
            .map(|slot| match slot {
                None => u32::from(capacity),
                Some(existing)
                    if existing.can_merge(stack)
                        && (perishable
                            || (existing.food_batch().is_none()
                                && stack.food_batch().is_none())) =>
                {
                    u32::from(capacity.saturating_sub(existing.count))
                }
                _ => 0,
            })
            .sum();
        if available < u32::from(stack.count) {
            return false;
        }
        let left = self.deposit_into(slots, stack, storage);
        debug_assert_eq!(left, 0);
        true
    }

    pub(crate) fn deposit_into(
        &mut self,
        slots: &mut [Option<Stack>],
        stack: Stack,
        storage: Storage,
    ) -> u16 {
        self.deposit_limited(slots, stack, storage, stack.item.capacity())
    }

    pub(crate) fn deposit_limited(
        &mut self,
        slots: &mut [Option<Stack>],
        stack: Stack,
        storage: Storage,
        capacity: u16,
    ) -> u16 {
        if !self.enabled || limit(stack.item).is_none() {
            return crate::content::deposit_with_capacity(slots, stack, capacity);
        }
        let mut incoming = stack;
        for existing in slots
            .iter_mut()
            .flatten()
            .filter(|existing| existing.can_merge(stack))
        {
            let moved = incoming.count.min(capacity.saturating_sub(existing.count));
            *existing = self.merge(*existing, incoming, moved, storage);
            incoming = incoming.food_suffix(moved);
            if incoming.count == 0 {
                return 0;
            }
        }
        for empty in slots.iter_mut().filter(|entry| entry.is_none()) {
            let moved = incoming.count.min(capacity);
            *empty = Some(self.relocate(incoming.with_count(moved), storage));
            incoming = incoming.food_suffix(moved);
            if incoming.count == 0 {
                return 0;
            }
        }
        incoming.count
    }

    pub(crate) fn fresh_enough(&self, stack: Stack) -> bool {
        self.reading(stack)
            .is_none_or(|reading| reading.stage != Stage::Spoiled)
    }

    pub(crate) fn update_clock(
        &mut self,
        seed: u64,
        tick: u64,
        temperature: i16,
        humidity: AirHumidity,
    ) {
        if !self.enabled {
            return;
        }
        self.carried_time = self.carried_time.saturating_add(
            tick.saturating_sub(self.tick)
                .saturating_mul(self.carried_rate.max(1)),
        );
        self.packed_time = self.packed_time.saturating_add(
            tick.saturating_sub(self.tick)
                .saturating_mul(self.packed_rate.max(1)),
        );
        self.tick = tick;
        self.seed = seed;
        self.carried_rate = rate(temperature, humidity, Storage::Carried);
        self.packed_rate = rate(temperature, humidity, Storage::Packed);
    }

    fn time(&self, storage: Storage) -> u64 {
        match storage {
            Storage::Carried => self.carried_time,
            Storage::Packed => self.packed_time,
            _ => self.tick,
        }
    }

    fn elapsed(&self, storage: Storage, since: u64, max: u64) -> u64 {
        let until = self.time(storage);
        let at = match storage {
            Storage::Carried | Storage::Packed => return until.saturating_sub(since).min(max),
            Storage::Air(at) | Storage::Sealed(at) | Storage::Cellar(at) => at,
        };
        let mut time = since;
        let mut age = 0;
        while time < until && age < max {
            let end = until.min((time / CLOCK_INTERVAL + 1).saturating_mul(CLOCK_INTERVAL));
            let (temperature, humidity) = crate::environment::air_conditions(
                self.seed,
                time,
                at,
                storage != Storage::Air(at),
            );
            age += (end - time) * rate(temperature, humidity, storage);
            time = end;
        }
        age.min(max)
    }

    pub(crate) fn needs_compaction(&self) -> bool {
        self.pages.len() > 1
    }

    pub(crate) fn retain_pages(&mut self, stacks: impl Iterator<Item = Stack>) {
        let mut live = stacks
            .filter_map(Stack::food_batch)
            .filter_map(|slice| slice.id().checked_sub(1))
            .map(|index| index / BATCHES_PER_PAGE)
            .collect::<BTreeSet<_>>();
        if let Some(index) = self.next.checked_sub(1) {
            live.insert(index / BATCHES_PER_PAGE);
        }
        self.pages.retain(|page, _| live.contains(page));
    }

    fn batch(&self, slice: BatchSlice) -> Option<&Batch> {
        let index = slice.id().checked_sub(1)?;
        self.pages
            .get(&(index / BATCHES_PER_PAGE))?
            .get((index % BATCHES_PER_PAGE) as usize)
    }

    fn collect_ages(&self, stack: Stack, count: u16, ages: &mut Vec<Lot>) {
        debug_assert!(count <= stack.count);
        let Some(slice) = stack.food_batch() else {
            ages.push(Lot { age: 0, count });
            return;
        };
        let batch = self.batch(slice).expect("valid food batch");
        debug_assert_eq!(stack.item, batch.item);
        let mut offset = slice.offset();
        let mut left = count;
        let limit = limit(stack.item).expect("perishable item in the food ledger");
        let elapsed = self.elapsed(batch.storage, batch.since, limit);
        for lot in &batch.lots {
            let lot_available = lot.count.saturating_sub(offset);
            offset = offset.saturating_sub(lot.count);
            if lot_available == 0 {
                continue;
            }
            let moved = left.min(lot_available);
            ages.push(Lot {
                age: (lot.age + elapsed).min(limit),
                count: moved,
            });
            left -= moved;
            if left == 0 {
                return;
            }
        }
        debug_assert_eq!(left, 0);
    }

    fn insert(&mut self, stack: Stack, storage: Storage, mut lots: Vec<Lot>) -> Stack {
        let id = self
            .next
            .checked_add(1)
            .expect("food batch sequence overflow");
        let slice = BatchSlice::new(id).expect("food batch ID capacity exceeded");
        lots.sort_unstable_by_key(|lot| std::cmp::Reverse(lot.age));
        lots.dedup_by(|new, previous| {
            if new.age == previous.age {
                previous.count += new.count;
                true
            } else {
                false
            }
        });
        let batch = Batch {
            item: stack.item,
            since: self.time(storage),
            storage,
            lots,
        };
        let page = self.pages.entry((id - 1) / BATCHES_PER_PAGE).or_default();
        Arc::make_mut(page).push(batch);
        self.next = id;
        stack.with_food_batch(slice)
    }

    pub(crate) fn relocate(&mut self, stack: Stack, storage: Storage) -> Stack {
        if !self.enabled
            || limit(stack.item).is_none()
            || stack.food_batch().is_some_and(|slice| {
                self.batch(slice)
                    .is_some_and(|batch| batch.storage == storage)
            })
        {
            return stack;
        }
        let mut ages = Vec::new();
        self.collect_ages(stack, stack.count, &mut ages);
        self.insert(stack, storage, ages)
    }

    pub(crate) fn merge(
        &mut self,
        destination: Stack,
        source: Stack,
        count: u16,
        storage: Storage,
    ) -> Stack {
        let merged = destination.with_count(destination.count + count);
        if count == 0 || !self.enabled || limit(destination.item).is_none() {
            return merged;
        }
        debug_assert!(destination.can_merge(source));
        let mut ages = Vec::new();
        self.collect_ages(destination, destination.count, &mut ages);
        self.collect_ages(source, count, &mut ages);
        self.insert(merged, storage, ages)
    }

    pub(crate) fn prepare_raw(&mut self, input: Stack, output: Stack) -> Stack {
        let Some((original_limit, product_limit)) = limit(input.item).zip(limit(output.item))
        else {
            return output;
        };
        if !self.enabled {
            return output;
        }
        let mut ages = Vec::new();
        self.collect_ages(input, 1, &mut ages);
        let age = ages[0].age * product_limit / original_limit;
        self.insert(
            output,
            Storage::Carried,
            vec![Lot {
                age,
                count: output.count,
            }],
        )
    }

    pub(crate) fn reading(&self, stack: Stack) -> Option<Reading> {
        if !self.enabled {
            return None;
        }
        let limit = limit(stack.item)?;
        let Some(slice) = stack.food_batch() else {
            return Some(Reading::new(0, limit));
        };
        let batch = self.batch(slice)?;
        let mut offset = slice.offset();
        let lot = batch.lots.iter().find(|lot| {
            if offset < lot.count {
                return true;
            }
            offset -= lot.count;
            false
        })?;
        let age = lot.age + self.elapsed(batch.storage, batch.since, limit);
        Some(Reading::new(age, limit))
    }

    pub(crate) fn valid(&self, stack: Stack) -> bool {
        stack.food_batch().is_none_or(|slice| {
            self.batch(slice).is_some_and(|batch| {
                batch.item == stack.item
                    && u32::from(slice.offset()) + u32::from(stack.count)
                        <= batch.lots.iter().map(|lot| u32::from(lot.count)).sum()
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CraftingInventory, CraftingStation, InventorySlot, SlotAction, content::Inventory,
    };

    #[test]
    fn mixed_ages_split_oldest_first_through_actual_slot_actions() {
        let mut inventory = Inventory::default();
        let at = BlockPosition([8, 1, 8]);
        inventory.food.enable(1122);
        inventory
            .food
            .update_clock(1122, 0, 20, AirHumidity::Normal);
        assert_eq!(inventory.deposit(Stack::new(Item::Beef, 3)), 0);
        inventory
            .food
            .update_clock(1122, WORLD_DAY_TICKS, 20, AirHumidity::Normal);
        assert_eq!(inventory.deposit(Stack::new(Item::Beef, 2)), 0);
        let mixed = inventory.held(0).unwrap();
        assert_eq!(mixed.count, 5);
        assert_eq!(inventory.food.reading(mixed).unwrap().spoilage, 50);

        let mut craft = CraftingInventory::default();
        let mut cellar = [None; 18];
        let station = CraftingStation::CellarShelf(at);
        craft
            .apply_at(
                &mut inventory,
                Some(&mut cellar),
                station,
                SlotAction::Click(InventorySlot::Bag(0), true),
                Storage::Cellar(at),
            )
            .unwrap();
        assert_eq!(craft.cursor().unwrap().count, 3);
        assert_eq!(
            inventory
                .food
                .reading(craft.cursor().unwrap())
                .unwrap()
                .spoilage,
            50
        );
        assert_eq!(
            inventory
                .food
                .reading(inventory.held(0).unwrap())
                .unwrap()
                .spoilage,
            0
        );
        craft
            .apply_at(
                &mut inventory,
                Some(&mut cellar),
                station,
                SlotAction::Click(InventorySlot::Container(0), false),
                Storage::Cellar(at),
            )
            .unwrap();
        inventory
            .food
            .update_clock(1122, 2 * WORLD_DAY_TICKS, 20, AirHumidity::Normal);
        let cellared = cellar[0].unwrap();
        let reading = inventory.food.reading(cellared).unwrap();
        assert!((51..75).contains(&reading.spoilage));
        craft
            .apply_at(
                &mut inventory,
                Some(&mut cellar),
                station,
                SlotAction::Quick(InventorySlot::Container(0)),
                Storage::Cellar(at),
            )
            .unwrap();
        let merged = inventory.held(0).unwrap();
        assert_eq!(merged.count, 5);
        assert_eq!(inventory.food.reading(merged), Some(reading));
        assert!(cellar[0].is_none());
        assert!(inventory.food.valid(merged));
    }

    #[test]
    fn enclosure_and_humidity_advance_one_age_without_affecting_seed_stacks() {
        let at = BlockPosition([8, 1, 8]);
        assert!(
            rate(20, AirHumidity::Dry, Storage::Air(at))
                < rate(20, AirHumidity::Damp, Storage::Air(at))
        );
        assert_eq!(
            rate(20, AirHumidity::Dry, Storage::Sealed(at)),
            rate(20, AirHumidity::Damp, Storage::Sealed(at))
        );
        assert_eq!(rate(20, AirHumidity::Normal, Storage::Cellar(at)), 20);

        let mut inventory = Inventory::default();
        inventory.food.enable(1122);
        inventory
            .food
            .update_clock(1122, 0, 20, AirHumidity::Normal);
        assert_eq!(inventory.deposit(Stack::new(Item::MilkCup, 1)), 0);
        assert_eq!(inventory.deposit(Stack::new(Item::Seeds, 1)), 0);
        assert_eq!(inventory.deposit(Stack::new(Item::DriedVegetables, 1)), 0);
        inventory
            .food
            .update_clock(1122, WORLD_DAY_TICKS, 20, AirHumidity::Normal);
        assert_eq!(
            inventory
                .food
                .reading(inventory.held(0).unwrap())
                .unwrap()
                .stage,
            Stage::Spoiled
        );
        assert!(!inventory.food.fresh_enough(inventory.held(0).unwrap()));
        assert!(inventory.held(1).unwrap().food_batch().is_none());
        assert!(inventory.held(2).unwrap().food_batch().is_none());
    }
}
