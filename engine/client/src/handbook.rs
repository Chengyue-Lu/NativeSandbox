use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use engine_core::{
    BlockPosition, BlockSample, FieldAchievement, Game, IntroTopic, StatusKind, StoneAgeProgress,
    StoneAgeTask as Task, Survival,
    content::{Item, is_farmland},
};
use winit::dpi::PhysicalPosition;

use super::{ACTIVE, Canvas, MUTED, TEXT, guide_theme as theme, inside, status_info};

#[path = "handbook/chef.rs"]
pub(crate) mod chef;
#[path = "handbook/crop_guide.rs"]
pub(crate) mod crop_guide;
#[path = "handbook/farming.rs"]
pub(crate) mod farming;
#[path = "handbook/graph.rs"]
mod graph;
#[path = "handbook/stone_data.rs"]
mod stone_data;

use graph::{Route, RouteKind};
use stone_data::NODES;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Chapter {
    #[default]
    Start,
    StoneAge,
    Crops,
    Farming,
    Artisan,
    Kitchen,
}

impl Chapter {
    const ALL: [Self; 6] = [
        Self::Start,
        Self::StoneAge,
        Self::Crops,
        Self::Farming,
        Self::Artisan,
        Self::Kitchen,
    ];

    fn visible(progress: &StoneAgeProgress) -> Vec<Self> {
        Self::ALL
            .into_iter()
            .filter(|chapter| match chapter {
                Self::Farming => progress.complete(),
                Self::Artisan => progress.farming_complete(),
                Self::Kitchen => progress.first_kitchen_table.is_some(),
                _ => true,
            })
            .collect()
    }

    fn label(self) -> &'static str {
        match self {
            Self::Start => "开始",
            Self::StoneAge => "T0 石器时代",
            Self::Crops => "农业",
            Self::Farming => "T1 农耕",
            Self::Artisan => "T2 匠作",
            Self::Kitchen => "厨房",
        }
    }
}

fn stone_bit(task: Task) -> u128 {
    1_u128 << task as u8
}

struct Node {
    id: Task,
    chapter: Chapter,
    point: [f32; 2],
    title: &'static str,
    body: &'static str,
    icon: Item,
    frame: TaskFrame,
}

use Chapter::{Crops, StoneAge};
use Task::*;

#[derive(Clone, Copy)]
enum TaskFrame {
    Main,
    Side,
    Graduation,
    Research,
}

impl TaskFrame {
    fn color(self) -> [f32; 4] {
        match self {
            Self::Main => [0.69, 0.53, 0.27, 1.0],
            Self::Side => [0.28, 0.43, 0.61, 1.0],
            Self::Research => [0.34, 0.75, 0.68, 1.0],
            Self::Graduation => [0.35, 0.64, 0.48, 1.0],
        }
    }

    fn draw(self, canvas: &mut Canvas, area @ [x, y, w, h]: Rect, color: [f32; 4]) {
        let s = canvas.scale;
        match self {
            Self::Main | Self::Research => canvas.rect(x, y, w, h, color),
            Self::Side => canvas.soft_rect(area, 5.0 * s, color),
            Self::Graduation => {
                let corner = 6.0 * s;
                canvas.polygon(
                    &[
                        [x + corner, y],
                        [x + w - corner, y],
                        [x + w, y + corner],
                        [x + w, y + h - corner],
                        [x + w - corner, y + h],
                        [x + corner, y + h],
                        [x, y + h - corner],
                        [x, y + corner],
                    ],
                    color,
                );
            }
        }
    }
}

fn node(id: Task) -> &'static Node {
    NODES
        .iter()
        .find(|n| n.id == id)
        .expect("every task has a node")
}

#[derive(Default)]
pub(crate) struct CompletionToasts {
    waiting: VecDeque<Task>,
    showing: Option<(Task, Instant)>,
}

impl CompletionToasts {
    const SLIDE: Duration = Duration::from_millis(450);
    const HOLD: Duration = Duration::from_secs(5);

    pub fn enqueue(&mut self, tasks: impl IntoIterator<Item = Task>) {
        self.waiting.extend(tasks);
    }

    fn frame(&mut self, now: Instant) -> Option<(Task, f32, bool)> {
        let duration = Self::SLIDE * 2 + Self::HOLD;
        let started = self
            .showing
            .is_none_or(|(_, at)| now.saturating_duration_since(at) >= duration);
        if started {
            self.showing = self.waiting.pop_front().map(|task| (task, now));
        }
        let (task, at) = self.showing?;
        let age = now.saturating_duration_since(at);
        let slide = Self::SLIDE.as_secs_f32();
        let visible = if age < Self::SLIDE {
            1.0 - (1.0 - age.as_secs_f32() / slide).powi(3)
        } else if age >= Self::SLIDE + Self::HOLD {
            1.0 - ((age - Self::SLIDE - Self::HOLD).as_secs_f32() / slide).powi(2)
        } else {
            1.0
        };
        Some((task, visible, started))
    }

    /// Returns true on the frame that starts a card so the entrance cue plays once.
    pub fn draw(
        &mut self,
        size: (u32, u32),
        now: Instant,
        minimap: bool,
        overlay: &mut Vec<super::HudVertex>,
    ) -> bool {
        let Some((task, visible, started)) = self.frame(now) else {
            return false;
        };
        let viewport = [size.0 as f32, size.1 as f32];
        let scale = super::overlay_scale(viewport[0]);
        let width = (184.0 * scale).min((viewport[0] - 12.0 * scale).max(0.0));
        let height = 43.0 * scale;
        let x = viewport[0] - (width + 9.0 * scale) * visible;
        let y = if minimap {
            let [_, top, _, height] = super::minimap_footer(size);
            top + height + 6.0 * scale
        } else {
            10.0 * scale
        };
        let mut canvas = Canvas {
            size: viewport,
            scale,
            vertices: std::mem::take(overlay),
        };
        canvas.soft_rect(
            [x + scale, y + 2.0 * scale, width, height],
            4.0 * scale,
            [0.0, 0.0, 0.0, 0.45],
        );
        canvas.soft_rect([x, y, width, height], 4.0 * scale, theme::LINE);
        canvas.soft_rect(
            [
                x + scale,
                y + scale,
                width - 2.0 * scale,
                height - 2.0 * scale,
            ],
            3.0 * scale,
            theme::PANEL,
        );
        canvas.rect(
            x + scale,
            y + 7.0 * scale,
            2.0 * scale,
            height - 14.0 * scale,
            theme::GOLD,
        );
        let icon = [x + 8.0 * scale, y + 8.0 * scale, 27.0 * scale, 27.0 * scale];
        canvas.soft_rect(icon, 3.0 * scale, theme::SURFACE);
        let card = node(task);
        canvas.catalog_icon(
            [
                icon[0] + 3.0 * scale,
                icon[1] + 3.0 * scale,
                21.0 * scale,
                21.0 * scale,
            ],
            card.icon,
        );
        let text_x = x + 42.0 * scale;
        canvas.text(text_x, y + 8.0 * scale, "进度完成", theme::GOLD);
        canvas.catalog_text(
            [text_x, y + 23.0 * scale, width - 49.0 * scale, 13.0 * scale],
            card.title,
            TEXT,
        );
        *overlay = canvas.vertices;
        started
    }
}

pub(crate) struct View {
    pub open: bool,
    selected: Task,
    detail_item: Option<usize>,
    pub intro_selected: IntroTopic,
    pub show_status_guide: bool,
    pub detail: bool,
    pub chapter: Chapter,
    pub farming: farming::View,
    kitchen: chef::Page,
    crops: crop_guide::View,
    pub return_to_capture: bool,
    favorites_only: bool,
    allow_cheats: bool,
    stone_done: u64,
    stone_revealed: u128,
    farming_home: bool,
    center: [f32; 2],
    zoom: f32,
    drag: Option<PhysicalPosition<f64>>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            open: false,
            selected: Tool.into(),
            detail_item: None,
            intro_selected: IntroTopic::Basics,
            show_status_guide: false,
            detail: false,
            chapter: Chapter::default(),
            farming: farming::View::default(),
            kitchen: chef::Page::default(),
            crops: crop_guide::View::default(),
            return_to_capture: false,
            favorites_only: false,
            allow_cheats: false,
            stone_done: 0,
            stone_revealed: reveal_stone(0),
            farming_home: false,
            center: [0.0; 2],
            zoom: 1.0,
            drag: None,
        }
    }
}

impl View {
    pub fn select_crop(&mut self, crop: engine_core::CropKind) {
        self.crops.crop = crop;
    }

    pub fn crop_panel(&mut self, panel: crop_guide::Panel) {
        self.crops.panel = panel;
    }

    pub fn selected_crop(&self) -> engine_core::CropKind {
        self.crops.crop
    }

    pub fn viewing_cultivation(&self) -> bool {
        self.chapter == Crops && self.crops.panel == crop_guide::Panel::Cultivation
    }

    pub fn open_crop_route(&mut self, progress: &StoneAgeProgress) {
        if progress.complete() && self.farming.crop_route_visible(self.crops.crop) {
            self.select_chapter(Chapter::Farming, progress);
            if let Some(center) = self.farming.open_crop_route(self.crops.crop) {
                self.center = center;
                self.farming_home = false;
            }
        }
    }

    pub fn sync_tasks(&mut self, survival: &Survival, size: (u32, u32)) {
        self.allow_cheats = survival.catalog_cheats_enabled();
        if let Some(progress) = survival.stone_age_progress() {
            self.sync_stone(progress);
        }
        self.farming.sync(survival);
        self.kitchen.sync(survival.chef_progress());
        self.frame_home(size);
    }

    pub(crate) fn sync_stone(&mut self, progress: &StoneAgeProgress) {
        let done = progress.completion_mask();
        if self.stone_done != done {
            self.stone_done = done;
            self.stone_revealed = reveal_stone(done);
            if self.chapter == StoneAge && !self.stone_revealed(self.selected) {
                self.detail = false;
            }
        }
    }

    fn stone_revealed(&self, id: Task) -> bool {
        self.stone_revealed & stone_bit(id) != 0
    }

    pub fn stone_task_revealed(&self, task: Task) -> bool {
        self.stone_revealed(task)
    }

    fn visible_stone_routes(&self, progress: &StoneAgeProgress) -> Vec<Route<Task>> {
        stone_routes(self.chapter)
            .iter()
            .copied()
            .filter(|route| {
                [route.from, route.to].into_iter().all(|id| {
                    self.stone_revealed(id) && (!self.favorites_only || progress.favorite(id))
                })
            })
            .collect()
    }

    pub fn farming_key(&mut self, key: winit::keyboard::KeyCode) -> bool {
        self.chapter == Chapter::Farming && self.farming.key(key)
    }

    fn visible<'a>(
        &self,
        progress: &'a StoneAgeProgress,
    ) -> impl Iterator<Item = &'static Node> + Clone + use<'a> {
        let chapter = self.chapter;
        let favorites = self.favorites_only;
        let revealed = self.stone_revealed;
        NODES.iter().filter(move |entry| {
            entry.chapter == chapter
                && revealed & stone_bit(entry.id) != 0
                && (!favorites || progress.favorite(entry.id))
        })
    }

    fn current_id(&self, progress: &StoneAgeProgress) -> Option<Task> {
        if self.detail {
            return Some(self.selected);
        }
        let mut visible = self.visible(progress);
        visible
            .clone()
            .find(|n| n.id == self.selected)
            .or_else(|| visible.next())
            .map(|n| n.id)
    }

    pub fn current(&self, progress: &StoneAgeProgress) -> Option<Task> {
        self.current_id(progress)
    }

    pub fn open_selected(&mut self, progress: &StoneAgeProgress) {
        if let Some(id) = self.current_id(progress) {
            self.select(id);
        }
    }

    pub fn select_chapter(&mut self, chapter: Chapter, progress: &StoneAgeProgress) {
        if !Chapter::visible(progress).contains(&chapter) {
            return;
        }
        self.sync_stone(progress);
        self.chapter = chapter;
        self.detail = false;
        self.farming.apply(farming::Pick::Back);
        self.reset();
        if let Some(id) = self.current_id(progress) {
            self.selected = id;
        }
    }

    pub fn cycle_chapter(&mut self, progress: &StoneAgeProgress, forward: bool) {
        let chapters = Chapter::visible(progress);
        let index = chapters
            .iter()
            .position(|&chapter| chapter == self.chapter)
            .unwrap_or(0);
        let step = if forward { 1 } else { chapters.len() - 1 };
        self.select_chapter(chapters[(index + step) % chapters.len()], progress);
    }

    pub fn select(&mut self, id: Task) {
        let chapter = node(id).chapter;
        if chapter == StoneAge && !self.stone_revealed(id) {
            return;
        }
        if self.chapter != chapter {
            self.chapter = chapter;
            self.reset();
        }
        self.release_drag();
        self.selected = id;
        self.detail_item = None;
        self.detail = true;
    }

    pub fn move_item_selection(&mut self, forward: bool) {
        let count = item_links(self.selected).len();
        if count != 0 {
            self.detail_item = Some(match self.detail_item {
                Some(index) => {
                    if forward {
                        (index + 1) % count
                    } else {
                        (index + count - 1) % count
                    }
                }
                None => {
                    if forward {
                        0
                    } else {
                        count - 1
                    }
                }
            });
        }
    }

    pub fn focused_item(&self) -> Option<Item> {
        self.detail
            .then_some(self.detail_item)
            .flatten()
            .and_then(|index| item_links(self.selected).get(index).copied())
    }

    pub fn lookup_target(
        &self,
        size: (u32, u32),
        cursor: Option<PhysicalPosition<f64>>,
    ) -> Option<Item> {
        if !self.detail {
            return None;
        }
        cursor
            .and_then(|cursor| Layout::new(size).item_at(self.selected, cursor))
            .or_else(|| self.focused_item())
    }

    pub fn move_selection(&mut self, progress: &StoneAgeProgress, forward: bool) {
        if self.chapter == Crops {
            if self.viewing_cultivation() {
                self.crops.crop = crop_guide::shift_crop(self.crops.crop, forward);
            }
            return;
        }
        if self.chapter == Chapter::Start {
            let topics = intro_topics(self.show_status_guide);
            let index = topics
                .iter()
                .position(|topic| *topic == self.intro_selected)
                .unwrap_or(0);
            let step = if forward { 1 } else { topics.len() - 1 };
            self.intro_selected = topics[(index + step) % topics.len()];
            return;
        }
        let visible: Vec<_> = self.visible(progress).collect();
        if visible.is_empty() {
            return;
        }
        let index = visible
            .iter()
            .position(|n| n.id == self.selected)
            .unwrap_or(0);
        let step = if forward { 1 } else { visible.len() - 1 };
        self.selected = visible[(index + step) % visible.len()].id;
    }

    pub fn toggle_filter(&mut self) {
        if matches!(self.chapter, Chapter::Start | Chapter::Artisan | Crops) {
            return;
        }
        self.favorites_only = !self.favorites_only;
        self.detail = false;
    }

    pub fn reset(&mut self) {
        self.center = match self.chapter {
            StoneAge => [0.0, 18.0],
            _ => [0.0; 2],
        };
        self.farming_home = self.chapter == Chapter::Farming;
        self.zoom = 1.0;
        self.release_drag();
    }

    fn frame_home(&mut self, size: (u32, u32)) {
        if std::mem::take(&mut self.farming_home) {
            self.fit_bounds(size, farming::home_bounds());
        }
    }

    pub fn fit(&mut self, size: (u32, u32), progress: &StoneAgeProgress) {
        self.farming_home = false;
        let bounds = if self.chapter == Chapter::Farming {
            self.farming.bounds(self.favorites_only)
        } else {
            let mut nodes = self.visible(progress).peekable();
            nodes.peek().is_some().then(|| {
                point_bounds(
                    nodes.map(|node| node.point).chain(
                        self.visible_stone_routes(progress)
                            .iter()
                            .flat_map(|route| route.points.iter().copied()),
                    ),
                )
            })
        };
        if let Some(bounds) = bounds {
            self.fit_bounds(size, bounds);
        }
    }

    fn fit_bounds(&mut self, size: (u32, u32), [low, high]: [[f32; 2]; 2]) {
        let layout = Layout::new(size);
        let width = high[0] - low[0] + 100.0;
        let height = high[1] - low[1] + 120.0;
        let viewport = layout.graph_area();
        let scale = (viewport[2] / width).min(viewport[3] / height);
        self.zoom = (scale / layout.chart_scale(self.chapter)).clamp(0.12, 1.4);
        let scale = layout.chart_scale(self.chapter) * self.zoom;
        let board_center = center(layout.board);
        let viewport_center = center(viewport);
        self.center = std::array::from_fn(|i| {
            -(low[i] + high[i]) * 0.5 + (viewport_center[i] - board_center[i]) / scale
        });
        self.release_drag();
    }

    pub fn start_drag(&mut self, cursor: PhysicalPosition<f64>) {
        if !self.detail && !(self.chapter == Chapter::Farming && self.farming.modal_open()) {
            self.drag = Some(cursor);
        }
    }

    pub fn release_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }

    pub fn drag_to(&mut self, size: (u32, u32), cursor: PhysicalPosition<f64>) {
        if let Some(previous) = self.drag.replace(cursor) {
            let scale = if self.chapter == Chapter::Kitchen {
                chef::drag_scale(&Layout::new(size), self)
            } else {
                Layout::new(size).chart_scale(self.chapter) * self.zoom
            };
            self.shift_center([
                (cursor.x - previous.x) as f32 / scale,
                (cursor.y - previous.y) as f32 / scale,
            ]);
        } else {
            self.drag = None;
        }
    }

    pub fn zoom_at(&mut self, size: (u32, u32), cursor: PhysicalPosition<f64>, lines: f32) {
        let layout = Layout::new(size);
        if self.detail
            || matches!(self.chapter, Chapter::Start | Crops)
            || (self.chapter == Chapter::Farming && self.farming.modal_open())
            || !inside(layout.graph_area(), cursor)
        {
            return;
        }
        let mid = if self.chapter == Chapter::Kitchen {
            chef::graph_center(&layout)
        } else {
            center(layout.board)
        };
        let offset = [cursor.x as f32 - mid[0], cursor.y as f32 - mid[1]];
        let old = self.zoom;
        self.zoom = (old * 1.18_f32.powf(lines.clamp(-3.0, 3.0))).clamp(0.12, 2.15);
        let adjustment = (self.zoom.recip() - old.recip())
            / if self.chapter == Chapter::Kitchen {
                chef::drag_scale(&layout, self) / self.zoom
            } else {
                layout.chart_scale(self.chapter)
            };
        for (center, offset) in self.center.iter_mut().zip(offset) {
            *center += offset * adjustment;
        }
    }

    fn shift_center(&mut self, delta: [f32; 2]) {
        let [low, high] = if self.chapter == Chapter::Kitchen {
            [[-730., -520.], [730., 520.]]
        } else if self.chapter == Chapter::Farming {
            self.farming
                .bounds(self.favorites_only)
                .unwrap_or_else(farming::home_bounds)
        } else {
            point_bounds(
                NODES
                    .iter()
                    .filter(|entry| entry.chapter == self.chapter && self.stone_revealed(entry.id))
                    .map(|entry| entry.point),
            )
        };
        self.center = std::array::from_fn(|i| {
            (self.center[i] + delta[i]).clamp(-high[i] - 150.0, -low[i] + 150.0)
        });
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Click {
    Chapter(Chapter),
    Farming(farming::Pick),
    Chef(chef::Pick),
    Crops(crop_guide::Pick),
    Home,
    LocateField,
    Task(Task),
    Read(IntroTopic),
    ToggleStatusGuide,
    ConfirmRead(IntroTopic),
    Favorite,
    Pass(Task),
    Filter,
    Fit,
    Lookup(Item),
    Back,
    Close,
    Pan,
    None,
}

type Rect = [f32; 4];
struct Layout {
    scale: f32,
    width: f32,
    height: f32,
    sidebar: Rect,
    board: Rect,
    detail: Rect,
}

impl Layout {
    fn new((width, height): (u32, u32)) -> Self {
        let [width, height] = [width as f32, height as f32];
        let normal = (width / 900.0).min(height / 570.0).clamp(0.45, 2.0);
        let s = super::gui_scale(normal).min(height / 455.0);
        let side = 164.0 * s;
        let modal_w = (510.0 * s).min(width - 24.0 * s);
        let modal_h = (425.0 * s).min(height - 24.0 * s);
        let y = 56.0 * s;
        let h = (height - 100.0 * s).max(0.0);
        Self {
            scale: s,
            width,
            height,
            sidebar: [12.0 * s, y, side, h],
            board: [(side + 24.0 * s), y, (width - side - 36.0 * s).max(0.0), h],
            detail: [
                (width - modal_w) * 0.5,
                (height - modal_h) * 0.5,
                modal_w,
                modal_h,
            ],
        }
    }

    fn intro_row(&self, index: usize) -> Rect {
        let [x, y, _, h] = self.board;
        let s = self.scale;
        let pitch = (30.0 * s).min((h - 26.0 * s) / (IntroTopic::ALL.len() + 1) as f32);
        [
            x + 12.0 * s,
            y + 13.0 * s + index as f32 * pitch,
            148.0 * s,
            pitch - 3.0 * s,
        ]
    }

    fn intro_detail(&self) -> Rect {
        let [x, y, w, h] = self.board;
        let s = self.scale;
        [x + 174.0 * s, y + 13.0 * s, w - 186.0 * s, h - 26.0 * s]
    }

    fn intro_route(&self) -> Rect {
        let [x, y, _, h] = self.intro_detail();
        let s = self.scale;
        [x + 15.0 * s, y + h - 40.0 * s, 106.0 * s, 27.0 * s]
    }

    fn intro_confirm(&self) -> Rect {
        let [x, y, w, h] = self.intro_detail();
        let s = self.scale;
        [x + w - 96.0 * s, y + h - 40.0 * s, 83.0 * s, 27.0 * s]
    }

    fn chart_scale(&self, chapter: Chapter) -> f32 {
        let [width, height] = match chapter {
            StoneAge => [1190.0, 725.0],
            Chapter::Farming => [1180.0, 790.0],
            _ => [390.0, 280.0],
        };
        (self.board[2] / width)
            .min(self.board[3] / height)
            .min(1.75 * self.scale)
            .max(0.2)
    }

    fn chapter(&self, index: usize) -> Rect {
        let [x, y, w, _] = self.sidebar;
        let s = self.scale;
        // Reserve the full chapter list even before T2 opens. Leave the five
        // milestone lines clear of the fixed field controls at large GUI scale.
        let available = (self.field_button(0)[1] - y) / s - 14.0 - 104.0;
        let pitch = (available / Chapter::ALL.len() as f32).min(36.0);
        [
            x + 8.0 * s,
            y + (14.0 + index as f32 * pitch) * s,
            w - 16.0 * s,
            (pitch - 6.0) * s,
        ]
    }

    fn graduation_heading(&self) -> f32 {
        let [_, y, _, h] = self.chapter(Chapter::ALL.len() - 1);
        y + h + 10.0 * self.scale
    }

    fn filter(&self) -> Rect {
        let [x, y, w, h] = self.sidebar;
        let s = self.scale;
        [x + 8.0 * s, y + h - 37.0 * s, w - 16.0 * s, 25.0 * s]
    }

    fn fit(&self) -> Rect {
        let [x, y, w, h] = self.board;
        let s = self.scale;
        [x + w - 62.0 * s, y + h - 31.0 * s, 54.0 * s, 23.0 * s]
    }

    fn home(&self) -> Rect {
        let [x, y, _, h] = self.fit();
        let s = self.scale;
        [x - 63.0 * s, y, 56.0 * s, h]
    }

    fn field_button(&self, index: usize) -> Rect {
        let [x, y, w, h] = self.sidebar;
        let s = self.scale;
        [
            x + 8.0 * s,
            y + h - (95.0 - index as f32 * 29.0) * s,
            w - 16.0 * s,
            25.0 * s,
        ]
    }

    fn close(&self) -> Rect {
        let s = self.scale;
        [self.width - 44.0 * s, 13.0 * s, 28.0 * s, 28.0 * s]
    }

    fn back(&self) -> Rect {
        let [x, y, w, _] = self.detail;
        let s = self.scale;
        [x + w - 38.0 * s, y + 12.0 * s, 24.0 * s, 24.0 * s]
    }

    fn favorite(&self) -> Rect {
        let [x, y, _, h] = self.detail;
        let s = self.scale;
        [x + 12.0 * s, y + h - 39.0 * s, 27.0 * s, 27.0 * s]
    }

    fn pass(&self) -> Rect {
        let [x, y, w, h] = self.favorite();
        [x + w + 8.0 * self.scale, y, 96.0 * self.scale, h]
    }

    fn graph_area(&self) -> Rect {
        let [x, y, w, h] = self.board;
        let s = self.scale;
        [x + 5.0 * s, y + 29.0 * s, w - 10.0 * s, h - 65.0 * s]
    }

    fn node_fits(&self, [x, y, w, h]: Rect) -> bool {
        let [bx, by, bw, bh] = self.graph_area();
        x >= bx && x + w <= bx + bw && y >= by && y + h + 12.0 * self.scale.min(w / 53.0) <= by + bh
    }

    fn chart_point(&self, view: &View, point: [f32; 2]) -> [f32; 2] {
        let scale = self.chart_scale(view.chapter) * view.zoom;
        let mid = center(self.board);
        std::array::from_fn(|i| mid[i] + (point[i] + view.center[i]) * scale)
    }

    fn node(&self, view: &View, point: [f32; 2]) -> Rect {
        let s = self.chart_scale(view.chapter) * view.zoom;
        let [x, y] = self.chart_point(view, point);
        [x - 32.0 * s, y - 32.0 * s, 64.0 * s, 64.0 * s]
    }

    fn item_slot(&self, index: usize) -> Rect {
        let [x, y, _, _] = self.detail;
        let s = self.scale;
        [
            x + (16.0 + index as f32 * 33.0) * s,
            y + 151.0 * s,
            28.0 * s,
            28.0 * s,
        ]
    }

    fn item_at(&self, id: Task, cursor: PhysicalPosition<f64>) -> Option<Item> {
        item_links(id)
            .iter()
            .enumerate()
            .find_map(|(index, &item)| inside(self.item_slot(index), cursor).then_some(item))
    }

    fn graduation(&self, index: usize) -> Rect {
        let s = self.scale;
        let [x, _, w, _] = self.sidebar;
        [
            x + 8.0 * s,
            self.graduation_heading() + (20.0 + index as f32 * 26.0) * s,
            w - 16.0 * s,
            22.0 * s,
        ]
    }

    fn link(&self, column: usize, row: usize) -> Rect {
        let [x, y, w, _] = self.detail;
        let s = self.scale;
        let width = (w - 48.0 * s) / 3.0;
        [
            x + 16.0 * s + column as f32 * (width + 8.0 * s),
            y + (237.0 + row as f32 * 21.0) * s,
            width,
            19.0 * s,
        ]
    }
}

fn center([x, y, w, h]: Rect) -> [f32; 2] {
    [x + w * 0.5, y + h * 0.5]
}

pub(crate) fn farming_field(game: &Game, progress: &StoneAgeProgress) -> Option<BlockPosition> {
    let field @ BlockPosition([x, y, z]) = progress.first_sown?;
    if game.survival()?.crop_growth_at(field).is_some() {
        return Some(field);
    }
    let soil = BlockPosition([x, y.checked_sub(1)?, z]);
    match game.world().sample(soil) {
        BlockSample::Resident(state) if is_farmland(state) => Some(field),
        BlockSample::Unresident => Some(field),
        _ => None,
    }
}

fn reveal_stone(done: u64) -> u128 {
    graph::reveal(|shown| {
        NODES
            .iter()
            .filter(|node| {
                node.chapter == StoneAge
                    && stone_data::ROUTES
                        .iter()
                        .filter(|route| route.kind != RouteKind::Use && route.to == node.id)
                        .all(|route| {
                            shown & stone_bit(route.from) != 0
                                && (u128::from(done) & stone_bit(route.from) != 0)
                        })
            })
            .fold(0, |bits, node| bits | stone_bit(node.id))
    })
}

fn point_bounds(mut points: impl Iterator<Item = [f32; 2]>) -> [[f32; 2]; 2] {
    let first = points.next().unwrap_or([0.0; 2]);
    points.fold([first; 2], |[low, high], point| {
        [
            std::array::from_fn(|i| low[i].min(point[i])),
            std::array::from_fn(|i| high[i].max(point[i])),
        ]
    })
}

fn stone_routes(chapter: Chapter) -> &'static [Route<Task>] {
    match chapter {
        StoneAge => stone_data::ROUTES,
        _ => &[],
    }
}

fn stone_hover(
    layout: &Layout,
    view: &View,
    progress: &StoneAgeProgress,
    cursor: PhysicalPosition<f64>,
) -> Option<Task> {
    view.visible(progress).find_map(|node| {
        let area = layout.node(view, node.point);
        (layout.node_fits(area) && inside(area, cursor)).then_some(node.id)
    })
}

pub(crate) fn click_at(
    size: (u32, u32),
    cursor: PhysicalPosition<f64>,
    view: &View,
    progress: &StoneAgeProgress,
) -> Click {
    let layout = Layout::new(size);
    if view.detail {
        return modal_click(
            &layout,
            cursor,
            view.selected,
            &view.visible_stone_routes(progress),
            view.allow_cheats && !progress.achieved(view.selected),
        );
    }
    if view.chapter == Chapter::Farming && view.farming.modal_open() {
        return view
            .farming
            .click(&layout, view, cursor)
            .map_or(Click::None, Click::Farming);
    }
    if inside(layout.close(), cursor) {
        return Click::Close;
    }
    if let Some(chapter) = Chapter::visible(progress)
        .iter()
        .copied()
        .enumerate()
        .find_map(|(i, ch)| inside(layout.chapter(i), cursor).then_some(ch))
    {
        return Click::Chapter(chapter);
    }
    if view.chapter == Chapter::Start {
        if !progress.intro_read(view.intro_selected) && inside(layout.intro_confirm(), cursor) {
            return Click::ConfirmRead(view.intro_selected);
        }
        if inside(layout.intro_row(2), cursor) {
            return Click::ToggleStatusGuide;
        }
        if view.intro_selected == IntroTopic::Basics && inside(layout.intro_route(), cursor) {
            return Click::Chapter(StoneAge);
        }
        return intro_topics(view.show_status_guide)
            .iter()
            .copied()
            .enumerate()
            .find_map(|(index, topic)| {
                inside(layout.intro_row(intro_index(index)), cursor).then_some(Click::Read(topic))
            })
            .unwrap_or(Click::None);
    }
    if view.chapter == StoneAge
        && let Some(task) = Task::T0_GRADUATION
            .into_iter()
            .enumerate()
            .find_map(|(i, task)| {
                (view.stone_task_revealed(task) && inside(layout.graduation(i), cursor))
                    .then_some(task)
            })
    {
        return Click::Task(task.into());
    }
    if view.chapter == Crops {
        return crop_guide::click(
            &layout,
            &view.crops,
            progress,
            cursor,
            view.farming.crop_route_visible(view.crops.crop),
        )
        .map_or(Click::None, Click::Crops);
    }
    if view.chapter == Chapter::Kitchen {
        return chef::click(&layout, view, cursor);
    }
    if view.chapter == Chapter::Artisan {
        return Click::None;
    }
    if inside(layout.filter(), cursor) {
        return Click::Filter;
    }
    if inside(layout.fit(), cursor) {
        return Click::Fit;
    }
    if inside(layout.home(), cursor) {
        return Click::Home;
    }
    if view.chapter == Chapter::Farming {
        return if inside(layout.field_button(0), cursor) {
            Click::LocateField
        } else if inside(layout.field_button(1), cursor) {
            Click::Chapter(Crops)
        } else if let Some(pick) = view.farming.click(&layout, view, cursor) {
            Click::Farming(pick)
        } else if inside(layout.graph_area(), cursor) {
            Click::Pan
        } else {
            Click::None
        };
    }
    if !inside(layout.graph_area(), cursor) {
        return Click::None;
    }
    stone_hover(&layout, view, progress, cursor).map_or(Click::Pan, Click::Task)
}

fn modal_click(
    layout: &Layout,
    cursor: PhysicalPosition<f64>,
    id: Task,
    routes: &[Route<Task>],
    can_pass: bool,
) -> Click {
    if !inside(layout.detail, cursor) || inside(layout.back(), cursor) {
        return Click::Back;
    }
    if inside(layout.favorite(), cursor) {
        return Click::Favorite;
    }
    if can_pass && inside(layout.pass(), cursor) {
        return Click::Pass(id);
    }
    if let Some(item) = layout.item_at(id, cursor) {
        return Click::Lookup(item);
    }
    graph::related_at(layout, routes, id, cursor).map_or(Click::None, Click::Task)
}

fn item_links(task: Task) -> &'static [Item] {
    match task {
        WoodCup => &[Item::Cup],
        StrawBed => &[Item::StrawBed],
        TreePropagation => &[
            Item::TreeCutting,
            Item::Stick,
            Item::GrassFiber,
            Item::OakSapling,
        ],
        Tool => &[
            Item::CrudeStoneTool,
            Item::Pebble,
            Item::Stick,
            Item::GrassCord,
            Item::GrassFiber,
        ],
        Workbench => &[
            Item::CraftingTable,
            Item::Log,
            Item::StrippedLog,
            Item::CrudeStoneTool,
        ],
        WoodStock => &[
            Item::Lumber,
            Item::StrippedLog,
            Item::Bark,
            Item::Stick,
            Item::GrassFiber,
        ],
        Knife => &[Item::StoneKnife, Item::Pebble, Item::GrassCord, Item::Stick],
        Pen => &[
            Item::WoodFence,
            Item::FenceGate,
            Item::GrassCord,
            Item::GrassFiber,
            Item::Seeds,
        ],
        TameAnimal => &[Item::GrassFiber, Item::DryGrass, Item::Potato, Item::Seeds],
        ButcherLeather => &[Item::Leather, Item::ButcherKnife, Item::ButcherRack],
        T0Waterskin => &[Item::Waterskin, Item::LeatherStrip, Item::BoiledWaterCup],
        FoldingShelter => &[
            Item::FoldingShelter,
            Item::Lumber,
            Item::GrassCord,
            Item::Stick,
        ],
        T0Manure => &[
            Item::ManureTray,
            Item::Manure,
            Item::FeedTrough,
            Item::WaterTrough,
        ],
        StockTroughs => &[
            Item::FeedTrough,
            Item::WaterTrough,
            Item::WoodenBucket,
            Item::HayBundle,
            Item::Wheat,
            Item::Potato,
        ],
        BreedAnimals => &[
            Item::FeedTrough,
            Item::WaterTrough,
            Item::HayBundle,
            Item::Wheat,
        ],
        CollectNestEgg => &[Item::ChickenNest, Item::Egg, Item::Wheat, Item::FeedTrough],
        FireStarter => &[Item::FireDrill, Item::Igniter, Item::Flint],
        Campfire => &[Item::Stick, Item::Bark, Item::FireDrill, Item::Log],
        CookingRack => &[Item::CookingRack, Item::CeramicPot, Item::FishMeat],
        Water => &[
            Item::Cup,
            Item::WaterCup,
            Item::CookingRack,
            Item::BoiledWaterCup,
        ],
        Fishing => &[
            Item::StoneFishingSpear,
            Item::Fish,
            Item::CuttingBoard,
            Item::FishMeat,
        ],
        Meal => &[
            Item::CookingRack,
            Item::CeramicPot,
            Item::RoastedFish,
            Item::RoastedMeat,
            Item::Porridge,
            Item::FishSoup,
        ],
        SieveReady => &[
            Item::SieveFrame,
            Item::LeatherMesh,
            Item::LeatherStrip,
            Item::Leather,
            Item::StoneKnife,
        ],
        ScreenSand => &[
            Item::SieveFrame,
            Item::Sand,
            Item::CoarseDirt,
            Item::SievedSand,
        ],
        ScreenClay => &[Item::SieveFrame, Item::Clay, Item::SievedClay],
        ScreenGravel => &[Item::SieveFrame, Item::Gravel, Item::Pebble, Item::Flint],
        FlintIgnition => &[Item::Igniter, Item::Flint, Item::Pebble],
        KilnParts => &[
            Item::WetAdobe,
            Item::KilnCore,
            Item::Dirt,
            Item::SievedSand,
            Item::WaterCup,
            Item::Lumber,
        ],
        KilnBuilt => &[Item::KilnCore, Item::WetAdobe],
        KilnFired => &[Item::KilnCore, Item::Charcoal, Item::Bark, Item::FireDrill],
        WareMade => &[
            Item::SievedClay,
            Item::SievedSand,
            Item::WetJar,
            Item::WetPot,
        ],
        WareDry => &[Item::WetJar, Item::DryJar, Item::WetPot, Item::DryPot],
        Pottery => &[
            Item::Charcoal,
            Item::KilnCore,
            Item::DryJar,
            Item::DryPot,
            Item::CeramicJar,
            Item::CeramicPot,
        ],
        JarWater => &[Item::CeramicJar, Item::Wheat, Item::FineSalt],
        PotBoil => &[
            Item::CeramicPot,
            Item::CookingRack,
            Item::WaterCup,
            Item::BoiledWaterCup,
            Item::Waterskin,
        ],
        PotMeal => &[
            Item::CeramicPot,
            Item::Bowl,
            Item::Wheat,
            Item::Porridge,
            Item::CookedRice,
            Item::MeatSoup,
            Item::FishSoup,
        ],
        Charcoal => &[Item::Log, Item::DryGrass, Item::FireDrill, Item::Charcoal],
        FirstBricks => &[
            Item::SievedClay,
            Item::SievedSand,
            Item::WetBrick,
            Item::DryBrick,
            Item::KilnCore,
            Item::Charcoal,
            Item::FiredBrick,
            Item::AdvancedWorkbench,
        ],
        ToolCollection => &StoneAgeProgress::COLLECTIBLE_STONE_TOOLS,
        Sowing => &[Item::Hoe, Item::Seeds, Item::Farmland],
        HarvestCrop => &[Item::Wheat, Item::Seeds],
        SeedSaving | GatherSeed | SeedTrip | FruitPlate | Crossbreeding => &[],
    }
}

fn button(canvas: &mut Canvas, area: Rect, label: &str, active: bool) {
    let s = canvas.scale;
    let down = canvas.button_surface(
        area,
        super::chrome::Button {
            hovered: super::chrome::hovered(area),
            selected: active,
            ..Default::default()
        },
    );
    let [x, y, w, h] = canvas.button_face(area, down);
    canvas.aligned_label(
        [x + 3.0 * s, y, w - 6.0 * s, h],
        label,
        true,
        if active { theme::HOVER } else { TEXT },
    );
}

fn close_button(canvas: &mut Canvas, area: Rect) {
    canvas.navigation_button(
        area,
        super::chrome::Navigation::Close,
        super::chrome::Button {
            hovered: super::chrome::hovered(area),
            ..Default::default()
        },
    );
}

fn task_footer(canvas: &mut Canvas, layout: &Layout, favorite: bool, can_pass: bool) {
    let area = layout.favorite();
    let down = canvas.button_surface(
        area,
        super::chrome::Button {
            hovered: super::chrome::hovered(area),
            ..Default::default()
        },
    );
    let [x, y, w, h] = canvas.button_face(area, down);
    let center = [x + w * 0.5, y + h * 0.5];
    let radius = h * 0.34;
    let color = if favorite {
        [1.0, 0.84, 0.26, 1.0]
    } else {
        [1.0; 4]
    };
    let points: [[f32; 2]; 10] = std::array::from_fn(|i| {
        let angle = i as f32 * std::f32::consts::TAU / 10.0;
        let r = if i % 2 == 0 { radius } else { radius * 0.45 };
        [center[0] + angle.sin() * r, center[1] - angle.cos() * r]
    });
    for i in 0..points.len() {
        canvas.polygon(&[center, points[i], points[(i + 1) % points.len()]], color);
    }
    if can_pass {
        button(canvas, layout.pass(), "直接通过", false);
    }
}

fn connector(canvas: &mut Canvas, a: [f32; 2], b: [f32; 2], color: [f32; 4], scale: f32) {
    let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    let len = dx.hypot(dy);
    if len < 1.0 {
        return;
    }
    let [nx, ny] = [-dy * scale / len, dx * scale / len];
    canvas.polygon(
        &[
            [a[0] + nx, a[1] + ny],
            [b[0] + nx, b[1] + ny],
            [b[0] - nx, b[1] - ny],
            [a[0] - nx, a[1] - ny],
        ],
        color,
    );
}

fn clipped_segment(bounds: Rect, start: [f32; 2], end: [f32; 2]) -> Option<[[f32; 2]; 2]> {
    let [mut first, mut last] = [0.0_f32, 1.0_f32];
    for axis in 0..2 {
        let low = bounds[axis];
        let high = low + bounds[axis + 2];
        let delta = end[axis] - start[axis];
        if delta.abs() < f32::EPSILON {
            if start[axis] < low || start[axis] > high {
                return None;
            }
        } else {
            let a = (low - start[axis]) / delta;
            let b = (high - start[axis]) / delta;
            first = first.max(a.min(b));
            last = last.min(a.max(b));
        }
    }
    (first <= last).then(|| {
        [first, last]
            .map(|t| std::array::from_fn(|axis| start[axis] + t * (end[axis] - start[axis])))
    })
}

fn wrapped(canvas: &mut Canvas, [x, y, w, _]: Rect, text: &str, color: [f32; 4]) -> f32 {
    let line_height = 16.0 * canvas.scale;
    let mut top = y;
    let mut width = 0.0;
    let mut line = String::new();
    for ch in text.chars() {
        let mut buf = [0; 4];
        let advance = canvas.text_width(ch.encode_utf8(&mut buf));
        if width + advance > w && !line.is_empty() {
            canvas.text(x, top, &line, color);
            top += line_height;
            line.clear();
            width = 0.0;
        }
        line.push(ch);
        width += advance;
    }
    if !line.is_empty() {
        canvas.text(x, top, &line, color);
        top += line_height;
    }
    top
}

fn intro_status(topic: IntroTopic) -> Option<StatusKind> {
    Some(match topic {
        IntroTopic::Basics | IntroTopic::Vitals => return None,
        IntroTopic::Tired => StatusKind::Tired,
        IntroTopic::Exhausted => StatusKind::Exhausted,
        IntroTopic::Wet => StatusKind::Wet,
        IntroTopic::Chilled => StatusKind::Chilled,
        IntroTopic::Warm => StatusKind::Warm,
        IntroTopic::ColdIllness => StatusKind::ColdIllness,
        IntroTopic::WaterborneIllness => StatusKind::WaterborneIllness,
        IntroTopic::Saturated => StatusKind::Saturated,
        IntroTopic::WellRested => StatusKind::WellRested,
        IntroTopic::Thirsty => StatusKind::Thirsty,
        IntroTopic::Dehydrated => StatusKind::Dehydrated,
        IntroTopic::Malnourished => StatusKind::Malnourished,
    })
}

fn intro_index(index: usize) -> usize {
    if index >= 2 { index + 1 } else { index }
}

fn intro_topics(show_status: bool) -> &'static [IntroTopic] {
    const TOPICS: [IntroTopic; 14] = [
        IntroTopic::Basics,
        IntroTopic::Vitals,
        IntroTopic::Wet,
        IntroTopic::Chilled,
        IntroTopic::Warm,
        IntroTopic::ColdIllness,
        IntroTopic::Tired,
        IntroTopic::Exhausted,
        IntroTopic::WellRested,
        IntroTopic::WaterborneIllness,
        IntroTopic::Thirsty,
        IntroTopic::Dehydrated,
        IntroTopic::Saturated,
        IntroTopic::Malnourished,
    ];
    if show_status { &TOPICS } else { &TOPICS[..2] }
}

pub(crate) fn status_topic(kind: StatusKind) -> Option<IntroTopic> {
    IntroTopic::ALL
        .into_iter()
        .find(|&topic| intro_status(topic) == Some(kind))
}

fn intro_title(topic: IntroTopic) -> &'static str {
    match topic {
        IntroTopic::Basics => "世界与生存",
        IntroTopic::Vitals => "生存指标",
        topic => status_info::info(intro_status(topic).unwrap()).name,
    }
}

fn intro(
    canvas: &mut Canvas,
    layout: &Layout,
    view: &View,
    progress: &StoneAgeProgress,
    cursor: Option<PhysicalPosition<f64>>,
    controls: crate::bindings::Bindings,
) {
    use crate::bindings::Control;
    let s = layout.scale;
    let toggle = layout.intro_row(2);
    button(
        canvas,
        toggle,
        if view.show_status_guide {
            "状态说明 ▾"
        } else {
            "状态说明 ▸"
        },
        cursor.is_some_and(|point| inside(toggle, point)),
    );
    for (index, &topic) in intro_topics(view.show_status_guide).iter().enumerate() {
        let area @ [x, y, w, h] = layout.intro_row(intro_index(index));
        let selected = view.intro_selected == topic;
        let hover = cursor.is_some_and(|pos| inside(area, pos));
        canvas.soft_rect(
            area,
            3.0 * s,
            if selected || hover {
                theme::SELECTED
            } else {
                theme::SURFACE
            },
        );
        if let Some(kind) = intro_status(topic) {
            canvas.status_icon(
                [x + 5.0 * s, y + (h - 16.0 * s) / 2.0, 16.0 * s, 16.0 * s],
                kind,
            );
        }
        let top = y + h * 0.5 - 4.0 * s;
        canvas.text(
            x + 28.0 * s,
            top,
            intro_title(topic),
            if selected { theme::HOVER } else { TEXT },
        );
        if progress.intro_read(topic) {
            canvas.text(x + w - 27.0 * s, top, "已读", theme::COMPLETE);
        }
    }

    let topic = view.intro_selected;
    let panel @ [x, y, w, _] = layout.intro_detail();
    canvas.guide_panel(panel, theme::PANEL, 0.05);
    let left = x + 15.0 * s;
    let width = w - 30.0 * s;
    canvas.scale = 1.4 * s;
    canvas.text(left, y + 17.0 * s, intro_title(topic), TEXT);
    canvas.scale = s;
    canvas.rect(left, y + 41.0 * s, width, s, theme::LINE);

    let lookups = format!(
        "{} 查获取，{} 查用途。",
        controls.caption(Control::Obtain),
        controls.caption(Control::Uses)
    );
    let information = format!(
        "{} 打开背包，{} 打开地图。{lookups} 任务格金边是主线，蓝边是选做，绿边切角是毕业。箭头指向后续步骤，完成后自动打勾。详情里的物品图标可点开图鉴。",
        controls.caption(Control::Inventory),
        controls.caption(Control::Map)
    );
    let blocks: [(&str, &str); 5] = match topic {
        IntroTopic::Basics => [
            (
                "世界怎么运行",
                "常速下一个游戏日约二十分钟，春夏秋冬各八个游戏日。睡眠会推进世界时间，包括农事、工位和食物变质。按 Tab 查看日期、天气与体感。",
            ),
            (
                "健康度与营养",
                "蛋白质、脂肪、维生素和微量元素各有 0 至 20 点。最低项与四项平均值再取平均，就是左上的健康度。到 6 或以下会营养不足。同类连吃第四份起，饱和度补充减半。点「生存指标」查看搭配。",
            ),
            (
                "食物变质",
                "按 Shift 悬停查看一堆食物的最高变质度。合堆会保留各批鲜度，拆分或取用时先取变质最严重的。食物到期后不能吃，随后会变成可堆肥的腐烂物。陶罐和餐盒可延长保质期。",
            ),
            (
                "开局",
                "小窑空烧定型后，取出首件陶器和首块普通烧成砖即可进入农耕。两项先后不限。",
            ),
            ("操作与任务格", &information),
        ],
        IntroTopic::Vitals => [
            (
                "生命、食物和水",
                "左下红条是生命，右下橙条是饱食度，橙条内的浅色层是饱和度，消耗时先扣饱和度。右上蓝条是水分。把生水煮开再喝。",
            ),
            (
                "营养的消耗",
                "每清醒 6 个游戏小时，各项营养降 1 点。健康度不超过 6 时，采掘耗时增加 15%，自然回血减半。",
            ),
            (
                "食物怎么搭配",
                "主食搭配加豆麦粥或花生，补蛋白质、脂肪和微量元素，果蔬补维生素。鱼、肉、蛋奶也能补蛋白质。加豆麦粥和多种食材组成的料理会按用料提供营养。",
            ),
            (
                "偏食",
                "面包、麦饼和纯麦粥算同类。连续吃同类，从第四份起饱和度补充减半，饱食和四项营养照常。换类或吃跨类配餐就能解除。喝水不计餐次，",
            ),
            ("", ""),
        ],
        _ => {
            let info = status_info::info(intro_status(topic).unwrap());
            [
                ("触发", info.trigger),
                ("影响", info.effect),
                ("处理", info.remedy),
                ("", ""),
                ("", ""),
            ]
        }
    };
    let mut top = y + 56.0 * s;
    for (label, body) in blocks {
        if !body.is_empty() {
            canvas.text(left, top, label, theme::HOVER);
            top = wrapped(canvas, [left, top + 17.0 * s, width, 0.0], body, TEXT) + 13.0 * s;
        }
    }

    if topic == IntroTopic::Basics {
        let route = layout.intro_route();
        button(
            canvas,
            route,
            "进入石器路线",
            cursor.is_some_and(|point| inside(route, point)),
        );
    }
    let confirm = layout.intro_confirm();
    if progress.intro_read(topic) {
        canvas.text(
            confirm[0] + 8.0 * s,
            confirm[1] + 9.0 * s,
            "已读",
            theme::COMPLETE,
        );
    } else {
        button(
            canvas,
            confirm,
            "标记已读",
            cursor.is_some_and(|pos| inside(confirm, pos)),
        );
    }
}

fn detail(
    canvas: &mut Canvas,
    layout: &Layout,
    id: Task,
    progress: &StoneAgeProgress,
    cursor: Option<PhysicalPosition<f64>>,
    focused: Option<Item>,
    controls: crate::bindings::Bindings,
    routes: &[Route<Task>],
    allow_cheats: bool,
) {
    use crate::bindings::Control;
    let [x, y, w, _] = layout.detail;
    let s = layout.scale;
    let entry = node(id);
    let achieved = |id: Task| progress.achieved(id);
    let done = achieved(id);
    let status = if id == ToolCollection && !done {
        let tools = StoneAgeProgress::COLLECTIBLE_STONE_TOOLS;
        let collected = tools
            .iter()
            .filter(|&&item| progress.collected_tool(item))
            .count();
        format!("已收集 {collected} / {}", tools.len())
    } else if done {
        "已完成".into()
    } else {
        "待完成".into()
    };
    graph::draw_detail_header(
        canvas,
        layout,
        (
            entry.title,
            entry.icon,
            entry.frame,
            &controls.world_prompt(entry.body),
        ),
        (&status, if done { theme::COMPLETE } else { MUTED }),
    );
    let hovered = cursor
        .and_then(|cursor| layout.item_at(id, cursor))
        .or(focused);
    let items = item_links(id);
    if !items.is_empty() {
        let label = hovered
            .map(|item| crate::catalog_data::chinese_name(item).unwrap_or_else(|| item.label()))
            .unwrap_or("相关物品");
        canvas.text(x + 16.0 * s, y + 135.0 * s, label, ACTIVE);
        let help = format!(
            "点击查看   {} 获取   {} 用途",
            controls.caption(Control::Obtain),
            controls.caption(Control::Uses),
        );
        canvas.text(
            x + w - 16.0 * s - canvas.text_width(&help),
            y + 135.0 * s,
            &help,
            MUTED,
        );
        for (index, &item) in items.iter().enumerate() {
            graph::draw_item(
                canvas,
                layout.item_slot(index),
                item,
                hovered == Some(item),
                id == ToolCollection && progress.collected_tool(item),
            );
        }
    }
    graph::draw_related(
        canvas,
        layout,
        routes,
        id,
        |id| node(id).title,
        achieved,
        cursor,
    );
    task_footer(canvas, layout, progress.favorite(id), allow_cheats && !done);
}

fn draw_stone_chart(
    canvas: &mut Canvas,
    layout: &Layout,
    view: &View,
    progress: &StoneAgeProgress,
    cursor: Option<PhysicalPosition<f64>>,
) {
    let visible = |id: Task| view.visible(progress).any(|node| node.id == id);
    let hover = cursor.and_then(|cursor| stone_hover(layout, view, progress, cursor));
    let routes = stone_routes(view.chapter);
    graph::draw_legend(canvas, layout, true);
    graph::draw_routes(canvas, layout, view, routes, hover, visible);
    for n in view.visible(progress) {
        let area = layout.node(view, n.point);
        if layout.node_fits(area) {
            graph::draw_card(
                canvas,
                layout,
                area,
                (n.title, n.icon, n.frame),
                graph::CardState {
                    active: hover == Some(n.id)
                        || (hover.is_none() && Some(n.id) == view.current_id(progress)),
                    bright: graph::bright(routes, hover, n.id),
                    done: progress.achieved(n.id),
                    favorite: progress.favorite(n.id),
                    label_min_scale: 0.0,
                },
            );
        }
    }
    if view.current_id(progress).is_none() {
        let [x, y, _, _] = layout.graph_area();
        canvas.text(
            x + 10.0 * layout.scale,
            y + 8.0 * layout.scale,
            "这一章还没有收藏",
            MUTED,
        );
    }
}

pub(crate) fn screen(
    size: (u32, u32),
    game: &Game,
    view: &View,
    progress: &StoneAgeProgress,
    cursor: Option<PhysicalPosition<f64>>,
    lookup: &super::lookup::Lookup,
    controls: crate::bindings::Bindings,
) -> Vec<super::HudVertex> {
    let layout = Layout::new(size);
    let s = layout.scale;
    let chart_cursor = cursor.filter(|_| !view.detail);
    let mut canvas = Canvas {
        size: [layout.width, layout.height],
        vertices: Vec::new(),
        scale: s,
    };
    canvas.rect(0.0, 0.0, layout.width, layout.height, theme::BACKDROP);
    canvas.scale = 1.3 * s;
    canvas.text(20.0 * s, 19.0 * s, "任务书", TEXT);
    canvas.scale = s;
    let (label, done, total) = if view.chapter == Chapter::Start {
        (
            "已读",
            IntroTopic::ALL
                .iter()
                .filter(|&&topic| progress.intro_read(topic))
                .count(),
            IntroTopic::ALL.len(),
        )
    } else if view.chapter == Chapter::StoneAge {
        (
            "主线",
            Task::T0_REQUIRED
                .iter()
                .filter(|&&task| progress.achieved(task))
                .count(),
            Task::T0_REQUIRED.len(),
        )
    } else if view.chapter == Chapter::Farming {
        let (done, total) = farming::graduation_progress(progress);
        ("T2 交接", done, total)
    } else if view.chapter == Chapter::Artisan {
        (
            "农耕结业",
            engine_core::FarmingTask::GRADUATION.len(),
            engine_core::FarmingTask::GRADUATION.len(),
        )
    } else if view.chapter == Chapter::Kitchen {
        ("厨房", 0, 0)
    } else {
        let done = FieldAchievement::ACTIVE
            .iter()
            .filter(|&&kind| progress.field_achieved(kind))
            .count();
        ("农业成就", done, FieldAchievement::ACTIVE.len())
    };
    if total != 0 {
        canvas.text(
            104.0 * s,
            22.0 * s,
            &format!("{label} {done} / {total}"),
            MUTED,
        );
        let bar = 110.0 * s;
        canvas.rect(104.0 * s, 37.0 * s, bar, 2.0 * s, theme::LINE);
        canvas.rect(
            104.0 * s,
            37.0 * s,
            bar * done as f32 / total as f32,
            2.0 * s,
            theme::COMPLETE,
        );
    }
    close_button(&mut canvas, layout.close());
    canvas.guide_panel(layout.sidebar, theme::PANEL, 0.10);
    for (i, &ch) in Chapter::visible(progress).iter().enumerate() {
        button(
            &mut canvas,
            layout.chapter(i),
            ch.label(),
            view.chapter == ch,
        );
    }
    if view.chapter == StoneAge {
        let [x, _, _, _] = layout.sidebar;
        let done = Task::T0_GRADUATION
            .iter()
            .filter(|&&task| progress.achieved(task))
            .count();
        let required = Task::T0_GRADUATION.len();
        canvas.text(
            x + 10.0 * s,
            layout.graduation_heading(),
            &format!("T1 解锁  {done}/{required}"),
            ACTIVE,
        );
        for (i, task) in Task::T0_GRADUATION.into_iter().enumerate() {
            if view.stone_task_revealed(task) {
                button(
                    &mut canvas,
                    layout.graduation(i),
                    node(task).title,
                    progress.achieved(task),
                );
            }
        }
    }
    canvas.guide_panel(layout.board, theme::BOARD, 0.11);
    if matches!(view.chapter, StoneAge | Chapter::Farming) {
        button(
            &mut canvas,
            layout.filter(),
            if view.favorites_only {
                "显示全部"
            } else {
                "只看收藏"
            },
            view.favorites_only,
        );
        button(&mut canvas, layout.home(), "起点", false);
        button(&mut canvas, layout.fit(), "全图", false);
    }
    let help = match view.chapter {
        Chapter::Kitchen => "悬停查看  ·  点击选中  ·  拖动和滚轮调整视图".into(),
        Chapter::Start | Chapter::Artisan | Crops => "[ ] 章节   Esc 返回".into(),
        Chapter::Farming if view.farming.modal_open() => "Esc 返回".into(),
        Chapter::Farming => {
            let action = if farming_field(game, progress).is_some() {
                "定位田块"
            } else {
                "查种源"
            };
            let map = controls.caption(crate::bindings::Control::Map);
            format!("拖动空白处移动   滚轮缩放   {map} {action}   [ ] 章节")
        }
        _ => "拖动空白处移动   滚轮缩放   点击任务查看详情   [ ] 章节".into(),
    };
    canvas.text(20.0 * s, layout.height - 24.0 * s, &help, MUTED);
    if view.chapter == Chapter::Start {
        intro(&mut canvas, &layout, view, progress, cursor, controls);
    } else if view.chapter == Crops {
        crop_guide::draw(
            &mut canvas,
            &layout,
            &view.crops,
            game,
            progress,
            cursor,
            view.farming.crop_route_visible(view.crops.crop),
        );
    } else if view.chapter == Chapter::Farming {
        farming::draw(
            &mut canvas,
            &layout,
            view,
            cursor,
            lookup,
            controls,
            farming_field(game, progress).is_some(),
        );
    } else if view.chapter == Chapter::Kitchen {
        chef::draw(&mut canvas, &layout, view, game, chart_cursor);
    } else if view.chapter == Chapter::Artisan {
        let [bx, by, bw, _] = layout.board;
        let left = bx + 20.0 * s;
        canvas.text(left, by + 26.0 * s, "从农耕营地到工坊", ACTIVE);
        wrapped(
            &mut canvas,
            [left, by + 52.0 * s, bw - 40.0 * s, 0.0],
            "粮食、灌溉收成、水力制粉、大窑和批量木炭已备妥。采铁与试铜可以并行。",
            TEXT,
        );
        for (index, (title, note, achieved)) in [
            (
                "采集铁矿样",
                "用石镐采一块铁矿样。",
                progress.first_iron_sample.is_some(),
            ),
            (
                "试制铜凿",
                "试铸铜凿尖，装成铜凿，用它给去皮木开槽。",
                progress.first_copper_woodwork.is_some(),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = by + (110.0 + index as f32 * 72.0) * s;
            canvas.text(left, y, title, ACTIVE);
            canvas.text(
                bx + bw - 65.0 * s,
                y,
                if achieved { "已完成" } else { "待完成" },
                if achieved { ACTIVE } else { TEXT },
            );
            wrapped(
                &mut canvas,
                [left, y + 22.0 * s, bw - 40.0 * s, 0.0],
                note,
                TEXT,
            );
        }
    } else {
        draw_stone_chart(&mut canvas, &layout, view, progress, chart_cursor);
    }
    if view.detail {
        detail(
            &mut canvas,
            &layout,
            view.selected,
            progress,
            cursor,
            view.focused_item(),
            controls,
            &view.visible_stone_routes(progress),
            view.allow_cheats,
        );
    }
    canvas.vertices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stone_cards_use_current_items_for_icons_and_guide_links() {
        for node in NODES {
            assert!(!node.icon.is_retired(), "{}", node.title);
            let links = item_links(node.id);
            for (index, item) in links.iter().enumerate() {
                assert!(!item.is_retired(), "{} {item:?}", node.title);
                assert!(!links[..index].contains(item), "{} {item:?}", node.title);
            }
        }
        assert!(engine_core::grill_display_items().any(|i| i == node(Task::Meal).icon));
    }

    #[test]
    fn completion_toasts_animate_and_show_simultaneous_completions_in_order() {
        let now = Instant::now();
        let duration = CompletionToasts::SLIDE * 2 + CompletionToasts::HOLD;
        let mut toasts = CompletionToasts::default();
        toasts.enqueue([Sowing, KilnFired]);

        assert_eq!(toasts.frame(now), Some((Sowing, 0.0, true)));
        let (task, amount, start) = toasts.frame(now + CompletionToasts::SLIDE / 2).unwrap();
        assert_eq!(task, Sowing);
        assert!((0.0..1.0).contains(&amount));
        assert!(!start);
        assert_eq!(
            toasts.frame(now + CompletionToasts::SLIDE),
            Some((Sowing, 1.0, false))
        );
        assert_eq!(toasts.frame(now + duration), Some((KilnFired, 0.0, true)));
        assert!(toasts.frame(now + duration * 2).is_none());
    }

    #[test]
    fn chapter_buttons_and_graduation_lists_never_share_a_row() {
        for size in [(640, 480), (1280, 720), (2304, 1440)] {
            for height in [355.0, 375.0, 470.0, 620.0] {
                let mut l = Layout::new(size);
                l.sidebar[3] = height * l.scale;
                let [_, y, _, h] = l.chapter(Chapter::ALL.len() - 1);
                assert!(h > 15.0 * l.scale && y + h < l.graduation_heading());
                let [_, top, _, h] = l.graduation(Task::T0_GRADUATION.len() - 1);
                assert!(top + h < l.filter()[1]);
                let bottom = l.graduation(0)[1]
                    + engine_core::FarmingTask::GRADUATION.len() as f32 * 14.0 * l.scale;
                assert!(bottom < l.field_button(0)[1]);
            }
        }
    }

    #[test]
    fn t2_chapter_uses_five_farm_milestones_and_needs_no_mining_record() {
        let at = Some(BlockPosition([3, 2, 1]));
        let mut saved = serde_json::to_value(StoneAgeProgress::default()).unwrap();
        saved["checkpoints"] = serde_json::json!(1u64 << Task::TameAnimal as u8);
        let mut progress: StoneAgeProgress = serde_json::from_value(saved).unwrap();
        progress.first_fired_kiln = at;
        progress.first_pottery = at;
        progress.first_small_kiln_bricks = at;
        progress.first_grain_storage = at;
        progress.first_powered_product = at;
        progress.first_sprinkler_delivery = at;
        assert!(!Chapter::visible(&progress).contains(&Chapter::Artisan));
        progress.first_milled_flour = at;
        progress.first_large_charcoal = at;
        progress.first_fired_grain_jar = at;
        let mut stored = serde_json::to_value(&progress).unwrap();
        stored["farming_events"] = serde_json::json!(["Reserve", "Irrigated"]);
        let progress = serde_json::from_value(stored).unwrap();
        assert!(Chapter::visible(&progress).contains(&Chapter::Artisan));
        let mut view = View::default();
        view.select_chapter(Chapter::Artisan, &progress);
        assert_eq!(view.chapter, Chapter::Artisan);
    }

    #[test]
    fn farming_handoff_can_locate_fallow_or_unloaded_fields_but_skips_removed_ones() {
        use engine_core::content::{DIRT, FARMLAND};

        let game = Game::stone_age_world(1122);
        let [x, y, z] = game.player().feet.map(|axis| axis.floor() as i32);
        let field = BlockPosition([x, y, z]);
        let soil = BlockPosition([x, y - 1, z]);
        let mut progress = StoneAgeProgress::default();
        assert_eq!(farming_field(&game, &progress), None);

        progress.first_sown = Some(field);
        let with_soil = |state| {
            let mut snapshot = game.snapshot();
            let (page, cell) = soil.split();
            snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = state;
            Game::restore(snapshot).unwrap()
        };
        assert_eq!(farming_field(&with_soil(FARMLAND), &progress), Some(field));
        assert_eq!(farming_field(&with_soil(DIRT), &progress), None);

        let far_field = BlockPosition([x + 1024, y, z]);
        progress.first_sown = Some(far_field);
        assert_eq!(farming_field(&game, &progress), Some(far_field));
    }

    #[test]
    fn map_covers_all_tasks_and_hides_t1_until_all_graduation_events() {
        assert!(
            Task::ALL.into_iter().all(|task| NODES
                .iter()
                .filter(|node| node.id == task.into())
                .count()
                == 1)
        );
        let mut progress = StoneAgeProgress::default();
        let mut book = View::default();
        book.select_chapter(Chapter::Farming, &progress);
        assert_eq!(book.chapter, Chapter::Start);
        assert!(!Chapter::visible(&progress).contains(&Chapter::Farming));
        let size = (1280, 800);
        let [x, y] = center(Layout::new(size).chapter(3));
        let t1_tab = PhysicalPosition::new(f64::from(x), f64::from(y));
        assert_eq!(click_at(size, t1_tab, &book, &progress), Click::None);

        book.select_chapter(Crops, &progress);
        assert!(book.viewing_cultivation());
        assert_eq!(book.selected_crop(), engine_core::CropKind::Wheat);
        assert_eq!(book.current(&progress), None);
        assert!(progress.first_sown.is_none());
        let kiln = Some(engine_core::BlockPosition([4, 1, 4]));
        progress.first_pottery = kiln;
        assert!(!Chapter::visible(&progress).contains(&Chapter::Farming));
        progress.first_pottery = None;
        progress.first_fired_kiln = kiln;
        assert!(!Chapter::visible(&progress).contains(&Chapter::Farming));
        progress.first_pottery = kiln;
        assert!(!Chapter::visible(&progress).contains(&Chapter::Farming));
        let mut saved = serde_json::to_value(&progress).unwrap();
        saved["checkpoints"] = serde_json::json!(1u64 << Task::TameAnimal as u8);
        progress = serde_json::from_value(saved).unwrap();
        assert!(!progress.complete());
        progress.first_small_kiln_bricks = kiln;
        book.select_chapter(Chapter::Start, &progress);
        assert_eq!(
            click_at(size, t1_tab, &book, &progress),
            Click::Chapter(Chapter::Farming)
        );
        book.select_chapter(Chapter::Farming, &progress);
        assert_eq!(book.chapter, Chapter::Farming);
    }

    #[test]
    fn start_topics_and_confirmation_have_separate_actions() {
        let size = (984, 748);
        let layout = Layout::new(size);
        let progress = StoneAgeProgress::default();
        let book = View {
            intro_selected: IntroTopic::Wet,
            show_status_guide: true,
            ..View::default()
        };
        assert_eq!(book.chapter, Chapter::Start);
        for (index, topic) in intro_topics(true).iter().copied().enumerate() {
            let [x, y] = center(layout.intro_row(intro_index(index)));
            let cursor = PhysicalPosition::new(f64::from(x), f64::from(y));
            assert_eq!(click_at(size, cursor, &book, &progress), Click::Read(topic));
        }
        let [x, y] = center(layout.intro_confirm());
        let cursor = PhysicalPosition::new(f64::from(x), f64::from(y));
        assert_eq!(
            click_at(size, cursor, &book, &progress),
            Click::ConfirmRead(IntroTopic::Wet)
        );
    }

    #[test]
    fn t0_reveals_actual_prerequisites_and_keeps_early_branch_results() {
        let completed = |tasks: &[Task]| {
            tasks
                .iter()
                .fold(0, |bits, &task| bits | (1_u64 << task as u8))
        };
        let visible = |bits, task: Task| reveal_stone(bits) & stone_bit(task) != 0;
        assert_eq!(reveal_stone(0), stone_bit(Tool));
        let early = completed(&[StockTroughs, T0Manure, ButcherLeather]);
        assert_eq!(reveal_stone(early), reveal_stone(0));
        let pen = early | completed(&[Tool, Workbench, Pen, TameAnimal]);
        assert!(visible(pen, StockTroughs));
        assert!(visible(pen, T0Manure));
        assert!(!visible(pen, ButcherLeather));
        assert!(!visible(pen, T0Waterskin));
        let leather = pen | completed(&[WoodStock, Knife]);
        assert!(visible(leather, T0Waterskin));
        assert!(visible(leather, SieveReady));
        let fire = completed(&[Tool, Workbench, FireStarter, Campfire]);
        assert!(!visible(fire, Water));
        assert!(visible(fire, WoodCup));
        assert!(visible(fire | completed(&[CookingRack]), Water));
        assert!(
            NODES
                .iter()
                .filter(|entry| entry.chapter == StoneAge)
                .all(|entry| reveal_stone(u64::MAX) & stone_bit(entry.id) != 0)
        );

        let progress = StoneAgeProgress::default();
        let mut view = View::default();
        view.select_chapter(StoneAge, &progress);
        let size = (1280, 720);
        view.fit(size, &progress);
        let layout = Layout::new(size);
        let [x, y] = center(layout.graduation(0));
        let point = PhysicalPosition::new(x as f64, y as f64);
        assert_eq!(click_at(size, point, &view, &progress), Click::None);
        assert!(view.visible(&progress).all(|entry| entry.id == Tool.into()));
        assert!(view.visible_stone_routes(&progress).is_empty());
    }

    #[test]
    fn task_modal_dismisses_without_moving_the_chart_or_opening_a_chapter() {
        let size = (1280, 800);
        let layout = Layout::new(size);
        let progress = StoneAgeProgress::default();
        let mut view = View::default();
        view.select_chapter(StoneAge, &progress);
        view.stone_revealed = reveal_stone(u64::MAX);
        view.fit(size, &progress);
        let [x, y] = center(layout.node(&view, node(KilnFired).point));
        let anchor = PhysicalPosition::new(f64::from(x), f64::from(y));
        view.zoom_at(size, anchor, 1.0);
        assert_eq!(
            click_at(size, anchor, &view, &progress),
            Click::Task(KilnFired.into())
        );

        let position = layout.node(&view, node(KilnFired).point);
        view.select(KilnFired);
        for (index, &item) in item_links(KilnFired).iter().enumerate() {
            let [x, y] = center(layout.item_slot(index));
            let cursor = PhysicalPosition::new(f64::from(x), f64::from(y));
            assert_eq!(
                click_at(size, cursor, &view, &progress),
                Click::Lookup(item)
            );
            assert_eq!(view.lookup_target(size, Some(cursor)), Some(item));
        }
        view.move_item_selection(true);
        assert_eq!(view.focused_item(), Some(Item::KilnCore));
        let [x, y] = center(layout.chapter(0));
        let outside = PhysicalPosition::new(f64::from(x), f64::from(y));
        assert_eq!(click_at(size, outside, &view, &progress), Click::Back);
        view.start_drag(anchor);
        view.drag_to(size, outside);
        view.zoom_at(size, anchor, 3.0);
        assert_eq!(layout.node(&view, node(KilnFired).point), position);

        view.detail = false;
        assert_eq!(
            click_at(size, anchor, &view, &progress),
            Click::Task(KilnFired.into())
        );
    }

    #[test]
    fn t0_graph_keeps_the_approved_tasks_and_navigation() {
        let nodes: Vec<_> = NODES
            .iter()
            .filter(|entry| entry.chapter == StoneAge)
            .collect();
        let routes = stone_routes(StoneAge);
        let links = |from: Task, to: Task| routes.iter().any(|r| r.from == from && r.to == to);
        assert_eq!(nodes.len(), 41);
        assert_eq!(routes.len(), 44);
        assert!(links(CookingRack, Water));
        assert!(links(ScreenSand, KilnParts));
        assert!(links(ScreenClay, WareMade));
        assert!(links(TameAnimal, StockTroughs));
        assert!(links(StockTroughs, BreedAnimals));
        assert!(links(StockTroughs, CollectNestEgg));
        assert!(links(StockTroughs, T0Manure));
        assert!(links(ButcherLeather, T0Waterskin));
        assert!(links(Workbench, FoldingShelter));
        assert!(links(Sowing, HarvestCrop));
        assert!(item_links(KilnParts).contains(&Item::WetAdobe));
        assert!(item_links(KilnParts).contains(&Item::KilnCore));
        assert_eq!(node(Sowing).chapter, StoneAge);
        assert_eq!(node(HarvestCrop).chapter, StoneAge);
        assert!(nodes.iter().all(|node| {
            matches!(node.frame, TaskFrame::Graduation) == Task::T0_GRADUATION.contains(&node.id)
        }));
        for route in routes {
            let start = node(route.from).point;
            let end = node(route.to).point;
            assert!(route.points.len() >= 2);
            for (axis, &center) in start.iter().enumerate() {
                assert!((route.points[0][axis] - center).abs() <= 60.0);
            }
            for (axis, &center) in end.iter().enumerate() {
                assert!((route.points.last().unwrap()[axis] - center).abs() <= 60.0);
            }
            for card in nodes.iter().filter(|card| !route.touches(card.id)) {
                let [x, y] = card.point;
                let card_and_label = [x - 34.0, y - 34.0, 68.0, 82.0];
                assert!(
                    route.points.windows(2).all(|edge| {
                        clipped_segment(card_and_label, edge[0], edge[1]).is_none()
                    }),
                    "a route runs through {}",
                    card.title,
                );
            }
        }
    }

    #[test]
    fn fit_includes_the_straight_main_route_and_its_branches() {
        let progress = StoneAgeProgress::default();
        let mut view = View::default();
        view.select_chapter(StoneAge, &progress);
        view.stone_revealed = reveal_stone(u64::MAX);
        for size in [(320, 240), (984, 748), (1855, 1190)] {
            let layout = Layout::new(size);
            view.fit(size, &progress);
            assert!(
                view.visible(&progress)
                    .all(|entry| layout.node_fits(layout.node(&view, entry.point)))
            );
        }
        let main = [
            Tool, Workbench, WoodStock, Knife, SieveReady, ScreenSand, KilnParts, KilnBuilt,
            KilnFired, Pottery,
        ];
        assert!(main.windows(2).all(|pair| {
            let first = node(pair[0]).point;
            let second = node(pair[1]).point;
            first[0] < second[0] && first[1] == second[1]
        }));
    }

    #[test]
    fn node_hits_move_with_pan_and_zoom() {
        let size = (1280, 800);
        let progress = StoneAgeProgress::default();
        let mut book = View::default();
        book.select_chapter(StoneAge, &progress);
        let layout = Layout::new(size);
        let [x, y] = center(layout.node(&book, node(Tool).point));
        let cursor = PhysicalPosition::new(f64::from(x), f64::from(y));
        assert_eq!(
            click_at(size, cursor, &book, &progress),
            Click::Task(Tool.into())
        );
        book.zoom_at(size, cursor, 1.0);
        assert_eq!(
            click_at(size, cursor, &book, &progress),
            Click::Task(Tool.into())
        );
        book.start_drag(cursor);
        book.drag_to(
            size,
            PhysicalPosition::new(cursor.x + 65.0, cursor.y + 45.0),
        );
        book.release_drag();
        let [x, y] = center(layout.node(&book, node(Tool).point));
        assert_eq!(
            click_at(
                size,
                PhysicalPosition::new(f64::from(x), f64::from(y)),
                &book,
                &progress
            ),
            Click::Task(Tool.into())
        );
    }
}
