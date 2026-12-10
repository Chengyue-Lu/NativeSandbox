use serde::{Deserialize, Serialize};

use crate::{BlockPosition, BlockState, DenseSection, World, content::Item};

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
                .is_none_or(|state| self.item.block() == Some(state))
    }

    pub fn advance(&mut self, exposed_to_rain: bool) -> Option<BlockState> {
        if exposed_to_rain {
            return None;
        }
        self.elapsed += 20;
        if self.elapsed < self.item.dries_in().expect("a wet vessel") {
            return None;
        }
        match self.item {
            Item::WetJar => Item::DryJar.block(),
            Item::WetPot => Item::DryPot.block(),
            Item::WetBrick => Item::DryBrick.block(),
            _ => unreachable!("only wet vessels can dry"),
        }
    }
}
