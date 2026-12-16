//! Direct use, swapping a mount and mining its support share the same occupancy rules.
use super::*;
use crate::kitchen::{Fixture, Kitchen};

impl Survival {
    /// Resolve a single topmost item. Clients send the resolved position and item so
    /// a second event for the same basket cannot accidentally take the pot below it.
    pub fn kitchen_tool_at(
        &self,
        world: &World<DenseSection>,
        hit: BlockPosition,
    ) -> Option<(BlockPosition, Item)> {
        let state = world.block(hit)?;
        let kind = Fixture::decode(state).map(|d| d.0);
        if kind.is_some_and(Fixture::countertop)
            || crate::kitchen::is_kitchen(state)
            || kind == Some(Fixture::Stew)
        {
            let above = offset(hit, 1)?;
            if let Some(top) = Fixture::at(world, above).filter(|f| f.removable_tool()) {
                return Some((above, top.item()));
            }
        }
        let item = match kind? {
            Fixture::Stew => Item::KitchenBoilingPot,
            Fixture::Grill => self.chef.mount(hit)?.item(),
            tool if tool.removable_tool() => tool.item(),
            _ => return None,
        };
        Some((hit, item))
    }

    pub(super) fn check_kitchen_tool(&self, at: BlockPosition) -> Result<(), &'static str> {
        self.chef.can_detach(at)?;
        if self
            .chef_prep
            .rolling_view(at)
            .is_some_and(|v| v.waiting > 0 || v.sheets > 0)
        {
            return Err("请先处理板上的面皮");
        }
        if let Some(batch) = self.chef_prep.at(at) {
            return Err(if batch.ready {
                "请先取走成品和返还的器具"
            } else {
                "厨具正在加工，请先完成或停止加工"
            });
        }
        if !self.chef_prep.inputs.at(at).is_empty() {
            return Err("请先取走工位上的用料");
        }
        Ok(())
    }

    fn check_tool_stack(
        &self,
        world: &World<DenseSection>,
        at: BlockPosition,
    ) -> Result<(), &'static str> {
        if Fixture::at(world, at) == Some(Fixture::Steamer) {
            let stove = offset(at, -1).ok_or("蒸屉缺少下方煮锅")?;
            self.check_kitchen_tool(stove)?;
        }
        self.check_kitchen_tool(at)
    }

    pub(super) fn check_kitchen_support(
        &self,
        world: &World<DenseSection>,
        block: BlockPosition,
        state: BlockState,
    ) -> Result<(), &'static str> {
        let kitchen = Kitchen::from_part(block, state);
        if kitchen.is_some() || Fixture::decode(state).is_some() {
            self.check_tool_stack(world, block)?;
            if !self.chef.can_break_link(world, block) {
                return Err("这段连接正用于练习、挑战或代工");
            }
        }
        let support = |pos| {
            if let Some(above) = offset(pos, 1)
                && Fixture::at(world, above).is_some_and(Fixture::removable_tool)
            {
                self.check_tool_stack(world, above)?;
                return Err("请先取下上方厨具");
            }
            Ok(())
        };
        if let Some(table) = kitchen {
            self.chef.can_detach(table.anchor)?;
            support(table.anchor)?;
            if let Some(drawer) = table.drawer() {
                support(drawer)?;
            }
        } else {
            support(block)?;
        }
        Ok(())
    }

    pub(super) fn take_kitchen_tool(
        &mut self,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
        at: BlockPosition,
        item: Item,
    ) -> Result<&'static str, &'static str> {
        let (kind, facing) = world
            .block(at)
            .and_then(Fixture::decode)
            .ok_or("厨具已移走")?;
        self.check_tool_stack(world, at)?;
        if offset(at, 1).is_some_and(|p| Fixture::at(world, p).is_some()) {
            return Err("请先取下上方厨具");
        }
        let bin = if kind.has_storage() {
            let i = self
                .bins
                .binary_search_by_key(&at, |b| b.position)
                .map_err(|_| "架子暂时不可用")?;
            let b = &self.bins[i];
            if b.lid_is_open()
                || !b.preparations.is_empty()
                || b.slots().iter().any(Option::is_some)
            {
                return Err("请先清空并关好架子");
            }
            Some(i)
        } else {
            None
        };
        let edit = match kind {
            Fixture::Grill => None,
            Fixture::Stew => Some(BlockEdit {
                position: at,
                state: Fixture::Grill.state(facing),
            }),
            _ => Some(BlockEdit {
                position: at,
                state: AIR,
            }),
        };
        if edit.is_some_and(|e| !world.accepts_terrain_edit(e)) {
            return Err("这里暂时不能取下厨具");
        }
        if !self.inventory.deposit_whole(Stack::new(item, 1)) {
            return Err("背包已满，厨具留在原位");
        }
        if let Some(i) = bin {
            self.bins.remove(i);
        }
        if let Some(edit) = edit {
            self.rules.apply(world, changed, &[edit]);
        } else {
            self.chef.replace_mount(at, None);
        }
        self.chef.forget_tool(at);
        changed.insert(at.split().0);
        if kind == Fixture::Steamer
            && let Some(stove) = offset(at, -1)
        {
            changed.insert(stove.split().0);
        }
        Ok(if kind == Fixture::Steamer {
            "已取下蒸屉"
        } else {
            "已取下厨具"
        })
    }
}
