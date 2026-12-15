use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

use serde::{Deserialize, Serialize};
use winit::{event::MouseButton, keyboard::KeyCode};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Control {
    Forward,
    Backward,
    Left,
    Right,
    Jump,
    Sprint,
    Sneak,
    Mine,
    Use,
    Inventory,
    Backpack,
    Drop,
    DiscardWater,
    SwapHands,
    Map,
    Handbook,
    Obtain,
    Uses,
    Climate,
    Perspective,
    ChefTurn,
    ChefBrush,
    ChefCut,
}

impl Control {
    pub const COUNT: usize = Self::TABLE.len();
    const TABLE: [(Self, Button, &'static str); 23] = {
        use Button::{Key, Mouse};
        use Control::*;
        use KeyCode::*;
        [
            (Forward, Key(KeyW), "前进"),
            (Backward, Key(KeyS), "后退"),
            (Left, Key(KeyA), "向左"),
            (Right, Key(KeyD), "向右"),
            (Jump, Key(Space), "跳跃"),
            (Sprint, Key(ControlLeft), "疾跑"),
            (Sneak, Key(ShiftLeft), "潜行"),
            (Mine, Mouse(MouseButton::Left), "采掘与攻击"),
            (Use, Mouse(MouseButton::Right), "使用与交互"),
            (Inventory, Key(KeyE), "背包"),
            (Backpack, Key(KeyB), "快捷打开背包"),
            (Drop, Key(KeyQ), "丢弃物品"),
            (DiscardWater, Key(Delete), "倒掉容器里的水"),
            (SwapHands, Key(KeyF), "切换主副手"),
            (Map, Key(KeyM), "大地图"),
            (Handbook, Key(KeyL), "任务书"),
            (Obtain, Key(KeyR), "图鉴获取"),
            (Uses, Key(KeyU), "图鉴用途"),
            (Climate, Key(Tab), "环境与状态"),
            (Perspective, Key(F11), "切换视角"),
            (ChefTurn, Key(KeyZ), "厨具翻面"),
            (ChefBrush, Key(KeyX), "料理刷酱"),
            (ChefCut, Key(KeyC), "切配落刀"),
        ]
    };

    pub fn from_index(index: usize) -> Option<Self> {
        Self::TABLE.get(index).map(|&(control, _, _)| control)
    }

    pub fn name(self) -> &'static str {
        Self::TABLE[self as usize].2
    }

    pub fn is_movement(self) -> bool {
        (self as usize) <= Self::Sneak as usize
    }

    pub fn is_world_button(self) -> bool {
        matches!(self, Self::Mine | Self::Use)
    }

    fn base(self) -> Button {
        Self::TABLE[self as usize].1
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Button {
    Key(KeyCode),
    Mouse(MouseButton),
}

pub(crate) fn canonical(key: KeyCode) -> KeyCode {
    match key {
        KeyCode::ControlRight => KeyCode::ControlLeft,
        KeyCode::ShiftRight => KeyCode::ShiftLeft,
        _ => key,
    }
}

impl Button {
    fn canonical(self) -> Self {
        match self {
            Self::Key(key) => Self::Key(canonical(key)),
            _ => self,
        }
    }

    fn allowed(self, control: Control) -> bool {
        match self {
            Self::Mouse(_) => control.is_world_button(),
            Self::Key(KeyCode::ShiftLeft | KeyCode::ControlLeft) => control.is_movement(),
            Self::Key(KeyCode::KeyC) => control == Control::ChefCut,
            Self::Key(KeyCode::KeyB) => control == Control::Backpack,
            Self::Key(KeyCode::Delete) => control == Control::DiscardWater,
            Self::Key(key) => {
                // Fixed navigation, item slots, and development shortcuts remain available.
                let name = format!("{key:?}");
                matches!(key, KeyCode::Tab | KeyCode::Space | KeyCode::F11)
                    || name.len() == 4
                        && name.starts_with("Key")
                        && !matches!(
                            key,
                            KeyCode::KeyC
                                | KeyCode::KeyG
                                | KeyCode::KeyH
                                | KeyCode::KeyP
                                | KeyCode::KeyV
                                | KeyCode::KeyX
                                | KeyCode::KeyZ
                        )
            }
        }
    }

    fn label(self) -> String {
        match self {
            Self::Key(KeyCode::ControlLeft) => "Ctrl".into(),
            Self::Key(KeyCode::ShiftLeft) => "Shift".into(),
            Self::Key(key) => {
                let name = format!("{key:?}");
                name.strip_prefix("Key").unwrap_or(&name).to_owned()
            }
            Self::Mouse(button) => match button {
                MouseButton::Left => "鼠标左键",
                MouseButton::Right => "鼠标右键",
                MouseButton::Middle => "鼠标中键",
                MouseButton::Back => "鼠标侧键 1",
                MouseButton::Forward => "鼠标侧键 2",
                MouseButton::Other(n) => return format!("鼠标键 {n}"),
            }
            .into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BindError {
    Reserved,
    UsedBy(Control),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(from = "BTreeMap<Control, Button>", into = "BTreeMap<Control, Button>")]
pub(crate) struct Bindings([Button; Control::TABLE.len()]);

impl Default for Bindings {
    fn default() -> Self {
        Self(Control::TABLE.map(|(_, button, _)| button))
    }
}

impl From<BTreeMap<Control, Button>> for Bindings {
    fn from(overrides: BTreeMap<Control, Button>) -> Self {
        let mut bindings = Self::default();
        for (control, button) in overrides {
            let button = button.canonical();
            if button.allowed(control) {
                bindings.0[control as usize] = button;
            }
        }
        if bindings.0.into_iter().collect::<BTreeSet<_>>().len() != Control::TABLE.len() {
            return Self::default();
        }
        bindings
    }
}

impl From<Bindings> for BTreeMap<Control, Button> {
    fn from(bindings: Bindings) -> Self {
        Control::TABLE
            .into_iter()
            .filter_map(|(control, default, _)| {
                let button = bindings.button(control);
                (button != default).then_some((control, button))
            })
            .collect()
    }
}

impl Bindings {
    pub fn button(self, control: Control) -> Button {
        self.0[control as usize]
    }

    pub fn caption(self, control: Control) -> String {
        self.button(control).label()
    }

    pub fn world_prompt(self, text: &str) -> Cow<'_, str> {
        let mut prompt = Cow::Borrowed(text);
        for (action, default) in [(Control::Mine, "左键"), (Control::Use, "右键")] {
            if self.button(action) != action.base() && prompt.contains(default) {
                prompt =
                    Cow::Owned(prompt.replace(default, &format!(" {} ", self.caption(action))));
            }
        }
        prompt
    }

    pub fn control(self, button: Button) -> Option<Control> {
        let button = button.canonical();
        Control::TABLE
            .iter()
            .find_map(|&(control, _, _)| (self.button(control) == button).then_some(control))
    }

    pub fn bind(&mut self, control: Control, button: Button) -> Result<(), BindError> {
        let button = button.canonical();
        if let Some(owner) = self.control(button) {
            return if owner == control {
                Ok(())
            } else {
                Err(BindError::UsedBy(owner))
            };
        }
        if !button.allowed(control) {
            return Err(BindError::Reserved);
        }
        self.0[control as usize] = button;
        Ok(())
    }

    // The established shortcut dispatcher also receives events from on-screen buttons.
    // Translate physical keys at the window boundary, keeping text editors on raw keys.
    pub fn shortcut(self, key: KeyCode) -> Option<KeyCode> {
        if let Some(control) = self.control(Button::Key(key)) {
            if !control.is_movement()
                && let Button::Key(key) = control.base()
            {
                return Some(key);
            }
            return None;
        }
        (!Control::TABLE
            .iter()
            .any(|&(control, default, _)| !control.is_movement() && default == Button::Key(key)))
        .then_some(key)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Group {
    Movement,
    Items,
    Panels,
    Kitchen,
}

impl Group {
    pub const ALL: [Self; 4] = [Self::Movement, Self::Items, Self::Panels, Self::Kitchen];

    pub fn actions(self) -> &'static [Control] {
        use Control::*;
        match self {
            Self::Movement => &[Forward, Backward, Left, Right, Jump, Sprint, Sneak],
            Self::Items => &[
                Mine,
                Use,
                Inventory,
                Backpack,
                Drop,
                DiscardWater,
                SwapHands,
            ],
            Self::Panels => &[Map, Handbook, Obtain, Uses, Climate, Perspective],
            Self::Kitchen => &[ChefTurn, ChefBrush, ChefCut],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Movement => "移动",
            Self::Items => "交互与物品",
            Self::Panels => "界面与视角",
            Self::Kitchen => "厨房操作",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chef_cut_binding_round_trips_and_goes_back_to_c() {
        let mut keys = Bindings::default();
        assert_eq!(keys.caption(Control::ChefCut), "C");
        keys.bind(Control::ChefCut, Button::Key(KeyCode::KeyJ))
            .unwrap();
        let mut keys = Bindings::from(BTreeMap::from(keys));
        assert_eq!(
            keys.control(Button::Key(KeyCode::KeyJ)),
            Some(Control::ChefCut)
        );
        keys.bind(Control::ChefCut, Button::Key(KeyCode::KeyC))
            .unwrap();
        assert_eq!(keys.caption(Control::ChefCut), "C");
    }
    #[test]
    fn rebinds_physical_controls_and_keeps_fixed_keys_out_of_the_assignment() {
        use Button::{Key, Mouse};
        use KeyCode::*;
        let mut controls = Bindings::default();
        assert_eq!(controls.control(Key(ControlRight)), Some(Control::Sprint));
        assert_eq!(
            controls.bind(Control::Handbook, Key(KeyW)),
            Err(BindError::UsedBy(Control::Forward))
        );
        assert_eq!(
            controls.bind(Control::Inventory, Key(Escape)),
            Err(BindError::Reserved)
        );
        assert_eq!(
            controls.bind(Control::Use, Mouse(MouseButton::Left)),
            Err(BindError::UsedBy(Control::Mine))
        );
        controls.bind(Control::Forward, Key(KeyI)).unwrap();
        controls.bind(Control::Handbook, Key(KeyW)).unwrap();
        controls.bind(Control::Uses, Key(KeyJ)).unwrap();
        controls.bind(Control::Use, Key(KeyK)).unwrap();
        assert_eq!(controls.control(Key(Delete)), Some(Control::DiscardWater));
        controls.bind(Control::DiscardWater, Key(KeyY)).unwrap();
        assert_eq!(controls.shortcut(KeyY), Some(Delete));
        assert_eq!(controls.shortcut(Delete), None);
        controls
            .bind(Control::Mine, Mouse(MouseButton::Middle))
            .unwrap();
        assert_eq!(controls.shortcut(KeyW), Some(KeyL));
        assert_eq!(controls.shortcut(KeyL), None);
        assert_eq!(controls.shortcut(KeyJ), Some(KeyU));
        assert_eq!(controls.shortcut(KeyK), None);
        assert_eq!(controls.shortcut(Escape), Some(Escape));
        assert_eq!(controls.caption(Control::Mine), "鼠标中键");
        assert_eq!(
            serde_json::from_str::<Bindings>(&serde_json::to_string(&controls).unwrap()).unwrap(),
            controls
        );
    }
}
