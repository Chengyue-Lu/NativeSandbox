use winit::dpi::PhysicalPosition;

use super::{ACTIVE, Canvas, HudVertex, MUTED, TEXT, guide_theme as color};
use crate::{
    catalog::{Edit, Rect, contains},
    launcher::worlds::WorldEntry,
};

pub(crate) const PAGE_SIZE: usize = 5;
const WIDTH: f32 = 720.0;
const HEIGHT: f32 = 454.0;
const LIST: Rect = [28.0, 112.0, 418.0, 208.0];
const DANGER: [f32; 4] = [0.43, 0.15, 0.16, 1.0];
const DANGER_TEXT: [f32; 4] = [1.0, 0.73, 0.70, 1.0];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Field {
    Name,
    Seed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Target {
    World(usize),
    Previous,
    Next,
    Play,
    Create,
    Rename,
    Delete,
    Skin,
    Quit,
    Field(Field),
    Back,
    Confirm,
}

pub(crate) enum Dialog<'a> {
    None,
    Edit {
        name: &'a Edit,
        seed: Option<&'a Edit>,
        focus: Field,
        composition: &'a str,
    },
    Delete {
        name: &'a str,
        confirm_focused: bool,
    },
}

pub(crate) struct View<'a> {
    pub worlds: &'a [WorldEntry],
    pub selected: usize,
    pub first: usize,
    pub skin: &'a str,
    pub notice: &'a str,
    pub dialog: Dialog<'a>,
}

#[derive(Clone, Copy)]
pub(crate) struct Layout {
    origin: [f32; 2],
    scale: f32,
}

impl Layout {
    pub(crate) fn new((w, h): (u32, u32)) -> Self {
        let [w, h] = [w as f32, h as f32];
        let normal = (w / (WIDTH + 40.0)).min(h / (HEIGHT + 32.0)).min(2.15);
        let scale = super::gui_scale(normal)
            .min((w - 16.0) / WIDTH)
            .min((h - 16.0) / HEIGHT);
        Self {
            origin: [(w - WIDTH * scale) / 2.0, (h - HEIGHT * scale) / 2.0],
            scale,
        }
    }

    fn rect(self, [x, y, w, h]: Rect) -> Rect {
        let s = self.scale;
        [self.origin[0] + x * s, self.origin[1] + y * s, w * s, h * s]
    }

    fn row(self, index: usize) -> Rect {
        self.rect([LIST[0], LIST[1] + index as f32 * 42.0, LIST[2], 38.0])
    }

    pub(crate) fn field(self, field: Field) -> Rect {
        self.rect([
            164.0,
            if field == Field::Name { 170.0 } else { 230.0 },
            392.0,
            30.0,
        ])
    }

    pub(crate) fn over_list(self, cursor: PhysicalPosition<f64>) -> bool {
        contains(self.rect(LIST), cursor)
    }

    fn list_buttons(self, view: &View) -> [(Target, Rect, bool); 8] {
        let has_world = view.worlds.get(view.selected).is_some();
        [
            (
                Target::Previous,
                self.rect([28.0, 329.0, 90.0, 26.0]),
                view.first > 0,
            ),
            (
                Target::Next,
                self.rect([356.0, 329.0, 90.0, 26.0]),
                view.first + PAGE_SIZE < view.worlds.len(),
            ),
            (
                Target::Play,
                self.rect([477.0, 138.0, 198.0, 36.0]),
                has_world,
            ),
            (
                Target::Rename,
                self.rect([477.0, 190.0, 94.0, 32.0]),
                has_world,
            ),
            (
                Target::Delete,
                self.rect([581.0, 190.0, 94.0, 32.0]),
                has_world,
            ),
            (Target::Create, self.rect([477.0, 270.0, 198.0, 36.0]), true),
            (Target::Skin, self.rect([28.0, 384.0, 202.0, 32.0]), true),
            (Target::Quit, self.rect([604.0, 384.0, 88.0, 32.0]), true),
        ]
    }

    fn dialog_buttons(self) -> [(Target, Rect); 2] {
        [
            (Target::Back, self.rect([164.0, 290.0, 126.0, 32.0])),
            (Target::Confirm, self.rect([400.0, 290.0, 156.0, 32.0])),
        ]
    }

    pub(crate) fn target_at(self, view: &View, cursor: PhysicalPosition<f64>) -> Option<Target> {
        match view.dialog {
            Dialog::None => {
                for index in 0..PAGE_SIZE.min(view.worlds.len().saturating_sub(view.first)) {
                    if contains(self.row(index), cursor) {
                        return Some(Target::World(view.first + index));
                    }
                }
                self.list_buttons(view)
                    .into_iter()
                    .find(|&(_, rect, enabled)| enabled && contains(rect, cursor))
                    .map(|(target, _, _)| target)
            }
            Dialog::Edit { seed, .. } => {
                if contains(self.field(Field::Name), cursor) {
                    Some(Target::Field(Field::Name))
                } else if seed.is_some() && contains(self.field(Field::Seed), cursor) {
                    Some(Target::Field(Field::Seed))
                } else {
                    self.dialog_target(cursor)
                }
            }
            Dialog::Delete { .. } => self.dialog_target(cursor),
        }
    }

    fn dialog_target(self, cursor: PhysicalPosition<f64>) -> Option<Target> {
        self.dialog_buttons()
            .into_iter()
            .find(|&(_, rect)| contains(rect, cursor))
            .map(|(target, _)| target)
    }
}

fn caption(canvas: &mut Canvas, [x, y, w, h]: Rect, scale: f32, text: &str, tint: [f32; 4]) {
    canvas.scale = scale;
    canvas.catalog_text([x, y, w, h], text, tint);
}

fn button(
    canvas: &mut Canvas,
    rect @ [x, y, w, h]: Rect,
    label: &str,
    fill: [f32; 4],
    tint: [f32; 4],
) {
    canvas.soft_rect(rect, 3.0 * canvas.scale, fill);
    let width = canvas.text_width(label);
    let padding = 8.0 * canvas.scale;
    canvas.catalog_text(
        [
            x + ((w - width) / 2.0).max(padding),
            y + (h - 9.0 * canvas.scale) / 2.0,
            w - 2.0 * padding,
            h,
        ],
        label,
        tint,
    );
}

fn edit_field(
    canvas: &mut Canvas,
    rect: Rect,
    edit: &Edit,
    active: bool,
    composition: &str,
    placeholder: &str,
) {
    let s = canvas.scale;
    let mut display = edit.text.clone();
    if active && !composition.is_empty() {
        if edit.all_selected {
            display.clear();
        }
        display.insert_str(if edit.all_selected { 0 } else { edit.caret }, composition);
    }
    let caret = if active {
        Some(if edit.all_selected && !composition.is_empty() {
            composition.len()
        } else {
            edit.caret + composition.len()
        })
    } else {
        None
    };
    canvas.catalog_field(
        rect,
        &display,
        caret,
        edit.all_selected && composition.is_empty(),
        s,
    );
    if display.is_empty() {
        canvas.catalog_text(
            [
                rect[0] + 11.0 * s,
                rect[1] + 10.0 * s,
                rect[2] - 22.0 * s,
                rect[3],
            ],
            placeholder,
            MUTED,
        );
    }
}

pub(crate) fn draw(
    size: (u32, u32),
    view: &View,
    cursor: Option<PhysicalPosition<f64>>,
) -> Vec<HudVertex> {
    let layout = Layout::new(size);
    let s = layout.scale;
    let hover = cursor.and_then(|cursor| layout.target_at(view, cursor));
    let mut canvas = Canvas {
        size: [size.0 as f32, size.1 as f32],
        vertices: Vec::new(),
        scale: s,
    };
    canvas.rect(0.0, 0.0, size.0 as f32, size.1 as f32, color::BACKDROP);
    canvas.soft_rect(layout.rect([0.0, 0.0, WIDTH, HEIGHT]), 8.0 * s, color::LINE);
    canvas.soft_rect(
        layout.rect([1.0, 1.0, WIDTH - 2.0, HEIGHT - 2.0]),
        7.0 * s,
        color::BOARD,
    );
    caption(
        &mut canvas,
        layout.rect([28.0, 22.0, 440.0, 36.0]),
        2.25 * s,
        "Native Sandbox",
        TEXT,
    );
    caption(
        &mut canvas,
        layout.rect([28.0, 54.0, 360.0, 16.0]),
        1.16 * s,
        "T0 石器时代  ·  T1 农耕时代",
        ACTIVE,
    );
    let [x, y, w, h] = layout.rect([28.0, 77.0, 664.0, 1.0]);
    canvas.rect(x, y, w, h, color::LINE);

    caption(
        &mut canvas,
        layout.rect([28.0, 91.0, 240.0, 20.0]),
        1.2 * s,
        "我的世界",
        TEXT,
    );
    let count = format!("{} 个世界", view.worlds.len());
    caption(
        &mut canvas,
        layout.rect([365.0, 93.0, 81.0, 16.0]),
        s,
        &count,
        MUTED,
    );
    canvas.soft_rect(layout.rect(LIST), 4.0 * s, color::RECESS);
    canvas.soft_rect(
        layout.rect([463.0, 112.0, 229.0, 243.0]),
        4.0 * s,
        color::PANEL,
    );

    if view.worlds.is_empty() {
        caption(
            &mut canvas,
            layout.rect([49.0, 195.0, 375.0, 20.0]),
            1.3 * s,
            "还没有保存的世界",
            TEXT,
        );
        caption(
            &mut canvas,
            layout.rect([49.0, 222.0, 375.0, 20.0]),
            s,
            "创建世界开始游玩",
            MUTED,
        );
    }
    for (i, world) in view
        .worlds
        .iter()
        .skip(view.first)
        .take(PAGE_SIZE)
        .enumerate()
    {
        let index = view.first + i;
        let [x, y, w, h] = layout.row(i);
        let selected = index == view.selected;
        let fill = if selected || hover == Some(Target::World(index)) {
            color::SELECTED
        } else {
            color::SURFACE
        };
        canvas.soft_rect([x, y, w, h], 3.0 * s, fill);
        if selected {
            canvas.rect(x, y + 4.0 * s, 3.0 * s, h - 8.0 * s, color::COMPLETE);
        }
        caption(
            &mut canvas,
            [x + 13.0 * s, y + 6.0 * s, w - 26.0 * s, h],
            1.22 * s,
            &world.name,
            TEXT,
        );
        caption(
            &mut canvas,
            [x + 13.0 * s, y + 23.0 * s, w - 26.0 * s, h],
            0.90 * s,
            &world.last_saved(),
            MUTED,
        );
    }
    if view.worlds.len() > PAGE_SIZE {
        caption(
            &mut canvas,
            layout.rect([174.0, 337.0, 150.0, 18.0]),
            s,
            &format!(
                "{}–{} / {}",
                view.first + 1,
                (view.first + PAGE_SIZE).min(view.worlds.len()),
                view.worlds.len()
            ),
            MUTED,
        );
    }

    canvas.scale = 1.08 * s;
    for (target, rect, enabled) in layout.list_buttons(view) {
        if matches!(target, Target::Previous | Target::Next) && view.worlds.len() <= PAGE_SIZE {
            continue;
        }
        let skin;
        let label = match target {
            Target::Previous => "上一页",
            Target::Next => "下一页",
            Target::Play => "进入世界",
            Target::Rename => "重命名",
            Target::Delete => "删除世界",
            Target::Create => "新建世界",
            Target::Skin => {
                skin = format!("皮肤  {}", view.skin);
                &skin
            }
            Target::Quit => "退出游戏",
            _ => unreachable!(),
        };
        let fill = if !enabled {
            color::RECESS
        } else if hover == Some(target) {
            color::ROUTE
        } else if target == Target::Play || target == Target::Create && view.worlds.is_empty() {
            color::SELECTED
        } else {
            color::SURFACE
        };
        let tint = if !enabled {
            MUTED
        } else if target == Target::Delete {
            DANGER_TEXT
        } else {
            TEXT
        };
        button(&mut canvas, rect, label, fill, tint);
    }
    canvas.scale = s;
    if matches!(view.dialog, Dialog::None) {
        let footer = if view.notice.is_empty() {
            if view.worlds.is_empty() {
                "Enter 新建"
            } else {
                "双击或 Enter 进入    F2 重命名    Delete 删除"
            }
        } else {
            view.notice
        };
        caption(
            &mut canvas,
            layout.rect([28.0, 430.0, 664.0, 18.0]),
            0.96 * s,
            footer,
            if view.notice.is_empty() {
                MUTED
            } else {
                ACTIVE
            },
        );
    }

    if !matches!(view.dialog, Dialog::None) {
        canvas.rect(
            0.0,
            0.0,
            size.0 as f32,
            size.1 as f32,
            [0.0, 0.0, 0.0, 0.63],
        );
        canvas.soft_rect(
            layout.rect([140.0, 96.0, 440.0, 277.0]),
            5.0 * s,
            color::COMPLETE,
        );
        canvas.soft_rect(
            layout.rect([141.0, 97.0, 438.0, 275.0]),
            4.0 * s,
            color::BOARD,
        );
        let (title, confirm, destructive, focus_delete) = match view.dialog {
            Dialog::Edit {
                name,
                seed,
                focus,
                composition,
            } => {
                caption(
                    &mut canvas,
                    layout.rect([164.0, 151.0, 360.0, 18.0]),
                    s,
                    "世界名称",
                    TEXT,
                );
                edit_field(
                    &mut canvas,
                    layout.field(Field::Name),
                    name,
                    focus == Field::Name,
                    if focus == Field::Name {
                        composition
                    } else {
                        ""
                    },
                    "输入世界名称",
                );
                if let Some(seed) = seed {
                    caption(
                        &mut canvas,
                        layout.rect([164.0, 211.0, 360.0, 18.0]),
                        s,
                        "世界种子",
                        TEXT,
                    );
                    edit_field(
                        &mut canvas,
                        layout.field(Field::Seed),
                        seed,
                        focus == Field::Seed,
                        if focus == Field::Seed {
                            composition
                        } else {
                            ""
                        },
                        "留空随机",
                    );
                    ("新建世界", "创建并进入", false, false)
                } else {
                    ("重命名世界", "保存名称", false, false)
                }
            }
            Dialog::Delete {
                name,
                confirm_focused,
            } => {
                caption(
                    &mut canvas,
                    layout.rect([164.0, 175.0, 392.0, 32.0]),
                    1.35 * s,
                    name,
                    TEXT,
                );
                caption(
                    &mut canvas,
                    layout.rect([164.0, 219.0, 392.0, 32.0]),
                    1.04 * s,
                    "此操作将永久删除存档，无法恢复。",
                    MUTED,
                );
                ("删除世界？", "永久删除", true, confirm_focused)
            }
            Dialog::None => unreachable!(),
        };
        caption(
            &mut canvas,
            layout.rect([164.0, 115.0, 392.0, 30.0]),
            1.62 * s,
            title,
            TEXT,
        );
        canvas.scale = 1.08 * s;
        for (target, rect) in layout.dialog_buttons() {
            let focused = focus_delete == (target == Target::Confirm) && destructive;
            let fill = if target == Target::Confirm && destructive {
                if hover == Some(target) || focused {
                    DANGER
                } else {
                    [0.27, 0.09, 0.11, 1.0]
                }
            } else if hover == Some(target) || target == Target::Confirm || focused {
                color::SELECTED
            } else {
                color::SURFACE
            };
            button(
                &mut canvas,
                rect,
                if target == Target::Confirm {
                    confirm
                } else {
                    "取消"
                },
                fill,
                TEXT,
            );
        }
        let notice = if !view.notice.is_empty() {
            view.notice
        } else if destructive {
            "Esc 取消    Tab 切换按钮"
        } else {
            "Enter 确认    Esc 返回"
        };
        caption(
            &mut canvas,
            layout.rect([164.0, 344.0, 392.0, 17.0]),
            0.95 * s,
            notice,
            if view.notice.is_empty() {
                MUTED
            } else {
                DANGER_TEXT
            },
        );
    }
    canvas.vertices
}
