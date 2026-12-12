use engine_core::{
    Survival,
    research::{Project, STUDIES, Status, Study},
};
use winit::dpi::PhysicalPosition;

use crate::bindings::{Bindings, Control};

use super::{ACTIVE, Canvas, HudVertex, MUTED, TEXT, guide_theme as theme, inside};

#[derive(Clone, Copy)]
pub(crate) enum Pick {
    Close,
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
    tick: u64,
    pointer: PhysicalPosition<f64>,
) -> Option<Pick> {
    let studies = observed(mode, tick);
    let layout = Layout::new(size, studies.len());
    if inside(layout.close(), pointer) {
        return Some(Pick::Close);
    }
    if !mode.has_research_kit() {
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

fn button(canvas: &mut Canvas, bounds: Rect, text: &str, enabled: bool) {
    let [x, y, w, h] = bounds;
    let s = canvas.scale;
    canvas.soft_rect(
        bounds,
        3.0 * s,
        if enabled {
            theme::SELECTED
        } else {
            theme::SURFACE
        },
    );
    let width = canvas.text_width(text);
    canvas.text(
        x + (w - width) * 0.5,
        y + h * 0.5 - 5.0 * s,
        text,
        if enabled { TEXT } else { MUTED },
    );
}

pub(crate) fn screen(
    size: (u32, u32),
    mode: &Survival,
    tick: u64,
    controls: Bindings,
    notice: &str,
) -> Vec<HudVertex> {
    let studies = observed(mode, tick);
    let layout = Layout::new(size, studies.len());
    let [x, y, w, h] = layout.panel;
    let s = layout.scale;
    let mut canvas = Canvas {
        size: [size.0 as f32, size.1 as f32],
        scale: s,
        vertices: Vec::new(),
    };
    canvas.rect(0.0, 0.0, size.0 as f32, size.1 as f32, theme::BACKDROP);
    canvas.guide_panel(layout.panel, theme::PANEL, 0.09);
    canvas.text(x + 14.0 * s, y + 17.0 * s, "农作台  /  研究记录", TEXT);
    button(&mut canvas, layout.close(), "关闭", true);
    if studies.is_empty() {
        let use_key = controls.caption(Control::Use);
        canvas.text(
            x + 14.0 * s,
            y + 57.0 * s,
            &format!("持纸笔对准流水、成熟麦穗或栽下的树苗，用 {use_key} 记录。"),
            TEXT,
        );
    }
    for (index, (study, status)) in studies.iter().enumerate() {
        let row @ [left, top, _, _] = layout.row(index);
        canvas.soft_rect(row, 2.0 * s, theme::SURFACE);
        canvas.text(left + 7.0 * s, top + 5.0 * s, study.title, ACTIVE);
        let materials = study
            .cost
            .iter()
            .map(|&(item, count)| {
                let name = crate::catalog_data::chinese_name(item).unwrap_or(item.label());
                format!("{name}×{count}")
            })
            .collect::<Vec<_>>()
            .join("　");
        canvas.catalog_text(
            [left + 7.0 * s, top + 20.0 * s, w - 143.0 * s, 15.0 * s],
            &format!("{materials}   {} 秒", study.seconds),
            MUTED,
        );
        let (status, enabled) = match status {
            Status::Waiting => ("开始研究".into(), mode.has_research_kit()),
            Status::Running { seconds } => (format!("剩余 {seconds} 秒"), false),
            Status::Paused { seconds } => (format!("续研 {seconds} 秒"), mode.has_research_kit()),
            Status::Complete => ("已完成".into(), false),
        };
        button(&mut canvas, layout.start(row), &status, enabled);
    }
    let hint = if !notice.is_empty() {
        notice
    } else if !mode.has_research_kit() {
        "需要在身上带一套纸笔"
    } else {
        "关面板后，研究仍随世界时间推进"
    };
    canvas.text(x + 14.0 * s, y + h - 23.0 * s, hint, MUTED);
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
