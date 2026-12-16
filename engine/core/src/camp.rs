use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, BlockState, CropKind, HorizontalFacing, SeedLine,
    content::{self, CAMPFIRE, Item, Stack},
    dairy::{CURD_SECONDS, DRAIN_SECONDS, Dairy, REST_SECONDS},
};

const CAMP_POT_CAPACITY: u8 = 4;
pub(crate) const JAR_WATER_CAPACITY: u8 = 2;
pub(crate) const WATERSKIN_CAPACITY: u8 = 4;
const STOVE_POT_CAPACITY: u8 = 6;
const BUCKET_POINTS_PER_CUP: u8 = 10;

pub const STOVE_POT_OFFSET: f32 = 11.0 / 16.0;
pub const STOVE_POT_BOUNDS: [[f32; 3]; 2] = [
    [3.0 / 16.0, 1.0, 3.0 / 16.0],
    [13.0 / 16.0, 25.0 / 16.0, 13.0 / 16.0],
];
pub(crate) const PILE_STICKS: u16 = 3;
const STOVE_FUEL_CAPACITY: u16 = 150;
const SECONDS_PER_FUEL_UNIT: u16 = 10;
pub const COOKING_RACK_SURFACE: f32 = 13.0 / 16.0;
const CHARCOAL_UNITS: u16 = 30;
const CAMP_FUEL_CAPACITY: u16 = 8 * CHARCOAL_UNITS;
const LOG_UNITS: u16 = 15;
pub(crate) fn log_or_charcoal_seconds(item: Item) -> Option<u16> {
    let units = match item {
        Item::Charcoal => CHARCOAL_UNITS,
        log if log.is_raw_log() => LOG_UNITS,
        _ => return None,
    };
    Some(units * SECONDS_PER_FUEL_UNIT)
}
const CAMP_LOGS: [Item; 10] = crate::content::ALL_LOGS;
const CUP_BOIL_SECONDS: u16 = 18;
const ROAST_SECONDS: u16 = 25;
const POT_BOIL_SECONDS: u16 = 14;
const POT_MEAL_SECONDS: u16 = 35;
const FAT_RENDER_SECONDS: u16 = 30;
const CANE_REDUCTION_SECONDS: u16 = 36;
const SUGAR_COOL_SECONDS: u16 = 8;
const CAMP_FUEL: &[Item] = &{
    let mut items = [Item::Stick; 2 + CAMP_LOGS.len()];
    items[items.len() - 1] = Item::Charcoal;
    let mut index = 0;
    while index < CAMP_LOGS.len() {
        items[index + 1] = CAMP_LOGS[index];
        index += 1;
    }
    items
};
pub(crate) const WATER_CUPS: &[Item] = &[Item::WaterCup, Item::BoiledWaterCup];
const DIRECT_DISHES: &[(Item, Item, u16)] = &[
    (Item::WaterCup, Item::BoiledWaterCup, CUP_BOIL_SECONDS),
    (Item::DryGrass, Item::PlantAsh, 12),
    (Item::Potato, Item::BakedPotato, ROAST_SECONDS),
    (Item::Fish, Item::RoastedFish, ROAST_SECONDS),
    (Item::FishMeat, Item::RoastedFish, ROAST_SECONDS),
    (Item::Egg, Item::RoastedEgg, ROAST_SECONDS),
    (Item::Mutton, Item::RoastedMeat, ROAST_SECONDS),
    (Item::BoneInMutton, Item::RoastedMeat, ROAST_SECONDS),
    (Item::Beef, Item::RoastedMeat, ROAST_SECONDS),
    (Item::RawBeefSteak, Item::RoastedMeat, ROAST_SECONDS),
    (Item::Pork, Item::RoastedMeat, ROAST_SECONDS),
    (Item::RawChicken, Item::RoastedMeat, ROAST_SECONDS),
    (Item::RawPorkChop, Item::RoastedMeat, ROAST_SECONDS),
    (Item::ChickenPieces, Item::RoastedMeat, ROAST_SECONDS),
    (Item::CoarseFlour, Item::Flatbread, ROAST_SECONDS),
];

pub fn grill_display_items() -> impl Iterator<Item = Item> {
    DIRECT_DISHES
        .iter()
        .filter(|(input, _, _)| *input != Item::WaterCup)
        .flat_map(|&(input, output, _)| [input, output])
}
const POT_DISHES: &[([Option<Item>; 2], Item)] = &[
    ([Some(Item::Wheat), None], Item::Porridge),
    ([Some(Item::Wheat), Some(Item::Soybean)], Item::Porridge),
    ([Some(Item::Wheat), Some(Item::Bean)], Item::Porridge),
    ([Some(Item::Wheat), Some(Item::SoySlurry)], Item::Porridge),
    ([Some(Item::Rice), None], Item::CookedRice),
    ([Some(Item::Beef), None], Item::MeatSoup),
    ([Some(Item::Mutton), None], Item::MeatSoup),
    ([Some(Item::Pork), None], Item::MeatSoup),
    ([Some(Item::RawChicken), None], Item::MeatSoup),
    ([Some(Item::CoarseSalt), None], Item::FineSalt),
    ([Some(Item::Fish), None], Item::FishSoup),
    ([Some(Item::FishMeat), None], Item::FishSoup),
    ([Some(Item::FishMeat), Some(Item::Cabbage)], Item::FishSoup),
    (
        [Some(Item::FishMeat), Some(Item::PotatoSlurry)],
        Item::FishSoup,
    ),
    (
        [Some(Item::FishMeat), Some(Item::DriedVegetableMushrooms)],
        Item::FishSoup,
    ),
    (
        [Some(Item::SugaredStrawberries), Some(Item::Watermelon)],
        Item::ConcentratedFruitPaste,
    ),
];

fn dish_seconds(item: Item) -> u16 {
    match item {
        Item::FineSalt => 30,
        Item::ConcentratedFruitPaste => 60,
        _ => POT_MEAL_SECONDS,
    }
}

fn dish_needs_water(item: Item) -> bool {
    item != Item::ConcentratedFruitPaste
}

fn dish_taken_by_hand(item: Item) -> bool {
    matches!(item, Item::ConcentratedFruitPaste | Item::FineSalt)
}

pub fn pot_meal_items() -> impl Iterator<Item = Item> {
    POT_DISHES
        .iter()
        .enumerate()
        .filter_map(|(index, &(_, item))| {
            (!POT_DISHES[..index].iter().any(|&(_, other)| item == other)).then_some(item)
        })
}

pub fn pot_surface_items() -> impl Iterator<Item = Item> {
    pot_meal_items().chain([Item::CaneJuiceCup, Item::RawSugar, Item::RenderedAnimalOil])
}

pub(crate) fn is_hot_meal(item: Item) -> bool {
    DIRECT_DISHES.iter().any(|&(input, output, _)| {
        !matches!(input, Item::WaterCup | Item::DryGrass) && output == item
    }) || (!dish_taken_by_hand(item) && POT_DISHES.iter().any(|&(_, output)| output == item))
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct WaterPortions {
    amount: u8,
    boiled: bool,
}

impl WaterPortions {
    pub const EMPTY: Self = Self {
        amount: 0,
        boiled: false,
    };

    pub fn is_empty(&self) -> bool {
        self.amount == 0
    }

    pub fn amount(self) -> u8 {
        self.amount
    }

    pub fn is_boiled(self) -> bool {
        self.boiled
    }

    pub fn label(self) -> String {
        self.label_for(JAR_WATER_CAPACITY)
    }

    pub fn label_for(self, capacity: u8) -> String {
        if self.is_empty() {
            return "Empty".to_owned();
        }
        let kind = if self.boiled { "boiled" } else { "raw" };
        format!("{kind} water {}/{capacity}", self.amount)
    }

    pub(crate) fn valid(self, capacity: u8) -> bool {
        self.amount <= capacity && (self.amount != 0 || !self.boiled)
    }

    pub(crate) fn cup(self) -> Item {
        if self.boiled {
            Item::BoiledWaterCup
        } else {
            Item::WaterCup
        }
    }

    pub(crate) fn fill(
        &mut self,
        cup: Item,
        capacity: u8,
        allow_mix: bool,
    ) -> Result<(), &'static str> {
        self.add(cup, 1, capacity, allow_mix)
    }

    fn add(
        &mut self,
        cup: Item,
        portions: u8,
        capacity: u8,
        allow_mix: bool,
    ) -> Result<(), &'static str> {
        if portions > capacity.saturating_sub(self.amount) {
            return Err("The vessel is full");
        }
        let boiled = cup == Item::BoiledWaterCup;
        if !allow_mix && !self.is_empty() && self.boiled != boiled {
            return Err("Empty the vessel before switching water types");
        }
        self.boiled = boiled && (self.is_empty() || self.boiled);
        self.amount += portions;
        Ok(())
    }

    pub(crate) fn draw(&mut self) -> Result<Item, &'static str> {
        if self.is_empty() {
            return Err("The vessel is empty");
        }
        let cup = self.cup();
        self.amount -= 1;
        if self.amount == 0 {
            self.boiled = false;
        }
        Ok(cup)
    }

    pub fn stack(self) -> Option<Stack> {
        (!self.is_empty()).then(|| Stack::new(self.cup(), u16::from(self.amount)))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CampTransfer {
    None,
    Consume,
    AddFood,
    Replace(Stack),
    Take(Stack),
    TakePair([Stack; 2]),
    WearDrill,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct DirectCook {
    input: Item,
    elapsed: u16,
    ready: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    watered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    food_batch: Option<crate::food_freshness::BatchSlice>,
}

impl DirectCook {
    fn recipe(input: Item) -> Option<(Item, u16)> {
        DIRECT_DISHES
            .iter()
            .find_map(|&(item, output, seconds)| (item == input).then_some((output, seconds)))
    }

    fn stack(self) -> Stack {
        let item = if self.ready {
            Self::recipe(self.input).expect("direct cooking recipe").0
        } else {
            self.input
        };
        let stack = with_batch(Stack::new(item, 1), self.food_batch);
        if self.ready {
            stack.with_food_sources([Some(self.input), None])
        } else {
            stack
        }
    }

    fn needs_water(self) -> bool {
        self.input == Item::CoarseFlour && !self.watered
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
struct Pot {
    water: WaterPortions,
    ingredients: [Option<Item>; 2],
    #[serde(default, skip_serializing_if = "empty_food_batches")]
    ingredient_batches: [Option<crate::food_freshness::BatchSlice>; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    meal_batch: Option<crate::food_freshness::BatchSlice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    meal_sources: Option<[Option<Item>; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    soybean_line: Option<SeedLine>,
    elapsed: u16,
    serving: Option<Item>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cane_juice: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    animal_fat: bool,
    #[serde(default, skip_serializing_if = "sugar_is_cool")]
    sugar_cooling: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dairy: Option<Dairy>,
}

fn sugar_is_cool(seconds: &u16) -> bool {
    *seconds == 0
}

fn empty_food_batches(batches: &[Option<crate::food_freshness::BatchSlice>; 2]) -> bool {
    batches.iter().all(Option::is_none)
}

fn with_batch(stack: Stack, batch: Option<crate::food_freshness::BatchSlice>) -> Stack {
    batch.map_or(stack, |batch| stack.with_food_batch(batch))
}

impl Pot {
    fn serving_stack(self) -> Option<Stack> {
        let item = self.serving?;
        let stack = Stack::new(item, 1).with_food_sources(self.meal_sources.unwrap_or_default());
        Some(with_batch(stack, self.meal_batch))
    }

    fn take_serving(&mut self) -> Option<Stack> {
        let stack = self.serving_stack()?;
        self.serving = None;
        self.meal_batch = None;
        self.meal_sources = None;
        Some(stack)
    }

    fn cooked_meal(ingredients: [Option<Item>; 2]) -> Option<Item> {
        POT_DISHES.iter().find_map(|&([first, second], output)| {
            (ingredients == [first, second] || second.is_some() && ingredients == [second, first])
                .then_some(output)
        })
    }

    fn ingredient(item: Item) -> bool {
        POT_DISHES
            .iter()
            .any(|(ingredients, _)| ingredients.contains(&Some(item)))
    }

    fn accepts(ingredients: [Option<Item>; 2]) -> bool {
        match ingredients {
            [None, None] => true,
            [Some(item), None] => Self::ingredient(item),
            _ => Self::cooked_meal(ingredients).is_some(),
        }
    }

    fn recipe(self, boil_minimum: u8) -> Option<(Option<Item>, u16)> {
        if self.serving.is_some() || self.dairy.is_some() {
            return None;
        }
        if self.cane_juice {
            return Some((Some(Item::RawSugar), CANE_REDUCTION_SECONDS));
        }
        if self.animal_fat {
            return Some((Some(Item::RenderedAnimalOil), FAT_RENDER_SECONDS));
        }
        if let Some(meal) = Self::cooked_meal(self.ingredients) {
            return (!dish_needs_water(meal) || !self.water.is_empty())
                .then_some((Some(meal), dish_seconds(meal)));
        }
        (self.ingredients == [None; 2] && self.water.amount >= boil_minimum && !self.water.boiled)
            .then_some((None, POT_BOIL_SECONDS))
    }

    fn ingredient_stack(self, slot: usize) -> Option<Stack> {
        let item = self.ingredients[slot]?;
        let stack = match (item, self.soybean_line) {
            (Item::Soybean, Some(line)) => Stack::soybean(line, 1),
            _ => Stack::new(item, 1),
        };
        Some(with_batch(stack, self.ingredient_batches[slot]))
    }

    fn add_ingredient(&mut self, stack: Stack) -> Result<(), &'static str> {
        let item = stack.item;
        if self.cane_juice || self.animal_fat {
            return Err("陶锅已有加工中的原料");
        }
        if self.serving.is_some() {
            return Err("Serve the cooked food first");
        }
        let mut ingredients = self.ingredients;
        let next = ingredients
            .iter_mut()
            .find(|slot| slot.is_none())
            .ok_or("The pot already has its ingredients")?;
        *next = Some(item);
        if !Self::accepts(ingredients) {
            return Err("This ingredient doesn't fit the current meal");
        }
        self.ingredients = ingredients;
        if item == Item::Soybean {
            self.soybean_line = stack
                .soybean_line()
                .filter(|line| *line != SeedLine::standard(CropKind::Soybean));
        }
        self.elapsed = 0;
        Ok(())
    }

    fn remove_ingredient(&mut self, slot: usize) -> Stack {
        let ingredient = self
            .ingredient_stack(slot)
            .expect("occupied ingredient slot");
        self.ingredients[slot] = None;
        self.ingredient_batches[slot] = None;
        self.elapsed = 0;
        if ingredient.item == Item::Soybean {
            self.soybean_line = None;
        }
        ingredient
    }

    fn take_water(&mut self) -> Result<Item, &'static str> {
        if self.ingredients.iter().any(Option::is_some) || self.serving.is_some() {
            return Err("The water is in use for cooking");
        }
        let cup = self.water.draw()?;
        self.elapsed = 0;
        Ok(cup)
    }

    fn empty(self) -> bool {
        self.water.is_empty()
            && self.ingredients == [None; 2]
            && self.serving.is_none()
            && !self.cane_juice
            && !self.animal_fat
            && self.dairy.is_none()
    }

    fn valid(self, capacity: u8, boil_minimum: u8) -> bool {
        self.water.valid(capacity)
            && self.dairy.is_none_or(|dairy| {
                dairy.valid()
                    && self.water.is_empty()
                    && self.ingredients == [None; 2]
                    && self.serving.is_none()
                    && !self.cane_juice
                    && !self.animal_fat
            })
            && Self::accepts(self.ingredients)
            && !(self.cane_juice && self.animal_fat)
            && (!(self.cane_juice || self.animal_fat)
                || self.water.is_empty() && self.ingredients == [None; 2] && self.serving.is_none())
            && (self.sugar_cooling == 0
                || self.serving == Some(Item::RawSugar) && self.sugar_cooling <= SUGAR_COOL_SECONDS)
            && (!matches!(self.serving, Some(Item::RawSugar | Item::RenderedAnimalOil))
                || self.water.is_empty())
            && self.soybean_line.is_none_or(|line| {
                line.valid()
                    && line.crop == CropKind::Soybean
                    && self.ingredients.contains(&Some(Item::Soybean))
            })
            && self.serving.is_none_or(|item| {
                pot_meal_items().any(|meal| meal == item)
                    || matches!(item, Item::RawSugar | Item::RenderedAnimalOil)
            })
            && (self.serving.is_none() || self.ingredients == [None; 2])
            && (self.elapsed == 0
                || self
                    .recipe(boil_minimum)
                    .is_some_and(|(_, duration)| self.elapsed < duration))
    }
}

fn read_log_fuel<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<[u16; CAMP_LOGS.len()], D::Error> {
    let saved = Vec::<u16>::deserialize(input)?;
    if saved.len() > CAMP_LOGS.len() {
        return Err(serde::de::Error::custom("unknown log fuel slots"));
    }
    let mut all = [0; CAMP_LOGS.len()];
    all[..saved.len()].copy_from_slice(&saved);
    Ok(all)
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Campfire {
    pub position: BlockPosition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stove: Option<HorizontalFacing>,
    fuel: u16,
    #[serde(default)]
    starter_sticks: u16,
    #[serde(default)]
    fuel_version: u8,
    #[serde(default, deserialize_with = "read_log_fuel")]
    logs: [u16; CAMP_LOGS.len()],
    #[serde(default)]
    charcoal: u16,
    tinder: Option<Item>,
    lit: bool,
    #[serde(rename = "idle")]
    fuel_elapsed: u16,
    direct: Option<DirectCook>,
    rack: bool,
    pot: Option<Pot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    steam_until: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CampRackDisplay {
    Food(Item),
    Cup(Item),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CampCompletion {
    Ash,
    CupWater,
    PotWater,
    Food,
    Reduction,
    Curds,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CampVapor {
    Smoke { mounted: bool },
    CupSteam,
    PotSteam,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CampPotDisplay {
    pub water: WaterPortions,
    pub capacity: u8,
    pub meal: Option<Item>,
    pub dairy: bool,
}

pub struct CampfireView {
    pub title: &'static str,
    pub stove_pot: Option<CampPotDisplay>,
    pub status: &'static str,
    pub burn_seconds: Option<u16>,
    pub progress: Option<f32>,
    pub contents: [Option<Stack>; 7 + CAMP_LOGS.len()],
}

impl CampfireView {
    pub(crate) fn describe(self, view: &mut crate::inspection::BlockInspection) {
        view.text(self.status);
        if let Some(pot) = self.stove_pot.filter(|pot| !pot.dairy) {
            view.details
                .push(crate::inspection::InspectionDetail::Ratio {
                    label: if pot.water.is_boiled() {
                        "锅中熟水"
                    } else {
                        "锅中水量"
                    },
                    current: u32::from(pot.water.amount()),
                    maximum: u32::from(pot.capacity),
                });
        }
        if let Some(seconds) = self.burn_seconds {
            view.details
                .push(crate::inspection::InspectionDetail::Duration {
                    label: "Burn time left",
                    seconds,
                });
        }
        view.items(self.contents, false);
    }
}

impl Campfire {
    pub fn new(position: BlockPosition) -> Self {
        Self {
            position,
            stove: None,
            fuel: PILE_STICKS,
            starter_sticks: PILE_STICKS,
            fuel_version: 2,
            logs: [0; CAMP_LOGS.len()],
            charcoal: 0,
            tinder: None,
            lit: false,
            fuel_elapsed: 0,
            direct: None,
            rack: false,
            pot: None,
            steam_until: None,
        }
    }

    pub(crate) fn new_stove(position: BlockPosition, facing: HorizontalFacing) -> Self {
        Self {
            stove: Some(facing),
            fuel: 0,
            starter_sticks: 0,
            ..Self::new(position)
        }
    }

    pub(crate) fn is_stove(&self) -> bool {
        self.stove.is_some()
    }

    fn pot_capacity(&self) -> u8 {
        if self.is_stove() {
            STOVE_POT_CAPACITY
        } else {
            CAMP_POT_CAPACITY
        }
    }

    fn boil_minimum(&self) -> u8 {
        if self.is_stove() { 1 } else { 2 }
    }

    pub fn state(&self) -> BlockState {
        if let Some(facing) = self.stove {
            return content::stove_state(facing, self.lit, self.pot.is_some());
        }
        let base = match self.pot {
            Some(pot) => match pot.water.amount {
                1 => content::CAMPFIRE_POT_ONE,
                0 => content::CAMPFIRE_POT,
                _ => content::CAMPFIRE_POT_TWO,
            },
            None if self.rack => content::CAMPFIRE_RACK,
            None => CAMPFIRE,
        };
        base + u32::from(self.lit)
    }

    pub(crate) fn restore_saved_state(&mut self) {
        if self.fuel_version == 0 {
            // Old worlds stored log and charcoal in 45-second units with the same order of fuel use.
            for log in &mut self.logs {
                *log = log.saturating_mul(LOG_UNITS / 3);
            }
            self.charcoal = self.charcoal.saturating_mul(CHARCOAL_UNITS / 6);
            self.fuel_elapsed = self.fuel_elapsed.saturating_mul(SECONDS_PER_FUEL_UNIT) / 45;
        }
        if self.fuel_version < 2 {
            // Earlier saves did not distinguish the pile from subsequently added sticks.
            self.starter_sticks = if self.is_stove() {
                0
            } else {
                self.fuel.min(PILE_STICKS)
            };
            self.fuel_version = 2;
        }
        let boil_minimum = self.boil_minimum();
        if let Some(pot) = &mut self.pot
            && let Some((None, duration)) = pot.recipe(boil_minimum)
        {
            pot.elapsed = pot.elapsed.min(duration - 1);
        }
    }

    pub fn valid(&self) -> bool {
        self.fuel_version == 2
            && self.starter_sticks <= self.fuel.min(PILE_STICKS)
            && self.fuel_left() <= self.fuel_capacity()
            && (!self.lit || self.fuel_left() != 0)
            && self.fuel_elapsed < SECONDS_PER_FUEL_UNIT
            && self.tinder.is_none_or(Item::is_tinder)
            && self.direct.is_none_or(|cook| {
                self.pot.is_none()
                    && (!cook.watered || cook.input == Item::CoarseFlour)
                    && (!cook.needs_water() || (cook.elapsed == 0 && !cook.ready))
                    && DirectCook::recipe(cook.input).is_some_and(|(_, duration)| {
                        if cook.ready {
                            cook.elapsed == duration
                        } else {
                            cook.elapsed < duration
                        }
                    })
            })
            && (!self.is_stove() || (!self.rack && self.direct.is_none()))
            && self.pot.is_none_or(|pot| {
                (self.rack || self.is_stove())
                    && pot.valid(self.pot_capacity(), self.boil_minimum())
            })
    }

    pub fn extinguish(&mut self) -> bool {
        std::mem::replace(&mut self.lit, false)
    }

    pub(crate) fn pot_meal(&self) -> Option<Item> {
        let pot = self.pot?;
        if pot.cane_juice {
            return Some(Item::CaneJuiceCup);
        }
        pot.serving.or_else(|| pot.recipe(self.boil_minimum())?.0)
    }

    pub(crate) fn pot_display(&self) -> Option<CampPotDisplay> {
        let pot = self.pot?;
        Some(CampPotDisplay {
            water: pot.water,
            capacity: self.pot_capacity(),
            dairy: pot.dairy.is_some(),
            meal: self.pot_meal().or(pot.dairy.map(|_| Item::FreshCheese)),
        })
    }

    pub fn grilled_food(&self) -> Option<Item> {
        let cook = self
            .direct
            .filter(|cook| self.rack && cook.input != Item::WaterCup)?;
        if cook.ready {
            DirectCook::recipe(cook.input).map(|(output, _)| output)
        } else {
            Some(cook.input)
        }
    }

    pub fn rack_display(&self) -> Option<CampRackDisplay> {
        if !self.rack || self.pot.is_some() {
            return None;
        }
        if let Some(food) = self.grilled_food() {
            return Some(CampRackDisplay::Food(food));
        }
        self.direct
            .filter(|cook| cook.input == Item::WaterCup)
            .map(|cook| CampRackDisplay::Cup(cook.stack().item))
    }

    pub(crate) fn has_rack(&self) -> bool {
        self.rack
    }

    pub(crate) fn mark_steaming(&mut self, tick: u64) {
        self.steam_until = Some(tick.saturating_add(8 * 20));
    }

    pub(crate) fn vapors(&self, tick: u64) -> [Option<CampVapor>; 2] {
        let smoke = self.lit.then_some(CampVapor::Smoke { mounted: self.rack });
        let steam = if self.lit || self.steam_until.is_some_and(|until| tick < until) {
            if self.pot.is_some_and(|pot| {
                pot.sugar_cooling != 0
                    || pot.serving.is_some_and(is_hot_meal)
                    || (!pot.water.is_empty() && pot.water.boiled)
            }) {
                Some(CampVapor::PotSteam)
            } else if self.rack
                && self
                    .direct
                    .is_some_and(|cook| cook.input == Item::WaterCup && cook.ready)
            {
                Some(CampVapor::CupSteam)
            } else {
                None
            }
        } else {
            None
        };
        [smoke, steam]
    }

    pub(crate) fn needs_time(&self) -> bool {
        self.lit
            || self.pot.is_some_and(|pot| {
                pot.sugar_cooling != 0 || pot.dairy.is_some_and(Dairy::advances_off_heat)
            })
    }

    #[cfg(test)]
    pub fn tick_second(&mut self, raining: bool) -> Option<CampCompletion> {
        self.step_second(raining, true)
    }

    pub(crate) fn tag_ingredient(&mut self, stack: Stack) {
        if let Some(pot) = &mut self.pot {
            if let Some(dairy) = &mut pot.dairy {
                dairy.tag(stack);
                return;
            }
            let slot = if pot.ingredients[1].is_some() { 1 } else { 0 };
            pot.ingredient_batches[slot] = stack.food_batch();
        } else if let Some(cook) = &mut self.direct {
            cook.food_batch = stack.food_batch();
        }
    }

    pub(crate) fn food_stacks(&self) -> impl Iterator<Item = Stack> {
        let pot_items = [0, 1].map(|slot| self.pot.and_then(|pot| pot.ingredient_stack(slot)));
        let meal = self.pot.and_then(Pot::serving_stack);
        [
            self.direct.map(DirectCook::stack),
            pot_items[0],
            pot_items[1],
            meal,
        ]
        .into_iter()
        .flatten()
        .chain(
            self.pot
                .and_then(|pot| pot.dairy)
                .into_iter()
                .flat_map(Dairy::inputs),
        )
    }

    pub(crate) fn food_valid(&self, book: &crate::food_freshness::FoodBook) -> bool {
        self.food_stacks().all(|stack| book.valid(stack))
    }

    pub(crate) fn remove_rotten_food(
        &mut self,
        food: &crate::food_freshness::FoodBook,
    ) -> Vec<Stack> {
        let mut returned = Vec::new();
        let mut rotten = 0;
        if self
            .direct
            .is_some_and(|cook| food.rotten_count(cook.stack()) != 0)
        {
            self.direct = None;
            rotten += 1;
        }
        if let Some(pot) = &mut self.pot {
            for index in (0..2).rev() {
                if pot
                    .ingredient_stack(index)
                    .is_some_and(|stack| food.rotten_count(stack) != 0)
                {
                    pot.remove_ingredient(index);
                    rotten += 1;
                }
            }
            if pot
                .serving_stack()
                .is_some_and(|stack| food.rotten_count(stack) != 0)
            {
                pot.take_serving();
                rotten += 1;
            }
            if let Some(dairy) = pot.dairy
                && dairy.inputs().any(|stack| food.rotten_count(stack) != 0)
            {
                pot.dairy = None;
                for stack in dairy.inputs() {
                    if food.rotten_count(stack) != 0 {
                        rotten += 1;
                    } else if stack.item == Item::Apple {
                        returned.push(stack);
                    }
                }
                if dairy.filter_present() {
                    returned.push(Stack::new(Item::FilterCloth, 1));
                }
            }
        }
        if rotten != 0 {
            returned.push(Stack::new(Item::RottenFood, rotten));
        }
        returned
    }

    pub(crate) fn tick_with_food(
        &mut self,
        raining: bool,
        book: &mut crate::food_freshness::FoodBook,
    ) -> Option<CampCompletion> {
        use crate::food_freshness::Storage;
        let original_milk = self.pot.and_then(|pot| pot.dairy).map(Dairy::food);
        let curdled = self
            .pot
            .as_mut()
            .and_then(|pot| pot.dairy.as_mut())
            .is_some_and(|dairy| dairy.fresh(book) && dairy.rest_or_drain());
        let can_cook = self
            .direct
            .is_none_or(|cook| cook.ready || book.fresh_enough(cook.stack()))
            && self.pot.is_none_or(|pot| {
                (0..2)
                    .filter_map(|slot| pot.ingredient_stack(slot))
                    .all(|stack| book.fresh_enough(stack))
                    && pot.dairy.is_none_or(|dairy| dairy.fresh(book))
            });
        let completed = self
            .step_second(raining, can_cook)
            .or(curdled.then_some(CampCompletion::Curds));
        if completed == Some(CampCompletion::Food) {
            let storage = Storage::Air(self.position);
            if let Some(cook) = &mut self.direct {
                cook.food_batch = book.relocate(cook.stack(), storage).food_batch();
            } else if let Some(pot) = &mut self.pot
                && let Some(item) = pot.serving
            {
                pot.meal_batch = book.relocate(Stack::new(item, 1), storage).food_batch();
            }
        }
        if completed == Some(CampCompletion::Curds)
            && let Some(dairy) = self.pot.as_mut().and_then(|pot| pot.dairy.as_mut())
            && let Some(milk) = original_milk
        {
            let cheese = book.prepare_raw(milk, dairy.food());
            dairy.tag(book.relocate(cheese, Storage::Air(self.position)));
        }
        completed
    }

    fn step_second(&mut self, raining: bool, can_cook: bool) -> Option<CampCompletion> {
        if let Some(pot) = &mut self.pot {
            pot.sugar_cooling = pot.sugar_cooling.saturating_sub(1);
        }
        if !self.lit {
            return None;
        }
        if raining {
            self.extinguish();
            return None;
        }
        let completed = if can_cook { self.tick_cooking() } else { None };
        self.fuel_elapsed += 1;
        if self.fuel_elapsed == SECONDS_PER_FUEL_UNIT {
            self.spend_fuel();
        }
        completed
    }

    fn tick_cooking(&mut self) -> Option<CampCompletion> {
        if self.rack
            && let Some(cook) = &mut self.direct
            && !cook.ready
            && !cook.needs_water()
        {
            let (_, duration) = DirectCook::recipe(cook.input).expect("direct cooking recipe");
            cook.elapsed += 1;
            if cook.elapsed == duration {
                cook.ready = true;
                cook.food_batch = None;
                return Some(if cook.input == Item::WaterCup {
                    CampCompletion::CupWater
                } else if cook.input == Item::DryGrass {
                    CampCompletion::Ash
                } else {
                    CampCompletion::Food
                });
            }
            return None;
        }
        if let Some(dairy) = self.pot.as_mut().and_then(|pot| pot.dairy.as_mut()) {
            dairy.heat();
            return None;
        }
        let boil_minimum = self.boil_minimum();
        if let Some(pot) = &mut self.pot
            && let Some((serving, duration)) = pot.recipe(boil_minimum)
        {
            pot.elapsed += 1;
            if pot.elapsed == duration {
                if pot.cane_juice {
                    pot.cane_juice = false;
                    pot.serving = serving;
                    pot.elapsed = 0;
                    pot.sugar_cooling = SUGAR_COOL_SECONDS;
                    return Some(CampCompletion::Reduction);
                }
                if pot.animal_fat {
                    pot.animal_fat = false;
                    pot.serving = serving;
                    pot.elapsed = 0;
                    return Some(CampCompletion::Reduction);
                }
                if let Some(meal) = serving {
                    pot.meal_sources =
                        crate::nutrition::records_sources(meal).then_some(pot.ingredients);
                    pot.ingredients = [None; 2];
                    pot.ingredient_batches = [None; 2];
                    pot.soybean_line = None;
                    if dish_needs_water(meal) {
                        pot.water.draw().expect("meal has water");
                    }
                }
                if !pot.water.is_empty() {
                    pot.water.boiled = true;
                }
                pot.serving = serving;
                pot.elapsed = 0;
                return Some(if serving.is_none() {
                    CampCompletion::PotWater
                } else {
                    CampCompletion::Food
                });
            }
        }
        None
    }

    pub(crate) fn cooking_progress(&self, second_fraction: f32) -> Option<f32> {
        let (elapsed, duration, advancing) = if let Some(cook) = self.direct {
            if cook.needs_water() {
                return None;
            }
            (
                cook.elapsed,
                DirectCook::recipe(cook.input)?.1,
                self.lit && self.rack,
            )
        } else {
            let pot = self.pot?;
            if let Some(dairy) = pot.dairy {
                return dairy.progress(self.lit, second_fraction);
            }
            let total = CANE_REDUCTION_SECONDS + SUGAR_COOL_SECONDS;
            if pot.sugar_cooling != 0 {
                (total - pot.sugar_cooling, total, true)
            } else if pot.cane_juice {
                (pot.elapsed, total, self.lit)
            } else {
                (pot.elapsed, pot.recipe(self.boil_minimum())?.1, self.lit)
            }
        };
        let extra = if advancing && elapsed < duration {
            second_fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Some((f32::from(elapsed) + extra) / f32::from(duration))
    }

    fn spend_fuel(&mut self) {
        self.fuel_elapsed = 0;
        if self.fuel > 0 {
            self.fuel -= 1;
            self.starter_sticks = self.starter_sticks.saturating_sub(1);
        } else if let Some(log) = self.logs.iter_mut().find(|fuel| **fuel > 0) {
            *log -= 1;
        } else {
            self.charcoal -= 1;
        }
        if self.fuel_left() == 0 {
            self.lit = false;
        }
    }

    fn fuel_capacity(&self) -> u16 {
        if self.is_stove() {
            STOVE_FUEL_CAPACITY
        } else {
            CAMP_FUEL_CAPACITY + self.starter_sticks
        }
    }

    fn fuel_left(&self) -> u16 {
        self.logs
            .iter()
            .copied()
            .fold(self.fuel.saturating_add(self.charcoal), u16::saturating_add)
    }

    pub(crate) fn spoiled_dairy(&self, book: &crate::food_freshness::FoodBook) -> bool {
        self.pot
            .and_then(|pot| pot.dairy)
            .is_some_and(|dairy| !dairy.ready() && !dairy.fresh(book))
    }

    pub(crate) fn use_with_food(
        &mut self,
        held: Option<Stack>,
        book: &crate::food_freshness::FoodBook,
    ) -> Result<(CampTransfer, &'static str), &'static str> {
        if self.spoiled_dairy(book)
            && let Some(pot) = &mut self.pot
        {
            return if held.is_none() {
                Ok(Dairy::discard(&mut pot.dairy))
            } else {
                Err("锅中牛奶或凝乳已腐败，用空手清锅")
            };
        }
        self.use_item(held)
    }

    pub fn use_item(
        &mut self,
        held: Option<Stack>,
    ) -> Result<(CampTransfer, &'static str), &'static str> {
        use CampTransfer::{Consume, WearDrill};
        let Some(stack) = held else {
            return self.use_empty_hand();
        };
        let item = stack.item;
        match item {
            item if CAMP_FUEL.contains(&item) => {
                let units = match item {
                    Item::Stick => 1,
                    Item::Charcoal => CHARCOAL_UNITS,
                    _ => LOG_UNITS,
                };
                if self.fuel_left() + units > self.fuel_capacity() {
                    return Err("The firewood pile is full");
                }
                match item {
                    Item::Charcoal => self.charcoal += units,
                    Item::Stick => self.fuel += units,
                    log => {
                        let index = CAMP_LOGS
                            .iter()
                            .position(|&variant| variant == log)
                            .expect("firewood is a registered log");
                        self.logs[index] += units;
                    }
                }
                Ok((Consume, "Campfire fuel added"))
            }
            item if item.is_tinder() && !self.lit && self.tinder.is_none() => {
                self.tinder = Some(item);
                Ok((Consume, "Campfire tinder added"))
            }
            Item::FireDrill | Item::Igniter => {
                if self.lit || self.fuel_left() == 0 || self.tinder.is_none() {
                    return Err("The unlit pile needs fuel and tinder");
                }
                self.lit = true;
                self.tinder = None;
                Ok((WearDrill, "Campfire lit"))
            }
            Item::CookingRack => Err("蹲下右键装烤架"),
            Item::CeramicPot
                if (self.rack || self.is_stove())
                    && self.pot.is_none()
                    && self.direct.is_none() =>
            {
                self.pot = Some(Pot::default());
                Ok((Consume, "Cooking pot mounted"))
            }
            _ if self.pot.is_some() => self.use_pot(stack),
            _ if self.is_stove() => Err("Mount a clay pot on the stove first"),
            Item::BoiledWaterCup
                if let Some(cook) = &mut self.direct
                    && cook.needs_water() =>
            {
                cook.watered = true;
                Ok((
                    CampTransfer::Replace(Stack::new(Item::Cup, 1)),
                    "Boiled water added to flour",
                ))
            }
            Item::WaterCup if self.direct.is_some_and(DirectCook::needs_water) => {
                Err("Use a cup of boiled water")
            }
            _ if DirectCook::recipe(item).is_some() => {
                if item == Item::DryGrass && !self.lit {
                    return Err("点火后再放干草烧灰");
                }
                if !self.rack {
                    return Err("先在火堆上装烤架");
                }
                if self.direct.is_some() {
                    return Err("先取下烤架上的食物或木杯");
                }
                self.direct = Some(DirectCook {
                    input: item,
                    elapsed: 0,
                    ready: false,
                    watered: false,
                    food_batch: None,
                });
                if item == Item::WaterCup {
                    Ok((Consume, "Water cup placed on cooking rack"))
                } else {
                    if item == Item::DryGrass {
                        return Ok((Consume, "干草已放上烤架"));
                    }
                    Ok((CampTransfer::AddFood, "Food placed on cooking rack"))
                }
            }
            Item::Cup
                if self
                    .direct
                    .is_some_and(|cook| cook.input == Item::WaterCup && cook.ready) =>
            {
                Err("Use an empty hand to take the heated cup")
            }
            _ => Err("This item has no use at the campfire"),
        }
    }

    fn use_pot(&mut self, stack: Stack) -> Result<(CampTransfer, &'static str), &'static str> {
        use CampTransfer::{AddFood, Replace};
        let capacity = self.pot_capacity();
        let pot = self.pot.as_mut().expect("mounted pot");
        if pot.dairy.is_some() {
            return Dairy::interact(&mut pot.dairy, Some(stack));
        }
        match stack.item {
            Item::MilkCup if pot.empty() => {
                pot.dairy = Some(Dairy::milk(stack));
                Ok((
                    Replace(Stack::new(Item::Cup, 1)),
                    "牛奶倒入陶锅，空杯已返还",
                ))
            }
            Item::MilkCup => Err("需要空陶锅接牛奶"),
            Item::RawAnimalFat => {
                if !pot.empty() {
                    return Err("请先清空陶锅");
                }
                pot.animal_fat = true;
                Ok((AddFood, "动物脂肪已放进陶锅"))
            }
            Item::Cup if pot.serving == Some(Item::RenderedAnimalOil) => {
                pot.serving = None;
                Ok((
                    Replace(Stack::new(Item::RenderedAnimalOil, 1)),
                    "已用木杯取出动物油",
                ))
            }
            Item::CaneJuiceCup => {
                if !pot.empty() {
                    return Err("请先清空陶锅");
                }
                pot.cane_juice = true;
                Ok((Replace(Stack::new(Item::Cup, 1)), "蔗汁已倒入陶锅"))
            }
            Item::Cup if pot.cane_juice => {
                pot.cane_juice = false;
                pot.elapsed = 0;
                Ok((Replace(Stack::new(Item::CaneJuiceCup, 1)), "蔗汁已盛回木杯"))
            }
            item if item.is_water_cup()
                && pot.serving.is_none()
                && !pot.cane_juice
                && !pot.animal_fat =>
            {
                pot.water
                    .fill(crate::glass::water(stack.item), capacity, true)?;
                pot.elapsed = 0;
                Ok((
                    Replace(Stack::new(crate::glass::empty_cup(stack.item), 1)),
                    "Water poured into pot",
                ))
            }
            Item::Cup | Item::GlassCup => Ok((
                Replace(Stack::new(
                    crate::glass::in_cup(stack.item, pot.take_water()?),
                    1,
                )),
                "Cup filled from pot",
            )),
            Item::Waterskin | Item::DurableWaterskin => {
                let mut water = stack.water_portions();
                let cup = pot.take_water()?;
                water.fill(
                    cup,
                    stack.item.water_capacity().expect("water vessel"),
                    false,
                )?;
                Ok((
                    Replace(stack.with_water(water)),
                    "Waterskin filled from pot",
                ))
            }
            Item::WoodenBucket if pot.serving.is_none() && !pot.cane_juice && !pot.animal_fat => {
                let stock = stack.bucket_water();
                let portions =
                    (stock / BUCKET_POINTS_PER_CUP).min(capacity.saturating_sub(pot.water.amount));
                if portions == 0 {
                    return Err(if pot.water.amount == capacity {
                        "The vessel is full"
                    } else {
                        "The wooden bucket needs at least one cup of water"
                    });
                }
                pot.water.add(Item::WaterCup, portions, capacity, true)?;
                pot.elapsed = 0;
                Ok((
                    Replace(stack.with_bucket_water(stock - portions * BUCKET_POINTS_PER_CUP)),
                    "Water poured into pot",
                ))
            }
            Item::Bowl => {
                if pot.serving == Some(Item::RenderedAnimalOil) {
                    return Err("用木杯取出动物油");
                }
                if pot.serving == Some(Item::RawSugar) {
                    return Err("粗糖冷却后用空手取");
                }
                if pot.serving.is_some_and(dish_taken_by_hand) {
                    return Err("用空手取出这一份成品");
                }
                if let Some(slot) = pot.ingredients.iter().rposition(Option::is_some)
                    && matches!(
                        pot.ingredients[slot],
                        Some(Item::SoySlurry | Item::PotatoSlurry)
                    )
                {
                    return Ok((Replace(pot.remove_ingredient(slot)), "已盛回生浆"));
                }
                let meal = pot.take_serving().ok_or("The pot has no ready meal")?;
                Ok((Replace(meal), "Meal served"))
            }
            Item::SoySlurry | Item::PotatoSlurry => {
                pot.add_ingredient(stack)?;
                Ok((Replace(Stack::new(Item::Bowl, 1)), "生浆入锅，已返还木碗"))
            }
            item if Pot::ingredient(item) => {
                pot.add_ingredient(stack)?;
                Ok((AddFood, "Ingredient added to pot"))
            }
            _ => Err("Use a cup, jar, bowl or a compatible ingredient"),
        }
    }

    fn use_empty_hand(&mut self) -> Result<(CampTransfer, &'static str), &'static str> {
        use CampTransfer::{None, Take};
        if let Some(cook) = self.direct.filter(|cook| cook.ready) {
            self.direct = Option::None;
            return Ok((Take(cook.stack()), "Food or water taken"));
        }
        if self.direct.is_some_and(|cook| cook.watered) {
            return Err(if self.lit {
                "Flatbread is still cooking"
            } else {
                "Relight the campfire to finish the flatbread"
            });
        }
        if let Some(cook) = self.direct.take() {
            return Ok((Take(cook.stack()), "Unfinished food or water taken"));
        }
        if let Some(pot) = &mut self.pot {
            if pot.dairy.is_some() {
                return Dairy::interact(&mut pot.dairy, Option::None);
            }
            if pot.animal_fat {
                pot.animal_fat = false;
                pot.elapsed = 0;
                return Ok((
                    Take(Stack::new(Item::RawAnimalFat, 1)),
                    "已取回未炼的动物脂肪",
                ));
            }
            if pot.serving == Some(Item::RenderedAnimalOil) {
                return Err("用木杯取出动物油");
            }
            if pot.serving == Some(Item::RawSugar) {
                if pot.sugar_cooling != 0 {
                    return Err("粗糖正在冷却");
                }
                pot.serving = Option::None;
                return Ok((Take(Stack::new(Item::RawSugar, 1)), "已取出粗糖"));
            }
            if pot.serving.is_some_and(dish_taken_by_hand) {
                return Ok((
                    Take(pot.take_serving().expect("prepared pot product")),
                    "已取出锅内成品",
                ));
            }
            if let Some(slot) = pot.ingredients.iter().rposition(Option::is_some) {
                if matches!(
                    pot.ingredients[slot],
                    Some(Item::SoySlurry | Item::PotatoSlurry)
                ) {
                    return Err("用空木碗盛回生浆");
                }
                return Ok((
                    Take(pot.remove_ingredient(slot)),
                    "Uncooked ingredient taken",
                ));
            }
            if !pot.empty() {
                return Err("Empty the pot with a cup or bowl before taking it down");
            }
            self.pot = Option::None;
            return Ok((
                Take(Stack::new(Item::CeramicPot, 1)),
                "Cooking pot taken down",
            ));
        }
        Ok((
            None,
            if self.lit {
                "Campfire is lit"
            } else {
                "Load fuel and tinder to light the campfire"
            },
        ))
    }

    pub(crate) fn use_rack(
        &mut self,
        held: Option<Stack>,
    ) -> Result<(CampTransfer, &'static str), &'static str> {
        if self.is_stove() {
            return Err("烤架装在火堆上");
        }
        if let Some(stack) = held {
            if stack.item != Item::CookingRack {
                return Err("空手收取烤架");
            }
            if self.rack {
                return Err("火堆已装烤架");
            }
            self.rack = true;
            return Ok((CampTransfer::Consume, "Cooking rack mounted"));
        }
        if self.pot.is_some() || self.direct.is_some() {
            return Err("先用右键取下烤架上的容器或食物");
        }
        if !std::mem::take(&mut self.rack) {
            return Err("火堆没有烤架");
        }
        Ok((
            CampTransfer::Take(Stack::new(Item::CookingRack, 1)),
            "Cooking rack removed",
        ))
    }

    pub fn take_down(&self) -> Result<Vec<Stack>, &'static str> {
        if self.rack || self.pot.is_some() || self.direct.is_some() || self.tinder.is_some() {
            return Err("Remove the campfire's equipment and contents first");
        }
        let mut loot = self.clone().withdraw_fuel();
        if self.is_stove() {
            loot.push(Stack::new(Item::StoneStove, 1));
        }
        Ok(loot)
    }

    pub(crate) fn withdraw_fuel(&mut self) -> Vec<Stack> {
        let mut burning = self.fuel_elapsed != 0;
        let mut returned = Vec::new();
        let fuels = [(Item::Stick, &mut self.fuel, 1)]
            .into_iter()
            .chain(
                CAMP_LOGS
                    .into_iter()
                    .zip(&mut self.logs)
                    .map(|(item, fuel)| (item, fuel, LOG_UNITS)),
            )
            .chain([(Item::Charcoal, &mut self.charcoal, CHARCOAL_UNITS)]);
        for (item, fuel, units_per_item) in fuels {
            if *fuel == 0 {
                continue;
            }
            let reserved = u16::from(std::mem::take(&mut burning));
            let count = (*fuel - reserved) / units_per_item;
            if count != 0 {
                *fuel -= count * units_per_item;
                returned.push(Stack::new(item, count));
            }
        }
        self.starter_sticks = self.starter_sticks.min(self.fuel);
        returned.extend(self.tinder.take().map(|item| Stack::new(item, 1)));
        if self.fuel_left() == 0 {
            self.extinguish();
        }
        returned
    }

    pub fn view(&self) -> CampfireView {
        let mut contents = [None; 7 + CAMP_LOGS.len()];
        let added_sticks = self.fuel.saturating_sub(self.starter_sticks);
        contents[0] = (added_sticks != 0).then(|| Stack::new(Item::Stick, added_sticks));
        for (slot, (units, log)) in contents[7..]
            .iter_mut()
            .zip(self.logs.into_iter().zip(CAMP_LOGS))
        {
            *slot = (units != 0).then(|| Stack::new(log, units.div_ceil(LOG_UNITS)));
        }
        contents[6] = (self.charcoal > 0)
            .then(|| Stack::new(Item::Charcoal, self.charcoal.div_ceil(CHARCOAL_UNITS)));
        contents[1] = self.tinder.map(|item| Stack::new(item, 1));
        let progress = self.cooking_progress(0.0);
        let mut detail = None;
        if let Some(pot) = self.pot {
            contents[2] = if pot.cane_juice {
                Some(Stack::new(Item::CaneJuiceCup, 1))
            } else {
                pot.water.stack()
            };
            for (index, slot) in contents[3..5].iter_mut().enumerate() {
                *slot = pot.ingredient_stack(index);
            }
            contents[5] = pot
                .serving
                .map(|item| with_batch(Stack::new(item, 1), pot.meal_batch));
            if pot.animal_fat {
                detail = Some("正在炼动物油");
            } else if pot.serving == Some(Item::RenderedAnimalOil) {
                detail = Some("用木杯取出动物油");
            } else if pot.cane_juice {
                detail = Some("正在收浓蔗汁");
            } else if pot.serving == Some(Item::RawSugar) {
                detail = Some(if pot.sugar_cooling == 0 {
                    "粗糖可用空手取出"
                } else {
                    "粗糖正在冷却"
                });
            } else if pot.serving.is_some_and(dish_taken_by_hand) {
                detail = Some("可用空手取出");
            } else if pot.serving.is_some() {
                detail = Some("Meal ready");
            }
            if let Some(dairy) = pot.dairy {
                for (slot, stack) in contents[2..4].iter_mut().zip(dairy.inputs()) {
                    *slot = Some(stack);
                }
                if dairy.filter_present() {
                    contents[4] = Some(Stack::new(Item::FilterCloth, 1));
                }
                detail = Some(dairy.label());
            }
        } else if let Some(cook) = self.direct {
            if cook.needs_water() {
                detail = Some("Add a cup of boiled water");
            }
            contents[5] = Some(cook.stack());
            if cook.ready {
                detail = Some("Ready to take");
            }
        }
        let title = if self.is_stove() {
            "石灶"
        } else if self.pot.is_some() {
            "Campfire and pot"
        } else if self.rack {
            "Campfire and rack"
        } else if content::lit_campfire(self.state()) {
            "Campfire"
        } else {
            "Wood pile"
        };
        let fire = if self.direct.is_some() && !self.rack {
            "装烤架续作，或空手取回杯子"
        } else if self.lit {
            "Lit"
        } else if progress.is_some() {
            "Heat paused"
        } else {
            "Unlit"
        };
        let status = detail.unwrap_or(fire);
        CampfireView {
            title,
            status,
            stove_pot: self.is_stove().then(|| self.pot_display()).flatten(),
            burn_seconds: self
                .lit
                .then(|| self.fuel_left() * SECONDS_PER_FUEL_UNIT - self.fuel_elapsed),
            progress,
            contents,
        }
    }
}

pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{CampStation, Entry, Method::Processing, Part, Role::*, Variant};
    const SOURCE: &str = "camp.rs";
    let mut fire = Entry::from_rule(
        Processing,
        "Build and light a campfire",
        SOURCE,
        vec![
            Part::one(Input, Item::Stick, PILE_STICKS),
            Part::tinder(),
            Part::options(Tool, &[Item::FireDrill, Item::Igniter], 1),
        ],
    );
    fire.note = "在有支撑的地面堆木棍，放引火物后用引火具点燃。木炭可续火，一块可续燃五分钟。按住 Shift 右键取回完整燃料。";
    fire.camp_stations = &[CampStation::Fire, CampStation::Rack, CampStation::Pot];
    fire.starts_campfire = true;
    entries.push(fire);

    let rack = Part::one(Station, Item::CookingRack, 1);
    let fuel = Part::options(Fuel, CAMP_FUEL, 0);
    let mut roast = Entry::from_rule(
        Processing,
        "Roast on the cooking rack",
        SOURCE,
        vec![rack.clone(), fuel.clone()],
    );
    roast.camp_stations = &[CampStation::Rack];
    roast.note = "蹲下右键将烤架装上火堆，再右键放食材。烤好后空手右键取走。";
    for &(input, output, seconds) in DIRECT_DISHES {
        let mut parts = vec![Part::one(Input, input, 1), Part::one(Product, output, 1)];
        let (title, note, stations) = match input {
            Item::DryGrass => {
                parts.push(rack.clone());
                (
                    "烧草木灰",
                    "在已点燃的营火烤架上放干草，空手取灰。未点燃时干草仍作引火物。",
                    &[CampStation::Rack][..],
                )
            }
            Item::WaterCup => {
                parts.push(rack.clone());
                (
                    "Boil one cup",
                    "蹲下右键将烤架装上火堆，再右键放一杯生水。烧熟后空手右键取杯。",
                    &[CampStation::Rack][..],
                )
            }
            Item::CoarseFlour => {
                parts.push(Part::one(Station, Item::CookingRack, 1));
                parts.push(Part::one(Input, Item::BoiledWaterCup, 1));
                parts.push(Part::one(Returned, Item::Cup, 1));
                (
                    "Bake flatbread",
                    "蹲下右键将烤架装上火堆，放粗麦粉后倒入杯装熟水。烤好后空手右键取走。",
                    &[CampStation::Rack][..],
                )
            }
            _ => {
                roast.variants.push(Variant {
                    input: vec![input],
                    output: Stack::new(output, 1),
                    ticks: seconds * 20,
                });
                continue;
            }
        };
        parts.push(Part::options(Fuel, CAMP_FUEL, 0));
        let mut entry = Entry::from_rule(Processing, title, SOURCE, parts);
        entry.note = note;
        entry.camp_stations = stations;
        entry.ticks = Some(seconds * 20);
        entries.push(entry);
    }
    entries.push(roast);
    let pot = Part::one(Station, Item::CeramicPot, 1);
    let mut cheese = Entry::from_rule(
        Processing,
        "做鲜奶酪",
        SOURCE,
        vec![
            pot.clone(),
            Part::one(Input, Item::MilkCup, 1),
            Part::options(Station, &[Item::CookingRack, Item::StoneStove], 1),
            fuel.clone(),
            Part::one(Tool, Item::FilterCloth, 1),
            Part::one(Returned, Item::Cup, 1),
            Part::one(Product, Item::FreshCheese, 1),
        ],
    );
    cheese.note =
        "把牛奶倒进空陶锅，取回杯子。加热后静置凝乳，凝乳时可熄火。装滤布沥水，空手取奶酪和滤布。";
    cheese.ticks = Some((CURD_SECONDS + REST_SECONDS + DRAIN_SECONDS) * 20);
    cheese.camp_stations = &[CampStation::Pot];
    entries.push(cheese);
    let mut boil = Entry::from_rule(
        Processing,
        "Boil a pot of water",
        SOURCE,
        vec![
            Part::one(Input, Item::WaterCup, u16::from(CAMP_POT_CAPACITY)),
            pot.clone(),
            rack.clone(),
            fuel.clone(),
            Part::one(Product, Item::BoiledWaterCup, u16::from(CAMP_POT_CAPACITY)),
            Part::one(Returned, Item::Cup, u16::from(CAMP_POT_CAPACITY)),
        ],
    );
    boil.ticks = Some(POT_BOIL_SECONDS * 20);
    boil.camp_stations = &[CampStation::Pot];
    boil.note = "往陶锅加生水，两份起煮，满锅四份。烧熟后可用空杯或水袋盛取。";
    entries.push(boil);
    let mut meal = Entry::from_rule(
        Processing,
        "Cook in a clay pot",
        SOURCE,
        vec![
            pot.clone(),
            rack.clone(),
            fuel.clone(),
            Part::options(Input, WATER_CUPS, 1),
            Part::one(Input, Item::Bowl, 1),
            Part::one(Returned, Item::Cup, 1),
            Part::one(Returned, Item::Bowl, 1),
        ],
    );
    meal.camp_stations = &[CampStation::Pot];
    meal.note = "向陶锅加水和食材。倒入生浆会返还碗，煮好后用空碗盛出。";
    meal.variants.extend(
        POT_DISHES
            .iter()
            .filter(|(_, output)| !dish_taken_by_hand(*output))
            .map(|&(ingredients, output)| Variant {
                input: ingredients.into_iter().flatten().collect(),
                output: Stack::new(output, 1),
                ticks: dish_seconds(output) * 20,
            }),
    );
    entries.push(meal);

    let stove = Part::one(Station, Item::StoneStove, 1);
    let mut light = Entry::from_rule(
        Processing,
        "给石灶添柴点火",
        SOURCE,
        vec![
            stove.clone(),
            fuel.clone(),
            Part::tinder(),
            Part::options(Tool, &[Item::FireDrill, Item::Igniter], 1),
        ],
    );
    light.note =
        "把石灶放在实心地面，添燃料和引火物后点燃。陶锅可直接装上。蹲下右键取回剩余的完整燃料。";
    entries.push(light);
    let mut stove_boil = Entry::from_rule(
        Processing,
        "用石灶烧熟水",
        SOURCE,
        vec![
            stove.clone(),
            pot.clone(),
            fuel.clone(),
            Part::one(Input, Item::WaterCup, 1),
            Part::one(Returned, Item::Cup, 1),
        ],
    );
    stove_boil.note = "在点燃的石灶上装陶锅。逐杯加水，也能用木提桶加入能装下的水量。烧熟后用空杯或水袋逐份取用。";
    stove_boil
        .variants
        .extend((1..=STOVE_POT_CAPACITY).map(|count| Variant {
            input: vec![Item::WaterCup],
            output: Stack::new(Item::BoiledWaterCup, u16::from(count)),
            ticks: POT_BOIL_SECONDS * 20,
        }));
    entries.push(stove_boil);
    let mut stove_meal = Entry::from_rule(
        Processing,
        "用石灶煮食",
        SOURCE,
        vec![
            stove,
            pot,
            fuel,
            Part::options(Input, WATER_CUPS, 1),
            Part::one(Tool, Item::Bowl, 1),
            Part::one(Returned, Item::Cup, 1),
            Part::one(Returned, Item::Bowl, 1),
        ],
    );
    stove_meal.note = "向石灶上的陶锅加水和食材。生浆入锅返还碗，熟后用空碗盛取。";
    stove_meal.variants.extend(
        POT_DISHES
            .iter()
            .filter(|(_, output)| !dish_taken_by_hand(*output))
            .map(|&(ingredients, output)| Variant {
                input: ingredients.into_iter().flatten().collect(),
                output: Stack::new(output, 1),
                ticks: dish_seconds(output) * 20,
            }),
    );
    entries.push(stove_meal);
    for &(ingredients, output) in POT_DISHES
        .iter()
        .filter(|(_, output)| dish_taken_by_hand(*output))
    {
        let mut parts = vec![
            Part::options(Station, &[Item::CookingRack, Item::StoneStove], 1),
            Part::one(Station, Item::CeramicPot, 1),
            Part::options(Fuel, CAMP_FUEL, 0),
        ];
        parts.extend(
            ingredients
                .into_iter()
                .flatten()
                .map(|item| Part::one(Input, item, 1)),
        );
        if dish_needs_water(output) {
            parts.push(Part::options(Input, WATER_CUPS, 1));
            parts.push(Part::one(Returned, Item::Cup, 1));
        }
        parts.push(Part::one(Product, output, 1));
        let (title, note) = match output {
            Item::FineSalt => ("煮收精盐", "粗盐与一杯水一起入锅，煮收后用空手取盐。"),
            _ => (
                "熬浓果膏",
                "糖渍草莓和西瓜一起入锅，用果汁收浓，做好后空手取出。",
            ),
        };
        let mut process = Entry::from_rule(Processing, title, SOURCE, parts);
        process.camp_stations = &[CampStation::Pot];
        process.ticks = Some(dish_seconds(output) * 20);
        process.note = note;
        entries.push(process);
    }
    let mut bag = Entry::from_rule(
        Processing,
        "用水袋装水和饮水",
        SOURCE,
        vec![
            Part::options(Tool, &[Item::Waterskin, Item::DurableWaterskin], 1),
            Part::options(
                Station,
                &[Item::StoneStove, Item::CeramicJar, Item::CeramicPot],
                1,
            ),
            Part::options(Input, WATER_CUPS, 1),
            Part::one(Returned, Item::Cup, 1),
        ],
    );
    bag.note = "持水袋向锅或罐逐份取水，也可在岸边装生水。两手分持杯子和水袋时可互倒。把水倒进水袋会返还空杯。每次饮用只扣一杯，生水与熟水分装。";
    entries.push(bag);
    let mut sugar = Entry::from_rule(
        Processing,
        "熬蔗汁成粗糖",
        SOURCE,
        vec![
            Part::options(Station, &[Item::CookingRack, Item::StoneStove], 1),
            Part::one(Station, Item::CeramicPot, 1),
            Part::options(Fuel, CAMP_FUEL, 0),
            Part::one(Input, Item::CaneJuiceCup, 1),
            Part::one(Returned, Item::Cup, 1),
            Part::one(Product, Item::RawSugar, 1),
        ],
    );
    sugar.camp_stations = &[CampStation::Pot];
    sugar.ticks = Some((CANE_REDUCTION_SECONDS + SUGAR_COOL_SECONDS) * 20);
    sugar.note =
        "把杯装蔗汁倒进空陶锅，收回杯子。断火暂停熬煮，重新点火后继续。等粗糖冷却后空手取走。";
    entries.push(sugar);
    let mut oil = Entry::from_rule(
        Processing,
        "陶锅炼动物油",
        SOURCE,
        vec![
            Part::options(Station, &[Item::CookingRack, Item::StoneStove], 1),
            Part::one(Station, Item::CeramicPot, 1),
            Part::one(Input, Item::RawAnimalFat, 1),
            Part::one(Input, Item::Cup, 1),
            Part::one(Product, Item::RenderedAnimalOil, 1),
        ],
    );
    oil.camp_stations = &[CampStation::Pot];
    oil.ticks = Some(FAT_RENDER_SECONDS * 20);
    oil.note = "把脂肪放进空陶锅，有效加热后用空杯取油。停火保留进度。";
    entries.push(oil);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rice_has_one_result_and_each_wheat_porridge_carries_its_actual_ingredients() {
        for water in [Item::WaterCup, Item::BoiledWaterCup] {
            let mut pot = Pot::default();
            pot.water.fill(water, CAMP_POT_CAPACITY, true).unwrap();
            pot.add_ingredient(Stack::new(Item::Rice, 1)).unwrap();
            assert_eq!(
                pot.recipe(2),
                Some((Some(Item::CookedRice), POT_MEAL_SECONDS))
            );
        }
        for optional in [None, Some(Item::Soybean), Some(Item::Bean)] {
            let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
            fire.use_rack(Some(Stack::new(Item::CookingRack, 1)))
                .unwrap();
            for item in [
                Item::Log,
                Item::Bark,
                Item::FireDrill,
                Item::CeramicPot,
                Item::WaterCup,
                Item::Wheat,
            ]
            .into_iter()
            .chain(optional)
            {
                fire.use_item(Some(Stack::new(item, 1))).unwrap();
            }
            for _ in 0..POT_MEAL_SECONDS {
                fire.tick_second(false);
            }
            let (result, _) = fire.use_item(Some(Stack::new(Item::Bowl, 1))).unwrap();
            let CampTransfer::Replace(meal) = result else {
                panic!("expected one bowl of porridge")
            };
            assert_eq!(meal.item, Item::Porridge);
            let sources = meal.food_sources().unwrap();
            assert!(sources.contains(&Some(Item::Wheat)));
            assert!(sources.contains(&optional));
        }
    }

    #[test]
    fn slurry_pours_once_and_needs_a_bowl_to_reverse_the_transfer() {
        for item in [Item::SoySlurry, Item::PotatoSlurry] {
            let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
            fire.use_rack(Some(Stack::new(Item::CookingRack, 1)))
                .unwrap();
            fire.use_item(Some(Stack::new(Item::CeramicPot, 1)))
                .unwrap();
            let slurry = Stack::new(item, 1);
            let bowl = Stack::new(Item::Bowl, 1);
            assert_eq!(
                fire.use_item(Some(slurry)).unwrap().0,
                CampTransfer::Replace(bowl)
            );
            assert!(fire.use_item(None).is_err());
            assert_eq!(
                fire.use_item(Some(bowl)).unwrap().0,
                CampTransfer::Replace(slurry)
            );
            assert!(fire.use_item(Some(bowl)).is_err());
        }
    }

    #[test]
    fn single_portion_meals_remain_visible_until_served() {
        for &(ingredients, meal) in POT_DISHES {
            let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
            fire.use_rack(Some(Stack::new(Item::CookingRack, 1)))
                .unwrap();
            for item in [Item::CeramicPot, Item::Log, Item::Bark, Item::FireDrill] {
                fire.use_item(Some(Stack::new(item, 1))).unwrap();
            }
            if dish_needs_water(meal) {
                fire.use_item(Some(Stack::new(Item::WaterCup, 1))).unwrap();
            }
            assert_eq!(fire.pot_meal(), None);
            for item in ingredients.into_iter().flatten() {
                fire.use_item(Some(Stack::new(item, 1))).unwrap();
            }
            assert_eq!(fire.pot_meal(), Some(meal));
            for _ in 0..dish_seconds(meal) {
                fire.tick_second(false);
            }
            assert!(fire.pot.unwrap().water.is_empty());
            assert_eq!(fire.pot_meal(), Some(meal));
            if dish_taken_by_hand(meal) {
                assert!(
                    matches!(fire.use_item(None), Ok((CampTransfer::Take(stack), _)) if stack.item == meal)
                );
            } else {
                assert!(matches!(fire.use_item(Some(Stack::new(Item::Bowl, 1))),
                    Ok((CampTransfer::Replace(stack), _)) if stack.item == meal));
            }
            assert_eq!(fire.pot_meal(), None);
        }
    }

    #[test]
    fn eggs_and_all_t0_meats_finish_one_portion_on_the_grate() {
        for (input, output) in [
            (Item::Egg, Item::RoastedEgg),
            (Item::Beef, Item::RoastedMeat),
            (Item::RawBeefSteak, Item::RoastedMeat),
            (Item::Pork, Item::RoastedMeat),
            (Item::RawChicken, Item::RoastedMeat),
            (Item::Mutton, Item::RoastedMeat),
            (Item::BoneInMutton, Item::RoastedMeat),
            (Item::Fish, Item::RoastedFish),
            (Item::FishMeat, Item::RoastedFish),
        ] {
            let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
            let ingredient = Stack::new(input, 2);
            assert!(fire.use_item(Some(ingredient)).is_err());
            fire.use_rack(Some(Stack::new(Item::CookingRack, 1)))
                .unwrap();
            for item in [Item::Bark, Item::FireDrill] {
                fire.use_item(Some(Stack::new(item, 1))).unwrap();
            }
            assert!(matches!(
                fire.use_item(Some(ingredient)),
                Ok((CampTransfer::AddFood, _))
            ));
            assert!(fire.use_item(Some(ingredient)).is_err());
            for _ in 0..ROAST_SECONDS - 1 {
                fire.tick_second(false);
            }
            assert_eq!(fire.grilled_food(), Some(input));
            fire.tick_second(false);
            assert_eq!(fire.grilled_food(), Some(output));
            assert!(
                matches!(fire.use_item(None), Ok((CampTransfer::Take(stack), _)) if stack == Stack::new(output, 1).with_food_sources([Some(input), None]))
            );
            assert_eq!(fire.grilled_food(), None);
            assert!(output.is_food() && is_hot_meal(output));
        }
    }

    #[test]
    fn rack_and_pot_lookup_group_runtime_dishes_without_mixing_outputs() {
        use crate::guide::CampStation;
        let mut entries = Vec::new();
        guide_entries(&mut entries);
        let roast: Vec<_> = entries
            .iter()
            .filter(|rule| rule.title == "Roast on the cooking rack")
            .collect();
        assert_eq!(roast.len(), 1);
        let roast = roast[0];
        assert_eq!(roast.camp_stations, [CampStation::Rack]);
        for &(input, product, seconds) in DIRECT_DISHES.iter().filter(|(input, ..)| {
            !matches!(input, Item::WaterCup | Item::CoarseFlour | Item::DryGrass)
        }) {
            assert!(roast.uses(input) && roast.gets(product));
            assert!(roast.variants.iter().any(|variant| variant.input == [input]
                && variant.output.item == product
                && variant.ticks == seconds * 20));
        }
        assert!(
            entries
                .iter()
                .any(|rule| rule.camp_stations.contains(&CampStation::Rack)
                    && rule.gets(Item::BoiledWaterCup))
        );
        let pot = entries
            .iter()
            .find(|rule| rule.title == "Cook in a clay pot")
            .unwrap();
        assert_eq!(pot.camp_stations, [CampStation::Pot]);
        assert_eq!(
            pot.variants.len(),
            POT_DISHES
                .iter()
                .filter(|(_, item)| !dish_taken_by_hand(*item))
                .count()
        );
        assert!(
            pot.parts
                .iter()
                .any(|part| part.role == crate::guide::Role::Returned && part.items == [Item::Cup])
        );
    }

    #[test]
    fn charcoal_extends_the_campfire_and_reclaims_only_unused_fuel() {
        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        for item in [Item::Bark, Item::FireDrill] {
            fire.use_item(Some(Stack::new(item, 1))).unwrap();
        }
        let initial = fire.view().burn_seconds.unwrap();
        let charcoal = Stack::new(Item::Charcoal, 1);
        assert_eq!(
            fire.use_item(Some(charcoal)).unwrap().0,
            CampTransfer::Consume
        );
        assert_eq!(fire.view().burn_seconds, Some(initial + 300));
        assert_eq!(fire.take_down().unwrap()[1], charcoal);
        for _ in 0..=initial {
            fire.tick_second(false);
        }
        assert_eq!(fire.view().burn_seconds, Some(299));
        for _ in 0..(SECONDS_PER_FUEL_UNIT - 1) {
            fire.tick_second(false);
        }
        assert!(fire.take_down().unwrap().is_empty());
        assert!(fire.valid());
    }

    #[test]
    fn glass_ash_respects_tinder_and_pot_water_preserves_glass() {
        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        let unit = |item| Some(Stack::new(item, 1));
        fire.use_rack(unit(Item::CookingRack)).unwrap();
        for item in [Item::Log, Item::DryGrass, Item::FireDrill, Item::DryGrass] {
            fire.use_item(unit(item)).unwrap();
        }
        for _ in 0..12 {
            fire.tick_second(false);
        }
        assert!(fire.valid());
        assert!(!is_hot_meal(Item::PlantAsh));
        assert_eq!(
            fire.use_item(None).unwrap().0,
            CampTransfer::Take(Stack::new(Item::PlantAsh, 1))
        );
        fire.use_item(unit(Item::CeramicPot)).unwrap();
        // A camp pot boils at least two portions, unlike a stone stove.
        for _ in 0..2 {
            assert_eq!(
                fire.use_item(unit(Item::GlassRawWater)).unwrap().0,
                CampTransfer::Replace(Stack::new(Item::GlassCup, 1))
            );
        }
        for _ in 0..80 {
            fire.tick_second(false);
        }
        assert_eq!(
            fire.use_item(unit(Item::GlassCup)).unwrap().0,
            CampTransfer::Replace(Stack::new(Item::GlassBoiledWater, 1))
        );
    }

    #[test]
    fn the_fire_requires_a_rack_and_keeps_it_when_the_cup_is_taken() {
        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        let rack = Stack::new(Item::CookingRack, 1);
        let cup = Stack::new(Item::WaterCup, 1);
        for item in [
            Item::WaterCup,
            Item::FishMeat,
            Item::Pebble,
            Item::CookingRack,
        ] {
            assert!(fire.use_item(Some(Stack::new(item, 1))).is_err());
        }
        assert_eq!(fire.use_rack(Some(rack)).unwrap().0, CampTransfer::Consume);
        assert_eq!(fire.rack_display(), None);
        for item in [Item::Bark, Item::FireDrill] {
            fire.use_item(Some(Stack::new(item, 1))).unwrap();
        }
        fire.use_item(Some(cup)).unwrap();
        assert_eq!(
            fire.rack_display(),
            Some(CampRackDisplay::Cup(Item::WaterCup))
        );
        assert!(fire.use_rack(None).is_err());
        for _ in 0..CUP_BOIL_SECONDS {
            fire.tick_second(false);
        }
        assert_eq!(
            fire.rack_display(),
            Some(CampRackDisplay::Cup(Item::BoiledWaterCup))
        );
        assert_eq!(
            fire.use_item(None).unwrap().0,
            CampTransfer::Take(Stack::new(Item::BoiledWaterCup, 1))
        );
        assert_eq!(fire.rack_display(), None);
        assert_eq!(fire.use_item(None).unwrap().0, CampTransfer::None);
        assert!(fire.has_rack());
        assert_eq!(fire.use_rack(None).unwrap().0, CampTransfer::Take(rack));
        assert!(!fire.has_rack());
    }

    #[test]
    fn campfire_keeps_log_types_and_only_returns_whole_unburned_logs() {
        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        let oak = Stack::new(Item::Log, 1);
        let birch = Stack::new(Item::StrippedBirchLog, 1);
        for stack in [
            oak,
            birch,
            Stack::new(Item::Bark, 1),
            Stack::new(Item::FireDrill, 1),
        ] {
            fire.use_item(Some(stack)).unwrap();
        }
        assert_eq!(fire.view().contents[0], None);
        assert!(fire.view().contents.contains(&Some(oak)));
        assert!(fire.view().contents.contains(&Some(birch)));
        for _ in 0..(PILE_STICKS + 1) * SECONDS_PER_FUEL_UNIT {
            fire.tick_second(false);
        }
        assert!(fire.view().contents.contains(&Some(oak)));
        assert_eq!(fire.take_down().unwrap(), [birch]);
    }

    #[test]
    fn campfire_hides_its_starter_sticks_and_accepts_eight_charcoal() {
        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        assert_eq!(fire.view().contents[0], None);
        for _ in 0..8 {
            fire.use_item(Some(Stack::new(Item::Charcoal, 1))).unwrap();
        }
        assert_eq!(fire.view().contents[6], Some(Stack::new(Item::Charcoal, 8)));
        assert!(fire.use_item(Some(Stack::new(Item::Charcoal, 1))).is_err());
        for item in [Item::Bark, Item::FireDrill] {
            fire.use_item(Some(Stack::new(item, 1))).unwrap();
        }
        assert_eq!(fire.view().burn_seconds, Some(2430));
        assert!(fire.valid());

        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        for item in [Item::Stick, Item::Stick, Item::Bark, Item::FireDrill] {
            fire.use_item(Some(Stack::new(item, 1))).unwrap();
        }
        for _ in 0..PILE_STICKS * SECONDS_PER_FUEL_UNIT {
            assert_eq!(fire.view().contents[0], Some(Stack::new(Item::Stick, 2)));
            fire.tick_second(false);
        }
        assert_eq!(fire.view().contents[0], Some(Stack::new(Item::Stick, 2)));
        for _ in 0..SECONDS_PER_FUEL_UNIT {
            fire.tick_second(false);
        }
        assert_eq!(fire.view().contents[0], Some(Stack::new(Item::Stick, 1)));
    }

    #[test]
    fn fuel_countdown_stays_continuous_through_roasting_and_boiling() {
        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        assert_eq!(fire.view().burn_seconds, None);
        let add = |fire: &mut Campfire, item| {
            fire.use_item(Some(Stack::new(item, 1))).unwrap();
        };
        fire.use_rack(Some(Stack::new(Item::CookingRack, 1)))
            .unwrap();
        for item in [Item::Log, Item::Bark, Item::FireDrill] {
            add(&mut fire, item);
        }
        let initial = (PILE_STICKS + LOG_UNITS) * SECONDS_PER_FUEL_UNIT;
        let burn = |fire: &mut Campfire, through: u16, after: u16| {
            for seconds in (after + 1..=through).rev() {
                let mut view = crate::inspection::BlockInspection {
                    state: fire.state(),
                    kind: crate::inspection::InspectionKind::Block,
                    details: Vec::new(),
                };
                fire.view().describe(&mut view);
                assert!(view.details.iter().any(|field| matches!(
                    field,
                    crate::inspection::InspectionDetail::Duration { seconds: shown, .. } if *shown == seconds
                )));
                fire.tick_second(false);
            }
        };
        let before_fish = initial - 30;
        burn(&mut fire, initial, before_fish);

        add(&mut fire, Item::FishMeat);
        let before_water = before_fish - ROAST_SECONDS;
        burn(&mut fire, before_fish, before_water);
        assert!(
            matches!(fire.use_item(None), Ok((CampTransfer::Take(stack), _)) if stack.item == Item::RoastedFish)
        );

        add(&mut fire, Item::WaterCup);
        burn(&mut fire, before_water, before_water - CUP_BOIL_SECONDS);
        assert!(
            matches!(fire.use_item(None), Ok((CampTransfer::Take(stack), _)) if stack.item == Item::BoiledWaterCup)
        );

        burn(&mut fire, before_water - CUP_BOIL_SECONDS, 10);
        add(&mut fire, Item::FishMeat);
        burn(&mut fire, 10, 0);
        assert_eq!(fire.view().burn_seconds, None);
        assert_eq!(fire.view().progress, Some(10.0 / f32::from(ROAST_SECONDS)));
        fire.tick_second(false);
        add(&mut fire, Item::Stick);
        add(&mut fire, Item::Stick);
        add(&mut fire, Item::Bark);
        add(&mut fire, Item::FireDrill);
        burn(
            &mut fire,
            2 * SECONDS_PER_FUEL_UNIT,
            2 * SECONDS_PER_FUEL_UNIT - (ROAST_SECONDS - 10),
        );
        assert_eq!(fire.grilled_food(), Some(Item::RoastedFish));
    }

    #[test]
    fn a_cooking_batch_emits_one_completion_and_interpolates_progress() {
        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        fire.use_rack(Some(Stack::new(Item::CookingRack, 1)))
            .unwrap();
        for item in [Item::Bark, Item::FireDrill, Item::FishMeat] {
            fire.use_item(Some(Stack::new(item, 1))).unwrap();
        }
        assert_eq!(
            fire.cooking_progress(0.25),
            Some(0.25 / f32::from(ROAST_SECONDS))
        );
        assert_eq!(
            fire.cooking_progress(0.75),
            Some(0.75 / f32::from(ROAST_SECONDS))
        );
        for _ in 0..ROAST_SECONDS - 1 {
            assert_eq!(fire.tick_second(false), None);
        }
        assert_eq!(fire.tick_second(false), Some(CampCompletion::Food));
        assert_eq!(fire.cooking_progress(0.5), Some(1.0));
        assert_eq!(fire.tick_second(false), None);
    }

    #[test]
    fn fuel_withdrawal_reclaims_whole_items_without_reclaiming_the_burning_one() {
        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        for item in [Item::Bark, Item::FireDrill, Item::Charcoal, Item::Log] {
            fire.use_item(Some(Stack::new(item, 1))).unwrap();
        }
        fire.tick_second(false);
        assert_eq!(
            fire.use_item(None),
            Ok((CampTransfer::None, "Campfire is lit"))
        );
        assert_eq!(
            fire.withdraw_fuel(),
            [
                Stack::new(Item::Stick, 2),
                Stack::new(Item::Log, 1),
                Stack::new(Item::Charcoal, 1),
            ]
        );
        assert_eq!(fire.view().burn_seconds, Some(SECONDS_PER_FUEL_UNIT - 1));
        assert!(fire.withdraw_fuel().is_empty());
    }

    #[test]
    fn the_rack_shares_one_surface_between_food_and_a_water_cup() {
        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        let food = Stack::new(Item::FishMeat, 1);
        let cup = Stack::new(Item::WaterCup, 1);
        fire.use_rack(Some(Stack::new(Item::CookingRack, 1)))
            .unwrap();
        assert_eq!(fire.use_item(Some(food)).unwrap().0, CampTransfer::AddFood);
        assert!(fire.use_item(Some(cup)).is_err());
        assert_eq!(fire.use_item(None).unwrap().0, CampTransfer::Take(food));
        assert_eq!(fire.use_item(Some(cup)).unwrap().0, CampTransfer::Consume);
        assert!(fire.use_item(Some(food)).is_err());

        for item in [Item::Bark, Item::FireDrill] {
            fire.use_item(Some(Stack::new(item, 1))).unwrap();
        }
        assert_eq!(fire.vapors(0)[1], None);
        for _ in 0..CUP_BOIL_SECONDS - 1 {
            assert_eq!(fire.tick_second(false), None);
        }
        assert_eq!(fire.tick_second(false), Some(CampCompletion::CupWater));
        fire.mark_steaming(360);
        assert_eq!(fire.vapors(360)[1], Some(CampVapor::CupSteam));
        fire.extinguish();
        assert_eq!(fire.vapors(361), [None, Some(CampVapor::CupSteam)]);
        assert_eq!(fire.vapors(521), [None, None]);
        fire.use_item(None).unwrap();
        assert_eq!(fire.vapors(362), [None, None]);
    }

    #[test]
    fn a_full_pot_boils_four_cups_faster_and_saved_boils_keep_their_water() {
        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        fire.use_rack(Some(Stack::new(Item::CookingRack, 1)))
            .unwrap();
        for item in [Item::CeramicPot, Item::DryGrass, Item::FireDrill] {
            fire.use_item(Some(Stack::new(item, 1))).unwrap();
        }
        let cup = Stack::new(Item::WaterCup, 1);
        for _ in 0..4 {
            fire.use_item(Some(cup)).unwrap();
        }
        assert!(fire.use_item(Some(cup)).is_err());
        for _ in 0..13 {
            assert_eq!(fire.tick_second(false), None);
        }
        assert_eq!(fire.tick_second(false), Some(CampCompletion::PotWater));
        assert_eq!(
            fire.pot.unwrap().water.stack(),
            Some(Stack::new(Item::BoiledWaterCup, 4))
        );

        let pot = fire.pot.as_mut().unwrap();
        pot.water = WaterPortions {
            amount: 2,
            boiled: false,
        };
        pot.elapsed = 30;
        fire.restore_saved_state();
        assert!(fire.valid());
        assert_eq!(fire.tick_second(false), Some(CampCompletion::PotWater));
        assert_eq!(
            fire.pot.unwrap().water.stack(),
            Some(Stack::new(Item::BoiledWaterCup, 2))
        );
    }

    #[test]
    fn cold_pot_returns_uncooked_soybean_with_its_line() {
        let line = SeedLine::standard(CropKind::Soybean).selected(0);
        let soybean = Stack::soybean(line, 1);
        let mut fire = Campfire::new(BlockPosition([0, 1, 0]));
        fire.use_rack(Some(Stack::new(Item::CookingRack, 1)))
            .unwrap();
        fire.use_item(Some(Stack::new(Item::CeramicPot, 1)))
            .unwrap();
        fire.use_item(Some(soybean)).unwrap();
        assert!(fire.valid());
        assert_eq!(fire.view().contents[3], Some(soybean));
        let (transfer, _) = fire.use_item(None).unwrap();
        assert!(matches!(transfer, CampTransfer::Take(stack) if stack == soybean));
        assert!(fire.valid());
        assert_eq!(fire.view().contents[3], None);
    }
}
