//! Station choices depend on the selected block and the food present. A note
//! can remain open on another page without changing any of these choices.
use super::book::{caption, icon};
use super::*;
use kitchen::{
    BoardSource, Fixture, Input, Output, PreparationState as State, Process, WorkAction as W,
};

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
        for &process in Process::ALL {
            let rule = process.rule();
            if rule.site.item() != site {
                continue;
            }
            if let Some(kind) = rule.site.fixture()
                && !connection.devices.iter().any(|dev| {
                    dev.fixture == kind
                        && dev.at == at
                        && (rule.site != kitchen::Worksite::Steam || dev.steamer)
                        && (rule.site != kitchen::Worksite::Pan
                            || dev.grill == Some(kitchen::GrillMount::Pan))
                })
            {
                continue;
            }
            let portions = rule.load_for(|state| {
                preps
                    .iter()
                    .any(|p| p.local && p.spoilage < 100 && p.state == state)
            });
            let visible = portions.iter().find_map(|&input| match input {
                Input::Stock(n) if n.measure == kitchen::Measure::Piece => staging
                    .iter()
                    .flatten()
                    .find(|s| n.options.contains(&s.item))
                    .map(|s| s.item),
                Input::Stock(_) => None,
                _ => preps
                    .iter()
                    .find(|s| s.local && input.accepts(s.state, s.item))
                    .map(|s| s.item),
            });
            let spice = player.chef_spice_rack(game.world(), panel.anchor);
            let available = visible.or_else(|| {
                portions
                    .iter()
                    .all(|i| matches!(i,Input::Stock(n) if n.measure==kitchen::Measure::Seasoning))
                    .then(|| {
                        spice?
                            .slots()
                            .iter()
                            .flatten()
                            .find(|s| rule.uses(s.item))
                            .map(|s| s.item)
                    })
                    .flatten()
            });
            if let Some(icon) = available {
                let missing = portions.iter().find(|&&input| match input {
                    Input::Stock(n) if n.optional => false,
                    Input::Stock(n) if n.measure == kitchen::Measure::Seasoning => !spice
                        .is_some_and(|s| {
                            s.slots()
                                .iter()
                                .flatten()
                                .any(|s| n.options.contains(&s.item))
                        }),
                    Input::Stock(n) => {
                        staging
                            .iter()
                            .flatten()
                            .filter(|s| n.options.contains(&s.item))
                            .map(|s| u32::from(s.count))
                            .sum::<u32>()
                            < u32::from(n.count)
                    }
                    _ => !preps
                        .iter()
                        .any(|s| s.local && s.spoilage < 100 && input.accepts(s.state, s.item)),
                });
                let label = if let Some(need) = missing {
                    format!("{} · 缺{}", rule.name, ingredient(*need))
                } else {
                    rule.name.to_owned()
                };
                rows.push((
                    label,
                    icon,
                    Click::Action(Action::Work {
                        at,
                        action: W::Load(process),
                    }),
                ));
            }
        }
        if site == Item::KitchenPrepBoard {
            for (slot, raw) in staging.iter().enumerate() {
                if let Some(s) = raw
                    && kitchen::can_cut_raw(s.item)
                {
                    rows.push((
                        format!("切配 · {}", name(s.item)),
                        s.item,
                        Click::Action(Action::Board {
                            at,
                            source: BoardSource::Drawer(slot),
                        }),
                    ));
                }
            }
            if preps
                .iter()
                .any(|v| v.local && v.state == State::PoachedChicken)
            {
                rows.push((
                    "熟鸡切件或拆丝".to_string(),
                    Item::ChickenLeg,
                    Click::Action(Action::Board {
                        at,
                        source: BoardSource::Chicken,
                    }),
                ));
            }
            if player
                .chef_spice_rack(game.world(), panel.anchor)
                .is_some_and(|rack| {
                    rack.slots()
                        .iter()
                        .flatten()
                        .any(|s| s.item == Item::Ginger)
                })
            {
                rows.push((
                    "取一份姜切丝".to_string(),
                    Item::Ginger,
                    Click::Action(Action::Board {
                        at,
                        source: BoardSource::Ginger,
                    }),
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

fn ingredient(input: Input) -> String {
    match input {
        Input::Stock(n) => format!("{} ×{}", name(n.options[0]), n.count),
        Input::Ready(state) => state.label().into(),
        Input::Cut(items, style) => format!("{}{}", name(items[0]), style.label()),
        Input::WrapMeat => "熟肉片或鸡丝".into(),
    }
}

pub(super) fn continuing(l: &Layout, i: usize) -> Rect {
    l.rect(
        315. + (i % 2) as f32 * 160.,
        300. - (i / 2) as f32 * 28.,
        155.,
        25.,
    )
}
pub(super) fn outlet(l: &Layout) -> Rect {
    l.rect(375., 329., 196., 30.)
}
pub(super) fn remove(l: &Layout) -> Rect {
    l.rect(575., 351., 59., 22.)
}
pub(super) fn station(
    l: &Layout,
    c: &mut Canvas,
    job: &kitchen::StationJob,
    controls: Bindings,
    tick: u64,
    confirm: bool,
) {
    let r = job.process().rule();
    let total = r.steps.len();
    let status = if job.paused() {
        "暂停".to_string()
    } else if job.ready() {
        "完成".into()
    } else {
        format!("{} / {}", job.index(), total)
    };
    caption(c, l.rect(502., 157., 132., 23.), &status, WHITE, 1., true);
    if let Some(stack) = job.serving() {
        case::served(l, c, stack.item);
        l.button(c, outlet(l), &format!("取走{}", name(stack.item)), true);
        return;
    }
    if job.ready() {
        let Output::Intermediate(state) = r.result else {
            return;
        };
        case::portion(l, c, job.items(), state.label());
        for (i, next) in job.continuations().enumerate() {
            l.button(
                c,
                continuing(l, i),
                &format!("原锅 · {}", next.rule().name),
                false,
            );
        }
        l.button(c, outlet(l), "收进暂存", true);
        l.button(
            c,
            remove(l),
            if confirm { "确认清理" } else { "清理" },
            false,
        );
        return;
    }
    let Some(p) = job.prompt(tick) else { return };
    let step = job.current().unwrap();
    if r.hot() {
        let heat = HeatView {
            lane: 0,
            active: job.items().to_vec(),
            available: vec![],
            required: vec![],
            waiting_for_load: false,
            blocked: false,
            heat: job.heat(),
        };
        case::hearth(l, c, r.site, &heat, tick);
        caption(c, l.rect(510., 195., 128., 24.), r.name, INK, 1.03, false);
        let label = match job.heat() {
            Some(Beat::HeatLow) => "小火",
            Some(Beat::HeatMedium) => "中火",
            Some(Beat::HeatHigh) => "大火",
            Some(Beat::Steam) => "蒸制中",
            Some(Beat::Bake) => "烘烤中",
            _ => "未点火",
        };
        caption(c, l.rect(510., 221., 128., 21.), label, INK, 1., false);
    } else {
        caption(c, l.rect(313., 190., 304., 23.), r.name, INK, 1.07, false);
        case::ingredients(l, c, job.items());
    }
    let wait = job.remaining_ms();
    let key = if r.hot() {
        heat_button(l)
    } else {
        station::key_area(l)
    };
    match p.beat {
        Beat::Arrange => case::platter(l, c),
        Beat::Press => l.button(c, key, "压制定形", true),
        Beat::Turn => l.button(
            c,
            key,
            &format!("翻面   {}", controls.caption(Control::ChefTurn)),
            true,
        ),
        b => l.button(
            c,
            key,
            if b == Beat::Take {
                "完成加工"
            } else {
                b.label()
            },
            wait == 0,
        ),
    }
    let ms = wait.max(job.heat_left_ms());
    if ms > 0 {
        station::clock(
            l,
            c,
            kitchen::Prompt {
                due_ms: Some(tick * 50 + u64::from(ms)),
                ..p
            },
            tick * 50,
            Some(step.wait_ms.max(job.process().total_heat_ms())),
        );
    } else if job.heat().is_none() && r.hot() {
        l.list(c, 314., 317., "点火需要原木或木炭 ×1");
    }
    let hint = if !step.inputs.is_empty() {
        step.inputs
            .iter()
            .filter(|v| !matches!(v,Input::Stock(n) if n.optional))
            .map(|&i| ingredient(i))
            .collect::<Vec<_>>()
            .join("、")
    } else if p.beat == Beat::Serve {
        match r.result {
            Output::Dish(recipe) => recipe
                .definition()
                .vessel
                .map_or(String::new(), |v| format!("盛器 · {}", name(v))),
            _ => String::new(),
        }
    } else if p.beat == Beat::Arrange {
        "选择摆放位置".into()
    } else {
        String::new()
    };
    caption(c, l.rect(314., 350., 239., 22.), &hint, INK, 1., false);
    l.button(
        c,
        remove(l),
        if confirm { "确认清理" } else { "清理" },
        false,
    );
}
