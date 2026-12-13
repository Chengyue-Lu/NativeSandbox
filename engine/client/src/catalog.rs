use engine_core::content::Item;
use winit::{
    dpi::PhysicalPosition,
    event::Ime,
    keyboard::{KeyCode, ModifiersState},
};

use crate::catalog_data::{self as data, GROUPS, SECTIONS};

const PITCH: f32 = 15.0;
const TILE_SIZE: f32 = 14.0;
const GROUP_GAP: f32 = 4.0;
const LIST_TOP: f32 = 20.0;
const SEARCH_HEIGHT: f32 = 15.0;
const FOOTER_INSET: f32 = 4.0;
const FOOTER_GAP: f32 = 4.0;

pub(crate) type Rect = [f32; 4];

pub(crate) fn contains([x, y, w, h]: Rect, cursor: PhysicalPosition<f64>) -> bool {
    (x..x + w).contains(&(cursor.x as f32)) && (y..y + h).contains(&(cursor.y as f32))
}

#[derive(Clone, Copy)]
pub(crate) struct Placement {
    pub pack_left: f32,
    pub panel: Rect,
    pub scale: f32,
}

impl Placement {
    pub(crate) fn new([width, height]: [f32; 2], scale: f32) -> Self {
        let pack_left = (width - 176.0 * scale) * 0.5;
        let right = (width - 8.0 * scale).max(0.0);
        let left = pack_left + 184.0 * scale;
        let top = 6.0 * scale;
        Self {
            pack_left,
            panel: [
                left,
                top,
                (right - left).max(0.0),
                (height - 2.0 * top).max(0.0),
            ],
            scale,
        }
    }

    fn rect(self, [x, y, w, h]: Rect) -> Rect {
        let [left, top, _, _] = self.panel;
        let s = self.scale;
        [left + x * s, top + y * s, w * s, h * s]
    }

    fn width(self) -> f32 {
        self.panel[2] / self.scale
    }

    fn height(self) -> f32 {
        self.panel[3] / self.scale
    }

    fn columns(self) -> usize {
        (((self.width() - 12.0) / PITCH).floor() as usize).max(1)
    }

    fn search_top(self) -> f32 {
        self.height() - FOOTER_INSET - SEARCH_HEIGHT
    }

    fn list_height(self) -> f32 {
        (self.search_top() - FOOTER_GAP - LIST_TOP).max(0.0)
    }

    fn visible(self) -> bool {
        self.width() >= 52.0 && self.list_height() >= TILE_SIZE
    }

    pub(crate) fn contains(self, cursor: PhysicalPosition<f64>) -> bool {
        self.visible() && contains(self.panel, cursor)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Target {
    Search,
    Clear,
    Categories,
    All,
    Section(usize),
    WholeSection(usize),
    Group(usize),
    Item(Item),
    Inspect(Item),
    Back,
    Give,
    Customize,
    Count,
    Durability,
    Confirm,
}

impl Target {
    fn editable(self) -> bool {
        matches!(self, Self::Search | Self::Count | Self::Durability)
    }
}

pub(crate) enum WidgetKind {
    Label(String),
    Heading(String),
    Category(Target, String),
    Divider,
    Notice(&'static str, bool),
    Button(Target, String),
    Field(Target, String, Option<usize>, bool),
    Tile(Item),
    Preview(Item),
}

pub(crate) struct Widget {
    pub rect: Rect,
    pub kind: WidgetKind,
}

impl Widget {
    pub(crate) fn target(&self) -> Option<Target> {
        match self.kind {
            WidgetKind::Button(target, _)
            | WidgetKind::Field(target, ..)
            | WidgetKind::Category(target, _) => Some(target),
            WidgetKind::Tile(item) => Some(Target::Item(item)),
            WidgetKind::Divider
            | WidgetKind::Label(_)
            | WidgetKind::Heading(_)
            | WidgetKind::Notice(_, _)
            | WidgetKind::Preview(_) => None,
        }
    }
}

pub(crate) struct View {
    pub panel: Option<Rect>,
    pub widgets: Vec<Widget>,
    pub thumb: Option<Rect>,
    pub focus: Option<Target>,
}

impl View {
    fn add(&mut self, placement: Placement, rect: Rect, kind: WidgetKind) {
        self.widgets.push(Widget {
            rect: placement.rect(rect),
            kind,
        });
    }

    fn button(&mut self, placement: Placement, rect: Rect, target: Target, label: &str) {
        self.add(placement, rect, WidgetKind::Button(target, label.into()));
    }

    fn header(&mut self, placement: Placement, title: &str) {
        self.button(placement, [5.0, 4.0, 15.0, 15.0], Target::Back, "");
        self.add(
            placement,
            [25.0, 4.0, placement.width() - 30.0, 15.0],
            WidgetKind::Heading(title.into()),
        );
    }

    fn label(&mut self, placement: Placement, rect: Rect, label: impl Into<String>) {
        self.add(placement, rect, WidgetKind::Label(label.into()));
    }
}

#[derive(Clone, Copy, Default)]
enum Page {
    #[default]
    Browse,
    Categories(Option<usize>),
    Details(Item),
    Customize(Item),
}

struct Row {
    top: f32,
    divider: bool,
    items: Vec<Item>,
}

impl Row {
    fn first_visible(rows: &[Self], last: usize, height: f32) -> usize {
        let Some(row) = rows.get(last) else {
            return 0;
        };
        let min_top = row.top + TILE_SIZE - height;
        rows[..last].partition_point(|row| row.top < min_top)
    }
}

#[derive(Default)]
pub(crate) struct Edit {
    pub(crate) text: String,
    pub(crate) caret: usize,
    pub(crate) all_selected: bool,
}

impl Edit {
    pub(crate) fn set(&mut self, text: String) {
        self.caret = text.len();
        self.text = text;
        self.all_selected = false;
    }

    fn previous(&self) -> usize {
        self.text[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        self.text[self.caret..]
            .chars()
            .next()
            .map_or(self.caret, |letter| self.caret + letter.len_utf8())
    }

    fn insert(&mut self, input: &str, digits: bool) -> bool {
        self.insert_limited(input, digits, if digits { 5 } else { 96 })
    }

    pub(crate) fn insert_text(&mut self, input: &str, limit: usize) -> bool {
        self.insert_limited(input, false, limit)
    }

    fn insert_limited(&mut self, input: &str, digits: bool, limit: usize) -> bool {
        let mut inserted: String = input
            .chars()
            .take(128)
            .filter(|ch| !ch.is_control())
            .collect();
        if digits {
            inserted = data::normalize(&inserted)
                .chars()
                .filter(char::is_ascii_digit)
                .collect();
        }
        if inserted.is_empty() {
            return false;
        }
        if self.all_selected {
            self.set(String::new());
        }
        let available = limit.saturating_sub(self.text.chars().count());
        let inserted: String = inserted.chars().take(available).collect();
        self.text.insert_str(self.caret, &inserted);
        self.caret += inserted.len();
        !inserted.is_empty()
    }

    pub(crate) fn key(&mut self, key: KeyCode) -> bool {
        if matches!(key, KeyCode::Backspace | KeyCode::Delete) && self.all_selected {
            self.set(String::new());
            return true;
        }
        self.all_selected = false;
        match key {
            KeyCode::ArrowLeft => self.caret = self.previous(),
            KeyCode::ArrowRight => self.caret = self.next(),
            KeyCode::Home => self.caret = 0,
            KeyCode::End => self.caret = self.text.len(),
            KeyCode::Backspace => {
                let previous = self.previous();
                self.text.replace_range(previous..self.caret, "");
                self.caret = previous;
                return true;
            }
            KeyCode::Delete => {
                self.text.replace_range(self.caret..self.next(), "");
                return true;
            }
            _ => (),
        }
        false
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Grant {
    pub item: Item,
    pub count: u16,
    pub remaining: Option<u16>,
}

impl Grant {
    fn one(item: Item) -> Self {
        Self {
            item,
            count: 1,
            remaining: None,
        }
    }
}

#[derive(Default)]
pub(crate) struct Catalog {
    page: Page,
    search: Edit,
    count: Edit,
    remaining: Edit,
    composition: String,
    focus: Option<Target>,
    section: Option<usize>,
    group: Option<usize>,
    scroll: usize,
    wheel_remainder: f32,
    pub pending: Vec<Grant>,
    pub pending_lookup: Option<Item>,
    feedback: Option<(&'static str, bool)>,
}

impl Catalog {
    fn rows(&self, columns: usize) -> Vec<Row> {
        let mut rows: Vec<Row> = Vec::new();
        let mut current_group = None;
        for entry in data::matching(&self.search.text, self.section, self.group) {
            let same_group = current_group == Some(entry.group);
            if same_group
                && let Some(row) = rows.last_mut()
                && row.items.len() < columns
            {
                row.items.push(entry.item);
                continue;
            }
            let divider = current_group.is_some() && !same_group;
            let top = rows.last().map_or(0.0, |row| row.top + PITCH)
                + if divider { GROUP_GAP } else { 0.0 };
            rows.push(Row {
                top,
                divider,
                items: vec![entry.item],
            });
            current_group = Some(entry.group);
        }
        rows
    }

    fn edit_mut(&mut self, target: Target) -> &mut Edit {
        match target {
            Target::Search => &mut self.search,
            Target::Count => &mut self.count,
            Target::Durability => &mut self.remaining,
            _ => unreachable!("only text fields have edit state"),
        }
    }

    fn field(&self, target: Target, edit: &Edit, placeholder: &str) -> WidgetKind {
        let active = self.focus == Some(target);
        let mut text = edit.text.clone();
        if active {
            text.insert_str(edit.caret, &self.composition);
        }
        let caret = active.then_some(edit.caret + self.composition.len());
        if text.is_empty() && !active {
            text = placeholder.into();
        }
        WidgetKind::Field(target, text, caret, active && edit.all_selected)
    }

    pub(crate) fn view(&self, p: Placement, authorized: bool) -> View {
        let mut view = View {
            panel: p.visible().then_some(p.panel),
            widgets: Vec::new(),
            thumb: None,
            focus: self.focus,
        };
        if view.panel.is_none() {
            return view;
        }
        let w = p.width();
        match self.page {
            Page::Browse => {
                let clear = !self.search.text.is_empty();
                let search_right = w - 5.0;
                let search_top = p.search_top();
                view.add(
                    p,
                    [
                        5.0,
                        search_top,
                        search_right - 5.0 - if clear { 16.0 } else { 0.0 },
                        SEARCH_HEIGHT,
                    ],
                    self.field(Target::Search, &self.search, "搜索物品"),
                );
                if clear {
                    view.button(
                        p,
                        [search_right - 16.0, search_top, 16.0, SEARCH_HEIGHT],
                        Target::Clear,
                        "×",
                    );
                }
                let name = self
                    .group
                    .map(|i| GROUPS[i].label)
                    .or_else(|| self.section.map(|i| SECTIONS[i]))
                    .unwrap_or("全部物品");
                let grant_item = if authorized {
                    match self.focus {
                        Some(Target::Item(item) | Target::Inspect(item)) => Some(item),
                        _ => None,
                    }
                } else {
                    None
                };
                view.add(
                    p,
                    [
                        5.0,
                        3.0,
                        w - if grant_item.is_some() { 38.0 } else { 12.0 },
                        13.0,
                    ],
                    WidgetKind::Category(Target::Categories, name.into()),
                );
                if let Some(item) = grant_item {
                    view.button(
                        p,
                        [w - 31.0, 3.0, 26.0, 13.0],
                        Target::Inspect(item),
                        "领取…",
                    );
                }
                let rows = self.rows(p.columns());
                let track = p.list_height();
                let limit = Row::first_visible(&rows, rows.len().saturating_sub(1), track);
                let scroll = self.scroll.min(limit);
                if let Some(first) = rows.get(scroll) {
                    for row in &rows[scroll..] {
                        let offset = row.top - first.top;
                        if offset + TILE_SIZE > track {
                            break;
                        }
                        let y = LIST_TOP + offset;
                        if row.divider && offset > 0.0 {
                            view.add(p, [5.0, y - 3.0, w - 12.0, 0.6], WidgetKind::Divider);
                        }
                        for (column, &item) in row.items.iter().enumerate() {
                            view.add(
                                p,
                                [5.0 + column as f32 * PITCH, y, TILE_SIZE, TILE_SIZE],
                                WidgetKind::Tile(item),
                            );
                        }
                    }
                    if limit > 0 {
                        let length = rows.last().expect("visible rows").top + TILE_SIZE;
                        let handle = (track * track / length).clamp(8.0, track);
                        let at = LIST_TOP + (track - handle) * first.top / rows[limit].top;
                        view.thumb = Some(p.rect([w - 5.0, at, 2.0, handle]));
                    }
                } else {
                    view.label(p, [8.0, LIST_TOP + 4.0, w - 16.0, 13.0], "没有找到物品");
                }
            }
            Page::Categories(section) => {
                view.header(p, section.map_or("物品分类", |i| SECTIONS[i]));
                let choices: Vec<_> = if let Some(section) = section {
                    std::iter::once((Target::WholeSection(section), "本分类全部"))
                        .chain(GROUPS.iter().enumerate().filter_map(|(index, group)| {
                            (group.section == section)
                                .then_some((Target::Group(index), group.label))
                        }))
                        .collect()
                } else {
                    std::iter::once((Target::All, "全部物品"))
                        .chain(
                            SECTIONS
                                .iter()
                                .enumerate()
                                .map(|(index, &name)| (Target::Section(index), name)),
                        )
                        .collect()
                };
                for (row, (target, label)) in choices.into_iter().enumerate() {
                    view.add(
                        p,
                        [5.0, LIST_TOP + PITCH * row as f32, w - 12.0, 13.0],
                        WidgetKind::Category(target, label.into()),
                    );
                }
            }
            Page::Details(item) | Page::Customize(item) => {
                let entry = data::entries()
                    .iter()
                    .find(|entry| entry.item == item)
                    .expect("catalog item");
                let group = &GROUPS[entry.group];
                let custom = matches!(self.page, Page::Customize(_)) && authorized;
                let compact = w < 95.0;
                let title = if custom {
                    if w < 64.0 {
                        "自定义"
                    } else {
                        "自定义领取"
                    }
                } else {
                    "物品详情"
                };
                view.header(p, title);
                if compact {
                    view.label(p, [5.0, 25.0, w - 10.0, 13.0], entry.name);
                    view.add(p, [5.0, 42.0, 26.0, 26.0], WidgetKind::Preview(item));
                    if custom {
                        view.label(p, [5.0, 74.0, w - 10.0, 13.0], "数量");
                        view.add(
                            p,
                            [5.0, 87.0, w - 10.0, 16.0],
                            self.field(Target::Count, &self.count, "1"),
                        );
                        if let Some(max) = item.durability() {
                            view.label(p, [5.0, 109.0, w - 10.0, 13.0], "剩余耐久");
                            view.add(
                                p,
                                [5.0, 122.0, w - 10.0, 16.0],
                                self.field(Target::Durability, &self.remaining, ""),
                            );
                            view.label(p, [5.0, 143.0, w - 10.0, 13.0], format!("上限 {max}"));
                        }
                        view.button(p, [5.0, 162.0, w - 10.0, 17.0], Target::Confirm, "确认领取");
                    } else {
                        view.label(p, [5.0, 73.0, w - 10.0, 13.0], SECTIONS[group.section]);
                        view.label(p, [5.0, 87.0, w - 10.0, 13.0], group.label);
                        let (namespace, name) = entry.id.split_once(':').unwrap_or(("", entry.id));
                        view.label(p, [5.0, 103.0, w - 10.0, 13.0], namespace);
                        view.label(p, [5.0, 115.0, w - 10.0, 13.0], name);
                        view.label(
                            p,
                            [5.0, 130.0, w - 10.0, 13.0],
                            format!("堆叠 {}", item.capacity()),
                        );
                        if let Some(max) = item.durability() {
                            view.label(p, [5.0, 144.0, w - 10.0, 13.0], format!("耐久 {max}"));
                        }
                        if authorized {
                            view.button(p, [5.0, 161.0, w - 10.0, 17.0], Target::Give, "领取");
                            view.button(
                                p,
                                [5.0, 181.0, w - 10.0, 17.0],
                                Target::Customize,
                                "自定义领取",
                            );
                        }
                    }
                } else {
                    view.add(p, [7.0, 25.0, 26.0, 26.0], WidgetKind::Preview(item));
                    view.label(p, [38.0, 28.0, w - 44.0, 13.0], entry.name);
                }
                if !compact && custom {
                    view.label(p, [7.0, 61.0, 38.0, 13.0], "数量");
                    view.add(
                        p,
                        [57.0, 57.0, w - 64.0, 17.0],
                        self.field(Target::Count, &self.count, "1"),
                    );
                    if let Some(max) = item.durability() {
                        view.label(p, [7.0, 84.0, 48.0, 13.0], "剩余耐久");
                        view.add(
                            p,
                            [57.0, 80.0, w - 64.0, 17.0],
                            self.field(Target::Durability, &self.remaining, ""),
                        );
                        view.label(p, [7.0, 103.0, w - 14.0, 13.0], format!("最大耐久 {max}"));
                    }
                    view.button(
                        p,
                        [6.0, 120.0, (w - 12.0).min(64.0), 17.0],
                        Target::Confirm,
                        "确认领取",
                    );
                } else if !compact {
                    view.label(p, [7.0, 56.0, w - 14.0, 13.0], SECTIONS[group.section]);
                    view.label(p, [7.0, 70.0, w - 14.0, 13.0], group.label);
                    view.label(p, [7.0, 87.0, w - 14.0, 13.0], entry.id);
                    view.label(
                        p,
                        [7.0, 104.0, w - 14.0, 13.0],
                        format!("堆叠上限 {}", item.capacity()),
                    );
                    if let Some(max) = item.durability() {
                        view.label(p, [7.0, 118.0, w - 14.0, 13.0], format!("最大耐久 {max}"));
                    }
                    if authorized {
                        view.button(p, [6.0, 139.0, 31.0, 17.0], Target::Give, "领取");
                        view.button(
                            p,
                            [41.0, 139.0, (w - 47.0).min(54.0), 17.0],
                            Target::Customize,
                            "自定义领取",
                        );
                    }
                }
            }
        }
        if matches!(self.page, Page::Details(_) | Page::Customize(_))
            && let Some((label, success)) = self.feedback
        {
            let y = if w < 95.0 {
                202.0
            } else if matches!(self.page, Page::Customize(_)) {
                146.0
            } else {
                156.0
            };
            view.add(
                p,
                [7.0, y, w - 14.0, 10.0],
                WidgetKind::Notice(label, success),
            );
        }
        view
    }

    pub(crate) fn click(
        &mut self,
        p: Placement,
        authorized: bool,
        quick: bool,
        origin: PhysicalPosition<f64>,
        cursor: PhysicalPosition<f64>,
    ) -> bool {
        let view = self.view(p, authorized);
        let target = view
            .widgets
            .iter()
            .find(|widget| contains(widget.rect, cursor))
            .filter(|widget| contains(widget.rect, origin))
            .and_then(Widget::target);
        let Some(target) = target else {
            return false;
        };
        if authorized
            && quick
            && let Target::Item(item) = target
        {
            self.focus = Some(target);
            self.composition.clear();
            self.enqueue(Grant::one(item));
        } else {
            self.activate(target);
        }
        true
    }

    pub(crate) fn quick_grant_feedback(&self, item: Item) -> Option<(&'static str, bool)> {
        self.feedback
            .filter(|_| self.focus == Some(Target::Item(item)))
    }

    pub(crate) fn item_at(
        &self,
        p: Placement,
        authorized: bool,
        cursor: PhysicalPosition<f64>,
    ) -> Option<Item> {
        self.view(p, authorized)
            .widgets
            .into_iter()
            .find_map(|widget| {
                if contains(widget.rect, cursor) {
                    match widget.kind {
                        WidgetKind::Tile(item) | WidgetKind::Preview(item) => Some(item),
                        _ => None,
                    }
                } else {
                    None
                }
            })
    }

    pub(crate) fn scroll(&mut self, p: Placement, cursor: PhysicalPosition<f64>, lines: f32) {
        if matches!(self.page, Page::Browse)
            && p.visible()
            && contains(p.rect([0.0, LIST_TOP, p.width(), p.list_height()]), cursor)
            && lines.is_finite()
        {
            let total = self.wheel_remainder + lines;
            self.wheel_remainder = total.fract();
            let rows = self.rows(p.columns());
            let limit = Row::first_visible(&rows, rows.len().saturating_sub(1), p.list_height());
            self.scroll = self
                .scroll
                .min(limit)
                .saturating_add_signed(total as isize)
                .min(limit);
            if matches!(self.focus, Some(Target::Item(_))) {
                self.focus = None;
            }
        }
    }

    pub(crate) fn reflow(&mut self, before: Placement, after: Placement) {
        if before.columns() == after.columns() && before.list_height() == after.list_height() {
            return;
        }
        let rows = self.rows(before.columns());
        let limit = Row::first_visible(&rows, rows.len().saturating_sub(1), before.list_height());
        let Some(anchor) = rows.get(self.scroll.min(limit)) else {
            return;
        };
        let updated = self.rows(after.columns());
        let index = updated
            .iter()
            .position(|row| row.items.contains(&anchor.items[0]));
        let updated_limit = Row::first_visible(
            &updated,
            updated.len().saturating_sub(1),
            after.list_height(),
        );
        self.scroll = index.unwrap_or(0).min(updated_limit);
    }

    fn activate(&mut self, target: Target) {
        self.focus = Some(target);
        self.composition.clear();
        if matches!(target, Target::Count | Target::Durability) {
            self.edit_mut(target).all_selected = true;
        }
        match target {
            Target::Search | Target::Count | Target::Durability => (),
            Target::Clear => {
                self.search.set(String::new());
                self.scroll = 0;
                self.focus = Some(Target::Search);
            }
            Target::Back => self.back(),
            Target::Categories => {
                self.page = Page::Categories(None);
                self.focus = Some(Target::All);
            }
            Target::Section(index) => {
                self.page = Page::Categories(Some(index));
                self.focus = Some(Target::WholeSection(index));
            }
            Target::All | Target::WholeSection(_) | Target::Group(_) => {
                (self.section, self.group) = match target {
                    Target::WholeSection(index) => (Some(index), None),
                    Target::Group(index) => (Some(GROUPS[index].section), Some(index)),
                    _ => (None, None),
                };
                self.page = Page::Browse;
                self.scroll = 0;
                self.focus = Some(Target::Categories);
            }
            Target::Item(item) => {
                self.feedback = None;
                self.pending_lookup = Some(item);
            }
            Target::Inspect(item) => {
                self.page = Page::Details(item);
                self.focus = Some(Target::Back);
                self.feedback = None;
            }
            Target::Customize => {
                if let Page::Details(item) = self.page {
                    self.page = Page::Customize(item);
                    self.count.set("1".into());
                    self.count.all_selected = true;
                    self.remaining.set(
                        item.durability()
                            .map_or_else(String::new, |max| max.to_string()),
                    );
                    self.focus = Some(Target::Count);
                    self.feedback = None;
                }
            }
            Target::Give => {
                if let Page::Details(item) = self.page {
                    self.queue(Grant::one(item));
                }
            }
            Target::Confirm => {
                if let Page::Customize(item) = self.page {
                    self.confirm(item);
                }
            }
        }
    }

    fn confirm(&mut self, item: Item) {
        let Ok(count) = self.count.text.parse::<u16>() else {
            self.feedback = Some(("请输入领取数量", false));
            return;
        };
        if !(1..=64).contains(&count) {
            self.feedback = Some(("数量应为 1 到 64", false));
            return;
        }
        let remaining = if let Some(max) = item.durability()
            && !self.remaining.text.is_empty()
        {
            let valid = self
                .remaining
                .text
                .parse::<u16>()
                .ok()
                .filter(|value| (1..=max).contains(value));
            if valid.is_none() {
                self.feedback = Some(("剩余耐久超出范围", false));
                return;
            }
            valid
        } else {
            None
        };
        self.queue(Grant {
            item,
            count,
            remaining,
        });
    }

    fn queue(&mut self, grant: Grant) {
        if self.pending.is_empty() {
            self.enqueue(grant);
        }
    }

    fn enqueue(&mut self, grant: Grant) {
        self.pending.push(grant);
        self.feedback = Some(("正在领取", true));
    }

    pub(crate) fn finish(&mut self, result: Result<(), &'static str>) {
        self.feedback = Some(match result {
            Ok(()) => ("已放入背包", true),
            Err("Inventory is full") => ("背包空间不足", false),
            Err("Invalid remaining durability") => ("剩余耐久超出范围", false),
            Err(_) => ("当前无法领取物品", false),
        });
    }

    fn back(&mut self) {
        self.feedback = None;
        self.page = match self.page {
            Page::Categories(Some(_)) => Page::Categories(None),
            Page::Customize(item) => Page::Details(item),
            Page::Details(item) => {
                self.focus = Some(Target::Item(item));
                self.page = Page::Browse;
                return;
            }
            _ => Page::Browse,
        };
        self.focus = Some(match self.page {
            Page::Categories(_) => Target::All,
            Page::Details(_) => Target::Customize,
            _ => Target::Categories,
        });
    }

    pub(crate) fn blur(&mut self) {
        self.focus = None;
        self.composition.clear();
    }

    pub(crate) fn close(&mut self) {
        self.page = Page::Browse;
        self.feedback = None;
        self.blur();
    }

    pub(crate) fn editable_rect(&self, p: Placement, authorized: bool) -> Option<Rect> {
        let focus = self.focus.filter(|target| target.editable())?;
        self.view(p, authorized)
            .widgets
            .iter()
            .find(|widget| widget.target() == Some(focus))
            .map(|widget| widget.rect)
    }

    pub(crate) fn leave_edit_on_click(
        &mut self,
        placement: Placement,
        authorized: bool,
        cursor: PhysicalPosition<f64>,
    ) -> bool {
        if self
            .editable_rect(placement, authorized)
            .is_some_and(|field| !contains(field, cursor))
        {
            self.blur();
            true
        } else {
            false
        }
    }

    fn edit_text(&mut self, target: Target, text: &str) {
        if self.edit_mut(target).insert(text, target != Target::Search) {
            if target == Target::Search {
                self.scroll = 0;
            } else {
                self.feedback = None;
            }
        }
    }

    pub(crate) fn ime(&mut self, event: Ime) {
        let Some(target) = self.focus.filter(|target| target.editable()) else {
            return;
        };
        match event {
            Ime::Preedit(text, _) => self.composition = text.chars().take(96).collect(),
            Ime::Commit(text) => {
                self.composition.clear();
                self.edit_text(target, &text);
            }
            Ime::Disabled => self.composition.clear(),
            Ime::Enabled => (),
        }
    }

    pub(crate) fn key(
        &mut self,
        p: Placement,
        authorized: bool,
        key: KeyCode,
        text: Option<&str>,
        modifiers: ModifiersState,
    ) -> bool {
        let view = self.view(p, authorized);
        if key == KeyCode::Escape {
            if !self.composition.is_empty() {
                self.composition.clear();
            } else if self.focus.is_some_and(Target::editable) {
                self.blur();
            } else if !matches!(self.page, Page::Browse) {
                self.back();
            } else {
                return false;
            }
            return true;
        }
        if modifiers.alt_key() || modifiers.super_key() {
            return false;
        }
        if key == KeyCode::Tab && !modifiers.control_key() {
            let targets: Vec<_> = view.widgets.iter().filter_map(Widget::target).collect();
            if let Some(new) = next_focus(&targets, self.focus, modifiers.shift_key()) {
                self.focus = Some(new);
                self.composition.clear();
            }
            return true;
        }
        if let Some(target) = self.focus.filter(|target| target.editable()) {
            if modifiers.control_key() {
                match key {
                    KeyCode::KeyA => self.edit_mut(target).all_selected = true,
                    KeyCode::KeyV => {
                        #[cfg(windows)]
                        if let Ok(content) = clipboard_win::get_clipboard::<String, _>(
                            clipboard_win::formats::Unicode,
                        ) {
                            self.edit_text(target, &content);
                        }
                    }
                    _ => (),
                }
                return true;
            }
            if !self.composition.is_empty() {
                return true;
            }
            match key {
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    if target == Target::Search {
                        self.focus = view.widgets.iter().find_map(|widget| {
                            widget.target().filter(|id| matches!(id, Target::Item(_)))
                        });
                    } else if authorized && let Page::Customize(item) = self.page {
                        self.confirm(item);
                    }
                }
                KeyCode::Backspace
                | KeyCode::Delete
                | KeyCode::ArrowLeft
                | KeyCode::ArrowRight
                | KeyCode::Home
                | KeyCode::End => {
                    if self.edit_mut(target).key(key) && target == Target::Search {
                        self.scroll = 0;
                    }
                }
                _ => {
                    if let Some(text) = text {
                        self.edit_text(target, text);
                    }
                }
            }
            return true;
        }
        if !modifiers.control_key()
            && matches!(key, KeyCode::Enter | KeyCode::NumpadEnter)
            && let Some(target) = self.focus
            && view
                .widgets
                .iter()
                .any(|widget| widget.target() == Some(target))
        {
            self.activate(target);
            return true;
        }
        if !modifiers.control_key()
            && matches!(
                key,
                KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::ArrowUp | KeyCode::ArrowDown
            )
            && view.panel.is_some()
            && matches!(self.page, Page::Browse)
        {
            self.move_grid_focus(p, key);
            return true;
        }
        false
    }

    fn move_grid_focus(&mut self, p: Placement, key: KeyCode) {
        let rows = self.rows(p.columns());
        let mut cells = Vec::new();
        for (row, line) in rows.iter().enumerate() {
            cells.extend(
                line.items
                    .iter()
                    .enumerate()
                    .map(|(col, &item)| (row, col, item)),
            );
        }
        let selected = self
            .focus
            .and_then(|target| cells.iter().position(|cell| target == Target::Item(cell.2)));
        let next = if let Some(index) = selected {
            let (row, col, _) = cells[index];
            match key {
                KeyCode::ArrowLeft => index.checked_sub(1).and_then(|i| cells.get(i)),
                KeyCode::ArrowRight => cells.get(index + 1),
                KeyCode::ArrowUp => cells
                    .iter()
                    .rev()
                    .find(|(candidate, _, _)| *candidate < row)
                    .and_then(|entry| {
                        cells
                            .iter()
                            .filter(|cell| cell.0 == entry.0)
                            .min_by_key(|cell| cell.1.abs_diff(col))
                    }),
                _ => cells
                    .iter()
                    .find(|(candidate, _, _)| *candidate > row)
                    .and_then(|entry| {
                        cells
                            .iter()
                            .filter(|cell| cell.0 == entry.0)
                            .min_by_key(|cell| cell.1.abs_diff(col))
                    }),
            }
        } else {
            cells
                .iter()
                .find(|(row, _, _)| *row >= self.scroll)
                .or(cells.first())
        };
        if let Some(&(row, _, item)) = next {
            self.focus = Some(Target::Item(item));
            let first = Row::first_visible(&rows, row, p.list_height());
            let limit = Row::first_visible(&rows, rows.len().saturating_sub(1), p.list_height());
            self.scroll = self.scroll.clamp(first, row).min(limit);
        }
    }
}

fn next_focus(targets: &[Target], focus: Option<Target>, backwards: bool) -> Option<Target> {
    if targets.is_empty() {
        return None;
    }
    let current = focus.and_then(|current| targets.iter().position(|target| *target == current));
    let next = if backwards {
        current.map_or(targets.len() - 1, |i| {
            (i + targets.len() - 1) % targets.len()
        })
    } else {
        current.map_or(0, |i| (i + 1) % targets.len())
    };
    Some(targets[next])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_displays_one_processed_wood_item() {
        let mut catalog = Catalog::default();
        catalog.search.set("木板".into());
        let items: Vec<_> = catalog
            .rows(8)
            .into_iter()
            .flat_map(|row| row.items)
            .collect();
        assert_eq!(items, [Item::Lumber]);
    }

    fn click(state: &mut Catalog, placement: Placement, authorized: bool, target: Target) {
        let [x, y, w, h] = state
            .view(placement, authorized)
            .widgets
            .iter()
            .find(|widget| widget.target() == Some(target))
            .unwrap()
            .rect;
        let cursor = PhysicalPosition::new((x + w / 2.0).into(), (y + h / 2.0).into());
        assert!(state.click(placement, authorized, false, cursor, cursor));
    }

    #[test]
    fn ime_search_and_details_restore_the_browse_view() {
        let layout = Placement::new([640.0, 480.0], 2.0);
        assert_eq!(layout.pack_left, (640.0 - 176.0 * 2.0) * 0.5);
        assert!(layout.pack_left + 176.0 * layout.scale < layout.panel[0]);
        assert!(layout.panel[0] + layout.panel[2] <= 640.0);
        assert_eq!((layout.panel[1], layout.panel[3]), (12.0, 456.0));
        assert!(layout.list_height() >= 10.0 * PITCH);
        let mut state = Catalog::default();
        click(&mut state, layout, false, Target::Search);
        state.ime(Ime::Preedit("shigao".into(), Some((6, 6))));
        assert!(state.search.text.is_empty());
        state.ime(Ime::Commit("石镐".into()));
        assert_eq!(state.search.text, "石镐");
        click(&mut state, layout, false, Target::Item(Item::StonePick));
        assert!(
            state
                .view(layout, false)
                .widgets
                .iter()
                .all(|widget| !matches!(widget.target(), Some(Target::Give | Target::Customize)))
        );
        assert_eq!(state.pending_lookup.take(), Some(Item::StonePick));
        assert!(matches!(state.page, Page::Browse));
        assert_eq!(state.search.text, "石镐");
        state.close();
        assert_eq!(state.search.text, "石镐");
    }

    #[test]
    fn the_bottom_search_stays_outside_the_scrolling_grid() {
        for placement in [
            Placement::new([640.0, 480.0], 2.0),
            Placement::new([1855.0, 1190.0], 4.0),
        ] {
            let mut state = Catalog::default();
            let view = state.view(placement, false);
            let [x, y, w, h] = view
                .widgets
                .iter()
                .find(|widget| widget.target() == Some(Target::Search))
                .unwrap()
                .rect;
            assert_eq!(
                y + h,
                placement.panel[1] + placement.panel[3] - FOOTER_INSET * placement.scale
            );
            let divider = view
                .widgets
                .iter()
                .find(|widget| matches!(widget.kind, WidgetKind::Divider))
                .unwrap();
            assert_eq!(divider.target(), None);
            assert!(divider.rect[3] < placement.scale);
            assert!(
                view.widgets
                    .iter()
                    .filter(|widget| matches!(
                        widget.kind,
                        WidgetKind::Tile(_) | WidgetKind::Divider
                    ))
                    .all(|widget| widget.rect[1] + widget.rect[3]
                        <= y - FOOTER_GAP * placement.scale)
            );

            state.scroll(
                placement,
                PhysicalPosition::new((x + w * 0.5).into(), (y + h * 0.5).into()),
                2.0,
            );
            assert_eq!(state.scroll, 0);
            let [x, y, ..] = placement.rect([10.0, LIST_TOP + 4.0, 2.0, 2.0]);
            state.scroll(placement, PhysicalPosition::new(x.into(), y.into()), 2.0);
            assert_eq!(state.scroll, 2);

            let rows = state.rows(placement.columns());
            let last = *rows.last().unwrap().items.last().unwrap();
            state.scroll(
                placement,
                PhysicalPosition::new(x.into(), y.into()),
                rows.len() as f32,
            );
            let end = state.view(placement, false);
            assert!(
                end.widgets
                    .iter()
                    .any(|widget| widget.target() == Some(Target::Item(last)))
            );
            let thumb = end.thumb.unwrap();
            assert!(
                (thumb[1] + thumb[3]
                    - (placement.panel[1]
                        + (LIST_TOP + placement.list_height()) * placement.scale))
                    .abs()
                    < 0.01
            );

            state.activate(Target::Group(0));
            let group = state.view(placement, false);
            assert!(
                group
                    .widgets
                    .iter()
                    .all(|widget| !matches!(widget.kind, WidgetKind::Divider))
            );
            assert_eq!(state.scroll, 0);
        }
    }

    #[test]
    fn clicking_catalog_padding_releases_search_input_and_preserves_the_query() {
        let placement = Placement::new([1280.0, 720.0], 2.0);
        let mut catalog = Catalog::default();
        catalog.activate(Target::Search);
        catalog.edit_text(Target::Search, "石镐");
        let [x, y, w, h] = catalog.editable_rect(placement, false).unwrap();
        let inside = PhysicalPosition::new(f64::from(x + w / 2.0), f64::from(y + h / 2.0));
        let [left, top, _, _] = catalog.view(placement, false).panel.unwrap();
        let padding = PhysicalPosition::new(f64::from(left + 1.0), f64::from(top + 1.0));
        assert!(placement.contains(padding));
        assert!(!catalog.leave_edit_on_click(placement, false, inside));
        assert!(catalog.leave_edit_on_click(placement, false, padding));
        assert!(catalog.editable_rect(placement, false).is_none());
        assert_eq!(catalog.search.text, "石镐");
        assert!(!catalog.key(
            placement,
            false,
            KeyCode::KeyB,
            Some("b"),
            ModifiersState::empty()
        ));
    }

    #[test]
    fn releasing_on_a_different_catalog_tile_does_not_open_it() {
        let layout = Placement::new([960.0, 640.0], 2.0);
        let mut catalog = Catalog::default();
        let first_two: Vec<_> = catalog
            .view(layout, false)
            .widgets
            .into_iter()
            .filter(|widget| matches!(widget.kind, WidgetKind::Tile(_)))
            .take(2)
            .map(|widget| {
                let [x, y, w, h] = widget.rect;
                PhysicalPosition::new(f64::from(x + w * 0.5), f64::from(y + h * 0.5))
            })
            .collect();
        assert!(!catalog.click(layout, false, false, first_two[0], first_two[1]));
        assert!(!catalog.click(layout, true, true, first_two[0], first_two[1]));
        assert!(catalog.pending.is_empty());
        assert!(catalog.pending_lookup.is_none());
        assert!(catalog.click(layout, false, false, first_two[1], first_two[1]));
        assert!(catalog.pending_lookup.is_some());
    }

    #[test]
    fn shift_click_grants_one_default_item_without_navigating_when_authorized() {
        let layout = Placement::new([960.0, 640.0], 2.0);
        let mut catalog = Catalog::default();
        catalog.search.set("石镐".into());
        let [x, y, w, h] = catalog
            .view(layout, true)
            .widgets
            .iter()
            .find(|widget| widget.target() == Some(Target::Item(Item::StonePick)))
            .unwrap()
            .rect;
        let cursor = PhysicalPosition::new(f64::from(x + w * 0.5), f64::from(y + h * 0.5));

        assert!(catalog.focus.is_none());
        assert!(catalog.click(layout, true, true, cursor, cursor));
        let grant = catalog.pending.pop().unwrap();
        assert_eq!(
            (grant.item, grant.count, grant.remaining),
            (Item::StonePick, 1, None)
        );
        catalog.finish(Ok(()));

        for _ in 0..3 {
            assert!(catalog.click(layout, true, true, cursor, cursor));
        }
        assert_eq!(catalog.pending.len(), 3);
        assert!(catalog.pending_lookup.is_none());
        assert!(matches!(catalog.page, Page::Browse));
        assert_eq!(catalog.search.text, "石镐");
        catalog.pending.clear();
        for (authorized, quick) in [(false, true), (true, false)] {
            assert!(catalog.click(layout, authorized, quick, cursor, cursor));
            assert!(catalog.pending.is_empty());
            assert_eq!(catalog.pending_lookup.take(), Some(Item::StonePick));
        }

        assert!(catalog.click(layout, true, true, cursor, cursor));
        catalog.pending.clear();
        catalog.finish(Err("Inventory is full"));
        assert_eq!(
            catalog.quick_grant_feedback(Item::StonePick),
            Some(("背包空间不足", false))
        );
        assert_eq!(catalog.quick_grant_feedback(Item::Lumber), None);
    }

    #[test]
    fn detail_form_queues_once_and_only_while_authorized() {
        let layout = Placement::new([640.0, 480.0], 2.0);
        let mut state = Catalog::default();
        state.activate(Target::Item(Item::StonePick));
        assert_eq!(state.pending_lookup.take(), Some(Item::StonePick));
        click(&mut state, layout, true, Target::Inspect(Item::StonePick));
        click(&mut state, layout, true, Target::Customize);
        state.remaining.set("0".into());
        click(&mut state, layout, true, Target::Confirm);
        assert!(state.pending.is_empty());
        state.remaining.set("7".into());
        assert!(
            state
                .view(layout, false)
                .widgets
                .iter()
                .all(|widget| widget.target() != Some(Target::Confirm))
        );
        click(&mut state, layout, true, Target::Confirm);
        state.remaining.set("8".into());
        click(&mut state, layout, true, Target::Confirm);
        assert_eq!(state.pending.len(), 1);
        let request = state.pending.remove(0);
        assert_eq!(
            (request.item, request.count, request.remaining),
            (Item::StonePick, 1, Some(7))
        );
    }
}
