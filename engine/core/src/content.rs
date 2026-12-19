use std::num::NonZeroU64;

use serde::{Deserialize, Serialize};

use crate::{AIR, BlockState, CropKind, SeedLine, crop_stage_for_block};

pub const RELAY: BlockState = 4;
pub const SECTION_MATERIALS: [BlockState; 4] = [1, 2, 3, RELAY];
pub const FOUNDATION: BlockState = 5;
pub const STONE: BlockState = 6;
pub const DIRT: BlockState = 7;
pub const GRASS: BlockState = 8;
pub const LOG: BlockState = 9;
pub const LEAVES: BlockState = 10;
pub const COAL_ORE: BlockState = 11;
pub const IRON_ORE: BlockState = 12;
pub const PLANKS: BlockState = 13;
pub const FURNACE: BlockState = 14;
pub const WILD_GRASS: BlockState = 15;
pub const FARMLAND: BlockState = 16;
pub const CROP: BlockState = 17;
pub const YOUNG_CROP: BlockState = 18;
pub const RIPE_CROP: BlockState = 19;
pub const SAND: BlockState = 20;
pub const MODULE_SMELTER: BlockState = 21;
pub const FROSTED_GLASS: BlockState = 22;
pub const LAMP: BlockState = 23;
pub const STONE_BOUND_CHEST: BlockState = 24;
pub const SPRING: BlockState = 25;
pub const SHALLOW_FLOW_MIN: BlockState = 26;
pub const SHALLOW_FLOW_MAX: BlockState = 29;
pub const SIGNAL_SWITCH: BlockState = 30;
pub const SIGNAL_SWITCH_ON: BlockState = 31;
pub const SIGNAL_WIRE: BlockState = 32;
pub const SIGNAL_WIRE_MAX: BlockState = 47;
pub const ACTUATOR: BlockState = 48;
pub const ACTUATOR_ON: BlockState = 49;
pub const HOPPER: BlockState = 50;
pub const LAVA_SOURCE: BlockState = 51;
pub const LAVA_FLOW_MIN: BlockState = 52;
pub const LAVA_FLOW_MAX: BlockState = 55;
pub const COBBLESTONE: BlockState = 56;
pub const OBSIDIAN: BlockState = 57;
pub const FIRE: BlockState = 58;
pub const COARSE_DIRT: BlockState = 59;
pub const PODZOL: BlockState = 60;
pub const MUD: BlockState = 61;
pub const GRAVEL: BlockState = 62;
pub const FERN: BlockState = 63;
pub const BUSH: BlockState = 64;
pub const WOOD_SLAB: BlockState = 65;
pub const COAL_BLOCK: BlockState = 66;
pub const IRON_BLOCK: BlockState = 67;
pub const COPPER_BLOCK: BlockState = 68;
pub const GOLD_BLOCK: BlockState = 69;
pub const DIAMOND_BLOCK: BlockState = 70;
pub const GLASS: BlockState = 71;
pub const TINTED_GLASS: BlockState = 72;
pub const CLAY: BlockState = 73;
pub const GLASS_PANE: BlockState = 74;
pub const CRAFTING_TABLE: BlockState = 75;
pub const BARREL: BlockState = 76;
pub const SPONGE: BlockState = 77;
pub const WET_SPONGE: BlockState = 78;
pub const SEAGRASS: BlockState = 79;
pub const SEA_PICKLE: BlockState = 80;
pub const SNOW: BlockState = 81;
pub const ICE: BlockState = 82;
pub const SNOW_BLOCK: BlockState = 83;
pub const TORCH: BlockState = 84;
pub const ANDESITE: BlockState = 85;
pub const TUFF: BlockState = 86;
pub const RIVER_GRASS: BlockState = 87;
const WATER_LEVEL_2: BlockState = 88;
const WATER_LEVEL_4: BlockState = 89;
const WATER_LEVEL_6: BlockState = 90;
const FALLING_WATER: BlockState = 91;
pub const BIRCH_LOG: BlockState = 92;
pub const BIRCH_LEAVES: BlockState = 93;
pub const BIRCH_PLANKS: BlockState = 94;
pub const DANDELION: BlockState = 95;
pub const BIRCH_SAPLING: BlockState = 96;
pub const OAK_SAPLING: BlockState = 97;
pub const SPRUCE_SAPLING: BlockState = 98;
pub const POPLAR_SAPLING: BlockState = 99;
pub const APPLE_SAPLING: BlockState = 100;
pub const ACACIA_SAPLING: BlockState = 101;
pub const POPPY: BlockState = 102;
pub const DAISY: BlockState = 103;
pub const CORNFLOWER: BlockState = 104;
pub const IRIS: BlockState = 105;
pub const GENTIAN: BlockState = 106;
pub const SPRUCE_LEAVES: BlockState = 107;
pub const POPLAR_LEAVES: BlockState = 108;
pub const APPLE_LEAVES: BlockState = 109;
pub const ACACIA_LEAVES: BlockState = 110;
pub const WILD_WHEAT: BlockState = 111;
pub const WILD_POTATO: BlockState = 112;
pub const WILD_SOYBEAN: BlockState = 113;
pub const WILD_CABBAGE: BlockState = 114;
pub const POTATO_CROP: BlockState = 115;
pub const YOUNG_POTATO: BlockState = 116;
pub const RIPE_POTATO: BlockState = 117;
pub const SOYBEAN_CROP: BlockState = 118;
pub const YOUNG_SOYBEAN: BlockState = 119;
pub const RIPE_SOYBEAN: BlockState = 120;
pub const CABBAGE_CROP: BlockState = 121;
pub const YOUNG_CABBAGE: BlockState = 122;
pub const RIPE_CABBAGE: BlockState = 123;
pub const WILD_RICE: BlockState = 124;
pub const WILD_BEAN: BlockState = 125;
pub const WILD_CARROT: BlockState = 126;
pub const WILD_TOMATO: BlockState = 127;
pub const WILD_CUCUMBER: BlockState = 128;
pub const WILD_ONION: BlockState = 129;
pub const WILD_STRAWBERRY: BlockState = 130;
pub const WILD_WATERMELON: BlockState = 131;
pub const WILD_PEANUT: BlockState = 132;
pub const WILD_WHITE_MUSHROOM: BlockState = 133;
pub const RICE_CROP: BlockState = 134;
pub const YOUNG_RICE: BlockState = 135;
pub const RIPE_RICE: BlockState = 136;
pub const BEAN_CROP: BlockState = 137;
pub const YOUNG_BEAN: BlockState = 138;
pub const RIPE_BEAN: BlockState = 139;
pub const CARROT_CROP: BlockState = 140;
pub const YOUNG_CARROT: BlockState = 141;
pub const RIPE_CARROT: BlockState = 142;
pub const TOMATO_CROP: BlockState = 143;
pub const YOUNG_TOMATO: BlockState = 144;
pub const RIPE_TOMATO: BlockState = 145;
pub const CUCUMBER_CROP: BlockState = 146;
pub const YOUNG_CUCUMBER: BlockState = 147;
pub const RIPE_CUCUMBER: BlockState = 148;
pub const ONION_CROP: BlockState = 149;
pub const YOUNG_ONION: BlockState = 150;
pub const RIPE_ONION: BlockState = 151;
pub const STRAWBERRY_CROP: BlockState = 152;
pub const YOUNG_STRAWBERRY: BlockState = 153;
pub const RIPE_STRAWBERRY: BlockState = 154;
pub const WATERMELON_CROP: BlockState = 155;
pub const YOUNG_WATERMELON: BlockState = 156;
pub const RIPE_WATERMELON: BlockState = 157;
pub const PEANUT_CROP: BlockState = 158;
pub const YOUNG_PEANUT: BlockState = 159;
pub const RIPE_PEANUT: BlockState = 160;
pub const WHITE_MUSHROOM_CROP: BlockState = 161;
pub const YOUNG_WHITE_MUSHROOM: BlockState = 162;
pub const RIPE_WHITE_MUSHROOM: BlockState = 163;
pub const KELP: BlockState = 164;
pub const STRIPPED_LOG: BlockState = KELP + 1;
pub const STRIPPED_BIRCH_LOG: BlockState = STRIPPED_LOG + 1;
pub const WET_ADOBE: BlockState = STRIPPED_BIRCH_LOG + 1;
pub const WET_JAR_BLOCK: BlockState = WET_ADOBE + 1;
pub const WET_POT_BLOCK: BlockState = WET_JAR_BLOCK + 1;
pub const DRY_JAR_BLOCK: BlockState = WET_POT_BLOCK + 1;
pub const DRY_POT_BLOCK: BlockState = DRY_JAR_BLOCK + 1;
pub const FIRED_ADOBE: BlockState = DRY_POT_BLOCK + 1;
pub const CAMPFIRE: BlockState = FIRED_ADOBE + 1;
pub const CAMPFIRE_LIT: BlockState = CAMPFIRE + 1;
pub const CAMPFIRE_RACK: BlockState = CAMPFIRE_LIT + 1;
pub const CAMPFIRE_RACK_LIT: BlockState = CAMPFIRE_RACK + 1;
pub const CAMPFIRE_POT: BlockState = CAMPFIRE_RACK_LIT + 1;
pub const CAMPFIRE_POT_LIT: BlockState = CAMPFIRE_POT + 1;
pub const CERAMIC_JAR: BlockState = CAMPFIRE_POT_LIT + 1;
pub const CAMPFIRE_POT_ONE: BlockState = CERAMIC_JAR + 1;
pub const CAMPFIRE_POT_ONE_LIT: BlockState = CAMPFIRE_POT_ONE + 1;
pub const CAMPFIRE_POT_TWO: BlockState = CAMPFIRE_POT_ONE_LIT + 1;
pub const CAMPFIRE_POT_TWO_LIT: BlockState = CAMPFIRE_POT_TWO + 1;
pub const STRAW_BED: BlockState = CAMPFIRE_POT_TWO_LIT + 1;
pub const STRAW_BED_LAST: BlockState = STRAW_BED + 7;
pub const CHARCOAL_LOGS: BlockState = STRAW_BED_LAST + 1;
pub const CHARCOAL_LIT: BlockState = CHARCOAL_LOGS + 1;
pub const CHARCOAL_COVER: BlockState = CHARCOAL_LIT + 1;
pub const CHARCOAL_EXPOSED: BlockState = CHARCOAL_COVER + 1;
pub const WET_BRICKS: BlockState = CHARCOAL_EXPOSED + 1;
pub const DRY_BRICKS: BlockState = WET_BRICKS + 1;
pub const FIRED_BRICKS: BlockState = DRY_BRICKS + 1;
pub const REFRACTORY_BRICKS: BlockState = FIRED_BRICKS + 1;
pub const FARM_TABLE: BlockState = REFRACTORY_BRICKS + 1;
pub const CUTTING_BOARD: BlockState = FARM_TABLE + 1;
pub const CUTTING_BOARD_FISH: BlockState = CUTTING_BOARD + 1;
pub const CUTTING_BOARD_MUTTON: BlockState = CUTTING_BOARD_FISH + 1;
pub const WOOD_FENCE: BlockState = CUTTING_BOARD_MUTTON + 1;
pub const GATE_X: BlockState = WOOD_FENCE + 1;
pub const GATE_Z: BlockState = GATE_X + 1;
pub const GATE_X_OPEN: BlockState = GATE_Z + 1;
pub const GATE_Z_OPEN: BlockState = GATE_X_OPEN + 1;
pub const STONE_MORTAR: BlockState = GATE_Z_OPEN + 1;
pub const WAYMARKER_NORTH: BlockState = STONE_MORTAR + 1;
pub const WAYMARKER_EAST: BlockState = WAYMARKER_NORTH + 1;
pub const WAYMARKER_SOUTH: BlockState = WAYMARKER_EAST + 1;
pub const WAYMARKER_WEST: BlockState = WAYMARKER_SOUTH + 1;
pub const FARMLAND_DAMP: BlockState = WAYMARKER_WEST + 1;
pub const FARMLAND_WET: BlockState = FARMLAND_DAMP + 3;
const FARMLAND_MAX: BlockState = FARMLAND_DAMP + 6;
pub const DEGRADED_FARMLAND: BlockState = FARMLAND_MAX + 1;
const DEGRADED_FARMLAND_MAX: BlockState = DEGRADED_FARMLAND + 7;
pub const WOODEN_BOX: BlockState = DEGRADED_FARMLAND_MAX + 1;
pub const PLACED_CUP: BlockState = WOODEN_BOX + 1;
pub const PLACED_WATER_CUP: BlockState = PLACED_CUP + 1;
pub const PLACED_BOILED_WATER_CUP: BlockState = PLACED_CUP + 2;
pub const PLACED_MILK_CUP: BlockState = PLACED_CUP + 3;
pub const DRY_ADOBE: BlockState = PLACED_MILK_CUP + 1;
pub const KILN_CORE: BlockState = DRY_ADOBE + 1;
pub const KILN_CORE_DRY: BlockState = KILN_CORE + 4;
pub const KILN_CORE_FIRED: BlockState = KILN_CORE_DRY + 4;
pub const KILN_CORE_LIT: BlockState = KILN_CORE_FIRED + 4;
pub const KILN_CORE_LIT_LAST: BlockState = KILN_CORE_LIT + 3;
pub const SIEVE_FRAME: BlockState = KILN_CORE_LIT_LAST + 1;
pub const SIEVE: BlockState = SIEVE_FRAME + 1;
pub const COW_CARCASS: BlockState = SIEVE + 1;
pub const SHEEP_CARCASS: BlockState = COW_CARCASS + 1;
pub const PIG_CARCASS: BlockState = COW_CARCASS + 2;
pub const CHICKEN_CARCASS: BlockState = COW_CARCASS + 3;
pub const BUTCHER_RACK: BlockState = CHICKEN_CARCASS + 1;
pub const BUTCHER_RACK_HOOK: BlockState = BUTCHER_RACK + 1;
pub const HANGING_COW: BlockState = BUTCHER_RACK_HOOK + 1;
pub const HANGING_CHICKEN: BlockState = HANGING_COW + 3;
pub const FEED_TROUGH: BlockState = HANGING_CHICKEN + 1;
pub const WATER_TROUGH: BlockState = FEED_TROUGH + 1;
pub const CHICKEN_NEST: BlockState = WATER_TROUGH + 1;
pub const CHICKEN_NEST_WITH_EGG: BlockState = CHICKEN_NEST + 1;
pub const SHELTER_POST: BlockState = CHICKEN_NEST_WITH_EGG + 1;
pub const SHELTER_ROOF: BlockState = SHELTER_POST + 8;
pub const SHELTER_ROOF_LAST: BlockState = SHELTER_ROOF + 15;
pub const GRAIN_CABINET: BlockState = SHELTER_ROOF_LAST + 1;
pub const GRAIN_CABINET_WEST: BlockState = GRAIN_CABINET + 3;
pub const ADVANCED_WORKBENCH: BlockState = GRAIN_CABINET_WEST + 1;
pub const ADVANCED_WORKBENCH_WEST: BlockState = ADVANCED_WORKBENCH + 3;
pub const WOODEN_WATERWHEEL: BlockState = ADVANCED_WORKBENCH_WEST + 1;
pub const WOODEN_WATERWHEEL_Z: BlockState = WOODEN_WATERWHEEL + 1;
pub const WATERWHEEL_PART: BlockState = WOODEN_WATERWHEEL_Z + 1;
pub const WATERWHEEL_PART_Z: BlockState = WATERWHEEL_PART + 1;
pub const SHORT_AXLE: BlockState = WATERWHEEL_PART_Z + 1;
pub const SHORT_AXLE_Z: BlockState = SHORT_AXLE + 1;
pub const WATER_MILL: BlockState = SHORT_AXLE_Z + 1;
pub const WATER_MILL_Z: BlockState = WATER_MILL + 1;
pub const WOODEN_WATER_TANK: BlockState = WATER_MILL_Z + 1;
pub const WOODEN_FLUME: BlockState = WOODEN_WATER_TANK + 1;
pub const WOODEN_FLUME_WEST: BlockState = WOODEN_FLUME + 3;
pub const WOODEN_WATER_PIPE: BlockState = WOODEN_FLUME_WEST + 1;
pub const WOODEN_WATER_PIPE_Z: BlockState = WOODEN_WATER_PIPE + 1;
pub const WOODEN_WATER_PIPE_Y: BlockState = WOODEN_WATER_PIPE + 2;
pub const WOODEN_WATER_VALVE: BlockState = WOODEN_WATER_PIPE_Y + 1;
pub const WOODEN_WATER_VALVE_Z: BlockState = WOODEN_WATER_VALVE + 1;
pub const WOODEN_WATER_VALVE_OPEN: BlockState = WOODEN_WATER_VALVE_Z + 1;
pub const WOODEN_WATER_VALVE_OPEN_Z: BlockState = WOODEN_WATER_VALVE_OPEN + 1;
pub const WOODEN_SPRINKLER: BlockState = WOODEN_WATER_VALVE_OPEN_Z + 1;
pub const WOODEN_SPRINKLER_WEST: BlockState = WOODEN_SPRINKLER + 3;
pub const WOOD_TIMBER_MACHINE: BlockState = WOODEN_SPRINKLER_WEST + 1;
pub const WOOD_TIMBER_MACHINE_WEST: BlockState = WOOD_TIMBER_MACHINE + 3;
pub const WOOD_TIMBER_MACHINE_PART: BlockState = WOOD_TIMBER_MACHINE_WEST + 1;
pub const WOOD_TIMBER_MACHINE_PART_WEST: BlockState = WOOD_TIMBER_MACHINE_PART + 3;
pub const WILD_COTTON: BlockState = WOOD_TIMBER_MACHINE_PART_WEST + 1;
pub const COTTON_CROP: BlockState = WILD_COTTON + 1;
pub const YOUNG_COTTON: BlockState = COTTON_CROP + 1;
pub const RIPE_COTTON: BlockState = COTTON_CROP + 2;
pub const WILD_SUGAR_CANE: BlockState = RIPE_COTTON + 1;
pub const SUGAR_CANE_CROP: BlockState = WILD_SUGAR_CANE + 1;
pub const YOUNG_SUGAR_CANE: BlockState = SUGAR_CANE_CROP + 1;
pub const RIPE_SUGAR_CANE: BlockState = SUGAR_CANE_CROP + 2;
pub const WIDE_WATER_PIPE: BlockState = RIPE_SUGAR_CANE + 1;
pub const WIDE_WATER_PIPE_Z: BlockState = WIDE_WATER_PIPE + 1;
pub const WIDE_WATER_PIPE_Y: BlockState = WIDE_WATER_PIPE + 2;
pub const WOODEN_WATER_JUNCTION: BlockState = WIDE_WATER_PIPE_Y + 1;
pub const WOODEN_WATER_JUNCTION_WEST: BlockState = WOODEN_WATER_JUNCTION + 3;
pub const WOODEN_DAM_GATE: BlockState = WOODEN_WATER_JUNCTION_WEST + 1;
pub const WOODEN_DAM_GATE_WEST: BlockState = WOODEN_DAM_GATE + 3;
pub const BRICK_CHARCOAL_PIT: BlockState = WOODEN_DAM_GATE_WEST + 1;
pub const BRICK_CHARCOAL_PIT_LIT: BlockState = BRICK_CHARCOAL_PIT + 4;
pub const BRICK_CHARCOAL_PIT_COVERED: BlockState = BRICK_CHARCOAL_PIT_LIT + 4;
pub const BRICK_CHARCOAL_PIT_COOLING: BlockState = BRICK_CHARCOAL_PIT_COVERED + 4;
pub const BRICK_CHARCOAL_PIT_SEALED: BlockState = BRICK_CHARCOAL_PIT_COOLING + 4;
pub const BRICK_CHARCOAL_PIT_LAST: BlockState = BRICK_CHARCOAL_PIT_SEALED + 3;
pub const STONE_STOVE: BlockState = BRICK_CHARCOAL_PIT_LAST + 1;
const STOVE_LAST: BlockState = STONE_STOVE + 15;
pub const WATER_THRESHER: BlockState = STOVE_LAST + 1;
pub const WATER_THRESHER_Z: BlockState = WATER_THRESHER + 1;
pub const LARGE_KILN_CORE: BlockState = WATER_THRESHER_Z + 1;
pub const LARGE_KILN_CORE_LIT: BlockState = LARGE_KILN_CORE + 4;
pub const LARGE_KILN_CORE_LAST: BlockState = LARGE_KILN_CORE_LIT + 3;
pub const FIELD_HEATER: BlockState = LARGE_KILN_CORE_LAST + 1;
pub const FIELD_HEATER_LIT: BlockState = FIELD_HEATER + 4;
pub const FIELD_HEATER_LAST: BlockState = FIELD_HEATER_LIT + 3;
pub const KITCHEN_TABLE: BlockState = FIELD_HEATER_LAST + 1;
pub(crate) const KITCHEN_DRAWER: BlockState = KITCHEN_TABLE + 4;
pub const KITCHEN_DRAWER_OPEN: BlockState = KITCHEN_DRAWER + 4;
pub const COMPOST_BIN: BlockState = KITCHEN_DRAWER_OPEN + 4;
pub const WATER_MIXER: BlockState = COMPOST_BIN + 1;
pub const WATER_MIXER_WEST: BlockState = WATER_MIXER + 3;
pub const FERTILIZER_VAT: BlockState = WATER_MIXER_WEST + 1;
pub const FERTILIZER_VAT_LAST: BlockState = FERTILIZER_VAT + 7;
pub const DRYING_RACK: BlockState = FERTILIZER_VAT_LAST + 1;
pub const CELLAR_SHELF: BlockState = DRYING_RACK + 1;
pub const CELLAR_SHELF_WEST: BlockState = CELLAR_SHELF + 3;
pub const BRICK_MOLD: BlockState = CELLAR_SHELF_WEST + 1;
pub const BRICK_MOLD_WET: BlockState = BRICK_MOLD + 1;
pub const BRICK_MOLD_DRY: BlockState = BRICK_MOLD_WET + 4;
pub const BRICK_MOLD_LAST: BlockState = BRICK_MOLD_DRY + 3;
pub const BRICK_DRYER_CORE: BlockState = BRICK_MOLD_LAST + 1;
pub const BRICK_DRYER_CORE_LIT: BlockState = BRICK_DRYER_CORE + 4;
pub const BRICK_DRYER_CORE_LIT_LAST: BlockState = BRICK_DRYER_CORE_LIT + 3;
pub const BRICK_DRYER_CORE_WET: BlockState = BRICK_DRYER_CORE_LIT_LAST + 1;
pub const BRICK_DRYER_CORE_DRY: BlockState = BRICK_DRYER_CORE_WET + 4;
pub const BRICK_DRYER_CORE_LAST: BlockState = BRICK_DRYER_CORE_DRY + 3;
pub const BREEDING_TABLE: BlockState = BRICK_DRYER_CORE_LAST + 1;
pub const BREEDING_TABLE_WEST: BlockState = BREEDING_TABLE + 3;
pub const BREEDING_TABLE_RECORDING: BlockState = BREEDING_TABLE + 4;
pub const BREEDING_TABLE_RECORDING_WEST: BlockState = BREEDING_TABLE_RECORDING + 3;
pub const BREEDING_TABLE_PART: BlockState = BREEDING_TABLE_RECORDING + 4;
pub const BREEDING_TABLE_PART_WEST: BlockState = BREEDING_TABLE_PART + 3;
pub const WOODEN_LOOM: BlockState = BREEDING_TABLE_PART_WEST + 1;
pub const WOODEN_LOOM_WEST: BlockState = WOODEN_LOOM + 3;
pub const WOODEN_PRESS: BlockState = WOODEN_LOOM_WEST + 1;
pub const WOODEN_PRESS_WEST: BlockState = WOODEN_PRESS + 3;
pub const WOODEN_PRESS_FILTERED: BlockState = WOODEN_PRESS_WEST + 1;
pub const WOODEN_PRESS_FILTERED_WEST: BlockState = WOODEN_PRESS_FILTERED + 3;
pub const WET_GRAIN_JAR: BlockState = WOODEN_PRESS_FILTERED_WEST + 1;
pub const DRY_GRAIN_JAR: BlockState = WET_GRAIN_JAR + 1;
pub const LARGE_GRAIN_JAR: BlockState = DRY_GRAIN_JAR + 1;
pub const LARGE_GRAIN_JAR_OPEN: BlockState = LARGE_GRAIN_JAR + 1;
pub const WORKSHOP_SHELTER_POST: BlockState = LARGE_GRAIN_JAR_OPEN + 1;
pub const WORKSHOP_SHELTER_ROOF: BlockState = WORKSHOP_SHELTER_POST + 12;
pub const WORKSHOP_SHELTER_LAST: BlockState = WORKSHOP_SHELTER_ROOF + 35;
pub const CLAY_OIL_LAMP: BlockState = WORKSHOP_SHELTER_LAST + 1;
pub const CLAY_OIL_LAMP_HANGING: BlockState = CLAY_OIL_LAMP + 4;
pub const CLAY_OIL_LAMP_LIT: BlockState = CLAY_OIL_LAMP + 8;
pub const CLAY_OIL_LAMP_LAST: BlockState = CLAY_OIL_LAMP + 15;
pub const WOODEN_BELLOWS: BlockState = CLAY_OIL_LAMP_LAST + 1;
pub const WOODEN_BELLOWS_WEST: BlockState = WOODEN_BELLOWS + 3;
pub const PAVING_BRICKS: BlockState = WOODEN_BELLOWS_WEST + 1;
pub const LIMESTONE: BlockState = PAVING_BRICKS + 1;
pub const NATIVE_COPPER_ORE: BlockState = LIMESTONE + 1;
pub const MORTARED_BRICKS: BlockState = NATIVE_COPPER_ORE + 1;
pub const BRICK_OVEN: BlockState = MORTARED_BRICKS + 1;
pub const BRICK_OVEN_LIT: BlockState = BRICK_OVEN + 4;
pub const BRICK_OVEN_LAST: BlockState = BRICK_OVEN_LIT + 3;
pub const SEED_WINNOWER: BlockState = BRICK_OVEN_LAST + 1;
pub const SEED_WINNOWER_Z: BlockState = SEED_WINNOWER + 1;
pub const MANURE_TRAY: BlockState = 569;
const _: () = assert!(MANURE_TRAY == SEED_WINNOWER_Z + 1);
pub const TANNING_VAT: BlockState = MANURE_TRAY + 1;
pub const SPRUCE_LOG: BlockState = 571;
const _: () = assert!(SPRUCE_LOG == TANNING_VAT + 1);
pub const POPLAR_LOG: BlockState = SPRUCE_LOG + 1;
pub const ACACIA_LOG: BlockState = POPLAR_LOG + 1;
pub const STRIPPED_SPRUCE_LOG: BlockState = ACACIA_LOG + 1;
pub const STRIPPED_POPLAR_LOG: BlockState = STRIPPED_SPRUCE_LOG + 1;
pub const STRIPPED_ACACIA_LOG: BlockState = STRIPPED_POPLAR_LOG + 1;
pub const SPRUCE_LUMBER: BlockState = STRIPPED_ACACIA_LOG + 1;
pub const POPLAR_LUMBER: BlockState = SPRUCE_LUMBER + 1;
pub const ACACIA_LUMBER: BlockState = POPLAR_LUMBER + 1;
pub const POPLAR_ORANGE_LEAVES: BlockState = ACACIA_LUMBER + 1;
pub const POPLAR_RED_LEAVES: BlockState = POPLAR_ORANGE_LEAVES + 1;

pub const ROOT_WATER_OUTLET: BlockState = POPLAR_RED_LEAVES + 1;
pub const ROOT_WATER_OUTLET_Z: BlockState = ROOT_WATER_OUTLET + 1;

pub const APPLE_FRUIT_SITE: BlockState = ROOT_WATER_OUTLET_Z + 1;
pub const ROUGH_MASONRY: BlockState = APPLE_FRUIT_SITE + 1;
pub const IRRIGATION_BRICK: BlockState = ROUGH_MASONRY + 1;
pub const IRRIGATION_BRICK_WEST: BlockState = IRRIGATION_BRICK + 3;

pub const LAST_BLOCK: BlockState = NAMES.len() as BlockState - 1;
// Keep the original states as the north-facing variants for existing worlds.
const FEED_TROUGH_EAST: BlockState = IRRIGATION_BRICK_WEST + 1;
const WATER_TROUGH_EAST: BlockState = FEED_TROUGH_EAST + 3;
const MANURE_TRAY_EAST: BlockState = WATER_TROUGH_EAST + 3;
const MANURE_TRAY_WEST: BlockState = MANURE_TRAY_EAST + 2;

const BUTCHER_RACK_EAST: BlockState = MANURE_TRAY_WEST + 1;
const BUTCHER_RACK_LAST: BlockState =
    BUTCHER_RACK_EAST + (HANGING_CHICKEN - BUTCHER_RACK + 1) * 3 - 1;
pub const CORNER_SHELTER_POST: BlockState = BUTCHER_RACK_LAST + 1;
pub const CORNER_SHELTER_ROOF: BlockState = CORNER_SHELTER_POST + 8;
pub const CORNER_SHELTER_LAST: BlockState = CORNER_SHELTER_ROOF + 15;
pub const SALTY_SAND: BlockState = CORNER_SHELTER_LAST + 1;
pub const CHEF_FIXTURE_FIRST: BlockState = SALTY_SAND + 1;
pub(crate) const CHEF_HERB_FIRST: BlockState =
    CHEF_FIXTURE_FIRST + crate::kitchen::Fixture::ALL.len() as BlockState * 4;
pub(crate) const CHEF_HERB_LAST: BlockState =
    CHEF_HERB_FIRST + crate::CropKind::CHEF_HERBS.len() as BlockState * 4 - 1;
pub const CHEF_WARE_FIRST: BlockState = CHEF_HERB_LAST + 1;
pub const CHEF_WARE_LAST: BlockState = CHEF_WARE_FIRST + 5;
pub const WET_CUP_MOLD: BlockState = CHEF_WARE_LAST + 1;
pub const DRY_CUP_MOLD: BlockState = WET_CUP_MOLD + 1;
pub const WET_BOTTLE_MOLD: BlockState = WET_CUP_MOLD + 2;
pub const DRY_BOTTLE_MOLD: BlockState = WET_CUP_MOLD + 3;
pub const PLACED_GLASS: BlockState = DRY_BOTTLE_MOLD + 1;
pub const PLACED_GLASS_LAST: BlockState = PLACED_GLASS + 4;
pub(crate) const BRICK_PILE_FIRST: BlockState = PLACED_GLASS_LAST + 1;
pub(crate) const BRICK_PILE_LAST: BlockState = BRICK_PILE_FIRST + 23;
// Each wheel orientation can share a cell with a source or any of the eight
// flow levels. These codes only compose the terrain and fluid for cell I/O.
pub(crate) const WET_RIM_FIRST: BlockState = BRICK_PILE_LAST + 1;
pub(crate) const WET_RIM_STRIDE: BlockState = FluidKind::FULL + 1;
pub(crate) const WET_RIM_LAST: BlockState = WET_RIM_FIRST + 2 * WET_RIM_STRIDE - 1;
pub const SHORT_AXLE_Y: BlockState = WET_RIM_LAST + 1;
pub const WOODEN_ELBOW: BlockState = SHORT_AXLE_Y + 1;
pub const WOODEN_SPLITTER: BlockState = WOODEN_ELBOW + 24;
pub const WOODEN_CLUTCH: BlockState = WOODEN_SPLITTER + 3;
pub const CLUTCH_OPEN: BlockState = WOODEN_CLUTCH + 3;
pub const DRIVE_LAST: BlockState = CLUTCH_OPEN + 2;
pub const DAM_OUTLET: BlockState = DRIVE_LAST + 1;
pub const DAM_OUTLET_WEST: BlockState = DAM_OUTLET + 3;
pub const WOODEN_WATER_MERGER: BlockState = DAM_OUTLET_WEST + 1;
pub const WOODEN_WATER_MERGER_WEST: BlockState = WOODEN_WATER_MERGER + 3;
const _: () = assert!(LAST_BLOCK == WOODEN_WATER_MERGER_WEST);

pub const fn is_wheel_rim(state: BlockState) -> bool {
    matches!(
        state,
        WATERWHEEL_PART | WATERWHEEL_PART_Z | WET_RIM_FIRST..=WET_RIM_LAST
    )
}

pub const fn is_chef_ware(state: BlockState) -> bool {
    state >= CHEF_WARE_FIRST && state <= CHEF_WARE_LAST
}

pub const fn wooden_press_filter(state: BlockState) -> Option<bool> {
    match state {
        WOODEN_PRESS..=WOODEN_PRESS_WEST => Some(false),
        WOODEN_PRESS_FILTERED..=WOODEN_PRESS_FILTERED_WEST => Some(true),
        _ => None,
    }
}

pub const fn is_stone_stove(state: BlockState) -> bool {
    matches!(state, STONE_STOVE..=STOVE_LAST)
}

pub const fn stove_facing(state: BlockState) -> Option<crate::HorizontalFacing> {
    if is_stone_stove(state) {
        Some(crate::HorizontalFacing::ALL[((state - STONE_STOVE) / 4) as usize])
    } else {
        None
    }
}

pub const fn stove_has_pot(state: BlockState) -> bool {
    is_stone_stove(state) && (state - STONE_STOVE) % 4 >= 2
}

pub(crate) const fn stove_state(
    facing: crate::HorizontalFacing,
    lit: bool,
    pot: bool,
) -> BlockState {
    STONE_STOVE + facing as BlockState * 4 + pot as BlockState * 2 + lit as BlockState
}

pub const fn is_water_thresher(state: BlockState) -> bool {
    matches!(state, WATER_THRESHER | WATER_THRESHER_Z)
}

pub const fn is_seed_winnower(state: BlockState) -> bool {
    matches!(state, SEED_WINNOWER | SEED_WINNOWER_Z)
}

pub const fn is_water_mill(state: BlockState) -> bool {
    matches!(state, WATER_MILL | WATER_MILL_Z)
}

pub const fn is_advanced_workbench(state: BlockState) -> bool {
    matches!(state, ADVANCED_WORKBENCH..=ADVANCED_WORKBENCH_WEST)
}

pub const fn oriented_farm_model(state: BlockState) -> Option<BlockState> {
    if is_grain_cabinet(state) {
        Some(GRAIN_CABINET)
    } else if crate::cellar::is_shelf(state) {
        Some(CELLAR_SHELF)
    } else if is_advanced_workbench(state) {
        Some(ADVANCED_WORKBENCH)
    } else if matches!(state, SHORT_AXLE | SHORT_AXLE_Z) {
        Some(SHORT_AXLE)
    } else if is_water_mill(state) {
        Some(WATER_MILL)
    } else if is_seed_winnower(state) {
        Some(SEED_WINNOWER)
    } else if is_water_thresher(state) {
        Some(WATER_THRESHER)
    } else {
        match state {
            WOODEN_WATER_TANK => Some(WOODEN_WATER_TANK),
            WOODEN_FLUME..=WOODEN_FLUME_WEST => Some(WOODEN_FLUME),
            WOODEN_WATER_PIPE..=WOODEN_WATER_PIPE_Y => Some(WOODEN_WATER_PIPE),
            WOODEN_WATER_VALVE..=WOODEN_WATER_VALVE_OPEN_Z => Some(WOODEN_WATER_VALVE),
            WOODEN_SPRINKLER..=WOODEN_SPRINKLER_WEST => Some(WOODEN_SPRINKLER),
            ROOT_WATER_OUTLET | ROOT_WATER_OUTLET_Z => Some(ROOT_WATER_OUTLET),
            IRRIGATION_BRICK..=IRRIGATION_BRICK_WEST => Some(IRRIGATION_BRICK),
            WOOD_TIMBER_MACHINE..=WOOD_TIMBER_MACHINE_WEST => Some(WOOD_TIMBER_MACHINE),
            WIDE_WATER_PIPE..=WIDE_WATER_PIPE_Y => Some(WIDE_WATER_PIPE),
            WOODEN_WATER_JUNCTION..=WOODEN_WATER_JUNCTION_WEST => Some(WOODEN_WATER_JUNCTION),
            WOODEN_DAM_GATE..=WOODEN_DAM_GATE_WEST => Some(WOODEN_DAM_GATE),
            DAM_OUTLET..=DAM_OUTLET_WEST => Some(DAM_OUTLET),
            WOODEN_WATER_MERGER..=WOODEN_WATER_MERGER_WEST => Some(WOODEN_WATER_MERGER),
            FIELD_HEATER..FIELD_HEATER_LIT => Some(FIELD_HEATER),
            FIELD_HEATER_LIT..=FIELD_HEATER_LAST => Some(FIELD_HEATER_LIT),
            COMPOST_BIN => Some(COMPOST_BIN),
            WATER_MIXER..=WATER_MIXER_WEST => Some(WATER_MIXER),
            FERTILIZER_VAT => Some(FERTILIZER_VAT),
            WOODEN_LOOM..=WOODEN_LOOM_WEST => Some(WOODEN_LOOM),
            WOODEN_PRESS..=WOODEN_PRESS_WEST => Some(WOODEN_PRESS),
            WOODEN_PRESS_FILTERED..=WOODEN_PRESS_FILTERED_WEST => Some(WOODEN_PRESS_FILTERED),
            _ => None,
        }
    }
}

pub const fn is_grain_cabinet(state: BlockState) -> bool {
    matches!(state, GRAIN_CABINET..=GRAIN_CABINET_WEST)
}

pub const fn is_chicken_nest(state: BlockState) -> bool {
    matches!(state, CHICKEN_NEST | CHICKEN_NEST_WITH_EGG)
}

pub const fn livestock_fixture(state: BlockState) -> Option<(BlockState, crate::HorizontalFacing)> {
    use crate::HorizontalFacing;
    let (base, east) = match state {
        FEED_TROUGH | FEED_TROUGH_EAST..WATER_TROUGH_EAST => (FEED_TROUGH, FEED_TROUGH_EAST),
        WATER_TROUGH | WATER_TROUGH_EAST..MANURE_TRAY_EAST => (WATER_TROUGH, WATER_TROUGH_EAST),
        MANURE_TRAY | MANURE_TRAY_EAST..=MANURE_TRAY_WEST => (MANURE_TRAY, MANURE_TRAY_EAST),
        _ => return None,
    };
    let facing = if state == base {
        HorizontalFacing::North
    } else {
        HorizontalFacing::ALL[(state - east + 1) as usize]
    };
    Some((base, facing))
}

pub(crate) const fn face_livestock_fixture(
    state: BlockState,
    facing: crate::HorizontalFacing,
) -> BlockState {
    let east = match state {
        FEED_TROUGH => FEED_TROUGH_EAST,
        WATER_TROUGH => WATER_TROUGH_EAST,
        MANURE_TRAY => MANURE_TRAY_EAST,
        _ => return state,
    };
    if matches!(facing, crate::HorizontalFacing::North) {
        state
    } else {
        east + (facing as BlockState - 1)
    }
}

pub const fn is_trough(state: BlockState) -> bool {
    trough_item(state).is_some()
}

pub const fn is_water_trough(state: BlockState) -> bool {
    matches!(livestock_fixture(state), Some((WATER_TROUGH, _)))
}

pub const fn is_manure_tray(state: BlockState) -> bool {
    matches!(livestock_fixture(state), Some((MANURE_TRAY, _)))
}

pub const fn trough_item(state: BlockState) -> Option<Item> {
    match livestock_fixture(state) {
        Some((FEED_TROUGH, _)) => Some(Item::FeedTrough),
        Some((WATER_TROUGH, _)) => Some(Item::WaterTrough),
        _ => None,
    }
}

pub const fn butcher_rack_part(state: BlockState) -> Option<(BlockState, crate::HorizontalFacing)> {
    use crate::HorizontalFacing;
    match state {
        BUTCHER_RACK..=HANGING_CHICKEN => Some((state, HorizontalFacing::North)),
        BUTCHER_RACK_EAST..=BUTCHER_RACK_LAST => {
            let variant = state - BUTCHER_RACK_EAST;
            Some((
                BUTCHER_RACK + variant / 3,
                HorizontalFacing::ALL[(variant % 3 + 1) as usize],
            ))
        }
        _ => None,
    }
}

pub(crate) const fn face_butcher_rack(
    part: BlockState,
    facing: crate::HorizontalFacing,
) -> BlockState {
    if matches!(facing, crate::HorizontalFacing::North) {
        part
    } else {
        BUTCHER_RACK_EAST + (part - BUTCHER_RACK) * 3 + facing as BlockState - 1
    }
}

pub const fn is_butcher_rack(state: BlockState) -> bool {
    butcher_rack_part(state).is_some()
}

pub const fn hanging_carcass(state: BlockState) -> Option<BlockState> {
    match butcher_rack_part(state) {
        Some((part @ HANGING_COW..=HANGING_CHICKEN, _)) => Some(COW_CARCASS + (part - HANGING_COW)),
        _ => None,
    }
}

pub const fn carcass_item(state: BlockState) -> Option<Item> {
    match state {
        COW_CARCASS => Some(Item::CowCarcass),
        SHEEP_CARCASS => Some(Item::SheepCarcass),
        PIG_CARCASS => Some(Item::PigCarcass),
        CHICKEN_CARCASS => Some(Item::ChickenCarcass),
        _ => None,
    }
}

pub const fn carcass_bounds(state: BlockState) -> [[f32; 3]; 2] {
    if state == CHICKEN_CARCASS {
        [[0.0625, 0.0, 0.0], [0.9375, 0.4375, 1.0]]
    } else {
        [[0.0, 0.0, 0.0], [1.0, 0.6875, 1.0]]
    }
}

pub fn kiln_core(state: BlockState) -> Option<(BlockState, usize)> {
    let index = state.checked_sub(KILN_CORE)?;
    (index < 16).then_some((state - index % 4, (index % 4) as usize))
}

pub fn large_kiln_core(state: BlockState) -> Option<(BlockState, crate::HorizontalFacing)> {
    let index = state.checked_sub(LARGE_KILN_CORE)?;
    (state <= LARGE_KILN_CORE_LAST).then(|| {
        (
            state - index % 4,
            crate::HorizontalFacing::ALL[(index % 4) as usize],
        )
    })
}

pub const fn is_brick_mold(state: BlockState) -> bool {
    matches!(state, BRICK_MOLD..=BRICK_MOLD_LAST)
}

pub fn brick_dryer_core(state: BlockState) -> Option<(BlockState, crate::HorizontalFacing)> {
    let index = state.checked_sub(BRICK_DRYER_CORE)?;
    (state <= BRICK_DRYER_CORE_LAST).then(|| {
        (
            state - index % 4,
            crate::HorizontalFacing::ALL[(index % 4) as usize],
        )
    })
}

pub const fn waymarker_direction(state: BlockState) -> Option<&'static str> {
    match state {
        WAYMARKER_NORTH => Some("North"),
        WAYMARKER_EAST => Some("East"),
        WAYMARKER_SOUTH => Some("South"),
        WAYMARKER_WEST => Some("West"),
        _ => None,
    }
}

const WATER_FLOW_STATES: [BlockState; 8] = [
    SHALLOW_FLOW_MIN,
    WATER_LEVEL_2,
    SHALLOW_FLOW_MIN + 1,
    WATER_LEVEL_4,
    SHALLOW_FLOW_MIN + 2,
    WATER_LEVEL_6,
    SHALLOW_FLOW_MAX,
    FALLING_WATER,
];

const NAMES: &[&str] = &[
    "sandbox:air",
    "sandbox:slate",
    "sandbox:chalk",
    "sandbox:copper",
    "sandbox:relay",
    "sandbox:foundation",
    "sandbox:stone",
    "sandbox:dirt",
    "sandbox:grass",
    "sandbox:log",
    "sandbox:leaves",
    "sandbox:coal_ore",
    "sandbox:iron_ore",
    "sandbox:planks",
    "sandbox:furnace",
    "sandbox:wild_grass",
    "sandbox:farmland",
    "sandbox:crop",
    "sandbox:young_crop",
    "sandbox:ripe_crop",
    "sandbox:sand",
    "sandbox:module_smelter",
    "sandbox:frosted_glass",
    "sandbox:lamp",
    "sandbox:stone_bound_chest",
    "sandbox:spring",
    "sandbox:shallow_flow_1",
    "sandbox:shallow_flow_2",
    "sandbox:shallow_flow_3",
    "sandbox:shallow_flow_4",
    "sandbox:signal_switch",
    "sandbox:signal_switch_on",
    "sandbox:signal_wire",
    "sandbox:signal_wire_1",
    "sandbox:signal_wire_2",
    "sandbox:signal_wire_3",
    "sandbox:signal_wire_4",
    "sandbox:signal_wire_5",
    "sandbox:signal_wire_6",
    "sandbox:signal_wire_7",
    "sandbox:signal_wire_8",
    "sandbox:signal_wire_9",
    "sandbox:signal_wire_10",
    "sandbox:signal_wire_11",
    "sandbox:signal_wire_12",
    "sandbox:signal_wire_13",
    "sandbox:signal_wire_14",
    "sandbox:signal_wire_15",
    "sandbox:actuator",
    "sandbox:actuator_on",
    "sandbox:hopper",
    "sandbox:lava_source",
    "sandbox:lava_flow_1",
    "sandbox:lava_flow_2",
    "sandbox:lava_flow_3",
    "sandbox:lava_flow_4",
    "sandbox:cobblestone",
    "sandbox:obsidian",
    "sandbox:fire",
    "sandbox:coarse_dirt",
    "sandbox:podzol",
    "sandbox:mud",
    "sandbox:gravel",
    "sandbox:fern",
    "sandbox:bush",
    "sandbox:wood_slab",
    "sandbox:coal_block",
    "sandbox:iron_block",
    "sandbox:copper_block",
    "sandbox:gold_block",
    "sandbox:diamond_block",
    "sandbox:glass",
    "sandbox:tinted_glass",
    "sandbox:clay",
    "sandbox:glass_pane",
    "sandbox:crafting_table",
    "sandbox:barrel",
    "sandbox:sponge",
    "sandbox:wet_sponge",
    "sandbox:seagrass",
    "sandbox:sea_pickle",
    "sandbox:snow",
    "sandbox:ice",
    "sandbox:snow_block",
    "sandbox:torch",
    "sandbox:andesite",
    "sandbox:tuff",
    "sandbox:river_grass",
    "sandbox:water_level_2",
    "sandbox:water_level_4",
    "sandbox:water_level_6",
    "sandbox:falling_water",
    "sandbox:birch_log",
    "sandbox:birch_leaves",
    "sandbox:birch_planks",
    "sandbox:dandelion",
    "sandbox:birch_sapling",
    "sandbox:oak_sapling",
    "sandbox:spruce_sapling",
    "sandbox:poplar_sapling",
    "sandbox:apple_sapling",
    "sandbox:acacia_sapling",
    "sandbox:poppy",
    "sandbox:daisy",
    "sandbox:cornflower",
    "sandbox:iris",
    "sandbox:gentian",
    "sandbox:spruce_leaves",
    "sandbox:poplar_leaves",
    "sandbox:apple_leaves",
    "sandbox:acacia_leaves",
    "sandbox:wild_wheat",
    "sandbox:wild_potato",
    "sandbox:wild_soybean",
    "sandbox:wild_cabbage",
    "sandbox:potato_crop",
    "sandbox:young_potato",
    "sandbox:ripe_potato",
    "sandbox:soybean_crop",
    "sandbox:young_soybean",
    "sandbox:ripe_soybean",
    "sandbox:cabbage_crop",
    "sandbox:young_cabbage",
    "sandbox:ripe_cabbage",
    "sandbox:wild_rice",
    "sandbox:wild_bean",
    "sandbox:wild_carrot",
    "sandbox:wild_tomato",
    "sandbox:wild_cucumber",
    "sandbox:wild_onion",
    "sandbox:wild_strawberry",
    "sandbox:wild_watermelon",
    "sandbox:wild_peanut",
    "sandbox:wild_white_mushroom",
    "sandbox:rice_crop",
    "sandbox:young_rice",
    "sandbox:ripe_rice",
    "sandbox:bean_crop",
    "sandbox:young_bean",
    "sandbox:ripe_bean",
    "sandbox:carrot_crop",
    "sandbox:young_carrot",
    "sandbox:ripe_carrot",
    "sandbox:tomato_crop",
    "sandbox:young_tomato",
    "sandbox:ripe_tomato",
    "sandbox:cucumber_crop",
    "sandbox:young_cucumber",
    "sandbox:ripe_cucumber",
    "sandbox:onion_crop",
    "sandbox:young_onion",
    "sandbox:ripe_onion",
    "sandbox:strawberry_crop",
    "sandbox:young_strawberry",
    "sandbox:ripe_strawberry",
    "sandbox:watermelon_crop",
    "sandbox:young_watermelon",
    "sandbox:ripe_watermelon",
    "sandbox:peanut_crop",
    "sandbox:young_peanut",
    "sandbox:ripe_peanut",
    "sandbox:white_mushroom_crop",
    "sandbox:young_white_mushroom",
    "sandbox:ripe_white_mushroom",
    "sandbox:kelp",
    "sandbox:stripped_oak",
    "sandbox:stripped_birch",
    "sandbox:wet_adobe",
    "sandbox:wet_jar",
    "sandbox:wet_pot",
    "sandbox:dry_jar",
    "sandbox:dry_pot",
    "sandbox:fired_adobe",
    "sandbox:wood_pile",
    "sandbox:campfire",
    "sandbox:wood_pile_rack",
    "sandbox:campfire_rack",
    "sandbox:wood_pile_pot",
    "sandbox:campfire_pot",
    "sandbox:ceramic_jar",
    "sandbox:wood_pile_pot_one",
    "sandbox:campfire_pot_one",
    "sandbox:wood_pile_pot_two",
    "sandbox:campfire_pot_two",
    "sandbox:straw_bed_foot_north",
    "sandbox:straw_bed_head_north",
    "sandbox:straw_bed_foot_east",
    "sandbox:straw_bed_head_east",
    "sandbox:straw_bed_foot_south",
    "sandbox:straw_bed_head_south",
    "sandbox:straw_bed_foot_west",
    "sandbox:straw_bed_head_west",
    "sandbox:charcoal_logs",
    "sandbox:charcoal_lit",
    "sandbox:charcoal_cover",
    "sandbox:charcoal_exposed",
    "sandbox:wet_brick",
    "sandbox:dry_brick",
    "sandbox:fired_brick",
    "sandbox:refractory_brick",
    "sandbox:farm_table",
    "sandbox:cutting_board",
    "sandbox:cutting_board_fish",
    "sandbox:cutting_board_mutton",
    "sandbox:wood_fence",
    "sandbox:wood_gate_x",
    "sandbox:wood_gate_z",
    "sandbox:wood_gate_x_open",
    "sandbox:wood_gate_z_open",
    "sandbox:stone_mortar",
    "sandbox:stone_waymarker_north",
    "sandbox:stone_waymarker_east",
    "sandbox:stone_waymarker_south",
    "sandbox:stone_waymarker_west",
    "sandbox:farmland_1",
    "sandbox:farmland_2",
    "sandbox:farmland_3",
    "sandbox:farmland_4",
    "sandbox:farmland_5",
    "sandbox:farmland_6",
    "sandbox:farmland_7",
    "sandbox:degraded_farmland",
    "sandbox:degraded_farmland_1",
    "sandbox:degraded_farmland_2",
    "sandbox:degraded_farmland_3",
    "sandbox:degraded_farmland_4",
    "sandbox:degraded_farmland_5",
    "sandbox:degraded_farmland_6",
    "sandbox:degraded_farmland_7",
    "sandbox:wooden_box",
    "sandbox:wooden_cup",
    "sandbox:raw_water_cup",
    "sandbox:boiled_water_cup",
    "sandbox:milk_cup",
    "sandbox:dry_adobe",
    "sandbox:kiln_core",
    "sandbox:kiln_core_east",
    "sandbox:kiln_core_south",
    "sandbox:kiln_core_west",
    "sandbox:kiln_core_dry",
    "sandbox:kiln_core_dry_east",
    "sandbox:kiln_core_dry_south",
    "sandbox:kiln_core_dry_west",
    "sandbox:kiln_core_fired",
    "sandbox:kiln_core_fired_east",
    "sandbox:kiln_core_fired_south",
    "sandbox:kiln_core_fired_west",
    "sandbox:kiln_core_lit",
    "sandbox:kiln_core_lit_east",
    "sandbox:kiln_core_lit_south",
    "sandbox:kiln_core_lit_west",
    "sandbox:sieve_frame",
    "sandbox:sieve",
    "sandbox:cow_carcass",
    "sandbox:sheep_carcass",
    "sandbox:pig_carcass",
    "sandbox:chicken_carcass",
    "sandbox:butcher_rack",
    "sandbox:butcher_rack_hook",
    "sandbox:hanging_cow",
    "sandbox:hanging_sheep",
    "sandbox:hanging_pig",
    "sandbox:hanging_chicken",
    "sandbox:feed_trough",
    "sandbox:water_trough",
    "sandbox:chicken_nest",
    "sandbox:chicken_nest_with_egg",
    "sandbox:shelter_post",
    "sandbox:shelter_post_1",
    "sandbox:shelter_post_2",
    "sandbox:shelter_post_3",
    "sandbox:shelter_post_4",
    "sandbox:shelter_post_5",
    "sandbox:shelter_post_6",
    "sandbox:shelter_post_7",
    "sandbox:shelter_roof",
    "sandbox:shelter_roof_1",
    "sandbox:shelter_roof_2",
    "sandbox:shelter_roof_3",
    "sandbox:shelter_roof_4",
    "sandbox:shelter_roof_5",
    "sandbox:shelter_roof_6",
    "sandbox:shelter_roof_7",
    "sandbox:shelter_roof_8",
    "sandbox:shelter_roof_9",
    "sandbox:shelter_roof_10",
    "sandbox:shelter_roof_11",
    "sandbox:shelter_roof_12",
    "sandbox:shelter_roof_13",
    "sandbox:shelter_roof_14",
    "sandbox:shelter_roof_15",
    "sandbox:grain_cabinet",
    "sandbox:grain_cabinet_east",
    "sandbox:grain_cabinet_south",
    "sandbox:grain_cabinet_west",
    "sandbox:advanced_workbench",
    "sandbox:advanced_workbench_east",
    "sandbox:advanced_workbench_south",
    "sandbox:advanced_workbench_west",
    "sandbox:wooden_waterwheel",
    "sandbox:wooden_waterwheel_z",
    "sandbox:wooden_waterwheel_part",
    "sandbox:wooden_waterwheel_part_z",
    "sandbox:short_axle",
    "sandbox:short_axle_z",
    "sandbox:water_mill",
    "sandbox:water_mill_z",
    "sandbox:wooden_water_tank",
    "sandbox:wooden_flume",
    "sandbox:wooden_flume_east",
    "sandbox:wooden_flume_south",
    "sandbox:wooden_flume_west",
    "sandbox:wooden_water_pipe",
    "sandbox:wooden_water_pipe_z",
    "sandbox:wooden_water_pipe_y",
    "sandbox:wooden_water_valve",
    "sandbox:wooden_water_valve_z",
    "sandbox:wooden_water_valve_open",
    "sandbox:wooden_water_valve_open_z",
    "sandbox:wooden_sprinkler",
    "sandbox:wooden_sprinkler_east",
    "sandbox:wooden_sprinkler_south",
    "sandbox:wooden_sprinkler_west",
    "sandbox:wood_timber_machine",
    "sandbox:wood_timber_machine_east",
    "sandbox:wood_timber_machine_south",
    "sandbox:wood_timber_machine_west",
    "sandbox:wood_timber_machine_part",
    "sandbox:wood_timber_machine_part_east",
    "sandbox:wood_timber_machine_part_south",
    "sandbox:wood_timber_machine_part_west",
    "sandbox:wild_cotton",
    "sandbox:cotton_crop",
    "sandbox:young_cotton",
    "sandbox:ripe_cotton",
    "sandbox:wild_sugar_cane",
    "sandbox:sugar_cane_crop",
    "sandbox:young_sugar_cane",
    "sandbox:ripe_sugar_cane",
    "sandbox:wide_wooden_water_pipe",
    "sandbox:wide_wooden_water_pipe_z",
    "sandbox:wide_wooden_water_pipe_y",
    "sandbox:wooden_water_junction",
    "sandbox:wooden_water_junction_east",
    "sandbox:wooden_water_junction_south",
    "sandbox:wooden_water_junction_west",
    "sandbox:wooden_dam_gate",
    "sandbox:wooden_dam_gate_east",
    "sandbox:wooden_dam_gate_south",
    "sandbox:wooden_dam_gate_west",
    "sandbox:brick_charcoal_pit",
    "sandbox:brick_charcoal_pit_east",
    "sandbox:brick_charcoal_pit_south",
    "sandbox:brick_charcoal_pit_west",
    "sandbox:brick_charcoal_pit_lit",
    "sandbox:brick_charcoal_pit_lit_east",
    "sandbox:brick_charcoal_pit_lit_south",
    "sandbox:brick_charcoal_pit_lit_west",
    "sandbox:brick_charcoal_pit_covered",
    "sandbox:brick_charcoal_pit_covered_east",
    "sandbox:brick_charcoal_pit_covered_south",
    "sandbox:brick_charcoal_pit_covered_west",
    "sandbox:brick_charcoal_pit_cooling",
    "sandbox:brick_charcoal_pit_cooling_east",
    "sandbox:brick_charcoal_pit_cooling_south",
    "sandbox:brick_charcoal_pit_cooling_west",
    "sandbox:brick_charcoal_pit_sealed",
    "sandbox:brick_charcoal_pit_sealed_east",
    "sandbox:brick_charcoal_pit_sealed_south",
    "sandbox:brick_charcoal_pit_sealed_west",
    "sandbox:stone_stove",
    "sandbox:stone_stove_lit",
    "sandbox:stone_stove_pot",
    "sandbox:stone_stove_pot_lit",
    "sandbox:stone_stove_east",
    "sandbox:stone_stove_east_lit",
    "sandbox:stone_stove_east_pot",
    "sandbox:stone_stove_east_pot_lit",
    "sandbox:stone_stove_south",
    "sandbox:stone_stove_south_lit",
    "sandbox:stone_stove_south_pot",
    "sandbox:stone_stove_south_pot_lit",
    "sandbox:stone_stove_west",
    "sandbox:stone_stove_west_lit",
    "sandbox:stone_stove_west_pot",
    "sandbox:stone_stove_west_pot_lit",
    "sandbox:water_thresher",
    "sandbox:water_thresher_z",
    "sandbox:large_kiln_core",
    "sandbox:large_kiln_core_east",
    "sandbox:large_kiln_core_south",
    "sandbox:large_kiln_core_west",
    "sandbox:large_kiln_core_lit",
    "sandbox:large_kiln_core_lit_east",
    "sandbox:large_kiln_core_lit_south",
    "sandbox:large_kiln_core_lit_west",
    "sandbox:field_heater",
    "sandbox:field_heater_east",
    "sandbox:field_heater_south",
    "sandbox:field_heater_west",
    "sandbox:field_heater_lit",
    "sandbox:field_heater_lit_east",
    "sandbox:field_heater_lit_south",
    "sandbox:field_heater_lit_west",
    "sandbox:kitchen_table",
    "sandbox:kitchen_table_east",
    "sandbox:kitchen_table_south",
    "sandbox:kitchen_table_west",
    "sandbox:kitchen_drawer",
    "sandbox:kitchen_drawer_east",
    "sandbox:kitchen_drawer_south",
    "sandbox:kitchen_drawer_west",
    "sandbox:kitchen_table_open",
    "sandbox:kitchen_table_open_east",
    "sandbox:kitchen_table_open_south",
    "sandbox:kitchen_table_open_west",
    "sandbox:compost_bin",
    "sandbox:water_mixer",
    "sandbox:water_mixer_east",
    "sandbox:water_mixer_south",
    "sandbox:water_mixer_west",
    "sandbox:fertilizer_vat",
    "sandbox:fertilizer_vat_x",
    "sandbox:fertilizer_vat_z",
    "sandbox:fertilizer_vat_xz",
    "sandbox:fertilizer_vat_y",
    "sandbox:fertilizer_vat_xy",
    "sandbox:fertilizer_vat_yz",
    "sandbox:fertilizer_vat_xyz",
    "sandbox:drying_rack",
    "sandbox:cellar_shelf",
    "sandbox:cellar_shelf_east",
    "sandbox:cellar_shelf_south",
    "sandbox:cellar_shelf_west",
    "sandbox:brick_mold",
    "sandbox:brick_mold_wet_1",
    "sandbox:brick_mold_wet_2",
    "sandbox:brick_mold_wet_3",
    "sandbox:brick_mold_wet_4",
    "sandbox:brick_mold_dry_1",
    "sandbox:brick_mold_dry_2",
    "sandbox:brick_mold_dry_3",
    "sandbox:brick_mold_dry_4",
    "sandbox:brick_dryer_core",
    "sandbox:brick_dryer_core_east",
    "sandbox:brick_dryer_core_south",
    "sandbox:brick_dryer_core_west",
    "sandbox:brick_dryer_core_lit",
    "sandbox:brick_dryer_core_lit_east",
    "sandbox:brick_dryer_core_lit_south",
    "sandbox:brick_dryer_core_lit_west",
    "sandbox:brick_dryer_core_wet",
    "sandbox:brick_dryer_core_wet_east",
    "sandbox:brick_dryer_core_wet_south",
    "sandbox:brick_dryer_core_wet_west",
    "sandbox:brick_dryer_core_dry",
    "sandbox:brick_dryer_core_dry_east",
    "sandbox:brick_dryer_core_dry_south",
    "sandbox:brick_dryer_core_dry_west",
    "sandbox:breeding_table",
    "sandbox:breeding_table_east",
    "sandbox:breeding_table_south",
    "sandbox:breeding_table_west",
    "sandbox:breeding_table_recording",
    "sandbox:breeding_table_recording_east",
    "sandbox:breeding_table_recording_south",
    "sandbox:breeding_table_recording_west",
    "sandbox:breeding_table_part",
    "sandbox:breeding_table_part_east",
    "sandbox:breeding_table_part_south",
    "sandbox:breeding_table_part_west",
    "sandbox:wooden_loom",
    "sandbox:wooden_loom_east",
    "sandbox:wooden_loom_south",
    "sandbox:wooden_loom_west",
    "sandbox:wooden_press",
    "sandbox:wooden_press_east",
    "sandbox:wooden_press_south",
    "sandbox:wooden_press_west",
    "sandbox:wooden_press_filtered",
    "sandbox:wooden_press_filtered_east",
    "sandbox:wooden_press_filtered_south",
    "sandbox:wooden_press_filtered_west",
    "sandbox:wet_large_grain_jar",
    "sandbox:dry_large_grain_jar",
    "sandbox:large_grain_jar",
    "sandbox:large_grain_jar_open",
    "sandbox:workshop_shelter_post_nw_1",
    "sandbox:workshop_shelter_post_ne_1",
    "sandbox:workshop_shelter_post_sw_1",
    "sandbox:workshop_shelter_post_se_1",
    "sandbox:workshop_shelter_post_nw_2",
    "sandbox:workshop_shelter_post_ne_2",
    "sandbox:workshop_shelter_post_sw_2",
    "sandbox:workshop_shelter_post_se_2",
    "sandbox:workshop_shelter_post_nw_3",
    "sandbox:workshop_shelter_post_ne_3",
    "sandbox:workshop_shelter_post_sw_3",
    "sandbox:workshop_shelter_post_se_3",
    "sandbox:workshop_shelter_roof_1_1",
    "sandbox:workshop_shelter_roof_2_1",
    "sandbox:workshop_shelter_roof_3_1",
    "sandbox:workshop_shelter_roof_4_1",
    "sandbox:workshop_shelter_roof_5_1",
    "sandbox:workshop_shelter_roof_6_1",
    "sandbox:workshop_shelter_roof_1_2",
    "sandbox:workshop_shelter_roof_2_2",
    "sandbox:workshop_shelter_roof_3_2",
    "sandbox:workshop_shelter_roof_4_2",
    "sandbox:workshop_shelter_roof_5_2",
    "sandbox:workshop_shelter_roof_6_2",
    "sandbox:workshop_shelter_roof_1_3",
    "sandbox:workshop_shelter_roof_2_3",
    "sandbox:workshop_shelter_roof_3_3",
    "sandbox:workshop_shelter_roof_4_3",
    "sandbox:workshop_shelter_roof_5_3",
    "sandbox:workshop_shelter_roof_6_3",
    "sandbox:workshop_shelter_roof_1_4",
    "sandbox:workshop_shelter_roof_2_4",
    "sandbox:workshop_shelter_roof_3_4",
    "sandbox:workshop_shelter_roof_4_4",
    "sandbox:workshop_shelter_roof_5_4",
    "sandbox:workshop_shelter_roof_6_4",
    "sandbox:workshop_shelter_roof_1_5",
    "sandbox:workshop_shelter_roof_2_5",
    "sandbox:workshop_shelter_roof_3_5",
    "sandbox:workshop_shelter_roof_4_5",
    "sandbox:workshop_shelter_roof_5_5",
    "sandbox:workshop_shelter_roof_6_5",
    "sandbox:workshop_shelter_roof_1_6",
    "sandbox:workshop_shelter_roof_2_6",
    "sandbox:workshop_shelter_roof_3_6",
    "sandbox:workshop_shelter_roof_4_6",
    "sandbox:workshop_shelter_roof_5_6",
    "sandbox:workshop_shelter_roof_6_6",
    "sandbox:clay_oil_lamp",
    "sandbox:clay_oil_lamp_east",
    "sandbox:clay_oil_lamp_south",
    "sandbox:clay_oil_lamp_west",
    "sandbox:clay_oil_lamp_hanging",
    "sandbox:clay_oil_lamp_hanging_east",
    "sandbox:clay_oil_lamp_hanging_south",
    "sandbox:clay_oil_lamp_hanging_west",
    "sandbox:clay_oil_lamp_lit",
    "sandbox:clay_oil_lamp_lit_east",
    "sandbox:clay_oil_lamp_lit_south",
    "sandbox:clay_oil_lamp_lit_west",
    "sandbox:clay_oil_lamp_hanging_lit",
    "sandbox:clay_oil_lamp_hanging_lit_east",
    "sandbox:clay_oil_lamp_hanging_lit_south",
    "sandbox:clay_oil_lamp_hanging_lit_west",
    "sandbox:wooden_bellows",
    "sandbox:wooden_bellows_east",
    "sandbox:wooden_bellows_south",
    "sandbox:wooden_bellows_west",
    "sandbox:paving_brick",
    "sandbox:limestone",
    "sandbox:native_copper_ore",
    "sandbox:mortared_bricks",
    "sandbox:brick_oven",
    "sandbox:brick_oven_east",
    "sandbox:brick_oven_south",
    "sandbox:brick_oven_west",
    "sandbox:brick_oven_lit",
    "sandbox:brick_oven_lit_east",
    "sandbox:brick_oven_lit_south",
    "sandbox:brick_oven_lit_west",
    "sandbox:seed_winnower",
    "sandbox:seed_winnower_z",
    "sandbox:manure_tray",
    "sandbox:tanning_vat",
    "sandbox:spruce_log",
    "sandbox:poplar_log",
    "sandbox:acacia_log",
    "sandbox:stripped_spruce",
    "sandbox:stripped_poplar",
    "sandbox:stripped_acacia",
    "sandbox:spruce_lumber",
    "sandbox:poplar_lumber",
    "sandbox:acacia_lumber",
    "sandbox:poplar_orange_leaves",
    "sandbox:poplar_red_leaves",
    "sandbox:root_water_outlet",
    "sandbox:root_water_outlet_z",
    "sandbox:apple_fruit_site",
    "sandbox:rough_masonry",
    "sandbox:irrigation_brick",
    "sandbox:irrigation_brick_east",
    "sandbox:irrigation_brick_south",
    "sandbox:irrigation_brick_west",
    "sandbox:feed_trough_east",
    "sandbox:feed_trough_south",
    "sandbox:feed_trough_west",
    "sandbox:water_trough_east",
    "sandbox:water_trough_south",
    "sandbox:water_trough_west",
    "sandbox:manure_tray_east",
    "sandbox:manure_tray_south",
    "sandbox:manure_tray_west",
    "sandbox:butcher_rack_east",
    "sandbox:butcher_rack_south",
    "sandbox:butcher_rack_west",
    "sandbox:butcher_rack_hook_east",
    "sandbox:butcher_rack_hook_south",
    "sandbox:butcher_rack_hook_west",
    "sandbox:hanging_cow_east",
    "sandbox:hanging_cow_south",
    "sandbox:hanging_cow_west",
    "sandbox:hanging_sheep_east",
    "sandbox:hanging_sheep_south",
    "sandbox:hanging_sheep_west",
    "sandbox:hanging_pig_east",
    "sandbox:hanging_pig_south",
    "sandbox:hanging_pig_west",
    "sandbox:hanging_chicken_east",
    "sandbox:hanging_chicken_south",
    "sandbox:hanging_chicken_west",
    "sandbox:shelter_corner_post_0",
    "sandbox:shelter_corner_post_1",
    "sandbox:shelter_corner_post_2",
    "sandbox:shelter_corner_post_3",
    "sandbox:shelter_corner_post_4",
    "sandbox:shelter_corner_post_5",
    "sandbox:shelter_corner_post_6",
    "sandbox:shelter_corner_post_7",
    "sandbox:shelter_corner_roof_0",
    "sandbox:shelter_corner_roof_1",
    "sandbox:shelter_corner_roof_2",
    "sandbox:shelter_corner_roof_3",
    "sandbox:shelter_corner_roof_4",
    "sandbox:shelter_corner_roof_5",
    "sandbox:shelter_corner_roof_6",
    "sandbox:shelter_corner_roof_7",
    "sandbox:shelter_corner_roof_8",
    "sandbox:shelter_corner_roof_9",
    "sandbox:shelter_corner_roof_10",
    "sandbox:shelter_corner_roof_11",
    "sandbox:shelter_corner_roof_12",
    "sandbox:shelter_corner_roof_13",
    "sandbox:shelter_corner_roof_14",
    "sandbox:shelter_corner_roof_15",
    "sandbox:salty_sand",
    "sandbox:kitchen_counter",
    "sandbox:kitchen_counter_east",
    "sandbox:kitchen_counter_south",
    "sandbox:kitchen_counter_west",
    "sandbox:kitchen_counter_drawer",
    "sandbox:kitchen_counter_drawer_east",
    "sandbox:kitchen_counter_drawer_south",
    "sandbox:kitchen_counter_drawer_west",
    "sandbox:kitchen_cabinet",
    "sandbox:kitchen_cabinet_east",
    "sandbox:kitchen_cabinet_south",
    "sandbox:kitchen_cabinet_west",
    "sandbox:kitchen_stew_stove",
    "sandbox:kitchen_stew_stove_east",
    "sandbox:kitchen_stew_stove_south",
    "sandbox:kitchen_stew_stove_west",
    "sandbox:kitchen_grill_stove",
    "sandbox:kitchen_grill_stove_east",
    "sandbox:kitchen_grill_stove_south",
    "sandbox:kitchen_grill_stove_west",
    "sandbox:kitchen_oven",
    "sandbox:kitchen_oven_east",
    "sandbox:kitchen_oven_south",
    "sandbox:kitchen_oven_west",
    "sandbox:kitchen_prep_board",
    "sandbox:kitchen_prep_board_east",
    "sandbox:kitchen_prep_board_south",
    "sandbox:kitchen_prep_board_west",
    "sandbox:kitchen_mixing_bowl",
    "sandbox:kitchen_mixing_bowl_east",
    "sandbox:kitchen_mixing_bowl_south",
    "sandbox:kitchen_mixing_bowl_west",
    "sandbox:kitchen_rolling_board",
    "sandbox:kitchen_rolling_board_east",
    "sandbox:kitchen_rolling_board_south",
    "sandbox:kitchen_rolling_board_west",
    "sandbox:kitchen_steamer",
    "sandbox:kitchen_steamer_east",
    "sandbox:kitchen_steamer_south",
    "sandbox:kitchen_steamer_west",
    "sandbox:kitchen_spice_rack",
    "sandbox:kitchen_spice_rack_east",
    "sandbox:kitchen_spice_rack_south",
    "sandbox:kitchen_spice_rack_west",
    "sandbox:kitchen_dish_rack",
    "sandbox:kitchen_dish_rack_east",
    "sandbox:kitchen_dish_rack_south",
    "sandbox:kitchen_dish_rack_west",
    "sandbox:kitchen_tool_rack",
    "sandbox:kitchen_tool_rack_east",
    "sandbox:kitchen_tool_rack_south",
    "sandbox:kitchen_tool_rack_west",
    "sandbox:kitchen_combined_rack",
    "sandbox:kitchen_combined_rack_east",
    "sandbox:kitchen_combined_rack_south",
    "sandbox:kitchen_combined_rack_west",
    "sandbox:kitchen_fermenter",
    "sandbox:kitchen_fermenter_east",
    "sandbox:kitchen_fermenter_south",
    "sandbox:kitchen_fermenter_west",
    "sandbox:kitchen_brewery",
    "sandbox:kitchen_brewery_east",
    "sandbox:kitchen_brewery_south",
    "sandbox:kitchen_brewery_west",
    "sandbox:kitchen_aging_rack",
    "sandbox:kitchen_aging_rack_east",
    "sandbox:kitchen_aging_rack_south",
    "sandbox:kitchen_aging_rack_west",
    "sandbox:kitchen_tofu_press",
    "sandbox:kitchen_tofu_press_east",
    "sandbox:kitchen_tofu_press_south",
    "sandbox:kitchen_tofu_press_west",
    "sandbox:kitchen_dining_table",
    "sandbox:kitchen_dining_table_east",
    "sandbox:kitchen_dining_table_south",
    "sandbox:kitchen_dining_table_west",
    "sandbox:kitchen_boiling_pot",
    "sandbox:kitchen_boiling_pot_east",
    "sandbox:kitchen_boiling_pot_south",
    "sandbox:kitchen_boiling_pot_west",
    "sandbox:wild_spring_onion",
    "sandbox:spring_onion_crop",
    "sandbox:spring_onion_young",
    "sandbox:spring_onion_ripe",
    "sandbox:wild_ginger",
    "sandbox:ginger_crop",
    "sandbox:ginger_young",
    "sandbox:ginger_ripe",
    "sandbox:wild_garlic",
    "sandbox:garlic_crop",
    "sandbox:garlic_young",
    "sandbox:garlic_ripe",
    "sandbox:wild_chili",
    "sandbox:chili_crop",
    "sandbox:chili_young",
    "sandbox:chili_ripe",
    "sandbox:wild_cumin",
    "sandbox:cumin_crop",
    "sandbox:cumin_young",
    "sandbox:cumin_ripe",
    "sandbox:wild_sichuan_pepper",
    "sandbox:sichuan_pepper_crop",
    "sandbox:sichuan_pepper_young",
    "sandbox:sichuan_pepper_ripe",
    "sandbox:wild_star_anise",
    "sandbox:star_anise_crop",
    "sandbox:star_anise_young",
    "sandbox:star_anise_ripe",
    "sandbox:wet_dinner_plate",
    "sandbox:dry_dinner_plate",
    "sandbox:wet_baking_tray",
    "sandbox:dry_baking_tray",
    "sandbox:wet_ramekin",
    "sandbox:dry_ramekin",
    "sandbox:wet_cup_mold",
    "sandbox:dry_cup_mold",
    "sandbox:wet_bottle_mold",
    "sandbox:dry_bottle_mold",
    "sandbox:placed_glass_cup",
    "sandbox:placed_glass_raw_water",
    "sandbox:placed_glass_boiled_water",
    "sandbox:placed_glass_milk",
    "sandbox:placed_glass_bottle",
    "sandbox:brick_pile_2_wet_0_dry",
    "sandbox:brick_pile_1_wet_1_dry",
    "sandbox:brick_pile_0_wet_2_dry",
    "sandbox:brick_pile_3_wet_0_dry",
    "sandbox:brick_pile_2_wet_1_dry",
    "sandbox:brick_pile_1_wet_2_dry",
    "sandbox:brick_pile_0_wet_3_dry",
    "sandbox:brick_pile_4_wet_0_dry",
    "sandbox:brick_pile_3_wet_1_dry",
    "sandbox:brick_pile_2_wet_2_dry",
    "sandbox:brick_pile_1_wet_3_dry",
    "sandbox:brick_pile_0_wet_4_dry",
    "sandbox:brick_pile_common_1",
    "sandbox:brick_pile_common_2",
    "sandbox:brick_pile_common_3",
    "sandbox:brick_pile_common_4",
    "sandbox:brick_pile_refractory_1",
    "sandbox:brick_pile_refractory_2",
    "sandbox:brick_pile_refractory_3",
    "sandbox:brick_pile_refractory_4",
    "sandbox:brick_pile_paving_1",
    "sandbox:brick_pile_paving_2",
    "sandbox:brick_pile_paving_3",
    "sandbox:brick_pile_paving_4",
    "sandbox:waterwheel_part_source",
    "sandbox:waterwheel_part_water_1",
    "sandbox:waterwheel_part_water_2",
    "sandbox:waterwheel_part_water_3",
    "sandbox:waterwheel_part_water_4",
    "sandbox:waterwheel_part_water_5",
    "sandbox:waterwheel_part_water_6",
    "sandbox:waterwheel_part_water_7",
    "sandbox:waterwheel_part_water_8",
    "sandbox:waterwheel_part_z_source",
    "sandbox:waterwheel_part_z_water_1",
    "sandbox:waterwheel_part_z_water_2",
    "sandbox:waterwheel_part_z_water_3",
    "sandbox:waterwheel_part_z_water_4",
    "sandbox:waterwheel_part_z_water_5",
    "sandbox:waterwheel_part_z_water_6",
    "sandbox:waterwheel_part_z_water_7",
    "sandbox:waterwheel_part_z_water_8",
    "sandbox:short_axle_y",
    "sandbox:wooden_elbow",
    "sandbox:wooden_elbow_1",
    "sandbox:wooden_elbow_2",
    "sandbox:wooden_elbow_3",
    "sandbox:wooden_elbow_4",
    "sandbox:wooden_elbow_5",
    "sandbox:wooden_elbow_6",
    "sandbox:wooden_elbow_7",
    "sandbox:wooden_elbow_8",
    "sandbox:wooden_elbow_9",
    "sandbox:wooden_elbow_10",
    "sandbox:wooden_elbow_11",
    "sandbox:wooden_elbow_12",
    "sandbox:wooden_elbow_13",
    "sandbox:wooden_elbow_14",
    "sandbox:wooden_elbow_15",
    "sandbox:wooden_elbow_16",
    "sandbox:wooden_elbow_17",
    "sandbox:wooden_elbow_18",
    "sandbox:wooden_elbow_19",
    "sandbox:wooden_elbow_20",
    "sandbox:wooden_elbow_21",
    "sandbox:wooden_elbow_22",
    "sandbox:wooden_elbow_23",
    "sandbox:wooden_splitter",
    "sandbox:wooden_splitter_xy",
    "sandbox:wooden_splitter_yz",
    "sandbox:wooden_clutch",
    "sandbox:wooden_clutch_y",
    "sandbox:wooden_clutch_z",
    "sandbox:wooden_clutch_open",
    "sandbox:wooden_clutch_open_y",
    "sandbox:wooden_clutch_open_z",
    "sandbox:dam_outlet",
    "sandbox:dam_outlet_east",
    "sandbox:dam_outlet_south",
    "sandbox:dam_outlet_west",
    "sandbox:wooden_water_merger",
    "sandbox:wooden_water_merger_east",
    "sandbox:wooden_water_merger_south",
    "sandbox:wooden_water_merger_west",
];

pub fn block_name(state: BlockState) -> Option<&'static str> {
    NAMES.get(state as usize).copied()
}

pub fn block_state(name: &str) -> Option<BlockState> {
    NAMES
        .iter()
        .position(|&value| value == name)
        .map(|state| state as BlockState)
}

pub fn is_leaves(state: BlockState) -> bool {
    WoodSpecies::from_leaves(state).is_some()
}

pub fn is_flower(state: BlockState) -> bool {
    matches!(state, DANDELION | POPPY..=GENTIAN)
}

pub fn is_sapling(state: BlockState) -> bool {
    (BIRCH_SAPLING..=ACACIA_SAPLING).contains(&state)
}

pub(crate) fn plantable_soil(state: BlockState) -> bool {
    matches!(state, DIRT | GRASS | COARSE_DIRT | PODZOL)
}

pub fn farmland_moisture(state: BlockState) -> Option<u8> {
    match state {
        FARMLAND => Some(0),
        FARMLAND_DAMP..=FARMLAND_MAX => Some((state - FARMLAND_DAMP + 1) as u8),
        DEGRADED_FARMLAND..=DEGRADED_FARMLAND_MAX => Some((state - DEGRADED_FARMLAND) as u8),
        _ => None,
    }
}

pub fn is_farmland(state: BlockState) -> bool {
    farmland_moisture(state).is_some()
}

pub fn is_degraded_farmland(state: BlockState) -> bool {
    matches!(state, DEGRADED_FARMLAND..=DEGRADED_FARMLAND_MAX)
}

pub(crate) fn farmland_state(moisture: u8, degraded: bool) -> BlockState {
    if degraded {
        DEGRADED_FARMLAND + BlockState::from(moisture.min(7))
    } else if moisture == 0 {
        FARMLAND
    } else {
        FARMLAND_DAMP + BlockState::from(moisture.min(7) - 1)
    }
}

pub fn is_plant(state: BlockState) -> bool {
    matches!(
        state,
        WILD_GRASS
            | CROP
            | YOUNG_CROP
            | RIPE_CROP
            | FERN
            | BUSH
            | SEAGRASS
            | RIVER_GRASS
            | WILD_WHEAT..=KELP
            | WILD_COTTON..=RIPE_SUGAR_CANE
            | CHEF_HERB_FIRST..=CHEF_HERB_LAST
    ) || is_flower(state)
        || is_sapling(state)
}

pub const fn is_paved_road(state: BlockState) -> bool {
    matches!(
        state,
        PAVING_BRICKS | IRRIGATION_BRICK..=IRRIGATION_BRICK_WEST
    )
}

pub fn irrigation_brick_facing(state: BlockState) -> Option<crate::HorizontalFacing> {
    (IRRIGATION_BRICK..=IRRIGATION_BRICK_WEST)
        .contains(&state)
        .then(|| crate::HorizontalFacing::ALL[(state - IRRIGATION_BRICK) as usize])
}

pub fn root_water_outlet(state: BlockState) -> Option<bool> {
    match state {
        ROOT_WATER_OUTLET => Some(false),
        ROOT_WATER_OUTLET_Z => Some(true),
        _ => None,
    }
}

pub fn is_solid(state: BlockState) -> bool {
    !matches!(state, AIR | FIRE | SEA_PICKLE | TORCH)
        && !is_wheel_rim(state)
        && !is_plant(state)
        && !crate::lamp::is_lamp(state)
        && !is_clay_blank(state)
        && !is_brick_mold(state)
        && (!is_campfire(state) || is_stone_stove(state))
        && state != CERAMIC_JAR
        && !is_cutting_board(state)
        && !crate::kitchen::Fixture::decode(state).is_some_and(|(kind, _)| kind.requires_top())
        && carcass_item(state).is_none()
        && !is_butcher_rack(state)
        && livestock_fixture(state).is_none()
        && state != TANNING_VAT
        && !is_chicken_nest(state)
        && placed_cup_item(state).is_none()
        && !crate::fence::is_fence(state)
        && !matches!(state, CHARCOAL_LOGS | CHARCOAL_LIT | CHARCOAL_EXPOSED)
        && FluidKind::at(state).is_none()
}

pub const fn placed_cup_item(state: BlockState) -> Option<Item> {
    match state {
        PLACED_CUP => Some(Item::Cup),
        PLACED_WATER_CUP => Some(Item::WaterCup),
        PLACED_BOILED_WATER_CUP => Some(Item::BoiledWaterCup),
        PLACED_MILK_CUP => Some(Item::MilkCup),
        PLACED_GLASS..=PLACED_GLASS_LAST => {
            Some(crate::glass::VESSELS[(state - PLACED_GLASS) as usize])
        }
        _ => None,
    }
}

pub const fn is_cutting_board(state: BlockState) -> bool {
    matches!(state, CUTTING_BOARD..=CUTTING_BOARD_MUTTON)
}

pub const fn cutting_board_input(state: BlockState) -> Option<Item> {
    match state {
        CUTTING_BOARD_FISH => Some(Item::Fish),
        CUTTING_BOARD_MUTTON => Some(Item::BoneInMutton),
        _ => None,
    }
}

pub const fn is_campfire(state: BlockState) -> bool {
    matches!(state, CAMPFIRE..=CAMPFIRE_POT_LIT | CAMPFIRE_POT_ONE..=CAMPFIRE_POT_TWO_LIT)
        || is_stone_stove(state)
}

pub const fn lit_campfire(state: BlockState) -> bool {
    matches!(
        state,
        CAMPFIRE_LIT
            | CAMPFIRE_RACK_LIT
            | CAMPFIRE_POT_LIT
            | CAMPFIRE_POT_ONE_LIT
            | CAMPFIRE_POT_TWO_LIT
    ) || (is_stone_stove(state) && (state - STONE_STOVE) % 2 == 1)
}

pub const fn is_large_grain_jar(state: BlockState) -> bool {
    matches!(state, LARGE_GRAIN_JAR | LARGE_GRAIN_JAR_OPEN)
}

pub fn is_clay_blank(state: BlockState) -> bool {
    matches!(
        state,
        WET_JAR_BLOCK
            | WET_POT_BLOCK
            | DRY_JAR_BLOCK
            | DRY_POT_BLOCK
            | WET_GRAIN_JAR
            | DRY_GRAIN_JAR
            | WET_BRICKS
            | DRY_BRICKS
            | BRICK_PILE_FIRST..=BRICK_PILE_LAST
            | WET_CUP_MOLD..=DRY_BOTTLE_MOLD
    ) || is_chef_ware(state)
}

pub const fn is_charcoal_pit(state: BlockState) -> bool {
    matches!(state, CHARCOAL_LOGS..=CHARCOAL_EXPOSED | BRICK_CHARCOAL_PIT..=BRICK_CHARCOAL_PIT_LAST)
}

pub fn brick_charcoal_pit(state: BlockState) -> Option<(BlockState, crate::HorizontalFacing)> {
    let index = state.checked_sub(BRICK_CHARCOAL_PIT)?;
    (state <= BRICK_CHARCOAL_PIT_LAST).then(|| {
        (
            state - index % 4,
            crate::HorizontalFacing::ALL[(index % 4) as usize],
        )
    })
}

pub const CHICKEN_NEST_BOUNDS: [[f32; 3]; 2] = [[0.125, 0.0, 0.125], [0.875, 0.25, 0.875]];

pub const GRAIN_JAR_BOUNDS: [[f32; 3]; 2] = [
    [1.0 / 16.0, 0.0, 1.0 / 16.0],
    [15.0 / 16.0, 1.0, 15.0 / 16.0],
];

pub const STONE_CHEST_BOUNDS: [[f32; 3]; 2] = [
    [1.0 / 16.0, 0.0, 1.0 / 16.0],
    [15.0 / 16.0, 14.0 / 16.0, 15.0 / 16.0],
];

pub const WOODEN_BOX_BOUNDS: [[f32; 3]; 2] = [
    [2.0 / 16.0, 0.0, 2.0 / 16.0],
    [14.0 / 16.0, 0.5, 14.0 / 16.0],
];

pub fn vertical_bounds(state: BlockState) -> [f32; 2] {
    let state = livestock_fixture(state).map_or(state, |(base, _)| base);
    match state {
        BREEDING_TABLE..=BREEDING_TABLE_PART_WEST => [0.0, 15.0 / 16.0],
        WOOD_SLAB => [0.0, 0.5],
        STONE_MORTAR => [0.0, 0.625],
        BRICK_MOLD..=BRICK_MOLD_LAST => [0.0, 0.25],
        WET_BRICKS | DRY_BRICKS | BRICK_PILE_FIRST..=BRICK_PILE_LAST => [
            0.0,
            crate::brickwork::BrickPile::decode(state).unwrap().bounds()[1][1],
        ],
        FIELD_HEATER..=FIELD_HEATER_LAST => [0.0, 0.75],
        SIEVE_FRAME | SIEVE | DRYING_RACK => [0.0, 0.875],
        FEED_TROUGH => [0.0, 7.0 / 16.0],
        WATER_TROUGH => [0.0, 8.0 / 16.0],
        MANURE_TRAY => [0.0, 5.0 / 16.0],
        TANNING_VAT => [0.0, 13.0 / 16.0],
        ROOT_WATER_OUTLET | ROOT_WATER_OUTLET_Z => [0.0, 11.0 / 16.0],
        CHICKEN_NEST | CHICKEN_NEST_WITH_EGG => CHICKEN_NEST_BOUNDS.map(|corner| corner[1]),
        STONE_BOUND_CHEST => STONE_CHEST_BOUNDS.map(|corner| corner[1]),
        WOODEN_BOX => WOODEN_BOX_BOUNDS.map(|corner| corner[1]),
        state if crate::shelter::is_part(state) && !crate::shelter::is_post(state) => {
            crate::shelter::ROOF_BOUNDS.map(|corner| corner[1])
        }
        SNOW => [0.0, 0.125],
        FARMLAND | FARMLAND_DAMP..=DEGRADED_FARMLAND_MAX => [0.0, 0.9375],
        STRAW_BED..=STRAW_BED_LAST => [0.0, crate::rest::BED_HEIGHT],
        _ => [0.0, 1.0],
    }
}

pub fn default_crop_stage(state: BlockState) -> Option<u8> {
    crop_stage_for_block(state).map(|(_, stage)| stage)
}

/// Quarter turns clockwise from north, and whether this is the head section.
pub const fn straw_bed(state: BlockState) -> Option<(u32, bool)> {
    if state >= STRAW_BED && state <= STRAW_BED_LAST {
        let part = state - STRAW_BED;
        Some((part / 2, part % 2 != 0))
    } else {
        None
    }
}

pub(crate) fn selection_bounds(state: BlockState, crop_stage: Option<u8>) -> [[f32; 3]; 2] {
    if is_chef_ware(state) {
        let (edge, height) = if state >= CHEF_WARE_FIRST + 4 {
            (0.25, 5.0 / 16.0)
        } else {
            (0.0625, 3.0 / 16.0)
        };
        return [[edge, 0.0, edge], [1.0 - edge, height, 1.0 - edge]];
    }

    if let Some((fixture, _)) = crate::kitchen::Fixture::decode(state) {
        let y = if fixture == crate::kitchen::Fixture::Steamer {
            5. / 16.
        } else {
            0.
        };
        return [[0., y, 0.], [1.0, y + fixture.height(), 1.0]];
    }
    if let Some(stage) = crop_stage {
        if matches!(
            state,
            WILD_WATERMELON | WATERMELON_CROP | YOUNG_WATERMELON | RIPE_WATERMELON
        ) {
            let height = if stage == 7 { 0.38 } else { 0.14 };
            return [[0.02, 0.0, 0.02], [0.98, height, 0.98]];
        }
        return [[0.0; 3], [1.0, (f32::from(stage) + 1.0) / 8.0, 1.0]];
    }
    match state {
        WILD_GRASS | FERN | BUSH | SEAGRASS | RIVER_GRASS => [[0.1, 0.0, 0.1], [0.9, 0.8, 0.9]],
        _ if is_flower(state) || is_sapling(state) => [[0.1, 0.0, 0.1], [0.9, 0.85, 0.9]],
        TORCH => [[0.36, 0.0, 0.36], [0.64, 0.75, 0.64]],
        STONE_BOUND_CHEST => STONE_CHEST_BOUNDS,
        WOODEN_BOX => WOODEN_BOX_BOUNDS,
        WOODEN_BELLOWS..=WOODEN_BELLOWS_WEST => {
            let across_x = (state - WOODEN_BELLOWS).is_multiple_of(2);
            let [x, z] = if across_x {
                [2.0 / 16.0, 0.0]
            } else {
                [0.0, 2.0 / 16.0]
            };
            [[x, 0.0, z], [1.0 - x, 15.0 / 16.0, 1.0 - z]]
        }
        WET_GRAIN_JAR..=LARGE_GRAIN_JAR_OPEN => GRAIN_JAR_BOUNDS,
        state if let Some((base, facing)) = livestock_fixture(state) => {
            let [front, back] = if base == MANURE_TRAY {
                [1.0, 14.0]
            } else {
                [3.0, 13.0]
            };
            crate::fence::rotate(
                [
                    [1.0 / 16.0, 0.0, front / 16.0],
                    [15.0 / 16.0, vertical_bounds(base)[1], back / 16.0],
                ],
                facing as usize,
            )
        }
        TANNING_VAT => [
            [1.0 / 16.0, 0.0, 1.0 / 16.0],
            [15.0 / 16.0, 13.0 / 16.0, 15.0 / 16.0],
        ],
        ROOT_WATER_OUTLET => [[0.0, 0.0, 3.0 / 16.0], [1.0, 11.0 / 16.0, 13.0 / 16.0]],
        ROOT_WATER_OUTLET_Z => [[3.0 / 16.0, 0.0, 0.0], [13.0 / 16.0, 11.0 / 16.0, 1.0]],
        CHICKEN_NEST | CHICKEN_NEST_WITH_EGG => CHICKEN_NEST_BOUNDS,
        CELLAR_SHELF..=CELLAR_SHELF_WEST => crate::cellar::shelf_bounds(state),
        DRYING_RACK => [
            [1.0 / 16.0, 0.0, 2.0 / 16.0],
            [15.0 / 16.0, vertical_bounds(state)[1], 14.0 / 16.0],
        ],
        SIEVE_FRAME | SIEVE => [[0.0625, 0.0, 0.0625], [0.9375, 0.875, 0.9375]],
        WET_CUP_MOLD..=DRY_BOTTLE_MOLD => [[0.0625, 0., 0.0625], [0.9375, 0.375, 0.9375]],
        PLACED_GLASS..=PLACED_GLASS_LAST => [
            [0.3125, 0., 0.3125],
            [
                0.6875,
                if state == PLACED_GLASS_LAST {
                    0.625
                } else {
                    0.4375
                },
                0.6875,
            ],
        ],
        PLACED_CUP..=PLACED_MILK_CUP => [
            [4.0 / 16.0, 0.0, 5.0 / 16.0],
            [14.0 / 16.0, 5.0 / 16.0, 11.0 / 16.0],
        ],
        SEA_PICKLE => [[0.19, 0.0, 0.19], [0.81, 0.45, 0.81]],
        CERAMIC_JAR => [[0.21875, 0.0, 0.21875], [0.78125, 0.6875, 0.78125]],
        WET_JAR_BLOCK | DRY_JAR_BLOCK => [[0.34375, 0.0, 0.34375], [0.65625, 0.5, 0.65625]],
        WET_POT_BLOCK | DRY_POT_BLOCK => [[0.1875, 0.0, 0.1875], [0.8125, 0.375, 0.8125]],
        WET_BRICKS | DRY_BRICKS | BRICK_PILE_FIRST..=BRICK_PILE_LAST => {
            crate::brickwork::BrickPile::decode(state).unwrap().bounds()
        }
        CHARCOAL_LOGS | CHARCOAL_LIT => [[0.0; 3], [1.0, 0.25, 1.0]],
        CHARCOAL_EXPOSED => [[0.0; 3], [1.0, 0.25, 1.0]],
        state if carcass_item(state).is_some() => carcass_bounds(state),
        state if is_butcher_rack(state) => [[0.0625, 0.0, 0.0625], [0.9375, 1.0, 0.9375]],
        state if is_cutting_board(state) => [[0.0625, 0.0, 0.0625], [0.9375, 0.0625, 0.9375]],
        CAMPFIRE | CAMPFIRE_LIT => [[0.04, 0.0, 0.04], [0.96, 0.34, 0.96]],
        state if is_stone_stove(state) => [[0.0; 3], [1.0; 3]],
        state if is_campfire(state) => [[0.0; 3], [1.0, 0.875, 1.0]],
        _ => {
            let [bottom, top] = vertical_bounds(state);
            [[0.0, bottom, 0.0], [1.0, top, 1.0]]
        }
    }
}

pub(crate) fn replaceable_vegetation(state: BlockState) -> bool {
    matches!(state, WILD_GRASS | FERN | BUSH | SEAGRASS) || is_flower(state)
}

pub fn is_flow(state: BlockState) -> bool {
    FluidKind::flowing(state).is_some()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FluidKind {
    Water,
    Lava,
}

impl FluidKind {
    pub const FULL: u32 = 8;

    pub fn at(state: BlockState) -> Option<Self> {
        match state {
            SPRING | RIVER_GRASS | KELP => Some(Self::Water),
            LAVA_SOURCE => Some(Self::Lava),
            _ => Self::flowing(state),
        }
    }

    pub fn flowing(state: BlockState) -> Option<Self> {
        match state {
            SHALLOW_FLOW_MIN..=SHALLOW_FLOW_MAX | WATER_LEVEL_2..=FALLING_WATER => {
                Some(Self::Water)
            }
            LAVA_FLOW_MIN..=LAVA_FLOW_MAX => Some(Self::Lava),
            _ => None,
        }
    }

    pub fn source(self) -> BlockState {
        match self {
            Self::Water => SPRING,
            Self::Lava => LAVA_SOURCE,
        }
    }

    pub fn strength(self, state: BlockState) -> u32 {
        if self.is_source(state) {
            return Self::FULL;
        }
        match (self, state) {
            (Self::Water, SHALLOW_FLOW_MIN..=SHALLOW_FLOW_MAX) => {
                2 * (state - SHALLOW_FLOW_MIN) + 1
            }
            (Self::Water, WATER_LEVEL_2..=WATER_LEVEL_6) => 2 * (state - WATER_LEVEL_2 + 1),
            (Self::Water, FALLING_WATER) => Self::FULL,
            (Self::Lava, LAVA_FLOW_MIN..=LAVA_FLOW_MAX) => 2 * (state - LAVA_FLOW_MIN + 1),
            _ => 0,
        }
    }

    pub fn is_source(self, state: BlockState) -> bool {
        state == self.source() || (self == Self::Water && matches!(state, RIVER_GRASS | KELP))
    }

    pub fn flow_state(self, strength: u32) -> BlockState {
        debug_assert!((1..=Self::FULL).contains(&strength));
        match self {
            Self::Water => WATER_FLOW_STATES[strength as usize - 1],
            Self::Lava => LAVA_FLOW_MIN + strength.div_ceil(2) - 1,
        }
    }

    pub fn flow_states(self) -> &'static [BlockState] {
        match self {
            Self::Water => &WATER_FLOW_STATES,
            Self::Lava => &[
                LAVA_FLOW_MIN,
                LAVA_FLOW_MIN + 1,
                LAVA_FLOW_MIN + 2,
                LAVA_FLOW_MAX,
            ],
        }
    }
}

pub fn is_signal_wire(state: BlockState) -> bool {
    (SIGNAL_WIRE..=SIGNAL_WIRE_MAX).contains(&state)
}

pub fn mining_ticks(state: BlockState, item: Option<Item>) -> u16 {
    let pick_speed = match item {
        Some(Item::StonePick) => 4,
        _ => 0,
    };
    let axe_speed = match item {
        Some(Item::CrudeStoneTool) => 2,
        Some(Item::StoneAxe) => 4,
        _ => 1,
    };
    let shovel_speed = match item {
        Some(Item::StoneShovel) => 4,
        _ => 1,
    };
    match state {
        STONE if pick_speed == 0 => 45,
        COBBLESTONE | ANDESITE | TUFF | COAL_ORE | FURNACE | MODULE_SMELTER if pick_speed == 0 => 1,
        IRON_ORE | NATIVE_COPPER_ORE if item != Some(Item::StonePick) => 1,
        MORTARED_BRICKS | ROUGH_MASONRY | LIMESTONE if pick_speed == 0 => 1,
        STONE | COBBLESTONE | ANDESITE | TUFF => 45_u16.div_ceil(pick_speed),
        IRON_ORE | COAL_ORE | NATIVE_COPPER_ORE => 90_u16.div_ceil(pick_speed),
        MORTARED_BRICKS => 105_u16.div_ceil(pick_speed),
        ROUGH_MASONRY => 60_u16.div_ceil(pick_speed),
        LIMESTONE => 66_u16.div_ceil(pick_speed),
        FURNACE | MODULE_SMELTER => 105_u16.div_ceil(pick_speed),
        state if log_item(state).is_some() => 60_u16.div_ceil(axe_speed),
        state
            if livestock_fixture(state).is_some()
                || is_butcher_rack(state)
                || crate::shelter::is_part(state) =>
        {
            45_u16.div_ceil(axe_speed)
        }
        PLANKS
        | BIRCH_PLANKS
        | SPRUCE_LUMBER
        | POPLAR_LUMBER
        | ACACIA_LUMBER
        | WOOD_SLAB
        | CRAFTING_TABLE
        | FARM_TABLE
        | BARREL
        | WOODEN_BOX
        | GRAIN_CABINET..=GRAIN_CABINET_WEST
        | ADVANCED_WORKBENCH..=ADVANCED_WORKBENCH_WEST
        | WOODEN_WATERWHEEL..=WOOD_TIMBER_MACHINE_PART_WEST
        | WIDE_WATER_PIPE..=WOODEN_DAM_GATE_WEST
        | DAM_OUTLET..=WOODEN_WATER_MERGER_WEST
        | SIEVE_FRAME
        | SIEVE
        | CHICKEN_NEST
        | CHICKEN_NEST_WITH_EGG => 45_u16.div_ceil(axe_speed),
        DIRT
        | GRASS
        | FARMLAND
        | FARMLAND_DAMP..=DEGRADED_FARMLAND_MAX
        | SAND
        | SALTY_SAND
        | COARSE_DIRT
        | PODZOL
        | MUD
        | GRAVEL
        | CLAY
        | SNOW_BLOCK => 15_u16.div_ceil(shovel_speed),
        _ if is_leaves(state) && item == Some(Item::Hoe) => 2,
        FROSTED_GLASS => 6,
        _ if is_leaves(state) => 6,
        STONE_BOUND_CHEST | HOPPER => 45,
        _ => 1,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemCategory {
    Terrain,
    Plant,
    Seed,
    Produce,
    Material,
    Building,
    Tool,
    Armor,
    Food,
    Drink,
    Container,
    Workstation,
    Mechanism,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct ItemDefinition {
    pub id: &'static str,
    pub category: ItemCategory,
    pub name: &'static str,
    pub max_stack: u16,
}

macro_rules! items {
    ($($(#[$attribute:meta])* $item:ident => ($id:literal, $category:ident),)+) => {
        #[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Item {
            $($(#[$attribute])* $item,)+
        }

        impl Item {
            pub const ALL: &'static [Self] = &[$(Self::$item,)+];

            pub const fn id(self) -> &'static str {
                match self {
                    $(Self::$item => $id,)+
                }
            }

            pub const fn category(self) -> ItemCategory {
                match self {
                    $(Self::$item => ItemCategory::$category,)+
                }
            }
        }
    };
}

items! {
    Stone => ("minecraft:stone", Terrain),
    Dirt => ("minecraft:dirt", Terrain),
    Log => ("minecraft:oak_log", Material),
    Stick => ("minecraft:stick", Material),
    Coal => ("minecraft:coal", Material),
    IronOre => ("minecraft:iron_ore", Material),
    // Recover the iron ingredient from retired water-source stacks in old saves.
    #[serde(alias = "spring")]
    Iron => ("minecraft:iron_ingot", Material),
    Furnace => ("minecraft:furnace", Workstation),
    StonePick => ("minecraft:stone_pickaxe", Tool),
    StoneAxe => ("minecraft:stone_axe", Tool),
    StoneShovel => ("minecraft:stone_shovel", Tool),
    WorkHelmet => ("sandbox:work_helmet", Armor),
    WorkCoat => ("sandbox:work_coat", Armor),
    WorkLeggings => ("sandbox:work_leggings", Armor),
    WorkBoots => ("sandbox:work_boots", Armor),
    Hoe => ("sandbox:stone_hoe", Tool),
    Seeds => ("sandbox:seeds", Seed),
    Wheat => ("minecraft:wheat", Produce),
    Bread => ("minecraft:bread", Food),
    Sand => ("minecraft:sand", Terrain),
    StoneBoundChest => ("sandbox:stone_bound_chest", Container),
    WoodenBox => ("sandbox:wooden_box", Container),
    SignalSwitch => ("sandbox:signal_switch", Mechanism),
    SignalWire => ("sandbox:signal_wire", Mechanism),
    Actuator => ("sandbox:actuator", Mechanism),
    Cup => ("sandbox:wooden_cup", Container),
    WaterCup => ("sandbox:raw_water_cup", Drink),
    Porridge => ("sandbox:wheat_porridge", Food),
    Hopper => ("minecraft:hopper", Mechanism),
    #[serde(alias = "lava_source")]
    LavaBucket => ("minecraft:lava_bucket", Container),
    Cobblestone => ("minecraft:cobblestone", Building),
    Igniter => ("minecraft:flint_and_steel", Tool),
    GrassBlock => ("minecraft:grass_block", Terrain),
    Leaves => ("minecraft:oak_leaves", Plant),
    Obsidian => ("minecraft:obsidian", Terrain),
    CoarseDirt => ("minecraft:coarse_dirt", Terrain),
    Podzol => ("minecraft:podzol", Terrain),
    Mud => ("minecraft:mud", Terrain),
    Gravel => ("minecraft:gravel", Terrain),
    ShortGrass => ("minecraft:short_grass", Plant),
    Fern => ("minecraft:fern", Plant),
    Bush => ("minecraft:bush", Plant),
    WoodSlab => ("minecraft:oak_slab", Building),
    CoalBlock => ("minecraft:coal_block", Material),
    IronBlock => ("minecraft:iron_block", Material),
    CopperBlock => ("minecraft:copper_block", Material),
    GoldBlock => ("minecraft:gold_block", Material),
    DiamondBlock => ("minecraft:diamond_block", Material),
    Glass => ("minecraft:glass", Building),
    TintedGlass => ("minecraft:tinted_glass", Building),
    Clay => ("minecraft:clay", Terrain),
    GlassPane => ("minecraft:glass_pane", Building),
    CraftingTable => ("minecraft:crafting_table", Workstation),
    Barrel => ("minecraft:barrel", Container),
    Sponge => ("minecraft:sponge", Plant),
    WetSponge => ("minecraft:wet_sponge", Plant),
    Seagrass => ("minecraft:seagrass", Plant),
    SeaPickle => ("minecraft:sea_pickle", Plant),
    Snow => ("minecraft:snow", Terrain),
    Ice => ("minecraft:ice", Terrain),
    SnowBlock => ("minecraft:snow_block", Terrain),
    Torch => ("minecraft:torch", Building),
    Charcoal => ("minecraft:charcoal", Material),
    CopperIngot => ("minecraft:copper_ingot", Material),
    GoldIngot => ("minecraft:gold_ingot", Material),
    Flint => ("minecraft:flint", Material),
    ClayBall => ("minecraft:clay_ball", Material),
    Paper => ("minecraft:paper", Material),
    Book => ("minecraft:book", Tool),
    Bowl => ("minecraft:bowl", Container),
    GlassBottle => ("minecraft:glass_bottle", Container),
    Bucket => ("minecraft:bucket", Container),
    WaterBucket => ("minecraft:water_bucket", Container),
    Snowball => ("minecraft:snowball", Terrain),
    Compass => ("minecraft:compass", Tool),
    Bedrock => ("minecraft:bedrock", Terrain),
    Farmland => ("minecraft:farmland", Terrain),
    BirchLog => ("minecraft:birch_log", Material),
    Lumber => ("sandbox:lumber", Material),
    BirchSapling => ("minecraft:birch_sapling", Plant),
    Dandelion => ("minecraft:dandelion", Plant),
    OakSapling => ("minecraft:oak_sapling", Plant),
    SpruceSapling => ("minecraft:spruce_sapling", Plant),
    PoplarSapling => ("sandbox:poplar_sapling", Plant),
    AppleSapling => ("sandbox:apple_sapling", Plant),
    AcaciaSapling => ("minecraft:acacia_sapling", Plant),
    Poppy => ("minecraft:poppy", Plant),
    Daisy => ("minecraft:oxeye_daisy", Plant),
    Cornflower => ("minecraft:cornflower", Plant),
    Iris => ("sandbox:iris", Plant),
    Gentian => ("sandbox:gentian", Plant),
    Potato => ("minecraft:potato", Produce),
    Soybean => ("sandbox:soybean", Produce),
    Cabbage => ("sandbox:cabbage", Produce),
    SoyPorridge => ("sandbox:soy_porridge", Food),
    Beef => ("minecraft:beef", Food),
    CookedBeef => ("minecraft:cooked_beef", Food),
    RawBeefSteak => ("sandbox:raw_beef_steak", Food),
    RoastedBeefSteak => ("sandbox:roasted_beef_steak", Food),
    Mutton => ("minecraft:mutton", Food),
    Pork => ("minecraft:porkchop", Food),
    CookedPork => ("minecraft:cooked_porkchop", Food),
    RawChicken => ("minecraft:chicken", Food),
    CookedChicken => ("minecraft:cooked_chicken", Food),
    Fish => ("sandbox:freshwater_fish", Food),
    Egg => ("minecraft:egg", Food),
    MilkCup => ("sandbox:milk_cup", Drink),
    FreshCheese => ("sandbox:fresh_cheese", Food),
    Wool => ("sandbox:wool", Material),
    FishStew => ("sandbox:fish_stew", Food),
    Apple => ("minecraft:apple", Produce),
    Shears => ("minecraft:shears", Tool),
    Rice => ("sandbox:rice", Produce),
    Bean => ("sandbox:bean", Produce),
    Carrot => ("sandbox:carrot", Produce),
    Tomato => ("sandbox:tomato", Produce),
    Cucumber => ("sandbox:cucumber", Produce),
    Onion => ("sandbox:onion", Produce),
    Strawberry => ("sandbox:strawberry", Produce),
    Watermelon => ("sandbox:watermelon", Produce),
    Peanut => ("sandbox:peanut", Produce),
    WhiteMushroom => ("sandbox:white_mushroom", Produce),
    Kelp => ("sandbox:kelp", Produce),
    RicePorridge => ("sandbox:rice_porridge", Food),
    GrassFiber => ("sandbox:grass_fiber", Material),
    GrassCord => ("sandbox:grass_cord", Material),
    Pebble => ("sandbox:pebble", Material),
    T0Leaf => ("sandbox:t0_leaf", Material),
    Bark => ("sandbox:bark", Material),
    DryGrass => ("sandbox:dry_grass", Material),
    CrudeStoneTool => ("sandbox:crude_stone_tool", Tool),
    StoneKnife => ("sandbox:stone_knife", Tool),
    StrippedLog => ("sandbox:stripped_oak", Material),
    StrippedBirchLog => ("sandbox:stripped_birch", Material),
    CompressedBiscuit => ("sandbox:compressed_biscuit", Food),
    WetAdobe => ("sandbox:wet_adobe", Building),
    KilnCore => ("sandbox:kiln_core", Workstation),
    WetJar => ("sandbox:wet_jar", Container),
    WetPot => ("sandbox:wet_pot", Container),
    DryJar => ("sandbox:dry_jar", Container),
    DryPot => ("sandbox:dry_pot", Container),
    WetLargeGrainJar => ("sandbox:wet_large_grain_jar", Container),
    DryLargeGrainJar => ("sandbox:dry_large_grain_jar", Container),
    LargeGrainJar => ("sandbox:large_grain_jar", Container),
    FireDrill => ("sandbox:fire_drill", Tool),
    FiredAdobe => ("sandbox:fired_adobe", Building),
    CeramicJar => ("sandbox:clay_jar", Container),
    CeramicPot => ("sandbox:ceramic_pot", Workstation),
    CookingRack => ("sandbox:cooking_rack", Workstation),
    BoiledWaterCup => ("sandbox:boiled_water_cup", Drink),
    BakedPotato => ("sandbox:baked_potato", Food),
    RoastedFish => ("sandbox:roasted_fish", Food),
    RoastedEgg => ("sandbox:roasted_egg", Food),
    RoastedMutton => ("sandbox:roasted_mutton", Food),
    StrawBed => ("sandbox:straw_bed", Workstation),
    WetBrick => ("sandbox:wet_brick", Building),
    DryBrick => ("sandbox:dry_brick", Building),
    FiredBrick => ("sandbox:fired_brick", Building),
    CrushedCeramic => ("sandbox:crushed_ceramic", Material),
    RefractoryBrick => ("sandbox:refractory_brick", Building),
    FarmTable => ("sandbox:farm_table", Workstation),
    Leather => ("minecraft:leather", Material),
    SeedBag => ("sandbox:seed_bag", Container),
    MealBox => ("sandbox:meal_box", Container),
    GrainSack => ("sandbox:grain_sack", Container),
    CottonBackpack => ("sandbox:cotton_backpack", Container),
    FruitPlate => ("sandbox:fruit_plate", Food),
    StoneFishingSpear => ("sandbox:stone_fishing_spear", Tool),
    CuttingBoard => ("sandbox:cutting_board", Workstation),
    FishMeat => ("sandbox:fish_fillet", Food),
    RoastedFishFillet => ("sandbox:roasted_fish_fillet", Food),
    BoneInMutton => ("sandbox:bone_in_mutton", Food),
    RoastedBoneInMutton => ("sandbox:roasted_bone_in_mutton", Food),
    BoneBlank => ("sandbox:bone_blank", Material),
    WoodFence => ("sandbox:wood_fence", Building),
    FenceGate => ("sandbox:fence_gate", Building),
    StoneHammer => ("sandbox:stone_hammer", Tool),
    StoneChisel => ("sandbox:stone_chisel", Tool),
    LeatherStrip => ("sandbox:leather_strip", Material),
    LeatherMesh => ("sandbox:leather_mesh", Material),
    SieveFrame => ("sandbox:sieve_frame", Workstation),
    SievedSand => ("sandbox:sieved_sand", Material),
    SievedClay => ("sandbox:sieved_clay", Material),
    StoneWaymarker => ("sandbox:stone_waymarker", Building),
    StoneMortar => ("sandbox:stone_mortar", Workstation),
    CoarseFlour => ("sandbox:coarse_flour", Material),
    FlourScreen => ("sandbox:flour_screen", Tool),
    FineFlour => ("sandbox:fine_flour", Material),
    WheatBran => ("sandbox:wheat_bran", Material),
    SoySlurry => ("sandbox:soy_slurry", Material),
    PotatoSlurry => ("sandbox:potato_slurry", Material),
    SoyPulp => ("sandbox:soy_pulp", Material),
    PotatoPulp => ("sandbox:potato_pulp", Material),
    Flatbread => ("sandbox:flatbread", Food),
    EmergencyRation => ("sandbox:emergency_ration", Food),
    ButcherKnife => ("sandbox:butcher_knife", Tool),
    CowCarcass => ("sandbox:cow_carcass", Material),
    SheepCarcass => ("sandbox:sheep_carcass", Material),
    PigCarcass => ("sandbox:pig_carcass", Material),
    ChickenCarcass => ("sandbox:chicken_carcass", Material),
    ButcherRack => ("sandbox:butcher_rack", Workstation),
    WoodenBucket => ("sandbox:wooden_bucket", Container),
    HayBundle => ("sandbox:hay_bundle", Material),
    FeedTrough => ("sandbox:feed_trough", Workstation),
    WaterTrough => ("sandbox:water_trough", Workstation),
    ChickenNest => ("sandbox:chicken_nest", Workstation),
    FoldingShelter => ("sandbox:folding_shelter", Building),
    WorkshopShelter => ("sandbox:workshop_shelter", Building),
    PavingBrick => ("sandbox:paving_brick", Building),
    IrrigationBrick => ("sandbox:irrigation_brick", Building),
    Limestone => ("sandbox:limestone", Material),
    NativeCopper => ("sandbox:native_copper", Material),
    Quicklime => ("sandbox:quicklime", Material),
    SlakedLime => ("sandbox:slaked_lime", Material),
    LimeMortar => ("sandbox:lime_mortar", Material),
    MortaredBricks => ("sandbox:mortared_bricks", Building),
    CastingCrucible => ("sandbox:casting_crucible", Material),
    ChargedCrucible => ("sandbox:charged_crucible", Material),
    CopperToolTip => ("sandbox:copper_tool_tip", Material),
    CopperChisel => ("sandbox:copper_chisel", Tool),
    ClayOilLamp => ("sandbox:clay_oil_lamp", Building),
    RawAnimalFat => ("sandbox:raw_animal_fat", Material),
    RenderedAnimalOil => ("sandbox:rendered_animal_oil", Material),
    GrainCabinet => ("sandbox:grain_cabinet", Container),
    AdvancedWorkbench => ("sandbox:advanced_workbench", Workstation),
    WoodenWaterwheel => ("sandbox:wooden_waterwheel", Workstation),
    ShortAxle => ("sandbox:short_axle", Building),
    WoodenElbow => ("sandbox:wooden_elbow", Mechanism),
    WoodenSplitter => ("sandbox:wooden_splitter", Mechanism),
    WoodenClutch => ("sandbox:wooden_clutch", Mechanism),
    WaterMill => ("sandbox:water_mill", Workstation),
    WoodenWaterTank => ("sandbox:wooden_water_tank", Container),
    WoodenFlume => ("sandbox:wooden_flume", Building),
    WoodenWaterPipe => ("sandbox:wooden_water_pipe", Building),
    WoodenWaterValve => ("sandbox:wooden_water_valve", Workstation),
    WoodenSprinkler => ("sandbox:wooden_sprinkler", Workstation),
    WaterwheelBuckets => ("sandbox:waterwheel_buckets", Material),
    WoodenWheelHub => ("sandbox:wooden_wheel_hub", Material),
    WoodenWheel => ("sandbox:wooden_wheel", Material),
    WoodenCartFrame => ("sandbox:wooden_cart_frame", Material),
    WoodenCart => ("sandbox:wooden_cart", Workstation),
    WoodenBellows => ("sandbox:wooden_bellows", Workstation),
    BrickOven => ("sandbox:brick_oven", Workstation),
    WheatDough => ("sandbox:wheat_dough", Material),
    StrawberryPastryDough => ("sandbox:strawberry_pastry_dough", Material),
    StrawberryPastry => ("sandbox:strawberry_pastry", Food),
    WoodTimberMachine => ("sandbox:wood_timber_machine", Workstation),
    CottonBoll => ("sandbox:cotton_boll", Produce),
    CottonLint => ("sandbox:cotton_lint", Material),
    SugarCane => ("sandbox:sugar_cane", Plant),
    WideWoodenWaterPipe => ("sandbox:wide_wooden_water_pipe", Building),
    WoodenWaterJunction => ("sandbox:wooden_water_junction", Workstation),
    WoodenDamGate => ("sandbox:wooden_dam_gate", Workstation),
    MasonryBundle => ("sandbox:masonry_bundle", Building),
 DamOutlet => ("sandbox:dam_outlet", Workstation),
 WoodenWaterMerger => ("sandbox:wooden_water_merger", Workstation),
    StoneScythe => ("sandbox:stone_scythe", Tool),
    BrickCharcoalPit => ("sandbox:brick_charcoal_pit", Workstation),
    StoneStove => ("sandbox:stone_stove", Workstation),
    Waterskin => ("sandbox:waterskin", Container),
    WheatSheaf => ("sandbox:wheat_sheaf", Produce),
    MixedSeedBatch => ("sandbox:mixed_seed_batch", Produce),
    ChaffedWheat => ("sandbox:chaffed_wheat", Produce),
    WheatChaff => ("sandbox:wheat_chaff", Material),
    SeedWinnower => ("sandbox:seed_winnower", Workstation),
    LongStraw => ("sandbox:long_straw", Material),
    WaterThresher => ("sandbox:water_thresher", Workstation),
    LargeKilnCore => ("sandbox:large_kiln_core", Workstation),
    FieldHeater => ("sandbox:field_heater", Workstation),
    KitchenTable => ("sandbox:kitchen_table", Workstation),
    HomestyleMeal => ("sandbox:homestyle_meal", Food),
    CompostBin => ("sandbox:compost_bin", Workstation),
    RawCompost => ("sandbox:raw_compost", Material),
    WaterMixer => ("sandbox:water_mixer", Workstation),
    FertilizerVat => ("sandbox:fertilizer_vat", Container),
    DryingRack => ("sandbox:drying_rack", Workstation),
    CellarShelf => ("sandbox:cellar_shelf", Container),
    DriedVegetables => ("sandbox:dried_vegetables", Food),
    BrickMold => ("sandbox:brick_mold", Workstation),
    BrickMud => ("sandbox:brick_mud", Material),
    BrickDryerCore => ("sandbox:brick_dryer_core", Workstation),
    BreedingTable => ("sandbox:breeding_table", Workstation),
    FiberPaper => ("sandbox:paper", Material),
    WritingStylus => ("sandbox:writing_stylus", Tool),
    PaperAndPen => ("sandbox:paper_and_pen", Tool),
    HandSpindle => ("sandbox:hand_spindle", Tool),
    CottonThread => ("sandbox:cotton_thread", Material),
    CottonCloth => ("sandbox:cotton_cloth", Material),
    FilterCloth => ("sandbox:filter_cloth", Tool),
    WoodenLoom => ("sandbox:wooden_loom", Workstation),
    WoodenPress => ("sandbox:wooden_press", Workstation),
    CaneJuiceCup => ("sandbox:cane_juice_cup", Material),
    PeanutOil => ("sandbox:peanut_oil", Material),
    PeanutOilCake => ("sandbox:peanut_oil_cake", Material),
    CaneFiber => ("sandbox:cane_fiber", Material),
    RawSugar => ("sandbox:raw_sugar", Material),
    SugaredStrawberries => ("sandbox:sugared_strawberries", Food),
    GrainPotatoDough => ("sandbox:grain_potato_dough", Material),
    GrainPotatoCrisp => ("sandbox:grain_potato_crisp", Food),
    GrainPotatoFlour => ("sandbox:grain_potato_flour", Material),
    BoiledMixedBeans => ("sandbox:boiled_mixed_beans", Food),
    CrispMixedBeans => ("sandbox:crisp_mixed_beans", Food),
    CookedBeanFlour => ("sandbox:cooked_bean_flour", Material),
    VegetableMushroomMix => ("sandbox:vegetable_mushroom_mix", Material),
    DriedVegetableMushrooms => ("sandbox:dried_vegetable_mushrooms", Food),
    VegetableMushroomFlour => ("sandbox:vegetable_mushroom_flour", Material),
    ConcentratedFruitPaste => ("sandbox:concentrated_fruit_paste", Material),
    RationDough => ("sandbox:ration_dough", Material),
    BakedRation => ("sandbox:baked_ration", Material),
    GrainPotatoMash => ("sandbox:grain_potato_mash", Food),
    SweetBeanMash => ("sandbox:sweet_bean_mash", Food),
    VegetableMushroomSoup => ("sandbox:vegetable_mushroom_soup", Food),
    FishVegetableSoup => ("sandbox:fish_vegetable_soup", Food),
    BeanFlatbreadDough => ("sandbox:bean_flatbread_dough", Material),
    BeanFlatbread => ("sandbox:bean_flatbread", Food),
    VegetableCrispDough => ("sandbox:vegetable_crisp_dough", Material),
    VegetableCrisp => ("sandbox:vegetable_crisp", Food),
    JamBread => ("sandbox:jam_bread", Food),
    JamFreshCheese => ("sandbox:jam_fresh_cheese", Food),
    Manure => ("sandbox:manure", Material),
    ManureTray => ("sandbox:manure_tray", Workstation),
    WoolYarn => ("sandbox:wool_yarn", Material),
    WoolCloth => ("sandbox:wool_cloth", Material),
    WoolCoat => ("sandbox:wool_coat", Armor),
    DriedHide => ("sandbox:dried_hide", Material),
    WetTannedHide => ("sandbox:wet_tanned_hide", Material),
    TannedLeather => ("sandbox:tanned_leather", Material),
    DurableWaterskin => ("sandbox:durable_waterskin", Container),
    TanningVat => ("sandbox:tanning_vat", Workstation),
    SpruceLog => ("sandbox:spruce_log", Material),
    PoplarLog => ("sandbox:poplar_log", Material),
    AcaciaLog => ("sandbox:acacia_log", Material),
    StrippedSpruceLog => ("sandbox:stripped_spruce", Material),
    StrippedPoplarLog => ("sandbox:stripped_poplar", Material),
    StrippedAcaciaLog => ("sandbox:stripped_acacia", Material),
    TreeCutting => ("sandbox:tree_cutting", Plant),
    RootWaterOutlet => ("sandbox:root_water_outlet", Workstation),
    CottonseedOil => ("sandbox:cottonseed_oil", Material),
    RoughMasonry => ("sandbox:rough_masonry", Building),
    SaltySand => ("sandbox:salty_sand", Building),
    CoarseSalt => ("sandbox:coarse_salt", Material),
    FineSalt => ("sandbox:fine_salt", Material),
    RottenFood => ("sandbox:rotten_food", Material),
    SaltedPork => ("sandbox:salted_pork", Food),
    PickledCabbage => ("sandbox:pickled_cabbage", Food),
    BeefSoup => ("sandbox:beef_soup", Food),
    MuttonSoup => ("sandbox:mutton_soup", Food),
    PorkSoup => ("sandbox:pork_soup", Food),
    ChickenSoup => ("sandbox:chicken_soup", Food),
    CookedRice => ("sandbox:cooked_rice", Food),
    RawPorkChop => ("sandbox:raw_pork_chop", Material),
    ChickenPieces => ("sandbox:chicken_pieces", Material),
    RoastedPorkChop => ("sandbox:roasted_pork_chop", Food),
    RoastedChickenPieces => ("sandbox:roasted_chicken_pieces", Food),
    RoastedMeat => ("sandbox:roasted_meat", Food),
    MeatSoup => ("sandbox:meat_soup", Food),
    FishSoup => ("sandbox:fish_soup", Food),
    DriedFruit => ("sandbox:dried_fruit", Food),
    MixedBeanPrep => ("sandbox:mixed_bean_prep", Material),
    GrainBeanBowl => ("sandbox:grain_bean_bowl", Food),
    MeatWrap => ("sandbox:meat_wrap", Food),
    Potstickers => ("sandbox:potstickers", Food),
    WhiteCutChicken => ("sandbox:white_cut_chicken", Food),
    BeefPotatoStew => ("sandbox:beef_potato_stew", Food),
    FreshFishPorridge => ("sandbox:fresh_fish_porridge", Food),
    MashedPotatoes => ("sandbox:mashed_potatoes", Food),
    SeasonalFruitPlate => ("sandbox:seasonal_fruit_plate", Food),
    CucumberSalad => ("sandbox:cucumber_salad", Food),
    BoiledEgg => ("sandbox:boiled_egg", Food),
    SteamedEgg => ("sandbox:steamed_egg", Food),
    MushroomSoup => ("sandbox:mushroom_soup", Food),
    HainanChickenRice => ("sandbox:hainan_chicken_rice", Food),
    SushiPlatter => ("sandbox:sushi_platter", Food),
    Burger => ("sandbox:burger", Food),
    WetDinnerPlate => ("sandbox:wet_dinner_plate", Material),
    DryDinnerPlate => ("sandbox:dry_dinner_plate", Material),
    WetBakingTray => ("sandbox:wet_baking_tray", Material),
    DryBakingTray => ("sandbox:dry_baking_tray", Material),
    WetRamekin => ("sandbox:wet_ramekin", Material),
    DryRamekin => ("sandbox:dry_ramekin", Material),
    DinnerPlate => ("sandbox:dinner_plate", Container),
    BakingTray => ("sandbox:baking_tray", Container),
    Ramekin => ("sandbox:ramekin", Container),
    KitchenCookbook => ("sandbox:kitchen_cookbook", Tool),
    KitchenFryingPan => ("sandbox:kitchen_frying_pan", Material),
    KitchenSkewers => ("sandbox:kitchen_skewers", Material),
    DirectDough => ("sandbox:direct_dough", Material),
    HalfRisenDough => ("sandbox:half_risen_dough", Material),
    RisenDough => ("sandbox:risen_dough", Material),
    YeastStarter => ("sandbox:yeast_starter", Material),
    BrewStarter => ("sandbox:brew_starter", Material),
    RiceWine => ("sandbox:rice_wine", Material),
    LightRiceVinegar => ("sandbox:light_rice_vinegar", Material),
    AgedRiceVinegar => ("sandbox:aged_rice_vinegar", Material),
    SoySauce => ("sandbox:soy_sauce", Material),
    SoyBeanPaste => ("sandbox:soy_bean_paste", Material),
    SpringOnion => ("sandbox:spring_onion", Produce),
    Ginger => ("sandbox:ginger", Produce),
    Garlic => ("sandbox:garlic", Produce),
    Chili => ("sandbox:chili", Produce),
    Cumin => ("sandbox:cumin", Produce),
    SichuanPepper => ("sandbox:sichuan_pepper", Produce),
    StarAnise => ("sandbox:star_anise", Produce),
    DriedGinger => ("sandbox:dried_ginger", Material),
    DriedChili => ("sandbox:dried_chili", Material),
    TenderBeanPod => ("sandbox:tender_bean_pod", Produce),
    ChickenLeg => ("sandbox:chicken_leg", Material),
    MincedBeef => ("sandbox:minced_beef", Material),
    MincedPork => ("sandbox:minced_pork", Material),
    PorkRibs => ("sandbox:pork_ribs", Material),
    BeefPatty => ("sandbox:beef_patty", Material),
    ChickenStock => ("sandbox:chicken_stock", Material),
    BeefStock => ("sandbox:beef_stock", Material),
    PorkStock => ("sandbox:pork_stock", Material),
    MuttonStock => ("sandbox:mutton_stock", Material),
    StockJelly => ("sandbox:stock_jelly", Material),
    CookedHam => ("sandbox:cooked_ham", Food),
    AgedCheese => ("sandbox:aged_cheese", Food),
    Nigari => ("sandbox:nigari", Material),
    TofuCurds => ("sandbox:tofu_curds", Material),
    Tofu => ("sandbox:tofu", Food),
    CenturyEgg => ("sandbox:century_egg", Food),
    FermentedCabbage => ("sandbox:fermented_cabbage", Food),
    PotatoStarch => ("sandbox:potato_starch", Material),
    TomatoSauce => ("sandbox:tomato_sauce", Material),
    BurgerSauce => ("sandbox:burger_sauce", Material),
    ScallionOil => ("sandbox:scallion_oil", Material),
    ChiliOil => ("sandbox:chili_oil", Material),
    CurryPowder => ("sandbox:curry_powder", Material),
    BreadCrumbs => ("sandbox:bread_crumbs", Material),
    HandmadeNoodles => ("sandbox:handmade_noodles", Material),
    KitchenCounter => ("sandbox:kitchen_counter", Workstation),
    KitchenCounterDrawer => ("sandbox:kitchen_counter_drawer", Workstation),
    KitchenCabinet => ("sandbox:kitchen_cabinet", Workstation),
    KitchenBoilingPot => ("sandbox:kitchen_boiling_pot", Material),
    KitchenStove => ("sandbox:kitchen_grill_stove", Workstation),
    KitchenOven => ("sandbox:kitchen_oven", Workstation),
    KitchenPrepBoard => ("sandbox:kitchen_prep_board", Workstation),
    KitchenMixingBowl => ("sandbox:kitchen_mixing_bowl", Workstation),
    KitchenRollingBoard => ("sandbox:kitchen_rolling_board", Workstation),
    KitchenSteamer => ("sandbox:kitchen_steamer", Workstation),
    KitchenSpiceRack => ("sandbox:kitchen_spice_rack", Workstation),
    KitchenDishRack => ("sandbox:kitchen_dish_rack", Workstation),
    KitchenToolRack => ("sandbox:kitchen_tool_rack", Workstation),
    KitchenCombinedRack => ("sandbox:kitchen_combined_rack", Workstation),
    KitchenFermenter => ("sandbox:kitchen_fermenter", Workstation),
    KitchenBrewery => ("sandbox:kitchen_brewery", Workstation),
    KitchenAgingRack => ("sandbox:kitchen_aging_rack", Workstation),
    KitchenTofuPress => ("sandbox:kitchen_tofu_press", Workstation),
    KitchenDiningTable => ("sandbox:kitchen_dining_table", Workstation),
    EightTreasureCongee => ("sandbox:eight_treasure_congee", Food),
    SweetSourRibs => ("sandbox:sweet_sour_ribs", Food),
    PanFriedBuns => ("sandbox:pan_fried_buns", Food),
    CenturyEggTofu => ("sandbox:century_egg_tofu", Food),
    LanzhouBeefNoodles => ("sandbox:lanzhou_beef_noodles", Food),
    CenturyEggPorkCongee => ("sandbox:century_egg_pork_congee", Food),
    ClaypotRice => ("sandbox:claypot_rice", Food),
    YellowBraisedChicken => ("sandbox:yellow_braised_chicken", Food),
    TomatoBeefBrisket => ("sandbox:tomato_beef_brisket", Food),
    RedBraisedPork => ("sandbox:red_braised_pork", Food),
    PickledCabbageFish => ("sandbox:pickled_cabbage_fish", Food),
    SteamedFish => ("sandbox:steamed_fish", Food),
    CaramelPudding => ("sandbox:caramel_pudding", Food),
    HomestyleTofu => ("sandbox:homestyle_tofu", Food),
    TofuSoup => ("sandbox:tofu_soup", Food),
    BeefCurryRice => ("sandbox:beef_curry_rice", Food),
    CuminLamb => ("sandbox:cumin_lamb", Food),
    SweetSourFish => ("sandbox:sweet_sour_fish", Food),
    ApplePie => ("sandbox:apple_pie", Food),
    Cheesecake => ("sandbox:cheesecake", Food),
    FruitCake => ("sandbox:fruit_cake", Food),
    ShepherdsPie => ("sandbox:shepherds_pie", Food),
    Pizza => ("sandbox:pizza", Food),
    SoupDumplings => ("sandbox:soup_dumplings", Food),
    ScallionPancake => ("sandbox:scallion_pancake", Food),
    DanDanNoodles => ("sandbox:dan_dan_noodles", Food),
    ZhajiangNoodles => ("sandbox:zhajiang_noodles", Food),
    OilSplashedNoodles => ("sandbox:oil_splashed_noodles", Food),
    LeanPork => ("sandbox:lean_pork", Material),
    PorkBelly => ("sandbox:pork_belly", Material),
    BeefBrisket => ("sandbox:beef_brisket", Material),
    CleanedWholeFish => ("sandbox:cleaned_whole_fish", Material),
    GlassCup => ("sandbox:glass_cup", Container),
    GlassRawWater => ("sandbox:glass_raw_water", Drink),
    GlassBoiledWater => ("sandbox:glass_boiled_water", Drink),
    GlassMilk => ("sandbox:glass_milk", Drink),
    PlantAsh => ("sandbox:plant_ash", Material),
    GlassCharge => ("sandbox:glass_charge", Material),
    WetCupMold => ("sandbox:wet_cup_mold", Material),
    DryCupMold => ("sandbox:dry_cup_mold", Material),
    FiredCupMold => ("sandbox:fired_cup_mold", Material),
    WetBottleMold => ("sandbox:wet_bottle_mold", Material),
    DryBottleMold => ("sandbox:dry_bottle_mold", Material),
    FiredBottleMold => ("sandbox:fired_bottle_mold", Material),
    BottledSoySauce => ("sandbox:bottled_soy_sauce", Material),
    BottledLightVinegar => ("sandbox:bottled_light_vinegar", Material),
    BottledAgedVinegar => ("sandbox:bottled_aged_vinegar", Material),
    BottledRiceWine => ("sandbox:bottled_rice_wine", Material),
    BottledPeanutOil => ("sandbox:bottled_peanut_oil", Material),
    BottledAnimalOil => ("sandbox:bottled_animal_oil", Material),
}

impl Item {
    pub const fn is_retired(self) -> bool {
        matches!(
            self,
            Self::FarmTable
                | Self::StoneMortar
                | Self::Shears
                | Self::RicePorridge
                | Self::SoyPorridge
                | Self::BoiledMixedBeans
                | Self::HomestyleMeal
                | Self::FruitPlate
                | Self::GrainPotatoMash
                | Self::SweetBeanMash
                | Self::VegetableMushroomSoup
                | Self::BeanFlatbread
                | Self::VegetableCrisp
                | Self::JamFreshCheese
                | Self::BeanFlatbreadDough
                | Self::VegetableCrispDough
                | Self::RationDough
                | Self::BakedRation
                | Self::RoastedMutton
                | Self::RoastedBoneInMutton
                | Self::CookedBeef
                | Self::RoastedBeefSteak
                | Self::CookedPork
                | Self::CookedChicken
                | Self::RoastedPorkChop
                | Self::RoastedChickenPieces
                | Self::RoastedFishFillet
                | Self::BeefSoup
                | Self::MuttonSoup
                | Self::PorkSoup
                | Self::ChickenSoup
                | Self::FishStew
                | Self::FishVegetableSoup
        )
    }

    pub(crate) fn is_mining_tool(self) -> bool {
        matches!(
            self,
            Self::StonePick
                | Self::StoneAxe
                | Self::StoneShovel
                | Self::Hoe
                | Self::CrudeStoneTool
                | Self::StoneKnife
        )
    }
    pub fn is_sipped_from_bowl(self) -> bool {
        matches!(
            self,
            Self::Porridge
                | Self::MeatSoup
                | Self::FishSoup
                | Self::MushroomSoup
                | Self::FreshFishPorridge
        )
    }

    pub fn is_food(self) -> bool {
        crate::nutrition::profile(self).is_some()
    }

    /// Base hunger, saturation and hydration gained by consuming one item.
    pub fn food_recovery(self) -> Option<[u8; 3]> {
        crate::nutrition::profile(self).map(|meal| [meal.food, meal.saturation, meal.water])
    }

    /// Base protein, fat, vitamins and trace elements. Prepared stacks can vary.
    pub fn nutrients(self) -> Option<[u8; 4]> {
        crate::nutrition::profile(self).map(|meal| meal.nutrients)
    }

    pub(crate) const fn produce_line_crop(self) -> Option<CropKind> {
        match self {
            Self::Soybean => Some(CropKind::Soybean),
            Self::CottonBoll => Some(CropKind::Cotton),
            Self::SugarCane => Some(CropKind::SugarCane),
            Self::WheatSheaf | Self::MixedSeedBatch => Some(CropKind::Wheat),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Stone => "Stone",
            Self::Dirt => "Dirt",
            Self::Log => "Log",
            Self::Coal => "Coal",
            Self::IronOre => "Iron ore",
            Self::Iron => "Iron ingot",
            Self::Furnace => "Furnace",
            Self::Hoe => "Hoe",
            Self::Seeds => "Seeds",
            Self::Wheat => "Wheat",
            Self::Bread => "Bread",
            Self::Sand => "Sand",
            Self::StoneBoundChest => "Stone-bound chest",
            Self::WoodenBox => "Wooden box",
            Self::SignalSwitch => "Signal switch",
            Self::SignalWire => "Signal wire",
            Self::Actuator => "Actuator",
            Self::Cup => "Cup",
            Self::WaterCup => "Cup of raw water",
            Self::Porridge => "Wheat porridge",
            Self::RoastedMeat => "Roasted meat",
            Self::MeatSoup => "Meat soup",
            Self::FishSoup => "Fish soup",
            Self::DriedFruit => "Dried fruit",
            Self::MixedBeanPrep => "Mixed beans for baking",
            Self::GrainBeanBowl => "Grain, bean and vegetable bowl",
            Self::MeatWrap => "Meat flatbread wrap",
            Self::Potstickers => "Potstickers",
            Self::WhiteCutChicken => "White-cut chicken",
            Self::BeefPotatoStew => "Beef and potato stew",
            Self::FreshFishPorridge => "Fresh fish porridge",
            Self::MashedPotatoes => "Mashed potatoes",
            Self::SeasonalFruitPlate => "Seasonal fruit plate",
            Self::CucumberSalad => "Cucumber salad",
            Self::BoiledEgg => "Boiled egg",
            Self::SteamedEgg => "Steamed egg with scallions",
            Self::MushroomSoup => "White mushroom soup",
            Self::HainanChickenRice => "Hainanese chicken rice",
            Self::SushiPlatter => "Sushi platter",
            Self::Burger => "Burger",
            Self::EightTreasureCongee => "Eight treasure congee",
            Self::SweetSourRibs => "Sweet sour ribs",
            Self::PanFriedBuns => "Pan fried buns",
            Self::CenturyEggTofu => "Century egg tofu",
            Self::LanzhouBeefNoodles => "Lanzhou beef noodles",
            Self::CenturyEggPorkCongee => "Century egg pork congee",
            Self::ClaypotRice => "Claypot rice",
            Self::YellowBraisedChicken => "Yellow braised chicken",
            Self::TomatoBeefBrisket => "Tomato beef brisket",
            Self::RedBraisedPork => "Red braised pork",
            Self::PickledCabbageFish => "Pickled cabbage fish",
            Self::SteamedFish => "Steamed fish",
            Self::CaramelPudding => "Caramel pudding",
            Self::HomestyleTofu => "Homestyle tofu",
            Self::TofuSoup => "Tofu soup",
            Self::BeefCurryRice => "Beef curry rice",
            Self::CuminLamb => "Cumin lamb",
            Self::SweetSourFish => "Sweet sour fish",
            Self::ApplePie => "Apple pie",
            Self::Cheesecake => "Cheesecake",
            Self::FruitCake => "Fruit cake",
            Self::ShepherdsPie => "Shepherds pie",
            Self::Pizza => "Pizza",
            Self::SoupDumplings => "Soup dumplings",
            Self::ScallionPancake => "Scallion pancake",
            Self::DanDanNoodles => "Dan dan noodles",
            Self::ZhajiangNoodles => "Zhajiang noodles",
            Self::OilSplashedNoodles => "Oil splashed noodles",
            Self::LeanPork => "Lean pork",
            Self::PorkBelly => "Pork belly",
            Self::BeefBrisket => "Beef brisket",
            Self::CleanedWholeFish => "Cleaned whole fish",
            Self::WetDinnerPlate => "Wet dinner plate",
            Self::DryDinnerPlate => "Dry dinner plate",
            Self::WetBakingTray => "Wet baking tray",
            Self::DryBakingTray => "Dry baking tray",
            Self::WetRamekin => "Wet ramekin",
            Self::DryRamekin => "Dry ramekin",
            Self::DinnerPlate => "Dinner plate",
            Self::BakingTray => "Baking tray",
            Self::Ramekin => "Ramekin",
            Self::KitchenCookbook => "Cookbook",
            Self::KitchenFryingPan => "Kitchen frying pan",
            Self::KitchenSkewers => "Kitchen skewers",
            Self::DirectDough => "Direct dough",
            Self::HalfRisenDough => "Half-risen dough",
            Self::RisenDough => "Risen dough",
            Self::YeastStarter => "Yeast starter",
            Self::BrewStarter => "Rice brewing starter",
            Self::RiceWine => "Rice cooking wine",
            Self::LightRiceVinegar => "Light rice vinegar",
            Self::AgedRiceVinegar => "Aged rice vinegar",
            Self::SoySauce => "Soy sauce",
            Self::SoyBeanPaste => "Soybean paste",
            Self::SpringOnion => "Spring onion",
            Self::Ginger => "Ginger",
            Self::Garlic => "Garlic",
            Self::Chili => "Chili",
            Self::Cumin => "Cumin",
            Self::SichuanPepper => "Sichuan pepper",
            Self::StarAnise => "Star anise",
            Self::DriedGinger => "Dried ginger",
            Self::DriedChili => "Dried chili",
            Self::TenderBeanPod => "Tender bean pod",
            Self::ChickenLeg => "Chicken leg",
            Self::MincedBeef => "Minced beef",
            Self::MincedPork => "Minced pork",
            Self::PorkRibs => "Pork ribs",
            Self::BeefPatty => "Beef patty",
            Self::ChickenStock => "Chicken stock",
            Self::BeefStock => "Beef stock",
            Self::PorkStock => "Pork stock",
            Self::MuttonStock => "Mutton stock",
            Self::StockJelly => "Stock jelly",
            Self::CookedHam => "Cooked ham",
            Self::AgedCheese => "Aged cheese",
            Self::Nigari => "Nigari",
            Self::TofuCurds => "Tofu curds",
            Self::Tofu => "Tofu",
            Self::CenturyEgg => "Century egg",
            Self::FermentedCabbage => "Fermented cabbage",
            Self::PotatoStarch => "Potato starch",
            Self::TomatoSauce => "Tomato sauce",
            Self::BurgerSauce => "Burger sauce",
            Self::ScallionOil => "Scallion oil",
            Self::ChiliOil => "Chili oil",
            Self::CurryPowder => "Curry powder",
            Self::BreadCrumbs => "Bread crumbs",
            Self::HandmadeNoodles => "Handmade noodles",
            Self::KitchenCounter => "Kitchen counter",
            Self::KitchenCounterDrawer => "Kitchen counter with drawer",
            Self::KitchenCabinet => "Kitchen cabinet",
            Self::KitchenBoilingPot => "Kitchen boiling pot",
            Self::KitchenStove => "Kitchen stove",
            Self::KitchenOven => "Kitchen oven",
            Self::KitchenPrepBoard => "Kitchen preparation board",
            Self::KitchenMixingBowl => "Mixing bowl",
            Self::KitchenRollingBoard => "Rolling board",
            Self::KitchenSteamer => "Steamer basket",
            Self::KitchenSpiceRack => "Spice rack",
            Self::KitchenDishRack => "Dish rack",
            Self::KitchenToolRack => "Utensil rack",
            Self::KitchenCombinedRack => "Kitchen shelving unit",
            Self::KitchenFermenter => "Fermentation crock",
            Self::KitchenBrewery => "Brewing vat",
            Self::KitchenAgingRack => "Aging rack",
            Self::KitchenTofuPress => "Tofu press",
            Self::KitchenDiningTable => "Dining table",
            Self::Hopper => "Hopper",
            Self::LavaBucket => "Lava bucket",
            Self::Cobblestone => "Cobblestone",
            Self::Igniter => "Flint striker",
            Self::Stick => "Stick",
            Self::StonePick => "Stone pickaxe",
            Self::StoneAxe => "Stone axe",
            Self::StoneShovel => "Stone shovel",
            Self::WorkHelmet => "Work helmet",
            Self::WorkCoat => "Work coat",
            Self::WorkLeggings => "Work leggings",
            Self::WorkBoots => "Work boots",
            Self::GrassBlock => "Grass block",
            Self::Leaves => "Leaves",
            Self::Obsidian => "Obsidian",
            Self::CoarseDirt => "Coarse dirt",
            Self::Podzol => "Podzol",
            Self::Mud => "Mud",
            Self::Gravel => "Gravel",
            Self::ShortGrass => "Short grass",
            Self::Fern => "Fern",
            Self::Bush => "Bush",
            Self::WoodSlab => "Wooden slab",
            Self::CoalBlock => "Block of coal",
            Self::IronBlock => "Block of iron",
            Self::CopperBlock => "Block of copper",
            Self::GoldBlock => "Block of gold",
            Self::DiamondBlock => "Block of diamond",
            Self::Glass => "Glass",
            Self::TintedGlass => "Tinted glass",
            Self::Clay => "Clay",
            Self::GlassPane => "Glass pane",
            Self::CraftingTable => "Crafting table",
            Self::Barrel => "Barrel",
            Self::Sponge => "Sponge",
            Self::WetSponge => "Wet sponge",
            Self::Seagrass => "Seagrass",
            Self::SeaPickle => "Sea pickle",
            Self::Snow => "Snow",
            Self::Ice => "Ice",
            Self::SnowBlock => "Snow block",
            Self::Torch => "Torch",
            Self::Charcoal => "Charcoal",
            Self::CopperIngot => "Copper ingot",
            Self::GoldIngot => "Gold ingot",
            Self::Flint => "Flint",
            Self::ClayBall => "Clay ball",
            Self::Paper => "Paper",
            Self::Book => "Book",
            Self::Bowl => "Bowl",
            Self::GlassBottle => "Glass bottle",
            Self::GlassCup => "Glass cup",
            Self::GlassRawWater => "Raw water in glass",
            Self::GlassBoiledWater => "Boiled water in glass",
            Self::GlassMilk => "Milk in glass",
            Self::PlantAsh => "Plant ash",
            Self::GlassCharge => "Glass batch crucible",
            Self::WetCupMold => "Wet cup molds",
            Self::DryCupMold => "Dry cup molds",
            Self::FiredCupMold => "Fired cup molds",
            Self::WetBottleMold => "Wet bottle molds",
            Self::DryBottleMold => "Dry bottle molds",
            Self::FiredBottleMold => "Fired bottle molds",
            Self::BottledSoySauce => "Bottled soy sauce",
            Self::BottledLightVinegar => "Bottled light rice vinegar",
            Self::BottledAgedVinegar => "Bottled aged rice vinegar",
            Self::BottledRiceWine => "Bottled rice wine",
            Self::BottledPeanutOil => "Bottled peanut oil",
            Self::BottledAnimalOil => "Bottled animal oil",
            Self::Bucket => "Bucket",
            Self::WaterBucket => "Water bucket",
            Self::Snowball => "Snowball",
            Self::Compass => "Compass",
            Self::Bedrock => "Bedrock",
            Self::Farmland => "Farmland",
            Self::BirchLog => "Birch log",
            Self::SpruceLog => "Spruce log",
            Self::PoplarLog => "Poplar log",
            Self::AcaciaLog => "Acacia log",
            Self::StrippedSpruceLog => "Peeled spruce log",
            Self::StrippedPoplarLog => "Peeled poplar log",
            Self::StrippedAcaciaLog => "Peeled acacia log",
            Self::TreeCutting => "Budded tree cutting",
            Self::RootWaterOutlet => "Root watering outlet",
            Self::RoughMasonry => "Rough masonry",
            Self::SaltySand => "Salt-bearing sand",
            Self::CoarseSalt => "Coarse salt",
            Self::FineSalt => "Fine salt",
            Self::RottenFood => "Rotten food",
            Self::SaltedPork => "Salted pork",
            Self::PickledCabbage => "Pickled cabbage",
            Self::BeefSoup => "Beef soup",
            Self::MuttonSoup => "Mutton soup",
            Self::PorkSoup => "Pork soup",
            Self::ChickenSoup => "Chicken soup",
            Self::CookedRice => "Cooked rice",
            Self::RawPorkChop => "Raw pork chop",
            Self::ChickenPieces => "Raw chicken pieces",
            Self::RoastedPorkChop => "Roasted pork chop",
            Self::RoastedChickenPieces => "Roasted chicken pieces",
            Self::Lumber => "Lumber",
            Self::BirchSapling => "Birch sapling",
            Self::Dandelion => "Dandelion",
            Self::OakSapling => "Oak sapling",
            Self::SpruceSapling => "Spruce sapling",
            Self::PoplarSapling => "Poplar sapling",
            Self::AppleSapling => "Apple sapling",
            Self::AcaciaSapling => "Acacia sapling",
            Self::Poppy => "Poppy",
            Self::Daisy => "Oxeye daisy",
            Self::Cornflower => "Cornflower",
            Self::Iris => "Iris",
            Self::Gentian => "Gentian",
            Self::Potato => "Potato",
            Self::Soybean => "Soybean",
            Self::Cabbage => "Cabbage",
            Self::SoyPorridge => "Soy porridge",
            Self::Beef => "Beef",
            Self::CookedBeef => "Grilled beef",
            Self::RawBeefSteak => "Raw beef steak",
            Self::RoastedBeefSteak => "Grilled beef steak",
            Self::Mutton => "Mutton",
            Self::Pork => "Pork",
            Self::CookedPork => "Grilled pork",
            Self::RawChicken => "Chicken meat",
            Self::CookedChicken => "Grilled chicken",
            Self::Fish => "Freshwater fish",
            Self::Egg => "Egg",
            Self::MilkCup => "Cup of milk",
            Self::FreshCheese => "Fresh cheese",
            Self::Wool => "Wool",
            Self::FishStew => "Fish stew",
            Self::Apple => "Apple",
            Self::Shears => "Shears",
            Self::Rice => "Rice",
            Self::Bean => "Bean",
            Self::Carrot => "Carrot",
            Self::Tomato => "Tomato",
            Self::Cucumber => "Cucumber",
            Self::Onion => "Onion",
            Self::Strawberry => "Strawberry",
            Self::Watermelon => "Watermelon",
            Self::Peanut => "Peanut",
            Self::WhiteMushroom => "White mushroom",
            Self::Kelp => "Kelp",
            Self::RicePorridge => "Rice porridge",
            Self::GrassFiber => "Plant fiber",
            Self::GrassCord => "Cord",
            Self::Pebble => "Pebble",
            Self::T0Leaf => "Leaf",
            Self::Bark => "Bark",
            Self::DryGrass => "Dry grass",
            Self::CrudeStoneTool => "Small stone tool",
            Self::StoneKnife => "Small stone knife",
            Self::ButcherKnife => "Stone butcher knife",
            Self::CowCarcass => "Cow carcass",
            Self::SheepCarcass => "Sheep carcass",
            Self::PigCarcass => "Pig carcass",
            Self::ChickenCarcass => "Chicken carcass",
            Self::ButcherRack => "Wooden butcher rack",
            Self::WoodenBucket => "Wooden pail",
            Self::HayBundle => "Hay bundle",
            Self::FeedTrough => "Feed trough",
            Self::WaterTrough => "Water trough",
            Self::ChickenNest => "Chicken nest",
            Self::FoldingShelter => "Folding shelter",
            Self::WorkshopShelter => "Tall workshop shelter",
            Self::PavingBrick => "Paving brick",
            Self::IrrigationBrick => "Irrigation brick",
            Self::Limestone => "Limestone",
            Self::NativeCopper => "Native copper",
            Self::Quicklime => "Quicklime",
            Self::SlakedLime => "Slaked lime",
            Self::LimeMortar => "Lime mortar",
            Self::MortaredBricks => "Mortared bricks",
            Self::CastingCrucible => "Casting crucible",
            Self::ChargedCrucible => "Charged crucible",
            Self::CopperToolTip => "Copper chisel tip",
            Self::CopperChisel => "Copper chisel",
            Self::ClayOilLamp => "Clay oil lamp",
            Self::RawAnimalFat => "Raw animal fat",
            Self::RenderedAnimalOil => "Rendered animal oil",
            Self::GrainCabinet => "Grain cabinet",
            Self::AdvancedWorkbench => "Advanced workbench",
            Self::WoodenWaterwheel => "Wooden waterwheel",
            Self::ShortAxle => "Wooden shaft",
            Self::WoodenElbow => "Wooden right-angle drive",
            Self::WoodenSplitter => "Wooden splitter",
            Self::WoodenClutch => "Wooden clutch",
            Self::WaterMill => "Water mill",
            Self::WoodenWaterTank => "Wooden water tank",
            Self::WoodenFlume => "Wooden flume",
            Self::WoodenWaterPipe => "Wooden water pipe",
            Self::WoodenWaterValve => "Wooden water valve",
            Self::WoodenSprinkler => "Wooden sprinkler",
            Self::WaterwheelBuckets => "Waterwheel buckets",
            Self::WoodenWheelHub => "Wooden wheel hub",
            Self::WoodenWheel => "Wooden wheel",
            Self::WoodenCartFrame => "Wooden cart frame",
            Self::WoodenCart => "Wooden cart",
            Self::WoodenBellows => "Wooden bellows",
            Self::BrickOven => "Brick oven",
            Self::WheatDough => "Wheat dough",
            Self::StrawberryPastryDough => "Strawberry pastry dough",
            Self::StrawberryPastry => "Strawberry pastry",
            Self::WoodTimberMachine => "Water-powered timber machine",
            Self::CottonBoll => "Cotton boll",
            Self::CottonLint => "Cotton lint",
            Self::SugarCane => "Sugar cane stem",
            Self::WideWoodenWaterPipe => "Wide wooden pipe",
            Self::WoodenWaterJunction => "Wooden water junction",
            Self::WoodenDamGate => "Timber sluice gate",
            Self::MasonryBundle => "Packed masonry",
            Self::DamOutlet => "Dam outlet",
            Self::WoodenWaterMerger => "Wooden water merger",
            Self::StoneScythe => "Stone scythe",
            Self::BrickCharcoalPit => "Brick charcoal pit door",
            Self::StoneStove => "Stone stove",
            Self::Waterskin => "Waterskin",
            Self::WheatSheaf => "Wheat sheaf",
            Self::MixedSeedBatch => "Legacy wheat seeds with chaff",
            Self::ChaffedWheat => "Wheat grain with chaff",
            Self::WheatChaff => "Wheat chaff",
            Self::SeedWinnower => "Seed winnower",
            Self::LongStraw => "Long straw",
            Self::WaterThresher => "Water-powered thresher",
            Self::LargeKilnCore => "Large kiln core",
            Self::FieldHeater => "Field heater",
            Self::KitchenTable => "Kitchen table",
            Self::HomestyleMeal => "Homestyle meal",
            Self::CompostBin => "Compost bin",
            Self::RawCompost => "Raw compost",
            Self::WaterMixer => "Water-powered mixer",
            Self::FertilizerVat => "Fertilizer vat",
            Self::DryingRack => "Drying rack",
            Self::CellarShelf => "Cellar shelf",
            Self::DriedVegetables => "Dried vegetables",
            Self::BrickMold => "Four-cavity stone mold",
            Self::BrickMud => "Mixed brick clay",
            Self::BrickDryerCore => "Brick drying oven core",
            Self::BreedingTable => "Breeding table",
            Self::FiberPaper => "Fiber paper",
            Self::WritingStylus => "Charcoal stylus",
            Self::PaperAndPen => "Paper and pen",
            Self::HandSpindle => "Hand spindle",
            Self::Manure => "Manure",
            Self::ManureTray => "Manure tray",
            Self::WoolYarn => "Wool yarn",
            Self::WoolCloth => "Wool cloth",
            Self::WoolCoat => "Wool coat",
            Self::DriedHide => "Dried hide",
            Self::WetTannedHide => "Wet tanned hide",
            Self::TannedLeather => "Tanned leather",
            Self::DurableWaterskin => "Durable waterskin",
            Self::TanningVat => "Tanning vat",
            Self::CottonThread => "Cotton thread",
            Self::CottonCloth => "Cotton cloth",
            Self::FilterCloth => "Filter cloth",
            Self::WoodenLoom => "Wooden loom",
            Self::WoodenPress => "Wooden press",
            Self::CaneJuiceCup => "Cup of cane juice",
            Self::PeanutOil => "Cup of peanut oil",
            Self::CottonseedOil => "Cup of cottonseed oil",
            Self::PeanutOilCake => "Peanut oil cake",
            Self::CaneFiber => "Pressed cane fiber",
            Self::RawSugar => "Raw cane sugar",
            Self::SugaredStrawberries => "Sugared strawberries",
            Self::GrainPotatoDough => "Grain and potato dough",
            Self::GrainPotatoCrisp => "Grain and potato crisp",
            Self::GrainPotatoFlour => "Cooked grain and potato flour",
            Self::BoiledMixedBeans => "Boiled mixed beans",
            Self::CrispMixedBeans => "Crisp mixed beans",
            Self::CookedBeanFlour => "Cooked bean flour",
            Self::VegetableMushroomMix => "Vegetable and mushroom mix",
            Self::DriedVegetableMushrooms => "Dried vegetables and mushrooms",
            Self::VegetableMushroomFlour => "Vegetable and mushroom flour",
            Self::ConcentratedFruitPaste => "Concentrated fruit paste",
            Self::RationDough => "Ration dough",
            Self::BakedRation => "Baked ration blank",
            Self::GrainPotatoMash => "Grain and potato mash",
            Self::SweetBeanMash => "Sweet bean mash",
            Self::VegetableMushroomSoup => "Vegetable and mushroom soup",
            Self::FishVegetableSoup => "Fish and vegetable soup",
            Self::BeanFlatbreadDough => "Bean flatbread dough",
            Self::BeanFlatbread => "Bean flatbread",
            Self::VegetableCrispDough => "Vegetable crisp dough",
            Self::VegetableCrisp => "Vegetable crisp",
            Self::JamBread => "Jam bread",
            Self::JamFreshCheese => "Jam fresh cheese",
            Self::StrippedLog => "Peeled oak log",
            Self::StrippedBirchLog => "Peeled birch log",
            Self::CompressedBiscuit => "Compressed biscuit",
            Self::WetAdobe => "Wet adobe",
            Self::KilnCore => "Kiln core",
            Self::WetJar => "Wet clay jar",
            Self::WetPot => "Wet cooking pot",
            Self::DryJar => "Dry clay jar",
            Self::DryPot => "Dry cooking pot",
            Self::WetLargeGrainJar => "Wet grain jar blank",
            Self::DryLargeGrainJar => "Dry grain jar blank",
            Self::LargeGrainJar => "Lidded grain jar",
            Self::FireDrill => "Fire drill",
            Self::LeatherStrip => "Leather strip",
            Self::LeatherMesh => "Leather mesh",
            Self::SieveFrame => "Sieve frame",
            Self::SievedSand => "Sieved sand",
            Self::SievedClay => "Sieved clay",
            Self::FiredAdobe => "Hardened adobe",
            Self::CeramicJar => "Clay jar",
            Self::CeramicPot => "Ceramic cooking pot",
            Self::CookingRack => "Wooden cooking rack",
            Self::BoiledWaterCup => "Cup of boiled water",
            Self::BakedPotato => "Baked potato",
            Self::RoastedFish => "Roasted fish",
            Self::RoastedEgg => "Roasted egg",
            Self::RoastedMutton => "Roasted mutton",
            Self::StrawBed => "Straw bed",
            Self::WetBrick => "Wet clay brick",
            Self::DryBrick => "Dry clay brick",
            Self::FiredBrick => "Fired brick",
            Self::CrushedCeramic => "Crushed ceramic",
            Self::RefractoryBrick => "Refractory brick",
            Self::FarmTable => "Farm table",
            Self::Leather => "Leather",
            Self::SeedBag => "Seed bag",
            Self::MealBox => "Meal box",
            Self::GrainSack => "Grain sack",
            Self::CottonBackpack => "Cotton backpack",
            Self::FruitPlate => "Fruit and vegetable plate",
            Self::StoneFishingSpear => "Stone fishing spear",
            Self::CuttingBoard => "Cutting board",
            Self::FishMeat => "Fish fillet",
            Self::RoastedFishFillet => "Roasted fish fillet",
            Self::BoneInMutton => "Bone-in mutton",
            Self::RoastedBoneInMutton => "Roasted bone-in mutton",
            Self::BoneBlank => "Bone blank",
            Self::WoodFence => "Wooden fence",
            Self::FenceGate => "Fence gate",
            Self::StoneHammer => "Stone hammer",
            Self::StoneChisel => "Stone chisel",
            Self::StoneWaymarker => "Stone waymarker",
            Self::StoneMortar => "Stone mortar",
            Self::CoarseFlour => "Coarse flour",
            Self::FlourScreen => "Flour screen",
            Self::FineFlour => "Fine wheat flour",
            Self::WheatBran => "Wheat bran",
            Self::SoySlurry => "Bowl of soy slurry",
            Self::PotatoSlurry => "Bowl of potato slurry",
            Self::SoyPulp => "Soy pulp",
            Self::PotatoPulp => "Potato pulp",
            Self::Flatbread => "Flatbread",
            Self::EmergencyRation => "应急口粮",
        }
    }

    pub fn placed_cup(self) -> Option<BlockState> {
        match self {
            Self::Cup => Some(PLACED_CUP),
            Self::WaterCup => Some(PLACED_WATER_CUP),
            Self::BoiledWaterCup => Some(PLACED_BOILED_WATER_CUP),
            Self::MilkCup => Some(PLACED_MILK_CUP),
            item if crate::glass::VESSELS.contains(&item) => crate::glass::VESSELS
                .iter()
                .position(|&v| v == item)
                .map(|i| PLACED_GLASS + i as BlockState),
            _ => None,
        }
    }

    pub const fn block(self) -> Option<BlockState> {
        if let Some(state) = crate::kitchen::Fixture::item_state(self) {
            return Some(state);
        }
        match self {
            Self::Stone => Some(STONE),
            Self::Dirt => Some(DIRT),
            Self::Log => Some(LOG),
            Self::IronOre => Some(IRON_ORE),
            Self::Furnace => Some(FURNACE),
            Self::Sand => Some(SAND),
            Self::StoneBoundChest => Some(STONE_BOUND_CHEST),
            Self::WoodenBox => Some(WOODEN_BOX),
            Self::SaltySand => Some(SALTY_SAND),
            Self::SignalSwitch => Some(SIGNAL_SWITCH),
            Self::SignalWire => Some(SIGNAL_WIRE),
            Self::Actuator => Some(ACTUATOR),
            Self::Hopper => Some(HOPPER),
            Self::Cobblestone => Some(COBBLESTONE),
            Self::GrassBlock => Some(GRASS),
            Self::Leaves => Some(LEAVES),
            Self::Obsidian => Some(OBSIDIAN),
            Self::CoarseDirt => Some(COARSE_DIRT),
            Self::Podzol => Some(PODZOL),
            Self::Mud => Some(MUD),
            Self::Gravel => Some(GRAVEL),
            Self::ShortGrass => Some(WILD_GRASS),
            Self::Fern => Some(FERN),
            Self::Bush => Some(BUSH),
            Self::WoodSlab => Some(WOOD_SLAB),
            Self::CoalBlock => Some(COAL_BLOCK),
            Self::IronBlock => Some(IRON_BLOCK),
            Self::CopperBlock => Some(COPPER_BLOCK),
            Self::GoldBlock => Some(GOLD_BLOCK),
            Self::DiamondBlock => Some(DIAMOND_BLOCK),
            Self::Glass => Some(GLASS),
            Self::TintedGlass => Some(TINTED_GLASS),
            Self::Clay => Some(CLAY),
            Self::GlassPane => Some(GLASS_PANE),
            Self::CraftingTable => Some(CRAFTING_TABLE),
            Self::Barrel => Some(BARREL),
            Self::Sponge => Some(SPONGE),
            Self::WetSponge => Some(WET_SPONGE),
            Self::Seagrass => Some(SEAGRASS),
            Self::SeaPickle => Some(SEA_PICKLE),
            Self::Snow => Some(SNOW),
            Self::Ice => Some(ICE),
            Self::SnowBlock => Some(SNOW_BLOCK),
            Self::Torch => Some(TORCH),
            Self::Bedrock => Some(FOUNDATION),
            Self::Farmland => Some(FARMLAND),
            Self::BirchLog => Some(BIRCH_LOG),
            Self::StrippedLog => Some(STRIPPED_LOG),
            Self::StrippedBirchLog => Some(STRIPPED_BIRCH_LOG),
            Self::RootWaterOutlet => Some(ROOT_WATER_OUTLET),
            Self::RoughMasonry => Some(ROUGH_MASONRY),
            Self::SpruceLog => Some(SPRUCE_LOG),
            Self::PoplarLog => Some(POPLAR_LOG),
            Self::AcaciaLog => Some(ACACIA_LOG),
            Self::StrippedSpruceLog => Some(STRIPPED_SPRUCE_LOG),
            Self::StrippedPoplarLog => Some(STRIPPED_POPLAR_LOG),
            Self::StrippedAcaciaLog => Some(STRIPPED_ACACIA_LOG),
            Self::WetAdobe => Some(WET_ADOBE),
            Self::KilnCore => Some(KILN_CORE),
            Self::WetJar => Some(WET_JAR_BLOCK),
            Self::WetCupMold => Some(WET_CUP_MOLD),
            Self::WetBottleMold => Some(WET_BOTTLE_MOLD),
            Self::DryCupMold => Some(DRY_CUP_MOLD),
            Self::DryBottleMold => Some(DRY_BOTTLE_MOLD),
            Self::WetPot => Some(WET_POT_BLOCK),
            Self::DryJar => Some(DRY_JAR_BLOCK),
            Self::DryPot => Some(DRY_POT_BLOCK),
            Self::WetDinnerPlate => Some(CHEF_WARE_FIRST + 0),
            Self::DryDinnerPlate => Some(CHEF_WARE_FIRST + 1),
            Self::WetBakingTray => Some(CHEF_WARE_FIRST + 2),
            Self::DryBakingTray => Some(CHEF_WARE_FIRST + 3),
            Self::WetRamekin => Some(CHEF_WARE_FIRST + 4),
            Self::DryRamekin => Some(CHEF_WARE_FIRST + 5),
            Self::WetLargeGrainJar => Some(WET_GRAIN_JAR),
            Self::DryLargeGrainJar => Some(DRY_GRAIN_JAR),
            Self::LargeGrainJar => Some(LARGE_GRAIN_JAR),
            Self::WoodenBellows => Some(WOODEN_BELLOWS),
            Self::BrickOven => Some(BRICK_OVEN),
            Self::FiredAdobe => Some(FIRED_ADOBE),
            Self::CeramicJar => Some(CERAMIC_JAR),
            Self::StrawBed => Some(STRAW_BED),
            Self::WetBrick => Some(WET_BRICKS),
            Self::DryBrick => Some(DRY_BRICKS),
            Self::FiredBrick => Some(FIRED_BRICKS),
            Self::RefractoryBrick => Some(REFRACTORY_BRICKS),
            Self::FarmTable => Some(FARM_TABLE),
            Self::CuttingBoard => Some(CUTTING_BOARD),
            Self::CowCarcass => Some(COW_CARCASS),
            Self::SheepCarcass => Some(SHEEP_CARCASS),
            Self::PigCarcass => Some(PIG_CARCASS),
            Self::ChickenCarcass => Some(CHICKEN_CARCASS),
            Self::ButcherRack => Some(BUTCHER_RACK),
            Self::FeedTrough => Some(FEED_TROUGH),
            Self::WaterTrough => Some(WATER_TROUGH),
            Self::ChickenNest => Some(CHICKEN_NEST),
            Self::FoldingShelter => Some(SHELTER_POST),
            Self::WorkshopShelter => Some(WORKSHOP_SHELTER_POST),
            Self::PavingBrick => Some(PAVING_BRICKS),
            Self::IrrigationBrick => Some(IRRIGATION_BRICK),
            Self::Limestone => Some(LIMESTONE),
            Self::MortaredBricks => Some(MORTARED_BRICKS),
            Self::ClayOilLamp => Some(CLAY_OIL_LAMP),
            Self::GrainCabinet => Some(GRAIN_CABINET),
            Self::AdvancedWorkbench => Some(ADVANCED_WORKBENCH),
            Self::WoodenWaterwheel => Some(WOODEN_WATERWHEEL),
            Self::ShortAxle => Some(SHORT_AXLE),
            Self::WoodenElbow => Some(WOODEN_ELBOW),
            Self::WoodenSplitter => Some(WOODEN_SPLITTER),
            Self::WoodenClutch => Some(WOODEN_CLUTCH),
            Self::WaterMill => Some(WATER_MILL),
            Self::WaterThresher => Some(WATER_THRESHER),
            Self::SeedWinnower => Some(SEED_WINNOWER),
            Self::BreedingTable => Some(BREEDING_TABLE),
            Self::WoodenLoom => Some(WOODEN_LOOM),
            Self::WoodenPress => Some(WOODEN_PRESS),
            Self::WoodenWaterTank => Some(WOODEN_WATER_TANK),
            Self::WoodenFlume => Some(WOODEN_FLUME),
            Self::WoodenWaterPipe => Some(WOODEN_WATER_PIPE),
            Self::WoodenWaterValve => Some(WOODEN_WATER_VALVE),
            Self::WoodenSprinkler => Some(WOODEN_SPRINKLER),
            Self::WoodTimberMachine => Some(WOOD_TIMBER_MACHINE),
            Self::WideWoodenWaterPipe => Some(WIDE_WATER_PIPE),
            Self::WoodenWaterJunction => Some(WOODEN_WATER_JUNCTION),
            Self::WoodenDamGate => Some(WOODEN_DAM_GATE),
            Self::DamOutlet => Some(DAM_OUTLET),
            Self::WoodenWaterMerger => Some(WOODEN_WATER_MERGER),
            Self::BrickCharcoalPit => Some(BRICK_CHARCOAL_PIT),
            Self::StoneStove => Some(STONE_STOVE),
            Self::LargeKilnCore => Some(LARGE_KILN_CORE),
            Self::FieldHeater => Some(FIELD_HEATER),
            Self::KitchenTable => Some(KITCHEN_TABLE),
            Self::CompostBin => Some(COMPOST_BIN),
            Self::WaterMixer => Some(WATER_MIXER),
            Self::FertilizerVat => Some(FERTILIZER_VAT),
            Self::DryingRack => Some(DRYING_RACK),
            Self::ManureTray => Some(MANURE_TRAY),
            Self::TanningVat => Some(TANNING_VAT),
            Self::CellarShelf => Some(CELLAR_SHELF),
            Self::BrickMold => Some(BRICK_MOLD),
            Self::BrickDryerCore => Some(BRICK_DRYER_CORE),
            Self::SieveFrame => Some(SIEVE_FRAME),
            Self::WoodFence => Some(WOOD_FENCE),
            Self::FenceGate => Some(GATE_X),
            Self::StoneWaymarker => Some(WAYMARKER_NORTH),
            Self::StoneMortar => Some(STONE_MORTAR),
            Self::Lumber => Some(PLANKS),
            Self::BirchSapling => Some(BIRCH_SAPLING),
            Self::Dandelion => Some(DANDELION),
            Self::OakSapling => Some(OAK_SAPLING),
            Self::SpruceSapling => Some(SPRUCE_SAPLING),
            Self::PoplarSapling => Some(POPLAR_SAPLING),
            Self::AppleSapling => Some(APPLE_SAPLING),
            Self::AcaciaSapling => Some(ACACIA_SAPLING),
            Self::Poppy => Some(POPPY),
            Self::Daisy => Some(DAISY),
            Self::Cornflower => Some(CORNFLOWER),
            Self::Iris => Some(IRIS),
            Self::Gentian => Some(GENTIAN),
            _ => None,
        }
    }

    pub fn definition(self) -> ItemDefinition {
        ItemDefinition {
            id: self.id(),
            category: self.category(),
            name: self.label(),
            max_stack: self.capacity(),
        }
    }

    pub const fn is_water_cup(self) -> bool {
        matches!(
            self,
            Self::WaterCup | Self::BoiledWaterCup | Self::GlassRawWater | Self::GlassBoiledWater
        )
    }

    pub const fn is_waterskin(self) -> bool {
        matches!(self, Self::Waterskin | Self::DurableWaterskin)
    }

    pub fn water_capacity(self) -> Option<u8> {
        match self {
            Self::Waterskin => Some(crate::camp::WATERSKIN_CAPACITY),
            Self::DurableWaterskin => Some(8),
            _ => None,
        }
    }

    pub fn capacity(self) -> u16 {
        match self {
            Self::MasonryBundle => 32,
            Self::Bucket | Self::Snowball => 16,
            item if crate::glass::seasoning(item).is_some() => 1,
            Self::WoodenBucket
            | Self::FeedTrough
            | Self::WaterTrough
            | Self::BrickMold
            | Self::ClayOilLamp => 1,
            Self::WaterBucket
            | Self::CeramicJar
            | Self::Waterskin
            | Self::DurableWaterskin
            | Self::SeedBag
            | Self::MealBox
            | Self::GrainSack
            | Self::CottonBackpack
            | Self::PaperAndPen
            | Self::CowCarcass
            | Self::SheepCarcass
            | Self::PigCarcass
            | Self::ChickenCarcass => 1,
            _ if self.equipment_slot().is_some() => 1,
            _ if self.durability().is_some() => 1,
            _ => 64,
        }
    }

    pub(crate) fn dries_in(self) -> Option<u16> {
        match self {
            Self::WetJar => Some(2400),
            Self::WetCupMold | Self::WetBottleMold => Some(crate::glass::DRY_SECONDS * 20),
            Self::WetPot => Some(3600),
            Self::WetDinnerPlate => Some(1200),
            Self::WetBakingTray => Some(1800),
            Self::WetRamekin => Some(1200),
            Self::WetBrick => Some(3600),
            Self::WetLargeGrainJar => Some(4800),
            _ => None,
        }
    }

    pub fn equipment_slot(self) -> Option<usize> {
        match self {
            Self::WorkHelmet => Some(0),
            Self::WorkCoat | Self::WoolCoat => Some(1),
            Self::WorkLeggings => Some(2),
            Self::WorkBoots => Some(3),
            _ => None,
        }
    }

    pub fn durability(self) -> Option<u16> {
        match self {
            Self::Igniter | Self::FlourScreen => Some(64),
            Self::CrudeStoneTool => Some(24),
            Self::StoneKnife | Self::StoneFishingSpear | Self::StoneChisel => Some(32),
            Self::CopperChisel => Some(48),
            Self::StoneHammer | Self::ButcherKnife | Self::HandSpindle => Some(48),
            Self::StoneScythe => Some(96),
            Self::FireDrill => Some(8),
            Self::Shears => Some(238),
            Self::StonePick | Self::StoneAxe | Self::StoneShovel | Self::Hoe => Some(131),
            _ => None,
        }
    }

    pub(crate) fn has_wooden_handle(self) -> bool {
        matches!(
            self,
            Self::CrudeStoneTool
                | Self::StonePick
                | Self::StoneAxe
                | Self::StoneShovel
                | Self::Hoe
                | Self::StoneKnife
                | Self::StoneFishingSpear
                | Self::ButcherKnife
                | Self::StoneScythe
                | Self::StoneChisel
                | Self::StoneHammer
                | Self::FireDrill
        )
    }

    pub fn fuel_ticks(self) -> Option<u16> {
        match self {
            Self::Coal | Self::Charcoal => Some(1600),
            Self::Lumber => Some(300),
            log if log.is_raw_log() => Some(300),
            Self::Stick => Some(100),
            Self::WoodFence | Self::FenceGate => Some(300),
            _ => None,
        }
    }
}

/// The first group uses the reference names at the catalog boundary and native IDs in saves.
pub const DIRECT_ITEMS: [(&str, Option<Item>); 59] = [
    ("minecraft:air", None),
    (Item::Stone.id(), Some(Item::Stone)),
    (Item::GrassBlock.id(), Some(Item::GrassBlock)),
    (Item::Dirt.id(), Some(Item::Dirt)),
    (Item::CoarseDirt.id(), Some(Item::CoarseDirt)),
    (Item::Podzol.id(), Some(Item::Podzol)),
    (Item::Mud.id(), Some(Item::Mud)),
    (Item::Cobblestone.id(), Some(Item::Cobblestone)),
    (Item::Bedrock.id(), Some(Item::Bedrock)),
    (Item::Sand.id(), Some(Item::Sand)),
    (Item::Gravel.id(), Some(Item::Gravel)),
    (Item::Obsidian.id(), Some(Item::Obsidian)),
    (Item::Log.id(), Some(Item::Log)),
    (Item::Lumber.id(), Some(Item::Lumber)),
    (Item::Leaves.id(), Some(Item::Leaves)),
    (Item::ShortGrass.id(), Some(Item::ShortGrass)),
    (Item::Fern.id(), Some(Item::Fern)),
    (Item::Bush.id(), Some(Item::Bush)),
    (Item::WoodSlab.id(), Some(Item::WoodSlab)),
    (Item::Stick.id(), Some(Item::Stick)),
    (Item::CoalBlock.id(), Some(Item::CoalBlock)),
    (Item::IronBlock.id(), Some(Item::IronBlock)),
    (Item::CopperBlock.id(), Some(Item::CopperBlock)),
    (Item::GoldBlock.id(), Some(Item::GoldBlock)),
    (Item::DiamondBlock.id(), Some(Item::DiamondBlock)),
    (Item::Glass.id(), Some(Item::Glass)),
    (Item::TintedGlass.id(), Some(Item::TintedGlass)),
    (Item::Clay.id(), Some(Item::Clay)),
    (Item::GlassPane.id(), Some(Item::GlassPane)),
    (Item::Coal.id(), Some(Item::Coal)),
    (Item::Charcoal.id(), Some(Item::Charcoal)),
    (Item::Iron.id(), Some(Item::Iron)),
    (Item::CopperIngot.id(), Some(Item::CopperIngot)),
    (Item::GoldIngot.id(), Some(Item::GoldIngot)),
    (Item::Flint.id(), Some(Item::Flint)),
    (Item::ClayBall.id(), Some(Item::ClayBall)),
    (Item::Paper.id(), Some(Item::Paper)),
    (Item::Book.id(), Some(Item::Book)),
    (Item::CraftingTable.id(), Some(Item::CraftingTable)),
    (Item::Furnace.id(), Some(Item::Furnace)),
    (Item::Hopper.id(), Some(Item::Hopper)),
    (Item::Bowl.id(), Some(Item::Bowl)),
    (Item::GlassBottle.id(), Some(Item::GlassBottle)),
    (Item::Barrel.id(), Some(Item::Barrel)),
    (Item::Sponge.id(), Some(Item::Sponge)),
    (Item::WetSponge.id(), Some(Item::WetSponge)),
    (Item::Seagrass.id(), Some(Item::Seagrass)),
    (Item::SeaPickle.id(), Some(Item::SeaPickle)),
    (Item::Snow.id(), Some(Item::Snow)),
    (Item::Ice.id(), Some(Item::Ice)),
    (Item::SnowBlock.id(), Some(Item::SnowBlock)),
    (Item::Bucket.id(), Some(Item::Bucket)),
    (Item::WaterBucket.id(), Some(Item::WaterBucket)),
    (Item::Snowball.id(), Some(Item::Snowball)),
    (Item::Farmland.id(), Some(Item::Farmland)),
    (Item::Wheat.id(), Some(Item::Wheat)),
    (Item::Bread.id(), Some(Item::Bread)),
    (Item::Torch.id(), Some(Item::Torch)),
    (Item::Compass.id(), Some(Item::Compass)),
];
pub fn catalog_items() -> impl Iterator<Item = (&'static str, Option<Item>)> {
    Item::ALL.iter().map(|&item| (item.id(), Some(item))).chain(
        DIRECT_ITEMS
            .iter()
            .copied()
            .filter(|(_, item)| item.is_none()),
    )
}

pub fn direct_item(id: &str) -> Option<Item> {
    Item::ALL.iter().copied().find(|&item| item.id() == id)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WoodSpecies {
    Oak,
    Birch,
    Spruce,
    Poplar,
    Apple,
    Acacia,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WoodProperties {
    /// Gameplay modifiers relative to oak, expressed as percentages.
    pub hardness: u8,
    pub weight: u8,
    pub handle_durability: u8,
}

impl WoodSpecies {
    pub const ALL: [Self; 6] = [
        Self::Oak,
        Self::Birch,
        Self::Spruce,
        Self::Poplar,
        Self::Apple,
        Self::Acacia,
    ];

    pub const fn as_material(self) -> Self {
        match self {
            Self::Apple => Self::Oak,
            species => species,
        }
    }

    pub const fn sapling(self) -> Item {
        match self {
            Self::Oak => Item::OakSapling,
            Self::Birch => Item::BirchSapling,
            Self::Spruce => Item::SpruceSapling,
            Self::Poplar => Item::PoplarSapling,
            Self::Apple => Item::AppleSapling,
            Self::Acacia => Item::AcaciaSapling,
        }
    }

    pub fn for_sapling(item: Item) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|&species| species.sapling() == item)
    }

    pub fn properties(self) -> WoodProperties {
        match self {
            Self::Birch => WoodProperties {
                hardness: 90,
                weight: 85,
                handle_durability: 90,
            },
            Self::Spruce => WoodProperties {
                hardness: 80,
                weight: 77,
                handle_durability: 90,
            },
            Self::Poplar => WoodProperties {
                hardness: 72,
                weight: 74,
                handle_durability: 82,
            },
            Self::Acacia => WoodProperties {
                hardness: 110,
                weight: 108,
                handle_durability: 105,
            },
            _ => WoodProperties {
                hardness: 100,
                weight: 100,
                handle_durability: 100,
            },
        }
    }

    pub fn chinese_name(self) -> &'static str {
        match self {
            Self::Oak => "橡木",
            Self::Birch => "白桦",
            Self::Spruce => "云杉",
            Self::Poplar => "杨木",
            Self::Apple => "苹果木",
            Self::Acacia => "金合欢",
        }
    }

    pub fn from_leaves(state: BlockState) -> Option<Self> {
        match state {
            LEAVES => Some(Self::Oak),
            BIRCH_LEAVES => Some(Self::Birch),
            SPRUCE_LEAVES => Some(Self::Spruce),
            POPLAR_LEAVES | POPLAR_ORANGE_LEAVES | POPLAR_RED_LEAVES => Some(Self::Poplar),
            APPLE_LEAVES | APPLE_FRUIT_SITE => Some(Self::Apple),
            ACACIA_LEAVES => Some(Self::Acacia),
            _ => None,
        }
    }

    pub fn from_lumber_block(state: BlockState) -> Option<Self> {
        match state {
            PLANKS => Some(Self::Oak),
            BIRCH_PLANKS => Some(Self::Birch),
            SPRUCE_LUMBER => Some(Self::Spruce),
            POPLAR_LUMBER => Some(Self::Poplar),
            ACACIA_LUMBER => Some(Self::Acacia),
            _ => None,
        }
    }

    pub const fn lumber_block(self) -> BlockState {
        match self {
            Self::Oak | Self::Apple => PLANKS,
            Self::Birch => BIRCH_PLANKS,
            Self::Spruce => SPRUCE_LUMBER,
            Self::Poplar => POPLAR_LUMBER,
            Self::Acacia => ACACIA_LUMBER,
        }
    }
}

pub(crate) const IGNITION_MATERIALS: &[Item] = &[Item::Bark, Item::T0Leaf, Item::DryGrass];

pub const RAW_LOGS: &[Item] = &[
    Item::Log,
    Item::BirchLog,
    Item::SpruceLog,
    Item::PoplarLog,
    Item::AcaciaLog,
];
pub const PEELED_LOGS: &[Item] = &[
    Item::StrippedLog,
    Item::StrippedBirchLog,
    Item::StrippedSpruceLog,
    Item::StrippedPoplarLog,
    Item::StrippedAcaciaLog,
];

// Keep the first four entries stable for saved campfires.
pub const ALL_LOGS: [Item; 10] = [
    RAW_LOGS[0],
    RAW_LOGS[1],
    PEELED_LOGS[0],
    PEELED_LOGS[1],
    RAW_LOGS[2],
    RAW_LOGS[3],
    RAW_LOGS[4],
    PEELED_LOGS[2],
    PEELED_LOGS[3],
    PEELED_LOGS[4],
];

pub const fn log_item(state: BlockState) -> Option<Item> {
    Some(match state {
        LOG => Item::Log,
        BIRCH_LOG => Item::BirchLog,
        SPRUCE_LOG => Item::SpruceLog,
        POPLAR_LOG => Item::PoplarLog,
        ACACIA_LOG => Item::AcaciaLog,
        STRIPPED_LOG => Item::StrippedLog,
        STRIPPED_BIRCH_LOG => Item::StrippedBirchLog,
        STRIPPED_SPRUCE_LOG => Item::StrippedSpruceLog,
        STRIPPED_POPLAR_LOG => Item::StrippedPoplarLog,
        STRIPPED_ACACIA_LOG => Item::StrippedAcaciaLog,
        _ => return None,
    })
}

impl Item {
    pub(crate) fn is_tinder(self) -> bool {
        IGNITION_MATERIALS.contains(&self)
    }

    pub const fn is_raw_log(self) -> bool {
        matches!(
            self,
            Self::Log | Self::BirchLog | Self::SpruceLog | Self::PoplarLog | Self::AcaciaLog
        )
    }

    pub const fn is_peeled_log(self) -> bool {
        matches!(
            self,
            Self::StrippedLog
                | Self::StrippedBirchLog
                | Self::StrippedSpruceLog
                | Self::StrippedPoplarLog
                | Self::StrippedAcaciaLog
        )
    }

    pub const fn is_log(self) -> bool {
        self.is_raw_log() || self.is_peeled_log()
    }

    pub const fn peeled_log(self) -> Option<Self> {
        Some(match self {
            Self::Log => Self::StrippedLog,
            Self::BirchLog => Self::StrippedBirchLog,
            Self::SpruceLog => Self::StrippedSpruceLog,
            Self::PoplarLog => Self::StrippedPoplarLog,
            Self::AcaciaLog => Self::StrippedAcaciaLog,
            _ => return None,
        })
    }

    pub const fn log_material(self) -> Option<WoodSpecies> {
        Some(match self {
            Self::Log | Self::StrippedLog => WoodSpecies::Oak,
            Self::BirchLog | Self::StrippedBirchLog => WoodSpecies::Birch,
            Self::SpruceLog | Self::StrippedSpruceLog => WoodSpecies::Spruce,
            Self::PoplarLog | Self::StrippedPoplarLog => WoodSpecies::Poplar,
            Self::AcaciaLog | Self::StrippedAcaciaLog => WoodSpecies::Acacia,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct SheafYield {
    grain: u16,
    seeds: u16,
}

impl SheafYield {
    const STANDARD: Self = Self { grain: 1, seeds: 2 };

    fn valid(self, line: SeedLine) -> bool {
        (1..=line.max_yield(self.seeds == 1)).contains(&self.grain) && (1..=2).contains(&self.seeds)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct ItemAttributes {
    #[serde(default, skip_serializing_if = "is_zero")]
    damage: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wood_species: Option<WoodSpecies>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seed_bag_id: Option<NonZeroU64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notebook_id: Option<NonZeroU64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seed_line: Option<SeedLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sheaf_yield: Option<SheafYield>,
    #[serde(default, skip_serializing_if = "is_zero")]
    drying_ticks: u16,
    #[serde(default, skip_serializing_if = "crate::camp::WaterPortions::is_empty")]
    water: crate::camp::WaterPortions,
    #[serde(default, skip_serializing_if = "crate::husbandry::is_empty_bucket")]
    bucket_water: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trough: Option<crate::TroughContents>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brick_kind: Option<crate::brickwork::BrickKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mold: Option<crate::brickwork::MoldBatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    food_batch: Option<crate::food_freshness::BatchSlice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    meal_nutrients: Option<[u8; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    food_sources: Option<[Option<Item>; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    proofed_in_range: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    thick_sauce: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    half_serving: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seasoning_units: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    seasoning_bottle: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kitchen_quality: Option<crate::kitchen::Quality>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plate_layout: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "is_zero")]
    lamp_oil: u16,
    #[serde(default, skip_serializing_if = "is_zero")]
    mother_liquid: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemDetail {
    UseHint(&'static str),
    Food {
        recovery: [u8; 3],
        nutrients: [u8; 4],
    },
    Durability {
        remaining: u16,
        maximum: u16,
    },
    Wood(WoodSpecies),
    Seed(SeedLine),
    CropLine(SeedLine),
    SheafYield {
        grain: u16,
        seeds: u16,
    },
    BrickKind(crate::brickwork::BrickKind),
    Drying {
        elapsed: u16,
        total: u16,
    },
    VesselContents {
        water: crate::camp::WaterPortions,
        capacity: u8,
    },
    Quantity {
        label: &'static str,
        current: u16,
        maximum: u16,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct Stack {
    #[serde(serialize_with = "serialize_item_id")]
    pub item: Item,
    pub count: u16,
    attributes: ItemAttributes,
}

fn is_zero(value: &u16) -> bool {
    *value == 0
}

fn serialize_item_id<S: serde::Serializer>(item: &Item, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(item.id())
}

fn deserialize_item_id<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Item, D::Error> {
    let id = String::deserialize(deserializer)?;
    if id.contains(':') {
        return direct_item(&id)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown item ID {id}")));
    }
    use serde::de::IntoDeserializer;
    Item::deserialize(id.into_deserializer())
        .map_err(|error: serde::de::value::Error| serde::de::Error::custom(error.to_string()))
}

impl<'de> Deserialize<'de> for Stack {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct SavedStack {
            #[serde(deserialize_with = "deserialize_item_id")]
            item: Item,
            count: u16,
            #[serde(default)]
            attributes: Option<ItemAttributes>,
            #[serde(flatten)]
            old_attributes: ItemAttributes,
        }
        let stack = SavedStack::deserialize(deserializer)?;
        if stack.attributes.is_some() && stack.old_attributes != ItemAttributes::default() {
            return Err(serde::de::Error::custom(
                "item attributes must come from one representation",
            ));
        }
        let mut attributes = stack.attributes.unwrap_or(stack.old_attributes);
        // Old drills whose wear exceeds the new limit load with one strike left.
        if stack.item == Item::FireDrill && (8..24).contains(&attributes.damage) {
            attributes.damage = Item::FireDrill.durability().unwrap() - 1;
        }
        Ok(Self {
            item: stack.item,
            count: stack.count,
            attributes,
        })
    }
}

impl Stack {
    pub fn definition(self) -> ItemDefinition {
        self.item.definition()
    }

    pub fn attributes(self) -> ItemAttributes {
        self.attributes
    }

    pub fn details(self) -> impl Iterator<Item = ItemDetail> {
        [
            (self.item == Item::StrawBed).then_some(ItemDetail::UseHint(
                "在相邻两格平地放下，右键休息以缓解疲劳。",
            )),
            self.meal().map(|meal| ItemDetail::Food {
                recovery: [meal.food, meal.saturation, meal.water],
                nutrients: meal.nutrients,
            }),
            self.remaining_durability()
                .zip(self.max_durability())
                .map(|(remaining, maximum)| ItemDetail::Durability { remaining, maximum }),
            self.wood_species().map(ItemDetail::Wood),
            self.brick_kind().map(ItemDetail::BrickKind),
            (self.item == Item::ClayOilLamp).then_some(ItemDetail::Quantity {
                label: "灯油余时（秒）",
                current: self.lamp_oil(),
                maximum: crate::lamp::CAPACITY_SECONDS,
            }),
            (self.item == Item::FertilizerVat).then_some(ItemDetail::Quantity {
                label: "母液（份）",
                current: self.mother_liquid() / crate::farmstead::mixing::LIQUID_UNIT,
                maximum: crate::farmstead::mixing::VAT_CAPACITY,
            }),
            self.mold_batch().map(|batch| ItemDetail::Quantity {
                label: "石模装量",
                current: u16::from(batch.count),
                maximum: u16::from(crate::brickwork::MOLD_SIZE),
            }),
            self.mold_batch()
                .filter(|batch| batch.full())
                .map(|batch| ItemDetail::Drying {
                    elapsed: batch.elapsed,
                    total: crate::brickwork::AIR_DRY_SECONDS,
                }),
            self.seed_line().map(ItemDetail::Seed),
            self.item
                .produce_line_crop()
                .and(self.attributes.seed_line)
                .map(ItemDetail::CropLine),
            self.sheaf_yield().map(|yield_| ItemDetail::SheafYield {
                grain: yield_.grain,
                seeds: yield_.seeds,
            }),
            self.item.dries_in().map(|total| ItemDetail::Drying {
                elapsed: self.attributes.drying_ticks,
                total,
            }),
            self.item
                .water_capacity()
                .filter(|_| self.item.is_waterskin() || !self.attributes.water.is_empty())
                .map(|capacity| ItemDetail::VesselContents {
                    water: self.attributes.water,
                    capacity,
                }),
            (self.item == Item::WoodenBucket).then_some(ItemDetail::Quantity {
                label: "水量",
                current: u16::from(self.bucket_water()),
                maximum: u16::from(crate::husbandry::CAPACITY),
            }),
            self.trough_stock().map(|stock| ItemDetail::Quantity {
                label: stock.label(),
                current: stock.points(),
                maximum: stock.capacity(),
            }),
        ]
        .into_iter()
        .flatten()
    }

    pub const fn new(item: Item, count: u16) -> Self {
        Self {
            item,
            count,
            attributes: ItemAttributes {
                damage: 0,
                wood_species: if matches!(item, Item::TreeCutting) {
                    Some(WoodSpecies::Oak)
                } else {
                    None
                },
                seed_bag_id: None,
                notebook_id: None,
                seed_line: None,
                sheaf_yield: None,
                drying_ticks: 0,
                water: crate::camp::WaterPortions::EMPTY,
                bucket_water: 0,
                trough: None,
                brick_kind: if matches!(item, Item::BrickMud) {
                    Some(crate::brickwork::BrickKind::Common)
                } else {
                    None
                },
                mold: None,
                food_batch: None,
                meal_nutrients: None,
                food_sources: None,
                proofed_in_range: false,
                thick_sauce: false,
                half_serving: false,
                seasoning_units: None,
                seasoning_bottle: false,
                kitchen_quality: None,
                plate_layout: None,
                lamp_oil: 0,
                mother_liquid: 0,
            },
        }
    }

    pub fn notebook_id(self) -> Option<NonZeroU64> {
        self.attributes.notebook_id
    }

    pub(crate) fn with_notebook_id(mut self, id: NonZeroU64) -> Self {
        debug_assert_eq!(self.item, Item::PaperAndPen);
        self.attributes.notebook_id = Some(id);
        self
    }

    pub(crate) fn with_meal_nutrients(mut self, nutrients: [u8; 4]) -> Self {
        debug_assert!(self.item.is_food());
        self.attributes.meal_nutrients = Some(nutrients);
        self
    }

    pub fn plate_layout(self) -> Option<[u8; 3]> {
        self.attributes.plate_layout
    }

    pub(crate) fn with_plate_layout(mut self, layout: Option<[u8; 3]>) -> Self {
        self.attributes.plate_layout = layout;
        self
    }

    pub fn kitchen_quality(self) -> Option<crate::kitchen::Quality> {
        self.attributes.kitchen_quality
    }

    pub(crate) fn with_kitchen_quality(mut self, quality: crate::kitchen::Quality) -> Self {
        self.attributes.kitchen_quality = Some(quality);
        self
    }

    pub fn seasoning_units(self) -> Option<u8> {
        crate::kitchen::seasoning_capacity(self.item)
            .map(|capacity| self.attributes.seasoning_units.unwrap_or(capacity))
    }

    pub(crate) fn with_seasoning_units(mut self, units: u8) -> Self {
        self.attributes.seasoning_bottle = self.is_bottled_seasoning();
        self.attributes.seasoning_units = Some(units);
        self
    }

    pub(crate) fn as_loose_seasoning(mut self) -> Self {
        self.attributes.seasoning_bottle = false;
        self.attributes.seasoning_units = Some(1);
        self
    }

    pub(crate) fn is_bottled_seasoning(self) -> bool {
        crate::glass::seasoning(self.item).is_some()
            || self.attributes.seasoning_bottle
            || (self.attributes.seasoning_units.is_none()
                && matches!(
                    self.item,
                    Item::PeanutOil
                        | Item::RenderedAnimalOil
                        | Item::RiceWine
                        | Item::LightRiceVinegar
                        | Item::AgedRiceVinegar
                        | Item::SoySauce
                ))
    }

    pub fn half_serving(self) -> bool {
        self.attributes.half_serving
    }
    pub(crate) fn remainder(mut self) -> Self {
        self.attributes.half_serving = true;
        self
    }
    pub fn thick_sauce(self) -> bool {
        self.attributes.thick_sauce
    }
    pub(crate) fn with_thick_sauce(mut self, thick: bool) -> Self {
        self.attributes.thick_sauce = thick;
        self
    }
    pub fn proofed_in_range(self) -> bool {
        self.attributes.proofed_in_range
    }
    pub(crate) fn mark_proofed(mut self) -> Self {
        debug_assert!(matches!(self.item, Item::HalfRisenDough | Item::RisenDough));
        self.attributes.proofed_in_range = true;
        self
    }

    pub fn food_sources(self) -> Option<[Option<Item>; 2]> {
        self.attributes.food_sources
    }

    pub(crate) fn with_food_sources(mut self, mut sources: [Option<Item>; 2]) -> Self {
        if sources.iter().any(Option::is_some) && crate::nutrition::records_sources(self.item) {
            sources.sort_unstable_by_key(|&source| source.map(Item::id));
            self.attributes.food_sources = Some(sources);
        }
        self
    }

    pub(crate) fn meal(self) -> Option<crate::nutrition::Meal> {
        let mut serving =
            crate::nutrition::prepared_profile(self.consumed_item(), self.food_sources())?;
        if let Some(nutrients) = self.attributes.meal_nutrients {
            serving.nutrients = nutrients;
        }
        if crate::kitchen::specialty(self.item) {
            serving.reserve_scale = match self
                .kitchen_quality()
                .unwrap_or(crate::kitchen::Quality::Ordinary)
            {
                crate::kitchen::Quality::Ordinary => 200,
                crate::kitchen::Quality::Good => 230,
                crate::kitchen::Quality::Perfect => 260,
            };
            if self.half_serving() {
                serving = serving.portion(false);
            }
        }
        Some(serving)
    }

    pub(crate) fn food_batch(self) -> Option<crate::food_freshness::BatchSlice> {
        self.attributes.food_batch
    }

    pub(crate) fn with_food_batch(mut self, batch: crate::food_freshness::BatchSlice) -> Self {
        self.attributes.food_batch = Some(batch);
        self
    }

    pub(crate) fn food_suffix(mut self, removed: u16) -> Self {
        self.count -= removed;
        if let Some(batch) = self.attributes.food_batch
            && self.count > 0
        {
            self.attributes.food_batch = Some(batch.skip(removed));
        }
        self
    }

    pub fn seed_bag_id(self) -> Option<NonZeroU64> {
        (self.item == Item::SeedBag)
            .then_some(self.storage_id())
            .flatten()
    }

    pub(crate) fn storage_id(self) -> Option<NonZeroU64> {
        self.attributes.seed_bag_id
    }

    pub(crate) fn assign_storage_id(&mut self, id: NonZeroU64) {
        debug_assert!(matches!(
            self.item,
            Item::SeedBag
                | Item::MealBox
                | Item::GrainSack
                | Item::CottonBackpack
                | Item::WoodenBox
                | Item::CeramicJar
        ));
        self.attributes.seed_bag_id = Some(id);
    }

    pub fn wood_species(self) -> Option<WoodSpecies> {
        if self.item == Item::TreeCutting {
            return self.attributes.wood_species;
        }
        self.attributes
            .wood_species
            .map(WoodSpecies::as_material)
            .or_else(|| self.item.log_material())
            .or((self.item == Item::Lumber).then_some(WoodSpecies::Oak))
    }

    pub(crate) const fn lumber(species: WoodSpecies, count: u16) -> Self {
        let mut stack = Self::new(Item::Lumber, count);
        stack.attributes.wood_species = Some(species.as_material());
        stack
    }

    pub const fn tree_cutting(species: WoodSpecies, count: u16) -> Self {
        let mut stack = Self::new(Item::TreeCutting, count);
        stack.attributes.wood_species = Some(species);
        stack
    }

    pub(crate) fn with_wood_species(mut self, wood_species: WoodSpecies) -> Self {
        debug_assert!(
            matches!(self.item, Item::Lumber | Item::Stick) || self.item.has_wooden_handle()
        );
        self.attributes.wood_species = Some(wood_species.as_material());
        self
    }

    pub fn block(self) -> Option<BlockState> {
        if let Some(batch) = self.mold_batch() {
            return Some(batch.state());
        }
        if self.item == Item::Lumber {
            return self.wood_species().map(WoodSpecies::lumber_block);
        }
        self.item.block()
    }

    pub const fn seeds(line: SeedLine, count: u16) -> Self {
        let mut stack = Self::new(Item::Seeds, count);
        if !line.is_plain_wheat() {
            stack.attributes.seed_line = Some(line);
        }
        stack
    }

    pub(crate) const fn mixed_seed_batch(line: SeedLine, count: u16) -> Self {
        let mut stack = Self::new(Item::MixedSeedBatch, count);
        if !line.is_plain_wheat() {
            stack.attributes.seed_line = Some(line);
        }
        stack
    }

    pub fn seed_line(self) -> Option<SeedLine> {
        (self.item == Item::Seeds).then(|| self.attributes.seed_line.unwrap_or_default())
    }

    pub(crate) fn crop_produce(line: SeedLine, count: u16) -> Self {
        let item = line.crop.produce();
        let mut stack = Self::new(item, count);
        if item.produce_line_crop().is_some() && line != SeedLine::standard(line.crop) {
            stack.attributes.seed_line = Some(line);
        }
        stack
    }

    pub(crate) fn soybean(line: SeedLine, count: u16) -> Self {
        debug_assert_eq!(line.crop, CropKind::Soybean);
        Self::crop_produce(line, count)
    }

    pub fn soybean_line(self) -> Option<SeedLine> {
        (self.item == Item::Soybean)
            .then(|| self.produce_line())
            .flatten()
    }

    pub(crate) fn produce_line(self) -> Option<SeedLine> {
        self.item.produce_line_crop().map(|crop| {
            self.attributes
                .seed_line
                .unwrap_or_else(|| SeedLine::standard(crop))
        })
    }

    pub(crate) fn planting_line(self) -> Option<SeedLine> {
        match self.item {
            Item::SugarCane => self.produce_line(),
            Item::Seeds => self
                .seed_line()
                .filter(|line| line.crop.planting_item() == Item::Seeds),
            _ => None,
        }
    }

    pub(crate) fn wheat_sheaf(line: SeedLine, grain: u16, seeds: u16) -> Self {
        debug_assert_eq!(line.crop, CropKind::Wheat);
        let mut stack = Self::new(Item::WheatSheaf, 1);
        stack.attributes.seed_line = (!line.is_plain_wheat()).then_some(line);
        let yield_ = SheafYield { grain, seeds };
        stack.attributes.sheaf_yield = (yield_ != SheafYield::STANDARD).then_some(yield_);
        stack
    }

    fn sheaf_yield(self) -> Option<SheafYield> {
        (self.item == Item::WheatSheaf)
            .then_some(self.attributes.sheaf_yield.unwrap_or(SheafYield::STANDARD))
    }

    pub(crate) fn sheaf_grain(self) -> Option<u16> {
        self.sheaf_yield().map(|yield_| yield_.grain)
    }

    pub(crate) fn thresh_sheaf(self) -> Option<[Stack; 3]> {
        let yield_ = self.sheaf_yield()?;
        let line = self.produce_line()?;
        Some([
            Stack::new(Item::ChaffedWheat, yield_.grain),
            Stack::seeds(line, yield_.seeds),
            Stack::new(Item::LongStraw, 1),
        ])
    }

    pub fn can_merge(self, other: Self) -> bool {
        self.item == other.item
            && !self.half_serving()
            && !other.half_serving()
            && self.attributes.thick_sauce == other.attributes.thick_sauce
            && self.attributes.proofed_in_range == other.attributes.proofed_in_range
            && self.attributes.food_sources == other.attributes.food_sources
            && self.attributes.kitchen_quality == other.attributes.kitchen_quality
            && self.attributes.plate_layout == other.attributes.plate_layout
            && self.attributes.seasoning_units == other.attributes.seasoning_units
            && self.attributes.seasoning_bottle == other.attributes.seasoning_bottle
            && self.attributes.meal_nutrients == other.attributes.meal_nutrients
            && self.attributes.damage == other.attributes.damage
            && self.wood_species() == other.wood_species()
            && self.storage_id() == other.storage_id()
            && self.notebook_id() == other.notebook_id()
            && self.seed_line().or_else(|| self.produce_line())
                == other.seed_line().or_else(|| other.produce_line())
            && self.sheaf_yield() == other.sheaf_yield()
            && self.attributes.drying_ticks == other.attributes.drying_ticks
            && self.attributes.water == other.attributes.water
            && self.attributes.brick_kind == other.attributes.brick_kind
            && self.attributes.mold == other.attributes.mold
            && self.mother_liquid() == other.mother_liquid()
    }

    pub fn label(self) -> String {
        if let Some(capacity) = self.item.water_capacity()
            && !self.attributes.water.is_empty()
        {
            return format!(
                "{} - {}",
                self.item.label(),
                self.attributes.water.label_for(capacity)
            );
        }
        if self.item.produce_line_crop().is_some()
            && let Some(line) = self.attributes.seed_line
        {
            return line.product_label(self.item.label());
        }
        self.seed_line()
            .map_or_else(|| self.item.label().to_owned(), SeedLine::label)
    }

    pub(crate) fn valid(self) -> bool {
        (self.attributes.lamp_oil == 0
            || self.item == Item::ClayOilLamp
                && self.attributes.lamp_oil <= crate::lamp::CAPACITY_SECONDS)
            && (self.mother_liquid() == 0
                || self.item == Item::FertilizerVat
                    && self.mother_liquid()
                        <= crate::farmstead::mixing::VAT_CAPACITY
                            * crate::farmstead::mixing::LIQUID_UNIT)
            && self.attributes.seasoning_units.is_none_or(|units| {
                crate::kitchen::seasoning_capacity(self.item)
                    .is_some_and(|capacity| units > 0 && units <= capacity)
            })
            && self
                .attributes
                .kitchen_quality
                .is_none_or(|_| crate::kitchen::Recipe::for_product(self.item).is_some())
            && (!self.half_serving() || (self.count == 1 && crate::kitchen::specialty(self.item)))
            && (!self.attributes.thick_sauce || self.item == Item::BeefCurryRice)
            && (!self.attributes.proofed_in_range
                || matches!(self.item, Item::HalfRisenDough | Item::RisenDough))
            && self.attributes.food_sources.is_none_or(|sources| {
                crate::nutrition::records_sources(self.item)
                    && sources[0].map(Item::id) <= sources[1].map(Item::id)
                    && sources[1].is_some()
            })
            && self
                .attributes
                .meal_nutrients
                .is_none_or(|values| self.item.is_food() && values.into_iter().all(|n| n <= 20))
            && self.attributes.seed_line.is_none_or(|line| {
                line.valid()
                    && ((self.item == Item::Seeds && line.crop.planting_item() == Item::Seeds)
                        || self.item.produce_line_crop() == Some(line.crop))
            })
            && self.attributes.sheaf_yield.is_none_or(|yield_| {
                self.item == Item::WheatSheaf
                    && self.produce_line().is_some_and(|line| yield_.valid(line))
            })
            && (self.storage_id().is_none()
                || matches!(
                    self.item,
                    Item::SeedBag
                        | Item::MealBox
                        | Item::GrainSack
                        | Item::CottonBackpack
                        | Item::WoodenBox
                        | Item::CeramicJar
                ))
            && (self.attributes.notebook_id.is_none() || self.item == Item::PaperAndPen)
            && self.count > 0
            && self.count <= self.item.capacity()
            && self
                .attributes
                .water
                .valid(
                    self.item
                        .water_capacity()
                        .unwrap_or(if self.item == Item::CeramicJar {
                            crate::camp::JAR_WATER_CAPACITY
                        } else {
                            0
                        }),
                )
            && (self.item != Item::BrickMud || self.attributes.brick_kind.is_some())
            && (self.attributes.brick_kind.is_none()
                || matches!(self.item, Item::DryBrick | Item::BrickMud))
            && self
                .attributes
                .mold
                .is_none_or(|batch| self.item == Item::BrickMold && batch.valid())
            && self.bucket_water() <= crate::husbandry::CAPACITY
            && (self.bucket_water() == 0 || self.item == Item::WoodenBucket)
            && self.trough_stock().is_none_or(|stock| {
                self.item
                    .block()
                    .is_some_and(|state| stock.valid_for(state))
            })
            && (self.attributes.drying_ticks == 0
                || self
                    .item
                    .dries_in()
                    .is_some_and(|time| self.attributes.drying_ticks < time))
            && (self.attributes.wood_species.is_none()
                || matches!(self.item, Item::Lumber | Item::Stick | Item::TreeCutting)
                || self.item.has_wooden_handle())
            && (self.item != Item::TreeCutting || self.attributes.wood_species.is_some())
            && (self.item != Item::Lumber || self.block().is_some())
            && self
                .max_durability()
                .map_or(self.attributes.damage == 0, |limit| {
                    self.attributes.damage < limit
                })
    }

    pub const fn brick_mud(kind: crate::brickwork::BrickKind, count: u16) -> Self {
        let mut stack = Self::new(Item::BrickMud, count);
        stack.attributes.brick_kind = Some(kind);
        stack
    }

    pub const fn dry_bricks(kind: crate::brickwork::BrickKind, count: u16) -> Self {
        let mut stack = Self::new(Item::DryBrick, count);
        stack.attributes.brick_kind = Some(kind);
        stack
    }

    pub fn brick_kind(self) -> Option<crate::brickwork::BrickKind> {
        self.attributes
            .brick_kind
            .or(self.attributes.mold.map(|batch| batch.kind))
    }

    pub fn mold_batch(self) -> Option<crate::brickwork::MoldBatch> {
        self.attributes.mold
    }

    pub(crate) fn filled_mold(batch: crate::brickwork::MoldBatch) -> Self {
        let mut stack = Self::new(Item::BrickMold, 1);
        stack.attributes.mold = Some(batch);
        stack
    }

    pub(crate) fn with_drying_ticks(mut self, drying_ticks: u16) -> Self {
        self.attributes.drying_ticks = drying_ticks;
        self
    }

    pub(crate) const fn lamp_oil(self) -> u16 {
        self.attributes.lamp_oil
    }

    pub(crate) const fn with_lamp_oil(mut self, seconds: u16) -> Self {
        self.attributes.lamp_oil = seconds;
        self
    }

    pub(crate) fn mother_liquid(self) -> u16 {
        self.attributes.mother_liquid
    }

    pub(crate) fn with_mother_liquid(mut self, units: u16) -> Self {
        self.attributes.mother_liquid = units;
        self
    }

    pub fn drying_ticks(self) -> u16 {
        self.attributes.drying_ticks
    }

    pub(crate) fn with_water(mut self, water: crate::camp::WaterPortions) -> Self {
        self.attributes.water = water;
        self
    }

    pub fn bucket_water(self) -> u8 {
        self.attributes.bucket_water
    }

    pub(crate) fn with_bucket_water(mut self, amount: u8) -> Self {
        debug_assert_eq!(self.item, Item::WoodenBucket);
        debug_assert!(amount <= crate::husbandry::CAPACITY);
        self.attributes.bucket_water = amount;
        self
    }

    pub(crate) fn with_trough_stock(mut self, stock: Option<crate::TroughContents>) -> Self {
        self.attributes.trough = stock;
        self
    }

    pub(crate) fn trough_stock(self) -> Option<crate::TroughContents> {
        self.attributes.trough
    }

    pub fn water_portions(self) -> crate::camp::WaterPortions {
        self.attributes.water
    }

    pub fn is_drink(self) -> bool {
        self.consumed_item().category() == ItemCategory::Drink
    }

    pub fn is_sipped(self) -> bool {
        self.is_drink() || self.item.is_sipped_from_bowl()
    }

    pub(crate) fn consumed_item(self) -> Item {
        if self.item.water_capacity().is_some() && !self.attributes.water.is_empty() {
            self.attributes.water.cup()
        } else {
            self.item
        }
    }

    pub fn max_durability(self) -> Option<u16> {
        let base = self.item.durability()?;
        let Some(species) = self
            .attributes
            .wood_species
            .filter(|_| self.item.has_wooden_handle())
        else {
            return Some(base);
        };
        let percent = u32::from(species.properties().handle_durability);
        Some(((u32::from(base) * percent + 50) / 100).max(1) as u16)
    }

    pub fn remaining_durability(self) -> Option<u16> {
        self.max_durability()
            .map(|limit| limit.saturating_sub(self.attributes.damage))
    }

    pub(crate) fn catalog_item(item: Item, remaining: Option<u16>) -> Option<Self> {
        let damage = match remaining {
            Some(value) => item.durability()?.checked_sub(value)?,
            None => 0,
        };
        let mut stack = Self::new(item, 1);
        stack.attributes.damage = damage;
        stack.valid().then_some(stack)
    }

    pub(crate) fn single(self) -> Self {
        self.with_count(1)
    }

    pub(crate) fn with_count(self, count: u16) -> Self {
        Self { count, ..self }
    }

    pub(crate) fn take_from(entry: &mut Option<Self>, count: u16) {
        let stack = entry.as_mut().expect("caller checked the slot");
        let remainder = stack.food_suffix(count);
        *entry = (remainder.count != 0).then_some(remainder);
    }

    pub(crate) fn wear_entry(entry: &mut Option<Self>) {
        if let Some(stack) = entry
            && let Some(limit) = stack.max_durability()
        {
            stack.attributes.damage += 1;
            if stack.attributes.damage >= limit {
                *entry = None;
            }
        }
    }
}

pub const BAG_SIZE: usize = 36;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Inventory {
    slots: Vec<Option<Stack>>,
    #[serde(
        default,
        skip_serializing_if = "crate::food_freshness::FoodBook::is_disabled"
    )]
    pub(crate) food: crate::food_freshness::FoodBook,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            slots: vec![None; BAG_SIZE],
            food: Default::default(),
        }
    }
}

impl Inventory {
    pub fn slots(&self) -> &[Option<Stack>] {
        &self.slots
    }

    pub(crate) fn sort_bag(&mut self) {
        // The first nine slots are the player's fixed hotbar.
        self.food.sort_stacks(
            &mut self.slots[9..],
            crate::food_freshness::Storage::Carried,
        );
    }

    pub(crate) fn take_all(&mut self) -> Vec<Stack> {
        self.slots.iter_mut().filter_map(Option::take).collect()
    }

    pub(crate) fn slot_mut(&mut self, index: usize) -> Option<&mut Option<Stack>> {
        self.slots.get_mut(index)
    }

    pub fn count(&self, item: Item) -> u16 {
        self.slots
            .iter()
            .flatten()
            .filter(|stack| stack.item == item)
            .map(|stack| stack.count)
            .sum()
    }

    pub(crate) fn valid(&self) -> bool {
        self.slots.len() == BAG_SIZE
            && self
                .slots
                .iter()
                .flatten()
                .all(|stack| stack.valid() && self.food.valid(*stack))
    }

    /// Deposits available units and returns the amount still held by the caller.
    pub(crate) fn deposit(&mut self, stack: Stack) -> u16 {
        self.food.deposit_into(
            &mut self.slots,
            stack,
            crate::food_freshness::Storage::Carried,
        )
    }

    pub(crate) fn parts_for_actions(
        &mut self,
    ) -> (&mut [Option<Stack>], &mut crate::food_freshness::FoodBook) {
        (&mut self.slots, &mut self.food)
    }

    pub(crate) fn bag_and_food(
        &mut self,
    ) -> (&mut [Option<Stack>], &mut crate::food_freshness::FoodBook) {
        (&mut self.slots[9..], &mut self.food)
    }

    pub(crate) fn deposit_whole(&mut self, stack: Stack) -> bool {
        self.food.deposit_whole(
            &mut self.slots,
            stack,
            crate::food_freshness::Storage::Carried,
        )
    }

    pub(crate) fn held(&self, slot: usize) -> Option<Stack> {
        self.slots.get(slot).copied().flatten()
    }

    pub(crate) fn take(&mut self, slot: usize, count: u16) {
        Stack::take_from(&mut self.slots[slot], count);
    }

    pub(crate) fn wear(&mut self, slot: usize) {
        let Some(entry) = self.slots.get_mut(slot) else {
            return;
        };
        Stack::wear_entry(entry);
    }

    pub(crate) fn consume(&mut self, item: Item, count: u16) -> bool {
        if self.count(item) < count {
            return false;
        }
        let mut remaining = count;
        for slot in 0..self.slots.len() {
            let Some(stack) = self.slots[slot] else {
                continue;
            };
            if stack.item == item {
                let moved = stack.count.min(remaining);
                self.take(slot, moved);
                remaining -= moved;
                if remaining == 0 {
                    break;
                }
            }
        }
        true
    }

    pub(crate) fn craft(&mut self, recipe: &Recipe) -> Result<(), &'static str> {
        let mut trial = self.clone();
        for needed in recipe.ingredients {
            if !trial.consume(needed.item, needed.count) {
                return Err("Missing materials");
            }
        }
        for output in std::iter::once(recipe.result).chain(recipe.remainders.iter().copied()) {
            if trial.deposit(output) != 0 {
                return Err("Inventory is full");
            }
        }
        *self = trial;
        Ok(())
    }
}

pub(crate) fn deposit_to(slots: &mut [Option<Stack>], stack: Stack) -> u16 {
    deposit_with_capacity(slots, stack, stack.item.capacity())
}

pub(crate) fn deposit_with_capacity(
    slots: &mut [Option<Stack>],
    stack: Stack,
    capacity: u16,
) -> u16 {
    let mut remaining = stack.count;
    for slot in slots.iter_mut().flatten().filter(|slot| {
        slot.can_merge(stack) && slot.food_batch().is_none() && stack.food_batch().is_none()
    }) {
        let moved = remaining.min(capacity.saturating_sub(slot.count));
        slot.count += moved;
        remaining -= moved;
    }
    for empty in slots.iter_mut().filter(|slot| slot.is_none()) {
        if remaining == 0 {
            break;
        }
        let moved = remaining.min(capacity);
        *empty = Some(stack.food_suffix(stack.count - remaining).with_count(moved));
        remaining -= moved;
    }
    remaining
}

impl Inventory {
    pub(crate) fn move_to_other_section(&mut self, index: usize) {
        let Some(stack) = self.slots.get_mut(index).and_then(Option::take) else {
            return;
        };
        let target = if index < 9 {
            &mut self.slots[9..]
        } else {
            &mut self.slots[..9]
        };
        let left = self
            .food
            .deposit_into(target, stack, crate::food_freshness::Storage::Carried);
        if left != 0 {
            self.slots[index] = Some(stack.food_suffix(stack.count - left));
        }
    }
}

pub struct Recipe {
    pub ingredients: &'static [Stack],
    pub result: Stack,
    pub remainders: &'static [Stack],
}

const RETIRED_SPRING_RECIPE: usize = 8;
const RETIRED_CHEST_RECIPE: usize = 6;
static RECIPES: [Recipe; 18] = [
    Recipe {
        ingredients: &[Stack::new(Item::Log, 1)],
        result: Stack::lumber(WoodSpecies::Oak, 4),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::Lumber, 2)],
        result: Stack::new(Item::Stick, 4),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::Stone, 3), Stack::new(Item::Stick, 2)],
        result: Stack::new(Item::StonePick, 1),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::Stone, 8)],
        result: Stack::new(Item::Furnace, 1),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::Stone, 2), Stack::new(Item::Stick, 2)],
        result: Stack::new(Item::Hoe, 1),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::Wheat, 3)],
        result: Stack::new(Item::Bread, 1),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::Stone, 1), Stack::new(Item::Lumber, 1)],
        result: Stack::new(Item::SignalSwitch, 1),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::Iron, 1)],
        result: Stack::new(Item::SignalWire, 4),
        remainders: &[],
    },
    Recipe {
        ingredients: &[
            Stack::new(Item::Stone, 4),
            Stack::new(Item::Iron, 1),
            Stack::new(Item::Lumber, 2),
        ],
        result: Stack::new(Item::Actuator, 1),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::Lumber, 2)],
        result: Stack::new(Item::Cup, 1),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::WaterCup, 1), Stack::new(Item::Wheat, 1)],
        result: Stack::new(Item::Porridge, 1),
        remainders: &[Stack::new(Item::Cup, 1)],
    },
    Recipe {
        // Lab-only hopper retains the old total cost without a craftable vanilla chest.
        ingredients: &[
            Stack::new(Item::Iron, 5),
            Stack::new(Item::Stone, 4),
            Stack::new(Item::Lumber, 2),
        ],
        result: Stack::new(Item::Hopper, 1),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::Flint, 1), Stack::new(Item::Pebble, 1)],
        result: Stack::new(Item::Igniter, 1),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::BirchLog, 1)],
        result: Stack::lumber(WoodSpecies::Birch, 4),
        remainders: &[],
    },
    Recipe {
        ingredients: &[
            Stack::new(Item::Soybean, 1),
            Stack::new(Item::Wheat, 1),
            Stack::new(Item::WaterCup, 1),
        ],
        result: Stack::new(Item::Porridge, 1),
        remainders: &[Stack::new(Item::Cup, 1)],
    },
    Recipe {
        ingredients: &[
            Stack::new(Item::Fish, 1),
            Stack::new(Item::Cabbage, 1),
            Stack::new(Item::WaterCup, 1),
        ],
        result: Stack::new(Item::FishSoup, 1),
        remainders: &[Stack::new(Item::Cup, 1)],
    },
    Recipe {
        ingredients: &[Stack::new(Item::Iron, 2)],
        result: Stack::new(Item::Shears, 1),
        remainders: &[],
    },
    Recipe {
        ingredients: &[Stack::new(Item::Rice, 1), Stack::new(Item::WaterCup, 1)],
        result: Stack::new(Item::CookedRice, 1),
        remainders: &[Stack::new(Item::Cup, 1)],
    },
];

pub fn recipe_entries(item: Option<Item>) -> impl Iterator<Item = (usize, &'static Recipe)> {
    RECIPES
        .iter()
        .enumerate()
        .filter(|(_, recipe)| !recipe.result.item.is_retired())
        .filter_map(move |(index, recipe)| {
            item.is_none_or(|item| {
                recipe.result.item == item
                    || recipe.ingredients.iter().any(|stack| stack.item == item)
                    || recipe.remainders.iter().any(|stack| stack.item == item)
            })
            .then(|| {
                let id = index + usize::from(index >= RETIRED_CHEST_RECIPE);
                (id + usize::from(id >= RETIRED_SPRING_RECIPE), recipe)
            })
        })
}

pub(crate) fn recipe_by_id(id: usize) -> Option<&'static Recipe> {
    if matches!(id, RETIRED_CHEST_RECIPE | RETIRED_SPRING_RECIPE) {
        return None;
    }
    RECIPES
        .get(id - usize::from(id > RETIRED_SPRING_RECIPE) - usize::from(id > RETIRED_CHEST_RECIPE))
        .filter(|recipe| !recipe.result.item.is_retired())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_bag_keeps_inputs_when_output_cannot_fit() {
        let mut bag = Inventory {
            slots: vec![Some(Stack::new(Item::Dirt, 64)); BAG_SIZE],
            ..Default::default()
        };
        bag.slots[0] = Some(Stack::new(Item::Log, 2));
        let before = bag.clone();
        assert_eq!(bag.craft(&RECIPES[0]), Err("Inventory is full"));
        assert_eq!(bag, before);
    }

    #[test]
    fn pickup_uses_available_space_and_returns_the_rest() {
        let mut bag = Inventory {
            slots: vec![Some(Stack::new(Item::Stone, 64)); BAG_SIZE],
            ..Default::default()
        };
        bag.slots[0] = Some(Stack::new(Item::Stone, 63));
        assert_eq!(bag.deposit(Stack::new(Item::Stone, 3)), 2);
        assert_eq!(bag.slots[0].unwrap().count, 64);
    }

    #[test]
    fn recipe_query_keeps_crafting_ids_and_finds_inputs_and_outputs() {
        let related: Vec<_> = recipe_entries(Some(Item::Lumber))
            .map(|(index, _)| index)
            .collect();
        assert_eq!(related, [0, 1, 7, 10, 11, 13, 15]);
        assert_eq!(recipe_entries(Some(Item::Sand)).count(), 0);
        assert!(recipe_by_id(RETIRED_SPRING_RECIPE).is_none());
        assert!(recipe_by_id(RETIRED_CHEST_RECIPE).is_none());
        assert!(direct_item("minecraft:chest").is_none());
        assert!(recipe_entries(Some(Item::StoneBoundChest)).next().is_none());
        assert!(
            recipe_entries(None)
                .all(|(id, recipe)| std::ptr::eq(recipe_by_id(id).unwrap(), recipe))
        );
    }

    #[test]
    fn a_worn_tool_keeps_its_damage_when_removed_and_reinserted() {
        let mut bag = Inventory::default();
        let pick = Stack::new(Item::StonePick, 1);
        assert_eq!(bag.deposit(pick), 0);
        for _ in 1..pick.max_durability().unwrap() {
            bag.wear(0);
        }
        let tool = bag.held(0).unwrap().single();
        assert_eq!(tool.remaining_durability(), Some(1));
        bag.take(0, 1);
        assert_eq!(bag.deposit(tool), 0);
        assert_eq!(bag.held(0).unwrap().remaining_durability(), Some(1));
        bag.wear(0);
        assert_eq!(bag.held(0), None);
    }

    #[test]
    fn better_tools_reduce_the_time_on_hard_blocks() {
        assert_eq!(mining_ticks(STONE, None), 45);
        assert_eq!(mining_ticks(STONE, Some(Item::StonePick)), 12);
        assert_eq!(mining_ticks(WILD_GRASS, None), 1);
        assert_eq!(mining_ticks(IRON_ORE, None), 1);
    }

    #[test]
    fn crafting_commits_product_and_remainder_together() {
        let mut bag = Inventory {
            slots: vec![Some(Stack::new(Item::Stone, 64)); BAG_SIZE],
            ..Default::default()
        };
        bag.slots[0] = Some(Stack::new(Item::WaterCup, 1));
        bag.slots[1] = Some(Stack::new(Item::Wheat, 2));
        let (_, recipe) = recipe_entries(Some(Item::Porridge)).next().unwrap();
        let before = bag.clone();
        assert_eq!(bag.craft(recipe), Err("Inventory is full"));
        assert_eq!(bag, before);
        bag.slots[2] = None;
        assert_eq!(bag.craft(recipe), Ok(()));
        assert_eq!(bag.count(Item::Cup), 1);
        assert_eq!(bag.count(Item::Porridge), 1);
        assert_eq!(bag.count(Item::Wheat), 1);
        assert_eq!(bag.count(Item::WaterCup), 0);
    }
}

#[cfg(test)]
#[test]
fn every_item_has_one_unique_round_tripping_catalog_id() {
    assert_eq!(direct_item("sandbox:lumber"), Some(Item::Lumber));
    assert_eq!(direct_item("minecraft:oak_planks"), None);
    assert_eq!(direct_item("minecraft:birch_planks"), None);
    let registered: Vec<_> = catalog_items()
        .filter_map(|(id, item)| item.map(|item| (id, item)))
        .collect();
    assert_eq!(registered.len(), Item::ALL.len());
    for &item in Item::ALL {
        let id = item.id();
        assert_eq!(direct_item(id), Some(item));
        assert_eq!(
            registered
                .iter()
                .filter(|(_, entry)| *entry == item)
                .count(),
            1
        );
    }
}
