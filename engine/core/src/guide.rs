use crate::{
    content::{Item, ItemCategory, Stack, WoodSpecies},
    workbench,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ingredient {
    One(Item),
    Counted(Item, u16),
    SelectedSeeds(crate::CropKind, u16),
    Any(&'static [Item]),
    TreeCutting(WoodSpecies),
    RefractoryMud(u16),
}

impl Ingredient {
    pub fn items(&self) -> &[Item] {
        match self {
            Self::One(item) | Self::Counted(item, _) => std::slice::from_ref(item),
            Self::SelectedSeeds(_, _) => &[Item::Seeds],
            Self::Any(items) => items,
            Self::TreeCutting(_) => &[Item::TreeCutting],
            Self::RefractoryMud(_) => &[Item::BrickMud],
        }
    }

    pub fn count(self) -> u16 {
        match self {
            Self::Counted(_, count)
            | Self::SelectedSeeds(_, count)
            | Self::RefractoryMud(count) => count,
            _ => 1,
        }
    }

    pub fn sample(self) -> Stack {
        match self {
            Self::SelectedSeeds(crop, count) => {
                Stack::seeds(crate::SeedLine::standard(crop), count)
            }
            Self::TreeCutting(species) => Stack::tree_cutting(species, 1),
            Self::RefractoryMud(n) => Stack::brick_mud(crate::brickwork::BrickKind::Refractory, n),
            _ => Stack::new(self.items()[0], self.count()),
        }
    }

    pub fn matches(&self, item: Item) -> bool {
        self.items().contains(&item)
    }

    pub(crate) fn accepts_kind(self, stack: Stack) -> bool {
        match self {
            Self::SelectedSeeds(crop, _) => stack.seed_line().is_some_and(|line| line.crop == crop),
            Self::RefractoryMud(_) => {
                stack.item == Item::BrickMud
                    && stack.brick_kind() == Some(crate::brickwork::BrickKind::Refractory)
            }
            Self::TreeCutting(species) => {
                stack.item == Item::TreeCutting && stack.wood_species() == Some(species)
            }
            _ => self.matches(stack.item),
        }
    }

    pub(crate) fn accepts(self, stack: Stack) -> bool {
        stack.count >= self.count() && self.accepts_kind(stack)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Input,
    Fuel,
    Tinder,
    Tool,
    Station,
    Product,
    Returned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantity {
    Fixed,
    Range { maximum: u16 },
    Chance { percent: u8 },
    PerSheaf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub role: Role,
    pub items: Vec<Item>,
    /// Zero represents a requirement with no fixed amount per batch.
    pub count: u16,
    pub quantity: Quantity,
}

impl Part {
    pub(crate) fn one(role: Role, item: Item, count: u16) -> Self {
        Self {
            role,
            items: vec![item],
            count,
            quantity: Quantity::Fixed,
        }
    }

    pub(crate) fn tinder() -> Self {
        Self::options(Role::Tinder, crate::content::IGNITION_MATERIALS, 1)
    }

    pub(crate) fn crop_yield(crop: crate::CropKind) -> Self {
        let [minimum, maximum] = crop.yield_range();
        let mut part = Self::one(Role::Product, crop.produce(), minimum);
        if minimum != maximum {
            part.quantity = Quantity::Range { maximum };
        }
        part
    }

    pub(crate) fn harvest_residue(item: Item, percent: u8) -> Self {
        let mut part = Self::one(Role::Product, item, 1);
        if percent < 100 {
            part.quantity = Quantity::Chance { percent };
        }
        part
    }

    pub(crate) fn options(role: Role, items: &[Item], count: u16) -> Self {
        Self {
            role,
            items: items.to_vec(),
            count,
            quantity: Quantity::Fixed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Gathering,
    Drops,
    Crafting,
    Processing,
    Storage,
    Eating,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    AirDry { seconds: u16 },
    DryFire { seconds: u16 },
    HeatedDry { seconds: u16, assisted_seconds: u16 },
    Cover { within_seconds: u16 },
    Seal { within_seconds: u16 },
    Hold { seconds: u16, min_celsius: u16 },
    Cool { max_celsius: u16 },
    FertilizerMix { units: u16, rated_ticks: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub cells: [Option<Ingredient>; 9],
    pub edge: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CampStation {
    Fire,
    Rack,
    Pot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    pub input: Vec<Item>,
    pub output: Stack,
    pub ticks: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KilnBatch {
    Pottery,
    Bricks,
    LargePottery,
    LargeBricks,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub method: Method,
    pub title: &'static str,
    pub(crate) research: Option<crate::research::Project>,
    /// Brick batch input and product counts are the same maximum, with a minimum of one.
    pub kiln_batch: Option<KilnBatch>,
    pub parts: Vec<Part>,
    pub grid: Option<Grid>,
    pub transfer: Option<usize>,
    pub instant_craft: Option<usize>,
    pub variants: Vec<Variant>,
    pub camp_stations: &'static [CampStation],
    pub starts_campfire: bool,
    /// Assembly layout for a structure the player builds from separate components.
    pub structure: Option<crate::MultiblockBlueprint>,
    pub ticks: Option<u16>,
    pub phases: Vec<Phase>,
    pub note: &'static str,
    pub source: &'static str,
}

impl Entry {
    pub fn is_grid_crafting(&self) -> bool {
        self.method == Method::Crafting && self.grid.is_some()
    }

    pub fn shares_grid_family(&self, other: &Self) -> bool {
        let (Some(a), Some(b)) = (self.grid, other.grid) else {
            return false;
        };
        self.is_grid_crafting()
            && other.is_grid_crafting()
            && self.source == other.source
            && self.note == other.note
            && self.required_research() == other.required_research()
            && self.ticks == other.ticks
            && self.phases == other.phases
            && self
                .parts
                .iter()
                .filter(|p| !matches!(p.role, Role::Product | Role::Input))
                .eq(other
                    .parts
                    .iter()
                    .filter(|p| !matches!(p.role, Role::Product | Role::Input)))
            && a.cells.map(|cell| cell.is_some()) == b.cells.map(|cell| cell.is_some())
            && self
                .parts
                .iter()
                .filter(|p| p.role == Role::Product)
                .map(|p| &p.items)
                .eq(other
                    .parts
                    .iter()
                    .filter(|p| p.role == Role::Product)
                    .map(|p| &p.items))
    }

    pub(crate) fn from_rule(
        method: Method,
        title: &'static str,
        source: &'static str,
        parts: Vec<Part>,
    ) -> Self {
        Self {
            method,
            title,
            research: None,
            kiln_batch: None,
            parts,
            grid: None,
            transfer: None,
            instant_craft: None,
            variants: Vec::new(),
            camp_stations: &[],
            starts_campfire: false,
            structure: None,
            ticks: None,
            phases: Vec::new(),
            note: "",
            source,
        }
    }

    pub(crate) fn mark_sheaf_outputs(&mut self) {
        for part in &mut self.parts {
            if part.role == Role::Product && part.items != [Item::LongStraw] {
                part.quantity = Quantity::PerSheaf;
            }
        }
    }

    pub fn gets(&self, item: Item) -> bool {
        self.variants
            .iter()
            .any(|variant| variant.output.item == item)
            || self
                .parts
                .iter()
                .any(|part| part.role == Role::Product && part.items.contains(&item))
    }

    pub fn returns_container(&self, item: Item) -> bool {
        (item.category() == ItemCategory::Container
            || matches!(
                item,
                Item::BrickMold | Item::CastingCrucible | Item::CeramicPot
            ))
            && self
                .parts
                .iter()
                .any(|part| part.role == Role::Returned && part.items.contains(&item))
    }

    pub fn uses(&self, item: Item) -> bool {
        (item == Item::CraftingTable
            && self
                .transfer_for(crate::CraftingStation::Table(crate::BlockPosition([0; 3])))
                .is_some())
            || self
                .variants
                .iter()
                .any(|variant| variant.input.contains(&item))
            || self.parts.iter().any(|part| {
                matches!(
                    part.role,
                    Role::Input | Role::Tool | Role::Station | Role::Fuel | Role::Tinder
                ) && part.items.contains(&item)
            })
    }

    pub fn required_research(&self) -> Option<crate::research::Project> {
        if self.research.is_some() {
            return self.research;
        }
        let grid = self.grid?;
        let bark = grid
            .cells
            .iter()
            .flatten()
            .any(|ingredient| ingredient.matches(Item::Bark));
        self.parts
            .iter()
            .find(|part| part.role == Role::Product)?
            .items
            .iter()
            .find_map(|&item| crate::research::Project::for_recipe(item, bark))
    }

    pub fn transfer_for(&self, station: crate::CraftingStation) -> Option<usize> {
        let grid = self.grid?;
        let compatible = match station {
            crate::CraftingStation::Player
            | crate::CraftingStation::Table(_)
            | crate::CraftingStation::AdvancedTable(_) => {
                self.is_grid_crafting()
                    && grid.edge <= station.edge()
                    && self
                        .parts
                        .iter()
                        .filter(|part| part.role == Role::Station)
                        .flat_map(|part| part.items.iter().copied())
                        .filter_map(crate::workbench::BenchAccess::from_worksite)
                        .all(|access| station.allows_bench_recipe(access))
            }
            crate::CraftingStation::Kitchen(_) => {
                grid.edge <= station.edge()
                    && self.parts.iter().any(|part| {
                        part.role == Role::Station && part.items == [Item::KitchenTable]
                    })
            }
            crate::CraftingStation::WaterMill(_)
            | crate::CraftingStation::WaterThresher(_)
            | crate::CraftingStation::SeedWinnower(_)
            | crate::CraftingStation::TimberMachine(_)
            | crate::CraftingStation::Loom(_)
            | crate::CraftingStation::WoodenPress(_, _) => {
                let worksite = match station {
                    crate::CraftingStation::WaterMill(_) => Item::WaterMill,
                    crate::CraftingStation::WaterThresher(_) => Item::WaterThresher,
                    crate::CraftingStation::SeedWinnower(_) => Item::SeedWinnower,
                    crate::CraftingStation::Loom(_) => Item::WoodenLoom,
                    crate::CraftingStation::WoodenPress(_, _) => Item::WoodenPress,
                    _ => Item::WoodTimberMachine,
                };
                let filter_ready =
                    !matches!(station, crate::CraftingStation::WoodenPress(_, false))
                        || !self.parts.iter().any(|part| {
                            part.role == Role::Tool && part.items == [Item::FilterCloth]
                        });
                filter_ready
                    && grid.cells.iter().enumerate().all(|(slot, ingredient)| {
                        ingredient.is_none() || station.has_grid_slot(slot)
                    })
                    && self
                        .parts
                        .iter()
                        .any(|part| part.role == Role::Station && part.items == [worksite])
            }
            _ => false,
        };
        self.transfer.filter(|_| compatible)
    }
}

pub(crate) fn grid_entry(
    title: &'static str,
    grid: Grid,
    output: Stack,
    station: Option<Item>,
    ticks: Option<u16>,
) -> Entry {
    let source = "workbench.rs";
    let mut parts = Vec::<Part>::new();
    for cell in grid.cells.iter().flatten() {
        let role = if workbench::keeps_tool(output.item, cell.items()[0]) {
            Role::Tool
        } else {
            Role::Input
        };
        if let Some(part) = parts
            .iter_mut()
            .find(|part| part.role == role && part.items == cell.items())
        {
            part.count += cell.count();
        } else {
            parts.push(Part::options(role, cell.items(), cell.count()));
        }
    }
    if let Some(station) = station {
        parts.push(Part::one(Role::Station, station, 1));
    }
    parts.push(Part::one(Role::Product, output.item, output.count));
    if let Some(item) = workbench::recipe_byproduct(output) {
        let role = if item == Item::Cup {
            Role::Returned
        } else {
            Role::Product
        };
        parts.push(Part::one(role, item, 1));
    }
    let method = if station.is_some() {
        Method::Processing
    } else {
        Method::Crafting
    };
    let mut entry = Entry::from_rule(method, title, source, parts);
    entry.grid = Some(grid);
    entry.ticks = ticks;
    entry
}

pub fn entries(stone_age: bool, smelter: Option<crate::SmelterModule>) -> Vec<Entry> {
    entries_for_profile(stone_age, smelter, false)
}

pub fn entries_for_profile(
    stone_age: bool,
    smelter: Option<crate::SmelterModule>,
    has_research: bool,
) -> Vec<Entry> {
    let mut entries = workbench::guide_entries(stone_age);
    if !stone_age {
        for (id, recipe) in crate::content::recipe_entries(None) {
            if entries
                .iter()
                .any(|entry| entry.is_grid_crafting() && entry.gets(recipe.result.item))
            {
                continue;
            }
            let parts = recipe
                .ingredients
                .iter()
                .map(|stack| Part::one(Role::Input, stack.item, stack.count))
                .chain(std::iter::once(Part::one(
                    Role::Product,
                    recipe.result.item,
                    recipe.result.count,
                )))
                .chain(
                    recipe
                        .remainders
                        .iter()
                        .map(|stack| Part::one(Role::Returned, stack.item, stack.count)),
                )
                .collect();
            let mut entry = Entry::from_rule(Method::Crafting, "直接制作", "content.rs", parts);
            entry.instant_craft = Some(id);
            entries.push(entry);
        }
    }
    crate::smelting::guide_entries(
        crate::SmeltingRules::for_world(stone_age, smelter),
        &mut entries,
    );
    crate::survival::guide_entries(stone_age, &mut entries);
    if stone_age {
        crate::camp::guide_entries(&mut entries);
        crate::preservation::pickling_guide(&mut entries);
        crate::ceramics::guide_entries(&mut entries);
        crate::kiln::guide_entries(&mut entries);
        crate::large_kiln::guide_entries(&mut entries);
        crate::oven::guide(&mut entries);
        crate::brickwork::guide_entries(&mut entries);
        crate::charcoal::guide_entries(&mut entries);
        crate::sieve::guide_entries(&mut entries);
        crate::farmstead::guide_entries(&mut entries, has_research);
        crate::forestry::guide_entries(&mut entries);
        crate::kitchen::guide_entries(&mut entries);
        crate::shelter::guide(&mut entries);
        crate::lamp::guide(&mut entries);
        crate::preservation::guide_entries(&mut entries);
        crate::livestock_goods::guide_entries(&mut entries);
        crate::cellar::guide_entries(&mut entries);
        crate::meal_box::guide_entries(&mut entries);
        crate::grain_sack::guide_entries(&mut entries);
        crate::survival::backpack_guide(&mut entries);
        crate::glass::guide_entries(&mut entries);
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn farmstead_guide_preserves_power_supply_and_station_roles() {
        let rules = entries(true, None);
        let at = crate::BlockPosition([0; 3]);
        for item in [
            Item::WoodenWaterwheel,
            Item::ShortAxle,
            Item::WaterMill,
            Item::WoodenWaterTank,
            Item::WoodenFlume,
            Item::WoodenWaterPipe,
            Item::WoodenWaterValve,
            Item::WoodenSprinkler,
            Item::WaterwheelBuckets,
        ] {
            let recipe = rules.iter().find(|entry| entry.gets(item)).unwrap();
            assert!(recipe.uses(Item::AdvancedWorkbench));
            assert!(!recipe.uses(Item::CraftingTable));
            assert_eq!(recipe.transfer_for(crate::CraftingStation::Table(at)), None);
            assert!(
                recipe
                    .transfer_for(crate::CraftingStation::AdvancedTable(at))
                    .is_some()
            );
        }
        let mill = rules
            .iter()
            .find(|entry| entry.gets(Item::CoarseFlour) && entry.uses(Item::WaterMill))
            .unwrap();
        assert!(mill.uses(Item::Wheat) && mill.uses(Item::ShortAxle));
        assert!(
            mill.transfer_for(crate::CraftingStation::WaterMill(at))
                .is_some()
        );
        let routes = rules
            .iter()
            .filter(|entry| entry.uses(Item::WoodenWaterTank) && entry.grid.is_none());
        let titles: Vec<_> = routes.map(|entry| entry.title).collect();
        assert_eq!(
            titles,
            [
                "用木提桶存取水",
                "向稻田侧灌",
                "Supply drinking water to a trough",
                "Feed a tank from upstream",
                "Lift water with buckets",
                "Irrigate from a tank"
            ]
        );
    }

    #[test]
    fn only_hand_built_structures_have_assembly_blueprints() {
        let rules = entries_for_profile(true, None, true);
        for item in [
            Item::BreedingTable,
            Item::KitchenTable,
            Item::WoodenWaterwheel,
            Item::WoodTimberMachine,
            Item::FertilizerVat,
            Item::WorkshopShelter,
            Item::WoodenDamKit,
            Item::FoldingShelter,
            Item::StrawBed,
            Item::ButcherRack,
        ] {
            assert!(
                rules
                    .iter()
                    .any(|entry| entry.gets(item) && entry.grid.is_some())
            );
            let mut relevant = rules
                .iter()
                .filter(|entry| entry.gets(item) || entry.uses(item));
            assert!(
                relevant.clone().any(|entry| entry.uses(item)
                    && entry.grid.is_none()
                    && !entry.note.is_empty()),
                "{item:?} has no placement or use instructions"
            );
            assert!(
                relevant.all(|entry| entry.structure.is_none()),
                "{item:?} shows an assembly diagram"
            );
        }
        for item in [
            Item::KilnCore,
            Item::LargeKilnCore,
            Item::BrickDryerCore,
            Item::BrickOven,
            Item::BrickCharcoalPit,
            Item::WoodenDamGate,
        ] {
            assert!(
                rules.iter().any(|entry| {
                    entry.uses(item)
                        && entry
                            .structure
                            .is_some_and(|structure| structure.controller_item == item)
                }),
                "{item:?} has no assembly diagram"
            );
        }
        let dam = rules
            .iter()
            .find(|entry| entry.structure == Some(crate::farmstead::dam::DAM.blueprint()))
            .unwrap();
        assert!(dam.parts.iter().any(|part| {
            part.role == Role::Input
                && part.items == [Item::RoughMasonry]
                && usize::from(part.count) == crate::farmstead::dam::DAM.shell.len()
        }));
    }

    #[test]
    fn stone_dam_guide_lists_the_same_masonry_for_the_kit_and_hand_assembly() {
        let rules = entries_for_profile(true, None, true);
        let quarry: Vec<_> = rules
            .iter()
            .filter(|rule| rule.gets(Item::RoughMasonry))
            .collect();
        for stone in [Item::Stone, Item::Cobblestone] {
            assert!(quarry.iter().any(|rule| rule.uses(stone)));
        }
        for rule in quarry {
            for (role, item, count) in [
                (Role::Product, Item::RoughMasonry, 5),
                (Role::Tool, Item::StoneChisel, 1),
            ] {
                assert!(rule.parts.iter().any(|part| {
                    part.role == role && part.items.contains(&item) && part.count == count
                }));
            }
            let stones: u16 = rule
                .parts
                .iter()
                .filter(|part| {
                    part.role == Role::Input
                        && part
                            .items
                            .iter()
                            .all(|item| matches!(item, Item::Stone | Item::Cobblestone))
                })
                .map(|part| part.count)
                .sum();
            assert_eq!(stones, 5);
        }

        let kit = rules
            .iter()
            .find(|rule| rule.gets(Item::WoodenDamKit))
            .unwrap();
        assert!(kit.uses(Item::WoodenDamGate));
        assert!(kit.structure.is_none());
        let built = rules
            .iter()
            .find(|rule| rule.structure == Some(crate::farmstead::dam::DAM.blueprint()))
            .unwrap();
        for rule in [kit, built] {
            assert!(rule.parts.iter().any(|part| {
                part.role == Role::Input
                    && part.items == [Item::RoughMasonry]
                    && usize::from(part.count) == crate::farmstead::dam::DAM.shell.len()
            }));
        }
        assert_eq!(
            built.structure.unwrap().shell_block,
            crate::content::ROUGH_MASONRY
        );
    }

    #[test]
    fn grain_cabinet_guide_uses_the_registered_craft_and_storage_filter() {
        let rules = entries(true, None);
        let mut recipes = rules.iter().filter(|entry| entry.gets(Item::GrainCabinet));
        let recipe = recipes.next().unwrap();
        assert!(recipes.next().is_none());
        assert_eq!(recipe.grid.unwrap().edge, 3);
        let at = crate::BlockPosition([0; 3]);
        assert!(
            recipe
                .transfer_for(crate::CraftingStation::Table(at))
                .is_none()
        );
        assert!(
            recipe
                .transfer_for(crate::CraftingStation::AdvancedTable(at))
                .is_some()
        );
        assert_eq!(recipe.transfer_for(crate::CraftingStation::Player), None);

        let cabinet = crate::CraftingStation::GrainCabinet(at);
        let storage = rules
            .iter()
            .find(|entry| entry.method == Method::Storage && entry.uses(Item::GrainCabinet))
            .unwrap();
        for &item in Item::ALL {
            assert_eq!(
                storage.uses(item),
                item == Item::GrainCabinet || cabinet.accepts_storage(item),
                "{item:?}"
            );
        }
        assert_eq!(storage.transfer_for(cabinet), None);
    }

    #[test]
    fn t0_butchering_and_cutting_show_the_actual_portions_in_the_guide() {
        let rules = entries(true, None);
        let count = |title, item| {
            rules
                .iter()
                .filter(|rule| rule.title == title)
                .flat_map(|rule| &rule.parts)
                .filter(|part| part.role == Role::Product && part.items.contains(&item))
                .map(|part| part.count)
                .sum::<u16>()
        };
        for (animal, item, portions) in [
            ("分切胴体", Item::Beef, 12),
            ("分切胴体", Item::RawBeefSteak, 4),
            ("分切胴体", Item::Mutton, 4),
            ("分切胴体", Item::BoneInMutton, 4),
            ("分切胴体", Item::Pork, 12),
            ("分切胴体", Item::RawChicken, 2),
            ("Cow", Item::CowCarcass, 1),
            ("Freshwater fish", Item::Fish, 1),
        ] {
            assert_eq!(count(animal, item), portions);
        }
        assert_eq!(count("Cut on the board", Item::FishMeat), 2);
    }
    use crate::{BlockPosition, CraftingStation, SmelterModule};

    #[test]
    fn stages_and_active_modules_filter_gets_and_uses() {
        let stone_age = entries(true, None);
        let demo = entries(false, None);
        assert!(
            stone_age
                .iter()
                .any(|rule| rule.gets(Item::CrudeStoneTool) && rule.uses(Item::GrassCord))
        );
        assert!(!demo.iter().any(|rule| rule.gets(Item::CrudeStoneTool)));
        assert!(demo.iter().any(|rule| rule.gets(Item::StonePick)));
        assert!(stone_age.iter().any(|rule| rule.gets(Item::StonePick)));
        let clay = stone_age
            .iter()
            .find(|rule| rule.gets(Item::WetAdobe))
            .unwrap();
        assert!(clay.uses(Item::WaterCup) && clay.uses(Item::BoiledWaterCup));
        assert!(
            clay.parts
                .iter()
                .any(|part| part.role == Role::Returned && part.items == [Item::Cup])
        );
        assert!(!clay.gets(Item::Cup));
        let m = SmelterModule {
            revision: 1,
            state_schema: 1,
            cycle_ticks: 143,
        };
        let smelting = |rules: &[Entry]| {
            rules
                .iter()
                .filter(|rule| rule.gets(Item::Iron) && rule.uses(Item::IronOre))
                .count()
        };
        assert_eq!(smelting(&stone_age), 0);
        assert_eq!(smelting(&entries(true, Some(m))), 0);
        assert_eq!(smelting(&demo), 1);
        let active = entries(false, Some(m));
        assert_eq!(smelting(&active), 2);
        assert!(
            active
                .iter()
                .any(|rule| rule.gets(Item::Iron) && rule.ticks == Some(143))
        );
    }

    #[test]
    fn t0_guide_tracks_world_preparation_and_separates_containers_from_products() {
        let rules = entries(true, None);
        let rule = |title| rules.iter().find(|rule| rule.title == title).unwrap();
        let returned = |entry: &Entry, item, count| {
            entry.parts.iter().any(|part| {
                part.role == Role::Returned && part.items == [item] && part.count == count
            })
        };
        let kiln = rule("Set the kiln walls");
        assert!(matches!(
            kiln.phases.as_slice(),
            [
                Phase::AirDry { .. },
                Phase::DryFire { .. },
                Phase::Cool { .. }
            ]
        ));
        let repair = rule("Repair a kiln wall");
        assert!(repair.uses(Item::WetAdobe) && repair.gets(Item::FiredAdobe));
        assert!(matches!(
            repair.phases.as_slice(),
            [
                Phase::Cool { .. },
                Phase::AirDry { .. },
                Phase::DryFire { .. },
                Phase::Cool { .. }
            ]
        ));

        assert!(rule("Build and light a campfire").uses(Item::FireDrill));
        let roasting = rule("Roast on the cooking rack");
        assert!(!roasting.uses(Item::FireDrill));
        assert!(
            roasting
                .parts
                .iter()
                .any(|part| part.role == Role::Station && part.items == [Item::CookingRack])
        );
        assert!(!returned(rule("Boil one cup"), Item::Cup, 1));
        assert!(returned(rule("Boil a pot of water"), Item::Cup, 4));
        assert!(returned(rule("Bake flatbread"), Item::Cup, 1));
        assert!(rules.iter().any(|entry| entry.uses(Item::CeramicJar)
            && entry.uses(Item::FineSalt)
            && entry.gets(Item::SaltedPork)));
        assert!(rules.iter().any(|entry| entry.method == Method::Eating
            && entry.uses(Item::GrainBeanBowl)
            && returned(entry, Item::Bowl, 1)));
        assert!(
            rules
                .iter()
                .any(|entry| entry.gets(Item::Charcoal) && returned(entry, Item::Dirt, 1))
        );
        assert!(
            !rules
                .iter()
                .any(|entry| entry.uses(Item::GrainBeanBowl) && entry.gets(Item::Bowl))
        );
    }

    #[test]
    fn farming_material_sources_and_kiln_requirements_match_the_worksite() {
        let rules = entries(true, None);
        assert!(rules.iter().any(|rule| rule.gets(Item::CoarseDirt)));
        assert!(rules.iter().any(|rule| rule.uses(Item::StoneWaymarker)));
        for product in [Item::Quicklime, Item::CopperToolTip, Item::PavingBrick] {
            let rule = rules.iter().find(|rule| rule.gets(product)).unwrap();
            assert!(rule.uses(Item::Bark) && rule.uses(Item::T0Leaf));
            assert!(rule.uses(Item::FireDrill) && rule.uses(Item::Igniter));
        }
        let cheese = rules
            .iter()
            .find(|rule| rule.gets(Item::FreshCheese))
            .unwrap();
        assert!(cheese.uses(Item::MilkCup) && cheese.uses(Item::FilterCloth));
        assert!(!cheese.uses(Item::Apple));
    }

    #[test]
    fn every_diagram_matches_the_live_grid_and_its_alternatives() {
        let mut mismatches = Vec::new();
        for stone_age in [false, true] {
            for recipe in workbench::guide_entries(stone_age) {
                let Some(grid) = recipe.grid else { continue };
                let result = recipe
                    .parts
                    .iter()
                    .find(|part| part.role == Role::Product)
                    .unwrap();
                let origin = BlockPosition([0; 3]);
                let worksite = recipe.parts.iter().find(|part| part.role == Role::Station);
                for station in [
                    CraftingStation::Player,
                    CraftingStation::Table(origin),
                    CraftingStation::AdvancedTable(origin),
                    CraftingStation::WaterMill(origin),
                    CraftingStation::WaterThresher(origin),
                    CraftingStation::SeedWinnower(origin),
                    CraftingStation::TimberMachine(origin),
                    CraftingStation::Kitchen(origin),
                    CraftingStation::Loom(origin),
                    CraftingStation::WoodenPress(origin, false),
                    CraftingStation::WoodenPress(origin, true),
                ] {
                    let fits = match station {
                        CraftingStation::Player => {
                            recipe.is_grid_crafting() && grid.edge == 2 && worksite.is_none()
                        }
                        CraftingStation::Table(_) => {
                            recipe.is_grid_crafting()
                                && worksite.is_none_or(|part| part.items == [Item::CraftingTable])
                        }
                        CraftingStation::AdvancedTable(_) => recipe.is_grid_crafting(),
                        CraftingStation::WaterMill(_) => {
                            worksite.is_some_and(|part| part.items == [Item::WaterMill])
                        }
                        CraftingStation::WaterThresher(_) => {
                            worksite.is_some_and(|part| part.items == [Item::WaterThresher])
                        }
                        CraftingStation::SeedWinnower(_) => {
                            worksite.is_some_and(|part| part.items == [Item::SeedWinnower])
                        }
                        CraftingStation::Kitchen(_) => {
                            worksite.is_some_and(|part| part.items == [Item::KitchenTable])
                        }
                        CraftingStation::TimberMachine(_) => {
                            worksite.is_some_and(|part| part.items == [Item::WoodTimberMachine])
                        }
                        CraftingStation::Loom(_) => {
                            worksite.is_some_and(|part| part.items == [Item::WoodenLoom])
                        }
                        CraftingStation::WoodenPress(_, filtered) => {
                            worksite.is_some_and(|part| part.items == [Item::WoodenPress])
                                && (filtered
                                    || !(recipe.gets(Item::PeanutOil)
                                        || recipe.gets(Item::CottonseedOil)))
                        }
                        _ => unreachable!(),
                    };
                    assert_eq!(
                        recipe.transfer_for(station),
                        recipe.transfer.filter(|_| fits)
                    );
                    if !fits {
                        continue;
                    }
                    for alternative in [false, true] {
                        let mut craft = crate::CraftingInventory::default();
                        if stone_age {
                            craft.begin_stone_age();
                        }
                        let mut inventory = crate::content::Inventory::default();
                        for (slot, choice) in grid.cells.iter().enumerate() {
                            if let Some(ingredient) = choice {
                                let item = if alternative {
                                    *ingredient.items().last().unwrap()
                                } else {
                                    ingredient.items()[0]
                                };
                                let stack = if ingredient.items().len() == 1 {
                                    ingredient.sample()
                                } else {
                                    Stack::new(item, ingredient.count())
                                };
                                assert_eq!(inventory.deposit(stack), 0);
                                let bag = inventory
                                    .slots()
                                    .iter()
                                    .position(|stack| stack.is_some_and(|s| s.item == item))
                                    .unwrap();
                                for slot in [
                                    crate::InventorySlot::Bag(bag),
                                    crate::InventorySlot::Grid(slot),
                                ] {
                                    craft
                                        .apply(
                                            &mut inventory,
                                            None,
                                            station,
                                            crate::SlotAction::Click(slot, false),
                                        )
                                        .unwrap();
                                }
                            }
                        }
                        if matches!(station, CraftingStation::TimberMachine(_)) {
                            assert!(craft.select_timber_order(station, result.items[0]));
                        }
                        let expected = Some((result.items[0], result.count));
                        let live = craft.result(station).map(|stack| (stack.item, stack.count));
                        if live != expected {
                            mismatches.push((station, expected, live));
                        }
                    }
                }
            }
        }
        assert!(
            mismatches.is_empty(),
            "inactive or overlapping diagrams: {mismatches:?}"
        );
    }
}
