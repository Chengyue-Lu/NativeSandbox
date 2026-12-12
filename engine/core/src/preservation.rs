use serde::{Deserialize, Serialize};

use crate::{
    AirHumidity, BlockPosition,
    content::{Item, Stack},
};

const WORK_PER_NORMAL_SECOND: u16 = 4;

#[derive(Clone, Copy)]
struct DryingRule {
    input: Item,
    output: Item,
    seconds: u16,
}

const DRYING_RULES: &[DryingRule] = &[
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
            "挂架晾晒",
            "preservation.rs",
            vec![
                Part::one(Role::Station, Item::DryingRack, 1),
                Part::one(Role::Input, rule.input, 1),
                Part::one(Role::Product, rule.output, 1),
            ],
        );
        entry.ticks = Some(rule.seconds * 20);
        entry.note =
            "持料对晾架右键。空气干爽会加快晾晒，潮湿会减慢，直接淋雨时暂停。空手取回架上的物品。";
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
