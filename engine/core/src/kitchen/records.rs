//! Cook, eat and display are three separate events. Nothing is awarded
//! for merely possessing an item or opening a chapter.
use super::{Connection, Fixture, GrillMount, Progress, Recipe, Technique, specialty};
use crate::{DenseSection, World, content::Item};
use serde::{Deserialize, Serialize};

use Item::*;
pub const CAMP_FOOD: &[Item] = &[
    RoastedMeat,
    RoastedFish,
    RoastedEgg,
    BakedPotato,
    Porridge,
    CookedRice,
    MeatSoup,
    FishSoup,
    DriedVegetables,
    DriedFruit,
    SaltedPork,
    PickledCabbage,
];
pub const BAKERY: &[Item] = &[
    Flatbread,
    Bread,
    StrawberryPastry,
    GrainPotatoCrisp,
    CrispMixedBeans,
    DriedVegetableMushrooms,
    SugaredStrawberries,
    JamBread,
    FreshCheese,
];
pub const PANTRY: &[Item] = &[CookedHam, AgedCheese, Tofu, CenturyEgg, FermentedCabbage];
pub const RAW_FOOD: &[Item] = &[
    Apple,
    Strawberry,
    Watermelon,
    Carrot,
    Tomato,
    Cucumber,
    Onion,
    Cabbage,
    Potato,
    Bean,
    Peanut,
    Kelp,
    WhiteMushroom,
    Egg,
    MilkCup,
    Beef,
    Mutton,
    Pork,
    RawChicken,
    Fish,
];
pub const MEAT_MENU: &[Item] = &[
    RoastedMeat,
    RoastedFish,
    MeatSoup,
    FishSoup,
    SaltedPork,
    CookedHam,
    MeatWrap,
    Potstickers,
    WhiteCutChicken,
    BeefPotatoStew,
    FreshFishPorridge,
    HainanChickenRice,
    SushiPlatter,
    Burger,
    SweetSourRibs,
    PanFriedBuns,
    LanzhouBeefNoodles,
    CenturyEggPorkCongee,
    ClaypotRice,
    YellowBraisedChicken,
    TomatoBeefBrisket,
    RedBraisedPork,
    PickledCabbageFish,
    SteamedFish,
    BeefCurryRice,
    CuminLamb,
    SweetSourFish,
    ShepherdsPie,
    Pizza,
    SoupDumplings,
    DanDanNoodles,
    ZhajiangNoodles,
];
pub const REQUIRED_EQUIPMENT: &[Item] = &[
    KitchenPrepBoard,
    KitchenMixingBowl,
    KitchenRollingBoard,
    KitchenBoilingPot,
    KitchenSteamer,
    KitchenFryingPan,
    KitchenSkewers,
    KitchenOven,
];
pub fn advanced() -> impl Iterator<Item = Recipe> {
    Recipe::ALL
        .iter()
        .copied()
        .filter(|r| r.definition().perfect_ms.is_some())
}
pub fn daily_food() -> impl Iterator<Item = Item> {
    CAMP_FOOD
        .iter()
        .chain(BAKERY)
        .copied()
        .chain(
            Recipe::ALL
                .iter()
                .map(|r| r.definition())
                .filter(|d| d.perfect_ms.is_none())
                .map(|d| d.product),
        )
        .chain(PANTRY.iter().copied())
}
pub fn menu() -> impl Iterator<Item = Item> {
    daily_food().chain(advanced().map(|r| r.definition().product))
}
pub fn table_food(i: Item) -> bool {
    specialty(i) || daily_food().any(|v| v == i)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Award {
    Forager,
    Carnivore,
    Kitchen,
    Practice,
    Feast,
    EveryDish,
    Michelin,
    Banquet,
}
impl Award {
    pub const ALL: [Self; 8] = [
        Self::Forager,
        Self::Carnivore,
        Self::Kitchen,
        Self::Practice,
        Self::Feast,
        Self::EveryDish,
        Self::Michelin,
        Self::Banquet,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Forager => "神农尝百草",
            Self::Carnivore => "我爱肉食",
            Self::Kitchen => "厨房大师",
            Self::Practice => "炉火纯青",
            Self::Feast => "一桌好菜",
            Self::EveryDish => "百味人间",
            Self::Michelin => "米其林五星",
            Self::Banquet => "满汉全席",
        }
    }
    pub fn points(self) -> u32 {
        match self {
            Self::Practice => 10,
            Self::Feast | Self::Forager | Self::Kitchen => 30,
            Self::Carnivore | Self::EveryDish => 100,
            Self::Michelin | Self::Banquet => 300,
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Forager => "亲自尝遍可生食的原料。",
            Self::Carnivore => "做出每一种肉类和鱼类制品。",
            Self::Kitchen => "在同一座厨台接齐加工工位与灶具附件。",
            Self::Practice => "通过四类技法的独立练习。",
            Self::Feast => "在同一张拼桌上摆齐六类真菜。",
            Self::EveryDish => "亲手做过所有已开放的食品。",
            Self::Michelin => "把每道已开放名菜至少做出一次完美。",
            Self::Banquet => "在同一张拼桌同时陈列所有名菜的永久模型。",
        }
    }
}
#[derive(Default, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Journal {
    made: Vec<Item>,
    tasted: Vec<Item>,
    equipment: Vec<Item>,
    best_kitchen: Vec<Item>,
    pub(crate) earned: Vec<Award>,
}
fn insert(list: &mut Vec<Item>, item: Item) -> bool {
    if list.contains(&item) {
        false
    } else {
        list.push(item);
        true
    }
}
impl Progress {
    pub fn has_made(&self, i: Item) -> bool {
        self.journal.made.contains(&i)
            || Recipe::for_product(i).is_some_and(|r| self.dish(r).cooked > 0)
    }
    pub fn has_tasted(&self, item: Item) -> bool {
        self.journal.tasted.contains(&item)
    }
    pub fn seen_equipment(&self, item: Item) -> bool {
        self.journal.equipment.contains(&item)
    }
    pub fn best_kitchen(&self) -> &[Item] {
        &self.journal.best_kitchen
    }
    pub fn earned(&self, award: Award) -> bool {
        self.journal.earned.contains(&award)
    }
    pub fn points(&self) -> u32 {
        self.journal.earned.iter().map(|a| a.points()).sum::<u32>()
            + 2 * advanced().filter(|&r| self.dish(r).first_perfect).count() as u32
    }
    pub(crate) fn grant(&mut self, award: Award) {
        if !self.earned(award) {
            self.journal.earned.push(award);
        }
    }
    pub(crate) fn record_tasting(&mut self, item: Item) {
        let item = match item {
            RawBeefSteak => Beef,
            FishMeat => Fish,
            _ => item,
        };
        if RAW_FOOD.contains(&item)
            && insert(&mut self.journal.tasted, item)
            && RAW_FOOD.iter().all(|&i| self.has_tasted(i))
        {
            self.grant(Award::Forager);
        }
    }
    pub(crate) fn check_learning(&mut self) {
        if Technique::ALL.into_iter().all(|t| self.mastered(t)) {
            self.grant(Award::Practice);
        }
    }
    pub(crate) fn record_product(&mut self, item: Item) {
        if item == KitchenCookbook || matches!(item, LightRiceVinegar | AgedRiceVinegar) {
            insert(&mut self.journal.made, item);
            return;
        }
        if !table_food(item) {
            return;
        }
        if insert(&mut self.journal.made, item) {
            if MEAT_MENU.iter().all(|&i| self.has_made(i)) {
                self.grant(Award::Carnivore);
            }
            if menu().all(|i| self.has_made(i)) {
                self.grant(Award::EveryDish);
            }
        }
    }
    pub(crate) fn check_perfect(&mut self) {
        if advanced().next().is_some() && advanced().all(|r| self.dish(r).first_perfect) {
            self.grant(Award::Michelin);
        }
    }
    pub(crate) fn observe_counter(&mut self, f: Fixture) {
        if matches!(f, Fixture::Counter | Fixture::Drawer | Fixture::Cabinet) {
            insert(&mut self.journal.equipment, f.item());
        }
    }
    pub(crate) fn observe_fixture(&mut self, kind: Fixture) {
        if matches!(
            kind,
            Fixture::AgingRack
                | Fixture::Brewery
                | Fixture::Fermenter
                | Fixture::DiningTable
                | Fixture::TofuPress
        ) {
            insert(&mut self.journal.equipment, kind.item());
        }
    }
    pub(crate) fn observe_connection(&mut self, c: &Connection, world: &World<DenseSection>) {
        if c.owner().is_none() {
            return;
        }
        let mut installed = vec![];
        for &at in c.pantries.iter().chain(&c.racks) {
            if let Some(f) = Fixture::at(world, at) {
                insert(&mut installed, f.item());
            }
        }
        for device in &c.devices {
            if let Some(base) = device
                .at
                .checked_offset([0, -1, 0])
                .and_then(|at| Fixture::at(world, at))
            {
                self.observe_counter(base);
            }
            insert(&mut installed, device.fixture.item());
            if device.steamer {
                insert(&mut installed, KitchenSteamer);
            }
            if let Some(mount) = device.grill {
                insert(&mut installed, GrillMount::item(mount));
            }
        }
        for &i in &installed {
            insert(&mut self.journal.equipment, i);
        }
        installed.retain(|i| REQUIRED_EQUIPMENT.contains(i));
        if installed.len() > self.journal.best_kitchen.len() {
            self.journal.best_kitchen = installed;
        }
        if self.journal.best_kitchen.len() == REQUIRED_EQUIPMENT.len() {
            self.grant(Award::Kitchen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_checklists_are_live_and_do_not_include_starter_rations() {
        assert_eq!(daily_food().count(), 38);
        assert_eq!(advanced().count(), 31);
        let mut seen = vec![];
        for item in menu() {
            assert!(
                insert(&mut seen, item) && item.is_food() && !item.is_retired(),
                "{item:?}"
            );
        }
        assert!(!seen.contains(&CompressedBiscuit));
        for &item in RAW_FOOD {
            assert!(item.is_food(), "{item:?}");
        }
        for &item in MEAT_MENU {
            assert!(seen.contains(&item), "{item:?}");
        }
        let mut log = Progress::default();
        for _ in 0..2 {
            for i in menu() {
                log.record_product(i);
            }
            for &i in RAW_FOOD {
                log.record_tasting(i);
            }
        }
        assert_eq!(
            log.points(),
            Award::Forager.points() + Award::EveryDish.points() + Award::Carnivore.points()
        );
        assert!(!log.earned(Award::Michelin));
    }
}
