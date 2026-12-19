use std::num::NonZeroU64;

use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, BlockState, CropKind, SeedLine,
    content::{CRAFTING_TABLE, Inventory, Item, Stack, WoodSpecies, deposit_to},
    farmstead::timber::{self, TimberOrder},
    food_freshness::{FoodBook, Storage},
    guide::{self, Entry, Grid, Ingredient},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CraftingStation {
    Player,
    Table(BlockPosition),
    AdvancedTable(BlockPosition),
    // Identifies an order saved before the original farm table was retired.
    FarmTable(BlockPosition),
    BreedingTable(BlockPosition),
    // Identifies a reserved flour order so the old mortar can be salvaged.
    Mortar(BlockPosition),
    WaterMill(BlockPosition),
    WaterThresher(BlockPosition),
    SeedWinnower(BlockPosition),
    TimberMachine(BlockPosition),
    Kitchen(BlockPosition),
    Loom(BlockPosition),
    WoodenPress(BlockPosition, bool),
    Chest(BlockPosition),
    WoodenBox(BlockPosition),
    CeramicJar(BlockPosition),
    GrainCabinet(BlockPosition),
    LargeGrainJar(BlockPosition),
    KitchenDrawer(BlockPosition),
    ChefStorage(BlockPosition, crate::kitchen::Fixture),
    CellarShelf(BlockPosition),
    SeedBag(NonZeroU64),
    MealBox(NonZeroU64),
    GrainSack(NonZeroU64),
    CottonBackpack(NonZeroU64),
    WoodenCart(u64),
    Furnace(BlockPosition),
    Kiln(BlockPosition),
}

impl CraftingStation {
    pub fn bench(at: BlockPosition, state: BlockState) -> Option<Self> {
        match state {
            CRAFTING_TABLE => Some(Self::Table(at)),
            state if crate::content::is_advanced_workbench(state) => Some(Self::AdvancedTable(at)),
            state if crate::farmstead::breeding::is_controller(state) => {
                Some(Self::BreedingTable(at))
            }
            state if crate::content::is_water_mill(state) => Some(Self::WaterMill(at)),
            state if crate::content::is_water_thresher(state) => Some(Self::WaterThresher(at)),
            state if crate::content::is_seed_winnower(state) => Some(Self::SeedWinnower(at)),
            state if timber::is_controller(state) => Some(Self::TimberMachine(at)),
            state if crate::kitchen::is_kitchen(state) => {
                crate::kitchen::Kitchen::from_part(at, state)
                    .map(|table| Self::Kitchen(table.anchor))
            }
            crate::content::WOODEN_LOOM..=crate::content::WOODEN_LOOM_WEST => Some(Self::Loom(at)),
            state => crate::content::wooden_press_filter(state)
                .map(|filtered| Self::WoodenPress(at, filtered)),
        }
    }

    pub fn bench_position(self) -> Option<BlockPosition> {
        match self {
            Self::Table(at)
            | Self::AdvancedTable(at)
            | Self::FarmTable(at)
            | Self::BreedingTable(at)
            | Self::Mortar(at)
            | Self::WaterMill(at)
            | Self::WaterThresher(at)
            | Self::SeedWinnower(at)
            | Self::TimberMachine(at)
            | Self::Kitchen(at)
            | Self::Loom(at)
            | Self::WoodenPress(at, _) => Some(at),
            _ => None,
        }
    }

    pub fn storage(at: BlockPosition, state: BlockState) -> Option<Self> {
        if let Some((fixture, _)) = crate::kitchen::Fixture::decode(state)
            && fixture.has_storage()
        {
            return Some(Self::ChefStorage(at, fixture));
        }
        match state {
            crate::content::STONE_BOUND_CHEST => Some(Self::Chest(at)),
            crate::content::WOODEN_BOX => Some(Self::WoodenBox(at)),
            crate::content::CERAMIC_JAR => Some(Self::CeramicJar(at)),
            state if crate::cellar::is_shelf(state) => Some(Self::CellarShelf(at)),
            state if crate::content::is_grain_cabinet(state) => Some(Self::GrainCabinet(at)),
            state if crate::content::is_large_grain_jar(state) => Some(Self::LargeGrainJar(at)),
            state if crate::kitchen::is_drawer(state) => Some(Self::KitchenDrawer(at)),
            _ => None,
        }
    }

    pub fn storage_position(self) -> Option<BlockPosition> {
        match self {
            Self::Chest(at)
            | Self::WoodenBox(at)
            | Self::CeramicJar(at)
            | Self::GrainCabinet(at)
            | Self::LargeGrainJar(at)
            | Self::KitchenDrawer(at)
            | Self::ChefStorage(at, _)
            | Self::CellarShelf(at) => Some(at),
            _ => None,
        }
    }

    pub fn storage_rows(self) -> usize {
        match self {
            Self::Chest(_) => crate::inventory_port::CHEST_SLOTS / self.storage_columns(),
            Self::LargeGrainJar(_) | Self::CeramicJar(_) => 3,
            Self::KitchenDrawer(_) | Self::ChefStorage(_, crate::kitchen::Fixture::SpiceRack) => 2,
            Self::ChefStorage(_, crate::kitchen::Fixture::Cabinet) => 4,
            Self::WoodenBox(_)
            | Self::MealBox(_)
            | Self::GrainSack(_)
            | Self::CottonBackpack(_) => 1,
            Self::GrainCabinet(_) | Self::CellarShelf(_) => 2,
            Self::ChefStorage(_, _) => 1,
            Self::WoodenCart(_) => crate::cart::CART_SLOTS / 9,
            Self::SeedBag(_) => SEED_BAG_ROWS,
            _ => 0,
        }
    }

    pub fn container_slots(self) -> usize {
        match self {
            Self::Furnace(_) => 3,
            Self::Kiln(_) => 4,
            _ => self.storage_slots(),
        }
    }

    fn routes_quick_input(self, index: usize, item: Item) -> bool {
        match self {
            Self::Furnace(_) => index == usize::from(item.fuel_ticks().is_some()),
            Self::Kiln(_) => crate::kiln::Kiln::input_slot(item) == Some(index),
            _ => true,
        }
    }

    pub fn storage_columns(self) -> usize {
        match self {
            Self::KitchenDrawer(_) | Self::ChefStorage(_, _) => 5,
            Self::CeramicJar(_) => 3,
            _ => 9,
        }
    }

    /// Only ordinary, interchangeable storage slots can be rearranged.
    /// Reserved kitchen positions, recipe inputs and preservation jobs stay put.
    pub fn sortable_storage(self) -> bool {
        matches!(
            self,
            Self::Chest(_)
                | Self::WoodenBox(_)
                | Self::CottonBackpack(_)
                | Self::GrainCabinet(_)
                | Self::LargeGrainJar(_)
                | Self::CellarShelf(_)
        )
    }

    pub fn storage_slots(self) -> usize {
        match self {
            Self::MealBox(_) => 1,
            Self::ChefStorage(
                _,
                crate::kitchen::Fixture::DishRack | crate::kitchen::Fixture::CombinedRack,
            ) => 5,
            Self::CeramicJar(_) => 9,
            Self::GrainSack(_) => crate::grain_sack::SLOTS,
            _ => self.storage_rows() * self.storage_columns(),
        }
    }

    fn slot_capacity(self, slot: InventorySlot, stack: Stack) -> u16 {
        if matches!(
            (self, slot),
            (Self::MealBox(_), InventorySlot::Container(_))
        ) {
            crate::meal_box::CAPACITY.min(stack.item.capacity())
        } else {
            stack.item.capacity()
        }
    }

    pub(crate) fn accepts_storage(self, item: Item) -> bool {
        match self {
            Self::SeedBag(_) => item == Item::Seeds,
            Self::WoodenBox(_) => item != Item::WoodenBox,
            Self::CeramicJar(_) => crate::preservation::jar_accepts(item),
            Self::MealBox(_) => crate::meal_box::accepts(item),
            Self::GrainSack(_) => crate::grain_sack::accepts(item),
            Self::CottonBackpack(_) => item != Item::CottonBackpack,
            Self::KitchenDrawer(_) => crate::kitchen::stores(item),
            Self::ChefStorage(
                _,
                crate::kitchen::Fixture::DishRack | crate::kitchen::Fixture::CombinedRack,
            ) => crate::kitchen::vessel(item),
            Self::ChefStorage(_, crate::kitchen::Fixture::SpiceRack) => {
                crate::kitchen::seasoning_capacity(item).is_some()
            }
            Self::ChefStorage(_, _) => crate::kitchen::stores(item),
            Self::CellarShelf(_) => crate::cellar::stores(item),
            Self::LargeGrainJar(_) => matches!(
                item,
                Item::Seeds
                    | Item::Wheat
                    | Item::Rice
                    | Item::Soybean
                    | Item::Bean
                    | Item::Peanut
                    | Item::CoarseFlour
            ),
            Self::GrainCabinet(_) => {
                matches!(item, Item::Seeds | Item::DriedVegetables)
                    || crate::CropKind::ALL
                        .into_iter()
                        .any(|crop| crop.produce() == item)
            }
            _ => true,
        }
    }

    fn storage_rejection(self) -> &'static str {
        match self {
            Self::SeedBag(_) => "种子袋只能装种子",
            Self::WoodenBox(_) => "木盒不能存放木盒",
            Self::CeramicJar(_) => "陶罐可储粮、食材和腌料",
            Self::MealBox(_) => "餐盒只能装已做好的食物",
            Self::GrainSack(_) => "粮袋可装干谷、干豆、干粉和干秆",
            Self::CottonBackpack(_) => "棉布背包不能装入另一个棉布背包",
            Self::GrainCabinet(_) => "储粮柜可存种子和农产",
            Self::LargeGrainJar(_) => "大罐可存种批、干谷、豆和粗粉",
            Self::KitchenDrawer(_) => "厨台抽屉可存食材和器具",
            Self::CellarShelf(_) => "窖架用来存食物",
            _ => "这个格位无法存入该物品",
        }
    }

    pub(crate) fn has_crafting_grid(self) -> bool {
        matches!(self, Self::Player | Self::Table(_) | Self::AdvancedTable(_))
    }

    pub(crate) fn allows_bench_recipe(self, access: BenchAccess) -> bool {
        match access {
            BenchAccess::Grid => self.has_crafting_grid(),
            BenchAccess::Table => matches!(self, Self::Table(_) | Self::AdvancedTable(_)),
            BenchAccess::Advanced => matches!(self, Self::AdvancedTable(_)),
        }
    }

    pub fn has_grid_slot(self, index: usize) -> bool {
        if matches!(self, Self::WaterMill(_)) {
            return index < 3;
        }
        if matches!(
            self,
            Self::BreedingTable(_) | Self::Loom(_) | Self::WoodenPress(_, _)
        ) {
            index < 2
        } else {
            index % 3 < self.edge() && index / 3 < self.edge()
        }
    }

    pub fn edge(self) -> usize {
        match self {
            Self::Mortar(_)
            | Self::TimberMachine(_)
            | Self::WaterThresher(_)
            | Self::SeedWinnower(_) => 1,
            Self::Player | Self::BreedingTable(_) | Self::Loom(_) | Self::WoodenPress(_, _) => 2,
            Self::WaterMill(_) => 3,
            Self::Table(_) | Self::AdvancedTable(_) | Self::FarmTable(_) | Self::Kitchen(_) => 3,
            Self::Chest(_)
            | Self::WoodenBox(_)
            | Self::CeramicJar(_)
            | Self::GrainCabinet(_)
            | Self::LargeGrainJar(_)
            | Self::KitchenDrawer(_)
            | Self::ChefStorage(_, _)
            | Self::CellarShelf(_)
            | Self::Furnace(_)
            | Self::Kiln(_)
            | Self::SeedBag(_)
            | Self::MealBox(_)
            | Self::GrainSack(_)
            | Self::CottonBackpack(_)
            | Self::WoodenCart(_) => 0,
        }
    }
}

const SEED_BAG_ROWS: usize = 2;
pub const SEED_BAG_SLOTS: usize = SEED_BAG_ROWS * 9;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventorySlot {
    Bag(usize),
    Grid(usize),
    Container(usize),
    Equipment(usize),
    Backpack,
    Offhand,
    Result,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlotAction {
    Click(InventorySlot, bool),
    FillRecipe(usize),
    SelectTimber(Item),
    CancelOrder,
    SortBag,
    SortStorage,
    Quick(InventorySlot),
    Collect(Stack),
    QuickMatching(InventorySlot, Stack),
    Swap(InventorySlot, usize),
    Drag {
        bag: u64,
        grid: u16,
        container: u64,
        one_each: bool,
    },
}

pub(crate) struct ContainerRules<'a> {
    pub output: &'a dyn Fn(usize) -> bool,
    pub take: &'a dyn Fn(usize) -> Result<(), &'static str>,
    pub put: &'a dyn Fn(usize, Stack, bool) -> Result<u16, &'static str>,
}

impl ContainerRules<'_> {
    fn capacity(&self, index: usize, stack: Stack, replace: bool) -> Result<u16, &'static str> {
        if (self.output)(index) {
            return Err("产出格只可取出");
        }
        (self.put)(index, stack, replace)
    }
}

#[derive(Debug)]
pub struct DragPreview {
    pub slots: Vec<(InventorySlot, Stack, u16)>,
    pub cursor: Option<Stack>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CraftingInventory {
    grid: [Option<Stack>; 9],
    cursor: Option<Stack>,
    #[serde(default)]
    equipment: [Option<Stack>; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backpack: Option<Stack>,
    #[serde(default)]
    offhand: Option<Stack>,
    #[serde(default, skip_serializing_if = "is_false")]
    stone_age: bool,
    #[serde(default, skip_serializing_if = "TimberOrder::is_default")]
    timber_order: TimberOrder,
    #[serde(skip)]
    research_mask: Option<u16>,
}

fn is_false(stone_age: &bool) -> bool {
    !stone_age
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BenchWork {
    pub position: Option<BlockPosition>,
    inputs: CraftingInventory,
    result: Stack,
    pub output: Option<Stack>,
    pub remaining: u16,
    pub completed: u16,
    pub elapsed: u16,
    #[serde(default, skip_serializing_if = "zero_drive")]
    power_remainder: u8,
    #[serde(default, skip_serializing_if = "is_false")]
    assisted: bool,
    #[serde(default, skip_serializing_if = "no_mill_water_credit")]
    mill_water_credit: u16,
    #[serde(default, alias = "empty_cups")]
    byproduct_count: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    used_copper_chisel: Option<bool>,
    #[serde(
        default,
        alias = "cup_return",
        skip_serializing_if = "GridReturns::is_empty"
    )]
    containers: GridReturns,
    #[serde(default, skip_serializing_if = "is_false")]
    farm: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    mortar: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    advanced: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    water_mill: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    timber_machine: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    secondary_result: Option<Stack>,
    #[serde(default, skip_serializing_if = "is_false")]
    water_thresher: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    seed_winnower: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    farming_recipe: Option<crate::FarmingTask>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thresh_result: Option<[Stack; 2]>,
    #[serde(default, skip_serializing_if = "is_false")]
    kitchen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crossing_parents: Option<[SeedLine; 2]>,
    #[serde(default, skip_serializing_if = "is_false")]
    loom: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    press_filter: Option<bool>,
}

fn zero_drive(remainder: &u8) -> bool {
    *remainder == 0
}

const BRICK_CLAY: [crate::guide::Ingredient; crate::brickwork::BrickKind::CLAY_PER_BATCH as usize] =
    [crate::guide::Ingredient::One(Item::SievedClay);
        crate::brickwork::BrickKind::CLAY_PER_BATCH as usize];

const HAND_THRESH_TICKS: u16 = 100;
const POWERED_THRESH_TICKS: u16 = 40;
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
struct GridReturns([Option<(Item, u16)>; 9]);

impl GridReturns {
    fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    fn holding(kind: Item, grid: &[Option<Stack>; 9]) -> Self {
        Self(grid.map(|slot| {
            slot.and_then(|stack| returned_container(kind, stack.item).map(|item| (item, 0)))
        }))
    }
}

impl<'de> Deserialize<'de> for GridReturns {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Grid([Option<(Item, u16)>; 9]),
            Cup((usize, u16)),
            Empty(()),
        }
        match Stored::deserialize(deserializer)? {
            Stored::Grid(slots) => Ok(Self(slots)),
            Stored::Cup((slot, count)) => {
                let mut slots = Self::default();
                *slots
                    .0
                    .get_mut(slot)
                    .ok_or_else(|| serde::de::Error::custom("invalid return slot"))? =
                    Some((Item::Cup, count));
                Ok(slots)
            }
            Stored::Empty(()) => Ok(Self::default()),
        }
    }
}

const HAND_WINNOW_TICKS: u16 = 80;
const POWERED_WINNOW_TICKS: u16 = 40;
const WET_MILL_TICKS: u16 = 160;
const MILL_TICKS_PER_WATER: u16 = 10;
const MILL_WATER_BUFFER_TICKS: u16 = 20;

fn no_mill_water_credit(credit: &u16) -> bool {
    *credit == 0
}

pub(crate) fn work_ticks(item: Item) -> u16 {
    match item {
        Item::Lumber | Item::Stick | Item::LeatherStrip | Item::GrassFiber => 40,
        Item::StoneBoundChest | Item::StrawBed | Item::StoneMortar => 120,
        Item::FarmTable => 120, // Duration of an order saved before retirement.
        Item::StoneWaymarker | Item::CoarseFlour | Item::WoodenBox | Item::AdvancedWorkbench => 80,
        Item::Seeds | Item::SeedBag => 40,
        Item::CottonBackpack => 120,
        Item::Cup | Item::Bowl => 80,
        Item::WetAdobe | Item::WetBrick | Item::BrickMud => 80,
        Item::BrickMold
        | Item::FineFlour
        | Item::SeedWinnower
        | Item::GrainPotatoFlour
        | Item::CookedBeanFlour
        | Item::CurryPowder
        | Item::VegetableMushroomFlour => 120,
        Item::SoySlurry | Item::PotatoSlurry => WET_MILL_TICKS,
        Item::KitchenTable | Item::WheatDough | Item::StrawberryPastryDough => 100,
        item if crate::kitchen::Fixture::item_state(item).is_some() => 100,
        Item::WorkshopShelter => 120,
        item if item.is_peeled_log() => 40,
        item if WoodSpecies::for_sapling(item).is_some() => 60,
        Item::CopperChisel
        | Item::SlakedLime
        | Item::ChargedCrucible
        | Item::GlassCharge
        | Item::WetBottleMold
        | Item::WetCupMold => 80,
        Item::WetJar => 100,
        Item::WetPot | Item::WetLargeGrainJar | Item::FiberPaper | Item::WoodenPress => 160,
        Item::HandSpindle | Item::FilterCloth => 40,
        Item::CottonThread | Item::WoolYarn => 80,
        Item::WoolCloth | Item::WoolCoat | Item::DurableWaterskin => 120,
        Item::CottonCloth
        | Item::CaneJuiceCup
        | Item::PeanutOil
        | Item::CottonseedOil
        | Item::WoodenLoom => 120,
        _ => 60,
    }
}

impl BenchWork {
    pub(crate) fn farming_recipe(&self) -> Option<crate::FarmingTask> {
        self.farming_recipe
    }

    pub(crate) fn used_copper_chisel(&self) -> bool {
        self.used_copper_chisel.unwrap_or_else(|| {
            self.inputs
                .grid
                .iter()
                .flatten()
                .any(|stack| stack.item == Item::CopperChisel)
        })
    }

    pub(crate) fn station(&self) -> CraftingStation {
        match self.position {
            None => CraftingStation::Player,
            Some(at) if self.mortar => CraftingStation::Mortar(at),
            Some(at) if self.farm => CraftingStation::FarmTable(at),
            Some(at) if self.crossing_parents.is_some() => CraftingStation::BreedingTable(at),
            Some(at) if self.advanced => CraftingStation::AdvancedTable(at),
            Some(at) if self.water_mill => CraftingStation::WaterMill(at),
            Some(at) if self.water_thresher => CraftingStation::WaterThresher(at),
            Some(at) if self.seed_winnower => CraftingStation::SeedWinnower(at),
            Some(at) if self.timber_machine => CraftingStation::TimberMachine(at),
            Some(at) if self.kitchen => CraftingStation::Kitchen(at),
            Some(at) if self.loom => CraftingStation::Loom(at),
            Some(at) if let Some(filtered) = self.press_filter => {
                CraftingStation::WoodenPress(at, filtered)
            }
            Some(at) => CraftingStation::Table(at),
        }
    }

    pub fn submit(
        position: BlockPosition,
        crafting: &mut CraftingInventory,
        batch: bool,
    ) -> Result<Self, &'static str> {
        Self::submit_at(CraftingStation::Table(position), crafting, batch)
    }

    pub(crate) fn submit_at(
        station: CraftingStation,
        crafting: &mut CraftingInventory,
        batch: bool,
    ) -> Result<Self, &'static str> {
        let position = station.bench_position();
        let result = crafting
            .result(station)
            .ok_or("The grid has no matching recipe")?;
        let remaining = if batch {
            crafting.batch_count(station, result)
        } else {
            1
        };
        let mut inputs = CraftingInventory::default();
        inputs.begin_stone_age();
        inputs.timber_order = crafting.timber_order;
        inputs.grid = std::mem::take(&mut crafting.grid);
        let timber_machine = matches!(station, CraftingStation::TimberMachine(_));
        let press_filter = match station {
            CraftingStation::WoodenPress(_, filtered) => Some(filtered),
            _ => None,
        };
        let secondary_result = if timber_machine {
            inputs.timber_product().and_then(|(_, bark)| bark)
        } else if matches!(station, CraftingStation::SeedWinnower(_)) {
            Some(crate::sieve::WHEAT_CHAFF)
        } else {
            press_filter.and_then(|filtered| press_residue(result, filtered))
        };
        let thresh_result = inputs
            .thresh_product()
            .map(|[_, seeds, straw]| [seeds, straw]);
        let crossing_parents = match station {
            CraftingStation::BreedingTable(_) => inputs.parent_lines(),
            _ => None,
        };
        let containers = GridReturns::holding(result.item, inputs.grid());
        let has = |item| inputs.grid.iter().flatten().any(|stack| stack.item == item);
        let used_copper_chisel = has(Item::CopperChisel);
        let farming_recipe = match result.item {
            Item::FiberPaper if has(Item::Bark) => Some(crate::FarmingTask::BarkPaper),
            Item::WoodenFlume if has(Item::StoneChisel) || has(Item::CopperChisel) => {
                Some(crate::FarmingTask::Chisel)
            }
            _ => None,
        };
        Ok(Self {
            position,
            inputs,
            result,
            output: None,
            remaining,
            completed: 0,
            elapsed: 0,
            power_remainder: 0,
            assisted: false,
            mill_water_credit: 0,
            byproduct_count: 0,
            used_copper_chisel: Some(used_copper_chisel),
            containers,
            farm: false,
            mortar: matches!(station, CraftingStation::Mortar(_)),
            advanced: matches!(station, CraftingStation::AdvancedTable(_)),
            water_mill: matches!(station, CraftingStation::WaterMill(_)),
            timber_machine,
            secondary_result,
            water_thresher: matches!(station, CraftingStation::WaterThresher(_)),
            seed_winnower: matches!(station, CraftingStation::SeedWinnower(_)),
            farming_recipe,
            thresh_result,
            kitchen: matches!(station, CraftingStation::Kitchen(_)),
            crossing_parents,
            loom: matches!(station, CraftingStation::Loom(_)),
            press_filter,
        })
    }

    pub(crate) fn needs_drive(&self, food: &FoodBook) -> bool {
        (self.accepts_assistance()
            || matches!(
                self.station(),
                CraftingStation::WaterMill(_)
                    | CraftingStation::WaterThresher(_)
                    | CraftingStation::SeedWinnower(_)
                    | CraftingStation::TimberMachine(_)
            ))
            && self.remaining > 0
            && self.has_output_room()
            && self.inputs_fresh(food)
            && self.wet_mill_has_water() != Some(false)
    }
    pub(crate) fn accepts_assistance(&self) -> bool {
        self.advanced
            && self.remaining != 0
            && matches!(
                self.result.item,
                Item::Lumber
                    | Item::Stick
                    | Item::WoodenWheelHub
                    | Item::ShortAxle
                    | Item::WoodenWaterwheel
                    | Item::WaterMill
            )
    }

    /// Report an assisted item only after a completed unit of work. A broken
    /// shaft may leave part of that unit to be finished by hand.
    pub(crate) fn tick_advanced(&mut self, drive: u8, food: &mut FoodBook) -> bool {
        let completed = self.completed;
        self.tick_with_food(food);
        if self.completed == completed && drive != 0 && self.accepts_assistance() {
            let elapsed = self.elapsed;
            self.tick_powered(drive, food);
            self.assisted |= self.elapsed != elapsed;
        }
        self.completed != completed && std::mem::take(&mut self.assisted)
    }

    pub(crate) fn tick_powered(&mut self, drive: u8, food: &mut FoodBook) {
        let rated = crate::farmstead::RATED_WHEEL_FLOW;
        self.power_remainder += drive.min(rated);
        if self.power_remainder >= rated {
            self.power_remainder -= rated;
            self.tick_with_food(food);
        }
    }

    fn wet_mill(&self) -> bool {
        self.water_mill && matches!(self.result.item, Item::SoySlurry | Item::PotatoSlurry)
    }

    fn remaining_wet_ticks(&self) -> u32 {
        (u32::from(self.remaining) * u32::from(self.duration()))
            .saturating_sub(u32::from(self.elapsed))
    }

    pub(crate) fn mill_water_request(&self, food: &FoodBook) -> u16 {
        if !self.wet_mill() || !self.has_output_room() || !self.inputs_fresh(food) {
            return 0;
        }
        let room = MILL_WATER_BUFFER_TICKS.saturating_sub(self.mill_water_credit);
        let unpaid = self
            .remaining_wet_ticks()
            .saturating_sub(u32::from(self.mill_water_credit));
        (unpaid.min(u32::from(room)) / u32::from(MILL_TICKS_PER_WATER)) as u16
    }

    pub(crate) fn receive_mill_water(&mut self, amount: u16, food: &FoodBook) {
        debug_assert!(amount <= self.mill_water_request(food));
        self.mill_water_credit += amount * MILL_TICKS_PER_WATER;
    }

    pub(crate) fn wet_mill_has_water(&self) -> Option<bool> {
        self.wet_mill().then_some(self.mill_water_credit != 0)
    }

    fn inputs_fresh(&self, book: &FoodBook) -> bool {
        self.inputs
            .grid()
            .iter()
            .flatten()
            .all(|&stack| book.fresh_enough(stack))
    }

    fn has_output_room(&self) -> bool {
        self.remaining != 0
            && !self.retired_recipe()
            && self.output.is_none_or(|out| {
                out.can_merge(self.result) && out.count + self.result.count <= out.item.capacity()
            })
            && self
                .containers
                .0
                .iter()
                .flatten()
                .all(|&(item, count)| count < item.capacity())
            && self.secondary().is_none_or(|stack| {
                let count = self.byproduct_count.saturating_add(stack.count);
                count <= stack.item.capacity()
                    && self.thresh_result.is_none_or(|[_, straw]| {
                        count / stack.count * straw.count <= straw.item.capacity()
                    })
            })
    }

    pub fn tick(&mut self) {
        self.advance(None);
    }

    pub(crate) fn tick_with_food(&mut self, food: &mut FoodBook) {
        self.advance(Some(food));
    }

    fn advance(&mut self, food: Option<&mut FoodBook>) {
        if self.wet_mill_has_water() == Some(false)
            || !self.has_output_room()
            || food.as_ref().is_some_and(|book| !self.inputs_fresh(book))
        {
            return;
        }
        if self.wet_mill() {
            self.mill_water_credit -= 1;
        }
        self.elapsed += 1;
        if self.elapsed == self.duration() {
            let mut tray = [self.output];
            if let Some(food) = food {
                let result = if self.wet_mill() {
                    let input = self.inputs.grid()[0].expect("wet milling reserves its raw input");
                    food.prepare_raw(input, self.result)
                } else if matches!(
                    self.result.item,
                    Item::StrawberryPastryDough
                        | Item::GrainPotatoDough
                        | Item::VegetableMushroomMix
                        | Item::JamBread
                        | Item::RawPorkChop
                        | Item::ChickenPieces
                ) {
                    let oldest = self
                        .inputs
                        .grid()
                        .iter()
                        .flatten()
                        .copied()
                        .filter_map(|stack| food.reading(stack).map(|view| (view.spoilage, stack)))
                        .max_by_key(|(spoilage, _)| *spoilage);
                    match oldest {
                        Some((_, input)) => food.prepare_raw(input, self.result),
                        None => self.result,
                    }
                } else {
                    self.result
                };
                let storage = self.position.map_or(Storage::Carried, Storage::Air);
                food.deposit_into(&mut tray, result, storage);
            } else {
                deposit_to(&mut tray, self.result);
            }
            self.inputs.consume(self.result.item);
            self.output = tray[0];
            for (_, count) in self.containers.0.iter_mut().flatten() {
                *count += 1;
            }
            if let Some(stack) = self.secondary() {
                self.byproduct_count += stack.count;
            }
            self.remaining -= 1;
            self.completed += 1;
            self.elapsed = 0;
        }
    }

    fn retired_recipe(&self) -> bool {
        self.farm || self.mortar || self.result.item.is_retired()
    }

    pub fn duration(&self) -> u16 {
        if self.timber_machine {
            self.inputs.timber_order.ticks()
        } else if self.water_thresher {
            POWERED_THRESH_TICKS
        } else if self.seed_winnower {
            POWERED_WINNOW_TICKS
        } else if self.winnows_seeds() || self.inputs.winnow_result().is_some() {
            HAND_WINNOW_TICKS
        } else if self.thresh_result.is_some() {
            HAND_THRESH_TICKS
        } else {
            work_ticks(self.result.item)
        }
    }

    pub fn planned_result(&self) -> Option<Stack> {
        (self.remaining != 0).then_some(self.result)
    }

    pub fn grid(&self) -> &[Option<Stack>; 9] {
        self.inputs.grid()
    }

    pub(crate) fn food_stacks(&self) -> impl Iterator<Item = Stack> + '_ {
        self.inputs.food_stacks().chain(self.output)
    }

    pub fn grid_stack(&self, index: usize) -> Option<Stack> {
        if let Some(&(item, count)) = self.containers.0.get(index).and_then(Option::as_ref)
            && count != 0
        {
            return Some(Stack::new(item, count));
        }
        self.inputs.grid.get(index).copied().flatten()
    }

    pub fn cancel(&mut self) -> impl Iterator<Item = Stack> + use<> {
        self.remaining = 0;
        self.elapsed = 0;
        self.mill_water_credit = 0;
        self.assisted = false;
        self.inputs.take_inputs()
    }

    pub(crate) fn return_to_grid(
        mut self,
        crafting: &mut CraftingInventory,
    ) -> impl Iterator<Item = Stack> + use<> {
        for (returned, active) in self.containers.0.iter_mut().zip(&mut crafting.grid) {
            if let Some((item, count)) = returned
                && *count != 0
                && active.is_none()
            {
                *active = Some(Stack::new(*item, std::mem::take(count)));
            }
        }
        let containers = self.take_returned_containers();
        for (stored, active) in self.inputs.grid.iter_mut().zip(&mut crafting.grid) {
            if active.is_none() {
                *active = stored.take();
            }
        }
        self.inputs.grid.into_iter().flatten().chain(containers)
    }

    pub(crate) fn edit_finished_grid(
        &mut self,
        crafting: &mut CraftingInventory,
        inventory: &mut Inventory,
        action: SlotAction,
    ) -> Result<(), &'static str> {
        debug_assert_eq!(self.remaining, 0);
        self.used_copper_chisel = Some(self.used_copper_chisel());
        let station = self.station();
        std::mem::swap(&mut self.inputs.grid, &mut crafting.grid);
        let result = crafting.apply(inventory, None, station, action);
        std::mem::swap(&mut self.inputs.grid, &mut crafting.grid);
        result
    }

    pub(crate) fn preview_finished_grid(
        &self,
        crafting: &CraftingInventory,
        inventory: &Inventory,
        action: SlotAction,
    ) -> Option<DragPreview> {
        let mut editing = crafting.clone();
        editing.grid = self.inputs.grid;
        editing.drag_preview(inventory, None, self.station(), action)
    }

    pub(crate) fn take_grid_output(
        &mut self,
        crafting: &mut CraftingInventory,
        inventory: &mut Inventory,
        action: SlotAction,
    ) -> Result<(), &'static str> {
        let index = match action {
            SlotAction::Click(InventorySlot::Grid(index), _)
            | SlotAction::Quick(InventorySlot::Grid(index))
            | SlotAction::Swap(InventorySlot::Grid(index), _) => index,
            _ => return Err("This slot is reserved"),
        };
        if let Some((item, count)) = self.containers.0.get_mut(index).and_then(Option::as_mut)
            && *count != 0
        {
            let stack = Stack::new(*item, *count);
            let taken = match action {
                SlotAction::Quick(_) => *count - inventory.deposit(stack),
                SlotAction::Click(_, right)
                    if crafting.cursor.is_none_or(|held| held.can_merge(stack)) =>
                {
                    let units = if right {
                        if crafting.cursor.is_some() {
                            1
                        } else {
                            count.div_ceil(2)
                        }
                    } else {
                        *count
                    };
                    units
                        - deposit_to(
                            std::slice::from_mut(&mut crafting.cursor),
                            stack.with_count(units),
                        )
                }
                SlotAction::Swap(_, slot) if slot < 9 && inventory.held(slot).is_none() => {
                    *inventory.slot_mut(slot).expect("hotbar slot exists") = Some(stack);
                    *count
                }
                _ => 0,
            };
            if taken == 0 {
                return Err("No room for the returned container");
            }
            *count -= taken;
            return Ok(());
        }
        if self.remaining != 0 {
            return Err("Workbench input is reserved for the current order");
        }
        let entry = self
            .inputs
            .grid
            .get_mut(index)
            .ok_or("Tool slot unavailable")?;
        let tool = entry
            .filter(|stack| keeps_tool(self.result.item, stack.item))
            .ok_or("This slot has no tool to take")?;
        match action {
            SlotAction::Quick(_) if inventory.deposit(tool) == 0 => {}
            SlotAction::Click(_, _) if crafting.cursor.is_none() => crafting.cursor = Some(tool),
            SlotAction::Swap(_, slot) if slot < 9 && inventory.held(slot).is_none() => {
                *inventory.slot_mut(slot).expect("hotbar slot exists") = Some(tool);
            }
            _ => return Err("No room to take the tool"),
        }
        *entry = None;
        Ok(())
    }

    pub fn take_output(
        &mut self,
        crafting: &mut CraftingInventory,
        inventory: &mut Inventory,
        quick: bool,
    ) -> Result<(), &'static str> {
        let output = self.output.ok_or("Work is still in progress")?;
        let mut trial = inventory.clone();
        for byproduct in self.side_products() {
            if trial.deposit(byproduct) != 0 {
                return Err(match byproduct.item {
                    Item::Cup => "No room for returned wooden cups",
                    Item::Bark => "No room for bark",
                    _ => "No room for the other product",
                });
            }
        }
        if quick {
            if trial.deposit(output) != 0 {
                return Err("No result can fit in the inventory");
            }
        } else {
            let mut cursor = [crafting.cursor];
            if trial
                .food
                .deposit_into(&mut cursor, output, Storage::Carried)
                != 0
            {
                return Err("Cursor cannot hold the result");
            }
            crafting.cursor = cursor[0];
        }
        *inventory = trial;
        self.byproduct_count = 0;
        self.output = None;
        Ok(())
    }

    fn secondary(&self) -> Option<Stack> {
        self.thresh_result
            .map(|[seeds, _]| seeds)
            .or(self.secondary_result)
            .or_else(|| {
                if self.containers.is_empty() {
                    recipe_byproduct(self.result).map(|item| Stack::new(item, 1))
                } else {
                    None
                }
            })
    }

    fn byproduct_stack(&self) -> Option<Stack> {
        let stack = self.secondary()?;
        (self.byproduct_count != 0).then(|| stack.with_count(self.byproduct_count))
    }

    fn side_products(&self) -> impl Iterator<Item = Stack> + use<> {
        let straw = self.thresh_result.and_then(|[seeds, straw]| {
            let amount = self.byproduct_count / seeds.count * straw.count;
            (amount != 0).then_some(straw.with_count(amount))
        });
        [self.byproduct_stack(), straw].into_iter().flatten()
    }

    pub(crate) fn take_side_products(&mut self) -> impl Iterator<Item = Stack> + use<> {
        let products = self.side_products();
        self.byproduct_count = 0;
        products
    }

    pub(crate) fn ready_byproducts(&mut self) -> impl Iterator<Item = Stack> + use<> {
        let products = self.take_side_products();
        let containers = if self.remaining == 0 {
            for (stored, cell) in self.containers.0.iter_mut().zip(&mut self.inputs.grid) {
                if let Some((item, count)) = stored
                    && *count != 0
                {
                    *count = deposit_to(std::slice::from_mut(cell), Stack::new(*item, *count));
                }
            }
            Some(self.take_returned_containers())
        } else {
            None
        };
        products.chain(containers.into_iter().flatten())
    }

    pub(crate) fn threshes_wheat(&self) -> bool {
        self.thresh_result.is_some()
    }

    pub(crate) fn winnows_seeds(&self) -> bool {
        self.result.item == Item::Seeds && self.secondary_result == Some(crate::sieve::WHEAT_CHAFF)
    }

    pub(crate) fn cleans_grain(&self) -> bool {
        self.seed_winnower && self.result == crate::sieve::CLEAN_WHEAT
    }

    pub(crate) fn crossing_parents(&self) -> Option<[SeedLine; 2]> {
        self.crossing_parents
    }

    pub(crate) fn take_returned_containers(&mut self) -> impl Iterator<Item = Stack> + use<> {
        std::mem::take(&mut self.containers.0)
            .into_iter()
            .flatten()
            .filter_map(|(item, count)| (count != 0).then(|| Stack::new(item, count)))
    }

    pub fn valid(&self) -> bool {
        [
            self.farm,
            self.mortar,
            self.advanced,
            self.water_mill,
            self.timber_machine,
            self.water_thresher,
            self.seed_winnower,
            self.crossing_parents.is_some(),
            self.loom,
            self.press_filter.is_some(),
        ]
        .into_iter()
        .filter(|&typed| typed)
        .count()
            <= 1
            && (self.position.is_some()
                || !(self.farm
                    || self.mortar
                    || self.advanced
                    || self.water_mill
                    || self.timber_machine
                    || self.water_thresher
                    || self.seed_winnower
                    || self.crossing_parents.is_some()
                    || self.loom
                    || self.press_filter.is_some()))
            && self.crossing_parents.is_none_or(|[first, second]| {
                first.valid()
                    && second.valid()
                    && first
                        .cross(second)
                        .is_some_and(|line| self.result == Stack::seeds(line, 1))
            })
            && (!self.water_thresher || self.thresh_result.is_some())
            && self.thresh_result.is_none_or(|[seeds, straw]| {
                matches!(
                    self.station(),
                    CraftingStation::Player
                        | CraftingStation::Table(_)
                        | CraftingStation::AdvancedTable(_)
                        | CraftingStation::WaterThresher(_)
                ) && matches!(self.result.item, Item::Wheat | Item::ChaffedWheat)
                    && self.result.count <= CropKind::Wheat.yield_range()[1] + 2
                    && seeds.valid()
                    && seeds.count <= 2
                    && match seeds.item {
                        Item::Seeds => seeds
                            .seed_line()
                            .is_some_and(|line| line.crop == CropKind::Wheat),
                        Item::MixedSeedBatch => self.station().has_crafting_grid(),
                        _ => false,
                    }
                    && straw == Stack::new(Item::LongStraw, 1)
                    && self.byproduct_count.is_multiple_of(seeds.count)
                    && self.byproduct_count / seeds.count <= Item::LongStraw.capacity()
            })
            && match self.press_filter {
                Some(filtered) => {
                    press_recipes(filtered)
                        .iter()
                        .any(|recipe| recipe.output == self.result)
                        && self.remaining <= self.inputs.batch_count(self.station(), self.result)
                        && self.secondary_result == press_residue(self.result, filtered)
                }
                None if self.cleans_grain() => {
                    self.secondary_result == Some(crate::sieve::WHEAT_CHAFF)
                }
                None if self.winnows_seeds() => {
                    (self.seed_winnower || self.station().has_crafting_grid())
                        && self.result.count == 1
                        && self
                            .result
                            .seed_line()
                            .is_some_and(|line| line.crop == CropKind::Wheat)
                }
                None => {
                    !self.seed_winnower
                        && self
                            .secondary_result
                            .is_none_or(|stack| self.timber_machine && stack.valid())
                }
            }
            && self.inputs.is_stone_age()
            && self.inputs.valid()
            && self.result.valid()
            && self
                .containers
                .0
                .iter()
                .enumerate()
                .all(|(slot, returned)| {
                    returned.is_none_or(|(item, count)| {
                        matches!(item, Item::Cup | Item::Bowl)
                            && self.station().has_grid_slot(slot)
                            && count <= self.completed
                            && count <= item.capacity()
                    })
                })
            && if let Some(stack) = self.secondary() {
                self.byproduct_count <= stack.item.capacity()
                    && u32::from(self.byproduct_count) * u32::from(self.result.count)
                        <= u32::from(self.output.map_or(0, |stack| stack.count))
                            * u32::from(stack.count)
            } else {
                self.byproduct_count == 0
            }
            && self
                .output
                .is_none_or(|stack| stack.valid() && stack.can_merge(self.result))
            && self.elapsed < self.duration()
            && if self.wet_mill() {
                self.mill_water_credit <= MILL_WATER_BUFFER_TICKS
                    && u32::from(self.mill_water_credit) <= self.remaining_wet_ticks()
                    && (self.elapsed + self.mill_water_credit).is_multiple_of(MILL_TICKS_PER_WATER)
            } else {
                self.mill_water_credit == 0
            }
            && (!self.assisted || self.accepts_assistance())
            && self.power_remainder < crate::farmstead::RATED_WHEEL_FLOW
            && (self.remaining == 0 || self.retired_recipe() || self.matches_saved_recipe())
    }

    fn matches_saved_recipe(&self) -> bool {
        if self.timber_machine {
            return self.inputs.timber_product() == Some((self.result, self.secondary_result));
        }
        if let Some(parents) = self.crossing_parents
            && self.inputs.parent_lines() != Some(parents)
        {
            return false;
        }
        if let Some([seeds, straw]) = self.thresh_result {
            let Some([mut grain, mut expected_seeds, expected_straw]) =
                self.inputs.thresh_product()
            else {
                return false;
            };
            if self.result.item == Item::Wheat {
                grain.item = Item::Wheat;
                if seeds.item == Item::MixedSeedBatch {
                    expected_seeds = Stack::mixed_seed_batch(
                        expected_seeds.seed_line().unwrap(),
                        expected_seeds.count,
                    );
                }
            }
            return [self.result, seeds, straw] == [grain, expected_seeds, expected_straw];
        }
        if self.cleans_grain() {
            return self.inputs.grain_cleaning_result() == Some(self.result);
        }
        if self.winnows_seeds() {
            return self.inputs.winnow_result() == Some(self.result);
        }
        let station = self.station();
        // An already-submitted order keeps its reserved inputs after a recipe changes worksite.
        let validation_station = if station.has_crafting_grid() {
            CraftingStation::AdvancedTable(self.position.unwrap_or(BlockPosition([0; 3])))
        } else {
            station
        };
        if self.inputs.result(validation_station) == Some(self.result) {
            return true;
        }
        if !matches!(
            self.result.item,
            Item::WetAdobe | Item::WetJar | Item::WetPot | Item::WetBrick | Item::AdvancedWorkbench
        ) {
            return false;
        }
        // Existing orders already reserved their ingredients under the previous recipes.
        let mut inputs = self.inputs.clone();
        for stack in inputs.grid.iter_mut().flatten() {
            let item = match stack.item {
                Item::Sand => Item::SievedSand,
                Item::Clay => Item::SievedClay,
                Item::Stone | Item::Cobblestone if self.result.item == Item::AdvancedWorkbench => {
                    Item::FiredBrick
                }
                _ => continue,
            };
            *stack = Stack::new(item, stack.count);
        }
        inputs.result(validation_station) == Some(self.result)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum BenchAccess {
    Grid,
    Table,
    Advanced,
}

impl BenchAccess {
    pub(crate) const fn from_worksite(item: Item) -> Option<Self> {
        match item {
            Item::CraftingTable => Some(Self::Table),
            Item::AdvancedWorkbench => Some(Self::Advanced),
            _ => None,
        }
    }

    const fn worksite(self) -> Option<Item> {
        match self {
            Self::Grid => None,
            Self::Table => Some(Item::CraftingTable),
            Self::Advanced => Some(Item::AdvancedWorkbench),
        }
    }
}

struct GridRecipe {
    rows: &'static [&'static [u8]],
    material: Item,
    output: Stack,
    access: BenchAccess,
}

impl GridRecipe {
    const fn on_table(mut self) -> Self {
        self.access = BenchAccess::Table;
        self
    }

    const fn advanced(mut self) -> Self {
        self.access = BenchAccess::Advanced;
        self
    }

    fn ingredient(&self, symbol: u8) -> Option<Ingredient> {
        Some(match symbol {
            b'#' if self.material == Item::StrippedLog => {
                Ingredient::Any(crate::content::PEELED_LOGS)
            }
            b'#' => Ingredient::One(self.material),
            b'r' => Ingredient::Any(&[Item::Stone, Item::Cobblestone]),
            b'h' => Ingredient::One(Item::StoneHammer),
            b'c' if self.output.item == Item::WoodenFlume => {
                Ingredient::Any(&[Item::StoneChisel, Item::CopperChisel])
            }
            b'c' => Ingredient::One(Item::StoneChisel),
            b'|' => Ingredient::One(Item::Stick),
            b'&' => Ingredient::One(Item::GrassCord),
            b'@' => Ingredient::One(Item::WoodenWheelHub),
            b'w' => Ingredient::One(Item::WoodenWheel),
            b'f' => Ingredient::One(Item::WoodenCartFrame),
            b'l' => Ingredient::One(Item::Leather),
            b'g' => Ingredient::One(Item::WoodenWaterPipe),
            b'%' => Ingredient::Any(&[Item::CrudeStoneTool, Item::StoneAxe]),
            b'!' => Ingredient::One(Item::StoneKnife),
            b'd' => Ingredient::One(Item::DryGrass),
            b't' => Ingredient::Any(&[Item::Lumber, Item::LongStraw]),
            b'p' => Ingredient::One(Item::Lumber),
            b' ' => return None,
            _ => unreachable!("unrecognized recipe symbol"),
        })
    }

    fn grid(&self, edge: usize) -> Grid {
        let mut cells = [None; 9];
        for (y, row) in self.rows.iter().enumerate() {
            for (x, &symbol) in row.iter().enumerate() {
                cells[y * 3 + x] = self.ingredient(symbol);
            }
        }
        Grid { cells, edge }
    }

    fn fits(&self, edge: usize) -> bool {
        self.rows.len() <= edge && self.rows[0].len() <= edge
    }
}

const fn sample(
    rows: &'static [&'static [u8]],
    material: Item,
    output: Item,
    count: u16,
) -> GridRecipe {
    GridRecipe {
        rows,
        material,
        output: Stack::new(output, count),
        access: BenchAccess::Grid,
    }
}

const DEMO_PATTERNS: &[GridRecipe] = &[
    sample(&[b"#"], Item::Log, Item::Lumber, 4),
    GridRecipe {
        rows: &[b"#"],
        material: Item::BirchLog,
        output: Stack::lumber(WoodSpecies::Birch, 4),
        access: BenchAccess::Grid,
    },
    sample(&[b"#", b"#"], Item::Lumber, Item::Stick, 4),
    sample(&[b"##", b"##"], Item::Lumber, Item::CraftingTable, 1),
    sample(&[b"###", b" | ", b" | "], Item::Stone, Item::StonePick, 1),
    sample(&[b"##", b"#|", b" |"], Item::Stone, Item::StoneAxe, 1),
    sample(&[b"#", b"|", b"|"], Item::Stone, Item::StoneShovel, 1),
    sample(&[b"##", b" |", b" |"], Item::Stone, Item::Hoe, 1),
    sample(&[b"###", b"# #", b"###"], Item::Stone, Item::Furnace, 1),
    sample(&[b"###"], Item::Wheat, Item::Bread, 1),
    sample(&[b"###", b"# #"], Item::Iron, Item::WorkHelmet, 1),
    sample(&[b"# #", b"###", b"###"], Item::Iron, Item::WorkCoat, 1),
    sample(&[b"###", b"# #", b"# #"], Item::Iron, Item::WorkLeggings, 1),
    sample(&[b"# #", b"# #"], Item::Iron, Item::WorkBoots, 1),
];

struct ShapelessRecipe {
    ingredients: &'static [Ingredient],
    output: Stack,
    access: BenchAccess,
}

impl ShapelessRecipe {
    fn matches(&self, grid: &[Option<Stack>; 9], occupied: u16) -> bool {
        if self.ingredients.len() != occupied.count_ones() as usize {
            return false;
        }
        let mut remaining = occupied;
        for ingredient in self.ingredients {
            let Some(index) = grid.iter().enumerate().position(|(index, slot)| {
                remaining & (1 << index) != 0 && slot.is_some_and(|stack| ingredient.accepts(stack))
            }) else {
                return false;
            };
            remaining &= !(1 << index);
        }
        true
    }
}

const WOODEN_WATER_CUP: Ingredient = Ingredient::Any(&[Item::WaterCup, Item::BoiledWaterCup]);

const COTTON_LOOM_RECIPE: ShapelessRecipe = ShapelessRecipe {
    ingredients: &[Ingredient::One(Item::CottonThread); 2],
    output: Stack::new(Item::CottonCloth, 1),
    access: BenchAccess::Grid,
};

const WOOL_LOOM_RECIPE: ShapelessRecipe = ShapelessRecipe {
    ingredients: &[Ingredient::One(Item::WoolYarn); 2],
    output: Stack::new(Item::WoolCloth, 1),
    access: BenchAccess::Grid,
};

const CANE_PRESS_RECIPE: ShapelessRecipe = ShapelessRecipe {
    ingredients: &[Ingredient::One(Item::SugarCane), Ingredient::One(Item::Cup)],
    output: Stack::new(Item::CaneJuiceCup, 1),
    access: BenchAccess::Grid,
};
const PEANUT_PRESS_RECIPE: ShapelessRecipe = ShapelessRecipe {
    ingredients: &[
        Ingredient::Counted(Item::Peanut, 4),
        Ingredient::One(Item::Cup),
    ],
    output: Stack::new(Item::PeanutOil, 1),
    access: BenchAccess::Grid,
};

const COTTONSEED_PRESS_RECIPE: ShapelessRecipe = ShapelessRecipe {
    ingredients: &[
        Ingredient::SelectedSeeds(CropKind::Cotton, 8),
        Ingredient::One(Item::Cup),
    ],
    output: Stack::new(Item::CottonseedOil, 1),
    access: BenchAccess::Grid,
};

fn press_recipes(filtered: bool) -> &'static [&'static ShapelessRecipe] {
    if filtered {
        &[
            &CANE_PRESS_RECIPE,
            &PEANUT_PRESS_RECIPE,
            &COTTONSEED_PRESS_RECIPE,
        ]
    } else {
        &[&CANE_PRESS_RECIPE]
    }
}

fn units_per_input(output: Item, input: Item) -> u16 {
    press_recipes(true)
        .iter()
        .copied()
        .chain(T0_SHAPELESS)
        .chain(KITCHEN_RECIPES)
        .filter(|recipe| recipe.output.item == output)
        .flat_map(|recipe| recipe.ingredients)
        .find(|ingredient| ingredient.matches(input))
        .map_or(1, |ingredient| ingredient.count())
}

fn press_residue(result: Stack, filtered: bool) -> Option<Stack> {
    (filtered && result == CANE_PRESS_RECIPE.output).then_some(Stack::new(Item::CaneFiber, 1))
}

const MILLING_RECIPES: &[([Option<Item>; 3], Item, u16)] = &[
    ([Some(Item::Wheat), None, None], Item::CoarseFlour, 1),
    (
        [Some(Item::CoarseFlour), Some(Item::FlourScreen), None],
        Item::FineFlour,
        1,
    ),
    (
        [Some(Item::Soybean), Some(Item::Bowl), None],
        Item::SoySlurry,
        1,
    ),
    (
        [Some(Item::Potato), Some(Item::Bowl), None],
        Item::PotatoSlurry,
        1,
    ),
    (
        [Some(Item::GrainPotatoCrisp), None, None],
        Item::GrainPotatoFlour,
        1,
    ),
    (
        [Some(Item::CrispMixedBeans), None, None],
        Item::CookedBeanFlour,
        1,
    ),
    (
        [Some(Item::DriedVegetableMushrooms), None, None],
        Item::VegetableMushroomFlour,
        1,
    ),
    (
        [
            Some(Item::Cumin),
            Some(Item::DriedGinger),
            Some(Item::Chili),
        ],
        Item::CurryPowder,
        3,
    ),
];

const WINNOW_RECIPE: ShapelessRecipe = ShapelessRecipe {
    ingredients: &[Ingredient::One(Item::MixedSeedBatch)],
    output: Stack::seeds(SeedLine::standard(CropKind::Wheat), 1),
    access: BenchAccess::Grid,
};

const T0_SHAPELESS: &[ShapelessRecipe] = {
    use Ingredient::One;
    use Item::*;
    &[
        ShapelessRecipe {
            ingredients: &[Ingredient::Counted(RoughMasonry, 32)],
            output: Stack::new(MasonryBundle, 32),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[Ingredient::Counted(FiberPaper, 8), One(WritingStylus)],
            output: Stack::new(KitchenCookbook, 1),
            access: BenchAccess::Table,
        },
        ShapelessRecipe {
            ingredients: &[One(CeramicPot), One(RefractoryBrick)],
            output: Stack::new(KitchenFryingPan, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[Ingredient::Counted(Stick, 4), One(RefractoryBrick)],
            output: Stack::new(KitchenSkewers, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::Counted(Lumber, 4),
                Ingredient::Counted(GrassCord, 2),
            ],
            output: Stack::new(KitchenCounter, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::Counted(Lumber, 5),
                One(GrassCord),
                Ingredient::Counted(Stick, 2),
            ],
            output: Stack::new(KitchenCounterDrawer, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(FiredBrick), One(CeramicPot)],
            output: Stack::new(KitchenBoilingPot, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[Ingredient::Counted(FiredBrick, 3)],
            output: Stack::new(KitchenStove, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::Counted(FiredBrick, 4),
                Ingredient::Counted(RefractoryBrick, 2),
                One(FiredAdobe),
            ],
            output: Stack::new(KitchenOven, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::Counted(Lumber, 2),
                One(StoneKnife),
                One(GrassCord),
            ],
            output: Stack::new(KitchenPrepBoard, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(StrippedLog), One(Stick)],
            output: Stack::new(KitchenMixingBowl, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::Counted(Lumber, 2),
                Ingredient::Counted(Stick, 4),
                One(GrassCord),
            ],
            output: Stack::new(KitchenSteamer, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::Counted(Lumber, 2),
                Ingredient::Counted(Stick, 2),
            ],
            output: Stack::new(KitchenSpiceRack, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(KitchenDishRack), One(KitchenToolRack)],
            output: Stack::new(KitchenCombinedRack, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(CeramicJar), Ingredient::Counted(Lumber, 2)],
            output: Stack::new(KitchenFermenter, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::Counted(Lumber, 8),
                Ingredient::Counted(GrassCord, 2),
                One(WoodSlab),
            ],
            output: Stack::new(KitchenBrewery, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[Ingredient::Counted(Lumber, 3), One(FilterCloth)],
            output: Stack::new(KitchenTofuPress, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(Pork), One(StoneKnife)],
            output: Stack::new(RawPorkChop, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[One(RawChicken), One(StoneKnife)],
            output: Stack::new(ChickenPieces, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::TreeCutting(WoodSpecies::Oak),
                One(Stick),
                One(GrassFiber),
            ],
            output: Stack::new(WoodSpecies::Oak.sapling(), 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::TreeCutting(WoodSpecies::Birch),
                One(Stick),
                One(GrassFiber),
            ],
            output: Stack::new(WoodSpecies::Birch.sapling(), 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::TreeCutting(WoodSpecies::Spruce),
                One(Stick),
                One(GrassFiber),
            ],
            output: Stack::new(WoodSpecies::Spruce.sapling(), 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::TreeCutting(WoodSpecies::Poplar),
                One(Stick),
                One(GrassFiber),
            ],
            output: Stack::new(WoodSpecies::Poplar.sapling(), 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::TreeCutting(WoodSpecies::Apple),
                One(Stick),
                One(GrassFiber),
            ],
            output: Stack::new(WoodSpecies::Apple.sapling(), 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::TreeCutting(WoodSpecies::Acacia),
                One(Stick),
                One(GrassFiber),
            ],
            output: Stack::new(WoodSpecies::Acacia.sapling(), 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::Any(crate::content::PEELED_LOGS),
                Ingredient::Any(&[CrudeStoneTool, StoneAxe]),
            ],
            output: Stack::new(Lumber, 4),
            access: BenchAccess::Grid,
        },
        WINNOW_RECIPE,
        ShapelessRecipe {
            ingredients: &[One(GrassFiber), One(GrassFiber)],
            output: Stack::new(GrassCord, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[Ingredient::Any(&[CottonThread, WoolYarn]); 2],
            output: Stack::new(GrassCord, 2),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[One(SieveFrame), One(GrassFiber), One(GrassFiber)],
            output: Stack::new(FlourScreen, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(CottonBoll)],
            output: Stack::seeds(SeedLine::standard(CropKind::Cotton), 2),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::Any(&[SugarCane, CaneFiber]),
                One(StoneHammer),
                WOODEN_WATER_CUP,
            ],
            output: Stack::new(FiberPaper, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(Bark), One(Bark), One(StoneHammer), WOODEN_WATER_CUP],
            output: Stack::new(FiberPaper, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(Stick), One(Pebble), One(Lumber)],
            output: Stack::new(HandSpindle, 1),
            access: BenchAccess::Table,
        },
        ShapelessRecipe {
            ingredients: &[One(CottonLint), One(HandSpindle)],
            output: Stack::new(CottonThread, 1),
            access: BenchAccess::Table,
        },
        ShapelessRecipe {
            ingredients: &[One(Wool), One(HandSpindle)],
            output: Stack::new(WoolYarn, 1),
            access: BenchAccess::Table,
        },
        ShapelessRecipe {
            ingredients: &[One(WoolCloth), One(WoolCloth), One(WoolYarn)],
            output: Stack::new(WoolCoat, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(CottonCloth), One(StoneKnife)],
            output: Stack::new(FilterCloth, 1),
            access: BenchAccess::Table,
        },
        ShapelessRecipe {
            ingredients: &[One(CottonCloth), One(CottonCloth), One(CottonThread)],
            output: Stack::new(GrainSack, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                One(CottonCloth),
                One(CottonCloth),
                One(CottonCloth),
                One(CottonThread),
                One(LeatherStrip),
                One(LeatherStrip),
            ],
            output: Stack::new(CottonBackpack, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(Strawberry), One(RawSugar)],
            output: Stack::new(SugaredStrawberries, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(Stick), One(Charcoal)],
            output: Stack::new(WritingStylus, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[One(FiberPaper), One(WritingStylus)],
            output: Stack::new(PaperAndPen, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(WheatSheaf)],
            output: Stack::new(ChaffedWheat, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[One(Bark), Ingredient::Any(&[CrudeStoneTool, StoneKnife])],
            output: Stack::new(GrassFiber, 2),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                One(DryGrass),
                One(DryGrass),
                One(DryGrass),
                One(DryGrass),
                One(GrassCord),
            ],
            output: Stack::new(HayBundle, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[One(Pebble), One(Stick), One(GrassCord)],
            output: Stack::new(CrudeStoneTool, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[One(SievedClay)],
            output: Stack::new(WetJar, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[One(SievedClay), One(SievedClay), One(SievedSand)],
            output: Stack::new(WetPot, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                One(SievedClay),
                One(SievedClay),
                One(SievedClay),
                One(SievedClay),
                One(SievedSand),
            ],
            output: Stack::new(WetLargeGrainJar, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[One(Dirt), One(SievedSand), WOODEN_WATER_CUP],
            output: Stack::new(WetAdobe, 2),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[One(SievedClay), One(SievedSand)],
            output: Stack::new(WetBrick, 2),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[One(FiredBrick), One(StoneHammer)],
            output: Stack::new(CrushedCeramic, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                BRICK_CLAY[0],
                BRICK_CLAY[1],
                One(crate::brickwork::BrickKind::Common.aggregate()),
                WOODEN_WATER_CUP,
            ],
            output: crate::brickwork::BrickKind::Common.wet_batch(),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                BRICK_CLAY[0],
                BRICK_CLAY[1],
                One(crate::brickwork::BrickKind::Refractory.aggregate()),
                WOODEN_WATER_CUP,
            ],
            output: crate::brickwork::BrickKind::Refractory.wet_batch(),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                BRICK_CLAY[0],
                BRICK_CLAY[1],
                One(crate::brickwork::BrickKind::Paving.aggregate()),
                One(crate::brickwork::BrickKind::Paving.aggregate()),
                WOODEN_WATER_CUP,
            ],
            output: crate::brickwork::BrickKind::Paving.wet_batch(),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[Ingredient::RefractoryMud(4), One(SievedSand)],
            output: Stack::new(WetCupMold, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                Ingredient::RefractoryMud(4),
                One(SievedSand),
                One(SievedSand),
            ],
            output: Stack::new(WetBottleMold, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                One(CastingCrucible),
                One(SievedSand),
                One(SievedSand),
                One(PlantAsh),
                One(Quicklime),
            ],
            output: Stack::new(GlassCharge, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(FiredBrick), One(SievedClay)],
            output: Stack::new(Item::CastingCrucible, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[
                One(Item::CastingCrucible),
                One(Item::NativeCopper),
                One(Item::NativeCopper),
            ],
            output: Stack::new(Item::ChargedCrucible, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(Item::Quicklime), WOODEN_WATER_CUP],
            output: Stack::new(Item::SlakedLime, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(Item::LimeMortar), One(FiredBrick), One(FiredBrick)],
            output: Stack::new(Item::MortaredBricks, 2),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(Leather), One(Leather), One(GrassCord)],
            output: Stack::new(SeedBag, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[Ingredient::Any(&[Leather, DriedHide]), One(StoneKnife)],
            output: Stack::new(LeatherStrip, 4),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[One(PavingBrick), One(WoodenWaterPipe)],
            output: Stack::new(IrrigationBrick, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(LeatherStrip), One(LeatherStrip), One(GrassCord)],
            output: Stack::new(LeatherMesh, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                One(LeatherStrip),
                One(LeatherStrip),
                One(GrassCord),
                One(Stick),
            ],
            output: Stack::new(Waterskin, 1),
            access: BenchAccess::Grid,
        },
        ShapelessRecipe {
            ingredients: &[
                One(TannedLeather),
                One(GrassCord),
                One(Stick),
                One(StoneKnife),
            ],
            output: Stack::new(DurableWaterskin, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(Lumber), One(Lumber), One(Stick)],
            output: Stack::new(ManureTray, 1),
            access: BenchAccess::Table,
        },
        ShapelessRecipe {
            ingredients: &[One(Lumber), One(Lumber), One(Lumber), One(GrassCord)],
            output: Stack::new(TanningVat, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(FiredBrick), One(FiredBrick), One(RefractoryBrick)],
            output: Stack::new(BrickOven, 1),
            access: BenchAccess::Advanced,
        },
        ShapelessRecipe {
            ingredients: &[One(Flint), One(Pebble)],
            output: Stack::new(Igniter, 1),
            access: BenchAccess::Grid,
        },
    ]
};

const COOKING_OIL: Ingredient = Ingredient::Any(&[Item::PeanutOil, Item::RenderedAnimalOil]);
const KITCHEN_RECIPES: &[ShapelessRecipe] = &[
    ShapelessRecipe {
        ingredients: &[Ingredient::One(Item::Soybean), Ingredient::One(Item::Bean)],
        output: Stack::new(Item::MixedBeanPrep, 1),
        access: BenchAccess::Grid,
    },
    ShapelessRecipe {
        ingredients: &[Ingredient::One(Item::FineFlour), WOODEN_WATER_CUP],
        output: Stack::new(Item::WheatDough, 1),
        access: BenchAccess::Grid,
    },
    ShapelessRecipe {
        ingredients: &[
            Ingredient::One(Item::WheatDough),
            Ingredient::One(Item::Strawberry),
            Ingredient::One(Item::RawSugar),
            COOKING_OIL,
        ],
        output: Stack::new(Item::StrawberryPastryDough, 1),
        access: BenchAccess::Grid,
    },
    ShapelessRecipe {
        ingredients: &[
            Ingredient::One(Item::FineFlour),
            Ingredient::One(Item::CookedRice),
            Ingredient::One(Item::BakedPotato),
        ],
        output: Stack::new(Item::GrainPotatoDough, 1),
        access: BenchAccess::Grid,
    },
    ShapelessRecipe {
        ingredients: &[
            Ingredient::One(Item::Carrot),
            Ingredient::One(Item::Cabbage),
            Ingredient::One(Item::Tomato),
            Ingredient::One(Item::Cucumber),
            Ingredient::One(Item::Onion),
            Ingredient::One(Item::WhiteMushroom),
        ],
        output: Stack::new(Item::VegetableMushroomMix, 1),
        access: BenchAccess::Grid,
    },
    ShapelessRecipe {
        ingredients: &[
            Ingredient::One(Item::Bread),
            Ingredient::One(Item::ConcentratedFruitPaste),
        ],
        output: Stack::new(Item::JamBread, 1),
        access: BenchAccess::Grid,
    },
];

const T0_PATTERNS: &[GridRecipe] = &[
    sample(
        &[b"p ", b"p|", b" &"],
        Item::Lumber,
        Item::KitchenRollingBoard,
        1,
    )
    .advanced(),
    sample(&[b"p&p", b" | "], Item::Lumber, Item::KitchenToolRack, 1).advanced(),
    sample(
        &[b"ppp", b"| |", b"| |"],
        Item::Lumber,
        Item::KitchenAgingRack,
        1,
    )
    .advanced(),
    sample(
        &[b"ppp", b"p |", b"|||"],
        Item::Lumber,
        Item::KitchenDiningTable,
        1,
    )
    .advanced(),
    sample(&[b"ppp", b" &p"], Item::Lumber, Item::KitchenDishRack, 1).advanced(),
    sample(
        &[b"ppp", b"p|p", b"p| "],
        Item::Lumber,
        Item::KitchenCabinet,
        1,
    )
    .advanced(),
    sample(
        &[b"p&p", b"p|p", b"p& "],
        Item::Lumber,
        Item::SeedWinnower,
        1,
    )
    .advanced(),
    sample(&[b"p|p", b"& &", b"p p"], Item::Lumber, Item::WoodenLoom, 1).advanced(),
    sample(
        &[b"ppp", b" | ", b"p&p"],
        Item::Lumber,
        Item::WoodenPress,
        1,
    )
    .advanced(),
    sample(&[b"##", b"#&", b" |"], Item::Pebble, Item::StoneAxe, 1),
    sample(&[b"###", b" & ", b" | "], Item::Pebble, Item::StonePick, 1),
    sample(
        &[b" # ", b"#&#", b" | "],
        Item::Pebble,
        Item::StoneShovel,
        1,
    ),
    sample(&[b"##", b" &", b" |"], Item::Pebble, Item::Hoe, 1),
    sample(&[b"#", b"&", b"|"], Item::Pebble, Item::StoneKnife, 1),
    sample(&[b"##", b"&|"], Item::Pebble, Item::ButcherKnife, 1),
    sample(&[b"# #", b" # "], Item::Lumber, Item::WoodenBucket, 1),
    sample(&[b"# #", b"###"], Item::Lumber, Item::FeedTrough, 1),
    sample(&[b"#&#", b"###"], Item::Lumber, Item::WaterTrough, 1),
    sample(&[b"pdp"], Item::Lumber, Item::ChickenNest, 1),
    sample(&[b"pp"], Item::Lumber, Item::WoodSlab, 2),
    sample(
        &[b"p&p", b"| |", b"ppp"],
        Item::Lumber,
        Item::ButcherRack,
        1,
    ),
    sample(&[b"#%"], Item::Log, Item::StrippedLog, 1),
    sample(&[b"#%"], Item::BirchLog, Item::StrippedBirchLog, 1),
    sample(&[b"#%"], Item::SpruceLog, Item::StrippedSpruceLog, 1),
    sample(&[b"#%"], Item::PoplarLog, Item::StrippedPoplarLog, 1),
    sample(
        &[b"#p", b"p&"],
        Item::WoodenWaterPipe,
        Item::RootWaterOutlet,
        1,
    )
    .advanced(),
    sample(&[b"#%"], Item::AcaciaLog, Item::StrippedAcaciaLog, 1),
    sample(&[b"#!"], Item::StrippedLog, Item::Cup, 2),
    sample(&[b"#!"], Item::Lumber, Item::Bowl, 1),
    sample(&[b"#p"], Item::WetAdobe, Item::KilnCore, 1),
    sample(&[b"|&", b" |"], Item::Stick, Item::FireDrill, 1),
    sample(&[b"|||", b" & "], Item::Stick, Item::CookingRack, 1),
    sample(&[b"ddd", b"#d#"], Item::Lumber, Item::StrawBed, 1),
    sample(
        &[b"###", b"|&|", b"|&|"],
        Item::Lumber,
        Item::FoldingShelter,
        1,
    ),
    sample(
        &[b"ttt", b"#&#", b"p&p"],
        Item::StrippedLog,
        Item::WorkshopShelter,
        1,
    )
    .advanced(),
    sample(&[b" d ", b"r#r"], Item::FiredBrick, Item::ClayOilLamp, 1).advanced(),
    sample(&[b"#%"], Item::Lumber, Item::Stick, 2),
    sample(&[b"##", b"##"], Item::Lumber, Item::WoodenBox, 1),
    sample(
        &[b"ppp", b"# #", b"###"],
        Item::RoughMasonry,
        Item::StoneBoundChest,
        1,
    )
    .advanced(),
    sample(&[b"p&p", b" p "], Item::Lumber, Item::MealBox, 1).on_table(),
    sample(
        &[b"| |", b"ppp", b"| |"],
        Item::Lumber,
        Item::CellarShelf,
        1,
    )
    .advanced(),
    sample(
        &[b"p&p", b"p p", b"ppp"],
        Item::Lumber,
        Item::GrainCabinet,
        1,
    )
    .advanced(),
    sample(
        &[b"# ", b"& ", b"||"],
        Item::Pebble,
        Item::StoneFishingSpear,
        1,
    ),
    sample(
        &[b"ppp", b"#&#", b"p p"],
        Item::FiredBrick,
        Item::AdvancedWorkbench,
        1,
    ),
    sample(
        &[b"p|p", b"|@|", b"p|p"],
        Item::Lumber,
        Item::WoodenWaterwheel,
        1,
    )
    .advanced(),
    sample(&[b"##", b"& "], Item::Lumber, Item::CuttingBoard, 1),
    sample(&[b"p|p"], Item::Lumber, Item::ShortAxle, 1).advanced(),
    sample(
        &[b"p#p", b"p@#", b"ppp"],
        Item::ShortAxle,
        Item::WoodenElbow,
        1,
    )
    .advanced(),
    sample(
        &[b"p#p", b"#@#", b"p#p"],
        Item::ShortAxle,
        Item::WoodenSplitter,
        1,
    )
    .advanced(),
    sample(
        &[b" | ", b"#l#", b"p&p"],
        Item::ShortAxle,
        Item::WoodenClutch,
        1,
    )
    .advanced(),
    sample(&[b"p p", b" r "], Item::Lumber, Item::WoodenWheelHub, 1).advanced(),
    sample(
        &[b" p ", b"p@p", b" p "],
        Item::Lumber,
        Item::WoodenWheel,
        1,
    )
    .advanced(),
    sample(
        &[b"p p", b"ppp", b" & "],
        Item::Lumber,
        Item::WoodenCartFrame,
        1,
    )
    .advanced(),
    sample(&[b"wfw"], Item::Lumber, Item::WoodenCart, 1).advanced(),
    sample(
        &[b"plp", b"p|p", b" & "],
        Item::Lumber,
        Item::WoodenBellows,
        1,
    )
    .advanced(),
    sample(
        &[b"p@p", b"r p", b"p&p"],
        Item::Lumber,
        Item::WoodTimberMachine,
        1,
    )
    .advanced(),
    sample(&[b" r ", b"p|p", b"ppp"], Item::Lumber, Item::WaterMill, 1).advanced(),
    sample(
        &[b"p p", b"r&r", b"p p"],
        Item::Lumber,
        Item::BreedingTable,
        1,
    )
    .advanced(),
    sample(
        &[b"r r", b"p|p", b"ppp"],
        Item::Lumber,
        Item::WaterThresher,
        1,
    )
    .advanced(),
    sample(
        &[b"p p", b"p&p", b"ppp"],
        Item::Lumber,
        Item::WoodenWaterTank,
        1,
    )
    .advanced(),
    sample(&[b"p p", b"p|p"], Item::Lumber, Item::WoodenFlume, 3).advanced(),
    sample(
        &[b"ppp", b"| |", b"ppp"],
        Item::Lumber,
        Item::WoodenWaterPipe,
        6,
    )
    .advanced(),
    sample(
        &[b"p p", b"|&|", b"p p"],
        Item::Lumber,
        Item::WoodenWaterValve,
        1,
    )
    .advanced(),
    sample(
        &[b" p ", b"|&|", b" p "],
        Item::Lumber,
        Item::WoodenSprinkler,
        1,
    )
    .advanced(),
    sample(&[b"p&p", b"p p"], Item::Lumber, Item::WaterwheelBuckets, 1).advanced(),
    sample(
        &[b"ppp", b"   ", b"ppp"],
        Item::Lumber,
        Item::WideWoodenWaterPipe,
        3,
    )
    .advanced(),
    sample(
        &[b" | ", b"p&p", b" p "],
        Item::Lumber,
        Item::WoodenWaterJunction,
        1,
    )
    .advanced(),
    sample(
        &[b"p p", b"|&|", b"ppp"],
        Item::Lumber,
        Item::WoodenDamGate,
        1,
    )
    .advanced(),
    sample(&[b"rrr", b"rcr"], Item::Stone, Item::RoughMasonry, 5).on_table(),
    sample(
        &[b" # ", b"#g#", b" # "],
        Item::RoughMasonry,
        Item::DamOutlet,
        1,
    )
    .advanced(),
    sample(
        &[b" g ", b"g#g", b" & "],
        Item::Lumber,
        Item::WoodenWaterMerger,
        1,
    )
    .advanced(),
    sample(&[b"#"], Item::MasonryBundle, Item::RoughMasonry, 1),
    sample(
        &[b"##&", b"  |", b"  |"],
        Item::Pebble,
        Item::StoneScythe,
        1,
    )
    .on_table(),
    sample(
        &[b"###", b" r "],
        Item::FiredBrick,
        Item::BrickCharcoalPit,
        1,
    )
    .advanced(),
    sample(&[b"r r", b"r r", b"rrr"], Item::Stone, Item::StoneStove, 1).on_table(),
    sample(&[b"#r#"], Item::FiredBrick, Item::LargeKilnCore, 1).advanced(),
    sample(&[b"|&|", b"p p"], Item::Lumber, Item::DryingRack, 1).on_table(),
    sample(
        &[b"r#r", b"r r", b" r "],
        Item::FiredBrick,
        Item::FieldHeater,
        1,
    )
    .advanced(),
    sample(
        &[b"p p", b"ppp", b"&p&"],
        Item::Lumber,
        Item::KitchenTable,
        1,
    )
    .advanced(),
    sample(&[b"p p", b"ppp", b"& &"], Item::Lumber, Item::CompostBin, 1).on_table(),
    sample(&[b"r@r", b"p|p", b"ppp"], Item::Lumber, Item::WaterMixer, 1).advanced(),
    sample(
        &[b"p&p", b"ppp", b"p&p"],
        Item::Lumber,
        Item::FertilizerVat,
        1,
    )
    .advanced(),
    sample(&[b"##", b"#r"], Item::FiredBrick, Item::BrickDryerCore, 1).advanced(),
    sample(&[b"###", b"| |"], Item::Lumber, Item::SieveFrame, 1),
    sample(&[b"|#|", b"|#|"], Item::Lumber, Item::WoodFence, 3),
    sample(&[b"#|#", b"#|#"], Item::Lumber, Item::FenceGate, 1),
    sample(&[b" r ", b"&|&", b" | "], Item::Stone, Item::StoneHammer, 1),
    sample(&[b" #", b"#&", b"| "], Item::Pebble, Item::StoneChisel, 1),
    sample(&[b"rh"], Item::Stone, Item::Pebble, 2),
    sample(&[b"rc"], Item::Stone, Item::StoneWaymarker, 1),
    sample(&[b"#&", b" |"], Item::CopperToolTip, Item::CopperChisel, 1).advanced(),
    sample(&[b"#c"], Item::StrippedLog, Item::WoodenFlume, 1).on_table(),
    sample(&[b"r", b"c"], Item::Stone, Item::BrickMold, 1).on_table(),
];

/// Shape displayed for the Stone Age stoneworking orders at the workbench.
pub fn stoneworking_grid(output: Item) -> Option<[Option<Item>; 9]> {
    let recipe = T0_PATTERNS
        .iter()
        .find(|recipe| recipe.output.item == output)?;
    Some(
        recipe
            .grid(3)
            .cells
            .map(|ingredient| ingredient.map(|ingredient| ingredient.items()[0])),
    )
}

pub(crate) fn guide_entries(stone_age: bool) -> Vec<Entry> {
    let patterns = if stone_age {
        T0_PATTERNS
    } else {
        DEMO_PATTERNS
    };
    let mut entries = Vec::new();
    for rule in patterns {
        let edge = if rule.fits(2) { 2 } else { 3 };
        let grid = rule.grid(edge);
        let duration = stone_age.then(|| work_ticks(rule.output.item));
        let worksite = rule.access.worksite();
        let mut entry = guide::grid_entry("Crafting", grid, rule.output, worksite, duration);
        entry.method = guide::Method::Crafting;
        if stone_age && rule.output.item == Item::WorkshopShelter {
            entry.note = "棚顶三格可用木材或长秆。支架用去皮木段、木材和绳子。";
        }
        if stone_age && rule.output.item == Item::Stick {
            entry.note = "木棍继承木材的树种。工具保留并耗一点耐久。";
        }
        if rule.output.item == Item::StoneBoundChest {
            entry.note = "36 格通用收纳。上方留空开盖，拆箱时内容物掉落。";
        }
        match rule.output.item {
            Item::ShortAxle => {
                entry.note = "点侧面沿轴线延长，点轴端可接机器。蹲下点顶面立轴。整网最多 20 件和两台水轮，超过 10 件损耗 1 点。"
            }
            Item::WoodenElbow => {
                entry.note =
                    "输入端朝向安装面，空手右键切换垂直于输入的四个出口。等速换向，消耗 1 点动力。"
            }
            Item::WoodenSplitter => {
                entry.note = "同一平面四面通轴。空手右键切换分动平面，消耗 1 点动力。"
            }
            Item::WoodenClutch => {
                entry.note = "空手右键接合或断开，释放下游负载。断开时仍计入网络长度。"
            }
            _ => {}
        }
        if rule.output.item == Item::RoughMasonry && rule.material == Item::Stone {
            entry.note = "石头和圆石可以混用。石凿保留并耗一点耐久。";
        }
        entries.push(entry);
    }
    if stone_age {
        for rule in T0_SHAPELESS {
            let edge = if rule.ingredients.len() <= 4 { 2 } else { 3 };
            let mut cells = [None; 9];
            for (i, &ingredient) in rule.ingredients.iter().enumerate() {
                cells[i / edge * 3 + i % edge] = Some(ingredient);
            }
            let is_propagation = WoodSpecies::for_sapling(rule.output.item).is_some();
            let is_thresh = rule.output.item == Item::ChaffedWheat;
            let is_winnow = rule.ingredients == WINNOW_RECIPE.ingredients;
            let worksite = rule.access.worksite();
            let mut entry = guide::grid_entry(
                if is_propagation {
                    "扦插制苗"
                } else if is_thresh {
                    "手打麦捆"
                } else if is_winnow {
                    "整理旧麦种"
                } else if rule.output.item == Item::FiberPaper {
                    if rule
                        .ingredients
                        .iter()
                        .any(|ingredient| ingredient.matches(Item::Bark))
                    {
                        "用树皮抄纸"
                    } else {
                        "用甘蔗或蔗渣抄纸"
                    }
                } else if let Some(kind) = rule.output.brick_kind() {
                    match kind {
                        crate::brickwork::BrickKind::Common => "拌普通砖泥",
                        crate::brickwork::BrickKind::Refractory => "拌耐热砖泥",
                        crate::brickwork::BrickKind::Paving => "拌铺地砖泥",
                    }
                } else {
                    "Crafting"
                },
                Grid { cells, edge },
                rule.output,
                worksite,
                Some(if is_thresh {
                    HAND_THRESH_TICKS
                } else if is_winnow {
                    HAND_WINNOW_TICKS
                } else {
                    work_ticks(rule.output.item)
                }),
            );
            entry.method = guide::Method::Crafting;
            if is_thresh {
                let [_, seeds, straw] = Stack::new(Item::WheatSheaf, 1).thresh_sheaf().unwrap();
                entry.parts.extend(
                    [seeds, straw].map(|stack| {
                        guide::Part::one(guide::Role::Product, stack.item, stack.count)
                    }),
                );
            }
            if is_thresh {
                entry.mark_sheaf_outputs();
            }
            entry.note = if is_winnow {
                "旧带糠种批可以逐份整理成可播种的原品系麦种。"
            } else if rule.output.item == Item::FiberPaper {
                if entry.required_research() == Some(crate::research::Project::BarkPaper) {
                    "用树皮打浆抄纸。石锤保留并耗一点耐久，空杯留在原格。"
                } else {
                    "甘蔗和蔗渣都可打浆抄纸。石锤保留并耗一点耐久，空杯留在原格。"
                }
            } else if rule.output.item == Item::GrassCord {
                if entry.uses(Item::GrassFiber) {
                    "两份草纤维编成一根绳子。"
                } else {
                    "棉线和羊毛线可以混用。织布请用木织机。"
                }
            } else if matches!(rule.output.item, Item::CottonThread | Item::WoolYarn) {
                "手纺锭保留并耗一点耐久。"
            } else if rule.output.item == Item::WoolCoat {
                "穿到胸部装备位后，体感温度提高 4°C。"
            } else if rule.output.item == Item::DurableWaterskin {
                "这个水袋可装八杯水。小石刀保留并耗一点耐久。"
            } else if rule.output.item == Item::FilterCloth {
                "持滤布右键装到空闲木榨。蹲下空手右键取回。"
            } else if matches!(rule.output.item, Item::WetCupMold | Item::WetBottleMold) {
                "一副四腔。只收耐热砖泥，细砂形成内芯。整副晾干或送入低温烘干炉。"
            } else if rule.output.item == Item::GlassCharge {
                "大陶窑灌注用。另备一副干模或成模，取完器皿返还空坩埚。"
            } else if rule.output.item == Item::WetBrick {
                "手捏的砖湿坯可直接落地阴干。每格四块，干后用定型小窑烧成普通砖。"
            } else if rule.output.item == Item::WetAdobe {
                "搭小窑用的土坯。要烧普通砖，另用筛净黏土和细砂捏砖湿坯。"
            } else if rule.output.item == Item::CrushedCeramic {
                "石锤耗一点耐久。熟陶料可在高级工作台拌成耐热砖泥，装模阴干后用小窑烧成高温砖。"
            } else if rule.output.item == Item::Lumber {
                "木段和工具可放在任意两个格子。木材继承树种，工具保留并耗一点耐久。"
            } else if let Some(kind) = rule.output.brick_kind() {
                match kind {
                    crate::brickwork::BrickKind::Common => {
                        "四份填满一副石模，干后脱模。普通干坯用小窑或大陶窑烧成普通砖。空杯返还。"
                    }
                    crate::brickwork::BrickKind::Refractory => {
                        "石锤敲碎烧成砖得熟陶料。四份耐热砖泥装模阴干，耐热干坯可在小窑或大陶窑烧成高温砖。空杯返还。"
                    }
                    crate::brickwork::BrickKind::Paving => {
                        "石子作骨料。四份铺地砖泥装模阴干，脱模后用大陶窑烧成铺地砖。空杯返还。"
                    }
                }
            } else if is_thresh {
                "每次手打一捆。按麦捆记录领取带糠麦粮、同品系可播麦种和一份长秆。"
            } else if rule
                .output
                .seed_line()
                .is_some_and(|line| line.crop == CropKind::Cotton)
            {
                "棉铃可放在任意合成格。棉籽保留品系，和棉絮一起领出。"
            } else {
                "材料可放在任意合成格。"
            };
            entries.push(entry);
        }
        for (rule, station, title, note) in [
            (
                &COTTON_LOOM_RECIPE,
                Item::WoodenLoom,
                "织棉布",
                "将两股棉线分开放入木织机的两格。",
            ),
            (
                &WOOL_LOOM_RECIPE,
                Item::WoodenLoom,
                "织羊毛布",
                "将两股羊毛线分开放入木织机的两格。",
            ),
            (
                &CANE_PRESS_RECIPE,
                Item::WoodenPress,
                "榨甘蔗汁",
                "甘蔗和空杯分开放。装滤布后，同一批还可领取蔗渣。",
            ),
            (
                &PEANUT_PRESS_RECIPE,
                Item::WoodenPress,
                "压花生油",
                "先安装滤布，再把花生叠在一格，空杯放另一格。取油时一并领取油饼，滤布留在木榨。",
            ),
            (
                &COTTONSEED_PRESS_RECIPE,
                Item::WoodenPress,
                "压棉籽油",
                "先安装滤布，再把同品系的棉籽叠在一格，空杯放另一格。给陶油灯添油时收回空杯。",
            ),
        ] {
            let mut cells = [None; 9];
            for (cell, ingredient) in cells.iter_mut().zip(rule.ingredients) {
                *cell = Some(*ingredient);
            }
            let mut entry = guide::grid_entry(
                title,
                Grid { cells, edge: 2 },
                rule.output,
                Some(station),
                Some(work_ticks(rule.output.item)),
            );
            if matches!(rule.output.item, Item::PeanutOil | Item::CottonseedOil) {
                entry
                    .parts
                    .push(guide::Part::one(guide::Role::Tool, Item::FilterCloth, 1));
            }
            entry.note = note;
            entries.push(entry);
        }
        for (input, output, count) in MILLING_RECIPES {
            let mut cells = [None; 9];
            for (cell, ingredient) in cells.iter_mut().zip(input) {
                *cell = ingredient.map(Ingredient::One);
            }
            let (title, note) = match output {
                Item::CurryPowder => ("磨咖喱粉", "孜然、干姜和辣椒依次放入三格。"),
                Item::FineFlour => (
                    "筛粗麦粉",
                    "粗麦粉放左格，磨坊筛框放右格。细麦粉和麦麸一起领出，每批耗一点筛框耐久。",
                ),
                Item::SoySlurry | Item::PotatoSlurry => (
                    "水力湿磨",
                    "原料放左格，空碗放右格。水力石磨经传动轴供力，从背面接清水。浆和湿渣一起领出。",
                ),
                Item::GrainPotatoFlour | Item::CookedBeanFlour | Item::VegetableMushroomFlour => (
                    "干磨熟料",
                    "把对应熟料放左格，水力石磨经传动轴带动。额定动力下磨一份需 6 秒。",
                ),
                _ => (
                    "Watermill wheat",
                    "把传动轴接到水力石磨的轴端，水轮转动时磨麦。",
                ),
            };
            let mut entry = guide::grid_entry(
                title,
                Grid {
                    cells,
                    edge: if input[2].is_some() { 3 } else { 2 },
                },
                Stack::new(*output, *count),
                Some(Item::WaterMill),
                Some(work_ticks(*output)),
            );
            entry.note = note;
            entries.push(entry);
        }
        use guide::{Method::Processing, Part, Role::*};
        let mut cells = [None; 9];
        cells[0] = Some(Ingredient::One(Item::ChaffedWheat));
        let mut winnow = guide::grid_entry(
            "水力风选麦粮",
            Grid { cells, edge: 1 },
            crate::sieve::CLEAN_WHEAT,
            Some(Item::SeedWinnower),
            Some(POWERED_WINNOW_TICKS),
        );
        winnow.parts.extend([
            Part::one(Product, Item::WheatChaff, 1),
            Part::one(Station, Item::WoodenWaterwheel, 1),
            Part::one(Station, Item::ShortAxle, 1),
        ]);
        winnow.note = "用传动轴连接转动的木水轮和风选机。每份带糠麦粮可领一份净麦粒和一份麦秕壳。";
        entries.push(winnow);

        let mut filtered = Entry::from_rule(
            Processing,
            "用滤布榨甘蔗",
            "workbench.rs",
            vec![
                Part::one(Station, Item::WoodenPress, 1),
                Part::one(Tool, Item::FilterCloth, 1),
                Part::one(Input, Item::SugarCane, 1),
                Part::one(Input, Item::Cup, 1),
                Part::one(Product, Item::CaneJuiceCup, 1),
                Part::one(Product, Item::CaneFiber, 1),
            ],
        );
        filtered.note = "先给空闲木榨装滤布，再放甘蔗和空杯。蔗汁和蔗渣一起领出。滤布可拆回再用。";
        filtered.ticks = Some(work_ticks(Item::CaneJuiceCup));
        entries.push(filtered);
        let mut cells = [None; 9];
        cells[0] = Some(Ingredient::One(Item::WheatSheaf));
        let [grain, seeds, straw] = Stack::new(Item::WheatSheaf, 1).thresh_sheaf().unwrap();
        let mut thresh = guide::grid_entry(
            "水力脱粒",
            Grid { cells, edge: 1 },
            grain,
            Some(Item::WaterThresher),
            Some(POWERED_THRESH_TICKS),
        );
        thresh.parts.extend(
            [seeds, straw]
                .map(|stack| guide::Part::one(guide::Role::Product, stack.item, stack.count)),
        );
        thresh.parts.extend(
            [Item::WoodenWaterwheel, Item::ShortAxle]
                .map(|item| guide::Part::one(guide::Role::Station, item, 1)),
        );
        thresh.note =
            "用传动轴把水力脱粒机接到转动的木水轮，再投入带穗麦捆。停轮暂停，恢复后接着加工。";
        thresh.mark_sheaf_outputs();
        entries.push(thresh);
        for order in TimberOrder::ALL {
            for logs in [crate::content::RAW_LOGS, crate::content::PEELED_LOGS] {
                let (output, bark) = order.product(Stack::new(logs[0], 1)).unwrap();
                let mut cells = [None; 9];
                cells[0] = Some(Ingredient::Any(logs));
                let mut entry = guide::grid_entry(
                    "水力木料加工",
                    Grid { cells, edge: 1 },
                    output,
                    Some(Item::WoodTimberMachine),
                    Some(order.ticks()),
                );
                entry.parts.extend([
                    guide::Part::one(guide::Role::Station, Item::WoodenWaterwheel, 1),
                    guide::Part::one(guide::Role::Station, Item::ShortAxle, 1),
                ]);
                if let Some(bark) = bark {
                    entry.parts.push(guide::Part::one(
                        guide::Role::Product,
                        bark.item,
                        bark.count,
                    ));
                }
                entry.note = "投入整段原木，点击要加工的木材、木棍或木渠。断力时保留进度。";
                entries.push(entry);
            }
        }
        for rule in KITCHEN_RECIPES {
            let mut cells = [None; 9];
            for (i, &ingredient) in rule.ingredients.iter().enumerate() {
                cells[i / 2 * 3 + i % 2] = Some(ingredient);
            }
            let title = match rule.output.item {
                Item::WheatDough => "揉小麦面团",
                Item::StrawberryPastryDough => "做草莓点心坯",
                Item::GrainPotatoDough => "调谷薯薄饼坯",
                Item::VegetableMushroomMix => "切配蔬菌拼料",
                Item::JamBread => "给面包抹果膏",
                Item::MixedBeanPrep => "配双豆烘料",
                _ => rule.output.item.label(),
            };
            let mut entry = guide::grid_entry(
                title,
                Grid {
                    cells,
                    edge: if rule.ingredients.len() > 4 { 3 } else { 2 },
                },
                rule.output,
                Some(Item::KitchenTable),
                Some(work_ticks(rule.output.item)),
            );
            entry.method = guide::Method::Processing;
            entry.note = match rule.output.item {
                Item::WheatDough => "空杯留在原格。小麦面团可放进砖烤炉烘烤。",
                Item::StrawberryPastryDough => "空杯留在原格。草莓点心坯可放进砖烤炉烘烤。",
                Item::GrainPotatoDough => "白饭碗留在原格，薄饼坯送砖炉。",
                Item::VegetableMushroomMix => "六种蔬菌一次切配，拼料可烘干。",
                Item::JamBread => "",
                Item::MixedBeanPrep => "大豆和菜豆拌匀，直接送进砖炉烘烤。",
                _ => "",
            };
            if recipe_byproduct(rule.output) != Some(Item::Cup) {
                for container in [Item::Cup, Item::Bowl] {
                    let count = rule
                        .ingredients
                        .iter()
                        .filter(|&&ingredient| {
                            matches!(ingredient, Ingredient::One(input)
                            if returned_container(rule.output.item, input) == Some(container))
                        })
                        .count();
                    if count != 0 {
                        entry.parts.push(guide::Part::one(
                            guide::Role::Returned,
                            container,
                            count as u16,
                        ));
                    }
                }
            }
            entries.push(entry);
        }
    }
    for (index, entry) in entries.iter_mut().enumerate() {
        if entry.grid.is_some_and(|grid| {
            grid.cells
                .iter()
                .flatten()
                .all(|ingredient| !matches!(ingredient, Ingredient::SelectedSeeds(..)))
        }) {
            entry.transfer = Some(index);
        }
    }
    entries
}

impl CraftingInventory {
    pub fn is_stone_age(&self) -> bool {
        self.stone_age
    }

    pub(crate) fn set_research_mask(&mut self, mask: Option<u16>) {
        self.research_mask = mask;
    }

    pub fn research_mask(&self) -> Option<u16> {
        self.research_mask
    }

    pub(crate) fn begin_stone_age(&mut self) {
        self.stone_age = true;
    }

    pub fn grid(&self) -> &[Option<Stack>; 9] {
        &self.grid
    }

    pub fn bench_preview(&self, station: CraftingStation) -> Option<(u16, u16)> {
        if !self.stone_age {
            return None;
        }
        let result = self.result(station)?;
        let ticks = match station {
            CraftingStation::TimberMachine(_) => self.timber_order.ticks(),
            CraftingStation::WaterThresher(_) => POWERED_THRESH_TICKS,
            CraftingStation::SeedWinnower(_) => POWERED_WINNOW_TICKS,
            _ if self.winnow_result().is_some() => HAND_WINNOW_TICKS,
            _ if self.thresh_product().is_some() => HAND_THRESH_TICKS,
            _ => work_ticks(result.item),
        };
        Some((self.batch_count(station, result), ticks))
    }

    fn batch_count(&self, station: CraftingStation, result: Stack) -> u16 {
        if station.has_crafting_grid()
            && (self.thresh_product().is_some() || self.winnow_result().is_some())
        {
            return 1;
        }
        self.grid
            .iter()
            .flatten()
            .map(|stack| {
                if self.stone_age && keeps_tool(result.item, stack.item) {
                    stack.remaining_durability().unwrap_or(0)
                } else {
                    stack.count / units_per_input(result.item, stack.item)
                }
            })
            .min()
            .unwrap_or(0)
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.cursor
    }

    pub fn equipment(&self) -> &[Option<Stack>; 4] {
        &self.equipment
    }
    pub fn backpack(&self) -> Option<Stack> {
        self.backpack
    }

    pub(crate) fn backpack_mut(&mut self) -> Option<&mut Stack> {
        self.backpack.as_mut()
    }

    pub fn offhand(&self) -> Option<Stack> {
        self.offhand
    }

    pub(crate) fn offhand_mut(&mut self) -> &mut Option<Stack> {
        &mut self.offhand
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.cursor.is_none()
            && self.grid.iter().all(Option::is_none)
            && self.equipment.iter().all(Option::is_none)
            && self.backpack.is_none()
            && self.offhand.is_none()
    }

    pub(crate) fn is_default(&self) -> bool {
        !self.stone_age && self.is_empty()
    }

    pub(crate) fn select_timber_order(&mut self, station: CraftingStation, item: Item) -> bool {
        if matches!(station, CraftingStation::TimberMachine(_))
            && let Some(order) = TimberOrder::for_product(item)
        {
            self.timber_order = order;
            return true;
        }
        false
    }

    pub fn timber_output(&self) -> Item {
        self.timber_order.output_item()
    }

    pub(crate) fn valid(&self) -> bool {
        self.grid
            .iter()
            .copied()
            .chain([self.cursor, self.offhand])
            .flatten()
            .all(Stack::valid)
            && self
                .backpack
                .is_none_or(|stack| stack.valid() && stack.item == Item::CottonBackpack)
            && self.equipment.iter().enumerate().all(|(i, entry)| {
                entry.is_none_or(|s| s.valid() && s.item.equipment_slot() == Some(i))
            })
    }

    pub(crate) fn take_inputs(&mut self) -> impl Iterator<Item = Stack> + use<> {
        [self.cursor.take()]
            .into_iter()
            .chain(std::mem::take(&mut self.grid))
            .flatten()
    }

    pub(crate) fn rot_food(&mut self, food: &FoodBook) -> Vec<Stack> {
        self.grid
            .iter_mut()
            .chain([&mut self.cursor, &mut self.offhand])
            .flat_map(|slot| food.rot_slot(slot).into_iter().flatten())
            .collect()
    }

    pub(crate) fn food_stacks(&self) -> impl Iterator<Item = Stack> + '_ {
        self.grid
            .iter()
            .chain(&self.equipment)
            .chain([&self.cursor, &self.offhand])
            .flatten()
            .copied()
    }

    pub(crate) fn freshness_valid(&self, food: &FoodBook) -> bool {
        self.food_stacks().all(|stack| food.valid(stack))
    }

    pub(crate) fn take_all(&mut self) -> impl Iterator<Item = Stack> + use<> {
        let stored = std::mem::take(self);
        self.stone_age = stored.stone_age;
        [stored.cursor, stored.offhand, stored.backpack]
            .into_iter()
            .chain(stored.grid)
            .chain(stored.equipment)
            .flatten()
    }

    fn parent_lines(&self) -> Option<[SeedLine; 2]> {
        if !self.stone_age || self.grid[2..].iter().any(Option::is_some) {
            return None;
        }
        Some([self.grid[0]?.seed_line()?, self.grid[1]?.seed_line()?])
    }

    fn timber_product(&self) -> Option<(Stack, Option<Stack>)> {
        if !self.stone_age || self.grid[1..].iter().any(Option::is_some) {
            return None;
        }
        self.timber_order.product(self.grid[0]?)
    }

    fn thresh_product(&self) -> Option<[Stack; 3]> {
        let mut input = self.grid.iter().flatten();
        let stack = input.next()?;
        if input.next().is_some() {
            return None;
        }
        stack.thresh_sheaf()
    }

    fn grain_cleaning_result(&self) -> Option<Stack> {
        let mut inputs = self.grid.iter().flatten();
        (self.stone_age && inputs.next()?.item == Item::ChaffedWheat && inputs.next().is_none())
            .then_some(crate::sieve::CLEAN_WHEAT)
    }

    fn winnow_result(&self) -> Option<Stack> {
        let mut inputs = self.grid.iter().flatten();
        let mixed = inputs
            .next()
            .filter(|stack| stack.item == Item::MixedSeedBatch)?;
        if !self.stone_age || inputs.next().is_some() {
            return None;
        }
        Some(Stack::seeds(mixed.produce_line()?, 1))
    }

    pub fn result(&self, station: CraftingStation) -> Option<Stack> {
        if matches!(station, CraftingStation::BreedingTable(_)) {
            if self.research_mask.is_some() {
                return None;
            }
            let [first, second] = self.parent_lines()?;
            return first.cross(second).map(|line| Stack::seeds(line, 1));
        }
        if matches!(station, CraftingStation::TimberMachine(_)) {
            return self.timber_product().map(|(wood, _)| wood);
        }
        if matches!(
            station,
            CraftingStation::FarmTable(_) | CraftingStation::Mortar(_)
        ) {
            return None;
        }
        if matches!(station, CraftingStation::SeedWinnower(_)) {
            self.grid[0]?;
            return self.grain_cleaning_result();
        }
        if matches!(station, CraftingStation::WaterThresher(_)) {
            if !self.stone_age || self.grid[0].is_none() {
                return None;
            }
            return self.thresh_product().map(|[grain, ..]| grain);
        }
        if matches!(station, CraftingStation::WaterMill(_)) {
            if !self.stone_age || self.grid[3..].iter().any(Option::is_some) {
                return None;
            }
            let input =
                [self.grid[0], self.grid[1], self.grid[2]].map(|slot| slot.map(|stack| stack.item));
            return MILLING_RECIPES
                .iter()
                .find_map(|&(pattern, output, count)| {
                    (input == pattern).then_some(Stack::new(output, count))
                });
        }
        if matches!(station, CraftingStation::Kitchen(_)) {
            let occupied = self.grid.iter().enumerate().fold(0, |mask, (index, slot)| {
                mask | (u16::from(slot.is_some()) << index)
            });
            return self
                .stone_age
                .then(|| {
                    KITCHEN_RECIPES
                        .iter()
                        .find(|recipe| recipe.matches(&self.grid, occupied))
                        .and_then(|recipe| self.inherited_result(recipe.output))
                })
                .flatten();
        }
        let mut occupied = 0;
        let mut min = [3; 2];
        let mut max = [0; 2];
        for (i, _) in self
            .grid
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.is_some())
        {
            if !station.has_grid_slot(i) {
                return None;
            }
            occupied |= 1 << i;
            for (axis, coordinate) in [i % 3, i / 3].into_iter().enumerate() {
                min[axis] = min[axis].min(coordinate);
                max[axis] = max[axis].max(coordinate);
            }
        }
        if min[0] == 3 {
            return None;
        }
        let machine_rules: Option<&[&ShapelessRecipe]> = match station {
            CraftingStation::Loom(_) => Some(&[&COTTON_LOOM_RECIPE, &WOOL_LOOM_RECIPE]),
            CraftingStation::WoodenPress(_, filtered) => Some(press_recipes(filtered)),
            _ => None,
        };
        if let Some(recipes) = machine_rules {
            return recipes
                .iter()
                .find(|recipe| self.stone_age && recipe.matches(&self.grid, occupied))
                .map(|recipe| recipe.output);
        }
        let width = max[0] - min[0] + 1;
        let height = max[1] - min[1] + 1;
        let patterns = if self.stone_age {
            T0_PATTERNS
        } else {
            DEMO_PATTERNS
        };
        let shaped = patterns
            .iter()
            .find(|recipe| {
                station.allows_bench_recipe(recipe.access)
                    && recipe.rows.len() == height
                    && recipe.rows[0].len() == width
                    && [false, true].into_iter().any(|mirror| {
                        recipe.rows.iter().enumerate().all(|(y, row)| {
                            row.iter().enumerate().all(|(x, symbol)| {
                                let gx = if mirror { width - 1 - x } else { x };
                                let item = self.grid[(min[1] + y) * 3 + min[0] + gx]
                                    .map(|stack| stack.item);
                                match recipe.ingredient(*symbol) {
                                    Some(ingredient) => {
                                        item.is_some_and(|item| ingredient.matches(item))
                                    }
                                    None => item.is_none(),
                                }
                            })
                        })
                    })
            })
            .map(|recipe| recipe.output);
        if !self.stone_age {
            return shaped;
        }
        let output = shaped.or_else(|| {
            T0_SHAPELESS
                .iter()
                .find(|recipe| {
                    station.allows_bench_recipe(recipe.access)
                        && recipe.matches(&self.grid, occupied)
                })
                .map(|recipe| recipe.output)
        })?;
        let bark = self
            .grid
            .iter()
            .flatten()
            .any(|stack| stack.item == Item::Bark);
        if crate::research::Project::for_recipe(output.item, bark)
            .is_some_and(|project| !crate::research::available(self.research_mask, project))
        {
            return None;
        }
        self.inherited_result(output)
    }

    fn inherited_result(&self, output: Stack) -> Option<Stack> {
        let mut inputs = self.grid.iter().flatten();
        match output.item {
            Item::HomestyleMeal => {
                // One ingredient per occupied cell, even for a queued batch of meals.
                let mut nutrients = [0u8; 4];
                for serving in inputs.filter_map(|stack| stack.meal()) {
                    for (sum, amount) in nutrients.iter_mut().zip(serving.nutrients) {
                        *sum = (*sum + amount).min(20);
                    }
                }
                Some(output.with_meal_nutrients(nutrients))
            }
            Item::ChaffedWheat => self
                .thresh_product()
                .map(|[grain, ..]| grain)
                .or(Some(output)),
            Item::Seeds if self.winnow_result().is_some() => self.winnow_result(),
            Item::Seeds
                if output
                    .seed_line()
                    .is_some_and(|line| line.crop == CropKind::Cotton) =>
            {
                let line = inputs
                    .find(|stack| stack.item == Item::CottonBoll)?
                    .produce_line()?;
                Some(Stack::seeds(line, output.count))
            }
            Item::Lumber => {
                let source = inputs
                    .find(|stack| stack.item.is_peeled_log())?
                    .wood_species()?;
                Some(Stack::lumber(source, output.count))
            }
            Item::Stick => {
                let source = inputs
                    .find(|stack| stack.item == Item::Lumber)?
                    .wood_species()?;
                Some(output.with_wood_species(source))
            }
            item if item.has_wooden_handle() => {
                let handle = inputs
                    .filter(|stack| stack.item == Item::Stick)
                    .filter_map(|stack| stack.wood_species())
                    .min_by_key(|species| species.properties().handle_durability);
                Some(handle.map_or(output, |species| output.with_wood_species(species)))
            }
            _ => Some(output),
        }
    }

    fn container_index(station: CraftingStation, slot: InventorySlot) -> Option<usize> {
        match slot {
            InventorySlot::Container(i) if i < station.container_slots() => Some(i),
            _ => None,
        }
    }

    pub(crate) fn stack_at(
        &self,
        bag: &Inventory,
        container: Option<&[Option<Stack>]>,
        station: CraftingStation,
        slot: InventorySlot,
    ) -> Option<Stack> {
        match slot {
            InventorySlot::Bag(i) => bag.held(i),
            InventorySlot::Grid(i) if station.has_grid_slot(i) => {
                self.grid.get(i).copied().flatten()
            }
            InventorySlot::Offhand if station == CraftingStation::Player => self.offhand,
            InventorySlot::Backpack if station == CraftingStation::Player => self.backpack,
            InventorySlot::Equipment(i) if station == CraftingStation::Player => {
                self.equipment.get(i).copied().flatten()
            }
            _ => Self::container_index(station, slot)
                .and_then(|i| container?.get(i).copied().flatten()),
        }
    }

    fn slot_targets(station: CraftingStation) -> impl Iterator<Item = InventorySlot> {
        let personal = station == CraftingStation::Player;
        (0..9)
            .filter(move |&i| station.has_grid_slot(i))
            .map(InventorySlot::Grid)
            .chain((0..station.container_slots()).map(InventorySlot::Container))
            .chain(
                (9..crate::content::BAG_SIZE)
                    .chain(0..9)
                    .map(InventorySlot::Bag),
            )
            .chain((0..if personal { 4 } else { 0 }).map(InventorySlot::Equipment))
            .chain(personal.then_some(InventorySlot::Offhand))
            .chain(personal.then_some(InventorySlot::Backpack))
    }

    pub(crate) fn drag_preview(
        &self,
        bag: &Inventory,
        container: Option<&[Option<Stack>]>,
        station: CraftingStation,
        action: SlotAction,
    ) -> Option<DragPreview> {
        Self::with_container_rules(station, 0, |rules| {
            self.drag_preview_with_rules(bag, container, station, action, rules)
        })
    }

    pub(crate) fn drag_preview_with_rules(
        &self,
        bag: &Inventory,
        container: Option<&[Option<Stack>]>,
        station: CraftingStation,
        action: SlotAction,
        rules: &ContainerRules<'_>,
    ) -> Option<DragPreview> {
        let SlotAction::Drag {
            bag: bag_mask,
            grid,
            container: container_mask,
            one_each,
        } = action
        else {
            return None;
        };
        let mut held = self.cursor?;
        let mut targets = Vec::new();
        for slot in Self::slot_targets(station) {
            let chosen = match slot {
                InventorySlot::Bag(i) => bag_mask & (1 << i) != 0,
                InventorySlot::Grid(i) => grid & (1 << i) != 0,
                InventorySlot::Container(i) => {
                    container.is_some_and(|slots| {
                        i < slots.len()
                            && (!matches!(station, CraftingStation::GrainSack(_))
                                || crate::grain_sack::accepts_batch(slots, held.item))
                    }) && container_mask & (1 << i) != 0
                }
                _ => false,
            };
            if chosen {
                let entry = self.stack_at(bag, container, station, slot);
                let capacity = match slot {
                    InventorySlot::Container(i) => rules.capacity(i, held, false).ok(),
                    _ => Some(station.slot_capacity(slot, held)),
                };
                if let Some(capacity) = capacity.filter(|&limit| accepts(entry, held, limit)) {
                    targets.push((slot, entry, capacity));
                }
            }
        }
        targets.truncate(usize::from(held.count));
        if targets.is_empty() {
            return None;
        }
        let share = if one_each {
            1
        } else {
            held.count / targets.len() as u16
        };
        let slots = targets
            .into_iter()
            .map(|(slot, mut target, capacity)| {
                let existing = target.map_or(0, |stack| stack.count);
                let added = share.min(capacity - existing);
                target = Some(target.unwrap_or(held).with_count(existing + added));
                held = held.food_suffix(added);
                (slot, target.expect("drag into a compatible slot"), added)
            })
            .collect();
        Some(DragPreview {
            slots,
            cursor: (held.count != 0).then_some(held),
        })
    }

    fn fill_recipe(
        &mut self,
        bag: &mut Inventory,
        station: CraftingStation,
        recipe: usize,
    ) -> Result<(), &'static str> {
        let entries = guide_entries(self.stone_age);
        let entry = entries
            .get(recipe)
            .filter(|entry| entry.transfer_for(station) == Some(recipe))
            .ok_or("这个工位无法填充该配方")?;
        if entry
            .required_research()
            .is_some_and(|project| !crate::research::available(self.research_mask, project))
        {
            return Err("请先在农作台完成对应研究");
        }
        let mut failure = "背包材料不足";
        for (index, candidate) in std::iter::once((recipe, entry)).chain(
            entries
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != recipe),
        ) {
            if candidate.transfer_for(station) != Some(index)
                || candidate
                    .required_research()
                    .is_some_and(|project| !crate::research::available(self.research_mask, project))
                || !(index == recipe || entry.shares_grid_family(candidate))
            {
                continue;
            }
            match self.try_fill_recipe(bag, station, candidate) {
                Ok(()) => return Ok(()),
                Err(error) if error != "背包材料不足" => failure = error,
                Err(_) => {}
            }
        }
        Err(failure)
    }

    fn try_fill_recipe(
        &mut self,
        bag: &mut Inventory,
        station: CraftingStation,
        entry: &Entry,
    ) -> Result<(), &'static str> {
        let grid = entry.grid.expect("transferable recipe has a grid");
        let output = entry
            .parts
            .iter()
            .find(|part| part.role == guide::Role::Product)
            .expect("grid recipe has a product");
        let grid_len = self.grid.len();
        let mut available: Vec<_> = self
            .grid
            .into_iter()
            .chain(bag.slots().iter().copied())
            .collect();
        // Counted ingredients may reserve more units than the number of grid cells.
        let needed: u16 = grid.cells.iter().flatten().map(|i| i.count()).sum();
        let units: Vec<_> = available
            .iter()
            .enumerate()
            .flat_map(|(source, stack)| {
                stack.iter().flat_map(move |stack| {
                    (0..stack.count.min(needed)).map(move |_| (source, *stack))
                })
            })
            .collect();
        let mut assigned = vec![None; units.len()];
        for (cell, ingredient) in grid.cells.iter().enumerate() {
            let Some(ingredient) = ingredient else {
                continue;
            };
            for _ in 0..ingredient.count() {
                if !match_recipe_cell(
                    cell,
                    &grid,
                    &units,
                    &mut assigned,
                    &mut vec![false; units.len()],
                ) {
                    return Err("背包材料不足");
                }
            }
        }

        let mut trial = self.clone();
        let mut next_bag = bag.clone();
        trial.grid.fill(None);
        if matches!(station, CraftingStation::TimberMachine(_))
            && let [item] = output.items.as_slice()
            && let Some(order) = TimberOrder::for_product(*item)
        {
            trial.timber_order = order;
        }
        for ((source, _), target) in units.into_iter().zip(assigned) {
            if let Some(cell) = target {
                let stack = available[source].expect("matching reserves existing units");
                if next_bag.food.deposit_into(
                    std::slice::from_mut(&mut trial.grid[cell]),
                    stack.single(),
                    Storage::Carried,
                ) != 0
                {
                    return Err("同格原料需要可合并的物品");
                }
                Stack::take_from(&mut available[source], 1);
            }
        }

        for (index, stack) in available[grid_len..].iter().copied().enumerate() {
            *next_bag
                .slot_mut(index)
                .expect("inventory layout is unchanged") = stack;
        }
        for (cell, stack) in available[..grid_len].iter().copied().enumerate() {
            let Some(stack) = stack else { continue };
            let excess = if trial.grid[cell].is_some_and(|selected| selected.can_merge(stack)) {
                next_bag.food.deposit_into(
                    std::slice::from_mut(&mut trial.grid[cell]),
                    stack,
                    Storage::Carried,
                )
            } else {
                stack.count
            };
            if excess != 0 && next_bag.deposit(stack.food_suffix(stack.count - excess)) != 0 {
                return Err("背包没有空间退回原格材料");
            }
        }
        if !trial.result(station).is_some_and(|result| {
            output.items == [result.item]
                && (output.count == result.count
                    || trial
                        .thresh_product()
                        .is_some_and(|[grain, ..]| grain == result))
        }) {
            return Err("所选材料无法组成该配方");
        }
        *self = trial;
        *bag = next_bag;
        Ok(())
    }

    pub(crate) fn apply(
        &mut self,
        bag: &mut Inventory,
        container: Option<&mut [Option<Stack>]>,
        station: CraftingStation,
        action: SlotAction,
    ) -> Result<(), &'static str> {
        self.apply_at(bag, container, station, action, Storage::Carried)
    }

    pub(crate) fn with_container_rules<R>(
        station: CraftingStation,
        reserved: u64,
        run: impl FnOnce(&ContainerRules<'_>) -> R,
    ) -> R {
        let furnace = matches!(station, CraftingStation::Furnace(_));
        run(&ContainerRules {
            output: &|index| furnace && index == 2,
            take: &|_| Ok(()),
            put: &|index, stack, _| {
                if reserved & (1u64 << index) != 0 {
                    return Err("此格存有厨房半成品");
                }
                if !station.accepts_storage(stack.item) {
                    return Err(station.storage_rejection());
                }
                Ok(station.slot_capacity(InventorySlot::Container(index), stack))
            },
        })
    }

    pub(crate) fn apply_at(
        &mut self,
        bag: &mut Inventory,
        container: Option<&mut [Option<Stack>]>,
        station: CraftingStation,
        action: SlotAction,
        storage: Storage,
    ) -> Result<(), &'static str> {
        Self::with_container_rules(station, 0, |rules| {
            self.apply_with_rules(bag, container, station, action, storage, rules)
        })
    }

    pub(crate) fn apply_with_rules(
        &mut self,
        bag: &mut Inventory,
        mut container: Option<&mut [Option<Stack>]>,
        station: CraftingStation,
        action: SlotAction,
        storage: Storage,
        rules: &ContainerRules<'_>,
    ) -> Result<(), &'static str> {
        if matches!(
            station,
            CraftingStation::ChefStorage(_, crate::kitchen::Fixture::SpiceRack)
        ) && let SlotAction::Click(InventorySlot::Container(i), false) = action
            && let Some(cell) = container.as_deref_mut().and_then(|slots| slots.get_mut(i))
            && crate::glass::decant(&mut self.cursor, cell, bag)?
        {
            return Ok(());
        }
        let slot_storage = |slot| {
            if matches!(slot, InventorySlot::Container(_)) {
                storage
            } else {
                Storage::Carried
            }
        };
        match action {
            SlotAction::SortBag
                if station == CraftingStation::Player || station.sortable_storage() =>
            {
                bag.sort_bag();
            }
            SlotAction::SortStorage if station.sortable_storage() => {
                let slots = container.as_deref_mut().ok_or("容器未打开")?;
                bag.food.sort_stacks(slots, storage);
            }
            SlotAction::FillRecipe(recipe) => self.fill_recipe(bag, station, recipe)?,
            SlotAction::SelectTimber(item) => {
                if !self.select_timber_order(station, item) {
                    return Err("此工位没有该木料加工方式");
                }
            }
            SlotAction::Click(InventorySlot::Result, _) => {
                let result = self
                    .result(station)
                    .ok_or("The grid has no matching recipe")?;
                let mut cursor = [self.cursor];
                if bag.food.deposit_into(&mut cursor, result, Storage::Carried) != 0 {
                    return Err("Cursor cannot hold the result");
                }
                self.cursor = cursor[0];
                self.consume(result.item);
            }
            SlotAction::Quick(InventorySlot::Result) => {
                let mut crafted = false;
                while let Some(result) = self.result(station) {
                    let mut trial = bag.clone();
                    if trial.deposit(result) != 0 {
                        break;
                    }
                    *bag = trial;
                    self.consume(result.item);
                    crafted = true;
                }
                if !crafted {
                    return Err("No result can fit in the inventory");
                }
            }
            SlotAction::Quick(InventorySlot::Bag(i)) => {
                if let Some(slots) = container {
                    if let Some(stack) = bag.held(i) {
                        let mut remaining = stack;
                        let mut rejection = None;
                        for occupied in [true, false] {
                            for (index, entry) in slots.iter_mut().enumerate() {
                                if entry.is_some() != occupied
                                    || !station.routes_quick_input(index, stack.item)
                                {
                                    continue;
                                }
                                let capacity = match rules.capacity(index, remaining, false) {
                                    Ok(capacity) => capacity,
                                    Err(reason) => {
                                        rejection = Some(reason);
                                        continue;
                                    }
                                };
                                let left = bag.food.deposit_limited(
                                    std::slice::from_mut(entry),
                                    remaining,
                                    storage,
                                    capacity,
                                );
                                remaining = remaining.food_suffix(remaining.count - left);
                                if left == 0 {
                                    break;
                                }
                            }
                            if remaining.count == 0 {
                                break;
                            }
                        }
                        if remaining.count == stack.count {
                            if let Some(reason) = rejection {
                                return Err(reason);
                            }
                            if matches!(station, CraftingStation::Kiln(_)) {
                                return Err("窑口没有可接收该物品的空位");
                            }
                        }
                        bag.take(i, stack.count - remaining.count);
                    }
                } else if station == CraftingStation::Player
                    && self.backpack.is_none()
                    && bag
                        .held(i)
                        .is_some_and(|stack| stack.item == Item::CottonBackpack)
                {
                    self.backpack = bag.slot_mut(i).unwrap().take();
                } else if let Some(gear) = bag.held(i).and_then(|s| s.item.equipment_slot())
                    && self.equipment[gear].is_none()
                {
                    self.equipment[gear] = bag.slot_mut(i).unwrap().take();
                } else {
                    bag.move_to_other_section(i);
                }
            }
            SlotAction::Quick(InventorySlot::Container(i)) => {
                let entry = container
                    .and_then(|slots| slots.get_mut(i))
                    .ok_or("Container slot unavailable")?;
                (rules.take)(i)?;
                return_to_bag(entry, bag);
            }
            SlotAction::Quick(InventorySlot::Equipment(i)) => {
                let entry = self
                    .equipment
                    .get_mut(i)
                    .ok_or("Equipment slot unavailable")?;
                return_to_bag(entry, bag);
            }
            SlotAction::Quick(InventorySlot::Offhand) => return_to_bag(&mut self.offhand, bag),
            SlotAction::Quick(InventorySlot::Backpack) if station == CraftingStation::Player => {
                return_to_bag(&mut self.backpack, bag);
            }
            SlotAction::Quick(InventorySlot::Grid(i)) if station.has_grid_slot(i) => {
                return_to_bag(&mut self.grid[i], bag);
            }
            SlotAction::Click(InventorySlot::Container(i), right) => {
                let entry = container
                    .and_then(|slots| slots.get_mut(i))
                    .ok_or("Inventory slot unavailable")?;
                if (rules.output)(i) {
                    let Some(stack) = *entry else {
                        return Ok(());
                    };
                    (rules.take)(i)?;
                    let amount = if right && self.cursor.is_some() {
                        1
                    } else if right {
                        stack.count.div_ceil(2)
                    } else {
                        stack.count
                    };
                    return take_output(entry, &mut self.cursor, amount, &mut bag.food);
                }
                let capacity = if let Some(held) = self.cursor {
                    let replace = swaps_on_click(*entry, held, right);
                    let capacity = rules.capacity(i, held, replace)?;
                    if replace && held.count <= capacity {
                        (rules.take)(i)?;
                    }
                    capacity
                } else {
                    (rules.take)(i)?;
                    0
                };
                click(
                    entry,
                    &mut self.cursor,
                    right,
                    &mut bag.food,
                    storage,
                    capacity,
                );
            }
            SlotAction::Click(slot, right) => {
                let entry = match slot {
                    InventorySlot::Bag(i) => {
                        if i >= bag.slots().len() {
                            return Err("Inventory slot unavailable");
                        }
                        let mut entry = bag.held(i);
                        let capacity = self
                            .cursor
                            .map_or(0, |held| station.slot_capacity(slot, held));
                        click(
                            &mut entry,
                            &mut self.cursor,
                            right,
                            &mut bag.food,
                            Storage::Carried,
                            capacity,
                        );
                        *bag.slot_mut(i).ok_or("Inventory slot unavailable")? = entry;
                        return Ok(());
                    }
                    InventorySlot::Grid(i) if station.has_grid_slot(i) => self.grid.get_mut(i),
                    InventorySlot::Offhand => Some(&mut self.offhand),
                    InventorySlot::Backpack
                        if station == CraftingStation::Player
                            && self
                                .cursor
                                .is_none_or(|stack| stack.item == Item::CottonBackpack) =>
                    {
                        Some(&mut self.backpack)
                    }
                    InventorySlot::Equipment(i)
                        if self
                            .cursor
                            .is_none_or(|s| s.item.equipment_slot() == Some(i)) =>
                    {
                        self.equipment.get_mut(i)
                    }
                    _ => None,
                }
                .ok_or("Inventory slot unavailable")?;
                let capacity = self
                    .cursor
                    .map_or(0, |held| station.slot_capacity(slot, held));
                click(
                    entry,
                    &mut self.cursor,
                    right,
                    &mut bag.food,
                    slot_storage(slot),
                    capacity,
                );
            }
            SlotAction::Swap(slot, selected) if selected < 9 => match slot {
                InventorySlot::Bag(i) => {
                    if let Some(entry) = bag.slot_mut(i) {
                        let stack = entry.take();
                        let selected = bag.slot_mut(selected).unwrap();
                        let exchanged = std::mem::replace(selected, stack);
                        *bag.slot_mut(i).unwrap() = exchanged;
                    }
                }
                InventorySlot::Grid(i) if station.has_grid_slot(i) => {
                    std::mem::swap(&mut self.grid[i], bag.slot_mut(selected).unwrap());
                }
                InventorySlot::Container(i) => {
                    let entry = container
                        .and_then(|slots| slots.get_mut(i))
                        .ok_or("Container slot unavailable")?;
                    if entry.is_some() {
                        (rules.take)(i)?;
                    }
                    if (rules.output)(i) {
                        if let Some(stack) = *entry {
                            let mut destination = bag.held(selected);
                            take_output(entry, &mut destination, stack.count, &mut bag.food)?;
                            *bag.slot_mut(selected).unwrap() = destination;
                        }
                    } else {
                        let held = bag.held(selected);
                        if let Some(held) = held
                            && held.count > rules.capacity(i, held, entry.is_some())?
                        {
                            return Err("目标格没有足够空间");
                        }
                        let before = entry.take();
                        *entry = held.map(|stack| bag.food.relocate(stack, storage));
                        *bag.slot_mut(selected).unwrap() =
                            before.map(|stack| bag.food.relocate(stack, Storage::Carried));
                    }
                }
                InventorySlot::Backpack
                    if station == CraftingStation::Player
                        && bag
                            .held(selected)
                            .is_none_or(|stack| stack.item == Item::CottonBackpack) =>
                {
                    std::mem::swap(&mut self.backpack, bag.slot_mut(selected).unwrap())
                }
                InventorySlot::Offhand => {
                    std::mem::swap(&mut self.offhand, bag.slot_mut(selected).unwrap())
                }
                InventorySlot::Equipment(i)
                    if i < 4
                        && bag
                            .held(selected)
                            .is_none_or(|s| s.item.equipment_slot() == Some(i)) =>
                {
                    std::mem::swap(&mut self.equipment[i], bag.slot_mut(selected).unwrap());
                }
                _ => return Err("Inventory slot unavailable"),
            },
            action @ SlotAction::Drag { .. } => {
                if let Some(plan) =
                    self.drag_preview_with_rules(bag, container.as_deref(), station, action, rules)
                {
                    let mut cursor = self.cursor;
                    for (slot, _, share) in plan.slots {
                        let held = cursor.expect("drag shares a known stack");
                        let previous = self.stack_at(bag, container.as_deref(), station, slot);
                        let mut next = [previous];
                        let left = bag.food.deposit_limited(
                            &mut next,
                            held.with_count(share),
                            slot_storage(slot),
                            match slot {
                                InventorySlot::Container(i) => rules.capacity(i, held, false)?,
                                _ => station.slot_capacity(slot, held),
                            },
                        );
                        assert_eq!(left, 0, "drag deposits its precomputed amount");
                        *match slot {
                            InventorySlot::Bag(i) => bag.slot_mut(i).unwrap(),
                            InventorySlot::Grid(i) => &mut self.grid[i],
                            InventorySlot::Container(i) => {
                                &mut container.as_deref_mut().unwrap()[i]
                            }
                            _ => unreachable!(),
                        } = next[0];
                        Stack::take_from(&mut cursor, share);
                    }
                    self.cursor = cursor;
                }
            }
            SlotAction::Collect(template) => {
                if !self.cursor.is_some_and(|held| held.can_merge(template)) {
                    return Ok(());
                }
                // Vanilla fills from partial stacks before consuming full stacks.
                for full in [false, true] {
                    for slot in Self::slot_targets(station) {
                        if let InventorySlot::Container(i) = slot
                            && (rules.take)(i).is_err()
                        {
                            continue;
                        }
                        let Some(stack) = self.stack_at(bag, container.as_deref(), station, slot)
                        else {
                            continue;
                        };
                        if !stack.can_merge(template)
                            || (stack.count == stack.item.capacity()) != full
                        {
                            continue;
                        }
                        let remaining = bag.food.deposit_into(
                            std::slice::from_mut(&mut self.cursor),
                            stack,
                            Storage::Carried,
                        );
                        let entry = match slot {
                            InventorySlot::Bag(i) => bag.slot_mut(i).unwrap(),
                            InventorySlot::Grid(i) => &mut self.grid[i],
                            InventorySlot::Container(i) => {
                                &mut container.as_deref_mut().unwrap()[i]
                            }
                            InventorySlot::Equipment(i) => &mut self.equipment[i],
                            InventorySlot::Offhand => &mut self.offhand,
                            InventorySlot::Backpack => &mut self.backpack,
                            InventorySlot::Result => unreachable!(),
                        };
                        Stack::take_from(entry, stack.count - remaining);
                        if self
                            .cursor
                            .is_some_and(|stack| stack.count == stack.item.capacity())
                        {
                            return Ok(());
                        }
                    }
                }
            }
            SlotAction::QuickMatching(source, template) => {
                let transfer = Self::slot_targets(station)
                    .filter(|&target| {
                        (match (source, target) {
                            (InventorySlot::Bag(a), InventorySlot::Bag(b)) => {
                                container.is_some() || (a < 9) == (b < 9)
                            }
                            (InventorySlot::Container(_), InventorySlot::Container(_)) => {
                                Self::container_index(station, target)
                                    .is_some_and(|i| (rules.take)(i).is_ok())
                            }
                            (InventorySlot::Grid(_), InventorySlot::Grid(_)) => true,
                            _ => source == target,
                        }) && self
                            .stack_at(bag, container.as_deref(), station, target)
                            .is_some_and(|stack| {
                                if matches!(
                                    (station, source),
                                    (CraftingStation::GrainSack(_), InventorySlot::Container(_))
                                ) {
                                    stack.item == template.item
                                } else {
                                    stack.can_merge(template)
                                }
                            })
                    })
                    .collect::<Vec<_>>();
                for slot in transfer {
                    // A full or incompatible destination cannot consume the next matching stack.
                    let _ = self.apply_with_rules(
                        bag,
                        container.as_deref_mut(),
                        station,
                        SlotAction::Quick(slot),
                        storage,
                        rules,
                    );
                }
            }
            _ => return Err("Inventory slot unavailable"),
        }
        Ok(())
    }

    fn consume(&mut self, output: Item) {
        for slot in &mut self.grid {
            if let Some(stack) = slot {
                if self.stone_age && keeps_tool(output, stack.item) {
                    Stack::wear_entry(slot);
                    continue;
                }
                let units = units_per_input(output, stack.item);
                Stack::take_from(slot, units);
            }
        }
    }
}

// Each available unit serves one portion of a slot. Reassign a previous match when alternatives overlap.
fn match_recipe_cell(
    cell: usize,
    grid: &Grid,
    units: &[(usize, Stack)],
    assigned: &mut [Option<usize>],
    seen: &mut [bool],
) -> bool {
    let ingredient = grid.cells[cell].expect("only filled cells are matched");
    for (unit, &(_, stack)) in units.iter().enumerate() {
        if seen[unit] || !ingredient.accepts_kind(stack) {
            continue;
        }
        seen[unit] = true;
        if assigned[unit]
            .is_none_or(|previous| match_recipe_cell(previous, grid, units, assigned, seen))
        {
            assigned[unit] = Some(cell);
            return true;
        }
    }
    false
}

pub(crate) fn keeps_tool(output: Item, tool: Item) -> bool {
    (output.is_peeled_log() && matches!(tool, Item::CrudeStoneTool | Item::StoneAxe))
        || matches!(
            (output, tool),
            (
                Item::Lumber | Item::Stick,
                Item::CrudeStoneTool | Item::StoneAxe
            ) | (
                Item::Cup | Item::Bowl | Item::LeatherStrip,
                Item::StoneKnife
            ) | (Item::GrassFiber, Item::CrudeStoneTool | Item::StoneKnife)
                | (Item::Pebble | Item::CrushedCeramic, Item::StoneHammer)
                | (
                    Item::StoneWaymarker | Item::BrickMold | Item::RoughMasonry,
                    Item::StoneChisel
                )
                | (Item::WoodenFlume, Item::StoneChisel | Item::CopperChisel)
                | (Item::FiberPaper, Item::StoneHammer)
                | (Item::CottonThread | Item::WoolYarn, Item::HandSpindle)
                | (
                    Item::DurableWaterskin | Item::RawPorkChop | Item::ChickenPieces,
                    Item::StoneKnife
                )
                | (Item::FilterCloth, Item::StoneKnife)
                | (Item::FineFlour, Item::FlourScreen)
        )
}

fn returned_container(output: Item, input: Item) -> Option<Item> {
    use Item::*;
    match (output, input) {
        (GrainPotatoDough, CookedRice) => Some(Bowl),
        (StrawberryPastryDough, oil) if COOKING_OIL.matches(oil) => Some(Cup),
        (dish, water)
            if recipe_byproduct(Stack::new(dish, 1)) == Some(Cup)
                && WOODEN_WATER_CUP.matches(water) =>
        {
            Some(Cup)
        }
        _ => None,
    }
}

pub(crate) fn recipe_byproduct(output: Stack) -> Option<Item> {
    match output.item {
        Item::WetAdobe
        | Item::BrickMud
        | Item::FiberPaper
        | Item::SlakedLime
        | Item::WheatDough
        | Item::StrawberryPastryDough => Some(Item::Cup),
        Item::FineFlour => Some(Item::WheatBran),
        Item::SoySlurry => Some(Item::SoyPulp),
        Item::PotatoSlurry => Some(Item::PotatoPulp),
        Item::PeanutOil => Some(Item::PeanutOilCake),
        log if log.is_peeled_log() => Some(Item::Bark),
        Item::Seeds
            if output
                .seed_line()
                .is_some_and(|line| line.crop == CropKind::Cotton) =>
        {
            Some(Item::CottonLint)
        }
        _ => None,
    }
}

fn return_to_bag(entry: &mut Option<Stack>, bag: &mut Inventory) {
    if let Some(stack) = *entry {
        let left = bag.deposit(stack);
        Stack::take_from(entry, stack.count - left);
    }
}

fn accepts(entry: Option<Stack>, held: Stack, capacity: u16) -> bool {
    capacity != 0 && entry.is_none_or(|stack| stack.can_merge(held) && stack.count < capacity)
}

fn swaps_on_click(entry: Option<Stack>, held: Stack, right: bool) -> bool {
    !right && entry.is_some_and(|stack| !stack.can_merge(held) || stack.item.capacity() == 1)
}

fn take_output(
    entry: &mut Option<Stack>,
    destination: &mut Option<Stack>,
    amount: u16,
    book: &mut FoodBook,
) -> Result<(), &'static str> {
    let output = entry
        .expect("output exists during a transfer")
        .with_count(amount);
    let left = book.deposit_into(std::slice::from_mut(destination), output, Storage::Carried);
    if left == amount {
        return Err("目标格无法接收产物");
    }
    Stack::take_from(entry, amount - left);
    Ok(())
}

pub(crate) fn click(
    entry: &mut Option<Stack>,
    cursor: &mut Option<Stack>,
    right: bool,
    book: &mut FoodBook,
    storage: Storage,
    capacity: u16,
) {
    if let Some(held) = *cursor {
        if accepts(*entry, held, capacity) {
            let occupied = entry.map_or(0, |stack| stack.count);
            let moved = held.count.min(if right { 1 } else { capacity - occupied });
            book.deposit_limited(
                std::slice::from_mut(entry),
                held.with_count(moved),
                storage,
                capacity,
            );
            Stack::take_from(cursor, moved);
        } else if held.count <= capacity && swaps_on_click(*entry, held, right) {
            *cursor = entry.map(|stack| book.relocate(stack, Storage::Carried));
            *entry = Some(book.relocate(held, storage));
        }
    } else if let Some(stack) = *entry {
        let moved = if right {
            stack.count.div_ceil(2)
        } else {
            stack.count
        };
        *cursor = Some(book.relocate(stack.with_count(moved), Storage::Carried));
        Stack::take_from(entry, moved);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn breeding_requires_two_compatible_real_parent_slots() {
        let first = SeedLine::default();
        let second = first.selected(0);
        let at = BlockPosition([1, 1, 1]);
        let station = CraftingStation::BreedingTable(at);
        let mut craft = CraftingInventory::default();
        craft.begin_stone_age();
        craft.grid[0] = Some(Stack::seeds(first, 1));
        craft.grid[1] = Some(Stack::seeds(SeedLine::standard(CropKind::Carrot), 1));
        assert!(craft.result(station).is_none());
        craft.grid[1] = Some(Stack::seeds(first, 1));
        assert!(craft.result(station).is_none());
        craft.grid[1] = Some(Stack::seeds(second, 1));
        let offspring = first.cross(second).unwrap();
        assert_eq!(craft.result(station), Some(Stack::seeds(offspring, 1)));
        assert_eq!(craft.result(CraftingStation::Player), None);
        assert_eq!(craft.result(CraftingStation::FarmTable(at)), None);
        assert!(station.has_grid_slot(0));
        assert!(station.has_grid_slot(1));
        assert!(!station.has_grid_slot(3));
        craft.grid[3] = Some(Stack::seeds(first, 1));
        assert!(craft.result(station).is_none());
    }

    #[test]
    fn counted_grid_recipes_consume_the_full_amount_shown_in_the_guide() {
        let station = CraftingStation::AdvancedTable(BlockPosition([0, 1, 0]));
        let entries = guide_entries(true);
        for recipe in T0_SHAPELESS.iter().filter(|recipe| {
            recipe
                .ingredients
                .iter()
                .any(|ingredient| ingredient.count() > 1)
        }) {
            let item = recipe.output.item;
            let entry = entries
                .iter()
                .find(|entry| entry.gets(item) && entry.transfer_for(station).is_some())
                .unwrap();
            let grid = entry.grid.unwrap();
            let mut book = CraftingInventory::default();
            book.begin_stone_age();
            book.grid = grid.cells.map(|cell| cell.map(Ingredient::sample));
            assert_eq!(book.result(station), Some(recipe.output), "{item:?}");
            assert_eq!(book.bench_preview(station).unwrap().0, 1, "{item:?}");

            let mut order = BenchWork::submit_at(station, &mut book, true).unwrap();
            for _ in 0..order.duration() {
                order.tick();
            }
            assert_eq!(order.output, Some(recipe.output), "{item:?}");
            for (index, cell) in grid.cells.into_iter().enumerate() {
                if cell.is_some_and(|ingredient| ingredient.count() > 1) {
                    assert!(
                        order.grid()[index].is_none(),
                        "{item:?} left a counted ingredient"
                    );
                }
            }
        }
    }

    #[test]
    fn press_fill_joins_peanuts_across_stacks_and_reserves_whole_batches_only() {
        let press = CraftingStation::WoodenPress(BlockPosition([0; 3]), true);
        let id = guide_entries(true)
            .iter()
            .filter(|entry| entry.gets(Item::PeanutOil))
            .find_map(|entry| entry.transfer_for(press))
            .unwrap();
        let mut craft = CraftingInventory::default();
        craft.begin_stone_age();
        let mut bag = Inventory::default();
        bag.deposit(Stack::new(Item::Peanut, 3));
        bag.deposit(Stack::new(Item::Cup, 3));
        let before = bag.clone();
        assert_eq!(craft.fill_recipe(&mut bag, press, id), Err("背包材料不足"));
        assert_eq!(bag, before);
        *bag.slot_mut(5).unwrap() = Some(Stack::new(Item::Peanut, 6));
        craft.fill_recipe(&mut bag, press, id).unwrap();
        assert_eq!(craft.grid[0], Some(Stack::new(Item::Peanut, 4)));
        assert_eq!(craft.grid[1], Some(Stack::new(Item::Cup, 1)));
        assert_eq!(bag.count(Item::Peanut), 5);
        assert_eq!(bag.count(Item::Cup), 2);
        craft.grid[0] = Some(Stack::new(Item::Peanut, 9));
        craft.grid[1] = Some(Stack::new(Item::Cup, 3));
        assert_eq!(craft.bench_preview(press), Some((2, 120)));
        let mut order = BenchWork::submit_at(press, &mut craft, true).unwrap();
        for _ in 0..240 {
            order.tick();
        }
        assert!(order.valid());
        assert_eq!(order.output, Some(Stack::new(Item::PeanutOil, 2)));
        assert_eq!(
            order.byproduct_stack(),
            Some(Stack::new(Item::PeanutOilCake, 2))
        );
        assert_eq!(order.grid()[0], Some(Stack::new(Item::Peanut, 1)));
        assert_eq!(order.grid()[1], Some(Stack::new(Item::Cup, 1)));
    }

    #[test]
    fn kitchen_blends_two_different_beans_before_baking() {
        let mut craft = CraftingInventory::default();
        craft.begin_stone_age();
        let kitchen = CraftingStation::Kitchen(BlockPosition([1, 1, 1]));
        craft.grid[0] = Some(Stack::new(Item::Soybean, 2));
        craft.grid[1] = Some(Stack::new(Item::Bean, 2));
        assert_eq!(
            craft.result(kitchen),
            Some(Stack::new(Item::MixedBeanPrep, 1))
        );
        assert_eq!(craft.result(CraftingStation::Player), None);
        craft.grid[1] = Some(Stack::new(Item::Soybean, 2));
        assert_eq!(craft.result(kitchen), None);
    }

    #[test]
    fn advanced_recipe_access_is_shared_by_the_grid_and_recipe_filling() {
        let at = BlockPosition([0; 3]);
        let basic = CraftingStation::Table(at);
        let advanced = CraftingStation::AdvancedTable(at);
        let recipes = guide_entries(true);

        for item in [
            Item::GrainCabinet,
            Item::StoneBoundChest,
            Item::WetCupMold,
            Item::WetBottleMold,
            Item::GlassCharge,
            Item::KitchenTable,
            Item::BrickDryerCore,
            Item::WoodenWaterwheel,
            Item::FiberPaper,
        ] {
            let (id, entry) = recipes
                .iter()
                .enumerate()
                .find(|(_, entry)| entry.gets(item))
                .unwrap();
            let mut craft = CraftingInventory::default();
            craft.begin_stone_age();
            craft.set_research_mask(Some(u16::MAX));
            let grid = entry.grid.unwrap();
            craft.grid = grid
                .cells
                .map(|cell| cell.map(|ingredient| ingredient.sample()));
            assert_eq!(craft.result(advanced).unwrap().item, item);
            let occupied = craft.clone();
            assert!(BenchWork::submit_at(basic, &mut craft, true).is_err());
            assert_eq!(craft.grid, occupied.grid);
            assert_ne!(
                craft.result(CraftingStation::Player).map(|s| s.item),
                Some(item)
            );
            assert!(
                craft
                    .fill_recipe(&mut Inventory::default(), basic, id)
                    .is_err()
            );
            assert!(
                craft
                    .fill_recipe(&mut Inventory::default(), advanced, id)
                    .is_ok()
            );
        }

        for item in [
            Item::StoneScythe,
            Item::ManureTray,
            Item::StoneStove,
            Item::DryingRack,
            Item::MealBox,
            Item::HandSpindle,
            Item::CottonThread,
            Item::WoolYarn,
            Item::FilterCloth,
            Item::CompostBin,
            Item::BrickMold,
            Item::WoodenFlume,
            Item::RoughMasonry,
        ] {
            let (id, entry) = recipes
                .iter()
                .enumerate()
                .find(|(_, entry)| {
                    entry.gets(item) && (item != Item::WoodenFlume || entry.uses(Item::StrippedLog))
                })
                .unwrap();
            let pocket = CraftingStation::Player;
            assert_eq!(entry.transfer_for(pocket), None);
            for station in [basic, advanced] {
                assert_eq!(entry.transfer_for(station), Some(id));
                let mut craft = CraftingInventory::default();
                craft.begin_stone_age();
                let mut bag = Inventory::default();
                for part in entry.grid.unwrap().cells.into_iter().flatten() {
                    assert_eq!(bag.deposit(part.sample()), 0);
                }
                assert!(craft.fill_recipe(&mut bag, pocket, id).is_err());
                assert!(craft.fill_recipe(&mut bag, station, id).is_ok());
                assert_eq!(craft.result(pocket), None);
                assert_eq!(craft.result(station).unwrap().item, item);
                let order = BenchWork::submit_at(station, &mut craft, true).unwrap();
                assert_eq!(order.result.item, item);
            }
        }
        let assembled_channel = recipes
            .iter()
            .find(|entry| {
                entry.gets(Item::WoodenFlume)
                    && entry.uses(Item::Lumber)
                    && !entry.uses(Item::StrippedLog)
            })
            .unwrap();
        assert_eq!(assembled_channel.transfer_for(basic), None);
        assert!(assembled_channel.transfer_for(advanced).is_some());

        let entry = recipes
            .iter()
            .find(|entry| entry.gets(Item::AdvancedWorkbench))
            .unwrap();
        let mut craft = CraftingInventory::default();
        craft.begin_stone_age();
        craft.grid = entry
            .grid
            .unwrap()
            .cells
            .map(|cell| cell.map(|ingredient| ingredient.sample()));
        assert_eq!(
            craft.result(basic),
            Some(Stack::new(Item::AdvancedWorkbench, 1))
        );
        assert_eq!(craft.result(advanced), craft.result(basic));
        for slot in craft
            .grid
            .iter_mut()
            .flatten()
            .filter(|slot| slot.item == Item::FiredBrick)
        {
            slot.item = Item::Stone;
        }
        assert_eq!(craft.result(basic), None);
        for item in [Item::SieveFrame, Item::StoneChisel, Item::WetBrick] {
            let entry = recipes
                .iter()
                .find(|entry| entry.gets(item) && entry.transfer_for(basic).is_some())
                .unwrap();
            craft.grid = entry
                .grid
                .unwrap()
                .cells
                .map(|cell| cell.map(|ingredient| ingredient.sample()));
            assert_eq!(craft.result(basic).unwrap().item, item);
            assert_eq!(craft.result(advanced), craft.result(basic));
        }
    }

    #[test]
    fn hand_thresh_only_reserves_one_bundle_and_releases_three_products_atomically() {
        let line = SeedLine::default().selected(0);
        let mut craft = CraftingInventory::default();
        craft.begin_stone_age();
        craft.grid[4] = Some(Stack::wheat_sheaf(line, 2, 2).with_count(3));
        let station = CraftingStation::Player;
        assert_eq!(craft.bench_preview(station), Some((1, HAND_THRESH_TICKS)));
        let mut order = BenchWork::submit_at(station, &mut craft, true).unwrap();
        assert_eq!(order.remaining, 1);
        for _ in 0..HAND_THRESH_TICKS {
            order.tick();
        }
        assert_eq!(order.grid()[4].unwrap().count, 2);
        assert_eq!(order.remaining, 0);
        assert_eq!(order.output, Some(Stack::new(Item::ChaffedWheat, 2)));
        assert!(order.valid());
        let mut inventory = Inventory::default();
        for _ in 0..crate::content::BAG_SIZE - 2 {
            assert_eq!(inventory.deposit(Stack::new(Item::Stone, 64)), 0);
        }
        let occupied = inventory.clone();
        assert!(order.take_output(&mut craft, &mut inventory, true).is_err());
        assert_eq!(inventory, occupied);
        assert_eq!(order.output, Some(Stack::new(Item::ChaffedWheat, 2)));
        inventory.take(0, 64);
        order.take_output(&mut craft, &mut inventory, true).unwrap();
        assert_eq!(inventory.count(Item::ChaffedWheat), 2);
        assert_eq!(inventory.count(Item::LongStraw), 1);
        assert!(inventory.slots().contains(&Some(Stack::seeds(line, 2))));
        assert!(order.side_products().next().is_none());
        assert!(order.valid());
    }

    #[test]
    fn cotton_gin_keeps_the_incoming_line_and_claims_both_outputs_atomically() {
        let line = SeedLine::standard(CropKind::Cotton).selected(0);
        let mut crafting = CraftingInventory::default();
        crafting.begin_stone_age();
        crafting.grid[4] = Some(Stack::crop_produce(line, 2));
        let mut job = BenchWork::submit_at(CraftingStation::Player, &mut crafting, true).unwrap();
        let ticks = job.duration() * 2;
        for _ in 0..ticks {
            job.tick();
        }
        assert_eq!(job.output, Some(Stack::seeds(line, 4)));
        assert_eq!(job.byproduct_stack(), Some(Stack::new(Item::CottonLint, 2)));
        assert!(job.valid());

        let mut inventory = Inventory::default();
        for _ in 0..crate::content::BAG_SIZE - 1 {
            assert_eq!(inventory.deposit(Stack::new(Item::Stone, 64)), 0);
        }
        let prior_bag = inventory.clone();
        assert_eq!(
            job.take_output(&mut crafting, &mut inventory, true),
            Err("No result can fit in the inventory")
        );
        assert_eq!(inventory, prior_bag);
        assert_eq!(job.output, Some(Stack::seeds(line, 4)));
        assert_eq!(job.byproduct_stack(), Some(Stack::new(Item::CottonLint, 2)));

        inventory.take(0, 64);
        job.take_output(&mut crafting, &mut inventory, true)
            .unwrap();
        assert_eq!(inventory.count(Item::CottonLint), 2);
        assert!(inventory.slots().contains(&Some(Stack::seeds(line, 4))));
        assert_eq!(job.byproduct_stack(), None);
        assert_eq!(job.output, None);
    }

    #[test]
    fn guide_transfer_keeps_handle_material_through_the_finished_order() {
        let station = CraftingStation::Table(BlockPosition([0; 3]));
        let recipe = guide_entries(true)
            .into_iter()
            .filter(|rule| rule.gets(Item::StoneAxe))
            .find_map(|rule| rule.transfer_for(station))
            .unwrap();
        let mut limits = Vec::new();
        for species in WoodSpecies::ALL
            .into_iter()
            .filter(|&species| species != WoodSpecies::Apple)
        {
            let mut crafting = CraftingInventory::default();
            crafting.begin_stone_age();
            let mut bag = Inventory::default();
            for stack in [
                Stack::new(Item::Pebble, 3),
                Stack::new(Item::GrassCord, 1),
                Stack::new(Item::Stick, 1).with_wood_species(species),
            ] {
                assert_eq!(bag.deposit(stack), 0);
            }
            crafting
                .apply(&mut bag, None, station, SlotAction::FillRecipe(recipe))
                .unwrap();
            assert!(crafting.grid().iter().flatten().any(|stack| stack.item == Item::Stick && stack.wood_species() == Some(species)));
            let mut order = BenchWork::submit_at(station, &mut crafting, false).unwrap();
            for _ in 0..order.duration() {
                order.tick();
            }
            let result = order.output.expect("stone axe ready after one order");
            assert_eq!(result.item, Item::StoneAxe);
            assert_eq!(result.wood_species(), Some(species));
            limits.push(result.max_durability().unwrap());
        }
        assert_ne!(limits[0], limits[1]);
    }

    #[test]
    fn cup_and_bowl_transfer_use_their_own_stock() {
        let station = CraftingStation::Player;
        let recipes = guide_entries(true);
        for (stock, item, count) in [
            (Item::StrippedBirchLog, Item::Cup, 2),
            (Item::Lumber, Item::Bowl, 1),
        ] {
            let mut craft = CraftingInventory::default();
            craft.begin_stone_age();
            let recipe = recipes
                .iter()
                .filter(|rule| rule.gets(item))
                .find_map(|rule| rule.transfer_for(station))
                .unwrap();
            let mut bag = Inventory::default();
            assert_eq!(bag.deposit(Stack::new(stock, 1)), 0);
            assert_eq!(bag.deposit(Stack::new(Item::StoneKnife, 1)), 0);
            craft
                .apply(&mut bag, None, station, SlotAction::FillRecipe(recipe))
                .unwrap();
            assert_eq!(craft.result(station), Some(Stack::new(item, count)));
            assert_eq!(craft.grid()[0].map(|stack| stack.item), Some(stock));
        }
    }

    #[test]
    fn recipe_fill_moves_materials_as_one_transaction() {
        let station = CraftingStation::Table(BlockPosition([0; 3]));
        let mut craft = CraftingInventory::default();
        craft.begin_stone_age();
        let mut bag = Inventory::default();
        let recipe = guide_entries(true)
            .into_iter()
            .filter(|entry| entry.gets(Item::WetAdobe))
            .find_map(|entry| entry.transfer_for(station))
            .unwrap();
        craft.grid[0] = Some(Stack::new(Item::GrassFiber, 4));
        for stack in [Stack::new(Item::SievedSand, 2), Stack::new(Item::Dirt, 2)] {
            assert_eq!(bag.deposit(stack), 0);
        }
        let before = (craft.clone(), bag.clone());
        assert!(
            craft
                .apply(&mut bag, None, station, SlotAction::FillRecipe(recipe))
                .is_err()
        );
        assert_eq!((&craft, &bag), (&before.0, &before.1));
        assert_eq!(bag.deposit(Stack::new(Item::BoiledWaterCup, 1)), 0);
        craft
            .apply(&mut bag, None, station, SlotAction::FillRecipe(recipe))
            .unwrap();
        assert_eq!(craft.result(station), Some(Stack::new(Item::WetAdobe, 2)));
        assert!(
            craft
                .grid()
                .contains(&Some(Stack::new(Item::BoiledWaterCup, 1)))
        );
        assert!(bag.slots().contains(&Some(Stack::new(Item::GrassFiber, 4))));
        assert!(
            !bag.slots()
                .iter()
                .flatten()
                .any(|stack| stack.item == Item::WetAdobe)
        );
        assert!(craft.cursor().is_none());
    }

    #[test]
    fn full_inventory_can_fill_from_a_freed_slot_but_cannot_drop_displaced_items() {
        let station = CraftingStation::Player;
        let recipe = guide_entries(false)
            .into_iter()
            .filter(|entry| entry.gets(Item::Lumber))
            .find_map(|entry| entry.transfer_for(station))
            .unwrap();
        let mut craft = CraftingInventory::default();
        let mut bag = Inventory::default();
        for index in 0..bag.slots().len() {
            *bag.slot_mut(index).unwrap() = Some(Stack::new(Item::Sand, 64));
        }
        *bag.slot_mut(0).unwrap() = Some(Stack::new(Item::Log, 2));
        craft.grid[0] = Some(Stack::new(Item::Stick, 1));
        let before = (craft.clone(), bag.clone());
        assert_eq!(
            craft.apply(&mut bag, None, station, SlotAction::FillRecipe(recipe)),
            Err("背包没有空间退回原格材料")
        );
        assert_eq!((&craft, &bag), (&before.0, &before.1));
        *bag.slot_mut(0).unwrap() = Some(Stack::new(Item::Log, 1));
        craft
            .apply(&mut bag, None, station, SlotAction::FillRecipe(recipe))
            .unwrap();
        assert_eq!(bag.held(0), Some(Stack::new(Item::Stick, 1)));
        assert!(
            craft
                .result(station)
                .is_some_and(|stack| stack.item == Item::Lumber)
        );
    }

    #[test]
    fn seed_lines_keep_ordered_parents_without_the_retired_station() {
        let field = crate::SeedLine::standard(crate::CropKind::Soybean);
        let selected = field.selected(0);
        let a = field.cross(selected).unwrap();
        let b = selected.cross(field).unwrap();
        assert_ne!(a, b);
        assert!(
            field
                .cross(crate::SeedLine::standard(crate::CropKind::Wheat))
                .is_none()
        );
        let station = CraftingStation::FarmTable(BlockPosition([1, 2, 3]));
        let mut crafting = CraftingInventory::default();
        crafting.begin_stone_age();
        crafting.grid[0] = Some(Stack::seeds(field, 1));
        crafting.grid[2] = Some(Stack::seeds(selected, 1));
        assert!(crafting.result(station).is_none());
        assert!(BenchWork::submit_at(station, &mut crafting, false).is_err());
    }

    #[test]
    fn retired_farm_table_recipe_no_longer_matches_its_old_shape() {
        let mut crafting = CraftingInventory::default();
        crafting.begin_stone_age();
        for index in [0, 2, 3, 5] {
            crafting.grid[index] = Some(Stack::new(Item::Lumber, 1));
        }
        crafting.grid[1] = Some(Stack::new(Item::GrassCord, 1));
        assert!(
            crafting
                .result(CraftingStation::Table(BlockPosition([0; 3])))
                .is_none()
        );
    }

    use super::*;

    #[test]
    fn portable_and_table_share_fire_drill_and_wait_for_the_same_duration() {
        for station in [
            CraftingStation::Player,
            CraftingStation::Table(BlockPosition([1, 1, 1])),
        ] {
            let mut grid = CraftingInventory::default();
            grid.begin_stone_age();
            grid.grid[0] = Some(Stack::new(Item::Stick, 1));
            grid.grid[1] = Some(Stack::new(Item::GrassCord, 1));
            grid.grid[4] = Some(Stack::new(Item::Stick, 1));
            let mut order = BenchWork::submit_at(station, &mut grid, false).unwrap();
            for _ in 1..work_ticks(Item::FireDrill) {
                order.tick();
            }
            assert_eq!(order.output, None);
            order.tick();
            assert_eq!(order.output, Some(Stack::new(Item::FireDrill, 1)));
        }
    }

    #[test]
    fn stone_age_carves_distinct_vessels_without_consuming_the_knife() {
        let at = BlockPosition([1, 1, 1]);
        for (stock, expected) in [
            (Item::StrippedBirchLog, Stack::new(Item::Cup, 2)),
            (Item::Lumber, Stack::new(Item::Bowl, 1)),
        ] {
            let mut grid = CraftingInventory::default();
            grid.begin_stone_age();
            grid.grid[0] = Some(Stack::new(stock, 1));
            grid.grid[1] = Some(Stack::new(Item::StoneKnife, 1));
            assert_eq!(grid.result(CraftingStation::Table(at)), Some(expected));
            let mut work = BenchWork::submit(at, &mut grid, true).unwrap();
            for _ in 0..80 {
                work.tick();
            }
            assert_eq!(work.output, Some(expected));
            let remaining: Vec<_> = work.cancel().collect();
            assert_eq!(remaining.len(), 1);
            assert_eq!(remaining[0].remaining_durability(), Some(31));
        }
    }

    #[test]
    fn t0_blanks_use_their_respective_screened_materials_in_both_grids() {
        for station in [
            CraftingStation::Player,
            CraftingStation::Table(BlockPosition([1; 3])),
        ] {
            for (ingredients, output) in [
                ([Some(Item::SievedClay), None, None], Item::WetJar),
                (
                    [
                        Some(Item::SievedClay),
                        Some(Item::SievedClay),
                        Some(Item::SievedSand),
                    ],
                    Item::WetPot,
                ),
                (
                    [Some(Item::SievedClay), Some(Item::SievedSand), None],
                    Item::WetBrick,
                ),
                (
                    [
                        Some(Item::Dirt),
                        Some(Item::SievedSand),
                        Some(Item::WaterCup),
                    ],
                    Item::WetAdobe,
                ),
            ] {
                let mut grid = CraftingInventory::default();
                grid.begin_stone_age();
                for (index, item) in [0, 1, 3].into_iter().zip(ingredients) {
                    grid.grid[index] = item.map(|item| Stack::new(item, 1));
                }
                assert_eq!(grid.result(station).map(|stack| stack.item), Some(output));
                for (index, original) in grid.grid.into_iter().enumerate() {
                    if let Some(stack) = original
                        .filter(|stack| matches!(stack.item, Item::SievedClay | Item::SievedSand))
                    {
                        for raw in [Item::Clay, Item::Sand, Item::CoarseDirt] {
                            grid.grid[index] = Some(Stack::new(raw, stack.count));
                            assert!(
                                grid.result(station).is_none(),
                                "{station:?}, {output:?}, {raw:?}"
                            );
                        }
                        grid.grid[index] = original;
                    }
                }
            }
        }
    }

    #[test]
    fn a_preexisting_clay_jar_order_can_finish() {
        let mut grid = CraftingInventory::default();
        grid.begin_stone_age();
        grid.grid[0] = Some(Stack::new(Item::SievedClay, 1));
        let mut order = BenchWork::submit_at(CraftingStation::Player, &mut grid, false).unwrap();
        order.inputs.grid[0] = Some(Stack::new(Item::Clay, 1));
        assert!(order.valid());
        for _ in 0..order.duration() {
            order.tick();
        }
        assert_eq!(order.output, Some(Stack::new(Item::WetJar, 1)));
    }

    #[test]
    fn a_preexisting_adobe_order_can_finish_after_sand_screening_is_required() {
        let mut grid = CraftingInventory::default();
        grid.begin_stone_age();
        for (index, item) in [Item::Dirt, Item::SievedSand, Item::WaterCup]
            .into_iter()
            .enumerate()
        {
            grid.grid[index] = Some(Stack::new(item, 1));
        }
        let mut order = BenchWork::submit(BlockPosition([1, 1, 1]), &mut grid, false).unwrap();
        order.inputs.grid[1] = Some(Stack::new(Item::Sand, 1));
        assert!(order.valid());
        for _ in 0..order.duration() {
            order.tick();
        }
        assert_eq!(order.output, Some(Stack::new(Item::WetAdobe, 2)));
    }

    #[test]
    fn mixing_adobe_returns_only_the_cups_used_by_finished_batches() {
        let at = BlockPosition([1, 1, 1]);
        let mut grid = CraftingInventory::default();
        grid.begin_stone_age();
        grid.grid[0] = Some(Stack::new(Item::Dirt, 1));
        grid.grid[1] = Some(Stack::new(Item::Sand, 1));
        grid.grid[4] = Some(Stack::new(Item::WaterCup, 1));
        assert!(grid.result(CraftingStation::Table(at)).is_none());
        for (i, item) in [(0, Item::Dirt), (1, Item::SievedSand), (4, Item::WaterCup)] {
            grid.grid[i] = Some(Stack::new(item, 2));
        }
        let mut work = BenchWork::submit(at, &mut grid, true).unwrap();
        for _ in 0..80 {
            work.tick();
        }
        assert_eq!(work.grid_stack(4), Some(Stack::new(Item::Cup, 1)));
        let mut bag = Inventory::default();
        work.take_grid_output(
            &mut grid,
            &mut bag,
            SlotAction::Quick(InventorySlot::Grid(4)),
        )
        .unwrap();
        assert_eq!(bag.count(Item::Cup), 1);
        assert_eq!(work.grid_stack(4), Some(Stack::new(Item::WaterCup, 1)));
        assert!(work.valid());
        let unused: Vec<_> = work.cancel().collect();
        assert_eq!(unused.len(), 3);
        assert!(unused.contains(&Stack::new(Item::WaterCup, 1)));
        work.take_output(&mut grid, &mut bag, true).unwrap();
        assert_eq!(bag.count(Item::WetAdobe), 2);
        assert_eq!(bag.count(Item::Cup), 1);
        assert!(work.valid());
    }

    #[test]
    fn adobe_output_leaves_its_empty_cup_in_the_original_grid_cell() {
        let mut grid = CraftingInventory::default();
        grid.begin_stone_age();
        for (i, item) in [
            (1, Item::Dirt),
            (3, Item::SievedSand),
            (7, Item::BoiledWaterCup),
        ] {
            grid.grid[i] = Some(Stack::new(item, 1));
        }
        let mut work = BenchWork::submit(BlockPosition([1, 1, 1]), &mut grid, false).unwrap();
        for _ in 0..work.duration() {
            work.tick();
        }
        assert_eq!(work.grid_stack(7), Some(Stack::new(Item::Cup, 1)));
        let mut bag = Inventory::default();
        work.take_output(&mut grid, &mut bag, true).unwrap();
        assert_eq!(bag.count(Item::Cup), 0);
        assert_eq!(work.return_to_grid(&mut grid).count(), 0);
        assert_eq!(grid.grid()[7], Some(Stack::new(Item::Cup, 1)));
    }

    #[test]
    fn equipment_and_offhand_stay_equipped_when_the_grid_is_closed() {
        let mut work = CraftingInventory::default();
        let mut bag = Inventory::default();
        bag.deposit(Stack::new(Item::WorkHelmet, 1));
        bag.deposit(Stack::new(Item::Cobblestone, 6));
        let station = CraftingStation::Player;
        work.apply(
            &mut bag,
            None,
            station,
            SlotAction::Quick(InventorySlot::Bag(0)),
        )
        .unwrap();
        work.apply(
            &mut bag,
            None,
            station,
            SlotAction::Swap(InventorySlot::Offhand, 1),
        )
        .unwrap();
        assert!(work.take_inputs().next().is_none());
        assert_eq!(work.equipment()[0], Some(Stack::new(Item::WorkHelmet, 1)));
        assert_eq!(work.offhand(), Some(Stack::new(Item::Cobblestone, 6)));
        assert!(work.valid());
        assert_eq!(work.take_all().map(|stack| stack.count).sum::<u16>(), 7);
        assert!(work.is_empty());
    }

    #[test]
    fn birch_logs_become_lumber_and_both_materials_work_in_demo_recipes() {
        let mut grid = CraftingInventory::default();
        grid.grid[0] = Some(Stack::new(Item::BirchLog, 1));
        assert_eq!(
            grid.result(CraftingStation::Player),
            Some(Stack::lumber(WoodSpecies::Birch, 4))
        );

        grid.grid[0] = Some(Stack::lumber(WoodSpecies::Birch, 1));
        grid.grid[3] = Some(Stack::new(Item::Lumber, 1));
        assert_eq!(
            grid.result(CraftingStation::Player),
            Some(Stack::new(Item::Stick, 4))
        );
    }

    #[test]
    fn matching_normalizes_offsets_and_does_not_consume_a_blocked_result() {
        let mut grid = CraftingInventory::default();
        let mut bag = Inventory::default();
        grid.grid[4] = Some(Stack::new(Item::Log, 3));
        grid.cursor = Some(Stack::new(Item::Stick, 1));
        assert_eq!(
            grid.result(CraftingStation::Player),
            Some(Stack::new(Item::Lumber, 4))
        );
        assert!(
            grid.apply(
                &mut bag,
                None,
                CraftingStation::Player,
                SlotAction::Click(InventorySlot::Result, false)
            )
            .is_err()
        );
        assert_eq!(grid.grid[4].unwrap().count, 3);
        grid.cursor = None;
        grid.apply(
            &mut bag,
            None,
            CraftingStation::Player,
            SlotAction::Quick(InventorySlot::Result),
        )
        .unwrap();
        assert_eq!(bag.count(Item::Lumber), 12);
        assert!(grid.is_empty());
    }

    #[test]
    fn layout_checks_table_size_and_distributes_whole_stacks() {
        let station = CraftingStation::Table(BlockPosition([5, 1, 5]));
        let mut grid = CraftingInventory::default();
        let mut bag = Inventory::default();
        grid.cursor = Some(Stack::new(Item::Stone, 9));
        grid.apply(
            &mut bag,
            None,
            station,
            SlotAction::Drag {
                bag: 1,
                grid: 0b111,
                container: 0,
                one_each: false,
            },
        )
        .unwrap();
        assert_eq!(grid.cursor().unwrap().count, 1);
        assert_eq!(bag.slots()[0].unwrap().count, 2);
        for i in 0..3 {
            assert_eq!(grid.grid[i].unwrap().count, 2);
        }
        grid.cursor = None;
        grid.grid[4] = Some(Stack::new(Item::Stick, 1));
        grid.grid[7] = Some(Stack::new(Item::Stick, 1));
        assert!(grid.result(CraftingStation::Player).is_none());
        assert_eq!(grid.result(station), Some(Stack::new(Item::StonePick, 1)));
    }

    #[test]
    fn sorting_is_local_and_does_not_touch_the_hotbar_cursor_or_crafting_grid() {
        let mut bag = Inventory::default();
        let mut work = CraftingInventory::default();
        let at = BlockPosition([5, 1, 5]);
        let chest = CraftingStation::Chest(at);
        let mut slots = [None; 36];
        slots[35] = Some(Stack::new(Item::Charcoal, 7));
        slots[8] = Some(Stack::new(Item::Charcoal, 62));
        slots[5] = Some(Stack::new(Item::Dirt, 2));
        let saved = slots;
        work.cursor = Some(Stack::new(Item::Charcoal, 1));
        work.grid[0] = Some(Stack::new(Item::Log, 1));
        *bag.slot_mut(1).unwrap() = Some(Stack::new(Item::Charcoal, 4));
        *bag.slot_mut(15).unwrap() = Some(Stack::new(Item::Charcoal, 20));
        *bag.slot_mut(35).unwrap() = Some(Stack::new(Item::Charcoal, 9));
        *bag.slot_mut(17).unwrap() = Some(Stack::new(Item::Dirt, 1));
        work.apply(&mut bag, Some(&mut slots), chest, SlotAction::SortBag)
            .unwrap();
        assert_eq!(slots, saved);
        assert_eq!(bag.held(1), Some(Stack::new(Item::Charcoal, 4)));
        assert_eq!(bag.held(9), Some(Stack::new(Item::Dirt, 1)));
        assert_eq!(bag.held(10), Some(Stack::new(Item::Charcoal, 29)));
        assert!(bag.slots()[11..].iter().all(Option::is_none));
        let sorted_bag = bag.clone();
        work.apply(&mut bag, Some(&mut slots), chest, SlotAction::SortStorage)
            .unwrap();
        assert_eq!(bag, sorted_bag);
        assert_eq!(slots[0], Some(Stack::new(Item::Dirt, 2)));
        assert_eq!(slots[1], Some(Stack::new(Item::Charcoal, 64)));
        assert_eq!(slots[2], Some(Stack::new(Item::Charcoal, 5)));
        assert!(slots[3..].iter().all(Option::is_none));
        assert_eq!(work.cursor, Some(Stack::new(Item::Charcoal, 1)));
        assert_eq!(work.grid[0], Some(Stack::new(Item::Log, 1)));
        let sorted = slots;
        work.apply(&mut bag, Some(&mut slots), chest, SlotAction::SortStorage)
            .unwrap();
        assert_eq!(slots, sorted);
        for station in [
            CraftingStation::Kiln(at),
            CraftingStation::CeramicJar(at),
            CraftingStation::Furnace(at),
        ] {
            assert!(
                work.apply(&mut bag, Some(&mut slots), station, SlotAction::SortStorage)
                    .is_err()
            );
            assert_eq!(slots, sorted);
        }
    }

    #[test]
    fn chest_quick_transfer_and_drag_preserve_item_counts() {
        let station = CraftingStation::Chest(BlockPosition([5, 1, 5]));
        let mut work = CraftingInventory::default();
        let mut bag = Inventory::default();
        let mut chest = [None; 36];
        bag.deposit(Stack::new(Item::Coal, 6));
        work.apply(
            &mut bag,
            Some(&mut chest),
            station,
            SlotAction::Quick(InventorySlot::Bag(0)),
        )
        .unwrap();
        assert_eq!(bag.count(Item::Coal), 0);
        assert_eq!(chest[0], Some(Stack::new(Item::Coal, 6)));
        work.apply(
            &mut bag,
            Some(&mut chest),
            station,
            SlotAction::Click(InventorySlot::Container(0), false),
        )
        .unwrap();
        work.apply(
            &mut bag,
            Some(&mut chest),
            station,
            SlotAction::Drag {
                bag: 0,
                grid: 0,
                container: (1 << 31) | (1 << 35),
                one_each: false,
            },
        )
        .unwrap();
        assert!(work.cursor().is_none());
        assert_eq!(chest[35], Some(Stack::new(Item::Coal, 3)));
        work.apply(
            &mut bag,
            Some(&mut chest),
            station,
            SlotAction::Quick(InventorySlot::Container(35)),
        )
        .unwrap();
        assert_eq!(bag.count(Item::Coal), 3);
        assert_eq!(
            chest.iter().flatten().map(|stack| stack.count).sum::<u16>(),
            3
        );
    }
}

#[cfg(test)]
mod pack_interaction_tests {
    use super::*;

    #[test]
    fn left_drag_preview_is_exact_and_leaves_odd_remainder_on_the_cursor() {
        let mut book = CraftingInventory::default();
        let mut bag = Inventory::default();
        let wood = Item::Lumber;
        book.cursor = Some(Stack::new(wood, 11));
        book.grid[0] = Some(Stack::new(wood, 62));
        book.grid[1] = Some(Stack::new(Item::Stone, 1));
        let station = CraftingStation::Table(BlockPosition([0; 3]));
        let action = SlotAction::Drag {
            bag: 0,
            grid: 0b1111,
            container: 0,
            one_each: false,
        };
        let plan = book.drag_preview(&bag, None, station, action).unwrap();
        assert_eq!(
            plan.slots
                .iter()
                .map(|&(slot, stack, added)| (slot, stack.count, added))
                .collect::<Vec<_>>(),
            [
                (InventorySlot::Grid(0), 64, 2),
                (InventorySlot::Grid(2), 3, 3),
                (InventorySlot::Grid(3), 3, 3)
            ]
        );
        assert_eq!(plan.cursor.unwrap().count, 3);
        assert_eq!(book.cursor.unwrap().count, 11);
        book.apply(&mut bag, None, station, action).unwrap();
        for (slot, stack, _) in plan.slots {
            assert_eq!(book.stack_at(&bag, None, station, slot), Some(stack));
        }
        assert_eq!(book.cursor, plan.cursor);
    }

    #[test]
    fn bark_fiber_uses_either_tool_and_can_be_woven_into_cord() {
        for (station, tool) in [
            (CraftingStation::Player, Item::CrudeStoneTool),
            (
                CraftingStation::Table(BlockPosition([4, 1, 4])),
                Item::StoneKnife,
            ),
        ] {
            let mut book = CraftingInventory::default();
            book.begin_stone_age();
            book.grid[0] = Some(Stack::new(Item::Bark, 1));
            book.grid[4] = Some(Stack::new(tool, 1));
            let mut order = BenchWork::submit_at(station, &mut book, false).unwrap();
            assert_eq!(order.duration(), 40);
            for _ in 0..40 {
                order.tick();
            }
            assert_eq!(order.output, Some(Stack::new(Item::GrassFiber, 2)));
            assert!(order.grid()[0].is_none());
            assert_eq!(
                order.grid()[4].unwrap().remaining_durability(),
                tool.durability().map(|value| value - 1)
            );

            let mut cord = CraftingInventory::default();
            cord.begin_stone_age();
            for index in [0, 4] {
                cord.grid[index] = Some(Stack::new(Item::GrassFiber, 1));
            }
            assert_eq!(cord.result(station), Some(Stack::new(Item::GrassCord, 1)));
        }
    }

    #[test]
    fn spun_cord_uses_either_yarn_without_changing_the_loom() {
        let at = BlockPosition([4, 1, 4]);
        let recipes = guide_entries(true);
        let (id, recipe) = recipes
            .iter()
            .enumerate()
            .find(|(_, e)| {
                e.gets(Item::GrassCord) && e.uses(Item::CottonThread) && e.uses(Item::WoolYarn)
            })
            .unwrap();
        for (a, b, cloth) in [
            (
                Item::CottonThread,
                Item::CottonThread,
                Some(Item::CottonCloth),
            ),
            (Item::WoolYarn, Item::WoolYarn, Some(Item::WoolCloth)),
            (Item::WoolYarn, Item::CottonThread, None),
        ] {
            for station in [
                CraftingStation::Player,
                CraftingStation::Table(at),
                CraftingStation::AdvancedTable(at),
            ] {
                let mut bag = Inventory::default();
                let mut craft = CraftingInventory::default();
                craft.begin_stone_age();
                for item in [a, b] {
                    assert_eq!(bag.deposit(Stack::new(item, 1)), 0);
                }
                assert_eq!(recipe.transfer_for(station), Some(id));
                craft.fill_recipe(&mut bag, station, id).unwrap();
                assert_eq!(
                    craft.result(CraftingStation::Loom(at)),
                    cloth.map(|item| Stack::new(item, 1))
                );
                let mut job = BenchWork::submit_at(station, &mut craft, false).unwrap();
                for _ in 0..job.duration() {
                    job.tick();
                }
                assert_eq!(job.output, Some(Stack::new(Item::GrassCord, 2)));
                assert!(job.grid().iter().all(Option::is_none));
                assert_eq!(bag.count(a) + bag.count(b), 0);
            }
        }
    }

    #[test]
    fn peeling_a_batch_keeps_its_species_and_delivers_one_bark_per_log() {
        let station = CraftingStation::Table(BlockPosition([4, 1, 4]));
        for (raw, peeled, tool) in [
            (Item::Log, Item::StrippedLog, Item::CrudeStoneTool),
            (Item::BirchLog, Item::StrippedBirchLog, Item::StoneAxe),
        ] {
            let mut book = CraftingInventory::default();
            book.begin_stone_age();
            book.grid[0] = Some(Stack::new(raw, 2));
            book.grid[1] = Some(Stack::new(tool, 1));
            let mut order = BenchWork::submit_at(station, &mut book, true).unwrap();
            assert_eq!(order.duration(), 40);
            for _ in 0..39 {
                order.tick();
            }
            assert_eq!(order.output, None);
            assert_eq!(
                order.grid()[1].unwrap().remaining_durability(),
                tool.durability()
            );
            for _ in 0..41 {
                order.tick();
            }
            assert_eq!(order.output, Some(Stack::new(peeled, 2)));
            assert!(order.valid());
            let mut bag = Inventory::default();
            order.take_output(&mut book, &mut bag, true).unwrap();
            assert_eq!(bag.count(peeled), 2);
            assert_eq!(bag.count(Item::Bark), 2);
            assert_eq!(
                order.grid()[1].unwrap().remaining_durability(),
                tool.durability().map(|durability| durability - 2)
            );
        }
    }

    #[test]
    fn splitting_peeled_logs_accepts_any_two_slots() {
        let bench = CraftingStation::Table(BlockPosition([1, 1, 1]));
        let timber = Stack::lumber(WoodSpecies::Birch, 4);
        for (station, cells) in [
            (CraftingStation::Player, &[0, 1, 3, 4][..]),
            (bench, &[0, 1, 2, 3, 4, 5, 6, 7, 8][..]),
        ] {
            let mut grid = CraftingInventory::default();
            grid.begin_stone_age();
            for &log in cells {
                for &tool in cells.iter().filter(|&&tool| tool != log) {
                    for item in [Item::CrudeStoneTool, Item::StoneAxe] {
                        grid.grid[log] = Some(Stack::new(Item::StrippedBirchLog, 1));
                        grid.grid[tool] = Some(Stack::new(item, 1));
                        assert_eq!(grid.result(station), Some(timber));
                        grid.grid[log] = None;
                        grid.grid[tool] = None;
                    }
                }
            }
        }
        let mut grid = CraftingInventory::default();
        grid.begin_stone_age();
        grid.grid[0] = Some(Stack::new(Item::StrippedBirchLog, 1));
        grid.grid[4] = Some(Stack::new(Item::StoneAxe, 1));
        grid.grid[8] = Some(Stack::new(Item::Pebble, 1));
        assert_eq!(grid.result(bench), None);
        grid.grid[8] = None;
        let mut work = BenchWork::submit_at(bench, &mut grid, false).unwrap();
        for _ in 1..40 {
            work.tick();
        }
        assert_eq!(work.output, None);
        work.tick();
        assert_eq!(work.output, Some(timber));
        assert_eq!(
            work.grid()[4].unwrap().remaining_durability(),
            Item::StoneAxe.durability().map(|uses| uses - 1)
        );
    }

    #[test]
    fn t0_lumber_and_tools_inherit_the_material_inputs() {
        let station = CraftingStation::Player;
        let (mut oak, mut birch) = (None, None);
        for (source, raw, peeled, durability) in [
            (WoodSpecies::Oak, Item::Log, Item::StrippedLog, 24),
            (
                WoodSpecies::Birch,
                Item::BirchLog,
                Item::StrippedBirchLog,
                22,
            ),
        ] {
            let mut book = CraftingInventory::default();
            book.begin_stone_age();
            let other = if source == WoodSpecies::Oak {
                WoodSpecies::Birch
            } else {
                WoodSpecies::Oak
            };
            let axe = Stack::new(Item::StoneAxe, 1).with_wood_species(other);

            book.grid[0] = Some(axe);
            book.grid[1] = Some(Stack::new(raw, 1));
            assert_eq!(book.result(station), Some(Stack::new(peeled, 1)));
            book.grid[1] = book.result(station);
            let timber = book.result(station).unwrap();
            assert_eq!(timber.item, Item::Lumber);
            assert_eq!(timber.wood_species(), Some(source));
            assert_eq!(timber.count, 4);

            book.grid = [None; 9];
            book.grid[0] = Some(axe);
            book.grid[1] = Some(timber.single());
            let sticks = book.result(station).unwrap();
            assert_eq!(sticks.wood_species(), Some(source));
            assert_eq!(sticks.count, 2);
            let mut order = BenchWork::submit_at(station, &mut book, true).unwrap();
            for _ in 0..order.duration() {
                order.tick();
            }
            assert_eq!(order.output, Some(sticks));
            let retained = order.grid()[0].unwrap();
            assert_eq!(retained.item, axe.item);
            assert_eq!(
                retained.remaining_durability(),
                axe.remaining_durability().map(|durability| durability - 1)
            );
            assert_eq!(order.grid()[1], None);

            book.grid = [None; 9];
            book.grid[0] = Some(sticks.single());
            book.grid[1] = Some(Stack::new(Item::Pebble, 1));
            book.grid[3] = Some(Stack::new(Item::GrassCord, 1));
            let tool = book.result(station).unwrap();
            assert_eq!(tool.item, Item::CrudeStoneTool);
            assert_eq!(tool.wood_species(), Some(source));
            assert_eq!(tool.max_durability(), Some(durability));
            let mut active = Some(tool);
            for remaining in (1..durability).rev() {
                Stack::wear_entry(&mut active);
                assert_eq!(active.unwrap().remaining_durability(), Some(remaining));
            }
            Stack::wear_entry(&mut active);
            assert!(active.is_none());
            match source {
                WoodSpecies::Oak => oak = Some(timber),
                WoodSpecies::Birch => birch = Some(timber),
                _ => unreachable!("the test uses two lumber species"),
            }
        }

        let mut book = CraftingInventory::default();
        book.begin_stone_age();
        let oak = oak.unwrap().single();
        let birch = birch.unwrap().with_count(2);
        assert!(!oak.can_merge(birch));
        book.grid[0] = Some(oak);
        book.grid[3] = Some(birch.single());
        assert!(book.result(station).is_none());
        let recipe = guide_entries(true)
            .iter()
            .find_map(|entry| {
                entry
                    .gets(Item::Stick)
                    .then(|| entry.transfer_for(station))
                    .flatten()
            })
            .unwrap();
        let mut bag = Inventory::default();
        assert_eq!(
            book.fill_recipe(&mut bag, station, recipe),
            Err("背包材料不足")
        );
        assert_eq!(book.grid[0], Some(oak));
        book.grid[0] = None;
        assert_eq!(bag.deposit(Stack::new(Item::CrudeStoneTool, 1)), 0);
        book.fill_recipe(&mut bag, station, recipe).unwrap();
        assert_eq!(
            book.result(station).unwrap().wood_species(),
            Some(WoodSpecies::Birch)
        );
    }

    #[test]
    fn double_click_caps_collection_and_shift_matches_only_the_source_section() {
        let mut book = CraftingInventory::default();
        let mut bag = Inventory::default();
        let station = CraftingStation::Player;
        let wood = Item::Lumber;
        let template = Stack::new(wood, 1);
        book.cursor = Some(Stack::new(wood, 20));
        book.grid[0] = Some(Stack::new(wood, 12));
        *bag.slot_mut(9).unwrap() = Some(Stack::new(wood, 50));
        *bag.slot_mut(10).unwrap() = Some(Stack::new(Item::Stone, 2));
        book.apply(&mut bag, None, station, SlotAction::Collect(template))
            .unwrap();
        assert_eq!(book.cursor.unwrap().count, 64);
        assert!(book.grid[0].is_none());
        assert_eq!(bag.slots()[9].unwrap().count, 18);
        book.cursor = None;
        *bag.slot_mut(11).unwrap() = Some(Stack::new(wood, 8));
        book.apply(
            &mut bag,
            None,
            station,
            SlotAction::QuickMatching(InventorySlot::Bag(9), template),
        )
        .unwrap();
        assert_eq!(bag.slots()[0].unwrap().count, 26);
        assert_eq!(bag.slots()[10].unwrap().item, Item::Stone);
        assert!(bag.slots()[9].is_none() && bag.slots()[11].is_none());

        book.cursor = Some(Stack::new(wood, 5));
        book.apply(&mut bag, None, station, SlotAction::Collect(template))
            .unwrap();
        assert_eq!(book.cursor.unwrap().count, 31);
        assert!(bag.slots()[0].is_none());
    }
}
