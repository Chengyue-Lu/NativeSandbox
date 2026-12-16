//! Items in hand stay with this kitchen while switching tools. Ordinary
//! stacks use the same click, split, merge and swap as the inventory.
use super::*;
use crate::kitchen::{Fixture, Inlet};
use tray::Ingredient;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HandSlot {
    Bag(usize),
    Drawer(usize),
    Vessel(usize),
    Inlet(BlockPosition, Option<usize>),
    Board(BlockPosition),
    Out(BlockPosition),
    Pack(Recipe, Option<usize>),
    Meal,
}
impl HandSlot {
    pub fn at(self, owner: BlockPosition) -> BlockPosition {
        match self {
            Self::Inlet(at, _) | Self::Board(at) | Self::Out(at) => at,
            _ => owner,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Hand {
    pub(super) from: HandSlot,
    pub(super) item: Ingredient,
}
impl Hand {
    pub(super) fn contents(&self) -> &[Stack] {
        match &self.item {
            Ingredient::Raw(s) => std::slice::from_ref(s),
            Ingredient::Part(p) => p.contents(),
        }
    }
    fn relocate(&mut self, at: BlockPosition, food: &mut FoodBook) {
        match &mut self.item {
            Ingredient::Raw(s) => *s = food.relocate(*s, Storage::Carried),
            Ingredient::Part(p) => {
                for s in &mut p.inputs {
                    *s = food.relocate(*s, Storage::Air(at));
                }
            }
        }
    }
}
impl Room {
    pub fn cursor(&self) -> Option<SlotView> {
        Some(match &self.hand.as_ref()?.item {
            Ingredient::Raw(s) => SlotView {
                stack: *s,
                portion: None,
            },
            Ingredient::Part(p) => SlotView {
                stack: p.inputs[0],
                portion: Some(p.view(self.anchor, 0)),
            },
        })
    }
    pub(crate) fn use_hand_unit(&mut self) {
        match self.hand.as_mut().map(|h| &mut h.item) {
            Some(Ingredient::Raw(stack)) if stack.count > 1 => *stack = stack.food_suffix(1),
            _ => self.hand = None,
        }
    }

    pub(crate) fn hold_sheet(&mut self, stack: Stack, at: BlockPosition, food: &mut FoodBook) {
        let part = Preparation::sheet(self.anchor, food.relocate(stack, Storage::Air(self.anchor)));
        self.hand = Some(Hand {
            from: HandSlot::Out(at),
            item: Ingredient::Part(part),
        });
    }
    pub(crate) fn hold_output(&mut self, stack: Stack, at: BlockPosition, food: &mut FoodBook) {
        self.hand = Some(Hand {
            from: HandSlot::Out(at),
            item: Ingredient::Raw(food.relocate(stack, Storage::Carried)),
        });
    }
    fn exchange(
        &mut self,
        slot: HandSlot,
        right: bool,
        inv: &mut Inventory,
        bins: &mut [crate::OutputBin],
        staging: [Option<BlockPosition>; 2],
    ) -> Result<(), &'static str> {
        if let HandSlot::Drawer(i) = slot
            && self.hand.is_none()
            && parts::get(self.anchor, bins, staging, i).is_some()
        {
            let p = parts::discard(self.anchor, bins, staging, i)?;
            self.hand = Some(Hand {
                from: slot,
                item: Ingredient::Part(p),
            });
            return Ok(());
        }
        if let Some(Hand {
            item: Ingredient::Part(part),
            ..
        }) = &mut self.hand
        {
            let HandSlot::Drawer(i) = slot else {
                return Err("半成品只能放回本厨房");
            };
            if !staged_cell(bins, staging, i).is_some_and(|s| s.is_none()) {
                return Err("请选择空余暂存格");
            }
            parts::put(part, bins, staging, &mut inv.food)?;
            self.hand = None;
            return Ok(());
        }
        let mut held = self.cursor().map(|v| v.stack);
        let capacity = held.map_or(0, |s| s.item.capacity());
        match slot {
            HandSlot::Bag(i) => {
                let mut cell = *inv.slot_mut(i).ok_or("没有这个背包格")?;
                crate::workbench::click(
                    &mut cell,
                    &mut held,
                    right,
                    &mut inv.food,
                    Storage::Carried,
                    capacity,
                );
                *inv.slot_mut(i).unwrap() = cell;
            }
            HandSlot::Drawer(i) => {
                if held.is_some_and(|s| !super::super::stores(s.item)) {
                    return Err("这里不能存放该物品");
                }
                let mut index = i;
                let bin = staging
                    .into_iter()
                    .flatten()
                    .filter_map(|p| bins.iter().position(|b| b.position == p))
                    .find(|&n| {
                        let size = bins[n].slots().len() + bins[n].preparations.len();
                        if index < size {
                            true
                        } else {
                            index -= size;
                            false
                        }
                    })
                    .ok_or("没有接入的储物格")?;
                let place = bins[bin].stored_food();
                let cell = bins[bin]
                    .slots_mut()
                    .get_mut(index)
                    .ok_or("半成品占用该格")?;
                crate::workbench::click(cell, &mut held, right, &mut inv.food, place, capacity);
            }
            HandSlot::Vessel(i) => {
                if held.is_some_and(|s| !vessel(s.item)) {
                    return Err("这里放餐具");
                }
                let cell = self.stock.vessels.get_mut(i).ok_or("没有这个餐具格")?;
                crate::workbench::click(
                    cell,
                    &mut held,
                    right,
                    &mut inv.food,
                    Storage::Sealed(self.anchor),
                    capacity,
                );
            }
            _ => unreachable!(),
        }
        let from = self
            .hand
            .as_ref()
            .filter(|h| held.is_some_and(|s| h.contents()[0].item == s.item))
            .map_or(slot, |h| h.from);
        self.hand = held.map(|s| Hand {
            from,
            item: Ingredient::Raw(s),
        });
        Ok(())
    }
    pub(super) fn touch(
        &mut self,
        slot: HandSlot,
        right: bool,
        conn: &Connection,
        trays: &mut tray::Inputs,
        inv: &mut Inventory,
        bins: &mut [crate::OutputBin],
        staging: [Option<BlockPosition>; 2],
    ) -> Result<&'static str, &'static str> {
        let owner = self.anchor;
        let at = slot.at(owner);
        if self.active.is_some() || self.lesson.is_some() {
            return Err("本次操作期间不能换料");
        }
        let fixture = conn.devices.iter().find(|d| d.at == at).map(|d| d.fixture);
        if conn.owner() != Some(owner) || (at != owner && fixture.is_none()) {
            return Err("设备不在本厨房");
        }
        match slot {
            HandSlot::Bag(_) | HandSlot::Drawer(_) | HandSlot::Vessel(_) => {
                self.exchange(slot, right, inv, bins, staging)?
            }
            HandSlot::Out(_) | HandSlot::Meal => {
                if self.hand.is_some() {
                    return Err("请先放下手中的物品");
                }
                let item = if slot == HandSlot::Meal {
                    Ingredient::Raw(self.served.take().ok_or("没有待取料理")?)
                } else {
                    let idx = self
                        .jobs
                        .iter()
                        .position(|j| j.at() == at)
                        .ok_or("工位没有可取的物品")?;
                    let item = self.jobs[idx].pickup(owner)?;
                    self.jobs.remove(idx);
                    item
                };
                self.hand = Some(Hand { from: slot, item });
            }
            HandSlot::Board(_) => {
                if fixture != Some(Fixture::Board) {
                    return Err("请选择切配板");
                }
                if let Some(i) = self.boards.iter().position(|b| b.at == at) {
                    if self.hand.is_some() {
                        return Err("请先放下手中的物品");
                    }
                    let (item, returned) = self.boards[i].pickup(owner)?;
                    self.returns.extend(returned);
                    self.boards.remove(i);
                    self.hand = Some(Hand { from: slot, item });
                } else {
                    let Some(hand) = &mut self.hand else {
                        return Ok("");
                    };
                    if !trays.at(at).is_empty() {
                        return Err("切配板已有食材");
                    }
                    let mut board = board::BoardJob::on_board(at, &hand.item)?;
                    for s in &mut board.inputs {
                        *s = inv.food.relocate(*s, Storage::Air(at));
                    }
                    self.boards.push(board);
                    match &mut hand.item {
                        Ingredient::Raw(s) if s.count > 1 => *s = s.food_suffix(1),
                        _ => self.hand = None,
                    }
                }
            }
            HandSlot::Inlet(_, index) | HandSlot::Pack(_, index) => {
                if self.is_cutting(at) {
                    return Err("切配板已有食材");
                }
                let form = match slot {
                    HandSlot::Pack(r, _) => Inlet::Challenge(r),
                    _ => self
                        .jobs
                        .iter()
                        .find(|j| j.at() == at)
                        .map_or(Inlet::Idle(fixture), Inlet::Running),
                };
                let mut row = trays.at(at).to_vec();
                if let Some(hand) = &mut self.hand {
                    if matches!(&hand.item,Ingredient::Part(p) if p.owner!=owner) {
                        return Err("请在原厨房继续加工");
                    }
                    let key = tray::key(&hand.item);
                    if !tray::accepts(form, &row, key) {
                        return Err("当前格不接受这份材料");
                    }
                    let max = match &hand.item {
                        Ingredient::Raw(s) if !right => s.count,
                        _ => 1,
                    };
                    for n in 0..max {
                        if n > 0 && !tray::accepts(form, &row, key) {
                            break;
                        }
                        let mut next = hand.item.clone();
                        match &mut next {
                            Ingredient::Raw(s) => {
                                *s = inv.food.relocate(s.single(), Storage::Air(at))
                            }
                            Ingredient::Part(p) => {
                                for s in &mut p.inputs {
                                    *s = inv.food.relocate(*s, Storage::Air(at));
                                }
                            }
                        }
                        row.push(next);
                        match &mut hand.item {
                            Ingredient::Raw(s) if s.count > 1 => *s = s.food_suffix(1),
                            _ => {
                                self.hand = None;
                                break;
                            }
                        }
                    }
                } else if let Some(index) = index {
                    if index >= row.len() {
                        return Err("没有这份材料");
                    }
                    let mut item = row.remove(index);
                    if let Ingredient::Raw(s) = &mut item {
                        let similar = row
                            .iter()
                            .filter(|v| matches!(v,Ingredient::Raw(one) if one.item==s.item))
                            .count();
                        let n = if right {
                            (similar + 1).div_ceil(2)
                        } else {
                            similar + 1
                        };
                        let mut dest = [Some(*s)];
                        for _ in 1..n {
                            let Some(i) = row
                                .iter()
                                .position(|v| matches!(v,Ingredient::Raw(one) if one.item==s.item))
                            else {
                                break;
                            };
                            let Ingredient::Raw(piece) = row[i] else {
                                break;
                            };
                            if inv.food.deposit_into(&mut dest, piece, Storage::Carried) != 0 {
                                break;
                            }
                            row.remove(i);
                        }
                        *s = dest[0].unwrap();
                    }
                    if let Ingredient::Part(p) = &mut item {
                        p.owner = owner;
                    }
                    self.hand = Some(Hand { from: slot, item });
                }
                trays.set(at, row);
            }
        }
        if let Some(hand) = &mut self.hand {
            hand.relocate(owner, &mut inv.food);
        }
        self.return_to_kitchen(&mut inv.food, bins, staging);
        Ok("")
    }
    pub(super) fn settle(
        &mut self,
        inv: &mut Inventory,
        bins: &mut [crate::OutputBin],
        staging: [Option<BlockPosition>; 2],
        trays: &mut tray::Inputs,
    ) -> Result<&'static str, &'static str> {
        let Some(mut hand) = self.hand.take() else {
            return Ok("");
        };
        match &mut hand.item {
            Ingredient::Raw(s) => {
                if inv.deposit_whole(*s) || deposit_staged(bins, staging, &mut inv.food, *s) {
                    return Ok("");
                }
            }
            Ingredient::Part(p) => {
                if parts::put(p, bins, staging, &mut inv.food).is_ok() {
                    return Ok("");
                }
                let src = hand.from.at(self.anchor);
                if src != self.anchor || staging[0].is_none() {
                    if trays.at(src).is_empty() && !self.occupied(src) {
                        trays.set(src, vec![hand.item]);
                        return Ok("备料留在原工位");
                    }
                }
            }
        }
        self.hand = Some(hand);
        Ok("未放下的物品保留在厨房光标")
    }
}
