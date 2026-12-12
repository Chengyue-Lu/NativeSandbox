use serde::{Deserialize, Serialize};

use crate::{StatusKind, WORLD_DAY_TICKS, content::Item};

const LIMIT: u8 = 20;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Nutrition {
    nutrients: [u8; 4],
    water: u8,
}

impl Default for Nutrition {
    fn default() -> Self {
        Self {
            nutrients: [12; 4],
            water: LIMIT,
        }
    }
}

impl Nutrition {
    pub(crate) fn valid(self) -> bool {
        self.water <= LIMIT && self.nutrients.iter().all(|&value| value <= LIMIT)
    }

    pub(crate) fn water(self) -> u8 {
        self.water
    }

    pub(crate) fn nutrients(self) -> [u8; 4] {
        self.nutrients
    }

    pub(crate) fn condition(self) -> f32 {
        let limiting = self.nutrients.iter().copied().min().unwrap();
        let total: u16 = self.nutrients.iter().map(|&value| u16::from(value)).sum();
        (f32::from(limiting) + f32::from(total) / 4.0) / 2.0
    }

    pub(crate) fn hydration_status(self) -> Option<StatusKind> {
        match self.water {
            0..=2 => Some(StatusKind::Dehydrated),
            3..=6 => Some(StatusKind::Thirsty),
            _ => None,
        }
    }

    pub(crate) fn malnourished(self) -> bool {
        self.condition() <= 6.0
    }

    pub(crate) fn benefits(self, meal: Meal) -> bool {
        (meal.water > 0 && self.water < LIMIT)
            || self
                .nutrients
                .into_iter()
                .zip(meal.nutrients)
                .any(|(reserve, gain)| reserve < LIMIT && gain > 0)
    }

    pub(crate) fn consume(&mut self, meal: Meal) {
        self.water = (self.water + meal.water).min(LIMIT);
        for (reserve, gain) in self.nutrients.iter_mut().zip(meal.nutrients) {
            *reserve = (*reserve + gain).min(LIMIT);
        }
    }

    pub(crate) fn tick(&mut self, tick: u64, metabolism_divisor: u32) {
        if tick == 0 {
            return;
        }
        let day = WORLD_DAY_TICKS * u64::from(metabolism_divisor);
        if tick.is_multiple_of(day / 12) {
            self.water = self.water.saturating_sub(1);
        }
        if tick.is_multiple_of(day / 4) {
            for reserve in &mut self.nutrients {
                *reserve = reserve.saturating_sub(1);
            }
        }
    }

    pub(crate) fn drain_water(&mut self) {
        self.water = self.water.saturating_sub(1);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Meal {
    pub food: u8,
    pub saturation: u8,
    // Protein, fat, vitamins, trace elements.
    pub nutrients: [u8; 4],
    pub water: u8,
    pub message: &'static str,
}

const fn meal(
    food: u8,
    saturation: u8,
    nutrients: [u8; 4],
    water: u8,
    message: &'static str,
) -> Meal {
    Meal {
        food,
        saturation,
        nutrients,
        water,
        message,
    }
}

pub(crate) fn profile(item: Item) -> Option<Meal> {
    Some(match item {
        Item::Bread => meal(5, 6, [0; 4], 0, "Bread eaten"),
        Item::StrawberryPastry => meal(6, 8, [1, 4, 4, 1], 1, "吃下草莓点心"),
        Item::Flatbread => meal(4, 5, [0, 0, 0, 1], 0, "Flatbread eaten"),
        Item::CompressedBiscuit => {
            meal(LIMIT, LIMIT, [LIMIT; 4], LIMIT, "Compressed biscuit eaten")
        }
        Item::HomestyleMeal => meal(8, 8, [5, 4, 6, 5], 2, "Homestyle meal eaten"),
        Item::DriedVegetables => meal(2, 2, [0, 0, 3, 1], 0, "Dried vegetables eaten"),
        Item::Porridge => meal(5, 6, [1, 0, 0, 1], 2, "Porridge eaten"),
        Item::RicePorridge => meal(5, 5, [1, 0, 0, 1], 3, "Rice porridge eaten"),
        Item::SoyPorridge => meal(6, 7, [5, 4, 1, 4], 3, "Soy porridge eaten"),
        Item::Cabbage => meal(2, 1, [0, 0, 5, 1], 2, "Cabbage eaten"),
        Item::Potato => meal(2, 2, [1, 0, 2, 1], 1, "Potato eaten"),
        Item::WaterCup => meal(0, 0, [0; 4], 8, "Water drunk"),
        Item::BoiledWaterCup => meal(0, 0, [0; 4], 8, "Boiled water drunk"),
        Item::BakedPotato => meal(4, 4, [1, 0, 2, 1], 1, "Baked potato eaten"),
        Item::RoastedFish => meal(4, 5, [6, 2, 0, 3], 1, "Roasted fish eaten"),
        Item::RoastedFishFillet => meal(3, 4, [4, 1, 0, 2], 1, "Roasted fish fillet eaten"),
        Item::RoastedEgg => meal(4, 5, [4, 3, 2, 2], 0, "Roasted egg eaten"),
        Item::RoastedMutton | Item::RoastedBoneInMutton => {
            meal(5, 6, [6, 3, 0, 4], 0, "Roasted mutton eaten")
        }
        Item::CookedBeef => meal(6, 7, [7, 3, 0, 5], 0, "Grilled beef eaten"),
        Item::RoastedBeefSteak => meal(7, 8, [8, 4, 0, 5], 0, "Grilled beef steak eaten"),
        Item::CookedPork => meal(5, 7, [5, 6, 0, 3], 0, "Grilled pork eaten"),
        Item::CookedChicken => meal(4, 5, [6, 2, 0, 3], 0, "Grilled chicken eaten"),
        Item::Apple => meal(3, 2, [0, 0, 4, 1], 2, "Apple eaten"),
        Item::MilkCup => meal(2, 3, [3, 4, 1, 2], 5, "Milk drunk"),
        Item::FreshCheese => meal(4, 5, [4, 5, 1, 3], 0, "Fresh cheese eaten"),
        Item::Beef | Item::RawBeefSteak | Item::Mutton => meal(3, 3, [5, 2, 0, 4], 0, "Meat eaten"),
        Item::Pork => meal(3, 4, [4, 5, 0, 3], 0, "Pork eaten"),
        Item::Fish | Item::RawChicken => meal(2, 3, [5, 1, 0, 2], 1, "Protein eaten"),
        Item::Egg => meal(2, 3, [3, 2, 2, 2], 0, "Egg eaten"),
        Item::FishStew => meal(6, 7, [6, 2, 4, 4], 4, "Fish stew eaten"),
        Item::Carrot => meal(2, 2, [0, 0, 5, 1], 1, "Carrot eaten"),
        Item::Tomato => meal(2, 1, [0, 0, 4, 0], 3, "Tomato eaten"),
        Item::Cucumber => meal(1, 1, [0, 0, 2, 0], 4, "Cucumber eaten"),
        Item::Onion => meal(1, 1, [0, 0, 3, 1], 1, "Onion eaten"),
        Item::FruitPlate => meal(4, 3, [0, 0, 10, 2], 3, "Fruit and vegetable plate eaten"),
        Item::Strawberry => meal(2, 1, [0, 0, 5, 1], 2, "Strawberry eaten"),
        Item::SugaredStrawberries => meal(3, 2, [2, 0, 5, 1], 2, "Sugared strawberries eaten"),
        Item::Watermelon => meal(3, 2, [0, 0, 3, 0], 5, "Watermelon eaten"),
        Item::Bean => meal(2, 3, [4, 1, 1, 3], 0, "Beans eaten"),
        Item::Peanut => meal(3, 4, [3, 6, 1, 1], 0, "Peanuts eaten"),
        Item::Kelp => meal(1, 1, [0, 0, 1, 6], 1, "Kelp eaten"),
        Item::WhiteMushroom => meal(1, 1, [1, 0, 1, 2], 1, "Mushroom eaten"),
        _ => return None,
    })
}
