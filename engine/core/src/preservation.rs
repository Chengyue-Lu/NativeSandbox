use serde::{Deserialize, Serialize};

use crate::{
    AirHumidity, BlockPosition,
    content::{Item, Stack},
};

const WORK_PER_NORMAL_SECOND: u16 = 4;
const PICKLE_TICKS: u64 = 60 * 20;

const PICKLING: [(Item, Item, Item); 3] = [
    (Item::Pork, Item::FineSalt, Item::SaltedPork),
    (Item::Cabbage, Item::FineSalt, Item::PickledCabbage),
    (Item::Strawberry, Item::RawSugar, Item::SugaredStrawberries),
];

pub(crate) fn jar_accepts(item: Item) -> bool {
    matches!(
        item,
        Item::Seeds
            | Item::Wheat
            | Item::Rice
            | Item::Soybean
            | Item::Bean
            | Item::Peanut
            | Item::CoarseFlour
            | Item::FineSalt
            | Item::RawSugar
            | Item::RottenFood
    ) || crate::food_freshness::limit(item).is_some()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct PickleBatch {
    output: Item,
    ready_at: u64,
}

impl PickleBatch {
    pub(crate) fn progress(self, now: u64) -> f32 {
        1.0 - self.ready_at.saturating_sub(now).min(PICKLE_TICKS) as f32 / PICKLE_TICKS as f32
    }
}

pub(crate) fn tick_pickle(
    bin: &mut crate::OutputBin,
    book: &mut crate::food_freshness::FoodBook,
    storage: crate::food_freshness::Storage,
    now: u64,
) -> Option<Item> {
    if let Some(batch) = bin.pickle {
        if now >= batch.ready_at
            && book.deposit_whole(bin.slots_mut(), Stack::new(batch.output, 1), storage)
        {
            bin.pickle = None;
            return Some(batch.output);
        }
        return None;
    }
    for (raw, seasoning, output) in PICKLING {
        let slots = bin.slots_mut();
        let input = slots
            .iter()
            .position(|entry| entry.is_some_and(|s| s.item == raw && book.fresh_enough(s)));
        let spice = slots
            .iter()
            .position(|entry| entry.is_some_and(|s| s.item == seasoning));
        if let Some((input, spice)) = input.zip(spice) {
            Stack::take_from(&mut slots[input], 1);
            Stack::take_from(&mut slots[spice], 1);
            bin.pickle = Some(PickleBatch {
                output,
                ready_at: now.saturating_add(PICKLE_TICKS),
            });
            return None;
        }
    }
    None
}

pub(crate) fn pickling_guide(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method, Part, Role};
    let mut storing = Entry::from_rule(
        Method::Processing,
        "陶罐储粮",
        "preservation.rs",
        vec![
            Part::one(Role::Station, Item::CeramicJar, 1),
            Part::options(
                Role::Input,
                &[
                    Item::Wheat,
                    Item::Rice,
                    Item::Soybean,
                    Item::Bean,
                    Item::Peanut,
                ],
                0,
            ),
        ],
    );
    storing.note =
        "放好后右键打开九格陶罐，放入粮食、食材或腌料。陶罐内变质速度减半，挖取后保留内容物。";
    entries.push(storing);

    let mut rotting = Entry::from_rule(
        Method::Processing,
        "食物腐烂",
        "food_freshness.rs",
        vec![Part::one(Role::Product, Item::RottenFood, 1)],
    );
    rotting.note = "食物过了可食期会变质，随后按到期份数变成腐烂物，可投入堆肥箱。";
    entries.push(rotting);

    for (raw, seasoning, output) in PICKLING {
        let mut entry = Entry::from_rule(
            Method::Processing,
            "陶罐腌藏",
            "preservation.rs",
            vec![
                Part::one(Role::Station, Item::CeramicJar, 1),
                Part::one(Role::Input, raw, 1),
                Part::one(Role::Input, seasoning, 1),
                Part::one(Role::Product, output, 1),
            ],
        );
        entry.note = "把食材和腌料放进陶罐的九格，有效配方会自动计时，搬起陶罐仍继续。";
        entry.ticks = Some(PICKLE_TICKS as u16);
        entries.push(entry);
    }
}

#[derive(Clone, Copy)]
struct DryingRule {
    input: Item,
    output: Item,
    seconds: u16,
}

const DRYING_RULES: &[DryingRule] = &[
    DryingRule {
        input: Item::Ginger,
        output: Item::DriedGinger,
        seconds: 90,
    },
    DryingRule {
        input: Item::Chili,
        output: Item::DriedChili,
        seconds: 90,
    },
    DryingRule {
        input: Item::Apple,
        output: Item::DriedFruit,
        seconds: 90,
    },
    DryingRule {
        input: Item::Strawberry,
        output: Item::DriedFruit,
        seconds: 75,
    },
    DryingRule {
        input: Item::Carrot,
        output: Item::DriedVegetables,
        seconds: 75,
    },
    DryingRule {
        input: Item::Cabbage,
        output: Item::DriedVegetables,
        seconds: 90,
    },
    DryingRule {
        input: Item::GrassFiber,
        output: Item::DryGrass,
        seconds: 45,
    },
    DryingRule {
        input: Item::Leather,
        output: Item::DriedHide,
        seconds: 90,
    },
    DryingRule {
        input: Item::WetTannedHide,
        output: Item::TannedLeather,
        seconds: 120,
    },
];

pub fn display_items() -> impl Iterator<Item = Item> {
    DRYING_RULES
        .iter()
        .flat_map(|rule| [rule.input, rule.output])
}

fn rule_for(input: Item) -> Option<DryingRule> {
    DRYING_RULES
        .iter()
        .copied()
        .find(|rule| rule.input == input)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct DryingBatch {
    pub position: BlockPosition,
    input: Stack,
    work: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct DryingView {
    pub item: Stack,
    pub progress: f32,
    pub ready: bool,
}

impl DryingBatch {
    pub(crate) fn new(position: BlockPosition, input: Stack) -> Option<Self> {
        rule_for(input.item).map(|_| Self {
            position,
            input: input.single(),
            work: 0,
        })
    }

    fn required(self) -> u16 {
        rule_for(self.input.item)
            .expect("registered drying rule")
            .seconds
            * WORK_PER_NORMAL_SECOND
    }

    pub(crate) fn ready(self) -> bool {
        self.work >= self.required()
    }

    pub(crate) fn advance(&mut self, air: AirHumidity) -> bool {
        let required = self.required();
        if self.work >= required {
            return false;
        }
        let rate = match air {
            AirHumidity::Dry => 5,
            AirHumidity::Normal => WORK_PER_NORMAL_SECOND,
            AirHumidity::Damp => 3,
        };
        self.work = self.work.saturating_add(rate).min(required);
        self.work == required
    }

    pub(crate) fn input(self) -> Stack {
        self.input
    }

    pub(crate) fn output(self) -> Stack {
        if self.ready() {
            Stack::new(
                rule_for(self.input.item)
                    .expect("registered drying rule")
                    .output,
                1,
            )
            .with_food_sources([Some(self.input.item), None])
        } else {
            self.input
        }
    }

    pub(crate) fn view(self) -> DryingView {
        DryingView {
            item: self.output(),
            progress: f32::from(self.work) / f32::from(self.required()),
            ready: self.ready(),
        }
    }

    pub(crate) fn valid(self) -> bool {
        self.input.valid()
            && self.input.count == 1
            && rule_for(self.input.item)
                .is_some_and(|rule| self.work <= rule.seconds * WORK_PER_NORMAL_SECOND)
    }
}

pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method, Part, Role};
    for rule in DRYING_RULES {
        let mut entry = Entry::from_rule(
            Method::Processing,
            "挂上晾晒架",
            "preservation.rs",
            vec![
                Part::one(Role::Station, Item::DryingRack, 1),
                Part::one(Role::Input, rule.input, 1),
                Part::one(Role::Product, rule.output, 1),
            ],
        );
        entry.ticks = Some(rule.seconds * 20);
        entry.note =
            "手持材料右键晾晒架。空气干燥时晾得快，潮湿时变慢，淋雨时暂停。空手取回晾晒物。";
        entries.push(entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn humidity_changes_actual_time_without_changing_the_recipe_yield() {
        let at = BlockPosition([0; 3]);
        for (humidity, seconds) in [
            (AirHumidity::Dry, 60),
            (AirHumidity::Normal, 75),
            (AirHumidity::Damp, 100),
        ] {
            let mut batch = DryingBatch::new(at, Stack::new(Item::Carrot, 6)).unwrap();
            assert_eq!(batch.output(), Stack::new(Item::Carrot, 1));
            for _ in 1..seconds {
                assert!(!batch.advance(humidity));
            }
            assert!(batch.advance(humidity));
            assert!(!batch.advance(humidity));
            assert_eq!(batch.output(), Stack::new(Item::DriedVegetables, 1));
            assert!(batch.valid());
        }
    }
}
