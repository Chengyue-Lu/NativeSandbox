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

#[path = "chef_book.rs"]
mod book;
#[path = "chef_case.rs"]
mod case;
#[path = "chef_local.rs"]
mod local;
#[path = "chef_ports.rs"]
mod ports;
#[path = "chef_station.rs"]
mod station;
#[path = "chef_timeline.rs"]
mod timeline;
use book::{draw_book, draw_recipe_leaf};

type Rect = [f32; 4];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Panel {
    pub anchor: BlockPosition,
    pub part: Option<BlockPosition>,
    // Cookbook cursor only. It never selects a kitchen process.
    pub recipe: Recipe,
    pub pinned: bool,
    pub page: usize,
    pub prepared: bool,
    pub portions: u8,
    timeline: timeline::Timeline,
    pub planning_challenge: bool,
    pub book: bool,
    pub book_return: Option<(Recipe, bool, u8)>,
    pub ingredient_scroll: usize,
    pub discard_job: Option<BlockPosition>,
    pub discard_part: Option<kitchen::PreparationView>,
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
        if let Some(edit) =
            self.timeline
                .hit(&Layout::kitchen(size, false), definition, origin, end)
        {
            self.timeline.edit(edit, definition);
        }
    }

    pub fn new(anchor: BlockPosition, part: Option<BlockPosition>) -> Self {
        Self {
            anchor,
            part,
            recipe: Recipe::ALL[0],
            pinned: false,
            page: 0,
            prepared: false,
            portions: 1,
            timeline: timeline::Timeline::default(),
            planning_challenge: false,
            book: false,
            book_return: None,
            ingredient_scroll: 0,
            discard_job: None,
            discard_part: None,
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
    Unpin,
    WorkPage(usize),
    Device(PrepPanel),
    ConfirmDiscard(kitchen::PreparationView),
    ConfirmJob(BlockPosition),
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
    cursor: Option<PhysicalPosition<f64>>,
}

impl Layout {
    fn new((w, h): (u32, u32)) -> Self {
        let s = (w as f32 / 1120.0).min(h as f32 / 690.0);
        Self {
            x: (w as f32 - 1040.0 * s) / 2.0,
            y: (h as f32 - 650.0 * s) / 2.0,
            s,
            cursor: None,
        }
    }

    fn kitchen(size: (u32, u32), book: bool) -> Self {
        let mut l = Self::new(size);
        if !book {
            l.x += 60.5 * l.s;
        }
        l
    }
    fn over(&self, r: Rect) -> bool {
        self.cursor.is_some_and(|p| inside(r, p))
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
        self.rect(299.0 + index as f32 * 58.0, 83.0, 56.0, 48.0)
    }

    fn mode(&self, index: usize) -> Rect {
        self.rect(449.0 + index as f32 * 98.0, 349.0, 90.0, 26.0)
    }

    fn cut_hit(&self) -> Rect {
        self.rect(513., 265., 115., 30.)
    }
    fn cut_start(&self, alternate: bool) -> Rect {
        self.rect(if alternate { 479. } else { 319. }, 337., 150., 30.)
    }
    fn cut_drill(&self, i: usize) -> Rect {
        self.rect(365. + i as f32 * 84., 195., 81., 34.)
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
        if self.over(rect) {
            canvas.slot_hover_back(rect);
            canvas.slot_hover_front(rect);
        }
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
        if self.over(rect) {
            canvas.slot_hover_back(rect);
            canvas.slot_hover_front(rect);
        }
        if let Some(stack) = stack {
            canvas.stack_with_size(rect, stack, super::ItemIconSize::GuiSlot, None);
        }
    }

    fn list(&self, canvas: &mut Canvas, x: f32, y: f32, value: &str) {
        let [x, y, ..] = self.rect(x, y, 0.0, 0.0);
        canvas.text(x, y, value, INK);
    }
}

const PAPER: [f32; 4] = [0.755, 0.680, 0.518, 1.0];
const BUTTON: [f32; 4] = [0.565, 0.62, 0.65, 1.0];
const INK: [f32; 4] = [0.020, 0.031, 0.039, 1.0];
const OUTLINE: [f32; 4] = [0.19, 0.24, 0.26, 1.0];
const SELECTED: [f32; 4] = [0.085, 0.194, 0.151, 1.0];
const WHITE: [f32; 4] = [0.97, 0.98, 0.94, 1.0];
const SLOT_FILL: [f32; 4] = [0.383, 0.423, 0.445, 1.0];
const SLOT_SELECTED: [f32; 4] = [0.53, 0.62, 0.57, 1.0];
const SLOT_DARK: [f32; 4] = [0.19, 0.23, 0.24, 1.0];
const SLOT_LIGHT: [f32; 4] = [0.78, 0.82, 0.84, 1.0];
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
        Mode::Daily => "",
        Mode::Challenge => "完美挑战",
        Mode::Replica => "自动制作",
    }
}

const COOKING_MODES: [Mode; 2] = [Mode::Replica, Mode::Challenge];

fn show_mode(mode: Mode, recipe: Recipe, game: &Game, use_prepared: bool) -> bool {
    match mode {
        Mode::Daily => false,
        Mode::Challenge => !use_prepared && recipe.definition().perfect_ms.is_some(),
        Mode::Replica => {
            !use_prepared
                && game
                    .survival()
                    .is_some_and(|player| player.chef_progress().automation_ms(recipe).is_some())
        }
    }
}

fn stock_areas(staging: usize) -> [(Area, &'static str, usize, f32); 2] {
    [
        (Area::Staging, "厨台抽屉", staging, 262.0),
        (
            Area::Vessels,
            "餐具",
            5,
            if staging > 10 { 545. } else { 383. },
        ),
    ]
}

fn spice_tile(l: &Layout, slot: usize) -> Rect {
    l.tile(681.0, 174.0, slot, 5)
}

fn spice_filter(l: &Layout) -> Rect {
    l.rect(818.0, 154.0, 49.0, 18.0)
}

fn spice_applies(definition: kitchen::Definition, stack: Stack) -> bool {
    definition.needs.iter().any(|need| {
        need.measure == kitchen::Measure::Seasoning && need.options.contains(&stack.item)
    })
}

fn draw_spices(
    at: BlockPosition,
    l: &Layout,
    canvas: &mut Canvas,
    rack: Option<&engine_core::OutputBin>,
    room: Option<&kitchen::Room>,
    definition: Option<kitchen::Definition>,
    filtered: bool,
) {
    l.list(canvas, 684., 157., "调料架");
    let Some(rack) = rack else {
        case::empty_rack(l, canvas);
        return;
    };
    if definition.is_some() {
        l.button(
            canvas,
            spice_filter(l),
            if filtered { "本菜" } else { "全部" },
            filtered,
        );
    }
    for (slot, entry) in rack.slots().iter().copied().enumerate() {
        let rect = spice_tile(l, slot);
        let Some(stack) =
            entry.filter(|&stack| !filtered || definition.is_none_or(|d| spice_applies(d, stack)))
        else {
            l.bevel(canvas, rect, SLOT_FILL, false);
            continue;
        };
        let selected =
            room.is_some_and(|room| room.chose_seasoning(at, rack.position, slot, stack.item));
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
    let l = Layout::kitchen(size, panel.book);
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
            l.rect(425.0, 149.0, 450.0, 218.0)
        } else {
            l.rect(49.0, 173.0, 194.0, 201.0)
        },
        point,
    ) {
        let recipe = panel.recipe;
        let prepared = panel.prepared;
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
    cursor: Option<PhysicalPosition<f64>>,
    details: bool,
    notice: Option<&str>,
) -> Vec<HudVertex> {
    let mut l = Layout::kitchen(size, panel.book);
    l.cursor = cursor;
    let mut canvas = Canvas {
        size: [size.0 as f32, size.1 as f32],
        scale: l.s * 1.1,
        vertices: Vec::new(),
    };
    if panel.book {
        draw_book(&l, &mut canvas, panel, filter, search_active, game);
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

    case::casework(&l, &mut canvas, staging.len() > 10, notice);
    if let Some(product) = room.and_then(kitchen::Room::recipe).or_else(|| {
        room.and_then(kitchen::Room::served)
            .and_then(|s| Recipe::for_product(s.item))
    }) {
        case::header(
            &l,
            &mut canvas,
            product.definition(),
            1,
            room.and_then(kitchen::Room::active_mode),
        );
    } else {
        book::icon(&mut canvas, l.rect(310., 23., 34., 34.), Item::KitchenTable);
        book::caption(
            &mut canvas,
            l.rect(353., 24., 216., 33.),
            "厨房",
            [0.97, 0.887, 0.682, 1.],
            1.4,
            false,
        );
    }
    let busy = room
        .is_some_and(|r| r.in_use() || active || r.waiting_servings() > 0 || r.lesson().is_some());
    if !busy {
        l.button(
            &mut canvas,
            l.rect(728.0, 30.0, 59.0, 24.0),
            "练习",
            panel.practice_menu,
        );
    }
    let challenge = room.and_then(kitchen::Room::active_mode) == Some(Mode::Challenge);
    if !busy || challenge {
        l.button(
            &mut canvas,
            l.rect(792.0, 30.0, 48.0, 24.0),
            if challenge || panel.planning_challenge {
                "安排"
            } else {
                "合成"
            },
            panel.planning_challenge,
        );
    }
    l.button(&mut canvas, l.rect(848.0, 30.0, 25.0, 24.0), "×", false);

    let start = visible_start(panel, &sites);
    case::rail(&l, &mut canvas, sites.len());
    for (index, &(position, item, title)) in sites.iter().skip(start).take(TAB_COUNT).enumerate() {
        let rect = l.tab(index);
        case::tab(&l, &mut canvas, rect, position == selected.0);
        let same = sites.iter().filter(|site| site.1 == item).count();
        let label = if same > 1 {
            let index = sites
                .iter()
                .take_while(|site| site.0 != position)
                .filter(|site| site.1 == item)
                .count();
            format!(
                "{title}{}",
                ["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"]
                    .get(index)
                    .copied()
                    .unwrap_or("＋")
            )
        } else {
            title.to_owned()
        };
        let [x, y, w, _] = rect;
        if let Some(r) = room
            && (r.job(position).is_some() || r.is_cutting(position))
        {
            let ready = r.job(position).is_some_and(|j| j.ready())
                || r.board(position).is_some_and(|b| b.ready);
            let tint = if ready {
                [0.32, 0.78, 0.35, 1.]
            } else {
                [0.96, 0.56, 0.12, 1.]
            };
            canvas.rect(x + w - 10. * l.s, y + 34. * l.s, 6. * l.s, 6. * l.s, tint);
        }
        let color = if position == selected.0 { WHITE } else { INK };
        let label = canvas.fit_catalog_text(&label, w - 4.0 * l.s);
        canvas.text(
            x + (w - canvas.text_width(&label)) * 0.5,
            y + 5.0 * l.s,
            &label,
            color,
        );
        canvas.stack_with_size(
            [
                x + (w - 29.0 * l.s) / 2.0,
                y + 17.0 * l.s,
                29.0 * l.s,
                29.0 * l.s,
            ],
            Stack::new(item, 1),
            super::ItemIconSize::GuiSlot,
            None,
        );
    }
    if start > 0 {
        l.button(&mut canvas, l.rect(827.0, 84.0, 20.0, 22.0), "‹", false);
    }
    if start + TAB_COUNT < sites.len() {
        l.button(&mut canvas, l.rect(850.0, 84.0, 20.0, 22.0), "›", false);
    }

    if panel.pinned {
        if let Some(player) = player {
            let mut page = panel;
            if panel.planning_challenge || challenge {
                page.portions = 1;
                page.planning_challenge = true;
            }
            draw_recipe_leaf(&l, &mut canvas, page, player.chef_progress(), busy);
        }
    } else {
        l.button(&mut canvas, l.rect(603., 30., 84., 24.), "查看食谱", false);
    }
    case::title(
        &l,
        &mut canvas,
        if panel.planning_challenge {
            "挑战安排"
        } else if panel.practice_menu {
            "技法练习"
        } else {
            selected.2
        },
    );
    if panel.planning_challenge && (challenge || !active) && !panel.practice_menu {
        let running = room
            .filter(|_| challenge)
            .map(|room| (room, game.tick(), controls));
        panel.timeline.draw(&l, &mut canvas, definition, running);
    } else if let Some(clock) = room.and_then(kitchen::Room::cut_lesson) {
        case::practice_board(&l, &mut canvas, clock.style);
        case::cutting_line(
            &l,
            &mut canvas,
            clock,
            game.tick() * 50,
            controls,
            player
                .unwrap()
                .chef_progress()
                .proficiency(Technique::Cutting),
        );
    } else if let Some((technique, prompt)) = room.and_then(kitchen::Room::lesson) {
        l.list(
            &mut canvas,
            311.0,
            186.0,
            &format!("独立练习　{}", technique.label()),
        );
        station::action(
            &l,
            &mut canvas,
            prompt,
            controls,
            panel.press,
            game.tick(),
            None,
            None,
        );
    } else if let Some(board) = room
        .filter(|room| room.replication().is_none())
        .and_then(|room| room.board(selected.0))
    {
        let progress = player.unwrap().chef_progress();
        if let Some(clock) = board.rhythm {
            case::board(&l, &mut canvas, board);
            case::cutting_line(
                &l,
                &mut canvas,
                clock,
                game.tick() * 50,
                controls,
                progress.proficiency(Technique::Cutting),
            );
        } else {
            draw_cut_board(
                &l,
                &mut canvas,
                board,
                !challenge && progress.fluent(Technique::Cutting),
            );
            book::caption(
                &mut canvas,
                l.rect(486., 157., 149., 23.),
                &format!("切配  {}/3", progress.proficiency(Technique::Cutting)),
                WHITE,
                1.,
                true,
            );
        }
    } else if let Some(heat) = room
        .filter(|room| room.replication().is_none())
        .and_then(|room| room.heat(selected.0))
    {
        let prompt = room.and_then(|r| r.prompt(heat.lane));
        let lane = &definition.lanes[heat.lane];
        draw_heat_station(&l, &mut canvas, &heat, prompt, lane, game.tick());
        if !heat.waiting_for_load
            && let (Some(r), Some(prompt)) = (room, prompt)
        {
            let length = r
                .lane_progress(heat.lane)
                .and_then(|(n, _)| definition.lanes[heat.lane].steps.get(n as usize)?.at_ms);
            station::action(
                &l,
                &mut canvas,
                prompt,
                controls,
                panel.press,
                game.tick(),
                length,
                Some(heat_button(&l)),
            );
            station::upcoming(
                &l,
                &mut canvas,
                r,
                definition,
                heat.lane,
                game.tick() * 50,
                controls,
            );
            if let Some(halves) = r.sauce_halves()
                && definition.lanes[heat.lane]
                    .steps
                    .iter()
                    .any(|v| v.beat == Beat::Brush)
            {
                l.list(
                    &mut canvas,
                    513.,
                    233.,
                    &format!("酱料  {:.1} 份", halves as f32 / 2.),
                );
            }
        }
    } else if let Some((lane, _, prompt)) = current(panel, game) {
        let status = room.and_then(|r| r.lane_progress(lane)).unwrap_or_default();
        if let Some(r) = room {
            case::mise(&l, &mut canvas, r);
        }
        l.list(
            &mut canvas,
            313.,
            199.,
            &format!(
                "{}    {}/{}",
                definition.lanes[lane].title, status.0, status.1
            ),
        );
        station::action(
            &l,
            &mut canvas,
            prompt,
            controls,
            panel.press,
            game.tick(),
            None,
            None,
        );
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
                if working { "代工中" } else { "代工暂停" },
                remaining as f64 / 1000.0
            ),
        );
    } else if panel.practice_menu && !active {
        case::lessons(&l, &mut canvas);
        for (i, technique) in Technique::ALL.into_iter().enumerate() {
            if technique == Technique::Cutting {
                for (j, style) in CutStyle::ALL.into_iter().enumerate() {
                    l.button(&mut canvas, l.cut_drill(j), style.label(), false);
                }
                let progress = player.unwrap().chef_progress();
                book::caption(
                    &mut canvas,
                    l.rect(450., 157., 182., 23.),
                    &format!(
                        "切配  {}  {}/3",
                        if progress.mastered(technique) {
                            "已学会"
                        } else {
                            "未学习"
                        },
                        progress.proficiency(technique)
                    ),
                    WHITE,
                    1.,
                    true,
                );
                continue;
            }
            let progress = player.map_or(0, |player| player.chef_progress().proficiency(technique));
            l.button(
                &mut canvas,
                l.rect(365.0, 195.0 + i as f32 * 45.0, 250.0, 34.0),
                &format!(
                    "{}　  {}  {progress}/{}",
                    technique.label(),
                    if player.is_some_and(|p| p.chef_progress().mastered(technique)) {
                        "已学会"
                    } else {
                        "未学习"
                    },
                    kitchen::Progress::PROFICIENCY_TARGET
                ),
                false,
            );
        }
    } else if let Some(job) = room.and_then(|r| r.job(selected.0)) {
        local::station(
            &l,
            &mut canvas,
            job,
            controls,
            game.tick(),
            panel.discard_job == Some(selected.0),
        );
    } else if active {
        let next = room.and_then(|r| {
            r.stations()
                .find(|(i, _, _)| r.prompt(*i).is_some_and(|p| !p.needs_other_lane))
        });
        if let Some((i, _, site)) = next {
            case::handoff(&l, &mut canvas, site, definition.lanes[i].title);
        } else {
            l.list(&mut canvas, 311., 208., "等待其他工位");
        }
    } else if room.is_some_and(|r| r.served().is_none() && r.waiting_servings() > 0) {
        l.list(&mut canvas, 311., 214., "补齐食材后可继续下一份");
    } else if room.is_none_or(|r| r.served().is_none()) {
        local::draw(&l, &mut canvas, game, panel, selected.0, selected.1);
    } else if let Some(food) = room.and_then(kitchen::Room::served) {
        case::served(&l, &mut canvas, food.item);
    }

    if panel.pinned
        && !busy
        && room.is_none_or(|room| room.served().is_none())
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
            let quality = Recipe::for_product(result.item)
                .filter(|r| r.definition().perfect_ms.is_some())
                .and_then(|_| result.kitchen_quality())
                .map_or("", |quality| quality.label());
            l.button(
                &mut canvas,
                l.rect(372.0, 325.0, 203.0, 31.0),
                &format!("取出{}　{quality}", name(result.item)),
                true,
            );
        } else if !active && room.waiting_servings() > 0 {
            l.button(
                &mut canvas,
                l.rect(311.0, 348.0, 207.0, 25.0),
                &format!("继续下一份（余 {} 份）", room.waiting_servings()),
                false,
            );
        }
        if busy && !room.in_use() {
            l.button(
                &mut canvas,
                l.rect(697.0, 30.0, 89.0, 24.0),
                if room.lesson().is_some() {
                    "结束练习"
                } else if challenge {
                    "放弃挑战"
                } else if room.waiting_servings() > 0 && room.replication().is_some() {
                    "停止后续"
                } else if room.replication().is_some() {
                    "停止代工"
                } else {
                    "收好备料"
                },
                false,
            );
        }
    }

    l.list(&mut canvas, 301.0, 429.0, "物品栏");
    use super::InventorySlot;
    let mut hovered = None;
    if let Some(player) = player {
        for (i, &stack) in player.inventory().slots().iter().enumerate() {
            l.stack(&mut canvas, l.bag(i), stack, false);
            if l.over(l.bag(i)) {
                hovered = stack.map(|item| (item, InventorySlot::Bag(i)));
            }
        }
    }
    let input_at = if panel.planning_challenge {
        panel.anchor
    } else {
        selected.0
    };
    if !active
        && !panel.practice_menu
        && room.is_none_or(|r| r.lesson().is_none())
        && player.is_some()
    {
        ports::draw(&l, &mut canvas, game, panel, &mut hovered);
        let hint = if panel.planning_challenge {
            "挑战备料 · 放齐一份并点选调料"
        } else if selected.1 == Item::KitchenPrepBoard {
            "点抽屉食材切配 · Shift 点背包直放"
        } else {
            "拖入对应格 · Shift 点背包直放"
        };
        book::caption(
            &mut canvas,
            l.rect(372., 423., 272., 20.),
            hint,
            INK,
            0.94,
            true,
        );
    }
    draw_spices(
        input_at,
        &l,
        &mut canvas,
        player.and_then(|player| player.chef_spice_rack(game.world(), panel.anchor)),
        room,
        (active || panel.pinned).then_some(definition),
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
            let tile = stock_tile(&l, area, y, i);
            l.stack(&mut canvas, tile, stack, false);
            if l.over(tile) {
                hovered = stack.map(|item| (item, InventorySlot::Container(i)));
            }
        }
    }

    if let Some(p) = player {
        for part in p.chef_preparations(game.world(), panel.anchor) {
            let r = stock_tile(&l, Area::Staging, 262., part.slot);
            case::part(
                &l,
                &mut canvas,
                r,
                part,
                panel.discard_part == Some(part),
                false,
            );
        }
    }
    if let (Some(player), Some(point)) = (player, cursor) {
        if let Some(rack) = player.chef_spice_rack(game.world(), panel.anchor) {
            for (i, slot) in rack.slots().iter().enumerate() {
                if l.over(spice_tile(&l, i))
                    && let Some(stack) = slot
                    && (!panel.spice_for_recipe
                        || (!active && !panel.pinned)
                        || spice_applies(definition, *stack))
                {
                    hovered = Some((*stack, InventorySlot::Container(i)));
                }
            }
        }
        if let Some((stack, slot)) = hovered {
            canvas.stack_tooltip(
                player,
                stack,
                point,
                details,
                l.s,
                (super::CraftingStation::Kitchen(panel.anchor), slot),
            );
        }
    }
    if !active {
        ports::drag(&l, &mut canvas, panel, game);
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

fn cut_slot(l: &Layout) -> Rect {
    l.rect(350., 214., 64., 64.)
}
fn cut_style_button(l: &Layout, index: usize) -> Rect {
    l.rect(510., 195. + index as f32 * 37., 119., 29.)
}
fn load_cut(l: &Layout) -> Rect {
    l.rect(505., 230., 132., 32.)
}
fn draw_cut_board(l: &Layout, c: &mut Canvas, board: BoardView, fluent: bool) {
    case::board(l, c, board);
    if let Some(piece) = board.piece {
        if board.ready {
            book::caption(
                c,
                l.rect(509., 209., 120., 24.),
                name(piece.item),
                INK,
                1.15,
                false,
            );
            l.list(
                c,
                509.,
                239.,
                &format!("已{}，点格取回", board.style.expect("finished cut").label()),
            );
            return;
        }
        for (index, style) in CutStyle::ALL.into_iter().enumerate() {
            l.button(
                c,
                cut_style_button(l, index),
                style.label(),
                board.style == Some(style),
            );
        }
        let matched = board.style == board.expected && board.style.is_some();
        if let Some(style) = board.expected {
            let hint = if matched { "6.5 秒" } else { "选择刀法" };
            book::caption(
                c,
                l.rect(319., 307., 307., 22.),
                &format!("{} · {}    {}", name(piece.item), style.label(), hint),
                INK,
                1.,
                false,
            );
        }
        if matched {
            l.button(
                c,
                l.cut_start(false),
                if fluent {
                    "熟练切配"
                } else {
                    "开始切配"
                },
                true,
            );
            if fluent {
                l.button(c, l.cut_start(true), "手动跟拍", false);
            } else if let Some(style) = board.expected {
                book::caption(
                    c,
                    l.rect(484., 337., 145., 30.),
                    match style {
                        CutStyle::Slice => "慢拍  ·  三刀",
                        CutStyle::Shred => "快拍  ·  四刀",
                        CutStyle::Dice => "双拍  ·  两组",
                    },
                    INK,
                    1.,
                    false,
                );
            }
        }
    } else if let Some(available) = board.available.map(|s| s.item).or(board.needed) {
        if board.available.is_none() {
            book::icon(c, cut_slot(l), available);
        }
        if board.blocked {
            l.list(c, 506., 232., "等待上一步完成");
        } else {
            l.button(c, load_cut(l), &format!("放入{}", name(available)), true);
        }
    } else {
        l.list(c, 506., 232., "切配已完成");
    }
}

fn heat_button(l: &Layout) -> Rect {
    l.rect(511., 253., 126., 32.)
}
fn draw_heat_station(
    l: &Layout,
    c: &mut Canvas,
    heat: &HeatView,
    prompt: Option<kitchen::Prompt>,
    lane: &kitchen::Lane,
    tick: u64,
) {
    let setting = match heat.heat {
        Some(Beat::HeatLow) => "小火",
        Some(Beat::HeatMedium) => "中火",
        Some(Beat::HeatHigh) => "大火",
        Some(Beat::Steam) => "蒸制",
        Some(Beat::Bake) => "烘烤",
        _ => "未开火",
    };
    book::caption(c, l.rect(514., 157., 116., 23.), setting, WHITE, 1., true);
    case::hearth(l, c, lane.site, heat, tick);
    if heat.waiting_for_load {
        if heat.available.is_empty() {
            let preview: Vec<_> = heat
                .required
                .iter()
                .map(|&item| Stack::new(item, 1))
                .collect();
            case::tray(l, c, &preview);
        } else {
            case::tray(l, c, &heat.available);
        }
        if heat.blocked || heat.required.is_empty() {
            l.list(
                c,
                512.,
                256.,
                if heat.blocked {
                    "先完成相关备料"
                } else {
                    "缺少这段用料"
                },
            );
        } else {
            l.button(c, heat_button(l), "放入食材", true);
        }
    } else if prompt.is_some() {
        book::caption(
            c,
            l.rect(511., 201., 128., 23.),
            lane.title,
            INK,
            1.04,
            false,
        );
    } else {
        l.list(c, 511., 214., "热加工完成");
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
    let at = panel.part.unwrap_or(panel.anchor);
    let room = game.survival()?.chef_room(panel.anchor)?;
    if let Some(job) = room.job(at) {
        return (job.current()?.beat == beat).then_some(Action::Work {
            at,
            action: kitchen::WorkAction::Perform(beat, Gesture::Key),
        });
    }
    if beat == Beat::Cut && room.is_cutting(at) {
        game.survival()?
            .chef_room(panel.anchor)?
            .board(at)?
            .rhythm?
            .next_ms()?;
        return Some(Action::Operate {
            lane: 0,
            at,
            beat,
            gesture: Gesture::Key,
            sub_tick_ms: 0,
        });
    }
    let (lane, at, prompt) = current(panel, game)?;
    if beat == Beat::Cut
        && game
            .survival()?
            .chef_room(panel.anchor)?
            .board(at)?
            .rhythm?
            .next_ms()
            .is_none()
    {
        return None;
    }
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
    let l = Layout::kitchen(size, panel.book);
    let hit =
        |rect| inside(rect, point) && panel.press.is_none_or(|(_, origin)| inside(rect, origin));
    if panel.book || panel.pinned {
        let def = definition_of(panel.recipe, panel.prepared);
        for row in 0..def.lanes.len() {
            if hit(book::note_row(&l, def, row, panel.book)) {
                return Some(Click::Action(Action::Mark {
                    recipe: panel.recipe,
                    prepared: panel.prepared,
                    row,
                }));
            }
        }
        if !panel.book && hit(l.rect(194., 95., 47., 21.)) {
            return Some(Click::Unpin);
        }
        if !panel.book && hit(l.rect(193., 378., 47., 19.)) {
            return Some(Click::Action(Action::EraseMarks {
                recipe: panel.recipe,
                prepared: panel.prepared,
            }));
        }
    }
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

    if hit(l.rect(848.0, 30.0, 25.0, 24.0)) {
        return Some(Click::Close);
    }
    let room = game
        .survival()
        .and_then(|player| player.chef_room(panel.anchor));
    let challenge = room.and_then(kitchen::Room::active_mode) == Some(Mode::Challenge);
    let busy = room.is_some_and(|r| {
        r.in_use() || r.recipe().is_some() || r.waiting_servings() > 0 || r.lesson().is_some()
    });
    if (!busy || challenge) && hit(l.rect(792.0, 30.0, 48.0, 24.0)) {
        return Some(if challenge || panel.planning_challenge {
            Click::ChallengePlan
        } else {
            Click::Bench
        });
    }
    if !busy && hit(l.rect(728.0, 30.0, 59.0, 24.0)) {
        return Some(Click::PracticeMenu);
    }
    if hit(if panel.pinned {
        l.rect(52.0, 512.0, 85.0, 23.0)
    } else {
        l.rect(603., 30., 84., 24.)
    }) {
        return Some(Click::OpenBook);
    }
    let active = room.is_some_and(|room| room.recipe().is_some());
    if panel.pinned && hit(l.rect(151.0, 512.0, 88.0, 23.0)) && !busy {
        return Some(Click::Action(Action::StageMissing {
            recipe: panel.recipe,
            use_prepared: panel.prepared,
            portions: if panel.planning_challenge {
                1
            } else {
                panel.portions
            },
        }));
    }

    let sites = kitchen_sites(panel, game);
    let start = visible_start(panel, &sites);
    if !active
        && !room.is_some_and(|r| r.occupied(panel.part.unwrap_or(panel.anchor)))
        && !panel.planning_challenge
        && !panel.practice_menu
        && room.is_none_or(|r| {
            r.served().is_none() && r.lesson().is_none() && r.waiting_servings() == 0
        })
    {
        let station = panel.part.unwrap_or(panel.anchor);
        let item = sites.iter().find(|s| s.0 == station)?.1;
        if let Some(action) = local::hit(local::choices(&l, game, panel, station, item), hit) {
            return Some(action);
        }
    }
    if start > 0 && hit(l.rect(827.0, 84.0, 20.0, 22.0)) {
        return Some(Click::TabScroll(start - 1));
    }
    if start + TAB_COUNT < sites.len() && hit(l.rect(850.0, 84.0, 20.0, 22.0)) {
        return Some(Click::TabScroll(start + 1));
    }
    for (i, &(at, _, _)) in sites.iter().skip(start).take(TAB_COUNT).enumerate() {
        if hit(l.tab(i)) {
            return Some(Click::Site(at));
        }
    }

    let input_at = if panel.planning_challenge {
        panel.anchor
    } else {
        panel.part.unwrap_or(panel.anchor)
    };
    let manual = !active && !panel.practice_menu && room.is_none_or(|r| r.lesson().is_none());
    let board =
        manual && kitchen::Fixture::at(game.world(), input_at) == Some(kitchen::Fixture::Board);
    if manual && let Some(click) = ports::interact(&l, game, panel, point) {
        return Some(click);
    }
    if active && room.and_then(kitchen::Room::active_mode) == Some(Mode::Challenge) {
        // The timed order owns its ingredients. Bag, racks and drawer are outside it.
        if (0..BAG_SIZE).any(|i| hit(l.bag(i))) || hit(l.rect(665., 142., 222., 469.)) {
            return None;
        }
    }

    if let Some(rack) = game
        .survival()
        .and_then(|player| player.chef_spice_rack(game.world(), panel.anchor))
    {
        if (active || panel.pinned) && hit(spice_filter(&l)) {
            return Some(Click::SpiceFilter);
        }
        let definition = room
            .and_then(kitchen::Room::recipe)
            .map(|r| definition_of(r, room.unwrap().uses_prepared()))
            .or_else(|| {
                panel
                    .pinned
                    .then(|| definition_of(panel.recipe, panel.prepared))
            });
        if !active || room.and_then(kitchen::Room::active_mode) == Some(Mode::Daily) {
            for (slot, &stack) in rack.slots().iter().enumerate() {
                if stack.is_some_and(|stack| {
                    !panel.spice_for_recipe || definition.is_none_or(|d| spice_applies(d, stack))
                }) && hit(spice_tile(&l, slot))
                {
                    if !manual {
                        return None;
                    }
                    if board && stack.is_some_and(|s| s.item == Item::Ginger) {
                        return Some(Click::Action(Action::Board {
                            at: input_at,
                            source: kitchen::BoardSource::Ginger(slot),
                        }));
                    }
                    return Some(Click::Action(Action::ChooseSeasoning {
                        at: input_at,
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
                if area == Area::Staging
                    && let Some(part) = game
                        .survival()?
                        .chef_preparations(game.world(), panel.anchor)
                        .into_iter()
                        .find(|p| p.slot == slot)
                {
                    if quick && panel.discard_part != Some(part) {
                        return Some(Click::ConfirmDiscard(part));
                    }
                    if quick {
                        return Some(Click::Action(Action::ClearPreparation { slot }));
                    }
                    if !manual {
                        return None;
                    }
                    if board && part.state == kitchen::PreparationState::PoachedChicken {
                        return Some(Click::Action(Action::Board {
                            at: input_at,
                            source: kitchen::BoardSource::Chicken(slot),
                        }));
                    }
                    return Some(Click::Action(ports::feed(
                        panel,
                        input_at,
                        kitchen::Source::Portion(slot),
                    )));
                }
                if quick || !manual {
                    return Some(Click::Action(Action::Take { area, slot }));
                }
                if board
                    && area == Area::Staging
                    && staging
                        .get(slot)?
                        .is_some_and(|s| kitchen::can_cut_raw(s.item))
                {
                    return Some(Click::Action(Action::Board {
                        at: input_at,
                        source: kitchen::BoardSource::Drawer(slot),
                    }));
                }
                let source = if area == Area::Vessels {
                    kitchen::Source::Vessels(slot)
                } else {
                    kitchen::Source::Drawer(slot)
                };
                return Some(Click::Action(ports::feed(panel, input_at, source)));
            }
        }
    }
    for bag_slot in 0..BAG_SIZE {
        if hit(l.bag(bag_slot)) {
            if manual && quick {
                if board
                    && game.survival()?.inventory().slots()[bag_slot]
                        .is_some_and(|s| kitchen::can_cut_raw(s.item))
                {
                    return Some(Click::Action(Action::Board {
                        at: input_at,
                        source: kitchen::BoardSource::Bag(bag_slot),
                    }));
                }
                return Some(Click::Action(ports::feed(
                    panel,
                    input_at,
                    kitchen::Source::Bag(bag_slot),
                )));
            }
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
            && (hit(l.rect(426., 210., 92., 90.)) || hit(l.rect(372.0, 325.0, 203.0, 31.0)))
        {
            return Some(Click::Action(Action::Collect));
        }
        if !active
            && room.served().is_none()
            && room.waiting_servings() > 0
            && hit(l.rect(311.0, 348.0, 207.0, 25.0))
        {
            return Some(Click::Action(Action::ResumeBatch));
        }
        if (active || room.lesson().is_some() || room.waiting_servings() > 0)
            && hit(l.rect(697.0, 30.0, 89.0, 24.0))
        {
            return Some(Click::Action(Action::Cancel));
        }
    }

    if !busy {
        if panel.practice_menu {
            for (j, style) in CutStyle::ALL.into_iter().enumerate() {
                if hit(l.cut_drill(j)) {
                    return Some(Click::Action(Action::PracticeCut(style)));
                }
            }
            for (i, technique) in Technique::ALL.into_iter().enumerate() {
                if i != 0 && hit(l.rect(365.0, 195.0 + i as f32 * 45.0, 250.0, 34.0)) {
                    return Some(Click::Action(Action::BeginPractice(technique)));
                }
            }
        } else if panel.pinned && room.is_none_or(|room| room.served().is_none()) {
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
                    if mode == Mode::Replica && panel.portions > 1 {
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
    if room.and_then(kitchen::Room::replication).is_some() {
        return None;
    }
    let at = panel.part.unwrap_or(panel.anchor);
    if let Some(job) = room.and_then(|r| r.job(at)) {
        use kitchen::WorkAction;
        let act = |action| Some(Click::Action(Action::Work { at, action }));
        if job.serving().is_none() && hit(local::remove(&l)) {
            if panel.discard_job == Some(at) {
                return act(WorkAction::Discard);
            }
            return Some(Click::ConfirmJob(at));
        }
        if job.ready() {
            for (i, next) in job.continuations().enumerate() {
                if hit(local::continuing(&l, i)) {
                    return act(WorkAction::Continue(next));
                }
            }
            if hit(local::outlet(&l))
                || job.serving().is_some() && hit(l.rect(426., 210., 92., 90.))
            {
                return act(WorkAction::Collect);
            }
            return None;
        }
        let beat = job.current()?.beat;
        if beat == Beat::Arrange {
            let [x, y, w, h] = l.gesture();
            if !hit(l.gesture()) {
                return None;
            }
            let offset = (point.x as f32 - x) / w;
            let zone = if offset < 0.35 {
                0
            } else if offset < 0.65 {
                1
            } else {
                2
            };
            return act(WorkAction::Perform(
                beat,
                Gesture::Drop {
                    zone,
                    point: [
                        (offset * 1000.) as u16,
                        ((point.y as f32 - y) / h * 1000.) as u16,
                    ],
                },
            ));
        }
        if hit(if job.process().rule().hot() {
            heat_button(&l)
        } else {
            station::key_area(&l)
        }) {
            return act(WorkAction::Perform(beat, Gesture::Key));
        }
        return None;
    }
    if active
        && current(panel, game).is_none()
        && hit(case::input(&l))
        && let Some(r) = room
        && r.board(at).is_none()
        && r.heat(at).is_none()
        && let Some((_, next, _)) = r
            .stations()
            .find(|(i, _, _)| r.prompt(*i).is_some_and(|p| !p.needs_other_lane))
    {
        return Some(Click::Site(next));
    }
    if room.and_then(kitchen::Room::cut_lesson).is_some() {
        return hit(l.cut_hit()).then(|| {
            Click::Action(Action::Practice {
                beat: Beat::Cut,
                gesture: Gesture::Key,
                sub_tick_ms: 0,
            })
        });
    }
    if room.and_then(kitchen::Room::lesson).is_none()
        && let Some(board) = room.and_then(|room| room.board(at))
    {
        let lane = board.lane;
        if let Some(clock) = board.rhythm {
            return (clock.next_ms().is_some() && hit(l.cut_hit())).then_some(Click::Action(
                Action::Operate {
                    at,
                    lane,
                    beat: Beat::Cut,
                    gesture: Gesture::Key,
                    sub_tick_ms: 0,
                },
            ));
        }
        if board.piece.is_some() && hit(cut_slot(&l)) {
            return Some(Click::Action(Action::TakeCut { at, lane }));
        }
        if board.piece.is_none() {
            return (!board.blocked
                && (board.available.is_some() || board.needed.is_some())
                && (hit(cut_slot(&l)) || hit(load_cut(&l))))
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
        let fluent = !challenge && game.survival()?.chef_progress().fluent(Technique::Cutting);
        return (hit(l.cut_start(false)) || fluent && hit(l.cut_start(true))).then_some(
            Click::Action(Action::StartCut {
                at,
                lane,
                assisted: fluent && hit(l.cut_start(false)),
            }),
        );
    }
    if let Some(heat) = room.and_then(|room| room.heat(at))
        && heat.waiting_for_load
    {
        return (!heat.blocked && !heat.required.is_empty() && hit(heat_button(&l))).then_some(
            Click::Action(Action::LoadHeat {
                at,
                lane: heat.lane,
            }),
        );
    }
    let beat = room
        .and_then(kitchen::Room::lesson)
        .map(|(_, p)| p.beat)
        .or_else(|| current(panel, game).map(|(_, _, p)| p.beat))?;
    let action = match beat {
        Beat::Cut => return None,
        Beat::Press | Beat::Arrange => l.gesture(),
        _ if room.is_some_and(|r| r.lesson().is_none() && r.heat(at).is_some()) => heat_button(&l),
        _ => station::key_area(&l),
    };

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
    pub press: Option<PhysicalPosition<f64>>,
}

#[derive(Clone, Copy)]
pub(crate) enum PrepClick {
    Close,
    Table,
    Pick(usize),
    ReturnPart(usize),
    Run(kitchen::PrepAction),
}

impl PrepPanel {
    fn supply(l: &Layout, i: usize) -> Rect {
        l.tile(859., 208., if i < 9 { i + 27 } else { i - 9 }, 4)
    }
    fn recipes(self) -> Vec<kitchen::PrepRecipe> {
        let mut rows: Vec<_> = kitchen::PrepRecipe::for_station(self.fixture).collect();
        if self.fixture == kitchen::Fixture::Rolling {
            rows.sort_by_key(|r| *r != kitchen::PrepRecipe::HandmadeNoodles);
        }
        rows
    }

    pub fn draw(
        self,
        size: (u32, u32),
        game: &Game,
        notice: Option<&str>,
        cursor: Option<PhysicalPosition<f64>>,
        details: bool,
    ) -> Vec<HudVertex> {
        let mut l = Layout::new(size);
        l.cursor = cursor;
        let mut hovered = None;
        let mut canvas = Canvas {
            size: [size.0 as f32, size.1 as f32],
            scale: l.s * 1.15,
            vertices: Vec::new(),
        };
        case::prep(&l, &mut canvas, self.fixture.item());
        if let Some(player) = game.survival() {
            for (i, &item) in player.inventory().slots().iter().enumerate() {
                let r = Self::supply(&l, i);
                l.stack(&mut canvas, r, item, false);
                if l.over(r) {
                    hovered = item.map(|s| (s, super::InventorySlot::Bag(i)));
                }
            }
            let slots = player.chef_inputs(self.at);
            ports::draw_prep(&l, &mut canvas, self, &slots, &mut hovered);
            book::caption(
                &mut canvas,
                l.rect(226., 500., 552., 29.),
                "点选背包材料或拖入对应格 · 点击已放材料取回",
                INK,
                1.,
                false,
            );
        }
        book::caption(
            &mut canvas,
            l.rect(269., 85., 380., 27.),
            self.fixture.label(),
            WHITE,
            1.2,
            false,
        );
        l.button(&mut canvas, l.rect(792.0, 84.0, 30.0, 27.0), "×", false);
        if self.owner.is_some() {
            l.button(
                &mut canvas,
                l.rect(672.0, 84.0, 107.0, 27.0),
                "返回厨台",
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
            book::icon(&mut canvas, l.rect(x, 125., 34., 34.), recipe.product());
            book::caption(
                &mut canvas,
                l.rect(x + 41., 126., 230., 30.),
                name(recipe.product()),
                INK,
                1.2,
                false,
            );
            l.list(
                &mut canvas,
                x,
                336.0,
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
        if self.fixture == kitchen::Fixture::Rolling && self.selected == 0 {
            let roll = game.survival().and_then(|p| p.rolling_board(self.at));
            let (ready, waiting) = roll.map_or((0, 0), |v| (v.sheets, v.waiting));
            let [bx, by, bw, bh] = l.rect(219., 409., 601., 74.);
            canvas.rect(bx, by, bw, bh, PAPER);
            book::icon(&mut canvas, l.rect(227., 412., 31., 29.), Item::DirectDough);
            l.list(
                &mut canvas,
                266.,
                420.,
                &format!("直接面团    待擀 {waiting}    面皮 {ready}"),
            );
            for (i, (title, _)) in self.roller_commands(game).iter().enumerate() {
                l.button(
                    &mut canvas,
                    l.rect(226. + i as f32 * 146., 446., 138., 27.),
                    title,
                    i == 0,
                );
            }
        }
        if let Some(notice) = notice {
            book::caption(
                &mut canvas,
                l.rect(224., 612., 590., 24.),
                notice,
                WHITE,
                1.,
                false,
            );
        }
        for (index, label) in ["开始加工", "取一份", "取整批", "继续醇化", "收回本批"]
            .into_iter()
            .enumerate()
        {
            if !self.action_visible(game, index) {
                continue;
            }
            l.button(
                &mut canvas,
                l.rect(224.0 + index as f32 * 118.0, 549.0, 111.0, 28.0),
                label,
                false,
            );
        }
        if let (Some(p), Some((item, slot)), Some(point)) = (game.survival(), hovered, cursor) {
            canvas.stack_tooltip(
                p,
                item,
                point,
                details,
                l.s,
                (
                    super::CraftingStation::Kitchen(self.owner.unwrap_or(self.at)),
                    slot,
                ),
            );
        }
        if let Some(origin) = self.press
            && let Some(cursor) = cursor
            && let Some(player) = game.survival()
            && let Some(i) = (0..BAG_SIZE).find(|&i| inside(Self::supply(&l, i), origin))
            && let Some(s) = player.inventory().slots()[i]
        {
            book::icon(
                &mut canvas,
                l.rect(
                    (cursor.x as f32 - l.x) / l.s - 14.,
                    (cursor.y as f32 - l.y) / l.s - 14.,
                    30.,
                    30.,
                ),
                s.item,
            );
        }
        canvas.vertices
    }

    fn roller_commands(self, game: &Game) -> Vec<(&'static str, kitchen::PrepAction)> {
        use kitchen::PrepAction::*;
        if self.fixture != kitchen::Fixture::Rolling || self.selected != 0 {
            return vec![];
        }
        let Some(player) = game.survival() else {
            return vec![];
        };
        let work = player.rolling_board(self.at);
        let mut opts = Vec::new();
        if work.is_none_or(|v| v.waiting == 0) && player.chef_preparation(self.at).is_none() {
            opts.push(("擀一份", Roll { all: false }));
            opts.push(("整批擀皮", Roll { all: true }));
            if work.is_some_and(|v| v.sheets > 0)
                || player.chef_inputs(self.at).iter().any(|v| {
                    v.portion
                        .is_some_and(|p| p.state == kitchen::PreparationState::Sheet)
                })
            {
                opts.push(("切面条", CutNoodles));
            }
        }
        if self.owner.is_some() && work.is_some_and(|v| v.sheets > 0) {
            opts.push(("存入抽屉", StoreSheets));
        }
        opts
    }
    fn action_visible(self, game: &Game, index: usize) -> bool {
        let batch = game.survival().and_then(|p| p.chef_preparation(self.at));
        match index {
            0 => {
                batch.is_none()
                    && game
                        .survival()
                        .and_then(|p| p.rolling_board(self.at))
                        .is_none_or(|r| r.waiting == 0)
            }
            1 | 2 => batch.is_some_and(|b| b.ready),
            3 => batch.is_some_and(|b| b.ready && b.recipe == kitchen::PrepRecipe::LightVinegar),
            _ => batch.is_some(),
        }
    }
    pub fn click(
        self,
        size: (u32, u32),
        point: PhysicalPosition<f64>,
        game: &Game,
        quick: bool,
    ) -> Option<PrepClick> {
        let l = Layout::new(size);
        let slots = game.survival()?.chef_inputs(self.at);
        let cells = ports::prep_cells(&l, self, &slots);
        let from = self.press.unwrap_or(point);
        for i in 0..BAG_SIZE {
            let tile = Self::supply(&l, i);
            if inside(tile, from) {
                let stack = game.survival()?.inventory().slots()[i]?;
                let form = kitchen::Inlet::Prep(*self.recipes().get(self.selected)?);
                let view = kitchen::SlotView {
                    stack,
                    portion: None,
                };
                if cells.iter().any(|v| {
                    (inside(tile, point) || inside(v.rect, point))
                        && form.accepts(&slots, &v.port, &view)
                }) {
                    return Some(PrepClick::Run(kitchen::PrepAction::Put {
                        recipe: *self.recipes().get(self.selected)?,
                        bag_slot: i,
                        all: quick,
                    }));
                }
                return None;
            }
        }
        for v in cells {
            if inside(v.rect, point) && inside(v.rect, from) {
                let slot = v.port.source?;
                if slots[slot].portion.is_some() {
                    return Some(PrepClick::ReturnPart(slot));
                }
                return Some(PrepClick::Run(kitchen::PrepAction::Take(slot)));
            }
        }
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
        for (i, (_, operation)) in self.roller_commands(game).into_iter().enumerate() {
            if inside(l.rect(226. + i as f32 * 146., 446., 138., 27.), point) {
                return Some(PrepClick::Run(operation));
            }
        }
        for index in 0..5 {
            if self.action_visible(game, index)
                && inside(
                    l.rect(224.0 + index as f32 * 118.0, 549.0, 111.0, 28.0),
                    point,
                )
            {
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
