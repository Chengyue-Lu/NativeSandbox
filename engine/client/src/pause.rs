use std::{fs, io, path::Path, time::Duration};

use serde::{Deserialize, Serialize};

use crate::view::MAX_RADIUS;

const FILE: &str = "worlds/demo-video.json";
const FRAME_LIMITS: [u16; 4] = [30, 60, 120, 0];
pub(crate) const ENTRY_RADIUS: u32 = 16;
pub(crate) const SETTINGS_BACK: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Video {
    pub radius: u32,
    pub frame_limit: u16,
    pub flat: bool,
    pub expanded_probe: bool,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            radius: ENTRY_RADIUS,
            frame_limit: 60,
            flat: false,
            expanded_probe: false,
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
            _ => (),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Menu {
    pub settings: bool,
    pub selected: usize,
    pub restore_capture: bool,
}

impl Menu {
    pub fn len(self, can_return: bool) -> usize {
        if self.settings {
            SETTINGS_BACK + 1
        } else {
            2 + usize::from(can_return)
        }
    }

    pub fn rows(self, video: Video, can_return: bool) -> Vec<String> {
        if self.settings {
            return video.labels().into_iter().collect();
        }
        let mut rows = vec!["继续游戏".into(), "设置".into()];
        if can_return {
            rows.push("保存并返回主界面".into());
        }
        rows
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
}
