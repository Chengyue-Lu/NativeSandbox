use engine_core::{AIR, BlockState, SectionIndex, SectionStorage};
use rc_world::{Container, Section};

pub struct RustcraftSection(Section);

impl Default for RustcraftSection {
    fn default() -> Self {
        Self(Section::empty(AIR, 0))
    }
}

impl SectionStorage for RustcraftSection {
    fn get(&self, index: SectionIndex) -> BlockState {
        self.0.blocks.get(index.offset())
    }

    fn set(&mut self, index: SectionIndex, state: BlockState) {
        self.0.set_blocks(
            &[(index.offset() as u16, state)],
            BlockState::BITS as u8,
            |value| value == AIR,
        );
    }

    fn storage_bytes(&self) -> usize {
        let buffer_bytes = match &self.0.blocks {
            Container::Single(_) => 0,
            Container::Packed { palette, data, .. } => {
                palette.as_deref().map_or(0, size_of_val) + size_of_val(data.as_ref())
            }
        };
        size_of::<Self>() + buffer_bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_overflow_preserves_full_width_state_indices() {
        let mut section = RustcraftSection::default();
        for index in SectionIndex::all().take(257) {
            section.set(index, 1 + index.offset() as u32);
        }
        let first = SectionIndex::all().next().unwrap();
        section.set(first, BlockState::MAX);
        assert_eq!(section.get(first), BlockState::MAX);
        for index in SectionIndex::all().skip(1).take(256) {
            assert_eq!(section.get(index), 1 + index.offset() as u32);
        }
        for index in SectionIndex::all().skip(257) {
            assert_eq!(section.get(index), AIR);
        }
    }
}
