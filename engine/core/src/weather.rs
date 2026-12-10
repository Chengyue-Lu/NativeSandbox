use serde::Serialize;

use crate::{Game, SurfaceBiome, WORLD_DAY_TICKS};

const WINDOW_TICKS: u64 = WORLD_DAY_TICKS / 2;
const FIRST_NOON: u64 = WORLD_DAY_TICKS;
const CLEAR_WINDOWS: u64 = 3;
const THUNDER_SPACING: u64 = 600;
const TRANSITION_TICKS: u64 = 200;
const SEASON_TICKS: u64 = 8 * WORLD_DAY_TICKS;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub fn at(tick: u64) -> Self {
        [Self::Spring, Self::Summer, Self::Autumn, Self::Winter][(tick / SEASON_TICKS % 4) as usize]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Spring => "Spring",
            Self::Summer => "Summer",
            Self::Autumn => "Autumn",
            Self::Winter => "Winter",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherKind {
    Clear,
    Overcast,
    Rain,
    Snow,
}

impl WeatherKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Overcast => "Overcast",
            Self::Rain => "Rain",
            Self::Snow => "Snow",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Weather {
    pub kind: WeatherKind,
    pub cloud_cover: f32,
    pub season: Option<Season>,
    pub thunder: bool,
}

impl Weather {
    pub const CLEAR: Self = Self {
        kind: WeatherKind::Clear,
        cloud_cover: 0.0,
        season: None,
        thunder: false,
    };

    pub fn at(seed: u64, tick: u64) -> Self {
        let Some(elapsed) = tick.checked_sub(FIRST_NOON) else {
            return Self::CLEAR;
        };
        let window = elapsed / WINDOW_TICKS;
        let within = elapsed % WINDOW_TICKS;

        // Four failed proposals clear every earlier storm and its quiet period.
        // Replay from that point so saves and time jumps get the same weather.
        let mut first = window;
        let mut misses = 0;
        while first != 0 && misses < CLEAR_WINDOWS + 1 {
            first -= 1;
            if proposal(seed, first) == 0 {
                misses += 1;
            } else {
                misses = 0;
            }
        }
        let mut next_free = first;
        let (mut start, mut storm) = (first, 0);
        for candidate in first..=window {
            if candidate >= next_free {
                let duration = proposal(seed, candidate);
                if duration != 0 {
                    (start, storm) = (candidate, duration);
                    next_free = candidate + duration + CLEAR_WINDOWS;
                }
            }
        }
        if window >= start + storm {
            return Self::CLEAR;
        }
        let age = (window - start) * WINDOW_TICKS + within;
        let remaining = storm * WINDOW_TICKS - age;
        let fade = age.min(remaining).min(TRANSITION_TICKS) as f32 / TRANSITION_TICKS as f32;
        Self {
            kind: WeatherKind::Overcast,
            cloud_cover: fade * fade * (3.0 - 2.0 * fade),
            season: None,
            thunder: storm > 1,
        }
    }
}

pub(crate) fn thunder_due(seed: u64, tick: u64) -> bool {
    let group = tick / THUNDER_SPACING;
    let offset = 100 + roll(seed ^ 0x7cc3_1b7f, group) % (THUNDER_SPACING - 200);
    tick % THUNDER_SPACING == offset
}

fn proposal(seed: u64, window: u64) -> u64 {
    let value = roll(seed, window);
    if !value.is_multiple_of(4) {
        return 0;
    }
    let tick = FIRST_NOON.saturating_add(window.saturating_mul(WINDOW_TICKS));
    if value.is_multiple_of(32) && Season::at(tick) != Season::Winter {
        2
    } else {
        1
    }
}

pub(crate) fn precipitation_kind(biome: Option<SurfaceBiome>, season: Season) -> WeatherKind {
    match biome {
        Some(SurfaceBiome::Desert) => WeatherKind::Overcast,
        Some(SurfaceBiome::Snowfield | SurfaceBiome::AlpineMeadow) => WeatherKind::Snow,
        _ if season == Season::Winter => WeatherKind::Snow,
        _ => WeatherKind::Rain,
    }
}

impl Game {
    pub fn weather(&self) -> Weather {
        let Some(mode) = self.survival() else {
            return Weather::CLEAR;
        };
        let mut weather = Weather::at(mode.seed(), self.tick());
        if !mode.climate_enabled() {
            return weather;
        }
        let season = Season::at(self.tick());
        weather.season = Some(season);
        if weather.kind == WeatherKind::Overcast {
            let [x, _, z] = self.player().feet.map(|value| value.floor() as i32);
            let biome = self
                .terrain_preview()
                .and_then(|terrain| terrain.geology_surface(x, z))
                .map(|surface| surface.biome);
            weather.kind = precipitation_kind(biome, season);
        }
        weather.thunder &= weather.kind == WeatherKind::Rain;
        weather
    }
}

fn roll(seed: u64, window: u64) -> u64 {
    let mut sample = seed.wrapping_add(window.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    sample = (sample ^ (sample >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    sample = (sample ^ (sample >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    sample ^ (sample >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_world_keeps_its_season_across_restore_and_cycles_into_spring() {
        let game = Game::geology_world(1122);
        for (index, season) in [
            Season::Spring,
            Season::Summer,
            Season::Autumn,
            Season::Winter,
            Season::Spring,
        ]
        .into_iter()
        .enumerate()
        {
            let mut saved = game.snapshot();
            saved.tick = index as u64 * SEASON_TICKS;
            let restored = Game::restore(saved).unwrap();
            assert_eq!(restored.weather().season, Some(season));
        }
    }

    #[test]
    fn scheduled_weather_replays_noon_rolls_storm_lengths_and_clear_intervals() {
        for seed in 0..48 {
            assert_eq!(Weather::at(seed, FIRST_NOON - 1), Weather::CLEAR);
            let mut available = 0;
            let mut storm_end = 0;
            let mut thunder = false;
            for window in 0..128 {
                if window >= available {
                    let duration = proposal(seed, window);
                    if duration > 0 {
                        storm_end = window + duration;
                        available = storm_end + CLEAR_WINDOWS;
                        thunder = duration == 2;
                        let start = FIRST_NOON + window * WINDOW_TICKS;
                        assert_eq!(Weather::at(seed, start).cloud_cover, 0.0);
                        assert_eq!(
                            Weather::at(seed, start + TRANSITION_TICKS / 2).cloud_cover,
                            0.5
                        );
                    }
                }
                let middle = FIRST_NOON + window * WINDOW_TICKS + TRANSITION_TICKS;
                let observed = Weather::at(seed, middle);
                assert_eq!(
                    observed.kind,
                    if window < storm_end {
                        WeatherKind::Overcast
                    } else {
                        WeatherKind::Clear
                    }
                );
                assert_eq!(observed.thunder, window < storm_end && thunder);
            }
        }
        assert!((0.0..=1.0).contains(&Weather::at(u64::MAX, u64::MAX).cloud_cover));
    }

    #[test]
    fn weather_uses_the_restored_world_seed_and_tick() {
        let mut snapshot = Game::runtime_lab().snapshot();
        let seed = snapshot.survival.as_ref().unwrap().seed();
        let wet = (0..64).find(|&window| proposal(seed, window) != 0).unwrap();
        snapshot.tick = FIRST_NOON + wet * WINDOW_TICKS + TRANSITION_TICKS;
        let game = Game::restore(snapshot).unwrap();
        let expected = Weather::at(game.survival().unwrap().seed(), game.tick());
        assert_eq!(expected.kind, WeatherKind::Overcast);
        assert_eq!(
            game.weather(),
            Weather {
                thunder: false,
                ..expected
            }
        );
        assert_eq!(
            Game::restore(game.snapshot()).unwrap().weather(),
            game.weather()
        );
        assert_eq!(Game::courtyard().weather(), Weather::CLEAR);
    }
}
