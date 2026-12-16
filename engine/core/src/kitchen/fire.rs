//! A fire belongs to the brick base, not a dish, cook, room or attachment.
//! Only the piece that is lit is spent. Its unused ticks survive collecting,
//! changing tools and saving. Unlit fuel remains in its physical slot.
use super::{Fixture, run};
use crate::{BlockPosition, content::Item};
use serde::{Deserialize, Serialize};

pub fn kitchen_burn_ticks(item: Item) -> Option<u32> {
    crate::camp::log_or_charcoal_seconds(item).map(|s| u32::from(s) * 20)
}
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Fires(Vec<Fire>);
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Fire {
    at: BlockPosition,
    left: u32,
    primed: bool,
    water: u32,
}
impl Fires {
    pub fn left(&self, at: BlockPosition) -> u32 {
        self.0.iter().find(|f| f.at == at).map_or(0, |f| f.left)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn tick(&mut self, inputs: &super::service::tray::Inputs) {
        self.0.retain_mut(|f| {
            f.left = f.left.saturating_sub(1);
            if f.primed {
                // Actual water must stay in the input cells during preheating.
                let boiling = inputs.at(f.at).iter()
                    .filter(|v| matches!(v, super::TrayIngredient::Raw(s) if s.item == Item::BoiledWaterCup))
                    .nth(1).is_some();
                f.water = if boiling { (f.water + 1).min(60) } else { 0 };
            }
            f.left > 0
        });
    }
    pub fn remove(&mut self, at: BlockPosition) {
        self.0.retain(|f| f.at != at);
    }
    pub fn feed(&mut self, at: BlockPosition, item: Item) {
        let ticks = kitchen_burn_ticks(item).expect("only kitchen fuel can be lit");
        if let Some(f) = self.0.iter_mut().find(|f| f.at == at) {
            f.left += ticks;
        } else {
            self.0.push(Fire {
                at,
                left: ticks,
                primed: false,
                water: 0,
            });
        }
    }
    pub fn arm(&mut self, at: BlockPosition) {
        if let Some(f) = self.0.iter_mut().find(|f| f.at == at) {
            f.primed = true;
        }
    }
    pub fn preheat(&self, at: BlockPosition) -> Option<u32> {
        self.0
            .iter()
            .find(|f| f.at == at && f.primed)
            .map(|f| f.water)
    }
    pub fn use_site(&mut self, at: BlockPosition) {
        if let Some(f) = self.0.iter_mut().find(|f| f.at == at) {
            f.primed = false;
            f.water = 0;
        }
    }
    // Check the whole locked interval before reserving a challenge or auto order.
    // A pot reused for two lanes is still just one fire.
    pub fn challenge_fuel(
        &self,
        c: &super::Connection,
        at: BlockPosition,
        recipe: super::Recipe,
    ) -> Option<usize> {
        let r = run::Run::new(
            recipe,
            false,
            super::Mode::Challenge,
            at,
            c,
            0,
            false,
            false,
            None,
        )
        .ok()?;
        Some(self.cold_sites(&r).len())
    }
    pub fn cold_sites(&self, run: &run::Run) -> Vec<BlockPosition> {
        let need = run.locked_ticks();
        let mut sites = vec![];
        for (_, at, site) in run.workstations() {
            if site.hot() && !sites.contains(&at) && self.left(at) < need {
                sites.push(at);
            }
        }
        sites
    }
}
impl Fixture {
    pub fn has_firebox(self) -> bool {
        matches!(self, Self::Stew | Self::Grill | Self::Oven)
    }
}
