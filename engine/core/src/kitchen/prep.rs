use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, DenseSection, WORLD_DAY_TICKS, World,
    content::{Inventory, Item, Stack},
    food_freshness::{FoodBook, Storage},
    guide::{Entry, Method, Part, Role},
};

use super::{Fixture, service::tray};
mod rolling;
mod shelf;
pub use rolling::RollingView;
pub use shelf::{SHELF_SLOTS, ShelfAction, ShelfSlot, ShelfView};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Ignite,
    Shelf(ShelfAction),
    Put { bag_slot: usize, all: bool },
    Take(usize),
    Roll { all: bool },
    TakeSheet,
    StoreSheets,
    CutNoodles,
    Operate(Operation),
    Collect(usize),
    Pickup { right: bool },
    Continue,
    Cancel,
}

#[derive(Clone, Copy)]
struct Ingredient {
    item: Item,
    count: u16,
}

const fn amount(item: Item, count: u16) -> Ingredient {
    Ingredient { item, count }
}

struct Definition {
    recipe: Recipe,
    site: Fixture,
    inputs: &'static [Ingredient],
    outputs: &'static [Ingredient],
    retained: &'static [Item],
    ticks: u32,
}

macro_rules! preparations {
    ($( $recipe:ident, $site:ident, $time:expr,
        [$($input:ident * $count:literal),* ],[$($output:ident * $out_count:literal),* ],
        [$($tool:ident),*]; )+) => {
        #[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Recipe { $( $recipe, )+ }
        static DEFINITIONS: &[Definition] = &[
            $( Definition {
                recipe: Recipe::$recipe,
                site: Fixture::$site,
                ticks: $time,
                inputs: &[$(amount(Item::$input,$count),)*],
                outputs: &[$(amount(Item::$output,$out_count),)*],
                retained: &[$(Item::$tool,)*],
            }, )+
        ];
    }
}

const DAY: u32 = WORLD_DAY_TICKS as u32;

preparations! {
    ShapeDinnerPlate, Board, 60, [SievedClay*1], [WetDinnerPlate*1], [];
    ShapeBakingTray, Board, 60, [SievedClay*2], [WetBakingTray*1], [];
    ShapeRamekin, Board, 60, [SievedClay*1], [WetRamekin*1], [];

    ChickenLeg, Board, 60, [RawChicken*1], [ChickenLeg*1], [];
    BeefMince, Board, 60, [Beef*1], [MincedBeef*1], [];
    PorkMince, Board, 60, [Pork*1], [MincedPork*1], [];
    PorkRibs, Board, 60, [Pork*1], [PorkRibs*1], [];
    LeanPork, Board, 60, [Pork*1], [LeanPork*1], [];
    PorkBelly, Board, 60, [Pork*1], [PorkBelly*1], [];
    BeefBrisket, Board, 60, [Beef*1], [BeefBrisket*1], [];
    CleanFish, Board, 60, [Fish*1], [CleanedWholeFish*1], [];
    FilletFish, Board, 60, [Fish*1], [FishMeat*2], [];
    BreadCrumbs, Board, 60, [Bread*1], [BreadCrumbs*2], [];
    BeefPatty, Rolling, 60, [MincedBeef*1], [BeefPatty*1], [];
    DirectDough, Bowl, 120, [FineFlour*2,BoiledWaterCup*1], [DirectDough*2], [];
    HandmadeNoodles, Rolling, 100, [DirectDough*1], [HandmadeNoodles*1], [];
    HalfRisen, Fermenter, 900, [DirectDough*2,YeastStarter*1], [HalfRisenDough*2], [];
    FullyRisen, Fermenter, 1800, [DirectDough*2,YeastStarter*1], [RisenDough*2], [];
    NaturallyRisen, Fermenter, 3600, [DirectDough*2], [RisenDough*2], [];
    FirstStarter, Fermenter, DAY, [FineFlour*1,BoiledWaterCup*1], [YeastStarter*1], [];
    RenewStarter, Fermenter, DAY, [YeastStarter*1,FineFlour*1,BoiledWaterCup*1], [YeastStarter*2], [];
    BrewStarter, Fermenter, DAY/2, [CookedRice*1,YeastStarter*1], [BrewStarter*2], [];
    RiceWine, Brewery, DAY, [Rice*2,BoiledWaterCup*2,BrewStarter*1], [RiceWine*4], [];
    LightVinegar, Brewery, DAY, [RiceWine*2,BoiledWaterCup*1,BrewStarter*1], [LightRiceVinegar*4], [];
    AgedVinegar, Brewery, 2*DAY, [RiceWine*2,BoiledWaterCup*1,BrewStarter*1], [AgedRiceVinegar*4], [];
    SoyPaste, Brewery, 2*DAY, [Soybean*2,FineFlour*1,FineSalt*1,BoiledWaterCup*1,BrewStarter*1], [SoyBeanPaste*4], [];
    SoySauce, Brewery, 2*DAY, [Soybean*2,FineFlour*1,FineSalt*1,BoiledWaterCup*2,BrewStarter*1], [SoySauce*4], [FilterCloth];
    CenturyEgg, Fermenter, 2*DAY, [Egg*2,FineSalt*1,SlakedLime*1,SievedClay*1], [CenturyEgg*2], [];
    FermentedCabbage, Fermenter, DAY, [Cabbage*2,FineSalt*1], [FermentedCabbage*2], [];
    Aging, AgingRack, 2*DAY, [FreshCheese*1], [AgedCheese*1], [];
    Cheese, Stew, 1320, [MilkCup*1], [FreshCheese*1], [FilterCloth];
    Nigari, Stew, 600, [CoarseSalt*1,BoiledWaterCup*1], [Nigari*2], [];
    CurdleSoy, Stew, 480, [SoySlurry*2,Nigari*1], [TofuCurds*2], [];
    Tofu, TofuPress, 200, [TofuCurds*2], [Tofu*2], [FilterCloth];
    ChickenStock, Stew, 1040, [ChickenLeg*2,BoiledWaterCup*3], [ChickenStock*2,RoastedMeat*2], [];
    BeefStock, Stew, 1040, [Beef*2,BoiledWaterCup*3], [BeefStock*2,RoastedMeat*2], [];
    PorkStock, Stew, 1040, [Pork*2,BoiledWaterCup*3], [PorkStock*2,RoastedMeat*2], [];
    MuttonStock, Stew, 1040, [Mutton*2,BoiledWaterCup*3], [MuttonStock*2,RoastedMeat*2], [];
    ChickenJelly, AgingRack, 1200, [ChickenStock*1], [StockJelly*1], [];
    BeefJelly, AgingRack, 1200, [BeefStock*1], [StockJelly*1], [];
    PorkJelly, AgingRack, 1200, [PorkStock*1], [StockJelly*1], [];
    MuttonJelly, AgingRack, 1200, [MuttonStock*1], [StockJelly*1], [];
    SoupJelly, AgingRack, 1200, [MeatSoup*1], [StockJelly*1], [];
    CookedHam, Grill, 700, [SaltedPork*1], [CookedHam*1], [];
    PotatoStarch, TofuPress, 750, [PotatoSlurry*1], [PotatoStarch*1], [FilterCloth];
    ScallionOil, Grill, 180, [SpringOnion*1,PeanutOil*2], [ScallionOil*2], [];
    ChiliOil, Grill, 180, [DriedChili*1,PeanutOil*2], [ChiliOil*2], [];
    TomatoSauce, Stew, 500, [Tomato*2,FineSalt*1], [TomatoSauce*2], [];
    BurgerSauce, Bowl, 60, [TomatoSauce*1,LightRiceVinegar*1,RawSugar*1], [BurgerSauce*3], [];
    BurgerSauceAged, Bowl, 60, [TomatoSauce*1,AgedRiceVinegar*1,RawSugar*1], [BurgerSauce*3], [];
    Bread, Oven, 900, [WheatDough*1], [Bread*1], [];
    StrawberryPastry, Oven, 1100, [StrawberryPastryDough*1], [StrawberryPastry*1], [];
}

/// A player chooses a physical action. Recipes are derived from the
/// contents of the device, including raw forms and accessory tools.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    ShapePlate,
    ShapeTray,
    ShapeCup,
    Joint,
    Mince,
    Trim,
    LeanPork,
    PorkBelly,
    BeefBrisket,
    CleanFish,
    FilletFish,
    Crumb,
    Press,
    Mix,
    Cut,
    Raise,
    Brew,
    Cure,
    Age,
    Heat,
    Cool,
    Fry,
    Bake,
}
impl Operation {
    pub fn label(self) -> &'static str {
        match self {
            Self::ShapePlate => "塑盘",
            Self::ShapeTray => "塑烤盘",
            Self::ShapeCup => "塑盅",
            Self::Joint => "分切",
            Self::Mince => "剁馅",
            Self::Trim => "剔骨",
            Self::LeanPork => "取瘦肉",
            Self::PorkBelly => "取五花",
            Self::BeefBrisket => "取牛腩",
            Self::CleanFish => "净整鱼",
            Self::FilletFish => "片鱼肉",
            Self::Crumb => "切碎",
            Self::Press => "压制",
            Self::Mix => "搅拌",
            Self::Cut => "切面",
            Self::Raise => "发酵",
            Self::Brew => "封桶开酿",
            Self::Cure => "封存",
            Self::Age => "上架熟成",
            Self::Heat => "点火熬制",
            Self::Cool => "静置冷凝",
            Self::Fry => "点火煎制",
            Self::Bake => "开炉烘烤",
        }
    }
}
impl Recipe {
    pub fn operation(self) -> Operation {
        use Recipe::*;
        match self {
            ShapeDinnerPlate => Operation::ShapePlate,
            ShapeBakingTray => Operation::ShapeTray,
            ShapeRamekin => Operation::ShapeCup,
            ChickenLeg => Operation::Joint,
            BeefMince | PorkMince => Operation::Mince,
            PorkRibs => Operation::Trim,
            LeanPork => Operation::LeanPork,
            PorkBelly => Operation::PorkBelly,
            BeefBrisket => Operation::BeefBrisket,
            CleanFish => Operation::CleanFish,
            FilletFish => Operation::FilletFish,
            BreadCrumbs => Operation::Crumb,
            BeefPatty | Tofu | PotatoStarch => Operation::Press,
            DirectDough | BurgerSauce | BurgerSauceAged => Operation::Mix,
            HandmadeNoodles => Operation::Cut,
            HalfRisen | FullyRisen | NaturallyRisen | FirstStarter | RenewStarter | BrewStarter => {
                Operation::Raise
            }
            RiceWine | LightVinegar | AgedVinegar | SoyPaste | SoySauce => Operation::Brew,
            CenturyEgg | FermentedCabbage => Operation::Cure,
            Aging => Operation::Age,
            Cheese | Nigari | CurdleSoy | ChickenStock | BeefStock | PorkStock | MuttonStock
            | TomatoSauce => Operation::Heat,
            ChickenJelly | BeefJelly | PorkJelly | MuttonJelly | SoupJelly => Operation::Cool,
            CookedHam | ScallionOil | ChiliOil => Operation::Fry,
            Bread | StrawberryPastry => Operation::Bake,
        }
    }
    pub fn skill(self) -> Option<super::Technique> {
        use super::Technique::*;
        Some(match self.fixture() {
            Fixture::Board
                if matches!(
                    self,
                    Recipe::ShapeDinnerPlate | Recipe::ShapeBakingTray | Recipe::ShapeRamekin
                ) =>
            {
                return None;
            }
            Fixture::Board => Cutting,
            Fixture::Grill => Turning,
            Fixture::Stew | Fixture::Oven => Heat,
            Fixture::Bowl
            | Fixture::Rolling
            | Fixture::TofuPress
            | Fixture::Brewery
            | Fixture::Fermenter => Assembly,
            _ => return None,
        })
    }
    pub fn check_skill(self, progress: &super::Progress) -> Result<(), &'static str> {
        if self.skill().is_some_and(|t| !progress.mastered(t)) {
            return Err("请先练习对应技法");
        }
        Ok(())
    }

    /// Quantities of seasoning in the prep registry use the same small
    /// measures as recipes. Water and milk remain whole cups.
    pub fn measured(self, item: Item) -> bool {
        super::seasoning_capacity(item).is_some() && self.ingredients().any(|(i, _)| i == item)
    }

    pub fn is_continuation(self) -> bool {
        matches!(self, Self::AgedVinegar | Self::FullyRisen)
    }
    pub fn matches(self, slots: &[super::SlotView]) -> bool {
        if self.is_continuation() || slots.is_empty() || slots.iter().any(|v| v.portion.is_some()) {
            return false;
        }
        let mut raw: Vec<_> = slots.iter().map(|v| v.stack).collect();
        for (item, count) in self
            .ingredients()
            .chain(self.tools().iter().map(|&t| (t, 1)))
        {
            let mut need = count;
            while need > 0 {
                let Some(i) = raw.iter().position(|s| s.item == item) else {
                    return false;
                };
                let supply = raw.remove(i);
                need = need.saturating_sub(u16::from(supply.seasoning_units().unwrap_or(1)));
            }
        }
        if self.needs_fire() {
            if let Some(i) = raw
                .iter()
                .position(|s| s.item == Item::Charcoal || s.item.is_raw_log())
            {
                raw.swap_remove(i);
            }
        }
        raw.is_empty()
            || (self == Self::HandmadeNoodles && raw.iter().all(|v| v.item == Item::DirectDough))
    }
    pub fn resolve(site: Fixture, op: Operation, slots: &[super::SlotView]) -> Option<Self> {
        let mut found = Self::for_station(site).filter(|r| r.operation() == op && r.matches(slots));
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }
    pub fn all() -> impl Iterator<Item = Self> {
        DEFINITIONS.iter().map(|entry| entry.recipe)
    }
}
impl Recipe {
    fn definition(self) -> &'static Definition {
        &DEFINITIONS[self as usize]
    }

    pub fn for_station(site: Fixture) -> impl Iterator<Item = Self> {
        DEFINITIONS
            .iter()
            .filter(move |recipe| recipe.site == site)
            .map(|recipe| recipe.recipe)
    }

    pub fn fixture(self) -> Fixture {
        self.definition().site
    }
    pub fn product(self) -> Item {
        self.definition().outputs[0].item
    }

    pub fn ingredients(self) -> impl Iterator<Item = (Item, u16)> {
        self.definition()
            .inputs
            .iter()
            .map(|ingredient| (ingredient.item, ingredient.count))
    }

    pub fn ticks(self) -> u32 {
        self.definition().ticks
    }

    pub fn tools(self) -> &'static [Item] {
        self.definition().retained
    }
    pub fn needs_fire(self) -> bool {
        self.definition().site.has_firebox()
    }

    fn natural_rate(self, temperature: i16) -> u32 {
        if matches!(
            self.definition().site,
            Fixture::Fermenter | Fixture::Brewery
        ) {
            if (17..=27).contains(&temperature) {
                4
            } else if (8..=35).contains(&temperature) {
                2
            } else {
                1
            }
        } else {
            4
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Batch {
    at: BlockPosition,
    #[serde(default)]
    slot: usize,
    recipe: Recipe,
    progress: u32,
    #[serde(default)]
    suitable_progress: u32,
    required: u32,
    temperature: i16,
    inputs: Vec<Stack>,
    returns: Vec<Stack>,
    outputs: Vec<Stack>,
}

impl Batch {
    #[cfg(test)]
    fn new(
        at: BlockPosition,
        recipe: Recipe,
        inventory: &mut Inventory,
        trays: &mut tray::Inputs,
    ) -> Result<Self, &'static str> {
        let mut staged = trays.at(at).to_vec();
        let batch = Self::from_load(at, 0, recipe, &mut inventory.food, &mut staged)?;
        trays.set(at, staged);
        Ok(batch)
    }

    fn from_load(
        at: BlockPosition,
        slot: usize,
        recipe: Recipe,
        food: &mut FoodBook,
        staged: &mut Vec<tray::Ingredient>,
    ) -> Result<Self, &'static str> {
        let definition = recipe.definition();
        let pull = |slots: &mut Vec<tray::Ingredient>, accepts: &dyn Fn(Stack) -> bool| {
            tray::pull(slots, food, accepts).ok_or("请将材料、工具和燃料放到工位")
        };
        let mut inputs = Vec::new();
        let mut returns = Vec::new();
        for input in definition.inputs {
            let mut need = input.count;
            while need > 0 {
                let stack = pull(staged, &|s| s.item == input.item)?;
                if let Some(units) = stack.seasoning_units() {
                    need = need.saturating_sub(u16::from(units));
                } else {
                    let vessel = crate::survival::meal_container(stack.item, true).or_else(|| {
                        matches!(stack.item, Item::SoySlurry | Item::PotatoSlurry)
                            .then_some(Item::Bowl)
                    });
                    returns.extend(vessel.map(|item| Stack::new(item, 1)));
                    need -= 1;
                }
                // Keep the original unit exactly once until completion.
                // Cancelling the batch can then return an intact bottle.
                inputs.push(stack);
            }
        }
        for &item in definition.retained {
            returns.push(pull(staged, &|stack| stack.item == item)?);
        }
        for s in &mut inputs {
            *s = food.relocate(*s, Storage::Working);
        }
        Ok(Self {
            at,
            slot,
            recipe,
            progress: 0,
            suitable_progress: 0,
            required: definition.ticks * 4,
            temperature: 20,
            inputs,
            returns,
            outputs: Vec::new(),
        })
    }

    fn finish_measures(&mut self, food: &mut FoodBook) {
        if self.recipe.is_continuation() {
            return;
        }
        for (item, mut need) in self
            .recipe
            .ingredients()
            .filter(|(item, _)| self.recipe.measured(*item))
        {
            for &stack in self.inputs.iter().filter(|s| s.item == item) {
                let (_, left, empty) = super::split_measure(stack, &mut need);
                if let Some(left) = left {
                    self.returns
                        .push(food.relocate(left, Storage::Air(self.at)));
                }
                if empty {
                    self.returns.push(Stack::new(Item::Cup, 1));
                }
            }
            debug_assert_eq!(need, 0);
        }
    }

    fn advance(&mut self, weather: i16, food: &mut FoodBook) {
        if self.progress >= self.required {
            return;
        }
        let rate = self.recipe.natural_rate(weather);
        let gain = rate.min(self.required - self.progress);
        if matches!(
            self.recipe,
            Recipe::HalfRisen | Recipe::FullyRisen | Recipe::NaturallyRisen
        ) && rate == 4
        {
            self.suitable_progress += gain;
        }
        self.progress += gain;
        if self.progress == self.required {
            self.finish_measures(food);
            let original = self.inputs.first().copied();
            for &ingredient in self.recipe.definition().outputs {
                let continuation = original.filter(|stack| {
                    self.recipe == Recipe::AgedVinegar && stack.item == Item::LightRiceVinegar
                        || self.recipe == Recipe::FullyRisen && stack.item == Item::HalfRisenDough
                });
                let mut stack = Stack::new(
                    ingredient.item,
                    continuation.map_or(ingredient.count, |stack| stack.count),
                );
                if ingredient.item == Item::RoastedMeat {
                    // Stock recipes yield cooked meat from their first ingredient.
                    stack = stack.with_food_sources([original.map(|s| s.item), None]);
                }
                if matches!(ingredient.item, Item::HalfRisenDough | Item::RisenDough)
                    && self.suitable_progress * 2 >= self.required
                {
                    stack = stack.mark_proofed();
                }
                if matches!(
                    ingredient.item,
                    Item::RiceWine
                        | Item::LightRiceVinegar
                        | Item::AgedRiceVinegar
                        | Item::SoySauce
                        | Item::TomatoSauce
                        | Item::SoyBeanPaste
                        | Item::BurgerSauce
                        | Item::ScallionOil
                        | Item::ChiliOil
                ) {
                    stack = stack.as_loose_seasoning();
                }
                if let Some(original) = original
                    && self.recipe.definition().site == Fixture::Board
                {
                    stack = food.prepare_raw(original, stack);
                }
                self.outputs
                    .push(food.relocate(stack, Storage::Air(self.at)));
            }
            self.inputs.clear();
        }
    }

    fn done(&self) -> bool {
        self.progress == self.required
    }

    fn reclaim(
        &mut self,
        inventory: &mut Inventory,
        amount: usize,
    ) -> Result<&'static str, &'static str> {
        if !self.done() {
            return Err("这一批还在加工");
        }
        for _ in 0..amount.max(1) {
            let Some(stack) = self.outputs.first_mut() else {
                break;
            };
            if inventory.deposit(stack.single()) != 0 {
                return Err("背包已满");
            }
            stack.count -= 1;
            if stack.count == 0 {
                self.outputs.remove(0);
            }
        }
        if self.outputs.is_empty() {
            self.returns.retain_mut(|stack| {
                stack.count = inventory.deposit(*stack);
                stack.count != 0
            });
        }
        Ok("领取备料")
    }

    fn cancel(&mut self, inventory: &mut Inventory) -> Result<&'static str, &'static str> {
        let mut reserved = inventory.clone();
        if self.done() {
            for &stack in self.outputs.iter().chain(&self.returns) {
                if reserved.deposit(stack) != 0 {
                    return Err("背包空间不足");
                }
            }
        } else {
            for &stack in &self.inputs {
                if reserved.deposit(stack) != 0 {
                    return Err("背包空间不足");
                }
            }
            for &tool in self.recipe.definition().retained {
                if reserved.deposit(Stack::new(tool, 1)) != 0 {
                    return Err("背包空间不足");
                }
            }
        }
        *inventory = reserved;
        self.outputs.clear();
        self.inputs.clear();
        self.returns.clear();
        self.progress = self.required;
        Ok("已收回本批")
    }

    fn continue_batch(&mut self, inventory: &mut Inventory) -> Result<&'static str, &'static str> {
        if !self.done()
            || self.outputs.len() != 1
            || self.outputs[0].item != self.recipe.product()
            || !inventory.food.fresh_enough(self.outputs[0])
        {
            return Err("需要尚未变质的本批余料");
        }
        if self.recipe == Recipe::HalfRisen {
            self.recipe = Recipe::FullyRisen;
            self.progress = Recipe::HalfRisen.ticks() * 4;
            self.required = self.recipe.ticks() * 4;
            self.inputs.extend(
                self.outputs
                    .drain(..)
                    .map(|s| inventory.food.relocate(s, Storage::Working)),
            );
            return Ok("余量继续发酵");
        }
        if self.recipe != Recipe::LightVinegar {
            return Err("取走部分清香米醋后，余量可继续酿造");
        }
        let qty = self.outputs[0].count;
        // The reduced batch still takes the difference between the two target ages.
        self.recipe = Recipe::AgedVinegar;
        self.progress = DAY * 4;
        self.required = 2 * DAY * 4;
        self.inputs.push(inventory.food.relocate(
            Stack::new(Item::LightRiceVinegar, qty).as_loose_seasoning(),
            Storage::Working,
        ));
        self.outputs.clear();
        Ok("余量继续醇化")
    }
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub output: Option<Stack>,
    pub recipe: Recipe,
    pub progress: f32,
    pub ready: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Preparations {
    #[serde(default, skip_serializing_if = "tray::Inputs::is_empty")]
    pub(crate) inputs: tray::Inputs,
    #[serde(default, skip_serializing_if = "tray::Inputs::is_empty")]
    pub(crate) challenge: tray::Inputs,
    batches: Vec<Batch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rollers: Vec<rolling::Rolling>,
}

impl Preparations {
    pub(crate) fn is_empty(&self) -> bool {
        self.inputs.is_empty()
            && self.challenge.is_empty()
            && self.batches.is_empty()
            && self.rollers.is_empty()
    }

    // Batches are ordered by (physical device, slot). A gap in a shelf
    // does not renumber the remaining batches.
    fn first_at(&self, at: BlockPosition) -> usize {
        self.batches.partition_point(|b| b.at < at)
    }

    pub(crate) fn at(&self, at: BlockPosition) -> Option<View> {
        let batch = self.batches.get(self.first_at(at)).filter(|b| b.at == at)?;
        Some(View {
            output: batch
                .outputs
                .first()
                .or(batch.returns.first().filter(|_| batch.done()))
                .copied(),
            recipe: batch.recipe,
            progress: batch.progress as f32 / batch.required as f32,
            ready: batch.done(),
        })
    }

    pub(crate) fn take_output(
        &mut self,
        at: BlockPosition,
        right: bool,
    ) -> Result<(Stack, Recipe), &'static str> {
        let i = self
            .batches
            .binary_search_by_key(&at, |b| b.at)
            .map_err(|_| "没有加工结果")?;
        self.pick_output(i, right)
    }

    fn pick_output(&mut self, i: usize, right: bool) -> Result<(Stack, Recipe), &'static str> {
        let batch = &mut self.batches[i];
        if !batch.done() {
            return Err("还在加工");
        }
        let items = if batch.outputs.is_empty() {
            &mut batch.returns
        } else {
            &mut batch.outputs
        };
        let first = items.first_mut().ok_or("没有待取物品")?;
        let qty = if right {
            first.count.div_ceil(2)
        } else {
            first.count
        };
        let out = first.with_count(qty);
        if first.count == qty {
            items.remove(0);
        } else {
            *first = first.food_suffix(qty);
        }
        let r = batch.recipe;
        if batch.outputs.is_empty() && batch.returns.is_empty() {
            self.batches.remove(i);
        }
        Ok((out, r))
    }
    pub(crate) fn busy(&self, at: BlockPosition) -> bool {
        self.at(at).is_some() || self.rollers.iter().any(|r| r.at == at && r.busy())
    }

    pub(crate) fn release(&mut self, at: BlockPosition) -> Vec<Stack> {
        self.rollers.retain(|r| r.at != at);
        let first = self.first_at(at);
        let end = self.batches.partition_point(|b| b.at <= at);
        let mut stacks = Vec::new();
        for batch in self.batches.drain(first..end) {
            if batch.done() {
                stacks.extend(batch.outputs);
                stacks.extend(batch.returns);
            } else {
                stacks.extend(batch.inputs);
                stacks.extend(batch.recipe.tools().iter().map(|&item| Stack::new(item, 1)));
            }
        }
        stacks
    }

    pub(crate) fn do_action(
        &mut self,
        at: BlockPosition,
        action: Action,
        site: Fixture,
        inventory: &mut Inventory,
        fires: &mut super::fire::Fires,
    ) -> Result<&'static str, &'static str> {
        let index = self.batches.binary_search_by_key(&at, |batch| batch.at);
        match action {
            Action::Put { bag_slot, all } => {
                if self.busy(at) {
                    return Err("请先完成并取走本批");
                }
                if Recipe::for_station(site).next().is_none() {
                    return Err("这里没有备料工位");
                }
                if !inventory.held(bag_slot).is_some_and(|s| {
                    uses_stock(s.item) || s.item == Item::Charcoal || s.item.is_raw_log()
                }) {
                    return Err("请放入材料、工具或燃料");
                }
                return self.inputs.place_bag(
                    at,
                    bag_slot,
                    inventory,
                    all,
                    super::Inlet::Idle(Some(site)),
                );
            }
            Action::Take(slot) => return self.inputs.take_raw(at, slot, inventory),
            _ => {}
        }
        if action == Action::Ignite {
            if !site.has_firebox() || self.busy(at) {
                return Err("需要空闲的炉灶");
            }
            if fires.preheat(at).is_some() {
                return Err("灶火尚未熄灭");
            }
            if fires.left(at) > 0 {
                fires.arm(at);
                return Ok("已用余火预热");
            }
            let mut row = self.inputs.at(at).to_vec();
            let piece = tray::pull(&mut row, &inventory.food, |s| {
                super::kitchen_burn_ticks(s.item).is_some()
            })
            .ok_or("请放入原木或木炭")?;
            fires.feed(at, piece.item);
            fires.arm(at);
            self.inputs.set(at, row);
            return Ok("已点火");
        }
        if let Action::Operate(op) = action {
            let slots = self.inputs.view(at, &inventory.food);
            let recipe = Recipe::resolve(site, op, &slots).ok_or("这组材料和操作无法加工")?;
            if self.rollers.iter().any(|r| r.at == at && r.busy()) {
                return Err("请先擀完当前一批");
            }
            if recipe.definition().site != site {
                return Err("这个工序需要相应厨具");
            }
            let i = index.err().ok_or("先取出本批成品")?;
            let mut staged = self.inputs.at(at).to_vec();
            let fuel = if recipe.needs_fire() && fires.left(at) < recipe.ticks() {
                Some(
                    tray::pull(&mut staged, &inventory.food, |s| {
                        super::kitchen_burn_ticks(s.item).is_some()
                    })
                    .ok_or("灶火不足，请加原木或木炭")?,
                )
            } else {
                None
            };
            let batch = Batch::from_load(at, 0, recipe, &mut inventory.food, &mut staged)?;
            if let Some(piece) = fuel {
                fires.feed(at, piece.item);
            }
            if recipe.needs_fire() {
                fires.use_site(at);
            }
            self.inputs.set(at, staged);
            self.batches.insert(i, batch);
            return Ok("备料已开始");
        }
        let i = index.map_err(|_| "这里没有备料工序")?;
        let batch = &mut self.batches[i];
        let message = match action {
            Action::Collect(count) => batch.reclaim(inventory, count)?,
            Action::Continue => batch.continue_batch(inventory)?,
            Action::Cancel => batch.cancel(inventory)?,
            Action::Ignite
            | Action::Put { .. }
            | Action::Take(_)
            | Action::Roll { .. }
            | Action::CutNoodles
            | Action::TakeSheet
            | Action::StoreSheets
            | Action::Shelf(_)
            | Action::Pickup { .. }
            | Action::Operate(_) => {
                unreachable!()
            }
        };
        if batch.done() && batch.outputs.is_empty() && batch.returns.is_empty() {
            self.batches.remove(i);
        }
        Ok(message)
    }

    pub(crate) fn tick(
        &mut self,
        seed: u64,
        tick: u64,
        world: &World<DenseSection>,
        food: &mut FoodBook,
    ) {
        for roll in &mut self.rollers {
            roll.tick(world, food, tick);
        }
        self.rollers.retain(|r| r.contents().next().is_some());
        for batch in &mut self.batches {
            if batch.done() {
                if tick.is_multiple_of(20) {
                    let mut replacement = Vec::new();
                    // Unused seasoning is kept with the returnable tools, never
                    // as a hidden ingredient of the next recipe.
                    for row in [&mut batch.outputs, &mut batch.returns] {
                        row.retain_mut(|stack| {
                            let mut slot = Some(*stack);
                            replacement.extend(food.rot_slot(&mut slot).into_iter().flatten());
                            if let Some(remaining) = slot {
                                *stack = remaining;
                                true
                            } else {
                                false
                            }
                        });
                        row.append(&mut replacement);
                    }
                }
                continue;
            }
            let room_loaded = Fixture::at(world, batch.at) == Some(batch.recipe.definition().site);
            for stack in &mut batch.inputs {
                *stack = food.relocate(
                    *stack,
                    if room_loaded {
                        Storage::Working
                    } else {
                        Storage::Air(batch.at)
                    },
                );
            }
            if !room_loaded {
                continue;
            }
            if tick.is_multiple_of(20) {
                batch.temperature =
                    crate::environment::air_conditions(seed, tick, batch.at, false).0;
            }
            batch.advance(batch.temperature, food);
        }
    }

    pub(crate) fn food_stacks(&self) -> impl Iterator<Item = Stack> + '_ {
        self.batches
            .iter()
            .flat_map(|batch| {
                batch
                    .inputs
                    .iter()
                    .chain(&batch.outputs)
                    .chain(&batch.returns)
                    .copied()
            })
            .chain(self.rollers.iter().flat_map(|r| r.contents()))
            .chain(self.inputs.food_stacks())
            .chain(self.challenge.food_stacks())
    }
}

pub(crate) fn uses_stock(item: Item) -> bool {
    DEFINITIONS.iter().any(|rule| {
        rule.inputs
            .iter()
            .chain(rule.outputs)
            .any(|ingredient| ingredient.item == item)
            || rule.retained.contains(&item)
    })
}

pub(crate) fn guide(entries: &mut Vec<Entry>) {
    for rule in DEFINITIONS {
        let mut parts = match rule.site {
            Fixture::Stew | Fixture::Grill => vec![
                Part::one(Role::Station, Item::KitchenStove, 1),
                Part::one(
                    Role::Tool,
                    if rule.site == Fixture::Stew {
                        Item::KitchenBoilingPot
                    } else {
                        Item::KitchenFryingPan
                    },
                    1,
                ),
            ],
            f => vec![Part::one(Role::Station, f.item(), 1)],
        };
        super::guide_hearth(&mut parts, rule.recipe.needs_fire());
        parts.extend(
            rule.inputs
                .iter()
                .map(|ingredient| Part::one(Role::Input, ingredient.item, ingredient.count)),
        );
        parts.extend(
            rule.retained
                .iter()
                .map(|&tool| Part::one(Role::Tool, tool, 1)),
        );
        parts.extend(
            rule.outputs
                .iter()
                .map(|ingredient| Part::one(Role::Product, ingredient.item, ingredient.count)),
        );
        let mut entry =
            Entry::from_rule(Method::Processing, "在厨具备料", "kitchen/prep.rs", parts);
        entry.ticks = u16::try_from(rule.ticks).ok();
        entry.note = match rule.recipe {
            Recipe::FirstStarter => "细粉加熟水留出第一份酵种。续种需另留一份。",
            Recipe::BrewStarter => "熟米饭和酵种发酵得酒曲，酿米酒和调味品都要用。",
            Recipe::AgedVinegar => "清香米醋留在原桶，点继续酿造。",
            Recipe::FullyRisen => "半发面留在原容器，点继续发酵。",
            Recipe::Aging => "熟成架上每格单独计时。鲜奶酪放满两日。",
            Recipe::CenturyEgg => "石灰岩经大陶窑烧成生石灰，再加水制熟石灰。",
            Recipe::ChickenJelly
            | Recipe::BeefJelly
            | Recipe::PorkJelly
            | Recipe::MuttonJelly
            | Recipe::SoupJelly => "熟成架冷凝一份汤。可与奶酪分格同时加工。",
            Recipe::Tofu | Recipe::PotatoStarch => "用滤布压滤。水力石磨接水后可磨浆。",
            Recipe::BeefStock => "出汤后别忘了取出熟牛肉，可接兰州牛肉面。",
            Recipe::CookedHam => "先用陶罐腌肉，再到装了煎盘的灶上煎熟。",
            _ if rule.inputs.iter().any(|i| rule.recipe.measured(i.item)) => {
                "调味按小份扣。取成品时收回余料，用完最后一份返杯。"
            }
            _ if rule.recipe.needs_fire() => "原木可烧 150 秒，木炭 300 秒。余火可接着加工。",
            _ => rule.recipe.operation().label(),
        };
        entries.push(entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_rise_records_progress_in_range_not_the_temperature_at_pickup() {
        let make = |warm_steps: u32| {
            let mut inv = Inventory::default();
            let mut trays = tray::Inputs::default();
            let at = BlockPosition([1, 1, 1]);
            for item in [Item::DirectDough, Item::DirectDough, Item::YeastStarter] {
                assert_eq!(inv.deposit(Stack::new(item, 1)), 0);
                trays
                    .place_bag(
                        at,
                        0,
                        &mut inv,
                        false,
                        super::super::Inlet::Idle(Some(Fixture::Fermenter)),
                    )
                    .unwrap();
            }
            let mut batch = Batch::new(at, Recipe::HalfRisen, &mut inv, &mut trays).unwrap();
            for _ in 0..warm_steps {
                batch.advance(17, &mut inv.food);
            }
            while !batch.done() {
                batch.advance(28, &mut inv.food);
            }
            batch.outputs[0]
        };
        let warm = make(450);
        let cold = make(449);
        assert!(warm.proofed_in_range());
        assert!(!cold.proofed_in_range());
        assert!(!warm.can_merge(cold));
    }
    #[test]
    fn cheese_is_protected_only_during_aging_and_vinegar_can_continue_after_a_split() {
        let mut inventory = Inventory::default();
        inventory.food.enable(1122);
        inventory
            .food
            .update_clock(1122, 0, 20, crate::AirHumidity::Normal);
        assert_eq!(inventory.deposit(Stack::new(Item::FreshCheese, 1)), 0);
        let mut trays = tray::Inputs::default();
        let rack = BlockPosition([1, 1, 1]);
        assert!(Batch::new(rack, Recipe::Aging, &mut inventory, &mut trays).is_err());
        trays
            .place_bag(
                rack,
                0,
                &mut inventory,
                false,
                super::super::Inlet::Idle(Some(Recipe::Aging.fixture())),
            )
            .unwrap();
        let mut batch = Batch::new(rack, Recipe::Aging, &mut inventory, &mut trays).unwrap();
        inventory
            .food
            .update_clock(1122, u64::from(DAY) * 2, 20, crate::AirHumidity::Normal);
        assert!(inventory.food.fresh_enough(batch.inputs[0]));
        for _ in 0..2 * DAY {
            batch.advance(20, &mut inventory.food);
        }
        assert_eq!(batch.outputs[0].item, Item::AgedCheese);
        assert_eq!(
            inventory.food.reading(batch.outputs[0]).unwrap().spoilage,
            0
        );
        inventory
            .food
            .update_clock(1122, u64::from(DAY) * 3, 20, crate::AirHumidity::Normal);
        assert!(inventory.food.reading(batch.outputs[0]).unwrap().spoilage > 0);

        for (item, count) in [
            (Item::RiceWine, 2),
            (Item::BoiledWaterCup, 1),
            (Item::BrewStarter, 1),
        ] {
            assert_eq!(inventory.deposit(Stack::new(item, count)), 0);
        }
        let brewery = BlockPosition([2, 1, 1]);
        for slot in 0..3 {
            trays
                .place_bag(
                    brewery,
                    slot,
                    &mut inventory,
                    true,
                    super::super::Inlet::Idle(Some(Recipe::LightVinegar.fixture())),
                )
                .unwrap();
        }
        let mut vinegar = Batch::new(
            BlockPosition([2, 1, 1]),
            Recipe::LightVinegar,
            &mut inventory,
            &mut trays,
        )
        .unwrap();
        for _ in 0..DAY {
            vinegar.advance(20, &mut inventory.food);
        }
        assert_eq!(vinegar.outputs[0].count, 4);
        vinegar.reclaim(&mut inventory, 1).unwrap();
        vinegar.continue_batch(&mut inventory).unwrap();
        for _ in 0..DAY {
            vinegar.advance(20, &mut inventory.food);
        }
        assert_eq!(vinegar.outputs[0].item, Item::AgedRiceVinegar);
        assert_eq!(vinegar.outputs[0].count, 3);
        assert_eq!(vinegar.outputs[0].seasoning_units(), Some(1));
    }
}
