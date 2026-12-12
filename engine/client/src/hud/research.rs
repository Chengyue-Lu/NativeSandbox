use engine_core::{
    BlockPosition, Survival,
    content::Item,
    research::{Project, STUDIES, Status, Study},
};
use winit::dpi::PhysicalPosition;

use crate::bindings::{Bindings, Control};

use super::{Canvas, HudVertex, TEXT, guide_theme as theme, inside};

type Color = [f32; 4];
const FOREST: Color = [0.033, 0.086, 0.056, 1.0];
const LEAF: Color = [0.074, 0.187, 0.089, 1.0];
const PAPER: Color = [0.88, 0.78, 0.55, 1.0];
const INK: Color = [0.032, 0.067, 0.036, 1.0];
const BROWN: Color = [0.125, 0.088, 0.046, 1.0];
const STRAW: Color = [0.91, 0.62, 0.20, 1.0];

#[derive(Clone, Copy)]
pub(crate) enum Pick {
    Close,
    Help,
    Start(Project),
}

type Rect = [f32; 4];

struct Layout {
    panel: Rect,
    scale: f32,
}

impl Layout {
    fn new(size: (u32, u32), visible: usize) -> Self {
        let width = size.0 as f32;
        let height = size.1 as f32;
        let content_height = 94.0 + visible.max(1) as f32 * 39.0;
        let scale = super::gui_scale((width / 640.0).clamp(0.75, 2.6))
            .min((width - 24.0) / 490.0)
            .min((height - 16.0) / content_height);
        let panel_width = 490.0 * scale;
        let panel_height = content_height * scale;
        Self {
            panel: [
                (width - panel_width) * 0.5,
                (height - panel_height) * 0.5,
                panel_width,
                panel_height,
            ],
            scale,
        }
    }

    fn row(&self, index: usize) -> Rect {
        let [x, y, w, _] = self.panel;
        let s = self.scale;
        [
            x + 13.0 * s,
            y + (56.0 + index as f32 * 39.0) * s,
            w - 26.0 * s,
            34.0 * s,
        ]
    }

    fn start(&self, row: Rect) -> Rect {
        let [x, y, w, _] = row;
        let s = self.scale;
        [x + w - 104.0 * s, y + 5.0 * s, 99.0 * s, 24.0 * s]
    }

    fn help(&self) -> Rect {
        let [x, y, w, h] = self.close();
        [x - w - 6.0 * self.scale, y, w, h]
    }

    fn close(&self) -> Rect {
        let [x, y, w, _] = self.panel;
        let s = self.scale;
        [x + w - 75.0 * s, y + 10.0 * s, 62.0 * s, 24.0 * s]
    }
}

fn observed(mode: &Survival, tick: u64) -> Vec<(&'static Study, Status)> {
    STUDIES
        .iter()
        .filter_map(|study| {
            mode.research_status(study.project, tick)
                .map(|status| (study, status))
        })
        .collect()
}

pub(crate) fn click(
    size: (u32, u32),
    mode: &Survival,
    desk: BlockPosition,
    help: bool,
    tick: u64,
    pointer: PhysicalPosition<f64>,
) -> Option<Pick> {
    let studies = observed(mode, tick);
    let layout = Layout::new(size, if help { 3 } else { studies.len() });
    if inside(layout.help(), pointer) {
        return Some(Pick::Help);
    }
    if inside(layout.close(), pointer) {
        return Some(Pick::Close);
    }
    if help || !mode.has_research_kit() || mode.research_at(desk, tick).is_some() {
        return None;
    }
    studies
        .iter()
        .enumerate()
        .find_map(|(index, (study, status))| {
            (matches!(status, Status::Waiting | Status::Paused { .. })
                && inside(layout.start(layout.row(index)), pointer))
            .then_some(Pick::Start(study.project))
        })
}

fn button(canvas: &mut Canvas, bounds: Rect, text: &str, hover: bool, enabled: bool) {
    let [x, y, w, h] = bounds;
    let s = canvas.scale;
    let (fill, ink) = match (enabled, hover) {
        (true, true) => (STRAW, INK),
        (true, false) => (LEAF, TEXT),
        (false, _) => ([0.68, 0.61, 0.40, 1.0], INK),
    };
    canvas.soft_rect(bounds, 2.0 * s, fill);
    let width = canvas.text_width(text);
    canvas.text(x + (w - width) * 0.5, y + h * 0.5 - 5.0 * s, text, ink);
}

pub(crate) fn screen(
    size: (u32, u32),
    mode: &Survival,
    desk: BlockPosition,
    cursor: Option<PhysicalPosition<f64>>,
    help: bool,
    tick: u64,
    controls: Bindings,
    notice: &str,
) -> Vec<HudVertex> {
    let studies = observed(mode, tick);
    let layout = Layout::new(size, if help { 3 } else { studies.len() });
    let [x, y, w, h] = layout.panel;
    let s = layout.scale;
    let hovered = |rect| cursor.is_some_and(|pointer| inside(rect, pointer));
    let current = mode.research_at(desk, tick).map(|(project, _)| project);
    let has_kit = mode.has_research_kit();
    let can_start = current.is_none() && has_kit;
    let mut canvas = Canvas {
        size: [size.0 as f32, size.1 as f32],
        scale: s,
        vertices: Vec::new(),
    };
    canvas.rect(
        0.0,
        0.0,
        size.0 as f32,
        size.1 as f32,
        [0.012, 0.023, 0.017, 1.0],
    );
    canvas.guide_panel(layout.panel, FOREST, 0.06);
    canvas.catalog_icon([x + 11.0 * s, y + 8.0 * s, 28.0 * s, 28.0 * s], Item::Wheat);
    canvas.text(x + 44.0 * s, y + 17.0 * s, "农作台", STRAW);
    canvas.text(
        x + 89.0 * s,
        y + 17.0 * s,
        if help { "工位说明" } else { "研究记录" },
        PAPER,
    );
    canvas.rect(
        x + 13.0 * s,
        y + 43.0 * s,
        w - 26.0 * s,
        s,
        [0.48, 0.34, 0.12, 1.0],
    );
    button(
        &mut canvas,
        layout.close(),
        "关闭",
        hovered(layout.close()),
        true,
    );
    button(
        &mut canvas,
        layout.help(),
        if help { "返回" } else { "说明" },
        hovered(layout.help()),
        true,
    );
    if help {
        let use_key = controls.caption(Control::Use);
        let record = format!("手持纸笔，对准流动的水、成熟麦穗或栽下的树苗按 {use_key}。");
        for (i, (icon, title, detail)) in [
            (Item::PaperAndPen, "记录观察", record.as_str()),
            (
                Item::BreedingTable,
                "开始研究",
                "带纸笔和所列材料回农作台，选一项课题。启动时扣材料，纸笔保留。",
            ),
            (
                Item::AdvancedWorkbench,
                "制作设备",
                "离开后研究继续。完成后，在高级工作台按图鉴制作对应设备。",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let row @ [left, top, width, _] = layout.row(i);
            canvas.soft_rect(row, 2.0 * s, PAPER);
            canvas.catalog_icon([left + 3.0 * s, top + 2.0 * s, 30.0 * s, 30.0 * s], icon);
            canvas.text(left + 37.0 * s, top + 5.0 * s, title, INK);
            canvas.catalog_text(
                [left + 37.0 * s, top + 20.0 * s, width - 44.0 * s, 12.0 * s],
                detail,
                BROWN,
            );
        }
        canvas.text(
            x + 14.0 * s,
            y + h - 23.0 * s,
            "每台同时研究一项。拆台后保留进度，可在另一台继续。",
            PAPER,
        );
        return canvas.vertices;
    }
    if studies.is_empty() {
        let row @ [left, top, width, _] = layout.row(0);
        canvas.soft_rect(row, 2.0 * s, PAPER);
        canvas.catalog_icon(
            [left + 4.0 * s, top + 3.0 * s, 28.0 * s, 28.0 * s],
            Item::PaperAndPen,
        );
        canvas.catalog_text(
            [left + 36.0 * s, top + 12.0 * s, width - 42.0 * s, 12.0 * s],
            "暂无观察记录",
            INK,
        );
    }
    for (index, (study, status)) in studies.iter().enumerate() {
        let row @ [left, top, width, _] = layout.row(index);
        canvas.soft_rect(row, 2.0 * s, PAPER);
        let title_left = left + 10.0 * s;
        canvas.text(title_left, top + 5.0 * s, study.title, INK);
        let offset = canvas.text_width(study.title) + 12.0 * s;
        canvas.catalog_text(
            [
                title_left + offset,
                top + 5.0 * s,
                width - offset - 120.0 * s,
                12.0 * s,
            ],
            study.observation.label(),
            BROWN,
        );
        let (label, enabled) = match status {
            Status::Waiting => ("开始研究".into(), can_start),
            Status::Running { seconds } => {
                let progress = 1.0 - *seconds as f32 / f32::from(study.seconds);
                let span = width - 124.0 * s;
                canvas.rect(
                    title_left,
                    top + 22.0 * s,
                    span,
                    4.0 * s,
                    [0.54, 0.43, 0.26, 1.0],
                );
                canvas.rect(title_left, top + 22.0 * s, span * progress, 4.0 * s, LEAF);
                let scope = if current == Some(study.project) {
                    "剩余"
                } else {
                    "其他台"
                };
                (format!("{scope} {seconds} 秒"), false)
            }
            Status::Paused { seconds } => (format!("续研 {seconds} 秒"), can_start),
            Status::Complete => ("已完成".into(), false),
        };
        let subtitle = match status {
            Status::Waiting => {
                let materials = study
                    .cost
                    .iter()
                    .map(|&(item, count)| {
                        let name = crate::catalog_data::chinese_name(item).unwrap_or(item.label());
                        format!("{name}×{count}")
                    })
                    .collect::<Vec<_>>()
                    .join("　");
                format!("{materials}    {} 秒", study.seconds)
            }
            Status::Paused { .. } => "已投入材料，可继续研究".into(),
            Status::Complete => "可在高级工作台制作".into(),
            Status::Running { .. } => String::new(),
        };
        canvas.catalog_text(
            [title_left, top + 20.0 * s, width - 120.0 * s, 12.0 * s],
            &subtitle,
            BROWN,
        );
        let start = layout.start(row);
        button(&mut canvas, start, &label, hovered(start), enabled);
    }
    let hint = if !notice.is_empty() {
        notice
    } else if current.is_some() {
        "本台研究中"
    } else if !has_kit {
        "开始研究时需随身携带纸笔"
    } else {
        ""
    };
    canvas.catalog_text(
        [x + 14.0 * s, y + h - 23.0 * s, w - 28.0 * s, 12.0 * s],
        hint,
        PAPER,
    );
    canvas.vertices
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
