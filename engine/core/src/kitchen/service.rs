use serde::{Deserialize, Serialize};

use crate::{
    BlockPosition, DenseSection, World,
    content::{Inventory, Item, Stack},
    food_freshness::{FoodBook, Stage, Storage},
};

use super::{
    Beat, Connection, CutRhythm, CutStyle, Gesture, Measure, Mode, Prompt, Quality, Recipe,
    RunResult, Technique, Worksite, run,
};

use super::fire::Fires;
mod board;
mod cursor;
pub use cursor::HandSlot;
mod intake;
pub(crate) mod tray;
pub use tray::{SlotView, Source};
mod parts;
use super::PreparationState;
mod work;
pub(crate) use parts::Preparation;
pub use parts::PreparationView;
pub use work::{StationJob, WorkAction};

pub fn seasoning_capacity(item: Item) -> Option<u8> {
    if crate::glass::seasoning(item).is_some() {
        return Some(crate::glass::BOTTLE_UNITS);
    }
    use Item::*;
    Some(match item {
        PeanutOil | RenderedAnimalOil | FineSalt | SoySauce | AgedRiceVinegar
        | LightRiceVinegar | RiceWine => 8,
        SpringOnion => 2,
        RawSugar | Ginger | Garlic | Chili | DriedChili | Cumin | SichuanPepper | StarAnise
        | SoyBeanPaste | TomatoSauce | ScallionOil | ChiliOil => 4,
        BurgerSauce => 1,
        _ => return None,
    })
}

pub fn vessel(item: Item) -> bool {
    matches!(
        item,
        Item::Cup
            | Item::GlassCup
            | Item::GlassBottle
            | Item::Bowl
            | Item::DinnerPlate
            | Item::BakingTray
            | Item::Ramekin
    )
}

pub fn serving_vessel(item: Item) -> Option<Item> {
    Recipe::for_product(item)?.definition().vessel
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Area {
    Staging,
    Seasoning,
    Vessels,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoardSource {
    Drawer(usize),
    Preparation(usize),
    Seasoning(usize),
    Bag(usize),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Touch {
        slot: HandSlot,
        right: bool,
    },
    Settle,
    ClaimReturns,
    Pack {
        recipe: Recipe,
        source: Source,
    },
    Unpack {
        slot: usize,
    },
    Place {
        at: BlockPosition,
        source: Source,
    },
    Lift {
        at: BlockPosition,
        slot: usize,
    },
    Work {
        at: BlockPosition,
        action: WorkAction,
    },
    Board {
        at: BlockPosition,
        source: BoardSource,
    },
    Pin(Option<CookbookRequest>),
    Mark {
        recipe: Recipe,
        prepared: bool,
        row: usize,
    },
    EraseMarks {
        recipe: Recipe,
        prepared: bool,
    },
    Put {
        bag_slot: usize,
        area: Area,
    },
    QuickPut {
        bag_slot: usize,
        area: Area,
    },
    Take {
        area: Area,
        slot: usize,
    },
    LoadHeat {
        at: BlockPosition,
        lane: usize,
    },
    LoadCut {
        at: BlockPosition,
        lane: usize,
    },
    StartCut {
        at: BlockPosition,
        lane: usize,
        assisted: bool,
    },
    SelectCut {
        at: BlockPosition,
        lane: usize,
        style: CutStyle,
    },
    TakeCut {
        at: BlockPosition,
        lane: usize,
    },
    ChooseSeasoning {
        at: BlockPosition,
        rack: BlockPosition,
        slot: usize,
    },
    StageMissing {
        recipe: Recipe,
        use_prepared: bool,
        portions: u8,
    },
    Begin {
        recipe: Recipe,
        mode: Mode,
        use_prepared: bool,
        sub_tick_ms: u8,
    },
    BeginBatch {
        recipe: Recipe,
        mode: Mode,
        use_prepared: bool,
        sub_tick_ms: u8,
        portions: u8,
    },
    Operate {
        lane: usize,
        at: BlockPosition,
        beat: Beat,
        gesture: Gesture,
        sub_tick_ms: u8,
    },
    Collect,
    ClearPreparation {
        slot: usize,
    },
    ResumeBatch,
    Cancel,
    BeginPractice {
        at: BlockPosition,
        cut: Option<CutStyle>,
    },
    Practice {
        beat: Beat,
        gesture: Gesture,
        sub_tick_ms: u8,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CookbookRequest {
    pub recipe: Recipe,
    pub portions: u8,
    pub use_prepared: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct DishRecord {
    pub cooked: u32,
    pub eaten: u32,
    pub first_perfect: bool,
    pub best_ms: Option<u32>,
    /// Fastest *perfect* result. A quicker silver run must not unlock or speed up production.
    #[serde(default)]
    pub best_perfect_ms: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Progress {
    #[serde(default)]
    pub(crate) journal: super::records::Journal,
    records: Vec<(Recipe, DishRecord)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<(Recipe, bool, usize)>,
    techniques: u8,
    #[serde(default)]
    proficiency: [u8; 4],
    #[serde(default)]
    product_lines: u8,
    #[serde(default)]
    displayed: u32,
}

impl Progress {
    pub const PROFICIENCY_TARGET: u8 = 3;

    pub fn marked(&self, recipe: Recipe, prepared: bool, row: usize) -> bool {
        self.notes.contains(&(recipe, prepared, row))
    }
    pub fn proficiency(&self, technique: Technique) -> u8 {
        self.proficiency[technique as usize].min(Self::PROFICIENCY_TARGET)
    }

    pub fn fluent(&self, technique: Technique) -> bool {
        self.proficiency(technique) == Self::PROFICIENCY_TARGET
    }

    fn record_perfect_group(&mut self, technique: Technique) {
        self.proficiency[technique as usize] =
            (self.proficiency(technique) + 1).min(Self::PROFICIENCY_TARGET);
    }

    pub fn dish(&self, recipe: Recipe) -> DishRecord {
        self.records
            .iter()
            .find_map(|&(kind, state)| (recipe == kind).then_some(state))
            .unwrap_or_default()
    }

    /// Only personal perfect results from the full route qualify. One order
    /// fixes its duration at dispatch. The next order reads the current record.
    pub fn automation_ms(&self, recipe: Recipe) -> Option<u64> {
        const TIME_PERCENT: u64 = 125;
        recipe.definition().perfect_ms?;
        let personal = self.dish(recipe).best_perfect_ms.filter(|&ms| ms != 0)?;
        Some((u64::from(personal) * TIME_PERCENT).div_ceil(100_000) * 1_000)
    }

    pub fn made_product_line(&self, item: Item) -> bool {
        Self::product_line_bit(item).is_some_and(|bit| self.product_lines & bit != 0)
    }

    fn product_line_bit(item: Item) -> Option<u8> {
        match item {
            Item::Tofu => Some(1),
            Item::HandmadeNoodles => Some(2),
            _ => None,
        }
    }

    pub(crate) fn record_product_line(&mut self, item: Item) {
        self.record_product(item);
        if let Some(bit) = Self::product_line_bit(item) {
            self.product_lines |= bit;
        }
    }

    pub fn displayed(&self) -> u32 {
        self.displayed
    }

    pub(crate) fn record_display(&mut self) {
        self.displayed = self.displayed.saturating_add(1);
    }

    pub fn check_recipe(&self, recipe: Recipe) -> Result<(), &'static str> {
        if let Some(item) = recipe.product_line()
            && !self.made_product_line(item)
        {
            return Err(if item == Item::Tofu {
                "先亲手制作豆腐"
            } else {
                "先亲手制作手工面"
            });
        }
        if recipe
            .definition()
            .techniques
            .iter()
            .any(|&t| !self.mastered(t))
        {
            return Err("请先完成菜谱所需技法练习");
        }
        Ok(())
    }
    pub fn mastered(&self, technique: Technique) -> bool {
        self.techniques & (1 << technique as u8) != 0
    }

    fn update(&mut self, recipe: Recipe, f: impl FnOnce(&mut DishRecord)) {
        if let Some(entry) = self.records.iter_mut().find(|(kind, _)| *kind == recipe) {
            f(&mut entry.1);
        } else {
            let mut state = DishRecord::default();
            f(&mut state);
            self.records.push((recipe, state));
        }
    }

    fn record_served(&mut self, recipe: Recipe, mode: Mode, quality: Quality, time_ms: u32) {
        self.update(recipe, |entry| {
            entry.cooked = entry.cooked.saturating_add(1);
            if mode == Mode::Challenge {
                if quality == Quality::Perfect && time_ms != 0 {
                    entry.first_perfect = true;
                    entry.best_perfect_ms = Some(
                        entry
                            .best_perfect_ms
                            .map_or(time_ms, |old| old.min(time_ms)),
                    );
                }
                entry.best_ms = Some(entry.best_ms.map_or(time_ms, |prior| prior.min(time_ms)));
            }
        });
        if mode != Mode::Replica {
            self.record_product(recipe.definition().product);
        }
        if mode == Mode::Challenge && quality == Quality::Perfect {
            self.check_perfect();
        }
    }

    pub(crate) fn record_eaten(&mut self, item: Item) {
        self.record_tasting(item);
        if let Some(recipe) = Recipe::for_product(item) {
            self.update(recipe, |entry| entry.eaten = entry.eaten.saturating_add(1));
        }
    }
}

#[derive(Default)]
struct StorageLinks {
    drawers: Vec<BlockPosition>,
    dishes: Option<BlockPosition>,
}

impl StorageLinks {
    fn new(connection: &Connection, world: &World<DenseSection>) -> Self {
        Self {
            drawers: connection.staging_positions(world),
            dishes: connection.vessel_position(world),
        }
    }
    fn drawer_cell(&self, bins: &[crate::OutputBin], mut slot: usize) -> Option<(usize, usize)> {
        for at in &self.drawers {
            let index = bins.binary_search_by_key(at, |bin| bin.position).ok()?;
            let size = bins[index].slots().len();
            if slot < size {
                return Some((index, slot));
            }
            slot -= size;
        }
        None
    }
    fn dish_bin<'a>(&self, bins: &'a mut [crate::OutputBin]) -> Option<&'a mut crate::OutputBin> {
        let index = bins
            .binary_search_by_key(&self.dishes?, |b| b.position)
            .ok()?;
        bins.get_mut(index)
    }
    fn return_item(
        &self,
        bins: &mut [crate::OutputBin],
        food: &mut FoodBook,
        stack: Stack,
    ) -> bool {
        if vessel(stack.item)
            && let Some(rack) = self.dish_bin(bins)
        {
            let place = rack.stored_food();
            if food.deposit_whole(rack.slots_mut(), stack, place) {
                return true;
            }
        }
        deposit_staged(bins, self, food, stack)
    }
}

fn deposit_staged(
    bins: &mut [crate::OutputBin],
    staging: &StorageLinks,
    food: &mut FoodBook,
    stack: Stack,
) -> bool {
    staging.drawers.iter().copied().any(|at| {
        let Ok(index) = bins.binary_search_by_key(&at, |bin| bin.position) else {
            return false;
        };
        let bin = &mut bins[index];
        let storage = bin.stored_food();
        bin.station().accepts_storage(stack.item)
            && bin.with_item_slots(|slots| food.deposit_whole(slots, stack, storage))
    })
}

fn stage_missing(
    owner: BlockPosition,
    inv: &mut Inventory,
    bins: &mut [crate::OutputBin],
    staging: &StorageLinks,
    recipe: Recipe,
    definition: super::Definition,
    use_prepared: bool,
    portions: u8,
) -> &'static str {
    let mut available: Vec<_> = staging
        .drawers
        .iter()
        .copied()
        .filter_map(|at| bins.binary_search_by_key(&at, |bin| bin.position).ok())
        .flat_map(|index| bins[index].slots().iter().copied())
        .collect();
    use super::{Output, Process};
    let end = Process::ALL.iter().find(|&&p| {
        p.rule().result == Output::Dish(recipe)
            && (recipe.routine_variant().is_none()
                || use_prepared == matches!(p, Process::PreparedRice | Process::CurryOnRice))
    });
    let mut ready: Vec<_> = staging
        .drawers
        .iter()
        .copied()
        .filter_map(|at| bins.iter().find(|b| b.position == at))
        .flat_map(|b| b.preparations.values())
        .filter(|p| {
            let view = p.view(owner, 0);
            view.local
                && p.contents().iter().all(|&s| inv.food.fresh_enough(s))
                && end.is_some_and(|p| p.rule().uses_part(view.state, view.item))
        })
        .flat_map(|p| p.contents().iter().map(move |s| (p.state, *s)))
        .collect();
    let mut missing = false;
    let mut moved = false;
    for _ in 0..portions {
        let mut first_fruit = None;
        for need in definition
            .needs
            .iter()
            .filter(|need| need.measure == Measure::Piece)
        {
            for _ in 0..need.count {
                let accepts = |stack: Stack| need.accepts(stack) && first_fruit != Some(stack.item);
                if let Some(i) = ready.iter().position(|&(state, stack)| {
                    let item = stack.item;
                    (need.accepts(stack) && first_fruit != Some(item))
                        || (state == PreparationState::ChickenShreds
                            && item == Item::ChickenLeg
                            && need.options.contains(&Item::WhiteCutChicken))
                }) {
                    let part = ready.remove(i);
                    if recipe == Recipe::SeasonalFruitPlate {
                        first_fruit = Some(part.1.item);
                    }
                    continue;
                }
                if let Some(cell) = available.iter_mut().find(|slot| {
                    slot.is_some_and(|stack| accepts(stack) && inv.food.fresh_enough(stack))
                }) {
                    let item = cell.expect("matching staged stack").item;
                    if recipe == Recipe::SeasonalFruitPlate {
                        first_fruit = Some(item);
                    }
                    Stack::take_from(cell, 1);
                    continue;
                }
                let selected = inv.slots().iter().enumerate().find_map(|(slot, stack)| {
                    stack
                        .filter(|&stack| accepts(stack) && inv.food.fresh_enough(stack))
                        .map(|stack| (slot, stack.single()))
                });
                if let Some((slot, stack)) = selected
                    && deposit_staged(bins, staging, &mut inv.food, stack)
                {
                    Stack::take_from(inv.slot_mut(slot).expect("valid bag slot"), 1);
                    if recipe == Recipe::SeasonalFruitPlate {
                        first_fruit = Some(stack.item);
                    }
                    moved = true;
                } else {
                    missing |= !need.optional;
                }
            }
        }
    }
    match (moved, missing) {
        (true, false) => "已补齐所选份数的食材",
        (true, true) => "已转移可用食材，暂存还未备齐",
        (false, true) => "材料不足或暂存已满",
        (false, false) => "暂存里的食材已经备齐",
    }
}

fn staged_cell<'a>(
    bins: &'a mut [crate::OutputBin],
    staging: &StorageLinks,
    slot: usize,
) -> Option<&'a mut Option<Stack>> {
    let (i, cell) = staging.drawer_cell(bins, slot)?;
    if bins[i].preparations.contains_key(&cell) {
        return None;
    }
    bins[i].slots_mut().get_mut(cell)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct SpiceChoice {
    at: BlockPosition,
    rack: BlockPosition,
    slot: usize,
    item: Item,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct CutCell {
    lane: usize,
    tray_slot: usize,
    batch_size: usize,
    style: Option<CutStyle>,
    rhythm: Option<CutRhythm>,
    ready: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BoardView {
    pub needed: Option<Item>,
    pub lane: usize,
    pub piece: Option<Stack>,
    pub available: Option<Stack>,
    pub expected: Option<CutStyle>,
    pub style: Option<CutStyle>,
    pub rhythm: Option<CutRhythm>,
    pub ready: bool,
    pub blocked: bool,
}
impl BoardView {
    pub fn permits(&self, style: CutStyle) -> bool {
        self.expected == Some(style)
            || self.piece.is_some_and(|s| s.item == Item::Tomato)
                && matches!(style, CutStyle::Dice | CutStyle::Slice)
    }
    pub fn cut_label(&self, style: CutStyle) -> &'static str {
        style.for_item(self.piece.or(self.available).map(|s| s.item))
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct HeatAssignment {
    lane: usize,
    step: u8,
    pieces: Vec<usize>,
    started: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HeatView {
    pub required: Vec<Item>,
    pub lane: usize,
    pub heat: Option<Beat>,
    pub active: Vec<Stack>,
    pub available: Vec<Stack>,
    pub waiting_for_load: bool,
    pub blocked: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Order {
    run: run::Run,
    tray: Vec<Stack>,
    returns: Vec<Stack>,
    ingredients: [u8; 4],
    vessel: Option<Item>,
    #[serde(default)]
    working: bool,
    #[serde(default)]
    board: Option<CutCell>,
    #[serde(default)]
    cut_pieces: Vec<usize>,
    #[serde(default)]
    heat: Vec<HeatAssignment>,
}

impl Order {
    fn loadable_pieces(&self, lane: usize) -> Option<(u8, Vec<usize>)> {
        let (step, spec) = self.run.step(lane)?;
        if spec.loads.is_empty()
            || self
                .heat
                .iter()
                .any(|load| load.lane == lane && load.step == step)
        {
            return None;
        }
        let mut pieces = Vec::new();
        for need in spec.loads {
            for _ in 0..need.count {
                let piece = self.tray.iter().enumerate().position(|(index, stack)| {
                    need.accepts(*stack)
                        && !pieces.contains(&index)
                        && !self.heat.iter().any(|load| load.pieces.contains(&index))
                });
                if let Some(index) = piece {
                    pieces.push(index);
                } else if !need.optional {
                    return None;
                }
            }
        }
        Some((step, pieces))
    }

    fn heat_view(&self, at: BlockPosition) -> Option<HeatView> {
        let (lane, _, _) = self
            .run
            .workstations()
            .find(|&(_, position, site)| position == at && site.hot())?;
        let prompt = self.run.prompt(lane);
        let available = self
            .loadable_pieces(lane)
            .map(|(_, pieces)| {
                pieces
                    .into_iter()
                    .filter_map(|index| self.tray.get(index).copied())
                    .collect()
            })
            .unwrap_or_default();
        let required = self
            .run
            .step(lane)
            .map(|(_, spec)| {
                spec.loads
                    .iter()
                    .flat_map(|need| std::iter::repeat_n(need.options[0], need.count as usize))
                    .collect()
            })
            .unwrap_or_default();
        let first_active = self
            .run
            .lane_progress(lane)
            .and_then(|(next, _)| {
                self.run.definition().lanes[lane].steps[..usize::from(next)]
                    .iter()
                    .rposition(|s| s.beat == Beat::Take)
            })
            .map_or(0, |n| n + 1);
        Some(HeatView {
            required,
            lane,
            heat: prompt.and_then(|_| self.run.heat_setting(lane)),
            active: self
                .heat
                .iter()
                .filter(|heat| {
                    heat.lane == lane && heat.started && usize::from(heat.step) >= first_active
                })
                .flat_map(|load| {
                    load.pieces
                        .iter()
                        .filter_map(|&index| self.tray.get(index).copied())
                })
                .collect(),
            available,
            waiting_for_load: self.run.step(lane).is_some_and(|(step, spec)| {
                !spec.loads.is_empty()
                    && !self
                        .heat
                        .iter()
                        .any(|heat| heat.lane == lane && heat.step == step)
            }),
            blocked: prompt.is_some_and(|prompt| prompt.needs_other_lane),
        })
    }

    fn uncut(&self, item: Item) -> impl Iterator<Item = usize> + '_ {
        self.tray.iter().enumerate().filter_map(move |(i, s)| {
            (s.item == item && !self.cut_pieces.contains(&i)).then_some(i)
        })
    }
    fn next_cut(&self, lane: usize) -> Option<(usize, CutStyle, usize)> {
        let spec = self.run.cut(lane)?;
        spec.accepts.iter().find_map(|&item| {
            let mut stock = self.uncut(item);
            let first = stock.next()?;
            (stock.take(spec.count - 1).count() + 1 == spec.count).then_some((
                first,
                spec.style(item),
                spec.count,
            ))
        })
    }
    fn cut_preview(&self, slot: usize, count: usize) -> Option<Stack> {
        let mut stack = *self.tray.get(slot)?;
        stack.count = count as u16;
        Some(stack)
    }
    fn board_view(&self, at: BlockPosition) -> Option<BoardView> {
        let (lane, _, _) = self
            .run
            .workstations()
            .find(|&(_, position, site)| position == at && site == Worksite::Board)?;
        let piece = self.board.filter(|cell| cell.lane == lane);
        let next = self.next_cut(lane);
        Some(BoardView {
            needed: self.run.cut(lane).map(|v| v.accepts[0]),
            lane,
            piece: piece.and_then(|cell| self.cut_preview(cell.tray_slot, cell.batch_size)),
            available: next.and_then(|(slot, _, count)| self.cut_preview(slot, count)),
            expected: next.map(|(_, style, _)| style),
            style: piece.and_then(|cell| cell.style),
            rhythm: piece.and_then(|cell| cell.rhythm),
            ready: piece.is_some_and(|cell| cell.ready),
            blocked: self
                .run
                .prompt(lane)
                .is_some_and(|prompt| prompt.needs_other_lane),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Lesson {
    at: BlockPosition,
    cut: Option<CutRhythm>,
    technique: Technique,
    started_at: u64,
    next: u8,
    hits: u8,
    gold_hits: u8,
}

impl Lesson {
    fn prompt(self) -> Option<Prompt> {
        let steps: &[Beat] = match self.technique {
            Technique::Cutting => &[Beat::Cut; 4],
            Technique::Turning => &[Beat::Turn; 4],
            Technique::Heat => &[Beat::HeatMedium, Beat::HeatLow, Beat::Take],
            Technique::Assembly => &[Beat::Arrange, Beat::Press],
        };
        let due_ms = match self.technique {
            Technique::Cutting => self.cut?.next_ms(),
            Technique::Turning => Some(self.started_at + 4000 + u64::from(self.next) * 1500),
            Technique::Heat if self.next != 0 => {
                Some(self.started_at + u64::from(self.next) * 2000)
            }
            _ => None,
        };
        Some(Prompt {
            beat: *steps.get(usize::from(self.next))?,
            due_ms,
            needs_other_lane: false,
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Queue {
    recipe: Recipe,
    mode: Mode,
    use_prepared: bool,
    remaining: u8,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Room {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hand: Option<cursor::Hand>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    boards: Vec<board::BoardJob>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    jobs: Vec<StationJob>,
    pub(crate) anchor: BlockPosition,
    #[serde(default)]
    spice_choices: Vec<SpiceChoice>,
    active: Option<Order>,
    served: Option<Stack>,
    returns: Vec<Stack>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    queue: Option<Queue>,
    #[serde(skip)]
    lesson: Option<Lesson>,
}

fn meal_stack(
    recipe: Recipe,
    tray: &[Stack],
    ingredients: [u8; 4],
    quality: Quality,
    layout: Option<[u8; 3]>,
) -> Stack {
    let item = recipe.definition().product;
    let recipe_nutrients = item.nutrients().unwrap_or_default();
    let nutrients =
        std::array::from_fn(|dimension| recipe_nutrients[dimension].max(ingredients[dimension]));
    let source = |stack: Stack| {
        stack
            .food_sources()
            .and_then(|parts| parts.into_iter().flatten().next())
            .unwrap_or(stack.item)
    };
    let sources = match recipe {
        Recipe::MeatWrap => [
            tray.iter()
                .copied()
                .find(|stack| matches!(stack.item, Item::RoastedMeat | Item::WhiteCutChicken))
                .map(source),
            None,
        ],
        Recipe::SeasonalFruitPlate => [
            tray.first().map(|&stack| source(stack)),
            tray.get(1).map(|&stack| source(stack)),
        ],
        _ => [None; 2],
    };
    Stack::new(item, 1)
        .with_meal_nutrients(nutrients)
        .with_food_sources(sources)
        .with_kitchen_quality(quality)
        .with_plate_layout(layout)
}
impl Room {
    pub fn reserved_items(&self) -> impl Iterator<Item = Stack> + '_ {
        self.active
            .iter()
            .flat_map(|order| order.tray.iter().copied())
    }

    pub fn chose_seasoning(
        &self,
        at: BlockPosition,
        rack: BlockPosition,
        slot: usize,
        item: Item,
    ) -> bool {
        self.spice_choices.contains(&SpiceChoice {
            at,
            rack,
            slot,
            item,
        })
    }

    pub fn served(&self) -> Option<Stack> {
        self.served
    }

    pub fn sauce_halves(&self) -> Option<u8> {
        self.active.as_ref()?.run.sauce_halves()
    }

    pub fn active_mode(&self) -> Option<Mode> {
        self.active.as_ref().map(|order| order.run.mode)
    }

    pub fn challenge_elapsed_ms(&self, tick: u64) -> Option<u64> {
        self.active
            .as_ref()?
            .run
            .challenge_elapsed_ms(tick.saturating_mul(50))
    }

    pub fn challenge_phase_start(&self, lane: usize, step: usize) -> Option<u64> {
        self.active.as_ref()?.run.challenge_phase_start(lane, step)
    }

    pub fn replication(&self) -> Option<(u64, bool)> {
        let order = self.active.as_ref()?;
        Some((order.run.replication_ms()?, order.working))
    }

    pub fn waiting_servings(&self) -> u8 {
        self.queue.map_or(0, |queue| queue.remaining)
    }

    pub fn uses_prepared(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|order| order.run.uses_prepared())
    }

    pub fn recipe(&self) -> Option<Recipe> {
        self.active.as_ref().map(|order| order.run.recipe())
    }

    pub fn heat(&self, at: BlockPosition) -> Option<HeatView> {
        self.active.as_ref()?.heat_view(at)
    }

    pub fn board(&self, at: BlockPosition) -> Option<BoardView> {
        if let Some(job) = self.boards.iter().find(|v| v.at == at) {
            return Some(job.view());
        }
        self.active.as_ref()?.board_view(at)
    }

    pub fn ready_at(&self, index: usize) -> Option<u64> {
        self.active.as_ref()?.run.ready_at(index)
    }
    pub fn lane_progress(&self, lane: usize) -> Option<(u8, u8)> {
        self.active.as_ref()?.run.lane_progress(lane)
    }

    pub fn prompt(&self, index: usize) -> Option<Prompt> {
        self.active.as_ref()?.run.prompt(index)
    }

    pub fn cut_lesson(&self) -> Option<CutRhythm> {
        self.lesson?.cut
    }
    pub fn lesson(&self) -> Option<(Technique, Prompt)> {
        let lesson = self.lesson?;
        Some((lesson.technique, lesson.prompt()?))
    }

    pub fn stations(&self) -> impl Iterator<Item = (usize, BlockPosition, Worksite)> + '_ {
        self.active
            .iter()
            .flat_map(|order| order.run.workstations())
    }

    fn close(&mut self) {
        if let Some(mut order) = self.active.take() {
            self.returns.append(&mut order.returns);
            self.returns
                .extend(order.vessel.map(|item| Stack::new(item, 1)));
        }
        self.lesson = None;
        self.queue = None;
    }

    fn finish(&mut self, food: &mut FoodBook, quality: Quality) -> (Recipe, Mode) {
        let mut order = self.active.take().expect("finishing active order");
        let recipe = order.run.recipe();
        let meal = meal_stack(
            recipe,
            &order.tray,
            order.ingredients,
            quality,
            order.run.plate_layout(),
        )
        .with_thick_sauce(order.run.thick_curry());
        self.served = Some(food.relocate(meal, Storage::Air(self.anchor)));
        self.returns.append(&mut order.returns);
        (recipe, order.run.mode)
    }

    fn resume_batch(
        &mut self,
        fires: &mut Fires,
        connection: &Connection,
        progress: &Progress,
        food: &mut FoodBook,
        now: u64,
        bins: &mut [crate::OutputBin],
        staging: &StorageLinks,
        spice: Option<BlockPosition>,
    ) -> Result<(), &'static str> {
        let batch = self.queue.ok_or("没有等待的下一份")?;
        self.begin(
            fires,
            None,
            batch.recipe,
            batch.mode,
            batch.use_prepared,
            connection,
            progress,
            food,
            now,
            bins,
            staging,
            spice,
        )?;
        self.queue = (batch.remaining > 1).then_some(Queue {
            remaining: batch.remaining - 1,
            ..batch
        });
        Ok(())
    }

    pub fn pending_returns(&self) -> usize {
        self.returns.iter().map(|s| usize::from(s.count)).sum()
    }

    fn return_to_kitchen(
        &mut self,
        food: &mut FoodBook,
        bins: &mut [crate::OutputBin],
        staging: &StorageLinks,
    ) {
        self.returns
            .retain(|&stack| !staging.return_item(bins, food, stack));
    }

    fn begin(
        &mut self,
        fires: &mut Fires,
        manual: Option<&mut tray::Inputs>,
        recipe: Recipe,
        mode: Mode,
        use_prepared: bool,
        connection: &Connection,
        progress: &Progress,
        food: &mut FoodBook,
        now: u64,
        bins: &mut [crate::OutputBin],
        staging: &StorageLinks,
        spice: Option<BlockPosition>,
    ) -> Result<(), &'static str> {
        if mode == Mode::Daily {
            return Err("日常制作请直接操作厨具");
        }
        if self.in_use() || self.active.is_some() || self.served.is_some() || self.lesson.is_some()
        {
            return Err("先完成或领取当前的一单");
        }
        if use_prepared && recipe.routine_variant().is_none() {
            return Err("这道菜没有现成菜替代");
        }
        progress.check_recipe(recipe)?;
        let duration = if mode == Mode::Replica {
            if use_prepared {
                return Err("自动制作需按现做食谱备料");
            }
            Some(
                progress
                    .automation_ms(recipe)
                    .ok_or("自动制作需要本人该菜的完美成绩")?,
            )
        } else {
            None
        };
        let run = run::Run::new(
            recipe,
            use_prepared,
            mode,
            self.anchor,
            connection,
            now,
            false,
            false,
            duration,
        )?;
        let working = mode == Mode::Challenge;
        let mut order = Order {
            run,
            tray: vec![],
            returns: vec![],
            ingredients: [0; 4],
            vessel: None,
            working,
            board: None,
            cut_pieces: Vec::new(),
            heat: Vec::new(),
        };
        order.reserve(
            &mut self.spice_choices,
            manual.map(|s| (s, self.anchor)),
            food,
            &mut intake::Pantry {
                fires,
                connection,
                bins,
                staging,
                spice,
            },
        )?;
        for (_, site, kind) in order.run.workstations() {
            if kind.hot() {
                fires.use_site(site);
            }
        }
        if working {
            for stack in &mut order.tray {
                *stack = food.relocate(*stack, Storage::Working);
            }
        }
        self.active = Some(order);
        self.lesson = None;
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Service {
    #[serde(default)]
    pub(crate) fires: Fires,
    #[serde(default)]
    pub(crate) effects: super::benefits::Effects,
    #[serde(default)]
    pub(crate) exhibition: super::Exhibition,
    rooms: Vec<Room>,
    #[serde(default)]
    mounts: Vec<(BlockPosition, super::GrillMount)>,
    #[serde(default)]
    pub(crate) pending_recipe: Option<CookbookRequest>,
    #[serde(default)]
    displays: Vec<(BlockPosition, Stack)>,
    pub(crate) progress: Progress,
}

impl Service {
    pub(crate) fn is_empty(&self) -> bool {
        self.rooms.is_empty()
            && self.fires.is_empty()
            && self.mounts.is_empty()
            && self.displays.is_empty()
            && self.effects == Default::default()
            && self.exhibition == Default::default()
            && self.pending_recipe.is_none()
            && self.progress == Progress::default()
    }

    pub(crate) fn release_room(&mut self, at: BlockPosition) -> Vec<Stack> {
        let Ok(index) = self.rooms.binary_search_by_key(&at, |room| room.anchor) else {
            return Vec::new();
        };
        let mut room = self.rooms.remove(index);
        room.close();
        room.served.into_iter().chain(room.returns).collect()
    }

    pub(crate) fn displays(&self) -> impl Iterator<Item = (BlockPosition, Stack)> + '_ {
        self.displays.iter().copied()
    }

    pub(crate) fn display(&self, at: BlockPosition) -> Option<Stack> {
        self.displays
            .iter()
            .find_map(|&(position, stack)| (position == at).then_some(stack))
    }

    pub(crate) fn take_display(&mut self, at: BlockPosition) -> Option<Stack> {
        let i = self
            .displays
            .iter()
            .position(|(position, _)| *position == at)?;
        Some(self.displays.remove(i).1)
    }

    pub(crate) fn set_display(&mut self, at: BlockPosition, stack: Stack) {
        self.displays.push((at, stack));
    }

    pub(crate) fn surfaces(&self) -> impl Iterator<Item = (BlockPosition, Stack)> + '_ {
        self.mounts
            .iter()
            .map(|&(at, mount)| (at, Stack::new(mount.item(), 1)))
            .chain(self.displays())
    }

    pub(crate) fn mount(&self, at: BlockPosition) -> Option<super::GrillMount> {
        self.mounts
            .iter()
            .find_map(|&(position, mount)| (position == at).then_some(mount))
    }

    pub(crate) fn replace_mount(
        &mut self,
        at: BlockPosition,
        mount: Option<super::GrillMount>,
    ) -> Option<super::GrillMount> {
        let old = self
            .mounts
            .iter()
            .position(|(position, _)| *position == at)
            .map(|index| self.mounts.remove(index).1);
        if let Some(mount) = mount {
            self.mounts.push((at, mount));
        }
        old
    }

    pub(crate) fn return_local_vessels(&mut self, at: BlockPosition, inv: &mut Inventory) {
        let Some(r) = self.rooms.iter_mut().find(|r| r.anchor == at) else {
            return;
        };
        r.returns.retain(|s| !inv.deposit_whole(*s));
    }
    pub(crate) fn raw_board(&self, at: BlockPosition) -> Option<Stack> {
        self.rooms
            .iter()
            .flat_map(|r| r.boards.iter())
            .find(|b| b.at == at)?
            .raw()
    }
    pub(crate) fn consume_raw_board(&mut self, at: BlockPosition) {
        for r in &mut self.rooms {
            r.boards.retain(|b| b.at != at);
        }
    }
    pub(crate) fn can_detach(&self, at: BlockPosition) -> Result<(), &'static str> {
        for r in &self.rooms {
            if r.lesson.is_some_and(|lesson| lesson.at == at) {
                return Err("请先结束这件厨具的练习");
            }
            if r.active.is_some() && (r.anchor == at || r.stations().any(|(_, site, _)| site == at))
            {
                return Err("挑战或代工正在使用这件厨具");
            }
            if r.is_cutting(at) || r.job(at).is_some() {
                return Err("请先完成并取走工位上的食材");
            }
            if r.anchor == at
                && (r.hand.is_some()
                    || r.queue.is_some()
                    || r.served.is_some()
                    || !r.returns.is_empty())
            {
                return Err("请先结束排队并收好厨台物品");
            }
        }
        Ok(())
    }
    // A bridge may be removed if another path still reaches every active tool.
    pub(crate) fn can_break_link(&self, world: &World<DenseSection>, at: BlockPosition) -> bool {
        for room in self
            .rooms
            .iter()
            .filter(|r| r.active.is_some() || r.lesson.is_some())
        {
            let before = Connection::scan(world, room.anchor);
            if before.owner() != Some(room.anchor) {
                continue;
            }
            let after = Connection::scan_without(world, room.anchor, Some(at));
            for site in room
                .stations()
                .map(|(_, site, _)| site)
                .chain(room.lesson.map(|l| l.at))
            {
                if before.devices.iter().any(|d| d.at == site)
                    && !after.devices.iter().any(|d| d.at == site)
                {
                    return false;
                }
            }
        }
        true
    }
    pub(crate) fn forget_tool(&mut self, at: BlockPosition) {
        for room in &mut self.rooms {
            room.spice_choices.retain(|c| c.at != at && c.rack != at);
        }
    }
    pub(crate) fn busy(&self, at: BlockPosition) -> bool {
        self.rooms.iter().any(|room| room.occupied(at))
    }

    pub(crate) fn connection(&self, world: &World<DenseSection>, at: BlockPosition) -> Connection {
        let mut connection = if let Some(f) = super::Fixture::at(world, at).filter(|f| f.cooks()) {
            Connection::single(world, at, f)
        } else {
            Connection::scan(world, at)
        };
        for device in &mut connection.devices {
            device.grill = self.mount(device.at);
        }
        connection
    }

    /// A disconnected tool may be holding a portion that could not settle
    /// on its occupied surface. Adopt only work belonging to that tool.
    pub(crate) fn attach_tools(
        &mut self,
        connection: &Connection,
        world: &World<DenseSection>,
        bins: &mut [crate::OutputBin],
        trays: &mut tray::Inputs,
        food: &mut FoodBook,
    ) {
        let Some(owner) = connection.owner() else {
            return;
        };
        let storage = StorageLinks::new(connection, world);
        for device in &connection.devices {
            let at = device.at;
            if at == owner {
                continue;
            }
            trays.attach(at, owner);
            let Ok(i) = self.rooms.binary_search_by_key(&at, |r| r.anchor) else {
                continue;
            };
            let mut returns = std::mem::take(&mut self.rooms[i].returns);
            let hand = self.rooms[i].hand.take();
            if !returns.is_empty() {
                self.ensure_room(owner).returns.append(&mut returns);
            }
            let Some(mut hand) = hand else { continue };
            let stored = match &mut hand.item {
                tray::Ingredient::Part(p) if p.owner == at => {
                    p.owner = owner;
                    if parts::put(p, bins, &storage, food).is_ok() {
                        true
                    } else {
                        p.owner = at;
                        false
                    }
                }
                tray::Ingredient::Raw(s) if super::stores(s.item) => {
                    storage.return_item(bins, food, *s)
                }
                _ => false,
            };
            if !stored {
                let target = self.ensure_room(owner);
                if target.hand.is_none() {
                    if let tray::Ingredient::Part(p) = &mut hand.item
                        && p.owner == at
                    {
                        p.owner = owner;
                    }
                    target.hand = Some(hand);
                } else {
                    // If both cursors are occupied the local tool remains
                    // directly accessible until its own cursor is cleared.
                    self.ensure_room(at).hand = Some(hand);
                }
            }
        }
    }
    pub(crate) fn follow_device(&mut self, at: BlockPosition, owner: BlockPosition) {
        if let Some(i) = self
            .rooms
            .iter()
            .position(|r| r.anchor != owner && (r.is_cutting(at) || r.job(at).is_some()))
        {
            let from = &mut self.rooms[i];
            let job = from
                .jobs
                .iter()
                .position(|j| j.at() == at)
                .map(|n| from.jobs.remove(n));
            let board = from
                .boards
                .iter()
                .position(|j| j.at == at)
                .map(|n| from.boards.remove(n));
            let target = self.ensure_room(owner);
            target.boards.extend(board);
            target.jobs.extend(job);
        }
    }
    pub(crate) fn local_owner(
        world: &World<DenseSection>,
        at: BlockPosition,
    ) -> Option<BlockPosition> {
        super::Fixture::at(world, at).filter(|f| f.cooks())?;
        let attached = Connection::from_fixture(world, at);
        if !attached.devices.iter().any(|d| d.at == at) {
            return Some(at);
        }
        if attached.conflicted() {
            return None;
        }
        Some(attached.owner().unwrap_or(at))
    }
    pub(crate) fn active_room_for(&self, at: BlockPosition) -> Option<BlockPosition> {
        self.rooms
            .iter()
            .find(|room| {
                room.job(at).is_some()
                    || room.is_cutting(at)
                    || room
                        .active_mode()
                        .is_some_and(|mode| mode != Mode::Challenge)
                        && room.stations().any(|(_, position, _)| position == at)
            })
            .map(|room| room.anchor)
    }

    pub(crate) fn room(&self, at: BlockPosition) -> Option<&Room> {
        let i = self
            .rooms
            .binary_search_by_key(&at, |room| room.anchor)
            .ok()?;
        self.rooms.get(i)
    }

    pub(crate) fn ensure_room(&mut self, at: BlockPosition) -> &mut Room {
        let i = match self.rooms.binary_search_by_key(&at, |room| room.anchor) {
            Ok(i) => i,
            Err(i) => {
                self.rooms.insert(
                    i,
                    Room {
                        hand: None,
                        boards: vec![],
                        jobs: vec![],
                        anchor: at,
                        spice_choices: Vec::new(),
                        active: None,
                        served: None,
                        returns: Vec::new(),
                        queue: None,
                        lesson: None,
                    },
                );
                i
            }
        };
        &mut self.rooms[i]
    }

    pub(crate) fn apply(
        &mut self,
        at: BlockPosition,
        action: Action,
        connection: &Connection,
        world: &World<DenseSection>,
        inv: &mut Inventory,
        bins: &mut [crate::OutputBin],
        trays: &mut tray::Inputs,
        tick: u64,
    ) -> Result<&'static str, &'static str> {
        // Personal notes must never create, reserve, advance or cancel a room.
        match action {
            Action::Mark {
                recipe,
                prepared,
                row,
            } => {
                let def = if prepared {
                    recipe.routine_variant().ok_or("没有这种做法")?
                } else {
                    recipe.definition()
                };
                if row >= def.lanes.len() {
                    return Err("没有这条记录");
                }
                let key = (recipe, prepared, row);
                if let Some(i) = self.progress.notes.iter().position(|v| *v == key) {
                    self.progress.notes.remove(i);
                } else {
                    self.progress.notes.push(key);
                }
                return Ok("");
            }
            Action::EraseMarks { recipe, prepared } => {
                self.progress
                    .notes
                    .retain(|&(r, p, _)| r != recipe || p != prepared);
                return Ok("");
            }
            Action::Pin(mut note) => {
                if let Some(request) = note.as_mut() {
                    if request.use_prepared && request.recipe.routine_variant().is_none() {
                        return Err("没有这种做法");
                    }
                    request.portions = request.portions.clamp(1, 16);
                }
                self.pending_recipe = note;
                return Ok("");
            }
            _ => {}
        }
        let now = tick.saturating_mul(50);
        let progress = self.progress.clone();
        let staging = &StorageLinks::new(connection, world);
        let spice = connection.spice_position(world);
        self.ensure_room(at);
        let index = self.rooms.binary_search_by_key(&at, |r| r.anchor).unwrap();
        if self.rooms[index].hand.is_some()
            && matches!(
                action,
                Action::Begin { .. } | Action::BeginBatch { .. } | Action::BeginPractice { .. }
            )
        {
            return Err("请先放下手中物品");
        }
        if self.rooms[index].active_mode() == Some(Mode::Challenge)
            && matches!(
                action,
                Action::Put { .. }
                    | Action::QuickPut { .. }
                    | Action::Take { .. }
                    | Action::StageMissing { .. }
                    | Action::Pack { .. }
                    | Action::Unpack { .. }
                    | Action::Place { .. }
                    | Action::Lift { .. }
                    | Action::ChooseSeasoning { .. }
            )
        {
            return Err("挑战用料已锁定");
        }
        // A moved bottle no longer represents a selected dose. It cannot be
        // silently substituted, or leave an invisible extra in the next challenge.
        self.rooms[index].spice_choices.retain(|c| {
            Some(c.rack) == spice
                && bins
                    .binary_search_by_key(&c.rack, |b| b.position)
                    .ok()
                    .and_then(|n| bins[n].slots().get(c.slot))
                    .is_some_and(|s| s.is_some_and(|s| s.item == c.item))
        });
        if let Action::Work { at: site, action } = action {
            if self
                .rooms
                .iter()
                .any(|r| r.anchor != at && r.occupied(site))
            {
                return Err("工位已有其他厨房的加工");
            }
            return self.rooms[index].work(
                trays,
                site,
                action,
                &mut intake::Pantry {
                    fires: &mut self.fires,
                    connection,
                    bins,
                    staging,
                    spice,
                },
                inv,
                &mut self.progress,
            );
        }
        let room = &mut self.rooms[index];
        if let Action::Place { at: site, .. }
        | Action::Touch {
            slot: HandSlot::Inlet(site, _),
            ..
        } = action
        {
            match super::Fixture::at(world, site) {
                Some(super::Fixture::AgingRack) => return Err("请选择熟成架上的格位"),
                Some(super::Fixture::Grill)
                    if !connection.devices.iter().any(|d| {
                        d.at == site
                            && matches!(
                                d.grill,
                                Some(super::GrillMount::Pan | super::GrillMount::Skewers)
                            )
                    }) =>
                {
                    return Err("请先装上煎盘、串架或煮锅");
                }
                _ => {}
            }
        }
        if matches!(action,Action::TakeCut{at,..}|Action::StartCut{at,..}|Action::SelectCut{at,..}|Action::Operate{at,..} if room.is_cutting(at))
        {
            return room.board_input(
                action,
                now,
                progress.fluent(Technique::Cutting),
                &mut inv.food,
                bins,
                staging,
            );
        }
        match action {
            Action::Touch { slot, right } => {
                return room.touch(slot, right, connection, trays, inv, bins, staging);
            }
            Action::Settle => return room.settle(inv, bins, staging, trays),
            Action::ClaimReturns => {
                room.returns.retain(|stack| !inv.deposit_whole(*stack));
                return Ok(if room.returns.is_empty() {
                    ""
                } else {
                    "背包已满，余下物品仍可领取"
                });
            }
            Action::Work { .. } => unreachable!(),
            Action::Pack { recipe, source } => {
                if room.active.is_some() || room.lesson.is_some() || connection.owner() != Some(at)
                {
                    return Err("请先结束当前操作");
                }
                return trays.transfer(
                    at,
                    at,
                    source,
                    super::Inlet::Challenge(recipe),
                    inv,
                    bins,
                    staging,
                );
            }
            Action::Unpack { slot } => return trays.lift(at, at, slot, inv, bins, staging),
            Action::Place { at: site, .. } | Action::Lift { at: site, .. } => {
                if room.active.is_some() || room.lesson.is_some() {
                    return Err("请先结束当前操作");
                }
                if connection.owner() != Some(at)
                    || (site != at && !connection.devices.iter().any(|d| d.at == site))
                {
                    return Err("工位未接入厨台");
                }
                return match action {
                    Action::Place { source, .. } => {
                        if room.is_cutting(site) {
                            return Err("切配板一次只能放一份");
                        }
                        let fixture = connection
                            .devices
                            .iter()
                            .find(|d| d.at == site)
                            .map(|d| d.fixture);
                        let form = room.jobs.iter().find(|j| j.at() == site).map_or(
                            super::Inlet::idle(
                                fixture,
                                connection
                                    .devices
                                    .iter()
                                    .find(|d| d.at == site)
                                    .and_then(|d| d.grill),
                            ),
                            super::Inlet::Running,
                        );
                        trays.transfer(at, site, source, form, inv, bins, staging)
                    }
                    Action::Lift { slot, .. } => trays.lift(at, site, slot, inv, bins, staging),
                    _ => unreachable!(),
                };
            }
            Action::Board { at, source } => {
                return room.load_board(
                    trays,
                    at,
                    source,
                    &mut intake::Pantry {
                        fires: &mut self.fires,
                        connection,
                        bins,
                        staging,
                        spice,
                    },
                    inv,
                );
            }
            Action::Pin(_) | Action::Mark { .. } | Action::EraseMarks { .. } => unreachable!(),
            Action::Put { bag_slot, area } | Action::QuickPut { bag_slot, area } => {
                let mut stack = inv.held(bag_slot).ok_or("选一个有物品的背包格")?;
                if matches!(action, Action::Put { .. }) {
                    stack = stack.single();
                }
                if area == Area::Seasoning {
                    return Err("请从调味架正面补货");
                }
                if area == Area::Vessels && !vessel(stack.item) {
                    return Err("这件物品不适用该栏");
                }
                let left = if area == Area::Staging {
                    if !super::stores(stack.item) {
                        return Err("厨台暂存可放食材和器具");
                    }
                    let mut remaining = stack;
                    for position in staging.drawers.iter().copied() {
                        let Ok(index) = bins.binary_search_by_key(&position, |bin| bin.position)
                        else {
                            continue;
                        };
                        let bin = &mut bins[index];
                        let storage = bin.stored_food();
                        let left = bin.with_item_slots(|slots| {
                            inv.food.deposit_into(slots, remaining, storage)
                        });
                        remaining = remaining.food_suffix(remaining.count - left);
                        if left == 0 {
                            break;
                        }
                    }
                    remaining.count
                } else {
                    let rack = staging
                        .dish_bin(bins)
                        .ok_or("请接入餐具架，或将餐具直接放入工位")?;
                    let storage = rack.stored_food();
                    inv.food.deposit_into(rack.slots_mut(), stack, storage)
                };
                if left == stack.count {
                    return Err("这个栏位已经放满");
                }
                Stack::take_from(
                    inv.slot_mut(bag_slot).expect("valid bag slot"),
                    stack.count - left,
                );
            }
            Action::Take { area, slot } => {
                if area == Area::Seasoning {
                    return Err("请从调味架正面取出调料");
                }
                let cell = if area == Area::Staging {
                    staged_cell(bins, staging, slot)
                } else {
                    staging
                        .dish_bin(bins)
                        .and_then(|b| b.slots_mut().get_mut(slot))
                }
                .ok_or("无此栏位")?;
                let current = (*cell).ok_or("这里没有可以取出的物品")?;
                let left = inv.deposit(current);
                Stack::take_from(cell, current.count - left);
                if left == current.count {
                    return Err("背包已满");
                }
            }
            Action::LoadHeat { at, lane } => {
                let order = room.active.as_mut().ok_or("先选择菜谱并开工")?;
                if order.run.mode == Mode::Replica
                    || !order.run.has_fixture(world, lane, at)
                    || order
                        .heat_view(at)
                        .is_none_or(|view| view.lane != lane || view.blocked)
                {
                    return Err("当前工序还不能向这个热工位投料");
                }
                if order.heat_view(at).is_none_or(|v| !v.waiting_for_load) {
                    return Err("用料缺失或已经按工序放入");
                }
                if order.board.is_some_and(|b| {
                    b.ready
                        && order.run.step(lane).is_some_and(|(_, step)| {
                            step.loads
                                .iter()
                                .any(|n| n.options.contains(&order.tray[b.tray_slot].item))
                        })
                }) {
                    return Err("请先收起切配板上的食材");
                }
                order.load_heat(lane)?;
                return Ok("已放入本工序用料");
            }
            Action::StartCut { at, lane, .. }
            | Action::LoadCut { at, lane }
            | Action::SelectCut { at, lane, .. }
            | Action::TakeCut { at, lane } => {
                let order = room.active.as_mut().ok_or("先开工再向切配板放料")?;
                if !order.run.has_fixture(world, lane, at) || order.board_view(at).is_none() {
                    return Err("需要连通的切配板");
                }
                return match action {
                    Action::LoadCut { .. } => {
                        if order.board.is_some() {
                            return Err("切配板一次放一组，请先收起当前食材");
                        }
                        if order
                            .run
                            .prompt(lane)
                            .is_some_and(|prompt| prompt.needs_other_lane)
                        {
                            return Err("先完成这组切配的前序工序");
                        }
                        if order.run.cut(lane).is_none() {
                            return Err("本步骤没有待切食材");
                        }
                        order.set_board(lane)?;
                        Ok("食材已放到切配板")
                    }
                    Action::StartCut { assisted, .. } => {
                        if assisted {
                            return Err("需要手动完成切配");
                        }
                        let expected = order.next_cut(lane).ok_or("没有待切食材")?.1;
                        let view = order.board_view(at).ok_or("需要切配板")?;
                        let cell = order
                            .board
                            .as_mut()
                            .filter(|v| !v.ready && v.lane == lane && v.rhythm.is_none())
                            .ok_or("切配板没有空闲食材")?;
                        let chosen = cell
                            .style
                            .filter(|&v| view.permits(v))
                            .ok_or("请选择本步需要的切法")?;
                        if !inv.food.fresh_enough(order.tray[cell.tray_slot]) {
                            return Err("食材已变质，请清理");
                        }
                        if chosen != expected {
                            order.run.mark_mistake();
                        }
                        cell.rhythm = Some(CutRhythm::new(chosen, now, assisted));
                        order.run.mark_cut_start(lane, now);
                        Ok("切配开始")
                    }
                    Action::SelectCut { style, .. } => {
                        let cell = order
                            .board
                            .as_mut()
                            .filter(|cell| cell.lane == lane && !cell.ready)
                            .ok_or("先在切配板放入食材")?;
                        if cell.rhythm.is_some() {
                            return Err("切配中");
                        }
                        cell.style = Some(style);
                        Ok(style.label())
                    }
                    Action::TakeCut { .. } => {
                        if order.board.is_some_and(|b| b.rhythm.is_some()) {
                            return Err("切配中");
                        }
                        let cell = order
                            .board
                            .take_if(|cell| cell.lane == lane)
                            .ok_or("切配板没有可取的食材")?;
                        if cell.ready {
                            let used = order
                                .uncut(order.tray[cell.tray_slot].item)
                                .take(cell.batch_size)
                                .collect::<Vec<_>>();
                            debug_assert_eq!(used.len(), cell.batch_size);
                            order.cut_pieces.extend(used);
                        }
                        Ok(if cell.ready {
                            "已收起切配件"
                        } else {
                            "食材已收回本单"
                        })
                    }
                    _ => unreachable!(),
                };
            }
            Action::ChooseSeasoning { at, rack, slot } => {
                if at != room.anchor && !connection.devices.iter().any(|d| d.at == at) {
                    return Err("工位未接入厨台");
                }
                if room.active.is_some() || spice != Some(rack) {
                    return Err("请在日常调味前选择已接入调味架里的调料");
                }
                let bin = bins
                    .binary_search_by_key(&rack, |bin| bin.position)
                    .ok()
                    .map(|index| &bins[index])
                    .ok_or("调味架没有可选调料")?;
                let item = bin
                    .slots()
                    .get(slot)
                    .copied()
                    .flatten()
                    .map(|stack| stack.item)
                    .ok_or("调料格是空的")?;
                let was_selected = room.chose_seasoning(at, rack, slot, item);
                room.spice_choices.retain(|choice| {
                    choice.at != at
                        || (choice.rack == rack && choice.slot != slot && choice.item != item)
                });
                if !was_selected {
                    room.spice_choices.push(SpiceChoice {
                        at,
                        rack,
                        slot,
                        item,
                    });
                }
                return Ok(if was_selected {
                    "已取消选用调料"
                } else {
                    "已选用调料，随对应工序投入"
                });
            }
            Action::StageMissing {
                recipe,
                use_prepared,
                portions,
            } => {
                if !(1..=16).contains(&portions) {
                    return Err("每批可安排一至十六份");
                }
                if connection.owner() != Some(at) {
                    return Err("请在已接通的厨台备料");
                }
                let definition = if use_prepared {
                    recipe.routine_variant().ok_or("这道菜没有现成菜替代")?
                } else {
                    recipe.definition()
                };
                return Ok(stage_missing(
                    at,
                    inv,
                    bins,
                    staging,
                    recipe,
                    definition,
                    use_prepared,
                    portions,
                ));
            }
            Action::Begin {
                recipe,
                mode,
                use_prepared,
                sub_tick_ms,
            } => {
                room.begin(
                    &mut self.fires,
                    (mode == Mode::Challenge).then_some(&mut *trays),
                    recipe,
                    mode,
                    use_prepared,
                    connection,
                    &progress,
                    &mut inv.food,
                    now + u64::from(sub_tick_ms.min(49)),
                    bins,
                    staging,
                    spice,
                )?;
                room.queue = None;
                return Ok("开始料理");
            }
            Action::BeginBatch {
                recipe,
                mode,
                use_prepared,
                portions,
                sub_tick_ms,
            } => {
                if !(1..=16).contains(&portions) {
                    return Err("每批可安排一至十六份");
                }
                if mode != Mode::Replica {
                    return Err("完美挑战只做一份");
                }
                room.begin(
                    &mut self.fires,
                    (mode == Mode::Challenge).then_some(&mut *trays),
                    recipe,
                    mode,
                    use_prepared,
                    connection,
                    &progress,
                    &mut inv.food,
                    now + u64::from(sub_tick_ms.min(49)),
                    bins,
                    staging,
                    spice,
                )?;
                room.queue = (portions > 1).then_some(Queue {
                    recipe,
                    mode,
                    use_prepared,
                    remaining: portions - 1,
                });
                return Ok("开始料理");
            }
            Action::Operate {
                lane,
                at,
                beat,
                gesture,
                sub_tick_ms,
            } => {
                let order = room.active.as_mut().ok_or("先选择菜谱并开工")?;
                if !order.run.supports(connection) {
                    if order.run.mode == Mode::Challenge {
                        room.close();
                        room.return_to_kitchen(&mut inv.food, bins, staging);
                        return Ok("厨具连接中断，已结束挑战");
                    }
                    if !order.run.has_fixture(world, lane, at) {
                        return Err("工位缺失，备料暂留，可重新接入");
                    }
                }
                if order.run.mode != Mode::Challenge
                    && order
                        .tray
                        .iter()
                        .any(|&stack| !inv.food.fresh_enough(stack))
                {
                    return Err("这批料理的待加工食材已经变质，可结束本单");
                }
                if beat == Beat::Cut {
                    if !order.run.has_fixture(world, lane, at) || gesture != Gesture::Key {
                        return Err("请在切配板落刀");
                    }
                    let rhythm = order
                        .board
                        .as_mut()
                        .filter(|b| b.lane == lane)
                        .and_then(|b| b.rhythm.as_mut())
                        .filter(|r| r.next_ms().is_some())
                        .ok_or("请先开始手动切配")?;
                    if rhythm.strike(now + u64::from(sub_tick_ms.min(49))) {
                        return Ok("落刀");
                    }
                    if order.run.mode == Mode::Challenge {
                        room.close();
                        room.return_to_kitchen(&mut inv.food, bins, staging);
                        return Ok("挑战失败，已收回餐具");
                    }
                    order.board.as_mut().unwrap().rhythm = None;
                    order.run.mark_mistake();
                    return Ok("错过节拍，可重新开始");
                }
                let loading = order
                    .run
                    .step(lane)
                    .filter(|(_, step)| !step.loads.is_empty() && step.beat == beat)
                    .map(|(index, _)| index);
                let loading = loading
                    .map(|step| {
                        order
                            .heat
                            .iter()
                            .position(|heat| heat.lane == lane && heat.step == step)
                            .ok_or("先在热工位放入当前工序用料")
                    })
                    .transpose()?;
                if order.board.is_some_and(|b| b.ready)
                    && order
                        .run
                        .step(lane)
                        .is_some_and(|(_, s)| s.beat == Beat::Serve)
                {
                    return Err("请先收起切配板上的食材");
                }
                let (result, credit) = order.run.operate(
                    lane,
                    at,
                    beat,
                    gesture,
                    now + u64::from(sub_tick_ms.min(49)),
                )?;
                if let Some(skill) = credit {
                    self.progress.record_perfect_group(skill);
                }
                if result != RunResult::Failed
                    && let Some(index) = loading
                {
                    order.heat[index].started = true;
                }
                match result {
                    RunResult::InProgress => {
                        return Ok("完成一步");
                    }
                    RunResult::Failed => {
                        room.close();
                        room.return_to_kitchen(&mut inv.food, bins, staging);
                        return Ok("挑战失败，已收回餐具");
                    }
                    RunResult::Complete(quality, time_ms) => {
                        let (recipe, mode) = room.finish(&mut inv.food, quality);
                        room.return_to_kitchen(&mut inv.food, bins, staging);
                        self.progress.record_served(recipe, mode, quality, time_ms);
                        return Ok("料理出餐");
                    }
                }
            }
            Action::Collect => {
                let serving = room.served.ok_or("目前没有待取料理")?;
                if inv.deposit(serving) != 0 {
                    return Err("背包已满");
                }
                room.served = None;
                if room.queue.is_some() {
                    return Ok(
                        if room
                            .resume_batch(
                                &mut self.fires,
                                connection,
                                &progress,
                                &mut inv.food,
                                now,
                                bins,
                                staging,
                                spice,
                            )
                            .is_ok()
                        {
                            "已取一份，继续下一份"
                        } else {
                            "已取一份，备齐余下用料即可继续"
                        },
                    );
                }
            }
            Action::ResumeBatch => {
                room.resume_batch(
                    &mut self.fires,
                    connection,
                    &progress,
                    &mut inv.food,
                    now,
                    bins,
                    staging,
                    spice,
                )?;
                return Ok("开始下一份");
            }
            Action::ClearPreparation { slot } => {
                if room.active.is_some() {
                    return Err("先结束挑战或代工");
                }
                let part = parts::discard(at, bins, staging, slot)?;
                room.returns.extend(part.utensils());
                room.return_to_kitchen(&mut inv.food, bins, staging);
                return Ok("已清理这份半成品");
            }
            Action::Cancel => {
                if room.queue.is_some_and(|batch| batch.mode == Mode::Replica) {
                    room.queue = None;
                    return Ok("已停止安排下一份");
                }
                room.close();
            }
            Action::BeginPractice { at: site, cut } => {
                if connection.owner() != Some(at)
                    || room.active.is_some()
                    || room.in_use()
                    || room.lesson.is_some()
                    || room.served.is_some()
                    || room.queue.is_some()
                {
                    return Err("请在空闲的工位练习");
                }
                let technique = connection.practice_at(site).ok_or("当前工位没有练习")?;
                if (technique == Technique::Cutting) != cut.is_some() {
                    return Err("刀法练习需要切配板");
                }
                room.lesson = Some(Lesson {
                    at: site,
                    cut: cut.map(|style| CutRhythm::new(style, now, false)),
                    technique,
                    started_at: now,
                    next: 0,
                    hits: 0,
                    gold_hits: 0,
                });
                return Ok("已开始独立练习");
            }
            Action::Practice {
                beat,
                gesture,
                sub_tick_ms,
            } => {
                let lesson = room.lesson.as_mut().ok_or("先选择技法开始练习")?;
                let prompt = lesson.prompt().ok_or("练习已经结束")?;
                let now = now + u64::from(sub_tick_ms.min(49));
                if prompt.beat != beat {
                    return Err("按练习提示操作");
                }
                if let Some(clock) = &mut lesson.cut {
                    if gesture != Gesture::Key || !clock.strike(now) {
                        room.lesson = None;
                        return Ok("练习结束，可再练一次");
                    }
                    if clock.next_ms().is_none() {
                        let gold = clock.gold();
                        room.lesson = None;
                        self.progress.techniques |= 1 << Technique::Cutting as u8;
                        self.progress.check_learning();
                        if gold {
                            self.progress.record_perfect_group(Technique::Cutting);
                        }
                        return Ok("已掌握这项技法");
                    }
                    return Ok("");
                }
                let timing_error = prompt.due_ms.map_or(0, |due| now.abs_diff(due));
                let (hit, gold) =
                    run::practice_accuracy(lesson.technique, beat, gesture, timing_error);
                lesson.hits += u8::from(hit);
                lesson.gold_hits += u8::from(gold);
                lesson.next += 1;
                if lesson.prompt().is_none() {
                    let pass = if lesson.technique == Technique::Turning {
                        lesson.hits >= 3
                    } else {
                        lesson.hits == lesson.next
                    };
                    let technique = lesson.technique;
                    let perfect = lesson.gold_hits == lesson.next;
                    room.lesson = None;
                    if perfect {
                        self.progress.record_perfect_group(technique);
                    }
                    if pass {
                        self.progress.techniques |= 1 << technique as u8;
                        self.progress.check_learning();
                    }
                    return Ok(if pass {
                        "已掌握这项技法"
                    } else {
                        "练习结束，可再练一次"
                    });
                }
            }
        }
        room.return_to_kitchen(&mut inv.food, bins, staging);
        Ok("")
    }

    pub(crate) fn tick(
        &mut self,
        world: &World<DenseSection>,
        food: &mut FoodBook,
        bins: &mut [crate::OutputBin],
        tick: u64,
        inputs: &tray::Inputs,
    ) {
        self.fires.tick(inputs);
        let now = tick.saturating_mul(50);
        if tick.is_multiple_of(10) {
            let sites: Vec<_> = self
                .rooms
                .iter()
                .flat_map(|r| {
                    r.jobs
                        .iter()
                        .map(StationJob::at)
                        .chain(r.boards.iter().map(|b| b.at))
                })
                .collect();
            for at in sites {
                if let Some(owner) = Self::local_owner(world, at) {
                    self.follow_device(at, owner);
                }
            }
        }
        let mounts = &self.mounts;
        for room in &mut self.rooms {
            room.tick_boards(now, food, world, &mut self.progress);
            room.advance_jobs(world, food, tick, mounts);
            if room.cut_lesson().is_some_and(|r| r.missed(now)) {
                room.lesson = None;
            }
            let connected = room.active.as_ref().is_some_and(|order| {
                matches!(order.run.mode, Mode::Challenge | Mode::Replica)
                    && order.run.supports(&{
                        let mut connection = Connection::scan(world, room.anchor);
                        for device in &mut connection.devices {
                            device.grill = mounts
                                .iter()
                                .find_map(|&(at, mount)| (at == device.at).then_some(mount));
                        }
                        connection
                    })
            });
            if let Some(order) = &room.active
                && order.run.mode == Mode::Challenge
                && (order.run.expired(now) || !connected)
            {
                room.close();
            }
            if let Some(order) = &mut room.active
                && let Some(cell) = order.board
                && let Some(rhythm) = cell.rhythm
            {
                let at = order
                    .run
                    .workstations()
                    .find(|(id, _, _)| *id == cell.lane)
                    .map(|v| v.1);
                if rhythm.missed(now)
                    || at.is_none_or(|p| !order.run.has_fixture(world, cell.lane, p))
                {
                    if order.run.mode == Mode::Challenge {
                        room.close();
                    } else {
                        order.run.mark_mistake();
                        order.board.as_mut().unwrap().rhythm = None;
                    }
                } else if rhythm.next_ms().is_none() && now >= rhythm.finish_ms() {
                    if !rhythm.assisted && !rhythm.gold() {
                        order.run.mark_mistake();
                    }
                    if let Ok(RunResult::InProgress) =
                        order
                            .run
                            .apply(cell.lane, at.unwrap(), Beat::Cut, Gesture::Key, now)
                    {
                        let board = order.board.as_mut().unwrap();

                        board.ready = true;
                        board.rhythm = None;
                        if rhythm.gold() {
                            self.progress.record_perfect_group(Technique::Cutting);
                        }
                    }
                }
            }
            if let Some(order) = &mut room.active
                && order.run.mode != Mode::Challenge
            {
                let working = connected && order.tray.iter().all(|&s| food.fresh_enough(s));
                if order.run.mode == Mode::Replica && order.working != working {
                    for item in &mut order.tray {
                        *item = food.relocate(
                            *item,
                            if working {
                                Storage::Working
                            } else {
                                Storage::Air(room.anchor)
                            },
                        );
                    }
                    order.working = working;
                }
                if order.run.mode == Mode::Replica && order.run.advance_replication(now, working) {
                    let quality = Quality::Good;
                    let (recipe, mode) = room.finish(food, quality);
                    self.progress.record_served(recipe, mode, quality, 0);
                }
            }
            if tick.is_multiple_of(20) {
                room.returns
                    .extend(food.rot_slot(&mut room.served).into_iter().flatten());
                if !room.returns.is_empty() {
                    let mut connection = Connection::scan(world, room.anchor);
                    connection.order_storage(bins);
                    let staging = &StorageLinks::new(&connection, world);
                    room.return_to_kitchen(food, bins, staging);
                }
            }
        }
    }

    pub(crate) fn interrupt_saved_challenges(
        &mut self,
        world: &World<DenseSection>,
        food: &mut FoodBook,
        bins: &mut [crate::OutputBin],
    ) {
        for room in &mut self.rooms {
            if room
                .active
                .as_ref()
                .is_some_and(|order| order.run.mode == Mode::Challenge)
            {
                room.close();
                let mut connection = Connection::scan(world, room.anchor);
                connection.order_storage(bins);
                room.return_to_kitchen(food, bins, &StorageLinks::new(&connection, world));
            }
        }
    }

    pub(crate) fn food_stacks(&self) -> impl Iterator<Item = Stack> + '_ {
        self.displays()
            .map(|(_, stack)| stack)
            .chain(self.rooms.iter().flat_map(|room| {
                room.hand
                    .iter()
                    .flat_map(|h| h.contents().iter().copied())
                    .chain(room.boards.iter().flat_map(|j| j.inputs.iter().copied()))
                    .chain(room.jobs.iter().flat_map(StationJob::contents))
                    .chain(room.returns.iter().copied())
                    .chain(room.served)
                    .chain(
                        room.active
                            .iter()
                            .flat_map(|order| order.tray.iter().copied()),
                    )
            }))
    }
}

#[cfg(test)]
mod personal_times {
    use super::*;
    #[test]
    fn faster_good_run_never_sets_the_automatic_clock() {
        let mut p = Progress::default();
        let recipe = Recipe::Burger;
        p.record_served(recipe, Mode::Daily, Quality::Good, 1);
        p.record_served(recipe, Mode::Challenge, Quality::Good, 40_000);
        assert_eq!(p.automation_ms(recipe), None);
        p.record_served(recipe, Mode::Challenge, Quality::Perfect, 48_000);
        p.record_served(recipe, Mode::Challenge, Quality::Good, 39_000);
        assert_eq!(p.dish(recipe).best_ms, Some(39_000));
        assert_eq!(p.automation_ms(recipe), Some(60_000));
        p.record_served(recipe, Mode::Challenge, Quality::Perfect, 44_001);
        assert_eq!(p.automation_ms(recipe), Some(56_000));
        p.record_served(recipe, Mode::Challenge, Quality::Perfect, 44_000);
        p.record_served(recipe, Mode::Replica, Quality::Good, 0);
        assert_eq!(p.automation_ms(recipe), Some(55_000));
        assert_eq!(p.automation_ms(Recipe::SushiPlatter), None);
        assert_eq!(Progress::default().automation_ms(recipe), None);
    }
}
