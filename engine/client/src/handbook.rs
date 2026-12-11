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
const NODES: [Node; 29] = [
    Node {
        task: Tool,
        chapter: StoneAge,
        point: [-186.0, -144.0],
        title: "做一件小石工具",
        icon: Item::CrudeStoneTool,
    },
    Node {
        task: Workbench,
        chapter: StoneAge,
        point: [-124.0, -144.0],
        title: "雕一张工作台",
        icon: Item::CraftingTable,
    },
    Node {
        task: WoodStock,
        chapter: StoneAge,
        point: [-62.0, -144.0],
        title: "加工第一批木材",
        icon: Item::Lumber,
    },
    Node {
        task: Knife,
        chapter: StoneAge,
        point: [0.0, -144.0],
        title: "做一把小石刀",
        icon: Item::StoneKnife,
    },
    Node {
        task: SieveReady,
        chapter: StoneAge,
        point: [62.0, -144.0],
        title: "搭架装筛网",
        icon: Item::SieveFrame,
    },
    Node {
        task: ScreenSand,
        chapter: StoneAge,
        point: [124.0, -144.0],
        title: "筛出第一份细砂",
        icon: Item::Sand,
    },
    Node {
        task: AdobeMade,
        chapter: StoneAge,
        point: [186.0, -144.0],
        title: "制窑用土坯",
        icon: Item::WetAdobe,
    },
    Node {
        task: CoreMade,
        chapter: StoneAge,
        point: [186.0, -72.0],
        title: "做出陶窑芯",
        icon: Item::KilnCore,
    },
    Node {
        task: KilnBuilt,
        chapter: StoneAge,
        point: [124.0, -72.0],
        title: "搭好第一座窑",
        icon: Item::FiredAdobe,
    },
    Node {
        task: KilnFired,
        chapter: StoneAge,
        point: [62.0, -72.0],
        title: "首窑干烧定型",
        icon: Item::KilnCore,
    },
    Node {
        task: Pottery,
        chapter: StoneAge,
        point: [62.0, 0.0],
        title: "烧成首件陶器",
        icon: Item::CeramicJar,
    },
    Node {
        task: WareMade,
        chapter: StoneAge,
        point: [0.0, 0.0],
        title: "塑第一件器坯",
        icon: Item::WetJar,
    },
    Node {
        task: WareDry,
        chapter: StoneAge,
        point: [0.0, 72.0],
        title: "晾干器坯",
        icon: Item::DryJar,
    },
    Node {
        task: ToolCollection,
        chapter: StoneAge,
        point: [-186.0, -72.0],
        title: "收集一套石器",
        icon: Item::StonePick,
    },
    Node {
        task: FireStarter,
        chapter: StoneAge,
        point: [-124.0, -72.0],
        title: "做一件引火具",
        icon: Item::FireDrill,
    },
    Node {
        task: Campfire,
        chapter: StoneAge,
        point: [-124.0, 0.0],
        title: "点起火堆",
        icon: Item::Bark,
    },
    Node {
        task: Water,
        chapter: StoneAge,
        point: [-186.0, 0.0],
        title: "烧第一杯水",
        icon: Item::BoiledWaterCup,
    },
    Node {
        task: Fishing,
        chapter: StoneAge,
        point: [-62.0, 0.0],
        title: "用鱼叉捕鱼",
        icon: Item::StoneFishingSpear,
    },
    Node {
        task: CookingRack,
        chapter: StoneAge,
        point: [-124.0, 72.0],
        title: "装上烤架",
        icon: Item::CookingRack,
    },
    Node {
        task: Meal,
        chapter: StoneAge,
        point: [-62.0, 72.0],
        title: "吃上一顿热食",
        icon: Item::FishStew,
    },
    Node {
        task: Pen,
        chapter: StoneAge,
        point: [-186.0, 72.0],
        title: "引动物入圈",
        icon: Item::FenceGate,
    },
    Node {
        task: Charcoal,
        chapter: StoneAge,
        point: [-62.0, 144.0],
        title: "烧制木炭",
        icon: Item::Charcoal,
    },
    Node {
        task: Refractory,
        chapter: StoneAge,
        point: [0.0, 144.0],
        title: "烧制高温砖",
        icon: Item::RefractoryBrick,
    },
    Node {
        task: ScreenGravel,
        chapter: StoneAge,
        point: [124.0, 0.0],
        title: "筛第一份沙砾",
        icon: Item::Gravel,
    },
    Node {
        task: FlintIgnition,
        chapter: StoneAge,
        point: [186.0, 0.0],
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
            let [_, top, _, side] = super::minimap_rect(size);
            top + side + 8.0 * scale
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
        if self.chapter != node(task).chapter {
            self.reset();
        }
        self.chapter = node(task).chapter;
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

    pub fn reset(&mut self) {
        self.center = [0.0; 2];
        self.zoom = 1.0;
        self.drag = None;
    }

    pub fn start_drag(&mut self, cursor: PhysicalPosition<f64>) {
        self.drag = Some(cursor);
    }

    pub fn release_drag(&mut self) {
        self.drag = None;
    }

    pub fn drag_to(&mut self, size: (u32, u32), cursor: PhysicalPosition<f64>) {
        if let Some(previous) = self.drag.replace(cursor) {
            let scale = Layout::new(size, self.detail).chart_scale(self.chapter) * self.zoom;
            self.center[0] =
                (self.center[0] + (cursor.x - previous.x) as f32 / scale).clamp(-320.0, 320.0);
            self.center[1] =
                (self.center[1] + (cursor.y - previous.y) as f32 / scale).clamp(-230.0, 230.0);
        } else {
            self.drag = None;
        }
    }

    pub fn zoom_at(&mut self, size: (u32, u32), cursor: PhysicalPosition<f64>, lines: f32) {
        let layout = Layout::new(size, self.detail);
        if matches!(self.chapter, Chapter::Start | Chapter::Farming)
            || !inside(layout.board, cursor)
        {
            return;
        }
        let mid = center(layout.board);
        let offset = [cursor.x as f32 - mid[0], cursor.y as f32 - mid[1]];
        let old = self.zoom;
        self.zoom = (old * 1.18_f32.powf(lines.clamp(-3.0, 3.0))).clamp(0.7, 1.85);
        let adjustment = (self.zoom.recip() - old.recip()) / layout.chart_scale(self.chapter);
        self.center = [
            (self.center[0] + offset[0] * adjustment).clamp(-320.0, 320.0),
            (self.center[1] + offset[1] * adjustment).clamp(-230.0, 230.0),
        ];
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
    Reset,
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
    fn new((width, height): (u32, u32), detail: bool) -> Self {
        let [width, height] = [width as f32, height as f32];
        let s = (width / 900.0).min(height / 570.0).clamp(0.45, 2.0);
        let side = 164.0 * s;
        let drawer = if detail { 278.0 * s } else { 0.0 };
        let y = 56.0 * s;
        let h = (height - 100.0 * s).max(0.0);
        Self {
            scale: s,
            width,
            height,
            sidebar: [12.0 * s, y, side, h],
            board: [
                (side + 24.0 * s),
                y,
                (width - side - drawer - 36.0 * s).max(0.0),
                h,
            ],
            detail: [width - drawer - 6.0 * s, y, drawer, h],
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
            [440.0, 372.0]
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

    fn reset(&self) -> Rect {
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

    fn node(&self, view: &View, entry: &Node) -> Rect {
        let s = self.chart_scale(view.chapter) * view.zoom;
        let [x, y] = center(self.board);
        [
            x + (entry.point[0] + view.center[0] - 18.0) * s,
            y + (entry.point[1] + view.center[1] - 18.0) * s,
            36.0 * s,
            36.0 * s,
        ]
    }

    fn link(&self, index: usize) -> Rect {
        let [x, y, w, h] = self.detail;
        let s = self.scale;
        [
            x + 12.0 * s,
            y + h - (99.0 + index as f32 * 26.0) * s,
            w - 24.0 * s,
            22.0 * s,
        ]
    }
}

fn center([x, y, w, h]: Rect) -> [f32; 2] {
    [x + w * 0.5, y + h * 0.5]
}

fn prerequisites(task: Task) -> &'static [Task] {
    match task {
        Workbench | ToolCollection => &[Tool],
        WoodStock | FireStarter | WareMade | Fishing | Pen => &[Workbench],
        Knife => &[WoodStock],
        SieveReady => &[Knife],
        ScreenSand | ScreenGravel => &[SieveReady],
        AdobeMade => &[ScreenSand],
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
    let layout = Layout::new(size, view.detail);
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
    if view.detail && inside(layout.detail, cursor) {
        if inside(layout.back(), cursor) {
            return Click::Back;
        }
        if inside(layout.favorite(), cursor) {
            return Click::Favorite;
        }
        if let Some(task) = view.current(progress) {
            if action_label(task, progress).is_some() && inside(layout.action(false), cursor) {
                return Click::Action;
            }
            let links = prerequisites(task);
            if let Some(link) = links
                .iter()
                .copied()
                .enumerate()
                .find_map(|(i, t)| inside(layout.link(i), cursor).then_some(t))
            {
                return Click::Task(link);
            }
        }
        return Click::None;
    }
    if inside(layout.reset(), cursor) {
        return Click::Reset;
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
        Charcoal => Item::Charcoal,
        Refractory => Item::RefractoryBrick,
        ScreenSand => Item::SievedSand,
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
            "打树叶找木棍，徒手采草或蕨取草纤维，挖沙子或沙砾找小石头。",
            "按 E 打开背包，用两格草纤维编草绳。草绳、小石头和木棍放进任意三格。",
            "点产物槽开始计时，完成后再点一次取出小石工具。",
        ],
        Workbench => &[
            "用小石工具砍树，捡起原木后放在地上。持工具对准原木按住右键 2 秒去皮，再按住右键 4 秒雕台。",
            "留下另一段去皮木。把它和小石工具放进格子加工成木材，用于做筛架、窑芯和器具。",
        ],
        Water => &[
            "用小石刀和木材雕木杯。站在岸上，持杯对水右键装生水。",
            "持三根木棍对地面右键堆柴。加树皮或叶片，持简易引火具右键点火。",
            "向火堆加入小石头和生水杯，等水烧开。夜里也可在火边取暖、晾干。",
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
            "取得一份皮革，与小石刀同放合成格，切成四条。刀会留下并磨损一点。",
            "两条皮革配一份草绳编网。工作台上排三块木材，中排左右各一根木棍做筛架。",
            "把筛架放在实心地面上，持筛网右键安装。空手右键可取回筛网。",
        ],
        ScreenSand => &[
            "沙滩挖沙子，或从干地找砂土。持其中一种对准已装网的筛架，按住右键筛分。",
            "每份 1.5 秒，细砂落在筛架下方。靠近拾取，带去制湿土坯、锅坯或砖坯。",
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
            "从水底浅处采黏土。直接用黏土成型为罐坯；两份黏土加一份筛过的砂可做锅坯。",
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
            "用小麦引牛羊，或用小麦种子引鸡。进入圈舍后关门。",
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

fn task_route(canvas: &mut Canvas, from: Rect, to: Rect, color: [f32; 4]) {
    let start = center(from);
    let end = center(to);
    let [dx, dy] = [end[0] - start[0], end[1] - start[1]];
    let length = dx.hypot(dy);
    if length < 1.0 {
        return;
    }
    let [ux, uy] = [dx / length, dy / length];
    let scale = canvas.scale;
    let setback = (to[2] * 0.5 / ux.abs()).min(to[3] * 0.5 / uy.abs()) + 3.0 * scale;
    let tip = [end[0] - ux * setback, end[1] - uy * setback];
    let foot = [tip[0] - ux * 5.0 * scale, tip[1] - uy * 5.0 * scale];
    let width = 2.5 * scale;
    connector(canvas, start, tip, color, scale * 0.65);
    canvas.polygon(
        &[
            tip,
            [foot[0] - uy * width, foot[1] + ux * width],
            [foot[0] + uy * width, foot[1] - ux * width],
        ],
        color,
    );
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

fn detail(canvas: &mut Canvas, layout: &Layout, task: Task, progress: &StoneAgeProgress) {
    let area @ [x, y, w, h] = layout.detail;
    let s = layout.scale;
    canvas.guide_panel(area, theme::PANEL, 0.05);
    button(canvas, layout.back(), "返回", false);
    canvas.catalog_icon(
        [x + 12.0 * s, y + 16.0 * s, 25.0 * s, 25.0 * s],
        node(task).icon,
    );
    canvas.text(x + 12.0 * s, y + 57.0 * s, node(task).title, TEXT);
    let status = if progress.achieved(task) {
        "已完成"
    } else {
        "待完成"
    };
    canvas.text(x + 12.0 * s, y + 77.0 * s, status, ACTIVE);
    let mut top = y + 108.0 * s;
    for step in steps(task) {
        top = wrapped(canvas, [x + 12.0 * s, top, w - 24.0 * s, 0.0], step, TEXT) + 7.0 * s;
    }
    if task == ToolCollection {
        for (index, item) in StoneAgeProgress::COLLECTIBLE_STONE_TOOLS
            .into_iter()
            .enumerate()
        {
            let done = progress.collected_tool(item);
            let x = x + (12.0 + 125.0 * (index % 2) as f32) * s;
            let y = top + (index / 2) as f32 * 26.0 * s;
            canvas.catalog_icon([x, y, 16.0 * s, 16.0 * s], item);
            canvas.text(
                x + 20.0 * s,
                y + 3.0 * s,
                crate::catalog_data::chinese_name(item).unwrap_or_else(|| item.label()),
                if done { theme::COMPLETE } else { MUTED },
            );
            if done {
                let px = x + 117.0 * s;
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
    let layout = Layout::new(size, view.detail);
    let s = layout.scale;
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
            let b = layout.node(view, n);
            for &from in prerequisites(n.task).iter().filter(|&&task| visible(task)) {
                let a = layout.node(view, node(from));
                if layout.node_fits(a) && layout.node_fits(b) {
                    let color = if progress.achieved(from) {
                        theme::COMPLETE
                    } else if Task::T0_REQUIRED.contains(&n.task) {
                        [0.63, 0.52, 0.35, 0.85]
                    } else {
                        theme::ROUTE
                    };
                    task_route(&mut canvas, a, b, color);
                }
            }
        }
        for n in view.visible(progress) {
            canvas.scale = s;
            let area @ [x, y, w, h] = layout.node(view, n);
            if !layout.node_fits(area) {
                continue;
            }
            let selected = selected_task == Some(n.task);
            let hover = cursor.is_some_and(|p| inside(area, p));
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
        button(&mut canvas, layout.reset(), "居中", false);
        if view.detail
            && let Some(task) = view.current(progress)
        {
            detail(&mut canvas, &layout, task, progress);
        }
    }
    canvas.text(
        20.0 * s,
        layout.height - 24.0 * s,
        match view.chapter {
            Chapter::Start => "[ ] 章节   Esc 返回",
            Chapter::Farming if progress.first_sown.is_some() => "M 定位田块   [ ] 章节   Esc 返回",
            Chapter::Farming => "M 打开农作物支线   [ ] 章节   Esc 返回",
            _ => "拖动空白处移动   滚轮缩放   [ ] 章节   B 收藏",
        },
        MUTED,
    );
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
        let [x, y] = center(Layout::new(size, false).chapter(3));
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
        let layout = Layout::new(size, false);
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
    fn node_hits_move_with_pan_and_zoom() {
        let size = (1280, 800);
        let progress = StoneAgeProgress::default();
        let mut book = View::default();
        book.select_chapter(StoneAge, &progress);
        let layout = Layout::new(size, false);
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
