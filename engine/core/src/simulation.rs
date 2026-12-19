use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
    time::Duration,
};

use crate::{
    AIR, BlockPosition, BlockState, FiniteWater, FiniteWaterSnapshot, FluidState, SECTION_BLOCKS,
    SECTION_EDGE, SectionIndex, SectionPosition, SectionStorage, content::FluidKind,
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

struct SectionFluids {
    cells: Box<[Option<FluidState>; SECTION_BLOCKS]>,
    count: usize,
}

struct WorldSection<S> {
    terrain: S,
    fluids: Option<SectionFluids>,
    fruit_sites: BTreeSet<SectionIndex>,
}

impl<S: SectionStorage> WorldSection<S> {
    fn empty() -> Self {
        Self {
            terrain: S::default(),
            fluids: None,
            fruit_sites: BTreeSet::new(),
        }
    }

    fn generated(terrain: S, mut register: impl FnMut(SectionIndex, BlockState)) -> Self {
        let mut section = Self {
            terrain,
            fluids: None,
            fruit_sites: BTreeSet::new(),
        };
        for index in SectionIndex::all() {
            let block = section.terrain.get(index);
            if crate::farmstead::transmission::node(block) {
                register(index, block);
            }
            if FluidKind::at(block).is_some() || crate::content::is_wheel_rim(block) {
                section.set(index, block);
            } else if block == crate::content::APPLE_FRUIT_SITE {
                section.fruit_sites.insert(index);
            }
        }
        section
    }

    fn fluid(&self, index: SectionIndex) -> Option<FluidState> {
        self.fluids
            .as_ref()
            .and_then(|layer| layer.cells[index.offset()])
    }

    fn composed(&self, index: SectionIndex) -> BlockState {
        let terrain = self.terrain.get(index);
        self.fluid(index)
            .map_or(terrain, |fluid| fluid.project(terrain))
    }

    fn set(&mut self, index: SectionIndex, state: BlockState) {
        let (terrain, fluid) = FluidState::split_block(state);
        let old = self.terrain.get(index);
        if old != terrain {
            if old == crate::content::APPLE_FRUIT_SITE {
                self.fruit_sites.remove(&index);
            }
            if terrain == crate::content::APPLE_FRUIT_SITE {
                self.fruit_sites.insert(index);
            }
            self.terrain.set(index, terrain);
        }
        if fluid.is_some() && self.fluids.is_none() {
            self.fluids = Some(SectionFluids {
                cells: Box::new([None; SECTION_BLOCKS]),
                count: 0,
            });
        }
        if let Some(layer) = &mut self.fluids {
            let cell = &mut layer.cells[index.offset()];
            layer.count += usize::from(fluid.is_some());
            layer.count -= usize::from(cell.is_some());
            *cell = fluid;
            if layer.count == 0 {
                self.fluids = None;
            }
        }
    }
}

pub struct World<S> {
    bounds: Option<WorldBounds>,
    sections: BTreeMap<SectionPosition, WorldSection<S>>,
    edited: Option<BTreeSet<SectionPosition>>,
    finite_water: Option<FiniteWater>,
    pipe_revision: u64,
    pub(crate) drives: crate::farmstead::transmission::Index,
    cellars: crate::cellar::SurveyCache,
}

impl<S: SectionStorage> World<S> {
    /// Existing fixed scenes derive their extent from the sections they contain.
    pub fn new(positions: impl IntoIterator<Item = SectionPosition>) -> Self {
        let sections: BTreeMap<_, _> = positions
            .into_iter()
            .map(|position| (position, WorldSection::empty()))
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
            pipe_revision: 0,
            drives: Default::default(),
            cellars: Default::default(),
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
                    .then(|| (position, WorldSection::empty()))
            })
            .collect::<Option<_>>()?;
        Some(Self {
            bounds: Some(bounds),
            sections,
            edited: None,
            finite_water: None,
            pipe_revision: 0,
            drives: Default::default(),
            cellars: Default::default(),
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
            entry.insert(WorldSection::generated(storage, |index, block| {
                if let Some(at) = position.origin().checked_offset(index.coordinates()) {
                    self.drives.edit(at, block);
                }
            }));
            self.cellars.invalidate();
            self.pipe_revision = self.pipe_revision.wrapping_add(1);
            true
        } else {
            false
        }
    }

    pub(crate) fn remove_section(&mut self, position: SectionPosition) {
        if self.sections.remove(&position).is_some() {
            self.drives.unload(position);
            self.cellars.invalidate();
            self.pipe_revision = self.pipe_revision.wrapping_add(1);
        }
    }

    pub(crate) fn pipe_revision(&self) -> u64 {
        self.pipe_revision
    }

    pub fn cellar_survey(&self, shelf: BlockPosition) -> crate::cellar::Survey {
        self.cellars.get(self, shelf)
    }

    pub fn bounds(&self) -> Option<WorldBounds> {
        self.bounds
    }

    pub fn nearby_fruit_sites(
        &self,
        center: BlockPosition,
        radius: i32,
    ) -> impl Iterator<Item = BlockPosition> + '_ {
        let [cx, cy, cz] = center.split().0.coordinates();
        self.sections
            .iter()
            .filter(move |(section, page)| {
                let [x, y, z] = section.coordinates();
                !page.fruit_sites.is_empty()
                    && (x - cx).abs().max((y - cy).abs()).max((z - cz).abs()) <= radius
            })
            .flat_map(|(&section, page)| {
                page.fruit_sites
                    .iter()
                    .filter_map(move |&index| section.origin().checked_offset(index.coordinates()))
            })
    }

    pub fn section_positions(&self) -> impl Iterator<Item = SectionPosition> + '_ {
        self.sections.keys().copied()
    }

    pub fn section(&self, position: SectionPosition) -> Option<&S> {
        self.sections.get(&position).map(|section| &section.terrain)
    }

    pub fn section_fluids(
        &self,
        position: SectionPosition,
    ) -> Option<&[Option<FluidState>; SECTION_BLOCKS]> {
        self.sections
            .get(&position)?
            .fluids
            .as_ref()
            .map(|layer| layer.cells.as_ref())
    }

    /// Legacy cell view used by level-based simulation and existing block interactions.
    pub fn sample(&self, position: BlockPosition) -> BlockSample {
        if self.bounds.is_none_or(|bounds| !bounds.contains(position)) {
            return BlockSample::Outside;
        }
        let (section, index) = position.split();
        match self.sections.get(&section) {
            Some(storage) => BlockSample::Resident(storage.composed(index)),
            None => BlockSample::Unresident,
        }
    }

    pub fn block(&self, position: BlockPosition) -> Option<BlockState> {
        match self.sample(position) {
            BlockSample::Resident(state) => Some(state),
            BlockSample::Unresident | BlockSample::Outside => None,
        }
    }

    pub fn terrain_block(&self, position: BlockPosition) -> Option<BlockState> {
        let (section, index) = self.resident_cell(position)?;
        Some(section.terrain.get(index))
    }

    pub fn fluid_at(&self, position: BlockPosition) -> Option<FluidState> {
        let (section, index) = self.resident_cell(position)?;
        self.liquid_at(section, index, position)
    }

    /// A missing resident page makes the result unknown. Outside the world is dry.
    pub fn water_presence(&self, position: BlockPosition) -> Option<bool> {
        if self.bounds.is_none_or(|bounds| !bounds.contains(position)) {
            return Some(false);
        }
        let (section, index) = position.split();
        let section = self.sections.get(&section)?;
        if let Some(water) = &self.finite_water {
            return Some(water.units(position) >= crate::MIN_FLOWING_WATER);
        }
        Some(
            section
                .fluid(index)
                .is_some_and(|fluid| fluid.kind() == FluidKind::Water),
        )
    }

    fn resident_cell(&self, position: BlockPosition) -> Option<(&WorldSection<S>, SectionIndex)> {
        if self.bounds.is_none_or(|bounds| !bounds.contains(position)) {
            return None;
        }
        let (section, index) = position.split();
        Some((self.sections.get(&section)?, index))
    }

    fn liquid_at(
        &self,
        section: &WorldSection<S>,
        index: SectionIndex,
        position: BlockPosition,
    ) -> Option<FluidState> {
        if let Some(water) = &self.finite_water {
            water
                .liquid(position)
                .and_then(|(kind, units)| FluidState::finite(kind, units))
        } else {
            section.fluid(index)
        }
    }

    pub fn finite_water(&self) -> Option<&FiniteWater> {
        self.finite_water.as_ref()
    }

    pub(crate) fn enable_finite_fluid_profile(&mut self) {
        if let Some(water) = &mut self.finite_water {
            water.enable_profile();
        }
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

    pub(crate) fn take_living_water(&mut self, position: BlockPosition) {
        self.finite_water
            .as_mut()
            .expect("finite water dose was checked")
            .take_living_water(position);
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

    pub(crate) fn pour_finite_lava(
        &mut self,
        position: BlockPosition,
        units: u8,
        changed_sections: &mut BTreeSet<SectionPosition>,
    ) -> Result<(), &'static str> {
        if self.block(position) != Some(AIR) {
            return Err("Lava dose needs empty terrain");
        }
        self.finite_water
            .as_mut()
            .ok_or("Open a finite fluid lab")?
            .pour_lava(position, units)?;
        changed_sections.insert(position.split().0);
        Ok(())
    }

    pub(crate) fn step_finite_water(
        &mut self,
        tick: u64,
        occupied: impl Fn(BlockPosition) -> bool,
        changed_sections: &mut BTreeSet<SectionPosition>,
    ) -> crate::finite_water::FiniteStep {
        let Some(mut water) = self.finite_water.take() else {
            return crate::finite_water::FiniteStep::default();
        };
        let step = water.step(
            tick,
            |at| self.terrain_block(at) == Some(AIR),
            |at| self.bounds.is_none_or(|bounds| !bounds.contains(at)),
            occupied,
        );
        if !step.rocks.is_empty() {
            let edits: Vec<_> = step
                .rocks
                .iter()
                .map(|&position| BlockEdit {
                    position,
                    state: crate::content::COBBLESTONE,
                })
                .collect();
            changed_sections.extend(
                self.apply(&edits)
                    .expect("Cooling occupied resident liquid cells"),
            );
        }
        self.finite_water = Some(water);
        changed_sections.extend(step.changed.keys().map(|position| position.split().0));
        step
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
    ) -> Option<impl DoubleEndedIterator<Item = BlockState> + ExactSizeIterator + '_> {
        let storage = self.sections.get(&position)?;
        Some(SectionIndex::all().map(|index| storage.composed(index)))
    }

    pub fn storage_bytes(&self) -> usize {
        self.sections
            .values()
            .map(|section| section.terrain.storage_bytes())
            .sum::<usize>()
            + self.section_fluid_bytes()
    }

    pub fn section_fluid_bytes(&self) -> usize {
        self.sections
            .values()
            .filter_map(|section| section.fluids.as_ref())
            .map(|layer| std::mem::size_of_val(layer.cells.as_ref()))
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
        let mut water_topology_changed = false;
        let mut cellar_changed = false;
        for edit in edits {
            let (section, index) = edit.position.split();
            let storage = self
                .sections
                .get_mut(&section)
                .expect("section was validated");
            let before = storage.composed(index);
            if before == edit.state {
                continue;
            }
            water_topology_changed |= (before == AIR) != (edit.state == AIR);
            if self.cellars.is_cached() {
                cellar_changed |= crate::cellar::shell(before) != crate::cellar::shell(edit.state)
                    || (before == AIR) != (edit.state == AIR)
                    || crate::cellar::is_shelf(before) != crate::cellar::is_shelf(edit.state);
            }
            if crate::farmstead::irrigation::is_network_cell(before)
                || crate::farmstead::irrigation::is_network_cell(edit.state)
            {
                self.pipe_revision = self.pipe_revision.wrapping_add(1);
            }
            if crate::content::is_wheel_rim(before) || crate::content::is_wheel_rim(edit.state) {
                self.drives.water_changed();
            }
            if crate::farmstead::transmission::node(before)
                || crate::farmstead::transmission::node(edit.state)
            {
                self.drives.edit(edit.position, edit.state);
                self.pipe_revision = self.pipe_revision.wrapping_add(1);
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
        if cellar_changed {
            self.cellars.invalidate();
        }
        if water_topology_changed && let Some(water) = &mut self.finite_water {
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
    fn independent_liquids_preserve_plants_and_distinguish_unloaded_cells() {
        use crate::content::{KELP, LAVA_FLOW_MAX, SPRING};
        let local = SectionPosition::new([0, 0, 0]).unwrap();
        let bounds =
            WorldBounds::new(BlockPosition([0, 0, 0]), BlockPosition([31, 15, 15])).unwrap();
        let mut world: World<DenseSection> = World::with_bounds(bounds, [local]).unwrap();
        let pool = BlockPosition([3, 1, 2]);
        let plant = BlockPosition([4, 1, 2]);
        let lava = BlockPosition([5, 1, 2]);
        world
            .apply(&[
                BlockEdit {
                    position: pool,
                    state: SPRING,
                },
                BlockEdit {
                    position: plant,
                    state: KELP,
                },
                BlockEdit {
                    position: lava,
                    state: LAVA_FLOW_MAX,
                },
            ])
            .unwrap();
        assert_eq!(world.terrain_block(pool), Some(AIR));
        assert_eq!(world.terrain_block(plant), Some(KELP));
        assert_eq!(world.terrain_block(lava), Some(AIR));
        assert_eq!(world.block(pool), Some(SPRING));
        assert_eq!(world.block(plant), Some(KELP));
        assert_eq!(world.block(lava), Some(LAVA_FLOW_MAX));
        assert_eq!(world.water_presence(pool), Some(true));
        assert_eq!(world.water_presence(plant), Some(true));
        assert_eq!(world.water_presence(lava), Some(false));
        assert_eq!(world.water_presence(BlockPosition([16, 1, 2])), None);
        assert_eq!(world.water_presence(BlockPosition([32, 1, 2])), Some(false));
        world
            .apply(&[BlockEdit {
                position: pool,
                state: AIR,
            }])
            .unwrap();
        assert_eq!(world.water_presence(pool), Some(false));
        assert!(world.fluid_at(pool).is_none());
        assert_eq!(world.water_presence(plant), Some(true));
    }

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
