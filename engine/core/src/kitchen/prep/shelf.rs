//! The rack uses the same batches, food clock and vessel returns as every
//! other preparation. Only placing and lifting one physical unit differ.
use super::*;
use crate::kitchen::{Room, SlotView};

pub const SHELF_SLOTS: usize = 6;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShelfAction {
    /// Drag one item to a cell, or shift-click to fill free cells in order.
    Load {
        bag: usize,
        slot: Option<usize>,
    },
    Touch {
        slot: usize,
        quick: bool,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct ShelfSlot {
    pub stack: Stack,
    pub remaining_ticks: u32,
    pub recipe: Recipe,
}
pub type ShelfView = [Option<ShelfSlot>; SHELF_SLOTS];

impl Preparations {
    pub(crate) fn shelf(&self, at: BlockPosition) -> ShelfView {
        let mut cells = [None; SHELF_SLOTS];
        for b in self.batches[self.first_at(at)..]
            .iter()
            .take_while(|b| b.at == at)
        {
            if b.recipe.fixture() != Fixture::AgingRack {
                continue;
            }
            let stack = if b.done() {
                b.outputs.first().or(b.returns.first())
            } else {
                b.inputs.first()
            };
            if let (Some(cell), Some(&stack)) = (cells.get_mut(b.slot), stack) {
                *cell = Some(ShelfSlot {
                    stack,
                    recipe: b.recipe,
                    remaining_ticks: (b.required - b.progress).div_ceil(4),
                });
            }
        }
        cells
    }

    fn load_shelf(
        &mut self,
        at: BlockPosition,
        slot: usize,
        stack: Stack,
        food: &mut FoodBook,
    ) -> Result<(), &'static str> {
        if slot >= SHELF_SLOTS {
            return Err("无效的架位");
        }
        let index = self
            .batches
            .binary_search_by_key(&(at, slot), |b| (b.at, b.slot))
            .err()
            .ok_or("此格已有物品")?;
        let one = stack.single();
        let input = [SlotView {
            stack: one,
            portion: None,
        }];
        let recipe = Recipe::for_station(Fixture::AgingRack)
            .find(|r| r.matches(&input))
            .ok_or("熟成架只收鲜奶酪、肉汤或高汤")?;
        if !food.fresh_enough(one) {
            return Err("食材已经腐败");
        }
        let mut staged = vec![tray::Ingredient::Raw(one)];
        let batch = Batch::from_load(at, slot, recipe, food, &mut staged)?;
        self.batches.insert(index, batch);
        Ok(())
    }

    pub(crate) fn shelf_action(
        &mut self,
        at: BlockPosition,
        action: ShelfAction,
        room: &mut Room,
        inv: &mut Inventory,
    ) -> Result<Option<Item>, &'static str> {
        match action {
            ShelfAction::Load {
                bag,
                slot: Some(slot),
            } => {
                let stack = inv.held(bag).ok_or("请选背包中的材料")?;
                self.load_shelf(at, slot, stack, &mut inv.food)?;
                inv.take(bag, 1);
            }
            ShelfAction::Load { bag, slot: None } => {
                let mut placed = false;
                for (index, cell) in self.shelf(at).iter().enumerate() {
                    if cell.is_some() {
                        continue;
                    }
                    let Some(stack) = inv.held(bag) else { break };
                    match self.load_shelf(at, index, stack, &mut inv.food) {
                        Ok(()) => {
                            inv.take(bag, 1);
                            placed = true;
                        }
                        Err(_) if placed => break,
                        Err(e) => return Err(e),
                    }
                }
                if !placed {
                    return Err("熟成架已满");
                }
            }
            ShelfAction::Touch { slot, quick } => {
                if let Some(held) = room.cursor() {
                    if held.portion.is_some() {
                        return Err("请先放下手中的物品");
                    }
                    self.load_shelf(at, slot, held.stack, &mut inv.food)?;
                    room.use_hand_unit();
                    return Ok(None);
                }
                let Ok(i) = self
                    .batches
                    .binary_search_by_key(&(at, slot), |b| (b.at, b.slot))
                else {
                    return Ok(None);
                };
                let batch = &mut self.batches[i];
                let product = batch
                    .outputs
                    .first()
                    .map(|s| s.item)
                    .filter(|&item| item == batch.recipe.product());
                if quick {
                    // Deposit the food and its vessel together or leave both
                    // on the shelf. An unfinished input is still in its bowl.
                    batch.cancel(inv)?;
                    self.batches.remove(i);
                } else {
                    let stack = if batch.done() {
                        self.pick_output(i, false)?.0
                    } else {
                        let raw = *batch.inputs.first().ok_or("没有待取物品")?;
                        self.batches.remove(i);
                        raw
                    };
                    room.hold_output(stack, at, &mut inv.food);
                }
                return Ok(product);
            }
        }
        Ok(None)
    }
}
