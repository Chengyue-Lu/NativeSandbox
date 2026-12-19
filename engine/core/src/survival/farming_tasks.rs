use super::{StoneAgeProgress, Survival};
use crate::{
    content::Item,
    research::{Observation, Project},
};
use serde::{Deserialize, Serialize};

pub const GRAIN_RESERVE: u32 = 64;

// Legacy event names remain readable in existing saves.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum FarmingTask {
    Bench,
    Research,
    DamMaterials,
    Paddy,
    BackpackEquipped,
    CompostCollected,
    ResearchDesk,
    Paper,
    FlowNote,
    RipeNote,
    SieveNote,
    PeelNote,
    WaterwheelStudy,
    Parts,
    Wheel,
    Axle,
    Mill,
    Power,
    FineFlour,
    WetMill,
    Saw,
    BarkPaper,
    WorkPowered,
    Cart,
    Haul,
    Road,
    Store,
    JarShelf,
    Stock,
    Reserve,
    Sickle,
    Scythe,
    Bundle,
    Thresh,
    AutoThresh,
    Wind,
    Sort,
    Shelter,
    DryRack,
    DryFood,
    GateCore,
    CutStone,
    Dam,
    Tank,
    Chisel,
    Ground,
    Lift,
    Supply,
    Spray,
    Irrigated,
    Branch,
    Zones,
    Tailwater,
    Trough,
    Root,
    Manure,
    Compost,
    WaterMix,
    Fertilizer,
    Dose,
    Soil,
    Cellar,
    Preserve,
    Spindle,
    Cotton,
    Weaver,
    Loom,
    WoolCoat,
    GrainBag,
    Bag,
    Filter,
    Press,
    Cane,
    Sugar,
    Oil,
    StoneStove,
    Cheese,
    AnimalOil,
    Lamp,
    Kitchen,
    DailyMeal,
    MealBox,
    Waterbag,
    Tanning,
    BakeOven,
    Oven,
    Pastry,
    GrainPowder,
    BeanPowder,
    VegPowder,
    Paste,
    Ration,
    SmallKiln,
    Pit,
    CoalOut,
    Kiln,
    Mold,
    Mix,
    Fill,
    Dryer,
    Dry,
    Brick,
    OtherBrick,
    Jar,
    Windbox,
    Bellows,
    Lime,
    Warm,
    Coal,
    StoneChest,
    GlassCasting,
}

impl FarmingTask {
    pub const GRADUATION: [Self; 5] = [
        Self::Reserve,
        Self::Irrigated,
        Self::Power,
        Self::Brick,
        Self::CoalOut,
    ];
}

impl StoneAgeProgress {
    pub fn farming_task_achieved(&self, task: FarmingTask) -> bool {
        use FarmingTask::*;
        if self.passed_farming_tasks.contains(&task) {
            return true;
        }
        let p = self;
        match task {
            GateCore => {
                return p.farming_events.contains(&DamMaterials) || p.first_operating_dam.is_some();
            }
            Bag => return p.farming_events.contains(&BackpackEquipped),
            Compost => return p.farming_events.contains(&CompostCollected),
            _ => {}
        }
        p.farming_events.contains(&task)
            || match task {
                Bench => p.first_advanced_workbench.is_some(),
                ResearchDesk => p.first_research_desk || p.first_farm_study,
                Parts => p.first_wheel_hub.is_some(),
                Wheel => p.first_turning_wheel.is_some(),
                Axle => p.first_driven_load.is_some(),
                Power => p.first_milled_flour.is_some(),
                Mill => p.first_milled_flour.is_some(),
                FineFlour => p.first_sifted_flour.is_some(),
                WetMill => p.first_wet_mill.is_some(),
                Saw => p.first_timber_product.is_some(),
                WorkPowered => p.first_assisted_work.is_some(),
                Cart => p.first_cart_placed.is_some(),
                Haul => p.first_cart_hauled.is_some(),
                Road => p.first_paved_road.is_some(),
                Store => p.first_grain_storage.is_some(),
                JarShelf => p.first_grain_jar_storage.is_some(),
                Stock => p.first_grain_storage.is_some(),
                Scythe => p.first_scythe_harvest.is_some(),
                Bundle => p.first_wheat_sheaf.is_some(),
                Shelter => p.first_workshop_shelter.is_some(),
                DryFood => p.first_dried_food.is_some(),
                Dam => p.first_operating_dam.is_some(),
                Tank => p.first_water_tank.is_some(),
                Ground => p.first_gravity_fill.is_some(),
                Lift => p.first_lifted_fill.is_some(),
                Supply => {
                    p.first_operating_dam.is_some()
                        || p.first_gravity_fill.is_some()
                        || p.first_lifted_fill.is_some()
                }
                Spray => p.first_sprinkler_delivery.is_some(),
                Zones => p.first_irrigation_zones.is_some(),
                Tailwater => p.first_used_tailwater.is_some(),
                Trough => p.first_plumbed_trough.is_some(),
                Manure => p.first_manure.is_some(),
                Fertilizer => p.first_fertilizer_vat.is_some(),
                Dose => p.first_fertilized_soil.is_some(),
                Cellar => p.first_cellar_food.is_some(),
                Preserve => p.first_cellar_food.is_some(),
                Cotton => p.first_cotton_thread.is_some(),
                Loom => p.first_woven_cloth.is_some(),
                WoolCoat => p.wore_wool_coat,
                GrainBag => p.first_grain_transfer,
                Filter => p.first_installed_filter.is_some(),
                Cane => p.first_raw_sugar.is_some(),
                Sugar => p.first_raw_sugar.is_some(),
                Oil => p.first_peanut_oil.is_some(),
                StoneStove => p.first_stove_job.is_some(),
                Cheese => p.first_fresh_cheese.is_some(),
                AnimalOil => p.first_rendered_animal_oil.is_some(),
                Lamp => p.first_lit_oil_lamp.is_some(),
                Kitchen => p.first_kitchen_table.is_some(),
                DailyMeal => p.first_chef_connection.is_some(),
                MealBox => p.first_packed_meal,
                Waterbag => p.drank_from_waterskin && !p.drank_from_durable_waterskin,
                Tanning => p.drank_from_durable_waterskin,
                Oven => p.first_baked_bread.is_some(),
                Pastry => p.first_baked_pastry.is_some(),
                Ration => p.first_biscuit_press.is_some(),
                SmallKiln => p.first_fired_kiln.is_some(),
                Pit => p.first_brick_charcoal_pit.is_some(),
                CoalOut => p.first_large_charcoal.is_some(),
                Kiln => p.first_large_kiln.is_some(),
                Mold => p.first_demolded_bricks.is_some(),
                Mix => p.first_mixed_brick_mud.is_some(),
                Fill => p.first_filled_brick_mold.is_some(),
                Thresh => p.first_wheat_threshed.is_some(),
                Dry => p.first_demolded_bricks.is_some(),
                Brick => p.first_large_kiln_bricks.is_some() || p.first_fired_grain_jar.is_some(),
                OtherBrick => p.first_paving_bricks.is_some(),
                Jar => p.first_grain_jar_storage.is_some(),
                Bellows => p.first_assisted_kiln_batch.is_some(),
                Lime => p.first_mortared_wall.is_some(),
                Warm => p.first_warmed_crop.is_some(),
                Coal => p.first_coal_waymarker.is_some(),
                _ => false,
            }
    }

    pub(super) fn record_farming(&mut self, task: FarmingTask) {
        self.farming_events.insert(task);
    }

    pub(super) fn record_farming_product(&mut self, item: Item) {
        use FarmingTask::*;
        self.record_farming(match item {
            Item::PaperAndPen => Paper,
            Item::StoneScythe => Sickle,
            Item::RoughMasonry => CutStone,

            Item::WoodenWaterMerger | Item::WoodenWaterJunction | Item::WideWoodenWaterPipe => {
                Branch
            }
            Item::HandSpindle => Spindle,
            Item::FilterCloth => Filter,
            Item::GrainPotatoFlour => GrainPowder,
            Item::CookedBeanFlour => BeanPowder,
            Item::VegetableMushroomFlour => VegPowder,
            _ => return,
        });
    }

    pub(super) fn record_farming_placement(&mut self, item: Item) {
        use FarmingTask::*;
        self.record_farming(match item {
            Item::StoneBoundChest => StoneChest,
            Item::DryingRack => DryRack,
            Item::WoodenPress => Press,
            Item::WoodenLoom => Weaver,
            Item::BrickOven => BakeOven,
            _ => return,
        });
    }
}

impl Survival {
    pub fn farming_task_achieved(&self, task: FarmingTask) -> bool {
        use FarmingTask::*;
        self.stone_age_progress.farming_task_achieved(task)
            || match task {
                FlowNote => self
                    .farm_research
                    .has_observation(Observation::FlowingWater),
                RipeNote => self.farm_research.has_observation(Observation::RipeWheat),
                SieveNote => self.farm_research.has_observation(Observation::BuiltScreen),
                PeelNote => self.farm_research.has_observation(Observation::PeeledWood),
                WaterwheelStudy => self.farm_research.complete(Project::Waterwheel),
                // The kitchen records collection separately from camp and brick oven pickups.
                Cheese => self.chef.progress.has_made(Item::FreshCheese),
                Oven => self.chef.progress.has_made(Item::Bread),
                Pastry => self.chef.progress.has_made(Item::StrawberryPastry),
                _ => false,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kitchen_pickups_also_count_for_the_matching_farm_cards() {
        use FarmingTask::*;
        for (task, item) in [
            (Cheese, Item::FreshCheese),
            (Oven, Item::Bread),
            (Pastry, Item::StrawberryPastry),
        ] {
            let mut mode = Survival::new(0);
            mode.begin_stone_age();
            assert!(!mode.farming_task_achieved(task));
            mode.chef.progress.record_product_line(item);
            assert!(mode.farming_task_achieved(task));
            assert!(!mode.farming_task_achieved(BakeOven));
        }
    }
}
