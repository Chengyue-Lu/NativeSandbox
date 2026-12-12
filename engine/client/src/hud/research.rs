use engine_core::{
    BlockPosition, Survival,
    content::Item,
    research::{Project, STUDIES, Status, Study, Unlock},
};
use winit::dpi::PhysicalPosition;

use crate::bindings::{Bindings, Control};

use super::{Canvas, HudVertex, TEXT, guide_theme as theme, inside};

type Color = [f32; 4];
type Rect = [f32; 4];
const INK: Color = [0.026, 0.061, 0.033, 1.0];
const LEAF: Color = [0.070, 0.159, 0.065, 1.0];
const COVER: Color = [0.031, 0.087, 0.054, 1.0];
const BROWN: Color = [0.173, 0.098, 0.042, 1.0];
const STRAW: Color = [0.73, 0.424, 0.109, 1.0];
const RULE: Color = [0.56, 0.406, 0.20, 0.56];
const PAPER: Color = [0.927, 0.814, 0.581, 1.0];
const CLOSE: Rect = [413., 23., 34., 19.];
const HELP: Rect = [174., 23., 37., 19.];
const START: Rect = [285., 222., 130., 24.];
const SKETCH: Rect = [266., 56., 168., 72.];
const PREVIOUS_PAGE: Rect = [23., 246., 26., 18.];
const NEXT_PAGE: Rect = [187., 246., 26., 18.];
const STUDIES_PER_PAGE: usize = 10;

#[derive(Clone, Copy, Default)]
pub(crate) struct Navigation {
    pub selected: Option<Project>,
    pub page: Option<usize>,
}

#[derive(Clone, Copy)]
pub(crate) enum Pick {
    Close,
    Help,
    Select(Project),
    Page(usize),
    Lookup(Unlock),
    Start(Project),
}

// Coordinates are on a 468 × 284 spread. The same transform is used for text,
// the paper edges and hit testing, including when the GUI scale is clamped.
#[derive(Clone, Copy)]
struct Layout {
    x: f32,
    y: f32,
    scale: f32,
}

impl Layout {
    fn new((width, height): (u32, u32)) -> Self {
        let (w, h) = (width as f32, height as f32);
        let scale = super::gui_scale((w / 648.).clamp(0.85, 3.0))
            .min(w / 514.)
            .min(h / 332.);
        Self {
            x: ((w - 468. * scale) * 0.5).round(),
            y: ((h - 284. * scale) * 0.5).round(),
            scale,
        }
    }

    fn rect(self, [x, y, w, h]: Rect) -> Rect {
        [
            self.x + x * self.scale,
            self.y + y * self.scale,
            w * self.scale,
            h * self.scale,
        ]
    }

    fn row(index: usize) -> Rect {
        [23., 54. + index as f32 * 19., 190., 18.]
    }
}

struct Page<'a> {
    canvas: &'a mut Canvas,
    layout: Layout,
    cursor: Option<PhysicalPosition<f64>>,
}

impl Page<'_> {
    fn hovering(&self, rect: Rect) -> bool {
        self.cursor
            .is_some_and(|p| inside(self.layout.rect(rect), p))
    }

    fn fill(&mut self, rect: Rect, color: Color) {
        let [x, y, w, h] = self.layout.rect(rect);
        self.canvas.rect(x, y, w, h, color);
    }

    fn icon(&mut self, rect: Rect, item: Item) {
        self.canvas.catalog_icon(self.layout.rect(rect), item);
    }

    fn label(&mut self, x: f32, y: f32, text: &str, color: Color) {
        let [x, y, ..] = self.layout.rect([x, y, 0., 0.]);
        self.canvas.text(x, y, text, color);
    }

    fn center(&mut self, x: f32, y: f32, text: &str, color: Color) {
        self.label(
            x - self.canvas.text_width(text) * 0.5 / self.layout.scale,
            y,
            text,
            color,
        );
    }

    fn control(&mut self, rect: Rect, label: &str, primary: bool) {
        let [x, y, w, h] = rect;
        let hover = self.hovering(rect);
        let (fill, ink) = match (primary, hover) {
            (true, true) => (LEAF, TEXT),
            (true, false) => (COVER, PAPER),
            (false, true) => ([0.66, 0.65, 0.33, 1.], INK),
            (false, false) => ([0.80, 0.676, 0.416, 1.], BROWN),
        };
        self.fill([x, y + 1., w, h], if primary { BROWN } else { RULE });
        self.fill(rect, fill);
        if primary {
            self.fill([x + 2., y + 2., w - 4., 1.], [0.61, 0.71, 0.32, 0.4]);
            for dx in [7., w - 10.] {
                self.fill([x + dx, y + h * 0.5 - 1., 3., 3.], STRAW);
            }
        }
        self.center(x + w * 0.5, y + h * 0.5 - 5., label, ink);
    }

    fn binding(&mut self) {
        // Dark green cloth, stepped fore-edges and a shadow confined to the book.
        self.fill([1., 10., 468., 273.], [0., 0., 0., 0.32]);
        self.fill([0., 6., 468., 273.], INK);
        self.fill([2., 8., 464., 269.], COVER);
        for x in [3., 451.] {
            for y in [9., 264.] {
                self.fill([x, y, 14., 12.], STRAW);
                self.fill([x + 5., y + 4., 4., 4.], BROWN);
            }
        }
        for side in [0., 1.] {
            let edge = 8. + side * 226.;
            for (dy, color) in [
                (9., BROWN),
                (7., [0.55, 0.38, 0.19, 1.]),
                (5., [0.86, 0.676, 0.37, 1.]),
                (4., RULE),
                (2., [0.80, 0.585, 0.282, 1.]),
                (0., PAPER),
            ] {
                self.fill([edge, dy + 6., 226., 255.], color);
                self.fill([edge + 9., dy + 4., 208., 259.], color);
                self.fill([edge + 26., dy + 2., 174., 263.], color);
                self.fill([edge + 56., dy, 114., 267.], color);
            }
            let inward = if side == 0. { 1. } else { -1. };
            for (width, alpha) in [(15., 0.055), (8., 0.09), (4., 0.14), (2., 0.23)] {
                let start = if side == 0. { 234. - width } else { 234. };
                self.fill([start, 6., width, 255.], [0.24, 0.112, 0.037, alpha]);
            }
            self.fill([234. - inward * 7., 8., 1., 251.], [1., 0.96, 0.73, 0.55]);
            self.fill([edge + 16., 48., 190., 1.], RULE);
        }
        self.fill([233., 6., 2., 258.], BROWN);
        for y in [28., 80., 132., 184., 236.] {
            self.fill([230., y, 8., 3.], BROWN);
            self.fill([231., y, 6., 1.], STRAW);
        }
        // The cloth bookmark is sandwiched between the lower page edges.
        self.fill([393., 265., 15., 13.], [0.42, 0.062, 0.021, 1.]);
        for n in [0., 1., 2., 3.] {
            self.fill(
                [393. + n * 2., 278., 2., 7. - n * 2.],
                [0.42, 0.062, 0.021, 1.],
            );
            self.fill(
                [406. - n * 2., 278., 2., 7. - n * 2.],
                [0.42, 0.062, 0.021, 1.],
            );
        }
        self.fill([396., 266., 1., 12.], STRAW);
    }

    fn header(&mut self, help: bool, title: &str) {
        self.icon([21., 17., 29., 29.], Item::Wheat);
        self.canvas.scale *= 1.19;
        self.label(
            52.,
            26.,
            if help {
                "田间观察"
            } else {
                "农作台手记"
            },
            INK,
        );
        self.label(257., 26., title, INK);
        self.canvas.scale = self.layout.scale;
        self.control(HELP, if help { "返回" } else { "说明" }, false);
        self.control(CLOSE, "关闭", false);
    }

    fn leaflet(&mut self, controls: Bindings) {
        self.header(true, "研究与制作");
        self.icon([81., 53., 74., 74.], Item::PaperAndPen);
        self.center(118., 131., "带上纸笔", INK);
        self.center(
            118.,
            149.,
            &format!("手持纸笔，按 {} 记录", controls.caption(Control::Use)),
            BROWN,
        );
        self.fill([38., 171., 160., 1.], RULE);
        for (i, (icon, example)) in [
            (Item::WaterCup, "流水　水车与提水斗"),
            (Item::Wheat, "熟麦　石磨与脱粒机"),
            (Item::OakSapling, "树苗　林地根灌"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 180. + i as f32 * 22.;
            self.icon([47., y, 20., 20.], icon);
            self.label(73., y + 5., example, INK);
        }
        for (i, (icon, title, a, b)) in [
            (
                Item::BreedingTable,
                "选择课题",
                "带纸笔和材料回到农作台。",
                "开始研究时扣除材料，保留纸笔。",
            ),
            (
                Item::FiberPaper,
                "等待研究",
                "每台同时研究一项，离开后继续。",
                "拆台保留进度，可换一台继续。",
            ),
            (
                Item::AdvancedWorkbench,
                "制作设备",
                "完成研究后，按图鉴准备材料，",
                "在高级工作台制作对应设备。",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 60. + i as f32 * 65.;
            self.icon([256., y - 6., 25., 25.], icon);
            self.label(284., y + 1., title, LEAF);
            self.label(259., y + 21., a, BROWN);
            self.label(259., y + 36., b, BROWN);
        }
    }
}

fn unlock_name(unlock: Unlock) -> &'static str {
    match unlock {
        Unlock::BarkPaper => "树皮抄纸",
        Unlock::Mulch => "树皮覆盖",
        Unlock::Item(item) => crate::catalog_data::chinese_name(item).unwrap_or(item.label()),
    }
}

fn result_slot(index: usize, total: usize) -> Rect {
    let width = 184. / total as f32;
    [258. + index as f32 * width, 169., width, 55.]
}

pub(crate) struct Book {
    layout: Layout,
    studies: Vec<(&'static Study, Status)>,
    selected: Option<usize>,
    page: usize,
    current: Option<Project>,
    kit: bool,
    help: bool,
}

impl Book {
    pub(crate) fn new(
        size: (u32, u32),
        mode: &Survival,
        desk: BlockPosition,
        tick: u64,
        navigation: Navigation,
        help: bool,
    ) -> Self {
        let current = mode.research_at(desk, tick).map(|(project, _)| project);
        let studies: Vec<_> = STUDIES
            .iter()
            .filter_map(|study| {
                mode.research_status(study.project, tick)
                    .map(|status| (study, status))
            })
            .collect();
        let selected = studies
            .iter()
            .position(|(study, _)| Some(study.project) == navigation.selected.or(current))
            .or_else(|| {
                studies
                    .iter()
                    .position(|(_, s)| matches!(s, Status::Waiting | Status::Paused { .. }))
            })
            .or_else(|| (!studies.is_empty()).then_some(0));
        let page = navigation
            .page
            .unwrap_or_else(|| selected.unwrap_or(0) / STUDIES_PER_PAGE)
            .min(studies.len().div_ceil(STUDIES_PER_PAGE).saturating_sub(1));
        Self {
            layout: Layout::new(size),
            studies,
            selected,
            page,
            current,
            kit: mode.has_research_kit(),
            help,
        }
    }

    fn page_count(&self) -> usize {
        self.studies.len().div_ceil(STUDIES_PER_PAGE)
    }

    fn index_rows(&self) -> impl Iterator<Item = (usize, &(&'static Study, Status))> {
        self.studies
            .iter()
            .enumerate()
            .skip(self.page * STUDIES_PER_PAGE)
            .take(STUDIES_PER_PAGE)
    }

    fn can_start(&self, status: Status) -> bool {
        self.kit
            && self.current.is_none()
            && matches!(status, Status::Waiting | Status::Paused { .. })
    }

    pub(crate) fn click(&self, pointer: PhysicalPosition<f64>) -> Option<Pick> {
        let hit = |rect| inside(self.layout.rect(rect), pointer);
        if hit(CLOSE) {
            return Some(Pick::Close);
        }
        if hit(HELP) {
            return Some(Pick::Help);
        }
        if self.help {
            return None;
        }
        if hit(PREVIOUS_PAGE) && self.page > 0 {
            return Some(Pick::Page(self.page - 1));
        }
        if hit(NEXT_PAGE) && self.page + 1 < self.page_count() {
            return Some(Pick::Page(self.page + 1));
        }
        let (study, status) = self.studies[self.selected?];
        if hit(START) && self.can_start(status) {
            return Some(Pick::Start(study.project));
        }
        if hit(SKETCH) {
            return study.unlocks.first().copied().map(Pick::Lookup);
        }
        if status == Status::Complete
            && let Some(unlock) =
                study.unlocks.iter().enumerate().find_map(|(i, unlock)| {
                    hit(result_slot(i, study.unlocks.len())).then_some(*unlock)
                })
        {
            return Some(Pick::Lookup(unlock));
        }
        self.index_rows().find_map(|(i, (study, _))| {
            hit(Layout::row(i % STUDIES_PER_PAGE)).then_some(Pick::Select(study.project))
        })
    }

    pub(super) fn draw(
        &self,
        canvas: &mut Canvas,
        cursor: Option<PhysicalPosition<f64>>,
        controls: Bindings,
        notice: &str,
    ) {
        canvas.scale = self.layout.scale;
        let mut page = Page {
            canvas,
            layout: self.layout,
            cursor,
        };
        page.binding();
        if self.help {
            page.leaflet(controls);
            return;
        }
        let Some(index) = self.selected else {
            page.header(false, "");
            page.center(118., 125., "持纸笔记录后，课题会显示在这里。", BROWN);
            return;
        };
        let (study, status) = self.studies[index];
        page.header(false, study.title);
        for (i, (topic, state)) in self.index_rows() {
            let row @ [x, y, w, h] = Layout::row(i % STUDIES_PER_PAGE);
            let active = i == index;
            if active || page.hovering(row) {
                page.fill(
                    row,
                    if active {
                        [0.66, 0.694, 0.368, 1.]
                    } else {
                        [0.874, 0.757, 0.445, 1.]
                    },
                );
                page.fill([x, y, 2., h], LEAF);
            }
            let marker = match state {
                Status::Waiting => "待研究",
                Status::Running { .. } if Some(topic.project) == self.current => "研究中",
                Status::Running { .. } => "其他台",
                Status::Paused { .. } => "已暂停",
                Status::Complete => "已完成",
            };
            page.label(x + 7., y + 4., &format!("{:02}", i + 1), BROWN);
            page.label(x + 29., y + 4., topic.title, INK);
            page.label(x + 148., y + 4., marker, if active { INK } else { BROWN });
            page.fill([x + 3., y + h, w - 6., 0.6], RULE);
        }
        if self.studies.len() <= 6 {
            // A pressed wheat sprig in the unused margin of the index.
            for (x, y, dir) in [(109., 196., -1.), (118., 179., 0.), (127., 190., 1.)] {
                for i in 0..10 {
                    let d = i as f32;
                    page.fill(
                        [x - dir * d, y + 19. + d * 2., 1.5, 3.],
                        [0.38, 0.38, 0.106, 1.],
                    );
                }
                for i in 0..4 {
                    let z = y + 4. * i as f32;
                    page.fill([x - 4., z, 3., 3.], STRAW);
                    page.fill([x + 1., z + 2., 3., 3.], STRAW);
                    page.fill([x - 1., z + 2., 2., 5.], [0.51, 0.29, 0.055, 1.]);
                }
                page.fill([x - 1., y - 4., 2., 5.], STRAW);
            }
        }
        let done = self
            .studies
            .iter()
            .filter(|(_, s)| *s == Status::Complete)
            .count();
        if self.page_count() > 1 {
            if self.page > 0 {
                page.control(PREVIOUS_PAGE, "<", false);
            }
            if self.page + 1 < self.page_count() {
                page.control(NEXT_PAGE, ">", false);
            }
            page.center(
                118.,
                250.,
                &format!("{} / {}", self.page + 1, self.page_count()),
                BROWN,
            );
        } else {
            page.center(
                118.,
                248.,
                &format!("已完成  {done} / {}", self.studies.len()),
                BROWN,
            );
        }
        if page.hovering(SKETCH) {
            page.fill(SKETCH, [0.58, 0.49, 0.29, 0.16]);
        }
        // An ink-grid sketch area for the actual equipment or material.
        for i in 0..=14 {
            page.fill(
                [266. + i as f32 * 12., 56., 0.55, 72.],
                [0.22, 0.31, 0.102, 0.12],
            );
        }
        for i in 0..=6 {
            page.fill(
                [266., 56. + i as f32 * 12., 168., 0.55],
                [0.22, 0.31, 0.102, 0.12],
            );
        }
        if let Some(unlock) = study.unlocks.first() {
            page.icon([302., 44., 96., 96.], unlock.item());
        }
        page.center(
            350.,
            135.,
            &format!("观察　{}", study.observation.label()),
            BROWN,
        );
        page.fill([257., 150., 186., 1.], RULE);
        if status == Status::Waiting {
            page.label(259., 157., "研究材料", INK);
            page.label(400., 157., &format!("{} 秒", study.seconds), BROWN);
            let step = 184. / study.cost.len() as f32;
            for (i, &(item, count)) in study.cost.iter().enumerate() {
                let x = 258. + step * (i as f32 + 0.5);
                page.icon([x - 15., 169., 30., 30.], item);
                let name = crate::catalog_data::chinese_name(item).unwrap_or(item.label());
                page.center(x, 201., &format!("{name}×{count}"), INK);
            }
        } else {
            match status {
                Status::Running { seconds } | Status::Paused { seconds } => {
                    let label = if matches!(status, Status::Paused { .. }) {
                        "已暂停"
                    } else if self.current == Some(study.project) {
                        "研究中"
                    } else {
                        "另一台研究中"
                    };
                    page.center(350., 169., &format!("{label}　剩余 {seconds} 秒"), INK);
                    let progress = 1. - seconds as f32 / f32::from(study.seconds);
                    page.fill([272., 190., 156., 6.], RULE);
                    page.fill([272., 190., 156. * progress, 6.], LEAF);
                }
                Status::Complete => {
                    page.label(259., 157., "已解锁", LEAF);
                    for (i, &unlock) in study.unlocks.iter().enumerate() {
                        let slot @ [x, y, width, _] = result_slot(i, study.unlocks.len());
                        if page.hovering(slot) {
                            page.fill(slot, [0.66, 0.694, 0.368, 0.6]);
                        }
                        let center = x + width * 0.5;
                        page.icon([center - 17., y + 1., 34., 34.], unlock.item());
                        page.center(center, y + 38., unlock_name(unlock), INK);
                    }
                }
                _ => (),
            }
        }
        if self.can_start(status) {
            page.control(
                START,
                if status == Status::Waiting {
                    "开始研究"
                } else {
                    "继续研究"
                },
                true,
            );
        } else if matches!(status, Status::Waiting | Status::Paused { .. }) {
            page.center(
                350.,
                229.,
                if !self.kit {
                    "需随身携带纸笔"
                } else {
                    "本台正在研究其他课题"
                },
                BROWN,
            );
        }
        if !notice.is_empty() {
            let width = page.canvas.text_width(notice) / self.layout.scale;
            let start = 350. - width.min(181.) * 0.5;
            page.canvas
                .catalog_text(self.layout.rect([start, 249., 181., 12.]), notice, BROWN);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_pages_keep_controls_in_bounds_and_help_blocks_orders() {
        for size in [(640, 360), (1280, 720), (1024, 768), (2560, 1080)] {
            let layout = Layout::new(size);
            let mut book = Book {
                layout,
                studies: STUDIES
                    .iter()
                    .map(|study| (study, Status::Waiting))
                    .collect(),
                selected: Some(0),
                page: 0,
                current: None,
                kit: true,
                help: false,
            };
            let center = |rect| {
                let [x, y, w, h] = layout.rect(rect);
                assert!(x >= 0. && y >= 0. && x + w <= size.0 as f32 && y + h <= size.1 as f32);
                PhysicalPosition::new((x + w / 2.) as f64, (y + h / 2.) as f64)
            };
            for (i, study) in STUDIES.iter().enumerate() {
                assert!(
                    matches!(book.click(center(Layout::row(i))),Some(Pick::Select(p)) if p==study.project)
                );
            }
            assert!(matches!(
                book.click(center(START)),
                Some(Pick::Start(Project::Waterwheel))
            ));
            book.current = Some(Project::FlourMill);
            assert!(book.click(center(START)).is_none());
            book.current = None;
            book.help = true;
            assert!(book.click(center(START)).is_none());
            assert!(matches!(book.click(center(HELP)), Some(Pick::Help)));
            assert!(matches!(book.click(center(CLOSE)), Some(Pick::Close)));
            book.help = false;
            assert!(book.click(center(NEXT_PAGE)).is_none());
            book.studies.push((&STUDIES[0], Status::Waiting));
            assert!(matches!(book.click(center(NEXT_PAGE)), Some(Pick::Page(1))));
            book.page = 1;
            assert!(matches!(
                book.click(center(PREVIOUS_PAGE)),
                Some(Pick::Page(0))
            ));
            assert!(book.click(center(Layout::row(1))).is_none());
            book.studies[0].1 = Status::Complete;
            assert!(matches!(
                book.click(center(result_slot(1, 2))),
                Some(Pick::Lookup(Unlock::Item(Item::WaterwheelBuckets)))
            ));
            assert!(matches!(
                book.click(center(SKETCH)),
                Some(Pick::Lookup(Unlock::Item(Item::WoodenWaterwheel)))
            ));
        }
    }
}

pub(crate) fn hint(size: (u32, u32), label: &str) -> Vec<HudVertex> {
    let width = size.0 as f32;
    let height = size.1 as f32;
    let s = super::overlay_scale(width);
    let mut canvas = Canvas {
        size: [width, height],
        scale: s,
        vertices: Vec::new(),
    };
    let w = canvas.text_width(label) + 18.0 * s;
    let left = (width - w) * 0.5;
    let top = height * 0.5 + 17.0 * s;
    canvas.soft_rect([left, top, w, 20.0 * s], 3.0 * s, theme::PANEL);
    canvas.text(left + 9.0 * s, top + 5.0 * s, label, TEXT);
    canvas.vertices
}
