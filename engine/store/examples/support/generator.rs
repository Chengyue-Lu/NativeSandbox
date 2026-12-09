use engine_core::{
    AIR, Action, BlockEdit, BlockPosition, ControlAction, Game, Motion, SECTION_BLOCKS,
    SectionPosition, Survival, TerrainEdit, block_name,
    content::{COBBLESTONE, FROSTED_GLASS, Item, LAVA_SOURCE, SPRING, STONE},
};
use serde_json::{Value, json};

use super::{Result, put};

const WATER: BlockPosition = BlockPosition([5, 1, 8]);
const GRATE: BlockPosition = BlockPosition([6, 0, 8]);
const GAP: BlockPosition = BlockPosition([7, 1, 8]);
const LAVA: BlockPosition = BlockPosition([8, 1, 8]);

fn step(game: &mut Game, count: u32) {
    for _ in 0..count {
        game.step(Motion::default(), &[]);
    }
}

fn place(game: &mut Game, position: BlockPosition, state: u32) {
    game.step(
        Motion::default(),
        &[Action::Control(ControlAction::EditTerrain(
            TerrainEdit::Set(BlockEdit { position, state }),
        ))],
    );
}

fn await_rock(game: &mut Game) -> Result<()> {
    for _ in 0..90 {
        if game.world().block(GAP) == Some(COBBLESTONE) {
            return Ok(());
        }
        step(game, 1);
    }
    Err("the viewing fixture did not form cobblestone in its marked gap".into())
}

pub fn frame(stage: &str) -> Result<(Game, Value)> {
    let mut snapshot = Game::courtyard().snapshot();
    snapshot.sections.clear();
    snapshot.sections.insert(
        SectionPosition::new([0, 0, 0]).unwrap(),
        vec![AIR; SECTION_BLOCKS],
    );
    snapshot.relays.clear();
    snapshot.survival = Some(Survival::new(1122));
    snapshot.player.feet = [7.0, 1.0, 4.25];
    snapshot.player.yaw = std::f32::consts::PI;
    snapshot.player.pitch = -0.64;
    for x in 1..=14 {
        for z in 2..=13 {
            put(&mut snapshot, BlockPosition([x, 0, z]), STONE);
        }
    }
    put(&mut snapshot, GRATE, AIR);
    for x in 4..=9 {
        for z in 7..=9 {
            if z != 8 || x == 4 || x == 9 {
                put(&mut snapshot, BlockPosition([x, 1, z]), FROSTED_GLASS);
            }
        }
    }
    let mut game = Game::restore(snapshot)?;
    place(&mut game, WATER, SPRING);
    step(&mut game, 12);
    place(&mut game, LAVA, LAVA_SOURCE);
    if stage != "before" {
        await_rock(&mut game)?;
    }
    if matches!(stage, "harvested" | "regrown") {
        let removal = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::EditTerrain(
                TerrainEdit::Harvest(GAP),
            ))],
        );
        assert_eq!(removal.drops_spawned, 1);
        assert_eq!(
            game.survival().unwrap().drops()[0].stack.item,
            Item::Cobblestone
        );
        assert_eq!(game.world().block(GAP), Some(AIR));
    }
    if stage == "regrown" {
        await_rock(&mut game)?;
    }
    assert_eq!(game.world().block(WATER), Some(SPRING));
    assert_eq!(game.world().block(LAVA), Some(LAVA_SOURCE));
    let lookup = |point| game.world().block(point).and_then(block_name);
    let summary = json!({
        "stage": stage, "tick": game.tick(), "water_at": WATER.0, "lava_at": LAVA.0, "gap_at": GAP.0,
        "water": lookup(WATER), "lava": lookup(LAVA), "gap": lookup(GAP),
    });
    let mut snapshot = game.snapshot();
    snapshot.player.feet = [7.0, 2.35, 4.25];
    Ok((Game::restore(snapshot)?, summary))
}
