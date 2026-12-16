//! A table cell holds either food or four reusable miniature settings.
//! Miniatures are recipe references only. They never enter inventory.
use super::Recipe;
use crate::{BlockPosition, content::Item};
use serde::{Deserialize, Serialize};

pub type ExhibitSlots = [Option<Recipe>; 4];
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiningAction {
    Eat,
    Take,
    Exhibit { slot: u8, recipe: Recipe },
    Clear(u8),
    SaveMenu,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Course {
    Staple,
    Hot,
    Cold,
    Soup,
    Dessert,
    Fruit,
}
impl Course {
    pub const ALL: [Self; 6] = [
        Self::Staple,
        Self::Hot,
        Self::Cold,
        Self::Soup,
        Self::Dessert,
        Self::Fruit,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Staple => "主食",
            Self::Hot => "热菜",
            Self::Cold => "凉菜",
            Self::Soup => "汤",
            Self::Dessert => "甜点",
            Self::Fruit => "果盘",
        }
    }
    pub fn of(i: Item) -> Self {
        use Item::*;
        match i {
            SeasonalFruitPlate => Self::Fruit,
            MeatSoup | FishSoup | MushroomSoup | TofuSoup | PickledCabbageFish => Self::Soup,
            CucumberSalad | CenturyEggTofu | PickledCabbage | FermentedCabbage
            | WhiteCutChicken | SushiPlatter | CenturyEgg | Tofu => Self::Cold,
            CaramelPudding | Cheesecake | FruitCake | ApplePie | StrawberryPastry
            | SugaredStrawberries | JamBread | DriedFruit | FreshCheese => Self::Dessert,
            CookedRice | Porridge | Flatbread | Bread | BakedPotato | GrainPotatoCrisp
            | GrainBeanBowl | MashedPotatoes | FreshFishPorridge | EightTreasureCongee
            | CenturyEggPorkCongee | ClaypotRice | HainanChickenRice | BeefCurryRice
            | LanzhouBeefNoodles | ZhajiangNoodles | OilSplashedNoodles | DanDanNoodles
            | ScallionPancake | Pizza | Burger | MeatWrap => Self::Staple,
            _ => Self::Hot,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct MenuEntry {
    pub at: BlockPosition,
    pub item: Item,
    pub portions: u8,
}
#[derive(Default, Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Exhibition {
    pub settings: Vec<(BlockPosition, ExhibitSlots)>,
    pub plan: Vec<MenuEntry>,
}
impl Exhibition {
    pub fn at(&self, at: BlockPosition) -> ExhibitSlots {
        self.settings
            .iter()
            .find(|e| e.0 == at)
            .map_or([None; 4], |e| e.1)
    }
    pub fn remove(&mut self, at: BlockPosition) {
        self.settings.retain(|e| e.0 != at);
    }
    pub fn set(&mut self, at: BlockPosition, slots: ExhibitSlots) {
        self.remove(at);
        if slots.iter().any(Option::is_some) {
            self.settings.push((at, slots));
        }
    }
}
#[derive(Default, Debug, Clone)]
pub struct TableSummary {
    pub cells: usize,
    pub courses: Vec<Course>,
    pub models: Vec<Recipe>,
    pub dishes: Vec<MenuEntry>,
    pub missing: Vec<MenuEntry>,
}
impl TableSummary {
    pub fn feast(&self) -> bool {
        self.courses.len() == Course::ALL.len()
    }
    pub fn complete(&self) -> bool {
        !self.models.is_empty() && super::advanced().all(|r| self.models.contains(&r))
    }
}
