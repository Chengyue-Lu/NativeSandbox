mod brick_piles;
mod dining;
use crate::brickwork::BrickPile;
use crate::kitchen::Benefit;
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU64,
};

use serde::{Deserialize, Serialize};

use crate::{
    AIR, ActiveStatus, Animal, AnimalKind, AnimalSound, BenchWork, BinFacing, BlockEdit,
    BlockPosition, BlockState, ControlAction, CraftingInventory, CraftingStation, DamageKind,
    DenseSection, Furnace, Hopper, InventorySlot, Outcome, OutputBin, Player, Projectile, RayHit,
    SEED_BAG_SLOTS, Season, SectionPosition, SeedLine, SleepHours, SleepSession, SlotAction,
    SmelterModule, SmeltingRules, SoundCue, StatusKind, TerrainEdit, TerrainPreview,
    TerrainSurface, WORLD_DAY_TICKS, Weather, WeatherKind, World, WorldSound,
    brickwork::{Dryer, Mold, MoldBatch},
    camp::{CampCompletion, CampRackDisplay, CampTransfer, CampVapor, Campfire, CampfireView},
    ceramics::DryingWare,
    charcoal::{BrickPit, CharcoalPit, CharcoalView, PitTransfer, pit_log},
    content::{
        ACTUATOR, ACTUATOR_ON, ANDESITE, BAG_SIZE, COAL_ORE, COBBLESTONE, DIRT, FERN, FIRE,
        FOUNDATION, FURNACE, FluidKind, GRASS, GRAVEL, HOPPER, IRON_ORE, Inventory, Item,
        LAVA_SOURCE, MODULE_SMELTER, OBSIDIAN, PLANKS, SAND, SIGNAL_SWITCH, SIGNAL_SWITCH_ON,
        SIGNAL_WIRE, SIGNAL_WIRE_MAX, SNOW, SPRING, STONE, STONE_BOUND_CHEST, STRIPPED_LOG, Stack,
        TUFF, WILD_GRASS, WOODEN_BOX, WoodSpecies, catalog_items, farmland_moisture,
        farmland_state, is_degraded_farmland, is_farmland, is_flow, is_flower, is_leaves,
        is_sapling, is_signal_wire, is_solid, plantable_soil, recipe_by_id, replaceable_vegetation,
    },
    crop::{CropKind, Harvest, is_cultivated_crop, is_ripe_crop},
    environment::{Exposure, air_temperature, covered, radiant_heat, rain_reaches},
    farmland::Farmland,
    farmstead::breeding::{
        self, DeskNotes, FieldConditions, SeedTrial, TrialHarvest, TrialPlanting,
    },
    fire::{self, FireActivity, FireTicks},
    fluid::{FluidActivity, FluidTicks},
    food_freshness::Storage as FoodStorage,
    gravity::SandTicks,
    husbandry::{
        CAPACITY as BUCKET_CAPACITY, FEED_RATIONS, FeedFamily, FeedRation, TroughContents, Troughs,
    },
    inventory_port::step_hoppers,
    kiln::{Kiln, KilnChange, KilnView},
    nutrition::{self, Nutrition},
    player::Movement,
    projectile::{self, Flight},
    rest::{Bed, Rest},
    signals::{SignalTicks, toggle_switch},
    terrain::{hash, vegetation::tree_for},
    vitals::{EXHAUSTION_POINT, FoodPoints, Points, Vitals, feed, spend_food},
    weather::precipitation_kind,
    wildlife::{FeedResult, GatePenInspection, PenStatus, Wildlife},
};

mod carrying;
mod farming_tasks;
mod field_achievements;
mod kitchen_tools;
pub use carrying::CarryLoad;
pub(crate) use carrying::backpack_guide;
pub use farming_tasks::{FarmingTask, GRAIN_RESERVE};
pub use field_achievements::FieldAchievement;

#[cfg(test)]
const GROW_TICKS: u16 = CropKind::Wheat.grow_ticks();
const SAPLING_CHECK_TICKS: u64 = 20;
const LEGACY_SAPLING_AGE_LIMIT: u64 = 600;
const DROP_LIFETIME: u16 = 6_000;
const CAMP_SECOND_TICKS: u64 = 20;
const MAX_PROJECTILES: usize = 256;

#[derive(Default)]
pub(crate) struct ObjectActivity {
    pub hopper_moves: u32,
    pub player_contact: [f32; 2],
    pub drops_burned: usize,
    pub drops_expired: usize,
    pub hotbar_pickups: [Option<HotbarPickup>; 9],
    pub drop_pickups: Vec<GroundDrop>,
    pub damage: Option<DamageKind>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HotbarPickup {
    NewStack,
    StackIncreased,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
struct WorldRules {
    #[serde(default)]
    sand: SandTicks,
    #[serde(default)]
    fluid: FluidTicks,
    #[serde(default)]
    signals: SignalTicks,
    #[serde(default, skip_serializing_if = "FireTicks::is_empty")]
    fire: FireTicks,
    #[serde(default, skip_serializing_if = "Farmland::is_empty")]
    farmland: Farmland,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SurvivalAction {
    Dining {
        at: BlockPosition,
        command: crate::kitchen::DiningAction,
    },
    Respawn,
    ToggleTaskFavorite(StoneAgeTask),
    PassHandbookTask(HandbookTask),
    ReadIntro(crate::IntroTopic),
    ConfirmFarmResearchGuide,
    Sleep(SleepHours),
    Wake,
    Inventory {
        station: CraftingStation,
        action: SlotAction,
    },
    CloseInventory,
    Chef {
        at: BlockPosition,
        action: crate::kitchen::Action,
    },
    ChefBookChoice(crate::kitchen::CookbookRequest),
    ChefPrep {
        at: BlockPosition,
        action: crate::kitchen::PrepAction,
    },
    OpenChest(BlockPosition),
    OpenSeedBag(usize),
    OpenMealBox(usize),
    OpenGrainSack(usize),
    OpenCottonBackpack(InventorySlot),
    PackWoodenCart(u64),
    LoadWoodenCart(u64),
    UseWoodenCart {
        id: u64,
        hitch: bool,
    },
    CloseChest(BlockPosition),
    Mine(usize),
    MineTarget {
        slot: usize,
        position: BlockPosition,
        state: BlockState,
    },
    Place(usize),
    Craft(usize),
    Load(usize),
    Collect,
    RecordResearch {
        main_slot: usize,
    },
    StartResearch {
        desk: BlockPosition,
        project: crate::research::Project,
    },
    Till(usize),
    Sow(usize),
    Eat(usize),
    DiscardWater(usize),
    UseOffhand(HeldUse),
    UseCarriedJar(usize),
    RetrieveCampFuel(BlockPosition),
    CampfireShortcut(usize),
    TakeKitchenTool {
        at: BlockPosition,
        item: Item,
    },
    Drop(usize),
    DropStack(usize),
    ThrowStone(usize),
    StrikeAnimal(u64),
    StrikeAnimalWith {
        id: u64,
        slot: usize,
    },
    UseAnimal {
        id: u64,
        slot: usize,
    },
    ToggleFurnaceStrategy,
    SetSmelterModule(Option<SmelterModule>),
    DeployModuleSmelter,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeldUse {
    Place,
    Interact,
    Till,
    Sow,
    Eat,
    DiscardWater,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum HeldSlot {
    Bag(usize),
    Offhand,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
struct ExposedFood {
    position: BlockPosition,
    stack: Stack,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct TimedHandwork {
    position: BlockPosition,
    input: BlockState,
    face: [i32; 3],
    tool: Stack,
    slot: HeldSlot,
    started: u64,
    duration: u16,
}

enum AnimalUse {
    ReleaseLead,
    CatchFish,
    AttachLead,
    Slaughter,
    Milk,
    Shear,
    Feed,
    Breed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct TimedSlaughter {
    animal: u64,
    tool: Stack,
    slot: usize,
    started: u64,
}

impl TimedHandwork {
    fn recipe(input: BlockState, held: Item) -> Option<(BlockState, u16, &'static str)> {
        match input {
            crate::content::SIEVE => {
                crate::sieve::recipe(held).map(|rule| (input, rule.ticks, "筛分中"))
            }
            state if let Some(log) = crate::content::log_item(state) => {
                if log.is_peeled_log() {
                    Some((crate::content::CRAFTING_TABLE, 80, "Carving workbench"))
                } else {
                    Some((log.peeled_log()?.block()?, 40, "Peeling log"))
                }
            }
            state
                if crate::content::hanging_carcass(state).is_some()
                    && held == Item::ButcherKnife =>
            {
                Some((
                    crate::content::face_butcher_rack(
                        crate::content::BUTCHER_RACK_HOOK,
                        crate::content::butcher_rack_part(state)?.1,
                    ),
                    CUTTING_TICKS,
                    "分切胴体中",
                ))
            }
            crate::content::CUTTING_BOARD_FISH | crate::content::CUTTING_BOARD_MUTTON => Some((
                crate::content::CUTTING_BOARD,
                CUTTING_TICKS,
                "Cutting ingredient",
            )),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct GrassRegrowth {
    position: BlockPosition,
    state: BlockState,
    ready_at: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Crop {
    position: BlockPosition,
    age: u16,
    #[serde(flatten)]
    growth_fraction: CropFraction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    harvest: Option<Harvest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    starting_fertility: Option<u8>,
    #[serde(
        default,
        skip_serializing_if = "crate::crop::MoistureSamples::is_empty"
    )]
    moisture_samples: crate::crop::MoistureSamples,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ripe_soil_moisture: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    valved_this_crop: bool,
    #[serde(default)]
    line: SeedLine,
    #[serde(default)]
    planted_at: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Sapling {
    position: BlockPosition,
    #[serde(default)]
    planted_at: Option<u64>,
    #[serde(default, rename = "age", skip_serializing_if = "Option::is_none")]
    legacy_age: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_grown: Option<u64>,
    #[serde(default)]
    growth: u32,
    #[serde(default)]
    covered: bool,
}

const SUBUNITS_PER_MILLI: u32 = crate::crop::GROWTH_SCALE / 1_000;
const HAND_WATER_LEVELS: u8 = 2;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(from = "SavedCropFraction")]
struct CropFraction {
    #[serde(skip_serializing_if = "zero_growth_fraction")]
    growth_fraction: u16,
    #[serde(skip_serializing_if = "zero_growth_fraction")]
    growth_subunit: u16,
}

#[derive(Deserialize)]
struct SavedCropFraction {
    #[serde(default)]
    growth_fraction: Option<u16>,
    #[serde(default)]
    growth_subunit: u16,
    #[serde(default)]
    growth_remainder: u8,
    #[serde(default)]
    growth_half: bool,
}

impl From<SavedCropFraction> for CropFraction {
    fn from(saved: SavedCropFraction) -> Self {
        // Older saves use fifths and a half-fifth. Keep the original stored age intact.
        let fraction = saved.growth_fraction.unwrap_or_else(|| {
            (u16::from(saved.growth_remainder) * 2 + u16::from(saved.growth_half)) * 100
        });
        Self {
            growth_fraction: fraction,
            growth_subunit: saved.growth_subunit,
        }
    }
}

fn zero_growth_fraction(value: &u16) -> bool {
    *value == 0
}

impl Sapling {
    fn new(position: BlockPosition, tick: u64) -> Self {
        Self {
            position,
            planted_at: Some(tick),
            legacy_age: None,
            last_grown: Some(tick),
            growth: 0,
            covered: false,
        }
    }
}

#[derive(Clone, Copy)]
enum ScytheCut {
    Stubble(CropKind),
    Sheaves,
}

impl Crop {
    fn new(position: BlockPosition, line: SeedLine, planted_at: u64) -> Self {
        Self {
            position,
            age: 0,
            growth_fraction: CropFraction::default(),
            harvest: None,
            starting_fertility: None,
            moisture_samples: crate::crop::MoistureSamples::default(),
            ripe_soil_moisture: None,
            valved_this_crop: false,
            line,
            planted_at,
        }
    }

    fn regrow(&mut self, tick: u64) {
        *self = Self::new(self.position, self.line, tick);
    }

    fn advance_growth(&mut self, rate: u32) {
        let fraction = &mut self.growth_fraction;
        let progress = u32::from(fraction.growth_fraction) * SUBUNITS_PER_MILLI
            + u32::from(fraction.growth_subunit)
            + rate;
        let mature = self.line.crop.grow_ticks();
        self.age = (self.age + (progress / crate::crop::GROWTH_SCALE) as u16).min(mature);
        if self.age == mature {
            *fraction = CropFraction::default();
        } else {
            let remainder = progress % crate::crop::GROWTH_SCALE;
            fraction.growth_fraction = (remainder / SUBUNITS_PER_MILLI) as u16;
            fraction.growth_subunit = (remainder % SUBUNITS_PER_MILLI) as u16;
        }
    }

    fn visual_stage(&self) -> u8 {
        (u32::from(self.age) * 8 / u32::from(self.line.crop.grow_ticks())).min(7) as u8
    }

    fn state(&self) -> BlockState {
        let states = self.line.crop.blocks();
        if self.age == self.line.crop.grow_ticks() {
            states[3]
        } else if self.age >= self.line.crop.grow_ticks() / 2 {
            states[2]
        } else {
            states[1]
        }
    }

    fn ready_yield(&self, degraded: bool) -> Harvest {
        // Some pre-existing ripe plants predate the saved maturity sample.
        self.harvest.unwrap_or_else(|| {
            let [x, _, z] = self.position.0;
            let fertility =
                self.starting_fertility
                    .unwrap_or(if degraded { 0 } else { crate::soil::NATURAL });
            Harvest::for_plant(self.line, fertility, 4, 0, hash(self.planted_at, x, z))
        })
    }

    fn harvest(&self, degraded: bool) -> Vec<Stack> {
        let ripe = (self.age == self.line.crop.grow_ticks()).then(|| self.ready_yield(degraded));
        cultivated_drops(self.line, ripe)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GroundDrop {
    pub position: BlockPosition,
    pub stack: Stack,
    lockout: u8,
    #[serde(default)]
    age: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scatter: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flight: Option<Projectile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    landing_from: Option<[i64; 3]>,
    #[serde(skip)]
    slide_from: Option<[i64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    animation_seed: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wild_seed_source: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    from_cleaning_grain: bool,
}

impl GroundDrop {
    pub fn center(self) -> [f32; 3] {
        if let Some(flight) = self.flight {
            return flight.position();
        }
        let mut center = self.position.0.map(|coordinate| coordinate as f32 + 0.5);
        if let Some(scatter) = self.scatter {
            let [x, z] = scatter.to_le_bytes();
            center[0] = self.position.0[0] as f32 + (f32::from(x) + 0.5) / 256.0;
            center[2] = self.position.0[2] as f32 + (f32::from(z) + 0.5) / 256.0;
        }
        center
    }

    pub fn settled_center(self, fraction: f32) -> [f32; 3] {
        let mut center = self.center();
        if let Some([x, z]) = self.slide_from {
            for (axis, previous) in [(0, x), (2, z)] {
                let previous = (previous as f64 / 512.0) as f32;
                center[axis] = previous + (center[axis] - previous) * fraction;
            }
        }
        center
    }

    pub fn flying_center(self, fraction: f32) -> Option<[f32; 3]> {
        self.flight.map(|flight| flight.drawn_position(fraction))
    }

    pub fn landing_from(&self) -> Option<[f32; 3]> {
        self.landing_from.map(projectile::position_in_blocks)
    }

    pub fn animation_phase(self) -> f32 {
        f32::from(self.phase_seed()) * (std::f32::consts::TAU / 65_536.0)
            + f32::from(self.age) * 0.1
    }

    fn phase_seed(&self) -> u16 {
        self.animation_seed.or(self.scatter).unwrap_or_else(|| {
            let [x, _, z] = self.position.0;
            (x.wrapping_mul(79) ^ z.wrapping_mul(283)) as u16
        })
    }
}

const STARTING_RATION: Stack = Stack::new(Item::CompressedBiscuit, 3);
const LEAF_STICK_WINDOW: u8 = 3;
const GRAVEL_PEBBLE_WINDOW: u8 = 3;
const SAND_PEBBLE_WINDOW: u8 = 5;
const CUTTING_TICKS: u16 = 60;
const SLAUGHTER_TICKS: u64 = 60;
const CUTTING_RECIPES: &[(Item, [Option<Stack>; 2])] = &[
    (Item::Fish, [Some(Stack::new(Item::FishMeat, 2)), None]),
    (
        Item::BoneInMutton,
        [
            Some(Stack::new(Item::Mutton, 1)),
            Some(Stack::new(Item::BoneBlank, 1)),
        ],
    ),
];

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
struct OpeningFinds {
    stick_misses: u8,
    pebble_misses: u8,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum StoneAgeTask {
    #[default]
    Tool = 0,
    Workbench = 1,
    Water = 2,
    Meal = 3,
    SeedTrip = 4,
    Pottery = 5,
    Sowing = 6,
    Fishing = 8,
    Pen = 9,
    Charcoal = 10,
    FirstBricks = 11,
    SeedSaving = 12,
    FruitPlate = 13,
    Crossbreeding = 14,
    ScreenSand = 15,
    GatherSeed = 16,
    HarvestCrop = 17,
    ScreenGravel = 18,
    FlintIgnition = 19,
    WoodStock = 20,
    ToolCollection = 21,
    FireStarter = 22,
    Campfire = 23,
    CookingRack = 24,
    SieveReady = 25,
    KilnParts = 27,
    KilnBuilt = 28,
    WareMade = 29,
    WareDry = 30,
    KilnFired = 31,
    Knife = 32,
    ScreenClay = 33,
    TameAnimal = 34,
    ButcherLeather = 35,
    BreedAnimals = 36,
    StockTroughs = 37,
    CollectNestEgg = 38,
    T0Waterskin = 39,
    T0Manure = 40,
    FoldingShelter = 41,
    WoodCup = 42,
    StrawBed = 43,
    TreePropagation = 44,
    JarWater = 45,
    PotBoil = 46,
    PotMeal = 47,
}

impl StoneAgeTask {
    pub const T0_REQUIRED: [Self; 16] = [
        Self::Tool,
        Self::Workbench,
        Self::WoodStock,
        Self::Knife,
        Self::FireStarter,
        Self::Charcoal,
        Self::FirstBricks,
        Self::SieveReady,
        Self::ScreenSand,
        Self::KilnParts,
        Self::KilnBuilt,
        Self::WareMade,
        Self::WareDry,
        Self::KilnFired,
        Self::Pottery,
        Self::ScreenClay,
    ];
    pub const T0_GRADUATION: [Self; 2] = [Self::Pottery, Self::FirstBricks];

    pub const ALL: [Self; 41] = [
        Self::Tool,
        Self::Workbench,
        Self::Water,
        Self::Meal,
        Self::Pottery,
        Self::Sowing,
        Self::Fishing,
        Self::Pen,
        Self::Charcoal,
        Self::FirstBricks,
        Self::ScreenSand,
        Self::HarvestCrop,
        Self::ScreenGravel,
        Self::FlintIgnition,
        Self::WoodStock,
        Self::ToolCollection,
        Self::FireStarter,
        Self::Campfire,
        Self::CookingRack,
        Self::SieveReady,
        Self::KilnParts,
        Self::KilnBuilt,
        Self::WareMade,
        Self::WareDry,
        Self::KilnFired,
        Self::Knife,
        Self::ScreenClay,
        Self::TameAnimal,
        Self::ButcherLeather,
        Self::BreedAnimals,
        Self::StockTroughs,
        Self::CollectNestEgg,
        Self::T0Waterskin,
        Self::T0Manure,
        Self::FoldingShelter,
        Self::WoodCup,
        Self::StrawBed,
        Self::TreePropagation,
        Self::JarWater,
        Self::PotBoil,
        Self::PotMeal,
    ];

    pub(crate) const fn bit(self) -> u64 {
        1 << (self as u8)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandbookTask {
    Stone(StoneAgeTask),
    Farming(FarmingTask),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SeedTrip {
    pub crop: CropKind,
    pub source: BlockPosition,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct StoneAgeProgress {
    #[serde(default, skip_serializing_if = "is_zero_mask")]
    passed_stone_tasks: u64,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    passed_farming_tasks: BTreeSet<FarmingTask>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    farming_events: BTreeSet<FarmingTask>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_farm_note: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_research_desk: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_farm_study: bool,
    pub first_sown: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_pottery: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_fired_kiln: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_charcoal: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_brick_charcoal_pit: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_large_charcoal: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_large_kiln: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_large_kiln_bricks: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_paving_bricks: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_paved_road: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_coal_waymarker: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_mortared_wall: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_copper_woodwork: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_mixed_brick_mud: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_assisted_kiln_batch: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_filled_brick_mold: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_brick_dryer: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_demolded_bricks: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_refractory_bricks: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_saved_seed: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_crossbreeding: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_recorded_trial: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_fiber_paper: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_cotton_thread: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_woven_cloth: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_installed_filter: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_cane_juice: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_raw_sugar: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_peanut_oil: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_biscuit_press: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "is_zero_byte")]
    field_achievements: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_fruit_plate: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_fish: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_hot_meal: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_stove_job: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drank_from_waterskin: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drank_from_durable_waterskin: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wore_wool_coat: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_manure: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_kitchen_table: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_chef_connection: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_dried_food: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_cellar_shelf: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_cellar_food: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_packed_meal: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_grain_transfer: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_fresh_cheese: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_pen: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_tool: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workbench_site: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_boiled_water: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_seed_trip: Option<SeedTrip>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    seed_sources: Vec<SeedTrip>,
    #[serde(default, skip_serializing_if = "is_zero_mask")]
    favorites: u64,
    #[serde(default, skip_serializing_if = "is_zero_mask")]
    checkpoints: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    stone_tools: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_screened_sand: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_screened_gravel: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_harvest: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_grain_storage: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_grain_jar_storage: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_fired_grain_jar: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_baked_bread: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_baked_pastry: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_cart_placed: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_cart_hauled: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_advanced_workbench: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_powered_product: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_grain_cabinet: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_wheel_hub: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_wheel_built: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_axle_built: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_turning_wheel: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_driven_load: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_milled_flour: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_assisted_work: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_water_tank: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_gravity_fill: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_lifted_fill: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_small_kiln_bricks: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_mold_carved: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_iron_sample: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_timber_product: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_sifted_flour: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_wet_mill: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_sprinkler_delivery: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_scythe_harvest: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_wheat_sheaf: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_wheat_threshed: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_seed_winnowed: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_irrigation_zones: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_plumbed_trough: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_operating_dam: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_used_tailwater: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_warmed_crop: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_fertilizer_vat: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_fertilized_soil: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_workshop_shelter: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_rendered_animal_oil: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_lit_oil_lamp: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_flint_ignition: Option<BlockPosition>,
    #[serde(default, skip_serializing_if = "is_zero")]
    intro_read: u16,
}

fn is_zero_mask(mask: &u64) -> bool {
    *mask == 0
}

fn is_zero_byte(value: &u8) -> bool {
    *value == 0
}

fn is_zero(value: &u16) -> bool {
    *value == 0
}

impl StoneAgeProgress {
    pub const COLLECTIBLE_STONE_TOOLS: [Item; 8] = [
        Item::StoneAxe,
        Item::StonePick,
        Item::StoneShovel,
        Item::Hoe,
        Item::StoneKnife,
        Item::StoneHammer,
        Item::StoneChisel,
        Item::StoneFishingSpear,
    ];

    fn tool_bit(item: Item) -> u16 {
        Self::COLLECTIBLE_STONE_TOOLS
            .iter()
            .position(|&tool| tool == item)
            .map_or(0, |index| 1 << index)
    }

    pub fn collected_tool(&self, item: Item) -> bool {
        self.stone_tools & Self::tool_bit(item) != 0
    }

    fn record(&mut self, task: StoneAgeTask) {
        self.checkpoints |= task.bit();
    }

    fn acquire(&mut self, item: Item) {
        self.stone_tools |= Self::tool_bit(item);
        use StoneAgeTask::*;
        let task = match item {
            Item::Lumber => WoodStock,
            Item::StoneKnife => Knife,
            Item::FireDrill | Item::Igniter => FireStarter,
            Item::KilnCore => KilnParts,
            Item::WetJar | Item::WetPot => WareMade,
            Item::FoldingShelter => FoldingShelter,
            Item::Cup => WoodCup,
            Item::StrawBed => StrawBed,
            item if WoodSpecies::for_sapling(item).is_some() => TreePropagation,
            _ => return,
        };
        self.record(task);
    }

    pub fn intro_read(&self, topic: crate::IntroTopic) -> bool {
        self.intro_read & topic.bit() != 0
    }

    pub fn complete(&self) -> bool {
        StoneAgeTask::T0_GRADUATION
            .into_iter()
            .all(|task| self.achieved(task))
    }

    pub fn farming_complete(&self) -> bool {
        self.complete()
            && FarmingTask::GRADUATION
                .into_iter()
                .all(|task| self.farming_task_achieved(task))
    }

    pub fn achieved(&self, task: StoneAgeTask) -> bool {
        if self.passed_stone_tasks & task.bit() != 0 {
            return true;
        }
        use StoneAgeTask::*;
        match task {
            Tool => self.first_tool.is_some(),
            Workbench => self.workbench_site.is_some(),
            Water => self.first_boiled_water.is_some(),
            Meal => self.first_hot_meal.is_some(),
            SeedTrip => self.first_seed_trip.is_some(),
            Pottery => self.first_pottery.is_some(),
            Sowing => self.first_sown.is_some(),
            Fishing => self.first_fish.is_some(),
            Pen => self.first_pen.is_some(),
            Charcoal => self.first_charcoal.is_some(),
            FirstBricks => self.first_small_kiln_bricks.is_some(),
            SeedSaving => self.first_saved_seed.is_some(),
            FruitPlate => self.first_fruit_plate.is_some(),
            Crossbreeding => self.first_crossbreeding.is_some(),
            ScreenSand => self.first_screened_sand.is_some(),
            GatherSeed => self.foraged_seed().is_some(),
            HarvestCrop => self.first_harvest.is_some(),
            ScreenGravel => self.first_screened_gravel.is_some(),
            FlintIgnition => self.first_flint_ignition.is_some(),
            ToolCollection => Self::COLLECTIBLE_STONE_TOOLS
                .into_iter()
                .all(|item| self.collected_tool(item)),
            KilnFired => self.first_fired_kiln.is_some(),
            T0Waterskin => self.farming_task_achieved(FarmingTask::Waterbag),
            T0Manure => self.first_manure.is_some(),
            _ => self.checkpoints & task.bit() != 0,
        }
    }

    pub fn completion_mask(&self) -> u64 {
        StoneAgeTask::ALL
            .into_iter()
            .filter(|&task| self.achieved(task))
            .fold(0, |mask, task| mask | task.bit())
    }

    pub fn favorite(&self, task: StoneAgeTask) -> bool {
        self.favorites & task.bit() != 0
    }

    pub fn field_achieved(&self, achievement: FieldAchievement) -> bool {
        if achievement == FieldAchievement::PackedRation {
            self.first_biscuit_press.is_some()
        } else {
            self.field_achievements & achievement.bit() != 0
        }
    }

    fn record_field(&mut self, achievement: FieldAchievement, count: u32) {
        if count >= achievement.goal() {
            self.field_achievements |= achievement.bit();
        }
    }

    pub fn seed_source(&self, crop: CropKind) -> Option<SeedTrip> {
        self.seed_sources
            .iter()
            .copied()
            .find(|seed| seed.crop == crop)
            .or_else(|| self.first_seed_trip.filter(|seed| seed.crop == crop))
    }

    pub fn foraged_seed(&self) -> Option<SeedTrip> {
        self.first_seed_trip
            .or_else(|| self.seed_sources.first().copied())
    }

    fn empty(&self) -> bool {
        *self == Self::default()
    }
}

impl OpeningFinds {
    fn empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SeedObservation {
    pub line: SeedLine,
    pub harvests: u16,
    pub largest_yield: u16,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
struct PortableStores {
    sequence: u64,
    contents: BTreeMap<NonZeroU64, [Option<Stack>; SEED_BAG_SLOTS]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    meals: BTreeMap<NonZeroU64, [Option<Stack>; 1]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    grain: BTreeMap<NonZeroU64, [Option<Stack>; crate::grain_sack::SLOTS]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    backpacks: BTreeMap<NonZeroU64, [Option<Stack>; 9]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    boxed: BTreeMap<NonZeroU64, OutputBin>,
}

impl PortableStores {
    const EMPTY: [Option<Stack>; SEED_BAG_SLOTS] = [None; SEED_BAG_SLOTS];

    fn unopened(&self) -> bool {
        self.sequence == 0
            && self.contents.is_empty()
            && self.meals.is_empty()
            && self.grain.is_empty()
            && self.backpacks.is_empty()
            && self.boxed.is_empty()
    }

    fn slots(&self, id: NonZeroU64) -> &[Option<Stack>; SEED_BAG_SLOTS] {
        self.contents.get(&id).unwrap_or(&Self::EMPTY)
    }

    fn valid(&self, food: &crate::food_freshness::FoodBook) -> bool {
        self.boxed.iter().all(|(id, bin)| {
            id.get() <= self.sequence
                && (bin.is_ceramic_jar() || bin.is_wooden_box())
                && bin
                    .slots()
                    .iter()
                    .flatten()
                    .all(|stack| stack.valid() && food.valid(*stack))
        }) && self.backpacks.iter().all(|(id, slots)| {
            id.get() <= self.sequence
                && !self.contents.contains_key(id)
                && !self.meals.contains_key(id)
                && !self.grain.contains_key(id)
                && slots.iter().flatten().all(|stack| {
                    stack.valid()
                        && food.valid(*stack)
                        && CraftingStation::CottonBackpack(*id).accepts_storage(stack.item)
                        && stack
                            .storage_id()
                            .is_none_or(|inner| inner != *id && inner.get() <= self.sequence)
                })
        }) && self.grain.iter().all(|(id, slots)| {
            id.get() <= self.sequence
                && !self.contents.contains_key(id)
                && !self.meals.contains_key(id)
                && slots
                    .iter()
                    .flatten()
                    .next()
                    .is_some_and(|stack| crate::grain_sack::accepts_batch(slots, stack.item))
                && slots.iter().flatten().all(|stack| {
                    stack.valid() && food.valid(*stack) && crate::grain_sack::accepts(stack.item)
                })
        }) && self.meals.iter().all(|(id, slots)| {
            id.get() <= self.sequence
                && !self.contents.contains_key(id)
                && slots[0].is_some_and(|stack| {
                    crate::meal_box::accepts(stack.item)
                        && stack.count <= crate::meal_box::CAPACITY
                        && stack.valid()
                        && food.valid(stack)
                })
        }) && self.contents.iter().all(|(id, slots)| {
            id.get() <= self.sequence
                && slots
                    .iter()
                    .flatten()
                    .all(|stack| stack.item == Item::Seeds && stack.valid())
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Survival {
    seed: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    catalog_cheats_enabled: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    scythe_bundles: bool,
    inventory: Inventory,
    #[serde(default, skip_serializing_if = "CraftingInventory::is_default")]
    crafting: CraftingInventory,
    #[serde(default, skip_serializing_if = "OpeningFinds::empty")]
    opening_finds: OpeningFinds,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    placed_logs: BTreeSet<BlockPosition>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    placed_leaves: BTreeSet<BlockPosition>,
    #[serde(default, skip_serializing_if = "std::collections::VecDeque::is_empty")]
    decaying_leaves: std::collections::VecDeque<crate::forestry::LeafDecay>,
    #[serde(default, skip_serializing_if = "StoneAgeProgress::empty")]
    stone_age_progress: StoneAgeProgress,
    #[serde(skip)]
    field_watered: u32,
    #[serde(skip)]
    field_optimal: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    seed_observations: Vec<SeedObservation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    breeding_notes: Vec<DeskNotes>,
    #[serde(
        default,
        rename = "seed_bags",
        skip_serializing_if = "PortableStores::unopened"
    )]
    portable_stores: PortableStores,
    #[serde(default, skip_serializing_if = "crate::kitchen::Service::is_empty")]
    chef: crate::kitchen::Service,
    #[serde(
        default,
        skip_serializing_if = "crate::kitchen::Preparations::is_empty"
    )]
    chef_prep: crate::kitchen::Preparations,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bench_work: Vec<BenchWork>,
    #[serde(skip)]
    handwork: Option<TimedHandwork>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    grass_regrowth: Vec<GrassRegrowth>,
    #[serde(skip)]
    slaughter: Option<TimedSlaughter>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    drying_ware: Vec<DryingWare>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    drying_batches: Vec<crate::preservation::DryingBatch>,
    #[serde(
        default,
        skip_serializing_if = "crate::livestock_goods::ManureTrays::is_empty"
    )]
    manure_trays: crate::livestock_goods::ManureTrays,
    #[serde(
        default,
        skip_serializing_if = "crate::livestock_goods::TanningVats::is_empty"
    )]
    tanning_vats: crate::livestock_goods::TanningVats,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    exposed_food: Vec<ExposedFood>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    kilns: Vec<Kiln>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    ovens: Vec<crate::oven::BrickOven>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    charcoal_pits: Vec<CharcoalPit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    brick_molds: Vec<Mold>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    brick_dryers: Vec<Dryer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    campfires: Vec<Campfire>,
    #[serde(default)]
    raw_drinks: u64,
    #[serde(default, skip_serializing_if = "Rest::is_default")]
    rest: Rest,
    #[serde(default, skip_serializing_if = "Exposure::is_default")]
    exposure: Exposure,
    furnaces: Vec<Furnace>,
    crops: Vec<Crop>,
    #[serde(default)]
    wild_seed_sources: bool,
    #[serde(default)]
    climate_enabled: bool,
    #[serde(default)]
    wildlife: Wildlife,
    #[serde(default, skip_serializing_if = "Troughs::is_empty")]
    troughs: Troughs,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    seasonal_snow: BTreeSet<BlockPosition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fruit_picked: Vec<(BlockPosition, u64)>,
    #[serde(default, skip_serializing_if = "crate::research::Notebook::is_empty")]
    farm_research: crate::research::Notebook,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    saplings: Vec<Sapling>,
    drops: Vec<GroundDrop>,
    #[serde(default)]
    drop_sequence: u64,
    #[serde(default)]
    projectiles: Vec<Projectile>,
    food: FoodPoints,
    #[serde(default)]
    saturation: FoodPoints,
    #[serde(default)]
    nutrition: Nutrition,
    #[serde(default, rename = "walked", skip_serializing_if = "Option::is_none")]
    legacy_walked: Option<u8>,
    #[serde(default)]
    movement_fraction: u16,
    #[serde(default)]
    smelter_module: Option<SmelterModule>,
    #[serde(flatten)]
    rules: WorldRules,
    #[serde(
        default,
        skip_serializing_if = "crate::farmstead::irrigation::Irrigation::empty"
    )]
    irrigation: crate::farmstead::irrigation::Irrigation,
    #[serde(
        default,
        skip_serializing_if = "crate::farmstead::heat::FieldHeat::is_empty"
    )]
    field_heat: crate::farmstead::heat::FieldHeat,
    #[serde(default, skip_serializing_if = "crate::lamp::Lamps::is_empty")]
    lamps: crate::lamp::Lamps,
    #[serde(
        default,
        skip_serializing_if = "crate::farmstead::mixing::Mixing::is_empty"
    )]
    mixing: crate::farmstead::mixing::Mixing,
    #[serde(skip)]
    farm_wheels: Vec<crate::farmstead::WheelRotation>,
    #[serde(skip)]
    bellows: BTreeSet<BlockPosition>,
    #[serde(default)]
    bins: Vec<OutputBin>,
    #[serde(default, skip_serializing_if = "crate::cart::Carts::is_empty")]
    carts: crate::cart::Carts,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hoppers: Vec<Hopper>,
    #[serde(default)]
    vitals: Vitals,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    statuses: BTreeMap<StatusKind, Option<u64>>,
}

impl Survival {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            catalog_cheats_enabled: false,
            scythe_bundles: false,
            inventory: Inventory::default(),
            crafting: CraftingInventory::default(),
            opening_finds: OpeningFinds::default(),
            placed_logs: BTreeSet::new(),
            placed_leaves: BTreeSet::new(),
            decaying_leaves: Default::default(),
            stone_age_progress: StoneAgeProgress::default(),
            field_watered: 0,
            field_optimal: 0,
            seed_observations: Vec::new(),
            breeding_notes: Vec::new(),
            portable_stores: PortableStores::default(),
            chef: crate::kitchen::Service::default(),
            chef_prep: crate::kitchen::Preparations::default(),
            bench_work: Vec::new(),
            handwork: None,
            grass_regrowth: Vec::new(),
            slaughter: None,
            drying_ware: Vec::new(),
            drying_batches: Vec::new(),
            manure_trays: Default::default(),
            tanning_vats: Default::default(),
            exposed_food: Vec::new(),
            kilns: Vec::new(),
            ovens: Vec::new(),
            charcoal_pits: Vec::new(),
            brick_molds: Vec::new(),
            brick_dryers: Vec::new(),
            campfires: Vec::new(),
            raw_drinks: 0,
            rest: Rest::default(),
            exposure: Exposure::default(),
            furnaces: Vec::new(),
            crops: Vec::new(),
            wild_seed_sources: false,
            climate_enabled: false,
            wildlife: Wildlife::default(),
            troughs: Troughs::default(),
            seasonal_snow: BTreeSet::new(),
            fruit_picked: Vec::new(),
            farm_research: Default::default(),
            saplings: Vec::new(),
            drops: Vec::new(),
            drop_sequence: 0,
            projectiles: Vec::new(),
            food: FoodPoints::FULL,
            saturation: FoodPoints::whole(5),
            nutrition: Nutrition::default(),
            legacy_walked: None,
            movement_fraction: 0,
            smelter_module: None,
            rules: WorldRules::default(),
            irrigation: Default::default(),
            field_heat: Default::default(),
            lamps: Default::default(),
            mixing: Default::default(),
            farm_wheels: Vec::new(),
            bellows: BTreeSet::new(),
            bins: Vec::new(),
            carts: Default::default(),
            hoppers: Vec::new(),
            vitals: Vitals::default(),
            statuses: BTreeMap::new(),
        }
    }

    pub fn catalog_cheats_enabled(&self) -> bool {
        self.catalog_cheats_enabled
    }

    pub(crate) fn set_catalog_cheats_enabled(&mut self, enabled: bool) {
        self.catalog_cheats_enabled = enabled;
    }

    pub(crate) fn configure_research(&mut self, enabled: bool) {
        self.crafting
            .set_research_mask(enabled.then(|| self.farm_research.completed()));
    }

    pub fn research_enabled(&self) -> bool {
        self.crafting.research_mask().is_some()
    }

    pub fn has_research_kit(&self) -> bool {
        self.inventory
            .slots()
            .iter()
            .copied()
            .chain([self.crafting.offhand()])
            .flatten()
            .any(|stack| stack.item == Item::PaperAndPen)
    }

    /// Only the order attached to this table, independent of other active desks.
    pub fn research_at(
        &self,
        desk: BlockPosition,
        tick: u64,
    ) -> Option<(crate::research::Project, u64)> {
        self.farm_research.active_at(desk, tick)
    }

    pub fn research_status(
        &self,
        project: crate::research::Project,
        tick: u64,
    ) -> Option<crate::research::Status> {
        self.farm_research
            .observed(project)
            .then(|| self.farm_research.status(project, tick))
    }

    pub fn observation_preview(
        &self,
        world: &World<DenseSection>,
        player: Player,
        main_slot: usize,
    ) -> Option<crate::research::ObservationPreview> {
        if !self.research_enabled() || !self.is_alive() || main_slot >= self.inventory.slots().len()
        {
            return None;
        }
        let offhand = match self.held(HeldSlot::Bag(main_slot)).map(|stack| stack.item) {
            Some(Item::PaperAndPen) => false,
            None if self
                .held(HeldSlot::Offhand)
                .is_some_and(|stack| stack.item == Item::PaperAndPen) =>
            {
                true
            }
            _ => return None,
        };
        let observation = self.observation(world, player)?;
        Some(crate::research::ObservationPreview {
            observation,
            offhand,
            recorded: self.farm_research.has_observation(observation),
        })
    }

    pub fn observation(
        &self,
        world: &World<DenseSection>,
        player: Player,
    ) -> Option<crate::research::Observation> {
        use crate::research::Observation;
        if player
            .water_target(world, Some(self))
            .is_some_and(|at| Observation::flowing_water(world, at))
        {
            return Some(Observation::FlowingWater);
        }
        let at = player.aim(world, Some(self))?.block;
        let state = world.block(at)?;
        Observation::from_target(
            state,
            self.saplings.iter().any(|tree| tree.position == at),
            self.irrigation
                .tank(at)
                .is_some_and(|tank| tank.amount != 0),
        )
    }

    fn start_research(
        &mut self,
        desk: BlockPosition,
        project: crate::research::Project,
        player: Player,
        tick: u64,
        world: &World<DenseSection>,
    ) -> Result<&'static str, &'static str> {
        if !self.research_enabled() {
            return Err("这个世界使用早期农作台");
        }
        if !self.has_research_kit() {
            return Err("随身带一套纸笔才能研究");
        }
        if player
            .aim(world, Some(self))
            .and_then(|hit| breeding::controller_at(world, hit.block))
            != Some(desk)
        {
            return Err("对准一座完整的农作台");
        }
        self.farm_research
            .start(project, desk, tick, &mut self.inventory)
    }

    pub(crate) fn begin_stone_age(&mut self) {
        self.crafting.begin_stone_age();
        self.inventory.food.enable(self.seed);
        self.inventory.deposit(STARTING_RATION);
    }

    pub fn stone_age_progress(&self) -> Option<&StoneAgeProgress> {
        self.crafting
            .is_stone_age()
            .then_some(&self.stone_age_progress)
    }

    pub fn observed_line(&self, line: SeedLine) -> Option<SeedObservation> {
        self.seed_observations
            .iter()
            .find(|observation| observation.line == line)
            .copied()
    }

    pub fn breeding_trials(&self, controller: BlockPosition) -> Option<&[SeedTrial]> {
        self.breeding_notes
            .iter()
            .find(|desk| desk.controller == Some(controller))
            .map(|desk| desk.trials.as_slice())
    }

    fn field_conditions(
        &self,
        plant: BlockPosition,
        world: &World<DenseSection>,
    ) -> Option<FieldConditions> {
        let soil = offset(plant, -1)?;
        let state = world.block(soil)?;
        Some(FieldConditions {
            moisture: farmland_moisture(state)?,
            irrigated: self.rules.farmland.receives_sprinkler(soil),
            degraded: is_degraded_farmland(state),
            fertilizer_dose: Some(self.mixing.soil_dose(soil)),
        })
    }

    fn record_trial_planting(
        &mut self,
        line: SeedLine,
        at: BlockPosition,
        tick: u64,
        world: &World<DenseSection>,
    ) {
        let Some(conditions) = self.field_conditions(at, world) else {
            return;
        };
        let Some((desk, _)) = self
            .breeding_notes
            .iter_mut()
            .filter_map(|desk| {
                let controller = desk.controller?;
                if !desk
                    .trials
                    .iter()
                    .any(|trial| trial.offspring == line && trial.planting.is_none())
                {
                    return None;
                }
                let distance = controller
                    .0
                    .into_iter()
                    .zip(at.0)
                    .map(|(a, b)| u64::from(a.abs_diff(b)))
                    .sum::<u64>();
                Some((desk, distance))
            })
            .min_by_key(|(_, distance)| *distance)
        else {
            return;
        };
        if let Some(trial) = desk
            .trials
            .iter_mut()
            .find(|trial| trial.offspring == line && trial.planting.is_none())
        {
            trial.planting = Some(TrialPlanting {
                at,
                tick,
                conditions,
            });
        }
    }

    fn observe_crop_harvest(
        &mut self,
        line: SeedLine,
        units: u16,
        at: BlockPosition,
        planted_at: u64,
        world: &World<DenseSection>,
    ) {
        self.observe_harvest(line, units);
        let Some(conditions) = self.field_conditions(at, world) else {
            return;
        };
        for desk in &mut self.breeding_notes {
            let Some(controller) = desk.controller else {
                continue;
            };
            for trial in &mut desk.trials {
                if trial.harvest.is_none()
                    && trial.offspring == line
                    && trial
                        .planting
                        .is_some_and(|planting| planting.at == at && planting.tick == planted_at)
                {
                    trial.harvest = Some(TrialHarvest { units, conditions });
                    self.stone_age_progress
                        .first_recorded_trial
                        .get_or_insert(controller);
                }
            }
        }
    }

    fn observe_harvest(&mut self, line: SeedLine, yield_count: u16) {
        if let Some(observation) = self
            .seed_observations
            .iter_mut()
            .find(|entry| entry.line == line)
        {
            observation.harvests = observation.harvests.saturating_add(1);
            observation.largest_yield = observation.largest_yield.max(yield_count);
        } else {
            self.seed_observations.push(SeedObservation {
                line,
                harvests: 1,
                largest_yield: yield_count,
            });
        }
    }

    pub(crate) fn worksite_temperature(&self, at: BlockPosition) -> Option<i16> {
        if let Some(kiln) = self
            .kilns
            .iter()
            .find(|kiln| kiln.center == at || kiln.contains_wall(at))
        {
            return Some(kiln.worksite_temperature() as i16);
        }
        self.charcoal_index(at)
            .ok()
            .map(|index| self.charcoal_pits[index].temperature() as i16)
    }

    pub fn workbench(&self, position: BlockPosition) -> Option<&BenchWork> {
        self.bench_work
            .iter()
            .find(|work| work.position == Some(position))
    }

    pub fn craft_order(&self, station: CraftingStation) -> Option<&BenchWork> {
        self.bench_work
            .iter()
            .find(|work| work.station() == station)
    }

    pub fn handwork_progress(&self, position: BlockPosition, tick: u64) -> Option<f32> {
        let work = self.handwork.filter(|work| work.position == position)?;
        let progress = tick.saturating_sub(work.started) as f32 / f32::from(work.duration);
        Some(progress.min(1.0))
    }

    pub fn slaughter_progress(&self, animal: u64, tick: u64) -> Option<f32> {
        let work = self.slaughter.filter(|work| work.animal == animal)?;
        Some((tick.saturating_sub(work.started) as f32 / SLAUGHTER_TICKS as f32).min(1.0))
    }

    fn begin_handwork(
        &mut self,
        hit: RayHit,
        state: BlockState,
        slot: HeldSlot,
        tick: u64,
    ) -> &'static str {
        let tool = self
            .held(slot)
            .expect("validated handwork tool or material");
        let (_, duration, label) =
            TimedHandwork::recipe(state, tool.item).expect("validated handwork target");
        self.slaughter = None;
        self.handwork = Some(TimedHandwork {
            position: hit.block,
            input: state,
            face: hit.face,
            tool,
            slot,
            started: tick,
            duration,
        });
        label
    }

    pub fn active_screening(&self) -> Option<(BlockPosition, Item)> {
        let work = self
            .handwork
            .filter(|work| work.input == crate::content::SIEVE)?;
        Some((work.position, work.tool.item))
    }

    pub fn drying_ware_progress(&self, position: BlockPosition) -> Option<f32> {
        self.drying_ware
            .iter()
            .filter(|ware| ware.position == position)
            .max_by_key(|ware| ware.elapsed)
            .map(|ware| ware.progress())
    }

    pub fn kiln(&self, hit: RayHit, world: &World<DenseSection>) -> Option<KilnView> {
        self.kiln_index(hit).map(|index| {
            let kiln = &self.kilns[index];
            kiln.view(world, kiln.airflow(world, &self.irrigation))
        })
    }

    pub fn kiln_position(&self, hit: RayHit, world: &World<DenseSection>) -> Option<BlockPosition> {
        let kiln = &self.kilns[self.kiln_index(hit)?];
        kiln.intact(world).then_some(kiln.center)
    }

    pub fn kiln_at(&self, at: BlockPosition, world: &World<DenseSection>) -> Option<KilnView> {
        let index = self
            .kilns
            .binary_search_by_key(&at, |kiln| kiln.center)
            .ok()?;
        let kiln = &self.kilns[index];
        Some(kiln.view(world, kiln.airflow(world, &self.irrigation)))
    }

    pub(crate) fn kiln_formation(
        &self,
        at: BlockPosition,
        world: &World<DenseSection>,
    ) -> crate::kiln::KilnFormation {
        use crate::{HorizontalFacing, KILN_STRUCTURE, kiln::KilnFormation};
        if let Ok(index) = self.kilns.binary_search_by_key(&at, |kiln| kiln.center) {
            return self.kilns[index].formation(world);
        }
        if let Some((_, facing)) = world.block(at).and_then(crate::content::large_kiln_core) {
            return Kiln::large_formation(at, facing, crate::large_kiln::Chamber::One, world);
        }
        let count = HorizontalFacing::ALL
            .into_iter()
            .map(|facing| {
                KILN_STRUCTURE.matching_shell(at, facing, |slot| {
                    world.block(slot) == Some(KILN_STRUCTURE.shell_block)
                })
            })
            .max()
            .unwrap_or(0);
        KilnFormation::Incomplete {
            current: count + 1,
            maximum: (crate::kiln::SHELL_BLOCKS + 1) as u32,
        }
    }

    fn oven_index(&self, at: BlockPosition) -> Result<usize, usize> {
        self.ovens.binary_search_by_key(&at, |oven| oven.center)
    }

    pub fn oven_at(
        &self,
        at: BlockPosition,
        world: &World<DenseSection>,
    ) -> Option<crate::oven::OvenView> {
        let oven = self.ovens[self.oven_index(at).ok()?];
        Some(oven.view(world))
    }

    pub(crate) fn valid_ovens(
        &self,
        world: &World<DenseSection>,
        blocks: &BTreeSet<BlockPosition>,
    ) -> bool {
        self.ovens
            .iter()
            .map(|oven| oven.center)
            .eq(blocks.iter().copied())
            && self.ovens.iter().all(|oven| {
                world.block(oven.center) == Some(oven.state()) && oven.valid(&self.inventory.food)
            })
    }

    pub fn campfire(&self, at: BlockPosition) -> Option<CampfireView> {
        let camp = &self.campfires[self.campfire_index(at).ok()?];
        let mut view = camp.view();
        if camp.spoiled_dairy(&self.inventory.food) {
            view.status = "锅中牛奶或凝乳已腐败，用空手清锅";
            view.progress = None;
        }
        Some(view)
    }

    pub fn campfire_progress(&self, at: BlockPosition, tick: u64, blend: f32) -> Option<f32> {
        let camp = &self.campfires[self.campfire_index(at).ok()?];
        if camp.spoiled_dairy(&self.inventory.food) {
            return None;
        }
        let ticks_since_update = tick.saturating_sub(1) % CAMP_SECOND_TICKS;
        let second_fraction = (ticks_since_update as f32 + blend) / CAMP_SECOND_TICKS as f32;
        camp.cooking_progress(second_fraction)
    }

    pub fn charcoal_pit(
        &self,
        at: BlockPosition,
        world: &World<DenseSection>,
    ) -> Option<CharcoalView> {
        self.charcoal_index(at)
            .ok()
            .map(|index| self.charcoal_pits[index].view(world))
    }

    pub fn can_start_charcoal(&self, hit: RayHit, item: Item, world: &World<DenseSection>) -> bool {
        self.crafting.is_stone_age() && pit_log(item) && CharcoalPit::site(hit, world).is_some()
    }

    fn charcoal_index(&self, at: BlockPosition) -> Result<usize, usize> {
        self.charcoal_pits
            .binary_search_by_key(&at, |pit| pit.position)
    }

    fn use_charcoal_pit(
        &mut self,
        index: usize,
        slot: HeldSlot,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        sounds: &mut Vec<WorldSound>,
    ) -> Result<&'static str, &'static str> {
        let mut trial = self.charcoal_pits[index].clone();
        let (transfer, label) = trial.use_item(self.held(slot).map(|stack| stack.item), world)?;
        let position = trial.position;
        match transfer {
            PitTransfer::None => {}
            PitTransfer::Consume => Stack::take_from(self.held_mut(slot), 1),
            PitTransfer::WearDrill => {
                Stack::wear_entry(self.held_mut(slot));
                sounds.push(WorldSound {
                    position,
                    cue: SoundCue::Ignite,
                });
            }
            PitTransfer::Take(stack) | PitTransfer::Collect(stack) => {
                let mut inventory = self.inventory.clone();
                if inventory.deposit(stack) != 0 {
                    return Err("Inventory is full");
                }
                self.inventory = inventory;
                if matches!(transfer, PitTransfer::Collect(_)) {
                    self.charcoal_pits.remove(index);
                    self.rules.apply(
                        world,
                        changed,
                        &[BlockEdit {
                            position,
                            state: trial.idle_state(),
                        }],
                    );
                    self.stone_age_progress
                        .first_charcoal
                        .get_or_insert(position);
                    if trial.brick_site().is_some() {
                        self.stone_age_progress
                            .first_large_charcoal
                            .get_or_insert(position);
                    }
                    return Ok(label);
                }
            }
        }
        let state = trial.state();
        self.charcoal_pits[index] = trial;
        if world.block(position) != Some(state) {
            self.rules
                .apply(world, changed, &[BlockEdit { position, state }]);
        }
        Ok(label)
    }

    fn tick_charcoal(
        &mut self,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        if self.charcoal_pits.is_empty() || !tick.is_multiple_of(20) {
            return;
        }
        let overcast = Weather::at(self.seed, tick).kind == WeatherKind::Overcast;
        for pit in &mut self.charcoal_pits {
            let old_state = pit.state();
            let position = pit.position;
            if world.block(position) != Some(old_state) {
                continue;
            }
            let rain = overcast && rain_reaches(world, self.seed, tick, position);
            let ambient = air_temperature(self.seed, tick, position, covered(world, position.0));
            pit.advance(world, rain, ambient);
            if old_state != pit.state() {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position,
                        state: pit.state(),
                    }],
                );
            }
        }
    }

    fn mold_index(&self, at: BlockPosition) -> Result<usize, usize> {
        self.brick_molds
            .binary_search_by_key(&at, |mold| mold.position)
    }

    pub fn mold_batch(&self, at: BlockPosition) -> Option<MoldBatch> {
        self.mold_index(at)
            .ok()
            .map(|index| self.brick_molds[index].batch)
    }

    fn dryer_index(&self, at: BlockPosition) -> Result<usize, usize> {
        self.brick_dryers
            .binary_search_by_key(&at, |dryer| dryer.position)
    }

    pub(crate) fn dryer_at(&self, at: BlockPosition) -> Option<&Dryer> {
        self.dryer_index(at)
            .ok()
            .map(|index| &self.brick_dryers[index])
    }

    fn pack_mold(&mut self, at: BlockPosition) -> Stack {
        self.mold_index(at).ok().map_or_else(
            || Stack::new(Item::BrickMold, 1),
            |index| Stack::filled_mold(self.brick_molds.remove(index).batch),
        )
    }

    fn use_brick_mold(
        &mut self,
        slot: HeldSlot,
        at: BlockPosition,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        let old = self.mold_index(at);
        if let Some(held) = self.held(slot) {
            if held.item != Item::BrickMud {
                return Err("手持同种砖泥逐腔填模");
            }
            let kind = held.brick_kind().ok_or("砖泥缺少配比")?;
            let batch = match old {
                Ok(index) => {
                    self.brick_molds[index].batch.fill(kind)?;
                    self.brick_molds[index].batch
                }
                Err(index) => {
                    let batch = MoldBatch::new(kind);
                    self.brick_molds.insert(
                        index,
                        Mold {
                            position: at,
                            batch,
                        },
                    );
                    batch
                }
            };
            Stack::take_from(self.held_mut(slot), 1);
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: at,
                    state: batch.state(),
                }],
            );
            if batch.full() {
                self.stone_age_progress
                    .first_filled_brick_mold
                    .get_or_insert(at);
                Ok("石模已装满，可避雨晾干或烘干")
            } else {
                Ok("一腔砖泥已填")
            }
        } else {
            let index = old.map_err(|_| "手持同种砖泥逐腔填模")?;
            let product = self.brick_molds[index]
                .batch
                .product()
                .ok_or("等整副石模干透再脱模")?;
            let mut inventory = self.inventory.clone();
            if inventory.deposit(product) != 0 {
                return Err("背包没有空位");
            }
            self.inventory = inventory;
            self.brick_molds.remove(index);
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: at,
                    state: crate::content::BRICK_MOLD,
                }],
            );
            self.stone_age_progress
                .first_demolded_bricks
                .get_or_insert(at);
            Ok("已脱模，空模留在原位")
        }
    }

    fn use_brick_dryer(
        &mut self,
        index: usize,
        slot: HeldSlot,
        hit: RayHit,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        sounds: &mut Vec<WorldSound>,
    ) -> Result<&'static str, &'static str> {
        let held = self.held(slot);
        let dryer = &mut self.brick_dryers[index];
        if !dryer.mouth(hit) || !dryer.intact(world) {
            return Err("补齐烘干炉并从正面操作");
        }
        match held {
            Some(stack) if matches!(stack.item, Item::FireDrill | Item::Igniter) => {
                dryer.ignite()?;
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: hit.block,
                        state: dryer.state(true),
                    }],
                );
                Stack::wear_entry(self.held_mut(slot));
                sounds.push(WorldSound {
                    position: hit.block,
                    cue: SoundCue::Ignite,
                });
                Ok("烘干炉已点火")
            }
            Some(stack) => {
                let message = dryer.insert(stack)?;
                if stack.item == Item::BrickMold || crate::glass::dry(stack.item).is_some() {
                    self.rules.apply(
                        world,
                        changed,
                        &[BlockEdit {
                            position: hit.block,
                            state: dryer.state(true),
                        }],
                    );
                }
                Stack::take_from(self.held_mut(slot), 1);
                Ok(message)
            }
            None => {
                let product = dryer.product().ok_or("烘干并冷却后可领取")?;
                let mut inventory = self.inventory.clone();
                if inventory.deposit(product) != 0
                    || (product.item == Item::DryBrick
                        && inventory.deposit(Stack::new(Item::BrickMold, 1)) != 0)
                {
                    return Err("背包没有空位");
                }
                self.inventory = inventory;
                dryer.take_mold();
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: hit.block,
                        state: dryer.state(true),
                    }],
                );
                if product.item != Item::DryBrick {
                    return Ok("已领取干陶模");
                }
                self.stone_age_progress
                    .first_demolded_bricks
                    .get_or_insert(hit.block);
                Ok("已领取干坯与空模")
            }
        }
    }

    fn tick_brickwork(
        &mut self,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        if !tick.is_multiple_of(20) {
            return;
        }
        let rain_active = Weather::at(self.seed, tick).kind == WeatherKind::Overcast;
        for mold in &mut self.brick_molds {
            let state = mold.batch.state();
            if !mold.batch.full()
                || mold.batch.dry()
                || world.block(mold.position) != Some(state)
                || (rain_active && rain_reaches(world, self.seed, tick, mold.position))
            {
                continue;
            }
            mold.batch.dry_for(1);
            if state != mold.batch.state() {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: mold.position,
                        state: mold.batch.state(),
                    }],
                );
            }
        }
        for dryer in &mut self.brick_dryers {
            let position = dryer.position;
            let old = world.block(position);
            if old.and_then(crate::content::brick_dryer_core).is_none() {
                continue;
            }
            let ambient = air_temperature(self.seed, tick, position, covered(world, position.0));
            dryer.advance(world, ambient, &self.irrigation);
            let intact = dryer.intact(world);
            if intact {
                self.stone_age_progress
                    .first_brick_dryer
                    .get_or_insert(position);
                if dryer.dried_mold() {
                    self.stone_age_progress.record_farming(FarmingTask::Dryer);
                }
            }
            let state = dryer.state(intact);
            if Some(state) != old {
                self.rules
                    .apply(world, changed, &[BlockEdit { position, state }]);
            }
        }
    }

    fn pack_boxed(&mut self, mut bin: OutputBin) -> Stack {
        let mut item = Stack::new(
            if bin.is_ceramic_jar() {
                Item::CeramicJar
            } else {
                Item::WoodenBox
            },
            1,
        );
        if bin.slots().iter().any(Option::is_some) || bin.pickle.is_some() {
            let storage = bin.carried_food();
            for stack in bin.slots_mut().iter_mut().flatten() {
                *stack = self.inventory.food.relocate(*stack, storage);
            }
            let id = NonZeroU64::new(
                self.portable_stores
                    .sequence
                    .checked_add(1)
                    .expect("storage sequence"),
            )
            .unwrap();
            self.portable_stores.sequence = id.get();
            self.portable_stores.boxed.insert(id, bin);
            item.assign_storage_id(id);
        }
        item
    }

    pub fn jar_progress(&self, at: BlockPosition, tick: u64) -> Option<f32> {
        self.output_bin(at)?
            .pickle
            .map(|batch| batch.progress(tick))
    }

    fn campfire_index(&self, at: BlockPosition) -> Result<usize, usize> {
        self.campfires
            .binary_search_by_key(&at, |camp| camp.position)
    }

    fn use_campfire(
        &mut self,
        index: usize,
        slot: HeldSlot,
        rack_action: bool,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        sounds: &mut Vec<WorldSound>,
    ) -> Result<&'static str, &'static str> {
        let mut trial = self.campfires[index].clone();
        let previous_display = (trial.rack_display(), trial.pot_display());
        let held = self.held(slot);
        if trial.is_stove()
            && held.is_some_and(|stack| stack.item == Item::CeramicPot)
            && trial.pot_display().is_none()
            && offset(trial.position, 1).and_then(|above| world.block(above)) != Some(AIR)
        {
            return Err("Leave the space above the stove clear for the pot");
        }
        let (transfer, label) = if rack_action {
            trial.use_rack(held)?
        } else {
            trial.use_with_food(held, &self.inventory.food)?
        };
        if transfer == CampTransfer::AddFood
            || matches!(transfer, CampTransfer::Replace(_))
                && held.is_some_and(|stack| {
                    matches!(
                        stack.item,
                        Item::MilkCup | Item::SoySlurry | Item::PotatoSlurry
                    )
                })
        {
            let input = held.expect("cooking ingredient is held");
            if !self.inventory.food.fresh_enough(input) {
                return Err("腐败食材无法烹煮");
            }
            trial.tag_ingredient(
                self.inventory
                    .food
                    .relocate(input.single(), FoodStorage::Air(trial.position)),
            );
        }
        match transfer {
            CampTransfer::None => {}
            CampTransfer::Consume | CampTransfer::AddFood => {
                Stack::take_from(self.held_mut(slot), 1)
            }
            CampTransfer::Replace(stack) => self.replace_held(slot, stack)?,
            CampTransfer::Take(stack) => {
                if self.inventory.deposit(stack) != 0 {
                    return Err("Inventory is full");
                }
            }
            CampTransfer::TakePair(stacks) => {
                let mut bag = self.inventory.clone();
                if stacks.into_iter().any(|stack| bag.deposit(stack) != 0) {
                    return Err("背包需要给奶酪和滤布留位置");
                }
                self.inventory = bag;
                if self.crafting.is_stone_age()
                    && stacks.iter().any(|stack| stack.item == Item::FreshCheese)
                {
                    self.chef.progress.record_product(Item::FreshCheese);
                    self.stone_age_progress
                        .first_fresh_cheese
                        .get_or_insert(trial.position);
                }
            }
            CampTransfer::WearDrill => {
                Stack::wear_entry(self.held_mut(slot));
                sounds.push(WorldSound {
                    position: trial.position,
                    cue: SoundCue::Ignite,
                });
            }
        }
        if transfer == CampTransfer::AddFood {
            sounds.push(WorldSound {
                position: trial.position,
                cue: SoundCue::CookingFoodPlaced,
            });
        }
        let edit = BlockEdit {
            position: trial.position,
            state: trial.state(),
        };
        if world.block(edit.position) != Some(edit.state) {
            self.rules.apply(world, changed, &[edit]);
        } else if previous_display != (trial.rack_display(), trial.pot_display()) {
            changed.insert(edit.position.split().0);
        }
        self.campfires[index] = trial;
        if self.crafting.is_stone_age() {
            if matches!(transfer, CampTransfer::WearDrill) && !self.campfires[index].is_stove() {
                self.stone_age_progress.record(StoneAgeTask::Campfire);
            }
            if matches!(transfer, CampTransfer::Consume)
                && held.is_some_and(|stack| stack.item == Item::CookingRack)
            {
                self.stone_age_progress.record(StoneAgeTask::CookingRack);
            }
        }
        if self.crafting.is_stone_age()
            && let CampTransfer::Take(stack) | CampTransfer::Replace(stack) = transfer
        {
            let progress = &mut self.stone_age_progress;
            if stack.item == Item::ConcentratedFruitPaste {
                progress.record_farming(FarmingTask::Paste);
            }
            if crate::camp::is_hot_meal(stack.item) {
                progress.first_hot_meal.get_or_insert(edit.position);
                if crate::camp::pot_meal_items().any(|meal| meal == stack.item) {
                    progress.record(StoneAgeTask::PotMeal);
                }
            } else if stack.item == Item::RawSugar {
                progress.first_raw_sugar.get_or_insert(edit.position);
            } else if stack.item == Item::RenderedAnimalOil {
                progress
                    .first_rendered_animal_oil
                    .get_or_insert(edit.position);
            }
        }
        Ok(label)
    }

    fn campfire_shortcut(
        &mut self,
        slot: usize,
        aim: Player,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        sounds: &mut Vec<WorldSound>,
    ) -> Result<&'static str, &'static str> {
        if slot >= BAG_SIZE {
            return Err("Invalid inventory slot");
        }
        let hit = aim.aim(world, Some(self)).ok_or("Aim at the campfire")?;
        let index = self
            .campfire_index(hit.block)
            .map_err(|_| "Aim at the campfire")?;
        let slot = HeldSlot::Bag(slot);
        let holding_rack = self
            .held(slot)
            .is_some_and(|stack| stack.item == Item::CookingRack);
        let aiming_at_rack = self.campfires[index].has_rack()
            && hit
                .face
                .iter()
                .position(|&normal| normal != 0)
                .is_some_and(|axis| {
                    let side = usize::from(hit.face[axis] > 0);
                    let plane = hit.block.0[axis] as f32 + hit.selection[side][axis];
                    let eye = aim.eye();
                    let ray = aim.direction();
                    let distance = (plane - eye[axis]) / ray[axis];
                    let height = eye[1] + ray[1] * distance - hit.block.0[1] as f32;
                    height > crate::content::selection_bounds(crate::content::CAMPFIRE, None)[1][1]
                });
        if holding_rack || aiming_at_rack {
            self.use_campfire(index, slot, true, world, changed, sounds)
        } else {
            self.retrieve_camp_fuel(hit.block, world, changed)
        }
    }

    fn retrieve_camp_fuel(
        &mut self,
        at: BlockPosition,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        let index = self
            .campfire_index(at)
            .map_err(|_| "Wood pile is unavailable")?;
        let mut fire = self.campfires[index].clone();
        let stacks = fire.withdraw_fuel();
        if stacks.is_empty() {
            return Err("No unused campfire fuel");
        }
        let mut inventory = self.inventory.clone();
        if stacks
            .into_iter()
            .any(|stack| inventory.deposit(stack) != 0)
        {
            return Err("Inventory is full");
        }
        if fire.state() != self.campfires[index].state() {
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: at,
                    state: fire.state(),
                }],
            );
        }
        self.campfires[index] = fire;
        self.inventory = inventory;
        Ok("Campfire fuel collected")
    }

    fn transfer_waterskin_cup(&mut self, index: usize) -> Result<&'static str, &'static str> {
        let main = HeldSlot::Bag(index);
        let off = HeldSlot::Offhand;
        let (vessel_slot, cup_slot) =
            if self.held(main).is_some_and(|item| item.item.is_waterskin()) {
                (main, off)
            } else {
                (off, main)
            };
        let vessel = self
            .held(vessel_slot)
            .filter(|stack| stack.item.is_waterskin())
            .ok_or("Hold a waterskin")?;
        let cup = self
            .held(cup_slot)
            .ok_or("Hold a wooden cup in the other hand")?;
        let mut water = vessel.water_portions();
        let (replacement, message) = match cup.item {
            item if item.is_water_cup() => {
                water.fill(
                    crate::glass::water(cup.item),
                    vessel.item.water_capacity().expect("waterskin capacity"),
                    false,
                )?;
                (
                    crate::glass::empty_cup(cup.item),
                    "Water poured into waterskin",
                )
            }
            Item::Cup | Item::GlassCup => (
                crate::glass::in_cup(cup.item, water.draw()?),
                "Cup filled from waterskin",
            ),
            _ => return Err("Use a wooden cup to transfer water"),
        };
        self.replace_held(cup_slot, Stack::new(replacement, 1))?;
        *self.held_mut(vessel_slot) = Some(vessel.with_water(water));
        Ok(message)
    }

    fn tick_campfires(
        &mut self,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        if self.campfires.is_empty() || !tick.is_multiple_of(CAMP_SECOND_TICKS) {
            return;
        }
        let overcast = Weather::at(self.seed, tick).kind == WeatherKind::Overcast;
        for camp in &mut self.campfires {
            let previous = camp.state();
            if world.block(camp.position) != Some(previous) || !camp.needs_time() {
                continue;
            }
            let rain = overcast && rain_reaches(world, self.seed, tick, camp.position);
            let previous_display = (camp.rack_display(), camp.pot_display());
            if let Some(completed) = camp.tick_with_food(rain, &mut self.inventory.food) {
                camp.mark_steaming(tick);
                if completed == CampCompletion::Food
                    && let Some(i) = camp.grilled_food().or_else(|| camp.pot_meal())
                {
                    self.chef.progress.record_product(i);
                }
                if self.crafting.is_stone_age() {
                    if camp.is_stove() {
                        self.stone_age_progress
                            .first_stove_job
                            .get_or_insert(camp.position);
                    }
                    if matches!(
                        completed,
                        CampCompletion::CupWater | CampCompletion::PotWater
                    ) {
                        self.stone_age_progress
                            .first_boiled_water
                            .get_or_insert(camp.position);
                    }
                    if completed == CampCompletion::PotWater {
                        self.stone_age_progress.record(StoneAgeTask::PotBoil);
                    }
                }
            }
            if camp.state() != previous {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: camp.position,
                        state: camp.state(),
                    }],
                );
            } else if (camp.rack_display(), camp.pot_display()) != previous_display {
                changed.insert(camp.position.split().0);
            }
        }
    }

    fn kiln_index(&self, hit: RayHit) -> Option<usize> {
        self.kilns
            .binary_search_by_key(&hit.block, |kiln| kiln.center)
            .ok()
            .filter(|&index| self.kilns[index].accessed_by(hit))
    }

    fn kiln_action(
        &mut self,
        index: usize,
        slot: HeldSlot,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        sounds: &mut Vec<WorldSound>,
    ) -> Result<&'static str, &'static str> {
        let selected = self.held(slot);
        let airflow = self.kilns[index].airflow(world, &self.irrigation);
        let kiln = &mut self.kilns[index];
        if !kiln.intact(world) {
            return Err("Check the kiln walls and opening");
        }
        if kiln.output_stack().is_some() {
            return self.apply_kiln_slots(
                index,
                airflow,
                SlotAction::Quick(InventorySlot::Container(2)),
            );
        }
        let result = match selected {
            Some(stack) if matches!(stack.item, Item::FireDrill | Item::Igniter) => {
                let message = kiln.ignite(airflow)?;
                sounds.push(WorldSound {
                    position: kiln.center,
                    cue: SoundCue::Ignite,
                });
                Stack::wear_entry(self.held_mut(slot));
                Ok(message)
            }
            Some(stack) => {
                let message = kiln.insert_stack(stack, airflow)?;
                Stack::take_from(self.held_mut(slot), 1);
                Ok(message)
            }
            None if kiln.extinguish() => Ok("Kiln extinguished"),
            None => Ok(kiln.view(world, airflow).status),
        };
        Self::refresh_kiln_core(&mut self.rules, &self.kilns[index], world, changed);
        result
    }

    fn refresh_kiln_core(
        rules: &mut WorldRules,
        kiln: &Kiln,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        let state = kiln.core_state(kiln.intact(world));
        if world.block(kiln.center).is_some_and(|old| {
            old != state
                && (crate::content::kiln_core(old).is_some()
                    || crate::content::large_kiln_core(old).is_some())
        }) {
            rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: kiln.center,
                    state,
                }],
            );
        }
    }

    fn refresh_kiln_walls(
        rules: &mut WorldRules,
        kiln: &Kiln,
        before: [BlockState; crate::kiln::SHELL_BLOCKS],
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        if kiln.is_large() {
            return;
        }
        let edits: Vec<_> = kiln
            .walls()
            .into_iter()
            .zip(before.into_iter().zip(kiln.wall_states()))
            .filter(|&(position, (old, state))| old != state && world.block(position) == Some(old))
            .map(|(position, (_, state))| BlockEdit { position, state })
            .collect();
        if !edits.is_empty() {
            rules.apply(world, changed, &edits);
        }
    }

    fn record_kiln_output(&mut self, index: usize, output: Item, assisted: bool) -> &'static str {
        let kiln = &self.kilns[index];
        if !kiln.is_large() {
            match output {
                Item::CeramicJar
                | Item::CeramicPot
                | Item::DinnerPlate
                | Item::BakingTray
                | Item::Ramekin => {
                    self.stone_age_progress
                        .first_pottery
                        .get_or_insert(kiln.center);
                }
                Item::FiredBrick => {
                    self.stone_age_progress
                        .first_small_kiln_bricks
                        .get_or_insert(kiln.center);
                }
                _ => {}
            }
        }
        if assisted {
            self.stone_age_progress
                .first_assisted_kiln_batch
                .get_or_insert(kiln.center);
        }
        match output {
            Item::LargeGrainJar => {
                self.stone_age_progress
                    .first_fired_grain_jar
                    .get_or_insert(kiln.center);
                "Ceramic vessel taken"
            }
            Item::FiredBrick | Item::RefractoryBrick | Item::PavingBrick => {
                if kiln.is_large() {
                    self.stone_age_progress
                        .first_large_kiln_bricks
                        .get_or_insert(kiln.center);
                }
                if output == Item::PavingBrick {
                    self.stone_age_progress
                        .first_paving_bricks
                        .get_or_insert(kiln.center);
                }
                "Fired bricks taken"
            }
            Item::GlassBottle | Item::GlassCup => {
                self.stone_age_progress
                    .record_farming(FarmingTask::GlassCasting);
                "已取出玻璃器皿"
            }
            Item::FiredCupMold | Item::FiredBottleMold => "已取出四联陶模",
            Item::Quicklime => "已取出生石灰",
            Item::CopperToolTip => "已取出铜刀头并返还坩埚",
            _ => "Ceramic vessel taken",
        }
    }

    fn kiln_inventory(
        &mut self,
        at: BlockPosition,
        action: SlotAction,
        player: Player,
        world: &World<DenseSection>,
    ) -> Result<&'static str, &'static str> {
        let index = player
            .aim(world, Some(self))
            .and_then(|hit| self.kiln_index(hit))
            .filter(|&i| self.kilns[i].center == at && self.kilns[i].intact(world))
            .ok_or("Check the kiln walls and opening")?;
        if action == SlotAction::CancelOrder {
            return self.kilns[index].cancel_firing();
        }
        let airflow = self.kilns[index].airflow(world, &self.irrigation);
        self.apply_kiln_slots(index, airflow, action)
    }

    fn apply_kiln_slots(
        &mut self,
        index: usize,
        airflow: u8,
        action: SlotAction,
    ) -> Result<&'static str, &'static str> {
        let kiln = &self.kilns[index];
        let station = CraftingStation::Kiln(kiln.center);
        let before = kiln.slots();
        let mut slots = before;
        let mut inventory = self.inventory.clone();
        let mut crafting = self.crafting.clone();
        kiln.with_port_rules(airflow, |rules| {
            crafting.apply_with_rules(
                &mut inventory,
                Some(&mut slots),
                station,
                action,
                FoodStorage::Carried,
                rules,
            )
        })?;
        if let SlotAction::Quick(InventorySlot::Container(i)) = action
            && before.get(i).is_some_and(|entry| entry.is_some())
            && before == slots
        {
            return Err("Inventory is full");
        }
        let mut trial = kiln.clone();
        let mut output = None;
        let mut message = "";
        for (slot, (old, next)) in before.into_iter().zip(slots).enumerate() {
            if old == next {
                continue;
            }
            let shared = old.zip(next).is_some_and(|(old, next)| old.can_merge(next));
            let old_count = old.map_or(0, |s| s.count);
            let next_count = next.map_or(0, |s| s.count);
            let retained = if shared { old_count.min(next_count) } else { 0 };
            let removed = old_count - retained;
            let added = next_count - retained;
            if slot == 2
                && let Some(finished) = trial.output_stack()
            {
                if removed == finished.count
                    && trial
                        .returned_vessel()
                        .is_some_and(|vessel| !inventory.deposit_whole(vessel))
                {
                    return Err("Inventory is full");
                }
                output = Some((finished.item, trial.over_natural_capacity()));
                trial.take_output_amount(removed);
                continue;
            }
            if removed != 0 {
                trial.take_input_amount(slot, removed);
                message = match slot {
                    0 => "Unused kiln fuel taken",
                    1 => "已取回引火物",
                    _ => "已取回待烧材料",
                };
            }
            if let Some(stack) = next.filter(|_| added != 0) {
                let (moved, label) = trial.insert_amount(stack, added, airflow)?;
                if moved != added {
                    return Err("窑口没有足够空间");
                }
                message = label;
            }
        }
        self.kilns[index] = trial;
        self.inventory = inventory;
        self.crafting = crafting;
        Ok(output.map_or(message, |(item, assisted)| {
            self.record_kiln_output(index, item, assisted)
        }))
    }

    fn use_oven(
        &mut self,
        index: usize,
        slot: HeldSlot,
        hit: RayHit,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        sounds: &mut Vec<WorldSound>,
    ) -> Result<&'static str, &'static str> {
        let selected = self.held(slot);
        let oven = &mut self.ovens[index];
        if !oven.at(hit) {
            return Err("请正对砖炉开口");
        }
        if selected.is_none() {
            if let Some(output) = oven.takeable() {
                if self.inventory.deposit(output) != 0 {
                    return Err("背包已满");
                }
                oven.clear_output();
                self.chef.progress.record_product(output.item);
                if let Some(milestone) = match output.item {
                    Item::Bread => Some(&mut self.stone_age_progress.first_baked_bread),
                    Item::StrawberryPastry => Some(&mut self.stone_age_progress.first_baked_pastry),
                    _ => None,
                } {
                    milestone.get_or_insert(oven.center);
                }
                return Ok("已取出烤好的面食");
            }
            if oven.can_remove()
                && let Some(input) = oven.raw()
            {
                if self.inventory.deposit(input) != 0 {
                    return Err("背包已满");
                }
                oven.remove_raw();
                return Ok("已取出未烤成的坯");
            }
            return Ok(oven.view(world).status);
        }
        oven.check_front(hit, world)?;
        let stack = selected.expect("hand was checked");
        if matches!(stack.item, Item::FireDrill | Item::Igniter) {
            let result = oven.ignite()?;
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: oven.center,
                    state: oven.state(),
                }],
            );
            sounds.push(WorldSound {
                position: oven.center,
                cue: SoundCue::Ignite,
            });
            Stack::wear_entry(self.held_mut(slot));
            return Ok(result);
        }
        let result = oven.insert(stack, &mut self.inventory.food)?;
        Stack::take_from(self.held_mut(slot), 1);
        Ok(result)
    }

    fn tick_ovens(
        &mut self,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        if self.ovens.is_empty() || !tick.is_multiple_of(20) {
            return;
        }
        for oven in &mut self.ovens {
            if !oven.loaded(world) {
                continue;
            }
            let before = oven.state();
            let at = oven.center;
            let ambient = air_temperature(self.seed, tick, at, covered(world, at.0));
            oven.advance(world, ambient, &mut self.inventory.food);
            let state = oven.state();
            if state != before {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: at,
                        state,
                    }],
                );
            }
        }
    }

    fn tick_kilns(
        &mut self,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        if self.kilns.is_empty() || !tick.is_multiple_of(20) {
            return;
        }
        let overcast = Weather::at(self.seed, tick).kind == WeatherKind::Overcast;
        for kiln in &mut self.kilns {
            kiln.refresh_large_extent(world);
            if !kiln.loaded(world) {
                continue;
            }
            let roof = kiln
                .center
                .checked_offset([0, 1, 0])
                .expect("valid kiln roof");
            let intact = kiln.intact(world);
            let rain = overcast
                && !kiln.is_large()
                && kiln
                    .roof_cells()
                    .any(|at| rain_reaches(world, self.seed, tick, at));
            let ambient = air_temperature(self.seed, tick, roof, covered(world, roof.0));
            let before = kiln.wall_states();
            let airflow = kiln.airflow(world, &self.irrigation);
            match kiln.advance(intact, rain, ambient, airflow) {
                Some(KilnChange::FinishBricks { refractory: true }) if !kiln.is_large() => {
                    self.stone_age_progress
                        .first_refractory_bricks
                        .get_or_insert(kiln.center);
                }
                _ => {}
            }
            if intact && kiln.is_large() {
                self.stone_age_progress
                    .first_large_kiln
                    .get_or_insert(kiln.center);
            } else if intact {
                self.stone_age_progress.record(StoneAgeTask::KilnBuilt);
                if kiln.has_fired_shell() {
                    self.stone_age_progress
                        .first_fired_kiln
                        .get_or_insert(kiln.center);
                }
            }
            Self::refresh_kiln_walls(&mut self.rules, kiln, before, world, changed);
            Self::refresh_kiln_core(&mut self.rules, kiln, world, changed);
        }
    }

    pub fn manure_at(&self, at: BlockPosition) -> u16 {
        self.manure_trays.portions(at)
    }

    pub(crate) fn manure_pending_at(&self, at: BlockPosition) -> u16 {
        self.manure_trays.pending_minutes(at)
    }

    pub fn filled_manure_trays(&self) -> impl Iterator<Item = BlockPosition> + '_ {
        self.manure_trays.portions_ready()
    }

    pub fn tanning_vat_at(&self, at: BlockPosition) -> crate::livestock_goods::TanningVat {
        self.tanning_vats.at(at)
    }

    pub fn filled_tanning_vats(
        &self,
    ) -> impl Iterator<Item = (BlockPosition, crate::livestock_goods::TanningVat)> + '_ {
        self.tanning_vats.iter()
    }

    fn collect_manure(
        &mut self,
        at: BlockPosition,
        slot: HeldSlot,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        if self.held(slot).is_some() {
            return Err("空手右键收取圈肥");
        }
        let count = self.manure_at(at);
        if count == 0 {
            return Err("托盘里还没有圈肥");
        }
        let remaining = self.inventory.deposit(Stack::new(Item::Manure, count));
        if remaining == count {
            return Err("背包没有空位");
        }
        self.manure_trays.take(at, count - remaining);
        self.stone_age_progress.first_manure.get_or_insert(at);
        if remaining == 0 {
            changed.insert(at.split().0);
        }
        Ok("已收取圈肥")
    }

    fn use_tanning_vat(
        &mut self,
        at: BlockPosition,
        slot: HeldSlot,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        let vat = self.tanning_vat_at(at);
        let (next, result) = if let Some(held) = self.held(slot) {
            let next = vat.add(held.item)?;
            let message = match held.item {
                Item::WaterCup | Item::BoiledWaterCup => {
                    self.replace_held(slot, Stack::new(Item::Cup, 1))?;
                    "已倒入清水"
                }
                Item::Bark => {
                    Stack::take_from(self.held_mut(slot), 1);
                    "开始备鞣液"
                }
                _ => {
                    Stack::take_from(self.held_mut(slot), 1);
                    "开始浸鞣"
                }
            };
            (next, message)
        } else {
            let (after, hide) = vat.take().ok_or("没有可领取的湿鞣皮")?;
            if self.inventory.deposit(hide) != 0 {
                return Err("背包没有空位");
            }
            (after, "已取出湿鞣皮")
        };
        self.tanning_vats.set(at, next);
        changed.insert(at.split().0);
        Ok(result)
    }

    pub fn drying_at(&self, at: BlockPosition) -> Option<crate::preservation::DryingView> {
        let index = self.drying_index(at).ok()?;
        Some(self.drying_batches[index].view())
    }

    pub fn drying_contents(&self) -> impl Iterator<Item = (BlockPosition, Item)> + '_ {
        self.drying_batches
            .iter()
            .map(|batch| (batch.position, batch.output().item))
    }

    fn drying_index(&self, at: BlockPosition) -> Result<usize, usize> {
        self.drying_batches
            .binary_search_by_key(&at, |batch| batch.position)
    }

    fn use_drying_rack(
        &mut self,
        at: BlockPosition,
        slot: HeldSlot,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        let message = match self.drying_index(at) {
            Ok(index) if self.held(slot).is_none() => {
                let batch = self.drying_batches[index];
                let stack = batch.output();
                if self.inventory.deposit(stack) != 0 {
                    return Err("Inventory is full");
                }
                self.drying_batches.remove(index);
                if stack.item == Item::DriedVegetables && self.crafting.is_stone_age() {
                    self.stone_age_progress.first_dried_food.get_or_insert(at);
                }
                if batch.ready() {
                    self.chef.progress.record_product(stack.item);
                    "Dried goods collected"
                } else {
                    "Unfinished material recovered"
                }
            }
            Ok(_) => return Err("Use an empty hand to take the material off the rack"),
            Err(index) => {
                let input = self.held(slot).ok_or("Hold a material that can be dried")?;
                if !self.inventory.food.fresh_enough(input) {
                    return Err("腐败食材无法晾晒");
                }
                let input = self
                    .inventory
                    .food
                    .relocate(input.single(), FoodStorage::Air(at));
                let batch = crate::preservation::DryingBatch::new(at, input)
                    .ok_or("This material has no drying recipe")?;
                Stack::take_from(self.held_mut(slot), 1);
                self.drying_batches.insert(index, batch);
                "Material hung on drying rack"
            }
        };
        changed.insert(at.split().0);
        Ok(message)
    }

    fn tick_drying_racks(
        &mut self,
        tick: u64,
        world: &World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        if self.drying_batches.is_empty() || !tick.is_multiple_of(20) {
            return;
        }
        let overcast =
            self.climate_enabled && Weather::at(self.seed, tick).kind == WeatherKind::Overcast;
        for batch in &mut self.drying_batches {
            let at = batch.position;
            if batch.ready()
                || !self.inventory.food.fresh_enough(batch.output())
                || world.block(at) != Some(crate::content::DRYING_RACK)
                || (overcast && rain_reaches(world, self.seed, tick, at))
            {
                continue;
            }
            let (_, humidity) = crate::environment::air_conditions(self.seed, tick, at, false);
            if batch.advance(humidity) {
                changed.insert(at.split().0);
            }
        }
    }

    fn tick_drying_ware(
        &mut self,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        if self.drying_ware.is_empty() || !tick.is_multiple_of(20) {
            return;
        }
        let overcast = Weather::at(self.seed, tick).kind == WeatherKind::Overcast;
        let mut edits = Vec::new();
        let mut finished_bricks = BTreeMap::new();
        self.drying_ware.retain_mut(|ware| {
            let state = world.block(ware.position);
            if state.is_none() {
                return true;
            }
            let state = state.unwrap();
            if !ware.matches(state) {
                return false;
            }
            let rain = overcast && rain_reaches(world, self.seed, tick, ware.position);
            let Some(output) = ware.advance(rain) else {
                return true;
            };
            if ware.item == Item::WetBrick {
                let pile = finished_bricks
                    .entry(ware.position)
                    .or_insert_with(|| BrickPile::decode(state).unwrap());
                pile.wet -= 1;
                pile.dry += 1;
            } else {
                edits.push(BlockEdit {
                    position: ware.position,
                    state: output,
                });
            }
            false
        });
        edits.extend(
            finished_bricks
                .into_iter()
                .map(|(position, pile)| BlockEdit {
                    position,
                    state: pile.state(),
                }),
        );
        if edits.iter().any(|edit| {
            matches!(
                edit.state,
                crate::content::DRY_JAR_BLOCK | crate::content::DRY_POT_BLOCK
            )
        }) {
            self.stone_age_progress.record(StoneAgeTask::WareDry);
        }
        self.rules.apply(world, changed, &edits);
    }

    fn workbench_action(
        &mut self,
        station: CraftingStation,
        at: BlockPosition,
        action: SlotAction,
    ) -> Result<&'static str, &'static str> {
        let existing = self
            .bench_work
            .iter()
            .position(|work| work.station() == station);
        let start = matches!(
            action,
            SlotAction::Click(InventorySlot::Result, false)
                | SlotAction::Quick(InventorySlot::Result)
        );
        if let Some(index) = existing {
            if station.has_crafting_grid() {
                let products = self.bench_work[index].ready_byproducts();
                self.deliver_work_products(at, products);
            }
            let work = &mut self.bench_work[index];
            let editable = work.remaining == 0 && station.has_crafting_grid();
            if !editable
                && matches!(
                    action,
                    SlotAction::FillRecipe(_) | SlotAction::SelectTimber(_)
                )
            {
                return Err("当前工单结束后才能更改配方");
            }
            let cancel = action == SlotAction::Click(InventorySlot::Result, true);
            let message = if cancel {
                if editable {
                    return Err("当前工单已完成");
                }
                for stack in work.cancel() {
                    let left = self.inventory.deposit(stack);
                    if left != 0 {
                        self.spawn_drop(at, stack.food_suffix(stack.count - left), 20);
                    }
                }
                "Workbench order cancelled"
            } else if start {
                let taken = work.output;
                let threshed = work.threshes_wheat();
                let winnowed = work.winnows_seeds();
                let cleaned = work.cleans_grain();
                let parents = work.crossing_parents();
                let used_copper = work.used_copper_chisel();
                let farming_recipe = work.farming_recipe();
                work.take_output(
                    &mut self.crafting,
                    &mut self.inventory,
                    matches!(action, SlotAction::Quick(_)),
                )?;
                if let Some(stack) = taken {
                    self.chef.progress.record_product(stack.item);
                    self.stone_age_progress.acquire(stack.item);
                    let progress = &mut self.stone_age_progress;
                    progress.record_farming_product(stack.item);
                    if let Some(task) = farming_recipe {
                        progress.record_farming(task);
                    }
                    if stack.item == Item::AdvancedWorkbench {
                        progress.first_advanced_workbench.get_or_insert(at);
                    }
                    if used_copper && stack.item == Item::WoodenFlume {
                        progress.first_copper_woodwork.get_or_insert(at);
                    }
                    match stack.item {
                        Item::WoodenWheelHub => {
                            progress.first_wheel_hub.get_or_insert(at);
                        }
                        Item::WoodenWaterwheel => {
                            progress.first_wheel_built.get_or_insert(at);
                        }
                        Item::ShortAxle => {
                            progress.first_axle_built.get_or_insert(at);
                        }
                        Item::BrickMold => {
                            progress.first_mold_carved.get_or_insert(at);
                        }
                        Item::FiberPaper => {
                            progress.first_fiber_paper.get_or_insert(at);
                        }
                        Item::FruitPlate => {
                            progress.first_fruit_plate.get_or_insert(at);
                        }
                        Item::CottonThread => {
                            progress.first_cotton_thread.get_or_insert(at);
                        }
                        Item::CottonCloth => {
                            progress.first_woven_cloth.get_or_insert(at);
                        }
                        Item::CaneJuiceCup => {
                            progress.first_cane_juice.get_or_insert(at);
                        }
                        Item::PeanutOil => {
                            progress.first_peanut_oil.get_or_insert(at);
                        }
                        _ => {}
                    }
                    if let (Some(parents), Some(offspring)) = (parents, stack.seed_line()) {
                        self.stone_age_progress
                            .first_crossbreeding
                            .get_or_insert(at);
                        if let Some(desk) = self
                            .breeding_notes
                            .iter_mut()
                            .find(|desk| desk.controller == Some(at))
                        {
                            desk.trials.extend((0..stack.count).map(|_| SeedTrial {
                                parents,
                                offspring,
                                planting: None,
                                harvest: None,
                            }));
                        }
                    }
                    if threshed {
                        let progress = &mut self.stone_age_progress;
                        progress.first_wheat_threshed.get_or_insert(at);
                        progress.record_farming(FarmingTask::Thresh);
                        if matches!(station, CraftingStation::WaterThresher(_)) {
                            progress.record_farming(FarmingTask::AutoThresh);
                        }
                    }
                    if cleaned {
                        self.stone_age_progress.record_farming(FarmingTask::Wind);
                        self.stone_age_progress.record_farming(FarmingTask::Sort);
                    }
                    if winnowed {
                        self.stone_age_progress
                            .first_seed_winnowed
                            .get_or_insert(at);
                    }
                    if matches!(
                        station,
                        CraftingStation::WaterMill(_)
                            | CraftingStation::TimberMachine(_)
                            | CraftingStation::WaterThresher(_)
                            | CraftingStation::SeedWinnower(_)
                    ) {
                        self.stone_age_progress
                            .first_powered_product
                            .get_or_insert(at);
                    }
                    if matches!(station, CraftingStation::TimberMachine(_)) {
                        self.stone_age_progress
                            .first_timber_product
                            .get_or_insert(at);
                    }
                    if matches!(station, CraftingStation::WaterMill(_)) {
                        let progress = &mut self.stone_age_progress;
                        match stack.item {
                            Item::CoarseFlour => {
                                progress.first_milled_flour.get_or_insert(at);
                                progress.record_farming(FarmingTask::Mill);
                            }
                            Item::FineFlour => {
                                progress.first_sifted_flour.get_or_insert(at);
                            }
                            Item::SoySlurry | Item::PotatoSlurry => {
                                progress.first_wet_mill.get_or_insert(at);
                            }
                            _ => {}
                        }
                    }
                    if stack.item == Item::CrudeStoneTool {
                        self.stone_age_progress.first_tool.get_or_insert(at);
                    }
                }
                "Workbench output taken"
            } else {
                if editable {
                    return work
                        .edit_finished_grid(&mut self.crafting, &mut self.inventory, action)
                        .map(|()| "");
                }
                if matches!(
                    action,
                    SlotAction::Click(InventorySlot::Grid(_), _)
                        | SlotAction::Quick(InventorySlot::Grid(_))
                        | SlotAction::Swap(InventorySlot::Grid(_), _)
                ) {
                    work.take_grid_output(&mut self.crafting, &mut self.inventory, action)?;
                    return Ok("");
                }
                if matches!(
                    action,
                    SlotAction::Quick(InventorySlot::Bag(_))
                        | SlotAction::QuickMatching(
                            InventorySlot::Bag(_) | InventorySlot::Grid(_),
                            _
                        )
                ) || matches!(action, SlotAction::Drag { grid, .. } if grid != 0)
                {
                    return Err("Workbench input is reserved for the current order");
                }
                return self
                    .crafting
                    .apply(&mut self.inventory, None, station, action)
                    .map(|()| "");
            };
            let work = &self.bench_work[index];
            if work.remaining == 0 && work.output.is_none() {
                let work = self.bench_work.remove(index);
                for stack in work.return_to_grid(&mut self.crafting) {
                    let left = self.inventory.deposit(stack);
                    if left != 0 {
                        self.spawn_drop(at, stack.food_suffix(stack.count - left), 20);
                    }
                }
            }
            return Ok(message);
        }
        if start {
            if self
                .crafting
                .grid()
                .iter()
                .flatten()
                .any(|&stack| !self.inventory.food.fresh_enough(stack))
            {
                return Err("腐败食材无法加工");
            }
            self.bench_work.push(BenchWork::submit_at(
                station,
                &mut self.crafting,
                matches!(action, SlotAction::Quick(_)),
            )?);
            return Ok("Workbench order started");
        }
        if action == SlotAction::Click(InventorySlot::Result, true) {
            return Err("There is no order to cancel");
        }
        self.crafting
            .apply(&mut self.inventory, None, station, action)
            .map(|()| "")
    }

    fn deliver_work_products(
        &mut self,
        at: BlockPosition,
        products: impl IntoIterator<Item = Stack>,
    ) {
        for stack in products {
            let remaining = self.inventory.deposit(stack);
            if remaining != 0 {
                self.spawn_drop(at, stack.food_suffix(stack.count - remaining), 20);
            }
        }
    }

    pub(crate) fn new_player(seed: u64) -> Self {
        let mut survival = Self::new(seed);
        *survival.inventory.slot_mut(BAG_SIZE - 1).unwrap() =
            Some(Stack::new(Item::EmergencyRation, 1));
        survival
    }

    pub(crate) fn runtime_lab(stations: [BlockPosition; 2]) -> Self {
        let mut survival = Self::new(1122);
        for position in stations {
            let mut furnace = Furnace::new(position, false);
            furnace.input = Some(Stack::new(Item::IronOre, 12));
            furnace.fuel = Some(Stack::new(Item::Coal, 2));
            survival.insert_furnace(furnace);
        }
        survival.inventory.deposit(Stack::new(Item::IronOre, 16));
        survival.inventory.deposit(Stack::new(Item::Coal, 2));
        survival.inventory.deposit(Stack::new(Item::StonePick, 1));
        survival.inventory.deposit(Stack::new(Item::Stone, 8));
        survival.inventory.deposit(Stack::new(Item::Lumber, 2));
        survival.inventory.deposit(Stack::new(Item::LavaBucket, 1));
        survival.inventory.deposit(Stack::new(Item::Igniter, 1));
        survival
    }

    pub fn trough_view(&self, at: BlockPosition) -> Option<TroughContents> {
        self.troughs.at(at)
    }

    pub fn troughs(&self) -> impl Iterator<Item = (BlockPosition, TroughContents)> + '_ {
        self.troughs.iter()
    }

    pub(crate) fn gate_pen_at(
        &self,
        world: &World<DenseSection>,
        at: BlockPosition,
        now: u64,
    ) -> GatePenInspection {
        self.wildlife.gate_pen_at(world, at, now, &self.troughs)
    }

    pub(crate) fn husbandry_at(
        &self,
        world: &World<DenseSection>,
        at: BlockPosition,
        now: u64,
    ) -> Option<PenStatus> {
        self.wildlife.husbandry_at(world, at, now, &self.troughs)
    }

    pub(crate) fn animal_pairing_left(&self, id: u64) -> Option<u64> {
        self.wildlife.animal_pairing_left(id)
    }

    pub fn inventory(&self) -> &Inventory {
        &self.inventory
    }

    fn open_portable(
        &mut self,
        slot: InventorySlot,
        item: Item,
    ) -> Result<NonZeroU64, &'static str> {
        let stack = match slot {
            InventorySlot::Bag(i) => self.inventory.slot_mut(i).and_then(Option::as_mut),
            InventorySlot::Backpack => self.crafting.backpack_mut(),
            _ => None,
        }
        .filter(|stack| stack.item == item)
        .ok_or("手持容器已离开该物品格")?;
        if let Some(id) = stack.storage_id() {
            return (id.get() <= self.portable_stores.sequence)
                .then_some(id)
                .ok_or("随身容器不可用");
        }
        let id = self
            .portable_stores
            .sequence
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or("随身容器编号已满")?;
        self.portable_stores.sequence = id.get();
        stack.assign_storage_id(id);
        Ok(id)
    }

    fn owns_portable(&self, id: NonZeroU64, item: Item) -> bool {
        id.get() <= self.portable_stores.sequence
            && self
                .inventory
                .slots()
                .iter()
                .copied()
                .chain([
                    self.crafting.cursor(),
                    self.crafting.offhand(),
                    self.crafting.backpack(),
                ])
                .flatten()
                .any(|stack| stack.item == item && stack.storage_id() == Some(id))
    }

    pub fn seed_bag_slots(&self, id: NonZeroU64) -> Option<&[Option<Stack>; SEED_BAG_SLOTS]> {
        self.owns_portable(id, Item::SeedBag)
            .then(|| self.portable_stores.slots(id))
    }

    pub fn meal_box_slots(&self, id: NonZeroU64) -> Option<&[Option<Stack>; 1]> {
        self.owns_portable(id, Item::MealBox)
            .then(|| self.portable_stores.meals.get(&id).unwrap_or(&[None]))
    }

    pub fn grain_sack_slots(
        &self,
        id: NonZeroU64,
    ) -> Option<&[Option<Stack>; crate::grain_sack::SLOTS]> {
        self.owns_portable(id, Item::GrainSack).then(|| {
            self.portable_stores
                .grain
                .get(&id)
                .unwrap_or(&[None; crate::grain_sack::SLOTS])
        })
    }

    fn grain_sack_action(
        &mut self,
        id: NonZeroU64,
        action: SlotAction,
    ) -> Result<&'static str, &'static str> {
        let mut slots = *self.grain_sack_slots(id).ok_or("粮袋已离开背包")?;
        let quantity = |contents: &[Option<Stack>]| {
            contents
                .iter()
                .flatten()
                .map(|stack| stack.count)
                .sum::<u16>()
        };
        let before = quantity(&slots);
        let mut inventory = self.inventory.clone();
        let mut crafting = self.crafting.clone();
        crafting.apply_at(
            &mut inventory,
            Some(&mut slots),
            CraftingStation::GrainSack(id),
            action,
            FoodStorage::Packed,
        )?;
        if let Some(stack) = slots.iter().flatten().next() {
            if !crate::grain_sack::accepts_batch(&slots, stack.item) {
                return Err("一只粮袋只能装同种干料");
            }
            self.portable_stores.grain.insert(id, slots);
        } else {
            self.portable_stores.grain.remove(&id);
        }
        self.stone_age_progress.first_grain_transfer |= quantity(&slots) < before;
        self.inventory = inventory;
        self.crafting = crafting;
        Ok("")
    }

    fn meal_box_action(
        &mut self,
        id: NonZeroU64,
        action: SlotAction,
    ) -> Result<&'static str, &'static str> {
        let mut slots = *self.meal_box_slots(id).ok_or("餐盒已离开背包")?;
        self.crafting.apply_at(
            &mut self.inventory,
            Some(&mut slots),
            CraftingStation::MealBox(id),
            action,
            FoodStorage::Preserved,
        )?;
        if slots[0].is_some() {
            self.portable_stores.meals.insert(id, slots);
            self.stone_age_progress.first_packed_meal = true;
        } else {
            self.portable_stores.meals.remove(&id);
        }
        Ok("")
    }

    fn seed_bag_action(
        &mut self,
        id: NonZeroU64,
        action: SlotAction,
    ) -> Result<&'static str, &'static str> {
        let mut slots = *self.seed_bag_slots(id).ok_or("种子袋已离开背包")?;
        self.crafting.apply(
            &mut self.inventory,
            Some(&mut slots),
            CraftingStation::SeedBag(id),
            action,
        )?;
        if slots.iter().any(Option::is_some) {
            self.portable_stores.contents.insert(id, slots);
        } else {
            self.portable_stores.contents.remove(&id);
        }
        Ok("")
    }

    fn storage_slots(&self, station: CraftingStation) -> Option<&[Option<Stack>]> {
        if let CraftingStation::SeedBag(id) = station {
            return self.seed_bag_slots(id).map(|slots| slots.as_slice());
        }
        if let CraftingStation::MealBox(id) = station {
            return self.meal_box_slots(id).map(|slots| slots.as_slice());
        }
        if let CraftingStation::CottonBackpack(id) = station {
            return self.backpack_slots(id).map(|slots| slots.as_slice());
        }
        if let CraftingStation::GrainSack(id) = station {
            return self.grain_sack_slots(id).map(|slots| slots.as_slice());
        }
        if let CraftingStation::WoodenCart(id) = station {
            return self.carts.slots(id);
        }
        station
            .storage_position()
            .and_then(|at| self.output_bin(at))
            .map(|bin| bin.slots())
    }

    pub fn pack_stack_at(&self, station: CraftingStation, slot: InventorySlot) -> Option<Stack> {
        if let InventorySlot::Grid(index) = slot
            && let Some(order) = self.craft_order(station)
        {
            return (order.remaining == 0
                && station.has_crafting_grid()
                && station.has_grid_slot(index))
            .then(|| order.grid_stack(index))
            .flatten();
        }
        let thermal_slots = match station {
            CraftingStation::Furnace(at) => self.furnace(at).map(|f| {
                let [a, b, c] = f.slots();
                [a, b, c, None]
            }),
            CraftingStation::Kiln(at) => self.kiln_at_position(at).map(Kiln::slots),
            _ => None,
        };
        let container = thermal_slots
            .as_ref()
            .map(|slots| slots.as_slice())
            .or_else(|| self.storage_slots(station));
        self.crafting
            .stack_at(&self.inventory, container, station, slot)
    }

    fn kiln_at_position(&self, at: BlockPosition) -> Option<&Kiln> {
        self.kilns
            .binary_search_by_key(&at, |kiln| kiln.center)
            .ok()
            .map(|index| &self.kilns[index])
    }

    pub fn pack_drag_preview(
        &self,
        station: CraftingStation,
        mut action: SlotAction,
        world: &World<DenseSection>,
    ) -> Option<crate::workbench::DragPreview> {
        if let Some(order) = self.craft_order(station) {
            if order.remaining == 0 && station.has_crafting_grid() {
                return order.preview_finished_grid(&self.crafting, &self.inventory, action);
            }
            if let SlotAction::Drag { grid, .. } = &mut action {
                *grid = 0;
            }
        }
        let furnace = match station {
            CraftingStation::Furnace(at) => self.furnace(at).map(crate::Furnace::slots),
            CraftingStation::Kiln(at) => {
                let kiln = self
                    .kiln_at_position(at)
                    .filter(|kiln| kiln.intact(world))?;
                let slots = kiln.slots();
                return kiln.with_port_rules(kiln.airflow(world, &self.irrigation), |rules| {
                    self.crafting.drag_preview_with_rules(
                        &self.inventory,
                        Some(&slots),
                        station,
                        action,
                        rules,
                    )
                });
            }
            _ => None,
        };
        let container = furnace
            .as_ref()
            .map(|slots| slots.as_slice())
            .or_else(|| self.storage_slots(station));
        let reserved = station
            .storage_position()
            .and_then(|at| self.output_bin(at))
            .map_or(0, OutputBin::reserved_slots);
        CraftingInventory::with_container_rules(station, reserved, |rules| {
            self.crafting.drag_preview_with_rules(
                &self.inventory,
                container,
                station,
                action,
                rules,
            )
        })
    }

    pub fn crafting(&self) -> &CraftingInventory {
        &self.crafting
    }
    pub fn food(&self) -> f32 {
        self.food.into()
    }
    pub fn saturation(&self) -> f32 {
        self.saturation.into()
    }
    pub fn hydration(&self) -> u8 {
        self.nutrition.water()
    }
    pub fn nutrition(&self) -> [u8; 4] {
        self.nutrition.nutrients()
    }
    pub fn seasonal_snow_count(&self) -> usize {
        self.seasonal_snow.len()
    }

    pub(crate) fn tick_snow(
        &mut self,
        tick: u64,
        player: Player,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        surface_at: impl Fn(i32, i32) -> Option<TerrainSurface>,
    ) {
        if !tick.is_multiple_of(32) {
            return;
        }
        let storm = Weather::at(self.seed, tick).kind == WeatherKind::Overcast;
        if !storm && self.seasonal_snow.is_empty() {
            return;
        }
        let season = Season::at(tick);
        let [x, _, z] = player.feet.map(|coord| coord.floor() as i32);
        for sample in 0..12 {
            let roll = hash(self.seed ^ (tick + sample), x, z);
            let dx = (roll % 25) as i32 - 12;
            let dz = ((roll >> 16) % 25) as i32 - 12;
            let (x, z) = (x + dx, z + dz);
            let Some(surface) = surface_at(x, z).filter(|column| !column.wet) else {
                continue;
            };
            let snow = BlockPosition([x, surface.height + 1, z]);
            let Some(current) = world.block(snow) else {
                continue;
            };
            let cold = precipitation_kind(Some(surface.biome), season) == WeatherKind::Snow;
            if self.seasonal_snow.contains(&snow) {
                if current != SNOW {
                    self.seasonal_snow.remove(&snow);
                } else if !cold {
                    self.rules.apply(
                        world,
                        changed,
                        &[BlockEdit {
                            position: snow,
                            state: AIR,
                        }],
                    );
                    self.seasonal_snow.remove(&snow);
                }
            } else if cold
                && storm
                && current == AIR
                && !player.overlaps(snow)
                && matches!(
                    world.block(BlockPosition([x, surface.height, z])),
                    Some(GRASS | DIRT | STONE)
                )
                && (2..=20).all(|dy| {
                    world
                        .block(BlockPosition([x, surface.height + dy, z]))
                        .is_none_or(|state| state == AIR)
                })
            {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: snow,
                        state: SNOW,
                    }],
                );
                self.seasonal_snow.insert(snow);
            }
        }
    }
    pub fn condition(&self) -> f32 {
        self.nutrition.condition()
    }

    pub fn awake_ticks(&self) -> u32 {
        self.rest.awake_ticks
    }

    pub fn felt_temperature(&self) -> Option<f32> {
        self.crafting
            .is_stone_age()
            .then(|| self.exposure.temperature())
    }

    pub fn ambient_temperature(&self) -> Option<i16> {
        self.exposure.ambient_temperature()
    }

    pub fn air_humidity(&self) -> Option<crate::AirHumidity> {
        self.exposure.humidity
    }

    fn disease_resistant(&self) -> bool {
        self.food == FoodPoints::FULL && self.saturation >= FoodPoints::whole(12)
    }

    fn hydration_status(&self) -> Option<StatusKind> {
        if self.crafting.is_stone_age() {
            self.nutrition.hydration_status()
        } else {
            None
        }
    }

    fn malnourished(&self) -> bool {
        self.crafting.is_stone_age() && self.nutrition.malnourished()
    }

    pub(crate) fn can_sprint(&self) -> bool {
        self.food > FoodPoints::whole(6) && self.hydration_status() != Some(StatusKind::Dehydrated)
    }

    pub(crate) fn movement_scales(&self) -> [f32; 2] {
        if !self.crafting.is_stone_age() {
            return [1.0; 2];
        }
        let mut travel = [1.0, 0.92, 0.85][self.rest.tiredness()];
        let mut jump = 1.0;
        if self.disease_resistant() {
            travel *= 1.06;
            jump = crate::player::SATURATED_JUMP_SCALE;
        }
        if self.statuses.contains_key(&StatusKind::ColdIllness) {
            travel *= if self.disease_resistant() { 0.95 } else { 0.90 };
        }
        travel *= match self.hydration_status() {
            Some(StatusKind::Thirsty) => 0.90,
            Some(StatusKind::Dehydrated) => 0.80,
            _ => 1.0,
        };
        [travel, jump]
    }

    pub fn mining_duration(
        &self,
        world: &World<DenseSection>,
        block: BlockPosition,
        state: BlockState,
        slot: usize,
    ) -> Result<u16, &'static str> {
        let tool = self.inventory.held(slot);
        let blocks = self.mining_block_count(world, block, state, tool)?;
        Ok(self
            .mining_ticks(state, tool.map(|stack| stack.item))
            .saturating_mul(blocks))
    }

    pub fn awake_hours(&self) -> f32 {
        self.rest.awake_ticks as f32 / crate::rest::HOUR as f32
    }

    pub fn sleep_recovery(&self, hours: SleepHours) -> f32 {
        self.rest.expected_relief(hours) as f32 / crate::rest::HOUR as f32
    }

    pub fn sleep_session(&self) -> Option<SleepSession> {
        self.rest.sleep
    }

    pub fn mining_ticks(&self, state: BlockState, item: Option<Item>) -> u16 {
        let base = u64::from(crate::content::mining_ticks(state, item));
        let fatigue = [100, 110, 120][self.rest.tiredness()];
        let multiplier = if self.statuses.contains_key(&StatusKind::WellRested) {
            fatigue * 90
        } else {
            fatigue * 100
        };
        let nutrition = if self.malnourished() { 115 } else { 100 };
        (base * multiplier * nutrition)
            .div_ceil(1_000_000)
            .min(u64::from(u16::MAX)) as u16
    }

    pub(crate) fn start_sleep(
        &mut self,
        tick: u64,
        aim: Player,
        world: &World<DenseSection>,
        hours: SleepHours,
    ) -> Result<Player, &'static str> {
        if !self.crafting.is_stone_age() || !self.is_alive() || self.rest.sleep.is_some() {
            return Err("A living Stone Age player can rest at a straw bed");
        }
        let bed = aim
            .aim(world, Some(self))
            .and_then(|hit| Bed::from_part(hit.block, world.block(hit.block)?))
            .ok_or("Aim at a straw bed within reach")?;
        if !aim.grounded(world)
            || aim.feet_fluid(world).is_some()
            || !bed.intact(world)
            || self.bed_is_rained_on(bed, tick, world)
        {
            return Err("The bed needs a dry, clear and supported spot");
        }
        self.rest.start(tick.saturating_add(1), bed, hours)?;
        self.vitals.stop_fall();
        Ok(bed.pose())
    }

    pub(crate) fn wake(&mut self) -> bool {
        self.rest.sleep.take().is_some()
    }

    pub(crate) fn check_sleep(&mut self, world: &World<DenseSection>) {
        if let Some(sleep) = self.rest.sleep
            && (!self.is_alive() || !sleep.bed().intact(world))
        {
            self.wake();
        }
    }

    fn bed_is_rained_on(&self, bed: Bed, tick: u64, world: &World<DenseSection>) -> bool {
        Weather::at(self.seed, tick).kind == WeatherKind::Overcast
            && bed.cells().is_some_and(|cells| {
                cells
                    .into_iter()
                    .any(|cell| rain_reaches(world, self.seed, tick, cell))
            })
    }
    pub fn meal_preview(&self, stack: Stack) -> Option<crate::MealPreview> {
        stack.meal().map(|meal| self.nutrition.preview(meal))
    }

    fn can_eat(&self, meal: nutrition::Meal) -> bool {
        self.is_alive()
            && ((meal.food > 0 && self.food < FoodPoints::FULL) || self.nutrition.benefits(meal))
    }

    pub fn can_consume(&self, item: Item) -> bool {
        nutrition::profile(item).is_some_and(|meal| self.can_eat(meal))
    }

    pub fn can_consume_stack(&self, stack: Stack) -> bool {
        self.inventory.food.fresh_enough(stack)
            && stack.meal().is_some_and(|meal| self.can_eat(meal))
    }

    pub(crate) fn snapshot_with_live_food(&self) -> Self {
        let mut saved = self.clone();
        saved.irrigation.dispatch = Default::default();
        saved.field_watered = 0;
        saved.field_optimal = 0;
        if saved.inventory.food.needs_compaction() {
            let held = self
                .inventory
                .slots()
                .iter()
                .flatten()
                .copied()
                .chain(
                    self.portable_stores
                        .meals
                        .values()
                        .filter_map(|slots| slots[0]),
                )
                .chain(
                    self.portable_stores
                        .backpacks
                        .values()
                        .flat_map(|slots| slots.iter().flatten().copied()),
                )
                .chain(
                    self.portable_stores
                        .grain
                        .values()
                        .flat_map(|slots| slots.iter().flatten().copied()),
                )
                .chain(
                    self.portable_stores
                        .boxed
                        .values()
                        .flat_map(|bin| bin.slots().iter().flatten().copied()),
                );
            let container = self
                .bins
                .iter()
                .flat_map(|bin| {
                    bin.slots().iter().flatten().copied().chain(
                        bin.preparations
                            .values()
                            .flat_map(|p| p.contents().iter().copied()),
                    )
                })
                .chain(
                    self.carts
                        .iter()
                        .flat_map(|(_, cart)| cart.cargo().iter().flatten().copied()),
                )
                .chain(
                    self.hoppers
                        .iter()
                        .flat_map(|hopper| hopper.slots().iter().flatten().copied()),
                )
                .chain(
                    self.furnaces
                        .iter()
                        .flat_map(|furnace| furnace.slots().into_iter().flatten()),
                );
            let world = self
                .campfires
                .iter()
                .flat_map(Campfire::food_stacks)
                .chain(
                    self.ovens
                        .iter()
                        .copied()
                        .flat_map(crate::oven::BrickOven::contents),
                )
                .chain(
                    self.mixing
                        .filled_composters()
                        .flat_map(|bin| bin.contents()),
                )
                .chain(self.drops.iter().map(|drop| drop.stack))
                .chain(self.exposed_food.iter().map(|food| food.stack))
                .chain(
                    self.drying_batches
                        .iter()
                        .copied()
                        .map(crate::preservation::DryingBatch::input),
                );
            let crafting = self
                .crafting
                .food_stacks()
                .chain(self.bench_work.iter().flat_map(BenchWork::food_stacks))
                .chain(self.chef.food_stacks())
                .chain(self.chef_prep.food_stacks());
            saved
                .inventory
                .food
                .retain_pages(held.chain(container).chain(world).chain(crafting));
        }
        saved
    }

    pub fn food_freshness(&self, stack: Stack) -> Option<crate::food_freshness::Reading> {
        self.inventory.food.reading(stack)
    }

    fn advance_preservation(
        &mut self,
        tick: u64,
        player: Player,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        use crate::content::deposit_to;
        let at = BlockPosition(player.feet.map(|axis| axis.floor() as i32));
        let mut spills = Vec::new();
        let (bag, food) = self.inventory.parts_for_actions();
        for stack in crate::food_freshness::rot_slots(food, bag) {
            let left = deposit_to(bag, stack);
            if left > 0 {
                spills.push((at, stack.with_count(left)));
            }
        }
        for stack in self.crafting.rot_food(food) {
            let left = deposit_to(bag, stack);
            if left > 0 {
                spills.push((at, stack.with_count(left)));
            }
        }
        for (table, stack) in self.chef.displays().collect::<Vec<_>>() {
            if food.rotten_count(stack) == 0 {
                continue;
            }
            self.chef.take_display(table);
            let mut slot = Some(stack);
            spills.extend(
                food.rot_slot(&mut slot)
                    .into_iter()
                    .flatten()
                    .map(|s| (table, s)),
            );
            changed.insert(table.split().0);
        }
        for bin in &mut self.bins {
            let old = bin.spice_shelves();
            for stack in bin.rot_existing(food) {
                spills.push((bin.position, stack));
            }
            if old != bin.spice_shelves() {
                changed.insert(bin.position.split().0);
            }
            if bin.is_ceramic_jar() {
                let storage = bin.stored_food();
                if let Some(item) = crate::preservation::tick_pickle(bin, food, storage, tick) {
                    self.chef.progress.record_product(item);
                }
            }
        }
        for bin in self.portable_stores.boxed.values_mut() {
            for stack in bin.rot_existing(food) {
                spills.push((at, stack));
            }
            if bin.is_ceramic_jar() {
                if let Some(item) =
                    crate::preservation::tick_pickle(bin, food, FoodStorage::Preserved, tick)
                {
                    self.chef.progress.record_product(item);
                }
            }
        }
        self.portable_stores.meals.retain(|_, slots| {
            for stack in crate::food_freshness::rot_slots(food, slots) {
                let left = deposit_to(bag, stack);
                if left > 0 {
                    spills.push((at, stack.with_count(left)));
                }
            }
            slots[0].is_some()
        });
        for slots in self.portable_stores.backpacks.values_mut() {
            for stack in crate::food_freshness::rot_slots(food, slots) {
                let left = deposit_to(slots, stack);
                if left > 0 {
                    spills.push((at, stack.with_count(left)));
                }
            }
        }
        for cart in self.carts.iter_mut() {
            let before = cart.load_count();
            for stack in crate::food_freshness::rot_slots(food, cart.cargo_mut()) {
                let left = deposit_to(cart.cargo_mut(), stack);
                if left != 0 {
                    spills.push((cart.cell(), stack.with_count(left)));
                }
            }
            cart.record_loading(before);
        }
        for camp in &mut self.campfires {
            let returned = camp.remove_rotten_food(food);
            if !returned.is_empty() {
                changed.insert(camp.position.split().0);
                spills.extend(returned.into_iter().map(|stack| (camp.position, stack)));
            }
        }
        let mut exposed_edits = Vec::new();
        self.exposed_food.retain(|entry| {
            if food.rotten_count(entry.stack) == 0 {
                return true;
            }
            let at = entry.position;
            let replacement = match world.block(at) {
                Some(crate::content::PLACED_MILK_CUP) => crate::content::PLACED_CUP,
                Some(state) if crate::content::placed_cup_item(state) == Some(Item::GlassMilk) => {
                    crate::content::PLACED_GLASS
                }
                Some(state) if crate::content::cutting_board_input(state).is_some() => {
                    crate::content::CUTTING_BOARD
                }
                _ => return true,
            };
            exposed_edits.push(BlockEdit {
                position: at,
                state: replacement,
            });
            spills.push((at, Stack::new(Item::RottenFood, 1)));
            false
        });
        if !exposed_edits.is_empty() {
            self.rules.apply(world, changed, &exposed_edits);
        }
        self.drying_batches.retain(|batch| {
            if food.rotten_count(batch.output()) == 0 {
                return true;
            }
            changed.insert(batch.position.split().0);
            spills.push((batch.position, Stack::new(Item::RottenFood, 1)));
            false
        });
        for oven in &mut self.ovens {
            let mut rotten = 0;
            if oven
                .raw()
                .is_some_and(|stack| food.rotten_count(stack) != 0)
            {
                oven.remove_raw();
                rotten += 1;
            }
            if oven
                .takeable()
                .is_some_and(|stack| food.rotten_count(stack) != 0)
            {
                oven.clear_output();
                rotten += 1;
            }
            if rotten != 0 {
                changed.insert(oven.center.split().0);
                spills.push((oven.center, Stack::new(Item::RottenFood, rotten)));
            }
        }
        for hopper in &mut self.hoppers {
            for stack in crate::food_freshness::rot_slots(food, hopper.slots_mut()) {
                spills.push((hopper.position, stack));
            }
        }
        for drop in &mut self.drops {
            let Some(stack) = (drop.stack.count > 0).then_some(drop.stack) else {
                continue;
            };
            let mut slot = Some(stack);
            for result in food.rot_slot(&mut slot).into_iter().flatten() {
                spills.push((drop.position, result));
            }
            drop.stack = slot.unwrap_or_else(|| stack.with_count(0));
        }
        self.drops.retain(|drop| drop.stack.count > 0);
        for (position, stack) in spills {
            self.spawn_drop(position, stack, 8);
        }
    }

    pub(crate) fn update_food_time(&mut self, tick: u64) {
        self.inventory.food.update_clock(
            self.seed,
            tick,
            self.exposure.ambient_temperature().unwrap_or(20),
            self.exposure.humidity.unwrap_or(crate::AirHumidity::Normal),
        );
    }

    pub(crate) fn refresh_cellar_food(
        &mut self,
        world: &World<DenseSection>,
        changed: &BTreeSet<SectionPosition>,
    ) {
        if !self.inventory.food.shelves_used() || changed.is_empty() {
            return;
        }
        let mut affected = BTreeSet::new();
        let reach = crate::cellar::ROOM_REACH.map(|axis| axis as i32 + 2);
        for section in changed {
            let low = section.origin().0;
            let high = low.map(|axis| axis.saturating_add(crate::SECTION_EDGE as i32 - 1));
            let start = self
                .bins
                .partition_point(|bin| bin.position.0[0] < low[0].saturating_sub(reach[0]));
            for (index, bin) in self.bins.iter().enumerate().skip(start) {
                if bin.position.0[0] > high[0].saturating_add(reach[0]) {
                    break;
                }
                if bin.is_cellar_shelf()
                    && (1..3).all(|axis| {
                        (low[axis].saturating_sub(reach[axis])
                            ..=high[axis].saturating_add(reach[axis]))
                            .contains(&bin.position.0[axis])
                    })
                    && bin
                        .slots()
                        .iter()
                        .flatten()
                        .any(|stack| stack.food_batch().is_some())
                {
                    affected.insert(index);
                }
            }
        }
        for index in affected {
            let bin = &mut self.bins[index];
            if !world
                .block(bin.position)
                .is_some_and(crate::cellar::is_shelf)
            {
                continue;
            }
            let storage = cellar_storage(world, bin.position);
            for stack in bin.slots_mut().iter_mut().flatten() {
                *stack = self.inventory.food.relocate(*stack, storage);
            }
        }
    }

    pub fn health(&self) -> f32 {
        self.vitals.health.into()
    }
    pub fn air(&self) -> u16 {
        self.vitals.air
    }
    pub fn burning(&self) -> bool {
        self.vitals.burning()
    }
    pub fn active_statuses(&self, tick: u64) -> impl Iterator<Item = ActiveStatus> + '_ {
        let tired = match self.rest.tiredness() {
            1 => Some(StatusKind::Tired),
            2 => Some(StatusKind::Exhausted),
            _ => None,
        };
        let ongoing = [
            self.exposure.wet().then_some(StatusKind::Wet),
            self.exposure.cold.then_some(StatusKind::Chilled),
            self.exposure.warm.then_some(StatusKind::Warm),
            tired,
            (self.crafting.is_stone_age() && self.disease_resistant())
                .then_some(StatusKind::Saturated),
            self.hydration_status(),
            self.malnourished().then_some(StatusKind::Malnourished),
        ];
        self.statuses
            .iter()
            .filter_map(move |(&kind, &expires)| {
                expires
                    .is_none_or(|deadline| deadline > tick)
                    .then(|| ActiveStatus {
                        kind,
                        remaining_ticks: expires.map(|deadline| deadline - tick),
                    })
            })
            .chain(ongoing.into_iter().flatten().map(|kind| ActiveStatus {
                kind,
                remaining_ticks: None,
            }))
    }

    pub(crate) fn set_status_preview(
        &mut self,
        tick: u64,
        duration: u16,
    ) -> Result<&'static str, &'static str> {
        if duration == 0 {
            self.statuses.remove(&StatusKind::Preview);
            return Ok("Status preview cleared");
        }
        if !self.is_alive() {
            return Err("Status preview requires a living player");
        }
        let expires = tick
            .checked_add(u64::from(duration))
            .ok_or("Status expiry exceeds the world clock")?;
        self.statuses.insert(StatusKind::Preview, Some(expires));
        Ok("Status preview applied")
    }
    pub fn is_alive(&self) -> bool {
        self.vitals.health != Points::default()
    }
    pub(crate) fn spawn(&self) -> Option<BlockPosition> {
        self.vitals.spawn
    }
    pub(crate) fn init_spawn(&mut self, player: Player) {
        self.vitals.spawn.get_or_insert_with(|| {
            BlockPosition(player.feet.map(|coordinate| coordinate.floor() as i32))
        });
    }
    pub(crate) fn respawn(&mut self) {
        self.vitals.reset();
        self.statuses.clear();
        self.rest = Rest::default();
        self.exposure = Exposure::default();
        self.food = FoodPoints::FULL;
        self.saturation = FoodPoints::whole(5);
        self.chef.effects = Default::default();
        self.legacy_walked = None;
    }
    pub fn seed(&self) -> u64 {
        self.seed
    }
    pub fn drops(&self) -> &[GroundDrop] {
        &self.drops
    }
    pub(crate) fn drop_state(&self) -> (u64, usize) {
        (self.drop_sequence, self.drops.len())
    }
    fn coalesce_ground_drops(&mut self, world: &World<DenseSection>) {
        if self.drops.len() < 2 {
            return;
        }
        let supported = |at: BlockPosition| {
            world.block(at).is_some_and(|state| {
                !is_solid(state) && state != FIRE && FluidKind::at(state) != Some(FluidKind::Lava)
            }) && offset(at, -1)
                .and_then(|below| world.block(below))
                .is_some_and(is_solid)
        };
        let mut anchors: BTreeMap<BlockPosition, Vec<usize>> = BTreeMap::new();
        for index in 0..self.drops.len() {
            let drop = self.drops[index];
            let capacity = drop.stack.item.capacity();
            if capacity < 2
                || drop.flight.is_some()
                || drop.lockout != 0
                || !supported(drop.position)
            {
                continue;
            }
            let center = drop.center();
            let mut nearest = None;
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let Some(indices) = drop
                        .position
                        .checked_offset([dx, 0, dz])
                        .and_then(|at| anchors.get(&at))
                    else {
                        continue;
                    };
                    for &other in indices {
                        let anchor = self.drops[other];
                        if anchor.stack.count >= capacity
                            || !anchor.stack.can_merge(drop.stack)
                            || anchor.wild_seed_source != drop.wild_seed_source
                            || anchor.from_cleaning_grain != drop.from_cleaning_grain
                        {
                            continue;
                        }
                        let at = anchor.center();
                        let delta = [at[0] - center[0], at[2] - center[2]];
                        let squared = delta[0] * delta[0] + delta[1] * delta[1];
                        if squared <= 0.9 * 0.9 && nearest.is_none_or(|(_, _, best)| squared < best)
                        {
                            nearest = Some((other, delta, squared));
                        }
                    }
                }
            }
            if let Some((other, delta, squared)) = nearest {
                let anchor = self.drops[other];
                if squared <= 0.15 * 0.15 {
                    let count = drop.stack.count.min(capacity - anchor.stack.count);
                    self.drops[other].stack = self.inventory.food.merge(
                        anchor.stack,
                        drop.stack,
                        count,
                        FoodStorage::Air(anchor.position),
                    );
                    self.drops[index].stack = drop.stack.food_suffix(count);
                } else {
                    let step = 0.11 / squared.sqrt();
                    let xz = [center[0] + delta[0] * step, center[2] + delta[1] * step];
                    let at = BlockPosition([
                        xz[0].floor() as i32,
                        drop.position.0[1],
                        xz[1].floor() as i32,
                    ]);
                    if supported(at) {
                        let moving = &mut self.drops[index];
                        moving.position = at;
                        moving.animation_seed = Some(drop.phase_seed());
                        moving.scatter = Some(u16::from_le_bytes(
                            xz.map(|value| ((value - value.floor()) * 256.0) as u8),
                        ));
                        moving.slide_from = Some([
                            (f64::from(center[0]) * 512.0) as i64,
                            (f64::from(center[2]) * 512.0) as i64,
                        ]);
                        moving.stack = self
                            .inventory
                            .food
                            .relocate(drop.stack, FoodStorage::Air(at));
                        continue;
                    }
                }
            }
            let remaining = self.drops[index].stack.count;
            if remaining != 0 && remaining < capacity {
                anchors.entry(drop.position).or_default().push(index);
            }
        }
        self.drops.retain(|drop| drop.stack.count != 0);
    }

    pub fn projectiles(&self) -> &[Projectile] {
        &self.projectiles
    }
    pub fn furnace(&self, target: BlockPosition) -> Option<&Furnace> {
        self.furnaces.iter().find(|f| f.position == target)
    }
    pub fn lit_furnaces(&self) -> impl Iterator<Item = BlockPosition> + '_ {
        self.furnaces
            .iter()
            .filter(|furnace| !furnace.is_module_owned() && furnace.heat_left > 0)
            .map(|furnace| furnace.position)
    }
    pub fn chef_connection(
        &self,
        world: &World<DenseSection>,
        at: BlockPosition,
    ) -> crate::kitchen::Connection {
        let mut connection = self.chef.connection(world, at);
        connection.order_storage(&self.bins);
        connection
    }

    pub fn kitchen_owner(
        &self,
        world: &World<DenseSection>,
        at: BlockPosition,
    ) -> Option<BlockPosition> {
        let owner = crate::kitchen::Service::local_owner(world, at)?;
        Some(
            if self.chef.room(at).is_some_and(|r| r.cursor().is_some()) {
                at
            } else {
                owner
            },
        )
    }
    pub fn active_chef_room_for(&self, at: BlockPosition) -> Option<BlockPosition> {
        self.chef.active_room_for(at)
    }

    pub fn chef_requested_recipe(&self) -> Option<crate::kitchen::CookbookRequest> {
        self.chef.pending_recipe
    }

    pub fn chef_displays(&self) -> impl Iterator<Item = (BlockPosition, Stack)> + '_ {
        self.chef.displays()
    }

    pub fn rolling_board(&self, at: BlockPosition) -> Option<crate::kitchen::RollingView> {
        self.chef_prep.rolling_view(at)
    }
    pub fn chef_challenge_inputs(&self, at: BlockPosition) -> Vec<crate::kitchen::SlotView> {
        self.chef_prep.challenge.view(at, &self.inventory.food)
    }
    pub fn chef_preheat(&self, at: BlockPosition) -> Option<u32> {
        self.chef.fires.preheat(at)
    }
    pub fn chef_fire_ticks(&self, at: BlockPosition) -> u32 {
        self.chef.fires.left(at)
    }
    pub fn chef_cold_sites(
        &self,
        world: &World<DenseSection>,
        at: BlockPosition,
        recipe: crate::kitchen::Recipe,
    ) -> Option<usize> {
        let mut connection = self.chef_connection(world, at);
        connection.devices.retain(|d| !self.chef_prep.busy(d.at));
        self.chef.fires.challenge_fuel(&connection, at, recipe)
    }
    pub fn chef_inputs(&self, at: BlockPosition) -> Vec<crate::kitchen::SlotView> {
        self.chef_prep.inputs.view(at, &self.inventory.food)
    }
    pub fn chef_shelf(&self, at: BlockPosition) -> crate::kitchen::ShelfView {
        self.chef_prep.shelf(at)
    }
    pub fn chef_preparation(&self, at: BlockPosition) -> Option<crate::kitchen::PrepView> {
        self.chef_prep.at(at)
    }

    pub fn chef_progress(&self) -> &crate::kitchen::Progress {
        &self.chef.progress
    }

    pub fn kitchen_surface_items(&self) -> impl Iterator<Item = (BlockPosition, Item)> + '_ {
        self.kitchen_surfaces().map(|(at, stack)| (at, stack.item))
    }

    pub fn kitchen_surfaces(&self) -> impl Iterator<Item = (BlockPosition, Stack)> + '_ {
        self.chef.surfaces()
    }

    pub fn chef_staging_slots(
        &self,
        world: &World<DenseSection>,
        anchor: BlockPosition,
    ) -> Vec<Option<Stack>> {
        self.chef_connection(world, anchor)
            .staging_positions(world)
            .into_iter()
            .filter_map(|at| self.output_bin(at))
            .flat_map(|bin| bin.slots().iter().copied())
            .collect()
    }

    pub fn drawer_portion(
        &self,
        at: BlockPosition,
        slot: usize,
    ) -> Option<crate::kitchen::PreparationView> {
        let bin = self.output_bin(at)?;
        let part = bin.preparations.get(&slot)?;
        let mut v = part.view(bin.kitchen_link.map_or(at, |(owner, _)| owner), slot);
        v.spoilage = part
            .contents()
            .iter()
            .filter_map(|s| self.food_freshness(*s).map(|r| r.spoilage))
            .max()
            .unwrap_or(0);
        Some(v)
    }

    pub fn chef_preparations(
        &self,
        world: &World<DenseSection>,
        anchor: BlockPosition,
    ) -> Vec<crate::kitchen::PreparationView> {
        let mut parts = Vec::new();
        let mut offset = 0;
        for pos in self.chef_connection(world, anchor).staging_positions(world) {
            if let Some(bin) = self.output_bin(pos) {
                for (&index, part) in &bin.preparations {
                    let mut v = part.view(anchor, offset + index);
                    v.spoilage = part
                        .contents()
                        .iter()
                        .filter_map(|s| self.food_freshness(*s).map(|r| r.spoilage))
                        .max()
                        .unwrap_or(0);
                    parts.push(v);
                }
                offset += bin.slots().len();
            }
        }
        parts
    }

    pub fn chef_vessel_rack(
        &self,
        world: &World<DenseSection>,
        anchor: BlockPosition,
    ) -> Option<&OutputBin> {
        self.output_bin(self.chef_connection(world, anchor).vessel_position(world)?)
    }

    pub fn chef_spice_rack(
        &self,
        world: &World<DenseSection>,
        anchor: BlockPosition,
    ) -> Option<&OutputBin> {
        self.output_bin(self.chef_connection(world, anchor).spice_position(world)?)
    }

    pub fn chef_room(&self, at: BlockPosition) -> Option<&crate::kitchen::Room> {
        self.chef.room(at)
    }

    pub(crate) fn restore_chef(&mut self, world: &World<DenseSection>) {
        self.chef
            .interrupt_saved_challenges(world, &mut self.inventory.food, &mut self.bins);
    }

    pub fn output_bin(&self, target: BlockPosition) -> Option<&OutputBin> {
        self.bins
            .binary_search_by_key(&target, |bin| bin.position)
            .ok()
            .map(|index| &self.bins[index])
    }

    pub fn farm_powered(&self, world: &World<DenseSection>, at: BlockPosition) -> bool {
        self.irrigation.power(world, at) != 0
    }

    pub(crate) fn drive_status(
        &self,
        world: &World<DenseSection>,
        at: BlockPosition,
    ) -> (
        crate::farmstead::Drive,
        crate::farmstead::transmission::Reading,
    ) {
        self.irrigation.read_drive(world, at)
    }

    pub fn shaft_angle(
        &self,
        world: &World<DenseSection>,
        at: BlockPosition,
        blend: f32,
    ) -> Option<f32> {
        let drive = self.drive_status(world, at).1.driver?;
        self.farm_wheels
            .iter()
            .find(|rot| rot.wheel.center == drive)
            .map(|rot| rot.angle(blend))
    }

    fn allocate_power(&mut self, world: &World<DenseSection>) {
        let mut jobs: BTreeSet<_> = self
            .bench_work
            .iter()
            .filter(|job| job.needs_drive(&self.inventory.food))
            .filter_map(|job| job.position)
            .chain(self.mixing.running())
            .collect();
        for kiln in self.kilns.iter().filter(|k| k.needs_air()) {
            jobs.extend(crate::large_kiln::connected_bellows(
                kiln.center,
                kiln.facing(),
                world,
            ));
        }
        for dryer in self.brick_dryers.iter().filter(|d| d.active()) {
            jobs.extend(crate::large_kiln::connected_bellows(
                dryer.position,
                dryer.facing(),
                world,
            ));
        }
        self.irrigation.allocate(world, jobs);
    }

    pub fn wheel_current(&self, at: BlockPosition) -> Option<(i8, u8)> {
        self.irrigation
            .routed_wheels
            .get(&at)
            .map(|r| (r.direction, r.flow))
    }
    pub fn wheel_supplied_by_pipe(&self, at: BlockPosition) -> bool {
        self.irrigation.routed_wheels.contains_key(&at)
    }

    pub(crate) fn dryer_airflow(&self, dryer: &Dryer, world: &World<DenseSection>) -> u8 {
        dryer.airflow(world, &self.irrigation)
    }

    pub fn bellows(&self) -> impl Iterator<Item = BlockPosition> + '_ {
        self.bellows.iter().copied()
    }

    pub(crate) fn restore_bellows(&mut self, bellows: BTreeSet<BlockPosition>) {
        self.bellows = bellows;
    }

    pub fn bellows_drive_angle(
        &self,
        world: &World<DenseSection>,
        at: BlockPosition,
        blend: f32,
    ) -> Option<f32> {
        if !self.farm_powered(world, at) {
            return None;
        }
        self.shaft_angle(world, at, blend)
    }

    pub fn farm_wheels(&self) -> &[crate::farmstead::WheelRotation] {
        &self.farm_wheels
    }

    pub(crate) fn restore_farm_wheels(&mut self, wheels: Vec<crate::farmstead::Waterwheel>) {
        self.irrigation.reset_after_world_restore();
        self.farm_wheels = wheels
            .into_iter()
            .map(crate::farmstead::WheelRotation::new)
            .collect();
    }

    pub fn dam_outlets(&self, at: BlockPosition) -> &[BlockPosition] {
        self.irrigation
            .dam_ports
            .get(&at)
            .map_or(&[], Vec::as_slice)
    }
    pub fn tank_fill(&self, at: BlockPosition) -> u16 {
        self.irrigation.tank_fill.get(&at).copied().unwrap_or(0)
    }
    pub fn irrigation_tank(&self, at: BlockPosition) -> Option<(u16, u16, bool)> {
        let tank = self.irrigation.tank(at)?;
        Some((
            tank.amount,
            crate::farmstead::irrigation::TANK_CAPACITY,
            tank.supplied,
        ))
    }

    pub fn heater_status(&self, at: BlockPosition, now: u64) -> Option<(u8, u64)> {
        let heater = self.field_heat.at(at)?;
        Some((
            heater.reserve,
            heater.burns_until.map_or(0, |end| end.saturating_sub(now)),
        ))
    }

    pub fn crop_has_field_heat(&self, at: BlockPosition) -> bool {
        self.field_heat.covers(at)
    }

    pub fn dam_reading(&self, at: BlockPosition) -> Option<crate::farmstead::dam::DamReading> {
        self.irrigation.dam_readings.get(&at).copied()
    }

    pub fn active_dams(
        &self,
    ) -> impl Iterator<Item = (BlockPosition, crate::farmstead::dam::DamReading)> + '_ {
        self.irrigation
            .dam_readings
            .iter()
            .filter(|(_, reading)| reading.supply > 0)
            .map(|(&at, &reading)| (at, reading))
    }

    pub fn flowing_pipe_cells(&self) -> impl Iterator<Item = BlockPosition> + '_ {
        self.irrigation
            .flow_readings
            .iter()
            .filter(|(_, reading)| reading.received > 0)
            .map(|(&at, _)| at)
    }

    pub fn apple_ripe(&self, at: BlockPosition, tick: u64) -> bool {
        (!self.climate_enabled || matches!(Season::at(tick), Season::Summer | Season::Autumn))
            && !self.fruit_picked.iter().any(|&(position, picked)| {
                position == at && tick.saturating_sub(picked) < WORLD_DAY_TICKS
            })
    }

    pub fn pipe_flow(&self, at: BlockPosition) -> Option<crate::farmstead::FlowReading> {
        self.irrigation.flow_readings.get(&at).copied()
    }

    pub fn oil_lamp_seconds(&self, at: BlockPosition) -> Option<u16> {
        self.lamps.get(at).map(|lamp| lamp.seconds)
    }

    pub fn compost_status(&self, at: BlockPosition, now: u64) -> Option<(u8, Option<u64>)> {
        let bin = self.mixing.composter(at)?;
        Some((
            (bin.units() / crate::farmstead::mixing::UNITS_PER_STRAW) as u8,
            bin.next_ready().map(|at| at.saturating_sub(now)),
        ))
    }

    pub(crate) fn compost_bin(
        &self,
        at: BlockPosition,
    ) -> Option<&crate::farmstead::mixing::Composter> {
        self.mixing.composter(at)
    }

    pub(crate) fn mixer_details(
        &self,
        at: BlockPosition,
    ) -> Option<crate::farmstead::mixing::Mixer> {
        self.mixing.mixer(at)
    }

    pub fn mixer_status(&self, at: BlockPosition) -> Option<(u16, u8, u16, bool)> {
        let mixer = self.mixer_details(at)?;
        Some((mixer.water, mixer.compost, mixer.mother, mixer.runs()))
    }

    pub fn fertilizer_amount(&self, at: BlockPosition) -> Option<u16> {
        self.mixing.vat(at).map(|vat| vat.mother)
    }

    pub fn fertilizer_available(&self, at: BlockPosition) -> Option<u16> {
        self.mixing.vat(at).map(|vat| vat.available())
    }

    pub fn fertilizer_ratio(&self, valve: BlockPosition) -> u8 {
        self.mixing.valve_percent(valve)
    }

    pub fn fertilizer_dose(&self, soil: BlockPosition) -> (u16, u16) {
        (
            self.mixing.soil_dose(soil),
            crate::farmstead::mixing::FULL_DOSE,
        )
    }

    /// Current soil reserve and forecast for the standing crop's next harvest.
    pub fn soil_fertility(
        &self,
        world: &World<DenseSection>,
        soil: BlockPosition,
    ) -> Option<(u8, u8)> {
        let state = world.block(soil).filter(|&state| is_farmland(state))?;
        let current = self.rules.farmland.fertility.get(soil, state);
        let above = soil.checked_offset([0, 1, 0])?;
        let plant = self.crops.iter().find(|crop| crop.position == above);
        let forecast = plant
            .and_then(|crop| {
                let moisture = if crop.harvest.is_some() {
                    crop.ripe_soil_moisture?
                } else {
                    farmland_moisture(state)?
                };
                Some(crate::soil::after_crop(
                    current,
                    crop.line.crop,
                    moisture,
                    self.mixing.soil_dose(soil),
                ))
            })
            .unwrap_or(current);
        Some((current, forecast))
    }

    pub fn compost_fills(&self) -> impl Iterator<Item = BlockPosition> + '_ {
        self.mixing.filled_composters().map(|bin| bin.at)
    }

    pub fn fertilizer_surfaces(&self) -> impl Iterator<Item = (BlockPosition, f32)> + '_ {
        self.mixing.vats().filter(|vat| vat.mother != 0).map(|vat| {
            let fill = f32::from(vat.mother)
                / f32::from(
                    crate::farmstead::mixing::VAT_CAPACITY * crate::farmstead::mixing::LIQUID_UNIT,
                );
            (vat.at, (5.0 + 24.0 * fill) / 16.0)
        })
    }

    pub fn tank_surfaces(&self) -> impl Iterator<Item = (BlockPosition, f32)> + '_ {
        self.irrigation
            .tanks
            .iter()
            .filter(|tank| tank.amount != 0)
            .map(|tank| (tank.position, tank.surface()))
    }

    pub fn active_sprinklers(&self) -> impl Iterator<Item = BlockPosition> + '_ {
        self.irrigation.outlets.iter().copied()
    }

    pub fn sprinkler_active(&self, at: BlockPosition) -> bool {
        self.irrigation.outlets.contains(&at)
    }

    pub fn wheel_buckets(&self, at: BlockPosition) -> bool {
        self.irrigation.buckets.contains(&at)
    }

    pub(crate) fn valid_irrigation(
        &self,
        world: &World<DenseSection>,
        tanks: &BTreeSet<BlockPosition>,
        dams: &BTreeSet<BlockPosition>,
    ) -> bool {
        self.irrigation.valid(world, tanks, dams)
    }

    pub fn output_bins(&self) -> &[OutputBin] {
        &self.bins
    }

    pub(crate) fn set_bin_lids(
        &mut self,
        open: bool,
        shard: usize,
        shards: usize,
        tick: u64,
        world: &World<DenseSection>,
    ) -> usize {
        if shard >= shards {
            return 0;
        }
        self.bins
            .iter_mut()
            .skip(shard)
            .step_by(shards)
            .filter(|bin| !bin.toggles_block_state())
            .map(|bin| usize::from(bin.set_lid(open, tick, world) == Ok(true)))
            .sum()
    }

    pub fn hoppers(&self) -> &[Hopper] {
        &self.hoppers
    }

    pub(crate) fn use_wild_seed_sources(&mut self) {
        self.wild_seed_sources = true;
    }

    pub(crate) fn enable_climate(&mut self) {
        self.climate_enabled = true;
    }

    pub(crate) fn climate_enabled(&self) -> bool {
        self.climate_enabled
    }

    pub fn falling_sand<'a>(
        &'a self,
        world: &'a World<DenseSection>,
    ) -> impl Iterator<Item = (BlockPosition, bool)> + 'a {
        self.rules.sand.falling(world)
    }

    pub fn animals(&self) -> &[Animal] {
        self.wildlife.animals()
    }

    pub fn wooden_carts(&self) -> impl Iterator<Item = (u64, &crate::WoodenCart)> {
        self.carts.iter()
    }

    pub fn towing_cart(&self) -> Option<u64> {
        self.carts.towing()
    }

    pub(crate) fn target_wooden_cart(
        &self,
        player: Player,
        world: &World<DenseSection>,
    ) -> Option<u64> {
        if self.carts.is_empty() {
            return None;
        }
        self.carts
            .target(player, world, player.aim(world, Some(self)))
    }

    pub(crate) fn target_animal(
        &self,
        player: Player,
        world: &World<DenseSection>,
        tick: u64,
    ) -> Option<Animal> {
        self.wildlife.target(player, world, tick)
    }

    pub(crate) fn target_animal_for_use(
        &self,
        player: Player,
        world: &World<DenseSection>,
        tick: u64,
        slot: usize,
    ) -> Option<Animal> {
        let animal = self.target_animal(player, world, tick)?;
        let held = self.inventory.held(slot);
        if held.is_none() && self.crafting.offhand().is_some() {
            return None;
        }
        self.animal_use(animal, held).map(|_| animal)
    }

    pub(crate) fn tick_wildlife(
        &mut self,
        tick: u64,
        player: Player,
        world: &World<DenseSection>,
        surface_at: impl Fn(i32, i32) -> Option<TerrainSurface>,
        held_slot: Option<usize>,
        sounds: &mut Vec<WorldSound>,
    ) {
        let baits = if self.crafting.is_stone_age() {
            [
                held_slot.and_then(|slot| self.inventory.held(slot)),
                self.crafting.offhand(),
            ]
        } else {
            [None; 2]
        };
        let eggs = self.wildlife.track(
            self.seed,
            tick,
            player,
            world,
            surface_at,
            baits,
            sounds,
            &self.troughs,
            !self.crafting.is_stone_age(),
        );
        for position in eggs {
            self.spawn_drop(position, Stack::new(Item::Egg, 1), 0);
        }
    }

    /// Apply the current set of plots reached by engineering water outlets.
    /// Coverage is transient and can be recalculated from the pipe network after loading.
    pub fn update_sprinkler_coverage(&mut self, coverage: &BTreeSet<BlockPosition>) {
        self.rules.farmland.update_sprinklers(coverage);
    }

    pub fn crop_growth_at(&self, at: BlockPosition) -> Option<f32> {
        self.crops
            .iter()
            .find(|crop| crop.position == at)
            .map(|crop| f32::from(crop.age) / f32::from(crop.line.crop.grow_ticks()))
    }

    pub fn campfire_vapors(
        &self,
        tick: u64,
    ) -> impl Iterator<Item = (BlockPosition, CampVapor)> + '_ {
        self.campfires.iter().flat_map(move |camp| {
            camp.vapors(tick)
                .into_iter()
                .flatten()
                .map(|vapor| (camp.position, vapor))
        })
    }

    pub fn camp_rack_displays(
        &self,
    ) -> impl Iterator<Item = (BlockPosition, CampRackDisplay)> + '_ {
        self.campfires
            .iter()
            .filter_map(|camp| Some((camp.position, camp.rack_display()?)))
    }

    pub(crate) fn has_frying_pan(&self, at: BlockPosition) -> bool {
        self.chef.mount(at) == Some(crate::kitchen::GrillMount::Pan)
    }

    pub(crate) fn rack_cup_selection(&self, at: BlockPosition) -> Option<[[f32; 3]; 2]> {
        let camp = &self.campfires[self.campfire_index(at).ok()?];
        let CampRackDisplay::Cup(cup) = camp.rack_display()? else {
            return None;
        };
        let mut bounds = crate::content::selection_bounds(cup.placed_cup()?, None);
        for corner in &mut bounds {
            corner[1] += crate::COOKING_RACK_SURFACE;
        }
        Some(bounds)
    }

    pub fn formed_parts<'a>(
        &'a self,
        world: &'a World<DenseSection>,
    ) -> impl Iterator<Item = (BlockPosition, crate::FormedPart)> + 'a {
        self.kilns
            .iter()
            .filter_map(move |kiln| {
                let (palette, facing) = kiln.formed_appearance(world)?;
                Some(
                    crate::KILN_STRUCTURE
                        .blueprint()
                        .formed_parts(kiln.center, facing, palette),
                )
            })
            .flatten()
    }

    pub fn cooking_pots(
        &self,
    ) -> impl Iterator<Item = (BlockPosition, crate::CampPotDisplay)> + '_ {
        self.campfires
            .iter()
            .filter_map(|camp| Some((camp.position, camp.pot_display()?)))
    }

    pub fn crop_stages(&self) -> impl Iterator<Item = (BlockPosition, u8)> + '_ {
        self.crops
            .iter()
            .map(|crop| (crop.position, crop.visual_stage()))
    }

    pub(crate) fn crop_stage(&self, at: BlockPosition) -> Option<u8> {
        self.crop_stages()
            .find_map(|(position, stage)| (position == at).then_some(stage))
    }

    fn insert_furnace(&mut self, furnace: Furnace) {
        let at = self
            .furnaces
            .partition_point(|entry| entry.position < furnace.position);
        self.furnaces.insert(at, furnace);
    }

    pub(crate) fn restore_devices(&mut self) -> Result<(), &'static str> {
        self.furnaces
            .sort_unstable_by_key(|furnace| furnace.position);
        self.bins.sort_unstable_by_key(|bin| bin.position);
        for bin in &mut self.bins {
            bin.restore_contents()?;
        }
        self.hoppers.sort_unstable_by_key(|hopper| hopper.position);
        Ok(())
    }

    pub fn smelting_rules(&self) -> SmeltingRules {
        SmeltingRules::for_world(self.crafting.is_stone_age(), self.smelter_module)
    }

    pub fn smelter_module(&self) -> Option<SmelterModule> {
        self.smelter_module
    }

    pub(crate) fn valid_research(&self, world: &World<DenseSection>, tick: u64) -> bool {
        self.farm_research.valid(world, tick)
    }

    pub(crate) fn restore_saplings(
        &mut self,
        blocks: &BTreeSet<BlockPosition>,
        tick: u64,
    ) -> Result<(), &'static str> {
        for camp in &mut self.campfires {
            camp.restore_saved_state();
        }
        self.saplings
            .retain(|sapling| blocks.contains(&sapling.position));
        let tracked: BTreeSet<_> = self
            .saplings
            .iter()
            .map(|sapling| sapling.position)
            .collect();
        if tracked.len() != self.saplings.len() {
            return Err("invalid sapling growth state");
        }
        for sapling in &mut self.saplings {
            let legacy_age = sapling.legacy_age.take().unwrap_or_default();
            if legacy_age > LEGACY_SAPLING_AGE_LIMIT
                || sapling.planted_at.is_some_and(|start| start > tick)
                || sapling.last_grown.is_some_and(|last| last > tick)
                || sapling.growth > crate::forestry::FULL_GROWTH
            {
                return Err("invalid sapling growth state");
            }
            // The old sampled age could count part of the first interval before planting.
            let elapsed = legacy_age.saturating_sub(SAPLING_CHECK_TICKS);
            sapling
                .planted_at
                .get_or_insert(tick.saturating_sub(elapsed));
        }
        self.saplings.extend(
            blocks
                .difference(&tracked)
                .map(|&position| Sapling::new(position, tick)),
        );
        Ok(())
    }

    pub(crate) fn valid(
        &self,
        world: &World<DenseSection>,
        tick: u64,
        furnace_blocks: &BTreeSet<BlockPosition>,
        crop_blocks: &BTreeSet<BlockPosition>,
        bin_blocks: &BTreeSet<BlockPosition>,
        hopper_blocks: &BTreeSet<BlockPosition>,
    ) -> bool {
        let furnaces: BTreeSet<_> = self.furnaces.iter().map(|f| f.position).collect();
        let crops: BTreeSet<_> = self.crops.iter().map(|c| c.position).collect();
        let bins: BTreeSet<_> = self
            .bins
            .iter()
            .filter(|bin| !bin.is_ceramic_jar())
            .map(|bin| bin.position)
            .collect();
        self.inventory.valid()
            && self.crafting.valid()
            && self.crafting.freshness_valid(&self.inventory.food)
            && self.portable_stores.valid(&self.inventory.food)
            && self
                .chef
                .food_stacks()
                .all(|stack| stack.valid() && self.inventory.food.valid(stack))
            && self.movement_fraction < 1000
            && self.carts.valid()
            && self
                .carts
                .iter()
                .flat_map(|(_, cart)| cart.cargo().iter().flatten())
                .all(|&stack| self.inventory.food.valid(stack))
            && self.seed_observations.iter().all(|entry| {
                entry.line.valid()
                    && entry.harvests > 0
                    && (1..=entry.line.max_yield(false)).contains(&entry.largest_yield)
            })
            && self
                .breeding_notes
                .windows(2)
                .all(|pair| pair[0].id < pair[1].id)
            && self.breeding_notes.iter().all(|desk| {
                desk.controller
                    .is_none_or(|at| world.block(at).is_none_or(breeding::is_recording))
                    && desk.trials.iter().all(|trial| trial.valid(tick))
            })
            && (self.stone_age_progress.favorites | self.stone_age_progress.passed_stone_tasks)
                >> (StoneAgeTask::PotMeal as u8 + 1)
                == 0
            && self.stone_age_progress.seed_sources.len() <= CropKind::ALL.len()
            && self.stone_age_progress.field_achievements >> FieldAchievement::PackedRation as u8
                == 0
            && self.rest.valid(tick)
            && self.field_heat.valid(world, tick)
            && self.lamps.valid(world)
            && self.mixing.valid(world)
            && self.exposure.valid()
            && self
                .grass_regrowth
                .windows(2)
                .all(|pair| pair[0].position < pair[1].position)
            && self
                .grass_regrowth
                .iter()
                .all(|entry| matches!(entry.state, WILD_GRASS | FERN))
            && self
                .rest
                .sleep
                .is_none_or(|sleep| self.is_alive() && sleep.bed().intact(world))
            && self.kilns.iter().all(Kiln::valid)
            && self
                .brick_molds
                .windows(2)
                .all(|pair| pair[0].position < pair[1].position)
            && self.brick_molds.iter().all(|mold| {
                mold.batch.valid()
                    && world
                        .block(mold.position)
                        .is_none_or(|state| state == mold.batch.state())
            })
            && self
                .brick_dryers
                .windows(2)
                .all(|pair| pair[0].position < pair[1].position)
            && self.brick_dryers.iter().all(|dryer| dryer.valid(world))
            && self.charcoal_pits.iter().all(|pit| {
                pit.valid()
                    && world
                        .block(pit.position)
                        .is_none_or(|state| state == pit.state())
            })
            && self
                .charcoal_pits
                .windows(2)
                .all(|pair| pair[0].position < pair[1].position)
            && self.campfires.iter().all(|camp| {
                camp.valid()
                    && camp.food_valid(&self.inventory.food)
                    && world
                        .block(camp.position)
                        .is_none_or(|state| state == camp.state())
            })
            && self
                .campfires
                .windows(2)
                .all(|pair| pair[0].position < pair[1].position)
            && self
                .kilns
                .windows(2)
                .all(|pair| pair[0].center < pair[1].center)
            && self.valid_drying_ware(world)
            && self
                .drying_batches
                .windows(2)
                .all(|pair| pair[0].position < pair[1].position)
            && self.drying_batches.iter().all(|batch| {
                batch.valid()
                    && self.inventory.food.valid(batch.input())
                    && world
                        .block(batch.position)
                        .is_none_or(|state| state == crate::content::DRYING_RACK)
            })
            && self.exposed_food.iter().all(|entry| {
                self.inventory.food.valid(entry.stack)
                    && world.block(entry.position).is_none_or(|state| {
                        crate::content::placed_cup_item(state)
                            .or_else(|| crate::content::cutting_board_input(state))
                            == Some(entry.stack.item)
                    })
            })
            && self
                .exposed_food
                .windows(2)
                .all(|pair| pair[0].position < pair[1].position)
            && self.bench_work.iter().all(|work| {
                work.valid()
                    && work
                        .food_stacks()
                        .all(|stack| self.inventory.food.valid(stack))
                    && work.position.is_none_or(|at| {
                        world.block(at).is_none_or(|state| match work.station() {
                            CraftingStation::FarmTable(_) => state == crate::content::FARM_TABLE,
                            CraftingStation::Mortar(_) => state == crate::content::STONE_MORTAR,
                            station => CraftingStation::bench(at, state) == Some(station),
                        })
                    })
            })
            && self
                .bench_work
                .iter()
                .map(|work| work.position)
                .collect::<BTreeSet<_>>()
                .len()
                == self.bench_work.len()
            && self.saturation <= self.food
            && self.nutrition.valid()
            && self.wildlife.valid()
            && self.troughs.valid(world)
            && self.manure_trays.valid(world)
            && self.tanning_vats.valid(world)
            && &furnaces == furnace_blocks
            && furnaces.len() == self.furnaces.len()
            && &crops == crop_blocks
            && crops.len() == self.crops.len()
            && &bins == bin_blocks
            && self
                .bins
                .windows(2)
                .all(|pair| pair[0].position < pair[1].position)
            && self.bins.iter().all(|bin| {
                bin.valid(tick)
                    && bin
                        .preparations
                        .values()
                        .flat_map(|p| p.contents())
                        .all(|&s| self.inventory.food.valid(s))
                    && bin
                        .slots()
                        .iter()
                        .flatten()
                        .all(|&stack| self.inventory.food.valid(stack))
                    && world.block(bin.position).is_none_or(|state| {
                        state == bin.state()
                            && (!bin.is_kitchen_drawer()
                                || crate::kitchen::Kitchen::from_part(bin.position, state)
                                    .is_some_and(|table| table.intact(world)))
                    })
            })
            && self.hoppers.len() == hopper_blocks.len()
            && self
                .hoppers
                .iter()
                .map(|hopper| hopper.position)
                .eq(hopper_blocks.iter().copied())
            && self.hoppers.iter().all(Hopper::valid)
            && self
                .smelter_module
                .is_none_or(|module| module.validate().is_ok())
            && self
                .furnaces
                .iter()
                .all(|f| world.block(f.position) == Some(f.block_state()) && f.valid())
            && self.crops.iter().all(|crop| {
                crop.age <= crop.line.crop.grow_ticks()
                    && crop.growth_fraction.growth_fraction < 1000
                    && u32::from(crop.growth_fraction.growth_subunit) < SUBUNITS_PER_MILLI
                    && crop
                        .starting_fertility
                        .is_none_or(|value| value <= crate::soil::RICH)
                    && crop.moisture_samples.valid(crop.planted_at, tick)
                    && crop
                        .ripe_soil_moisture
                        .is_none_or(|moisture| moisture <= 7 && crop.harvest.is_some())
                    && crop.line.valid()
                    && crop.harvest.is_none_or(|yield_| {
                        crop.age == crop.line.crop.grow_ticks() && yield_.valid(crop.line)
                    })
                    && crop.planted_at <= tick
                    && world.block(crop.position) == Some(crop.state())
                    && offset(crop.position, -1)
                        .and_then(|below| world.block(below))
                        .is_some_and(|soil| crop.line.crop.supports_soil(soil))
            })
            && self.drops.iter().all(|drop| {
                drop.stack.valid()
                    && self.inventory.food.valid(drop.stack)
                    && (drop.wild_seed_source.is_none() || seed_source_line(drop.stack).is_some())
                    && (!drop.from_cleaning_grain || drop.stack.item == Item::Wheat)
                    && drop.flight.is_none_or(|flight| {
                        flight.valid(world) && flight.cell() == Some(drop.position)
                    })
                    && drop.landing_from.is_none_or(|point| {
                        drop.flight.is_none()
                            && projectile::valid_landing_origin(point, drop.position)
                    })
                    && world.block(drop.position).is_some()
                    && drop.lockout <= 40
                    && drop.age < DROP_LIFETIME
            })
            && self.projectiles.len() <= MAX_PROJECTILES
            && self
                .projectiles
                .iter()
                .all(|projectile| projectile.valid(world))
            && self.rules.sand.valid(world)
            && self.rules.signals.valid(world)
            && self.rules.fluid.valid(world)
            && self.rules.fire.valid(world)
            && self.vitals.valid(world)
            && (self.is_alive()
                || (self.crafting.is_empty() && self.inventory.slots().iter().all(Option::is_none)))
    }

    pub(crate) fn execute(
        &mut self,
        action: SurvivalAction,
        tick: u64,
        player: Player,
        aim_player: Player,
        world: &mut World<DenseSection>,
        (changed, sounds): (&mut BTreeSet<SectionPosition>, &mut Vec<WorldSound>),
    ) -> (Outcome, Option<BlockEdit>) {
        if !self.is_alive() && !matches!(action, SurvivalAction::CloseChest(_)) {
            return (Outcome::SurvivalMessage("Respawn before acting"), None);
        }
        if let SurvivalAction::Dining { at, command } = action {
            let result = self.dine(world, at, player, command);
            if result.is_ok() {
                changed.insert(at.split().0);
            }
            return (Outcome::SurvivalMessage(result.unwrap_or_else(|e| e)), None);
        }
        if let SurvivalAction::OpenCottonBackpack(slot) = action {
            let outcome = match self.open_portable(slot, Item::CottonBackpack) {
                Ok(id) => Outcome::CottonBackpackOpened(id),
                Err(label) => Outcome::SurvivalMessage(label),
            };
            return (outcome, None);
        }
        if let SurvivalAction::OpenSeedBag(slot) = action {
            let outcome = match self.open_portable(InventorySlot::Bag(slot), Item::SeedBag) {
                Ok(id) => Outcome::SeedBagOpened(id),
                Err(label) => Outcome::SurvivalMessage(label),
            };
            return (outcome, None);
        }
        if let SurvivalAction::UseWoodenCart { id, hitch } = action {
            let outcome = if self.target_wooden_cart(aim_player, world) != Some(id) {
                Outcome::SurvivalMessage("木车超出可操作范围")
            } else if hitch {
                Outcome::SurvivalMessage(self.carts.toggle(id).unwrap_or_else(|error| error))
            } else {
                match self.carts.open(id) {
                    Ok(()) => Outcome::WoodenCartOpened(id),
                    Err(label) => Outcome::SurvivalMessage(label),
                }
            };
            return (outcome, None);
        }
        if let SurvivalAction::OpenMealBox(slot) = action {
            let outcome = match self.open_portable(InventorySlot::Bag(slot), Item::MealBox) {
                Ok(id) => Outcome::MealBoxOpened(id),
                Err(label) => Outcome::SurvivalMessage(label),
            };
            return (outcome, None);
        }
        if let SurvivalAction::OpenGrainSack(slot) = action {
            let outcome = match self.open_portable(InventorySlot::Bag(slot), Item::GrainSack) {
                Ok(id) => Outcome::GrainSackOpened(id),
                Err(label) => Outcome::SurvivalMessage(label),
            };
            return (outcome, None);
        }
        if let SurvivalAction::ChefBookChoice(mut request) = action {
            if !self
                .crafting
                .offhand()
                .is_some_and(|stack| stack.item == Item::KitchenCookbook)
            {
                return (Outcome::SurvivalMessage("请把食谱放在副手"), None);
            }
            if request.use_prepared && request.recipe.routine_variant().is_none() {
                return (Outcome::SurvivalMessage("这道菜没有现成菜替代"), None);
            }
            request.portions = request.portions.clamp(1, 16);
            self.chef.pending_recipe = Some(request);
            return (Outcome::SurvivalMessage("菜谱已送到厨台"), None);
        }
        if let SurvivalAction::ChefPrep { at, action } = action {
            let nearby = player
                .eye()
                .into_iter()
                .zip(at.0)
                .map(|(eye, cell)| (eye - cell as f32 - 0.5).powi(2))
                .sum::<f32>()
                <= 49.0;
            let site = crate::kitchen::Fixture::at(world, at);
            if let crate::kitchen::PrepAction::Shelf(input) = action {
                if !nearby || site != Some(crate::kitchen::Fixture::AgingRack) {
                    return (Outcome::SurvivalMessage("需要靠近熟成架"), None);
                }
                let result = self.chef_prep.shelf_action(
                    at,
                    input,
                    self.chef.ensure_room(at),
                    &mut self.inventory,
                );
                let message = match result {
                    Ok(product) => {
                        if let Some(item) = product {
                            self.chef.progress.record_product_line(item);
                        }
                        ""
                    }
                    Err(reason) => reason,
                };
                return (Outcome::SurvivalMessage(message), None);
            }
            if site == Some(crate::kitchen::Fixture::AgingRack) {
                return (Outcome::SurvivalMessage("请选择熟成架上的格位"), None);
            }
            let ready_line = self
                .chef_prep
                .at(at)
                .filter(|view| {
                    view.ready
                        && matches!(
                            action,
                            crate::kitchen::PrepAction::Collect(_)
                                | crate::kitchen::PrepAction::Pickup { .. }
                        )
                })
                .map(|view| view.recipe.product());
            use crate::kitchen::{Fixture, PrepAction};
            let result = match site.filter(|_| nearby) {
                Some(f) if matches!(action, PrepAction::Operate(_)) => (|| {
                    let board = self.chef.raw_board(at);
                    if self.chef.busy(at) && board.is_none() {
                        return Err("这件厨具正在使用");
                    }
                    let mut slots = self.chef_inputs(at);
                    if let Some(stack) = board {
                        slots.push(crate::kitchen::SlotView {
                            stack,
                            portion: None,
                        });
                    }
                    let PrepAction::Operate(op) = action else {
                        unreachable!()
                    };
                    let recipe = crate::kitchen::PrepRecipe::resolve(f, op, &slots)
                        .ok_or("请核对工位上的用料")?;
                    if f == Fixture::Grill
                        && self.chef.mount(at) != Some(crate::kitchen::GrillMount::Pan)
                    {
                        return Err("请先装上煎盘");
                    }
                    recipe.check_skill(&self.chef.progress)?;
                    if let Some(s) = board {
                        self.chef_prep
                            .inputs
                            .set(at, vec![crate::kitchen::TrayIngredient::Raw(s)]);
                    }
                    let result = self.chef_prep.do_action(
                        at,
                        action,
                        f,
                        &mut self.inventory,
                        &mut self.chef.fires,
                    );
                    if board.is_some() {
                        if result.is_ok() {
                            self.chef.consume_raw_board(at);
                        } else {
                            self.chef_prep.inputs.set(at, vec![]);
                        }
                    }
                    result
                })(),
                Some(_) if self.chef.busy(at) => Err("这件厨具正在使用"),
                Some(_) if matches!(action, PrepAction::Pickup { .. }) => (|| {
                    let owner =
                        crate::kitchen::Service::local_owner(world, at).ok_or("工位连接冲突")?;
                    let room = self.chef.ensure_room(owner);
                    if room.cursor().is_some() {
                        return Err("请先放下手中的物品");
                    }
                    let (stack, _) = self
                        .chef_prep
                        .take_output(at, matches!(action, PrepAction::Pickup { right: true }))?;
                    room.hold_output(stack, at, &mut self.inventory.food);
                    Ok("")
                })(),
                Some(Fixture::Rolling) if matches!(action, PrepAction::TakeSheet) => (|| {
                    let owner =
                        crate::kitchen::Service::local_owner(world, at).ok_or("工位连接冲突")?;
                    let room = self.chef.ensure_room(owner);
                    if room.cursor().is_some() {
                        return Err("请先放下手中的物品");
                    }
                    let piece = self.chef_prep.take_sheet(at)?;
                    room.hold_sheet(piece, at, &mut self.inventory.food);
                    Ok("")
                })(
                ),
                Some(Fixture::Rolling)
                    if matches!(
                        action,
                        PrepAction::Roll { .. } | PrepAction::StoreSheets | PrepAction::CutNoodles
                    ) =>
                {
                    match action {
                        PrepAction::Roll { all } => {
                            self.chef_prep.roll(at, all, &mut self.inventory)
                        }
                        PrepAction::StoreSheets => self.chef_prep.store_sheets(
                            at,
                            world,
                            &mut self.bins,
                            &mut self.inventory.food,
                        ),
                        PrepAction::CutNoodles => crate::kitchen::PrepRecipe::HandmadeNoodles
                            .check_skill(&self.chef.progress)
                            .and_then(|()| {
                                self.chef_prep.cut_noodles(at, world, &mut self.inventory)
                            }),
                        _ => unreachable!(),
                    }
                }
                Some(_)
                    if matches!(
                        action,
                        PrepAction::Roll { .. } | PrepAction::StoreSheets | PrepAction::CutNoodles
                    ) =>
                {
                    Err("需要揉面板")
                }
                Some(_) if matches!(action, PrepAction::TakeSheet) => Err("需要揉面板"),
                Some(site) => self.chef_prep.do_action(
                    at,
                    action,
                    site,
                    &mut self.inventory,
                    &mut self.chef.fires,
                ),
                None => Err("需要靠近相应的备料设备"),
            };
            if result.is_ok()
                && let Some(item) = ready_line
            {
                self.chef.progress.record_product_line(item);
            }
            return (
                Outcome::SurvivalMessage(result.unwrap_or_else(|error| error)),
                None,
            );
        }
        if let SurvivalAction::Chef { at, action } = action {
            let access = match action {
                crate::kitchen::Action::Touch { slot, .. } => slot.at(at),
                crate::kitchen::Action::BeginPractice { at, .. }
                | crate::kitchen::Action::Place { at, .. }
                | crate::kitchen::Action::Lift { at, .. }
                | crate::kitchen::Action::ChooseSeasoning { at, .. }
                | crate::kitchen::Action::Board { at, .. }
                | crate::kitchen::Action::Work { at, .. }
                | crate::kitchen::Action::Operate { at, .. }
                | crate::kitchen::Action::LoadHeat { at, .. }
                | crate::kitchen::Action::LoadCut { at, .. }
                | crate::kitchen::Action::StartCut { at, .. }
                | crate::kitchen::Action::SelectCut { at, .. }
                | crate::kitchen::Action::TakeCut { at, .. } => at,
                _ => at,
            };
            let nearby = player
                .eye()
                .into_iter()
                .zip(access.0)
                .map(|(eye, cell)| (eye - cell as f32 - 0.5).powi(2))
                .sum::<f32>()
                <= 64.0;
            let has_counter = world
                .block(at)
                .and_then(|block| crate::kitchen::Kitchen::from_part(at, block))
                .is_some_and(|kitchen| kitchen.anchor == at && kitchen.intact(world));
            let writing = matches!(
                action,
                crate::kitchen::Action::Mark { .. } | crate::kitchen::Action::EraseMarks { .. }
            ) && self
                .crafting
                .offhand()
                .is_some_and(|v| v.item == Item::KitchenCookbook);
            if matches!(action, crate::kitchen::Action::BeginPractice { .. })
                && self.chef_prep.busy(access)
            {
                return (Outcome::SurvivalMessage("请在空闲的工位练习"), None);
            }
            let standalone =
                !has_counter && access == at && self.kitchen_owner(world, at) == Some(at);
            if standalone
                && matches!(
                    action,
                    crate::kitchen::Action::Touch {
                        slot: crate::kitchen::HandSlot::Pack(..)
                            | crate::kitchen::HandSlot::Vessel(_)
                            | crate::kitchen::HandSlot::Drawer(_),
                        ..
                    } | crate::kitchen::Action::Begin { .. }
                        | crate::kitchen::Action::BeginBatch { .. }
                        | crate::kitchen::Action::Pack { .. }
                        | crate::kitchen::Action::Unpack { .. }
                        | crate::kitchen::Action::StageMissing { .. }
                        | crate::kitchen::Action::ResumeBatch
                )
            {
                return (Outcome::SurvivalMessage("这项功能需要厨台"), None);
            }
            if !writing && (!nearby || !(has_counter || standalone)) {
                return (Outcome::SurvivalMessage("需要在可操作的厨台附近"), None);
            }
            let mut connection = self.chef_connection(world, at);
            for dev in &connection.devices {
                if connection.owner() == Some(at) {
                    self.chef.follow_device(dev.at, at);
                }
            }
            if matches!(
                action,
                crate::kitchen::Action::Touch {
                    slot: crate::kitchen::HandSlot::Inlet(..) | crate::kitchen::HandSlot::Board(_),
                    ..
                } | crate::kitchen::Action::Place { .. }
                    | crate::kitchen::Action::Board { .. }
                    | crate::kitchen::Action::Work { .. }
                    | crate::kitchen::Action::Begin { .. }
                    | crate::kitchen::Action::BeginBatch { .. }
                    | crate::kitchen::Action::ResumeBatch
                    | crate::kitchen::Action::Collect
            ) {
                connection
                    .devices
                    .retain(|device| !self.chef_prep.busy(device.at));
            }
            let spices = connection.spice_position(world).and_then(|pos| {
                self.output_bin(pos)
                    .and_then(|b| b.spice_shelves())
                    .map(|state| (pos, state))
            });
            let message = self
                .chef
                .apply(
                    at,
                    action,
                    &connection,
                    world,
                    &mut self.inventory,
                    &mut self.bins,
                    if matches!(
                        action,
                        crate::kitchen::Action::Touch {
                            slot: crate::kitchen::HandSlot::Pack(..),
                            ..
                        } | crate::kitchen::Action::Pack { .. }
                            | crate::kitchen::Action::Unpack { .. }
                            | crate::kitchen::Action::Begin {
                                mode: crate::kitchen::Mode::Challenge,
                                ..
                            }
                    ) {
                        &mut self.chef_prep.challenge
                    } else {
                        &mut self.chef_prep.inputs
                    },
                    tick,
                )
                .unwrap_or_else(|error| error);
            if standalone {
                self.chef.return_local_vessels(at, &mut self.inventory);
            }
            if let Some((pos, old)) = spices
                && self.output_bin(pos).and_then(|b| b.spice_shelves()) != Some(old)
            {
                changed.insert(pos.split().0);
            }
            return (Outcome::SurvivalMessage(message), None);
        }
        if let SurvivalAction::OpenChest(at) = action {
            let Some(hit) = aim_player
                .aim(world, Some(self))
                .filter(|hit| hit.block == at)
            else {
                return (Outcome::SurvivalMessage("Chest is outside reach"), None);
            };
            let index = match self.bins.binary_search_by_key(&at, |bin| bin.position) {
                Ok(index) => index,
                Err(index) if world.block(at) == Some(crate::content::CERAMIC_JAR) => {
                    self.bins.insert(index, OutputBin::ceramic_jar(at));
                    index
                }
                Err(_) => return (Outcome::SurvivalMessage("Chest is unavailable"), None),
            };
            if self.bins[index].is_kitchen_drawer()
                && crate::kitchen::Kitchen::station(world, hit)
                    != Some(CraftingStation::KitchenDrawer(at))
            {
                return (
                    Outcome::SurvivalMessage("Aim at the front of the kitchen drawer"),
                    None,
                );
            }
            if self.bins[index].requires_chef_front()
                && crate::kitchen::Fixture::decode(self.bins[index].state())
                    .is_none_or(|(_, facing)| hit.face != facing.front())
            {
                return (Outcome::SurvivalMessage("从厨柜或架子的正面打开"), None);
            }
            let outcome = match self.bins[index].set_lid(true, tick, world) {
                Ok(opened) => {
                    if opened {
                        if self.bins[index].toggles_block_state() {
                            let state = self.bins[index].state();
                            self.rules.apply(
                                world,
                                changed,
                                &[BlockEdit {
                                    position: at,
                                    state,
                                }],
                            );
                        }
                        if self.bins[index].uses_chest_sound() {
                            sounds.push(WorldSound {
                                position: at,
                                cue: SoundCue::Chest { open: true },
                            });
                        }
                    }
                    if self.bins[index].is_cellar_shelf()
                        && self.crafting.is_stone_age()
                        && matches!(
                            world.cellar_survey(at),
                            crate::cellar::Survey::Formed { .. }
                        )
                    {
                        self.stone_age_progress.first_cellar_shelf.get_or_insert(at);
                    }
                    Outcome::ChestOpened(at)
                }
                Err(label) => Outcome::SurvivalMessage(label),
            };
            return (outcome, None);
        }
        let record_slot = match action {
            SurvivalAction::RecordResearch { main_slot } => Some(main_slot),
            SurvivalAction::Load(slot)
                if self.research_enabled()
                    && self
                        .held(HeldSlot::Bag(slot))
                        .is_some_and(|stack| stack.item == Item::PaperAndPen) =>
            {
                Some(slot)
            }
            _ => None,
        };
        if let Some(slot) = record_slot {
            let message = match self.observation_preview(world, aim_player, slot) {
                Some(preview) if preview.recorded => "已记录",
                Some(preview) => {
                    self.farm_research.record(preview.observation);
                    self.stone_age_progress.first_farm_note = true;
                    "已记录观察，请带材料到农作台"
                }
                None => "",
            };
            return (Outcome::SurvivalMessage(message), None);
        }
        let held = match action {
            SurvivalAction::Place(slot) => Some((HeldSlot::Bag(slot), HeldUse::Place)),
            SurvivalAction::Load(slot) => Some((HeldSlot::Bag(slot), HeldUse::Interact)),
            SurvivalAction::Till(slot) => Some((HeldSlot::Bag(slot), HeldUse::Till)),
            SurvivalAction::Sow(slot) => Some((HeldSlot::Bag(slot), HeldUse::Sow)),
            SurvivalAction::Eat(slot) => Some((HeldSlot::Bag(slot), HeldUse::Eat)),
            SurvivalAction::DiscardWater(slot) => {
                Some((HeldSlot::Bag(slot), HeldUse::DiscardWater))
            }
            SurvivalAction::UseOffhand(kind) => Some((HeldSlot::Offhand, kind)),
            _ => None,
        };
        if let Some((slot, kind)) = held {
            if kind == HeldUse::Interact
                && player.crouched
                && self
                    .held(slot)
                    .is_some_and(|stack| stack.item == Item::StoneScythe)
            {
                self.scythe_bundles = !self.scythe_bundles;
                return (
                    Outcome::SurvivalMessage(if self.scythe_bundles {
                        "连秆打捆"
                    } else {
                        "留茬收割"
                    }),
                    None,
                );
            }
            let aim = (kind != HeldUse::Eat)
                .then(|| aim_player.aim(world, Some(self)))
                .flatten();
            let water_equipment = aim
                .and_then(|hit| world.block(hit.block))
                .is_some_and(|state| {
                    state == crate::content::COMPOST_BIN
                        || crate::lamp::is_lamp(state)
                        || crate::farmstead::mixing::mixer_facing(state).is_some()
                        || crate::farmstead::irrigation::toggled_valve(state).is_some()
                });
            let result = if kind == HeldUse::Interact
                && self.crafting.is_stone_age()
                && let Some(fruit) = aim_player.hanging_apple(world, self, tick)
            {
                self.fruit_picked
                    .retain(|&(_, picked)| tick.saturating_sub(picked) < WORLD_DAY_TICKS);
                self.fruit_picked.push((fruit.block, tick));
                self.spawn_drop(
                    fruit
                        .block
                        .checked_offset([0, -1, 0])
                        .unwrap_or(fruit.block),
                    Stack::new(Item::Apple, 1),
                    10,
                );
                Ok("已摘下苹果，可拾取")
            } else if kind == HeldUse::DiscardWater {
                self.discard_water(slot, aim, world, changed)
            } else if kind == HeldUse::Eat {
                let drink = self.held(slot).is_some_and(Stack::is_sipped);
                self.eat(slot, tick).inspect(|_| {
                    sounds.push(WorldSound {
                        position: BlockPosition(player.feet.map(|x| x.floor() as i32)),
                        cue: if drink {
                            SoundCue::Drink
                        } else {
                            SoundCue::Burp
                        },
                    });
                })
            } else if kind == HeldUse::Interact
                && self.held(slot).is_some_and(|stack| {
                    stack.item == Item::WoodenBucket
                        && stack.bucket_water() < crate::husbandry::CAPACITY
                })
                && let Some(position) = aim_player.water_target(world, Some(self))
            {
                let source = if world.block(position) == Some(SPRING) {
                    Some(position)
                } else {
                    aim_player.water_source_target(world, Some(self))
                };
                source
                    .ok_or("木提桶需要从空旷的水源格取水")
                    .and_then(|source| {
                        self.fill_wooden_bucket(slot, source, world, changed)
                            .inspect(|_| {
                                sounds.push(WorldSound {
                                    position: source,
                                    cue: SoundCue::FillCup,
                                });
                            })
                    })
            } else if kind == HeldUse::Interact
                && self
                    .held(slot)
                    .is_some_and(|stack| stack.item.is_waterskin())
                && let Some(position) = aim_player.water_target(world, Some(self))
            {
                self.collect_living_water(world, changed, position, |mode| {
                    mode.fill_waterskin(slot)
                })
                .inspect(|_| {
                    sounds.push(WorldSound {
                        position,
                        cue: SoundCue::FillCup,
                    });
                })
            } else if kind == HeldUse::Interact
                && self
                    .held(slot)
                    .is_some_and(|stack| matches!(stack.item, Item::Cup | Item::GlassCup))
                && let Some(position) = aim_player.water_target(world, Some(self))
            {
                self.collect_living_water(world, changed, position, |mode| mode.fill_cup(slot))
                    .inspect(|_| {
                        sounds.push(WorldSound {
                            position,
                            cue: SoundCue::FillCup,
                        })
                    })
            } else if kind == HeldUse::Interact
                && self.crafting.is_stone_age()
                && self.held(slot).is_none()
                && !water_equipment
                && let Some(position) = aim_player.water_target(world, Some(self))
            {
                if !aim_player.grounded(world) || aim_player.feet_fluid(world).is_some() {
                    Err("Stand on dry ground to drink")
                } else if !self.can_consume(Item::WaterCup) {
                    Err("Water meter is full")
                } else {
                    self.collect_living_water(world, changed, position, |mode| {
                        mode.nutrition
                            .consume(nutrition::profile(Item::WaterCup).expect("water profile"));
                        mode.raw_drink(tick);
                        Ok("Water drunk from shore")
                    })
                    .inspect(|_| {
                        sounds.push(WorldSound {
                            position: BlockPosition(player.feet.map(|x| x.floor() as i32)),
                            cue: SoundCue::Drink,
                        });
                    })
                }
            } else if let Some(hit) = aim {
                match kind {
                    HeldUse::Place
                        if self
                            .held(slot)
                            .is_some_and(|stack| stack.item == Item::WoodenCart) =>
                    {
                        self.carts.place(player, hit, world).map(|at| {
                            Stack::take_from(self.held_mut(slot), 1);
                            self.stone_age_progress.first_cart_placed.get_or_insert(at);
                            "木车已放置"
                        })
                    }
                    HeldUse::Place => {
                        return match self.place(slot, hit, player, tick, world, changed) {
                            Ok(edit) => {
                                let label = if edit.state == LAVA_SOURCE {
                                    sounds.push(WorldSound {
                                        position: edit.position,
                                        cue: SoundCue::PourLava,
                                    });
                                    "Lava poured"
                                } else {
                                    "Block placed"
                                };
                                (Outcome::SurvivalMessage(label), Some(edit))
                            }
                            Err(label) => (Outcome::SurvivalMessage(label), None),
                        };
                    }
                    HeldUse::Interact
                        if world.block(hit.block) == Some(crate::content::CHARCOAL_LIT)
                            && self
                                .held(slot)
                                .is_some_and(|stack| stack.item == Item::Dirt)
                            && player.overlaps(hit.block) =>
                    {
                        Err("Step out before covering the charcoal pit")
                    }
                    HeldUse::Interact
                        if let Some(gate) =
                            world.block(hit.block).and_then(crate::fence::Gate::at) =>
                    {
                        self.toggle_fence_gate(hit.block, gate, player, tick, world, changed)
                    }
                    HeldUse::Interact
                        if aim_player.crouched
                            && self.held(slot).is_none()
                            && world
                                .block(hit.block)
                                .and_then(crate::farmstead::irrigation::toggled_valve)
                                .is_some() =>
                    {
                        Ok(match self.mixing.cycle_ratio(hit.block) {
                            5 => "支路母液比例 5%",
                            10 => "支路母液比例 10%",
                            20 => "支路母液比例 20%",
                            _ => "支路清水供给",
                        })
                    }
                    HeldUse::Interact
                        if self.crafting.is_stone_age()
                            && let Some(state) = world.block(hit.block)
                            && crate::content::wooden_press_filter(state).is_some()
                            && (self
                                .held(slot)
                                .is_some_and(|stack| stack.item == Item::FilterCloth)
                                || player.crouched && self.held(slot).is_none()) =>
                    {
                        self.change_press_filter(slot, hit.block, state, world, changed)
                    }
                    HeldUse::Interact
                        if aim_player.crouched
                            && self.held(slot).is_none()
                            && world
                                .block(hit.block)
                                .and_then(crate::farmstead::mixing::mixer_facing)
                                .is_some() =>
                    {
                        self.mixing
                            .mixer_mut(hit.block)
                            .ok_or("搅拌机尚未安装")
                            .and_then(|mixer| mixer.cycle_order())
                            .map(|order| order.label())
                    }
                    HeldUse::Interact => {
                        let striker = self
                            .held(slot)
                            .is_some_and(|stack| stack.item == Item::Igniter);
                        let start = sounds.len();
                        let outcome = self.interact(slot, hit, tick, world, changed, sounds);
                        if striker
                            && self.crafting.is_stone_age()
                            && outcome.is_ok()
                            && let Some(ignition) = sounds[start..]
                                .iter()
                                .find(|sound| sound.cue == SoundCue::Ignite)
                        {
                            self.stone_age_progress
                                .first_flint_ignition
                                .get_or_insert(ignition.position);
                        }
                        outcome
                    }
                    HeldUse::Till => self.till(slot, hit.block, world, changed).inspect(|_| {
                        sounds.push(WorldSound {
                            position: hit.block,
                            cue: SoundCue::Till,
                        });
                    }),
                    HeldUse::Sow => {
                        if player.crouched
                            && self.crafting.is_stone_age()
                            && self
                                .held(slot)
                                .is_some_and(|stack| stack.item == Item::Seeds)
                        {
                            let soil = if world
                                .block(hit.block)
                                .is_some_and(crate::is_cultivated_crop)
                            {
                                offset(hit.block, -1).unwrap_or(hit.block)
                            } else {
                                hit.block
                            };
                            return match self.sweep_sow(slot, soil, tick, world, changed) {
                                Ok(edit) => {
                                    (Outcome::SurvivalMessage("已扫播可用田格"), Some(edit))
                                }
                                Err(label) => (Outcome::SurvivalMessage(label), None),
                            };
                        }
                        return match self.sow(slot, hit.block, tick, world, changed) {
                            Ok(edit) => (Outcome::SurvivalMessage("Seeds planted"), Some(edit)),
                            Err(label) => (Outcome::SurvivalMessage(label), None),
                        };
                    }
                    HeldUse::Eat | HeldUse::DiscardWater => unreachable!(),
                }
            } else {
                Err("No target within reach")
            };
            return (
                Outcome::SurvivalMessage(result.unwrap_or_else(|label| label)),
                None,
            );
        }
        if let SurvivalAction::PassHandbookTask(task) = action {
            if self.crafting.is_stone_age() && self.catalog_cheats_enabled {
                let progress = &mut self.stone_age_progress;
                match task {
                    HandbookTask::Stone(task) if StoneAgeTask::ALL.contains(&task) => {
                        progress.passed_stone_tasks |= task.bit();
                    }
                    HandbookTask::Farming(task) if progress.complete() => {
                        progress.passed_farming_tasks.insert(task);
                    }
                    _ => return (Outcome::SurvivalMessage("当前任务未开放"), None),
                }
                return (Outcome::SurvivalMessage("已通过任务"), None);
            }
            return (Outcome::SurvivalMessage("需要开启作弊模式"), None);
        }
        if action == SurvivalAction::ConfirmFarmResearchGuide {
            let progress = &mut self.stone_age_progress;
            if self.crafting.is_stone_age()
                && progress.complete()
                && progress.farming_task_achieved(FarmingTask::ResearchDesk)
                && progress.farming_task_achieved(FarmingTask::Paper)
            {
                progress.record_farming(FarmingTask::Research);
            }
            return (Outcome::SurvivalMessage(""), None);
        }
        if matches!(
            action,
            SurvivalAction::ToggleTaskFavorite(_) | SurvivalAction::ReadIntro(_)
        ) {
            if !self.crafting.is_stone_age() {
                return (
                    Outcome::SurvivalMessage("The Stone Age handbook is not active"),
                    None,
                );
            }
            match action {
                SurvivalAction::ToggleTaskFavorite(task) => {
                    self.stone_age_progress.favorites ^= task.bit();
                }
                SurvivalAction::ReadIntro(topic) => {
                    self.stone_age_progress.intro_read |= topic.bit();
                }
                _ => unreachable!(),
            }
            return (Outcome::SurvivalMessage(""), None);
        }
        let result = match action {
            SurvivalAction::LoadWoodenCart(id) => self.load_parked_cart(id, player),
            SurvivalAction::StartResearch { desk, project } => {
                self.start_research(desk, project, aim_player, tick, world)
            }
            SurvivalAction::Inventory { station, action } => {
                let bench = station.bench_position();
                if let Some(at) = bench
                    && (world
                        .block(at)
                        .and_then(|state| CraftingStation::bench(at, state))
                        != Some(station)
                        || player
                            .aim(world, Some(self))
                            .is_none_or(|hit| match station {
                                CraftingStation::TimberMachine(_) => {
                                    crate::farmstead::timber::controller_at(world, hit.block)
                                        != Some(at)
                                }
                                CraftingStation::BreedingTable(_) => {
                                    breeding::controller_at(world, hit.block) != Some(at)
                                }
                                CraftingStation::Kitchen(_) => {
                                    crate::kitchen::Kitchen::station(world, hit) != Some(station)
                                }
                                _ => hit.block != at,
                            }))
                {
                    Err("Workbench is outside reach")
                } else if self.crafting.is_stone_age()
                    && (bench.is_some() || station == CraftingStation::Player)
                {
                    let at = bench.unwrap_or_else(|| {
                        BlockPosition(player.feet.map(|value| value.floor() as i32))
                    });
                    self.workbench_action(station, at, action)
                } else if let CraftingStation::SeedBag(id) = station {
                    self.seed_bag_action(id, action)
                } else if let CraftingStation::MealBox(id) = station {
                    self.meal_box_action(id, action)
                } else if let CraftingStation::CottonBackpack(id) = station {
                    self.backpack_action(id, action)
                } else if let CraftingStation::GrainSack(id) = station {
                    self.grain_sack_action(id, action)
                } else if let CraftingStation::WoodenCart(id) = station {
                    let Some(cart) = self.carts.opened(id, player) else {
                        return (Outcome::SurvivalMessage("木车未打开或不在附近"), None);
                    };
                    let before = cart.load_count();
                    let storage = FoodStorage::Air(cart.cell());
                    self.crafting
                        .apply_at(
                            &mut self.inventory,
                            Some(cart.cargo_mut()),
                            station,
                            action,
                            storage,
                        )
                        .map(|()| {
                            if cart.record_loading(before) {
                                self.stone_age_progress
                                    .first_cart_hauled
                                    .get_or_insert(cart.cell());
                            }
                            ""
                        })
                } else if let Some(at) = station.storage_position() {
                    let chest = self.bins.binary_search_by_key(&at, |bin| bin.position).ok();
                    if let Some(index) = chest
                        && self.bins[index].lid_is_open()
                        && self.bins[index].station() == station
                        && player
                            .eye()
                            .into_iter()
                            .zip(at.0)
                            .map(|(eye, cell)| {
                                let start = cell as f32;
                                (eye - eye.clamp(start, start + 1.0)).powi(2)
                            })
                            .sum::<f32>()
                            <= 36.0
                    {
                        let bin = &mut self.bins[index];
                        let storage = if bin.is_cellar_shelf() {
                            cellar_storage(world, at)
                        } else {
                            bin.stored_food()
                        };
                        let old_spices = bin.spice_shelves();
                        let grain_store = bin.is_grain_cabinet() || bin.is_large_grain_jar();
                        let before = (bin.is_ceramic_jar()
                            || (grain_store
                                && self.stone_age_progress.first_grain_storage.is_none())
                            || (bin.is_large_grain_jar()
                                && self.stone_age_progress.first_grain_jar_storage.is_none()))
                        .then(|| bin.slots().to_vec());
                        let result = CraftingInventory::with_container_rules(
                            station,
                            bin.reserved_slots(),
                            |rules| {
                                self.crafting.apply_with_rules(
                                    &mut self.inventory,
                                    Some(bin.slots_mut()),
                                    station,
                                    action,
                                    storage,
                                    rules,
                                )
                            },
                        )
                        .map(|()| {
                            if bin.spice_shelves() != old_spices {
                                changed.insert(at.split().0);
                            }
                            if bin.is_cellar_shelf()
                                && bin
                                    .slots()
                                    .iter()
                                    .flatten()
                                    .any(|item| item.food_batch().is_some())
                            {
                                self.inventory.food.note_shelf();
                            }
                            if matches!(storage, FoodStorage::Cellar(_))
                                && bin
                                    .slots()
                                    .iter()
                                    .flatten()
                                    .any(|item| item.food_batch().is_some())
                            {
                                self.stone_age_progress.first_cellar_food.get_or_insert(at);
                            }
                            if let Some(before) = before
                                && before.into_iter().zip(bin.slots()).any(|(old, new)| {
                                    new.is_some_and(|item| {
                                        (!bin.is_ceramic_jar()
                                            || crate::grain_sack::accepts(item.item))
                                            && old.is_none_or(|old| {
                                                !old.can_merge(item) || item.count > old.count
                                            })
                                    })
                                })
                            {
                                if bin.is_ceramic_jar() {
                                    self.stone_age_progress.record(StoneAgeTask::JarWater);
                                    return "";
                                }
                                self.stone_age_progress
                                    .first_grain_storage
                                    .get_or_insert(at);
                                if bin.is_large_grain_jar() {
                                    self.stone_age_progress
                                        .first_grain_jar_storage
                                        .get_or_insert(at);
                                }
                            }
                            ""
                        });
                        if grain_store && result.is_ok() {
                            self.record_field_storage();
                        }
                        result
                    } else {
                        Err("Chest is outside reach or closed")
                    }
                } else if let CraftingStation::Kiln(at) = station {
                    self.kiln_inventory(at, action, player, world)
                } else if let CraftingStation::Furnace(at) = station {
                    if player
                        .aim(world, Some(self))
                        .is_none_or(|hit| hit.block != at)
                    {
                        Err("Furnace is outside reach")
                    } else if let Ok(index) = self
                        .furnaces
                        .binary_search_by_key(&at, |furnace| furnace.position)
                    {
                        let furnace = &mut self.furnaces[index];
                        let mut slots = furnace.slots();
                        self.crafting
                            .apply(&mut self.inventory, Some(&mut slots), station, action)
                            .map(|()| {
                                furnace.update_slots(slots);
                                ""
                            })
                    } else {
                        Err("Furnace is unavailable")
                    }
                } else {
                    self.crafting
                        .apply(&mut self.inventory, None, station, action)
                        .map(|()| "")
                }
            }
            SurvivalAction::CloseInventory | SurvivalAction::CloseChest(_) => {
                self.carts.close();
                if let SurvivalAction::CloseChest(at) = action
                    && let Ok(index) = self.bins.binary_search_by_key(&at, |bin| bin.position)
                    && self.bins[index].set_lid(false, tick, world) == Ok(true)
                {
                    if self.bins[index].toggles_block_state() {
                        let state = self.bins[index].state();
                        self.rules.apply(
                            world,
                            changed,
                            &[BlockEdit {
                                position: at,
                                state,
                            }],
                        );
                    }
                    if self.bins[index].uses_chest_sound() {
                        sounds.push(WorldSound {
                            position: at,
                            cue: SoundCue::Chest { open: false },
                        });
                    }
                }
                let at = BlockPosition(player.feet.map(|value| value.floor() as i32));
                for stack in self.crafting.take_inputs() {
                    let left = self.inventory.deposit(stack);
                    if left != 0 {
                        self.spawn_drop(at, stack.food_suffix(stack.count - left), 20);
                    }
                }
                Ok("")
            }
            SurvivalAction::PackWoodenCart(id) => {
                if self.target_wooden_cart(aim_player, world) != Some(id) {
                    Err("木车超出可操作范围")
                } else if let Err(error) = self.carts.can_pack(id) {
                    Err(error)
                } else if self.inventory.deposit(Stack::new(Item::WoodenCart, 1)) != 0 {
                    Err("背包已满")
                } else {
                    self.carts.remove(id);
                    Ok("已收回木车")
                }
            }
            SurvivalAction::UseCarriedJar(slot) => self.transfer_waterskin_cup(slot),
            SurvivalAction::Craft(_) if self.crafting.is_stone_age() => {
                Err("Use the inventory grid or a carved workbench")
            }
            SurvivalAction::Craft(index) => {
                recipe_by_id(index)
                    .ok_or("No such recipe")
                    .and_then(|recipe| {
                        self.inventory.craft(recipe)?;
                        Ok(recipe.result.item.label())
                    })
            }
            SurvivalAction::Drop(slot) => self.drop_selected(slot, false, player, world),
            SurvivalAction::DropStack(slot) => self.drop_selected(slot, true, player, world),
            SurvivalAction::ThrowStone(slot) => self.throw_stone(slot, player, world),
            SurvivalAction::StrikeAnimal(id) | SurvivalAction::StrikeAnimalWith { id, .. } => {
                self.strike_animal(aim_player, world, id, tick, sounds)
            }
            SurvivalAction::UseAnimal { id, slot } => {
                self.use_animal(aim_player, world, id, slot, tick, sounds)
            }
            SurvivalAction::SetSmelterModule(module) => self.set_smelter_module(module),
            SurvivalAction::TakeKitchenTool { at, item } => {
                if aim_player
                    .aim(world, Some(self))
                    .and_then(|hit| self.kitchen_tool_at(world, hit.block))
                    == Some((at, item))
                {
                    self.take_kitchen_tool(world, changed, at, item)
                } else {
                    Err("请重新对准要取下的厨具")
                }
            }
            SurvivalAction::CampfireShortcut(slot) => {
                self.campfire_shortcut(slot, aim_player, world, changed, sounds)
            }
            SurvivalAction::RetrieveCampFuel(at) => {
                if aim_player
                    .aim(world, Some(self))
                    .is_some_and(|hit| hit.block == at)
                {
                    self.retrieve_camp_fuel(at, world, changed)
                } else {
                    Err("Campfire is outside reach")
                }
            }
            SurvivalAction::MineTarget {
                slot,
                position,
                state,
            } => {
                if aim_player
                    .aim(world, Some(self))
                    .is_some_and(|hit| hit.block == position)
                    && world.block(position) == Some(state)
                {
                    self.mine(slot, position, tick, world, changed)
                } else {
                    Err("Mining target changed")
                }
            }
            _ => match aim_player.aim(world, Some(self)) {
                Some(hit) => match action {
                    SurvivalAction::Mine(slot) => self.mine(slot, hit.block, tick, world, changed),
                    SurvivalAction::Collect => self.collect(hit.block),
                    SurvivalAction::ToggleFurnaceStrategy => self.toggle_furnace(hit.block),
                    SurvivalAction::DeployModuleSmelter => self.deploy_smelter(
                        hit.block.checked_offset(hit.face),
                        player,
                        world,
                        changed,
                    ),
                    _ => unreachable!(),
                },
                None => Err("No target within reach"),
            },
        };
        (
            Outcome::SurvivalMessage(result.unwrap_or_else(|label| label)),
            None,
        )
    }

    pub(crate) fn control(
        &mut self,
        action: ControlAction,
        player: Player,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        match action {
            ControlAction::ToggleFurnaceStrategy(position) => self.toggle_furnace(position),
            ControlAction::ToggleSignalSwitch(position) => {
                let state = world
                    .block(position)
                    .and_then(toggle_switch)
                    .ok_or("No signal switch at target")?;
                Ok(self.apply_signal_switch(position, state, world, changed))
            }
            ControlAction::SetSmelterModule(module) => self.set_smelter_module(module),
            ControlAction::DeployModuleSmelter(position) => {
                self.deploy_smelter(Some(position), player, world, changed)
            }
            ControlAction::EditTerrain(edit) => self.edit_terrain(edit, player, world, changed),
            ControlAction::GiveDirectItem { item, count } => {
                if !(1..=64).contains(&count)
                    || !catalog_items().any(|(_, entry)| entry == Some(item))
                {
                    return Err("Invalid direct item or quantity");
                }
                self.receive_items(Stack::new(item, count))
            }
            ControlAction::GiveCatalogItem {
                item,
                count,
                remaining_durability,
            } => {
                if !self.is_alive() || !(1..=64).contains(&count) {
                    return Err("Invalid player or quantity");
                }
                let unit = Stack::catalog_item(item, remaining_durability)
                    .ok_or("Invalid remaining durability")?;
                self.receive_items(unit.with_count(count))
            }
            ControlAction::SetSparseTrees(_) => Err("Terrain command requires the world host"),
            ControlAction::SetWaterFeed { .. }
            | ControlAction::SetWaterOutlet { .. }
            | ControlAction::PourFiniteLava { .. } => Err("Water command requires the world host"),
            ControlAction::SetBinLids { .. } => Err("Bin command requires the world host"),
            ControlAction::SetStatusPreview(_) => Err("Status command requires the world clock"),
        }
    }

    fn receive_items(&mut self, stack: Stack) -> Result<&'static str, &'static str> {
        let mut trial = self.inventory.clone();
        if trial.deposit(stack) != 0 {
            return Err("Inventory is full");
        }
        self.inventory = trial;
        Ok(stack.item.label())
    }

    fn edit_terrain(
        &mut self,
        edit: TerrainEdit,
        player: Player,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        let position = match edit {
            TerrainEdit::Set(edit) => edit.position,
            TerrainEdit::Harvest(position) => position,
        };
        let state = world
            .block(position)
            .ok_or("Terrain target is outside resident terrain")?;
        let terrain = |block| {
            matches!(
                block,
                AIR | STONE
                    | COBBLESTONE
                    | OBSIDIAN
                    | DIRT
                    | GRASS
                    | SAND
                    | SPRING
                    | LAVA_SOURCE
                    | FIRE
                    | PLANKS
            )
        };
        if !terrain(state) && !is_flow(state) {
            return Err("Terrain edits require an unmanaged block");
        }
        match edit {
            TerrainEdit::Set(edit)
                if terrain(edit.state)
                    && world.accepts_terrain_edit(edit)
                    && edit.state != state
                    && !(is_solid(edit.state) && player.overlaps(position)) =>
            {
                self.rules.apply(world, changed, &[edit]);
                Ok("Terrain edited")
            }
            TerrainEdit::Set(_) => Err("Terrain placement rejected"),
            TerrainEdit::Harvest(_) => self.harvest(position, state, world, changed),
        }
    }

    fn apply_signal_switch(
        &mut self,
        position: BlockPosition,
        state: BlockState,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> &'static str {
        self.rules
            .apply(world, changed, &[BlockEdit { position, state }]);
        if state == SIGNAL_SWITCH_ON {
            "Signal enabled"
        } else {
            "Signal disabled"
        }
    }

    fn toggle_furnace(&mut self, position: BlockPosition) -> Result<&'static str, &'static str> {
        self.furnaces
            .iter_mut()
            .find(|furnace| furnace.position == position)
            .ok_or("No native furnace at target")
            .and_then(Furnace::toggle_strategy)
    }

    fn set_smelter_module(
        &mut self,
        module: Option<SmelterModule>,
    ) -> Result<&'static str, &'static str> {
        if let Some(definition) = module {
            definition.validate()?;
        }
        self.smelter_module = module;
        Ok(if module.is_some() {
            "Smelter module active"
        } else {
            "Smelter module unloaded"
        })
    }

    fn deploy_smelter(
        &mut self,
        target: Option<BlockPosition>,
        player: Player,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        if self.smelter_module.is_none() {
            return Err("Load the smelter module first");
        }
        let position = target.ok_or("World boundary")?;
        if player.overlaps(position) || world.block(position) != Some(AIR) {
            return Err("Placement blocked");
        }
        let furnace = Furnace::new(position, true);
        self.rules.apply(
            world,
            changed,
            &[BlockEdit {
                position,
                state: furnace.block_state(),
            }],
        );
        self.insert_furnace(furnace);
        Ok("Module smelter placed")
    }

    pub fn mining_permission(
        &self,
        block: BlockPosition,
        state: BlockState,
        held: Option<Item>,
    ) -> Result<(), &'static str> {
        if state == COAL_ORE && self.crafting.is_stone_age() {
            return Err("煤层暂时只能勘察，可用石路标标记露头");
        }
        let demo_starter_stone = state == STONE && !self.crafting.is_stone_age();
        if !demo_starter_stone
            && matches!(
                state,
                STONE
                    | COBBLESTONE
                    | ANDESITE
                    | TUFF
                    | COAL_ORE
                    | crate::content::LIMESTONE
                    | crate::content::MORTARED_BRICKS
                    | crate::content::ROUGH_MASONRY
                    | FURNACE
                    | MODULE_SMELTER
                    | STONE_BOUND_CHEST
                    | HOPPER
            )
            && held != Some(Item::StonePick)
        {
            return Err("Select a pickaxe");
        }
        if matches!(state, IRON_ORE | crate::content::NATIVE_COPPER_ORE)
            && held != Some(Item::StonePick)
        {
            return Err("Select a stone pickaxe");
        }
        if self.crafting.is_stone_age()
            && crate::content::log_item(state).is_some()
            && !matches!(held, Some(Item::CrudeStoneTool | Item::StoneAxe))
        {
            return Err("Select a small stone tool or stone axe");
        }
        if offset(block, 1).is_some_and(|above| self.campfire_index(above).is_ok()) {
            return Err("Take down the campfire before removing its support");
        }
        if let Ok(index) = self.campfire_index(block) {
            return if crate::content::lit_campfire(state) {
                Ok(())
            } else {
                self.campfires[index].take_down().map(|_| ())
            };
        }
        if let Ok(index) = self.charcoal_index(block) {
            return self.charcoal_pits[index].check_take_down();
        }
        if crate::content::large_kiln_core(state).is_some()
            && self
                .kilns
                .iter()
                .any(|kiln| kiln.center == block && !kiln.can_take_down())
        {
            return Err("等大陶窑冷却后再拆炉门");
        }
        if self.dryer_at(block).is_some_and(|oven| !oven.cool()) {
            return Err("等烘干炉冷却后再拆炉芯");
        }
        if state == FIRE
            || crate::kitchen::is_kitchen(state)
            || Bed::from_part(block, state).is_some()
            || (self.crafting.is_stone_age() && is_leaves(state))
        {
            return Ok(());
        }
        static BASE: std::sync::OnceLock<Vec<Result<(), &'static str>>> =
            std::sync::OnceLock::new();
        BASE.get_or_init(|| {
            (0..=crate::content::LAST_BLOCK)
                .map(|state| drops_for(state).map(|_| ()))
                .collect()
        })
        .get(state as usize)
        .copied()
        .unwrap_or(Err("No harvestable block"))
    }

    fn mining_block_count(
        &self,
        world: &World<DenseSection>,
        base: BlockPosition,
        state: BlockState,
        tool: Option<Stack>,
    ) -> Result<u16, &'static str> {
        let held = tool.map(|stack| stack.item);
        self.mining_permission(base, state, held)?;
        if !self.crafting.is_stone_age()
            || held != Some(Item::StoneAxe)
            || !crate::content::log_item(state).is_some_and(Item::is_raw_log)
            || self.placed_logs.contains(&base)
            || !offset(base, -1)
                .and_then(|soil| world.block(soil))
                .is_some_and(plantable_soil)
        {
            return Ok(1);
        }

        let mut top = base;
        let mut blocks = 1;
        // Natural and planted trees currently have one vertical trunk. The canopy
        // can overlap neighboring trees, so it does not identify trunk ownership.
        while blocks < crate::terrain::vegetation::MAX_TRUNK_HEIGHT {
            let above = offset(top, 1).ok_or("Tree is too high")?;
            match world.sample(above) {
                crate::BlockSample::Resident(log)
                    if log == state && !self.placed_logs.contains(&above) =>
                {
                    top = above;
                    blocks += 1;
                }
                crate::BlockSample::Unresident => return Err("Wait for the tree to load"),
                _ => break,
            }
        }
        self.mining_permission(top, state, held)?;
        if tool.and_then(Stack::remaining_durability).unwrap_or(0) < blocks {
            return Err("The stone axe needs enough durability for the trunk");
        }
        Ok(blocks)
    }

    fn mine(
        &mut self,
        slot: usize,
        block: BlockPosition,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        let state = world.block(block).ok_or("No target within reach")?;
        if self
            .output_bin(block)
            .is_some_and(|b| !b.preparations.is_empty())
        {
            return Err("请先用完或清理厨房半成品");
        }
        self.check_kitchen_support(world, block, state)?;
        let tool = self.inventory.held(slot);
        let held = tool.map(|stack| stack.item);
        if self.crafting.is_stone_age()
            && held == Some(Item::StoneScythe)
            && is_cultivated_crop(state)
        {
            let cut = self.scythe_cut(state)?;
            return self.reap_crops(HeldSlot::Bag(slot), block, cut, tick, world, changed);
        }
        let blocks = self.mining_block_count(world, block, state, tool)?;
        let removed_tip = (self.crafting.is_stone_age()
            && crate::content::log_item(state).is_some_and(Item::is_raw_log)
            && !self.placed_logs.contains(&block))
        .then(|| offset(block, i32::from(blocks)))
        .flatten()
        .filter(|&top| world.block(top) != Some(state));
        let cutting = removed_tip.filter(|_| blocks > 1).and_then(|top| {
            crate::forestry::tree_at_trunk_top(world, &self.placed_leaves, top, state)
        });
        let mut outcome = "";
        // Starting at the top lets normal mining handle anything supported by the trunk.
        for height in (0..blocks).rev() {
            let trunk = offset(block, i32::from(height)).expect("checked trunk");
            outcome = if matches!(
                state,
                crate::content::WILD_SUGAR_CANE | crate::content::RIPE_SUGAR_CANE
            ) && self.cut_sugar_cane(trunk, state, tick, world, changed)
            {
                "Block mined - move close to pick up"
            } else {
                self.harvest_using(trunk, state, held, block, world, changed)?
            };
        }
        if self.crafting.is_stone_age()
            && matches!(state, WILD_GRASS | FERN)
            && offset(block, -1).and_then(|below| world.block(below)) == Some(GRASS)
        {
            let [x, y, z] = block.0;
            let duration = 2_400 + hash(self.seed ^ tick ^ y as u64, x, z) % 1_201;
            let entry = GrassRegrowth {
                position: block,
                state,
                ready_at: tick.saturating_add(duration),
            };
            match self
                .grass_regrowth
                .binary_search_by_key(&block, |entry| entry.position)
            {
                Ok(index) => self.grass_regrowth[index] = entry,
                Err(index) => self.grass_regrowth.insert(index, entry),
            }
        }
        if let Some(top) = removed_tip {
            crate::forestry::queue_canopy(&mut self.decaying_leaves, world, top, tick, self.seed);
        }
        if let Some(species) = cutting {
            self.spawn_drop(block, Stack::tree_cutting(species, 1), 10);
        }
        if state != FIRE {
            let labor = EXHAUSTION_POINT / 200;
            let cost = if self.chef.effects.active(Benefit::Labor) {
                labor * 3 / 4
            } else {
                labor
            };
            spend_food(&mut self.food, &mut self.saturation, cost);
            if held.is_some_and(Item::is_mining_tool) {
                for _ in 0..blocks {
                    self.inventory.wear(slot);
                }
            }
        }
        Ok(if blocks > 1 { "Tree felled" } else { outcome })
    }

    fn scythe_targets(
        &self,
        slot: HeldSlot,
        center: BlockPosition,
        kind: CropKind,
        world: &World<DenseSection>,
    ) -> Vec<(BlockPosition, usize)> {
        let remaining = self
            .held(slot)
            .filter(|held| held.item == Item::StoneScythe)
            .and_then(Stack::remaining_durability)
            .unwrap_or(0);
        if remaining == 0 {
            return Vec::new();
        }
        let [x, y, z] = center.0;
        let mut ripe = Vec::with_capacity(9);
        for (index, crop) in self.crops.iter().enumerate() {
            let [px, py, pz] = crop.position.0;
            let (dx, dz) = (x.abs_diff(px), z.abs_diff(pz));
            if py == y
                && dx <= 1
                && dz <= 1
                && crop.line.crop == kind
                && crop.age == kind.grow_ticks()
                && world.block(crop.position) == Some(crop.state())
            {
                ripe.push((dx + dz, crop.position, index));
            }
        }
        // Center first, then nearer neighbors. Low remaining durability limits the actual cut.
        ripe.sort_unstable();
        ripe.truncate(usize::from(remaining));
        ripe.into_iter().map(|(_, at, index)| (at, index)).collect()
    }

    fn scythe_cut(&self, state: BlockState) -> Result<ScytheCut, &'static str> {
        let kind = crate::crop_stage_for_block(state)
            .filter(|_| is_cultivated_crop(state))
            .map(|(kind, _)| kind)
            .ok_or("请对准栽培作物")?;
        match (self.scythe_bundles, kind) {
            (false, kind) => Ok(ScytheCut::Stubble(kind)),
            (true, CropKind::Wheat) => Ok(ScytheCut::Sheaves),
            _ => Err("连秆打捆只收小麦"),
        }
    }

    pub fn scythe_selection(
        &self,
        slot: usize,
        center: BlockPosition,
        world: &World<DenseSection>,
    ) -> Vec<BlockPosition> {
        if !self.crafting.is_stone_age() {
            return Vec::new();
        }
        let Some(cut) = world
            .block(center)
            .and_then(|state| self.scythe_cut(state).ok())
        else {
            return Vec::new();
        };
        let crop = match cut {
            ScytheCut::Stubble(kind) => kind,
            ScytheCut::Sheaves => CropKind::Wheat,
        };
        self.scythe_targets(HeldSlot::Bag(slot), center, crop, world)
            .into_iter()
            .map(|(at, _)| at)
            .collect()
    }

    fn settle_crop_soil(
        &mut self,
        crop: &Crop,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        let Some(soil) = offset(crop.position, -1) else {
            return;
        };
        if crop.age != crop.line.crop.grow_ticks() {
            self.mixing.clear_dose(soil);
            return;
        }
        if crop.valved_this_crop {
            self.stone_age_progress
                .record_farming(FarmingTask::Irrigated);
        }
        let dose = self.mixing.harvest_dose(soil);
        if let Some(wetness) = crop.ripe_soil_moisture
            && let Some(state) = world.block(soil)
            && let Some(moisture) = farmland_moisture(state)
        {
            let current = self.rules.farmland.fertility.get(soil, state);
            let next = crate::soil::after_crop(current, crop.line.crop, wetness, dose);
            self.rules.farmland.fertility.set(soil, next);
            if is_degraded_farmland(state) != (next == 0) {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: soil,
                        state: farmland_state(moisture, next == 0),
                    }],
                );
            }
        }
    }

    fn reap_crops(
        &mut self,
        slot: HeldSlot,
        center: BlockPosition,
        cut: ScytheCut,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        let kind = match cut {
            ScytheCut::Stubble(kind) => kind,
            ScytheCut::Sheaves => CropKind::Wheat,
        };
        let ripe = self.scythe_targets(slot, center, kind, world);
        if ripe.is_empty() {
            return Err("附近没有可收的同种成熟作物");
        }
        let mut edits = Vec::with_capacity(ripe.len());
        for (at, index) in ripe {
            let crop = self.crops[index].clone();
            let degraded = offset(at, -1)
                .and_then(|soil| world.block(soil))
                .is_some_and(is_degraded_farmland);
            let line = crop.line;
            let planted_at = crop.planted_at;
            let harvest = crop.ready_yield(degraded);
            let produce = match cut {
                ScytheCut::Stubble(_) => Stack::crop_produce(line, harvest.units),
                ScytheCut::Sheaves => {
                    Stack::wheat_sheaf(line, harvest.units, harvest_seed_count(harvest.degraded))
                }
            };
            if !self.inventory.deposit_whole(produce) {
                break;
            }
            let state = match cut {
                ScytheCut::Stubble(_) => {
                    self.crops[index].regrow(tick);
                    self.crops[index].state()
                }
                ScytheCut::Sheaves => AIR,
            };
            self.observe_crop_harvest(line, harvest.units, at, planted_at, world);
            self.settle_crop_soil(&crop, world, changed);
            edits.push(BlockEdit {
                position: at,
                state,
            });
            Stack::wear_entry(self.held_mut(slot));
        }
        let Some(first) = edits.first().map(|edit| edit.position) else {
            return Err("背包装不下这一株的全部收成");
        };
        self.rules.apply(world, changed, &edits);
        if matches!(cut, ScytheCut::Sheaves) {
            self.crops
                .retain(|crop| edits.iter().all(|edit| edit.position != crop.position));
            self.stone_age_progress
                .first_wheat_sheaf
                .get_or_insert(first);
        } else {
            self.stone_age_progress
                .first_scythe_harvest
                .get_or_insert(first);
        }
        self.stone_age_progress.first_harvest.get_or_insert(first);
        let labor = EXHAUSTION_POINT / 200;
        let cost = if self.chef.effects.active(Benefit::Labor) {
            labor * 3 / 4
        } else {
            labor
        };
        spend_food(&mut self.food, &mut self.saturation, cost);
        Ok(if matches!(cut, ScytheCut::Sheaves) {
            "麦捆已收入背包"
        } else {
            "留茬收成已收入背包"
        })
    }

    fn cut_sugar_cane(
        &mut self,
        at: BlockPosition,
        state: BlockState,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> bool {
        let Some(soil) = offset(at, -1)
            .and_then(|ground| world.block(ground))
            .filter(|&soil| CropKind::SugarCane.supports_soil(soil))
        else {
            return false;
        };
        let tracked = self.crops.iter().find(|crop| crop.position == at).cloned();
        let (line, produce) = if state == crate::content::WILD_SUGAR_CANE {
            let line = SeedLine::standard(CropKind::SugarCane);
            (line, vec![Stack::crop_produce(line, 2)])
        } else {
            let Some(crop) = &tracked else {
                return false;
            };
            (crop.line, crop.harvest(is_degraded_farmland(soil)))
        };
        if let Some(crop) = &tracked {
            self.settle_crop_soil(crop, world, changed);
        }
        if let Some(crop) = self.crops.iter_mut().find(|crop| crop.position == at) {
            crop.regrow(tick);
        } else {
            self.crops.push(Crop::new(at, line, tick));
        }
        if self.crafting.is_stone_age() && is_ripe_crop(state) {
            self.observe_harvest(line, produce[0].count);
            self.stone_age_progress.first_harvest.get_or_insert(at);
        }
        self.rules.apply(
            world,
            changed,
            &[BlockEdit {
                position: at,
                state: crate::content::SUGAR_CANE_CROP,
            }],
        );
        self.drop_harvest(at, state, produce);
        true
    }

    fn harvest(
        &mut self,
        block: BlockPosition,
        state: BlockState,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        self.harvest_using(block, state, None, block, world, changed)
    }

    fn harvest_using(
        &mut self,
        block: BlockPosition,
        state: BlockState,
        tool: Option<Item>,
        drop_at: BlockPosition,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        if offset(block, 1)
            .and_then(|at| world.block(at))
            .is_some_and(crate::kitchen::is_kitchen)
        {
            return Err("Take down the kitchen table before removing its support");
        }
        if offset(block, 1).and_then(|at| world.block(at)) == Some(crate::content::DRYING_RACK) {
            return Err("Take down the drying rack before removing its support");
        }
        if offset(block, 1)
            .and_then(|at| world.block(at))
            .is_some_and(|state| {
                crate::content::is_manure_tray(state) || state == crate::content::TANNING_VAT
            })
        {
            return Err("先收起地面上的托盘或鞣制槽");
        }
        if crate::content::is_manure_tray(state) || state == crate::content::TANNING_VAT {
            let (item, content) = if crate::content::is_manure_tray(state) {
                (Item::ManureTray, self.manure_trays.remove(block))
            } else {
                (Item::TanningVat, self.tanning_vats.remove(block))
            };
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: block,
                    state: AIR,
                }],
            );
            let drops = std::iter::once(Stack::new(item, 1))
                .chain(content)
                .collect();
            self.drop_harvest(block, state, drops);
            return Ok("已收起工位");
        }
        if state == crate::content::DRYING_RACK {
            let batch = self
                .drying_index(block)
                .ok()
                .map(|index| self.drying_batches.remove(index));
            let mut drops = vec![Stack::new(Item::DryingRack, 1)];
            drops.extend(batch.map(crate::preservation::DryingBatch::output));
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: block,
                    state: AIR,
                }],
            );
            self.drop_harvest(block, state, drops);
            return Ok("Drying rack taken down");
        }
        if let Some(kitchen) = crate::kitchen::Kitchen::from_part(block, state) {
            if !kitchen.intact(world) {
                return Err("Load both parts of the kitchen table before removing it");
            }
            let drawer = kitchen
                .drawer()
                .ok_or("Kitchen table is outside the world")?;
            let bin = self
                .bins
                .binary_search_by_key(&drawer, |bin| bin.position)
                .map_err(|_| "Kitchen drawer is unavailable")?;
            if self.chef_prep.challenge.has_owner(kitchen.anchor)
                || self.chef_prep.inputs.has_owner(kitchen.anchor)
                || self
                    .chef
                    .room(kitchen.anchor)
                    .is_some_and(|r| r.in_use() || r.cursor().is_some())
                || !self.bins[bin].preparations.is_empty()
                || self.bins.iter().any(|b| {
                    b.preparations
                        .values()
                        .any(|p| p.view(kitchen.anchor, 0).local)
                })
            {
                return Err("请先用完或清理厨房半成品");
            }
            let edits = kitchen
                .edits(true)
                .ok_or("Kitchen table is outside the world")?;
            let mut drops = vec![Stack::new(Item::KitchenTable, 1)];
            drops.extend(self.chef.release_room(kitchen.anchor));
            drops.extend(self.bins.remove(bin).slots().iter().flatten().copied());
            if let Some(order) = self
                .bench_work
                .iter()
                .position(|work| work.position == Some(kitchen.anchor))
            {
                drops.extend(self.bench_work.remove(order).cancel());
            }
            self.rules.apply(world, changed, &edits);
            self.drop_harvest(block, state, drops);
            return Ok("Kitchen table taken down");
        }
        if breeding::is_part(state) {
            let desk = breeding::Installation::at(world, block).ok_or("农作台需要两格均已加载")?;
            let edits = desk.removal().ok_or("农作台超出建造范围")?;
            if edits.iter().any(|edit| {
                offset(edit.position, 1).is_some_and(|above| self.campfire_index(above).is_ok())
            }) {
                return Err("先收起台面上的火堆");
            }
            self.rules.apply(world, changed, &edits);
            let drops = self.release_breeding_desk(desk);
            self.drop_harvest(drop_at, state, drops);
            return Ok("农作台已整件收回");
        }
        if crate::farmstead::is_waterwheel(state) {
            let wheel = crate::farmstead::Waterwheel::from_part(world, block, state)
                .ok_or("水轮结构尚未加载完整")?;
            let edits = wheel.removal(world).ok_or("水轮超出建造范围")?;
            self.rules.apply(world, changed, &edits);
            self.farm_wheels
                .retain(|motion| motion.wheel.center != wheel.center);
            let mut drops = vec![Stack::new(Item::WoodenWaterwheel, 1)];
            if self.irrigation.buckets.remove(&wheel.center) {
                drops.push(Stack::new(Item::WaterwheelBuckets, 1));
            }
            self.drop_harvest(block, state, drops);
            return Ok("木水轮已拆下");
        }
        if let Some(shelter) = crate::shelter::Shelter::from_part(block, state) {
            let edits = shelter.removal(world)?;
            self.rules.apply(world, changed, &edits);
            self.drop_harvest(block, state, vec![Stack::new(shelter.item(), 1)]);
            return Ok("木棚已拆成一件掉落物");
        }
        let timber_parts = if crate::farmstead::timber::is_part(state) {
            Some(
                crate::farmstead::timber::Installation::at(world, block)
                    .and_then(|installation| installation.removal())
                    .ok_or("水力木料机需要两格机身均已加载")?,
            )
        } else {
            None
        };
        let vat_parts = if crate::farmstead::mixing::is_vat(state) {
            Some(
                crate::farmstead::mixing::vat_controller(world, block)
                    .and_then(crate::farmstead::mixing::vat_edits)
                    .ok_or("大木缸需要全部占位已加载")?,
            )
        } else {
            None
        };
        let controller = timber_parts
            .map(|parts| parts[0].position)
            .or_else(|| vat_parts.map(|parts| parts[0].position));
        let (block, state) = if let Some(controller) = controller {
            (
                controller,
                world
                    .block(controller)
                    .expect("equipment controller was checked"),
            )
        } else {
            (block, state)
        };
        let supported_desk = offset(block, 1)
            .filter(|&above| world.block(above).is_some_and(breeding::is_part))
            .map(|part| {
                let desk =
                    breeding::Installation::at(world, part).ok_or("农作台需要两格均已加载")?;
                let edits = desk.removal().ok_or("农作台超出建造范围")?;
                if edits.iter().any(|edit| {
                    offset(edit.position, 1).is_some_and(|above| self.campfire_index(above).is_ok())
                }) {
                    return Err("先收起台面上的火堆");
                }
                Ok((desk, edits))
            })
            .transpose()?;
        let unsupported_shelter = crate::shelter::Shelter::standing_on(world, block)
            .map(|shelter| shelter.removal(world).map(|edits| (shelter.item(), edits)))
            .transpose()?;
        if offset(block, 1).is_some_and(|above| self.campfire_index(above).is_ok())
            || timber_parts.is_some_and(|parts| {
                offset(parts[1].position, 1).is_some_and(|above| self.campfire_index(above).is_ok())
            })
        {
            return Err("Take down the campfire before removing its support");
        }
        let oven_loot = if let Ok(index) = self.oven_index(block) {
            let oven = &mut self.ovens[index];
            if oven.extinguish() {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: block,
                        state: oven.state(),
                    }],
                );
                return Ok("砖炉已熄灭");
            }
            if !oven.can_remove() {
                return Err("等砖炉冷却后再拆");
            }
            Some(*oven)
        } else {
            None
        };
        let camp_loot = if let Ok(index) = self.campfire_index(block) {
            let camp = &mut self.campfires[index];
            if camp.extinguish() {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: block,
                        state: camp.state(),
                    }],
                );
                return Ok("Campfire extinguished");
            }
            let loot = camp.take_down()?;
            self.campfires.remove(index);
            Some(loot)
        } else {
            None
        };
        if state == FIRE {
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: block,
                    state: AIR,
                }],
            );
            return Ok("Fire extinguished");
        }
        let pit_loot = if let Ok(index) = self.charcoal_index(block) {
            let pit = &mut self.charcoal_pits[index];
            let Some(mut loot) = pit.take_down()? else {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: block,
                        state: pit.state(),
                    }],
                );
                return Ok("Charcoal pit extinguished");
            };
            if loot.iter().any(|stack| stack.item == Item::Charcoal) {
                self.stone_age_progress.first_charcoal.get_or_insert(block);
            }
            if pit.brick_site().is_some() {
                loot.push(Stack::new(Item::BrickCharcoalPit, 1));
            }
            self.charcoal_pits.remove(index);
            Some(loot)
        } else {
            None
        };
        let broken_bed = Bed::from_part(block, state);
        let mut produce = if crate::lamp::is_lamp(state) {
            vec![self.lamps.remove(block)]
        } else if let Some(item) = crate::content::trough_item(state) {
            vec![self.pack_trough(block, item)]
        } else if crate::content::is_butcher_rack(state) {
            Vec::new()
        } else if let Some(loot) = pit_loot {
            loot
        } else if crate::content::is_brick_mold(state) {
            vec![self.pack_mold(block)]
        } else if let Ok(index) = self.dryer_index(block) {
            let dryer = self.brick_dryers.remove(index);
            std::iter::once(Stack::new(Item::BrickDryerCore, 1))
                .chain(dryer.contents())
                .collect()
        } else if broken_bed.is_some() {
            vec![Stack::new(Item::StrawBed, 1)]
        } else if let Some(loot) = camp_loot {
            loot
        } else if crate::content::is_clay_blank(state) {
            self.take_blanks(block, state)?
        } else if crate::farmstead::mixing::is_vat(state) {
            let free = self.fertilizer_available(block).unwrap_or_default();
            vec![Stack::new(Item::FertilizerVat, 1).with_mother_liquid(free)]
        } else if let Some(crop) = self
            .crops
            .iter()
            .find(|crop| crop.position == block)
            .cloned()
        {
            let degraded = offset(block, -1)
                .and_then(|at| world.block(at))
                .is_some_and(is_degraded_farmland);
            let line = crop.line;
            let planted_at = crop.planted_at;
            let harvest = crop.harvest(degraded);
            if self.crafting.is_stone_age()
                && let Some(produce) = harvest.first().filter(|stack| stack.item != Item::Seeds)
            {
                self.observe_crop_harvest(line, produce.count, block, planted_at, world);
                self.stone_age_progress.first_harvest.get_or_insert(block);
            }
            self.settle_crop_soil(&crop, world, changed);
            harvest
        } else if self.crafting.is_stone_age()
            && let Some(drops) = self.opening_drops(block, state, tool)
        {
            drops
        } else if state == WILD_GRASS && self.wild_seed_sources {
            vec![Stack::new(Item::ShortGrass, 1)]
        } else {
            drops_for(state)?
        };
        self.chef.fires.remove(block);
        produce.extend(self.chef_prep.release(block));
        produce.extend(self.chef.take_display(block));
        self.chef.exhibition.remove(block);
        produce.extend(
            self.chef
                .replace_mount(block, None)
                .map(|mount| Stack::new(mount.item(), 1)),
        );
        if let Some(stack) = self.take_exposed_food(block)
            && let Some(drop) = produce.iter_mut().find(|drop| drop.item == stack.item)
        {
            *drop = stack;
        }
        let mut edits = vec![BlockEdit {
            position: block,
            state: if matches!(state, crate::content::RIVER_GRASS | crate::content::KELP) {
                SPRING
            } else {
                AIR
            },
        }];
        if let Some(parts) = timber_parts {
            edits.push(parts[1]);
        }
        if let Some(parts) = vat_parts {
            edits.extend(parts[1..].iter().map(|part| BlockEdit {
                position: part.position,
                state: AIR,
            }));
        }
        if let Some((desk, desk_edits)) = supported_desk {
            edits.extend(desk_edits);
            produce.extend(self.release_breeding_desk(desk));
        }
        if let Some(above) = offset(block, 1)
            && let Some(placed) = world.block(above)
            && matches!(
                CraftingStation::bench(above, placed),
                Some(CraftingStation::Loom(_) | CraftingStation::WoodenPress(_, _))
            )
        {
            if offset(above, 1).is_some_and(|at| self.campfire_index(at).is_ok()) {
                return Err("先收起工位上的火堆");
            }
            produce.extend(drops_for(placed)?);
            produce.extend(self.release_bench_work(above));
            edits.push(BlockEdit {
                position: above,
                state: AIR,
            });
        }
        let uprooted = offset(block, 1)
            .and_then(|above| world.block(above).map(|state| (above, state)))
            .filter(|&(_, state)| crate::is_wild_crop(state) || is_flower(state))
            .map(|(above, plant)| drops_for(plant).map(|drops| (above, plant, drops)))
            .transpose()?;
        if let Some(&(above, _, _)) = uprooted.as_ref() {
            edits.push(BlockEdit {
                position: above,
                state: AIR,
            });
        }
        if let Some(above) = offset(block, 1)
            && let Some(placed) = world.block(above).filter(|&state| {
                crate::content::is_cutting_board(state)
                    || crate::content::placed_cup_item(state).is_some()
                    || crate::content::carcass_item(state).is_some()
                    || crate::content::is_chicken_nest(state)
                    || crate::kitchen::Fixture::decode(state)
                        .is_some_and(|(kind, _)| kind.requires_top())
            })
        {
            let mut drops = drops_for(placed)?;
            if let Some(stack) = self.take_exposed_food(above)
                && let Some(drop) = drops.iter_mut().find(|drop| drop.item == stack.item)
            {
                *drop = stack;
            }
            produce.extend(drops);
            self.chef.fires.remove(above);
            produce.extend(self.chef_prep.release(above));
            edits.push(BlockEdit {
                position: above,
                state: AIR,
            });
        }
        if let Some(above) = offset(block, 1)
            && let Some(item) = world.block(above).and_then(crate::content::trough_item)
        {
            produce.push(self.pack_trough(above, item));
            edits.push(BlockEdit {
                position: above,
                state: AIR,
            });
        }
        if let Some(above) = offset(block, 1)
            && world
                .block(above)
                .is_some_and(crate::content::is_brick_mold)
        {
            produce.push(self.pack_mold(above));
            edits.push(BlockEdit {
                position: above,
                state: AIR,
            });
        }
        Self::detach_butcher_rack(block, state, world, &mut edits, &mut produce);
        if let Some((item, shelter_edits)) = unsupported_shelter {
            edits.extend(shelter_edits);
            produce.push(Stack::new(item, 1));
        }
        let unsupported_bed =
            offset(block, 1).and_then(|above| Bed::from_part(above, world.block(above)?));
        if let Some(bed) = broken_bed.or(unsupported_bed) {
            if let Some(parts) = bed.edits() {
                edits.extend(
                    parts
                        .into_iter()
                        .filter(|part| {
                            part.position != block && world.block(part.position) == Some(part.state)
                        })
                        .map(|part| BlockEdit { state: AIR, ..part }),
                );
            }
            if broken_bed.is_none() {
                produce.push(Stack::new(Item::StrawBed, 1));
            }
        }
        if let Some(above) = offset(block, 1)
            && let Some(index) = self.crops.iter().position(|crop| crop.position == above)
        {
            let crop = self.crops.remove(index);
            produce.extend(crop.harvest(is_degraded_farmland(state)));
            self.settle_crop_soil(&crop, world, changed);
            edits.push(BlockEdit {
                position: above,
                state: AIR,
            });
        }
        if let Some(above) = offset(block, 1)
            && let Some(state) = world.block(above)
            && crate::content::is_clay_blank(state)
        {
            produce.extend(self.take_blanks(above, state)?);
            edits.push(BlockEdit {
                position: above,
                state: AIR,
            });
        }
        if let Some(above) = offset(block, 1)
            && world.block(above) == Some(crate::content::CERAMIC_JAR)
        {
            let item = self
                .bins
                .binary_search_by_key(&above, |bin| bin.position)
                .ok()
                .map(|index| self.bins.remove(index))
                .map_or_else(
                    || Stack::new(Item::CeramicJar, 1),
                    |bin| self.pack_boxed(bin),
                );
            produce.push(item);
            edits.push(BlockEdit {
                position: above,
                state: AIR,
            });
        }
        self.rules.apply(world, changed, &edits);
        if crate::large_kiln::bellows_facing(state).is_some() {
            self.bellows.remove(&block);
        }
        if let Some(oven) = oven_loot {
            self.ovens.retain(|entry| entry.center != block);
            produce.extend(oven.contents());
        }
        if (crate::content::kiln_core(state).is_some()
            || crate::content::large_kiln_core(state).is_some())
            && let Some(index) = self.kilns.iter().position(|kiln| kiln.center == block)
        {
            let kiln = self.kilns.remove(index);
            produce.extend(kiln.contents_on_teardown());
        } else if matches!(
            state,
            crate::content::WET_ADOBE
                | crate::content::DRY_ADOBE
                | crate::content::FIRED_ADOBE
                | crate::content::FIRED_BRICKS
                | crate::content::REFRACTORY_BRICKS
        ) && let Some(kiln) = self.kilns.iter_mut().find(|kiln| kiln.contains_wall(block))
        {
            kiln.extinguish();
            Self::refresh_kiln_core(&mut self.rules, kiln, world, changed);
        }
        self.placed_logs.remove(&block);
        self.placed_leaves.remove(&block);
        if state == crate::content::WOODEN_WATER_TANK {
            self.irrigation.remove_tank(block);
        }
        if crate::farmstead::dam::is_gate(state) {
            self.irrigation.remove_dam(block);
        }
        if is_farmland(state) {
            self.mixing.clear_dose(block);
        }
        produce.extend(self.mixing.teardown(block));
        if let Some(heater) = self.field_heat.remove(block) {
            if heater.reserve != 0 {
                produce.push(Stack::new(Item::Charcoal, u16::from(heater.reserve)));
            }
            self.field_heat.rebuild_coverage(world);
        }
        self.seasonal_snow.remove(&block);
        self.crops.retain(|crop| crop.position != block);
        self.saplings.retain(|sapling| sapling.position != block);
        if let Some(index) = self.furnaces.iter().position(|f| f.position == block) {
            let furnace = self.furnaces.remove(index);
            produce.extend(furnace.fuel);
            produce.extend(furnace.input);
            if furnace.output != 0 {
                produce.push(Stack::new(Item::Iron, furnace.output));
            }
        }
        produce.extend(self.release_bench_work(block));
        if let Some(index) = self.bins.iter().position(|bin| bin.position == block) {
            let bin = self.bins.remove(index);
            if bin.is_ceramic_jar() || bin.is_wooden_box() {
                let item = self.pack_boxed(bin);
                produce.retain(|stack| stack.item != item.item);
                produce.push(item);
            } else {
                produce.extend(bin.preparations.values().flat_map(|p| p.utensils()));
                produce.extend(bin.slots().iter().flatten().copied());
            }
        }
        if let Ok(index) = self
            .hoppers
            .binary_search_by_key(&block, |hopper| hopper.position)
        {
            produce.extend(self.hoppers.remove(index).slots().iter().flatten().copied());
        }
        if state == IRON_ORE
            && tool == Some(Item::StonePick)
            && produce.iter().any(|stack| stack.item == Item::IronOre)
        {
            self.stone_age_progress
                .first_iron_sample
                .get_or_insert(block);
        }
        let has_drops = !produce.is_empty() || uprooted.is_some();
        self.drop_harvest(drop_at, state, produce);
        if let Some((above, plant, drops)) = uprooted {
            self.drop_harvest(above, plant, drops);
        }
        Ok(if has_drops {
            "Block mined - move close to pick up"
        } else {
            "Block mined"
        })
    }

    fn release_bench_work(&mut self, at: BlockPosition) -> Vec<Stack> {
        let Some(index) = self
            .bench_work
            .iter()
            .position(|work| work.position == Some(at))
        else {
            return Vec::new();
        };
        let mut work = self.bench_work.remove(index);
        let mut stacks: Vec<_> = work.cancel().collect();
        stacks.extend(work.output);
        stacks.extend(work.take_side_products());
        stacks.extend(work.take_returned_containers());
        stacks
    }

    fn release_breeding_desk(&mut self, desk: breeding::Installation) -> Vec<Stack> {
        let mut drops = vec![Stack::new(Item::BreedingTable, 1)];
        if desk.recording {
            let mut kit = Stack::new(Item::PaperAndPen, 1);
            if let Some(notes) = self
                .breeding_notes
                .iter_mut()
                .find(|notes| notes.controller == Some(desk.controller))
            {
                notes.controller = None;
                kit = kit.with_notebook_id(notes.id);
            }
            drops.push(kit);
        }
        if let Some(index) = self
            .bench_work
            .iter()
            .position(|work| work.station() == CraftingStation::BreedingTable(desk.controller))
        {
            let mut work = self.bench_work.remove(index);
            drops.extend(work.cancel());
            drops.extend(work.output);
        }
        drops
    }

    fn drop_harvest(&mut self, block: BlockPosition, state: BlockState, produce: Vec<Stack>) {
        let from_wild_crop = self.crafting.is_stone_age() && crate::is_wild_crop(state);
        let [x, y, z] = block.0;
        for stack in produce {
            let random = hash(self.seed ^ self.drop_sequence ^ y as u64, x, z);
            let drop = self.spawn_drop(block, stack, 10);
            drop.flight = Some(Projectile::from_mined_block(block, random));
            if from_wild_crop && seed_source_line(stack).is_some() {
                drop.wild_seed_source = Some(block);
            }
        }
    }

    fn opening_drops(
        &mut self,
        block: BlockPosition,
        state: BlockState,
        tool: Option<Item>,
    ) -> Option<Vec<Stack>> {
        let [x, y, z] = block.0;
        let random = hash(self.seed ^ self.drop_sequence ^ y as u64, x, z);
        if matches!(state, WILD_GRASS | FERN) {
            let item = if state == WILD_GRASS && tool == Some(Item::StoneKnife) {
                Item::DryGrass
            } else {
                Item::GrassFiber
            };
            return Some(vec![Stack::new(item, 1)]);
        }
        if let Some(species) = WoodSpecies::from_leaves(state) {
            if tool == Some(Item::StoneKnife) && !self.placed_leaves.contains(&block) {
                return Some(vec![Stack::tree_cutting(species, 1)]);
            }
            let misses = &mut self.opening_finds.stick_misses;
            let drop =
                if random % u64::from(LEAF_STICK_WINDOW) == 0 || *misses >= LEAF_STICK_WINDOW - 1 {
                    *misses = 0;
                    Stack::new(Item::Stick, 1).with_wood_species(species)
                } else {
                    *misses += 1;
                    Stack::new(Item::T0Leaf, 1)
                };
            return Some(vec![drop]);
        }
        if matches!(state, SAND | GRAVEL) {
            let misses = &mut self.opening_finds.pebble_misses;
            let (chance, base) = if state == GRAVEL {
                (GRAVEL_PEBBLE_WINDOW, Item::Gravel)
            } else {
                (SAND_PEBBLE_WINDOW, Item::Sand)
            };
            let mut drops = vec![Stack::new(base, 1)];
            if random % u64::from(chance) == 0 || *misses >= chance - 1 {
                *misses = 0;
                drops.push(Stack::new(Item::Pebble, 1));
            } else {
                *misses += 1;
            }
            return Some(drops);
        }
        None
    }

    fn held(&self, slot: HeldSlot) -> Option<Stack> {
        match slot {
            HeldSlot::Bag(index) => self.inventory.held(index),
            HeldSlot::Offhand => self.crafting.offhand(),
        }
    }

    fn strike_animal(
        &mut self,
        player: Player,
        world: &World<DenseSection>,
        id: u64,
        tick: u64,
        sounds: &mut Vec<WorldSound>,
    ) -> Result<&'static str, &'static str> {
        let target = self
            .target_animal(player, world, tick)
            .filter(|animal| animal.id == id)
            .ok_or("Animal is out of reach")?;
        if self.crafting.is_stone_age() {
            return Err(match target.kind {
                AnimalKind::Fish => "Use a stone fishing spear on the fish",
                _ if target.domesticated => "持石屠刀右键处理家畜",
                _ => "野生动物可引诱或捕捉",
            });
        }
        if let Some(animal) = self.wildlife.strike(id, tick) {
            sounds.push(animal.sound(tick, AnimalSound::Death));
            for stack in animal.kind.harvest(false).into_iter().flatten() {
                self.spawn_drop(animal.cell_at(tick), stack, 10);
            }
            return Ok("Animal harvested");
        }
        sounds.push(target.sound(tick, AnimalSound::Hurt));
        Ok("Animal hit")
    }

    fn animal_use(&self, animal: Animal, held: Option<Stack>) -> Option<AnimalUse> {
        if animal.lead().is_some() && held.is_none_or(|stack| stack.item == Item::GrassCord) {
            return Some(AnimalUse::ReleaseLead);
        }
        let held = held?;
        let stone_age = self.crafting.is_stone_age();
        match (animal.kind, held.item) {
            (AnimalKind::Fish, Item::StoneFishingSpear) if stone_age => Some(AnimalUse::CatchFish),
            (kind, Item::GrassCord) if stone_age && kind != AnimalKind::Fish => {
                Some(AnimalUse::AttachLead)
            }
            (kind, Item::ButcherKnife) if stone_age && kind.carcass().is_some() => {
                Some(AnimalUse::Slaughter)
            }
            (AnimalKind::Cow, Item::Cup | Item::GlassCup) => Some(AnimalUse::Milk),
            (AnimalKind::Sheep, Item::StoneKnife) if stone_age && animal.domesticated => {
                Some(AnimalUse::Shear)
            }
            (_, _) if stone_age && animal.accepts_hand_feed(held) => Some(AnimalUse::Feed),
            (kind, item) if !stone_age && kind.feed() == Some(item) => Some(AnimalUse::Breed),
            _ => None,
        }
    }

    fn use_animal(
        &mut self,
        player: Player,
        world: &World<DenseSection>,
        id: u64,
        slot: usize,
        tick: u64,
        sounds: &mut Vec<WorldSound>,
    ) -> Result<&'static str, &'static str> {
        let animal = self
            .target_animal(player, world, tick)
            .filter(|animal| animal.id == id)
            .ok_or("Animal is out of reach")?;
        let held = self.inventory.held(slot);
        match self
            .animal_use(animal, held)
            .ok_or("Select the correct feed or tool")?
        {
            AnimalUse::ReleaseLead => {
                self.wildlife.detach_lead(id);
                self.return_leads(animal.cell_at(tick), 1);
                Ok("已解开并收回绳子")
            }
            AnimalUse::CatchFish => {
                let fish = self
                    .wildlife
                    .strike(id, tick)
                    .ok_or("Fish is no longer in reach")?;
                self.inventory.wear(slot);
                let at = fish.cell_at(tick);
                for stack in fish.kind.harvest(true).into_iter().flatten() {
                    self.spawn_drop(at, stack, 10);
                }
                self.stone_age_progress.first_fish.get_or_insert(at);
                Ok("Fish caught - move close to pick up")
            }
            AnimalUse::AttachLead => {
                if !self.wildlife.attach_lead(id, tick) {
                    return Err("绳子可用于陆生家畜或野兽");
                }
                self.inventory.take(slot, 1);
                Ok("已牵住动物，保持距离并引回圈内")
            }
            AnimalUse::Slaughter => {
                if !animal.slaughterable() {
                    return Err("屠刀只用于自己驯养的成体");
                }
                self.handwork = None;
                self.slaughter = Some(TimedSlaughter {
                    animal: id,
                    tool: held.expect("slaughter has a selected knife"),
                    slot,
                    started: tick,
                });
                Ok("屠宰中")
            }
            AnimalUse::Milk => {
                let mut trial = self.inventory.clone();
                trial.take(slot, 1);
                let milk = crate::glass::in_cup(held.expect("milk vessel").item, Item::MilkCup);
                if trial.deposit(Stack::new(milk, 1)) != 0 {
                    return Err("No room for milk");
                }
                if !self.wildlife.take_product(id, AnimalKind::Cow, tick) {
                    return Err("Cow is not ready to milk");
                }
                self.inventory = trial;
                sounds.push(animal.sound(tick, AnimalSound::Milk));
                Ok("Milk collected")
            }
            AnimalUse::Shear => {
                if !self.wildlife.take_product(id, AnimalKind::Sheep, tick) {
                    return Err("Sheep is not ready to shear");
                }
                self.inventory.wear(slot);
                let at = BlockPosition(animal.center_at(tick).map(|value| value.floor() as i32));
                self.spawn_drop(at, Stack::new(Item::Wool, 1), 10);
                sounds.push(animal.sound(tick, AnimalSound::Shear));
                Ok("Wool trimmed")
            }
            AnimalUse::Feed => {
                let result = self.wildlife.feed_livestock(
                    id,
                    held.expect("feeding has a selected item"),
                    tick,
                    world,
                    &self.troughs,
                )?;
                self.inventory.take(slot, 1);
                match result {
                    FeedResult::Tamed(gate) => {
                        self.stone_age_progress.first_pen.get_or_insert(gate);
                        self.stone_age_progress.record(StoneAgeTask::TameAnimal);
                        Ok("已驯养")
                    }
                    FeedResult::Boosted => Ok("幼体加餐完成，成长提前 30 秒"),
                }
            }
            AnimalUse::Breed => {
                if !self.wildlife.feed(id, tick) {
                    return Err("Animal is not ready to breed");
                }
                self.inventory.take(slot, 1);
                Ok("Animal fed")
            }
        }
    }

    fn return_leads(&mut self, position: BlockPosition, count: u16) {
        let mut left = self.inventory.deposit(Stack::new(Item::GrassCord, count));
        while left != 0 {
            let stack_size = left.min(Item::GrassCord.capacity());
            self.spawn_drop(position, Stack::new(Item::GrassCord, stack_size), 10);
            left -= stack_size;
        }
    }

    pub fn can_use_lead_post(&self, position: BlockPosition, tick: u64) -> bool {
        self.wildlife.can_use_lead_post(position, tick)
    }

    fn held_mut(&mut self, slot: HeldSlot) -> &mut Option<Stack> {
        match slot {
            HeldSlot::Bag(index) => self
                .inventory
                .slot_mut(index)
                .expect("caller checked the slot"),
            HeldSlot::Offhand => self.crafting.offhand_mut(),
        }
    }

    fn toggle_fence_gate(
        &mut self,
        at: BlockPosition,
        gate: crate::fence::Gate,
        player: Player,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        let opening = !gate.open;
        let edit = BlockEdit {
            position: at,
            state: crate::fence::Gate {
                open: opening,
                ..gate
            }
            .state(),
        };
        let (radius, height) = player.contact_size();
        let body = crate::collision::body(player.feet, radius, height);
        if crate::collision::edit_traps(world, edit, body, |_| true)
            || self.wildlife.edit_traps(world, edit, tick)
        {
            return Err("让开门口再操作");
        }
        self.rules.apply(world, changed, &[edit]);
        if opening {
            self.wildlife.release_gate(at);
            return Ok("Fence gate opened");
        }
        if self.crafting.is_stone_age() && self.wildlife.settle_pen(world, at, tick) {
            self.stone_age_progress.first_pen.get_or_insert(at);
        }
        Ok("Fence gate closed")
    }

    fn exposed_food_index(&self, position: BlockPosition) -> Result<usize, usize> {
        self.exposed_food
            .binary_search_by_key(&position, |food| food.position)
    }

    fn expose_food(&mut self, position: BlockPosition, stack: Stack) {
        let stack = self
            .inventory
            .food
            .relocate(stack.single(), FoodStorage::Air(position));
        if stack.food_batch().is_none() {
            return;
        }
        let entry = ExposedFood { position, stack };
        match self.exposed_food_index(position) {
            Ok(index) => self.exposed_food[index] = entry,
            Err(index) => self.exposed_food.insert(index, entry),
        }
    }

    pub(crate) fn exposed_food_at(&self, position: BlockPosition) -> Option<Stack> {
        self.exposed_food_index(position)
            .ok()
            .map(|index| self.exposed_food[index].stack)
    }

    fn take_exposed_food(&mut self, position: BlockPosition) -> Option<Stack> {
        self.exposed_food_index(position)
            .ok()
            .map(|index| self.exposed_food.remove(index).stack)
    }

    fn use_cutting_board(
        &mut self,
        at: BlockPosition,
        state: BlockState,
        slot: HeldSlot,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        use crate::content::{
            CUTTING_BOARD, CUTTING_BOARD_FISH, CUTTING_BOARD_MUTTON, cutting_board_input,
        };
        let selected = self.held(slot).map(|stack| stack.item);
        let (state, label) = match (cutting_board_input(state), selected) {
            (None, Some(item @ (Item::Fish | Item::BoneInMutton))) => {
                let input = self.held(slot).expect("selected ingredient");
                if !self.inventory.food.fresh_enough(input) {
                    return Err("腐败食材无法分切");
                }
                self.expose_food(at, input);
                Stack::take_from(self.held_mut(slot), 1);
                let loaded = if item == Item::Fish {
                    CUTTING_BOARD_FISH
                } else {
                    CUTTING_BOARD_MUTTON
                };
                (loaded, "Ingredient set on cutting board")
            }
            (Some(raw), None) => {
                let stack = self
                    .exposed_food_at(at)
                    .unwrap_or_else(|| Stack::new(raw, 1));
                if self.inventory.deposit(stack) != 0 {
                    return Err("Inventory is full");
                }
                self.take_exposed_food(at);
                (CUTTING_BOARD, "Ingredient taken from cutting board")
            }
            (None, _) => return Err("Place a whole fish or bone-in mutton on the board"),
            _ => return Err("Use a stone knife, or take the ingredient with an empty hand"),
        };
        self.rules.apply(
            world,
            changed,
            &[BlockEdit {
                position: at,
                state,
            }],
        );
        Ok(label)
    }

    fn cutting_inventory(&self, input: Stack, slot: HeldSlot) -> Result<Inventory, &'static str> {
        if !self.inventory.food.fresh_enough(input) {
            return Err("腐败食材无法分切");
        }
        let mut trial = self.inventory.clone();
        if let HeldSlot::Bag(slot) = slot {
            trial.wear(slot);
        }
        let outputs = CUTTING_RECIPES
            .iter()
            .find_map(|&(item, output)| (input.item == item).then_some(output))
            .expect("cutting board holds an ingredient with a recipe");
        for output in outputs.into_iter().flatten() {
            let stack = trial.food.prepare_raw(input, output);
            if trial.deposit(stack) != 0 {
                return Err("Make room for all cut ingredients");
            }
        }
        Ok(trial)
    }

    fn use_sieve(
        &mut self,
        state: BlockState,
        slot: HeldSlot,
        hit: RayHit,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        use crate::content::{SIEVE, SIEVE_FRAME};
        let item = self.held(slot).map(|stack| stack.item);
        let (state, message) = match (state, item) {
            (SIEVE_FRAME, Some(Item::LeatherMesh)) => {
                Stack::take_from(self.held_mut(slot), 1);
                self.stone_age_progress.record(StoneAgeTask::SieveReady);
                (SIEVE, "筛网已装上")
            }
            (SIEVE, None) => {
                if self.inventory.deposit(Stack::new(Item::LeatherMesh, 1)) != 0 {
                    return Err("背包没有空间收回筛网");
                }
                (SIEVE_FRAME, "筛网已取下")
            }
            (SIEVE, Some(input)) if crate::sieve::recipe(input).is_some() => {
                if self.handwork.is_some_and(|work| {
                    work.input == SIEVE && work.position == hit.block && work.slot == slot
                }) {
                    return Ok("筛分中");
                }
                return Ok(self.begin_handwork(hit, state, slot, tick));
            }
            (SIEVE_FRAME, _) => return Err("先装上皮革筛网"),
            _ => return Err("持可筛的物料按住右键"),
        };
        self.rules.apply(
            world,
            changed,
            &[BlockEdit {
                position: hit.block,
                state,
            }],
        );
        Ok(message)
    }

    fn finish_screening(&mut self, work: TimedHandwork, tick: u64) {
        let rule = crate::sieve::recipe(work.tool.item).expect("a screening job has a recipe");
        let [x, y, z] = work.position.0;
        let roll = hash(self.seed ^ self.drop_sequence ^ y as u64, x, z);
        match rule.primary() {
            Item::SievedSand => {
                self.stone_age_progress
                    .first_screened_sand
                    .get_or_insert(work.position);
            }
            Item::SievedClay => self.stone_age_progress.record(StoneAgeTask::ScreenClay),
            Item::Pebble => {
                self.stone_age_progress
                    .first_screened_gravel
                    .get_or_insert(work.position);
            }
            _ => {}
        }
        Stack::take_from(self.held_mut(work.slot), 1);
        for stack in rule.drops(roll).into_iter().flatten() {
            self.spawn_drop(work.position, stack, 8).from_cleaning_grain =
                work.tool.item == Item::ChaffedWheat && stack.item == Item::Wheat;
        }
        if let Some(tool) = self
            .held(work.slot)
            .filter(|stack| stack.item == work.tool.item)
        {
            self.handwork = Some(TimedHandwork {
                tool,
                started: tick,
                ..work
            });
        }
    }

    fn watering_target(
        &self,
        block: BlockPosition,
        world: &World<DenseSection>,
    ) -> Option<BlockPosition> {
        let state = world.block(block)?;
        let at = if is_cultivated_crop(state) {
            offset(block, -1)?
        } else {
            block
        };
        world.block(at).is_some_and(is_farmland).then_some(at)
    }

    fn interact(
        &mut self,
        slot: HeldSlot,
        hit: RayHit,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        sounds: &mut Vec<WorldSound>,
    ) -> Result<&'static str, &'static str> {
        if self.held(slot).is_none()
            && let Some(s) = world
                .block(hit.block)
                .filter(|&s| crate::farmstead::transmission::fitting(s))
        {
            let next = crate::farmstead::transmission::switched(s);
            world.drives.validate(hit.block, next)?;
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: hit.block,
                    state: next,
                }],
            );
            return Ok(match next {
                crate::content::CLUTCH_OPEN..=crate::content::DRIVE_LAST => "离合器已断开",
                crate::content::WOODEN_CLUTCH.. => "离合器已接合",
                _ => "已调整传动方向",
            });
        }
        if self.held(slot).is_none()
            && let Some(pile) = world.block(hit.block).and_then(BrickPile::decode)
        {
            return self.take_one_brick(hit.block, pile, world, changed);
        }
        if self.crafting.is_stone_age()
            && self
                .held(slot)
                .is_some_and(|stack| stack.item == Item::WaterCup)
            && let Some(soil) = self.watering_target(hit.block, world)
        {
            let state = world.block(soil).expect("watering target is loaded");
            let moisture = farmland_moisture(state).expect("watering target is farmland");
            let limit = crate::farmland::SURFACE_WATER_LIMIT;
            if moisture >= limit {
                return Err("耕地已湿透");
            }
            self.replace_held(slot, Stack::new(Item::Cup, 1))?;
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: soil,
                    state: farmland_state(
                        (moisture + HAND_WATER_LEVELS).min(limit),
                        is_degraded_farmland(state),
                    ),
                }],
            );
            self.rules.farmland.hand_water(soil, tick);
            return Ok("已浇湿耕地");
        }
        let state = world.block(hit.block).ok_or("No target within reach")?;
        if state == crate::content::YOUNG_BEAN
            && self.held(slot).is_none()
            && let Some(index) = self
                .crops
                .iter()
                .position(|crop| crop.position == hit.block)
        {
            let produce = Stack::new(Item::TenderBeanPod, 2);
            let mut inventory = self.inventory.clone();
            if inventory.deposit(produce) != 0 {
                return Err("背包需要空位才能摘嫩荚");
            }
            self.inventory = inventory;
            let crop = self.crops[index].clone();
            self.settle_crop_soil(&crop, world, changed);
            self.crops[index].regrow(tick);
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: hit.block,
                    state: CropKind::Bean.cultivated_block(0),
                }],
            );
            return Ok("已摘嫩菜豆荚，这株重新开始长");
        }

        if let Some(lamp) = crate::lamp::LampState::for_block(state) {
            let at = hit.block;
            let stock = self.lamps.get(at).ok_or("陶油灯尚未安装")?;
            match self.held(slot).map(|stack| stack.item) {
                Some(oil) if crate::lamp::OILS.contains(&oil) => {
                    use crate::lamp::{CAPACITY_SECONDS, SECONDS_PER_CUP};
                    if stock.seconds > CAPACITY_SECONDS - SECONDS_PER_CUP {
                        return Err("灯内余油较多");
                    }
                    self.replace_held(slot, Stack::new(Item::Cup, 1))?;
                    self.lamps.get_mut(at).expect("lamp exists").seconds += SECONDS_PER_CUP;
                    return Ok("已加灯油并返还木杯");
                }
                Some(Item::FireDrill | Item::Igniter) if !lamp.lit && stock.seconds != 0 => {
                    self.rules.apply(
                        world,
                        changed,
                        &[BlockEdit {
                            position: at,
                            state: crate::lamp::LampState { lit: true, ..lamp }.block(),
                        }],
                    );
                    Stack::wear_entry(self.held_mut(slot));
                    self.stone_age_progress.first_lit_oil_lamp.get_or_insert(at);
                    sounds.push(WorldSound {
                        position: at,
                        cue: SoundCue::Ignite,
                    });
                    return Ok("陶油灯已点燃");
                }
                None if lamp.lit => {
                    self.rules.apply(
                        world,
                        changed,
                        &[BlockEdit {
                            position: at,
                            state: crate::lamp::LampState { lit: false, ..lamp }.block(),
                        }],
                    );
                    return Ok("陶油灯已熄灭");
                }
                _ => return Err("添油后用引火具点灯，空手可熄灯"),
            }
        }
        if self.crafting.is_stone_age()
            && self
                .held(slot)
                .is_some_and(|held| held.item == Item::StoneScythe)
            && is_cultivated_crop(state)
        {
            let cut = self.scythe_cut(state)?;
            return self.reap_crops(slot, hit.block, cut, tick, world, changed);
        }
        if state == crate::content::COMPOST_BIN {
            let held = self.held(slot);
            let bin = self
                .mixing
                .composter_mut(hit.block)
                .ok_or("堆肥箱尚未安装")?;
            if let Some(stack) = held {
                let taken = bin.add(stack, tick)?;
                Stack::take_from(self.held_mut(slot), taken);
                return Ok("已放入堆肥余料");
            }
            let ready = bin.ready_count(tick);
            if ready == 0 {
                return Err(if bin.next_ready().is_some() {
                    "等待熟成后空手取用"
                } else {
                    "混合余料凑足四份长秆的用量"
                });
            }
            let taken = ready - self.inventory.deposit(Stack::new(Item::RawCompost, ready));
            if taken == 0 {
                return Err("背包没有空间取原肥");
            }
            bin.take(taken);
            self.stone_age_progress
                .record_farming(FarmingTask::CompostCollected);
            return Ok("已取出原肥");
        }
        if crate::farmstead::mixing::mixer_facing(state).is_some() {
            use crate::farmstead::mixing::MixOrder;
            let held = self.held(slot);
            let mixer = self.mixing.mixer_mut(hit.block).ok_or("搅拌机尚未安装")?;
            if let Some(stack) = held {
                mixer.load(stack.item)?;
                let label = match mixer.order {
                    MixOrder::Fertilizer => "已向搅拌机投原肥",
                    MixOrder::LimeMortar => "已投砂浆原料",
                    _ => "已投砖泥原料",
                };
                Stack::take_from(self.held_mut(slot), 1);
                return Ok(label);
            }
            if let Some(stack) = mixer.product {
                let remaining = self.inventory.deposit(stack);
                if remaining == stack.count {
                    return Err("背包没有空间取出搅拌产物");
                }
                mixer.product = (remaining != 0).then(|| stack.with_count(remaining));
                self.stone_age_progress
                    .first_powered_product
                    .get_or_insert(hit.block);
                if stack.item == Item::LimeMortar {
                    return Ok("已从搅拌机取砂浆");
                }
                self.stone_age_progress
                    .first_mixed_brick_mud
                    .get_or_insert(hit.block);
                return Ok("已从搅拌机取砖泥");
            }
            mixer.start()?;
            return Ok(match mixer.order {
                MixOrder::Fertilizer => "已启动肥液工单",
                MixOrder::LimeMortar => "已启动砂浆工单",
                MixOrder::CommonBrick | MixOrder::RefractoryBrick | MixOrder::PavingBrick => {
                    "已启动砖泥工单"
                }
            });
        }
        if crate::farmstead::heat::is_heater(state) {
            use crate::{
                content::{FIELD_HEATER, FIELD_HEATER_LIT},
                farmstead::heat::FUEL_CAPACITY,
            };
            let held = self.held(slot).map(|stack| stack.item);
            let heater = self.field_heat.at_mut(hit.block).ok_or("暖炉未安装")?;
            match held {
                Some(Item::Charcoal) if heater.reserve < FUEL_CAPACITY => {
                    heater.reserve += 1;
                    Stack::take_from(self.held_mut(slot), 1);
                    return Ok("已给暖炉添炭");
                }
                Some(Item::FireDrill | Item::Igniter) if heater.burns_until.is_none() => {
                    if !heater.light(tick) {
                        return Err("先给暖炉添木炭");
                    }
                    let field_state = FIELD_HEATER_LIT + (state - FIELD_HEATER) % 4;
                    self.rules.apply(
                        world,
                        changed,
                        &[BlockEdit {
                            position: hit.block,
                            state: field_state,
                        }],
                    );
                    self.field_heat.rebuild_coverage(world);
                    Stack::wear_entry(self.held_mut(slot));
                    return Ok("田间暖炉已点燃");
                }
                Some(Item::Charcoal) => return Err("暖炉储炭已满"),
                _ => return Err("给暖炉添木炭后用引火工具点火"),
            }
        }
        if !self.research_enabled()
            && let Some(kit) = self
                .held(slot)
                .filter(|held| held.item == Item::PaperAndPen)
            && breeding::is_part(state)
        {
            let mut desk =
                breeding::Installation::at(world, hit.block).ok_or("农作台需要两格均已加载")?;
            if desk.recording {
                return Err("农作台已装有纸笔");
            }
            desk.recording = true;
            let edits = desk.parts().ok_or("农作台超出建造范围")?;
            if let Some(id) = kit.notebook_id() {
                let index = self
                    .breeding_notes
                    .binary_search_by_key(&id, |notes| notes.id)
                    .map_err(|_| "这套纸笔找不到原始试种记录")?;
                let notes = &mut self.breeding_notes[index];
                if notes.controller.is_some() {
                    return Err("这份试种记录已在另一台使用");
                }
                notes.controller = Some(desk.controller);
            } else {
                let next = self
                    .breeding_notes
                    .last()
                    .map_or(0, |notes| notes.id.get())
                    .checked_add(1)
                    .and_then(NonZeroU64::new)
                    .ok_or("无法分配新的试种记录")?;
                self.breeding_notes.push(DeskNotes {
                    id: next,
                    controller: Some(desk.controller),
                    trials: Vec::new(),
                });
            }
            self.rules.apply(world, changed, &edits);
            Stack::take_from(self.held_mut(slot), 1);
            return Ok("农作台已装入纸笔");
        }
        if let Some(next) = crate::farmstead::irrigation::toggled_valve(state) {
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: hit.block,
                    state: next,
                }],
            );
            return Ok(if next >= crate::content::WOODEN_WATER_VALVE_OPEN {
                "水阀已打开"
            } else {
                "水阀已关闭"
            });
        }
        if crate::farmstead::is_waterwheel(state) {
            let wheel = crate::farmstead::Waterwheel::from_part(world, hit.block, state)
                .ok_or("水轮结构尚未加载完整")?;
            if self
                .held(slot)
                .is_some_and(|stack| stack.item == Item::WaterwheelBuckets)
            {
                if !self.irrigation.buckets.insert(wheel.center) {
                    return Err("水轮已装提水斗");
                }
                Stack::take_from(self.held_mut(slot), 1);
                return Ok("已安装提水斗");
            }
            if self.held(slot).is_none() && self.irrigation.buckets.contains(&wheel.center) {
                if self
                    .inventory
                    .deposit(Stack::new(Item::WaterwheelBuckets, 1))
                    != 0
                {
                    return Err("背包没有空位");
                }
                self.irrigation.buckets.remove(&wheel.center);
                return Ok("已取下提水斗");
            }
            return Err("持提水斗安装，或空手取下");
        }
        if state == crate::content::WOODEN_WATER_TANK
            && let Some(bucket) = self
                .held(slot)
                .filter(|stack| stack.item == Item::WoodenBucket)
        {
            let tank = self.irrigation.tank_mut(hit.block).ok_or("水箱未安装")?;
            let held = u16::from(bucket.bucket_water());
            let capacity = u16::from(crate::husbandry::CAPACITY);
            // A nonempty bucket pours. An empty bucket takes at most one bucketful.
            let value = if held != 0 {
                let moved = held.min(tank.whole_room());
                if moved == 0 {
                    return Err("水箱已满");
                }
                tank.amount += moved;
                held - moved
            } else {
                let moved = tank.amount.min(capacity);
                if moved == 0 {
                    return Err("水箱无水");
                }
                tank.amount -= moved;
                moved
            };
            *self.held_mut(slot) = Some(bucket.with_bucket_water(value as u8));
            return Ok("已转移水量");
        }
        if let Some(shelter) = world
            .block(hit.block)
            .and_then(|state| crate::shelter::Shelter::from_part(hit.block, state))
        {
            if self.held(slot).is_some() {
                return Err("请空手收起木棚");
            }
            let edits = shelter.removal(world)?;
            if shelter.item() == Item::WorkshopShelter {
                return Err("可用斧头拆下高作业棚");
            }
            let item = Stack::new(shelter.item(), 1);
            if self.inventory.deposit(item) != 0 {
                return Err("背包没有空位，无法收起木棚");
            }
            self.rules.apply(world, changed, &edits);
            return Ok("已整件收起木棚");
        }
        if world.block(hit.block) == Some(crate::content::WOOD_FENCE)
            && self.can_use_lead_post(hit.block, tick)
        {
            let (tied, released) = self.wildlife.use_lead_post(hit.block, tick);
            if tied != 0 {
                return Ok("已把绳子系在栅栏上");
            }
            if released != 0 {
                self.return_leads(hit.block, released);
                return Ok("已从栅栏解下绳子");
            }
        }
        if let Some(state) = world
            .block(hit.block)
            .filter(|&state| crate::content::is_trough(state))
        {
            return self.use_trough(slot, hit.block, state);
        }
        if let Some(state) = world
            .block(hit.block)
            .filter(|&state| crate::content::is_chicken_nest(state))
        {
            if state != crate::content::CHICKEN_NEST_WITH_EGG {
                return Err("鸡窝里还没有蛋");
            }
            if self.inventory.deposit(Stack::new(Item::Egg, 1)) != 0 {
                return Err("背包没有空位");
            }
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: hit.block,
                    state: crate::content::CHICKEN_NEST,
                }],
            );
            self.stone_age_progress.record(StoneAgeTask::CollectNestEgg);
            return Ok("已从鸡窝取出鸡蛋");
        }
        if let Some(item) = world
            .block(hit.block)
            .and_then(crate::content::placed_cup_item)
        {
            if self.held(slot).is_some() {
                return Err("Use an empty hand to take the cup");
            }
            let original = self
                .exposed_food_at(hit.block)
                .unwrap_or_else(|| Stack::new(item, 1));
            if self.inventory.deposit(original) != 0 {
                return Err("Inventory is full");
            }
            self.take_exposed_food(hit.block);
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: hit.block,
                    state: AIR,
                }],
            );
            return Ok("Cup taken");
        }
        if let Some(state) = world
            .block(hit.block)
            .filter(|&state| crate::content::is_butcher_rack(state))
        {
            return self.use_butcher_rack(hit, state, slot, tick, world, changed);
        }
        if let Some(state) = world.block(hit.block)
            && let Some(carcass) = crate::content::carcass_item(state)
        {
            if self.held(slot).is_some() {
                return Err("空手抱起胴体，再挂到木架钩");
            }
            if self.inventory.deposit(Stack::new(carcass, 1)) != 0 {
                return Err("背包没有空位");
            }
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position: hit.block,
                    state: AIR,
                }],
            );
            return Ok("已抱起胴体");
        }
        if crate::content::is_manure_tray(state) {
            return self.collect_manure(hit.block, slot, changed);
        }
        if state == crate::content::TANNING_VAT {
            return self.use_tanning_vat(hit.block, slot, changed);
        }
        if state == crate::content::DRYING_RACK {
            return self.use_drying_rack(hit.block, slot, changed);
        }
        if let Ok(index) = self.campfire_index(hit.block) {
            return self.use_campfire(index, slot, false, world, changed, sounds);
        }
        if crate::content::is_brick_mold(state) {
            return self.use_brick_mold(slot, hit.block, world, changed);
        }
        if let Ok(index) = self.dryer_index(hit.block) {
            return self.use_brick_dryer(index, slot, hit, world, changed, sounds);
        }
        if crate::kitchen::Fixture::at(world, hit.block)
            == Some(crate::kitchen::Fixture::DiningTable)
        {
            let at = hit.block;
            if let Some(displayed) = self.chef.display(at) {
                if self.held(slot).is_some() {
                    return Err("这个桌位已有一道菜");
                }
                if self.inventory.deposit(displayed) != 0 {
                    return Err("背包没有空位");
                }
                self.chef.take_display(at);
                changed.insert(at.split().0);
                return Ok("已从餐桌取回料理");
            }
            if self.table_models(at).iter().any(Option::is_some) {
                return Err("请先收起这个桌位的展品");
            }
            let dish = self
                .held(slot)
                .filter(|stack| {
                    crate::kitchen::table_food(stack.item)
                        && self.inventory.food.fresh_enough(*stack)
                })
                .ok_or("拿着一道厨房成品来摆桌")?;
            let displayed = self
                .inventory
                .food
                .relocate(dish.single(), FoodStorage::Air(at));
            Stack::take_from(self.held_mut(slot), 1);
            self.chef.set_display(at, displayed);
            self.chef.progress.record_display();
            self.inspect_table(world, at);
            changed.insert(at.split().0);
            return Ok("料理已摆上餐桌");
        }
        if let Some((
            kind @ (crate::kitchen::Fixture::Grill | crate::kitchen::Fixture::Stew),
            facing,
        )) = world
            .block(hit.block)
            .and_then(crate::kitchen::Fixture::decode)
        {
            use crate::kitchen::{Fixture, GrillMount};
            let at = hit.block;
            let new = self.held(slot).and_then(|s| GrillMount::from_item(s.item));
            let old = if kind == Fixture::Stew {
                Some(GrillMount::Pot)
            } else {
                self.chef.mount(at)
            };
            if let Some(new) = new {
                self.check_kitchen_tool(at)?;
                if at
                    .checked_offset([0, 1, 0])
                    .is_some_and(|p| Fixture::at(world, p) == Some(Fixture::Steamer))
                {
                    return Err("请先取下蒸屉");
                }
                if matches!(new, GrillMount::Pot | GrillMount::Pan)
                    && at.checked_offset([0, 1, 0]).and_then(|p| world.block(p)) != Some(crate::AIR)
                {
                    return Err("灶上需要留出锅口空间");
                }
                if Some(new) == old {
                    return Err("这件锅具已就位");
                }
                let state = if new == GrillMount::Pot {
                    Fixture::Stew
                } else {
                    Fixture::Grill
                }
                .state(facing);
                let edit = BlockEdit {
                    position: at,
                    state,
                };
                if !world.accepts_terrain_edit(edit) {
                    return Err("灶体位置不可用");
                }
                let original = self.held(slot);
                Stack::take_from(self.held_mut(slot), 1);
                if let Some(utensil) = old
                    && self.inventory.deposit(Stack::new(utensil.item(), 1)) != 0
                {
                    *self.held_mut(slot) = original;
                    return Err("请留一格收回换下的锅具");
                }
                // The mounted pot occupies the top of the shared stove. Its
                // block state supplies the collision/support for a steam basket.
                self.chef
                    .replace_mount(at, (new != GrillMount::Pot).then_some(new));
                self.rules.apply(world, changed, &[edit]);
                self.record_chef_connection(world, at);
                changed.insert(at.split().0);
                return Ok(match new {
                    GrillMount::Pot => "已装上厨房煮锅",
                    GrillMount::Pan | GrillMount::Skewers => "已安装煎烤附件",
                });
            }
        }
        if let Some(state @ (crate::content::SIEVE_FRAME | crate::content::SIEVE)) =
            world.block(hit.block)
        {
            return self.use_sieve(state, slot, hit, tick, world, changed);
        }
        if let Some(state) = world
            .block(hit.block)
            .filter(|&state| crate::content::is_cutting_board(state))
        {
            if let Some(raw) = crate::content::cutting_board_input(state)
                && self
                    .held(slot)
                    .is_some_and(|stack| stack.item == Item::StoneKnife)
            {
                let input = self
                    .exposed_food_at(hit.block)
                    .unwrap_or_else(|| Stack::new(raw, 1));
                self.cutting_inventory(input, slot)?;
                return Ok(self.begin_handwork(hit, state, slot, tick));
            }
            return self.use_cutting_board(hit.block, state, slot, world, changed);
        }
        let brick = world
            .block(hit.block)
            .and_then(|state| BrickPit::at(hit.block, state));
        if brick.is_some_and(|site| !site.accesses(hit)) {
            return Err("从炉门正面操作");
        }
        if let Ok(index) = self.charcoal_index(hit.block) {
            return self.use_charcoal_pit(index, slot, world, changed, sounds);
        }
        if let Some(site) = brick {
            if !site.intact(world) {
                return Err("检查砖砌大炭坑的炉床、围壁、覆顶和门前");
            }
            if !self.crafting.is_stone_age() || world.block(hit.block) != Some(site.idle_state()) {
                return Err("炭坑目前无法装料");
            }
            let log = self
                .held(slot)
                .map(|stack| stack.item)
                .filter(|item| pit_log(*item))
                .ok_or("持原木从正面装料")?;
            let index = self
                .charcoal_index(site.position)
                .expect_err("unloaded pit has no batch");
            self.charcoal_pits
                .insert(index, CharcoalPit::new_brick(site, log));
            Stack::take_from(self.held_mut(slot), 1);
            self.stone_age_progress
                .first_brick_charcoal_pit
                .get_or_insert(site.position);
            return Ok("已放入第一段原木");
        }
        if self.crafting.is_stone_age()
            && let Some(wood) = self
                .held(slot)
                .map(|stack| stack.item)
                .filter(|item| pit_log(*item))
            && let Some(position) = CharcoalPit::site(hit, world)
        {
            let Err(index) = self.charcoal_index(position) else {
                return Err("This charcoal pit is already in use");
            };
            let pit = CharcoalPit::new(position, wood);
            self.rules.apply(
                world,
                changed,
                &[BlockEdit {
                    position,
                    state: pit.state(),
                }],
            );
            self.charcoal_pits.insert(index, pit);
            Stack::take_from(self.held_mut(slot), 1);
            return Ok("First log added to the charcoal pit");
        }
        if let Ok(index) = self.oven_index(hit.block) {
            return self.use_oven(index, slot, hit, world, changed, sounds);
        }
        if let Some(index) = self.kiln_index(hit) {
            return self.kiln_action(index, slot, world, changed, sounds);
        }
        if let Ok(index) = self
            .bins
            .binary_search_by_key(&hit.block, |bin| bin.position)
        {
            let bin = &mut self.bins[index];
            let open = !bin.lid_is_open();
            if bin.set_lid(open, tick, world)? && bin.uses_chest_sound() {
                sounds.push(WorldSound {
                    position: hit.block,
                    cue: SoundCue::Chest { open },
                });
            }
            return Ok(if open {
                "Output bin opened"
            } else {
                "Output bin closed"
            });
        }
        let block = world.block(hit.block);
        if self.crafting.is_stone_age()
            && let Some(tool) = self.held(slot)
            && matches!(tool.item, Item::CrudeStoneTool | Item::StoneAxe)
            && let Some(state) = block
            && let Some((result, _, _)) = TimedHandwork::recipe(state, tool.item)
        {
            if result != crate::content::CRAFTING_TABLE && !self.placed_logs.contains(&hit.block) {
                return Err("Chop the log and place it down before peeling");
            }
            return Ok(self.begin_handwork(hit, state, slot, tick));
        }
        if block.is_some_and(is_sapling)
            && self
                .held(slot)
                .is_some_and(|stack| stack.item == Item::Bark)
        {
            if !crate::research::available(
                self.crafting.research_mask(),
                crate::research::Project::RootIrrigation,
            ) {
                return Err("先在农作台完成林地根灌研究");
            }
            let tree = self
                .saplings
                .iter_mut()
                .find(|tree| tree.position == hit.block)
                .ok_or("先把树苗栽到土上")?;
            if tree.covered {
                return Err("这株树苗已经覆盖");
            }
            let held = self.held_mut(slot);
            if held.is_none_or(|stack| stack.count < 2) {
                return Err("覆盖单株需要两份树皮");
            }
            Stack::take_from(held, 2);
            self.saplings
                .iter_mut()
                .find(|tree| tree.position == hit.block)
                .unwrap()
                .covered = true;
            return Ok("已覆盖树苗根土");
        }

        if let Some(state) = block.and_then(toggle_switch) {
            let message = self.apply_signal_switch(hit.block, state, world, changed);
            sounds.push(WorldSound {
                position: hit.block,
                cue: SoundCue::Lever {
                    powered: state == SIGNAL_SWITCH_ON,
                },
            });
            return Ok(message);
        }
        match self.held(slot).map(|stack| stack.item) {
            Some(Item::Hoe) if block.is_some_and(is_ripe_crop) && !self.research_enabled() => {
                self.select_crop(slot, hit.block, tick, world, changed)
            }
            Some(Item::Igniter) => {
                let position = hit
                    .block
                    .checked_offset(hit.face)
                    .filter(|&position| world.block(position) == Some(AIR))
                    .ok_or("Fire needs free space")?;
                if !fire::can_ignite(world, position) {
                    return Err("Fire needs support or adjacent fuel");
                }
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position,
                        state: FIRE,
                    }],
                );
                Stack::wear_entry(self.held_mut(slot));
                sounds.push(WorldSound {
                    position,
                    cue: SoundCue::Ignite,
                });
                Ok("Fire ignited")
            }
            Some(Item::WoodenBucket) => self.pour_wooden_bucket(slot, hit, world, changed, sounds),
            _ => self.load(slot, hit.block),
        }
    }

    fn use_butcher_rack(
        &mut self,
        hit: RayHit,
        state: BlockState,
        slot: HeldSlot,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        use crate::content::{
            BUTCHER_RACK, BUTCHER_RACK_HOOK, COW_CARCASS, HANGING_COW, butcher_rack_part,
            carcass_item, face_butcher_rack, hanging_carcass,
        };
        let (part, facing) = butcher_rack_part(state).ok_or("这里没有木架钩")?;
        if part == BUTCHER_RACK {
            return Err("对准木架上方的钩");
        }
        if offset(hit.block, -1)
            .and_then(|base| world.block(base))
            .and_then(butcher_rack_part)
            != Some((BUTCHER_RACK, facing))
        {
            return Err("木架缺少底座");
        }
        let held = self.held(slot).map(|stack| stack.item);
        let loaded = hanging_carcass(state).and_then(carcass_item);
        let (new_state, message) = match (loaded, held) {
            (Some(_), Some(Item::ButcherKnife)) => {
                if self.handwork.is_some_and(|work| {
                    work.position == hit.block && work.slot == slot && work.input == state
                }) {
                    return Ok("分切胴体中");
                }
                return Ok(self.begin_handwork(hit, state, slot, tick));
            }
            (Some(item), None) => {
                if self.inventory.deposit(Stack::new(item, 1)) != 0 {
                    return Err("背包没有空位");
                }
                (BUTCHER_RACK_HOOK, "已从钩上取下胴体")
            }
            (None, Some(item)) => {
                let body = item
                    .block()
                    .filter(|&state| carcass_item(state).is_some())
                    .ok_or("持整只胴体挂到木架钩上")?;
                Stack::take_from(self.held_mut(slot), 1);
                (HANGING_COW + (body - COW_CARCASS), "胴体已挂上木架")
            }
            (None, None) => return Err("木架钩是空的"),
            (Some(_), Some(_)) => return Err("请用石屠刀分切，或空手取下胴体"),
        };
        self.rules.apply(
            world,
            changed,
            &[BlockEdit {
                position: hit.block,
                state: face_butcher_rack(new_state, facing),
            }],
        );
        Ok(message)
    }

    fn detach_butcher_rack(
        position: BlockPosition,
        state: BlockState,
        world: &World<DenseSection>,
        edits: &mut Vec<BlockEdit>,
        drops: &mut Vec<Stack>,
    ) {
        use crate::content::{BUTCHER_RACK, butcher_rack_part, carcass_item, hanging_carcass};
        let is_base = |at| {
            matches!(
                world.block(at).and_then(butcher_rack_part),
                Some((BUTCHER_RACK, _))
            )
        };
        let base = match butcher_rack_part(state) {
            Some((BUTCHER_RACK, _)) => Some(position),
            Some(_) => offset(position, -1),
            None => offset(position, 1).filter(|&above| is_base(above)),
        };
        let Some(base) = base else { return };
        if is_base(base) {
            drops.push(Stack::new(Item::ButcherRack, 1));
            if base != position {
                edits.push(BlockEdit {
                    position: base,
                    state: AIR,
                });
            }
        }
        if let Some(hook) = offset(base, 1)
            && let Some(state) = world.block(hook).filter(|&state| {
                butcher_rack_part(state).is_some_and(|(part, _)| part != BUTCHER_RACK)
            })
        {
            drops.extend(
                hanging_carcass(state)
                    .and_then(carcass_item)
                    .map(|item| Stack::new(item, 1)),
            );
            if hook != position {
                edits.push(BlockEdit {
                    position: hook,
                    state: AIR,
                });
            }
        }
    }

    fn pack_trough(&mut self, at: BlockPosition, item: Item) -> Stack {
        let stock = self.troughs.at(at);
        self.troughs.set(at, None);
        Stack::new(item, 1).with_trough_stock(stock)
    }

    fn use_trough(
        &mut self,
        slot: HeldSlot,
        at: BlockPosition,
        state: BlockState,
    ) -> Result<&'static str, &'static str> {
        let stock = self.troughs.at(at);
        let Some(held) = self.held(slot) else {
            return Ok(if stock.is_some() {
                "槽内尚有存量"
            } else {
                "槽是空的"
            });
        };
        if crate::content::is_water_trough(state) {
            if held.item != Item::WoodenBucket {
                return Err("用木提桶装取水");
            }
            let water = held.bucket_water();
            let current = stock.map_or(0, TroughContents::points);
            if water == 0 {
                let withdrawn = current.min(u16::from(BUCKET_CAPACITY));
                if withdrawn == 0 {
                    return Err("水槽是空的");
                }
                *self.held_mut(slot) = Some(held.with_bucket_water(withdrawn as u8));
                let left = current - withdrawn;
                self.troughs
                    .set(at, (left != 0).then_some(TroughContents::Water(left)));
                return Ok("已从水槽装水");
            }
            if water != BUCKET_CAPACITY {
                return Err("装满木提桶后再补水");
            }
            let filled = TroughContents::Water(current)
                .replenish(u16::from(BUCKET_CAPACITY))
                .ok_or("水槽剩余空间不足半桶")?;
            *self.held_mut(slot) = Some(held.with_bucket_water(0));
            self.troughs.set(at, Some(filled));
            return Ok("已向水槽补水");
        }
        let FeedRation {
            family,
            count: consumed,
            points,
            ..
        } = FeedRation::from_stack(held).ok_or("可放草料、谷物、麦稻种子或根菜")?;
        if held.count < consumed {
            return Err("一份谷料需要同一批的四粒麦种或稻种");
        }
        let current = match stock {
            None => TroughContents::Feed { family, points: 0 },
            Some(
                contents @ TroughContents::Feed {
                    family: present, ..
                },
            ) if present == family => contents,
            _ => return Err("这个食槽已有另一种口粮"),
        };
        let filled = current
            .replenish(points)
            .ok_or("食槽剩余空间不足这份饲料的一半")?;
        Stack::take_from(self.held_mut(slot), consumed);
        self.troughs.set(at, Some(filled));
        Ok("已向食槽加料")
    }

    fn can_set_carcass(&self, edit: BlockEdit, tick: u64, world: &World<DenseSection>) -> bool {
        let position = edit.position;
        world
            .block(position)
            .is_some_and(|state| state == AIR || replaceable_vegetation(state))
            && offset(position, -1)
                .and_then(|at| world.block(at))
                .is_some_and(|state| {
                    is_solid(state) && crate::content::vertical_bounds(state)[1] == 1.0
                })
            && world.accepts_terrain_edit(edit)
            && !self
                .wildlife
                .animals()
                .iter()
                .any(|animal| animal.cell_at(tick) == position)
    }

    fn change_press_filter(
        &mut self,
        slot: HeldSlot,
        at: BlockPosition,
        state: BlockState,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        let filtered = crate::content::wooden_press_filter(state).ok_or("木榨不在这里")?;
        if self.bench_work.iter().any(|work| work.position == Some(at)) {
            return Err("请先收完木榨工单");
        }
        let filter_offset = crate::content::WOODEN_PRESS_FILTERED - crate::content::WOODEN_PRESS;
        let (next, label) = match (filtered, self.held(slot)) {
            (false, Some(stack)) if stack.item == Item::FilterCloth => {
                Stack::take_from(self.held_mut(slot), 1);
                (state + filter_offset, "滤布已装入木榨")
            }
            (true, None) => {
                if self.inventory.deposit(Stack::new(Item::FilterCloth, 1)) != 0 {
                    return Err("背包没有空位");
                }
                (state - filter_offset, "已取回滤布")
            }
            (true, Some(_)) => return Err("木榨已经装有滤布"),
            _ => return Err("手持滤布装入木榨"),
        };
        self.rules.apply(
            world,
            changed,
            &[BlockEdit {
                position: at,
                state: next,
            }],
        );
        if !filtered {
            self.stone_age_progress
                .first_installed_filter
                .get_or_insert(at);
        }
        Ok(label)
    }

    fn record_chef_connection(&mut self, world: &World<DenseSection>, at: BlockPosition) {
        let mut attached = crate::kitchen::Connection::from_fixture(world, at);
        let Some(owner) = attached.owner() else {
            return;
        };
        if let Some(f) = crate::kitchen::Fixture::at(world, at) {
            self.chef.progress.observe_counter(f);
        }
        let live = self.chef_connection(world, owner);
        self.chef.progress.observe_connection(&live, world);
        if !attached.devices.is_empty() {
            self.stone_age_progress
                .first_chef_connection
                .get_or_insert(owner);
        }
        // Allocate a stable row on first attachment. Rejoining the same
        // kitchen keeps the row, even if another drawer was added meanwhile.
        let mut sequence = self
            .bins
            .iter()
            .filter_map(|b| b.kitchen_link)
            .filter(|(k, _)| *k == owner)
            .map(|(_, n)| n)
            .max()
            .unwrap_or(0);
        for pos in attached.pantries.iter().chain(&attached.racks) {
            if let Ok(i) = self.bins.binary_search_by_key(pos, |b| b.position) {
                let bin = &mut self.bins[i];
                if !bin.is_kitchen_drawer() && bin.kitchen_link.is_none_or(|(k, _)| k != owner) {
                    sequence = sequence.saturating_add(1);
                    bin.kitchen_link = Some((owner, sequence));
                }
            }
        }
        attached.order_storage(&self.bins);
        self.chef.attach_tools(
            &attached,
            world,
            &mut self.bins,
            &mut self.chef_prep.inputs,
            &mut self.inventory.food,
        );
    }

    fn place(
        &mut self,
        slot: HeldSlot,
        hit: RayHit,
        player: Player,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<BlockEdit, &'static str> {
        let held = self.held(slot).ok_or("Selected slot is empty")?;
        if held.item.is_retired() {
            return Err(match held.item {
                Item::FarmTable => "The old farm table cannot be placed",
                _ => "This retired workstation cannot be placed",
            });
        }
        if hit
            .block
            .checked_offset(hit.face)
            .and_then(|pos| offset(pos, -1))
            .is_some_and(|below| self.has_frying_pan(below))
        {
            return Err("请先取下煎盘");
        }
        let target = world
            .block(hit.block)
            .ok_or("Placement is outside the world")?;
        use crate::farmstead::transmission as drive;
        let on_axle = drive::part(target) && crate::farmstead::shaft_port(target, hit.face);
        if drive::item(held.item)
            && crate::farmstead::accepts_shaft_item(target)
            && !crate::farmstead::shaft_port(target, hit.face)
        {
            return Err("请对准轮心或传动端口");
        }
        if drive::part(target)
            && matches!(
                held.item,
                Item::AdvancedWorkbench
                    | Item::WoodTimberMachine
                    | Item::WaterMixer
                    | Item::WoodenBellows
                    | Item::WaterMill
                    | Item::WaterThresher
                    | Item::SeedWinnower
            )
            && (!on_axle || hit.face[1] != 0)
        {
            return Err("设备须连接水平轴端");
        }
        // Side clicks specify the destination, not its foundation. Reuse the
        // existing support, footprint and occupancy checks at the destination.
        let floor_item = matches!(
            held.item,
            Item::BreedingTable
                | Item::KitchenTable
                | Item::FertilizerVat
                | Item::GrainCabinet
                | Item::CellarShelf
                | Item::WoodenLoom
                | Item::WoodenPress
                | Item::ButcherRack
                | Item::BrickMold
        ) || (held.item == Item::AdvancedWorkbench && !on_axle)
            || held.item.block().is_some_and(|s| {
                crate::kitchen::Fixture::decode(s).is_some()
                    || crate::content::livestock_fixture(s).is_some()
                    || crate::content::is_chicken_nest(s)
                    || s == crate::content::TANNING_VAT
            });
        let hit = if floor_item && hit.face[1] == 0 {
            let floor = hit
                .block
                .checked_offset(hit.face)
                .and_then(|at| offset(at, -1))
                .ok_or("Placement is outside the world")?;
            RayHit {
                block: floor,
                face: [0, 1, 0],
                ..hit
            }
        } else {
            hit
        };
        let shaft_aligned = || {
            let [x, _, z] = player.direction();
            if hit.face[0] != 0 {
                if z >= 0. {
                    crate::HorizontalFacing::North
                } else {
                    crate::HorizontalFacing::South
                }
            } else if x >= 0. {
                crate::HorizontalFacing::West
            } else {
                crate::HorizontalFacing::East
            }
        };
        if held.item == Item::BreedingTable {
            if hit.face != [0, 1, 0] {
                return Err("对准实心顶面放下农作台");
            }
            let at = offset(hit.block, 1).ok_or("农作台超出建造范围")?;
            let parts = breeding::Installation::toward(at, player)
                .parts()
                .ok_or("农作台超出建造范围")?;
            if parts.iter().any(|&edit| {
                !offset(edit.position, -1)
                    .and_then(|at| world.block(at))
                    .is_some_and(|floor| {
                        is_solid(floor) && crate::content::vertical_bounds(floor)[1] == 1.0
                    })
                    || !world
                        .block(edit.position)
                        .is_some_and(|block| block == AIR || replaceable_vegetation(block))
                    || !world.accepts_terrain_edit(edit)
                    || player.overlaps(edit.position)
                    || self
                        .wildlife
                        .animals()
                        .iter()
                        .any(|animal| animal.cell_at(tick) == edit.position)
            }) {
                return Err("农作台需要水平两格净空和实心顶面支撑");
            }
            self.rules.apply(world, changed, &parts);
            if self.research_enabled() {
                self.stone_age_progress.first_research_desk = true;
            }
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(parts[0]);
        }
        if held.item == Item::MasonryBundle {
            let edits = crate::farmstead::dam::fill(world, hit.block, held.count)?;
            if edits.iter().any(|e| {
                player.overlaps(e.position)
                    || self
                        .wildlife
                        .animals()
                        .iter()
                        .any(|a| a.cell_at(tick) == e.position)
            }) {
                return Err("施工列有人或动物");
            }
            self.rules.apply(world, changed, &edits);
            Stack::take_from(self.held_mut(slot), edits.len() as u16);
            return Ok(edits[0]);
        }
        if held.item == Item::FertilizerVat {
            use crate::farmstead::mixing::vat_edits;
            if hit.face != [0, 1, 0] || !world.block(hit.block).is_some_and(is_solid) {
                return Err("将肥液木缸放在实心顶面");
            }
            let at = offset(hit.block, 1).ok_or("大木缸超出建造范围")?;
            let parts = vat_edits(at).ok_or("大木缸超出建造范围")?;
            if parts[..4].iter().any(|part| {
                !offset(part.position, -1)
                    .and_then(|below| world.block(below))
                    .is_some_and(is_solid)
            }) || parts.iter().any(|&edit| {
                !world
                    .block(edit.position)
                    .is_some_and(|state| state == AIR || replaceable_vegetation(state))
                    || !world.accepts_terrain_edit(edit)
                    || player.overlaps(edit.position)
                    || self
                        .wildlife
                        .animals()
                        .iter()
                        .any(|animal| animal.cell_at(tick) == edit.position)
            }) {
                return Err("大木缸需要两宽两深、两格高的净空");
            }
            self.rules.apply(world, changed, &parts);
            self.mixing.place_vat(at, held.mother_liquid());
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(parts[0]);
        }
        if held.item == Item::WoodTimberMachine {
            let at = hit
                .block
                .checked_offset(hit.face)
                .ok_or("机器超出建造范围")?;
            let installation = crate::farmstead::timber::Installation::toward(at, player, hit.face);
            let parts = installation.parts().ok_or("机器超出建造范围")?;
            if !on_axle
                && !parts.iter().all(|part| {
                    offset(part.position, -1)
                        .and_then(|below| world.block(below))
                        .is_some_and(|state| {
                            is_solid(state) && crate::content::vertical_bounds(state)[1] == 1.0
                        })
                })
            {
                return Err("把木料机放在两格实心台面，或直接接传动轴");
            }
            if parts.iter().any(|&edit| {
                !world
                    .block(edit.position)
                    .is_some_and(|state| state == AIR || replaceable_vegetation(state))
                    || !world.accepts_terrain_edit(edit)
                    || player.overlaps(edit.position)
                    || self
                        .wildlife
                        .animals()
                        .iter()
                        .any(|animal| animal.cell_at(tick) == edit.position)
            }) {
                return Err("木料机需要水平两格净空");
            }
            self.rules.apply(world, changed, &parts);
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(parts[0]);
        }
        if let Some((fixture, _)) = held.item.block().and_then(crate::kitchen::Fixture::decode) {
            let at = offset(hit.block, 1).ok_or("厨具超出建造范围")?;
            if hit.face != [0, 1, 0]
                || !world
                    .block(hit.block)
                    .is_some_and(|floor| fixture.can_rest_on(floor))
                || !world
                    .block(at)
                    .is_some_and(|state| state == AIR || replaceable_vegetation(state))
                || player.overlaps(at)
                || self
                    .wildlife
                    .animals()
                    .iter()
                    .any(|animal| animal.cell_at(tick) == at)
            {
                return Err(if fixture.requires_top() {
                    "对准适配的厨房台面或灶面安装"
                } else {
                    "厨具需要有支撑的空格"
                });
            }
            let facing = crate::HorizontalFacing::facing_player(player.direction());
            let edit = BlockEdit {
                position: at,
                state: fixture.state(facing),
            };
            if !world.accepts_terrain_edit(edit) {
                return Err("这里不能安装厨具");
            }
            self.rules.apply(world, changed, &[edit]);
            if fixture.has_storage() {
                let index = self.bins.partition_point(|bin| bin.position < at);
                self.bins
                    .insert(index, OutputBin::new_chef_storage(at, fixture, facing));
            }
            Stack::take_from(self.held_mut(slot), 1);
            self.chef.progress.observe_fixture(fixture);
            self.record_chef_connection(world, at);
            if fixture == crate::kitchen::Fixture::DiningTable {
                self.inspect_table(world, at);
            }
            return Ok(edit);
        }
        if held.item == Item::KitchenTable {
            let kitchen = crate::kitchen::Kitchen {
                anchor: offset(hit.block, 1).ok_or("Kitchen table is outside the world")?,
                facing: crate::HorizontalFacing::facing_player(player.direction()),
            };
            let drawer = kitchen
                .drawer()
                .ok_or("Kitchen table is outside the world")?;
            let parts = kitchen
                .edits(false)
                .ok_or("Kitchen table is outside the world")?;
            if hit.face != [0, 1, 0]
                || parts.iter().any(|&part| {
                    !offset(part.position, -1)
                        .and_then(|floor| world.block(floor))
                        .is_some_and(|floor| {
                            is_solid(floor) && crate::content::vertical_bounds(floor)[1] == 1.0
                        })
                        || !world
                            .block(part.position)
                            .is_some_and(|state| state == AIR || replaceable_vegetation(state))
                        || !world.accepts_terrain_edit(part)
                        || player.overlaps(part.position)
                        || self
                            .wildlife
                            .animals()
                            .iter()
                            .any(|animal| animal.cell_at(tick) == part.position)
                })
            {
                return Err("The kitchen table needs two clear blocks on flat support");
            }
            self.rules.apply(world, changed, &parts);
            let index = self.bins.partition_point(|bin| bin.position < drawer);
            self.bins.insert(
                index,
                OutputBin::kitchen_drawer(drawer, BinFacing::toward_player(player.direction())),
            );
            Stack::take_from(self.held_mut(slot), 1);
            self.stone_age_progress
                .first_kitchen_table
                .get_or_insert(kitchen.anchor);
            self.record_chef_connection(world, kitchen.anchor);
            return Ok(parts[0]);
        }
        if held.item == Item::WoodenWaterwheel {
            if hit.face != [0, 1, 0] || !world.block(hit.block).is_some_and(is_solid) {
                return Err("把水轮放在实心顶面");
            }
            let bottom = offset(hit.block, 1).ok_or("水轮超出建造范围")?;
            let wheel = crate::farmstead::Waterwheel::from_placement(bottom, player)
                .ok_or("水轮超出建造范围")?;
            let parts = wheel
                .placement(world)
                .ok_or("水轮需要三格宽、三格高，轮缘可入水，轴心须留空")?;
            if player.overlaps(wheel.center)
                || self
                    .wildlife
                    .animals()
                    .iter()
                    .any(|animal| animal.cell_at(tick) == wheel.center)
            {
                return Err("水轮轴心被占用");
            }
            world.drives.validate(wheel.center, parts[0].state)?;
            self.rules.apply(world, changed, &parts);
            self.farm_wheels
                .push(crate::farmstead::WheelRotation::new(wheel));
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(parts[0]);
        }
        let flat_ground = hit.face == [0, 1, 0]
            && world.block(hit.block).is_some_and(|state| {
                matches!(state, DIRT | GRASS | GRAVEL | SAND | STONE | COBBLESTONE)
                    || (held.item != Item::PavingBrick && state == crate::content::PAVING_BRICKS)
            });
        if held.item == Item::PavingBrick && !flat_ground {
            return Err("铺地砖需要平坦的裸露地面");
        }
        if flat_ground
            && matches!(
                held.item,
                Item::PavingBrick | Item::IrrigationBrick | Item::FieldHeater
            )
        {
            let base = hit.block;
            if !offset(base, 1)
                .and_then(|at| world.block(at))
                .is_some_and(|state| state == AIR)
            {
                return Err("请先清空地面上方");
            }
            let facing = crate::HorizontalFacing::facing_player(player.direction());
            let state = held.item.block().expect("surface worksite")
                + match held.item {
                    Item::FieldHeater => facing as BlockState,
                    Item::IrrigationBrick => facing.opposite() as BlockState,
                    _ => 0,
                };
            let edit = BlockEdit {
                position: base,
                state,
            };
            if !world.accepts_terrain_edit(edit) {
                return Err("铺装超出建造范围");
            }
            self.rules.apply(world, changed, &[edit]);
            if held.item == Item::FieldHeater {
                self.field_heat.place(base);
            }
            if crate::content::is_paved_road(state)
                && [[-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1]]
                    .into_iter()
                    .any(|side| {
                        base.checked_offset(side)
                            .and_then(|at| world.block(at))
                            .is_some_and(crate::content::is_paved_road)
                    })
            {
                self.stone_age_progress.first_paved_road.get_or_insert(base);
            }
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(edit);
        }
        if held.item == Item::ClayOilLamp {
            if hit.face[1] == 0 {
                return Err("可在台面摆灯，或从下方挂灯");
            }
            let at = hit
                .block
                .checked_offset(hit.face)
                .ok_or("陶油灯超出建造范围")?;
            let lamp = crate::lamp::LampState {
                facing: crate::HorizontalFacing::facing_player(player.direction()),
                hanging: hit.face[1] < 0,
                lit: false,
            };
            if lamp.support(at, world) != Some(true) {
                return Err("陶油灯需要实心台面或可承托的横梁");
            }
            let edit = BlockEdit {
                position: at,
                state: lamp.block(),
            };
            if !world
                .block(at)
                .is_some_and(|state| state == AIR || replaceable_vegetation(state))
                || !world.accepts_terrain_edit(edit)
                || player.overlaps_shape(at, lamp.bounds())
                || self
                    .wildlife
                    .animals()
                    .iter()
                    .any(|animal| animal.cell_at(tick) == at)
            {
                return Err("陶油灯的安装位置被占用");
            }
            self.rules.apply(world, changed, &[edit]);
            self.lamps.place(at, held.lamp_oil());
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(edit);
        }
        if matches!(held.item, Item::FoldingShelter | Item::WorkshopShelter) {
            if hit.face != [0, 1, 0] || !world.block(hit.block).is_some_and(is_solid) {
                return Err("对地面顶面展开木棚");
            }
            let base = offset(hit.block, 1).ok_or("木棚超出建造范围")?;
            let facing = crate::HorizontalFacing::facing_player(player.direction());
            let shelter = crate::shelter::Shelter::from_placement(base, facing, held.item)
                .ok_or("木棚超出建造范围")?;
            let animals: Vec<_> = self
                .wildlife
                .animals()
                .iter()
                .map(|animal| (animal.pose(tick, 0.0).feet, animal.kind.height()))
                .collect();
            let edits = shelter.placement(world, |at, state| {
                crate::shelter::boxes(state).any(|bounds @ [lower, upper]| {
                    player.overlaps_shape(at, bounds)
                        || animals.iter().any(|&(feet, height)| {
                            let size = [0.35, height, 0.35];
                            (0..3).all(|axis| {
                                let origin = at.0[axis] as f32;
                                let base = if axis == 1 {
                                    feet[axis]
                                } else {
                                    feet[axis] - size[axis]
                                };
                                base < origin + upper[axis]
                                    && feet[axis] + size[axis] > origin + lower[axis]
                            })
                        })
                })
            })?;
            self.rules.apply(world, changed, &edits);
            if held.item == Item::WorkshopShelter {
                self.stone_age_progress
                    .first_workshop_shelter
                    .get_or_insert(edits[0].position);
            }
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(edits[0]);
        }
        if let Some(state) = held
            .item
            .block()
            .filter(|&state| crate::content::carcass_item(state).is_some())
        {
            let support = world.block(hit.block).is_some_and(|support| {
                is_solid(support) && crate::content::vertical_bounds(support)[1] == 1.0
            });
            if hit.face != [0, 1, 0] || !support {
                return Err("胴体需要放在平整的实心表面");
            }
            let position = offset(hit.block, 1).ok_or("Placement is outside the world")?;
            let edit = BlockEdit { position, state };
            if !self.can_set_carcass(edit, tick, world) {
                return Err("需要一处空旷干燥的位置");
            }
            self.rules.apply(world, changed, &[edit]);
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(edit);
        }
        if let Some(state) = held.item.placed_cup() {
            let support = world.block(hit.block).filter(|&state| {
                is_solid(state) && crate::content::vertical_bounds(state)[1] == 1.0
            });
            if hit.face != [0, 1, 0] || support.is_none() {
                return Err("The cup needs a solid top surface");
            }
            let position = offset(hit.block, 1).ok_or("Placement is outside the world")?;
            let edit = BlockEdit { position, state };
            if world.block(position) != Some(AIR) || !world.accepts_terrain_edit(edit) {
                return Err("The cup needs a clear, dry spot");
            }
            self.rules.apply(world, changed, &[edit]);
            self.expose_food(position, held);
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(edit);
        }
        if let Some(state) = held.item.block().filter(|&state| {
            crate::content::livestock_fixture(state).is_some()
                || crate::content::is_chicken_nest(state)
                || state == crate::content::TANNING_VAT
        }) {
            let is_nest = crate::content::is_chicken_nest(state);
            if hit.face != [0, 1, 0]
                || !world.block(hit.block).is_some_and(|support| {
                    is_solid(support) && crate::content::vertical_bounds(support)[1] == 1.0
                })
            {
                return Err("需要放在平整的实心表面");
            }
            let position = offset(hit.block, 1).ok_or("Placement is outside the world")?;
            let state = crate::content::face_livestock_fixture(
                state,
                crate::HorizontalFacing::facing_player(player.direction()),
            );
            let edit = BlockEdit { position, state };
            if !world
                .block(position)
                .is_some_and(|state| state == AIR || replaceable_vegetation(state))
                || !world.accepts_terrain_edit(edit)
                || (!is_nest
                    && (player.overlaps(position)
                        || self
                            .wildlife
                            .animals()
                            .iter()
                            .any(|animal| animal.cell_at(tick) == position)))
            {
                return Err("需要空旷干燥的放置空间");
            }
            self.rules.apply(world, changed, &[edit]);
            if crate::content::is_trough(state) {
                self.troughs.set(position, held.trough_stock());
            }
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(edit);
        }
        if held.item == Item::ButcherRack {
            use crate::content::{BUTCHER_RACK, BUTCHER_RACK_HOOK, face_butcher_rack};
            if hit.face != [0, 1, 0]
                || !world.block(hit.block).is_some_and(|state| {
                    is_solid(state) && crate::content::vertical_bounds(state)[1] == 1.0
                })
            {
                return Err("木架钩需要放在平整的实心表面");
            }
            let base = offset(hit.block, 1).ok_or("Placement is outside the world")?;
            let hook = offset(base, 1).ok_or("Placement is outside the world")?;
            let facing = crate::HorizontalFacing::facing_player(player.direction());
            let edits = [
                BlockEdit {
                    position: base,
                    state: face_butcher_rack(BUTCHER_RACK, facing),
                },
                BlockEdit {
                    position: hook,
                    state: face_butcher_rack(BUTCHER_RACK_HOOK, facing),
                },
            ];
            if edits.iter().any(|&edit| {
                !world
                    .block(edit.position)
                    .is_some_and(|state| state == AIR || replaceable_vegetation(state))
                    || !world.accepts_terrain_edit(edit)
                    || player.overlaps(edit.position)
                    || self
                        .wildlife
                        .animals()
                        .iter()
                        .any(|animal| animal.cell_at(tick) == edit.position)
            }) {
                return Err("木架需要两格空位");
            }
            self.rules.apply(world, changed, &edits);
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(edits[0]);
        }
        let wood_pile = self.crafting.is_stone_age() && held.item == Item::Stick;
        if wood_pile && held.count < crate::camp::PILE_STICKS {
            return Err("Hold three sticks to build a wood pile");
        }
        let state = if drive::item(held.item) {
            drive::placement(
                held.item,
                target,
                hit.face,
                player.direction(),
                player.crouched,
            )
        } else if wood_pile {
            crate::content::CAMPFIRE
        } else if held.item == Item::LavaBucket {
            LAVA_SOURCE
        } else if held.item == Item::StoneWaymarker {
            use crate::content::{
                WAYMARKER_EAST, WAYMARKER_NORTH, WAYMARKER_SOUTH, WAYMARKER_WEST,
            };
            let [dx, _, dz] = player.direction();
            if dx.abs() > dz.abs() {
                if dx > 0.0 {
                    WAYMARKER_EAST
                } else {
                    WAYMARKER_WEST
                }
            } else if dz > 0.0 {
                WAYMARKER_SOUTH
            } else {
                WAYMARKER_NORTH
            }
        } else if on_axle && matches!(held.item, Item::AdvancedWorkbench | Item::WaterMixer) {
            held.block().expect("shaft driven equipment") + shaft_aligned() as BlockState
        } else if held.item == Item::IrrigationBrick {
            crate::content::IRRIGATION_BRICK
                + crate::HorizontalFacing::facing_player(player.direction()).opposite()
                    as BlockState
        } else if matches!(
            held.item,
            Item::DamOutlet
                | Item::WoodenWaterMerger
                | Item::WoodenDamGate
                | Item::WoodenWaterJunction
                | Item::FieldHeater
                | Item::WaterMixer
        ) {
            held.block().expect("rotatable water fitting")
                + crate::HorizontalFacing::facing_player(player.direction()) as BlockState
        } else if matches!(held.item, Item::WoodenWaterPipe | Item::WideWoodenWaterPipe)
            && hit.face[1] != 0
        {
            held.block().expect("rotatable pipe") + 2
        } else if matches!(held.item, Item::WoodenFlume | Item::WoodenSprinkler) {
            let [x, _, z] = player.direction();
            let forward = if hit.face[1] == 0 {
                hit.face
            } else if x.abs() > z.abs() {
                [if x > 0.0 { 1 } else { -1 }, 0, 0]
            } else {
                [0, 0, if z > 0.0 { 1 } else { -1 }]
            };
            let facing = crate::HorizontalFacing::ALL
                .into_iter()
                .find(|facing| facing.rotate([1, 0, 0]) == forward)
                .expect("horizontal placement face");
            held.block().expect("placeable farm equipment") + facing as BlockState
        } else if matches!(
            held.item,
            Item::WaterMill
                | Item::WoodenWaterPipe
                | Item::WideWoodenWaterPipe
                | Item::WoodenWaterValve
                | Item::RootWaterOutlet
                | Item::WaterThresher
                | Item::SeedWinnower
        ) {
            let [x, _, z] = player.direction();
            let along_z = hit.face[2] != 0 || (hit.face[0] == 0 && z.abs() >= x.abs());
            held.block().expect("placeable farm equipment") + u32::from(along_z)
        } else if matches!(
            held.item,
            Item::GrainCabinet
                | Item::AdvancedWorkbench
                | Item::CellarShelf
                | Item::WoodenLoom
                | Item::WoodenPress
        ) {
            if hit.face != [0, 1, 0]
                || !world.block(hit.block).is_some_and(|floor| {
                    is_solid(floor) && crate::content::vertical_bounds(floor)[1] == 1.0
                })
            {
                return Err("工位需要放在平整的实心表面");
            }
            held.block().expect("placeable farm equipment")
                + BinFacing::toward_player(player.direction()) as BlockState
        } else if held.item == Item::BrickCharcoalPit {
            crate::content::BRICK_CHARCOAL_PIT
                + crate::HorizontalFacing::facing_player(player.direction()) as BlockState
        } else if held.item == Item::StoneStove {
            crate::content::stove_state(
                crate::HorizontalFacing::facing_player(player.direction()),
                false,
                false,
            )
        } else if held.item == Item::WoodenBellows {
            let front = if on_axle {
                hit.face
            } else {
                hit.face.map(|axis| -axis)
            };
            let facing = crate::HorizontalFacing::from_front(front)
                .unwrap_or_else(|| crate::HorizontalFacing::facing_player(player.direction()));
            crate::content::WOODEN_BELLOWS + facing as BlockState
        } else if held.item == Item::BrickDryerCore {
            crate::content::BRICK_DRYER_CORE
                + crate::HorizontalFacing::facing_player(player.direction()) as BlockState
        } else if held.item == Item::BrickOven {
            crate::content::BRICK_OVEN
                + crate::HorizontalFacing::facing_player(player.direction()) as BlockState
        } else if held.item == Item::LargeKilnCore {
            crate::content::LARGE_KILN_CORE
                + crate::HorizontalFacing::facing_player(player.direction()) as BlockState
        } else if held.item == Item::KilnCore {
            crate::content::KILN_CORE
                + crate::HorizontalFacing::facing_player(player.direction()) as BlockState
        } else if held.item == Item::FenceGate {
            let [dx, _, dz] = player.direction();
            crate::fence::Gate {
                along_z: dx.abs() > dz.abs(),
                open: false,
            }
            .state()
        } else {
            held.block().ok_or("Selected item is not placeable")?
        };
        if held.item == Item::BrickMold
            && (hit.face != [0, 1, 0]
                || !world.block(hit.block).is_some_and(|support| {
                    is_solid(support) && crate::content::vertical_bounds(support)[1] == 1.0
                }))
        {
            return Err("石模需要平整实心顶面");
        }
        let (state, placed) = if matches!(held.item, Item::WetBrick | Item::DryBrick) {
            let existing = world.block(hit.block).and_then(BrickPile::decode);
            let (pile, moved) = BrickPile::add(existing, held, player.crouched)?;
            if existing.is_some() {
                let edit = BlockEdit {
                    position: hit.block,
                    state: pile.state(),
                };
                if !world.accepts_terrain_edit(edit) {
                    return Err("此处不能继续叠放砖坯");
                }
                self.rules.apply(world, changed, &[edit]);
                self.start_drying(hit.block, held, moved);
                Stack::take_from(self.held_mut(slot), moved);
                return Ok(edit);
            }
            (pile.state(), moved)
        } else {
            (state, 1)
        };
        let displaces_water = is_solid(state) || crate::fence::is_fence(state);
        let position = if world.block(hit.block).is_some_and(|target| {
            target == FIRE
                || replaceable_vegetation(target)
                || (displaces_water
                    && matches!(target, crate::content::RIVER_GRASS | crate::content::KELP))
        }) {
            Some(hit.block)
        } else {
            hit.block.checked_offset(hit.face)
        }
        .ok_or("Placement is outside the world")?;
        if offset(position, -1)
            .and_then(|below| world.block(below))
            .is_some_and(crate::content::stove_has_pot)
        {
            return Err("The stove's mounted pot occupies that space");
        }
        let patched_kiln = if state == crate::content::WET_ADOBE {
            self.kilns
                .iter()
                .position(|kiln| !kiln.is_large() && kiln.contains_wall(position))
        } else {
            None
        };
        if let Some(index) = patched_kiln {
            self.kilns[index].check_patch()?;
        }
        if held.item == Item::StrawBed {
            let bed = Bed::toward(position, player);
            let parts = bed.edits().ok_or("Placement is outside the world")?;
            if !bed.supported(world)
                || parts.iter().any(|part| {
                    player.overlaps(part.position)
                        || !world
                            .block(part.position)
                            .is_some_and(|state| state == AIR || replaceable_vegetation(state))
                })
            {
                return Err("The bed needs two clear blocks on flat ground");
            }
            self.rules.apply(world, changed, &parts);
            Stack::take_from(self.held_mut(slot), 1);
            return Ok(parts[0]);
        }
        let touches_player = if crate::cellar::is_shelf(state) {
            player.overlaps_shape(position, crate::cellar::shelf_bounds(state))
        } else if matches!(state, WOODEN_BOX | STONE_BOUND_CHEST) {
            player.overlaps_shape(position, crate::content::selection_bounds(state, None))
        } else if matches!(
            state,
            crate::content::WET_GRAIN_JAR..=crate::content::LARGE_GRAIN_JAR_OPEN
        ) {
            player.overlaps_shape(position, crate::content::GRAIN_JAR_BOUNDS)
        } else {
            player.overlaps(position)
        };
        if touches_player
            || (crate::fence::is_fence(state)
                && self
                    .wildlife
                    .animals()
                    .iter()
                    .any(|animal| animal.position == position || animal.cell_at(tick) == position))
            || !world.block(position).is_some_and(|target| {
                matches!(target, AIR | FIRE)
                    || is_flow(target)
                    || replaceable_vegetation(target)
                    || (displaces_water && FluidKind::at(target) == Some(FluidKind::Water))
            })
        {
            return Err("Placement blocked");
        }
        if (is_sapling(state) || is_flower(state))
            && !offset(position, -1)
                .and_then(|below| world.block(below))
                .is_some_and(plantable_soil)
        {
            return Err("Plant needs soil");
        }
        if (crate::content::is_clay_blank(state)
            || crate::farmstead::heat::is_heater(state)
            || crate::content::is_cutting_board(state)
            || state == crate::content::CERAMIC_JAR
            || crate::content::is_large_grain_jar(state)
            || state == crate::content::SIEVE_FRAME
            || held.item == Item::KilnCore
            || matches!(
                held.item,
                Item::StoneStove
                    | Item::DryingRack
                    | Item::CellarShelf
                    | Item::WoodenBellows
                    | Item::BrickOven
                    | Item::RootWaterOutlet
            )
            || crate::content::waymarker_direction(state).is_some()
            || wood_pile)
            && !offset(position, -1)
                .and_then(|below| world.block(below))
                .is_some_and(is_solid)
        {
            return Err("This needs a level surface");
        }
        if matches!(
            state,
            crate::content::WET_GRAIN_JAR..=crate::content::LARGE_GRAIN_JAR_OPEN
        ) && !position
            .checked_offset([0, -1, 0])
            .and_then(|below| world.block(below))
            .is_some_and(|below| {
                is_solid(below) && crate::content::vertical_bounds(below)[1] == 1.0
            })
        {
            return Err("大陶罐需要完整、平坦的实心顶面");
        }
        let edit = BlockEdit { position, state };
        if drive::part(state) {
            world.drives.validate(position, state)?;
        }
        if !world.accepts_terrain_edit(edit) {
            return Err("Placement would overlap the finite water layer");
        }
        self.rules.apply(world, changed, &[edit]);
        if held.item == Item::WoodenBellows {
            self.bellows.insert(position);
        }
        if held.item == Item::StoneWaymarker && world.block(hit.block) == Some(COAL_ORE) {
            self.stone_age_progress
                .first_coal_waymarker
                .get_or_insert(hit.block);
        }
        if held.item == Item::MortaredBricks {
            self.stone_age_progress
                .first_mortared_wall
                .get_or_insert(position);
        }
        if let Some((facing, _)) = crate::oven::facing(state) {
            let index = self.oven_index(position).unwrap_err();
            self.ovens
                .insert(index, crate::oven::BrickOven::new(position, facing));
        }
        if let Some(index) = patched_kiln {
            let kiln = &mut self.kilns[index];
            let before = kiln.wall_states();
            kiln.patch(position);
            Self::refresh_kiln_walls(&mut self.rules, kiln, before, world, changed);
            Self::refresh_kiln_core(&mut self.rules, kiln, world, changed);
        }
        let camp = if let Some(facing) = crate::content::stove_facing(state) {
            Some(Campfire::new_stove(position, facing))
        } else if wood_pile {
            Some(Campfire::new(position))
        } else {
            None
        };
        if let Some(camp) = camp {
            let index = self.campfire_index(position).unwrap_err();
            self.campfires.insert(index, camp);
        }
        if self.crafting.is_stone_age() {
            if crate::content::log_item(state).is_some_and(Item::is_raw_log) {
                self.placed_logs.insert(position);
            } else if is_leaves(state) {
                self.placed_leaves.insert(position);
            }
        }
        if let Some(batch) = held.mold_batch() {
            let index = self
                .mold_index(position)
                .expect_err("clear cell has no stone mold");
            self.brick_molds.insert(index, Mold { position, batch });
        }
        if let Some((_, facing)) = crate::content::brick_dryer_core(state) {
            let index = self
                .dryer_index(position)
                .expect_err("clear cell has no brick dryer");
            let dryer = Dryer::new(position, facing);
            if dryer.intact(world) {
                self.stone_age_progress
                    .first_brick_dryer
                    .get_or_insert(position);
            }
            self.brick_dryers.insert(index, dryer);
        }
        self.start_drying(position, held, placed);
        if self.crafting.is_stone_age()
            && (state == crate::content::FIRED_BRICKS
                || crate::content::brick_charcoal_pit(state).is_some())
            && self.stone_age_progress.first_brick_charcoal_pit.is_none()
            && let Some(site) = BrickPit::from_placed(position, world)
        {
            self.stone_age_progress.first_brick_charcoal_pit = Some(site.position);
        }
        if self.crafting.is_stone_age()
            && let Some(kiln) = match held.item {
                Item::WetAdobe | Item::KilnCore => Kiln::detect(position, world),
                Item::LargeKilnCore => Kiln::placed_large_core(position, state, world),
                _ => None,
            }
            && (kiln.is_large()
                || !self.kilns.iter().any(|existing| {
                    existing.center == kiln.center
                        || kiln
                            .footprint()
                            .any(|at| existing.center == at || existing.contains_wall(at))
                }))
            && let Err(index) = self
                .kilns
                .binary_search_by_key(&kiln.center, |existing| existing.center)
        {
            if kiln.is_large() && kiln.intact(world) {
                self.stone_age_progress
                    .first_large_kiln
                    .get_or_insert(kiln.center);
            }
            Self::refresh_kiln_core(&mut self.rules, &kiln, world, changed);
            self.kilns.insert(index, kiln);
        }
        if is_sapling(state) {
            self.saplings.push(Sapling::new(position, tick));
        }
        if held.item == Item::LavaBucket {
            let bucket = Stack::new(Item::Bucket, 1);
            if held.count == 1 {
                *self.held_mut(slot) = Some(bucket);
            } else {
                Stack::take_from(self.held_mut(slot), 1);
                if self.inventory.deposit(bucket) != 0 {
                    self.spawn_drop(hit.block, bucket, 10);
                }
            }
            return Ok(edit);
        }
        Stack::take_from(
            self.held_mut(slot),
            if wood_pile {
                crate::camp::PILE_STICKS
            } else {
                placed
            },
        );
        match state {
            FURNACE => self.insert_furnace(Furnace::new(position, false)),
            crate::content::WOODEN_WATER_TANK => {
                self.irrigation.place_tank(position);
                self.stone_age_progress
                    .first_water_tank
                    .get_or_insert(position);
            }
            state
                if state == crate::content::COMPOST_BIN
                    || crate::farmstead::mixing::mixer_facing(state).is_some() =>
            {
                self.mixing.place(position, state);
            }
            state if crate::farmstead::heat::is_heater(state) => self.field_heat.place(position),
            state if crate::farmstead::dam::is_gate(state) => {
                self.irrigation.dams.insert(position);
            }
            state if crate::content::is_advanced_workbench(state) => {
                self.stone_age_progress
                    .first_advanced_workbench
                    .get_or_insert(position);
            }
            STONE_BOUND_CHEST
            | WOODEN_BOX
            | crate::content::CERAMIC_JAR
            | crate::content::CELLAR_SHELF..=crate::content::CELLAR_SHELF_WEST
            | crate::content::LARGE_GRAIN_JAR
            | crate::content::GRAIN_CABINET..=crate::content::GRAIN_CABINET_WEST => {
                let at = self.bins.partition_point(|entry| entry.position < position);
                let facing = BinFacing::toward_player(player.direction());
                let mut bin = match state {
                    WOODEN_BOX => OutputBin::wooden_box(position, facing),
                    crate::content::CERAMIC_JAR => OutputBin::ceramic_jar(position),
                    state if crate::cellar::is_shelf(state) => {
                        OutputBin::cellar_shelf(position, facing)
                    }
                    crate::content::LARGE_GRAIN_JAR => OutputBin::large_grain_jar(position),
                    state if crate::content::is_grain_cabinet(state) => {
                        self.stone_age_progress
                            .first_grain_cabinet
                            .get_or_insert(position);
                        OutputBin::grain_cabinet(position, facing)
                    }
                    _ => OutputBin::new(position, facing),
                };
                if (bin.is_ceramic_jar() || bin.is_wooden_box())
                    && let Some(id) = held.storage_id()
                    && let Some(mut saved) = self.portable_stores.boxed.remove(&id)
                {
                    saved.replant(position, facing);
                    let storage = saved.stored_food();
                    for stack in saved.slots_mut().iter_mut().flatten() {
                        *stack = self.inventory.food.relocate(*stack, storage);
                    }
                    bin = saved;
                }
                self.bins.insert(at, bin);
            }
            HOPPER => {
                let at = self
                    .hoppers
                    .partition_point(|entry| entry.position < position);
                self.hoppers.insert(at, Hopper::new(position, hit.face));
            }
            _ => {}
        }
        self.stone_age_progress.record_farming_placement(held.item);
        Ok(edit)
    }

    fn load(&mut self, slot: HeldSlot, block: BlockPosition) -> Result<&'static str, &'static str> {
        let held = self.held(slot);
        if let Ok(index) = self
            .hoppers
            .binary_search_by_key(&block, |hopper| hopper.position)
        {
            let held = held.ok_or("Selected slot is empty")?;
            let moved = held.count - self.hoppers[index].deposit(held);
            if moved == 0 {
                return Err("Hopper slots are full");
            }
            Stack::take_from(self.held_mut(slot), moved);
            return Ok("Hopper loaded");
        }
        let rules = self.smelting_rules();
        let furnace = self
            .furnaces
            .iter_mut()
            .find(|f| f.position == block)
            .ok_or("Aim at a furnace")?;
        if !rules.iron_enabled() {
            return Err("No matching recipe");
        }
        if furnace.next_cycle_ticks(rules).is_none() {
            return Err("Smelter module is unloaded");
        }
        let held = held.ok_or("Selected slot is empty")?;
        let moved = if held.item == Item::IronOre {
            held.count - crate::content::deposit_to(std::slice::from_mut(&mut furnace.input), held)
        } else if held.item.fuel_ticks().is_some() {
            let mut fuel = furnace.fuel.unwrap_or(Stack::new(held.item, 0));
            if fuel.item != held.item {
                return Err("Furnace has a different fuel");
            }
            let moved = held.count.min(64 - fuel.count);
            fuel.count += moved;
            furnace.fuel = Some(fuel);
            moved
        } else {
            return Err("Select iron ore or a fuel stack");
        };
        if moved == 0 {
            return Err("Furnace slot is full");
        }
        Stack::take_from(self.held_mut(slot), moved);
        Ok("Furnace loaded")
    }

    fn collect(&mut self, block: BlockPosition) -> Result<&'static str, &'static str> {
        if let Ok(index) = self
            .hoppers
            .binary_search_by_key(&block, |hopper| hopper.position)
        {
            return self.hoppers[index].collect(&mut self.inventory);
        }
        if let Some(bin) = self.bins.iter_mut().find(|bin| bin.position == block) {
            return bin.collect(&mut self.inventory);
        }
        let furnace = self
            .furnaces
            .iter_mut()
            .find(|f| f.position == block)
            .ok_or("Aim at a furnace")?;
        if furnace.is_module_owned() && self.smelter_module.is_none() {
            return Err("Smelter module is unloaded");
        }
        if furnace.output == 0 {
            return Err("Furnace has no output");
        }
        let left = self
            .inventory
            .deposit(Stack::new(Item::Iron, furnace.output));
        if left == furnace.output {
            return Err("Inventory is full");
        }
        furnace.output = left;
        Ok("Iron collected")
    }

    fn till(
        &mut self,
        slot: HeldSlot,
        block: BlockPosition,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        if self.held(slot).map(|s| s.item) != Some(Item::Hoe) {
            return Err("Select a hoe");
        }
        if !matches!(world.block(block), Some(DIRT | GRASS))
            || offset(block, 1).and_then(|above| world.block(above)) != Some(AIR)
        {
            return Err("Aim at soil with free space above");
        }
        self.rules.apply(
            world,
            changed,
            &[BlockEdit {
                position: block,
                state: farmland_state(0, self.rules.farmland.fertility.get(block, DIRT) == 0),
            }],
        );
        Stack::wear_entry(self.held_mut(slot));
        Ok("Soil tilled")
    }

    fn sweep_sow(
        &mut self,
        slot: HeldSlot,
        soil: BlockPosition,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<BlockEdit, &'static str> {
        const OFFSETS: [[i32; 2]; 9] = [
            [0, 0],
            [0, -1],
            [1, 0],
            [0, 1],
            [-1, 0],
            [-1, -1],
            [1, -1],
            [1, 1],
            [-1, 1],
        ];
        let mut first = None;
        let mut first_error = None;
        for [x, z] in OFFSETS {
            if self.held(slot).is_none() {
                break;
            }
            let Some(at) = soil.checked_offset([x, 0, z]) else {
                continue;
            };
            match self.sow(slot, at, tick, world, changed) {
                Ok(edit) => {
                    first.get_or_insert(edit);
                }
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        first.ok_or(first_error.unwrap_or("Aim at empty farmland"))
    }

    fn sow(
        &mut self,
        slot: HeldSlot,
        block: BlockPosition,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<BlockEdit, &'static str> {
        let seeds = self.held(slot).ok_or("Select seeds or a cane stem")?;
        let line = seeds.planting_line().ok_or("Select seeds or a cane stem")?;
        let position = offset(block, 1).ok_or("World boundary")?;
        let ground = world.block(block);
        if !ground.is_some_and(|ground| line.crop.supports_soil(ground))
            || world.block(position) != Some(AIR)
        {
            return Err(if line.crop == CropKind::SugarCane {
                "Aim at an empty planting surface"
            } else {
                "Aim at empty farmland"
            });
        }
        let supplied_paddy =
            ground.is_some_and(is_farmland) && self.irrigation.paddy_ready.contains(&block);
        if supplied_paddy && line.crop != CropKind::Rice {
            return Err("侧灌中的稻田只能播种水稻");
        }
        if line.crop == CropKind::Rice && !supplied_paddy && !has_adjacent_crop_water(world, block)
        {
            return Err("Rice needs farmland beside water or a supplied irrigation brick");
        }
        if line.crop.requires_adjacent_water() && !has_adjacent_crop_water(world, block) {
            return Err("Sugar cane needs soil beside water");
        }
        let crop = Crop::new(position, line, tick);
        let edit = BlockEdit {
            position,
            state: crop.state(),
        };
        self.rules.apply(world, changed, &[edit]);
        Stack::take_from(self.held_mut(slot), 1);
        self.mixing.clear_dose(block);
        self.crops.push(crop);
        if self.crafting.is_stone_age() {
            self.record_trial_planting(line, position, tick, world);
            self.stone_age_progress.first_sown.get_or_insert(position);
        }
        Ok(edit)
    }

    fn select_crop(
        &mut self,
        slot: HeldSlot,
        position: BlockPosition,
        tick: u64,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        let index = self
            .crops
            .iter()
            .position(|crop| crop.position == position)
            .ok_or("Plant and cultivate a crop before selection")?;
        let crop = &self.crops[index];
        if crop.line.crop.planting_item() != Item::Seeds {
            return Err("Use cane stems for planting");
        }
        if crop.age != crop.line.crop.grow_ticks() {
            return Err("Wait until the crop is ready for seed selection");
        }
        let [x, y, z] = position.0;
        let line = crop.line.selected(hash(self.seed ^ tick ^ y as u64, x, z));
        let crop = self.crops.remove(index);
        self.settle_crop_soil(&crop, world, changed);
        self.rules.apply(
            world,
            changed,
            &[BlockEdit {
                position,
                state: AIR,
            }],
        );
        Stack::wear_entry(self.held_mut(slot));
        self.spawn_drop(position, Stack::seeds(line, 1), 10);
        Ok("Selected seeds - move close to pick up")
    }

    fn eat(&mut self, slot: HeldSlot, tick: u64) -> Result<&'static str, &'static str> {
        let held = self.held(slot).ok_or("Select food")?;
        if !self.inventory.food.fresh_enough(held) {
            return Err("这份食物已经腐败");
        }
        let serving = held.consumed_item();
        let meal = held.meal().ok_or("Select food or a filled waterskin")?;
        if !self.can_eat(meal) {
            return Err("Food or water meter is full");
        }
        if held.item.water_capacity().is_some() {
            let mut water = held.water_portions();
            water.draw()?;
            *self.held_mut(slot) = Some(held.with_water(water));
            if held.item.is_waterskin()
                && serving == Item::BoiledWaterCup
                && self.crafting.is_stone_age()
            {
                self.stone_age_progress.drank_from_waterskin = true;
                if held.item == Item::Waterskin {
                    self.stone_age_progress
                        .record_farming(FarmingTask::Waterbag);
                } else {
                    self.stone_age_progress.drank_from_durable_waterskin = true;
                }
            }
        } else if let Some(container) = meal_container(serving, self.crafting.is_stone_age()) {
            self.replace_held(slot, Stack::new(container, 1))?;
        } else {
            Stack::take_from(self.held_mut(slot), 1);
        }
        let reserve = self.nutrition.consume(meal);
        feed(&mut self.food, &mut self.saturation, meal.food, reserve);
        if self.crafting.is_stone_age() && matches!(serving, Item::WaterCup | Item::GlassRawWater) {
            self.raw_drink(tick);
        }
        self.chef.effects.consume(held, false, false);
        self.chef.progress.record_eaten(held.item);
        Ok(meal.message)
    }

    fn discard_water(
        &mut self,
        slot: HeldSlot,
        aim: Option<RayHit>,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        match self.held(slot) {
            Some(held) if held.item.is_water_cup() => {
                self.replace_held(slot, Stack::new(crate::glass::empty_cup(held.item), 1))?;
            }
            Some(held) if held.item.is_waterskin() && !held.water_portions().is_empty() => {
                *self.held_mut(slot) = Some(held.with_water(crate::camp::WaterPortions::EMPTY));
            }
            Some(held) if held.item.is_waterskin() => return Err("水袋已经空了"),
            None if let Some(hit) = aim
                && world
                    .block(hit.block)
                    .and_then(crate::content::placed_cup_item)
                    .is_some_and(Item::is_water_cup) =>
            {
                self.take_exposed_food(hit.block);
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: hit.block,
                        state: crate::content::PLACED_CUP,
                    }],
                );
            }
            _ => return Err("请选择装有水的杯子或水袋"),
        }
        Ok("已把水倒掉")
    }

    fn raw_drink(&mut self, tick: u64) {
        self.raw_drinks = self.raw_drinks.wrapping_add(1);
        let roll = hash(
            self.seed ^ self.raw_drinks,
            tick as i32,
            (tick >> 32) as i32,
        );
        let risk = if self.disease_resistant() { 6 } else { 12 };
        if roll % 100 < risk {
            let expires = tick.saturating_add(WORLD_DAY_TICKS / 2);
            self.statuses
                .insert(StatusKind::WaterborneIllness, Some(expires));
        }
    }

    fn collect_living_water(
        &mut self,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        at: BlockPosition,
        collect: impl FnOnce(&mut Self) -> Result<&'static str, &'static str>,
    ) -> Result<&'static str, &'static str> {
        if !self.crafting.is_stone_age() || world.finite_water().is_none() {
            return collect(self);
        }

        // The finite-water lab retains its measurement rules.
        let mut wet = 0;
        let mut unknown = false;
        for dx in -1..=1 {
            for dz in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                if let Some(neighbor) = at.checked_offset([dx, 0, dz]) {
                    match world.water_presence(neighbor) {
                        Some(true) => wet += 1,
                        Some(false) => (),
                        None => unknown = true,
                    }
                }
            }
        }
        if wet >= 3 {
            return collect(self);
        }
        if unknown {
            return Err("Wait for the shore to load");
        }
        let water = world.finite_water().expect("finite water lab");
        if water.units(at) < crate::WATER_UNITS_PER_DOSE {
            return Err("Not enough water for a cup");
        }
        let result = collect(self)?;
        world.take_living_water(at);
        self.rules.farmland.notice_water_presence(&[at]);
        changed.insert(at.split().0);
        Ok(result)
    }

    fn fill_wooden_bucket(
        &mut self,
        slot: HeldSlot,
        position: BlockPosition,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        let bucket = self.held(slot).ok_or("请拿起木提桶")?;
        if bucket.bucket_water() == crate::husbandry::CAPACITY {
            return Err("木提桶已满");
        }
        if world.block(position) != Some(SPRING) || world.finite_water().is_some() {
            return Err("木提桶需要从空旷的水源格取水");
        }

        self.replace_held(slot, bucket.with_bucket_water(crate::husbandry::CAPACITY))?;
        self.rules.apply(
            world,
            changed,
            &[BlockEdit {
                position,
                state: AIR,
            }],
        );
        Ok("木提桶已装满水")
    }

    fn pour_wooden_bucket(
        &mut self,
        slot: HeldSlot,
        hit: RayHit,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        sounds: &mut Vec<WorldSound>,
    ) -> Result<&'static str, &'static str> {
        let bucket = self.held(slot).ok_or("请拿起木提桶")?;
        if bucket.bucket_water() != crate::husbandry::CAPACITY {
            return Err("倒出水源需要一满木提桶");
        }
        let position = hit
            .block
            .checked_offset(hit.face)
            .ok_or("水源超出世界边界")?;
        let edit = BlockEdit {
            position,
            state: SPRING,
        };
        let available = world.block(position).is_some_and(|state| {
            matches!(state, AIR | FIRE) || FluidKind::flowing(state) == Some(FluidKind::Water)
        });
        if !available || !world.accepts_terrain_edit(edit) {
            return Err("水源需要一个空格或流水格");
        }

        self.replace_held(slot, bucket.with_bucket_water(0))?;
        self.rules.apply(world, changed, &[edit]);
        sounds.push(WorldSound {
            position,
            cue: SoundCue::FillCup,
        });
        Ok("已倒出水源")
    }

    fn fill_waterskin(&mut self, slot: HeldSlot) -> Result<&'static str, &'static str> {
        let bag = self
            .held(slot)
            .filter(|stack| stack.item.is_waterskin())
            .ok_or("Hold a waterskin")?;
        let mut water = bag.water_portions();
        water.fill(
            Item::WaterCup,
            bag.item.water_capacity().expect("waterskin"),
            false,
        )?;
        *self.held_mut(slot) = Some(bag.with_water(water));
        Ok("Waterskin filled from shore")
    }

    fn fill_cup(&mut self, slot: HeldSlot) -> Result<&'static str, &'static str> {
        let empty = self.held(slot).ok_or("需要空杯")?.item;
        self.replace_held(
            slot,
            Stack::new(crate::glass::in_cup(empty, Item::WaterCup), 1),
        )?;
        Ok("Cup filled")
    }

    fn tick_exposure(
        &mut self,
        tick: u64,
        player: Player,
        world: &World<DenseSection>,
        metabolism_divisor: u32,
    ) -> Option<DamageKind> {
        if !self.crafting.is_stone_age() {
            return None;
        }
        let in_water = player.feet_fluid(world) == Some(FluidKind::Water);
        let exposed_to_rain = self.climate_enabled
            && tick.is_multiple_of(20)
            && Weather::at(self.seed, tick).kind == WeatherKind::Overcast
            && rain_reaches(
                world,
                self.seed,
                tick,
                BlockPosition(player.eye().map(|axis| axis.floor() as i32)),
            );
        if self.exposure.advance(
            tick,
            exposed_to_rain || player.fully_submerged(world),
            in_water || exposed_to_rain,
        ) {
            self.statuses.insert(
                StatusKind::ColdIllness,
                Some(tick.saturating_add(WORLD_DAY_TICKS / 8)),
            );
        }
        if !tick.is_multiple_of(20) {
            return None;
        }
        let at = BlockPosition(player.feet.map(|value| value.floor() as i32));
        let x = at.0[0];
        let nearby_camps = self
            .campfires
            .partition_point(|camp| camp.position.0[0] < x - 4);
        let camp_heat = self.campfires[nearby_camps..]
            .iter()
            .take_while(|camp| camp.position.0[0] <= x + 4)
            .filter(|camp| {
                world
                    .block(camp.position)
                    .is_some_and(crate::content::lit_campfire)
            })
            .map(|camp| radiant_heat(world, camp.position, at, 36))
            .max()
            .unwrap_or(0);
        let nearby_kilns = self.kilns.partition_point(|kiln| kiln.center.0[0] < x - 4);
        let kiln_heat = self.kilns[nearby_kilns..]
            .iter()
            .take_while(|kiln| kiln.center.0[0] <= x + 4)
            .map(|kiln| radiant_heat(world, kiln.center, at, kiln.radiant_output()))
            .max()
            .unwrap_or(0);
        let (temperature, humidity) =
            crate::environment::air_conditions(self.seed, tick, at, covered(world, at.0));
        let clothing =
            if self.crafting.equipment()[1].is_some_and(|stack| stack.item == Item::WoolCoat) {
                4
            } else {
                0
            };
        self.exposure.adjust_temperature(
            temperature,
            camp_heat,
            kiln_heat,
            clothing
                + if self.chef.effects.active(Benefit::Warmth) {
                    4
                } else {
                    0
                },
        );
        self.stone_age_progress.wore_wool_coat |= clothing != 0;
        self.exposure.humidity = Some(humidity);
        let ill = self.statuses.contains_key(&StatusKind::ColdIllness);
        let resistant = self.disease_resistant();
        let extra = if self.exposure.cold {
            EXHAUSTION_POINT / 24
        } else {
            0
        } + if ill {
            EXHAUSTION_POINT / if resistant { 60 } else { 36 }
        } else {
            0
        };
        spend_food(
            &mut self.food,
            &mut self.saturation,
            extra / metabolism_divisor,
        );
        if ill && metabolism_divisor == 1 && tick.is_multiple_of(1_200) {
            return self.vitals.cold_pulse(resistant);
        }
        None
    }

    fn replace_held(&mut self, slot: HeldSlot, replacement: Stack) -> Result<(), &'static str> {
        if self.held(slot).is_some_and(|stack| stack.count == 1) {
            let replacement = self
                .inventory
                .food
                .relocate(replacement, FoodStorage::Carried);
            *self.held_mut(slot) = Some(replacement);
            return Ok(());
        }
        if self.inventory.deposit(replacement) != 0 {
            return Err("Inventory is full");
        }
        Stack::take_from(self.held_mut(slot), 1);
        Ok(())
    }

    fn drop_selected(
        &mut self,
        slot: usize,
        whole_stack: bool,
        player: Player,
        world: &World<DenseSection>,
    ) -> Result<&'static str, &'static str> {
        let stack = self.inventory.held(slot).ok_or("Selected slot is empty")?;
        let flight = Projectile::discard(player);
        let at = flight
            .cell()
            .filter(|_| flight.valid(world))
            .ok_or("Cannot drop beyond the world boundary")?;
        let dropped = if whole_stack { stack } else { stack.single() };
        self.spawn_drop(at, dropped, 40).flight = Some(flight);
        self.inventory.take(slot, dropped.count);
        Ok("Item dropped")
    }

    fn drop_death_inventory(&mut self, player: Player) {
        let position = BlockPosition(player.feet.map(|coordinate| coordinate.floor() as i32));
        for stack in self.inventory.take_all() {
            self.spawn_drop(position, stack, 40);
        }
        for stack in self.crafting.take_all() {
            self.spawn_drop(position, stack, 40);
        }
    }

    fn spawn_drop(
        &mut self,
        position: BlockPosition,
        stack: Stack,
        lockout: u8,
    ) -> &mut GroundDrop {
        self.drop_sequence = self.drop_sequence.wrapping_add(1);
        let [x, _, z] = position.0;
        let scatter =
            (crate::terrain::hash(self.seed ^ self.drop_sequence, x, z) as u16 & 0x7f7f) + 0x4040;
        self.drops.push(GroundDrop {
            position,
            stack: self
                .inventory
                .food
                .relocate(stack, FoodStorage::Air(position)),
            lockout,
            age: 0,
            scatter: Some(scatter),
            flight: None,
            landing_from: None,
            slide_from: None,
            animation_seed: None,
            wild_seed_source: None,
            from_cleaning_grain: false,
        });
        self.drops.last_mut().expect("drop was just inserted")
    }

    pub(crate) fn reset_review_fall(&mut self) {
        self.vitals.stop_fall();
    }

    pub(crate) fn after_motion(
        &mut self,
        before_y: f32,
        player: Player,
        world: &World<DenseSection>,
    ) -> Option<DamageKind> {
        if !self.is_alive() || self.rest.sleep.is_some() {
            return None;
        }
        if player.feet_fluid(world).is_some() {
            self.vitals.stop_fall();
        }
        let damage = self.vitals.fall(
            before_y,
            player.feet[1],
            player.grounded(world) && player.vertical_speed == 0.0,
        );
        if !self.is_alive() {
            self.drop_death_inventory(player);
        }
        damage
    }

    pub(crate) fn restore_food(&mut self) -> Result<(), &'static str> {
        let mut units = self.vitals.take_legacy_exhaustion()?;
        if let Some(walked) = self.legacy_walked.take() {
            if walked >= 160 {
                return Err("invalid saved food movement counter");
            }
            units += u32::from(walked) * EXHAUSTION_POINT / 40;
        }
        spend_food(&mut self.food, &mut self.saturation, units);
        Ok(())
    }

    pub(crate) fn exert_movement(
        &mut self,
        previous: Player,
        player: Player,
        movement: &Movement,
        world: &World<DenseSection>,
        load: CarryLoad,
    ) {
        if !self.is_alive() {
            return;
        }
        let [dx, dy, dz] = std::array::from_fn(|axis| player.feet[axis] - previous.feet[axis]);
        let horizontal = dx.hypot(dz);
        // A cost unit is the original swimming cost per centimetre. Dry walking
        // only incurs the extra load cost, using the same rate as wading.
        let (distance, rate) = if player.swimming || player.submerged(world) {
            (horizontal.hypot(dy), 1)
        } else if player.feet_fluid(world) == Some(FluidKind::Water) {
            (horizontal, 1)
        } else if player.vertical_speed == 0.0 && player.grounded(world) {
            (horizontal, if movement.sprinting { 10 } else { 0 })
        } else {
            (0.0, 0)
        };
        let travel = if load.over_limit() {
            0
        } else if load.points() <= CarryLoad::NORMAL {
            (distance * 100.0).round() as u32 * rate
        } else {
            let factor = load.exertion_factor();
            let per_cm = if rate == 0 {
                factor - 1.0
            } else {
                factor * rate as f32
            };
            let units =
                (distance * 100_000.0 * per_cm).round() as u32 + u32::from(self.movement_fraction);
            self.movement_fraction = (units % 1000) as u16;
            units / 1000
        };
        let jump = if movement.jumped {
            EXHAUSTION_POINT / if movement.sprinting { 5 } else { 20 }
        } else {
            0
        };
        let cost = if self.chef.effects.active(Benefit::Fullness) {
            self.saturation.discounted_cost(travel + jump)
        } else {
            travel + jump
        };
        spend_food(&mut self.food, &mut self.saturation, cost);
    }

    fn throw_stone(
        &mut self,
        slot: usize,
        player: Player,
        world: &World<DenseSection>,
    ) -> Result<&'static str, &'static str> {
        if self.inventory.held(slot).map(|stack| stack.item) != Some(Item::Stone) {
            return Err("Select a stone to throw");
        }
        if self.projectiles.len() >= MAX_PROJECTILES {
            return Err("Projectile limit reached");
        }
        let projectile = Projectile::launch(player);
        if !projectile.valid(world) {
            return Err("Cannot throw beyond the world boundary");
        }
        self.inventory.take(slot, 1);
        self.projectiles.push(projectile);
        Ok("Stone thrown")
    }

    pub(crate) fn tick_world_rules(
        &mut self,
        tick: u64,
        player: Player,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        added: &[SectionPosition],
        sounds: &mut Vec<WorldSound>,
    ) -> (FluidActivity, FireActivity) {
        self.rules.fluid.begin_tick(tick);
        self.rules.fluid.sections_loaded(added);
        self.rules.signals.sections_loaded(added);
        for position in self.rules.sand.tick(player, world, changed) {
            self.rules.terrain_changed(world, changed, position);
            self.rules.fluid.outlet_topology_changed(position, world);
        }
        let (edits, activity) = self
            .rules
            .fluid
            .updates(world, tick, |position| player.overlaps(position));
        let mut closest = [None; 2];
        for edit in &edits {
            let (index, cue) = if edit.state == COBBLESTONE {
                (0, SoundCue::Fizz)
            } else if !self.rules.fire.is_empty()
                && FluidKind::at(edit.state) == Some(FluidKind::Water)
                && world.block(edit.position) == Some(FIRE)
            {
                (1, SoundCue::Quench)
            } else {
                continue;
            };
            let distance = edit
                .position
                .0
                .into_iter()
                .zip(player.feet)
                .map(|(cell, feet)| (cell as f32 + 0.5 - feet).powi(2))
                .sum::<f32>();
            if distance < 16.0 * 16.0 && closest[index].is_none_or(|(old, _)| distance < old) {
                closest[index] = Some((
                    distance,
                    WorldSound {
                        position: edit.position,
                        cue,
                    },
                ));
            }
        }
        sounds.extend(closest.into_iter().flatten().map(|(_, sound)| sound));
        let quenched = self.rules.apply(world, changed, &edits);
        let (edits, mut fire) = self.rules.fire.updates(world, tick, self.seed);
        self.rules.apply_edits(world, changed, &edits);
        fire.spread -= edits
            .iter()
            .filter(|edit| edit.state == FIRE && world.block(edit.position) != Some(FIRE))
            .count();
        fire.extinguished += quenched;
        for position in self.rules.signals.tick(player, world, changed, sounds) {
            self.rules.sand.notice(position, world);
            if !self.rules.fire.is_empty() {
                self.rules
                    .fire
                    .replace(position, world.block(position) == Some(FIRE));
            }
            self.rules.terrain_changed(world, changed, position);
            if world.block(position).is_some_and(|state| {
                !is_signal_wire(state) && !matches!(state, ACTUATOR | ACTUATOR_ON)
            }) {
                self.rules.fluid.outlet_topology_changed(position, world);
            }
        }
        (activity, fire)
    }

    pub(crate) fn enable_fluid_profile(&mut self, tick: u64) {
        self.rules.fluid.enable_profile(tick);
    }

    pub(crate) fn observe_fluid_profile(&self, activity: &mut FluidActivity) {
        self.rules.fluid.observe(activity);
    }

    pub(crate) fn fluid_sections_evicted(&mut self) {
        self.rules.fluid.clear_incoming();
    }

    fn grow_saplings(
        &mut self,
        tick: u64,
        player: Player,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        if !tick.is_multiple_of(SAPLING_CHECK_TICKS) {
            return;
        }
        let mut uprooted = Vec::new();
        let winter = self.climate_enabled && Season::at(tick) == Season::Winter;
        self.saplings.retain_mut(|sapling| {
            let root = sapling.position;
            let state = match world.sample(root) {
                crate::BlockSample::Resident(state) if is_sapling(state) => state,
                crate::BlockSample::Unresident => return true,
                _ => return false,
            };
            let tree = tree_for(state).expect("plantable tree has a crown definition");
            let Some(soil) = offset(root, -1).and_then(|below| world.block(below)) else {
                return true;
            };
            if !plantable_soil(soil) {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: root,
                        state: AIR,
                    }],
                );
                uprooted.push((root, tree.item));
                return false;
            }
            let soil_position = offset(root, -1).expect("the rooted soil is already loaded");
            let last = sapling
                .last_grown
                .unwrap_or_else(|| sapling.planted_at.unwrap_or(tick));
            let elapsed = tick.saturating_sub(last);
            let nearby = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
                .into_iter()
                .filter_map(|direction| soil_position.checked_offset(direction))
                .any(|at| world.water_presence(at) == Some(true));
            let species = WoodSpecies::for_sapling(tree.item).expect("registered tree species");
            let piped = self.irrigation.watered_roots.contains(&root);
            let live = elapsed.min(SAPLING_CHECK_TICKS);
            let current_rate =
                crate::forestry::growth_rate(species, nearby, piped, sapling.covered, winter);
            let increment = (u64::from(current_rate) * live).saturating_add(
                (elapsed - live).saturating_mul(u64::from(crate::forestry::NATURAL_RATE)),
            );
            sapling.growth = (u64::from(sapling.growth).saturating_add(increment))
                .min(u64::from(crate::forestry::FULL_GROWTH)) as u32;
            sapling.last_grown = Some(tick);
            if sapling.growth < crate::forestry::FULL_GROWTH {
                return true;
            }
            let [x, y, z] = root.0;
            let shape = hash(self.seed ^ y as u64, x, z);
            let mut edits = Vec::new();
            let mut blocked = false;
            tree.canopy_variant(shape >> 8)
                .cells(root, shape, |position, state| {
                    blocked |= world.block(position).is_none_or(|existing| {
                        existing != AIR && position != root && !replaceable_vegetation(existing)
                    }) || player.overlaps(position);
                    edits.push(BlockEdit { position, state });
                });
            if blocked {
                return true;
            }
            self.rules.apply(world, changed, &edits);
            false
        });
        for (position, item) in uprooted {
            self.spawn_drop(position, Stack::new(item, 1), 10);
        }
    }

    pub(crate) fn tick_slaughter(
        &mut self,
        tick: u64,
        player: Player,
        selected: Option<usize>,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        sounds: &mut Vec<WorldSound>,
    ) -> Option<Outcome> {
        let work = self.slaughter?;
        if selected != Some(work.slot)
            || !self.is_alive()
            || self.rest.sleep.is_some()
            || self.inventory.held(work.slot) != Some(work.tool)
            || self
                .target_animal(player, world, tick)
                .is_none_or(|animal| animal.id != work.animal || !animal.slaughterable())
        {
            self.slaughter = None;
            return None;
        }
        if tick.saturating_add(1).saturating_sub(work.started) < SLAUGHTER_TICKS {
            return None;
        }
        self.slaughter = None;

        let animal = self.wildlife.slaughter(work.animal)?;
        let item = animal.kind.carcass().expect("slaughterable land animal");
        self.inventory.wear(work.slot);
        let at = animal.cell_at(tick);
        if animal.kind == AnimalKind::Sheep && !animal.shorn(tick) {
            self.spawn_drop(at, Stack::new(Item::Wool, 1), 10);
        }
        if animal.lead().is_some() {
            self.spawn_drop(at, Stack::new(Item::GrassCord, 1), 10);
        }
        sounds.push(animal.sound(tick, AnimalSound::Death));
        let edit = BlockEdit {
            position: at,
            state: item.block().expect("land carcasses are placeable"),
        };
        if self.can_set_carcass(edit, tick, world) {
            self.rules.apply(world, changed, &[edit]);
        } else {
            self.spawn_drop(at, Stack::new(item, 1), 10);
        }
        Some(Outcome::SurvivalMessage("已屠宰，可把胴体抱到木架钩"))
    }

    pub(crate) fn tick_handwork(
        &mut self,
        next_tick: u64,
        player: Player,
        selected: Option<usize>,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        let Some(work) = self.handwork else {
            return;
        };
        let holding_tool = selected.is_some_and(|slot| match work.slot {
            HeldSlot::Bag(tool_slot) => slot == tool_slot,
            HeldSlot::Offhand => true,
        });
        if !holding_tool
            || !self.is_alive()
            || world.block(work.position) != Some(work.input)
            || self.held(work.slot) != Some(work.tool)
            || player
                .aim(world, Some(self))
                .is_none_or(|hit| hit.block != work.position)
        {
            self.handwork = None;
            return;
        }
        if next_tick.saturating_sub(work.started) < u64::from(work.duration) {
            return;
        }
        self.handwork = None;
        if work.input == crate::content::SIEVE {
            self.finish_screening(work, next_tick);
            return;
        }
        let Some((state, _, _)) = TimedHandwork::recipe(work.input, work.tool.item) else {
            return;
        };
        if let Some(kind) = crate::content::hanging_carcass(work.input)
            .and_then(crate::content::carcass_item)
            .and_then(AnimalKind::from_carcass)
        {
            let products = kind.harvest(true);
            if products
                .iter()
                .flatten()
                .any(|stack| stack.item == Item::Leather)
            {
                self.stone_age_progress.record(StoneAgeTask::ButcherLeather);
            }
            for stack in products.into_iter().flatten().chain(kind.fat()) {
                self.spawn_drop(work.position, stack, 8);
            }
        } else if let Some(raw) = crate::content::cutting_board_input(work.input) {
            let input = self
                .exposed_food_at(work.position)
                .unwrap_or_else(|| Stack::new(raw, 1));
            let Ok(inventory) = self.cutting_inventory(input, work.slot) else {
                return;
            };
            self.take_exposed_food(work.position);
            self.inventory = inventory;
        } else if state == crate::content::CRAFTING_TABLE {
            self.stone_age_progress.workbench_site = Some(work.position);
        } else if self.placed_logs.remove(&work.position) {
            let random = hash(
                self.seed ^ self.drop_sequence,
                work.position.0[0],
                work.position.0[2],
            );
            let flight = Projectile::from_block_face(work.position, work.face, random);
            if let Some(at) = flight.cell() {
                self.spawn_drop(at, Stack::new(Item::Bark, 1), 10).flight = Some(flight);
            }
        } else {
            return;
        }
        self.rules.apply(
            world,
            changed,
            &[BlockEdit {
                position: work.position,
                state,
            }],
        );
        if state != crate::content::CUTTING_BOARD || work.slot == HeldSlot::Offhand {
            Stack::wear_entry(self.held_mut(work.slot));
        }
    }

    pub(crate) fn tick(
        &mut self,
        tick: u64,
        player: Player,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> ObjectActivity {
        let next_tick = tick.saturating_add(1);
        if self.farm_research.advance(world, next_tick) {
            self.stone_age_progress.first_farm_study = true;
            self.crafting
                .set_research_mask(Some(self.farm_research.completed()));
        }
        self.update_food_time(next_tick);
        if self.crafting.is_stone_age() {
            self.chef.tick(
                world,
                &mut self.inventory.food,
                &mut self.bins,
                next_tick,
                &self.chef_prep.inputs,
            );
            self.chef_prep
                .tick(self.seed, next_tick, world, &mut self.inventory.food);
        }
        if self.crafting.is_stone_age() && next_tick.is_multiple_of(20) {
            self.advance_preservation(next_tick, player, world, changed);
        }
        let mut player_contact = [0.0; 2];
        if self.crafting.is_stone_age() {
            for position in self.wildlife.broken_leads(world, player, tick) {
                self.spawn_drop(position, Stack::new(Item::GrassCord, 1), 10);
            }
            if self.rest.sleep.is_none() {
                player_contact = self.wildlife.step_contacts(player, world, tick);
            }
            let cell = BlockPosition(player.feet.map(|coord| coord.floor() as i32));
            let events =
                self.wildlife
                    .tick_husbandry(world, next_tick, self.seed, cell, &mut self.troughs);
            if events.supplied {
                self.stone_age_progress.record(StoneAgeTask::StockTroughs);
            }
            if events.bred {
                self.stone_age_progress.record(StoneAgeTask::BreedAnimals);
            }
            for (at, fed_minutes) in events.manure {
                if self.manure_trays.credit(at, fed_minutes) {
                    changed.insert(at.split().0);
                }
            }
            for position in events.laid_eggs {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position,
                        state: crate::content::CHICKEN_NEST_WITH_EGG,
                    }],
                );
            }
        }
        self.check_sleep(world);
        // Capture sleep before advancing rest, so the final sleep tick is protected as well.
        let asleep = self.rest.sleep.is_some();
        if !self.is_alive() {
            self.carts.detach();
            self.carts.close();
        } else if !asleep {
            let before = self.carts.towing_cell();
            self.carts.advance(player, world);
            if let Some(at) = self.carts.towing_cell()
                && Some(at) != before
                && let Some(cargo) = self.carts.towing_cargo()
            {
                for stack in cargo.iter_mut().flatten() {
                    *stack = self.inventory.food.relocate(*stack, FoodStorage::Air(at));
                }
            }
        }
        let metabolism_divisor = if asleep {
            crate::rest::SLEEP_METABOLISM_DIVISOR
        } else {
            1
        };
        if self.crafting.is_stone_age()
            && self.is_alive()
            && (asleep
                || !self.chef.effects.active(Benefit::Alertness)
                || !next_tick.is_multiple_of(4))
            && self.rest.advance(next_tick)
        {
            self.statuses.insert(
                StatusKind::WellRested,
                Some(next_tick.saturating_add(crate::rest::WELL_RESTED_TICKS)),
            );
        }
        self.statuses
            .retain(|_, expires| expires.is_none_or(|deadline| deadline > next_tick));
        if next_tick.is_multiple_of(20) {
            let mill_requests = self
                .bench_work
                .iter()
                .filter_map(|work| {
                    let at = work.position?;
                    let amount = work.mill_water_request(&self.inventory.food);
                    (amount != 0 && world.block(at).is_some_and(crate::content::is_water_mill))
                        .then_some((at, amount))
                })
                .collect();
            let tree_requests = self
                .saplings
                .iter()
                .filter_map(|tree| {
                    (tree.growth < crate::forestry::FULL_GROWTH
                        && world.block(tree.position).is_some_and(is_sapling)
                        && offset(tree.position, -1)
                            .and_then(|soil| world.block(soil))
                            .is_some_and(plantable_soil))
                    .then_some(tree.position)
                })
                .collect();
            let mut delivery = self.irrigation.pulse_worksites(
                world,
                &mut self.troughs,
                &mut self.mixing,
                mill_requests,
                tree_requests,
                (next_tick / 20) as usize,
            );
            if delivery.watered_paddy {
                self.stone_age_progress.record_farming(FarmingTask::Paddy);
            }
            if !delivery.mill_water.is_empty() {
                for work in &mut self.bench_work {
                    if let Some(at) = work.position
                        && let Some(amount) = delivery.mill_water.remove(&at)
                    {
                        work.receive_mill_water(amount, &self.inventory.food);
                    }
                }
            }
            if !delivery.valved_soils.is_empty() {
                for crop in &mut self.crops {
                    if crop.age < crop.line.crop.grow_ticks()
                        && world.block(crop.position) == Some(crop.state())
                        && offset(crop.position, -1)
                            .is_some_and(|soil| delivery.valved_soils.contains(&soil))
                    {
                        crop.valved_this_crop = true;
                    }
                }
            }
            self.field_watered = delivery.valved_soils.len() as u32;
            let progress = &mut self.stone_age_progress;
            progress.record_field(FieldAchievement::Irrigated, self.field_watered);
            if let Some(tank) = delivery.gravity_fill {
                progress.first_gravity_fill.get_or_insert(tank);
            }
            if let Some(tank) = delivery.lifted_fill {
                progress.first_lifted_fill.get_or_insert(tank);
            }
            if let Some(&soil) = delivery.valved_soils.first() {
                progress.first_sprinkler_delivery.get_or_insert(soil);
            }
            if let Some(tank) = delivery.zones {
                progress.first_irrigation_zones.get_or_insert(tank);
            }
            if let Some(trough) = delivery.trough {
                progress.first_plumbed_trough.get_or_insert(trough);
            }
            if let Some(at) = delivery.tailwater {
                progress.first_used_tailwater.get_or_insert(at);
            }
            if let Some(soil) = delivery.fertilized {
                progress.first_fertilized_soil.get_or_insert(soil);
            }
            if delivery.watered_trees {
                progress.record_farming(FarmingTask::Root);
            }
            if self.irrigation.dam_readings.values().any(|r| r.supply > 0) {
                progress.record_farming(FarmingTask::DamMaterials);
            }
            if let Some((&at, _)) = self
                .irrigation
                .dam_readings
                .iter()
                .find(|(_, reading)| reading.delivered > 0)
            {
                progress.first_operating_dam.get_or_insert(at);
            }
            self.rules
                .farmland
                .update_sprinklers(&self.irrigation.irrigated);
        }
        self.allocate_power(world);
        if !asleep {
            for wheel in &mut self.farm_wheels {
                let center = wheel.wheel.center;
                let reading = self.irrigation.read_drive(world, center).1;
                let routed = if reading.driver.is_some() {
                    Some(crate::farmstead::RoutedWheel {
                        direction: reading.direction,
                        flow: reading.speed,
                    })
                } else {
                    self.irrigation.routed_wheels.get(&center).copied()
                };
                wheel.advance(world, routed);
                let progress = &mut self.stone_age_progress;
                if wheel.turning() {
                    progress.first_turning_wheel.get_or_insert(center);
                }
                if reading.driver == Some(center)
                    && let Some(group) = world.drives.layout().at(center)
                {
                    for &(load, _) in &group.loads {
                        let task = match world.block(load) {
                            Some(state) if crate::content::is_water_mill(state) => {
                                Some(FarmingTask::Mill)
                            }
                            Some(state) if crate::content::is_water_thresher(state) => {
                                Some(FarmingTask::AutoThresh)
                            }
                            Some(state) if crate::content::is_seed_winnower(state) => {
                                Some(FarmingTask::Wind)
                            }
                            Some(state) if crate::large_kiln::bellows_facing(state).is_some() => {
                                Some(FarmingTask::Windbox)
                            }
                            Some(state)
                                if crate::farmstead::mixing::mixer_facing(state).is_some()
                                    && self
                                        .mixing
                                        .mixer(load)
                                        .is_some_and(|mixer| mixer.water != 0) =>
                            {
                                Some(FarmingTask::WaterMix)
                            }
                            _ => None,
                        };
                        if (progress.first_driven_load.is_none()
                            || task.is_some_and(|task| !progress.farming_task_achieved(task)))
                            && self.irrigation.power(world, load) != 0
                        {
                            progress.first_driven_load.get_or_insert(load);
                            if let Some(task) = task {
                                progress.record_farming(task);
                            }
                        }
                    }
                }
            }
        }
        changed.extend(self.troughs.take_dirty().into_iter().map(|at| at.split().0));
        let power = |at| self.irrigation.power(world, at);
        let mut ready_products = Vec::new();
        let at_player = BlockPosition(player.feet.map(|axis| axis.floor() as i32));
        for work in &mut self.bench_work {
            match work.station() {
                CraftingStation::WaterMill(at)
                | CraftingStation::TimberMachine(at)
                | CraftingStation::WaterThresher(at)
                | CraftingStation::SeedWinnower(at) => {
                    work.tick_powered(power(at), &mut self.inventory.food);
                }
                CraftingStation::AdvancedTable(at) => {
                    let drive = if work.accepts_assistance() {
                        power(at)
                    } else {
                        0
                    };
                    if work.tick_advanced(drive, &mut self.inventory.food) {
                        self.stone_age_progress
                            .first_assisted_work
                            .get_or_insert(at);
                    }
                }
                _ => work.tick_with_food(&mut self.inventory.food),
            }
            if work.station().has_crafting_grid() {
                let at = work.position.unwrap_or(at_player);
                ready_products.extend(work.ready_byproducts().map(|stack| (at, stack)));
            }
        }
        for (at, stack) in ready_products {
            self.deliver_work_products(at, [stack]);
        }
        if tick.is_multiple_of(20) && !self.grass_regrowth.is_empty() {
            self.grass_regrowth.retain(|entry| {
                let Some(state) = world.block(entry.position) else {
                    return true;
                };
                let Some(ground) = offset(entry.position, -1).and_then(|below| world.block(below))
                else {
                    return true;
                };
                if state != AIR || ground != GRASS {
                    return false;
                }
                if tick < entry.ready_at {
                    return true;
                }
                let edit = BlockEdit {
                    position: entry.position,
                    state: entry.state,
                };
                if world.fluid_at(entry.position).is_none() && world.accepts_terrain_edit(edit) {
                    self.rules.apply(world, changed, &[edit]);
                }
                false
            });
        }
        if tick.is_multiple_of(20) && !self.lamps.is_empty() {
            let mut edits = Vec::new();
            let mut dropped = Vec::new();
            self.lamps.tick(world, &mut edits, &mut dropped);
            self.rules.apply(world, changed, &edits);
            for (at, lamp) in dropped {
                self.spawn_drop(at, lamp, 10);
            }
        }
        self.tick_drying_ware(tick, world, changed);
        self.tick_drying_racks(tick, world, changed);
        if next_tick.is_multiple_of(20) {
            changed.extend(self.tanning_vats.advance(world).map(|at| at.split().0));
        }
        self.tick_brickwork(tick, world, changed);
        self.tick_kilns(tick, world, changed);
        self.tick_ovens(tick, world, changed);
        self.tick_campfires(tick, world, changed);
        self.tick_charcoal(tick, world, changed);
        let smelting = self.smelting_rules();
        for furnace in &mut self.furnaces {
            furnace.tick(smelting);
        }
        // The west-side smelter inlet belongs to the original automation lab.
        if smelting.iron_enabled() {
            for bin in &mut self.bins {
                bin.tick(&mut self.furnaces, smelting);
            }
        }
        let hopper_moves = step_hoppers(
            &mut self.hoppers,
            &mut self.furnaces,
            &mut self.bins,
            &mut self.drops,
            world,
            smelting,
        );
        let mut activity = ObjectActivity {
            hopper_moves,
            player_contact,
            ..Default::default()
        };
        if let Some(vat) = self.mixing.tick(world, &mut self.irrigation) {
            self.stone_age_progress
                .first_fertilizer_vat
                .get_or_insert(vat);
        }
        let expired_heaters = self.field_heat.refresh(tick, world);
        if !expired_heaters.is_empty() {
            self.rules.apply(world, changed, &expired_heaters);
        }
        let winter = self.climate_enabled && Season::at(tick) == Season::Winter;
        let mut optimal = 0;
        for crop in &mut self.crops {
            let kind = crop.line.crop;
            if crop.age == kind.grow_ticks() {
                continue;
            }
            let soil = offset(crop.position, -1);
            let ground = soil.and_then(|at| world.block(at));
            let field = soil.zip(ground).filter(|&(_, state)| is_farmland(state));
            let soil_moisture = ground.and_then(farmland_moisture).unwrap_or(0);
            let moisture = if kind.requires_adjacent_water() {
                if soil.is_some_and(|soil| has_adjacent_crop_water(world, soil)) {
                    7
                } else {
                    0
                }
            } else if kind == CropKind::Rice
                && soil.is_some_and(|soil| has_adjacent_crop_water(world, soil))
            {
                7
            } else {
                soil_moisture
            };
            let elapsed = next_tick.saturating_sub(crop.planted_at);
            if elapsed != 0 && elapsed.is_multiple_of(crate::crop::TICKS_PER_CROP_SECOND) {
                crop.moisture_samples.add(moisture);
            }
            let start = *crop.starting_fertility.get_or_insert_with(|| {
                field.map_or(crate::soil::NATURAL, |(at, state)| {
                    self.rules.farmland.fertility.get(at, state)
                })
            });
            if moisture == 0 {
                continue;
            }
            let before = crop.state();
            let visual_before = crop.visual_stage();
            let warmed = winter && self.field_heat.covers(crop.position);
            crop.advance_growth(kind.growth_rate(moisture, winter && !warmed, start == 0));
            if crop.age == crop.line.crop.grow_ticks() {
                let [x, y, z] = crop.position.0;
                let season_seed = self.seed
                    ^ crop.line.identity().rotate_left(11)
                    ^ next_tick.rotate_left(32)
                    ^ y as u64;
                let dose = soil.map_or(0, |at| self.mixing.soil_dose(at));
                crop.harvest = Some(Harvest::for_plant(
                    crop.line,
                    start,
                    crop.moisture_samples.rounded(moisture),
                    dose,
                    hash(season_seed, x, z),
                ));
                crop.ripe_soil_moisture = Some(soil_moisture);
            } else if start == crate::soil::RICH
                && (!winter || warmed)
                && moisture >= 6
                && !crop.moisture_samples.is_empty()
                && crop.moisture_samples.rounded(moisture) == 7
                && field.is_some_and(|(soil, _)| {
                    self.mixing.soil_dose(soil) == crate::farmstead::mixing::FULL_DOSE
                })
            {
                optimal += 1;
            }
            if warmed {
                self.stone_age_progress
                    .first_warmed_crop
                    .get_or_insert(crop.position);
            }
            if before != crop.state() {
                self.rules.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: crop.position,
                        state: crop.state(),
                    }],
                );
            } else if visual_before != crop.visual_stage() {
                changed.insert(crop.position.split().0);
            }
        }
        if self.crafting.is_stone_age() {
            self.field_optimal = optimal;
            self.stone_age_progress
                .record_field(FieldAchievement::Optimal, optimal);
            if self.crafting.backpack().is_some() {
                self.stone_age_progress
                    .record_farming(FarmingTask::BackpackEquipped);
            }
            if next_tick.is_multiple_of(20) {
                if !self
                    .stone_age_progress
                    .farming_task_achieved(FarmingTask::GateCore)
                    && self.inventory.count(Item::WoodenDamGate) > 0
                    && self.inventory.count(Item::DamOutlet) > 0
                    && (self.inventory.count(Item::RoughMasonry) > 0
                        || self.inventory.count(Item::MasonryBundle) > 0)
                {
                    self.stone_age_progress
                        .record_farming(FarmingTask::DamMaterials);
                }
                self.record_field_stocks();
                self.record_field_storage();
            } else if hopper_moves != 0 {
                self.record_field_storage();
            }
        }
        let leaves = crate::forestry::decay(
            &mut self.decaying_leaves,
            world,
            &self.placed_logs,
            &self.placed_leaves,
            tick,
        );
        if !leaves.is_empty() {
            self.rules.apply(world, changed, &leaves);
        }
        self.grow_saplings(next_tick, player, world, changed);
        let alive = self.is_alive();
        let hotbar_before: [_; 9] = std::array::from_fn(|slot| self.inventory.held(slot));
        let stone_age = self.crafting.is_stone_age();
        let mut carried = (stone_age && !self.drops.is_empty()).then(|| self.carry_load());
        let progress = &mut self.stone_age_progress;
        self.drops.retain_mut(|drop| {
            drop.landing_from = None;
            drop.slide_from = None;
            if drop.stack.count == 0 {
                return false;
            }
            drop.age += 1;
            if drop.age >= DROP_LIFETIME {
                self.portable_stores.discard(drop.stack);
                activity.drops_expired += 1;
                return false;
            }
            drop.lockout = drop.lockout.saturating_sub(1);
            if let Some(flight) = &mut drop.flight {
                match flight.tick(world) {
                    Flight::Moving => {
                        drop.position = flight.cell().expect("moving drop stays in the world")
                    }
                    Flight::Dropped(position, scatter) => {
                        let from = flight.interpolation_origin();
                        drop.animation_seed = Some(drop.phase_seed());
                        drop.position = position;
                        drop.scatter = Some(scatter);
                        drop.landing_from = Some(from);
                        drop.flight = None;
                    }
                    Flight::Gone => {
                        drop.landing_from = Some(flight.interpolation_origin());
                        drop.flight = None;
                    }
                }
            } else if let Some(below) = offset(drop.position, -1)
                && world.block(below).is_some_and(|state| {
                    !is_solid(state) || FluidKind::at(state) == Some(FluidKind::Lava)
                })
            {
                drop.position = below;
            }
            if world
                .block(drop.position)
                .is_some_and(|state| state == FIRE || FluidKind::at(state) == Some(FluidKind::Lava))
            {
                self.portable_stores.discard(drop.stack);
                activity.drops_burned += 1;
                return false;
            }
            if alive && drop.lockout == 0 && player.reaches_drop(drop.center()) {
                let original = drop.stack;
                let load = self.portable_stores.load(original.single(), false);
                let offered = carried.map_or(original.count, |current| {
                    current.pickup_count(original.count, load)
                });
                if offered == 0 {
                    return true;
                }
                let left = self.inventory.deposit(original.with_count(offered));
                let picked_up = offered - left;
                if let Some(current) = &mut carried {
                    current.add(load, picked_up);
                }
                drop.stack = original.food_suffix(picked_up);
                if picked_up != 0 {
                    if stone_age {
                        progress.acquire(drop.stack.item);
                    }
                    activity.drop_pickups.push(GroundDrop {
                        stack: original.with_count(picked_up),
                        ..*drop
                    });
                    if drop.from_cleaning_grain {
                        progress.record_farming(FarmingTask::Sort);
                    }
                    if let Some(source) = drop.wild_seed_source
                        && let Some(seed) = seed_source_line(original)
                        && progress.seed_source(seed.crop).is_none()
                    {
                        progress.seed_sources.push(SeedTrip {
                            crop: seed.crop,
                            source,
                        });
                    }
                }
            }
            drop.stack.count != 0
        });
        self.coalesce_ground_drops(world);
        activity.hotbar_pickups = std::array::from_fn(|slot| {
            let after = self.inventory.held(slot)?;
            match hotbar_before[slot] {
                None => Some(HotbarPickup::NewStack),
                Some(before) if after.count > before.count => Some(HotbarPickup::StackIncreased),
                _ => None,
            }
        });
        let mut impacts = Vec::new();
        self.projectiles
            .retain_mut(|projectile| match projectile.tick(world) {
                Flight::Moving => true,
                Flight::Dropped(position, scatter) => {
                    let previous = projectile
                        .lodged_in()
                        .is_none()
                        .then(|| projectile.interpolation_origin());
                    impacts.push((position, scatter, previous));
                    false
                }
                Flight::Gone => false,
            });
        for (position, scatter, previous) in impacts {
            let drop = self.spawn_drop(position, Stack::new(Item::Stone, 1), 5);
            drop.scatter = Some(scatter);
            drop.landing_from = previous;
        }
        if alive {
            let mut wet = false;
            let mut touching_fire = false;
            for block in player.body_blocks() {
                if let Some(state) = world.block(block) {
                    let fluid = world.fluid_at(block).map(crate::FluidState::kind);
                    wet |= fluid == Some(FluidKind::Water);
                    touching_fire |= state == FIRE
                        || crate::content::lit_campfire(state)
                        || state == crate::content::CHARCOAL_LIT
                        || fluid == Some(FluidKind::Lava);
                }
            }
            let burn = self.vitals.tick_fire(wet, touching_fire, asleep);
            let drown = self.vitals.breathe(player.submerged(world), asleep);
            let effects = &mut self.chef.effects;
            if effects.active(Benefit::Balance)
                && tick.is_multiple_of(u64::from(metabolism_divisor))
            {
                effects.saved_metabolism += 1;
            }
            let spare = effects.saved_metabolism >= WORLD_DAY_TICKS
                && tick > 0
                && tick.is_multiple_of(WORLD_DAY_TICKS * u64::from(metabolism_divisor) / 4);
            if spare {
                effects.saved_metabolism -= WORLD_DAY_TICKS;
            }
            self.nutrition.tick_food(tick, metabolism_divisor, spare);
            if tick > 0
                && tick.is_multiple_of((WORLD_DAY_TICKS / 12) * u64::from(metabolism_divisor))
                && self.statuses.contains_key(&StatusKind::WaterborneIllness)
            {
                self.nutrition.drain_water();
            }
            let food = if tick.is_multiple_of(u64::from(metabolism_divisor)) {
                let malnourished = self.malnourished();
                if self.chef.effects.active(Benefit::Recovery) {
                    self.vitals.tick_meal(
                        &mut self.food,
                        &mut self.saturation,
                        asleep,
                        malnourished,
                        true,
                    )
                } else {
                    self.vitals.tick_food(
                        &mut self.food,
                        &mut self.saturation,
                        asleep,
                        malnourished,
                    )
                }
            } else {
                None
            };
            let exposure = self.tick_exposure(tick, player, world, metabolism_divisor);
            activity.damage = food.or(drown).or(burn).or(exposure);
            if !self.is_alive() {
                self.drop_death_inventory(player);
            }
        }
        self.chef.effects.tick();
        activity
    }

    pub(crate) fn restore_farmland(
        &mut self,
        blocks: &BTreeSet<BlockPosition>,
    ) -> Result<(), &'static str> {
        self.rules.farmland.restore(blocks)
    }

    pub(crate) fn tick_farmland(
        &mut self,
        tick: u64,
        terrain: Option<TerrainPreview<'_>>,
        water_presence_changed: &[BlockPosition],
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) {
        let rain_terrain = terrain.filter(|_| self.climate_enabled);
        self.rules
            .farmland
            .notice_water_presence(water_presence_changed);
        let edits = self
            .rules
            .farmland
            .tick(world, tick, self.seed, rain_terrain);
        self.rules.apply(world, changed, &edits);
    }
}

fn cellar_storage(world: &World<DenseSection>, at: BlockPosition) -> FoodStorage {
    if matches!(
        world.cellar_survey(at),
        crate::cellar::Survey::Formed { .. }
    ) {
        FoodStorage::Cellar(at)
    } else {
        FoodStorage::Air(at)
    }
}

fn offset(block: BlockPosition, y: i32) -> Option<BlockPosition> {
    block.checked_offset([0, y, 0])
}

impl WorldRules {
    fn apply(
        &mut self,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        edits: &[BlockEdit],
    ) -> usize {
        let mut quenched = 0;
        for edit in edits {
            if edit.state == FIRE {
                self.fire.replace(edit.position, true);
            } else if !self.fire.is_empty() && world.block(edit.position) == Some(FIRE) {
                self.fire.replace(edit.position, false);
                quenched += usize::from(FluidKind::at(edit.state) == Some(FluidKind::Water));
            }
        }
        self.apply_edits(world, changed, edits);
        quenched
    }

    fn apply_edits(
        &mut self,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        edits: &[BlockEdit],
    ) {
        self.farmland.notice(world, edits);
        // Water level changes use local notices. A changed barrier can redirect more distant flow.
        let outlet_changes: Vec<_> = edits
            .iter()
            .filter_map(|edit| {
                let before = world.block(edit.position)?;
                let barrier = |state| {
                    !crate::content::is_wheel_rim(state)
                        && FluidKind::at(state).is_none()
                        && !matches!(state, AIR | FIRE)
                };
                (barrier(before) != barrier(edit.state)).then_some(edit.position)
            })
            .collect();
        self.sand.apply(world, changed, edits);
        for edit in edits {
            self.terrain_changed(world, changed, edit.position);
        }
        for position in outlet_changes {
            self.fluid.outlet_topology_changed(position, world);
        }
    }

    fn terrain_changed(
        &mut self,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        position: BlockPosition,
    ) {
        self.fluid.notice(position, world);
        self.signals.notice(position, world);
        if self.fire.is_empty() {
            return;
        }
        for fire in std::iter::once(position).chain(fire::neighbors_of(position)) {
            if world.block(fire) == Some(FIRE) && fire::lost_support(world, fire) {
                self.fire.replace(fire, false);
                self.sand.apply(
                    world,
                    changed,
                    &[BlockEdit {
                        position: fire,
                        state: AIR,
                    }],
                );
                self.fluid.notice(fire, world);
                self.signals.notice(fire, world);
            }
        }
    }
}

fn seed_source_line(stack: Stack) -> Option<SeedLine> {
    if stack.item == Item::CottonBoll {
        stack.produce_line()
    } else {
        stack.planting_line()
    }
}

fn harvest_seed_count(degraded: bool) -> u16 {
    if degraded { 1 } else { 2 }
}

fn cultivated_drops(line: SeedLine, harvest: Option<Harvest>) -> Vec<Stack> {
    let Some(ready) = harvest else {
        let planting_material = if line.crop == CropKind::SugarCane {
            Stack::crop_produce(line, 1)
        } else {
            Stack::seeds(line, 1)
        };
        return vec![planting_material];
    };
    let mut drops = vec![Stack::crop_produce(line, ready.units)];
    if !matches!(line.crop, CropKind::Cotton | CropKind::SugarCane) {
        drops.push(Stack::seeds(line, harvest_seed_count(ready.degraded)));
    }
    if ready.residue
        && let Some((item, _)) = line.crop.harvest_residue()
    {
        drops.push(Stack::new(item, 1));
    }
    drops
}

pub(crate) fn has_adjacent_crop_water(world: &World<DenseSection>, soil: BlockPosition) -> bool {
    [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
        .into_iter()
        .filter_map(|offset| soil.checked_offset(offset))
        .any(|neighbor| world.water_presence(neighbor) == Some(true))
}

fn drops_for(state: BlockState) -> Result<Vec<Stack>, &'static str> {
    if let Some((fixture, _)) = crate::kitchen::Fixture::decode(state) {
        if fixture == crate::kitchen::Fixture::Stew {
            return Ok(vec![
                Stack::new(Item::KitchenStove, 1),
                Stack::new(Item::KitchenBoilingPot, 1),
            ]);
        }
        return Ok(vec![Stack::new(fixture.item(), 1)]);
    }
    if crate::content::is_chef_ware(state) {
        let item = Item::ALL
            .iter()
            .copied()
            .find(|item| item.block() == Some(state))
            .expect("registered ceramic ware");
        return Ok(vec![Stack::new(item, 1)]);
    }
    if let Some(item) = match state {
        crate::content::PAVING_BRICKS => Some(Item::PavingBrick),
        state if crate::content::irrigation_brick_facing(state).is_some() => {
            Some(Item::IrrigationBrick)
        }
        crate::content::LIMESTONE => Some(Item::Limestone),
        crate::content::NATIVE_COPPER_ORE => Some(Item::NativeCopper),
        crate::content::MORTARED_BRICKS => Some(Item::MortaredBricks),
        crate::content::ROUGH_MASONRY => Some(Item::RoughMasonry),
        _ => None,
    } {
        return Ok(vec![Stack::new(item, 1)]);
    }
    use crate::content::{DRY_GRAIN_JAR, WET_GRAIN_JAR, is_large_grain_jar};
    if is_large_grain_jar(state) {
        return Ok(vec![Stack::new(Item::LargeGrainJar, 1)]);
    }
    if state == WET_GRAIN_JAR {
        return Ok(vec![Stack::new(Item::WetLargeGrainJar, 1)]);
    }
    if state == DRY_GRAIN_JAR {
        return Ok(vec![Stack::new(Item::DryLargeGrainJar, 1)]);
    }
    if crate::oven::is_core(state) {
        return Ok(vec![Stack::new(Item::BrickOven, 1)]);
    }
    if crate::content::large_kiln_core(state).is_some() {
        return Ok(vec![Stack::new(Item::LargeKilnCore, 1)]);
    }
    if crate::content::is_brick_mold(state) {
        return Ok(vec![Stack::new(Item::BrickMold, 1)]);
    }
    if crate::content::brick_dryer_core(state).is_some() {
        return Ok(vec![Stack::new(Item::BrickDryerCore, 1)]);
    }
    if crate::content::brick_charcoal_pit(state).is_some() {
        return Ok(vec![Stack::new(Item::BrickCharcoalPit, 1)]);
    }
    if crate::content::kiln_core(state).is_some() {
        return Ok(vec![Stack::new(Item::KilnCore, 1)]);
    }
    if state == crate::content::DRY_ADOBE {
        return Ok(vec![Stack::new(Item::WetAdobe, 1)]);
    }
    if let Some(item) = crate::content::placed_cup_item(state) {
        return Ok(vec![Stack::new(item, 1)]);
    }
    if crate::fence::Gate::at(state).is_some() {
        return Ok(vec![Stack::new(Item::FenceGate, 1)]);
    }
    if crate::content::waymarker_direction(state).is_some() {
        return Ok(vec![Stack::new(Item::StoneWaymarker, 1)]);
    }
    if let Some(pile) = BrickPile::decode(state) {
        let mut drops = Vec::new();
        if pile.dry > 0 {
            drops.push(pile.dry_stack(u16::from(pile.dry)))
        }
        if pile.wet > 0 {
            drops.push(Stack::new(Item::WetBrick, u16::from(pile.wet)))
        }
        return Ok(drops);
    }
    if state == crate::content::SIEVE {
        return Ok(vec![
            Stack::new(Item::SieveFrame, 1),
            Stack::new(Item::LeatherMesh, 1),
        ]);
    }
    if let Some(item) = crate::content::carcass_item(state) {
        return Ok(vec![Stack::new(item, 1)]);
    }
    if crate::content::is_chicken_nest(state) {
        let mut drops = vec![Stack::new(Item::ChickenNest, 1)];
        if state == crate::content::CHICKEN_NEST_WITH_EGG {
            drops.push(Stack::new(Item::Egg, 1));
        }
        return Ok(drops);
    }
    if crate::content::is_cutting_board(state) {
        let mut drops = vec![Stack::new(Item::CuttingBoard, 1)];
        drops.extend(crate::content::cutting_board_input(state).map(|raw| Stack::new(raw, 1)));
        return Ok(drops);
    }
    if let Some(crop) = CropKind::ALL
        .into_iter()
        .find(|crop| crop.blocks()[0] == state)
    {
        let line = SeedLine::standard(crop);
        if matches!(crop, CropKind::Cotton | CropKind::SugarCane) {
            let count = if crop == CropKind::SugarCane { 2 } else { 1 };
            return Ok(vec![Stack::crop_produce(line, count)]);
        }
        let mut drops = vec![Stack::seeds(line, 1)];
        if crop != CropKind::Wheat {
            drops.push(Stack::new(crop.produce(), 1));
        }
        return Ok(drops);
    }
    if is_cultivated_crop(state)
        && let Some((crop, _)) = crate::crop_stage_for_block(state)
    {
        let line = SeedLine::standard(crop);
        return Ok(cultivated_drops(
            line,
            is_ripe_crop(state).then(|| Harvest::for_plant(line, crate::soil::NATURAL, 4, 0, 0)),
        ));
    }
    if let Some(tree) = tree_for(state) {
        return Ok(vec![Stack::new(tree.item, 1)]);
    }
    if let Some(species) = WoodSpecies::from_lumber_block(state) {
        return Ok(vec![Stack::lumber(species, 1)]);
    }
    if let Some(log) = crate::content::log_item(state) {
        return Ok(vec![Stack::new(log, 1)]);
    }
    let item = match state {
        STONE | ANDESITE | TUFF => Item::Stone,
        COBBLESTONE => Item::Cobblestone,
        DIRT | GRASS => Item::Dirt,
        state if is_farmland(state) => Item::Dirt,
        SAND => Item::Sand,
        crate::content::SALTY_SAND => Item::SaltySand,
        COAL_ORE => Item::Coal,
        IRON_ORE => Item::IronOre,
        FURNACE => Item::Furnace,
        STONE_BOUND_CHEST => Item::StoneBoundChest,
        state if crate::content::is_butcher_rack(state) => return Ok(Vec::new()),
        WOODEN_BOX => Item::WoodenBox,
        crate::content::CERAMIC_JAR => Item::CeramicJar,
        state if crate::content::is_grain_cabinet(state) => Item::GrainCabinet,
        state if crate::content::root_water_outlet(state).is_some() => Item::RootWaterOutlet,
        crate::content::DRYING_RACK => Item::DryingRack,
        state if crate::cellar::is_shelf(state) => Item::CellarShelf,
        state if crate::large_kiln::bellows_facing(state).is_some() => Item::WoodenBellows,
        state if crate::content::is_advanced_workbench(state) => Item::AdvancedWorkbench,
        state if crate::farmstead::is_waterwheel(state) => Item::WoodenWaterwheel,
        state if crate::farmstead::transmission::part(state) => {
            crate::farmstead::transmission::part_item(state).unwrap()
        }
        state if crate::content::is_water_mill(state) => Item::WaterMill,
        state if crate::content::is_water_thresher(state) => Item::WaterThresher,
        state if crate::content::is_seed_winnower(state) => Item::SeedWinnower,
        state if crate::farmstead::timber::is_part(state) => Item::WoodTimberMachine,
        crate::content::WIDE_WATER_PIPE..=crate::content::WIDE_WATER_PIPE_Y => {
            Item::WideWoodenWaterPipe
        }
        crate::content::WOODEN_WATER_JUNCTION..=crate::content::WOODEN_WATER_JUNCTION_WEST => {
            Item::WoodenWaterJunction
        }
        crate::content::DAM_OUTLET..=crate::content::DAM_OUTLET_WEST => Item::DamOutlet,
        crate::content::WOODEN_WATER_MERGER..=crate::content::WOODEN_WATER_MERGER_WEST => {
            Item::WoodenWaterMerger
        }
        state if crate::farmstead::dam::is_gate(state) => Item::WoodenDamGate,
        state if breeding::is_part(state) => Item::BreedingTable,
        crate::content::WOODEN_LOOM..=crate::content::WOODEN_LOOM_WEST => Item::WoodenLoom,
        state if crate::content::wooden_press_filter(state) == Some(true) => {
            return Ok(vec![
                Stack::new(Item::WoodenPress, 1),
                Stack::new(Item::FilterCloth, 1),
            ]);
        }
        state if crate::content::wooden_press_filter(state) == Some(false) => Item::WoodenPress,
        crate::content::WOODEN_WATER_TANK => Item::WoodenWaterTank,
        crate::content::COMPOST_BIN => Item::CompostBin,
        state if crate::farmstead::mixing::mixer_facing(state).is_some() => Item::WaterMixer,
        state if crate::farmstead::mixing::is_vat(state) => Item::FertilizerVat,
        state if crate::farmstead::heat::is_heater(state) => Item::FieldHeater,
        crate::content::WOODEN_FLUME..=crate::content::WOODEN_FLUME_WEST => Item::WoodenFlume,
        crate::content::WOODEN_WATER_PIPE..=crate::content::WOODEN_WATER_PIPE_Y => {
            Item::WoodenWaterPipe
        }
        crate::content::WOODEN_WATER_VALVE..=crate::content::WOODEN_WATER_VALVE_OPEN_Z => {
            Item::WoodenWaterValve
        }
        crate::content::WOODEN_SPRINKLER..=crate::content::WOODEN_SPRINKLER_WEST => {
            Item::WoodenSprinkler
        }
        crate::content::IRRIGATION_BRICK..=crate::content::IRRIGATION_BRICK_WEST => {
            Item::IrrigationBrick
        }
        HOPPER => Item::Hopper,
        SPRING => return Err("Water requires a container"),
        LAVA_SOURCE => return Err("Lava requires a container"),
        SIGNAL_SWITCH | SIGNAL_SWITCH_ON => Item::SignalSwitch,
        SIGNAL_WIRE..=SIGNAL_WIRE_MAX => Item::SignalWire,
        ACTUATOR | ACTUATOR_ON => Item::Actuator,
        WILD_GRASS => Item::Seeds,
        crate::content::RIVER_GRASS => Item::Seagrass,
        crate::content::KELP => Item::Kelp,
        MODULE_SMELTER => return Ok(Vec::new()),
        FOUNDATION => return Err("Foundation cannot be mined"),
        _ => catalog_items()
            .filter_map(|(_, item)| item)
            .find(|&item| item.block() == Some(state))
            .ok_or("No harvestable block")?,
    };
    Ok(vec![Stack::new(item, 1)])
}

pub(crate) fn meal_container(item: Item, stone_age: bool) -> Option<Item> {
    if item.is_retired() {
        return None;
    }
    if let Some(vessel) = crate::kitchen::serving_vessel(item) {
        return Some(vessel);
    }
    match item {
        Item::WaterCup | Item::BoiledWaterCup | Item::MilkCup => Some(Item::Cup),
        Item::GlassRawWater | Item::GlassBoiledWater | Item::GlassMilk => Some(Item::GlassCup),
        Item::FruitPlate | Item::HomestyleMeal => Some(Item::Bowl),
        Item::Porridge
        | Item::MeatSoup
        | Item::FishSoup
        | Item::RicePorridge
        | Item::SoyPorridge
        | Item::FishStew
        | Item::GrainPotatoMash
        | Item::SweetBeanMash
        | Item::VegetableMushroomSoup
        | Item::FishVegetableSoup
        | Item::BeefSoup
        | Item::MuttonSoup
        | Item::PorkSoup
        | Item::ChickenSoup
        | Item::CookedRice
            if stone_age =>
        {
            Some(Item::Bowl)
        }
        _ => None,
    }
}

pub(crate) fn guide_entries(stone_age: bool, entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method::*, Part, Role::*, Variant};
    let wood_inputs = crate::content::RAW_LOGS;
    let peeled_inputs = crate::content::PEELED_LOGS;
    let wood_variants = wood_inputs
        .iter()
        .copied()
        .zip(peeled_inputs.iter().copied());
    let mut guide = |method, title, source, parts, note| {
        let mut result = Entry::from_rule(method, title, source, parts);
        result.note = note;
        entries.push(result);
    };
    if stone_age {
        guide(
            Gathering,
            "摘嫩菜豆荚",
            SURVIVAL,
            vec![Part::one(Product, Item::TenderBeanPod, 2)],
            "菜豆尚嫩时空手右键摘荚。采完本茬后重新长。留到成熟可采干菜豆。",
        );
        for (title, item) in [
            ("采集石灰岩", Item::Limestone),
            ("采集自然铜", Item::NativeCopper),
        ] {
            guide(
                Gathering,
                title,
                "terrain/geology.rs",
                vec![
                    Part::one(Tool, Item::StonePick, 1),
                    Part::one(Product, item, 1),
                ],
                "用石镐从裸露岩面或浅层岩石采集。",
            );
        }
        guide(
            Gathering,
            "采集砂土",
            "terrain/geology.rs",
            vec![Part::one(Product, Item::CoarseDirt, 1)],
            "在干旱灌丛找夹碎石的褐色表土，徒手或用石锹挖取。用装好筛网的手筛架可筛出细砂。",
        );
        guide(
            Processing,
            "标记煤层露头",
            "survival.rs",
            vec![Part::one(Input, Item::StoneWaymarker, 1)],
            "手持石路标，对准煤层露头放置。可在地图上找到标记。",
        );
    }
    const SURVIVAL: &str = "survival.rs";
    guide(
        Gathering,
        "Mine exposed iron ore",
        SURVIVAL,
        vec![
            Part::one(Tool, Item::StonePick, 1),
            Part::one(Product, Item::IronOre, 1),
        ],
        "寻找地表露头，或到地下探查矿脉。",
    );
    if !stone_age {
        return;
    }
    guide(
        Gathering,
        "Starting ration",
        SURVIVAL,
        vec![Part::one(
            Product,
            STARTING_RATION.item,
            STARTING_RATION.count,
        )],
        "新建石器时代世界时随身携带。",
    );
    for (title, input, output, note) in [
        (
            "Gather grass fibers",
            None,
            Item::GrassFiber,
            "徒手采集普通草丛或蕨。",
        ),
        (
            "Cut dry grass",
            Some(Item::StoneKnife),
            Item::DryGrass,
            "用小石刀割普通草丛。",
        ),
        (
            "Break tree leaves",
            None,
            Item::Stick,
            "打落树叶后，拾取掉下的木棍。",
        ),
        (
            "Break tree leaves",
            None,
            Item::T0Leaf,
            "打落树叶有机会拾到叶片。",
        ),
        (
            "Dig gravel or sand",
            None,
            Item::Pebble,
            "挖沙或沙砾后拾取掉落的小石头。",
        ),
        (
            "Gather riverbed clay",
            None,
            Item::Clay,
            "在浅水河床挖黏土。",
        ),
        (
            "Mine exposed rock",
            Some(Item::StonePick),
            Item::Stone,
            "用石镐开采石头、安山岩或凝灰岩。",
        ),
        (
            "剪取带芽叶枝",
            Some(Item::StoneKnife),
            Item::TreeCutting,
            "用小石刀从活树冠取带芽叶枝。用石斧从树干基部砍倒冠顶完整的树，也能得到带芽叶枝。",
        ),
        (
            "采苹果",
            None,
            Item::Apple,
            "夏秋对准结果橡树叶下的熟苹果，用使用键摘取。采后等一个游戏日可再结果。",
        ),
        (
            "Draw a cup of raw water",
            Some(Item::Cup),
            Item::WaterCup,
            "手持空杯，在岸边对准淡水取水。",
        ),
    ] {
        let mut parts = vec![Part::one(Product, output, 1)];
        parts.extend(
            input.map(|item| Part::one(if item == Item::Cup { Input } else { Tool }, item, 1)),
        );
        guide(Gathering, title, SURVIVAL, parts, note);
    }
    if stone_age {
        guide(
            Processing,
            "放置草床",
            SURVIVAL,
            vec![Part::one(Station, Item::StrawBed, 1)],
            "在同层相邻两格平地放下草床。右键选择睡多久，可缓解疲劳。",
        );
        guide(
            Processing,
            "放置木架钩",
            SURVIVAL,
            vec![Part::one(Station, Item::ButcherRack, 1)],
            "在平整的实心顶面放下木架钩，上方留出两格。可把胴体挂在钩上分切。",
        );
    }
    let axe = Part::options(Tool, &[Item::CrudeStoneTool, Item::StoneAxe], 1);
    guide(
        Gathering,
        "Chop natural timber",
        SURVIVAL,
        vec![axe.clone(), Part::options(Product, wood_inputs, 1)],
        "砍倒树干后拾取对应树种的原木。",
    );
    let mut peel = Entry::from_rule(
        Processing,
        "Peel a placed log",
        SURVIVAL,
        vec![axe.clone(), Part::one(Product, Item::Bark, 1)],
    );
    peel.variants = wood_variants
        .into_iter()
        .map(|(wood, peeled)| {
            let (_, ticks, _) =
                TimedHandwork::recipe(wood.block().expect("raw log block"), Item::CrudeStoneTool)
                    .expect("peeling handwork");
            Variant {
                input: vec![wood],
                output: Stack::new(peeled, 1),
                ticks,
            }
        })
        .collect();
    peel.note = "放下原木，再用工具对准并按住右键。去皮木段留在原处，树皮从操作面掉落。";
    let mut carve = Entry::from_rule(
        Processing,
        "Carve a workbench",
        SURVIVAL,
        vec![
            Part::options(Input, &peeled_inputs, 1),
            axe,
            Part::one(Product, Item::CraftingTable, 1),
        ],
    );
    let (_, ticks, _) =
        TimedHandwork::recipe(STRIPPED_LOG, Item::CrudeStoneTool).expect("workbench handwork");
    carve.ticks = Some(ticks);
    carve.note = "用工具对准去皮木段并按住右键，在原地雕成工作台。";
    guide(
        Processing,
        "Water a field by hand",
        SURVIVAL,
        vec![
            Part::one(Input, Item::WaterCup, 1),
            Part::one(Returned, Item::Cup, 1),
        ],
        "持杯装生水右键耕地或已播种的作物。湿度升两级，最高到 5。返还空杯，湿度 5 及以上不耗水。",
    );
    for crop in CropKind::ALL {
        let [wild, ..] = crop.blocks();
        let products = drops_for(wild)
            .unwrap_or_default()
            .into_iter()
            .map(|stack| Part::one(Product, stack.item, stack.count))
            .collect();
        guide(
            Gathering,
            crop.label(),
            "crop.rs",
            products,
            match crop {
                CropKind::Cotton => "采下野棉可得棉铃。棉铃放进合成格可分出棉籽和棉絮。",
                CropKind::SugarCane => "在水岸割成熟蔗，拾取茎段。保留根部时可继续长。",
                _ => "采下野生植株，拾取掉落物。",
            },
        );
        let mut parts = vec![Part::one(Input, crop.planting_item(), 1)];
        if crop.planting_item() == Item::Seeds {
            parts.push(Part::one(Tool, Item::Hoe, 1));
        }
        parts.push(Part::crop_yield(crop));
        if !matches!(crop, CropKind::Cotton | CropKind::SugarCane) {
            parts.push(Part::one(Product, Item::Seeds, harvest_seed_count(false)));
        }
        if let Some((item, probability)) = crop.harvest_residue() {
            parts.push(Part::harvest_residue(item, probability));
        }
        guide(
            Gathering,
            crop.label(),
            "crop.rs",
            parts,
            match crop {
                CropKind::Rice => {
                    "在同层贴水或有含管砖侧灌的耕地播种。湿度为 0 时暂停，复水续长。满湿约 300 秒，整收每株另得一份长秆。"
                }
                CropKind::Cotton => "播棉籽，成熟后收棉铃。分离棉铃可得同品系的棉籽和棉絮。",
                CropKind::SugarCane => {
                    "手持甘蔗，在同层紧邻水格的土、沙或耕地播种。收割后根可再生。"
                }
                _ => "在耕地播种，成熟后采收。所列为普通品系用清水种植的单株产量。",
            },
        );
    }
    guide(
        Gathering,
        "连秆取麦捆",
        SURVIVAL,
        vec![
            Part::one(Tool, Item::StoneScythe, 1),
            Part::one(Product, Item::WheatSheaf, 1),
        ],
        "持石镰蹲下右键切换到连秆打捆，再右键收同层 3×3 的成熟小麦。麦捆保留实际收成和种批并直接入包。",
    );
    const SCYTHE_NOTE: &str = "石镰默认留茬。右键收同层 3×3 内的同种成熟株，主产物直接入包，原株从 0% 复长。每株耗一点耐久，背包装不下时保留没有收割的植株。";
    let mut stubble = vec![Part::one(Tool, Item::StoneScythe, 1)];
    stubble.extend(CropKind::ALL.map(Part::crop_yield));
    guide(Gathering, "留茬收割", SURVIVAL, stubble, SCYTHE_NOTE);
    if stone_age {
        guide(
            Processing,
            "Store seeds in a seed bag",
            SURVIVAL,
            vec![
                Part::one(Station, Item::SeedBag, 1),
                Part::one(Input, Item::Seeds, 0),
            ],
            "主手持种子袋右键打开。袋内有 18 格，Shift 点击可快速转移种子。",
        );
    }
    if stone_age {
        let cabinet = CraftingStation::GrainCabinet(BlockPosition([0; 3]));
        let accepted: Vec<_> = Item::ALL
            .iter()
            .copied()
            .filter(|&item| cabinet.accepts_storage(item))
            .collect();
        guide(
            Storage,
            "存取农产",
            SURVIVAL,
            vec![
                Part::one(Station, Item::GrainCabinet, 1),
                Part::options(Input, &accepted, 0),
            ],
            "将储粮柜放在实心顶面，右键打开。Shift 点击可快速存取。",
        );
        guide(
            Storage,
            "牵引木车与装卸",
            SURVIVAL,
            vec![Part::one(Station, Item::WoodenCart, 1)],
            "停稳后右键打开货箱，可手动取放或点「一键装车」装主背包与已装备背包里的散货。关箱后蹲下右键牵车或停车。载货行四格后停车卸货可记运输。",
        );
        let grain_jar = CraftingStation::LargeGrainJar(BlockPosition([0; 3]));
        let dry_goods: Vec<_> = Item::ALL
            .iter()
            .copied()
            .filter(|&item| grain_jar.accepts_storage(item))
            .collect();
        guide(
            Storage,
            "大陶罐存取干粮",
            SURVIVAL,
            vec![
                Part::one(Station, Item::LargeGrainJar, 1),
                Part::options(Input, &dry_goods, 0),
            ],
            "将带盖大陶罐放在实心顶面，右键开盖。27 格可存种子、干谷、豆和粗麦粉。Shift 点击可快速存取。",
        );
        guide(
            Processing,
            "给圈舍补水",
            SURVIVAL,
            vec![
                Part::one(Tool, Item::WoodenBucket, 1),
                Part::one(Station, Item::WaterTrough, 1),
            ],
            "手持木提桶从水源格取水，再对水槽右键倒水。圈内每只家畜每分钟消耗一水点。",
        );
        guide(
            Processing,
            "种子饲料（鸡）",
            SURVIVAL,
            vec![
                Part::one(Input, Item::Seeds, crate::husbandry::SEEDS_PER_RATION),
                Part::one(Station, Item::FeedTrough, 1),
            ],
            "手持同品系的小麦种子或水稻种子，右键食槽补充一份谷料。",
        );
        guide(
            Processing,
            "用木提桶存取水",
            SURVIVAL,
            vec![
                Part::one(Tool, Item::WoodenBucket, 1),
                Part::one(Station, Item::WoodenWaterTank, 1),
            ],
            "用空木提桶从木蓄水箱取水，也可用装水的木提桶补水。倒不下的水留在桶里。",
        );
        guide(
            Processing,
            "用提桶给陶锅加水",
            SURVIVAL,
            vec![
                Part::one(Tool, Item::WoodenBucket, 1),
                Part::one(Station, Item::CeramicPot, 1),
            ],
            "用木提桶向陶锅倒水。按杯倒入，倒不下的水留在桶里。",
        );
        for family in FeedFamily::ALL {
            let items: Vec<_> = FEED_RATIONS
                .iter()
                .filter(|ration| ration.family == family && ration.count == 1)
                .flat_map(|ration| ration.items.iter().copied())
                .collect();
            guide(
                Processing,
                family.label(),
                SURVIVAL,
                vec![
                    Part::options(Input, &items, 1),
                    Part::one(Station, Item::FeedTrough, 1),
                ],
                match family {
                    FeedFamily::Hay => {
                        "牛羊共用草料。散草可直接添，干草捆适合集中补料。圈舍还需供水。"
                    }
                    FeedFamily::Grain => "成年鸡与幼鸡都吃谷料。食槽和水槽要放在闭合圈舍内。",
                    FeedFamily::Mash => "猪吃根菜。混养时为猪另摆一个食槽，圈内可以共用水槽。",
                },
            );
        }
    }
    for kind in [
        AnimalKind::Cow,
        AnimalKind::Sheep,
        AnimalKind::Pig,
        AnimalKind::Chicken,
        AnimalKind::Fish,
    ] {
        let fat = if stone_age { kind.fat() } else { None };
        let mut parts: Vec<_> = kind
            .harvest(stone_age)
            .into_iter()
            .flatten()
            .chain(fat)
            .map(|stack| Part::one(Product, stack.item, stack.count))
            .collect();
        if stone_age && let Some(carcass) = kind.carcass() {
            let mut drops = vec![
                Part::one(Tool, Item::ButcherKnife, 1),
                Part::one(Product, carcass, 1),
            ];
            let note = if kind == AnimalKind::Sheep {
                drops.push(Part::one(Product, Item::Wool, 1));
                "持石屠刀对准已驯养成羊，按住右键 3 秒。有毛时同时收一份羊毛。"
            } else {
                "引入圈舍并首次喂食，持石屠刀对准自己驯养的成体，按住右键 3 秒。"
            };
            guide(Drops, kind.label(), "wildlife.rs", drops, note);
            parts.insert(0, Part::one(Input, carcass, 1));
            parts.insert(1, Part::one(Tool, Item::ButcherKnife, 1));
            parts.insert(2, Part::one(Station, Item::ButcherRack, 1));
            guide(
                Processing,
                "分切胴体",
                "wildlife.rs",
                parts,
                "将胴体挂到木架钩上，持石屠刀按住右键 3 秒，一次取出全部产物。",
            );
            continue;
        }
        let note = if stone_age && kind == AnimalKind::Fish {
            parts.push(Part::one(Tool, Item::StoneFishingSpear, 1));
            "用鱼叉捕捉触手可及的鱼，再拾取掉落物。"
        } else {
            "狩猎动物后拾取掉落物。"
        };
        guide(Drops, kind.label(), "wildlife.rs", parts, note);
    }
    guide(
        Drops,
        "Milk a cow",
        "wildlife.rs",
        vec![
            Part::one(Input, Item::Cup, 1),
            Part::one(Product, Item::MilkCup, 1),
        ],
        "用空杯接牛奶，再等下一轮产奶。",
    );
    if stone_age {
        guide(
            Processing,
            "鸡窝产蛋",
            "wildlife/husbandry.rs",
            vec![
                Part::one(Station, Item::ChickenNest, 1),
                Part::one(Product, Item::Egg, 1),
            ],
            "把鸡窝放在有食槽和水槽的闭合鸡圈。成年鸡累计吃饱喝足两分钟产一枚蛋，右键取蛋。",
        );
    } else {
        guide(
            Drops,
            "Pick up a laid egg",
            "wildlife.rs",
            vec![Part::one(Product, Item::Egg, 1)],
            "检查母鸡活动过的地面。",
        );
    }
    guide(
        Storage,
        "陶罐储粮",
        SURVIVAL,
        vec![Part::one(Station, Item::CeramicJar, 1)],
        "在实心顶面放下陶罐，右键打开九个格位。罐内食品按一半速度变质。",
    );
    guide(
        Gathering,
        "采含盐沙",
        SURVIVAL,
        vec![Part::one(Product, Item::SaltySand, 1)],
        "露出水面的天然沙地表层偶尔有几格连在一起的含盐沙。",
    );
    for (food, container) in catalog_items()
        .filter_map(|(_, item)| item)
        .filter_map(|item| meal_container(item, stone_age).map(|container| (item, container)))
    {
        guide(
            Eating,
            "Consume and keep the container",
            SURVIVAL,
            vec![Part::one(Input, food, 1), Part::one(Returned, container, 1)],
            "",
        );
    }
    entries.extend([peel, carve]);
    for &(input, outputs) in CUTTING_RECIPES {
        let mut parts = vec![
            Part::one(Input, input, 1),
            Part::one(Station, Item::CuttingBoard, 1),
            Part::one(Tool, Item::StoneKnife, 1),
        ];
        parts.extend(
            outputs
                .into_iter()
                .flatten()
                .map(|stack| Part::one(Product, stack.item, stack.count)),
        );
        let mut entry = Entry::from_rule(Processing, "Cut on the board", SURVIVAL, parts);
        entry.ticks = Some(CUTTING_TICKS);
        entry.note = "把食材放上分切板，持小石刀对准分切板按住右键。背包要能放下全部产物。";
        entries.push(entry);
    }
}

const _: () = assert!(BAG_SIZE <= u16::MAX as usize / 64);

#[cfg(test)]
mod tests {
    use crate::content::{BIRCH_LOG, LOG};

    #[test]
    fn coal_outcrops_are_for_survey_until_industrial_mining() {
        let at = BlockPosition([1, 1, 1]);
        let mut mode = Survival::new(1122);
        let check =
            |mode: &Survival, state| mode.mining_permission(at, state, Some(Item::StonePick));
        assert!(check(&mode, COAL_ORE).is_ok());
        mode.begin_stone_age();
        assert!(check(&mode, COAL_ORE).is_err());
        for rock in [
            IRON_ORE,
            crate::content::LIMESTONE,
            crate::content::NATIVE_COPPER_ORE,
        ] {
            assert!(check(&mode, rock).is_ok());
        }
    }

    #[test]
    fn a_stone_axe_fells_one_trunk_across_sections_at_its_base() {
        let base = BlockPosition([5, 14, 5]);
        let neighbor = BlockPosition([6, 14, 5]);
        let placed = BlockPosition([5, 18, 5]);
        let mut world = World::new([0, 1].map(|y| SectionPosition::new([0, y, 0]).unwrap()));
        let mut edits = Vec::new();
        for root in [base, neighbor] {
            edits.push(BlockEdit {
                position: offset(root, -1).unwrap(),
                state: GRASS,
            });
            edits.extend((0..4).map(|dy| BlockEdit {
                position: offset(root, dy).unwrap(),
                state: BIRCH_LOG,
            }));
        }
        edits.push(BlockEdit {
            position: placed,
            state: BIRCH_LOG,
        });
        world.apply(&edits).unwrap();

        let mut mode = Survival::new(1122);
        mode.begin_stone_age();
        mode.placed_logs.insert(placed);
        let single = mode.mining_ticks(BIRCH_LOG, Some(Item::StoneAxe));
        let axe_slot = 1;
        let short_axe = Stack::catalog_item(Item::StoneAxe, Some(3));
        *mode.inventory.slot_mut(axe_slot).unwrap() = short_axe;
        let mut changed = BTreeSet::new();
        assert!(
            mode.mine(axe_slot, base, 5, &mut world, &mut changed)
                .is_err()
        );
        assert!(changed.is_empty());
        assert!(mode.drops().is_empty());
        assert_eq!(mode.inventory.held(axe_slot), short_axe);
        assert_eq!(world.block(base), Some(BIRCH_LOG));

        let ready_axe = Stack::catalog_item(Item::StoneAxe, Some(6));
        *mode.inventory.slot_mut(axe_slot).unwrap() = ready_axe;
        assert_eq!(
            mode.mining_duration(&world, base, BIRCH_LOG, axe_slot),
            Ok(4 * single)
        );
        assert_eq!(
            mode.mining_duration(&world, offset(base, 1).unwrap(), BIRCH_LOG, axe_slot),
            Ok(single)
        );
        assert_eq!(
            mode.mine(axe_slot, base, 6, &mut world, &mut changed),
            Ok("Tree felled")
        );
        assert_eq!(changed.len(), 2);
        for dy in 0..4 {
            assert_eq!(world.block(offset(base, dy).unwrap()), Some(AIR));
            assert_eq!(world.block(offset(neighbor, dy).unwrap()), Some(BIRCH_LOG));
        }
        assert_eq!(world.block(placed), Some(BIRCH_LOG));
        assert_eq!(
            mode.inventory
                .held(axe_slot)
                .unwrap()
                .remaining_durability(),
            Some(2)
        );
        assert_eq!(mode.drops().len(), 4);
        assert!(
            mode.drops()
                .iter()
                .all(|drop| drop.position == base && drop.stack.item == Item::BirchLog)
        );
    }

    #[test]
    fn mining_a_wooden_box_keeps_its_contents_in_the_dropped_box() {
        let at = BlockPosition([5, 1, 5]);
        let slot = 1;
        for tool in [Some(Item::StoneAxe), None] {
            let mut mode = Survival::new(1122);
            mode.begin_stone_age();
            let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
            world
                .apply(&[BlockEdit {
                    position: at,
                    state: WOODEN_BOX,
                }])
                .unwrap();
            *mode.inventory.slot_mut(slot).unwrap() = tool.map(|item| Stack::new(item, 1));
            let mut bin = OutputBin::wooden_box(at, BinFacing::North);
            let stored = Stack::new(Item::Stick, 7);
            bin.slots_mut()[0] = Some(stored);
            mode.bins.push(bin);

            mode.mine(slot, at, 5, &mut world, &mut BTreeSet::new())
                .unwrap();

            assert_eq!(world.block(at), Some(AIR));
            assert!(mode.output_bin(at).is_none());
            assert_eq!(mode.drops.len(), 1);
            let packed = mode.drops[0].stack;
            assert_eq!(packed.item, Item::WoodenBox);
            let id = packed.storage_id().unwrap();
            assert_eq!(mode.portable_stores.boxed[&id].slots()[0], Some(stored));
        }
    }

    #[test]
    fn the_small_stone_tool_and_placed_timber_still_mine_one_block() {
        let base = BlockPosition([5, 1, 5]);
        let edits = [
            BlockEdit {
                position: offset(base, -1).unwrap(),
                state: GRASS,
            },
            BlockEdit {
                position: base,
                state: LOG,
            },
            BlockEdit {
                position: offset(base, 1).unwrap(),
                state: LOG,
            },
        ];
        let mut mode = Survival::new(1122);
        mode.begin_stone_age();
        let slot = 1;
        let cases = [(Item::CrudeStoneTool, false), (Item::StoneAxe, true)];
        for (tool, placed) in cases {
            let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
            world.apply(&edits).unwrap();
            *mode.inventory.slot_mut(slot).unwrap() = Some(Stack::new(tool, 1));
            if placed {
                mode.placed_logs.insert(base);
            }
            mode.mine(slot, base, 5, &mut world, &mut BTreeSet::new())
                .unwrap();
            assert_eq!(world.block(offset(base, 1).unwrap()), Some(LOG));
            assert_eq!(
                mode.inventory.held(slot).unwrap().remaining_durability(),
                Some(tool.durability().unwrap() - 1)
            );
        }
    }

    #[test]
    fn kiln_parts_task_completes_when_the_core_is_acquired() {
        let mut progress = StoneAgeProgress::default();
        progress.acquire(Item::WetAdobe);
        assert!(!progress.achieved(StoneAgeTask::KilnParts));
        assert_eq!(progress.completion_mask(), 0);

        progress.acquire(Item::KilnCore);
        assert!(progress.achieved(StoneAgeTask::KilnParts));
        assert_eq!(progress.completion_mask(), StoneAgeTask::KilnParts.bit());
        assert!(!progress.achieved(StoneAgeTask::KilnBuilt));
    }

    #[test]
    fn t0_world_woodwork_guides_group_options_without_crossing_their_outputs() {
        let mut entries = Vec::new();
        guide_entries(true, &mut entries);
        for (title, inputs) in [
            ("Chop natural timber", [Item::Log, Item::BirchLog]),
            ("Peel a placed log", [Item::Log, Item::BirchLog]),
            (
                "Carve a workbench",
                [Item::StrippedLog, Item::StrippedBirchLog],
            ),
        ] {
            let mut matching = entries.iter().filter(|entry| entry.title == title);
            let entry = matching.next().unwrap();
            assert!(matching.next().is_none());
            for input in inputs {
                assert!(if title == "Chop natural timber" {
                    entry.gets(input)
                } else {
                    entry.uses(input)
                });
            }
        }
        let peel = entries
            .iter()
            .find(|entry| entry.title == "Peel a placed log")
            .unwrap();
        assert!(peel.gets(Item::Bark));
        for variant in &peel.variants {
            let (output, ticks, _) =
                TimedHandwork::recipe(variant.input[0].block().unwrap(), Item::CrudeStoneTool)
                    .unwrap();
            assert_eq!(variant.output.block(), Some(output));
            assert_eq!(variant.ticks, ticks);
        }
    }

    #[test]
    fn wooden_bucket_moves_a_source_and_supported_neighbors_regenerate_it() {
        let mut mode = Survival::new(1122);
        mode.begin_stone_age();
        assert_eq!(mode.inventory.deposit(Stack::new(Item::WoodenBucket, 1)), 0);
        let slot = mode
            .inventory
            .slots()
            .iter()
            .position(|stack| stack.is_some_and(|stack| stack.item == Item::WoodenBucket))
            .unwrap();
        let source = BlockPosition([5, 1, 4]);
        let player = Player {
            feet: [5.5, 1.0, 5.5],
            yaw: 0.0,
            pitch: -0.78,
            ..crate::Game::runtime_lab().player()
        };
        let mut world = World::new([source.split().0]);
        let supports = (4..=7).flat_map(|x| {
            (3..=6).map(move |z| BlockEdit {
                position: BlockPosition([x, 0, z]),
                state: STONE,
            })
        });
        let sources = (4..=6).map(|x| BlockEdit {
            position: BlockPosition([x, 1, 4]),
            state: SPRING,
        });
        world
            .apply(&supports.chain(sources).collect::<Vec<_>>())
            .unwrap();
        let mut changed = BTreeSet::new();
        let mut sounds = Vec::new();
        let bucket = |mode: &Survival| mode.inventory.held(slot).unwrap();
        let running = FluidKind::Water.flow_state(4);
        world
            .apply(&[BlockEdit {
                position: source,
                state: running,
            }])
            .unwrap();
        assert_eq!(player.water_target(&world, Some(&mode)), Some(source));
        let (not_a_source, _) = mode.execute(
            SurvivalAction::Load(slot),
            0,
            player,
            player,
            &mut world,
            (&mut changed, &mut sounds),
        );
        assert_eq!(
            not_a_source,
            Outcome::SurvivalMessage("木提桶需要从空旷的水源格取水")
        );
        assert_eq!(bucket(&mode).bucket_water(), 0);
        assert_eq!(mode.inventory.deposit(Stack::new(Item::Cup, 1)), 0);
        let cup_slot = mode
            .inventory
            .slots()
            .iter()
            .position(|slot| slot.is_some_and(|stack| stack.item == Item::Cup))
            .unwrap();
        let (cup, _) = mode.execute(
            SurvivalAction::Load(cup_slot),
            0,
            player,
            player,
            &mut world,
            (&mut changed, &mut sounds),
        );
        assert_eq!(cup, Outcome::SurvivalMessage("Cup filled"));
        assert_eq!(world.block(source), Some(running));
        world
            .apply(&[BlockEdit {
                position: source,
                state: SPRING,
            }])
            .unwrap();

        let (taken, _) = mode.execute(
            SurvivalAction::Load(slot),
            0,
            player,
            player,
            &mut world,
            (&mut changed, &mut sounds),
        );
        assert_eq!(taken, Outcome::SurvivalMessage("木提桶已装满水"));
        assert_eq!(bucket(&mode).bucket_water(), 100);
        assert_eq!(world.block(source), Some(AIR));
        assert!(changed.contains(&source.split().0));
        for tick in 1..=6 {
            mode.tick_world_rules(tick, player, &mut world, &mut changed, &[], &mut sounds);
        }
        assert_eq!(world.block(source), Some(SPRING));

        // Pour into a dry cell by using the top of a nearby solid block.
        let pour = BlockPosition([5, 1, 6]);
        let mut backing = player;
        backing.yaw = std::f32::consts::PI;
        backing.pitch = -0.995;
        assert_eq!(
            backing.aim(&world, Some(&mode)).unwrap().block,
            BlockPosition([5, 0, 6])
        );
        let (poured, _) = mode.execute(
            SurvivalAction::Load(slot),
            7,
            backing,
            backing,
            &mut world,
            (&mut changed, &mut sounds),
        );
        assert_eq!(poured, Outcome::SurvivalMessage("已倒出水源"));
        assert_eq!(world.block(pour), Some(SPRING));
        assert_eq!(bucket(&mode).bucket_water(), 0);
    }

    #[test]
    fn living_water_only_debits_in_the_finite_lab_with_sparse_neighbors() {
        let target = BlockPosition([15, 2, 6]);
        let near = [
            BlockPosition([16, 2, 6]),
            BlockPosition([16, 2, 5]),
            BlockPosition([16, 2, 7]),
        ];
        let upper = BlockPosition([15, 3, 6]);
        for finite in [false, true] {
            for count in [2, 3] {
                let mut mode = Survival::new(1122);
                mode.begin_stone_age();
                let mut world = World::new([target.split().0, near[0].split().0]);
                let positions = std::iter::once(target)
                    .chain(near.into_iter().take(count))
                    .chain([upper]);
                if finite {
                    let volumes: Vec<_> = positions
                        .map(|at| (at, crate::WATER_UNITS_PER_DOSE))
                        .collect();
                    world
                        .restore_finite_water(crate::FiniteWaterSnapshot {
                            supplied: volumes.len() as u64 * u64::from(crate::WATER_UNITS_PER_DOSE),
                            volumes,
                            ..Default::default()
                        })
                        .unwrap();
                } else {
                    world
                        .apply(
                            &positions
                                .map(|position| BlockEdit {
                                    position,
                                    state: FluidKind::Water.flow_state(1),
                                })
                                .collect::<Vec<_>>(),
                        )
                        .unwrap();
                }
                assert_eq!(
                    mode.collect_living_water(&mut world, &mut BTreeSet::new(), target, |_| Err(
                        "Inventory is full"
                    )),
                    Err("Inventory is full")
                );
                assert_eq!(world.water_presence(target), Some(true));
                assert_eq!(
                    mode.collect_living_water(&mut world, &mut BTreeSet::new(), target, |_| Ok(
                        "Cup filled"
                    )),
                    Ok("Cup filled")
                );
                assert_eq!(world.water_presence(target), Some(!finite || count == 3));
                if let Some(water) = world.finite_water() {
                    assert_eq!(
                        water.balance().collected,
                        if count == 2 {
                            u64::from(crate::WATER_UNITS_PER_DOSE)
                        } else {
                            0
                        }
                    );
                }
            }
        }
    }

    use super::*;
    use crate::content::FARMLAND;
    use crate::content::{CROP, RIPE_CROP};

    #[test]
    fn every_leaf_stick_carries_its_tree_species_into_item_details() {
        use crate::content::{
            ACACIA_LEAVES, APPLE_LEAVES, BIRCH_LEAVES, ItemDetail, LEAVES, POPLAR_LEAVES,
            SPRUCE_LEAVES,
        };
        let mut mode = Survival::new_player(1122);
        mode.begin_stone_age();
        for (state, species) in [
            (LEAVES, WoodSpecies::Oak),
            (BIRCH_LEAVES, WoodSpecies::Birch),
            (SPRUCE_LEAVES, WoodSpecies::Spruce),
            (POPLAR_LEAVES, WoodSpecies::Poplar),
            (APPLE_LEAVES, WoodSpecies::Apple),
            (ACACIA_LEAVES, WoodSpecies::Acacia),
        ] {
            mode.opening_finds.stick_misses = LEAF_STICK_WINDOW - 1;
            let drops = mode
                .opening_drops(BlockPosition([1, 2, 3]), state, None)
                .unwrap();
            assert_eq!(
                drops,
                [Stack::new(Item::Stick, 1).with_wood_species(species)]
            );
            assert!(
                drops[0]
                    .details()
                    .any(|detail| detail == ItemDetail::Wood(species.as_material()))
            );
        }
    }

    #[test]
    fn stone_age_opening_goes_from_hand_gathering_to_the_first_crop() {
        use crate::InventorySlot::{Bag, Grid, Result};
        use crate::content::{CRAFTING_TABLE, LEAVES, WILD_WHEAT};

        let mut survival = Survival::new(1122);
        survival.begin_stone_age();
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let log = BlockPosition([2, 1, 2]);
        let support = BlockPosition([4, 0, 4]);
        let stand = BlockPosition([4, 1, 4]);
        let soil = BlockPosition([4, 0, 5]);
        let mut changed = BTreeSet::new();
        let player = crate::Game::runtime_lab().player();
        world
            .apply(&[
                BlockEdit {
                    position: log,
                    state: LOG,
                },
                BlockEdit {
                    position: support,
                    state: DIRT,
                },
                BlockEdit {
                    position: soil,
                    state: DIRT,
                },
            ])
            .unwrap();
        assert!(survival.mine(8, log, 0, &mut world, &mut changed).is_err());

        let slot = |s: &Survival, item| {
            s.inventory
                .slots()
                .iter()
                .position(|entry| entry.is_some_and(|stack| stack.item == item))
                .unwrap()
        };
        let collect = |s: &mut Survival| {
            for drop in s.drops.drain(..) {
                assert_eq!(s.inventory.deposit(drop.stack), 0);
            }
        };
        let craft = |s: &mut Survival, station, inputs: &[(Item, usize)]| {
            for &(item, index) in inputs {
                let bag = Bag(slot(s, item));
                for action in [
                    SlotAction::Click(bag, false),
                    SlotAction::Click(Grid(index), true),
                ] {
                    s.crafting
                        .apply(&mut s.inventory, None, station, action)
                        .unwrap();
                }
                if s.crafting.cursor().is_some() {
                    s.crafting
                        .apply(
                            &mut s.inventory,
                            None,
                            station,
                            SlotAction::Click(bag, false),
                        )
                        .unwrap();
                }
            }
            s.crafting
                .apply(&mut s.inventory, None, station, SlotAction::Quick(Result))
                .unwrap();
        };
        for (z, state, count) in [
            (4, WILD_GRASS, 4),
            (5, LEAVES, 6),
            (6, GRAVEL, 9),
            (7, WILD_WHEAT, 1),
        ] {
            for i in 0..count {
                let at = BlockPosition([i + 5, 1, z]);
                world
                    .apply(&[BlockEdit {
                        position: at,
                        state,
                    }])
                    .unwrap();
                survival.mine(35, at, 0, &mut world, &mut changed).unwrap();
            }
        }
        collect(&mut survival);
        let pack = CraftingStation::Player;
        craft(
            &mut survival,
            pack,
            &[(Item::GrassFiber, 0), (Item::GrassFiber, 3)],
        );
        craft(
            &mut survival,
            pack,
            &[(Item::Pebble, 0), (Item::GrassCord, 1), (Item::Stick, 3)],
        );
        let tool = slot(&survival, Item::CrudeStoneTool);
        let hit = |block, face| RayHit {
            block,
            face,
            selection: [[0.0; 3], [1.0; 3]],
        };
        let mut sounds = Vec::new();
        assert!(
            survival
                .interact(
                    HeldSlot::Bag(tool),
                    hit(log, [0, 1, 0]),
                    1,
                    &mut world,
                    &mut changed,
                    &mut sounds
                )
                .is_err()
        );
        survival
            .mine(tool, log, 0, &mut world, &mut changed)
            .unwrap();
        collect(&mut survival);
        survival
            .place(
                HeldSlot::Bag(slot(&survival, Item::Log)),
                hit(support, [0, 1, 0]),
                player,
                2,
                &mut world,
                &mut changed,
            )
            .unwrap();
        let mut worker = player;
        worker.feet = [4.5, 1.0, 6.5];
        worker.yaw = 0.0;
        worker.pitch = (1.5_f32 - worker.eye()[1]).atan2(2.0);
        for (started, duration, expected) in [(3, 40, STRIPPED_LOG), (43, 80, CRAFTING_TABLE)] {
            let original = world.block(stand);
            survival
                .interact(
                    HeldSlot::Bag(tool),
                    hit(stand, [0, 1, 0]),
                    started,
                    &mut world,
                    &mut changed,
                    &mut sounds,
                )
                .unwrap();
            survival.tick_handwork(
                started + duration - 1,
                worker,
                Some(tool),
                &mut world,
                &mut changed,
            );
            assert_eq!(world.block(stand), original);
            survival.tick_handwork(
                started + duration,
                worker,
                Some(tool),
                &mut world,
                &mut changed,
            );
            assert_eq!(world.block(stand), Some(expected));
            if expected == STRIPPED_LOG {
                let bark = survival
                    .drops
                    .iter()
                    .find(|drop| drop.stack.item == Item::Bark)
                    .unwrap();
                assert!(bark.center()[1] > stand.0[1] as f32 + 1.0);
            }
        }
        assert_eq!(
            survival
                .inventory
                .held(tool)
                .unwrap()
                .remaining_durability(),
            Some(21)
        );
        collect(&mut survival);
        assert_eq!(survival.inventory.count(Item::Bark), 1);
        craft(
            &mut survival,
            pack,
            &[(Item::GrassFiber, 0), (Item::GrassFiber, 3)],
        );
        let table = CraftingStation::Table(stand);
        craft(
            &mut survival,
            table,
            &[
                (Item::Pebble, 0),
                (Item::Pebble, 1),
                (Item::GrassCord, 4),
                (Item::Stick, 7),
            ],
        );
        survival
            .till(
                HeldSlot::Bag(slot(&survival, Item::Hoe)),
                soil,
                &mut world,
                &mut changed,
            )
            .unwrap();
        let edit = survival
            .sow(
                HeldSlot::Bag(slot(&survival, Item::Seeds)),
                soil,
                10,
                &mut world,
                &mut changed,
            )
            .unwrap();
        assert_eq!(world.block(edit.position), Some(edit.state));
        assert_eq!(
            survival.stone_age_progress().unwrap().first_sown,
            Some(edit.position)
        );
    }

    #[test]
    fn cutting_board_reserves_space_for_every_product_before_wearing_the_knife() {
        let mut survival = Survival::new(1122);
        survival.begin_stone_age();
        for index in 0..crate::content::BAG_SIZE {
            *survival.inventory.slot_mut(index).unwrap() = Some(Stack::new(Item::Stone, 64));
        }
        let knife = Stack::new(Item::StoneKnife, 1);
        *survival.inventory.slot_mut(0).unwrap() = Some(knife);
        *survival.inventory.slot_mut(1).unwrap() = None;
        assert!(matches!(
            survival.cutting_inventory(Stack::new(Item::BoneInMutton, 1), HeldSlot::Bag(0)),
            Err("Make room for all cut ingredients")
        ));
        assert_eq!(survival.inventory.held(0), Some(knife));
        assert_eq!(survival.inventory.count(Item::Mutton), 0);
        assert_eq!(survival.inventory.count(Item::BoneBlank), 0);

        *survival.inventory.slot_mut(2).unwrap() = None;
        let output = survival
            .cutting_inventory(Stack::new(Item::BoneInMutton, 1), HeldSlot::Bag(0))
            .unwrap();
        assert_eq!(output.held(0).unwrap().remaining_durability(), Some(31));
        assert_eq!(output.count(Item::Mutton), 1);
        assert_eq!(output.count(Item::BoneBlank), 1);
    }

    #[test]
    fn wild_soybean_line_survives_planting_harvest_and_deliberate_selection() {
        let root = BlockPosition([4, 1, 4]);
        let soil = BlockPosition([4, 0, 4]);
        let wild = BlockPosition([3, 1, 4]);
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        world
            .apply(&[
                BlockEdit {
                    position: wild,
                    state: crate::content::WILD_SOYBEAN,
                },
                BlockEdit {
                    position: soil,
                    state: FARMLAND,
                },
            ])
            .unwrap();
        let mut survival = Survival::new(1122);
        let mut changed = BTreeSet::new();
        survival
            .harvest(wild, crate::content::WILD_SOYBEAN, &mut world, &mut changed)
            .unwrap();
        let seed = survival
            .drops
            .iter()
            .find(|drop| drop.stack.item == Item::Seeds)
            .unwrap()
            .stack;
        let line = SeedLine::standard(CropKind::Soybean);
        assert_eq!(seed.seed_line(), Some(line));
        assert_eq!(survival.inventory.deposit(seed), 0);
        survival
            .sow(HeldSlot::Bag(0), soil, 25, &mut world, &mut changed)
            .unwrap();
        assert_eq!(world.block(root), Some(crate::content::SOYBEAN_CROP));
        assert_eq!(survival.crops[0].line, line);
        assert_eq!(survival.inventory.deposit(Stack::new(Item::Hoe, 1)), 0);
        assert!(
            survival
                .select_crop(HeldSlot::Bag(0), root, 26, &mut world, &mut changed)
                .is_err()
        );
        survival.crops[0].age = CropKind::Soybean.grow_ticks();
        assert_eq!(survival.crops[0].harvest(false)[1].seed_line(), Some(line));
        survival
            .select_crop(HeldSlot::Bag(0), root, 27, &mut world, &mut changed)
            .unwrap();
        assert_eq!(world.block(root), Some(AIR));
        let selected = survival.drops.last().unwrap().stack.seed_line().unwrap();
        assert_eq!(selected.crop, CropKind::Soybean);
        assert_ne!(selected, line);
    }

    #[test]
    fn rice_requires_water_beside_the_plot_without_spending_rejected_seeds() {
        let soil = BlockPosition([4, 1, 4]);
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        world
            .apply(&[BlockEdit {
                position: soil,
                state: FARMLAND,
            }])
            .unwrap();
        let mut survival = Survival::new(1122);
        let line = SeedLine::standard(CropKind::Rice);
        survival.inventory.deposit(Stack::seeds(line, 1));
        let mut changed = BTreeSet::new();
        assert!(
            survival
                .sow(HeldSlot::Bag(0), soil, 1, &mut world, &mut changed)
                .is_err()
        );
        assert_eq!(survival.inventory.held(0), Some(Stack::seeds(line, 1)));
        world
            .apply(&[BlockEdit {
                position: BlockPosition([5, 1, 4]),
                state: SPRING,
            }])
            .unwrap();
        assert!(
            survival
                .sow(HeldSlot::Bag(0), soil, 2, &mut world, &mut changed)
                .is_ok()
        );
    }

    #[test]
    fn rice_accepts_independent_water_at_a_same_level_face_only() {
        let soil = BlockPosition([4, 1, 4]);
        let beside = BlockPosition([5, 1, 4]);
        let above = BlockPosition([5, 2, 4]);
        let mut world = World::new([soil.split().0]);
        world
            .apply(&[BlockEdit {
                position: soil,
                state: FARMLAND,
            }])
            .unwrap();
        let mut survival = Survival::new(1122);
        let line = SeedLine::standard(CropKind::Rice);
        survival.inventory.deposit(Stack::seeds(line, 1));
        let mut changed = BTreeSet::new();
        for (water, expected) in [(above, false), (beside, true)] {
            world
                .restore_finite_water(crate::FiniteWaterSnapshot {
                    volumes: vec![(water, crate::MIN_FLOWING_WATER)],
                    supplied: u64::from(crate::MIN_FLOWING_WATER),
                    ..crate::FiniteWaterSnapshot::default()
                })
                .unwrap();
            assert_eq!(world.terrain_block(water), Some(AIR));
            assert_eq!(
                survival
                    .sow(HeldSlot::Bag(0), soil, 1, &mut world, &mut changed)
                    .is_ok(),
                expected
            );
        }
        assert_eq!(
            world.finite_water().unwrap().balance().stored,
            u64::from(crate::MIN_FLOWING_WATER)
        );
    }

    #[test]
    fn soy_porridge_and_drinking_cover_different_survival_dimensions() {
        let mut survival = Survival::new(1122);
        survival.food = FoodPoints::whole(8);
        survival.nutrition.tick(WORLD_DAY_TICKS, 1);
        survival.inventory.deposit(
            Stack::new(Item::Porridge, 1)
                .with_food_sources([Some(Item::Wheat), Some(Item::Soybean)]),
        );
        let previous = survival.nutrition();
        assert_eq!(survival.eat(HeldSlot::Bag(0), 0), Ok("吃了加豆麦粥"));
        assert!(survival.food() > 8.0);
        assert!(
            survival
                .nutrition()
                .into_iter()
                .zip(previous)
                .all(|(value, old)| value > old)
        );
        survival.nutrition.tick(WORLD_DAY_TICKS, 1);
        survival.inventory.deposit(Stack::new(Item::WaterCup, 1));
        let food = survival.food();
        assert_eq!(survival.eat(HeldSlot::Bag(0), 0), Ok("Water drunk"));
        assert_eq!(survival.hydration(), 20);
        assert_eq!(survival.food(), food);
        assert_eq!(survival.inventory.count(Item::Cup), 1);
    }

    #[test]
    fn stone_age_deficiencies_follow_reserves_and_clear_with_consumption() {
        let mut player = Survival::new(0);
        for _ in 0..13 {
            player.nutrition.drain_water();
        }
        assert_eq!(player.hydration(), 7);
        assert_eq!(player.hydration_status(), None);
        player.nutrition.drain_water();
        assert_eq!(player.movement_scales(), [1.0, 1.0]);
        assert_eq!(player.hydration_status(), None);

        player.begin_stone_age();
        assert_eq!(player.hydration_status(), Some(StatusKind::Thirsty));
        assert_eq!(player.movement_scales(), [0.9, 1.0]);
        assert!(player.can_sprint());
        for _ in 0..4 {
            player.nutrition.drain_water();
        }
        assert_eq!(player.hydration_status(), Some(StatusKind::Dehydrated));
        assert_eq!(player.movement_scales(), [0.8, 1.0]);
        assert!(!player.can_sprint());

        let normal_ticks = u32::from(player.mining_ticks(STONE, Some(Item::StonePick)));
        for step in 1..=6 {
            let tick = step * (WORLD_DAY_TICKS / 4);
            player.nutrition.tick(tick, 1);
        }
        assert_eq!(player.nutrition.condition(), 6.0);
        assert!(player.malnourished());
        assert_eq!(
            u32::from(player.mining_ticks(STONE, Some(Item::StonePick))),
            (normal_ticks * 115).div_ceil(100)
        );
        assert_eq!(
            player
                .active_statuses(0)
                .map(|status| status.kind)
                .collect::<Vec<_>>(),
            [StatusKind::Dehydrated, StatusKind::Malnourished]
        );
        player
            .inventory
            .deposit(Stack::new(Item::BoiledWaterCup, 1));
        let cup_slot = player
            .inventory
            .slots()
            .iter()
            .position(|stack| stack.is_some_and(|stack| stack.item == Item::BoiledWaterCup))
            .unwrap();
        player.eat(HeldSlot::Bag(cup_slot), 1).unwrap();
        assert_eq!(player.hydration(), 8);
        assert!(player.can_sprint());
        assert_eq!(player.movement_scales(), [1.0, 1.0]);
        assert!(player.malnourished());

        player.inventory.deposit(
            Stack::new(Item::Porridge, 1)
                .with_food_sources([Some(Item::Wheat), Some(Item::Soybean)]),
        );
        let bowl_slot = player
            .inventory
            .slots()
            .iter()
            .position(|stack| stack.is_some_and(|stack| stack.item == Item::Porridge))
            .unwrap();
        player.eat(HeldSlot::Bag(bowl_slot), 2).unwrap();
        assert!(!player.malnourished());
        assert_eq!(
            u32::from(player.mining_ticks(STONE, Some(Item::StonePick))),
            normal_ticks
        );
    }

    #[test]
    fn hunger_uses_distance_for_sprinting_and_swimming() {
        let game = Game::runtime_lab();
        let mut world = World::new(game.world().section_positions());
        world
            .apply(&[BlockEdit {
                position: BlockPosition([6, 0, 12]),
                state: STONE,
            }])
            .unwrap();
        let mut before = game.player();
        before.feet = [5.5, 1.0, 12.5];
        let mut after = before;
        after.feet[0] += 1.0;
        let mut mode = Survival::new(0);
        let exert = |mode: &mut Survival, motion: &Movement, world: &World<DenseSection>| {
            mode.exert_movement(before, after, motion, world, CarryLoad::default());
            mode.vitals
                .tick_food(&mut mode.food, &mut mode.saturation, false, false);
        };
        for _ in 0..80 {
            exert(&mut mode, &Movement::default(), &world);
        }
        assert_eq!(mode.saturation(), 5.0);
        let sprinting = Movement {
            sprinting: true,
            ..Movement::default()
        };
        for _ in 0..40 {
            exert(&mut mode, &sprinting, &world);
        }
        assert_eq!(mode.saturation(), 4.0);
        exert(&mut mode, &sprinting, &world);
        assert_eq!(mode.saturation(), 3.975);

        world
            .apply(&[BlockEdit {
                position: BlockPosition([6, 1, 12]),
                state: SPRING,
            }])
            .unwrap();
        assert_eq!(after.feet_fluid(&world), Some(FluidKind::Water));
        let mut swimmer = Survival::new(0);
        for _ in 0..400 {
            exert(&mut swimmer, &sprinting, &world);
        }
        assert_eq!(swimmer.saturation(), 4.0);
        exert(&mut swimmer, &sprinting, &world);
        assert_eq!(swimmer.saturation(), 3.9975);
    }

    #[test]
    fn jumping_debits_fractional_food_on_takeoff_only() {
        for (sprint, expected) in [(false, 4.9875), (true, 4.95)] {
            let mut fixture = Game::runtime_lab().snapshot();
            fixture.player.feet = [5.5, 1.0, 13.5];
            let mut game = Game::restore(fixture).unwrap();
            game.step(
                Motion {
                    forward: f32::from(sprint as u8),
                    sprint,
                    jump: true,
                    ..Default::default()
                },
                &[],
            );
            assert!(game.player().feet[1] > 1.4);
            assert_eq!(game.survival().unwrap().saturation(), expected);
            for _ in 0..6 {
                game.step(Motion::default(), &[]);
            }
            assert_eq!(game.survival().unwrap().saturation(), expected);
        }
    }

    #[test]
    fn ground_pickup_reports_new_hotbar_slots_and_increased_stacks() {
        let mut fixture = Game::runtime_lab().snapshot();
        let near_player = BlockPosition([6, 1, 9]);
        let mode = fixture.survival.as_mut().unwrap();
        mode.spawn_drop(near_player, Stack::new(Item::Paper, 1), 0);
        mode.spawn_drop(near_player, Stack::new(Item::Stone, 2), 0);
        let mut game = Game::restore(fixture).unwrap();

        let pickup = game.step(Motion::default(), &[]);
        assert!(pickup.picked_up_item);
        assert_eq!(
            pickup
                .drop_pickups
                .iter()
                .map(|drop| drop.stack)
                .collect::<Vec<_>>(),
            [Stack::new(Item::Paper, 1), Stack::new(Item::Stone, 2)]
        );
        let mut expected = [None; 9];
        expected[3] = Some(HotbarPickup::StackIncreased);
        expected[7] = Some(HotbarPickup::NewStack);
        assert_eq!(pickup.hotbar_pickups, expected);
        assert_eq!(
            game.survival().unwrap().inventory.held(3),
            Some(Stack::new(Item::Stone, 10))
        );
        assert_eq!(
            game.survival().unwrap().inventory.held(7),
            Some(Stack::new(Item::Paper, 1))
        );

        let give = Action::Control(ControlAction::GiveDirectItem {
            item: Item::Paper,
            count: 1,
        });
        let grant = game.step(Motion::default(), &[give]);
        assert_eq!(grant.hotbar_pickups, [None; 9]);
        assert!(!grant.picked_up_item);
        assert_eq!(
            game.survival().unwrap().inventory.held(7),
            Some(Stack::new(Item::Paper, 2))
        );
    }

    #[test]
    fn pickup_reports_main_bag_and_checks_actual_capacity() {
        for main_bag_has_room in [false, true] {
            let mut fixture = Game::runtime_lab().snapshot();
            let mode = fixture.survival.as_mut().unwrap();
            for slot in 0..BAG_SIZE {
                *mode.inventory.slot_mut(slot).unwrap() = Some(Stack::new(Item::Stone, 64));
            }
            if main_bag_has_room {
                *mode.inventory.slot_mut(9).unwrap() = Some(Stack::new(Item::Stone, 63));
            }
            mode.spawn_drop(BlockPosition([6, 1, 9]), Stack::new(Item::Stone, 2), 0);
            let mut game = Game::restore(fixture).unwrap();
            let first = game.step(Motion::default(), &[]);
            assert_eq!(first.picked_up_item, main_bag_has_room);
            assert_eq!(first.drop_pickups.len(), usize::from(main_bag_has_room));
            if let Some(pickup) = first.drop_pickups.first() {
                assert_eq!(pickup.stack, Stack::new(Item::Stone, 1));
                assert_eq!(
                    pickup.center(),
                    game.survival().unwrap().drops()[0].center()
                );
            }
            assert_eq!(first.hotbar_pickups, [None; 9]);
            let remaining = game.survival().unwrap().drops()[0].stack.count;
            assert_eq!(remaining, 2 - u16::from(main_bag_has_room));
            assert!(!game.step(Motion::default(), &[]).picked_up_item);
        }
    }
    #[test]
    fn pickup_starts_only_when_the_player_reaches_the_drop() {
        let mut fixture = Game::runtime_lab().snapshot();
        let mode = fixture.survival.as_mut().unwrap();
        let drop = mode.spawn_drop(BlockPosition([6, 1, 9]), Stack::new(Item::Paper, 1), 0);
        let [x, _, z] = drop.center();
        fixture.player.feet = [x - 1.9, 1.0, z];
        let mut game = Game::restore(fixture).unwrap();
        assert!(game.step(Motion::default(), &[]).drop_pickups.is_empty());
        assert_eq!(game.survival().unwrap().drops().len(), 1);

        let mut near = game.snapshot();
        near.player.feet = [x - 1.68, 1.0, z];
        let mut game = Game::restore(near).unwrap();
        let pickup = game.step(Motion::default(), &[]);
        assert_eq!(pickup.drop_pickups.len(), 1);
        assert_eq!(pickup.drop_pickups[0].stack, Stack::new(Item::Paper, 1));
        assert!(game.survival().unwrap().drops().is_empty());
        assert!(game.step(Motion::default(), &[]).drop_pickups.is_empty());
    }

    #[test]
    fn pickup_reaches_eye_height_and_checks_distance_from_the_body() {
        let mut player = Game::runtime_lab().player();
        player.feet = [0.0, 0.0, 0.0];
        assert!(player.reaches_drop([1.67, 1.6, 0.0]));
        assert!(player.reaches_drop([0.0, 0.9, 1.65]));
        assert!(!player.reaches_drop([1.9, 0.9, 0.0]));
        assert!(!player.reaches_drop([1.42, 1.2, 1.42]));
        assert!(!player.reaches_drop([0.0, 3.4, 0.0]));
    }

    use crate::content::recipe_entries;
    use crate::{Action, Game, Motion, SECTION_BLOCKS, SectionIndex, content::SHALLOW_FLOW_MAX};

    #[test]
    fn stone_age_furnace_accepts_storage_without_smelting_iron() {
        let mut fixture = Game::runtime_lab().snapshot();
        let mode = fixture.survival.as_mut().unwrap();
        mode.crafting.begin_stone_age();
        let position = mode.furnaces[0].position;
        mode.furnaces[0].input = Some(Stack::new(Item::IronOre, 2));
        mode.furnaces[0].fuel = Some(Stack::new(Item::Coal, 1));

        let mut game = Game::restore(fixture).unwrap();
        for _ in 0..=Furnace::REQUIRED_TICKS {
            game.step(Motion::default(), &[]);
        }
        let mode = game.survival().unwrap();
        let furnace = mode.furnace(position).unwrap();
        assert_eq!(
            furnace.condition(mode.smelting_rules()),
            "No matching recipe"
        );
        assert_eq!(furnace.next_cycle_ticks(mode.smelting_rules()), None);
        assert_eq!(furnace.input, Some(Stack::new(Item::IronOre, 2)));
        assert_eq!(furnace.fuel, Some(Stack::new(Item::Coal, 1)));
        assert_eq!(
            (furnace.heat_left, furnace.progress, furnace.output),
            (0, 0, 0)
        );
    }

    #[test]
    fn harvested_grass_regrows_once_and_respects_replacement_blocks() {
        let mut survival = Survival::new(0);
        survival.begin_stone_age();
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let player = Game::runtime_lab().player();
        let grass = BlockPosition([5, 1, 5]);
        let fern = BlockPosition([6, 1, 5]);
        for (position, state) in [(grass, WILD_GRASS), (fern, FERN)] {
            world
                .apply(&[
                    BlockEdit {
                        position: offset(position, -1).unwrap(),
                        state: GRASS,
                    },
                    BlockEdit { position, state },
                ])
                .unwrap();
        }
        let mut changed = BTreeSet::new();
        for position in [grass, fern] {
            survival
                .mine(0, position, 1, &mut world, &mut changed)
                .unwrap();
        }
        assert_eq!(world.block(grass), Some(AIR));
        assert_eq!(survival.grass_regrowth.len(), 2);
        world
            .apply(&[BlockEdit {
                position: fern,
                state: STONE,
            }])
            .unwrap();
        survival.tick(2_400, player, &mut world, &mut changed);
        assert_eq!(world.block(grass), Some(AIR));
        survival.tick(3_620, player, &mut world, &mut changed);
        assert_eq!(world.block(grass), Some(WILD_GRASS));
        assert_eq!(world.block(fern), Some(STONE));
        assert!(survival.grass_regrowth.is_empty());
    }

    #[test]
    fn harvesting_river_grass_keeps_the_water_source() {
        let mut survival = Survival::new(0);
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let position = BlockPosition([4, 2, 4]);
        let state = crate::content::RIVER_GRASS;
        world.apply(&[BlockEdit { position, state }]).unwrap();
        assert!(FluidKind::Water.is_source(state));
        survival
            .harvest(position, state, &mut world, &mut BTreeSet::new())
            .unwrap();
        assert_eq!(world.block(position), Some(SPRING));
        assert_eq!(survival.drops()[0].stack.item, Item::Seagrass);
    }

    #[test]
    fn opening_and_closing_gates_separate_a_player_from_the_new_shape() {
        use crate::content::{GATE_X, GATE_X_OPEN, GATE_Z, GATE_Z_OPEN};
        for along_z in [false, true] {
            let gate = BlockPosition([5, 1, 5]);
            let (closed, open) = if along_z {
                (GATE_Z, GATE_Z_OPEN)
            } else {
                (GATE_X, GATE_X_OPEN)
            };
            let orient = |[x, y, z]: [f32; 3]| if along_z { [11.0 - z, y, x] } else { [x, y, z] };
            for (before, after, feet, target) in [
                (closed, open, [5.88, 1.0, 5.03], [5.87, 1.51, 5.50]),
                (open, closed, [5.50, 1.0, 5.50], [5.10, 1.65, 5.50]),
            ] {
                let mut fixture = Game::stone_age_world(1122).snapshot();
                fixture.stream = None;
                fixture.sections.clear();
                let mut blocks = vec![AIR; crate::SECTION_BLOCKS];
                blocks[..256].fill(STONE);
                blocks[gate.split().1.offset()] = before;
                fixture.sections.insert(gate.split().0, blocks);
                fixture.survival.as_mut().unwrap().vitals.spawn = Some(BlockPosition([7, 1, 7]));
                fixture.player.feet = orient(feet);
                fixture.player.vertical_speed = 0.0;
                fixture.player.horizontal_motion = [0.0; 2];
                let eye = fixture.player.eye();
                let target = orient(target);
                let [x, y, z] = std::array::from_fn(|i| target[i] - eye[i]);
                fixture.player.yaw = x.atan2(-z);
                fixture.player.pitch = y.atan2(x.hypot(z));
                let mut game = Game::restore(fixture).unwrap();
                assert_eq!(game.aim().map(|hit| hit.block), Some(gate));
                assert!(!game.player().collides(game.world()));

                game.step(
                    Motion::default(),
                    &[Action::Survival(SurvivalAction::Load(8))],
                );
                assert_eq!(game.world().block(gate), Some(after));
                if after == open {
                    assert_eq!(game.player().feet, orient(feet));
                } else {
                    assert_ne!(game.player().feet, orient(feet));
                }
                assert!(!game.player().collides(game.world()));
            }
        }
    }

    #[test]
    fn open_gate_can_be_crossed_off_center_in_both_orientations() {
        use crate::content::{GATE_X, GATE_X_OPEN, GATE_Z, GATE_Z_OPEN, WOOD_FENCE};
        let gate = BlockPosition([5, 1, 5]);
        let section = gate.split().0;
        let mut world = World::<DenseSection>::new([section]);
        let floor = (3..8)
            .flat_map(|x| {
                (3..8).map(move |z| BlockEdit {
                    position: BlockPosition([x, 0, z]),
                    state: STONE,
                })
            })
            .collect::<Vec<_>>();
        world.apply(&floor).unwrap();

        for (open, closed, wings, start, yaw, through) in [
            (
                GATE_X_OPEN,
                GATE_X,
                [[-1, 0, 0], [1, 0, 0]],
                [5.32, 1.0, 6.5],
                0.0,
                2,
            ),
            (
                GATE_Z_OPEN,
                GATE_Z,
                [[0, 0, -1], [0, 0, 1]],
                [6.5, 1.0, 5.32],
                -std::f32::consts::FRAC_PI_2,
                0,
            ),
        ] {
            for state in [closed, open] {
                let mut wall = vec![BlockEdit {
                    position: gate,
                    state,
                }];
                for dir in wings {
                    wall.push(BlockEdit {
                        position: gate.checked_offset(dir).unwrap(),
                        state: WOOD_FENCE,
                    });
                }
                world.apply(&wall).unwrap();
                let mut player = Game::courtyard().player();
                player.feet = start;
                player.yaw = yaw;
                for _ in 0..20 {
                    player.advance(
                        Motion {
                            forward: 1.0,
                            ..Motion::default()
                        },
                        &world,
                    );
                }
                assert_eq!(
                    player.feet[through] < 5.0,
                    state == open,
                    "{:?}",
                    player.feet
                );
            }
            for dir in wings {
                world
                    .apply(&[BlockEdit {
                        position: gate.checked_offset(dir).unwrap(),
                        state: AIR,
                    }])
                    .unwrap();
            }
        }
    }

    #[test]
    fn an_obstructed_gate_keeps_its_state_if_the_player_cannot_be_displaced() {
        use crate::content::GATE_X_OPEN;

        let gate = BlockPosition([5, 1, 5]);
        let mut fixture = Game::stone_age_world(1122).snapshot();
        fixture.stream = None;
        fixture.sections.clear();
        let mut blocks = vec![AIR; crate::SECTION_BLOCKS];
        blocks[..256].fill(STONE);
        blocks[gate.split().1.offset()] = GATE_X_OPEN;
        for dir in crate::fence::DIRECTIONS {
            let neighbor = gate.checked_offset(dir).unwrap();
            blocks[neighbor.split().1.offset()] = STONE;
        }
        fixture.sections.insert(gate.split().0, blocks);
        fixture.survival.as_mut().unwrap().vitals.spawn = Some(BlockPosition([7, 1, 7]));
        fixture.player.feet = [5.5, 1.0, 5.5];
        fixture.player.vertical_speed = 0.0;
        fixture.player.horizontal_motion = [0.0; 2];
        let eye = fixture.player.eye();
        let [x, y, z] = std::array::from_fn(|i| [5.1, 1.65, 5.5][i] - eye[i]);
        fixture.player.yaw = x.atan2(-z);
        fixture.player.pitch = y.atan2(x.hypot(z));
        let mut game = Game::restore(fixture).unwrap();
        assert_eq!(game.aim().map(|hit| hit.block), Some(gate));
        assert!(!game.player().collides(game.world()));

        let frame = game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Load(8))],
        );
        assert_eq!(frame.outcomes, [Outcome::SurvivalMessage("让开门口再操作")]);
        assert_eq!(game.world().block(gate), Some(GATE_X_OPEN));
        assert!(!game.player().collides(game.world()));
    }

    #[test]
    fn furnace_screen_stores_any_input_and_only_processes_a_recipe_with_fuel() {
        use crate::InventorySlot::{Bag, Container as FurnaceSlot};
        let mut fixture = Game::runtime_lab().snapshot();
        let at = BlockPosition([5, 1, 5]);
        fixture.player.feet = [5.5, 1.0, 8.5];
        fixture.player.pitch = -0.35;
        let survival = fixture.survival.as_mut().unwrap();
        let furnace = &mut survival.furnaces[0];
        furnace.progress = 25;
        furnace.fuel = None;
        furnace.output = 5;
        *survival.inventory.slot_mut(0).unwrap() = Some(Stack::new(Item::Stone, 8));
        *survival.inventory.slot_mut(1).unwrap() = Some(Stack::new(Item::IronOre, 16));
        *survival.inventory.slot_mut(2).unwrap() = Some(Stack::new(Item::Coal, 2));
        let mut game = Game::restore(fixture).unwrap();
        let at_furnace = |action| {
            Action::Survival(SurvivalAction::Inventory {
                station: CraftingStation::Furnace(at),
                action,
            })
        };
        let click = |slot| at_furnace(SlotAction::Click(slot, false));

        let actions = [
            click(FurnaceSlot(0)),
            click(Bag(1)),
            click(Bag(0)),
            click(FurnaceSlot(2)),
            click(FurnaceSlot(0)),
            at_furnace(SlotAction::Quick(Bag(2))),
        ];
        game.step(Motion::default(), &actions);
        let furnace = game.survival().unwrap().furnace(at).unwrap();
        assert_eq!(
            furnace.slots(),
            [
                Some(Stack::new(Item::Stone, 8)),
                Some(Stack::new(Item::Coal, 2)),
                Some(Stack::new(Item::Iron, 5))
            ]
        );
        assert_eq!((furnace.heat_left, furnace.progress), (0, 0));

        let actions = [
            click(FurnaceSlot(0)),
            click(FurnaceSlot(1)),
            click(Bag(2)),
            at_furnace(SlotAction::Quick(Bag(1))),
        ];
        game.step(Motion::default(), &actions);
        let furnace = game.survival().unwrap().furnace(at).unwrap();
        assert_eq!(furnace.fuel, Some(Stack::new(Item::Stone, 8)));
        assert_eq!(furnace.input_count(), 28);
        assert_eq!((furnace.heat_left, furnace.progress), (0, 0));

        let mut game = Game::restore(game.snapshot()).unwrap();
        let actions = [
            click(FurnaceSlot(1)),
            click(Bag(5)),
            at_furnace(SlotAction::Quick(Bag(2))),
            at_furnace(SlotAction::Quick(FurnaceSlot(2))),
        ];
        game.step(Motion::default(), &actions);
        let survival = game.survival().unwrap();
        let furnace = survival.furnace(at).unwrap();
        assert_eq!(furnace.progress, 1);
        assert_eq!(furnace.output, 0);
        assert_eq!(survival.inventory().count(Item::Iron), 5);
    }

    #[test]
    fn legacy_lava_items_pour_from_a_bucket_and_lava_cannot_be_mined() {
        let player = Game::runtime_lab().player();
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let mut survival = Survival::new(0);
        let item = Item::deserialize(
            serde::de::value::StrDeserializer::<serde::de::value::Error>::new("lava_source"),
        )
        .unwrap();
        let legacy = Stack::new(item, 2);
        assert_eq!(legacy, Stack::new(Item::LavaBucket, 2));
        assert_eq!(legacy.item.block(), None);
        survival.inventory.deposit(legacy);
        let block = BlockPosition([13, 0, 13]);
        let position = BlockPosition([13, 1, 13]);
        world
            .apply(&[BlockEdit {
                position: block,
                state: STONE,
            }])
            .unwrap();
        let hit = RayHit {
            block,
            face: [0, 1, 0],
            selection: [[0.0; 3], [1.0; 3]],
        };
        let mut changed = BTreeSet::new();
        assert_eq!(
            survival.place(HeldSlot::Bag(0), hit, player, 0, &mut world, &mut changed),
            Ok(BlockEdit {
                position,
                state: LAVA_SOURCE
            })
        );
        assert_eq!(world.block(position), Some(LAVA_SOURCE));
        assert_eq!(survival.inventory.count(Item::LavaBucket), 1);
        assert_eq!(survival.inventory.count(Item::Bucket), 1);
        assert_eq!(
            survival.mine(0, position, 0, &mut world, &mut changed),
            Err("Lava requires a container")
        );
        assert_eq!(world.block(position), Some(LAVA_SOURCE));
        assert!(survival.drops.is_empty());
    }

    #[test]
    fn cup_placement_rejects_partial_support_and_drops_the_same_cup_when_undermined() {
        let mut survival = Survival::new(0);
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let player = Game::runtime_lab().player();
        let support = BlockPosition([4, 0, 4]);
        let target = BlockPosition([4, 1, 4]);
        let hit = RayHit {
            block: support,
            face: [0, 1, 0],
            selection: [[0.0; 3], [1.0; 3]],
        };
        survival.inventory.deposit(Stack::new(Item::MilkCup, 1));
        let mut changed = BTreeSet::new();
        world
            .apply(&[BlockEdit {
                position: support,
                state: crate::content::WOOD_SLAB,
            }])
            .unwrap();
        assert_eq!(
            survival.place(HeldSlot::Bag(0), hit, player, 0, &mut world, &mut changed),
            Err("The cup needs a solid top surface")
        );
        assert_eq!(survival.inventory.count(Item::MilkCup), 1);
        world
            .apply(&[BlockEdit {
                position: support,
                state: STONE,
            }])
            .unwrap();
        survival
            .place(HeldSlot::Bag(0), hit, player, 0, &mut world, &mut changed)
            .unwrap();
        assert_eq!(world.block(target), Item::MilkCup.placed_cup());
        assert!(!is_solid(world.block(target).unwrap()));
        survival
            .harvest(support, STONE, &mut world, &mut changed)
            .unwrap();
        assert_eq!(world.block(target), Some(AIR));
        assert_eq!(
            survival
                .drops
                .iter()
                .filter(|drop| drop.stack.item == Item::MilkCup)
                .count(),
            1,
        );
    }

    #[test]
    fn discarding_water_keeps_held_and_placed_containers() {
        let mut survival = Survival::new(0);
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let mut changed = BTreeSet::new();
        let main = HeldSlot::Bag(0);
        *survival.held_mut(main) = Some(Stack::new(Item::WaterCup, 2));
        survival
            .discard_water(main, None, &mut world, &mut changed)
            .unwrap();
        assert_eq!(survival.held(main), Some(Stack::new(Item::WaterCup, 1)));
        assert_eq!(survival.inventory.count(Item::Cup), 1);
        assert_eq!(survival.raw_drinks, 0);

        let off = HeldSlot::Offhand;
        for item in [Item::Waterskin, Item::DurableWaterskin] {
            let mut water = crate::camp::WaterPortions::EMPTY;
            water
                .fill(Item::BoiledWaterCup, item.water_capacity().unwrap(), false)
                .unwrap();
            *survival.held_mut(off) = Some(Stack::new(item, 1).with_water(water));
            survival
                .discard_water(off, None, &mut world, &mut changed)
                .unwrap();
            assert_eq!(survival.held(off), Some(Stack::new(item, 1)));
        }

        let at = BlockPosition([4, 1, 4]);
        let target = RayHit {
            block: at,
            face: [0, 1, 0],
            selection: [[0.0; 3], [1.0; 3]],
        };
        world
            .apply(&[BlockEdit {
                position: at,
                state: Item::BoiledWaterCup.placed_cup().unwrap(),
            }])
            .unwrap();
        *survival.held_mut(main) = None;
        survival
            .discard_water(main, Some(target), &mut world, &mut changed)
            .unwrap();
        assert_eq!(world.block(at), Item::Cup.placed_cup());
        assert!(survival.drops.is_empty());
    }

    #[test]
    fn mining_the_support_drops_a_placed_flower_once() {
        let mut survival = Survival::new(0);
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let support = BlockPosition([4, 1, 4]);
        let flower = BlockPosition([4, 2, 4]);
        let player = Game::runtime_lab().player();
        let mut changed = BTreeSet::new();
        world
            .apply(&[BlockEdit {
                position: support,
                state: DIRT,
            }])
            .unwrap();
        survival.inventory.deposit(Stack::new(Item::Dandelion, 1));
        survival
            .place(
                HeldSlot::Bag(0),
                RayHit {
                    block: support,
                    face: [0, 1, 0],
                    selection: [[0.0; 3], [1.0; 3]],
                },
                player,
                0,
                &mut world,
                &mut changed,
            )
            .unwrap();
        assert_eq!(world.block(flower), Some(crate::content::DANDELION));
        survival
            .mine(0, support, 1, &mut world, &mut changed)
            .unwrap();
        assert_eq!(world.block(support), Some(AIR));
        assert_eq!(world.block(flower), Some(AIR));
        let flowers: Vec<_> = survival
            .drops()
            .iter()
            .filter(|drop| drop.stack.item == Item::Dandelion)
            .map(|drop| drop.stack)
            .collect();
        assert_eq!(flowers, [Stack::new(Item::Dandelion, 1)]);
    }

    #[test]
    fn crop_progress_uses_the_same_reusable_fields_as_other_object_details() {
        let mut snapshot = Game::runtime_lab().snapshot();
        use crate::inspection::{InspectionDetail, inspect_block};
        let position = BlockPosition([3, 2, 7]);
        let crop = Crop {
            position,
            age: CropKind::Wheat.grow_ticks(),
            growth_fraction: CropFraction::default(),
            harvest: None,
            starting_fertility: None,
            moisture_samples: crate::crop::MoistureSamples::default(),
            ripe_soil_moisture: None,
            valved_this_crop: false,
            line: SeedLine::standard(CropKind::Wheat),
            planted_at: 0,
        };
        for (at, state) in [
            (position, crop.state()),
            (BlockPosition([3, 1, 7]), FARMLAND),
        ] {
            let (section, index) = at.split();
            snapshot.sections.get_mut(&section).unwrap()[index.offset()] = state;
        }
        snapshot.survival.as_mut().unwrap().crops.push(crop);
        let game = Game::restore(snapshot).unwrap();
        let hit = RayHit {
            block: position,
            face: [0, 0, 1],
            selection: [[0.0; 3], [1.0; 3]],
        };
        let compact = inspect_block(&game, hit, false).unwrap();
        assert!(compact.details.is_empty());
        let expanded = inspect_block(&game, hit, true).unwrap();
        assert!(
            expanded
                .details
                .iter()
                .any(|field| matches!(field, InspectionDetail::Text(label) if label == "Mature"))
        );
        assert!(expanded.details.iter().any(
            |field| matches!(field, InspectionDetail::Progress { fraction, .. } if *fraction == 1.0)
        ));
        let mode = game.survival().unwrap();
        assert!(mode.mining_permission(position, COBBLESTONE, None).is_err());
        assert!(
            mode.mining_permission(position, STONE, Some(Item::StonePick))
                .is_ok()
        );
        assert!(
            mode.mining_permission(position, FOUNDATION, Some(Item::StonePick))
                .is_err()
        );
    }

    #[test]
    fn placement_replaces_grass_but_preserves_wheat_solid_blocks_and_player_space() {
        let mut survival = Survival::new(0);
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        survival.inventory.deposit(Stack::new(Item::Hopper, 2));
        let target = BlockPosition([4, 1, 4]);
        let support = BlockPosition([4, 0, 4]);
        let mut player = Player {
            feet: [4.5, 1.0, 4.5],
            yaw: 0.0,
            pitch: 0.0,
            vertical_speed: 0.0,
            horizontal_motion: [0.0; 2],
            ice_inertia: false,
            jump_cooldown: 0,
            crouched: false,
            swimming: false,
        };
        let hit = RayHit {
            block: support,
            face: [0, 1, 0],
            selection: [[0.0; 3], [1.0; 3]],
        };
        world
            .apply(&[BlockEdit {
                position: support,
                state: STONE,
            }])
            .unwrap();
        let mut changed = BTreeSet::new();
        assert_eq!(
            survival.place(HeldSlot::Bag(0), hit, player, 0, &mut world, &mut changed),
            Err("Placement blocked")
        );
        player.feet = [4.5, 1.0, 6.5];
        for state in [CROP, RIPE_CROP, STONE] {
            world
                .apply(&[BlockEdit {
                    position: target,
                    state,
                }])
                .unwrap();
            assert_eq!(
                survival.place(HeldSlot::Bag(0), hit, player, 0, &mut world, &mut changed),
                Err("Placement blocked")
            );
            assert_eq!(world.block(target), Some(state));
        }
        assert_eq!(survival.inventory.count(Item::Hopper), 2);
        world
            .apply(&[BlockEdit {
                position: target,
                state: WILD_GRASS,
            }])
            .unwrap();
        let grass_hit = RayHit {
            block: target,
            ..hit
        };
        assert_eq!(
            survival.place(
                HeldSlot::Bag(0),
                grass_hit,
                player,
                0,
                &mut world,
                &mut changed,
            ),
            Ok(BlockEdit {
                position: target,
                state: HOPPER
            })
        );
        assert_eq!(world.block(target), Some(HOPPER));
        assert_eq!(survival.inventory.count(Item::Hopper), 1);
    }

    #[test]
    fn a_spring_fills_the_selected_cup_and_crafting_returns_it() {
        let mut survival = Survival::new(0);
        survival.inventory.deposit(Stack::new(Item::Lumber, 2));
        survival.inventory.deposit(Stack::new(Item::Wheat, 1));
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let spring = BlockPosition([6, 1, 6]);
        world
            .apply(&[BlockEdit {
                position: spring,
                state: SPRING,
            }])
            .unwrap();
        let player = Player {
            feet: [6.5, 1.0, 9.5],
            yaw: 0.0,
            pitch: -0.34,
            vertical_speed: 0.0,
            horizontal_motion: [0.0; 2],
            ice_inertia: false,
            jump_cooldown: 0,
            crouched: false,
            swimming: false,
        };
        assert!(player.aim(&world, Some(&survival)).is_none());
        assert_eq!(player.water_target(&world, Some(&survival)), Some(spring));
        let mut changed = BTreeSet::new();
        let cup_recipe = recipe_entries(Some(Item::Cup))
            .find_map(|(id, recipe)| (recipe.result.item == Item::Cup).then_some(id))
            .unwrap();
        let porridge_recipe = recipe_entries(Some(Item::Porridge))
            .find_map(|(id, recipe)| (recipe.result.item == Item::Porridge).then_some(id))
            .unwrap();
        assert_eq!(
            survival.execute(
                SurvivalAction::Craft(cup_recipe),
                0,
                player,
                player,
                &mut world,
                (&mut changed, &mut Vec::new()),
            ),
            (Outcome::SurvivalMessage("Cup"), None)
        );
        let slot = survival
            .inventory
            .slots()
            .iter()
            .position(|entry| entry.is_some_and(|stack| stack.item == Item::Cup))
            .unwrap();
        assert_eq!(
            survival.execute(
                SurvivalAction::Load(slot),
                0,
                player,
                player,
                &mut world,
                (&mut changed, &mut Vec::new()),
            ),
            (Outcome::SurvivalMessage("Cup filled"), None)
        );
        assert_eq!(survival.inventory.count(Item::Cup), 0);
        assert_eq!(
            survival.execute(
                SurvivalAction::Craft(porridge_recipe),
                0,
                player,
                player,
                &mut world,
                (&mut changed, &mut Vec::new()),
            ),
            (Outcome::SurvivalMessage("Wheat porridge"), None)
        );
        assert_eq!(survival.inventory.count(Item::WaterCup), 0);
        assert_eq!(survival.inventory.count(Item::Porridge), 1);
        assert_eq!(survival.inventory.count(Item::Cup), 1);
    }

    #[test]
    fn starvation_timer_restores_at_the_next_damage_tick() {
        let mut fixture = Game::runtime_lab().snapshot();
        fixture.survival.as_mut().unwrap().food = FoodPoints::default();
        fixture.survival.as_mut().unwrap().saturation = FoodPoints::default();
        let mut game = Game::restore(fixture).unwrap();
        for _ in 0..79 {
            game.step(Motion::default(), &[]);
        }
        assert_eq!(game.survival().unwrap().health(), 20.0);
        let mut saved = Game::restore(game.snapshot()).unwrap();
        saved.step(Motion::default(), &[]);
        assert_eq!(saved.survival().unwrap().health(), 19.0);
    }

    #[test]
    fn ageing_a_drop_does_not_consume_or_duplicate_inventory() {
        let section = SectionPosition::new([0, 0, 0]).unwrap();
        let mut world = World::new([section]);
        let player = Player {
            feet: [14.5, 1.0, 14.5],
            yaw: 0.0,
            pitch: 0.0,
            vertical_speed: 0.0,
            horizontal_motion: [0.0; 2],
            ice_inertia: false,
            jump_cooldown: 0,
            crouched: false,
            swimming: false,
        };
        let mut survival = Survival::new(0);
        survival.drops.push(GroundDrop {
            position: BlockPosition([0, 2, 0]),
            stack: Stack::new(Item::Stone, 1),
            lockout: 1,
            age: DROP_LIFETIME - 2,
            scatter: None,
            flight: None,
            landing_from: None,
            slide_from: None,
            animation_seed: None,
            wild_seed_source: None,
            from_cleaning_grain: false,
        });
        let mut changed = BTreeSet::new();
        survival.tick(0, player, &mut world, &mut changed);
        assert_eq!(survival.drops[0].position, BlockPosition([0, 1, 0]));
        assert_eq!(survival.drops[0].lockout, 0);
        survival.tick(1, player, &mut world, &mut changed);
        assert!(survival.drops.is_empty());
        assert_eq!(survival.inventory.count(Item::Stone), 0);
    }

    #[test]
    fn grounded_drops_slide_together_within_capacity_and_match_material() {
        use crate::content::WoodSpecies;
        let section = SectionPosition::new([0, 0, 0]).unwrap();
        let mut world = World::new([section]);
        world
            .apply(&[4, 5].map(|x| BlockEdit {
                position: BlockPosition([x, 0, 5]),
                state: STONE,
            }))
            .unwrap();
        let mut mode = Survival::new(1122);
        let capacity = Item::Stick.capacity();
        let stick = |species, n| Stack::new(Item::Stick, n).with_wood_species(species);
        let anchor = BlockPosition([4, 1, 5]);
        let neighbor = BlockPosition([5, 1, 5]);
        mode.spawn_drop(anchor, stick(WoodSpecies::Oak, capacity - 1), 0);
        mode.spawn_drop(neighbor, stick(WoodSpecies::Oak, 3), 0);
        mode.spawn_drop(neighbor, stick(WoodSpecies::Birch, 2), 0);
        for (drop, scatter) in mode
            .drops
            .iter_mut()
            .zip([[180, 128], [90, 128], [92, 132]])
        {
            drop.scatter = Some(u16::from_le_bytes(scatter));
        }
        let start = mode.drops[1].center();
        mode.coalesce_ground_drops(&world);
        assert_eq!(mode.drops[1].settled_center(0.0), start);
        assert!(mode.drops[1].center()[0] < start[0]);
        for _ in 0..12 {
            mode.coalesce_ground_drops(&world);
        }
        assert_eq!(mode.drops[0].stack, stick(WoodSpecies::Oak, capacity));
        assert_eq!(mode.drops[1].stack, stick(WoodSpecies::Oak, 2));
        assert_eq!(mode.drops[2].stack, stick(WoodSpecies::Birch, 2));
    }

    #[test]
    fn drops_from_one_block_keep_distinct_offsets_when_falling() {
        let origin = BlockPosition([2, 3, -4]);
        let mut survival = Survival::new(1122);
        for _ in 0..2 {
            survival.spawn_drop(origin, Stack::new(Item::Stone, 1), 0);
        }
        let first = survival.drops[0];
        let second = survival.drops[1];
        assert_ne!(first.center(), second.center());
        let mut lower = first;
        lower.position.0[1] -= 1;
        assert_eq!(first.center()[0], lower.center()[0]);
        assert_eq!(first.center()[2], lower.center()[2]);
    }

    #[test]
    fn drying_racks_pause_under_rain_and_keep_drying_under_a_roof() {
        let exposed = BlockPosition([6, 1, 6]);
        let sheltered = BlockPosition([10, 1, 6]);
        let tick = WORLD_DAY_TICKS + 200;
        let mut world = World::new([exposed.split().0]);
        world
            .apply(&[
                BlockEdit {
                    position: exposed,
                    state: crate::content::DRYING_RACK,
                },
                BlockEdit {
                    position: sheltered,
                    state: crate::content::DRYING_RACK,
                },
                BlockEdit {
                    position: BlockPosition([10, 4, 6]),
                    state: crate::content::STONE,
                },
            ])
            .unwrap();
        let seed = (0..256)
            .find(|&seed| {
                Weather::at(seed, tick).kind == WeatherKind::Overcast
                    && rain_reaches(&world, seed, tick, exposed)
            })
            .expect("spring rain in the test area");
        let mut mode = Survival::new(seed);
        mode.enable_climate();
        mode.drying_batches = [exposed, sheltered]
            .into_iter()
            .map(|at| {
                crate::preservation::DryingBatch::new(at, Stack::new(Item::Carrot, 1)).unwrap()
            })
            .collect();
        let mut changed = BTreeSet::new();
        mode.tick_drying_racks(tick, &world, &mut changed);
        assert_eq!(mode.drying_at(exposed).unwrap().progress, 0.0);
        assert_eq!(mode.drying_at(sheltered).unwrap().progress, 0.01);
        let clear_tick = tick + WORLD_DAY_TICKS;
        assert_eq!(Weather::at(seed, clear_tick).kind, WeatherKind::Clear);
        mode.tick_drying_racks(clear_tick, &world, &mut changed);
        assert!(mode.drying_at(exposed).unwrap().progress > 0.0);
    }

    #[test]
    fn same_conditions_ripen_at_the_same_elapsed_tick() {
        use crate::content::FARMLAND_WET;
        for (seed, x, planted_at, duration) in [
            (42, -1, 0, 3000),
            (1122, 0, 1, 3000),
            (42, 15, 24 * WORLD_DAY_TICKS, 6000),
            (1122, 16, 24 * WORLD_DAY_TICKS + 1, 6000),
        ] {
            let soil = BlockPosition([x, 1, 7]);
            let plant = offset(soil, 1).unwrap();
            let mut world = World::new([soil.split().0]);
            let mut mode = Survival::new(seed);
            mode.climate_enabled = true;
            mode.crops.push(Crop {
                position: plant,
                age: 0,
                growth_fraction: CropFraction::default(),
                harvest: None,
                starting_fertility: None,
                moisture_samples: crate::crop::MoistureSamples::default(),
                ripe_soil_moisture: None,
                valved_this_crop: false,
                line: SeedLine::default(),
                planted_at,
            });
            world
                .apply(&[
                    BlockEdit {
                        position: soil,
                        state: FARMLAND_WET,
                    },
                    BlockEdit {
                        position: plant,
                        state: mode.crops[0].state(),
                    },
                ])
                .unwrap();
            let player = crate::Game::courtyard().player();
            let mut changed = BTreeSet::new();
            let last_tick = planted_at + duration - 1;
            for tick in planted_at..last_tick {
                mode.tick(tick, player, &mut world, &mut changed);
            }
            assert_eq!(mode.crops[0].age, GROW_TICKS - 1);
            mode.tick(last_tick, player, &mut world, &mut changed);
            assert_eq!(mode.crops[0].age, GROW_TICKS);
            assert_eq!(world.block(plant), Some(crate::content::RIPE_CROP));
        }
    }

    #[test]
    fn last_second_hand_watering_and_ripe_watering_keep_the_normal_wheat_band() {
        let player = crate::Game::courtyard().player();
        let patch: Vec<_> = (4..12)
            .flat_map(|x| (4..12).map(move |z| BlockPosition([x, 2, z])))
            .collect();
        // Hold the soil moisture at the tested levels so only the time
        // of watering changes. The normal crop clock and hand action run.
        let simulate = |initial_moisture, water_at| {
            let mut world = World::new([patch[0].split().0]);
            let mut mode = Survival::new(1122);
            mode.begin_stone_age();
            let mut changed = BTreeSet::new();
            for &position in &patch {
                mode.crops.push(Crop::new(position, SeedLine::default(), 0));
                world
                    .apply(&[
                        BlockEdit {
                            position: offset(position, -1).unwrap(),
                            state: farmland_state(initial_moisture, false),
                        },
                        BlockEdit {
                            position,
                            state: CROP,
                        },
                    ])
                    .unwrap();
            }
            let mut ripe = None;
            let mut sounds = Vec::new();
            for tick in 0..=3000 {
                if water_at == Some(tick) {
                    for &position in &patch {
                        *mode.inventory.slot_mut(0).unwrap() = Some(Stack::new(Item::WaterCup, 1));
                        let hit = RayHit {
                            block: position,
                            face: [0, 1, 0],
                            selection: [[0.0; 3], [1.0; 3]],
                        };
                        assert_eq!(
                            mode.interact(
                                HeldSlot::Bag(0),
                                hit,
                                tick,
                                &mut world,
                                &mut changed,
                                &mut sounds
                            ),
                            Ok("已浇湿耕地")
                        );
                        assert_eq!(mode.inventory.held(0).unwrap().item, Item::Cup);
                    }
                }
                mode.tick(tick, player, &mut world, &mut changed);
                if mode.crops[0].harvest.is_some() {
                    ripe.get_or_insert(tick + 1);
                }
            }
            let grain: Vec<_> = mode
                .crops
                .iter()
                .map(|crop| crop.harvest.unwrap().units)
                .collect();
            let three = grain.iter().filter(|&&n| n == 3).count();
            let elapsed = ripe.unwrap();
            println!(
                "64 wheat plots, initial moisture {initial_moisture}, hand water {water_at:?}, mature in {elapsed} ticks, {three} upper yields"
            );
            (elapsed, grain)
        };
        let (irrigated, _) = simulate(6, None);
        let (hand, _) = simulate(4, Some(2980));
        let (ordinary, plain) = simulate(4, None);
        let (late, watered) = simulate(4, Some(3000));
        assert_eq!((irrigated, hand, ordinary, late), (2400, 3000, 3000, 3000));
        assert_eq!(plain, watered);
    }

    #[test]
    fn rice_samples_zero_while_paused_and_freezes_at_maturity() {
        let soil = BlockPosition([7, 1, 7]);
        let plant = offset(soil, 1).unwrap();
        let channel = soil.checked_offset([1, 0, 0]).unwrap();
        let mut world = World::new([soil.split().0]);
        let mut mode = Survival::new(1122);
        let crop = Crop::new(plant, SeedLine::standard(CropKind::Rice), 0);
        world
            .apply(&[
                BlockEdit {
                    position: soil,
                    state: farmland_state(7, false),
                },
                BlockEdit {
                    position: plant,
                    state: crop.state(),
                },
                BlockEdit {
                    position: channel,
                    state: crate::content::SPRING,
                },
            ])
            .unwrap();
        mode.crops.push(crop);
        let player = crate::Game::courtyard().player();
        let mut changed = BTreeSet::new();
        for tick in 0..5980 {
            mode.tick(tick, player, &mut world, &mut changed);
        }
        let state = (mode.crops[0].age, mode.crops[0].growth_fraction);
        assert!(mode.crops[0].harvest.is_none());
        world
            .apply(&[
                BlockEdit {
                    position: channel,
                    state: AIR,
                },
                BlockEdit {
                    position: soil,
                    state: farmland_state(0, false),
                },
            ])
            .unwrap();
        let dry_until = 5980 + WORLD_DAY_TICKS / 2;
        for tick in 5980..dry_until {
            mode.tick(tick, player, &mut world, &mut changed);
        }
        assert_eq!((mode.crops[0].age, mode.crops[0].growth_fraction), state);
        assert_eq!(mode.crops[0].moisture_samples.rounded(7), 3);
        world
            .apply(&[BlockEdit {
                position: channel,
                state: crate::content::SPRING,
            }])
            .unwrap();
        for tick in dry_until..dry_until + 20 {
            mode.tick(tick, player, &mut world, &mut changed);
        }
        let resolved = mode.crops[0].clone();
        assert_eq!(resolved.moisture_samples.rounded(7), 3);
        assert!(resolved.harvest.is_some());
        for tick in dry_until + 20..dry_until + 120 {
            mode.tick(tick, player, &mut world, &mut changed);
        }
        assert_eq!(mode.crops[0], resolved);
        mode.crops[0].regrow(dry_until + 120);
        assert!(mode.crops[0].moisture_samples.is_empty());
        assert!(mode.crops[0].harvest.is_none());
    }

    #[test]
    fn soil_moisture_sets_growth_rate_and_degradation_sets_yield() {
        let soil = BlockPosition([7, 1, 7]);
        let plant = offset(soil, 1).unwrap();
        let expected = [0, 12, 13, 16, 19, 19, 24, 24];
        for (state, expected) in expected
            .into_iter()
            .enumerate()
            .map(|(level, age)| (farmland_state(level as u8, false), age))
            .chain([(farmland_state(7, true), 16)])
        {
            let mut world = World::new([soil.split().0]);
            let mut mode = Survival::new(1122);
            let crop = Crop {
                position: plant,
                age: 0,
                growth_fraction: CropFraction::default(),
                harvest: None,
                starting_fertility: None,
                moisture_samples: crate::crop::MoistureSamples::default(),
                ripe_soil_moisture: None,
                valved_this_crop: false,
                line: SeedLine::default(),
                planted_at: 0,
            };
            world
                .apply(&[
                    BlockEdit {
                        position: soil,
                        state,
                    },
                    BlockEdit {
                        position: plant,
                        state: crop.state(),
                    },
                ])
                .unwrap();
            mode.crops.push(crop);
            let player = crate::Game::courtyard().player();
            let mut changed = BTreeSet::new();
            for tick in 0..120 {
                mode.tick(tick, player, &mut world, &mut changed);
            }
            assert_eq!(mode.crops[0].age, expected);
        }
        let mut line = SeedLine::default();
        line.abundant = true;
        let normal = cultivated_drops(
            line,
            Some(Harvest::for_plant(line, crate::soil::NATURAL, 4, 0, 0)),
        );
        let degraded = cultivated_drops(line, Some(Harvest::for_plant(line, 0, 4, 0, 0)));
        assert_eq!((normal[0].count, normal[1].count), (3, 2));
        assert_eq!((degraded[0].count, degraded[1].count), (1, 1));
        assert_eq!(degraded[1].seed_line(), Some(line));
    }

    #[test]
    fn normal_interaction_drives_a_signal_and_pushes_one_block_across_a_section() {
        let mut survival = Survival::new(0);
        let mut world = World::new([-1, 0].map(|x| SectionPosition::new([x, 0, 0]).unwrap()));
        let switch = BlockPosition([-1, 1, 5]);
        let wire = BlockPosition([0, 1, 5]);
        let actuator = BlockPosition([1, 1, 5]);
        let source = BlockPosition([2, 1, 5]);
        let destination = BlockPosition([3, 1, 5]);
        world
            .apply(&[
                BlockEdit {
                    position: switch,
                    state: SIGNAL_SWITCH,
                },
                BlockEdit {
                    position: wire,
                    state: SIGNAL_WIRE,
                },
                BlockEdit {
                    position: actuator,
                    state: ACTUATOR,
                },
                BlockEdit {
                    position: source,
                    state: STONE,
                },
            ])
            .unwrap();
        let player = Player {
            feet: [-0.5, 1.0, 8.5],
            yaw: 0.0,
            pitch: -0.34,
            vertical_speed: 0.0,
            horizontal_motion: [0.0; 2],
            ice_inertia: false,
            jump_cooldown: 0,
            crouched: false,
            swimming: false,
        };
        assert_eq!(player.aim(&world, Some(&survival)).unwrap().block, switch);
        let mut changed = BTreeSet::new();
        assert_eq!(
            survival.execute(
                SurvivalAction::Load(0),
                0,
                player,
                player,
                &mut world,
                (&mut changed, &mut Vec::new()),
            ),
            (Outcome::SurvivalMessage("Signal enabled"), None)
        );
        for _ in 0..6 {
            survival.tick_world_rules(0, player, &mut world, &mut changed, &[], &mut Vec::new());
        }
        assert_eq!(world.block(wire), Some(SIGNAL_WIRE_MAX));
        assert_eq!(world.block(actuator), Some(ACTUATOR_ON));
        assert_eq!(world.block(source), Some(AIR));
        assert_eq!(world.block(destination), Some(STONE));
        assert_eq!(
            survival.execute(
                SurvivalAction::Load(0),
                0,
                player,
                player,
                &mut world,
                (&mut changed, &mut Vec::new()),
            ),
            (Outcome::SurvivalMessage("Signal disabled"), None)
        );
        for _ in 0..6 {
            survival.tick_world_rules(0, player, &mut world, &mut changed, &[], &mut Vec::new());
        }
        assert_eq!(world.block(wire), Some(SIGNAL_WIRE));
        assert_eq!(world.block(actuator), Some(ACTUATOR));
        assert_eq!(world.block(destination), Some(STONE));
    }

    #[test]
    fn opening_a_gate_reaches_idle_water_across_the_storage_boundary() {
        let source = BlockPosition([15, 2, 6]);
        let east = BlockPosition([16, 2, 6]);
        let west = BlockPosition([14, 2, 6]);
        let gate = BlockPosition([18, 1, 6]);
        let mut world = World::<DenseSection>::new([source.split().0, east.split().0]);
        let mut floor: Vec<_> = (9..=21)
            .flat_map(|x| {
                (0..=12).map(move |z| BlockEdit {
                    position: BlockPosition([x, 1, z]),
                    state: STONE,
                })
            })
            .collect();
        floor.push(BlockEdit {
            position: source,
            state: SPRING,
        });
        world.apply(&floor).unwrap();
        let mut survival = Survival::new(1122);
        let player = Game::runtime_lab().player();
        let mut changed = BTreeSet::new();
        survival.rules.apply(
            &mut world,
            &mut changed,
            &[BlockEdit {
                position: gate,
                state: AIR,
            }],
        );
        for tick in 1..=5 {
            survival.tick_world_rules(tick, player, &mut world, &mut changed, &[], &mut Vec::new());
        }
        assert_eq!(world.block(east), Some(FluidKind::Water.flow_state(7)));
        assert_eq!(world.block(west), Some(AIR));
    }

    #[test]
    fn lab_bin_transfers_across_zero_and_restores_its_cooldown() {
        let source = BlockPosition([-1, 1, 5]);
        let bin = BlockPosition([0, 1, 5]);
        let mut fixture = Game::runtime_lab().snapshot();
        let furnace = &mut fixture.survival.as_mut().unwrap().furnaces[0];
        let (old_section, old_index) = furnace.position.split();
        fixture.sections.get_mut(&old_section).unwrap()[old_index.offset()] = AIR;
        furnace.position = source;
        furnace.output = 3;
        let (section, index) = source.split();
        let mut left = vec![AIR; SECTION_BLOCKS];
        left[index.offset()] = FURNACE;
        fixture.sections.insert(section, left);
        fixture.player.feet = [0.5, 1.0, 8.5];
        fixture.player.pitch = (-1.7_f32).atan2(3.0);
        assert_eq!(
            fixture
                .survival
                .as_mut()
                .unwrap()
                .inventory
                .deposit(Stack::new(Item::StoneBoundChest, 1)),
            0
        );
        let mut game = Game::restore(fixture).unwrap();
        let slot = game
            .survival()
            .unwrap()
            .inventory
            .slots()
            .iter()
            .position(|slot| slot.is_some_and(|stack| stack.item == Item::StoneBoundChest))
            .unwrap();
        assert_eq!(game.aim().unwrap().block, BlockPosition([0, 0, 5]));
        let report = game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Place(slot))],
        );
        assert_eq!(report.outcomes, [Outcome::SurvivalMessage("Block placed")]);
        assert_eq!(
            report.placed_blocks,
            [BlockEdit {
                position: bin,
                state: STONE_BOUND_CHEST
            }]
        );
        assert_eq!(game.world().block(bin), Some(STONE_BOUND_CHEST));
        let mode = game.survival().unwrap();
        assert_eq!(mode.furnace(source).unwrap().output, 2);
        assert_eq!(mode.output_bin(bin).unwrap().ingots(), 1);
        assert_eq!(mode.output_bin(bin).unwrap().cooldown_ticks(), 8);

        for _ in 0..3 {
            game.step(Motion::default(), &[]);
        }
        let mut reopened = Game::restore(game.snapshot()).unwrap();
        assert_eq!(
            reopened
                .survival()
                .unwrap()
                .output_bin(bin)
                .unwrap()
                .cooldown_ticks(),
            5
        );
        for _ in 0..4 {
            game.step(Motion::default(), &[]);
            reopened.step(Motion::default(), &[]);
            assert_eq!(
                reopened
                    .survival()
                    .unwrap()
                    .output_bin(bin)
                    .unwrap()
                    .ingots(),
                1
            );
        }
        game.step(Motion::default(), &[]);
        reopened.step(Motion::default(), &[]);
        assert_eq!(game.snapshot(), reopened.snapshot());
        let mode = reopened.survival().unwrap();
        assert_eq!(mode.furnace(source).unwrap().output, 1);
        assert_eq!(mode.output_bin(bin).unwrap().ingots(), 2);

        let mut face_bin = reopened.snapshot();
        face_bin.player.pitch = (-1.04_f32).atan2(3.0);
        let mut reopened = Game::restore(face_bin).unwrap();
        assert_eq!(reopened.aim().unwrap().block, bin);
        let collected = reopened.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Collect)],
        );
        assert_eq!(
            collected.outcomes,
            [Outcome::SurvivalMessage("Bin ingots collected")]
        );
        let mode = reopened.survival().unwrap();
        assert_eq!(mode.inventory.count(Item::Iron), 2);
        assert_eq!(mode.furnace(source).unwrap().output, 1);
        assert_eq!(mode.output_bin(bin).unwrap().ingots(), 0);
    }

    #[test]
    fn target_mining_rechecks_current_block_before_consuming_tool() {
        let mut game = Game::runtime_lab();
        let position = game.aim().unwrap().block;
        let state = game.world().block(position).unwrap();
        let initial = game.survival().unwrap().inventory.held(2).unwrap();
        let report = game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::MineTarget {
                slot: 2,
                position,
                state: AIR,
            })],
        );
        assert_eq!(
            report.outcomes,
            [Outcome::SurvivalMessage("Mining target changed")]
        );
        assert_eq!(game.survival().unwrap().inventory.held(2), Some(initial));
        assert_eq!(game.world().block(position), Some(state));
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::MineTarget {
                slot: 2,
                position,
                state,
            })],
        );
        assert_eq!(game.world().block(position), Some(AIR));
        assert_eq!(
            game.survival()
                .unwrap()
                .inventory
                .held(2)
                .unwrap()
                .remaining_durability(),
            initial.remaining_durability().map(|value| value - 1)
        );
    }

    #[test]
    fn wheat_selection_uses_each_live_growth_stage() {
        let mut survival = Survival::new(0);
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let position = BlockPosition([6, 1, 8]);
        let player = Player {
            feet: [6.5, 1.0, 10.5],
            yaw: 0.0,
            pitch: -0.64,
            vertical_speed: 0.0,
            horizontal_motion: [0.0; 2],
            ice_inertia: false,
            jump_cooldown: 0,
            crouched: false,
            swimming: false,
        };
        for stage in 0_u16..8 {
            let age = stage * GROW_TICKS / 8;
            let crop = Crop {
                position,
                age,
                growth_fraction: CropFraction::default(),
                harvest: None,
                starting_fertility: None,
                moisture_samples: crate::crop::MoistureSamples::default(),
                ripe_soil_moisture: None,
                valved_this_crop: false,
                line: SeedLine::default(),
                planted_at: 0,
            };
            let state = crop.state();
            survival.crops = vec![crop];
            world.apply(&[BlockEdit { position, state }]).unwrap();
            let hit = player.aim(&world, Some(&survival)).unwrap();
            assert_eq!(hit.block, position);
            assert_eq!(hit.selection[1], [1.0, f32::from(stage + 1) / 8.0, 1.0]);
        }
        survival.crops[0].age = 0;
        world
            .apply(&[BlockEdit {
                position,
                state: CROP,
            }])
            .unwrap();
        let above = Player {
            pitch: -0.40,
            ..player
        };
        assert!(above.aim(&world, Some(&survival)).is_none());
    }

    #[test]
    fn clicking_the_thin_fire_selection_extinguishes_without_wearing_the_tool() {
        let mut survival = Survival::new(0);
        survival.inventory.deposit(Stack::new(Item::StonePick, 1));
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let mut changed = BTreeSet::new();
        let position = BlockPosition([6, 1, 8]);
        survival.rules.apply(
            &mut world,
            &mut changed,
            &[
                BlockEdit {
                    position: position.checked_offset([0, -1, 0]).unwrap(),
                    state: STONE,
                },
                BlockEdit {
                    position,
                    state: FIRE,
                },
            ],
        );
        let player = Player {
            feet: [6.5, 1.0, 10.5],
            yaw: 0.0,
            pitch: -0.64,
            vertical_speed: 0.0,
            horizontal_motion: [0.0; 2],
            ice_inertia: false,
            jump_cooldown: 0,
            crouched: false,
            swimming: false,
        };
        let above = Player {
            pitch: -0.40,
            ..player
        };
        assert!(above.aim(&world, Some(&survival)).is_none());
        let hit = player.aim(&world, Some(&survival)).unwrap();
        assert_eq!(hit.block, position);
        assert_eq!(hit.selection, [[0.0; 3], [1.0, 0.0625, 1.0]]);
        let stack = survival.inventory.held(0);
        let action = SurvivalAction::MineTarget {
            slot: 0,
            position,
            state: FIRE,
        };
        assert_eq!(
            survival.execute(
                action,
                0,
                player,
                player,
                &mut world,
                (&mut changed, &mut Vec::new())
            ),
            (Outcome::SurvivalMessage("Fire extinguished"), None)
        );
        assert_eq!(world.block(position), Some(AIR));
        assert_eq!(survival.inventory.held(0), stack);
        assert!(survival.drops().is_empty() && survival.rules.fire.is_empty());
    }

    #[test]
    fn fire_uses_the_supported_face_for_ignition_selection_and_removal() {
        let at = BlockPosition([15, 4, 8]);
        for (attachment, expected) in [
            ([0, -1, 0], [[0.0, 0.0, 0.0], [1.0, 1.0 / 16.0, 1.0]]),
            ([1, 0, 0], [[15.0 / 16.0, 0.0, 0.0], [1.0, 1.0, 1.0]]),
            ([0, 1, 0], [[0.0, 15.0 / 16.0, 0.0], [1.0, 1.0, 1.0]]),
        ] {
            let support = at.checked_offset(attachment).unwrap();
            let mut world = World::new([at.split().0, SectionPosition::new([1, 0, 0]).unwrap()]);
            let mut survival = Survival::new(0);
            survival.inventory.deposit(Stack::new(Item::Igniter, 1));
            let toward_support = attachment.map(|component| component as f32);
            let position: [f32; 3] =
                std::array::from_fn(|axis| at.0[axis] as f32 + 0.5 - 1.75 * toward_support[axis]);
            let player = Player {
                feet: [position[0], position[1] - 1.54, position[2]],
                yaw: toward_support[0].atan2(-toward_support[2]),
                pitch: toward_support[1].asin(),
                ..Game::runtime_lab().player()
            };
            let click = RayHit {
                block: support,
                face: attachment.map(|component| -component),
                selection: [[0.0; 3], [1.0; 3]],
            };
            let mut changed = BTreeSet::new();
            let edit = |survival: &mut Survival, world: &mut World<DenseSection>, state| {
                survival.rules.apply(
                    world,
                    &mut BTreeSet::new(),
                    &[BlockEdit {
                        position: support,
                        state,
                    }],
                )
            };
            edit(&mut survival, &mut world, STONE);
            if attachment[1] != -1 {
                assert_eq!(
                    survival.interact(
                        HeldSlot::Bag(0),
                        click,
                        0,
                        &mut world,
                        &mut changed,
                        &mut Vec::new()
                    ),
                    Err("Fire needs support or adjacent fuel")
                );
                assert_eq!(
                    survival.inventory.held(0),
                    Some(Stack::new(Item::Igniter, 1))
                );
                edit(&mut survival, &mut world, PLANKS);
            }
            assert_eq!(
                survival.interact(
                    HeldSlot::Bag(0),
                    click,
                    0,
                    &mut world,
                    &mut changed,
                    &mut Vec::new()
                ),
                Ok("Fire ignited")
            );
            let hit = player.aim(&world, Some(&survival)).unwrap();
            assert_eq!((hit.block, hit.selection), (at, expected));
            edit(&mut survival, &mut world, AIR);
            assert_eq!(world.block(at), Some(AIR));
            assert!(survival.rules.fire.is_empty());
        }
    }

    #[test]
    fn water_flows_across_zero_and_drains_after_control_removes_source() {
        let source = BlockPosition([-1, 1, 9]);
        let across = BlockPosition([0, 1, 9]);
        let far_edge = BlockPosition([6, 1, 9]);
        let dry = BlockPosition([7, 1, 9]);
        let mut fixture = Game::runtime_lab().snapshot();
        let mut left = vec![AIR; SECTION_BLOCKS];
        for index in SectionIndex::all().filter(|index| index.coordinates()[1] == 0) {
            left[index.offset()] = STONE;
        }
        fixture.sections.insert(source.split().0, left);
        fixture.player.feet = [-0.5, 1.0, 12.5];
        fixture.player.pitch = (-1.7_f32).atan2(3.0);
        let mut game = Game::restore(fixture).unwrap();
        let placed = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::EditTerrain(
                TerrainEdit::Set(BlockEdit {
                    position: source,
                    state: SPRING,
                }),
            ))],
        );
        assert_eq!(placed.outcomes, [Outcome::Control(Ok("Terrain edited"))]);
        assert_eq!(game.world().block(source), Some(SPRING));
        assert_eq!(game.world().block(across), Some(AIR));

        let mut resumed = Game::restore(game.snapshot()).unwrap();
        for _ in 0..46 {
            game.step(Motion::default(), &[]);
            resumed.step(Motion::default(), &[]);
        }
        assert_eq!(game.snapshot(), resumed.snapshot());
        assert_eq!(game.world().block(across), Some(SHALLOW_FLOW_MAX));
        assert_eq!(
            game.world().block(far_edge),
            Some(crate::content::SHALLOW_FLOW_MIN)
        );
        assert_eq!(game.world().block(dry), Some(AIR));

        let mut target = game.snapshot();
        target.player.pitch = (-1.04_f32).atan2(3.0);
        let mut game = Game::restore(target).unwrap();
        assert_ne!(game.aim().map(|hit| hit.block), Some(source));
        assert_eq!(game.water_target(), Some(BlockPosition([-1, 1, 10])));
        assert_eq!(
            game.player()
                .water_source_target(game.world(), game.survival()),
            Some(source)
        );
        let mine = game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::MineTarget {
                slot: 2,
                position: source,
                state: SPRING,
            })],
        );
        assert_eq!(
            mine.outcomes,
            [Outcome::SurvivalMessage("Mining target changed")]
        );
        assert_eq!(game.world().block(source), Some(SPRING));
        let harvest = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::EditTerrain(
                TerrainEdit::Harvest(source),
            ))],
        );
        assert_eq!(
            harvest.outcomes,
            [Outcome::Control(Err("Water requires a container"))]
        );
        let removed = game.step(
            Motion::default(),
            &[Action::Control(ControlAction::EditTerrain(
                TerrainEdit::Set(BlockEdit {
                    position: source,
                    state: AIR,
                }),
            ))],
        );
        assert_eq!(removed.outcomes, [Outcome::Control(Ok("Terrain edited"))]);
        assert_eq!(game.world().block(source), Some(AIR));
        assert_eq!(game.world().block(across), Some(SHALLOW_FLOW_MAX));
        let mut resumed = Game::restore(game.snapshot()).unwrap();
        for _ in 0..60 {
            game.step(Motion::default(), &[]);
            resumed.step(Motion::default(), &[]);
        }
        assert_eq!(game.snapshot(), resumed.snapshot());
        assert_eq!(game.world().block(across), Some(AIR));
        assert_eq!(game.world().block(far_edge), Some(AIR));
    }
}
#[test]
fn stone_age_raw_drinks_roll_once_each_and_boiled_water_uses_the_same_cup() {
    let seed = (0..100)
        .find(|seed| hash(seed ^ 1, 1, 0) % 100 < 12)
        .unwrap();
    let mut survival = Survival::new(seed);
    survival.begin_stone_age();
    survival.inventory.deposit(Stack::new(Item::WaterCup, 2));
    survival
        .inventory
        .deposit(Stack::new(Item::BoiledWaterCup, 1));
    let water_slot = survival
        .inventory
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item == Item::WaterCup))
        .unwrap();
    let boiled_slot = survival
        .inventory
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item == Item::BoiledWaterCup))
        .unwrap();
    assert!(survival.eat(HeldSlot::Bag(water_slot), 1).is_err());
    assert_eq!(survival.raw_drinks, 0);
    for _ in 0..8 {
        survival.nutrition.drain_water();
    }
    survival.eat(HeldSlot::Bag(water_slot), 1).unwrap();
    assert_eq!(survival.raw_drinks, 1);
    assert_eq!(survival.hydration(), 20);
    assert!(
        survival
            .statuses
            .contains_key(&StatusKind::WaterborneIllness)
    );
    survival.nutrition.drain_water();
    survival.eat(HeldSlot::Bag(water_slot), 1).unwrap();
    assert_eq!(survival.raw_drinks, 2);
    survival.nutrition.drain_water();
    survival.eat(HeldSlot::Bag(boiled_slot), 2).unwrap();
    assert_eq!(survival.raw_drinks, 2);
    assert_eq!(survival.hydration(), 20);
    assert_eq!(survival.inventory.count(Item::Cup), 3);
    assert!(
        survival
            .active_statuses(1 + WORLD_DAY_TICKS / 2)
            .next()
            .is_none()
    );
}
