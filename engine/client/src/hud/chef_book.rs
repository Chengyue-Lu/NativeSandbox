//! The portable cookbook and the live recipe slip read the same recipe lanes.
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

fn ingredients(l: &Layout, c: &mut Canvas, panel: Panel, def: Definition, book: bool) {
    let (x, y, w, pitch) = if book {
        (434., 170., 242., 24.)
    } else {
        (53., 196., 187., 22.)
    };
    let count = def.needs.len();
    let start = panel
        .ingredient_scroll
        .min(count.saturating_sub(INGREDIENT_WINDOW));
    for (i, need) in def
        .needs
        .iter()
        .skip(start)
        .take(INGREDIENT_WINDOW)
        .enumerate()
    {
        let top = y + pitch * i as f32;
        let r = l.rect(x, top, w, pitch);
        if book && i % 2 == 0 {
            fill(c, r, [0.70, 0.58, 0.39, 0.16]);
        }
        let label = if book {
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
}

pub(super) fn site_name(site: Worksite) -> &'static str {
    match site {
        Worksite::Board => "切配板",
        Worksite::Table => "厨台",
        Worksite::Rolling => "揉面板",
        Worksite::Stew => "炖煮灶",
        Worksite::Steam => "炖煮灶·蒸屉",
        Worksite::Pan => "煎烤灶·煎盘",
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
        let fuel = def
            .lanes
            .iter()
            .filter(|v| {
                matches!(
                    v.site,
                    Worksite::Stew | Worksite::Steam | Worksite::Pan | Worksite::Oven
                )
            })
            .count();
        let vessel = def
            .vessel
            .map(|v| format!("{} ×1", name(v)))
            .unwrap_or_default();
        if fuel == 0 {
            format!("一份 · {vessel}")
        } else {
            format!("{vessel}   燃料 ×{fuel}")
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

pub(super) fn draw_book(
    l: &Layout,
    c: &mut Canvas,
    panel: Panel,
    filter: &str,
    search_active: bool,
    game: &Game,
) {
    let page = book_start(panel, filter);
    let matches = matching(filter).count();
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
    icon(c, l.rect(168., 56., 32., 32.), Item::KitchenCookbook);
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
    for (i, recipe) in matching(filter)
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
    ingredients(l, c, panel, def, true);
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
            "炖煮灶 · 挑战×2"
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
    if !def.techniques.is_empty() {
        let skills = def
            .techniques
            .iter()
            .map(|t| t.label())
            .collect::<Vec<_>>()
            .join("、");
        caption(
            c,
            l.rect(434., 466., 425., 24.),
            &format!("技法　{skills}"),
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
                "用白切鸡"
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
        assert_eq!(lane_label(d, 0), "炖煮灶");
        assert_eq!(lane_label(d, 1), "炖煮灶");
        assert_eq!(
            lane_label(Recipe::HainanChickenRice.routine_variant().unwrap(), 0),
            "炖煮灶"
        );
    }
}
