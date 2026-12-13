use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use winit::{
    dpi::PhysicalPosition,
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
};

use super::{ACTIVE, Canvas, MUTED, TEXT, font, guide_theme as color, inside};
use crate::catalog::Rect;

const RETURN: Duration = Duration::from_millis(80);
const EDGE: [f32; 4] = [0.107, 0.150, 0.201, 1.0];
const LIT_EDGE: [f32; 4] = [0.237, 0.416, 0.570, 1.0];
const FOCUS: [f32; 4] = [0.44, 0.68, 0.84, 1.0];
const SHADOW: [f32; 4] = [0.010, 0.015, 0.023, 1.0];
pub(super) const PANEL_GRAIN: f32 = 0.10;

#[derive(Clone, Copy, Default)]
struct BrushPress {
    origin: Option<PhysicalPosition<f64>>,
    depth: f32,
}

thread_local! {
    static PRESS: Cell<BrushPress> = const { Cell::new(BrushPress { origin: None, depth: 0.0 }) };
    static CURSOR: Cell<Option<PhysicalPosition<f64>>> = const { Cell::new(None) };
}

pub(super) fn hovered(rect: Rect) -> bool {
    CURSOR.get().is_some_and(|point| inside(rect, point))
}

#[derive(Clone, Copy)]
pub(crate) struct PointerPress {
    pub origin: PhysicalPosition<f64>,
    pub shift: bool,
}

#[derive(Default)]
pub(crate) struct Pointer {
    held: Option<PointerPress>,
    released: Option<(PhysicalPosition<f64>, Instant)>,
}

impl Pointer {
    pub(crate) fn handle(
        &mut self,
        event: &WindowEvent,
        cursor: Option<PhysicalPosition<f64>>,
        shift: bool,
    ) -> Option<PointerPress> {
        match event {
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } => {
                self.held = cursor.map(|origin| PointerPress { origin, shift });
                self.released = None;
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Released,
                ..
            } => {
                let press = self.held.take();
                self.released = press.map(|press| (press.origin, Instant::now()));
                return press;
            }
            // Key repeats and modifier changes do not start a new pointer gesture.
            WindowEvent::KeyboardInput { event, .. }
                if !event.repeat
                    && !matches!(
                        event.physical_key,
                        PhysicalKey::Code(KeyCode::ShiftLeft | KeyCode::ShiftRight)
                    ) =>
            {
                self.reset();
            }
            WindowEvent::Focused(false)
            | WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::MouseWheel { .. } => self.reset(),
            _ => {}
        }
        None
    }

    pub(crate) fn reset(&mut self) {
        self.held = None;
        self.released = None;
    }

    fn sample(&self, now: Instant) -> BrushPress {
        if let Some(press) = self.held {
            return BrushPress {
                origin: Some(press.origin),
                depth: 1.0,
            };
        }
        self.released
            .and_then(|(origin, released)| {
                let age = now.saturating_duration_since(released);
                (age < RETURN).then(|| {
                    let left = 1.0 - age.as_secs_f32() / RETURN.as_secs_f32();
                    BrushPress {
                        origin: Some(origin),
                        depth: left * left,
                    }
                })
            })
            .unwrap_or_default()
    }

    pub(crate) fn paint(&self, now: Instant, cursor: Option<PhysicalPosition<f64>>) {
        PRESS.set(self.sample(now));
        CURSOR.set(cursor);
    }

    pub(crate) fn animation_deadline(&self, now: Instant) -> Option<Instant> {
        self.released
            .map(|(_, at)| at + RETURN)
            .filter(|deadline| now < *deadline)
            .map(|deadline| deadline.min(now + Duration::from_millis(16)))
    }
}

#[derive(Clone, Copy, Default)]
pub(super) enum Tone {
    #[default]
    Secondary,
    Primary,
    Danger,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Button {
    pub tone: Tone,
    pub hovered: bool,
    pub focused: bool,
    pub selected: bool,
    pub disabled: bool,
}

impl Button {
    pub(super) fn label(self) -> [f32; 4] {
        if self.disabled { MUTED } else { TEXT }
    }
}

fn snap([x, y, w, h]: Rect) -> Rect {
    let [left, top] = [x.round(), y.round()];
    [left, top, (x + w).round() - left, (y + h).round() - top]
}

fn button_geometry(rect: Rect, scale: f32) -> (Rect, f32, f32) {
    let rect @ [_, _, w, h] = snap(rect);
    let edge = (0.52 * scale).round().clamp(1.0, (w.min(h) / 3.0).max(1.0));
    let travel = (scale * 0.76).round().max(1.0).min(edge * 2.0);
    (rect, edge, travel)
}

#[derive(Clone, Copy)]
pub(super) enum Navigation {
    Back,
    Close,
}

impl Canvas {
    pub(super) fn button_surface(&mut self, rect: Rect, state: Button) -> f32 {
        let ([x, y, w, h], edge, travel) = button_geometry(rect, self.scale);
        if w <= 2.0 || h <= 2.0 {
            return 0.0;
        }
        let press = if state.hovered && !state.disabled {
            let press = PRESS.get();
            if press.origin.is_some_and(|point| inside(rect, point)) {
                press.depth
            } else {
                0.0
            }
        } else {
            0.0
        };
        let offset = (press * travel).round();
        let shade = if state.disabled {
            color::RECESS
        } else {
            match (state.tone, state.hovered || state.selected) {
                (Tone::Danger, true) => [0.221, 0.061, 0.067, 1.0],
                (Tone::Danger, false) => [0.135, 0.039, 0.046, 1.0],
                (Tone::Primary, true) => [0.105, 0.186, 0.248, 1.0],
                (Tone::Primary, false) => [0.072, 0.127, 0.174, 1.0],
                (Tone::Secondary, true) => [0.062, 0.109, 0.151, 1.0],
                (Tone::Secondary, false) => [0.039, 0.059, 0.082, 1.0],
            }
        };
        let rim = if state.disabled {
            color::BORDER
        } else if state.focused {
            FOCUS
        } else if state.hovered {
            LIT_EDGE
        } else {
            EDGE
        };
        let corner = ((1.5 * self.scale).round()).min(h * 0.18);
        self.soft_rect([x, y, w, h], corner, SHADOW);
        let face_height = h - travel;
        self.soft_rect([x, y + offset, w, face_height], corner, rim);
        let interior = (face_height - 2.0 * edge).max(1.0);
        self.soft_rect(
            [x + edge, y + edge + offset, w - 2.0 * edge, interior],
            (corner - edge).max(0.0),
            shade,
        );
        if state.selected && !state.disabled {
            let inset = (3.0 * edge).min(h * 0.25);
            self.rect(
                x + edge,
                y + inset + offset,
                edge * 2.0,
                h - 2.0 * inset - offset,
                FOCUS,
            );
        }
        offset
    }

    pub(super) fn button_face(&self, rect: Rect, down: f32) -> Rect {
        let ([x, y, w, h], _, travel) = button_geometry(rect, self.scale);
        [x, y + down, w, h - travel]
    }

    pub(super) fn aligned_label(
        &mut self,
        [x, y, w, h]: Rect,
        label: &str,
        center: bool,
        tint: [f32; 4],
    ) {
        let label = self.fit_catalog_text(label, w);
        let mut low = [f32::INFINITY; 2];
        let mut high = [f32::NEG_INFINITY; 2];
        let mut advance = 0.0;
        for letter in label.chars() {
            let glyph = font::interface(self.scale, letter);
            let [gx, gy] = glyph.bearing;
            let [gw, gh] = glyph.size;
            if gw > 0.0 && gh > 0.0 {
                low[0] = low[0].min(advance + gx);
                low[1] = low[1].min(gy);
                high[0] = high[0].max(advance + gx + gw);
                high[1] = high[1].max(gy + gh);
            }
            advance += glyph.advance;
        }
        if low[1].is_finite() {
            let left = if center {
                x + (w - low[0] - high[0]) * 0.5
            } else {
                x
            };
            let top = y + (h - low[1] - high[1]) * 0.5 - 9.0 * self.scale;
            self.text(left, top, &label, tint);
        }
    }

    pub(super) fn navigation_button(&mut self, rect: Rect, icon: Navigation, state: Button) {
        let down = self.button_surface(rect, state);
        let [x, y, w, h] = self.button_face(rect, down);
        let s = w.min(h) / 13.0;
        let center = [x + w * 0.5, y + h * 0.5];
        let tint = if state.hovered { ACTIVE } else { TEXT };
        let strokes: &[([f32; 2], [f32; 2])] = match icon {
            Navigation::Back => &[
                ([-3.0, 0.0], [3.0, 0.0]),
                ([-3.0, 0.0], [-0.3, -2.7]),
                ([-3.0, 0.0], [-0.3, 2.7]),
            ],
            Navigation::Close => &[([-2.5, -2.5], [2.5, 2.5]), ([-2.5, 2.5], [2.5, -2.5])],
        };
        for &(a, b) in strokes {
            let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
            let half_width = (0.56 * s).max(0.62);
            let length = dx.hypot(dy);
            let [nx, ny] = [-dy * half_width / length, dx * half_width / length];
            let [x0, y0] = [center[0] + a[0] * s, center[1] + a[1] * s];
            let [x1, y1] = [center[0] + b[0] * s, center[1] + b[1] * s];
            self.polygon(
                &[
                    [x0 + nx, y0 + ny],
                    [x1 + nx, y1 + ny],
                    [x1 - nx, y1 - ny],
                    [x0 - nx, y0 - ny],
                ],
                tint,
            );
        }
    }

    pub(super) fn recess(&mut self, rect: Rect, active: bool) {
        let [x, y, w, h] = snap(rect);
        if w <= 2.0 || h <= 2.0 {
            return;
        }
        let edge = (0.43 * self.scale).round().max(1.0).min(w.min(h) / 3.0);
        self.rect(x, y, w, h, if active { LIT_EDGE } else { EDGE });
        self.rect(x, y, w, edge, if active { FOCUS } else { SHADOW });
        self.rect(
            x,
            y + edge,
            edge,
            h - edge,
            if active { FOCUS } else { SHADOW },
        );
        self.rect(
            x + edge,
            y + edge,
            w - 2.0 * edge,
            h - 2.0 * edge,
            if active {
                color::SELECTED
            } else {
                color::RECESS
            },
        );
    }

    pub(super) fn scroll_thumb(&mut self, rect: Rect) {
        let [x, y, w, h] = snap(rect);
        let width = w.max(2.0);
        self.soft_rect([x, y, width, h], (width * 0.5).min(2.0), LIT_EDGE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raised_face_and_label_move_only_for_a_press_inside_the_button() {
        let now = Instant::now();
        let inside = PhysicalPosition::new(24.0, 20.0);
        let outside = PhysicalPosition::new(1.0, 1.0);
        let mut canvas = Canvas {
            size: [200.0, 100.0],
            vertices: Vec::new(),
            scale: 2.0,
        };
        let rect = [10.0, 12.0, 80.0, 26.0];
        let state = Button {
            hovered: true,
            ..Button::default()
        };
        Pointer {
            held: Some(PointerPress {
                origin: inside,
                shift: false,
            }),
            released: None,
        }
        .paint(now, Some(inside));
        let lowered = canvas.button_surface(rect, state);
        Pointer {
            held: Some(PointerPress {
                origin: outside,
                shift: false,
            }),
            released: None,
        }
        .paint(now, Some(inside));
        let normal = canvas.button_surface(rect, state);
        Pointer::default().paint(now, None);
        assert_eq!(lowered, 2.0);
        assert_eq!(normal, 0.0);
    }

    #[test]
    fn repeated_left_clicks_keep_shift_from_their_own_press_until_release() {
        let cursor = PhysicalPosition::new(20.0, 18.0);
        let mut pointer = Pointer::default();
        let device_id = winit::event::DeviceId::dummy();
        let mouse = |state| WindowEvent::MouseInput {
            device_id,
            state,
            button: MouseButton::Left,
        };

        for shift_at_release in [true, true, false] {
            pointer.handle(&mouse(ElementState::Pressed), Some(cursor), true);
            pointer.handle(&WindowEvent::CursorLeft { device_id }, None, true);
            let press = pointer
                .handle(
                    &mouse(ElementState::Released),
                    Some(cursor),
                    shift_at_release,
                )
                .unwrap();
            assert_eq!(press.origin, cursor);
            assert!(press.shift);
            assert!(
                pointer
                    .handle(&mouse(ElementState::Released), Some(cursor), true)
                    .is_none()
            );
        }

        pointer.handle(&mouse(ElementState::Pressed), Some(cursor), true);
        pointer.handle(&WindowEvent::Focused(false), None, false);
        assert!(
            pointer
                .handle(&mouse(ElementState::Released), Some(cursor), false)
                .is_none()
        );
    }

    #[test]
    fn button_depth_returns_to_rest_after_eighty_milliseconds() {
        let now = Instant::now();
        let origin = PhysicalPosition::new(20.0, 18.0);
        let mut pointer = Pointer {
            held: Some(PointerPress {
                origin,
                shift: false,
            }),
            released: None,
        };
        assert_eq!(pointer.sample(now).depth, 1.0);
        pointer.held = None;
        pointer.released = Some((origin, now));
        assert_eq!(pointer.sample(now + Duration::from_millis(40)).depth, 0.25);
        assert_eq!(pointer.sample(now + RETURN).origin, None);
        pointer.reset();
        assert_eq!(pointer.sample(now).depth, 0.0);
    }
}
