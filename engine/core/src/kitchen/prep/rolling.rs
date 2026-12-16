//! A roller owns its work even without a counter or an open cookbook.
//! These are portions of the original dough, not inventory items or orders.
use super::*;
use crate::kitchen::{Connection, Preparation};
const ROLL_TICKS: u16 = 25;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Rolling {
    pub at: BlockPosition,
    pending: Vec<Stack>,
    finished: Vec<Stack>,
    remaining: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct RollingView {
    pub waiting: usize,
    pub sheets: usize,
    pub progress: f32,
}
impl Rolling {
    pub(super) fn busy(&self) -> bool {
        !self.pending.is_empty()
    }
    pub(super) fn contents(&self) -> impl Iterator<Item = Stack> + '_ {
        self.pending.iter().chain(&self.finished).copied()
    }
    pub(super) fn tick(&mut self, world: &World<DenseSection>, food: &mut FoodBook, tick: u64) {
        if tick.is_multiple_of(20) {
            self.finished.retain(|s| food.fresh_enough(*s));
            self.pending.retain(|s| food.fresh_enough(*s));
        }
        let Some(current) = self.pending.last_mut() else {
            return;
        };
        if Fixture::at(world, self.at) != Some(Fixture::Rolling) {
            *current = food.relocate(*current, Storage::Air(self.at));
            return;
        }
        *current = food.relocate(*current, Storage::Working);
        self.remaining = self.remaining.saturating_sub(1);
        if self.remaining == 0 {
            let sheet = self.pending.pop().expect("one portion on roller");
            self.finished
                .push(food.relocate(sheet, Storage::Air(self.at)));
            self.remaining = ROLL_TICKS;
        }
    }
}

impl Preparations {
    pub(crate) fn rolling_view(&self, at: BlockPosition) -> Option<RollingView> {
        let work = self.rollers.iter().find(|r| r.at == at)?;
        Some(RollingView {
            waiting: work.pending.len(),
            sheets: work.finished.len(),
            progress: if work.busy() {
                1. - work.remaining as f32 / ROLL_TICKS as f32
            } else {
                1.
            },
        })
    }
    pub(crate) fn roll(
        &mut self,
        at: BlockPosition,
        all: bool,
        inventory: &mut Inventory,
    ) -> Result<&'static str, &'static str> {
        if self.busy(at) {
            return Err("这块板正在加工");
        }
        let mut pending = Vec::new();
        let mut row = self.inputs.at(at).to_vec();
        while let Some(portion) =
            tray::pull(&mut row, &inventory.food, |s| s.item == Item::DirectDough)
        {
            pending.push(inventory.food.relocate(portion, Storage::Air(at)));
            if !all {
                break;
            }
        }
        if pending.is_empty() {
            return Err("请在板上放入直接面团");
        }
        self.inputs.set(at, row);
        pending.reverse();
        if let Some(work) = self.rollers.iter_mut().find(|v| v.at == at) {
            work.pending = pending;
            work.remaining = ROLL_TICKS;
        } else {
            self.rollers.push(Rolling {
                at,
                pending,
                remaining: ROLL_TICKS,
                finished: Vec::new(),
            });
        }
        Ok("开始擀皮")
    }
    pub(crate) fn take_sheet(&mut self, at: BlockPosition) -> Result<Stack, &'static str> {
        self.rollers
            .iter_mut()
            .find(|r| r.at == at)
            .and_then(|r| r.finished.pop())
            .ok_or("没有擀好的面皮")
    }
    pub(crate) fn store_sheets(
        &mut self,
        at: BlockPosition,
        world: &World<DenseSection>,
        bins: &mut [crate::OutputBin],
        food: &mut FoodBook,
    ) -> Result<&'static str, &'static str> {
        let mut connection = Connection::from_fixture(world, at);
        connection.order_storage(bins);
        let owner = connection.owner().ok_or("面皮留在板上，接入厨房后可转存")?;
        let work = self
            .rollers
            .iter_mut()
            .find(|r| r.at == at)
            .ok_or("板上没有面皮")?;
        let mut moved = 0;
        for pos in connection.staging_positions(world) {
            let Ok(index) = bins.binary_search_by_key(&pos, |bin| bin.position) else {
                continue;
            };
            let bin = &mut bins[index];
            while let Some(slot) = bin.empty_slot() {
                let Some(piece) = work.finished.pop() else {
                    break;
                };
                if food.fresh_enough(piece) {
                    let piece = food.relocate(piece, bin.stored_food());
                    bin.preparations
                        .insert(slot, Preparation::sheet(owner, piece));
                    moved += 1;
                }
            }
        }
        if moved == 0 {
            Err("需要擀好的面皮和空余储物格")
        } else if work.finished.is_empty() {
            Ok("面皮已收好")
        } else {
            Ok("储物格已满，剩余面皮留在板上")
        }
    }
    pub(crate) fn cut_noodles(
        &mut self,
        at: BlockPosition,
        world: &World<DenseSection>,
        inventory: &mut Inventory,
    ) -> Result<&'static str, &'static str> {
        let index = self
            .batches
            .binary_search_by_key(&at, |batch| batch.at)
            .err()
            .ok_or("先取出本批成品")?;
        if self.busy(at) {
            return Err("请先擀完当前一批");
        }
        let local = self.rollers.iter_mut().find(|r| r.at == at).and_then(|r| {
            r.finished.retain(|s| inventory.food.fresh_enough(*s));
            r.finished.pop()
        });
        let input = if let Some(portion) = local {
            portion
        } else {
            let owner = Connection::from_fixture(world, at).owner().unwrap_or(at);
            let mut row = self.inputs.at(at).to_vec();
            let n=row.iter().position(|v|matches!(v,tray::Ingredient::Part(p) if p.view(owner,0).local && p.view(owner,0).state==crate::kitchen::PreparationState::Sheet && inventory.food.fresh_enough(p.contents()[0]))).ok_or("请把面皮放到揉面板")?;
            let tray::Ingredient::Part(part) = row.remove(n) else {
                unreachable!()
            };
            self.inputs.set(at, row);
            part.contents()[0]
        };
        let recipe = Recipe::HandmadeNoodles;
        self.batches.insert(
            index,
            Batch {
                at,
                slot: 0,
                recipe,
                progress: 0,
                suitable_progress: 0,
                required: recipe.ticks().saturating_sub(u32::from(ROLL_TICKS)).max(1) * 4,
                temperature: 20,
                inputs: vec![inventory.food.relocate(input, Storage::Working)],
                returns: vec![],
                outputs: vec![],
            },
        );
        Ok("已取一份面皮切面")
    }
}
