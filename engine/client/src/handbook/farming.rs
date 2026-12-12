use engine_core::{StoneAgeProgress, content::Item};
use winit::{dpi::PhysicalPosition, keyboard::KeyCode};

use super::{
    ACTIVE, Canvas, Layout, MUTED, Rect, TEXT, TaskFrame, button, center, clipped_segment,
    connector, inside, theme, wrapped,
};
use crate::hud::lookup::{Lookup, Tab};

#[path = "farming_cards.rs"]
mod cards;
#[path = "farming_map.rs"]
mod map;
use cards::GROUPS;
use map::{NODES, Node, NodeId, ROUTES, Route};

pub(super) const START_CENTER: [f32; 2] = [-410.0, -196.0];
const SIDE_ROUTE: [f32; 4] = [0.36, 0.60, 0.79, 1.0];

struct Group {
    glyph: &'static str,
    cards: &'static [Card],
}

struct Card {
    id: NodeId,
    title: &'static str,
    condition: &'static str,
    steps: &'static str,
    frame: TaskFrame,
    proof: Proof,
    item: Option<Item>,
}

#[derive(Clone, Copy)]
enum Proof {
    Pending,
    Guidance,
    Harvest,
    Sow,
    Stock,
    Bench,
    Power,
    Irrigation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    Card(NodeId),
    Guide(Tab),
    Back,
}

#[derive(Default)]
pub(crate) struct View {
    card: Option<NodeId>,
}

impl View {
    pub(crate) fn apply(&mut self, pick: Pick) {
        match pick {
            Pick::Card(id) => self.card = Some(id),
            Pick::Guide(_) => {}
            Pick::Back => self.card = None,
        }
    }

    pub(super) fn key(&mut self, key: KeyCode) -> bool {
        if self.card.is_none() {
            return false;
        }
        match key {
            KeyCode::Escape | KeyCode::Backspace => self.apply(Pick::Back),
            KeyCode::KeyR | KeyCode::KeyU | KeyCode::KeyL | KeyCode::F5 => return false,
            _ => {}
        }
        true
    }

    pub(crate) fn modal_open(&self) -> bool {
        self.card.is_some()
    }

    fn selected_card(&self) -> Option<(&'static Card, &'static str)> {
        let id = self.card?;
        all_cards().find(|(card, _)| card.id == id)
    }

    pub(crate) fn guide_target(&self, lookup: &Lookup, tab: Tab) -> Option<Item> {
        let item = self.selected_card()?.0.item?;
        lookup.has_entries(item, tab).then_some(item)
    }

    pub(super) fn click(
        &self,
        layout: &Layout,
        view: &super::View,
        cursor: PhysicalPosition<f64>,
    ) -> Option<Pick> {
        if self.modal_open() {
            if inside(layout.back(), cursor) || !inside(layout.detail, cursor) {
                return Some(Pick::Back);
            }
            return [Tab::Obtain, Tab::Uses]
                .into_iter()
                .find(|&tab| inside(guide_button(layout, tab), cursor))
                .map(Pick::Guide);
        }
        for (index, card) in graduation_cards().enumerate() {
            if inside(layout.graduation(index), cursor) {
                return Some(Pick::Card(card.id));
            }
        }
        hovered_node(layout, view, cursor)
            .filter(|&id| id != NodeId::Start)
            .map(Pick::Card)
    }
}

fn all_cards() -> impl Iterator<Item = (&'static Card, &'static str)> {
    GROUPS
        .iter()
        .flat_map(|group| group.cards.iter().map(|card| (card, group.glyph)))
}

fn graduation_cards() -> impl Iterator<Item = &'static Card> {
    all_cards()
        .map(|(card, _)| card)
        .filter(|card| matches!(card.frame, TaskFrame::Graduation))
}

pub(super) fn graduation_progress(progress: &StoneAgeProgress) -> (usize, usize) {
    graduation_cards().fold((0, 0), |(done, total), card| {
        let achieved = status(card.proof, progress) == Some(true);
        (done + usize::from(achieved), total + 1)
    })
}

pub(super) fn bounds() -> [[f32; 2]; 2] {
    NODES
        .iter()
        .map(|node| node.point)
        .chain(ROUTES.iter().flat_map(|route| route.bends.iter().copied()))
        .fold([[0.0_f32; 2]; 2], |[low, high], point| {
            [
                std::array::from_fn(|i| low[i].min(point[i])),
                std::array::from_fn(|i| high[i].max(point[i])),
            ]
        })
}

pub(super) fn map_area(layout: &Layout) -> Rect {
    let [x, y, w, h] = layout.board;
    let s = layout.scale;
    [x + 5.0 * s, y + 31.0 * s, w - 10.0 * s, h - 68.0 * s]
}

pub(super) fn home_button(layout: &Layout) -> Rect {
    let [x, y, _, h] = layout.fit();
    let s = layout.scale;
    [x - 79.0 * s, y, 72.0 * s, h]
}

fn node_area(layout: &Layout, view: &super::View, node: &Node) -> Rect {
    let scale = layout.chart_scale(view.chapter) * view.zoom;
    let [x, y] = layout.chart_point(view, node.point);
    [
        x - 50.0 * scale,
        y - 20.0 * scale,
        100.0 * scale,
        40.0 * scale,
    ]
}

fn node_visible(layout: &Layout, area: Rect) -> bool {
    let [x, y, w, h] = map_area(layout);
    area[0] >= x && area[1] >= y && area[0] + area[2] <= x + w && area[1] + area[3] <= y + h
}

fn hovered_node(
    layout: &Layout,
    view: &super::View,
    cursor: PhysicalPosition<f64>,
) -> Option<NodeId> {
    NODES.iter().find_map(|node| {
        let area = node_area(layout, view, node);
        (node_visible(layout, area) && inside(area, cursor)).then_some(node.id)
    })
}

pub(super) fn entry_at(layout: &Layout, view: &super::View, cursor: PhysicalPosition<f64>) -> bool {
    hovered_node(layout, view, cursor) == Some(NodeId::Start)
}

fn guide_button(layout: &Layout, tab: Tab) -> Rect {
    let [x, y, _, h] = layout.detail;
    let s = layout.scale;
    [
        x + if tab == Tab::Uses { 122.0 } else { 16.0 } * s,
        y + h - 43.0 * s,
        98.0 * s,
        27.0 * s,
    ]
}

fn status(proof: Proof, progress: &StoneAgeProgress) -> Option<bool> {
    match proof {
        Proof::Pending | Proof::Guidance => None,
        Proof::Harvest => Some(progress.first_harvest.is_some()),
        Proof::Sow => Some(progress.first_sown.is_some()),
        Proof::Stock => Some(progress.first_grain_storage.is_some()),
        Proof::Bench => Some(progress.first_advanced_workbench.is_some()),
        Proof::Power => Some(progress.first_powered_product.is_some()),
        Proof::Irrigation => Some(progress.first_sprinkler_delivery.is_some()),
    }
}

pub(super) fn draw(
    canvas: &mut Canvas,
    layout: &Layout,
    book: &super::View,
    progress: &StoneAgeProgress,
    cursor: Option<PhysicalPosition<f64>>,
    lookup: &Lookup,
) {
    let view = &book.farming;
    let s = layout.scale;
    let [x, y, _, _] = layout.sidebar;
    canvas.text(x + 10.0 * s, y + 195.0 * s, "T2 交接", ACTIVE);
    for (index, card) in graduation_cards().enumerate() {
        button(
            canvas,
            layout.graduation(index),
            card.title,
            status(card.proof, progress) == Some(true),
        );
    }
    let [x, y, _, _] = layout.board;
    canvas.text(x + 12.0 * s, y + 12.0 * s, "实线  主路线", theme::GOLD);
    canvas.text(
        x + 109.0 * s,
        y + 12.0 * s,
        "虚线  选做或可选走法",
        SIDE_ROUTE,
    );
    let hover = cursor
        .filter(|_| !view.modal_open())
        .and_then(|cursor| hovered_node(layout, book, cursor));
    for route in ROUTES {
        draw_route(canvas, layout, book, route, hover == Some(route.from));
    }
    for (card, _) in all_cards() {
        draw_node(
            canvas,
            layout,
            book,
            map::node(card.id),
            card.frame,
            hover == Some(card.id),
            status(card.proof, progress) == Some(true),
        );
    }
    draw_node(
        canvas,
        layout,
        book,
        map::node(NodeId::Start),
        TaskFrame::Main,
        hover == Some(NodeId::Start),
        false,
    );
    button(canvas, home_button(layout), "回入口", false);
    button(canvas, layout.fit(), "全图", false);
    if let Some((card, glyph)) = view.selected_card() {
        let links = [Tab::Obtain, Tab::Uses].map(|tab| view.guide_target(lookup, tab).is_some());
        draw_detail(canvas, layout, card, glyph, progress, links);
    }
}

fn draw_node(
    canvas: &mut Canvas,
    layout: &Layout,
    view: &super::View,
    node: &Node,
    frame: TaskFrame,
    hovered: bool,
    done: bool,
) {
    let area @ [x, y, w, h] = node_area(layout, view, node);
    if !node_visible(layout, area) {
        return;
    }
    let scale = (layout.chart_scale(view.chapter) * view.zoom).min(layout.scale);
    let inset = (1.5 * scale).max(1.0);
    canvas.scale = scale;
    frame.draw(
        canvas,
        area,
        if hovered { theme::HOVER } else { frame.color() },
    );
    frame.draw(
        canvas,
        [x + inset, y + inset, w - 2.0 * inset, h - 2.0 * inset],
        if hovered || node.id == NodeId::Start {
            theme::SELECTED
        } else {
            theme::SURFACE
        },
    );
    canvas.scale = scale * 0.92;
    let label_width = canvas.text_width(node.label);
    canvas.text(
        x + (w - label_width) * 0.5,
        y + h * 0.5 - 5.0 * canvas.scale,
        node.label,
        if done || node.id == NodeId::Start {
            ACTIVE
        } else {
            TEXT
        },
    );
    canvas.scale = layout.scale;
}

fn draw_route(
    canvas: &mut Canvas,
    layout: &Layout,
    view: &super::View,
    route: &Route,
    hovered: bool,
) {
    let start = center(node_area(layout, view, map::node(route.from)));
    let target = node_area(layout, view, map::node(route.to));
    let end = center(target);
    let last = route
        .bends
        .last()
        .map_or(start, |&point| layout.chart_point(view, point));
    let [dx, dy] = [end[0] - last[0], end[1] - last[1]];
    let length = dx.hypot(dy);
    if length < 1.0 {
        return;
    }
    let [ux, uy] = [dx / length, dy / length];
    let s = layout.scale;
    let setback = (target[2] * 0.5 / ux.abs()).min(target[3] * 0.5 / uy.abs()) + 1.2 * s;
    let tip = [end[0] - ux * setback, end[1] - uy * setback];
    let foot = [tip[0] - ux * 5.0 * s, tip[1] - uy * 5.0 * s];
    let color = if hovered {
        TEXT
    } else if route.side {
        SIDE_ROUTE
    } else {
        theme::GOLD
    };
    let bounds = map_area(layout);
    let mut previous = start;
    for next in route
        .bends
        .iter()
        .map(|&point| layout.chart_point(view, point))
        .chain([tip])
    {
        if let Some([a, b]) = clipped_segment(bounds, previous, next) {
            if route.side {
                let length = (b[0] - a[0]).hypot(b[1] - a[1]);
                if length > 0.0 {
                    let mut offset = 0.0;
                    let point =
                        |at: f32| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * (at / length));
                    while offset < length {
                        connector(
                            canvas,
                            point(offset),
                            point((offset + 5.0 * s).min(length)),
                            color,
                            0.65 * s,
                        );
                        offset += 9.0 * s;
                    }
                }
            } else {
                connector(canvas, a, b, color, 0.85 * s);
            }
        }
        previous = next;
    }
    if node_visible(layout, target) {
        canvas.polygon(
            &[
                tip,
                [foot[0] - uy * 2.7 * s, foot[1] + ux * 2.7 * s],
                [foot[0] + uy * 2.7 * s, foot[1] - ux * 2.7 * s],
            ],
            color,
        );
    }
}

fn draw_detail(
    canvas: &mut Canvas,
    layout: &Layout,
    card: &Card,
    glyph: &str,
    progress: &StoneAgeProgress,
    links: [bool; 2],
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
    card.frame.draw(
        canvas,
        [x - 2.0 * s, y - 2.0 * s, w + 4.0 * s, h + 4.0 * s],
        card.frame.color(),
    );
    canvas.guide_panel(area, [0.02, 0.031, 0.054, 1.0], 0.035);
    button(canvas, layout.back(), "关闭", false);
    let icon = [x + 16.0 * s, y + 13.0 * s, 27.0 * s, 27.0 * s];
    if let Some(item) = card.item {
        canvas.catalog_icon(icon, item);
    } else {
        canvas.soft_rect(icon, 4.0 * s, theme::SELECTED);
        canvas.text(icon[0] + 7.0 * s, icon[1] + 7.0 * s, glyph, ACTIVE);
    }
    canvas.scale = 1.3 * s;
    canvas.text(x + 53.0 * s, y + 20.0 * s, card.title, TEXT);
    canvas.scale = s;
    let left = x + 16.0 * s;
    let width = w - 32.0 * s;
    let status = match status(card.proof, progress) {
        None if matches!(card.proof, Proof::Guidance) => "按指引操作",
        None => "玩法待接入",
        Some(true) => "已完成",
        Some(false) => "待完成",
    };
    canvas.text(left, y + 57.0 * s, status, ACTIVE);
    if !card.condition.is_empty() {
        canvas.text(left, y + 86.0 * s, "完成条件", ACTIVE);
        wrapped(
            canvas,
            [left, y + 107.0 * s, width, 0.0],
            card.condition,
            TEXT,
        );
    }
    let guide_y = y + 166.0 * s;
    canvas.text(left, guide_y, "操作指引", ACTIVE);
    wrapped(
        canvas,
        [left, guide_y + 23.0 * s, width, 0.0],
        card.steps,
        TEXT,
    );
    for ((tab, available, pending), ready) in [
        (Tab::Obtain, "R  查获取", "获取待接入"),
        (Tab::Uses, "U  查用途", "用途待接入"),
    ]
    .into_iter()
    .zip(links)
    {
        let area @ [x, y, _, h] = guide_button(layout, tab);
        if ready {
            button(canvas, area, available, false);
        } else {
            canvas.text(x + 8.0 * s, y + h * 0.5 - 4.0 * s, pending, MUTED);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::handbook::{Chapter, Click, click_at};

    fn point(area: Rect) -> PhysicalPosition<f64> {
        let [x, y] = center(area);
        PhysicalPosition::new(x as f64, y as f64)
    }

    fn book() -> super::super::View {
        super::super::View {
            chapter: Chapter::Farming,
            ..Default::default()
        }
    }

    #[test]
    fn every_task_is_reachable_from_the_entry_and_side_routes_do_not_define_goals() {
        let mut reachable = vec![false; NODES.len()];
        let mut queue = std::collections::VecDeque::from([NodeId::Start]);
        while let Some(id) = queue.pop_front() {
            if std::mem::replace(&mut reachable[id as usize], true) {
                continue;
            }
            queue.extend(
                ROUTES
                    .iter()
                    .filter(|route| route.from == id)
                    .map(|route| route.to),
            );
        }
        assert!(reachable.into_iter().all(|value| value));
        assert_eq!(all_cards().count() + 1, NODES.len());
        for (card, _) in all_cards() {
            assert_eq!(map::node(card.id).id, card.id);
        }
        assert_eq!(
            graduation_cards().map(|card| card.id).collect::<Vec<_>>(),
            [NodeId::Stock, NodeId::Spray, NodeId::Power]
        );
        assert!(
            graduation_cards()
                .all(|card| ROUTES.iter().filter(|r| r.to == card.id).all(|r| !r.side))
        );
    }

    #[test]
    fn default_view_shows_the_entry_and_all_goals_and_full_map_exposes_every_card() {
        for size in [(640, 480), (900, 570), (1280, 720)] {
            let layout = Layout::new(size);
            let progress = StoneAgeProgress::default();
            let mut view = book();
            view.reset();
            let start = node_area(&layout, &view, map::node(NodeId::Start));
            assert_eq!(
                click_at(size, point(start), &view, &progress),
                Click::Action
            );
            for (index, goal) in graduation_cards().enumerate() {
                assert!(node_visible(
                    &layout,
                    node_area(&layout, &view, map::node(goal.id))
                ));
                assert_eq!(
                    click_at(size, point(layout.graduation(index)), &view, &progress),
                    Click::Farming(Pick::Card(goal.id)),
                );
            }
            view.fit(size);
            for (card, _) in all_cards() {
                let area = node_area(&layout, &view, map::node(card.id));
                assert_eq!(
                    click_at(size, point(area), &view, &progress),
                    Click::Farming(Pick::Card(card.id)),
                    "full map should show {:?}",
                    card.id,
                );
            }
        }
    }

    #[test]
    fn guide_requests_use_live_entries_without_mutating_the_card_or_map() {
        let size = (900, 570);
        let layout = Layout::new(size);
        let mut view = book();
        view.reset();
        let mut lookup = Lookup::default();
        lookup.sync(&engine_core::Game::stone_age_world(1122));
        view.fit(size);
        let area = node_area(&layout, &view, map::node(NodeId::Harvest));
        let cursor = point(area);
        view.start_drag(cursor);
        view.drag_to(
            size,
            PhysicalPosition::new(cursor.x - 25.0, cursor.y + 15.0),
        );
        view.release_drag();
        let cursor = point(node_area(&layout, &view, map::node(NodeId::Harvest)));
        view.zoom_at(size, cursor, 1.0);
        let saved = (view.center, view.zoom);
        assert_eq!(
            click_at(size, cursor, &view, &StoneAgeProgress::default()),
            Click::Farming(Pick::Card(NodeId::Harvest)),
        );
        view.farming.apply(Pick::Card(NodeId::Harvest));
        for tab in [Tab::Obtain, Tab::Uses] {
            assert_eq!(
                click_at(
                    size,
                    point(guide_button(&layout, tab)),
                    &view,
                    &StoneAgeProgress::default()
                ),
                Click::Farming(Pick::Guide(tab)),
            );
            assert_eq!(view.farming.guide_target(&lookup, tab), Some(Item::Wheat));
            lookup.open(Item::Wheat, tab);
            lookup.close();
            assert_eq!(view.farming.card, Some(NodeId::Harvest));
            assert_eq!((view.center, view.zoom), saved);
        }
        assert!(!view.farming.key(KeyCode::KeyR));
        assert!(!view.farming.key(KeyCode::KeyU));
        assert!(view.farming.key(KeyCode::Escape));
        assert_eq!((view.center, view.zoom), saved);
        assert!(!view.farming.modal_open());
        view.farming.apply(Pick::Card(NodeId::Ore));
        assert_eq!(
            view.farming.guide_target(&lookup, Tab::Obtain),
            Some(Item::IronOre)
        );
        assert_eq!(view.farming.guide_target(&lookup, Tab::Uses), None);
        view.farming.apply(Pick::Card(NodeId::Mill));
        assert_eq!(
            view.farming.guide_target(&lookup, Tab::Obtain),
            Some(Item::WaterMill)
        );
        assert_eq!(
            view.farming.guide_target(&lookup, Tab::Uses),
            Some(Item::WaterMill)
        );
        view.farming.apply(Pick::Card(NodeId::Sort));
        assert_eq!(view.farming.guide_target(&lookup, Tab::Obtain), None);
        for (id, item) in [
            (NodeId::Store, Item::GrainCabinet),
            (NodeId::Stock, Item::GrainCabinet),
            (NodeId::Bench, Item::AdvancedWorkbench),
            (NodeId::Parts, Item::ShortAxle),
            (NodeId::Wheel, Item::WoodenWaterwheel),
            (NodeId::Tank, Item::WoodenWaterTank),
            (NodeId::Ground, Item::WoodenFlume),
            (NodeId::Lift, Item::WaterwheelBuckets),
            (NodeId::Supply, Item::WoodenWaterTank),
            (NodeId::Spray, Item::WoodenSprinkler),
            (NodeId::Zones, Item::WoodenWaterValve),
            (NodeId::Power, Item::WaterMill),
        ] {
            view.farming.apply(Pick::Card(id));
            for tab in [Tab::Obtain, Tab::Uses] {
                assert_eq!(view.farming.guide_target(&lookup, tab), Some(item));
            }
        }
    }
}
