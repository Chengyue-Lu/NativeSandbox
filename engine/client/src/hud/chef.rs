use std::time::Instant;

use engine_core::{
    BlockPosition, Game,
    content::{BAG_SIZE, Item, Stack},
    kitchen::{
        self, Action, Area, Beat, BoardView, CutStyle, Gesture, HeatView, Mode, Recipe, Technique,
    },
};
use winit::{dpi::PhysicalPosition, event::MouseButton};

use super::{Canvas, HudVertex, inside};
use crate::bindings::{Bindings, Control};

#[path = "chef_book.rs"]
mod book;
#[path = "chef_case.rs"]
mod case;
#[path = "chef_dining.rs"]
mod dining;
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

/// A release may only finish a gesture started in this particular panel.
/// The use button that opened the panel belongs to the world.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Press {
    button: MouseButton,
    when: Instant,
    origin: PhysicalPosition<f64>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Panel {
    pub anchor: BlockPosition,
    pub solo: bool,
    pub dining: bool,
    pub chapter: book::Chapter,
    pub entry: usize,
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
    pub ingredient_pin: Option<usize>,
    pub discard_job: Option<BlockPosition>,
    pub discard_part: Option<kitchen::PreparationView>,
    pub practice_menu: bool,
    pub spice_for_recipe: bool,
    pub recipe_page: usize,
    pub tab_scroll: Option<usize>,
    pub drawer_page: usize,
    press: Option<Press>,
}

impl Panel {
    pub fn pointer_down(&mut self, button: MouseButton, origin: PhysicalPosition<f64>) {
        self.press = Some(Press {
            button,
            origin,
            when: Instant::now(),
        });
    }
    pub fn pointer_up(&mut self, button: MouseButton) -> Option<Press> {
        self.press.take_if(|p| p.button == button)
    }
    pub fn cancel_pointer(&mut self) {
        self.press = None;
    }
    fn held(&self) -> Option<(Instant, PhysicalPosition<f64>)> {
        self.press.map(|p| (p.when, p.origin))
    }

    pub fn return_from_book(&mut self) -> bool {
        let Some((recipe, prepared, portions)) = self.book_return.take() else {
            return false;
        };
        self.book = false;
        self.ingredient_pin = None;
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

    pub fn open_chapter(&mut self, ch: book::Chapter) {
        self.chapter = ch;
        self.recipe_page = 0;
        self.entry = 0;
        self.ingredient_scroll = 0;
        self.ingredient_pin = None;
        if ch.dishes()
            && !matching(ch, "").any(|r| r == self.recipe)
            && let Some(r) = matching(ch, "").next()
        {
            self.recipe = r;
            self.prepared = false;
            self.portions = 1;
        }
    }
    pub fn new(anchor: BlockPosition, part: Option<BlockPosition>) -> Self {
        Self {
            anchor,
            solo: false,
            dining: false,
            chapter: book::Chapter::Intro,
            entry: 0,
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
            ingredient_pin: None,
            discard_job: None,
            discard_part: None,
            practice_menu: false,
            spice_for_recipe: false,
            recipe_page: 0,
            tab_scroll: None,
            drawer_page: 0,
            press: None,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Click {
    Dining(kitchen::DiningAction),
    DiningTab(usize),
    Recipe(Recipe),
    Ingredient(usize),
    Site(BlockPosition),
    TabScroll(usize),
    RecipePage(usize),
    Chapter(book::Chapter),
    Entry(usize),
    OpenBook,
    PracticeMenu,
    Unpin,
    WorkPage(usize),
    Prep(BlockPosition, kitchen::PrepAction),
    ConfirmDiscard(kitchen::PreparationView),
    ConfirmJob(BlockPosition),
    SpiceFilter,
    DrawerPage(usize),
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

    fn for_panel(size: (u32, u32), solo: bool, book: bool) -> Self {
        let mut layout = Self::kitchen(size, book);
        if solo && !book {
            layout.y -= 52. * layout.s;
        }
        layout
    }
    fn practice(&self, solo: bool) -> Rect {
        if solo {
            self.rect(545., 157., 63., 23.)
        } else {
            self.rect(728., 30., 59., 24.)
        }
    }
    fn close(&self, solo: bool) -> Rect {
        if solo {
            self.rect(622., 157., 26., 23.)
        } else {
            self.rect(848., 30., 25., 24.)
        }
    }
    // Keep the same input and action anchors before and after adding ingredients.
    fn choice(&self, y: f32, height: f32) -> Rect {
        self.rect(532., y, 104., height)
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
        self.choice(265., 30.)
    }
    fn cut_start(&self, alternate: bool) -> Rect {
        self.rect(if alternate { 532. } else { 359. }, 343., 104., 30.)
    }
    fn cut_drill(&self, i: usize) -> Rect {
        self.choice(195. + i as f32 * 37., 30.)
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

pub(super) fn drawer_portion(canvas: &mut Canvas, rect: Rect, part: kitchen::PreparationView) {
    let layout = Layout {
        x: 0.,
        y: 0.,
        s: canvas.scale,
        cursor: None,
    };
    case::part(&layout, canvas, rect, part, false);
}
fn name(item: Item) -> &'static str {
    crate::catalog_data::chinese_name(item).unwrap_or_else(|| item.label())
}

fn matching(chapter: book::Chapter, filter: &str) -> impl Iterator<Item = Recipe> + '_ {
    Recipe::ALL.iter().copied().filter(move |recipe| {
        if (chapter == book::Chapter::Advanced) != recipe.definition().perfect_ms.is_some() {
            return false;
        }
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
                .filter_map(|n| n.origin_label())
                .any(includes)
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

/// The two main rows stay put. Only the four extension rows scroll.
/// Visible row indices are never used as inventory addresses.
#[derive(Clone, Copy)]
struct DrawerPage {
    page: usize,
    pages: usize,
    extra: usize,
    dishes: bool,
}
impl DrawerPage {
    fn new(total: usize, requested: usize, dishes: bool) -> Self {
        let rows = total.saturating_sub(10) / 5;
        let pages = rows.div_ceil(4).max(1);
        let page = requested.min(pages - 1);
        Self {
            page,
            pages,
            extra: (rows - page * 4).min(4),
            dishes,
        }
    }
    fn end(self) -> f32 {
        if self.extra == 0 {
            368.
        } else {
            391. + self.extra as f32 * 35.
        }
    }
    fn tile(self, l: &Layout, area: Area, index: usize) -> Option<Rect> {
        match area {
            Area::Staging if index < 10 => Some(l.tile(681., 285., index, 5)),
            Area::Staging => {
                let visible = index.checked_sub(10 + 20 * self.page)?;
                (visible < self.extra * 5).then(|| l.tile(681., 377., visible, 5))
            }
            Area::Vessels if self.dishes && index < 5 => {
                Some(l.tile(681., self.end() + 37., index, 5))
            }
            _ => None,
        }
    }
    fn visible(self) -> impl Iterator<Item = (Area, usize)> {
        let base = 10 + self.page * 20;
        (0..10)
            .chain(base..base + self.extra * 5)
            .map(|i| (Area::Staging, i))
            .chain((0..if self.dishes { 5 } else { 0 }).map(|i| (Area::Vessels, i)))
    }
    fn arrows(self, l: &Layout) -> impl Iterator<Item = (Rect, usize, &'static str)> {
        [
            (l.rect(824., 356., 21., 19.), self.page.checked_sub(1), "‹"),
            (
                l.rect(848., 356., 21., 19.),
                (self.page + 1 < self.pages).then_some(self.page + 1),
                "›",
            ),
        ]
        .into_iter()
        .filter_map(|(r, p, t)| Some((r, p?, t)))
    }
}
fn claim_returns(l: &Layout) -> Rect {
    l.rect(537., 424., 104., 20.)
}

fn spice_tile(l: &Layout, slot: usize) -> Rect {
    l.tile(681.0, 174.0, slot, 5)
}

fn spice_filter(l: &Layout) -> Rect {
    l.rect(818.0, 154.0, 49.0, 18.0)
}

fn spice_applies(definition: kitchen::Definition, stack: Stack) -> bool {
    definition.needs.iter().any(|need| {
        need.measure == kitchen::Measure::Seasoning
            && need
                .options
                .contains(&engine_core::glass::flavor(stack.item))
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
    let Some(rack) = rack else { return };
    l.list(canvas, 684., 157., "调料架");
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
        let mut icon_stack = stack;
        icon_stack.count = 1;
        canvas.stack(icon, icon_stack);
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

fn staging_slots(game: &Game, anchor: BlockPosition) -> Vec<Option<Stack>> {
    game.survival().map_or_else(Vec::new, |player| {
        player.chef_staging_slots(game.world(), anchor)
    })
}

/// The active physical tool determines both what is drawn and what can be clicked.
fn practice_at(panel: Panel, game: &Game) -> Option<Technique> {
    let player = game.survival()?;
    let at = panel.part.unwrap_or(panel.anchor);
    if panel.planning_challenge
        || player.chef_preparation(at).is_some()
        || player.rolling_board(at).is_some_and(|r| r.waiting > 0)
        || player
            .chef_room(panel.anchor)
            .is_some_and(|r| r.served().is_some() || r.cursor().is_some())
    {
        return None;
    }
    player
        .chef_connection(game.world(), panel.anchor)
        .practice_at(at)
}
fn practice_options(
    technique: Technique,
) -> impl Iterator<Item = (Option<CutStyle>, &'static str)> {
    let cuts = technique == Technique::Cutting;
    CutStyle::ALL
        .into_iter()
        .filter(move |_| cuts)
        .map(|style| (Some(style), style.label()))
        .chain((!cuts).then_some((None, technique.label())))
}
fn stop_button(l: &Layout, solo: bool) -> Rect {
    if solo {
        l.practice(true)
    } else {
        l.rect(697., 30., 89., 24.)
    }
}

fn kitchen_sites(panel: Panel, game: &Game) -> Vec<(BlockPosition, Item, &'static str)> {
    let mut sites = if panel.solo {
        Vec::new()
    } else {
        vec![(panel.anchor, Item::KitchenTable, "厨台")]
    };
    if let Some(player) = game.survival() {
        let view = player.chef_connection(game.world(), panel.anchor);
        if view.owner() == Some(panel.anchor) {
            sites.extend(view.devices.into_iter().map(|device| {
                let title = match device.fixture {
                    kitchen::Fixture::Board => "切配板",
                    kitchen::Fixture::Oven => "烤炉",
                    kitchen::Fixture::Stew if device.steamer => "蒸锅",
                    kitchen::Fixture::Stew => "煮锅",
                    kitchen::Fixture::Grill => match device.grill {
                        Some(kitchen::GrillMount::Pan) => "煎盘",
                        Some(kitchen::GrillMount::Skewers) => "串架",
                        _ => "空灶",
                    },
                    kitchen::Fixture::Bowl => "和面盆",
                    kitchen::Fixture::Rolling => "揉面板",
                    fixture => fixture.label(),
                };
                (device.at, device.fixture.item(), title)
            }));
        }
    }
    if sites.is_empty() {
        sites.push((panel.anchor, Item::KitchenCounter, "工位已移除"));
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

const INGREDIENT_WINDOW: usize = 9;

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
    let l = Layout::for_panel(size, panel.solo, panel.book);
    if panel.book && inside(l.rect(171.0, 103.0, 221.0, 446.0), point) {
        let last_page =
            book::entry_count(panel.chapter, filter).saturating_sub(1) / RECIPES_PER_PAGE;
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
    } else if !panel.book && !panel.solo && inside(l.rect(665., 349., 222., 182.), point) {
        let page = DrawerPage::new(
            staging_slots(game, panel.anchor).len(),
            panel.drawer_page,
            false,
        );
        panel.drawer_page = page.page.saturating_add_signed(delta).min(page.pages - 1);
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
        .min(matching(panel.chapter, filter).count().saturating_sub(1) / RECIPES_PER_PAGE)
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
    let mut l = Layout::for_panel(size, panel.solo, panel.book);
    l.cursor = cursor;
    let mut canvas = Canvas {
        size: [size.0 as f32, size.1 as f32],
        scale: l.s * 1.1,
        vertices: Vec::new(),
    };
    if panel.dining {
        dining::draw(&l, &mut canvas, panel, game, notice);
        return canvas.vertices;
    }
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
    let dishes = player.and_then(|p| p.chef_vessel_rack(game.world(), panel.anchor));
    let page = DrawerPage::new(staging.len(), panel.drawer_page, dishes.is_some());
    let sites = kitchen_sites(panel, game);
    let selected_at = panel.part.unwrap_or(panel.anchor);
    let selected = sites
        .iter()
        .find(|site| site.0 == selected_at)
        .unwrap_or(&sites[0]);

    let spice_rack = player.and_then(|p| p.chef_spice_rack(game.world(), panel.anchor));
    let notice = notice.filter(|text| {
        !matches!(
            *text,
            "已放入工位"
                | "已取回材料"
                | "食材已放入工位"
                | "食材已放到切配板"
                | "切配开始"
                | "切片"
                | "切丝"
                | "切丁"
                | "备料已开始"
                | "完成一步"
                | "开始擀皮"
                | "已选用调料，随对应工序投入"
                | "备料已留在本厨房"
                | "切配件已收好"
        )
    });
    case::casework(
        &l,
        &mut canvas,
        page,
        notice,
        panel.solo,
        spice_rack.is_some(),
    );
    if !panel.solo {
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
            book::icon(&mut canvas, l.rect(310., 23., 34., 34.), sites[0].1);
            book::caption(
                &mut canvas,
                l.rect(353., 24., 216., 33.),
                "厨房",
                [0.97, 0.887, 0.682, 1.],
                1.4,
                false,
            );
        }
    }
    let busy = room
        .is_some_and(|r| r.in_use() || active || r.waiting_servings() > 0 || r.lesson().is_some());
    let practice = practice_at(panel, game);
    if !busy && practice.is_some() {
        l.button(
            &mut canvas,
            l.practice(panel.solo),
            if panel.practice_menu {
                "返回"
            } else {
                "练习"
            },
            panel.practice_menu,
        );
    }
    let challenge = room.and_then(kitchen::Room::active_mode) == Some(Mode::Challenge);
    if !panel.solo && !panel.practice_menu && (!busy || challenge) {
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
    l.button(&mut canvas, l.close(panel.solo), "×", false);

    let start = visible_start(panel, &sites);
    if !panel.solo {
        case::rail(&l, &mut canvas, sites.len());
        for (index, &(position, item, title)) in
            sites.iter().skip(start).take(TAB_COUNT).enumerate()
        {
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
    }
    if panel.pinned {
        if let Some(player) = player {
            let mut page = panel;
            if panel.planning_challenge || challenge {
                page.portions = 1;
                page.planning_challenge = true;
            }
            let need = page
                .planning_challenge
                .then(|| player.chef_cold_sites(game.world(), page.anchor, page.recipe))
                .flatten();
            draw_recipe_leaf(&l, &mut canvas, page, player.chef_progress(), busy, need);
        }
    } else if !panel.solo {
        l.button(&mut canvas, l.rect(603., 30., 84., 24.), "查看食谱", false);
    }
    case::title(
        &l,
        &mut canvas,
        if panel.planning_challenge {
            "挑战安排"
        } else if panel.practice_menu && practice.is_some() {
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
            None,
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
            panel.held(),
            game.tick(),
            None,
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
                board.piece.map(|s| s.item),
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
                l.rect(463., 157., 144., 23.),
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
        if let (Some(r), Some(prompt)) = (room, prompt) {
            let length = r
                .lane_progress(heat.lane)
                .and_then(|(n, _)| definition.lanes[heat.lane].steps.get(n as usize)?.at_ms);
            station::heat_clock(&l, &mut canvas, prompt, game.tick() * 50, length);
            if !heat.waiting_for_load {
                station::action(
                    &l,
                    &mut canvas,
                    prompt,
                    controls,
                    panel.held(),
                    game.tick(),
                    None,
                    Some(heat_button(&l)),
                    r.lane_progress(heat.lane)
                        .and_then(|(n, _)| lane.steps.get(n as usize)?.action)
                        .or(match (definition.product, prompt.beat) {
                            (Item::EightTreasureCongee, Beat::Add) => Some("下两种果干"),
                            (Item::EightTreasureCongee, Beat::Mix) => Some("搅糖"),
                            (Item::SweetSourRibs, Beat::HeatLow) => Some("合汁转小火"),
                            (Item::PanFriedBuns, Beat::Add) => Some("加水盖焖"),
                            (Item::PanFriedBuns, Beat::HeatMedium) => Some("开盖转中火"),
                            _ => None,
                        }),
                );
            }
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
        book::caption(
            &mut canvas,
            l.rect(311., 191., 190., 27.),
            &format!(
                "{}  {}/{}",
                definition.lanes[lane].title, status.0, status.1
            ),
            INK,
            1.,
            false,
        );
        let options = room
            .and_then(|r| r.recipe())
            .and_then(Recipe::mixing_options)
            .filter(|_| prompt.beat == Beat::Mix);
        if let Some((_, all)) = options
            && !prompt.needs_other_lane
        {
            l.button(&mut canvas, portion_button(&l, true), all, false);
        }
        let wait = room
            .and_then(|r| r.ready_at(lane))
            .unwrap_or(0)
            .saturating_sub(game.tick() * 50);
        if wait > 0 && !prompt.needs_other_lane {
            book::caption(
                &mut canvas,
                l.rect(308., 250., 320., 30.),
                &format!("静置定形  {:.1} 秒", wait as f32 / 1000.),
                INK,
                1.2,
                true,
            );
        } else {
            station::action(
                &l,
                &mut canvas,
                prompt,
                controls,
                panel.held(),
                game.tick(),
                None,
                options.map(|_| portion_button(&l, false)),
                options
                    .map(|t| t.0)
                    .or(definition.lanes[lane].steps[status.0 as usize].action)
                    .or(match (definition.product, prompt.beat) {
                        (Item::SweetSourRibs, Beat::Add) => Some("拌入余醋"),
                        (Item::LanzhouBeefNoodles, Beat::Press) => Some("拉面"),
                        (Item::PanFriedBuns, Beat::Press)
                            if definition.lanes[lane].site == kitchen::Worksite::Rolling =>
                        {
                            Some("擀皮")
                        }
                        (Item::PanFriedBuns, Beat::Press) => Some("收褶封口"),
                        (Item::CenturyEggTofu, Beat::Add) => Some("浇汁"),
                        _ => None,
                    }),
            );
            if definition.product == Item::FruitCake
                && prompt.beat == Beat::Arrange
                && !prompt.needs_other_lane
            {
                let action = definition.lanes[lane].steps[status.0 as usize]
                    .action
                    .unwrap_or("摆果");
                case::fruit_targets(&l, &mut canvas, action);
            }
        }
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
    } else if panel.practice_menu
        && !active
        && let Some(technique) = practice
    {
        let player = player.unwrap();
        let device = player
            .chef_connection(game.world(), panel.anchor)
            .devices
            .into_iter()
            .find(|d| d.at == selected.0);
        case::surface(
            &l,
            &mut canvas,
            device.map(|d| d.fixture),
            device.and_then(|d| d.grill),
        );
        for (i, (_, label)) in practice_options(technique).enumerate() {
            l.button(&mut canvas, l.cut_drill(i), label, false);
        }
        let progress = player.chef_progress();
        let status = if progress.fluent(technique) {
            "熟练"
        } else if progress.mastered(technique) {
            "已学会"
        } else {
            "未学习"
        };
        book::caption(
            &mut canvas,
            l.rect(315., 343., 315., 28.),
            &format!(
                "{}   ·   {}    {}/{}",
                technique.label(),
                status,
                progress.proficiency(technique),
                kitchen::Progress::PROFICIENCY_TARGET
            ),
            INK,
            1.08,
            false,
        );
    } else if let Some(job) = room.and_then(|r| r.job(selected.0)) {
        local::station(
            &l,
            &mut canvas,
            job,
            player.unwrap().chef_progress(),
            panel.held(),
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
        case::surface(&l, &mut canvas, None, None);
    } else if selected.1 == Item::KitchenAgingRack {
        case::surface(&l, &mut canvas, Some(kitchen::Fixture::AgingRack), None);
    } else if room.is_none_or(|r| r.served().is_none()) {
        local::draw(&l, &mut canvas, game, panel, selected.0, selected.1);
    } else if let Some(food) = room.and_then(kitchen::Room::served) {
        case::served(&l, &mut canvas, food.item);
    }

    if !active && let Some(board) = room.and_then(|r| r.board(selected.0)) {
        for action in local::knife_actions(&l, board, selected.0) {
            l.button(&mut canvas, action.r, &action.title, false);
        }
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
                stop_button(&l, panel.solo),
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
        if selected.1 == Item::KitchenAgingRack {
            ports::draw_shelf(
                &l,
                &mut canvas,
                player.unwrap().chef_shelf(selected.0),
                &mut hovered,
            );
        } else {
            ports::draw(&l, &mut canvas, game, panel, &mut hovered);
        }
    }
    if !panel.planning_challenge
        && !panel.practice_menu
        && let Some(player) = player
    {
        let ticks = player.chef_fire_ticks(selected.0);
        if ticks > 0 {
            let rect = l.rect(431., 292., 62., 20.);
            if let Some(wet) = player.chef_preheat(selected.0) {
                let status = if wet >= 60 {
                    "已上汽"
                } else if wet > 0 {
                    "待上汽"
                } else {
                    "已点火"
                };
                let badge = l.rect(330., 292., 62., 20.);
                l.bevel(&mut canvas, badge, SELECTED, false);
                canvas.aligned_label(badge, status, true, WHITE);
            }
            l.bevel(&mut canvas, rect, [0.26, 0.14, 0.08, 1.], false);
            canvas.aligned_label(
                rect,
                &format!("{} 秒", ticks.div_ceil(20)),
                true,
                [1., 0.82, 0.42, 1.],
            );
        }
    }
    if !panel.solo {
        draw_spices(
            input_at,
            &l,
            &mut canvas,
            spice_rack,
            room,
            (active || panel.pinned).then_some(definition),
            panel.spice_for_recipe,
        );
        book::caption(
            &mut canvas,
            l.rect(681., 260., 126., 20.),
            "厨台抽屉",
            INK,
            1.1,
            false,
        );
        book::caption(
            &mut canvas,
            l.rect(810., 260., 59., 20.),
            &format!("{} 格", staging.len()),
            INK,
            1.,
            true,
        );
        if page.extra > 0 {
            let src = (10 + page.page * 20..10 + page.page * 20 + page.extra * 5)
                .find(|&i| page.tile(&l, Area::Staging, i).is_some_and(|r| l.over(r)))
                .and_then(|i| {
                    player?
                        .chef_connection(game.world(), panel.anchor)
                        .staging_positions(game.world())
                        .get(1 + (i - 10) / 5)
                        .copied()
                });
            let title = if let Some(BlockPosition([x, y, z])) = src {
                format!("抽屉  {x} {y} {z}")
            } else if page.pages > 1 {
                format!("外接抽屉   {}/{}", page.page + 1, page.pages)
            } else {
                "外接抽屉".to_string()
            };
            book::caption(
                &mut canvas,
                l.rect(681., 355., 141., 20.),
                &title,
                INK,
                1.,
                false,
            );
            for (rect, _, text) in page.arrows(&l) {
                l.button(&mut canvas, rect, text, false);
            }
        }
        if let Some(rack) = dishes {
            let name = kitchen::Fixture::at(game.world(), rack.position)
                .map_or("餐具架", |f| f.label());
            book::caption(
                &mut canvas,
                l.rect(681., page.end() + 13., 186., 20.),
                name,
                INK,
                1.1,
                false,
            );
        }
        for (area, i) in page.visible() {
            let Some(tile) = page.tile(&l, area, i) else {
                continue;
            };
            let stack = if area == Area::Staging {
                staging.get(i).copied().flatten()
            } else {
                dishes.and_then(|b| b.slots().get(i).copied().flatten())
            };
            l.stack(&mut canvas, tile, stack, false);
            if l.over(tile) {
                hovered = stack.map(|item| (item, InventorySlot::Container(i)));
            }
        }
        if let Some(p) = player {
            for part in p.chef_preparations(game.world(), panel.anchor) {
                if let Some(rect) = page.tile(&l, Area::Staging, part.slot) {
                    case::part(
                        &l,
                        &mut canvas,
                        rect,
                        part,
                        panel.discard_part == Some(part),
                    );
                }
            }
        }
    }
    if let Some(n) = room.map(kitchen::Room::pending_returns).filter(|&n| n > 0) {
        l.button(
            &mut canvas,
            claim_returns(&l),
            &format!("领回余物 {n}"),
            false,
        );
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
        if room.and_then(kitchen::Room::cursor).is_none()
            && let Some((stack, slot)) = hovered
        {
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
    if !active && !panel.practice_menu {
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
    l.rect(359., 227., 62., 62.)
}
fn cut_style_button(l: &Layout, index: usize) -> Rect {
    l.choice(195. + index as f32 * 37., 29.)
}
fn load_cut(l: &Layout) -> Rect {
    l.choice(230., 32.)
}
fn draw_cut_board(l: &Layout, c: &mut Canvas, board: BoardView, fluent: bool) {
    case::board(l, c, board);
    if let Some(piece) = board.piece {
        if board.ready {
            book::caption(c, l.choice(209., 24.), name(piece.item), INK, 1.15, false);
            l.list(
                c,
                532.,
                239.,
                board.cut_label(board.style.expect("finished cut")),
            );
            return;
        }
        for (index, style) in CutStyle::ALL.into_iter().enumerate() {
            l.button(
                c,
                cut_style_button(l, index),
                board.cut_label(style),
                board.style == Some(style),
            );
        }
        let matched = board.style.is_some_and(|style| board.permits(style));
        if let Some(style) = board.expected.filter(|_| !matched) {
            book::caption(
                c,
                l.choice(309., 22.),
                board.cut_label(style),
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
            }
        }
    } else if let Some(available) = board.available.map(|s| s.item).or(board.needed) {
        if board.available.is_none() {
            book::icon(c, cut_slot(l), available);
        }
        if board.blocked {
            l.list(c, 532., 232., "等待上一步完成");
        } else {
            l.button(c, load_cut(l), &format!("放入{}", name(available)), true);
        }
    } else {
        l.list(c, 532., 232., "切配已完成");
    }
}

fn heat_button(l: &Layout) -> Rect {
    l.choice(253., 32.)
}
fn portion_button(l: &Layout, all: bool) -> Rect {
    l.rect(if all { 483. } else { 329. }, 259., 136., 31.)
}
fn load_caption(
    site: kitchen::Worksite,
    prompt: Option<kitchen::Prompt>,
    required: &[Item],
) -> &'static str {
    match site {
        kitchen::Worksite::Skewers => "上串架",
        kitchen::Worksite::Oven => "入炉",
        kitchen::Worksite::Steam if prompt.is_some_and(|p| p.beat == Beat::Steam) => "上屉",
        _ if !required.is_empty() && required.iter().all(|&i| i == Item::BoiledWaterCup) => "加水",
        _ => "入锅",
    }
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
        Some(Beat::BakeLow) => "低档",
        Some(Beat::BakeHigh) => "高档",
        Some(Beat::Bake) => "中档",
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
            l.button(
                c,
                heat_button(l),
                load_caption(lane.site, prompt, &heat.required),
                true,
            );
        }
    } else if prompt.is_some() {
        book::caption(c, l.choice(201., 23.), lane.title, INK, 1.04, false);
    } else {
        l.list(c, 511., 214., "热加工完成");
    }
}

pub(crate) fn keyboard(panel: Panel, game: &Game, beat: Beat) -> Option<Action> {
    if panel.dining || panel.book || panel.planning_challenge {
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
        return (!job.assisted() && job.current()?.beat == beat).then_some(Action::Work {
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
    press: Press,
) -> Option<Click> {
    use kitchen::HandSlot as H;
    let Press {
        button,
        when,
        origin,
    } = press;
    let right = button == MouseButton::Right;
    let touch = |slot| Some(Click::Action(Action::Touch { slot, right }));
    let l = Layout::for_panel(size, panel.solo, panel.book);
    let hit = |rect| inside(rect, point) && inside(rect, origin);
    if panel.dining {
        return (!right)
            .then(|| dining::click(&l, panel, game, hit))
            .flatten();
    }
    if panel.book {
        for (i, ch) in book::Chapter::ALL.into_iter().enumerate() {
            if hit(book::tab(&l, i)) {
                return Some(Click::Chapter(ch));
            }
        }
        if !panel.chapter.dishes() {
            return book::reference_click(&l, panel, filter, hit);
        }
    }
    if panel.book || panel.pinned {
        let def = definition_of(panel.recipe, panel.prepared);
        if panel.book
            && !right
            && let Some(i) = book::ingredient_at(&l, panel, def, hit)
        {
            return Some(Click::Ingredient(i));
        }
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
        if !right && hit(l.rect(847.0, 55.0, 26.0, 24.0)) {
            return Some(Click::Close);
        }
        if hit(l.rect(171.0, 519.0, 221.0, 26.0)) {
            return Some(Click::Search);
        }
        let page = book_start(panel, filter);
        for (i, recipe) in matching(panel.chapter, filter)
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
        if (page + 1) * RECIPES_PER_PAGE < matching(panel.chapter, filter).count()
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
        if panel.recipe.routine_variant().is_some() && hit(l.rect(434.0, 512.0, 110.0, 25.0)) {
            return Some(Click::Prepared);
        }
        return hit(l.rect(733.0, 549.0, 129.0, 29.0)).then_some(Click::Send);
    }

    if !right && hit(l.close(panel.solo)) {
        return Some(Click::Close);
    }
    let room = game
        .survival()
        .and_then(|player| player.chef_room(panel.anchor));
    let challenge = room.and_then(kitchen::Room::active_mode) == Some(Mode::Challenge);
    if room.is_some_and(|r| r.pending_returns() > 0) && hit(claim_returns(&l)) {
        return Some(Click::Action(Action::ClaimReturns));
    }
    let busy = room.is_some_and(|r| {
        r.in_use() || r.recipe().is_some() || r.waiting_servings() > 0 || r.lesson().is_some()
    });
    if !right
        && !panel.solo
        && !panel.practice_menu
        && (!busy || challenge)
        && hit(l.rect(792.0, 30.0, 48.0, 24.0))
    {
        return Some(if challenge || panel.planning_challenge {
            Click::ChallengePlan
        } else {
            Click::Bench
        });
    }
    if !busy && practice_at(panel, game).is_some() && hit(l.practice(panel.solo)) {
        return Some(Click::PracticeMenu);
    }
    if !panel.solo
        && hit(if panel.pinned {
            l.rect(52.0, 512.0, 85.0, 23.0)
        } else {
            l.rect(603., 30., 84., 24.)
        })
    {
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
        if kitchen::Fixture::at(game.world(), station) == Some(kitchen::Fixture::AgingRack) {
            return ports::shelf_click(&l, station, point, quick, press);
        }
        if let Some(batch) = game.survival()?.chef_preparation(station)
            && batch.ready
            && hit(local::product(&l))
        {
            return Some(Click::Prep(
                station,
                if quick {
                    kitchen::PrepAction::Collect(usize::MAX)
                } else {
                    kitchen::PrepAction::Pickup { right }
                },
            ));
        }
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
        if !panel.solo && hit(l.tab(i)) && !room.is_some_and(|r| r.lesson().is_some()) {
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
    if manual && let Some(click) = ports::interact(&l, game, panel, point, quick, press) {
        return Some(click);
    }
    if active && room.and_then(kitchen::Room::active_mode) == Some(Mode::Challenge) {
        // The timed order owns its ingredients. Bag, racks and drawer are outside it.
        if (0..BAG_SIZE).any(|i| hit(l.bag(i))) || hit(l.rect(665., 142., 222., 469.)) {
            return None;
        }
    }

    if !panel.practice_menu
        && let Some(rack) = game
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
                    if board
                        && stack.is_some_and(|s| {
                            matches!(
                                s.item,
                                Item::Ginger | Item::Chili | Item::Garlic | Item::DriedChili
                            )
                        })
                    {
                        return Some(Click::Action(Action::Board {
                            at: input_at,
                            source: kitchen::BoardSource::Seasoning(slot),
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
    if !panel.solo && !panel.practice_menu {
        let page = DrawerPage::new(
            staging.len(),
            panel.drawer_page,
            game.survival()?
                .chef_vessel_rack(game.world(), panel.anchor)
                .is_some(),
        );
        for (rect, to, _) in page.arrows(&l) {
            if hit(rect) {
                return Some(Click::DrawerPage(to));
            }
        }
        for (area, slot) in page.visible() {
            if !page.tile(&l, area, slot).is_some_and(hit) {
                continue;
            }
            if !quick {
                return touch(if area == Area::Vessels {
                    H::Vessel(slot)
                } else {
                    H::Drawer(slot)
                });
            }
            if area == Area::Staging
                && let Some(part) = game
                    .survival()?
                    .chef_preparations(game.world(), panel.anchor)
                    .into_iter()
                    .find(|p| p.slot == slot)
            {
                if right {
                    if panel.discard_part != Some(part) {
                        return Some(Click::ConfirmDiscard(part));
                    }
                    return Some(Click::Action(Action::ClearPreparation { slot }));
                }
                if board
                    && matches!(
                        part.state,
                        kitchen::PreparationState::PoachedChicken
                            | kitchen::PreparationState::Sheet
                    )
                {
                    return Some(Click::Action(Action::Board {
                        at: input_at,
                        source: kitchen::BoardSource::Preparation(slot),
                    }));
                }
                return Some(Click::Action(ports::feed(
                    panel,
                    input_at,
                    kitchen::Source::Portion(slot),
                )));
            }
            return Some(Click::Action(Action::Take { area, slot }));
        }
    }
    for bag_slot in 0..BAG_SIZE {
        if !panel.practice_menu && hit(l.bag(bag_slot)) {
            if !quick {
                return touch(H::Bag(bag_slot));
            }
            if manual {
                if !panel.planning_challenge
                    && kitchen::Fixture::at(game.world(), input_at) == Some(kitchen::Fixture::Grill)
                    && ports::group(game, panel).is_none()
                {
                    return None;
                }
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
            return Some(Click::Action(Action::QuickPut {
                bag_slot,
                area: Area::Staging,
            }));
        }
    }

    if let Some(room) = room {
        if room.served().is_some()
            && (hit(l.rect(426., 210., 92., 90.)) || hit(l.rect(372.0, 325.0, 203.0, 31.0)))
        {
            return if quick {
                Some(Click::Action(Action::Collect))
            } else {
                touch(H::Meal)
            };
        }
        if !active
            && room.served().is_none()
            && room.waiting_servings() > 0
            && hit(l.rect(311.0, 348.0, 207.0, 25.0))
        {
            return Some(Click::Action(Action::ResumeBatch));
        }
        if (active || room.lesson().is_some() || room.waiting_servings() > 0)
            && hit(stop_button(&l, panel.solo))
        {
            return Some(Click::Action(Action::Cancel));
        }
    }

    if !busy {
        if panel.practice_menu {
            let at = panel.part.unwrap_or(panel.anchor);
            for (i, (cut, _)) in practice_options(practice_at(panel, game)?).enumerate() {
                if hit(l.cut_drill(i)) {
                    return Some(Click::Action(Action::BeginPractice { at, cut }));
                }
            }
        } else if panel.pinned && room.is_none_or(|room| room.served().is_none()) {
            if panel.planning_challenge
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
                return if quick {
                    act(WorkAction::Collect)
                } else {
                    touch(H::Out(at))
                };
            }
            return None;
        }
        if job.assisted() {
            return None;
        }
        let beat = job.current()?.beat;
        if beat == Beat::Press {
            return hit(l.gesture()).then(|| {
                Click::Action(Action::Work {
                    at,
                    action: WorkAction::Perform(
                        beat,
                        Gesture::Press {
                            held_ms: now
                                .saturating_duration_since(when)
                                .as_millis()
                                .min(u128::from(u32::MAX))
                                as u32,
                        },
                    ),
                })
            });
        }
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
        if !active && let Some(click) = local::hit(local::knife_actions(&l, board, at), hit) {
            return Some(click);
        }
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
            return if quick || active {
                Some(Click::Action(Action::TakeCut { at, lane }))
            } else {
                touch(H::Board(at))
            };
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
        if !board.style.is_some_and(|style| board.permits(style)) {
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
    if beat == Beat::Mix
        && room
            .and_then(|r| r.recipe())
            .and_then(Recipe::mixing_options)
            .is_some()
    {
        let (lane, at, prompt) = current(panel, game)?;
        let all = hit(portion_button(&l, true));
        if prompt.needs_other_lane || (!all && !hit(portion_button(&l, false))) {
            return None;
        }
        return Some(Click::Action(Action::Operate {
            lane,
            at,
            beat,
            gesture: if all { Gesture::MixAll } else { Gesture::Key },
            sub_tick_ms: 0,
        }));
    }
    let action = match beat {
        Beat::Cut => return None,
        Beat::Press | Beat::Arrange => l.gesture(),
        _ if room.is_some_and(|r| r.lesson().is_none() && r.heat(at).is_some()) => heat_button(&l),
        _ => station::key_area(&l),
    };

    if !hit(action) {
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

#[cfg(test)]
mod practice_tests {
    #[test]
    fn the_steamer_loads_water_before_it_takes_a_filled_cup() {
        let caption = |beat, items: &[Item]| {
            load_caption(
                kitchen::Worksite::Steam,
                Some(kitchen::Prompt {
                    beat,
                    due_ms: None,
                    needs_other_lane: false,
                }),
                items,
            )
        };
        assert_eq!(caption(Beat::HeatMedium, &[Item::BoiledWaterCup]), "加水");
        assert_eq!(caption(Beat::HeatHigh, &[Item::BoiledWaterCup; 2]), "加水");
        assert_eq!(caption(Beat::Steam, &[Item::Ramekin]), "上屉");
        assert_eq!(caption(Beat::Steam, &[Item::CleanedWholeFish]), "上屉");
    }
    use super::*;
    #[test]
    fn tool_menu_has_only_its_own_actions_and_separate_controls() {
        assert_eq!(
            practice_options(Technique::Cutting)
                .map(|(v, _)| v.unwrap())
                .collect::<Vec<_>>(),
            CutStyle::ALL
        );
        for t in [Technique::Heat, Technique::Turning, Technique::Assembly] {
            assert_eq!(practice_options(t).collect::<Vec<_>>(), [(None, t.label())]);
        }
        for size in [(960, 540), (1280, 720), (1920, 1080)] {
            for solo in [false, true] {
                let l = Layout::for_panel(size, solo, false);
                let ctrl = l.practice(solo);
                let status = l.rect(315., 343., 315., 28.);
                assert!(status[1] > ctrl[1] + ctrl[3]);
                assert!(l.cut_drill(2)[1] + l.cut_drill(2)[3] < status[1]);
                let close = l.close(solo);
                for rect in [ctrl, stop_button(&l, solo)] {
                    assert!(rect[0] + rect[2] < close[0]);
                }
            }
        }
    }
}

#[cfg(test)]
mod pointer_tests {
    use super::*;
    #[test]
    fn opening_release_cannot_act_on_a_new_or_reopened_panel() {
        let at = BlockPosition([7, 2, 6]);
        let mut board = Panel::new(at, Some(at));
        board.solo = true;
        assert!(board.pointer_up(MouseButton::Right).is_none());
        let point = PhysicalPosition::new(640., 360.);
        board.pointer_down(MouseButton::Left, point);
        assert!(board.pointer_up(MouseButton::Right).is_none());
        let first = board.pointer_up(MouseButton::Left).unwrap();
        assert_eq!(first.origin, point);
        assert!(board.pointer_up(MouseButton::Left).is_none());
        board.pointer_down(MouseButton::Right, point);
        board.cancel_pointer();
        assert!(board.pointer_up(MouseButton::Right).is_none());
        board.pointer_down(MouseButton::Right, point);
        let mut reopened = Panel::new(at, Some(at));
        assert!(reopened.pointer_up(MouseButton::Right).is_none());
    }
    #[test]
    fn drawer_pages_keep_the_first_ten_fixed_and_only_show_linked_slots() {
        for size in [(960, 540), (1280, 720), (1920, 1080)] {
            let l = Layout::for_panel(size, false, false);
            for total in [10, 15, 20, 25, 30, 35, 50, 55] {
                let first = DrawerPage::new(total, 0, false);
                let mut seen = std::collections::BTreeSet::new();
                assert!(first.tile(&l, Area::Vessels, 0).is_none());
                for n in 0..first.pages {
                    let page = DrawerPage::new(total, n, true);
                    let mut tiles = vec![];
                    for (area, i) in page.visible() {
                        let r = page.tile(&l, area, i).unwrap();
                        if area == Area::Staging {
                            if i < 10 {
                                assert_eq!(Some(r), first.tile(&l, area, i));
                            } else {
                                assert!(seen.insert(i));
                            }
                        }
                        assert!(r[1] + r[3] < l.rect(0., 610., 1., 1.)[1]);
                        assert!(tiles.iter().all(|b: &Rect| r[0] + r[2] <= b[0]
                            || b[0] + b[2] <= r[0]
                            || r[1] + r[3] <= b[1]
                            || b[1] + b[3] <= r[1]));
                        tiles.push(r);
                    }
                }
                assert_eq!(
                    seen.into_iter().collect::<Vec<_>>(),
                    (10..total).collect::<Vec<_>>()
                );
            }
        }
    }

    #[test]
    fn real_close_needs_both_ends_inside_and_right_split_still_works() {
        use kitchen::HandSlot;
        let game = Game::stone_age_world(1122);
        let size = (1280, 720);
        let at = BlockPosition([7, 2, 6]);
        let center = |[x, y, w, h]: Rect| {
            PhysicalPosition::new(f64::from(x + w * 0.5), f64::from(y + h * 0.5))
        };
        for solo in [true, false] {
            let mut panel = Panel::new(at, None);
            panel.solo = solo;
            let l = Layout::for_panel(size, solo, false);
            let close = center(l.close(solo));
            let bag = center(l.bag(2));
            let gesture = |panel: &mut Panel, btn, from, to| {
                panel.pointer_down(btn, from);
                let press = panel.pointer_up(btn).unwrap();
                click(size, *panel, &game, to, Instant::now(), "", false, press)
            };
            assert!(gesture(&mut panel, MouseButton::Left, bag, close).is_none());
            assert!(!matches!(
                gesture(&mut panel, MouseButton::Right, close, close),
                Some(Click::Close)
            ));
            assert!(panel.pointer_up(MouseButton::Right).is_none());
            assert!(matches!(
                gesture(&mut panel, MouseButton::Left, close, close),
                Some(Click::Close)
            ));
            assert!(matches!(
                gesture(&mut panel, MouseButton::Right, bag, bag),
                Some(Click::Action(Action::Touch {
                    slot: HandSlot::Bag(2),
                    right: true
                }))
            ));
        }
    }
}
