//! Timed meal effects belong to the diner. Placing a dish or collecting it
//! never starts a clock. A half serving grants half the duration.
use super::{Quality, Recipe};
use crate::content::{Item, Stack};
use serde::{Deserialize, Serialize};

pub fn specialty(item: Item) -> bool {
    Recipe::for_product(item).is_some_and(|r| r.definition().perfect_ms.is_some())
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Benefit {
    Labor,
    Warmth,
    Fullness,
    Alertness,
    Recovery,
    Balance,
}
impl Benefit {
    pub const ALL: [Self; 6] = [
        Self::Labor,
        Self::Warmth,
        Self::Fullness,
        Self::Alertness,
        Self::Recovery,
        Self::Balance,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Labor => "精力充沛",
            Self::Warmth => "暖胃",
            Self::Fullness => "持久饱腹",
            Self::Alertness => "神清气爽",
            Self::Recovery => "营养充足",
            Self::Balance => "均衡膳食",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Labor => "采掘的额外饥饿消耗减少 25%",
            Self::Warmth => "个人体感提高 4°C",
            Self::Fullness => "移动时的饱和度消耗减少 25%",
            Self::Alertness => "困倦积累减慢 25%",
            Self::Recovery => "提高自然恢复量",
            Self::Balance => "四维营养流失减慢 25%",
        }
    }
    pub fn of(item: Item) -> Option<Self> {
        use Recipe::*;
        Some(match Recipe::for_product(item)? {
            SweetSourRibs | RedBraisedPork | CuminLamb | SteamedFish | SweetSourFish | Burger
            | ShepherdsPie => Self::Labor,
            YellowBraisedChicken | TomatoBeefBrisket | PickledCabbageFish | TofuSoup
            | CenturyEggPorkCongee | LanzhouBeefNoodles => Self::Warmth,
            EightTreasureCongee | ClaypotRice | ScallionPancake | SoupDumplings | PanFriedBuns
            | ZhajiangNoodles | OilSplashedNoodles => Self::Fullness,
            FruitCake | ApplePie | CaramelPudding => Self::Alertness,
            Cheesecake | CenturyEggTofu | HomestyleTofu => Self::Recovery,
            Pizza | BeefCurryRice | HainanChickenRice | SushiPlatter | DanDanNoodles => {
                Self::Balance
            }
            _ => return None,
        })
    }
    pub fn duration(stack: Stack) -> u32 {
        let seconds = match stack.kitchen_quality().unwrap_or(Quality::Ordinary) {
            Quality::Ordinary => 180,
            Quality::Good => 270,
            Quality::Perfect => 360,
        };
        seconds * 20 / if stack.half_serving() { 2 } else { 1 }
    }
    pub fn serving_duration(stack: Stack, first_half: bool, feast: bool) -> u32 {
        let duration = Self::duration(stack) / if first_half { 2 } else { 1 };
        if feast { duration * 5 / 4 } else { duration }
    }
}
#[derive(Default, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Effects {
    left: [u32; 6],
    // Give the balanced diet a fractional credit for each active tick,
    // rather than depending on the exact instant of a periodic deduction.
    pub(crate) saved_metabolism: u64,
}
impl Effects {
    pub(crate) fn tick(&mut self) {
        for t in &mut self.left {
            *t = t.saturating_sub(1);
        }
    }
    pub(crate) fn active(&self, kind: Benefit) -> bool {
        self.left[kind as usize] > 0
    }
    pub(crate) fn seconds(&self, kind: Benefit) -> u32 {
        self.left[kind as usize].div_ceil(20)
    }
    pub(crate) fn consume(&mut self, stack: Stack, first_half: bool, feast: bool) {
        let Some(effect) = Benefit::of(stack.item) else {
            return;
        };
        let duration = Benefit::serving_duration(stack, first_half, feast);
        let left = &mut self.left[effect as usize];
        // Refresh a whole meal, or add a share, capped at one full meal of
        // its quality. A weaker serving must never shorten an existing effect.
        let next = if first_half || stack.half_serving() {
            left.saturating_add(duration).min(duration * 2)
        } else {
            duration
        };
        *left = (*left).max(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nutrition::Nutrition;
    #[test]
    fn quality_changes_saturation_and_duration_only() {
        let mut effects = Effects::default();
        for r in Recipe::ALL {
            let def = r.definition();
            assert_eq!(
                Benefit::of(def.product).is_some(),
                def.perfect_ms.is_some(),
                "{r:?}"
            );
        }
        let dish = Stack::new(Item::Burger, 1);
        assert!(!dish.remainder().can_merge(dish));
        assert!(!dish.remainder().can_merge(dish.remainder()));
        let base = dish.meal().unwrap();
        for (q, ratio, seconds) in [
            (Quality::Ordinary, 1., 180),
            (Quality::Good, 1.15, 270),
            (Quality::Perfect, 1.3, 360),
        ] {
            let s = dish.with_kitchen_quality(q);
            let meal = s.meal().unwrap();
            let a = meal.portion(true);
            let b = s.remainder().meal().unwrap();
            let reserve = |m| Nutrition::default().preview(m).saturation();
            assert!((reserve(meal) - reserve(base) * ratio).abs() < 0.001);
            assert_eq!(meal.food, base.food);
            assert_eq!(base.nutrients, meal.nutrients);
            assert_eq!(a.food + b.food, meal.food);
            assert_eq!(a.water + b.water, meal.water);
            for i in 0..4 {
                assert_eq!(a.nutrients[i] + b.nutrients[i], meal.nutrients[i]);
            }
            assert!((reserve(a) + reserve(b) - reserve(meal)).abs() < 0.001);
            effects.consume(s, false, false);
            effects.consume(s, false, false);
            assert_eq!(effects.seconds(Benefit::Labor), seconds);
        }
        let good = dish.with_kitchen_quality(Quality::Good);
        let mut shared = Effects::default();
        shared.consume(good, true, false);
        assert_eq!(shared.seconds(Benefit::Labor), 135);
        shared.consume(good.remainder(), false, false);
        assert_eq!(shared.seconds(Benefit::Labor), 270);
        shared.consume(good, false, true);
        assert_eq!(shared.seconds(Benefit::Labor), 338);
        assert_eq!(
            Stack::new(Item::BoiledEgg, 1)
                .with_kitchen_quality(Quality::Perfect)
                .meal()
                .unwrap()
                .reserve_scale,
            200
        );
    }
}
