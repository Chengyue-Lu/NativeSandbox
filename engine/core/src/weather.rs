use serde::Serialize;

use crate::Game;

const WINDOW_TICKS: u64 = 6_000;
const TRANSITION_TICKS: u64 = 200;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherKind {
    Clear,
    Overcast,
}

impl WeatherKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Overcast => "Overcast",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Weather {
    pub kind: WeatherKind,
    pub cloud_cover: f32,
}

impl Weather {
    pub const CLEAR: Self = Self {
        kind: WeatherKind::Clear,
        cloud_cover: 0.0,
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
        }
    }
}

impl Game {
    pub fn weather(&self) -> Weather {
        self.survival()
            .map_or(Weather::CLEAR, |mode| Weather::at(mode.seed(), self.tick()))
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
