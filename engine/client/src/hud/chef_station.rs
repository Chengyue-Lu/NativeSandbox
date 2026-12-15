//! Shared status and action widgets for the work area of a kitchen device.
use super::book::{caption, icon, site_name};
use super::*;
use kitchen::{Definition, Room, Worksite};

const GOLD: [f32; 4] = [0.89, 0.56, 0.14, 1.];
const BLUE: [f32; 4] = [0.16, 0.40, 0.60, 1.];
const WARN: [f32; 4] = [0.31, 0.085, 0.026, 1.];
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

pub(super) fn idle(
    l: &Layout,
    c: &mut Canvas,
    game: &Game,
    panel: Panel,
    recipe: Recipe,
    def: Definition,
    selected: Item,
) {
    let player = game.survival();
    let view = player.map(|s| s.chef_connection(game.world(), panel.anchor));
    let progress = player.map(|s| s.chef_progress());
    let mut missing = Vec::new();
    let mut used = Vec::new();
    for lane in def.lanes {
        let Some(kind) = lane.site.fixture() else {
            continue;
        };
        let device = view.as_ref().and_then(|v| {
            v.devices.iter().find(|q| {
                q.fixture == kind
                    && !used.contains(&q.at)
                    && (lane.site != Worksite::Steam || q.steamer)
                    && (lane.site != Worksite::Pan || q.grill == Some(kitchen::GrillMount::Pan))
            })
        });
        if let Some(device) = device {
            used.push(device.at)
        } else {
            missing.push(site_name(lane.site))
        }
    }
    let sites = def
        .lanes
        .iter()
        .filter(|lane| lane.site.item() == selected)
        .collect::<Vec<_>>();
    let ready = missing.is_empty();
    let status = if ready {
        "设备齐备".to_owned()
    } else {
        format!("缺少 {}", missing.join("、"))
    };
    caption(
        c,
        l.rect(392., 153., 240., 20.),
        &status,
        if ready { SELECTED } else { WARN },
        1.,
        true,
    );
    line(l, c, 311., 181., 321., 1., SLOT_DARK);
    icon(c, l.rect(323., 198., 51., 51.), selected);
    let title = sites.first().map_or("本菜无需此工位", |lane| lane.title);
    caption(c, l.rect(388., 196., 240., 26.), title, INK, 1.18, false);
    let secondary = if let Some(next) = sites.get(1) {
        next.title
    } else if let Some(v) = def.vessel {
        name(v)
    } else if panel.prepared {
        "沿用原盘"
    } else {
        "直接取用"
    };
    let subtitle = if sites.len() > 1 {
        format!("另一步　{secondary}")
    } else {
        format!("出餐　{secondary}")
    };
    caption(c, l.rect(388., 228., 240., 20.), &subtitle, HELP, 1., false);
    line(l, c, 311., 262., 321., 1., SLOT_DARK);
    let needs = def
        .techniques
        .iter()
        .filter(|&&t| !progress.is_some_and(|p| p.mastered(t)))
        .map(|t| t.label())
        .collect::<Vec<_>>();
    let info = if !needs.is_empty() {
        format!("待练习　{}", needs.join("、"))
    } else if def.perfect_ms.is_none() {
        "日常料理".to_owned()
    } else if panel.prepared {
        "现成菜做法".to_owned()
    } else {
        "现做名菜".to_owned()
    };
    caption(
        c,
        l.rect(314., 273., 312., 22.),
        &info,
        if needs.is_empty() { HELP } else { WARN },
        1.,
        false,
    );
    let servings = panel.portions;
    let text = if !panel.prepared
        && let Some((ms, best)) =
            progress.and_then(|p| Some((p.automation_ms(recipe)?, p.dish(recipe).best_perfect_ms?)))
    {
        format!(
            "完美纪录 {:.2} 秒   /   代工 {} 秒一份",
            best as f64 / 1000.,
            ms / 1000
        )
    } else if def.perfect_ms.is_some() && progress.is_some_and(|p| p.dish(recipe).cooked == 0) {
        "首次制作　试制".to_owned()
    } else {
        format!("本次用量　{servings} 份")
    };
    caption(c, l.rect(314., 302., 314., 22.), &text, INK, 1., false);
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
        center(c, l.rect(311., 250., 320., 35.), "等待其他工位完成", HELP);
        return;
    }
    let [x, y, w, h] = l.gesture();
    match prompt.beat {
        Beat::Press => {
            let held = press
                .filter(|(_, p)| inside(l.gesture(), *p))
                .map_or(0., |(start, _)| start.elapsed().as_secs_f32() * 0.5);
            center(c, l.rect(311., 228., 320., 21.), "按住蓄力，松开成形", INK);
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
        Beat::Arrange => {
            center(c, l.rect(311., 226., 320., 19.), "选择摆放位置", INK);
            for (i, pos) in [0.2, 0.5, 0.8].into_iter().enumerate() {
                let center_x = x + pos * w;
                l.bevel(
                    c,
                    [
                        center_x - 29. * l.s,
                        y + h * 0.5 - 24. * l.s,
                        58. * l.s,
                        48. * l.s,
                    ],
                    SLOT_FILL,
                    true,
                );
                c.rect(
                    center_x - 5. * l.s,
                    y + h * 0.5 - 5. * l.s,
                    10. * l.s,
                    10. * l.s,
                    GOLD,
                );
                center(
                    c,
                    l.rect(321. + pos * 306. - 32., 301., 64., 17.),
                    ["左", "中", "右"][i],
                    HELP,
                );
            }
        }
        Beat::Cut => {
            center(c, l.rect(311., 231., 320., 20.), "沿刀路划切", INK);
            let cy = y + h * 0.5;
            c.rect(x, cy - 1.5 * l.s, w, 3. * l.s, SLOT_DARK);
            for fraction in [0.075, 0.925] {
                c.rect(
                    x + (fraction - 0.075) * w,
                    cy - 9. * l.s,
                    w * 0.15,
                    18. * l.s,
                    SELECTED,
                );
            }
        }
        _ => {
            let ready = prompt.due_ms.is_none_or(|due| due <= tick * 50);
            l.button(c, key_area(l), &label, ready);
        }
    }
    clock(l, c, prompt, tick * 50, length);
}
