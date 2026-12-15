//! Station choices depend on the selected block and the food present. A note
//! can remain open on another page without changing any of these choices.
use super::book::{caption, icon};
use super::*;
use kitchen::Fixture;

const PER_PAGE: usize = 4;
pub(super) struct Choice {
    r: Rect,
    click: Click,
    title: String,
    item: Option<Item>,
}
pub(super) fn choices(
    l: &Layout,
    game: &Game,
    panel: Panel,
    at: BlockPosition,
    site: Item,
    staging: &[Option<Stack>],
) -> Vec<Choice> {
    let Some(player) = game.survival() else {
        return vec![];
    };
    let mut rows = Vec::new();
    if let Some(fixture) = Fixture::at(game.world(), at)
        && kitchen::PrepRecipe::for_station(fixture).next().is_some()
    {
        let title = if let Some(v) = player.chef_preparation(at) {
            format!("{}  {:.0}%", name(v.recipe.product()), v.progress * 100.)
        } else if fixture == Fixture::Rolling {
            "擀皮、切面与揉制".to_string()
        } else {
            format!("使用{}", fixture.label())
        };
        rows.push((
            title,
            site,
            Click::Device(PrepPanel {
                at,
                fixture,
                owner: Some(panel.anchor),
                selected: 0,
            }),
        ));
    }
    if player.chef_preparation(at).is_none()
        && player.rolling_board(at).is_none_or(|q| q.waiting == 0)
    {
        let preps = player.chef_preparations(game.world(), panel.anchor);
        let connection = player.chef_connection(game.world(), panel.anchor);
        for &r in Recipe::ALL {
            for (prepared, d) in [(false, Some(r.definition())), (true, r.routine_variant())] {
                let Some(d) = d else { continue };
                let Some(lane) = case::primary(&d, site) else {
                    continue;
                };
                if !d
                    .techniques
                    .iter()
                    .all(|&t| player.chef_progress().mastered(t))
                {
                    continue;
                }
                if !d.lanes.iter().all(|lane| {
                    let work = lane.site;
                    let Some(kind) = work.fixture() else {
                        return true;
                    };
                    let needed = d.lanes.iter().filter(|l| l.site == work).count();
                    connection
                        .devices
                        .iter()
                        .filter(|dev| {
                            dev.fixture == kind
                                && (work != kitchen::Worksite::Pan
                                    || dev.grill == Some(kitchen::GrillMount::Pan))
                                && (work != kitchen::Worksite::Steam || dev.steamer)
                        })
                        .count()
                        >= needed
                }) {
                    continue;
                }
                let prep = preps.iter().find(|v| {
                    v.local
                        && (lane.accepts_preparation(**v)
                            || lane.steps.iter().any(|s| s.output == Some(v.state)))
                });
                let items = lane.first_inputs(d);
                let raw = staging
                    .iter()
                    .flatten()
                    .find(|s| items.contains(&s.item))
                    .map(|s| s.item);
                let Some(input) = prep.map(|s| s.item).or(raw) else {
                    continue;
                };
                let action = if let Some(p) = prep {
                    format!("{} · {}", p.state.label(), name(d.product))
                } else {
                    lane.title.to_string()
                };
                let label = if prepared {
                    format!("{action} · 用现成菜")
                } else {
                    action
                };
                rows.push((
                    label,
                    input,
                    Click::Action(Action::PlaceIngredient {
                        recipe: r,
                        use_prepared: prepared,
                        portions: 1,
                        station: at,
                    }),
                ));
            }
        }
    }
    if site == Item::KitchenPrepBoard && player.chef_preparation(at).is_none() {
        for (slot, raw) in staging.iter().enumerate() {
            if let Some(s) = raw
                && kitchen::can_cut_raw(s.item)
            {
                rows.push((
                    format!("单独切配 · {}", name(s.item)),
                    s.item,
                    Click::Action(Action::FreeCut { at, slot }),
                ));
            }
        }
    }
    let last = rows.len().saturating_sub(1) / PER_PAGE;
    let page = panel.page.min(last);
    let mut visible: Vec<_> = rows
        .into_iter()
        .skip(page * PER_PAGE)
        .take(PER_PAGE)
        .enumerate()
        .map(|(i, (title, item, click))| Choice {
            r: l.rect(316., 192. + i as f32 * 37., 312., 34.),
            click,
            title,
            item: Some(item),
        })
        .collect();
    if page > 0 {
        visible.push(Choice {
            r: l.rect(315., 350., 58., 23.),
            click: Click::WorkPage(page - 1),
            title: "上一页".into(),
            item: None,
        });
    }
    if page < last {
        visible.push(Choice {
            r: l.rect(378., 350., 58., 23.),
            click: Click::WorkPage(page + 1),
            title: "下一页".into(),
            item: None,
        });
    }
    visible
}

pub(super) fn draw(
    l: &Layout,
    c: &mut Canvas,
    game: &Game,
    panel: Panel,
    at: BlockPosition,
    site: Item,
    staging: &[Option<Stack>],
) {
    let rows = choices(l, game, panel, at, site, staging);
    if rows.is_empty() {
        case::idle_bench(l, c, site);
        return;
    }
    for row in rows {
        if let Some(item) = row.item {
            let [x, y, w, h] = row.r;
            let active = l.over(row.r);
            l.bevel(c, row.r, if active { SELECTED } else { PAPER }, false);
            icon(c, [x + 4. * l.s, y + 2. * l.s, 30. * l.s, 30. * l.s], item);
            caption(
                c,
                [x + 41. * l.s, y, w - 46. * l.s, h],
                &row.title,
                if active { WHITE } else { INK },
                1.06,
                false,
            );
        } else {
            l.button(c, row.r, &row.title, false);
        }
    }
}
pub(super) fn hit(rows: Vec<Choice>, hit: impl Fn(Rect) -> bool) -> Option<Click> {
    rows.into_iter().find(|row| hit(row.r)).map(|row| row.click)
}
