use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
    time::Duration,
};

use crate::{
    AIR, BlockPosition, BlockState, FiniteWater, FiniteWaterSnapshot, SECTION_EDGE, SectionIndex,
    SectionPosition, SectionStorage, content::FluidKind,
};

pub(crate) fn deserialize_tick_buckets<'de, D, T>(
    deserializer: D,
) -> Result<BTreeMap<u64, T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    use serde::{Deserialize, de::Error};

    // Save metadata uses JSON object keys, including when read through a flattened struct.
    BTreeMap::<String, T>::deserialize(deserializer)?
        .into_iter()
        .map(|(tick, work)| {
            tick.parse()
                .map(|tick| (tick, work))
                .map_err(D::Error::custom)
        })
        .collect()
}

pub const TICK_INTERVAL: Duration = Duration::from_millis(50);
pub const WORLD_DAY_TICKS: u64 = 24_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlockEdit {
    pub position: BlockPosition,
    pub state: BlockState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EditError {
    pub position: BlockPosition,
}

impl fmt::Display for EditError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "block {:?} is outside resident playable space",
            self.position.0
        )
    }
}

impl Error for EditError {}

#[derive(Debug, Eq, PartialEq)]
pub struct StepResult {
    pub step: u64,
    pub dirty_sections: BTreeSet<SectionPosition>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockSample {
    Resident(BlockState),
    Unresident,
    Outside,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorldBounds {
    min: BlockPosition,
    max: BlockPosition,
}

impl WorldBounds {
    /// The playable volume includes both endpoints.
    pub fn new(min: BlockPosition, max: BlockPosition) -> Option<Self> {
        (0..3)
            .all(|axis| min.0[axis] <= max.0[axis])
            .then_some(Self { min, max })
    }

    pub fn contains(self, position: BlockPosition) -> bool {
        (0..3).all(|axis| (self.min.0[axis]..=self.max.0[axis]).contains(&position.0[axis]))
    }

    pub fn vertical_range(self) -> [i32; 2] {
        [self.min.0[1], self.max.0[1]]
    }

    fn section(position: SectionPosition) -> Self {
        let min = position.origin();
        Self {
            min,
            max: min.checked_offset([SECTION_EDGE - 1; 3]).unwrap(),
        }
    }

    fn union(self, other: Self) -> Self {
        Self {
            min: BlockPosition(std::array::from_fn(|axis| {
                self.min.0[axis].min(other.min.0[axis])
            })),
            max: BlockPosition(std::array::from_fn(|axis| {
                self.max.0[axis].max(other.max.0[axis])
            })),
        }
    }

    fn intersects(self, other: Self) -> bool {
        (0..3).all(|axis| {
            self.min.0[axis] <= other.max.0[axis] && other.min.0[axis] <= self.max.0[axis]
        })
    }
}

pub struct World<S> {
    bounds: Option<WorldBounds>,
    sections: BTreeMap<SectionPosition, S>,
    edited: Option<BTreeSet<SectionPosition>>,
    finite_water: Option<FiniteWater>,
}

impl<S: SectionStorage> World<S> {
    /// Existing fixed scenes derive their extent from the sections they contain.
    pub fn new(positions: impl IntoIterator<Item = SectionPosition>) -> Self {
        let sections: BTreeMap<_, _> = positions
            .into_iter()
            .map(|position| (position, S::default()))
            .collect();
        Self {
            bounds: sections
                .keys()
                .copied()
                .map(WorldBounds::section)
                .reduce(WorldBounds::union),
            sections,
            edited: None,
            finite_water: None,
        }
    }

    /// Only sections intersecting the playable volume may be resident.
    pub fn with_bounds(
        bounds: WorldBounds,
        positions: impl IntoIterator<Item = SectionPosition>,
    ) -> Option<Self> {
        let bounds = WorldBounds::new(bounds.min, bounds.max)?;
        let sections = positions
            .into_iter()
            .map(|position| {
                bounds
                    .intersects(WorldBounds::section(position))
                    .then(|| (position, S::default()))
            })
            .collect::<Option<_>>()?;
        Some(Self {
            bounds: Some(bounds),
            sections,
            edited: None,
            finite_water: None,
        })
    }

    pub(crate) fn track_edits(&mut self) {
        self.edited = Some(BTreeSet::new());
    }

    pub(crate) fn take_edits(&mut self) -> BTreeSet<SectionPosition> {
        self.edited.as_mut().map(std::mem::take).unwrap_or_default()
    }

    pub(crate) fn insert_section(&mut self, position: SectionPosition, storage: S) -> bool {
        if self
            .bounds
            .is_some_and(|bounds| bounds.intersects(WorldBounds::section(position)))
            && let std::collections::btree_map::Entry::Vacant(entry) = self.sections.entry(position)
        {
            entry.insert(storage);
            true
        } else {
            false
        }
    }

    pub(crate) fn remove_section(&mut self, position: SectionPosition) {
        self.sections.remove(&position);
    }

    pub fn bounds(&self) -> Option<WorldBounds> {
        self.bounds
    }

    pub fn section_positions(&self) -> impl Iterator<Item = SectionPosition> + '_ {
        self.sections.keys().copied()
    }

    pub fn section(&self, position: SectionPosition) -> Option<&S> {
        self.sections.get(&position)
    }

    pub fn sample(&self, position: BlockPosition) -> BlockSample {
        if self.bounds.is_none_or(|bounds| !bounds.contains(position)) {
            return BlockSample::Outside;
        }
        let (section, index) = position.split();
        match self.sections.get(&section) {
            Some(storage) => BlockSample::Resident(storage.get(index)),
            None => BlockSample::Unresident,
        }
    }

    pub fn block(&self, position: BlockPosition) -> Option<BlockState> {
        match self.sample(position) {
            BlockSample::Resident(state) => Some(state),
            BlockSample::Unresident | BlockSample::Outside => None,
        }
    }

    pub fn finite_water(&self) -> Option<&FiniteWater> {
        self.finite_water.as_ref()
    }

    pub(crate) fn restore_finite_water(
        &mut self,
        snapshot: FiniteWaterSnapshot,
    ) -> Result<(), &'static str> {
        self.finite_water = Some(FiniteWater::restore(snapshot, |at| {
            self.block(at) == Some(AIR)
        })?);
        Ok(())
    }

    pub(crate) fn set_water_feed(
        &mut self,
        position: BlockPosition,
        rate: u8,
    ) -> Result<(), &'static str> {
        if self.block(position) != Some(AIR) {
            return Err("Water feed needs an empty terrain cell");
        }
        self.finite_water
            .as_mut()
            .ok_or("Open a finite water lab")?
            .set_feed(position, rate)
    }

    pub(crate) fn set_water_outlet(
        &mut self,
        position: BlockPosition,
        open: bool,
    ) -> Result<(), &'static str> {
        if self.block(position) != Some(AIR) {
            return Err("Water outlet needs an empty terrain cell");
        }
        self.finite_water
            .as_mut()
            .ok_or("Open a finite water lab")?
            .set_outlet(position, open)
    }

    pub(crate) fn step_finite_water(
        &mut self,
        changed_sections: &mut BTreeSet<SectionPosition>,
    ) -> usize {
        let Some(mut water) = self.finite_water.take() else {
            return 0;
        };
        let changed = water.step(|at| self.block(at) == Some(AIR));
        self.finite_water = Some(water);
        changed_sections.extend(changed.iter().map(|position| position.split().0));
        changed.len()
    }

    pub(crate) fn accepts_terrain_edit(&self, edit: BlockEdit) -> bool {
        self.finite_water.as_ref().is_none_or(|water| {
            FluidKind::at(edit.state).is_none()
                && (edit.state == AIR || !water.uses_cell(edit.position))
        })
    }

    pub fn section_states(
        &self,
        position: SectionPosition,
    ) -> Option<impl Iterator<Item = BlockState> + '_> {
        let storage = self.sections.get(&position)?;
        Some(SectionIndex::all().map(|index| storage.get(index)))
    }

    pub fn storage_bytes(&self) -> usize {
        self.sections
            .values()
            .map(SectionStorage::storage_bytes)
            .sum()
    }

    pub(crate) fn apply(
        &mut self,
        edits: &[BlockEdit],
    ) -> Result<BTreeSet<SectionPosition>, EditError> {
        // Validate the entire step before making any edits.
        for edit in edits {
            if !matches!(self.sample(edit.position), BlockSample::Resident(_))
                || !self.accepts_terrain_edit(*edit)
            {
                return Err(EditError {
                    position: edit.position,
                });
            }
        }

        let mut dirty = BTreeSet::new();
        for edit in edits {
            let (section, index) = edit.position.split();
            let storage = self
                .sections
                .get_mut(&section)
                .expect("section was validated");
            if storage.get(index) == edit.state {
                continue;
            }
            storage.set(index, edit.state);
            if let Some(edited) = &mut self.edited {
                edited.insert(section);
            }
            dirty.insert(section);

            for (axis, coordinate) in index.coordinates().into_iter().enumerate() {
                let direction = match coordinate {
                    0 => -1,
                    value if value == SECTION_EDGE - 1 => 1,
                    _ => continue,
                };
                if let Some(neighbor) = section.neighbor(axis, direction)
                    && self.sections.contains_key(&neighbor)
                {
                    dirty.insert(neighbor);
                }
            }
        }
        if !dirty.is_empty()
            && let Some(water) = &mut self.finite_water
        {
            water.terrain_changed();
        }
        Ok(dirty)
    }
}

pub struct Simulation<S> {
    world: World<S>,
    completed_steps: u64,
}

impl<S: SectionStorage> Simulation<S> {
    pub fn new(world: World<S>) -> Self {
        Self {
            world,
            completed_steps: 0,
        }
    }

    pub fn world(&self) -> &World<S> {
        &self.world
    }

    pub fn step(&mut self, edits: &[BlockEdit]) -> Result<StepResult, EditError> {
        let dirty_sections = self.world.apply(edits)?;
        self.completed_steps += 1;
        Ok(StepResult {
            step: self.completed_steps,
            dirty_sections,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DenseSection;

    #[test]
    fn mesh_dirty_neighbor_is_not_a_storage_edit() {
        let [left, right] = [-1, 0].map(|x| SectionPosition::new([x, 0, 0]).unwrap());
        let mut world: World<DenseSection> = World::new([left, right]);
        world.track_edits();
        let edit = BlockEdit {
            position: BlockPosition([-1, 1, 1]),
            state: 1,
        };
        assert_eq!(world.apply(&[edit]).unwrap(), BTreeSet::from([left, right]));
        assert_eq!(world.take_edits(), BTreeSet::from([left]));
        assert!(world.apply(&[edit]).unwrap().is_empty());
        assert!(world.take_edits().is_empty());
    }
}
