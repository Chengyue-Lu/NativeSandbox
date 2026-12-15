use std::time::Instant;

use engine_core::{
    BlockPosition, Game,
    content::{BAG_SIZE, Item},
    kitchen::{self, Action, Area, Beat, Gesture, Mode, Recipe, Technique},
};
use winit::dpi::PhysicalPosition;

use super::{Canvas, HudVertex, TEXT, guide_theme as theme, inside};
use crate::bindings::{Bindings, Control};

type Rect = [f32; 4];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Panel {
    pub anchor: BlockPosition,
    pub part: Option<BlockPosition>,
    pub recipe: Recipe,
    pub lane: usize,
    pub prepared: bool,
    pub portions: u8,
    pub schedule: [u16; 4],
    pub planning_challenge: bool,
    pub book: bool,
    pub area: Area,
    pub press: Option<(Instant, PhysicalPosition<f64>)>,
}

impl Panel {
    pub fn new(anchor: BlockPosition, part: Option<BlockPosition>) -> Self {
        Self {
            anchor,
            part,
            recipe: Recipe::MeatWrap,
            lane: 0,
            prepared: false,
            portions: 1,
            schedule: [0; 4],
            planning_challenge: false,
            book: false,
            area: Area::Staging,
            press: None,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Click {
    Recipe(Recipe),
    Lane(usize),
    Area(Area),
    Prepared,
    Bench,
    Send,
    Search,
    Portions(i8),
    Plan(usize, i8),
    ChallengePlan,
    Close,
    Action(Action),
}

struct Layout {
    x: f32,
    y: f32,
    s: f32,
}

impl Layout {
    fn new((w, h): (u32, u32)) -> Self {
        let s = (w as f32 / 1120.0).min(h as f32 / 690.0);
        Self {
            x: (w as f32 - 1040.0 * s) / 2.0,
            y: (h as f32 - 650.0 * s) / 2.0,
            s,
        }
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        [
            self.x + x * self.s,
            self.y + y * self.s,
            w * self.s,
            h * self.s,
        ]
    }

    fn recipe(&self, row: usize) -> Rect {
        self.rect(18.0, 66.0 + row as f32 * 32.0, 184.0, 28.0)
    }

    fn tile(&self, left: f32, top: f32, cell: usize, columns: usize) -> Rect {
        self.rect(
            left + (cell % columns) as f32 * 27.0,
            top + (cell / columns) as f32 * 27.0,
            24.0,
            24.0,
        )
    }

    fn button(&self, canvas: &mut Canvas, rect: Rect, text: &str, selected: bool) {
        let [x, y, _, h] = rect;
        canvas.soft_rect(
            rect,
            2.0 * self.s,
            if selected {
                theme::SELECTED
            } else {
                theme::SURFACE
            },
        );
        canvas.text(x + 8.0 * self.s, y + h * 0.5 - 5.0 * self.s, text, TEXT);
    }

    fn list(&self, canvas: &mut Canvas, x: f32, y: f32, value: &str) {
        let [x, y, ..] = self.rect(x, y, 0.0, 0.0);
        canvas.text(x, y, value, TEXT);
    }
}

fn name(item: Item) -> &'static str {
    crate::catalog_data::chinese_name(item).unwrap_or_else(|| item.label())
}

fn matching(filter: &str) -> impl Iterator<Item = Recipe> + '_ {
    Recipe::ALL.iter().copied().filter(move |recipe| {
        if filter.is_empty() {
            return true;
        }
        let normalized = crate::catalog_data::normalize(filter);
        let recipe = recipe.definition();
        let includes = |text: &str| crate::catalog_data::normalize(text).contains(&normalized);
        includes(name(recipe.product))
            || recipe
                .needs
                .iter()
                .flat_map(|need| need.options)
                .any(|&item| includes(name(item)))
            || recipe
                .lanes
                .iter()
                .any(|lane| includes(name(lane.site.item())))
            || recipe
                .techniques
                .iter()
                .any(|skill| includes(skill.label()))
    })
}

fn label_mode(mode: Mode) -> &'static str {
    match mode {
        Mode::Daily => "日常制作",
        Mode::Trial => "试制",
        Mode::Challenge => "完美挑战",
        Mode::Replica => "复刻",
    }
}

const COOKING_MODES: [Mode; 4] = [Mode::Daily, Mode::Trial, Mode::Replica, Mode::Challenge];

fn show_mode(mode: Mode, recipe: Recipe, game: &Game, use_prepared: bool) -> bool {
    match mode {
        Mode::Daily => true,
        Mode::Trial | Mode::Challenge => !use_prepared && recipe.definition().perfect_ms.is_some(),
        Mode::Replica => game.survival().is_some_and(|player| {
            player.chef_progress().dish(recipe).cooked > 0
                && recipe.replication_ms(use_prepared).is_some()
        }),
    }
}

fn stock_areas(staging: usize) -> [(Area, &'static str, usize, f32); 3] {
    [
        (Area::Seasoning, "调味", 8, 42.0),
        (Area::Staging, "暂存", staging, 133.0),
        (
            Area::Vessels,
            "餐具",
            5,
            173.0 + staging.div_ceil(5) as f32 * 27.0,
        ),
    ]
}

fn staging_slots(game: &Game, anchor: BlockPosition) -> Vec<Option<engine_core::content::Stack>> {
    game.survival().map_or_else(Vec::new, |player| {
        player.chef_staging_slots(game.world(), anchor)
    })
}

fn current(panel: Panel, game: &Game) -> Option<(usize, BlockPosition, kitchen::Prompt)> {
    let room = game.survival()?.chef_room(panel.anchor)?;
    let index = panel
        .part
        .and_then(|part| {
            room.stations()
                .find(|&(i, at, _)| at == part && room.prompt(i).is_some())
                .map(|(i, _, _)| i)
        })
        .unwrap_or(panel.lane);
    let (_, at, _) = room.stations().find(|(i, _, _)| *i == index)?;
    Some((index, at, room.prompt(index)?))
}

pub(crate) fn draw(
    size: (u32, u32),
    panel: Panel,
    game: &Game,
    controls: Bindings,
    filter: &str,
    search_active: bool,
    notice: Option<&str>,
) -> Vec<HudVertex> {
    let layout = Layout::new(size);
    let mut canvas = Canvas {
        size: [size.0 as f32, size.1 as f32],
        scale: layout.s * 1.1,
        vertices: Vec::new(),
    };
    canvas.guide_panel(layout.rect(0.0, 0.0, 1040.0, 650.0), theme::PANEL, 0.08);
    let room = game
        .survival()
        .and_then(|player| player.chef_room(panel.anchor));
    let recipe = room.and_then(kitchen::Room::recipe).unwrap_or(panel.recipe);
    let definition = if panel.prepared {
        recipe.routine_variant().unwrap_or(recipe.definition())
    } else {
        recipe.definition()
    };
    layout.list(
        &mut canvas,
        18.0,
        22.0,
        if panel.book {
            "食谱"
        } else {
            "厨台与食谱"
        },
    );
    layout.button(
        &mut canvas,
        layout.rect(995.0, 17.0, 28.0, 22.0),
        "×",
        false,
    );
    layout.button(
        &mut canvas,
        layout.rect(900.0, 17.0, 85.0, 22.0),
        "共用备料",
        false,
    );
    for (i, choice) in matching(filter).enumerate() {
        layout.button(
            &mut canvas,
            layout.recipe(i),
            name(choice.definition().product),
            choice == recipe,
        );
    }
    layout.button(
        &mut canvas,
        layout.rect(18.0, 574.0, 184.0, 25.0),
        if filter.is_empty() {
            "搜索菜名、材料或厨具"
        } else {
            filter
        },
        search_active,
    );
    layout.list(&mut canvas, 220.0, 36.0, name(definition.product));
    let view = kitchen::Connection::scan(game.world(), panel.anchor);
    if view.conflicted() {
        layout.list(&mut canvas, 220.0, 60.0, "两座厨台之间的连接存在冲突");
    } else {
        layout.list(
            &mut canvas,
            220.0,
            60.0,
            &format!("已连接 {} 件可操作厨具", view.devices.len()),
        );
    }
    if let Some(room) = room {
        for (lane, _, site) in room.stations() {
            let duplicates = room.stations().filter(|&(_, _, kind)| kind == site).count();
            let label = if duplicates > 1 {
                let ordinal = room
                    .stations()
                    .take_while(|&(i, _, _)| i < lane)
                    .filter(|&(_, _, kind)| kind == site)
                    .count();
                format!(
                    "{} {}",
                    name(site.item()),
                    ["甲", "乙", "丙", "丁"][ordinal.min(3)]
                )
            } else {
                name(site.item()).to_owned()
            };
            layout.button(
                &mut canvas,
                layout.rect(220.0 + lane as f32 * 94.0, 89.0, 88.0, 23.0),
                &label,
                lane == panel.lane,
            );
        }
    }
    for (i, need) in definition.needs.iter().enumerate() {
        let options = need
            .options
            .iter()
            .map(|&item| name(item))
            .collect::<Vec<_>>()
            .join("／");
        let unit = if need.measure == kitchen::Measure::Seasoning {
            "小份"
        } else {
            "份"
        };
        layout.list(
            &mut canvas,
            220.0,
            128.0 + i as f32 * 21.0,
            &format!(
                "{options}  {} {unit}{}",
                need.count * u16::from(panel.portions),
                if need.optional { "（可省）" } else { "" }
            ),
        );
    }
    if let Some(vessel) = definition.vessel {
        layout.list(
            &mut canvas,
            220.0,
            302.0,
            &format!("盛器  {}", name(vessel)),
        );
    }
    layout.button(
        &mut canvas,
        layout.rect(576.0, 324.0, 25.0, 23.0),
        "−",
        false,
    );
    layout.list(&mut canvas, 608.0, 330.0, &format!("{} 份", panel.portions));
    layout.button(
        &mut canvas,
        layout.rect(644.0, 324.0, 25.0, 23.0),
        "+",
        false,
    );
    if panel.book {
        layout.button(
            &mut canvas,
            layout.rect(220.0, 533.0, 119.0, 26.0),
            "送到厨台",
            false,
        );
        return canvas.vertices;
    }
    layout.button(
        &mut canvas,
        layout.rect(490.0, 298.0, 128.0, 25.0),
        "一键转移食材",
        false,
    );
    if recipe == Recipe::HainanChickenRice {
        layout.button(
            &mut canvas,
            layout.rect(220.0, 324.0, 114.0, 23.0),
            "使用白切鸡",
            panel.prepared,
        );
    }
    if let Some(room) = room
        && let Some((technique, prompt)) = room.lesson()
    {
        layout.list(&mut canvas, 220.0, 362.0, technique.label());
        draw_action(&layout, &mut canvas, prompt, game.tick(), controls);
    } else if let Some((_, _, prompt)) = current(panel, game) {
        draw_action(&layout, &mut canvas, prompt, game.tick(), controls);
        if let Some(halves) = room.and_then(kitchen::Room::sauce_halves) {
            layout.list(
                &mut canvas,
                530.0,
                510.0,
                &format!("刷酱余量 {:.1} 份", halves as f32 / 2.0),
            );
        }
    } else if let Some((remaining, working)) = room.and_then(kitchen::Room::replication) {
        layout.list(
            &mut canvas,
            220.0,
            389.0,
            &format!(
                "{} · 剩余 {:.1} 秒",
                if working { "复刻中" } else { "复刻暂停" },
                remaining as f64 / 1000.0
            ),
        );
    } else if panel.planning_challenge && room.is_none_or(|room| room.recipe().is_none()) {
        layout.list(&mut canvas, 220.0, 365.0, "挑战安排");
        for (i, lane) in definition.lanes.iter().enumerate() {
            let y = 389.0 + i as f32 * 27.0;
            let estimate = lane
                .steps
                .iter()
                .fold((0, 0), |(mut sum, mut current), step| {
                    if let Some(ms) = step.at_ms {
                        current = ms;
                    }
                    if step.new_phase {
                        sum += current;
                        current = 0;
                    }
                    (sum, current)
                });
            let estimated = (estimate.0 + estimate.1) as f32 / 1000.0;
            layout.list(
                &mut canvas,
                220.0,
                y + 4.0,
                &format!(
                    "{}　{} 秒开始　约 {:.1} 秒",
                    name(lane.site.item()),
                    panel.schedule[i],
                    estimated
                ),
            );
            layout.button(&mut canvas, layout.rect(498.0, y, 23.0, 21.0), "−", false);
            layout.button(&mut canvas, layout.rect(527.0, y, 23.0, 21.0), "+", false);
        }
    }
    if room.is_none_or(|room| room.recipe().is_none() && room.lesson().is_none()) {
        if show_mode(Mode::Replica, recipe, game, panel.prepared)
            && room.is_none_or(|room| room.served().is_none())
        {
            let seconds = recipe.replication_ms(panel.prepared).unwrap_or_default() / 1000;
            layout.list(&mut canvas, 220.0, 518.0, &format!("复刻每份 {seconds} 秒"));
        }
        for (i, mode) in COOKING_MODES.into_iter().enumerate() {
            if show_mode(mode, recipe, game, panel.prepared) {
                layout.button(
                    &mut canvas,
                    layout.rect(220.0 + i as f32 * 98.0, 536.0, 91.0, 28.0),
                    if mode == Mode::Challenge && panel.planning_challenge {
                        "开始挑战"
                    } else {
                        label_mode(mode)
                    },
                    mode == Mode::Challenge && panel.planning_challenge,
                );
            }
        }
    }
    for (i, technique) in Technique::ALL.into_iter().enumerate() {
        let progress = game
            .survival()
            .map_or(0, |player| player.chef_progress().proficiency(technique));
        layout.button(
            &mut canvas,
            layout.rect(220.0 + i as f32 * 102.0, 574.0, 96.0, 25.0),
            &format!(
                "{} {progress}/{}",
                technique.label(),
                kitchen::Progress::PROFICIENCY_TARGET
            ),
            false,
        );
    }
    if let Some(result) = room.and_then(kitchen::Room::served) {
        layout.button(
            &mut canvas,
            layout.rect(220.0, 608.0, 289.0, 26.0),
            &format!(
                "取出{}  {}",
                name(result.item),
                result.kitchen_quality().map_or("", |q| q.label())
            ),
            true,
        );
    }
    if let Some(room) = room {
        if room.waiting_servings() > 0 && room.served().is_none() && room.recipe().is_none() {
            layout.button(
                &mut canvas,
                layout.rect(220.0, 608.0, 289.0, 26.0),
                &format!("继续下一份（余 {} 份）", room.waiting_servings()),
                false,
            );
        }
        if room.recipe().is_some() || room.lesson().is_some() || room.waiting_servings() > 0 {
            layout.button(
                &mut canvas,
                layout.rect(639.0, 574.0, 95.0, 25.0),
                if room.waiting_servings() > 0 {
                    "停止后续"
                } else {
                    "结束本单"
                },
                false,
            );
        }
    }
    let draw_items =
        |canvas: &mut Canvas, left, top, slots: &[Option<engine_core::content::Stack>], columns| {
            for (i, stack) in slots.iter().enumerate() {
                let rect = layout.tile(left, top, i, columns);
                canvas.soft_rect(rect, 1.0 * layout.s, theme::SURFACE);
                if let Some(item) = stack {
                    canvas.stack(rect, *item);
                }
            }
        };
    let staging = staging_slots(game, panel.anchor);
    let areas = stock_areas(staging.len());
    let empty = [None; 8];
    for (area, label, count, y) in areas {
        layout.button(
            &mut canvas,
            layout.rect(760.0, y, 65.0, 22.0),
            label,
            panel.area == area,
        );
        let slots = if area == Area::Staging {
            &staging
        } else {
            room.map_or(&empty[..count], |room| room.slots(area))
        };
        draw_items(&mut canvas, 760.0, y + 25.0, slots, 5);
    }
    let bag_top = areas[2].3 + 75.0;
    layout.list(&mut canvas, 760.0, bag_top - 25.0, "背包　点击放入所选栏");
    if let Some(player) = game.survival() {
        draw_items(&mut canvas, 760.0, bag_top, player.inventory().slots(), 9);
    }
    if let Some(notice) = notice {
        layout.list(&mut canvas, 760.0, bag_top + 115.0, notice);
    }
    canvas.vertices
}

fn draw_action(
    layout: &Layout,
    canvas: &mut Canvas,
    prompt: kitchen::Prompt,
    tick: u64,
    controls: Bindings,
) {
    let key = match prompt.beat {
        Beat::Turn => Some(Control::ChefTurn),
        Beat::Brush => Some(Control::ChefBrush),
        _ => None,
    };
    let hint = key.map_or_else(
        || prompt.beat.label().to_string(),
        |key| format!("{}  {}", controls.caption(key), prompt.beat.label()),
    );
    let action = layout.rect(220.0, 389.0, 445.0, 105.0);
    layout.button(canvas, action, &hint, !prompt.needs_other_lane);
    let [x, y, w, h] = action;
    match prompt.beat {
        Beat::Cut => canvas.rect(
            x + 0.12 * w,
            y + 0.5 * h,
            0.76 * w,
            layout.s * 2.0,
            theme::HOVER,
        ),
        Beat::Arrange => {
            for zone in [0.2, 0.5, 0.8] {
                canvas.soft_rect(
                    [x + (zone - 0.06) * w, y + 0.40 * h, 0.12 * w, 0.26 * h],
                    layout.s * 3.0,
                    theme::SELECTED,
                );
            }
        }
        _ => {}
    }
    if let Some(due) = prompt.due_ms {
        let now = tick * 50;
        let until = due.saturating_sub(now);
        layout.list(
            canvas,
            220.0,
            509.0,
            &format!("剩余 {:.1} 秒", until as f32 / 1000.0),
        );
        let [x, y, w, h] = layout.rect(342.0, 512.0, 323.0, 4.0);
        canvas.rect(x, y, w, h, theme::LINE);
        canvas.rect(
            x,
            y,
            w * (1.0 - (until as f32 / 8_000.0).min(1.0)),
            h,
            theme::HOVER,
        );
    }
}

pub(crate) fn keyboard(panel: Panel, game: &Game, beat: Beat) -> Option<Action> {
    if game
        .survival()?
        .chef_room(panel.anchor)?
        .lesson()
        .is_some_and(|(_, prompt)| prompt.beat == beat)
    {
        return Some(Action::Practice {
            beat,
            gesture: Gesture::Key,
            sub_tick_ms: 0,
        });
    }
    let (lane, at, prompt) = current(panel, game)?;
    (prompt.beat == beat).then_some(Action::Operate {
        lane,
        at,
        beat,
        gesture: Gesture::Key,
        sub_tick_ms: 0,
    })
}

pub(crate) fn click(
    size: (u32, u32),
    panel: Panel,
    game: &Game,
    point: PhysicalPosition<f64>,
    now: Instant,
    filter: &str,
) -> Option<Click> {
    let l = Layout::new(size);
    if inside(l.rect(995.0, 17.0, 28.0, 22.0), point) {
        return Some(Click::Close);
    }
    if inside(l.rect(900.0, 17.0, 85.0, 22.0), point) {
        return Some(Click::Bench);
    }
    let room = game.survival().and_then(|s| s.chef_room(panel.anchor));
    if inside(l.rect(18.0, 574.0, 184.0, 25.0), point) {
        return Some(Click::Search);
    }
    for (i, recipe) in matching(filter).enumerate() {
        if inside(l.recipe(i), point) {
            return Some(Click::Recipe(recipe));
        }
    }
    if inside(l.rect(576.0, 324.0, 25.0, 23.0), point) {
        return Some(Click::Portions(-1));
    }
    if inside(l.rect(644.0, 324.0, 25.0, 23.0), point) {
        return Some(Click::Portions(1));
    }
    if panel.book {
        return inside(l.rect(220.0, 533.0, 119.0, 26.0), point).then_some(Click::Send);
    }
    if inside(l.rect(490.0, 298.0, 128.0, 25.0), point) {
        return Some(Click::Action(Action::StageMissing {
            recipe: panel.recipe,
            use_prepared: panel.prepared,
            portions: panel.portions,
        }));
    }
    if panel.recipe == Recipe::HainanChickenRice && inside(l.rect(220.0, 324.0, 114.0, 23.0), point)
    {
        return Some(Click::Prepared);
    }
    let staging = staging_slots(game, panel.anchor);
    let areas = stock_areas(staging.len());
    for (area, _, count, y) in areas {
        if inside(l.rect(760.0, y, 65.0, 22.0), point) {
            return Some(Click::Area(area));
        }
        for slot in 0..count {
            if inside(l.tile(760.0, y + 25.0, slot, 5), point) {
                return Some(Click::Action(Action::Take { area, slot }));
            }
        }
    }
    let bag_top = areas[2].3 + 75.0;
    for bag_slot in 0..BAG_SIZE {
        if inside(l.tile(760.0, bag_top, bag_slot, 9), point) {
            return Some(Click::Action(Action::Put {
                bag_slot,
                area: panel.area,
            }));
        }
    }
    for lane in 0..4 {
        if inside(l.rect(220.0 + lane as f32 * 94.0, 89.0, 88.0, 23.0), point) {
            return Some(Click::Lane(lane));
        }
    }
    if room.is_none_or(|room| room.recipe().is_none() && room.lesson().is_none()) {
        for (i, mode) in COOKING_MODES.into_iter().enumerate() {
            if !show_mode(mode, panel.recipe, game, panel.prepared)
                || !inside(l.rect(220.0 + i as f32 * 98.0, 536.0, 91.0, 28.0), point)
            {
                continue;
            }
            if mode == Mode::Challenge && !panel.planning_challenge {
                return Some(Click::ChallengePlan);
            }
            return Some(Click::Action(
                if matches!(mode, Mode::Daily | Mode::Replica) && panel.portions > 1 {
                    Action::BeginBatch {
                        recipe: panel.recipe,
                        mode,
                        use_prepared: panel.prepared,
                        sub_tick_ms: 0,
                        portions: panel.portions,
                    }
                } else {
                    Action::Begin {
                        recipe: panel.recipe,
                        mode,
                        use_prepared: panel.prepared,
                        sub_tick_ms: 0,
                    }
                },
            ));
        }
    }
    for (i, technique) in Technique::ALL.into_iter().enumerate() {
        if inside(l.rect(220.0 + i as f32 * 102.0, 574.0, 96.0, 25.0), point) {
            return Some(Click::Action(Action::BeginPractice(technique)));
        }
    }
    if let Some(room) = room {
        if inside(l.rect(220.0, 608.0, 289.0, 26.0), point) {
            if room.served().is_some() {
                return Some(Click::Action(Action::Collect));
            }
            if room.recipe().is_none() && room.waiting_servings() > 0 {
                return Some(Click::Action(Action::ResumeBatch));
            }
        }
        if (room.recipe().is_some() || room.lesson().is_some() || room.waiting_servings() > 0)
            && inside(l.rect(639.0, 574.0, 95.0, 25.0), point)
        {
            return Some(Click::Action(Action::Cancel));
        }
    }
    if panel.planning_challenge
        && room.is_none_or(|room| room.recipe().is_none() && room.lesson().is_none())
    {
        for index in 0..4 {
            let y = 389.0 + index as f32 * 27.0;
            for (x, delta) in [(498.0, -1), (527.0, 1)] {
                if inside(l.rect(x, y, 23.0, 21.0), point) {
                    return Some(Click::Plan(index, delta));
                }
            }
        }
    }
    let action = l.rect(220.0, 389.0, 445.0, 105.0);
    let (when, start) = panel.press?;
    if !inside(action, start) || !inside(action, point) {
        return None;
    }
    let coords = |p: PhysicalPosition<f64>| {
        let [x, y, w, h] = action;
        [
            ((p.x as f32 - x) / w * 1000.0) as u16,
            ((p.y as f32 - y) / h * 1000.0) as u16,
        ]
    };
    let invoke = |beat| match beat {
        Beat::Cut => Gesture::Stroke {
            from: coords(start),
            to: coords(point),
        },
        Beat::Press => Gesture::Press {
            held_ms: (now - when).as_millis().min(u128::from(u32::MAX)) as u32,
        },
        Beat::Arrange => {
            let pt = coords(point);
            Gesture::Drop {
                point: pt,
                zone: if pt[0] < 350 {
                    0
                } else if pt[0] < 650 {
                    1
                } else {
                    2
                },
            }
        }
        _ => Gesture::Key,
    };
    if let Some((_, prompt)) = room.and_then(kitchen::Room::lesson) {
        return Some(Click::Action(Action::Practice {
            beat: prompt.beat,
            gesture: invoke(prompt.beat),
            sub_tick_ms: 0,
        }));
    }
    let (lane, at, prompt) = current(panel, game)?;
    Some(Click::Action(Action::Operate {
        lane,
        at,
        beat: prompt.beat,
        gesture: invoke(prompt.beat),
        sub_tick_ms: 0,
    }))
}

#[derive(Clone, Copy)]
pub(crate) struct PrepPanel {
    pub at: BlockPosition,
    pub owner: Option<BlockPosition>,
    pub fixture: kitchen::Fixture,
    pub selected: usize,
}

#[derive(Clone, Copy)]
pub(crate) enum PrepClick {
    Close,
    Table,
    Pick(usize),
    Run(kitchen::PrepAction),
}

impl PrepPanel {
    fn recipes(self) -> Vec<kitchen::PrepRecipe> {
        kitchen::PrepRecipe::for_station(self.fixture).collect()
    }

    pub fn draw(self, size: (u32, u32), game: &Game, notice: Option<&str>) -> Vec<HudVertex> {
        let l = Layout::new(size);
        let mut canvas = Canvas {
            size: [size.0 as f32, size.1 as f32],
            scale: l.s * 1.15,
            vertices: Vec::new(),
        };
        canvas.guide_panel(l.rect(200.0, 65.0, 640.0, 540.0), theme::PANEL, 0.08);
        l.list(&mut canvas, 225.0, 94.0, self.fixture.label());
        l.button(&mut canvas, l.rect(792.0, 84.0, 30.0, 27.0), "×", false);
        if self.owner.is_some() {
            l.button(
                &mut canvas,
                l.rect(672.0, 84.0, 107.0, 27.0),
                "厨台与本单",
                false,
            );
        }
        let recipes = self.recipes();
        for (index, recipe) in recipes.iter().enumerate() {
            let x = 225.0 + ((index / 12) * 126) as f32;
            let y = 125.0 + (index % 12) as f32 * 29.0;
            l.button(
                &mut canvas,
                l.rect(x, y, 120.0, 25.0),
                name(recipe.product()),
                index == self.selected,
            );
        }
        let x = 235.0 + 126.0 * recipes.len().div_ceil(12) as f32;
        if let Some(recipe) = recipes.get(self.selected) {
            l.list(&mut canvas, x, 132.0, name(recipe.product()));
            for (index, (item, count)) in recipe.ingredients().enumerate() {
                l.list(
                    &mut canvas,
                    x,
                    161.0 + index as f32 * 23.0,
                    &format!("{} ×{count}", name(item)),
                );
            }
            l.list(
                &mut canvas,
                x,
                313.0,
                &format!("适温工时  {:.0} 秒", recipe.ticks() as f32 / 20.0),
            );
        }
        if let Some(batch) = game
            .survival()
            .and_then(|player| player.chef_preparation(self.at))
        {
            l.list(
                &mut canvas,
                x,
                358.0,
                &format!(
                    "{}　{:.0}%",
                    name(batch.recipe.product()),
                    batch.progress * 100.0
                ),
            );
            let [x, y, w, h] = l.rect(x, 389.0, 241.0, 7.0);
            canvas.rect(x, y, w, h, theme::LINE);
            canvas.rect(x, y, w * batch.progress, h, theme::HOVER);
        }
        if let Some(notice) = notice {
            l.list(&mut canvas, 224.0, 519.0, notice);
        }
        for (index, label) in ["用背包材料开工", "取一份", "取整批", "继续醇化", "收回本批"]
            .into_iter()
            .enumerate()
        {
            l.button(
                &mut canvas,
                l.rect(224.0 + index as f32 * 118.0, 549.0, 111.0, 28.0),
                label,
                false,
            );
        }
        canvas.vertices
    }

    pub fn click(self, size: (u32, u32), point: PhysicalPosition<f64>) -> Option<PrepClick> {
        let l = Layout::new(size);
        if inside(l.rect(792.0, 84.0, 30.0, 27.0), point) {
            return Some(PrepClick::Close);
        }
        if self.owner.is_some() && inside(l.rect(672.0, 84.0, 107.0, 27.0), point) {
            return Some(PrepClick::Table);
        }
        let recipes = self.recipes();
        for index in 0..recipes.len() {
            let x = 225.0 + ((index / 12) * 126) as f32;
            let y = 125.0 + (index % 12) as f32 * 29.0;
            if inside(l.rect(x, y, 120.0, 25.0), point) {
                return Some(PrepClick::Pick(index));
            }
        }
        for index in 0..5 {
            if inside(
                l.rect(224.0 + index as f32 * 118.0, 549.0, 111.0, 28.0),
                point,
            ) {
                use kitchen::PrepAction::*;
                let action = match index {
                    0 => Start(*recipes.get(self.selected)?),
                    1 => Collect(1),
                    2 => Collect(64),
                    3 => Continue,
                    _ => Cancel,
                };
                return Some(PrepClick::Run(action));
            }
        }
        None
    }
}
