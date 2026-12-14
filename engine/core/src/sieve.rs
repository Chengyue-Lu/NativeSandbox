use crate::{
    content::{Item, Stack},
    guide::{Entry, Method, Part, Role},
};

pub(crate) const CLEAN_WHEAT: Stack = Stack::new(Item::Wheat, 1);
pub(crate) const WHEAT_CHAFF: Stack = Stack::new(Item::WheatChaff, 1);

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
        inputs: &[Item::SaltySand],
        ticks: 30,
        common: Stack::new(Item::CoarseSalt, 1),
        bonus: None,
        label: "筛含盐沙",
        note: "用装网的手筛从含盐沙中筛出粗盐。",
    },
    Screening {
        inputs: &[Item::ChaffedWheat],
        ticks: 30,
        common: CLEAN_WHEAT,
        bonus: Some((WHEAT_CHAFF, 1)),
        label: "手筛麦粮",
        note: "持带糠麦粮对准装网手筛架，按住右键。每份筛出一份净麦粒和一份麦秕壳。",
    },
    Screening {
        inputs: &[Item::Gravel],
        ticks: 36,
        common: Stack::new(Item::Pebble, 4),
        bonus: Some((Stack::new(Item::Flint, 1), 10)),
        label: "筛沙砾",
        note: "持沙砾对准装好筛网的手筛架，按住右键。每份固定出四个小石头，有 10% 的机会出燧石。",
    },
    Screening {
        inputs: &[Item::Sand, Item::CoarseDirt],
        ticks: 30,
        common: Stack::new(Item::SievedSand, 1),
        bonus: None,
        label: "筛砂",
        note: "持沙子或砂土对准装好筛网的手筛架，按住右键。筛过的砂可用来做土坯、锅坯和砖坯。",
    },
    Screening {
        inputs: &[Item::Clay],
        ticks: 30,
        common: Stack::new(Item::SievedClay, 1),
        bonus: None,
        label: "筛净黏土",
        note: "持黏土对准装好筛网的手筛架，按住右键。筛净黏土可用来做罐坯、锅坯和砖坯。",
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
    install.note = "持皮革筛网右键空的手筛架。空手右键取回筛网。";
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
    fn gravel_has_four_guaranteed_pebbles_and_a_ten_percent_flint_roll() {
        let rule = recipe(Item::Gravel).unwrap();
        let outputs = (0..100).map(|roll| rule.drops(roll)).collect::<Vec<_>>();
        assert!(
            outputs
                .iter()
                .all(|drops| drops[0] == Some(Stack::new(Item::Pebble, 4)))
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
