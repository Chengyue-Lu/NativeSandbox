//! Both picking and drawing use the loads that a real device can accept.
//! Repeated measures of the same ingredient share a well, retaining the
//! individual stacks (and hence their original ages and returned vessels).
use super::{
    Fixture, Input, Measure, Output, PrepRecipe, PreparationState as State, Process, Recipe,
    SlotView, StationJob, Worksite,
};
use crate::content::Item;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortKind {
    Food,
    Liquid,
    Main,
    Fuel,
    Vessel,
    Tool,
    Dough,
    Filling,
    Starter,
}
impl PortKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Food => "食材",
            Self::Liquid => "液料",
            Self::Main => "主料",
            Self::Fuel => "燃料",
            Self::Vessel => "盛器",
            Self::Tool => "滤布",
            Self::Dough => "面坯",
            Self::Filling => "馅料",
            Self::Starter => "酵引",
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Accept {
    Food(Input),
    Specific(Item),
    Fuel,
}
#[derive(Clone, Debug)]
pub struct Port {
    pub kind: PortKind,
    pub limit: u16,
    pub count: u16,
    /// Actual index in the device, independent of where this cell is drawn.
    pub source: Option<usize>,
    pub hint: Option<Item>,
    filter: Accept,
    flexible: bool,
}
impl Port {
    fn new(site: Option<Fixture>, filter: Accept, limit: u16) -> Self {
        use Item::*;
        let hint = match filter {
            Accept::Food(Input::Stock(n)) if n.options.len() == 1 => Some(n.options[0]),
            Accept::Specific(i) => Some(i),
            _ => None,
        };
        let kind = match (filter, hint) {
            (Accept::Fuel, _) => PortKind::Fuel,
            // Cheese and stock occupy the same shelf, irrespective of the container.
            (Accept::Specific(_), _) if site == Some(Fixture::AgingRack) => PortKind::Main,
            (_, Some(FilterCloth)) => PortKind::Tool,
            (_, Some(Bowl | DinnerPlate | Cup | BakingTray | Ramekin)) => PortKind::Vessel,
            (_, Some(YeastStarter | BrewStarter)) => PortKind::Starter,
            (
                _,
                Some(
                    BoiledWaterCup | MilkCup | RiceWine | BeefStock | ChickenStock | PorkStock
                    | MuttonStock | SoySlurry | PeanutOil | LightRiceVinegar | AgedRiceVinegar,
                ),
            ) => PortKind::Liquid,
            (Accept::Food(Input::Ready(State::Sheet)), _) => PortKind::Dough,
            (_, Some(DirectDough | MincedBeef)) if site == Some(Fixture::Rolling) => {
                PortKind::Dough
            }
            (Accept::Food(_), _) if site == Some(Fixture::Rolling) => PortKind::Filling,
            _ => PortKind::Food,
        };
        Self {
            kind,
            limit,
            count: 0,
            source: None,
            hint,
            filter,
            flexible: false,
        }
    }
    pub fn label(&self) -> &'static str {
        use crate::kitchen::CutStyle::*;
        use Item::*;
        if self.flexible {
            return if self.kind == PortKind::Dough {
                "主料"
            } else {
                self.kind.label()
            };
        }
        match self.filter {
            Accept::Specific(MincedBeef) => "肉末",
            Accept::Specific(DirectDough) => "面团",
            Accept::Food(Input::NoodleStrands) => "面条",
            Accept::Food(Input::TomatoPieces) => "番茄料",
            Accept::Food(Input::OptionalChili) => "椒片",
            Accept::Food(Input::Cut([WhiteMushroom], _)) => "菇片",
            Accept::Food(Input::Cut([LeanPork], _)) => "瘦肉片",
            Accept::Food(Input::Cut([CleanedWholeFish], _)) => "划刀鱼",
            Accept::Food(Input::Cut([RawChicken], _)) => "鸡块",
            Accept::Food(Input::Cut([PorkBelly], _)) => "五花肉",
            Accept::Food(Input::Cut([BeefBrisket], _)) => "牛腩块",
            Accept::Food(Input::Cut([Tofu], Dice)) => "豆腐块",
            Accept::Food(Input::BeefSlices) => "牛肉片",
            Accept::Food(Input::Cut([PorkRibs], Dice)) => "肋排段",
            Accept::Food(Input::Cut([Tofu], Slice)) => "豆腐片",
            Accept::Food(Input::Cut([CenturyEgg], Slice)) => "皮蛋瓣",
            Accept::Food(Input::Stock(n)) if n.origin_label().is_some() => {
                n.origin_label().unwrap()
            }
            Accept::Food(Input::WrapMeat) => "熟肉",
            Accept::Food(Input::Ready(state)) => state.label(),
            Accept::Food(Input::Cut([Pork], Dice)) => "肉丁",
            Accept::Food(Input::Cut([Cabbage], Dice)) => "菜丁",
            Accept::Food(Input::Cut([BoiledEgg], Slice)) => "蛋片",
            Accept::Food(Input::Cut([RoastedFish | FishMeat], Slice)) => "鱼片",
            Accept::Food(Input::Cut([Bread], Slice)) => "面包片",
            Accept::Food(Input::Cut([Ginger], Shred)) => "姜丝",
            Accept::Food(Input::Cut([Apple, ..], _)) => "果片",
            Accept::Food(Input::Cut(_, Slice)) => "菜片",
            Accept::Food(Input::Cut(_, Shred)) => "菜丝",
            Accept::Food(Input::Cut(_, Dice)) => "菜丁",
            Accept::Food(Input::Stock(n)) => match n.options {
                [Flatbread] => "麦饼",
                [Egg] => "鸡蛋",
                [CookedRice] => "白饭",
                [BakedPotato] => "烤薯",
                [WhiteCutChicken] => "白切鸡",
                [BoiledWaterCup] => "熟水",
                _ => self.kind.label(),
            },
            _ => self.kind.label(),
        }
    }
    pub fn exact_quantity(&self) -> bool {
        !self.flexible
    }
    fn fits(&self, key: Key) -> bool {
        if self.count >= self.limit {
            return false;
        }
        match (self.filter, key.state) {
            (Accept::Fuel, None) => key.item.is_raw_log() || key.item == Item::Charcoal,
            (Accept::Specific(item), None) => item == key.item,
            (Accept::Food(Input::Stock(n)), None) => {
                n.options.contains(&key.item) && (n.origin.is_none() || n.origin == key.origin)
            }
            (Accept::Food(input), Some(state)) => input.accepts_part(state, key.item, key.origin),
            _ => false,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Key {
    pub item: Item,
    pub units: u16,
    pub origin: Option<Item>,
    pub state: Option<State>,
}
impl Key {
    #[cfg(test)]
    pub fn raw(item: Item) -> Self {
        Self::stack(crate::content::Stack::new(item, 1))
    }
    pub fn stack(stack: crate::content::Stack) -> Self {
        Self {
            item: stack.item,
            origin: super::menu::origin_of(stack),
            units: stack.seasoning_units().unwrap_or(1).into(),
            state: None,
        }
    }
    pub fn view(v: &SlotView) -> Self {
        Self {
            state: v.portion.map(|s| s.state),
            origin: v
                .portion
                .map_or_else(|| super::menu::origin_of(v.stack), |p| p.origin),
            ..Self::stack(v.stack)
        }
    }
}

#[derive(Clone, Copy)]
pub enum Inlet<'a> {
    Idle(Option<Fixture>),
    Skewers,
    Running(&'a StationJob),

    Challenge(Recipe),
}

type Pattern = Vec<Port>;
fn put(rule: &mut Pattern, site: Option<Fixture>, input: Input) {
    let count = if let Input::Stock(n) = input {
        if n.measure == Measure::Seasoning {
            return;
        }
        n.count
    } else {
        1
    };
    rule.push(Port::new(site, Accept::Food(input), count));
}
fn raw(rule: &mut Pattern, site: Option<Fixture>, item: Item, count: u16) {
    rule.push(Port::new(site, Accept::Specific(item), count));
}
fn fuel(rule: &mut Pattern, number: usize) {
    if number > 0 {
        rule.push(Port::new(None, Accept::Fuel, number as u16));
    }
}
fn prep(r: PrepRecipe) -> Pattern {
    let site = Some(r.fixture());
    let mut out = vec![];
    for (i, n) in r.ingredients() {
        let count = if site == Some(Fixture::Rolling) && i == Item::DirectDough {
            i.capacity()
        } else {
            n
        };
        raw(&mut out, site, i, count);
    }
    for &i in r.tools() {
        raw(&mut out, site, i, 1);
    }
    fuel(&mut out, usize::from(r.needs_fire()));
    out
}
fn day(p: Process, job: Option<&StationJob>, mixed: bool) -> Pattern {
    let rule = p.rule();
    let site = rule.site.fixture();
    let mut out = vec![];
    if job.is_none() {
        for &i in rule.load_for(|_| mixed).iter() {
            put(&mut out, site, i);
        }
    } else if let Some(step) = job.and_then(StationJob::current) {
        for &i in step.inputs {
            put(&mut out, site, i);
        }
    }
    if rule.hot() && job.is_none_or(|j| j.heat().is_none() && j.index() == 0) {
        fuel(&mut out, 1);
    }
    let initial = job
        .is_none()
        .then(|| p.initial_vessel(&rule.load_for(|_| mixed)))
        .flatten();
    let dish = initial.or_else(|| match rule.result {
        Output::Dish(r)
            if !matches!(
                p,
                Process::SteamEgg | Process::PreparedRice | Process::DanDan
            ) =>
        {
            r.definition().vessel
        }
        _ => None,
    });
    if let Some(d) = dish {
        raw(&mut out, site, d, 1);
    }
    out
}
fn match_pattern(mut ports: Pattern, row: &[Key]) -> Option<Pattern> {
    for (index, &key) in row.iter().enumerate() {
        let port = ports.iter_mut().find(|s| s.fits(key))?;
        if port.source.is_none() {
            port.source = Some(index);
        }
        // Preparations use measured portions for seasonings. The same
        // item used as a whole ingredient in another process is still one.
        let amount = if matches!(port.filter, Accept::Specific(_)) {
            key.units
        } else {
            1
        };
        port.count = (port.count + amount).min(port.limit);
    }
    Some(ports)
}

impl Inlet<'_> {
    pub fn idle(site: Option<Fixture>, mount: Option<super::GrillMount>) -> Self {
        if site == Some(Fixture::Grill) && mount == Some(super::GrillMount::Skewers) {
            Self::Skewers
        } else {
            Self::Idle(site)
        }
    }
    fn patterns(self) -> Vec<Pattern> {
        match self {
            Self::Challenge(recipe) => {
                let d = recipe.definition();
                if d.perfect_ms.is_none() {
                    return vec![];
                }
                let mut out = vec![];
                for &n in d.needs {
                    put(&mut out, None, Input::Stock(n));
                }
                if let Some(v) = d.vessel {
                    raw(&mut out, None, v, 1);
                }
                fuel(&mut out, d.lanes.iter().filter(|l| l.site.hot()).count());
                vec![out]
            }
            Self::Running(job) => {
                if job.ready() {
                    vec![]
                } else {
                    vec![day(job.process(), Some(job), false)]
                }
            }
            Self::Skewers => Process::ALL
                .iter()
                .copied()
                .filter(|p| p.rule().site == Worksite::Skewers)
                .map(|p| day(p, None, true))
                .collect(),
            Self::Idle(site) => {
                let mut rows = vec![];
                for &p in Process::ALL {
                    if p.rule().site.fixture() != site || p.rule().site == Worksite::Skewers {
                        continue;
                    }
                    rows.push(day(p, None, true));
                    if p.rule().load_for(|_| false).len() != p.rule().load.len()
                        || p == Process::BeatEgg
                    {
                        rows.push(day(p, None, false));
                    }
                }
                if let Some(f) = site {
                    rows.extend(PrepRecipe::for_station(f).map(prep));
                }
                rows
            }
        }
    }
    pub fn accepts(self, slots: &[SlotView], target: &Port, input: &SlotView) -> bool {
        let key = Key::view(input);
        if !target.flexible && !target.fits(key) {
            return false;
        }
        let mut keys: Vec<_> = slots.iter().map(Key::view).collect();
        keys.push(key);
        let new_index = keys.len() - 1;
        self.patterns()
            .into_iter()
            .filter_map(|p| match_pattern(p, &keys))
            .any(|candidate| {
                candidate.iter().any(|p| {
                    p.kind == target.kind
                        && p.source == Some(target.source.unwrap_or(new_index))
                        && p.count > target.count
                        && target.hint.is_none_or(|i| i == key.item)
                })
            })
    }
    pub(crate) fn allows(self, row: &[Key]) -> bool {
        self.patterns()
            .into_iter()
            .any(|p| match_pattern(p, row).is_some())
    }
    /// Each occupied role has one cell. Uncommitted sites show the usable
    /// roles of the remaining transformations, without picking a dish.
    pub fn ports(self, slots: &[SlotView]) -> Vec<Port> {
        let row: Vec<_> = slots.iter().map(Key::view).collect();
        let choices: Vec<_> = self
            .patterns()
            .into_iter()
            .filter_map(|p| match_pattern(p, &row))
            .collect();
        if choices.is_empty() {
            // A player may switch a tab or a preparation while materials
            // are still there. Nothing becomes invisible or irretrievable.
            return row
                .iter()
                .enumerate()
                .map(|(i, k)| {
                    let mut p = Port::new(None, Accept::Specific(k.item), 1);
                    p.source = Some(i);
                    p.count = 1;
                    p
                })
                .collect();
        }
        if matches!(self, Self::Challenge(_) | Self::Running(_)) || choices.len() == 1 {
            return choices.into_iter().next().unwrap();
        }
        // A raw board input can have multiple equivalent preparations,
        // e.g. a single piece of pork can be minced or trimmed.
        let mut ports = vec![];
        for kind in [
            PortKind::Dough,
            PortKind::Filling,
            PortKind::Food,
            PortKind::Liquid,
            PortKind::Main,
            PortKind::Starter,
            PortKind::Tool,
            PortKind::Fuel,
            PortKind::Vessel,
        ] {
            let mut group: Vec<_> = choices[0]
                .iter()
                .filter(|p| p.kind == kind && p.source.is_some())
                .cloned()
                .collect();
            // Water alone may still be destined for eggs, poaching or stock.
            // Do not impose the first recipe's minimum on its shared well.
            for filled in &mut group {
                for alternative in choices
                    .iter()
                    .flatten()
                    .filter(|p| p.kind == kind && p.source == filled.source)
                {
                    if alternative.limit != filled.limit {
                        filled.limit = filled.limit.max(alternative.limit);
                        filled.flexible = true;
                    }
                }
            }
            let max = choices
                .iter()
                .map(|p| p.iter().filter(|p| p.kind == kind).count())
                .max()
                .unwrap_or(0);
            if max == 0 {
                continue;
            }
            let wanted = match kind {
                PortKind::Food | PortKind::Filling => max.min(group.len() + 1),
                _ => max,
            };
            for proposal in &choices {
                for p in proposal
                    .iter()
                    .filter(|p| p.kind == kind && p.source.is_none())
                {
                    if group.len() >= wanted {
                        break;
                    }
                    let mut cell = p.clone();
                    // Keep a single known utensil visible before the food is
                    // selected. Other oven loads still work without a tray.
                    if kind != PortKind::Vessel
                        || !choices
                            .iter()
                            .flatten()
                            .filter(|v| v.kind == kind)
                            .all(|v| v.hint == p.hint)
                    {
                        cell.hint = None;
                    }
                    cell.flexible = true;
                    group.push(cell);
                }
            }
            ports.extend(group);
        }
        ports
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::Stack;
    fn raw_unit(i: Item) -> SlotView {
        SlotView {
            stack: Stack::new(i, 1),
            portion: None,
        }
    }
    fn place(form: Inlet, slots: &mut Vec<SlotView>, next: SlotView) {
        let ports = form.ports(slots);
        assert!(
            ports.iter().any(|p| form.accepts(slots, p, &next)),
            "no visible cell for {next:?} in {ports:?}, with {slots:?}"
        );
        slots.push(next);
        let after = form.ports(slots);
        assert_eq!(
            after.iter().map(|p| p.count as usize).sum::<usize>(),
            slots.len()
        );
    }
    fn sample(p: &Port) -> SlotView {
        use crate::kitchen::{CutStyle, PreparationView};
        let (item, state) = match p.filter {
            Accept::Fuel => (Item::Charcoal, None),
            Accept::Specific(item) => (item, None),
            Accept::Food(Input::Stock(n)) => (n.options[0], None),
            Accept::Food(Input::Cut(items, cut)) => (items[0], Some(State::Cut(cut))),
            Accept::Food(Input::NoodleStrands) => (Item::DirectDough, Some(State::PulledNoodles)),
            Accept::Food(Input::TomatoPieces) => (Item::Tomato, Some(State::Cut(CutStyle::Dice))),
            Accept::Food(Input::OptionalChili) => (Item::Chili, Some(State::Cut(CutStyle::Slice))),
            Accept::Food(Input::BeefSlices | Input::WrapMeat) => {
                (Item::RoastedMeat, Some(State::Cut(CutStyle::Slice)))
            }
            Accept::Food(Input::Ready(state)) => (Item::DirectDough, Some(state)),
        };
        SlotView {
            stack: Stack::new(item, 1).with_food_sources([
                match p.filter {
                    Accept::Food(Input::BeefSlices) => Some(Item::Beef),
                    Accept::Food(Input::Stock(n)) => n.origin,
                    _ => None,
                },
                None,
            ]),
            portion: state.map(|state| PreparationView {
                slot: 0,
                item,
                state,
                local: true,
                origin: matches!(p.filter, Accept::Food(Input::BeefSlices)).then_some(Item::Beef),
                spoilage: 0,
            }),
        }
    }
    #[test]
    fn the_same_dried_fruit_twice_and_sliced_pork_do_not_match() {
        let dry = |i| SlotView {
            stack: Stack::new(Item::DriedFruit, 1).with_food_sources([Some(i), None]),
            portion: None,
        };
        let apple = dry(Item::Apple);
        let form = Inlet::Challenge(Recipe::EightTreasureCongee);
        let ports = form.ports(&[apple]);
        assert!(!ports.iter().any(|p| form.accepts(&[apple], p, &apple)));
        assert!(
            ports
                .iter()
                .any(|p| form.accepts(&[apple], p, &dry(Item::Strawberry)))
        );
        let mut portion = sample(&Port::new(None, Accept::Food(Input::BeefSlices), 1));
        portion.stack = Stack::new(Item::RoastedMeat, 1);
        let at = Inlet::Idle(None);
        let slots = day(Process::BeefNoodles, None, true)
            .iter()
            .filter(|v| !matches!(v.filter, Accept::Food(Input::BeefSlices)))
            .map(sample)
            .collect::<Vec<_>>();
        let ports = at.ports(&slots);
        assert!(ports.iter().any(|p| at.accepts(&slots, p, &portion)));
        portion.portion.as_mut().unwrap().origin = Some(Item::Pork);
        assert!(!ports.iter().any(|p| at.accepts(&slots, p, &portion)));
    }
    #[test]
    fn every_daily_load_is_reachable_by_drag_and_rejects_the_wrong_target() {
        for &p in Process::ALL {
            let site = p.rule().site.fixture();
            for mixed in [true, false] {
                let plan = Inlet::idle(site, p.rule().site.mount());
                let ports = day(p, None, mixed);
                let pieces = ports
                    .iter()
                    .flat_map(|p| std::iter::repeat_n(sample(p), p.limit as usize))
                    .collect::<Vec<_>>();
                for recipe_order in [pieces.clone(), pieces.into_iter().rev().collect()] {
                    let mut slots = vec![];
                    for v in recipe_order {
                        place(plan, &mut slots, v);
                    }
                }
            }
        }
        let stew = Inlet::Idle(Some(Fixture::Stew));
        let water = raw_unit(Item::BoiledWaterCup);
        let mut before = vec![raw_unit(Item::Charcoal), water, water];
        let well = stew
            .ports(&before)
            .into_iter()
            .find(|p| p.kind == PortKind::Liquid)
            .unwrap();
        assert!(!well.exact_quantity());
        assert!(stew.accepts(&before, &well, &water));
        place(stew, &mut before, raw_unit(Item::ChickenLeg));
        let well = stew
            .ports(&before)
            .into_iter()
            .find(|p| p.kind == PortKind::Liquid)
            .unwrap();
        // Chicken stock is also valid with two legs, three waters.
        assert!(stew.accepts(&before, &well, &water));
        let plan = Inlet::Idle(None);
        let base = [raw_unit(Item::Flatbread)];
        let ports = plan.ports(&base);
        assert_eq!(ports.len(), 3);
        assert!(plan.accepts(&base, &ports[1], &sample(&ports[1])));
        assert!(!plan.accepts(&base, &ports[2], &sample(&ports[1])));
        assert_eq!(Inlet::Idle(Some(Fixture::Rolling)).ports(&[]).len(), 2);
    }
    #[test]
    fn one_shelf_accepts_cheese_or_stock_but_a_cabinet_has_no_prep_slots() {
        assert!(Inlet::Idle(Some(Fixture::Cabinet)).ports(&[]).is_empty());
        let form = Inlet::Idle(Some(Fixture::AgingRack));
        let ports = form.ports(&[]);
        assert_eq!(ports.len(), 1);
        let well = &ports[0];
        assert_eq!(well.kind, PortKind::Main);
        assert_eq!(well.hint, None);
        assert!(!form.accepts(&[], well, &raw_unit(Item::BoiledWaterCup)));
        for item in [
            Item::FreshCheese,
            Item::MeatSoup,
            Item::ChickenStock,
            Item::BeefStock,
            Item::PorkStock,
            Item::MuttonStock,
        ] {
            let mut slots = vec![];
            place(form, &mut slots, raw_unit(item));
            let loaded = form.ports(&slots);
            assert_eq!(loaded.len(), 1);
            assert_eq!(loaded[0].source, Some(0));
            assert!(!form.accepts(&slots, &loaded[0], &raw_unit(item)));
        }
    }
    #[test]
    fn every_prep_has_a_visible_cell_per_material_including_tools_and_fuel() {
        let mut covered = Vec::new();
        for &fixture in Fixture::ALL {
            for recipe in PrepRecipe::for_station(fixture) {
                let mut pieces = vec![];
                for (i, n) in recipe.ingredients() {
                    for _ in 0..n {
                        pieces.push(i);
                    }
                }
                pieces.extend(recipe.tools());
                if recipe.needs_fire() {
                    pieces.push(Item::Charcoal);
                }
                let plan = Inlet::Idle(Some(fixture));
                let expected = recipe.ingredients().count()
                    + recipe.tools().len()
                    + usize::from(recipe.needs_fire());
                assert_eq!(prep(recipe).len(), expected, "{recipe:?}");
                for reverse in [false, true] {
                    if reverse {
                        pieces.reverse();
                    }
                    let mut slots = vec![];
                    for &i in &pieces {
                        let mut unit = raw_unit(i);
                        if recipe.measured(i) {
                            unit.stack = unit.stack.as_loose_seasoning();
                        }
                        place(plan, &mut slots, unit);
                    }
                    assert_eq!(
                        plan.ports(&slots).iter().filter(|p| p.count > 0).count(),
                        expected,
                        "{recipe:?}"
                    );
                    if !recipe.is_continuation() {
                        assert_eq!(
                            PrepRecipe::resolve(fixture, recipe.operation(), &slots),
                            Some(recipe),
                            "{recipe:?}"
                        );
                    }
                    let keys = slots.iter().map(Key::view).collect::<Vec<_>>();
                    assert!(Inlet::Idle(Some(fixture)).allows(&keys), "{recipe:?}");
                }
                assert!(!covered.contains(&recipe), "duplicate {recipe:?}");
                covered.push(recipe);
            }
        }
        assert_eq!(covered.len(), PrepRecipe::all().count());
        assert!(PrepRecipe::all().all(|r| covered.contains(&r)));
    }
    #[test]
    fn board_is_one_well_and_the_oven_has_a_separate_tray_for_pastry() {
        let board = Inlet::Idle(Some(Fixture::Board));
        assert_eq!(board.ports(&[]).len(), 1);
        assert!(!board.allows(&[Key::raw(Item::Beef), Key::raw(Item::Beef)]));
        assert!(!board.allows(&[Key::raw(Item::Beef), Key::raw(Item::Pork)]));
        let clay = board.ports(&[raw_unit(Item::SievedClay), raw_unit(Item::SievedClay)]);
        assert_eq!((clay.len(), clay[0].count), (1, 2));
        let oven = Inlet::Idle(Some(Fixture::Oven));
        let mut slots = vec![];
        let ports = oven.ports(&slots);
        assert_eq!(ports.len(), 3);
        let tray = ports.iter().find(|p| p.kind == PortKind::Vessel).unwrap();
        assert_eq!(tray.hint, Some(Item::BakingTray));
        assert!(oven.accepts(&slots, tray, &raw_unit(Item::BakingTray)));
        assert!(!oven.accepts(&slots, tray, &raw_unit(Item::DinnerPlate)));
        assert!(!oven.allows(&[Key::raw(Item::BakingTray), Key::raw(Item::WheatDough)]));
        let fuel = oven
            .ports(&slots)
            .into_iter()
            .find(|p| p.kind == PortKind::Fuel)
            .unwrap();
        assert!(!oven.accepts(&slots, &fuel, &raw_unit(Item::WheatDough)));
        place(oven, &mut slots, raw_unit(Item::Charcoal));
        place(oven, &mut slots, raw_unit(Item::WheatDough));
        assert_eq!(oven.ports(&slots).len(), 2);
        assert!(
            oven.ports(&slots)
                .iter()
                .all(|p| p.kind != PortKind::Vessel)
        );
        assert!(!oven.allows(&[Key::raw(Item::Charcoal), Key::raw(Item::DirectDough)]));
    }
    #[test]
    fn grill_attachment_filters_the_menu_before_the_first_drop() {
        let series = Inlet::idle(
            Some(Fixture::Grill),
            Some(super::super::GrillMount::Skewers),
        );
        let pan = Inlet::idle(Some(Fixture::Grill), Some(super::super::GrillMount::Pan));
        let skewered = Key {
            state: Some(State::SkeweredMeat),
            ..Key::raw(Item::Mutton)
        };
        assert!(series.allows(&[skewered]));
        assert!(!pan.allows(&[skewered]));
        assert!(pan.allows(&[Key::raw(Item::BeefPatty)]));
        assert!(!series.allows(&[Key::raw(Item::BeefPatty)]));
    }
    #[test]
    fn challenge_has_no_generic_spare_cells() {
        for (r, n) in [
            (Recipe::Burger, 5),
            (Recipe::SushiPlatter, 5),
            (Recipe::HainanChickenRice, 6),
        ] {
            let form = Inlet::Challenge(r);
            let ports = form.ports(&[]);
            assert_eq!(ports.len(), n);
            let mut slots = vec![];
            for port in ports {
                for _ in 0..port.limit {
                    place(
                        form,
                        &mut slots,
                        raw_unit(port.hint.unwrap_or(Item::Charcoal)),
                    );
                }
            }
            assert!(form.ports(&slots).iter().all(|p| p.count == p.limit));
            assert!(!form.allows(&[Key::raw(Item::Egg)]));
        }
    }
}
