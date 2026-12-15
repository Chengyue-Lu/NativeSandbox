use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, DenseSection, WORLD_DAY_TICKS, World,
    content::{Inventory, Item, Stack},
    food_freshness::{FoodBook, Storage},
    guide::{Entry, Method, Part, Role},
};

use super::{Fixture, service::tray};
mod rolling;
pub use rolling::RollingView;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Put {
        recipe: Recipe,
        bag_slot: usize,
        all: bool,
    },
    Take(usize),
    Roll {
        all: bool,
    },
    StoreSheets,
    CutNoodles,
    Start(Recipe),
    Collect(usize),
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
    ChickenJelly, Cabinet, 1200, [ChickenStock*1], [StockJelly*1], [];
    BeefJelly, Cabinet, 1200, [BeefStock*1], [StockJelly*1], [];
    PorkJelly, Cabinet, 1200, [PorkStock*1], [StockJelly*1], [];
    MuttonJelly, Cabinet, 1200, [MuttonStock*1], [StockJelly*1], [];
    SoupJelly, Cabinet, 1200, [MeatSoup*1], [StockJelly*1], [];
    CookedHam, Grill, 700, [SaltedPork*1], [CookedHam*1], [];
    PotatoStarch, TofuPress, 750, [PotatoSlurry*1], [PotatoStarch*1], [FilterCloth];
    ScallionOil, Grill, 180, [SpringOnion*1,PeanutOil*1], [ScallionOil*2], [];
    ChiliOil, Grill, 180, [DriedChili*1,PeanutOil*1], [ChiliOil*2], [];
    TomatoSauce, Stew, 500, [Tomato*2,FineSalt*1], [TomatoSauce*2], [];
    BurgerSauce, Bowl, 60, [TomatoSauce*1,LightRiceVinegar*1,RawSugar*1], [BurgerSauce*3], [];
    BurgerSauceAged, Bowl, 60, [TomatoSauce*1,AgedRiceVinegar*1,RawSugar*1], [BurgerSauce*3], [];
    Bread, Oven, 900, [WheatDough*1], [Bread*1], [];
    StrawberryPastry, Oven, 1100, [StrawberryPastryDough*1], [StrawberryPastry*1], [];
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
        matches!(
            self.definition().site,
            Fixture::Stew | Fixture::Grill | Fixture::Oven
        )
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
    recipe: Recipe,
    progress: u32,
    required: u32,
    temperature: i16,
    inputs: Vec<Stack>,
    returns: Vec<Stack>,
    outputs: Vec<Stack>,
}

impl Batch {
    fn new(
        at: BlockPosition,
        recipe: Recipe,
        inventory: &mut Inventory,
        trays: &mut tray::Inputs,
    ) -> Result<Self, &'static str> {
        let definition = recipe.definition();
        let mut staged = trays.at(at).to_vec();
        let pull = |slots: &mut Vec<tray::Ingredient>, accepts: &dyn Fn(Stack) -> bool| {
            tray::pull(slots, &inventory.food, accepts).ok_or("请将材料、工具和燃料放到工位")
        };
        let mut inputs = Vec::new();
        let mut returns = Vec::new();
        for input in definition.inputs {
            for _ in 0..input.count {
                let stack = pull(&mut staged, &|stack| stack.item == input.item)?;
                returns.extend(
                    crate::survival::meal_container(stack.item, true)
                        .or_else(|| match stack.item {
                            Item::SoySlurry | Item::PotatoSlurry => Some(Item::Bowl),
                            _ if stack.is_bottled_seasoning() => Some(Item::Cup),
                            _ => None,
                        })
                        .map(|item| Stack::new(item, 1)),
                );
                inputs.push(stack);
            }
        }
        for &item in definition.retained {
            returns.push(pull(&mut staged, &|stack| stack.item == item)?);
        }
        if recipe.needs_fire() {
            pull(&mut staged, &|stack| {
                stack.item == Item::Charcoal || stack.item.is_raw_log()
            })?;
        }
        trays.set(at, staged);
        for s in &mut inputs {
            *s = inventory.food.relocate(*s, Storage::Working);
        }
        Ok(Self {
            at,
            recipe,
            progress: 0,
            required: definition.ticks * 4,
            temperature: 20,
            inputs,
            returns,
            outputs: Vec::new(),
        })
    }

    fn advance(&mut self, weather: i16, food: &mut FoodBook) {
        if self.progress >= self.required {
            return;
        }
        self.progress = (self.progress + self.recipe.natural_rate(weather)).min(self.required);
        if self.progress == self.required {
            let original = self.inputs.first().copied();
            for &ingredient in self.recipe.definition().outputs {
                let continuation = original.filter(|stack| {
                    self.recipe == Recipe::AgedVinegar && stack.item == Item::LightRiceVinegar
                });
                let mut stack = Stack::new(
                    ingredient.item,
                    continuation.map_or(ingredient.count, |stack| stack.count),
                );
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

    fn continue_vinegar(
        &mut self,
        inventory: &mut Inventory,
    ) -> Result<&'static str, &'static str> {
        if !self.done() || self.recipe != Recipe::LightVinegar || self.outputs.is_empty() {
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

    pub(crate) fn at(&self, at: BlockPosition) -> Option<View> {
        let i = self
            .batches
            .binary_search_by_key(&at, |batch| batch.at)
            .ok()?;
        let batch = &self.batches[i];
        Some(View {
            recipe: batch.recipe,
            progress: batch.progress as f32 / batch.required as f32,
            ready: batch.done(),
        })
    }

    pub(crate) fn busy(&self, at: BlockPosition) -> bool {
        self.at(at).is_some() || self.rollers.iter().any(|r| r.at == at && r.busy())
    }

    pub(crate) fn release(&mut self, at: BlockPosition) -> Vec<Stack> {
        self.rollers.retain(|r| r.at != at);
        let Ok(index) = self.batches.binary_search_by_key(&at, |batch| batch.at) else {
            return Vec::new();
        };
        let batch = self.batches.remove(index);
        if batch.done() {
            batch.outputs.into_iter().chain(batch.returns).collect()
        } else {
            batch
                .inputs
                .into_iter()
                .chain(
                    batch
                        .recipe
                        .definition()
                        .retained
                        .iter()
                        .map(|&item| Stack::new(item, 1)),
                )
                .collect()
        }
    }

    pub(crate) fn do_action(
        &mut self,
        at: BlockPosition,
        action: Action,
        site: Fixture,
        inventory: &mut Inventory,
    ) -> Result<&'static str, &'static str> {
        let index = self.batches.binary_search_by_key(&at, |batch| batch.at);
        match action {
            Action::Put {
                recipe,
                bag_slot,
                all,
            } => {
                if self.busy(at) {
                    return Err("请先完成并取走本批");
                }
                if recipe.fixture() != site {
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
                    super::Inlet::Prep(recipe),
                );
            }
            Action::Take(slot) => return self.inputs.take_raw(at, slot, inventory),
            _ => {}
        }
        if let Action::Start(recipe) = action {
            if self.rollers.iter().any(|r| r.at == at && r.busy()) {
                return Err("请先擀完当前一批");
            }
            if recipe.definition().site != site {
                return Err("这个工序需要相应厨具");
            }
            let i = index.err().ok_or("先取出本批成品")?;
            self.batches
                .insert(i, Batch::new(at, recipe, inventory, &mut self.inputs)?);
            return Ok("备料已开始");
        }
        let i = index.map_err(|_| "这里没有备料工序")?;
        let batch = &mut self.batches[i];
        let message = match action {
            Action::Collect(count) => batch.reclaim(inventory, count)?,
            Action::Continue => batch.continue_vinegar(inventory)?,
            Action::Cancel => batch.cancel(inventory)?,
            Action::Put { .. }
            | Action::Take(_)
            | Action::Roll { .. }
            | Action::CutNoodles
            | Action::StoreSheets
            | Action::Start(_) => {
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
                    batch.outputs.retain_mut(|stack| {
                        let mut slot = Some(*stack);
                        replacement.extend(food.rot_slot(&mut slot).into_iter().flatten());
                        if let Some(remaining) = slot {
                            *stack = remaining;
                            true
                        } else {
                            false
                        }
                    });
                    batch.outputs.extend(replacement);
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
        let mut parts = vec![Part::one(Role::Station, rule.site.item(), 1)];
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
        entry.note = "在设备面板选择工序，再备齐实际用量。";
        entries.push(entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                super::super::Inlet::Prep(Recipe::Aging),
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
                    super::super::Inlet::Prep(Recipe::LightVinegar),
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
        vinegar.continue_vinegar(&mut inventory).unwrap();
        for _ in 0..DAY {
            vinegar.advance(20, &mut inventory.food);
        }
        assert_eq!(vinegar.outputs[0].item, Item::AgedRiceVinegar);
        assert_eq!(vinegar.outputs[0].count, 3);
        assert_eq!(vinegar.outputs[0].seasoning_units(), Some(1));
    }
}
