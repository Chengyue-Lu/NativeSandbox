use serde::{Deserialize, Serialize};

use crate::{BlockPosition, BlockSample, DenseSection, World};

pub(crate) const MAX_AIR: u16 = 300;
const fn full_air() -> u16 {
    MAX_AIR
}
const FOOD_INTERVAL: u8 = 80;
const FAST_HEAL_INTERVAL: u8 = 10;
pub(crate) const EXHAUSTION_POINT: u32 = 10_000;
const FOOD_POINT: u32 = 4 * EXHAUSTION_POINT;
const BURN_INTERVAL: u8 = 20;
const BURN_DURATION: u8 = 80;
const UNITS_PER_BLOCK: i32 = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DamageKind {
    Fall { large: bool },
    Burn,
    Drown,
    Starve,
    ColdIllness,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(try_from = "f32", into = "f32")]
pub(crate) struct Points(u8);

impl Points {
    pub(crate) const FULL: Self = Self::whole(20);

    pub(crate) const fn whole(value: u8) -> Self {
        Self(value * 10)
    }

    fn gain(&mut self, value: Self) {
        self.0 = self.0.saturating_add(value.0).min(Self::FULL.0);
    }

    fn drain(&mut self, value: Self) -> Self {
        let remaining = value.0.saturating_sub(self.0);
        self.0 = self.0.saturating_sub(value.0);
        Self(remaining)
    }
}

impl From<Points> for f32 {
    fn from(value: Points) -> Self {
        f32::from(value.0) / 10.0
    }
}

impl TryFrom<f32> for Points {
    type Error = &'static str;

    fn try_from(value: f32) -> Result<Self, Self::Error> {
        let scaled = value * 10.0;
        if (0.0..=20.0).contains(&value) && (scaled - scaled.round()).abs() < 0.001 {
            Ok(Self(scaled.round() as u8))
        } else {
            Err("expected a vital value from 0 to 20 in tenths")
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(try_from = "f64", into = "f64")]
pub(crate) struct FoodPoints(u32);

impl FoodPoints {
    pub(crate) const FULL: Self = Self::whole(20);

    pub(crate) const fn whole(value: u8) -> Self {
        Self(value as u32 * FOOD_POINT)
    }

    pub(crate) fn ratio(self, numerator: u32, denominator: u32) -> Self {
        Self((u64::from(self.0) * u64::from(numerator) / u64::from(denominator)) as u32)
    }
    pub(crate) fn discounted_cost(self, units: u32) -> u32 {
        units - units.min(self.0) / 4
    }
    pub(crate) fn half(self) -> Self {
        Self(self.0 / 2)
    }

    fn drain(&mut self, units: u32) -> u32 {
        let remainder = units.saturating_sub(self.0);
        self.0 = self.0.saturating_sub(units);
        remainder
    }
}

impl From<FoodPoints> for f64 {
    fn from(value: FoodPoints) -> Self {
        f64::from(value.0) / f64::from(FOOD_POINT)
    }
}

impl From<FoodPoints> for f32 {
    fn from(value: FoodPoints) -> Self {
        f64::from(value) as f32
    }
}

impl TryFrom<f64> for FoodPoints {
    type Error = &'static str;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        if (0.0..=20.0).contains(&value) {
            Ok(Self((value * f64::from(FOOD_POINT)).round() as u32))
        } else {
            Err("expected a food value from 0 to 20")
        }
    }
}

pub(crate) fn feed(
    food: &mut FoodPoints,
    saturation: &mut FoodPoints,
    food_gain: u8,
    reserve: FoodPoints,
) {
    food.0 = (food.0 + u32::from(food_gain) * FOOD_POINT).min(FoodPoints::FULL.0);
    saturation.0 = (saturation.0 + reserve.0).min(food.0);
}

pub(crate) fn spend_food(food: &mut FoodPoints, saturation: &mut FoodPoints, units: u32) {
    food.drain(saturation.drain(units));
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Vitals {
    pub(crate) health: Points,
    pub(crate) spawn: Option<BlockPosition>,
    food_timer: u8,
    #[serde(
        default,
        rename = "exhaustion",
        skip_serializing_if = "Option::is_none"
    )]
    legacy_exhaustion: Option<u32>,
    fall_origin: Option<i32>,
    #[serde(default)]
    burn_left: u8,
    #[serde(default)]
    burn_wait: u8,
    #[serde(default = "full_air")]
    pub(crate) air: u16,
    #[serde(default)]
    drown_ticks: u8,
}

impl Default for Vitals {
    fn default() -> Self {
        Self {
            health: Points::FULL,
            spawn: None,
            food_timer: 0,
            legacy_exhaustion: None,
            fall_origin: None,
            burn_left: 0,
            burn_wait: 0,
            air: full_air(),
            drown_ticks: 0,
        }
    }
}

impl Vitals {
    pub(crate) fn valid(&self, world: &World<DenseSection>) -> bool {
        self.food_timer < FOOD_INTERVAL
            && self.burn_left <= BURN_DURATION
            && self.burn_wait < BURN_INTERVAL
            && self.air <= MAX_AIR
            && self.drown_ticks < 20
            && self
                .spawn
                .is_none_or(|position| world.sample(position) != BlockSample::Outside)
    }

    pub(crate) fn reset(&mut self) {
        *self = Self {
            spawn: self.spawn,
            ..Self::default()
        };
    }

    pub(crate) fn fall(&mut self, before: f32, after: f32, landed: bool) -> Option<DamageKind> {
        let units = |y: f32| (y * UNITS_PER_BLOCK as f32).round() as i32;
        if after > before {
            self.fall_origin = None;
        } else if after < before {
            self.fall_origin.get_or_insert(units(before));
        }
        if landed && let Some(origin) = self.fall_origin.take() {
            let excess =
                i64::from(origin) - i64::from(units(after)) - 3 * i64::from(UNITS_PER_BLOCK);
            if excess > 0 {
                let scale = i64::from(UNITS_PER_BLOCK);
                let damage = ((excess + scale - 1) / scale).min(20) as u8;
                return self.damage(
                    Points::whole(damage),
                    DamageKind::Fall { large: damage > 4 },
                );
            }
        }
        None
    }

    fn damage(&mut self, amount: Points, kind: DamageKind) -> Option<DamageKind> {
        let before = self.health;
        self.health.drain(amount);
        (self.health < before).then_some(kind)
    }

    pub(crate) fn cold_pulse(&mut self, resistant: bool) -> Option<DamageKind> {
        self.damage(
            Points(if resistant { 2 } else { 5 }),
            DamageKind::ColdIllness,
        )
    }

    pub(crate) fn take_legacy_exhaustion(&mut self) -> Result<u32, &'static str> {
        let units = self.legacy_exhaustion.take().unwrap_or_default();
        if units <= 40 * EXHAUSTION_POINT {
            Ok(units)
        } else {
            Err("invalid saved exhaustion")
        }
    }

    pub(crate) fn tick_food(
        &mut self,
        food: &mut FoodPoints,
        saturation: &mut FoodPoints,
        asleep: bool,
        malnourished: bool,
    ) -> Option<DamageKind> {
        self.tick_meal(food, saturation, asleep, malnourished, false)
    }

    pub(crate) fn tick_meal(
        &mut self,
        food: &mut FoodPoints,
        saturation: &mut FoodPoints,
        asleep: bool,
        malnourished: bool,
        nourishing: bool,
    ) -> Option<DamageKind> {
        let starving = *food == FoodPoints::default();
        let healing = *food >= FoodPoints::whole(18) && self.health < Points::FULL;
        if (!starving && !healing) || (starving && asleep) {
            self.food_timer = 0;
            return None;
        }
        let fast_healing =
            healing && *food == FoodPoints::FULL && *saturation > FoodPoints::default();
        let interval = if fast_healing {
            FAST_HEAL_INTERVAL
        } else {
            FOOD_INTERVAL
        };
        self.food_timer += 1;
        if self.food_timer >= interval {
            self.food_timer = 0;
            if starving {
                return self.damage(Points::whole(1), DamageKind::Starve);
            }
            let (healing, cost) = if fast_healing {
                let reserved = (*saturation).min(FoodPoints::whole(6));
                (
                    (f64::from(reserved) * 10.0 / 6.0).round() as u8,
                    reserved.0 / 4,
                )
            } else {
                (10, 6 * EXHAUSTION_POINT)
            };
            let healing = if malnourished {
                healing.div_ceil(2)
            } else {
                healing
            };
            let gain = if nourishing {
                healing + healing / 4
            } else {
                healing
            };
            self.health.gain(Points(gain));
            spend_food(food, saturation, cost);
        }
        None
    }

    pub(crate) fn tick_fire(
        &mut self,
        wet: bool,
        touching: bool,
        asleep: bool,
    ) -> Option<DamageKind> {
        if wet {
            self.burn_left = 0;
            self.burn_wait = 0;
            return None;
        }
        if touching {
            self.burn_left = BURN_DURATION;
        }
        if self.burn_left == 0 {
            self.burn_wait = 0;
            return None;
        }
        let damage = if self.burn_wait == 0 {
            self.burn_wait = BURN_INTERVAL;
            if asleep {
                None
            } else {
                self.damage(Points::whole(1), DamageKind::Burn)
            }
        } else {
            None
        };
        self.burn_left -= 1;
        self.burn_wait -= 1;
        damage
    }

    pub(crate) fn breathe(&mut self, submerged: bool, asleep: bool) -> Option<DamageKind> {
        if !submerged {
            self.air = (self.air + 4).min(MAX_AIR);
            self.drown_ticks = 0;
        } else if self.air > 0 {
            self.air -= 1;
        } else {
            self.drown_ticks += 1;
            if self.drown_ticks == 20 {
                self.drown_ticks = 0;
                if !asleep {
                    return self.damage(Points::whole(2), DamageKind::Drown);
                }
            }
        }
        None
    }

    pub(crate) fn stop_fall(&mut self) {
        self.fall_origin = None;
    }
    pub(crate) fn burning(&self) -> bool {
        self.burn_left > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn food_uses_reserve_and_immediately_debits_fractional_costs() {
        let mut food = FoodPoints::try_from(13.7).unwrap();
        let mut saturation = FoodPoints::try_from(0.6).unwrap();
        spend_food(&mut food, &mut saturation, FOOD_POINT);
        assert_eq!(f64::from(food), 13.3);
        assert_eq!(saturation, FoodPoints::default());
        spend_food(&mut food, &mut saturation, EXHAUSTION_POINT / 20);
        assert_eq!(f64::from(food), 13.2875);
        feed(&mut food, &mut saturation, 5, FoodPoints::whole(6));
        assert_eq!(f64::from(food), 18.2875);
        assert_eq!(f64::from(saturation), 6.0);
        assert!(Points::try_from(13.71).is_err());
    }

    #[test]
    fn full_food_recovery_charges_exhaustion_before_using_saturation() {
        let mut vitals = Vitals {
            health: Points::whole(18),
            ..Vitals::default()
        };
        let mut food = FoodPoints::FULL;
        let mut saturation = FoodPoints::whole(5);
        for _ in 0..FAST_HEAL_INTERVAL {
            vitals.tick_food(&mut food, &mut saturation, false, false);
        }
        assert_eq!(f32::from(vitals.health), 18.8);
        assert_eq!(f32::from(saturation), 3.75);
        assert_eq!(food, FoodPoints::FULL);
    }

    #[test]
    fn malnutrition_halves_both_natural_healing_rates() {
        for (food, saturation, interval, expected_health) in [
            (
                FoodPoints::whole(18),
                FoodPoints::default(),
                FOOD_INTERVAL,
                18.5,
            ),
            (
                FoodPoints::FULL,
                FoodPoints::whole(5),
                FAST_HEAL_INTERVAL,
                18.4,
            ),
        ] {
            let mut food = food;
            let mut saturation = saturation;
            let mut vitals = Vitals {
                health: Points::whole(18),
                ..Vitals::default()
            };
            for _ in 0..interval {
                vitals.tick_food(&mut food, &mut saturation, false, true);
            }
            assert_eq!(f32::from(vitals.health), expected_health);
        }
    }

    #[test]
    fn sleep_advances_fire_and_breath_timers_without_applying_damage() {
        let mut vitals = Vitals {
            air: 0,
            ..Vitals::default()
        };
        for _ in 0..100 {
            assert_eq!(vitals.tick_fire(false, true, true), None);
            assert_eq!(vitals.breathe(true, true), None);
        }
        assert_eq!(vitals.health, Points::FULL);
        assert!(vitals.burning());
        assert_eq!(vitals.drown_ticks, 0);
        for _ in 0..19 {
            assert_eq!(vitals.breathe(true, false), None);
        }
        assert_eq!(vitals.breathe(true, false), Some(DamageKind::Drown));
        for _ in 0..BURN_DURATION {
            vitals.tick_fire(false, false, true);
        }
        assert!(!vitals.burning());
    }

    #[test]
    fn sleep_does_not_accumulate_starvation_damage_to_apply_on_waking() {
        let mut vitals = Vitals::default();
        let mut food = FoodPoints::default();
        let mut saturation = FoodPoints::default();
        for _ in 0..FOOD_INTERVAL * 2 {
            assert_eq!(
                vitals.tick_food(&mut food, &mut saturation, true, false),
                None
            );
        }
        assert_eq!(vitals.health, Points::FULL);
        for _ in 1..FOOD_INTERVAL {
            assert_eq!(
                vitals.tick_food(&mut food, &mut saturation, false, false),
                None
            );
        }
        assert_eq!(
            vitals.tick_food(&mut food, &mut saturation, false, false),
            Some(DamageKind::Starve)
        );
    }
}
