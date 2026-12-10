use engine_core::{
    Game, SmelterModule,
    content::Item,
    guide::{self, Entry, Grid, Method, Phase, Role},
};
use winit::dpi::PhysicalPosition;

use super::{ACTIVE, Canvas, MUTED, TEXT};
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
    expanded: Option<usize>,
    offset: f32,
    layer: Option<i32>,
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
    Layer(Option<i32>),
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
                self.page = Some(self.start(page.item, page.tab));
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
            expanded,
            offset: 0.0,
            layer: None,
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

    pub fn panel(&self, placement: Placement) -> Option<Rect> {
        self.page?;
        let s = placement.scale;
        let edge = placement.pack_left - 8.0 * s;
        let width = (edge - 8.0 * s).min(placement.panel[3] * 0.46);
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
            Action::Tab(tab) if tab != page.tab => self.page = Some(self.start(page.item, tab)),
            Action::Tab(_) => {}
            Action::Toggle(index) => {
                self.page = Some(Page {
                    expanded: (page.expanded != Some(index)).then_some(index),
                    layer: None,
                    ..page
                });
            }
            Action::Layer(layer) => self.page = Some(Page { layer, ..page }),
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
            Face::Text(item_name(page.item).into(), TEXT),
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
                    if let Some(structure) = rule.structure {
                        rows.push(Row::Structure(structure));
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
                    Row::Structure(structure) => {
                        let bounds = structure.axis_bounds(1);
                        let layer = page.layer.filter(|y| bounds.contains(y));
                        let button = (inner - 3.0 * s) / 4.0;
                        let cells = |column: f32| [x + column * (button + s), y, button, 14.0 * s];
                        view.add(
                            cells(0.0),
                            Face::Button("整体".into(), layer.is_none()),
                            Some(Action::Layer(None)),
                        );
                        if let Some(y_level) = layer {
                            view.add(
                                cells(1.0),
                                Face::Button("<".into(), false),
                                (y_level > *bounds.start())
                                    .then_some(Action::Layer(Some(y_level - 1))),
                            );
                            let label = format!(
                                "{}/{}",
                                y_level - bounds.start() + 1,
                                bounds.end() - bounds.start() + 1
                            );
                            view.add(cells(2.0), Face::Text(label, TEXT), None);
                            view.add(
                                cells(3.0),
                                Face::Button(">".into(), false),
                                (y_level < *bounds.end())
                                    .then_some(Action::Layer(Some(y_level + 1))),
                            );
                        } else {
                            view.add(
                                [x + button + s, y, inner - button - s, 14.0 * s],
                                Face::Button("逐层查看".into(), false),
                                Some(Action::Layer(Some(*bounds.start()))),
                            );
                        }
                        view.add(
                            [x, y + 16.0 * s, inner, height - 19.0 * s],
                            Face::Structure(structure, layer),
                            None,
                        );
                    }
                }
            }
            y += height;
        }
        Some(view)
    }
}

pub(crate) fn structure_lines(structure: engine_core::MultiblockBlueprint) -> Vec<String> {
    let cells = || std::iter::once([0_i32; 3]).chain(structure.shell.iter().copied());
    let bounds = |axis: usize| {
        cells().map(|at| at[axis]).min().unwrap_or(0)
            ..=cells().map(|at| at[axis]).max().unwrap_or(0)
    };
    let mut lines = vec!["从下往上搭建，俯视从前排读起".into()];
    for (index, y) in bounds(1).enumerate() {
        let rows: Vec<String> = bounds(2)
            .map(|z| {
                bounds(0)
                    .map(|x| {
                        let at = [x, y, z];
                        if at == [0; 3] {
                            '芯'
                        } else if structure.shell.contains(&at) {
                            '壳'
                        } else {
                            '·'
                        }
                    })
                    .collect()
            })
            .collect();
        lines.push(format!("第 {} 层  {}", index + 1, rows.join(" / ")));
    }
    lines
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
        "Starting ration" => "开局口粮",
        "Gather grass fibers" => "采集草纤维",
        "Cut dry grass" => "割取干草",
        "Break tree leaves" => "采集树叶掉落物",
        "Dig gravel or sand" => "挖沙砾或沙子",
        "Gather riverbed clay" => "采集河床黏土",
        "Draw a cup of raw water" => "用木杯取生水",
        "Milk a cow" => "挤牛奶",
        "Pick up a laid egg" => "捡拾鸡蛋",
        "Cow" => "牛",
        "Sheep" => "羊",
        "Pig" => "猪",
        "Chicken" => "鸡",
        "Freshwater fish" => "淡水鱼",
        "Save soybean seed" => "大豆留种",
        "Prepare a fruit plate" => "准备果蔬盘",
        "Grind wheat" => "研磨小麦",
        "Build and light a campfire" => "搭建并点燃火堆",
        "Boil one cup" => "热石烧水",
        "Boil a pot of water" => "陶锅煮水",
        "Cook in a clay pot" => "陶锅炊煮",
        "Roast on the cooking rack" => "烤架烤制",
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
    let title = if rule.source == "crop.rs" {
        engine_core::CropKind::ALL
            .into_iter()
            .find(|crop| crop.label() == rule.title)
            .map_or(rule.title, |crop| item_name(crop.produce()))
    } else {
        rule_name(rule.title)
    };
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
    Structure(engine_core::MultiblockBlueprint),
    Item(Item, bool, u16),
    Text(String, [f32; 4]),
}

impl Row {
    fn height(&self) -> f32 {
        match self {
            Self::Grid(grid) => 4.0 + grid.edge as f32 * 12.0,
            Self::Structure(_) => 83.0,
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
    Structure(engine_core::MultiblockBlueprint, Option<i32>),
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
    use super::guide_theme as theme;
    let [x, y, w, h] = view.panel;
    canvas.guide_panel([x, y, w, h], theme::PANEL, 0.075);
    canvas.rect(
        x + 1.0,
        y + 1.0,
        (w - 2.0).max(0.0),
        17.0 * s,
        theme::SURFACE,
    );
    for widget in &view.widgets {
        let [x, y, w, h] = widget.rect;
        let hovered =
            widget.action.is_some() && cursor.is_some_and(|point| contains(widget.rect, point));
        match &widget.face {
            Face::Text(text, color) => {
                if hovered {
                    canvas.rect(x, y, w, h, theme::SELECTED);
                }
                canvas.catalog_text(widget.rect, text, *color);
            }
            Face::Button(label, selected) | Face::Rule(label, selected) => {
                let background = if *selected || hovered {
                    theme::SELECTED
                } else {
                    theme::SURFACE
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
                    if *selected { theme::HOVER } else { TEXT },
                );
            }
            Face::Icon(item) => {
                if hovered {
                    canvas.rect(x, y, w, h, theme::SELECTED);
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
                        theme::SELECTED
                    } else {
                        theme::RECESS
                    },
                );
                if let Some(item) = item {
                    canvas.catalog_icon(widget.rect, *item);
                }
            }
            Face::Structure(blueprint, layer) => {
                canvas.rect(x, y, w, h, theme::RECESS);
                canvas.structure_preview(widget.rect, *blueprint, *layer);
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
        canvas.rect(x, y, width, height, theme::RECESS);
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
    fn the_kiln_guide_switches_between_the_same_footprint_and_its_layers() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        lookup.open(Item::KilnCore, Tab::Uses);
        let placement = Placement::new([1600.0, 900.0], 2.0);
        let click_layer = |lookup: &mut Lookup, expected| {
            let view = lookup.view(placement).unwrap();
            let rect = view
                .widgets
                .iter()
                .find_map(|widget| match widget.action {
                    Some(Action::Layer(layer)) if layer == expected => Some(widget.rect),
                    _ => None,
                })
                .unwrap();
            assert!(lookup.click(
                placement,
                PhysicalPosition::new(
                    f64::from(rect[0] + rect[2] / 2.0),
                    f64::from(rect[1] + rect[3] / 2.0)
                ),
                false
            ));
        };
        let check = |lookup: &Lookup, expected| {
            assert!(lookup.view(placement).unwrap().widgets.iter().any(|widget| matches!(
                widget.face, Face::Structure(blueprint, layer) if blueprint == engine_core::KILN_STRUCTURE.blueprint() && layer == expected
            )));
        };
        check(&lookup, None);
        click_layer(&mut lookup, Some(-1));
        click_layer(&mut lookup, Some(0));
        check(&lookup, Some(0));
        click_layer(&mut lookup, Some(1));
        check(&lookup, Some(1));
        click_layer(&mut lookup, None);
        check(&lookup, None);
        assert!(
            structure_lines(engine_core::KILN_STRUCTURE.blueprint())[2].contains("壳芯壳 / ·壳·")
        );
    }

    #[test]
    fn wider_windows_grow_lookup_only_until_the_height_cap() {
        let mut lookup = Lookup::default();
        lookup.open(Item::FireDrill, Tab::Obtain);
        let width = |width| lookup.panel(Placement::new([width, 500.0], 2.0)).unwrap()[2];
        assert!(width(690.0) < width(1000.0));
        assert_eq!(width(1400.0), width(2000.0));
    }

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
