//! One transaction over the real connected containers per physical transfer.
//! Failed ingredients, insufficient seasoning, tools and fuel never partially commit.
use super::*;
use crate::kitchen::{Input, Measure};
pub(super) struct Draw {
    pub items: Vec<Stack>,
    pub parts: Vec<PreparationState>,
    pub returns: Vec<Stack>,
    pub vessel: Option<Item>,
    pub nutrients: [u8; 4],
    pub imperfect: bool,
    pub fresh_vinegar: bool,
}
pub(super) struct Pantry<'a> {
    pub connection: &'a Connection,
    pub bins: &'a mut [crate::OutputBin],
    pub staging: [Option<BlockPosition>; 2],
    pub spice: Option<BlockPosition>,
}
#[derive(Default)]
pub(super) struct Transfer {
    pub fuel: usize,
    pub reserve: Option<Item>,
    pub distinct_fruit: bool,
    pub first_fruit: Option<Item>,
    pub reuse_plate: bool,
    /// Only explicit challenge/replication orders use the full ingredient list.
    pub full_order: bool,
}
impl Pantry<'_> {
    pub(super) fn draw(
        &mut self,
        owner: BlockPosition,
        counter: &mut Stock,
        choices: &[SpiceChoice],
        food: &FoodBook,
        due: &[Input],
        transfer: Transfer,
    ) -> Result<Draw, &'static str> {
        let Transfer {
            fuel,
            reserve,
            distinct_fruit,
            first_fruit: other_fruit,
            reuse_plate,
            full_order,
        } = transfer;
        let connection = self.connection;
        let bins = &mut *self.bins;
        let staging = self.staging;
        let spice = self.spice;
        let mut stock = counter.clone();
        let selected_bins: Vec<_> = staging
            .into_iter()
            .flatten()
            .chain(connection.racks.iter().copied())
            .filter_map(|at| bins.binary_search_by_key(&at, |bin| bin.position).ok())
            .collect();
        let mut storage: Vec<_> = selected_bins
            .iter()
            .map(|&index| bins[index].clone())
            .collect();
        let spice_index =
            spice.and_then(|rack| storage.iter().position(|bin| bin.position == rack));
        let mut tray = Vec::new();
        let mut returns = Vec::new();
        let mut ingredients = [0u8; 4];
        let mut imperfect = false;
        let mut fresh_vinegar = false;
        let mut first_fruit = other_fruit;
        let mut vessel = reserve;
        let mut parts = Vec::new();
        for &input in due {
            let Input::Stock(need) = input else {
                let part = storage
                    .iter_mut()
                    .find_map(|bin| {
                        if !staging.contains(&Some(bin.position)) {
                            return None;
                        }
                        let slot = bin
                            .preparations
                            .iter()
                            .position(|p| p.accepted_by(owner, input, food))?;
                        Some(bin.preparations.remove(slot))
                    })
                    .ok_or("缺少可用的半成品")?;
                if let Some(tool) = part.vessel {
                    if vessel.replace(tool).is_some() {
                        return Err("已有一件盛器");
                    }
                }
                parts.push(part.state);
                for stack in part.inputs {
                    if distinct_fruit {
                        first_fruit = Some(stack.item);
                    }
                    tray.push(stack);
                }
                continue;
            };
            match need.measure {
                Measure::Piece => {
                    for _ in 0..need.count {
                        let pulled =
                            stock.pull_with_storage(Area::Staging, &mut storage, |stack| {
                                need.options.contains(&stack.item)
                                    && (!distinct_fruit || first_fruit != Some(stack.item))
                                    && food.fresh_enough(stack)
                            });
                        let Some((_, stack)) = pulled else {
                            if need.optional {
                                imperfect = true;
                                continue;
                            }
                            return Err("暂存栏缺少需要的可用食材");
                        };
                        first_fruit = Some(stack.item);
                        if let Some(profile) = stack.meal() {
                            for (total, value) in ingredients.iter_mut().zip(profile.nutrients) {
                                *total = total.saturating_add(value).min(20);
                            }
                        }
                        imperfect |= food
                            .reading(stack)
                            .is_some_and(|reading| reading.stage != Stage::Fresh);
                        if reuse_plate && stack.item == Item::WhiteCutChicken {
                            vessel = Some(Item::DinnerPlate);
                        } else {
                            returns.extend(
                                crate::survival::meal_container(stack.item, true)
                                    .map(|item| Stack::new(item, 1)),
                            );
                        }
                        tray.push(stack);
                    }
                }
                Measure::Seasoning => {
                    if need.optional
                        && !full_order
                        && !choices
                            .iter()
                            .any(|c| Some(c.rack) == spice && need.options.contains(&c.item))
                    {
                        continue;
                    }
                    let Some(rack) = spice_index.map(|index| &mut storage[index]) else {
                        if need.optional {
                            imperfect = true;
                            continue;
                        }
                        return Err("先接入调味架并备齐调料");
                    };
                    let old = need.optional.then(|| rack.clone());
                    let n_returns = returns.len();
                    let n_inputs = tray.len();
                    let was_fresh_vinegar = fresh_vinegar;
                    let allowed = |stack: Stack| {
                        need.options.contains(&stack.item) && food.fresh_enough(stack)
                    };
                    let at = rack.position;
                    // A chosen bottle must still occupy its slot. Never silently
                    // spend the other vinegar after a player rearranges the rack.
                    let specific = choices
                        .iter()
                        .any(|c| c.rack == at && need.options.contains(&c.item));
                    let mut remaining = need.count;
                    while remaining > 0 {
                        let contents = rack.slots_mut();
                        let Some((slot, cell)) =
                            contents.iter_mut().enumerate().find(|(slot, cell)| {
                                cell.is_some_and(|stack| {
                                    allowed(stack)
                                        && (!specific
                                            || choices.contains(&SpiceChoice {
                                                rack: at,
                                                slot: *slot,
                                                item: stack.item,
                                            }))
                                })
                            })
                        else {
                            break;
                        };
                        let supply = cell.expect("matching spice stack").single();
                        Stack::take_from(cell, 1);
                        imperfect |= food
                            .reading(supply)
                            .is_some_and(|reading| reading.stage != Stage::Fresh);
                        fresh_vinegar |= supply.item == Item::LightRiceVinegar;
                        let amount = u16::from(supply.seasoning_units().expect("seasoning stock"));
                        if amount > remaining {
                            let left = supply.with_seasoning_units((amount - remaining) as u8);
                            if contents[slot].is_none() {
                                contents[slot] = Some(left);
                            } else if crate::content::deposit_to(contents, left) != 0 {
                                return Err("调味架需要一格留出余料");
                            }
                            tray.push(
                                supply
                                    .as_loose_seasoning()
                                    .with_seasoning_units(remaining as u8),
                            );
                        } else {
                            if supply.is_bottled_seasoning() {
                                returns.push(Stack::new(Item::Cup, 1));
                            }
                            tray.push(supply);
                        }
                        remaining = remaining.saturating_sub(amount);
                    }
                    if remaining != 0 {
                        let Some(old) = old else {
                            return Err("调味架缺少所需份量");
                        };
                        *rack = old;
                        returns.truncate(n_returns);
                        tray.truncate(n_inputs);
                        fresh_vinegar = was_fresh_vinegar;
                        imperfect = true;
                    }
                }
            }
        }
        if let Some(item) = reserve {
            stock
                .pull_with_storage(Area::Vessels, &mut storage, |stack| stack.item == item)
                .ok_or("餐具栏缺少本单需要的盛器")?;
        }

        for _ in 0..fuel {
            stock
                .pull_with_storage(Area::Staging, &mut storage, |v| {
                    v.item == Item::Charcoal || v.item.is_raw_log()
                })
                .ok_or("每座热工位需要一份原木或木炭")?;
        }
        *counter = stock;
        for (i, new) in selected_bins.into_iter().zip(storage) {
            bins[i] = new;
        }

        Ok(Draw {
            items: tray,
            parts,
            returns,
            vessel,
            nutrients: ingredients,
            imperfect,
            fresh_vinegar,
        })
    }
}
impl Order {
    pub(super) fn reserve(
        &mut self,
        counter: &mut Stock,
        choices: &[SpiceChoice],
        food: &FoodBook,
        pantry: &mut Pantry<'_>,
    ) -> Result<(), &'static str> {
        let def = self.run.definition();
        let due = def
            .needs
            .iter()
            .copied()
            .map(Input::Stock)
            .collect::<Vec<_>>();
        let fuel = def
            .lanes
            .iter()
            .filter(|l| {
                matches!(
                    l.site,
                    Worksite::Stew | Worksite::Steam | Worksite::Pan | Worksite::Oven
                )
            })
            .count();
        let debit = pantry.draw(
            pantry.connection.owner().ok_or("厨台未接通")?,
            counter,
            choices,
            food,
            &due,
            Transfer {
                fuel,
                reserve: def.vessel,
                distinct_fruit: self.run.recipe() == Recipe::SeasonalFruitPlate,
                full_order: true,
                ..Default::default()
            },
        )?;
        self.run.observe_food(debit.imperfect, debit.fresh_vinegar);
        self.tray = debit.items;
        self.ingredients = debit.nutrients;
        self.vessel = debit.vessel;
        self.returns = debit.returns;
        Ok(())
    }
    pub(super) fn set_board(&mut self, lane: usize) -> Result<(), &'static str> {
        let (tray_slot, _) = self.next_cut(lane).ok_or("切配板缺少本步食材")?;
        self.board = Some(CutCell {
            lane,
            tray_slot,
            style: None,
            rhythm: None,
            ready: false,
        });
        Ok(())
    }

    pub(super) fn load_heat(&mut self, lane: usize) -> Result<(), &'static str> {
        let (step, pieces) = self
            .loadable_pieces(lane)
            .ok_or("用料缺失或已经按工序放入")?;
        self.heat.push(HeatAssignment {
            lane,
            step,
            pieces,
            started: false,
        });
        Ok(())
    }
}
