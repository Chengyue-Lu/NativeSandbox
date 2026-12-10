use engine_core::{StoneAgeProgress, StoneAgeTask, content::Item};
use winit::{dpi::PhysicalPosition, keyboard::KeyCode};

use super::{ACTIVE, Canvas, MUTED, PANEL, TEXT, inside, overlay_scale, recipe_panel};

#[derive(Default)]
pub(crate) struct View {
    pub selected: StoneAgeTask,
    pub detail: bool,
    pub favorites_only: bool,
    pub return_to_capture: bool,
}

impl View {
    fn visible<'a>(
        &self,
        progress: &'a StoneAgeProgress,
    ) -> impl Iterator<Item = StoneAgeTask> + use<'a> {
        let favorites_only = self.favorites_only;
        StoneAgeTask::ALL
            .into_iter()
            .filter(move |&task| !favorites_only || progress.favorite(task))
    }

    pub fn current(&self, progress: &StoneAgeProgress) -> Option<StoneAgeTask> {
        if !self.favorites_only || progress.favorite(self.selected) {
            Some(self.selected)
        } else {
            self.visible(progress).next()
        }
    }

    pub fn move_selection(&mut self, progress: &StoneAgeProgress, forward: bool) {
        let mut previous = None;
        let mut found = false;
        let current = self.current(progress);
        for task in self.visible(progress) {
            if Some(task) == current {
                found = true;
                if !forward {
                    if let Some(previous) = previous {
                        self.selected = previous;
                    }
                    return;
                }
            } else if found {
                self.selected = task;
                return;
            }
            previous = Some(task);
        }
    }

    pub fn toggle_filter(&mut self, progress: &StoneAgeProgress) {
        self.favorites_only = !self.favorites_only;
        self.detail = false;
        if let Some(task) = self.current(progress) {
            self.selected = task;
        }
    }
}

pub(crate) enum Click {
    Card(StoneAgeTask),
    Key(KeyCode),
    Inside,
}

struct Layout {
    panel: [f32; 4],
    scale: f32,
}

impl Layout {
    fn new([width, height]: [f32; 2]) -> Self {
        let scale = overlay_scale(width).min(((height - 24.0) / 212.0).max(0.5));
        let [x, panel_width] = recipe_panel(width, scale);
        Self {
            panel: [x, 12.0, panel_width, 212.0 * scale],
            scale,
        }
    }

    fn row(&self, index: usize) -> [f32; 4] {
        let [x, y, width, _] = self.panel;
        let s = self.scale;
        [
            x + 8.0 * s,
            y + (23.0 + 11.4 * index as f32) * s,
            width - 16.0 * s,
            10.8 * s,
        ]
    }
}

pub(crate) fn click_at(
    (width, height): (u32, u32),
    cursor: PhysicalPosition<f64>,
    view: &View,
    progress: &StoneAgeProgress,
) -> Option<Click> {
    let layout = Layout::new([width as f32, height as f32]);
    if !inside(layout.panel, cursor) {
        return None;
    }
    let [x, y, width, _] = layout.panel;
    let s = layout.scale;
    let point = [(cursor.x as f32 - x) / s, (cursor.y as f32 - y) / s];
    if point[1] < 23.0 && point[0] > width / s - 85.0 {
        return Some(Click::Key(if view.detail {
            KeyCode::Backspace
        } else {
            KeyCode::KeyV
        }));
    }
    if view.detail {
        if (164.0..=185.0).contains(&point[1])
            && view
                .current(progress)
                .is_some_and(|task| detail_action(task, progress).is_some())
        {
            return Some(Click::Key(KeyCode::Enter));
        }
    } else if let Some(task) = view
        .visible(progress)
        .enumerate()
        .find_map(|(index, task)| inside(layout.row(index), cursor).then_some(task))
    {
        return Some(Click::Card(task));
    }
    Some(
        if point[1] >= 188.0 && point[1] < 202.0 && point[0] < 78.0 {
            Click::Key(KeyCode::KeyB)
        } else {
            Click::Inside
        },
    )
}

fn title(task: StoneAgeTask) -> &'static str {
    use StoneAgeTask::*;
    match task {
        Tool => "Make a small stone tool",
        Workbench => "Carve a workbench",
        Water => "Boil your first cup of water",
        Meal => "Collect a hot meal",
        SeedTrip => "Bring back a wild seed",
        Pottery => "Fire your first vessel",
        Sowing => "Plant your first crop",
        Farming => "Look at water in your field",
        Fishing => "Catch a fish with a spear",
        Pen => "Bring an animal into a pen",
        Charcoal => "Make charcoal",
        Refractory => "Fire refractory bricks",
        SeedSaving => "Save soybean seed",
        FruitPlate => "Prepare a fruit plate",
        Crossbreeding => "记录一次配种",
    }
}

fn steps(task: StoneAgeTask) -> &'static [&'static str] {
    use StoneAgeTask::*;
    match task {
        Tool => &[
            "Break leaves for sticks and cut grass by hand.",
            "Dig sand or gravel for pebbles.",
            "Stack two fibers vertically to make cord.",
            "Put one pebble, stick and cord in the 2 × 2 grid.",
        ],
        Workbench => &[
            "Chop a log with the small stone tool.",
            "Place the log on the ground and use the tool.",
            "Use it again on the peeled log to carve the bench.",
        ],
        Water => &[
            "Carve a wooden cup using a stone knife.",
            "Fill it from a freshwater bank.",
            "Set a pebble in the fire, then add the water cup.",
            "The card completes when the water boils.",
        ],
        Meal => &[
            "Put a potato, fish, egg or mutton on a campfire.",
            "With a clay pot, use water and suitable ingredients.",
            "Take the finished food when it is ready.",
        ],
        SeedTrip => &[
            "Take food and water to a patch of wild crops.",
            "Harvest and pick up a seed. Mark the place on the map.",
            "Carry the seed back within eight blocks of your bench.",
            "Sow it or use a farm table to save seed from soybeans.",
        ],
        Pottery => &[
            "Use five wet adobe blocks around an empty chamber.",
            "Leave the front open. Let the walls dry under cover.",
            "Fire the empty kiln and let it cool to set the walls.",
            "Open the kiln at its mouth to load fuel and a dry vessel.",
            "Fire the batch. Collect it after cooling.",
        ],
        Sowing => &[
            "Use a stone hoe on suitable soil, then sow a seed.",
            "Water nearby helps growth. Rice needs adjacent water.",
        ],
        Farming => &[
            "Start from your first field and kiln in this world.",
            "Compare tilled soil near water and farther from it.",
            "Open Farming after sowing and firing one vessel.",
        ],
        Fishing => &[
            "Bind pebbles and two sticks into a stone fishing spear.",
            "Use it on a freshwater fish within reach.",
            "A cutting board and knife yield pieces for fish stew.",
        ],
        Pen => &[
            "Build a small enclosure with wooden fence and a gate.",
            "Hold wheat for cattle or sheep, or wheat seed for hens.",
            "Let an animal walk through, then close the gate.",
        ],
        Charcoal => &[
            "Excavate a one-block pit with dirt walls and floor.",
            "Add up to four logs, then dry grass. Light and cover it.",
            "Wait for it to cool before taking the charcoal.",
        ],
        Refractory => &[
            "Set a small kiln and dry two unfired bricks.",
            "Fire them together using charcoal at a high heat.",
            "Let the load cool before collecting it.",
        ],
        SeedSaving => &[
            "Make a farm table and set it down at camp.",
            "Place a soybean in its grid and submit a seed order.",
            "Take the finished seed to keep its crop line.",
        ],
        Crossbreeding => &[
            "先用石锄选种，取得同种作物的不同品系。",
            "在农作台按顺序放两份种子，左边为主亲本。",
            "取新种记录配种。栽种采收后，用 Shift 查田间数据。",
        ],
        FruitPlate => &[
            "Open the farm table at camp.",
            "Add a strawberry, carrot and an empty wooden bowl.",
            "Submit a plate and collect it when it is ready.",
        ],
    }
}

fn detail_action(task: StoneAgeTask, progress: &StoneAgeProgress) -> Option<&'static str> {
    match task {
        task if lookup_item(task).is_some() => Some("Enter   Recipes and sources"),
        StoneAgeTask::Farming if progress.complete() => Some("Enter   Open Farming"),
        StoneAgeTask::SeedTrip if progress.foraged_seed().is_some() => {
            Some("Enter   Locate seed source")
        }
        _ => None,
    }
}

pub(crate) fn lookup_item(task: StoneAgeTask) -> Option<Item> {
    use StoneAgeTask::*;
    Some(match task {
        Tool => Item::CrudeStoneTool,
        Workbench => Item::CraftingTable,
        Water => Item::BoiledWaterCup,
        Meal => Item::Porridge,
        Pottery => Item::CeramicJar,
        Sowing => Item::Hoe,
        Fishing => Item::StoneFishingSpear,
        Pen => Item::FenceGate,
        Charcoal => Item::Charcoal,
        Refractory => Item::RefractoryBrick,
        SeedSaving => Item::Seeds,
        FruitPlate => Item::FruitPlate,
        Crossbreeding => Item::FarmTable,
        SeedTrip | Farming => return None,
    })
}

pub(super) fn draw(canvas: &mut Canvas, view: &View, progress: &StoneAgeProgress) {
    let layout = Layout::new(canvas.size);
    let old_scale = canvas.scale;
    let [x, y, width, height] = layout.panel;
    let s = layout.scale;
    canvas.scale = s;
    canvas.rect(x, y, width, height, PANEL);
    let left = x + 8.0 * s;
    let text_width = width - 16.0 * s;
    let current = view.current(progress);
    let text = |canvas: &mut Canvas, top: f32, label: &str, color| {
        canvas.catalog_text([left, y + top * s, text_width, 12.0 * s], label, color);
    };

    if let Some(task) = current.filter(|_| view.detail) {
        text(canvas, 9.0, "Settlement", ACTIVE);
        canvas.text(x + width - 59.0 * s, y + 9.0 * s, "Back", MUTED);
        text(canvas, 26.0, title(task), TEXT);
        text(
            canvas,
            42.0,
            if progress.achieved(task) {
                "Complete"
            } else if matches!(
                task,
                StoneAgeTask::Meal
                    | StoneAgeTask::SeedTrip
                    | StoneAgeTask::Fishing
                    | StoneAgeTask::Pen
                    | StoneAgeTask::Charcoal
                    | StoneAgeTask::Refractory
                    | StoneAgeTask::SeedSaving
                    | StoneAgeTask::FruitPlate
                    | StoneAgeTask::Crossbreeding
            ) {
                "Optional"
            } else if task == StoneAgeTask::Farming {
                "Requires your first crop and vessel"
            } else {
                "In progress"
            },
            ACTIVE,
        );
        let mut top = 62.0;
        for line in steps(task) {
            // At the minimum panel width, wrap on spaces using the same glyph widths as the display.
            let mut row = String::new();
            for word in line.split_ascii_whitespace() {
                if !row.is_empty()
                    && canvas.text_width(&row) + canvas.text_width(word) + 5.0 * s > text_width
                {
                    text(canvas, top, &row, TEXT);
                    top += 13.0;
                    row.clear();
                }
                if !row.is_empty() {
                    row.push(' ');
                }
                row.push_str(word);
            }
            if !row.is_empty() {
                text(canvas, top, &row, TEXT);
                top += 13.0;
            }
        }
        if task == StoneAgeTask::Tool {
            for (index, item) in [
                Item::Pebble,
                Item::Stick,
                Item::GrassCord,
                Item::CrudeStoneTool,
            ]
            .into_iter()
            .enumerate()
            {
                let bx = left + (index as f32 * 19.0 + if index == 3 { 12.0 } else { 0.0 }) * s;
                canvas.catalog_icon([bx, y + 157.0 * s, 16.0 * s, 16.0 * s], item);
            }
            canvas.text(left + 58.0 * s, y + 160.0 * s, ">", MUTED);
        } else if task == StoneAgeTask::SeedTrip
            && let Some(seed) = progress.foraged_seed()
        {
            let [sx, sy, sz] = seed.source.0;
            text(
                canvas,
                151.0,
                &format!("{}   {sx}, {sy}, {sz}", seed.crop.label()),
                ACTIVE,
            );
        }
        if let Some(action) = detail_action(task, progress) {
            canvas.rect(
                left,
                y + 166.0 * s,
                text_width,
                17.0 * s,
                [0.075, 0.12, 0.15, 0.95],
            );
            text(canvas, 169.0, action, ACTIVE);
        }
    } else {
        text(canvas, 9.0, "Stone Age  /  Settlement", ACTIVE);
        let filter = if view.favorites_only {
            "Show all"
        } else {
            "Favorites"
        };
        canvas.text(x + width - 60.0 * s, y + 9.0 * s, filter, MUTED);
        for (index, task) in view.visible(progress).enumerate() {
            let [rx, ry, rw, rh] = layout.row(index);
            if current == Some(task) {
                canvas.rect(rx, ry, rw, rh, [0.075, 0.13, 0.17, 0.96]);
            }
            let tint = if progress.achieved(task) {
                ACTIVE
            } else {
                MUTED
            };
            canvas.rect(rx + s, ry + 4.0 * s, 5.0 * s, 5.0 * s, tint);
            if !progress.achieved(task) {
                canvas.rect(rx + 2.0 * s, ry + 5.0 * s, 3.0 * s, 3.0 * s, PANEL);
            }
            canvas.text(rx + 11.0 * s, ry + 1.0 * s, title(task), TEXT);
            if progress.favorite(task) {
                canvas.text(rx + rw - 13.0 * s, ry + 1.0 * s, "*", ACTIVE);
            }
        }
        if current.is_none() {
            text(canvas, 30.0, "No favorite cards yet.", MUTED);
        }
    }
    let favorite = if current.is_some_and(|task| progress.favorite(task)) {
        "B Unfavorite"
    } else {
        "B Favorite"
    };
    text(
        canvas,
        190.0,
        &format!("{favorite}    [ ] Chapters    Tab Close"),
        MUTED,
    );
    canvas.scale = old_scale;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_hit_boxes_and_keyboard_selection_use_the_same_visible_order() {
        let size = (1280, 760);
        let progress = StoneAgeProgress::default();
        let mut view = View::default();
        assert_eq!(view.current(&progress), Some(StoneAgeTask::Tool));
        let layout = Layout::new([size.0 as f32, size.1 as f32]);
        let [x, y, _, _] = layout.row(1);
        let cursor = PhysicalPosition::new(f64::from(x + 4.0), f64::from(y + 4.0));
        assert!(matches!(
            click_at(size, cursor, &view, &progress),
            Some(Click::Card(StoneAgeTask::Workbench))
        ));
        view.move_selection(&progress, true);
        assert_eq!(view.current(&progress), Some(StoneAgeTask::Workbench));
        view.toggle_filter(&progress);
        assert!(view.current(&progress).is_none());
        assert!(matches!(
            click_at(size, cursor, &view, &progress),
            Some(Click::Inside)
        ));
    }
}
