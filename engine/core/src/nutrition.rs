use serde::{Deserialize, Serialize};

use crate::{StatusKind, WORLD_DAY_TICKS, content::Item, vitals::FoodPoints};

const LIMIT: u8 = 20;
const FULL_SERVINGS: u8 = 3;

/// Groups for repeated meals, independent of the inventory catalog.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FoodGroup {
    Staples,
    Produce,
    Legumes,
    Animal,
    Mixed,
    Water,
}

impl FoodGroup {
    fn single(self) -> bool {
        !matches!(self, Self::Mixed | Self::Water)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Staples => "谷薯",
            Self::Produce => "蔬果",
            Self::Legumes => "豆类与坚果",
            Self::Animal => "畜产与水产",
            Self::Mixed => "跨类配餐",
            Self::Water => "饮水",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Streak {
    group: FoodGroup,
    count: u8,
}

/// Projected gain before the usual saturation cap at the player's food level.
#[derive(Clone, Copy, Debug)]
pub struct MealPreview {
    pub group: FoodGroup,
    pub prior: u8,
    reserve: FoodPoints,
}

impl MealPreview {
    pub fn reduced(self) -> bool {
        self.prior == FULL_SERVINGS
    }

    pub fn saturation(self) -> f32 {
        self.reserve.into()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Nutrition {
    nutrients: [u8; 4],
    water: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    streak: Option<Streak>,
}

impl Default for Nutrition {
    fn default() -> Self {
        Self {
            nutrients: [12; 4],
            water: LIMIT,
            streak: None,
        }
    }
}

impl Nutrition {
    pub(crate) fn valid(self) -> bool {
        self.water <= LIMIT
            && self.nutrients.iter().all(|&value| value <= LIMIT)
            && self
                .streak
                .is_none_or(|s| s.group.single() && (1..=FULL_SERVINGS).contains(&s.count))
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

    pub(crate) fn preview(self, meal: Meal) -> MealPreview {
        let prior = self
            .streak
            .filter(|s| s.group == meal.group)
            .map_or(0, |s| s.count);
        let full = FoodPoints::whole(meal.saturation).ratio(meal.reserve_scale, 200);
        MealPreview {
            group: meal.group,
            prior,
            reserve: if prior == FULL_SERVINGS {
                full.half()
            } else {
                full
            },
        }
    }

    pub(crate) fn consume(&mut self, meal: Meal) -> FoodPoints {
        let preview = self.preview(meal);
        if meal.group != FoodGroup::Water {
            self.streak = meal.group.single().then_some(Streak {
                group: meal.group,
                count: (preview.prior + 1).min(FULL_SERVINGS),
            });
        }
        self.water = (self.water + meal.water).min(LIMIT);
        for (reserve, gain) in self.nutrients.iter_mut().zip(meal.nutrients) {
            *reserve = (*reserve + gain).min(LIMIT);
        }
        preview.reserve
    }

    #[cfg(test)]
    pub(crate) fn tick(&mut self, tick: u64, metabolism_divisor: u32) {
        self.tick_food(tick, metabolism_divisor, false);
    }
    pub(crate) fn tick_food(&mut self, tick: u64, metabolism_divisor: u32, spare: bool) {
        if tick == 0 {
            return;
        }
        let day = WORLD_DAY_TICKS * u64::from(metabolism_divisor);
        if tick.is_multiple_of(day / 12) {
            self.water = self.water.saturating_sub(1);
        }
        if !spare && tick.is_multiple_of(day / 4) {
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
    group: FoodGroup,
    pub food: u8,
    pub saturation: u8,
    pub(crate) reserve_scale: u32,
    // Protein, fat, vitamins, trace elements.
    pub nutrients: [u8; 4],
    pub water: u8,
    pub message: &'static str,
}

impl Meal {
    // The last diner gets the remainder of each integral nutrient. Both halves
    // together carry the same energy and nutrition as the original serving.
    pub(crate) fn portion(mut self, first: bool) -> Self {
        let share = |v: u8| if first { v / 2 } else { v.div_ceil(2) };
        self.food = share(self.food);
        self.nutrients = self.nutrients.map(share);
        self.water = share(self.water);
        self.reserve_scale /= 2;
        self
    }
}

const fn meal(
    group: FoodGroup,
    food: u8,
    saturation: u8,
    nutrients: [u8; 4],
    water: u8,
    message: &'static str,
) -> Meal {
    Meal {
        group,
        food,
        saturation,
        reserve_scale: 200,
        nutrients,
        water,
        message,
    }
}

pub(crate) const fn records_sources(item: Item) -> bool {
    matches!(
        item,
        Item::Porridge
            | Item::RoastedMeat
            | Item::RoastedFish
            | Item::MeatSoup
            | Item::FishSoup
            | Item::DriedFruit
            | Item::MeatWrap
            | Item::SeasonalFruitPlate
    )
}

pub(crate) fn prepared_profile(item: Item, sources: Option<[Option<Item>; 2]>) -> Option<Meal> {
    let mut base = profile(item)?;
    let Some(sources) = sources else {
        return Some(base);
    };
    let has = |ingredient| sources.contains(&Some(ingredient));
    match item {
        Item::Porridge if has(Item::Soybean) || has(Item::SoySlurry) || has(Item::Bean) => {
            let nutrients = if has(Item::Bean) {
                [5, 1, 2, 4]
            } else {
                [5, 4, 1, 4]
            };
            base = meal(FoodGroup::Mixed, 6, 7, nutrients, 3, "吃了加豆麦粥");
        }
        Item::RoastedFish if has(Item::Fish) => {
            base.food *= 2;
            base.saturation *= 2;
            base.nutrients = base.nutrients.map(|n| n * 2);
            base.water *= 2;
        }
        Item::RoastedMeat | Item::MeatSoup => {
            if let Some(raw) = sources.into_iter().flatten().find_map(profile) {
                base.nutrients = raw.nutrients;
                base.nutrients[0] = (base.nutrients[0] + 1).min(20);
            }
        }
        Item::FishSoup if has(Item::Cabbage) || has(Item::DriedVegetableMushrooms) => {
            base.group = FoodGroup::Mixed;
            base.nutrients[2] = 4;
        }
        Item::DriedFruit if has(Item::Strawberry) => base.nutrients[2] = 5,
        _ => {}
    }
    Some(base)
}

pub(crate) fn profile(item: Item) -> Option<Meal> {
    use FoodGroup::*;
    if item.is_retired() {
        return None;
    }
    Some(match item {
        Item::BoiledEgg => meal(Animal, 4, 4, [4, 3, 2, 2], 0, "吃了水煮蛋"),
        Item::SteamedEgg => meal(Animal, 5, 6, [5, 4, 2, 3], 3, "吃了葱花蒸蛋"),
        Item::MushroomSoup => meal(Produce, 5, 6, [1, 0, 6, 4], 4, "喝了白蘑菇汤"),
        Item::MashedPotatoes => meal(Staples, 5, 6, [2, 0, 2, 2], 1, "吃了马铃薯泥"),
        Item::SeasonalFruitPlate | Item::CucumberSalad => {
            meal(Produce, 5, 5, [1, 0, 7, 3], 3, "吃了果蔬")
        }
        Item::GrainBeanBowl | Item::MeatWrap | Item::Potstickers => {
            meal(Mixed, 8, 8, [5, 3, 5, 4], 1, "吃了厨房料理")
        }
        Item::WhiteCutChicken => meal(Animal, 7, 8, [7, 4, 2, 4], 1, "吃了白切鸡"),
        Item::BeefPotatoStew | Item::FreshFishPorridge => {
            meal(Mixed, 8, 8, [7, 4, 4, 5], 4, "吃了炖煮料理")
        }
        Item::HainanChickenRice
        | Item::SushiPlatter
        | Item::Burger
        | Item::EightTreasureCongee
        | Item::SweetSourRibs
        | Item::PanFriedBuns
        | Item::CenturyEggTofu
        | Item::LanzhouBeefNoodles
        | Item::CenturyEggPorkCongee
        | Item::ClaypotRice
        | Item::YellowBraisedChicken
        | Item::TomatoBeefBrisket
        | Item::RedBraisedPork
        | Item::PickledCabbageFish
        | Item::SteamedFish
        | Item::CaramelPudding
        | Item::HomestyleTofu
        | Item::TofuSoup
        | Item::BeefCurryRice
        | Item::CuminLamb
        | Item::SweetSourFish
        | Item::ApplePie
        | Item::Cheesecake
        | Item::FruitCake
        | Item::ShepherdsPie
        | Item::Pizza
        | Item::SoupDumplings
        | Item::ScallionPancake
        | Item::DanDanNoodles
        | Item::ZhajiangNoodles
        | Item::OilSplashedNoodles => meal(Mixed, 11, 11, [9, 6, 5, 6], 2, "吃了名菜"),
        Item::CookedHam | Item::AgedCheese => meal(Animal, 5, 6, [6, 4, 1, 4], 0, "吃了加工食品"),
        Item::Tofu | Item::CenturyEgg | Item::FermentedCabbage => {
            meal(Mixed, 4, 4, [4, 2, 3, 3], 1, "吃了备料")
        }
        Item::Bread => meal(Staples, 5, 6, [0; 4], 0, "Bread eaten"),
        Item::StrawberryPastry => meal(Mixed, 6, 8, [1, 4, 4, 1], 1, "吃下草莓点心"),
        Item::Flatbread => meal(Staples, 4, 5, [0, 0, 0, 1], 0, "Flatbread eaten"),
        Item::CompressedBiscuit => meal(
            Mixed,
            LIMIT,
            LIMIT,
            [LIMIT; 4],
            LIMIT,
            "Compressed biscuit eaten",
        ),
        Item::HomestyleMeal => meal(Mixed, 10, 10, [5, 4, 6, 5], 2, "Homestyle meal eaten"),
        Item::GrainPotatoCrisp => meal(Staples, 5, 5, [2, 0, 2, 2], 0, "吃下谷薯脆饼"),
        Item::BoiledMixedBeans => meal(Mixed, 4, 5, [5, 2, 1, 3], 1, "吃下煮熟的杂豆"),
        Item::CrispMixedBeans => meal(Mixed, 4, 4, [5, 2, 1, 3], 0, "吃下香脆豆"),
        Item::DriedVegetableMushrooms => meal(Produce, 4, 3, [1, 0, 7, 3], 0, "吃下什锦蔬菌干"),
        Item::GrainPotatoMash => meal(Staples, 6, 6, [2, 0, 2, 2], 4, "吃下谷薯糊"),
        Item::SweetBeanMash => meal(Mixed, 6, 7, [5, 2, 1, 3], 4, "吃下甜豆糊"),
        Item::VegetableMushroomSoup => meal(Mixed, 7, 7, [3, 0, 7, 4], 4, "喝下蔬菌浓汤"),
        Item::FishVegetableSoup => meal(Mixed, 7, 7, [6, 1, 7, 5], 4, "喝下什锦鱼汤"),
        Item::BeanFlatbread => meal(Mixed, 7, 8, [6, 4, 1, 4], 0, "吃下豆香烤饼"),
        Item::VegetableCrisp => meal(Mixed, 6, 7, [2, 3, 7, 4], 0, "吃下蔬香薄脆"),
        Item::JamBread => meal(Mixed, 6, 7, [1, 0, 5, 2], 1, "吃下果酱面包"),
        Item::JamFreshCheese => meal(Mixed, 5, 6, [4, 5, 5, 3], 0, "吃下果酱鲜奶酪"),
        Item::DriedVegetables => meal(Produce, 2, 2, [0, 0, 3, 1], 0, "Dried vegetables eaten"),
        Item::Porridge => meal(Staples, 5, 6, [1, 0, 0, 1], 2, "Porridge eaten"),
        Item::RicePorridge => meal(Staples, 5, 5, [1, 0, 0, 1], 3, "Rice porridge eaten"),
        Item::SoyPorridge => meal(Mixed, 6, 7, [5, 4, 1, 4], 3, "Soy porridge eaten"),
        Item::Cabbage => meal(Produce, 2, 1, [0, 0, 5, 1], 2, "Cabbage eaten"),
        Item::Potato => meal(Staples, 2, 2, [1, 0, 2, 1], 1, "Potato eaten"),
        Item::GlassRawWater | Item::WaterCup => meal(Water, 0, 0, [0; 4], 8, "Water drunk"),
        Item::GlassBoiledWater | Item::BoiledWaterCup => {
            meal(Water, 0, 0, [0; 4], 8, "Boiled water drunk")
        }
        Item::BakedPotato => meal(Staples, 4, 4, [1, 0, 2, 1], 1, "Baked potato eaten"),
        Item::RoastedFish => meal(Animal, 2, 3, [3, 1, 0, 2], 1, "吃了烤鱼"),
        Item::RoastedMeat => meal(Animal, 5, 6, [6, 3, 0, 3], 0, "吃了烤肉"),
        Item::MeatSoup => meal(Animal, 6, 6, [6, 3, 0, 3], 5, "喝了肉汤"),
        Item::FishSoup => meal(Animal, 6, 7, [6, 2, 0, 4], 4, "喝了鱼汤"),
        Item::DriedFruit => meal(Produce, 3, 3, [0, 0, 4, 2], 0, "吃了果干"),
        Item::RoastedFishFillet => meal(Animal, 3, 4, [4, 1, 0, 2], 1, "Roasted fish fillet eaten"),
        Item::RoastedEgg => meal(Animal, 4, 5, [4, 3, 2, 2], 0, "Roasted egg eaten"),
        Item::RoastedMutton | Item::RoastedBoneInMutton => {
            meal(Animal, 5, 6, [6, 3, 0, 4], 0, "Roasted mutton eaten")
        }
        Item::CookedBeef => meal(Animal, 6, 7, [7, 3, 0, 5], 0, "Grilled beef eaten"),
        Item::RoastedBeefSteak => meal(Animal, 7, 8, [8, 4, 0, 5], 0, "Grilled beef steak eaten"),
        Item::CookedPork => meal(Animal, 5, 7, [5, 6, 0, 3], 0, "Grilled pork eaten"),
        Item::CookedChicken => meal(Animal, 4, 5, [6, 2, 0, 3], 0, "Grilled chicken eaten"),
        Item::BeefSoup | Item::MuttonSoup | Item::PorkSoup | Item::ChickenSoup => {
            meal(Animal, 6, 6, [6, 3, 0, 3], 5, "喝了肉汤")
        }
        Item::CookedRice => meal(Staples, 5, 5, [1, 0, 0, 1], 1, "吃了白饭"),
        Item::RoastedPorkChop | Item::RoastedChickenPieces => {
            meal(Animal, 5, 5, [6, 3, 0, 3], 0, "吃了烤肉")
        }
        Item::SaltedPork => meal(Animal, 4, 4, [5, 3, 0, 3], 0, "吃了咸肉"),
        Item::PickledCabbage => meal(Mixed, 3, 3, [0, 0, 4, 2], 0, "吃了腌卷心菜"),
        Item::Apple => meal(Produce, 3, 2, [0, 0, 4, 1], 2, "Apple eaten"),
        Item::GlassMilk | Item::MilkCup => meal(Animal, 2, 3, [3, 4, 1, 2], 5, "Milk drunk"),
        Item::FreshCheese => meal(Animal, 4, 5, [4, 5, 1, 3], 0, "Fresh cheese eaten"),
        Item::Beef | Item::RawBeefSteak | Item::Mutton => {
            meal(Animal, 3, 3, [5, 2, 0, 4], 0, "Meat eaten")
        }
        Item::Pork => meal(Animal, 3, 4, [4, 5, 0, 3], 0, "Pork eaten"),
        Item::Fish | Item::RawChicken => meal(Animal, 2, 3, [5, 1, 0, 2], 1, "Protein eaten"),
        Item::Egg => meal(Animal, 2, 3, [3, 2, 2, 2], 0, "Egg eaten"),
        Item::FishStew => meal(Mixed, 6, 7, [6, 2, 4, 4], 4, "Fish stew eaten"),
        Item::Carrot => meal(Produce, 2, 2, [0, 0, 5, 1], 1, "Carrot eaten"),
        Item::Tomato => meal(Produce, 2, 1, [0, 0, 4, 0], 3, "Tomato eaten"),
        Item::Cucumber => meal(Produce, 1, 1, [0, 0, 2, 0], 4, "Cucumber eaten"),
        Item::Onion => meal(Produce, 1, 1, [0, 0, 3, 1], 1, "Onion eaten"),
        Item::FruitPlate => meal(
            Produce,
            4,
            3,
            [0, 0, 10, 2],
            3,
            "Fruit and vegetable plate eaten",
        ),
        Item::Strawberry => meal(Produce, 2, 1, [0, 0, 5, 1], 2, "Strawberry eaten"),
        Item::SugaredStrawberries => {
            meal(Produce, 3, 2, [2, 0, 5, 1], 2, "Sugared strawberries eaten")
        }
        Item::Watermelon => meal(Produce, 3, 2, [0, 0, 3, 0], 5, "Watermelon eaten"),
        Item::Bean => meal(Legumes, 2, 3, [4, 1, 1, 3], 0, "Beans eaten"),
        Item::Peanut => meal(Legumes, 3, 4, [3, 6, 1, 1], 0, "Peanuts eaten"),
        Item::Kelp => meal(Produce, 1, 1, [0, 0, 1, 6], 1, "Kelp eaten"),
        Item::WhiteMushroom => meal(Produce, 1, 1, [1, 0, 1, 2], 1, "Mushroom eaten"),
        _ => return None,
    })
}
