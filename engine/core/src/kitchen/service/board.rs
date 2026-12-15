//! Direct cuts are jobs of the physical board. They need neither a dish
//! selection nor the rest of the equipment that might eventually use them.
use super::*;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub(super) struct BoardJob {
    pub at: BlockPosition,
    pub input: Stack,
    style: Option<CutStyle>,
    rhythm: Option<CutRhythm>,
    ready: bool,
}

impl BoardJob {
    pub(super) fn view(self) -> BoardView {
        BoardView {
            lane: 0,
            needed: None,
            piece: Some(self.input),
            available: None,
            expected: self.style,
            style: self.style,
            rhythm: self.rhythm,
            ready: self.ready,
            blocked: false,
        }
    }
}
impl Room {
    pub fn free_board(&self) -> Option<BlockPosition> {
        self.free.as_ref().map(|v| v.at)
    }
    pub(super) fn load_board(
        &mut self,
        at: BlockPosition,
        slot: usize,
        connection: &Connection,
        food: &FoodBook,
        bins: &mut [crate::OutputBin],
        staging: [Option<BlockPosition>; 2],
    ) -> Result<&'static str, &'static str> {
        if self.active.is_some()
            || self.free.is_some()
            || self.served.is_some()
            || self.lesson.is_some()
            || self.queue.is_some()
        {
            return Err("请先收好手头的食材");
        }
        if connection.owner() != Some(self.anchor)
            || !connection
                .devices
                .iter()
                .any(|d| d.at == at && d.fixture == super::super::Fixture::Board)
        {
            return Err("需要连通的切配板");
        }
        let cell = staged_cell(bins, staging, slot).ok_or("请选暂存里的食材")?;
        let input = cell
            .filter(|v| super::super::can_cut_raw(v.item) && food.fresh_enough(*v))
            .ok_or("请选择能直接切配的新鲜食材")?
            .single();
        Stack::take_from(cell, 1);
        self.free = Some(BoardJob {
            at,
            input,
            style: None,
            rhythm: None,
            ready: false,
        });
        Ok("食材已放到切配板")
    }
    pub(super) fn board_input(
        &mut self,
        action: Action,
        now: u64,
        fluent: bool,
        food: &mut FoodBook,
        bins: &mut [crate::OutputBin],
        staging: [Option<BlockPosition>; 2],
    ) -> Result<&'static str, &'static str> {
        let job = self.free.as_mut().ok_or("板上没有食材")?;
        match action {
            Action::SelectCut { at, style, .. }
                if job.at == at && job.rhythm.is_none() && !job.ready =>
            {
                job.style = Some(style);
                Ok(style.label())
            }
            Action::StartCut { at, assisted, .. }
                if job.at == at && job.rhythm.is_none() && !job.ready =>
            {
                if assisted && !fluent {
                    return Err("需要手动完成切配");
                }
                let style = job.style.ok_or("请选择刀法")?;
                if !food.fresh_enough(job.input) {
                    return Err("食材已变质，请清理");
                }
                job.input = food.relocate(job.input, Storage::Working);
                job.rhythm = Some(CutRhythm::new(style, now, assisted));
                Ok("切配开始")
            }
            Action::Operate {
                at,
                beat: Beat::Cut,
                gesture: Gesture::Key,
                sub_tick_ms,
                ..
            } if job.at == at => {
                let clock = job
                    .rhythm
                    .as_mut()
                    .filter(|clock| clock.next_ms().is_some())
                    .ok_or("请先开始手动切配")?;
                if clock.strike(now + u64::from(sub_tick_ms.min(49))) {
                    return Ok("落刀");
                }
                job.rhythm = None;
                job.input = food.relocate(job.input, Storage::Air(job.at));
                Ok("错过节拍，可重新开始")
            }
            Action::TakeCut { at, .. } if job.at == at && job.rhythm.is_none() => {
                if !food.fresh_enough(job.input) {
                    self.returns.extend(
                        crate::survival::meal_container(job.input.item, true)
                            .map(|item| Stack::new(item, 1)),
                    );
                    self.free = None;
                    return Ok("已清理变质备料");
                }
                if !job.ready {
                    if !deposit_staged(bins, staging, food, job.input) {
                        return Err("暂存已满");
                    }
                    self.free = None;
                    return Ok("食材已放回暂存");
                }
                let bin = staging
                    .into_iter()
                    .flatten()
                    .find_map(|at| {
                        bins.iter()
                            .position(|b| b.position == at && b.slots().iter().any(Option::is_none))
                    })
                    .ok_or("需要一格暂存半成品")?;
                let stack = food.relocate(job.input, bins[bin].stored_food());
                bins[bin].store_preparation(Preparation::cut(
                    self.anchor,
                    stack,
                    job.style.unwrap(),
                ));
                self.returns.extend(
                    crate::survival::meal_container(job.input.item, true)
                        .map(|item| Stack::new(item, 1)),
                );
                self.free = None;
                self.return_to_kitchen(food, bins, staging);
                Ok("切配件已收好")
            }
            _ => Err("切配板正在使用"),
        }
    }
    pub(super) fn tick_board(
        &mut self,
        now: u64,
        food: &mut FoodBook,
        world: &World<DenseSection>,
    ) -> bool {
        let Some(job) = &mut self.free else {
            return false;
        };
        let Some(clock) = job.rhythm else {
            return false;
        };
        let miss = clock.missed(now)
            || super::super::Fixture::at(world, job.at) != Some(super::super::Fixture::Board);
        if !miss && now < clock.finish_ms() {
            return false;
        }
        job.rhythm = None;
        job.input = food.relocate(job.input, Storage::Air(job.at));
        job.ready = !miss && clock.next_ms().is_none();
        job.ready && clock.gold()
    }
}
