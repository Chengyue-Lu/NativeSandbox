use winit::{dpi::PhysicalPosition, event::MouseScrollDelta};

use super::{ACTIVE, Canvas, HudVertex, MUTED, TEXT, chrome, gui_scale, guide_theme, inside};
use crate::{
    bindings::Bindings,
    catalog::Rect,
    pause::{KeyMenu, KeyRow},
};

const PITCH: f32 = 24.0;
const LIST_TOP: f32 = 43.0;
const FOOTER: f32 = 58.0;
const PANEL_WIDTH: f32 = 352.0;

struct Layout {
    panel: Rect,
    scale: f32,
    rows: usize,
}

impl Layout {
    fn new((width, height): (u32, u32)) -> Self {
        let [width, height] = [width as f32, height as f32];
        let normal = (width / 620.0).min(height / 430.0).clamp(0.75, 2.25);
        let scale = gui_scale(normal)
            .min((width - 22.0) / PANEL_WIDTH)
            .min((height - 22.0) / (LIST_TOP + FOOTER + 4.0 * PITCH));
        let room = (height - 22.0) / scale - LIST_TOP - FOOTER;
        let rows = ((room / PITCH) as usize).clamp(4, KeyMenu::ROWS);
        let w = PANEL_WIDTH * scale;
        let h = (LIST_TOP + PITCH * rows as f32 + FOOTER) * scale;
        Self {
            panel: [(width - w) * 0.5, (height - h) * 0.5, w, h],
            scale,
            rows,
        }
    }

    fn list(&self) -> Rect {
        let [x, y, w, _] = self.panel;
        let s = self.scale;
        [
            x + 16.0 * s,
            y + LIST_TOP * s,
            w - 32.0 * s,
            PITCH * self.rows as f32 * s,
        ]
    }

    fn row(&self, index: usize) -> Rect {
        let [x, y, w, _] = self.list();
        let s = self.scale;
        let gutter = if self.rows < KeyMenu::ROWS {
            9.0 * s
        } else {
            0.0
        };
        [
            x,
            y + index as f32 * PITCH * s,
            w - gutter,
            (PITCH - 3.0) * s,
        ]
    }

    fn footer(&self) -> [(usize, &'static str, Rect); 2] {
        let [x, y, w, h] = self.list();
        let s = self.scale;
        let y = y + h + 26.0 * s;
        [
            (KeyMenu::RESET, "恢复默认按键", [x, y, 118.0 * s, 24.0 * s]),
            (
                KeyMenu::BACK,
                "返回",
                [x + w - 74.0 * s, y, 74.0 * s, 24.0 * s],
            ),
        ]
    }
}

pub(crate) fn reveal(size: (u32, u32), keys: &mut KeyMenu, selected: usize) {
    keys.reveal(selected, Layout::new(size).rows);
}

pub(crate) fn wheel(
    size: (u32, u32),
    keys: &mut KeyMenu,
    selected: &mut usize,
    cursor: PhysicalPosition<f64>,
    delta: MouseScrollDelta,
) {
    let layout = Layout::new(size);
    if inside(layout.list(), cursor) {
        let lines = match delta {
            MouseScrollDelta::LineDelta(_, y) => -3.0 * y,
            MouseScrollDelta::PixelDelta(point) => -point.y as f32 / (PITCH * layout.scale),
        };
        keys.scroll(lines, layout.rows, selected);
    }
}

pub(super) fn hit(size: (u32, u32), keys: KeyMenu, cursor: PhysicalPosition<f64>) -> Option<usize> {
    let layout = Layout::new(size);
    layout
        .footer()
        .into_iter()
        .find_map(|(index, _, rect)| inside(rect, cursor).then_some(index))
        .or_else(|| {
            keys.visible(layout.rows)
                .enumerate()
                .find_map(|(line, row)| row.index().filter(|_| inside(layout.row(line), cursor)))
        })
}

pub(super) fn screen(
    size: (u32, u32),
    selected: usize,
    keys: KeyMenu,
    controls: Bindings,
    notice: &str,
    cursor: Option<PhysicalPosition<f64>>,
) -> Vec<HudVertex> {
    let layout = Layout::new(size);
    let s = layout.scale;
    let size = [size.0 as f32, size.1 as f32];
    let mut canvas = Canvas {
        size,
        vertices: Vec::new(),
        scale: s,
    };
    canvas.rect(0.0, 0.0, size[0], size[1], [0.016, 0.021, 0.027, 0.62]);
    canvas.guide_panel(layout.panel, guide_theme::PANEL, chrome::PANEL_GRAIN);
    let [x, y, w, _] = layout.panel;
    canvas.text(x + 16.0 * s, y + 16.0 * s, "按键绑定", TEXT);
    if !notice.is_empty() {
        canvas.catalog_text(
            [x + 108.0 * s, y + 16.0 * s, w - 124.0 * s, 14.0 * s],
            notice,
            ACTIVE,
        );
    }

    for (line, row) in keys.visible(layout.rows).enumerate() {
        let rect @ [x, y, w, h] = layout.row(line);
        match row {
            KeyRow::Category(group) => {
                let label = group.name();
                let indent = 4.0 * s;
                canvas.aligned_label([x + indent, y, w - indent, h], label, false, ACTIVE);
                let text_end = x + indent + canvas.text_width(label) + 9.0 * s;
                canvas.rect(
                    text_end,
                    y + h * 0.5,
                    x + w - text_end,
                    s.max(1.0),
                    guide_theme::LINE,
                );
            }
            KeyRow::Binding(action) => {
                let listening = keys.listening == Some(action);
                let down = canvas.button_surface(
                    rect,
                    chrome::Button {
                        hovered: cursor.is_some_and(|point| inside(rect, point)),
                        focused: selected == action as usize,
                        selected: listening,
                        ..Default::default()
                    },
                );
                let [x, y, w, h] = canvas.button_face(rect, down);
                canvas.aligned_label(
                    [x + 9.0 * s, y, w - 18.0 * s, h],
                    action.name(),
                    false,
                    TEXT,
                );
                let value = if listening {
                    "等待输入".into()
                } else {
                    controls.caption(action)
                };
                let value_width = canvas.text_width(&value);
                canvas.aligned_label(
                    [x + w - value_width - 9.0 * s, y, value_width, h],
                    &value,
                    false,
                    if listening { ACTIVE } else { MUTED },
                );
            }
        }
    }

    let [x, y, w, h] = layout.list();
    let scroll_limit = KeyMenu::ROWS - layout.rows;
    if scroll_limit != 0 {
        let bar_x = x + w - 2.0 * s;
        let thumb = h * layout.rows as f32 / KeyMenu::ROWS as f32;
        let step = (h - thumb) * keys.first(layout.rows) as f32 / scroll_limit as f32;
        canvas.rect(bar_x, y, 2.0 * s, h, guide_theme::RECESS);
        canvas.scroll_thumb([bar_x, y + step, 2.0 * s, thumb]);
    }
    canvas.rect(x, y + h + 2.0 * s, w, s, guide_theme::LINE);
    let prompt_color = if keys.error.is_some() {
        [1.0, 0.56, 0.38, 1.0]
    } else {
        MUTED
    };
    canvas.catalog_text(
        [x, y + h + 9.0 * s, w, 13.0 * s],
        &keys.prompt(),
        prompt_color,
    );
    for (index, label, rect) in layout.footer() {
        let down = canvas.button_surface(
            rect,
            chrome::Button {
                hovered: cursor.is_some_and(|point| inside(rect, point)),
                focused: selected == index,
                ..Default::default()
            },
        );
        let [x, y, w, h] = canvas.button_face(rect, down);
        canvas.aligned_label([x + 4.0 * s, y, w - 8.0 * s, h], label, true, TEXT);
    }

    canvas.vertices
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::Control;

    fn middle([x, y, w, h]: Rect) -> PhysicalPosition<f64> {
        PhysicalPosition::new(f64::from(x + w * 0.5), f64::from(y + h * 0.5))
    }

    #[test]
    fn headings_are_read_only_and_every_binding_can_be_reached_in_a_small_window() {
        let rows: Vec<_> = KeyMenu::default().visible(KeyMenu::ROWS).collect();
        assert_eq!(
            rows.iter()
                .filter(|row| matches!(row, KeyRow::Category(_)))
                .count(),
            crate::bindings::Group::ALL.len()
        );
        assert!(
            rows.into_iter()
                .filter_map(KeyRow::index)
                .eq(0..Control::COUNT)
        );

        let size = (480, 300);
        let layout = Layout::new(size);
        let mut keys = KeyMenu::default();
        let mut selected = 0;
        assert_eq!(hit(size, keys, middle(layout.row(0))), None);
        assert_eq!(
            hit(size, keys, middle(layout.row(1))),
            Some(Control::Forward as usize)
        );
        let footer = middle(layout.footer()[0].2);
        assert_eq!(hit(size, keys, footer), Some(KeyMenu::RESET));

        let mut reached = [false; Control::COUNT];
        for _ in 0..KeyMenu::ROWS {
            for (row, entry) in keys.visible(layout.rows).enumerate() {
                if let Some(index) = entry.index() {
                    assert_eq!(hit(size, keys, middle(layout.row(row))), Some(index));
                    reached[index] = true;
                }
            }
            if keys.first(layout.rows) == KeyMenu::ROWS - layout.rows {
                break;
            }
            wheel(
                size,
                &mut keys,
                &mut selected,
                middle(layout.list()),
                MouseScrollDelta::LineDelta(0.0, -1.0),
            );
        }
        assert!(reached.into_iter().all(|hit| hit));
        assert_eq!(keys.first(layout.rows), KeyMenu::ROWS - layout.rows);
        assert_eq!(hit(size, keys, footer), Some(KeyMenu::RESET));
        assert_eq!(
            hit(size, keys, middle(layout.row(layout.rows - 1))),
            Some(Control::ChefCut as usize)
        );
        assert!(
            keys.visible(layout.rows)
                .any(|row| row.index() == Some(selected))
        );

        reveal(size, &mut keys, Control::Forward as usize);
        assert!(
            keys.visible(layout.rows)
                .any(|row| row.index() == Some(Control::Forward as usize))
        );
    }
}
