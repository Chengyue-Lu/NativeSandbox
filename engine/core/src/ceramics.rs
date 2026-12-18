use serde::{Deserialize, Serialize};

use crate::{BlockPosition, BlockState, DenseSection, World, content::Item};

const FORMS: &[(Item, Item)] = &[
    (Item::WetJar, Item::DryJar),
    (Item::WetCupMold, Item::DryCupMold),
    (Item::WetBottleMold, Item::DryBottleMold),
    (Item::WetPot, Item::DryPot),
    (Item::WetDinnerPlate, Item::DryDinnerPlate),
    (Item::WetBakingTray, Item::DryBakingTray),
    (Item::WetRamekin, Item::DryRamekin),
    (Item::WetLargeGrainJar, Item::DryLargeGrainJar),
    (Item::WetBrick, Item::DryBrick),
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct DryingWare {
    pub position: BlockPosition,
    pub item: Item,
    pub elapsed: u16,
}

impl DryingWare {
    pub fn progress(self) -> f32 {
        f32::from(self.elapsed) / f32::from(self.item.dries_in().expect("a wet vessel"))
    }

    pub fn valid(self, world: &World<DenseSection>) -> bool {
        self.item
            .dries_in()
            .is_some_and(|duration| self.elapsed < duration)
            && world
                .block(self.position)
                .is_none_or(|state| self.matches(state))
    }

    pub fn matches(self, state: BlockState) -> bool {
        if self.item == Item::WetBrick {
            crate::brickwork::BrickPile::decode(state).is_some_and(|pile| pile.wet != 0)
        } else {
            self.item.block() == Some(state)
        }
    }

    pub fn advance(&mut self, exposed_to_rain: bool) -> Option<BlockState> {
        if exposed_to_rain {
            return None;
        }
        self.elapsed += 20;
        if self.elapsed < self.item.dries_in().expect("a wet vessel") {
            return None;
        }
        FORMS
            .iter()
            .find_map(|&(wet, dry)| (wet == self.item).then_some(dry))
            .and_then(Item::block)
    }
}

pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method::Processing, Part, Phase, Role::*};
    for &(wet, dry) in FORMS {
        let mut entry = Entry::from_rule(
            Processing,
            "Air-dry on the ground",
            "ceramics.rs",
            vec![Part::one(Input, wet, 1), Part::one(Product, dry, 1)],
        );
        entry.phases.push(Phase::AirDry {
            seconds: wet.dries_in().expect("a wet vessel") / 20,
        });
        entry.note = if wet == Item::WetBrick {
            "每格最多四块。右键逐块叠放，蹲下放满。各自阴干，淋雨暂停。空手右键先取干坯，挖取整摞。"
        } else {
            "放在有支撑的地面阴干，淋雨时暂停。"
        };
        entries.push(entry);
    }
}
