use crate::{
    content::{Item, Stack},
    guide::{Entry, Method, Part, Role},
};

pub(crate) struct Screening {
    inputs: &'static [Item],
    pub ticks: u16,
    common: Stack,
    bonus: Option<(Stack, u64)>,
    label: &'static str,
    note: &'static str,
}

const LEATHER_SCREENING: &[Screening] = &[
    Screening {
        inputs: &[Item::Gravel],
        ticks: 36,
        common: Stack::new(Item::Pebble, 1),
        bonus: Some((Stack::new(Item::Flint, 1), 10)),
        label: "筛沙砾",
        note: "持沙砾对准装好筛网的架子，按住右键。每份必出小石头，燧石有 10% 概率。",
    },
    Screening {
        inputs: &[Item::Sand, Item::CoarseDirt],
        ticks: 30,
        common: Stack::new(Item::SievedSand, 1),
        bonus: None,
        label: "筛砂",
        note: "持沙子或砂土对准装好筛网的架子，按住右键。筛出的细砂用于窑体湿土坯，也用于掺配锅坯和砖坯。",
    },
    Screening {
        inputs: &[Item::Clay],
        ticks: 30,
        common: Stack::new(Item::SievedClay, 1),
        bonus: None,
        label: "筛净黏土",
        note: "从浅水底采黏土，持原黏土对准手筛按住右键。筛净黏土用于制作罐坯、锅坯和砖坯。",
    },
];

pub(crate) fn recipe(input: Item) -> Option<&'static Screening> {
    LEATHER_SCREENING
        .iter()
        .find(|rule| rule.inputs.contains(&input))
}

impl Screening {
    pub fn primary(&self) -> Item {
        self.common.item
    }

    pub fn drops(&self, roll: u64) -> [Option<Stack>; 2] {
        [
            Some(self.common),
            self.bonus
                .and_then(|(stack, one_in)| roll.is_multiple_of(one_in).then_some(stack)),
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
        let mut parts = vec![
            Part::options(Input, rule.inputs, 1),
            Part::one(Station, Item::SieveFrame, 1),
            Part::one(Tool, Item::LeatherMesh, 1),
            Part::one(Product, rule.common.item, rule.common.count),
        ];
        if let Some((stack, _)) = rule.bonus {
            parts.push(Part::one(Product, stack.item, stack.count));
        }
        let mut sieve = Entry::from_rule(Method::Processing, rule.label, "sieve.rs", parts);
        sieve.ticks = Some(rule.ticks);
        sieve.note = rule.note;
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
