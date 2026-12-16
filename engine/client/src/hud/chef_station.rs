//! Shared status and action widgets for the work area of a kitchen device.
use super::book::caption;
use super::*;
use kitchen::{Definition, Room};

const GOLD: [f32; 4] = [0.89, 0.56, 0.14, 1.];
const BLUE: [f32; 4] = [0.16, 0.40, 0.60, 1.];

const HELP: [f32; 4] = [0.071, 0.107, 0.118, 1.];

fn line(l: &Layout, c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
    let [left, top, width, height] = l.rect(x, y, w, h);
    c.rect(left, top, width, height, color);
}
fn center(c: &mut Canvas, [x, y, w, h]: Rect, label: &str, color: [f32; 4]) {
    let s = c.fit_catalog_text(label, w - 4.);
    c.text(
        x + (w - c.text_width(&s)) * 0.5,
        y + h * 0.5 - 5.4 * c.scale,
        &s,
        color,
    )
}

pub(super) fn key_area(l: &Layout) -> Rect {
    l.rect(402., 259., 144., 31.)
}

fn meter(l: &Layout, c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, progress: f32) {
    line(l, c, x, y, w, h, SLOT_DARK);
    line(l, c, x, y, w * progress.clamp(0., 1.), h, SELECTED);
}

pub(super) fn clock(l: &Layout, c: &mut Canvas, p: kitchen::Prompt, now: u64, length: Option<u32>) {
    let Some(due) = p.due_ms else { return };
    let left = due.saturating_sub(now);
    let label = if left == 0 {
        "可操作".to_owned()
    } else {
        format!("剩余 {:.1} 秒", left as f32 / 1000.)
    };
    caption(c, l.rect(313., 311., 112., 21.), &label, INK, 1., false);
    let total = length.unwrap_or(8000).max(1) as f32;
    meter(l, c, 427., 319., 202., 7., 1. - left as f32 / total);
}

/// One fixed judgment line, with each next input moving in from the right.
/// The next heat change is the last event whose real clock is known.
pub(super) fn upcoming(
    l: &Layout,
    c: &mut Canvas,
    room: &Room,
    def: Definition,
    index: usize,
    now: u64,
    controls: Bindings,
) {
    if room.active_mode() != Some(Mode::Challenge) {
        return;
    }
    let Some(prompt) = room.prompt(index) else {
        return;
    };
    let Some(due) = prompt.due_ms else { return };
    if due.saturating_sub(now) > 8000 {
        return;
    }
    let Some((step, _)) = room.lane_progress(index) else {
        return;
    };
    let lane = def.lanes[index];
    let t0 = due.saturating_sub(u64::from(lane.steps[step as usize].at_ms.unwrap_or(0)));
    line(l, c, 312., 358., 318., 12., SLOT_LIGHT);
    line(l, c, 312., 358., 70., 12., BLUE);
    line(l, c, 329.5, 358., 35., 12., GOLD);
    line(l, c, 346., 352., 2., 24., INK);
    for s in &lane.steps[step as usize..] {
        let Some(dt) = s.at_ms else { break };
        let left = (t0.saturating_add(u64::from(dt)) as i64) - (now as i64);
        if !(-1000..=8000).contains(&left) {
            break;
        }
        let x = 347. + left as f32 * 0.035;
        line(l, c, x - 1.5, 355., 3., 18., INK);
        let title = match s.beat {
            Beat::Brush => format!("刷酱 {}", controls.caption(Control::ChefBrush)),
            Beat::Turn => format!("翻面 {}", controls.caption(Control::ChefTurn)),
            b => b.label().to_string(),
        };
        center(
            c,
            l.rect((x - 29.).clamp(304., 580.), 334., 58., 19.),
            &title,
            INK,
        );
        if s.new_phase {
            break;
        }
    }
}

pub(super) fn action(
    l: &Layout,
    c: &mut Canvas,
    prompt: kitchen::Prompt,
    controls: Bindings,
    press: Option<(Instant, PhysicalPosition<f64>)>,
    tick: u64,
    length: Option<u32>,
    key_rect: Option<Rect>,
) {
    let key = match prompt.beat {
        Beat::Turn => Some(Control::ChefTurn),
        Beat::Brush => Some(Control::ChefBrush),
        _ => None,
    };
    let label = key.map_or_else(
        || prompt.beat.label().to_string(),
        |k| format!("{}   {}", controls.caption(k), prompt.beat.label()),
    );
    if prompt.needs_other_lane {
        center(
            c,
            key_rect.unwrap_or_else(|| l.rect(311., 250., 320., 35.)),
            "等待其他工位",
            HELP,
        );
        return;
    }
    match prompt.beat {
        Beat::Press => pressure(l, c, press, "压制"),
        Beat::Arrange => {
            case::platter(l, c);
        }
        Beat::Cut => return,
        _ => {
            let ready = prompt.due_ms.is_none_or(|due| due <= tick * 50);
            l.button(c, key_rect.unwrap_or_else(|| key_area(l)), &label, ready);
        }
    }
    clock(l, c, prompt, tick * 50, length);
}

pub(super) fn pressure(
    l: &Layout,
    c: &mut Canvas,
    press: Option<(Instant, PhysicalPosition<f64>)>,
    title: &str,
) {
    let [x, y, w, h] = l.gesture();
    let held = press
        .filter(|(_, p)| inside(l.gesture(), *p))
        .map_or(0., |(start, _)| start.elapsed().as_secs_f32() * 0.5);
    center(c, l.rect(311., 237., 320., 19.), title, INK);
    l.bevel(c, [x, y + h * 0.42, w, h * 0.20], SLOT_FILL, true);
    for (a, b, color) in [(0.41, 0.89, BLUE), (0.55, 0.75, GOLD)] {
        c.rect(x + w * a, y + h * 0.42, w * (b - a), h * 0.2, color)
    }
    c.rect(
        x + w * held.min(1.) - 1.,
        y + h * 0.36,
        3. * l.s,
        h * 0.32,
        INK,
    );
}

/// The line moves through the same 0.5 s gold region as the group judge.
/// A heat phase must finish before changing the dial. A manual flip may
/// be made on either side of the midpoint without extending the cook.
pub(super) fn daily_timing(l: &Layout, c: &mut Canvas, offset: i64, auto: bool, turn: bool) {
    let label = if offset < 0 {
        format!("{:.2} 秒", -offset as f32 / 1000.)
    } else if offset <= 500 {
        "金区".into()
    } else {
        "可操作".into()
    };
    caption(c, l.rect(313., 309., 106., 21.), &label, INK, 1., false);
    let x = 423.;
    line(l, c, x, 315., 206., 10., SLOT_DARK);
    line(l, c, x + 144., 315., 48., 10., BLUE);
    line(
        l,
        c,
        if turn { x + 156. } else { x + 168. },
        315.,
        if turn { 24. } else { 12. },
        10.,
        if auto { SELECTED } else { GOLD },
    );
    let pointer = (168. + offset as f32 * 0.024).clamp(1., 204.);
    line(l, c, x + pointer - 1., 311., 3., 18., WHITE);
}
