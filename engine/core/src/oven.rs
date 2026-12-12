use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockPosition, BlockState, DenseSection, HorizontalFacing, MultiblockBlueprint,
    MultiblockDefinition, MultiblockPort, RayHit, World,
    content::{
        BRICK_OVEN, BRICK_OVEN_LAST, BRICK_OVEN_LIT, FIRED_BRICKS, Item, REFRACTORY_BRICKS, Stack,
        is_solid, vertical_bounds,
    },
    environment::cool_worksite,
    food_freshness::{FoodBook, Storage},
    guide::{Entry, Method, Part, Phase, Role},
};

const MOUTH: MultiblockPort = MultiblockPort {
    id: "oven_mouth",
    offset: [0; 3],
    face: [0, 0, -1],
    requires_air: true,
};
const FLUE: MultiblockPort = MultiblockPort {
    id: "oven_flue",
    offset: [0, 1, 1],
    face: [0, 1, 0],
    requires_air: true,
};

const OVEN: MultiblockDefinition<9> = MultiblockDefinition {
    id: "sandbox:brick_oven",
    controller_block: BRICK_OVEN,
    controller_item: Item::BrickOven,
    shell_block: FIRED_BRICKS,
    shell: [
        [-1, 0, 0],
        [1, 0, 0],
        [-1, 0, 1],
        [1, 0, 1],
        [-1, 1, 0],
        [0, 1, 0],
        [1, 1, 0],
        [-1, 1, 1],
        [1, 1, 1],
    ],
    ports: &[MOUTH, FLUE],
};
const LINING: [([i32; 3], BlockState); 2] = [
    ([-1, 0, 1], REFRACTORY_BRICKS),
    ([1, 0, 1], REFRACTORY_BRICKS),
];
const CLEAR: [[i32; 3]; 4] = [[0, 0, -1], [0, 0, 1], FLUE.offset, [0, 2, 1]];
const FUEL: &[Item] = &{
    let mut items = [Item::Charcoal; crate::content::RAW_LOGS.len() + 1];
    let mut index = 0;
    while index < crate::content::RAW_LOGS.len() {
        items[index] = crate::content::RAW_LOGS[index];
        index += 1;
    }
    items
};
const TINDER: &[Item] = &[Item::Bark, Item::T0Leaf];
const MAX_FUEL: u16 = 8;
const OVEN_LIMIT: u16 = 285;
const HANDLING: u16 = 70;

pub fn blueprint() -> MultiblockBlueprint {
    MultiblockBlueprint {
        overrides: &LINING,
        ..OVEN.blueprint()
    }
}

pub fn facing(state: BlockState) -> Option<(HorizontalFacing, bool)> {
    let index = state.checked_sub(BRICK_OVEN)?;
    (state <= BRICK_OVEN_LAST).then(|| (HorizontalFacing::ALL[(index % 4) as usize], index >= 4))
}

pub(crate) fn is_core(state: BlockState) -> bool {
    (BRICK_OVEN..=BRICK_OVEN_LAST).contains(&state)
}

#[derive(Clone, Copy)]
struct BakeRecipe {
    input: Item,
    output: Item,
    temperature: u16,
    seconds: u16,
}

const RECIPES: &[BakeRecipe] = &[
    BakeRecipe {
        input: Item::WheatDough,
        output: Item::Bread,
        temperature: 180,
        seconds: 45,
    },
    BakeRecipe {
        input: Item::StrawberryPastryDough,
        output: Item::StrawberryPastry,
        temperature: 195,
        seconds: 55,
    },
    BakeRecipe {
        input: Item::GrainPotatoDough,
        output: Item::GrainPotatoCrisp,
        temperature: 175,
        seconds: 60,
    },
    BakeRecipe {
        input: Item::BoiledMixedBeans,
        output: Item::CrispMixedBeans,
        temperature: 170,
        seconds: 45,
    },
    BakeRecipe {
        input: Item::VegetableMushroomMix,
        output: Item::DriedVegetableMushrooms,
        temperature: 160,
        seconds: 75,
    },
    BakeRecipe {
        input: Item::RationDough,
        output: Item::BakedRation,
        temperature: 165,
        seconds: 120,
    },
    BakeRecipe {
        input: Item::BeanFlatbreadDough,
        output: Item::BeanFlatbread,
        temperature: 180,
        seconds: 50,
    },
    BakeRecipe {
        input: Item::VegetableCrispDough,
        output: Item::VegetableCrisp,
        temperature: 175,
        seconds: 50,
    },
];

fn recipe(input: Item) -> Option<BakeRecipe> {
    RECIPES.iter().copied().find(|recipe| recipe.input == input)
}

fn fuel_seconds(item: Item) -> u16 {
    match item {
        wood if wood.is_raw_log() => 130,
        Item::Charcoal => 180,
        _ => 0,
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct BrickOven {
    pub center: BlockPosition,
    facing: HorizontalFacing,
    fuel: Option<Stack>,
    tinder: Option<Item>,
    remaining_fuel: u16,
    temperature: u16,
    lit: bool,
    charge: Option<Stack>,
    output: Option<Stack>,
    elapsed: u16,
}

pub struct OvenView {
    pub status: &'static str,
    pub shell: (u8, u8),
    pub temperature: u16,
    pub progress: Option<f32>,
    pub remaining_fuel: u16,
    pub slots: [Option<Stack>; 4],
}

impl OvenView {
    pub(crate) fn describe(self, view: &mut crate::inspection::BlockInspection) {
        view.text(self.status);
        view.temperature(f32::from(self.temperature));
        view.progress(None, self.progress);
        view.details
            .push(crate::inspection::InspectionDetail::Ratio {
                label: "炉壳",
                current: u32::from(self.shell.0),
                maximum: u32::from(self.shell.1),
            });
        if self.remaining_fuel != 0 {
            view.details
                .push(crate::inspection::InspectionDetail::Duration {
                    label: "剩余燃烧时间",
                    seconds: self.remaining_fuel,
                });
        }
        view.items(self.slots, false);
    }
}

impl BrickOven {
    pub(crate) fn new(center: BlockPosition, facing: HorizontalFacing) -> Self {
        Self {
            center,
            facing,
            fuel: None,
            tinder: None,
            remaining_fuel: 0,
            temperature: 20,
            lit: false,
            charge: None,
            output: None,
            elapsed: 0,
        }
    }

    pub(crate) fn state(self) -> BlockState {
        (if self.lit { BRICK_OVEN_LIT } else { BRICK_OVEN }) + self.facing as BlockState
    }

    pub(crate) fn at(self, hit: RayHit) -> bool {
        hit.block == self.center && hit.face == self.facing.front()
    }

    fn local(self, delta: [i32; 3]) -> Option<BlockPosition> {
        self.center.checked_offset(self.facing.rotate(delta))
    }

    pub(crate) fn loaded(self, world: &World<DenseSection>) -> bool {
        self.footprint()
            .chain(CLEAR.into_iter().filter_map(|delta| self.local(delta)))
            .all(|at| world.block(at).is_some())
    }

    pub(crate) fn footprint(self) -> impl Iterator<Item = BlockPosition> {
        blueprint()
            .cells()
            .filter_map(move |(part, _)| self.local(part))
    }

    fn shell_blocks(self, world: &World<DenseSection>) -> u8 {
        blueprint()
            .cells()
            .skip(1)
            .filter(|&(part, state)| {
                self.local(part).and_then(|at| world.terrain_block(at)) == Some(state)
            })
            .count() as u8
    }

    fn formed(self, world: &World<DenseSection>) -> bool {
        self.shell_blocks(world) == OVEN.shell.len() as u8
            && CLEAR
                .into_iter()
                .all(|part| self.local(part).and_then(|at| world.block(at)) == Some(AIR))
            && [-1, 0, 1].into_iter().all(|x| {
                [0, 1].into_iter().all(|z| {
                    self.local([x, -1, z])
                        .and_then(|at| world.block(at))
                        .is_some_and(|state| is_solid(state) && vertical_bounds(state)[1] == 1.0)
                })
            })
    }

    pub(crate) fn check_front(
        self,
        hit: RayHit,
        world: &World<DenseSection>,
    ) -> Result<(), &'static str> {
        if !self.at(hit) {
            return Err("请正对砖炉开口");
        }
        if !self.formed(world) {
            return Err("检查炉壳、支撑、炉口和烟道");
        }
        Ok(())
    }

    pub(crate) fn insert(
        &mut self,
        stack: Stack,
        food: &mut FoodBook,
    ) -> Result<&'static str, &'static str> {
        if FUEL.contains(&stack.item) {
            let fuel = self.fuel.get_or_insert(stack.with_count(0));
            if !fuel.can_merge(stack) || fuel.count == MAX_FUEL {
                return Err("同种燃料已满，或炉内还有另一种燃料");
            }
            fuel.count += 1;
            return Ok("砖炉已装一份燃料");
        }
        if TINDER.contains(&stack.item) {
            if self.lit || self.tinder.is_some() {
                return Err("砖炉已有引火料或正在燃烧");
            }
            self.tinder = Some(stack.item);
            return Ok("砖炉已装引火料");
        }
        if recipe(stack.item).is_none() {
            return Err("砖炉使用已成形的面团");
        }
        if self.charge.is_some() || self.output.is_some() {
            return Err("先取出已有的一炉");
        }
        if !food.fresh_enough(stack) {
            return Err("面团已腐败");
        }
        self.charge = Some(food.relocate(stack.single(), Storage::Air(self.center)));
        Ok("已送入一份面团")
    }

    pub(crate) fn ignite(&mut self) -> Result<&'static str, &'static str> {
        if self.lit || self.tinder.is_none() || (self.remaining_fuel == 0 && self.fuel.is_none()) {
            return Err("为冷炉装燃料和引火料后点火");
        }
        self.tinder = None;
        self.start_fuel();
        self.lit = true;
        Ok("砖炉已点燃")
    }

    fn start_fuel(&mut self) {
        if self.remaining_fuel != 0 {
            return;
        }
        if let Some(stack) = self.fuel {
            self.remaining_fuel = fuel_seconds(stack.item);
            Stack::take_from(&mut self.fuel, 1);
        }
    }

    pub(crate) fn advance(
        &mut self,
        world: &World<DenseSection>,
        ambient: i16,
        food: &mut FoodBook,
    ) {
        let formed = self.formed(world);
        if !formed {
            self.lit = false;
        }
        if self.lit {
            self.start_fuel();
        }
        if self.lit && self.remaining_fuel != 0 {
            self.temperature = (self.temperature + 18).min(OVEN_LIMIT);
            self.remaining_fuel -= 1;
            if self.remaining_fuel == 0 && self.fuel.is_none() {
                self.lit = false;
            }
        } else {
            self.temperature = cool_worksite(self.temperature, ambient);
        }
        let Some(input) = self.charge else { return };
        let Some(rule) = recipe(input.item) else {
            return;
        };
        if !formed || self.temperature < rule.temperature || !food.fresh_enough(input) {
            return;
        }
        self.elapsed += 1;
        if self.elapsed >= rule.seconds {
            let baked = food.prepare_raw(input, Stack::new(rule.output, 1));
            self.output = Some(food.relocate(baked, Storage::Air(self.center)));
            self.charge = None;
            self.elapsed = 0;
        }
    }

    pub(crate) fn takeable(self) -> Option<Stack> {
        self.output
    }

    pub(crate) fn clear_output(&mut self) {
        self.output = None;
    }

    pub(crate) fn remove_raw(&mut self) -> Option<Stack> {
        self.elapsed = 0;
        self.charge.take()
    }

    pub(crate) fn view(self, world: &World<DenseSection>) -> OvenView {
        let recipe = self.charge.and_then(|stack| recipe(stack.item));
        OvenView {
            status: if !self.formed(world) {
                "砖炉未成型或开口被堵"
            } else if self.output.is_some() {
                "已烤好，空手右键取出"
            } else if let Some(recipe) = recipe {
                if self.temperature >= recipe.temperature {
                    "烘烤中"
                } else {
                    "等待炉温"
                }
            } else if self.lit {
                "炉膛已点燃"
            } else {
                "空炉"
            },
            shell: (self.shell_blocks(world), OVEN.shell.len() as u8),
            temperature: self.temperature,
            progress: recipe.map(|rule| f32::from(self.elapsed) / f32::from(rule.seconds)),
            remaining_fuel: self.remaining_fuel
                + self
                    .fuel
                    .map_or(0, |stack| stack.count * fuel_seconds(stack.item)),
            slots: [
                self.charge,
                self.fuel,
                self.tinder.map(|item| Stack::new(item, 1)),
                self.output,
            ],
        }
    }

    pub(crate) fn extinguish(&mut self) -> bool {
        std::mem::take(&mut self.lit)
    }

    pub(crate) fn raw(self) -> Option<Stack> {
        self.charge
    }

    pub(crate) fn can_remove(self) -> bool {
        self.temperature <= HANDLING
    }

    pub(crate) fn contents(self) -> impl Iterator<Item = Stack> {
        [
            self.fuel,
            self.tinder.map(|item| Stack::new(item, 1)),
            self.charge,
            self.output,
        ]
        .into_iter()
        .flatten()
    }

    pub(crate) fn valid(self, food: &FoodBook) -> bool {
        self.remaining_fuel <= fuel_seconds(Item::Charcoal)
            && self.temperature <= OVEN_LIMIT
            && (!self.lit || self.remaining_fuel != 0 || self.fuel.is_some())
            && self
                .fuel
                .is_none_or(|fuel| FUEL.contains(&fuel.item) && fuel.count <= MAX_FUEL)
            && self.tinder.is_none_or(|item| TINDER.contains(&item))
            && match self.charge {
                Some(stack) => {
                    self.output.is_none()
                        && stack.count == 1
                        && recipe(stack.item).is_some_and(|rule| self.elapsed < rule.seconds)
                }
                None => self.elapsed == 0,
            }
            && self.output.is_none_or(|stack| {
                stack.count == 1 && RECIPES.iter().any(|rule| rule.output == stack.item)
            })
            && self
                .contents()
                .all(|stack| stack.valid() && food.valid(stack))
    }
}

pub(crate) fn guide(entries: &mut Vec<Entry>) {
    let mut structure = Entry::from_rule(
        Method::Processing,
        "搭建砖烤炉",
        "oven.rs",
        vec![
            Part::one(Role::Station, Item::BrickOven, 1),
            Part::one(
                Role::Input,
                Item::FiredBrick,
                (OVEN.shell.len() - LINING.len()) as u16,
            ),
            Part::one(Role::Input, Item::RefractoryBrick, LINING.len() as u16),
        ],
    );
    structure.structure = Some(blueprint());
    structure.note =
        "在平整的实心地面上搭两层炉壳。炉门前、炉门后的一格炉膛，以及后侧烟道都要留空。";
    entries.push(structure);

    for &rule in RECIPES {
        let mut entry = Entry::from_rule(
            Method::Processing,
            "用砖烤炉烘烤",
            "oven.rs",
            vec![
                Part::one(Role::Station, Item::BrickOven, 1),
                Part::one(Role::Input, rule.input, 1),
                Part::options(Role::Fuel, FUEL, 1),
                Part::options(Role::Input, TINDER, 1),
                Part::options(Role::Tool, &[Item::FireDrill, Item::Igniter], 1),
                Part::one(Role::Product, rule.output, 1),
            ],
        );
        entry.phases.push(Phase::Hold {
            seconds: rule.seconds,
            min_celsius: rule.temperature,
        });
        entry.note = "从炉口放入坯料和燃料，添引火料后点燃。达到所需温度后开始烘烤，温度不足时暂停。烤好后空手右键取出。";
        entries.push(entry);
    }
}
