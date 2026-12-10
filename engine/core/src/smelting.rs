use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{
    BlockPosition, BlockState,
    content::{FURNACE, Item, MODULE_SMELTER, Stack},
};

const ORE_INPUT: Item = Item::IronOre;
const INGOT_OUTPUT: Item = Item::Iron;
const ORIGINAL_TICKS: u16 = 200;
const EXPERIMENT_TICKS: u16 = 100;
const MAX_CYCLE_TICKS: u16 = 1200;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SmelterModule {
    pub revision: u32,
    pub state_schema: u16,
    pub cycle_ticks: u16,
}

impl SmelterModule {
    pub(crate) fn validate(self) -> Result<(), &'static str> {
        if self.state_schema != 1 {
            return Err("Smelter state schema must be 1");
        }
        if self.revision == 0 {
            return Err("Smelter revision must be positive");
        }
        if !(1..=MAX_CYCLE_TICKS).contains(&self.cycle_ticks) {
            return Err("Smelter cycle must be 1 to 1200 ticks");
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct SmeltingRules {
    iron_enabled: bool,
    module: Option<SmelterModule>,
}

impl SmeltingRules {
    pub(crate) fn for_world(stone_age: bool, module: Option<SmelterModule>) -> Self {
        Self {
            iron_enabled: !stone_age,
            module,
        }
    }

    pub(crate) fn iron_enabled(self) -> bool {
        self.iron_enabled
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Furnace {
    pub position: BlockPosition,
    #[serde(
        default,
        deserialize_with = "read_input",
        serialize_with = "write_input"
    )]
    pub input: Option<Stack>,
    pub fuel: Option<Stack>,
    pub output: u16,
    pub heat_left: u16,
    pub progress: u16,
    #[serde(default)]
    module_owned: bool,
    #[serde(default)]
    fast: bool,
    #[serde(default)]
    batch_ticks: Option<u16>,
}

fn read_input<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Stack>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum SavedInput {
        IronOre(u16),
        Stack(Stack),
    }
    Ok(match Option::<SavedInput>::deserialize(deserializer)? {
        Some(SavedInput::IronOre(count)) if count != 0 => Some(Stack::new(Item::IronOre, count)),
        Some(SavedInput::Stack(stack)) => Some(stack),
        _ => None,
    })
}

fn write_input<S: Serializer>(input: &Option<Stack>, serializer: S) -> Result<S::Ok, S::Error> {
    match input {
        Some(stack) if stack.item == Item::IronOre => serializer.serialize_u16(stack.count),
        Some(stack) => stack.serialize(serializer),
        None => serializer.serialize_u16(0),
    }
}

impl Furnace {
    pub const REQUIRED_TICKS: u16 = ORIGINAL_TICKS;

    pub(crate) fn new(position: BlockPosition, module_owned: bool) -> Self {
        Self {
            position,
            input: None,
            fuel: None,
            output: 0,
            heat_left: 0,
            progress: 0,
            module_owned,
            fast: false,
            batch_ticks: None,
        }
    }

    pub fn is_module_owned(&self) -> bool {
        self.module_owned
    }

    pub(crate) fn block_state(&self) -> BlockState {
        if self.module_owned {
            MODULE_SMELTER
        } else {
            FURNACE
        }
    }

    pub fn batch_ticks(&self) -> Option<u16> {
        // P2 saves used a fixed duration and did not record a batch policy.
        (self.progress > 0).then(|| self.batch_ticks.unwrap_or(ORIGINAL_TICKS))
    }

    pub fn slots(&self) -> [Option<Stack>; 3] {
        [
            self.input,
            self.fuel,
            (self.output != 0).then(|| Stack::new(INGOT_OUTPUT, self.output)),
        ]
    }

    pub fn input_count(&self) -> u16 {
        self.input.map_or(0, |stack| stack.count)
    }

    fn has_recipe(&self) -> bool {
        self.input.is_some_and(|stack| stack.item == ORE_INPUT)
    }

    pub(crate) fn update_slots(&mut self, [input, fuel, output]: [Option<Stack>; 3]) {
        if self.input.map(|stack| stack.item) != input.map(|stack| stack.item) {
            self.progress = 0;
            self.batch_ticks = None;
        }
        self.input = input;
        self.fuel = fuel;
        self.output = output.map_or(0, |stack| stack.count);
    }

    pub fn progress_fraction(&self, rules: SmeltingRules) -> Option<f32> {
        let batch = self.batch_ticks()?;
        self.next_cycle_ticks(rules)?;
        Some(f32::from(self.progress) / f32::from(batch))
    }

    pub fn next_cycle_ticks(&self, rules: SmeltingRules) -> Option<u16> {
        if !rules.iron_enabled() {
            None
        } else if self.module_owned {
            rules.module.map(|definition| definition.cycle_ticks)
        } else if self.fast {
            Some(EXPERIMENT_TICKS)
        } else {
            Some(ORIGINAL_TICKS)
        }
    }

    pub fn condition(&self, rules: SmeltingRules) -> &'static str {
        if !rules.iron_enabled() {
            "No matching recipe"
        } else if self.next_cycle_ticks(rules).is_none() {
            "Dormant"
        } else if self.output >= Item::Iron.capacity() {
            "Output full"
        } else if self.input.is_none() {
            "Waiting for ore"
        } else if !self.has_recipe() {
            "No matching recipe"
        } else if self.heat_left == 0 && self.fuel.and_then(|fuel| fuel.item.fuel_ticks()).is_none()
        {
            "Waiting for fuel"
        } else {
            "Processing"
        }
    }

    pub(crate) fn toggle_strategy(&mut self) -> Result<&'static str, &'static str> {
        if self.module_owned {
            return Err("Aim at a native furnace");
        }
        self.fast = !self.fast;
        Ok(if self.fast {
            "Native policy: fast"
        } else {
            "Native policy: original"
        })
    }

    pub(crate) fn valid(&self) -> bool {
        self.input.is_none_or(Stack::valid)
            && self.output <= 64
            && self.heat_left <= 1600
            && (!self.module_owned || !self.fast)
            && self.batch_ticks.is_none_or(|ticks| {
                ticks > 0
                    && ticks <= MAX_CYCLE_TICKS
                    && (self.module_owned || matches!(ticks, ORIGINAL_TICKS | EXPERIMENT_TICKS))
                    && self.progress > 0
            })
            && (self.progress == 0
                || (self.has_recipe()
                    && self
                        .batch_ticks()
                        .is_some_and(|ticks| self.progress < ticks)))
            && self.fuel.is_none_or(Stack::valid)
    }

    pub(crate) fn tick(&mut self, rules: SmeltingRules) {
        if !rules.iron_enabled() {
            self.heat_left = self.heat_left.saturating_sub(1);
            self.progress = 0;
            self.batch_ticks = None;
            return;
        }
        let Some(next_cycle_ticks) = self.next_cycle_ticks(rules) else {
            return;
        };
        let can_smelt = self.has_recipe() && self.output < Item::Iron.capacity();
        if self.heat_left == 0
            && can_smelt
            && let Some(ticks) = self.fuel.and_then(|fuel| fuel.item.fuel_ticks())
        {
            self.heat_left = ticks;
            Stack::take_from(&mut self.fuel, 1);
        }
        if self.heat_left == 0 {
            return;
        }
        self.heat_left -= 1;
        if !can_smelt {
            return;
        }
        let required = self.batch_ticks().unwrap_or(next_cycle_ticks);
        self.progress += 1;
        if self.progress == required {
            Stack::take_from(&mut self.input, 1);
            self.output += 1;
            self.progress = 0;
            self.batch_ticks = None;
        } else {
            self.batch_ticks = Some(required);
        }
    }
}

pub(crate) fn guide_entries(rules: SmeltingRules, entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method::Processing, Part, Role::*};
    if !rules.iron_enabled() {
        return;
    }
    let fuels = crate::content::catalog_items()
        .filter_map(|(_, item)| item)
        .filter(|item| item.fuel_ticks().is_some())
        .collect::<Vec<_>>();
    let parts = vec![
        Part::one(Input, ORE_INPUT, 1),
        Part::options(Fuel, &fuels, 0),
        Part::one(Product, INGOT_OUTPUT, 1),
    ];
    let mut native = Entry::from_rule(Processing, "Smelt iron", "smelting.rs", parts.clone());
    native.parts.push(Part::one(Station, Item::Furnace, 1));
    native.ticks = Some(ORIGINAL_TICKS);
    native.note =
        "The default furnace cycle is shown. Fuel burn time carries over between batches.";
    entries.push(native);
    if let Some(module) = rules.module {
        let mut modular = Entry::from_rule(
            Processing,
            "Smelt iron in the active module",
            "smelting.rs",
            parts,
        );
        modular.ticks = Some(module.cycle_ticks);
        entries.push(modular);
    }
}
