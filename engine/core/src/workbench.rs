use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, BlockState,
    content::{CRAFTING_TABLE, FARM_TABLE, Inventory, Item, STONE_MORTAR, Stack, deposit_to},
    guide::{self, Entry, Grid, Ingredient},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CraftingStation {
    Player,
    Table(BlockPosition),
    FarmTable(BlockPosition),
    Mortar(BlockPosition),
    Chest(BlockPosition),
    WoodenBox(BlockPosition),
    Furnace(BlockPosition),
    Kiln(BlockPosition),
}

impl CraftingStation {
    pub fn bench(at: BlockPosition, state: BlockState) -> Option<Self> {
        match state {
            CRAFTING_TABLE => Some(Self::Table(at)),
            FARM_TABLE => Some(Self::FarmTable(at)),
            STONE_MORTAR => Some(Self::Mortar(at)),
            _ => None,
        }
    }

    pub fn bench_position(self) -> Option<BlockPosition> {
        match self {
            Self::Table(at) | Self::FarmTable(at) | Self::Mortar(at) => Some(at),
            _ => None,
        }
    }

    pub fn storage_position(self) -> Option<BlockPosition> {
        match self {
            Self::Chest(at) | Self::WoodenBox(at) => Some(at),
            _ => None,
        }
    }

    pub fn storage_rows(self) -> usize {
        match self {
            Self::Chest(_) => 3,
            Self::WoodenBox(_) => 1,
            _ => 0,
        }
    }

    pub fn edge(self) -> usize {
        match self {
            Self::Mortar(_) => 1,
            Self::Player => 2,
            Self::Table(_) | Self::FarmTable(_) => 3,
            Self::Chest(_) | Self::WoodenBox(_) | Self::Furnace(_) | Self::Kiln(_) => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InventorySlot {
    Bag(usize),
    Grid(usize),
    Chest(usize),
    Furnace(usize),
    Equipment(usize),
    Offhand,
    Result,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlotAction {
    Click(InventorySlot, bool),
    Quick(InventorySlot),
    Swap(InventorySlot, usize),
    Drag {
        bag: u64,
        grid: u16,
        container: u32,
        one_each: bool,
    },
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CraftingInventory {
    grid: [Option<Stack>; 9],
    cursor: Option<Stack>,
    #[serde(default)]
    equipment: [Option<Stack>; 4],
    #[serde(default)]
    offhand: Option<Stack>,
    #[serde(default, skip_serializing_if = "is_false")]
    stone_age: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    carve_bowl: bool,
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
    #[serde(default)]
    empty_cups: u16,
    #[serde(default, skip_serializing_if = "is_false")]
    farm: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    mortar: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    crossbreeding: bool,
}

pub(crate) fn work_ticks(item: Item) -> u16 {
    match item {
        Item::Planks | Item::BirchPlanks | Item::Stick => 40,
        Item::OutputBin | Item::StrawBed | Item::FarmTable | Item::StoneMortar => 120,
        Item::StoneWaymarker | Item::CoarseFlour | Item::WoodenBox => 80,
        Item::Seeds => 40,
        Item::Cup | Item::Bowl => 80,
        Item::WetAdobe | Item::WetBrick => 80,
        Item::WetJar => 100,
        Item::WetPot => 160,
        _ => 60,
    }
}

impl BenchWork {
    pub(crate) fn station(&self) -> CraftingStation {
        match self.position {
            None => CraftingStation::Player,
            Some(at) if self.mortar => CraftingStation::Mortar(at),
            Some(at) if self.farm => CraftingStation::FarmTable(at),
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
            crafting.batch_count(result)
        } else {
            1
        };
        let crossbreeding = matches!(station, CraftingStation::FarmTable(_))
            && result
                .seed_line()
                .is_some_and(|line| line.parents.is_some())
            && crafting
                .grid
                .iter()
                .flatten()
                .all(|stack| stack.item == Item::Seeds);
        let mut inputs = CraftingInventory::default();
        inputs.begin_stone_age();
        inputs.carve_bowl = crafting.carve_bowl;
        inputs.grid = std::mem::take(&mut crafting.grid);
        Ok(Self {
            position,
            inputs,
            result,
            output: None,
            remaining,
            completed: 0,
            elapsed: 0,
            empty_cups: 0,
            farm: matches!(station, CraftingStation::FarmTable(_)),
            mortar: matches!(station, CraftingStation::Mortar(_)),
            crossbreeding,
        })
    }

    pub fn tick(&mut self) {
        if self.remaining == 0 {
            return;
        }
        let mut tray = [self.output];
        if deposit_to(&mut tray, self.result) != 0 {
            return;
        }
        self.elapsed += 1;
        if self.elapsed == self.duration() {
            self.inputs.consume(self.result.item);
            self.output = tray[0];
            if returns_empty_cup(self.result.item) {
                self.empty_cups += 1;
            }
            self.remaining -= 1;
            self.completed += 1;
            self.elapsed = 0;
        }
    }

    pub fn is_crossbreeding(&self) -> bool {
        self.crossbreeding
    }

    pub fn duration(&self) -> u16 {
        work_ticks(self.result.item)
    }

    pub fn grid(&self) -> &[Option<Stack>; 9] {
        self.inputs.grid()
    }

    pub fn cancel(&mut self) -> impl Iterator<Item = Stack> + use<> {
        self.remaining = 0;
        self.elapsed = 0;
        self.inputs.take_inputs()
    }

    pub(crate) fn return_to_grid(
        mut self,
        crafting: &mut CraftingInventory,
    ) -> impl Iterator<Item = Stack> + use<> {
        for (stored, active) in self.inputs.grid.iter_mut().zip(&mut crafting.grid) {
            if active.is_none() {
                *active = stored.take();
            }
        }
        self.inputs.grid.into_iter().flatten()
    }

    pub(crate) fn take_tool(
        &mut self,
        crafting: &mut CraftingInventory,
        inventory: &mut Inventory,
        action: SlotAction,
    ) -> Result<(), &'static str> {
        if self.remaining != 0 {
            return Err("Workbench input is reserved for the current order");
        }
        let index = match action {
            SlotAction::Click(InventorySlot::Grid(index), _)
            | SlotAction::Quick(InventorySlot::Grid(index))
            | SlotAction::Swap(InventorySlot::Grid(index), _) => index,
            _ => return Err("This slot is reserved"),
        };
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
        if self.empty_cups != 0 && trial.deposit(Stack::new(Item::Cup, self.empty_cups)) != 0 {
            return Err("No room for returned wooden cups");
        }
        if quick {
            if trial.deposit(output) != 0 {
                return Err("No result can fit in the inventory");
            }
        } else {
            let mut cursor = [crafting.cursor];
            if deposit_to(&mut cursor, output) != 0 {
                return Err("Cursor cannot hold the result");
            }
            crafting.cursor = cursor[0];
        }
        *inventory = trial;
        self.empty_cups = 0;
        self.output = None;
        Ok(())
    }

    pub fn take_empty_cups(&mut self) -> Option<Stack> {
        let cups = std::mem::take(&mut self.empty_cups);
        (cups != 0).then(|| Stack::new(Item::Cup, cups))
    }

    pub fn valid(&self) -> bool {
        !(self.farm && self.mortar)
            && (self.position.is_some() || !(self.farm || self.mortar))
            && (!self.crossbreeding
                || (self.farm
                    && self
                        .result
                        .seed_line()
                        .is_some_and(|line| line.parents.is_some())))
            && self.inputs.is_stone_age()
            && self.inputs.valid()
            && self.result.valid()
            && if self.result.item == Item::WetAdobe {
                self.output.map_or(0, |stack| stack.count) == self.empty_cups.saturating_mul(2)
            } else {
                self.empty_cups == 0
            }
            && self
                .output
                .is_none_or(|stack| stack.valid() && stack.can_merge(self.result))
            && self.elapsed < self.duration()
            && (self.remaining == 0 || self.inputs.result(self.station()) == Some(self.result))
    }
}

struct GridRecipe {
    rows: &'static [&'static [u8]],
    material: Item,
    output: Stack,
}

const PLATE_PARTS: [Item; 3] = [Item::Strawberry, Item::Carrot, Item::Bowl];
const MORTAR_INPUT: Item = Item::Wheat;
const MORTAR_OUTPUT: Item = Item::CoarseFlour;
const FARM_SEED_INPUT: Item = Item::Soybean;

impl GridRecipe {
    fn ingredient(&self, symbol: u8) -> Option<Ingredient> {
        Some(match symbol {
            b'#' if self.material == Item::Planks => {
                Ingredient::Any(&[Item::Planks, Item::BirchPlanks])
            }
            b'#' => Ingredient::One(self.material),
            b'r' => Ingredient::Any(&[Item::Stone, Item::Cobblestone]),
            b'h' => Ingredient::One(Item::StoneHammer),
            b'c' => Ingredient::One(Item::StoneChisel),
            b'|' => Ingredient::One(Item::Stick),
            b'&' => Ingredient::One(Item::GrassCord),
            b'%' => Ingredient::Any(&[Item::CrudeStoneTool, Item::StoneAxe]),
            b'!' => Ingredient::One(Item::StoneKnife),
            b'd' => Ingredient::One(Item::DryGrass),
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
    }
}

const DEMO_PATTERNS: &[GridRecipe] = &[
    sample(&[b"#"], Item::Log, Item::Planks, 4),
    sample(&[b"#"], Item::BirchLog, Item::BirchPlanks, 4),
    sample(&[b"#", b"#"], Item::Planks, Item::Stick, 4),
    sample(&[b"##", b"##"], Item::Planks, Item::CraftingTable, 1),
    sample(&[b"###", b" | ", b" | "], Item::Planks, Item::WoodPick, 1),
    sample(&[b"###", b" | ", b" | "], Item::Stone, Item::StonePick, 1),
    sample(&[b"##", b"#|", b" |"], Item::Planks, Item::WoodAxe, 1),
    sample(&[b"##", b"#|", b" |"], Item::Stone, Item::StoneAxe, 1),
    sample(&[b"#", b"|", b"|"], Item::Planks, Item::WoodShovel, 1),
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
}

impl ShapelessRecipe {
    fn matches(&self, grid: &[Option<Stack>; 9], occupied: u16) -> bool {
        if self.ingredients.len() != occupied.count_ones() as usize {
            return false;
        }
        let mut remaining = occupied;
        for ingredient in self.ingredients {
            let Some(index) = grid.iter().enumerate().position(|(index, slot)| {
                remaining & (1 << index) != 0
                    && slot.is_some_and(|stack| ingredient.matches(stack.item))
            }) else {
                return false;
            };
            remaining &= !(1 << index);
        }
        true
    }
}

const WOODEN_WATER_CUP: Ingredient = Ingredient::Any(&[Item::WaterCup, Item::BoiledWaterCup]);

const T0_SHAPELESS: &[ShapelessRecipe] = {
    use Ingredient::One;
    use Item::*;
    &[
        ShapelessRecipe {
            ingredients: &[One(GrassFiber), One(GrassFiber)],
            output: Stack::new(GrassCord, 1),
        },
        ShapelessRecipe {
            ingredients: &[One(Pebble), One(Stick), One(GrassCord)],
            output: Stack::new(CrudeStoneTool, 1),
        },
        ShapelessRecipe {
            ingredients: &[One(Clay), One(Clay), One(Sand)],
            output: Stack::new(WetPot, 1),
        },
        ShapelessRecipe {
            ingredients: &[One(Dirt), One(Sand), WOODEN_WATER_CUP],
            output: Stack::new(WetAdobe, 2),
        },
        ShapelessRecipe {
            ingredients: &[One(Clay), One(Sand)],
            output: Stack::new(WetBrick, 2),
        },
    ]
};

const T0_PATTERNS: &[GridRecipe] = &[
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
    sample(&[b"#%"], Item::StrippedLog, Item::Planks, 4),
    sample(&[b"#%"], Item::StrippedBirchLog, Item::BirchPlanks, 4),
    sample(&[b"#!"], Item::StrippedLog, Item::Cup, 2),
    sample(&[b"#!"], Item::StrippedBirchLog, Item::Cup, 2),
    sample(&[b"#!"], Item::Planks, Item::Cup, 1),
    sample(&[b"#"], Item::Clay, Item::WetJar, 1),
    sample(&[b"|&", b" |"], Item::Stick, Item::FireDrill, 1),
    sample(&[b"|||", b" & "], Item::Stick, Item::CookingRack, 1),
    sample(&[b"ddd", b"#d#"], Item::Planks, Item::StrawBed, 1),
    sample(&[b"#", b"#"], Item::Planks, Item::Stick, 4),
    sample(&[b"##", b"##"], Item::Planks, Item::WoodenBox, 1),
    sample(&[b"#&#", b"# #"], Item::Planks, Item::FarmTable, 1),
    sample(
        &[b"# ", b"& ", b"||"],
        Item::Pebble,
        Item::StoneFishingSpear,
        1,
    ),
    sample(&[b"##", b"& "], Item::Planks, Item::CuttingBoard, 1),
    sample(&[b"#|#", b"#|#"], Item::Planks, Item::WoodFence, 3),
    sample(&[b"|#|", b"|#|"], Item::Planks, Item::FenceGate, 1),
    sample(&[b" r ", b"&|&", b" | "], Item::Stone, Item::StoneHammer, 1),
    sample(&[b" #", b"#&", b"| "], Item::Pebble, Item::StoneChisel, 1),
    sample(&[b"rh"], Item::Stone, Item::Pebble, 2),
    sample(&[b"rc"], Item::Stone, Item::StoneWaymarker, 1),
    sample(
        &[b" # ", b"r r", b" r "],
        Item::Pebble,
        Item::StoneMortar,
        1,
    ),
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
    let grids = [
        (2, "Backpack", None),
        (3, "Workbench", Some(Item::CraftingTable)),
    ];
    for (edge, title, station) in grids {
        for rule in patterns.iter().filter(|rule| rule.fits(edge)) {
            let duration = stone_age.then(|| work_ticks(rule.output.item));
            entries.push(guide::grid_entry(
                title,
                rule.grid(edge),
                rule.output,
                station,
                duration,
            ));
            if stone_age && rule.output.item == Item::Cup {
                let mut bowl = guide::grid_entry(
                    title,
                    rule.grid(edge),
                    Stack::new(Item::Bowl, rule.output.count),
                    station,
                    duration,
                );
                bowl.note = "下单前右键产物格，切换木杯或木碗。";
                entries.push(bowl);
            }
        }
        if stone_age {
            for rule in T0_SHAPELESS
                .iter()
                .filter(|rule| rule.ingredients.len() <= edge * edge)
            {
                let mut cells = [None; 9];
                for (i, &ingredient) in rule.ingredients.iter().enumerate() {
                    cells[i / edge * 3 + i % edge] = Some(ingredient);
                }
                let mut entry = guide::grid_entry(
                    title,
                    Grid { cells, edge },
                    rule.output,
                    station,
                    Some(work_ticks(rule.output.item)),
                );
                entry.note = "无序合成，材料可放在任意格。";
                entries.push(entry);
            }
        }
    }
    if stone_age {
        let diagram = |items: &[Item], edge| {
            let mut cells = [None; 9];
            for (i, &item) in items.iter().enumerate() {
                cells[i / edge * 3 + i % edge] = Some(Ingredient::One(item));
            }
            Grid { cells, edge }
        };
        for (title, input, output, station, width) in [
            (
                "Save soybean seed",
                &[FARM_SEED_INPUT][..],
                Item::Seeds,
                Item::FarmTable,
                3,
            ),
            (
                "Prepare a fruit plate",
                &PLATE_PARTS[..],
                Item::FruitPlate,
                Item::FarmTable,
                3,
            ),
            (
                "Grind wheat",
                &[MORTAR_INPUT][..],
                MORTAR_OUTPUT,
                Item::StoneMortar,
                1,
            ),
        ] {
            let mut entry = guide::grid_entry(
                title,
                diagram(input, width),
                Stack::new(output, 1),
                Some(station),
                Some(work_ticks(output)),
            );
            if station == Item::FarmTable {
                entry.note = if output == Item::Seeds {
                    "任意一格放入大豆，可留同品系的种子。"
                } else {
                    ""
                };
            }
            entries.push(entry);
        }
        use guide::{
            Method::Processing,
            Part,
            Role::{Input, Product, Station},
        };
        let mut cross = Entry::from_rule(
            Processing,
            "农作台配种",
            "workbench.rs",
            vec![
                Part::one(Input, Item::Seeds, 2),
                Part::one(Station, Item::FarmTable, 1),
                Part::one(Product, Item::Seeds, 1),
            ],
        );
        cross.ticks = Some(work_ticks(Item::Seeds));
        cross.note = "同种作物的两个不同品系按顺序放入，先读到的种子作为主亲本。成品保留配种记录，实际栽种和采收可揭示田间表现。";
        entries.push(cross);
    }
    entries
}

impl CraftingInventory {
    pub fn is_stone_age(&self) -> bool {
        self.stone_age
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
        Some((self.batch_count(result), work_ticks(result.item)))
    }

    fn batch_count(&self, result: Stack) -> u16 {
        self.grid
            .iter()
            .flatten()
            .map(|stack| {
                if self.stone_age && keeps_tool(result.item, stack.item) {
                    stack.remaining_durability().unwrap_or(0)
                } else {
                    stack.count
                }
            })
            .min()
            .unwrap_or(0)
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.cursor
    }

    pub(crate) fn spend_cursor_item(&mut self) {
        Stack::take_from(&mut self.cursor, 1);
    }

    pub fn equipment(&self) -> &[Option<Stack>; 4] {
        &self.equipment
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
            && self.offhand.is_none()
    }

    pub(crate) fn is_default(&self) -> bool {
        !self.stone_age && self.is_empty()
    }

    pub(crate) fn select_other_vessel(&mut self, station: CraftingStation) -> bool {
        if self
            .result(station)
            .is_some_and(|stack| matches!(stack.item, Item::Cup | Item::Bowl))
        {
            self.carve_bowl = !self.carve_bowl;
            return true;
        }
        false
    }

    pub(crate) fn valid(&self) -> bool {
        self.grid
            .iter()
            .copied()
            .chain([self.cursor, self.offhand])
            .flatten()
            .all(Stack::valid)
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

    pub(crate) fn take_all(&mut self) -> impl Iterator<Item = Stack> + use<> {
        let stored = std::mem::take(self);
        self.stone_age = stored.stone_age;
        [stored.cursor, stored.offhand]
            .into_iter()
            .chain(stored.grid)
            .chain(stored.equipment)
            .flatten()
    }

    fn active(index: usize, edge: usize) -> bool {
        index % 3 < edge && index / 3 < edge
    }

    pub fn result(&self, station: CraftingStation) -> Option<Stack> {
        if matches!(station, CraftingStation::Mortar(_)) {
            return (self.stone_age
                && self.grid[0].is_some_and(|stack| stack.item == MORTAR_INPUT)
                && self.grid[1..].iter().all(Option::is_none))
            .then_some(Stack::new(MORTAR_OUTPUT, 1));
        }
        if matches!(station, CraftingStation::FarmTable(_)) {
            if !self.stone_age {
                return None;
            }
            let mut ingredients = self.grid.iter().flatten().copied();
            let first = ingredients.next()?;
            return match (ingredients.next(), ingredients.next(), ingredients.next()) {
                (None, None, None) if first.item == FARM_SEED_INPUT => {
                    first.soybean_line().map(|line| Stack::seeds(line, 1))
                }
                (Some(second), None, None) => first
                    .seed_line()?
                    .cross(second.seed_line()?)
                    .map(|line| Stack::seeds(line, 1)),
                (Some(second), Some(third), None)
                    if PLATE_PARTS
                        .iter()
                        .all(|item| [first.item, second.item, third.item].contains(item)) =>
                {
                    Some(Stack::new(Item::FruitPlate, 1))
                }
                _ => None,
            };
        }
        let edge = station.edge();
        let mut occupied = 0;
        let mut min = [3; 2];
        let mut max = [0; 2];
        for (i, _) in self
            .grid
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.is_some())
        {
            if !Self::active(i, edge) {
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
                recipe.rows.len() == height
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
            .map(|recipe| {
                if self.stone_age && self.carve_bowl && recipe.output.item == Item::Cup {
                    Stack::new(Item::Bowl, recipe.output.count)
                } else {
                    recipe.output
                }
            });
        shaped.or_else(|| {
            self.stone_age.then_some(())?;
            T0_SHAPELESS
                .iter()
                .find(|recipe| recipe.matches(&self.grid, occupied))
                .map(|recipe| recipe.output)
        })
    }

    pub(crate) fn apply(
        &mut self,
        bag: &mut Inventory,
        mut container: Option<&mut [Option<Stack>]>,
        station: CraftingStation,
        action: SlotAction,
    ) -> Result<(), &'static str> {
        let edge = station.edge();
        let furnace = matches!(station, CraftingStation::Furnace(_));
        let accepts_insert = |i| !furnace || i < 2;
        let index = |slot| match (station, slot) {
            (_, InventorySlot::Chest(i)) if i < station.storage_rows() * 9 => Some(i),
            (CraftingStation::Furnace(_), InventorySlot::Furnace(i)) => Some(i),
            _ => None,
        };
        match action {
            SlotAction::Click(InventorySlot::Result, _) => {
                let result = self
                    .result(station)
                    .ok_or("The grid has no matching recipe")?;
                let mut cursor = [self.cursor];
                if deposit_to(&mut cursor, result) != 0 {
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
                    if let Some(entry) = bag.slot_mut(i)
                        && let Some(stack) = *entry
                    {
                        let target = if furnace {
                            let i = usize::from(stack.item.fuel_ticks().is_some());
                            &mut slots[i..=i]
                        } else {
                            slots
                        };
                        let left = deposit_to(target, stack);
                        *entry = (left != 0).then(|| stack.with_count(left));
                    }
                } else if let Some(gear) = bag.held(i).and_then(|s| s.item.equipment_slot())
                    && self.equipment[gear].is_none()
                {
                    self.equipment[gear] = bag.slot_mut(i).unwrap().take();
                } else {
                    bag.move_to_other_section(i);
                }
            }
            SlotAction::Quick(slot @ (InventorySlot::Chest(_) | InventorySlot::Furnace(_))) => {
                let entry = index(slot)
                    .and_then(|i| container.and_then(|slots| slots.get_mut(i)))
                    .ok_or("Container slot unavailable")?;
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
            SlotAction::Quick(InventorySlot::Grid(i)) if Self::active(i, edge) => {
                if let Some(stack) = &mut self.grid[i] {
                    stack.count = bag.deposit(*stack);
                    if stack.count == 0 {
                        self.grid[i] = None;
                    }
                }
            }
            SlotAction::Click(InventorySlot::Furnace(2), right) if furnace => {
                let output = container
                    .and_then(|slots| slots.get_mut(2))
                    .ok_or("Furnace output unavailable")?;
                if self.cursor.is_none() {
                    click(output, &mut self.cursor, right);
                } else if let Some(stack) = *output {
                    let offered = if right { stack.single() } else { stack };
                    let left = deposit_to(std::slice::from_mut(&mut self.cursor), offered);
                    Stack::take_from(output, offered.count - left);
                }
            }
            SlotAction::Click(slot, right) => {
                let entry = match slot {
                    InventorySlot::Bag(i) => bag.slot_mut(i),
                    InventorySlot::Grid(i) if Self::active(i, edge) => self.grid.get_mut(i),
                    InventorySlot::Chest(_) | InventorySlot::Furnace(_) => {
                        index(slot).and_then(|i| container.and_then(|slots| slots.get_mut(i)))
                    }
                    InventorySlot::Offhand => Some(&mut self.offhand),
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
                click(entry, &mut self.cursor, right);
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
                InventorySlot::Grid(i) if Self::active(i, edge) => {
                    std::mem::swap(&mut self.grid[i], bag.slot_mut(selected).unwrap());
                }
                InventorySlot::Chest(_) | InventorySlot::Furnace(_) => {
                    let entry = index(slot)
                        .filter(|&i| accepts_insert(i) || bag.held(selected).is_none())
                        .and_then(|i| container.and_then(|slots| slots.get_mut(i)))
                        .ok_or("Container slot unavailable")?;
                    std::mem::swap(entry, bag.slot_mut(selected).unwrap());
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
            SlotAction::Drag {
                bag: bag_mask,
                grid: grid_mask,
                container: container_mask,
                one_each,
            } => {
                let Some(mut held) = self.cursor else {
                    return Ok(());
                };
                let mut targets: Vec<_> = (0..bag.slots().len())
                    .filter(|i| bag_mask & (1_u64 << i) != 0 && accepts(bag.slots()[*i], held))
                    .map(InventorySlot::Bag)
                    .collect();
                targets.extend(
                    (0..9)
                        .filter(|&i| {
                            Self::active(i, edge)
                                && grid_mask & (1_u16 << i) != 0
                                && accepts(self.grid[i], held)
                        })
                        .map(InventorySlot::Grid),
                );
                if let Some(slots) = container.as_deref() {
                    let slot = if furnace {
                        InventorySlot::Furnace
                    } else {
                        InventorySlot::Chest
                    };
                    targets.extend(
                        (0..slots.len())
                            .filter(|&i| {
                                container_mask & (1_u32 << i) != 0
                                    && accepts_insert(i)
                                    && accepts(slots[i], held)
                            })
                            .map(slot),
                    );
                }
                if targets.is_empty() {
                    return Ok(());
                }
                let per_slot = if one_each {
                    1
                } else {
                    held.count / targets.len() as u16
                };
                for target in targets {
                    let entry = match target {
                        InventorySlot::Bag(i) => bag.slot_mut(i).unwrap(),
                        InventorySlot::Grid(i) => &mut self.grid[i],
                        InventorySlot::Chest(i) | InventorySlot::Furnace(i) => {
                            &mut container.as_deref_mut().unwrap()[i]
                        }
                        _ => unreachable!(),
                    };
                    let occupied = entry.map_or(0, |stack| stack.count);
                    let moved = held
                        .count
                        .min(per_slot)
                        .min(held.item.capacity() - occupied);
                    if moved != 0 {
                        deposit_to(std::slice::from_mut(entry), held.with_count(moved));
                        held.count -= moved;
                    }
                }
                self.cursor = (held.count != 0).then_some(held);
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
                stack.count -= 1;
                if stack.count == 0 {
                    *slot = None;
                }
            }
        }
    }
}

pub(crate) fn keeps_tool(output: Item, tool: Item) -> bool {
    matches!(
        (output, tool),
        (
            Item::Planks | Item::BirchPlanks,
            Item::CrudeStoneTool | Item::StoneAxe
        ) | (Item::Cup | Item::Bowl, Item::StoneKnife)
            | (Item::Pebble, Item::StoneHammer)
            | (Item::StoneWaymarker, Item::StoneChisel)
    )
}

pub(crate) fn returns_empty_cup(output: Item) -> bool {
    output == Item::WetAdobe
}

fn return_to_bag(entry: &mut Option<Stack>, bag: &mut Inventory) {
    if let Some(stack) = entry {
        stack.count = bag.deposit(*stack);
        if stack.count == 0 {
            *entry = None;
        }
    }
}

fn accepts(entry: Option<Stack>, held: Stack) -> bool {
    entry.is_none_or(|stack| stack.can_merge(held) && stack.count < stack.item.capacity())
}

fn click(entry: &mut Option<Stack>, cursor: &mut Option<Stack>, right: bool) {
    if let Some(mut held) = *cursor {
        if accepts(*entry, held) {
            let occupied = entry.map_or(0, |stack| stack.count);
            let moved = held.count.min(if right {
                1
            } else {
                held.item.capacity() - occupied
            });
            *entry = Some(held.with_count(occupied + moved));
            held.count -= moved;
            *cursor = (held.count != 0).then_some(held);
        } else if !right
            && entry.is_some_and(|stack| !stack.can_merge(held) || stack.item.capacity() == 1)
        {
            std::mem::swap(entry, cursor);
        }
    } else if let Some(mut stack) = *entry {
        let moved = if right {
            stack.count.div_ceil(2)
        } else {
            stack.count
        };
        *cursor = Some(stack.with_count(moved));
        stack.count -= moved;
        *entry = (stack.count != 0).then_some(stack);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn farm_cross_keeps_the_ordered_parent_record_during_timed_work() {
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
        let mut job = BenchWork::submit_at(station, &mut crafting, false).unwrap();
        assert!(job.is_crossbreeding());
        for _ in 0..17 {
            job.tick();
        }
        let mut restored = job.clone();
        assert!(restored.valid());
        for _ in 17..restored.duration() {
            restored.tick();
        }
        assert_eq!(restored.output.unwrap().seed_line(), Some(a));
        assert!(restored.grid().iter().all(Option::is_none));
        assert!(restored.is_crossbreeding());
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
    fn stone_age_carves_the_selected_vessel_without_consuming_the_knife() {
        let at = BlockPosition([1, 1, 1]);
        let mut grid = CraftingInventory::default();
        grid.begin_stone_age();
        grid.grid[0] = Some(Stack::new(Item::StrippedBirchLog, 1));
        grid.grid[1] = Some(Stack::new(Item::StoneKnife, 1));
        assert_eq!(
            grid.result(CraftingStation::Table(at)),
            Some(Stack::new(Item::Cup, 2))
        );
        assert!(grid.select_other_vessel(CraftingStation::Table(at)));
        let mut work = BenchWork::submit(at, &mut grid, true).unwrap();
        for _ in 0..80 {
            work.tick();
        }
        assert_eq!(work.output, Some(Stack::new(Item::Bowl, 2)));
        let remaining: Vec<_> = work.cancel().collect();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].remaining_durability(), Some(31));
    }

    #[test]
    fn mixing_adobe_returns_only_the_cups_used_by_finished_batches() {
        let at = BlockPosition([1, 1, 1]);
        let mut grid = CraftingInventory::default();
        grid.begin_stone_age();
        for (i, item) in [(0, Item::Dirt), (1, Item::Sand), (4, Item::WaterCup)] {
            grid.grid[i] = Some(Stack::new(item, 2));
        }
        let mut work = BenchWork::submit(at, &mut grid, true).unwrap();
        for _ in 0..80 {
            work.tick();
        }
        assert!(work.valid());
        let unused: Vec<_> = work.cancel().collect();
        assert_eq!(unused.len(), 3);
        assert!(unused.contains(&Stack::new(Item::WaterCup, 1)));
        let mut bag = Inventory::default();
        work.take_output(&mut grid, &mut bag, true).unwrap();
        assert_eq!(bag.count(Item::WetAdobe), 2);
        assert_eq!(bag.count(Item::Cup), 1);
        assert!(work.valid());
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
    fn birch_logs_keep_their_material_and_birch_planks_work_in_common_recipes() {
        let mut grid = CraftingInventory::default();
        grid.grid[0] = Some(Stack::new(Item::BirchLog, 1));
        assert_eq!(
            grid.result(CraftingStation::Player),
            Some(Stack::new(Item::BirchPlanks, 4))
        );

        grid.grid[0] = Some(Stack::new(Item::BirchPlanks, 1));
        grid.grid[3] = Some(Stack::new(Item::Planks, 1));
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
            Some(Stack::new(Item::Planks, 4))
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
        assert_eq!(bag.count(Item::Planks), 12);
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
    fn chest_quick_transfer_and_drag_preserve_item_counts() {
        let station = CraftingStation::Chest(BlockPosition([5, 1, 5]));
        let mut work = CraftingInventory::default();
        let mut bag = Inventory::default();
        let mut chest = [None; 27];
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
            SlotAction::Click(InventorySlot::Chest(0), false),
        )
        .unwrap();
        work.apply(
            &mut bag,
            Some(&mut chest),
            station,
            SlotAction::Drag {
                bag: 0,
                grid: 0,
                container: (1 << 25) | (1 << 26),
                one_each: false,
            },
        )
        .unwrap();
        assert!(work.cursor().is_none());
        assert_eq!(chest[26], Some(Stack::new(Item::Coal, 3)));
        work.apply(
            &mut bag,
            Some(&mut chest),
            station,
            SlotAction::Quick(InventorySlot::Chest(26)),
        )
        .unwrap();
        assert_eq!(bag.count(Item::Coal), 3);
        assert_eq!(
            chest.iter().flatten().map(|stack| stack.count).sum::<u16>(),
            3
        );
    }
}
