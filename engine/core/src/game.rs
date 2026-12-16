use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockEdit, BlockPosition, BlockState, DamageKind, DenseSection, FiniteWaterSnapshot,
    Motion, Player, RELAY, RayHit, SECTION_BLOCKS, SECTION_MATERIALS, SectionIndex,
    SectionPosition, SectionStorage, SmelterModule, StoneAgeProgress, StoneAgeTask, Survival,
    SurvivalAction, World, WorldBounds, block_name,
    content::{
        FROSTED_GLASS, FURNACE, FluidKind, GRAIN_CABINET, GRAIN_CABINET_WEST, HOPPER, Item, LAMP,
        MODULE_SMELTER, STONE, STONE_BOUND_CHEST, WOODEN_BOX, is_solid,
    },
    terrain::{self, geology},
};

const STREAM_LOAD_RADIUS: i32 = 2;
const STREAM_KEEP_RADIUS: u32 = 3;
const STREAM_LOADS_PER_TICK: usize = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Mine,
    Place(BlockState),
    Interact,
    Pulse,
    ToggleRelay,
    Survival(SurvivalAction),
    Control(ControlAction),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlAction {
    ToggleFurnaceStrategy(BlockPosition),
    ToggleSignalSwitch(BlockPosition),
    SetSmelterModule(Option<SmelterModule>),
    DeployModuleSmelter(BlockPosition),
    SetSparseTrees(bool),
    SetStatusPreview(u16),
    SetWaterFeed {
        position: BlockPosition,
        units: u8,
    },
    SetWaterOutlet {
        position: BlockPosition,
        open: bool,
    },
    PourFiniteLava {
        position: BlockPosition,
        units: u8,
    },
    EditTerrain(TerrainEdit),
    GiveDirectItem {
        item: Item,
        count: u16,
    },
    GiveCatalogItem {
        item: Item,
        count: u16,
        remaining_durability: Option<u16>,
    },
    SetBinLids {
        open: bool,
        shard: usize,
        shards: std::num::NonZeroUsize,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerrainEdit {
    Set(BlockEdit),
    Harvest(BlockPosition),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Edited,
    NoTarget,
    BlockedPlacement,
    RelayEnabled(bool),
    RelayDisabled,
    RelayCount(u64),
    SurvivalMessage(&'static str),
    ChestOpened(BlockPosition),
    WoodenCartOpened(u64),
    SeedBagOpened(std::num::NonZeroU64),
    MealBoxOpened(std::num::NonZeroU64),
    GrainSackOpened(std::num::NonZeroU64),
    CottonBackpackOpened(std::num::NonZeroU64),
    Control(Result<&'static str, &'static str>),
    BinLids { open: bool, changed: usize },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SoundCue {
    Chest { open: bool },
    Lever { powered: bool },
    Actuator { extended: bool },
    Ignite,
    CookingFoodPlaced,
    Till,
    FillCup,
    PourLava,
    Drink,
    Burp,
    Fizz,
    Quench,
    Thunder,
    Animal(crate::AnimalKind, crate::AnimalSound),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldSound {
    pub position: BlockPosition,
    pub cue: SoundCue,
}

#[derive(Default)]
pub struct StepTimings {
    pub prepare_us: u64,
    pub stream_load_us: u64,
    pub movement_us: u64,
    pub world_rules_us: u64,
    pub actions_us: u64,
    pub finite_fluids_us: u64,
    pub relays_us: u64,
    pub objects_us: u64,
    pub wildlife_snow_us: u64,
    pub stream_evict_us: u64,
}

pub struct GameStep {
    pub timings: StepTimings,
    pub changed_sections: BTreeSet<SectionPosition>,
    pub water_presence_changed: Vec<BlockPosition>,
    pub added_sections: Vec<SectionPosition>,
    pub removed_sections: Vec<SectionPosition>,
    pub outcomes: Vec<Outcome>,
    /// Vertical rise from auto-stepping during horizontal movement.
    pub step_up: f32,
    pub sprinting: bool,
    pub hopper_moves: u32,
    pub fluid_edits: usize,
    pub fluids: crate::fluid::FluidActivity,
    pub fire: crate::fire::FireActivity,
    pub terrain_placed: usize,
    pub terrain_removed: usize,
    pub placed_blocks: Vec<BlockEdit>,
    pub drops_spawned: usize,
    pub drops_removed: usize,
    pub drops_burned: usize,
    pub drops_expired: usize,
    pub hotbar_pickups: [Option<crate::HotbarPickup>; 9],
    pub picked_up_item: bool,
    /// Copies of the visible drops with the exact counts accepted by the player's inventory.
    pub drop_pickups: Vec<crate::GroundDrop>,
    pub completed_tasks: Vec<StoneAgeTask>,
    pub damage: Option<DamageKind>,
    pub sounds: Vec<WorldSound>,
    pub bin_lids_opened: usize,
    pub bin_lids_closed: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StreamState {
    #[serde(default = "stream_generator_version")]
    generator_version: u8,
    bounds: WorldBounds,
    retained: BTreeSet<[i32; 3]>,
    #[serde(default)]
    terrain_rules: Option<TerrainRules>,
}

#[derive(Clone, Copy)]
pub struct TerrainPreview<'a> {
    stream: &'a StreamState,
    seed: u64,
}

impl TerrainPreview<'_> {
    pub fn revision(self) -> u64 {
        self.stream
            .terrain_rules
            .as_ref()
            .map_or(0, |rules| rules.revision)
    }

    pub fn contains(self, position: SectionPosition) -> bool {
        (self.stream.is_geology() || position.coordinates()[1] == 0)
            && self.stream.bounds.contains(position.origin())
    }

    pub fn surface_sections(self) -> std::ops::RangeInclusive<i32> {
        self.stream.surface_sections()
    }

    pub fn surface_mesh_sections(self, column: [i32; 2]) -> std::ops::RangeInclusive<i32> {
        self.column(column).map_or_else(
            || self.surface_sections(),
            |source| source.prepare().surface_mesh_sections(),
        )
    }

    pub fn geology_surface(self, x: i32, z: i32) -> Option<geology::TerrainSurface> {
        let profile = self.stream.geology_profile()?;
        self.stream
            .bounds
            .contains(BlockPosition([x, 0, z]))
            .then(|| geology::surface_sample(self.seed, profile, x, z))
    }

    pub fn section(self, position: SectionPosition) -> Option<DenseSection> {
        self.contains(position)
            .then(|| self.stream.section(self.seed, position))
    }

    pub fn column(self, [x, z]: [i32; 2]) -> Option<TerrainColumn> {
        let probe = SectionPosition::new([x, *self.surface_sections().start(), z])?;
        self.contains(probe)
            .then(|| self.stream.column(self.seed, [x, z]))
    }

    pub(crate) fn is_empty_above_ground(self, position: SectionPosition) -> bool {
        position.coordinates()[1] > *self.surface_sections().end()
    }
}

/// The complete generator inputs for one horizontal chunk. It owns no world state.
#[derive(Clone, Copy)]
pub struct TerrainColumn {
    seed: u64,
    position: [i32; 2],
    profile: Option<geology::Profile>,
    sparse: bool,
    bounds: WorldBounds,
}

impl TerrainColumn {
    pub fn prepare(self) -> PreparedTerrainColumn {
        PreparedTerrainColumn {
            source: self,
            terrain: self
                .profile
                .map(|profile| geology::ColumnTerrain::new(self.seed, profile, self.position)),
        }
    }
}

pub struct PreparedTerrainColumn {
    source: TerrainColumn,
    terrain: Option<geology::ColumnTerrain>,
}

impl PreparedTerrainColumn {
    pub fn surface_mesh_sections(&self) -> std::ops::RangeInclusive<i32> {
        self.terrain
            .as_ref()
            .map_or(0..=0, geology::ColumnTerrain::surface_mesh_sections)
    }

    pub fn section(&self, y: i32) -> Option<DenseSection> {
        let TerrainColumn {
            seed,
            position: [x, z],
            sparse,
            bounds,
            ..
        } = self.source;
        let position = SectionPosition::new([x, y, z])?;
        if !bounds.contains(position.origin()) || (self.terrain.is_none() && y != 0) {
            return None;
        }
        Some(self.terrain.as_ref().map_or_else(
            || terrain::stream_section(seed, position, sparse, bounds),
            |terrain| terrain.section(y, sparse),
        ))
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct TerrainRules {
    sparse: bool,
    revision: u64,
    regular_pages: BTreeSet<[i32; 2]>,
    sparse_pages: BTreeSet<[i32; 2]>,
}

impl TerrainRules {
    fn new() -> Self {
        Self {
            sparse: false,
            revision: 1,
            regular_pages: BTreeSet::new(),
            sparse_pages: BTreeSet::new(),
        }
    }

    fn profile(&self, [x, z]: [i32; 2]) -> Option<bool> {
        if self.sparse_pages.contains(&[x, z]) {
            Some(true)
        } else if self.regular_pages.contains(&[x, z]) {
            Some(false)
        } else {
            None
        }
    }

    fn record_profile(&mut self, column: [i32; 2]) {
        if self.profile(column).is_some() {
            return;
        }
        if self.sparse {
            self.sparse_pages.insert(column);
        } else {
            self.regular_pages.insert(column);
        }
    }

    fn valid(
        &self,
        bounds: WorldBounds,
        sections: &BTreeMap<SectionPosition, Vec<BlockState>>,
        geology: bool,
    ) -> bool {
        self.revision > 0
            && self.regular_pages.is_disjoint(&self.sparse_pages)
            && self
                .regular_pages
                .iter()
                .chain(&self.sparse_pages)
                .all(|&[x, z]| {
                    SectionPosition::new([x, 0, z])
                        .is_some_and(|section| bounds.contains(section.origin()))
                })
            && sections.keys().all(|position| {
                let [x, y, z] = position.coordinates();
                (!geology && y != 0) || self.profile([x, z]).is_some()
            })
    }
}

const fn stream_generator_version() -> u8 {
    1
}

// Keep saved versions mapped to their original rules. Assign changed terrain output a new version.
const FIRST_GEOLOGY_GENERATOR_VERSION: u8 = 2;
const VARIED_GEOLOGY_GENERATOR_VERSION: u8 = 3;
const FLOODPLAINS_GENERATOR_VERSION: u8 = 4;
const VEGETATION_GENERATOR_VERSION: u8 = 5;
const RIVERBANKS_GENERATOR_VERSION: u8 = 6;
const RIVERBEDS_GENERATOR_VERSION: u8 = 7;
const FORESTS_GENERATOR_VERSION: u8 = 8;
const TEMPERATE_GENERATOR_VERSION: u8 = 9;
const FLORA_GENERATOR_VERSION: u8 = 10;
const WILD_CROPS_GENERATOR_VERSION: u8 = 11;
const CLIMATE_GENERATOR_VERSION: u8 = 12;
const GEOLOGY_GENERATOR_VERSION: u8 = 13;
const MEADOW_CABBAGE_GENERATOR_VERSION: u8 = 14;
const STONE_AGE_GENERATOR_VERSION: u8 = 15;
const FARMSTEAD_GENERATOR_VERSION: u8 = 16;
const FORESTRY_GENERATOR_VERSION: u8 = 17;
const SALT_DEPOSITS_GENERATOR_VERSION: u8 = 18;
const KITCHEN_HERBS_GENERATOR_VERSION: u8 = 19;

impl StreamState {
    fn geology_profile(&self) -> Option<geology::Profile> {
        match self.generator_version {
            FIRST_GEOLOGY_GENERATOR_VERSION => Some(geology::Profile::First),
            VARIED_GEOLOGY_GENERATOR_VERSION => Some(geology::Profile::Varied),
            FLOODPLAINS_GENERATOR_VERSION => Some(geology::Profile::Floodplains),
            VEGETATION_GENERATOR_VERSION => Some(geology::Profile::Vegetation),
            RIVERBANKS_GENERATOR_VERSION => Some(geology::Profile::Riverbanks),
            RIVERBEDS_GENERATOR_VERSION => Some(geology::Profile::Riverbeds),
            FORESTS_GENERATOR_VERSION => Some(geology::Profile::Forests),
            TEMPERATE_GENERATOR_VERSION => Some(geology::Profile::Temperate),
            FLORA_GENERATOR_VERSION => Some(geology::Profile::Flora),
            WILD_CROPS_GENERATOR_VERSION => Some(geology::Profile::Crops),
            CLIMATE_GENERATOR_VERSION => Some(geology::Profile::Climate),
            GEOLOGY_GENERATOR_VERSION => Some(geology::Profile::CropPatches),
            MEADOW_CABBAGE_GENERATOR_VERSION => Some(geology::Profile::MeadowCabbage),
            STONE_AGE_GENERATOR_VERSION => Some(geology::Profile::RiverNetwork),
            FARMSTEAD_GENERATOR_VERSION => Some(geology::Profile::Farmstead),
            FORESTRY_GENERATOR_VERSION => Some(geology::Profile::Forestry),
            SALT_DEPOSITS_GENERATOR_VERSION => Some(geology::Profile::SaltDeposits),
            KITCHEN_HERBS_GENERATOR_VERSION => Some(geology::Profile::KitchenHerbs),
            _ => None,
        }
    }

    fn is_geology(&self) -> bool {
        self.geology_profile().is_some()
    }

    fn surface_sections(&self) -> std::ops::RangeInclusive<i32> {
        self.geology_profile()
            .map_or(0..=0, geology::Profile::surface_sections)
    }

    fn column(&self, seed: u64, position: [i32; 2]) -> TerrainColumn {
        let sparse = self
            .terrain_rules
            .as_ref()
            .is_some_and(|rules| rules.profile(position).unwrap_or(rules.sparse));
        TerrainColumn {
            seed,
            position,
            profile: self.geology_profile(),
            sparse,
            bounds: self.bounds,
        }
    }

    fn section(&self, seed: u64, position: SectionPosition) -> DenseSection {
        let [x, _, z] = position.coordinates();
        let source = self.column(seed, [x, z]);
        if let Some(profile) = source.profile {
            geology::section(seed, profile, position, source.sparse)
        } else {
            terrain::stream_section(seed, position, source.sparse, self.bounds)
        }
    }

    fn load_sections(
        &mut self,
        world: &mut World<DenseSection>,
        seed: u64,
        [cx, cy, cz]: [i32; 3],
        radius: i32,
        budget: usize,
    ) -> Vec<SectionPosition> {
        let geology = self.is_geology();
        let heights = self
            .geology_profile()
            .map_or(0..=1, |profile| -3..=profile.ceiling_section());
        let surface = self.surface_sections();
        let mut missing = Vec::new();
        for x in cx - radius..=cx + radius {
            for z in cz - radius..=cz + radius {
                for y in heights.clone() {
                    if geology && !surface.contains(&y) && y.abs_diff(cy) > 1 {
                        continue;
                    }
                    let position =
                        SectionPosition::new([x, y, z]).expect("stream bounds are finite");
                    if self.bounds.contains(position.origin())
                        && world.section_states(position).is_none()
                    {
                        missing.push(position);
                    }
                }
            }
        }
        missing.sort_unstable_by_key(|position| {
            let [x, y, z] = position.coordinates();
            let dx = x.abs_diff(cx);
            let dz = z.abs_diff(cz);
            let dy = if geology { y.abs_diff(cy) } else { 0 };
            (dx.max(dz).max(dy), dx + dz + dy, y, x, z)
        });
        missing.truncate(budget);
        let mut terrain = BTreeMap::new();
        for &position in &missing {
            let [x, y, z] = position.coordinates();
            if (geology || y == 0)
                && let Some(rules) = &mut self.terrain_rules
            {
                rules.record_profile([x, z]);
            }
            let storage = if geology {
                terrain
                    .entry([x, z])
                    .or_insert_with(|| self.column(seed, [x, z]).prepare())
                    .section(y)
                    .expect("stream requested a page inside its bounds")
            } else {
                self.section(seed, position)
            };
            assert!(
                world.insert_section(position, storage),
                "stream requested an invalid section"
            );
        }
        missing
    }

    fn evict_sections(
        &self,
        world: &mut World<DenseSection>,
        survival: &Survival,
        [cx, cy, cz]: [i32; 3],
    ) -> Vec<SectionPosition> {
        let protected: BTreeSet<_> = survival
            .drops()
            .iter()
            .map(|drop| drop.position.split().0)
            .chain(survival.projectiles().iter().map(|projectile| {
                BlockPosition(projectile.position().map(|axis| axis.floor() as i32))
                    .split()
                    .0
            }))
            .chain(survival.spawn().into_iter().flat_map(|position| {
                [-1, 0, 1]
                    .into_iter()
                    .filter_map(move |dy| position.checked_offset([0, dy, 0]))
                    .map(|position| position.split().0)
            }))
            .collect();
        let surface = self.surface_sections();
        let removed: Vec<_> = world
            .section_positions()
            .filter(|position| {
                let [x, y, z] = position.coordinates();
                let outside = x.abs_diff(cx).max(z.abs_diff(cz)) > STREAM_KEEP_RADIUS;
                let far_below_surface =
                    self.is_geology() && !surface.contains(&y) && y.abs_diff(cy) > 2;
                (outside || far_below_surface)
                    && !self.retained.contains(&position.coordinates())
                    && !protected.contains(position)
            })
            .collect();
        for &section in &removed {
            world.remove_section(section);
        }
        removed
    }
}

fn feet_block(player: Player) -> BlockPosition {
    BlockPosition(player.feet.map(|axis| axis.floor() as i32))
}

fn stream_center(player: Player) -> [i32; 3] {
    feet_block(player).split().0.coordinates()
}

fn safe_player_at(world: &World<DenseSection>, feet: BlockPosition) -> Option<Player> {
    let head = feet.checked_offset([0, 1, 0])?;
    let support = feet.checked_offset([0, -1, 0])?;
    let clear = |position| {
        world
            .block(position)
            .is_some_and(|state| !is_solid(state) && FluidKind::at(state).is_none())
    };
    if feet
        .0
        .iter()
        .any(|coordinate| coordinate.unsigned_abs() >= 1_000_000)
        || !clear(feet)
        || !clear(head)
        || !world.block(support).is_some_and(is_solid)
    {
        return None;
    }
    let [x, y, z] = feet.0;
    Some(Player {
        feet: [x as f32 + 0.5, y as f32, z as f32 + 0.5],
        yaw: 0.0,
        pitch: 0.0,
        vertical_speed: 0.0,
        horizontal_motion: [0.0; 2],
        ice_inertia: false,
        jump_cooldown: 0,
        crouched: false,
        swimming: false,
    })
}

fn find_respawn(
    world: &World<DenseSection>,
    preferred: BlockPosition,
    current: BlockPosition,
) -> Option<Player> {
    let nearby = [
        [0, 0],
        [-1, 0],
        [0, -1],
        [0, 1],
        [1, 0],
        [-1, -1],
        [-1, 1],
        [1, -1],
        [1, 1],
    ];
    for anchor in [preferred, current] {
        for dy in [0, 1, -1, 2, -2, 3, -3] {
            for [dx, dz] in nearby {
                if let Some(cell) = anchor.checked_offset([dx, dy, dz])
                    && let Some(player) = safe_player_at(world, cell)
                {
                    return Some(player);
                }
            }
        }
    }
    // Searching further is only necessary after both nearby spawn areas are obstructed.
    world.section_positions().find_map(|section| {
        let origin = section.origin();
        SectionIndex::all().find_map(|index| {
            origin
                .checked_offset(index.coordinates())
                .and_then(|cell| safe_player_at(world, cell))
        })
    })
}

#[derive(Debug, PartialEq)]
pub struct GameSnapshot {
    pub tick: u64,
    pub player: Player,
    pub relay_enabled: bool,
    pub relays: BTreeMap<BlockPosition, u64>,
    pub sections: BTreeMap<SectionPosition, Vec<BlockState>>,
    pub survival: Option<Survival>,
    pub stream: Option<StreamState>,
    pub finite_water: Option<FiniteWaterSnapshot>,
}

pub struct Game {
    world: World<DenseSection>,
    tick: u64,
    player: Player,
    relay_enabled: bool,
    relays: BTreeMap<BlockPosition, u64>,
    survival: Option<Survival>,
    stream: Option<StreamState>,
}

impl Game {
    pub fn courtyard() -> Self {
        let mut world = World::new([-1, 0].map(|x| SectionPosition::new([x, 0, 0]).unwrap()));
        let mut edits = Vec::new();
        for x in -16..16 {
            for z in 0..16 {
                let state = if z == 8 || x == -1 || x == 0 { 3 } else { 1 };
                edits.push(BlockEdit {
                    position: BlockPosition([x, 0, z]),
                    state,
                });
            }
        }
        for x in [-9, 5] {
            for z in [3, 12] {
                for y in 1..=4 {
                    edits.push(BlockEdit {
                        position: BlockPosition([x, y, z]),
                        state: if y == 4 { 3 } else { 2 },
                    });
                }
            }
        }
        let relay = BlockPosition([-4, 2, 4]);
        edits.extend([
            BlockEdit {
                position: BlockPosition([-4, 1, 4]),
                state: 2,
            },
            BlockEdit {
                position: relay,
                state: RELAY,
            },
        ]);
        world
            .apply(&edits)
            .expect("courtyard edits are in loaded sections");
        Self {
            world,
            tick: 0,
            player: Player {
                feet: [-3.5, 1.0, 9.0],
                yaw: 0.0,
                pitch: 0.0,
                vertical_speed: 0.0,
                horizontal_motion: [0.0; 2],
                ice_inertia: false,
                jump_cooldown: 0,
                crouched: false,
                swimming: false,
            },
            relay_enabled: true,
            relays: BTreeMap::from([(relay, 0)]),
            survival: None,
            stream: None,
        }
    }

    pub fn survival_world(seed: u64) -> Self {
        let (world, player) = terrain::generate(seed);
        let mut survival = Survival::new_player(seed);
        survival.init_spawn(player);
        Self {
            world,
            player,
            tick: 0,
            relay_enabled: false,
            relays: BTreeMap::new(),
            survival: Some(survival),
            stream: None,
        }
    }

    pub fn streaming_world(seed: u64) -> Self {
        Self::new_streaming_world(
            seed,
            stream_generator_version(),
            terrain::stream_bounds(),
            terrain::spawn(seed),
        )
    }

    pub fn geology_world(seed: u64) -> Self {
        let profile = geology::Profile::CropPatches;
        Self::new_streaming_world(
            seed,
            GEOLOGY_GENERATOR_VERSION,
            profile.bounds(),
            geology::spawn(seed, profile),
        )
    }

    pub fn stone_age_world(seed: u64) -> Self {
        let profile = geology::Profile::KitchenHerbs;
        let mut game = Self::new_streaming_world(
            seed,
            KITCHEN_HERBS_GENERATOR_VERSION,
            profile.bounds(),
            geology::stone_age_spawn(seed, profile),
        );
        if let Some(survival) = &mut game.survival {
            survival.begin_stone_age();
            survival.configure_research(true);
        }
        game
    }

    pub fn is_stone_age(&self) -> bool {
        self.survival
            .as_ref()
            .is_some_and(|survival| survival.crafting().is_stone_age())
    }

    fn new_streaming_world(
        seed: u64,
        generator_version: u8,
        bounds: WorldBounds,
        player: Player,
    ) -> Self {
        let mut stream = StreamState {
            generator_version,
            bounds,
            retained: BTreeSet::new(),
            terrain_rules: Some(TerrainRules::new()),
        };
        let mut world = World::with_bounds(stream.bounds, []).expect("stream bounds are valid");
        stream.load_sections(&mut world, seed, stream_center(player), 1, usize::MAX);
        let player = if player.collides(&world) {
            let current = feet_block(player);
            find_respawn(&world, current, current).unwrap_or(player)
        } else {
            player
        };
        world.track_edits();
        let mut survival = if matches!(
            generator_version,
            STONE_AGE_GENERATOR_VERSION
                | FARMSTEAD_GENERATOR_VERSION
                | FORESTRY_GENERATOR_VERSION
                | SALT_DEPOSITS_GENERATOR_VERSION
                | KITCHEN_HERBS_GENERATOR_VERSION
        ) {
            Survival::new(seed)
        } else {
            Survival::new_player(seed)
        };
        if generator_version >= WILD_CROPS_GENERATOR_VERSION {
            survival.use_wild_seed_sources();
        }
        if generator_version >= CLIMATE_GENERATOR_VERSION {
            survival.enable_climate();
        }
        survival.init_spawn(player);
        Self {
            world,
            player,
            tick: 0,
            relay_enabled: false,
            relays: BTreeMap::new(),
            survival: Some(survival),
            stream: Some(stream),
        }
    }

    pub fn runtime_lab() -> Self {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let stations = [[5, 1, 5], [7, 1, 5]].map(BlockPosition);
        let mut edits = Vec::new();
        for x in 0..16 {
            for z in 0..16 {
                edits.push(BlockEdit {
                    position: BlockPosition([x, 0, z]),
                    state: STONE,
                });
            }
        }
        edits.extend(stations.map(|position| BlockEdit {
            position,
            state: FURNACE,
        }));
        edits.extend([[4, 1, 5], [4, 2, 5]].map(|position| BlockEdit {
            position: BlockPosition(position),
            state: FROSTED_GLASS,
        }));
        edits.push(BlockEdit {
            position: BlockPosition([6, 1, 4]),
            state: LAMP,
        });
        world
            .apply(&edits)
            .expect("lab edits are in the loaded section");
        let player = Player {
            feet: [6.5, 1.0, 9.25],
            yaw: 0.0,
            pitch: -0.35,
            vertical_speed: 0.0,
            horizontal_motion: [0.0; 2],
            ice_inertia: false,
            jump_cooldown: 0,
            crouched: false,
            swimming: false,
        };
        let mut survival = Survival::runtime_lab(stations);
        survival.init_spawn(player);
        Self {
            world,
            tick: 0,
            player,
            relay_enabled: false,
            relays: BTreeMap::new(),
            survival: Some(survival),
            stream: None,
        }
    }

    pub fn survival(&self) -> Option<&Survival> {
        self.survival.as_ref()
    }

    pub fn set_catalog_cheats_enabled(&mut self, enabled: bool) {
        if let Some(mode) = self.survival.as_mut() {
            mode.set_catalog_cheats_enabled(enabled);
        }
    }

    pub fn research_observation(
        &self,
        main_slot: usize,
    ) -> Option<crate::research::ObservationPreview> {
        self.survival()?
            .observation_preview(&self.world, self.player, main_slot)
    }

    pub fn is_streaming(&self) -> bool {
        self.stream.is_some()
    }

    pub fn is_geology(&self) -> bool {
        self.stream.as_ref().is_some_and(StreamState::is_geology)
    }

    pub fn locate_iron(&self) -> Result<Option<BlockPosition>, &'static str> {
        let profile = self
            .stream
            .as_ref()
            .and_then(StreamState::geology_profile)
            .ok_or("Ore location is available in geology worlds")?;
        let survival = self.survival.as_ref().expect("geology worlds have a seed");
        Ok(geology::locate_iron(
            survival.seed(),
            profile,
            feet_block(self.player),
        ))
    }

    pub fn terrain_preview(&self) -> Option<TerrainPreview<'_>> {
        Some(TerrainPreview {
            stream: self.stream.as_ref()?,
            seed: self.survival.as_ref()?.seed(),
        })
    }

    pub fn terrain_trees(&self) -> Option<(bool, u64)> {
        let rules = self.stream.as_ref()?.terrain_rules.as_ref()?;
        Some((rules.sparse, rules.revision))
    }

    fn set_sparse_trees(&mut self, sparse: bool) -> Result<&'static str, &'static str> {
        let rules = self
            .stream
            .as_mut()
            .ok_or("Terrain profiles require a streaming world")?
            .terrain_rules
            .as_mut()
            .ok_or("Legacy stream has no terrain history")?;
        if rules.sparse == sparse {
            return Ok("Terrain tree profile unchanged");
        }
        rules.revision = rules
            .revision
            .checked_add(1)
            .ok_or("Terrain profile revision exhausted")?;
        rules.sparse = sparse;
        Ok(if sparse {
            "New terrain uses sparse trees"
        } else {
            "New terrain uses regular trees"
        })
    }

    pub fn world(&self) -> &World<DenseSection> {
        &self.world
    }
    pub fn player(&self) -> Player {
        self.player
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn tick_interval(&self) -> std::time::Duration {
        self.survival
            .as_ref()
            .and_then(Survival::sleep_session)
            .map_or(crate::TICK_INTERVAL, |sleep| sleep.tick_interval(self.tick))
    }
    pub fn relay_enabled(&self) -> bool {
        self.relay_enabled
    }
    pub fn relay_count(&self, block: BlockPosition) -> Option<u64> {
        self.relays.get(&block).copied()
    }
    pub fn aim(&self) -> Option<RayHit> {
        self.player.aim(&self.world, self.survival.as_ref())
    }

    pub fn target_hanging_apple(&self) -> Option<RayHit> {
        self.player
            .hanging_apple(&self.world, self.survival.as_ref()?, self.tick)
    }

    pub fn target_wooden_cart(&self) -> Option<u64> {
        self.survival
            .as_ref()?
            .target_wooden_cart(self.player, &self.world)
    }

    pub fn target_animal_for_use(&self, slot: usize) -> Option<crate::Animal> {
        self.survival
            .as_ref()?
            .target_animal_for_use(self.player, &self.world, self.tick, slot)
    }

    pub fn target_animal(&self) -> Option<crate::Animal> {
        self.survival
            .as_ref()?
            .target_animal(self.player, &self.world, self.tick)
    }

    /// Positions a camera in a streamed fixture and loads the pages needed for a replay frame.
    pub fn review_pose(
        &mut self,
        feet: [f32; 3],
        yaw: f32,
        pitch: f32,
    ) -> Result<(), &'static str> {
        if feet.iter().any(|p| !p.is_finite() || p.abs() > 1_000_000.0)
            || !yaw.is_finite()
            || !(-1.55..=1.55).contains(&pitch)
        {
            return Err("Invalid review camera");
        }
        let stream = self
            .stream
            .as_mut()
            .ok_or("Review camera needs a streamed world")?;
        let survival = self
            .survival
            .as_mut()
            .ok_or("Review camera needs a survival world")?;
        let player = Player {
            feet,
            yaw,
            pitch,
            vertical_speed: 0.0,
            horizontal_motion: [0.0; 2],
            ice_inertia: false,
            jump_cooldown: 0,
            crouched: false,
            swimming: false,
        };
        if !stream
            .bounds
            .contains(BlockPosition(feet.map(|coord| coord.floor() as i32)))
        {
            return Err("Review camera is outside the world");
        }
        stream.load_sections(
            &mut self.world,
            survival.seed(),
            stream_center(player),
            1,
            usize::MAX,
        );
        if player.collides(&self.world) {
            return Err("Review camera is inside terrain");
        }
        survival.reset_review_fall();
        self.player = player;
        Ok(())
    }

    pub fn ambient_temperature_at(&self, at: BlockPosition) -> Option<i16> {
        let mode = self.survival.as_ref()?;
        self.world.terrain_block(at)?;
        Some(crate::environment::air_temperature(
            mode.seed(),
            self.tick,
            at,
            crate::environment::covered(&self.world, at.0),
        ))
    }

    pub fn tagged_temperature_at(&self, at: BlockPosition) -> Option<i16> {
        let state = self.world.terrain_block(at)?;
        let ambient = || self.ambient_temperature_at(at);
        use crate::content::{
            CHARCOAL_COVER, CHARCOAL_EXPOSED, CHARCOAL_LIT, CHARCOAL_LOGS, FIRE, FIRED_ADOBE,
            FURNACE, ICE, MODULE_SMELTER, SNOW, SNOW_BLOCK, WET_ADOBE, lit_campfire,
        };
        if let Some(mode) = &self.survival {
            if matches!(
                state,
                WET_ADOBE
                    | FIRED_ADOBE
                    | CHARCOAL_LOGS
                    | CHARCOAL_LIT
                    | CHARCOAL_COVER
                    | CHARCOAL_EXPOSED
            ) && let Some(temperature) = mode.worksite_temperature(at)
            {
                return Some(temperature);
            }
            if matches!(state, FURNACE | MODULE_SMELTER)
                && let Some(furnace) = mode.furnace(at)
            {
                return if furnace.heat_left > 0 {
                    Some(760)
                } else {
                    ambient()
                };
            }
        }
        match self.world.fluid_at(at).map(crate::FluidState::kind) {
            Some(FluidKind::Water) => ambient().map(|air| air.saturating_sub(4).max(0)),
            Some(FluidKind::Lava) => Some(900),
            None if matches!(state, ICE | SNOW | SNOW_BLOCK) => ambient().map(|air| air.min(0)),
            None if state == FIRE || lit_campfire(state) => Some(450),
            None if matches!(state, crate::content::CAMPFIRE..=crate::content::CAMPFIRE_POT_LIT | crate::content::CAMPFIRE_POT_ONE..=crate::content::CAMPFIRE_POT_TWO_LIT) => {
                ambient()
            }
            _ => None,
        }
    }

    pub fn water_target(&self) -> Option<BlockPosition> {
        self.player
            .water_target(&self.world, self.survival.as_ref())
    }

    pub fn enable_fluid_profile(&mut self) {
        self.world.enable_finite_fluid_profile();
        if let Some(survival) = &mut self.survival {
            survival.enable_fluid_profile(self.tick);
        }
    }

    fn completed_task_mask(&self) -> u64 {
        self.survival
            .as_ref()
            .and_then(Survival::stone_age_progress)
            .map_or(0, StoneAgeProgress::completion_mask)
    }

    pub fn step(&mut self, motion: Motion, actions: &[Action]) -> GameStep {
        self.advance(motion, actions, false)
    }

    pub fn step_profiled(&mut self, motion: Motion, actions: &[Action]) -> GameStep {
        self.advance(motion, actions, true)
    }

    fn advance(&mut self, mut motion: Motion, actions: &[Action], profile: bool) -> GameStep {
        let mut last = profile.then(std::time::Instant::now);
        let mut phase_us = || {
            last.as_mut().map_or(0, |last| {
                let now = std::time::Instant::now();
                (now - std::mem::replace(last, now)).as_micros() as u64
            })
        };
        let mut timings = StepTimings::default();
        let completed_before = self.completed_task_mask();
        let drops_before = self
            .survival
            .as_ref()
            .map(Survival::drop_state)
            .unwrap_or_default();
        if let Some(mode) = &mut self.survival {
            mode.check_sleep(&self.world);
            mode.update_food_time(self.tick);
        }
        // Mouse actions use the aim displayed before this tick moves the player.
        let aim_player = self.player;
        let before = aim_player.feet;
        let center = self.stream.as_ref().map(|_| stream_center(self.player));
        timings.prepare_us = phase_us();
        let mut added_sections = Vec::new();
        if let (Some(stream), Some(survival), Some(center)) =
            (&mut self.stream, &self.survival, center)
        {
            added_sections = stream.load_sections(
                &mut self.world,
                survival.seed(),
                center,
                STREAM_LOAD_RADIUS,
                STREAM_LOADS_PER_TICK,
            );
        }
        timings.stream_load_us = phase_us();
        let load = self
            .survival
            .as_ref()
            .map(Survival::carry_load)
            .unwrap_or_default();
        let movement = if self
            .survival
            .as_ref()
            .is_none_or(|mode| mode.is_alive() && mode.sleep_session().is_none())
        {
            motion.sprint &= self.survival.as_ref().is_none_or(Survival::can_sprint);
            let mut scales = self
                .survival
                .as_ref()
                .map_or([1.0; 2], Survival::movement_scales);
            scales[0] *= load.speed_factor();
            if load.over_limit() {
                motion.forward = 0.0;
                motion.right = 0.0;
                motion.sprint = false;
                motion.jump = false;
                motion.sneak &= self.player.feet_fluid(&self.world).is_none();
                self.player.horizontal_motion = [0.0; 2];
            }
            if scales == [1.0; 2] {
                self.player.advance(motion, &self.world)
            } else {
                self.player.advance_with(motion, &self.world, scales)
            }
        } else {
            crate::player::Movement::default()
        };
        let mut changed_sections = BTreeSet::new();
        let mut sounds = Vec::new();
        let mut fall_damage = None;
        timings.movement_us = phase_us();
        let (mut fluids, fire) = self
            .survival
            .as_mut()
            .map_or_else(Default::default, |survival| {
                survival.exert_movement(aim_player, self.player, &movement, &self.world, load);
                fall_damage = survival.after_motion(before[1], self.player, &self.world);
                survival.tick_world_rules(
                    self.tick,
                    self.player,
                    &mut self.world,
                    &mut changed_sections,
                    &added_sections,
                    &mut sounds,
                )
            });
        timings.world_rules_us = phase_us();
        let mut outcomes = Vec::with_capacity(actions.len());
        let mut placed_blocks = Vec::new();
        let mut terrain_placed = 0;
        let mut terrain_removed = 0;
        let mut bin_lids_opened = 0;
        let mut bin_lids_closed = 0;
        for action in actions {
            let outcome = match *action {
                Action::ToggleRelay => {
                    self.relay_enabled = !self.relay_enabled;
                    Outcome::RelayEnabled(self.relay_enabled)
                }
                Action::Survival(SurvivalAction::Respawn) => self.respawn(),
                Action::Survival(SurvivalAction::Sleep(hours)) => {
                    let result = self
                        .survival
                        .as_mut()
                        .ok_or("Open a survival world")
                        .and_then(|mode| {
                            mode.start_sleep(self.tick, aim_player, &self.world, hours)
                        });
                    match result {
                        Ok(pose) => {
                            self.player = pose;
                            Outcome::SurvivalMessage("Resting in the straw bed")
                        }
                        Err(message) => Outcome::SurvivalMessage(message),
                    }
                }
                Action::Survival(SurvivalAction::Wake) => {
                    let woke = self.survival.as_mut().is_some_and(Survival::wake);
                    Outcome::SurvivalMessage(if woke { "Woke up" } else { "You are awake" })
                }
                Action::Survival(action) => match &mut self.survival {
                    Some(mode) if mode.sleep_session().is_some() => {
                        Outcome::SurvivalMessage("Wake up before using items")
                    }
                    Some(mode) => {
                        let (outcome, placed) = mode.execute(
                            action,
                            self.tick,
                            self.player,
                            aim_player,
                            &mut self.world,
                            (&mut changed_sections, &mut sounds),
                        );
                        placed_blocks.extend(placed);
                        outcome
                    }
                    None => Outcome::SurvivalMessage("Open a survival world"),
                },
                Action::Control(ControlAction::SetSparseTrees(sparse)) => {
                    Outcome::Control(self.set_sparse_trees(sparse))
                }
                Action::Control(ControlAction::SetStatusPreview(duration)) => Outcome::Control(
                    self.survival
                        .as_mut()
                        .ok_or("Open a survival world")
                        .and_then(|mode| {
                            mode.set_status_preview(self.tick.saturating_add(1), duration)
                        }),
                ),
                Action::Control(ControlAction::SetWaterFeed { position, units }) => {
                    Outcome::Control(
                        self.world
                            .set_water_feed(position, units)
                            .map(|()| "Water feed set"),
                    )
                }
                Action::Control(ControlAction::SetWaterOutlet { position, open }) => {
                    Outcome::Control(
                        self.world
                            .set_water_outlet(position, open)
                            .map(|()| "Water outlet set"),
                    )
                }
                Action::Control(ControlAction::PourFiniteLava { position, units }) => {
                    Outcome::Control(
                        self.world
                            .pour_finite_lava(position, units, &mut changed_sections)
                            .map(|()| "Lava poured"),
                    )
                }
                Action::Control(ControlAction::SetBinLids {
                    open,
                    shard,
                    shards,
                }) => {
                    let changed = self.survival.as_mut().map_or(0, |mode| {
                        mode.set_bin_lids(open, shard, shards.get(), self.tick, &self.world)
                    });
                    if open {
                        bin_lids_opened += changed;
                    } else {
                        bin_lids_closed += changed;
                    }
                    Outcome::BinLids { open, changed }
                }
                Action::Control(action) => Outcome::Control(
                    self.survival
                        .as_mut()
                        .ok_or("Open a survival world")
                        .and_then(|mode| {
                            mode.control(
                                action,
                                self.player,
                                &mut self.world,
                                &mut changed_sections,
                            )
                        }),
                ),
                Action::Mine | Action::Place(_) if self.survival.is_some() => {
                    Outcome::SurvivalMessage("Use survival actions for harvesting and placement")
                }
                Action::Mine | Action::Place(_) => {
                    self.edit(*action, aim_player, &mut changed_sections)
                }
                Action::Interact | Action::Pulse => self.use_relay(*action),
            };
            if let Action::Control(ControlAction::EditTerrain(edit)) = action
                && matches!(outcome, Outcome::Control(Ok(_)))
            {
                match edit {
                    TerrainEdit::Set(BlockEdit { state: AIR, .. }) | TerrainEdit::Harvest(_) => {
                        terrain_removed += 1
                    }
                    TerrainEdit::Set(_) => terrain_placed += 1,
                }
            }
            outcomes.push(outcome);
        }
        if self
            .survival
            .as_ref()
            .is_none_or(|mode| mode.sleep_session().is_none())
        {
            self.player.clear_overlap(&self.world);
        }
        timings.actions_us = phase_us();
        let finite = self.world.step_finite_water(
            self.tick,
            |position| self.player.overlaps(position),
            &mut changed_sections,
        );
        for kind in finite.changed.values() {
            match kind {
                FluidKind::Water => fluids.water += 1,
                FluidKind::Lava => fluids.lava += 1,
            }
        }
        fluids.rock += finite.rocks.len();
        fluids.finite = finite.profile;
        let distance = |position: BlockPosition| {
            position
                .0
                .into_iter()
                .zip(self.player.feet)
                .map(|(cell, feet)| (cell as f32 + 0.5 - feet).powi(2))
                .sum::<f32>()
        };
        if let Some(position) = finite
            .rocks
            .into_iter()
            .filter(|&at| distance(at) < 16.0 * 16.0)
            .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
        {
            sounds.push(WorldSound {
                position,
                cue: SoundCue::Fizz,
            });
        }
        if self.survival.as_ref().is_some_and(|mode| {
            mode.climate_enabled() && crate::weather::thunder_due(mode.seed(), self.tick)
        }) && self.weather().thunder
        {
            sounds.push(WorldSound {
                position: BlockPosition(self.player.feet.map(|axis| axis.floor() as i32)),
                cue: SoundCue::Thunder,
            });
        }
        timings.finite_fluids_us = phase_us();
        let water_presence_changed = finite.wetness_changed;
        if self.relay_enabled {
            for count in self.relays.values_mut() {
                *count = count.saturating_add(1);
            }
        }
        timings.relays_us = phase_us();
        let objects = self
            .survival
            .as_mut()
            .map_or_else(Default::default, |survival| {
                let terrain = self.stream.as_ref().map(|stream| TerrainPreview {
                    stream,
                    seed: survival.seed(),
                });
                survival.tick_farmland(
                    self.tick,
                    terrain,
                    &water_presence_changed,
                    &mut self.world,
                    &mut changed_sections,
                );
                let held = motion.held_slot.filter(|_| motion.use_held);
                if let Some(outcome) = survival.tick_slaughter(
                    self.tick,
                    self.player,
                    held,
                    &mut self.world,
                    &mut changed_sections,
                    &mut sounds,
                ) {
                    outcomes.push(outcome);
                }
                survival.tick_handwork(
                    self.tick.saturating_add(1),
                    self.player,
                    held,
                    &mut self.world,
                    &mut changed_sections,
                );
                let activity = survival.tick(
                    self.tick,
                    self.player,
                    &mut self.world,
                    &mut changed_sections,
                );
                survival.refresh_cellar_food(&self.world, &changed_sections);
                activity
            });
        self.player
            .apply_contact(&self.world, objects.player_contact);
        timings.objects_us = phase_us();
        if let Some(profile) = self.stream.as_ref().and_then(StreamState::geology_profile)
            && let Some(mode) = &mut self.survival
            && mode.climate_enabled()
        {
            let seed = mode.seed();
            let bounds = profile.bounds();
            let surface = |x, z| {
                bounds
                    .contains(BlockPosition([x, 0, z]))
                    .then(|| geology::surface_sample(seed, profile, x, z))
            };
            if mode.sleep_session().is_none() {
                mode.tick_wildlife(
                    self.tick,
                    self.player,
                    &self.world,
                    surface,
                    motion.held_slot,
                    &mut sounds,
                );
            }
            mode.tick_snow(
                self.tick,
                self.player,
                &mut self.world,
                &mut changed_sections,
                surface,
            );
        }
        timings.wildlife_snow_us = phase_us();
        let drops_after = self
            .survival
            .as_ref()
            .map(Survival::drop_state)
            .unwrap_or_default();
        let drops_spawned = drops_after.0.wrapping_sub(drops_before.0) as usize;
        let mut removed_sections = Vec::new();
        if let (Some(stream), Some(survival), Some(center)) =
            (&mut self.stream, &mut self.survival, center)
        {
            stream.retained.extend(
                self.world
                    .take_edits()
                    .into_iter()
                    .map(SectionPosition::coordinates),
            );
            let next_center = stream_center(self.player);
            if next_center != center {
                removed_sections = stream.evict_sections(&mut self.world, survival, next_center);
                if !removed_sections.is_empty() {
                    survival.fluid_sections_evicted();
                }
            }
        }
        if let Some(survival) = &self.survival {
            survival.observe_fluid_profile(&mut fluids);
        }
        self.tick = self.tick.saturating_add(1);
        let newly_completed = self.completed_task_mask() & !completed_before;
        timings.stream_evict_us = phase_us();
        GameStep {
            timings,
            changed_sections,
            water_presence_changed,
            added_sections,
            removed_sections,
            outcomes,
            step_up: movement.step_up,
            sprinting: movement.sprinting,
            hopper_moves: objects.hopper_moves,
            fluid_edits: fluids.total(),
            fluids,
            fire,
            terrain_placed,
            terrain_removed,
            placed_blocks,
            drops_spawned,
            drops_removed: drops_before.1 + drops_spawned - drops_after.1,
            drops_burned: objects.drops_burned,
            drops_expired: objects.drops_expired,
            hotbar_pickups: objects.hotbar_pickups,
            picked_up_item: !objects.drop_pickups.is_empty(),
            drop_pickups: objects.drop_pickups,
            completed_tasks: StoneAgeTask::ALL
                .into_iter()
                .filter(|task| newly_completed & task.bit() != 0)
                .collect(),
            damage: objects.damage.or(fall_damage),
            sounds,
            bin_lids_opened,
            bin_lids_closed,
        }
    }

    fn respawn(&mut self) -> Outcome {
        let Some(survival) = &mut self.survival else {
            return Outcome::SurvivalMessage("Open a survival world");
        };
        if survival.is_alive() {
            return Outcome::SurvivalMessage("Already alive");
        }
        let current = BlockPosition(self.player.feet.map(|coordinate| coordinate.floor() as i32));
        let Some(player) = find_respawn(&self.world, survival.spawn().unwrap_or(current), current)
        else {
            return Outcome::SurvivalMessage("No safe respawn space");
        };
        self.player = player;
        survival.respawn();
        Outcome::SurvivalMessage("Respawned")
    }

    fn edit(
        &mut self,
        action: Action,
        aim_player: Player,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Outcome {
        let Some(hit) = aim_player.aim(&self.world, None) else {
            return Outcome::NoTarget;
        };
        let edit = match action {
            Action::Mine => BlockEdit {
                position: hit.block,
                state: AIR,
            },
            Action::Place(state) => {
                let Some(position) = hit.block.checked_offset(hit.face) else {
                    return Outcome::BlockedPlacement;
                };
                if !SECTION_MATERIALS.contains(&state)
                    || self.player.overlaps(position)
                    || self.world.block(position) != Some(AIR)
                {
                    return Outcome::BlockedPlacement;
                }
                BlockEdit { position, state }
            }
            _ => unreachable!(),
        };
        if !self.world.accepts_terrain_edit(edit) {
            return Outcome::BlockedPlacement;
        }
        changed.extend(self.world.apply(&[edit]).expect("target already validated"));
        if edit.state == RELAY {
            self.relays.insert(edit.position, 0);
        } else {
            self.relays.remove(&edit.position);
        }
        Outcome::Edited
    }

    fn use_relay(&mut self, action: Action) -> Outcome {
        let Some(hit) = self.aim() else {
            return Outcome::NoTarget;
        };
        let Some(count) = self.relays.get_mut(&hit.block) else {
            return Outcome::NoTarget;
        };
        if !self.relay_enabled {
            return Outcome::RelayDisabled;
        }
        if action == Action::Pulse {
            *count = count.saturating_add(5);
        }
        Outcome::RelayCount(*count)
    }

    pub fn snapshot(&self) -> GameSnapshot {
        let sections = self
            .world
            .section_positions()
            .map(|position| {
                (
                    position,
                    self.world.section_states(position).unwrap().collect(),
                )
            })
            .collect();
        GameSnapshot {
            tick: self.tick,
            player: self.player,
            relay_enabled: self.relay_enabled,
            relays: self.relays.clone(),
            sections,
            survival: self
                .survival
                .as_ref()
                .map(Survival::snapshot_with_live_food),
            stream: self.stream.clone(),
            finite_water: self.world.finite_water().map(crate::FiniteWater::snapshot),
        }
    }

    pub fn restore(snapshot: GameSnapshot) -> Result<Self, &'static str> {
        let GameSnapshot {
            tick,
            player,
            relay_enabled,
            relays,
            sections,
            mut survival,
            mut stream,
            finite_water,
        } = snapshot;
        if finite_water.is_some() && stream.is_some() {
            return Err("finite water labs use fixed resident worlds");
        }
        if sections.is_empty()
            || player
                .feet
                .iter()
                .any(|p| !p.is_finite() || p.abs() > 1_000_000.0)
            || !player.yaw.is_finite()
            || !(-1.55..=1.55).contains(&player.pitch)
            || !(-15.0
                ..=crate::player::JUMP_DISPLACEMENT * crate::player::SATURATED_JUMP_SCALE
                    / crate::TICK_INTERVAL.as_secs_f32())
                .contains(&player.vertical_speed)
            || player
                .horizontal_motion
                .iter()
                .any(|value| !(-1.0..=1.0).contains(value))
            || player.jump_cooldown > crate::player::JUMP_COOLDOWN
            || (player.crouched && player.swimming)
        {
            return Err("invalid player or section metadata");
        }
        let mut world = if let Some(state) = &stream {
            if ![
                stream_generator_version(),
                FIRST_GEOLOGY_GENERATOR_VERSION,
                VARIED_GEOLOGY_GENERATOR_VERSION,
                FLOODPLAINS_GENERATOR_VERSION,
                VEGETATION_GENERATOR_VERSION,
                RIVERBANKS_GENERATOR_VERSION,
                RIVERBEDS_GENERATOR_VERSION,
                FORESTS_GENERATOR_VERSION,
                TEMPERATE_GENERATOR_VERSION,
                FLORA_GENERATOR_VERSION,
                WILD_CROPS_GENERATOR_VERSION,
                CLIMATE_GENERATOR_VERSION,
                GEOLOGY_GENERATOR_VERSION,
                MEADOW_CABBAGE_GENERATOR_VERSION,
                STONE_AGE_GENERATOR_VERSION,
                FARMSTEAD_GENERATOR_VERSION,
                FORESTRY_GENERATOR_VERSION,
                SALT_DEPOSITS_GENERATOR_VERSION,
                KITCHEN_HERBS_GENERATOR_VERSION,
            ]
            .contains(&state.generator_version)
            {
                return Err("unsupported streaming generator version");
            }
            let known_bounds = if let Some(profile) = state.geology_profile() {
                state.bounds == profile.bounds() && state.terrain_rules.is_some()
            } else {
                [terrain::stream_bounds(), terrain::legacy_stream_bounds()].contains(&state.bounds)
            };
            if !known_bounds
                || survival.is_none()
                || state.retained.iter().any(|coordinates| {
                    SectionPosition::new(*coordinates)
                        .is_none_or(|position| !sections.contains_key(&position))
                })
            {
                return Err("invalid streaming world metadata");
            }
            if state
                .terrain_rules
                .as_ref()
                .is_some_and(|rules| !rules.valid(state.bounds, &sections, state.is_geology()))
            {
                return Err("invalid streaming terrain history");
            }
            World::with_bounds(state.bounds, sections.keys().copied())
                .ok_or("section outside streaming world bounds")?
        } else {
            World::new(sections.keys().copied())
        };
        let mut found_relays = BTreeSet::new();
        let mut furnace_blocks = BTreeSet::new();
        let mut crop_blocks = BTreeSet::new();
        let mut farmland_blocks = BTreeSet::new();
        let mut sapling_blocks = BTreeSet::new();
        let mut bin_blocks = BTreeSet::new();
        let mut tanks = BTreeSet::new();
        let mut dams = BTreeSet::new();
        let mut kitchens = Vec::new();
        let mut oven_blocks = BTreeSet::new();
        let mut wheels = Vec::new();
        let mut bellows = BTreeSet::new();
        let mut hopper_blocks = BTreeSet::new();
        for (section, states) in sections {
            if states.len() != SECTION_BLOCKS {
                return Err("invalid section length");
            }
            if let (Some(state), Some(mode)) = (&mut stream, &survival)
                && !state.retained.contains(&section.coordinates())
            {
                let generated = state.section(mode.seed(), section);
                if !SectionIndex::all()
                    .map(|index| generated.get(index))
                    .eq(states.iter().copied())
                {
                    state.retained.insert(section.coordinates());
                }
            }
            let mut edits = Vec::new();
            for (index, state) in SectionIndex::all().zip(states) {
                if block_name(state).is_none() {
                    return Err("unknown block state");
                }
                if finite_water.is_some() && FluidKind::at(state).is_some() {
                    return Err("finite water lab contains a terrain liquid state");
                }
                let position = section
                    .origin()
                    .checked_offset(index.coordinates())
                    .unwrap();
                match state {
                    RELAY => {
                        found_relays.insert(position);
                    }
                    FURNACE | MODULE_SMELTER => {
                        furnace_blocks.insert(position);
                    }
                    state if crate::crop::is_cultivated_crop(state) => {
                        crop_blocks.insert(position);
                    }
                    state if crate::content::is_farmland(state) => {
                        farmland_blocks.insert(position);
                    }
                    state if crate::content::is_sapling(state) => {
                        sapling_blocks.insert(position);
                    }
                    STONE_BOUND_CHEST | WOODEN_BOX | GRAIN_CABINET..=GRAIN_CABINET_WEST => {
                        bin_blocks.insert(position);
                    }
                    state
                        if crate::kitchen::is_drawer(state)
                            || crate::kitchen::Fixture::decode(state)
                                .is_some_and(|(kind, _)| kind.has_storage())
                            || crate::cellar::is_shelf(state)
                            || crate::content::is_large_grain_jar(state) =>
                    {
                        bin_blocks.insert(position);
                    }
                    state if crate::kitchen::is_kitchen(state) => {
                        if let Some(kitchen) = crate::kitchen::Kitchen::from_part(position, state) {
                            kitchens.push(kitchen);
                        }
                    }
                    crate::content::WOODEN_WATER_TANK => {
                        tanks.insert(position);
                    }
                    state if crate::farmstead::dam::is_gate(state) => {
                        dams.insert(position);
                    }
                    crate::content::WOODEN_WATERWHEEL | crate::content::WOODEN_WATERWHEEL_Z => {
                        if let Some(wheel) =
                            crate::farmstead::Waterwheel::from_controller(position, state)
                        {
                            wheels.push(wheel);
                        }
                    }
                    state if crate::large_kiln::bellows_facing(state).is_some() => {
                        bellows.insert(position);
                    }
                    state if crate::oven::is_core(state) => {
                        oven_blocks.insert(position);
                    }
                    HOPPER => {
                        hopper_blocks.insert(position);
                    }
                    _ => {}
                }
                if state != AIR {
                    edits.push(BlockEdit { position, state });
                }
            }
            world.apply(&edits).expect("section origins are loaded");
        }
        if let Some(water) = finite_water {
            world.restore_finite_water(water)?;
        }
        if stream.is_some() {
            world.track_edits();
        }
        if !found_relays.into_iter().eq(relays.keys().copied()) || player.collides(&world) {
            return Err("relay or player state disagrees with world blocks");
        }
        if kitchens.iter().any(|kitchen| !kitchen.intact(&world)) {
            return Err("kitchen table is missing its matching drawer");
        }
        if let Some(mode) = &mut survival {
            mode.init_spawn(player);
            mode.configure_research(
                stream
                    .as_ref()
                    .is_some_and(|stream| stream.generator_version >= FORESTRY_GENERATOR_VERSION),
            );
            if !mode.valid_research(&world, tick) {
                return Err("invalid agricultural research state");
            }
            mode.restore_devices()?;
            mode.restore_food()?;
            mode.restore_chef(&world);
            mode.restore_farmland(&farmland_blocks)?;
            mode.restore_saplings(&sapling_blocks, tick)?;
            mode.restore_farm_wheels(wheels);
            mode.restore_bellows(bellows);
            if !mode.valid_irrigation(&world, &tanks, &dams)
                || !mode.valid_ovens(&world, &oven_blocks)
                || !mode.valid(
                    &world,
                    tick,
                    &furnace_blocks,
                    &crop_blocks,
                    &bin_blocks,
                    &hopper_blocks,
                )
            {
                return Err("invalid survival inventory or world object data");
            }
        } else if !furnace_blocks.is_empty()
            || !crop_blocks.is_empty()
            || !sapling_blocks.is_empty()
            || !bin_blocks.is_empty()
            || !tanks.is_empty()
            || !dams.is_empty()
            || !hopper_blocks.is_empty()
        {
            return Err("survival block data has no survival metadata");
        }
        Ok(Self {
            world,
            tick,
            player,
            relay_enabled,
            relays,
            survival,
            stream,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jump_and_click_in_one_tick_use_the_original_hit() {
        use crate::content::{GLASS, PLANKS};

        let mut fixture = Game::runtime_lab();
        fixture.player.feet = [6.5, 1.0, 10.5];
        fixture.player.yaw = 0.0;
        fixture.player.pitch = 0.08;
        let target = BlockPosition([6, 2, 7]);
        let placed = BlockPosition([6, 2, 8]);
        fixture
            .world
            .apply(&[BlockEdit {
                position: target,
                state: GLASS,
            }])
            .unwrap();
        assert_eq!(fixture.aim().unwrap().block, target);
        let jump = Motion {
            jump: true,
            ..Motion::default()
        };
        let mut mining = Game::restore(fixture.snapshot()).unwrap();
        mining.step(
            jump,
            &[Action::Survival(SurvivalAction::MineTarget {
                slot: 4,
                position: target,
                state: GLASS,
            })],
        );
        assert!(mining.player().feet[1] > 1.4);
        assert_eq!(mining.world().block(target), Some(AIR));
        assert_eq!(mining.survival().unwrap().drops().len(), 1);

        fixture.step(jump, &[Action::Survival(SurvivalAction::Place(4))]);
        assert!(fixture.player().feet[1] > 1.4);
        assert_eq!(fixture.world().block(target), Some(GLASS));
        assert_eq!(fixture.world().block(placed), Some(PLANKS));
    }

    #[test]
    fn geology_locates_nonresident_iron_and_loads_the_same_page_at_depth() {
        let mut game = Game::geology_world(1122);
        game.player.feet = [-730.5, 0.0, 624.5];
        let before = game.snapshot();
        let ore = game.locate_iron().unwrap().unwrap();
        assert_eq!(game.world().sample(ore), crate::BlockSample::Unresident);
        let (position, index) = ore.split();
        let preview = game.terrain_preview().unwrap().section(position).unwrap();
        assert_eq!(preview.get(index), crate::content::IRON_ORE);
        assert_eq!(game.snapshot(), before);

        game.player.feet = ore.0.map(|axis| axis as f32 + 0.5);
        let step = game.step(Motion::default(), &[]);
        assert!(step.added_sections.contains(&position));
        assert!(
            game.world()
                .section_states(position)
                .unwrap()
                .eq(SectionIndex::all().map(|index| preview.get(index)))
        );
    }

    #[test]
    fn flora_world_keeps_its_original_generator_and_weather_after_restore() {
        let profile = geology::Profile::Flora;
        let seed = 1122;
        let game = Game::new_streaming_world(
            seed,
            FLORA_GENERATOR_VERSION,
            profile.bounds(),
            geology::spawn(seed, profile),
        );
        let original_bounds = game.world().bounds();
        let restored = Game::restore(game.snapshot()).unwrap();
        assert_eq!(restored.world().bounds(), original_bounds);
        assert_eq!(restored.weather().season, None);
        assert_eq!(restored.snapshot(), game.snapshot());
    }

    #[test]
    fn climate_v12_keeps_old_wild_plants_when_more_land_is_loaded() {
        let seed = 1122;
        let profile = geology::Profile::Climate;
        let old = Game::new_streaming_world(
            seed,
            CLIMATE_GENERATOR_VERSION,
            profile.bounds(),
            geology::spawn(seed, profile),
        );
        let mut restored = Game::restore(old.snapshot()).unwrap();
        assert_eq!(restored.snapshot(), old.snapshot());
        let new = Game::geology_world(seed);
        let old_preview = restored.terrain_preview().unwrap();
        let new_preview = new.terrain_preview().unwrap();
        let mut changed = false;
        for x in (-192..=-48).step_by(16) {
            let surface = old_preview.geology_surface(x, 16).unwrap();
            let new_surface = new_preview.geology_surface(x, 16).unwrap();
            assert_eq!(
                (surface.height, surface.biome, surface.wet),
                (new_surface.height, new_surface.biome, new_surface.wet)
            );
            let page = BlockPosition([x, surface.height + 1, 16]).split().0;
            let a = old_preview.section(page).unwrap();
            let b = new_preview.section(page).unwrap();
            for (before, after) in a.states().iter().zip(b.states()) {
                if before != after {
                    changed = true;
                    assert!(crate::is_wild_crop(*before) || crate::is_wild_crop(*after));
                }
            }
        }
        assert!(changed);
        let x = -160;
        let surface = restored
            .terrain_preview()
            .unwrap()
            .geology_surface(x, 16)
            .unwrap();
        let page = BlockPosition([x, surface.height + 1, 16]).split().0;
        let expected = geology::section(seed, profile, page, false);
        assert!(restored.world().section(page).is_none());
        restored
            .review_pose(
                [x as f32 + 0.5, surface.height as f32 + 4.0, 16.5],
                0.0,
                0.0,
            )
            .unwrap();
        assert_eq!(
            restored.world().section(page).unwrap().states(),
            expected.states()
        );
    }

    #[test]
    fn review_pose_cancels_fall_from_the_previous_camera_position() {
        let mut game = Game::stone_age_world(1122);
        let ground = game.player().feet;
        let mut airborne = ground;
        airborne[1] += 14.0;
        game.review_pose(airborne, 0.0, 0.0).unwrap();
        for _ in 0..5 {
            game.step(Motion::default(), &[]);
        }
        assert!(game.player().feet[1] < airborne[1]);

        let health = game.survival().unwrap().health();
        game.review_pose(ground, 0.0, 0.0).unwrap();
        game.step(Motion::default(), &[]);
        assert_eq!(game.survival().unwrap().health(), health);
    }

    #[test]
    fn streaming_restore_rejects_unknown_generator_versions() {
        let mut snapshot = Game::streaming_world(1122).snapshot();
        snapshot.stream.as_mut().unwrap().generator_version = KITCHEN_HERBS_GENERATOR_VERSION + 1;
        assert!(matches!(
            Game::restore(snapshot),
            Err("unsupported streaming generator version")
        ));
    }

    #[test]
    fn legacy_worlds_reject_live_tree_profile_changes_without_losing_terrain() {
        let change = Action::Control(ControlAction::SetSparseTrees(true));
        let mut old = Game::streaming_world(1122).snapshot();
        old.stream.as_mut().unwrap().terrain_rules = None;
        let mut legacy = Game::restore(old).unwrap();
        let report = legacy.step(Motion::default(), &[change]);
        assert_eq!(
            report.outcomes,
            [Outcome::Control(Err(
                "Legacy stream has no terrain history"
            ))]
        );
        assert_eq!(legacy.terrain_trees(), None);
        assert!(Game::restore(legacy.snapshot()).is_ok());
        let report = Game::survival_world(1122).step(Motion::default(), &[change]);
        assert_eq!(
            report.outcomes,
            [Outcome::Control(Err(
                "Terrain profiles require a streaming world"
            ))]
        );

        let mut invalid = Game::streaming_world(1122).snapshot();
        let rules = invalid
            .stream
            .as_mut()
            .unwrap()
            .terrain_rules
            .as_mut()
            .unwrap();
        let missing = *rules.regular_pages.first().unwrap();
        rules.regular_pages.remove(&missing);
        assert!(matches!(
            Game::restore(invalid),
            Err("invalid streaming terrain history")
        ));
    }

    #[test]
    fn tree_profiles_survive_eviction_and_change_only_new_ground() {
        let seed = 1122;
        let regular = SectionPosition::new([-2, 0, 0]).unwrap();
        let sparse = SectionPosition::new([2, 0, 0]).unwrap();
        let near_edge = |game: &Game, x| {
            let mut fixture = game.snapshot();
            fixture.player.feet = [x, 14.0, 7.5];
            fixture.player.vertical_speed = 0.0;
            Game::restore(fixture).unwrap()
        };
        let settle_stream = |game: &mut Game| {
            for _ in 0..20 {
                game.step(Motion::default(), &[]);
            }
        };
        let walk = |game: &mut Game, right| {
            for _ in 0..8 {
                game.step(
                    Motion {
                        right,
                        ..Motion::default()
                    },
                    &[],
                );
            }
        };
        let mut game = Game::streaming_world(seed);
        settle_stream(&mut game);
        let original: Vec<_> = game.world().section_states(regular).unwrap().collect();
        let sparse_at_original =
            terrain::stream_section(seed, regular, true, terrain::stream_bounds());
        assert_ne!(
            original,
            SectionIndex::all()
                .map(|index| sparse_at_original.get(index))
                .collect::<Vec<_>>()
        );
        assert_eq!(game.terrain_trees(), Some((false, 1)));
        let report = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::SetSparseTrees(true))],
        );
        assert_eq!(
            report.outcomes,
            [Outcome::Control(Ok("New terrain uses sparse trees"))]
        );
        assert_eq!(game.terrain_trees(), Some((true, 2)));
        let repeat = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::SetSparseTrees(true))],
        );
        assert_eq!(
            repeat.outcomes,
            [Outcome::Control(Ok("Terrain tree profile unchanged"))]
        );
        assert_eq!(game.terrain_trees(), Some((true, 2)));
        assert!(
            game.world()
                .section_states(regular)
                .unwrap()
                .eq(original.iter().copied())
        );

        let mut game = near_edge(&game, 31.6);
        walk(&mut game, 1.0);
        assert!(game.world().section_states(regular).is_none());
        let newly_generated: Vec<_> = game.world().section_states(sparse).unwrap().collect();
        let expected_sparse = terrain::stream_section(seed, sparse, true, terrain::stream_bounds());
        let expected_regular =
            terrain::stream_section(seed, sparse, false, terrain::stream_bounds());
        assert!(
            SectionIndex::all()
                .map(|index| expected_sparse.get(index))
                .eq(newly_generated.iter().copied())
        );
        assert!(
            !SectionIndex::all()
                .map(|index| expected_regular.get(index))
                .eq(newly_generated.iter().copied())
        );

        let mut game = near_edge(&game, -0.5);
        settle_stream(&mut game);
        assert!(game.world().section_states(regular).unwrap().eq(original));
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::SetSparseTrees(false))],
        );
        assert_eq!(game.terrain_trees(), Some((false, 3)));
        let mut game = near_edge(&game, -15.6);
        walk(&mut game, -1.0);
        assert!(game.world().section_states(sparse).is_none());

        let mut game = near_edge(&game, 16.5);
        settle_stream(&mut game);
        assert_eq!(game.terrain_trees(), Some((false, 3)));
        assert!(
            game.world()
                .section_states(sparse)
                .unwrap()
                .eq(newly_generated)
        );
    }
}

#[cfg(test)]
fn generator_fingerprints() -> [u64; SALT_DEPOSITS_GENERATOR_VERSION as usize] {
    let mut output = [0; SALT_DEPOSITS_GENERATOR_VERSION as usize];
    for version in 1..=SALT_DEPOSITS_GENERATOR_VERSION {
        let mut stream = StreamState {
            generator_version: version,
            bounds: terrain::stream_bounds(),
            retained: BTreeSet::new(),
            terrain_rules: Some(TerrainRules::new()),
        };
        if let Some(profile) = stream.geology_profile() {
            stream.bounds = profile.bounds();
        }
        let rules = stream.terrain_rules.as_mut().unwrap();
        rules.record_profile([-1, 0]);
        rules.sparse = true;
        rules.record_profile([0, -1]);
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for seed in [0, 1122, 45241, u64::MAX] {
            let preview = TerrainPreview {
                stream: &stream,
                seed,
            };
            for [x, z] in [
                [-256, -256],
                [-9, 5],
                [-2, -1],
                [-1, 0],
                [0, -1],
                [0, 0],
                [1, 0],
                [17, -31],
                [45, 41],
                [127, 127],
                [255, 255],
            ] {
                let prepared = preview.column([x, z]).map(TerrainColumn::prepare);
                let surface = prepared
                    .as_ref()
                    .map(PreparedTerrainColumn::surface_mesh_sections);
                for y in -3..=11 {
                    let pos = SectionPosition::new([x, y, z]).unwrap();
                    let isolated = preview.section(pos);
                    let shared = prepared.as_ref().and_then(|column| column.section(y));
                    assert_eq!(
                        isolated.as_ref().map(DenseSection::states),
                        shared.as_ref().map(DenseSection::states),
                        "version {version}, seed {seed}, section {pos:?}"
                    );
                    if let Some(page) = isolated {
                        if surface.as_ref().is_some_and(|surface| y > *surface.end()) {
                            assert!(page.states().iter().all(|&state| state == crate::AIR));
                        }
                        for value in [x, y, z]
                            .map(|v| v as u64)
                            .into_iter()
                            .chain(page.states().iter().map(|&state| u64::from(state)))
                        {
                            hash = (hash ^ value).wrapping_mul(0x100_0000_01b3);
                        }
                    }
                }
            }
        }
        output[version as usize - 1] = hash;
    }
    output
}

#[test]
fn shared_column_generation_preserves_all_saved_generator_versions() {
    // Reference captured from ad25f78 with the same coordinates, seeds and tree rules.
    assert_eq!(
        generator_fingerprints(),
        [
            0x5769_08da_02c0_241e,
            0x8ac9_38ed_cbc8_842d,
            0x3a48_fc3e_6d9f_aff0,
            0x9f38_f65e_3dea_79d3,
            0x287b_cd20_81b1_33f9,
            0x2d89_14d2_1358_9cef,
            0x8d79_7760_cd39_78c1,
            0xd7eb_ff55_0d5e_4472,
            0x2060_5b76_4593_679f,
            0x08f7_91a9_6825_a6f0,
            0x54a3_3bed_cb38_317e,
            0x4177_35a5_df9f_7280,
            0x3e26_35ef_085a_5e2d,
            0x3e26_35ef_085a_5e2d,
            0x3c0f_5d07_5a75_e058,
            0x2237_546c_9a0b_4447,
            0x2779_52e2_6e9d_8bc8,
            0x264c_a388_fc93_6684,
        ]
    );
}
