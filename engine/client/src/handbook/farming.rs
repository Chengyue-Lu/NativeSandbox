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

pub(super) const START_CENTER: [f32; 2] = [-438.0, -20.0];
const SIDE_ROUTE: [f32; 4] = [0.36, 0.60, 0.79, 1.0];

struct Group {
    name: &'static str,
    cards: &'static [Card],
}

struct Card {
    id: NodeId,
    title: &'static str,
    condition: &'static str,
    steps: &'static str,
    frame: TaskFrame,
    proof: Proof,
    items: &'static [Item],
}

#[derive(Clone, Copy)]
enum Proof {
    GrainTransfer,
    CabinetPlaced,
    WheelParts,
    TurningWheel,
    DrivenLoad,
    MilledFlour,
    AssistedWork,
    TankPlaced,
    GravityFill,
    LiftedFill,
    WaterSupply,
    SmallKilnBricks,
    MoldCarved,
    IronSample,
    Harvest,
    Scythe,
    WheatSheaf,
    Thresh,
    WinnowedSeeds,
    ResearchDesk,
    FlowNote,
    WaterwheelStudy,
    FiberPaper,
    CottonThread,
    WovenCloth,
    InstalledFilter,
    CaneJuice,
    RawSugar,
    PeanutOil,
    Sow,
    Stock,
    JarStorage,
    FiredGrainJar,
    BakedBread,
    BakedPastry,
    PlacedCart,
    HauledCart,
    Bench,
    Power,
    Timber,
    SiftedFlour,
    WetMill,
    Irrigation,
    IrrigationZones,
    PlumbedTrough,
    WorkingDam,
    Tailwater,
    MotherLiquid,
    FertilizedSoil,
    WarmCrop,
    BrickPit,
    LargeCharcoal,
    Stove,
    Waterskin,
    DurableWaterskin,
    WoolCoat,
    Manure,
    LargeKiln,
    LargeKilnBricks,
    AssistedKilnBatch,
    Kitchen,
    Meal,
    DriedFood,
    Cellar,
    WorkshopShelter,
    AnimalOil,
    OilLamp,
    PavingBricks,
    Road,
    MixedBrickMud,
    CoalWaymarker,
    MortaredWall,
    CopperWoodwork,
    FilledMold,
    Dryer,
    Demold,
    CellarFood,
    MealBox,
    Cheese,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    Card(NodeId),
    Item(usize),
    Guide(Tab),
    Back,
}

#[derive(Default)]
pub(crate) struct View {
    card: Option<NodeId>,
    selected_item: usize,
}

impl View {
    pub(crate) fn apply(&mut self, pick: Pick) {
        match pick {
            Pick::Card(id) => {
                self.card = Some(id);
                self.selected_item = 0;
            }
            Pick::Item(index) => self.selected_item = index,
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
            KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                if let Some((card, _)) = self.selected_card()
                    && !card.items.is_empty()
                {
                    let count = card.items.len();
                    let step = if key == KeyCode::ArrowRight {
                        1
                    } else {
                        count - 1
                    };
                    self.selected_item = (self.selected_item + step) % count;
                }
            }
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
        let &item = self.selected_card()?.0.items.get(self.selected_item)?;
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
            let (card, _) = self.selected_card()?;
            if let Some(index) =
                (0..card.items.len()).find(|&index| inside(item_slot(layout, index), cursor))
            {
                return Some(Pick::Item(index));
            }
            return [Tab::Obtain, Tab::Uses]
                .into_iter()
                .find(|&tab| !card.items.is_empty() && inside(guide_button(layout, tab), cursor))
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
        .flat_map(|group| group.cards.iter().map(|card| (card, group.name)))
}

fn graduation_cards() -> impl Iterator<Item = &'static Card> {
    all_cards()
        .map(|(card, _)| card)
        .filter(|card| matches!(card.frame, TaskFrame::Graduation))
}

pub(super) fn graduation_progress(progress: &StoneAgeProgress) -> (usize, usize) {
    graduation_cards().fold((0, 0), |(done, total), card| {
        let achieved = status(card.proof, progress, None);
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

fn item_slot(layout: &Layout, index: usize) -> Rect {
    let [x, y, _, h] = layout.detail;
    let s = layout.scale;
    [
        x + (16.0 + 33.0 * index as f32) * s,
        y + h - 81.0 * s,
        28.0 * s,
        28.0 * s,
    ]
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

fn status(
    proof: Proof,
    progress: &StoneAgeProgress,
    waterwheel_study: Option<engine_core::research::Status>,
) -> bool {
    match proof {
        Proof::CabinetPlaced => progress.first_grain_cabinet.is_some(),
        Proof::WheelParts => {
            progress.first_wheel_hub.is_some() && progress.first_axle_built.is_some()
        }
        Proof::TurningWheel => progress.first_turning_wheel.is_some(),
        Proof::DrivenLoad => progress.first_driven_load.is_some(),
        Proof::MilledFlour => progress.first_milled_flour.is_some(),
        Proof::AssistedWork => progress.first_assisted_work.is_some(),
        Proof::TankPlaced => progress.first_water_tank.is_some(),
        Proof::GravityFill => progress.first_gravity_fill.is_some(),
        Proof::LiftedFill => progress.first_lifted_fill.is_some(),
        Proof::WaterSupply => {
            progress.first_gravity_fill.is_some() || progress.first_lifted_fill.is_some()
        }
        Proof::SmallKilnBricks => {
            progress.first_small_kiln_bricks.is_some() && progress.first_refractory_bricks.is_some()
        }
        Proof::MoldCarved => progress.first_mold_carved.is_some(),
        Proof::IronSample => progress.first_iron_sample.is_some(),
        Proof::GrainTransfer => progress.first_grain_transfer,
        Proof::Harvest => progress.first_harvest.is_some(),
        Proof::Scythe => progress.first_scythe_harvest.is_some(),
        Proof::WheatSheaf => progress.first_wheat_sheaf.is_some(),
        Proof::Thresh => progress.first_wheat_threshed.is_some(),
        Proof::WinnowedSeeds => progress.first_seed_winnowed.is_some(),
        Proof::ResearchDesk => progress.first_research_desk || progress.first_farm_study,
        Proof::FlowNote => waterwheel_study.is_some(),
        Proof::WaterwheelStudy => waterwheel_study == Some(engine_core::research::Status::Complete),
        Proof::FiberPaper => progress.first_fiber_paper.is_some(),
        Proof::CottonThread => progress.first_cotton_thread.is_some(),
        Proof::WovenCloth => progress.first_woven_cloth.is_some(),
        Proof::InstalledFilter => progress.first_installed_filter.is_some(),
        Proof::CaneJuice => progress.first_cane_juice.is_some(),
        Proof::RawSugar => progress.first_raw_sugar.is_some(),
        Proof::PeanutOil => progress.first_peanut_oil.is_some(),
        Proof::Sow => progress.first_sown.is_some(),
        Proof::Stock => progress.first_grain_storage.is_some(),
        Proof::JarStorage => progress.first_grain_jar_storage.is_some(),
        Proof::FiredGrainJar => progress.first_fired_grain_jar.is_some(),
        Proof::BakedBread => progress.first_baked_bread.is_some(),
        Proof::BakedPastry => progress.first_baked_pastry.is_some(),
        Proof::PlacedCart => progress.first_cart_placed.is_some(),
        Proof::HauledCart => progress.first_cart_hauled.is_some(),
        Proof::Bench => progress.first_advanced_workbench.is_some(),
        Proof::Power => progress.first_powered_product.is_some(),
        Proof::Timber => progress.first_timber_product.is_some(),
        Proof::SiftedFlour => progress.first_sifted_flour.is_some(),
        Proof::WetMill => progress.first_wet_mill.is_some(),
        Proof::Irrigation => progress.first_sprinkler_delivery.is_some(),
        Proof::IrrigationZones => progress.first_irrigation_zones.is_some(),
        Proof::PlumbedTrough => progress.first_plumbed_trough.is_some(),
        Proof::WorkingDam => progress.first_operating_dam.is_some(),
        Proof::Tailwater => progress.first_used_tailwater.is_some(),
        Proof::MotherLiquid => progress.first_fertilizer_vat.is_some(),
        Proof::FertilizedSoil => progress.first_fertilized_soil.is_some(),
        Proof::WarmCrop => progress.first_warmed_crop.is_some(),
        Proof::BrickPit => progress.first_brick_charcoal_pit.is_some(),
        Proof::LargeCharcoal => progress.first_large_charcoal.is_some(),
        Proof::Stove => progress.first_stove_job.is_some(),
        Proof::Waterskin => progress.drank_from_waterskin,
        Proof::DurableWaterskin => progress.drank_from_durable_waterskin,
        Proof::WoolCoat => progress.wore_wool_coat,
        Proof::Manure => progress.first_manure.is_some(),
        Proof::LargeKiln => progress.first_large_kiln.is_some(),
        Proof::LargeKilnBricks => progress.first_large_kiln_bricks.is_some(),
        Proof::AssistedKilnBatch => progress.first_assisted_kiln_batch.is_some(),
        Proof::Kitchen => progress.first_kitchen_table.is_some(),
        Proof::Meal => progress.first_homestyle_meal.is_some(),
        Proof::DriedFood => progress.first_dried_food.is_some(),
        Proof::Cellar => progress.first_cellar_shelf.is_some(),
        Proof::WorkshopShelter => progress.first_workshop_shelter.is_some(),
        Proof::AnimalOil => progress.first_rendered_animal_oil.is_some(),
        Proof::OilLamp => progress.first_lit_oil_lamp.is_some(),
        Proof::PavingBricks => progress.first_paving_bricks.is_some(),
        Proof::Road => progress.first_paved_road.is_some(),
        Proof::MixedBrickMud => progress.first_mixed_brick_mud.is_some(),
        Proof::CoalWaymarker => progress.first_coal_waymarker.is_some(),
        Proof::MortaredWall => progress.first_mortared_wall.is_some(),
        Proof::CopperWoodwork => progress.first_copper_woodwork.is_some(),
        Proof::FilledMold => progress.first_filled_brick_mold.is_some(),
        Proof::Dryer => progress.first_brick_dryer.is_some(),
        Proof::Demold => progress.first_demolded_bricks.is_some(),
        Proof::CellarFood => progress.first_cellar_food.is_some(),
        Proof::MealBox => progress.first_packed_meal,
        Proof::Cheese => progress.first_fresh_cheese.is_some(),
    }
}

pub(super) fn draw(
    canvas: &mut Canvas,
    layout: &Layout,
    book: &super::View,
    (progress, waterwheel_study): (&StoneAgeProgress, Option<engine_core::research::Status>),
    cursor: Option<PhysicalPosition<f64>>,
    lookup: &Lookup,
    controls: crate::bindings::Bindings,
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
            status(card.proof, progress, waterwheel_study),
        );
    }
    let [x, y, _, _] = layout.board;
    let sequence = "实线  同路线顺序";
    canvas.text(x + 12.0 * s, y + 12.0 * s, sequence, theme::GOLD);
    canvas.text(
        x + 26.0 * s + canvas.text_width(sequence),
        y + 12.0 * s,
        "虚线  选做或替代",
        SIDE_ROUTE,
    );
    let hover = cursor
        .filter(|_| !view.modal_open())
        .and_then(|cursor| hovered_node(layout, book, cursor));
    for route in ROUTES {
        draw_route(canvas, layout, book, route, hover == Some(route.from));
    }
    for group in GROUPS {
        draw_group_heading(canvas, layout, book, group);
    }
    for (card, _) in all_cards() {
        draw_node(
            canvas,
            layout,
            book,
            map::node(card.id),
            card.frame,
            hover == Some(card.id),
            status(card.proof, progress, waterwheel_study),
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
    if let Some((card, group)) = view.selected_card() {
        let links = [Tab::Obtain, Tab::Uses].map(|tab| view.guide_target(lookup, tab).is_some());
        draw_detail(
            canvas,
            layout,
            card,
            group,
            status(card.proof, progress, waterwheel_study),
            view.selected_item,
            links,
            controls,
        );
    }
}

// An optional card may sit above the first main task in the same column.
fn heading_anchor(group: &Group) -> &'static Node {
    group
        .cards
        .iter()
        .map(|card| map::node(card.id))
        .min_by(|a, b| {
            a.point[0]
                .total_cmp(&b.point[0])
                .then_with(|| a.point[1].total_cmp(&b.point[1]))
        })
        .expect("each farming route has an entry")
}

fn draw_group_heading(canvas: &mut Canvas, layout: &Layout, book: &super::View, group: &Group) {
    let [x, y, _, _] = node_area(layout, book, heading_anchor(group));
    let scale = (layout.chart_scale(book.chapter) * book.zoom).min(layout.scale);
    canvas.scale = scale;
    let area = [
        x,
        y - 15.0 * scale,
        canvas.text_width(group.name),
        14.0 * scale,
    ];
    if node_visible(layout, area) {
        canvas.text(area[0], area[1], group.name, ACTIVE);
    }
    canvas.scale = layout.scale;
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
    if h >= 11.0 {
        canvas.scale = scale * 0.92;
        let label_width = canvas.text_width(node.label).min(w - 6.0 * scale);
        canvas.catalog_text(
            [
                x + (w - label_width) * 0.5,
                y + h * 0.5 - 5.0 * canvas.scale,
                label_width,
                h,
            ],
            node.label,
            if done || node.id == NodeId::Start {
                ACTIVE
            } else {
                TEXT
            },
        );
    }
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
    group: &str,
    done: bool,
    selected_item: usize,
    links: [bool; 2],
    controls: crate::bindings::Bindings,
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
    let left = x + 16.0 * s;
    let width = w - 32.0 * s;
    canvas.text(left, y + 11.0 * s, group, MUTED);
    canvas.scale = 1.3 * s;
    canvas.text(left, y + 29.0 * s, card.title, TEXT);
    canvas.scale = s;
    canvas.rect(left, y + 49.0 * s, width, s, theme::LINE);
    let (status, tint) = if done {
        ("已完成", theme::COMPLETE)
    } else {
        ("待完成", MUTED)
    };
    canvas.text(left, y + 64.0 * s, "完成条件", ACTIVE);
    canvas.text(
        x + w - 16.0 * s - canvas.text_width(status),
        y + 64.0 * s,
        status,
        tint,
    );
    let bottom = wrapped(
        canvas,
        [left, y + 84.0 * s, width, 0.0],
        card.condition,
        TEXT,
    );
    let guide_y = bottom + 18.0 * s;
    canvas.text(left, guide_y, "操作指引", ACTIVE);
    wrapped(
        canvas,
        [left, guide_y + 20.0 * s, width, 0.0],
        &controls.world_prompt(card.steps),
        TEXT,
    );
    let Some(&item) = card.items.get(selected_item) else {
        return;
    };
    let item_name = crate::catalog_data::chinese_name(item).unwrap_or_else(|| item.label());
    canvas.text(left, y + h - 101.0 * s, item_name, ACTIVE);
    let choose = "选择物品查询";
    canvas.text(
        x + w - 16.0 * s - canvas.text_width(choose),
        y + h - 101.0 * s,
        choose,
        MUTED,
    );
    for (index, &item) in card.items.iter().enumerate() {
        let slot @ [ix, iy, _, _] = item_slot(layout, index);
        canvas.soft_rect(slot, 3.0 * s, theme::LINE);
        let tint = if index == selected_item {
            theme::SELECTED
        } else {
            theme::SURFACE
        };
        canvas.soft_rect([ix + s, iy + s, 26.0 * s, 26.0 * s], 2.0 * s, tint);
        canvas.catalog_icon([ix + 4.0 * s, iy + 4.0 * s, 20.0 * s, 20.0 * s], item);
    }
    for ((tab, available, pending), ready) in [
        (Tab::Obtain, "查获取", "暂无获取条目"),
        (Tab::Uses, "查用途", "暂无用途条目"),
    ]
    .into_iter()
    .zip(links)
    {
        let area @ [x, y, _, h] = guide_button(layout, tab);
        if ready {
            let label = format!("{}  {available}", controls.caption(tab.binding()));
            button(canvas, area, &label, false);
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
        let roots: Vec<_> = ROUTES
            .iter()
            .filter(|route| route.from == NodeId::Start)
            .map(|route| (route.to, route.side))
            .collect();
        assert_eq!(
            roots,
            [
                (NodeId::Sow, false),
                (NodeId::Bench, false),
                (NodeId::Tank, false),
                (NodeId::StoneStove, false),
                (NodeId::SmallKiln, false),
                (NodeId::Ore, true),
            ]
        );
        for route in ROUTES.iter().filter(|route| route.from != NodeId::Start) {
            assert!(
                GROUPS.iter().any(|group| {
                    group.cards.iter().any(|card| card.id == route.from)
                        && group.cards.iter().any(|card| card.id == route.to)
                }),
                "Cross-route materials are listed on their related item guides"
            );
        }
        assert_eq!(all_cards().count() + 1, NODES.len());
        for (card, _) in all_cards() {
            assert_eq!(map::node(card.id).id, card.id);
        }
        assert_eq!(
            graduation_cards().map(|card| card.id).collect::<Vec<_>>(),
            [NodeId::Stock, NodeId::Power, NodeId::Spray]
        );
        assert!(
            graduation_cards()
                .all(|card| ROUTES.iter().filter(|r| r.to == card.id).all(|r| !r.side))
        );
    }

    #[test]
    fn route_headings_clear_every_card_in_the_entry_column() {
        for group in GROUPS {
            let [x, y] = heading_anchor(group).point;
            for other in NODES
                .iter()
                .filter(|node| node.point[0] == x && node.point[1] < y)
            {
                assert!(
                    y - other.point[1] >= 40.0 + 15.0,
                    "{} overlaps {:?}",
                    group.name,
                    other.id
                );
            }
        }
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
            for group in &GROUPS[..5] {
                let first = &group.cards[0];
                assert_eq!(
                    click_at(
                        size,
                        point(node_area(&layout, &view, map::node(first.id))),
                        &view,
                        &progress,
                    ),
                    Click::Farming(Pick::Card(first.id)),
                    "default view should expose the start of {}",
                    group.name,
                );
            }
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
        view.farming.apply(Pick::Card(NodeId::Cotton));
        assert_eq!(
            view.farming.guide_target(&lookup, Tab::Obtain),
            Some(Item::CottonBoll)
        );
        view.farming.apply(Pick::Item(2));
        assert_eq!(
            view.farming.guide_target(&lookup, Tab::Uses),
            Some(Item::CottonThread)
        );
        view.farming.apply(Pick::Card(NodeId::Mill));
        assert_eq!(
            click_at(
                size,
                point(item_slot(&layout, 1)),
                &view,
                &StoneAgeProgress::default()
            ),
            Click::Farming(Pick::Item(1)),
        );
        view.farming.apply(Pick::Item(1));
        assert_eq!(
            view.farming.guide_target(&lookup, Tab::Uses),
            Some(Item::Wheat)
        );
        assert!(view.farming.key(KeyCode::ArrowLeft));
        assert_eq!(
            view.farming.guide_target(&lookup, Tab::Uses),
            Some(Item::WaterMill)
        );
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
            (NodeId::Saw, Item::WoodTimberMachine),
            (NodeId::StoneStove, Item::StoneStove),
            (NodeId::Waterbag, Item::Waterskin),
            (NodeId::Kitchen, Item::KitchenTable),
            (NodeId::DailyMeal, Item::HomestyleMeal),
            (NodeId::Fertilizer, Item::CompostBin),
        ] {
            view.farming.apply(Pick::Card(id));
            for tab in [Tab::Obtain, Tab::Uses] {
                assert_eq!(view.farming.guide_target(&lookup, tab), Some(item));
            }
        }
    }

    #[test]
    fn fertilizer_card_links_to_raw_compost_and_marks_the_first_vat_delivery() {
        let size = (900, 570);
        let layout = Layout::new(size);
        let mut view = book();
        let mut lookup = Lookup::default();
        lookup.sync(&engine_core::Game::stone_age_world(1122));
        let mut progress = StoneAgeProgress::default();
        view.farming.apply(Pick::Card(NodeId::Fertilizer));
        let pick = click_at(size, point(item_slot(&layout, 1)), &view, &progress);
        assert_eq!(pick, Click::Farming(Pick::Item(1)));
        view.farming.apply(Pick::Item(1));
        for tab in [Tab::Obtain, Tab::Uses] {
            assert_eq!(
                view.farming.guide_target(&lookup, tab),
                Some(Item::RawCompost)
            );
        }
        assert!(!status(Proof::MotherLiquid, &progress, None));
        progress.first_fertilizer_vat = Some(engine_core::BlockPosition([1, 2, 3]));
        assert!(status(Proof::MotherLiquid, &progress, None));
        assert!(!status(Proof::FertilizedSoil, &progress, None));
    }

    #[test]
    fn only_the_machine_output_marks_the_timber_card_complete() {
        let mut progress = StoneAgeProgress::default();
        progress.first_powered_product = Some(engine_core::BlockPosition([1, 2, 3]));
        assert!(!status(Proof::Timber, &progress, None));
        progress.first_timber_product = Some(engine_core::BlockPosition([4, 2, 3]));
        assert!(status(Proof::Timber, &progress, None));
    }
}
