use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    AnimalKind, BlockPosition, BlockState, DenseSection, World,
    content::{self, Item},
};

pub(crate) const CAPACITY: u8 = 100;
const TROUGH_PORTIONS: u16 = 4;
pub(crate) const ANIMAL_MINUTES_PER_MANURE: u16 = 4;
pub(crate) const MANURE_CAPACITY: u16 = 8;
pub(crate) const SEEDS_PER_RATION: u16 = 4;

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
            Self::Mash => "根菜（猪）",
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

    pub(crate) fn ration(item: Item) -> Option<Self> {
        match item {
            Item::HayBundle => Some(Self::Hay),
            Item::Wheat | Item::Rice => Some(Self::Grain),
            Item::Potato | Item::Carrot => Some(Self::Mash),
            _ => None,
        }
    }
    pub fn portion_points(self) -> u16 {
        match self {
            Self::Hay => u16::from(CAPACITY),
            Self::Grain | Self::Mash => 20,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TroughContents {
    Water(u16),
    Feed { family: FeedFamily, points: u16 },
}

impl TroughContents {
    pub fn points(self) -> u16 {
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

    pub fn portion_points(self) -> u16 {
        match self {
            Self::Water(_) => u16::from(CAPACITY),
            Self::Feed { family, .. } => family.portion_points(),
        }
    }

    pub fn capacity(self) -> u16 {
        TROUGH_PORTIONS * self.portion_points()
    }

    pub(crate) fn replenish(self) -> Option<Self> {
        let portion = self.portion_points();
        let capacity = self.capacity();
        let room = capacity - self.points();
        (room >= portion.div_ceil(2))
            .then(|| self.with_points(capacity.min(self.points() + portion)))
    }

    pub(crate) fn valid_for(self, state: BlockState) -> bool {
        (1..=self.capacity()).contains(&self.points())
            && matches!(
                (self, content::trough_item(state)),
                (Self::Water(_), Some(Item::WaterTrough))
                    | (Self::Feed { .. }, Some(Item::FeedTrough))
            )
    }

    fn with_points(self, points: u16) -> Self {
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

#[derive(Debug, Default)]
pub(crate) struct HusbandryEvents {
    pub supplied: bool,
    pub bred: bool,
    pub laid_eggs: Vec<BlockPosition>,
    pub manure: Vec<(BlockPosition, u16)>,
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
                (1..=contents.capacity()).contains(&contents.points())
                    && world
                        .block(at)
                        .is_none_or(|state| contents.valid_for(state))
            })
    }

    pub fn stock_totals(&self, cells: &BTreeSet<BlockPosition>) -> [u32; 4] {
        let mut quantities = [0_u32; 4];
        for &at in cells {
            if let Some(contents) = self.at(at) {
                let total = &mut quantities[contents.bin()];
                *total += u32::from(contents.points());
            }
        }
        quantities
    }

    pub fn available(&self, cells: &BTreeSet<BlockPosition>, needs: [u16; 3]) -> [bool; 3] {
        Self::evaluate_supply(self.stock_totals(cells), needs).1
    }

    pub(crate) fn evaluate_supply(stock: [u32; 4], needs: [u16; 3]) -> (bool, [bool; 3]) {
        let enough_water = stock[0] >= needs.into_iter().map(u32::from).sum();
        let supplied = std::array::from_fn(|family| {
            enough_water && stock[family + 1] >= u32::from(needs[family])
        });
        (enough_water, supplied)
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
            let taken = (*request).min(stock.points());
            if taken != 0 {
                *request -= taken;
                let remainder = stock.points() - taken;
                self.set(at, (remainder != 0).then_some(stock.with_points(remainder)));
            }
        }
        supplies
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trough_accepts_one_portion_when_space_is_at_least_half() {
        let mut water = TroughContents::Water(0);
        for filled in [100, 200, 300, 400] {
            water = water.replenish().unwrap();
            assert_eq!(water, TroughContents::Water(filled));
        }
        assert!(water.replenish().is_none());
        assert_eq!(
            TroughContents::Water(299).replenish(),
            Some(TroughContents::Water(399))
        );
        assert_eq!(
            TroughContents::Water(350).replenish(),
            Some(TroughContents::Water(400))
        );
        assert!(TroughContents::Water(351).replenish().is_none());

        for family in FeedFamily::ALL {
            let content = |points| TroughContents::Feed { family, points };
            let unit = family.portion_points();
            let capacity = content(0).capacity();
            assert_eq!(content(0).replenish(), Some(content(unit)));
            let tail = capacity - unit.div_ceil(2);
            assert_eq!(content(tail).replenish(), Some(content(capacity)));
            assert!(content(tail + 1).replenish().is_none());
        }
    }
}
