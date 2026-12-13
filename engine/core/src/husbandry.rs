use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    AnimalKind, BlockPosition, BlockState, CropKind, DenseSection, World,
    content::{self, Item, Stack},
};

pub(crate) const CAPACITY: u8 = 100;
const WATER_TROUGH_PORTIONS: u16 = 4;
pub(crate) const FEED_TROUGH_CAPACITY: u16 = 200;
const LEGACY_HAY_CAPACITY: u16 = 400;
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
}

#[derive(Clone, Copy)]
pub(crate) struct FeedRation {
    pub family: FeedFamily,
    pub items: &'static [Item],
    pub count: u16,
    pub points: u16,
}

pub(crate) const FEED_RATIONS: &[FeedRation] = &[
    FeedRation {
        family: FeedFamily::Hay,
        items: &[Item::HayBundle],
        count: 1,
        points: 160,
    },
    FeedRation {
        family: FeedFamily::Hay,
        items: &[Item::DryGrass],
        count: 1,
        points: 30,
    },
    FeedRation {
        family: FeedFamily::Hay,
        items: &[Item::LongStraw],
        count: 1,
        points: 20,
    },
    FeedRation {
        family: FeedFamily::Hay,
        items: &[Item::GrassFiber],
        count: 1,
        points: 10,
    },
    FeedRation {
        family: FeedFamily::Grain,
        items: &[Item::Wheat, Item::Rice],
        count: 1,
        points: 30,
    },
    FeedRation {
        family: FeedFamily::Grain,
        items: &[Item::Seeds],
        count: SEEDS_PER_RATION,
        points: 20,
    },
    FeedRation {
        family: FeedFamily::Mash,
        items: &[Item::Potato, Item::Carrot],
        count: 1,
        points: 30,
    },
];

impl FeedRation {
    pub(crate) fn from_stack(stack: Stack) -> Option<Self> {
        if stack.item == Item::Seeds
            && !stack
                .seed_line()
                .is_some_and(|line| matches!(line.crop, CropKind::Wheat | CropKind::Rice))
        {
            return None;
        }
        FEED_RATIONS
            .iter()
            .copied()
            .find(|rule| rule.items.contains(&stack.item))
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

    pub fn capacity(self) -> u16 {
        match self {
            Self::Water(_) => WATER_TROUGH_PORTIONS * u16::from(CAPACITY),
            Self::Feed { .. } => FEED_TROUGH_CAPACITY,
        }
    }

    pub(crate) fn replenish(self, portion: u16) -> Option<Self> {
        let room = self.capacity().saturating_sub(self.points());
        (room >= portion.div_ceil(2)).then(|| self.with_points(self.points() + room.min(portion)))
    }

    fn valid_stock(self) -> bool {
        // Let existing hay stocks run down to the new capacity without losing feed.
        let maximum = match self {
            Self::Feed {
                family: FeedFamily::Hay,
                ..
            } => LEGACY_HAY_CAPACITY,
            _ => self.capacity(),
        };
        (1..=maximum).contains(&self.points())
    }

    pub(crate) fn valid_for(self, state: BlockState) -> bool {
        self.valid_stock()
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
                contents.valid_stock()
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

    pub(crate) fn evaluate_supply(stock: [u32; 4], needs: [u16; 3]) -> (bool, [bool; 3]) {
        let fed: [bool; 3] =
            std::array::from_fn(|family| stock[family + 1] >= u32::from(needs[family]));
        let water_demand: u32 = needs
            .into_iter()
            .zip(fed)
            .filter_map(|(count, has_feed)| has_feed.then_some(u32::from(count)))
            .sum();
        let minimum = u32::from(needs != [0; 3]);
        let enough_water = stock[0] >= water_demand.max(minimum);
        (enough_water, fed.map(|has_feed| has_feed && enough_water))
    }

    pub fn consume(&mut self, cells: &BTreeSet<BlockPosition>, needs: [u16; 3]) -> [bool; 3] {
        let (_, supplies) = Self::evaluate_supply(self.stock_totals(cells), needs);
        let portions: [u16; 3] =
            std::array::from_fn(|family| if supplies[family] { needs[family] } else { 0 });
        let mut unserved = [
            portions.into_iter().fold(0, u16::saturating_add),
            portions[0],
            portions[1],
            portions[2],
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
            water = water.replenish(u16::from(CAPACITY)).unwrap();
            assert_eq!(water, TroughContents::Water(filled));
        }
        assert!(water.replenish(u16::from(CAPACITY)).is_none());
        assert_eq!(
            TroughContents::Water(299).replenish(u16::from(CAPACITY)),
            Some(TroughContents::Water(399))
        );
        assert_eq!(
            TroughContents::Water(350).replenish(u16::from(CAPACITY)),
            Some(TroughContents::Water(400))
        );
        assert!(
            TroughContents::Water(351)
                .replenish(u16::from(CAPACITY))
                .is_none()
        );

        for ration in FEED_RATIONS {
            let family = ration.family;
            let content = |points| TroughContents::Feed { family, points };
            let unit = ration.points;
            assert_eq!(content(0).capacity(), 200);
            assert_eq!(content(0).replenish(unit), Some(content(unit)));
            let tail = 200 - unit.div_ceil(2);
            assert_eq!(content(tail).replenish(unit), Some(content(200)));
            assert!(content(tail + 1).replenish(unit).is_none());
        }
        let legacy = TroughContents::Feed {
            family: FeedFamily::Hay,
            points: 400,
        };
        assert!(legacy.valid_for(content::FEED_TROUGH));
        assert!(legacy.replenish(10).is_none());
    }
}
