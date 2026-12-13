use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockPosition, BlockState, DenseSection, HorizontalFacing, MultiblockDefinition,
    MultiblockPort, RayHit, World,
    content::{
        BRICK_CHARCOAL_PIT, BRICK_CHARCOAL_PIT_COOLING, BRICK_CHARCOAL_PIT_COVERED,
        BRICK_CHARCOAL_PIT_LIT, BRICK_CHARCOAL_PIT_SEALED, CHARCOAL_COVER, CHARCOAL_EXPOSED,
        CHARCOAL_LIT, CHARCOAL_LOGS, FIRED_BRICKS, Item, Stack, brick_charcoal_pit,
    },
    environment::cool_worksite,
};

const COVER_SECONDS: u16 = 20;
const MAX_LOGS: usize = 4;
const BRICK_MAX_LOGS: usize = 16;

pub const BRICK_CHARCOAL_PIT_STRUCTURE: MultiblockDefinition<17> = MultiblockDefinition {
    id: "sandbox:brick_charcoal_pit",
    controller_block: BRICK_CHARCOAL_PIT,
    controller_item: Item::BrickCharcoalPit,
    shell_block: FIRED_BRICKS,
    shell: [
        [-1, -1, 0],
        [0, -1, 0],
        [1, -1, 0],
        [-1, -1, 1],
        [0, -1, 1],
        [1, -1, 1],
        [-1, 0, 0],
        [1, 0, 0],
        [-1, 0, 1],
        [0, 0, 1],
        [1, 0, 1],
        [-1, 1, 0],
        [0, 1, 0],
        [1, 1, 0],
        [-1, 1, 1],
        [0, 1, 1],
        [1, 1, 1],
    ],
    ports: &[MultiblockPort {
        id: "door",
        offset: [0; 3],
        face: [0, 0, -1],
        requires_air: true,
    }],
};

#[derive(Clone, Copy)]
pub(crate) struct BrickPit {
    pub position: BlockPosition,
    pub facing: HorizontalFacing,
}

impl BrickPit {
    pub fn at(position: BlockPosition, state: BlockState) -> Option<Self> {
        let (_, facing) = brick_charcoal_pit(state)?;
        Some(Self { position, facing })
    }

    pub fn from_placed(position: BlockPosition, world: &World<DenseSection>) -> Option<Self> {
        let structure = &BRICK_CHARCOAL_PIT_STRUCTURE;
        HorizontalFacing::ALL.into_iter().find_map(|facing| {
            std::iter::once([0; 3])
                .chain(structure.shell)
                .filter_map(|delta| {
                    position.checked_offset(facing.rotate(delta).map(|value| -value))
                })
                .filter_map(|at| Self::at(at, world.block(at)?))
                .find(|site| site.facing == facing && site.intact(world))
        })
    }

    pub fn accesses(self, hit: RayHit) -> bool {
        BRICK_CHARCOAL_PIT_STRUCTURE
            .clicked_port(self.position, self.facing, hit)
            .is_some()
    }

    pub fn count_shell(self, world: &World<DenseSection>) -> u32 {
        let structure = &BRICK_CHARCOAL_PIT_STRUCTURE;
        structure.matching_shell(self.position, self.facing, |position| {
            world.block(position) == Some(structure.shell_block)
        })
    }

    pub fn clear_door(self, world: &World<DenseSection>) -> bool {
        BRICK_CHARCOAL_PIT_STRUCTURE.ports_clear(self.position, self.facing, world)
    }

    pub fn loaded(self, world: &World<DenseSection>) -> bool {
        BRICK_CHARCOAL_PIT_STRUCTURE
            .shell_cells(self.position, self.facing)
            .is_some_and(|cells| {
                cells
                    .into_iter()
                    .chain(self.position.checked_offset(self.facing.front()))
                    .all(|position| world.block(position).is_some())
            })
    }

    pub fn intact(self, world: &World<DenseSection>) -> bool {
        self.count_shell(world) as usize == BRICK_CHARCOAL_PIT_STRUCTURE.shell.len()
            && self.clear_door(world)
    }

    pub fn idle_state(self) -> BlockState {
        BRICK_CHARCOAL_PIT + self.facing as BlockState
    }
}
const PIT_WOOD: &[Item] = &crate::content::ALL_LOGS;

fn carbonizing_seconds(logs: u16) -> u16 {
    120 + logs * 30
}
const HANDLING: u16 = 40;
const CHAR_TEMPERATURE: u16 = 360;
const MAX_HEAT: u16 = 420;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum Stage {
    Loading,
    Lighting,
    Covered,
    Stalled,
    Cooling,
    Ready,
    Exposed,
}

pub(crate) enum PitTransfer {
    None,
    Consume,
    WearDrill,
    Take(Stack),
    Collect(Stack),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct CharcoalPit {
    pub position: BlockPosition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brick_front: Option<[i32; 3]>,
    logs: Vec<Item>,
    stage: Stage,
    #[serde(default, deserialize_with = "deserialize_tinder")]
    tinder: Option<Item>,
    elapsed: u16,
    open_seconds: u16,
    temperature: u16,
}

fn deserialize_tinder<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Item>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum SavedTinder {
        Legacy(bool),
        Material(Option<Item>),
    }
    Ok(match SavedTinder::deserialize(deserializer)? {
        SavedTinder::Legacy(loaded) => loaded.then_some(Item::DryGrass),
        SavedTinder::Material(item) => item,
    })
}

pub struct CharcoalView {
    pub status: &'static str,
    pub temperature: u16,
    pub progress: Option<f32>,
    pub brick_load: Option<(u16, u16)>,
    pub contents: [Option<Stack>; 3],
}

impl CharcoalView {
    pub(crate) fn describe(self, view: &mut crate::inspection::BlockInspection) {
        view.text(self.status);
        view.temperature(f32::from(self.temperature));
        view.progress(None, self.progress);
        if let Some((current, maximum)) = self.brick_load {
            view.details
                .push(crate::inspection::InspectionDetail::Ratio {
                    label: "原木装量",
                    current: u32::from(current),
                    maximum: u32::from(maximum),
                });
        }
        view.items(self.contents, false);
    }
}

pub(crate) fn pit_log(item: Item) -> bool {
    PIT_WOOD.contains(&item)
}

impl CharcoalPit {
    pub(crate) fn temperature(&self) -> u16 {
        self.temperature
    }

    pub fn new(position: BlockPosition, wood: Item) -> Self {
        Self {
            position,
            brick_front: None,
            logs: vec![wood],
            stage: Stage::Loading,
            tinder: None,
            elapsed: 0,
            open_seconds: 0,
            temperature: 20,
        }
    }

    pub fn new_brick(site: BrickPit, wood: Item) -> Self {
        Self {
            brick_front: Some(site.facing.front()),
            ..Self::new(site.position, wood)
        }
    }

    pub fn brick_site(&self) -> Option<BrickPit> {
        Some(BrickPit {
            position: self.position,
            facing: HorizontalFacing::from_front(self.brick_front?)?,
        })
    }

    pub fn idle_state(&self) -> BlockState {
        self.brick_site().map_or(AIR, BrickPit::idle_state)
    }

    fn log_capacity(&self) -> usize {
        if self.brick_front.is_some() {
            BRICK_MAX_LOGS
        } else {
            MAX_LOGS
        }
    }

    pub fn site(hit: RayHit, world: &World<DenseSection>) -> Option<BlockPosition> {
        if hit.face != [0, 1, 0] {
            return None;
        }
        let position = hit.block.checked_offset(hit.face)?;
        let above = position.checked_offset([0, 1, 0])?;
        (world.block(position) == Some(AIR)
            && world.block(above) == Some(AIR)
            && Self::has_earth(position, world))
        .then_some(position)
    }

    fn has_earth(position: BlockPosition, world: &World<DenseSection>) -> bool {
        [[0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
            .into_iter()
            .all(|delta| {
                position
                    .checked_offset(delta)
                    .and_then(|at| world.block(at))
                    .is_some_and(crate::content::plantable_soil)
            })
    }

    pub fn state(&self) -> BlockState {
        if let Some(site) = self.brick_site() {
            let phase = match self.stage {
                Stage::Loading | Stage::Exposed => BRICK_CHARCOAL_PIT,
                Stage::Lighting => BRICK_CHARCOAL_PIT_LIT,
                Stage::Covered => BRICK_CHARCOAL_PIT_COVERED,
                Stage::Cooling => BRICK_CHARCOAL_PIT_COOLING,
                Stage::Stalled | Stage::Ready => BRICK_CHARCOAL_PIT_SEALED,
            };
            return phase + site.facing as BlockState;
        }
        match self.stage {
            Stage::Loading => CHARCOAL_LOGS,
            Stage::Lighting => CHARCOAL_LIT,
            Stage::Covered | Stage::Stalled | Stage::Cooling | Stage::Ready => CHARCOAL_COVER,
            Stage::Exposed => CHARCOAL_EXPOSED,
        }
    }

    fn duration(&self) -> u16 {
        carbonizing_seconds(self.logs.len() as u16)
    }

    pub fn valid(&self) -> bool {
        self.brick_front
            .is_none_or(|front| HorizontalFacing::from_front(front).is_some())
            && (1..=self.log_capacity()).contains(&self.logs.len())
            && self.logs.iter().copied().all(pit_log)
            && self.temperature <= MAX_HEAT
            && self.open_seconds <= COVER_SECONDS
            && self.elapsed <= self.duration()
            && (self.elapsed == self.duration())
                == matches!(self.stage, Stage::Cooling | Stage::Ready | Stage::Exposed)
            && self
                .tinder
                .is_none_or(|item| item.is_tinder() && self.stage == Stage::Loading)
    }

    pub fn use_item(
        &mut self,
        held: Option<Item>,
        world: &World<DenseSection>,
    ) -> Result<(PitTransfer, &'static str), &'static str> {
        use PitTransfer::{Collect, Consume, None, Take, WearDrill};
        let brick = self.brick_front.is_some();
        match (self.stage, held) {
            (Stage::Exposed, _) => Ok((
                Collect(Stack::new(Item::Charcoal, self.logs.len() as u16)),
                "Charcoal collected",
            )),
            (Stage::Ready, Option::None) => {
                self.stage = Stage::Exposed;
                if brick {
                    Ok((None, "炭坑门已打开"))
                } else {
                    Ok((Take(Stack::new(Item::Dirt, 1)), "Cover soil reclaimed"))
                }
            }
            (Stage::Stalled, Option::None) => {
                self.stage = Stage::Loading;
                if brick {
                    Ok((None, "炭坑门已打开，可重新点火"))
                } else {
                    Ok((
                        Take(Stack::new(Item::Dirt, 1)),
                        "Pit uncovered for relighting",
                    ))
                }
            }
            (Stage::Loading, Some(wood)) if pit_log(wood) && self.elapsed == 0 => {
                if self.logs.len() == self.log_capacity() {
                    return Err(if brick {
                        "砖砌大炭坑已经装满"
                    } else {
                        "The charcoal pit is full"
                    });
                }
                if brick && !self.intact(world) {
                    return Err("装料前须补齐砖壳并清空门前");
                }
                self.logs.push(wood);
                Ok((Consume, "Log loaded in the charcoal pit"))
            }
            (Stage::Loading, Some(item)) if item.is_tinder() && self.tinder.is_none() => {
                self.tinder = Some(item);
                Ok((Consume, "已装入引火物"))
            }
            (Stage::Loading, Some(Item::FireDrill | Item::Igniter)) => {
                if self.tinder.is_none() || !self.intact(world) {
                    return Err(if brick {
                        "需放引火物、补齐砖壳并清空门前"
                    } else {
                        "需要引火物、泥土围壁和敞开的坑口"
                    });
                }
                self.stage = Stage::Lighting;
                self.tinder = Option::None;
                self.open_seconds = 0;
                Ok((
                    WearDrill,
                    if brick {
                        "已点火，空手右键封门"
                    } else {
                        "Pit lit - cover it with dirt"
                    },
                ))
            }
            (Stage::Lighting, Option::None) if brick => {
                if !self.intact(world) {
                    return Err("封门前须补齐砖壳并清空门前");
                }
                self.stage = Stage::Covered;
                Ok((None, "已封门，等待炭化"))
            }
            (Stage::Lighting, Some(Item::Dirt)) if !brick => {
                if !Self::has_earth(self.position, world) {
                    return Err("Restore the earth walls before covering the pit");
                }
                self.stage = Stage::Covered;
                Ok((Consume, "Charcoal pit covered"))
            }
            (Stage::Lighting, Option::None) => {
                self.stage = Stage::Loading;
                Ok((None, "Charcoal pit extinguished"))
            }
            (_, Option::None) => Ok((None, self.view(world).status)),
            _ => Err(self.view(world).status),
        }
    }

    fn intact(&self, world: &World<DenseSection>) -> bool {
        self.brick_site().map_or_else(
            || Self::has_earth(self.position, world) && self.accessible(world),
            |site| site.intact(world),
        )
    }

    fn accessible(&self, world: &World<DenseSection>) -> bool {
        self.position
            .checked_offset([0, 1, 0])
            .and_then(|at| world.block(at))
            == Some(AIR)
    }

    pub fn advance(&mut self, world: &World<DenseSection>, rain: bool, ambient: i16) {
        if self.brick_site().is_some_and(|site| !site.loaded(world)) {
            return;
        }
        let walled = self.intact(world);
        match self.stage {
            Stage::Lighting if walled && !rain => {
                self.temperature = (self.temperature + 65).min(MAX_HEAT);
                self.open_seconds += 1;
                if self.open_seconds == COVER_SECONDS {
                    self.stage = Stage::Loading;
                }
            }
            Stage::Lighting => {
                self.stage = Stage::Loading;
                self.temperature = cool_worksite(self.temperature, ambient);
            }
            Stage::Covered if walled => {
                self.temperature = (self.temperature + 60).min(MAX_HEAT);
                if self.temperature >= CHAR_TEMPERATURE {
                    self.elapsed += 1;
                }
                if self.elapsed == self.duration() {
                    self.stage = Stage::Cooling;
                }
            }
            Stage::Cooling => {
                self.temperature = cool_worksite(self.temperature, ambient);
                if self.temperature <= HANDLING {
                    self.stage = Stage::Ready;
                }
            }
            _ => {
                self.temperature = cool_worksite(self.temperature, ambient);
                if self.stage == Stage::Covered && self.temperature <= HANDLING {
                    self.stage = Stage::Stalled;
                }
            }
        }
    }

    pub(crate) fn check_take_down(&self) -> Result<(), &'static str> {
        if matches!(
            self.stage,
            Stage::Lighting | Stage::Loading | Stage::Exposed
        ) {
            Ok(())
        } else {
            Err("Open the covered pit safely before removing it")
        }
    }

    pub fn take_down(&mut self) -> Result<Option<Vec<Stack>>, &'static str> {
        self.check_take_down()?;
        match self.stage {
            Stage::Lighting => {
                self.stage = Stage::Loading;
                Ok(None)
            }
            Stage::Loading => Ok(Some(
                self.logs
                    .iter()
                    .copied()
                    .map(|log| Stack::new(log, 1))
                    .chain(self.tinder.map(|item| Stack::new(item, 1)))
                    .collect(),
            )),
            Stage::Exposed => Ok(Some(vec![Stack::new(
                Item::Charcoal,
                self.logs.len() as u16,
            )])),
            _ => unreachable!("covered pit rejected by check_take_down"),
        }
    }

    pub fn view(&self, world: &World<DenseSection>) -> CharcoalView {
        let status = match self.stage {
            Stage::Loading if self.tinder.is_some() => "Use the fire drill",
            Stage::Loading if self.brick_front.is_some() => "加入原木与引火物",
            Stage::Loading => "放入一至四段原木和引火物",
            Stage::Lighting if self.brick_front.is_some() => "已点火，空手右键封门",
            Stage::Lighting => "Burning - cover with dirt",
            Stage::Covered if !self.intact(world) => {
                if self.brick_front.is_some() {
                    "炭化暂停，检查砖壳和炉门"
                } else {
                    "Check the earth walls and opening"
                }
            }
            Stage::Covered if self.temperature < CHAR_TEMPERATURE => "Covered - heating",
            Stage::Covered => "Carbonizing",
            Stage::Stalled if self.brick_front.is_some() => "已熄火，开门后可重新点火",
            Stage::Stalled => "Cold - uncover to relight",
            Stage::Cooling => "Cooling under cover",
            Stage::Ready if self.brick_front.is_some() => "已冷却，空手右键开门",
            Stage::Ready => "Cool - right-click to remove the cover",
            Stage::Exposed => "Ready to collect",
        };
        let done = self.elapsed == self.duration();
        let progress = (self.elapsed != 0 || matches!(self.stage, Stage::Covered))
            .then(|| f32::from(self.elapsed) / f32::from(self.duration()));
        CharcoalView {
            status,
            temperature: self.temperature,
            progress,
            brick_load: (self.brick_front.is_some() && matches!(self.stage, Stage::Loading))
                .then_some((self.logs.len() as u16, BRICK_MAX_LOGS as u16)),
            contents: [
                (!done).then(|| Stack::new(self.logs[0], self.logs.len() as u16)),
                self.tinder.map(|item| Stack::new(item, 1)),
                (self.stage == Stage::Exposed)
                    .then(|| Stack::new(Item::Charcoal, self.logs.len() as u16)),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockEdit, SectionPosition, content::DIRT};

    #[test]
    fn each_tinder_is_returned_as_loaded_and_old_pits_restore_dry_grass() {
        let position = BlockPosition([4, 1, 4]);
        let world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        for &item in crate::content::IGNITION_MATERIALS {
            let mut pit = CharcoalPit::new(position, Item::Log);
            assert!(matches!(
                pit.use_item(Some(item), &world),
                Ok((PitTransfer::Consume, "已装入引火物"))
            ));
            assert_eq!(pit.view(&world).contents[1], Some(Stack::new(item, 1)));
            assert_eq!(
                pit.take_down().unwrap().unwrap(),
                [Stack::new(Item::Log, 1), Stack::new(item, 1)]
            );
        }
        use serde::de::value::{BoolDeserializer, Error};
        assert_eq!(
            deserialize_tinder(BoolDeserializer::<Error>::new(true)).unwrap(),
            Some(Item::DryGrass)
        );
        assert_eq!(
            deserialize_tinder(BoolDeserializer::<Error>::new(false)).unwrap(),
            None
        );
    }

    #[test]
    fn brick_pits_pause_across_unloaded_sections_and_resume_after_the_wall_returns() {
        let home = SectionPosition::new([0, 0, 0]).unwrap();
        let neighbor = SectionPosition::new([1, 0, 0]).unwrap();
        for facing in HorizontalFacing::ALL {
            let mut world = World::new([home, neighbor]);
            let site = BrickPit {
                position: BlockPosition([15, 2, 8]),
                facing,
            };
            let mut blocks = BRICK_CHARCOAL_PIT_STRUCTURE
                .blueprint()
                .cells()
                .map(|(delta, state)| BlockEdit {
                    position: site.position.checked_offset(facing.rotate(delta)).unwrap(),
                    state: if delta == [0; 3] {
                        site.idle_state()
                    } else {
                        state
                    },
                })
                .collect::<Vec<_>>();
            let last = blocks.pop().unwrap();
            world.apply(&blocks).unwrap();
            assert!(BrickPit::from_placed(last.position, &world).is_none());
            world.apply(&[last]).unwrap();
            let built = BrickPit::from_placed(last.position, &world).unwrap();
            assert_eq!(built.position, site.position);
            assert_eq!(built.facing, facing);

            let mut batch = CharcoalPit::new_brick(site, Item::Log);
            batch.use_item(Some(Item::DryGrass), &world).unwrap();
            batch.use_item(Some(Item::FireDrill), &world).unwrap();
            batch.use_item(None, &world).unwrap();
            for _ in 0..20 {
                batch.advance(&world, false, 20);
            }
            let initial = batch.clone();
            assert!(initial.elapsed > 0);
            world.remove_section(neighbor);
            for _ in 0..10 {
                batch.advance(&world, false, 20);
            }
            assert_eq!(batch, initial);
            assert!(world.insert_section(neighbor, DenseSection::default()));
            world.apply(&blocks).unwrap();
            world.apply(&[last]).unwrap();
            for _ in 0..215 {
                batch.advance(&world, false, 20);
            }
            assert_eq!(batch.stage, Stage::Ready);
            batch.use_item(None, &world).unwrap();
            assert!(matches!(
                batch.use_item(None, &world).unwrap().0,
                PitTransfer::Collect(stack) if stack == Stack::new(Item::Charcoal, 1)
            ));
        }
    }

    #[test]
    fn sealed_pits_process_each_supported_load_once_and_return_cover_soil() {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let position = BlockPosition([6, 2, 6]);
        let walls =
            [[0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]].map(|delta| BlockEdit {
                position: position.checked_offset(delta).unwrap(),
                state: DIRT,
            });
        world.apply(&walls).unwrap();
        for logs in [1_u8, 2, 4] {
            let mut pit = CharcoalPit::new(position, Item::Log);
            for _ in 1..logs {
                pit.use_item(Some(Item::Log), &world).unwrap();
            }
            assert!(pit.use_item(Some(Item::FireDrill), &world).is_err());
            pit.use_item(Some(Item::DryGrass), &world).unwrap();
            pit.use_item(Some(Item::FireDrill), &world).unwrap();
            for _ in 0..8 {
                pit.advance(&world, false, 20);
            }
            assert_eq!(pit.elapsed, 0);
            pit.use_item(Some(Item::Dirt), &world).unwrap();
            for _ in 0..(120 + logs * 30) {
                pit.advance(&world, false, 20);
            }
            assert_eq!(pit.stage, Stage::Cooling);
            assert!(matches!(
                pit.use_item(None, &world).unwrap().0,
                PitTransfer::None
            ));
            for _ in 0..64 {
                pit.advance(&world, false, 20);
            }
            assert_eq!(pit.stage, Stage::Ready);
            assert!(
                matches!(pit.use_item(None, &world).unwrap().0, PitTransfer::Take(stack) if stack == Stack::new(Item::Dirt, 1))
            );
            assert!(
                matches!(pit.use_item(None, &world).unwrap().0, PitTransfer::Collect(stack) if stack == Stack::new(Item::Charcoal, u16::from(logs)))
            );
        }
    }
}

pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method::Processing, Part, Phase, Role::*};
    for count in 1..=MAX_LOGS as u16 {
        let mut entry = Entry::from_rule(
            Processing,
            "Carbonize logs in an earth pit",
            "charcoal.rs",
            vec![
                Part::options(Input, PIT_WOOD, count),
                Part::tinder(),
                Part::one(Input, Item::Dirt, 1),
                Part::options(Tool, &[Item::FireDrill, Item::Igniter], 1),
                Part::one(Product, Item::Charcoal, count),
                Part::one(Returned, Item::Dirt, 1),
            ],
        );
        entry.phases = vec![
            Phase::Cover {
                within_seconds: COVER_SECONDS,
            },
            Phase::Hold {
                seconds: carbonizing_seconds(count),
                min_celsius: CHAR_TEMPERATURE,
            },
            Phase::Cool {
                max_celsius: HANDLING,
            },
        ];
        entry.note = "浅坑的四壁和坑底都要有土。冷却后先取回盖土，再取木炭。";
        entries.push(entry);
    }

    let mut structure = Entry::from_rule(
        Processing,
        "搭建砖砌大炭坑",
        "charcoal.rs",
        vec![
            Part::one(Station, Item::BrickCharcoalPit, 1),
            Part::one(
                Input,
                Item::FiredBrick,
                BRICK_CHARCOAL_PIT_STRUCTURE.shell.len() as u16,
            ),
        ],
    );
    structure.structure = Some(BRICK_CHARCOAL_PIT_STRUCTURE.blueprint());
    structure.note = "按分层图砌炉底、围墙和炉顶。炉门前留一格空位，从正面装料。";
    entries.push(structure);

    let load = BRICK_MAX_LOGS as u16;
    let mut batch = Entry::from_rule(
        Processing,
        "用大炭坑烧炭",
        "charcoal.rs",
        vec![
            Part::one(Station, Item::BrickCharcoalPit, 1),
            Part::options(Input, PIT_WOOD, load),
            Part::tinder(),
            Part::options(Tool, &[Item::FireDrill, Item::Igniter], 1),
            Part::one(Product, Item::Charcoal, load),
        ],
    );
    batch.phases = vec![
        Phase::Seal {
            within_seconds: COVER_SECONDS,
        },
        Phase::Hold {
            seconds: carbonizing_seconds(load),
            min_celsius: CHAR_TEMPERATURE,
        },
        Phase::Cool {
            max_celsius: HANDLING,
        },
    ];
    batch.note = "所列时间为装满一炉的保温时间。少装时烧得更快。点火后空手右键封门，冷却后开门取炭。每段原木产一份木炭。";
    entries.push(batch);
}
