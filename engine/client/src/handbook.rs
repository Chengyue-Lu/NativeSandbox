use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use engine_core::{
    Game, IntroTopic, StatusKind, StoneAgeProgress, StoneAgeTask as Task, content::Item,
};
use winit::dpi::PhysicalPosition;

use super::{ACTIVE, Canvas, MUTED, TEXT, guide_theme as theme, inside, status_info};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Chapter {
    #[default]
    Start,
    StoneAge,
    Crops,
    Farming,
}

impl Chapter {
    const ALL: [Self; 4] = [Self::Start, Self::StoneAge, Self::Crops, Self::Farming];

    fn visible(progress: &StoneAgeProgress) -> &'static [Self] {
        if progress.complete() {
            &Self::ALL
        } else {
            &Self::ALL[..Self::ALL.len() - 1]
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Start => "开始",
            Self::StoneAge => "T0 石器时代",
            Self::Crops => "农作物",
            Self::Farming => "T1 农耕",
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
const NODES: [Node; 35] = [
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
        point: [424.0, 0.0],
        title: "搭架装筛网",
        icon: Item::SieveFrame,
    },
    Node {
        task: ScreenSand,
        chapter: StoneAge,
        point: [530.0, 0.0],
        title: "筛出第一份细砂",
        icon: Item::SievedSand,
    },
    Node {
        task: AdobeMade,
        chapter: StoneAge,
        point: [636.0, 0.0],
        title: "制窑用土坯",
        icon: Item::WetAdobe,
    },
    Node {
        task: CoreMade,
        chapter: StoneAge,
        point: [742.0, 0.0],
        title: "做出陶窑芯",
        icon: Item::KilnCore,
    },
    Node {
        task: KilnBuilt,
        chapter: StoneAge,
        point: [848.0, 0.0],
        title: "搭好第一座窑",
        icon: Item::FiredAdobe,
    },
    Node {
        task: KilnFired,
        chapter: StoneAge,
        point: [954.0, 0.0],
        title: "首窑干烧定型",
        icon: Item::KilnCore,
    },
    Node {
        task: Pottery,
        chapter: StoneAge,
        point: [1060.0, 0.0],
        title: "烧成首件陶器",
        icon: Item::CeramicJar,
    },
    Node {
        task: ScreenClay,
        chapter: StoneAge,
        point: [530.0, -224.0],
        title: "筛出净黏土",
        icon: Item::SievedClay,
    },
    Node {
        task: WareMade,
        chapter: StoneAge,
        point: [742.0, -224.0],
        title: "塑第一件器坯",
        icon: Item::WetJar,
    },
    Node {
        task: WareDry,
        chapter: StoneAge,
        point: [848.0, -224.0],
        title: "晾干器坯",
        icon: Item::DryJar,
    },
    Node {
        task: ToolCollection,
        chapter: StoneAge,
        point: [0.0, 112.0],
        title: "收集一套石器",
        icon: Item::StonePick,
    },
    Node {
        task: FireStarter,
        chapter: StoneAge,
        point: [212.0, 112.0],
        title: "做一件引火具",
        icon: Item::FireDrill,
    },
    Node {
        task: Campfire,
        chapter: StoneAge,
        point: [318.0, 112.0],
        title: "点起火堆",
        icon: Item::Bark,
    },
    Node {
        task: Water,
        chapter: StoneAge,
        point: [318.0, 224.0],
        title: "烧第一杯水",
        icon: Item::BoiledWaterCup,
    },
    Node {
        task: Fishing,
        chapter: StoneAge,
        point: [106.0, -112.0],
        title: "用鱼叉捕鱼",
        icon: Item::StoneFishingSpear,
    },
    Node {
        task: CookingRack,
        chapter: StoneAge,
        point: [424.0, 112.0],
        title: "装上烤架",
        icon: Item::CookingRack,
    },
    Node {
        task: Meal,
        chapter: StoneAge,
        point: [530.0, 112.0],
        title: "吃上一顿热食",
        icon: Item::FishStew,
    },
    Node {
        task: Pen,
        chapter: StoneAge,
        point: [106.0, 112.0],
        title: "引动物入圈",
        icon: Item::FenceGate,
    },
    Node {
        task: TameAnimal,
        chapter: StoneAge,
        point: [106.0, 224.0],
        title: "第一次驯养",
        icon: Item::GrassFiber,
    },
    Node {
        task: ButcherLeather,
        chapter: StoneAge,
        point: [318.0, -112.0],
        title: "从家畜取得皮革",
        icon: Item::Leather,
    },
    Node {
        task: StockTroughs,
        chapter: StoneAge,
        point: [106.0, 336.0],
        title: "配齐食槽和水槽",
        icon: Item::FeedTrough,
    },
    Node {
        task: BreedAnimals,
        chapter: StoneAge,
        point: [106.0, 448.0],
        title: "繁殖第一只幼体",
        icon: Item::Wheat,
    },
    Node {
        task: CollectNestEgg,
        chapter: StoneAge,
        point: [-4.0, 448.0],
        title: "收取第一枚鸡蛋",
        icon: Item::Egg,
    },
    Node {
        task: Charcoal,
        chapter: StoneAge,
        point: [212.0, 224.0],
        title: "烧制木炭",
        icon: Item::Charcoal,
    },
    Node {
        task: Refractory,
        chapter: StoneAge,
        point: [212.0, 336.0],
        title: "烧制高温砖",
        icon: Item::RefractoryBrick,
    },
    Node {
        task: ScreenGravel,
        chapter: StoneAge,
        point: [424.0, -112.0],
        title: "筛第一份沙砾",
        icon: Item::Gravel,
    },
    Node {
        task: FlintIgnition,
        chapter: StoneAge,
        point: [530.0, -112.0],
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
            Pottery | KilnFired => Self::Graduation,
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
    pub intro_selected: IntroTopic,
    pub detail: bool,
    pub chapter: Chapter,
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
            intro_selected: IntroTopic::Basics,
            detail: false,
            chapter: Chapter::default(),
            return_to_capture: false,
            favorites_only: false,
            center: [0.0; 2],
            zoom: 1.0,
            drag: None,
        }
    }
}

impl View {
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
        self.detail = true;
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

    fn reset(&mut self) {
        self.center = if self.chapter == StoneAge {
            [-232.0, -22.0]
        } else {
            [0.0; 2]
        };
        self.zoom = 1.0;
        self.release_drag();
    }

    pub fn fit(&mut self, size: (u32, u32)) {
        let layout = Layout::new(size);
        let [low, high] = chart_bounds(self.chapter);
        let width = high[0] - low[0] + 100.0;
        let height = high[1] - low[1] + 120.0;
        let scale = (layout.board[2] / width).min(layout.board[3] / height);
        self.center = std::array::from_fn(|i| -(low[i] + high[i]) * 0.5);
        self.zoom = (scale / layout.chart_scale(self.chapter)).clamp(0.25, 1.4);
        self.release_drag();
    }

    pub fn start_drag(&mut self, cursor: PhysicalPosition<f64>) {
        if !self.detail {
            self.drag = Some(cursor);
        }
    }

    pub fn release_drag(&mut self) {
        self.drag = None;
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
            || matches!(self.chapter, Chapter::Start | Chapter::Farming)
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
    Task(Task),
    Read(IntroTopic),
    ConfirmRead(IntroTopic),
    Favorite,
    Filter,
    Fit,
    Action,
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
        let [width, height] = if chapter == StoneAge {
            [520.0, 384.0]
        } else {
            [390.0, 280.0]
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
            y + (14.0 + index as f32 * 42.0) * s,
            w - 16.0 * s,
            33.0 * s,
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

    fn action(&self, farming: bool) -> Rect {
        let [x, y, w, h] = if farming { self.board } else { self.detail };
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

fn chart_bounds(chapter: Chapter) -> [[f32; 2]; 2] {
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
        AdobeMade => &[ScreenSand],
        WareMade => &[ScreenClay],
        CoreMade => &[AdobeMade],
        KilnBuilt => &[CoreMade],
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
    if inside(layout.filter(), cursor) && view.chapter != Chapter::Farming {
        return Click::Filter;
    }
    if view.chapter == Chapter::Farming {
        return if inside(layout.action(true), cursor) {
            Click::Action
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
    if action_label(task, progress).is_some() && inside(layout.action(false), cursor) {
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

pub(crate) fn lookup_item(task: Task) -> Option<Item> {
    Some(match task {
        Tool => Item::CrudeStoneTool,
        Workbench => Item::CraftingTable,
        Water => Item::BoiledWaterCup,
        Meal => Item::Porridge,
        Pottery => Item::CeramicJar,
        Sowing => Item::Hoe,
        Fishing => Item::StoneFishingSpear,
        Pen => Item::FenceGate,
        TameAnimal => Item::GrassFiber,
        ButcherLeather => Item::ButcherKnife,
        StockTroughs => Item::FeedTrough,
        BreedAnimals => Item::Wheat,
        CollectNestEgg => Item::ChickenNest,
        Charcoal => Item::Charcoal,
        Refractory => Item::RefractoryBrick,
        ScreenSand => Item::SievedSand,
        ScreenClay => Item::SievedClay,
        HarvestCrop => Item::Wheat,
        ScreenGravel => Item::Flint,
        FlintIgnition => Item::Igniter,
        WoodStock => Item::Lumber,
        Knife => Item::StoneKnife,
        SieveReady => Item::SieveFrame,
        AdobeMade => Item::WetAdobe,
        CoreMade | KilnBuilt | KilnFired => Item::KilnCore,
        WareMade => Item::WetJar,
        WareDry => Item::DryJar,
        FireStarter | Campfire => Item::FireDrill,
        CookingRack => Item::CookingRack,
        GatherSeed | SeedTrip | ToolCollection | SeedSaving | FruitPlate | Crossbreeding => {
            return None;
        }
    })
}

fn action_label(task: Task, progress: &StoneAgeProgress) -> Option<&'static str> {
    match task {
        GatherSeed | SeedTrip if progress.foraged_seed().is_some() => Some("地图定位"),
        task if lookup_item(task).is_some() => Some("查图鉴"),
        _ => None,
    }
}

fn steps(task: Task) -> &'static [&'static str] {
    match task {
        Tool => &[
            "打树叶找木棍，徒手采草或蕨取植物纤维，挖沙子或沙砾找小石头。做出小石工具后，也可把去皮得到的树皮加工成纤维。",
            "按 E 打开背包，用两格植物纤维编草绳。草绳、小石头和木棍放进任意三格。",
            "点产物槽开始计时，完成后再点一次取出小石工具。",
        ],
        Workbench => &[
            "用小石工具砍树，捡起原木后放在地上。持工具对准原木按住右键 2 秒去皮，再按住右键 4 秒雕台。",
            "留下另一段去皮木。把它和小石工具放进格子加工成木材，用于做筛架、窑芯和器具。",
        ],
        Water => &[
            "用小石刀和木材雕木杯。站在岸上，持杯对水右键装生水。",
            "持三根木棍对地面右键堆柴。加树皮或叶片，持简易引火具右键点火。",
            "向火堆加入小石头和生水杯。装上烤架时，木杯搁在架上的热石上。水开后空手取杯。",
        ],
        WoodStock => &[
            "砍下另一段原木，放地上去皮。打开工作台，把去皮木段和小石工具放进格子，下单后取出木材。",
            "木材配小石工具还能做木棍，做筛架、烤架和窑芯会用到这些木料。",
        ],
        Knife => &[
            "工作台同一列自上而下放小石头、草绳、木棍，做一把小石刀。",
            "小石刀可以切皮革、割干草，也能雕木杯与木碗。",
        ],
        ToolCollection => {
            &["制作并取出或在地面拾取任一件石器即可登记。下面的清单会保留已经取得的工具。"]
        }
        FireStarter => &[
            "在工作台用两根木棍和一份草绳做简易引火具。它可以先点火堆，也能点窑和炭坑。",
            "已经筛到燧石时，也可以用燧石和小石头做耐用的燧石引火器。",
        ],
        Campfire => &[
            "持三根木棍对实心地面右键堆柴。再持树皮或叶片右键添引火料。",
            "用引火具对准柴堆右键点燃。可添木棍或原木续火，也可在火边取暖。",
        ],
        CookingRack => &[
            "工作台上排放三根木棍，中排正中放一根草绳，制木支架。",
            "持木支架对火堆右键装上。之后可在架上烤食材，也可安装烧好的陶锅。",
        ],
        SieveReady => &[
            "从自养的牛、羊或猪取得一份皮革，与小石刀同放合成格切成四条。",
            "两条皮革配一份草绳编网。工作台上排三块木材，中排左右各一根木棍做筛架。",
            "把筛架放在实心地面上，持筛网右键安装。空手右键可取回筛网。",
        ],
        ScreenSand => &[
            "沙滩挖沙子，或从干地找砂土。持其中一种对准已装网的筛架，按住右键筛分。",
            "每份 1.5 秒，细砂落在筛架下方。靠近拾取，带去做湿土坯，或当锅坯和砖坯的掺料。",
        ],
        ScreenClay => &[
            "找浅水底的黏土块挖取，持原黏土对准装好筛网的架子按住右键。",
            "每份 1.5 秒筛出一份净黏土。拾取后拿去制罐坯、锅坯或砖坯。",
        ],
        AdobeMade => &[
            "拿木杯到岸边取水。将泥土、筛过的砂和一杯水放入任意三个合成格，开始制作。",
            "每份产出两块湿土坯，空杯留在原格。首窑总共需要十二块，其中一块用来做窑芯。",
        ],
        CoreMade => &[
            "一块湿土坯和一块木材并排放进合成格，取出陶窑芯。",
            "搭窑时把窑芯放在朝外的正中央。准星对准窑芯可以查看结构是否齐全。",
        ],
        KilnBuilt => &[
            "选平地，正面搭成三列三层。九格中正中央放窑芯，其余八格用湿土坯。",
            "在正面中央一列后方，再竖放三块湿土坯。两侧后排留空。十一块土坯加窑芯即可成型。",
            "对准正面的窑芯可查结构和阴干状态。避雨有助于按时阴干。",
        ],
        WareMade => &[
            "罐坯用一份筛净黏土。锅坯用两份筛净黏土加一份筛过的砂，投入合成格后取出湿坯。",
            "取出湿坯后还有晾干这一步。第一炉用任一种器坯都可以。",
        ],
        WareDry => &[
            "把湿罐坯或湿锅坯放在有支撑的地方。露天淋雨时暂停，最好放在有遮蔽的地方。",
            "对准器坯看进度。罐坯约两分钟，锅坯约三分钟；晾干后取回备烧。",
        ],
        KilnFired => &[
            "整窑阴干变色后，对窑芯右键打开面板，先装两段原木和一份树皮或叶片。",
            "关面板，持引火具对准窑芯点火。干烧成功后窑体定型，待冷却到可装坯再开下一炉。",
        ],
        Pottery => &[
            "在已经定型并冷却的窑里放入晾干的罐坯或锅坯、两段原木和引火料。",
            "从面板外点火。用木柴烧制时，升温阶段再添一段原木；烧完等陶器冷却到可取。",
            "窑体定型和首件陶器这两项毕业任务都完成后，「T1 农耕」会自动出现。",
        ],
        GatherSeed => &[
            "沿草地、林缘或河岸找野生植株。采下并拾取种子后会记录发现地。",
            "用地图标出种源，之后可从任务卡定位。可带着任一种已经取得的种子开始播种。",
        ],
        SeedTrip => &[
            "从野株采到种子并拾取。",
            "将种子带回最近一次雕成的工作台八格以内。",
        ],
        Sowing => &[
            "持石锄对泥土或草地右键变成耕地，再持种右键播种。",
            "普通作物可从同层附近的水获得湿度。水稻要放在同层紧邻水格的耕地。",
        ],
        HarvestCrop => &[
            "对准作物可看生长阶段。等它成熟后采收，保留一部分种子继续种。",
            "收获会记录品系的田间表现，可在背包悬停种子并按 Shift 查看。",
        ],
        ScreenGravel => &[
            "持沙砾对准已装网的筛架，按住右键直至第一份筛完。",
            "每份都会掉出小石头，另有机会筛到燧石。用地上的产物接下一步。",
        ],
        FlintIgnition => &[
            "把一颗燧石和一颗小石头放入合成格，做出燧石引火器。",
            "持它对已有燃料和引火料的火堆右键，也可对备妥的陶窑或炭坑点火。",
        ],
        Fishing => &[
            "制作石尖鱼叉，对够得着的淡水鱼使用。",
            "鱼可直接烤，也可在分切板上处理后煮汤。",
        ],
        Meal => &[
            "用火堆烤马铃薯、鱼、鸡蛋或羊肉。",
            "或者用陶锅煮食。领取做好的食物即完成。",
        ],
        Charcoal => &[
            "挖一格浅坑，底面和四壁都留泥土。",
            "装原木、加干草，点火后覆土。冷却后取炭。",
        ],
        Refractory => &[
            "在定型小窑里放入两块干砖坯，以木炭高温烧制。",
            "冷却后领取高温砖。",
        ],
        Pen => &[
            "用栅栏和门围一处圈舍。",
            "用植物纤维或干草引牛羊，用野果或根菜引猪，用小麦种子引鸡。入圈后关门。",
            "也可持草绳右键牵引。空手右键动物可收回草绳，右键栅栏可系上或解开。",
        ],
        TameAnimal => &[
            "在关好的圈舍里给成体首次喂食。牛羊可用植物纤维或干草，猪可用马铃薯、胡萝卜、苹果或草莓，鸡可用种子。",
            "成功后显示为已驯养，换圈后仍是你的家畜。",
        ],
        ButcherLeather => &[
            "用两颗小石头、草绳和木棍合成石屠刀。对准自己驯养的成年牛、羊或猪，持刀按住右键 3 秒，取得胴体。",
            "用五块木材、两根木棍和一份草绳在工作台做木架钩。空手抱起胴体，挂到木架上方。",
            "对准挂起的胴体持石屠刀按住右键 3 秒，肉和皮革一次掉出。拾取皮革可做筛网。",
        ],
        StockTroughs => &[
            "在闭合圈舍内放好食槽和水槽。用三块木材在工作台排成 U 形制作木提桶。",
            "手持木提桶对水源右键取水，再对水槽右键倒水。水槽最多装四满桶，每桶 100 水点。",
            "牛羊吃干草捆（四份干草加一条草绳）。鸡吃小麦或米粒，猪吃马铃薯或胡萝卜。",
            "手持口粮右键添料。食槽最多装四份同类口粮，干草捆每份 100 点，谷物或根菜每份 25 点。",
            "槽内剩不到半份空间时无法再添。每只动物每分钟各用 1 水点和 1 饲料点。",
        ],
        BreedAnimals => &[
            "同圈至少放两只同种、已驯养的成体，供足食水并留出幼体空位。",
            "每圈每分钟有一次机会以 20% 概率配对。配对后养育 5 分钟产下幼体，双亲冷却 5 分钟。",
            "幼体有食水时 5 分钟成长。断供会暂停养育和成长，补足后继续。",
        ],
        CollectNestEgg => &[
            "将一份干草夹在两块木材之间制作鸡窝，放入闭合鸡圈。",
            "给已驯养的成鸡备好谷物与水。每只成鸡累计两分钟正常供养后可产一枚蛋。",
            "每个窝能留一枚蛋，右键收取。产蛋和孵育幼体各自计时。",
        ],
        SeedSaving | FruitPlate | Crossbreeding => &[],
    }
}

fn button(canvas: &mut Canvas, area @ [x, y, _, h]: Rect, label: &str, active: bool) {
    let s = canvas.scale;
    canvas.soft_rect(
        area,
        3.0 * s,
        if active {
            theme::SELECTED
        } else {
            theme::SURFACE
        },
    );
    canvas.text(
        x + 8.0 * s,
        y + h * 0.5 - 4.0 * s,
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
        (SieveReady, ScreenClay) => &[[483.0, -224.0]],
        (FireStarter, KilnFired) => &[[266.0, 62.0], [900.0, 62.0]],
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
    layout: &Layout,
    view: &View,
    progress: &StoneAgeProgress,
    cursor: Option<PhysicalPosition<f64>>,
) {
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
    let panel @ [x, y, w, _] = layout.intro_detail();
    canvas.guide_panel(panel, theme::PANEL, 0.05);
    let left = x + 15.0 * s;
    let width = w - 30.0 * s;
    canvas.scale = 1.4 * s;
    canvas.text(left, y + 17.0 * s, intro_title(topic), TEXT);
    canvas.scale = s;
    canvas.rect(left, y + 41.0 * s, width, s, theme::LINE);

    let blocks: [(&str, &str); 3] = match topic {
        IntroTopic::Basics => [
            (
                "开局",
                "进「T0 石器时代」看完整路线。从小石工具和工作台出发，可以准备营火、筛架和器坯。窑体干烧定型且首件陶器冷却可取后，任务书会自动开放下一时代。",
            ),
            (
                "查资料",
                "E 打开背包，L 打开任务书，M 打开地图。在图鉴或准星对着的工位上，可用 R 查来源、U 查用途。",
            ),
            (
                "怎么看任务格",
                "金边方角是主线必做，蓝边圆角是时代内的选做分支，绿边切角是毕业任务。箭头指向后续步骤。阅读卡点「标记已读」，玩法卡完成实际操作后会自动打勾。作物的采集和栽种在「农作物」支线。",
            ),
        ],
        IntroTopic::Vitals => [
            (
                "生命、食物和水",
                "血条表示生命。食物补饱食度和饱和度，消耗时先扣饱和度。饱食度用尽会挨饿，饮水可以补水。把生水煮开再喝。",
            ),
            (
                "健康与状态",
                "均衡进食可维持健康度。背包底部会并排显示当前状态，鼠标悬停可查看名称和有时限状态的剩余时间。",
            ),
            ("", ""),
        ],
        _ => {
            let info = status_info::info(intro_status(topic).unwrap());
            [
                ("触发", info.trigger),
                ("影响", info.effect),
                ("处理", info.remedy),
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
        AdobeMade => "取得湿土坯。",
        CoreMade => "取得陶窑芯。",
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

fn detail(canvas: &mut Canvas, layout: &Layout, task: Task, progress: &StoneAgeProgress) {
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
            step,
            TEXT,
        ) + 6.0 * s;
    }
    if task == ToolCollection {
        for (index, item) in StoneAgeProgress::COLLECTIBLE_STONE_TOOLS
            .into_iter()
            .enumerate()
        {
            let done = progress.collected_tool(item);
            let column = text_width * 0.5;
            let x = left + column * (index % 2) as f32;
            let y = top + (index / 2) as f32 * 23.0 * s;
            canvas.catalog_icon([x, y, 16.0 * s, 16.0 * s], item);
            canvas.text(
                x + 20.0 * s,
                y + 3.0 * s,
                crate::catalog_data::chinese_name(item).unwrap_or_else(|| item.label()),
                if done { theme::COMPLETE } else { MUTED },
            );
            if done {
                let px = x + 106.0 * s;
                connector(
                    canvas,
                    [px - 4.0 * s, y + 7.0 * s],
                    [px - 2.0 * s, y + 9.0 * s],
                    theme::COMPLETE,
                    s,
                );
                connector(
                    canvas,
                    [px - 2.0 * s, y + 9.0 * s],
                    [px + 3.0 * s, y + 4.0 * s],
                    theme::COMPLETE,
                    s,
                );
            }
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
        button(canvas, layout.action(false), label, true);
    }
    canvas.rect(x + 12.0 * s, y + h - 49.0 * s, w - 24.0 * s, s, theme::LINE);
}

fn farming(canvas: &mut Canvas, layout: &Layout, game: &Game, progress: &StoneAgeProgress) {
    let [x, y, w, _] = layout.board;
    let s = layout.scale;
    let left = x + 22.0 * s;
    canvas.text(left, y + 27.0 * s, "农耕交接", ACTIVE);
    if let Some(kiln) = progress.first_fired_kiln {
        let [kx, ky, kz] = kiln.0;
        canvas.text(
            left,
            y + 70.0 * s,
            &format!("第一座窑   {kx}, {ky}, {kz}"),
            TEXT,
        );
        let mut next_y = y + 102.0 * s;
        if let Some(field) = progress.first_sown {
            let [fx, fy, fz] = field.0;
            let crop = game
                .world()
                .block(field)
                .and_then(engine_core::crop_stage_for_block)
                .and_then(|(kind, _)| crate::catalog_data::chinese_name(kind.produce()))
                .unwrap_or("作物");
            canvas.text(
                left,
                next_y,
                &format!("第一块田  {crop}   {fx}, {fy}, {fz}"),
                TEXT,
            );
            next_y += 32.0 * s;
        }
        wrapped(
            canvas,
            [left, next_y, w - 44.0 * s, 0.0],
            "现有营地可以继续使用。想种田时，从「农作物」支线找种，或回已有的田收获。再比较近水和远水地块，选一处试做引水渠。",
            MUTED,
        );
        let label = if progress.first_sown.is_some() {
            "定位第一块田"
        } else {
            "打开农作物支线"
        };
        button(canvas, layout.action(true), label, true);
    }
}

pub(crate) fn screen(
    size: (u32, u32),
    game: &Game,
    view: &View,
    progress: &StoneAgeProgress,
    cursor: Option<PhysicalPosition<f64>>,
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
        (
            "毕业",
            Task::T0_GRADUATION
                .iter()
                .filter(|&&task| progress.achieved(task))
                .count(),
            Task::T0_GRADUATION.len(),
        )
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
    canvas.guide_panel(layout.board, theme::BOARD, 0.11);
    if view.chapter == Chapter::Start {
        intro(&mut canvas, &layout, view, progress, cursor);
    } else if view.chapter == Chapter::Farming {
        farming(&mut canvas, &layout, game, progress);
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
            canvas.scale = s.min(0.72 * layout.chart_scale(view.chapter) * view.zoom);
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
    canvas.text(
        20.0 * s,
        layout.height - 24.0 * s,
        match view.chapter {
            Chapter::Start => "[ ] 章节   Esc 返回",
            Chapter::Farming if progress.first_sown.is_some() => "M 定位田块   [ ] 章节   Esc 返回",
            Chapter::Farming => "M 打开农作物支线   [ ] 章节   Esc 返回",
            _ => "拖动空白处移动   滚轮缩放   点击任务查看详情   [ ] 章节",
        },
        MUTED,
    );
    if view.detail {
        detail(&mut canvas, &layout, view.selected, progress);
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
    fn map_covers_all_tasks_and_hides_t1_until_both_graduation_events() {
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
        let [x, y] = center(layout.action(false));
        assert_eq!(
            click_at(
                size,
                PhysicalPosition::new(f64::from(x), f64::from(y)),
                &view,
                &progress
            ),
            Click::Action
        );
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
        assert_eq!(prerequisites(AdobeMade), &[ScreenSand]);
        assert_eq!(prerequisites(WareMade), &[ScreenClay]);
        assert_eq!(prerequisites(ScreenClay), &[SieveReady]);
    }

    #[test]
    fn automatic_breeding_is_an_optional_branch_after_troughs() {
        assert_eq!(prerequisites(StockTroughs), &[TameAnimal]);
        assert_eq!(prerequisites(BreedAnimals), &[StockTroughs]);
        assert_eq!(prerequisites(CollectNestEgg), &[StockTroughs]);
        assert_eq!(prerequisites(ButcherLeather), &[TameAnimal, Knife]);
        assert_eq!(lookup_item(StockTroughs), Some(Item::FeedTrough));
        assert!(!Task::T0_REQUIRED.contains(&StockTroughs));
        assert!(!Task::T0_REQUIRED.contains(&BreedAnimals));
        assert!(!Task::T0_REQUIRED.contains(&CollectNestEgg));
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
            Tool, Workbench, WoodStock, Knife, SieveReady, ScreenSand, AdobeMade, CoreMade,
            KilnBuilt, KilnFired, Pottery,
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
