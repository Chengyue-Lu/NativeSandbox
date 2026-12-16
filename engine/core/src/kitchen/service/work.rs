//! One process per physical device. No dish schedule, global timer or notebook
//! is saved here. Finished preparations and unclaimed meals still occupy a device.
use super::*;
use crate::kitchen::{ActionStep, Fixture, GrillMount, Output, Process};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkAction {
    Load(Process),
    LoadManual(Process),
    Continue(Process),
    Perform(Beat, Gesture),
    Collect,
    Discard,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct StationJob {
    at: BlockPosition,
    process: Process,
    next: u8,
    remaining_ticks: u32,
    heat_left: u32,
    setting: Option<Beat>,
    items: Vec<Stack>,
    part_states: Vec<PreparationState>,
    vessel: Option<Item>,
    serving: Option<Stack>,
    positions: [Option<u8>; 3],
    mistake: bool,
    protected: bool,
    paused: bool,
    #[serde(default)]
    assist: Option<Technique>,
    #[serde(default)]
    group: run::ManualGroup,
    #[serde(default)]
    overdue: u32,
}

// 1.3 s is the centre of the same press gauge used for training and
// challenges. In daily mode a quick tap spends the remaining time.
const PRESS_TICKS: u32 = 26;
impl Process {
    pub fn assistance(self, progress: &Progress) -> Option<Technique> {
        self.rule()
            .steps
            .iter()
            .filter(|s| s.inputs.is_empty())
            .find_map(|s| {
                let t = run::ManualGroup::technique(
                    s.beat,
                    s.wait_ms > 0 || s.beat == Beat::Turn && self.total_heat_ms() > 0,
                )?;
                (s.beat != Beat::Arrange && progress.fluent(t)).then_some(t)
            })
    }
}

impl StationJob {
    pub fn heat_needed_ticks(&self) -> u32 {
        let r = self.process.rule();
        if !r.hot() || self.ready() {
            return 0;
        }
        let i = self.index();
        if r.steps[i].beat == Beat::Take
            || r.steps[i].beat == Beat::Serve
            || i > 0 && self.setting.is_none()
        {
            return 0;
        }
        let rest = r.steps[i + 1..]
            .iter()
            .map(|s| s.wait_ms.div_ceil(50))
            .sum::<u32>();
        let direct = if i == 0 {
            self.process.total_heat_ms().div_ceil(50)
        } else {
            self.heat_left
        };
        rest.max(direct).max(1)
    }
    // Opening the firebox before loading is an explicit choice. Once the
    // load has succeeded start the normal first heat setting, without an
    // extra click. Subsequent heat changes are still the player's job.
    fn on_preheated_stove(&mut self, fires: &mut Fires, food: &mut FoodBook) {
        let Some(wet) = fires.preheat(self.at) else {
            return;
        };
        let Some(first) = self.current() else {
            return;
        };
        if !self.process.rule().hot()
            || !first.inputs.is_empty()
            || first.wait_ms != 0
            || !matches!(
                first.beat,
                Beat::HeatLow
                    | Beat::HeatMedium
                    | Beat::HeatHigh
                    | Beat::Steam
                    | Beat::Bake
                    | Beat::BakeLow
                    | Beat::BakeHigh
            )
        {
            return;
        }
        fires.use_site(self.at);
        if self.heat_needed_ticks() > fires.left(self.at) {
            return;
        }
        self.next = 1;
        self.heat_left = self.process.total_heat_ms().div_ceil(50);
        self.setting = Some(first.beat);
        self.prepare_step();
        if self.current().is_some_and(|s| s.beat == Beat::Steam) {
            self.remaining_ticks = self.remaining_ticks.saturating_sub(wet);
        }
        self.relocate(food, self.remaining_ticks > 0 || self.heat_left > 0);
    }
    fn timed(&self) -> bool {
        self.current().is_some_and(|s| {
            s.wait_ms > 0 || s.beat == Beat::Turn && self.process.total_heat_ms() > 0
        })
    }
    pub fn manual_skill(&self) -> Option<Technique> {
        run::ManualGroup::technique(self.current()?.beat, self.timed())
    }
    pub fn assisted(&self) -> bool {
        self.assist.is_some()
            && self.assist == self.manual_skill()
            && self
                .current()
                .is_some_and(|s| s.inputs.is_empty() && s.beat != Beat::Arrange)
    }
    /// A turn is judged against the middle of the existing heat budget.
    /// It does not set a second cooking clock or change the result.
    pub fn timing_offset_ms(&self) -> Option<i64> {
        match self.manual_skill()? {
            Technique::Turning if self.process.total_heat_ms() == 0 => {
                Some((i64::from(self.overdue) - i64::from(self.remaining_ticks)) * 50)
            }
            Technique::Turning => {
                Some(i64::from(self.process.total_heat_ms() / 2) - i64::from(self.heat_left_ms()))
            }
            Technique::Heat => {
                Some((i64::from(self.overdue) - i64::from(self.remaining_ticks)) * 50)
            }
            _ => None,
        }
    }
    fn prepare_step(&mut self) {
        self.overdue = 0;
        self.remaining_ticks = self.current().map_or(0, |s| s.wait_ms.div_ceil(50));
        if self.assisted() && self.current().is_some_and(|s| s.beat == Beat::Press) {
            self.remaining_ticks = PRESS_TICKS;
        }
    }
    fn apply_assist(&mut self) {
        if !self.assisted()
            || self.remaining_ticks > 0
            || self.timing_offset_ms().is_some_and(|offset| offset < 0)
        {
            return;
        }
        let Some(step) = self.current() else { return };
        // An automatic step never draws from another cell, selects a
        // plating zone or releases a finished item.
        match step.beat {
            Beat::HeatLow | Beat::HeatMedium | Beat::HeatHigh => self.setting = Some(step.beat),
            Beat::Press | Beat::Turn => {}
            _ => return,
        }
        self.next += 1;
        let _ = self
            .group
            .finish(step.beat, true, self.current().map(|s| s.beat), false);
        self.prepare_step();
    }
    pub(super) fn pickup(&self, owner: BlockPosition) -> Result<tray::Ingredient, &'static str> {
        if !self.ready() {
            return Err("工序尚未完成");
        }
        if let Some(meal) = self.serving {
            return Ok(tray::Ingredient::Raw(meal));
        }
        let Output::Intermediate(state) = self.process.rule().result else {
            return Err("没有可取物品");
        };
        Ok(tray::Ingredient::Part(Preparation {
            owner,
            state,
            inputs: self.items.clone(),
            vessel: self.vessel,
        }))
    }
    pub fn at(&self) -> BlockPosition {
        self.at
    }
    pub fn process(&self) -> Process {
        self.process
    }
    pub fn current(&self) -> Option<&'static ActionStep> {
        self.process.rule().steps.get(self.next as usize)
    }
    pub fn remaining_ms(&self) -> u32 {
        self.remaining_ticks.max(
            if self.current().is_some_and(|s| {
                matches!(s.beat, Beat::Take | Beat::Serve)
                    || (s.beat == Beat::Add
                        && matches!(self.process, Process::Glaze | Process::FryTofu))
            }) {
                self.heat_left
            } else {
                0
            },
        ) * 50
    }
    pub fn heat_left_ms(&self) -> u32 {
        self.heat_left * 50
    }
    pub fn paused(&self) -> bool {
        self.paused
    }
    pub fn items(&self) -> &[Stack] {
        &self.items
    }
    pub fn part_states(&self) -> &[PreparationState] {
        &self.part_states
    }
    pub fn serving(&self) -> Option<Stack> {
        self.serving
    }
    pub fn index(&self) -> usize {
        self.next as usize
    }
    /// Keeping the cooked base in its actual vessel does not relight the stove.
    pub fn continuations(&self) -> impl Iterator<Item = Process> + '_ {
        let current = self.process.rule();
        Process::ALL.iter().copied().filter(move |p| {
            let next=p.rule();
            self.ready() && current.hot() && current.site==next.site &&
            matches!(next.load,[crate::kitchen::Input::Ready(state)] if current.result==Output::Intermediate(*state))
        })
    }
    pub fn ready(&self) -> bool {
        self.current().is_none()
    }
    pub fn heat(&self) -> Option<Beat> {
        self.setting
    }
    pub fn prompt(&self, tick: u64) -> Option<Prompt> {
        let step = self.current()?;
        Some(Prompt {
            beat: step.beat,
            due_ms: (step.wait_ms > 0 || self.remaining_ms() > 0)
                .then(|| tick * 50 + u64::from(self.remaining_ms())),
            needs_other_lane: false,
        })
    }
    pub(super) fn contents(&self) -> impl Iterator<Item = Stack> + '_ {
        self.items.iter().copied().chain(self.serving)
    }
    fn relocate(&mut self, food: &mut FoodBook, working: bool) {
        if working != self.protected {
            let location = if working {
                Storage::Working
            } else {
                Storage::Air(self.at)
            };
            for s in &mut self.items {
                *s = food.relocate(*s, location);
            }
            self.protected = working;
        }
    }
    pub(super) fn tick(&mut self, food: &mut FoodBook, available: bool) {
        self.paused = !available;
        if available {
            if self.remaining_ticks > 0 {
                self.remaining_ticks -= 1;
            } else if matches!(
                self.manual_skill(),
                Some(Technique::Heat | Technique::Turning)
            ) {
                self.overdue = self.overdue.saturating_add(1);
            }
            self.heat_left = self.heat_left.saturating_sub(1);
            self.apply_assist();
        }
        self.relocate(
            food,
            (self.remaining_ticks > 0 || self.heat_left > 0) && available,
        );
    }
    fn add(&mut self, debit: intake::Draw, food: &mut FoodBook) {
        self.items.extend(
            debit
                .items
                .into_iter()
                .map(|s| food.relocate(s, Storage::Air(self.at))),
        );
        self.part_states.extend(debit.parts);
        self.vessel = self.vessel.or(debit.vessel);
    }
    fn emit(&mut self, recipe: Recipe, food: &mut FoodBook) -> Quality {
        let quality = if self.mistake {
            Quality::Ordinary
        } else {
            Quality::Good
        };
        let mut nutrients = [0_u8; 4];
        for stack in &self.items {
            if let Some(profile) = stack.meal() {
                for (n, v) in nutrients.iter_mut().zip(profile.nutrients) {
                    *n = n.saturating_add(v).min(20);
                }
            }
        }
        let [a, b, c] = self.positions;
        let layout = match (a, b, c) {
            (Some(x), Some(y), Some(z)) => Some([x, y, z]),
            _ => None,
        };
        let meal = meal_stack(recipe, &self.items, nutrients, quality, layout);
        self.serving = Some(food.relocate(meal, Storage::Air(self.at)));
        self.items.clear();
        self.part_states.clear();
        self.vessel = None;
        quality
    }
}

pub(super) fn can_use(
    connection: &Connection,
    owner: BlockPosition,
    at: BlockPosition,
    site: Worksite,
) -> bool {
    if connection.owner() != Some(owner) {
        return false;
    }
    let Some(f) = site.fixture() else {
        return at == owner && !connection.devices.iter().any(|d| d.at == owner);
    };
    connection.devices.iter().any(|dev| {
        dev.at == at
            && dev.fixture == f
            && (site != Worksite::Steam || dev.steamer)
            && site.mount().is_none_or(|m| dev.grill == Some(m))
    })
}

impl Room {
    pub fn job(&self, at: BlockPosition) -> Option<&StationJob> {
        self.jobs.iter().find(|j| j.at == at)
    }
    pub fn occupied(&self, at: BlockPosition) -> bool {
        self.job(at).is_some()
            || self.is_cutting(at)
            || self.stations().any(|(_, site, _)| site == at)
    }
    pub fn in_use(&self) -> bool {
        !self.jobs.is_empty() || !self.boards.is_empty()
    }
    pub(super) fn work(
        &mut self,
        trays: &mut tray::Inputs,
        at: BlockPosition,
        action: WorkAction,
        pantry: &mut intake::Pantry<'_>,
        inv: &mut Inventory,
        progress: &mut Progress,
    ) -> Result<&'static str, &'static str> {
        if self.active.is_some() || self.lesson.is_some() || self.queue.is_some() {
            return Err("请先结束挑战、代工或练习");
        }
        let owner = self.anchor;
        let idx = self.jobs.iter().position(|job| job.at == at);
        if let WorkAction::Load(process) | WorkAction::LoadManual(process) = action {
            if self.occupied(at) {
                return Err("这件厨具正在使用");
            }
            let rule = process.rule();
            if !progress.mastered(process.skill()) {
                return Err("请先完成菜谱所需技法练习");
            }
            if !can_use(pantry.connection, owner, at, rule.site) {
                return Err("当前工位或附件不匹配");
            }
            if let Output::Dish(recipe) = rule.result {
                progress.check_recipe(recipe)?;
            }
            let load=rule.load_for(|state|trays.at(at).iter().any(|slot|matches!(slot,tray::Ingredient::Part(p) if p.accepted_by(owner,crate::kitchen::Input::Ready(state),&inv.food))));
            let vessel = process.initial_vessel(&load);
            let mut debit = pantry.draw(
                owner,
                &mut self.spice_choices,
                Some((trays, at)),
                &inv.food,
                &load,
                intake::Transfer {
                    reserve: vessel,
                    reuse_plate: process == Process::PreparedRice,
                    ..Default::default()
                },
                false,
            )?;
            let mut job = StationJob {
                at,
                process,
                next: 0,
                remaining_ticks: 0,
                heat_left: 0,
                setting: None,
                items: Vec::new(),
                part_states: Vec::new(),
                vessel: None,
                serving: None,
                positions: [None; 3],
                mistake: false,
                protected: false,
                paused: false,
                assist: if matches!(action, WorkAction::LoadManual(_)) {
                    None
                } else {
                    process.assistance(progress)
                },
                group: Default::default(),
                overdue: 0,
            };
            job.prepare_step();
            self.returns.append(&mut debit.returns);
            job.add(debit, &mut inv.food);
            job.on_preheated_stove(pantry.fires, &mut inv.food);
            self.jobs.push(job);
            self.return_to_kitchen(&mut inv.food, pantry.bins, pantry.staging);
            return Ok("食材已放入工位");
        }
        let index = idx.ok_or("当前工位没有正在加工的食材")?;
        let job = &mut self.jobs[index];
        let rule = job.process.rule();
        if !can_use(pantry.connection, owner, at, rule.site) {
            return Err("请接回原工位和附件");
        }
        match action {
            WorkAction::Load(_) | WorkAction::LoadManual(_) => unreachable!(),
            WorkAction::Continue(process) => {
                if !job.continuations().any(|candidate| candidate == process) {
                    return Err("当前锅里的食材不能接续这道工序");
                }
                if job.items.iter().any(|&s| !inv.food.fresh_enough(s)) {
                    return Err("食材已变质，请清理当前工位");
                }
                let next = process.rule();
                if let Output::Dish(recipe) = next.result {
                    progress.check_recipe(recipe)?;
                }
                let Output::Intermediate(state) = rule.result else {
                    unreachable!()
                };
                job.part_states.clear();
                job.part_states.push(state);
                job.process = process;
                job.next = 0;
                job.heat_left = 0;
                job.assist = process.assistance(progress);
                job.group = Default::default();
                job.prepare_step();
                Ok("沿用原锅食材")
            }
            WorkAction::Collect => {
                if !job.ready() {
                    return Err("当前工序还没完成");
                }
                let message = if let Some(serving) = job.serving {
                    if inv.deposit(serving) != 0 {
                        return Err("背包已满");
                    }
                    "已取出料理"
                } else {
                    let Output::Intermediate(state) = rule.result else {
                        return Err("没有待领取的成品");
                    };
                    if job.items.iter().any(|&v| !inv.food.fresh_enough(v)) {
                        return Err("这份备料已变质，请清理");
                    }
                    let mut part = Preparation {
                        owner,
                        state,
                        inputs: job.items.clone(),
                        vessel: job.vessel,
                    };
                    parts::put(&mut part, pantry.bins, pantry.staging, &mut inv.food)?;
                    "备料已留在本厨房"
                };
                self.jobs.remove(index);
                Ok(message)
            }
            WorkAction::Discard => {
                if job.serving.is_some() {
                    return Err("请直接领取成品");
                }
                let job = self.jobs.remove(index);
                self.returns.extend(job.vessel.map(|v| Stack::new(v, 1)));
                self.return_to_kitchen(&mut inv.food, pantry.bins, pantry.staging);
                Ok("已清理当前工位")
            }
            WorkAction::Perform(beat, gesture) => {
                let spec = job.current().ok_or("本批已经完成")?;
                let level = |b| matches!(b, Beat::HeatLow | Beat::HeatMedium | Beat::HeatHigh);
                if spec.beat != beat {
                    return Err("先执行当前工序");
                }
                if job.assisted() {
                    return Err("本步由熟练操作完成");
                }
                if job.remaining_ms() != 0 {
                    return Err("这一段还在加工");
                }
                if job.items.iter().any(|&v| !inv.food.fresh_enough(v)) {
                    return Err("食材已变质，请清理当前工位");
                }
                // In everyday cooking pressure is a fixed action and plate zones
                // carry a position, not a hidden precision grade.
                let accuracy = match (beat, gesture) {
                    (Beat::Press, Gesture::Key | Gesture::Press { .. }) => run::Accuracy::Gold,
                    (Beat::Arrange, Gesture::Drop { zone: 0..=2, .. }) => run::Accuracy::Gold,
                    _ => gesture.accuracy(beat),
                };
                if accuracy == run::Accuracy::Out {
                    job.mistake = true;
                    return Err("动作未完成，可以重做");
                }
                // Validate a new heated segment, never charge again to plate,
                // remove or cool food. Waiting for a player burns real time too.
                let heat = job.heat_needed_ticks();
                let add_fire = heat > pantry.fires.left(at);
                let vessel = match rule.result {
                    Output::Dish(recipe)
                        if beat == Beat::Serve && job.vessel != recipe.definition().vessel =>
                    {
                        recipe.definition().vessel
                    }
                    _ => None,
                };
                if !spec.inputs.is_empty() || add_fire || vessel.is_some() {
                    let mut debit = pantry.draw(
                        owner,
                        &mut self.spice_choices,
                        Some((trays, at)),
                        &inv.food,
                        spec.inputs,
                        intake::Transfer {
                            ignite: if add_fire { vec![at] } else { vec![] },
                            reserve: vessel,
                            distinct_fruit: job.process == Process::Fruit,
                            first_fruit: job.items.first().map(|s| s.item),
                            ..Default::default()
                        },
                        false,
                    )?;
                    self.returns.append(&mut debit.returns);
                    // Only exchange mould and serving plate once all inputs
                    // have been obtained. A failed serve leaves the mould in use.
                    if vessel.is_some()
                        && let Some(previous) = job.vessel.take()
                    {
                        self.returns.push(Stack::new(previous, 1));
                    }
                    job.add(debit, &mut inv.food);
                }
                job.mistake |= accuracy == run::Accuracy::In;
                if matches!(job.process, Process::Sushi | Process::DecorateCake)
                    && let Gesture::Drop { zone, .. } = gesture
                    && let Some(cell) = job.positions.iter_mut().find(|v| v.is_none())
                {
                    *cell = Some(zone);
                }
                if level(beat)
                    || matches!(
                        beat,
                        Beat::Steam | Beat::Bake | Beat::BakeLow | Beat::BakeHigh
                    )
                {
                    job.setting = Some(beat);
                }
                // Taking a tray starts its cold rest. Finishing a hot base
                // instead keeps the stove lit for same-pot continuations.
                if beat == Beat::Take && rule.site == Worksite::Oven {
                    job.setting = None;
                }
                if job.next == 0 {
                    job.heat_left = job.process.total_heat_ms().div_ceil(50);
                }
                let timed = job.timed();
                let gold = gesture.accuracy(beat) == run::Accuracy::Gold
                    && job
                        .timing_offset_ms()
                        .is_none_or(|v| v.unsigned_abs() <= run::PERFECT_MS);
                job.next += 1;
                if let Some(skill) =
                    job.group
                        .finish(beat, timed, job.current().map(|s| s.beat), gold)
                {
                    progress.record_perfect_group(skill);
                }
                job.prepare_step();
                if beat == Beat::Press {
                    let held = match gesture {
                        Gesture::Press { held_ms } => held_ms / 50,
                        _ => 0,
                    };
                    job.remaining_ticks += PRESS_TICKS.saturating_sub(held);
                }
                job.relocate(&mut inv.food, job.remaining_ticks != 0 || job.heat_left > 0);
                let mut response = "完成一步";
                if job.ready() {
                    if let Output::Dish(recipe) = rule.result {
                        let quality = job.emit(recipe, &mut inv.food);
                        progress.record_served(recipe, Mode::Daily, quality, 0);
                        response = "料理出餐";
                    } else {
                        response = "备料完成";
                    }
                }
                self.return_to_kitchen(&mut inv.food, pantry.bins, pantry.staging);
                Ok(response)
            }
        }
    }
    pub(super) fn advance_jobs(
        &mut self,
        world: &World<DenseSection>,
        food: &mut FoodBook,
        tick: u64,
        mounts: &[(BlockPosition, GrillMount)],
    ) {
        for job in &mut self.jobs {
            let site = job.process.rule().site;
            let present = match site.fixture() {
                None => world.block(job.at).is_some_and(super::super::is_kitchen),
                Some(kind) => {
                    Fixture::at(world, job.at) == Some(kind)
                        && (site != Worksite::Steam
                            || job
                                .at
                                .checked_offset([0, 1, 0])
                                .is_some_and(|p| Fixture::at(world, p) == Some(Fixture::Steamer)))
                        && site.mount().is_none_or(|m| mounts.contains(&(job.at, m)))
                }
            };
            job.tick(food, present);
            if tick.is_multiple_of(20) && job.serving.is_some() {
                self.returns
                    .extend(food.rot_slot(&mut job.serving).into_iter().flatten());
            }
        }
        self.jobs
            .retain(|job| !job.items.is_empty() || job.serving.is_some());
    }
}
