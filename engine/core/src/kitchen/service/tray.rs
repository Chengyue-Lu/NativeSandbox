//! Physical input slots. Only explicit transfers can move food here from a
//! bag or store. Ordinary processes never consult the stock of another site.
use super::*;

use crate::kitchen::{Inlet, ports::Key};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Bag(usize),
    Drawer(usize),
    Portion(usize),
    Vessels(usize),
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) enum Ingredient {
    Raw(Stack),
    Part(Preparation),
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct Inputs(Vec<(BlockPosition, Vec<Ingredient>)>);

#[derive(Clone, Copy, Debug)]
pub struct SlotView {
    pub stack: Stack,
    pub portion: Option<PreparationView>,
}

pub(super) fn key(item: &Ingredient) -> Key {
    match item {
        Ingredient::Raw(s) => Key::stack(*s),
        Ingredient::Part(p) => Key {
            units: 1,
            item: p.inputs[0].item,
            origin: crate::kitchen::menu::origin_of(p.inputs[0]),
            state: Some(p.state),
        },
    }
}
pub(super) fn accepts(form: Inlet<'_>, row: &[Ingredient], extra: Key) -> bool {
    let mut keys: Vec<_> = row.iter().map(key).collect();
    keys.push(extra);
    form.allows(&keys)
}
impl Inputs {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(crate) fn at(&self, at: BlockPosition) -> &[Ingredient] {
        self.0
            .iter()
            .find(|(p, _)| *p == at)
            .map_or(&[], |(_, v)| v.as_slice())
    }
    pub(crate) fn set(&mut self, at: BlockPosition, next: Vec<Ingredient>) {
        if let Some(index) = self.0.iter().position(|(p, _)| *p == at) {
            if next.is_empty() {
                self.0.swap_remove(index);
            } else {
                self.0[index].1 = next;
            }
        } else if !next.is_empty() {
            self.0.push((at, next));
        }
    }
    pub(crate) fn attach(&mut self, at: BlockPosition, owner: BlockPosition) {
        if let Some((_, row)) = self.0.iter_mut().find(|(p, _)| *p == at) {
            for input in row {
                if let Ingredient::Part(p) = input
                    && p.owner == at
                {
                    p.owner = owner;
                }
            }
        }
    }
    pub(crate) fn has_owner(&self, owner: BlockPosition) -> bool {
        self.0.iter().any(|(at, row)| {
            *at == owner
                || row
                    .iter()
                    .any(|i| matches!(i,Ingredient::Part(p) if p.owner==owner))
        })
    }
    pub(crate) fn view(&self, at: BlockPosition, food: &FoodBook) -> Vec<SlotView> {
        self.at(at)
            .iter()
            .enumerate()
            .map(|(slot, v)| match v {
                Ingredient::Raw(stack) => SlotView {
                    stack: *stack,
                    portion: None,
                },
                Ingredient::Part(p) => {
                    let mut view = p.view(p.owner, slot);
                    view.spoilage = p
                        .inputs
                        .iter()
                        .filter_map(|&s| food.reading(s).map(|r| r.spoilage))
                        .max()
                        .unwrap_or(0);
                    SlotView {
                        stack: p.inputs[0],
                        portion: Some(view),
                    }
                }
            })
            .collect()
    }
    pub(crate) fn food_stacks(&self) -> impl Iterator<Item = Stack> + '_ {
        self.0
            .iter()
            .flat_map(|(_, v)| v)
            .flat_map(|i| match i {
                Ingredient::Raw(s) => std::slice::from_ref(s),
                Ingredient::Part(p) => p.contents(),
            })
            .copied()
    }
    pub(crate) fn place_bag(
        &mut self,
        at: BlockPosition,
        bag: usize,
        inv: &mut Inventory,
        whole: bool,
        form: Inlet<'_>,
    ) -> Result<&'static str, &'static str> {
        let stack = inv.held(bag).ok_or("请选背包中的材料")?;
        let mut row = self.at(at).to_vec();
        if !super::super::stores(stack.item) {
            return Err("这件物品不能放上工位");
        }
        for n in 0..if whole { stack.count } else { 1 } {
            if !accepts(form, &row, Key::stack(stack)) {
                if n > 0 {
                    break;
                }
                return Err("当前工序不收这件材料或份数已够");
            }
            let raw = take_one(inv.slot_mut(bag).ok_or("没有这个背包格")?)?;
            row.push(Ingredient::Raw(inv.food.relocate(raw, Storage::Air(at))));
        }
        self.set(at, row);
        Ok("已放入工位")
    }
    pub(crate) fn take_raw(
        &mut self,
        at: BlockPosition,
        slot: usize,
        inv: &mut Inventory,
    ) -> Result<&'static str, &'static str> {
        let mut row = self.at(at).to_vec();
        let Some(Ingredient::Raw(stack)) = row.get(slot) else {
            return Err("请从厨台取回半成品");
        };
        if inv.deposit(*stack) != 0 {
            return Err("背包已满");
        }
        row.remove(slot);
        self.set(at, row);
        Ok("已取回材料")
    }
    pub(super) fn transfer(
        &mut self,
        owner: BlockPosition,
        at: BlockPosition,
        source: Source,
        form: Inlet<'_>,
        inv: &mut Inventory,
        bins: &mut [crate::OutputBin],
        staging: &StorageLinks,
    ) -> Result<&'static str, &'static str> {
        let mut row = self.at(at).to_vec();
        let next = match source {
            Source::Bag(i) => return self.place_bag(at, i, inv, false, form),
            Source::Portion(i) => {
                let part = parts::get(owner, bins, staging, i).ok_or("请选择本厨房的半成品")?;
                if !accepts(
                    form,
                    &row,
                    Key {
                        units: 1,
                        item: part.inputs[0].item,
                        origin: crate::kitchen::menu::origin_of(part.inputs[0]),
                        state: Some(part.state),
                    },
                ) {
                    return Err("当前工序不收这份半成品");
                }
                let mut p = parts::discard(owner, bins, staging, i)?;
                for stack in &mut p.inputs {
                    *stack = inv.food.relocate(*stack, Storage::Air(at));
                }
                Ingredient::Part(p)
            }
            Source::Drawer(_) | Source::Vessels(_) => {
                let cell = match source {
                    Source::Drawer(i) => staged_cell(bins, staging, i),
                    Source::Vessels(i) => staging
                        .dish_bin(bins)
                        .and_then(|rack| rack.slots_mut().get_mut(i)),
                    _ => unreachable!(),
                }
                .ok_or("请选有效的材料格")?;
                if !accepts(form, &row, Key::stack(cell.ok_or("请选有物品的格子")?)) {
                    return Err("当前工序不收这件材料或份数已够");
                }
                Ingredient::Raw(inv.food.relocate(take_one(cell)?, Storage::Air(at)))
            }
        };
        row.push(next);
        self.set(at, row);
        Ok("已放入工位")
    }
    pub(super) fn lift(
        &mut self,
        owner: BlockPosition,
        at: BlockPosition,
        slot: usize,
        inv: &mut Inventory,
        bins: &mut [crate::OutputBin],
        staging: &StorageLinks,
    ) -> Result<&'static str, &'static str> {
        let mut row = self.at(at).to_vec();
        let Some(item) = row.get_mut(slot) else {
            return Err("投料格是空的");
        };
        let Ingredient::Part(part) = item else {
            return self.take_raw(at, slot, inv);
        };
        if part.owner != owner {
            return Err("请接回原厨房使用");
        }
        parts::put(part, bins, staging, &mut inv.food)?;
        row.remove(slot);
        self.set(at, row);
        Ok("已退回厨房暂存")
    }
}
fn take_one(cell: &mut Option<Stack>) -> Result<Stack, &'static str> {
    let item = cell.ok_or("请选有物品的格子")?.single();
    Stack::take_from(cell, 1);
    Ok(item)
}

pub(crate) fn pull(
    row: &mut Vec<Ingredient>,
    food: &FoodBook,
    predicate: impl Fn(Stack) -> bool,
) -> Option<Stack> {
    let i = row
        .iter()
        .position(|v| matches!(v,Ingredient::Raw(s) if food.fresh_enough(*s) && predicate(*s)))?;
    let Ingredient::Raw(item) = row.remove(i) else {
        unreachable!()
    };
    Some(item)
}
