use crate::{
    AIR, BlockState, CropKind, Game, RayHit,
    content::{self, HOPPER, Stack},
    crop_stage_for_block,
    wildlife::GatePenInspection,
};

pub enum InspectionKind {
    Block,
    Crop {
        kind: CropKind,
        stage: u8,
        wild: bool,
    },
    Bed,
    Kiln,
    Camp(&'static str),
    CharcoalPit,
}

pub enum InspectionDetail {
    Text(String),
    Ratio {
        label: &'static str,
        current: u32,
        maximum: u32,
    },
    Progress {
        label: Option<&'static str>,
        fraction: f32,
    },
    Duration {
        label: &'static str,
        seconds: u16,
    },
    Temperature(f32),
    Items {
        slots: Vec<Option<Stack>>,
        furnace_roles: bool,
    },
}

pub struct AnimalInspection {
    pub animal: crate::Animal,
    pub details: Vec<InspectionDetail>,
}

pub fn inspect_animal(game: &Game, expanded: bool) -> Option<AnimalInspection> {
    let animal = game.target_animal()?;
    let mut details = Vec::new();
    if expanded {
        let now = game.tick();
        if let Some(anchor) = animal.lead() {
            let label = match anchor {
                crate::LeadAnchor::Player => "绳子牵引中",
                crate::LeadAnchor::Fence(_) => "绳子已系在栅栏",
            };
            details.push(InspectionDetail::Text(label.into()));
        }
        if let Some((current, maximum)) = animal.growth_ticks() {
            details.push(InspectionDetail::Ratio {
                label: "成长",
                current: (100 * current / maximum) as u32,
                maximum: 100,
            });
        }
        if let Some(mode) = game.survival()
            && mode.crafting().is_stone_age()
            && let Some(family) = crate::FeedFamily::for_animal(animal.kind)
        {
            if !animal.domesticated {
                details.push(InspectionDetail::Text(
                    "可用饲料引诱，入圈后首次喂食可驯养".into(),
                ));
            } else {
                let at = animal.pen_cell_at(game.world(), now);
                let status = mode.husbandry_at(game.world(), at, now);
                let supply = match &status {
                    None => "等待闭合圈舍",
                    Some(pen) if !pen.water_ready => "缺水",
                    Some(pen) if !pen.supplied[family as usize] => "缺适用饲料",
                    Some(_) => "食水充足",
                };
                details.push(InspectionDetail::Text(supply.into()));
                if let Some(left) = mode.animal_pairing_left(animal.id) {
                    details.push(InspectionDetail::Duration {
                        label: "养育剩余",
                        seconds: left.div_ceil(20) as u16,
                    });
                    if status.as_ref().is_some_and(|pen| pen.waiting_for_space) {
                        details.push(InspectionDetail::Text("等待幼体落位".into()));
                    }
                } else if let Some(left) = animal.breeding_cooldown_ticks(now) {
                    details.push(InspectionDetail::Duration {
                        label: "繁殖冷却",
                        seconds: left.div_ceil(20) as u16,
                    });
                }
            }
        }
    }
    Some(AnimalInspection { animal, details })
}

pub struct BlockInspection {
    pub state: BlockState,
    pub kind: InspectionKind,
    pub details: Vec<InspectionDetail>,
}

impl BlockInspection {
    pub(crate) fn temperature(&mut self, celsius: f32) {
        self.details.push(InspectionDetail::Temperature(celsius));
    }

    pub(crate) fn text(&mut self, text: impl Into<String>) {
        self.details.push(InspectionDetail::Text(text.into()));
    }

    pub(crate) fn progress(&mut self, label: Option<&'static str>, fraction: Option<f32>) {
        if let Some(fraction) = fraction {
            self.details
                .push(InspectionDetail::Progress { label, fraction });
        }
    }

    pub(crate) fn items(
        &mut self,
        stacks: impl IntoIterator<Item = Option<Stack>>,
        furnace_roles: bool,
    ) {
        let slots = stacks
            .into_iter()
            .filter(|stack| furnace_roles || stack.is_some())
            .collect::<Vec<_>>();
        if !slots.is_empty() {
            self.details.push(InspectionDetail::Items {
                slots,
                furnace_roles,
            });
        }
    }
}

fn describe_gate(view: &mut BlockInspection, inspection: GatePenInspection, expanded: bool) {
    let plots = match inspection {
        GatePenInspection::Incomplete => return view.text("圈舍未围合"),
        GatePenInspection::Unloaded => return view.text("圈舍边界未加载"),
        GatePenInspection::Formed(plots) => plots,
    };
    let shared_gate = plots.len() > 1;
    for plot in plots {
        let area = if shared_gate {
            match plot.direction {
                [1, 0, 0] => "东侧",
                [-1, 0, 0] => "西侧",
                [0, 0, 1] => "南侧",
                _ => "北侧",
            }
        } else {
            ""
        };
        let state = if plot.closed {
            "圈舍已闭合"
        } else {
            "圈舍有门未关闭"
        };
        view.text(format!("{area}{state}"));
        let total: u32 = plot.animals.iter().map(|(_, count)| count.total()).sum();
        view.text(format!("圈内 {total} 只"));
        view.text(format!("水量 {} 点", plot.status.stock[0]));
        let mut food = Vec::new();
        for (index, label) in ["草料", "谷料", "杂饲"].into_iter().enumerate() {
            let points = plot.status.stock[index + 1];
            if points > 0 || plot.status.needs[index] > 0 {
                food.push(format!("{label} {points} 点"));
            }
        }
        view.text(if food.is_empty() {
            "食料 0 点".into()
        } else {
            food.join("  ")
        });
        if !expanded {
            continue;
        }

        for (kind, count) in plot.animals {
            if count.total() == 0 {
                continue;
            }
            let mut row = format!("{} {} 只", kind.chinese_name(), count.total());
            for (label, number) in [
                ("野生", count.wild),
                ("幼体", count.young),
                ("成体", count.adult),
                ("养育中", count.raising),
                ("繁殖冷却", count.cooldown),
            ] {
                if number > 0 {
                    row.push_str(&format!("  {label} {number}"));
                }
            }
            view.text(row);
        }
        if !plot.closed {
            view.text("关门后恢复圈舍供给和繁殖");
        } else if !plot.status.water_ready {
            view.text("圈舍缺水，养育和成长暂停");
        } else {
            for family in crate::FeedFamily::ALL {
                let index = family as usize;
                if plot.status.needs[index] != 0 && !plot.status.supplied[index] {
                    view.text(format!("缺少{}", family.label()));
                }
            }
        }
    }
}

pub fn inspect_block(game: &Game, hit: RayHit, expanded: bool) -> Option<BlockInspection> {
    let at = hit.block;
    let state = game.world().block(at)?;
    if state == AIR {
        return None;
    }
    let mode = game.survival();
    let crop = crop_stage_for_block(state);
    let large_kiln = content::large_kiln_core(state).is_some();
    let is_kiln = large_kiln || content::kiln_core(state).is_some();
    let kiln = mode
        .filter(|_| is_kiln)
        .and_then(|mode| mode.kiln_at(at, game.world()));
    let camp = mode.and_then(|mode| mode.campfire(at));
    let kind = if is_kiln {
        InspectionKind::Kiln
    } else if let Some(camp) = &camp {
        InspectionKind::Camp(camp.title)
    } else if let Some((kind, stage)) = crop {
        InspectionKind::Crop {
            kind,
            stage: mode.and_then(|mode| mode.crop_stage(at)).unwrap_or(stage),
            wild: crate::is_wild_crop(state),
        }
    } else if content::straw_bed(state).is_some() {
        InspectionKind::Bed
    } else if content::is_charcoal_pit(state) {
        InspectionKind::CharcoalPit
    } else {
        InspectionKind::Block
    };
    let mut view = BlockInspection {
        state,
        kind,
        details: Vec::new(),
    };
    let axle = crate::farmstead::transmission::part(state);
    let load = if axle
        || content::is_advanced_workbench(state)
        || content::is_water_mill(state)
        || content::is_water_thresher(state)
        || content::is_seed_winnower(state)
        || crate::farmstead::mixing::mixer_facing(state).is_some()
        || crate::large_kiln::bellows_facing(state).is_some()
    {
        Some(at)
    } else {
        crate::farmstead::timber::controller_at(game.world(), at)
    };
    if let (Some(load), Some(mode)) = (load, mode) {
        use crate::farmstead::{Drive, RATED_WHEEL_FLOW};
        let (drive, r) = mode.drive_status(game.world(), load);
        match drive {
            Drive::NoAxle => view.text("未接动力 · 需传动轴"),
            Drive::NoWheel => view.text("传动轴已接 · 未接水轮"),
            Drive::Misaligned => view.text("传动轴方向不符"),
            Drive::Incomplete => view.text("传动结构不完整"),
            Drive::Disconnected => view.text("离合器已断开"),
            Drive::Waiting(n) if content::is_advanced_workbench(state) => {
                view.text(format!("手工速度 · 助力还差 {n} 点"))
            }
            Drive::Waiting(n) => view.text(format!("等待动力 · 还差 {n} 点")),
            Drive::Lifting => view.text("提水斗占用动力"),
            Drive::Stopped(3) => view.text("已连接 · 水流方向不一致"),
            Drive::Stopped(wet) => view.text(format!("已连接 · 底排流水 {wet}/3")),
            Drive::Powered(rate) => {
                let percent = u32::from(rate) * 100 / u32::from(RATED_WHEEL_FLOW);
                if content::is_advanced_workbench(state) {
                    let active = mode.workbench(load).filter(|job| job.remaining > 0);
                    if active.is_some_and(|job| !job.accepts_assistance()) {
                        view.text("动力已接通 · 本工单不受助力");
                    } else {
                        let label = if active.is_some() {
                            "木作助力中"
                        } else {
                            "木作可助力"
                        };
                        view.text(format!(
                            "动力已接通 · {label} ×{:.2}",
                            1.0 + f32::from(rate) / f32::from(RATED_WHEEL_FLOW)
                        ));
                    }
                } else {
                    view.text(format!("动力已接通 · {percent}%"));
                }
            }
        }
        if (axle || expanded) && r.count != 0 {
            view.text(format!(
                "负载 {} / {} · 损耗 {} · 长度 {}/20",
                r.load, r.supply, r.loss, r.count
            ));
            if expanded {
                view.text(format!("水轮 {}/2", r.wheels));
                if !axle {
                    view.text(format!(
                        "本机需要 {} 点",
                        crate::farmstead::transmission::cost(
                            game.world().block(load).unwrap_or(state)
                        )
                    ));
                }
            }
        }
    }
    if let Some(oven) = mode.and_then(|mode| mode.oven_at(at, game.world())) {
        if expanded {
            oven.describe(&mut view);
        } else {
            view.text(oven.status);
        }
    }
    if let Some((fuel, left)) = mode.and_then(|mode| mode.heater_status(at, game.tick())) {
        view.text(if left != 0 {
            "暖炉燃烧中"
        } else {
            "装木炭后点火"
        });
        if expanded {
            view.details.push(InspectionDetail::Ratio {
                label: "储炭",
                current: u32::from(fuel),
                maximum: u32::from(crate::farmstead::heat::FUEL_CAPACITY),
            });
            if left != 0 {
                view.details.push(InspectionDetail::Duration {
                    label: "本份炭余时",
                    seconds: left.div_ceil(20) as u16,
                });
            }
        }
    }
    if expanded
        && mode.is_some_and(|mode| mode.crop_has_field_heat(at))
        && crate::crop::is_cultivated_crop(state)
        && crate::Season::at(game.tick()) == crate::Season::Winter
    {
        view.text("暖炉抵消寒季生长减速");
    }
    if crate::farmstead::dam::is_gate(state) {
        if let Some(r) = mode.and_then(|m| m.dam_reading(at)) {
            view.text(if let Some(issue) = r.issue {
                match issue {
                    "迎水面积不足" => format!("迎水面积 {}/9", r.wetted),
                    "连续水深不足" => format!("连续水深 {}/2", r.depth),
                    _ => issue.into(),
                }
            } else {
                format!("供水 {}/{}  {}P", r.delivered, r.supply, r.pressure)
            });
            if expanded {
                view.text(format!(
                    "两面 {} / {}　有效深度 {}",
                    r.faces[0], r.faces[1], r.depth
                ));
            }
        } else {
            view.text("正在检查河道截面");
        }
    } else if let Some(flow) = mode.and_then(|m| m.pipe_flow(at)) {
        let label = if !flow.reachable && flow.shortage == 0 {
            "无有效来水".into()
        } else if !flow.reachable {
            format!("水压不足  差 {}P", flow.shortage)
        } else if flow.received < flow.requested {
            format!(
                "水量不足 {}/{}  {}P",
                flow.received, flow.requested, flow.pressure
            )
        } else {
            format!(
                "流量 {}/{}  {}P",
                flow.received, flow.capacity, flow.pressure
            )
        };
        view.text(label);
        if expanded {
            view.text(format!("请求 {}  路径 {} 格", flow.requested, flow.length));
        }
    }
    if matches!(state,content::DAM_OUTLET..=content::WOODEN_WATER_MERGER_WEST|content::WOODEN_WATER_PIPE..=content::WOODEN_WATER_PIPE_Y|content::WIDE_WATER_PIPE..=content::WOODEN_WATER_JUNCTION_WEST)
        && mode.is_some_and(|m| m.pipe_flow(at).is_none())
    {
        view.text("未接通水源");
    }
    if crate::cellar::is_shelf(state) {
        view.text(game.world().cellar_survey(at).label());
        if expanded {
            view.text("右键打开窖架");
        }
    }
    if state == content::DRYING_RACK {
        let seed = mode.map(|mode| mode.seed()).unwrap_or(1122);
        let (_, humidity) = crate::environment::air_conditions(seed, game.tick(), at, false);
        let rained_on = crate::Weather::at(seed, game.tick()).kind == crate::WeatherKind::Overcast
            && crate::environment::rain_reaches(game.world(), seed, game.tick(), at);
        view.text(format!("空气湿度  {}", humidity.label()));
        if let Some(batch) = mode.and_then(|mode| mode.drying_at(at)) {
            if batch.ready {
                view.text("晾晒完成");
            } else if rained_on {
                view.text("淋雨暂停");
            }
            view.details.push(InspectionDetail::Progress {
                label: Some("晾晒"),
                fraction: batch.progress,
            });
            if expanded {
                view.items([Some(batch.item)], false);
            }
        } else if expanded {
            view.text("持可晾晒材料右键挂架");
        }
    }
    if crate::kitchen::is_kitchen(state) {
        match crate::kitchen::Kitchen::station(game.world(), hit) {
            Some(crate::CraftingStation::Kitchen(_)) => view.text("右键配餐"),
            Some(crate::CraftingStation::KitchenDrawer(_)) => view.text("右键打开抽屉"),
            _ => {}
        }
    }
    if let Some(lamp) = crate::lamp::LampState::for_block(state) {
        view.text(if lamp.lit {
            "空手右键熄灯"
        } else {
            "添油后用引火具点灯"
        });
        if expanded && let Some(seconds) = mode.and_then(|mode| mode.oil_lamp_seconds(at)) {
            view.details.push(InspectionDetail::Duration {
                label: "灯油余时",
                seconds,
            });
        }
    }
    if let Some(bin) = mode.and_then(|mode| mode.compost_bin(at)) {
        let scale = crate::farmstead::mixing::UNITS_PER_STRAW;
        let units = bin.units();
        let ready = bin.ready_count(game.tick());
        if ready != 0 {
            view.text(format!("空手取原肥 ×{ready}"));
        } else if let Some(at) = bin.next_ready() {
            view.details.push(InspectionDetail::Duration {
                label: "熟成余时",
                seconds: at.saturating_sub(game.tick()).div_ceil(20) as u16,
            });
        }
        if bin.next_ready().is_none() || expanded {
            let equivalent = f32::from(units) / f32::from(scale);
            view.text(format!("折合长秆 {equivalent} 份，每 4 份一批"));
        }
    }
    if let Some(mixer) = mode.and_then(|mode| mode.mixer_details(at)) {
        view.text(if mixer.product.is_some() {
            "空手领取产物"
        } else if mixer.runs() {
            "搅拌工单进行中"
        } else {
            "投料后空手开工"
        });
        if expanded {
            view.text(format!(
                "{}　清水 {}　蹲下空手右键切换",
                mixer.order.label(),
                mixer.water
            ));
            if let Some(stock) = mixer.solid_inputs() {
                for (item, count) in stock {
                    let name = match item {
                        content::Item::SievedClay => "筛净黏土",
                        content::Item::SievedSand => "细砂",
                        content::Item::SlakedLime => "熟石灰",
                        _ => "普通砖",
                    };
                    view.text(format!("{name} {count}"));
                }
            } else {
                view.text(format!("原肥 {}　待排母液 {}", mixer.compost, mixer.mother));
            }
            if let Some(stack) = mixer.product {
                view.items([Some(stack)], false);
            }
        }
        if mixer.runs() {
            view.details.push(InspectionDetail::Progress {
                label: None,
                fraction: mixer.fraction(),
            });
        }
    }
    if let Some(root) = crate::farmstead::mixing::vat_controller(game.world(), at)
        && let Some(mode) = mode
        && let Some(amount) = mode.fertilizer_amount(root)
        && let Some(available) = mode.fertilizer_available(root)
    {
        let units = f32::from(crate::farmstead::mixing::LIQUID_UNIT);
        view.text(format!(
            "母液实存 {:.2} / {}　可用 {:.2}",
            f32::from(amount) / units,
            crate::farmstead::mixing::VAT_CAPACITY,
            f32::from(available) / units,
        ));
    }
    if content::is_brick_mold(state) {
        if let Some(batch) = mode.and_then(|mode| mode.mold_batch(at)) {
            view.text(if batch.dry() {
                "可空手脱模"
            } else if batch.full() {
                "避雨晾干，或整模烘干"
            } else {
                "持同种砖泥继续填模"
            });
            if expanded {
                batch.describe(&mut view);
            }
        } else {
            view.text("持砖泥逐腔填模");
        }
        return Some(view);
    }
    if let Some((_, facing)) = content::brick_dryer_core(state) {
        if let Some(mode) = mode
            && let Some(oven) = mode.dryer_at(at)
        {
            let airflow = mode.dryer_airflow(oven, game.world());
            oven.describe(game.world(), &mut view, expanded, airflow);
        } else {
            crate::brickwork::Dryer::new(at, facing).describe(game.world(), &mut view, expanded, 0);
        }
        return Some(view);
    }
    if crate::farmstead::breeding::is_part(state) {
        if let Some(controller) = crate::farmstead::breeding::controller_at(game.world(), at) {
            if let Some(mode) = mode.filter(|mode| mode.research_enabled()) {
                view.text("农耕时代科研");
                if let Some((project, seconds)) = mode.research_at(controller, game.tick()) {
                    let study = project.study();
                    view.text(format!("{}　剩余 {seconds} 秒", study.title));
                    view.progress(None, Some(1.0 - seconds as f32 / f32::from(study.seconds)));
                }
            } else if let Some(trials) = mode.and_then(|mode| mode.breeding_trials(controller)) {
                view.text("纸笔已装入");
                if expanded {
                    view.text(format!(
                        "已完成试种 {}",
                        trials
                            .iter()
                            .filter(|trial| trial.harvest.is_some())
                            .count()
                    ));
                }
            } else {
                view.text("可选亲，持纸笔右键启用试种记录");
            }
        } else {
            view.text("农作台结构未完整加载");
        }
    }
    if let Some((water, capacity, supplied)) = mode.and_then(|mode| mode.irrigation_tank(at)) {
        view.details.push(InspectionDetail::Ratio {
            label: "水箱水量",
            current: u32::from(water),
            maximum: u32::from(capacity),
        });
        view.text(if water == 0 && !supplied {
            "空箱 · 无来水"
        } else if supplied {
            "持续进水"
        } else {
            "木渠未补水"
        });
    }
    if matches!(
        state,
        content::WOODEN_SPRINKLER..=content::WOODEN_SPRINKLER_WEST
    ) {
        view.text(if mode.is_some_and(|mode| mode.sprinkler_active(at)) {
            "正在向耕地供水"
        } else {
            "检查水源、阀门与耕地"
        });
    }
    if let Some(facing) = content::irrigation_brick_facing(state) {
        let side = ["北", "东", "南", "西"][facing as usize];
        view.text(format!("侧口朝{side}，底部进水"));
        if let Some(flow) = mode.and_then(|mode| mode.pipe_flow(at)) {
            if flow.received > 0 {
                view.text(format!("供水 {} / 9 份", flow.received));
            } else if flow.reachable {
                view.text("已来水，可播水稻");
            }
        }
    }
    if state == content::APPLE_FRUIT_SITE {
        if hit.selection == crate::forestry::HANGING_APPLE_BOUNDS {
            view.text("熟苹果，右键摘取");
        }
    }
    if content::root_water_outlet(state).is_some() {
        if let Some(reading) = mode.and_then(|mode| mode.pipe_flow(at)) {
            if reading.received != 0 {
                view.text(format!("正供水给 {} 株树苗", reading.received));
            } else {
                view.text("检查阀门、水压和同层苗位");
            }
        } else {
            view.text("沿两端接清水管，最多供四株");
        }
    }
    if expanded && let Some(mode) = mode {
        let soil = if crate::crop::is_cultivated_crop(state) {
            at.checked_offset([0, -1, 0])
        } else {
            Some(at).filter(|_| content::is_farmland(state))
        };
        if let Some(soil) = soil {
            if let Some((reserve, next)) = mode.soil_fertility(game.world(), soil) {
                let grade = match reserve {
                    0 => "退化",
                    crate::soil::RICH => "肥沃",
                    _ => "正常",
                };
                view.text(format!("地力 {reserve}/4  {grade}  下茬预计 {next}/4"));
            }
            let (dose, _) = mode.fertilizer_dose(soil);
            if dose != 0 {
                let volume = f32::from(dose) / f32::from(crate::farmstead::mixing::LIQUID_UNIT);
                view.text(format!("本茬预留母液 {volume:.2}  收割时结算"));
            }
        }
    }
    if let Some(filtered) = content::wooden_press_filter(state) {
        view.text(if filtered {
            "已装滤布，压蔗可留下蔗渣"
        } else {
            "手持滤布右键可装入"
        });
    }
    if let Some(next) = crate::farmstead::irrigation::toggled_valve(state) {
        if expanded && let Some(mode) = mode {
            let ratio = mode.fertilizer_ratio(at);
            use crate::farmstead::mixing::{LIQUID_UNIT, share_for_ratio};
            if ratio == 0 {
                view.text("清水  空手蹲下右键调配肥");
            } else {
                let share = share_for_ratio(ratio) / LIQUID_UNIT;
                view.text(format!(
                    "{ratio}%  每株每茬预留 {share} 份  空手蹲下右键调整"
                ));
            }
        }
        view.text(if next >= content::WOODEN_WATER_VALVE_OPEN {
            "水阀已关闭"
        } else {
            "水阀已打开"
        });
    }
    if content::is_water_mill(state)
        && let Some(work) = mode.and_then(|mode| mode.workbench(at))
        && work.remaining != 0
        && let Some(has_water) = work.wet_mill_has_water()
    {
        view.text(if has_water {
            "湿磨工艺水已入机"
        } else {
            "等待湿磨工艺水"
        });
    }
    if crate::farmstead::is_waterwheel(state) {
        match crate::farmstead::Waterwheel::from_part(game.world(), at, state) {
            Some(wheel) if wheel.driven(game.world()) => view.text("流水正在驱动水轮"),
            Some(wheel) if mode.is_some_and(|mode| mode.wheel_supplied_by_pipe(wheel.center)) => {
                view.text("工程来水正在驱动水轮");
            }
            Some(wheel) => match wheel.rim_flow(game.world()).0 {
                3 => view.text("底排流水方向不一致"),
                n => view.text(format!("底排流水 {n}/3 · 水轮停转")),
            },
            None => view.text("水轮结构未完整加载"),
        }
        if expanded {
            view.text("轮轴两侧可接一台设备，静水无法驱动");
        }
    }
    if let Some(gate) = crate::fence::Gate::at(state)
        && let Some(mode) = mode.filter(|mode| mode.crafting().is_stone_age())
    {
        describe_gate(
            &mut view,
            mode.gate_pen_at(game.world(), at, game.tick()),
            expanded,
        );
        if expanded {
            view.text(if gate.open {
                "右键关门"
            } else {
                "右键开门"
            });
        }
        return Some(view);
    }
    if crate::shelter::is_part(state) {
        if expanded {
            view.text("空手右键收起木棚");
        }
        return Some(view);
    }
    if content::is_chicken_nest(state) {
        let full = state == content::CHICKEN_NEST_WITH_EGG;
        view.text(if full {
            "有蛋  右键取蛋"
        } else {
            "空窝"
        });
        if expanded {
            view.text("闭合鸡圈内的成鸡需有水和谷物");
            if full {
                view.items([Some(Stack::new(content::Item::Egg, 1))], false);
            }
        }
    }
    if content::is_manure_tray(state) {
        let portions = mode.map_or(0, |mode| mode.manure_at(at));
        view.details.push(InspectionDetail::Ratio {
            label: "可收圈肥",
            current: u32::from(portions),
            maximum: u32::from(crate::husbandry::MANURE_CAPACITY),
        });
        if portions < crate::husbandry::MANURE_CAPACITY
            && let Some(mode) = mode
        {
            view.progress(
                Some("下一份积肥"),
                Some(
                    f32::from(mode.manure_pending_at(at))
                        / f32::from(crate::husbandry::ANIMAL_MINUTES_PER_MANURE),
                ),
            );
        }
        if expanded {
            view.text("闭圈且食水充足时，每只家畜每分钟积一点。积好后空手右键收取。");
        }
        return Some(view);
    }
    if state == content::TANNING_VAT {
        use crate::livestock_goods::TanningVat;
        let vat = mode.map_or(TanningVat::Empty, |mode| mode.tanning_vat_at(at));
        if let Some((label, fraction)) = vat.progress() {
            view.progress(Some(label), Some(fraction));
        } else if matches!(vat, TanningVat::Ready(_)) {
            view.text("空手右键取湿鞣皮");
        }
        match vat {
            TanningVat::Empty | TanningVat::Water(_) => {
                let current = match vat {
                    TanningVat::Water(cups) => cups,
                    _ => 0,
                };
                view.details.push(InspectionDetail::Ratio {
                    label: "清水",
                    current: u32::from(current),
                    maximum: u32::from(TanningVat::WATER_CAPACITY),
                });
            }
            _ if vat.hides_left() != 0 => {
                view.text(format!("鞣液还可浸 {} 张皮", vat.hides_left()));
            }
            _ => {}
        }
        if expanded {
            view.text("清水和树皮备鞣液。干皮入槽，湿鞣皮出槽后再上晾架。");
        }
        return Some(view);
    }
    if content::is_trough(state) {
        let stock = mode.and_then(|mode| mode.trough_view(at));
        let water = content::is_water_trough(state);
        view.details.push(InspectionDetail::Ratio {
            label: stock.map_or(
                if water { "水量" } else { "饲料点数" },
                crate::TroughContents::label,
            ),
            current: stock.map_or(0, |stock| u32::from(stock.points())),
            maximum: stock.map_or_else(
                || {
                    if water {
                        u32::from(crate::TroughContents::Water(0).capacity())
                    } else {
                        u32::from(crate::husbandry::FEED_TROUGH_CAPACITY)
                    }
                },
                |stock| u32::from(stock.capacity()),
            ),
        });
        if expanded && let Some(mode) = mode {
            if let Some(pen) = mode.husbandry_at(game.world(), at, game.tick()) {
                let need = match stock {
                    Some(crate::TroughContents::Feed { family, .. }) => pen.needs[family as usize],
                    _ if water => pen.needs.iter().copied().sum(),
                    _ => 0,
                };
                if let Some(stock) = stock
                    && need > 0
                {
                    view.text(format!("本槽可供约 {} 分钟", stock.points() / need));
                }
                if pen.needs.iter().all(|&num| num == 0) {
                    view.text("圈内暂无已驯养动物");
                }
                if let Some(left) = pen.pairing_left {
                    view.details.push(InspectionDetail::Duration {
                        label: "养育剩余（供给充足时）",
                        seconds: left.div_ceil(20) as u16,
                    });
                }
                if pen.waiting_for_space {
                    view.text("等待幼体落位");
                }
                if !pen.water_ready {
                    view.text("圈舍缺水，养育和成长暂停");
                } else {
                    for family in crate::FeedFamily::ALL {
                        let index = family as usize;
                        if pen.needs[index] != 0 && !pen.supplied[index] {
                            view.text(format!("缺少{}", family.label()));
                        }
                    }
                }
            } else {
                view.text("放在可达的闭合圈舍内");
            }
        }
        return Some(view);
    }
    if matches!(view.kind, InspectionKind::Kiln)
        && let Some(mode) = mode
    {
        match mode.kiln_formation(at, game.world()) {
            crate::kiln::KilnFormation::Incomplete { current, maximum } => {
                view.details.push(InspectionDetail::Ratio {
                    label: "Structure incomplete",
                    current,
                    maximum,
                })
            }
            crate::kiln::KilnFormation::Blocked if large_kiln => {
                view.text("检查窑口、烟道和窑室净空")
            }
            crate::kiln::KilnFormation::Blocked => view.text("Kiln mouth blocked"),
            crate::kiln::KilnFormation::Formed => {
                view.text("Structure complete");
                if let Some(kiln) = &kiln {
                    view.text(kiln.status);
                }
            }
        }
    }
    if let Some(site) = crate::charcoal::BrickPit::at(at, state) {
        let shell = crate::BRICK_CHARCOAL_PIT_STRUCTURE.shell.len() as u32;
        let current = site.count_shell(game.world());
        if current != shell {
            view.details.push(InspectionDetail::Ratio {
                label: "Structure incomplete",
                current: current + 1,
                maximum: shell + 1,
            });
        } else if !site.clear_door(game.world()) {
            view.text("炉门前被堵");
        } else if let Some(pit) = mode.and_then(|mode| mode.charcoal_pit(at, game.world())) {
            if expanded {
                pit.describe(&mut view);
            } else {
                view.text(pit.status);
            }
        } else {
            view.text("可从正面装入原木");
        }
        return Some(view);
    }
    if !expanded {
        return Some(view);
    }

    match view.kind {
        InspectionKind::Crop { wild: true, .. } => view.text("Seed source"),
        InspectionKind::Crop { stage, .. } => {
            let growth = mode
                .and_then(|mode| mode.crop_growth_at(at))
                .unwrap_or(f32::from(stage) / 7.0);
            if growth >= 1.0 {
                view.text("Mature");
                view.progress(None, Some(1.0));
            } else {
                view.progress(Some("Growth"), Some(growth));
            }
        }
        InspectionKind::Bed => view.text("Right-click to rest"),
        _ => {}
    }
    if let Some(level) = content::farmland_moisture(state) {
        view.details.push(InspectionDetail::Ratio {
            label: "Moisture",
            current: u32::from(level),
            maximum: 7,
        });
    }
    if let Some(kiln) = kiln {
        kiln.describe(&mut view);
    }
    if let Some(camp) = camp {
        camp.describe(&mut view);
    }
    if let Some(mode) = mode {
        if let Some(pit) = mode.charcoal_pit(at, game.world()) {
            pit.describe(&mut view);
        }
        if let Some(gate) = crate::fence::Gate::at(state) {
            view.text(if gate.open {
                "Right-click to close"
            } else {
                "Right-click to open"
            });
        }
        if content::is_cutting_board(state) {
            if let Some(raw) = content::cutting_board_input(state) {
                view.text("Hold right-click with a stone knife");
                let stack = mode
                    .exposed_food_at(at)
                    .unwrap_or_else(|| Stack::new(raw, 1));
                view.items([Some(stack)], false);
            } else {
                view.text("Place whole fish or bone-in mutton");
            }
        }
        if let Some(direction) = content::waymarker_direction(state) {
            view.text(direction);
        }
        if state == content::STONE_MORTAR {
            view.text("旧石臼，拆除可取回原料和已磨好的粉");
        }
        view.progress(Some("腌制"), mode.jar_progress(at, game.tick()));
        if let Some(pile) = crate::brickwork::BrickPile::decode(state) {
            let kind = pile.kind.map_or("普通", |k| k.label());
            view.text(format!(
                "{kind}砖坯 {}/4 · 干 {} 湿 {}",
                pile.count(),
                pile.dry,
                pile.wet
            ));
            view.progress(Some("下一块阴干"), mode.drying_ware_progress(at));
        } else {
            view.progress(Some("Drying"), mode.drying_ware_progress(at));
        }
        if let Some(furnace) = mode.furnace(at) {
            let smelting = mode.smelting_rules();
            view.text(furnace.condition(smelting));
            view.progress(None, furnace.progress_fraction(smelting));
            view.items(furnace.slots(), true);
        } else if let Some(bin) = mode.output_bin(at) {
            if bin.slots().iter().all(Option::is_none) {
                view.text("Empty");
            }
            view.items(bin.slots().iter().copied(), false);
        } else if state == HOPPER
            && let Ok(index) = mode
                .hoppers()
                .binary_search_by_key(&at, |hopper| hopper.position)
        {
            let slots = mode.hoppers()[index].slots();
            if slots.iter().all(Option::is_none) {
                view.text("Empty");
            }
            view.items(slots.iter().copied(), false);
        }
    }
    if !view
        .details
        .iter()
        .any(|field| matches!(field, InspectionDetail::Temperature(_)))
        && let Some(temperature) = game.tagged_temperature_at(at)
    {
        view.temperature(f32::from(temperature));
    }
    Some(view)
}
