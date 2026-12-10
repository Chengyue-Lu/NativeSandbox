use std::sync::OnceLock;

use crate::character_model::CharacterModel;

pub(crate) const PIXELS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/character_atlas.rgba"));
pub(crate) const LAYERS: u32 = (PIXELS.len() / 1024) as u32;

pub(crate) fn models() -> &'static [CharacterModel] {
    static MODELS: OnceLock<Vec<CharacterModel>> = OnceLock::new();
    MODELS.get_or_init(|| {
        serde_json::from_slice(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/character_models.json"
        )))
        .expect("character models validated at build time")
    })
}
