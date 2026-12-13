use std::{fs, io, path::Path, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{
    audio::{VolumeChannel, Volumes},
    bindings::{BindError, Bindings, Control, Group},
    view::MAX_RADIUS,
};

const FILE: &str = "worlds/demo-video.json";
const FRAME_LIMITS: [u16; 4] = [30, 60, 120, 0];
const DEFAULT_RENDER_RADIUS: u32 = 16;
pub(crate) const GUI_SCALE_ROW: usize = 4;
pub(crate) const FULLSCREEN_ROW: usize = GUI_SCALE_ROW + 1;
pub(crate) const BINDINGS_ROW: usize = FULLSCREEN_ROW + 1;
pub(crate) const SETTINGS_BACK: usize = BINDINGS_ROW + 1;
pub(crate) const CHEATS_ROW: usize = 3;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GuiScale {
    ExtraSmall,
    Small,
    #[default]
    Normal,
    Large,
}

impl GuiScale {
    const OPTIONS: [Self; 4] = [Self::ExtraSmall, Self::Small, Self::Normal, Self::Large];

    pub fn factor(self) -> f32 {
        match self {
            Self::ExtraSmall => 0.75,
            Self::Small => 0.875,
            Self::Normal => 1.0,
            Self::Large => 1.2,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::ExtraSmall => "更小",
            Self::Small => "小",
            Self::Normal => "正常",
            Self::Large => "大",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Slider {
    Radius,
    FrameLimit,
    GuiScale,
    Volume(VolumeChannel),
}

impl Slider {
    pub fn at(page: Page, row: usize) -> Option<Self> {
        match (page, row) {
            (Page::Video, 0) => Some(Self::Radius),
            (Page::Video, 1) => Some(Self::FrameLimit),
            (Page::Video, GUI_SCALE_ROW) => Some(Self::GuiScale),
            (Page::Audio, row) => VolumeChannel::ALL.get(row).copied().map(Self::Volume),
            _ => None,
        }
    }

    pub fn row(self) -> usize {
        match self {
            Self::Radius => 0,
            Self::FrameLimit => 1,
            Self::GuiScale => GUI_SCALE_ROW,
            Self::Volume(channel) => channel as usize,
        }
    }

    fn maximum(self) -> u8 {
        match self {
            Self::Radius => (MAX_RADIUS - 2) as u8,
            Self::FrameLimit => (FRAME_LIMITS.len() - 1) as u8,
            Self::GuiScale => (GuiScale::OPTIONS.len() - 1) as u8,
            Self::Volume(_) => 100,
        }
    }

    fn value(self, settings: Video) -> u8 {
        match self {
            Self::Radius => settings.radius.saturating_sub(2).min(MAX_RADIUS - 2) as u8,
            Self::FrameLimit => FRAME_LIMITS
                .iter()
                .position(|&fps| fps == settings.frame_limit)
                .unwrap_or(1) as u8,
            Self::GuiScale => settings.gui_scale as u8,
            Self::Volume(channel) => settings.volumes.level(channel),
        }
    }

    pub fn set(self, settings: &mut Video, step: u8) {
        let step = step.min(self.maximum());
        match self {
            Self::Radius => settings.radius = u32::from(step) + 2,
            Self::FrameLimit => settings.frame_limit = FRAME_LIMITS[step as usize],
            Self::GuiScale => settings.gui_scale = GuiScale::OPTIONS[step as usize],
            Self::Volume(channel) => settings.volumes.set(channel, step),
        }
    }

    pub fn position(self, settings: Video) -> f32 {
        f32::from(self.value(settings)) / f32::from(self.maximum())
    }

    pub fn step_at(self, fraction: f32) -> u8 {
        (fraction.clamp(0.0, 1.0) * f32::from(self.maximum())).round() as u8
    }

    pub fn caption(self, settings: Video) -> String {
        match self {
            Self::Radius => format!(
                "{} 分段 / {} 格",
                settings.radius,
                settings.radius * engine_core::SECTION_EDGE as u32
            ),
            Self::FrameLimit if settings.frame_limit == 0 => "不限".into(),
            Self::FrameLimit => format!("{} FPS", settings.frame_limit),
            Self::GuiScale => settings.gui_scale.label().into(),
            Self::Volume(channel) => format!("{}%", settings.volumes.level(channel)),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Video {
    pub radius: u32,
    pub frame_limit: u16,
    pub flat: bool,
    pub expanded_probe: bool,
    pub gui_scale: GuiScale,
    pub fullscreen: bool,
    pub climate_panel: bool,
    pub volumes: Volumes,
    pub controls: Bindings,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            radius: DEFAULT_RENDER_RADIUS,
            frame_limit: 60,
            flat: false,
            expanded_probe: false,
            gui_scale: GuiScale::Normal,
            fullscreen: false,
            climate_panel: false,
            volumes: Volumes::default(),
            controls: Bindings::default(),
        }
    }
}

impl Video {
    pub fn load() -> Self {
        let mut settings: Self = fs::read(FILE)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        settings.radius = settings.radius.clamp(2, MAX_RADIUS);
        settings.volumes.clamp();
        if !FRAME_LIMITS.contains(&settings.frame_limit) {
            settings.frame_limit = Self::default().frame_limit;
        }
        settings
    }

    pub fn save(self) -> io::Result<()> {
        let destination = Path::new(FILE);
        let parent = destination.parent().unwrap();
        fs::create_dir_all(parent)?;
        let temporary = parent.join(format!(".demo-video-{}.tmp", std::process::id()));
        fs::write(&temporary, serde_json::to_vec_pretty(&self)?)?;
        fs::rename(temporary, destination)
    }

    pub fn interval(self) -> Duration {
        if self.frame_limit == 0 {
            Duration::ZERO
        } else {
            Duration::from_secs_f64(1.0 / f64::from(self.frame_limit))
        }
    }

    pub fn labels(self) -> [String; SETTINGS_BACK + 1] {
        [
            "视距".into(),
            "帧率上限".into(),
            if self.flat {
                "平滑光照  关".into()
            } else {
                "平滑光照  开".into()
            },
            if self.expanded_probe {
                "准星详情  始终展开".into()
            } else {
                "准星详情  潜行展开".into()
            },
            "界面大小".into(),
            if self.fullscreen {
                "全屏  开".into()
            } else {
                "全屏  关".into()
            },
            "按键绑定".into(),
            "返回".into(),
        ]
    }

    pub fn adjust(&mut self, row: usize, step: i32) {
        if let Some(slider) = Slider::at(Page::Video, row) {
            let next =
                (i32::from(slider.value(*self)) + step).clamp(0, i32::from(slider.maximum()));
            slider.set(self, next as u8);
        } else {
            match row {
                2 => self.flat = !self.flat,
                3 => self.expanded_probe = !self.expanded_probe,
                FULLSCREEN_ROW => self.fullscreen = !self.fullscreen,
                _ => (),
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Page {
    Pause,
    Video,
    Audio,
    Bindings(KeyMenu),
}

#[derive(Clone, Copy)]
pub(crate) enum KeyRow {
    Category(Group),
    Binding(Control),
}

impl KeyRow {
    pub fn index(self) -> Option<usize> {
        match self {
            Self::Category(_) => None,
            Self::Binding(control) => Some(control as usize),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct KeyMenu {
    scroll: f32,
    pub listening: Option<Control>,
    pub error: Option<BindError>,
}

impl KeyMenu {
    pub const RESET: usize = Control::COUNT;
    pub const BACK: usize = Self::RESET + 1;
    pub const ROWS: usize = Control::COUNT + Group::ALL.len();

    fn rows() -> impl Iterator<Item = KeyRow> {
        Group::ALL.into_iter().flat_map(|group| {
            std::iter::once(KeyRow::Category(group))
                .chain(group.actions().iter().copied().map(KeyRow::Binding))
        })
    }

    fn limit(visible: usize) -> f32 {
        Self::ROWS.saturating_sub(visible) as f32
    }

    pub fn first(self, visible: usize) -> usize {
        self.scroll.min(Self::limit(visible)) as usize
    }

    pub fn visible(self, count: usize) -> impl Iterator<Item = KeyRow> {
        Self::rows().skip(self.first(count)).take(count)
    }

    pub fn reveal(&mut self, selected: usize, visible: usize) {
        if let Some(row) = Self::rows().position(|row| row.index() == Some(selected)) {
            let first = self.first(visible);
            if row < first {
                self.scroll = row as f32;
            } else if row >= first + visible {
                self.scroll = (row + 1 - visible) as f32;
            }
        }
    }

    pub fn scroll(&mut self, lines: f32, visible: usize, selected: &mut usize) {
        if !lines.is_finite() || self.listening.is_some() {
            return;
        }
        let limit = Self::limit(visible);
        self.scroll = (self.scroll.min(limit) + lines).clamp(0.0, limit);
        if *selected < Self::RESET
            && !self
                .visible(visible)
                .any(|row| row.index() == Some(*selected))
            && let Some(first) = self.visible(visible).find_map(KeyRow::index)
        {
            *selected = first;
        }
    }

    pub fn prompt(self) -> String {
        if let Some(conflict) = self.error {
            return match conflict {
                BindError::UsedBy(action) => format!("与「{}」冲突，请试另一个键", action.name()),
                BindError::Reserved => "该键已有固定用途，请试另一个键".into(),
            };
        }
        if let Some(action) = self.listening {
            format!("为「{}」按下新键，Esc 取消", action.name())
        } else {
            "滚轮浏览，点击操作改键".into()
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Menu {
    pub page: Page,
    pub selected: usize,
    pub restore_capture: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct WorldActions {
    pub can_return: bool,
    pub catalog_cheats: Option<bool>,
}

impl WorldActions {
    pub fn return_row(self) -> usize {
        CHEATS_ROW + usize::from(self.catalog_cheats.is_some())
    }
}

impl Menu {
    pub fn len(self, world: WorldActions) -> usize {
        match self.page {
            Page::Pause => world.return_row() + usize::from(world.can_return),
            Page::Video => SETTINGS_BACK + 1,
            Page::Audio => VolumeChannel::ALL.len() + 1,
            Page::Bindings(_) => KeyMenu::BACK + 1,
        }
    }

    pub fn rows(self, video: Video, world: WorldActions) -> Vec<String> {
        match self.page {
            Page::Video => video.labels().into_iter().collect(),
            Page::Bindings(_) => unreachable!("bindings use the settings list"),
            Page::Audio => VolumeChannel::ALL
                .into_iter()
                .map(|channel| channel.label().into())
                .chain(["返回".into()])
                .collect(),
            Page::Pause => {
                let mut rows = vec!["继续游戏".into(), "设置".into(), "音量".into()];
                if let Some(enabled) = world.catalog_cheats {
                    let state = if enabled { "开" } else { "关" };
                    rows.push(format!("作弊模式  {state}"));
                }
                if world.can_return {
                    rows.push("保存并返回主界面".into());
                }
                rows
            }
        }
    }
}

#[cfg(test)]
#[test]
fn probe_settings_reflect_the_selected_default_and_keep_old_configurations() {
    let mut settings: Video =
        serde_json::from_str(r#"{"radius":10,"frame_limit":60,"flat":false}"#).unwrap();
    assert!(!settings.expanded_probe);
    settings.adjust(3, 1);
    assert!(settings.expanded_probe);
    assert!(!settings.fullscreen);
    settings.adjust(FULLSCREEN_ROW, 1);
    assert_eq!(settings.labels()[FULLSCREEN_ROW], "全屏  开");
    let encoded = serde_json::to_string(&settings).unwrap();
    assert_eq!(serde_json::from_str::<Video>(&encoded).unwrap(), settings);
    assert_eq!(settings.labels()[SETTINGS_BACK], "返回");
    assert_eq!(settings.gui_scale, GuiScale::Normal);
    for (step, expected) in [
        (-1, GuiScale::Small),
        (-1, GuiScale::ExtraSmall),
        (1, GuiScale::Small),
        (1, GuiScale::Normal),
        (1, GuiScale::Large),
        (1, GuiScale::Large),
    ] {
        settings.adjust(GUI_SCALE_ROW, step);
        assert_eq!(settings.gui_scale, expected);
    }
    settings.climate_panel = true;
    let saved = serde_json::to_string(&settings).unwrap();
    assert_eq!(serde_json::from_str::<Video>(&saved).unwrap(), settings);
}
