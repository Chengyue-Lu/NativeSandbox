use engine_core::{
    CraftingStation, Game, SmelterModule, TICK_INTERVAL,
    content::Item,
    guide::{self, CampStation, Entry, Grid, KilnBatch, Method, Part, Phase, Role, Variant},
    research::{self, Project, STUDIES, Status, Unlock},
};
use winit::dpi::PhysicalPosition;

use super::{ACTIVE, Canvas, MUTED, TEXT, chrome::Navigation};
use crate::{
    catalog::{Placement, Rect, contains},
    catalog_data, font,
};

const BODY_SCALE: f32 = 0.90;
const NOTE_SCALE: f32 = 0.77;
const NOTE_COLOR: [f32; 4] = [0.68, 0.84, 0.80, 1.0];
const OPTION_PITCH: f32 = 12.0;
const MIN_CONTENT_WIDTH: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tab {
    Obtain,
    Uses,
}

impl Tab {
    pub fn binding(self) -> crate::bindings::Control {
        match self {
            Self::Obtain => crate::bindings::Control::Obtain,
            Self::Uses => crate::bindings::Control::Uses,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TabView {
    expanded: Option<usize>,
    offset: Option<f32>,
    layer: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Page {
    topic: Topic,
    tab: Tab,
    worksite: bool,
    tabs: [TabView; 2],
}

impl Page {
    fn current(&self) -> &TabView {
        &self.tabs[self.tab as usize]
    }

    fn current_mut(&mut self) -> &mut TabView {
        &mut self.tabs[self.tab as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Topic {
    Item(Item),
    Camp(CampStation),
}

impl From<Item> for Topic {
    fn from(item: Item) -> Self {
        Self::Item(item)
    }
}

impl Topic {
    pub fn is_retired(self) -> bool {
        matches!(self, Self::Item(item) if item.is_retired())
    }

    fn label(self) -> &'static str {
        match self {
            Self::Item(item) => item_name(item),
            Self::Camp(CampStation::Fire) => "火堆",
            Self::Camp(CampStation::Rack) => "火堆与烤架",
            Self::Camp(CampStation::Pot) => "火堆与陶锅",
        }
    }

    fn icon(self) -> Option<Item> {
        match self {
            Self::Item(item) => Some(item),
            Self::Camp(CampStation::Rack) => Some(Item::CookingRack),
            Self::Camp(CampStation::Pot) => Some(Item::CeramicPot),
            Self::Camp(CampStation::Fire) => None,
        }
    }
}

#[derive(Default)]
pub(crate) struct Lookup {
    world: Option<(bool, Option<SmelterModule>, bool)>,
    research: Option<u16>,
    research_status: [Option<Status>; STUDIES.len()],
    entries: Vec<Entry>,
    page: Option<Page>,
    history: Vec<Page>,
    pub return_to_parent: bool,
    pub back_to_parent: bool,
    pub pending_recipe: Option<RecipeAction>,
    pub transfer_feedback: Option<&'static str>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Action {
    Back,
    Close,
    Tab(Tab),
    Toggle(usize),
    Layer(Option<i32>),
    Item(Item),
    Link(Topic, Tab),
    FillRecipe(usize),
    CraftRecipe(usize),
}

#[derive(Clone, Copy)]
pub(crate) enum RecipeAction {
    Fill(usize),
    Craft(usize),
}

impl Lookup {
    pub fn sync(&mut self, game: &Game) {
        let mode = game.survival();
        self.research = mode.and_then(|mode| mode.crafting().research_mask());
        self.research_status = std::array::from_fn(|index| {
            mode.and_then(|mode| mode.research_status(STUDIES[index].project, game.tick()))
        });
        let world = (
            game.is_stone_age(),
            game.survival().and_then(|mode| mode.smelter_module()),
            self.research.is_some(),
        );
        if self.world != Some(world) {
            self.world = Some(world);
            self.entries = guide::entries_for_profile(world.0, world.1, world.2);
            self.history.clear();
            if let Some(page) = self.page {
                self.page = Some(self.start(page.topic, page.tab, page.worksite));
            }
        }
    }

    pub fn is_open(&self) -> bool {
        self.page.is_some()
    }

    pub fn has_entries(&self, topic: impl Into<Topic>, tab: Tab) -> bool {
        let topic = topic.into();
        !topic.is_retired()
            && self
                .entries
                .iter()
                .any(|entry| Self::matches(entry, topic, tab))
    }

    pub fn close(&mut self) {
        self.page = None;
        self.history.clear();
        self.back_to_parent = false;
        self.pending_recipe = None;
        self.transfer_feedback = None;
    }

    fn matches(entry: &Entry, topic: Topic, tab: Tab) -> bool {
        Self::matches_rule(entry, topic, tab)
            || matches!((topic, tab), (Topic::Item(item), Tab::Obtain) if entry.returns_container(item))
    }

    fn matches_rule(entry: &Entry, topic: Topic, tab: Tab) -> bool {
        match (topic, tab) {
            (Topic::Item(item), Tab::Obtain) => entry.gets(item),
            (Topic::Item(item), Tab::Uses) => {
                entry.uses(item)
                    || match item {
                        Item::CookingRack => entry.camp_stations.contains(&CampStation::Rack),
                        Item::CeramicPot => entry.camp_stations.contains(&CampStation::Pot),
                        _ => false,
                    }
            }
            (Topic::Camp(CampStation::Fire), Tab::Obtain) => entry.starts_campfire,
            (topic @ Topic::Camp(_), Tab::Obtain) => {
                topic.icon().is_some_and(|item| entry.gets(item))
            }
            (Topic::Camp(CampStation::Fire), Tab::Uses) => !entry.camp_stations.is_empty(),
            (topic @ Topic::Camp(station), Tab::Uses) => {
                entry.camp_stations.contains(&station)
                    || entry.camp_stations.is_empty()
                        && topic.icon().is_some_and(|item| entry.uses(item))
            }
        }
    }

    fn initial_view(&self, topic: Topic, tab: Tab, worksite: bool) -> TabView {
        let expanded = match topic {
            _ if worksite && tab == Tab::Uses => None,
            Topic::Item(item) => METHODS
                .into_iter()
                .find_map(|method| {
                    self.entries.iter().position(|rule| {
                        rule.method == method && Self::matches_rule(rule, topic, tab)
                    })
                })
                .or_else(|| {
                    if tab == Tab::Obtain {
                        self.entries
                            .iter()
                            .position(|rule| rule.returns_container(item))
                    } else {
                        None
                    }
                }),
            Topic::Camp(_) => None,
        };
        TabView {
            expanded,
            offset: Some(0.0),
            layer: None,
        }
    }

    fn start(&self, topic: Topic, tab: Tab, worksite: bool) -> Page {
        Page {
            topic,
            tab,
            worksite,
            tabs: [Tab::Obtain, Tab::Uses].map(|tab| self.initial_view(topic, tab, worksite)),
        }
    }

    pub fn open(&mut self, topic: impl Into<Topic>, tab: Tab) {
        self.open_page(self.start(topic.into(), tab, false));
    }

    pub(crate) fn open_worksite(&mut self, item: Item) {
        self.open_page(self.start(item.into(), Tab::Uses, true));
    }

    fn open_page(&mut self, next: Page) {
        if next.topic.is_retired() {
            return;
        }
        if let Some(page) = self.page {
            if page.topic == next.topic && page.tab == next.tab {
                return;
            }
            if self.history.len() == 32 {
                self.history.remove(0);
            }
            self.history.push(page);
        }
        self.transfer_feedback = None;
        self.page = Some(next);
    }

    pub(crate) fn open_research_result(&mut self, unlock: Unlock) -> bool {
        let (item, tab, project) = match unlock {
            Unlock::Item(item) => (item, Tab::Obtain, Project::for_recipe(item, false)),
            Unlock::BarkPaper => (Item::FiberPaper, Tab::Obtain, Some(Project::BarkPaper)),
            Unlock::Mulch => (Item::Bark, Tab::Uses, Some(Project::RootIrrigation)),
        };
        let topic = Topic::Item(item);
        if topic.is_retired() {
            return false;
        }
        let Some(index) = self.entries.iter().position(|entry| {
            Self::matches_rule(entry, topic, tab)
                && (tab == Tab::Uses || entry.grid.is_some())
                && entry.required_research() == project
        }) else {
            return false;
        };
        self.open(topic, tab);
        self.pending_recipe = None;
        self.transfer_feedback = None;
        if let Some(page) = &mut self.page {
            let tab = page.current_mut();
            tab.expanded = Some(index);
            tab.offset = None;
            tab.layer = None;
        }
        true
    }

    pub(crate) fn focus_crop(&mut self, crop: engine_core::CropKind, cultivated: bool) {
        let Some(page) = &mut self.page else {
            return;
        };
        if let Some(index) = self.entries.iter().position(|entry| {
            entry.source == "crop.rs"
                && entry.title == crop.label()
                && entry.uses(crop.planting_item()) == cultivated
                && Self::matches(entry, page.topic, page.tab)
        }) {
            let tab = page.current_mut();
            tab.expanded = Some(index);
            tab.offset = None;
        }
    }

    fn research_note(&self, project: Project) -> Option<String> {
        self.research?;
        let study = project.study();
        let title = study.title;
        Some(match self.research_status[project as usize] {
            Some(Status::Complete) => format!("已研究  {title}"),
            Some(Status::Waiting) => format!("已记录，待研究  {title}"),
            Some(Status::Running { seconds }) => format!("研究中  {title}，剩余 {seconds} 秒"),
            Some(Status::Paused { seconds }) => format!("研究暂停  {title}，剩余 {seconds} 秒"),
            None => format!("未观察  {title}（{}）", study.observation.label()),
        })
    }

    pub fn panel(&self, placement: Placement) -> Option<Rect> {
        self.page?;
        let s = placement.scale;
        let inset = 8.0 * s;
        let width = placement.pack_left - 2.0 * inset;
        (width >= 45.0 * s).then_some([inset, placement.panel[1], width, placement.panel[3]])
    }

    pub fn topic_at(
        &self,
        placement: Placement,
        station: CraftingStation,
        cursor: PhysicalPosition<f64>,
    ) -> Option<Topic> {
        match self.view(placement, station)?.target(cursor) {
            Some(Action::Item(item)) => Some(Topic::Item(item)),
            Some(Action::Link(topic, _)) => Some(topic),
            _ => None,
        }
    }

    pub fn activate(&mut self, action: Action, alternative: bool) {
        let Some(mut page) = self.page else { return };
        match action {
            Action::Back => {
                if let Some(back) = self.history.pop() {
                    self.page = Some(back);
                } else {
                    self.back_to_parent = self.return_to_parent;
                }
            }
            Action::Close => self.close(),
            Action::Tab(tab) => {
                page.tab = tab;
                self.page = Some(page);
            }
            Action::Toggle(index) => {
                let tab = page.current_mut();
                tab.expanded = (tab.expanded != Some(index)).then_some(index);
                tab.layer = None;
                self.page = Some(page);
            }
            Action::Layer(layer) => {
                page.current_mut().layer = layer;
                self.page = Some(page);
            }
            Action::Item(item) => {
                self.open(item, if alternative { Tab::Uses } else { Tab::Obtain })
            }
            Action::Link(topic, tab) => self.open(topic, if alternative { Tab::Uses } else { tab }),
            Action::FillRecipe(id) | Action::CraftRecipe(id) => {
                self.pending_recipe = Some(if matches!(action, Action::FillRecipe(_)) {
                    RecipeAction::Fill(id)
                } else {
                    RecipeAction::Craft(id)
                });
                self.transfer_feedback = None;
            }
        }
    }

    pub fn click(
        &mut self,
        placement: Placement,
        station: CraftingStation,
        origin: PhysicalPosition<f64>,
        cursor: PhysicalPosition<f64>,
        alternative: bool,
    ) -> bool {
        let Some(view) = self
            .view(placement, station)
            .filter(|view| contains(view.panel, cursor))
        else {
            return false;
        };
        let target = view
            .widgets
            .iter()
            .find(|widget| widget.action.is_some() && contains(widget.rect, cursor))
            .filter(|widget| contains(widget.rect, origin))
            .and_then(|widget| widget.action);
        if let Some(action) = target
            && (!alternative || matches!(action, Action::Item(_) | Action::Link(_, _)))
        {
            if matches!(action, Action::Toggle(_))
                && let Some(page) = &mut self.page
            {
                page.current_mut().offset = Some(view.offset);
            }
            self.activate(action, alternative);
            true
        } else {
            false
        }
    }

    pub fn scroll(
        &mut self,
        placement: Placement,
        station: CraftingStation,
        cursor: PhysicalPosition<f64>,
        lines: f32,
    ) -> bool {
        let Some(view) = self
            .view(placement, station)
            .filter(|view| contains(view.panel, cursor))
        else {
            return false;
        };
        if lines.is_finite()
            && let Some(page) = &mut self.page
        {
            page.current_mut().offset =
                Some((view.offset + 23.0 * view.scale * lines).clamp(0.0, view.max_offset));
        }
        true
    }

    fn view(&self, placement: Placement, station: CraftingStation) -> Option<View> {
        let page = self.page?;
        let tab = page.current();
        let panel = self.panel(placement)?;
        let [left, top, width, height] = panel;
        let s = placement.scale.min(width / MIN_CONTENT_WIDTH);
        let button = 12.0 * s;
        let nav = 13.0 * s;
        let inner = width - 8.0 * s;
        let text_width = inner - 4.0 * s;
        let body_scale = font::relative_interface_scale(s, BODY_SCALE);
        let note_scale = font::relative_interface_scale(s, NOTE_SCALE);
        let mut view = View {
            panel,
            scale: s,
            widgets: Vec::new(),
            max_offset: 0.0,
            offset: 0.0,
            thumb: None,
        };
        let can_back = !self.history.is_empty() || self.return_to_parent;
        if can_back {
            view.add(
                [left + 3.0 * s, top + 3.0 * s, nav, nav],
                Face::Navigation(Navigation::Back),
                Some(Action::Back),
            );
        }
        view.add(
            [left + width - nav - 3.0 * s, top + 3.0 * s, nav, nav],
            Face::Navigation(Navigation::Close),
            Some(Action::Close),
        );
        let name_x = left + if can_back { 18.0 } else { 4.0 } * s;
        let name_w = (left + width - 18.0 * s - name_x).max(0.0);
        let icon_space = if let Some(item) = page.topic.icon() {
            view.add(
                [name_x, top + 4.0 * s, button, button],
                Face::Icon(item),
                None,
            );
            13.0 * s
        } else {
            0.0
        };
        view.add(
            [
                name_x + icon_space,
                top + 3.0 * s,
                (name_w - icon_space).max(0.0),
                nav,
            ],
            Face::Title(page.topic.label()),
            None,
        );
        let tab_gap = 1.5 * s;
        let tab_width = (inner - tab_gap) * 0.5;
        for (index, (tab, label)) in [(Tab::Obtain, "获取方式"), (Tab::Uses, "用途")]
            .into_iter()
            .enumerate()
        {
            view.add(
                [
                    left + 4.0 * s + index as f32 * (tab_width + tab_gap),
                    top + 21.0 * s,
                    tab_width,
                    14.0 * s,
                ],
                Face::Button(label.into(), page.tab == tab),
                Some(Action::Tab(tab)),
            );
        }
        let mut start = top + 39.0 * s;
        if matches!(
            page.topic,
            Topic::Camp(_) | Topic::Item(Item::CookingRack | Item::CeramicPot)
        ) {
            let links = [
                (CampStation::Fire, "火堆"),
                (CampStation::Rack, "烤架"),
                (CampStation::Pot, "陶锅"),
            ];
            for (index, (camp, name)) in links.into_iter().enumerate() {
                let topic = Topic::Camp(camp);
                let cell = inner / 3.0;
                view.add(
                    [
                        left + 4.0 * s + index as f32 * cell,
                        start,
                        cell - s,
                        12.0 * s,
                    ],
                    Face::Button(name.into(), page.topic == topic),
                    Some(Action::Link(topic, page.tab)),
                );
            }
            start += 15.0 * s;
        }
        if let Some(feedback) = self.transfer_feedback {
            for line in wrap(feedback, inner - 3.0 * s, body_scale) {
                view.add(
                    [left + 4.0 * s, start, inner, 12.0 * s],
                    Face::Text(line, ACTIVE),
                    None,
                );
                start += 12.0 * s;
            }
        }
        let bottom = top + height - 4.0 * s;
        let mut rows = Vec::new();
        for method in METHODS {
            let rules = self.entries.iter().enumerate().filter(|(_, rule)| {
                rule.method == method && Self::matches_rule(rule, page.topic, page.tab)
            });
            let mut groups: Vec<Vec<(usize, &Entry)>> = Vec::new();
            for (index, rule) in rules {
                if let Some(group) = groups.iter_mut().find(|group| {
                    let first = group[0].1;
                    first.shares_grid_family(rule)
                        || same_kiln_group(first, rule)
                        || is_timber_order(first) && is_timber_order(rule)
                }) {
                    group.push((index, rule));
                } else {
                    groups.push(vec![(index, rule)]);
                }
            }
            if groups.is_empty() {
                continue;
            }
            rows.push(Row::Category(method_name(method)));
            for group in groups {
                let (index, rule) = group[0];
                let expanded = tab.expanded == Some(index);
                let timber = is_timber_order(rule);
                let title = if timber {
                    rule.title.into()
                } else if let Some(batch) = rule.kiln_batch {
                    match batch {
                        KilnBatch::Pottery => "烧制陶器".into(),
                        KilnBatch::LargePottery => "大陶窑烧制陶器".into(),
                        KilnBatch::Bricks | KilnBatch::LargeBricks => {
                            let kiln = if batch == KilnBatch::Bricks {
                                "小窑"
                            } else {
                                "大陶窑"
                            };
                            let grade = match brick_product(rule) {
                                Item::RefractoryBrick => "高温砖",
                                Item::PavingBrick => "铺地砖",
                                _ => "普通砖",
                            };
                            format!("{kiln}烧{grade}")
                        }
                    }
                } else if group.len() > 1 {
                    let output = rule
                        .parts
                        .iter()
                        .find(|part| part.role == Role::Product)
                        .expect("grid product");
                    format!("制作{}", item_name(output.items[0]))
                } else {
                    rule_title(rule, page.topic, page.tab)
                };
                let icon = if timber {
                    Some(Item::WoodTimberMachine)
                } else {
                    rule.parts
                        .iter()
                        .find(|part| part.role == Role::Product)
                        .or_else(|| {
                            rule.parts
                                .iter()
                                .find(|part| part.role == Role::Station || part.role == Role::Input)
                        })
                        .and_then(|part| part.items.first())
                        .copied()
                };
                let width = inner - (if icon.is_some() { 15.0 } else { 3.0 } + 9.0) * s;
                let lines = compact_rule_title(&title, width, body_scale);
                rows.push(Row::Rule(index, title, expanded, icon, lines));
                if !expanded
                    && (rule.kiln_batch.is_some()
                        || group.len() > 1
                        || !rule.variants.is_empty()
                        || rule
                            .parts
                            .iter()
                            .any(|part| part.role == Role::Input && part.items.len() > 1))
                {
                    let mut previews = Vec::new();
                    if rule.kiln_batch.is_some() {
                        for role in [Role::Input, Role::Fuel] {
                            for (_, batch) in &group {
                                if let Some(item) = batch
                                    .parts
                                    .iter()
                                    .find(|part| part.role == role)
                                    .and_then(|part| part.items.first())
                                    .copied()
                                    && !previews.contains(&item)
                                {
                                    previews.push(item);
                                }
                            }
                        }
                    } else {
                        for item in group
                            .iter()
                            .flat_map(|(_, entry)| {
                                entry
                                    .parts
                                    .iter()
                                    .filter(|p| matches!(p.role, Role::Input | Role::Tool))
                                    .flat_map(|p| p.items.iter().copied())
                            })
                            .chain(
                                rule.variants
                                    .iter()
                                    .filter_map(|variant| variant.input.first().copied()),
                            )
                        {
                            if !previews.contains(&item) {
                                previews.push(item);
                            }
                        }
                    }
                    rows.push(Row::Preview(index, previews));
                }
                if tab.expanded == Some(index) {
                    if timber {
                        timber_rows(
                            &mut rows,
                            &group,
                            station,
                            text_width,
                            note_scale,
                            inner >= 90.0 * s,
                        );
                        continue;
                    }
                    if rule.kiln_batch.is_some() {
                        kiln_rows(&mut rows, &group, text_width, note_scale);
                        continue;
                    }
                    if rule.method == Method::Storage {
                        rows.extend(
                            wrap(rule.note, text_width, note_scale)
                                .into_iter()
                                .map(Row::Note),
                        );
                        for part in &rule.parts {
                            match part.role {
                                Role::Station => {
                                    for &item in &part.items {
                                        rows.push(Row::Item(item, false, quantity_label(part)));
                                    }
                                }
                                Role::Input => {
                                    rows.push(Row::Category("可存放"));
                                    let columns = ((inner / (OPTION_PITCH * s)) as usize).max(1);
                                    rows.extend(part.items.chunks(columns).map(Row::ItemOptions));
                                }
                                _ => {}
                            }
                        }
                        continue;
                    }
                    let available = |rule: &Entry| {
                        rule.required_research()
                            .is_none_or(|project| research::available(self.research, project))
                    };
                    if let Some(label) =
                        rule.required_research().and_then(|p| self.research_note(p))
                    {
                        rows.extend(
                            wrap(&label, text_width, note_scale)
                                .into_iter()
                                .map(Row::Note),
                        );
                    }
                    if group.len() > 1 {
                        if let Some(id) = group
                            .iter()
                            .filter(|(_, entry)| available(entry))
                            .find_map(|(_, entry)| entry.transfer_for(station))
                        {
                            rows.push(Row::Fill(id, "填充配方"));
                        }
                        if let Some(grid) = rule.grid {
                            rows.push(Row::Grid(grid));
                        }
                        if let Some(ticks) = rule
                            .ticks
                            .filter(|_| group.iter().all(|(_, entry)| entry.ticks == rule.ticks))
                        {
                            rows.push(Row::Text(
                                format!("{:.1} 秒", f32::from(ticks) / 20.0),
                                MUTED,
                            ));
                        }
                        for part in rule.parts.iter().filter(|part| {
                            matches!(
                                part.role,
                                Role::Station | Role::Tool | Role::Fuel | Role::Returned
                            )
                        }) {
                            if part.role != Role::Tool {
                                rows.push(Row::Text(role_name(part.role).into(), ACTIVE));
                            }
                            if group.iter().all(|(_, entry)| entry.parts.contains(part)) {
                                for (index, &item) in part.items.iter().enumerate() {
                                    rows.push(Row::Item(item, index > 0, quantity_label(part)));
                                }
                            }
                        }
                        for option in grid_options(&group) {
                            let inputs = option.iter().filter(|part| part.role == Role::Input);
                            if inner >= 70.0 * s
                                && option
                                    .iter()
                                    .filter(|part| part.role == Role::Product)
                                    .count()
                                    == 1
                                && inputs.clone().all(|part| part.count == 1)
                                && inputs.clone().map(|part| part.items.len()).sum::<usize>() <= 3
                            {
                                rows.push(Row::GridOption(option));
                            } else {
                                for part in inputs
                                    .chain(option.iter().filter(|part| part.role == Role::Product))
                                {
                                    for (index, &item) in part.items.iter().enumerate() {
                                        rows.push(Row::Item(item, index > 0, quantity_label(part)));
                                    }
                                }
                            }
                        }
                        rows.extend(
                            wrap(rule.note, text_width, note_scale)
                                .into_iter()
                                .map(Row::Note),
                        );
                        continue;
                    }
                    if let Some(id) = rule.instant_craft.filter(|_| super::has_catalog(station)) {
                        rows.push(Row::Craft(id));
                    }
                    if let Some(grid) = rule.grid {
                        if let Some(id) = rule.transfer_for(station).filter(|_| available(rule)) {
                            rows.push(Row::Fill(id, "填充配方"));
                        }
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
                    let durations: std::collections::BTreeSet<_> =
                        rule.variants.iter().map(|variant| variant.ticks).collect();
                    for ticks in durations {
                        rows.push(Row::Text(
                            format!("{:.1} 秒", f32::from(ticks) / 20.0),
                            MUTED,
                        ));
                        for variant in rule
                            .variants
                            .iter()
                            .filter(|variant| variant.ticks == ticks)
                        {
                            rows.push(Row::Variant(variant));
                        }
                    }
                    if !rule.phases.is_empty() {
                        rows.push(Row::Text("工序".into(), ACTIVE));
                        for &phase in &rule.phases {
                            for line in wrap(&phase_label(phase), text_width, body_scale) {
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
                        Role::Tinder,
                        Role::Returned,
                    ] {
                        let mut parts = rule
                            .parts
                            .iter()
                            .filter(|part| part.role == role)
                            .peekable();
                        if parts.peek().is_some() && role != Role::Tinder {
                            rows.push(Row::Text(role_name(role).into(), ACTIVE));
                        }
                        for part in parts {
                            if role == Role::Tinder {
                                rows.push(Row::Tinder(&part.items));
                                continue;
                            }
                            if rule.title == "留茬收割"
                                && role == Role::Product
                                && page.tab == Tab::Obtain
                                && let Topic::Item(focus) = page.topic
                                && !part.items.contains(&focus)
                            {
                                continue;
                            }
                            for (index, &item) in part.items.iter().enumerate() {
                                rows.push(Row::Item(item, index > 0, quantity_label(part)));
                            }
                        }
                    }
                    rows.extend(
                        wrap(rule.note, text_width, note_scale)
                            .into_iter()
                            .map(Row::Note),
                    );
                }
            }
        }
        if let (Topic::Item(item), Tab::Obtain) = (page.topic, page.tab) {
            let mut returns = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, rule)| rule.returns_container(item))
                .peekable();
            if returns.peek().is_some() {
                rows.push(Row::Category("容器返还"));
            }
            for (index, rule) in returns {
                let expanded = tab.expanded == Some(index);
                let title = if rule.is_grid_crafting() && rule.title != "Crafting" {
                    rule_name(rule.title).to_owned()
                } else {
                    rule_title(rule, page.topic, page.tab)
                };
                let lines = compact_rule_title(&title, inner - 24.0 * s, body_scale);
                rows.push(Row::Rule(index, title, expanded, Some(item), lines));
                if !expanded {
                    continue;
                }
                if let Some(label) = rule.required_research().and_then(|p| self.research_note(p)) {
                    rows.extend(
                        wrap(&label, text_width, note_scale)
                            .into_iter()
                            .map(Row::Note),
                    );
                }
                for role in [Role::Returned, Role::Station, Role::Input, Role::Tinder] {
                    let mut parts = rule
                        .parts
                        .iter()
                        .filter(|part| {
                            part.role == role
                                && (role != Role::Returned || part.items.contains(&item))
                        })
                        .peekable();
                    if parts.peek().is_some() && role != Role::Tinder {
                        rows.push(Row::Category(role_name(role)));
                    }
                    for part in parts {
                        if role == Role::Returned {
                            rows.push(Row::Item(item, false, quantity_label(part)));
                        } else if role == Role::Tinder {
                            rows.push(Row::Tinder(&part.items));
                        } else {
                            for (index, &related) in part.items.iter().enumerate() {
                                rows.push(Row::Item(related, index > 0, quantity_label(part)));
                            }
                        }
                    }
                }
                rows.extend(
                    wrap(rule.note, text_width, note_scale)
                        .into_iter()
                        .map(Row::Note),
                );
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
        let length = rows
            .iter()
            .map(|row| row.height(s, note_scale))
            .sum::<f32>();
        let body = (bottom - start).max(0.0);
        view.max_offset = (length - body).max(0.0);
        let offset = tab.offset.unwrap_or_else(|| {
            rows.iter()
                .take_while(
                    |row| !matches!(row, Row::Rule(index, ..) if Some(*index) == tab.expanded),
                )
                .map(|row| row.height(s, note_scale))
                .sum()
        });
        view.offset = offset.min(view.max_offset);
        let offset = view.offset;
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
            let height = row.height(s, note_scale);
            if y >= start - 0.01 && y + height <= bottom + 0.01 {
                let x = left + 4.0 * s;
                match row {
                    Row::Category(label) => view.add(
                        [x, y, inner, height],
                        Face::Text(label.into(), ACTIVE),
                        None,
                    ),
                    Row::Rule(index, title, selected, icon, lines) => view.add(
                        [x, y, inner, height - s],
                        Face::Rule(title, selected, icon, lines),
                        Some(Action::Toggle(index)),
                    ),
                    Row::Preview(index, items) => view.add(
                        [x, y - s, inner, height],
                        Face::Preview(items),
                        Some(Action::Toggle(index)),
                    ),
                    Row::ItemOptions(items) => {
                        for (column, &item) in items.iter().enumerate() {
                            view.add(
                                [x + OPTION_PITCH * s * column as f32, y, 11.0 * s, height],
                                Face::Icon(item),
                                Some(Action::Item(item)),
                            );
                        }
                    }
                    Row::Tinder(items) => {
                        let label = "引火物 ×1";
                        let label_width = advance(label, body_scale) + 4.0 * s;
                        view.add(
                            [x, y, label_width, height],
                            Face::Text(label.into(), ACTIVE),
                            None,
                        );
                        for (column, &item) in items.iter().enumerate() {
                            view.add(
                                [
                                    x + label_width + OPTION_PITCH * s * column as f32,
                                    y,
                                    11.0 * s,
                                    height,
                                ],
                                Face::Icon(item),
                                Some(Action::Item(item)),
                            );
                        }
                    }
                    Row::GridOption(option) => {
                        let output_rect = [x + inner - 27.0 * s, y, 27.0 * s, height];
                        let mut cursor = x + s;
                        for part in option.iter().filter(|part| part.role == Role::Input) {
                            for (i, &item) in part.items.iter().enumerate() {
                                let gap = if i == 0 { 0.0 } else { 4.0 * s };
                                if cursor + gap + 10.0 * s > output_rect[0] - 7.0 * s {
                                    break;
                                }
                                if gap > 0.0 {
                                    view.add(
                                        [cursor, y, gap, height],
                                        Face::Text("/".into(), MUTED),
                                        None,
                                    );
                                }
                                cursor += gap;
                                view.add(
                                    [cursor, y, 10.0 * s, height],
                                    Face::Icon(item),
                                    Some(Action::Item(item)),
                                );
                                cursor += 11.0 * s;
                            }
                        }
                        let output = option
                            .iter()
                            .find(|part| part.role == Role::Product)
                            .expect("grid product");
                        view.add(
                            [output_rect[0] - 7.0 * s, y, 7.0 * s, height],
                            Face::Arrow,
                            None,
                        );
                        view.item(output_rect, output.items[0], None, quantity_label(output));
                    }
                    Row::Batch(input, output, variable) => {
                        let gap = 7.0 * s;
                        let cell = (inner - gap) * 0.5;
                        view.add([x + cell, y, gap, height], Face::Arrow, None);
                        for (left, part) in [(x, input), (x + cell + gap, output)] {
                            let Some(&item) = part.items.first() else {
                                continue;
                            };
                            let quantity = if variable {
                                Some(format!("×1-{}", part.count))
                            } else {
                                quantity_label(part)
                            };
                            view.item(
                                [left, y, cell, height],
                                item,
                                Some(
                                    if item == Item::DryBrick {
                                        match output.items[0] {
                                            Item::RefractoryBrick => "耐热干坯",
                                            Item::PavingBrick => "铺地干坯",
                                            _ => "普通干坯",
                                        }
                                    } else {
                                        item_name(item)
                                    }
                                    .into(),
                                ),
                                quantity,
                            );
                        }
                    }
                    Row::TimberMode(product, ticks) => {
                        let time = format!("{:.1} 秒", f32::from(ticks) / 20.0);
                        let time_width = advance(&time, body_scale);
                        let item = product.items[0];
                        view.item(
                            [x, y, (inner - 3.0 * s - time_width).max(0.0), height],
                            item,
                            Some(item_name(item).into()),
                            quantity_label(product),
                        );
                        view.add(
                            [x + inner - time_width, y, time_width, height],
                            Face::Text(time, MUTED),
                            None,
                        );
                    }
                    Row::TimberInput(inputs, byproduct, fill) => {
                        let mut icon_space = inner;
                        if let Some((id, label)) = fill {
                            let button = advance(label, s) + 6.0 * s;
                            icon_space -= button + 4.0 * s;
                            view.add(
                                [x + inner - button, y, button, height - s],
                                Face::Button(label.into(), false),
                                Some(Action::FillRecipe(id)),
                            );
                        }
                        let columns = inputs.len() + if byproduct.is_some() { 2 } else { 0 };
                        let quantity = byproduct.and_then(quantity_label);
                        let count_space = quantity
                            .as_deref()
                            .map_or(0.0, |count| advance(count, body_scale) + 2.0 * s);
                        let pitch = ((icon_space - count_space) / columns as f32)
                            .clamp(1.0 * s, OPTION_PITCH * s);
                        let icon_width = pitch - s;
                        for (index, &item) in inputs.iter().enumerate() {
                            view.add(
                                [x + pitch * index as f32, y, icon_width, height],
                                Face::Icon(item),
                                Some(Action::Item(item)),
                            );
                        }
                        if let Some(part) = byproduct {
                            let at = x + inputs.len() as f32 * pitch;
                            let item = part.items[0];
                            view.add([at, y, pitch, height], Face::Arrow, None);
                            view.item(
                                [
                                    at + pitch,
                                    y,
                                    (x + icon_space - at - pitch).max(0.0),
                                    height,
                                ],
                                item,
                                None,
                                quantity,
                            );
                        }
                    }
                    Row::Fill(id, label) => view.add(
                        [x, y, inner, height - s],
                        Face::Button(label.into(), false),
                        Some(Action::FillRecipe(id)),
                    ),
                    Row::Craft(id) => view.add(
                        [x, y, inner, height - s],
                        Face::Button("制作一份".into(), false),
                        Some(Action::CraftRecipe(id)),
                    ),
                    Row::Variant(variant) => {
                        let count = variant.input.len() + 1;
                        let gap = 7.0 * s;
                        let cell = (inner - gap * (count - 1) as f32) / count as f32;
                        for (index, item) in variant
                            .input
                            .iter()
                            .copied()
                            .chain([variant.output.item])
                            .enumerate()
                        {
                            let start = x + index as f32 * (cell + gap);
                            if index > 0 {
                                let separator = if index + 1 == count {
                                    Face::Arrow
                                } else {
                                    Face::Text("+".into(), MUTED)
                                };
                                view.add([start - gap, y, gap, height], separator, None);
                            }
                            let name = (cell >= 27.0 * s).then(|| item_name(item).into());
                            let quantity = if index + 1 == count {
                                fixed_quantity(variant.output.count)
                            } else {
                                None
                            };
                            view.item([start, y, cell, height], item, name, quantity);
                        }
                    }
                    Row::Text(label, color) => view.add(
                        [x + 2.0 * s, y, text_width, height],
                        Face::Text(label, color),
                        None,
                    ),
                    Row::Note(line) => view.add(
                        [x + 2.0 * s, y, text_width, height],
                        Face::Note(line, note_scale),
                        None,
                    ),
                    Row::Item(item, alternative, count) => {
                        let name = if alternative {
                            format!("或 {}", item_name(item))
                        } else {
                            item_name(item).into()
                        };
                        view.item(
                            [x + 2.0 * s, y, text_width, height],
                            item,
                            Some(name),
                            count,
                        );
                    }
                    Row::Grid(grid) => {
                        for iy in 0..grid.edge {
                            for ix in 0..grid.edge {
                                let cell = grid.cells[iy * 3 + ix];
                                view.add(
                                    [
                                        x + (2.0 + ix as f32 * 12.0) * s,
                                        y + (1.0 + iy as f32 * 12.0) * s,
                                        11.0 * s,
                                        11.0 * s,
                                    ],
                                    Face::Cell(cell),
                                    cell.map(|ingredient| Action::Item(ingredient.items()[0])),
                                );
                            }
                        }
                    }
                    Row::Structure(structure) => {
                        let bounds = structure.axis_bounds(1);
                        let layer = tab.layer.filter(|y| bounds.contains(y));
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
                        } else if structure.overrides.iter().any(|&(slot, _)| slot == at) {
                            '耐'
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

const METHODS: [Method; 6] = [
    Method::Gathering,
    Method::Drops,
    Method::Crafting,
    Method::Processing,
    Method::Storage,
    Method::Eating,
];

fn method_name(method: Method) -> &'static str {
    match method {
        Method::Gathering => "采集",
        Method::Drops => "生物产出",
        Method::Crafting => "合成",
        Method::Processing => "加工",
        Method::Storage => "储存",
        Method::Eating => "饮食",
    }
}

fn rule_name(title: &'static str) -> &'static str {
    match title {
        "Bind a small stone tool" => "绑制小石工具",
        "Carve a bowl" => "雕木碗",
        "Starting ration" => "开局口粮",
        "Water a field by hand" => "用杯装生水浇地",
        "Store seeds in a seed bag" => "用种子袋存取种子",
        "Install the leather mesh" => "安装皮革筛网",
        "Gather grass fibers" => "采集植物纤维",
        "Cut dry grass" => "割取干草",
        "Break tree leaves" => "从树叶取材",
        "Dig gravel or sand" => "挖沙子和沙砾",
        "Gather riverbed clay" => "采集河床黏土",
        "Draw a cup of raw water" => "用空杯取生水",
        "Milk a cow" => "用空杯挤奶",
        "Pick up a laid egg" => "捡拾鸡蛋",
        "Cow" => "屠宰牛",
        "Sheep" => "屠宰羊",
        "Pig" => "屠宰猪",
        "Chicken" => "屠宰鸡",
        "Freshwater fish" => "用鱼叉捕鱼",
        "Watermill wheat" => "水力磨粉",
        "Install the wooden waterwheel" => "放置木水轮",
        "Assist woodworking at the advanced bench" => "用水轮带动高级工作台",
        "Feed a tank from upstream" => "用木渠给水箱供水",
        "Lift water with buckets" => "用水轮提水",
        "Irrigate from a tank" => "用水箱给农田喷灌",
        "Supply drinking water to a trough" => "用木管给水槽补水",
        "Build and light a campfire" => "搭建火堆并点燃",
        "Boil one cup" => "烤架烧水",
        "Boil a pot of water" => "陶锅煮水",
        "Cook in a clay pot" => "用陶锅煮食",
        "Roast on the cooking rack" => "用烤架烤食物",
        "Bake flatbread" => "烤麦饼",
        "Air-dry on the ground" => "在地面晾干陶坯",
        "Set the kiln walls" => "窑壁定型",
        "Repair a kiln wall" => "修补窑壁",
        "Fire common bricks" => "烧制普通砖",
        "Fire refractory bricks" => "烧高温砖",
        "Fire a vessel with charcoal" => "木炭烧陶",
        "Carbonize logs in an earth pit" => "在土坑烧木炭",
        "Mine exposed iron ore" => "开采铁矿石",
        "Mine exposed rock" => "开采石头",
        "Chop natural timber" => "砍树取原木",
        "Peel a placed log" => "原木去皮",
        "Carve a workbench" => "雕制工作台",
        "Cut on the board" => "分切食材",
        "Consume and keep the container" => "吃喝后收回容器",
        "Smelt iron" => "熔炼铁矿石",
        _ => title,
    }
}

fn is_timber_order(entry: &Entry) -> bool {
    entry
        .transfer_for(CraftingStation::TimberMachine(engine_core::BlockPosition(
            [0; 3],
        )))
        .is_some()
}

fn timber_product(entry: &Entry) -> &Part {
    entry
        .parts
        .iter()
        .find(|part| part.role == Role::Product)
        .expect("timber order product")
}

fn timber_rows<'a>(
    rows: &mut Vec<Row<'a>>,
    group: &[(usize, &'a Entry)],
    station: CraftingStation,
    width: f32,
    scale: f32,
    inline_fill: bool,
) {
    rows.extend(
        wrap(group[0].1.note, width, scale)
            .into_iter()
            .map(Row::Note),
    );
    for order in group.chunk_by(|(_, a), (_, b)| timber_product(a) == timber_product(b)) {
        let rule = order[0].1;
        rows.push(Row::TimberMode(
            timber_product(rule),
            rule.ticks.expect("timber order duration"),
        ));
        for (_, rule) in order {
            let input = rule
                .parts
                .iter()
                .find(|part| part.role == Role::Input)
                .expect("timber order input");
            let byproduct = rule
                .parts
                .iter()
                .filter(|part| part.role == Role::Product)
                .nth(1);
            let fill = rule.transfer_for(station).map(|id| {
                (
                    id,
                    if byproduct.is_some() {
                        "填入带皮"
                    } else {
                        "填入去皮"
                    },
                )
            });
            rows.push(Row::TimberInput(
                &input.items,
                byproduct,
                fill.filter(|_| inline_fill),
            ));
            if let Some((id, label)) = fill.filter(|_| !inline_fill) {
                rows.push(Row::Fill(id, label));
            }
        }
    }
}

fn brick_product(rule: &Entry) -> Item {
    rule.parts
        .iter()
        .find(|p| p.role == Role::Product)
        .expect("brick product")
        .items[0]
}

// A kiln and its draft variants share a card, but a different grade of
// blank requires a different recipe even when the item ID is identical.
fn same_kiln_group(first: &Entry, rule: &Entry) -> bool {
    if first.source != rule.source || first.kiln_batch != rule.kiln_batch {
        return false;
    }
    match first.kiln_batch {
        Some(KilnBatch::Bricks | KilnBatch::LargeBricks) => {
            brick_product(first) == brick_product(rule)
        }
        Some(KilnBatch::Pottery | KilnBatch::LargePottery) => true,
        None => false,
    }
}

fn kiln_rows<'a>(rows: &mut Vec<Row<'a>>, group: &[(usize, &'a Entry)], width: f32, scale: f32) {
    let first = group[0].1;
    let common_cool = first.phases.iter().copied().find(|phase| {
        matches!(phase, Phase::Cool { .. })
            && group.iter().all(|(_, rule)| rule.phases.contains(phase))
    });
    let part = |rule: &'a Entry, role| {
        rule.parts
            .iter()
            .find(|part| part.role == role)
            .expect("kiln batch part")
    };
    for batch in group.chunk_by(|(_, lhs), (_, rhs)| {
        part(lhs, Role::Input) == part(rhs, Role::Input)
            && part(lhs, Role::Product) == part(rhs, Role::Product)
    }) {
        let rule = batch[0].1;
        rows.push(Row::Batch(
            part(rule, Role::Input),
            part(rule, Role::Product),
            matches!(
                rule.kiln_batch,
                Some(KilnBatch::Bricks | KilnBatch::LargeBricks)
            ),
        ));
        for alternatives in batch.chunk_by(|(_, lhs), (_, rhs)| {
            part(lhs, Role::Fuel).count == part(rhs, Role::Fuel).count && lhs.phases == rhs.phases
        }) {
            let rule = alternatives[0].1;
            let fuels: Vec<_> = alternatives
                .iter()
                .map(|(_, entry)| {
                    let fuel = part(entry, Role::Fuel);
                    if fuel.items.len() > 1 {
                        "原木"
                    } else {
                        item_name(fuel.items[0])
                    }
                })
                .collect();
            let brick = part(rule, Role::Input).items == [Item::DryBrick];
            let mut condition = if brick {
                if rule
                    .parts
                    .iter()
                    .any(|p| p.role == Role::Station && p.items.contains(&Item::WoodenBellows))
                {
                    "动力鼓风".to_owned()
                } else {
                    "自然通风".to_owned()
                }
            } else {
                format!("{} ×{}", fuels.join("或"), part(rule, Role::Fuel).count)
            };
            for &phase in &rule.phases {
                if Some(phase) != common_cool {
                    condition.push_str(" / ");
                    match phase {
                        Phase::Hold {
                            seconds,
                            min_celsius,
                        } => {
                            if brick {
                                condition
                                    .push_str(&format!("升至 {min_celsius}°C 后保温 {seconds} 秒"));
                            } else {
                                let stage = firing_stage(min_celsius);
                                condition.push_str(&format!("{stage} {seconds}秒"));
                            }
                        }
                        _ => condition.push_str(&phase_label(phase)),
                    }
                }
            }
            rows.extend(wrap(&condition, width, scale).into_iter().map(Row::Note));
        }
    }
    let bricks = part(first, Role::Input).items == [Item::DryBrick];
    if let Some(Phase::Cool { max_celsius }) = common_cool {
        let note = if bricks {
            format!(
                "同种干坯每四块用木炭一块，不足四块也用一块。点火后自动升温和保温，低于温档暂停。冷却至 {max_celsius}°C 再取，常温约 30 秒。"
            )
        } else {
            format!("冷却至 {max_celsius}°C 后可取件。")
        };
        rows.extend(wrap(&note, width, scale).into_iter().map(Row::Note));
    }
    if bricks && brick_product(first) == Item::RefractoryBrick {
        rows.push(Row::Category("耐热干坯来源"));
        rows.push(Row::Item(Item::CrushedCeramic, false, None));
        rows.push(Row::Item(Item::BrickMud, false, Some("耐热 ×4".into())));
        rows.push(Row::Item(Item::BrickMold, false, None));
    }
    rows.push(Row::Category("共用条件"));
    if bricks {
        rows.push(Row::Item(Item::Charcoal, false, Some("每4块 ×1".into())));
    }
    // The leading input is the unfired piece. Remaining non-fuel requirements are shared.
    for part in first
        .parts
        .iter()
        .skip(1)
        .filter(|part| !matches!(part.role, Role::Product | Role::Fuel))
    {
        if part.role == Role::Tinder {
            rows.push(Row::Tinder(&part.items));
        } else {
            for (index, &item) in part.items.iter().enumerate() {
                rows.push(Row::Item(item, index != 0, quantity_label(part)));
            }
        }
    }
    let mut fuels = Vec::new();
    let mut notes = Vec::new();
    for (_, rule) in group {
        if !rule.note.is_empty() && !notes.contains(&rule.note) {
            notes.push(rule.note);
        }
        for part in rule.parts.iter().filter(|part| part.role == Role::Fuel) {
            if !bricks && !fuels.contains(&part) {
                fuels.push(part);
                for (index, &item) in part.items.iter().enumerate() {
                    rows.push(Row::Item(item, index != 0, quantity_label(part)));
                }
            }
        }
    }
    for note in notes {
        rows.extend(wrap(note, width, scale).into_iter().map(Row::Note));
    }
}

fn grid_options(group: &[(usize, &Entry)]) -> Vec<Vec<Part>> {
    let mut options: Vec<Vec<Part>> = Vec::new();
    for (_, entry) in group {
        let parts: Vec<_> = entry
            .parts
            .iter()
            .filter(|part| part.role != Role::Station)
            .cloned()
            .collect();
        let merged = options.iter_mut().any(|option| {
            if parts.len() != option.len() {
                return false;
            }
            let mut different = option
                .iter()
                .zip(&parts)
                .enumerate()
                .filter(|(_, (a, b))| a != b);
            let Some((index, (a, b))) = different.next() else {
                return true;
            };
            if different.next().is_some()
                || a.role != Role::Input
                || b.role != Role::Input
                || a.count != b.count
            {
                return false;
            }
            for &item in &parts[index].items {
                if !option[index].items.contains(&item) {
                    option[index].items.push(item);
                }
            }
            true
        });
        if !merged {
            options.push(parts);
        }
    }
    options
}

fn fixed_quantity(count: u16) -> Option<String> {
    (count > 1).then(|| format!("×{count}"))
}

fn quantity_label(part: &Part) -> Option<String> {
    match part.quantity {
        guide::Quantity::Fixed => fixed_quantity(part.count),
        guide::Quantity::Range { maximum } => Some(format!("×{}-{maximum}", part.count)),
        guide::Quantity::Chance { percent } => Some(format!("{percent}%")),
        guide::Quantity::PerSheaf => Some("按捆".to_owned()),
    }
}

fn rule_title(rule: &Entry, topic: Topic, tab: Tab) -> String {
    if matches!(rule.title, "手打麦捆" | "整理旧麦种") {
        return rule.title.into();
    }
    if rule.title == "Consume and keep the container"
        && let Some(item) = rule
            .parts
            .iter()
            .find(|part| part.role == Role::Input)
            .and_then(|part| part.items.first())
            .copied()
    {
        let action = match item {
            Item::WaterCup | Item::BoiledWaterCup | Item::MilkCup => "饮用",
            _ => "食用",
        };
        return format!("{action}{}", item_name(item));
    }
    if rule.is_grid_crafting()
        && let Some(output) = rule.parts.iter().find(|part| part.role == Role::Product)
    {
        if rule.gets(Item::GrassCord) {
            return if rule.uses(Item::GrassFiber) {
                "草纤维编绳".into()
            } else {
                format!("纺线编绳 ×{}", output.count)
            };
        }
        // The three clay mixes share an item ID but have different recipes and uses.
        if rule.gets(Item::BrickMud) {
            return format!("{} ×{}", rule.title, output.count);
        }
        if rule.gets(Item::CrushedCeramic) && topic == Topic::Item(Item::FiredBrick) {
            return "制作熟陶料（高温砖原料）".into();
        }
        if rule.uses(Item::CottonBoll) && rule.gets(Item::CottonLint) {
            return "分离棉铃".into();
        }
        let name = item_name(output.items[0]);
        let action = if rule.title == "扦插制苗" {
            "扦插"
        } else {
            "制作"
        };
        return if output.count > 1 {
            format!("{action}{name} ×{}", output.count)
        } else {
            format!("{action}{name}")
        };
    }
    let title = if rule.source == "crop.rs" {
        engine_core::CropKind::ALL
            .into_iter()
            .find(|crop| crop.label() == rule.title)
            .map_or_else(
                || rule.title.to_owned(),
                |crop| {
                    let cultivated = rule.uses(crop.planting_item());
                    let name = item_name(crop.produce());
                    match (crop, cultivated) {
                        (engine_core::CropKind::Cotton, false) => "采野棉".into(),
                        (engine_core::CropKind::Cotton, true) => "栽培棉花".into(),
                        (engine_core::CropKind::SugarCane, false) => "采野生甘蔗".into(),
                        (engine_core::CropKind::SugarCane, true) => "栽培甘蔗".into(),
                        (_, false) => format!("采野生{name}"),
                        (_, true) => format!("栽培{name}"),
                    }
                },
            )
    } else {
        rule_name(rule.title).to_owned()
    };
    let Topic::Item(focus) = topic else {
        return title;
    };
    if !rule.variants.is_empty()
        || matches!(
            rule.title,
            "Set the kiln walls" | "Repair a kiln wall" | "Water a field by hand"
        )
    {
        return title;
    }
    let product = rule.parts.iter().find(|part| {
        part.role == Role::Product && (tab == Tab::Uses || part.items.contains(&focus))
    });
    if rule.title == "留茬收割" && tab == Tab::Uses {
        return title;
    }
    let amount = product.and_then(quantity_label);
    let summary = if tab == Tab::Uses
        && let Some(name) = product
            .and_then(|part| part.items.first())
            .map(|&item| item_name(item))
            .filter(|name| !title.contains(*name))
    {
        format!("{title} / {name}")
    } else {
        title
    };
    match amount {
        Some(count) => format!("{summary} {count}"),
        None => summary,
    }
}

fn firing_stage(min_celsius: u16) -> &'static str {
    match min_celsius {
        800.. => "高温档",
        600.. => "烧成档",
        _ => "炭化档",
    }
}

fn phase_label(phase: Phase) -> String {
    match phase {
        Phase::AirDry { seconds } => format!("阴干 {seconds} 秒"),
        Phase::DryFire { seconds } => format!("干烧 {seconds} 秒"),
        Phase::HeatedDry {
            seconds,
            assisted_seconds,
        } => {
            format!("达温后烘干 {seconds} 秒，额定供风时 {assisted_seconds} 秒")
        }
        Phase::Cover { within_seconds } => format!("点火后 {within_seconds} 秒内覆土"),
        Phase::Seal { within_seconds } => format!("点火后 {within_seconds} 秒内封门"),
        Phase::Hold {
            seconds,
            min_celsius,
        } => {
            let stage = firing_stage(min_celsius);
            format!("{stage}保温 {seconds} 秒")
        }
        Phase::Cool { .. } => "冷却到可操作后继续".into(),
        Phase::FertilizerMix { units, rated_ticks } => {
            let seconds = (TICK_INTERVAL * u32::from(rated_ticks)).as_secs_f32();
            format!("每批用 {units} 份清水，产 {units} 份母液。水轮额定供力时用 {seconds} 秒。")
        }
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Input => "材料",
        Role::Tool => "工具",
        Role::Fuel => "燃料",
        Role::Tinder => "引火物",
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

fn advance(text: &str, scale: f32) -> f32 {
    text.chars()
        .map(|letter| font::interface(scale, letter).advance)
        .sum()
}

fn break_between(left: char, right: char) -> bool {
    const OPENING: &str = "([{（［【《「『〈“‘";
    const CLOSING: &str = ")]}）］】》」』〉”’、，。！？：；…％,.!?:;%";
    // Keep closing punctuation with the preceding text and keep ASCII words intact.
    if OPENING.contains(left) || CLOSING.contains(right) {
        return false;
    }
    left.is_whitespace() || right.is_whitespace() || !left.is_ascii() || !right.is_ascii()
}

fn wrap(text: &str, width: f32, scale: f32) -> Vec<String> {
    let mut rows = Vec::new();
    for paragraph in text.lines() {
        let mut remaining = paragraph.trim();
        while !remaining.is_empty() {
            let mut used = 0.0;
            let mut fitted = 0;
            let mut break_at = 0;
            let mut letters = remaining.char_indices().peekable();
            while let Some((offset, letter)) = letters.next() {
                used += font::interface(scale, letter).advance;
                if offset != 0 && used > width {
                    break;
                }
                fitted = offset + letter.len_utf8();
                if letters
                    .peek()
                    .is_some_and(|&(_, next)| break_between(letter, next))
                {
                    break_at = fitted;
                }
            }
            let end = if fitted == remaining.len() || break_at == 0 {
                fitted
            } else {
                break_at
            };
            rows.push(remaining[..end].trim_end().to_owned());
            remaining = remaining[end..].trim_start();
        }
    }
    rows
}

fn compact_rule_title(title: &str, width: f32, scale: f32) -> Option<[String; 2]> {
    if advance(title, scale) <= width {
        return None;
    }
    if let Some((start, _)) = title.split_once('（') {
        let suffix = &title[start.len()..];
        if advance(start, scale) <= width && advance(suffix, scale) <= width {
            return Some([start.into(), suffix.into()]);
        }
    }
    let mut lines = wrap(title, width, scale).into_iter();
    let first = lines.next()?;
    let mut second = lines.next()?;
    if lines.next().is_some() {
        second.push('…');
    }
    Some([first, second])
}

enum Row<'a> {
    Category(&'static str),
    Rule(usize, String, bool, Option<Item>, Option<[String; 2]>),
    Preview(usize, Vec<Item>),
    ItemOptions(&'a [Item]),
    Tinder(&'a [Item]),
    GridOption(Vec<Part>),
    Batch(&'a Part, &'a Part, bool),
    Fill(usize, &'static str),
    Craft(usize),
    TimberMode(&'a Part, u16),
    TimberInput(&'a [Item], Option<&'a Part>, Option<(usize, &'static str)>),
    Variant(&'a Variant),
    Grid(Grid),
    Structure(engine_core::MultiblockBlueprint),
    Item(Item, bool, Option<String>),
    Text(String, [f32; 4]),
    Note(String),
}

impl Row<'_> {
    fn height(&self, scale: f32, note_scale: f32) -> f32 {
        let height = match self {
            Self::Grid(grid) => 4.0 + grid.edge as f32 * 12.0,
            Self::Structure(_) => 83.0,
            Self::Note(_) => return 12.0 * note_scale,
            Self::Rule(_, _, _, _, Some(_)) => 24.0,
            Self::Rule(..) | Self::Category(_) | Self::Fill(..) | Self::Craft(_) => 15.0,
            Self::Item(..)
            | Self::Text(..)
            | Self::Variant(_)
            | Self::Batch(..)
            | Self::Preview(..)
            | Self::ItemOptions(_)
            | Self::Tinder(_)
            | Self::TimberMode(..)
            | Self::TimberInput(..)
            | Self::GridOption(_) => 12.0,
        };
        height * scale
    }
}

enum Face {
    Navigation(Navigation),
    Button(String, bool),
    Rule(String, bool, Option<Item>, Option<[String; 2]>),
    Preview(Vec<Item>),
    Arrow,
    Title(&'static str),
    Text(String, [f32; 4]),
    Note(String, f32),
    Icon(Item),
    Item(Item, Option<String>, Option<String>),
    Cell(Option<guide::Ingredient>),
    Structure(engine_core::MultiblockBlueprint, Option<i32>),
}

struct Widget {
    rect: Rect,
    face: Face,
    action: Option<Action>,
}

struct View {
    panel: Rect,
    scale: f32,
    widgets: Vec<Widget>,
    max_offset: f32,
    offset: f32,
    thumb: Option<Rect>,
}

impl View {
    fn add(&mut self, rect: Rect, face: Face, action: Option<Action>) {
        self.widgets.push(Widget { rect, face, action });
    }

    fn item(&mut self, rect: Rect, item: Item, name: Option<String>, count: Option<String>) {
        self.add(
            rect,
            Face::Item(item, name, count),
            Some(Action::Item(item)),
        );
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
    station: CraftingStation,
    cursor: Option<PhysicalPosition<f64>>,
) {
    let Some(view) = lookup.view(placement, station) else {
        return;
    };
    let old = canvas.scale;
    let s = view.scale;
    canvas.scale = s;
    let body_scale = font::relative_interface_scale(s, BODY_SCALE);
    use super::{
        chrome::{Button, PANEL_GRAIN, Tone},
        guide_theme as theme,
    };
    let [x, y, w, h] = view.panel;
    canvas.guide_panel([x, y, w, h], theme::PANEL, PANEL_GRAIN);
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
            Face::Navigation(icon) => canvas.navigation_button(
                widget.rect,
                *icon,
                super::chrome::Button {
                    hovered,
                    ..Default::default()
                },
            ),
            Face::Arrow => {
                let mid = y + h * 0.5;
                canvas.rect(x + s, mid - 0.5 * s, w - 4.0 * s, s, MUTED);
                canvas.polygon(
                    &[
                        [x + w - 3.0 * s, mid - 2.0 * s],
                        [x + w - s, mid],
                        [x + w - 3.0 * s, mid + 2.0 * s],
                    ],
                    MUTED,
                );
            }
            Face::Title(name) => {
                canvas.aligned_label(widget.rect, name, false, TEXT);
            }
            Face::Text(text, color) => {
                if hovered {
                    canvas.rect(x, y, w, h, theme::SELECTED);
                }
                canvas.scale = body_scale;
                let text_y = y + (h - 11.0 * body_scale) * 0.5;
                canvas.catalog_text([x, text_y, w, h], text, *color);
                canvas.scale = s;
            }
            Face::Note(line, scale) => {
                canvas.scale = *scale;
                let text_y = y + (h - 11.0 * scale) * 0.5;
                canvas.catalog_text([x, text_y, w, h], line, NOTE_COLOR);
                canvas.scale = s;
            }
            Face::Rule(label, selected, icon, lines) => {
                let y = y + canvas.button_surface(
                    widget.rect,
                    Button {
                        hovered,
                        selected: *selected,
                        ..Button::default()
                    },
                );
                let inset = if let Some(item) = icon {
                    canvas.catalog_icon(
                        [x + 2.0 * s, y + (h - 11.0 * s) * 0.5, 11.0 * s, 11.0 * s],
                        *item,
                    );
                    15.0 * s
                } else {
                    3.0 * s
                };
                canvas.scale = body_scale;
                let color = if *selected { theme::HOVER } else { TEXT };
                let width = w - inset - 9.0 * s;
                if let Some([first, second]) = lines {
                    let text_y = y + (h - 22.0 * body_scale) * 0.5;
                    canvas.catalog_text([x + inset, text_y, width, h], first, color);
                    canvas.catalog_text(
                        [x + inset, text_y + 11.0 * body_scale, width, h],
                        second,
                        color,
                    );
                } else {
                    canvas.catalog_text(
                        [x + inset, y + (h - 11.0 * body_scale) * 0.5, width, h],
                        label,
                        color,
                    );
                }
                canvas.scale = s;
                let cx = x + w - 5.0 * s;
                let cy = y + h * 0.5;
                let points = if *selected {
                    [
                        [cx - 2.0 * s, cy - s],
                        [cx + 2.0 * s, cy - s],
                        [cx, cy + 2.0 * s],
                    ]
                } else {
                    [
                        [cx - s, cy - 2.0 * s],
                        [cx - s, cy + 2.0 * s],
                        [cx + 2.0 * s, cy],
                    ]
                };
                canvas.polygon(&points, MUTED);
            }
            Face::Preview(items) => {
                canvas.rect(
                    x,
                    y,
                    w,
                    h,
                    if hovered {
                        theme::SELECTED
                    } else {
                        theme::SURFACE
                    },
                );
                let count = ((w - 6.0 * s) / (12.0 * s)).floor() as usize;
                for (index, &item) in items.iter().take(count.min(5)).enumerate() {
                    canvas.catalog_icon(
                        [
                            x + (3.0 + index as f32 * 12.0) * s,
                            y + s,
                            10.0 * s,
                            10.0 * s,
                        ],
                        item,
                    );
                }
            }
            Face::Button(label, selected) => {
                let state = Button {
                    tone: if matches!(
                        widget.action,
                        Some(Action::FillRecipe(_) | Action::CraftRecipe(_))
                    ) {
                        Tone::Primary
                    } else {
                        Tone::Secondary
                    },
                    hovered,
                    selected: *selected,
                    disabled: widget.action.is_none(),
                    ..Button::default()
                };
                let down = canvas.button_surface(widget.rect, state);
                let [x, y, w, h] = canvas.button_face(widget.rect, down);
                canvas.scale = body_scale;
                canvas.aligned_label(
                    [x + 2.0 * s, y, w - 4.0 * s, h],
                    label,
                    true,
                    if *selected { ACTIVE } else { state.label() },
                );
                canvas.scale = s;
            }
            Face::Icon(item) => {
                if hovered {
                    canvas.rect(x, y, w, h, theme::SELECTED);
                }
                canvas.catalog_icon(widget.rect, *item);
            }
            Face::Item(item, name, count) => {
                if hovered {
                    canvas.rect(x, y, w, h, theme::SELECTED);
                }
                canvas.scale = body_scale;
                let gap = 1.5 * s;
                let count_width = count
                    .as_deref()
                    .map_or(0.0, |label| canvas.text_width(label));
                let icon = (11.0 * s).min((w - count_width - gap).max(0.0));
                if icon > 0.0 {
                    canvas.catalog_icon([x, y + (h - icon) * 0.5, icon, icon], *item);
                }
                let text_y = y + (h - 11.0 * body_scale) * 0.5;
                let mut at = x + icon + gap;
                if let Some(name) = name {
                    let name_width = x + w
                        - at
                        - if count.is_some() {
                            count_width + gap
                        } else {
                            0.0
                        };
                    let shown = canvas.fit_catalog_text(name, name_width);
                    if !shown.is_empty() && shown != "…" {
                        canvas.text(at, text_y, &shown, TEXT);
                        at += canvas.text_width(&shown) + gap;
                    }
                }
                if let Some(count) = count {
                    canvas.catalog_text([at, text_y, x + w - at, h], count, MUTED);
                }
                canvas.scale = s;
            }
            Face::Cell(item) => {
                canvas.recess(widget.rect, hovered);
                if let Some(ingredient) = item {
                    if ingredient.count() > 1 {
                        canvas.stack_with_size(
                            widget.rect,
                            ingredient.sample(),
                            super::ItemIconSize::Compact,
                            None,
                        );
                    } else {
                        canvas.catalog_icon(widget.rect, ingredient.items()[0]);
                    }
                }
            }
            Face::Structure(blueprint, layer) => {
                canvas.recess(widget.rect, false);
                canvas.structure_preview(widget.rect, *blueprint, *layer);
            }
        }
    }
    if let Some(rect) = view.thumb {
        canvas.scroll_thumb(rect);
    }
    if let Some(pos) = cursor
        && let Some(name) = view.target(pos).and_then(|action| match action {
            Action::Back => Some("返回"),
            Action::Close => Some("关闭"),
            Action::Item(item) => Some(item_name(item)),
            _ => None,
        })
    {
        let right = canvas.size[0] - 4.0;
        let label = canvas.fit_catalog_text(name, right - 8.0 * s);
        let width = canvas.text_width(&label) + 8.0 * s;
        let height = 14.0 * s;
        let x = (pos.x as f32 + 6.0 * s).min(right - width);
        let y = (pos.y as f32 + 8.0 * s).min(canvas.size[1] - height);
        canvas.rect(x, y, width, height, theme::RECESS);
        canvas.text(x + 4.0 * s, y + 3.0 * s, &label, TEXT);
    }
    canvas.scale = old;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cotton_and_cane_show_current_operations_and_keep_the_real_inputs() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        let title = |rule: &Entry, item: Item| rule_title(rule, item.into(), Tab::Obtain);
        let cotton: Vec<_> = lookup
            .entries
            .iter()
            .filter(|rule| rule.gets(Item::CottonBoll))
            .map(|rule| title(rule, Item::CottonBoll))
            .collect();
        assert_eq!(cotton, ["采野棉", "栽培棉花 ×2-4", "留茬收割 ×2-4"]);
        let ginning = lookup
            .entries
            .iter()
            .find(|rule| rule.gets(Item::CottonLint))
            .unwrap();
        assert_eq!(title(ginning, Item::CottonLint), "分离棉铃");
        assert!(ginning.uses(Item::CottonBoll));
        assert!(ginning.gets(Item::Seeds));
        assert!(ginning.transfer_for(CraftingStation::Player).is_some());

        let cane = lookup
            .entries
            .iter()
            .filter(|rule| rule.gets(Item::SugarCane))
            .collect::<Vec<_>>();
        assert_eq!(
            cane.iter()
                .map(|rule| title(rule, Item::SugarCane))
                .collect::<Vec<_>>(),
            ["采野生甘蔗 ×2", "栽培甘蔗 ×2-4", "留茬收割 ×2-4"]
        );
        assert!(cane[1].uses(Item::SugarCane));
        assert!(!cane[1].uses(Item::Seeds));
        assert_eq!(
            rule_name("Supply drinking water to a trough"),
            "用木管给水槽补水"
        );
    }

    #[test]
    fn fertilizer_mixing_is_shared_by_its_workstations_and_materials() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        let mixing = lookup
            .entries
            .iter()
            .position(|rule| rule.title == "水力搅拌肥液")
            .unwrap();
        for item in [
            Item::WoodenWaterwheel,
            Item::WoodenWaterPipe,
            Item::WideWoodenWaterPipe,
            Item::RawCompost,
            Item::WaterMixer,
            Item::FertilizerVat,
        ] {
            let matches = lookup
                .entries
                .iter()
                .enumerate()
                .filter(|(_, rule)| {
                    rule.title == "水力搅拌肥液" && Lookup::matches(rule, item.into(), Tab::Uses)
                })
                .map(|(id, _)| id)
                .collect::<Vec<_>>();
            assert_eq!(matches, [mixing], "{item:?}");
        }
        let rule = &lookup.entries[mixing];
        assert_eq!(rule.ticks, None);
        let [phase] = rule.phases.as_slice() else {
            panic!("expected one rated mixing phase");
        };
        assert_eq!(
            phase_label(*phase),
            "每批用 10 份清水，产 10 份母液。水轮额定供力时用 8 秒。"
        );
    }

    #[test]
    fn timber_orders_group_by_output_and_keep_source_specific_fill_actions() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        let station = CraftingStation::TimberMachine(engine_core::BlockPosition([0; 3]));
        lookup.open(Item::WoodTimberMachine, Tab::Uses);
        let view = lookup
            .view(Placement::new([1855.0, 1190.0], 4.0), station)
            .unwrap();
        assert_eq!(view.widgets.iter().filter(|widget|
            matches!(&widget.face, Face::Rule(title, ..) if title == "水力木料加工")).count(), 1);
        for (item, tab, expected_modes, expected_with_bark, expected_stripped) in [
            (Item::WoodTimberMachine, Tab::Uses, 3, 3, 3),
            (Item::Stick, Tab::Obtain, 1, 1, 1),
            (Item::Bark, Tab::Obtain, 3, 3, 0),
            (Item::StrippedBirchLog, Tab::Uses, 3, 0, 3),
        ] {
            let entries: Vec<_> = lookup
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| {
                    is_timber_order(entry) && Lookup::matches(entry, Topic::Item(item), tab)
                })
                .collect();
            let mut rows = Vec::new();
            timber_rows(&mut rows, &entries, station, 500.0, 4.0, false);
            assert_eq!(
                rows.iter()
                    .filter(|r| matches!(r, Row::TimberMode(..)))
                    .count(),
                expected_modes
            );
            let bark = rows
                .iter()
                .filter(|r| {
                    matches!(r, Row::TimberInput(_, Some(part), _)
                if part.items == [Item::Bark] && part.count == 1)
                })
                .count();
            let stripped = rows
                .iter()
                .filter(|r| matches!(r, Row::TimberInput(_, None, _)))
                .count();
            assert_eq!((bark, stripped), (expected_with_bark, expected_stripped));
            let fills: Vec<_> = rows
                .iter()
                .filter_map(|row| match row {
                    Row::Fill(id, _) => Some(*id),
                    _ => None,
                })
                .collect();
            assert_eq!(
                fills,
                entries
                    .iter()
                    .filter_map(|(_, entry)| entry.transfer_for(station))
                    .collect::<Vec<_>>()
            );
            let mut backpack = Vec::new();
            timber_rows(
                &mut backpack,
                &entries,
                CraftingStation::Player,
                500.0,
                4.0,
                true,
            );
            assert!(backpack.iter().all(|r| !matches!(r, Row::Fill(..))));
        }
    }

    #[test]
    fn retired_workstations_leave_the_current_flour_query_untouched() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        for tab in [Tab::Obtain, Tab::Uses] {
            lookup.open(Item::StoneMortar, tab);
            assert!(!lookup.is_open());
        }

        lookup.open(Item::CoarseFlour, Tab::Uses);
        let flour_page = lookup.page;
        for item in [Item::StoneMortar, Item::FarmTable] {
            lookup.open(item, Tab::Obtain);
            assert_eq!(lookup.page, flour_page);
            assert!(lookup.history.is_empty());
        }
        let flour = Topic::Item(Item::CoarseFlour);
        assert!(
            lookup
                .entries
                .iter()
                .any(|entry| entry.uses(Item::WaterMill)
                    && Lookup::matches(entry, flour, Tab::Obtain))
        );
        assert!(
            lookup.entries.iter().any(
                |entry| entry.gets(Item::Flatbread) && Lookup::matches(entry, flour, Tab::Uses)
            )
        );
    }

    #[test]
    fn kiln_recipe_sidebar_matches_workbench_scale_and_control_bounds() {
        let at = engine_core::BlockPosition([0; 3]);
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        lookup.open(Item::FiredBrick, Tab::Uses);
        for size in [(984, 748), (1600, 1000), (2560, 1369)] {
            let placement = super::super::catalog_placement(size);
            let reference = lookup.view(placement, CraftingStation::Table(at)).unwrap();
            let control = |v: &View| {
                v.widgets
                    .iter()
                    .find(|widget| matches!(widget.face, Face::Rule(..)))
                    .unwrap()
                    .rect
            };
            for station in [
                CraftingStation::Kiln(at),
                CraftingStation::Furnace(at),
                CraftingStation::CeramicJar(at),
            ] {
                let v = lookup.view(placement, station).unwrap();
                assert_eq!(reference.panel, v.panel);
                assert_eq!(reference.scale, v.scale);
                assert_eq!(control(&v), control(&reference));
                let [x, y, w, h] = control(&v);
                assert!(
                    v.target(PhysicalPosition::new(
                        (x + w / 2.) as f64,
                        (y + h / 2.) as f64
                    ))
                    .is_some()
                );
                let pack = super::super::PackLayout::new([size.0 as f32, size.1 as f32], station);
                assert_eq!(placement.pack_left, pack.left);
                assert!(v.panel[0] + v.panel[2] < pack.left);
            }
        }
    }

    #[test]
    fn single_brick_item_has_distinct_mixing_titles_and_a_small_kiln_route() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        let titles = lookup
            .entries
            .iter()
            .filter(|rule| rule.is_grid_crafting() && rule.gets(Item::BrickMud))
            .map(|rule| rule_title(rule, Item::BrickMud.into(), Tab::Obtain))
            .collect::<Vec<_>>();
        for grade in ["普通", "耐热", "铺地"] {
            assert!(titles.contains(&format!("拌{grade}砖泥 ×4")), "{titles:?}");
        }
        let crush = lookup
            .entries
            .iter()
            .find(|rule| rule.gets(Item::CrushedCeramic) && rule.uses(Item::FiredBrick))
            .unwrap();
        assert!(rule_title(crush, Item::FiredBrick.into(), Tab::Uses).contains("高温砖"));
        assert!(
            lookup
                .entries
                .iter()
                .any(|r| r.kiln_batch == Some(KilnBatch::Bricks)
                    && r.gets(Item::RefractoryBrick)
                    && r.uses(Item::DryBrick))
        );
    }

    #[test]
    fn kiln_firing_groups_keep_fuel_and_batch_details_after_lookup_filtering() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        lookup.open(Item::FireDrill, Tab::Uses);
        lookup.page.as_mut().unwrap().current_mut().expanded = None;
        let view = lookup
            .view(
                Placement::new([1855.0, 1190.0], 4.0),
                CraftingStation::Player,
            )
            .unwrap();
        let titles: Vec<_> = view
            .widgets
            .iter()
            .filter_map(|widget| match &widget.face {
                Face::Rule(title, ..) => Some(title.as_str()),
                _ => None,
            })
            .collect();
        for expected in [
            "窑壁定型",
            "修补窑壁",
            "烧制陶器",
            "小窑烧普通砖",
            "小窑烧高温砖",
        ] {
            assert_eq!(
                titles.iter().filter(|&&title| title == expected).count(),
                1,
                "{expected}"
            );
        }

        let select = |label, item, tab| {
            lookup
                .entries
                .iter()
                .enumerate()
                .filter(|(_, rule)| {
                    rule.kiln_batch == Some(label) && Lookup::matches(rule, Topic::Item(item), tab)
                })
                .collect::<Vec<_>>()
        };
        let jar = select(KilnBatch::Pottery, Item::CeramicJar, Tab::Obtain);
        assert_eq!(jar.len(), 1);
        let mut rows = Vec::new();
        kiln_rows(&mut rows, &jar, 500.0, 4.0);
        assert_eq!(
            rows.iter()
                .filter(|row| matches!(row, Row::Batch(_, _, false)))
                .count(),
            1
        );
        assert!(
            rows.iter()
                .any(|row| matches!(row, Row::Note(text) if text == "木炭 ×1 / 烧成档 240秒"))
        );

        let refractory = select(KilnBatch::Bricks, Item::Charcoal, Tab::Uses);
        assert_eq!(refractory.len(), 2);
        let mut rows = Vec::new();
        kiln_rows(&mut rows, &refractory, 500.0, 4.0);
        assert!(
            rows.iter()
                .any(|row| matches!(row, Row::Batch(input, output, true)
            if input.items == [Item::DryBrick] && input.count == 4
                && output.items == [Item::RefractoryBrick] && output.count == 4))
        );
        assert!(
            rows.iter()
                .any(|row| matches!(row, Row::Note(text) if text.contains("880°C 后保温 140 秒")))
        );
    }

    #[test]
    fn workbench_acquisition_has_one_carving_card_with_both_log_options() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        lookup.open(Item::CraftingTable, Tab::Obtain);
        let placement = Placement::new([1855.0, 1190.0], 4.0);
        let view = lookup.view(placement, CraftingStation::Player).unwrap();
        let mut cards = view.widgets.iter().filter_map(|widget| match &widget.face {
            Face::Rule(title, ..) => Some(title.as_str()),
            _ => None,
        });
        assert_eq!(cards.next(), Some("雕制工作台"));
        assert_eq!(cards.next(), None);
        for material in [Item::StrippedLog, Item::StrippedBirchLog] {
            assert!(
                view.widgets
                    .iter()
                    .any(|w| matches!(w.action, Some(Action::Item(item)) if item == material))
            );
        }
        assert!(
            view.widgets
                .iter()
                .all(|w| !matches!(w.action, Some(Action::FillRecipe(_))))
        );
    }

    #[test]
    fn cups_and_bowls_show_their_own_carving_recipes() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        for (item, stock, amount) in [
            (Item::Cup, Item::StrippedLog, 2),
            (Item::Bowl, Item::Lumber, 1),
        ] {
            let recipes: Vec<_> = lookup
                .entries
                .iter()
                .filter(|entry| entry.is_grid_crafting() && entry.gets(item))
                .collect();
            assert_eq!(recipes.len(), 1);
            let rule = recipes[0];
            assert!(
                rule.parts
                    .iter()
                    .any(|part| part.role == Role::Input && part.items.contains(&stock))
            );
            assert!(
                rule.parts
                    .iter()
                    .any(|part| part.role == Role::Product && part.count == amount)
            );
            assert!(rule.transfer_for(CraftingStation::Player).is_some());
        }
    }

    #[test]
    fn crafting_cards_and_transfer_are_shared_by_grid_size() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        let player = CraftingStation::Player;
        let table = CraftingStation::Table(engine_core::BlockPosition([0; 3]));
        let placement = Placement::new([1855.0, 1190.0], 4.0);
        for (item, edge) in [(Item::GrassCord, 2), (Item::StoneAxe, 3)] {
            lookup.open(item, Tab::Obtain);
            let recipe = lookup
                .entries
                .iter()
                .find(|entry| entry.gets(item) && entry.is_grid_crafting())
                .unwrap();
            let id = recipe.transfer.unwrap();
            assert_eq!(recipe.grid.unwrap().edge, edge);
            assert!(recipe.uses(Item::CraftingTable));
            for station in [player, table] {
                let view = lookup.view(placement, station).unwrap();
                let cards: Vec<_> = view
                    .widgets
                    .iter()
                    .filter_map(|widget| match &widget.face {
                        Face::Rule(title, ..) => Some(title.as_str()),
                        _ => None,
                    })
                    .collect();
                if item == Item::GrassCord {
                    assert_eq!(cards, ["草纤维编绳", "纺线编绳 ×2"]);
                } else {
                    assert_eq!(cards, [format!("制作{}", item_name(item))]);
                }
                assert!(
                    view.widgets.iter().any(
                        |widget| matches!(&widget.face, Face::Text(text, _) if text == "合成")
                    )
                );
                assert!(view.widgets.iter().all(|widget| !matches!(
                    &widget.face, Face::Text(text, _) if text.contains("工作台") || text.contains("随身合成")
                )));
                assert_eq!(
                    view.widgets.iter().find_map(|widget| match widget.action {
                        Some(Action::FillRecipe(recipe)) => Some(recipe),
                        _ => None,
                    }),
                    (edge == 2 || station == table).then_some(id)
                );
            }
        }
    }

    #[test]
    fn camp_tabs_distinguish_acquisition_from_uses_and_link_between_sites() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        let fire = Topic::Camp(CampStation::Fire);
        let rack = Topic::Camp(CampStation::Rack);
        let roast = lookup
            .entries
            .iter()
            .find(|entry| entry.title == "Roast on the cooking rack")
            .unwrap();
        assert!(Lookup::matches(roast, fire, Tab::Uses));
        assert!(Lookup::matches(roast, rack, Tab::Uses));
        assert!(!Lookup::matches(roast, fire, Tab::Obtain));
        assert!(lookup.entries.iter().any(
            |entry| Lookup::matches(entry, rack, Tab::Obtain) && entry.gets(Item::CookingRack)
        ));
        lookup.open(fire, Tab::Obtain);
        lookup.activate(Action::Link(rack, Tab::Obtain), false);
        assert_eq!(lookup.page.unwrap().topic, rack);
        lookup.activate(Action::Back, false);
        assert_eq!(lookup.page.unwrap().topic, fire);
    }

    #[test]
    fn opening_a_workbench_keeps_all_recipe_cards_collapsed() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        let at = engine_core::BlockPosition([0; 3]);

        for (item, station) in [
            (Item::CraftingTable, CraftingStation::Table(at)),
            (Item::AdvancedWorkbench, CraftingStation::AdvancedTable(at)),
        ] {
            let placement = super::super::catalog_placement((984, 748));
            lookup.close();
            lookup.open_worksite(item);

            lookup.activate(Action::Tab(Tab::Obtain), false);
            assert_eq!(lookup.page.unwrap().tab, Tab::Obtain);
            lookup.activate(Action::Tab(Tab::Uses), false);
            let layout = lookup.view(placement, station).unwrap();
            assert_eq!(lookup.page.unwrap().tab, Tab::Uses);
            assert!(layout.widgets.iter().all(|widget| {
                !matches!(widget.action, Some(Action::FillRecipe(_)))
                    && !matches!(widget.face, Face::Rule(_, true, ..))
            }));

            let [x, y, w, h] = layout
                .widgets
                .iter()
                .find(|widget| matches!(widget.action, Some(Action::Toggle(_))))
                .unwrap()
                .rect;
            let cursor = PhysicalPosition::new(f64::from(x + w / 2.0), f64::from(y + h / 2.0));
            assert!(lookup.click(placement, station, cursor, cursor, false));
            let expanded = lookup.page.unwrap().current().expanded;
            assert!(expanded.is_some());
            lookup.activate(Action::Tab(Tab::Obtain), false);
            lookup.activate(Action::Tab(Tab::Uses), false);
            assert_eq!(lookup.page.unwrap().current().expanded, expanded);
            assert!(
                lookup
                    .view(placement, station)
                    .unwrap()
                    .widgets
                    .iter()
                    .any(|widget| matches!(widget.face, Face::Rule(_, true, ..)))
            );
        }

        lookup.open(Item::StoneAxe, Tab::Obtain);
        let index = lookup.page.unwrap().current().expanded.unwrap();
        assert!(lookup.entries[index].gets(Item::StoneAxe));
    }

    #[test]
    fn demo_only_direct_crafting_is_available_in_the_current_item_guide() {
        let station = CraftingStation::Player;
        let placement = super::super::catalog_placement((1440, 900));
        let mut lookup = Lookup::default();
        lookup.sync(&Game::survival_world(1122));
        lookup.open(Item::Hopper, Tab::Obtain);
        let view = lookup.view(placement, station).unwrap();
        let action = view
            .widgets
            .iter()
            .find_map(|widget| match widget.action {
                Some(action @ Action::CraftRecipe(_)) => Some(action),
                _ => None,
            })
            .expect("hopper's demo recipe should have a craft button");
        lookup.activate(action, false);
        let Some(RecipeAction::Craft(id)) = lookup.pending_recipe.take() else {
            panic!("the guide did not request direct crafting");
        };
        assert!(
            engine_core::content::recipe_entries(Some(Item::Hopper))
                .any(|(index, recipe)| index == id && recipe.result.item == Item::Hopper)
        );

        lookup.sync(&Game::stone_age_world(1122));
        assert!(
            lookup
                .entries
                .iter()
                .all(|entry| entry.instant_craft.is_none())
        );
    }

    #[test]
    fn workbench_uses_have_a_working_transfer_target_and_the_camp_has_one_roast_group() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        let table = CraftingStation::Table(engine_core::BlockPosition([0; 3]));
        let placement = super::super::catalog_placement((984, 748));
        lookup.open(Item::CraftingTable, Tab::Uses);
        let view = lookup.view(placement, table).unwrap();
        let [x, y, w, h] = view
            .widgets
            .iter()
            .find(|widget| matches!(widget.action, Some(Action::FillRecipe(_))))
            .unwrap()
            .rect;
        let cursor = PhysicalPosition::new(f64::from(x + w * 0.5), f64::from(y + h * 0.5));
        assert!(lookup.click(placement, table, cursor, cursor, false));
        assert!(lookup.pending_recipe.take().is_some());
        assert!(
            lookup
                .view(placement, CraftingStation::Player)
                .unwrap()
                .widgets
                .iter()
                .all(|widget| !matches!(widget.action, Some(Action::FillRecipe(_))))
        );

        lookup.open(Topic::Camp(CampStation::Rack), Tab::Uses);
        let view = lookup.view(placement, CraftingStation::Player).unwrap();
        let titles: Vec<_> = view
            .widgets
            .iter()
            .filter_map(|widget| match &widget.face {
                Face::Rule(title, ..) => Some(title.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            titles
                .iter()
                .filter(|title| **title == "用烤架烤食物")
                .count(),
            1
        );
        assert!(titles.contains(&"烤架烧水"));
        assert!(!titles.contains(&"用陶锅煮食"));
    }

    #[test]
    fn research_results_open_the_registered_recipe_or_use_at_the_top() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        let placement = Placement::new([984.0, 748.0], 2.0);
        for study in STUDIES {
            for &unlock in study.unlocks {
                lookup.close();
                assert!(lookup.open_research_result(unlock), "{unlock:?}");
                let page = lookup.page.unwrap();
                let index = page.current().expanded.unwrap();
                let entry = &lookup.entries[index];
                let expected = match unlock {
                    Unlock::Item(item) => (item, Tab::Obtain),
                    Unlock::BarkPaper => (Item::FiberPaper, Tab::Obtain),
                    Unlock::Mulch => (Item::Bark, Tab::Uses),
                };
                assert_eq!((page.topic, page.tab), (expected.0.into(), expected.1));
                assert_eq!(entry.required_research(), Some(study.project));
                if matches!(unlock, Unlock::BarkPaper) {
                    assert!(entry.uses(Item::Bark));
                    assert!(!entry.uses(Item::SugarCane));
                }
                if matches!(unlock, Unlock::Mulch) {
                    assert_eq!(entry.title, "用树皮覆盖树苗根部");
                }
                let station = CraftingStation::AdvancedTable(engine_core::BlockPosition([0; 3]));
                let view = lookup.view(placement, station).unwrap();
                assert!(view.widgets.iter().any(|widget| {
                    matches!(&widget.face, Face::Rule(_, true, ..))
                        && matches!(widget.action, Some(Action::Toggle(i)) if i == index)
                }));
                assert!(
                    !view
                        .widgets
                        .iter()
                        .any(|widget| { matches!(widget.action, Some(Action::FillRecipe(_))) })
                );
                assert!(lookup.pending_recipe.is_none());
            }
        }
    }

    #[test]
    fn research_note_and_manual_fill_follow_real_notebook_progress() {
        let project = Project::BarkPaper;
        let mut lookup = Lookup::default();
        let placement = Placement::new([1600.0, 900.0], 2.0);
        let station = CraftingStation::AdvancedTable(engine_core::BlockPosition([0; 3]));
        let no_transfers = |lookup: &Lookup| {
            !lookup
                .view(placement, station)
                .unwrap()
                .widgets
                .iter()
                .any(|widget| matches!(widget.action, Some(Action::FillRecipe(_))))
        };
        let game = Game::stone_age_world(1122);
        lookup.sync(&game);
        lookup.open(Item::FiberPaper, Tab::Obtain);
        assert!(lookup.research_note(project).unwrap().starts_with("未观察"));
        let sugar = &lookup.entries[lookup.page.unwrap().current().expanded.unwrap()];
        assert!(sugar.uses(Item::SugarCane));
        assert!(sugar.required_research().is_none());
        assert!(!no_transfers(&lookup));

        assert!(lookup.open_research_result(Unlock::BarkPaper));
        assert!(no_transfers(&lookup));
        for (completed, prefix) in [(false, "已记录，待研究"), (true, "已研究")] {
            let mut snapshot = game.snapshot();
            // Only the persisted notebook differs between these two UI fixtures.
            let mut mode = serde_json::to_value(snapshot.survival.take().unwrap()).unwrap();
            mode["farm_research"] = serde_json::json!({
                "observed": 1_u16 << project.study().observation as u16,
                "completed": if completed { 1_u16 << project as u16 } else { 0 },
                "orders": []
            });
            snapshot.survival = Some(serde_json::from_value(mode).unwrap());
            lookup.sync(&Game::restore(snapshot).unwrap());
            assert!(lookup.research_note(project).unwrap().starts_with(prefix));
            assert_eq!(no_transfers(&lookup), !completed);
            assert!(lookup.pending_recipe.is_none());
        }
    }

    #[test]
    fn farm_desk_shows_research_and_placement_without_assembly_controls() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        lookup.open(Item::BreedingTable, Tab::Uses);
        assert!(lookup.has_entries(Item::BreedingTable, Tab::Obtain));

        let placement = Placement::new([1600.0, 900.0], 2.0);
        let view = lookup.view(placement, CraftingStation::Player).unwrap();
        let rules: Vec<_> = view
            .widgets
            .iter()
            .filter_map(|widget| match &widget.face {
                Face::Rule(title, ..) => Some(title.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(rules, ["放置双格农作台", "记录观察并研究"]);
        assert!(view.widgets.iter().any(|widget| {
            matches!(&widget.face, Face::Note(text, _) if text.contains("预留同层相邻两格"))
        }));
        assert!(view.widgets.iter().all(|widget| {
            !matches!(widget.action, Some(Action::Layer(_)))
                && !matches!(widget.face, Face::Structure(..))
        }));
    }

    #[test]
    fn the_kiln_guide_switches_between_the_same_footprint_and_its_layers() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        lookup.open(Item::KilnCore, Tab::Uses);
        let placement = Placement::new([1600.0, 900.0], 2.0);
        let click_layer = |lookup: &mut Lookup, expected| {
            let view = lookup.view(placement, CraftingStation::Player).unwrap();
            let rect = view
                .widgets
                .iter()
                .find_map(|widget| match widget.action {
                    Some(Action::Layer(layer)) if layer == expected => Some(widget.rect),
                    _ => None,
                })
                .unwrap();
            let point = PhysicalPosition::new(
                f64::from(rect[0] + rect[2] / 2.0),
                f64::from(rect[1] + rect[3] / 2.0),
            );
            assert!(lookup.click(placement, CraftingStation::Player, point, point, false));
        };
        let check = |lookup: &Lookup, expected| {
            assert!(lookup.view(placement, CraftingStation::Player).unwrap().widgets.iter().any(|widget| matches!(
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
    fn lookup_uses_the_available_width_independently_of_window_height() {
        let mut lookup = Lookup::default();
        lookup.open(Item::FireDrill, Tab::Obtain);
        let panel = |width, height| lookup.panel(Placement::new([width, height], 2.0)).unwrap();
        assert!(panel(1400.0, 790.0)[2] < panel(2000.0, 1125.0)[2]);
        assert_eq!(panel(1280.0, 720.0)[2], panel(1280.0, 800.0)[2]);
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
    fn mixed_note_uses_space_after_a_number_and_keeps_punctuation_on_the_line() {
        let scale = font::relative_interface_scale(2.0, NOTE_SCALE);
        let measure = |text: &str| {
            text.chars()
                .map(|ch| font::interface(scale, ch).advance)
                .sum::<f32>()
        };
        let prefix = "一捆干草加 100 草料点。";
        let note = format!("{prefix}牛羊共用，食槽要放在闭合圈舍内。");
        let rows = wrap(&note, measure(prefix), scale);
        assert_eq!(rows[0], prefix);
        assert_eq!(rows.concat(), note);
        assert!(rows.iter().all(|row| measure(row) <= measure(prefix)));

        let note = "牛羊共用，食槽要放在圈舍内。";
        let rows = wrap(note, measure("牛羊共用"), scale);
        assert!(rows.iter().all(|row| !row.starts_with(['，', '。'])));
        assert_eq!(rows.concat(), note);
        assert_eq!(
            wrap("每份 12.5% 木材", measure("12.5%"), scale),
            ["每份", "12.5%", "木材"],
        );
    }

    #[test]
    fn the_seed_feed_amount_belongs_to_the_clickable_ingredient() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(279));
        lookup.open(Item::FeedTrough, Tab::Uses);
        let index = lookup
            .entries
            .iter()
            .position(|entry| entry.title == "种子饲料（鸡）")
            .unwrap();
        if lookup.page.unwrap().current().expanded != Some(index) {
            lookup.activate(Action::Toggle(index), false);
        }
        for size in [(1600, 1000), (900, 600)] {
            let placement = super::super::catalog_placement(size);
            let view = lookup.view(placement, CraftingStation::Player).unwrap();
            let widget = view
                .widgets
                .iter()
                .find(|widget| {
                    matches!(&widget.face,
                        Face::Item(Item::Seeds, Some(name), Some(count))
                            if name == item_name(Item::Seeds) && count == "×4"
                    )
                })
                .unwrap();
            let [x, y, w, h] = widget.rect;
            let near_end = PhysicalPosition::new((x + w - 1.0).into(), (y + h * 0.5).into());
            assert!(matches!(
                view.target(near_end),
                Some(Action::Item(Item::Seeds))
            ));
        }
    }

    #[test]
    fn narrow_guide_captions_keep_the_animal_group_together() {
        let scale = font::relative_interface_scale(2.0, BODY_SCALE);
        let width = advance("种子饲料", scale).max(advance("（牛羊）", scale));
        assert_eq!(
            compact_rule_title("种子饲料（鸡）", width, scale),
            Some(["种子饲料".into(), "（鸡）".into()]),
        );
        assert_eq!(
            compact_rule_title("草料（牛羊）", width, scale),
            Some(["草料".into(), "（牛羊）".into()]),
        );
    }

    #[test]
    fn lookup_notes_stay_smaller_when_the_font_hits_its_size_cap() {
        for scale in [1.0, 2.0, 4.0, 5.0] {
            let note_scale = font::relative_interface_scale(scale, NOTE_SCALE);
            let note = font::interface(note_scale, '草');
            let main = font::interface(scale, '草');
            assert!(note.size[1] < main.size[1]);
        }
    }

    #[test]
    fn container_returns_have_their_own_obtain_section_without_recipe_fill() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        let container = Item::Cup;
        let at = engine_core::BlockPosition([0; 3]);
        let station = CraftingStation::AdvancedTable(at);
        let placement = Placement::new([1600.0, 1140.0], 2.0);
        lookup.open(container, Tab::Obtain);
        let view = lookup.view(placement, station).unwrap();
        let category = |name| {
            view.widgets
                .iter()
                .position(|widget| matches!(&widget.face, Face::Text(title, _) if title == name))
                .unwrap()
        };
        let group = category("容器返还");
        let watering = lookup
            .entries
            .iter()
            .position(|rule| rule.title == "Water a field by hand")
            .unwrap();
        let placement_index = view
            .widgets
            .iter()
            .position(
                |widget| matches!(widget.action, Some(Action::Toggle(index)) if index == watering),
            )
            .unwrap();
        assert!(category("合成") < group && group < placement_index);
        assert!(
            view.widgets
                .iter()
                .any(|widget| matches!(widget.action, Some(Action::FillRecipe(_))))
        );

        let paper = lookup
            .entries
            .iter()
            .position(|rule| rule.gets(Item::FiberPaper) && rule.returns_container(container))
            .unwrap();
        lookup.activate(Action::Toggle(paper), false);
        let page = lookup.page.as_mut().unwrap();
        page.current_mut().offset = None;
        let view = lookup.view(placement, station).unwrap();
        assert!(view.widgets.iter().any(|widget| {
            matches!(widget.action, Some(Action::Toggle(index)) if index == paper)
                && matches!(widget.face, Face::Rule(_, true, ..))
        }));
        assert!(
            view.widgets
                .iter()
                .any(|widget| matches!(&widget.face, Face::Text(label, _) if label == "返还"))
        );
        assert!(view.widgets.iter().all(|widget| {
            !matches!(widget.action, Some(Action::FillRecipe(_)))
                && !matches!(widget.face, Face::Cell(_))
        }));

        assert!(lookup.has_entries(Item::Bowl, Tab::Obtain));
        assert!(lookup.entries.iter().any(|rule| {
            rule.method == Method::Eating && Lookup::matches(rule, Item::Bowl.into(), Tab::Obtain)
        }));
        assert!(lookup.entries.iter().any(|rule| {
            rule.title == "Cook in a clay pot"
                && Lookup::matches(rule, Item::Bowl.into(), Tab::Obtain)
        }));
        assert!(lookup.entries.iter().any(|rule| {
            rule.returns_container(Item::CastingCrucible)
                && Lookup::matches(rule, Item::CastingCrucible.into(), Tab::Obtain)
        }));
        assert!(
            lookup
                .entries
                .iter()
                .all(|rule| !rule.returns_container(Item::Dirt))
        );
    }

    #[test]
    fn guide_titles_name_the_action_and_avoid_repeating_the_product() {
        let mut lookup = Lookup::default();
        lookup.sync(&Game::stone_age_world(1122));
        let title = |item: Item, raw, tab| {
            let topic = item.into();
            let entry = lookup
                .entries
                .iter()
                .find(|entry| entry.title == raw && Lookup::matches(entry, topic, tab))
                .unwrap();
            rule_title(entry, topic, tab)
        };

        assert_eq!(
            title(Item::WaterCup, "Water a field by hand", Tab::Uses),
            "用杯装生水浇地"
        );
        assert_eq!(
            title(Item::WaterCup, "Consume and keep the container", Tab::Uses),
            "饮用杯装生水"
        );
        assert_eq!(
            title(Item::KitchenTable, "揉小麦面团", Tab::Uses),
            "揉小麦面团"
        );
        assert_eq!(title(Item::Wheat, "Wheat", Tab::Obtain), "栽培小麦 ×2-3");
        assert_eq!(
            title(Item::LeatherMesh, "Install the leather mesh", Tab::Uses),
            "安装皮革筛网"
        );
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
            let view = lookup.view(p, CraftingStation::Player).unwrap();
            let [x, y, w, _] = view.panel;
            assert!((x + w - (p.pack_left - 8.0 * p.scale)).abs() < 0.001);
            assert!(x >= 8.0 * p.scale);
            let scroll = PhysicalPosition::new(f64::from(x + 4.0), f64::from(y + 40.0));
            assert!(lookup.scroll(p, CraftingStation::Player, scroll, 2.0));
            let page = lookup.page.unwrap();
            assert!(page.current().offset.is_some_and(|offset| offset > 0.0));
            lookup.activate(Action::Item(Item::CrudeStoneTool), false);
            assert_eq!(lookup.page.unwrap().tab, Tab::Obtain);
            lookup.activate(Action::Back, false);
            assert_eq!(lookup.page, Some(page));
            saved = lookup.page;
        }
        assert_eq!(saved.unwrap().topic, Topic::Item(Item::Pebble));
    }
}
