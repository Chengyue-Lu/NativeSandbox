//! A meal declares its bill of materials once. This maps each ingredient to
//! its first physical use. Transfers between devices reuse that same portion.
use super::*;
use crate::kitchen::{Definition, Need};
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Phase(pub usize, pub u8);

impl Recipe {
    // In recipe.needs order. Pairs are (lane, step), both zero based.
    fn first_use(self, prepared: bool) -> &'static [(usize, u8)] {
        use Recipe::*;
        match self {
            GrainBeanBowl => &[(1, 1), (1, 0), (0, 0), (1, 0), (1, 1)],
            MeatWrap => &[(1, 0), (0, 0), (0, 1)],
            Potstickers => &[(1, 0), (0, 0), (0, 1), (2, 1), (2, 0), (1, 1), (1, 1)],
            WhiteCutChicken => &[(0, 0), (0, 0), (2, 0), (2, 0), (2, 0), (2, 0), (2, 0)],
            BeefPotatoStew => &[(1, 0), (0, 0), (1, 0), (1, 0), (1, 1), (1, 0)],
            FreshFishPorridge => &[(1, 0), (1, 0), (0, 0), (0, 1), (1, 2), (1, 3)],
            MashedPotatoes => &[(0, 0)],
            SeasonalFruitPlate => &[(0, 0), (1, 1)],
            CucumberSalad => &[(0, 0), (1, 0), (1, 0), (1, 0)],
            BoiledEgg => &[(0, 0), (0, 0)],
            SteamedEgg => &[(0, 0), (0, 0), (0, 0), (1, 1)],
            MushroomSoup => &[(0, 0), (0, 0), (0, 0), (0, 1)],
            HainanChickenRice if prepared => &[(1, 0), (0, 0), (0, 0)],
            HainanChickenRice => &[(0, 0), (1, 0), (0, 0), (1, 0), (3, 0), (3, 0), (3, 0)],
            SushiPlatter => &[(0, 0), (1, 0), (1, 1), (1, 2), (0, 0), (0, 0), (0, 0)],
            Burger => &[(1, 0), (0, 0), (0, 1), (1, 3)],
        }
    }

    fn due(self, definition: Definition, prepared: bool, phase: Option<Phase>) -> Vec<Need> {
        let Some(Phase(lane, step)) = phase else {
            return definition.needs.to_vec();
        };
        let plan = self.first_use(prepared);
        definition
            .needs
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(i, mut need)| {
                if self == Recipe::SteamedEgg && i == 1 {
                    // One cup in the egg mixture and a separate cup for steam.
                    need.count = 1;
                    return (step == 0 && lane <= 1).then_some(need);
                }
                (plan[i] == (lane, step)).then_some(need)
            })
            .collect()
    }
}

fn hot(site: Worksite) -> bool {
    matches!(
        site,
        Worksite::Stew | Worksite::Steam | Worksite::Pan | Worksite::Oven
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_menu_input_has_one_source_and_a_reachable_first_use() {
        for &r in Recipe::ALL {
            for (prepared, d) in [(false, Some(r.definition())), (true, r.routine_variant())] {
                let Some(d) = d else { continue };
                assert_eq!(r.first_use(prepared).len(), d.needs.len(), "{r:?}");
                let mut bill = Vec::new();
                for (lane, def) in d.lanes.iter().enumerate() {
                    for step in 0..def.steps.len() {
                        bill.extend(r.due(d, prepared, Some(Phase(lane, step as u8))));
                    }
                }
                for need in d.needs {
                    let count = |list: &[Need]| {
                        list.iter()
                            .filter(|n| {
                                n.options == need.options
                                    && n.measure == need.measure
                                    && n.optional == need.optional
                            })
                            .map(|n| n.count)
                            .sum::<u16>()
                    };
                    assert_eq!(count(&bill), count(d.needs), "{r:?} {:?}", need.options);
                }
            }
        }
    }
}

// All deductions for a single action are made on scratch copies of just the
// connected bins. A late missing item, fuel or vessel leaves the real bins intact.
impl Order {
    pub(super) fn supply(
        &mut self,
        phase: Option<Phase>,
        operating: bool,
        counter: &mut Stock,
        choices: &[SpiceChoice],
        connection: &Connection,
        food: &FoodBook,
        bins: &mut [crate::OutputBin],
        staging: [Option<BlockPosition>; 2],
        spice: Option<BlockPosition>,
    ) -> Result<(), &'static str> {
        let daily = self.run.mode == Mode::Daily;
        if daily != phase.is_some() {
            return Ok(());
        }
        let definition = self.run.definition();
        let recipe = self.run.recipe();
        let use_prepared = self.run.uses_prepared();
        let already = phase.is_some_and(|p| self.paid.contains(&p));
        let due = if already {
            Vec::new()
        } else {
            recipe.due(definition, use_prepared, phase)
        };
        let vessel = definition.vessel.filter(|_| {
            phase.is_none_or(|Phase(i, k)| {
                let step = &definition.lanes[i].steps[k as usize];
                if recipe == Recipe::SteamedEgg {
                    i == 0 && k == 0
                } else {
                    step.beat == Beat::Serve
                }
            }) && self.vessel.is_none()
        });
        let fuel = phase.map_or_else(
            || definition.lanes.iter().filter(|q| hot(q.site)).count(),
            |Phase(i, k)| usize::from(operating && k == 0 && hot(definition.lanes[i].site)),
        );
        if due.is_empty() && vessel.is_none() && fuel == 0 {
            return Ok(());
        }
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
        let mut ingredients = self.ingredients;
        let mut imperfect = false;
        let mut fresh_vinegar = false;
        let distinct_fruit = recipe == Recipe::SeasonalFruitPlate;
        let mut first_fruit = self.tray.first().map(|s| s.item);
        let mut reused = None;
        for need in &due {
            if let Some(Phase(lane, _)) = phase
                && let Some(spec) = self.run.cut(lane)
                && let Some(owner) = connection.owner()
                && let Some(part) = storage.iter_mut().find_map(|bin| {
                    if !staging.contains(&Some(bin.position)) {
                        return None;
                    }
                    let index = bin
                        .preparations
                        .iter()
                        .position(|p| p.matches(owner, spec, food))?;
                    Some(bin.preparations.remove(index))
                })
            {
                let (stack, style) = part.reuse_cut().unwrap();
                if let Some(profile) = stack.meal() {
                    for (n, v) in ingredients.iter_mut().zip(profile.nutrients) {
                        *n = n.saturating_add(v).min(20);
                    }
                }
                reused = Some((self.tray.len() + tray.len(), style));
                tray.push(stack);
                continue;
            }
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
                        if !(use_prepared && stack.item == Item::WhiteCutChicken) {
                            returns.extend(
                                crate::survival::meal_container(stack.item, true)
                                    .map(|item| Stack::new(item, 1)),
                            );
                        }
                        tray.push(stack);
                    }
                }
                Measure::Seasoning => {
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
        if let Some(item) = vessel {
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
        if let Some(p) = phase
            && !already
        {
            self.paid.push(p);
        }
        self.run.observe_food(imperfect, fresh_vinegar);
        self.ingredients = ingredients;
        self.vessel = self.vessel.or(vessel);
        self.returns.append(&mut returns);
        self.source.extend(std::iter::repeat_n(phase, tray.len()));
        self.tray.append(&mut tray);
        self.finished_cuts.extend(reused);
        Ok(())
    }

    pub(super) fn current(&self, lane: usize) -> Result<Phase, &'static str> {
        let (step, _) = self.run.step(lane).ok_or("工序已结束")?;
        Ok(Phase(lane, step))
    }

    pub(super) fn set_board(
        &mut self,
        lane: usize,
        fluent: bool,
        now: u64,
    ) -> Result<(), &'static str> {
        let (tray_slot, style) = self.next_cut(lane).ok_or("切配板缺少本步食材")?;
        let prepared = self.finished_cuts.contains(&(tray_slot, style));
        if prepared {
            let (_, at, _) = self.run.workstations().find(|v| v.0 == lane).unwrap();
            self.run.apply(lane, at, Beat::Cut, Gesture::Key, now)?;
        }
        self.board = Some(CutCell {
            lane,
            tray_slot,
            style: ((prepared || fluent) && self.run.mode == Mode::Daily).then_some(style),
            rhythm: None,
            ready: prepared,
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
