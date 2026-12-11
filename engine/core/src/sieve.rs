use crate::{
    content::{Item, Stack},
    guide::{Entry, Method, Part, Role},
};

pub(crate) struct Screening {
    pub input: Item,
    pub ticks: u16,
    common: Stack,
    rare: Stack,
    rare_every: u64,
}

const LEATHER_SCREENING: &[Screening] = &[Screening {
    input: Item::Gravel,
    ticks: 36,
    common: Stack::new(Item::Pebble, 1),
    rare: Stack::new(Item::Flint, 1),
    rare_every: 10,
}];

pub(crate) fn recipe(input: Item) -> Option<&'static Screening> {
    LEATHER_SCREENING.iter().find(|rule| rule.input == input)
}

impl Screening {
    pub fn drops(&self, roll: u64) -> [Option<Stack>; 2] {
        [
            Some(self.common),
            roll.is_multiple_of(self.rare_every).then_some(self.rare),
        ]
    }
}

pub(crate) fn guide_entries(entries: &mut Vec<Entry>) {
    use Role::*;

    let mut install = Entry::from_rule(
        Method::Processing,
        "Install the leather mesh",
        "sieve.rs",
        vec![
            Part::one(Input, Item::LeatherMesh, 1),
            Part::one(Station, Item::SieveFrame, 1),
        ],
    );
    install.note = "持皮革筛网右键空架安装。空手右键可取回筛网。";
    entries.push(install);
    for rule in LEATHER_SCREENING {
        let mut sieve = Entry::from_rule(
            Method::Processing,
            "Screen gravel",
            "sieve.rs",
            vec![
                Part::one(Input, rule.input, 1),
                Part::one(Station, Item::SieveFrame, 1),
                Part::one(Tool, Item::LeatherMesh, 1),
                Part::one(Product, rule.common.item, rule.common.count),
                Part::one(Product, rule.rare.item, rule.rare.count),
            ],
        );
        sieve.ticks = Some(rule.ticks);
        sieve.note = "持沙砾对准装好筛网的架子，按住右键。每份必出小石头，燧石有 10% 概率。";
        entries.push(sieve);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gravel_has_a_guaranteed_pebble_and_a_ten_percent_flint_roll() {
        let rule = recipe(Item::Gravel).unwrap();
        let outputs = (0..100).map(|roll| rule.drops(roll)).collect::<Vec<_>>();
        assert!(
            outputs
                .iter()
                .all(|drops| drops[0] == Some(Stack::new(Item::Pebble, 1)))
        );
        assert_eq!(
            outputs
                .iter()
                .filter(|drops| drops[1] == Some(Stack::new(Item::Flint, 1)))
                .count(),
            10
        );
        assert!(recipe(Item::Stone).is_none());
    }
}
