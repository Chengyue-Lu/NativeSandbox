use serde::{Deserialize, Serialize};

use crate::{BlockPosition, BlockState, DenseSection, Season, WeatherKind, World, content::Item};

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
            _ => unreachable!("only wet vessels can dry"),
        }
    }
}

pub(crate) fn rain_reaches(
    world: &World<DenseSection>,
    seed: u64,
    tick: u64,
    position: BlockPosition,
) -> bool {
    use crate::terrain::geology::{Profile, surface_sample};
    let [x, y, z] = position.0;
    let surface = surface_sample(seed, Profile::Climate, x, z);
    if crate::weather::precipitation_kind(Some(surface.biome), Season::at(tick))
        != WeatherKind::Rain
    {
        return false;
    }
    let top = world
        .bounds()
        .map_or(y.saturating_add(32), |bounds| bounds.vertical_range()[1]);
    !(y.saturating_add(1)..=top).any(|above| {
        world
            .block(BlockPosition([x, above, z]))
            .is_some_and(crate::content::is_solid)
    })
}
