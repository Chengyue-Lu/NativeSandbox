use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, DenseSection, Season, SurfaceBiome, WORLD_DAY_TICKS, Weather, WeatherKind,
    World, content,
    rest::HOUR,
    terrain::geology::{Profile, surface_sample},
};

const DRY_TICKS: u16 = 600;
const COLD_EXPOSURE_TICKS: u16 = (6 * HOUR) as u16;
const DRY_COLD_THRESHOLD: i16 = -50;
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AirHumidity {
    Dry,
    Normal,
    Damp,
}

impl AirHumidity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dry => "干爽",
            Self::Normal => "普通",
            Self::Damp => "潮湿",
        }
    }
}

fn humidity(biome: SurfaceBiome, overcast: bool) -> AirHumidity {
    if overcast {
        return AirHumidity::Damp;
    }
    match biome {
        SurfaceBiome::Desert | SurfaceBiome::Scrub | SurfaceBiome::Snowfield => AirHumidity::Dry,
        SurfaceBiome::Riverside | SurfaceBiome::Woodland => AirHumidity::Damp,
        _ => AirHumidity::Normal,
    }
}

pub(crate) fn air_temperature(seed: u64, tick: u64, at: BlockPosition, sheltered: bool) -> i16 {
    air_conditions(seed, tick, at, sheltered).0
}

pub(crate) fn air_conditions(
    seed: u64,
    tick: u64,
    at: BlockPosition,
    sheltered: bool,
) -> (i16, AirHumidity) {
    let [x, y, z] = at.0;
    let biome = surface_sample(seed, Profile::Climate, x, z).biome;
    let overcast = Weather::at(seed, tick).kind == WeatherKind::Overcast;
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
    let weather = if overcast { -2 } else { 0 };
    let insulation = if sheltered { 3 } else { 0 };
    (
        (base + season - altitude + daylight + weather + insulation).clamp(-30, 39),
        humidity(biome, overcast),
    )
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
struct ColdExposure {
    #[serde(default)]
    cold_ticks: u16,
    caught_cold: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
struct WetExposure {
    drying: u16,
    #[serde(flatten)]
    risk: ColdExposure,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct Exposure {
    felt_tenths: i16,
    #[serde(default)]
    ambient: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub humidity: Option<AirHumidity>,
    wet: Option<WetExposure>,
    #[serde(default)]
    dry_risk: ColdExposure,
    pub cold: bool,
    pub warm: bool,
    #[serde(default)]
    drying_by_fire: bool,
}

impl Default for Exposure {
    fn default() -> Self {
        Self {
            felt_tenths: 180,
            ambient: None,
            humidity: None,
            wet: None,
            dry_risk: ColdExposure::default(),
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
            && self
                .ambient
                .is_none_or(|ambient| (-45..=45).contains(&ambient))
            && self.dry_risk.cold_ticks <= COLD_EXPOSURE_TICKS
            && !(self.cold && self.warm)
            && self.wet.is_none_or(|wet| {
                wet.risk.cold_ticks <= COLD_EXPOSURE_TICKS && wet.drying < DRY_TICKS
            })
    }

    pub fn wet(&self) -> bool {
        self.wet.is_some()
    }

    pub fn temperature(&self) -> f32 {
        f32::from(self.felt_tenths) / 10.0
    }

    pub fn ambient_temperature(&self) -> Option<i16> {
        self.ambient
    }

    pub fn adjust_temperature(
        &mut self,
        ambient: i16,
        camp_heat: i16,
        kiln_heat: i16,
        clothing: i16,
    ) {
        self.ambient = Some(ambient);
        let penalty = if self.wet() { 5 } else { 0 };
        let target = (ambient + camp_heat.max(kiln_heat) + clothing - penalty) * 10;
        self.drying_by_fire = camp_heat >= CAMP_DRY_HEAT;
        self.felt_tenths += (target - self.felt_tenths).clamp(-10, 10);
        self.cold = self.felt_tenths <= 40 || (self.cold && self.felt_tenths < 70);
        self.warm = self.felt_tenths >= 240 || (self.warm && self.felt_tenths > 215);
    }

    pub fn advance(&mut self, tick: u64, soaked: bool, in_water: bool) -> bool {
        if soaked {
            self.wet
                .get_or_insert_with(|| WetExposure {
                    drying: 0,
                    risk: std::mem::take(&mut self.dry_risk),
                })
                .drying = 0;
        }
        if !in_water && let Some(wet) = &mut self.wet {
            let rate = if self.drying_by_fire {
                CAMP_DRY_RATE
            } else if self.warm {
                WARM_DRY_RATE
            } else {
                u16::from(daylight(tick) || tick.is_multiple_of(3))
            };
            wet.drying += rate;
            if wet.drying >= DRY_TICKS {
                self.dry_risk = wet.risk;
                self.wet = None;
            }
        }

        if let Some(wet) = &mut self.wet {
            let rate = if self.cold {
                if self.felt_tenths <= 0 { 2 } else { 1 }
            } else {
                0
            };
            wet.risk.advance(rate)
        } else if self.felt_tenths <= DRY_COLD_THRESHOLD {
            self.dry_risk.advance(1)
        } else {
            self.dry_risk = ColdExposure::default();
            false
        }
    }
}

impl ColdExposure {
    fn advance(&mut self, rate: u16) -> bool {
        if rate == 0 {
            self.cold_ticks = 0;
        } else if !self.caught_cold {
            self.cold_ticks = (self.cold_ticks + rate).min(COLD_EXPOSURE_TICKS);
            if self.cold_ticks == COLD_EXPOSURE_TICKS {
                self.caught_cold = true;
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
        for offset in 0..COLD_EXPOSURE_TICKS {
            assert!(!exposure.advance(night + u64::from(offset), true, true));
        }
        for _ in 0..20 {
            exposure.adjust_temperature(8, 0, 0, 0);
        }
        for start in [0, night] {
            let mut mild = exposure.clone();
            for offset in 0..u64::from(COLD_EXPOSURE_TICKS - 1) {
                assert!(!mild.advance(start + offset, true, true));
            }
            let ill = start + u64::from(COLD_EXPOSURE_TICKS - 1);
            assert!(mild.advance(ill, true, true));
            assert!(!mild.advance(ill + 1, true, true));
            assert!(mild.wet());

            let mut freezing = Exposure {
                felt_tenths: -10,
                cold: true,
                ..Exposure::default()
            };
            let severe_duration = u64::from(COLD_EXPOSURE_TICKS / 2);
            for offset in 0..severe_duration - 1 {
                assert!(!freezing.advance(start + offset, true, true));
            }
            assert!(freezing.advance(start + severe_duration - 1, true, true));
        }
    }

    #[test]
    fn severe_dry_cold_counts_and_wetness_accelerates_the_same_progress() {
        let mut exposure = Exposure {
            felt_tenths: -40,
            cold: true,
            ..Exposure::default()
        };
        let duration = u64::from(COLD_EXPOSURE_TICKS);
        for tick in 0..duration {
            assert!(!exposure.advance(tick, false, false));
        }
        exposure.felt_tenths = DRY_COLD_THRESHOLD;
        for tick in duration..2 * duration - 1 {
            assert!(!exposure.advance(tick, false, false));
        }
        assert!(exposure.advance(2 * duration - 1, false, false));
        assert!(!exposure.advance(2 * duration, true, true));

        let mut exposure = Exposure {
            felt_tenths: DRY_COLD_THRESHOLD,
            cold: true,
            ..Exposure::default()
        };
        for tick in 0..duration - 2 {
            assert!(!exposure.advance(tick, false, false));
        }
        assert!(exposure.advance(duration - 2, true, true));
        assert!(!exposure.advance(duration - 1, true, true));
    }

    #[test]
    fn campfire_drying_is_four_times_the_ordinary_warm_rate_even_in_the_cold() {
        let night = WORLD_DAY_TICKS / 2;
        let mut exposure = Exposure::default();
        exposure.advance(night, true, true);
        exposure.adjust_temperature(0, CAMP_DRY_HEAT, 0, 0);
        assert!(!exposure.warm);
        for offset in 1..=100 {
            exposure.advance(night + offset, true, true);
        }
        assert!(exposure.wet());

        let dry_after = u64::from(DRY_TICKS / CAMP_DRY_RATE);
        for offset in 1..dry_after {
            exposure.advance(night + 100 + offset, false, false);
        }
        assert!(exposure.wet());
        exposure.advance(night + 100 + dry_after, false, false);
        assert!(!exposure.wet());

        let mut warm = Exposure::default();
        warm.advance(night, true, true);
        for _ in 0..35 {
            warm.adjust_temperature(10, 0, 32, 0);
        }
        assert!(warm.warm);
        let warm_dry_after = u64::from(DRY_TICKS / WARM_DRY_RATE);
        for offset in 1..warm_dry_after {
            warm.advance(night + offset, false, false);
        }
        assert!(warm.wet());
        warm.advance(night + warm_dry_after, false, false);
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
