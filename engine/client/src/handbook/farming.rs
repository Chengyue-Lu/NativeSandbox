use engine_core::{CropKind, FarmingTask as NodeId, StoneAgeProgress, Survival, content::Item};
use winit::{dpi::PhysicalPosition, keyboard::KeyCode};

use super::{
    ACTIVE, Canvas, Layout, MUTED, Rect, Route, RouteKind, TaskFrame, button, graph, inside,
    point_bounds, theme, wrapped,
};
use crate::hud::lookup::{Lookup, Tab};

#[path = "farming_cards.rs"]
mod items;
#[path = "farming_map.rs"]
mod map;
use items::items;
use map::{CARDS, ROUTES};

#[derive(Clone, Copy)]
enum Prerequisites {
    All(&'static [NodeId]),
    Any(&'static [NodeId]),
}

impl Prerequisites {
    fn ready(self, completed: u128) -> bool {
        let done = |&id| has_task(completed, id);
        match self {
            Self::All(ids) => ids.iter().all(done),
            Self::Any(ids) => ids.iter().any(done),
        }
    }
}

#[derive(Clone, Copy)]
enum TaskStyle {
    Foundation,
    Research,
    Main,
    Side,
    Graduation,
}

impl TaskStyle {
    fn frame(self) -> TaskFrame {
        match self {
            Self::Foundation | Self::Main => TaskFrame::Main,
            Self::Research => TaskFrame::Research,
            Self::Side => TaskFrame::Side,
            Self::Graduation => TaskFrame::Graduation,
        }
    }

    fn centered(self) -> bool {
        matches!(self, Self::Foundation | Self::Research)
    }
}

struct Card {
    id: NodeId,
    cell: [i16; 2],
    style: TaskStyle,
    requires: Prerequisites,
    title: &'static str,
    note: &'static str,
    proof: &'static str,
}

impl Card {
    fn point(&self) -> [f32; 2] {
        self.cell.map(|axis| f32::from(axis) * map::STEP)
    }

    fn area(&self, layout: &Layout, view: &super::View) -> Rect {
        let area @ [x, y, w, h] = layout.node(view, self.point());
        if self.style.centered() {
            [x - w / 16.0, y - h / 16.0, w * 1.125, h * 1.125]
        } else {
            area
        }
    }

    fn icon(&self) -> Item {
        items(self.id)[0]
    }
}

fn card(id: NodeId) -> &'static Card {
    CARDS
        .iter()
        .find(|entry| entry.id == id)
        .expect("task card")
}

const fn task_bit(id: NodeId) -> u128 {
    1_u128 << id as u8
}

const fn has_task(tasks: u128, id: NodeId) -> bool {
    tasks & task_bit(id) != 0
}

fn reveal(complete: u128) -> u128 {
    graph::reveal(|shown| {
        CARDS
            .iter()
            .filter(|card| card.requires.ready(complete & shown))
            .fold(0, |bits, card| bits | task_bit(card.id))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    Card(NodeId),
    Item(usize),
    Guide(Tab),
    ConfirmResearch,
    Pass(NodeId),
    Favorite,
    Back,
}

pub(crate) struct View {
    card: Option<NodeId>,
    selected_item: usize,
    favorites: u128,
    revealed: u128,
    completed: u128,
}

impl Default for View {
    fn default() -> Self {
        Self {
            card: None,
            selected_item: 0,
            favorites: 0,
            revealed: reveal(0),
            completed: 0,
        }
    }
}

impl View {
    pub(super) fn sync(&mut self, survival: &Survival) {
        let completed = CARDS
            .iter()
            .filter(|card| survival.farming_task_achieved(card.id))
            .fold(0, |bits, card| bits | task_bit(card.id));
        self.update(completed);
    }

    fn update(&mut self, completed: u128) {
        if self.completed != completed {
            self.completed = completed;
            self.revealed = reveal(completed);
            if self.card.is_some_and(|id| !self.revealed(id)) {
                self.card = None;
            }
        }
    }

    fn revealed(&self, id: NodeId) -> bool {
        has_task(self.revealed, id)
    }

    fn done(&self, id: NodeId) -> bool {
        has_task(self.completed, id)
    }

    // A handoff may already be complete on a route the player hasn't opened.
    // Show that evidence in the sidebar without revealing the rest of its branch.
    fn milestones(&self) -> impl Iterator<Item = NodeId> + '_ {
        NodeId::GRADUATION
            .into_iter()
            .filter(|&id| self.revealed(id) || self.done(id))
    }

    fn shown(&self, id: NodeId, favorites_only: bool) -> bool {
        self.revealed(id) && (!favorites_only || has_task(self.favorites, id))
    }

    pub(crate) fn apply(&mut self, pick: Pick) {
        match pick {
            Pick::Card(id) if self.revealed(id) => {
                self.card = Some(id);
                self.selected_item = 0;
            }
            Pick::Item(index) => self.selected_item = index,
            Pick::Favorite => {
                if let Some(id) = self.card {
                    self.favorites ^= task_bit(id);
                }
            }
            Pick::Back => self.card = None,
            _ => {}
        }
    }

    pub(super) fn key(&mut self, key: KeyCode) -> bool {
        let Some(id) = self.card else {
            return false;
        };
        match key {
            KeyCode::Escape | KeyCode::Backspace => self.apply(Pick::Back),
            KeyCode::KeyB => self.apply(Pick::Favorite),
            KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                let count = items(id).len();
                let step = if key == KeyCode::ArrowRight {
                    1
                } else {
                    count - 1
                };
                self.selected_item = (self.selected_item + step) % count;
            }
            KeyCode::KeyR | KeyCode::KeyU | KeyCode::KeyL | KeyCode::F5 => return false,
            _ => {}
        }
        true
    }

    pub(super) fn crop_route_visible(&self, crop: CropKind) -> bool {
        self.revealed(crop_route(crop))
    }

    pub(super) fn open_crop_route(&mut self, crop: CropKind) -> Option<[f32; 2]> {
        let id = crop_route(crop);
        if !self.revealed(id) {
            return None;
        }
        self.apply(Pick::Card(id));
        Some(card(id).point().map(|axis| -axis))
    }

    pub(crate) fn modal_open(&self) -> bool {
        self.card.is_some()
    }

    pub(crate) fn cursor_item(
        &self,
        size: (u32, u32),
        cursor: PhysicalPosition<f64>,
    ) -> Option<Item> {
        let layout = Layout::new(size);
        items(self.card?)
            .iter()
            .enumerate()
            .find_map(|(index, &item)| inside(item_slot(&layout, index), cursor).then_some(item))
    }

    pub(crate) fn guide_target(&self, lookup: &Lookup, tab: Tab) -> Option<Item> {
        let &item = items(self.card?).get(self.selected_item)?;
        lookup.has_entries(item, tab).then_some(item)
    }

    pub(super) fn click(
        &self,
        layout: &Layout,
        view: &super::View,
        cursor: PhysicalPosition<f64>,
    ) -> Option<Pick> {
        if let Some(id) = self.card {
            if inside(layout.back(), cursor) || !inside(layout.detail, cursor) {
                return Some(Pick::Back);
            }
            if inside(layout.favorite(), cursor) {
                return Some(Pick::Favorite);
            }
            if view.allow_cheats && !self.done(id) && inside(layout.pass(), cursor) {
                return Some(Pick::Pass(id));
            }
            if id == NodeId::Research && !self.done(id) && inside(confirm_button(layout), cursor) {
                return Some(Pick::ConfirmResearch);
            }
            if let Some(index) =
                (0..items(id).len()).find(|&index| inside(item_slot(layout, index), cursor))
            {
                return Some(Pick::Item(index));
            }
            if let Some(tab) = [Tab::Obtain, Tab::Uses]
                .into_iter()
                .find(|&tab| inside(guide_button(layout, tab), cursor))
            {
                return Some(Pick::Guide(tab));
            }
            return self
                .relations(id, view.favorites_only)
                .find_map(|(other, incoming, index)| {
                    inside(relation_button(layout, id, incoming, index), cursor)
                        .then_some(Pick::Card(other))
                });
        }
        hovered_card(layout, view, cursor).map(Pick::Card)
    }

    fn relations(
        &self,
        id: NodeId,
        favorites_only: bool,
    ) -> impl Iterator<Item = (NodeId, bool, usize)> + '_ {
        [true, false].into_iter().flat_map(move |incoming| {
            ROUTES
                .iter()
                .filter_map(move |route| {
                    if incoming && route.to == id {
                        Some(route.from)
                    } else if !incoming && route.from == id {
                        Some(route.to)
                    } else {
                        None
                    }
                })
                .filter(move |&other| self.shown(other, favorites_only))
                .enumerate()
                .map(move |(index, other)| (other, incoming, index))
        })
    }

    pub(super) fn bounds(&self, favorites_only: bool) -> Option<[[f32; 2]; 2]> {
        let mut visible = CARDS
            .iter()
            .filter(|card| self.shown(card.id, favorites_only))
            .peekable();
        visible.peek()?;
        Some(point_bounds(
            visible.map(Card::point).chain(
                ROUTES
                    .iter()
                    .filter(|route| {
                        self.shown(route.from, favorites_only)
                            && self.shown(route.to, favorites_only)
                    })
                    .flat_map(|route| route.points.iter().copied()),
            ),
        ))
    }
}

fn crop_route(crop: CropKind) -> NodeId {
    use CropKind::*;
    match crop {
        Wheat => NodeId::Mill,
        Potato | Soybean => NodeId::WetMill,
        Cotton => NodeId::Loom,
        SugarCane => NodeId::Cane,
        Peanut => NodeId::Oil,
        Rice | Bean | Cabbage | Carrot | Tomato | Cucumber | Onion | WhiteMushroom | Strawberry
        | Watermelon | SpringOnion | Ginger | Garlic | Chili | Cumin | SichuanPepper
        | StarAnise => NodeId::DailyMeal,
    }
}

pub(super) fn graduation_progress(progress: &StoneAgeProgress) -> (usize, usize) {
    let goals = NodeId::GRADUATION;
    (
        goals
            .into_iter()
            .filter(|&id| progress.farming_task_achieved(id))
            .count(),
        goals.len(),
    )
}

pub(super) fn home_bounds() -> [[f32; 2]; 2] {
    point_bounds(
        CARDS
            .iter()
            .filter(|card| card.requires.ready(0))
            .map(Card::point),
    )
}

fn hovered_card(
    layout: &Layout,
    view: &super::View,
    cursor: PhysicalPosition<f64>,
) -> Option<NodeId> {
    CARDS.iter().find_map(|card| {
        let area = card.area(layout, view);
        (view.farming.shown(card.id, view.favorites_only)
            && layout.node_fits(area)
            && inside(area, cursor))
        .then_some(card.id)
    })
}

fn item_slot(layout: &Layout, index: usize) -> Rect {
    let [x, y, w, h] = layout.item_slot(index);
    [x, y + 33.0 * layout.scale, w, h]
}

fn guide_button(layout: &Layout, tab: Tab) -> Rect {
    let [x, y, w, _] = layout.detail;
    let s = layout.scale;
    [
        x + w - if tab == Tab::Uses { 111.0 } else { 213.0 } * s,
        y + 184.0 * s,
        94.0 * s,
        28.0 * s,
    ]
}

fn confirm_button(layout: &Layout) -> Rect {
    let [x, y, w, _] = layout.detail;
    let s = layout.scale;
    [x + w - 132.0 * s, y + 220.0 * s, 115.0 * s, 25.0 * s]
}

fn relation_button(layout: &Layout, id: NodeId, incoming: bool, index: usize) -> Rect {
    let [x, _, w, h] = layout.link(index % 3, 0);
    let start = if incoming || matches!(card(id).requires, Prerequisites::All([])) {
        248.0
    } else {
        302.0
    };
    let y = layout.detail[1] + (start + (index / 3) as f32 * 21.0) * layout.scale;
    [x, y, w, h]
}

pub(super) fn draw(
    canvas: &mut Canvas,
    layout: &Layout,
    book: &super::View,
    cursor: Option<PhysicalPosition<f64>>,
    lookup: &Lookup,
    controls: crate::bindings::Bindings,
    has_field: bool,
) {
    let view = &book.farming;
    let s = layout.scale;
    let [x, _, _, _] = layout.sidebar;
    canvas.text(
        x + 10.0 * s,
        layout.graduation_heading(),
        "工业化准备",
        ACTIVE,
    );
    let [gx, gy, _, _] = layout.graduation(0);
    for (index, id) in view.milestones().enumerate() {
        canvas.text(
            gx + 4.0 * s,
            gy + (index as f32 * 14.0) * s,
            card(id).title,
            if view.done(id) {
                theme::COMPLETE
            } else {
                MUTED
            },
        );
    }
    if has_field {
        button(canvas, layout.field_button(0), "定位田块", false);
    } else {
        let [x, y, _, _] = layout.field_button(0);
        canvas.text(x + 8.0 * s, y + 8.0 * s, "暂无可定位田块", MUTED);
    }
    button(canvas, layout.field_button(1), "查种源", false);
    graph::draw_legend(canvas, layout, false);
    let hover = cursor
        .filter(|_| !view.modal_open())
        .and_then(|p| hovered_card(layout, book, p));
    let visible = |id| view.shown(id, book.favorites_only);
    graph::draw_routes(canvas, layout, book, ROUTES, hover, visible);
    for card in CARDS.iter().filter(|card| visible(card.id)) {
        let area = card.area(layout, book);
        if layout.node_fits(area) {
            graph::draw_card(
                canvas,
                layout,
                area,
                (card.title, card.icon(), card.style.frame()),
                graph::CardState {
                    active: hover == Some(card.id),
                    bright: graph::bright(ROUTES, hover, card.id),
                    done: view.done(card.id),
                    favorite: has_task(view.favorites, card.id),
                    label_min_scale: if hover == Some(card.id) || view.revealed.count_ones() <= 5 {
                        0.75
                    } else {
                        0.0
                    },
                },
            );
        }
    }
    if book.favorites_only && view.revealed & view.favorites == 0 {
        let [x, y, _, _] = layout.graph_area();
        canvas.text(x + 10.0 * s, y + 8.0 * s, "这一章还没有收藏", MUTED);
    }
    let Some(selected) = view.card.filter(|&id| view.revealed(id)).map(card) else {
        return;
    };
    draw_detail(canvas, layout, book, selected, cursor, lookup, controls);
}

fn draw_detail(
    canvas: &mut Canvas,
    layout: &Layout,
    book: &super::View,
    card: &Card,
    cursor: Option<PhysicalPosition<f64>>,
    lookup: &Lookup,
    controls: crate::bindings::Bindings,
) {
    let view = &book.farming;
    let s = layout.scale;
    let achieved = view.done(card.id);
    let status = if achieved { "已完成" } else { "待完成" };
    graph::draw_detail_header(
        canvas,
        layout,
        (
            card.title,
            card.icon(),
            card.style.frame(),
            &controls.world_prompt(card.note),
        ),
        (status, if achieved { theme::COMPLETE } else { MUTED }),
    );
    let [x, y, w, _] = layout.detail;
    canvas.scale = s * 0.84;
    wrapped(
        canvas,
        [x + 16.0 * s, y + 111.0 * s, w - 32.0 * s, 0.0],
        card.proof,
        MUTED,
    );
    canvas.scale = s;
    if let Some(&item) = items(card.id).get(view.selected_item) {
        let name = crate::catalog_data::chinese_name(item).unwrap_or_else(|| item.label());
        canvas.text(x + 16.0 * s, y + 166.0 * s, name, ACTIVE);
    }
    for (index, &item) in items(card.id).iter().enumerate() {
        let slot = item_slot(layout, index);
        graph::draw_item(
            canvas,
            slot,
            item,
            index == view.selected_item || cursor.is_some_and(|p| inside(slot, p)),
            false,
        );
    }
    for (tab, action) in [(Tab::Obtain, "查获取"), (Tab::Uses, "查用途")] {
        if view.guide_target(lookup, tab).is_some() {
            let label = format!("{}  {action}", controls.caption(tab.binding()));
            button(canvas, guide_button(layout, tab), &label, false);
        }
    }
    if card.id == NodeId::Research && !achieved {
        button(canvas, confirm_button(layout), "了解研究", false);
    }
    for (other, incoming, index) in view.relations(card.id, book.favorites_only) {
        let area = relation_button(layout, card.id, incoming, index);
        if index == 0 {
            let caption = match (incoming, card.requires) {
                (false, _) => "接续",
                (true, Prerequisites::Any(_)) => "前序满足其一",
                (true, Prerequisites::All(ids)) if ids.len() > 1 => "前序全部完成",
                (true, _) => "前序",
            };
            canvas.text(x + 16.0 * s, area[1] - 19.0 * s, caption, MUTED);
        }
        button(
            canvas,
            area,
            self::card(other).title,
            cursor.is_some_and(|p| inside(area, p)),
        );
        if view.done(other) {
            let [x, y, _, h] = area;
            canvas.rect(
                x + 2.0 * s,
                y + 3.0 * s,
                2.0 * s,
                h - 6.0 * s,
                theme::COMPLETE,
            );
        }
    }
    super::task_footer(
        canvas,
        layout,
        has_task(view.favorites, card.id),
        book.allow_cheats && !achieved,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::handbook::{Chapter, Click, center, click_at};

    fn point(area: Rect) -> PhysicalPosition<f64> {
        let [x, y] = center(area);
        PhysicalPosition::new(x as f64, y as f64)
    }

    fn book() -> super::super::View {
        let mut book = super::super::View {
            chapter: Chapter::Farming,
            ..Default::default()
        };
        book.reset();
        book
    }

    fn flags(ids: &[NodeId]) -> u128 {
        ids.iter().fold(0, |mask, &id| mask | task_bit(id))
    }

    #[test]
    fn approved_radial_grid_is_square_and_both_fit_modes_only_use_revealed_cards() {
        use NodeId::*;
        assert_eq!(CARDS.len(), 83);
        assert_eq!(ROUTES.len(), 82);
        let roots = [Bench, Sickle, DryRack, StoneStove, Compost];
        assert_eq!(reveal(0), flags(&roots));
        assert_eq!(reveal(u128::MAX).count_ones() as usize, CARDS.len());
        assert_eq!(
            reveal(flags(&[Bench])) & flags(&[StoneChest, GlassCasting]),
            flags(&[StoneChest])
        );
        assert_ne!(reveal(flags(&[Bench, Kiln])) & task_bit(GlassCasting), 0);
        for side in [StoneChest, GlassCasting] {
            assert!(!NodeId::GRADUATION.contains(&side));
        }
        let kiln_and_oven = reveal(flags(&[Bench, BakeOven, Kiln]));
        assert_eq!(
            kiln_and_oven & flags(&[Oven, Pastry, Warm]),
            flags(&[Oven, Pastry, Warm])
        );
        for (id, cell) in [
            (Bench, [-8, 0]),
            (StoneChest, [-13, 0]),
            (GlassCasting, [0, 10]),
            (Research, [17, 0]),
            (Paper, [2, 1]),
            (ResearchDesk, [2, -1]),
            (Press, [-10, 5]),
            (Spindle, [-6, 5]),
            (Branch, [17, 7]),
            (Zones, [17, 12]),
            (Paddy, [0, -16]),
        ] {
            assert_eq!(card(id).cell, cell);
        }
        let progress = StoneAgeProgress::default();
        for size in [(640, 480), (1280, 720), (1440, 900)] {
            let layout = Layout::new(size);
            let mut view = book();
            view.frame_home(size);
            let initial = (view.center, view.zoom);
            for id in roots {
                let cursor = point(card(id).area(&layout, &view));
                assert_eq!(
                    click_at(size, cursor, &view, &progress),
                    Click::Farming(Pick::Card(id))
                );
            }
            view.farming.update(flags(&[Paper, Root, Zones]));
            view.fit(size, &progress);
            assert_eq!((view.center, view.zoom), initial);
            view.farming.apply(Pick::Card(Paper));
            assert!(!view.farming.modal_open());
            view.farming.favorites |= task_bit(Zones);
            view.favorites_only = true;
            assert!(view.farming.bounds(true).is_none());

            view.favorites_only = false;
            view.farming.update(u128::MAX);
            view.fit(size, &progress);
            for card in CARDS {
                let cursor = point(card.area(&layout, &view));
                assert_eq!(
                    click_at(size, cursor, &view, &progress),
                    Click::Farming(Pick::Card(card.id))
                );
            }
            let [x, y] = layout.chart_point(&view, [0.0, 0.0]);
            let dx = layout.chart_point(&view, [map::STEP, 0.0])[0] - x;
            let dy = layout.chart_point(&view, [0.0, map::STEP])[1] - y;
            assert!((dx - dy).abs() < 0.001);
        }
    }

    #[test]
    fn farm_research_requires_both_achievements_and_one_confirmation() {
        use NodeId::*;
        let mut view = book();
        for prepared in [Paper, ResearchDesk] {
            view.farming.update(flags(&[Bench, prepared]));
            assert!(!view.farming.revealed(Research));
        }
        let prepared = flags(&[Bench, Paper, ResearchDesk, Branch]);
        view.farming.update(prepared);
        assert!(view.farming.revealed(Research));
        assert!(!view.farming.revealed(Branch));
        assert!(!view.farming.revealed(Zones));
        assert!(!view.farming.crop_route_visible(CropKind::Wheat));
        view.farming.apply(Pick::Card(Research));
        let size = (1280, 720);
        let layout = Layout::new(size);
        let confirm = point(confirm_button(&layout));
        let progress = StoneAgeProgress::default();
        assert_eq!(
            click_at(size, confirm, &view, &progress),
            Click::Farming(Pick::ConfirmResearch)
        );
        assert_eq!(
            view.farming
                .relations(Research, false)
                .filter(|entry| !entry.1)
                .count(),
            0,
        );
        view.farming.update(prepared | task_bit(Research));
        assert!(view.farming.revealed(Zones));
        assert!(view.farming.crop_route_visible(CropKind::Wheat));
        assert_eq!(
            view.farming
                .relations(Research, false)
                .filter(|entry| !entry.1)
                .count(),
            10,
        );
        assert_ne!(
            click_at(size, confirm, &view, &progress),
            Click::Farming(Pick::ConfirmResearch)
        );
    }

    #[test]
    fn alternative_sources_reveal_the_same_supply_and_lighting_cards() {
        use NodeId::*;
        let reach = flags(&[
            Bench,
            GateCore,
            Tank,
            Paper,
            ResearchDesk,
            Research,
            WaterwheelStudy,
            Wheel,
        ]);
        assert!(!has_task(reveal(reach), Supply));
        for source in [Dam, Ground, Lift] {
            assert!(has_task(reveal(reach | task_bit(source)), Supply));
        }
        let reach = flags(&[Bench, StoneStove, Press]);
        assert!(!has_task(reveal(reach), Lamp));
        for fuel in [AnimalOil, Oil] {
            assert!(has_task(reveal(reach | task_bit(fuel)), Lamp));
        }
    }

    #[test]
    fn early_handoff_evidence_appears_before_the_route_and_only_once() {
        use NodeId::*;
        let mut view = book();
        view.farming.update(flags(&[CoalOut]));
        assert!(!view.farming.revealed(CoalOut));
        assert_eq!(view.farming.milestones().collect::<Vec<_>>(), [CoalOut]);
        view.farming.update(flags(&[Bench, Kiln, Pit, CoalOut]));
        assert!(view.farming.revealed(CoalOut));
        assert_eq!(
            view.farming
                .milestones()
                .filter(|&id| id == CoalOut)
                .count(),
            1
        );
    }

    #[test]
    fn every_related_card_clears_the_footer_and_keeps_its_click_target() {
        for size in [(640, 480), (1280, 720), (2304, 1440)] {
            let layout = Layout::new(size);
            let mut view = book();
            view.farming.update(u128::MAX);
            for card in CARDS {
                view.farming.apply(Pick::Card(card.id));
                for (id, incoming, i) in view.farming.relations(card.id, false) {
                    let rect = relation_button(&layout, card.id, incoming, i);
                    assert!(rect[1] + rect[3] < layout.favorite()[1], "{:?}", card.id);
                    assert_eq!(
                        view.farming.click(&layout, &view, point(rect)),
                        Some(Pick::Card(id))
                    );
                }
            }
        }
    }

    #[test]
    fn recipe_and_related_navigation_keep_the_map_position() {
        let size = (1280, 720);
        let layout = Layout::new(size);
        let progress = StoneAgeProgress::default();
        let mut book = book();
        book.farming.update(u128::MAX);
        book.fit(size, &progress);
        let cursor = point(card(NodeId::Mill).area(&layout, &book));
        book.zoom_at(size, cursor, 1.0);
        let saved = (book.center, book.zoom);
        book.farming.apply(Pick::Card(NodeId::Mill));
        let mut lookup = Lookup::default();
        lookup.sync(&engine_core::Game::stone_age_world(1122));
        for tab in [Tab::Obtain, Tab::Uses] {
            assert_eq!(
                click_at(size, point(guide_button(&layout, tab)), &book, &progress),
                Click::Farming(Pick::Guide(tab)),
            );
            assert_eq!(
                book.farming.guide_target(&lookup, tab),
                Some(Item::WaterMill)
            );
            lookup.open(Item::WaterMill, tab);
            lookup.close();
        }
        assert_eq!(
            click_at(
                size,
                point(relation_button(&layout, NodeId::Mill, true, 0)),
                &book,
                &progress
            ),
            Click::Farming(Pick::Card(NodeId::Research)),
        );
        assert_eq!(book.farming.card, Some(NodeId::Mill));
        assert!(book.farming.key(KeyCode::Escape));
        assert_eq!((book.center, book.zoom), saved);
    }
}
