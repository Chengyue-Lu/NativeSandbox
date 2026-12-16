use serde::{Deserialize, Serialize};

use super::{Beat, Connection, Definition, Finish, Recipe, Technique, Worksite, menu::CutSpec};
use crate::BlockPosition;

pub(super) const PERFECT_MS: u64 = 500;
const USABLE_MS: u64 = 1000;
const OVERTIME_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    Ordinary,
    Good,
    Perfect,
}

impl Quality {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ordinary => "普通",
            Self::Good => "优良",
            Self::Perfect => "完美",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Daily,
    Challenge,
    Replica,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gesture {
    Key,
    MixAll,

    Press { held_ms: u32 },
    Drop { point: [u16; 2], zone: u8 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Accuracy {
    Out,
    In,
    Gold,
}

impl Gesture {
    pub(super) fn accuracy(self, beat: Beat) -> Accuracy {
        match (beat, self) {
            (Beat::Mix, Self::MixAll) => Accuracy::Gold,
            (Beat::Cut, Self::Key) => Accuracy::Gold,
            (Beat::Press, Self::Press { held_ms }) => match held_ms {
                1100..=1500 => Accuracy::Gold,
                820..=1780 => Accuracy::In,
                _ => Accuracy::Out,
            },
            (
                Beat::Arrange,
                Self::Drop {
                    point: [x, y],
                    zone,
                },
            ) if zone < 3 => {
                let center = [200, 500, 800][usize::from(zone)];
                let error = x.abs_diff(center).max(y.abs_diff(500));
                match error {
                    0..=70 => Accuracy::Gold,
                    71..=125 => Accuracy::In,
                    _ => Accuracy::Out,
                }
            }
            (Beat::Cut | Beat::Press | Beat::Arrange, _) => Accuracy::Out,
            (_, Self::Key) => Accuracy::Gold,
            _ => Accuracy::Out,
        }
    }
}

/// A run of hand placements/presses is one group. Heating starts, food
/// transfers, waiting, taking food and collecting it never earn credit.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(super) struct ManualGroup {
    missed: bool,
}
impl ManualGroup {
    pub(super) fn technique(beat: Beat, timed: bool) -> Option<Technique> {
        match beat {
            Beat::Turn if timed => Some(Technique::Turning),
            Beat::HeatLow | Beat::HeatMedium | Beat::HeatHigh if timed => Some(Technique::Heat),
            Beat::Press | Beat::Arrange => Some(Technique::Assembly),
            _ => None,
        }
    }
    pub(super) fn finish(
        &mut self,
        beat: Beat,
        timed: bool,
        next: Option<Beat>,
        gold: bool,
    ) -> Option<Technique> {
        let skill = Self::technique(beat, timed)?;
        self.missed |= !gold;
        if next.is_some_and(|b| Self::technique(b, true) == Some(skill)) {
            return None;
        }
        (!std::mem::take(&mut self.missed)).then_some(skill)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct LaneState {
    at: BlockPosition,
    #[serde(default)]
    group: ManualGroup,
    phase: Option<u64>,
    completed_at: Option<u64>,
    next: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    phase_starts: Vec<(u8, u64)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Prompt {
    pub beat: Beat,
    pub due_ms: Option<u64>,
    pub needs_other_lane: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunResult {
    InProgress,
    Complete(Quality, u32),
    Failed,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Replication {
    last_ms: u64,
    remaining_ms: u64,
}

/// Current order state. Only total time and quality leave this structure.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Run {
    recipe: Recipe,
    routine: bool,
    pub(crate) mode: Mode,
    started_at: u64,
    lane: Vec<LaneState>,
    lost_gold: bool,
    imperfect_ingredients: bool,
    fresh_vinegar: bool,
    #[serde(default)]
    mixed_early: bool,
    #[serde(default)]
    timed_handoff: bool,
    zones: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    replication: Option<Replication>,
    #[serde(default)]
    placement: [Option<u8>; 3],
}

impl Run {
    pub(crate) fn new(
        recipe: Recipe,
        routine: bool,
        mode: Mode,
        owner: BlockPosition,
        connection: &Connection,
        now: u64,
        imperfect_ingredients: bool,
        fresh_vinegar: bool,
        automatic_ms: Option<u64>,
    ) -> Result<Self, &'static str> {
        if connection.owner() != Some(owner) {
            return Err("这片台面连接了两座厨台");
        }
        if routine && mode == Mode::Challenge {
            return Err("完美挑战需要双灶现做");
        }
        if mode == Mode::Challenge && recipe.definition().perfect_ms.is_none() {
            return Err("日常菜没有完美挑战");
        }
        let definition = if routine {
            recipe.routine_variant().ok_or("这道菜没有现成菜替代")?
        } else {
            recipe.definition()
        };
        let mut lanes = Vec::new();
        for lane in definition.lanes {
            let at = match lane.site.fixture() {
                None => owner,
                Some(fixture) => connection
                    .devices
                    .iter()
                    .find(|device| {
                        device.fixture == fixture
                            && (lane.site != Worksite::Steam || device.steamer)
                            && lane.site.mount().is_none_or(|m| device.grill == Some(m))
                            && !lanes.iter().any(|state: &LaneState| state.at == device.at)
                    })
                    .map(|device| device.at)
                    .ok_or("需要另一件已接入并配好附件的厨具")?,
            };
            lanes.push(LaneState {
                at,
                group: ManualGroup::default(),
                phase: None,
                completed_at: None,
                next: 0,
                phase_starts: Vec::new(),
            });
        }
        Ok(Self {
            recipe,
            routine,
            mode,
            started_at: now,
            lane: lanes,
            lost_gold: false,
            imperfect_ingredients,
            fresh_vinegar,
            zones: 0,
            mixed_early: false,
            timed_handoff: false,
            replication: if mode == Mode::Replica {
                Some(Replication {
                    last_ms: now,
                    remaining_ms: automatic_ms.ok_or("缺少本人的完美成绩")?,
                })
            } else {
                None
            },
            placement: [None; 3],
        })
    }

    pub(crate) fn observe_food(&mut self, imperfect: bool, fresh_vinegar: bool) {
        self.imperfect_ingredients |= imperfect;
        self.fresh_vinegar |= fresh_vinegar;
    }
    pub(crate) fn mark_mistake(&mut self) {
        self.lost_gold = true;
    }
    pub(crate) fn definition(&self) -> Definition {
        if self.routine {
            self.recipe
                .routine_variant()
                .expect("supported routine recipe")
        } else {
            self.recipe.definition()
        }
    }

    pub(crate) fn has_fixture(
        &self,
        world: &crate::World<crate::DenseSection>,
        index: usize,
        at: BlockPosition,
    ) -> bool {
        let Some((_, position, site)) = self.workstations().find(|&(i, _, _)| i == index) else {
            return false;
        };
        if position != at {
            return false;
        }
        match site.fixture() {
            Some(kind) => super::Fixture::at(world, at) == Some(kind),
            None => world.block(at).is_some_and(super::is_kitchen),
        }
    }

    pub(crate) fn uses_prepared(&self) -> bool {
        self.routine
    }

    pub(crate) fn recipe(&self) -> Recipe {
        self.recipe
    }

    pub(crate) fn supports(&self, connection: &Connection) -> bool {
        let Some(owner) = connection.owner() else {
            return false;
        };
        let definition = self.definition();
        self.lane
            .iter()
            .zip(definition.lanes)
            .all(|(state, lane)| match lane.site.fixture() {
                None => state.at == owner,
                Some(fixture) => connection.devices.iter().any(|device| {
                    device.at == state.at
                        && device.fixture == fixture
                        && (lane.site != Worksite::Steam || device.steamer)
                        && lane.site.mount().is_none_or(|m| device.grill == Some(m))
                }),
            })
    }

    pub(crate) fn workstations(
        &self,
    ) -> impl Iterator<Item = (usize, BlockPosition, Worksite)> + '_ {
        self.lane
            .iter()
            .zip(self.definition().lanes)
            .enumerate()
            .map(|(index, (state, lane))| (index, state.at, lane.site))
    }

    fn done(&self) -> u8 {
        self.lane
            .iter()
            .enumerate()
            .fold(0, |mask, (index, state)| {
                mask | if state.completed_at.is_some() {
                    1 << index
                } else {
                    0
                }
            })
    }

    pub(crate) fn locked_ticks(&self) -> u32 {
        let ms = self
            .replication_ms()
            .unwrap_or_else(|| u64::from(self.definition().perfect_ms.unwrap_or(0)) + OVERTIME_MS);
        ms.div_ceil(50) as u32 + 1
    }
    pub(crate) fn replication_ms(&self) -> Option<u64> {
        self.replication.map(|progress| progress.remaining_ms)
    }

    pub(crate) fn advance_replication(&mut self, now: u64, working: bool) -> bool {
        let Some(progress) = &mut self.replication else {
            return false;
        };
        if now > progress.last_ms {
            if working {
                progress.remaining_ms =
                    progress.remaining_ms.saturating_sub(now - progress.last_ms);
            }
            progress.last_ms = now;
        }
        progress.remaining_ms == 0
    }

    pub(crate) fn challenge_elapsed_ms(&self, now: u64) -> Option<u64> {
        (self.mode == Mode::Challenge).then(|| now.saturating_sub(self.started_at))
    }

    pub(crate) fn mark_cut_start(&mut self, index: usize, now: u64) {
        if self.mode == Mode::Challenge {
            let lane = &mut self.lane[index];
            lane.phase_starts.push((lane.next, now));
        }
    }
    pub(crate) fn challenge_phase_start(&self, lane: usize, step: usize) -> Option<u64> {
        let (_, start) = self
            .lane
            .get(lane)?
            .phase_starts
            .iter()
            .find(|(index, _)| usize::from(*index) == step)?;
        self.challenge_elapsed_ms(*start)
    }

    pub(crate) fn lane_progress(&self, i: usize) -> Option<(u8, u8)> {
        let total = self.definition().lanes.get(i)?.steps.len() as u8;
        Some((self.lane.get(i)?.next, total))
    }

    pub(crate) fn step(&self, lane: usize) -> Option<(u8, super::Step)> {
        let state = self.lane.get(lane)?;
        let step = self
            .definition()
            .lanes
            .get(lane)?
            .steps
            .get(usize::from(state.next))?;
        Some((state.next, *step))
    }

    pub(crate) fn heat_setting(&self, lane: usize) -> Option<Beat> {
        let executed = usize::from(self.lane.get(lane)?.next);
        self.definition().lanes.get(lane)?.steps[..executed]
            .iter()
            .rev()
            .take_while(|step| step.beat != Beat::Take)
            .map(|step| step.beat)
            .find(|beat| {
                matches!(
                    beat,
                    Beat::HeatLow
                        | Beat::HeatMedium
                        | Beat::HeatHigh
                        | Beat::Steam
                        | Beat::Bake
                        | Beat::BakeLow
                        | Beat::BakeHigh
                )
            })
    }

    pub(crate) fn cut(&self, index: usize) -> Option<CutSpec> {
        self.definition()
            .lanes
            .get(index)?
            .steps
            .get(usize::from(self.lane.get(index)?.next))?
            .cut
    }

    pub(crate) fn prompt(&self, i: usize) -> Option<Prompt> {
        if self.replication.is_some() {
            return None;
        }
        let definition = self.definition();
        let lane = definition.lanes.get(i)?;
        let state = &self.lane[i];
        let step = lane.steps.get(usize::from(state.next))?;
        let before = lane.before;
        Some(Prompt {
            beat: step.beat,
            due_ms: step
                .at_ms
                .and_then(|at| state.phase.map(|start| start + u64::from(at))),
            needs_other_lane: self.done() & before != before
                || step
                    .after
                    .is_some_and(|(other, n)| self.lane[usize::from(other)].next < n),
        })
    }

    fn limit_passed(&self, now: u64) -> bool {
        self.mode == Mode::Challenge
            && self.definition().perfect_ms.is_some_and(|limit| {
                now.saturating_sub(self.started_at) >= u64::from(limit) + OVERTIME_MS
            })
    }

    pub(crate) fn thick_curry(&self) -> bool {
        self.recipe == Recipe::BeefCurryRice && self.mixed_early
    }
    // Setting or cooling begins on actual removal, including when the
    // player works elsewhere. This is a minimum wait, not another timing hit.
    pub(crate) fn ready_at(&self, index: usize) -> Option<u64> {
        if !matches!(self.recipe, Recipe::Cheesecake | Recipe::FruitCake)
            || self.lane.get(index)?.next != 0
        {
            return None;
        }
        let def = self.definition();
        if index + 1 != def.lanes.len() {
            return None;
        }
        let oven = def.lanes.iter().position(|l| l.site == Worksite::Oven)?;
        self.lane[oven].completed_at.map(|ms| ms + 6000)
    }
    pub(crate) fn plate_layout(&self) -> Option<[u8; 3]> {
        let [Some(first), Some(second), Some(third)] = self.placement else {
            return None;
        };
        Some([first, second, third])
    }

    pub(crate) fn sauce_halves(&self) -> Option<u8> {
        if self.recipe != Recipe::Burger {
            return None;
        }
        let grill = &self.lane[1];
        let steps = self.definition().lanes[1].steps;
        let applied = steps
            .iter()
            .take(usize::from(grill.next))
            .filter(|step| step.beat == Beat::Brush)
            .count();
        Some(2 - applied as u8)
    }

    pub(crate) fn expired(&self, now: u64) -> bool {
        self.limit_passed(now)
            || (self.mode == Mode::Challenge
                && (0..self.lane.len())
                    .filter_map(|lane| self.prompt(lane))
                    .filter_map(|prompt| prompt.due_ms)
                    .any(|due| now > due.saturating_add(USABLE_MS)))
    }

    /// Only an accepted manual action advances the group. Record at that
    /// boundary, independently of the final quality or a later cancellation.
    pub(super) fn operate(
        &mut self,
        index: usize,
        at: BlockPosition,
        beat: Beat,
        gesture: Gesture,
        now: u64,
    ) -> Result<(RunResult, Option<Technique>), &'static str> {
        let due = self.prompt(index).and_then(|p| p.due_ms);
        let result = self.apply(index, at, beat, gesture, now)?;
        let credit = if self.mode == Mode::Challenge && result != RunResult::Failed {
            let gold = gesture.accuracy(beat) == Accuracy::Gold
                && due.is_none_or(|t| now.abs_diff(t) <= PERFECT_MS);
            let next = self.step(index).map(|(_, s)| s.beat);
            self.lane[index]
                .group
                .finish(beat, due.is_some(), next, gold)
        } else {
            None
        };
        Ok((result, credit))
    }

    pub(crate) fn apply(
        &mut self,
        index: usize,
        at: BlockPosition,
        beat: Beat,
        gesture: Gesture,
        now: u64,
    ) -> Result<RunResult, &'static str> {
        if self.replication.is_some() {
            return Err("代工中，无需手动操作");
        }
        if self.expired(now) {
            return Ok(RunResult::Failed);
        }
        if self.lane.get(index).is_none_or(|state| state.at != at) {
            return Err("切到正确的厨具窗口");
        }
        let prompt = self.prompt(index).ok_or("本工位的步骤已经结束")?;
        if prompt.needs_other_lane {
            return Err("先完成相应的备料");
        }
        if self.ready_at(index).is_some_and(|t| now < t) {
            return Err("出炉后先静置六秒");
        }
        if prompt.beat != beat {
            return Err("先执行当前步骤");
        }
        let definition = self.definition();
        let when = prompt.due_ms.map_or(Accuracy::Gold, |due| {
            if self.mode != Mode::Challenge {
                if now >= due {
                    Accuracy::Gold
                } else {
                    Accuracy::Out
                }
            } else {
                match now.abs_diff(due) {
                    0..=PERFECT_MS => Accuracy::Gold,
                    501..=USABLE_MS => Accuracy::In,
                    _ => Accuracy::Out,
                }
            }
        });
        let gesture_result = gesture.accuracy(beat);
        if when == Accuracy::Out || gesture_result == Accuracy::Out {
            if self.mode == Mode::Challenge {
                return Ok(RunResult::Failed);
            }
            if gesture_result == Accuracy::Out {
                self.lost_gold = true;
                return Err("动作未完成，可以重做");
            }
            return Err("这一段还在加工");
        }
        self.lost_gold |= when != Accuracy::Gold || gesture_result != Accuracy::Gold;
        if gesture == Gesture::MixAll {
            if self.recipe.mixing_options().is_none() || beat != Beat::Mix {
                return Err("本步不能分配调料");
            }
            self.mixed_early = true;
            self.lost_gold = true;
        }
        let finish = definition.finish;
        if matches!(finish, Finish::HotOilFinish) && beat == Beat::Add {
            self.timed_handoff = definition
                .lanes
                .iter()
                .zip(&self.lane)
                .any(|(lane, state)| {
                    lane.site == Worksite::Pan
                        && state
                            .completed_at
                            .is_some_and(|t| now.saturating_sub(t) < 3000)
                });
        }
        if matches!(finish, Finish::GarnishWhileSimmering)
            && beat == Beat::Cut
            && self.cut(index).is_some_and(|spec| {
                spec.accepts.iter().any(|&i| {
                    matches!(
                        i,
                        crate::content::Item::Carrot | crate::content::Item::Cucumber
                    )
                })
            })
        {
            self.timed_handoff |= definition.lanes.iter().enumerate().any(|(i, lane)| {
                lane.site == Worksite::Pan
                    && self.lane[i].completed_at.is_none()
                    && self.heat_setting(i) == Some(Beat::HeatLow)
            });
        }
        if let Gesture::Drop { zone, .. } = gesture {
            if self.recipe == Recipe::CenturyEggTofu {
                self.lost_gold |= (self.zones == 0) != (zone == 1);
            }
            self.zones |= 1 << zone;
            if matches!(self.recipe, Recipe::SushiPlatter | Recipe::FruitCake)
                && let Some(space) = self.placement.iter_mut().find(|zone| zone.is_none())
            {
                *space = Some(zone);
            }
        }
        let state = &mut self.lane[index];
        let step = definition.lanes[index].steps[usize::from(state.next)];
        if self.mode == Mode::Challenge
            && step.beat != Beat::Cut
            && (step.new_phase || state.next == 0)
        {
            state.phase_starts.push((state.next, now));
        }
        state.next += 1;
        if step.new_phase {
            state.phase = Some(now);
        }
        if usize::from(state.next) == definition.lanes[index].steps.len() {
            state.completed_at = Some(now);
        }
        // Both portions came from the locked stock. Earlier use removes
        // precisely the deferred action, even on a different workstation.
        if self.mixed_early {
            for (lane, spec) in self.lane.iter_mut().zip(definition.lanes) {
                if spec
                    .steps
                    .get(lane.next as usize)
                    .is_some_and(|s| s.beat == Beat::Add && s.at_ms.is_none())
                {
                    lane.next += 1;
                }
            }
        }
        if self.lane.iter().any(|lane| lane.completed_at.is_none()) {
            return Ok(RunResult::InProgress);
        }
        let combined = |a: usize, b: usize| {
            self.lane[a]
                .completed_at
                .unwrap_or(now)
                .abs_diff(self.lane[b].completed_at.unwrap_or(now))
        };
        let recipe_gold = match definition.finish {
            Finish::Standard => true,
            Finish::WithinPhase(limit) => self.lane[index]
                .phase
                .is_some_and(|t| now.saturating_sub(t) <= u64::from(limit)),
            Finish::FinishAfterTake(limit) => {
                definition
                    .lanes
                    .iter()
                    .zip(&self.lane)
                    .any(|(lane, state)| {
                        lane.steps
                            .last()
                            .is_some_and(|step| step.beat == Beat::Take)
                            && state
                                .completed_at
                                .is_some_and(|t| now.saturating_sub(t) <= u64::from(limit))
                    })
            }
            Finish::AgedVinegar => !self.fresh_vinegar,
            Finish::CurryAtEdge => !self.mixed_early && self.zones & 0b101 != 0,
            Finish::TwoFruitTopping => self
                .plate_layout()
                .is_some_and(|[a, b, c]| b != 1 && (a != 1 || c != 1)),
            Finish::SeasonBeforeBoiling => {
                let base = self.lane[2].completed_at;
                let boil = self.lane[3].phase;
                !self.mixed_early && base.zip(boil).is_some_and(|(a, b)| a < b)
            }
            Finish::GarnishWhileSimmering | Finish::HotOilFinish => self.timed_handoff,
            Finish::TofuPlating => self.fresh_vinegar && self.zones.count_ones() == 2,
            Finish::StockAndNoodles => combined(2, 3) <= 4000,
            Finish::ChickenAndRice => combined(0, 1) <= 6000,
            Finish::ThreePlateZones => self.fresh_vinegar && self.zones == 0b111,
            Finish::ToastAndPatty => combined(1, 2) < 2000,
        };
        let elapsed = (now - self.started_at).min(u64::from(u32::MAX)) as u32;
        let quality = if self.mode == Mode::Challenge {
            if !self.lost_gold
                && !self.imperfect_ingredients
                && recipe_gold
                && definition.perfect_ms.is_some_and(|limit| elapsed <= limit)
            {
                Quality::Perfect
            } else {
                Quality::Good
            }
        } else if self.lost_gold {
            Quality::Ordinary
        } else {
            Quality::Good
        };
        Ok(RunResult::Complete(quality, elapsed))
    }
}

pub(crate) fn practice_accuracy(
    technique: Technique,
    beat: Beat,
    gesture: Gesture,
    timing_error: u64,
) -> (bool, bool) {
    let proper = match technique {
        Technique::Cutting => beat == Beat::Cut,
        Technique::Turning => beat == Beat::Turn,
        Technique::Heat => matches!(
            beat,
            Beat::HeatLow | Beat::HeatMedium | Beat::HeatHigh | Beat::Take
        ),
        Technique::Assembly => matches!(beat, Beat::Press | Beat::Arrange),
    };
    let gesture = gesture.accuracy(beat);
    (
        proper && timing_error <= USABLE_MS && gesture != Accuracy::Out,
        proper && timing_error <= PERFECT_MS && gesture == Accuracy::Gold,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kitchen::{ConnectedDevice, Fixture};

    const TABLE: BlockPosition = BlockPosition([0, 0, 0]);
    const PREP: BlockPosition = BlockPosition([1, 1, 0]);
    const GRILL: BlockPosition = BlockPosition([2, 0, 0]);
    const OVEN: BlockPosition = BlockPosition([3, 0, 0]);

    fn burger() -> Run {
        let connection = Connection {
            centers: vec![TABLE],
            devices: vec![
                ConnectedDevice {
                    at: PREP,
                    fixture: Fixture::Board,
                    steamer: false,
                    grill: None,
                },
                ConnectedDevice {
                    at: GRILL,
                    fixture: Fixture::Grill,
                    steamer: false,
                    grill: Some(super::super::GrillMount::Pan),
                },
                ConnectedDevice {
                    at: OVEN,
                    fixture: Fixture::Oven,
                    steamer: false,
                    grill: None,
                },
            ],
            racks: Vec::new(),
            pantries: Vec::new(),
        };
        Run::new(
            Recipe::Burger,
            false,
            Mode::Challenge,
            TABLE,
            &connection,
            0,
            false,
            true,
            None,
        )
        .unwrap()
    }

    #[test]
    fn challenge_groups_award_manual_beats_but_not_ignition_or_late_turns() {
        let mut run = burger();
        for (beat, time, credit) in [
            (Beat::HeatHigh, 4000, None),
            (Beat::Turn, 17501, None),
            (Beat::HeatLow, 24500, Some(Technique::Heat)),
            (Beat::Brush, 26500, None),
            (Beat::Turn, 28500, Some(Technique::Turning)),
        ] {
            assert_eq!(
                run.operate(1, GRILL, beat, Gesture::Key, time),
                Ok((RunResult::InProgress, credit))
            );
        }
        assert!(
            run.operate(1, GRILL, Beat::Turn, Gesture::Key, 28500)
                .is_err()
        );
    }
    fn fill_burger(run: &mut Run, toast_taken: u64) {
        for &(lane, at, beat, now, gesture) in &[
            (1, GRILL, Beat::HeatHigh, 4000, Gesture::Key),
            (0, PREP, Beat::Cut, 6000, Gesture::Key),
            (0, PREP, Beat::Cut, 8000, Gesture::Key),
            (1, GRILL, Beat::Turn, 17_000, Gesture::Key),
            (2, OVEN, Beat::Bake, toast_taken - 13_000, Gesture::Key),
            (1, GRILL, Beat::HeatLow, 24_000, Gesture::Key),
            (1, GRILL, Beat::Brush, 26_000, Gesture::Key),
            (1, GRILL, Beat::Turn, 28_000, Gesture::Key),
            (1, GRILL, Beat::Brush, 30_000, Gesture::Key),
            (2, OVEN, Beat::Take, toast_taken, Gesture::Key),
            (1, GRILL, Beat::Take, 35_500, Gesture::Key),
        ] {
            assert_eq!(
                run.apply(lane, at, beat, gesture, now),
                Ok(RunResult::InProgress),
                "{beat:?}"
            );
        }
        for index in 0..4 {
            assert_eq!(
                run.apply(
                    3,
                    TABLE,
                    Beat::Arrange,
                    Gesture::Drop {
                        point: [500, 500],
                        zone: 1
                    },
                    36_000 + index * 900
                ),
                Ok(RunResult::InProgress)
            );
        }
        assert_eq!(
            run.apply(
                3,
                TABLE,
                Beat::Press,
                Gesture::Press { held_ms: 1250 },
                40_500
            ),
            Ok(RunResult::InProgress)
        );
    }

    #[test]
    fn burger_enforces_actual_milliseconds_and_independent_toast_window() {
        for (serve_at, expected) in [
            (55_000, RunResult::Complete(Quality::Perfect, 55_000)),
            (55_001, RunResult::Complete(Quality::Good, 55_001)),
            (64_999, RunResult::Complete(Quality::Good, 64_999)),
            (65_000, RunResult::Failed),
        ] {
            let mut run = burger();
            fill_burger(&mut run, 34_000);
            assert_eq!(
                run.apply(3, TABLE, Beat::Serve, Gesture::Key, serve_at),
                Ok(expected)
            );
        }
        for (toast_taken, quality) in [(33_501, Quality::Perfect), (33_500, Quality::Good)] {
            let mut run = burger();
            fill_burger(&mut run, toast_taken);
            assert_eq!(
                run.apply(3, TABLE, Beat::Serve, Gesture::Key, 44_000),
                Ok(RunResult::Complete(quality, 44_000))
            );
        }
    }
}
