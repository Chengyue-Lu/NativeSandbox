use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    AnimalKind, BlockPosition, BlockState, DenseSection, World,
    content::{self, Item},
};

pub(crate) const CAPACITY: u8 = 100;

pub(crate) fn is_empty_bucket(value: &u8) -> bool {
    *value == 0
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum FeedFamily {
    Hay,
    Grain,
    Mash,
}

impl FeedFamily {
    pub const ALL: [Self; 3] = [Self::Hay, Self::Grain, Self::Mash];

    pub fn label(self) -> &'static str {
        match self {
            Self::Hay => "草料（牛羊）",
            Self::Grain => "谷料（鸡）",
            Self::Mash => "杂饲（猪）",
        }
    }

    pub(crate) fn for_animal(kind: AnimalKind) -> Option<Self> {
        match kind {
            AnimalKind::Cow | AnimalKind::Sheep => Some(Self::Hay),
            AnimalKind::Chicken => Some(Self::Grain),
            AnimalKind::Pig => Some(Self::Mash),
            AnimalKind::Fish => None,
        }
    }

    pub(crate) fn ration(item: Item) -> Option<(Self, u8)> {
        match item {
            Item::HayBundle => Some((Self::Hay, CAPACITY)),
            Item::Wheat | Item::Rice => Some((Self::Grain, 25)),
            Item::Potato | Item::Carrot => Some((Self::Mash, 25)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TroughContents {
    Water(u8),
    Feed { family: FeedFamily, points: u8 },
}

impl TroughContents {
    pub fn points(self) -> u8 {
        match self {
            Self::Water(points) | Self::Feed { points, .. } => points,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Water(_) => "水量",
            Self::Feed { family, .. } => family.label(),
        }
    }

    pub(crate) fn valid_for(self, state: BlockState) -> bool {
        (1..=CAPACITY).contains(&self.points())
            && matches!(
                (self, state),
                (Self::Water(_), content::WATER_TROUGH) | (Self::Feed { .. }, content::FEED_TROUGH)
            )
    }

    fn with_points(self, points: u8) -> Self {
        match self {
            Self::Water(_) => Self::Water(points),
            Self::Feed { family, .. } => Self::Feed { family, points },
        }
    }

    fn bin(self) -> usize {
        match self {
            Self::Water(_) => 0,
            Self::Feed { family, .. } => 1 + family as usize,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HusbandryEvents {
    pub supplied: bool,
    pub bred: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Troughs {
    stocks: Vec<(BlockPosition, TroughContents)>,
    #[serde(skip)]
    dirty: BTreeSet<BlockPosition>,
}

impl Troughs {
    pub fn is_empty(&self) -> bool {
        self.stocks.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (BlockPosition, TroughContents)> + '_ {
        self.stocks.iter().copied()
    }

    pub fn at(&self, at: BlockPosition) -> Option<TroughContents> {
        let index = self.stocks.binary_search_by_key(&at, |(at, _)| *at).ok()?;
        Some(self.stocks[index].1)
    }

    pub fn set(&mut self, at: BlockPosition, contents: Option<TroughContents>) {
        match (
            self.stocks.binary_search_by_key(&at, |(at, _)| *at),
            contents,
        ) {
            (Ok(index), Some(contents)) if self.stocks[index].1 != contents => {
                self.stocks[index].1 = contents;
            }
            (Ok(index), None) => {
                self.stocks.remove(index);
            }
            (Err(index), Some(contents)) => self.stocks.insert(index, (at, contents)),
            _ => return,
        }
        self.dirty.insert(at);
    }

    pub fn take_dirty(&mut self) -> BTreeSet<BlockPosition> {
        std::mem::take(&mut self.dirty)
    }

    pub fn valid(&self, world: &World<DenseSection>) -> bool {
        self.stocks.windows(2).all(|pair| pair[0].0 < pair[1].0)
            && self.stocks.iter().all(|&(at, contents)| {
                (1..=CAPACITY).contains(&contents.points())
                    && world
                        .block(at)
                        .is_none_or(|state| contents.valid_for(state))
            })
    }

    pub fn stock_totals(&self, cells: &BTreeSet<BlockPosition>) -> [u16; 4] {
        let mut quantities = [0_u16; 4];
        for &at in cells {
            if let Some(contents) = self.at(at) {
                let total = &mut quantities[contents.bin()];
                *total = total.saturating_add(u16::from(contents.points()));
            }
        }
        quantities
    }

    pub fn available(&self, cells: &BTreeSet<BlockPosition>, needs: [u16; 3]) -> [bool; 3] {
        let quantities = self.stock_totals(cells);
        let enough_water = quantities[0] >= needs.iter().copied().fold(0, u16::saturating_add);
        std::array::from_fn(|family| enough_water && quantities[family + 1] >= needs[family])
    }

    pub fn consume(&mut self, cells: &BTreeSet<BlockPosition>, needs: [u16; 3]) -> [bool; 3] {
        let supplies = self.available(cells, needs);
        let mut unserved = [
            needs.iter().copied().fold(0, u16::saturating_add),
            needs[0],
            needs[1],
            needs[2],
        ];
        for &at in cells {
            let Some(stock) = self.at(at) else { continue };
            let request = &mut unserved[stock.bin()];
            let taken = (*request).min(u16::from(stock.points())) as u8;
            if taken != 0 {
                *request -= u16::from(taken);
                let remainder = stock.points() - taken;
                self.set(at, (remainder != 0).then_some(stock.with_points(remainder)));
            }
        }
        supplies
    }
}
