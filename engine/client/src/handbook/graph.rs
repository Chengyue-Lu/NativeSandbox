use super::{
    Canvas, Layout, MUTED, Rect, TEXT, TaskFrame, View, button, clipped_segment, connector, inside,
    theme, wrapped,
};
use engine_core::content::Item;
use winit::dpi::PhysicalPosition;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RouteKind {
    Main,
    Side,
    Use,
}

#[derive(Clone, Copy)]
pub(super) struct Route<Id> {
    pub from: Id,
    pub to: Id,
    pub kind: RouteKind,
    pub points: &'static [[f32; 2]],
    pub note: &'static str,
}

impl<Id: Copy + Eq> Route<Id> {
    pub(super) fn touches(&self, id: Id) -> bool {
        self.from == id || self.to == id
    }

    fn neighbor(&self, id: Id, group: LinkGroup) -> Option<Id> {
        match group {
            LinkGroup::Before if self.kind != RouteKind::Use && self.to == id => Some(self.from),
            LinkGroup::After if self.kind != RouteKind::Use && self.from == id => Some(self.to),
            LinkGroup::Use if self.kind == RouteKind::Use && self.from == id => Some(self.to),
            LinkGroup::Use if self.kind == RouteKind::Use && self.to == id => Some(self.from),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
enum LinkGroup {
    Before,
    After,
    Use,
}

const LINK_GROUPS: [(LinkGroup, &str); 3] = [
    (LinkGroup::Before, "前序"),
    (LinkGroup::After, "接续"),
    (LinkGroup::Use, "联用"),
];
const MAIN: [f32; 4] = [0.89, 0.69, 0.36, 1.0];
const SIDE: [f32; 4] = [0.44, 0.68, 0.91, 1.0];
const SHARED: [f32; 4] = [0.38, 0.79, 0.78, 1.0];

pub(super) fn draw_legend(canvas: &mut Canvas, layout: &Layout, shared: bool) {
    let [x, y, _, _] = layout.board;
    let s = layout.scale;
    let mut left = x + 12.0 * s;
    for (label, color) in [
        ("实线  接续", MAIN),
        ("虚线  选做或替代", SIDE),
        ("青线  联用", SHARED),
    ]
    .into_iter()
    .take(if shared { 3 } else { 2 })
    {
        canvas.text(left, y + 10.0 * s, label, color);
        left += canvas.text_width(label) + 18.0 * s;
    }
}

pub(super) fn reveal(next: impl Fn(u128) -> u128) -> u128 {
    let mut visible = 0;
    loop {
        let expanded = visible | next(visible);
        if expanded == visible {
            return visible;
        }
        visible = expanded;
    }
}

pub(super) fn draw_routes<Id: Copy + Eq>(
    canvas: &mut Canvas,
    layout: &Layout,
    view: &View,
    routes: &[Route<Id>],
    hover: Option<Id>,
    visible: impl Fn(Id) -> bool,
) {
    for emphasized in [false, true] {
        for route in routes {
            if hover.is_some_and(|id| route.touches(id)) == emphasized
                && visible(route.from)
                && visible(route.to)
            {
                draw_route(canvas, layout, view, route, hover.is_some(), emphasized);
            }
        }
    }
}

fn draw_route<Id>(
    canvas: &mut Canvas,
    layout: &Layout,
    view: &View,
    route: &Route<Id>,
    filtering: bool,
    emphasized: bool,
) {
    let bounds = layout.graph_area();
    let s = layout.scale;
    let (mut color, width) = match route.kind {
        RouteKind::Main => (MAIN, 1.05),
        RouteKind::Side => (SIDE, 0.82),
        RouteKind::Use => (SHARED, 0.60),
    };
    color[3] = if emphasized {
        1.0
    } else if filtering {
        0.13
    } else if route.kind == RouteKind::Use {
        0.60
    } else {
        0.80
    };
    let width = (width * if emphasized { 1.5 } else { 1.0 } * s).max(0.6);
    for pair in route.points.windows(2) {
        let start = layout.chart_point(view, pair[0]);
        let end = layout.chart_point(view, pair[1]);
        let Some([a, b]) = clipped_segment(bounds, start, end) else {
            continue;
        };
        if route.kind == RouteKind::Side {
            let delta = [b[0] - a[0], b[1] - a[1]];
            let len = delta[0].hypot(delta[1]);
            let mut distance = 0.0;
            while distance < len {
                let point = |at: f32| std::array::from_fn(|i| a[i] + delta[i] * at / len);
                connector(
                    canvas,
                    point(distance),
                    point((distance + 5.0 * s).min(len)),
                    color,
                    width,
                );
                distance += 8.5 * s;
            }
        } else {
            connector(canvas, a, b, color, width);
        }
    }

    if route.kind != RouteKind::Use
        && let [.., previous, last] = route.points
    {
        let [x, y] = layout.chart_point(view, *last);
        let [px, py] = layout.chart_point(view, *previous);
        let [dx, dy] = [x - px, y - py];
        let len = dx.hypot(dy);
        if len > 1.0 {
            let length =
                (9.0 * layout.chart_scale(view.chapter) * view.zoom).clamp(3.0 * s, 10.0 * s);
            let [ux, uy] = [dx / len, dy / len];
            let wing = length * 0.54;
            let triangle = [
                [x, y],
                [x - length * ux - wing * uy, y - length * uy + wing * ux],
                [x - length * ux + wing * uy, y - length * uy - wing * ux],
            ];
            if triangle
                .into_iter()
                .all(|[x, y]| inside(bounds, PhysicalPosition::new(x as f64, y as f64)))
            {
                canvas.polygon(&triangle, color);
            }
        }
    }
}

pub(super) fn bright<Id: Copy + Eq>(routes: &[Route<Id>], hover: Option<Id>, id: Id) -> bool {
    hover.is_none_or(|hover| {
        hover == id
            || routes
                .iter()
                .any(|route| route.touches(id) && route.touches(hover))
    })
}

pub(super) struct CardState {
    pub active: bool,
    pub bright: bool,
    pub done: bool,
    pub favorite: bool,
    pub label_min_scale: f32,
}

pub(super) fn draw_card(
    canvas: &mut Canvas,
    layout: &Layout,
    area @ [x, y, w, h]: Rect,
    (title, icon, frame): (&str, Item, TaskFrame),
    state: CardState,
) {
    let s = layout.scale.min(w / 34.0);
    canvas.scale = s;
    let edge = if state.active {
        frame.color().map(|channel| 0.75 * channel + 0.25)
    } else {
        frame.color()
    };
    frame.draw(canvas, area, edge);
    frame.draw(
        canvas,
        [x + 1.5 * s, y + 1.5 * s, w - 3.0 * s, h - 3.0 * s],
        if state.active {
            theme::SELECTED
        } else {
            theme::SURFACE
        },
    );
    canvas.catalog_icon([x + 2.0 * s, y + 2.0 * s, w - 4.0 * s, h - 4.0 * s], icon);
    if state.done {
        let [cx, cy] = [x + w - 6.0 * s, y + 7.0 * s];
        canvas.soft_rect(
            [cx - 5.0 * s, cy - 4.5 * s, 10.0 * s, 9.0 * s],
            2.0 * s,
            theme::BACKDROP,
        );
        connector(
            canvas,
            [cx - 3.0 * s, cy],
            [cx - s, cy + 2.0 * s],
            theme::COMPLETE,
            0.75 * s,
        );
        connector(
            canvas,
            [cx - s, cy + 2.0 * s],
            [cx + 3.0 * s, cy - 2.0 * s],
            theme::COMPLETE,
            0.75 * s,
        );
    }
    if state.favorite {
        canvas.rect(x + 2.5 * s, y + 2.5 * s, 3.5 * s, 8.0 * s, theme::GOLD);
    }
    if !state.bright {
        frame.draw(canvas, area, [0.013, 0.021, 0.036, 0.66]);
    }
    canvas.scale = layout
        .scale
        .min((w / 53.0).max(state.label_min_scale * layout.scale));
    let [left, _, width, _] = layout.graph_area();
    let width_label = canvas.text_width(title);
    let lx = x + (w - width_label) * 0.5;
    if lx >= left && lx + width_label <= left + width {
        let color = if state.active {
            theme::HOVER
        } else if state.bright {
            TEXT
        } else {
            [0.48, 0.55, 0.63, 0.67]
        };
        canvas.text(lx, y + h + 4.0 * s, title, color);
    }
    canvas.scale = layout.scale;
}

pub(super) fn draw_detail_header(
    canvas: &mut Canvas,
    layout: &Layout,
    (title, icon, frame, body): (&str, Item, TaskFrame, &str),
    (status, status_color): (&str, [f32; 4]),
) {
    let area @ [x, y, w, h] = layout.detail;
    let s = layout.scale;
    canvas.rect(
        0.0,
        0.0,
        layout.width,
        layout.height,
        [0.003, 0.006, 0.012, 0.70],
    );
    frame.draw(
        canvas,
        [x - 2.0 * s, y - 2.0 * s, w + 4.0 * s, h + 4.0 * s],
        frame.color(),
    );
    canvas.guide_panel(area, [0.02, 0.031, 0.054, 1.0], 0.035);
    button(canvas, layout.back(), "关闭", false);
    canvas.catalog_icon([x + 16.0 * s, y + 13.0 * s, 27.0 * s, 27.0 * s], icon);
    canvas.scale = 1.3 * s;
    canvas.text(x + 50.0 * s, y + 21.0 * s, title, TEXT);
    canvas.scale = s;
    let left = x + 16.0 * s;
    let width = w - 32.0 * s;
    canvas.rect(left, y + 49.0 * s, width, s, theme::LINE);
    canvas.text(
        left + width - canvas.text_width(status),
        y + 61.0 * s,
        status,
        status_color,
    );
    wrapped(canvas, [left, y + 83.0 * s, width, 0.0], body, TEXT);
}

pub(super) fn draw_item(
    canvas: &mut Canvas,
    slot @ [x, y, w, h]: Rect,
    item: Item,
    selected: bool,
    collected: bool,
) {
    let s = canvas.scale;
    canvas.soft_rect(
        slot,
        3.0 * s,
        if collected {
            theme::COMPLETE
        } else {
            theme::LINE
        },
    );
    canvas.soft_rect(
        [x + s, y + s, w - 2.0 * s, h - 2.0 * s],
        2.0 * s,
        if selected {
            theme::SELECTED
        } else {
            theme::SURFACE
        },
    );
    canvas.catalog_icon([x + 4.0 * s, y + 4.0 * s, w - 8.0 * s, h - 8.0 * s], item);
}

fn link_rows<'a, Id: Copy + Eq + 'a>(
    layout: &'a Layout,
    routes: &'a [Route<Id>],
    id: Id,
) -> impl Iterator<Item = (Id, Rect, &'static str)> + 'a {
    LINK_GROUPS
        .into_iter()
        .enumerate()
        .flat_map(move |(column, (group, _))| {
            routes
                .iter()
                .filter_map(move |route| {
                    route
                        .neighbor(id, group)
                        .map(|neighbor| (neighbor, route.note))
                })
                .enumerate()
                .map(move |(row, (neighbor, note))| (neighbor, layout.link(column, row), note))
        })
}

pub(super) fn related_at<Id: Copy + Eq>(
    layout: &Layout,
    routes: &[Route<Id>],
    id: Id,
    cursor: PhysicalPosition<f64>,
) -> Option<Id> {
    link_rows(layout, routes, id).find_map(|(id, rect, _)| inside(rect, cursor).then_some(id))
}

pub(super) fn draw_related<Id: Copy + Eq>(
    canvas: &mut Canvas,
    layout: &Layout,
    routes: &[Route<Id>],
    id: Id,
    label: impl Fn(Id) -> &'static str,
    done: impl Fn(Id) -> bool,
    cursor: Option<PhysicalPosition<f64>>,
) {
    let [x, y, w, h] = layout.detail;
    let s = layout.scale;
    let [left, width] = [x + 16.0 * s, w - 32.0 * s];
    if !routes.iter().any(|route| route.touches(id)) {
        return;
    }
    canvas.rect(left, y + 208.0 * s, width, s, theme::LINE);
    for (column, (group, title)) in LINK_GROUPS.into_iter().enumerate() {
        if routes
            .iter()
            .any(|route| route.neighbor(id, group).is_some())
        {
            let [x, y, _, _] = layout.link(column, 0);
            canvas.text(
                x,
                y - 17.0 * s,
                title,
                if column == 2 { SHARED } else { MUTED },
            );
        }
    }
    for (neighbor, area, note) in link_rows(layout, routes, id) {
        let hover = cursor.is_some_and(|cursor| inside(area, cursor));
        button(canvas, area, label(neighbor), hover);
        if done(neighbor) {
            let [x, y, w, _] = area;
            canvas.rect(
                x + w - 6.0 * s,
                y + 7.0 * s,
                2.0 * s,
                6.0 * s,
                theme::COMPLETE,
            );
        }
        if hover && !note.is_empty() {
            canvas.catalog_text([left, y + h - 63.0 * s, width, 14.0 * s], note, SHARED);
        }
    }
}
