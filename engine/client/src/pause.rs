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
pub(crate) const BINDINGS_ROW: usize = GUI_SCALE_ROW + 1;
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

    fn stepped(self, step: i32) -> Self {
        Self::OPTIONS[(self as i32 + step).clamp(0, Self::OPTIONS.len() as i32 - 1) as usize]
    }
}

pub(crate) fn has_adjustment_arrows(index: usize) -> bool {
    index < 2 || index == GUI_SCALE_ROW
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Video {
    pub radius: u32,
    pub frame_limit: u16,
    pub flat: bool,
    pub expanded_probe: bool,
    pub gui_scale: GuiScale,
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
        let fps = if self.frame_limit == 0 {
            "不限".into()
        } else {
            self.frame_limit.to_string()
        };
        [
            format!(
                "视距  {} 分段 / {} 格",
                self.radius,
                self.radius * engine_core::SECTION_EDGE as u32
            ),
            format!("帧率上限  {fps}"),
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
            format!("界面大小  {}", self.gui_scale.label()),
            "按键绑定".into(),
            "返回".into(),
        ]
    }

    pub fn adjust(&mut self, row: usize, step: i32) {
        match row {
            0 => self.radius = (self.radius as i32 + step).clamp(2, MAX_RADIUS as i32) as u32,
            1 => {
                let index = FRAME_LIMITS
                    .iter()
                    .position(|&value| value == self.frame_limit)
                    .unwrap_or(1) as i32;
                self.frame_limit =
                    FRAME_LIMITS[(index + step).rem_euclid(FRAME_LIMITS.len() as i32) as usize];
            }
            2 => self.flat = !self.flat,
            3 => self.expanded_probe = !self.expanded_probe,
            GUI_SCALE_ROW => self.gui_scale = self.gui_scale.stepped(step),
            _ => (),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Page {
    Pause,
    Video,
    Audio,
    Bindings(KeyMenu),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct KeyMenu {
    pub group: Group,
    pub listening: Option<Control>,
    pub error: Option<BindError>,
}

impl KeyMenu {
    pub fn rows(self) -> [String; 3] {
        [
            format!("分类  {}", self.group.name()),
            "恢复默认按键".into(),
            "返回".into(),
        ]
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
            "点选操作改键，所有世界通用".into()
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
            Page::Bindings(keys) => keys.group.actions().len() + 3,
        }
    }

    pub fn rows(self, video: Video, world: WorldActions) -> Vec<String> {
        match self.page {
            Page::Video => video.labels().into_iter().collect(),
            Page::Bindings(keys) => keys
                .group
                .actions()
                .iter()
                .map(|action| action.name().into())
                .chain(keys.rows())
                .collect(),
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
