use serde::Serialize;

use crate::{Game, SurfaceBiome, WORLD_DAY_TICKS};

const WINDOW_TICKS: u64 = 6_000;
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
}

impl Weather {
    pub const CLEAR: Self = Self {
        kind: WeatherKind::Clear,
        cloud_cover: 0.0,
        season: None,
    };

    pub fn at(seed: u64, tick: u64) -> Self {
        let window = tick / WINDOW_TICKS;
        if window == 0 {
            return Self::CLEAR;
        }
        let previous = u8::from(overcast(seed, window - 1)) as f32;
        let target = u8::from(overcast(seed, window)) as f32;
        let progress = (tick % WINDOW_TICKS).min(TRANSITION_TICKS) as f32 / TRANSITION_TICKS as f32;
        let smooth = progress * progress * (3.0 - 2.0 * progress);
        let cloud_cover = previous + (target - previous) * smooth;
        Self {
            kind: if cloud_cover >= 0.5 {
                WeatherKind::Overcast
            } else {
                WeatherKind::Clear
            },
            cloud_cover,
            season: None,
        }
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
        weather
    }
}

fn overcast(seed: u64, window: u64) -> bool {
    if window == 0 {
        return false;
    }
    let mut sample = seed.wrapping_add(window.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    sample = (sample ^ (sample >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    sample = (sample ^ (sample >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (sample ^ (sample >> 31)).is_multiple_of(3)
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
    fn weather_fades_between_seeded_windows() {
        assert_eq!(Weather::at(1122, 0), Weather::CLEAR);
        assert_eq!(Weather::at(1122, WINDOW_TICKS - 1), Weather::CLEAR);
        assert_eq!(Weather::at(1122, WINDOW_TICKS), Weather::CLEAR);
        let midpoint = Weather::at(1122, WINDOW_TICKS + TRANSITION_TICKS / 2);
        assert_eq!(midpoint.kind, WeatherKind::Overcast);
        assert_eq!(midpoint.cloud_cover, 0.5);
        assert_eq!(
            Weather::at(1122, WINDOW_TICKS + TRANSITION_TICKS).cloud_cover,
            1.0
        );
        assert_eq!(Weather::at(1122, 2 * WINDOW_TICKS).cloud_cover, 1.0);
        assert_eq!(
            Weather::at(1122, 2 * WINDOW_TICKS + TRANSITION_TICKS),
            Weather::CLEAR
        );
        assert_eq!(
            Weather::at(1, WINDOW_TICKS + TRANSITION_TICKS),
            Weather::CLEAR
        );
        assert!((0.0..=1.0).contains(&Weather::at(u64::MAX, u64::MAX).cloud_cover));
    }

    #[test]
    fn weather_uses_the_restored_world_seed_and_tick() {
        let mut snapshot = Game::runtime_lab().snapshot();
        snapshot.tick = WINDOW_TICKS + TRANSITION_TICKS;
        let game = Game::restore(snapshot).unwrap();
        let expected = Weather::at(game.survival().unwrap().seed(), game.tick());
        assert_eq!(expected.kind, WeatherKind::Overcast);
        assert_eq!(game.weather(), expected);
        assert_eq!(Game::restore(game.snapshot()).unwrap().weather(), expected);
        assert_eq!(Game::courtyard().weather(), Weather::CLEAR);
    }
}
