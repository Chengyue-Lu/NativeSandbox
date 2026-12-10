use engine_core::{BlockState, content::Item};

include!(concat!(env!("OUT_DIR"), "/visual_bindings.rs"));

pub(crate) fn world_model(state: BlockState) -> Option<&'static [u8]> {
    WORLD_MODELS
        .iter()
        .find_map(|&(block, bytes)| (block == state).then_some(bytes))
}
