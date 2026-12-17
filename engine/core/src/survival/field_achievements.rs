use super::Survival;
use crate::{CropKind, content::Item, farmstead::mixing::LIQUID_UNIT};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum FieldAchievement {
    Irrigated,
    Grain,
    Fertilizer,
    Fertile,
    Optimal,
    Diversity,
    PackedRation,
}

impl FieldAchievement {
    // PackedRation keeps its historical bit, but the production route is retired.
    pub const ACTIVE: [Self; 6] = [
        Self::Irrigated,
        Self::Grain,
        Self::Fertilizer,
        Self::Fertile,
        Self::Optimal,
        Self::Diversity,
    ];

    pub const fn goal(self) -> u32 {
        match self {
            Self::Irrigated => 72,
            Self::Grain => 1024,
            Self::Fertilizer => 180,
            Self::Fertile => 36,
            Self::Optimal => 18,
            Self::Diversity => 16,
            Self::PackedRation => 1,
        }
    }

    pub(super) const fn bit(self) -> u8 {
        1 << self as u8
    }
}

const GRAIN: [Item; 5] = [
    Item::Wheat,
    Item::Rice,
    Item::Soybean,
    Item::Bean,
    Item::Peanut,
];
const STOCK_PER_CROP: u16 = 16;

impl Survival {
    pub fn field_progress(
        &self,
    ) -> [(FieldAchievement, u32, bool); FieldAchievement::ACTIVE.len()] {
        let progress = &self.stone_age_progress;
        let (grain, diversity) = self.field_storage_counts();
        FieldAchievement::ACTIVE.map(|kind| {
            let current = match kind {
                FieldAchievement::Irrigated => self.field_watered,
                FieldAchievement::Grain => grain,
                FieldAchievement::Fertilizer => self.free_mother_units(),
                FieldAchievement::Fertile => self.rules.farmland.rich_count(),
                FieldAchievement::Optimal => self.field_optimal,
                FieldAchievement::Diversity => diversity,
                FieldAchievement::PackedRation => u32::from(progress.first_biscuit_press.is_some()),
            };
            (kind, current, progress.field_achieved(kind))
        })
    }

    fn field_storage_counts(&self) -> (u32, u32) {
        let mut grain = 0_u32;
        let mut most_kinds = 0;
        let produce = CropKind::BASE_FIELD_CROPS.map(CropKind::produce);
        for bin in self
            .bins
            .iter()
            .filter(|bin| bin.is_grain_cabinet() || bin.is_large_grain_jar())
        {
            let mut stock = [0_u16; CropKind::BASE_FIELD_CROPS.len()];
            for &stack in bin.slots().iter().flatten() {
                if GRAIN.contains(&stack.item) {
                    grain = grain.saturating_add(u32::from(stack.count));
                }
                if bin.is_grain_cabinet()
                    && let Some(crop) = produce.iter().position(|&item| item == stack.item)
                    && self.inventory.food.fresh_enough(stack)
                {
                    stock[crop] += stack.count;
                }
            }
            most_kinds = most_kinds.max(
                stock
                    .into_iter()
                    .filter(|&count| count >= STOCK_PER_CROP)
                    .count(),
            );
        }
        (grain, most_kinds as u32)
    }

    fn free_mother_units(&self) -> u32 {
        self.mixing
            .vats()
            .map(|vat| u32::from(vat.available()))
            .fold(0, u32::saturating_add)
            / u32::from(LIQUID_UNIT)
    }

    pub(super) fn record_field_storage(&mut self) {
        let (grain, diversity) = self.field_storage_counts();
        let progress = &mut self.stone_age_progress;
        if grain >= crate::GRAIN_RESERVE {
            progress.record_farming(crate::FarmingTask::Reserve);
        }
        progress.record_field(FieldAchievement::Grain, grain);
        progress.record_field(FieldAchievement::Diversity, diversity);
    }

    pub(super) fn record_field_stocks(&mut self) {
        let mother = self.free_mother_units();
        let fertile = self.rules.farmland.rich_count();
        let progress = &mut self.stone_age_progress;
        progress.record_field(FieldAchievement::Fertilizer, mother);
        progress.record_field(FieldAchievement::Fertile, fertile);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{
        AIR, BinFacing, BlockPosition, Game, Motion, OutputBin, SECTION_BLOCKS, SeedLine,
        content::{CROP, DIRT, RIPE_CROP, Stack, farmland_state},
        soil::RICH,
        survival::Crop,
    };

    #[test]
    fn stored_harvest_counts_use_real_grain_units_and_a_single_complete_cabinet() {
        let mut mode = Survival::new(1122);
        let place = |x| BlockPosition([x, 1, 3]);
        let mut cabinet = OutputBin::grain_cabinet(place(4), BinFacing::North);
        let mut second = OutputBin::grain_cabinet(place(5), BinFacing::North);
        let mut jar = OutputBin::large_grain_jar(place(6));
        let mut box_ = OutputBin::wooden_box(place(7), BinFacing::North);
        let plants = CropKind::BASE_FIELD_CROPS.map(|crop| Some(Stack::new(crop.produce(), 16)));
        cabinet.slots_mut()[..15].copy_from_slice(&plants[..15]);
        second.slots_mut()[0] = plants[15];
        jar.slots_mut()[..14].fill(Some(Stack::new(Item::Rice, 64)));
        jar.slots_mut()[14] = Some(Stack::new(Item::Rice, 48));
        box_.slots_mut()[0] = Some(Stack::new(Item::Wheat, 64));
        mode.bins = vec![cabinet, second, jar, box_];
        assert_eq!(mode.field_storage_counts(), (1024, 15));
        mode.record_field_storage();
        assert!(
            mode.stone_age_progress
                .field_achieved(FieldAchievement::Grain)
        );
        assert!(
            !mode
                .stone_age_progress
                .field_achieved(FieldAchievement::Diversity)
        );

        mode.bins[0].slots_mut()[15] = plants[15]; // All crops in one cabinet.
        mode.record_field_storage();
        assert!(
            mode.stone_age_progress
                .field_achieved(FieldAchievement::Diversity)
        );
        mode.bins.clear();
        assert_eq!(mode.field_storage_counts(), (0, 0));
        assert!(
            mode.stone_age_progress
                .field_achieved(FieldAchievement::Grain)
        );
        assert!(
            mode.stone_age_progress
                .field_achieved(FieldAchievement::Diversity)
        );
    }

    #[test]
    fn active_full_dose_crops_count_together_only_after_the_first_wet_sample() {
        let mut snapshot = Game::stone_age_world(1122).snapshot();
        snapshot.stream = None;
        snapshot.player.feet = [14.5, 1.0, 14.5];
        let mut terrain = vec![AIR; SECTION_BLOCKS];
        let mut edit = |at: BlockPosition, state| terrain[at.split().1.offset()] = state;
        edit(BlockPosition([14, 0, 14]), DIRT);
        let mut soils = BTreeSet::new();
        let mut reservations = Vec::new();
        let mode = snapshot.survival.as_mut().unwrap();
        *mode = Survival::new(1122);
        mode.begin_stone_age();
        for x in 1..=6 {
            for z in 1..=6 {
                let soil = BlockPosition([x, 0, z]);
                edit(soil, farmland_state(7, false));
                soils.insert(soil);
                mode.rules.farmland.fertility.set(soil, RICH);
                if x <= 3 {
                    let plant = BlockPosition([x, 1, z]);
                    let crop = Crop::new(plant, SeedLine::standard(CropKind::Wheat), snapshot.tick);
                    edit(plant, CROP);
                    mode.crops.push(crop);
                    reservations.push(soil);
                }
            }
        }
        mode.rules.farmland.restore(&soils).unwrap();
        let vat = BlockPosition([10, 0, 10]);
        use crate::farmstead::mixing::{Mixing, vat_edits};
        mode.mixing = Mixing::with_field_reservations(vat, 252 * LIQUID_UNIT, reservations);
        for change in vat_edits(vat).unwrap() {
            edit(change.position, change.state);
        }
        snapshot.sections.clear();
        snapshot
            .sections
            .insert(BlockPosition([1, 0, 1]).split().0, terrain);
        let mut game = Game::restore(snapshot).unwrap();
        let read = |game: &Game, kind: FieldAchievement| {
            game.survival().unwrap().field_progress()[kind as usize]
        };
        for _ in 0..19 {
            game.step(Motion::default(), &[]);
        }
        assert_eq!(
            read(&game, FieldAchievement::Optimal),
            (FieldAchievement::Optimal, 0, false)
        );
        game.step(Motion::default(), &[]);
        assert_eq!(
            read(&game, FieldAchievement::Fertilizer),
            (FieldAchievement::Fertilizer, 180, true),
        );
        assert_eq!(
            read(&game, FieldAchievement::Fertile),
            (FieldAchievement::Fertile, 36, true)
        );
        assert_eq!(
            read(&game, FieldAchievement::Optimal),
            (FieldAchievement::Optimal, 18, true)
        );

        // At maturity the field stops counting toward the live target, while
        // the achievement persists in the ordinary saved progress.
        for _ in 0..3600 {
            game.step(Motion::default(), &[]);
        }
        assert_eq!(
            read(&game, FieldAchievement::Optimal),
            (FieldAchievement::Optimal, 0, true)
        );
        assert_eq!(
            game.world().block(BlockPosition([1, 1, 1])),
            Some(RIPE_CROP)
        );
        let saved = Game::restore(game.snapshot()).unwrap();
        assert_eq!(
            read(&saved, FieldAchievement::Optimal),
            (FieldAchievement::Optimal, 0, true)
        );
    }
}
