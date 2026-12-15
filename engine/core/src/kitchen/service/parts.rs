//! Kitchen-only preparations take real space in the drawer/cabinet. They never
//! become a Stack in the general inventory. Ingredient batches remain authoritative.
use super::*;
use crate::OutputBin;

/// All kitchen-only food uses this one representation. One entry is one
/// portion. Never serialize a controller, intended dish, step number or clock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Preparation {
    owner: BlockPosition,
    state: PreparationState,
    inputs: Vec<Stack>,
    vessel: Option<Item>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparationView {
    pub slot: usize,
    pub item: Item,
    pub state: PreparationState,
    pub local: bool,
    pub spoilage: u8,
}

impl Preparation {
    pub(super) fn cut(owner: BlockPosition, stack: Stack, style: CutStyle) -> Self {
        Self {
            owner,
            state: PreparationState::Cut(style),
            inputs: vec![stack],
            vessel: None,
        }
    }
    pub(crate) fn sheet(owner: BlockPosition, stack: Stack) -> Self {
        Self {
            owner,
            state: PreparationState::Sheet,
            inputs: vec![stack],
            vessel: None,
        }
    }
    pub(crate) fn take_sheet(
        bin: &mut OutputBin,
        owner: BlockPosition,
        food: &FoodBook,
    ) -> Option<Stack> {
        let i = bin.preparations.iter().position(|p| {
            p.owner == owner
                && p.state == PreparationState::Sheet
                && p.inputs.len() == 1
                && food.fresh_enough(p.inputs[0])
        })?;
        Some(bin.preparations.remove(i).inputs[0])
    }
    pub(crate) fn contents(&self) -> &[Stack] {
        &self.inputs
    }
    pub(crate) fn valid(&self) -> bool {
        !self.inputs.is_empty()
            && self.inputs.iter().all(|s| s.valid())
            && self.vessel.is_none_or(vessel)
            && match self.state {
                PreparationState::Cut(_) => self.inputs.len() == 1,
                PreparationState::Sheet => {
                    self.inputs.len() == 1 && self.inputs[0].item == Item::DirectDough
                }
                _ => true,
            }
    }
    pub(crate) fn view(&self, owner: BlockPosition, slot: usize) -> PreparationView {
        PreparationView {
            slot,
            item: self.inputs[0].item,
            state: self.state,
            local: owner == self.owner,
            spoilage: 0,
        }
    }
    pub(super) fn matches(
        &self,
        owner: BlockPosition,
        spec: crate::kitchen::menu::CutSpec,
        food: &FoodBook,
    ) -> bool {
        self.owner == owner
            && self.reuse_cut().is_some_and(|(s, c)| {
                spec.accepts.contains(&s.item) && c == spec.style(s.item) && food.fresh_enough(s)
            })
    }
    pub(crate) fn utensils(&self) -> impl Iterator<Item = Stack> {
        self.vessel.map(|i| Stack::new(i, 1)).into_iter()
    }
    pub(super) fn reuse_cut(&self) -> Option<(Stack, CutStyle)> {
        match self.state {
            PreparationState::Cut(style) => Some((self.inputs[0], style)),
            _ => None,
        }
    }
}

// A step defines the food state it yields. Receiving that state substitutes for
// exactly the food-making prefix. Ordering constraints alone never merge food.
fn scope(d: crate::kitchen::Definition, i: usize, k: usize) -> u8 {
    (1 << i) | d.lanes[i].steps[k].joins
}

impl Order {
    fn preparations(
        &self,
        owner: BlockPosition,
        now: u64,
    ) -> Result<Vec<Preparation>, &'static str> {
        if self.board.is_some_and(|b| b.rhythm.is_some()) {
            return Err("请等这组切配完成");
        }
        if self.heat.iter().any(|h| self.run.step(h.lane).is_some()) {
            return Err("锅中仍有食材，请完成热段再收存");
        }
        let def = self.run.definition();
        let mut used = vec![false; self.tray.len()];
        let mut result = Vec::new();
        let mut vessel = self.vessel;
        for (i, lane) in def.lanes.iter().enumerate().rev() {
            let Some((n, _)) = self.run.lane_progress(i) else {
                continue;
            };
            let Some(k) = n.checked_sub(1).map(usize::from) else {
                continue;
            };
            let Some(state) = lane.steps[k].output else {
                continue;
            };
            if self
                .run
                .prompt(i)
                .and_then(|p| p.due_ms)
                .is_some_and(|due| now < due)
            {
                return Err("请先完成当前加工");
            }
            let mask = scope(def, i, k);
            let mut inputs = Vec::new();
            for (idx, &phase) in self.source.iter().enumerate() {
                let transferred = self
                    .heat
                    .iter()
                    .any(|h| h.started && h.lane == i && h.pieces.contains(&idx));
                if !used[idx]
                    && (transferred || phase.is_some_and(|Phase(j, _)| mask & (1 << j) != 0))
                {
                    used[idx] = true;
                    inputs.push(self.tray[idx]);
                }
            }
            if !inputs.is_empty() {
                result.push(Preparation {
                    owner,
                    state,
                    inputs,
                    vessel: if state == PreparationState::BeatenEgg {
                        vessel.take()
                    } else {
                        None
                    },
                });
            }
        }
        for &(idx, style) in &self.finished_cuts {
            if !used[idx] {
                used[idx] = true;
                result.push(Preparation {
                    owner,
                    state: PreparationState::Cut(style),
                    inputs: vec![self.tray[idx]],
                    vessel: None,
                });
            }
        }
        if used.iter().any(|x| !*x) || vessel.is_some() {
            return Err("请先完成工位上的这一步");
        }
        Ok(result)
    }

    pub(super) fn receive(
        &mut self,
        part: Preparation,
        lane: usize,
        step: usize,
        owner: BlockPosition,
        food: &mut FoodBook,
        now: u64,
    ) {
        let d = self.run.definition();
        debug_assert_eq!(d.lanes[lane].steps[step].output, Some(part.state));
        let covered = scope(d, lane, step);
        self.run.accept_output(lane, step, covered, now);
        for input in part.inputs {
            if let Some(meal) = input.meal() {
                for (n, v) in self.ingredients.iter_mut().zip(meal.nutrients) {
                    *n = n.saturating_add(v).min(20);
                }
            }
            let idx = self.tray.len();
            if matches!(
                part.state,
                PreparationState::ChickenPieces
                    | PreparationState::ToastedBread
                    | PreparationState::Dumplings
            ) {
                self.cut_pieces.push(idx);
            }
            self.tray.push(food.relocate(input, Storage::Air(owner)));
            self.source.push(Some(Phase(lane, step as u8)));
        }
        self.vessel = self.vessel.or(part.vessel);
    }
    pub(super) fn use_local_output(
        &mut self,
        lane: usize,
        owner: BlockPosition,
        bins: &mut [OutputBin],
        staging: [Option<BlockPosition>; 2],
        food: &mut FoodBook,
        now: u64,
    ) -> bool {
        if self.run.mode != Mode::Daily {
            return false;
        }
        let d = self.run.definition();
        for (k, step) in d.lanes[lane].steps.iter().enumerate().rev() {
            let Some(state) = step.output else {
                continue;
            };
            for pos in staging.into_iter().flatten() {
                let Some(bin) = bins.iter_mut().find(|b| b.position == pos) else {
                    continue;
                };
                if let Some(index) = bin.preparations.iter().position(|p| {
                    p.owner == owner
                        && p.state == state
                        && p.inputs.iter().all(|&s| food.fresh_enough(s))
                }) {
                    let part = bin.preparations.remove(index);
                    self.receive(part, lane, k, owner, food, now);
                    return true;
                }
            }
        }
        false
    }
    pub(super) fn update_freshness(&mut self, owner: BlockPosition, food: &mut FoodBook, now: u64) {
        if self.run.mode != Mode::Daily {
            return;
        }
        self.protected.resize(self.tray.len(), false);
        for (i, stack) in self.tray.iter_mut().enumerate() {
            let cutting = self
                .board
                .is_some_and(|b| b.tray_slot == i && b.rhythm.is_some());
            let heating = self.heat.iter().any(|h| {
                h.started
                    && h.pieces.contains(&i)
                    && self
                        .run
                        .prompt(h.lane)
                        .is_some_and(|p| p.due_ms.is_some_and(|t| now < t))
            });
            let mixing = self.source[i].is_some_and(|Phase(lane, _)| {
                self.run.definition().lanes[lane].site == Worksite::Table
                    && self
                        .run
                        .prompt(lane)
                        .is_some_and(|p| p.due_ms.is_some_and(|t| now < t))
            });
            let working = cutting || heating || mixing;
            if self.protected[i] != working {
                *stack = food.relocate(
                    *stack,
                    if working {
                        Storage::Working
                    } else {
                        Storage::Air(owner)
                    },
                );
                self.protected[i] = working;
            }
        }
    }
}

impl Room {
    pub(super) fn store_work(
        &mut self,
        bins: &mut [OutputBin],
        staging: [Option<BlockPosition>; 2],
        food: &mut FoodBook,
        now: u64,
    ) -> Result<&'static str, &'static str> {
        let order = self.active.as_ref().ok_or("当前没有备料")?;
        if order.run.mode != Mode::Daily {
            return Err("仅限日常备料");
        }
        if order.tray.iter().any(|s| !food.fresh_enough(*s)) {
            self.close();
            self.return_to_kitchen(food, bins, staging);
            return Ok("已清理变质备料，收回器具");
        }
        let mut parts = order.preparations(self.anchor, now)?;
        let mut slots = Vec::new();
        for pos in staging.into_iter().flatten() {
            if let Ok(i) = bins.binary_search_by_key(&pos, |b| b.position) {
                slots.extend(std::iter::repeat_n(
                    i,
                    bins[i].slots().iter().filter(|s| s.is_none()).count(),
                ));
            }
        }
        if slots.len() < parts.len() {
            return Err("请先给半成品腾出储物格");
        }
        for (mut part, i) in parts.drain(..).zip(slots) {
            let storage = bins[i].stored_food();
            for stack in &mut part.inputs {
                *stack = food.relocate(*stack, storage);
            }
            bins[i].store_preparation(part);
        }
        let mut order = self.active.take().unwrap();
        self.returns.append(&mut order.returns);
        self.queue = None;
        self.return_to_kitchen(food, bins, staging);
        Ok("备料已留在本厨房")
    }

    pub(super) fn reopen(
        &mut self,
        discard: bool,
        bins: &mut [OutputBin],
        staging: [Option<BlockPosition>; 2],
        mut slot: usize,
        connection: &Connection,
        food: &mut FoodBook,
        progress: &Progress,
        now: u64,
    ) -> Result<&'static str, &'static str> {
        if self.free.is_some()
            || self.served.is_some()
            || self.lesson.is_some()
            || self.queue.is_some()
        {
            return Err("请先收好当前备料");
        }
        for pos in staging.into_iter().flatten() {
            let Ok(i) = bins.binary_search_by_key(&pos, |b| b.position) else {
                continue;
            };
            let bin = &mut bins[i];
            let count = bin.slots().len();
            if slot >= count + bin.preparations.len() {
                slot -= count + bin.preparations.len();
                continue;
            }
            let index = slot.checked_sub(count).ok_or("这里没有半成品")?;
            let part = &bin.preparations[index];
            if part.owner != self.anchor {
                return Err("请接回原厨房使用");
            }
            if self
                .active
                .as_ref()
                .is_some_and(|order| order.run.mode != Mode::Daily)
            {
                return Err("本次制作只用已经备好的材料");
            }
            if discard {
                self.returns
                    .extend(bin.preparations.remove(index).utensils());
                self.return_to_kitchen(food, bins, staging);
                return Ok("已清理这份半成品");
            }
            if !part.inputs.iter().all(|s| food.fresh_enough(*s)) {
                return Err("这份备料已变质");
            }
            if matches!(part.state, PreparationState::Cut(_)) {
                return Err("在需要这种切法的工位取用");
            }
            if let Some(order) = self.active.as_mut() {
                let d = order.run.definition();
                for (lane, worksite) in d.lanes.iter().enumerate() {
                    for (step, spec) in worksite.steps.iter().enumerate() {
                        if spec.output != Some(part.state) {
                            continue;
                        }
                        let mask = scope(d, lane, step);
                        if !order.run.supports(connection)
                            || order.run.workstations().any(|(i, _, _)| {
                                mask & (1 << i) != 0
                                    && order.run.lane_progress(i).is_none_or(|(n, _)| n > 0)
                            })
                            || order
                                .source
                                .iter()
                                .flatten()
                                .any(|p| mask & (1 << p.0) != 0)
                            || order.heat.iter().any(|h| mask & (1 << h.lane) != 0)
                        {
                            return Err("这个步骤已经放入了其他食材或厨具未接通");
                        }
                        let part = bin.preparations.remove(index);
                        order.receive(part, lane, step, self.anchor, food, now);
                        return Ok("已放入半成品");
                    }
                }
                return Err("当前工序用不到这种半成品");
            }
            let choices = part.state.receivers();
            let &[(recipe, lane, step)] = choices.as_slice() else {
                return Err("请到工位选择这份备料的用途");
            };
            let part = part.clone();
            self.begin(
                recipe,
                Mode::Daily,
                false,
                None,
                connection,
                progress,
                food,
                now,
                bins,
                staging,
                None,
            )?;
            bins[i].preparations.remove(index);
            self.active
                .as_mut()
                .unwrap()
                .receive(part, lane, step, self.anchor, food, now);
            return Ok("已接续这份备料");
        }
        Err("这里没有半成品")
    }
}

impl PreparationState {
    pub fn receivers(self) -> Vec<(Recipe, usize, usize)> {
        let mut results = Vec::new();
        for &recipe in Recipe::ALL {
            for (i, lane) in recipe.definition().lanes.iter().enumerate() {
                for (k, step) in lane.steps.iter().enumerate() {
                    if step.output == Some(self) {
                        results.push((recipe, i, k));
                    }
                }
            }
        }
        results
    }
}
