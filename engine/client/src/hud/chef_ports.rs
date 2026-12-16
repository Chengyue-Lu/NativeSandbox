//! One set of hit boxes for real inputs and their contents. Kitchen storage
//! remains separate. The board's existing inset is the only board slot.
use super::book::caption;
use super::*;
use kitchen::{Fixture, Inlet, Port, PortKind as Kind, SlotView, Source};
type Hover = Option<(Stack, super::super::InventorySlot)>;

pub(super) struct Cell {
    pub rect: Rect,
    pub port: Port,
    pub caption: Option<Rect>,
    pub text: String,
}

fn cell(r: Rect, p: Port) -> Cell {
    Cell {
        rect: r,
        port: p,
        caption: None,
        text: String::new(),
    }
}
fn labelled(l: &Layout, p: Port, x: f32, y: f32, w: f32, text: String) -> Cell {
    Cell {
        rect: l.rect(x, y, w, w),
        caption: Some(l.rect(x - 7., y + w, w + 14., 16.)),
        port: p,
        text,
    }
}

pub(super) fn group<'a>(game: &'a Game, panel: Panel) -> Option<(Inlet<'a>, Vec<SlotView>)> {
    let player = game.survival()?;
    let room = player.chef_room(panel.anchor);
    if panel.practice_menu
        || room.is_some_and(|r| {
            r.lesson().is_some()
                || r.active_mode().is_some()
                || r.served().is_some()
                || r.waiting_servings() > 0
        })
    {
        return None;
    }
    if panel.planning_challenge {
        return Some((
            Inlet::Challenge(panel.recipe),
            player.chef_challenge_inputs(panel.anchor),
        ));
    }
    let at = panel.part.unwrap_or(panel.anchor);
    if player.chef_preparation(at).is_some()
        || player.rolling_board(at).is_some_and(|r| r.waiting > 0)
        || room.is_some_and(|r| r.is_cutting(at))
    {
        return None;
    }
    let site = Fixture::at(game.world(), at);
    let mount = player
        .chef_connection(game.world(), panel.anchor)
        .devices
        .iter()
        .find(|d| d.at == at)
        .and_then(|d| d.grill);
    if site == Some(Fixture::Grill) && mount.is_none() {
        return None;
    }
    let current = room.and_then(|r| r.job(at));
    let form = current.map_or(Inlet::idle(site, mount), Inlet::Running);
    Some((form, player.chef_inputs(at)))
}

fn challenge_pitch(n: usize) -> f32 {
    (310. / n.max(1) as f32).min(42.)
}
fn position(l: &Layout, form: Inlet<'_>, slots: &[SlotView]) -> Vec<Cell> {
    let ports = form.ports(slots);
    let n = ports.len();
    match form {
        Inlet::Challenge(_) => ports
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let pitch = challenge_pitch(n);
                let x = 472. + (i as f32 - n as f32 * 0.5) * pitch;
                cell(l.rect(x, 382., pitch - 2., 33.), p)
            })
            .collect(),
        Inlet::Running(_) => {
            let mut col = 0;
            ports
                .into_iter()
                .map(|p| {
                    if p.kind == Kind::Fuel {
                        return cell(l.rect(397., 288., 30., 30.), p);
                    }
                    let x = 311. + col as f32 * 37.;
                    col += 1;
                    cell(l.rect(x, 338., 34., 34.), p)
                })
                .collect()
        }
        Inlet::Idle(Some(Fixture::Board)) => ports
            .into_iter()
            .take(1)
            .map(|p| cell(cut_slot(l), p))
            .collect(),
        Inlet::Skewers | Inlet::Idle(Some(Fixture::Stew | Fixture::Oven | Fixture::Grill)) => {
            let main = ports
                .iter()
                .filter(|p| !matches!(p.kind, Kind::Fuel | Kind::Vessel | Kind::Tool))
                .count();
            let mut col = 0;
            ports
                .into_iter()
                .map(|p| match p.kind {
                    Kind::Fuel => cell(l.rect(397., 288., 30., 30.), p),
                    Kind::Tool | Kind::Vessel => {
                        let tag = match p.hint {
                            Some(Item::BakingTray) => "烤盘",
                            Some(Item::Ramekin) => "烤盅",
                            Some(Item::DinnerPlate) => "餐盘",
                            _ => p.kind.label(),
                        }
                        .to_string();
                        let x = if p.kind == Kind::Tool { 405. } else { 315. };
                        Cell {
                            rect: l.rect(x, 342., 36., 36.),
                            caption: Some(l.rect(x + 37., 343., 43., 33.)),
                            port: p,
                            text: tag,
                        }
                    }
                    _ => {
                        if main > 4 {
                            let i = col;
                            col += 1;
                            return cell(
                                l.rect(
                                    361. + (i % 3) as f32 * 35.,
                                    201. + (i / 3) as f32 * 35.,
                                    32.,
                                    32.,
                                ),
                                p,
                            );
                        }
                        let x = 413. - main as f32 * 19. + col as f32 * 38.;
                        col += 1;
                        let y = if matches!(form, Inlet::Idle(Some(Fixture::Oven))) {
                            240.
                        } else {
                            222.
                        };
                        cell(l.rect(x, y, 35., 35.), p)
                    }
                })
                .collect()
        }
        Inlet::Idle(_) => {
            let count = ports.iter().filter(|p| p.kind != Kind::Vessel).count();
            let mut i = 0;
            ports
                .into_iter()
                .map(|p| {
                    if p.kind == Kind::Vessel {
                        return Cell {
                            rect: l.rect(311., 338., 34., 34.),
                            caption: Some(l.rect(347., 338., 58., 32.)),
                            port: p,
                            text: "盛器".into(),
                        };
                    }
                    let tag = p.label().to_owned();
                    let (x, y, w) = if count > 3 {
                        (
                            318. + (i % 3) as f32 * 54.,
                            210. + (i / 3) as f32 * 54.,
                            36.,
                        )
                    } else {
                        (417. - count as f32 * 25. + i as f32 * 50., 249., 39.)
                    };
                    i += 1;
                    labelled(l, p, x, y, w, tag)
                })
                .collect()
        }
    }
}
fn draw_cells(l: &Layout, c: &mut Canvas, slots: &[SlotView], cells: &[Cell], hovered: &mut Hover) {
    for v in cells {
        let r = v.rect;
        let shown = v.port.source.and_then(|i| slots.get(i));
        if let Some(part) = shown.and_then(|v| v.portion) {
            case::part(l, c, r, part, false);
        } else {
            l.stack(c, r, shown.map(|v| v.stack), true);
            if shown.is_none() {
                let ghost = match v.port.kind {
                    Kind::Fuel => Some(Item::Charcoal),
                    Kind::Tool => Some(Item::FilterCloth),
                    Kind::Vessel => v.port.hint.or(Some(Item::DinnerPlate)),
                    Kind::Liquid => v.port.hint.or(Some(Item::BoiledWaterCup)),
                    _ => v.port.hint,
                };
                if let Some(item) = ghost {
                    let [x, y, w, h] = r;
                    book::icon(
                        c,
                        [x + 3. * l.s, y + 3. * l.s, w - 6. * l.s, h - 6. * l.s],
                        item,
                    );
                    c.rect(
                        x + 2. * l.s,
                        y + 2. * l.s,
                        w - 4. * l.s,
                        h - 4. * l.s,
                        [SLOT_SELECTED[0], SLOT_SELECTED[1], SLOT_SELECTED[2], 0.68],
                    );
                }
            }
            if let Some(s) = shown
                && l.over(r)
            {
                *hovered = Some((
                    s.stack,
                    super::super::InventorySlot::Container(v.port.source.unwrap()),
                ));
            }
        }
        if v.port.count > 1
            || (v.port.exact_quantity()
                && v.port.hint.is_some()
                && v.port.limit > 1
                && v.port.limit < 10)
        {
            let [x, y, w, h] = r;
            let n = if v.port.limit < 10 && v.port.exact_quantity() {
                format!("{}/{}", v.port.count, v.port.limit)
            } else {
                v.port.count.to_string()
            };
            let width = c.text_width(&n) + 4. * l.s;
            c.rect(
                x + w - width,
                y + h - 13. * l.s,
                width,
                13. * l.s,
                [0.05, 0.09, 0.07, 0.91],
            );
            c.text(x + w - width + 2. * l.s, y + h - 12. * l.s, &n, WHITE);
        }
        if let Some(label) = v.caption {
            let wood = label[1] >= r[1] + r[3] - 0.5;
            if wood {
                let mut centered = label;
                let old = c.scale;
                c.scale *= 0.91;
                let w = c.text_width(&v.text);
                c.scale = old;
                centered[0] += (label[2] - w).max(0.) * 0.5;
                centered[2] = centered[2].max(w + 2.);
                c.rect(
                    label[0] + 2. * l.s,
                    label[1],
                    label[2] - 4. * l.s,
                    label[3],
                    [0.074, 0.068, 0.045, 0.92],
                );
                caption(c, centered, &v.text, WHITE, 0.91, false);
            } else {
                caption(c, label, &v.text, INK, 0.96, false);
            }
        }
    }
}
// The two shelves share one physical set of hit boxes with the renderer.
fn shelf_cell(l: &Layout, i: usize) -> Rect {
    l.rect(
        372. + 78. * (i % 3) as f32,
        217. + 76. * (i / 3) as f32,
        42.,
        42.,
    )
}

pub(super) fn draw_shelf(
    l: &Layout,
    c: &mut Canvas,
    cells: kitchen::ShelfView,
    hovered: &mut Hover,
) {
    for (i, value) in cells.into_iter().enumerate() {
        let rect = shelf_cell(l, i);
        l.stack(c, rect, value.map(|cell| cell.stack), false);
        let Some(cell) = value else { continue };
        if l.over(rect) {
            *hovered = Some((cell.stack, super::super::InventorySlot::Container(i)));
        }
        let [x, y, w, h] = rect;
        let ready = cell.remaining_ticks == 0;
        let seconds = cell.remaining_ticks.div_ceil(20);
        let text = if ready {
            if cell.stack.item == Item::Bowl {
                "返碗"
            } else {
                "可取"
            }
            .to_string()
        } else {
            format!("{:02}:{:02}", seconds / 60, seconds % 60)
        };
        let color = if ready {
            SELECTED
        } else {
            [0.070, 0.050, 0.034, 1.]
        };
        c.rect(x - 5. * l.s, y + h, w + 10. * l.s, 17. * l.s, color);
        let progress = 1. - cell.remaining_ticks as f32 / cell.recipe.ticks() as f32;
        c.rect(
            x - 5. * l.s,
            y + h + 16. * l.s,
            (w + 10. * l.s) * progress,
            2. * l.s,
            if ready {
                [0.43, 0.86, 0.53, 1.]
            } else {
                [0.96, 0.60, 0.22, 1.]
            },
        );
        let tw = c.text_width(&text);
        caption(
            c,
            [x + (w - tw) * 0.5, y + h, w, 16. * l.s],
            &text,
            WHITE,
            1.,
            false,
        );
    }
}

pub(super) fn shelf_click(
    l: &Layout,
    at: BlockPosition,
    point: PhysicalPosition<f64>,
    quick: bool,
    press: Press,
) -> Option<Click> {
    use kitchen::ShelfAction::{Load, Touch};
    let action = |a| Some(Click::Prep(at, kitchen::PrepAction::Shelf(a)));
    let source = (0..BAG_SIZE).find(|&i| inside(l.bag(i), press.origin));
    if let Some(slot) = (0..kitchen::SHELF_SLOTS).find(|&i| inside(shelf_cell(l, i), point)) {
        if inside(shelf_cell(l, slot), press.origin) {
            return action(Touch { slot, quick });
        }
        return action(Load {
            bag: source?,
            slot: Some(slot),
        });
    }
    let bag = source?;
    if !inside(l.bag(bag), point) {
        return None;
    }
    if quick {
        return action(Load { bag, slot: None });
    }
    Some(Click::Action(Action::Touch {
        slot: kitchen::HandSlot::Bag(bag),
        right: press.button == MouseButton::Right,
    }))
}

pub(super) fn draw(l: &Layout, c: &mut Canvas, game: &Game, panel: Panel, hovered: &mut Hover) {
    let Some((form, slots)) = group(game, panel) else {
        return;
    };
    let cells = position(l, form, &slots);
    if matches!(form, Inlet::Challenge(_)) && !cells.is_empty() {
        let w = cells.len() as f32 * challenge_pitch(cells.len());
        case::challenge_shelf(l, c, 472. - w * 0.5, w - 2.);
    }
    draw_cells(l, c, &slots, &cells, hovered);
}
fn source_at(
    l: &Layout,
    point: PhysicalPosition<f64>,
    game: &Game,
    panel: Panel,
) -> Option<(Source, SlotView)> {
    let player = game.survival()?;
    let raw = |stack| SlotView {
        stack,
        portion: None,
    };
    for (i, slot) in player.inventory().slots().iter().enumerate() {
        if inside(l.bag(i), point) {
            return Some((Source::Bag(i), raw((*slot)?)));
        }
    }
    if panel.solo {
        return None;
    }
    let store = staging_slots(game, panel.anchor);
    let rack = player.chef_vessel_rack(game.world(), panel.anchor);
    let page = DrawerPage::new(store.len(), panel.drawer_page, rack.is_some());
    for (area, i) in page.visible() {
        if !page.tile(l, area, i).is_some_and(|r| inside(r, point)) {
            continue;
        }
        if area == Area::Vessels {
            return Some((Source::Vessels(i), raw(rack?.slots()[i]?)));
        }
        if let Some(s) = store.get(i).copied().flatten() {
            return Some((Source::Drawer(i), raw(s)));
        }
        let p = player
            .chef_preparations(game.world(), panel.anchor)
            .into_iter()
            .find(|p| p.slot == i)?;
        return Some((
            Source::Portion(i),
            SlotView {
                stack: Stack::new(p.item, 1),
                portion: Some(p),
            },
        ));
    }
    None
}

pub(super) fn feed(panel: Panel, at: BlockPosition, source: Source) -> Action {
    if panel.planning_challenge {
        Action::Pack {
            recipe: panel.recipe,
            source,
        }
    } else {
        Action::Place { at, source }
    }
}
pub(super) fn interact(
    l: &Layout,
    game: &Game,
    panel: Panel,
    point: PhysicalPosition<f64>,
    quick: bool,
    press: Press,
) -> Option<Click> {
    let right = press.button == MouseButton::Right;
    let (form, slots) = group(game, panel)?;
    let at = panel.part.unwrap_or(panel.anchor);
    let cells = position(l, form, &slots);
    let cell = cells.iter().find(|v| inside(v.rect, point))?;
    let start = press.origin;
    if !inside(cell.rect, start) {
        let (source, v) = source_at(l, start, game, panel)?;
        if matches!(form, Inlet::Idle(Some(Fixture::Board))) {
            let direct = match source {
                Source::Drawer(i) if kitchen::can_cut_raw(v.stack.item) => {
                    Some(kitchen::BoardSource::Drawer(i))
                }
                Source::Bag(i) if kitchen::can_cut_raw(v.stack.item) => {
                    Some(kitchen::BoardSource::Bag(i))
                }
                Source::Portion(i)
                    if matches!(
                        v.portion?.state,
                        kitchen::PreparationState::PoachedChicken
                            | kitchen::PreparationState::Sheet
                    ) =>
                {
                    Some(kitchen::BoardSource::Preparation(i))
                }
                _ => None,
            };
            if let Some(source) = direct {
                return Some(Click::Action(Action::Board { at, source }));
            }
        }
        return form
            .accepts(&slots, &cell.port, &v)
            .then_some(Click::Action(feed(panel, at, source)));
    }
    if !quick {
        use kitchen::HandSlot as H;
        let held = game
            .survival()?
            .chef_room(panel.anchor)
            .and_then(kitchen::Room::cursor);
        let slot = if let Some(v) = held
            && matches!(form, Inlet::Idle(Some(Fixture::Board)))
            && (v.portion.map_or_else(
                || kitchen::can_cut_raw(v.stack.item),
                |p| {
                    matches!(
                        p.state,
                        kitchen::PreparationState::PoachedChicken
                            | kitchen::PreparationState::Sheet
                    )
                },
            )) {
            H::Board(at)
        } else {
            if held.is_some_and(|s| !form.accepts(&slots, &cell.port, &s)) {
                return None;
            }
            if panel.planning_challenge {
                H::Pack(panel.recipe, cell.port.source)
            } else {
                H::Inlet(at, cell.port.source)
            }
        };
        return Some(Click::Action(Action::Touch { slot, right }));
    }
    let slot = cell.port.source?;
    Some(Click::Action(if panel.planning_challenge {
        Action::Unpack { slot }
    } else {
        Action::Lift { at, slot }
    }))
}

pub(super) fn drag(l: &Layout, c: &mut Canvas, panel: Panel, game: &Game) {
    if let Some(pointer) = l.cursor
        && let Some(v) = game
            .survival()
            .and_then(|p| p.chef_room(panel.anchor))
            .and_then(kitchen::Room::cursor)
    {
        let r = [
            pointer.x as f32 - 17. * l.s,
            pointer.y as f32 - 17. * l.s,
            34. * l.s,
            34. * l.s,
        ];
        if let Some(part) = v.portion {
            case::part(l, c, r, part, false);
        } else {
            c.stack_with_size(r, v.stack, super::super::ItemIconSize::GuiSlot, None);
        }
        return;
    }
    if let Some((_, start)) = panel.held()
        && let Some(pointer) = l.cursor
        && (pointer.x - start.x).hypot(pointer.y - start.y) > 4.
        && let Some((_, s)) = source_at(l, start, game, panel)
    {
        book::icon(
            c,
            [
                pointer.x as f32 - 14. * l.s,
                pointer.y as f32 - 15. * l.s,
                30. * l.s,
                30. * l.s,
            ],
            s.stack.item,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenge_shelf_stays_inside_counter_for_every_menu() {
        for size in [(960, 540), (1280, 720), (1920, 1080)] {
            let l = Layout::for_panel(size, false, false);
            for &recipe in Recipe::ALL
                .iter()
                .filter(|r| r.definition().perfect_ms.is_some())
            {
                let cells = position(&l, Inlet::Challenge(recipe), &[]);
                for c in &cells {
                    let [x, _, w, _] = c.rect;
                    assert!(
                        x >= l.rect(310., 0., 0., 0.)[0]
                            && x + w <= l.rect(635., 0., 0., 0.)[0]
                            && w >= 24. * l.s,
                        "{recipe:?}"
                    );
                }
            }
        }
    }
    #[test]
    fn shelf_picking_and_dragging_use_the_exact_visible_well() {
        use kitchen::{PrepAction::Shelf, ShelfAction::*};
        let at = BlockPosition([0; 3]);
        let center =
            |[x, y, w, h]: Rect| PhysicalPosition::new((x + w / 2.) as f64, (y + h / 2.) as f64);
        for size in [(960, 540), (1280, 720), (1920, 1080)] {
            let l = Layout::for_panel(size, true, false);
            let press = |origin| Press {
                origin,
                button: MouseButton::Left,
                when: Instant::now(),
            };
            let bag = center(l.bag(12));
            for i in 0..kitchen::SHELF_SLOTS {
                let pt = center(shelf_cell(&l, i));
                assert!(
                    matches!(shelf_click(&l,at,pt,false,press(pt)),Some(Click::Prep(_,Shelf(Touch{slot,quick:false}))) if slot==i)
                );
                assert!(
                    matches!(shelf_click(&l,at,pt,false,press(bag)),Some(Click::Prep(_,Shelf(Load{slot:Some(slot),bag:12}))) if slot==i)
                );
                assert!(
                    shelf_click(
                        &l,
                        at,
                        pt,
                        false,
                        press(center(shelf_cell(&l, (i + 1) % kitchen::SHELF_SLOTS)))
                    )
                    .is_none()
                );
            }
            assert!(matches!(
                shelf_click(&l, at, bag, true, press(bag)),
                Some(Click::Prep(
                    _,
                    Shelf(Load {
                        slot: None,
                        bag: 12
                    })
                ))
            ));
        }
    }
    #[test]
    fn every_matching_prep_input_fits_beside_the_action_column() {
        for size in [(960, 540), (1280, 720), (1920, 1080)] {
            for solo in [false, true] {
                let l = Layout::for_panel(size, solo, false);
                let column = l.choice(195., 32.);
                let art = l.rect(304., 187., 216., 151.);
                assert!(art[0] + art[2] < column[0]);
                for recipe in
                    kitchen::PrepRecipe::all().filter(|r| r.fixture() != Fixture::AgingRack)
                {
                    let site = Inlet::Idle(Some(recipe.fixture()));
                    let mut slots = vec![];
                    let items = recipe
                        .ingredients()
                        .flat_map(|(item, n)| {
                            // This sweep places whole items. Two measures of oil
                            // fit inside one cup; the core also tests loose doses.
                            let per = Stack::new(item, 1).seasoning_units().unwrap_or(1);
                            std::iter::repeat_n(item, usize::from(n.div_ceil(u16::from(per))))
                        })
                        .chain(recipe.tools().iter().copied())
                        .chain(recipe.needs_fire().then_some(Item::Charcoal));
                    for item in items {
                        let v = SlotView {
                            stack: Stack::new(item, 1),
                            portion: None,
                        };
                        let cells = position(&l, site, &slots);
                        assert!(
                            cells.iter().any(|c| site.accepts(&slots, &c.port, &v)),
                            "{recipe:?}, {item:?}"
                        );
                        slots.push(v);
                        let filled = position(&l, site, &slots);
                        for (i, c) in filled.iter().enumerate() {
                            let [x, y, w, h] = c.rect;
                            assert!(
                                x + w < column[0] && y + h < l.rect(0., 398., 0., 0.)[1],
                                "{recipe:?} {:?}",
                                c.rect
                            );
                            for d in &filled[..i] {
                                let [a, b, u, v] = d.rect;
                                assert!(
                                    x + w <= a || a + u <= x || y + h <= b || b + v <= y,
                                    "{recipe:?}: {:?} {:?}",
                                    c.rect,
                                    d.rect
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
