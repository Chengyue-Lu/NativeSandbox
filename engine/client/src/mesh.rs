use std::{
    collections::{BTreeMap, BTreeSet, BinaryHeap},
    ops::RangeInclusive,
    sync::{
        Arc, Mutex, OnceLock,
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

use block_mesh::{
    RIGHT_HANDED_Y_UP_CONFIG, UnitQuadBuffer, UnorientedQuad, UnorientedUnitQuad, Voxel,
    VoxelVisibility, ndshape::ConstShape, visible_block_faces,
};
use bytemuck::{Pod, Zeroable};
#[cfg(test)]
use engine_core::content::LEAVES;

use engine_core::Player;

use engine_core::{
    AIR, Animal, AnimalKind, BlockPosition, BlockState, CropKind, DenseSection, FireShape,
    GroundDrop, Projectile, RayHit, SECTION_EDGE, SectionPosition, Survival, TerrainPreview,
    TroughContents, WATER_CAPACITY, World, WorldBounds,
    content::{
        self, BUSH, CROP, FARMLAND, FERN, FIRE, FROSTED_GLASS, FluidKind, GLASS, GLASS_PANE,
        HOPPER, ICE, RIPE_CROP, RIVER_GRASS, SEA_PICKLE, SEAGRASS, SNOW, STONE, STONE_BOUND_CHEST,
        TINTED_GLASS, TORCH, WILD_GRASS, WOOD_SLAB, YOUNG_CROP,
    },
    crop_stage_for_block,
    lighting::{self, LightCell, LightLevel, SKY_COLUMN_COUNT, SkyColumn},
};

use crate::{
    light::{Cell, EDGE, Halo, PADDING},
    materials::{MELON_VINE, crop_layer, flow_layer, stack_sprite, surface_layer},
    profile::elapsed_us,
    view::Interest,
};

const CACHE_GRACE: Duration = Duration::from_millis(250);
const PAGE_FLOOR: usize = SECTION_EDGE as usize * SECTION_EDGE as usize;

fn riverbed_page(
    preview: TerrainPreview<'_>,
    position: SectionPosition,
    water_at_floor: impl FnOnce() -> bool,
) -> Option<SectionPosition> {
    let [x, y, z] = position.coordinates();
    if y != *preview.surface_sections().start() || !water_at_floor() {
        return None;
    }
    SectionPosition::new([x, y - 1, z]).filter(|&section| preview.contains(section))
}

impl Voxel for Cell {
    fn get_visibility(&self) -> VoxelVisibility {
        match self.0 {
            None
            | Some(
                AIR
                | STONE_BOUND_CHEST
                | content::WOODEN_BOX
                | content::GRAIN_CABINET..=content::GRAIN_CABINET_WEST
                | content::CELLAR_SHELF..=content::CELLAR_SHELF_WEST
                | content::ADVANCED_WORKBENCH..=content::ADVANCED_WORKBENCH_WEST
                | content::ROOT_WATER_OUTLET..=content::ROOT_WATER_OUTLET_Z
                | content::SHORT_AXLE_Y..=content::DRIVE_LAST
                | content::WOODEN_WATERWHEEL..=content::WOOD_TIMBER_MACHINE_PART_WEST
                | content::WIDE_WATER_PIPE..=content::WOODEN_DAM_GATE_WEST
                | content::DAM_OUTLET..=content::WOODEN_WATER_MERGER_WEST
                | content::FIELD_HEATER..=content::FIELD_HEATER_LAST
                | content::COMPOST_BIN..=content::FERTILIZER_VAT_LAST
                | content::WATER_THRESHER..=content::WATER_THRESHER_Z
                | content::SEED_WINNOWER..=content::SEED_WINNOWER_Z
                | content::LARGE_KILN_CORE..=content::LARGE_KILN_CORE_LAST
                | content::WOODEN_BELLOWS..=content::WOODEN_BELLOWS_WEST
                | content::BRICK_OVEN..=content::BRICK_OVEN_LAST
                | content::BRICK_MOLD..=content::BRICK_DRYER_CORE_LAST
                | content::CLAY_OIL_LAMP..=content::CLAY_OIL_LAMP_LAST
                | content::BREEDING_TABLE..=content::BREEDING_TABLE_PART_WEST
                | content::WOODEN_LOOM..=content::WOODEN_PRESS_FILTERED_WEST
                | FIRE
                | WILD_GRASS
                | FERN
                | BUSH
                | SEAGRASS
                | SEA_PICKLE
                | TORCH
                | GLASS_PANE
                | HOPPER
                | CROP
                | YOUNG_CROP
                | RIPE_CROP
                | content::FARM_TABLE
                | content::STONE_MORTAR
                | content::DRYING_RACK
                | content::TANNING_VAT
                | content::SIEVE_FRAME
                | content::SIEVE,
            ) => VoxelVisibility::Empty,
            Some(state)
                if content::is_flower(state)
                    || content::is_sapling(state)
                    || content::is_clay_blank(state)
                    || content::is_large_grain_jar(state)
                    || content::is_cutting_board(state)
                    || content::carcass_item(state).is_some()
                    || content::is_butcher_rack(state)
                    || content::livestock_fixture(state).is_some()
                    || content::is_chicken_nest(state)
                    || engine_core::shelter::is_part(state)
                    || content::placed_cup_item(state).is_some()
                    || engine_core::fence::is_fence(state)
                    || content::straw_bed(state).is_some()
                    || content::is_campfire(state)
                    || engine_core::kitchen::is_kitchen(state)
                    || engine_core::kitchen::Fixture::decode(state).is_some()
                    || charcoal_geometry_present(state)
                    || state == content::CERAMIC_JAR
                    || crop_stage_for_block(state).is_some() =>
            {
                VoxelVisibility::Empty
            }
            Some(state)
                if content::is_plant(state)
                    || content::is_leaves(state)
                    || FluidKind::at(state).is_some()
                    || content::is_farmland(state)
                    || matches!(
                        state,
                        FROSTED_GLASS | GLASS | TINTED_GLASS | ICE | WOOD_SLAB | SNOW
                    ) =>
            {
                VoxelVisibility::Translucent
            }
            Some(_) => VoxelVisibility::Opaque,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub light: f32,
    pub uv: [f32; 2],
    pub layer: u32,
    pub light_levels: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Version {
    section: u64,
    resources: u64,
}

struct Job {
    section: SectionPosition,
    version: Version,
    cells: Vec<Cell>,
    finite_water: Option<Vec<u8>>,
    sky: Vec<SkyColumn>,
    world_bounds: Option<WorldBounds>,
    queued: Option<Instant>,
    benchmark: bool,
    lit_furnaces: BTreeSet<BlockPosition>,
    hopper_outlets: BTreeMap<BlockPosition, [i32; 3]>,
    crop_stages: BTreeMap<BlockPosition, u8>,
    camp_rack: BTreeMap<BlockPosition, engine_core::CampRackDisplay>,
    cooking_pots: BTreeMap<BlockPosition, engine_core::CampPotDisplay>,
    formed_parts: BTreeMap<[u32; 3], engine_core::FormedPart>,
    drying_contents: BTreeMap<BlockPosition, content::Item>,
    kitchen_surface_items: BTreeMap<BlockPosition, content::Stack>,
    kitchen_miniatures: BTreeMap<BlockPosition, engine_core::kitchen::ExhibitSlots>,
    spice_shelves: BTreeMap<BlockPosition, [Option<(content::Item, bool)>; 10]>,
    trough_contents: BTreeMap<BlockPosition, TroughContents>,
    mounted_items: Arc<MountedItemMeshes>,
}

enum ModelLighting {
    Bed,
    Workshop,
    Recessed { front: [i32; 3], emission: u8 },
}

struct LitModel {
    vertices: std::ops::Range<usize>,
    cell: [u32; 3],
    lighting: ModelLighting,
}

use crate::{
    terrain_queue::{self, PreviewColumn, PreviewQueue},
    worldgen_bench::{MeshWork, Timer},
};

struct Mesh {
    section: SectionPosition,
    version: Version,
    vertices: Vec<Vertex>,
    light: Vec<LightLevel>,
    timing: Option<MeshTiming>,
    benchmark: MeshWork,
}

struct Entry {
    view: Interest,
    near: Interest,
    playable: bool,
    columns: BTreeSet<[i32; 2]>,
    near_columns: usize,
    targets: BTreeSet<SectionPosition>,
    remaining: BTreeSet<SectionPosition>,
    near_total: usize,
    near_remaining: usize,
}

impl Entry {
    fn add(&mut self, section: SectionPosition, cached: &BTreeSet<SectionPosition>) {
        if !self.targets.insert(section) {
            return;
        }
        let near = self.near.includes(section);
        self.near_total += usize::from(near);
        if !cached.contains(&section) {
            self.remaining.insert(section);
            self.near_remaining += usize::from(near);
        }
    }

    fn mesh_ready(&mut self, section: SectionPosition) {
        if self.remaining.remove(&section) && self.near.includes(section) {
            self.near_remaining -= 1;
        }
    }

    fn terrain_ready(&mut self, column: &PreviewColumn, cached: &BTreeSet<SectionPosition>) {
        if self.columns.remove(&column.position) {
            self.near_columns -= usize::from(terrain_queue::includes(self.near, column.position));
            let [x, z] = column.position;
            for y in column.surface.clone() {
                self.add(SectionPosition::new([x, y, z]).unwrap(), cached);
            }
        }
    }
}

struct MeshTiming {
    queued: Instant,
    started: Instant,
    finished: Instant,
}

pub struct MeshWorker {
    jobs: SyncSender<Job>,
    completed: Receiver<Mesh>,
    pending: BTreeSet<SectionPosition>,
    versions: BTreeMap<SectionPosition, Version>,
    section_version: u64,
    resource_version: u64,
    outstanding: usize,
    lit_furnaces: BTreeSet<BlockPosition>,
    formed_parts: BTreeMap<BlockPosition, engine_core::FormedPart>,
    interest: Option<Interest>,
    focus: Option<(i32, [f32; 2])>,
    entry: Option<Entry>,
    worker_count: usize,
    cached: BTreeSet<SectionPosition>,
    outside_since: BTreeMap<SectionPosition, Instant>,
    measure_timing: bool,
    benchmark: bool,
    preview_key: Option<(Interest, u64, bool)>,
    preview_targets: BTreeSet<SectionPosition>,
    preview_pages: BTreeMap<SectionPosition, DenseSection>,
    preview_columns: BTreeMap<[i32; 2], RangeInclusive<i32>>,
    preview_queue: Option<PreviewQueue>,
    warm: Option<Interest>,
    sky_columns: BTreeMap<[i32; 2], [SkyColumn; SKY_COLUMN_COUNT]>,
    dirty_sky_columns: BTreeSet<[i32; 2]>,
}

#[derive(Default)]
pub struct PollStats {
    pub stale: usize,
    pub queued: usize,
    pub max_result_age_us: u64,
    pub(crate) benchmark: MeshWork,
    pub poll_us: u64,
    pub sky_columns_us: u64,
    pub capture_us: u64,
    pub completed: usize,
    pub queue_work_us: u64,
    pub build_work_us: u64,
    pub light_work_us: u64,
    pub result_wait_us: u64,
}

impl MeshWorker {
    pub fn new(sections: impl IntoIterator<Item = SectionPosition>) -> std::io::Result<Self> {
        let pending: BTreeSet<_> = sections.into_iter().collect();
        let versions = pending
            .iter()
            .map(|&pos| {
                (
                    pos,
                    Version {
                        section: 0,
                        resources: 0,
                    },
                )
            })
            .collect();
        let worker_count = thread::available_parallelism().map_or(1, |count| count.get().min(4));
        let (jobs, waiting) = mpsc::sync_channel::<Job>(worker_count * 3);
        let waiting = Arc::new(Mutex::new(waiting));
        let (finished, completed) = mpsc::channel();
        for index in 0..worker_count {
            let waiting = Arc::clone(&waiting);
            let finished = finished.clone();
            thread::Builder::new()
                .name(format!("section-mesh-{index}"))
                .spawn(move || {
                    loop {
                        let job = waiting.lock().expect("mesh receiver").recv();
                        let Ok(job) = job else { break };
                        let started = job.queued.map(|_| Instant::now());
                        let mut benchmark = MeshWork::default();
                        let (vertices, light) = build_measured(&job, &mut benchmark);
                        let timing = job.queued.zip(started).map(|(queued, started)| MeshTiming {
                            queued,
                            started,
                            finished: Instant::now(),
                        });
                        let mesh = Mesh {
                            section: job.section,
                            version: job.version,
                            vertices,
                            light,
                            timing,
                            benchmark,
                        };
                        if finished.send(mesh).is_err() {
                            break;
                        }
                    }
                })?;
        }
        Ok(Self {
            jobs,
            completed,
            pending,
            versions,
            section_version: 0,
            resource_version: 0,
            outstanding: 0,
            lit_furnaces: BTreeSet::new(),
            formed_parts: BTreeMap::new(),
            interest: None,
            focus: None,
            entry: None,
            worker_count,
            cached: BTreeSet::new(),
            outside_since: BTreeMap::new(),
            measure_timing: false,
            benchmark: false,
            preview_key: None,
            preview_targets: BTreeSet::new(),
            preview_pages: BTreeMap::new(),
            preview_columns: BTreeMap::new(),
            preview_queue: None,
            warm: None,
            sky_columns: BTreeMap::new(),
            dirty_sky_columns: BTreeSet::new(),
        })
    }

    pub fn set_lit_furnaces(&mut self, lit: BTreeSet<BlockPosition>) {
        if self.lit_furnaces == lit {
            return;
        }
        self.invalidate_neighborhoods(
            self.lit_furnaces
                .symmetric_difference(&lit)
                .map(|position| position.split().0)
                .collect(),
        );
        self.lit_furnaces = lit;
    }

    fn set_formed_parts(&mut self, parts: BTreeMap<BlockPosition, engine_core::FormedPart>) {
        if self.formed_parts == parts {
            return;
        }
        let changed = self
            .formed_parts
            .keys()
            .chain(parts.keys())
            .filter_map(|at| (self.formed_parts.get(at) != parts.get(at)).then_some(at.split().0))
            .collect();
        self.invalidate_neighborhoods(changed);
        self.formed_parts = parts;
    }

    pub fn invalidate(&mut self, sections: BTreeSet<SectionPosition>) {
        for section in &sections {
            let [x, _, z] = section.coordinates();
            if self.sky_columns.contains_key(&[x, z]) {
                self.dirty_sky_columns.insert([x, z]);
            }
        }
        self.invalidate_neighborhoods(sections);
    }

    fn invalidate_neighborhoods(&mut self, sections: BTreeSet<SectionPosition>) {
        if sections.is_empty() {
            return;
        }
        self.section_version += 1;
        for section in sections {
            let [sx, sy, sz] = section.coordinates();
            for x in sx - 1..=sx + 1 {
                for y in sy - 1..=sy + 1 {
                    for z in sz - 1..=sz + 1 {
                        self.mark_dirty([x, y, z]);
                    }
                }
            }
        }
    }

    fn mark_dirty(&mut self, coordinates: [i32; 3]) {
        if let Some(pos) = SectionPosition::new(coordinates)
            && let Some(version) = self.versions.get_mut(&pos)
        {
            version.section = self.section_version;
            self.pending.insert(pos);
        }
    }

    fn refresh_sky_columns(
        &mut self,
        world: &World<DenseSection>,
        preview: Option<TerrainPreview<'_>>,
    ) {
        for [x, z] in std::mem::take(&mut self.dirty_sky_columns) {
            let Some(previous) = self.sky_columns.get_mut(&[x, z]) else {
                continue;
            };
            let top = self.preview_columns.get(&[x, z]).map(|span| *span.end());
            let current = lighting::sky_columns_cached(world, preview, [x, z], top, |position| {
                self.preview_pages.get(&position)
            });
            let changed = previous
                .iter()
                .zip(current)
                .filter_map(|(before, after)| {
                    let [a, b] = [before.first_clear(), after.first_clear()];
                    (a != b).then_some((a.min(b), a.max(b)))
                })
                .fold(None, |range: Option<(i32, i32)>, (lo, hi)| {
                    Some(range.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))))
                });
            *previous = current;
            if let Some((lo, hi)) = changed {
                // Direct sky changed on this vertical interval. Spread can reach its neighbors.
                let Some(bounds) = world.bounds() else {
                    continue;
                };
                let [bottom, top] = bounds.vertical_range();
                let margin = i32::from(lighting::MAX_LIGHT);
                let first = lo
                    .saturating_sub(margin)
                    .max(bottom)
                    .div_euclid(SECTION_EDGE);
                let last = hi.saturating_add(margin).min(top).div_euclid(SECTION_EDGE);
                self.section_version += 1;
                for sx in x - 1..=x + 1 {
                    for sz in z - 1..=z + 1 {
                        for sy in first..=last {
                            self.mark_dirty([sx, sy, sz]);
                        }
                    }
                }
            }
        }
    }

    pub fn refresh_resources(&mut self) {
        self.resource_version += 1;
        for (&pos, version) in &mut self.versions {
            version.resources = self.resource_version;
            self.pending.insert(pos);
        }
    }

    pub fn update_residency(
        &mut self,
        world: &World<DenseSection>,
        added: &[SectionPosition],
        removed: &[SectionPosition],
    ) {
        for pos in removed {
            if self.preview_targets.contains(pos) {
                continue;
            }
            self.pending.remove(pos);
            self.versions.remove(pos);
            self.cached.remove(pos);
            self.outside_since.remove(pos);
        }

        let mut changed: BTreeSet<_> = removed.iter().copied().collect();
        for &pos in added {
            if let std::collections::btree_map::Entry::Vacant(entry) = self.versions.entry(pos) {
                entry.insert(Version {
                    section: self.section_version,
                    resources: self.resource_version,
                });
                self.pending.insert(pos);
            }
            // The mesh and its light already saw this exact terrain through the preview.
            let matches_preview = self.preview_pages.get(&pos).is_some_and(|preview| {
                world
                    .section_states(pos)
                    .is_some_and(|states| states.eq(preview.states().iter().copied()))
            });
            if !matches_preview {
                changed.insert(pos);
            }
        }
        self.invalidate(changed);
    }

    pub fn set_camera_focus(&mut self, camera: Player) {
        let y = (camera.eye()[1].floor() as i32).div_euclid(SECTION_EDGE);
        let [x, _, z] = camera.direction();
        self.focus = Some((y, [x, z]));
    }

    pub(crate) fn enable_preview(&mut self) -> std::io::Result<()> {
        self.preview_queue = Some(PreviewQueue::new()?);
        Ok(())
    }

    pub(crate) fn warm_surroundings(&mut self, view: Interest) {
        self.warm = Some(view);
    }

    pub fn begin_entry(
        &mut self,
        world: &World<DenseSection>,
        preview: Option<TerrainPreview<'_>>,
        view: Interest,
        near_radius: u32,
    ) {
        let near = Interest {
            radius: near_radius.min(view.radius),
            ..view
        };
        let columns: BTreeSet<_> = preview
            .into_iter()
            .flat_map(|preview| {
                terrain_queue::columns(view).filter(move |&column| preview.column(column).is_some())
            })
            .collect();
        let mut entry = Entry {
            view,
            near,
            playable: false,
            near_columns: columns
                .iter()
                .filter(|&&column| terrain_queue::includes(near, column))
                .count(),
            columns,
            targets: BTreeSet::new(),
            remaining: BTreeSet::new(),
            near_total: 0,
            near_remaining: 0,
        };
        for section in world
            .section_positions()
            .filter(|&section| view.includes(section))
        {
            entry.add(section, &self.cached);
        }
        self.entry = Some(entry);
    }

    pub fn is_entering(&self) -> bool {
        self.entry.as_ref().is_some_and(|entry| !entry.playable)
    }

    pub fn entry_progress(&self) -> Option<(usize, usize)> {
        let entry = self.entry.as_ref().filter(|entry| !entry.playable)?;
        Some((
            entry.near_total - entry.near_remaining,
            entry.near_total + entry.near_columns,
        ))
    }

    pub(crate) fn allow_play(&mut self) {
        if let Some(entry) = &mut self.entry {
            entry.playable = true;
        }
    }

    pub fn preview_pages(&self) -> &BTreeMap<SectionPosition, DenseSection> {
        &self.preview_pages
    }

    pub(crate) fn finish_entry(&mut self) -> Option<usize> {
        let entry = self.entry.as_ref()?;
        if entry.playable && entry.columns.is_empty() && entry.remaining.is_empty() {
            return self.entry.take().map(|entry| entry.targets.len());
        }
        None
    }

    pub(crate) fn entry_radius(&self) -> Option<u32> {
        self.entry.as_ref().map(|entry| entry.view.radius)
    }

    pub fn set_view(&mut self, view: Interest) -> Vec<SectionPosition> {
        self.update_view(view, Instant::now())
    }

    pub fn keeps_preview(&self, section: SectionPosition) -> bool {
        self.preview_targets.contains(&section)
    }

    pub fn update_preview(
        &mut self,
        world: &World<DenseSection>,
        preview: TerrainPreview<'_>,
        view: Interest,
    ) -> Vec<SectionPosition> {
        // A benchmark can continue preparing outer targets after input is enabled.
        let key = (view, preview.revision(), self.entry.is_some());
        if self.preview_key == Some(key) {
            return Vec::new();
        }
        if self.preview_key.is_some_and(|(_, old, _)| old != key.1) {
            self.preview_pages.clear();
            self.preview_columns.clear();
            self.sky_columns.clear();
            self.section_version += 1;
            for &section in &self.preview_targets {
                if let Some(version) = self.versions.get_mut(&section) {
                    version.section = self.section_version;
                    self.pending.insert(section);
                }
            }
        }
        self.preview_key = Some(key);
        let visible = Interest {
            radius: view.radius + 1,
            ..view
        };
        if let Some(warm) = self.warm
            && !terrain_queue::includes(warm, view.center)
        {
            self.warm = None;
        }
        let warm = self.warm;
        let keep = Interest {
            radius: view.radius + 2,
            ..view
        };
        let keep_column = |column| {
            terrain_queue::includes(keep, column)
                || warm.is_some_and(|warm| terrain_queue::includes(warm, column))
        };
        self.preview_pages.retain(|section, _| {
            let [x, _, z] = section.coordinates();
            keep_column([x, z])
        });
        self.preview_columns
            .retain(|&column, _| keep_column(column));
        self.sky_columns
            .retain(|&column, _| terrain_queue::includes(keep, column));
        if let Some(queue) = &mut self.preview_queue {
            queue.plan(visible, warm, preview, &self.preview_columns);
        }
        let mut targets: BTreeSet<_> = self
            .preview_columns
            .iter()
            .filter(|&(&column, _)| terrain_queue::includes(visible, column))
            .flat_map(|(&[x, z], surface)| {
                (*preview.surface_sections().start()..=*surface.end())
                    .map(move |y| SectionPosition::new([x, y, z]).unwrap())
            })
            .collect();
        targets.extend(self.preview_pages.iter().filter_map(|(&position, page)| {
            if !view.keeps(position) {
                return None;
            }
            riverbed_page(preview, position, || {
                page.states()[..PAGE_FLOOR]
                    .iter()
                    .any(|&state| FluidKind::at(state) == Some(FluidKind::Water))
            })
        }));
        targets.extend(world.section_positions().filter_map(|position| {
            if !view.keeps(position) {
                return None;
            }
            riverbed_page(preview, position, || {
                world.section_fluids(position).is_some_and(|fluids| {
                    fluids[..PAGE_FLOOR]
                        .iter()
                        .flatten()
                        .any(|fluid| fluid.kind() == FluidKind::Water)
                })
            })
        }));
        // Entry can select a lower page from terrain in a neighboring column,
        // even when this column's preview has no water at the bottom.
        if let Some(entry) = &self.entry {
            targets.extend(entry.targets.iter().copied());
        }
        let mut evicted = Vec::new();
        for &section in self.preview_targets.difference(&targets) {
            if world.section(section).is_none() {
                self.versions.remove(&section);
                self.pending.remove(&section);
                self.outside_since.remove(&section);
                if self.cached.remove(&section) {
                    evicted.push(section);
                }
            }
        }
        for &section in targets.difference(&self.preview_targets) {
            if let std::collections::btree_map::Entry::Vacant(entry) = self.versions.entry(section)
            {
                entry.insert(Version {
                    section: self.section_version,
                    resources: self.resource_version,
                });
                self.pending.insert(section);
            }
        }
        self.preview_targets = targets;
        evicted
    }

    fn update_view(&mut self, view: Interest, now: Instant) -> Vec<SectionPosition> {
        if self.interest != Some(view) {
            self.interest = Some(view);
            self.outside_since
                .retain(|&section, _| !view.keeps(section));
            for &section in &self.cached {
                if !view.keeps(section) {
                    self.outside_since.entry(section).or_insert(now);
                }
            }
        }
        let evicted: Vec<_> = self
            .outside_since
            .extract_if(.., |_, since| {
                now.saturating_duration_since(*since) >= CACHE_GRACE
            })
            .map(|(section, _)| section)
            .collect();
        for section in &evicted {
            self.cached.remove(section);
        }
        self.pending.extend(evicted.iter().copied());
        evicted
    }

    fn section_priority(&self, section: SectionPosition) -> (u32, u32, SectionPosition) {
        self.interest.map_or((0, 0, section), |view| {
            let (distance, lateral, _) = view.priority(section);
            let weight = self.focus.map_or(0, |(height, [forward_x, forward_z])| {
                let [x, y, z] = section.coordinates();
                let dx = (x - view.center[0]) as f32;
                let dz = (z - view.center[1]) as f32;
                let offscreen = dx * forward_x + dz * forward_z < distance as f32 * 0.25;
                6 * y.abs_diff(height) + u32::from(offscreen && distance > 0) * 8
            });
            (4 * distance + weight, lateral, section)
        })
    }

    fn ready_to_mesh(&self, section: SectionPosition, terrain: Option<TerrainPreview<'_>>) -> bool {
        self.interest.is_none_or(|view| view.includes(section))
            && terrain.is_none_or(|preview| {
                let [x, _, z] = section.coordinates();
                (x - 1..=x + 1).all(|x| {
                    (z - 1..=z + 1).all(|z| {
                        self.preview_columns.contains_key(&[x, z])
                            || preview.column([x, z]).is_none()
                    })
                })
            })
    }

    fn next_sections(
        &self,
        limit: usize,
        terrain: Option<TerrainPreview<'_>>,
    ) -> Vec<SectionPosition> {
        if limit == 0 {
            return Vec::new();
        }
        if self.interest.is_none() {
            return self.pending.iter().copied().take(limit).collect();
        }
        let waiting = self
            .entry
            .as_ref()
            .map_or(&self.pending, |entry| &entry.remaining);
        let mut ranked = BinaryHeap::with_capacity(limit);
        for &section in waiting {
            let priority = self.section_priority(section);
            if (ranked.len() < limit || ranked.peek().is_some_and(|last| priority < *last))
                && (self.entry.is_none() || self.pending.contains(&section))
                && self.ready_to_mesh(section, terrain)
            {
                if ranked.len() == limit {
                    ranked.pop();
                }
                ranked.push(priority);
            }
        }
        ranked
            .into_sorted_vec()
            .into_iter()
            .map(|(_, _, section)| section)
            .collect()
    }

    pub fn view_ready(&self) -> bool {
        self.outstanding == 0
            && self.interest.is_none_or(|view| {
                !self.pending.iter().any(|&section| view.includes(section))
                    && self.preview_queue.as_ref().is_none_or(|queue| {
                        !queue.has_work_in(Interest {
                            radius: view.radius + 1,
                            ..view
                        })
                    })
            })
    }

    pub(crate) fn warm_ready(&self) -> bool {
        self.warm.is_none_or(|view| {
            self.preview_queue
                .as_ref()
                .is_none_or(|queue| !queue.has_work_in(view))
        })
    }

    pub(crate) fn prepared_columns(&self) -> usize {
        self.preview_columns.len()
    }

    fn publish_preview(&mut self, preview: TerrainPreview<'_>, column: PreviewColumn) {
        if let Some(entry) = &mut self.entry {
            entry.terrain_ready(&column, &self.cached);
        }
        let [x, z] = column.position;
        if self.preview_key.is_some_and(|(view, _, _)| {
            terrain_queue::includes(
                Interest {
                    radius: view.radius + 1,
                    ..view
                },
                column.position,
            )
        }) {
            // The generated envelope may extend below the regular preview.
            // Replanning after entry drops extra pages unless their floor contains water.
            let floor = (*preview.surface_sections().start()).min(*column.surface.start());
            for y in floor..=*column.surface.end() {
                let section = SectionPosition::new([x, y, z]).unwrap();
                self.preview_targets.insert(section);
                if let std::collections::btree_map::Entry::Vacant(slot) =
                    self.versions.entry(section)
                {
                    slot.insert(Version {
                        section: self.section_version,
                        resources: self.resource_version,
                    });
                    self.pending.insert(section);
                }
            }
        }
        self.preview_columns.insert(column.position, column.surface);
        self.preview_pages.extend(column.pages);
    }

    fn poll_preview(&mut self, preview: TerrainPreview<'_>) -> crate::worldgen_bench::Work {
        let mut timing = crate::worldgen_bench::Work::default();
        let Some((view, _, _)) = self.preview_key else {
            return timing;
        };
        let entering = self.is_entering();
        let visible = Interest {
            radius: view.radius + 1,
            ..view
        };
        while let Some((revision, column)) =
            self.preview_queue.as_mut().and_then(PreviewQueue::receive)
        {
            timing += column.work;
            if revision == preview.revision()
                && (terrain_queue::includes(visible, column.position)
                    || self
                        .warm
                        .is_some_and(|view| terrain_queue::includes(view, column.position)))
            {
                self.publish_preview(preview, column);
            }
        }
        if let Some(queue) = &mut self.preview_queue {
            queue.queue(preview, &self.preview_columns, self.benchmark, entering);
        }
        timing
    }

    pub fn queue_sizes(&self) -> (usize, usize) {
        let wanted = self
            .pending
            .iter()
            .filter(|&&section| self.interest.is_none_or(|view| view.includes(section)))
            .count();
        (wanted, self.outstanding)
    }

    pub fn measure_timing(&mut self) {
        self.measure_timing = true;
    }

    pub(crate) fn benchmark(&mut self) {
        self.benchmark = true;
    }

    pub fn poll(
        &mut self,
        world: &World<DenseSection>,
        preview: Option<TerrainPreview<'_>>,
        survival: Option<&Survival>,
        mounted_items: &Arc<MountedItemMeshes>,
        mut publish: impl FnMut(SectionPosition, Vec<Vertex>, Vec<LightLevel>),
    ) -> PollStats {
        let poll_start = self.measure_timing.then(Instant::now);
        let mut stats = PollStats::default();
        self.set_formed_parts(
            survival
                .into_iter()
                .flat_map(|mode| mode.formed_parts(world))
                .filter(|(_, part)| {
                    crate::visual_assets::FORMED_MODELS
                        .iter()
                        .any(|&(state, _, _)| state == part.controller)
                        && crate::materials::formed_layer(part.palette).is_some()
                })
                .collect(),
        );
        if let Some(preview) = preview {
            stats.benchmark.preview += self.poll_preview(preview);
        }
        let sky_start = self.measure_timing.then(Instant::now);
        self.refresh_sky_columns(world, preview);
        stats.sky_columns_us = elapsed_us(sky_start);
        while let Ok(mesh) = self.completed.try_recv() {
            self.outstanding -= 1;
            stats.benchmark += mesh.benchmark;
            stats.completed += 1;
            if let Some(timing) = &mesh.timing {
                stats.queue_work_us += (timing.started - timing.queued).as_micros() as u64;
                stats.build_work_us += (timing.finished - timing.started).as_micros() as u64;
                stats.light_work_us += mesh.benchmark.lighting.wall_us;
                stats.result_wait_us += elapsed_us(Some(timing.finished));
            }
            if self.is_current(&mesh) {
                if self.interest.is_none_or(|view| view.keeps(mesh.section)) {
                    self.cached.insert(mesh.section);
                    if let Some(entry) = &mut self.entry {
                        entry.mesh_ready(mesh.section);
                    }
                    if let Some(timing) = &mesh.timing {
                        stats.max_result_age_us =
                            stats.max_result_age_us.max(elapsed_us(Some(timing.queued)));
                    }
                    publish(mesh.section, mesh.vertices, mesh.light);
                } else {
                    self.pending.insert(mesh.section);
                    stats.stale += 1;
                }
            } else {
                stats.stale += 1;
            }
        }
        let falling_sand: Vec<_> = survival
            .into_iter()
            .flat_map(|mode| mode.falling_sand(world).map(|(position, _)| position))
            .collect();
        let loading = self.is_entering();
        let capacity = if preview.is_some() {
            self.worker_count * 3
        } else if loading {
            self.worker_count * 2
        } else {
            2
        };
        let dispatch_until = Instant::now()
            + if loading {
                Duration::from_millis(10)
            } else {
                Duration::from_millis(3)
            };
        for section in self.next_sections(capacity.saturating_sub(self.outstanding), preview) {
            if stats.queued > 0 && Instant::now() >= dispatch_until {
                break;
            }
            let generating = Timer::start(self.benchmark);
            let capture_started = self.measure_timing.then(Instant::now);
            if let Some(preview) = preview {
                let [x, y, z] = section.coordinates();
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            if let Some(pos) = SectionPosition::new([x + dx, y + dy, z + dz])
                                && world.section(pos).is_none()
                                && let std::collections::btree_map::Entry::Vacant(slot) =
                                    self.preview_pages.entry(pos)
                                && preview.contains(pos)
                            {
                                let above_surface = self
                                    .preview_columns
                                    .get(&[x + dx, z + dz])
                                    .is_some_and(|surface| y + dy > *surface.end());
                                let page = if above_surface {
                                    DenseSection::default()
                                } else {
                                    preview.section(pos).expect("contained preview page")
                                };
                                let bed = riverbed_page(preview, pos, || {
                                    page.states()[..PAGE_FLOOR].iter().any(|&state| {
                                        FluidKind::at(state) == Some(FluidKind::Water)
                                    })
                                });
                                slot.insert(page);
                                if let Some(bed) = bed
                                    && self.interest.is_none_or(|view| view.keeps(bed))
                                    && self.preview_targets.insert(bed)
                                    && let std::collections::btree_map::Entry::Vacant(entry) =
                                        self.versions.entry(bed)
                                {
                                    entry.insert(Version {
                                        section: self.section_version,
                                        resources: self.resource_version,
                                    });
                                    self.pending.insert(bed);
                                }
                            }
                        }
                    }
                }
            }
            stats.benchmark.preview += Timer::stop(generating);
            let capturing = Timer::start(self.benchmark);
            let mut cells = capture_cells(world, &self.preview_pages, section);
            let origin = section.origin().0;
            for position in &falling_sand {
                let local =
                    std::array::from_fn(|axis| position.0[axis] - origin[axis] + PADDING as i32);
                if local
                    .into_iter()
                    .all(|axis| (0..EDGE as i32).contains(&axis))
                {
                    cells[Halo::linearize(local.map(|axis| axis as u32)) as usize] =
                        Cell(Some(AIR));
                }
            }
            let finite_water = capture_finite_water(world, section, &mut cells);
            stats.benchmark.capture += Timer::stop(capturing);
            let sky_query = Timer::start(self.benchmark);
            let sky = self.capture_sky(world, preview, section);
            stats.benchmark.sky += Timer::stop(sky_query);
            let mut job = Job {
                section,
                version: self.versions[&section],
                cells,
                finite_water,
                sky,
                benchmark: self.benchmark,
                world_bounds: world.bounds(),
                queued: None,
                lit_furnaces: self
                    .lit_furnaces
                    .iter()
                    .copied()
                    .filter(|position| {
                        let near = position.split().0.coordinates();
                        let origin = section.coordinates();
                        (0..3).all(|axis| near[axis].abs_diff(origin[axis]) <= 1)
                    })
                    .collect(),
                hopper_outlets: survival.map_or_else(BTreeMap::new, |survival| {
                    let hoppers = survival.hoppers();
                    let x0 = section.origin().0[0];
                    let at = hoppers.partition_point(|hopper| hopper.position.0[0] < x0);
                    hoppers[at..]
                        .iter()
                        .take_while(|hopper| hopper.position.0[0] < x0 + SECTION_EDGE)
                        .filter(|hopper| hopper.position.split().0 == section)
                        .map(|hopper| (hopper.position, hopper.outlet()))
                        .collect()
                }),
                crop_stages: survival
                    .into_iter()
                    .flat_map(Survival::crop_stages)
                    .filter(|(position, _)| position.split().0 == section)
                    .collect(),
                camp_rack: survival
                    .into_iter()
                    .flat_map(Survival::camp_rack_displays)
                    .filter(|(position, _)| position.split().0 == section)
                    .collect(),
                cooking_pots: survival
                    .into_iter()
                    .flat_map(Survival::cooking_pots)
                    .filter(|(position, _)| position.split().0 == section)
                    .collect(),
                formed_parts: self
                    .formed_parts
                    .iter()
                    .filter_map(|(position, &part)| {
                        let local = std::array::from_fn(|axis| {
                            i64::from(position.0[axis]) - i64::from(origin[axis])
                                + i64::from(PADDING)
                        });
                        local
                            .into_iter()
                            .all(|i| (0..i64::from(EDGE)).contains(&i))
                            .then(|| (local.map(|i| i as u32), part))
                    })
                    .collect(),
                drying_contents: survival
                    .into_iter()
                    .flat_map(Survival::drying_contents)
                    .filter(|(position, _)| position.split().0 == section)
                    .collect(),
                spice_shelves: survival
                    .into_iter()
                    .flat_map(|s| s.output_bins())
                    .filter(|bin| bin.position.split().0 == section)
                    .filter_map(|bin| Some((bin.position, bin.spice_shelves()?)))
                    .collect(),
                kitchen_miniatures: survival
                    .into_iter()
                    .flat_map(|p| p.table_settings())
                    .filter(|(p, _)| p.split().0 == section)
                    .collect(),
                kitchen_surface_items: survival
                    .into_iter()
                    .flat_map(|mode| mode.kitchen_surfaces())
                    .filter(|(position, _)| position.split().0 == section)
                    .collect(),
                trough_contents: survival
                    .into_iter()
                    .flat_map(Survival::troughs)
                    .filter(|(position, _)| position.split().0 == section)
                    .collect(),
                mounted_items: Arc::clone(mounted_items),
            };
            stats.capture_us += elapsed_us(capture_started);
            job.queued = self.measure_timing.then(Instant::now);
            match self.jobs.try_send(job) {
                Ok(()) => {
                    self.outstanding += 1;
                    self.pending.remove(&section);
                    stats.queued += 1;
                }
                Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => break,
            }
        }
        stats.poll_us = elapsed_us(poll_start);
        stats
    }

    fn is_current(&self, mesh: &Mesh) -> bool {
        self.versions.get(&mesh.section) == Some(&mesh.version)
    }

    fn capture_sky(
        &mut self,
        world: &World<DenseSection>,
        preview: Option<TerrainPreview<'_>>,
        section: SectionPosition,
    ) -> Vec<SkyColumn> {
        let mut sky = vec![SkyColumn::UNKNOWN; (EDGE * EDGE) as usize];
        let [sx, _, sz] = section.coordinates();
        let edge = EDGE as i32;
        for dx in -1..=1 {
            for dz in -1..=1 {
                let key = [sx + dx, sz + dz];
                let column = self.sky_columns.entry(key).or_insert_with(|| {
                    let top = self.preview_columns.get(&key).map(|span| *span.end());
                    lighting::sky_columns_cached(world, preview, key, top, |position| {
                        self.preview_pages.get(&position)
                    })
                });
                let x0 = dx * SECTION_EDGE + PADDING as i32;
                let z0 = dz * SECTION_EDGE + PADDING as i32;
                let start = x0.max(0);
                let end = (x0 + SECTION_EDGE).min(edge);
                for z in z0.max(0)..(z0 + SECTION_EDGE).min(edge) {
                    let dest = (z * edge + start) as usize;
                    let source = ((z - z0) * SECTION_EDGE + start - x0) as usize;
                    let length = (end - start) as usize;
                    sky[dest..dest + length].copy_from_slice(&column[source..source + length]);
                }
            }
        }
        sky
    }
}

fn capture_cells(
    world: &World<DenseSection>,
    preview_pages: &BTreeMap<SectionPosition, DenseSection>,
    section: SectionPosition,
) -> Vec<Cell> {
    let mut cells = vec![Cell(None); Halo::SIZE as usize];
    let [sx, sy, sz] = section.coordinates();
    let edge = SECTION_EDGE as usize;
    let padding = PADDING as i32;
    let extent = SECTION_EDGE + 2 * padding;
    let range = |offset| {
        let start: i32 = offset * SECTION_EDGE + padding;
        (start, start.max(0)..(start + SECTION_EDGE).min(extent))
    };
    let bounds = world.bounds();
    for dx in -1..=1 {
        let (ox, xs) = range(dx);
        for dy in -1..=1 {
            let (oy, ys) = range(dy);
            for dz in -1..=1 {
                let Some(pos) = SectionPosition::new([sx + dx, sy + dy, sz + dz]) else {
                    continue;
                };
                let Some(neighbor) = world.section(pos).or_else(|| preview_pages.get(&pos)) else {
                    continue;
                };
                let fluids = world.section_fluids(pos);
                let origin = pos.origin();
                let full = bounds.is_some_and(|bounds| {
                    bounds.contains(origin)
                        && origin
                            .checked_offset([SECTION_EDGE - 1; 3])
                            .is_some_and(|last| bounds.contains(last))
                });
                let (oz, zs) = range(dz);
                for y in ys.clone() {
                    for z in zs.clone() {
                        let start = Halo::linearize([xs.start as u32, y as u32, z as u32]) as usize;
                        let src = (xs.start - ox) as usize
                            + edge * (z - oz) as usize
                            + edge * edge * (y - oy) as usize;
                        let len = xs.len();
                        for (index, (cell, &state)) in cells[start..start + len]
                            .iter_mut()
                            .zip(&neighbor.states()[src..src + len])
                            .enumerate()
                        {
                            if full
                                || origin
                                    .checked_offset([xs.start - ox + index as i32, y - oy, z - oz])
                                    .is_some_and(|block| {
                                        bounds.is_some_and(|bounds| bounds.contains(block))
                                    })
                            {
                                let state = fluids.and_then(|layer| layer[src + index]).map_or(
                                    state,
                                    |fluid| {
                                        // The hub draws the wheel. A wet rim also needs the
                                        // actual water surface, including its flowing height.
                                        fluid.project(if content::is_wheel_rim(state) {
                                            AIR
                                        } else {
                                            state
                                        })
                                    },
                                );
                                *cell = Cell(Some(state));
                            }
                        }
                    }
                }
            }
        }
    }
    cells
}

fn capture_finite_water(
    world: &World<DenseSection>,
    section: SectionPosition,
    cells: &mut [Cell],
) -> Option<Vec<u8>> {
    let water = world.finite_water()?;
    let mut depths = vec![0; cells.len()];
    let padding = PADDING as i32;
    let origin = section.origin().0;
    let min_x = origin[0].saturating_sub(padding);
    let max_x = origin[0].saturating_add(SECTION_EDGE + padding - 1);
    for (position, kind, units) in water.liquid_cells_in_x(min_x, max_x) {
        let local: [i64; 3] = std::array::from_fn(|axis| {
            i64::from(position.0[axis]) - i64::from(origin[axis]) + i64::from(padding)
        });
        if local
            .iter()
            .all(|value| (0..i64::from(EDGE)).contains(value))
        {
            let index = Halo::linearize(local.map(|value| value as u32)) as usize;
            depths[index] = units;
            cells[index] =
                Cell(engine_core::FluidState::finite(kind, units).map(|fluid| fluid.project(AIR)));
        }
    }
    Some(depths)
}

#[cfg(test)]
fn build(job: &Job) -> (Vec<Vertex>, Vec<LightLevel>) {
    build_measured(job, &mut MeshWork::default())
}

fn build_measured(job: &Job, times: &mut MeshWork) -> (Vec<Vertex>, Vec<LightLevel>) {
    let meshing = Timer::start(job.benchmark);
    let faces = RIGHT_HANDED_Y_UP_CONFIG.faces;
    let mut output = UnitQuadBuffer::new();
    let mut formed_cells = Vec::new();
    let render_cells = if job.formed_parts.is_empty() {
        &job.cells
    } else {
        formed_cells.clone_from(&job.cells);
        for &position in job.formed_parts.keys() {
            formed_cells[Halo::linearize(position) as usize] = Cell(Some(AIR));
        }
        &formed_cells
    };
    visible_block_faces(
        render_cells,
        &Halo {},
        [PADDING - 1; 3],
        [PADDING + SECTION_EDGE as u32; 3],
        &faces,
        &mut output,
    );
    let mut vertices = Vec::with_capacity(output.num_quads() * 6);
    let origin = job.section.origin().0;
    let mut lit_models = Vec::new();
    add_formed_geometry(job, &mut vertices, &mut lit_models);
    add_special_geometry(job, &mut output, &mut vertices, &mut lit_models);
    times.mesh += Timer::stop(meshing);
    if vertices.is_empty() && output.num_quads() == 0 {
        return (vertices, Vec::new());
    }
    let lighting = Timer::start(job.benchmark || job.queued.is_some());
    let levels = lighting::propagate(EDGE as usize, |index| {
        let [x, y, z] = Halo::delinearize(index as u32);
        let y_world = origin[1] + y as i32 - PADDING as i32;
        let position = BlockPosition([
            origin[0] + x as i32 - PADDING as i32,
            y_world,
            origin[2] + z as i32 - PADDING as i32,
        ]);
        let state = job.cells[index].0;
        let outside = state.is_none()
            && job.world_bounds.is_some_and(|bounds| {
                y_world >= bounds.vertical_range()[0] && !bounds.contains(position)
            });
        let block = state.or(outside.then_some(AIR));
        let open = outside || job.sky[(x + z * EDGE) as usize].exposed(y_world) == Some(true);
        let emission = block.map_or(0, |state| {
            let lit = matches!(state, content::FURNACE | content::MODULE_SMELTER)
                && job.lit_furnaces.contains(&position);
            lighting::emission(state, lit)
        });
        LightCell {
            block,
            direct_sky: open,
            emission,
        }
    });
    times.lighting += Timer::stop(lighting);
    let meshing = Timer::start(job.benchmark);
    for vertex in &mut vertices {
        let sample = std::array::from_fn(|axis| {
            (vertex.position[axis].floor() as i32 - origin[axis] + PADDING as i32) as u32
        });
        let flat = levels[Halo::linearize(sample) as usize];
        vertex.light_levels |=
            pack_surface_light(flat, u32::from(flat.sky()) * 4, u32::from(flat.block()) * 4);
    }
    for model in lit_models {
        let vertices = &mut vertices[model.vertices];
        match model.lighting {
            ModelLighting::Bed => apply_bed_light(vertices, &levels, origin, model.cell),
            ModelLighting::Workshop => apply_workshop_light(vertices, job, &levels),
            ModelLighting::Recessed { front, emission } => {
                apply_recessed_light(vertices, job, &levels, model.cell, front, emission);
            }
        }
    }
    for (face, quads) in faces.iter().zip(output.groups) {
        let normal = face.signed_normal().to_array();
        let light = face_shade(normal);
        for quad in quads {
            let state = cell_at(&job.cells, quad.minimum).0.unwrap_or(AIR);
            if content::kiln_core(state).is_some()
                || content::brick_charcoal_pit(state).is_some()
                || content::large_kiln_core(state).is_some()
            {
                continue;
            }
            let neighbor = offset_cell(quad.minimum, normal);
            let quad_shape = quad.into();
            let corners = face.quad_mesh_positions(&quad_shape, 1.0);
            let mut uv = face.tex_coords(RIGHT_HANDED_Y_UP_CONFIG.u_flip_face, true, &quad_shape);
            let position = BlockPosition(std::array::from_fn(|axis| {
                origin[axis] + (quad.minimum[axis] as i32 - PADDING as i32)
            }));
            let visual_state = if matches!(state, RIVER_GRASS | content::KELP) {
                FluidKind::Water.source()
            } else {
                state
            };
            let mut layer =
                surface_layer(visual_state, normal, job.lit_furnaces.contains(&position));
            let liquid = FluidKind::at(state);
            let partial_height = content::vertical_bounds(state)[1];
            let mut liquid_floor = 0.0;
            let mut heights = [1.0; 4];
            if let Some(kind) = liquid {
                heights = corners.map(|[x, _, z]| {
                    fluid_corner_height(
                        &job.cells,
                        [x as u32, quad.minimum[1], z as u32],
                        kind,
                        job.finite_water.as_deref(),
                    )
                });
                if normal[1] == 0 {
                    if cell_at(&job.cells, neighbor)
                        .0
                        .is_some_and(content::is_farmland)
                    {
                        liquid_floor = content::vertical_bounds(FARMLAND)[1];
                        if heights.iter().all(|&height| height <= liquid_floor) {
                            continue;
                        }
                        heights = heights.map(|height| height.max(liquid_floor));
                    }
                    layer = flow_layer(kind);
                    for (index, corner) in corners.iter().enumerate() {
                        let relative = corner[1] - quad.minimum[1] as f32;
                        let height = liquid_floor + relative * (heights[index] - liquid_floor);
                        uv[index] = [uv[index][0] * 0.5, (1.0 - height) * 0.5];
                    }
                } else if normal[1] > 0 {
                    let [x, _, z] = quad.minimum.map(|coordinate| coordinate as f32);
                    let offsets = corners.map(|corner| [corner[0] - x - 0.5, corner[2] - z - 0.5]);
                    let downhill = offsets
                        .iter()
                        .zip(heights)
                        .fold(glam::Vec2::ZERO, |sum, (&offset, height)| {
                            sum - glam::Vec2::from(offset) * height
                        });
                    if downhill.length_squared() > 0.000001 {
                        let down = downhill.normalize();
                        let across = glam::Vec2::new(down.y, -down.x);
                        uv = offsets.map(|offset| {
                            let offset = glam::Vec2::from(offset);
                            [0.5 + 0.5 * offset.dot(across), 0.5 + 0.5 * offset.dot(down)]
                        });
                        layer = flow_layer(kind);
                    }
                }
            }
            let emission = lighting::emission(state, job.lit_furnaces.contains(&position));
            let face_start = vertices.len();
            vertices.extend(face.quad_mesh_indices(0).map(|index| {
                Vertex {
                    position: std::array::from_fn(|axis| {
                        let value = corners[index as usize][axis];
                        let base = quad.minimum[axis] as f32;
                        let relative = value - base;
                        let shaped = if liquid.is_none() && content::is_plant(state) {
                            let extent = match state {
                                CROP => 0.26,
                                YOUNG_CROP => 0.48,
                                RIPE_CROP => 0.78,
                                _ => 0.42,
                            };
                            let shape_offset = if axis == 1 {
                                relative * extent
                            } else {
                                0.24 + relative * 0.52
                            };
                            base + shape_offset
                        } else if axis == 1 && liquid.is_some() {
                            base + liquid_floor
                                + relative * (heights[index as usize] - liquid_floor)
                        } else if axis == 1 && partial_height < 1.0 {
                            base + relative * partial_height
                        } else {
                            value
                        };
                        shaped + origin[axis] as f32 - PADDING as f32
                    }),
                    light: if content::is_leaves(state)
                        && cell_at(&job.cells, neighbor)
                            .0
                            .is_some_and(content::is_leaves)
                    {
                        light * 0.86
                    } else {
                        light
                    },
                    uv: uv[index as usize],
                    layer,
                    light_levels: corner_light(
                        &job.cells,
                        &levels,
                        quad.minimum,
                        neighbor,
                        normal,
                        corners[index as usize],
                        emission,
                    ) | if state == content::GRASS && normal[1] == 1 {
                        1 << 20
                    } else if content::is_leaves(state) && state != content::SPRUCE_LEAVES {
                        1 << 21
                    } else {
                        0
                    },
                }
            }));
            if normal[1] == 1
                && content::farmland_moisture(state).is_some_and(|level| level >= 6)
                && matches!(
                    cell_at(&job.cells, neighbor).0,
                    Some(content::RICE_CROP | content::YOUNG_RICE | content::RIPE_RICE)
                )
            {
                // The water sits in the farmland's recess and uses its top-face lighting.
                let surface_start = vertices.len();
                vertices.extend_from_within(face_start..surface_start);
                let layer = surface_layer(FluidKind::Water.source(), normal, false);
                let height = position.0[1] as f32 + 63.0 / 64.0;
                for vertex in &mut vertices[surface_start..] {
                    vertex.position[1] = height;
                    vertex.layer = layer;
                }
            }
        }
    }
    let mut section_light = Vec::with_capacity(engine_core::SECTION_BLOCKS);
    for y in PADDING..PADDING + SECTION_EDGE as u32 {
        for z in PADDING..PADDING + SECTION_EDGE as u32 {
            let start = Halo::linearize([PADDING, y, z]) as usize;
            section_light.extend_from_slice(&levels[start..start + SECTION_EDGE as usize]);
        }
    }
    times.mesh += Timer::stop(meshing);
    (vertices, section_light)
}

fn corner_light(
    cells: &[Cell],
    levels: &[LightLevel],
    block: [u32; 3],
    face: [u32; 3],
    normal: [i32; 3],
    corner: [f32; 3],
    emission: u8,
) -> u32 {
    let axis = normal.iter().position(|&v| v != 0).unwrap();
    let a = (axis + 1) % 3;
    let b = (axis + 2) % 3;
    let mut side_a = face;
    let mut side_b = face;
    let offset_a = if corner[a] > block[a] as f32 { 1 } else { -1 };
    let offset_b = if corner[b] > block[b] as f32 { 1 } else { -1 };
    side_a[a] = (face[a] as i32 + offset_a) as u32;
    side_b[b] = (face[b] as i32 + offset_b) as u32;
    let mut diagonal = side_a;
    diagonal[b] = side_b[b];
    let solid = |pos| cell_at(cells, pos).0.is_some_and(lighting::blocks_light);
    if solid(side_a) && solid(side_b) {
        diagonal = face;
    }
    let center = levels[Halo::linearize(face) as usize];
    let (sky, block) =
        [face, side_a, side_b, diagonal]
            .into_iter()
            .fold((0u32, 0u32), |(sky, block), pos| {
                let level = levels[Halo::linearize(pos) as usize];
                // A missing page provides no corner sample. A known exterior already has skylight.
                let level = if level == LightLevel::DARK && cell_at(cells, pos).0.is_none() {
                    center
                } else {
                    level
                };
                (
                    sky + u32::from(level.sky()),
                    block + u32::from(level.block()),
                )
            });
    let flat = LightLevel::new(center.sky(), center.block().max(emission));
    pack_surface_light(flat, sky, block.max(u32::from(emission) * 4))
}

fn apply_bed_light(
    vertices: &mut [Vertex],
    levels: &[LightLevel],
    origin: [i32; 3],
    [bx, by, bz]: [u32; 3],
) {
    let light_at = |x, y, z| levels[Halo::linearize([x, y, z]) as usize];
    let y = by + 1;
    let center = light_at(bx, y, bz);
    for vertex in vertices {
        // Both halves use the same four columns for a shared top corner.
        let grid = |axis: usize| {
            (vertex.position[axis].round() as i32 - origin[axis] + PADDING as i32) as u32
        };
        let x = grid(0);
        let z = grid(2);
        let points = [(x - 1, z - 1), (x, z - 1), (x - 1, z), (x, z)];
        let (sky, block) = points.into_iter().fold((0, 0), |(sky, block), (x, z)| {
            let light = light_at(x, y, z);
            (
                sky + u32::from(light.sky()),
                block + u32::from(light.block()),
            )
        });
        vertex.light_levels = pack_surface_light(center, sky, block);
    }
}

fn face_shade(normal: [i32; 3]) -> f32 {
    match normal {
        [0, 1, 0] => 1.0,
        [0, -1, 0] => 0.44,
        [1, 0, 0] | [0, 0, -1] => 0.71,
        _ => 0.84,
    }
}

// Most authored equipment faces lie inside the occupied cell. Sample each
// quad on the air side, including parts that extend beyond the controller.
fn apply_workshop_light(vertices: &mut [Vertex], job: &Job, levels: &[LightLevel]) {
    use glam::Vec3;
    let origin = Vec3::from(job.section.origin().0.map(|axis| axis as f32));
    for face in vertices.chunks_exact_mut(6) {
        let point = |index: usize| Vec3::from(face[index].position) - origin;
        let normal = (point(1) - point(0))
            .cross(point(2) - point(0))
            .normalize_or_zero();
        let center = (0..6).fold(Vec3::ZERO, |sum, index| sum + point(index)) / 6.0;
        let sample = (center + normal * 0.001 + Vec3::splat(PADDING as f32))
            .floor()
            .as_uvec3()
            .to_array();
        let mut light = levels[Halo::linearize(sample) as usize];
        if cell_at(&job.cells, sample)
            .0
            .is_some_and(lighting::blocks_light)
        {
            // Recesses may face a solid neighbor. Pick up the available
            // daylight and block light at this part's exposed sides.
            for side in HORIZONTAL_FACES.into_iter().chain([[0, 1, 0], [0, -1, 0]]) {
                let outside = levels[Halo::linearize(offset_cell(sample, side)) as usize];
                light = LightLevel::new(
                    light.sky().max(outside.sky()),
                    light.block().max(outside.block()),
                );
            }
        }
        let packed = pack_surface_light(
            light,
            u32::from(light.sky()) * 4,
            u32::from(light.block()) * 4,
        );
        for vertex in face {
            vertex.light_levels = packed;
        }
    }
}

fn apply_recessed_light(
    vertices: &mut [Vertex],
    job: &Job,
    levels: &[LightLevel],
    cell: [u32; 3],
    front: [i32; 3],
    emission: u8,
) {
    let origin = job.section.origin().0;
    let base: [f32; 3] =
        std::array::from_fn(|axis| (origin[axis] + cell[axis] as i32 - PADDING as i32) as f32);
    for face in vertices.chunks_exact_mut(6) {
        let outside = (0..3).find_map(|axis| {
            let plane = face[0].position[axis] - base[axis];
            if (plane == 0.0 || plane == 1.0)
                && face
                    .iter()
                    .all(|vertex| vertex.position[axis] - base[axis] == plane)
            {
                let mut normal = [0; 3];
                normal[axis] = if plane == 0.0 { -1 } else { 1 };
                Some(normal)
            } else {
                None
            }
        });
        let normal = outside.unwrap_or(front);
        let axis = normal
            .iter()
            .position(|&n| n != 0)
            .expect("model face normal");
        let u = (axis + 1) % 3;
        let v = (axis + 2) % 3;
        let neighbor = offset_cell(cell, normal);
        let glow = if outside.is_none() { emission } else { 0 };
        let samples: [u32; 4] = std::array::from_fn(|index| {
            let mut corner = cell.map(|coordinate| coordinate as f32);
            corner[u] += (index & 1) as f32;
            corner[v] += (index >> 1) as f32;
            corner_light(&job.cells, levels, cell, neighbor, normal, corner, glow)
        });
        for vertex in face {
            let x = (vertex.position[u] - base[u]).clamp(0.0, 1.0);
            let y = (vertex.position[v] - base[v]).clamp(0.0, 1.0);
            let interpolate = |shift| {
                let [a, b, c, d] = samples.map(|level| ((level >> shift) & 63_u32) as f32);
                ((a + (b - a) * x) * (1.0 - y) + (c + (d - c) * x) * y).round() as u32
            };
            vertex.light_levels =
                ((samples[0] >> 12) << 12) | (interpolate(6) << 6) | interpolate(0);
            if outside.is_some() {
                vertex.light = face_shade(normal);
            }
        }
    }
}

fn pack_surface_light(flat: LightLevel, sky: u32, block: u32) -> u32 {
    // Six bits retain the quarter-level precision of four samples.
    (flat.packed() << 12) | (sky << 6) | block
}

fn cell_at(cells: &[Cell], position: [u32; 3]) -> Cell {
    cells[Halo::linearize(position) as usize]
}

fn offset_cell(position: [u32; 3], normal: [i32; 3]) -> [u32; 3] {
    std::array::from_fn(|axis| (position[axis] as i32 + normal[axis]) as u32)
}

fn fluid_corner_height(
    cells: &[Cell],
    [x, y, z]: [u32; 3],
    kind: FluidKind,
    finite_water: Option<&[u8]>,
) -> f32 {
    let mut total = 0.0;
    let mut weight_sum = 0.0;
    for dx in [x - 1, x] {
        for dz in [z - 1, z] {
            if cell_at(cells, [dx, y + 1, dz]).0.and_then(FluidKind::at) == Some(kind) {
                return 1.0;
            }
            let index = Halo::linearize([dx, y, dz]) as usize;
            if let Some(state) = cells[index].0 {
                let height = finite_water.map_or_else(
                    || kind.strength(state) as f32 / 9.0,
                    |depths| {
                        if FluidKind::at(state) == Some(kind) {
                            f32::from(depths[index]) / f32::from(WATER_CAPACITY)
                        } else {
                            0.0
                        }
                    },
                );
                if height > 0.0 {
                    let weight = if height >= 0.8 { 10.0 } else { 1.0 };
                    total += height * weight;
                    weight_sum += weight;
                } else if !content::is_solid(state) {
                    weight_sum += 1.0;
                }
            }
        }
    }
    if weight_sum > 0.0 {
        total / weight_sum
    } else {
        0.0
    }
}

const HORIZONTAL_FACES: [[i32; 3]; 4] = [[-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1]];

fn formed_geometry() -> &'static BTreeMap<BlockState, BTreeMap<[i32; 3], Vec<Vertex>>> {
    use glam::Vec3;
    static PIECES: OnceLock<BTreeMap<BlockState, BTreeMap<[i32; 3], Vec<Vertex>>>> =
        OnceLock::new();
    PIECES.get_or_init(|| {
        crate::visual_assets::FORMED_MODELS
            .iter()
            .map(|&(state, origin, bytes)| {
                let model: crate::block_model::BlockModel =
                    serde_json::from_slice(bytes).expect("validated formed model");
                debug_assert!(model.formed_cells().is_some());
                let vertices = block_model_geometry(model);
                let mut pieces: BTreeMap<[i32; 3], Vec<Vertex>> = BTreeMap::new();
                for face in vertices.chunks_exact(6) {
                    let first = Vec3::from(face[0].position);
                    let normal = (Vec3::from(face[1].position) - first)
                        .cross(Vec3::from(face[2].position) - first)
                        .normalize_or_zero()
                        .round()
                        .as_ivec3()
                        .to_array();
                    let (min, max) = face.iter().fold((first, first), |(min, max), vertex| {
                        let point = Vec3::from(vertex.position);
                        (min.min(point), max.max(point))
                    });
                    let cell = crate::block_model::formed_face_cell(
                        min.to_array(),
                        max.to_array(),
                        normal,
                    )
                    .expect("validated formed structure face fits its cell");
                    let local = std::array::from_fn(|axis| cell[axis] + origin[axis]);
                    let piece = pieces.entry(local).or_default();
                    piece.extend(face.iter().map(|vertex| Vertex {
                        position: std::array::from_fn(|axis| {
                            vertex.position[axis] - cell[axis] as f32
                        }),
                        ..*vertex
                    }));
                }
                (state, pieces)
            })
            .collect()
    })
}

fn add_formed_geometry(job: &Job, vertices: &mut Vec<Vertex>, models: &mut Vec<LitModel>) {
    let end = PADDING + SECTION_EDGE as u32;
    let origin = job.section.origin().0;
    for (&cell, part) in &job.formed_parts {
        if !cell.into_iter().all(|i| (PADDING..end).contains(&i)) {
            continue;
        }
        let Some(piece) = formed_geometry()
            .get(&part.controller)
            .and_then(|shape| shape.get(&part.local))
        else {
            continue;
        };
        let Some(layer) = crate::materials::formed_layer(part.palette) else {
            continue;
        };
        let base = std::array::from_fn::<_, 3, _>(|axis| {
            (origin[axis] + cell[axis] as i32 - PADDING as i32) as f32
        });
        let start = vertices.len();
        for face in piece.chunks_exact(6) {
            for vertex in face {
                let rotated = part.facing.rotate_in_cell(vertex.position);
                vertices.push(Vertex {
                    position: std::array::from_fn(|axis| base[axis] + rotated[axis]),
                    layer,
                    ..*vertex
                });
            }
        }
        models.push(LitModel {
            vertices: start..vertices.len(),
            cell,
            lighting: ModelLighting::Workshop,
        });
    }
}

fn add_special_geometry(
    job: &Job,
    output: &mut UnitQuadBuffer,
    vertices: &mut Vec<Vertex>,
    lit_models: &mut Vec<LitModel>,
) {
    let cells = &job.cells;
    let origin = job.section.origin().0;
    let end = PADDING + SECTION_EDGE as u32;
    for z in PADDING..end {
        for y in PADDING..end {
            for x in PADDING..end {
                let minimum = [x, y, z];
                if job.formed_parts.contains_key(&minimum) {
                    continue;
                }
                let state = cell_at(cells, minimum).0;
                if state.is_some_and(engine_core::farmstead::transmission::part) {
                    // Motion is driven by the same active group as the machines.
                    continue;
                }
                if let Some(special) = state.filter(|&block| {
                    content::is_flower(block)
                        || content::is_sapling(block)
                        || content::is_clay_blank(block)
                        || content::is_large_grain_jar(block)
                        || engine_core::large_kiln::bellows_facing(block).is_some()
                        || content::is_cutting_board(block)
                        || content::carcass_item(block).is_some()
                        || content::is_butcher_rack(block)
                        || content::livestock_fixture(block).is_some()
                        || content::is_chicken_nest(block)
                        || content::oriented_farm_model(block).is_some()
                        || engine_core::farmstead::breeding::is_controller(block)
                        || matches!(
                            block,
                            content::WOODEN_WATERWHEEL | content::WOODEN_WATERWHEEL_Z
                        )
                        || engine_core::shelter::is_part(block)
                        || engine_core::lamp::is_lamp(block)
                        || content::placed_cup_item(block).is_some()
                        || engine_core::fence::is_fence(block)
                        || content::straw_bed(block).is_some()
                        || content::is_campfire(block)
                        || engine_core::kitchen::is_kitchen(block)
                        || engine_core::kitchen::Fixture::decode(block).is_some()
                        || content::kiln_core(block).is_some()
                        || content::brick_charcoal_pit(block).is_some()
                        || content::large_kiln_core(block).is_some()
                        || engine_core::oven::facing(block).is_some()
                        || content::is_brick_mold(block)
                        || content::brick_dryer_core(block).is_some()
                        || charcoal_geometry_present(block)
                        || block == content::CERAMIC_JAR
                        || crop_stage_for_block(block).is_some()
                        || matches!(
                            block,
                            FIRE | WILD_GRASS
                                | content::FARM_TABLE
                                | content::STONE_MORTAR
                                | content::DRYING_RACK
                                | content::TANNING_VAT
                                | content::SIEVE_FRAME
                                | content::SIEVE
                                | FERN
                                | BUSH
                                | SEAGRASS
                                | RIVER_GRASS
                                | content::KELP
                                | SEA_PICKLE
                                | TORCH
                                | GLASS_PANE
                                | HOPPER
                                | CROP
                                | YOUNG_CROP
                                | RIPE_CROP
                        )
                }) {
                    let position = BlockPosition(std::array::from_fn(|axis| {
                        origin[axis] + minimum[axis] as i32 - PADDING as i32
                    }));
                    let base = position.0.map(|coordinate| coordinate as f32);
                    let first_vertex = vertices.len();
                    match special {
                        FIRE => {
                            if let Some(shape) = FireShape::from_neighbors(|side| {
                                cell_at(cells, offset_cell(minimum, side)).0
                            }) {
                                fire_geometry(vertices, base, shape);
                            }
                        }
                        GLASS_PANE => pane(vertices, cells, minimum, base),
                        content::SIEVE_FRAME | content::SIEVE => {
                            vertices.extend(sieve_model(special).iter().map(|vertex| Vertex {
                                position: std::array::from_fn(|i| vertex.position[i] + base[i]),
                                ..*vertex
                            }));
                        }
                        content::FARM_TABLE => {
                            vertices.extend(farm_table_model().iter().map(|vertex| Vertex {
                                position: std::array::from_fn(|i| vertex.position[i] + base[i]),
                                ..*vertex
                            }));
                        }
                        state if let Some((model, facing)) = content::livestock_fixture(state) => {
                            vertices.extend(livestock_fixture_model(model).iter().map(|vertex| {
                                let rotated = facing.rotate_in_cell(vertex.position);
                                Vertex {
                                    position: std::array::from_fn(|i| base[i] + rotated[i]),
                                    ..*vertex
                                }
                            }));
                            if let Some(&contents) = job.trough_contents.get(&position) {
                                trough_contents_geometry(vertices, base, facing, contents);
                            }
                        }
                        content::TANNING_VAT => {
                            vertices.extend(livestock_fixture_model(special).iter().map(
                                |vertex| Vertex {
                                    position: std::array::from_fn(|i| base[i] + vertex.position[i]),
                                    ..*vertex
                                },
                            ));
                        }
                        content::DRYING_RACK => {
                            drying_rack_geometry(
                                vertices,
                                base,
                                job.drying_contents.get(&position).copied(),
                                &job.mounted_items,
                            );
                        }
                        content::STONE_MORTAR => {
                            vertices.extend(stone_mortar_model().iter().map(|vertex| Vertex {
                                position: std::array::from_fn(|i| vertex.position[i] + base[i]),
                                ..*vertex
                            }));
                        }
                        content::WOOD_FENCE => {
                            let connections = engine_core::fence::DIRECTIONS
                                .map(|side| cell_at(cells, offset_cell(minimum, side)).0);
                            fence_geometry(vertices, base, connections);
                        }
                        block if engine_core::fence::Gate::at(block).is_some() => {
                            let gate = engine_core::fence::Gate::at(block).expect("gate block");
                            vertices.extend(gate_model(gate.open).iter().map(|vertex| {
                                let [mut x, y, mut z] = vertex.position;
                                if gate.along_z {
                                    (x, z) = (1.0 - z, x);
                                }
                                Vertex {
                                    position: [base[0] + x, base[1] + y, base[2] + z],
                                    ..*vertex
                                }
                            }));
                        }
                        block
                            if let Some(lamp) = engine_core::lamp::LampState::for_block(block) =>
                        {
                            oil_lamp_geometry(vertices, base, lamp);
                        }
                        block if engine_core::shelter::is_part(block) => {
                            shelter_geometry(vertices, base, block);
                        }
                        content::WOODEN_WATERWHEEL | content::WOODEN_WATERWHEEL_Z => {
                            waterwheel_geometry(
                                vertices,
                                base,
                                special == content::WOODEN_WATERWHEEL_Z,
                            );
                        }
                        block if engine_core::farmstead::breeding::is_controller(block) => {
                            let (canonical, vertices_for_table) = research_table_model(block);
                            vertices.extend(vertices_for_table.iter().map(|vertex| {
                                let [x, y, z] = vertex.position;
                                let (x, z) = match block - canonical {
                                    1 => (1.0 - z, x),
                                    2 => (1.0 - x, 1.0 - z),
                                    3 => (z, 1.0 - x),
                                    _ => (x, z),
                                };
                                Vertex {
                                    position: [base[0] + x, base[1] + y, base[2] + z],
                                    ..*vertex
                                }
                            }));
                        }
                        block if content::oriented_farm_model(block).is_some() => {
                            static CABINET: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static CELLAR_SHELF: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static BENCH: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static AXLE: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static MILL: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static THRESHER: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static WINNOWER: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static LOOM: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static PRESS: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static FILTERED_PRESS: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static TANK: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static FLUME: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static PIPE: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static VALVE: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static OPEN_VALVE: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static SPRINKLER: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static ROOT_WATER_OUTLET: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static TIMBER: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static WIDE_PIPE: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static JUNCTION: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static OUTLET: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static MERGER: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static DAM_GATE: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static FIELD_HEATER: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static FIELD_HEATER_LIT: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static MIXER: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static COMPOST_BIN: OnceLock<Vec<Vertex>> = OnceLock::new();
                            static VAT: OnceLock<Vec<Vertex>> = OnceLock::new();
                            let state = content::oriented_farm_model(block).unwrap();
                            let cache = match state {
                                content::GRAIN_CABINET => &CABINET,
                                content::CELLAR_SHELF => &CELLAR_SHELF,
                                content::SHORT_AXLE => &AXLE,
                                content::WATER_MILL => &MILL,
                                content::WATER_THRESHER => &THRESHER,
                                content::SEED_WINNOWER => &WINNOWER,
                                content::WOODEN_LOOM => &LOOM,
                                content::WOODEN_PRESS => &PRESS,
                                content::WOODEN_PRESS_FILTERED => &FILTERED_PRESS,
                                content::WOODEN_WATER_TANK => &TANK,
                                content::WOODEN_FLUME => &FLUME,
                                content::WOODEN_WATER_PIPE => &PIPE,
                                content::WOODEN_WATER_VALVE
                                    if block >= content::WOODEN_WATER_VALVE_OPEN =>
                                {
                                    &OPEN_VALVE
                                }
                                content::WOODEN_WATER_VALVE => &VALVE,
                                content::WOODEN_SPRINKLER => &SPRINKLER,
                                content::ROOT_WATER_OUTLET => &ROOT_WATER_OUTLET,
                                content::WOOD_TIMBER_MACHINE => &TIMBER,
                                content::WIDE_WATER_PIPE => &WIDE_PIPE,
                                content::WOODEN_WATER_JUNCTION => &JUNCTION,
                                content::DAM_OUTLET => &OUTLET,
                                content::WOODEN_WATER_MERGER => &MERGER,
                                content::WOODEN_DAM_GATE => &DAM_GATE,
                                content::FIELD_HEATER => &FIELD_HEATER,
                                content::FIELD_HEATER_LIT => &FIELD_HEATER_LIT,
                                content::WATER_MIXER => &MIXER,
                                content::COMPOST_BIN => &COMPOST_BIN,
                                content::FERTILIZER_VAT => &VAT,
                                _ => &BENCH,
                            };
                            let model = cache.get_or_init(|| {
                                let layer = surface_layer(state, [0, 1, 0], false);
                                if matches!(
                                    block,
                                    content::WOODEN_WATER_VALVE_OPEN
                                        | content::WOODEN_WATER_VALVE_OPEN_Z
                                ) {
                                    let mut model = vessel_geometry(visual_str!(
                                        "models/t1/first_route/wooden_water_valve/open.json"
                                    ));
                                    for vertex in &mut model {
                                        vertex.layer = layer;
                                    }
                                    return model;
                                }
                                let [min, max] = if engine_core::cellar::is_shelf(state) {
                                    engine_core::cellar::shelf_bounds(state)
                                } else {
                                    [[0.0; 3], [1.0; 3]]
                                };
                                bound_model_or_box(state, layer, min, max)
                            });
                            let mut facing = block - state;
                            if state == content::WOODEN_WATER_VALVE {
                                facing %= 2;
                            }
                            vertices.extend(model.iter().map(|vertex| {
                                let [mut x, mut y, z] = vertex.position;
                                let upright_pipe = matches!(
                                    block,
                                    content::WOODEN_WATER_PIPE_Y | content::WIDE_WATER_PIPE_Y
                                );
                                if upright_pipe {
                                    (x, y) = (15.0 / 16.0 - y, x);
                                }
                                let (x, z) = match facing {
                                    1 => (1.0 - z, x),
                                    2 if !upright_pipe => (1.0 - x, 1.0 - z),
                                    3 => (z, 1.0 - x),
                                    _ => (x, z),
                                };
                                Vertex {
                                    position: [base[0] + x, base[1] + y, base[2] + z],
                                    ..*vertex
                                }
                            }));
                        }
                        content::CHICKEN_NEST | content::CHICKEN_NEST_WITH_EGG => {
                            static NEST: OnceLock<Vec<Vertex>> = OnceLock::new();
                            let nest = NEST.get_or_init(|| {
                                let state = content::CHICKEN_NEST;
                                let [min, max] = content::CHICKEN_NEST_BOUNDS;
                                bound_model_or_box(
                                    state,
                                    surface_layer(state, [0, 1, 0], false),
                                    min,
                                    max,
                                )
                            });
                            vertices.extend(nest.iter().map(|vertex| Vertex {
                                position: std::array::from_fn(|axis| {
                                    vertex.position[axis] + base[axis]
                                }),
                                ..*vertex
                            }));
                        }
                        block if let Some((part, facing)) = content::butcher_rack_part(block) => {
                            vertices.extend(butcher_rack_model(part).iter().map(|vertex| {
                                let rotated = facing.rotate_in_cell(vertex.position);
                                Vertex {
                                    position: std::array::from_fn(|i| rotated[i] + base[i]),
                                    ..*vertex
                                }
                            }));
                        }
                        block if content::carcass_item(block).is_some() => {
                            vertices.extend(carcass_model(block).iter().map(|vertex| Vertex {
                                position: std::array::from_fn(|i| vertex.position[i] + base[i]),
                                ..*vertex
                            }));
                        }
                        block if content::is_cutting_board(block) => {
                            cutting_board_geometry(vertices, base, block, &job.mounted_items);
                        }
                        block if content::placed_cup_item(block).is_some() => {
                            vertices.extend(placed_cup_model(special).iter().map(|vertex| {
                                Vertex {
                                    position: std::array::from_fn(|i| vertex.position[i] + base[i]),
                                    ..*vertex
                                }
                            }));
                        }
                        block if engine_core::kitchen::is_kitchen(block) => {
                            if let Some((engine_core::kitchen::Part::Table, facing)) =
                                engine_core::kitchen::Part::decode(block)
                            {
                                let drawer =
                                    cell_at(cells, offset_cell(minimum, facing.rotate([1, 0, 0])))
                                        .0;
                                if let Some((
                                    engine_core::kitchen::Part::Drawer { open },
                                    drawer_facing,
                                )) = drawer.and_then(engine_core::kitchen::Part::decode)
                                    && drawer_facing == facing
                                {
                                    kitchen_geometry(vertices, base, facing, open);
                                }
                            }
                        }
                        block if content::is_stone_stove(block) => {
                            stone_stove_geometry(
                                vertices,
                                base,
                                block,
                                job.cooking_pots.get(&position).copied(),
                            );
                        }
                        block if content::is_campfire(block) => {
                            campfire_geometry(
                                vertices,
                                base,
                                block,
                                job.cooking_pots.get(&position).copied(),
                            );
                            if let Some(&display) = job.camp_rack.get(&position) {
                                camp_rack_geometry(vertices, base, display, &job.mounted_items);
                            }
                        }
                        block if let Some((phase, direction)) = content::kiln_core(block) => {
                            lit_models.push(add_recessed_model(
                                vertices,
                                kiln_core_model(phase),
                                base,
                                minimum,
                                engine_core::HorizontalFacing::ALL[direction],
                                lighting::emission(block, false),
                            ));
                        }
                        block if content::is_brick_mold(block) => {
                            vertices.extend(brick_mold_model(block).iter().map(|vertex| Vertex {
                                position: std::array::from_fn(|axis| {
                                    base[axis] + vertex.position[axis]
                                }),
                                ..*vertex
                            }));
                        }
                        block if let Some((phase, facing)) = content::brick_dryer_core(block) => {
                            lit_models.push(add_recessed_model(
                                vertices,
                                brick_dryer_model(phase),
                                base,
                                minimum,
                                facing,
                                lighting::emission(block, false),
                            ));
                            if phase != content::BRICK_DRYER_CORE {
                                let filled = if phase == content::BRICK_DRYER_CORE_DRY {
                                    content::BRICK_MOLD_DRY
                                } else {
                                    content::BRICK_MOLD_WET
                                };
                                let [x, y, z] = base;
                                lit_models.push(add_recessed_model(
                                    vertices,
                                    brick_mold_model(filled + 3),
                                    [x, y + 7.0 / 16.0, z],
                                    minimum,
                                    facing,
                                    lighting::emission(block, false),
                                ));
                            }
                        }
                        block if let Some((facing, lit)) = engine_core::oven::facing(block) => {
                            lit_models.push(add_recessed_model(
                                vertices,
                                brick_oven_model(lit),
                                base,
                                minimum,
                                facing,
                                lighting::emission(block, false),
                            ));
                        }
                        block if let Some((phase, facing)) = content::large_kiln_core(block) => {
                            lit_models.push(add_recessed_model(
                                vertices,
                                large_kiln_core_model(phase),
                                base,
                                minimum,
                                facing,
                                lighting::emission(block, false),
                            ));
                        }
                        block if let Some((phase, facing)) = content::brick_charcoal_pit(block) => {
                            lit_models.push(add_recessed_model(
                                vertices,
                                brick_charcoal_pit_model(phase),
                                base,
                                minimum,
                                facing,
                                lighting::emission(block, false),
                            ));
                        }
                        block if charcoal_geometry_present(block) => {
                            charcoal_geometry(vertices, base, block)
                        }
                        block if content::straw_bed(block).is_some() => {
                            let start = vertices.len();
                            straw_bed_geometry(vertices, base, block);
                            lit_models.push(LitModel {
                                vertices: start..vertices.len(),
                                cell: minimum,
                                lighting: ModelLighting::Bed,
                            });
                        }
                        content::WOODEN_BELLOWS..=content::WOODEN_BELLOWS_WEST => {
                            let facing = engine_core::large_kiln::bellows_facing(special)
                                .expect("bellows facing");
                            let layer = crate::materials::face_layer(special, 0);
                            vertices.extend(bellows_base().iter().map(|vertex| {
                                Vertex {
                                    position: bellows_position(
                                        glam::Vec3::from(vertex.position),
                                        base,
                                        facing,
                                    )
                                    .to_array(),
                                    layer,
                                    ..*vertex
                                }
                            }));
                        }
                        content::WET_GRAIN_JAR
                        | content::DRY_GRAIN_JAR
                        | content::LARGE_GRAIN_JAR
                        | content::LARGE_GRAIN_JAR_OPEN => {
                            let start = vertices.len();
                            grain_jar_geometry(vertices, base, special);
                            if content::is_large_grain_jar(special) {
                                lit_models.push(LitModel {
                                    vertices: start..vertices.len(),
                                    cell: minimum,
                                    lighting: ModelLighting::Recessed {
                                        front: [0, 1, 0],
                                        emission: 0,
                                    },
                                });
                            }
                        }
                        block if engine_core::kitchen::Fixture::decode(block).is_some() => {
                            let (kind, facing) =
                                engine_core::kitchen::Fixture::decode(block).unwrap();
                            let canonical = kind.state(engine_core::HorizontalFacing::North);
                            let layer = crate::materials::face_layer(canonical, 0);
                            let mut model = bound_model_or_box(
                                canonical,
                                layer,
                                [0.0; 3],
                                [1.0, kind.height(), 1.0],
                            );
                            if kind == engine_core::kitchen::Fixture::Steamer {
                                for v in &mut model {
                                    v.position[1] += 5. / 16.;
                                }
                            }
                            if kind == engine_core::kitchen::Fixture::SpiceRack
                                && let Some(shelves) = job.spice_shelves.get(&position)
                            {
                                kitchen_surface::append_spices(&mut model, layer, shelves);
                            }
                            if let Some(&slots) = job.kitchen_miniatures.get(&position) {
                                let top = mesh_bounds(&model)[1][1];
                                kitchen_surface::exhibit(&mut model, slots, layer, top);
                            }
                            if let Some(&stack) = job.kitchen_surface_items.get(&position) {
                                let top = mesh_bounds(&model)[1][1];
                                kitchen_surface::append(
                                    &mut model,
                                    stack,
                                    layer,
                                    top,
                                    &job.mounted_items,
                                );
                            }
                            vertices.extend(model.into_iter().map(|mut vertex| {
                                let [x, y, z] = vertex.position;
                                let [x, y, z] = match facing {
                                    engine_core::HorizontalFacing::North => [x, y, z],
                                    engine_core::HorizontalFacing::East => [1.0 - z, y, x],
                                    engine_core::HorizontalFacing::South => [1.0 - x, y, 1.0 - z],
                                    engine_core::HorizontalFacing::West => [z, y, 1.0 - x],
                                };
                                vertex.position = [base[0] + x, base[1] + y, base[2] + z];
                                vertex
                            }));
                        }
                        block if content::is_clay_blank(block) || block == content::CERAMIC_JAR => {
                            clay_blank(vertices, base, block)
                        }
                        HOPPER => hopper(
                            vertices,
                            base,
                            job.hopper_outlets
                                .get(&position)
                                .copied()
                                .unwrap_or([0, -1, 0]),
                        ),
                        content::WILD_WATERMELON => melon_crop(vertices, base, 7),
                        _ if engine_core::is_wild_crop(special) => {
                            crossed_quads(vertices, base, special)
                        }
                        _ if crop_stage_for_block(special).is_some() => {
                            let farmland = cell_at(cells, offset_cell(minimum, [0, -1, 0]))
                                .0
                                .is_some_and(content::is_farmland);
                            let stage = job
                                .crop_stages
                                .get(&position)
                                .copied()
                                .or_else(|| content::default_crop_stage(special))
                                .expect("crop state has a stage");
                            let (kind, _) = crop_stage_for_block(special).expect("crop block");
                            crop(vertices, base, kind, stage, farmland);
                        }
                        _ => {
                            let start = vertices.len();
                            crossed_quads(vertices, base, special);
                            let season = if content::is_flower(special) {
                                3 << 20
                            } else if matches!(special, WILD_GRASS | FERN | BUSH) {
                                1 << 20
                            } else {
                                0
                            };
                            for vertex in &mut vertices[start..] {
                                vertex.light_levels |= season;
                            }
                        }
                    }
                    // A kitchen tool can sit wholly inside an opaque voxel or
                    // extend into the cell above it (pot, steamer, attachments).
                    // Like the counter, sample the exposed side of each face.
                    let kitchen_fixture = engine_core::kitchen::Fixture::decode(special).is_some();
                    if vertices.len() != first_vertex
                        && (kitchen_fixture
                            || lighting::blocks_light(special)
                                && (content::oriented_farm_model(special).is_some()
                                    || engine_core::farmstead::breeding::is_controller(special)
                                    || engine_core::kitchen::is_kitchen(special)
                                    || content::is_stone_stove(special)))
                    {
                        lit_models.push(LitModel {
                            vertices: first_vertex..vertices.len(),
                            cell: minimum,
                            lighting: ModelLighting::Workshop,
                        });
                    }
                }
                let liquid = state.and_then(FluidKind::at);
                if liquid.is_none()
                    && !state.is_some_and(content::is_farmland)
                    && !state.is_some_and(content::is_leaves)
                {
                    continue;
                }
                // The generic mesher omits interfaces between all translucent cells.
                for (face, group) in RIGHT_HANDED_Y_UP_CONFIG
                    .faces
                    .iter()
                    .zip(&mut output.groups)
                {
                    let normal = face.signed_normal().to_array();
                    let neighbor = offset_cell(minimum, normal);
                    let adjacent = cell_at(cells, neighbor);
                    let visible = adjacent.get_visibility() == VoxelVisibility::Translucent
                        && if let Some(kind) = liquid {
                            adjacent.0.and_then(FluidKind::at) != Some(kind)
                        } else if state.is_some_and(content::is_farmland) {
                            normal[1] == 0 && adjacent.0.and_then(FluidKind::at).is_some()
                        } else {
                            leafy_interface(cells, minimum, neighbor, normal)
                        };
                    if visible {
                        group.push(UnorientedUnitQuad { minimum });
                    }
                }
            }
        }
    }
}

fn leafy_interface(cells: &[Cell], cell: [u32; 3], neighbor: [u32; 3], normal: [i32; 3]) -> bool {
    if !cell_at(cells, neighbor).0.is_some_and(content::is_leaves) {
        return true;
    }
    // Keep inner cutout faces near an opening and cull faces fully buried in the canopy.
    (0..3).filter(|&axis| normal[axis] == 0).any(|axis| {
        [-1, 1].into_iter().any(|sign| {
            let mut tangent = [0; 3];
            tangent[axis] = sign;
            [cell, neighbor].into_iter().any(|p| {
                !cell_at(cells, offset_cell(p, tangent))
                    .0
                    .is_some_and(content::is_leaves)
            })
        })
    })
}

fn pane(vertices: &mut Vec<Vertex>, cells: &[Cell], cell: [u32; 3], base: [f32; 3]) {
    let connects = |cell, side| {
        cell_at(cells, offset_cell(cell, side))
            .0
            .is_some_and(|state| {
                state == GLASS_PANE
                    || (content::is_solid(state)
                        && FluidKind::at(state).is_none()
                        && !matches!(state, HOPPER | STONE_BOUND_CHEST | content::WOODEN_BOX)
                        && !content::is_leaves(state)
                        && content::vertical_bounds(state)[1] == 1.0)
            })
    };
    let join = HORIZONTAL_FACES.map(|side| connects(cell, side));
    let vertical = |side, arm: Option<usize>| {
        let other = offset_cell(cell, side);
        cell_at(cells, other).0 == Some(GLASS_PANE)
            && arm.is_none_or(|index: usize| connects(other, HORIZONTAL_FACES[index]))
    };
    let layer = |normal| surface_layer(GLASS_PANE, normal, false);
    let lo = 0.43;
    let hi = 0.57;
    let core_min = [lo, 0.0, lo];
    let core_max = [hi, 1.0, hi];
    let first = vertices.len();
    box_at(
        vertices,
        base,
        core_min,
        core_max,
        |normal| {
            if normal[1] != 0 {
                !vertical(normal, None)
            } else {
                !join[HORIZONTAL_FACES
                    .iter()
                    .position(|side| *side == normal)
                    .unwrap()]
            }
        },
        layer,
    );
    for (index, side) in HORIZONTAL_FACES.into_iter().enumerate() {
        if !join[index] {
            continue;
        }
        let axis = if side[0] != 0 { 0 } else { 2 };
        let mut min = core_min;
        let mut max = core_max;
        if side[axis] < 0 {
            min[axis] = 0.0;
            max[axis] = lo;
        } else {
            min[axis] = hi;
            max[axis] = 1.0;
        }
        box_at(
            vertices,
            base,
            min,
            max,
            |normal| normal[axis] == 0 && (normal[1] == 0 || !vertical(normal, Some(index))),
            layer,
        );
    }
    // Every arm samples from the block coordinate frame, so borders do not repeat at the post.
    for face in vertices[first..].chunks_exact_mut(6) {
        let axis = (0..3)
            .find(|&axis| {
                face.iter()
                    .all(|v| v.position[axis] == face[0].position[axis])
            })
            .unwrap();
        for vertex in face {
            let [x, y, z] = std::array::from_fn(|index| vertex.position[index] - base[index]);
            vertex.uv = match axis {
                0 => [z, 1.0 - y],
                1 => [x, z],
                _ => [x, 1.0 - y],
            };
        }
    }
}

fn hopper(vertices: &mut Vec<Vertex>, base: [f32; 3], outlet: [i32; 3]) {
    let first = vertices.len();
    let top = surface_layer(HOPPER, [0, 1, 0], false);
    let side = surface_layer(HOPPER, [0, 0, 1], false);
    let interior = surface_layer(HOPPER, [0, -1, 0], false);
    let quarter_turn = outlet[0] != 0;
    const NORMALS: [[i32; 3]; 6] = [
        [-1, 0, 0],
        [1, 0, 0],
        [0, -1, 0],
        [0, 1, 0],
        [0, 0, -1],
        [0, 0, 1],
    ];
    let (outlet_min, outlet_max, attachment) = if outlet[1] == 0 {
        ([6, 4, 0], [10, 8, 4], [0, 0, 1])
    } else {
        ([6, 0, 6], [10, 4, 10], [0, 1, 0])
    };
    let parts = [
        (
            [0, 10, 0],
            [16, 11, 16],
            [true; 6],
            [side, side, interior, interior, side, side],
        ),
        (
            [0, 11, 0],
            [2, 16, 16],
            [true, true, false, true, true, true],
            [side, side, side, top, side, side],
        ),
        (
            [14, 11, 0],
            [16, 16, 16],
            [true, true, false, true, true, true],
            [side, side, side, top, side, side],
        ),
        (
            [2, 11, 0],
            [14, 16, 2],
            [false, false, false, true, true, true],
            [side, side, side, top, side, side],
        ),
        (
            [2, 11, 14],
            [14, 16, 16],
            [false, false, false, true, true, true],
            [side, side, side, top, side, side],
        ),
        (
            [4, 4, 4],
            [12, 10, 12],
            [true, true, true, false, true, true],
            [side, side, interior, side, side, side],
        ),
        (
            outlet_min,
            outlet_max,
            NORMALS.map(|normal| normal != attachment),
            [side, side, interior, side, side, side],
        ),
    ];
    for (min, max, visible, tiles) in parts {
        let index = |normal| {
            NORMALS
                .iter()
                .position(|&v| v == normal)
                .expect("a cuboid face")
        };
        let part = vertices.len();
        cuboid(
            vertices,
            min.map(|pixel| pixel as f32 / 16.0),
            max.map(|pixel| pixel as f32 / 16.0),
            |normal| visible[index(normal)],
            |normal| tiles[index(normal)],
        );
        let normals = RIGHT_HANDED_Y_UP_CONFIG
            .faces
            .iter()
            .map(|face| face.signed_normal().to_array())
            .filter(|&normal| visible[index(normal)]);
        for (face, normal) in vertices[part..].chunks_exact_mut(6).zip(normals) {
            // Brightness follows the world-facing normal after the model is turned.
            let light = match normal[1] {
                1 => 1.0,
                -1 => 0.5,
                _ if (normal[0] != 0) ^ quarter_turn => 0.6,
                _ => 0.8,
            };
            for vertex in face {
                let [x, y, z] = vertex.position;
                vertex.light = light;
                vertex.uv = match normal {
                    [-1, 0, 0] => [z, 1.0 - y],
                    [1, 0, 0] => [1.0 - z, 1.0 - y],
                    [0, -1, 0] => [x, 1.0 - z],
                    [0, 1, 0] => [x, z],
                    [0, 0, -1] => [1.0 - x, 1.0 - y],
                    _ => [x, 1.0 - y],
                };
            }
        }
    }
    for vertex in &mut vertices[first..] {
        let [x, y, z] = vertex.position;
        let turned = match outlet {
            [1, 0, 0] => [1.0 - z, y, x],
            [0, 0, 1] => [1.0 - x, y, 1.0 - z],
            [-1, 0, 0] => [z, y, 1.0 - x],
            _ => vertex.position,
        };
        vertex.position = std::array::from_fn(|i| turned[i] + base[i]);
    }
}

fn box_at(
    vertices: &mut Vec<Vertex>,
    base: [f32; 3],
    min: [f32; 3],
    max: [f32; 3],
    mask: impl Fn([i32; 3]) -> bool,
    layer: impl Fn([i32; 3]) -> u32,
) {
    cuboid(
        vertices,
        std::array::from_fn(|axis| base[axis] + min[axis]),
        std::array::from_fn(|axis| base[axis] + max[axis]),
        mask,
        layer,
    );
}

fn crop(
    vertices: &mut Vec<Vertex>,
    [x, y, z]: [f32; 3],
    kind: CropKind,
    stage: u8,
    farmland: bool,
) {
    let y = y - if farmland { 1.0 / 16.0 } else { 0.0 };
    let layer = crop_layer(kind, stage);
    if kind == CropKind::Watermelon {
        melon_crop(vertices, [x, y, z], stage);
        return;
    }
    if kind == CropKind::WhiteMushroom {
        let height = 0.32 + 0.44 * f32::from(stage) / 7.0;
        for (start, end) in [(0.17, 0.83), (0.83, 0.17)] {
            plant_plane(
                vertices,
                [x + 0.17, z + start],
                [x + 0.83, z + end],
                y,
                height,
                layer,
            );
        }
        return;
    }
    for offset in [0.24, 0.74] {
        for (start, end) in [
            ([x, z + offset], [x + 1.0, z + offset]),
            ([x + offset, z], [x + offset, z + 1.0]),
        ] {
            plant_plane(vertices, start, end, y, 1.0, layer);
        }
    }
}

fn melon_crop(vertices: &mut Vec<Vertex>, [x, y, z]: [f32; 3], stage: u8) {
    let reach = 0.15 + f32::from(stage) * 0.047;
    let end = z + 0.50 + reach;
    let root = z + 0.50 - reach;
    cutout_plane(
        vertices,
        [
            [x + 0.50 - reach, y + 0.04, end],
            [x + 0.50 + reach, y + 0.09, end],
            [x + 0.50 - reach, y + 0.12, root],
            [x + 0.50 + reach, y + 0.05, root],
        ],
        MELON_VINE,
    );
    if stage < 7 {
        return;
    }
    // Low shoulders and a narrower base give the fruit a stepped outline.
    for (bottom, top, radius) in [(0.0, 0.08, 0.15), (0.08, 0.27, 0.22), (0.27, 0.36, 0.17)] {
        cuboid(
            vertices,
            [x + 0.69 - radius, y + bottom, z + 0.67 - radius],
            [x + 0.69 + radius, y + top, z + 0.67 + radius],
            |normal| normal[1] >= 0,
            |normal| {
                let face = if normal[1] == 0 { -1 } else { 1 };
                surface_layer(content::RIPE_WATERMELON, [0, face, 0], false)
            },
        );
    }
}

fn plant_plane(
    vertices: &mut Vec<Vertex>,
    [x, z]: [f32; 2],
    [ex, ez]: [f32; 2],
    y: f32,
    height: f32,
    layer: u32,
) {
    cutout_plane(
        vertices,
        [
            [x, y, z],
            [ex, y, ez],
            [x, y + height, z],
            [ex, y + height, ez],
        ],
        layer,
    );
}

fn cutout_plane(vertices: &mut Vec<Vertex>, positions: [[f32; 3]; 4], layer: u32) {
    let uv = [[0.0, 1.0], [1.0, 1.0], [0.0, 0.0], [1.0, 0.0]];
    for index in [0, 1, 2, 2, 1, 3, 0, 2, 1, 2, 3, 1] {
        vertices.push(Vertex {
            position: positions[index],
            light: 1.0,
            uv: uv[index],
            layer,
            light_levels: 0,
        });
    }
}

pub fn ripe_apple(
    vertices: &mut Vec<crate::actor::ActorVertex>,
    at: BlockPosition,
    lighting: impl FnOnce([f32; 3]) -> f32,
) {
    let [x, y, z] = at.0.map(|block| block as f32);
    let [[xl, yl, zl], [xh, yh, zh]] = engine_core::forestry::HANGING_APPLE_BOUNDS;
    let tile = crate::materials::face_layer(content::APPLE_FRUIT_SITE, 0);
    let shade = lighting([x + 0.5, y + yl * 0.5, z + 0.5]);
    let uv = [[0.0, 1.0], [1.0, 1.0], [0.0, 0.0], [1.0, 0.0]];
    for [[ax, az], [bx, bz]] in [[[xl, zl], [xh, zh]], [[xl, zh], [xh, zl]]] {
        let points = [
            [x + ax, y + yl, z + az],
            [x + bx, y + yl, z + bz],
            [x + ax, y + yh, z + az],
            [x + bx, y + yh, z + bz],
        ];
        for index in [0, 1, 2, 2, 1, 3, 0, 2, 1, 2, 3, 1] {
            let [x, y, z] = points[index];
            vertices.push(crate::actor::ActorVertex {
                position: [x, y, z, 1.0],
                color: [shade, shade, shade, 1.0],
                uv: uv[index],
                tile,
            });
        }
    }
}

fn crossed_quads(vertices: &mut Vec<Vertex>, [x, y, z]: [f32; 3], state: u32) {
    let height = match state {
        TORCH => 0.75,
        SEA_PICKLE => 0.45,
        _ if content::is_flower(state) || content::is_sapling(state) => 0.85,
        _ => 0.8,
    };
    let layer = surface_layer(state, [0, 0, 1], false);
    for (start, end) in [(0.1, 0.9), (0.9, 0.1)] {
        plant_plane(
            vertices,
            [x + 0.1, z + start],
            [x + 0.9, z + end],
            y,
            height,
            layer,
        );
    }
}

fn fire_geometry(vertices: &mut Vec<Vertex>, base: [f32; 3], shape: FireShape) {
    use glam::Vec3;

    let center = Vec3::from(base) + Vec3::new(0.5, 0.0, 0.5);
    let layer = surface_layer(FIRE, [0, 0, 1], false);
    let mut panel = |[nx, _, nz]: [i32; 3], root: [f32; 2], tip: [f32; 2]| {
        let normal = Vec3::new(nx as f32, 0.0, nz as f32);
        let span = Vec3::new(-nz as f32, 0.0, nx as f32) * 0.5;
        let root = center + normal * root[0] + Vec3::Y * root[1];
        let tip = center + normal * tip[0] + Vec3::Y * tip[1];
        cutout_plane(
            vertices,
            [root - span, root + span, tip - span, tip + span].map(|point| point.to_array()),
            layer,
        );
    };
    for face in shape.attached_faces() {
        match face[1] {
            0 => panel(face, [0.499, 0.0], [0.499, 1.4]),
            -1 => {
                for side in HORIZONTAL_FACES {
                    panel(side, [0.39, 0.0], [0.12, 1.4]);
                }
            }
            _ => {
                for side in HORIZONTAL_FACES {
                    panel(side, [0.499, 0.999], [-0.499, 0.586]);
                }
            }
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct EntityInstance {
    center: [f32; 3],
    extent: [f32; 3],
    layers: [u32; 4],
    phase: f32,
    sprite: u32,
    turn: [f32; 2],
    tilt: [f32; 2],
    illumination: u32,
}

impl EntityInstance {
    pub(crate) fn position(self) -> [f32; 3] {
        self.center
    }

    pub(crate) fn block_model_transform(self) -> glam::Mat4 {
        glam::Mat4::from_translation(glam::Vec3::from(self.center))
            * glam::Mat4::from_rotation_y(self.turn[1].atan2(self.turn[0]))
            * glam::Mat4::from_scale(glam::Vec3::from(self.extent))
    }
}

pub struct MiningParticle {
    center: glam::Vec3,
    previous: glam::Vec3,
    velocity: glam::Vec3,
    remaining: u8,
    edge: f32,
    layer: u32,
    texture_origin: [f32; 2],
}

impl MiningParticle {
    pub const LIMIT: usize = 1_024;

    pub fn emit(
        particles: &mut Vec<Self>,
        hit: RayHit,
        state: BlockState,
        tick: u64,
        broken: bool,
    ) {
        use glam::Vec3;

        if state == FIRE || particles.len() >= Self::LIMIT {
            return;
        }
        let [x, y, z] = hit.block.0;
        let mut seed = (tick as u32
            ^ (x as u32).wrapping_mul(0x9e37_79b9)
            ^ (y as u32).wrapping_mul(0x85eb_ca6b)
            ^ (z as u32).wrapping_mul(0xc2b2_ae35))
        .max(1);
        let origin = Vec3::new(x as f32, y as f32, z as f32);
        let [min, max] = hit.selection.map(Vec3::from);
        let extent = max - min;
        let layer = surface_layer(state, [0, 0, 1], false);
        let mut spawn = |offset: Vec3, outward: Vec3, hit_only: bool, seed: &mut u32| {
            if particles.len() == Self::LIMIT {
                return;
            }
            let noise = Vec3::from([(); 3].map(|_| particle_random(seed) * 0.8 - 0.4));
            let speed = (1.0 + particle_random(seed) + particle_random(seed)) * 0.06;
            let mut velocity = (outward + noise).normalize_or_zero() * speed + Vec3::Y * 0.1;
            let mut edge = 0.1 * (1.0 + particle_random(seed));
            if hit_only {
                velocity = (velocity - Vec3::Y * 0.1) * 0.2 + Vec3::Y * 0.1;
                edge *= 0.6;
            }
            let center = origin + offset;
            particles.push(Self {
                center,
                previous: center,
                velocity,
                remaining: (4.0 / (0.1 + 0.9 * particle_random(seed))) as u8,
                edge,
                layer,
                texture_origin: [(); 2].map(|_| particle_random(seed) * 0.75),
            });
        };
        if broken {
            let divisions = extent
                .to_array()
                .map(|edge| (edge.min(1.0) * 4.0).ceil().max(2.0) as u8);
            for x in 0..divisions[0] {
                for y in 0..divisions[1] {
                    for z in 0..divisions[2] {
                        let unit = Vec3::from(std::array::from_fn(|axis| {
                            (f32::from([x, y, z][axis]) + 0.5) / f32::from(divisions[axis])
                        }));
                        spawn(
                            min + extent * unit,
                            unit - Vec3::splat(0.5),
                            false,
                            &mut seed,
                        );
                    }
                }
            }
        } else if let Some(axis) = hit.face.iter().position(|&side| side != 0) {
            let mut offset = min
                + Vec3::splat(0.1)
                + (extent - Vec3::splat(0.2))
                    * Vec3::from([(); 3].map(|_| particle_random(&mut seed)));
            offset[axis] = if hit.face[axis] > 0 {
                max[axis] + 0.1
            } else {
                min[axis] - 0.1
            };
            spawn(offset, Vec3::ZERO, true, &mut seed);
        }
    }

    pub fn tick(&mut self, world: &World<DenseSection>) -> bool {
        self.remaining -= 1;
        if self.remaining == 0 {
            return false;
        }
        self.previous = self.center;
        self.velocity.y -= 0.04;
        for axis in [1, 0, 2] {
            let mut next = self.center;
            next[axis] += self.velocity[axis];
            let block = BlockPosition(next.to_array().map(|v| v.floor() as i32));
            let blocked = world.block(block).is_some_and(|state| {
                content::is_solid(state)
                    && next.y - (block.0[1] as f32) < content::vertical_bounds(state)[1]
            });
            if blocked {
                if axis == 1 && self.velocity.y < 0.0 {
                    self.velocity.x *= 0.7;
                    self.velocity.z *= 0.7;
                }
                self.velocity[axis] = 0.0;
            } else {
                self.center = next;
            }
        }
        self.velocity *= 0.98;
        true
    }

    pub fn instance(
        &self,
        fraction: f32,
        light: impl FnOnce([f32; 3]) -> LightLevel,
    ) -> EntityInstance {
        let center = self.previous.lerp(self.center, fraction).to_array();
        EntityInstance {
            center,
            extent: [self.edge; 3],
            layers: [self.layer, light(center).packed(), 0, 0],
            phase: -1.0,
            sprite: 2,
            turn: self.texture_origin,
            tilt: [0.0; 2],
            illumination: 0,
        }
    }
}

fn particle_random(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed >> 8) as f32 / 16_777_216.0
}

fn entity_layers(state: BlockState) -> [u32; 4] {
    [[0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, 1]].map(|normal| surface_layer(state, normal, false))
}

fn cube_instance(
    center: [f32; 3],
    edge: f32,
    state: BlockState,
    phase: f32,
    turn: [f32; 2],
) -> EntityInstance {
    EntityInstance {
        center,
        extent: [edge; 3],
        layers: entity_layers(state),
        phase,
        sprite: 0,
        turn,
        tilt: [0.0; 2],
        illumination: 0,
    }
}

pub(crate) fn moving_sand(
    sand: impl Iterator<Item = (BlockPosition, bool)>,
    player: Player,
    blend: f32,
    point_light: impl Fn([f32; 3]) -> u32,
) -> impl Iterator<Item = EntityInstance> {
    sand.map(move |(position, ready)| {
        let mut center = position.0.map(|coordinate| coordinate as f32 + 0.5);
        if position
            .checked_offset([0, -1, 0])
            .is_some_and(|below| !player.overlaps(below))
        {
            center[1] -= (blend + if ready { 1.0 } else { 0.0 }) * 0.5;
        }
        let mut instance = cube_instance(center, 1.0, content::SAND, -1.0, [1.0, 0.0]);
        instance.illumination = point_light(center);
        instance
    })
}

pub(crate) fn screening_particles(
    at: BlockPosition,
    material: BlockState,
    tick: u64,
    blend: f32,
    progress: f32,
    point_light: impl Fn([f32; 3]) -> u32,
) -> impl Iterator<Item = EntityInstance> {
    let [x, y, z] = at.0.map(|axis| axis as f32);
    let time = (tick % 120) as f32 + blend;
    let shake = (time * std::f32::consts::PI / 3.0).sin() * 0.035;
    let grain_count = (12.0 - 8.0 * progress).ceil() as usize;
    let pile_light = point_light([x + 0.5, y + 0.81, z + 0.5]);
    let pile = (0..grain_count).map(move |index| {
        let column = (index * 5) % 12;
        let edge = 0.0625 + (column % 3) as f32 * 0.015625;
        let center = [
            x + 0.34 + (column % 4) as f32 * 0.106 + shake,
            y + 0.75 + edge * 0.5,
            z + 0.33 + (column / 4) as f32 * 0.145,
        ];
        let mut particle = cube_instance(center, edge, material, -1.0, [1.0, 0.0]);
        particle.illumination = pile_light;
        particle
    });
    pile.chain((0..4).map(move |grain| {
        let fall = ((time + grain as f32 * 3.0) / 12.0).fract();
        let center = [
            x + 0.36 + grain as f32 * 0.09,
            y + 0.70 - fall * fall * 0.68,
            z + if grain % 2 == 0 { 0.40 } else { 0.60 },
        ];
        let mut particle = cube_instance(center, 0.035, material, -1.0, [1.0, 0.0]);
        particle.illumination = point_light(center);
        particle
    }))
}

fn drop_bob(phase: f32, fraction: f32, sprite: bool) -> f32 {
    let bob = 0.10 + 0.10 * (phase + fraction * 0.1).sin();
    if sprite { bob * 0.55 } else { bob }
}

fn drop_instance(drop: &GroundDrop, fraction: f32) -> Option<EntityInstance> {
    if drop.stack.block().and_then(content::carcass_item).is_some() {
        return None;
    }
    const DROP_SCALE: f32 = 0.8;
    let flying = drop.flying_center(fraction);
    let mut center = flying.unwrap_or_else(|| drop.settled_center(fraction));
    let drop_phase = drop.animation_phase();
    let (sin, cos) = ((drop_phase + fraction * 0.1) * 0.52).sin_cos();
    let turn = [cos, sin];
    let mut phase = if flying.is_some() { -1.0 } else { drop_phase };
    let sprite = if drop.stack.item == content::Item::Lumber {
        None
    } else {
        stack_sprite(drop.stack)
    };
    let edge = if sprite.is_some() { 0.36 } else { 0.26 } * DROP_SCALE;
    if flying.is_none() {
        center[1] += edge * 0.5 + 0.02 - 0.5;
        if let Some(from) = drop.landing_from() {
            center[1] += drop_bob(drop_phase, fraction, sprite.is_some());
            center =
                std::array::from_fn(|axis| from[axis] + (center[axis] - from[axis]) * fraction);
            phase = -1.0;
        }
    }
    if let Some(tile) = sprite {
        Some(EntityInstance {
            center,
            extent: [edge; 3],
            layers: [tile; 4],
            phase,
            sprite: 1,
            turn,
            tilt: [0.0; 2],
            illumination: 0,
        })
    } else {
        Some(cube_instance(
            center,
            edge,
            drop.stack.block()?,
            phase,
            turn,
        ))
    }
}

#[path = "kitchen_surface.rs"]
mod kitchen_surface;
pub(crate) use kitchen_surface::portable as portable_kitchen_model;

pub fn entities(
    drops: &[GroundDrop],
    projectiles: &[Projectile],
    fraction: f32,
) -> Vec<EntityInstance> {
    let drops = drops
        .iter()
        .filter(|drop| crate::actor::dropped_block_model(drop.stack.item).is_none())
        .filter_map(|drop| drop_instance(drop, fraction));
    let projectiles = projectiles
        .iter()
        .filter(|p| p.lodged_in().is_none())
        .map(|p| cube_instance(p.drawn_position(fraction), 0.17, STONE, -1.0, [1.0, 0.0]));
    drops.chain(projectiles).collect()
}

fn grounded_drop_pose(drop: &GroundDrop, fraction: f32) -> Option<EntityInstance> {
    let mut pose = drop_instance(drop, fraction)?;
    if pose.phase >= 0.0 {
        pose.center[1] += drop_bob(pose.phase, fraction, pose.sprite != 0);
        pose.phase = -1.0;
    }
    Some(pose)
}

pub(crate) fn dropping_block_pose(drop: &GroundDrop, fraction: f32) -> Option<EntityInstance> {
    const SIZE: f32 = 0.36;
    let mut pose = grounded_drop_pose(drop, fraction)?;
    if drop.flying_center(fraction).is_none() {
        let height = drop
            .stack
            .block()
            .map_or(1.0, |state| content::vertical_bounds(state)[1]);
        pose.center[1] += (SIZE * height - pose.extent[1]) * 0.5;
    }
    pose.extent = [SIZE; 3];
    pose.sprite = 0;
    Some(pose)
}

pub(crate) struct PickupFlight {
    pub item: content::Item,
    source: EntityInstance,
    started: u64,
}

impl PickupFlight {
    const TICKS: u64 = 3;
    pub const LIMIT: usize = 128;

    pub fn new(drop: &GroundDrop, tick: u64) -> Option<Self> {
        let item = drop.stack.item;
        let source = if crate::actor::dropped_block_model(item).is_some() {
            dropping_block_pose(drop, 0.0)?
        } else {
            grounded_drop_pose(drop, 0.0)?
        };
        Some(Self {
            item,
            source,
            started: tick,
        })
    }

    pub fn active(&self, tick: u64) -> bool {
        tick.saturating_sub(self.started) < Self::TICKS
    }

    pub fn instance(&self, tick: u64, fraction: f32, player: Player) -> Option<EntityInstance> {
        let progress = (tick.saturating_sub(self.started) as f32 + fraction) / Self::TICKS as f32;
        if progress >= 1.0 {
            return None;
        }
        let [x, y, z] = player.feet;
        let target = glam::Vec3::new(x, y + 0.5, z);
        let center = glam::Vec3::from(self.source.center).lerp(target, progress * progress);
        let mut instance = EntityInstance {
            center: center.to_array(),
            ..self.source
        };
        if instance.sprite != 0 {
            // Keep thin item sprites visible when the drop was edge-on at pickup.
            let turn = glam::Vec2::from(instance.turn);
            let (sin, cos) = (-player.yaw).sin_cos();
            let mut facing = glam::Vec2::new(cos, sin);
            if facing.dot(turn) < 0.0 {
                facing = -facing;
            }
            instance.turn = turn
                .lerp(facing, (progress * 3.0).min(1.0))
                .normalize()
                .to_array();
        }
        Some(instance)
    }
}

pub fn animal_entities(
    animals: &[Animal],
    player: Player,
    hand: Option<[f32; 3]>,
    tick: u64,
    blend: f32,
    light: impl Fn([f32; 3]) -> LightLevel,
) -> Vec<EntityInstance> {
    use crate::animal_art::AnimalPart::*;
    let mut instances = Vec::new();
    for animal in animals {
        let pose = animal.render_pose(tick, blend);
        let [x, y, z] = pose.feet;
        if (x - player.feet[0]).abs() > 48.0 || (z - player.feet[2]).abs() > 48.0 {
            continue;
        }
        let clock = (tick % 7200) as f32 + blend;
        let cycle = clock * 0.58 + animal.id as f32 * 0.7;
        let tilt = if pose.beached {
            1.15 + cycle.sin() * 0.32
        } else {
            0.0
        };
        let scale = animal.scale();
        let young = animal.young();
        let eye = player.eye();
        let neck = match animal.kind {
            AnimalKind::Cow => 0.96,
            AnimalKind::Sheep => 0.79,
            AnimalKind::Pig => 0.61,
            _ => 0.45,
        };
        let [dx, dz] = [eye[0] - x, eye[2] - z];
        let mut heading = pose.heading;
        let (head_yaw, head_pitch) = if animal.looks_at_player(tick) {
            use std::f32::consts::{PI, TAU};
            let desired = (-dz).atan2(dx);
            let delta = (desired - heading + PI).rem_euclid(TAU) - PI;
            let body_turn = delta * (1.0 - pose.stride).powi(2);
            heading += body_turn;
            let pitch = (eye[1] - y - neck * scale)
                .atan2(dx.hypot(dz))
                .clamp(-0.45, 0.45);
            ((delta - body_turn).clamp(-1.25, 1.25), pitch)
        } else {
            (0.0, 0.0)
        };
        let (sin, cos) = heading.sin_cos();
        let gait = pose.gait.sin();
        let dip = pose.feeding.max(pose.drinking);
        let reach = dip
            * match (animal.kind, young) {
                (AnimalKind::Chicken, _) => 0.36,
                (_, true) => 0.30,
                (AnimalKind::Cow, false) => 0.10,
                (AnimalKind::Sheep, false) => 0.15,
                (AnimalKind::Pig, false) => 0.18,
                (AnimalKind::Fish, false) => 0.0,
            };
        let x = x + reach * cos;
        let z = z - reach * sin;
        let illumination = light([x, y + 0.4 * scale, z]).packed();
        if let Some(anchor) = animal.lead() {
            let (sin_yaw, cos_yaw) = player.yaw.sin_cos();
            let end = match anchor {
                engine_core::LeadAnchor::Player => hand.unwrap_or([
                    player.feet[0] + 0.33 * cos_yaw + 0.33 * sin_yaw,
                    player.eye()[1] - 0.57,
                    player.feet[2] + 0.33 * sin_yaw - 0.33 * cos_yaw,
                ]),
                engine_core::LeadAnchor::Fence(post) => [
                    post.0[0] as f32 + 0.5,
                    post.0[1] as f32 + 0.87,
                    post.0[2] as f32 + 0.5,
                ],
            };
            let start = [
                x + cos * 0.38 * scale,
                y + neck * scale,
                z - sin * 0.38 * scale,
            ];
            append_lead(&mut instances, start, end, illumination, anchor.slack());
        }
        let mut part = |[px, py, pz]: [f32; 3], extent: [f32; 3], skin, bend: f32, yaw: f32| {
            let (roll_sin, roll_cos) = tilt.sin_cos();
            let py2 = 0.22 + (py - 0.22) * roll_cos - pz * roll_sin;
            let pz2 = (py - 0.22) * roll_sin + pz * roll_cos;
            let (part_sin, part_cos) = (heading + yaw).sin_cos();
            instances.push(EntityInstance {
                center: [
                    x + (px * cos + pz2 * sin) * scale,
                    y + py2 * scale,
                    z + (pz2 * cos - px * sin) * scale,
                ],
                extent: extent.map(|dimension| dimension * scale),
                layers: [crate::materials::animal_tile(skin), 0, 0, 0],
                phase: -1.0,
                sprite: 3,
                turn: [part_cos, part_sin],
                tilt: [tilt, bend],
                illumination,
            });
        };
        match animal.kind {
            AnimalKind::Fish => {
                let tail = cycle.sin() * (0.24 + 0.34 * pose.stride);
                part([0.12, 0.33, 0.0], [0.37, 0.21, 0.15], FishBody, 0.0, 0.0);
                part([0.36, 0.33, 0.0], [0.15, 0.16, 0.10], FishHead, 0.0, 0.0);
                part(
                    [-0.22, 0.33, tail * 0.09],
                    [0.35, 0.20, 0.12],
                    FishBack,
                    0.0,
                    tail,
                );
                part(
                    [-0.45, 0.34, tail * 0.23],
                    [0.20, 0.23, 0.02],
                    FishTail,
                    0.0,
                    tail * 1.8,
                );
                part([0.01, 0.48, 0.0], [0.13, 0.095, 0.02], FishFin, 0.0, 0.0);
            }
            AnimalKind::Chicken if young => {
                let peck = pose.grazing * (0.82 + 0.18 * (clock * 0.58).sin());
                let lean = head_pitch - 0.42 * dip.max(peck);
                let drop = 0.06 * dip.max(peck);
                let rotation = lean.sin_cos();
                let head = |point| {
                    swivel_head(
                        head_position(point, [0.0, 0.24], drop, rotation),
                        0.0,
                        head_yaw,
                    )
                };
                part(
                    head([0.0, 0.43, 0.0]),
                    [0.47, 0.47, 0.42],
                    ChickBody,
                    lean,
                    head_yaw,
                );
                part(
                    head([0.27, 0.46, 0.0]),
                    [0.11, 0.10, 0.19],
                    ChickBill,
                    lean,
                    head_yaw,
                );
                for side in [-1.0, 1.0] {
                    let swing = side * pose.stride * gait * 0.54;
                    part(
                        [swing.sin() * 0.11, 0.12, side * 0.09],
                        [0.048, 0.24, 0.048],
                        ChickLeg,
                        swing,
                        0.0,
                    );
                    part(
                        [
                            0.03 + swing.sin() * 0.22,
                            0.019 + (1.0 - swing.cos()) * 0.22,
                            side * 0.09,
                        ],
                        [0.085, 0.032, 0.062],
                        ChickFoot,
                        0.0,
                        0.0,
                    );
                }
            }
            AnimalKind::Chicken => {
                let peck = pose.grazing * (0.82 + 0.18 * (clock * 0.58).sin());
                let nod = head_pitch
                    - (pose.feeding * (0.66 + 0.13 * (clock * 0.49).sin()))
                        .max(pose.drinking * 0.75)
                        .max(peck * 0.88);
                let drop = (0.13 * pose.feeding)
                    .max(0.16 * pose.drinking)
                    .max(0.31 * peck);
                chicken_parts(pose.stride * gait * 0.72, nod, drop, head_yaw, &mut part);
            }
            kind => {
                let stride = gait * pose.stride * 0.53;
                let (feed_drop, drink_drop, browse_drop) = match kind {
                    AnimalKind::Cow => (0.44, 0.49, 0.69),
                    AnimalKind::Sheep => (0.29, 0.34, 0.46),
                    _ => (0.18, 0.23, 0.34),
                };
                let chew = 0.55 + 0.08 * (clock * 0.43).sin();
                let browse = 0.62 + 0.12 * (clock * 0.90).sin();
                quadruped_parts(
                    kind,
                    QuadrupedPose {
                        young,
                        shorn: animal.shorn(tick),
                        head_yaw,
                        nod: head_pitch
                            - (pose.grazing * browse)
                                .max(pose.feeding * chew)
                                .max(pose.drinking * 0.72),
                        head_drop: (browse_drop * pose.grazing)
                            .max(pose.feeding * feed_drop)
                            .max(pose.drinking * drink_drop),
                        leg_bends: [[stride, -stride], [-stride, stride]],
                    },
                    &mut part,
                );
            }
        }
    }
    instances
}

fn append_lead(
    instances: &mut Vec<EntityInstance>,
    start: [f32; 3],
    end: [f32; 3],
    illumination: u32,
    slack: f32,
) {
    use glam::Vec3;
    let start = Vec3::from(start);
    let end = Vec3::from(end);
    let length = end.distance(start);
    if length < 0.04 {
        return;
    }
    let horizontal = (end.x - start.x).hypot(end.z - start.z);
    let loose = (1.0 - horizontal / slack).clamp(0.0, 1.0);
    let sag = (length * 0.25).min(0.55) * loose;
    let point = |t: f32| start.lerp(end, t) - Vec3::Y * (4.0 * t * (1.0 - t) * sag);
    for index in 0..8 {
        let from = point(index as f32 / 8.0);
        let to = point((index + 1) as f32 / 8.0);
        let delta = to - from;
        let (sin, cos) = (-delta.z).atan2(delta.x).sin_cos();
        instances.push(EntityInstance {
            center: ((from + to) * 0.5).to_array(),
            extent: [delta.length() + 0.009, 0.026, 0.026],
            layers: [surface_layer(content::LOG, [0, 0, 1], false), 0, 0, 0],
            phase: -1.0,
            sprite: 4,
            turn: [cos, sin],
            tilt: [0.0, delta.y.atan2(delta.x.hypot(delta.z))],
            illumination,
        });
    }
}

fn swivel_head([x, y, z]: [f32; 3], pivot_x: f32, yaw: f32) -> [f32; 3] {
    let (sin, cos) = yaw.sin_cos();
    [
        pivot_x + (x - pivot_x) * cos + z * sin,
        y,
        z * cos - (x - pivot_x) * sin,
    ]
}

fn head_position(
    [x, y, z]: [f32; 3],
    [pivot_x, pivot_y]: [f32; 2],
    drop: f32,
    (sin, cos): (f32, f32),
) -> [f32; 3] {
    let x = x - pivot_x;
    let y = y - pivot_y;
    [
        pivot_x + x * cos - y * sin,
        pivot_y + y * cos + x * sin - drop,
        z,
    ]
}

fn chicken_parts(
    stride: f32,
    nod: f32,
    drop: f32,
    head_yaw: f32,
    mut part: impl FnMut([f32; 3], [f32; 3], crate::animal_art::AnimalPart, f32, f32),
) {
    use crate::animal_art::AnimalPart::*;
    part(
        [-0.02, 0.39, 0.0],
        [0.49, 0.35, 0.36],
        ChickenBody,
        0.0,
        0.0,
    );
    let rotation = nod.sin_cos();
    let head = |point| {
        swivel_head(
            head_position(point, [0.14, 0.48], drop, rotation),
            0.14,
            head_yaw,
        )
    };
    part(
        head([0.20, 0.64, 0.0]),
        [0.20, 0.34, 0.23],
        ChickenHead,
        nod,
        head_yaw,
    );
    part(
        head([0.34, 0.62, 0.0]),
        [0.11, 0.085, 0.19],
        ChickenBill,
        nod,
        head_yaw,
    );
    part(
        head([0.28, 0.50, 0.0]),
        [0.055, 0.08, 0.08],
        ChickenWattle,
        nod,
        head_yaw,
    );
    for side in [-1.0, 1.0] {
        let step = side * stride;
        part(
            [-0.045, 0.40, side * 0.184],
            [0.26, 0.19, 0.06],
            ChickenWing,
            0.0,
            0.0,
        );
        part(
            [step.sin() * 0.11, 0.12, side * 0.085],
            [0.057, 0.24, 0.057],
            ChickenLeg,
            step,
            0.0,
        );
        part(
            [
                0.045 + step.sin() * 0.22,
                0.021 + (1.0 - step.cos()) * 0.22,
                side * 0.085,
            ],
            [0.14, 0.036, 0.10],
            ChickenFoot,
            0.0,
            0.0,
        );
    }
}

struct QuadrupedPose {
    young: bool,
    shorn: bool,
    nod: f32,
    head_drop: f32,
    head_yaw: f32,
    leg_bends: [[f32; 2]; 2],
}

fn quadruped_parts(
    kind: AnimalKind,
    pose: QuadrupedPose,
    mut part: impl FnMut([f32; 3], [f32; 3], crate::animal_art::AnimalPart, f32, f32),
) {
    use crate::animal_art::AnimalPart::*;
    let QuadrupedPose { young, shorn, .. } = pose;
    let (height, length, width, leg, body, head, nose, feet) = match kind {
        AnimalKind::Cow if young => (
            0.85,
            0.93,
            0.53,
            0.60,
            CalfBody,
            CalfHead,
            Some(CalfNose),
            CalfLeg,
        ),
        AnimalKind::Cow => (
            0.94,
            1.08,
            0.67,
            0.65,
            CowBody,
            CowHead,
            Some(CowNose),
            CowLeg,
        ),
        AnimalKind::Sheep if young => (
            0.72,
            0.88,
            if shorn { 0.46 } else { 0.63 },
            0.48,
            if shorn { LambBody } else { LambWool },
            LambHead,
            None,
            LambLeg,
        ),
        AnimalKind::Sheep => (
            0.74,
            1.04,
            if shorn { 0.49 } else { 0.67 },
            0.46,
            if shorn { SheepBody } else { SheepWool },
            SheepHead,
            None,
            SheepLeg,
        ),
        AnimalKind::Pig if young => (
            0.61,
            0.94,
            0.59,
            0.35,
            PigletBody,
            PigletHead,
            Some(PigletNose),
            PigletLeg,
        ),
        AnimalKind::Pig => (
            0.61,
            0.94,
            0.59,
            0.35,
            PigBody,
            PigHead,
            Some(PigNose),
            PigLeg,
        ),
        _ => unreachable!("only quadrupeds use this rig"),
    };
    let head_x = length * 0.53;
    let (head_extent, head_y, leg_width) = match kind {
        AnimalKind::Cow => ([0.38, 0.45, 0.46], height + 0.17, 0.18),
        AnimalKind::Sheep => ([0.44, 0.34, 0.34], height + 0.19, 0.16),
        _ => ([0.42, 0.40, 0.44], height + 0.09, 0.17),
    };
    part(
        [0.0, height, 0.0],
        [length, 2.0 * (height - leg), width],
        body,
        0.0,
        0.0,
    );
    let nod = pose.nod;
    let rotation = nod.sin_cos();
    let pivot = [head_x - head_extent[0] * 0.25, head_y];
    let head_attachment = |point| {
        swivel_head(
            head_position(point, pivot, pose.head_drop, rotation),
            pivot[0],
            pose.head_yaw,
        )
    };
    part(
        head_attachment([head_x, head_y, 0.0]),
        head_extent,
        head,
        nod,
        pose.head_yaw,
    );
    if let Some(nose) = nose {
        part(
            head_attachment([head_x + head_extent[0] / 2.0 + 0.03, head_y - 0.10, 0.0]),
            [0.08, 0.13, head_extent[2] * 0.70],
            nose,
            nod + 0.02,
            pose.head_yaw,
        );
    }
    for (front_index, front) in [-1.0, 1.0].into_iter().enumerate() {
        for (side_index, side) in [-1.0, 1.0].into_iter().enumerate() {
            let bend = pose.leg_bends[front_index][side_index];
            let leg_x = front * length * 0.33;
            part(
                [
                    leg_x + bend.sin() * leg * 0.5,
                    leg - bend.cos() * leg * 0.5,
                    side * width * 0.32,
                ],
                [leg_width, leg, leg_width],
                feet,
                bend,
                0.0,
            );
        }
    }
    if kind == AnimalKind::Cow {
        for side in [-1.0, 1.0] {
            part(
                head_attachment([
                    head_x - 0.04,
                    head_y + head_extent[1] / 2.0 + 0.05,
                    side * 0.235,
                ]),
                [0.07, 0.13, 0.07],
                if young { CalfHorn } else { CowHorn },
                nod + 0.12,
                pose.head_yaw,
            );
        }
    }
}

pub fn entity_cube() -> Vec<Vertex> {
    let mut vertices = Vec::with_capacity(36);
    cuboid(
        &mut vertices,
        [-0.5; 3],
        [0.5; 3],
        |_| true,
        |normal| match normal {
            [0, 1, 0] => 0,
            [0, -1, 0] => 1,
            [0, 0, 1] => 2,
            [1, 0, 0] => 3,
            [0, 0, -1] => 4,
            _ => 5,
        },
    );
    vertices
}

pub fn stone_chest_model() -> &'static [Vertex] {
    static MODEL: OnceLock<Vec<Vertex>> = OnceLock::new();
    MODEL.get_or_init(|| {
        let layer = crate::materials::face_layer(STONE_BOUND_CHEST, 0);
        let model = crate::visual_assets::world_model(STONE_BOUND_CHEST).and_then(|source| {
            serde_json::from_slice::<crate::block_model::BlockModel>(source).ok()
        });
        let Some(model) = model else {
            let [min, max] = content::STONE_CHEST_BOUNDS;
            return bound_model_or_box(STONE_BOUND_CHEST, layer, min, max);
        };
        // Classify whole elements at the Y10 hinge. Splitting by vertex would
        // pull the stone rim along with the lid as the chest opens.
        let (lid, body) = model
            .elements
            .into_iter()
            .partition(|part| part.from[1] >= 10.0);
        let mut vertices = block_model_geometry(crate::block_model::BlockModel { elements: body });
        let joint = vertices.len();
        vertices.extend(block_model_geometry(crate::block_model::BlockModel {
            elements: lid,
        }));
        for (i, vertex) in vertices.iter_mut().enumerate() {
            vertex.layer = layer;
            vertex.light_levels = u32::from(i >= joint) << 20;
        }
        vertices
    })
}

pub fn wooden_box_model() -> &'static [Vertex] {
    static MODEL: OnceLock<Vec<Vertex>> = OnceLock::new();
    MODEL.get_or_init(|| {
        let mut vertices = Vec::new();
        let [[lo, _, _], [hi, height, _]] = content::WOODEN_BOX_BOUNDS;
        let wall = 1.0 / 16.0;
        let joint = 7.0 / 16.0;
        let plank = |normal: [i32; 3]| crate::materials::face_layer(content::PLANKS, normal[1]);
        for (min, max) in [
            ([lo, 0.0, lo], [hi, wall, hi]),
            ([lo, wall, lo], [lo + wall, joint, hi]),
            ([hi - wall, wall, lo], [hi, joint, hi]),
            ([lo + wall, wall, lo], [hi - wall, joint, lo + wall]),
            ([lo + wall, wall, hi - wall], [hi - wall, joint, hi]),
        ] {
            cuboid(&mut vertices, min, max, |_| true, plank);
        }
        let lid = vertices.len();
        cuboid(
            &mut vertices,
            [lo + 0.012, joint, lo + 0.012],
            [hi - 0.012, height, hi - 0.012],
            |_| true,
            plank,
        );
        for vertex in &mut vertices[lid..] {
            vertex.light_levels = 1 << 21;
        }
        vertices
    })
}

fn clay_blank(vertices: &mut Vec<Vertex>, base: [f32; 3], block: BlockState) {
    if (content::WET_CUP_MOLD..=content::DRY_BOTTLE_MOLD).contains(&block) {
        let model = bound_model_or_box(
            block,
            crate::materials::face_layer(block, 0),
            [0.0625, 0., 0.0625],
            [0.9375, 0.375, 0.9375],
        );
        vertices.extend(model.into_iter().map(|mut v| {
            v.position = std::array::from_fn(|i| v.position[i] + base[i]);
            v
        }));
        return;
    }
    if content::is_chef_ware(block) {
        let layer = crate::materials::face_layer(block, 0);
        let height = if block >= content::CHEF_WARE_FIRST + 4 {
            5.0 / 16.0
        } else {
            3.0 / 16.0
        };
        vertices.extend(
            bound_model_or_box(
                block,
                layer,
                [1.0 / 8.0, 0.0, 1.0 / 8.0],
                [7.0 / 8.0, height, 7.0 / 8.0],
            )
            .into_iter()
            .map(|mut vertex| {
                vertex.position = std::array::from_fn(|i| vertex.position[i] + base[i]);
                vertex
            }),
        );
        return;
    }

    static JAR: OnceLock<Vec<Vertex>> = OnceLock::new();
    static POT: OnceLock<Vec<Vertex>> = OnceLock::new();
    static FIRED_JAR: OnceLock<Vec<Vertex>> = OnceLock::new();
    static BRICK: OnceLock<Vec<Vertex>> = OnceLock::new();
    let model = match block {
        content::WET_JAR_BLOCK | content::DRY_JAR_BLOCK => {
            JAR.get_or_init(|| vessel_geometry(visual_str!("engine/t0/jar-blank.json")))
        }
        content::CERAMIC_JAR => {
            FIRED_JAR.get_or_init(|| vessel_geometry(visual_str!("engine/t0/jar-fired.json")))
        }
        state if engine_core::brickwork::BrickPile::decode(state).is_some() => {
            let pile = engine_core::brickwork::BrickPile::decode(state).unwrap();
            let model =
                BRICK.get_or_init(|| vessel_geometry(visual_str!("engine/t0/brick-blank.json")));
            for i in 0..pile.count() {
                let layer = if i < pile.dry {
                    content::DRY_BRICKS
                } else {
                    content::WET_BRICKS
                };
                let start = vertices.len();
                place_imported_model(
                    vertices,
                    [
                        base[0],
                        base[1] + f32::from(i) * engine_core::brickwork::BRICK_HEIGHT,
                        base[2],
                    ],
                    layer,
                    model,
                );
                if i % 2 == 1 {
                    for v in &mut vertices[start..] {
                        let [x, y, z] = v.position;
                        v.position = [base[0] + (z - base[2]), y, base[2] + 1.0 - (x - base[0])];
                    }
                }
            }
            return;
        }
        _ => POT.get_or_init(|| vessel_geometry(visual_str!("engine/t0/pot-blank.json"))),
    };
    place_imported_model(vertices, base, block, model);
}

fn place_imported_model(
    vertices: &mut Vec<Vertex>,
    base: [f32; 3],
    block: BlockState,
    model: &[Vertex],
) {
    vertices.extend(model.iter().map(|vertex| Vertex {
        position: std::array::from_fn(|axis| base[axis] + vertex.position[axis]),
        layer: if vertex.layer == 2 {
            crate::materials::face_layer(content::CAMPFIRE_RACK, -1)
        } else {
            crate::materials::face_layer(block, vertex.layer as i32)
        },
        ..*vertex
    }));
}

pub(crate) fn gate_model(open: bool) -> &'static [Vertex] {
    static OPEN: OnceLock<Vec<Vertex>> = OnceLock::new();
    static CLOSED: OnceLock<Vec<Vertex>> = OnceLock::new();
    let (cache, source) = if open {
        (&OPEN, visual_str!("engine/t0/luanti-gate-open.json"))
    } else {
        (&CLOSED, visual_str!("engine/t0/luanti-gate-closed.json"))
    };
    cache.get_or_init(|| {
        serde_json::from_str::<Vec<([f32; 3], [f32; 2], f32)>>(source)
            .expect("embedded fence gate model")
            .into_iter()
            .map(|(position, uv, light)| Vertex {
                position,
                light,
                uv,
                layer: surface_layer(content::GATE_X, [0, 0, 1], false),
                light_levels: 0,
            })
            .collect()
    })
}

pub(crate) fn fence_geometry(
    vertices: &mut Vec<Vertex>,
    base: [f32; 3],
    neighbors: [Option<BlockState>; 4],
) {
    use engine_core::fence::{POST, RAILS, connects, rotate};
    let mut draw = |bounds: [[f32; 3]; 2], grain_axis: usize| {
        let [min, max] = bounds.map(|point| std::array::from_fn(|axis| base[axis] + point[axis]));
        cuboid_with_uv(
            vertices,
            min,
            max,
            |_| true,
            |normal| surface_layer(content::WOOD_FENCE, normal, false),
            |normal, corner, _| {
                let mut axes = match normal {
                    [0, 0, _] => [0, 1],
                    [0, _, 0] => [0, 2],
                    _ => [1, 2],
                };
                if axes[1] == grain_axis {
                    axes.swap(0, 1);
                }
                let [u, v] = axes;
                // Keep the grain along each post or rail, with one tile per block.
                [
                    0.5 + (corner[u] - 0.5) * (bounds[1][u] - bounds[0][u]),
                    0.5 + (0.5 - corner[v]) * (bounds[1][v] - bounds[0][v]),
                ]
            },
        );
    };
    draw(POST, 1);
    for (direction, neighbor) in neighbors.into_iter().enumerate() {
        if connects(neighbor, direction) {
            let axis = if direction.is_multiple_of(2) { 0 } else { 2 };
            for rail in RAILS {
                draw(rotate(rail, direction), axis);
            }
        }
    }
}

pub(crate) fn stone_mortar_model() -> &'static [Vertex] {
    static MODEL: OnceLock<Vec<Vertex>> = OnceLock::new();
    MODEL.get_or_init(|| {
        let mut vertices = vessel_geometry(visual_str!("engine/t0/stone-mortar.json"));
        for vertex in &mut vertices {
            let normal_y = match vertex.layer {
                1 => 1,
                2 => -1,
                _ => 0,
            };
            vertex.layer = crate::materials::face_layer(content::STONE_MORTAR, normal_y);
        }
        vertices
    })
}

pub(crate) fn butcher_rack_model(state: BlockState) -> &'static [Vertex] {
    static MODELS: OnceLock<[Vec<Vertex>; 6]> = OnceLock::new();
    &MODELS.get_or_init(|| {
        std::array::from_fn(|index| {
            let block = content::BUTCHER_RACK + index as BlockState;
            let part = if index == 0 {
                content::BUTCHER_RACK
            } else {
                content::BUTCHER_RACK_HOOK
            };
            let mut mesh = bound_model_or_box(
                part,
                crate::materials::face_layer(part, 0),
                [0.125, 0.0, 0.75],
                [0.875, 1.0, 0.9375],
            );
            if let Some(carcass) = content::hanging_carcass(block) {
                mesh.extend(hanging_animal_model(carcass));
            }
            mesh
        })
    })[(state - content::BUTCHER_RACK) as usize]
}

fn carcass_species(state: BlockState) -> AnimalKind {
    match state {
        content::COW_CARCASS => AnimalKind::Cow,
        content::SHEEP_CARCASS => AnimalKind::Sheep,
        content::PIG_CARCASS => AnimalKind::Pig,
        content::CHICKEN_CARCASS => AnimalKind::Chicken,
        _ => unreachable!("registered land carcass"),
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct VaporInstance {
    center: [f32; 3],
    size: f32,
    opacity: f32,
    steam: f32,
    pattern: f32,
}

pub(crate) fn campfire_vapor(
    sources: impl Iterator<Item = (BlockPosition, engine_core::CampVapor)>,
    world: &World<DenseSection>,
    viewer: Player,
    tick: u64,
    blend: f32,
) -> Vec<VaporInstance> {
    use engine_core::{COOKING_RACK_SURFACE, CampVapor, content};
    use glam::Vec3;
    const MAX_DISTANCE: f32 = 28.0;
    let eye = Vec3::from_slice(&viewer.eye());
    let mut visible = Vec::new();
    for (at, vapor) in sources {
        if world.block(at).is_none() {
            continue;
        }
        let [x, y, z] = at.0.map(|axis| axis as f32);
        let base = Vec3::new(x + 0.5, y, z + 0.5);
        let distance = eye.distance_squared(base);
        if distance <= MAX_DISTANCE * MAX_DISTANCE {
            visible.push((distance, at, base, vapor));
        }
    }
    visible.sort_unstable_by(|left, right| left.0.total_cmp(&right.0));
    let mut particles = Vec::new();
    for (_, at, mut origin, vapor) in visible.into_iter().take(64) {
        let (steam, interval, lifetime, rise, width, alpha) = match vapor {
            CampVapor::Smoke { mounted } => {
                origin.y += 0.44;
                if let Some(facing) = world.block(at).and_then(content::stove_facing) {
                    let [x, _, z] = facing.front();
                    origin.x += x as f32 * 0.52;
                    origin.z += z as f32 * 0.52;
                } else if mounted {
                    origin.x -= 0.28;
                    origin.z += 0.24;
                }
                (0.0, 13, 100, 2.8, 0.86, 0.38)
            }
            CampVapor::CupSteam => {
                origin.x -= 0.04;
                origin.y += COOKING_RACK_SURFACE + 4.0 / 16.0;
                (1.0, 9, 37, 0.84, 0.32, 0.38)
            }
            CampVapor::PotSteam => {
                origin.y += if world.block(at).is_some_and(content::is_stone_stove) {
                    14.0 / 16.0 + engine_core::STOVE_POT_OFFSET
                } else {
                    0.70
                };
                (1.0, 8, 45, 0.97, 0.48, 0.42)
            }
        };
        let seed = at.0.into_iter().fold(0u64, |value, axis| {
            value.wrapping_mul(51_517).wrapping_add(axis as u64)
        });
        let clock = tick.wrapping_add(seed % interval);
        let remaining_rise = (1..=4)
            .filter_map(|delta| at.checked_offset([0, delta, 0]))
            .find_map(|cell| match world.block(cell) {
                Some(state) if content::is_solid(state) => {
                    Some(cell.0[1] as f32 + content::vertical_bounds(state)[0])
                }
                None => Some(cell.0[1] as f32),
                _ => None,
            })
            .map_or(rise, |ceiling| (ceiling - origin.y).clamp(0.0, rise));
        for puff in 0..=lifetime / interval {
            let age = ((clock % interval + puff * interval) as f32 + blend) / lifetime as f32;
            if age >= 1.0 || age * rise >= remaining_rise {
                continue;
            }
            let noise = seed
                .wrapping_add((clock / interval).wrapping_sub(puff))
                .wrapping_mul(2_654_435_761);
            let offset = (noise >> 16 & 255) as f32 / 255.0 - 0.5;
            let mut center = origin;
            center.x += offset * (0.13 + age * (0.55 - 0.30 * steam));
            center.y += age * rise;
            center.z += age * (0.19 - 0.12 * steam) + offset * 0.12;
            let fade =
                (age * 9.0).min(1.0) * (1.0 - age) * ((remaining_rise - age * rise) * 3.0).min(1.0);
            particles.push(VaporInstance {
                center: center.to_array(),
                size: width * (0.38 + age * 0.95),
                opacity: alpha * fade,
                steam,
                pattern: (noise >> 25 & 31) as f32,
            });
        }
    }
    particles.sort_unstable_by(|left, right| {
        eye.distance_squared(Vec3::from_slice(&right.center))
            .total_cmp(&eye.distance_squared(Vec3::from_slice(&left.center)))
    });
    particles
}

#[derive(Clone, Copy)]
enum CarcassPose {
    Fallen,
    Carried,
    Hanging,
}

fn posed_adult_mesh(kind: AnimalKind, pose: CarcassPose) -> Vec<Vertex> {
    use glam::{Quat, Vec3};
    let cube = entity_cube();
    let mut vertices = Vec::new();
    let mut part = |mut center: [f32; 3], extent: [f32; 3], skin, bend, yaw| {
        if matches!(skin, crate::animal_art::AnimalPart::CowLeg)
            && bend > 0.0
            && matches!(pose, CarcassPose::Carried | CarcassPose::Hanging)
        {
            // The folded front and rear legs otherwise share an exactly coplanar side.
            center[2] += center[2].signum() * (1.0 / 64.0);
        }
        let layer = crate::materials::animal_tile(skin);
        let bend = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(bend);
        vertices.extend(cube.iter().map(|vertex| {
            Vertex {
                position: (Vec3::from(center)
                    + bend * (Vec3::from(vertex.position) * Vec3::from(extent)))
                .to_array(),
                layer: layer + vertex.layer,
                ..*vertex
            }
        }));
    };
    if kind == AnimalKind::Chicken {
        let stride = match pose {
            CarcassPose::Fallen => 0.0,
            CarcassPose::Carried => -0.56,
            CarcassPose::Hanging => -0.42,
        };
        chicken_parts(stride, 0.0, 0.0, 0.0, &mut part);
    } else {
        let angles: [[f32; 2]; 2] = match pose {
            CarcassPose::Fallen => [[-14.0, -21.0], [16.0, 23.0]],
            CarcassPose::Carried => [[75.0, 82.0], [-55.0, -62.0]],
            CarcassPose::Hanging => [[65.0, 72.0], [-28.0, -36.0]],
        };
        let leg_bends = angles.map(|pair| pair.map(f32::to_radians));
        quadruped_parts(
            kind,
            QuadrupedPose {
                young: false,
                shorn: false,
                nod: 0.0,
                head_drop: 0.0,
                head_yaw: 0.0,
                leg_bends,
            },
            part,
        );
    }
    vertices
}

fn hanging_animal_model(state: BlockState) -> Vec<Vertex> {
    let kind = carcass_species(state);
    let mut vertices = posed_adult_mesh(kind, CarcassPose::Hanging);
    let body = mesh_bounds(&vertices[..36]);
    let [rear, _, _] = body[0];
    let body_height = (body[0][1] + body[1][1]) * 0.5;
    let depth = if kind == AnimalKind::Chicken {
        0.32
    } else {
        0.34
    };
    for vertex in &mut vertices {
        let [x, y, z] = vertex.position;
        // The rear of the adult torso meets the hook under the beam.
        vertex.position = [0.5 - z, 11.0 / 16.0 + rear - x, depth + y - body_height];
    }
    vertices
}

pub(crate) fn mesh_bounds(vertices: &[Vertex]) -> [[f32; 3]; 2] {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for vertex in vertices {
        for (axis, component) in vertex.position.into_iter().enumerate() {
            min[axis] = min[axis].min(component);
            max[axis] = max[axis].max(component);
        }
    }
    [min, max]
}

pub(crate) fn carcass_model(state: BlockState) -> &'static [Vertex] {
    static MODELS: OnceLock<[Vec<Vertex>; 4]> = OnceLock::new();
    &MODELS.get_or_init(|| lying_carcass_models(CarcassPose::Fallen))
        [(state - content::COW_CARCASS) as usize]
}

pub(crate) fn carried_carcass_model(state: BlockState) -> &'static [Vertex] {
    static MODELS: OnceLock<[Vec<Vertex>; 4]> = OnceLock::new();
    &MODELS.get_or_init(|| lying_carcass_models(CarcassPose::Carried))
        [(state - content::COW_CARCASS) as usize]
}

fn lying_carcass_models(pose: CarcassPose) -> [Vec<Vertex>; 4] {
    std::array::from_fn(|index| {
        let kind = carcass_species(content::COW_CARCASS + index as BlockState);
        let mut model = posed_adult_mesh(kind, pose);
        for vertex in &mut model {
            let [x, y, z] = vertex.position;
            vertex.position = [x, z, -y];
        }
        let [lo, hi] = mesh_bounds(&model);
        let shift = [
            0.5 - (lo[0] + hi[0]) * 0.5,
            -lo[1],
            0.5 - (lo[2] + hi[2]) * 0.5,
        ];
        for vertex in &mut model {
            vertex.position = std::array::from_fn(|axis| vertex.position[axis] + shift[axis]);
        }
        model
    })
}

/// Resolve a block for carrying only after dedicated item and tool visuals.
/// Cache the decoded neutral pose per state, never a live machine's contents.
pub(crate) fn carried_block_model(state: BlockState) -> Option<&'static [Vertex]> {
    static MODELS: [OnceLock<Option<Vec<Vertex>>>; content::LAST_BLOCK as usize + 1] =
        [const { OnceLock::new() }; content::LAST_BLOCK as usize + 1];
    match state {
        content::FERTILIZER_VAT => return Some(fertilizer_vat_item_model()),
        content::WOOD_TIMBER_MACHINE => return Some(timber_item_model()),
        content::BREEDING_TABLE => return Some(research_table_model(state).1),
        _ => {}
    }
    MODELS
        .get(state as usize)?
        .get_or_init(|| {
            if matches!(state, WOOD_SLAB | SNOW) {
                let mut vertices = Vec::new();
                let height = content::vertical_bounds(state)[1];
                cuboid_with_uv(
                    &mut vertices,
                    [0.; 3],
                    [1., height, 1.],
                    |_| true,
                    |normal| surface_layer(state, normal, false),
                    |normal, _, [u, v]| {
                        if normal[1] == 0 {
                            [u, 1. - height + v * height]
                        } else {
                            [u, v]
                        }
                    },
                );
                return Some(vertices);
            }
            bound_model(state, crate::materials::face_layer(state, 0))
        })
        .as_deref()
}

pub(crate) fn bound_model_or_box(
    state: BlockState,
    layer: u32,
    min: [f32; 3],
    max: [f32; 3],
) -> Vec<Vertex> {
    bound_model(state, layer).unwrap_or_else(|| {
        let mut vertices = Vec::new();
        cuboid(&mut vertices, min, max, |_| true, |_| layer);
        vertices
    })
}

fn bound_model(state: BlockState, layer: u32) -> Option<Vec<Vertex>> {
    let model = crate::visual_assets::world_model(state)
        .and_then(|source| serde_json::from_slice::<crate::block_model::BlockModel>(source).ok())
        .filter(crate::block_model::BlockModel::is_drawable)?;
    let mut vertices = block_model_geometry(model);
    for vertex in &mut vertices {
        vertex.layer = layer;
    }
    Some(vertices)
}

pub(crate) fn farm_water(
    vertices: &mut Vec<crate::actor::ActorVertex>,
    mode: &Survival,
    world: &World<DenseSection>,
    viewer: Player,
    tick: u64,
    blend: f32,
    light: impl Fn([f32; 3]) -> f32,
) {
    use glam::Vec3;
    let eye = Vec3::from(viewer.eye());
    let facing = Vec3::from(viewer.direction());
    let visible = |at: BlockPosition, max_distance: f32| {
        let origin = Vec3::from(at.0.map(|n| n as f32));
        let delta = origin + Vec3::splat(0.5) - eye;
        (delta.length_squared() <= max_distance * max_distance && delta.dot(facing) >= -2.0)
            .then_some(origin)
    };
    static COMPOST: OnceLock<Vec<Vertex>> = OnceLock::new();
    for at in mode.compost_fills() {
        if let Some(base) = visible(at, 48.0) {
            let layer = crate::materials::face_layer(content::COMPOST_BIN, 0);
            let model = COMPOST.get_or_init(|| {
                vessel_geometry(visual_str!("models/t1/compost_bin/organic_fill.json"))
            });
            let luminance = light((base + Vec3::new(0.5, 1.0, 0.5)).to_array());
            vertices.extend(model.iter().map(|vertex| crate::actor::ActorVertex {
                position: (Vec3::from(vertex.position) + base).extend(1.0).to_array(),
                uv: vertex.uv,
                color: [
                    vertex.light * luminance,
                    vertex.light * luminance,
                    vertex.light * luminance,
                    1.0,
                ],
                tile: layer,
            }));
        }
    }
    static MANURE: OnceLock<Vec<Vertex>> = OnceLock::new();
    for at in mode.filled_manure_trays() {
        if let Some(base) = visible(at, 48.0)
            && let Some((content::MANURE_TRAY, facing)) =
                world.block(at).and_then(content::livestock_fixture)
        {
            let tile = crate::materials::face_layer(content::MANURE_TRAY, 0);
            let model = MANURE.get_or_init(|| {
                vessel_geometry(visual_str!("models/t1/manure_tray/manure_fill.json"))
            });
            let luminance = light((base + Vec3::new(0.5, 1.0, 0.5)).to_array());
            vertices.extend(model.iter().map(|vertex| {
                let shade = vertex.light * luminance;
                let position = Vec3::from(facing.rotate_in_cell(vertex.position)) + base;
                crate::actor::ActorVertex {
                    position: position.extend(1.0).to_array(),
                    uv: vertex.uv,
                    color: [shade, shade, shade, 1.0],
                    tile,
                }
            }));
        }
    }
    let mut quad = |points: [Vec3; 4], color, tile| {
        let uv = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
        vertices.extend([0, 1, 2, 0, 2, 3].map(|i| crate::actor::ActorVertex {
            position: points[i].extend(1.0).to_array(),
            uv: uv[i],
            color,
            tile,
        }));
    };
    let water_tile = surface_layer(content::SPRING, [0, 1, 0], true);
    for (at, vat) in mode.filled_tanning_vats() {
        if let Some(base) = visible(at, 48.0)
            && let Some((height, bark)) = vat.surface()
        {
            let low = 4.05 / 16.0;
            let high = 11.95 / 16.0;
            let intensity = light((base + Vec3::new(0.5, 1.0, 0.5)).to_array());
            let (tile, color) = if bark {
                (
                    u32::MAX,
                    [0.32 * intensity, 0.18 * intensity, 0.08 * intensity, 0.94],
                )
            } else {
                (water_tile, [intensity, intensity, intensity, 0.95])
            };
            quad(
                [
                    base + Vec3::new(low, height, low),
                    base + Vec3::new(low, height, high),
                    base + Vec3::new(high, height, high),
                    base + Vec3::new(high, height, low),
                ],
                color,
                tile,
            );
        }
    }
    for (vat, y) in mode.fertilizer_surfaces() {
        if let Some(base) = visible(vat, 56.0) {
            let outline = [
                [8.0, 4.05],
                [24.0, 4.05],
                [27.95, 8.0],
                [27.95, 24.0],
                [24.0, 27.95],
                [8.0, 27.95],
                [4.05, 24.0],
                [4.05, 8.0],
            ]
            .map(|[x, z]| base + Vec3::new(x / 16.0, y, z / 16.0));
            let center = base + Vec3::new(1.0, y, 1.0);
            let luminance = light((base + Vec3::new(1.0, 2.0, 1.0)).to_array());
            for i in (0..8).step_by(2) {
                quad(
                    [center, outline[(i + 2) % 8], outline[i + 1], outline[i]],
                    [luminance * 0.50, luminance * 0.47, luminance * 0.24, 0.91],
                    water_tile,
                );
            }
        }
    }
    let lo = 4.05 / 16.0;
    let hi = 11.95 / 16.0;
    for (tank, y) in mode.tank_surfaces() {
        if let Some(base) = visible(tank, 64.0) {
            let intensity = light((base + Vec3::new(0.5, 1.0, 0.5)).to_array());
            quad(
                [
                    base + Vec3::new(lo, y, lo),
                    base + Vec3::new(lo, y, hi),
                    base + Vec3::new(hi, y, hi),
                    base + Vec3::new(hi, y, lo),
                ],
                [intensity, intensity, intensity, 0.95],
                water_tile,
            );
        }
    }
    for state in mode.farm_wheels() {
        let wheel = state.wheel;
        let Some((direction, flow)) = mode.wheel_current(wheel.center) else {
            continue;
        };
        let Some(base) = visible(wheel.center, 80.) else {
            continue;
        };
        if !wheel.race_ends(world).contains(&true) {
            continue;
        }
        let turned = wheel.facing == engine_core::HorizontalFacing::East;
        let intensity = light((base + Vec3::new(0.5, -0.48, 0.5)).to_array());
        let point = |x: f32, y: f32, z: f32| {
            Vec3::from(waterwheel_position(
                [x / 16., y / 16., z / 16.],
                base.to_array(),
                turned,
            ))
        };
        let mut surface = |l, r, a, b, y, color| {
            quad(
                [
                    point(l, y, a),
                    point(l, y, b),
                    point(r, y, b),
                    point(r, y, a),
                ],
                color,
                u32::MAX,
            )
        };
        // Span the open bed and both tapered transitions, inside the collars.
        for (l, r, a, b) in [
            (6., 10., 0., 5.),
            (5., 11., 5., 7.),
            (4., 12., 7., 41.),
            (5., 11., 41., 43.),
            (6., 10., 43., 48.),
        ] {
            surface(
                l,
                r,
                a,
                b,
                6.25,
                [0.064 * intensity, 0.23 * intensity, 0.35 * intensity, 0.94],
            );
        }
        // Stagger narrow glints along the measured current. Low discharge moves slower.
        let phase = ((tick % 1200) as f32 + blend) * f32::from(flow) * 0.06;
        for (offset, x, len) in [
            (0., 5.1, 3.2),
            (7., 8.8, 2.4),
            (15., 6.4, 4.2),
            (21., 9.9, 2.9),
            (28., 7.6, 2.1),
        ] {
            let u = (offset + phase).rem_euclid(36.);
            let z = if direction > 0 { 6. + u } else { 42. - u };
            let a = (z - len * 0.5).max(7.1);
            let b = (z + len * 0.5).min(40.9);
            if b > a {
                surface(
                    x,
                    x + 0.68,
                    a,
                    b,
                    6.31,
                    [0.34 * intensity, 0.62 * intensity, 0.76 * intensity, 0.92],
                );
            }
        }
    }
    for at in mode.flowing_pipe_cells() {
        let Some(base) = visible(at, 42.0) else {
            continue;
        };
        let Some(state) = world.block(at) else {
            continue;
        };
        let (u, v) = match state {
            content::WOODEN_WATER_PIPE | content::WOODEN_WATER_VALVE_OPEN => (Vec3::X, Vec3::Z),
            content::WOODEN_WATER_PIPE_Z | content::WOODEN_WATER_VALVE_OPEN_Z => (Vec3::Z, Vec3::X),
            content::WIDE_WATER_PIPE => (Vec3::X, Vec3::Z),
            content::WIDE_WATER_PIPE_Z => (Vec3::Z, Vec3::X),
            _ => continue,
        };
        let start = base + Vec3::new(0.5, 0.75, 0.5);
        let length = u * 0.34;
        let width = v * 0.024;
        let shade = light(start.to_array());
        quad(
            [
                start - length - width,
                start - length + width,
                start + length + width,
                start + length - width,
            ],
            [shade * 0.24, shade * 0.67, shade * 0.88, 0.66],
            u32::MAX,
        );
    }
    let right = Vec3::new(-facing.z, 0.0, facing.x).normalize_or_zero() * 0.023;
    for sprinkler in mode.active_sprinklers() {
        let Some(base) = visible(sprinkler, 40.0) else {
            continue;
        };
        let Some(state @ content::WOODEN_SPRINKLER..=content::WOODEN_SPRINKLER_WEST) =
            world.block(sprinkler)
        else {
            continue;
        };
        let face = engine_core::HorizontalFacing::ALL[(state - content::WOODEN_SPRINKLER) as usize];
        let [x, _, z] = face.rotate([1, 0, 0]);
        let start = base + Vec3::new(0.5 + x as f32 / 16.0, 0.125, 0.5 + z as f32 / 16.0);
        let shade = light(start.to_array());
        for index in 0..12 {
            let age = ((tick + index * 7) % 20) as f32 / 20.0 + blend / 20.0;
            let angle = index as f32 * 2.399_963_1;
            let velocity = Vec3::new(angle.cos(), 0.0, angle.sin());
            let center = start + velocity * age * 0.70 - Vec3::Y * (0.12 + age * age * 2.1);
            let streak = Vec3::Y * (0.04 + age * 0.095);
            quad(
                [
                    center - right,
                    center - right - streak,
                    center + right - streak,
                    center + right,
                ],
                [0.40 * shade, 0.68 * shade, 0.91 * shade, 0.76],
                u32::MAX,
            );
        }
    }
}

pub(crate) fn fertilizer_vat_item_model() -> &'static [Vertex] {
    static MODEL: OnceLock<Vec<Vertex>> = OnceLock::new();
    MODEL.get_or_init(|| {
        let mut vertices = vessel_geometry(visual_str!("models/t1/fertilizer_vat/item.json"));
        let layer = crate::materials::face_layer(content::FERTILIZER_VAT, 0);
        for vertex in &mut vertices {
            vertex.layer = layer;
        }
        vertices
    })
}

pub(crate) fn timber_item_model() -> &'static [Vertex] {
    static MODEL: OnceLock<Vec<Vertex>> = OnceLock::new();
    MODEL.get_or_init(|| {
        let mut vertices = vessel_geometry(visual_str!("models/t1/wood_timber_machine/item.json"));
        let layer = crate::materials::face_layer(content::WOOD_TIMBER_MACHINE, 0);
        for vertex in &mut vertices {
            vertex.layer = layer;
        }
        vertices
    })
}

fn waterwheel_position([x, y, z]: [f32; 3], base: [f32; 3], turned: bool) -> [f32; 3] {
    let z = z - 1.0;
    let (x, z) = if turned { (1.0 - z, x) } else { (x, z) };
    [base[0] + x, base[1] + y - 1.0, base[2] + z]
}

fn waterwheel_geometry(vertices: &mut Vec<Vertex>, base: [f32; 3], turned: bool) {
    static SUPPORT: OnceLock<Vec<Vertex>> = OnceLock::new();
    let support = SUPPORT.get_or_init(|| {
        vessel_geometry(visual_str!(
            "models/t1/first_route/wooden_waterwheel/support.json"
        ))
    });
    let layer = crate::materials::face_layer(content::WOODEN_WATERWHEEL, 0);
    vertices.extend(support.iter().map(|vertex| Vertex {
        position: waterwheel_position(vertex.position, base, turned),
        layer,
        ..*vertex
    }));
}

/// The registered item is the complete wheel scaled to one block. Its axle
/// runs along X in the world, so turn the whole assembly towards the viewer.
pub(crate) fn waterwheel_item_model() -> &'static [Vertex] {
    static WHEEL: OnceLock<Vec<Vertex>> = OnceLock::new();
    WHEEL.get_or_init(|| {
        let state = content::WOODEN_WATERWHEEL;
        let mut model = bound_model_or_box(
            state,
            crate::materials::face_layer(state, 0),
            [1. / 3., 0., 0.],
            [2. / 3., 1., 1.],
        );
        for vertex in &mut model {
            let [x, y, z] = vertex.position;
            vertex.position = [1. - z, y, x];
        }
        model
    })
}

pub(crate) fn short_axle_model() -> &'static [Vertex] {
    static AXLE: OnceLock<Vec<Vertex>> = OnceLock::new();
    AXLE.get_or_init(|| {
        let state = content::SHORT_AXLE;
        bound_model_or_box(
            state,
            surface_layer(state, [0, 1, 0], false),
            [0., 0.375, 0.375],
            [1., 0.625, 0.625],
        )
    })
}

// Keep the registered end fittings only on exposed ends. Stretch the
// four longitudinal faces to the seam with no internal cap or extra ring.
fn shaft_model(joined: [bool; 2]) -> &'static [Vertex] {
    if joined == [false, false] {
        return short_axle_model();
    }
    static SHAPES: [OnceLock<Vec<Vertex>>; 3] = [const { OnceLock::new() }; 3];
    let key = usize::from(joined[0]) + 2 * usize::from(joined[1]);
    SHAPES[key - 1].get_or_init(|| {
        // short_axle_voxels has 3-pixel collars at both ends of a 16-pixel shaft.
        let mut mesh = Vec::new();
        for face in short_axle_model().chunks_exact(6) {
            let [[lo, _, _], [hi, _, _]] = mesh_bounds(face);
            if (joined[0] && hi <= 3. / 16.) || (joined[1] && lo >= 13. / 16.) {
                continue;
            }
            mesh.extend(face.iter().copied().map(|mut v| {
                if joined[0] && v.position[0] == 3. / 16. {
                    v.position[0] = 0.;
                }
                if joined[1] && v.position[0] == 13. / 16. {
                    v.position[0] = 1.;
                }
                v
            }));
        }
        mesh
    })
}

fn waterwheel_rotor() -> &'static [Vertex] {
    static ROTOR: OnceLock<Vec<Vertex>> = OnceLock::new();
    ROTOR.get_or_init(|| {
        vessel_geometry(visual_str!(
            "models/t1/first_route/wooden_waterwheel/rotor.json"
        ))
    })
}

fn waterwheel_shaft() -> &'static [Vertex] {
    static SHAFT: OnceLock<Vec<Vertex>> = OnceLock::new();
    SHAFT.get_or_init(|| {
        vessel_geometry(visual_str!(
            "models/t1/first_route/wooden_waterwheel/shaft.json"
        ))
    })
}

pub fn mark_wheat_cut(vertices: &mut Vec<crate::actor::ActorVertex>, cells: &[BlockPosition]) {
    const INSET: f32 = 0.07;
    const WIDTH: f32 = 0.025;
    for &BlockPosition([x, y, z]) in cells {
        let (x, z) = (x as f32, z as f32);
        let height = y as f32 - 1.0 / 16.0 + 0.015;
        let [near, far] = [INSET, 1.0 - INSET];
        for [x0, x1, z0, z1] in [
            [near, far, near, near + WIDTH],
            [near, far, far - WIDTH, far],
            [near, near + WIDTH, near, far],
            [far - WIDTH, far, near, far],
        ] {
            for (dx, dz) in [(x0, z0), (x0, z1), (x1, z0), (x1, z0), (x0, z1), (x1, z1)] {
                vertices.push(crate::actor::ActorVertex {
                    position: [x + dx, height, z + dz, 1.0],
                    color: [0.89, 0.66, 0.25, 0.82],
                    uv: [0.0; 2],
                    tile: u32::MAX,
                });
            }
        }
    }
}

fn bellows_base() -> &'static [Vertex] {
    static BASE: OnceLock<Vec<Vertex>> = OnceLock::new();
    BASE.get_or_init(|| vessel_geometry(visual_str!("models/t1/wooden_bellows/fixed.json")))
}

fn bellows_position(
    local: glam::Vec3,
    base: [f32; 3],
    facing: engine_core::HorizontalFacing,
) -> glam::Vec3 {
    let [x, y, z] = local.to_array();
    let oriented = match facing {
        engine_core::HorizontalFacing::North => [x, y, z],
        engine_core::HorizontalFacing::East => [1.0 - z, y, x],
        engine_core::HorizontalFacing::South => [1.0 - x, y, 1.0 - z],
        engine_core::HorizontalFacing::West => [z, y, 1.0 - x],
    };
    glam::Vec3::from(oriented) + glam::Vec3::from(base)
}

pub fn moving_bellows(
    vertices: &mut Vec<crate::actor::ActorVertex>,
    mode: &Survival,
    world: &World<DenseSection>,
    camera: Player,
    blend: f32,
    light: impl Fn([f32; 3]) -> f32,
) {
    static UPPER: OnceLock<Vec<Vertex>> = OnceLock::new();
    static FOLD: OnceLock<Vec<Vertex>> = OnceLock::new();
    let eye = glam::Vec3::from(camera.eye());
    let forward = glam::Vec3::from(camera.direction());
    for at in mode.bellows() {
        let Some(state) = world.block(at) else {
            continue;
        };
        let Some(facing) = engine_core::large_kiln::bellows_facing(state) else {
            continue;
        };
        let base = at.0.map(|value| value as f32);
        let to = glam::Vec3::from(base) + glam::Vec3::splat(0.5);
        if (to - eye).dot(forward) < -2.0 {
            continue;
        }
        let fold = mode
            .bellows_drive_angle(world, at, blend)
            .map_or(0.0, |phase| (1.0 - phase.cos()) * 0.5);
        let pivot = glam::Vec3::new(8.0, 9.0, 4.0) / 16.0;
        let hinge = glam::Quat::from_rotation_x(-24.0_f32.to_radians() * fold);
        let lift = |point| pivot + hinge * (point - pivot);
        let layer = crate::materials::face_layer(state, 0);
        let light_level = light([base[0] + 0.5, base[1] + 0.8, base[2] + 0.5]);
        let put = |vertex: &Vertex, point: glam::Vec3| {
            let shade = light_level * vertex.light;
            crate::actor::ActorVertex {
                position: bellows_position(point, base, facing).extend(1.0).to_array(),
                color: [shade, shade, shade, 1.0],
                uv: vertex.uv,
                tile: layer,
            }
        };
        let upper = UPPER
            .get_or_init(|| vessel_geometry(visual_str!("models/t1/wooden_bellows/upper.json")));
        let gusset = FOLD.get_or_init(|| {
            vessel_geometry(visual_str!("models/t1/wooden_bellows/gusset_closed.json"))
        });
        vertices.extend(
            upper
                .iter()
                .map(|vertex| put(vertex, lift(glam::Vec3::from(vertex.position)))),
        );
        vertices.extend(gusset.iter().map(|vertex| {
            let point = glam::Vec3::from(vertex.position);
            // The leather's lower edge stays on the fixed platform while the upper edge follows the lid.
            let weight = ((point.y * 16.0 - 6.0) / 3.0).clamp(0.0, 1.0);
            put(vertex, point.lerp(lift(point), weight))
        }));
    }
}

pub fn wooden_carts(
    vertices: &mut Vec<crate::actor::ActorVertex>,
    mode: &Survival,
    world: &World<DenseSection>,
    camera: Player,
    blend: f32,
    light: impl Fn([f32; 3]) -> f32,
) {
    static BODY: OnceLock<Vec<Vertex>> = OnceLock::new();
    static LEFT: OnceLock<Vec<Vertex>> = OnceLock::new();
    static RIGHT: OnceLock<Vec<Vertex>> = OnceLock::new();
    static STAND: OnceLock<Vec<Vertex>> = OnceLock::new();
    static CARGO: OnceLock<Vec<Vertex>> = OnceLock::new();
    let layer = crate::materials::face_layer(content::WOODEN_WATERWHEEL, 0);
    let eye = glam::Vec3::from(camera.eye());
    let forward = glam::Vec3::from(camera.direction());
    for (id, cart) in mode.wooden_carts() {
        let (center, yaw, wheel_turn) = cart.render_pose(blend);
        let delta = glam::Vec3::from(center) - eye;
        if delta.dot(forward) < -2.0 || world.block(cart.cell()).is_none() {
            continue;
        }
        let position = glam::Vec3::from(center);
        let rotation = glam::Quat::from_rotation_y(yaw);
        let anchor = glam::Vec3::new(0.5, 0.0, 1.0);
        let light_level = light(center);
        let put = |vertex: &Vertex, point: glam::Vec3| {
            let world = position + rotation * (point - anchor);
            let shade = light_level * vertex.light;
            crate::actor::ActorVertex {
                position: world.extend(1.0).to_array(),
                color: [shade, shade, shade, 1.0],
                uv: vertex.uv,
                tile: layer,
            }
        };
        let body = BODY.get_or_init(|| {
            vessel_geometry(visual_str!("models/t1/workshop/wooden_cart/body.json"))
        });
        let stand = (mode.towing_cart() != Some(id)).then(|| {
            STAND.get_or_init(|| {
                vessel_geometry(visual_str!(
                    "models/t1/workshop/wooden_cart/park_stand.json"
                ))
            })
        });
        let cargo = cart.cargo().iter().any(Option::is_some).then(|| {
            CARGO.get_or_init(|| {
                vessel_geometry(visual_str!(
                    "models/t1/workshop/wooden_cart/cargo_demo.json"
                ))
            })
        });
        vertices.extend(
            body.iter()
                .chain(stand.into_iter().flatten())
                .chain(cargo.into_iter().flatten())
                .map(|vertex| put(vertex, glam::Vec3::from(vertex.position))),
        );

        let tires = [
            LEFT.get_or_init(|| {
                vessel_geometry(visual_str!(
                    "models/t1/workshop/wooden_cart/wheel_left.json"
                ))
            }),
            RIGHT.get_or_init(|| {
                vessel_geometry(visual_str!(
                    "models/t1/workshop/wooden_cart/wheel_right.json"
                ))
            }),
        ];
        let spin = glam::Quat::from_rotation_x(-wheel_turn);
        for (wheel, x) in tires.into_iter().zip([2.0, 14.0]) {
            let hub = glam::Vec3::new(x, 5.0, 19.0) / 16.0;
            vertices.extend(wheel.iter().map(|vertex| {
                let rotated = hub + spin * (glam::Vec3::from(vertex.position) - hub);
                put(vertex, rotated)
            }));
        }
    }
}

// The race sits in the three reserved rim cells. Its end collars stay in
// place when a valve closes, independently of the rotor and actual discharge.
fn race_models(ends: [bool; 2]) -> impl Iterator<Item = &'static Vertex> {
    static BED: OnceLock<Vec<Vertex>> = OnceLock::new();
    static CAP_A: OnceLock<Vec<Vertex>> = OnceLock::new();
    static CAP_B: OnceLock<Vec<Vertex>> = OnceLock::new();
    let bed = BED.get_or_init(|| {
        vessel_geometry(visual_str!(
            "models/t1/first_route/wooden_waterwheel/race.json"
        ))
    });
    let a = (!ends[0]).then(|| {
        CAP_A.get_or_init(|| {
            vessel_geometry(visual_str!(
                "models/t1/first_route/wooden_waterwheel/race_cap_z0.json"
            ))
        })
    });
    let b = (!ends[1]).then(|| {
        CAP_B.get_or_init(|| {
            vessel_geometry(visual_str!(
                "models/t1/first_route/wooden_waterwheel/race_cap_z48.json"
            ))
        })
    });
    bed.iter()
        .chain(a.into_iter().flatten())
        .chain(b.into_iter().flatten())
}

pub fn rotating_waterwheels(
    vertices: &mut Vec<crate::actor::ActorVertex>,
    mode: &Survival,
    world: &World<DenseSection>,
    camera: Player,
    blend: f32,
    light: impl Fn([f32; 3]) -> f32,
) {
    static WITH_BUCKETS: OnceLock<Vec<Vertex>> = OnceLock::new();
    let layer = crate::materials::face_layer(content::WOODEN_WATERWHEEL, 0);
    let pivot = glam::Vec3::new(0.5, 1.5, 1.5);
    let eye = glam::Vec3::from(camera.eye());
    let forward = glam::Vec3::from(camera.direction());
    use engine_core::farmstead::transmission as drive;
    use glam::{Mat3, Vec3};
    let unit = |i: usize| Vec3::from(drive::DIR[i].map(|v| v as f32));
    for (at, state, joined) in world.transmission_parts() {
        let center = Vec3::from(at.0.map(|v| v as f32)) + Vec3::splat(0.5);
        let offset = center - eye;
        if offset.dot(forward) < -1. || offset.length_squared() > 128. * 128. {
            continue;
        }
        let angle = mode.shaft_angle(world, at, blend).unwrap_or(0.);
        let brightness = light(center.to_array());
        let (model, rotation) = if drive::is_shaft(state) {
            let alignment = match drive::axis(state) {
                1 => Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2),
                2 => Mat3::from_rotation_y(-std::f32::consts::FRAC_PI_2),
                _ => Mat3::IDENTITY,
            };
            (
                shaft_model(joined),
                alignment * Mat3::from_rotation_x(-angle),
            )
        } else {
            let base = drive::base(state);
            let rot = match base {
                content::WOODEN_ELBOW => {
                    let (a, b) = drive::elbow(state);
                    let (x, z) = (-unit(a), unit(b));
                    Mat3::from_cols(x, z.cross(x), z)
                }
                content::WOODEN_SPLITTER => match state - base {
                    1 => Mat3::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                    2 => Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2),
                    _ => Mat3::IDENTITY,
                },
                _ => {
                    let axis = match drive::axis(state) {
                        1 => Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2),
                        2 => Mat3::from_rotation_y(-std::f32::consts::FRAC_PI_2),
                        _ => Mat3::IDENTITY,
                    };
                    axis * Mat3::from_rotation_x(if state >= content::CLUTCH_OPEN {
                        std::f32::consts::FRAC_PI_2
                    } else {
                        0.
                    })
                }
            };
            let Some(model) = carried_block_model(base) else {
                continue;
            };
            (model, rot)
        };
        vertices.extend(model.iter().map(|v| {
            let p = center + rotation * (Vec3::from(v.position) - Vec3::splat(0.5));
            let shade = brightness * v.light;
            crate::actor::ActorVertex {
                position: p.extend(1.).to_array(),
                color: [shade, shade, shade, 1.],
                uv: v.uv,
                tile: v.layer,
            }
        }));
    }
    for rotation in mode.farm_wheels() {
        let wheel = rotation.wheel;
        let base = wheel.center.0.map(|c| c as f32);
        let delta = glam::Vec3::from(base) + glam::Vec3::splat(0.5) - eye;
        if delta.dot(forward) < -2.0
            || !world
                .block(wheel.center)
                .is_some_and(engine_core::farmstead::is_waterwheel)
        {
            continue;
        }
        let rotor = if mode.wheel_buckets(wheel.center) {
            WITH_BUCKETS.get_or_init(|| {
                vessel_geometry(visual_str!(
                    "models/t1/first_route/wooden_waterwheel/rotor_with_buckets.json"
                ))
            })
        } else {
            waterwheel_rotor()
        };
        let turn = glam::Quat::from_rotation_x(-rotation.angle(blend));
        let turned = wheel.facing == engine_core::HorizontalFacing::East;
        let brightness = light(base.map(|coordinate| coordinate + 0.5));
        if !mode.wheel_buckets(wheel.center) && delta.length_squared() < 96. * 96. {
            let ends = wheel.race_ends(world);
            if ends.contains(&true) {
                let shade = light([base[0] + 0.5, base[1] - 0.52, base[2] + 0.5]);
                vertices.extend(race_models(ends).map(|v| {
                    let [x, y, z] = waterwheel_position(v.position, base, turned);
                    let l = shade * v.light;
                    crate::actor::ActorVertex {
                        position: [x, y, z, 1.],
                        uv: v.uv,
                        color: [l, l, l, 1.],
                        tile: layer,
                    }
                }));
            }
        }
        vertices.extend(rotor.iter().chain(waterwheel_shaft()).map(|vertex| {
            let point = pivot + turn * (glam::Vec3::from(vertex.position) - pivot);
            let [x, y, z] = waterwheel_position(point.to_array(), base, turned);
            let shade = brightness * vertex.light;
            crate::actor::ActorVertex {
                position: [x, y, z, 1.0],
                color: [shade, shade, shade, 1.0],
                uv: vertex.uv,
                tile: layer,
            }
        }));
    }
}

fn oil_lamp_geometry(
    vertices: &mut Vec<Vertex>,
    base: [f32; 3],
    lamp: engine_core::lamp::LampState,
) {
    static STANDING: OnceLock<Vec<Vertex>> = OnceLock::new();
    static HANGING: OnceLock<Vec<Vertex>> = OnceLock::new();
    let cell = lamp.model();
    let cache = if lamp.hanging { &HANGING } else { &STANDING };
    let model = cache.get_or_init(|| {
        bound_model_or_box(
            cell,
            surface_layer(cell, [0, 1, 0], false),
            [0.18, 0.0, 0.12],
            [0.82, 0.44, 0.88],
        )
    });
    let anchored = |[x, y, z]: [f32; 3]| {
        let (x, z) = match lamp.facing {
            engine_core::HorizontalFacing::North => (x, z),
            engine_core::HorizontalFacing::East => (1.0 - z, x),
            engine_core::HorizontalFacing::South => (1.0 - x, 1.0 - z),
            engine_core::HorizontalFacing::West => (z, 1.0 - x),
        };
        [base[0] + x, base[1] + y, base[2] + z]
    };
    vertices.extend(model.iter().map(|vertex| Vertex {
        position: anchored(vertex.position),
        ..*vertex
    }));
    if lamp.lit {
        let mid = [0.5, 7.0 / 16.0, 3.0 / 16.0];
        let layer = surface_layer(FIRE, [0, 0, 1], true);
        for [dx, dz] in [[0.075, 0.0], [0.0, 0.075]] {
            let [x, y, z] = mid;
            cutout_plane(
                vertices,
                [
                    [x - dx, y, z - dz],
                    [x + dx, y, z + dz],
                    [x - dx, y + 0.19, z - dz],
                    [x + dx, y + 0.19, z + dz],
                ]
                .map(anchored),
                layer,
            );
        }
    }
}

fn shelter_geometry(vertices: &mut Vec<Vertex>, base: [f32; 3], state: BlockState) {
    use engine_core::shelter::{
        POST_BOUNDS, ROOF_BOUNDS, is_post, post_shift, roof_beam, roof_corner,
    };
    static POST: OnceLock<Vec<Vertex>> = OnceLock::new();
    static ROOF: OnceLock<Vec<Vertex>> = OnceLock::new();
    let load = |block, [min, max]: [[f32; 3]; 2]| {
        bound_model_or_box(block, crate::materials::face_layer(block, 0), min, max)
    };
    let mut append = |mesh: &[Vertex], height_scale: f32, [dx, dz]: [f32; 2]| {
        vertices.extend(mesh.iter().map(|vertex| {
            let [x, y, z] = vertex.position;
            Vertex {
                position: [
                    base[0] + x + dx,
                    base[1] + y * height_scale,
                    base[2] + z + dz,
                ],
                ..*vertex
            }
        }))
    };
    if is_post(state) || roof_corner(state) {
        let scale = if is_post(state) {
            1.0
        } else {
            ROOF_BOUNDS[0][1]
        };
        append(
            POST.get_or_init(|| load(content::SHELTER_POST, POST_BOUNDS)),
            scale,
            post_shift(state),
        );
    }
    if !is_post(state) {
        append(
            ROOF.get_or_init(|| load(content::SHELTER_ROOF, ROOF_BOUNDS)),
            1.0,
            [0.0; 2],
        );
    }
    if roof_beam(state) {
        let post = POST.get_or_init(|| load(content::SHELTER_POST, POST_BOUNDS));
        vertices.extend(post.iter().map(|vertex| {
            let [x, y, z] = vertex.position;
            Vertex {
                position: [base[0] + 1.0 - y, base[1] + (x - 0.375) * 3.0, base[2] + z],
                ..*vertex
            }
        }));
    }
}

pub(crate) fn livestock_fixture_model(state: BlockState) -> &'static [Vertex] {
    static FEED: OnceLock<Vec<Vertex>> = OnceLock::new();
    static WATER: OnceLock<Vec<Vertex>> = OnceLock::new();
    static TRAY: OnceLock<Vec<Vertex>> = OnceLock::new();
    static VAT: OnceLock<Vec<Vertex>> = OnceLock::new();
    let (model, front, back) = match state {
        content::FEED_TROUGH => (&FEED, 3.0, 13.0),
        content::WATER_TROUGH => (&WATER, 3.0, 13.0),
        content::MANURE_TRAY => (&TRAY, 1.0, 14.0),
        content::TANNING_VAT => (&VAT, 1.0, 15.0),
        _ => unreachable!("expected the canonical livestock fixture state"),
    };
    model.get_or_init(|| {
        bound_model_or_box(
            state,
            surface_layer(state, [0, 1, 0], false),
            [1.0 / 16.0, 0.0, front / 16.0],
            [15.0 / 16.0, content::vertical_bounds(state)[1], back / 16.0],
        )
    })
}

fn trough_contents_geometry(
    vertices: &mut Vec<Vertex>,
    base: [f32; 3],
    facing: engine_core::HorizontalFacing,
    contents: TroughContents,
) {
    use engine_core::FeedFamily;
    let quantity = contents.points();
    if quantity == 0 {
        return;
    }
    let (top, layer, region) = match contents {
        TroughContents::Water(_) => (
            7.5,
            surface_layer(FluidKind::Water.source(), [0, 1, 0], false),
            [0.0, 0.0, 16.0, 16.0],
        ),
        TroughContents::Feed { family, .. } => (
            5.75,
            surface_layer(content::FEED_TROUGH, [0, 1, 0], false),
            match family {
                FeedFamily::Hay => [0.5, 4.5, 3.5, 7.5],
                FeedFamily::Grain => [4.5, 4.5, 7.5, 7.5],
                FeedFamily::Mash => [8.5, 4.5, 11.5, 7.5],
            },
        ),
    };
    let fullness = f32::from(quantity.min(contents.capacity())) / f32::from(contents.capacity());
    let height = (3.15 + (top - 3.15) * fullness) / 16.0;
    let start = vertices.len();
    cuboid(
        vertices,
        [3.125 / 16.0, height, 5.125 / 16.0],
        [12.875 / 16.0, height, 10.875 / 16.0],
        |normal| normal == [0, 1, 0],
        |_| layer,
    );
    let [left, top, right, bottom] = region;
    for vertex in &mut vertices[start..] {
        let rotated = facing.rotate_in_cell(vertex.position);
        vertex.position = std::array::from_fn(|i| base[i] + rotated[i]);
        let [u, v] = vertex.uv;
        vertex.uv = [
            (left + u * (right - left)) / 16.0,
            (top + v * (bottom - top)) / 16.0,
        ];
    }
}

fn add_recessed_model(
    vertices: &mut Vec<Vertex>,
    model: &[Vertex],
    base: [f32; 3],
    cell: [u32; 3],
    facing: engine_core::HorizontalFacing,
    emission: u8,
) -> LitModel {
    use engine_core::HorizontalFacing::{East, North, South, West};
    let first = vertices.len();
    vertices.extend(model.iter().map(|vertex| {
        let [x, y, z] = vertex.position;
        let position = match facing {
            North => [x, y, z],
            East => [1.0 - z, y, x],
            South => [1.0 - x, y, 1.0 - z],
            West => [z, y, 1.0 - x],
        };
        Vertex {
            position: std::array::from_fn(|axis| base[axis] + position[axis]),
            ..*vertex
        }
    }));
    LitModel {
        vertices: first..vertices.len(),
        cell,
        lighting: ModelLighting::Recessed {
            front: facing.front(),
            emission,
        },
    }
}

fn brick_charcoal_pit_model(phase: BlockState) -> &'static [Vertex] {
    static MODELS: OnceLock<[Vec<Vertex>; 5]> = OnceLock::new();
    let index = ((phase - content::BRICK_CHARCOAL_PIT) / 4) as usize;
    &MODELS.get_or_init(|| {
        std::array::from_fn(|index| {
            let state = content::BRICK_CHARCOAL_PIT + index as BlockState * 4;
            let layer = crate::materials::face_layer(state, 0);
            let mut model = bound_model_or_box(state, layer, [0.0; 3], [1.0; 3]);
            if state == content::BRICK_CHARCOAL_PIT_LIT {
                let logs = vessel_geometry(visual_str!("models/t1/brick_charcoal_pit/logs.json"));
                model.extend(logs.into_iter().map(|vertex| Vertex { layer, ..vertex }));
                small_flame(&mut model, [0.0, 0.21, -0.046], 0.42);
            }
            model
        })
    })[index]
}

fn brick_mold_model(state: BlockState) -> &'static [Vertex] {
    static MODELS: OnceLock<[Vec<Vertex>; 9]> = OnceLock::new();
    &MODELS.get_or_init(|| {
        let layer = crate::materials::face_layer(content::BRICK_MOLD, 0);
        let base = bound_model_or_box(
            content::BRICK_MOLD,
            layer,
            [0.0625, 0.0, 0.125],
            [0.9375, 0.25, 0.875],
        );
        let wet = [
            visual_str!("models/t1/workshop/brick_mold/wet_slot_1.json"),
            visual_str!("models/t1/workshop/brick_mold/wet_slot_2.json"),
            visual_str!("models/t1/workshop/brick_mold/wet_slot_3.json"),
            visual_str!("models/t1/workshop/brick_mold/wet_slot_4.json"),
        ]
        .map(vessel_geometry);
        let dry = [
            visual_str!("models/t1/workshop/brick_mold/dry_slot_1.json"),
            visual_str!("models/t1/workshop/brick_mold/dry_slot_2.json"),
            visual_str!("models/t1/workshop/brick_mold/dry_slot_3.json"),
            visual_str!("models/t1/workshop/brick_mold/dry_slot_4.json"),
        ]
        .map(vessel_geometry);
        std::array::from_fn(|index| {
            let mut model = base.clone();
            if index > 0 {
                let (parts, count) = if index <= wet.len() {
                    (&wet, index)
                } else {
                    (&dry, index - wet.len())
                };
                model.extend(
                    parts[..count]
                        .iter()
                        .flatten()
                        .map(|vertex| Vertex { layer, ..*vertex }),
                );
            }
            model
        })
    })[(state - content::BRICK_MOLD) as usize]
}

fn brick_dryer_model(phase: BlockState) -> &'static [Vertex] {
    static MODELS: OnceLock<[Vec<Vertex>; 2]> = OnceLock::new();
    &MODELS.get_or_init(|| {
        [content::BRICK_DRYER_CORE, content::BRICK_DRYER_CORE_LIT].map(|state| {
            bound_model_or_box(
                state,
                crate::materials::face_layer(state, 0),
                [0.0; 3],
                [1.0; 3],
            )
        })
    })[usize::from(phase == content::BRICK_DRYER_CORE_LIT)]
}

fn brick_oven_model(lit: bool) -> &'static [Vertex] {
    static MODELS: OnceLock<[Vec<Vertex>; 2]> = OnceLock::new();
    &MODELS.get_or_init(|| {
        [content::BRICK_OVEN, content::BRICK_OVEN_LIT].map(|state| {
            bound_model_or_box(
                state,
                crate::materials::face_layer(state, 0),
                [0.0; 3],
                [1.0; 3],
            )
        })
    })[usize::from(lit)]
}

fn large_kiln_core_model(phase: BlockState) -> &'static [Vertex] {
    static MODELS: OnceLock<[Vec<Vertex>; 2]> = OnceLock::new();
    &MODELS.get_or_init(|| {
        [content::LARGE_KILN_CORE, content::LARGE_KILN_CORE_LIT].map(|state| {
            bound_model_or_box(
                state,
                crate::materials::face_layer(state, 0),
                [0.0; 3],
                [1.0; 3],
            )
        })
    })[usize::from(phase == content::LARGE_KILN_CORE_LIT)]
}

fn kiln_core_model(phase: BlockState) -> &'static [Vertex] {
    static MODELS: OnceLock<[Vec<Vertex>; 4]> = OnceLock::new();
    let index = ((phase - content::KILN_CORE) / 4) as usize;
    &MODELS.get_or_init(|| {
        std::array::from_fn(|index| {
            let state = content::KILN_CORE + index as BlockState * 4;
            bound_model_or_box(
                state,
                crate::materials::face_layer(state, 0),
                [0.0; 3],
                [1.0; 3],
            )
        })
    })[index]
}

pub(crate) fn structure_preview_model(blueprint: engine_core::MultiblockBlueprint) -> Vec<Vertex> {
    let mut vertices = Vec::new();
    if blueprint.controller_block == content::KILN_CORE
        && let Some(shape) = formed_geometry().get(&blueprint.controller_block)
        && let Some(layer) = crate::materials::formed_layer(content::KILN_CORE_FIRED)
    {
        for (cell, piece) in shape {
            vertices.extend(piece.iter().map(|vertex| Vertex {
                position: std::array::from_fn(|axis| cell[axis] as f32 + vertex.position[axis]),
                layer,
                ..*vertex
            }));
        }
        return vertices;
    }
    let occupied: BTreeSet<_> = blueprint.cells().map(|(at, _)| at).collect();
    for (at, state) in blueprint.cells() {
        let base = at.map(|coordinate| coordinate as f32);
        if let Some(model) = content::kiln_core(state)
            .map(|(phase, _)| kiln_core_model(phase))
            .or_else(|| {
                content::brick_charcoal_pit(state).map(|(phase, _)| brick_charcoal_pit_model(phase))
            })
            .or_else(|| {
                content::large_kiln_core(state).map(|(phase, _)| large_kiln_core_model(phase))
            })
            .or_else(|| content::brick_dryer_core(state).map(|(phase, _)| brick_dryer_model(phase)))
        {
            vertices.extend(model.iter().map(|vertex| Vertex {
                position: std::array::from_fn(|axis| base[axis] + vertex.position[axis]),
                ..*vertex
            }));
        } else {
            cuboid(
                &mut vertices,
                base,
                base.map(|value| value + 1.0),
                |normal| !occupied.contains(&std::array::from_fn(|axis| at[axis] + normal[axis])),
                |normal| surface_layer(state, normal, false),
            );
        }
    }
    vertices
}

pub(crate) fn placed_cup_model(state: BlockState) -> &'static [Vertex] {
    if (content::PLACED_GLASS..=content::PLACED_GLASS_LAST).contains(&state) {
        static GLASS: OnceLock<[Vec<Vertex>; 5]> = OnceLock::new();
        return &GLASS.get_or_init(|| {
            std::array::from_fn(|i| {
                let state = content::PLACED_GLASS + i as u32;
                bound_model_or_box(
                    state,
                    crate::materials::face_layer(state, 0),
                    [0.3125, 0., 0.3125],
                    [0.6875, 0.4375, 0.6875],
                )
            })
        })[(state - content::PLACED_GLASS) as usize];
    }
    static MODELS: OnceLock<[Vec<Vertex>; 4]> = OnceLock::new();
    &MODELS.get_or_init(|| {
        std::array::from_fn(|index| {
            let block = content::PLACED_CUP + index as BlockState;
            bound_model_or_box(
                block,
                crate::materials::face_layer(block, 0),
                [4.0 / 16.0, 0.0, 5.0 / 16.0],
                [14.0 / 16.0, 5.0 / 16.0, 11.0 / 16.0],
            )
        })
    })[(state - content::PLACED_CUP) as usize]
}

pub(crate) fn cutting_board_model() -> &'static [Vertex] {
    static BOARD: OnceLock<Vec<Vertex>> = OnceLock::new();
    BOARD.get_or_init(|| {
        bound_model_or_box(
            content::CUTTING_BOARD,
            surface_layer(content::CUTTING_BOARD, [0, 1, 0], false),
            [1.0 / 16.0, 0.0, 1.0 / 16.0],
            [15.0 / 16.0, 1.0 / 16.0, 15.0 / 16.0],
        )
    })
}

fn cutting_board_geometry(
    vertices: &mut Vec<Vertex>,
    [x, y, z]: [f32; 3],
    block: BlockState,
    food: &MountedItemMeshes,
) {
    vertices.extend(cutting_board_model().iter().map(|vertex| Vertex {
        position: [
            x + vertex.position[0],
            y + vertex.position[1],
            z + vertex.position[2],
        ],
        ..*vertex
    }));
    if let Some(item) = content::cutting_board_input(block) {
        vertices.extend(food.get(item).iter().map(|v| Vertex {
            position: [x + v.position[0], y + v.position[1], z + v.position[2]],
            ..*v
        }));
    }
}

const BOARD_FOOD: [content::Item; 2] = [content::Item::Fish, content::Item::BoneInMutton];

#[derive(Default)]
pub(crate) struct MountedItemMeshes(Vec<(content::Item, Vec<Vertex>)>);

impl MountedItemMeshes {
    pub(crate) fn from_pixels(pixels: &[u8], large_icons: &crate::materials::LargeIcons) -> Self {
        use crate::materials::{TILE_BYTES, item_sprite, large_icon_or};

        let mut models = Vec::new();
        for item in BOARD_FOOD
            .into_iter()
            .chain(engine_core::grill_display_items())
            .chain(engine_core::preservation::display_items())
            .chain(engine_core::kitchen::daily_food().filter(|&item| {
                !kitchen_surface::has_model(item)
                    && crate::materials::meal_surface_layer(item).is_none()
            }))
        {
            if models.iter().any(|(entry, _)| *entry == item) {
                continue;
            }
            let Some(layer) = item_sprite(item) else {
                continue;
            };
            let start = layer as usize * TILE_BYTES;
            let [x, y, z] = [0.425, 1.5 / 16.0 + 0.006, 0.495];
            let [width, depth] = [0.59, 0.61];
            let vertices = crate::actor::extrude_sprite(
                layer,
                large_icon_or(large_icons, layer, &pixels[start..start + TILE_BYTES]),
            )
            .into_iter()
            .flat_map(|face| {
                let [a, b, c, _] = face.points;
                let light = if face.normal.z > 0.0 { 1.0 } else { 0.75 };
                let indices = if (b - a).cross(c - a).dot(face.normal) < 0.0 {
                    [0, 2, 1, 2, 3, 1]
                } else {
                    crate::actor::TRIANGLES
                };
                indices.map(|index| {
                    let p = face.points[index];
                    Vertex {
                        position: [x + p.x * width, y + p.z, z - p.y * depth],
                        light,
                        uv: face.uv[index],
                        layer: face.tile,
                        light_levels: 0,
                    }
                })
            })
            .collect();
            models.push((item, vertices));
        }
        Self(models)
    }

    fn get(&self, item: content::Item) -> &[Vertex] {
        self.0
            .iter()
            .find(|(entry, _)| *entry == item)
            .map_or(&[], |(_, vertices)| vertices.as_slice())
    }
}

pub(crate) fn sieve_model(state: BlockState) -> &'static [Vertex] {
    static MODELS: OnceLock<[Vec<Vertex>; 2]> = OnceLock::new();
    &MODELS.get_or_init(|| {
        [content::SIEVE_FRAME, content::SIEVE].map(|state| {
            let layer = crate::materials::face_layer(state, 0);
            if crate::visual_assets::world_model(state).is_some() {
                return bound_model_or_box(
                    state,
                    layer,
                    [0.0625, 0.0, 0.0625],
                    [0.9375, 0.8125, 0.9375],
                );
            }
            // Simple preview geometry for development before the studio assets land.
            let mut mesh = Vec::new();
            let mut piece = |lo, hi| cuboid(&mut mesh, lo, hi, |_| true, |_| layer);
            for x in [0.0625, 0.8125] {
                for z in [0.0625, 0.8125] {
                    piece([x, 0.0, z], [x + 0.125, 0.75, z + 0.125]);
                }
                piece([x, 0.6875, 0.0625], [x + 0.125, 0.8125, 0.9375]);
            }
            for z in [0.0625, 0.8125] {
                piece([0.1875, 0.6875, z], [0.8125, 0.8125, z + 0.125]);
            }
            if state == content::SIEVE {
                for p in [0.25, 0.375, 0.5, 0.625, 0.75] {
                    piece([p, 0.71875, 0.1875], [p + 0.015625, 0.75, 0.8125]);
                    piece([0.1875, 0.71875, p], [0.8125, 0.75, p + 0.015625]);
                }
            }
            mesh
        })
    })[usize::from(state == content::SIEVE)]
}

pub(crate) fn farm_table_model() -> &'static [Vertex] {
    static MODEL: OnceLock<Vec<Vertex>> = OnceLock::new();
    MODEL.get_or_init(|| {
        let mut mesh = vessel_geometry(visual_str!("engine/t0/farm-table.json"));
        for vertex in &mut mesh {
            let normal_y = match vertex.layer {
                1 => 1,
                2 => -1,
                _ => 0,
            };
            vertex.layer = crate::materials::face_layer(content::FARM_TABLE, normal_y);
        }
        mesh
    })
}

pub(crate) fn straw_bed_inventory_model() -> Vec<Vertex> {
    let foot = content::STRAW_BED + 4; // South, with the head on the left in the standard GUI view.
    let mut vertices = Vec::new();
    straw_bed_geometry(&mut vertices, [0.0, 0.0, -0.5], foot);
    straw_bed_geometry(&mut vertices, [0.0, 0.0, 0.5], foot + 1);
    let center = [0.5, content::vertical_bounds(foot)[1] * 0.5, 0.5];
    for vertex in &mut vertices {
        // Fit both halves into the standard side/top item view.
        for (axis, pivot) in vertex.position.iter_mut().zip(center) {
            *axis = pivot + (*axis - pivot) * 0.70;
        }
    }
    vertices
}

fn straw_bed_geometry(vertices: &mut Vec<Vertex>, base: [f32; 3], state: BlockState) {
    static BED: OnceLock<Vec<Vertex>> = OnceLock::new();
    let (facing, head) = content::straw_bed(state).expect("bed block");
    let angle = (-(facing as f32) + if head { 2.0 } else { 0.0 }) * std::f32::consts::FRAC_PI_2;
    let rotation = glam::Quat::from_rotation_y(angle);
    let pivot = glam::Vec3::new(0.5, 0.0, 0.5);
    let model = BED.get_or_init(|| vessel_geometry(visual_str!("engine/t0/straw-bed.json")));
    vertices.extend(model.iter().map(|vertex| {
        let point = glam::Vec3::from(vertex.position);
        let normal_y = match vertex.layer {
            1 => 1,
            2 => -1,
            _ => 0,
        };
        Vertex {
            position: (glam::Vec3::from(base) + pivot + rotation * (point - pivot)).to_array(),
            layer: crate::materials::face_layer(state, normal_y),
            ..*vertex
        }
    }));
}

fn kitchen_model(open: bool) -> &'static [Vertex] {
    static CLOSED: OnceLock<Vec<Vertex>> = OnceLock::new();
    static OPEN: OnceLock<Vec<Vertex>> = OnceLock::new();
    let layer = crate::materials::face_layer(content::KITCHEN_TABLE, 0);
    let (state, cache) = if open {
        (content::KITCHEN_DRAWER_OPEN, &OPEN)
    } else {
        (content::KITCHEN_TABLE, &CLOSED)
    };
    cache.get_or_init(|| bound_model_or_box(state, layer, [0.0; 3], [2.0, 1.0, 1.0]))
}

pub(crate) fn research_table_model(block: BlockState) -> (BlockState, &'static [Vertex]) {
    static BARE: OnceLock<Vec<Vertex>> = OnceLock::new();
    static RECORDING: OnceLock<Vec<Vertex>> = OnceLock::new();
    let (canonical, model) = if engine_core::farmstead::breeding::is_recording(block) {
        (content::BREEDING_TABLE_RECORDING, &RECORDING)
    } else {
        (content::BREEDING_TABLE, &BARE)
    };
    let vertices = model.get_or_init(|| {
        bound_model_or_box(
            canonical,
            surface_layer(canonical, [0, 1, 0], false),
            [0.0625, 0.0, 0.0625],
            [1.9375, 0.9375, 0.9375],
        )
    });
    (canonical, vertices)
}

pub(crate) fn kitchen_inventory_model() -> Vec<Vertex> {
    double_table_icon(kitchen_model(false))
}

pub(crate) fn double_table_icon(model: &[Vertex]) -> Vec<Vertex> {
    model
        .iter()
        .map(|vertex| {
            let [x, y, z] = vertex.position;
            Vertex {
                position: [x * 0.5, y * 0.5, z * 0.5 + 0.25],
                ..*vertex
            }
        })
        .collect()
}

fn kitchen_geometry(
    vertices: &mut Vec<Vertex>,
    base: [f32; 3],
    facing: engine_core::HorizontalFacing,
    open: bool,
) {
    vertices.extend(kitchen_model(open).iter().map(|vertex| {
        let [x, y, z] = vertex.position;
        let rotated = match facing {
            engine_core::HorizontalFacing::North => [x, y, z],
            engine_core::HorizontalFacing::East => [1.0 - z, y, x],
            engine_core::HorizontalFacing::South => [1.0 - x, y, 1.0 - z],
            engine_core::HorizontalFacing::West => [z, y, 1.0 - x],
        };
        Vertex {
            position: std::array::from_fn(|i| base[i] + rotated[i]),
            ..*vertex
        }
    }));
}

fn grain_jar_geometry(vertices: &mut Vec<Vertex>, base: [f32; 3], state: BlockState) {
    static CLOSED: OnceLock<Vec<Vertex>> = OnceLock::new();
    static OPEN: OnceLock<Vec<Vertex>> = OnceLock::new();
    let [min, max] = content::GRAIN_JAR_BOUNDS;
    let model = if state == content::LARGE_GRAIN_JAR_OPEN {
        OPEN.get_or_init(|| {
            vessel_geometry(visual_str!("models/t1/workshop/large_grain_jar/open.json"))
        })
    } else {
        CLOSED.get_or_init(|| bound_model_or_box(content::LARGE_GRAIN_JAR, 0, min, max))
    };
    let layer = crate::materials::face_layer(state, 0);
    vertices.extend(model.iter().map(|vertex| Vertex {
        position: std::array::from_fn(|axis| base[axis] + vertex.position[axis]),
        layer,
        ..*vertex
    }));
}

fn cooking_pot_model() -> &'static [Vertex] {
    static POT: OnceLock<Vec<Vertex>> = OnceLock::new();
    POT.get_or_init(|| vessel_geometry(visual_str!("engine/t0/camp-pot.json")))
}

fn stone_stove_geometry(
    vertices: &mut Vec<Vertex>,
    base: [f32; 3],
    state: BlockState,
    pot: Option<engine_core::CampPotDisplay>,
) {
    static BODY: OnceLock<Vec<Vertex>> = OnceLock::new();
    static EMBERS: OnceLock<Vec<Vertex>> = OnceLock::new();
    let layer = crate::materials::face_layer(content::STONE_STOVE, 0);
    let body =
        BODY.get_or_init(|| bound_model_or_box(content::STONE_STOVE, layer, [0.0; 3], [1.0; 3]));
    let facing = content::stove_facing(state).expect("a stove state has a facing");
    let lit = content::lit_campfire(state);
    let ember = lit.then(|| {
        EMBERS.get_or_init(|| vessel_geometry(visual_str!("models/t1/stone_stove/embers.json")))
    });
    let place = |vertex: &Vertex| {
        let [x, y, z] = vertex.position;
        let rotated = match facing {
            engine_core::HorizontalFacing::North => [x, y, z],
            engine_core::HorizontalFacing::East => [1.0 - z, y, x],
            engine_core::HorizontalFacing::South => [1.0 - x, y, 1.0 - z],
            engine_core::HorizontalFacing::West => [z, y, 1.0 - x],
        };
        Vertex {
            position: std::array::from_fn(|i| base[i] + rotated[i]),
            layer,
            ..*vertex
        }
    };
    vertices.extend(body.iter().chain(ember.into_iter().flatten()).map(place));
    if content::stove_has_pot(state) {
        let [x, y, z] = base;
        let pot_y = y + engine_core::STOVE_POT_OFFSET;
        place_imported_model(
            vertices,
            [x, pot_y, z],
            content::CAMPFIRE_POT,
            cooking_pot_model(),
        );
        if let Some(pot) = pot.filter(|pot| !pot.water.is_empty() || pot.meal.is_some()) {
            let water = f32::from(pot.water.amount()) / f32::from(pot.capacity);
            let surface = pot_y + (7.5 + 4.0 * water) / 16.0;
            let layer = pot
                .meal
                .and_then(crate::materials::meal_surface_layer)
                .unwrap_or_else(|| surface_layer(FluidKind::Water.source(), [0, 1, 0], false));
            pot_surface(vertices, x, z, surface, layer);
        }
    }
}

fn pot_surface(vertices: &mut Vec<Vertex>, x: f32, z: f32, y: f32, layer: u32) {
    cutout_plane(
        vertices,
        [
            [x + 0.25, y, z + 0.25],
            [x + 0.75, y, z + 0.25],
            [x + 0.25, y, z + 0.75],
            [x + 0.75, y, z + 0.75],
        ],
        layer,
    );
}

fn campfire_geometry(
    vertices: &mut Vec<Vertex>,
    base: [f32; 3],
    state: BlockState,
    pot: Option<engine_core::CampPotDisplay>,
) {
    static LOGS: OnceLock<Vec<Vertex>> = OnceLock::new();
    static RACK: OnceLock<Vec<Vertex>> = OnceLock::new();
    static GRILL: OnceLock<[Option<Vec<Vertex>>; 2]> = OnceLock::new();
    let lit = content::lit_campfire(state);
    place_imported_model(
        vertices,
        base,
        if lit {
            content::CAMPFIRE_LIT
        } else {
            content::CAMPFIRE
        },
        LOGS.get_or_init(|| vessel_geometry(visual_str!("engine/t0/camp-logs.json"))),
    );
    let grill = matches!(state, content::CAMPFIRE_RACK | content::CAMPFIRE_RACK_LIT)
        .then(|| {
            &GRILL.get_or_init(|| {
                std::array::from_fn(|index| {
                    let block = content::CAMPFIRE_RACK + index as BlockState;
                    crate::visual_assets::world_model(block).map(|_| {
                        bound_model_or_box(
                            block,
                            crate::materials::face_layer(block, 0),
                            [0.0; 3],
                            [1.0; 3],
                        )
                    })
                })
            })[usize::from(lit)]
        })
        .and_then(Option::as_ref);
    if let Some(grill) = grill {
        vertices.extend(grill.iter().map(|vertex| Vertex {
            position: std::array::from_fn(|axis| base[axis] + vertex.position[axis]),
            ..*vertex
        }));
    } else if state >= content::CAMPFIRE_RACK {
        place_imported_model(
            vertices,
            base,
            content::CAMPFIRE_RACK,
            RACK.get_or_init(|| vessel_geometry(visual_str!("engine/t0/camp-rack.json"))),
        );
    }
    if state >= content::CAMPFIRE_POT {
        place_imported_model(vertices, base, state, cooking_pot_model());
    }
    let meal_layer = pot
        .and_then(|pot| pot.meal)
        .and_then(crate::materials::pot_surface_layer);
    let water = pot.map_or_else(
        || match state {
            content::CAMPFIRE_POT_ONE | content::CAMPFIRE_POT_ONE_LIT => 1,
            content::CAMPFIRE_POT_TWO | content::CAMPFIRE_POT_TWO_LIT => 2,
            _ => 0,
        },
        |pot| pot.water.amount(),
    );
    // The imported pot floor ends at 7/16.
    let water_height = (water != 0 || meal_layer.is_some())
        .then(|| (7.5 + f32::from(water.saturating_sub(1))) / 16.0);
    if let Some(height) = water_height {
        let [x, y, z] = base;
        pot_surface(
            vertices,
            x,
            z,
            y + height,
            meal_layer
                .unwrap_or_else(|| surface_layer(FluidKind::Water.source(), [0, 1, 0], false)),
        );
    }
    if lit {
        small_flame(
            vertices,
            base,
            if state >= content::CAMPFIRE_POT {
                0.20
            } else {
                0.43
            },
        );
    }
}

fn drying_rack_geometry(
    vertices: &mut Vec<Vertex>,
    base: [f32; 3],
    item: Option<content::Item>,
    mounted: &MountedItemMeshes,
) {
    static FRAME: OnceLock<Vec<Vertex>> = OnceLock::new();
    let model = FRAME.get_or_init(|| {
        bound_model_or_box(
            content::DRYING_RACK,
            crate::materials::face_layer(content::DRYING_RACK, 0),
            [1.0 / 16.0, 0.0, 2.0 / 16.0],
            [15.0 / 16.0, 14.0 / 16.0, 14.0 / 16.0],
        )
    });
    vertices.extend(model.iter().map(|vertex| Vertex {
        position: std::array::from_fn(|i| base[i] + vertex.position[i]),
        ..*vertex
    }));
    let Some(item) = item else { return };
    let mesh = mounted.get(item);
    if mesh.is_empty() {
        return;
    }
    let [[low_x, low_y, low_z], [high_x, high_y, _]] = mesh_bounds(mesh);
    let center_x = (low_x + high_x) * 0.5;
    let center_y = (low_y + high_y) * 0.5;
    // Published model hang point is [8, 12, 8] and the contents hang underneath the beam.
    vertices.extend(mesh.iter().map(|vertex| {
        let [x, y, z] = vertex.position;
        Vertex {
            position: [
                base[0] + 0.5 + (x - center_x) * 0.5,
                base[1] + 12.0 / 16.0 - (z - low_z) * 0.72,
                base[2] + 0.5 + (y - center_y),
            ],
            ..*vertex
        }
    }));
}

fn camp_rack_geometry(
    vertices: &mut Vec<Vertex>,
    [x, y, z]: [f32; 3],
    display: engine_core::CampRackDisplay,
    mounted_items: &MountedItemMeshes,
) {
    use engine_core::{COOKING_RACK_SURFACE, CampRackDisplay};
    match display {
        CampRackDisplay::Food(item) => {
            vertices.extend(mounted_items.get(item).iter().map(|vertex| Vertex {
                position: [
                    x + 0.075 + vertex.position[0],
                    y + COOKING_RACK_SURFACE - 1.0 / 16.0 + vertex.position[1],
                    z + vertex.position[2],
                ],
                ..*vertex
            }));
        }
        CampRackDisplay::Cup(item) => {
            if let Some(state) = item.placed_cup() {
                vertices.extend(placed_cup_model(state).iter().map(|vertex| Vertex {
                    position: [
                        x + vertex.position[0],
                        y + COOKING_RACK_SURFACE + vertex.position[1],
                        z + vertex.position[2],
                    ],
                    ..*vertex
                }));
            }
        }
    }
}

fn charcoal_geometry_present(state: BlockState) -> bool {
    matches!(
        state,
        content::CHARCOAL_LOGS | content::CHARCOAL_LIT | content::CHARCOAL_EXPOSED
    )
}

fn charcoal_geometry(vertices: &mut Vec<Vertex>, base: [f32; 3], state: BlockState) {
    static LOGS: OnceLock<Vec<Vertex>> = OnceLock::new();
    static COAL: OnceLock<Vec<Vertex>> = OnceLock::new();
    let model = if state == content::CHARCOAL_EXPOSED {
        COAL.get_or_init(|| vessel_geometry(visual_str!("engine/t0/charcoal-exposed.json")))
    } else {
        LOGS.get_or_init(|| vessel_geometry(visual_str!("engine/t0/charcoal-logs.json")))
    };
    let first = vertices.len();
    place_imported_model(vertices, base, state, model);
    // Keep edge light samples inside the pit, away from its opaque sides.
    for vertex in &mut vertices[first..] {
        for axis in [0, 2] {
            vertex.position[axis] =
                vertex.position[axis].clamp(base[axis] + 0.01, base[axis] + 0.99);
        }
    }
    if state == content::CHARCOAL_LIT {
        small_flame(vertices, base, 0.55);
    }
}

fn small_flame(vertices: &mut Vec<Vertex>, base: [f32; 3], height: f32) {
    let first = vertices.len();
    let shape = FireShape::from_neighbors(|offset| (offset == [0, -1, 0]).then_some(STONE))
        .expect("floor flame has a base");
    fire_geometry(vertices, base, shape);
    for vertex in &mut vertices[first..] {
        vertex.position[0] = base[0] + 0.5 + (vertex.position[0] - base[0] - 0.5) * 0.62;
        vertex.position[2] = base[2] + 0.5 + (vertex.position[2] - base[2] - 0.5) * 0.62;
        vertex.position[1] = base[1] + 0.10 + (vertex.position[1] - base[1]) * height;
    }
}

pub(crate) fn held_jar_model() -> &'static [Vertex] {
    static JAR: OnceLock<Vec<Vertex>> = OnceLock::new();
    JAR.get_or_init(|| {
        let mut vertices = Vec::new();
        clay_blank(&mut vertices, [0.0; 3], content::CERAMIC_JAR);
        vertices
    })
}

pub(crate) fn wooden_bowl_model() -> &'static [Vertex] {
    static BOWL: std::sync::OnceLock<Vec<Vertex>> = std::sync::OnceLock::new();
    BOWL.get_or_init(|| vessel_geometry(visual_str!("models/wooden_bowl_held.json")))
}

fn vessel_geometry(source: &str) -> Vec<Vertex> {
    block_model_geometry(serde_json::from_str(source).expect("embedded vessel model"))
}

fn block_model_geometry(model: crate::block_model::BlockModel) -> Vec<Vertex> {
    let quad = UnorientedQuad {
        minimum: [0; 3],
        width: 1,
        height: 1,
    };
    let mut vertices = Vec::new();
    for element in model.elements {
        let transform = element.rotation.map(|rotation| {
            let angle = rotation.angle.to_radians();
            let turn = match rotation.axis {
                'x' => glam::Quat::from_rotation_x(angle),
                'y' => glam::Quat::from_rotation_y(angle),
                _ => glam::Quat::from_rotation_z(angle),
            };
            (turn, glam::Vec3::from(rotation.origin))
        });
        for face in RIGHT_HANDED_Y_UP_CONFIG.faces {
            let normal = face.signed_normal().to_array();
            let name = match normal {
                [0, 1, 0] => "up",
                [0, -1, 0] => "down",
                [1, 0, 0] => "east",
                [-1, 0, 0] => "west",
                [0, 0, 1] => "south",
                _ => "north",
            };
            let Some(source) = element.faces.get(name) else {
                continue;
            };
            let corners = face.quad_mesh_positions(&quad, 1.0);
            let uv = face.tex_coords(RIGHT_HANDED_Y_UP_CONFIG.u_flip_face, true, &quad);
            let [u0, v0, u1, v1] = source.uv;
            for index in face.quad_mesh_indices(0).map(|index| index as usize) {
                let [mut u, mut v] = uv[index];
                for _ in 0..source.rotation / 90 {
                    (u, v) = (1.0 - v, u);
                }
                let position = glam::Vec3::from(std::array::from_fn(|axis| {
                    element.from[axis]
                        + corners[index][axis] * (element.to[axis] - element.from[axis])
                }));
                let position = transform.map_or(position, |(turn, origin)| {
                    origin + turn * (position - origin)
                });
                let layer = match source.texture.as_str() {
                    "#pot_bottom" | "#bed_top" | "#tabletop" | "#mortar_top" => 1,
                    "#2" | "#bed_base" | "#board" | "#mortar_bottom" => 2,
                    _ => 0,
                };
                vertices.push(Vertex {
                    position: (position / 16.0).to_array(),
                    light: if normal[1] > 0 { 1.0 } else { 0.75 },
                    uv: [(u0 + u * (u1 - u0)) / 16.0, (v0 + v * (v1 - v0)) / 16.0],
                    layer,
                    light_levels: 0,
                });
            }
        }
    }
    vertices
}

fn cuboid(
    vertices: &mut Vec<Vertex>,
    min: [f32; 3],
    max: [f32; 3],
    face_mask: impl Fn([i32; 3]) -> bool,
    layer: impl Fn([i32; 3]) -> u32,
) {
    cuboid_with_uv(vertices, min, max, face_mask, layer, |_, _, uv| uv);
}

fn cuboid_with_uv(
    vertices: &mut Vec<Vertex>,
    min: [f32; 3],
    max: [f32; 3],
    face_mask: impl Fn([i32; 3]) -> bool,
    layer: impl Fn([i32; 3]) -> u32,
    texture_uv: impl Fn([i32; 3], [f32; 3], [f32; 2]) -> [f32; 2],
) {
    let quad = UnorientedQuad {
        minimum: [0; 3],
        width: 1,
        height: 1,
    };
    for face in RIGHT_HANDED_Y_UP_CONFIG.faces {
        let normal = face.signed_normal().to_array();
        if !face_mask(normal) {
            continue;
        }
        let corners = face.quad_mesh_positions(&quad, 1.0);
        let uv = face.tex_coords(RIGHT_HANDED_Y_UP_CONFIG.u_flip_face, true, &quad);
        let light = if normal[1] > 0 { 1.0 } else { 0.75 };
        for index in face.quad_mesh_indices(0) {
            let corner = corners[index as usize];
            vertices.push(Vertex {
                position: std::array::from_fn(|axis| {
                    min[axis] + corner[axis] * (max[axis] - min[axis])
                }),
                light,
                uv: texture_uv(normal, corner, uv[index as usize]),
                layer: layer(normal),
                light_levels: 0,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn async_riverbed_is_scheduled_at_entry_and_after_a_view_change() {
        let game = engine_core::Game::stone_age_world(1122);
        let preview = game.terrain_preview().unwrap();
        let center = terrain_queue::columns(Interest::around(game.player(), 16))
            .find(|&[x, z]| {
                preview
                    .geology_surface(x * SECTION_EDGE, z * SECTION_EDGE)
                    .is_some_and(|sample| sample.wet && sample.height < SECTION_EDGE)
            })
            .expect("deep river in the default view");
        let [x, z] = center;
        let bed = SectionPosition::new([x, 0, z]).unwrap();
        let view = Interest { center, radius: 1 };
        let mut mesh = MeshWorker::new([]).unwrap();
        mesh.begin_entry(game.world(), Some(preview), view, 0);
        mesh.warm_surroundings(view);
        mesh.update_preview(game.world(), preview, view);
        let column = preview.column(center).unwrap().prepare();
        mesh.publish_preview(
            preview,
            PreviewColumn {
                position: center,
                surface: column.surface_mesh_sections(),
                pages: Vec::new(),
                work: Default::default(),
            },
        );
        assert!(mesh.entry.as_ref().unwrap().remaining.contains(&bed));
        assert!(mesh.pending.contains(&bed));
        // Replan using the cached envelope alone, before any neighbour snapshots.
        let moved = Interest {
            center: [x + 1, z],
            ..view
        };
        mesh.update_preview(game.world(), preview, moved);
        assert!(mesh.keeps_preview(bed));
        assert!(mesh.pending.contains(&bed));
    }

    #[test]
    fn bottom_water_adds_a_riverbed_target_for_the_distant_mesh() {
        let game = engine_core::Game::stone_age_world(1122);
        let preview = game.terrain_preview().unwrap();
        let [x, z] = [12, 13];
        let view = Interest {
            center: [x, z],
            radius: 2,
        };
        let page = SectionPosition::new([x, 1, z]).unwrap();
        let lower = SectionPosition::new([x, 0, z]).unwrap();
        let mut mesh = MeshWorker::new([]).unwrap();
        let mut wet = DenseSection::default();
        use engine_core::{SectionIndex, SectionStorage};
        wet.set(SectionIndex::all().next().unwrap(), content::SPRING);
        mesh.preview_pages.insert(page, wet);
        mesh.update_preview(game.world(), preview, view);
        assert!(mesh.preview_targets.contains(&lower));
        assert!(mesh.pending.contains(&lower));
        let dry = SectionPosition::new([x + 1, 0, z]).unwrap();
        assert!(!mesh.preview_targets.contains(&dry));
    }

    #[test]
    fn carcass_poses_keep_adult_animal_face_layers_and_dimensions() {
        for state in content::COW_CARCASS..=content::CHICKEN_CARCASS {
            let kind = carcass_species(state);
            let fallen = carcass_model(state);
            let hanging = hanging_animal_model(state);
            let standing = posed_adult_mesh(kind, CarcassPose::Fallen);
            assert!(
                carried_carcass_model(state)
                    .iter()
                    .zip(fallen)
                    .any(|(carry, ground)| carry.position != ground.position)
            );
            assert_eq!(standing.len(), fallen.len());
            assert_eq!(standing.len(), hanging.len());
            for (live, (ground, rack)) in standing.iter().zip(fallen.iter().zip(&hanging)) {
                assert_eq!((ground.layer, ground.uv), (live.layer, live.uv));
                assert_eq!((rack.layer, rack.uv), (live.layer, live.uv));
            }
            let span = |face: &[Vertex]| {
                let origin = glam::Vec3::from(face[0].position);
                [1, 2].map(|i| origin.distance(glam::Vec3::from(face[i].position)))
            };
            for (live, (ground, rack)) in standing
                .chunks_exact(6)
                .zip(fallen.chunks_exact(6).zip(hanging.chunks_exact(6)))
            {
                for i in 0..2 {
                    assert!((span(live)[i] - span(ground)[i]).abs() < 0.00001);
                    assert!((span(live)[i] - span(rack)[i]).abs() < 0.00001);
                }
            }
            assert_eq!(mesh_bounds(fallen)[0][1], 0.0);
            assert!(mesh_bounds(&hanging[..36])[1][1] <= 11.0 / 16.0 + 0.00001);
        }
    }

    #[test]
    fn formed_kiln_parts_fit_the_blueprint_and_invalidate_both_sides_of_a_seam() {
        let blueprint = engine_core::KILN_STRUCTURE.blueprint();
        let shape = &formed_geometry()[&blueprint.controller_block];
        assert_eq!(shape.len(), blueprint.cells().count());
        assert!(blueprint.cells().all(|(cell, _)| shape.contains_key(&cell)));
        assert!(shape.values().flatten().all(|vertex| {
            vertex
                .position
                .iter()
                .all(|axis| (0.0..=1.0).contains(axis))
        }));
        let palette = content::KILN_CORE_FIRED;
        let layer = crate::materials::formed_layer(palette).unwrap();
        let preview = structure_preview_model(blueprint);
        assert!(preview.len() > shape.len() * 6 && preview.iter().all(|v| v.layer == layer));

        for facing in engine_core::HorizontalFacing::ALL {
            let parts: BTreeMap<_, _> = blueprint
                .formed_parts(BlockPosition([15, 15, 15]), facing, palette)
                .collect();
            let sections: BTreeSet<_> = parts.keys().map(|at| at.split().0).collect();
            assert!(sections.len() >= 2);
            let mut worker = MeshWorker::new(sections.iter().copied()).unwrap();
            worker.set_formed_parts(parts);
            let before = worker.section_version;
            worker.set_formed_parts(BTreeMap::new());
            assert!(worker.section_version > before);
            assert!(sections.iter().all(|s| {
                worker.versions[s].section == worker.section_version && worker.pending.contains(s)
            }));
        }
    }

    #[test]
    fn camp_pot_draws_clear_water_and_ready_meals_even_after_consuming_water() {
        let water = surface_layer(FluidKind::Water.source(), [0, 1, 0], false);
        let stew = crate::materials::meal_surface_layer(content::Item::FishSoup).unwrap();
        for (state, meal, expected) in [
            (content::CAMPFIRE_POT_ONE, None, Some(water)),
            (
                content::CAMPFIRE_POT_ONE_LIT,
                Some(content::Item::FishSoup),
                Some(stew),
            ),
            (
                content::CAMPFIRE_POT,
                Some(content::Item::FishSoup),
                Some(stew),
            ),
            (content::CAMPFIRE_POT, None, None),
        ] {
            let mut vertices = Vec::new();
            let pot = meal.map(|meal| engine_core::CampPotDisplay {
                water: engine_core::WaterPortions::EMPTY,
                capacity: 4,
                meal: Some(meal),
                dairy: false,
            });
            campfire_geometry(&mut vertices, [0.0; 3], state, pot);
            let surface: Vec<_> = vertices
                .iter()
                .filter(|vertex| [water, stew].contains(&vertex.layer))
                .collect();
            if let Some(expected) = expected {
                assert_eq!(surface.len(), 12);
                assert!(
                    surface
                        .iter()
                        .all(|vertex| vertex.layer == expected && vertex.position[1] == 7.5 / 16.0)
                );
            } else {
                assert!(surface.is_empty());
            }
        }
    }

    #[test]
    fn cutting_board_food_has_one_pixel_thickness_and_contour_sides() {
        let food = MountedItemMeshes::from_pixels(
            &crate::materials::default_pixels(),
            &crate::materials::default_large_icons(),
        );
        for item in BOARD_FOOD {
            let vertices = food.get(item);
            let bottom = 1.0 / 16.0 + 0.006;
            let top = bottom + 1.0 / 16.0;
            let at = |vertex: &Vertex, height: f32| (vertex.position[1] - height).abs() < 0.000_001;
            assert!(vertices.iter().all(|v| at(v, bottom) || at(v, top)));
            let has_wall = vertices
                .chunks_exact(3)
                .any(|face| face.iter().any(|v| at(v, bottom)) && face.iter().any(|v| at(v, top)));
            assert!(has_wall, "{item:?} needs side faces");
        }
    }

    #[test]
    fn rack_food_uses_the_loaded_texture_alpha_for_its_side_faces() {
        let item = content::Item::Beef;
        let layer = crate::materials::item_sprite(item).unwrap() as usize;
        let start = layer * crate::materials::TILE_BYTES;
        let mut pixels = crate::materials::default_pixels();
        let tile = &mut pixels[start..start + crate::materials::TILE_BYTES];
        tile.fill(0);
        tile[3] = 255;
        assert_eq!(
            MountedItemMeshes::from_pixels(&pixels, &crate::materials::LargeIcons::new())
                .get(item)
                .len(),
            36
        );
        pixels[start + 7] = 255;
        assert_eq!(
            MountedItemMeshes::from_pixels(&pixels, &crate::materials::LargeIcons::new())
                .get(item)
                .len(),
            48
        );
    }

    #[test]
    fn clay_blank_models_fit_the_placed_cell_and_use_their_source_atlases() {
        let mut jar = Vec::new();
        clay_blank(&mut jar, [0.0; 3], content::WET_JAR_BLOCK);
        let mut pot = Vec::new();
        clay_blank(&mut pot, [0.0; 3], content::WET_POT_BLOCK);
        assert!(jar.len() >= 24 && pot.len() > jar.len());
        for vertex in jar.iter().chain(&pot) {
            assert!(
                vertex
                    .position
                    .into_iter()
                    .all(|coordinate| (0.0..1.0).contains(&coordinate))
            );
            assert!(
                vertex
                    .uv
                    .into_iter()
                    .all(|coordinate| (0.0..=1.0).contains(&coordinate))
            );
        }
        assert!(
            pot.iter()
                .any(|vertex| vertex.layer
                    == crate::materials::face_layer(content::WET_POT_BLOCK, 1))
        );
    }

    fn build_vertices(job: &Job) -> Vec<Vertex> {
        build(job).0
    }
    use super::*;
    use engine_core::{
        BlockEdit, BlockPosition, Simulation,
        content::{GRASS, LAMP, SHALLOW_FLOW_MAX, SHALLOW_FLOW_MIN},
    };

    #[test]
    fn mining_chips_start_on_the_aimed_face_and_bursts_fill_the_broken_shape() {
        let hit = RayHit {
            block: BlockPosition([4, 5, 6]),
            face: [0, 0, -1],
            selection: [[0.0; 3], [1.0, 0.5, 1.0]],
        };
        let mut particles = Vec::new();
        MiningParticle::emit(&mut particles, hit, WOOD_SLAB, 23, false);
        assert_eq!(particles.len(), 1);
        assert_eq!(particles[0].center.z, 5.9);
        particles.clear();
        MiningParticle::emit(&mut particles, hit, WOOD_SLAB, 23, true);
        assert_eq!(particles.len(), 32);
        assert!(
            particles
                .iter()
                .all(|particle| (5.0..5.5).contains(&particle.center.y))
        );
        particles.clear();
        MiningParticle::emit(
            &mut particles,
            RayHit {
                selection: [[0.0; 3], [1.0; 3]],
                ..hit
            },
            STONE,
            23,
            true,
        );
        assert_eq!(particles.len(), 64);
    }

    #[test]
    fn lateral_fluid_heights_change_gradually_and_vertical_supply_still_fills_the_corner() {
        for kind in [FluidKind::Water, FluidKind::Lava] {
            let mut cells = vec![Cell(Some(AIR)); Halo::SIZE as usize];
            let mark = |cells: &mut [Cell], x, y, z, state| {
                cells[Halo::linearize([x, y, z]) as usize] = Cell(Some(state));
            };
            let (levels, max_step): (&[u32], _) = match kind {
                FluidKind::Water => (&[8, 7, 6, 5, 4, 3, 2, 1], 0.16),
                FluidKind::Lava => (&[8, 6, 4, 2], 0.35),
            };
            for (offset, &level) in levels.iter().enumerate() {
                let state = if level == FluidKind::FULL {
                    kind.source()
                } else {
                    kind.flow_state(level)
                };
                for z in 5..=6 {
                    mark(&mut cells, 5 + offset as u32, 5, z, state);
                }
            }
            let heights: Vec<_> = (6..=5 + levels.len() as u32)
                .map(|x| fluid_corner_height(&cells, [x, 5, 6], kind, None))
                .collect();
            for pair in heights.windows(2) {
                assert!((0.0..=max_step).contains(&(pair[0] - pair[1])));
            }
            assert!((0.0..0.15).contains(heights.last().unwrap()));
            mark(&mut cells, 5, 6, 5, kind.source());
            assert_eq!(fluid_corner_height(&cells, [6, 5, 6], kind, None), 1.0);
        }
    }

    #[test]
    fn leaves_keep_open_interfaces_and_cull_fully_buried_canopy_faces() {
        let mut cells = vec![Cell(Some(AIR)); Halo::SIZE as usize];
        let a = [5, 5, 5];
        let b = [6, 5, 5];
        for pos in [a, b] {
            cells[Halo::linearize(pos) as usize] = Cell(Some(LEAVES));
        }
        assert!(leafy_interface(&cells, a, b, [1, 0, 0]));
        for pos in [a, b] {
            for normal in [[0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                cells[Halo::linearize(offset_cell(pos, normal)) as usize] = Cell(Some(LEAVES));
            }
        }
        assert!(!leafy_interface(&cells, a, b, [1, 0, 0]));
        cells[Halo::linearize(b) as usize] = Cell(Some(GLASS));
        assert!(leafy_interface(&cells, a, b, [1, 0, 0]));
    }

    #[test]
    fn pane_arms_and_hopper_outlet_only_extend_in_their_selected_directions() {
        let mut cells = vec![Cell(Some(AIR)); Halo::SIZE as usize];
        let cell = [5, 5, 5];
        cells[Halo::linearize([6, 5, 5]) as usize] = Cell(Some(GLASS_PANE));
        cells[Halo::linearize([5, 5, 4]) as usize] = Cell(Some(LEAVES));
        let mut vertices = Vec::new();
        pane(&mut vertices, &cells, cell, [0.0; 3]);
        assert!(vertices.iter().any(|v| v.position[0] == 1.0));
        assert!(
            vertices
                .iter()
                .all(|v| v.position[0] >= 0.4 && v.position[2] >= 0.4)
        );
        assert!(
            vertices
                .chunks_exact(6)
                .all(|face| face.iter().any(|v| v.position[0] < 1.0))
        );
        vertices.clear();
        hopper(&mut vertices, [0.0; 3], [1, 0, 0]);
        assert!(
            vertices
                .iter()
                .any(|v| v.position[0] == 1.0 && v.position[1] < 0.5)
        );
        assert!(vertices.iter().all(|v| v.position[1] > 0.0));
        vertices.clear();
        hopper(&mut vertices, [0.0; 3], [0, -1, 0]);
        assert!(vertices.iter().any(|v| v.position[1] == 0.0));
    }

    #[test]
    fn hopper_rim_and_body_sample_their_regions_at_block_scale() {
        let mut vertices = Vec::new();
        hopper(&mut vertices, [0.0; 3], [0, -1, 0]);
        let side = surface_layer(HOPPER, [0, 0, 1], false);
        let mut south = vertices
            .iter()
            .filter(|v| v.layer == side && v.position[2] == 1.0);
        assert!(south.clone().any(|v| v.position[1] == 10.0 / 16.0));
        assert!(south.clone().any(|v| v.position[1] == 1.0));
        assert!(south.all(|v| v.uv[1] == 1.0 - v.position[1]));
        let inside = surface_layer(HOPPER, [0, -1, 0], false);
        assert!(
            vertices
                .iter()
                .any(|v| v.layer == inside && v.position[1] == 11.0 / 16.0)
        );
    }

    #[test]
    fn shaft_runs_are_open_at_the_seam_and_root_outlets_keep_the_floor_visible() {
        for ends in [[true, true], [true, false], [false, true], [false, false]] {
            let model = shaft_model(ends);
            let [lo, hi] = mesh_bounds(model);
            assert_eq!((lo[0], hi[0]), (0., 1.));
            for (side, joined) in ends.into_iter().enumerate() {
                let cap = model
                    .chunks_exact(6)
                    .any(|face| face.iter().all(|v| v.position[0] == side as f32));
                assert_ne!(cap, joined);
            }
            if ends == [true, true] {
                assert_eq!(model.len(), 24);
            }
        }
        for state in [content::ROOT_WATER_OUTLET, content::ROOT_WATER_OUTLET_Z] {
            assert!(matches!(
                Cell(Some(state)).get_visibility(),
                VoxelVisibility::Empty
            ));
        }
    }

    #[test]
    fn side_outlet_rotates_with_its_texture_and_shades_in_world_space() {
        for outlet in [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]] {
            let mut vertices = Vec::new();
            hopper(&mut vertices, [0.0; 3], outlet);
            let axis = outlet.iter().position(|&value| value != 0).unwrap();
            let boundary = if outlet[axis] > 0 { 1.0 } else { 0.0 };
            let cap = vertices
                .chunks_exact(6)
                .find(|face| {
                    face.iter()
                        .all(|v| v.position[axis] == boundary && v.position[1] <= 8.0 / 16.0)
                })
                .expect("outlet cap at the adjacent block");
            let shade = if axis == 0 { 0.6 } else { 0.8 };
            for v in cap {
                assert_eq!(v.light, shade);
                assert_eq!(v.uv[1], 1.0 - v.position[1]);
                assert!((6.0 / 16.0..=10.0 / 16.0).contains(&v.uv[0]));
            }
        }
    }

    #[test]
    fn wheat_uses_distinct_stage_tiles_and_sits_at_farmland_height() {
        let mut vertices = Vec::new();
        for stage in 0..8 {
            vertices.clear();
            crop(&mut vertices, [0.0, 1.0, 0.0], CropKind::Wheat, stage, true);
            assert_eq!(vertices.len(), 48);
            assert!(
                vertices
                    .iter()
                    .all(|v| v.layer == crop_layer(CropKind::Wheat, stage))
            );
            assert!(
                vertices
                    .iter()
                    .any(|v| v.position[1] == content::vertical_bounds(FARMLAND)[1])
            );
        }
    }

    #[test]
    fn drinking_pose_lowers_the_head_and_keeps_its_attachments_rigid() {
        use crate::animal_art::AnimalPart::*;

        let rig = |kind, nod, drop| {
            let mut centers = BTreeMap::new();
            let mut part = |center, _extent, skin: crate::animal_art::AnimalPart, bend, _yaw| {
                centers.insert(skin as u32, (glam::Vec3::from(center), bend));
            };
            match kind {
                AnimalKind::Chicken => chicken_parts(0.0, nod, drop, 0.0, &mut part),
                _ => quadruped_parts(
                    kind,
                    QuadrupedPose {
                        young: false,
                        shorn: false,
                        nod,
                        head_drop: drop,
                        head_yaw: 0.0,
                        leg_bends: [[0.0; 2]; 2],
                    },
                    &mut part,
                ),
            }
            centers
        };
        for (kind, body, head, attachments, drop) in [
            (AnimalKind::Cow, CowBody, CowHead, [CowNose, CowHorn], 0.49),
            (
                AnimalKind::Chicken,
                ChickenBody,
                ChickenHead,
                [ChickenBill, ChickenWattle],
                0.16,
            ),
        ] {
            let nod = -0.72;
            let idle = rig(kind, 0.0, 0.0);
            let lowered = rig(kind, nod, drop);
            assert_eq!(idle[&(body as u32)], lowered[&(body as u32)]);
            assert!(lowered[&(head as u32)].0.y < idle[&(head as u32)].0.y);
            for attachment in attachments {
                let (original, original_bend) = idle[&(attachment as u32)];
                let (turned, turned_bend) = lowered[&(attachment as u32)];
                assert!((turned_bend - original_bend - nod).abs() < 0.0001);
                let original_distance = original.distance(idle[&(head as u32)].0);
                let turned_distance = turned.distance(lowered[&(head as u32)].0);
                assert!((original_distance - turned_distance).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn rope_geometry_sags_only_while_there_is_slack() {
        let rope = |distance| {
            let mut parts = Vec::new();
            append_lead(&mut parts, [0.0, 1.0, 0.0], [distance, 1.0, 0.0], 0, 5.0);
            parts
        };
        assert!(rope(2.0).iter().any(|part| part.center[1] < 0.8));
        assert!(rope(5.0).iter().all(|part| part.center[1] == 1.0));
    }

    #[test]
    fn trough_fill_uses_stock_height_and_current_material() {
        let fill = |contents| {
            let mut vertices = Vec::new();
            trough_contents_geometry(
                &mut vertices,
                [1.0, 2.0, 3.0],
                engine_core::HorizontalFacing::North,
                contents,
            );
            vertices
        };
        assert!(fill(TroughContents::Water(0)).is_empty());
        let low = fill(TroughContents::Water(100));
        let high = fill(TroughContents::Water(400));
        assert_eq!(low.len(), 6);
        assert_eq!(high.len(), low.len());
        assert!(
            low.iter()
                .all(|vertex| vertex.position[1] < high[0].position[1]
                    && crate::materials::is_blended_layer(vertex.layer))
        );
        assert_eq!(
            low[0].position[1],
            2.0 + (3.15 + (7.5 - 3.15) * 0.25) / 16.0
        );
        assert_eq!(high[0].position[1], 2.0 + 7.5 / 16.0);
        let mut turned = Vec::new();
        trough_contents_geometry(
            &mut turned,
            [1.0, 2.0, 3.0],
            engine_core::HorizontalFacing::East,
            TroughContents::Water(400),
        );
        let [min, max] = mesh_bounds(&turned);
        assert!((max[2] - min[2]) > (max[0] - min[0]));
        assert!(
            turned
                .iter()
                .zip(&high)
                .all(|(east, north)| east.uv == north.uv && east.position[1] == north.position[1])
        );
        let feed = fill(TroughContents::Feed {
            family: engine_core::FeedFamily::Grain,
            points: TroughContents::Feed {
                family: engine_core::FeedFamily::Grain,
                points: 0,
            }
            .capacity(),
        });
        assert_eq!(feed[0].position[1], 2.0 + 5.75 / 16.0);
        let hay = fill(TroughContents::Feed {
            family: engine_core::FeedFamily::Hay,
            points: 100,
        });
        assert_eq!(
            hay[0].position[1],
            2.0 + (3.15 + (5.75 - 3.15) * 0.5) / 16.0
        );
        assert!(
            feed.iter()
                .all(|vertex| !crate::materials::is_blended_layer(vertex.layer))
        );
    }

    #[test]
    fn stone_chest_keeps_the_rim_fixed_and_rotates_the_whole_lid() {
        let model = stone_chest_model();
        let layer = crate::materials::face_layer(STONE_BOUND_CHEST, 0);
        let [lo, hi] = content::STONE_CHEST_BOUNDS;
        for vertex in model {
            assert_eq!(vertex.layer, layer);
            for axis in 0..3 {
                assert!((lo[axis]..=hi[axis]).contains(&vertex.position[axis]));
            }
        }
        for (flags, bottom, top) in [(0, 0.0, 0.625), (1 << 20, 0.625, 0.875)] {
            let heights = model
                .iter()
                .filter(|v| v.light_levels == flags)
                .map(|v| v.position[1]);
            assert_eq!(heights.clone().reduce(f32::min), Some(bottom));
            assert_eq!(heights.reduce(f32::max), Some(top));
            // Both pieces meet at the rear hinge, including at full opening.
            for side in [-1.0, 1.0] {
                assert!(model.iter().any(|v| {
                    let [x, y, z] = v.position;
                    v.light_levels == flags
                        && y == 10.0 / 16.0
                        && z == 15.0 / 16.0
                        && (x - 0.5) * side > 0.
                }));
            }
        }
    }

    #[test]
    fn recessed_models_pick_up_outside_skylight() {
        let section = SectionPosition::new([0, 0, 0]).unwrap();
        let bounds =
            engine_core::WorldBounds::new(BlockPosition([0; 3]), BlockPosition([15; 3])).unwrap();
        let mut sim = engine_core::Simulation::new(
            World::<DenseSection>::with_bounds(bounds, [section]).unwrap(),
        );
        for (canonical, state) in [
            (content::LARGE_GRAIN_JAR, content::LARGE_GRAIN_JAR),
            (content::LARGE_GRAIN_JAR, content::LARGE_GRAIN_JAR_OPEN),
            (content::WATER_MILL, content::WATER_MILL_Z),
            (content::WOODEN_WATER_PIPE, content::WOODEN_WATER_PIPE_Y),
            (content::GRAIN_CABINET, content::GRAIN_CABINET_WEST),
            (content::DRYING_RACK, content::DRYING_RACK),
            (content::CELLAR_SHELF, content::CELLAR_SHELF),
            (content::ADVANCED_WORKBENCH, content::ADVANCED_WORKBENCH),
            (content::WOODEN_LOOM, content::WOODEN_LOOM),
            (content::WOODEN_PRESS, content::WOODEN_PRESS + 1),
            (
                content::WOODEN_PRESS_FILTERED,
                content::WOODEN_PRESS_FILTERED_WEST,
            ),
        ] {
            sim.step(&[engine_core::BlockEdit {
                position: BlockPosition([3; 3]),
                state,
            }])
            .unwrap();
            let columns = lighting::sky_columns(sim.world(), None, [0, 0]);
            let mut sky = vec![columns[0]; (EDGE * EDGE) as usize];
            sky[((PADDING + 3) * (EDGE + 1)) as usize] = columns[(3 + 3 * SECTION_EDGE) as usize];
            let mut cells = vec![Cell(Some(AIR)); Halo::SIZE as usize];
            cells[Halo::linearize([PADDING + 3; 3]) as usize] = Cell(Some(state));
            let vertices = build_vertices(&Job {
                finite_water: None,
                queued: None,
                benchmark: false,
                lit_furnaces: BTreeSet::new(),
                hopper_outlets: BTreeMap::new(),
                crop_stages: BTreeMap::new(),
                camp_rack: BTreeMap::new(),
                cooking_pots: BTreeMap::new(),
                formed_parts: BTreeMap::new(),
                drying_contents: BTreeMap::new(),
                kitchen_surface_items: BTreeMap::new(),
                kitchen_miniatures: BTreeMap::new(),
                spice_shelves: BTreeMap::new(),
                trough_contents: BTreeMap::new(),
                mounted_items: Arc::default(),
                section,
                version: Version {
                    section: 0,
                    resources: 0,
                },
                sky,
                world_bounds: Some(bounds),
                cells,
            });
            let normal =
                if content::is_large_grain_jar(canonical) || canonical == content::DRYING_RACK {
                    [0, 0, 1]
                } else {
                    [0, 1, 0]
                };
            let layer = surface_layer(canonical, normal, false);
            let model: Vec<_> = vertices.iter().filter(|v| v.layer == layer).collect();
            assert!(!model.is_empty(), "visual for state {state}");
            assert!(
                model.iter().all(|v| v.light_levels & (63 << 6) != 0),
                "unlit faces on {state}"
            );
        }
    }

    #[test]
    fn grass_faces_use_distinct_tiles_and_full_face_uvs() {
        let mut cells = vec![Cell(Some(AIR)); Halo::SIZE as usize];
        cells[Halo::linearize([PADDING + 2; 3]) as usize] = Cell(Some(GRASS));
        let vertices = build_vertices(&Job {
            finite_water: None,
            queued: None,
            benchmark: false,
            lit_furnaces: BTreeSet::new(),
            hopper_outlets: BTreeMap::new(),
            crop_stages: BTreeMap::new(),
            camp_rack: BTreeMap::new(),
            cooking_pots: BTreeMap::new(),
            formed_parts: BTreeMap::new(),
            drying_contents: BTreeMap::new(),
            kitchen_surface_items: BTreeMap::new(),
            kitchen_miniatures: BTreeMap::new(),
            spice_shelves: BTreeMap::new(),
            trough_contents: BTreeMap::new(),
            mounted_items: Arc::default(),
            section: SectionPosition::new([0, 0, 0]).unwrap(),
            version: Version {
                section: 0,
                resources: 0,
            },
            sky: vec![SkyColumn::UNKNOWN; (EDGE * EDGE) as usize],
            world_bounds: None,
            cells,
        });
        assert_eq!(vertices.len(), 36);
        for &(_, normal) in &crate::materials::CUBE_FACES {
            let layer = surface_layer(GRASS, normal, false);
            assert_eq!(
                vertices
                    .iter()
                    .filter(|vertex| vertex.layer == layer)
                    .count(),
                6
            );
            for uv in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
                assert!(
                    vertices
                        .iter()
                        .any(|vertex| vertex.layer == layer && vertex.uv == uv)
                );
            }
        }
    }

    #[test]
    fn shallow_surface_only_covers_planted_rice_at_high_moisture() {
        let mut cells = vec![Cell(Some(AIR)); Halo::SIZE as usize];
        for (position, state) in [
            ([2, 2, 2], content::FARMLAND_DAMP + 6),
            ([2, 3, 2], content::YOUNG_RICE),
            ([3, 2, 2], content::FARMLAND_WET),
            ([3, 3, 2], content::RIPE_RICE),
            ([4, 2, 2], content::FARMLAND_DAMP + 6),
            ([4, 3, 2], YOUNG_CROP),
            ([5, 2, 2], content::FARMLAND_DAMP + 6),
        ] {
            cells[Halo::linearize(position.map(|axis| axis + PADDING)) as usize] =
                Cell(Some(state));
        }
        let vertices = build_vertices(&Job {
            finite_water: None,
            queued: None,
            benchmark: false,
            lit_furnaces: BTreeSet::new(),
            hopper_outlets: BTreeMap::new(),
            crop_stages: BTreeMap::new(),
            camp_rack: BTreeMap::new(),
            cooking_pots: BTreeMap::new(),
            formed_parts: BTreeMap::new(),
            drying_contents: BTreeMap::new(),
            kitchen_surface_items: BTreeMap::new(),
            kitchen_miniatures: BTreeMap::new(),
            spice_shelves: BTreeMap::new(),
            trough_contents: BTreeMap::new(),
            mounted_items: Arc::default(),
            section: SectionPosition::new([0, 0, 0]).unwrap(),
            version: Version {
                section: 0,
                resources: 0,
            },
            sky: vec![SkyColumn::UNKNOWN; (EDGE * EDGE) as usize],
            world_bounds: None,
            cells,
        });
        let water = surface_layer(FluidKind::Water.source(), [0, 1, 0], false);
        let surface: Vec<_> = vertices
            .iter()
            .filter(|vertex| vertex.layer == water)
            .collect();
        assert_eq!(surface.len(), 6);
        assert!(surface.iter().all(|vertex| {
            let [x, y, z] = vertex.position;
            (2.0..=3.0).contains(&x) && (2.0..=3.0).contains(&z) && y == 2.0 + 63.0 / 64.0
        }));
    }

    #[test]
    fn farmland_keeps_its_wall_at_the_water_edge() {
        let mut cells = vec![Cell(Some(AIR)); Halo::SIZE as usize];
        for (position, state) in [
            ([2, 2, 2], FARMLAND),
            ([3, 2, 2], content::SPRING),
            ([3, 3, 2], content::SPRING),
        ] {
            cells[Halo::linearize(position.map(|axis| axis + PADDING)) as usize] =
                Cell(Some(state));
        }
        let vertices = build_vertices(&Job {
            finite_water: None,
            queued: None,
            benchmark: false,
            lit_furnaces: BTreeSet::new(),
            hopper_outlets: BTreeMap::new(),
            crop_stages: BTreeMap::new(),
            camp_rack: BTreeMap::new(),
            cooking_pots: BTreeMap::new(),
            formed_parts: BTreeMap::new(),
            drying_contents: BTreeMap::new(),
            kitchen_surface_items: BTreeMap::new(),
            kitchen_miniatures: BTreeMap::new(),
            spice_shelves: BTreeMap::new(),
            trough_contents: BTreeMap::new(),
            mounted_items: Arc::default(),
            section: SectionPosition::new([0, 0, 0]).unwrap(),
            version: Version {
                section: 0,
                resources: 0,
            },
            sky: vec![SkyColumn::UNKNOWN; (EDGE * EDGE) as usize],
            world_bounds: None,
            cells,
        });
        let shared_faces = |layer| {
            vertices.chunks_exact(6).filter(move |face| {
                face.iter()
                    .all(|v| v.layer == layer && v.position[0] == 3.0)
            })
        };
        let edge = 2.0 + 15.0 / 16.0;
        let wall = shared_faces(surface_layer(FARMLAND, [1, 0, 0], false))
            .next()
            .unwrap();
        assert!(wall.iter().any(|v| v.position[1] == 2.0));
        assert!(wall.iter().any(|v| v.position[1] == edge));
        let exposed_water = shared_faces(flow_layer(FluidKind::Water))
            .find(|face| face.iter().any(|v| v.position[1] < 3.0))
            .unwrap();
        assert!(exposed_water.iter().all(|v| v.position[1] >= edge));
        assert!(exposed_water.iter().any(|v| v.position[1] == edge));
    }

    #[test]
    fn river_grass_mesh_keeps_both_the_plant_and_full_width_water_layer() {
        let mut cells = vec![Cell(Some(AIR)); Halo::SIZE as usize];
        cells[Halo::linearize([PADDING + 2; 3]) as usize] = Cell(Some(RIVER_GRASS));
        let vertices = build_vertices(&Job {
            finite_water: None,
            queued: None,
            benchmark: false,
            lit_furnaces: BTreeSet::new(),
            hopper_outlets: BTreeMap::new(),
            crop_stages: BTreeMap::new(),
            camp_rack: BTreeMap::new(),
            cooking_pots: BTreeMap::new(),
            formed_parts: BTreeMap::new(),
            drying_contents: BTreeMap::new(),
            kitchen_surface_items: BTreeMap::new(),
            kitchen_miniatures: BTreeMap::new(),
            spice_shelves: BTreeMap::new(),
            trough_contents: BTreeMap::new(),
            mounted_items: Arc::default(),
            section: SectionPosition::new([0, 0, 0]).unwrap(),
            version: Version {
                section: 0,
                resources: 0,
            },
            sky: vec![SkyColumn::UNKNOWN; (EDGE * EDGE) as usize],
            world_bounds: None,
            cells,
        });
        let grass = surface_layer(SEAGRASS, [0, 0, 1], false);
        assert!(vertices.iter().any(|v| v.layer == grass));
        let water = vertices
            .iter()
            .filter(|v| crate::materials::is_blended_layer(v.layer));
        assert!(water.clone().any(|v| v.position[0] == 2.0));
        assert!(water.clone().any(|v| v.position[0] == 3.0));
    }

    #[test]
    fn chicken_nest_keeps_its_model_and_the_floor_in_both_states() {
        let build_nest = |state| {
            let mut cells = vec![Cell(Some(AIR)); Halo::SIZE as usize];
            let at = [PADDING + 2; 3];
            cells[Halo::linearize(at) as usize] = Cell(Some(state));
            cells[Halo::linearize(offset_cell(at, [0, -1, 0])) as usize] = Cell(Some(STONE));
            build_vertices(&Job {
                finite_water: None,
                queued: None,
                benchmark: false,
                lit_furnaces: BTreeSet::new(),
                hopper_outlets: BTreeMap::new(),
                crop_stages: BTreeMap::new(),
                camp_rack: BTreeMap::new(),
                cooking_pots: BTreeMap::new(),
                formed_parts: BTreeMap::new(),
                drying_contents: BTreeMap::new(),
                kitchen_surface_items: BTreeMap::new(),
                kitchen_miniatures: BTreeMap::new(),
                spice_shelves: BTreeMap::new(),
                trough_contents: BTreeMap::new(),
                mounted_items: Arc::default(),
                section: SectionPosition::new([0, 0, 0]).unwrap(),
                version: Version {
                    section: 0,
                    resources: 0,
                },
                sky: vec![SkyColumn::UNKNOWN; (EDGE * EDGE) as usize],
                world_bounds: None,
                cells,
            })
        };
        let nest_layer = surface_layer(content::CHICKEN_NEST, [0, 1, 0], false);
        let floor_layer = surface_layer(STONE, [0, 1, 0], false);
        let mut models = Vec::new();
        for state in [content::CHICKEN_NEST, content::CHICKEN_NEST_WITH_EGG] {
            let vertices = build_nest(state);
            assert!(vertices.chunks_exact(6).any(|face| {
                face.iter()
                    .all(|v| v.position[1] == 2.0 && v.layer == floor_layer)
            }));
            let model: Vec<_> = vertices
                .into_iter()
                .filter(|v| v.layer == nest_layer)
                .collect();
            assert!(!model.is_empty());
            assert_eq!(
                mesh_bounds(&model),
                content::CHICKEN_NEST_BOUNDS.map(|corner| corner.map(|axis| axis + 2.0))
            );
            models.push(
                model
                    .into_iter()
                    .map(|v| (v.position, v.uv))
                    .collect::<Vec<_>>(),
            );
        }
        assert_eq!(models[0], models[1]);
    }

    #[test]
    fn glass_mesh_leaves_opaque_faces_behind_it_and_culls_internal_glass_faces() {
        let mut cells = vec![Cell(Some(AIR)); Halo::SIZE as usize];
        let adjacent =
            |offset| Halo::linearize([PADDING + offset, PADDING + 2, PADDING + 2]) as usize;
        cells[adjacent(2)] = Cell(Some(FROSTED_GLASS));
        cells[adjacent(3)] = Cell(Some(FROSTED_GLASS));
        cells[adjacent(4)] = Cell(Some(STONE));
        let vertices = build_vertices(&Job {
            finite_water: None,
            queued: None,
            benchmark: false,
            lit_furnaces: BTreeSet::new(),
            hopper_outlets: BTreeMap::new(),
            crop_stages: BTreeMap::new(),
            camp_rack: BTreeMap::new(),
            cooking_pots: BTreeMap::new(),
            formed_parts: BTreeMap::new(),
            drying_contents: BTreeMap::new(),
            kitchen_surface_items: BTreeMap::new(),
            kitchen_miniatures: BTreeMap::new(),
            spice_shelves: BTreeMap::new(),
            trough_contents: BTreeMap::new(),
            mounted_items: Arc::default(),
            section: SectionPosition::new([0, 0, 0]).unwrap(),
            version: Version {
                section: 0,
                resources: 0,
            },
            sky: vec![SkyColumn::UNKNOWN; (EDGE * EDGE) as usize],
            world_bounds: None,
            cells,
        });
        let glass = vertices
            .iter()
            .filter(|vertex| crate::materials::is_blended_layer(vertex.layer))
            .count();
        assert_eq!(glass, 9 * 6);
        assert_eq!(vertices.len() - glass, 6 * 6);
    }

    #[test]
    fn finite_water_projects_both_sides_of_a_surface_corner_without_writing_terrain() {
        let west = BlockPosition([-1, 5, 8]);
        let east = BlockPosition([0, 5, 8]);
        let mut snapshot = engine_core::Game::courtyard().snapshot();
        snapshot.finite_water = Some(engine_core::FiniteWaterSnapshot {
            volumes: vec![(west, 8), (east, 24)],
            supplied: 32,
            ..engine_core::FiniteWaterSnapshot::default()
        });
        let game = engine_core::Game::restore(snapshot).unwrap();
        assert_eq!(game.world().block(west), Some(AIR));
        assert_eq!(game.world().block(east), Some(AIR));
        let pages = BTreeMap::new();
        let mut left = capture_cells(game.world(), &pages, west.split().0);
        let mut right = capture_cells(game.world(), &pages, east.split().0);
        let left_depths = capture_finite_water(game.world(), west.split().0, &mut left).unwrap();
        let right_depths = capture_finite_water(game.world(), east.split().0, &mut right).unwrap();
        let (y, z) = (PADDING + 5, PADDING + 8);
        let left_height = fluid_corner_height(
            &left,
            [PADDING + SECTION_EDGE as u32, y, z],
            FluidKind::Water,
            Some(&left_depths),
        );
        let right_height = fluid_corner_height(
            &right,
            [PADDING, y, z],
            FluidKind::Water,
            Some(&right_depths),
        );
        assert_eq!(left_height, right_height);
        assert_eq!(left_height, 1.0 / 16.0);
    }

    #[test]
    fn neighboring_fluid_meshes_use_identical_heights_at_the_section_edge() {
        let left = SectionPosition::new([0, 0, 0]).unwrap();
        let right = SectionPosition::new([1, 0, 0]).unwrap();
        let mut simulation = Simulation::new(World::<DenseSection>::new([left, right]));
        simulation
            .step(&[
                BlockEdit {
                    position: BlockPosition([14, 2, 2]),
                    state: SHALLOW_FLOW_MAX,
                },
                BlockEdit {
                    position: BlockPosition([15, 2, 2]),
                    state: SHALLOW_FLOW_MAX,
                },
                BlockEdit {
                    position: BlockPosition([16, 2, 2]),
                    state: SHALLOW_FLOW_MIN,
                },
                BlockEdit {
                    position: BlockPosition([17, 2, 2]),
                    state: SHALLOW_FLOW_MIN,
                },
            ])
            .unwrap();
        for section in [left, right] {
            let vertices = build_vertices(&Job {
                finite_water: None,
                queued: None,
                benchmark: false,
                lit_furnaces: BTreeSet::new(),
                hopper_outlets: BTreeMap::new(),
                crop_stages: BTreeMap::new(),
                camp_rack: BTreeMap::new(),
                cooking_pots: BTreeMap::new(),
                formed_parts: BTreeMap::new(),
                drying_contents: BTreeMap::new(),
                kitchen_surface_items: BTreeMap::new(),
                kitchen_miniatures: BTreeMap::new(),
                spice_shelves: BTreeMap::new(),
                trough_contents: BTreeMap::new(),
                mounted_items: Arc::default(),
                section,
                version: Version {
                    section: 0,
                    resources: 0,
                },
                sky: vec![SkyColumn::UNKNOWN; (EDGE * EDGE) as usize],
                world_bounds: None,
                cells: capture_cells(simulation.world(), &BTreeMap::new(), section),
            });
            let layer = flow_layer(FluidKind::Water);
            let seam: Vec<_> = vertices
                .iter()
                .filter(|v| v.layer == layer && v.position[0] == 16.0 && v.position[1] > 2.0)
                .collect();
            assert!(!seam.is_empty());
            assert!(
                seam.iter()
                    .all(|v| (v.position[1] - 2.0 - 2.0 / 9.0).abs() < 0.001)
            );
            let edge = if section == left { 15.0 } else { 17.0 };
            let downhill = if section == left { 1.0 } else { -1.0 };
            assert!(vertices.iter().any(|v| {
                v.layer == layer
                    && v.position[0] == edge
                    && v.position[1] > 2.0
                    && downhill * (v.position[1] - seam[0].position[1]) > 0.05
            }));
            assert!(
                !vertices
                    .chunks_exact(6)
                    .any(|face| face.iter().all(|v| v.position[0] == 16.0))
            );
        }
    }

    #[test]
    fn lava_side_uv_uses_height_instead_of_squeezing_a_tile_into_each_face() {
        let section = SectionPosition::new([0, 0, 0]).unwrap();
        let mut simulation = Simulation::new(World::<DenseSection>::new([section]));
        let kind = FluidKind::Lava;
        simulation
            .step(&[
                BlockEdit {
                    position: BlockPosition([5, 2, 5]),
                    state: kind.source(),
                },
                BlockEdit {
                    position: BlockPosition([6, 2, 5]),
                    state: kind.flow_state(6),
                },
                BlockEdit {
                    position: BlockPosition([7, 2, 5]),
                    state: kind.flow_state(4),
                },
            ])
            .unwrap();
        let vertices = build_vertices(&Job {
            finite_water: None,
            queued: None,
            benchmark: false,
            lit_furnaces: BTreeSet::new(),
            hopper_outlets: BTreeMap::new(),
            crop_stages: BTreeMap::new(),
            camp_rack: BTreeMap::new(),
            cooking_pots: BTreeMap::new(),
            formed_parts: BTreeMap::new(),
            drying_contents: BTreeMap::new(),
            kitchen_surface_items: BTreeMap::new(),
            kitchen_miniatures: BTreeMap::new(),
            spice_shelves: BTreeMap::new(),
            trough_contents: BTreeMap::new(),
            mounted_items: Arc::default(),
            section,
            version: Version {
                section: 0,
                resources: 0,
            },
            sky: vec![SkyColumn::UNKNOWN; (EDGE * EDGE) as usize],
            world_bounds: None,
            cells: capture_cells(simulation.world(), &BTreeMap::new(), section),
        });
        let sides: Vec<_> = vertices
            .chunks_exact(6)
            .filter(|face| {
                face.iter()
                    .all(|v| v.layer == flow_layer(kind) && v.position[2] == 5.0)
            })
            .collect();
        assert_eq!(sides.len(), 3);
        for vertex in sides.into_iter().flatten() {
            let expected = (3.0 - vertex.position[1]) * 0.5;
            assert!((vertex.uv[1] - expected).abs() < 0.001);
            assert!((0.0..=0.5).contains(&vertex.uv[0]));
        }
    }

    #[test]
    fn pickup_flight_starts_at_the_visible_drop_and_accelerates_toward_the_player() {
        let mut player = engine_core::Game::runtime_lab().player();
        player.feet = [0.0, 0.0, 0.0];
        player.yaw = 0.0;
        let mut source = cube_instance([1.6, 0.25, 0.0], 0.26, STONE, -1.0, [0.0, 1.0]);
        source.sprite = 1;
        let flight = PickupFlight {
            item: content::Item::Pebble,
            source,
            started: 22,
        };
        assert_eq!(
            flight.instance(22, 0.0, player).unwrap().center,
            source.center
        );
        let middle = flight.instance(23, 0.5, player).unwrap();
        assert!((middle.center[0] - 1.2).abs() < 1e-5);
        assert!(middle.center[1] > source.center[1]);
        assert!(middle.turn[0].abs() > 0.95);
        assert!(flight.instance(25, 0.0, player).is_none());
    }

    #[test]
    fn bed_top_samples_exposed_light_instead_of_the_bed_body() {
        let section = SectionPosition::new([0, 0, 0]).unwrap();
        let mut simulation = Simulation::new(World::<DenseSection>::new([section]));
        simulation
            .step(&[
                BlockEdit {
                    position: BlockPosition([4, 1, 5]),
                    state: content::STRAW_BED,
                },
                BlockEdit {
                    position: BlockPosition([4, 1, 4]),
                    state: content::STRAW_BED + 1,
                },
            ])
            .unwrap();
        let world = simulation.world();
        let vertices = build_vertices(&Job {
            finite_water: None,
            queued: None,
            benchmark: false,
            lit_furnaces: BTreeSet::new(),
            hopper_outlets: BTreeMap::new(),
            crop_stages: BTreeMap::new(),
            camp_rack: BTreeMap::new(),
            cooking_pots: BTreeMap::new(),
            formed_parts: BTreeMap::new(),
            drying_contents: BTreeMap::new(),
            kitchen_surface_items: BTreeMap::new(),
            kitchen_miniatures: BTreeMap::new(),
            spice_shelves: BTreeMap::new(),
            trough_contents: BTreeMap::new(),
            mounted_items: Arc::default(),
            section,
            version: Version {
                section: 0,
                resources: 0,
            },
            sky: MeshWorker::new([section])
                .unwrap()
                .capture_sky(world, None, section),
            world_bounds: world.bounds(),
            cells: capture_cells(world, &BTreeMap::new(), section),
        });
        let top = vertices
            .iter()
            .filter(|v| v.position[1] == 1.25 && v.light == 1.0)
            .collect::<Vec<_>>();
        assert_eq!(top.len(), 12);
        assert!(top.iter().all(|v| (v.light_levels >> 6) & 63 == 60));
    }

    #[test]
    fn exterior_platform_corner_matches_its_open_faces() {
        let section = SectionPosition::new([0, 0, 0]).unwrap();
        let mut simulation = Simulation::new(World::<DenseSection>::new([section]));
        simulation
            .step(&[
                BlockEdit {
                    position: BlockPosition([14, 3, 8]),
                    state: STONE,
                },
                BlockEdit {
                    position: BlockPosition([15, 3, 8]),
                    state: STONE,
                },
            ])
            .unwrap();
        let world = simulation.world();
        let vertices = build_vertices(&Job {
            finite_water: None,
            queued: None,
            benchmark: false,
            lit_furnaces: BTreeSet::new(),
            hopper_outlets: BTreeMap::new(),
            crop_stages: BTreeMap::new(),
            camp_rack: BTreeMap::new(),
            cooking_pots: BTreeMap::new(),
            formed_parts: BTreeMap::new(),
            drying_contents: BTreeMap::new(),
            kitchen_surface_items: BTreeMap::new(),
            kitchen_miniatures: BTreeMap::new(),
            spice_shelves: BTreeMap::new(),
            trough_contents: BTreeMap::new(),
            mounted_items: Arc::default(),
            section,
            version: Version {
                section: 0,
                resources: 0,
            },
            sky: MeshWorker::new([section])
                .unwrap()
                .capture_sky(world, None, section),
            world_bounds: world.bounds(),
            cells: capture_cells(world, &BTreeMap::new(), section),
        });
        let exterior: Vec<_> = vertices
            .iter()
            .filter(|vertex| vertex.position[0] == 16.0 && vertex.light > 0.44)
            .collect();
        assert!(!exterior.is_empty());
        assert!(
            exterior
                .iter()
                .all(|vertex| { (vertex.light_levels >> 6) & 63 == 60 })
        );
        assert!(vertices.chunks_exact(6).any(|face| {
            face.iter()
                .all(|vertex| vertex.position[0] == 16.0 && (vertex.light_levels >> 16) == 15)
        }));
    }

    #[test]
    fn kitchen_fixture_faces_follow_a_real_lamp_in_the_dark() {
        use engine_core::{HorizontalFacing, kitchen::Fixture};
        let section = SectionPosition::new([0; 3]).unwrap();
        // Leave room for the overhanging models on every side.
        let mut cells = vec![Cell(Some(AIR)); Halo::SIZE as usize];
        let index = |x: u32, y: u32, z: u32| {
            Halo::linearize([x + PADDING, y + PADDING, z + PADDING]) as usize
        };
        for (i, &kind) in Fixture::ALL.iter().enumerate() {
            let x = 2 + 3 * (i as u32 % 5);
            let z = 2 + 3 * (i as u32 / 5);
            cells[index(x, 2, z)] = Cell(Some(kind.state(HorizontalFacing::ALL[i % 4])));
        }
        let mut job = Job {
            finite_water: None,
            queued: None,
            benchmark: false,
            lit_furnaces: BTreeSet::new(),
            hopper_outlets: BTreeMap::new(),
            crop_stages: BTreeMap::new(),
            camp_rack: BTreeMap::new(),
            cooking_pots: BTreeMap::new(),
            formed_parts: BTreeMap::new(),
            drying_contents: BTreeMap::new(),
            kitchen_surface_items: BTreeMap::new(),
            kitchen_miniatures: BTreeMap::new(),
            spice_shelves: BTreeMap::new(),
            trough_contents: BTreeMap::new(),
            mounted_items: Arc::default(),
            section,
            version: Version {
                section: 0,
                resources: 0,
            },
            sky: vec![SkyColumn::UNKNOWN; (EDGE * EDGE) as usize],
            world_bounds: None,
            cells,
        };
        let dark = build_vertices(&job);
        assert!(!dark.is_empty());
        assert!(dark.iter().all(|v| v.light_levels & 63 == 0));
        for (i, _) in Fixture::ALL.iter().enumerate() {
            job.cells[index(2 + 3 * (i as u32 % 5), 0, 3 + 3 * (i as u32 / 5))] = Cell(Some(LAMP));
        }
        let lit = build_vertices(&job);
        for (i, kind) in Fixture::ALL.iter().enumerate() {
            let x = 2.5 + 3. * (i % 5) as f32;
            let z = 2.5 + 3. * (i / 5) as f32;
            let model: Vec<_> = lit
                .iter()
                .filter(|v| {
                    v.position[1] > 1.5
                        && (v.position[0] - x).abs() < 1.4
                        && (v.position[2] - z).abs() < 1.4
                })
                .collect();
            assert!(!model.is_empty(), "{kind:?}");
            assert!(
                model.iter().all(|v| v.light_levels & 63 > 0),
                "unlit surface on {kind:?}"
            );
        }
    }

    #[test]
    fn mesh_samples_lamp_light_across_seam_and_rebuilds_after_removal() {
        let left = SectionPosition::new([-1, 0, 0]).unwrap();
        let right = SectionPosition::new([0, 0, 0]).unwrap();
        let mut world = Simulation::new(World::<DenseSection>::new([left, right]));
        let lamp = BlockPosition([-1, 7, 8]);
        world
            .step(&[
                BlockEdit {
                    position: lamp,
                    state: LAMP,
                },
                BlockEdit {
                    position: BlockPosition([2, 7, 8]),
                    state: STONE,
                },
            ])
            .unwrap();
        let brightest = |world: &World<DenseSection>| {
            build_vertices(&Job {
                finite_water: None,
                queued: None,
                benchmark: false,
                lit_furnaces: BTreeSet::new(),
                hopper_outlets: BTreeMap::new(),
                crop_stages: BTreeMap::new(),
                camp_rack: BTreeMap::new(),
                cooking_pots: BTreeMap::new(),
                formed_parts: BTreeMap::new(),
                drying_contents: BTreeMap::new(),
                kitchen_surface_items: BTreeMap::new(),
                kitchen_miniatures: BTreeMap::new(),
                spice_shelves: BTreeMap::new(),
                trough_contents: BTreeMap::new(),
                mounted_items: Arc::default(),
                section: right,
                version: Version {
                    section: 0,
                    resources: 0,
                },
                sky: vec![SkyColumn::UNKNOWN; (EDGE * EDGE) as usize],
                world_bounds: None,
                cells: capture_cells(world, &BTreeMap::new(), right),
            })
            .into_iter()
            .filter(|vertex| vertex.position[0] >= 2.0)
            .map(|vertex| (vertex.light_levels & 63) as f32 / 60.0)
            .fold(0.0, f32::max)
        };
        let before = brightest(world.world());
        assert!(before > 0.5);
        world
            .step(&[BlockEdit {
                position: BlockPosition([0, 7, 8]),
                state: STONE,
            }])
            .unwrap();
        assert!(brightest(world.world()) < before);
        world
            .step(&[BlockEdit {
                position: lamp,
                state: AIR,
            }])
            .unwrap();
        assert_eq!(brightest(world.world()), 0.0);
    }

    #[test]
    fn late_meshes_are_rejected_after_boundary_or_resource_invalidation() {
        let left = SectionPosition::new([-1, 0, 0]).unwrap();
        let right = SectionPosition::new([0, 0, 0]).unwrap();
        let mut worker = MeshWorker::new([left, right]).unwrap();
        let stale = Mesh {
            timing: None,
            benchmark: MeshWork::default(),
            section: left,
            version: worker.versions[&left],
            vertices: Vec::new(),
            light: Vec::new(),
        };
        assert!(worker.is_current(&stale));
        worker.invalidate(BTreeSet::from([left, right]));
        assert!(!worker.is_current(&stale));
        let latest = Mesh {
            version: worker.versions[&left],
            ..stale
        };
        assert!(worker.is_current(&latest));
        worker.refresh_resources();
        assert!(!worker.is_current(&latest));
    }

    #[test]
    fn removing_and_readding_a_section_never_accepts_its_old_mesh() {
        let left = SectionPosition::new([-1, 0, 0]).unwrap();
        let right = SectionPosition::new([0, 0, 0]).unwrap();
        let far = SectionPosition::new([3, 0, 0]).unwrap();
        let diagonal = SectionPosition::new([0, 1, 1]).unwrap();
        let mut worker = MeshWorker::new([left, right, diagonal, far]).unwrap();
        let old_left = Mesh {
            timing: None,
            benchmark: MeshWork::default(),
            section: left,
            version: worker.versions[&left],
            vertices: Vec::new(),
            light: Vec::new(),
        };
        let old_right = Mesh {
            timing: None,
            benchmark: MeshWork::default(),
            section: right,
            version: worker.versions[&right],
            vertices: Vec::new(),
            light: Vec::new(),
        };
        let far_version = worker.versions[&far];
        worker.pending.clear();

        worker.update_residency(engine_core::Game::runtime_lab().world(), &[], &[left]);
        assert_eq!(worker.pending, BTreeSet::from([right, diagonal]));
        assert!(!worker.is_current(&old_left));
        assert!(!worker.is_current(&old_right));

        worker.refresh_resources();
        worker.pending.clear();
        worker.update_residency(engine_core::Game::runtime_lab().world(), &[left], &[]);
        assert_eq!(worker.pending, BTreeSet::from([left, right, diagonal]));
        assert_ne!(worker.versions[&left].section, old_left.version.section);
        assert_eq!(
            worker.versions[&left].resources,
            worker.versions[&right].resources
        );
        assert_eq!(worker.versions[&far].section, far_version.section);
        assert!(!worker.is_current(&old_left));
    }
    #[test]
    fn entry_waits_for_near_terrain_and_mesh_before_releasing_input() {
        let game = engine_core::Game::stone_age_world(1122);
        let world = game.world();
        let preview = game.terrain_preview().unwrap();
        let view = Interest::around(game.player(), 2);
        let mut worker = MeshWorker::new(world.section_positions()).unwrap();
        worker.begin_entry(world, Some(preview), view, 0);
        let entry = worker.entry.as_mut().unwrap();
        let residents: Vec<_> = entry.targets.iter().copied().collect();
        for section in residents {
            entry.mesh_ready(section);
        }
        let center = view.center;
        assert_eq!(entry.near_columns, 1);
        let column = PreviewColumn {
            position: center,
            surface: preview.surface_mesh_sections(center),
            pages: Vec::new(),
            work: Default::default(),
        };
        worker.publish_preview(preview, column);
        let entry = worker.entry.as_mut().unwrap();
        let near: Vec<_> = entry
            .remaining
            .iter()
            .filter(|&&pos| entry.near.includes(pos))
            .copied()
            .collect();
        for section in near {
            entry.mesh_ready(section);
        }
        let (ready, total) = worker.entry_progress().unwrap();
        assert_eq!(ready, total);
        assert!(worker.is_entering());
        worker.allow_play();
        assert!(!worker.is_entering());
        assert!(
            worker.finish_entry().is_none(),
            "outer terrain is still being prepared"
        );
    }

    #[test]
    fn entry_queues_lower_pages_missing_from_the_normal_preview() {
        let game = engine_core::Game::stone_age_world(1122);
        let world = game.world();
        let preview = game.terrain_preview().unwrap();
        let view = Interest {
            center: [-9, 15],
            radius: 0,
        };
        let riverbed = SectionPosition::new([-9, 0, 15]).unwrap();
        let mut worker = MeshWorker::new(world.section_positions()).unwrap();

        worker.update_preview(world, preview, view);
        assert!(!worker.preview_targets.contains(&riverbed));
        worker.begin_entry(world, Some(preview), view, 0);
        worker.update_preview(world, preview, view);
        let terrain = preview.column(view.center).unwrap().prepare();
        let surface = terrain.surface_mesh_sections();
        let pages = surface
            .clone()
            .map(|y| {
                let page = SectionPosition::new([-9, y, 15]).unwrap();
                (page, terrain.section(y).unwrap())
            })
            .collect();
        worker.publish_preview(
            preview,
            PreviewColumn {
                position: view.center,
                surface,
                pages,
                work: Default::default(),
            },
        );
        let entry = worker.entry.as_mut().unwrap();
        assert!(entry.targets.contains(&riverbed));
        assert!(entry.targets.is_subset(&worker.pending));
        for section in entry.targets.clone() {
            entry.mesh_ready(section);
        }
        worker.allow_play();
        assert!(worker.finish_entry().is_some());
        worker.update_preview(world, preview, view);
        assert!(!worker.preview_targets.contains(&riverbed));
        assert!(!worker.pending.contains(&riverbed));
    }

    #[test]
    fn independent_observers_move_and_evict_meshes_without_changing_simulation() {
        use engine_core::{Game, Motion};

        let [left, middle, right] = [-3, 0, 3].map(|x| SectionPosition::new([x, 0, 0]).unwrap());
        let mut observer_a = MeshWorker::new([left, middle, right]).unwrap();
        let mut observer_b = MeshWorker::new([left, middle, right]).unwrap();
        let mut world = Game::runtime_lab();
        let mut authority_only = Game::runtime_lab();
        for tick in 0..250 {
            let x = if tick % 2 == 0 { -3 } else { 3 };
            observer_a.set_view(Interest {
                center: [x, 0],
                radius: 0,
            });
            observer_b.set_view(Interest {
                center: [-x, 0],
                radius: 0,
            });
            assert_eq!(
                observer_a.next_sections(1, None).first().copied(),
                Some(if x < 0 { left } else { right })
            );
            assert_eq!(
                observer_b.next_sections(1, None).first().copied(),
                Some(if x < 0 { right } else { left })
            );
            world.step(Motion::default(), &[]);
            authority_only.step(Motion::default(), &[]);
        }
        observer_a.cached.extend([left, middle, right]);
        let now = Instant::now();
        let center = Interest {
            center: [0, 0],
            radius: 0,
        };
        assert!(observer_a.update_view(center, now).is_empty());
        let returned = Interest {
            center: [-3, 0],
            radius: 0,
        };
        assert!(
            observer_a
                .update_view(returned, now + Duration::from_millis(100))
                .is_empty()
        );
        assert_eq!(observer_a.update_view(returned, now + CACHE_GRACE), [right]);
        assert_eq!(
            observer_a.update_view(returned, now + CACHE_GRACE + Duration::from_millis(100)),
            [middle]
        );
        assert!(observer_a.cached.contains(&left));
        assert_eq!(world.snapshot(), authority_only.snapshot());
        assert_eq!(
            world
                .survival()
                .unwrap()
                .furnace(BlockPosition([5, 1, 5]))
                .unwrap()
                .output,
            1
        );
    }
}
