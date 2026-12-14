mod river_network;
mod stone_age;
pub(crate) use stone_age::stone_age_spawn;

use crate::{
    AIR, BlockPosition, BlockState, DenseSection, Player, SECTION_EDGE, SectionPosition,
    WorldBounds,
    content::{
        ANDESITE, BIRCH_LEAVES, BIRCH_LOG, BUSH, CLAY, COAL_ORE, COARSE_DIRT, CORNFLOWER, DAISY,
        DANDELION, DIRT, FERN, FOUNDATION, GENTIAN, GRASS, GRAVEL, IRIS, IRON_ORE, LEAVES,
        LIMESTONE, LOG, NATIVE_COPPER_ORE, POPPY, RIVER_GRASS, SAND, SNOW, SPRING, STONE, TUFF,
        WILD_GRASS, is_leaves,
    },
};

#[cfg(test)]
use crate::SectionStorage;

use super::{
    allows_sparse_tree, hash, tree_at,
    vegetation::{self, Tree},
};

const BOTTOM: i32 = -48;
const RIVER_LEVEL: i32 = 20;
const POCKET_CELL: i32 = 64;
const BAND_CELL: i32 = 192;
const CAVE_CELL: i32 = 96;
pub(crate) const SEARCH_RADIUS: i32 = 512;
// From the lowest riverbed through the tallest tree, the surface spans these sections.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Profile {
    First,
    Varied,
    Floodplains,
    Vegetation,
    Riverbanks,
    Riverbeds,
    Forests,
    Temperate,
    Flora,
    Crops,
    Climate,
    CropPatches,
    MeadowCabbage,
    RiverNetwork,
    Farmstead,
    Forestry,
    SaltDeposits,
    KitchenHerbs,
}

impl Profile {
    fn farmstead_terrain(self) -> bool {
        matches!(
            self,
            Self::Farmstead | Self::Forestry | Self::SaltDeposits | Self::KitchenHerbs
        )
    }

    fn has_river_network(self) -> bool {
        matches!(
            self,
            Self::RiverNetwork
                | Self::Farmstead
                | Self::Forestry
                | Self::SaltDeposits
                | Self::KitchenHerbs
        )
    }

    fn has_riverbanks(self) -> bool {
        self == Self::Riverbanks || self.has_shaped_riverbeds()
    }

    fn has_shaped_riverbeds(self) -> bool {
        self == Self::Riverbeds || self.has_forests()
    }

    fn has_forests(self) -> bool {
        matches!(
            self,
            Self::Forests
                | Self::Temperate
                | Self::Flora
                | Self::Crops
                | Self::Climate
                | Self::CropPatches
                | Self::MeadowCabbage
                | Self::RiverNetwork
                | Self::Farmstead
                | Self::Forestry
                | Self::SaltDeposits
                | Self::KitchenHerbs
        )
    }

    fn has_flora(self) -> bool {
        matches!(
            self,
            Self::Flora
                | Self::Crops
                | Self::Climate
                | Self::CropPatches
                | Self::MeadowCabbage
                | Self::RiverNetwork
                | Self::Farmstead
                | Self::Forestry
                | Self::SaltDeposits
                | Self::KitchenHerbs
        )
    }

    fn has_climate(self) -> bool {
        self == Self::Climate || self.has_crop_patches()
    }

    fn has_crop_patches(self) -> bool {
        matches!(
            self,
            Self::CropPatches
                | Self::MeadowCabbage
                | Self::RiverNetwork
                | Self::Farmstead
                | Self::Forestry
                | Self::SaltDeposits
                | Self::KitchenHerbs
        )
    }

    pub(crate) fn bounds(self) -> WorldBounds {
        let (radius, ceiling) = match self {
            Self::First => (2048, 79),
            Self::Climate
            | Self::CropPatches
            | Self::MeadowCabbage
            | Self::RiverNetwork
            | Self::Farmstead
            | Self::Forestry
            | Self::SaltDeposits
            | Self::KitchenHerbs => (4096, 191),
            _ => (4096, 111),
        };
        WorldBounds::new(
            BlockPosition([-radius, BOTTOM, -radius]),
            BlockPosition([radius - 1, ceiling, radius - 1]),
        )
        .unwrap()
    }

    pub(crate) fn surface_sections(self) -> std::ops::RangeInclusive<i32> {
        match self {
            Self::First => 1..=3,
            Self::Climate
            | Self::CropPatches
            | Self::MeadowCabbage
            | Self::RiverNetwork
            | Self::Farmstead
            | Self::Forestry
            | Self::SaltDeposits
            | Self::KitchenHerbs => 1..=10,
            _ => 1..=5,
        }
    }

    pub(crate) fn ceiling_section(self) -> i32 {
        match self {
            Self::First => 4,
            Self::Climate
            | Self::CropPatches
            | Self::MeadowCabbage
            | Self::RiverNetwork
            | Self::Farmstead
            | Self::Forestry
            | Self::SaltDeposits
            | Self::KitchenHerbs => 11,
            _ => 6,
        }
    }
}

#[derive(Clone, Copy)]
struct Column {
    top: i32,
    valley: i32,
    seam: i32,
    beds: Option<Beds>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Landform {
    Plain,
    Hills,
    Plateau,
    Valley,
    Floodplain,
    Mountain,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum SurfaceBiome {
    Meadow,
    Woodland,
    Scrub,
    Snowfield,
    Riverside,
    Desert,
    ColdForest,
    AlpineMeadow,
    RockPeak,
}

#[derive(Clone, Copy)]
pub struct TerrainSurface {
    pub height: i32,
    pub wet: bool,
    pub landform: Landform,
    pub biome: SurfaceBiome,
}

#[derive(Clone, Copy)]
struct Beds {
    cover: BlockState,
    depth: i32,
    tuff_top: i32,
    andesite_top: i32,
    ore_half_height: i32,
    landform: Landform,
    biome: SurfaceBiome,
}

impl Column {
    fn wet(self) -> bool {
        self.top < RIVER_LEVEL
    }

    fn block(self, y: i32) -> BlockState {
        match y {
            BOTTOM => FOUNDATION,
            y if y > self.top && y <= RIVER_LEVEL => SPRING,
            y if y > self.top => AIR,
            y if let Some(beds) = self.beds => {
                if y == self.top && beds.cover == GRASS {
                    GRASS
                } else if self.top - y < beds.depth {
                    if beds.cover == GRASS {
                        DIRT
                    } else {
                        beds.cover
                    }
                } else if y <= beds.tuff_top {
                    TUFF
                } else if y <= beds.andesite_top {
                    ANDESITE
                } else {
                    STONE
                }
            }
            y if self.valley <= 7 && y >= self.top - 2 => SAND,
            y if self.valley <= 12 && y >= self.top - 1 => GRAVEL,
            y if y == self.top && self.valley >= 18 => GRASS,
            y if y == self.top - 1 && self.valley >= 18 => DIRT,
            _ => STONE,
        }
    }
}

fn noise(seed: u64, x: i32, z: i32, scale: i32, range: u64) -> i32 {
    let [gx, gz] = [x.div_euclid(scale), z.div_euclid(scale)];
    let [fx, fz] = [x.rem_euclid(scale), z.rem_euclid(scale)];
    let at = |x, z| (hash(seed, x, z) % range) as i32;
    let near = at(gx, gz) * (scale - fx) + at(gx + 1, gz) * fx;
    let far = at(gx, gz + 1) * (scale - fx) + at(gx + 1, gz + 1) * fx;
    (near * (scale - fz) + far * fz) / (scale * scale)
}

fn smooth_noise(seed: u64, x: i32, z: i32, scale: i32, range: u64) -> i32 {
    let [gx, gz] = [x.div_euclid(scale), z.div_euclid(scale)];
    let ease = |offset: i32| {
        let t = offset * 256 / scale;
        t * t * (768 - 2 * t) / 65_536
    };
    let [fx, fz] = [ease(x.rem_euclid(scale)), ease(z.rem_euclid(scale))];
    let at = |gx, gz| (hash(seed, gx, gz) % range) as i32;
    let row = |gz| at(gx, gz) * (256 - fx) + at(gx + 1, gz) * fx;
    (row(gz) * (256 - fz) + row(gz + 1) * fz) / 65_536
}

fn first_river_offset(seed: u64, x: i32, z: i32) -> i32 {
    let meander = noise(seed ^ 0x8831, 0, z, 128, 87) - 43;
    (x - meander + 160).rem_euclid(320) - 160
}

fn first_column(seed: u64, x: i32, z: i32) -> Column {
    let valley = first_river_offset(seed, x, z).abs();
    let upland = 31 + noise(seed ^ 0x5785, x, z, 112, 19) + noise(seed ^ 0x4fa1, x, z, 32, 6);
    let bank = (valley - 4).clamp(0, 24);
    let bed = RIVER_LEVEL - 3;
    Column {
        top: bed + (upland - bed) * bank / 24,
        valley,
        seam: noise(seed ^ 0xfc17, x, z, 144, 7) - 3,
        beds: None,
    }
}

fn strip_river(
    seed: u64,
    profile: Profile,
    x: i32,
    z: i32,
    upland: i32,
    terrace: i32,
) -> RiverTerrain {
    let rotate = |v: i32| (v * 181).div_euclid(256);
    let (across, along) = match hash(seed, 0, 0) & 3 {
        0 => (x, z),
        1 => (z, x),
        2 => (rotate(x + z), rotate(z - x)),
        _ => (rotate(x - z), rotate(x + z)),
    };
    let across = across + smooth_noise(seed ^ 0x6f31, x, z, 720, 1441) - 720;
    let along = along + smooth_noise(seed ^ 0xd12e, x, z, 490, 241) - 120;
    let lane = across.div_euclid(448);
    let (offset, river) = (lane - 1..=lane + 1)
        .map(|lane| {
            let river = hash(seed ^ 0x411b, lane, 0);
            let center = lane * 448 + 224 + (river % 185) as i32 - 92
                + smooth_noise(river, 0, along, 300, 233)
                - 116
                + smooth_noise(river ^ 0x9431, 0, along, 82, 59)
                - 29;
            (across - center, river)
        })
        .min_by_key(|&(offset, _)| offset.abs())
        .unwrap();
    let valley = offset.abs();
    let half_width = 3 + smooth_noise(river ^ 0xc513, 0, along, 145, 12);
    let side = if offset < 0 { 0x51b3 } else { 0xa7c5 };
    let bank_width = 19 + smooth_noise(river ^ side, 0, along, 190, 37) + terrace / 3;
    let bed = RIVER_LEVEL - 2 - smooth_noise(river ^ 0xbe00, 0, along, 110, 5);
    let shoulder = (valley - half_width).clamp(0, bank_width);
    let relief = (upland - bed) * shoulder * (2 * bank_width - shoulder) / bank_width.pow(2);
    let canyon_top = bed + relief;
    let shelves = !matches!(profile, Profile::First | Profile::Varied);
    let step_from_channel = valley - half_width;
    let shelf_width = 14 + smooth_noise(river ^ side ^ 0x83f7, 0, along, 170, 21);
    let canyon_weight = (terrace - 7).clamp(0, 13);
    let top = if shelves && canyon_weight < 13 {
        let shallow_bed = RIVER_LEVEL - 1 - smooth_noise(river ^ 0xa3a3, 0, along, 140, 2);
        let shelf = RIVER_LEVEL + 1 + step_from_channel.clamp(0, shelf_width) * 2 / shelf_width;
        let rise = (upland - shelf).max(0);
        let slope_width = 38 + rise * 2;
        let t = (step_from_channel - shelf_width).clamp(0, slope_width) * 100 / slope_width;
        let shore = if step_from_channel < 0 {
            shallow_bed
        } else {
            shelf + rise * t * t * (300 - 2 * t) / 1_000_000
        };
        (shore * (13 - canyon_weight) + canyon_top * canyon_weight).div_euclid(13)
    } else {
        canyon_top
    };
    let floodplain = shelves && canyon_weight < 5 && step_from_channel <= shelf_width + 8;
    let top = if profile.has_riverbanks() && floodplain {
        if step_from_channel < 0 {
            let shallows = RIVER_LEVEL - 1;
            let depth =
                (2 + half_width / 3 + smooth_noise(river ^ 0x2b9c, 0, along, 90, 3)).clamp(3, 8);
            let (channel_bottom, slope_width) = if profile.has_shaped_riverbeds() {
                (RIVER_LEVEL - depth, (half_width - 1).max(2))
            } else {
                (top.min(RIVER_LEVEL - depth), (half_width - 1).clamp(2, 5))
            };
            let interior = (-step_from_channel - 1).clamp(0, slope_width);
            shallows + (channel_bottom - shallows) * interior / slope_width
        } else {
            let bench = 6 + smooth_noise(river ^ side ^ 0x92db, 0, along, 106, 7);
            let rise = (step_from_channel - bench).max(0);
            let uneven = if rise >= 3 {
                smooth_noise(seed ^ 0x713f, x, z, 22, 3)
            } else {
                0
            };
            top.clamp(RIVER_LEVEL, RIVER_LEVEL + rise / 2 + uneven)
        }
    } else {
        top
    };

    let near_bank = shoulder < bank_width * 3 / 4;
    RiverTerrain {
        top,
        distance: valley,
        floodplain,
        near_bank,
        valley: near_bank && (!shelves || canyon_weight >= 5),
        bank_slope: shoulder < bank_width,
        steep_bank: (upland - bed) * 2 > bank_width * 3,
        sediment_reach: true,
    }
}

struct RiverTerrain {
    top: i32,
    distance: i32,
    floodplain: bool,
    near_bank: bool,
    valley: bool,
    bank_slope: bool,
    steep_bank: bool,
    sediment_reach: bool,
}

fn varied_column(seed: u64, profile: Profile, x: i32, z: i32) -> Column {
    let highland = (2 * smooth_noise(seed ^ 0x4092, x, z, 860, 101)
        + smooth_noise(seed ^ 0x68ca, x, z, 382, 101))
        / 3;
    let terrace = (highland - 49).clamp(0, 20);
    let hilliness = 4 + smooth_noise(seed ^ 0x2aba, x, z, 740, 20);
    let lowland = 29
        + smooth_noise(seed ^ 0xde65, x, z, 410, 22)
        + smooth_noise(seed ^ 0xa285, x, z, 78, 15) * hilliness / 20
        + smooth_noise(seed ^ 0x5e29, x, z, 24, 5)
        + (smooth_noise(seed ^ 0x19e3, x, z, 210, 23) - 13).max(0);
    let highland_top =
        69 + smooth_noise(seed ^ 0xabfe, x, z, 296, 13) + smooth_noise(seed ^ 0xaf03, x, z, 76, 5);
    let mountain_rise = if profile.has_climate() {
        let strength = (highland - 64).clamp(0, 25);
        let ridge = 27 - (smooth_noise(seed ^ 0xcb03, x, z, 154, 55) - 27).abs();
        let local_peaks = smooth_noise(seed ^ 0x579c, x, z, 40, 14);
        strength * (ridge + 12 + local_peaks) / 16
    } else {
        0
    };
    let upland = (lowland * (20 - terrace) + highland_top * terrace) / 20 + mountain_rise;
    let river = if profile.has_river_network() {
        river_network::channel(seed, x, z, upland)
    } else {
        strip_river(seed, profile, x, z, upland, terrace)
    };
    let top = river.top;
    let landform = if river.floodplain {
        Landform::Floodplain
    } else if river.valley {
        Landform::Valley
    } else if mountain_rise > 0 && top >= 84 {
        Landform::Mountain
    } else if terrace >= 15 {
        Landform::Plateau
    } else if hilliness >= 13 || terrace > 5 {
        Landform::Hills
    } else {
        Landform::Plain
    };

    let base_heat = climate_heat(seed, x, z);
    let heat = base_heat - (top - 46).max(0) / 2;
    let moisture =
        smooth_noise(seed ^ 0xdb73, x, z, 345, 61) + smooth_noise(seed ^ 0x3a5b, x, z, 108, 19);
    let biome = if top <= RIVER_LEVEL + 5 && (river.floodplain || river.near_bank) {
        SurfaceBiome::Riverside
    } else if profile.has_climate() && top >= 112 {
        if base_heat < 45 {
            SurfaceBiome::Snowfield
        } else {
            SurfaceBiome::RockPeak
        }
    } else if profile.has_climate() && top >= 84 {
        SurfaceBiome::AlpineMeadow
    } else if profile.has_climate() && heat < 25 && moisture > 34 {
        SurfaceBiome::ColdForest
    } else if (profile.has_climate() && heat < 19) || (heat < 21 && top > 45) {
        SurfaceBiome::Snowfield
    } else if profile.has_climate() && heat > 46 && moisture < 24 {
        SurfaceBiome::Desert
    } else if moisture < 31 && heat > 35 {
        SurfaceBiome::Scrub
    } else if moisture > 43 {
        SurfaceBiome::Woodland
    } else {
        SurfaceBiome::Meadow
    };

    let silt = smooth_noise(seed ^ 0x7ab5, x, z, 34, 13);
    let soil = smooth_noise(seed ^ 0xee3d, x, z, 62, 6);
    let exposed = !river.floodplain && river.bank_slope && (soil < 2 || river.steep_bank);
    let sediment_line = if river.floodplain {
        RIVER_LEVEL + silt / 6
    } else {
        RIVER_LEVEL + 2 + silt / 4
    };
    let (cover, depth) = if profile.has_shaped_riverbeds() && top < RIVER_LEVEL {
        let water_depth = RIVER_LEVEL - top;
        let fines = smooth_noise(seed ^ 0xec42, x, z, 35, 20);
        let sediment = if water_depth >= 3 && fines >= 12 {
            CLAY
        } else if (water_depth >= 3 && fines <= 8) || (water_depth >= 2 && silt >= 7) {
            GRAVEL
        } else {
            SAND
        };
        (sediment, 1 + (silt + fines) % 3)
    } else if profile == Profile::Riverbanks && top < RIVER_LEVEL {
        let clay = smooth_noise(seed ^ 0xec42, x, z, 19, 20);
        let sediment = if clay >= 12 {
            CLAY
        } else if silt + clay < 13 {
            SAND
        } else {
            GRAVEL
        };
        (sediment, 1 + (silt + clay) % 3)
    } else if river.sediment_reach && top <= sediment_line {
        (if silt < 7 { SAND } else { GRAVEL }, 1 + silt % 3)
    } else if biome == SurfaceBiome::Desert {
        (if soil <= 1 { GRAVEL } else { SAND }, 2 + soil)
    } else if exposed
        || biome == SurfaceBiome::RockPeak
        || (top >= 112 && biome == SurfaceBiome::Snowfield)
    {
        (STONE, 0)
    } else if biome == SurfaceBiome::Scrub && soil < 4 {
        (COARSE_DIRT, 2 + soil / 2)
    } else {
        (GRASS, 2 + soil)
    };

    let tuff_top =
        -25 + smooth_noise(seed ^ 0xfe72, x, z, 172, 18) + smooth_noise(seed ^ 0x88f9, x, z, 45, 7);
    let thickness =
        12 + smooth_noise(seed ^ 0xa86c, x, z, 136, 17) + smooth_noise(seed ^ 0xd1cb, x, z, 37, 5);
    let andesite_top = tuff_top + thickness;
    let seam = tuff_top + thickness / 2 + smooth_noise(seed ^ 0x8ae5, x, z, 53, 7) - 3;
    Column {
        top,
        valley: river.distance,
        seam,
        beds: Some(Beds {
            cover,
            depth,
            tuff_top,
            andesite_top,
            ore_half_height: 2 + smooth_noise(seed ^ 0x1f2c, x, z, 68, 4),
            landform,
            biome,
        }),
    }
}

fn climate_heat(seed: u64, x: i32, z: i32) -> i32 {
    smooth_noise(seed ^ 0x216c, x, z, 780, 67) + smooth_noise(seed ^ 0x9fa1, x, z, 240, 15)
}

fn column(seed: u64, profile: Profile, x: i32, z: i32) -> Column {
    match profile {
        Profile::First => first_column(seed, x, z),
        _ => varied_column(seed, profile, x, z),
    }
}

pub(crate) fn surface_sample(seed: u64, profile: Profile, x: i32, z: i32) -> TerrainSurface {
    let column = column(seed, profile, x, z);
    let (landform, biome) = column.beds.map_or_else(
        || {
            if column.valley < 18 {
                (Landform::Valley, SurfaceBiome::Riverside)
            } else {
                (Landform::Plain, SurfaceBiome::Meadow)
            }
        },
        |beds| (beds.landform, beds.biome),
    );
    TerrainSurface {
        height: column.top,
        wet: column.wet(),
        landform,
        biome,
    }
}

#[derive(Clone, Copy)]
struct Shape {
    center: BlockPosition,
    radius: [i32; 3],
}

impl Shape {
    fn contains(self, point: BlockPosition) -> bool {
        let [rx, ry, rz] = self.radius;
        let [x, y, z] = std::array::from_fn(|axis| point.0[axis] - self.center.0[axis]);
        x.abs() <= rx
            && y.abs() <= ry
            && z.abs() <= rz
            && (x * ry * rz).pow(2) + (y * rx * rz).pow(2) + (z * rx * ry).pow(2)
                <= (rx * ry * rz).pow(2)
    }
}

fn anchor(seed: u64, cell_x: i32, cell_z: i32, size: i32) -> (i32, i32, u64) {
    let random = hash(seed, cell_x, cell_z);
    let offset = |bits| size / 4 + ((random >> bits) % (size as u64 / 2)) as i32;
    (
        cell_x * size + offset(0),
        cell_z * size + offset(24),
        random,
    )
}

fn cave(seed: u64, profile: Profile, cell_x: i32, cell_z: i32) -> Option<Shape> {
    let (x, z, random) = anchor(seed ^ 0x3917, cell_x, cell_z, CAVE_CELL);
    let column = column(seed, profile, x, z);
    (random.is_multiple_of(5) && column.top > RIVER_LEVEL + 8).then_some(Shape {
        center: BlockPosition([x, column.top - 5, z]),
        radius: if random & 8 == 0 {
            [8, 3, 4]
        } else {
            [4, 3, 8]
        },
    })
}

#[derive(Clone, Copy)]
struct Deposit {
    shape: Shape,
    shallow: bool,
}

impl Deposit {
    fn ore_at(self, point: BlockPosition, column: Column, rock: BlockState) -> bool {
        let mut shape = self.shape;
        if self.shallow {
            let [x, y, z] = point.0;
            let [cx, _, cz] = self.shape.center.0;
            let outcrop = x.abs_diff(cx) <= 1
                && z.abs_diff(cz) <= 1
                && y <= column.top
                && y >= column.top - 1;
            if column.beds.is_some() {
                shape.center.0[1] = column.top - 2;
            }
            !column.wet()
                && (outcrop || (matches!(rock, STONE | ANDESITE | TUFF) && shape.contains(point)))
        } else if let Some(beds) = column.beds {
            shape.center.0[1] = column.seam;
            shape.radius[1] = beds.ore_half_height;
            rock == ANDESITE && shape.contains(point)
        } else {
            rock == STONE && (point.0[1] - column.seam).abs() <= 3 && self.shape.contains(point)
        }
    }
}

fn deposit(seed: u64, profile: Profile, cell_x: i32, cell_z: i32, size: i32) -> Option<Deposit> {
    let shallow = size == POCKET_CELL;
    let salt = if shallow { 0xb73d } else { 0x2c61 };
    let (x, z, random) = anchor(seed ^ salt, cell_x, cell_z, size);
    let local = column(seed, profile, x, z);
    if shallow && local.wet() || !shallow && !random.is_multiple_of(3) {
        return None;
    }
    let (y, radius) = if shallow {
        (local.top - 2, [3, 2, 3])
    } else {
        let radius = if random & 8 == 0 {
            [24, 3, 8]
        } else {
            [8, 3, 24]
        };
        (local.seam, radius)
    };
    Some(Deposit {
        shape: Shape {
            center: BlockPosition([x, y, z]),
            radius,
        },
        shallow,
    })
}

fn cells(min: [i32; 2], max: [i32; 2], size: i32) -> impl Iterator<Item = [i32; 2]> {
    (min[0].div_euclid(size)..=max[0].div_euclid(size))
        .flat_map(move |x| (min[1].div_euclid(size)..=max[1].div_euclid(size)).map(move |z| [x, z]))
}

fn rock_at(column: Column, point: BlockPosition, caves: &[Shape]) -> BlockState {
    let base = column.block(point.0[1]);
    if base != FOUNDATION && !column.wet() && caves.iter().any(|cave| cave.contains(point)) {
        AIR
    } else {
        base
    }
}

// The tallest generated tree adds eight cells above its root at ground + 1.
const TREE_TOP_OFFSET: i32 = 9;

/// Shared heights, biome and beds for the vertical pages of one horizontal chunk.
pub(crate) struct ColumnTerrain {
    seed: u64,
    profile: Profile,
    origin: [i32; 2],
    columns: [[Column; SECTION_EDGE as usize]; SECTION_EDGE as usize],
}

impl ColumnTerrain {
    pub(crate) fn new(seed: u64, profile: Profile, [sx, sz]: [i32; 2]) -> Self {
        let [x0, z0] = [sx * SECTION_EDGE, sz * SECTION_EDGE];
        Self {
            seed,
            profile,
            origin: [x0, z0],
            columns: std::array::from_fn(|x| {
                std::array::from_fn(|z| column(seed, profile, x0 + x as i32, z0 + z as i32))
            }),
        }
    }

    fn sample(&self, x: i32, z: i32) -> Column {
        let [x0, z0] = self.origin;
        self.columns
            .get((x - x0) as usize)
            .and_then(|row| row.get((z - z0) as usize))
            .copied()
            .unwrap_or_else(|| column(self.seed, self.profile, x, z))
    }

    pub(crate) fn surface_mesh_sections(&self) -> std::ops::RangeInclusive<i32> {
        let [x0, z0] = self.origin;
        let mut lowest = i32::MAX;
        let mut lowest_bed = RIVER_LEVEL;
        let mut highest = RIVER_LEVEL;
        // Tree crowns extend two cells horizontally, including across a chunk boundary.
        for x in x0 - 2..x0 + SECTION_EDGE + 2 {
            for z in z0 - 2..z0 + SECTION_EDGE + 2 {
                let terrain = self.sample(x, z);
                lowest = lowest.min(terrain.top);
                if terrain.wet() {
                    lowest_bed = lowest_bed.min(terrain.top);
                }
                highest = highest.max(terrain.top + TREE_TOP_OFFSET);
            }
        }
        let surface = self.profile.surface_sections();
        let floor = (*surface.start()).min(lowest_bed.div_euclid(SECTION_EDGE));
        (lowest.div_euclid(SECTION_EDGE) - 1).max(floor)
            ..=highest.div_euclid(SECTION_EDGE).min(*surface.end())
    }

    pub(crate) fn section(&self, y: i32, sparse: bool) -> DenseSection {
        section_from_columns(self, y, sparse)
    }
}

#[derive(Clone, Copy, Default)]
struct ShallowDeposit {
    layer: Option<[[i32; 2]; 3]>,
}

impl ShallowDeposit {
    fn at(seed: u64, profile: Profile, x: i32, z: i32, surface: i32) -> Self {
        if !profile.farmstead_terrain() {
            return Self::default();
        }
        // Offset each deposit family independently so their centers do not share a grid.
        let pocket = |salt, size: i32, [rx, rz]: [i32; 2], shift: [i32; 2]| {
            let [ax, az] = [x + shift[0], z + shift[1]];
            let [cx, cz] = [ax.div_euclid(size), az.div_euclid(size)];
            let drift_x = (hash(seed ^ salt, cx, cz) % (size - 2 * rx - 4) as u64) as i32;
            let drift_z = (hash(seed ^ salt ^ 0xeac4, cx, cz) % (size - 2 * rz - 4) as u64) as i32;
            let dx = ax.rem_euclid(size) - (rx + 2 + drift_x);
            let dz = az.rem_euclid(size) - (rz + 2 + drift_z);
            let radial = dx * dx * rz * rz + dz * dz * rx * rx;
            (radial <= rx * rx * rz * rz).then_some(dx)
        };
        let limestone = pocket(0xb666, 64, [17, 13], [7, 33]).map_or([0, -1], |dx| {
            let center = surface - 4 - dx.div_euclid(8);
            [center - 2, center + 2]
        });
        let copper = pocket(0x2989, 80, [7, 5], [29, 16]).map_or([0, -1], |dx| {
            let center = surface - 3 - dx.div_euclid(4);
            [center - 1, center + 1]
        });
        let coal = pocket(0x4bc3, 96, [16, 8], [43, 9]).map_or([0, -1], |dx| {
            let center = surface - 4 - dx.div_euclid(7);
            [center - 1, center + 1]
        });
        Self {
            layer: [limestone, copper, coal]
                .iter()
                .any(|[min, max]| min <= max)
                .then_some([limestone, copper, coal]),
        }
    }

    fn host(self, rock: BlockState, y: i32) -> BlockState {
        let Some(bounds) = self.layer else {
            return rock;
        };
        if !matches!(rock, STONE | ANDESITE | TUFF) {
            return rock;
        }
        [NATIVE_COPPER_ORE, COAL_ORE, LIMESTONE]
            .into_iter()
            .zip([bounds[1], bounds[2], bounds[0]])
            .find_map(|(state, [min, max])| (min..=max).contains(&y).then_some(state))
            .unwrap_or(rock)
    }
}

pub(crate) fn section(
    seed: u64,
    profile: Profile,
    pos: SectionPosition,
    sparse: bool,
) -> DenseSection {
    let [x, y, z] = pos.coordinates();
    if y > *profile.surface_sections().end() {
        return DenseSection::default();
    }
    ColumnTerrain::new(seed, profile, [x, z]).section(y, sparse)
}

fn salt_patches(terrain: &ColumnTerrain) -> [bool; (SECTION_EDGE * SECTION_EDGE) as usize] {
    let [x0, z0] = terrain.origin;
    let mut cover = [false; (SECTION_EDGE * SECTION_EDGE) as usize];
    for x in x0 - 3..x0 + SECTION_EDGE + 3 {
        for z in z0 - 3..z0 + SECTION_EDGE + 3 {
            let roll = hash(terrain.seed ^ 0x1b9c_7c13, x, z);
            if !roll.is_multiple_of(100) {
                continue;
            }
            let origin = terrain.sample(x, z);
            if origin.wet() || origin.block(origin.top) != SAND {
                continue;
            }
            let count = 3 + ((roll >> 12) & 1) as i32;
            let directions = [[1, 0], [0, 1], [-1, 0], [0, -1]];
            let start = ((roll >> 8) & 3) as usize;
            for [dx, dz] in directions.into_iter().cycle().skip(start).take(4) {
                let cells = (0..count).map(|i| [x + i * dx, z + i * dz]);
                if !cells.clone().all(|[px, pz]| {
                    let local = terrain.sample(px, pz);
                    !local.wet()
                        && local.block(local.top) == SAND
                        && local.top.abs_diff(origin.top) <= 1
                }) {
                    continue;
                }
                for [px, pz] in cells {
                    if (x0..x0 + SECTION_EDGE).contains(&px)
                        && (z0..z0 + SECTION_EDGE).contains(&pz)
                    {
                        cover[(px - x0 + (pz - z0) * SECTION_EDGE) as usize] = true;
                    }
                }
                break;
            }
        }
    }
    cover
}

fn section_from_columns(terrain: &ColumnTerrain, sy: i32, sparse: bool) -> DenseSection {
    let ColumnTerrain {
        seed,
        profile,
        origin: [x0, z0],
        ..
    } = *terrain;
    let y0 = sy * SECTION_EDGE;
    let [x1, y1, z1] = [x0, y0, z0].map(|v| v + SECTION_EDGE);
    let mut section = DenseSection::default();
    if sy > *profile.surface_sections().end() {
        return section;
    }
    let caves: Vec<_> = cells([x0, z0], [x1 - 1, z1 - 1], CAVE_CELL)
        .filter_map(|[x, z]| cave(seed, profile, x, z))
        .collect();
    // Shape radii are smaller than the minimum anchor inset from each candidate cell edge.
    let deposits: Vec<_> = [POCKET_CELL, BAND_CELL]
        .into_iter()
        .flat_map(|size| {
            cells([x0, z0], [x1 - 1, z1 - 1], size)
                .filter_map(move |[x, z]| deposit(seed, profile, x, z, size))
        })
        .collect();
    let columns = &terrain.columns;
    let width = SECTION_EDGE as usize;
    let salt = (matches!(profile, Profile::SaltDeposits | Profile::KitchenHerbs)
        && columns.iter().flatten().any(|column| {
            !column.wet() && (y0..y1).contains(&column.top) && column.block(column.top) == SAND
        }))
    .then(|| salt_patches(terrain));
    let patches = (profile.has_crop_patches()
        && columns
            .iter()
            .flatten()
            .any(|column| !column.wet() && (y0..y1).contains(&(column.top + 1))))
    .then(|| crop_patches(seed, profile, [x0, z0], [x1 - 1, z1 - 1]));
    for x in x0..x1 {
        for z in z0..z1 {
            let column = columns[(x - x0) as usize][(z - z0) as usize];
            let horizontal = (x - x0) as usize + (z - z0) as usize * width;
            let end = y1.min(column.top.max(RIVER_LEVEL) + 1);
            if y0 < end {
                let sediment = ShallowDeposit::at(seed, profile, x, z, column.top);
                let data = section.states_mut();
                for y in y0..end {
                    let point = BlockPosition([x, y, z]);
                    let rock = rock_at(column, point, &caves);
                    let state = if rock == SAND
                        && y == column.top
                        && salt.as_ref().is_some_and(|patch| patch[horizontal])
                    {
                        crate::content::SALTY_SAND
                    } else if rock != AIR
                        && rock != SPRING
                        && rock != FOUNDATION
                        && deposits
                            .iter()
                            .any(|deposit| deposit.ore_at(point, column, rock))
                    {
                        IRON_ORE
                    } else {
                        sediment.host(rock, y)
                    };
                    data[horizontal + (y - y0) as usize * width * width] = state;
                }
            }
            if !(y0..y1).contains(&(column.top + 1)) {
                continue;
            }
            let plant_index = horizontal + (column.top + 1 - y0) as usize * width * width;
            let top = BlockPosition([x, column.top, z]);
            let ground = rock_at(column, top, &caves);
            let roll = hash(seed ^ 0xc1e9, x, z);
            let biome = column.beds.map(|beds| beds.biome);
            let wild = if let Some(patches) = &patches {
                patches[(x - x0) as usize][(z - z0) as usize]
            } else {
                (matches!(profile, Profile::Crops | Profile::Climate)
                    && ground == GRASS
                    && !column.wet())
                .then(|| wild_crop_at(seed, x, z, biome.unwrap(), roll))
                .flatten()
            };
            let wild = wild.or_else(|| {
                (profile.farmstead_terrain() && !column.wet())
                    .then(|| fiber_crop_at(seed, profile, x, z, column, ground, roll))
                    .flatten()
            });
            let plant = if let Some(crop) = wild {
                crop
            } else if let Some(flower) = (profile.has_flora() && ground == GRASS && !column.wet())
                .then(|| flower_at(seed, x, z, column.top, biome.unwrap(), roll))
                .flatten()
            {
                flower
            } else if profile == Profile::Vegetation || profile.has_riverbanks() {
                ground_cover(seed, profile, x, z, biome.unwrap(), ground, roll)
            } else {
                match biome {
                    Some(SurfaceBiome::Snowfield) if roll % 7 > 0 => SNOW,
                    Some(SurfaceBiome::Scrub) if roll.is_multiple_of(23) => BUSH,
                    Some(SurfaceBiome::Woodland | SurfaceBiome::Riverside)
                        if ground == GRASS && roll.is_multiple_of(13) =>
                    {
                        FERN
                    }
                    _ if ground == GRASS && roll.is_multiple_of(17) => WILD_GRASS,
                    _ => AIR,
                }
            };
            let plant = if plant == AIR
                && profile == Profile::KitchenHerbs
                && !column.wet()
                && matches!(ground, GRASS | COARSE_DIRT)
            {
                kitchen_herb_at(biome.unwrap(), roll >> 27).unwrap_or(AIR)
            } else {
                plant
            };
            let depth = RIVER_LEVEL - column.top;
            let aquatic = if profile.has_shaped_riverbeds() {
                (2..=5).contains(&depth)
                    && matches!(ground, SAND | CLAY)
                    && river_grass_patch(seed, x, z, column.top)
            } else {
                profile == Profile::Riverbanks
                    && (2..=7).contains(&depth)
                    && matches!(ground, SAND | GRAVEL | CLAY)
                    && roll % 100
                        < (smooth_noise(seed ^ 0x8ab4, x, z, 18, 20) - 9).max(0) as u64 * 3
            };
            if aquatic {
                let plant = if profile.has_climate() && depth >= 3 && (roll >> 19).is_multiple_of(3)
                {
                    crate::content::KELP
                } else {
                    RIVER_GRASS
                };
                section.states_mut()[plant_index] = plant;
            } else if plant != AIR
                && !column.wet()
                && ground != AIR
                && !deposits
                    .iter()
                    .any(|deposit| deposit.ore_at(top, column, ground))
            {
                section.states_mut()[plant_index] = plant;
            }
        }
    }
    let mut put = |x, y, z, state| {
        if (x0..x1).contains(&x) && (y0..y1).contains(&y) && (z0..z1).contains(&z) {
            let index = (x - x0) as usize + width * ((z - z0) as usize + width * (y - y0) as usize);
            let current = section.states()[index];
            if !profile.has_forests() || !is_leaves(state) || current == AIR || is_leaves(current) {
                section.states_mut()[index] = state;
            }
        }
    };
    if profile.surface_sections().contains(&sy) {
        if profile == Profile::Vegetation || profile.has_riverbanks() {
            let tree_cell = if profile.has_forests() { 6 } else { 7 };
            for [cell_x, cell_z] in cells([x0 - 2, z0 - 2], [x1 + 1, z1 + 1], tree_cell) {
                let (x, z, roll) = vegetation_anchor(seed, cell_x, cell_z, tree_cell);
                let local = terrain.sample(x, z);
                if local.top + TREE_TOP_OFFSET < y0 || local.top + 1 >= y1 {
                    continue;
                }
                let biome = local.beds.unwrap().biome;
                let density = if profile.has_forests() {
                    forest_density(seed, x, z, biome)
                } else {
                    let grove = smooth_noise(seed ^ 0x81dc, x, z, 82, 37);
                    match biome {
                        SurfaceBiome::Woodland => 28 + grove,
                        SurfaceBiome::Meadow => (grove - 18).max(0),
                        SurfaceBiome::Scrub => (grove - 26).max(0),
                        SurfaceBiome::Snowfield => (grove - 13).max(0),
                        SurfaceBiome::Riverside => 3 + grove / 2,
                        _ => 0,
                    }
                };
                let ground = BlockPosition([x, local.top, z]);
                if roll % 100 < density as u64
                    && !local.wet()
                    && matches!(local.block(local.top), GRASS | COARSE_DIRT)
                    && (!sparse || allows_sparse_tree(seed, x, z))
                    && profile.bounds().contains(ground)
                    && !cave(
                        seed,
                        profile,
                        x.div_euclid(CAVE_CELL),
                        z.div_euclid(CAVE_CELL),
                    )
                    .is_some_and(|c| c.contains(ground))
                    && !deposit(
                        seed,
                        profile,
                        x.div_euclid(POCKET_CELL),
                        z.div_euclid(POCKET_CELL),
                        POCKET_CELL,
                    )
                    .is_some_and(|pocket| pocket.ore_at(ground, local, local.block(local.top)))
                {
                    let birch = profile == Profile::Temperate
                        && matches!(biome, SurfaceBiome::Woodland | SurfaceBiome::Meadow)
                        && smooth_noise(seed ^ 0xb741, x, z, 72, 100) > 66
                        && (roll >> 17) % 5 != 0;
                    if profile.has_flora() {
                        let root = BlockPosition([x, local.top + 1, z]);
                        let tree = wild_tree(seed, x, z, biome, roll);
                        let forestry = matches!(
                            profile,
                            Profile::Forestry | Profile::SaltDeposits | Profile::KitchenHerbs
                        );
                        let tree = if forestry {
                            tree.canopy_variant(roll >> 8)
                        } else {
                            tree
                        };
                        tree.cells(root, roll, |pos, state| {
                            let [x, y, z] = pos.0;
                            use crate::content::{ACACIA_LOG, POPLAR_LOG, SPRUCE_LOG};
                            let state = if !forestry
                                && matches!(state, ACACIA_LOG | SPRUCE_LOG | POPLAR_LOG)
                            {
                                LOG
                            } else {
                                state
                            };
                            put(x, y, z, state);
                        });
                    } else if birch {
                        grown_birch(x, local.top + 1, z, roll, &mut put);
                    } else {
                        grown_tree(x, local.top + 1, z, biome, roll, &mut put);
                    }
                }
            }
            return section;
        }
        for x in (x0 - 2..x1 + 2).filter(|x| x.rem_euclid(5) == 3) {
            for z in (z0 - 2..z1 + 2).filter(|z| z.rem_euclid(5) == 3) {
                let column = terrain.sample(x, z);
                let tree_roll = hash(seed ^ 0x186d, x, z);
                let forest = if profile == Profile::First {
                    column.valley > 34 && tree_roll.is_multiple_of(4)
                } else {
                    let density = (smooth_noise(seed ^ 0x77a4, x, z, 100, 11) - 3).max(0);
                    let density = match column.beds.unwrap().biome {
                        SurfaceBiome::Woodland => density + 4,
                        SurfaceBiome::Meadow | SurfaceBiome::Riverside => density / 4,
                        SurfaceBiome::Scrub => density / 6,
                        SurfaceBiome::Snowfield => 0,
                        _ => 0,
                    };
                    column.block(column.top) == GRASS && tree_roll % 12 < density as u64
                };
                if forest
                    && (!sparse || allows_sparse_tree(seed, x, z))
                    && profile.bounds().contains(BlockPosition([x, column.top, z]))
                {
                    let ground = BlockPosition([x, column.top, z]);
                    let [cx, cz] = [x.div_euclid(POCKET_CELL), z.div_euclid(POCKET_CELL)];
                    let cave = cave(
                        seed,
                        profile,
                        x.div_euclid(CAVE_CELL),
                        z.div_euclid(CAVE_CELL),
                    );
                    if !cave.is_some_and(|cave| cave.contains(ground))
                        && !deposit(seed, profile, cx, cz, POCKET_CELL)
                            .is_some_and(|pocket| pocket.ore_at(ground, column, GRASS))
                    {
                        tree_at(x, column.top + 1, z, &mut put);
                    }
                }
            }
        }
    }
    section
}

fn vegetation_anchor(seed: u64, x: i32, z: i32, cell_width: i32) -> (i32, i32, u64) {
    let roll = hash(seed ^ 0xdcda, x, z);
    (
        x * cell_width + (roll % cell_width as u64) as i32,
        z * cell_width + ((roll >> 19) % cell_width as u64) as i32,
        roll,
    )
}

fn forest_density(seed: u64, x: i32, z: i32, biome: SurfaceBiome) -> i32 {
    let canopy = smooth_noise(seed ^ 0x81dc, x, z, 108, 100);
    let gaps = smooth_noise(seed ^ 0xe3f5, x, z, 35, 34) - 17;
    let affinity = match biome {
        SurfaceBiome::Woodland | SurfaceBiome::ColdForest => 14,
        SurfaceBiome::Meadow => 0,
        SurfaceBiome::Scrub => -20,
        SurfaceBiome::Snowfield => -10,
        SurfaceBiome::Riverside => -9,
        SurfaceBiome::AlpineMeadow | SurfaceBiome::Desert | SurfaceBiome::RockPeak => return 0,
    };
    (3 * (canopy + gaps + affinity - 43)).clamp(0, 100)
}

fn river_grass_patch(seed: u64, x: i32, z: i32, top: i32) -> bool {
    const PATCH_CELL: i32 = 5;
    let cell_x = x.div_euclid(PATCH_CELL);
    let cell_z = z.div_euclid(PATCH_CELL);
    let roll = hash(seed ^ 0x8ab4, cell_x, cell_z);
    let anchor_x = cell_x * PATCH_CELL + 1 + (roll % 3) as i32;
    let anchor_z = cell_z * PATCH_CELL + 1 + ((roll >> 8) % 3) as i32;
    if x != anchor_x || smooth_noise(seed ^ 0xd32b, anchor_x, anchor_z, 30, 20) < 9 {
        return false;
    }
    if z == anchor_z {
        return true;
    }
    if z == anchor_z + 1 && (roll >> 16).is_multiple_of(4) {
        let anchor = column(seed, Profile::Riverbeds, anchor_x, anchor_z);
        return anchor.top == top && matches!(anchor.block(top), SAND | CLAY);
    }
    false
}

fn wild_tree(seed: u64, x: i32, z: i32, biome: SurfaceBiome, roll: u64) -> Tree {
    let patch = smooth_noise(seed ^ 0xb741, x, z, 72, 100);
    match biome {
        SurfaceBiome::Snowfield | SurfaceBiome::ColdForest => vegetation::SPRUCE,
        SurfaceBiome::Scrub => vegetation::ACACIA,
        SurfaceBiome::Riverside => vegetation::POPLAR,
        SurfaceBiome::Meadow if (roll >> 17).is_multiple_of(6) => vegetation::APPLE,
        SurfaceBiome::Woodland | SurfaceBiome::Meadow if patch > 60 => vegetation::BIRCH,
        _ => vegetation::OAK,
    }
}

fn wild_crop_at(seed: u64, x: i32, z: i32, biome: SurfaceBiome, roll: u64) -> Option<BlockState> {
    use crate::CropKind;
    if smooth_noise(seed ^ 0x7e56, x, z, 24, 100) <= 60 || !roll.is_multiple_of(6) {
        return None;
    }
    let candidates: &[CropKind] = match biome {
        SurfaceBiome::Meadow => &[
            CropKind::Wheat,
            CropKind::Cabbage,
            CropKind::Bean,
            CropKind::Carrot,
            CropKind::Strawberry,
        ],
        SurfaceBiome::Scrub => &[CropKind::Wheat, CropKind::Tomato, CropKind::Peanut],
        SurfaceBiome::Woodland => &[CropKind::Potato, CropKind::Onion, CropKind::WhiteMushroom],
        SurfaceBiome::Riverside => &[
            CropKind::Soybean,
            CropKind::Rice,
            CropKind::Cucumber,
            CropKind::Watermelon,
        ],
        SurfaceBiome::ColdForest => &[CropKind::Potato, CropKind::Onion],
        SurfaceBiome::AlpineMeadow => &[CropKind::Cabbage, CropKind::Carrot],
        SurfaceBiome::Snowfield | SurfaceBiome::Desert | SurfaceBiome::RockPeak => return None,
    };
    let kind = candidates[((roll >> 16) % candidates.len() as u64) as usize];
    Some(kind.blocks()[0])
}

fn kitchen_herb_at(biome: SurfaceBiome, roll: u64) -> Option<BlockState> {
    use crate::CropKind as Herb;
    let herb = match biome {
        SurfaceBiome::Meadow | SurfaceBiome::Woodland if roll.is_multiple_of(31) => {
            Herb::SpringOnion
        }
        SurfaceBiome::Meadow | SurfaceBiome::Woodland if roll.is_multiple_of(67) => Herb::Garlic,
        SurfaceBiome::Riverside if roll.is_multiple_of(43) => Herb::Ginger,
        SurfaceBiome::Scrub if roll.is_multiple_of(67) => Herb::Chili,
        SurfaceBiome::Scrub | SurfaceBiome::Meadow if roll.is_multiple_of(113) => Herb::Cumin,
        SurfaceBiome::Woodland if roll.is_multiple_of(97) => Herb::SichuanPepper,
        SurfaceBiome::Woodland | SurfaceBiome::Riverside if roll.is_multiple_of(151) => {
            Herb::StarAnise
        }
        // Open meadows provide a source when shaped riverbanks have no dry crop patches.
        SurfaceBiome::Meadow | SurfaceBiome::Riverside if roll.is_multiple_of(127) => {
            Herb::Cucumber
        }
        _ => return None,
    };
    Some(herb.blocks()[0])
}

fn fiber_crop_at(
    seed: u64,
    profile: Profile,
    x: i32,
    z: i32,
    column: Column,
    ground: BlockState,
    roll: u64,
) -> Option<BlockState> {
    let biome = column.beds?.biome;
    let roll = roll >> 23;
    if matches!(biome, SurfaceBiome::Riverside)
        && column.top == RIVER_LEVEL
        && matches!(ground, GRASS | SAND)
        && roll.is_multiple_of(13)
        && [[1, 0], [-1, 0], [0, 1], [0, -1]]
            .into_iter()
            .any(|[dx, dz]| self::column(seed, profile, x + dx, z + dz).wet())
    {
        return Some(crate::content::WILD_SUGAR_CANE);
    }
    if !roll.is_multiple_of(149) || !matches!(ground, GRASS | COARSE_DIRT) {
        return None;
    }
    let open_ground = matches!(
        biome,
        SurfaceBiome::Meadow | SurfaceBiome::Scrub | SurfaceBiome::Riverside
    ) || (matches!(biome, SurfaceBiome::Woodland | SurfaceBiome::ColdForest)
        && forest_density(seed, x, z, biome) < 44);
    open_ground.then_some(crate::content::WILD_COTTON)
}

const CROP_PATCH_CELL: i32 = 12;

fn crop_patches(
    seed: u64,
    profile: Profile,
    min: [i32; 2],
    max: [i32; 2],
) -> [[Option<BlockState>; SECTION_EDGE as usize]; SECTION_EDGE as usize] {
    let mut patches = [[None; SECTION_EDGE as usize]; SECTION_EDGE as usize];
    for [cx, cz] in cells(min, max, CROP_PATCH_CELL) {
        let roll = hash(seed ^ 0xe716, cx, cz);
        let [x0, z0] = [cx * CROP_PATCH_CELL, cz * CROP_PATCH_CELL];
        let x = x0 + 2 + (roll % 8) as i32;
        let z = z0 + 2 + ((roll >> 8) % 8) as i32;
        let prefer_rice =
            (roll >> 18).is_multiple_of(3) && column(seed, profile, x, z).top <= RIVER_LEVEL + 3;
        let mut site = None;
        let mut probes = [
            [x, z],
            [x0 + 2, z0 + 2],
            [x0 + 9, z0 + 2],
            [x0 + 2, z0 + 9],
            [x0 + 9, z0 + 9],
            [x0, z],
            [x0 + 11, z],
            [x, z0],
            [x, z0 + 11],
        ];
        probes[1..].rotate_left(((roll >> 26) % 8) as usize);
        for [x, z] in probes {
            let pool = crop_site(seed, profile, x, z);
            if !pool.is_empty() {
                site.get_or_insert(([x, z], pool));
                if !prefer_rice || pool == [crate::CropKind::Rice] {
                    site = Some(([x, z], pool));
                    break;
                }
            }
        }
        let Some(([x, z], pool)) = site else {
            continue;
        };
        let crop = pool[((roll >> 32) % pool.len() as u64) as usize];
        let count = match crop {
            crate::CropKind::Wheat | crate::CropKind::Potato | crate::CropKind::Rice => {
                3 + ((roll >> 41) % 4) as usize
            }
            crate::CropKind::Bean
            | crate::CropKind::Soybean
            | crate::CropKind::Onion
            | crate::CropKind::Carrot
            | crate::CropKind::Cabbage => 2 + ((roll >> 41) % 3) as usize,
            _ => 1 + ((roll >> 41) % 3) as usize,
        };
        let mut nearby: [[i32; 2]; 25] =
            std::array::from_fn(|i| [x + i as i32 / 5 - 2, z + i as i32 % 5 - 2]);
        nearby.sort_unstable_by_key(|&[px, pz]| ([px, pz] != [x, z], hash(roll, px, pz)));
        for [px, pz] in nearby
            .into_iter()
            .filter(|&[px, pz]| {
                px.div_euclid(CROP_PATCH_CELL) == cx
                    && pz.div_euclid(CROP_PATCH_CELL) == cz
                    && ([px, pz] == [x, z] || crop_site(seed, profile, px, pz).contains(&crop))
            })
            .take(count)
        {
            if (min[0]..=max[0]).contains(&px) && (min[1]..=max[1]).contains(&pz) {
                patches[(px - min[0]) as usize][(pz - min[1]) as usize] = Some(crop.blocks()[0]);
            }
        }
    }
    patches
}

fn crop_site(seed: u64, profile: Profile, x: i32, z: i32) -> &'static [crate::CropKind] {
    use crate::CropKind::*;
    let local = column(seed, profile, x, z);
    if local.wet() {
        return &[];
    }
    let ground = local.block(local.top);
    let biome = local.beds.unwrap().biome;
    if profile.farmstead_terrain() {
        match (biome, ground) {
            (SurfaceBiome::Meadow, GRASS) => {
                return if smooth_noise(seed ^ 0xb10a, x, z, 27, 25) >= 12 {
                    &[Wheat, Wheat, Wheat, Bean, Cabbage, Carrot, Strawberry]
                } else {
                    &[Wheat, Wheat, Wheat, Potato, Bean]
                };
            }
            (SurfaceBiome::Riverside, GRASS) if local.top > RIVER_LEVEL => {
                return if climate_heat(seed, x, z) >= 36 {
                    &[Wheat, Wheat, Wheat, Soybean, Bean, Cucumber, Watermelon]
                } else {
                    &[Wheat, Wheat, Wheat, Soybean, Carrot, Cucumber]
                };
            }
            (SurfaceBiome::ColdForest, GRASS)
                if forest_density(seed, x, z, SurfaceBiome::ColdForest) < 20 =>
            {
                return &[Wheat, Potato, Carrot];
            }
            _ => {}
        }
    }
    match biome {
        SurfaceBiome::Meadow if ground == GRASS => {
            if smooth_noise(seed ^ 0xb10a, x, z, 27, 25) >= 12 {
                if matches!(profile, Profile::MeadowCabbage | Profile::RiverNetwork) {
                    &[Wheat, Wheat, Wheat, Bean, Strawberry, Cabbage]
                } else {
                    &[Wheat, Wheat, Wheat, Bean, Strawberry]
                }
            } else {
                &[Wheat]
            }
        }
        SurfaceBiome::Woodland if ground == GRASS => {
            if forest_density(seed, x, z, SurfaceBiome::Woodland) >= 40 {
                &[WhiteMushroom, WhiteMushroom, Potato]
            } else {
                &[Onion, Onion, Onion, Potato]
            }
        }
        SurfaceBiome::Scrub if matches!(ground, GRASS | COARSE_DIRT) => {
            if ground == GRASS {
                &[Wheat, Tomato, Tomato, Peanut, Peanut]
            } else {
                &[Tomato, Peanut, Peanut]
            }
        }
        SurfaceBiome::Riverside if local.top == RIVER_LEVEL => {
            if [[1, 0], [-1, 0], [0, 1], [0, -1]]
                .into_iter()
                .any(|[dx, dz]| column(seed, profile, x + dx, z + dz).wet())
            {
                &[Rice]
            } else if profile.farmstead_terrain() && ground == GRASS {
                &[Wheat, Wheat, Soybean, Cabbage]
            } else {
                &[]
            }
        }
        SurfaceBiome::Riverside if ground == GRASS => {
            if climate_heat(seed, x, z) >= 36 {
                &[Soybean, Soybean, Cucumber, Watermelon]
            } else {
                &[Soybean, Soybean, Cucumber]
            }
        }
        SurfaceBiome::ColdForest if ground == GRASS => &[Potato],
        SurfaceBiome::AlpineMeadow if ground == GRASS => &[Carrot, Cabbage],
        _ => &[],
    }
}

fn flower_at(
    seed: u64,
    x: i32,
    z: i32,
    height: i32,
    biome: SurfaceBiome,
    roll: u64,
) -> Option<BlockState> {
    let patch = smooth_noise(seed ^ 0xda12, x, z, 15, 100);
    if patch < 70 || roll % 10 >= 3 {
        return None;
    }
    match biome {
        SurfaceBiome::Riverside => Some(IRIS),
        SurfaceBiome::AlpineMeadow => Some(GENTIAN),
        SurfaceBiome::Snowfield if patch > 83 => Some(GENTIAN),
        SurfaceBiome::Meadow | SurfaceBiome::Woodland if height >= 60 => Some(GENTIAN),
        SurfaceBiome::Woodland => Some(CORNFLOWER),
        SurfaceBiome::Meadow => Some(match smooth_noise(seed ^ 0x24ad, x, z, 39, 30) {
            0..=10 => DANDELION,
            11..=16 => POPPY,
            17..=20 => DAISY,
            _ => CORNFLOWER,
        }),
        _ => None,
    }
}

fn ground_cover(
    seed: u64,
    profile: Profile,
    x: i32,
    z: i32,
    biome: SurfaceBiome,
    ground: BlockState,
    roll: u64,
) -> BlockState {
    let patch = smooth_noise(seed ^ 0xb10a, x, z, 27, 25);
    if profile == Profile::Temperate
        && biome == SurfaceBiome::Meadow
        && ground == GRASS
        && smooth_noise(seed ^ 0xda12, x, z, 15, 100) > 78
        && roll % 10 < 3
    {
        return DANDELION;
    }
    if profile.has_riverbanks() && biome != SurfaceBiome::Snowfield {
        let (density, plant) = match (biome, ground) {
            (SurfaceBiome::Riverside, GRASS) => (2 * (patch - 13), FERN),
            (SurfaceBiome::Woodland | SurfaceBiome::ColdForest, GRASS) => (2 * (patch - 9), FERN),
            (SurfaceBiome::Meadow | SurfaceBiome::AlpineMeadow, GRASS) => {
                (2 * (patch - 10), WILD_GRASS)
            }
            (SurfaceBiome::Scrub, GRASS | COARSE_DIRT) => (patch - 11, BUSH),
            (SurfaceBiome::Desert, SAND | GRAVEL) => ((patch - 15) / 2, BUSH),
            _ => (0, AIR),
        };
        return if roll % 100 < density.max(0) as u64 {
            plant
        } else {
            AIR
        };
    }
    match biome {
        SurfaceBiome::Snowfield if patch + (roll % 6) as i32 > 8 => SNOW,
        SurfaceBiome::Riverside
            if matches!(ground, GRASS | SAND | GRAVEL) && (roll % 90) < (8 + patch) as u64 =>
        {
            FERN
        }
        SurfaceBiome::Woodland if ground == GRASS && (roll % 110) < (4 + patch) as u64 => FERN,
        SurfaceBiome::Scrub
            if matches!(ground, GRASS | COARSE_DIRT) && (roll % 110) < (3 + patch / 2) as u64 =>
        {
            BUSH
        }
        SurfaceBiome::Meadow if ground == GRASS && (roll % 100) < (4 + patch) as u64 => WILD_GRASS,
        _ => AIR,
    }
}

fn grown_tree(
    x: i32,
    y: i32,
    z: i32,
    biome: SurfaceBiome,
    roll: u64,
    put: &mut impl FnMut(i32, i32, i32, BlockState),
) {
    let height = match biome {
        SurfaceBiome::Snowfield => 6 + ((roll >> 31) % 2) as i32,
        SurfaceBiome::Riverside => 5 + ((roll >> 31) % 3) as i32,
        SurfaceBiome::Scrub => 3 + ((roll >> 31) % 2) as i32,
        _ => 4 + ((roll >> 31) % 3) as i32,
    };
    for layer in 0..if biome == SurfaceBiome::Snowfield {
        5
    } else {
        4
    } {
        let radius = if layer == 0 {
            0
        } else if biome == SurfaceBiome::Scrub || layer == 1 {
            1
        } else if biome == SurfaceBiome::Snowfield {
            1 + i32::from(layer % 2 == 0)
        } else {
            2
        };
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if dx.abs() + dz.abs() < radius * 2
                    || (roll >> ((dx + dz + 4) as u32)) & 1 == 0
                    || radius < 2
                {
                    put(x + dx, y + height - layer, z + dz, LEAVES);
                }
            }
        }
    }
    for dy in 0..height {
        put(x, y + dy, z, LOG);
    }
}

pub(crate) fn grown_birch(
    x: i32,
    y: i32,
    z: i32,
    roll: u64,
    put: &mut impl FnMut(i32, i32, i32, BlockState),
) {
    let top = y + 6 + (roll % 3) as i32;
    for layer in 0..4 {
        for dx in -2_i32..=2 {
            for dz in -2_i32..=2 {
                let distance = dx.abs() + dz.abs();
                let crown = [1, 2, 3, 2][layer];
                if distance <= crown && (distance != 0 || layer == 0) {
                    put(x + dx, top - layer as i32, z + dz, BIRCH_LEAVES);
                }
            }
        }
    }
    for trunk_y in y..top {
        put(x, trunk_y, z, BIRCH_LOG);
    }
}

pub(crate) fn spawn(seed: u64, profile: Profile) -> Player {
    let (x, column) = (0..=160)
        .step_by(5)
        .find_map(|x| {
            let column = column(seed, profile, x, 0);
            (column.valley >= 26 && column.top > RIVER_LEVEL + 6).then_some((x, column))
        })
        .unwrap_or_else(|| {
            (0..=640)
                .step_by(5)
                .map(|x| (x, column(seed, profile, x, 0)))
                .max_by_key(|&(_, column)| column.top)
                .unwrap()
        });
    player_at(seed, profile, x, 0, column.top, None)
}

fn player_at(
    seed: u64,
    profile: Profile,
    x: i32,
    z: i32,
    y: i32,
    bank: Option<[i32; 2]>,
) -> Player {
    Player {
        feet: [x as f32 + 0.5, (y + 1) as f32, z as f32 + 0.5],
        yaw: if let Some([bx, bz]) = bank.filter(|&bank| bank != [x, z]) {
            ((bx - x) as f32).atan2((z - bz) as f32)
        } else if profile == Profile::First {
            first_river_offset(seed, x, 0).signum() as f32 * -1.18
        } else {
            let (dx, dz) = [
                (-30_i32, 0_i32),
                (30, 0),
                (0, -30),
                (0, 30),
                (-30, -30),
                (30, -30),
                (-30, 30),
                (30, 30),
            ]
            .into_iter()
            .min_by_key(|&(dx, dz)| surface_sample(seed, profile, x + dx, z + dz).height)
            .unwrap();
            (dx as f32).atan2(-dz as f32)
        },
        pitch: -0.27,
        vertical_speed: 0.0,
        horizontal_motion: [0.0; 2],
        ice_inertia: false,
        jump_cooldown: 0,
        crouched: false,
        swimming: false,
    }
}

pub(crate) fn locate_iron(
    seed: u64,
    profile: Profile,
    origin: BlockPosition,
) -> Option<BlockPosition> {
    let [x, _, z] = origin.0;
    let distance = |p: BlockPosition| -> i64 {
        (0..3)
            .map(|axis| (i64::from(p.0[axis]) - i64::from(origin.0[axis])).pow(2))
            .sum()
    };
    [POCKET_CELL, BAND_CELL]
        .into_iter()
        .flat_map(|size| {
            cells(
                [x - SEARCH_RADIUS, z - SEARCH_RADIUS],
                [x + SEARCH_RADIUS, z + SEARCH_RADIUS],
                size,
            )
            .filter_map(move |[x, z]| deposit(seed, profile, x, z, size))
        })
        .filter_map(|deposit| {
            let [x, y, z] = deposit.shape.center.0;
            let local = column(seed, profile, x, z);
            let candidates = [y, y + 1, y - 1];
            let caves: Vec<_> = cave(
                seed,
                profile,
                x.div_euclid(CAVE_CELL),
                z.div_euclid(CAVE_CELL),
            )
            .into_iter()
            .collect();
            candidates
                .into_iter()
                .map(|y| BlockPosition([x, y, z]))
                .find(|&point| {
                    let host = rock_at(local, point, &caves);
                    profile.bounds().contains(point)
                        && host != AIR
                        && host != SPRING
                        && host != FOUNDATION
                        && deposit.ore_at(point, local, host)
                })
        })
        .filter(|&p| distance(p) <= i64::from(SEARCH_RADIUS).pow(2))
        .min_by_key(|&p| (distance(p), p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SectionIndex;

    #[test]
    fn iron_band_continues_through_horizontal_and_vertical_section_faces() {
        let seed = 1122;
        let profile = Profile::First;
        let band = cells([-700, -700], [500, 500], BAND_CELL)
            .filter_map(|[x, z]| deposit(seed, profile, x, z, BAND_CELL))
            .find(|band| band.shape.center.0[1] == 0)
            .expect("fixture needs a band spanning the vertical section boundary");
        let [x, _, z] = band.shape.center.0;
        let section_y = |y| BlockPosition([x, y, z]).split().0;
        let crosses = |a: BlockPosition, b: BlockPosition| {
            let state = |point: BlockPosition| {
                let (pos, index) = point.split();
                section(seed, profile, pos, false).get(index)
            };
            state(a) == IRON_ORE && state(b) == IRON_ORE && a.split().0 != b.split().0
        };
        assert!(crosses(BlockPosition([x, -1, z]), BlockPosition([x, 0, z])));
        let [rx, _, rz] = band.shape.radius;
        let a_horizontal_face_contains_ore = (-rx..=rx).any(|offset| {
            crosses(
                BlockPosition([x + offset - 1, 0, z]),
                BlockPosition([x + offset, 0, z]),
            )
        }) || (-rz..=rz).any(|offset| {
            crosses(
                BlockPosition([x, 0, z + offset - 1]),
                BlockPosition([x, 0, z + offset]),
            )
        });
        assert!(a_horizontal_face_contains_ore);
        let upper = section(seed, profile, section_y(0), false);
        let _neighbor = section(seed, profile, section_y(-1), false);
        let rebuilt = section(seed, profile, section_y(0), false);
        assert!(SectionIndex::all().all(|index| upper.get(index) == rebuilt.get(index)));
    }

    #[test]
    fn water_and_shallow_outcrops_are_visible_across_seeds_and_negative_coordinates() {
        let profile = Profile::First;
        for seed in [1, 1122, u64::MAX] {
            let river_x = (-160..160)
                .find(|&x| column(seed, profile, x, -51).wet())
                .unwrap();
            let water = BlockPosition([river_x, RIVER_LEVEL, -51]);
            let (page, cell) = water.split();
            assert_eq!(section(seed, profile, page, false).get(cell), SPRING);
            for origin in [
                BlockPosition([-1900, 41, -1850]),
                BlockPosition([430, 42, 508]),
            ] {
                let ore = locate_iron(seed, profile, origin).unwrap();
                let (page, cell) = ore.split();
                assert_eq!(section(seed, profile, page, false).get(cell), IRON_ORE);
                let [x, _, z] = ore.0;
                let top = BlockPosition([x, column(seed, profile, x, z).top, z]);
                let (page, cell) = top.split();
                assert_eq!(section(seed, profile, page, false).get(cell), IRON_ORE);
            }
        }
    }

    #[test]
    fn varied_beds_change_height_and_thickness_and_iron_stays_in_the_host() {
        let profile = Profile::Varied;
        let along = -56;
        let thicknesses: std::collections::BTreeSet<_> = (-1024..1024)
            .step_by(4)
            .map(|x| {
                let col = column(1122, profile, x, along);
                let beds = col.beds.unwrap();
                assert_eq!(col.block(beds.tuff_top.min(col.top)), TUFF);
                if col.top - beds.depth > beds.andesite_top {
                    assert_eq!(col.block(beds.andesite_top), ANDESITE);
                }
                assert!((beds.tuff_top + 1..=beds.andesite_top).contains(&col.seam));
                (beds.tuff_top, beds.andesite_top - beds.tuff_top)
            })
            .collect();
        assert!(thicknesses.len() > 20);

        let seed = 1122;
        let band = cells([-1200, 300], [-500, 1200], BAND_CELL)
            .find_map(|[x, z]| deposit(seed, profile, x, z, BAND_CELL))
            .unwrap();
        let ore = locate_iron(seed, profile, band.shape.center).unwrap();
        assert_eq!(ore, band.shape.center);
        let (page, index) = ore.split();
        assert_eq!(section(seed, profile, page, false).get(index), IRON_ORE);
        let [x, y, z] = ore.0;
        assert_eq!(column(seed, profile, x, z).block(y), ANDESITE);
    }

    #[test]
    fn varied_world_combines_landforms_and_biomes_in_the_same_region() {
        for seed in [1122, 263, 20261209] {
            let mut landforms = 0_u8;
            let mut biomes_on_plateaus = 0_u8;
            for x in (-2048..2048).step_by(32) {
                for z in (-2048..2048).step_by(32) {
                    let sample = surface_sample(seed, Profile::Varied, x, z);
                    landforms |= 1 << sample.landform as u8;
                    if sample.landform == Landform::Plateau {
                        biomes_on_plateaus |= 1 << sample.biome as u8;
                    }
                }
            }
            assert_eq!(landforms.count_ones(), 4);
            assert!(biomes_on_plateaus.count_ones() >= 2);
        }
    }

    #[test]
    fn floodplain_shores_stay_low_while_highland_channels_can_cut_deep() {
        for seed in [1122, 263, 20261209] {
            let profile = Profile::Floodplains;
            let mut gentle_shores = 0;
            for z in (-900..900).step_by(29) {
                let mut west = surface_sample(seed, profile, -900, z);
                for x in -899..900 {
                    let east = surface_sample(seed, profile, x, z);
                    if west.wet != east.wet {
                        let dry = if east.wet { west } else { east };
                        if dry.landform == Landform::Floodplain {
                            assert!(
                                dry.height <= RIVER_LEVEL + 3,
                                "steep floodplain at {x}, {z}"
                            );
                            gentle_shores += 1;
                        }
                    }
                    west = east;
                }
            }
            assert!(gentle_shores > 100);
        }
        let canyon = |x| surface_sample(263, Profile::Floodplains, x, 0);
        assert!(canyon(-626).wet);
        assert!(canyon(-656).height >= 65 && canyon(-593).height >= 65);
    }

    #[test]
    fn riverbanks_form_uneven_flush_shelves_with_mixed_wet_sediment() {
        for seed in [1122, 263, 20261209] {
            let profile = Profile::Riverbanks;
            let mut widths = std::collections::BTreeSet::new();
            let mut sediment = std::collections::BTreeSet::new();
            let (mut riverbed_columns, mut deep_columns) = (0, 0);
            let mut edges = 0;
            for along in (-768..768).step_by(31) {
                for swap in [false, true] {
                    let sample = |across| {
                        let [x, z] = if swap {
                            [along, across]
                        } else {
                            [across, along]
                        };
                        column(seed, profile, x, z)
                    };
                    let mut previous = sample(-768);
                    for across in -767..768 {
                        let next = sample(across);
                        if next.wet() {
                            sediment.insert(next.block(next.top));
                            if next.beds.unwrap().landform == Landform::Floodplain {
                                riverbed_columns += 1;
                                deep_columns += usize::from(next.top <= RIVER_LEVEL - 3);
                            }
                        }
                        if previous.wet() != next.wet() {
                            let (dry, start, direction) = if previous.wet() {
                                (next, across, 1)
                            } else {
                                (previous, across - 1, -1)
                            };
                            if dry.beds.unwrap().landform == Landform::Floodplain {
                                assert_eq!(
                                    dry.top, RIVER_LEVEL,
                                    "seed {seed}, line {along}, bank {across}"
                                );
                                assert!(matches!(dry.block(dry.top), SAND | GRAVEL));
                                widths.insert(
                                    (0..16)
                                        .take_while(|&i| {
                                            sample(start + i * direction).top == RIVER_LEVEL
                                        })
                                        .count(),
                                );
                                edges += 1;
                            }
                        }
                        previous = next;
                    }
                }
            }
            assert!(
                edges > 100 && widths.len() > 3,
                "seed {seed}: {edges} edges, widths {widths:?}"
            );
            assert_eq!(sediment, [SAND, GRAVEL, CLAY].into_iter().collect());
            assert!(
                deep_columns * 4 > riverbed_columns,
                "seed {seed}: {deep_columns} deep of {riverbed_columns} riverbed columns"
            );
        }
        for x in -656..=-593 {
            assert_eq!(
                column(263, Profile::Riverbanks, x, 0).top,
                column(263, Profile::Vegetation, x, 0).top
            );
        }
    }

    #[test]
    fn vegetation_anchors_are_seeded_without_fixed_remainders_and_crowns_vary_by_biome() {
        let anchors = |seed| {
            (-16..16)
                .map(|x| vegetation_anchor(seed, x, 0, 7))
                .collect::<Vec<_>>()
        };
        let first = anchors(1122);
        assert_eq!(first, anchors(1122));
        assert_ne!(first, anchors(263));
        let remainders: std::collections::BTreeSet<_> =
            first.iter().map(|(x, _, _)| x.rem_euclid(7)).collect();
        assert!(remainders.len() >= 5);
        let canopy = |biome| {
            let mut cells = Vec::new();
            grown_tree(0, 2, 0, biome, 37, &mut |x, y, z, block| {
                cells.push((x, y, z, block))
            });
            cells
        };
        assert!(
            canopy(SurfaceBiome::Snowfield)
                .iter()
                .map(|cell| cell.1)
                .max()
                > canopy(SurfaceBiome::Scrub).iter().map(|cell| cell.1).max()
        );
    }

    #[test]
    fn flora_profile_generates_every_flower_and_tree_canopy() {
        use crate::{
            SectionIndex,
            content::{ACACIA_LEAVES, APPLE_LEAVES, POPLAR_LEAVES, SPRUCE_LEAVES},
        };

        let mut missing = std::collections::BTreeSet::from([
            DANDELION,
            POPPY,
            DAISY,
            CORNFLOWER,
            IRIS,
            GENTIAN,
            LEAVES,
            BIRCH_LEAVES,
            SPRUCE_LEAVES,
            POPLAR_LEAVES,
            APPLE_LEAVES,
            ACACIA_LEAVES,
        ]);
        'seed: for seed in [1122, 263, 20261209] {
            for x in (-20..=20).step_by(3) {
                for z in (-20..=20).step_by(3) {
                    for y in 1..=5 {
                        let position = SectionPosition::new([x, y, z]).unwrap();
                        let world = section(seed, Profile::Flora, position, false);
                        for index in SectionIndex::all() {
                            missing.remove(&world.get(index));
                        }
                        if missing.is_empty() {
                            break 'seed;
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "missing wild vegetation: {missing:?}");
    }

    #[test]
    fn temperate_profile_adds_vegetation_without_changing_version_eight() {
        use crate::SectionIndex;

        let mut birch = false;
        let mut flowers = false;
        'sample: for x in -12..=12 {
            for z in -12..=15 {
                for y in 2..=5 {
                    let pos = SectionPosition::new([x, y, z]).unwrap();
                    let old = section(1122, Profile::Forests, pos, false);
                    let new = section(1122, Profile::Temperate, pos, false);
                    for index in SectionIndex::all() {
                        assert!(!matches!(
                            old.get(index),
                            BIRCH_LOG | BIRCH_LEAVES | DANDELION
                        ));
                        birch |= new.get(index) == BIRCH_LOG;
                        flowers |= new.get(index) == DANDELION;
                    }
                    if birch && flowers {
                        break 'sample;
                    }
                }
            }
        }
        assert!(birch, "no birch logs in the temperate sample");
        assert!(flowers, "no dandelions in the temperate sample");
    }

    #[test]
    fn woodland_generation_has_clearings_scattered_trees_and_dense_stands() {
        use crate::content::LOG;
        use std::collections::BTreeMap;

        let seed = 1122;
        let profile = Profile::Forests;
        let mut sections = BTreeMap::new();
        let mut density_bands = [false; 3];
        for area_x in -4..4 {
            for area_z in -4..4 {
                let mut plantable = 0;
                let mut trees = 0;
                for x in area_x * 32..(area_x + 1) * 32 {
                    for z in area_z * 32..(area_z + 1) * 32 {
                        let local = column(seed, profile, x, z);
                        if matches!(local.block(local.top), GRASS | COARSE_DIRT) {
                            plantable += 1;
                            let (page, cell) = BlockPosition([x, local.top + 1, z]).split();
                            let terrain = sections
                                .entry(page)
                                .or_insert_with(|| section(seed, profile, page, false));
                            trees += usize::from(terrain.get(cell) == LOG);
                        }
                    }
                }
                if plantable >= 768 {
                    density_bands[0] |= trees <= 1;
                    density_bands[1] |= (4..=10).contains(&trees);
                    density_bands[2] |= trees >= 18;
                }
            }
        }
        assert_eq!(density_bands, [true; 3]);
    }

    #[test]
    fn riverbanks_leave_sand_bare_and_break_grass_into_sparser_patches() {
        let seed = 1122;
        let mut old_shore_grass = 0;
        let mut shore_grass = 0;
        let mut meadow_grass = 0;
        for x in -100..100 {
            for z in -100..100 {
                let roll = hash(seed ^ 0xc1e9, x, z);
                let shore = |profile, state| {
                    ground_cover(seed, profile, x, z, SurfaceBiome::Riverside, state, roll)
                };
                assert_eq!(shore(Profile::Riverbanks, SAND), AIR);
                assert_eq!(shore(Profile::Riverbanks, GRAVEL), AIR);
                old_shore_grass += usize::from(shore(Profile::Vegetation, GRASS) != AIR);
                shore_grass += usize::from(shore(Profile::Riverbanks, GRASS) != AIR);
                meadow_grass += usize::from(
                    ground_cover(
                        seed,
                        Profile::Riverbanks,
                        x,
                        z,
                        SurfaceBiome::Meadow,
                        GRASS,
                        roll,
                    ) != AIR,
                );
            }
        }
        assert!(shore_grass > 0 && shore_grass * 3 < old_shore_grass);
        assert!(meadow_grass > shore_grass && meadow_grass < 4000);
    }

    #[test]
    fn new_stone_age_meadow_has_cabbage_without_changing_the_old_profile() {
        let position = BlockPosition([17, 43, -124]);
        let (page, cell) = position.split();
        let old = section(1122, Profile::CropPatches, page, false);
        let new = section(1122, Profile::MeadowCabbage, page, false);
        assert_eq!(
            surface_sample(1122, Profile::MeadowCabbage, 17, -124).biome,
            SurfaceBiome::Meadow,
        );
        assert_ne!(old.get(cell), crate::CropKind::Cabbage.blocks()[0]);
        assert_eq!(new.get(cell), crate::CropKind::Cabbage.blocks()[0]);
        for (&before, &after) in old.states().iter().zip(new.states()) {
            if before != after {
                assert!(before == AIR || crate::content::is_plant(before));
                assert!(after == AIR || crate::content::is_plant(after));
            }
        }
    }

    #[test]
    fn river_grass_generates_in_submerged_patches() {
        let origin = SectionPosition::new([1, 1, 2]).unwrap();
        let page = section(1122, Profile::Riverbanks, origin, false);
        let grass: Vec<_> = page
            .states()
            .iter()
            .enumerate()
            .filter_map(|(index, &state)| (state == RIVER_GRASS).then_some(index))
            .collect();
        assert!(!grass.is_empty());
        for index in grass {
            let y = 16 + index / 256;
            assert!(y < RIVER_LEVEL as usize);
            assert_eq!(page.states()[index + 256], SPRING);
        }
        let old_page = section(1122, Profile::Vegetation, origin, false);
        assert!(!old_page.states().contains(&RIVER_GRASS));
    }

    #[test]
    fn riverbeds_keep_open_water_and_sparse_grass_on_shallower_sediment() {
        let mut old_count = 0;
        let mut new_count = 0;
        let mut patches = std::collections::BTreeMap::<_, usize>::new();
        for section_x in 0..=2 {
            for section_z in 0..=4 {
                let pos = SectionPosition::new([section_x, 1, section_z]).unwrap();
                old_count += section(1122, Profile::Riverbanks, pos, false)
                    .states()
                    .iter()
                    .filter(|&&state| state == RIVER_GRASS)
                    .count();
                let page = section(1122, Profile::Riverbeds, pos, false);
                for index in SectionIndex::all().filter(|&index| page.get(index) == RIVER_GRASS) {
                    let [x, y, z] = index.coordinates();
                    assert!((16..=19).contains(&(16 + y)));
                    assert_eq!(page.states()[index.offset() + 256], SPRING);
                    let x = section_x * 16 + x as i32;
                    let z = section_z * 16 + z as i32;
                    *patches
                        .entry((x.div_euclid(5), z.div_euclid(5)))
                        .or_default() += 1;
                    new_count += 1;
                }
            }
        }
        assert!(
            new_count > 0 && 2 * new_count < old_count,
            "{new_count} of {old_count}"
        );
        assert!(patches.values().all(|&count| count <= 2));
    }
}

#[cfg(test)]
#[test]
fn farmstead_has_all_three_shallow_deposits_in_its_normal_seeded_sections() {
    let mut found = [false; 3];
    for x in -4..=4 {
        for z in -4..=4 {
            for y in 1..=4 {
                let page = section(
                    1122,
                    Profile::Farmstead,
                    SectionPosition::new([x, y, z]).unwrap(),
                    false,
                );
                for index in crate::SectionIndex::all() {
                    if let Some(kind) = [LIMESTONE, NATIVE_COPPER_ORE, COAL_ORE]
                        .into_iter()
                        .position(|state| state == page.get(index))
                    {
                        found[kind] = true;
                    }
                }
                if found == [true; 3] {
                    return;
                }
            }
        }
    }
    assert_eq!(found, [true; 3]);
}
