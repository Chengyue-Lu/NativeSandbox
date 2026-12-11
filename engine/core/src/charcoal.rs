use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockPosition, BlockState, DenseSection, RayHit, World,
    content::{CHARCOAL_COVER, CHARCOAL_EXPOSED, CHARCOAL_LIT, CHARCOAL_LOGS, Item, Stack},
    environment::cool_worksite,
};

const COVER_SECONDS: u16 = 20;
const MAX_LOGS: usize = 4;
const PIT_WOOD: &[Item] = &[
    Item::Log,
    Item::BirchLog,
    Item::StrippedLog,
    Item::StrippedBirchLog,
];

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
    logs: Vec<Item>,
    stage: Stage,
    tinder: bool,
    elapsed: u16,
    open_seconds: u16,
    temperature: u16,
}

pub struct CharcoalView {
    pub status: &'static str,
    pub temperature: u16,
    pub progress: Option<f32>,
    pub contents: [Option<Stack>; 3],
}

impl CharcoalView {
    pub(crate) fn describe(self, view: &mut crate::inspection::BlockInspection) {
        view.text(self.status);
        view.temperature(f32::from(self.temperature));
        view.progress(None, self.progress);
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
            logs: vec![wood],
            stage: Stage::Loading,
            tinder: false,
            elapsed: 0,
            open_seconds: 0,
            temperature: 20,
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
        (1..=MAX_LOGS).contains(&self.logs.len())
            && self.logs.iter().copied().all(pit_log)
            && self.temperature <= MAX_HEAT
            && self.open_seconds <= COVER_SECONDS
            && self.elapsed <= self.duration()
            && (self.elapsed == self.duration())
                == matches!(self.stage, Stage::Cooling | Stage::Ready | Stage::Exposed)
            && (!self.tinder || self.stage == Stage::Loading)
    }

    pub fn use_item(
        &mut self,
        held: Option<Item>,
        world: &World<DenseSection>,
    ) -> Result<(PitTransfer, &'static str), &'static str> {
        use PitTransfer::{Collect, Consume, None, Take, WearDrill};
        match (self.stage, held) {
            (Stage::Exposed, _) => Ok((
                Collect(Stack::new(Item::Charcoal, self.logs.len() as u16)),
                "Charcoal collected",
            )),
            (Stage::Ready, Option::None) => {
                self.stage = Stage::Exposed;
                Ok((Take(Stack::new(Item::Dirt, 1)), "Cover soil reclaimed"))
            }
            (Stage::Stalled, Option::None) => {
                self.stage = Stage::Loading;
                Ok((
                    Take(Stack::new(Item::Dirt, 1)),
                    "Pit uncovered for relighting",
                ))
            }
            (Stage::Loading, Some(wood))
                if pit_log(wood) && self.elapsed == 0 && self.logs.len() < MAX_LOGS =>
            {
                self.logs.push(wood);
                Ok((Consume, "Log loaded in the charcoal pit"))
            }
            (Stage::Loading, Some(Item::DryGrass)) if !self.tinder => {
                self.tinder = true;
                Ok((Consume, "Dry grass loaded in the charcoal pit"))
            }
            (Stage::Loading, Some(Item::FireDrill | Item::Igniter)) => {
                if !self.tinder || !Self::has_earth(self.position, world) || !self.accessible(world)
                {
                    return Err("The pit needs dry grass, earth walls and a clear opening");
                }
                self.stage = Stage::Lighting;
                self.tinder = false;
                self.open_seconds = 0;
                Ok((WearDrill, "Pit lit - cover it with dirt"))
            }
            (Stage::Lighting, Some(Item::Dirt)) => {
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

    fn accessible(&self, world: &World<DenseSection>) -> bool {
        self.position
            .checked_offset([0, 1, 0])
            .and_then(|at| world.block(at))
            == Some(AIR)
    }

    pub fn advance(&mut self, world: &World<DenseSection>, rain: bool, ambient: i16) {
        let walled = Self::has_earth(self.position, world) && self.accessible(world);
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
                    .chain(self.tinder.then(|| Stack::new(Item::DryGrass, 1)))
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
            Stage::Loading if self.tinder => "Use the fire drill",
            Stage::Loading => "Load one to four logs and dry grass",
            Stage::Lighting => "Burning - cover with dirt",
            Stage::Covered if !Self::has_earth(self.position, world) || !self.accessible(world) => {
                "Check the earth walls and opening"
            }
            Stage::Covered if self.temperature < CHAR_TEMPERATURE => "Covered - heating",
            Stage::Covered => "Carbonizing",
            Stage::Stalled => "Cold - uncover to relight",
            Stage::Cooling => "Cooling under cover",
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
            contents: [
                (!done).then(|| Stack::new(self.logs[0], self.logs.len() as u16)),
                self.tinder.then(|| Stack::new(Item::DryGrass, 1)),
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
                Part::one(Input, Item::DryGrass, 1),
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
}
