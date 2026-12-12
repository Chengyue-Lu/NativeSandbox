use std::f32::consts::FRAC_PI_2;

use engine_core::{
    AIR, BlockPosition, Game, SurfaceBiome,
    content::{ACTUATOR, GLASS, RELAY, SIGNAL_SWITCH, SIGNAL_WIRE, STONE},
};

use super::{Result, Work, fixture, put};

pub fn fixture_for(name: &str) -> Result<Game> {
    match name {
        "natural" => Ok(Game::stone_age_world(1122)),
        "forest" => forest(),
        "glassworks" => glassworks(),
        "signals" => signals(),
        "relay" => relays(),
        _ => Err("unknown runtime benchmark fixture".into()),
    }
}

fn forest() -> Result<Game> {
    let mut game = Game::stone_age_world(1122);
    let [x, _, z] = game.player().feet.map(|coord| coord.floor() as i32);
    let mut candidates = Vec::new();
    for dx in (-384..=384_i32).step_by(16) {
        for dz in (-384..=384_i32).step_by(16) {
            candidates.push((dx * dx + dz * dz, x + dx, z + dz));
        }
    }
    candidates.sort_unstable();
    for (_, x, z) in candidates {
        let surface = game
            .terrain_preview()
            .and_then(|terrain| terrain.geology_surface(x, z));
        let Some(surface) = surface.filter(|cell| {
            !cell.wet
                && matches!(
                    cell.biome,
                    SurfaceBiome::Woodland | SurfaceBiome::ColdForest
                )
        }) else {
            continue;
        };
        let feet = [x as f32 + 0.5, surface.height as f32 + 1.0, z as f32 + 0.5];
        if game.review_pose(feet, FRAC_PI_2, -0.12).is_ok() {
            return Ok(game);
        }
    }
    Err("seed 1122 has no usable forest review position near spawn".into())
}

fn glassworks() -> Result<Game> {
    let (game, _) = fixture(60, 0, Work::Idle)?;
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [8.5, 1.0, 45.5];
    snapshot.player.pitch = 0.04;
    // Leave a straight corridor through the rows so a moving view can use
    // the same fixture as the stationary view.
    for x in 0..160 {
        for z in 42..49 {
            for y in 1..=2 {
                put(&mut snapshot, BlockPosition([x, y, z]), AIR);
            }
        }
    }
    for x in (16..144).step_by(3) {
        for z in (0..42).chain(49..90) {
            for y in 1..=7 {
                put(&mut snapshot, BlockPosition([x, y, z]), GLASS);
            }
        }
    }
    Ok(Game::restore(snapshot)?)
}

fn signals() -> Result<Game> {
    let (game, _) = fixture(60, 0, Work::Idle)?;
    let mut snapshot = game.snapshot();
    snapshot.survival = Some(engine_core::Survival::new(1122));
    snapshot.player.feet = [8.5, 1.0, 0.5];
    for x in (16..144).step_by(16) {
        for z in (2..66).step_by(2) {
            for dx in 0..=13 {
                put(&mut snapshot, BlockPosition([x + dx, 3, z]), STONE);
            }
            put(&mut snapshot, BlockPosition([x, 4, z]), SIGNAL_SWITCH);
            for dx in 1..=12 {
                put(&mut snapshot, BlockPosition([x + dx, 4, z]), SIGNAL_WIRE);
            }
            put(&mut snapshot, BlockPosition([x + 13, 4, z]), ACTUATOR);
        }
    }
    Ok(Game::restore(snapshot)?)
}

fn relays() -> Result<Game> {
    let (game, _) = fixture(60, 0, Work::Idle)?;
    let mut snapshot = game.snapshot();
    for x in (16..144).step_by(4) {
        for z in (4..68).step_by(4) {
            let position = BlockPosition([x, 1, z]);
            put(&mut snapshot, position, RELAY);
            snapshot.relays.insert(position, 0);
        }
    }
    Ok(Game::restore(snapshot)?)
}
