use engine_core::{
    BlockPosition, CropKind, FieldAchievement, Game, StoneAgeProgress, content::Item,
};
use winit::dpi::PhysicalPosition;

use super::{ACTIVE, Canvas, Layout, MUTED, Rect, TEXT, button, inside, theme, wrapped};
use crate::{catalog_data, materials};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Panel {
    #[default]
    Cultivation,
    Achievements,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    Panel(Panel),
    Crop(CropKind),
    Seed,
    Harvest,
    Uses,
    Source(BlockPosition),
    Route,
}

pub(super) struct View {
    pub panel: Panel,
    pub crop: CropKind,
}

impl Default for View {
    fn default() -> Self {
        Self {
            panel: Panel::Cultivation,
            crop: CropKind::Wheat,
        }
    }
}

const GROUPS: [(&str, &[CropKind]); 6] = {
    use CropKind::*;
    [
        ("谷薯", &[Wheat, Rice, Potato]),
        ("豆类与油料", &[Soybean, Bean, Peanut]),
        (
            "蔬菜与菌类",
            &[Cabbage, Carrot, Tomato, Cucumber, Onion, WhiteMushroom],
        ),
        ("瓜果", &[Strawberry, Watermelon]),
        ("纤维与糖", &[Cotton, SugarCane]),
        ("厨房香料", &CropKind::CHEF_HERBS),
    ]
};

pub(super) fn name(crop: CropKind) -> &'static str {
    match crop {
        CropKind::Rice => "水稻",
        CropKind::Cotton => "棉花",
        _ => catalog_data::chinese_name(crop.produce()).unwrap_or(crop.label()),
    }
}

pub(super) fn shift_crop(crop: CropKind, forward: bool) -> CropKind {
    let crops = GROUPS
        .into_iter()
        .flat_map(|(_, group)| group.iter().copied());
    let index = crops.clone().position(|entry| entry == crop).unwrap_or(0);
    let count = CropKind::ALL.len();
    let step = if forward { 1 } else { count - 1 };
    crops.into_iter().nth((index + step) % count).unwrap()
}

fn info(crop: CropKind) -> (&'static str, &'static str) {
    use CropKind::*;
    match crop {
        Wheat => (
            "开阔草地、河流高岸，也可在灌丛草地找到。",
            "磨粉、煮粥、给鸡添谷料。",
        ),
        Rice => ("贴水的泥地和低滩。", "煮白饭，或制谷薯熟粉。"),
        Potato => (
            "雪线疏林的草土，温带林也有零星野株。",
            "烤食、湿磨或切配，也可作为猪的杂饲。",
        ),
        Soybean => ("可步行的河流高岸。", "给麦粥加豆，湿磨豆浆，或制双豆烘料。"),
        Bean => (
            "草甸矮草旁，部分河岸也可找到。",
            "嫩荚可早收，干豆可煮入麦粥或烘脆。",
        ),
        Peanut => ("暖干灌丛之间的草土。", "榨花生油，榨出的油饼可堆肥。"),
        Cabbage => ("高山草甸和部分丰茂草地。", "入汤或做蔬菌拼料。"),
        Carrot => (
            "高山草甸，也可在寒林边和草地见到。",
            "配菜，也可作为猪的杂饲。",
        ),
        Tomato => ("暖干灌丛之间的露土与草地。", "配餐、煮汤或做蔬菌拼料。"),
        Cucumber => ("可步行的河流高岸。", "配餐或做蔬菌拼料。"),
        Onion => ("温带林缘、疏林内的草土。", "入汤或做蔬菌拼料。"),
        WhiteMushroom => (
            "较密的温带林地。",
            "用装好煮锅的厨房灶煮白蘑菇汤，也可烘干后磨粉。",
        ),
        Strawberry => ("丰茂草地和矮草边缘。", "用粗糖腌渍，再做浓果膏或配餐。"),
        Watermelon => ("较温暖的河滩高地。", "鲜食，或和糖渍草莓收浓成果膏。"),
        Cotton => ("开阔草地、干灌丛和疏林空地。", "分离棉铃，纺线织布。"),
        SugarCane => (
            "与水相邻的低岸，留意岸边草土和沙地。",
            "榨汁收糖，蔗纤维用来造纸或堆肥。",
        ),
        SpringOnion => ("温带草地和林缘。", "调味或温热制葱油。"),
        Ginger => ("温暖湿润的近水草土。", "切丝调味或晒成干姜。"),
        Garlic => ("草地、疏林和林缘。", "拌菜和调汤。"),
        Chili => ("暖干灌丛草地。", "晒干后制辣椒油。"),
        Cumin => ("干灌丛或开阔草地。", "可田种并磨成咖喱料。"),
        SichuanPepper => ("温带林地的野生香料。", "家常酱汁与调味。"),
        StarAnise => ("较暖的林边和河岸。", "炖煮调味。"),
    }
}

fn tabs(layout: &Layout) -> [(Panel, Rect, &'static str); 2] {
    let [x, y, _, _] = layout.board;
    let s = layout.scale;
    [
        (
            Panel::Cultivation,
            [x + 12.0 * s, y + 12.0 * s, 128.0 * s, 27.0 * s],
            "栽培指引",
        ),
        (
            Panel::Achievements,
            [x + 146.0 * s, y + 12.0 * s, 128.0 * s, 27.0 * s],
            "成就",
        ),
    ]
}

struct GuideLayout {
    groups: [(Rect, &'static str); GROUPS.len()],
    crops: [(Rect, CropKind); CropKind::ALL.len()],
    detail: Rect,
    controls: [Rect; 5],
}

impl GuideLayout {
    fn new(layout: &Layout) -> Self {
        let [x, y, w, h] = layout.board;
        let s = layout.scale;
        let list_width = (w * 0.36).min(218.0 * s);
        let row_width = (list_width - 5.0 * s) / 2.0;
        let headings = 17.0 * s;
        let rows = GROUPS
            .iter()
            .map(|(_, crops)| crops.len().div_ceil(2))
            .sum::<usize>();
        let pitch = ((h - 63.0 * s - headings * GROUPS.len() as f32) / rows as f32)
            .clamp(20.0 * s, 32.0 * s);
        let left = x + 12.0 * s;
        let mut top = y + 49.0 * s;
        let mut crops = [([0.0; 4], CropKind::Wheat); CropKind::ALL.len()];
        let mut next = 0;
        let groups = GROUPS.map(|(label, members)| {
            let header = [left, top, list_width, headings];
            top += headings;
            for (index, &crop) in members.iter().enumerate() {
                let x = left + (index % 2) as f32 * (row_width + 5.0 * s);
                let y = top + (index / 2) as f32 * pitch;
                crops[next] = ([x, y, row_width, pitch - 4.0 * s], crop);
                next += 1;
            }
            top += pitch * members.len().div_ceil(2) as f32;
            (header, label)
        });
        let detail = [
            left + list_width + 12.0 * s,
            y + 49.0 * s,
            w - list_width - 36.0 * s,
            h - 61.0 * s,
        ];
        let [left, top, width, height] = detail;
        let third = (width - 32.0 * s) / 3.0;
        let third_at = |i: u8| left + 10.0 * s + f32::from(i) * (third + 6.0 * s);
        let bottom = top + height - 34.0 * s;
        let controls = [
            [third_at(0), bottom - 30.0 * s, third, 24.0 * s],
            [third_at(1), bottom - 30.0 * s, third, 24.0 * s],
            [third_at(2), bottom - 30.0 * s, third, 24.0 * s],
            [third_at(0), bottom, third, 24.0 * s],
            [third_at(1), bottom, third, 24.0 * s],
        ];
        Self {
            groups,
            crops,
            detail,
            controls,
        }
    }
}

pub(super) fn click(
    layout: &Layout,
    view: &View,
    progress: &StoneAgeProgress,
    cursor: PhysicalPosition<f64>,
    route_visible: bool,
) -> Option<Pick> {
    if let Some((panel, ..)) = tabs(layout)
        .into_iter()
        .find(|(_, area, _)| inside(*area, cursor))
    {
        return Some(Pick::Panel(panel));
    }
    if view.panel == Panel::Achievements {
        return None;
    }
    let layout = GuideLayout::new(layout);
    if let Some((_, crop)) = layout
        .crops
        .into_iter()
        .find(|(area, _)| inside(*area, cursor))
    {
        return Some(Pick::Crop(crop));
    }
    let actions = [
        Some(Pick::Seed),
        Some(Pick::Harvest),
        Some(Pick::Uses),
        progress
            .seed_source(view.crop)
            .map(|seed| Pick::Source(seed.source)),
        (route_visible && progress.complete()).then_some(Pick::Route),
    ];
    layout
        .controls
        .into_iter()
        .zip(actions)
        .find_map(|(area, action)| inside(area, cursor).then_some(action).flatten())
}

pub(super) fn draw(
    canvas: &mut Canvas,
    layout: &Layout,
    view: &View,
    game: &Game,
    progress: &StoneAgeProgress,
    cursor: Option<PhysicalPosition<f64>>,
    route_visible: bool,
) {
    for (panel, area, title) in tabs(layout) {
        button(canvas, area, title, view.panel == panel);
    }
    if view.panel == Panel::Achievements {
        if let Some(mode) = game.survival() {
            draw_achievements(canvas, layout, mode.field_progress());
        }
        return;
    }

    let s = layout.scale;
    let layout = GuideLayout::new(layout);
    for ([x, y, w, h], group) in layout.groups {
        canvas.catalog_text([x, y, w, h], group, MUTED);
    }
    for (area @ [x, y, w, h], crop) in layout.crops {
        let selected = view.crop == crop;
        let hovered = cursor.is_some_and(|pos| inside(area, pos));
        canvas.soft_rect(
            area,
            3.0 * s,
            if selected || hovered {
                theme::SELECTED
            } else {
                theme::SURFACE
            },
        );
        canvas.catalog_icon([x + 2.0 * s, y, h, h], crop.produce());
        canvas.catalog_text(
            [x + h + 4.0 * s, y + (h - 9.0 * s) / 2.0, w - h - 6.0 * s, h],
            name(crop),
            if selected { ACTIVE } else { TEXT },
        );
    }

    let crop = view.crop;
    let [x, y, w, _] = layout.detail;
    let left = x + 11.0 * s;
    canvas.guide_panel(layout.detail, theme::PANEL, 0.0);
    if crop == CropKind::SugarCane {
        canvas.catalog_icon(
            [x + 6.0 * s, y + 4.0 * s, 31.0 * s, 31.0 * s],
            Item::SugarCane,
        );
    } else {
        canvas.quad(
            [x + 10.0 * s, y + 8.0 * s, 23.0 * s, 23.0 * s],
            [1.0; 4],
            materials::seed_layer(crop),
        );
    }
    canvas.scale = 1.18 * s;
    canvas.text(x + 40.0 * s, y + 13.0 * s, name(crop), TEXT);
    canvas.scale = s;
    let (habitat, uses) = info(crop);
    let sowing = match crop {
        CropKind::Cotton => "棉籽播在耕地。先从棉铃分离棉籽。",
        CropKind::Rice => "稻种播在耕地，田块同层要有一格实水共边。",
        CropKind::SugarCane => "蔗段可种在同层贴水的泥土、沙地或耕地。留根可复长。",
        _ => "用对应种子在耕地播种。干透即停长，复水后续长。",
    };
    let seconds = crop.normal_growth_seconds(3).unwrap();
    let growth = if crop.requires_adjacent_water() {
        format!("有邻水时约 {seconds} 秒成熟。")
    } else {
        format!("正常地力、湿度 3 时约 {seconds} 秒成熟。")
    };
    let [min, max] = crop.yield_range();
    let harvest = if min == max {
        format!("普通品系每株 {min} 份。")
    } else {
        format!("普通品系每株 {min} 至 {max} 份。")
    };
    let mut top = y + 40.0 * s;
    for (label, body) in [
        ("生境", habitat),
        ("播种", sowing),
        ("生长", &growth),
        ("收成", &harvest),
        ("用途", uses),
    ] {
        canvas.text(left, top, label, ACTIVE);
        top = wrapped(
            canvas,
            [left + 37.0 * s, top, w - 59.0 * s, 0.0],
            body,
            TEXT,
        ) + 6.0 * s;
    }
    for (area, caption) in layout.controls.into_iter().zip([
        Some("查种源"),
        Some("查收成"),
        Some("查用途"),
        progress.seed_source(crop).map(|_| "定位种源"),
        (route_visible && progress.complete()).then_some("生产路线"),
    ]) {
        if let Some(caption) = caption {
            button(canvas, area, caption, false);
        }
    }
}

fn achievement_info(kind: FieldAchievement) -> (&'static str, &'static str, Item) {
    use FieldAchievement::*;
    match kind {
        Irrigated => (
            "水润良田",
            "同一轮经阀实供的喷灌和侧灌田格",
            Item::WoodenSprinkler,
        ),
        Grain => (
            "粮仓充盈",
            "储粮柜和带盖大罐里的净粮，石框箱不计",
            Item::GrainCabinet,
        ),
        Fertilizer => (
            "积肥备耕",
            "肥液木缸内可分配的母液份数",
            Item::FertilizerVat,
        ),
        Fertile => ("沃野", "当前地力为 4 的耕地", Item::Hoe),
        Optimal => ("完美农田", "同时在最佳水肥与温度下生长的田格", Item::Wheat),
        Diversity => (
            "物产丰饶",
            "同一储粮柜中各有 16 份且未腐败的作物种类",
            Item::CottonBoll,
        ),
        PackedRation => (
            "有备无患",
            "亲手制成压缩饼干，开局赠品不计",
            Item::CompressedBiscuit,
        ),
    }
}

fn draw_achievements(
    canvas: &mut Canvas,
    layout: &Layout,
    progress: [(FieldAchievement, u32, bool); FieldAchievement::ACTIVE.len()],
) {
    let [x, y, w, h] = layout.board;
    let s = layout.scale;
    let pitch = ((h - 61.0 * s) / progress.len() as f32).min(54.0 * s);
    for (i, (kind, count, done)) in progress.into_iter().enumerate() {
        let top = y + 49.0 * s + i as f32 * pitch;
        let (name, description, item) = achievement_info(kind);
        canvas.soft_rect(
            [x + 12.0 * s, top, w - 24.0 * s, pitch - 5.0 * s],
            3.0 * s,
            theme::SURFACE,
        );
        canvas.catalog_icon([x + 16.0 * s, top + 2.0 * s, 31.0 * s, 31.0 * s], item);
        canvas.text(
            x + 54.0 * s,
            top + 6.0 * s,
            name,
            if done { theme::COMPLETE } else { TEXT },
        );
        canvas.catalog_text(
            [x + 54.0 * s, top + 22.0 * s, w - 170.0 * s, 11.0 * s],
            description,
            MUTED,
        );
        let count = format!("{count} / {}", kind.goal());
        let right = x + w - 23.0 * s;
        canvas.text(
            right - canvas.text_width(&count),
            top + 6.0 * s,
            &count,
            TEXT,
        );
        if done {
            canvas.text(
                right - canvas.text_width("已达成"),
                top + 22.0 * s,
                "已达成",
                theme::COMPLETE,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_crop_has_a_distinct_button_and_the_guide_works_before_t1() {
        let mut crops: Vec<_> = GROUPS
            .into_iter()
            .flat_map(|(_, group)| group.iter().copied())
            .collect();
        crops.sort_by_key(|crop| *crop as u8);
        assert_eq!(crops, CropKind::ALL);
        let progress = StoneAgeProgress::default();
        let view = View::default();
        for size in [(880, 600), (1280, 720), (1440, 900)] {
            let layout = Layout::new(size);
            let guide = GuideLayout::new(&layout);
            for (area, crop) in guide.crops {
                let [x, y] = super::super::center(area);
                let point = PhysicalPosition::new(f64::from(x), f64::from(y));
                assert!(inside(layout.board, point), "{crop:?}, {size:?}");
                assert_eq!(
                    click(&layout, &view, &progress, point, false),
                    Some(Pick::Crop(crop))
                );
            }
            let [x, y] = super::super::center(guide.controls[4]);
            assert_eq!(
                click(
                    &layout,
                    &view,
                    &progress,
                    PhysicalPosition::new(f64::from(x), f64::from(y)),
                    false,
                ),
                None
            );
        }
    }
}
