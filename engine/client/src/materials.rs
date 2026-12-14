use std::collections::BTreeMap;

use engine_core::content::{
    ACACIA_LEAVES, ACACIA_SAPLING, ANDESITE, APPLE_LEAVES, APPLE_SAPLING, BARREL, BIRCH_LEAVES,
    BIRCH_LOG, BIRCH_PLANKS, BIRCH_SAPLING, BUSH, CLAY, COAL_BLOCK, COARSE_DIRT, COPPER_BLOCK,
    CORNFLOWER, CRAFTING_TABLE, DAISY, DANDELION, DEGRADED_FARMLAND, DIAMOND_BLOCK, FARMLAND_DAMP,
    FARMLAND_WET, FERN, GENTIAN, GLASS, GLASS_PANE, GOLD_BLOCK, GRAVEL, ICE, IRIS, IRON_BLOCK,
    LAST_BLOCK, MUD, OAK_SAPLING, PODZOL, POPLAR_LEAVES, POPLAR_SAPLING, POPPY, RIPE_WATERMELON,
    RIVER_GRASS, SEA_PICKLE, SEAGRASS, SNOW, SNOW_BLOCK, SPONGE, SPRUCE_LEAVES, SPRUCE_SAPLING,
    TINTED_GLASS, TORCH, TUFF, WET_SPONGE, WOOD_SLAB, farmland_moisture, is_degraded_farmland,
    is_farmland, is_flower, is_leaves, is_sapling,
};
use engine_core::{
    AIR, BlockState, CropKind, InventorySlot, block_state,
    content::{
        ACTUATOR, ACTUATOR_ON, COAL_ORE, COBBLESTONE, CROP, DIRT, FARMLAND, FIRE, FOUNDATION,
        FROSTED_GLASS, FURNACE, FluidKind, GRASS, HOPPER, IRON_ORE, LAMP, LAVA_FLOW_MAX,
        LAVA_FLOW_MIN, LAVA_SOURCE, LEAVES, LOG, MODULE_SMELTER, OBSIDIAN, OUTPUT_BIN, PLANKS,
        RIPE_CROP, SAND, SIGNAL_SWITCH, SIGNAL_SWITCH_ON, SIGNAL_WIRE, SIGNAL_WIRE_MAX, STONE,
        WILD_GRASS, YOUNG_CROP,
    },
    content::{Item, Stack},
    crop_stage_for_block,
};

pub const TILE_EDGE: u32 = 16;
pub(crate) const LARGE_ICON_EDGE: u32 = 32;
pub(crate) const LARGE_ICON_BYTES: usize = (LARGE_ICON_EDGE * LARGE_ICON_EDGE * 4) as usize;
pub(crate) type LargeIcons = std::collections::BTreeMap<u32, Box<[u8; LARGE_ICON_BYTES]>>;
const SIDE: u32 = 0;
const TOP: u32 = 1;
const BOTTOM: u32 = 2;
const FACES: u32 = 3;
const MAX_MATERIAL_STATE: BlockState = LAST_BLOCK;
const PALETTE_LAYERS: u32 = (MAX_MATERIAL_STATE + 1) * FACES;
const CUBE_STATES: [BlockState; 11] = [
    STONE,
    DIRT,
    GRASS,
    LOG,
    LEAVES,
    PLANKS,
    SAND,
    FURNACE,
    COBBLESTONE,
    OBSIDIAN,
    CRAFTING_TABLE,
];
const LIT_FRONT: u32 = PALETTE_LAYERS + CUBE_STATES.len() as u32 * 6;
pub const BIN_LID_SIDE: u32 = LIT_FRONT + 1;
pub const BIN_LID_FACE: u32 = LIT_FRONT + 2;
pub const BIN_LATCH: u32 = LIT_FRONT + 3;
const BIN_LID_UNDER: u32 = BIN_LATCH + 7;
pub const BIN_BODY_FACES: [u32; 6] = [
    OUTPUT_BIN * FACES + BOTTOM,
    OUTPUT_BIN * FACES + TOP,
    OUTPUT_BIN * FACES + SIDE,
    BIN_LATCH + 1,
    BIN_LATCH + 2,
    BIN_LATCH + 3,
];
pub const BIN_LID_FACES: [u32; 6] = [
    BIN_LID_UNDER,
    BIN_LID_FACE,
    BIN_LID_SIDE,
    BIN_LATCH + 4,
    BIN_LATCH + 5,
    BIN_LATCH + 6,
];
const WATER_FLOW: u32 = BIN_LID_UNDER + 1;
const LAVA_FLOW: u32 = WATER_FLOW + 1;
const ITEM_START: u32 = LAVA_FLOW + 1;
pub(crate) const ITEM_TILES: &[(Item, &str, [u8; 3])] = &[
    (Item::Stick, "stick", [175, 130, 78]),
    (Item::Coal, "coal", [63, 60, 64]),
    (Item::Iron, "iron_ingot", [207, 209, 207]),
    (Item::Seeds, "wheat_seeds", [120, 154, 72]),
    (Item::Wheat, "wheat", [211, 173, 82]),
    (Item::Bread, "bread", [190, 137, 67]),
    (Item::Potato, "potato", [181, 145, 77]),
    (Item::Soybean, "soybean", [177, 161, 76]),
    (Item::Cabbage, "cabbage", [94, 148, 78]),
    (Item::SoyPorridge, "soy_porridge", [190, 174, 105]),
    (Item::Rice, "rice", [116, 151, 64]),
    (Item::Bean, "bean", [118, 151, 78]),
    (Item::Carrot, "carrot", [120, 160, 75]),
    (Item::Tomato, "tomato", [99, 151, 66]),
    (Item::Cucumber, "cucumber", [86, 128, 78]),
    (Item::Onion, "onion", [113, 149, 80]),
    (Item::Strawberry, "strawberry", [102, 155, 85]),
    (Item::Watermelon, "melon_slice", [85, 134, 68]),
    (Item::Peanut, "peanut", [129, 144, 72]),
    (Item::WhiteMushroom, "white_mushroom", [208, 196, 175]),
    (Item::Kelp, "kelp", [62, 125, 67]),
    (Item::Beef, "beef", [174, 70, 70]),
    (Item::CookedBeef, "cooked_beef", [124, 69, 50]),
    (Item::RawBeefSteak, "raw_beef_steak", [163, 69, 61]),
    (Item::RoastedBeefSteak, "roasted_beef_steak", [116, 64, 50]),
    (Item::Mutton, "mutton", [177, 94, 85]),
    (Item::Pork, "porkchop", [197, 125, 113]),
    (Item::CookedPork, "cooked_porkchop", [153, 94, 59]),
    (Item::RawChicken, "chicken", [205, 162, 97]),
    (Item::CookedChicken, "cooked_chicken", [181, 113, 57]),
    (Item::Fish, "freshwater_fish", [87, 147, 163]),
    (Item::Egg, "egg", [219, 205, 174]),
    (Item::MilkCup, "milk_cup", [233, 222, 196]),
    (Item::Wool, "wool", [227, 223, 207]),
    (Item::Leather, "leather", [147, 92, 54]),
    (Item::LeatherStrip, "leather", [150, 92, 52]),
    (Item::LeatherMesh, "string", [148, 106, 67]),
    (Item::SeedBag, "brown_bundle", [144, 102, 64]),
    (Item::FishStew, "fish_stew", [139, 161, 112]),
    (Item::Apple, "apple", [194, 66, 55]),
    (Item::Shears, "shears", [155, 151, 141]),
    (Item::Charcoal, "charcoal", [73, 63, 60]),
    (Item::CopperIngot, "copper_ingot", [218, 123, 78]),
    (Item::GoldIngot, "gold_ingot", [251, 207, 74]),
    (Item::Flint, "flint", [72, 76, 83]),
    (Item::ClayBall, "clay_ball", [156, 166, 176]),
    (Item::Paper, "paper", [238, 232, 207]),
    (Item::Book, "book", [158, 102, 54]),
    (Item::Bowl, "bowl", [142, 91, 52]),
    (Item::GlassBottle, "glass_bottle", [180, 211, 223]),
    (Item::Bucket, "bucket", [171, 182, 192]),
    (Item::WaterBucket, "water_bucket", [69, 136, 200]),
    (Item::LavaBucket, "lava_bucket", [217, 89, 25]),
    (Item::Snowball, "snowball", [237, 245, 251]),
    (Item::Compass, "compass_16", [176, 64, 55]),
    (Item::Seagrass, "seagrass", [82, 153, 70]),
    (Item::SeaPickle, "sea_pickle", [154, 169, 61]),
    (Item::StonePick, "stone_pickaxe", [137, 142, 143]),
    (Item::StoneAxe, "stone_axe", [137, 142, 143]),
    (Item::StoneShovel, "stone_shovel", [137, 142, 143]),
    (Item::Hoe, "stone_hoe", [137, 142, 143]),
    (Item::WorkHelmet, "sandbox_work_helmet", [177, 192, 199]),
    (Item::WorkCoat, "sandbox_work_coat", [147, 163, 168]),
    (Item::WorkLeggings, "sandbox_work_leggings", [132, 150, 160]),
    (Item::WorkBoots, "sandbox_work_boots", [120, 141, 153]),
    (Item::Cup, "sandbox_cup", [167, 119, 78]),
    (Item::WaterCup, "sandbox_water_cup", [100, 158, 185]),
    (Item::Waterskin, "waterskin", [123, 82, 46]),
    (Item::HomestyleMeal, "homestyle_meal", [147, 122, 63]),
    (Item::DriedVegetables, "dried_vegetables", [142, 113, 45]),
    (Item::Porridge, "sandbox_porridge", [210, 170, 98]),
    (Item::RoastedMeat, "cooked_beef", [124, 69, 50]),
    (Item::MeatSoup, "sandbox_meat_soup", [158, 107, 72]),
    (Item::FishSoup, "sandbox_fish_soup", [158, 132, 91]),
    (Item::DriedFruit, "sandbox_dried_fruit", [189, 112, 43]),
    (
        Item::MixedBeanPrep,
        "sandbox_mixed_bean_prep",
        [113, 139, 61],
    ),
    (Item::RicePorridge, "rice_porridge", [228, 205, 158]),
    (Item::EmergencyRation, "cookie", [200, 142, 73]),
    (Item::Igniter, "flint_and_steel", [130, 135, 143]),
    (Item::Hopper, "hopper", [106, 111, 118]),
    (Item::GrassFiber, "grass_fiber", [0; 3]),
    (Item::GrassCord, "grass_cord", [0; 3]),
    (Item::Pebble, "pebble", [0; 3]),
    (Item::T0Leaf, "t0_leaf", [0; 3]),
    (Item::Bark, "bark", [0; 3]),
    (Item::DryGrass, "dry_grass", [0; 3]),
    (Item::CrudeStoneTool, "crude_stone_tool", [0; 3]),
    (Item::StoneKnife, "stone_knife", [0; 3]),
    (Item::StoneScythe, "stone_scythe", [88, 86, 80]),
    (Item::RawCompost, "raw_compost", [95, 63, 32]),
    (Item::WoodenWheelHub, "wooden_wheel_hub", [117, 80, 47]),
    (Item::WoodenDamKit, "wooden_dam_kit", [133, 102, 67]),
    (Item::ButcherKnife, "butcher_knife", [164, 164, 154]),
    (Item::CompressedBiscuit, "compressed_biscuit", [0; 3]),
    (Item::GrainPotatoDough, "flatbread", [0; 3]),
    (Item::GrainPotatoCrisp, "flatbread", [0; 3]),
    (Item::GrainPotatoFlour, "coarse_flour", [0; 3]),
    (Item::BoiledMixedBeans, "soy_porridge", [0; 3]),
    (Item::CrispMixedBeans, "soy_pulp", [0; 3]),
    (Item::CookedBeanFlour, "coarse_flour", [0; 3]),
    (Item::VegetableMushroomMix, "fruit_plate", [0; 3]),
    (Item::DriedVegetableMushrooms, "dried_vegetables", [0; 3]),
    (Item::VegetableMushroomFlour, "coarse_flour", [0; 3]),
    (Item::ConcentratedFruitPaste, "sugared_strawberries", [0; 3]),
    (Item::RationDough, "flatbread", [0; 3]),
    (Item::BakedRation, "compressed_biscuit", [0; 3]),
    (Item::GrainPotatoMash, "soy_porridge", [0; 3]),
    (Item::SweetBeanMash, "soy_porridge", [0; 3]),
    (Item::VegetableMushroomSoup, "fish_stew", [0; 3]),
    (Item::FishVegetableSoup, "fish_stew", [0; 3]),
    (Item::BeanFlatbreadDough, "flatbread", [0; 3]),
    (Item::BeanFlatbread, "flatbread", [0; 3]),
    (Item::VegetableCrispDough, "flatbread", [0; 3]),
    (Item::VegetableCrisp, "flatbread", [0; 3]),
    (Item::JamBread, "flatbread", [0; 3]),
    (Item::JamFreshCheese, "fruit_plate", [0; 3]),
    (Item::WetJar, "wet_jar", [0; 3]),
    (Item::WetPot, "wet_pot", [0; 3]),
    (Item::DryJar, "dry_jar", [0; 3]),
    (Item::DryPot, "dry_pot", [0; 3]),
    (Item::FireDrill, "fire_drill", [0; 3]),
    (Item::CeramicJar, "clay_jar", [0; 3]),
    (Item::CeramicPot, "ceramic_pot", [0; 3]),
    (Item::CookingRack, "cooking_rack", [0; 3]),
    (Item::BoiledWaterCup, "boiled_water_cup", [0; 3]),
    (Item::BakedPotato, "baked_potato", [0; 3]),
    (Item::RoastedFish, "roasted_fish", [0; 3]),
    (
        Item::RoastedFishFillet,
        "roasted_fish_fillet",
        [177, 119, 75],
    ),
    (Item::RoastedEgg, "roasted_egg", [0; 3]),
    (Item::RoastedMutton, "roasted_mutton", [0; 3]),
    (
        Item::RoastedBoneInMutton,
        "roasted_bone_in_mutton",
        [143, 77, 55],
    ),
    (Item::StrawBed, "straw_bed", [0; 3]),
    (Item::WetBrick, "wet_brick", [0; 3]),
    (Item::DryBrick, "dry_brick", [0; 3]),
    (Item::FiredBrick, "fired_brick", [0; 3]),
    (Item::RefractoryBrick, "refractory_brick", [0; 3]),
    (Item::FruitPlate, "fruit_plate", [0; 3]),
    (Item::StoneFishingSpear, "stone_fishing_spear", [0; 3]),
    (Item::StoneHammer, "stone_hammer", [0; 3]),
    (Item::StoneChisel, "stone_chisel", [0; 3]),
    (Item::CopperChisel, "copper_chisel", [156, 98, 57]),
    (Item::CoarseFlour, "coarse_flour", [0; 3]),
    (Item::FlourScreen, "flour_screen", [178, 153, 116]),
    (Item::FineFlour, "fine_flour", [231, 218, 196]),
    (Item::WheatBran, "wheat_bran", [158, 116, 72]),
    (Item::SoySlurry, "soy_slurry", [235, 225, 187]),
    (Item::PotatoSlurry, "potato_slurry", [203, 179, 123]),
    (Item::SoyPulp, "soy_pulp", [190, 161, 118]),
    (Item::PotatoPulp, "potato_pulp", [160, 136, 94]),
    (Item::Flatbread, "flatbread", [0; 3]),
    (Item::FishMeat, "fish_fillet", [0; 3]),
    (Item::BoneInMutton, "bone_in_mutton", [0; 3]),
    (Item::BoneBlank, "bone_blank", [0; 3]),
    (Item::CottonBoll, "cotton_boll", [225, 209, 178]),
    (Item::CottonLint, "cotton_lint", [235, 228, 204]),
    (Item::SugarCane, "sugar_cane", [131, 158, 65]),
    (Item::WheatSheaf, "wheat_sheaf", [182, 143, 55]),
    (Item::MixedSeedBatch, "mixed_seed_batch", [196, 158, 99]),
    (Item::WheatChaff, "wheat_chaff", [205, 170, 110]),
    (Item::LongStraw, "long_straw", [208, 170, 71]),
    (Item::FiberPaper, "paper", [221, 213, 182]),
    (Item::WritingStylus, "writing_stylus", [128, 89, 53]),
    (Item::PaperAndPen, "paper_and_pen", [200, 178, 139]),
    (Item::HandSpindle, "hand_spindle", [170, 136, 85]),
    (Item::CottonThread, "cotton_thread", [237, 224, 189]),
    (Item::CottonCloth, "cotton_cloth", [217, 204, 178]),
    (Item::FilterCloth, "filter_cloth", [212, 206, 179]),
    (Item::CaneJuiceCup, "cane_juice_cup", [165, 160, 91]),
    (Item::PeanutOil, "peanut_oil", [222, 159, 65]),
    (Item::CottonseedOil, "cottonseed_oil", [202, 178, 68]),
    (Item::PeanutOilCake, "peanut_oil_cake", [155, 110, 74]),
    (Item::CaneFiber, "cane_fiber", [186, 159, 102]),
    (Item::RawSugar, "raw_sugar", [190, 138, 66]),
    (
        Item::SugaredStrawberries,
        "sugared_strawberries",
        [218, 82, 78],
    ),
];
const CROP_START: u32 = ITEM_START + ITEM_TILES.len() as u32;
const IGNITER_PIXELS: [&[u8; 16]; 16] = [
    b"................",
    b"....##..........",
    b"...#SS#.........",
    b"..#SS#s#........",
    b"..#S#.##........",
    b"..#S#...........",
    b"..#S#...........",
    b"..#s#.#....#....",
    b"..#sS#S#..#G#...",
    b"...#sS#..##G##..",
    b"....##..#gGG##..",
    b".......#gGg##G#.",
    b".......#GGg###..",
    b".......##g###...",
    b"........####....",
    b"................",
];
const SLOT_HINT_START: u32 = CROP_START + 8;
pub const CRACK_START: u32 = SLOT_HINT_START + 5;
pub const CRACK_STAGES: u32 = 10;
pub(crate) const ANIMAL_TILES: u32 = CRACK_START + CRACK_STAGES;
const SEED_START: u32 = ANIMAL_TILES + crate::animal_art::SKIN_PARTS.len() as u32 * 6;
pub(crate) const MELON_VINE: u32 = SEED_START + CropKind::ALL.len() as u32 - 1;
const STATUS_START: u32 = MELON_VINE + 1;
const STATUS_ART: &[(engine_core::StatusKind, &[u8])] = &[
    (
        engine_core::StatusKind::WaterborneIllness,
        visual_bytes!("engine/t0/status-thirst-illness.png"),
    ),
    (
        engine_core::StatusKind::Tired,
        visual_bytes!("engine/t0/status-tired.png"),
    ),
    (
        engine_core::StatusKind::Exhausted,
        visual_bytes!("engine/t0/status-exhausted.png"),
    ),
    (
        engine_core::StatusKind::Wet,
        visual_bytes!("engine/t0/status-wet.png"),
    ),
    (
        engine_core::StatusKind::Chilled,
        visual_bytes!("engine/t0/status-cold.png"),
    ),
    (
        engine_core::StatusKind::Warm,
        visual_bytes!("engine/t0/status-warm.png"),
    ),
    (
        engine_core::StatusKind::ColdIllness,
        visual_bytes!("engine/t0/status-cold-illness.png"),
    ),
    (
        engine_core::StatusKind::Saturated,
        visual_bytes!("engine/t0/status-saturated.png"),
    ),
    (
        engine_core::StatusKind::WellRested,
        visual_bytes!("engine/t0/status-exhausted.png"),
    ),
    (
        engine_core::StatusKind::Thirsty,
        visual_bytes!("engine/t0/status-thirsty.png"),
    ),
    (
        engine_core::StatusKind::Dehydrated,
        visual_bytes!("engine/t0/status-dehydration.png"),
    ),
    (
        engine_core::StatusKind::Malnourished,
        visual_bytes!("engine/t0/status-malnutrition.png"),
    ),
];
const VITAL_START: u32 = STATUS_START + STATUS_ART.len() as u32;
const VITAL_ART: [&[u8]; 4] = [
    visual_bytes!("engine/t0/vital-health.png"),
    visual_bytes!("engine/t0/vital-food.png"),
    visual_bytes!("engine/t0/vital-condition.png"),
    visual_bytes!("engine/t0/vital-hydration.png"),
];

#[derive(Clone, Copy)]
pub(crate) enum VitalIcon {
    Health,
    Food,
    Condition,
    Hydration,
}

impl VitalIcon {
    pub(crate) const fn tile(self) -> u32 {
        VITAL_START + self as u32
    }
}

pub(crate) const BOWL_WOOD: u32 = VITAL_START + VITAL_ART.len() as u32;
const BOUND_ICON_START: u32 = BOWL_WOOD + 1;
const MEAL_SURFACE_START: u32 = BOUND_ICON_START
    + (crate::visual_assets::ICONS.len() + crate::visual_assets::LARGE_ICONS.len()) as u32;
const FORMED_TEXTURE_START: u32 =
    MEAL_SURFACE_START + crate::visual_assets::MEAL_SURFACES.len() as u32;
pub(crate) const CHARACTER_MODEL_START: u32 =
    FORMED_TEXTURE_START + crate::visual_assets::FORMED_TEXTURES.len() as u32;
pub const PLAYER_SKIN_START: u32 = CHARACTER_MODEL_START + crate::character_assets::LAYERS;
pub const PLAYER_SKIN_TILES: u32 = 6 * 6;
const PLAYER_SKIN_LAYERS: u32 = 3 * PLAYER_SKIN_TILES;
pub const TILE_LAYERS: u32 = PLAYER_SKIN_START + PLAYER_SKIN_LAYERS;

pub(crate) fn formed_layer(palette: BlockState) -> Option<u32> {
    crate::visual_assets::FORMED_TEXTURES
        .iter()
        .position(|&(state, _)| state == palette)
        .map(|index| FORMED_TEXTURE_START + index as u32)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PlayerSkin {
    #[default]
    Explorer,
    Prospector,
    Technician,
    Steve,
    Local,
    Model(usize),
}

impl PlayerSkin {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "explorer" => Some(Self::Explorer),
            "prospector" => Some(Self::Prospector),
            "technician" => Some(Self::Technician),
            "steve" => Some(Self::Steve),
            id => crate::character_assets::models()
                .iter()
                .position(|character| character.id == id)
                .map(Self::Model),
        }
    }

    pub fn next(self, has_steve: bool, has_local: bool) -> Self {
        let after_models = || {
            if has_steve {
                Self::Steve
            } else if has_local {
                Self::Local
            } else {
                Self::Explorer
            }
        };
        let models = crate::character_assets::models();
        match self {
            Self::Explorer => Self::Prospector,
            Self::Prospector => Self::Technician,
            Self::Technician if !models.is_empty() => Self::Model(0),
            Self::Model(index) if index + 1 < models.len() => Self::Model(index + 1),
            Self::Technician | Self::Model(_) => after_models(),
            Self::Steve if has_local => Self::Local,
            Self::Steve | Self::Local => Self::Explorer,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Explorer => "Explorer",
            Self::Prospector => "Prospector",
            Self::Technician => "Technician",
            Self::Steve => "Steve",
            Self::Local => "Local skin",
            Self::Model(index) => &crate::character_assets::models()[index].name,
        }
    }

    pub fn first_tile(self) -> u32 {
        let slot = match self {
            Self::Explorer | Self::Model(_) => 0,
            Self::Prospector => 1,
            Self::Technician => 2,
            Self::Steve => 3,
            Self::Local => 4,
        };
        PLAYER_SKIN_START + slot * PLAYER_SKIN_TILES
    }
}

pub(crate) fn animal_tile(part: crate::animal_art::AnimalPart) -> u32 {
    ANIMAL_TILES + part as u32 * 6
}
// Each digit marks the stage when that part of the fracture appears.
const CRACK_PATTERN: [[u8; 16]; 16] = [
    *b"9...............",
    *b"99....3.........",
    *b"..9...3.........",
    *b"..9...3.........",
    *b"...1..3.........",
    *b"....1.3.......4.",
    *b".....11......4..",
    *b".......0..444...",
    *b"...6666.04...8..",
    *b"...6....0....888",
    *b"666......22.....",
    *b".........5.2....",
    *b"........5...277.",
    *b"........5......7",
    *b"........5.......",
    *b".......5........",
];
// Draw one half so equipment sprites and their slot hints have matching, symmetric silhouettes.
const GEAR_PIXELS: [[[u8; 8]; 16]; 4] = [
    [
        *b"........",
        *b"........",
        *b".....ooo",
        *b"...oolll",
        *b"..olhhll",
        *b"..ollmmm",
        *b"..olmmss",
        *b"..omssdd",
        *b"..olaaav",
        *b".odlsmmm",
        *b".odssddd",
        *b"..oooooo",
        *b"........",
        *b"........",
        *b"........",
        *b"........",
    ],
    [
        *b"........",
        *b"........",
        *b"...oo...",
        *b"..olso..",
        *b".olhlsoo",
        *b".ohllmsm",
        *b".ollmssm",
        *b".odsmsmm",
        *b"..o.lmss",
        *b"....olmm",
        *b"....olma",
        *b"....olms",
        *b"....omsd",
        *b"....oddd",
        *b"....oooo",
        *b"........",
    ],
    [
        *b"........",
        *b"........",
        *b"...ooooo",
        *b"..olhlll",
        *b"..ovaaav",
        *b"..ollmmm",
        *b"..olmso.",
        *b"..olmso.",
        *b"..olmso.",
        *b"..olmdo.",
        *b"..olmdo.",
        *b"..omsdo.",
        *b"..odddo.",
        *b"..ooooo.",
        *b"........",
        *b"........",
    ],
    [
        *b"........",
        *b"........",
        *b"........",
        *b"...oooo.",
        *b"...olho.",
        *b"...ollo.",
        *b"...olmo.",
        *b"...olmo.",
        *b"..ollmo.",
        *b".olhlmo.",
        *b".ollmdo.",
        *b".odssdo.",
        *b"..ooooo.",
        *b"........",
        *b"........",
        *b"........",
    ],
];

fn gear_color(ink: u8) -> [u8; 4] {
    match ink {
        b'.' => [0; 4],
        b'o' => [44, 48, 51, 255],
        b'd' => [75, 84, 89, 255],
        b's' => [111, 125, 133, 255],
        b'm' => [152, 165, 171, 255],
        b'l' => [194, 207, 210, 255],
        b'h' => [232, 239, 239, 255],
        b'a' => [206, 153, 83, 255],
        b'v' => [125, 90, 50, 255],
        _ => unreachable!("unknown gear pixel"),
    }
}

pub fn slot_hint_tile(slot: InventorySlot) -> Option<u32> {
    match slot {
        InventorySlot::Equipment(index) if index < GEAR_PIXELS.len() => {
            Some(SLOT_HINT_START + index as u32)
        }
        InventorySlot::Offhand => Some(SLOT_HINT_START + GEAR_PIXELS.len() as u32),
        _ => None,
    }
}

pub fn wheat_layer(stage: u8) -> u32 {
    CROP_START + u32::from(stage)
}
pub fn crop_layer(kind: CropKind, stage: u8) -> u32 {
    if kind == CropKind::Wheat {
        wheat_layer(stage)
    } else {
        face_layer(kind.cultivated_block(stage), 0)
    }
}

pub(crate) const MAX_FILE_BYTES: usize = 64 * 1024;
pub const TILE_BYTES: usize = (TILE_EDGE * TILE_EDGE * 4) as usize;
const PLAYER_SKIN: &[u8; TILE_BYTES * PLAYER_SKIN_LAYERS as usize] =
    visual_bytes!("engine/player-workwear.rgba");

pub const CUBE_FACES: [(&str, [i32; 3]); 6] = [
    ("down", [0, -1, 0]),
    ("up", [0, 1, 0]),
    ("north", [0, 0, -1]),
    ("south", [0, 0, 1]),
    ("west", [-1, 0, 0]),
    ("east", [1, 0, 0]),
];

type Rgba = [u8; 4];

pub fn status_icon(kind: engine_core::StatusKind) -> Option<u32> {
    STATUS_ART
        .iter()
        .position(|(candidate, _)| *candidate == kind)
        .map(|index| STATUS_START + index as u32)
}

pub fn face_layer(state: BlockState, normal_y: i32) -> u32 {
    let state = engine_core::kitchen::Fixture::decode(state).map_or(state, |(fixture, _)| {
        fixture.state(engine_core::HorizontalFacing::North)
    });
    let state = if engine_core::shelter::is_part(state) {
        if engine_core::shelter::is_post(state) {
            engine_core::content::SHELTER_POST
        } else {
            engine_core::content::SHELTER_ROOF
        }
    } else if let Some(lamp) = engine_core::lamp::LampState::for_block(state) {
        lamp.model()
    } else if engine_core::content::irrigation_brick_facing(state).is_some() {
        if normal_y == 0 {
            engine_core::content::IRRIGATION_BRICK
        } else {
            engine_core::content::PAVING_BRICKS
        }
    } else if let Some((base, _)) = engine_core::content::livestock_fixture(state) {
        base
    } else if state == engine_core::content::WOODEN_BOX {
        PLANKS
    } else if engine_core::fence::is_fence(state) {
        engine_core::content::WOOD_FENCE
    } else if engine_core::large_kiln::bellows_facing(state).is_some() {
        engine_core::content::WOODEN_BELLOWS
    } else if let Some((_, lit)) = engine_core::oven::facing(state) {
        if lit {
            engine_core::content::BRICK_OVEN_LIT
        } else {
            engine_core::content::BRICK_OVEN
        }
    } else if state == engine_core::content::LARGE_GRAIN_JAR_OPEN {
        engine_core::content::LARGE_GRAIN_JAR
    } else if state == engine_core::content::WET_GRAIN_JAR {
        engine_core::content::WET_JAR_BLOCK
    } else if state == engine_core::content::DRY_GRAIN_JAR {
        engine_core::content::DRY_JAR_BLOCK
    } else if engine_core::farmstead::is_waterwheel(state) {
        engine_core::content::WOODEN_WATERWHEEL
    } else if engine_core::farmstead::timber::is_part(state) {
        engine_core::content::WOOD_TIMBER_MACHINE
    } else if engine_core::content::is_brick_mold(state) {
        engine_core::content::BRICK_MOLD
    } else if let Some((phase, _)) = engine_core::content::brick_dryer_core(state) {
        if phase == engine_core::content::BRICK_DRYER_CORE_LIT {
            phase
        } else {
            engine_core::content::BRICK_DRYER_CORE
        }
    } else if let Some((phase, _)) = engine_core::content::brick_charcoal_pit(state)
        .or_else(|| engine_core::content::large_kiln_core(state))
    {
        phase
    } else if engine_core::content::is_stone_stove(state) {
        engine_core::content::STONE_STOVE
    } else if engine_core::kitchen::is_kitchen(state) {
        engine_core::content::KITCHEN_TABLE
    } else if engine_core::farmstead::mixing::is_vat(state) {
        engine_core::content::FERTILIZER_VAT
    } else if engine_core::farmstead::breeding::is_recording(state) {
        engine_core::content::BREEDING_TABLE_RECORDING
    } else if engine_core::farmstead::breeding::is_part(state) {
        engine_core::content::BREEDING_TABLE
    } else {
        engine_core::content::oriented_farm_model(state).unwrap_or(state)
    };
    let state = if state <= MAX_MATERIAL_STATE {
        state
    } else {
        AIR
    };
    state * FACES
        + match normal_y {
            1 => TOP,
            -1 => BOTTOM,
            _ => SIDE,
        }
}

pub fn is_blended_layer(layer: u32) -> bool {
    if layer >= PALETTE_LAYERS {
        return layer == WATER_FLOW;
    }
    let state = layer / FACES;
    matches!(
        state,
        FROSTED_GLASS | GLASS | GLASS_PANE | TINTED_GLASS | ICE
    ) || FluidKind::at(state) == Some(FluidKind::Water)
}

pub fn item_tile(item: Item) -> Option<u32> {
    ITEM_TILES
        .iter()
        .position(|&(entry, _, _)| item == entry)
        .map(|index| ITEM_START + index as u32)
        .or_else(|| {
            bound_icon_items()
                .position(|entry| entry == item)
                .map(|index| BOUND_ICON_START + index as u32)
        })
}

pub(crate) fn bound_icon_items() -> impl Iterator<Item = Item> {
    crate::visual_assets::ICONS
        .iter()
        .map(|&(item, _)| item)
        .chain(
            crate::visual_assets::LARGE_ICONS
                .iter()
                .map(|&(item, _)| item),
        )
}

pub(crate) fn is_item_icon_layer(layer: u32) -> bool {
    (ITEM_START..CROP_START).contains(&layer)
        || (BOUND_ICON_START..MEAL_SURFACE_START).contains(&layer)
}

pub(crate) fn default_large_icons() -> LargeIcons {
    crate::visual_assets::LARGE_ICONS
        .iter()
        .map(|&(item, rgba)| (item_tile(item).expect("bound item layer"), Box::new(*rgba)))
        .collect()
}

pub(crate) fn large_icon_or<'a>(
    large_icons: &'a LargeIcons,
    layer: u32,
    base: &'a [u8],
) -> &'a [u8] {
    large_icons
        .get(&layer)
        .map_or(base, |image| image.as_slice())
}

pub fn item_sprite(item: Item) -> Option<u32> {
    item_tile(item).or_else(|| {
        match item {
            Item::SievedSand => return Some(face_layer(SAND, 1)),
            Item::SievedClay => return Some(face_layer(engine_core::content::CLAY, 1)),
            _ => {}
        }
        item.block()
            .filter(|&state| {
                engine_core::content::is_plant(state) || matches!(state, TORCH | GLASS_PANE)
            })
            .map(|state| surface_layer(state, [0, 0, -1], false))
    })
}

pub(crate) fn item_preview_block(item: Item) -> Option<BlockState> {
    block_state(item.id())
        .filter(|&state| crate::visual_assets::world_model(state).is_some())
        .or_else(|| item.block())
}

pub(crate) fn stack_preview_block(stack: Stack) -> Option<BlockState> {
    if stack.item == Item::Lumber {
        stack.block()
    } else {
        item_preview_block(stack.item)
    }
}

pub(crate) fn validate_inventory_visuals() -> Result<(), Box<dyn std::error::Error>> {
    let atlas = crate::resource_pack::PackSource::load_default()?;
    let missing = missing_inventory_visuals(&atlas.pixels, &atlas.large_icons);
    if !missing.is_empty() {
        return Err(format!("Missing inventory icon or model: {}", missing.join(", ")).into());
    }
    Ok(())
}

fn missing_inventory_visuals(pixels: &[u8], large_icons: &LargeIcons) -> Vec<&'static str> {
    Item::ALL
        .iter()
        .copied()
        .filter(|item| !item.is_retired())
        .filter_map(|item| {
            let stack = Stack::new(item, 1);
            let available = if let Some(layer) = inventory_sprite(stack) {
                let start = layer as usize * TILE_BYTES;
                pixels.get(start..start + TILE_BYTES).is_some_and(|tile| {
                    large_icon_or(large_icons, layer, tile)
                        .chunks_exact(4)
                        .any(|rgba| rgba[3] != 0)
                })
            } else {
                item_preview_block(item).is_some()
            };
            (!available).then_some(item.id())
        })
        .collect()
}

pub(crate) fn meal_surface_layer(item: Item) -> Option<u32> {
    crate::visual_assets::MEAL_SURFACES
        .iter()
        .position(|&(meal, _)| meal == item)
        .map(|index| MEAL_SURFACE_START + index as u32)
}

pub(crate) fn pot_surface_layer(item: Item) -> Option<u32> {
    meal_surface_layer(item).or_else(|| match item {
        Item::RawSugar => Some(face_layer(SAND, 1)),
        Item::FineSalt => Some(face_layer(engine_core::content::SALTY_SAND, 1)),
        Item::CaneJuiceCup => Some(face_layer(FluidKind::Water.source(), 1)),
        _ => None,
    })
}

pub fn seed_layer(crop: CropKind) -> u32 {
    if crop == CropKind::Wheat {
        item_tile(Item::Seeds).expect("wheat seed tile")
    } else {
        SEED_START + crop as u32 - 1
    }
}

pub fn stack_sprite(stack: Stack) -> Option<u32> {
    stack
        .seed_line()
        .map(|line| seed_layer(line.crop))
        .or_else(|| item_sprite(stack.item))
}

pub(crate) fn inventory_sprite(stack: Stack) -> Option<u32> {
    if stack.item == Item::StrawBed
        || stack.item.block().is_some_and(|state| {
            engine_core::content::carcass_item(state).is_some()
                || engine_core::content::is_trough(state)
        })
    {
        return None;
    }
    stack_sprite(stack)
}

pub fn flow_layer(kind: FluidKind) -> u32 {
    match kind {
        FluidKind::Water => WATER_FLOW,
        FluidKind::Lava => LAVA_FLOW,
    }
}

pub fn surface_layer(state: BlockState, normal: [i32; 3], lit: bool) -> u32 {
    if let Some(facing) = engine_core::content::irrigation_brick_facing(state) {
        let material = if normal == facing.front() {
            engine_core::content::IRRIGATION_BRICK
        } else {
            engine_core::content::PAVING_BRICKS
        };
        return face_layer(material, normal[1]);
    }
    if state == engine_core::content::APPLE_FRUIT_SITE {
        return face_layer(engine_core::content::APPLE_LEAVES, normal[1]);
    }
    if state == engine_core::content::CHARCOAL_COVER {
        return face_layer(engine_core::content::DIRT, normal[1]);
    }
    if let Some((phase, direction)) = engine_core::content::kiln_core(state) {
        let material = if normal == engine_core::HorizontalFacing::ALL[direction].front() {
            phase
        } else {
            match phase {
                engine_core::content::KILN_CORE => engine_core::content::WET_ADOBE,
                engine_core::content::KILN_CORE_DRY => engine_core::content::DRY_ADOBE,
                _ => engine_core::content::FIRED_ADOBE,
            }
        };
        return face_layer(material, normal[1]);
    }
    let state = if let Some(level) = farmland_moisture(state) {
        if normal[1] != 1 {
            FARMLAND
        } else if is_degraded_farmland(state) {
            DEGRADED_FARMLAND + [0, 1, 4][farmland_tone(level)]
        } else {
            [FARMLAND, FARMLAND_DAMP, FARMLAND_WET][farmland_tone(level)]
        }
    } else if state == RIVER_GRASS {
        SEAGRASS
    } else {
        state
    };
    if state == FURNACE && lit && normal == [0, 0, -1] {
        return LIT_FRONT;
    }
    if let Some(index) = CUBE_STATES.iter().position(|&entry| entry == state)
        && let Some(face) = CUBE_FACES.iter().position(|&(_, vector)| vector == normal)
    {
        return PALETTE_LAYERS + index as u32 * 6 + face as u32;
    }
    face_layer(state, normal[1])
}

fn farmland_tone(level: u8) -> usize {
    match level {
        0 => 0,
        1..=3 => 1,
        _ => 2,
    }
}

pub fn bin_layer(normal: [i32; 3], lid: bool) -> u32 {
    let face = CUBE_FACES
        .iter()
        .position(|&(_, direction)| direction == normal)
        .expect("bin model uses axis-aligned faces");
    if lid {
        BIN_LID_FACES[face]
    } else {
        BIN_BODY_FACES[face]
    }
}

pub(crate) fn bin_tile_size(layer: u32) -> [usize; 2] {
    if layer == BIN_LATCH {
        [2, 4]
    } else if BIN_BODY_FACES[..2].contains(&layer) || BIN_LID_FACES[..2].contains(&layer) {
        [14, 14]
    } else if BIN_BODY_FACES[2..].contains(&layer) {
        [14, 10]
    } else {
        debug_assert!(BIN_LID_FACES[2..].contains(&layer));
        [14, 5]
    }
}

pub(crate) fn color_birch_leaves(pixels: &mut [u8]) {
    for (_, normal) in CUBE_FACES {
        let source = surface_layer(LEAVES, normal, false) as usize * TILE_BYTES;
        let target = surface_layer(BIRCH_LEAVES, normal, false) as usize * TILE_BYTES;
        for offset in (0..TILE_BYTES).step_by(4) {
            let [r, g, b, a] = pixels[source + offset..source + offset + 4]
                .try_into()
                .expect("RGBA leaf texel");
            let tint =
                |channel: u8, percent: u16| ((u16::from(channel) * percent / 100).min(255)) as u8;
            pixels[target + offset..target + offset + 4].copy_from_slice(&[
                tint(r, 122),
                tint(g, 109),
                tint(b, 94),
                a,
            ]);
        }
    }
}

pub fn default_pixels() -> Vec<u8> {
    bake(&default_palette())
}

pub(crate) fn parse_pixels(source: &[u8]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    if source.len() > MAX_FILE_BYTES {
        return Err("material definition exceeds 64 KiB".into());
    }
    let edits: BTreeMap<String, BTreeMap<String, Vec<u8>>> = serde_json::from_slice(source)?;
    let mut palette = default_palette();
    for (name, faces) in edits {
        let state = block_state(&name)
            .filter(|&state| state != AIR && state <= MAX_MATERIAL_STATE)
            .ok_or_else(|| format!("unknown render material {name}"))?;
        for (face, color) in faces {
            let normal_y = match face.as_str() {
                "side" => 0,
                "top" => 1,
                "bottom" => -1,
                _ => return Err(format!("unknown material face {name}/{face}").into()),
            };
            let layer = face_layer(state, normal_y);
            let tile = &mut palette[layer as usize];
            *tile = match *color.as_slice() {
                [r, g, b] => [r, g, b, tile[3]],
                [r, g, b, alpha] if is_blended_layer(layer) => [r, g, b, alpha],
                _ => {
                    return Err(
                        format!("invalid RGB or blended RGBA color at {name}/{face}").into(),
                    );
                }
            };
        }
    }
    Ok(bake(&palette))
}

fn default_palette() -> [Rgba; PALETTE_LAYERS as usize] {
    std::array::from_fn(|index| {
        let state = index as u32 / FACES;
        let face = index as u32 % FACES;
        let [r, g, b] = match state {
            1 => [83, 112, 123],
            2 => [208, 193, 161],
            3 => [169, 95, 63],
            4 => [231, 163, 76],
            FOUNDATION => [91, 94, 100],
            STONE => [136, 136, 144],
            GRASS if face == TOP => [121, 156, 68],
            GRASS | DIRT => [120, 83, 58],
            LOG if face == SIDE => [120, 78, 44],
            LOG => [166, 115, 69],
            LEAVES => [77, 119, 59],
            BIRCH_LOG if face == SIDE => [211, 207, 185],
            BIRCH_LOG => [190, 159, 112],
            BIRCH_LEAVES => [106, 149, 70],
            BIRCH_PLANKS => [201, 168, 113],
            BIRCH_SAPLING => [98, 153, 64],
            DANDELION => [237, 188, 44],
            POPPY => [211, 54, 54],
            DAISY => [242, 238, 208],
            CORNFLOWER => [79, 132, 219],
            IRIS => [158, 104, 202],
            GENTIAN => [75, 75, 177],
            SPRUCE_LEAVES | SPRUCE_SAPLING => [55, 99, 77],
            POPLAR_LEAVES | POPLAR_SAPLING => [121, 157, 70],
            APPLE_LEAVES | APPLE_SAPLING => [104, 133, 61],
            ACACIA_LEAVES | ACACIA_SAPLING => [147, 148, 74],
            OAK_SAPLING => [84, 129, 61],
            COAL_ORE => [63, 57, 58],
            IRON_ORE => [178, 114, 81],
            state if engine_core::content::placed_cup_item(state).is_some() => [164, 108, 53],
            PLANKS => [178, 128, 71],
            FURNACE => [104, 98, 95],
            MODULE_SMELTER => [86, 144, 174],
            WILD_GRASS => [145, 170, 60],
            engine_core::content::KELP => [58, 124, 62],
            state if let Some(level) = farmland_moisture(state) => {
                if is_degraded_farmland(state) {
                    [[129, 109, 91], [101, 80, 64], [72, 53, 42]][farmland_tone(level)]
                } else {
                    [[129, 90, 58], [101, 66, 45], [72, 43, 31]][farmland_tone(level)]
                }
            }
            state if engine_core::content::is_butcher_rack(state) => [147, 100, 62],
            engine_core::content::COW_CARCASS => [108, 72, 52],
            engine_core::content::SHEEP_CARCASS => [196, 179, 157],
            engine_core::content::PIG_CARCASS => [180, 117, 104],
            engine_core::content::CHICKEN_CARCASS => [204, 189, 170],
            engine_core::content::CHICKEN_NEST | engine_core::content::CHICKEN_NEST_WITH_EGG => {
                [165, 125, 65]
            }
            engine_core::content::TANNING_VAT => [147, 100, 62],
            _ if engine_core::content::livestock_fixture(state).is_some() => [147, 100, 62],
            _ if engine_core::shelter::is_part(state) => [150, 107, 63],
            engine_core::content::PAVING_BRICKS => [141, 103, 78],
            _ if state >= engine_core::content::WILD_WHEAT => match crop_stage_for_block(state) {
                Some((CropKind::Wheat, _)) => [207, 159, 63],
                Some((CropKind::Potato, _)) => [94, 132, 62],
                Some((CropKind::Soybean, _)) => [126, 153, 68],
                Some((CropKind::Cabbage, _)) => [98, 152, 101],
                Some((CropKind::Rice, _)) => [144, 162, 76],
                Some((CropKind::Onion | CropKind::Carrot, _)) => [125, 166, 89],
                Some((CropKind::WhiteMushroom, _)) => [208, 196, 175],
                Some((_, _)) => [102, 151, 77],
                _ => [216, 42, 152],
            },
            CROP => [137, 168, 62],
            YOUNG_CROP => [155, 176, 67],
            RIPE_CROP => [231, 172, 73],
            SAND => [205, 175, 124],
            engine_core::content::SALTY_SAND => [216, 202, 168],
            FROSTED_GLASS => [172, 209, 204],
            LAMP => [234, 177, 96],
            OUTPUT_BIN => [163, 114, 43],
            _ if FluidKind::at(state) == Some(FluidKind::Water) => [66, 143, 174],
            SIGNAL_SWITCH => [107, 102, 128],
            SIGNAL_SWITCH_ON => [170, 132, 75],
            SIGNAL_WIRE..=SIGNAL_WIRE_MAX => {
                let strength = (state - SIGNAL_WIRE) as u8;
                [77 + strength * 10, 55 + strength * 5, 52 + strength]
            }
            ACTUATOR => [81, 99, 108],
            ACTUATOR_ON => [125, 136, 91],
            HOPPER if face == TOP => [60, 70, 77],
            HOPPER => [90, 104, 112],
            COBBLESTONE => [111, 113, 124],
            engine_core::content::ROUGH_MASONRY => [119, 113, 104],
            OBSIDIAN => [35, 25, 56],
            FIRE => [246, 101, 27],
            COARSE_DIRT => [118, 88, 65],
            PODZOL if face == TOP => [83, 64, 38],
            PODZOL => [113, 78, 54],
            MUD => [59, 57, 60],
            GRAVEL => [132, 127, 126],
            engine_core::content::SIEVE_FRAME | engine_core::content::SIEVE => [150, 107, 63],
            ANDESITE => [127, 125, 124],
            TUFF => [105, 108, 97],
            FERN | BUSH => [81, 126, 52],
            WOOD_SLAB => [178, 128, 71],
            COAL_BLOCK => [33, 32, 38],
            IRON_BLOCK => [216, 218, 221],
            COPPER_BLOCK => [190, 106, 65],
            GOLD_BLOCK => [248, 201, 46],
            DIAMOND_BLOCK => [93, 215, 207],
            GLASS | GLASS_PANE => [194, 222, 224],
            TINTED_GLASS => [83, 61, 83],
            CLAY => [152, 158, 176],
            CRAFTING_TABLE | BARREL => [152, 103, 48],
            SPONGE => [180, 177, 51],
            WET_SPONGE => [128, 145, 47],
            SEAGRASS => [55, 125, 63],
            SEA_PICKLE => [134, 163, 64],
            SNOW | SNOW_BLOCK => [237, 246, 251],
            ICE => [145, 175, 232],
            TORCH => [231, 163, 76],
            LAVA_SOURCE | LAVA_FLOW_MIN..=LAVA_FLOW_MAX => [224, 84, 16],
            _ => [216, 42, 152],
        };
        let alpha = match state {
            FROSTED_GLASS | ICE => 112,
            GLASS | GLASS_PANE => 54,
            TINTED_GLASS => 155,
            _ if FluidKind::at(state) == Some(FluidKind::Water) => 146,
            _ => 255,
        };
        [r, g, b, alpha]
    })
}

fn bake(palette: &[Rgba; PALETTE_LAYERS as usize]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((TILE_EDGE * TILE_EDGE * TILE_LAYERS * 4) as usize);
    for (layer, &base) in palette.iter().enumerate() {
        let state = layer as u32 / FACES;
        let face = layer as u32 % FACES;
        for y in 0..TILE_EDGE as i32 {
            for x in 0..TILE_EDGE as i32 {
                let grain = ((x * 29 + y * 43 + x * y * 17) % 19) - 9;
                let mut color = base;
                let light = match state {
                    GLASS | GLASS_PANE if x == 0 || x == 15 || y == 0 || y == 15 => grain + 34,
                    GRASS if face == SIDE && y < 3 + grain.rem_euclid(3) => {
                        color = palette[face_layer(GRASS, 1) as usize];
                        grain
                    }
                    LOG if face == SIDE => grain + (x % 5 - 2) * 8,
                    BIRCH_LOG if face == SIDE => {
                        if (x / 3 * 7 + y / 2 * 5).rem_euclid(13) > 10 {
                            color = [76, 71, 61, 255];
                        }
                        grain
                    }
                    LOG | BIRCH_LOG => {
                        let radius = (2 * x - 15).abs().max((2 * y - 15).abs());
                        grain
                            - match radius {
                                15 => 38,
                                11 | 5 => 25,
                                _ => 0,
                            }
                    }
                    PLANKS | BIRCH_PLANKS if y % 4 == 0 => grain - 28,
                    state if is_farmland(state) && face == TOP && x % 4 == 0 => grain - 21,
                    COAL_ORE | IRON_ORE if grain < 4 => {
                        color = palette[face_layer(STONE, 0) as usize];
                        grain
                    }
                    FURNACE | MODULE_SMELTER
                        if face == SIDE && (4..12).contains(&x) && (5..11).contains(&y) =>
                    {
                        grain - 46
                    }
                    _ if is_leaves(state) => {
                        if grain == -9 || (x + 2 * y) % 19 == 0 {
                            color[3] = 0;
                        }
                        grain * 2
                    }
                    _ if is_flower(state) => {
                        let dx = (x - 8).abs();
                        let flower = match state {
                            POPPY => (x - 8).pow(2) + (y - 4).pow(2) <= 23,
                            DAISY => {
                                dx + (y - 4).abs() <= 5
                                    && (dx < 2 || (y - 4).abs() < 2 || grain > -4)
                            }
                            CORNFLOWER => dx + (y - 4).abs() <= 4 && grain >= -6,
                            IRIS => dx + 2 * (y - 4).abs() <= 5 || (dx <= 5 && y == 2),
                            GENTIAN => 2 * dx + (y - 5).abs() <= 6,
                            _ => dx + (y - 4).abs() <= 4,
                        };
                        let stem = (7..=8).contains(&x) && y >= 6;
                        let leaf = y >= 10 && dx == 16 - y;
                        if !flower {
                            color = [81, 132, 54, if stem || leaf { 255 } else { 0 }];
                        } else if state == DAISY && dx + (y - 4).abs() <= 2 {
                            color = [232, 173, 44, 255];
                        }
                        grain
                    }
                    _ if is_sapling(state) => {
                        let dx = (x - 8).abs();
                        let crown = match state {
                            SPRUCE_SAPLING => (2..=11).contains(&y) && dx <= (y - 1) / 2,
                            POPLAR_SAPLING => 2 * dx + (y - 6).abs() <= 6,
                            ACACIA_SAPLING => dx + 2 * (y - 5).abs() <= 7,
                            _ => dx + (y - 6).abs() <= 5,
                        };
                        if !crown {
                            let trunk = (7..=8).contains(&x) && y >= 6;
                            color = [142, 128, 90, if trunk { 255 } else { 0 }];
                        }
                        grain
                    }
                    RIPE_WATERMELON if face != SIDE => {
                        color = if (x + (y / 5)) % 6 < 2 {
                            [72, 115, 45, 255]
                        } else {
                            [112, 156, 63, 255]
                        };
                        grain
                    }
                    FROSTED_GLASS if x == 0 || y == 0 || x == 15 || y == 15 => grain + 26,
                    LAMP if x < 2 || y < 2 || x > 13 || y > 13 => grain - 48,
                    OUTPUT_BIN if x == 0 || y == 0 || x == 15 || y == 15 => {
                        color = [42, 34, 24, 255];
                        grain
                    }
                    OUTPUT_BIN if face == SIDE && y % 5 == 0 => grain - 16,
                    _ if FluidKind::at(state) == Some(FluidKind::Water)
                        && (x + y * 3) % 11 == 0 =>
                    {
                        grain + 18
                    }
                    FIRE => {
                        let height = 15 - y;
                        let tip = (x * 17 + x * x * 3).rem_euclid(11) + 4;
                        if height > tip || (x - 8).abs() > 7 - height / 4 {
                            color[3] = 0;
                        } else if height <= tip / 2 {
                            color = [255, 194, 60, 255];
                        }
                        grain
                    }
                    SIGNAL_WIRE..=SIGNAL_WIRE_MAX
                        if face == TOP && ((6..10).contains(&x) || (6..10).contains(&y)) =>
                    {
                        grain + 23
                    }
                    SIGNAL_SWITCH | SIGNAL_SWITCH_ON
                        if face == TOP && (6..10).contains(&x) && (3..13).contains(&y) =>
                    {
                        grain + 46
                    }
                    ACTUATOR | ACTUATOR_ON
                        if face == SIDE && (!(3..=12).contains(&x) || !(3..=12).contains(&y)) =>
                    {
                        grain - 33
                    }
                    engine_core::content::KELP => {
                        let dx = (x - 8).abs();
                        if dx > 2 && !(dx <= 5 && (x + y) % 5 < 2) {
                            color[3] = 0;
                        }
                        grain
                    }
                    _ if crop_stage_for_block(state).is_some() => {
                        if let Some((kind, stage)) = crop_stage_for_block(state) {
                            let dx = (x - 8).abs();
                            let stem = dx <= 1 && y > 3;
                            let leaf = match kind {
                                CropKind::Wheat | CropKind::Rice => dx + (y - 4).abs() <= 3,
                                CropKind::Potato | CropKind::Carrot => {
                                    dx <= 6 && (y - 5 - dx / 2).abs() <= 2
                                }
                                CropKind::Soybean | CropKind::Bean | CropKind::Peanut => {
                                    dx + (y - 5).abs() <= 5 && y % 4 != 0
                                }
                                CropKind::Cabbage | CropKind::Watermelon | CropKind::Strawberry => {
                                    dx + (y - 8).abs() <= 6
                                }
                                CropKind::WhiteMushroom => 2 * (y - 5).abs() + dx <= 6,
                                _ => dx + (y - 6).abs() <= 5,
                            };
                            if !stem && !leaf {
                                color[3] = 0;
                            } else if stage == 7
                                && kind == CropKind::Soybean
                                && (3..=5).contains(&dx)
                            {
                                color = [156, 165, 72, 255];
                            } else if stage == 7
                                && matches!(kind, CropKind::Tomato | CropKind::Strawberry)
                                && (3..=4).contains(&dx)
                                && (8..=9).contains(&y)
                            {
                                color = [193, 67, 55, 255];
                            }
                        }
                        grain
                    }
                    _ => grain,
                };
                let [r, g, b, alpha] = color;
                pixels.extend([r, g, b].map(|channel| channel.saturating_add_signed(light as i8)));
                pixels.push(alpha);
            }
        }
    }
    for state in CUBE_STATES {
        for (_, normal) in CUBE_FACES {
            let start = face_layer(state, normal[1]) as usize * TILE_BYTES;
            pixels.extend_from_within(start..start + TILE_BYTES);
        }
    }
    let front = face_layer(FURNACE, 0) as usize * TILE_BYTES;
    pixels.extend_from_within(front..front + TILE_BYTES);
    for normal_y in [0, 1] {
        let face = face_layer(OUTPUT_BIN, normal_y) as usize * TILE_BYTES;
        pixels.extend_from_within(face..face + TILE_BYTES);
    }
    for _ in 0..TILE_BYTES / 4 {
        pixels.extend([154, 154, 154, 255]);
    }
    let side = face_layer(OUTPUT_BIN, 0) as usize * TILE_BYTES;
    for _ in 0..6 {
        pixels.extend_from_within(side..side + TILE_BYTES);
    }
    let under = face_layer(OUTPUT_BIN, -1) as usize * TILE_BYTES;
    pixels.extend_from_within(under..under + TILE_BYTES);
    for (layer, shade) in [(face_layer(OUTPUT_BIN, 1), 0), (BIN_LID_UNDER, 72)] {
        for y in 2..14 {
            for x in 2..14 {
                let pixel = (layer as usize * TILE_BYTES) + (y * TILE_EDGE as usize + x) * 4;
                pixels[pixel..pixel + 4].copy_from_slice(&[shade, shade * 2 / 3, shade / 3, 255]);
            }
        }
    }
    let edge = TILE_EDGE as usize;
    for layer in BIN_BODY_FACES
        .into_iter()
        .chain(BIN_LID_FACES)
        .chain([BIN_LATCH])
    {
        let [width, height] = bin_tile_size(layer);
        let start = layer as usize * TILE_BYTES;
        let original: [u8; TILE_BYTES] = pixels[start..start + TILE_BYTES].try_into().unwrap();
        let fit = |index, extent| (index * (edge - 1) + (extent - 1) / 2) / (extent - 1);
        for y in 0..height {
            for x in 0..width {
                let from = (fit(y, height) * edge + fit(x, width)) * 4;
                let to = start + (y * edge + x) * 4;
                pixels[to..to + 4].copy_from_slice(&original[from..from + 4]);
            }
        }
    }
    for kind in [FluidKind::Water, FluidKind::Lava] {
        let start = face_layer(kind.source(), 0) as usize * TILE_BYTES;
        pixels.extend_from_within(start..start + TILE_BYTES);
    }
    for &(item, _, [r, g, b]) in ITEM_TILES {
        if item == Item::Igniter {
            pixels.extend(
                IGNITER_PIXELS
                    .into_iter()
                    .flatten()
                    .flat_map(|mark| match mark {
                        b'#' => [43, 43, 47, 255],
                        b'S' => [198, 199, 208, 255],
                        b's' => [126, 126, 136, 255],
                        b'G' => [118, 109, 105, 255],
                        b'g' => [79, 76, 76, 255],
                        _ => [0; 4],
                    }),
            );
            continue;
        }
        if let Some(sprite) = item
            .equipment_slot()
            .and_then(|index| GEAR_PIXELS.get(index))
        {
            for row in sprite {
                pixels.extend(
                    row.iter()
                        .chain(row.iter().rev())
                        .copied()
                        .flat_map(gear_color),
                );
            }
            continue;
        }
        for y in 0..TILE_EDGE {
            for x in 0..TILE_EDGE {
                let inside = |left, right, top, bottom| {
                    (left..right).contains(&x) && (top..bottom).contains(&y)
                };
                let shaft = (6..15).contains(&y) && (14..=16).contains(&(x + y));
                let pick_head = (2..6).contains(&y) && (5..13).contains(&x)
                    || (11..14).contains(&x) && (4..9).contains(&y)
                    || (4..7).contains(&x) && (4..7).contains(&y);
                let pick = matches!(item, Item::StonePick);
                let visible = match item {
                    Item::StonePick => shaft || pick_head,
                    Item::Cup | Item::WaterCup => {
                        inside(3, 11, 4, 11)
                            || inside(4, 10, 11, 13)
                            || inside(11, 14, 5, 10) && !inside(11, 13, 6, 9)
                    }
                    Item::Porridge | Item::MeatSoup | Item::FishSoup => {
                        inside(2, 14, 6, 9) || inside(3, 13, 9, 11) || inside(5, 11, 11, 13)
                    }
                    Item::Bucket | Item::WaterBucket | Item::LavaBucket => {
                        inside(3, 13, 3, 6) || inside(4, 12, 6, 10) || inside(5, 11, 10, 13)
                    }
                    Item::Hopper => {
                        inside(2, 14, 3, 8) || inside(4, 12, 8, 11) || inside(6, 10, 11, 14)
                    }
                    _ => inside(3, 13, 3, 13),
                };
                let [r, g, b] = if pick && shaft && !pick_head {
                    [132, 90, 51]
                } else if matches!(item, Item::WaterBucket | Item::LavaBucket)
                    && !inside(5, 11, 4, 7)
                {
                    [154, 159, 170]
                } else {
                    [r, g, b]
                };
                let highlight = if y < 7 || x == 4 { 16 } else { 0 };
                let [r, g, b] = [r, g, b].map(|channel| channel.saturating_add(highlight));
                pixels.extend([r, g, b, if visible { 255 } else { 0 }]);
            }
        }
    }
    for stage in 0..8 {
        let state = match stage {
            0..=3 => CROP,
            4..=6 => YOUNG_CROP,
            _ => RIPE_CROP,
        };
        let start = face_layer(state, 0) as usize * TILE_BYTES;
        pixels.extend_from_within(start..start + TILE_BYTES);
    }
    for kind in 0..5 {
        let shape = |x: i32, y: i32| {
            GEAR_PIXELS.get(kind).map_or_else(
                || match y {
                    3..=8 => (3..=12).contains(&x),
                    9 => (4..=11).contains(&x),
                    10 => (5..=10).contains(&x),
                    11..=12 => (y - 5..=20 - y).contains(&x),
                    _ => false,
                },
                |sprite| {
                    (0..16).contains(&x)
                        && (0..16).contains(&y)
                        && sprite[y as usize][x.min(15 - x) as usize] != b'.'
                },
            )
        };
        for y in 0..TILE_EDGE as i32 {
            for x in 0..TILE_EDGE as i32 {
                let edge = shape(x, y)
                    && [(-1, 0), (1, 0), (0, -1), (0, 1)]
                        .into_iter()
                        .any(|(dx, dy)| !shape(x + dx, y + dy));
                pixels.extend([43, 44, 42, if edge { 198 } else { 0 }]);
            }
        }
    }
    for stage in 0..CRACK_STAGES as u8 {
        for row in CRACK_PATTERN {
            let mut previous = false;
            for pixel in row {
                let cracked = (b'0'..=b'0' + stage).contains(&pixel);
                let tint = if cracked {
                    [22, 20, 25, 202]
                } else if previous {
                    [232, 229, 219, 84]
                } else {
                    [0; 4]
                };
                pixels.extend(tint);
                previous = cracked;
            }
        }
    }
    pixels.extend_from_slice(crate::animal_art::fallback_tiles());
    let wheat_seed = seed_layer(CropKind::Wheat) as usize * TILE_BYTES;
    for _ in &CropKind::ALL[1..] {
        pixels.extend_from_within(wheat_seed..wheat_seed + TILE_BYTES);
    }
    for y in 0..16_i32 {
        for x in 0..16_i32 {
            let stem_x = 10 - y / 3;
            let vein = (x - stem_x).abs() <= 1;
            let leaf_center = [(7, 3, 3), (12, 6, 3), (5, 9, 3), (10, 12, 3)]
                .into_iter()
                .find(|&(cx, cy, size)| (x - cx).abs() + (y - cy).abs() <= size);
            let color = if let Some((cx, cy, _)) = leaf_center {
                if vein || (y - cy).abs() == (x - cx).abs() {
                    [103, 150, 61, 255]
                } else if x < cx {
                    [83, 132, 55, 255]
                } else {
                    [61, 106, 46, 255]
                }
            } else if vein {
                [78, 117, 47, 255]
            } else {
                [0; 4]
            };
            pixels.extend(color);
        }
    }
    pixels.resize(CHARACTER_MODEL_START as usize * TILE_BYTES, 0);
    pixels.extend_from_slice(crate::character_assets::PIXELS);
    pixels.extend_from_slice(PLAYER_SKIN);
    install_opening_art(&mut pixels);
    for normal_y in [-1, 0, 1] {
        let plank = face_layer(PLANKS, normal_y) as usize * TILE_BYTES;
        let fence = face_layer(engine_core::content::WOOD_FENCE, normal_y) as usize * TILE_BYTES;
        pixels.copy_within(plank..plank + TILE_BYTES, fence);
    }
    for &(item, rgba) in crate::visual_assets::ICONS {
        let layer = item_tile(item).expect("bound icons have an atlas layer");
        let offset = layer as usize * TILE_BYTES;
        pixels[offset..offset + TILE_BYTES].copy_from_slice(rgba);
    }
    for &(crop, rgba) in crate::visual_assets::SEED_ICONS {
        let offset = seed_layer(crop) as usize * TILE_BYTES;
        pixels[offset..offset + TILE_BYTES].copy_from_slice(rgba);
    }
    for (index, &(_, rgba)) in crate::visual_assets::MEAL_SURFACES.iter().enumerate() {
        let offset = (MEAL_SURFACE_START as usize + index) * TILE_BYTES;
        pixels[offset..offset + TILE_BYTES].copy_from_slice(rgba);
    }
    for (index, &(_, rgba)) in crate::visual_assets::FORMED_TEXTURES.iter().enumerate() {
        let offset = (FORMED_TEXTURE_START as usize + index) * TILE_BYTES;
        pixels[offset..offset + TILE_BYTES].copy_from_slice(rgba);
    }
    for &(state, rgba) in crate::visual_assets::WORLD_TEXTURES {
        let normals: &[i32] = if matches!(
            state,
            engine_core::content::CAMPFIRE_RACK | engine_core::content::CAMPFIRE_RACK_LIT
        ) {
            &[0]
        } else {
            &[-1, 0, 1]
        };
        for &normal_y in normals {
            let offset = face_layer(state, normal_y) as usize * TILE_BYTES;
            pixels[offset..offset + TILE_BYTES].copy_from_slice(rgba);
        }
    }
    for &(state, rgba) in crate::visual_assets::WORLD_END_TEXTURES {
        for face in [-1, 1] {
            let offset = face_layer(state, face) as usize * TILE_BYTES;
            pixels[offset..offset + TILE_BYTES].copy_from_slice(rgba);
        }
    }
    let paving_side = face_layer(engine_core::content::PAVING_BRICKS, 0) as usize * TILE_BYTES;
    let outlet_side = face_layer(engine_core::content::IRRIGATION_BRICK, 0) as usize * TILE_BYTES;
    pixels.copy_within(paving_side..paving_side + TILE_BYTES, outlet_side);
    for y in 8..12 {
        for x in 6..10 {
            let at = outlet_side + (y * TILE_EDGE as usize + x) * 4;
            pixels[at..at + 4].copy_from_slice(&[33, 54, 63, 255]);
        }
    }
    color_birch_leaves(&mut pixels);
    pixels
}

fn install_opening_art(pixels: &mut [u8]) {
    use engine_core::content::{
        CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_POT, CAMPFIRE_POT_LIT, CAMPFIRE_POT_ONE,
        CAMPFIRE_POT_ONE_LIT, CAMPFIRE_POT_TWO, CAMPFIRE_POT_TWO_LIT, CAMPFIRE_RACK,
        CAMPFIRE_RACK_LIT, CERAMIC_JAR, DRY_JAR_BLOCK, DRY_POT_BLOCK, FIRED_ADOBE,
        STRIPPED_BIRCH_LOG, STRIPPED_LOG, WET_ADOBE, WET_JAR_BLOCK, WET_POT_BLOCK,
    };
    use engine_core::content::{
        CHARCOAL_COVER, CHARCOAL_EXPOSED, CHARCOAL_LIT, CHARCOAL_LOGS, DRY_BRICKS, FARM_TABLE,
        FIRED_BRICKS, REFRACTORY_BRICKS, WET_BRICKS,
    };

    let mut install = |layer: u32, bytes: &[u8]| {
        let png = crate::resource_pack::decode_png(bytes, |width, height| {
            (width == TILE_EDGE && height == TILE_EDGE)
                .then_some(())
                .ok_or("opening textures must be 16×16")
        })
        .expect("embedded opening texture");
        let offset = layer as usize * TILE_BYTES;
        for (to, from) in pixels[offset..offset + TILE_BYTES]
            .chunks_exact_mut(4)
            .zip(png.pixels)
        {
            to.copy_from_slice(&from);
        }
    };
    install(
        face_layer(engine_core::content::APPLE_FRUIT_SITE, 0),
        visual_bytes!("textures/forestry/ripe_apple.png"),
    );
    install(BOWL_WOOD, visual_bytes!("textures/wooden_bowl_palette.png"));
    for (index, (_, bytes)) in STATUS_ART.iter().enumerate() {
        install(STATUS_START + index as u32, bytes);
    }
    for (index, bytes) in VITAL_ART.into_iter().enumerate() {
        install(VITAL_START + index as u32, bytes);
    }
    for (face, bytes) in [
        (
            0,
            visual_bytes!("engine/t0/farm-table-frame.png").as_slice(),
        ),
        (1, visual_bytes!("engine/t0/farm-table-top.png").as_slice()),
        (
            -1,
            visual_bytes!("engine/t0/farm-table-board.png").as_slice(),
        ),
    ] {
        install(face_layer(FARM_TABLE, face), bytes);
    }
    use engine_core::content::{
        STONE_MORTAR, WAYMARKER_EAST, WAYMARKER_NORTH, WAYMARKER_SOUTH, WAYMARKER_WEST,
    };
    for (face, bytes) in [
        (
            0,
            visual_bytes!("engine/t0/stone-mortar-side.png").as_slice(),
        ),
        (
            1,
            visual_bytes!("engine/t0/stone-mortar-top.png").as_slice(),
        ),
        (
            -1,
            visual_bytes!("engine/t0/stone-mortar-bottom.png").as_slice(),
        ),
    ] {
        install(face_layer(STONE_MORTAR, face), bytes);
    }
    let rock = visual_bytes!("engine/t0/stone-waymarker-side.png");
    for (state, top) in [
        (
            WAYMARKER_NORTH,
            visual_bytes!("engine/t0/stone-waymarker-north.png").as_slice(),
        ),
        (
            WAYMARKER_EAST,
            visual_bytes!("engine/t0/stone-waymarker-east.png").as_slice(),
        ),
        (
            WAYMARKER_SOUTH,
            visual_bytes!("engine/t0/stone-waymarker-south.png").as_slice(),
        ),
        (
            WAYMARKER_WEST,
            visual_bytes!("engine/t0/stone-waymarker-west.png").as_slice(),
        ),
    ] {
        install(face_layer(state, 0), rock);
        install(face_layer(state, -1), rock);
        install(face_layer(state, 1), top);
    }
    for (flower, texture) in [
        (IRIS, visual_bytes!("textures/iris.png").as_slice()),
        (GENTIAN, visual_bytes!("textures/gentian.png").as_slice()),
    ] {
        install(face_layer(flower, 0), texture);
    }
    for (crop, produce, icon, seed, stages) in [
        (
            CropKind::Soybean,
            Item::Soybean,
            visual_bytes!("engine/t0/soybean.png").as_slice(),
            visual_bytes!("engine/t0/soybean-seed.png").as_slice(),
            [
                visual_bytes!("textures/wild_soybean.png").as_slice(),
                visual_bytes!("engine/t0/soybean-crop-stage0.png").as_slice(),
                visual_bytes!("engine/t0/soybean-crop-stage2.png").as_slice(),
                visual_bytes!("engine/t0/soybean-crop-stage3.png").as_slice(),
            ],
        ),
        (
            CropKind::Onion,
            Item::Onion,
            visual_bytes!("engine/t0/onion.png").as_slice(),
            visual_bytes!("engine/t0/onion-seed.png").as_slice(),
            [
                visual_bytes!("textures/wild_onion.png").as_slice(),
                visual_bytes!("engine/t0/onion-crop-stage0.png").as_slice(),
                visual_bytes!("engine/t0/onion-crop-stage2.png").as_slice(),
                visual_bytes!("engine/t0/onion-crop-stage3.png").as_slice(),
            ],
        ),
        (
            CropKind::Strawberry,
            Item::Strawberry,
            visual_bytes!("engine/t0/strawberry.png").as_slice(),
            visual_bytes!("engine/t0/strawberry-seed.png").as_slice(),
            [
                visual_bytes!("textures/wild_strawberry.png").as_slice(),
                visual_bytes!("engine/t0/strawberry-crop-stage0.png").as_slice(),
                visual_bytes!("engine/t0/strawberry-crop-stage2.png").as_slice(),
                visual_bytes!("engine/t0/strawberry-crop-stage3.png").as_slice(),
            ],
        ),
    ] {
        install(item_tile(produce).expect("crop produce tile"), icon);
        install(seed_layer(crop), seed);
        for (state, texture) in crop.blocks().into_iter().zip(stages) {
            for face in [-1, 0, 1] {
                install(face_layer(state, face), texture);
            }
        }
    }
    for board in engine_core::content::CUTTING_BOARD..=engine_core::content::CUTTING_BOARD_MUTTON {
        for face in [-1, 0, 1] {
            install(
                face_layer(board, face),
                visual_bytes!("engine/t0/farm-table-board.png"),
            );
        }
    }
    let adobe = visual_bytes!("engine/t0/wet_adobe.png").as_slice();
    let fired = visual_bytes!("engine/t0/fired_adobe.png").as_slice();
    for (state, bytes) in [
        (
            CHARCOAL_EXPOSED,
            visual_bytes!("engine/t0/charcoal-exposed.png").as_slice(),
        ),
        (
            WET_BRICKS,
            visual_bytes!("engine/t0/wet-brick-clay.png").as_slice(),
        ),
        (
            DRY_BRICKS,
            visual_bytes!("engine/t0/dry-brick-clay.png").as_slice(),
        ),
        (FIRED_BRICKS, fired),
        (
            REFRACTORY_BRICKS,
            visual_bytes!("engine/t0/refractory-brick-block.png").as_slice(),
        ),
    ] {
        for face in [-1, 0, 1] {
            install(face_layer(state, face), bytes);
        }
    }
    for phase in [
        engine_core::content::BRICK_CHARCOAL_PIT,
        engine_core::content::BRICK_CHARCOAL_PIT_LIT,
        engine_core::content::BRICK_CHARCOAL_PIT_COVERED,
        engine_core::content::BRICK_CHARCOAL_PIT_COOLING,
        engine_core::content::BRICK_CHARCOAL_PIT_SEALED,
        engine_core::content::LARGE_KILN_CORE,
        engine_core::content::LARGE_KILN_CORE_LIT,
        engine_core::content::BRICK_MOLD,
        engine_core::content::BRICK_DRYER_CORE,
        engine_core::content::BRICK_DRYER_CORE_LIT,
    ] {
        for normal in [-1, 0, 1] {
            install(face_layer(phase, normal), fired);
        }
    }
    for logs in [CHARCOAL_LOGS, CHARCOAL_LIT] {
        let side = if logs == CHARCOAL_LIT {
            visual_bytes!("engine/t0/camp-logs-lit.png").as_slice()
        } else {
            visual_bytes!("engine/t0/charcoal-logs-side.png").as_slice()
        };
        install(face_layer(logs, 0), side);
        install(face_layer(logs, -1), side);
        install(
            face_layer(logs, 1),
            visual_bytes!("engine/t0/charcoal-logs-end.png"),
        );
    }
    let jar = visual_bytes!("engine/t0/jar-blank-atlas.png").as_slice();
    let fresh = visual_bytes!("engine/t0/camp-logs-fresh.png").as_slice();
    let burning = visual_bytes!("engine/t0/camp-logs-lit.png").as_slice();
    let rack = visual_bytes!("engine/t0/camp-rack-atlas.png").as_slice();
    let pot_side = visual_bytes!("engine/t0/camp-pot-side.png").as_slice();
    let pot_bottom = visual_bytes!("engine/t0/camp-pot-bottom.png").as_slice();
    for normal_y in [-1, 0, 1] {
        install(face_layer(WET_ADOBE, normal_y), adobe);
        install(face_layer(FIRED_ADOBE, normal_y), fired);
        install(face_layer(engine_core::content::DRY_ADOBE, normal_y), fired);
        for (state, texture) in [
            (engine_core::content::KILN_CORE, adobe),
            (engine_core::content::KILN_CORE_DRY, fired),
            (engine_core::content::KILN_CORE_FIRED, fired),
            (engine_core::content::KILN_CORE_LIT, burning),
        ] {
            for orientation in 0..4 {
                install(face_layer(state + orientation, normal_y), texture);
            }
        }
        install(face_layer(CERAMIC_JAR, normal_y), jar);
        install(face_layer(CAMPFIRE, normal_y), fresh);
        install(face_layer(CAMPFIRE_LIT, normal_y), burning);
        for block in [CAMPFIRE_RACK, CAMPFIRE_RACK_LIT] {
            install(face_layer(block, normal_y), rack);
        }
        for block in [
            CAMPFIRE_POT,
            CAMPFIRE_POT_LIT,
            CAMPFIRE_POT_ONE,
            CAMPFIRE_POT_ONE_LIT,
            CAMPFIRE_POT_TWO,
            CAMPFIRE_POT_TWO_LIT,
        ] {
            let tile = if normal_y == 0 { pot_side } else { pot_bottom };
            install(face_layer(block, normal_y), tile);
        }
    }
    install(
        face_layer(CAMPFIRE, 1),
        visual_bytes!("engine/t0/campfire-icon.png").as_slice(),
    );
    for bed in engine_core::content::STRAW_BED..=engine_core::content::STRAW_BED_LAST {
        let top = if engine_core::content::straw_bed(bed).is_some_and(|(_, head)| head) {
            visual_bytes!("textures/straw_bed_head_top.png").as_slice()
        } else {
            visual_bytes!("textures/straw_bed_foot_top.png").as_slice()
        };
        install(
            face_layer(bed, 0),
            visual_bytes!("textures/straw_bed_edge.png"),
        );
        install(face_layer(bed, 1), top);
        install(face_layer(bed, -1), visual_bytes!("engine/t0/oak_0.png"));
    }
    for (block, side, cap) in [
        (
            WET_JAR_BLOCK,
            visual_bytes!("engine/t0/jar-blank-atlas.png").as_slice(),
            visual_bytes!("engine/t0/jar-blank-atlas.png").as_slice(),
        ),
        (
            DRY_JAR_BLOCK,
            visual_bytes!("engine/t0/jar-dry-atlas.png").as_slice(),
            visual_bytes!("engine/t0/jar-dry-atlas.png").as_slice(),
        ),
        (
            WET_POT_BLOCK,
            visual_bytes!("engine/t0/pot-blank-side.png").as_slice(),
            visual_bytes!("engine/t0/pot-blank-bottom.png").as_slice(),
        ),
        (
            DRY_POT_BLOCK,
            visual_bytes!("engine/t0/pot-dry-side.png").as_slice(),
            visual_bytes!("engine/t0/pot-dry-bottom.png").as_slice(),
        ),
    ] {
        install(face_layer(block, 0), side);
        for normal_y in [-1, 1] {
            install(face_layer(block, normal_y), cap);
        }
    }
    for (block, side, end) in [
        (
            STRIPPED_LOG,
            visual_bytes!("engine/t0/oak_0.png").as_slice(),
            visual_bytes!("engine/t0/oak_1.png").as_slice(),
        ),
        (
            STRIPPED_BIRCH_LOG,
            visual_bytes!("engine/t0/birch_0.png").as_slice(),
            visual_bytes!("engine/t0/birch_1.png").as_slice(),
        ),
    ] {
        install(face_layer(block, 0), side);
        install(face_layer(block, 1), end);
        install(face_layer(block, -1), end);
    }
    for normal in [-1, 0, 1] {
        let source = face_layer(engine_core::content::DIRT, normal) as usize * TILE_BYTES;
        let target = face_layer(CHARCOAL_COVER, normal) as usize * TILE_BYTES;
        pixels.copy_within(source..source + TILE_BYTES, target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mining_tiles_grow_the_fracture_without_filling_the_face() {
        let pixels = default_pixels();
        let start = CRACK_START as usize * TILE_BYTES;
        let mut previous = 0;
        for stage in pixels[start..]
            .chunks_exact(TILE_BYTES)
            .take(CRACK_STAGES as usize)
        {
            let cracks = stage
                .chunks_exact(4)
                .filter(|pixel| pixel[3] == 202)
                .count();
            assert!(cracks > previous && cracks < 100);
            previous = cracks;
        }
    }

    #[test]
    fn equipment_and_slot_outlines_are_symmetric() {
        let pixels = default_pixels();
        let equipment = [
            Item::WorkHelmet,
            Item::WorkCoat,
            Item::WorkLeggings,
            Item::WorkBoots,
        ];
        for (slot, item) in equipment.into_iter().enumerate() {
            for layer in [
                item_tile(item).unwrap(),
                slot_hint_tile(InventorySlot::Equipment(slot)).unwrap(),
            ] {
                let tile = &pixels[layer as usize * TILE_BYTES..(layer as usize + 1) * TILE_BYTES];
                assert!(tile.chunks_exact(4).any(|pixel| pixel[3] > 0));
                for row in tile.chunks_exact(16 * 4) {
                    assert!(row.chunks_exact(4).eq(row.chunks_exact(4).rev()));
                }
            }
        }
    }

    fn tile(pixels: &[u8], state: BlockState, normal_y: i32) -> &[u8] {
        let stride = (TILE_EDGE * TILE_EDGE * 4) as usize;
        let offset = face_layer(state, normal_y) as usize * stride;
        &pixels[offset..offset + stride]
    }

    #[test]
    fn all_registered_materials_use_visible_tiles_and_only_liquid_or_glass_blends() {
        let pixels = default_pixels();
        for state in (1..).take_while(|state| engine_core::block_name(*state).is_some()) {
            for normal in [-1, 0, 1] {
                let layer = face_layer(state, normal);
                assert_ne!(layer, face_layer(AIR, normal));
                assert!(
                    tile(&pixels, state, normal) != tile(&pixels, AIR, normal),
                    "missing fallback material for {} (normal y {normal})",
                    engine_core::block_name(state).unwrap()
                );
                let blended = is_blended_layer(face_layer(state, 0));
                assert_eq!(is_blended_layer(layer), blended);
                assert!(
                    tile(&pixels, state, normal)
                        .chunks_exact(4)
                        .any(|texel| texel[3] > 0)
                );
                if blended {
                    assert!(
                        tile(&pixels, state, normal)
                            .chunks_exact(4)
                            .all(|texel| texel[3] < 255)
                    );
                }
            }
        }
        assert_ne!(tile(&pixels, OUTPUT_BIN, 1), tile(&pixels, OUTPUT_BIN, 0));
        assert_ne!(tile(&pixels, OUTPUT_BIN, 0), tile(&pixels, PLANKS, 0));
    }

    #[test]
    fn irrigation_brick_uses_the_paving_texture_with_one_outlet() {
        use engine_core::{HorizontalFacing, content::*};

        let pixels = default_pixels();
        let paving = tile(&pixels, PAVING_BRICKS, 0);
        let outlet = tile(&pixels, IRRIGATION_BRICK, 0);
        for (index, (paver, port)) in paving
            .chunks_exact(4)
            .zip(outlet.chunks_exact(4))
            .enumerate()
        {
            let (x, y) = (index % TILE_EDGE as usize, index / TILE_EDGE as usize);
            assert_eq!(paver != port, (6..10).contains(&x) && (8..12).contains(&y));
        }
        for facing in HorizontalFacing::ALL {
            let state = IRRIGATION_BRICK + facing as BlockState;
            for (_, normal) in CUBE_FACES {
                let material = if normal == facing.front() {
                    IRRIGATION_BRICK
                } else {
                    PAVING_BRICKS
                };
                assert_eq!(
                    surface_layer(state, normal, false),
                    face_layer(material, normal[1])
                );
            }
        }
    }

    #[test]
    fn signal_wire_strength_and_powered_actuator_have_distinct_materials() {
        let pixels = default_pixels();
        for state in SIGNAL_WIRE..SIGNAL_WIRE_MAX {
            assert!(tile(&pixels, state, 1)[0] < tile(&pixels, state + 1, 1)[0]);
        }
        assert_ne!(tile(&pixels, ACTUATOR, 0), tile(&pixels, ACTUATOR_ON, 0));
        assert_ne!(
            tile(&pixels, SIGNAL_SWITCH, 1),
            tile(&pixels, SIGNAL_SWITCH_ON, 1)
        );
    }

    #[test]
    fn face_tiles_and_native_overrides_have_stable_layers() {
        let original = default_pixels();
        let edited = parse_pixels(br#"{"sandbox:log":{"top":[220,10,20]}}"#).unwrap();
        assert_ne!(tile(&original, GRASS, 0), tile(&original, GRASS, 1));
        assert_ne!(tile(&original, LOG, 0), tile(&original, LOG, 1));
        assert_ne!(tile(&original, LOG, 1), tile(&edited, LOG, 1));
        assert_eq!(tile(&original, LOG, 0), tile(&edited, LOG, 0));
        assert_eq!(tile(&original, LOG, -1), tile(&edited, LOG, -1));
        assert!(tile(&edited, LEAVES, 0).chunks_exact(4).any(|p| p[3] == 0));
        assert!(parse_pixels(br#"{"sandbox:log":{"left":[1,2,3]}}"#).is_err());
        assert!(parse_pixels(br#"{"sandbox:unknown":{"top":[1,2,3]}}"#).is_err());
    }

    #[test]
    fn inventory_visual_check_detects_a_missing_icon() {
        let mut atlas = crate::resource_pack::PackSource::load_default().unwrap();
        assert!(missing_inventory_visuals(&atlas.pixels, &atlas.large_icons).is_empty());
        let start = item_sprite(Item::Bread).unwrap() as usize * TILE_BYTES;
        atlas.pixels[start..start + TILE_BYTES].fill(0);
        assert!(
            missing_inventory_visuals(&atlas.pixels, &atlas.large_icons)
                .contains(&Item::Bread.id())
        );
    }

    #[test]
    fn only_blended_materials_accept_fractional_alpha() {
        let edited =
            parse_pixels(br#"{"sandbox:frosted_glass":{"side":[200,220,240,76]}}"#).unwrap();
        assert!(is_blended_layer(face_layer(FROSTED_GLASS, 0)));
        assert!(!is_blended_layer(face_layer(LEAVES, 0)));
        assert!(
            tile(&edited, FROSTED_GLASS, 0)
                .chunks_exact(4)
                .all(|p| p[3] == 76)
        );
        assert!(
            tile(&edited, FROSTED_GLASS, 1)
                .chunks_exact(4)
                .all(|p| p[3] == 112)
        );
        assert!(parse_pixels(br#"{"sandbox:stone":{"top":[1,2,3,100]}}"#).is_err());
    }
}
