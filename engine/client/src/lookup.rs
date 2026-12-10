use engine_core::{
    Game, SmelterModule,
    content::{Item, Stack},
    guide::{self, Entry, Grid, Method, Phase, Role},
};
use winit::dpi::PhysicalPosition;

use super::{ACTIVE, Canvas, MUTED, PANEL, TEXT};
use crate::{
    catalog::{Placement, Rect, contains},
    catalog_data, font,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tab {
    Obtain,
    Uses,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Page {
    item: Item,
    tab: Tab,
    title: Option<&'static str>,
    expanded: Option<usize>,
    offset: f32,
}

#[derive(Default)]
pub(crate) struct Lookup {
    world: Option<(bool, Option<SmelterModule>)>,
    entries: Vec<Entry>,
    page: Option<Page>,
    history: Vec<Page>,
    pub return_to_handbook: bool,
    pub back_to_handbook: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Back,
    Close,
    Tab(Tab),
    Toggle(usize),
    Item(Item),
}

impl Lookup {
    pub fn sync(&mut self, game: &Game) {
        let world = (
            game.is_stone_age(),
            game.survival().and_then(|mode| mode.smelter_module()),
        );
        if self.world != Some(world) {
            self.world = Some(world);
            self.entries = guide::entries(world.0, world.1);
            self.history.clear();
            if let Some(page) = self.page {
                self.page = Some(Page {
                    title: page.title,
                    ..self.start(page.item, page.tab)
                });
            }
        }
    }

    pub fn is_open(&self) -> bool {
        self.page.is_some()
    }

    pub fn close(&mut self) {
        self.page = None;
        self.history.clear();
        self.back_to_handbook = false;
    }

    fn matches(entry: &Entry, item: Item, tab: Tab) -> bool {
        match tab {
            Tab::Obtain => entry.gets(item),
            Tab::Uses => entry.uses(item),
        }
    }

    fn start(&self, item: Item, tab: Tab) -> Page {
        let expanded = METHODS.into_iter().find_map(|method| {
            self.entries
                .iter()
                .position(|rule| rule.method == method && Self::matches(rule, item, tab))
        });
        Page {
            item,
            tab,
            title: None,
            expanded,
            offset: 0.0,
        }
    }

    pub fn open(&mut self, item: Item, tab: Tab) {
        if let Some(page) = self.page {
            if page.item == item && page.tab == tab {
                return;
            }
            if self.history.len() == 32 {
                self.history.remove(0);
            }
            self.history.push(page);
        }
        self.page = Some(self.start(item, tab));
    }

    pub(crate) fn open_kiln(&mut self, wall: Item, contents: [Option<Stack>; 3]) {
        self.open(wall, Tab::Uses);
        if let Some(page) = &mut self.page {
            page.title = Some("陶窑说明");
        }
        if wall != Item::FiredAdobe {
            return;
        }
        let blank = contents[2].map_or(Item::DryJar, |stack| match stack.item {
            Item::CeramicJar => Item::DryJar,
            Item::CeramicPot => Item::DryPot,
            Item::FiredBrick | Item::RefractoryBrick => Item::DryBrick,
            item => item,
        });
        let fuel = contents[0].map_or(Item::Log, |stack| stack.item);
        if let Some(page) = &mut self.page {
            page.expanded = self
                .entries
                .iter()
                .position(|entry| {
                    entry.uses(wall)
                        && entry
                            .parts
                            .iter()
                            .any(|part| part.role == Role::Input && part.items.contains(&blank))
                        && entry
                            .parts
                            .iter()
                            .any(|part| part.role == Role::Fuel && part.items.contains(&fuel))
                })
                .or(page.expanded);
        }
    }

    pub fn panel(&self, placement: Placement) -> Option<Rect> {
        self.page?;
        let s = placement.scale;
        let edge = placement.pack_left - 8.0 * s;
        let width = (edge - 8.0 * s).min(placement.lookup_max_width);
        (width >= 45.0 * s).then_some([edge - width, placement.panel[1], width, placement.panel[3]])
    }

    pub fn item_at(&self, placement: Placement, cursor: PhysicalPosition<f64>) -> Option<Item> {
        match self.view(placement)?.target(cursor) {
            Some(Action::Item(item)) => Some(item),
            _ => None,
        }
    }

    pub fn activate(&mut self, action: Action, alternative: bool) {
        let Some(page) = self.page else { return };
        match action {
            Action::Back => {
                if let Some(back) = self.history.pop() {
                    self.page = Some(back);
                } else {
                    self.back_to_handbook = self.return_to_handbook;
                }
            }
            Action::Close => self.close(),
            Action::Tab(tab) if tab != page.tab => {
                self.page = Some(Page {
                    title: page.title,
                    ..self.start(page.item, tab)
                })
            }
            Action::Tab(_) => {}
            Action::Toggle(index) => {
                self.page = Some(Page {
                    expanded: (page.expanded != Some(index)).then_some(index),
                    ..page
                });
            }
            Action::Item(item) => {
                self.open(item, if alternative { Tab::Uses } else { Tab::Obtain })
            }
        }
    }

    pub fn click(
        &mut self,
        placement: Placement,
        cursor: PhysicalPosition<f64>,
        alternative: bool,
    ) -> bool {
        let Some(view) = self
            .view(placement)
            .filter(|view| contains(view.panel, cursor))
        else {
            return false;
        };
        if let Some(action) = view.target(cursor)
            && (!alternative || matches!(action, Action::Item(_)))
        {
            self.activate(action, alternative);
        }
        true
    }

    pub fn scroll(
        &mut self,
        placement: Placement,
        cursor: PhysicalPosition<f64>,
        lines: f32,
    ) -> bool {
        let Some(view) = self
            .view(placement)
            .filter(|view| contains(view.panel, cursor))
        else {
            return false;
        };
        if lines.is_finite()
            && let Some(page) = &mut self.page
        {
            page.offset =
                (page.offset + 23.0 * placement.scale * lines).clamp(0.0, view.max_offset);
        }
        true
    }

    fn view(&self, placement: Placement) -> Option<View> {
        let page = self.page?;
        let panel = self.panel(placement)?;
        let [left, top, width, height] = panel;
        let s = placement.scale;
        let button = 12.0 * s;
        let inner = width - 8.0 * s;
        let mut view = View {
            panel,
            widgets: Vec::new(),
            max_offset: 0.0,
            thumb: None,
        };
        let can_back = !self.history.is_empty() || self.return_to_handbook;
        if can_back {
            view.add(
                [left + 3.0 * s, top + 4.0 * s, button, button],
                Face::Button("<".into(), false),
                Some(Action::Back),
            );
        }
        view.add(
            [
                left + width - button - 3.0 * s,
                top + 4.0 * s,
                button,
                button,
            ],
            Face::Button("x".into(), false),
            Some(Action::Close),
        );
        let narrow = width < 83.0 * s;
        let name_x = if narrow {
            left + width * 0.5 - 6.0 * s
        } else {
            left + if can_back { 16.0 } else { 4.0 } * s
        };
        let name_w = (left + width - 18.0 * s - name_x).max(0.0);
        view.add(
            [name_x, top + 4.0 * s, button, button],
            Face::Icon(page.item),
            None,
        );
        view.add(
            if narrow {
                [left + 4.0 * s, top + 18.0 * s, inner, button]
            } else {
                [
                    name_x + 13.0 * s,
                    top + 5.0 * s,
                    (name_w - 13.0 * s).max(0.0),
                    button,
                ]
            },
            Face::Text(
                page.title.unwrap_or_else(|| item_name(page.item)).into(),
                TEXT,
            ),
            None,
        );
        for (index, (tab, label)) in [(Tab::Obtain, "获取方式"), (Tab::Uses, "用途")]
            .into_iter()
            .enumerate()
        {
            view.add(
                [
                    left + 4.0 * s + index as f32 * inner * 0.5,
                    top + if narrow { 33.0 } else { 21.0 } * s,
                    inner * 0.5,
                    14.0 * s,
                ],
                Face::Button(
                    (if narrow && tab == Tab::Obtain {
                        "获取"
                    } else {
                        label
                    })
                    .into(),
                    page.tab == tab,
                ),
                Some(Action::Tab(tab)),
            );
        }
        let start = top + if narrow { 51.0 } else { 39.0 } * s;
        let bottom = top + height - 4.0 * s;
        let mut rows = Vec::new();
        for method in METHODS {
            let mut rules = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, rule)| {
                    rule.method == method && Self::matches(rule, page.item, page.tab)
                })
                .peekable();
            if rules.peek().is_none() {
                continue;
            }
            rows.push(Row::Category(method_name(method)));
            for (index, rule) in rules {
                let title = rule_title(rule, page.item, page.tab);
                rows.push(Row::Rule(index, title, page.expanded == Some(index)));
                if page.expanded == Some(index) {
                    if let Some(grid) = rule.grid {
                        rows.push(Row::Grid(grid));
                    }
                    if let Some(ticks) = rule.ticks {
                        rows.push(Row::Text(
                            format!("{:.1} 秒", f32::from(ticks) / 20.0),
                            MUTED,
                        ));
                    }
                    if !rule.phases.is_empty() {
                        rows.push(Row::Text("工序".into(), ACTIVE));
                        for &phase in &rule.phases {
                            for line in wrap(&phase_label(phase), inner - 5.0 * s, s) {
                                rows.push(Row::Text(line, TEXT));
                            }
                        }
                    }
                    for role in [
                        Role::Product,
                        Role::Station,
                        Role::Input,
                        Role::Tool,
                        Role::Fuel,
                        Role::Returned,
                    ] {
                        let mut parts = rule
                            .parts
                            .iter()
                            .filter(|part| part.role == role)
                            .peekable();
                        if parts.peek().is_some() {
                            rows.push(Row::Text(role_name(role).into(), ACTIVE));
                        }
                        for part in parts {
                            for (index, &item) in part.items.iter().enumerate() {
                                rows.push(Row::Item(item, index > 0, part.count));
                            }
                        }
                    }
                    for line in wrap(rule.note, inner - 5.0 * s, s) {
                        rows.push(Row::Text(line, MUTED));
                    }
                }
            }
        }
        if rows.is_empty() {
            let message = if page.tab == Tab::Obtain {
                "暂无获取途径"
            } else {
                "暂无直接用途"
            };
            rows.push(Row::Text(message.into(), MUTED));
        }
        let length = rows.iter().map(|row| row.height() * s).sum::<f32>();
        let body = (bottom - start).max(0.0);
        view.max_offset = (length - body).max(0.0);
        let offset = page.offset.min(view.max_offset);
        if view.max_offset > 0.0 {
            let handle = (body * body / length).max(9.0 * s).min(body);
            view.thumb = Some([
                left + width - 3.0 * s,
                start + (body - handle) * (offset / view.max_offset),
                1.5 * s,
                handle,
            ]);
        }
        let mut y = start - offset;
        for row in rows {
            let height = row.height() * s;
            if y >= start - 0.01 && y + height <= bottom + 0.01 {
                let x = left + 4.0 * s;
                match row {
                    Row::Category(label) => view.add(
                        [x, y + 2.0 * s, inner, height],
                        Face::Text(label.into(), ACTIVE),
                        None,
                    ),
                    Row::Rule(index, title, selected) => view.add(
                        [x, y, inner, height - s],
                        Face::Rule(title, selected),
                        Some(Action::Toggle(index)),
                    ),
                    Row::Text(label, color) => view.add(
                        [x + 2.0 * s, y + s, inner - 4.0 * s, height],
                        Face::Text(label, color),
                        None,
                    ),
                    Row::Item(item, alternative, count) => {
                        let action = Some(Action::Item(item));
                        view.add(
                            [x + 2.0 * s, y, 12.0 * s, 12.0 * s],
                            Face::Icon(item),
                            action,
                        );
                        let show_count = count > 1 || count == 1 && !narrow;
                        let count_width = if show_count { 10.0 * s } else { 0.0 };
                        view.add(
                            [
                                x + 15.0 * s,
                                y + s,
                                inner - 17.0 * s - count_width,
                                11.0 * s,
                            ],
                            Face::Text(
                                if alternative {
                                    format!("或 {}", item_name(item))
                                } else {
                                    item_name(item).into()
                                },
                                TEXT,
                            ),
                            action,
                        );
                        if show_count {
                            view.add(
                                [x + inner - count_width, y + s, count_width, 11.0 * s],
                                Face::Text(count.to_string(), MUTED),
                                action,
                            );
                        }
                    }
                    Row::Grid(grid) => {
                        for iy in 0..grid.edge {
                            for ix in 0..grid.edge {
                                let item =
                                    grid.cells[iy * 3 + ix].map(|ingredient| ingredient.items()[0]);
                                view.add(
                                    [
                                        x + (2.0 + ix as f32 * 12.0) * s,
                                        y + (1.0 + iy as f32 * 12.0) * s,
                                        11.0 * s,
                                        11.0 * s,
                                    ],
                                    Face::Cell(item),
                                    item.map(Action::Item),
                                );
                            }
                        }
                    }
                }
            }
            y += height;
        }
        Some(view)
    }
}

const METHODS: [Method; 5] = [
    Method::Gathering,
    Method::Drops,
    Method::Crafting,
    Method::Processing,
    Method::Eating,
];

fn method_name(method: Method) -> &'static str {
    match method {
        Method::Gathering => "采集",
        Method::Drops => "生物产出",
        Method::Crafting => "制作",
        Method::Processing => "加工",
        Method::Eating => "饮食",
    }
}

fn rule_name(title: &'static str) -> &'static str {
    match title {
        "Backpack" => "随身合成",
        "Workbench" => "工作台",
        "Bind a small stone tool" => "绑制小石工具",
        "Carve a bowl" => "雕木碗",
        "Save soybean seed" => "大豆留种",
        "Prepare a fruit plate" => "准备果蔬盘",
        "Grind wheat" => "研磨小麦",
        "Build and light a campfire" => "搭建并点燃火堆",
        "Boil one cup" => "热石烧水",
        "Boil a pot of water" => "陶锅煮水",
        "Cook in a clay pot" => "陶锅炊煮",
        "Roast at the campfire" => "火堆烤制",
        "Bake flatbread" => "烤麦饼",
        "Air-dry on the ground" => "晾干器坯",
        "Set the kiln walls" => "窑壁定型",
        "Repair a kiln wall" => "修补窑壁",
        "Fire in the set kiln" => "柴火烧制",
        "Fire refractory bricks" => "烧高温砖",
        "Fire a vessel with charcoal" => "木炭烧陶",
        "Carbonize logs in an earth pit" => "炭坑制炭",
        "Mine exposed iron ore" => "开采铁矿石",
        "Mine exposed rock" => "开采整石",
        "Chop natural timber" => "砍伐原木",
        "Peel a placed log" => "原木去皮",
        "Carve a workbench" => "雕制工作台",
        "Cut on the board" => "分切食材",
        "Store water in a jar" => "向陶罐存水",
        "Draw water from a jar" => "从陶罐取水",
        "Consume and keep the container" => "饮食后返容器",
        "Smelt iron" => "熔炼铁矿",
        _ => title,
    }
}

fn rule_title(rule: &Entry, focus: Item, tab: Tab) -> String {
    let title = rule_name(rule.title);
    let product = rule.parts.iter().find(|part| {
        part.role == Role::Product && (tab == Tab::Uses || part.items.contains(&focus))
    });
    let amount = product.filter(|part| part.count > 1).map(|part| part.count);
    let summary = if tab == Tab::Uses
        && let Some(output) = product.and_then(|part| part.items.first())
    {
        let output = item_name(*output);
        if matches!(rule.title, "Workbench" | "Backpack") {
            format!("{output} / {title}")
        } else {
            format!("{title} / {output}")
        }
    } else {
        title.into()
    };
    match amount {
        Some(count) => format!("{summary} ×{count}"),
        None => summary,
    }
}

fn phase_label(phase: Phase) -> String {
    match phase {
        Phase::AirDry { seconds } => format!("阴干 {seconds} 秒"),
        Phase::DryFire { seconds } => format!("干烧 {seconds} 秒"),
        Phase::Cover { within_seconds } => format!("点火后 {within_seconds} 秒内覆土"),
        Phase::Hold {
            seconds,
            min_celsius,
        } => {
            let stage = if min_celsius >= 800 {
                "高温档"
            } else {
                "烧成温档"
            };
            format!("{stage}保温 {seconds} 秒")
        }
        Phase::Cool { .. } => "冷却到可操作后继续".into(),
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Input => "投入",
        Role::Tool => "工具",
        Role::Fuel => "燃料",
        Role::Station => "工位",
        Role::Product => "产出",
        Role::Returned => "返还",
    }
}

fn item_name(item: Item) -> &'static str {
    catalog_data::entries()
        .iter()
        .find(|entry| entry.item == item)
        .map_or(item.label(), |entry| entry.name)
}

fn wrap(text: &str, width: f32, scale: f32) -> Vec<String> {
    let mut rows = Vec::new();
    let mut line = String::new();
    let mut length = 0.0;
    let space = font::interface(scale, ' ').advance;
    for word in text.split_whitespace() {
        let word_length = word
            .chars()
            .map(|ch| font::interface(scale, ch).advance)
            .sum::<f32>();
        if !line.is_empty() && length + space + word_length > width {
            rows.push(std::mem::take(&mut line));
            length = 0.0;
        }
        if !line.is_empty() {
            line.push(' ');
            length += space;
        }
        if word_length <= width {
            line.push_str(word);
            length += word_length;
            continue;
        }
        for letter in word.chars() {
            let advance = font::interface(scale, letter).advance;
            if !line.is_empty() && length + advance > width {
                rows.push(std::mem::take(&mut line));
                length = 0.0;
            }
            line.push(letter);
            length += advance;
        }
    }
    if !line.is_empty() {
        rows.push(line);
    }
    rows
}

enum Row {
    Category(&'static str),
    Rule(usize, String, bool),
    Grid(Grid),
    Item(Item, bool, u16),
    Text(String, [f32; 4]),
}

impl Row {
    fn height(&self) -> f32 {
        match self {
            Self::Grid(grid) => 4.0 + grid.edge as f32 * 12.0,
            Self::Rule(..) | Self::Category(_) => 15.0,
            Self::Item(..) | Self::Text(..) => 12.0,
        }
    }
}

enum Face {
    Button(String, bool),
    Rule(String, bool),
    Text(String, [f32; 4]),
    Icon(Item),
    Cell(Option<Item>),
}

struct Widget {
    rect: Rect,
    face: Face,
    action: Option<Action>,
}

struct View {
    panel: Rect,
    widgets: Vec<Widget>,
    max_offset: f32,
    thumb: Option<Rect>,
}

impl View {
    fn add(&mut self, rect: Rect, face: Face, action: Option<Action>) {
        self.widgets.push(Widget { rect, face, action });
    }

    fn target(&self, cursor: PhysicalPosition<f64>) -> Option<Action> {
        self.widgets
            .iter()
            .find(|widget| widget.action.is_some() && contains(widget.rect, cursor))
            .and_then(|widget| widget.action)
    }
}

pub(super) fn draw(
    canvas: &mut Canvas,
    lookup: &Lookup,
    placement: Placement,
    cursor: Option<PhysicalPosition<f64>>,
) {
    let Some(view) = lookup.view(placement) else {
        return;
    };
    let old = canvas.scale;
    canvas.scale = placement.scale;
    let s = placement.scale;
    let [x, y, w, h] = view.panel;
    canvas.rect(x, y, w, h, PANEL);
    canvas.rect(x, y, w, 18.0 * s, [0.033, 0.068, 0.081, 0.94]);
    for widget in &view.widgets {
        let [x, y, w, h] = widget.rect;
        let hovered =
            widget.action.is_some() && cursor.is_some_and(|point| contains(widget.rect, point));
        match &widget.face {
            Face::Text(text, color) => {
                if hovered {
                    canvas.rect(x, y, w, h, [0.10, 0.15, 0.18, 0.95]);
                }
                canvas.catalog_text(widget.rect, text, *color);
            }
            Face::Button(label, selected) | Face::Rule(label, selected) => {
                let background = if *selected || hovered {
                    [0.12, 0.23, 0.27, 0.95]
                } else {
                    [0.046, 0.081, 0.094, 0.95]
                };
                canvas.rect(x, y, w, h, background);
                let inset = if matches!(widget.face, Face::Rule(..)) {
                    10.0
                } else {
                    2.0
                };
                if inset > 2.0 {
                    canvas.catalog_text(
                        [x + 2.0 * s, y + 2.0 * s, 7.0 * s, h],
                        if *selected { "-" } else { "+" },
                        MUTED,
                    );
                }
                canvas.catalog_text(
                    [
                        x + inset * s,
                        y + 2.0 * s,
                        (w - (inset + 1.0) * s).max(0.0),
                        h,
                    ],
                    label,
                    if *selected { ACTIVE } else { TEXT },
                );
            }
            Face::Icon(item) => {
                if hovered {
                    canvas.rect(x, y, w, h, [0.10, 0.15, 0.18, 0.95]);
                }
                canvas.catalog_icon(widget.rect, *item);
            }
            Face::Cell(item) => {
                canvas.rect(
                    x,
                    y,
                    w,
                    h,
                    if hovered {
                        [0.20, 0.27, 0.28, 1.0]
                    } else {
                        [0.15, 0.17, 0.18, 1.0]
                    },
                );
                if let Some(item) = item {
                    canvas.catalog_icon(widget.rect, *item);
                }
            }
        }
    }
    if let Some([x, y, w, h]) = view.thumb {
        canvas.rect(x, y, w, h, MUTED);
    }
    if let Some(pos) = cursor
        && let Some(Action::Item(item)) = view.target(pos)
    {
        let name = item_name(item);
        let width = canvas.text_width(name) + 8.0 * s;
        let height = 14.0 * s;
        let x = (pos.x as f32 + 6.0 * s).min(canvas.size[0] - width);
        let y = (pos.y as f32 + 8.0 * s).min(canvas.size[1] - height);
        canvas.rect(x, y, width, height, [0.015, 0.041, 0.039, 0.98]);
        canvas.catalog_text(
            [x + 4.0 * s, y + 3.0 * s, width - 8.0 * s, height],
            name,
            TEXT,
        );
    }
    canvas.scale = old;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_unspaced_notes_wrap_without_losing_text() {
        let note = "装满燃料格后点火，燃烧时趁火未熄补足这炉的原木。";
        let rows = wrap(note, 90.0, 2.0);
        assert!(rows.len() > 1);
        assert_eq!(rows.concat(), note);
        assert!(rows.iter().all(|row| {
            row.chars()
                .map(|ch| font::interface(2.0, ch).advance)
                .sum::<f32>()
                <= 90.0
        }));
    }

    #[test]
    fn item_navigation_preserves_tab_expansion_and_scroll_across_pack_sizes() {
        let game = Game::stone_age_world(1122);
        let mut lookup = Lookup::default();
        lookup.sync(&game);
        assert!(!lookup.is_open());
        lookup.open(Item::Pebble, Tab::Uses);
        let mut saved = None;
        for size in [(1855, 1190), (984, 748)] {
            let p = super::super::catalog_placement(size);
            let view = lookup.view(p).unwrap();
            let [x, y, w, _] = view.panel;
            assert_eq!(x + w, p.pack_left - 8.0 * p.scale);
            assert!(x >= 8.0 * p.scale);
            let scroll = PhysicalPosition::new(f64::from(x + 4.0), f64::from(y + 40.0));
            assert!(lookup.scroll(p, scroll, 2.0));
            let page = lookup.page.unwrap();
            assert!(page.offset > 0.0);
            lookup.activate(Action::Item(Item::CrudeStoneTool), false);
            assert_eq!(lookup.page.unwrap().tab, Tab::Obtain);
            lookup.activate(Action::Back, false);
            assert_eq!(lookup.page, Some(page));
            saved = lookup.page;
        }
        assert_eq!(saved.unwrap().item, Item::Pebble);
    }
}
