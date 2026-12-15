use std::time::Instant;

use engine_core::{
    BlockPosition, Game,
    content::{BAG_SIZE, Item, Stack},
    kitchen::{
        self, Action, Area, Beat, BoardView, CutStyle, Gesture, HeatView, Mode, Recipe, Technique,
    },
};
use winit::dpi::PhysicalPosition;

use super::{Canvas, HudVertex, inside};
use crate::bindings::{Bindings, Control};

#[path = "chef_timeline.rs"]
mod timeline;

type Rect = [f32; 4];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Panel {
    pub anchor: BlockPosition,
    pub part: Option<BlockPosition>,
    pub recipe: Recipe,
    pub prepared: bool,
    pub portions: u8,
    timeline: timeline::Timeline,
    pub planning_challenge: bool,
    pub book: bool,
    pub book_return: Option<(Recipe, bool, u8)>,
    pub ingredient_scroll: usize,
    pub practice_menu: bool,
    pub spice_for_recipe: bool,
    pub recipe_page: usize,
    pub tab_scroll: Option<usize>,
    pub area: Area,
    pub press: Option<(Instant, PhysicalPosition<f64>)>,
}

impl Panel {
    pub fn return_from_book(&mut self) -> bool {
        let Some((recipe, prepared, portions)) = self.book_return.take() else {
            return false;
        };
        self.book = false;
        self.recipe = recipe;
        self.prepared = prepared;
        self.portions = portions;
        true
    }

    pub fn reset_timeline(&mut self) {
        self.timeline = timeline::Timeline::default();
        self.planning_challenge = false;
    }

    pub fn edit_timeline(
        &mut self,
        size: (u32, u32),
        origin: PhysicalPosition<f64>,
        end: PhysicalPosition<f64>,
    ) {
        let definition = definition_of(self.recipe, false);
        if let Some(edit) = self
            .timeline
            .hit(&Layout::new(size), definition, origin, end)
        {
            self.timeline.edit(edit, definition);
        }
    }

    pub fn new(anchor: BlockPosition, part: Option<BlockPosition>) -> Self {
        Self {
            anchor,
            part,
            recipe: Recipe::MeatWrap,
            prepared: false,
            portions: 1,
            timeline: timeline::Timeline::default(),
            planning_challenge: false,
            book: false,
            book_return: None,
            ingredient_scroll: 0,
            practice_menu: false,
            spice_for_recipe: false,
            recipe_page: 0,
            tab_scroll: None,
            area: Area::Staging,
            press: None,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Click {
    Recipe(Recipe),
    Site(BlockPosition),
    TabScroll(usize),
    RecipePage(usize),
    OpenBook,
    PracticeMenu,
    SpiceFilter,
    Area(Area),
    Prepared,
    Bench,
    Send,
    Search,
    Portions(i8),
    PlanDrag {
        origin: PhysicalPosition<f64>,
        end: PhysicalPosition<f64>,
    },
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
        self.rect(171.0, 103.0 + row as f32 * 31.0, 221.0, 28.0)
    }

    fn tile(&self, left: f32, top: f32, cell: usize, columns: usize) -> Rect {
        self.rect(
            left + (cell % columns) as f32 * 38.0,
            top + (cell / columns) as f32 * 35.0,
            36.0,
            33.0,
        )
    }

    fn bag(&self, index: usize) -> Rect {
        if index < 9 {
            self.tile(301.0, 560.0, index, 9)
        } else {
            self.tile(301.0, 447.0, index - 9, 9)
        }
    }

    fn tab(&self, index: usize) -> Rect {
        self.rect(299.0 + index as f32 * 62.0, 83.0, 59.0, 48.0)
    }

    fn mode(&self, index: usize) -> Rect {
        self.rect(305.0 + index as f32 * 85.0, 352.0, 80.0, 24.0)
    }

    fn gesture(&self) -> Rect {
        self.rect(321.0, 228.0, 306.0, 92.0)
    }

    fn panel(&self, canvas: &mut Canvas, [x, y, w, h]: Rect, color: [f32; 4]) {
        canvas.soft_rect([x, y, w, h], self.s * 4.0, OUTLINE);
        let inset = 2.0 * self.s;
        canvas.soft_rect(
            [x + inset, y + inset, w - inset * 2.0, h - inset * 2.0],
            self.s * 2.0,
            color,
        );
    }

    fn button(&self, canvas: &mut Canvas, rect: Rect, text: &str, selected: bool) {
        self.bevel(
            canvas,
            rect,
            if selected { SELECTED } else { BUTTON },
            false,
        );
        if !text.is_empty() {
            let [x, y, w, h] = rect;
            let caption = canvas.fit_catalog_text(text, w - 4.0 * self.s);
            canvas.text(
                x + (w - canvas.text_width(&caption)) * 0.5,
                y + h * 0.5 - 5.5 * canvas.scale,
                &caption,
                if selected { WHITE } else { INK },
            );
        }
    }

    fn bevel(&self, canvas: &mut Canvas, [x, y, w, h]: Rect, fill: [f32; 4], inset: bool) {
        let pixels = self.s * 1.4;
        let (light, shadow) = if inset {
            (SLOT_DARK, SLOT_LIGHT)
        } else {
            (SLOT_LIGHT, SLOT_DARK)
        };
        canvas.rect(x, y, w, h, fill);
        canvas.rect(x, y, w, pixels, light);
        canvas.rect(x, y, pixels, h, light);
        canvas.rect(x + w - pixels, y, pixels, h, shadow);
        canvas.rect(x, y + h - pixels, w, pixels, shadow);
    }

    fn stack(&self, canvas: &mut Canvas, rect: Rect, stack: Option<Stack>, selected: bool) {
        self.bevel(
            canvas,
            rect,
            if selected { SLOT_SELECTED } else { SLOT_FILL },
            true,
        );
        if let Some(stack) = stack {
            canvas.stack(rect, stack);
        }
    }

    fn list(&self, canvas: &mut Canvas, x: f32, y: f32, value: &str) {
        let [x, y, ..] = self.rect(x, y, 0.0, 0.0);
        canvas.text(x, y, value, INK);
    }
}

const PAPER: [f32; 4] = [0.88, 0.84, 0.72, 0.99];
const WORKTOP: [f32; 4] = [0.69, 0.73, 0.75, 0.99];
const INNER: [f32; 4] = [0.80, 0.83, 0.84, 1.0];
const BUTTON: [f32; 4] = [0.73, 0.78, 0.80, 1.0];
const INK: [f32; 4] = [0.035, 0.047, 0.055, 1.0];
const OUTLINE: [f32; 4] = [0.19, 0.24, 0.26, 1.0];
const SELECTED: [f32; 4] = [0.13, 0.26, 0.21, 1.0];
const WHITE: [f32; 4] = [0.97, 0.98, 0.94, 1.0];
const SLOT_FILL: [f32; 4] = [0.55, 0.59, 0.61, 1.0];
const SLOT_SELECTED: [f32; 4] = [0.53, 0.62, 0.57, 1.0];
const SLOT_DARK: [f32; 4] = [0.36, 0.42, 0.44, 1.0];
const SLOT_LIGHT: [f32; 4] = [0.86, 0.89, 0.89, 1.0];
const TAB_COUNT: usize = 9;
const RECIPES_PER_PAGE: usize = 13;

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
        Mode::Trial => recipe.definition().perfect_ms.is_some(),
        Mode::Challenge => !use_prepared && recipe.definition().perfect_ms.is_some(),
        Mode::Replica => game.survival().is_some_and(|player| {
            player.chef_progress().dish(recipe).cooked > 0
                && recipe.replication_ms(use_prepared).is_some()
        }),
    }
}

fn stock_areas(staging: usize) -> [(Area, &'static str, usize, f32); 2] {
    [
        (Area::Staging, "厨台抽屉", staging, 249.0),
        (Area::Vessels, "餐具", 5, 538.0),
    ]
}

fn spice_tile(l: &Layout, slot: usize) -> Rect {
    l.tile(681.0, 174.0, slot, 5)
}

fn spice_filter(l: &Layout) -> Rect {
    l.rect(820.0, 149.0, 49.0, 21.0)
}

fn spice_applies(definition: kitchen::Definition, stack: Stack) -> bool {
    definition.needs.iter().any(|need| {
        need.measure == kitchen::Measure::Seasoning && need.options.contains(&stack.item)
    })
}

fn draw_spices(
    l: &Layout,
    canvas: &mut Canvas,
    rack: Option<&engine_core::OutputBin>,
    room: Option<&kitchen::Room>,
    definition: kitchen::Definition,
    filtered: bool,
) {
    l.list(canvas, 681.0, 151.0, "调味");
    let Some(rack) = rack else {
        l.list(canvas, 681.0, 177.0, "未接调味架");
        return;
    };
    l.button(
        canvas,
        spice_filter(l),
        if filtered { "本菜" } else { "全部" },
        filtered,
    );
    for (slot, entry) in rack.slots().iter().copied().enumerate() {
        let rect = spice_tile(l, slot);
        let Some(stack) = entry.filter(|&stack| !filtered || spice_applies(definition, stack))
        else {
            l.bevel(canvas, rect, SLOT_FILL, false);
            continue;
        };
        let selected =
            room.is_some_and(|room| room.chose_seasoning(rack.position, slot, stack.item));
        l.button(canvas, rect, "", selected);
        let icon = l.rect(
            684.0 + (slot % 5) as f32 * 38.0,
            175.0 + (slot / 5) as f32 * 35.0,
            23.0,
            24.0,
        );
        canvas.stack(icon, Stack::new(stack.item, 1));
        if let Some(units) = stack.seasoning_units() {
            let caption = (u16::from(units) * stack.count).to_string();
            canvas.text(
                rect[0] + rect[2] - canvas.text_width(&caption) - 2.0 * l.s,
                rect[1] + 20.0 * l.s,
                &caption,
                if selected { WHITE } else { INK },
            );
        }
        if !filtered && !spice_applies(definition, stack) {
            canvas.rect(
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                [WORKTOP[0], WORKTOP[1], WORKTOP[2], 0.48],
            );
        }
    }
}

fn stock_tile(layout: &Layout, area: Area, y: f32, slot: usize) -> Rect {
    let cabinet_gap = if area == Area::Staging && slot >= 10 {
        22.0
    } else {
        0.0
    };
    layout.tile(681.0, y + 23.0 + cabinet_gap, slot, 5)
}

fn staging_slots(game: &Game, anchor: BlockPosition) -> Vec<Option<Stack>> {
    game.survival().map_or_else(Vec::new, |player| {
        player.chef_staging_slots(game.world(), anchor)
    })
}

fn kitchen_sites(panel: Panel, game: &Game) -> Vec<(BlockPosition, Item, &'static str)> {
    let mut sites = vec![(panel.anchor, Item::KitchenTable, "厨台")];
    if let Some(player) = game.survival() {
        let view = player.chef_connection(game.world(), panel.anchor);
        if view.owner() == Some(panel.anchor) {
            sites.extend(view.devices.into_iter().map(|device| {
                let title = match device.fixture {
                    kitchen::Fixture::Board => "切配板",
                    kitchen::Fixture::Oven => "烤炉",
                    fixture => fixture.label(),
                };
                (device.at, device.fixture.item(), title)
            }));
        }
    }
    sites
}

fn visible_start(panel: Panel, sites: &[(BlockPosition, Item, &str)]) -> usize {
    let last_page = sites.len().saturating_sub(TAB_COUNT);
    panel
        .tab_scroll
        .unwrap_or_else(|| {
            let selected = panel.part.unwrap_or(panel.anchor);
            sites
                .iter()
                .position(|&(at, _, _)| at == selected)
                .unwrap_or_default()
                .saturating_sub(TAB_COUNT - 1)
        })
        .min(last_page)
}

const INGREDIENT_WINDOW: usize = 8;

pub(crate) fn scroll(
    size: (u32, u32),
    panel: &mut Panel,
    game: &Game,
    point: PhysicalPosition<f64>,
    amount: f32,
    filter: &str,
) {
    if amount == 0.0 {
        return;
    }
    let delta = if amount > 0.0 { -1 } else { 1 };
    let l = Layout::new(size);
    if panel.book && inside(l.rect(171.0, 103.0, 221.0, 446.0), point) {
        let last_page = matching(filter).count().saturating_sub(1) / RECIPES_PER_PAGE;
        panel.recipe_page = panel
            .recipe_page
            .saturating_add_signed(delta)
            .min(last_page);
    } else if !panel.book && panel.planning_challenge && timeline::Timeline::contains(&l, point) {
        let recipe = game
            .survival()
            .and_then(|player| player.chef_room(panel.anchor))
            .and_then(kitchen::Room::recipe)
            .unwrap_or(panel.recipe);
        panel
            .timeline
            .edit(timeline::Edit::Scroll(delta), definition_of(recipe, false));
    } else if !panel.book && inside(l.rect(298.0, 80.0, 602.0, 54.0), point) {
        let sites = kitchen_sites(*panel, game);
        let max = sites.len().saturating_sub(TAB_COUNT);
        panel.tab_scroll = Some(
            visible_start(*panel, &sites)
                .saturating_add_signed(delta)
                .min(max),
        );
    } else if inside(
        if panel.book {
            l.rect(431.0, 154.0, 428.0, 209.0)
        } else {
            l.rect(54.0, 184.0, 186.0, 185.0)
        },
        point,
    ) {
        let room = (!panel.book)
            .then(|| game.survival()?.chef_room(panel.anchor))
            .flatten();
        let recipe = room.and_then(kitchen::Room::recipe).unwrap_or(panel.recipe);
        let prepared = room.map_or(panel.prepared, |room| {
            if room.recipe().is_some() {
                room.uses_prepared()
            } else {
                panel.prepared
            }
        });
        let cap = definition_of(recipe, prepared)
            .needs
            .len()
            .saturating_sub(INGREDIENT_WINDOW);
        panel.ingredient_scroll = panel
            .ingredient_scroll
            .saturating_add_signed(delta)
            .min(cap);
    }
}

fn book_start(panel: Panel, filter: &str) -> usize {
    panel
        .recipe_page
        .min(matching(filter).count().saturating_sub(1) / RECIPES_PER_PAGE)
}

fn current(panel: Panel, game: &Game) -> Option<(usize, BlockPosition, kitchen::Prompt)> {
    let room = game.survival()?.chef_room(panel.anchor)?;
    let selected = panel.part.unwrap_or(panel.anchor);
    room.stations()
        .filter(|&(_, at, _)| at == selected)
        .filter_map(|(i, at, _)| Some((i, at, room.prompt(i)?)))
        .min_by_key(|&(_, _, prompt)| prompt.needs_other_lane)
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
    let l = Layout::new(size);
    let mut canvas = Canvas {
        size: [size.0 as f32, size.1 as f32],
        scale: l.s * 1.1,
        vertices: Vec::new(),
    };
    if panel.book {
        draw_book(&l, &mut canvas, panel, filter, search_active);
        return canvas.vertices;
    }

    let player = game.survival();
    let room = player.and_then(|player| player.chef_room(panel.anchor));
    let active = room.is_some_and(|room| room.recipe().is_some());
    let recipe = room.and_then(kitchen::Room::recipe).unwrap_or(panel.recipe);
    let prepared = if active {
        room.is_some_and(kitchen::Room::uses_prepared)
    } else {
        panel.prepared
    };
    let definition = definition_of(recipe, prepared);
    let staging = staging_slots(game, panel.anchor);
    let sites = kitchen_sites(panel, game);
    let selected_at = panel.part.unwrap_or(panel.anchor);
    let selected = sites
        .iter()
        .find(|site| site.0 == selected_at)
        .unwrap_or(&sites[0]);

    l.panel(&mut canvas, l.rect(274.0, 15.0, 642.0, 613.0), WORKTOP);
    canvas.rect(
        l.rect(276.0, 17.0, 638.0, 54.0)[0],
        l.rect(276.0, 17.0, 638.0, 54.0)[1],
        638.0 * l.s,
        54.0 * l.s,
        PAPER,
    );
    let count_label = if active {
        "本单".to_owned()
    } else {
        format!("{} 份", panel.portions)
    };
    let mode = room
        .and_then(kitchen::Room::active_mode)
        .map_or("", label_mode);
    l.list(
        &mut canvas,
        298.0,
        37.0,
        &format!("{}　{count_label}　{mode}", name(definition.product)),
    );
    if !active {
        l.button(
            &mut canvas,
            l.rect(759.0, 30.0, 59.0, 24.0),
            "练习",
            panel.practice_menu,
        );
    }
    let challenge = room.and_then(kitchen::Room::active_mode) == Some(Mode::Challenge);
    l.button(
        &mut canvas,
        l.rect(823.0, 30.0, 48.0, 24.0),
        if challenge || panel.planning_challenge {
            "安排"
        } else {
            "备料"
        },
        panel.planning_challenge,
    );
    l.button(&mut canvas, l.rect(879.0, 30.0, 25.0, 24.0), "×", false);

    let start = visible_start(panel, &sites);
    for (index, &(position, item, title)) in sites.iter().skip(start).take(TAB_COUNT).enumerate() {
        let rect = l.tab(index);
        l.button(&mut canvas, rect, "", position == selected.0);
        let same = sites.iter().filter(|site| site.1 == item).count();
        let label = if same > 1 {
            let index = sites
                .iter()
                .take_while(|site| site.0 != position)
                .filter(|site| site.1 == item)
                .count();
            format!(
                "{title}{}",
                ["甲", "乙", "丙", "丁", "戊"]
                    .get(index)
                    .copied()
                    .unwrap_or("＋")
            )
        } else {
            title.to_owned()
        };
        let [x, y, w, _] = rect;
        let color = if position == selected.0 { WHITE } else { INK };
        let label = canvas.fit_catalog_text(&label, w - 4.0 * l.s);
        canvas.text(
            x + (w - canvas.text_width(&label)) * 0.5,
            y + 5.0 * l.s,
            &label,
            color,
        );
        canvas.stack(
            [
                x + (w - 20.0 * l.s) / 2.0,
                y + 22.0 * l.s,
                20.0 * l.s,
                20.0 * l.s,
            ],
            Stack::new(item, 1),
        );
    }
    if start > 0 {
        l.button(&mut canvas, l.rect(858.0, 84.0, 20.0, 22.0), "‹", false);
    }
    if start + TAB_COUNT < sites.len() {
        l.button(&mut canvas, l.rect(881.0, 84.0, 20.0, 22.0), "›", false);
    }

    draw_recipe_leaf(&l, &mut canvas, panel, definition, room);
    l.panel(&mut canvas, l.rect(298.0, 143.0, 348.0, 248.0), INNER);
    l.list(&mut canvas, 311.0, 158.0, selected.2);
    if panel.planning_challenge && (challenge || !active) && !panel.practice_menu {
        let running = room
            .filter(|_| challenge)
            .map(|room| (room, game.tick(), controls));
        panel.timeline.draw(&l, &mut canvas, definition, running);
    } else if let Some((technique, prompt)) = room.and_then(kitchen::Room::lesson) {
        l.list(
            &mut canvas,
            311.0,
            186.0,
            &format!("独立练习　{}", technique.label()),
        );
        draw_action(&l, &mut canvas, prompt, game.tick(), controls);
    } else if let Some(board) = room.and_then(|room| room.board(selected.0)) {
        draw_cut_board(&l, &mut canvas, board, controls, game.tick());
    } else if let Some(heat) = room
        .filter(|room| room.replication().is_none())
        .and_then(|room| room.heat(selected.0))
    {
        draw_heat_station(
            &l,
            &mut canvas,
            &heat,
            room.and_then(|room| room.prompt(heat.lane)),
            game.tick(),
            controls,
        );
        if let Some(halves) = room.and_then(kitchen::Room::sauce_halves) {
            l.list(
                &mut canvas,
                311.0,
                369.0,
                &format!("刷酱余量 {:.1} 份", halves as f32 / 2.0),
            );
        }
    } else if let Some((_, _, prompt)) = current(panel, game) {
        draw_action(&l, &mut canvas, prompt, game.tick(), controls);
        if let Some(halves) = room.and_then(kitchen::Room::sauce_halves) {
            l.list(
                &mut canvas,
                311.0,
                369.0,
                &format!("刷酱余量 {:.1} 份", halves as f32 / 2.0),
            );
        }
    } else if let Some((remaining, working)) = room.and_then(kitchen::Room::replication) {
        l.list(
            &mut canvas,
            311.0,
            219.0,
            &format!(
                "{}　剩余 {:.1} 秒",
                if working { "复刻中" } else { "复刻暂停" },
                remaining as f64 / 1000.0
            ),
        );
    } else if panel.practice_menu && !active {
        for (i, technique) in Technique::ALL.into_iter().enumerate() {
            let progress = player.map_or(0, |player| player.chef_progress().proficiency(technique));
            l.button(
                &mut canvas,
                l.rect(314.0, 192.0 + i as f32 * 35.0, 160.0, 26.0),
                &format!(
                    "{}　{progress}/{}",
                    technique.label(),
                    kitchen::Progress::PROFICIENCY_TARGET
                ),
                false,
            );
        }
    } else if active {
        l.list(&mut canvas, 311.0, 208.0, "当前工位等待交接或已经完成");
    } else {
        for (i, lane) in definition
            .lanes
            .iter()
            .filter(|lane| lane.site.item() == selected.1)
            .take(3)
            .enumerate()
        {
            let beats = lane
                .steps
                .iter()
                .take(4)
                .map(|step| step.beat.label())
                .collect::<Vec<_>>();
            l.list(
                &mut canvas,
                311.0,
                199.0 + i as f32 * 30.0,
                &beats.join("　→　"),
            );
        }
        if show_mode(Mode::Replica, recipe, game, prepared) {
            let per_serving = recipe.replication_ms(prepared).unwrap_or_default() / 1000;
            l.list(
                &mut canvas,
                311.0,
                322.0,
                &format!("复刻每份 {per_serving} 秒"),
            );
        }
    }

    if !active
        && room.is_none_or(|room| room.lesson().is_none() && room.served().is_none())
        && !panel.practice_menu
    {
        for (i, mode) in COOKING_MODES.into_iter().enumerate() {
            if (!panel.planning_challenge || mode == Mode::Challenge)
                && show_mode(mode, recipe, game, prepared)
            {
                l.button(
                    &mut canvas,
                    l.mode(i),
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
    if let Some(room) = room {
        if let Some(result) = room.served() {
            l.stack(
                &mut canvas,
                l.rect(306.0, 353.0, 32.0, 30.0),
                Some(result),
                true,
            );
            let quality = result
                .kitchen_quality()
                .map_or("", |quality| quality.label());
            l.button(
                &mut canvas,
                l.rect(344.0, 355.0, 203.0, 25.0),
                &format!("取出{}　{quality}", name(result.item)),
                true,
            );
        } else if !active && room.waiting_servings() > 0 {
            l.button(
                &mut canvas,
                l.rect(304.0, 397.0, 180.0, 23.0),
                &format!("继续下一份（余 {} 份）", room.waiting_servings()),
                false,
            );
        }
        if active || room.lesson().is_some() || room.waiting_servings() > 0 {
            l.button(
                &mut canvas,
                l.rect(555.0, 397.0, 89.0, 23.0),
                if room.waiting_servings() > 0 {
                    "停止后续"
                } else {
                    "结束本单"
                },
                false,
            );
        }
    }

    l.list(&mut canvas, 301.0, 429.0, "物品栏");
    if let Some(player) = player {
        for (i, &stack) in player.inventory().slots().iter().enumerate() {
            l.stack(&mut canvas, l.bag(i), stack, false);
        }
    }
    draw_spices(
        &l,
        &mut canvas,
        player.and_then(|player| player.chef_spice_rack(game.world(), panel.anchor)),
        room,
        definition,
        panel.spice_for_recipe,
    );
    let empty = [None; 5];
    for (area, label, count, y) in stock_areas(staging.len()) {
        l.button(
            &mut canvas,
            l.rect(681.0, y, 84.0, 20.0),
            label,
            panel.area == area,
        );
        if area == Area::Staging && count > 10 {
            l.list(&mut canvas, 681.0, y + 98.0, "厨柜");
            l.list(&mut canvas, 842.0, y + 98.0, "20 格");
        }
        let slots = if area == Area::Staging {
            &staging
        } else {
            room.map_or(&empty[..count], |room| room.slots(area))
        };
        for (i, &stack) in slots.iter().enumerate() {
            l.stack(&mut canvas, stock_tile(&l, area, y, i), stack, false);
        }
    }
    if let Some(notice) = notice {
        l.list(&mut canvas, 300.0, 605.0, notice);
    }
    canvas.vertices
}

fn definition_of(recipe: Recipe, prepared: bool) -> kitchen::Definition {
    if prepared {
        recipe.routine_variant().unwrap_or(recipe.definition())
    } else {
        recipe.definition()
    }
}

fn draw_recipe_leaf(
    l: &Layout,
    canvas: &mut Canvas,
    panel: Panel,
    definition: kitchen::Definition,
    room: Option<&kitchen::Room>,
) {
    l.panel(canvas, l.rect(38.0, 83.0, 218.0, 463.0), PAPER);
    l.list(canvas, 54.0, 102.0, "食谱");
    canvas.stack(
        l.rect(55.0, 132.0, 34.0, 32.0),
        Stack::new(definition.product, 1),
    );
    l.list(canvas, 98.0, 134.0, name(definition.product));
    l.list(canvas, 98.0, 155.0, &format!("{} 份", panel.portions));
    l.list(canvas, 53.0, 183.0, "所需材料");
    let start = panel
        .ingredient_scroll
        .min(definition.needs.len().saturating_sub(INGREDIENT_WINDOW));
    for (i, need) in definition
        .needs
        .iter()
        .skip(start)
        .take(INGREDIENT_WINDOW)
        .enumerate()
    {
        let y = 207.0 + i as f32 * 21.0;
        canvas.stack(l.rect(54.0, y, 18.0, 18.0), Stack::new(need.options[0], 1));
        let unit = if need.measure == kitchen::Measure::Seasoning {
            "小份"
        } else {
            ""
        };
        let quantity = need.count * u16::from(panel.portions);
        let alternative = if need.options.len() > 1 {
            "等"
        } else if need.optional {
            "（可省）"
        } else {
            ""
        };
        l.list(
            canvas,
            78.0,
            y + 3.0,
            &format!("{}{alternative}", name(need.options[0])),
        );
        l.list(canvas, 198.0, y + 3.0, &format!("×{quantity}{unit}"));
    }
    let completed = room.map_or(0, |room| {
        (0..definition.lanes.len())
            .filter(|&i| {
                room.lane_progress(i)
                    .is_some_and(|(step, total)| step == total)
            })
            .count()
    });
    l.list(canvas, 53.0, 381.0, "本单工序");
    l.list(
        canvas,
        170.0,
        381.0,
        &format!("完成 {completed}/{}", definition.lanes.len()),
    );
    for (i, lane) in definition.lanes.iter().take(5).enumerate() {
        let y = 403.0 + i as f32 * 20.0;
        let progress = room.and_then(|room| room.lane_progress(i));
        let [x, top, w, h] = l.rect(54.0, y, 10.0, 10.0);
        canvas.rect(
            x,
            top,
            w,
            h,
            if progress.is_some_and(|(next, total)| next == total) {
                SELECTED
            } else if progress.is_some_and(|(next, _)| next != 0) {
                [0.67, 0.49, 0.21, 1.0]
            } else {
                SLOT_LIGHT
            },
        );
        l.list(
            canvas,
            73.0,
            y - 1.0,
            &format!(
                "{}　{}",
                name(lane.site.item()),
                lane.steps.first().map_or("", |step| step.beat.label())
            ),
        );
    }
    l.button(canvas, l.rect(52.0, 512.0, 85.0, 23.0), "查看食谱", false);
    if room.is_none_or(|room| room.recipe().is_none()) {
        l.button(canvas, l.rect(151.0, 512.0, 88.0, 23.0), "一键转移", true);
    }
}

fn draw_book(l: &Layout, canvas: &mut Canvas, panel: Panel, filter: &str, search_active: bool) {
    l.panel(canvas, l.rect(149.0, 43.0, 739.0, 557.0), PAPER);
    l.list(canvas, 170.0, 62.0, "食谱");
    l.button(canvas, l.rect(847.0, 55.0, 26.0, 24.0), "×", false);
    let page = book_start(panel, filter);
    for (i, recipe) in matching(filter)
        .skip(page * RECIPES_PER_PAGE)
        .take(RECIPES_PER_PAGE)
        .enumerate()
    {
        l.button(
            canvas,
            l.recipe(i),
            name(recipe.definition().product),
            recipe == panel.recipe,
        );
    }
    l.button(
        canvas,
        l.rect(171.0, 519.0, 221.0, 26.0),
        if filter.is_empty() {
            "搜索菜名、材料或厨具"
        } else {
            filter
        },
        search_active,
    );
    l.button(canvas, l.rect(171.0, 552.0, 34.0, 24.0), "‹", false);
    l.button(canvas, l.rect(359.0, 552.0, 34.0, 24.0), "›", false);
    l.list(canvas, 264.0, 558.0, &format!("{}", page + 1));
    let definition = definition_of(panel.recipe, panel.prepared);
    canvas.stack(
        l.rect(432.0, 104.0, 39.0, 38.0),
        Stack::new(definition.product, 1),
    );
    l.list(canvas, 485.0, 110.0, name(definition.product));
    let start = panel
        .ingredient_scroll
        .min(definition.needs.len().saturating_sub(INGREDIENT_WINDOW));
    for (i, need) in definition
        .needs
        .iter()
        .skip(start)
        .take(INGREDIENT_WINDOW)
        .enumerate()
    {
        let y = 159.0 + i as f32 * 24.0;
        canvas.stack(l.rect(433.0, y, 18.0, 18.0), Stack::new(need.options[0], 1));
        let names = need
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
        l.list(
            canvas,
            459.0,
            y + 3.0,
            &format!(
                "{names}  ×{} {unit}{}",
                need.count * u16::from(panel.portions),
                if need.optional { "（可省）" } else { "" }
            ),
        );
    }
    for (i, lane) in definition.lanes.iter().take(5).enumerate() {
        l.list(
            canvas,
            433.0,
            373.0 + i as f32 * 23.0,
            name(lane.site.item()),
        );
    }
    if panel.recipe == Recipe::HainanChickenRice {
        l.button(
            canvas,
            l.rect(434.0, 512.0, 110.0, 25.0),
            "用白切鸡",
            panel.prepared,
        );
    }
    l.button(canvas, l.rect(616.0, 512.0, 25.0, 25.0), "−", false);
    l.list(canvas, 652.0, 519.0, &format!("{} 份", panel.portions));
    l.button(canvas, l.rect(699.0, 512.0, 25.0, 25.0), "+", false);
    l.button(canvas, l.rect(733.0, 549.0, 129.0, 29.0), "送到厨台", true);
}

fn cut_slot(l: &Layout) -> Rect {
    l.rect(313.0, 181.0, 42.0, 39.0)
}

fn cut_style_button(l: &Layout, index: usize) -> Rect {
    l.rect(365.0 + index as f32 * 62.0, 182.0, 57.0, 21.0)
}

fn draw_cut_board(
    l: &Layout,
    canvas: &mut Canvas,
    board: BoardView,
    controls: Bindings,
    tick: u64,
) {
    let slot = cut_slot(l);
    l.stack(canvas, slot, board.piece, board.ready);
    if let Some(piece) = board.piece {
        if board.ready {
            l.list(
                canvas,
                366.0,
                183.0,
                &format!(
                    "{}　已{}",
                    name(piece.item),
                    board.style.expect("finished cut").label()
                ),
            );
            l.list(canvas, 366.0, 205.0, "点击食材格收起");
            return;
        }
        for (index, style) in CutStyle::ALL.into_iter().enumerate() {
            l.button(
                canvas,
                cut_style_button(l, index),
                style.label(),
                board.style == Some(style),
            );
        }
        let hint = match board.expected {
            Some(style) => format!("{}　需要{}", name(piece.item), style.label()),
            None => name(piece.item).to_owned(),
        };
        l.list(canvas, 366.0, 208.0, &hint);
        if board.style == board.expected && board.style.is_some() {
            draw_action(
                l,
                canvas,
                kitchen::Prompt {
                    beat: Beat::Cut,
                    due_ms: None,
                    needs_other_lane: false,
                },
                tick,
                controls,
            );
        }
    } else if let Some(available) = board.available {
        if board.blocked {
            l.list(canvas, 366.0, 190.0, "等待上一步完成");
        } else {
            l.button(
                canvas,
                l.rect(366.0, 181.0, 248.0, 28.0),
                &format!("放入{}", name(available.item)),
                false,
            );
        }
    } else {
        l.list(canvas, 366.0, 190.0, "本单切配已完成");
    }
}

fn heat_button(l: &Layout) -> Rect {
    l.rect(321.0, 252.0, 306.0, 35.0)
}

fn draw_heat_station(
    l: &Layout,
    canvas: &mut Canvas,
    heat: &HeatView,
    prompt: Option<kitchen::Prompt>,
    tick: u64,
    controls: Bindings,
) {
    let setting = match heat.heat {
        Some(Beat::HeatLow) => "小火",
        Some(Beat::HeatMedium) => "中火",
        Some(Beat::HeatHigh) => "大火",
        Some(Beat::Steam) => "蒸制",
        Some(Beat::Bake) => "烘烤",
        _ => "未开火",
    };
    l.list(canvas, 557.0, 157.0, setting);
    if heat.waiting_for_load {
        for (i, stack) in heat.available.iter().copied().take(8).enumerate() {
            l.stack(canvas, l.tile(313.0, 181.0, i, 8), Some(stack), false);
        }
        if heat.blocked || heat.available.is_empty() {
            l.list(
                canvas,
                314.0,
                252.0,
                if heat.blocked {
                    "先完成相关备料"
                } else {
                    "缺少这段用料"
                },
            );
        } else {
            l.button(canvas, heat_button(l), "放入本工序用料", true);
        }
    } else if let Some(prompt) = prompt {
        for (i, stack) in heat.active.iter().copied().take(8).enumerate() {
            l.stack(canvas, l.tile(313.0, 181.0, i, 8), Some(stack), false);
        }
        draw_action(l, canvas, prompt, tick, controls);
    } else {
        l.list(canvas, 314.0, 192.0, "本单热加工已完成");
    }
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
    let action = layout.gesture();
    layout.button(canvas, action, &hint, !prompt.needs_other_lane);
    let [x, y, w, h] = action;
    match prompt.beat {
        Beat::Cut => canvas.rect(
            x + 0.12 * w,
            y + 0.5 * h,
            0.76 * w,
            layout.s * 2.0,
            SELECTED,
        ),
        Beat::Arrange => {
            for zone in [0.2, 0.5, 0.8] {
                canvas.soft_rect(
                    [x + (zone - 0.06) * w, y + 0.40 * h, 0.12 * w, 0.26 * h],
                    layout.s * 3.0,
                    SLOT_SELECTED,
                );
            }
        }
        _ => {}
    }
    if let Some(due) = prompt.due_ms {
        let now = tick.saturating_mul(50);
        let until = due.saturating_sub(now);
        layout.list(
            canvas,
            311.0,
            330.0,
            &format!("剩余 {:.1} 秒", until as f32 / 1000.0),
        );
        let [x, y, w, h] = layout.rect(432.0, 333.0, 191.0, 4.0);
        canvas.rect(x, y, w, h, SLOT_DARK);
        canvas.rect(
            x,
            y,
            w * (1.0 - (until as f32 / 8_000.0).min(1.0)),
            h,
            SELECTED,
        );
    }
}

pub(crate) fn keyboard(panel: Panel, game: &Game, beat: Beat) -> Option<Action> {
    if panel.book || panel.planning_challenge {
        return None;
    }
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
    quick: bool,
) -> Option<Click> {
    let l = Layout::new(size);
    let hit =
        |rect| inside(rect, point) && panel.press.is_none_or(|(_, origin)| inside(rect, origin));
    if panel.book {
        if hit(l.rect(847.0, 55.0, 26.0, 24.0)) {
            return Some(Click::Close);
        }
        if hit(l.rect(171.0, 519.0, 221.0, 26.0)) {
            return Some(Click::Search);
        }
        let page = book_start(panel, filter);
        for (i, recipe) in matching(filter)
            .skip(page * RECIPES_PER_PAGE)
            .take(RECIPES_PER_PAGE)
            .enumerate()
        {
            if hit(l.recipe(i)) {
                return Some(Click::Recipe(recipe));
            }
        }
        if page > 0 && hit(l.rect(171.0, 552.0, 34.0, 24.0)) {
            return Some(Click::RecipePage(page - 1));
        }
        if (page + 1) * RECIPES_PER_PAGE < matching(filter).count()
            && hit(l.rect(359.0, 552.0, 34.0, 24.0))
        {
            return Some(Click::RecipePage(page + 1));
        }
        if hit(l.rect(616.0, 512.0, 25.0, 25.0)) {
            return Some(Click::Portions(-1));
        }
        if hit(l.rect(699.0, 512.0, 25.0, 25.0)) {
            return Some(Click::Portions(1));
        }
        if panel.recipe == Recipe::HainanChickenRice && hit(l.rect(434.0, 512.0, 110.0, 25.0)) {
            return Some(Click::Prepared);
        }
        return hit(l.rect(733.0, 549.0, 129.0, 29.0)).then_some(Click::Send);
    }

    if hit(l.rect(879.0, 30.0, 25.0, 24.0)) {
        return Some(Click::Close);
    }
    let room = game
        .survival()
        .and_then(|player| player.chef_room(panel.anchor));
    let challenge = room.and_then(kitchen::Room::active_mode) == Some(Mode::Challenge);
    if hit(l.rect(823.0, 30.0, 48.0, 24.0)) {
        return Some(if challenge || panel.planning_challenge {
            Click::ChallengePlan
        } else {
            Click::Bench
        });
    }
    if room.is_none_or(|room| room.recipe().is_none()) && hit(l.rect(759.0, 30.0, 59.0, 24.0)) {
        return Some(Click::PracticeMenu);
    }
    if hit(l.rect(52.0, 512.0, 85.0, 23.0)) {
        return Some(Click::OpenBook);
    }
    let active = room.is_some_and(|room| room.recipe().is_some());
    if hit(l.rect(151.0, 512.0, 88.0, 23.0)) && !active {
        return Some(Click::Action(Action::StageMissing {
            recipe: panel.recipe,
            use_prepared: panel.prepared,
            portions: panel.portions,
        }));
    }

    let sites = kitchen_sites(panel, game);
    let start = visible_start(panel, &sites);
    if start > 0 && hit(l.rect(858.0, 84.0, 20.0, 22.0)) {
        return Some(Click::TabScroll(start - 1));
    }
    if start + TAB_COUNT < sites.len() && hit(l.rect(881.0, 84.0, 20.0, 22.0)) {
        return Some(Click::TabScroll(start + 1));
    }
    for (i, &(at, _, _)) in sites.iter().skip(start).take(TAB_COUNT).enumerate() {
        if hit(l.tab(i)) {
            return Some(Click::Site(at));
        }
    }

    if let Some(rack) = game
        .survival()
        .and_then(|player| player.chef_spice_rack(game.world(), panel.anchor))
    {
        if hit(spice_filter(&l)) {
            return Some(Click::SpiceFilter);
        }
        let definition = definition_of(panel.recipe, panel.prepared);
        if !active {
            for (slot, &stack) in rack.slots().iter().enumerate() {
                if stack.is_some_and(|stack| spice_applies(definition, stack))
                    && hit(spice_tile(&l, slot))
                {
                    return Some(Click::Action(Action::ChooseSeasoning {
                        rack: rack.position,
                        slot,
                    }));
                }
            }
        }
    }

    let staging = staging_slots(game, panel.anchor);
    for (area, _, count, y) in stock_areas(staging.len()) {
        if hit(l.rect(681.0, y, 84.0, 20.0)) {
            return Some(Click::Area(area));
        }
        for slot in 0..count {
            if hit(stock_tile(&l, area, y, slot)) {
                return Some(Click::Action(Action::Take { area, slot }));
            }
        }
    }
    for bag_slot in 0..BAG_SIZE {
        if hit(l.bag(bag_slot)) {
            return Some(Click::Action(if quick {
                Action::QuickPut {
                    bag_slot,
                    area: panel.area,
                }
            } else {
                Action::Put {
                    bag_slot,
                    area: panel.area,
                }
            }));
        }
    }

    if let Some(room) = room {
        if room.served().is_some()
            && (hit(l.rect(306.0, 353.0, 32.0, 30.0)) || hit(l.rect(344.0, 355.0, 203.0, 25.0)))
        {
            return Some(Click::Action(Action::Collect));
        }
        if !active
            && room.served().is_none()
            && room.waiting_servings() > 0
            && hit(l.rect(304.0, 397.0, 180.0, 23.0))
        {
            return Some(Click::Action(Action::ResumeBatch));
        }
        if (active || room.lesson().is_some() || room.waiting_servings() > 0)
            && hit(l.rect(555.0, 397.0, 89.0, 23.0))
        {
            return Some(Click::Action(Action::Cancel));
        }
    }

    if room.is_none_or(|room| room.recipe().is_none() && room.lesson().is_none()) {
        if panel.practice_menu {
            for (i, technique) in Technique::ALL.into_iter().enumerate() {
                if hit(l.rect(314.0, 192.0 + i as f32 * 35.0, 160.0, 26.0)) {
                    return Some(Click::Action(Action::BeginPractice(technique)));
                }
            }
        } else if room.is_none_or(|room| room.served().is_none()) {
            if panel.planning_challenge
                && let Some((_, origin)) = panel.press
                && timeline::Timeline::contains(&l, origin)
                && timeline::Timeline::contains(&l, point)
            {
                return Some(Click::PlanDrag { origin, end: point });
            }
            for (i, mode) in COOKING_MODES.into_iter().enumerate() {
                if (panel.planning_challenge && mode != Mode::Challenge)
                    || !show_mode(mode, panel.recipe, game, panel.prepared)
                    || !hit(l.mode(i))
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
    }
    if challenge && panel.planning_challenge {
        return None;
    }
    let at = panel.part.unwrap_or(panel.anchor);
    if let Some(board) = room.and_then(|room| room.board(at)) {
        let lane = board.lane;
        if board.piece.is_some() && hit(cut_slot(&l)) {
            return Some(Click::Action(Action::TakeCut { at, lane }));
        }
        if board.piece.is_none() {
            return (!board.blocked
                && board.available.is_some()
                && (hit(cut_slot(&l)) || hit(l.rect(366.0, 181.0, 248.0, 28.0))))
            .then_some(Click::Action(Action::LoadCut { at, lane }));
        }
        if board.ready {
            return None;
        }
        for (index, style) in CutStyle::ALL.into_iter().enumerate() {
            if hit(cut_style_button(&l, index)) {
                return Some(Click::Action(Action::SelectCut { at, lane, style }));
            }
        }
        if board.style.is_none() || board.style != board.expected {
            return None;
        }
    }
    if let Some(heat) = room.and_then(|room| room.heat(at))
        && heat.waiting_for_load
    {
        return (!heat.blocked && !heat.available.is_empty() && hit(heat_button(&l))).then_some(
            Click::Action(Action::LoadHeat {
                at,
                lane: heat.lane,
            }),
        );
    }
    let action = l.gesture();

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
        l.panel(&mut canvas, l.rect(200.0, 65.0, 640.0, 540.0), WORKTOP);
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
            canvas.rect(x, y, w, h, SLOT_DARK);
            canvas.rect(x, y, w * batch.progress, h, SELECTED);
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
