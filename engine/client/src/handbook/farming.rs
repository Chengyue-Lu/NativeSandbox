use engine_core::{Game, StoneAgeProgress, content::Item};
use winit::{dpi::PhysicalPosition, keyboard::KeyCode};

use super::{ACTIVE, Canvas, Layout, Rect, TEXT, TaskFrame, button, inside, theme, wrapped};

#[path = "farming_cards.rs"]
mod cards;
use cards::GROUPS;

struct Group {
    title: &'static str,
    glyph: &'static str,
    cards: &'static [Card],
}

struct Card {
    title: &'static str,
    condition: &'static str,
    steps: &'static str,
    obtain: &'static str,
    uses: &'static str,
    frame: TaskFrame,
    proof: Proof,
    item: Option<Item>,
}

#[derive(Clone, Copy)]
enum Proof {
    Pending,
    Harvest,
    Sow,
    Ore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    Group(usize),
    Card(usize, usize),
    Guide(bool),
    Back,
}

#[derive(Default)]
pub(crate) struct View {
    group: usize,
    card: Option<usize>,
    guide: Option<bool>,
}

impl View {
    pub(crate) fn apply(&mut self, pick: Pick) {
        match pick {
            Pick::Group(group) => {
                self.group = group;
                self.card = None;
            }
            Pick::Card(group, card) => {
                self.group = group;
                self.card = Some(card);
            }
            Pick::Guide(uses) => {
                self.guide = Some(uses);
                return;
            }
            Pick::Back if self.guide.is_some() => {}
            Pick::Back => self.card = None,
        }
        self.guide = None;
    }

    pub(super) fn key(&mut self, key: KeyCode) -> bool {
        if self.card.is_none() {
            return false;
        }
        match key {
            KeyCode::Escape | KeyCode::Backspace => self.apply(Pick::Back),
            KeyCode::KeyR => self.apply(Pick::Guide(false)),
            KeyCode::KeyU => self.apply(Pick::Guide(true)),
            KeyCode::KeyL | KeyCode::F5 => return false,
            _ => {}
        }
        true
    }

    pub(super) fn modal_open(&self) -> bool {
        self.card.is_some()
    }

    pub(super) fn click(&self, layout: &Layout, cursor: PhysicalPosition<f64>) -> Option<Pick> {
        if self.modal_open() {
            if inside(layout.back(), cursor) || !inside(layout.detail, cursor) {
                return Some(Pick::Back);
            }
            return [false, true]
                .into_iter()
                .find(|&uses| inside(guide_button(layout, uses), cursor))
                .map(Pick::Guide);
        }
        for (index, (group, card)) in graduation_cards().enumerate() {
            if inside(layout.graduation(index), cursor) {
                return Some(Pick::Card(group, card));
            }
        }
        for index in 0..GROUPS.len() {
            if inside(group_tile(layout, index), cursor) {
                return Some(Pick::Group(index));
            }
        }
        (0..GROUPS[self.group].cards.len())
            .find(|&index| inside(card_tile(layout, index), cursor))
            .map(|index| Pick::Card(self.group, index))
    }
}

fn graduation_cards() -> impl Iterator<Item = (usize, usize)> {
    GROUPS.iter().enumerate().flat_map(|(g, group)| {
        group.cards.iter().enumerate().filter_map(move |(c, card)| {
            matches!(card.frame, TaskFrame::Graduation).then_some((g, c))
        })
    })
}

pub(super) fn graduation_progress(game: &Game, progress: &StoneAgeProgress) -> (usize, usize) {
    graduation_cards().fold((0, 0), |(done, total), (group, card)| {
        let achieved = status(GROUPS[group].cards[card].proof, game, progress) == Some(true);
        (done + usize::from(achieved), total + 1)
    })
}

fn group_tile(layout: &Layout, index: usize) -> Rect {
    let [x, y, w, _] = layout.board;
    let s = layout.scale;
    let pitch = (w - 18.0 * s) / 3.0;
    [
        x + 9.0 * s + (index % 3) as f32 * pitch,
        y + (12.0 + (index / 3) as f32 * 29.0) * s,
        pitch - 5.0 * s,
        24.0 * s,
    ]
}

fn card_tile(layout: &Layout, index: usize) -> Rect {
    let [x, y, w, h] = layout.board;
    let s = layout.scale;
    let pitch = (w - 18.0 * s) / 3.0;
    let height = ((h - 116.0 * s) / 5.0).min(45.0 * s);
    [
        x + 9.0 * s + (index % 3) as f32 * pitch,
        y + 77.0 * s + (index / 3) as f32 * height,
        pitch - 5.0 * s,
        height - 4.0 * s,
    ]
}

fn guide_button(layout: &Layout, uses: bool) -> Rect {
    let [x, y, _, h] = layout.detail;
    let s = layout.scale;
    [
        x + if uses { 122.0 } else { 16.0 } * s,
        y + h - 43.0 * s,
        98.0 * s,
        27.0 * s,
    ]
}

fn status(proof: Proof, game: &Game, progress: &StoneAgeProgress) -> Option<bool> {
    match proof {
        Proof::Pending => None,
        Proof::Harvest => Some(progress.first_harvest.is_some()),
        Proof::Sow => Some(progress.first_sown.is_some()),
        Proof::Ore => Some(
            game.survival()
                .is_some_and(|mode| mode.inventory().count(Item::IronOre) > 0),
        ),
    }
}

pub(super) fn draw(
    canvas: &mut Canvas,
    layout: &Layout,
    view: &View,
    game: &Game,
    progress: &StoneAgeProgress,
) {
    let s = layout.scale;
    let [x, y, _, _] = layout.sidebar;
    canvas.text(x + 10.0 * s, y + 195.0 * s, "T2 交接", ACTIVE);
    for (index, (group, card)) in graduation_cards().enumerate() {
        let item = &GROUPS[group].cards[card];
        button(
            canvas,
            layout.graduation(index),
            item.title,
            status(item.proof, game, progress) == Some(true),
        );
    }
    for (index, group) in GROUPS.iter().enumerate() {
        button(
            canvas,
            group_tile(layout, index),
            group.title,
            index == view.group,
        );
    }
    let group = &GROUPS[view.group];
    for (index, card) in group.cards.iter().enumerate() {
        let area @ [x, y, w, h] = card_tile(layout, index);
        card.frame.draw(canvas, area, card.frame.color());
        card.frame.draw(
            canvas,
            [x + s, y + s, w - 2.0 * s, h - 2.0 * s],
            theme::SURFACE,
        );
        let label_color = if status(card.proof, game, progress) == Some(true) {
            ACTIVE
        } else {
            TEXT
        };
        wrapped(
            canvas,
            [x + 7.0 * s, y + 5.0 * s, w - 12.0 * s, 0.0],
            card.title,
            label_color,
        );
    }
    button(
        canvas,
        layout.action(true),
        if progress.first_sown.is_some() {
            "定位第一块田"
        } else {
            "打开农作物支线"
        },
        true,
    );
    if let Some(index) = view.card {
        draw_detail(
            canvas,
            layout,
            view,
            &group.cards[index],
            group.glyph,
            game,
            progress,
        );
    }
}

fn draw_detail(
    canvas: &mut Canvas,
    layout: &Layout,
    view: &View,
    card: &Card,
    glyph: &str,
    game: &Game,
    progress: &StoneAgeProgress,
) {
    let area @ [x, y, w, h] = layout.detail;
    let s = layout.scale;
    canvas.rect(
        0.0,
        0.0,
        layout.width,
        layout.height,
        [0.003, 0.006, 0.012, 0.70],
    );
    card.frame.draw(
        canvas,
        [x - 2.0 * s, y - 2.0 * s, w + 4.0 * s, h + 4.0 * s],
        card.frame.color(),
    );
    canvas.guide_panel(area, [0.02, 0.031, 0.054, 1.0], 0.035);
    button(
        canvas,
        layout.back(),
        if view.guide.is_some() {
            "返回"
        } else {
            "关闭"
        },
        false,
    );
    let icon = [x + 16.0 * s, y + 13.0 * s, 27.0 * s, 27.0 * s];
    if let Some(item) = card.item {
        canvas.catalog_icon(icon, item);
    } else {
        canvas.soft_rect(icon, 4.0 * s, theme::SELECTED);
        canvas.text(icon[0] + 7.0 * s, icon[1] + 7.0 * s, glyph, ACTIVE);
    }
    canvas.scale = 1.3 * s;
    canvas.text(x + 53.0 * s, y + 20.0 * s, card.title, TEXT);
    canvas.scale = s;
    let left = x + 16.0 * s;
    let width = w - 32.0 * s;
    let (label, body) = match view.guide {
        Some(false) => ("获取  图鉴占位", card.obtain),
        Some(true) => ("用途  图鉴占位", card.uses),
        None => {
            let status = match status(card.proof, game, progress) {
                None => "玩法待接入",
                Some(true) => "已完成",
                Some(false) => "待完成",
            };
            canvas.text(left, y + 57.0 * s, status, ACTIVE);
            if !card.condition.is_empty() {
                canvas.text(left, y + 86.0 * s, "完成条件", ACTIVE);
                wrapped(
                    canvas,
                    [left, y + 107.0 * s, width, 0.0],
                    card.condition,
                    TEXT,
                );
            }
            ("操作指引", card.steps)
        }
    };
    let guide_y = y + if view.guide.is_some() { 69.0 } else { 166.0 } * s;
    canvas.text(left, guide_y, label, ACTIVE);
    wrapped(canvas, [left, guide_y + 23.0 * s, width, 0.0], body, TEXT);
    button(
        canvas,
        guide_button(layout, false),
        "R  查获取",
        view.guide == Some(false),
    );
    button(
        canvas,
        guide_button(layout, true),
        "U  查用途",
        view.guide == Some(true),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn center(area: Rect) -> PhysicalPosition<f64> {
        PhysicalPosition::new(
            (area[0] + area[2] * 0.5) as f64,
            (area[1] + area[3] * 0.5) as f64,
        )
    }

    #[test]
    fn every_card_and_sidebar_goal_can_be_opened() {
        assert_eq!(graduation_cards().count(), 4);
        for size in [(640, 480), (900, 570), (1280, 720)] {
            let layout = Layout::new(size);
            for (index, group) in GROUPS.iter().enumerate() {
                let mut view = View::default();
                let choice = view.click(&layout, center(group_tile(&layout, index)));
                assert_eq!(choice, Some(Pick::Group(index)));
                view.apply(choice.unwrap());
                for card in 0..group.cards.len() {
                    assert_eq!(
                        view.click(&layout, center(card_tile(&layout, card))),
                        Some(Pick::Card(index, card)),
                    );
                }
            }
            for (index, (group, card)) in graduation_cards().enumerate() {
                assert_eq!(
                    View::default().click(&layout, center(layout.graduation(index))),
                    Some(Pick::Card(group, card)),
                );
            }
        }
    }

    #[test]
    fn guide_returns_to_the_same_card_before_closing_it() {
        let layout = Layout::new((900, 570));
        let mut view = View::default();
        view.apply(Pick::Card(2, 1));
        assert_eq!(
            view.click(&layout, center(guide_button(&layout, false))),
            Some(Pick::Guide(false)),
        );
        assert!(view.key(KeyCode::KeyR));
        assert_eq!(view.guide, Some(false));
        assert!(view.key(KeyCode::KeyU));
        assert_eq!(view.guide, Some(true));
        assert!(view.key(KeyCode::Escape));
        assert_eq!(view.guide, None);
        assert_eq!(view.card, Some(1));
        assert_eq!(view.group, 2);
        assert!(view.key(KeyCode::Escape));
        assert!(!view.modal_open());
    }
}
