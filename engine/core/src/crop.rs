use serde::{Deserialize, Serialize};

use crate::{
    BlockState, WORLD_DAY_TICKS,
    content::{
        BEAN_CROP, CABBAGE_CROP, CARROT_CROP, COTTON_CROP, CROP, CUCUMBER_CROP, Item, ONION_CROP,
        PEANUT_CROP, POTATO_CROP, RICE_CROP, RIPE_BEAN, RIPE_CABBAGE, RIPE_CARROT, RIPE_COTTON,
        RIPE_CROP, RIPE_CUCUMBER, RIPE_ONION, RIPE_PEANUT, RIPE_POTATO, RIPE_RICE, RIPE_SOYBEAN,
        RIPE_STRAWBERRY, RIPE_SUGAR_CANE, RIPE_TOMATO, RIPE_WATERMELON, RIPE_WHITE_MUSHROOM, SAND,
        SOYBEAN_CROP, STRAWBERRY_CROP, SUGAR_CANE_CROP, TOMATO_CROP, WATERMELON_CROP,
        WHITE_MUSHROOM_CROP, WILD_BEAN, WILD_CABBAGE, WILD_CARROT, WILD_COTTON, WILD_CUCUMBER,
        WILD_ONION, WILD_PEANUT, WILD_POTATO, WILD_RICE, WILD_SOYBEAN, WILD_STRAWBERRY,
        WILD_SUGAR_CANE, WILD_TOMATO, WILD_WATERMELON, WILD_WHEAT, WILD_WHITE_MUSHROOM, YOUNG_BEAN,
        YOUNG_CABBAGE, YOUNG_CARROT, YOUNG_COTTON, YOUNG_CROP, YOUNG_CUCUMBER, YOUNG_ONION,
        YOUNG_PEANUT, YOUNG_POTATO, YOUNG_RICE, YOUNG_SOYBEAN, YOUNG_STRAWBERRY, YOUNG_SUGAR_CANE,
        YOUNG_TOMATO, YOUNG_WATERMELON, YOUNG_WHITE_MUSHROOM, is_farmland, plantable_soil,
    },
};

// Smallest common scale for the six moisture bands, winter, depleted soil
// and the thousandths of an age unit already stored in crop snapshots.
pub(crate) const GROWTH_SCALE: u32 = 378_000;
pub(crate) const TICKS_PER_CROP_SECOND: u64 = 20;

/// Two integers keep each completed second at equal weight, including drought.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct MoistureSamples {
    sum: u64,
    count: u64,
}

impl MoistureSamples {
    pub(crate) fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub(crate) fn valid(self, planted_at: u64, tick: u64) -> bool {
        self.count <= tick.saturating_sub(planted_at) / TICKS_PER_CROP_SECOND
            && self.sum <= self.count * 7
    }

    pub(crate) fn add(&mut self, moisture: u8) {
        self.sum += u64::from(moisture);
        self.count += 1;
    }

    pub(crate) fn rounded(self, current: u8) -> u8 {
        if self.is_empty() {
            current
        } else {
            self.sum.div_ceil(self.count) as u8
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum CropKind {
    #[default]
    Wheat,
    Potato,
    Soybean,
    Cabbage,
    Rice,
    Bean,
    Carrot,
    Tomato,
    Cucumber,
    Onion,
    Strawberry,
    Watermelon,
    Peanut,
    WhiteMushroom,
    Cotton,
    SugarCane,
    SpringOnion,
    Ginger,
    Garlic,
    Chili,
    Cumin,
    SichuanPepper,
    StarAnise,
}

impl CropKind {
    pub const ALL: [Self; 23] = [
        Self::Wheat,
        Self::Potato,
        Self::Soybean,
        Self::Cabbage,
        Self::Rice,
        Self::Bean,
        Self::Carrot,
        Self::Tomato,
        Self::Cucumber,
        Self::Onion,
        Self::Strawberry,
        Self::Watermelon,
        Self::Peanut,
        Self::WhiteMushroom,
        Self::Cotton,
        Self::SugarCane,
        Self::SpringOnion,
        Self::Ginger,
        Self::Garlic,
        Self::Chili,
        Self::Cumin,
        Self::SichuanPepper,
        Self::StarAnise,
    ];

    pub const BASE_FIELD_CROPS: [Self; 16] = [
        Self::Wheat,
        Self::Potato,
        Self::Soybean,
        Self::Cabbage,
        Self::Rice,
        Self::Bean,
        Self::Carrot,
        Self::Tomato,
        Self::Cucumber,
        Self::Onion,
        Self::Strawberry,
        Self::Watermelon,
        Self::Peanut,
        Self::WhiteMushroom,
        Self::Cotton,
        Self::SugarCane,
    ];
    pub const CHEF_HERBS: [Self; 7] = [
        Self::SpringOnion,
        Self::Ginger,
        Self::Garlic,
        Self::Chili,
        Self::Cumin,
        Self::SichuanPepper,
        Self::StarAnise,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Wheat => "Wheat",
            Self::Potato => "Potato",
            Self::Soybean => "Soybean",
            Self::Cabbage => "Cabbage",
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
            Self::Cotton => "Cotton",
            Self::SugarCane => "Sugar cane",
            Self::SpringOnion => "Spring onion",
            Self::Ginger => "Ginger",
            Self::Garlic => "Garlic",
            Self::Chili => "Chili",
            Self::Cumin => "Cumin",
            Self::SichuanPepper => "Sichuan pepper",
            Self::StarAnise => "Star anise",
        }
    }

    pub(crate) const fn grow_ticks(self) -> u16 {
        match self {
            Self::Wheat => 480,
            _ => (WORLD_DAY_TICKS / 4) as u16,
        }
    }

    /// Real seconds at natural fertility in a season without cold penalties.
    pub const fn normal_growth_seconds(self, moisture: u8) -> Option<u16> {
        if moisture == 0 {
            return None;
        }
        Some(if self.requires_adjacent_water() {
            300
        } else {
            let wheat = match moisture {
                1 => 240,
                2 => 210,
                3 => 180,
                4..=5 => 150,
                _ => 120,
            };
            match self {
                Self::Wheat => wheat,
                Self::Rice => 5 * wheat / 2,
                _ => 2 * wheat,
            }
        })
    }

    pub(crate) fn growth_rate(self, moisture: u8, winter: bool, depleted: bool) -> u32 {
        let Some(seconds) = self.normal_growth_seconds(moisture) else {
            return 0;
        };
        let ticks =
            u32::from(seconds) * if depleted { 30 } else { 20 } * if winter { 2 } else { 1 };
        u32::from(self.grow_ticks()) * GROWTH_SCALE / ticks
    }

    /// Mature, ordinary lineage on non-degraded soil before fertilizer.
    pub const fn yield_range(self) -> [u16; 2] {
        match self {
            Self::Wheat | Self::Rice | Self::Carrot | Self::Peanut | Self::WhiteMushroom => [2, 3],
            Self::Potato | Self::Tomato => [3, 5],
            Self::Cabbage | Self::Watermelon => [1, 1],
            Self::Onion
            | Self::SpringOnion
            | Self::Ginger
            | Self::Garlic
            | Self::Cumin
            | Self::SichuanPepper
            | Self::StarAnise => [1, 2],
            Self::Chili => [2, 4],
            Self::Strawberry => [3, 6],
            Self::Bean | Self::Soybean | Self::Cucumber | Self::Cotton | Self::SugarCane => [2, 4],
        }
    }

    pub(crate) const fn harvest_residue(self) -> Option<(Item, u8)> {
        match self {
            Self::Wheat | Self::Rice => Some((Item::LongStraw, 100)),
            Self::Carrot | Self::Cabbage => Some((Item::T0Leaf, 25)),
            _ => None,
        }
    }

    pub const fn produce(self) -> Item {
        match self {
            Self::Wheat => Item::Wheat,
            Self::Potato => Item::Potato,
            Self::Soybean => Item::Soybean,
            Self::Cabbage => Item::Cabbage,
            Self::Rice => Item::Rice,
            Self::Bean => Item::Bean,
            Self::Carrot => Item::Carrot,
            Self::Tomato => Item::Tomato,
            Self::Cucumber => Item::Cucumber,
            Self::Onion => Item::Onion,
            Self::Strawberry => Item::Strawberry,
            Self::Watermelon => Item::Watermelon,
            Self::Peanut => Item::Peanut,
            Self::WhiteMushroom => Item::WhiteMushroom,
            Self::Cotton => Item::CottonBoll,
            Self::SugarCane => Item::SugarCane,
            Self::SpringOnion => Item::SpringOnion,
            Self::Ginger => Item::Ginger,
            Self::Garlic => Item::Garlic,
            Self::Chili => Item::Chili,
            Self::Cumin => Item::Cumin,
            Self::SichuanPepper => Item::SichuanPepper,
            Self::StarAnise => Item::StarAnise,
        }
    }

    pub const fn planting_item(self) -> Item {
        match self {
            Self::SugarCane => Item::SugarCane,
            _ => Item::Seeds,
        }
    }

    pub fn supports_soil(self, state: BlockState) -> bool {
        is_farmland(state) || (self == Self::SugarCane && (plantable_soil(state) || state == SAND))
    }

    pub const fn requires_adjacent_water(self) -> bool {
        matches!(self, Self::SugarCane)
    }

    pub const fn blocks(self) -> [BlockState; 4] {
        match self {
            Self::Wheat => [WILD_WHEAT, CROP, YOUNG_CROP, RIPE_CROP],
            Self::Potato => [WILD_POTATO, POTATO_CROP, YOUNG_POTATO, RIPE_POTATO],
            Self::Soybean => [WILD_SOYBEAN, SOYBEAN_CROP, YOUNG_SOYBEAN, RIPE_SOYBEAN],
            Self::Cabbage => [WILD_CABBAGE, CABBAGE_CROP, YOUNG_CABBAGE, RIPE_CABBAGE],
            Self::Rice => [WILD_RICE, RICE_CROP, YOUNG_RICE, RIPE_RICE],
            Self::Bean => [WILD_BEAN, BEAN_CROP, YOUNG_BEAN, RIPE_BEAN],
            Self::Carrot => [WILD_CARROT, CARROT_CROP, YOUNG_CARROT, RIPE_CARROT],
            Self::Tomato => [WILD_TOMATO, TOMATO_CROP, YOUNG_TOMATO, RIPE_TOMATO],
            Self::Cucumber => [WILD_CUCUMBER, CUCUMBER_CROP, YOUNG_CUCUMBER, RIPE_CUCUMBER],
            Self::Onion => [WILD_ONION, ONION_CROP, YOUNG_ONION, RIPE_ONION],
            Self::Strawberry => [
                WILD_STRAWBERRY,
                STRAWBERRY_CROP,
                YOUNG_STRAWBERRY,
                RIPE_STRAWBERRY,
            ],
            Self::Watermelon => [
                WILD_WATERMELON,
                WATERMELON_CROP,
                YOUNG_WATERMELON,
                RIPE_WATERMELON,
            ],
            Self::Peanut => [WILD_PEANUT, PEANUT_CROP, YOUNG_PEANUT, RIPE_PEANUT],
            Self::WhiteMushroom => [
                WILD_WHITE_MUSHROOM,
                WHITE_MUSHROOM_CROP,
                YOUNG_WHITE_MUSHROOM,
                RIPE_WHITE_MUSHROOM,
            ],
            Self::Cotton => [WILD_COTTON, COTTON_CROP, YOUNG_COTTON, RIPE_COTTON],
            Self::SugarCane => [
                WILD_SUGAR_CANE,
                SUGAR_CANE_CROP,
                YOUNG_SUGAR_CANE,
                RIPE_SUGAR_CANE,
            ],
            _ => {
                let start = crate::content::CHEF_HERB_FIRST
                    + (self as BlockState - Self::SpringOnion as BlockState) * 4;
                [start, start + 1, start + 2, start + 3]
            }
        }
    }

    pub const fn cultivated_block(self, stage: u8) -> BlockState {
        self.blocks()[match stage {
            0..=3 => 1,
            4..=6 => 2,
            _ => 3,
        }]
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SeedParents {
    pub primary: u64,
    pub secondary: u64,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct SeedLine {
    pub crop: CropKind,
    #[serde(default)]
    selection: u8,
    #[serde(default)]
    pub abundant: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parents: Option<SeedParents>,
}

impl SeedLine {
    pub const fn standard(crop: CropKind) -> Self {
        Self {
            crop,
            selection: 0,
            abundant: false,
            parents: None,
        }
    }

    pub(crate) fn max_yield(self, degraded: bool) -> u16 {
        self.crop.yield_range()[1] + u16::from(self.abundant && !degraded) + 1
    }

    pub(crate) const fn is_plain_wheat(self) -> bool {
        matches!(self.crop, CropKind::Wheat)
            && self.selection == 0
            && !self.abundant
            && self.parents.is_none()
    }

    pub fn identity(self) -> u64 {
        let original = (u64::from(self.crop as u8) << 8)
            | (u64::from(self.selection) << 1)
            | u64::from(self.abundant);
        self.parents.map_or(original, |parents| {
            self.cross_roll(parents) ^ original ^ (1 << 63)
        })
    }

    fn cross_roll(self, parents: SeedParents) -> u64 {
        let mut value = parents
            .primary
            .rotate_left(19)
            .wrapping_add(parents.secondary.rotate_left(47))
            .wrapping_add(u64::from(self.crop as u8));
        value ^= value >> 30;
        value = value.wrapping_mul(0xbf58476d1ce4e5b9);
        value ^ (value >> 27)
    }

    pub fn cross(self, secondary: Self) -> Option<Self> {
        if self.crop != secondary.crop || self == secondary {
            return None;
        }
        let parents = SeedParents {
            primary: self.identity(),
            secondary: secondary.identity(),
        };
        let selection = self.selection.max(secondary.selection);
        let abundant = selection == 3
            && (self.abundant
                || (secondary.abundant && self.cross_roll(parents).is_multiple_of(3)));
        Some(Self {
            crop: self.crop,
            selection,
            abundant,
            parents: Some(parents),
        })
    }

    pub fn label(self) -> String {
        self.product_label(&format!("{} seeds", self.crop.label()))
    }

    pub(crate) fn product_label(self, name: &str) -> String {
        if self.abundant {
            format!("{name} · abundant")
        } else if self.selection > 0 {
            format!("{name} · selection {}", self.selection)
        } else {
            name.to_owned()
        }
    }

    pub(crate) fn selected(mut self, roll: u64) -> Self {
        self.selection = (self.selection + 1).min(3);
        self.abundant |= self.selection == 3 && roll.is_multiple_of(4);
        self
    }

    pub(crate) fn valid(self) -> bool {
        self.selection <= 3 && (!self.abundant || self.selection == 3)
    }
}

/// Frozen at maturity so changing moisture, reloading and switching harvest
/// tools all observe the same crop. Seeds and residue are per plant.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Harvest {
    pub units: u16,
    pub degraded: bool,
    pub residue: bool,
}

impl Harvest {
    pub(crate) fn valid(self, line: SeedLine) -> bool {
        (1..=line.max_yield(self.degraded)).contains(&self.units)
            && match line.crop.harvest_residue() {
                Some((_, 100)) => self.residue,
                None => !self.residue,
                _ => true,
            }
    }

    pub(crate) fn for_plant(
        line: SeedLine,
        fertility: u8,
        moisture: u8,
        dose: u16,
        roll: u64,
    ) -> Self {
        let [low, high] = line.crop.yield_range();
        let width = high - low + 1;
        let first = (roll as u16) % width;
        let second = ((roll >> 16) as u16) % width;
        let extra = match moisture {
            0..=2 => first.min(second),
            3..=5 => first,
            _ => first.max(second),
        };
        let degraded = fertility == 0;
        let base = if degraded {
            (low + extra).saturating_sub(1).max(1)
        } else if fertility == crate::soil::RICH && moisture >= 6 {
            high + u16::from(line.abundant)
        } else {
            low + extra + u16::from(line.abundant)
        };
        let fertilized =
            u32::from((roll >> 32) as u16) * 800 < u32::from(fertilizer_chance(dose)) * 65536;
        let residue = line
            .crop
            .harvest_residue()
            .is_some_and(|(_, chance)| (roll >> 48) * 100 < u64::from(chance) * 65536);
        Self {
            units: base + u16::from(fertilized),
            degraded,
            residue,
        }
    }
}

// Odds out of 800. A hundredth of one unit gives 4, 2 or 1 points
// in successive bands, with no rounding loss for partial deliveries.
fn fertilizer_chance(dose: u16) -> u16 {
    match dose {
        0..=100 => dose * 4,
        101..=200 => 400 + (dose - 100) * 2,
        _ => 600 + (dose - 200).min(200),
    }
}

pub fn crop_stage_for_block(state: BlockState) -> Option<(CropKind, u8)> {
    if let Some(index) = state.checked_sub(crate::content::CHEF_HERB_FIRST) {
        let herb = *CropKind::CHEF_HERBS.get((index / 4) as usize)?;
        return Some((herb, [7, 0, 4, 7][(index % 4) as usize]));
    }

    let crop = match state {
        WILD_WHEAT | CROP | YOUNG_CROP | RIPE_CROP => CropKind::Wheat,
        WILD_POTATO | POTATO_CROP..=RIPE_POTATO => CropKind::Potato,
        WILD_SOYBEAN | SOYBEAN_CROP..=RIPE_SOYBEAN => CropKind::Soybean,
        WILD_CABBAGE | CABBAGE_CROP..=RIPE_CABBAGE => CropKind::Cabbage,
        WILD_RICE | RICE_CROP..=RIPE_RICE => CropKind::Rice,
        WILD_BEAN | BEAN_CROP..=RIPE_BEAN => CropKind::Bean,
        WILD_CARROT | CARROT_CROP..=RIPE_CARROT => CropKind::Carrot,
        WILD_TOMATO | TOMATO_CROP..=RIPE_TOMATO => CropKind::Tomato,
        WILD_CUCUMBER | CUCUMBER_CROP..=RIPE_CUCUMBER => CropKind::Cucumber,
        WILD_ONION | ONION_CROP..=RIPE_ONION => CropKind::Onion,
        WILD_STRAWBERRY | STRAWBERRY_CROP..=RIPE_STRAWBERRY => CropKind::Strawberry,
        WILD_WATERMELON | WATERMELON_CROP..=RIPE_WATERMELON => CropKind::Watermelon,
        WILD_PEANUT | PEANUT_CROP..=RIPE_PEANUT => CropKind::Peanut,
        WILD_WHITE_MUSHROOM | WHITE_MUSHROOM_CROP..=RIPE_WHITE_MUSHROOM => CropKind::WhiteMushroom,
        WILD_COTTON | COTTON_CROP..=RIPE_COTTON => CropKind::Cotton,
        WILD_SUGAR_CANE | SUGAR_CANE_CROP..=RIPE_SUGAR_CANE => CropKind::SugarCane,
        _ => return None,
    };
    let stage = match state {
        CROP | POTATO_CROP | SOYBEAN_CROP | CABBAGE_CROP | RICE_CROP | BEAN_CROP | CARROT_CROP
        | TOMATO_CROP | CUCUMBER_CROP | ONION_CROP | STRAWBERRY_CROP | WATERMELON_CROP
        | PEANUT_CROP | WHITE_MUSHROOM_CROP | COTTON_CROP | SUGAR_CANE_CROP => 0,
        YOUNG_CROP | YOUNG_POTATO | YOUNG_SOYBEAN | YOUNG_CABBAGE | YOUNG_RICE | YOUNG_BEAN
        | YOUNG_CARROT | YOUNG_TOMATO | YOUNG_CUCUMBER | YOUNG_ONION | YOUNG_STRAWBERRY
        | YOUNG_WATERMELON | YOUNG_PEANUT | YOUNG_WHITE_MUSHROOM | YOUNG_COTTON
        | YOUNG_SUGAR_CANE => 4,
        _ => 7,
    };
    Some((crop, stage))
}

pub fn is_wild_crop(state: BlockState) -> bool {
    if let Some(i) = state.checked_sub(crate::content::CHEF_HERB_FIRST) {
        return (i / 4) < CropKind::CHEF_HERBS.len() as BlockState && i % 4 == 0;
    }
    matches!(
        state,
        WILD_WHEAT..=WILD_CABBAGE | WILD_RICE..=WILD_WHITE_MUSHROOM | WILD_COTTON | WILD_SUGAR_CANE
    )
}

pub fn is_ripe_crop(state: BlockState) -> bool {
    if let Some(i) = state.checked_sub(crate::content::CHEF_HERB_FIRST) {
        return (i / 4) < CropKind::CHEF_HERBS.len() as BlockState && i % 4 == 3;
    }
    matches!(
        state,
        RIPE_CROP
            | RIPE_POTATO
            | RIPE_SOYBEAN
            | RIPE_CABBAGE
            | RIPE_RICE
            | RIPE_BEAN
            | RIPE_CARROT
            | RIPE_TOMATO
            | RIPE_CUCUMBER
            | RIPE_ONION
            | RIPE_STRAWBERRY
            | RIPE_WATERMELON
            | RIPE_PEANUT
            | RIPE_WHITE_MUSHROOM
            | RIPE_COTTON
            | RIPE_SUGAR_CANE
    )
}

pub fn is_cultivated_crop(state: BlockState) -> bool {
    if let Some(i) = state.checked_sub(crate::content::CHEF_HERB_FIRST) {
        return (i / 4) < CropKind::CHEF_HERBS.len() as BlockState && i % 4 != 0;
    }
    matches!(
        state,
        CROP | YOUNG_CROP | RIPE_CROP | POTATO_CROP..=RIPE_CABBAGE | RICE_CROP..=RIPE_WHITE_MUSHROOM
            | COTTON_CROP..=RIPE_COTTON | SUGAR_CANE_CROP..=RIPE_SUGAR_CANE
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::Stack;

    #[test]
    fn crops_use_their_own_bands_and_fertilizer_never_duplicates_residues() {
        for crop in CropKind::ALL {
            let line = SeedLine::standard(crop);
            let [low, high] = crop.yield_range();
            let mut limits = [u16::MAX, 0];
            let mut wet_total = 0;
            let mut dry_total = 0;
            let mut residues = 0;
            for index in 0..10000 {
                let roll = crate::terrain::hash(1122, index, 8);
                let dry = Harvest::for_plant(line, crate::soil::NATURAL, 1, 0, roll);
                let wet = Harvest::for_plant(line, crate::soil::NATURAL, 7, 0, roll);
                let full = Harvest::for_plant(line, crate::soil::NATURAL, 7, 400, roll);
                assert_eq!(full.units, wet.units + 1);
                assert_eq!(full.residue, dry.residue);
                assert!(wet.units >= dry.units && full.valid(line));
                limits = [limits[0].min(dry.units), limits[1].max(wet.units)];
                dry_total += u32::from(dry.units);
                wet_total += u32::from(wet.units);
                residues += usize::from(full.residue);
            }
            assert_eq!(limits, [low, high]);
            if high > low {
                assert!(wet_total > dry_total);
            }
            match crop {
                CropKind::Wheat | CropKind::Rice => assert_eq!(residues, 10000),
                CropKind::Carrot | CropKind::Cabbage => assert!((2200..=2800).contains(&residues)),
                _ => assert_eq!(residues, 0),
            }
        }
        for (dose, expected) in [
            (0, 0),
            (50, 200),
            (100, 400),
            (150, 500),
            (200, 600),
            (300, 700),
            (400, 800),
        ] {
            assert_eq!(fertilizer_chance(dose), expected);
        }
    }

    #[test]
    fn every_climate_and_soil_combination_reaches_the_exact_maturity_tick() {
        for crop in CropKind::ALL {
            assert_eq!(crop.growth_rate(0, false, false), 0);
            assert_eq!(crop.growth_rate(0, true, true), 0);
            for (moisture, wheat) in [240, 210, 180, 150, 150, 120, 120].into_iter().enumerate() {
                let seconds = match crop {
                    CropKind::Wheat => wheat,
                    CropKind::SugarCane => 300,
                    CropKind::Rice => 5 * wheat / 2,
                    _ => 2 * wheat,
                };
                for (winter, depleted, ticks_per_second) in [
                    (false, false, 20),
                    (true, false, 40),
                    (false, true, 30),
                    (true, true, 60),
                ] {
                    let rate = crop.growth_rate(moisture as u8 + 1, winter, depleted);
                    assert_eq!(
                        rate * seconds * ticks_per_second,
                        u32::from(crop.grow_ticks()) * GROWTH_SCALE
                    );
                }
            }
        }
    }

    #[test]
    fn moisture_rounds_once_and_only_the_high_band_guarantees_the_rich_yield() {
        let mut water = MoistureSamples::default();
        assert_eq!(water.rounded(4), 4);
        for _ in 0..100 {
            water.add(5);
        }
        let line = SeedLine::standard(CropKind::Wheat);
        let rich = crate::soil::RICH;
        assert_eq!(water.rounded(7), 5);
        assert_eq!(
            Harvest::for_plant(line, rich, water.rounded(7), 0, 0).units,
            2
        );
        water.add(6);
        assert_eq!(water.rounded(5), 6);
        assert_eq!(
            Harvest::for_plant(line, rich, water.rounded(5), 0, 0).units,
            3
        );
        assert_eq!(
            Harvest::for_plant(line, crate::soil::NATURAL, 7, 0, 0).units,
            2
        );
        for _ in 0..600 {
            water.add(0);
        }
        assert_eq!(water.rounded(7), 1);
    }

    #[test]
    fn rich_soil_guarantees_the_upper_band_before_the_fertilizer_bonus() {
        for crop in CropKind::ALL {
            let line = SeedLine::standard(crop);
            let maximum = crop.yield_range()[1];
            assert_eq!(
                Harvest::for_plant(line, crate::soil::RICH, 6, 0, 0).units,
                maximum
            );
            assert_eq!(
                Harvest::for_plant(line, crate::soil::RICH, 7, 400, 0).units,
                maximum + 1
            );
        }
    }

    #[test]
    fn selecting_a_line_takes_three_generations_and_preserves_crop_identity() {
        let line = SeedLine::standard(CropKind::Soybean);
        let first = line.selected(0);
        let second = first.selected(0);
        assert!(!first.abundant && !second.abundant);
        assert!(!second.selected(1).abundant);
        assert!(second.selected(0).abundant);
        assert_eq!(second.selected(0).crop, CropKind::Soybean);
        assert!(!Stack::seeds(first, 1).can_merge(Stack::seeds(line, 2)));
        assert!(Stack::seeds(line, 1).can_merge(Stack::seeds(line, 2)));
        assert_eq!(
            Stack::new(Item::Seeds, 1).seed_line(),
            Some(SeedLine::default())
        );
    }
}
