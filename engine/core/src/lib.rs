#![recursion_limit = "256"]

pub mod brickwork;
mod camp;
mod cart;
pub mod cellar;
mod ceramics;
mod charcoal;
mod collision;
pub mod content;
mod crop;
pub mod dairy;
mod environment;
mod farmland;
pub mod farmstead;
pub mod fence;
mod finite_water;
mod fire;
mod fluid;
mod fluid_state;
pub mod food_freshness;
pub mod forestry;
mod game;
pub mod grain_sack;
mod gravity;
pub mod guide;
mod husbandry;
pub mod inspection;
mod inventory_port;
mod kiln;
pub mod kitchen;
pub mod lamp;
pub mod large_kiln;
pub mod lighting;
pub mod livestock_goods;
pub mod meal_box;
mod multiblock;
mod nutrition;
pub mod oven;
mod player;
mod player_status;
pub mod preservation;
mod projectile;
pub mod research;
mod rest;
pub mod shelter;
mod sieve;
mod signals;
mod simulation;
mod smelting;
mod soil;
mod survival;
mod terrain;
mod vitals;
mod voxel;
mod weather;
mod wildlife;
mod workbench;

pub use camp::{
    COOKING_RACK_SURFACE, CampPotDisplay, CampRackDisplay, CampVapor, CampfireView, RACK_STONE_TOP,
    STOVE_POT_OFFSET, WaterPortions, grill_display_items, pot_meal_items, pot_surface_items,
};
pub use cart::WoodenCart;
pub use charcoal::{BRICK_CHARCOAL_PIT_STRUCTURE, CharcoalView};
pub use content::{RELAY, SECTION_MATERIALS, block_name, block_state};
pub use crop::{
    CropKind, SeedLine, crop_stage_for_block, is_cultivated_crop, is_ripe_crop, is_wild_crop,
};
pub use environment::{AirHumidity, precipitation_floor};
pub use finite_water::{
    FiniteFluidProfile, FiniteWater, FiniteWaterSnapshot, LavaBalance, LavaSnapshot,
    MAX_WATER_FEED, MIN_COOLING_LAVA, MIN_COOLING_WATER, MIN_FLOWING_WATER, WATER_CAPACITY,
    WATER_UNITS_PER_DOSE, WaterBalance,
};
pub use fire::{FireActivity, FireShape, can_ignite};
pub use fluid::FluidActivity;
pub use fluid_state::FluidState;
pub use game::{
    Action, ControlAction, Game, GameSnapshot, GameStep, Outcome, PreparedTerrainColumn, SoundCue,
    StreamState, TerrainColumn, TerrainEdit, TerrainPreview, WorldSound,
};
pub use husbandry::{FeedFamily, TroughContents};
pub use inventory_port::{BinFacing, Hopper, OutputBin};
pub use kiln::{KILN_STRUCTURE, KilnView};
pub use multiblock::{HorizontalFacing, MultiblockBlueprint, MultiblockDefinition, MultiblockPort};
pub use nutrition::{FoodGroup, MealPreview};
pub use player::{Motion, Player, RayHit};
pub use player_status::{ActiveStatus, IntroTopic, StatusKind};
pub use projectile::Projectile;
pub use rest::{SLEEP_REAL_TIME, SleepHours, SleepSession};
pub use simulation::{
    BlockEdit, BlockSample, EditError, Simulation, StepResult, TICK_INTERVAL, WORLD_DAY_TICKS,
    World, WorldBounds,
};
pub use smelting::{Furnace, SmelterModule, SmeltingRules};
pub use survival::{
    CarryLoad, FieldAchievement, GroundDrop, HeldUse, HotbarPickup, SeedTrip, StoneAgeProgress,
    StoneAgeTask, Survival, SurvivalAction,
};
pub use survival::{FarmingTask, FarmingTaskInfo, FarmingTaskKind, GRAIN_RESERVE};
pub use terrain::geology::{Landform, SurfaceBiome, TerrainSurface};
pub use vitals::DamageKind;
pub use voxel::{
    AIR, BlockPosition, BlockState, DenseSection, SECTION_BLOCKS, SECTION_EDGE, SectionIndex,
    SectionPosition, SectionStorage,
};
pub use weather::{Season, Weather, WeatherKind};
pub use wildlife::{Animal, AnimalKind, AnimalPose, AnimalSound, LeadAnchor};
pub use workbench::{
    BenchWork, CraftingInventory, CraftingStation, DragPreview, InventorySlot, SEED_BAG_SLOTS,
    SlotAction, stoneworking_grid,
};
