use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, DenseSection, World,
    content::{Item, Stack, TANNING_VAT, is_manure_tray},
    husbandry::{ANIMAL_MINUTES_PER_MANURE, MANURE_CAPACITY},
};

const MANURE_MINUTES_CAPACITY: u16 = MANURE_CAPACITY * ANIMAL_MINUTES_PER_MANURE;
const BARK_WATER: u8 = 2;
const HIDES_PER_BATCH: u8 = 2;
const EXTRACT_SECONDS: u16 = 45;
const SOAK_SECONDS: u16 = 90;

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct ManureTrays(Vec<(BlockPosition, u16)>);

impl ManureTrays {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn minutes(&self, at: BlockPosition) -> u16 {
        self.0
            .binary_search_by_key(&at, |&(pos, _)| pos)
            .ok()
            .map_or(0, |index| self.0[index].1)
    }

    fn set(&mut self, at: BlockPosition, minutes: u16) {
        match (self.0.binary_search_by_key(&at, |&(pos, _)| pos), minutes) {
            (Ok(index), 0) => {
                self.0.remove(index);
            }
            (Ok(index), _) => self.0[index].1 = minutes,
            (Err(index), 1..) => self.0.insert(index, (at, minutes)),
            (Err(_), 0) => {}
        }
    }

    /// Returns whether the tray gained its first visible portion.
    pub(crate) fn credit(&mut self, at: BlockPosition, animal_minutes: u16) -> bool {
        let old = self.minutes(at);
        let minutes = old
            .saturating_add(animal_minutes)
            .min(MANURE_MINUTES_CAPACITY);
        if minutes != old {
            self.set(at, minutes);
        }
        old < ANIMAL_MINUTES_PER_MANURE && minutes >= ANIMAL_MINUTES_PER_MANURE
    }

    pub(crate) fn portions(&self, at: BlockPosition) -> u16 {
        self.minutes(at) / ANIMAL_MINUTES_PER_MANURE
    }

    pub(crate) fn pending_minutes(&self, at: BlockPosition) -> u16 {
        self.minutes(at) % ANIMAL_MINUTES_PER_MANURE
    }

    pub(crate) fn portions_ready(&self) -> impl Iterator<Item = BlockPosition> + '_ {
        self.0
            .iter()
            .filter_map(|&(at, minutes)| (minutes >= ANIMAL_MINUTES_PER_MANURE).then_some(at))
    }

    pub(crate) fn take(&mut self, at: BlockPosition, count: u16) {
        self.set(at, self.minutes(at) - count * ANIMAL_MINUTES_PER_MANURE);
    }

    pub(crate) fn remove(&mut self, at: BlockPosition) -> Option<Stack> {
        let portions = self.portions(at);
        self.set(at, 0);
        (portions != 0).then(|| Stack::new(Item::Manure, portions))
    }

    pub(crate) fn valid(&self, world: &World<DenseSection>) -> bool {
        self.0.windows(2).all(|pair| pair[0].0 < pair[1].0)
            && self.0.iter().all(|&(at, minutes)| {
                (1..=MANURE_MINUTES_CAPACITY).contains(&minutes)
                    && world.block(at).is_none_or(is_manure_tray)
            })
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub enum TanningVat {
    #[default]
    Empty,
    Water(u8),
    Extracting(u16),
    Liquor(u8),
    Soaking {
        seconds: u16,
        remaining: u8,
    },
    Ready(u8),
}

impl TanningVat {
    pub const WATER_CAPACITY: u8 = BARK_WATER;

    /// Visible liquid height and whether it contains bark extract.
    pub fn surface(self) -> Option<(f32, bool)> {
        let (height, bark) = match self {
            Self::Empty | Self::Ready(0) => return None,
            Self::Water(cups) => (5.0 + 3.0 * f32::from(cups), false),
            Self::Extracting(_) => (11.0, true),
            Self::Liquor(hides) | Self::Ready(hides) => (5.0 + 3.0 * f32::from(hides), true),
            Self::Soaking { remaining, .. } => (8.0 + 3.0 * f32::from(remaining), true),
        };
        Some((height / 16.0, bark))
    }

    pub fn hides_left(self) -> u8 {
        match self {
            Self::Liquor(remaining) | Self::Soaking { remaining, .. } | Self::Ready(remaining) => {
                remaining
            }
            _ => 0,
        }
    }

    pub fn progress(self) -> Option<(&'static str, f32)> {
        let (label, time, total) = match self {
            Self::Extracting(seconds) => ("备鞣液", seconds, EXTRACT_SECONDS),
            Self::Soaking { seconds, .. } => ("浸鞣", seconds, SOAK_SECONDS),
            _ => return None,
        };
        Some((label, f32::from(time) / f32::from(total)))
    }

    pub(crate) fn add(self, item: Item) -> Result<Self, &'static str> {
        match (self, item) {
            (Self::Empty, Item::WaterCup | Item::BoiledWaterCup) => Ok(Self::Water(1)),
            (Self::Water(cups), Item::WaterCup | Item::BoiledWaterCup) if cups < BARK_WATER => {
                Ok(Self::Water(cups + 1))
            }
            (Self::Water(BARK_WATER), Item::Bark) => Ok(Self::Extracting(0)),
            (Self::Liquor(remaining), Item::DriedHide) => Ok(Self::Soaking {
                seconds: 0,
                remaining: remaining - 1,
            }),
            (Self::Ready(_), _) => Err("先空手取出湿鞣皮"),
            (Self::Extracting(_) | Self::Soaking { .. }, _) => Err("这批物料正在处理"),
            (Self::Liquor(_), _) => Err("持晾干的皮料加入鞣液"),
            (Self::Water(BARK_WATER), _) => Err("放入一份树皮开始备鞣液"),
            (Self::Empty | Self::Water(_), _) => Err("先倒入两杯清水"),
        }
    }

    pub(crate) fn take(self) -> Option<(Self, Stack)> {
        let Self::Ready(remaining) = self else {
            return None;
        };
        let after = if remaining == 0 {
            Self::Empty
        } else {
            Self::Liquor(remaining)
        };
        Some((after, Stack::new(Item::WetTannedHide, 1)))
    }

    fn advance(&mut self) -> bool {
        *self = match *self {
            Self::Extracting(seconds) if seconds + 1 == EXTRACT_SECONDS => {
                Self::Liquor(HIDES_PER_BATCH)
            }
            Self::Extracting(seconds) => Self::Extracting(seconds + 1),
            Self::Soaking { seconds, remaining } if seconds + 1 == SOAK_SECONDS => {
                Self::Ready(remaining)
            }
            Self::Soaking { seconds, remaining } => Self::Soaking {
                seconds: seconds + 1,
                remaining,
            },
            _ => return false,
        };
        matches!(*self, Self::Liquor(_) | Self::Ready(_))
    }

    fn valid(self) -> bool {
        match self {
            Self::Empty => false,
            Self::Water(cups) => (1..=BARK_WATER).contains(&cups),
            Self::Extracting(seconds) => seconds < EXTRACT_SECONDS,
            Self::Liquor(hides) => (1..=HIDES_PER_BATCH).contains(&hides),
            Self::Soaking { seconds, remaining } => {
                seconds < SOAK_SECONDS && remaining < HIDES_PER_BATCH
            }
            Self::Ready(remaining) => remaining < HIDES_PER_BATCH,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct TanningVats(Vec<(BlockPosition, TanningVat)>);

impl TanningVats {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn index(&self, at: BlockPosition) -> Result<usize, usize> {
        self.0.binary_search_by_key(&at, |&(position, _)| position)
    }

    pub(crate) fn at(&self, at: BlockPosition) -> TanningVat {
        self.index(at)
            .ok()
            .map_or(TanningVat::Empty, |i| self.0[i].1)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (BlockPosition, TanningVat)> + '_ {
        self.0.iter().copied()
    }

    pub(crate) fn set(&mut self, at: BlockPosition, vat: TanningVat) {
        match (self.index(at), vat) {
            (Ok(i), TanningVat::Empty) => {
                self.0.remove(i);
            }
            (Ok(i), _) => self.0[i].1 = vat,
            (Err(_), TanningVat::Empty) => {}
            (Err(i), _) => self.0.insert(i, (at, vat)),
        }
    }

    pub(crate) fn remove(&mut self, at: BlockPosition) -> Option<Stack> {
        let item = match self.at(at) {
            TanningVat::Extracting(_) => Some(Item::Bark),
            TanningVat::Soaking { .. } => Some(Item::DriedHide),
            TanningVat::Ready(_) => Some(Item::WetTannedHide),
            _ => None,
        };
        self.set(at, TanningVat::Empty);
        item.map(|item| Stack::new(item, 1))
    }

    pub(crate) fn advance<'a>(
        &'a mut self,
        world: &'a World<DenseSection>,
    ) -> impl Iterator<Item = BlockPosition> + 'a {
        self.0.iter_mut().filter_map(move |(at, vat)| {
            (world.block(*at) == Some(TANNING_VAT) && vat.advance()).then_some(*at)
        })
    }

    pub(crate) fn valid(&self, world: &World<DenseSection>) -> bool {
        self.0.windows(2).all(|pair| pair[0].0 < pair[1].0)
            && self.0.iter().all(|&(at, vat)| {
                vat.valid() && world.block(at).is_none_or(|state| state == TANNING_VAT)
            })
    }
}

pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method, Part, Role::*};

    let mut wool = Entry::from_rule(
        Method::Processing,
        "给成羊剪毛",
        "livestock_goods.rs",
        vec![
            Part::one(Tool, Item::StoneKnife, 1),
            Part::one(Product, Item::Wool, 1),
        ],
    );
    wool.note = "持石刀对已驯养成羊右键。收一份羊毛，耗一点耐久。等三个游戏小时可再剪。";
    entries.push(wool);

    let mut manure = Entry::from_rule(
        Method::Processing,
        "圈舍集肥",
        "livestock_goods.rs",
        vec![
            Part::one(Station, Item::ManureTray, 1),
            Part::one(Product, Item::Manure, 1),
        ],
    );
    manure.note = "托盘放在闭合圈舍里。供足食水时，每只动物每分钟积一点，四点产一份圈肥，存满八份后暂停。空手右键收取。";
    entries.push(manure);

    let mut leather = Entry::from_rule(
        Method::Processing,
        "用树皮鞣皮",
        "livestock_goods.rs",
        vec![
            Part::one(Station, Item::TanningVat, 1),
            Part::options(
                Input,
                &[Item::WaterCup, Item::BoiledWaterCup],
                u16::from(BARK_WATER),
            ),
            Part::one(Input, Item::Bark, 1),
            Part::one(Input, Item::DriedHide, 1),
            Part::one(Product, Item::WetTannedHide, 1),
            Part::one(Returned, Item::Cup, u16::from(BARK_WATER)),
        ],
    );
    leather.ticks = Some(SOAK_SECONDS * 20);
    leather.note = "先倒两杯清水，再投树皮。45 秒后得到足够处理两张皮的鞣液。每次浸一张干皮，90 秒后空手领取湿鞣皮，再挂架晾整。每次倒水当场退回空杯。";
    entries.push(leather);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_manure_trays_discard_new_credit_and_keep_only_uncollected_minutes() {
        let at = BlockPosition([0, 1, 0]);
        let mut trays = ManureTrays::default();
        assert!(trays.credit(at, MANURE_MINUTES_CAPACITY + 2));
        assert_eq!(trays.portions(at), MANURE_CAPACITY);
        assert!(!trays.credit(at, 3));
        trays.take(at, MANURE_CAPACITY);
        assert!(trays.is_empty());
        assert!(!trays.credit(at, ANIMAL_MINUTES_PER_MANURE - 1));
        assert!(trays.credit(at, 1));
        assert_eq!(trays.portions(at), 1);
    }
}
