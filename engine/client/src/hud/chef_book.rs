//! The portable cookbook and the live recipe slip read the same recipe lanes.
#[path = "chef_sources.rs"]
mod sources;
use super::*;
use crate::hud::ItemIconSize;
use kitchen::{Definition, Measure, Need, Worksite};

const RULE: [f32; 4] = [0.447, 0.373, 0.247, 1.0];
const GREEN: [f32; 4] = [0.047, 0.136, 0.088, 1.0];
const WARM: [f32; 4] = [0.228, 0.117, 0.052, 1.0];
const SHEET: [f32; 4] = [0.868, 0.807, 0.685, 1.0];
const HIGHLIGHT: [f32; 4] = [0.989, 0.954, 0.827, 1.0];

fn fill(c: &mut Canvas, [x, y, w, h]: Rect, color: [f32; 4]) {
    c.rect(x, y, w, h, color);
}
pub(super) fn caption(
    c: &mut Canvas,
    r: Rect,
    value: &str,
    ink: [f32; 4],
    weight: f32,
    right: bool,
) {
    let normal = c.scale;
    c.scale *= weight;
    let fitted = c.fit_catalog_text(value, r[2]);
    let x = if right {
        r[0] + r[2] - c.text_width(&fitted)
    } else {
        r[0]
    };
    c.text(
        x.round(),
        (r[1] + r[3] * 0.5 - 5.4 * c.scale).round(),
        &fitted,
        ink,
    );
    c.scale = normal;
}
pub(super) fn icon(c: &mut Canvas, r: Rect, item: Item) {
    c.stack_with_size(r, Stack::new(item, 1), ItemIconSize::GuiSlot, None);
}
fn unit(need: &Need) -> &'static str {
    if need.measure == Measure::Seasoning {
        "小份"
    } else {
        ""
    }
}

fn ingredient_layout(panel: Panel, def: Definition, book: bool) -> (f32, f32, f32, f32, usize) {
    let (x, y, w, pitch) = if book {
        (434., 170., 242., 24.)
    } else {
        (53., 196., 187., 22.)
    };
    let count = def.needs.len();
    // Fit the ninth line above the checklist on the narrow recipe leaf.
    let height: f32 = if book { 192. } else { 176. };
    let pitch = f32::min(pitch, height / count.clamp(1, INGREDIENT_WINDOW) as f32);
    let start = panel
        .ingredient_scroll
        .min(count.saturating_sub(INGREDIENT_WINDOW));
    (x, y, w, pitch, start)
}
pub(super) fn ingredient_at(
    l: &Layout,
    panel: Panel,
    def: Definition,
    hit: impl Fn(Rect) -> bool,
) -> Option<usize> {
    let (x, y, w, pitch, start) = ingredient_layout(panel, def, true);
    (start..def.needs.len())
        .take(INGREDIENT_WINDOW)
        .find(|&i| hit(l.rect(x, y + pitch * (i - start) as f32, w, pitch)))
}
fn ingredients(
    l: &Layout,
    c: &mut Canvas,
    panel: Panel,
    def: Definition,
    book: bool,
) -> Option<String> {
    let mut hint = None;
    let (x, y, w, pitch, start) = ingredient_layout(panel, def, book);
    let count = def.needs.len();
    let hovered = book
        .then(|| ingredient_at(l, panel, def, |r| l.over(r)))
        .flatten();
    let focused = hovered.or(panel.ingredient_pin);
    for (i, need) in def
        .needs
        .iter()
        .skip(start)
        .take(INGREDIENT_WINDOW)
        .enumerate()
    {
        let top = y + pitch * i as f32;
        let r = l.rect(x, top, w, pitch);
        if book && focused == Some(start + i) {
            fill(c, r, HIGHLIGHT);
            let item = if panel.recipe == Recipe::SweetSourFish
                && need.options.contains(&Item::AgedRiceVinegar)
            {
                Item::AgedRiceVinegar
            } else {
                need.options[0]
            };
            hint = sources::source(item, need.origin);
        } else if book && i % 2 == 0 {
            fill(c, r, [0.70, 0.58, 0.39, 0.16]);
        }
        let label = if let Some(origin) = need.origin_label() {
            origin.to_owned()
        } else if need.options.len() >= 4 && need.options.contains(&Item::ChickenStock) {
            if need.options.contains(&Item::FishSoup) {
                "鱼汤或高汤"
            } else {
                "任一种高汤"
            }
            .to_string()
        } else if book {
            need.options
                .iter()
                .map(|&item| name(item))
                .collect::<Vec<_>>()
                .join("／")
        } else {
            let flag = if !panel.planning_challenge && need.options.len() > 1 {
                "等"
            } else {
                ""
            };
            format!("{}{flag}", name(need.options[0]))
        };
        let label = if need.optional && !panel.planning_challenge {
            format!("{label} (可省)")
        } else {
            label
        };
        let qty = format!("×{}{}", need.count * u16::from(panel.portions), unit(need));
        let width = (c.text_width(&qty) / l.s).ceil() + 5.;
        let item = need.options[0];
        icon(c, l.rect(x + 1., top + 1., pitch - 2., pitch - 2.), item);
        caption(
            c,
            l.rect(x + pitch + 4., top, w - pitch - 9. - width, pitch),
            &label,
            if need.optional && !panel.planning_challenge {
                WARM
            } else {
                INK
            },
            1.,
            false,
        );
        caption(
            c,
            l.rect(x + w - width - 1., top, width, pitch),
            &qty,
            INK,
            1.,
            true,
        );
    }
    if count > INGREDIENT_WINDOW {
        let height = pitch * INGREDIENT_WINDOW as f32;
        fill(c, l.rect(x + w + 3., y, 2., height), RULE);
        let h = height * INGREDIENT_WINDOW as f32 / count as f32;
        fill(
            c,
            l.rect(x + w + 2., y + height * start as f32 / count as f32, 4., h),
            GREEN,
        );
    }
    hint
}

pub(super) fn site_name(site: Worksite) -> &'static str {
    match site {
        Worksite::Board => "切配板",
        Worksite::Table => "厨台",
        Worksite::Rolling => "揉面板",
        Worksite::Stew => "装锅厨房灶",
        Worksite::Steam => "煮锅·蒸屉",
        Worksite::Skewers => "厨房灶·串架",
        Worksite::Basin => "和面盆",
        Worksite::Pan => "厨房灶·煎盘",
        Worksite::Oven => "厨房烤炉",
    }
}

fn lane_label(def: Definition, i: usize) -> String {
    let site = def.lanes[i].site;
    site_name(site).into()
}

fn check(c: &mut Canvas, l: &Layout, x: f32, y: f32, done: bool, started: bool) {
    let color = if done {
        SELECTED
    } else if started {
        [0.53, 0.285, 0.08, 1.]
    } else {
        RULE
    };
    fill(c, l.rect(x, y, 12., 12.), color);
    if done {
        for (i, h) in [5, 6, 7, 8, 7, 6, 5, 4, 3].into_iter().enumerate() {
            fill(c, l.rect(x + 1.5 + i as f32, y + h as f32, 1.5, 1.7), WHITE)
        }
    } else {
        fill(c, l.rect(x + 1., y + 1., 10., 10.), HIGHLIGHT);
        if started {
            fill(c, l.rect(x + 3., y + 3., 6., 6.), color);
        }
    }
}

pub(super) fn note_row(l: &Layout, definition: Definition, i: usize, book: bool) -> Rect {
    if book {
        let dy = (190. / definition.lanes.len().max(1) as f32).min(44.);
        l.rect(697., 170. + i as f32 * dy, 166., dy)
    } else {
        let dy = (101. / definition.lanes.len().max(1) as f32).min(23.);
        l.rect(52., 399. + i as f32 * dy, 188., dy)
    }
}

pub(super) fn draw_recipe_leaf(
    l: &Layout,
    c: &mut Canvas,
    panel: Panel,
    progress: &kitchen::Progress,
    busy: bool,
    fuel_need: Option<usize>,
) {
    let def = definition_of(panel.recipe, panel.prepared);
    super::case::banner(l, c);
    icon(c, l.rect(52., 94., 23., 23.), Item::KitchenCookbook);
    caption(c, l.rect(81., 93., 155., 25.), "食谱", WARM, 1.24, false);
    for y in [124., 176., 376., 502.] {
        fill(c, l.rect(52., y, 188., 1.), RULE);
    }
    fill(c, l.rect(52., 132., 36., 36.), SHEET);
    icon(c, l.rect(53., 133., 34., 34.), def.product);
    caption(
        c,
        l.rect(98., 130., 140., 22.),
        name(def.product),
        INK,
        1.19,
        false,
    );
    let count = if panel.planning_challenge {
        let fuel = fuel_need.unwrap_or_else(|| def.lanes.iter().filter(|v| v.site.hot()).count());
        let vessel = def
            .vessel
            .map(|v| format!("{} ×1", name(v)))
            .unwrap_or_default();
        if fuel == 0 {
            format!("一份 · {vessel}")
        } else {
            format!("{vessel}   添燃料 ×{fuel}")
        }
    } else {
        format!("{} 份", panel.portions)
    };
    l.button(c, l.rect(194., 95., 47., 21.), "收起", false);
    caption(c, l.rect(98., 152., 140., 17.), &count, GREEN, 1., false);
    caption(
        c,
        l.rect(53., 178., 184., 18.),
        if panel.planning_challenge {
            "一份挑战用料 · 全部新鲜"
        } else {
            "所需材料"
        },
        WARM,
        1.,
        false,
    );
    ingredients(l, c, panel, def, false);

    let total = def.lanes.len();
    let done = |i| progress.marked(panel.recipe, panel.prepared, i);
    let n = (0..total).filter(|&i| done(i)).count();
    caption(
        c,
        l.rect(53., 379., 121., 19.),
        &format!("我的记录  {n}/{total}"),
        WARM,
        1.,
        false,
    );
    if n > 0 {
        l.button(c, l.rect(193., 378., 47., 19.), "清空", false);
    }
    for (i, lane) in def.lanes.iter().enumerate() {
        let r = note_row(l, def, i, false);
        if l.over(r) {
            fill(c, r, HIGHLIGHT);
        }
        let top = (r[1] - l.y) / l.s;
        let dy = r[3] / l.s;
        check(c, l, 53., top + (dy - 12.) / 2., done(i), false);
        caption(
            c,
            l.rect(72., top, 168., dy),
            lane.title,
            if done(i) { GREEN } else { INK },
            1.,
            false,
        );
    }
    l.button(c, l.rect(52., 512., 85., 23.), "查看食谱", false);
    if !busy {
        l.button(c, l.rect(151., 512., 88., 23.), "一键转移", true);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Chapter {
    Intro,
    Skills,
    Basics,
    Brewing,
    Daily,
    Advanced,
    Records,
}
impl Chapter {
    pub(super) const ALL: [Self; 7] = [
        Self::Intro,
        Self::Skills,
        Self::Basics,
        Self::Brewing,
        Self::Daily,
        Self::Advanced,
        Self::Records,
    ];
    pub(super) fn dishes(self) -> bool {
        matches!(self, Self::Daily | Self::Advanced)
    }
    fn title(self) -> &'static str {
        [
            "入门",
            "技法",
            "基础加工",
            "发酵酿造",
            "日常菜",
            "名菜",
            "记录",
        ][self as usize]
    }
}
pub(super) fn tab(l: &Layout, i: usize) -> Rect {
    l.rect(149. + i as f32 * 106., 7., 103., 27.)
}
fn basics(ch: Chapter, filter: &str) -> Vec<kitchen::PrepRecipe> {
    use kitchen::Fixture::*;
    let needle = crate::catalog_data::normalize(filter);
    let has = |v: &str| crate::catalog_data::normalize(v).contains(&needle);
    kitchen::PrepRecipe::all()
        .filter(|r| {
            let fermented = matches!(r.fixture(), Fermenter | Brewery)
                || r.operation() == kitchen::PrepOperation::Age;
            (fermented == (ch == Chapter::Brewing))
                && (has(name(r.product()))
                    || has(r.fixture().label())
                    || has(r.operation().label())
                    || r.ingredients().any(|(i, _)| has(name(i))))
        })
        .collect()
}
pub(super) fn entry_count(ch: Chapter, filter: &str) -> usize {
    match ch {
        Chapter::Basics | Chapter::Brewing => basics(ch, filter).len(),
        Chapter::Records => Recipe::ALL.len(),
        _ => matching(ch, filter).count(),
    }
}
fn reference_page(p: Panel, n: usize) -> usize {
    p.recipe_page.min(n.saturating_sub(1) / RECIPES_PER_PAGE)
}
pub(super) fn reference_click(
    l: &Layout,
    p: Panel,
    filter: &str,
    hit: impl Fn(Rect) -> bool,
) -> Option<Click> {
    if hit(l.rect(847., 55., 26., 24.)) {
        return Some(Click::Close);
    }
    if matches!(p.chapter, Chapter::Intro | Chapter::Skills) {
        return None;
    }
    let n = entry_count(p.chapter, filter);
    let page = reference_page(p, n);
    if p.chapter != Chapter::Records && hit(l.rect(171., 519., 221., 26.)) {
        return Some(Click::Search);
    }
    for i in 0..RECIPES_PER_PAGE {
        if hit(l.recipe(i)) && page * RECIPES_PER_PAGE + i < n {
            return Some(Click::Entry(page * RECIPES_PER_PAGE + i));
        }
    }
    if page > 0 && hit(l.rect(171., 552., 34., 24.)) {
        return Some(Click::RecipePage(page - 1));
    }
    if (page + 1) * RECIPES_PER_PAGE < n && hit(l.rect(359., 552., 34., 24.)) {
        return Some(Click::RecipePage(page + 1));
    }
    None
}
fn reference(l: &Layout, c: &mut Canvas, p: Panel, filter: &str, search: bool, game: &Game) {
    let Some(player) = game.survival() else {
        return;
    };
    let progress = player.chef_progress();
    let ch = p.chapter;
    caption(
        c,
        l.rect(208., 54., 183., 36.),
        ch.title(),
        WARM,
        1.45,
        false,
    );
    fill(c, l.rect(169., 95., 224., 1.), RULE);
    l.button(c, l.rect(847., 55., 26., 24.), "×", false);
    let title =
        |c: &mut Canvas, y, t: &str| caption(c, l.rect(440., y, 395., 35.), t, GREEN, 1.42, false);
    let line =
        |c: &mut Canvas, y, t: &str| caption(c, l.rect(442., y, 413., 26.), t, INK, 1.06, false);
    if matches!(ch, Chapter::Intro | Chapter::Skills) {
        for (i, t) in Technique::ALL.into_iter().enumerate() {
            let y = 118. + i as f32 * 94.;
            icon(
                c,
                l.rect(170., y, 35., 35.),
                [
                    Item::KitchenPrepBoard,
                    Item::KitchenFryingPan,
                    Item::KitchenBoilingPot,
                    Item::KitchenRollingBoard,
                ][i],
            );
            caption(c, l.rect(212., y, 164., 34.), t.label(), INK, 1.24, false);
            let state = if progress.fluent(t) {
                "熟练"
            } else if progress.mastered(t) {
                "已学会"
            } else {
                "待练习"
            };
            caption(
                c,
                l.rect(213., y + 36., 167., 23.),
                &format!("{state}   {}/3", progress.proficiency(t)),
                WARM,
                1.,
                false,
            );
        }
        if ch == Chapter::Intro {
            for (i, (a, b, d)) in [
                (
                    "搭好工位",
                    "在台面放置切配板或和面盆。",
                    "砖灶上安装煮锅、煎盘或串架。",
                ),
                (
                    "从材料开始",
                    "点击拿放，右键分取，Shift 快捷转移。",
                    "工位上的材料决定可做的操作。",
                ),
                (
                    "练习与加工",
                    "在工位的练习页学会技法，解锁同类加工。",
                    "切配、装配等半成品可留在厨房继续用。",
                ),
                (
                    "随手记",
                    "把菜谱送到厨台，逐条勾选已做工序。",
                    "日常做菜可以随时换菜，挑战另行开始。",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 69. + i as f32 * 128.;
                title(c, y, a);
                line(c, y + 43., b);
                line(c, y + 72., d);
            }
        } else {
            for (i, (a, b)) in [
                ("切配板", "切片慢三刀，切丝快四刀，切丁分两组。"),
                ("煎盘或串架", "在金区按翻面键，练习与实做共计三组。"),
                ("煮锅或烤炉", "按工序开火、转火和取出。"),
                ("厨台或揉面板", "按指定位置摆放，按住蓄力后松开。"),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 70. + i as f32 * 109.;
                title(c, y, a);
                line(c, y + 41., b);
            }
            line(c, 527., "金色为完美，蓝色为命中。三次完美后可简化。");
        }
        return;
    }
    let records = ch == Chapter::Records;
    let entries = if records { vec![] } else { basics(ch, filter) };
    let n = if records {
        Recipe::ALL.len()
    } else {
        entries.len()
    };
    let page = reference_page(p, n);
    let first = page * RECIPES_PER_PAGE;
    let end = (first + RECIPES_PER_PAGE).min(n);
    let selected = if (first..end).contains(&p.entry) {
        p.entry
    } else {
        first
    };
    let product = |i: usize| {
        if records {
            Recipe::ALL[i].definition().product
        } else {
            entries[i].product()
        }
    };
    let entry_label = |i: usize| {
        if records {
            return name(product(i));
        }
        use kitchen::PrepRecipe::*;
        match entries[i] {
            FullyRisen => "充分发面团 · 续发",
            NaturallyRisen => "充分发面团 · 自然",
            FirstStarter => "酵种 · 初制",
            RenewStarter => "酵种 · 续养",
            BurgerSauce => "汉堡酱 · 清香米醋",
            BurgerSauceAged => "汉堡酱 · 醇厚米醋",
            ChickenJelly => "汤冻 · 鸡汤",
            BeefJelly => "汤冻 · 牛肉汤",
            PorkJelly => "汤冻 · 猪肉汤",
            MuttonJelly => "汤冻 · 羊肉汤",
            SoupJelly => "汤冻 · 肉汤",
            _ => name(product(i)),
        }
    };
    for (j, i) in (first..end).enumerate() {
        let y = 103. + j as f32 * 31.;
        if i == selected {
            fill(c, l.recipe(j), SELECTED);
        }
        icon(c, l.rect(174., y, 27., 27.), product(i));
        caption(
            c,
            l.rect(207., y, 175., 27.),
            entry_label(i),
            if i == selected { WHITE } else { INK },
            1.03,
            false,
        );
    }
    if !records {
        l.button(
            c,
            l.rect(171., 519., 221., 26.),
            if filter.is_empty() {
                "搜索材料、操作或厨具"
            } else {
                filter
            },
            search,
        );
    }
    if page > 0 {
        l.button(c, l.rect(171., 552., 34., 24.), "‹", false);
    }
    if end < n {
        l.button(c, l.rect(359., 552., 34., 24.), "›", false);
    }
    caption(
        c,
        l.rect(211., 552., 139., 24.),
        &format!("{} / {}", page + 1, n.div_ceil(RECIPES_PER_PAGE).max(1)),
        INK,
        1.,
        true,
    );
    if n == 0 {
        title(c, 92., "未找到相符的条目");
        return;
    }
    title(c, 75., entry_label(selected));
    if records {
        let rec = progress.dish(Recipe::ALL[selected]);
        line(
            c,
            155.,
            &format!("已做 {} 份     享用 {} 份", rec.cooked, rec.eaten),
        );
        line(
            c,
            205.,
            &rec.best_perfect_ms.map_or_else(
                || "尚无完美记录".into(),
                |t| format!("个人完美最佳   {:.2} 秒", t as f32 / 1000.),
            ),
        );
        return;
    }
    let r = entries[selected];
    icon(c, l.rect(442., 133., 39., 39.), r.fixture().item());
    caption(
        c,
        l.rect(491., 138., 352., 29.),
        r.fixture().label(),
        INK,
        1.18,
        false,
    );
    if let Some(t) = r.skill().filter(|t| !progress.mastered(*t)) {
        line(c, 207., &format!("先在练习页学会「{}」", t.label()));
        return;
    }
    let mut hint = None;
    if r.is_continuation() {
        line(
            c,
            201.,
            if r == kitchen::PrepRecipe::FullyRisen {
                "半发面团完成后，留在容器内继续发酵。"
            } else {
                "清香米醋完成后，留在桶内继续酿造。"
            },
        );
    } else {
        for (j, (item, num)) in r
            .ingredients()
            .chain(r.tools().iter().map(|&v| (v, 1)))
            .enumerate()
        {
            let y = 195. + j as f32 * 42.;
            if l.over(l.rect(440., y, 404., 34.)) {
                fill(c, l.rect(440., y, 404., 34.), HIGHLIGHT);
                hint = sources::source(item, None);
            }
            icon(c, l.rect(444., y, 32., 32.), item);
            let tag = if r.tools().contains(&item) {
                "   工具"
            } else if r.measured(item) {
                " 小份"
            } else {
                ""
            };
            caption(
                c,
                l.rect(487., y, 337., 33.),
                &format!("{}  × {num}{tag}", name(item)),
                INK,
                1.1,
                false,
            );
        }
    }
    fill(c, l.rect(440., 469., 410., 1.), RULE);
    line(
        c,
        488.,
        &format!(
            "{}     约 {} 秒{}",
            r.operation().label(),
            r.ticks() / 20,
            if r.needs_fire() { "     需燃料" } else { "" }
        ),
    );
    if let Some(text) = hint {
        line(c, 531., &text);
    } else if r.needs_fire() {
        line(c, 531., "原木 150 秒 · 木炭 300 秒 · 换菜沿用余火");
    } else if ch == Chapter::Brewing {
        line(c, 531., "实际时间随温度变化。");
    }
}
pub(super) fn draw_book(
    l: &Layout,
    c: &mut Canvas,
    panel: Panel,
    filter: &str,
    search_active: bool,
    game: &Game,
) {
    let page = book_start(panel, filter);
    let matches = matching(panel.chapter, filter).count();
    let pages = matches.div_ceil(RECIPES_PER_PAGE).max(1);
    let def = definition_of(panel.recipe, panel.prepared);
    let normal = panel.recipe.definition();
    let stats = game.survival().map(|p| p.chef_progress());
    let record = stats
        .as_ref()
        .map(|p| p.dish(panel.recipe))
        .unwrap_or_default();
    // Two sheets on a stitched binding. Keep the outside transparent, like the inventory.
    l.panel(c, l.rect(140., 35., 758., 577.), [0.159, 0.093, 0.048, 1.]);
    for (x, w, paper) in [(147., 259., PAPER), (409., 482., SHEET)] {
        fill(c, l.rect(x, 42., w, 563.), RULE);
        fill(c, l.rect(x, 42., w, 558.), HIGHLIGHT);
        fill(c, l.rect(x + 2., 44., w - 4., 554.), paper);
    }
    fill(c, l.rect(402., 47., 12., 548.), [0.29, 0.205, 0.119, 0.22]);
    for i in 0..5 {
        let y = 102. + i as f32 * 108.;
        fill(c, l.rect(398., y, 20., 6.), WARM);
        fill(c, l.rect(398., y + 1., 20., 2.), RULE);
    }
    for (i, ch) in Chapter::ALL.into_iter().enumerate() {
        l.button(c, tab(l, i), ch.title(), panel.chapter == ch);
    }
    icon(c, l.rect(168., 56., 32., 32.), Item::KitchenCookbook);
    if !panel.chapter.dishes() {
        return reference(l, c, panel, filter, search_active, game);
    }
    caption(c, l.rect(208., 54., 127., 36.), "食谱", WARM, 1.49, false);
    caption(
        c,
        l.rect(318., 59., 73., 26.),
        &format!("{matches} 道"),
        WARM,
        1.,
        true,
    );
    fill(c, l.rect(169., 95., 224., 1.), RULE);
    l.button(c, l.rect(847., 55., 26., 24.), "×", false);
    for (i, recipe) in matching(panel.chapter, filter)
        .skip(page * RECIPES_PER_PAGE)
        .take(RECIPES_PER_PAGE)
        .enumerate()
    {
        let row = l.recipe(i);
        let selected = recipe == panel.recipe;
        if selected {
            fill(c, row, SELECTED);
        }
        let y = 103. + i as f32 * 31.;
        let ink = if selected { WHITE } else { INK };
        let item = recipe.definition().product;
        icon(c, l.rect(177., y + 2., 24., 24.), item);
        caption(c, l.rect(210., y, 125., 28.), name(item), ink, 1.03, false);
        let mark = if recipe.definition().perfect_ms.is_some() {
            "名菜"
        } else {
            "日常"
        };
        caption(
            c,
            l.rect(335., y, 47., 28.),
            mark,
            if selected { WHITE } else { WARM },
            0.91,
            true,
        );
    }
    if matches == 0 {
        caption(
            c,
            l.rect(172., 115., 209., 28.),
            "没有找到相符的菜品",
            WARM,
            1.,
            false,
        );
    }
    l.button(
        c,
        l.rect(171., 519., 221., 26.),
        if filter.is_empty() {
            "搜索菜名、材料或厨具"
        } else {
            filter
        },
        search_active,
    );
    if page > 0 {
        l.button(c, l.rect(171., 552., 34., 24.), "‹", false);
    }
    if page + 1 < pages {
        l.button(c, l.rect(359., 552., 34., 24.), "›", false);
    }
    caption(
        c,
        l.rect(255., 552., 90., 24.),
        &format!("{} / {pages}", page + 1),
        WARM,
        1.,
        false,
    );

    icon(c, l.rect(429., 64., 53., 53.), def.product);
    caption(
        c,
        l.rect(491., 62., 262., 29.),
        name(def.product),
        INK,
        1.54,
        false,
    );
    let kind = if normal.perfect_ms.is_some() {
        "名菜"
    } else {
        "日常"
    };
    let status = if record.first_perfect {
        "已完美"
    } else if record.cooked > 0 {
        "已做过"
    } else {
        "未制作"
    };
    caption(
        c,
        l.rect(491., 94., 320., 20.),
        &format!("{kind}   /   {status}"),
        GREEN,
        1.,
        false,
    );
    for y in [130., 373., 496.] {
        fill(c, l.rect(432., y, 434., 1.), RULE);
    }
    caption(
        c,
        l.rect(434., 138., 222., 27.),
        "所需材料",
        WARM,
        1.15,
        false,
    );
    let source = ingredients(l, c, panel, def, true);
    if source.is_some() {
        caption(
            c,
            l.rect(551., 140., 122., 22.),
            "材料来源",
            GREEN,
            0.94,
            true,
        );
    }
    fill(c, l.rect(686., 146., 1., 208.), RULE);
    caption(
        c,
        l.rect(700., 138., 163., 27.),
        "工序记录",
        WARM,
        1.15,
        false,
    );
    let dy = (190. / def.lanes.len().max(1) as f32).min(44.);
    for (i, lane) in def.lanes.iter().enumerate() {
        let y = 170. + i as f32 * dy;
        let r = note_row(l, def, i, true);
        let checked = stats.is_some_and(|s| s.marked(panel.recipe, panel.prepared, i));
        if l.over(r) {
            fill(c, r, HIGHLIGHT);
        }
        check(c, l, 700., y + 2., checked, false);
        caption(
            c,
            l.rect(718., y, 144., 17.),
            &lane_label(def, i),
            GREEN,
            0.94,
            false,
        );
        caption(
            c,
            l.rect(700., y + 17., 168., 21.),
            lane.title,
            INK,
            1.,
            false,
        );
    }
    caption(
        c,
        l.rect(434., 380., 180., 26.),
        "厨具与盛器",
        WARM,
        1.12,
        false,
    );
    let mut seen = Vec::new();
    for lane in def.lanes {
        if seen.contains(&lane.site) {
            continue;
        }
        seen.push(lane.site);
        let i = seen.len() - 1;
        let x = 433. + (i % 3) as f32 * 146.;
        let y = 409. + (i / 3) as f32 * 29.;
        icon(c, l.rect(x, y, 25., 25.), lane.site.item());
        let title = site_name(lane.site);
        let title = if lane.site == Worksite::Stew
            && def.lanes.iter().filter(|v| v.site == lane.site).count() > 1
        {
            "装锅厨房灶 · 挑战×2"
        } else {
            title
        };
        caption(c, l.rect(x + 29., y, 116., 25.), title, INK, 1., false);
    }
    let i = seen.len();
    let (x, y) = (433. + (i % 3) as f32 * 146., 409. + (i / 3) as f32 * 29.);
    if let Some(v) = def.vessel {
        icon(c, l.rect(x, y, 25., 25.), v);
        caption(
            c,
            l.rect(x + 29., y, 116., 25.),
            &format!("{} ×{}", name(v), panel.portions),
            INK,
            1.,
            false,
        );
    } else if panel.prepared {
        caption(c, l.rect(x, y, 135., 25.), "沿用原鸡盘", INK, 1., false);
    }
    if let Some(text) = source {
        fill(c, l.rect(432., 464., 435., 28.), HIGHLIGHT);
        caption(c, l.rect(438., 466., 421., 24.), &text, GREEN, 1., false);
    } else if !def.techniques.is_empty() {
        let skills = def
            .techniques
            .iter()
            .map(|t| t.label())
            .collect::<Vec<_>>()
            .join("、");
        caption(
            c,
            l.rect(434., 466., 425., 24.),
            &match panel.recipe.product_line() {
                Some(Item::Tofu) => format!("技法　{skills}　·　豆腐制作"),
                Some(Item::HandmadeNoodles) => format!("技法　{skills}　·　手工面"),
                _ => format!("技法　{skills}"),
            },
            GREEN,
            1.,
            false,
        );
    }
    if panel.recipe.routine_variant().is_some() {
        l.button(
            c,
            l.rect(434., 512., 110., 25.),
            if panel.prepared {
                "改为现做"
            } else {
                if panel.recipe == Recipe::BeefCurryRice {
                    "用炖肉和饭"
                } else {
                    "用白切鸡"
                }
            },
            panel.prepared,
        );
    }
    l.button(c, l.rect(616., 512., 25., 25.), "−", false);
    caption(
        c,
        l.rect(649., 512., 48., 25.),
        &format!("{} 份", panel.portions),
        INK,
        1.,
        false,
    );
    l.button(c, l.rect(699., 512., 25., 25.), "+", false);
    l.button(c, l.rect(733., 549., 129., 29.), "送到厨台", true);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_click_targets_follow_the_visible_ingredient_rows() {
        for size in [(960, 540), (1280, 720), (1920, 1080)] {
            let mut l = Layout::kitchen(size, true);
            let mut panel = Panel::new(engine_core::BlockPosition([0; 3]), None);
            panel.book = true;
            for recipe in kitchen::advanced() {
                panel.recipe = recipe;
                let def = recipe.definition();
                for i in 0..def.needs.len() {
                    panel.ingredient_scroll = i.saturating_sub(INGREDIENT_WINDOW - 1);
                    let (x, y, w, pitch, start) = ingredient_layout(panel, def, true);
                    let r = l.rect(x, y + (i - start) as f32 * pitch, w, pitch);
                    l.cursor = Some(PhysicalPosition::new(
                        f64::from(r[0] + r[2] / 2.),
                        f64::from(r[1] + r[3] / 2.),
                    ));
                    assert_eq!(
                        ingredient_at(&l, panel, def, |r| l.over(r)),
                        Some(i),
                        "{size:?} {recipe:?}"
                    );
                }
            }
        }
    }
    #[test]
    fn cooling_stays_in_basics_even_when_it_shares_a_shelf_with_cheese() {
        let entries = basics(Chapter::Basics, "汤冻");
        assert_eq!(entries.len(), 5);
        assert!(
            entries
                .iter()
                .all(|r| r.fixture() == kitchen::Fixture::AgingRack)
        );
        assert!(basics(Chapter::Brewing, "汤冻").is_empty());
        assert!(basics(Chapter::Brewing, "熟成架").contains(&kitchen::PrepRecipe::Aging));
    }
    #[test]
    fn labels_follow_the_actual_recipe_variant() {
        for &r in Recipe::ALL {
            for d in [Some(r.definition()), r.routine_variant()]
                .into_iter()
                .flatten()
            {
                assert!(d.lanes.iter().all(|lane| !lane.title.is_empty()));
                assert!(d.needs.iter().all(|v| !v.options.is_empty()));
            }
        }
        let d = Recipe::HainanChickenRice.definition();
        assert_eq!(lane_label(d, 0), "装锅厨房灶");
        assert_eq!(lane_label(d, 1), "装锅厨房灶");
        assert_eq!(
            lane_label(Recipe::HainanChickenRice.routine_variant().unwrap(), 0),
            "装锅厨房灶"
        );
    }
}
