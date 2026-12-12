use std::collections::HashSet;

use engine_core::{StoneAgeProgress, content::Item};
use winit::{dpi::PhysicalPosition, keyboard::KeyCode};

use super::{
    ACTIVE, Canvas, Layout, MUTED, Rect, Route, RouteKind, TaskFrame, button, graph, inside,
    point_bounds, theme,
};
use crate::hud::lookup::{Lookup, Tab};

#[path = "farming_cards.rs"]
mod cards;
#[path = "farming_map.rs"]
mod map;
use cards::CARDS;
use map::{NodeId, ROUTES};

pub(super) const START_CENTER: [f32; 2] = [-545.0, -430.0];

struct Card {
    id: NodeId,
    title: &'static str,
    body: &'static str,
    point: [f32; 2],
    origin: &'static str,
    icon: Item,
    frame: TaskFrame,
    proof: Proof,
    items: &'static [Item],
}

#[derive(Clone, Copy)]
enum Proof {
    Reading,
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
    Favorite,
    Back,
}

#[derive(Default)]
pub(crate) struct View {
    card: Option<NodeId>,
    selected_item: usize,
    favorites: HashSet<NodeId>,
}

impl View {
    pub(crate) fn apply(&mut self, pick: Pick) {
        match pick {
            Pick::Card(id) => {
                self.card = Some(id);
                self.selected_item = 0;
            }
            Pick::Item(index) => self.selected_item = index,
            Pick::Favorite => {
                if let Some(id) = self.card
                    && !self.favorites.remove(&id)
                {
                    self.favorites.insert(id);
                }
            }
            Pick::Guide(_) => {}
            Pick::Back => self.card = None,
        }
    }

    pub(super) fn key(&mut self, key: KeyCode) -> bool {
        let Some(card) = self.card.map(card) else {
            return false;
        };
        match key {
            KeyCode::Escape | KeyCode::Backspace => self.apply(Pick::Back),
            KeyCode::KeyB => self.apply(Pick::Favorite),
            KeyCode::ArrowLeft | KeyCode::ArrowRight if !card.items.is_empty() => {
                let count = card.items.len();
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

    pub(super) fn open_crop_route(&mut self, crop: engine_core::CropKind) -> [f32; 2] {
        use engine_core::CropKind::*;
        let id = match crop {
            Wheat => NodeId::Mill,
            Potato | Soybean => NodeId::WetMill,
            Cotton => NodeId::Cotton,
            SugarCane => NodeId::Cane,
            Peanut => NodeId::Oil,
            Rice | Bean | Cabbage | Carrot | Tomato | Cucumber | Onion | WhiteMushroom
            | Strawberry | Watermelon => NodeId::DailyMeal,
        };
        self.apply(Pick::Card(id));
        card(id).point.map(|axis| -axis)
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
        card(self.card?)
            .items
            .iter()
            .enumerate()
            .find_map(|(index, &item)| inside(layout.item_slot(index), cursor).then_some(item))
    }

    pub(crate) fn guide_target(&self, lookup: &Lookup, tab: Tab) -> Option<Item> {
        let &item = card(self.card?).items.get(self.selected_item)?;
        lookup.has_entries(item, tab).then_some(item)
    }

    pub(super) fn click(
        &self,
        layout: &Layout,
        view: &super::View,
        cursor: PhysicalPosition<f64>,
    ) -> Option<Pick> {
        if let Some(card) = self.card.map(card) {
            if inside(layout.back(), cursor) || !inside(layout.detail, cursor) {
                return Some(Pick::Back);
            }
            if inside(layout.favorite(), cursor) {
                return Some(Pick::Favorite);
            }
            if let Some(index) =
                (0..card.items.len()).find(|&index| inside(layout.item_slot(index), cursor))
            {
                return Some(Pick::Item(index));
            }
            if let Some(tab) = [Tab::Obtain, Tab::Uses]
                .into_iter()
                .find(|&tab| !card.items.is_empty() && inside(guide_button(layout, tab), cursor))
            {
                return Some(Pick::Guide(tab));
            }
            return graph::related_at(layout, ROUTES, card.id, cursor).map(Pick::Card);
        }
        for (index, card) in graduation_cards().enumerate() {
            if inside(layout.graduation(index), cursor) {
                return Some(Pick::Card(card.id));
            }
        }
        hovered_card(layout, view, cursor).map(Pick::Card)
    }
}

fn card(id: NodeId) -> &'static Card {
    &CARDS[id as usize]
}

fn graduation_cards() -> impl Iterator<Item = &'static Card> {
    [NodeId::Stock, NodeId::Spray, NodeId::Power]
        .map(card)
        .into_iter()
}

pub(super) fn graduation_progress(progress: &StoneAgeProgress) -> (usize, usize) {
    graduation_cards().fold((0, 0), |(done, total), card| {
        (
            done + usize::from(status(card.proof, progress, None)),
            total + 1,
        )
    })
}

pub(super) fn bounds() -> [[f32; 2]; 2] {
    point_bounds(
        CARDS
            .iter()
            .map(|card| card.point)
            .chain(ROUTES.iter().flat_map(|route| route.points.iter().copied())),
    )
}

fn hovered_card(
    layout: &Layout,
    view: &super::View,
    cursor: PhysicalPosition<f64>,
) -> Option<NodeId> {
    CARDS.iter().find_map(|card| {
        let area = layout.node(view, card.point);
        ((!view.favorites_only || view.farming.favorites.contains(&card.id))
            && layout.node_fits(area)
            && inside(area, cursor))
        .then_some(card.id)
    })
}

fn guide_button(layout: &Layout, tab: Tab) -> Rect {
    let [x, y, w, _] = layout.detail;
    let s = layout.scale;
    [
        x + w - if tab == Tab::Uses { 111.0 } else { 213.0 } * s,
        y + 151.0 * s,
        94.0 * s,
        28.0 * s,
    ]
}

fn status(
    proof: Proof,
    progress: &StoneAgeProgress,
    waterwheel_study: Option<engine_core::research::Status>,
) -> bool {
    match proof {
        Proof::Reading => false,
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
    has_field: bool,
) {
    let view = &book.farming;
    let s = layout.scale;
    let [x, y, _, _] = layout.sidebar;
    let done = |card: &Card| status(card.proof, progress, waterwheel_study);
    canvas.text(x + 10.0 * s, y + 195.0 * s, "T2 交接", ACTIVE);
    for (index, card) in graduation_cards().enumerate() {
        button(canvas, layout.graduation(index), card.title, done(card));
    }
    if has_field {
        button(canvas, layout.field_button(0), "定位田块", false);
    } else {
        let [x, y, _, _] = layout.field_button(0);
        canvas.text(x + 8.0 * s, y + 8.0 * s, "暂无可定位田块", MUTED);
    }
    button(canvas, layout.field_button(1), "查种源", false);
    graph::draw_legend(canvas, layout, true);
    let hover = cursor
        .filter(|_| !view.modal_open())
        .and_then(|p| hovered_card(layout, book, p));
    let visible = |id| !book.favorites_only || view.favorites.contains(&id);
    graph::draw_routes(canvas, layout, book, ROUTES, hover, visible);
    for card in CARDS.iter().filter(|card| visible(card.id)) {
        let area = layout.node(book, card.point);
        if !layout.node_fits(area) {
            continue;
        }
        let lit = graph::bright(ROUTES, hover, card.id);
        graph::draw_card(
            canvas,
            layout,
            area,
            (card.title, card.icon, card.frame),
            graph::CardState {
                active: hover == Some(card.id),
                bright: lit,
                done: done(card),
                favorite: view.favorites.contains(&card.id),
            },
        );
        if !card.origin.is_empty() && lit {
            let [x, y, w, _] = area;
            canvas.scale = s.min(w / 65.0);
            let label_w = canvas.text_width(card.origin);
            let y = y - 15.0 * canvas.scale;
            if y >= layout.graph_area()[1] {
                let left = x + (w - label_w) * 0.5;
                let pad = 2.0 * canvas.scale;
                canvas.soft_rect(
                    [
                        left - pad,
                        y - pad,
                        label_w + 2.0 * pad,
                        13.0 * canvas.scale,
                    ],
                    pad,
                    theme::BOARD,
                );
                canvas.text(left, y, card.origin, theme::GOLD);
            }
            canvas.scale = s;
        }
    }
    if book.favorites_only && view.favorites.is_empty() {
        let [x, y, _, _] = layout.graph_area();
        canvas.text(x + 10.0 * s, y + 8.0 * s, "这一章还没有收藏", MUTED);
    }
    if let Some(selected) = view.card.map(card) {
        let achieved = done(selected);
        let status_label = if matches!(selected.proof, Proof::Reading) {
            "参考"
        } else if achieved {
            "已完成"
        } else {
            "待完成"
        };
        graph::draw_detail_header(
            canvas,
            layout,
            (
                selected.title,
                selected.icon,
                selected.frame,
                &controls.world_prompt(selected.body),
            ),
            (status_label, if achieved { theme::COMPLETE } else { MUTED }),
        );
        let [x, y, _, _] = layout.detail;
        if let Some(&item) = selected.items.get(view.selected_item) {
            let name = crate::catalog_data::chinese_name(item).unwrap_or_else(|| item.label());
            canvas.text(x + 16.0 * s, y + 135.0 * s, name, ACTIVE);
        }
        for (index, &item) in selected.items.iter().enumerate() {
            let slot = layout.item_slot(index);
            graph::draw_item(
                canvas,
                slot,
                item,
                index == view.selected_item || cursor.is_some_and(|p| inside(slot, p)),
                false,
            );
        }
        for (tab, action) in [(Tab::Obtain, "查获取"), (Tab::Uses, "查用途")] {
            let area @ [x, y, _, _] = guide_button(layout, tab);
            if view.guide_target(lookup, tab).is_some() {
                let label = format!("{}  {action}", controls.caption(tab.binding()));
                button(canvas, area, &label, false);
            } else if !selected.items.is_empty() {
                canvas.text(x + 8.0 * s, y + 9.0 * s, "暂无条目", MUTED);
            }
        }
        graph::draw_related(
            canvas,
            layout,
            ROUTES,
            selected.id,
            |id| card(id).title,
            |id| done(card(id)),
            cursor,
        );
        button(
            canvas,
            layout.favorite(),
            if view.favorites.contains(&selected.id) {
                "取消收藏"
            } else {
                "收藏"
            },
            view.favorites.contains(&selected.id),
        );
    }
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

    #[test]
    fn approved_map_keeps_distinct_connection_types_and_three_existing_goals() {
        let mut visited = HashSet::new();
        for (index, c) in CARDS.iter().enumerate() {
            assert_eq!(index, c.id as usize);
            assert!(visited.insert(c.id));
            assert!(ROUTES.iter().any(|route| route.touches(c.id)), "{:?}", c.id);
        }
        assert_eq!(CARDS.len(), 82);
        assert_eq!(ROUTES.len(), 103);
        assert_eq!(
            ROUTES
                .iter()
                .filter(|r| r.kind == RouteKind::Use && !r.note.is_empty())
                .count(),
            31
        );
        assert_eq!(
            CARDS
                .iter()
                .filter(|c| matches!(c.proof, Proof::Reading))
                .count(),
            5
        );
        assert_eq!(
            graduation_cards().map(|c| c.id).collect::<Vec<_>>(),
            [NodeId::Stock, NodeId::Spray, NodeId::Power]
        );
        assert_eq!(
            CARDS
                .iter()
                .filter(|c| matches!(c.frame, TaskFrame::Graduation))
                .count(),
            3
        );
        let mut saved = serde_json::to_value(StoneAgeProgress::default()).unwrap();
        saved["checkpoints"] =
            serde_json::json!(1u64 << engine_core::StoneAgeTask::TameAnimal as u8);
        let mut progress: StoneAgeProgress = serde_json::from_value(saved).unwrap();
        assert_eq!(graduation_progress(&progress), (0, 3));
        let at = Some(engine_core::BlockPosition([4, 2, 0]));
        progress.first_fired_kiln = at;
        progress.first_pottery = at;
        progress.first_sprinkler_delivery = at;
        assert_eq!(graduation_progress(&progress), (1, 3));
        assert!(!progress.farming_complete());
        progress.first_powered_product = at;
        assert_eq!(graduation_progress(&progress), (2, 3));
        assert!(!progress.farming_complete());
        progress.first_grain_storage = at;
        assert_eq!(graduation_progress(&progress), (3, 3));
        assert!(progress.farming_complete());
    }

    #[test]
    fn nearby_starts_and_goals_are_selectable_and_full_map_exposes_every_card() {
        for size in [(640, 480), (1280, 720), (1440, 900)] {
            let layout = Layout::new(size);
            let progress = StoneAgeProgress::default();
            let mut view = book();
            for id in [NodeId::Bench, NodeId::Paper, NodeId::Tank] {
                let button = point(layout.node(&view, card(id).point));
                assert_eq!(
                    click_at(size, button, &view, &progress),
                    Click::Farming(Pick::Card(id))
                );
            }
            for (index, goal) in graduation_cards().enumerate() {
                assert_eq!(
                    click_at(size, point(layout.graduation(index)), &view, &progress),
                    Click::Farming(Pick::Card(goal.id)),
                );
            }
            view.fit(size);
            for c in CARDS {
                let area = layout.node(&view, c.point);
                assert_eq!(
                    click_at(size, point(area), &view, &progress),
                    Click::Farming(Pick::Card(c.id)),
                    "full map should show {:?}",
                    c.id,
                );
            }
        }
    }

    #[test]
    fn guide_and_neighbor_navigation_keep_the_camera_and_selected_card() {
        let size = (1280, 720);
        let layout = Layout::new(size);
        let mut view = book();
        let mut lookup = Lookup::default();
        lookup.sync(&engine_core::Game::stone_age_world(1122));
        view.fit(size);
        let cursor = point(layout.node(&view, card(NodeId::Mill).point));
        view.zoom_at(size, cursor, 1.0);
        let saved = (view.center, view.zoom);
        view.farming.apply(Pick::Card(NodeId::Mill));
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
            assert_eq!(
                view.farming.guide_target(&lookup, tab),
                Some(Item::WaterMill)
            );
            lookup.open(Item::WaterMill, tab);
            lookup.close();
            assert_eq!(view.farming.card, Some(NodeId::Mill));
            assert_eq!((view.center, view.zoom), saved);
        }
        let predecessor = view.farming.click(&layout, &view, point(layout.link(0, 0)));
        assert!(matches!(predecessor, Some(Pick::Card(_))));
        view.farming.apply(predecessor.unwrap());
        view.farming.apply(Pick::Favorite);
        assert!(view.farming.favorites.contains(&view.farming.card.unwrap()));
        assert!(view.farming.key(KeyCode::Escape));
        assert_eq!((view.center, view.zoom), saved);
        assert!(!view.farming.modal_open());
    }
}
