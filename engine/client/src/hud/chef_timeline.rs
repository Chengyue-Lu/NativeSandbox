use super::{Canvas, Layout, OUTLINE, SELECTED, SLOT_DARK, SLOT_LIGHT, inside};
use crate::bindings::{Bindings, Control};
use engine_core::{
    content::Item,
    kitchen::{self, Beat, Definition, Lane, Room},
};
use winit::dpi::PhysicalPosition;

const CAPACITY: usize = 64;
const VISIBLE_ROWS: usize = 4;
const X: f32 = 425.0;
const Y: f32 = 198.0;
const WIDTH: f32 = 181.0;
const ROW: f32 = 31.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct Timeline {
    order: [u8; CAPACITY],
    starts: [u16; CAPACITY],
    estimates: [u8; CAPACITY],
    scroll: usize,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            order: std::array::from_fn(|index| index as u8),
            starts: [0; CAPACITY],
            estimates: [5; CAPACITY],
            scroll: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Edit {
    Scroll(isize),
    Start {
        id: u8,
        half_seconds: i16,
    },
    Estimate {
        id: u8,
        seconds: i8,
    },
    Move {
        index: usize,
        delta: isize,
        count: usize,
    },
}

struct Segment {
    id: u8,
    lane: Lane,
    lane_no: usize,
    start: usize,
    end: usize,
    end_ms: u32,
}

fn segments(definition: Definition) -> Vec<Segment> {
    let mut values = Vec::new();
    for (lane_no, lane) in definition.lanes.iter().copied().enumerate() {
        if lane.steps.is_empty() {
            continue;
        }
        let cuts = lane
            .steps
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, step)| step.new_phase)
            .map(|(index, _)| index);
        let mut start = 0;
        for end in cuts.chain(std::iter::once(lane.steps.len() - 1)) {
            if values.len() == CAPACITY {
                return values;
            }
            let count = lane.steps[start..=end]
                .iter()
                .filter(|step| step.beat == Beat::Cut)
                .count();
            let end_ms = lane.steps[start..=end]
                .iter()
                .skip(1)
                .filter_map(|step| step.at_ms)
                .max()
                .unwrap_or(count as u32 * engine_core::kitchen::CutStyle::DURATION_MS as u32);
            values.push(Segment {
                id: values.len() as u8,
                lane,
                lane_no,
                start,
                end,
                end_ms,
            });
            if !lane.steps[end].new_phase || end + 1 == lane.steps.len() {
                break;
            }
            start = end;
        }
    }
    values
}

fn span(definition: Definition) -> u32 {
    definition.perfect_ms.unwrap_or(45_000) + 10_000
}

impl Timeline {
    pub(super) fn edit(&mut self, edit: Edit, definition: Definition) {
        match edit {
            Edit::Scroll(delta) => {
                self.scroll = self
                    .scroll
                    .saturating_add_signed(delta)
                    .min(segments(definition).len().saturating_sub(VISIBLE_ROWS));
            }
            Edit::Start { id, half_seconds } => {
                let value = &mut self.starts[usize::from(id)];
                *value = value
                    .saturating_add_signed(half_seconds)
                    .min((span(definition) / 500) as u16);
            }
            Edit::Estimate { id, seconds } => {
                let value = &mut self.estimates[usize::from(id)];
                *value = value.saturating_add_signed(seconds).clamp(1, 40);
            }
            Edit::Move {
                index,
                delta,
                count,
            } => {
                let target = index.saturating_add_signed(delta).min(count - 1);
                if index < target {
                    self.order[index..=target].rotate_left(1);
                } else if index > target {
                    self.order[target..=index].rotate_right(1);
                }
            }
        }
    }

    fn ordered(&self, count: usize) -> impl Iterator<Item = usize> + '_ {
        self.order
            .iter()
            .map(|&id| usize::from(id))
            .filter(move |&id| id < count)
    }

    pub(super) fn draw(
        self,
        l: &Layout,
        canvas: &mut Canvas,
        definition: Definition,
        running: Option<(&Room, u64, Bindings)>,
    ) {
        let elapsed = running.and_then(|(room, tick, _)| room.challenge_elapsed_ms(tick));
        let rows = segments(definition);
        let total = span(definition);
        let position = |ms: u32| X + WIDTH * ms.min(total) as f32 / total as f32;
        l.list(
            canvas,
            311.0,
            183.0,
            &format!(
                "完美 {} 秒    结束 {} 秒",
                (total - 10_000) / 1000,
                total / 1000
            ),
        );
        for (visible, id) in self
            .ordered(rows.len())
            .skip(self.scroll)
            .take(VISIBLE_ROWS)
            .enumerate()
        {
            let segment = &rows[id];
            let y = Y + visible as f32 * ROW;
            let planned = u32::from(self.starts[id]) * 500;
            let calibrated = running.and_then(|(room, _, _)| {
                room.challenge_phase_start(segment.lane_no, segment.start)
            });
            let starts = calibrated.map_or(planned, |ms| ms.min(u64::from(total)) as u32);
            let length = if segment.end_ms > 0 {
                segment.end_ms
            } else {
                u32::from(self.estimates[id]) * 1_000
            };
            let [x, track_y, w, h] = l.rect(X, y + 5.0, WIDTH, 18.0);
            canvas.rect(x, track_y, w, h, SLOT_LIGHT);
            let [sx, sy, sw, sh] = l.rect(
                position(starts),
                y + 6.0,
                (position(starts.saturating_add(length)) - position(starts)).max(1.0),
                16.0,
            );
            canvas.rect(
                sx,
                sy,
                sw,
                sh,
                if elapsed.is_none() || calibrated.is_some() {
                    SELECTED
                } else {
                    SLOT_DARK
                },
            );
            let label = if segment.start == 0 {
                match (definition.product, segment.lane.site) {
                    (Item::EightTreasureCongee, kitchen::Worksite::Stew) => "煮粥加果干糖",
                    (Item::SweetSourRibs, kitchen::Worksite::Pan) => "翻煎收汁",
                    (Item::PanFriedBuns, kitchen::Worksite::Pan) => "煎底盖焖",
                    (Item::CenturyEggTofu, kitchen::Worksite::Table) => "摆盘浇汁",
                    _ => segment.lane.title,
                }
            } else {
                let step = segment.lane.steps[segment.start];
                step.action.unwrap_or_else(|| step.beat.label())
            };
            super::book::caption(
                canvas,
                l.rect(309., y, 112., 15.),
                label,
                super::INK,
                0.94,
                false,
            );
            super::book::caption(
                canvas,
                l.rect(309., y + 15., 112., 14.),
                &format!(
                    "{:.1} – {:.1} 秒",
                    starts as f32 / 1000.,
                    (starts + length) as f32 / 1000.
                ),
                super::INK,
                0.87,
                false,
            );
            for step in segment.lane.steps[segment.start..=segment.end]
                .iter()
                .skip(1)
            {
                if let Some(point) = step.at_ms {
                    let [px, py, ww, hh] = l.rect(position(starts + point), y + 4.0, 1.5, 20.0);
                    canvas.rect(px, py, ww, hh, OUTLINE);
                }
            }
            if segment.lane.site == engine_core::kitchen::Worksite::Board {
                for i in 1..segment.lane.steps.len() {
                    let point = position(
                        starts + i as u32 * engine_core::kitchen::CutStyle::DURATION_MS as u32,
                    );
                    let [px, py, w, h] = l.rect(point, y + 4., 1.5, 20.);
                    canvas.rect(px, py, w, h, [0.96, 0.73, 0.34, 1.]);
                }
            }
            if segment.end_ms == 0 && elapsed.is_none() {
                l.button(canvas, l.rect(610.0, y + 5.0, 15.0, 17.0), "+", false);
                l.button(canvas, l.rect(626.0, y + 5.0, 15.0, 17.0), "−", false);
            }
        }
        if let Some(elapsed) = elapsed {
            let [x, y, w, h] = l.rect(
                position(elapsed.min(u64::from(total)) as u32),
                Y,
                1.5,
                ROW * VISIBLE_ROWS as f32,
            );
            canvas.rect(x, y, w, h, SLOT_DARK);
        }
        if let Some((room, tick, bindings)) = running {
            let now = tick.saturating_mul(50);
            if let Some((site, beat, left)) = room
                .stations()
                .filter_map(|(lane, at, site)| {
                    let prompt = room.prompt(lane)?;
                    let due = if prompt.beat == Beat::Cut {
                        room.board(at)?.rhythm?.next_ms()?
                    } else {
                        prompt.due_ms?
                    };
                    let left = due.saturating_sub(now);
                    (!prompt.needs_other_lane && left <= 8_000).then_some((site, prompt.beat, left))
                })
                .min_by_key(|&(_, _, left)| left)
            {
                let key = match beat {
                    Beat::Cut => bindings.caption(Control::ChefCut),
                    Beat::Turn => bindings.caption(Control::ChefTurn),
                    Beat::Brush => bindings.caption(Control::ChefBrush),
                    _ => "鼠标".into(),
                };
                let label = format!(
                    "{}　{key} {}　{:.1} 秒",
                    super::name(site.item()),
                    beat.label(),
                    left as f64 / 1_000.0
                );
                let [x, y, w, _] = l.rect(309.0, 349.0, 333.0, 17.0);
                let label = canvas.fit_catalog_text(&label, w);
                canvas.text(x, y, &label, super::INK);
            }
        }
        l.list(
            canvas,
            309.0,
            327.0,
            &format!(
                "{}–{} / {}",
                (self.scroll + 1).min(rows.len()),
                (self.scroll + VISIBLE_ROWS).min(rows.len()),
                rows.len()
            ),
        );
    }

    pub(super) fn contains(l: &Layout, point: PhysicalPosition<f64>) -> bool {
        inside(l.rect(305.0, Y, 338.0, ROW * VISIBLE_ROWS as f32), point)
    }

    pub(super) fn hit(
        self,
        l: &Layout,
        definition: Definition,
        origin: PhysicalPosition<f64>,
        point: PhysicalPosition<f64>,
    ) -> Option<Edit> {
        let rows = segments(definition);
        if !Self::contains(l, origin) || !Self::contains(l, point) {
            return None;
        }
        let top = l.rect(305.0, Y, 338.0, ROW * VISIBLE_ROWS as f32)[1];
        let visible = ((origin.y as f32 - top) / (ROW * l.s)) as usize;
        let index = self.scroll + visible;
        let id = rows[self.ordered(rows.len()).nth(index)?].id;
        let y = Y + visible as f32 * ROW;
        if rows[usize::from(id)].end_ms == 0 {
            for (x, seconds) in [(610.0, 1), (626.0, -1)] {
                let button = l.rect(x, y + 5.0, 15.0, 17.0);
                if inside(button, point) && inside(button, origin) {
                    return Some(Edit::Estimate { id, seconds });
                }
            }
        }
        let [dx, dy] = [
            (point.x - origin.x) as f32 / l.s,
            (point.y - origin.y) as f32 / l.s,
        ];
        if dy.abs() >= ROW / 2.0 && dy.abs() > dx.abs() {
            return Some(Edit::Move {
                index,
                delta: (dy / ROW).round() as isize,
                count: rows.len(),
            });
        }
        if inside(l.rect(X, y, WIDTH, ROW), origin) && dx.abs() >= 2.0 {
            return Some(Edit::Start {
                id,
                half_seconds: (dx * span(definition) as f32 / (WIDTH * 500.0)).round() as i16,
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::kitchen::Recipe;

    #[test]
    fn plans_independent_heat_segments_and_edits_without_changing_recipe_clocks() {
        let dish = Recipe::Burger.definition();
        let rows = segments(dish);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows.iter().filter(|row| row.lane_no == 1).count(), 2);
        assert_eq!(rows[0].end_ms, 8000);
        assert_eq!(rows[1].end_ms, 20_000);
        assert_eq!(rows[2].end_ms, 11_500);
        let mut plan = Timeline::default();
        plan.edit(
            Edit::Start {
                id: rows[2].id,
                half_seconds: 14,
            },
            dish,
        );
        plan.edit(
            Edit::Move {
                index: 2,
                delta: 1,
                count: rows.len(),
            },
            dish,
        );
        plan.edit(Edit::Scroll(4), dish);
        assert_eq!(plan.scroll, 1);
        assert_eq!(
            plan.ordered(rows.len()).collect::<Vec<_>>(),
            vec![0, 1, 3, 2, 4]
        );
        assert_eq!(plan.starts[2], 14);
        assert_eq!(span(dish), 65_000);
        assert_eq!(segments(dish)[2].end_ms, 11_500);
    }
}
