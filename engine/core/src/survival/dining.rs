use super::*;
use crate::kitchen::{
    Award, Course, DiningAction, ExhibitSlots, Fixture, MenuEntry, Recipe, TableSummary, specialty,
};

fn connected(world: &World<DenseSection>, start: BlockPosition) -> BTreeSet<BlockPosition> {
    let mut cells = BTreeSet::new();
    let mut todo = vec![start];
    while let Some(at) = todo.pop() {
        if cells.contains(&at) || Fixture::at(world, at) != Some(Fixture::DiningTable) {
            continue;
        }
        cells.insert(at);
        todo.extend(
            [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
                .into_iter()
                .filter_map(|o| at.checked_offset(o)),
        );
    }
    cells
}
impl Survival {
    pub fn meal_seconds(&self, effect: Benefit) -> u32 {
        self.chef.effects.seconds(effect)
    }
    pub fn table_models(&self, at: BlockPosition) -> ExhibitSlots {
        self.chef.exhibition.at(at)
    }
    pub fn table_settings(&self) -> impl Iterator<Item = (BlockPosition, ExhibitSlots)> + '_ {
        self.chef.exhibition.settings.iter().copied()
    }
    pub fn table_food_at(&self, at: BlockPosition) -> Option<Stack> {
        self.chef.display(at)
    }
    pub fn banquet_menu(&self) -> &[MenuEntry] {
        &self.chef.exhibition.plan
    }
    pub fn table_summary(&self, world: &World<DenseSection>, start: BlockPosition) -> TableSummary {
        self.summary_for(&connected(world, start))
    }
    fn summary_for(&self, cells: &BTreeSet<BlockPosition>) -> TableSummary {
        let mut summary = TableSummary {
            cells: cells.len(),
            ..Default::default()
        };
        for (at, s) in self.chef.displays() {
            if !cells.contains(&at) || !self.inventory.food.fresh_enough(s) {
                continue;
            }
            let course = Course::of(s.item);
            if !summary.courses.contains(&course) {
                summary.courses.push(course);
            }
            let portions = if specialty(s.item) && !s.half_serving() {
                2
            } else {
                1
            };
            summary.dishes.push(MenuEntry {
                at,
                item: s.item,
                portions,
            });
        }
        for (at, slots) in self.table_settings() {
            if cells.contains(&at) {
                for recipe in slots.into_iter().flatten() {
                    if !summary.models.contains(&recipe) {
                        summary.models.push(recipe);
                    }
                }
            }
        }
        for &entry in self.banquet_menu() {
            let got = summary
                .dishes
                .iter()
                .find(|s| s.at == entry.at && s.item == entry.item)
                .map_or(0, |s| s.portions);
            if got < entry.portions {
                summary.missing.push(MenuEntry {
                    portions: entry.portions - got,
                    ..entry
                });
            }
        }
        summary
    }
    pub fn best_dining_tables(&self, world: &World<DenseSection>) -> (Vec<Course>, Vec<Recipe>) {
        let mut seen = BTreeSet::new();
        let (mut meals, mut models) = (vec![], vec![]);
        for at in self
            .chef
            .displays()
            .map(|v| v.0)
            .chain(self.table_settings().map(|v| v.0))
        {
            if seen.contains(&at) {
                continue;
            }
            let cells = connected(world, at);
            let summary = self.summary_for(&cells);
            seen.extend(cells);
            if summary.courses.len() > meals.len() {
                meals = summary.courses;
            }
            if summary.models.len() > models.len() {
                models = summary.models;
            }
        }
        (meals, models)
    }
    pub(super) fn inspect_table(&mut self, world: &World<DenseSection>, at: BlockPosition) {
        let summary = self.table_summary(world, at);
        if summary.feast() {
            self.chef.progress.grant(Award::Feast);
        }
        if summary.complete() {
            self.chef.progress.grant(Award::Banquet);
        }
    }

    pub(super) fn dine(
        &mut self,
        world: &World<DenseSection>,
        at: BlockPosition,
        player: Player,
        command: DiningAction,
    ) -> Result<&'static str, &'static str> {
        if Fixture::at(world, at) != Some(Fixture::DiningTable)
            || player
                .eye()
                .iter()
                .zip(at.0)
                .map(|(a, b)| (*a - b as f32 - 0.5).powi(2))
                .sum::<f32>()
                > 36.0
        {
            return Err("请靠近餐桌");
        }
        let mut slots = self.table_models(at);
        let dish = self.chef.display(at);
        match command {
            DiningAction::Take => {
                let stack = dish.ok_or("桌上没有真菜")?;
                if !self.inventory.deposit_whole(stack) {
                    return Err("背包没有空位");
                }
                self.chef.take_display(at);
                Ok("已从餐桌取回料理")
            }
            DiningAction::Eat => {
                let stack = dish.ok_or("没有可分的菜")?;
                if !self.inventory.food.fresh_enough(stack) {
                    return Err("这份食物已经腐败");
                }
                let first = specialty(stack.item) && !stack.half_serving();
                let mut meal = stack.meal().ok_or("不能食用")?;
                if first {
                    meal = meal.portion(true);
                }
                if !self.can_eat(meal) {
                    return Err("暂时吃不下");
                }
                let feast = self.table_summary(world, at).feast();
                if !first
                    && let Some(v) = meal_container(stack.item, self.crafting.is_stone_age())
                    && !self.inventory.deposit_whole(Stack::new(v, 1))
                {
                    return Err("请为返还的餐具留一格");
                }
                self.chef.take_display(at);
                if first {
                    self.chef.set_display(at, stack.remainder());
                }
                let reserve = self.nutrition.consume(meal);
                feed(&mut self.food, &mut self.saturation, meal.food, reserve);
                self.chef.progress.record_eaten(stack.item);
                self.chef.effects.consume(stack, first, feast);
                Ok(if first {
                    "已享用一份，桌上还剩一份"
                } else {
                    "已吃完这道菜"
                })
            }
            DiningAction::Exhibit { slot, recipe } => {
                if dish.is_some() {
                    return Err("请先取回真菜");
                }
                if recipe.definition().perfect_ms.is_none()
                    || !self.chef.progress.dish(recipe).first_perfect
                {
                    return Err("亲手做到完美后可陈列");
                }
                *slots.get_mut(slot as usize).ok_or("展位不存在")? = Some(recipe);
                self.chef.exhibition.set(at, slots);
                self.inspect_table(world, at);
                Ok("展品已摆放")
            }
            DiningAction::Clear(slot) => {
                slots.get_mut(slot as usize).ok_or("展位不存在")?.take();
                self.chef.exhibition.set(at, slots);
                Ok("已收起展品")
            }
            DiningAction::SaveMenu => {
                let plan = self.table_summary(world, at).dishes;
                if plan.is_empty() {
                    return Err("请先摆上真菜");
                }
                self.chef.exhibition.plan = plan;
                Ok("已记下这桌菜的位置和份数")
            }
        }
    }
}
