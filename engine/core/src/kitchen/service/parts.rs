//! Kitchen-only preparations take real space in the drawer/cabinet. They never
//! become a Stack in the general inventory. Ingredient batches remain authoritative.
use super::*;
use crate::OutputBin;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Preparation {
    owner: BlockPosition,
    form: Form,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Form {
    Cut { style: CutStyle, stack: Stack },
    Batch(Box<Order>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparationView {
    pub slot: usize,
    pub item: Item,
    pub style: Option<CutStyle>,
    pub recipe: Option<Recipe>,
    pub local: bool,
    pub spoilage: u8,
}

impl Preparation {
    pub(crate) fn contents(&self) -> &[Stack] {
        match &self.form {
            Form::Cut { stack, .. } => std::slice::from_ref(stack),
            Form::Batch(order) => &order.tray,
        }
    }
    pub(crate) fn valid(&self) -> bool {
        !self.contents().is_empty()
            && self.contents().iter().all(|s| s.valid())
            && match &self.form {
                Form::Batch(order) => {
                    order.run.mode == Mode::Daily && order.source.len() == order.tray.len()
                }
                _ => true,
            }
    }
    pub(crate) fn view(&self, owner: BlockPosition, slot: usize) -> PreparationView {
        let local = self.owner == owner;
        match &self.form {
            Form::Cut { style, stack } => PreparationView {
                slot,
                spoilage: 0,
                item: stack.item,
                style: Some(*style),
                recipe: None,
                local,
            },
            Form::Batch(order) => PreparationView {
                slot,
                spoilage: 0,
                item: order.tray[0].item,
                style: None,
                recipe: Some(order.run.recipe()),
                local,
            },
        }
    }
    pub(super) fn matches(
        &self,
        owner: BlockPosition,
        spec: crate::kitchen::menu::CutSpec,
        food: &FoodBook,
    ) -> bool {
        self.owner == owner
            && matches!(&self.form,Form::Cut{stack,style} if spec.accepts.contains(&stack.item) && *style==spec.style(stack.item) && food.fresh_enough(*stack))
    }
    pub(crate) fn utensils(&self) -> impl Iterator<Item = Stack> {
        let vessel = match &self.form {
            Form::Batch(order) => order.vessel,
            _ => None,
        };
        vessel.map(|i| Stack::new(i, 1)).into_iter()
    }
    pub(super) fn reuse_cut(&self) -> Option<(Stack, CutStyle)> {
        if let Form::Cut { stack, style } = self.form {
            Some((stack, style))
        } else {
            None
        }
    }
}

impl Order {
    /// A partly assembled or seasoned batch stays together. Independently cut
    /// pieces may instead move to any compatible recipe in this kitchen.
    fn preparations(&self, owner: BlockPosition) -> Result<Vec<Preparation>, &'static str> {
        if self.board.is_some_and(|b| b.rhythm.is_some()) {
            return Err("请等这组切配完成");
        }
        if self
            .heat
            .iter()
            .any(|h| h.started && self.run.step(h.lane).is_some())
        {
            return Err("锅中仍在加工，请先完成热段");
        }
        if self.tray.is_empty() {
            return Ok(vec![]);
        }
        let just_cuts = self.tray.len() == self.finished_cuts.len()
            && self.heat.is_empty()
            && self.run.workstations().all(|(i, _, site)| {
                site == Worksite::Board || self.run.lane_progress(i).unwrap().0 == 0
            });
        if just_cuts {
            return Ok(self
                .finished_cuts
                .iter()
                .map(|&(i, style)| Preparation {
                    owner,
                    form: Form::Cut {
                        stack: self.tray[i],
                        style,
                    },
                })
                .collect());
        }
        let mut saved = self.clone();
        saved.returns.clear();
        Ok(vec![Preparation {
            owner,
            form: Form::Batch(Box::new(saved)),
        }])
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
        let mut parts = order.preparations(self.anchor)?;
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
            match &mut part.form {
                Form::Cut { stack, .. } => *stack = food.relocate(*stack, storage),
                Form::Batch(batch) => {
                    for stack in &mut batch.tray {
                        *stack = food.relocate(*stack, storage);
                    }
                    batch.protected.fill(false);
                }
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
    ) -> Result<&'static str, &'static str> {
        if self.active.is_some()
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
            if discard {
                self.returns
                    .extend(bin.preparations.remove(index).utensils());
                self.return_to_kitchen(food, bins, staging);
                return Ok("已清理这份半成品");
            }
            let Form::Batch(order) = &part.form else {
                return Err("选择需要该切法的菜，在切配板取用");
            };
            if !order.run.supports(connection) {
                return Err("请接回原先的厨具");
            }
            if !order.tray.iter().all(|s| food.fresh_enough(*s)) {
                return Err("这份备料已变质");
            }
            let Form::Batch(mut order) = bin.preparations.remove(index).form else {
                unreachable!()
            };
            for s in &mut order.tray {
                *s = food.relocate(*s, Storage::Air(self.anchor));
            }
            self.active = Some(*order);
            return Ok("已接续这份备料");
        }
        Err("这里没有半成品")
    }
}
