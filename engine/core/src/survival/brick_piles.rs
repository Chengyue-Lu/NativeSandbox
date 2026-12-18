use super::*;

impl Survival {
    pub(super) fn start_drying(&mut self, position: BlockPosition, stack: Stack, count: u16) {
        if stack.item.dries_in().is_some() {
            self.drying_ware.extend(std::iter::repeat_n(
                DryingWare {
                    position,
                    item: stack.item,
                    elapsed: stack.drying_ticks(),
                },
                usize::from(count),
            ));
        }
    }

    pub(super) fn valid_drying_ware(&self, world: &World<DenseSection>) -> bool {
        let mut pieces = BTreeMap::new();
        for ware in &self.drying_ware {
            if !ware.valid(world) {
                return false;
            }
            let count = pieces.entry(ware.position).or_insert(0u8);
            if *count >= crate::brickwork::MOLD_SIZE {
                return false;
            }
            *count += 1;
        }
        pieces.into_iter().all(|(at, count)| {
            world
                .block(at)
                .is_none_or(|state| count == BrickPile::decode(state).map_or(1, |pile| pile.wet))
        })
    }

    /// Dismantling a pile and removing its support must produce identical stacks.
    pub(super) fn take_blanks(
        &mut self,
        at: BlockPosition,
        state: BlockState,
    ) -> Result<Vec<Stack>, &'static str> {
        let mut drops = Vec::new();
        self.drying_ware.retain(|piece| {
            if piece.position != at {
                return true;
            }
            drops.push(Stack::new(piece.item, 1).with_drying_ticks(piece.elapsed));
            false
        });
        if let Some(pile) = BrickPile::decode(state) {
            if pile.dry > 0 {
                drops.push(pile.dry_stack(u16::from(pile.dry)))
            }
        }
        if drops.is_empty() {
            drops_for(state)
        } else {
            Ok(drops)
        }
    }

    pub(super) fn take_one_brick(
        &mut self,
        at: BlockPosition,
        mut pile: BrickPile,
        world: &mut World<DenseSection>,
        changed: &mut BTreeSet<SectionPosition>,
    ) -> Result<&'static str, &'static str> {
        // Take finished pieces first, otherwise preserve the oldest wet piece's progress.
        let (stack, index) = if pile.dry > 0 {
            pile.dry -= 1;
            (pile.dry_stack(1), None)
        } else {
            let (index, wet) = self
                .drying_ware
                .iter()
                .enumerate()
                .filter(|(_, p)| p.position == at && p.item == Item::WetBrick)
                .max_by_key(|(_, p)| p.elapsed)
                .ok_or("未找到湿砖坯")?;
            pile.wet -= 1;
            (
                Stack::new(wet.item, 1).with_drying_ticks(wet.elapsed),
                Some(index),
            )
        };
        let edit = BlockEdit {
            position: at,
            state: pile.state(),
        };
        if !world.accepts_terrain_edit(edit) {
            return Err("此处无法取砖");
        }
        if self.inventory.deposit(stack) != 0 {
            return Err("Inventory is full");
        }
        if let Some(i) = index {
            self.drying_ware.remove(i);
        }
        self.rules.apply(world, changed, &[edit]);
        Ok(if stack.item == Item::DryBrick {
            "已取走一块砖干坯"
        } else {
            "已取走一块砖湿坯"
        })
    }
}
