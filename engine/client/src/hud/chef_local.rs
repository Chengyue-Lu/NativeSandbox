//! Station choices depend on the selected block and the food present. A note
//! can remain open on another page without changing any of these choices.
use super::book::{caption, icon};
use super::*;
use kitchen::{Fixture, Input, Output, Process, WorkAction as W, Worksite};

const PER_PAGE: usize = 4;
pub(super) struct Choice {
    pub(super) r: Rect,
    click: Click,
    pub(super) title: String,
    item: Option<Item>,
}
pub(super) fn product(l: &Layout) -> Rect {
    l.rect(390., 233., 45., 45.)
}
pub(super) fn knife_actions(l: &Layout, b: BoardView, at: BlockPosition) -> Vec<Choice> {
    let Some(stack) = b
        .piece
        .filter(|_| !b.ready && b.rhythm.is_none() && b.style.is_none())
    else {
        return Vec::new();
    };
    let slots = [kitchen::SlotView {
        stack,
        portion: None,
    }];
    kitchen::PrepRecipe::for_station(Fixture::Board)
        .filter(|r| r.matches(&slots))
        .enumerate()
        .map(|(i, r)| Choice {
            r: l.rect(309. + i as f32 * 82., 340., 78., 28.),
            title: r.operation().label().to_owned(),
            item: None,
            click: Click::Prep(at, kitchen::PrepAction::Operate(r.operation())),
        })
        .collect()
}
pub(super) fn choices(
    l: &Layout,
    game: &Game,
    panel: Panel,
    at: BlockPosition,
    site: Item,
) -> Vec<Choice> {
    let Some(player) = game.survival() else {
        return vec![];
    };
    use kitchen::{PrepAction as A, PrepRecipe as R};
    let mut rows = Vec::new();
    let fixture = Fixture::at(game.world(), at);
    let prep = |a| Click::Prep(at, a);
    let slots = player.chef_inputs(at);
    if let Some(batch) = player.chef_preparation(at) {
        if batch.ready {
            if matches!(batch.recipe, R::HalfRisen | R::LightVinegar)
                && batch
                    .output
                    .is_some_and(|s| s.item == batch.recipe.product())
            {
                rows.push((
                    if batch.recipe == R::HalfRisen {
                        "继续发酵"
                    } else {
                        "继续酿造"
                    }
                    .into(),
                    site,
                    prep(A::Continue),
                ));
            }
        } else {
            rows.push(("停止加工".into(), site, prep(A::Cancel)));
        }
    } else if let Some(f) = fixture {
        if f.has_firebox() && player.chef_preheat(at).is_none() {
            if player.chef_fire_ticks(at) > 0 {
                rows.push(("余火预热".into(), site, prep(A::Ignite)));
            } else if let Some(piece) = slots
                .iter()
                .find(|v| kitchen::kitchen_burn_ticks(v.stack.item).is_some())
            {
                rows.push(("点火".into(), piece.stack.item, prep(A::Ignite)));
            }
        }
        if f == Fixture::Rolling {
            let q = player.rolling_board(at);
            if q.is_none_or(|w| w.waiting == 0)
                && slots
                    .iter()
                    .any(|v| v.portion.is_none() && v.stack.item == Item::DirectDough)
            {
                rows.push(("擀皮".into(), site, prep(A::Roll { all: false })));
                if slots.len() > 1 {
                    rows.push(("全部擀皮".into(), site, prep(A::Roll { all: true })));
                }
            }
            if slots.len() == 1
                && slots.iter().any(|v| {
                    v.portion
                        .is_some_and(|part| part.state == kitchen::PreparationState::Sheet)
                })
                && q.is_none_or(|w| w.sheets == 0 && w.waiting == 0)
            {
                rows.push(("切面".into(), site, prep(A::CutNoodles)));
            }
            if q.is_some_and(|w| w.sheets > 0 && w.waiting == 0) {
                rows.push(("拿起面皮".into(), site, prep(A::TakeSheet)));
                if !panel.solo {
                    rows.push(("收入抽屉".into(), site, prep(A::StoreSheets)));
                }
                rows.push(("切面".into(), site, prep(A::CutNoodles)));
            }
        }
        if player.rolling_board(at).is_none_or(|w| w.waiting == 0) {
            for r in R::for_station(f).filter(|r| r.matches(&slots)) {
                if f == Fixture::Grill
                    && player
                        .chef_connection(game.world(), panel.anchor)
                        .devices
                        .iter()
                        .all(|d| d.at != at || d.grill != Some(kitchen::GrillMount::Pan))
                {
                    continue;
                }
                let op = r.operation();
                let title = op.label().to_owned();
                rows.push((title, site, prep(A::Operate(op))));
            }
        }
    }
    if player.chef_preparation(at).is_none()
        && player.rolling_board(at).is_none_or(|q| q.waiting == 0)
    {
        let slots = player.chef_inputs(at);
        let staging: Vec<_> = slots
            .iter()
            .filter_map(|v| v.portion.is_none().then_some(Some(v.stack)))
            .collect();
        let preps: Vec<_> = slots.iter().filter_map(|v| v.portion).collect();
        let chosen: Vec<_> = player
            .chef_spice_rack(game.world(), panel.anchor)
            .into_iter()
            .flat_map(|rack| {
                rack.slots()
                    .iter()
                    .enumerate()
                    .filter_map(move |(i, entry)| {
                        entry.filter(|s| {
                            player
                                .chef_room(panel.anchor)
                                .is_some_and(|r| r.chose_seasoning(at, rack.position, i, s.item))
                        })
                    })
            })
            .collect();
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
                        && rule.site.mount().is_none_or(|m| dev.grill == Some(m))
                })
            {
                continue;
            }
            let portions = rule.load_for(|state| {
                preps
                    .iter()
                    .any(|p| p.local && p.spoilage < 100 && p.state == state)
            });
            // A cup of water alone fits many recipes. Once an egg has
            // been placed, a chicken or a soup is no longer a possible load.
            if !matches_portions(&slots, &portions) {
                continue;
            }
            let visible = portions.iter().find_map(|&input| match input {
                Input::Stock(n) if n.measure == kitchen::Measure::Piece => staging
                    .iter()
                    .flatten()
                    .find(|s| n.accepts(**s))
                    .map(|s| s.item),
                Input::Stock(_) => None,
                _ => preps
                    .iter()
                    .find(|s| s.local && input.accepts_part(s.state, s.item, s.origin))
                    .map(|s| s.item),
            });
            let available = visible.or_else(|| {
                portions
                    .iter()
                    .all(|i| matches!(i,Input::Stock(n) if n.measure==kitchen::Measure::Seasoning))
                    .then(|| chosen.iter().find(|s| rule.uses(s.item)).map(|s| s.item))
                    .flatten()
            });
            if let Some(icon) = available {
                let missing = portions.iter().find(|&&input| match input {
                    Input::OptionalChili => false,
                    Input::Stock(n) if n.optional => false,
                    Input::Stock(n) if n.measure == kitchen::Measure::Seasoning => {
                        !chosen.iter().any(|s| n.options.contains(&s.item))
                    }
                    Input::Stock(n) => {
                        staging
                            .iter()
                            .flatten()
                            .filter(|s| n.accepts(**s))
                            .map(|s| u32::from(s.count))
                            .sum::<u32>()
                            < u32::from(n.count)
                    }
                    _ => !preps.iter().any(|s| {
                        s.local && s.spoilage < 100 && input.accepts_part(s.state, s.item, s.origin)
                    }),
                });
                if missing.is_some() {
                    continue;
                }
                let verb = match process {
                    Process::RollBun => "擀皮",
                    Process::PullNoodles => "拉面",
                    Process::SealBun => "收褶",
                    Process::SweetSour => "调糖醋汁",
                    Process::Dressing => "调葱油醋汁",
                    Process::Glaze => "翻煎",
                    Process::EggMeatCongee => "下肉片",
                    Process::FishPorridge => "生滚",
                    Process::Caramel => "熬糖",
                    Process::GlazePork => "化糖",
                    Process::HeatStock => "热牛汤",
                    Process::TofuBroth => "煮菇汤",
                    Process::Slurry => "调粉浆",
                    Process::FinishStew => "原汤收浓",
                    Process::RollPizza => "擀面饼",
                    Process::ThinSheet => "擀薄皮",
                    Process::LayerScallions => "抹葱油",
                    Process::SeasonBowl => "调碗底",
                    Process::HeatOil => "热油",
                    Process::MixFishGlaze => "调芡汁",
                    Process::ThreadMeat => "穿串",
                    Process::Crust => "压饼底",
                    Process::Mash => "捣泥",
                    Process::WhiskEgg => "打散",
                    Process::BeatEgg => "调蛋液",
                    _ => match rule.site {
                        Worksite::Skewers => "上架",
                        Worksite::Basin => "搅拌",
                        Worksite::Steam => "上屉",
                        Worksite::Stew => "入锅",
                        Worksite::Pan => "入盘",
                        Worksite::Oven => "入炉",
                        Worksite::Rolling => "包制",
                        _ => match rule.steps[0].beat {
                            Beat::Mix => "混合",
                            Beat::Serve => "合盘",
                            Beat::Press => "整形",
                            _ => "摆放",
                        },
                    },
                };
                let load = |action| Click::Action(Action::Work { at, action });
                if let Some(skill) = process.assistance(player.chef_progress()) {
                    let name = match skill {
                        Technique::Turning => "翻面",
                        Technique::Heat => "转火",
                        Technique::Assembly => "压制",
                        Technique::Cutting => unreachable!(),
                    };
                    rows.push((format!("熟练{name}"), icon, load(W::Load(process))));
                    rows.push((format!("手动{name}"), icon, load(W::LoadManual(process))));
                } else {
                    rows.push((verb.to_string(), icon, load(W::Load(process))));
                }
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
            r: l.choice(195. + i as f32 * 37., 32.),
            click,
            title,
            item: Some(item),
        })
        .collect();
    if page > 0 {
        visible.push(Choice {
            r: l.rect(531., 345., 51., 23.),
            click: Click::WorkPage(page - 1),
            title: "上一页".into(),
            item: None,
        });
    }
    if page < last {
        visible.push(Choice {
            r: l.rect(586., 345., 51., 23.),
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
) {
    let mount = game
        .survival()
        .and_then(|p| {
            p.chef_connection(game.world(), panel.anchor)
                .devices
                .into_iter()
                .find(|d| d.at == at)
        })
        .and_then(|d| d.grill);
    case::surface(l, c, Fixture::at(game.world(), at), mount);
    let rows = choices(l, game, panel, at, site);
    if let Some(p) = game.survival() {
        if let Some(b) = p.chef_preparation(at) {
            let r = product(l);
            l.bevel(c, r, SLOT_FILL, true);
            if let Some(stack) = b.output {
                c.stack_with_size(r, stack, super::super::ItemIconSize::GuiSlot, None);
            }
            let status = if b.ready {
                b.output
                    .map_or_else(String::new, |s| name(s.item).to_string())
            } else {
                format!(
                    "{}  {:.0}%",
                    b.recipe.operation().label(),
                    b.progress * 100.
                )
            };
            caption(c, l.rect(322., 342., 171., 28.), &status, INK, 1.1, true);
        } else if let Some(w) = p.rolling_board(at).filter(|w| w.waiting + w.sheets > 0) {
            caption(
                c,
                l.rect(305., 339., 184., 26.),
                &format!("待擀 {}    面皮 {}", w.waiting, w.sheets),
                INK,
                1.,
                true,
            );
        }
    }
    for row in rows {
        if let Some(item) = row.item {
            let [x, y, w, h] = row.r;
            let active = l.over(row.r);
            l.bevel(c, row.r, if active { SELECTED } else { PAPER }, false);
            icon(c, [x + 4. * l.s, y + 3. * l.s, 26. * l.s, 26. * l.s], item);
            caption(
                c,
                [x + 33. * l.s, y, w - 36. * l.s, h],
                &row.title,
                if active { WHITE } else { INK },
                1.,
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

fn matches_portions(slots: &[kitchen::SlotView], inputs: &[Input]) -> bool {
    slots.iter().all(|slot|{
        let item=slot.stack.item;
        if let Some(p)=slot.portion{return inputs.iter().any(|v|v.accepts_part(p.state,p.item,p.origin));}
        if item.is_raw_log()||item==Item::Charcoal||kitchen::vessel(item){return true;}
        let amount=slots.iter().filter(|v|v.portion.is_none()&&v.stack.item==item).count();
        inputs.iter().any(|v|matches!(v,Input::Stock(need) if need.measure==kitchen::Measure::Piece&&need.options.contains(&item)&&amount<=usize::from(need.count)))
    })
}

fn ingredient(input: Input) -> String {
    match input {
        Input::Stock(n) => format!(
            "{} ×{}",
            n.origin_label().unwrap_or(name(n.options[0])),
            n.count
        ),
        Input::Ready(state) => state.label().into(),
        Input::Cut(items, style) => format!("{}{}", name(items[0]), style.label()),
        Input::NoodleStrands => "面条".into(),
        Input::TomatoPieces => "番茄料".into(),
        Input::OptionalChili => "椒片（可省）".into(),
        Input::BeefSlices => "熟牛肉片".into(),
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
    progress: &kitchen::Progress,
    press: Option<(Instant, PhysicalPosition<f64>)>,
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
        format!("工序  {} / {}", job.index(), total)
    };
    caption(c, l.rect(482., 157., 125., 23.), &status, WHITE, 1., true);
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
        l.button(c, outlet(l), "拿起半成品", true);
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
        caption(c, l.choice(195., 24.), r.name, INK, 1.03, false);
        let label = match job.heat() {
            Some(Beat::HeatLow) => "小火",
            Some(Beat::HeatMedium) => "中火",
            Some(Beat::HeatHigh) => "大火",
            Some(Beat::Steam) => "蒸制中",
            Some(Beat::BakeLow) => "低档",
            Some(Beat::Bake) => "中档",
            Some(Beat::BakeHigh) => "高档",
            None if job.index() > 0 && r.site == Worksite::Oven => "静置中",
            _ => "未点火",
        };
        caption(c, l.choice(221., 21.), label, INK, 1., false);
    } else {
        caption(c, l.rect(313., 190., 304., 23.), r.name, INK, 1.07, false);
        case::ingredients(l, c, job.items());
    }
    if let Some(skill) = job.manual_skill() {
        let label = if job.assisted() {
            format!("{} · 熟练", skill.label())
        } else {
            format!("{}  {}/3", skill.label(), progress.proficiency(skill))
        };
        caption(c, l.rect(394., 157., 136., 23.), &label, WHITE, 1., false);
    }
    let wait = job.remaining_ms();
    let key = if r.hot() {
        heat_button(l)
    } else {
        station::key_area(l)
    };
    match p.beat {
        Beat::Arrange => {
            case::platter(l, c);
            if job.process() == Process::DecorateCake {
                case::fruit_targets(
                    l,
                    c,
                    if job.index() == 2 {
                        "放苹果"
                    } else {
                        "放草莓"
                    },
                );
            }
        }
        Beat::Press if !job.assisted() => station::pressure(
            l,
            c,
            press,
            match job.process() {
                Process::PullNoodles => "拉面",
                Process::RollBun => "擀皮",
                Process::SealBun => "收褶封口",
                _ => "压制定形",
            },
        ),
        _ if job.assisted() => l.button(
            c,
            key,
            match p.beat {
                Beat::Turn => "自动翻面",
                Beat::Press => "自动压制",
                _ => "自动转火",
            },
            false,
        ),
        Beat::Turn => l.button(
            c,
            key,
            &format!("翻面   {}", controls.caption(Control::ChefTurn)),
            true,
        ),
        b => l.button(
            c,
            key,
            match (job.process(), b) {
                (Process::RoastSkewers, Beat::Add) => "撒盐和孜然",
                (Process::RoastSkewers, Beat::Serve) => "取串装盘",
                (Process::Curry, Beat::Add) => "倒入粉浆",
                (Process::BakeCheese | Process::BakeCake, Beat::Take) if job.index() == 1 => {
                    "取盘静置"
                }
                (Process::BakeCheese, Beat::Serve) => "脱模装盘",
                (Process::GlazeFish, Beat::HeatLow) => "合汁转小火",
                (Process::Claypot, Beat::Add) => "铺火腿豆荚",
                (Process::Claypot, Beat::HeatLow) => "淋油转小火",
                (Process::GlazePork, Beat::Add) => "下肉裹糖",
                (Process::BraiseChicken, Beat::Add) => "下薯块菇片",
                (Process::BraiseBeef, Beat::Add) => "补番茄",
                (Process::SourFish, Beat::Add) => "下鱼片",
                (Process::EggMeatCongee, Beat::Add) if job.index() == 1 => "下肉片",
                (Process::EggMeatCongee, Beat::Add) => "下皮蛋",
                (Process::FryTofu, Beat::Add) => "加汁盖焖",
                (Process::SteamWhole | Process::SteamCustard, Beat::HeatHigh) => "烧水上汽",
                (Process::Caramel, Beat::Take) => "倒入烤盅",
                (Process::TofuBroth, Beat::Add) => "下菇片",
                (Process::TofuBroth, Beat::HeatLow) => "豆腐转小火",
                (Process::Congee, Beat::Add) => "下两种果干",
                (Process::Congee, Beat::Mix) => "搅糖",
                (Process::FryBun, Beat::Add) => "加水盖焖",
                (Process::FryBun, Beat::HeatMedium) if job.index() > 0 => "开盖收底",
                (Process::Glaze, Beat::Add) => "合汁收浓",
                (Process::TofuPlate, Beat::Add) => "浇汁",
                (_, Beat::Take) => "完成加工",
                _ => b.label(),
            },
            wait == 0,
        ),
    }
    if r.hot() {
        station::daily_heat(l, c, job);
    } else if wait > 0 {
        station::clock(
            l,
            c,
            p,
            tick * 50,
            Some(step.wait_ms.max(if job.assisted() || step.wait_ms == 0 {
                1300
            } else {
                0
            })),
        );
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
    } else {
        String::new()
    };
    let inset = if !step.inputs.is_empty() || p.beat == Beat::Serve {
        118.
    } else {
        0.
    };
    caption(
        c,
        l.rect(314. + inset, 350., 239. - inset, 22.),
        &hint,
        INK,
        0.94,
        false,
    );
    l.button(
        c,
        remove(l),
        if confirm { "确认清理" } else { "清理" },
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_water_does_not_suggest_poaching_chicken_after_loading_an_egg() {
        let slots = [Item::BoiledWaterCup, Item::Egg].map(|item| kitchen::SlotView {
            stack: Stack::new(item, 1),
            portion: None,
        });
        assert!(matches_portions(&slots, Process::BoilEgg.rule().load));
        assert!(!matches_portions(&slots, Process::Poach.rule().load));
        assert!(!matches_portions(&slots, Process::Beans.rule().load));
        assert!(matches_portions(&slots[..1], Process::Poach.rule().load));
    }
}
