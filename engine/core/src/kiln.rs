use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockPosition, BlockState, DenseSection, RayHit, World,
    content::{FIRED_ADOBE, Item, Stack, WET_ADOBE},
};

const DRY_SECONDS: u16 = 180;
const SET_SECONDS: u16 = 120;
const AMBIENT: u16 = 20;
const HANDLING: u16 = 40;
const FIRING_TEMPERATURE: u16 = 620;
const FUEL_SECONDS: u16 = 130;
const FRONT_FACES: [[i32; 3]; 4] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum Stage {
    Drying,
    SetReady,
    Setting,
    SetCooling,
    Ready,
    Firing,
    Cooling,
    Finished,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum KilnChange {
    SetWalls,
    FinishVessel,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Kiln {
    pub center: BlockPosition,
    front: [i32; 3],
    stage: Stage,
    elapsed: u16,
    temperature: u16,
    fuel: Option<Item>,
    queued: u8,
    burn_left: u16,
    burning: bool,
    tinder: Option<Item>,
    vessel: Option<Item>,
}

pub struct KilnView {
    pub status: &'static str,
    pub temperature: u16,
    pub progress: Option<f32>,
    pub contents: [Option<Stack>; 3],
}

impl Kiln {
    pub fn detect(placed: BlockPosition, world: &World<DenseSection>) -> Option<Self> {
        [[0, 1, 0], [0, -1, 0]]
            .into_iter()
            .chain(FRONT_FACES)
            .filter_map(|delta| placed.checked_offset(delta))
            .find_map(|center| {
                FRONT_FACES.into_iter().find_map(|front| {
                    let kiln = Self {
                        center,
                        front,
                        stage: Stage::Drying,
                        elapsed: 0,
                        temperature: AMBIENT,
                        fuel: None,
                        queued: 0,
                        burn_left: 0,
                        burning: false,
                        tinder: None,
                        vessel: None,
                    };
                    kiln.intact(world).then_some(kiln)
                })
            })
    }

    pub fn walls(&self) -> [BlockPosition; 5] {
        let [x, _, z] = self.front;
        [[0, -1, 0], [0, 1, 0], [-x, 0, -z], [z, 0, -x], [-z, 0, x]].map(|offset| {
            self.center
                .checked_offset(offset)
                .expect("kiln center is in world")
        })
    }

    fn wall_state(&self) -> BlockState {
        match self.stage {
            Stage::Drying | Stage::SetReady | Stage::Setting => WET_ADOBE,
            _ => FIRED_ADOBE,
        }
    }

    pub fn intact(&self, world: &World<DenseSection>) -> bool {
        world.block(self.center) == Some(AIR)
            && self
                .center
                .checked_offset(self.front)
                .and_then(|front| world.block(front))
                == Some(AIR)
            && self
                .walls()
                .into_iter()
                .all(|wall| world.block(wall) == Some(self.wall_state()))
    }

    pub fn accessed_by(&self, hit: RayHit) -> bool {
        hit.face == self.front
            && self.center.checked_offset(self.front.map(|axis| -axis)) == Some(hit.block)
    }

    pub fn valid(&self) -> bool {
        FRONT_FACES.contains(&self.front)
            && self
                .center
                .0
                .iter()
                .all(|&coordinate| coordinate > i32::MIN && coordinate < i32::MAX)
            && self.queued <= 3
            && self.burn_left <= FUEL_SECONDS
            && self.temperature <= 920
            && self
                .fuel
                .is_none_or(|fuel| matches!(fuel, Item::Log | Item::BirchLog | Item::Charcoal))
            && self
                .tinder
                .is_none_or(|tinder| matches!(tinder, Item::Bark | Item::T0Leaf))
            && match self.stage {
                Stage::Ready => self
                    .vessel
                    .is_none_or(|item| matches!(item, Item::DryJar | Item::DryPot)),
                Stage::Firing | Stage::Cooling | Stage::Finished => self
                    .vessel
                    .is_some_and(|item| matches!(item, Item::DryJar | Item::DryPot)),
                _ => self.vessel.is_none(),
            }
    }

    pub fn insert(&mut self, item: Item) -> Result<&'static str, &'static str> {
        match item {
            Item::Log | Item::BirchLog | Item::Charcoal => {
                let wood = item != Item::Charcoal;
                let setting = self.stage == Stage::SetReady;
                if !matches!(self.stage, Stage::SetReady | Stage::Ready | Stage::Firing)
                    || (setting && !wood)
                {
                    return Err("The kiln cannot accept that fuel now");
                }
                if self
                    .fuel
                    .is_some_and(|fuel| (fuel != Item::Charcoal) != wood)
                {
                    return Err("Finish the current fuel before switching fuel type");
                }
                if self.queued >= if wood { 2 } else { 3 } {
                    return Err("Kiln fuel space is full");
                }
                self.fuel = Some(item);
                self.queued += 1;
                Ok("Kiln fuel loaded")
            }
            Item::Bark | Item::T0Leaf => {
                if !matches!(self.stage, Stage::SetReady | Stage::Ready | Stage::Firing)
                    || self.tinder.is_some()
                    || self.burning
                {
                    return Err("The kiln cannot accept tinder now");
                }
                self.tinder = Some(item);
                Ok("Kiln tinder loaded")
            }
            Item::DryJar | Item::DryPot => {
                if self.stage != Stage::Ready || self.vessel.is_some() {
                    return Err("The kiln must be set, cool and empty");
                }
                self.vessel = Some(item);
                Ok("Dry vessel loaded")
            }
            _ => Err("Select fuel, tinder, a dry vessel or the fire drill"),
        }
    }

    pub fn ignite(&mut self) -> Result<&'static str, &'static str> {
        if self.tinder.is_none() || self.burning {
            return Err("Load tinder before igniting");
        }
        match self.stage {
            Stage::SetReady if self.queued == 2 => {
                self.stage = Stage::Setting;
                self.queued = 0;
                self.fuel = None;
            }
            Stage::Ready
                if self.vessel.is_some()
                    && self.queued
                        >= if self.fuel == Some(Item::Charcoal) {
                            3
                        } else {
                            2
                        } =>
            {
                self.stage = Stage::Firing;
            }
            Stage::Firing if self.queued > 0 => {}
            _ => return Err("The kiln needs fuel and the current stage's load"),
        }
        self.tinder = None;
        self.burning = true;
        Ok("Kiln lit")
    }

    fn duration(&self) -> u16 {
        if self.vessel == Some(Item::DryPot) {
            350
        } else {
            300
        }
    }

    pub fn advance(&mut self, intact: bool, rain: bool, ambient: i16) -> Option<KilnChange> {
        if !intact {
            self.cool(ambient);
            return None;
        }
        match self.stage {
            Stage::Drying if !rain => {
                self.elapsed += 1;
                if self.elapsed == DRY_SECONDS {
                    self.elapsed = 0;
                    self.stage = Stage::SetReady;
                }
            }
            Stage::Setting => {
                self.temperature = (self.temperature + 50).min(220);
                self.elapsed += 1;
                if self.elapsed == SET_SECONDS {
                    self.elapsed = 0;
                    self.stage = Stage::SetCooling;
                    self.burning = false;
                    return Some(KilnChange::SetWalls);
                }
            }
            Stage::Firing => {
                if self.burning && self.burn_left == 0 && self.queued != 0 {
                    self.queued -= 1;
                    self.burn_left = FUEL_SECONDS;
                }
                if self.burn_left == 0 {
                    self.burning = false;
                    self.cool(ambient);
                    return None;
                }
                self.burn_left -= 1;
                let ceiling = if self.fuel == Some(Item::Charcoal) {
                    920
                } else {
                    760
                };
                self.temperature = (self.temperature + 50).min(ceiling);
                if self.temperature >= FIRING_TEMPERATURE {
                    self.elapsed += 1;
                }
                if self.elapsed == self.duration() {
                    self.elapsed = 0;
                    self.stage = Stage::Cooling;
                    self.burn_left = 0;
                    self.burning = false;
                }
            }
            Stage::SetCooling | Stage::Cooling => {
                self.cool(ambient);
                if self.temperature <= HANDLING {
                    if self.stage == Stage::Cooling {
                        self.stage = Stage::Finished;
                        return Some(KilnChange::FinishVessel);
                    }
                    self.stage = Stage::Ready;
                }
            }
            _ => self.cool(ambient),
        }
        None
    }

    fn cool(&mut self, ambient: i16) {
        let rate = match ambient {
            ..=9 => 8,
            26.. => 5,
            _ => 6,
        };
        self.temperature = self
            .temperature
            .saturating_sub(rate)
            .max(ambient.max(0) as u16);
    }

    pub fn radiant_output(&self) -> i16 {
        (self.temperature.saturating_sub(40) / 24).min(16) as i16
    }

    pub fn output(&self) -> Option<Item> {
        if self.stage != Stage::Finished {
            return None;
        }
        self.vessel.map(|vessel| {
            if vessel == Item::DryPot {
                Item::CeramicPot
            } else {
                Item::CeramicJar
            }
        })
    }

    pub fn take_output(&mut self) {
        self.vessel = None;
        self.stage = Stage::Ready;
        if self.queued == 0 {
            self.fuel = None;
        }
    }

    pub fn view(&self, world: &World<DenseSection>) -> KilnView {
        let intact = self.intact(world);
        let status = if !intact {
            "Check the kiln walls and opening"
        } else {
            match self.stage {
                Stage::Drying => "Air drying",
                Stage::SetReady => "Load two logs for the first firing",
                Stage::Setting => "Setting the kiln shell",
                Stage::SetCooling => "Kiln shell cooling",
                Stage::Ready => "Ready for a dry vessel",
                Stage::Firing if !self.burning => "Add fuel and relight",
                Stage::Firing if self.temperature < FIRING_TEMPERATURE => "Heating",
                Stage::Firing => "Firing",
                Stage::Cooling => "Vessel cooling",
                Stage::Finished => "Vessel ready to take",
            }
        };
        let fraction = |total| Some(f32::from(self.elapsed) / f32::from(total));
        let progress = match self.stage {
            Stage::Drying => fraction(DRY_SECONDS),
            Stage::Setting => fraction(SET_SECONDS),
            Stage::Firing => fraction(self.duration()),
            _ => None,
        };
        KilnView {
            status,
            temperature: self.temperature,
            progress,
            contents: [
                self.fuel
                    .filter(|_| self.queued != 0)
                    .map(|item| Stack::new(item, u16::from(self.queued))),
                self.tinder.map(|item| Stack::new(item, 1)),
                self.output()
                    .or(self.vessel)
                    .map(|item| Stack::new(item, 1)),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockEdit, SectionPosition};

    #[test]
    fn the_same_set_shell_cools_sooner_in_a_cold_camp() {
        let template = Kiln {
            center: BlockPosition([6, 2, 6]),
            front: [0, 0, 1],
            stage: Stage::SetCooling,
            elapsed: 0,
            temperature: 220,
            fuel: None,
            queued: 0,
            burn_left: 0,
            burning: false,
            tinder: None,
            vessel: None,
        };
        let seconds = |ambient| {
            let mut kiln = template.clone();
            (1..=60)
                .find(|_| {
                    kiln.advance(true, false, ambient);
                    kiln.stage == Stage::Ready
                })
                .unwrap()
        };
        assert_eq!(seconds(2), 23);
        assert_eq!(seconds(20), 30);
        assert_eq!(seconds(30), 36);
    }

    #[test]
    fn wood_kiln_keeps_work_across_a_blocked_mouth_and_gives_one_cool_vessel() {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let center = BlockPosition([6, 2, 6]);
        let walls =
            [[0, -1, 0], [0, 1, 0], [0, 0, -1], [1, 0, 0], [-1, 0, 0]].map(|offset| BlockEdit {
                position: center.checked_offset(offset).unwrap(),
                state: WET_ADOBE,
            });
        world.apply(&walls).unwrap();
        let mut kiln = Kiln::detect(walls[1].position, &world).unwrap();
        assert_eq!(kiln.center, center);
        assert_eq!(kiln.front, [0, 0, 1]);
        for _ in 0..DRY_SECONDS {
            kiln.advance(true, true, 20);
        }
        assert_eq!(kiln.elapsed, 0);
        for _ in 0..DRY_SECONDS {
            kiln.advance(true, false, 20);
        }
        assert_eq!(kiln.stage, Stage::SetReady);
        assert!(kiln.insert(Item::DryJar).is_err());
        kiln.insert(Item::Log).unwrap();
        kiln.insert(Item::Bark).unwrap();
        assert!(kiln.ignite().is_err());
        kiln.insert(Item::Log).unwrap();
        kiln.ignite().unwrap();
        assert!(
            (0..SET_SECONDS)
                .filter_map(|_| kiln.advance(true, false, 20))
                .eq([KilnChange::SetWalls])
        );
        assert!(kiln.output().is_none());
        world
            .apply(&walls.map(|edit| BlockEdit {
                state: FIRED_ADOBE,
                ..edit
            }))
            .unwrap();
        for _ in 0..31 {
            kiln.advance(true, false, 20);
        }
        kiln.insert(Item::DryJar).unwrap();
        assert!(kiln.valid());
        for item in [Item::Log, Item::Log, Item::T0Leaf] {
            kiln.insert(item).unwrap();
        }
        kiln.ignite().unwrap();
        for _ in 0..140 {
            kiln.advance(true, false, 20);
        }
        let before = kiln.clone();
        for _ in 0..400 {
            kiln.advance(false, false, 20);
        }
        assert_eq!(kiln.elapsed, before.elapsed);
        assert_eq!(
            (kiln.queued, kiln.burn_left),
            (before.queued, before.burn_left)
        );
        assert!(kiln.temperature < before.temperature);
        for _ in 0..250 {
            kiln.advance(true, false, 20);
        }
        assert!(kiln.output().is_none());
        for item in [Item::Log, Item::Bark] {
            kiln.insert(item).unwrap();
        }
        kiln.ignite().unwrap();
        let mut finished = 0;
        for _ in 0..500 {
            finished +=
                usize::from(kiln.advance(true, false, 20) == Some(KilnChange::FinishVessel));
        }
        assert_eq!(finished, 1);
        assert_eq!(kiln.output(), Some(Item::CeramicJar));
        kiln.take_output();
        assert!(kiln.output().is_none());
    }
}
