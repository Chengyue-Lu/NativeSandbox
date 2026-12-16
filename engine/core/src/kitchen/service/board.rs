//! Direct cuts are jobs of the physical board. They need neither a dish
//! selection nor the rest of the equipment that might eventually use them.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub(super) struct BoardJob {
    pub at: BlockPosition,
    pub inputs: Vec<Stack>,
    source: Option<PreparationState>,
    style: Option<CutStyle>,
    rhythm: Option<CutRhythm>,
    ready: bool,
}

impl BoardJob {
    pub(super) fn raw(&self) -> Option<Stack> {
        (self.source.is_none() && !self.ready && self.rhythm.is_none()).then_some(self.inputs[0])
    }
    pub(super) fn on_board(
        at: BlockPosition,
        item: &tray::Ingredient,
    ) -> Result<Self, &'static str> {
        let (inputs, source) = match item {
            tray::Ingredient::Raw(s) if super::super::can_cut_raw(s.item) => {
                (vec![s.single()], None)
            }
            tray::Ingredient::Part(p)
                if matches!(
                    p.state,
                    PreparationState::PoachedChicken | PreparationState::Sheet
                ) =>
            {
                (p.inputs.clone(), Some(p.state))
            }
            _ => return Err("这份材料不能上板"),
        };
        Ok(Self {
            at,
            inputs,
            source,
            style: None,
            rhythm: None,
            ready: false,
        })
    }
    pub(super) fn pickup(
        &self,
        owner: BlockPosition,
    ) -> Result<(tray::Ingredient, Option<Stack>), &'static str> {
        if self.rhythm.is_some() {
            return Err("切配尚未结束");
        }
        if let Some(raw) = self.raw() {
            return Ok((tray::Ingredient::Raw(raw), None));
        }
        let state = match self.source {
            Some(PreparationState::PoachedChicken) if self.ready => {
                if self.style == Some(CutStyle::Shred) {
                    PreparationState::ChickenShreds
                } else {
                    PreparationState::ChickenPieces
                }
            }
            Some(PreparationState::Sheet) if self.ready => noodle_state(self.style.unwrap()),
            Some(kind) => kind,
            None => PreparationState::Cut(self.style.ok_or("请先选择刀法")?),
        };
        let ret = if self.source.is_none() {
            crate::survival::meal_container(self.inputs[0].item, true)
                .map(|item| Stack::new(item, 1))
        } else {
            None
        };
        Ok((
            tray::Ingredient::Part(Preparation {
                owner,
                state,
                inputs: self.inputs.clone(),
                vessel: None,
            }),
            ret,
        ))
    }
    fn required(&self) -> Option<CutStyle> {
        match (self.source, self.inputs[0].item) {
            (_, Item::Garlic | Item::DriedChili) => Some(CutStyle::Dice),
            (_, Item::Ginger) => Some(CutStyle::Shred),
            (_, Item::Chili | Item::CleanedWholeFish) => Some(CutStyle::Slice),
            _ => None,
        }
    }
    fn move_food(&mut self, food: &mut FoodBook, storage: Storage) {
        for stack in &mut self.inputs {
            *stack = food.relocate(*stack, storage);
        }
    }

    pub(super) fn view(&self) -> BoardView {
        BoardView {
            lane: 0,
            needed: None,
            piece: Some(self.inputs[0]),
            available: None,
            expected: self.required().or(self.style),
            style: self.style,
            rhythm: self.rhythm,
            ready: self.ready,
            blocked: false,
        }
    }
}
fn noodle_state(style: CutStyle) -> PreparationState {
    match style {
        CutStyle::Slice => PreparationState::WideNoodles,
        CutStyle::Shred => PreparationState::SlicedNoodles,
        CutStyle::Dice => unreachable!(),
    }
}
impl Room {
    pub fn is_cutting(&self, at: BlockPosition) -> bool {
        self.boards.iter().any(|v| v.at == at)
    }
    pub(super) fn load_board(
        &mut self,
        trays: &mut tray::Inputs,
        at: BlockPosition,
        source: BoardSource,
        pantry: &mut intake::Pantry<'_>,
        inv: &mut Inventory,
    ) -> Result<&'static str, &'static str> {
        if self.active.is_some()
            || self.occupied(at)
            || !trays.at(at).is_empty()
            || self.lesson.is_some()
            || self.queue.is_some()
        {
            return Err("请先收好手头的食材");
        }
        if !work::can_use(pantry.connection, self.anchor, at, Worksite::Board) {
            return Err("需要连通的切配板");
        }
        let (inputs, source) = match source {
            BoardSource::Drawer(slot) => {
                let cell =
                    staged_cell(pantry.bins, pantry.staging, slot).ok_or("请选暂存里的食材")?;
                let input = cell
                    .filter(|v| super::super::can_cut_raw(v.item) && inv.food.fresh_enough(*v))
                    .ok_or("请选择能直接切配的新鲜食材")?
                    .single();
                Stack::take_from(cell, 1);
                (vec![input], None)
            }
            BoardSource::Bag(slot) => {
                let item = inv
                    .held(slot)
                    .filter(|&s| super::super::can_cut_raw(s.item) && inv.food.fresh_enough(s))
                    .ok_or("请选择能直接切配的新鲜食材")?
                    .single();
                Stack::take_from(inv.slot_mut(slot).unwrap(), 1);
                (vec![item], None)
            }
            BoardSource::Preparation(slot) => {
                let valid =
                    parts::get(self.anchor, pantry.bins, pantry.staging, slot).is_some_and(|p| {
                        matches!(
                            p.state,
                            PreparationState::PoachedChicken | PreparationState::Sheet
                        ) && p.accepted_by(
                            self.anchor,
                            crate::kitchen::Input::Ready(p.state),
                            &inv.food,
                        )
                    });
                if !valid {
                    return Err("请选择熟鸡或面皮");
                }
                let part = parts::discard(self.anchor, pantry.bins, pantry.staging, slot)?;
                (part.inputs, Some(part.state))
            }
            BoardSource::Seasoning(slot) => {
                let rack = pantry.spice.ok_or("缺少调料架")?;
                let item = pantry
                    .bins
                    .iter()
                    .find(|bin| bin.position == rack)
                    .and_then(|bin| bin.slots().get(slot))
                    .and_then(|s| s.map(|s| s.item))
                    .ok_or("调料格已空")?;
                let options: &'static [Item] = match item {
                    Item::Garlic => &[Item::Garlic],
                    Item::DriedChili => &[Item::DriedChili],
                    Item::Ginger => &[Item::Ginger],
                    Item::Chili => &[Item::Chili],
                    _ => return Err("该调料不能切配"),
                };
                let need =
                    crate::kitchen::Input::Stock(crate::kitchen::menu::spice(options, 1, false));
                let mut chosen = vec![SpiceChoice {
                    at,
                    rack,
                    slot,
                    item,
                }];
                let debit = pantry.draw(
                    self.anchor,
                    &mut chosen,
                    Some((trays, at)),
                    &inv.food,
                    &[need],
                    Default::default(),
                    false,
                )?;
                self.returns.extend(debit.returns);
                (debit.items, None)
            }
        };
        let mut board = BoardJob {
            at,
            inputs,
            source,
            style: None,
            rhythm: None,
            ready: false,
        };
        board.style = board.required();
        board.move_food(&mut inv.food, Storage::Air(at));
        self.boards.push(board);
        Ok("食材已放到切配板")
    }
    pub(super) fn board_input(
        &mut self,
        action: Action,
        now: u64,
        fluent: bool,
        food: &mut FoodBook,
        bins: &mut [crate::OutputBin],
        staging: &StorageLinks,
    ) -> Result<&'static str, &'static str> {
        let addr = match action {
            Action::SelectCut { at, .. }
            | Action::StartCut { at, .. }
            | Action::TakeCut { at, .. }
            | Action::Operate { at, .. } => at,
            _ => return Err("当前不是切配操作"),
        };
        let index = self
            .boards
            .iter()
            .position(|v| v.at == addr)
            .ok_or("板上没有食材")?;
        let job = &mut self.boards[index];
        match action {
            Action::SelectCut { at, style, .. }
                if job.at == at && job.rhythm.is_none() && !job.ready =>
            {
                if job.required().is_some_and(|s| s != style) {
                    return Err("这份食材需要另一种刀法");
                }
                if matches!(
                    job.source,
                    Some(PreparationState::PoachedChicken | PreparationState::Sheet)
                ) && style == CutStyle::Dice
                {
                    return Err(if job.source == Some(PreparationState::Sheet) {
                        "请选择切面或宽面"
                    } else {
                        "熟鸡可切件或拆丝"
                    });
                }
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
                if job.inputs.iter().any(|&s| !food.fresh_enough(s)) {
                    return Err("食材已变质，请清理");
                }
                job.move_food(food, Storage::Working);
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
                job.move_food(food, Storage::Air(job.at));
                Ok("错过节拍，可重新开始")
            }
            Action::TakeCut { at, .. } if job.at == at && job.rhythm.is_none() => {
                let spoiled = job.inputs.iter().any(|&v| !food.fresh_enough(v));
                if !spoiled && !job.ready && job.source.is_none() {
                    if !deposit_staged(bins, staging, food, job.inputs[0]) {
                        return Err("暂存已满");
                    }
                    self.boards.remove(index);
                    return Ok("食材已放回暂存");
                }
                if !spoiled {
                    let state = match job.source {
                        Some(PreparationState::PoachedChicken) if job.ready => {
                            if job.style == Some(CutStyle::Shred) {
                                PreparationState::ChickenShreds
                            } else {
                                PreparationState::ChickenPieces
                            }
                        }
                        Some(PreparationState::Sheet) if job.ready => {
                            noodle_state(job.style.unwrap())
                        }
                        Some(source) => source,
                        None => PreparationState::Cut(job.style.unwrap()),
                    };
                    let mut part = Preparation {
                        owner: self.anchor,
                        state,
                        inputs: job.inputs.clone(),
                        vessel: None,
                    };
                    parts::put(&mut part, bins, staging, food)?;
                }
                if job.source.is_none() {
                    self.returns.extend(
                        crate::survival::meal_container(job.inputs[0].item, true)
                            .map(|item| Stack::new(item, 1)),
                    );
                }
                self.boards.remove(index);
                self.return_to_kitchen(food, bins, staging);
                Ok(if spoiled {
                    "已清理变质备料"
                } else {
                    "切配件已收好"
                })
            }
            _ => Err("切配板正在使用"),
        }
    }
    pub(super) fn tick_boards(
        &mut self,
        now: u64,
        food: &mut FoodBook,
        world: &World<DenseSection>,
        progress: &mut Progress,
    ) {
        for board in &mut self.boards {
            if board.tick(now, food, world) {
                progress.record_perfect_group(Technique::Cutting);
            }
        }
    }
}
impl BoardJob {
    fn tick(&mut self, now: u64, food: &mut FoodBook, world: &World<DenseSection>) -> bool {
        let job = self;
        let Some(clock) = job.rhythm else {
            return false;
        };
        let miss = clock.missed(now)
            || super::super::Fixture::at(world, job.at) != Some(super::super::Fixture::Board);
        if !miss && now < clock.finish_ms() {
            return false;
        }
        job.rhythm = None;
        job.move_food(food, Storage::Air(job.at));
        job.ready = !miss && clock.next_ms().is_none();
        job.ready && clock.gold()
    }
}
