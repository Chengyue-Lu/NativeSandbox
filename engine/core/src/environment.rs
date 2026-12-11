use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, DenseSection, Season, SurfaceBiome, WORLD_DAY_TICKS, Weather, WeatherKind,
    World, content,
    rest::HOUR,
    terrain::geology::{Profile, surface_sample},
};

const DRY_TICKS: u16 = 600;
const COLD_WET_TICKS: u16 = (6 * HOUR) as u16;
const WARM_DRY_RATE: u16 = 3;
const CAMP_DRY_RATE: u16 = 4 * WARM_DRY_RATE;
const CAMP_DRY_HEAT: i16 = 12;

pub(crate) fn daylight(tick: u64) -> bool {
    let time = tick % WORLD_DAY_TICKS;
    time < WORLD_DAY_TICKS / 4 || time >= WORLD_DAY_TICKS * 3 / 4
}

/// Lowest exposed height in a column, clamped to the requested lower bound.
pub fn precipitation_floor(world: &World<DenseSection>, x: i32, z: i32, min_y: i32) -> i32 {
    let Some(bounds) = world.bounds() else {
        return min_y;
    };
    let [bottom, top] = bounds.vertical_range();
    (min_y.max(bottom)..=top)
        .rev()
        .find(|&y| {
            world.block(BlockPosition([x, y, z])).is_some_and(|state| {
                content::is_solid(state) || content::FluidKind::at(state).is_some()
            })
        })
        .map_or(min_y, |y| y.saturating_add(1))
}

pub(crate) fn covered(world: &World<DenseSection>, [x, y, z]: [i32; 3]) -> bool {
    let above = y.saturating_add(1);
    precipitation_floor(world, x, z, above) > above
}

pub(crate) fn rain_reaches(
    world: &World<DenseSection>,
    seed: u64,
    tick: u64,
    at: BlockPosition,
) -> bool {
    let [x, _, z] = at.0;
    let biome = surface_sample(seed, Profile::Climate, x, z).biome;
    crate::weather::precipitation_kind(Some(biome), Season::at(tick)) == WeatherKind::Rain
        && !covered(world, at.0)
}

pub(crate) fn air_temperature(seed: u64, tick: u64, at: BlockPosition, sheltered: bool) -> i16 {
    let [x, y, z] = at.0;
    let biome = surface_sample(seed, Profile::Climate, x, z).biome;
    let base = match biome {
        SurfaceBiome::Meadow => 18,
        SurfaceBiome::Woodland => 17,
        SurfaceBiome::Scrub => 20,
        SurfaceBiome::Snowfield => -4,
        SurfaceBiome::Riverside => 16,
        SurfaceBiome::Desert => 27,
        SurfaceBiome::ColdForest => 4,
        SurfaceBiome::AlpineMeadow => 7,
        SurfaceBiome::RockPeak => 0,
    };
    let season = match Season::at(tick) {
        Season::Spring => 0,
        Season::Summer => 6,
        Season::Autumn => -2,
        Season::Winter => -7,
    };
    let altitude = (y.saturating_sub(20) / 12).clamp(0, 24) as i16;
    let daylight = if daylight(tick) { 2 } else { -5 };
    let weather = if Weather::at(seed, tick).kind == WeatherKind::Overcast {
        -2
    } else {
        0
    };
    let insulation = if sheltered { 3 } else { 0 };
    (base + season - altitude + daylight + weather + insulation).clamp(-30, 39)
}

pub(crate) fn cool_worksite(temperature: u16, ambient: i16) -> u16 {
    let rate = match ambient {
        ..=9 => 8,
        26.. => 5,
        _ => 6,
    };
    temperature.saturating_sub(rate).max(ambient.max(0) as u16)
}

pub(crate) fn radiant_heat(
    world: &World<DenseSection>,
    source: BlockPosition,
    target: BlockPosition,
    output: i16,
) -> i16 {
    if output < 1 {
        return 0;
    }
    let delta: [i32; 3] = std::array::from_fn(|i| target.0[i].saturating_sub(source.0[i]));
    if delta.iter().any(|distance| distance.unsigned_abs() > 4) {
        return 0;
    }
    let distance2: i32 = delta.iter().map(|n| n * n).sum();
    if distance2 > 16 {
        return 0;
    }
    let steps = delta.iter().map(|n| n.abs()).max().unwrap_or_default();
    if (1..steps).any(|step| {
        let cell = BlockPosition(std::array::from_fn(|axis| {
            source.0[axis] + (delta[axis] as f32 * step as f32 / steps as f32).round() as i32
        }));
        world.block(cell).is_none_or(content::is_solid)
    }) {
        return 0;
    }
    output * (17 - distance2) as i16 / 17
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
struct WetExposure {
    #[serde(default)]
    cold_ticks: u16,
    drying: u16,
    caught_cold: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Exposure {
    felt_tenths: i16,
    wet: Option<WetExposure>,
    pub cold: bool,
    pub warm: bool,
    #[serde(default)]
    drying_by_fire: bool,
}

impl Default for Exposure {
    fn default() -> Self {
        Self {
            felt_tenths: 180,
            wet: None,
            cold: false,
            warm: false,
            drying_by_fire: false,
        }
    }
}

impl Exposure {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn valid(&self) -> bool {
        (-450..=800).contains(&self.felt_tenths)
            && !(self.cold && self.warm)
            && self
                .wet
                .is_none_or(|wet| wet.cold_ticks <= COLD_WET_TICKS && wet.drying < DRY_TICKS)
    }

    pub fn wet(&self) -> bool {
        self.wet.is_some()
    }

    pub fn temperature(&self) -> f32 {
        f32::from(self.felt_tenths) / 10.0
    }

    pub fn adjust_temperature(&mut self, ambient: i16, camp_heat: i16, kiln_heat: i16) {
        let penalty = if self.wet() { 5 } else { 0 };
        let target = (ambient + camp_heat.max(kiln_heat) - penalty) * 10;
        self.drying_by_fire = camp_heat >= CAMP_DRY_HEAT;
        self.felt_tenths += (target - self.felt_tenths).clamp(-10, 10);
        self.cold = self.felt_tenths <= 40 || (self.cold && self.felt_tenths < 70);
        self.warm = self.felt_tenths >= 240 || (self.warm && self.felt_tenths > 215);
    }

    /// Returns true once per continuous spell of wetness.
    pub fn advance_wet(&mut self, tick: u64, soaked: bool, in_water: bool) -> bool {
        if soaked {
            self.wet
                .get_or_insert(WetExposure {
                    cold_ticks: 0,
                    drying: 0,
                    caught_cold: false,
                })
                .drying = 0;
        }
        let Some(wet) = &mut self.wet else {
            return false;
        };
        if !in_water {
            let rate = if self.drying_by_fire {
                CAMP_DRY_RATE
            } else if self.warm {
                WARM_DRY_RATE
            } else {
                u16::from(daylight(tick) || tick.is_multiple_of(3))
            };
            wet.drying += rate;
            if wet.drying >= DRY_TICKS {
                self.wet = None;
                return false;
            }
        }
        if !self.cold {
            wet.cold_ticks = 0;
        } else if !wet.caught_cold {
            let rate = if self.felt_tenths <= 0 { 2 } else { 1 };
            wet.cold_ticks = (wet.cold_ticks + rate).min(COLD_WET_TICKS);
            if wet.cold_ticks >= COLD_WET_TICKS {
                wet.caught_cold = true;
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn thermal_data_varies_by_season_at_the_same_location_and_hour() {
        let at = BlockPosition([0, 25, 0]);
        let summer = air_temperature(1122, 8 * WORLD_DAY_TICKS, at, false);
        let winter = air_temperature(1122, 24 * WORLD_DAY_TICKS, at, false);
        assert!(summer >= winter + 11);
    }

    use super::*;
    use crate::{BlockEdit, SectionPosition, content::STONE};

    #[test]
    fn prolonged_wet_chill_accumulates_twice_as_fast_at_freezing_temperature() {
        let night = WORLD_DAY_TICKS / 2;
        let mut exposure = Exposure::default();
        for offset in 0..COLD_WET_TICKS {
            assert!(!exposure.advance_wet(night + u64::from(offset), true, true));
        }
        for _ in 0..20 {
            exposure.adjust_temperature(8, 0, 0);
        }
        for start in [0, night] {
            let mut mild = exposure.clone();
            for offset in 0..u64::from(COLD_WET_TICKS - 1) {
                assert!(!mild.advance_wet(start + offset, true, true));
            }
            let ill = start + u64::from(COLD_WET_TICKS - 1);
            assert!(mild.advance_wet(ill, true, true));
            assert!(!mild.advance_wet(ill + 1, true, true));
            assert!(mild.wet());

            let mut freezing = Exposure {
                felt_tenths: -10,
                cold: true,
                ..Exposure::default()
            };
            let severe_duration = u64::from(COLD_WET_TICKS / 2);
            for offset in 0..severe_duration - 1 {
                assert!(!freezing.advance_wet(start + offset, true, true));
            }
            assert!(freezing.advance_wet(start + severe_duration - 1, true, true));
        }
    }

    #[test]
    fn campfire_drying_is_four_times_the_ordinary_warm_rate_even_in_the_cold() {
        let night = WORLD_DAY_TICKS / 2;
        let mut exposure = Exposure::default();
        exposure.advance_wet(night, true, true);
        exposure.adjust_temperature(0, CAMP_DRY_HEAT, 0);
        assert!(!exposure.warm);
        for offset in 1..=100 {
            exposure.advance_wet(night + offset, true, true);
        }
        assert!(exposure.wet());

        let dry_after = u64::from(DRY_TICKS / CAMP_DRY_RATE);
        for offset in 1..dry_after {
            exposure.advance_wet(night + 100 + offset, false, false);
        }
        assert!(exposure.wet());
        exposure.advance_wet(night + 100 + dry_after, false, false);
        assert!(!exposure.wet());

        let mut warm = Exposure::default();
        warm.advance_wet(night, true, true);
        for _ in 0..35 {
            warm.adjust_temperature(10, 0, 32);
        }
        assert!(warm.warm);
        let warm_dry_after = u64::from(DRY_TICKS / WARM_DRY_RATE);
        for offset in 1..warm_dry_after {
            warm.advance_wet(night + offset, false, false);
        }
        assert!(warm.wet());
        warm.advance_wet(night + warm_dry_after, false, false);
        assert!(!warm.wet());
        assert_eq!(warm_dry_after, 4 * dry_after);
    }

    #[test]
    fn roof_stops_precipitation_only_in_its_own_column() {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        world
            .apply(&[BlockEdit {
                position: BlockPosition([2, 7, 2]),
                state: STONE,
            }])
            .unwrap();
        assert_eq!(precipitation_floor(&world, 2, 2, 0), 8);
        assert!(covered(&world, [2, 3, 2]));
        assert!(!covered(&world, [3, 3, 2]));
        assert!(!covered(&world, [2, 8, 2]));
    }

    #[test]
    fn heat_weakens_with_distance_and_a_wall_blocks_it() {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let fire = BlockPosition([2, 1, 2]);
        let close = BlockPosition([3, 1, 2]);
        let farther = BlockPosition([5, 1, 2]);
        let near = radiant_heat(&world, fire, close, 36);
        let far = radiant_heat(&world, fire, farther, 36);
        assert!(near > far && far > 0);
        world
            .apply(&[BlockEdit {
                position: close,
                state: STONE,
            }])
            .unwrap();
        assert_eq!(radiant_heat(&world, fire, farther, 36), 0);
    }
}
