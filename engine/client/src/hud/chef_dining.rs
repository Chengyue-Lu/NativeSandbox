//! The table stores a meal OR four reusable miniatures. Reuse the kitchen
//! screen chrome but never open the cooking inventory or send a settle action.
use super::*;
use kitchen::DiningAction as D;

fn slot(l: &Layout, i: usize) -> Rect {
    l.rect(
        225. + (i % 2) as f32 * 100.,
        186. + (i / 2) as f32 * 79.,
        91.,
        71.,
    )
}
fn model(l: &Layout, i: usize) -> Rect {
    l.rect(
        504. + (i % 5) as f32 * 61.,
        193. + (i / 5) as f32 * 56.,
        53.,
        51.,
    )
}
fn control(l: &Layout, i: usize) -> Rect {
    l.rect(505. + i as f32 * 102., 133., 98., 31.)
}
fn tabs(l: &Layout, i: usize) -> Rect {
    l.rect(505. + i as f32 * 102., 437., 96., 27.)
}
fn models(game: &Game) -> Vec<Recipe> {
    kitchen::advanced()
        .filter(|&r| {
            game.survival()
                .is_some_and(|p| p.chef_progress().dish(r).first_perfect)
        })
        .collect()
}
fn note(l: &Layout, c: &mut Canvas, x: f32, y: f32, w: f32, val: &str) {
    book::caption(c, l.rect(x, y, w, 22.), val, INK, 1., false);
}
fn centered(c: &mut Canvas, rect: Rect, value: &str, ink: [f32; 4], weight: f32) {
    let old = c.scale;
    c.scale *= weight;
    c.aligned_label(rect, value, true, ink);
    c.scale = old;
}
fn menu_rows(stats: &kitchen::TableSummary) -> &[kitchen::MenuEntry] {
    if stats.missing.is_empty() {
        &stats.dishes
    } else {
        &stats.missing
    }
}
pub(super) fn draw(l: &Layout, c: &mut Canvas, p: Panel, g: &Game, notice: Option<&str>) {
    let Some(mode) = g.survival() else {
        return;
    };
    let t = p.anchor;
    let stats = mode.table_summary(g.world(), t);
    let dish = mode.table_food_at(t);
    let slots = mode.table_models(t);
    let list = models(g);
    case::dining_frame(l, c, [186., 77., 270., 425.], "餐桌");
    case::dining_frame(
        l,
        c,
        [478., 77., 371., 425.],
        if p.drawer_page == 0 {
            "名菜陈列"
        } else {
            "宴席菜单"
        },
    );
    l.button(c, l.rect(803., 91., 27., 23.), "×", false);
    l.button(c, control(l, 0), "展品", p.drawer_page == 0);
    l.button(c, control(l, 1), "宴席", p.drawer_page == 1);
    l.button(c, control(l, 2), "记下这桌", false);
    note(
        l,
        c,
        209.,
        132.,
        226.,
        &format!("连桌 {} 格   席位 {}/6", stats.cells, stats.courses.len()),
    );
    if let Some(food) = dish {
        case::big_icon(c, l.rect(277., 171., 84., 84.), food.item);
        let qty = if kitchen::specialty(food.item) && !food.half_serving() {
            2
        } else {
            1
        };
        let q = food.kitchen_quality().map_or("", |q| q.label());
        centered(c, l.rect(202., 259., 236., 27.), name(food.item), INK, 1.22);
        let fresh = mode
            .food_freshness(food)
            .map_or(String::new(), |r| format!("鲜度 {}%", 100 - r.spoilage));
        centered(
            c,
            l.rect(202., 288., 236., 24.),
            &format!("{q}  {qty} 份  {fresh}"),
            INK,
            1.,
        );
        if let Some(b) = kitchen::Benefit::of(food.item) {
            centered(
                c,
                l.rect(202., 312., 236., 24.),
                &format!(
                    "{}  每份 {} 秒",
                    b.label(),
                    kitchen::Benefit::serving_duration(food, qty == 2, stats.feast()).div_ceil(20)
                ),
                INK,
                0.98,
            );
        }
        l.button(
            c,
            l.rect(208., 350., 107., 31.),
            "吃一份",
            mode.can_consume_stack(food),
        );
        l.button(c, l.rect(324., 350., 107., 31.), "取回", false);
    } else {
        for (i, r) in slots.iter().enumerate() {
            let rect = slot(l, i);
            l.button(c, rect, "", i == p.entry);
            if let Some(r) = r {
                let [x, y, w, h] = rect;
                case::big_icon(
                    c,
                    [x + w * 0.18, y + h * 0.07, w * 0.64, h * 0.84],
                    r.definition().product,
                );
            } else {
                centered(
                    c,
                    rect,
                    &format!("{}", i + 1),
                    if p.entry == i { WHITE } else { INK },
                    1.2,
                );
            }
        }
        l.button(c, l.rect(225., 352., 191., 30.), "收起当前展品", false);
    }
    note(
        l,
        c,
        209.,
        405.,
        225.,
        &format!(
            "名菜模型  {} / {}",
            stats.models.len(),
            kitchen::advanced().count()
        ),
    );
    note(
        l,
        c,
        209.,
        437.,
        225.,
        if stats.feast() {
            "盛宴 · 餐后效果延长"
        } else if dish.is_some() {
            "真菜可取回或享用"
        } else {
            "手持食物可摆到空桌"
        },
    );
    if p.drawer_page == 0 {
        let page = p.page.min(list.len().saturating_sub(1) / 20);
        for (i, &r) in list.iter().skip(page * 20).take(20).enumerate() {
            l.stack(
                c,
                model(l, i),
                Some(Stack::new(r.definition().product, 1)),
                slots[p.entry] == Some(r),
            );
        }
        let focused = list
            .iter()
            .skip(page * 20)
            .take(20)
            .enumerate()
            .find(|(i, _)| l.over(model(l, *i)))
            .map(|(_, r)| *r)
            .or(slots[p.entry]);
        let hint = if dish.is_some() {
            "先取回这道菜，再陈列模型"
        } else if list.is_empty() {
            "首次完美后可陈列对应名菜"
        } else {
            focused.map_or("选定展位，再选名菜", |r| {
                name(r.definition().product)
            })
        };
        note(l, c, 504., 411., 310., hint);
        if list.len() > 20 {
            l.button(c, tabs(l, 0), "上一页", false);
            l.button(c, tabs(l, 2), "下一页", false);
            note(l, c, 630., 440., 70., &format!("{} / 2", page + 1));
        }
    } else {
        let absent = kitchen::Course::ALL
            .into_iter()
            .filter(|c| !stats.courses.contains(c))
            .map(|c| c.label())
            .collect::<Vec<_>>();
        note(
            l,
            c,
            500.,
            171.,
            324.,
            &if absent.is_empty() {
                "六类菜已齐".to_owned()
            } else {
                format!("缺 {}", absent.join(" "))
            },
        );
        let rows = menu_rows(&stats);
        let page = p.page.min(rows.len().saturating_sub(1) / 6);
        let first = page * 6;
        note(
            l,
            c,
            500.,
            200.,
            323.,
            if rows.is_empty() {
                "摆好真菜后可记下桌位与份数"
            } else if mode.banquet_menu().is_empty() {
                "本桌菜品 · 份数与桌位"
            } else if stats.missing.is_empty() {
                "菜单已齐 · 本桌菜品"
            } else {
                "按上次菜单补菜"
            },
        );
        for (i, entry) in rows.iter().skip(first).take(6).enumerate() {
            let y = 229. + i as f32 * 32.;
            book::icon(c, l.rect(504., y, 26., 26.), entry.item);
            let [x, _, z] = entry.at.0;
            note(
                l,
                c,
                539.,
                y,
                276.,
                &format!("{}  ×{}    ({x}, {z})", name(entry.item), entry.portions),
            );
        }
        if rows.len() > 6 {
            l.button(c, tabs(l, 0), "上一页", false);
            l.button(c, tabs(l, 2), "下一页", false);
            note(
                l,
                c,
                626.,
                439.,
                76.,
                &format!("{} / {}", page + 1, rows.len().div_ceil(6)),
            );
        }
    }
    if let Some(msg) = notice {
        l.bevel(c, l.rect(195., 512., 646., 30.), INK, false);
        centered(c, l.rect(199., 516., 638., 22.), msg, WHITE, 1.);
    }
}
pub(super) fn click(l: &Layout, p: Panel, g: &Game, hit: impl Fn(Rect) -> bool) -> Option<Click> {
    let mode = g.survival()?;
    if hit(l.rect(803., 91., 27., 23.)) {
        return Some(Click::Close);
    }
    for i in 0..2 {
        if hit(control(l, i)) {
            return Some(Click::DiningTab(i));
        }
    }
    if hit(control(l, 2)) {
        return Some(Click::Dining(D::SaveMenu));
    }
    let food = mode.table_food_at(p.anchor).is_some();
    if food {
        if hit(l.rect(208., 350., 107., 31.)) {
            return Some(Click::Dining(D::Eat));
        }
        if hit(l.rect(324., 350., 107., 31.)) {
            return Some(Click::Dining(D::Take));
        }
    } else {
        for i in 0..4 {
            if hit(slot(l, i)) {
                return Some(Click::Entry(i));
            }
        }
        if hit(l.rect(225., 352., 191., 30.)) {
            return Some(Click::Dining(D::Clear(p.entry as u8)));
        }
    }
    let list = models(g);
    let pages = if p.drawer_page == 0 {
        list.len().div_ceil(20)
    } else {
        menu_rows(&mode.table_summary(g.world(), p.anchor))
            .len()
            .div_ceil(6)
    };
    if pages > 1 && hit(tabs(l, 0)) {
        return Some(Click::WorkPage(p.page.saturating_sub(1)));
    }
    if pages > 1 && hit(tabs(l, 2)) {
        return Some(Click::WorkPage((p.page + 1).min(pages - 1)));
    }
    if !food && p.drawer_page == 0 {
        for (i, &recipe) in list.iter().skip(p.page * 20).take(20).enumerate() {
            if hit(model(l, i)) {
                return Some(Click::Dining(D::Exhibit {
                    slot: p.entry as u8,
                    recipe,
                }));
            }
        }
    }
    None
}
