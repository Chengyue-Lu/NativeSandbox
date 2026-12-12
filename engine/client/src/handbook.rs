use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use engine_core::{
    BlockPosition, BlockSample, Game, IntroTopic, StatusKind, StoneAgeProgress,
    StoneAgeTask as Task,
    content::{Item, is_farmland},
};
use winit::dpi::PhysicalPosition;

use super::{ACTIVE, Canvas, MUTED, TEXT, guide_theme as theme, inside, status_info};

#[path = "handbook/farming.rs"]
pub(crate) mod farming;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Chapter {
    #[default]
    Start,
    StoneAge,
    Crops,
    Farming,
    Artisan,
}

impl Chapter {
    const ALL: [Self; 5] = [
        Self::Start,
        Self::StoneAge,
        Self::Crops,
        Self::Farming,
        Self::Artisan,
    ];

    fn visible(progress: &StoneAgeProgress) -> &'static [Self] {
        if progress.farming_complete() {
            &Self::ALL
        } else if progress.complete() {
            &Self::ALL[..4]
        } else {
            &Self::ALL[..3]
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Start => "开始",
            Self::StoneAge => "T0 石器时代",
            Self::Crops => "农作物",
            Self::Farming => "T1 农耕",
            Self::Artisan => "T2 匠作",
        }
    }
}

struct Node {
    task: Task,
    chapter: Chapter,
    point: [f32; 2],
    title: &'static str,
    icon: Item,
}

use Chapter::{Crops, StoneAge};
use Task::*;
const NODES: [Node; Task::ALL.len()] = [
    Node {
        task: Tool,
        chapter: StoneAge,
        point: [0.0, 0.0],
        title: "做一件小石工具",
        icon: Item::CrudeStoneTool,
    },
    Node {
        task: Workbench,
        chapter: StoneAge,
        point: [106.0, 0.0],
        title: "雕一张工作台",
        icon: Item::CraftingTable,
    },
    Node {
        task: WoodStock,
        chapter: StoneAge,
        point: [212.0, 0.0],
        title: "加工第一批木材",
        icon: Item::Lumber,
    },
    Node {
        task: Knife,
        chapter: StoneAge,
        point: [318.0, 0.0],
        title: "做一把小石刀",
        icon: Item::StoneKnife,
    },
    Node {
        task: SieveReady,
        chapter: StoneAge,
        point: [636.0, 0.0],
        title: "搭架装筛网",
        icon: Item::SieveFrame,
    },
    Node {
        task: ScreenSand,
        chapter: StoneAge,
        point: [742.0, 0.0],
        title: "筛出第一份细砂",
        icon: Item::SievedSand,
    },
    Node {
        task: KilnParts,
        chapter: StoneAge,
        point: [848.0, 0.0],
        title: "备土坯与窑芯",
        icon: Item::KilnCore,
    },
    Node {
        task: KilnBuilt,
        chapter: StoneAge,
        point: [954.0, 0.0],
        title: "搭好第一座窑",
        icon: Item::FiredAdobe,
    },
    Node {
        task: KilnFired,
        chapter: StoneAge,
        point: [1060.0, 0.0],
        title: "首窑干烧定型",
        icon: Item::KilnCore,
    },
    Node {
        task: Pottery,
        chapter: StoneAge,
        point: [1166.0, 0.0],
        title: "烧成首件陶器",
        icon: Item::CeramicJar,
    },
    Node {
        task: ScreenClay,
        chapter: StoneAge,
        point: [742.0, -126.0],
        title: "筛出净黏土",
        icon: Item::SievedClay,
    },
    Node {
        task: WareMade,
        chapter: StoneAge,
        point: [848.0, -126.0],
        title: "塑第一件器坯",
        icon: Item::WetJar,
    },
    Node {
        task: WareDry,
        chapter: StoneAge,
        point: [954.0, -126.0],
        title: "晾干器坯",
        icon: Item::DryJar,
    },
    Node {
        task: ToolCollection,
        chapter: StoneAge,
        point: [0.0, 118.0],
        title: "收集一套石器",
        icon: Item::StonePick,
    },
    Node {
        task: FireStarter,
        chapter: StoneAge,
        point: [212.0, 118.0],
        title: "做一件引火具",
        icon: Item::FireDrill,
    },
    Node {
        task: Campfire,
        chapter: StoneAge,
        point: [318.0, 118.0],
        title: "点起火堆",
        icon: Item::Bark,
    },
    Node {
        task: Water,
        chapter: StoneAge,
        point: [424.0, 232.0],
        title: "烧第一杯水",
        icon: Item::BoiledWaterCup,
    },
    Node {
        task: Fishing,
        chapter: StoneAge,
        point: [106.0, 232.0],
        title: "用鱼叉捕鱼",
        icon: Item::StoneFishingSpear,
    },
    Node {
        task: CookingRack,
        chapter: StoneAge,
        point: [424.0, 118.0],
        title: "装上烤架",
        icon: Item::CookingRack,
    },
    Node {
        task: Meal,
        chapter: StoneAge,
        point: [530.0, 118.0],
        title: "做出一份热食",
        icon: Item::FishStew,
    },
    Node {
        task: Pen,
        chapter: StoneAge,
        point: [212.0, -126.0],
        title: "引动物入圈",
        icon: Item::FenceGate,
    },
    Node {
        task: TameAnimal,
        chapter: StoneAge,
        point: [318.0, -126.0],
        title: "第一次驯养",
        icon: Item::GrassFiber,
    },
    Node {
        task: ButcherLeather,
        chapter: StoneAge,
        point: [530.0, -126.0],
        title: "从家畜取得皮革",
        icon: Item::Leather,
    },
    Node {
        task: StockTroughs,
        chapter: StoneAge,
        point: [424.0, -252.0],
        title: "配齐食槽和水槽",
        icon: Item::FeedTrough,
    },
    Node {
        task: BreedAnimals,
        chapter: StoneAge,
        point: [530.0, -348.0],
        title: "繁殖第一只幼体",
        icon: Item::Wheat,
    },
    Node {
        task: CollectNestEgg,
        chapter: StoneAge,
        point: [530.0, -232.0],
        title: "收取第一枚鸡蛋",
        icon: Item::Egg,
    },
    Node {
        task: Charcoal,
        chapter: StoneAge,
        point: [424.0, 336.0],
        title: "烧制木炭",
        icon: Item::Charcoal,
    },
    Node {
        task: Refractory,
        chapter: StoneAge,
        point: [530.0, 336.0],
        title: "烧制高温砖",
        icon: Item::RefractoryBrick,
    },
    Node {
        task: ScreenGravel,
        chapter: StoneAge,
        point: [742.0, -252.0],
        title: "筛第一份沙砾",
        icon: Item::Gravel,
    },
    Node {
        task: FlintIgnition,
        chapter: StoneAge,
        point: [848.0, -252.0],
        title: "用燧石引火",
        icon: Item::Igniter,
    },
    Node {
        task: GatherSeed,
        chapter: Crops,
        point: [-115.0, -52.0],
        title: "收集野生种子",
        icon: Item::Seeds,
    },
    Node {
        task: Sowing,
        chapter: Crops,
        point: [0.0, -52.0],
        title: "种下第一株作物",
        icon: Item::Hoe,
    },
    Node {
        task: HarvestCrop,
        chapter: Crops,
        point: [115.0, -52.0],
        title: "收获第一株作物",
        icon: Item::Wheat,
    },
    Node {
        task: SeedTrip,
        chapter: Crops,
        point: [-115.0, 42.0],
        title: "把种源带回营地",
        icon: Item::SeedBag,
    },
];

#[derive(Clone, Copy)]
enum TaskFrame {
    Main,
    Side,
    Graduation,
}

impl TaskFrame {
    fn for_task(task: Task) -> Self {
        match task {
            task if Task::T0_GRADUATION.contains(&task) => Self::Graduation,
            task if Task::T0_REQUIRED.contains(&task) => Self::Main,
            _ => Self::Side,
        }
    }

    fn color(self) -> [f32; 4] {
        match self {
            Self::Main => [0.69, 0.53, 0.27, 1.0],
            Self::Side => [0.28, 0.43, 0.61, 1.0],
            Self::Graduation => [0.35, 0.64, 0.48, 1.0],
        }
    }

    fn draw(self, canvas: &mut Canvas, area @ [x, y, w, h]: Rect, color: [f32; 4]) {
        let s = canvas.scale;
        match self {
            Self::Main => canvas.rect(x, y, w, h, color),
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

fn node(task: Task) -> &'static Node {
    NODES
        .iter()
        .find(|n| n.task == task)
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
    pub selected: Task,
    detail_item: Option<usize>,
    pub intro_selected: IntroTopic,
    pub detail: bool,
    pub chapter: Chapter,
    pub farming: farming::View,
    pub return_to_capture: bool,
    favorites_only: bool,
    center: [f32; 2],
    zoom: f32,
    drag: Option<PhysicalPosition<f64>>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            open: false,
            selected: Tool,
            detail_item: None,
            intro_selected: IntroTopic::Basics,
            detail: false,
            chapter: Chapter::default(),
            farming: farming::View::default(),
            return_to_capture: false,
            favorites_only: false,
            center: [0.0; 2],
            zoom: 1.0,
            drag: None,
        }
    }
}

impl View {
    pub fn farming_key(&mut self, key: winit::keyboard::KeyCode) -> bool {
        self.chapter == Chapter::Farming && self.farming.key(key)
    }

    fn visible<'a>(
        &self,
        progress: &'a StoneAgeProgress,
    ) -> impl Iterator<Item = &'static Node> + Clone + use<'a> {
        let chapter = self.chapter;
        let favorites = self.favorites_only;
        NODES.iter().filter(move |entry| {
            entry.chapter == chapter && (!favorites || progress.favorite(entry.task))
        })
    }

    pub fn current(&self, progress: &StoneAgeProgress) -> Option<Task> {
        if self.detail {
            return Some(self.selected);
        }
        let mut visible = self.visible(progress);
        visible
            .clone()
            .find(|n| n.task == self.selected)
            .or_else(|| visible.next())
            .map(|n| n.task)
    }

    pub fn select_chapter(&mut self, chapter: Chapter, progress: &StoneAgeProgress) {
        if !Chapter::visible(progress).contains(&chapter) {
            return;
        }
        self.chapter = chapter;
        self.detail = false;
        self.reset();
        if let Some(task) = self.current(progress) {
            self.selected = task;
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

    pub fn select(&mut self, task: Task) {
        let chapter = node(task).chapter;
        if self.chapter != chapter {
            self.chapter = chapter;
            self.reset();
        }
        self.release_drag();
        self.selected = task;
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
        if self.chapter == Chapter::Start {
            let topics = IntroTopic::ALL;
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
            .position(|n| n.task == self.selected)
            .unwrap_or(0);
        let step = if forward { 1 } else { visible.len() - 1 };
        self.selected = visible[(index + step) % visible.len()].task;
    }

    pub fn toggle_filter(&mut self) {
        if matches!(self.chapter, Chapter::Start | Chapter::Farming) {
            return;
        }
        self.favorites_only = !self.favorites_only;
        self.detail = false;
    }

    pub fn reset(&mut self) {
        self.center = match self.chapter {
            StoneAge => [-232.0, -22.0],
            Chapter::Farming => farming::START_CENTER,
            _ => [0.0; 2],
        };
        self.zoom = 1.0;
        self.release_drag();
    }

    pub fn fit(&mut self, size: (u32, u32)) {
        let layout = Layout::new(size);
        let [low, high] = chart_bounds(self.chapter);
        let width = high[0] - low[0] + 100.0;
        let height = high[1] - low[1] + 120.0;
        let viewport = if self.chapter == Chapter::Farming {
            farming::map_area(&layout)
        } else {
            layout.board
        };
        let scale = (viewport[2] / width).min(viewport[3] / height);
        self.zoom = (scale / layout.chart_scale(self.chapter)).clamp(0.25, 1.4);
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
            let scale = Layout::new(size).chart_scale(self.chapter) * self.zoom;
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
            || self.chapter == Chapter::Start
            || (self.chapter == Chapter::Farming
                && (self.farming.modal_open() || !inside(farming::map_area(&layout), cursor)))
            || !inside(layout.board, cursor)
        {
            return;
        }
        let mid = center(layout.board);
        let offset = [cursor.x as f32 - mid[0], cursor.y as f32 - mid[1]];
        let old = self.zoom;
        self.zoom = (old * 1.18_f32.powf(lines.clamp(-3.0, 3.0))).clamp(0.25, 2.15);
        let adjustment = (self.zoom.recip() - old.recip()) / layout.chart_scale(self.chapter);
        self.shift_center(offset.map(|axis| axis * adjustment));
    }

    fn shift_center(&mut self, delta: [f32; 2]) {
        let [low, high] = chart_bounds(self.chapter);
        self.center = std::array::from_fn(|i| {
            (self.center[i] + delta[i]).clamp(-high[i] - 150.0, -low[i] + 150.0)
        });
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Click {
    Chapter(Chapter),
    Farming(farming::Pick),
    FarmingHome,
    Task(Task),
    Read(IntroTopic),
    ConfirmRead(IntroTopic),
    Favorite,
    Filter,
    Fit,
    Action,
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
        let s = super::gui_scale(normal).min(height / 410.0);
        let side = 164.0 * s;
        let modal_w = (466.0 * s).min(width - 24.0 * s);
        let modal_h = (358.0 * s).min(height - 24.0 * s);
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
        let pitch = (30.0 * s).min((h - 26.0 * s) / IntroTopic::ALL.len() as f32);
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

    fn intro_confirm(&self) -> Rect {
        let [x, y, w, h] = self.intro_detail();
        let s = self.scale;
        [x + w - 96.0 * s, y + h - 40.0 * s, 83.0 * s, 27.0 * s]
    }

    fn chart_scale(&self, chapter: Chapter) -> f32 {
        let [width, height] = match chapter {
            StoneAge => [520.0, 384.0],
            Chapter::Farming => [960.0, 845.0],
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
        [
            x + 8.0 * s,
            y + (14.0 + index as f32 * 36.0) * s,
            w - 16.0 * s,
            30.0 * s,
        ]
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

    fn close(&self) -> Rect {
        let s = self.scale;
        [self.width - 70.0 * s, 13.0 * s, 55.0 * s, 28.0 * s]
    }

    fn back(&self) -> Rect {
        let [x, y, w, _] = self.detail;
        let s = self.scale;
        [x + w - 60.0 * s, y + 12.0 * s, 48.0 * s, 24.0 * s]
    }

    fn favorite(&self) -> Rect {
        let [x, y, _, h] = self.detail;
        let s = self.scale;
        [x + 12.0 * s, y + h - 39.0 * s, 78.0 * s, 27.0 * s]
    }

    fn action(&self) -> Rect {
        let [x, y, w, h] = self.detail;
        let s = self.scale;
        [x + w - 136.0 * s, y + h - 39.0 * s, 124.0 * s, 27.0 * s]
    }

    fn node_fits(&self, [x, y, w, h]: Rect) -> bool {
        let [bx, by, bw, bh] = self.board;
        let s = self.scale;
        x >= bx + 3.0 * s
            && x + w <= bx + bw - 3.0 * s
            && y >= by + 3.0 * s
            && y + h + 12.0 * s <= by + bh - 3.0 * s
    }

    fn chart_point(&self, view: &View, point: [f32; 2]) -> [f32; 2] {
        let scale = self.chart_scale(view.chapter) * view.zoom;
        let mid = center(self.board);
        std::array::from_fn(|i| mid[i] + (point[i] + view.center[i]) * scale)
    }

    fn node(&self, view: &View, entry: &Node) -> Rect {
        let s = self.chart_scale(view.chapter) * view.zoom;
        let [x, y] = self.chart_point(view, entry.point);
        [x - 18.0 * s, y - 18.0 * s, 36.0 * s, 36.0 * s]
    }

    fn item_slot(&self, index: usize) -> Rect {
        let [x, y, _, _] = self.detail;
        let s = self.scale;
        [
            x + (16.0 + index as f32 * 33.0) * s,
            y + 198.0 * s,
            28.0 * s,
            28.0 * s,
        ]
    }

    fn item_at(&self, task: Task, cursor: PhysicalPosition<f64>) -> Option<Item> {
        item_links(task)
            .iter()
            .enumerate()
            .find_map(|(index, &item)| inside(self.item_slot(index), cursor).then_some(item))
    }

    fn graduation(&self, index: usize) -> Rect {
        let [x, y, w, _] = self.sidebar;
        let s = self.scale;
        [
            x + 8.0 * s,
            y + (215.0 + index as f32 * 26.0) * s,
            w - 16.0 * s,
            22.0 * s,
        ]
    }

    fn link(&self, index: usize) -> Rect {
        let [x, y, w, h] = self.detail;
        let s = self.scale;
        [
            x + 12.0 * s,
            y + h - (74.0 + index as f32 * 26.0) * s,
            w - 24.0 * s,
            22.0 * s,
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

fn chart_bounds(chapter: Chapter) -> [[f32; 2]; 2] {
    if chapter == Chapter::Farming {
        return farming::bounds();
    }
    let points = NODES
        .iter()
        .filter(|node| node.chapter == chapter)
        .map(|node| node.point);
    points.fold([[0.0_f32; 2]; 2], |[low, high], point| {
        [
            std::array::from_fn(|i| low[i].min(point[i])),
            std::array::from_fn(|i| high[i].max(point[i])),
        ]
    })
}

fn prerequisites(task: Task) -> &'static [Task] {
    match task {
        Workbench | ToolCollection => &[Tool],
        WoodStock | FireStarter | Fishing | Pen => &[Workbench],
        Knife => &[WoodStock],
        TameAnimal => &[Pen],
        ButcherLeather => &[TameAnimal, Knife],
        StockTroughs => &[TameAnimal],
        BreedAnimals | CollectNestEgg => &[StockTroughs],
        SieveReady => &[ButcherLeather],
        ScreenSand | ScreenClay | ScreenGravel => &[SieveReady],
        KilnParts => &[ScreenSand],
        WareMade => &[ScreenClay],
        KilnBuilt => &[KilnParts],
        KilnFired => &[KilnBuilt, FireStarter],
        WareDry => &[WareMade],
        Pottery => &[KilnFired, WareDry],
        Campfire | Charcoal => &[FireStarter],
        CookingRack | Water => &[Campfire],
        Meal => &[CookingRack],
        Refractory => &[Charcoal],
        Sowing | SeedTrip => &[GatherSeed],
        HarvestCrop => &[Sowing],
        FlintIgnition => &[ScreenGravel],
        _ => &[],
    }
}

pub(crate) fn click_at(
    size: (u32, u32),
    cursor: PhysicalPosition<f64>,
    view: &View,
    progress: &StoneAgeProgress,
) -> Click {
    let layout = Layout::new(size);
    if view.detail {
        return modal_click(&layout, cursor, view.selected, progress);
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
        return IntroTopic::ALL
            .into_iter()
            .enumerate()
            .find_map(|(index, topic)| {
                inside(layout.intro_row(index), cursor).then_some(Click::Read(topic))
            })
            .unwrap_or(Click::None);
    }
    if view.chapter == StoneAge
        && let Some(task) = Task::T0_GRADUATION
            .into_iter()
            .enumerate()
            .find_map(|(i, task)| inside(layout.graduation(i), cursor).then_some(task))
    {
        return Click::Task(task);
    }
    if view.chapter == Chapter::Artisan {
        return Click::None;
    }
    if inside(layout.filter(), cursor) && view.chapter != Chapter::Farming {
        return Click::Filter;
    }
    if view.chapter == Chapter::Farming {
        return if inside(layout.fit(), cursor) {
            Click::Fit
        } else if inside(farming::home_button(&layout), cursor) {
            Click::FarmingHome
        } else if farming::entry_at(&layout, view, cursor) {
            Click::Action
        } else if let Some(pick) = view.farming.click(&layout, view, cursor) {
            Click::Farming(pick)
        } else if inside(farming::map_area(&layout), cursor) {
            Click::Pan
        } else {
            Click::None
        };
    }
    if inside(layout.fit(), cursor) {
        return Click::Fit;
    }
    if !inside(layout.board, cursor) {
        return Click::None;
    }
    view.visible(progress)
        .find_map(|n| {
            let rect = layout.node(view, n);
            (layout.node_fits(rect) && inside(rect, cursor)).then_some(Click::Task(n.task))
        })
        .unwrap_or(Click::Pan)
}

fn modal_click(
    layout: &Layout,
    cursor: PhysicalPosition<f64>,
    task: Task,
    progress: &StoneAgeProgress,
) -> Click {
    if !inside(layout.detail, cursor) || inside(layout.back(), cursor) {
        return Click::Back;
    }
    if inside(layout.favorite(), cursor) {
        return Click::Favorite;
    }
    if let Some(item) = layout.item_at(task, cursor) {
        return Click::Lookup(item);
    }
    if action_label(task, progress).is_some() && inside(layout.action(), cursor) {
        return Click::Action;
    }
    prerequisites(task)
        .iter()
        .copied()
        .enumerate()
        .find_map(|(i, prerequisite)| {
            inside(layout.link(i), cursor).then_some(Click::Task(prerequisite))
        })
        .unwrap_or(Click::None)
}

fn item_links(task: Task) -> &'static [Item] {
    match task {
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
            Item::Pebble,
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
            Item::RoastedFishFillet,
            Item::Porridge,
            Item::FishStew,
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
        KilnFired => &[Item::KilnCore, Item::Log, Item::Bark, Item::FireDrill],
        WareMade => &[
            Item::SievedClay,
            Item::SievedSand,
            Item::WetJar,
            Item::WetPot,
        ],
        WareDry => &[Item::WetJar, Item::DryJar, Item::WetPot, Item::DryPot],
        Pottery => &[
            Item::KilnCore,
            Item::DryJar,
            Item::DryPot,
            Item::CeramicJar,
            Item::CeramicPot,
            Item::Charcoal,
        ],
        Charcoal => &[Item::Log, Item::DryGrass, Item::FireDrill, Item::Charcoal],
        Refractory => &[
            Item::DryBrick,
            Item::Charcoal,
            Item::KilnCore,
            Item::RefractoryBrick,
        ],
        ToolCollection => &StoneAgeProgress::COLLECTIBLE_STONE_TOOLS,
        GatherSeed | SeedTrip => &[Item::Seeds, Item::SeedBag],
        Sowing => &[Item::Hoe, Item::Seeds, Item::Farmland],
        HarvestCrop => &[Item::Wheat, Item::Seeds],
        SeedSaving | FruitPlate | Crossbreeding => &[],
    }
}

fn action_label(task: Task, progress: &StoneAgeProgress) -> Option<&'static str> {
    matches!(task, GatherSeed | SeedTrip)
        .then_some("地图定位")
        .filter(|_| progress.foraged_seed().is_some())
}

fn steps(task: Task) -> &'static [&'static str] {
    match task {
        Tool => &[
            "打树叶找木棍，挖沙或沙砾找小石头，采草或蕨拿植物纤维。有工具后也可加工树皮取纤维。",
            "在合成格点产物下单，计时结束后再次点击领取。",
        ],
        Workbench => &["把原木放在地上，用小石工具按住右键去皮，再对去皮木段按住右键雕成工作台。"],
        WoodStock => &[
            "把去皮木段加工成木材，再劈成同树种的木棍。",
            "有石斧后可从天然树干基部整伐，收原木和叶枝。也可用小石刀剪带芽叶枝，配木棍和植物纤维扦插。",
        ],
        Knife => &["小石刀可切皮革、割干草，也可雕木杯和木碗。"],
        ToolCollection => &["制作后领取或拾取石器即可登记，绿色图标表示已收集。"],
        Pen => &[
            "用栅栏和门围圈。牛羊可用纤维或干草引诱，猪用野果或根菜，鸡用种子。入圈后关门。",
            "也可用草绳右键牵引，空手右键解开。在门上能检查圈舍是否闭合。",
        ],
        TameAnimal => &[
            "关门后亲手喂食。牛羊吃植物纤维或干草，猪吃根菜或野果，鸡吃种子。",
            "准星指向动物会显示驯养状态。这是解锁 T1 的三项条件之一。",
        ],
        ButcherLeather => &[
            "持石屠刀对自养的成年牛、羊或猪按住右键。空手抱起胴体，挂到木架钩上。",
            "对挂起的胴体再次持刀按住右键，分切后拾取皮革供制筛网。",
        ],
        StockTroughs => &[
            "把两种槽放在闭合圈舍内。提桶从水源取水后倒进水槽。",
            "牛羊加干草捆，鸡加小麦或米粒，猪加马铃薯或胡萝卜。对准槽或圈门可查余量。",
        ],
        BreedAnimals => &[
            "在同一个圈里养两只同种已驯养成体，持续供食水并留出幼体空位。配对是定期判定，断供会暂停养育和幼体成长。",
        ],
        CollectNestEgg => {
            &["把鸡窝放在供着谷物和水的闭合鸡圈。成年鸡累计供养两分钟可产蛋，右键鸡窝收取。"]
        }
        FireStarter => &["简易引火具可点火堆、炭坑和陶窑。之后可换耐用的燧石引火器。"],
        Campfire => {
            &["持三根木棍对实心地面右键堆柴，放引火料后点燃。按 Shift 右键可回收剩余完整燃料。"]
        }
        CookingRack => {
            &["木支架安装到火堆上，可烤食材或挂陶锅。要从烧水切换到烤食物，先用空手取下热石。"]
        }
        Water => &[
            "持空木杯对准岸边可达的淡水取水。给火堆装烤架，先放小石头，再放生水杯。水开后空手取回。",
        ],
        Fishing => &["持石尖鱼叉对够得着的淡水鱼使用。整鱼能直接烤，也能分切处理。"],
        Meal => &["在烤架或陶锅做一份热食，熟成后领取。"],
        SieveReady => &["切好的皮革可编筛网。先放筛架，再持网右键装上，空手可取网。"],
        ScreenSand => &["持沙子或砂土对手筛按住右键。细砂落在筛架下，拾取后可制可塑土坯。"],
        ScreenClay => &["去浅水底挖黏土块，持原黏土对手筛按住右键。净黏土用于塑器坯。"],
        ScreenGravel => &["对手筛按住右键处理沙砾。每份都会掉小石头，另有机会得到燧石。"],
        FlintIgnition => &["装好燃料与引火料后，用燧石引火器点火。火堆、陶窑和炭坑都能登记。"],
        KilnParts => &[
            "先备十二块可塑土坯。制坯用完水后，空杯留在原格。",
            "用一块可塑土坯和一块木材做陶窑芯，剩下十一块可塑土坯留作窑壳。",
        ],
        KilnBuilt => &[
            "窑芯正面的指示会报告结构缺口。点击下方窑芯可查看图鉴里的整窑和分层图。",
            "在有遮雨的地方搭窑，便于阴干。",
        ],
        WareMade => &["第一炉可选罐坯或锅坯。先做湿坯，然后放下晾干。"],
        WareDry => &["湿坯要放在有支撑、能避雨的地方。对准查看进度，干透再收回备烧。"],
        KilnFired => &[
            "窑壳阴干变色后，在窑口装满两段原木，并放一份树皮或叶片。关面板后从外面点火。完成干烧并冷却后才装干器坯。",
        ],
        Pottery => &[
            "窑定型并冷却后装干坯，再从面板外点火。走木柴路线时记得升温过程中补柴。等成品冷却到可取。",
        ],
        Charcoal => &["挖一格浅坑，底和四壁留土。装原木和干草，点火后及时覆土，等冷却再取炭。"],
        Refractory => &["用木炭在定型小窑烧干砖坯，等成品冷却到可取。"],
        GatherSeed => &["在草地、林缘和河岸找野生植株。采到并拾取种子后，可从此处定位种源。"],
        SeedTrip => &["把野采种子带到最近一次雕成的工作台八格以内。"],
        Sowing => &["持锄右键耕地，再持种右键播种。水稻需要同一层紧邻水格。"],
        HarvestCrop => &["对准作物可看进度。等作物成熟再采收，留出同种种子，以便下一茬复播。"],
        SeedSaving | FruitPlate | Crossbreeding => &[],
    }
}

fn button(canvas: &mut Canvas, area @ [x, y, _, h]: Rect, label: &str, active: bool) {
    let s = canvas.scale;
    let down = canvas.button_surface(
        area,
        super::chrome::Button {
            hovered: super::chrome::hovered(area),
            selected: active,
            ..Default::default()
        },
    );
    canvas.text(
        x + 8.0 * s,
        y + h * 0.5 - 4.0 * s + down,
        label,
        if active { theme::HOVER } else { TEXT },
    );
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

fn route_bends(from: Task, to: Task) -> &'static [[f32; 2]] {
    match (from, to) {
        (Workbench, Pen) => &[[165.0, -126.0]],
        (TameAnimal, StockTroughs) => &[[378.0, -252.0]],
        (StockTroughs, BreedAnimals) => &[[482.0, -348.0]],
        (SieveReady, ScreenGravel) => &[[685.0, -64.0], [685.0, -252.0]],
        (FireStarter, KilnFired) => &[[266.0, 68.0], [1006.0, 68.0]],
        _ => &[],
    }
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

fn task_route(
    canvas: &mut Canvas,
    layout: &Layout,
    view: &View,
    from: Task,
    to: Task,
    color: [f32; 4],
) {
    let start = center(layout.node(view, node(from)));
    let target = layout.node(view, node(to));
    let end = center(target);
    let bends = route_bends(from, to);
    let last = bends
        .last()
        .map_or(start, |&point| layout.chart_point(view, point));
    let [dx, dy] = [end[0] - last[0], end[1] - last[1]];
    let length = dx.hypot(dy);
    if length < 1.0 {
        return;
    }
    let [ux, uy] = [dx / length, dy / length];
    let scale = canvas.scale;
    let setback = (target[2] * 0.5 / ux.abs()).min(target[3] * 0.5 / uy.abs()) + 3.0 * scale;
    let tip = [end[0] - ux * setback, end[1] - uy * setback];
    let foot = [tip[0] - ux * 5.0 * scale, tip[1] - uy * 5.0 * scale];
    let width = 2.5 * scale;
    let [x, y, w, h] = layout.board;
    let margin = 5.0 * scale;
    let clip = [x + margin, y + margin, w - 2.0 * margin, h - 2.0 * margin];
    let mut previous = start;
    for next in bends
        .iter()
        .map(|&point| layout.chart_point(view, point))
        .chain([tip])
    {
        if let Some([a, b]) = clipped_segment(clip, previous, next) {
            connector(canvas, a, b, color, scale * 0.65);
        }
        previous = next;
    }
    if layout.node_fits(target) && inside(clip, PhysicalPosition::new(tip[0] as f64, tip[1] as f64))
    {
        canvas.polygon(
            &[
                tip,
                [foot[0] - uy * width, foot[1] + ux * width],
                [foot[0] + uy * width, foot[1] - ux * width],
            ],
            color,
        );
    }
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

fn intro_title(topic: IntroTopic) -> &'static str {
    match topic {
        IntroTopic::Basics => "落地须知",
        IntroTopic::Vitals => "生存指标",
        topic => status_info::info(intro_status(topic).unwrap()).name,
    }
}

fn intro(
    canvas: &mut Canvas,
    game: &Game,
    layout: &Layout,
    view: &View,
    progress: &StoneAgeProgress,
    cursor: Option<PhysicalPosition<f64>>,
    controls: crate::bindings::Bindings,
) {
    use crate::bindings::Control;
    let s = layout.scale;
    for (index, topic) in IntroTopic::ALL.into_iter().enumerate() {
        let area @ [x, y, w, h] = layout.intro_row(index);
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
    let reserves;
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
        "{} 打开背包，{} 打开地图。查看物品或对准工位时，{lookups}",
        controls.caption(Control::Inventory),
        controls.caption(Control::Map)
    );
    let grammar = format!(
        "金边是主线，蓝边是选做，绿边切角是毕业任务。箭头指向后续步骤，完成玩法后自动打勾。任务详情可点物品图标查图鉴，{lookups}"
    );
    let blocks: [(&str, &str); 4] = match topic {
        IntroTopic::Basics => [
            (
                "开局",
                "进「T0 石器时代」查看路线。首次驯养、首窑定型和首件陶器三项齐备后，任务书自动开放 T1。",
            ),
            (
                "健康度与营养",
                "左上是健康度。蛋白质、脂肪、维生素和微量元素各有 0 至 20 点，最低项和四项均值取平均就是健康度。降到 6 或以下会营养不足。同类连吃到第四份，饱和度补充减半。按 Shift 悬停食物查看本份补给，点「生存指标」查看短板和搭配建议。",
            ),
            ("查资料", &information),
            ("怎么看任务格", &grammar),
        ],
        IntroTopic::Vitals => {
            let player = game.survival().expect("stone age handbook");
            let amounts @ [protein, fat, vitamins, trace] = player.nutrition();
            let lowest = if amounts == [protein; 4] {
                "四项持平".to_owned()
            } else {
                format!("最低项为{}", status_info::lowest_nutrients(amounts))
            };
            reserves = format!(
                "蛋白质 {protein}  脂肪 {fat}  维生素 {vitamins}  微量元素 {trace}。{lowest}。健康度 {:.1}。每清醒 6 个游戏小时，各项降 1 点。健康度不超过 6 时采掘耗时增加 15%，自然回血减半。",
                player.condition()
            );
            [
                (
                    "生命、食物和水",
                    "左下红条是生命，右下橙条是饱食度，橙条内的浅色层是饱和度，消耗时先扣饱和度。右上蓝条是水分。把生水煮开再喝。",
                ),
                ("当前营养", &reserves),
                (
                    "食物怎么搭配",
                    "主食搭配豆麦粥或花生，补蛋白质、脂肪和微量元素，果蔬补维生素。鱼、肉、蛋奶也能补蛋白质。家常饭补 10 饱食、10 饱和，四项营养随食材变化。",
                ),
                (
                    "偏食",
                    "面包、麦饼和纯麦粥算同类。连续吃同类，从第四份起饱和度补充减半，饱食和四项营养照常。换类或吃跨类配餐就能解除。喝水不计餐次，家常饭可连续吃。",
                ),
            ]
        }
        _ => {
            let info = status_info::info(intro_status(topic).unwrap());
            [
                ("触发", info.trigger),
                ("影响", info.effect),
                ("处理", info.remedy),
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

fn completion_condition(task: Task) -> &'static str {
    match task {
        Tool => "从合成产物格取出一件小石工具。",
        Workbench => "在世界中将去皮木段雕成一张工作台。",
        WoodStock => "取得第一份加工后的木材。",
        Knife => "制作并取出小石刀，或拾取一把小石刀。",
        SieveReady => "把皮革筛网装到已经放下的筛架上。",
        ScreenSand => "在手筛上处理完一份沙子或砂土，筛出细砂。",
        KilnParts => "取得陶窑芯。",
        KilnBuilt => "安好窑芯和全部十一块窑壳，结构通过检查。",
        ScreenClay => "在手筛上完成一份原黏土，得到净黏土。",
        WareMade => "用筛净黏土制成并取得湿罐坯或湿锅坯。",
        WareDry => "把罐坯或锅坯晾干，等到世界里的器坯变为干坯。",
        KilnFired => "完成一座完好陶窑的干烧定型。",
        Pottery => "完成陶罐或陶锅的正式烧制，并冷却到可取。",
        ToolCollection => "取得下方八种石器。",
        FireStarter => "取得简易引火具或燧石引火器。",
        Campfire => "将备好燃料和引火料的火堆点燃。",
        Water => "完成第一杯熟水的烧制。",
        Fishing => "用石尖鱼叉捕获一条鱼。",
        CookingRack => "把木支架装到火堆上。",
        Meal => "从火堆、烤架或陶锅取出第一份热食。",
        Pen => "引动物进入圈舍并成功关门。",
        TameAnimal => "在闭合圈舍首次喂食一只成年动物。",
        ButcherLeather => "分切自养牛、羊或猪的胴体，产出皮革。",
        StockTroughs => "让圈内家畜完成一轮食槽和水槽供给。",
        BreedAnimals => "从供应食水的圈舍得到第一只幼体。",
        CollectNestEgg => "从鸡窝右键收取一枚鸡蛋。",
        Charcoal => "从已冷却的炭坑收取第一批木炭。",
        Refractory => "烧成第一批高温砖并冷却到可取。",
        ScreenGravel => "用手筛完成一份沙砾。",
        FlintIgnition => "用燧石引火器成功点着一次火。",
        GatherSeed => "采下野生植株并拾起种子。",
        SeedTrip => "带着采得的种子返回工作台八格以内。",
        Sowing => "在一块耕地成功播下种子。",
        HarvestCrop => "收割第一株成熟的栽培作物。",
        SeedSaving | FruitPlate | Crossbreeding => "",
    }
}

fn detail(
    canvas: &mut Canvas,
    layout: &Layout,
    task: Task,
    progress: &StoneAgeProgress,
    cursor: Option<PhysicalPosition<f64>>,
    focused: Option<Item>,
    controls: crate::bindings::Bindings,
) {
    use crate::bindings::Control;
    let area @ [x, y, w, h] = layout.detail;
    let s = layout.scale;
    canvas.rect(
        0.0,
        0.0,
        layout.width,
        layout.height,
        [0.003, 0.006, 0.012, 0.70],
    );
    canvas.soft_rect(
        [x - 2.0 * s, y - 2.0 * s, w + 4.0 * s, h + 4.0 * s],
        5.0 * s,
        TaskFrame::for_task(task).color(),
    );
    canvas.guide_panel(area, [0.02, 0.031, 0.054, 1.0], 0.035);
    button(canvas, layout.back(), "关闭", false);
    canvas.catalog_icon(
        [x + 16.0 * s, y + 13.0 * s, 27.0 * s, 27.0 * s],
        node(task).icon,
    );
    canvas.scale = 1.3 * s;
    canvas.text(x + 50.0 * s, y + 21.0 * s, node(task).title, TEXT);
    canvas.scale = s;
    canvas.rect(x + 16.0 * s, y + 49.0 * s, w - 32.0 * s, s, theme::LINE);
    let done = progress.achieved(task);
    let status = if task == ToolCollection {
        let tools = StoneAgeProgress::COLLECTIBLE_STONE_TOOLS;
        let collected = tools
            .iter()
            .filter(|&&item| progress.collected_tool(item))
            .count();
        format!("已收集 {collected} / {}", tools.len())
    } else {
        if done { "已完成" } else { "待完成" }.to_owned()
    };
    let left = x + 16.0 * s;
    let text_width = w - 32.0 * s;
    canvas.text(left, y + 62.0 * s, "完成条件", ACTIVE);
    canvas.text(
        x + w - 16.0 * s - canvas.text_width(&status),
        y + 62.0 * s,
        &status,
        if done { theme::COMPLETE } else { MUTED },
    );
    let mut top = wrapped(
        canvas,
        [left, y + 80.0 * s, text_width, 0.0],
        completion_condition(task),
        TEXT,
    ) + 12.0 * s;
    canvas.text(left, top, "操作指引", ACTIVE);
    top += 18.0 * s;
    for (i, step) in steps(task).iter().enumerate() {
        canvas.text(left, top, &format!("{}.", i + 1), MUTED);
        top = wrapped(
            canvas,
            [left + 17.0 * s, top, text_width - 17.0 * s, 0.0],
            &controls.world_prompt(step),
            TEXT,
        ) + 6.0 * s;
    }
    let hovered = cursor
        .and_then(|cursor| layout.item_at(task, cursor))
        .or(focused);
    let items = item_links(task);
    if !items.is_empty() {
        let label = hovered
            .map(|item| crate::catalog_data::chinese_name(item).unwrap_or_else(|| item.label()))
            .unwrap_or("相关物品");
        canvas.text(left, y + 182.0 * s, label, ACTIVE);
        let help = format!(
            "点击查看   {} 获取   {} 用途",
            controls.caption(Control::Obtain),
            controls.caption(Control::Uses)
        );
        canvas.text(
            x + w - 16.0 * s - canvas.text_width(&help),
            y + 182.0 * s,
            &help,
            MUTED,
        );
        for (index, &item) in items.iter().enumerate() {
            let slot @ [ix, iy, _, _] = layout.item_slot(index);
            let collected = task == ToolCollection && progress.collected_tool(item);
            let tint = if hovered == Some(item) {
                theme::SELECTED
            } else {
                theme::SURFACE
            };
            canvas.soft_rect(
                slot,
                3.0 * s,
                if collected {
                    theme::COMPLETE
                } else {
                    theme::LINE
                },
            );
            canvas.soft_rect([ix + s, iy + s, 26.0 * s, 26.0 * s], 2.0 * s, tint);
            canvas.catalog_icon([ix + 4.0 * s, iy + 4.0 * s, 20.0 * s, 20.0 * s], item);
        }
    }
    if matches!(task, GatherSeed | SeedTrip)
        && let Some(seed) = progress.foraged_seed()
    {
        let [x0, y0, z0] = seed.source.0;
        canvas.text(
            x + 12.0 * s,
            top,
            &format!("种源  {x0}, {y0}, {z0}"),
            ACTIVE,
        );
    }
    for (i, prereq) in prerequisites(task).iter().enumerate() {
        let label = format!(
            "{}  {}",
            if progress.achieved(*prereq) {
                "已完成"
            } else {
                "前置"
            },
            node(*prereq).title
        );
        button(canvas, layout.link(i), &label, progress.achieved(*prereq));
    }
    button(
        canvas,
        layout.favorite(),
        if progress.favorite(task) {
            "取消收藏"
        } else {
            "收藏"
        },
        progress.favorite(task),
    );
    if let Some(label) = action_label(task, progress) {
        button(canvas, layout.action(), label, true);
    }
    canvas.rect(x + 12.0 * s, y + h - 49.0 * s, w - 24.0 * s, s, theme::LINE);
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
        ("工坊准备", 3, 3)
    } else {
        let tasks = NODES.iter().filter(|node| node.chapter == view.chapter);
        (
            "已完成",
            tasks.clone().filter(|n| progress.achieved(n.task)).count(),
            tasks.count(),
        )
    };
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
    button(&mut canvas, layout.close(), "关闭", false);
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
        let [x, y, _, _] = layout.sidebar;
        let done = Task::T0_GRADUATION
            .iter()
            .filter(|&&task| progress.achieved(task))
            .count();
        let required = Task::T0_GRADUATION.len();
        canvas.text(
            x + 10.0 * s,
            y + 195.0 * s,
            &format!("T1 解锁  {done}/{required}"),
            ACTIVE,
        );
        for (i, task) in Task::T0_GRADUATION.into_iter().enumerate() {
            button(
                &mut canvas,
                layout.graduation(i),
                node(task).title,
                progress.achieved(task),
            );
        }
    }
    canvas.guide_panel(layout.board, theme::BOARD, 0.11);
    if view.chapter == Chapter::Start {
        intro(&mut canvas, game, &layout, view, progress, cursor, controls);
    } else if view.chapter == Chapter::Farming {
        farming::draw(
            &mut canvas,
            &layout,
            view,
            (
                progress,
                game.survival().and_then(|mode| {
                    mode.research_status(engine_core::research::Project::Waterwheel, game.tick())
                }),
            ),
            cursor,
            lookup,
            controls,
        );
    } else if view.chapter == Chapter::Artisan {
        let [bx, by, bw, _] = layout.board;
        let left = bx + 20.0 * s;
        canvas.text(left, by + 26.0 * s, "从农耕营地到工坊", ACTIVE);
        wrapped(
            &mut canvas,
            [left, by + 52.0 * s, bw - 40.0 * s, 0.0],
            "仓储、喷灌与水力工序已经走通。现有土地、仓房和水轮可继续使用。按实际工单选择矿料和燃料，也可以继续扩建农耕营地。",
            TEXT,
        );
    } else {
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
        let [bx, by, bw, _] = layout.board;
        let selected_task = view.current(progress);
        let visible = |task: Task| view.visible(progress).any(|n| n.task == task);
        for n in view.visible(progress) {
            for &from in prerequisites(n.task).iter().filter(|&&task| visible(task)) {
                let color = if progress.achieved(from) {
                    theme::COMPLETE
                } else if Task::T0_REQUIRED.contains(&n.task) {
                    [0.63, 0.52, 0.35, 0.85]
                } else {
                    theme::ROUTE
                };
                task_route(&mut canvas, &layout, view, from, n.task, color);
            }
        }
        for n in view.visible(progress) {
            canvas.scale = s;
            let area @ [x, y, w, h] = layout.node(view, n);
            if !layout.node_fits(area) {
                continue;
            }
            let selected = selected_task == Some(n.task);
            let hover = chart_cursor.is_some_and(|p| inside(area, p));
            let done = progress.achieved(n.task);
            let frame = TaskFrame::for_task(n.task);
            let color = frame.color();
            let edge = if selected || hover {
                [
                    color[0] * 0.75 + 0.25,
                    color[1] * 0.75 + 0.25,
                    color[2] * 0.75 + 0.25,
                    1.0,
                ]
            } else {
                color
            };
            frame.draw(&mut canvas, area, edge);
            frame.draw(
                &mut canvas,
                [x + 1.5 * s, y + 1.5 * s, w - 3.0 * s, h - 3.0 * s],
                if selected || hover {
                    theme::SELECTED
                } else {
                    theme::SURFACE
                },
            );
            canvas.catalog_icon([x + 3.0 * s, y + 3.0 * s, w - 6.0 * s, h - 6.0 * s], n.icon);
            if done {
                let [cx, cy] = [x + w - 6.0 * s, y + 7.0 * s];
                canvas.soft_rect(
                    [cx - 6.0 * s, cy - 5.0 * s, 12.0 * s, 10.0 * s],
                    2.0 * s,
                    theme::BACKDROP,
                );
                connector(
                    &mut canvas,
                    [cx - 3.0 * s, cy],
                    [cx - s, cy + 2.0 * s],
                    ACTIVE,
                    0.8 * s,
                );
                connector(
                    &mut canvas,
                    [cx - s, cy + 2.0 * s],
                    [cx + 3.0 * s, cy - 2.0 * s],
                    ACTIVE,
                    0.8 * s,
                );
            }
            if progress.favorite(n.task) {
                canvas.rect(x + 2.0 * s, y + 2.0 * s, 4.0 * s, 9.0 * s, theme::GOLD);
            }
            canvas.scale = s.min(0.94 * layout.chart_scale(view.chapter) * view.zoom);
            let label_w = canvas.text_width(n.title);
            let lx = x + (w - label_w) * 0.5;
            if lx > bx && lx + label_w < bx + bw {
                canvas.text(
                    lx,
                    y + h + 5.0 * s,
                    n.title,
                    if selected || hover {
                        theme::HOVER
                    } else {
                        TEXT
                    },
                );
            }
        }
        canvas.scale = s;
        if view.current(progress).is_none() {
            canvas.text(bx + 16.0 * s, by + 20.0 * s, "这一章还没有收藏", MUTED);
        }
        button(&mut canvas, layout.fit(), "全图", false);
    }
    let help = match view.chapter {
        Chapter::Start | Chapter::Artisan => "[ ] 章节   Esc 返回".into(),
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
    if view.detail {
        detail(
            &mut canvas,
            &layout,
            view.selected,
            progress,
            cursor,
            view.focused_item(),
            controls,
        );
    }
    canvas.vertices
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn t2_chapter_uses_three_farm_milestones_and_needs_no_mining_record() {
        let at = Some(BlockPosition([3, 2, 1]));
        let mut saved = serde_json::to_value(StoneAgeProgress::default()).unwrap();
        saved["checkpoints"] = serde_json::json!(1u64 << Task::TameAnimal as u8);
        let mut progress: StoneAgeProgress = serde_json::from_value(saved).unwrap();
        progress.first_fired_kiln = at;
        progress.first_pottery = at;
        progress.first_grain_storage = at;
        progress.first_powered_product = at;
        assert!(!Chapter::visible(&progress).contains(&Chapter::Artisan));
        progress.first_sprinkler_delivery = at;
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
            Task::ALL
                .into_iter()
                .all(|task| NODES.iter().filter(|node| node.task == task).count() == 1)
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
        assert_eq!(book.current(&progress), Some(GatherSeed));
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
            ..View::default()
        };
        assert_eq!(book.chapter, Chapter::Start);
        for (index, topic) in IntroTopic::ALL.into_iter().enumerate() {
            let [x, y] = center(layout.intro_row(index));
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
    fn task_modal_dismisses_without_moving_the_chart_or_opening_a_chapter() {
        let size = (1280, 800);
        let layout = Layout::new(size);
        let progress = StoneAgeProgress::default();
        let mut view = View::default();
        view.select_chapter(StoneAge, &progress);
        view.fit(size);
        let [x, y] = center(layout.node(&view, node(KilnFired)));
        let anchor = PhysicalPosition::new(f64::from(x), f64::from(y));
        view.zoom_at(size, anchor, 1.0);
        assert_eq!(
            click_at(size, anchor, &view, &progress),
            Click::Task(KilnFired)
        );

        let position = layout.node(&view, node(KilnFired));
        view.select(KilnFired);
        let [x, y] = center(layout.action());
        assert_eq!(
            click_at(
                size,
                PhysicalPosition::new(f64::from(x), f64::from(y)),
                &view,
                &progress
            ),
            Click::None
        );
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
        assert_eq!(layout.node(&view, node(KilnFired)), position);

        view.detail = false;
        assert_eq!(
            click_at(size, anchor, &view, &progress),
            Click::Task(KilnFired)
        );
    }

    #[test]
    fn kiln_and_vessel_blanks_follow_different_screening_branches() {
        assert_eq!(prerequisites(KilnParts), &[ScreenSand]);
        assert_eq!(prerequisites(KilnBuilt), &[KilnParts]);
        assert!(item_links(KilnParts).contains(&Item::WetAdobe));
        assert!(item_links(KilnParts).contains(&Item::KilnCore));
        assert_eq!(prerequisites(WareMade), &[ScreenClay]);
        assert_eq!(prerequisites(ScreenClay), &[SieveReady]);
    }

    #[test]
    fn automatic_breeding_is_an_optional_branch_after_troughs() {
        assert_eq!(prerequisites(StockTroughs), &[TameAnimal]);
        assert_eq!(prerequisites(BreedAnimals), &[StockTroughs]);
        assert_eq!(prerequisites(CollectNestEgg), &[StockTroughs]);
        assert_eq!(prerequisites(ButcherLeather), &[TameAnimal, Knife]);
        assert!(item_links(StockTroughs).contains(&Item::FeedTrough));
        assert!(item_links(StockTroughs).contains(&Item::WaterTrough));
        assert!(Task::T0_GRADUATION.contains(&TameAnimal));
        for (left, right) in [
            (Pen, TameAnimal),
            (TameAnimal, ButcherLeather),
            (TameAnimal, StockTroughs),
            (StockTroughs, BreedAnimals),
            (StockTroughs, CollectNestEgg),
        ] {
            assert!(node(left).point[0] < node(right).point[0]);
        }
        assert!(!Task::T0_REQUIRED.contains(&StockTroughs));
        assert!(!Task::T0_REQUIRED.contains(&BreedAnimals));
        assert!(!Task::T0_REQUIRED.contains(&CollectNestEgg));
    }

    #[test]
    fn t0_edges_leave_other_task_nodes_clear() {
        let nodes = NODES.iter().filter(|entry| entry.chapter == StoneAge);
        for target in nodes.clone() {
            for &source in prerequisites(target.task) {
                let bends = route_bends(source, target.task);
                let mut start = node(source).point;
                for &end in bends.iter().chain([&target.point]) {
                    for other in nodes
                        .clone()
                        .filter(|entry| entry.task != source && entry.task != target.task)
                    {
                        let [x, y] = other.point;
                        assert!(
                            clipped_segment([x - 20.0, y - 20.0, 40.0, 40.0], start, end).is_none(),
                            "edge {source:?} -> {:?} passes through {:?}",
                            target.task,
                            other.task,
                        );
                    }
                    start = end;
                }
            }
        }
    }

    #[test]
    fn fit_includes_the_straight_main_route_and_its_branches() {
        let progress = StoneAgeProgress::default();
        let mut view = View::default();
        view.select_chapter(StoneAge, &progress);
        for size in [(320, 240), (984, 748), (1855, 1190)] {
            let layout = Layout::new(size);
            view.fit(size);
            assert!(
                view.visible(&progress)
                    .all(|entry| layout.node_fits(layout.node(&view, entry)))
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
        let [x, y] = center(layout.node(&book, node(Tool)));
        let cursor = PhysicalPosition::new(f64::from(x), f64::from(y));
        assert_eq!(click_at(size, cursor, &book, &progress), Click::Task(Tool));
        book.zoom_at(size, cursor, 1.0);
        assert_eq!(click_at(size, cursor, &book, &progress), Click::Task(Tool));
        book.start_drag(cursor);
        book.drag_to(
            size,
            PhysicalPosition::new(cursor.x + 65.0, cursor.y + 45.0),
        );
        book.release_drag();
        let [x, y] = center(layout.node(&book, node(Tool)));
        assert_eq!(
            click_at(
                size,
                PhysicalPosition::new(f64::from(x), f64::from(y)),
                &book,
                &progress
            ),
            Click::Task(Tool)
        );
    }
}
