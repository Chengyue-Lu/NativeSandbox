pub const SECTION_EDGE: i32 = 16;
pub const SECTION_BLOCKS: usize = 4096;
pub type BlockState = u32;
pub const AIR: BlockState = 0;

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub struct BlockPosition(pub [i32; 3]);

impl BlockPosition {
    pub fn split(self) -> (SectionPosition, SectionIndex) {
        let section = SectionPosition(self.0.map(|coordinate| coordinate.div_euclid(SECTION_EDGE)));
        let [x, y, z] = self.0.map(|coordinate| coordinate.rem_euclid(SECTION_EDGE));
        (section, SectionIndex((x + 16 * z + 256 * y) as usize))
    }

    pub fn checked_offset(self, [x, y, z]: [i32; 3]) -> Option<Self> {
        Some(Self([
            self.0[0].checked_add(x)?,
            self.0[1].checked_add(y)?,
            self.0[2].checked_add(z)?,
        ]))
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct SectionPosition([i32; 3]);

impl SectionPosition {
    pub fn new(coordinates: [i32; 3]) -> Option<Self> {
        coordinates
            .iter()
            .all(|value| value.checked_mul(SECTION_EDGE).is_some())
            .then_some(Self(coordinates))
    }

    pub fn coordinates(self) -> [i32; 3] {
        self.0
    }

    pub fn origin(self) -> BlockPosition {
        BlockPosition(self.0.map(|coordinate| coordinate * SECTION_EDGE))
    }

    pub(crate) fn neighbor(self, axis: usize, direction: i32) -> Option<Self> {
        let mut coordinates = self.0;
        coordinates[axis] += direction;
        Self::new(coordinates)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct SectionIndex(usize);

impl SectionIndex {
    pub fn all() -> impl DoubleEndedIterator<Item = Self> + ExactSizeIterator {
        (0..SECTION_BLOCKS).map(Self)
    }

    pub fn offset(self) -> usize {
        self.0
    }

    pub fn coordinates(self) -> [i32; 3] {
        let index = self.0 as i32;
        [index % 16, index / 256, (index / 16) % 16]
    }
}

pub trait SectionStorage: Default {
    fn get(&self, index: SectionIndex) -> BlockState;
    fn set(&mut self, index: SectionIndex, state: BlockState);
    /// Size of the section and its owned block-state allocation, excluding allocator overhead.
    fn storage_bytes(&self) -> usize;
}

/// Blank pages share a read-only air array until the first write.
#[derive(Default)]
pub struct DenseSection(Option<Box<[BlockState; SECTION_BLOCKS]>>);

static AIR_SECTION: [BlockState; SECTION_BLOCKS] = [AIR; SECTION_BLOCKS];

impl DenseSection {
    pub fn states(&self) -> &[BlockState; SECTION_BLOCKS] {
        self.0.as_deref().unwrap_or(&AIR_SECTION)
    }

    pub(crate) fn states_mut(&mut self) -> &mut [BlockState; SECTION_BLOCKS] {
        self.0.get_or_insert_with(|| Box::new(AIR_SECTION))
    }

    pub(crate) fn is_implicit_air(&self) -> bool {
        self.0.is_none()
    }
}

impl SectionStorage for DenseSection {
    fn get(&self, index: SectionIndex) -> BlockState {
        self.states()[index.offset()]
    }

    fn set(&mut self, index: SectionIndex, state: BlockState) {
        if state != AIR || self.0.is_some() {
            self.states_mut()[index.offset()] = state;
        }
    }

    fn storage_bytes(&self) -> usize {
        size_of::<Self>()
            + self
                .0
                .as_ref()
                .map_or(0, |states| size_of_val(states.as_ref()))
    }
}
