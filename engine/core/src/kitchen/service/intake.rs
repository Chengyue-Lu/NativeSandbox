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
    pub fires: &'a mut Fires,
    pub connection: &'a Connection,
    pub bins: &'a mut [crate::OutputBin],
    pub staging: &'a StorageLinks,
    pub spice: Option<BlockPosition>,
}
#[derive(Default)]
pub(super) struct Transfer {
    pub ignite: Vec<BlockPosition>,
    pub reserve: Option<Item>,
    pub distinct_fruit: bool,
    pub first_fruit: Option<Item>,
    pub reuse_plate: bool,
    pub light_only: bool,
}
fn pull_from(
    storage: &mut [crate::OutputBin],
    mut accepts: impl FnMut(Stack) -> bool,
) -> Option<Stack> {
    for bin in storage {
        if bin.spice_shelves().is_some() {
            continue;
        }
        if let Some(cell) = bin
            .slots_mut()
            .iter_mut()
            .find(|c| c.is_some_and(&mut accepts))
        {
            let stack = cell.as_ref()?.single();
            Stack::take_from(cell, 1);
            return Some(stack);
        }
    }
    None
}
impl Pantry<'_> {
    pub(super) fn draw(
        &mut self,
        owner: BlockPosition,
        choices: &mut Vec<SpiceChoice>,
        manual: Option<(&mut tray::Inputs, BlockPosition)>,
        food: &FoodBook,
        due: &[Input],
        transfer: Transfer,
        challenge: bool,
    ) -> Result<Draw, &'static str> {
        let Transfer {
            ignite,
            reserve,
            distinct_fruit,
            first_fruit: other_fruit,
            reuse_plate,
            light_only,
        } = transfer;
        // A missing manual source is reserved for a personally unlocked
        // replica order. Never fall back to shared stocks for a missing slot.
        let auto = manual.is_none();
        let station = manual.as_ref().map_or(owner, |(_, at)| *at);
        let mut row = manual
            .as_ref()
            .map_or_else(Vec::new, |(slots, at)| slots.at(*at).to_vec());
        let mut used = Vec::new();
        let bins = &mut *self.bins;
        let staging = self.staging;
        let spice = self.spice;
        if challenge {
            if auto {
                return Err("请在厨台放入一份挑战用料");
            }
            if row.iter().any(|v| matches!(v, tray::Ingredient::Part(_))) {
                return Err("完美挑战需要现做，请取回半成品");
            }
            if row.iter().any(|v| match v {
                tray::Ingredient::Raw(s) => {
                    food.reading(*s).is_some_and(|r| r.stage != Stage::Fresh)
                }
                _ => false,
            }) {
                return Err("完美挑战只接受新鲜食材");
            }
        }
        // The active rack is the same physical one shown in the sidebar.
        // Never consult a second rack or a pantry cabinet behind the player.
        let selected_bins: Vec<_> = staging
            .dishes
            .into_iter()
            .chain(staging.drawers.iter().copied())
            .chain(spice)
            .filter(|at| auto || Some(*at) == spice)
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
                let slot = row.iter().position(|v| match v {
                    tray::Ingredient::Part(p) => p.accepted_by(owner, input, food),
                    _ => false,
                });
                let Some(slot) = slot else {
                    if matches!(input, Input::OptionalChili) {
                        continue;
                    }
                    return Err("请把所需半成品放到当前工位");
                };
                let tray::Ingredient::Part(part) = row.remove(slot) else {
                    unreachable!()
                };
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
                        let matches = |stack: Stack| {
                            need.accepts(stack)
                                && (!distinct_fruit || first_fruit != Some(stack.item))
                                && food.fresh_enough(stack)
                        };
                        let pulled = if auto {
                            pull_from(&mut storage, matches)
                        } else {
                            tray::pull(&mut row, food, matches)
                        };
                        let Some(stack) = pulled else {
                            if need.optional && !challenge {
                                imperfect = true;
                                continue;
                            }
                            return Err(if challenge {
                                "请放齐一份挑战所需食材"
                            } else if auto {
                                "暂存栏缺少需要的可用食材"
                            } else {
                                "请把所需食材放到当前工位"
                            });
                        };
                        first_fruit = Some(stack.item);
                        if matches!(stack.item, Item::HalfRisenDough | Item::RisenDough)
                            && !stack.proofed_in_range()
                        {
                            imperfect = true;
                        }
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
                    let optional = need.optional && !challenge;
                    let specific = choices.iter().any(|c| {
                        c.at == station
                            && Some(c.rack) == spice
                            && need.options.contains(&crate::glass::flavor(c.item))
                    });
                    if !auto && !specific {
                        if optional {
                            continue;
                        }
                        return Err(if challenge {
                            "挑战调料需全部选齐"
                        } else {
                            "请点选当前工序需要的调料"
                        });
                    }
                    let Some(rack) = spice_index.map(|index| &mut storage[index]) else {
                        if optional && auto {
                            imperfect = true;
                            continue;
                        }
                        return Err("先接入调味架并备齐调料");
                    };
                    let old = (optional && auto).then(|| rack.clone());
                    let n_returns = returns.len();
                    let n_inputs = tray.len();
                    let was_fresh_vinegar = fresh_vinegar;
                    let allowed = |stack: Stack| {
                        need.options.contains(&crate::glass::flavor(stack.item))
                            && food.fresh_enough(stack)
                    };
                    let at = rack.position;
                    // A chosen bottle must still occupy its slot. Never silently
                    // spend the other vinegar after a player rearranges the rack.
                    let mut remaining = need.count;
                    while remaining > 0 {
                        let contents = rack.slots_mut();
                        let Some((slot, cell)) =
                            contents.iter_mut().enumerate().find(|(slot, cell)| {
                                cell.is_some_and(|stack| {
                                    allowed(stack)
                                        && (auto
                                            || choices.contains(&SpiceChoice {
                                                at: station,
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
                        if challenge
                            && food
                                .reading(supply)
                                .is_some_and(|r| r.stage != Stage::Fresh)
                        {
                            return Err("完美挑战只接受新鲜调料");
                        }
                        if light_only
                            && crate::glass::flavor(supply.item) == Item::AgedRiceVinegar
                            && need.options.contains(&Item::LightRiceVinegar)
                        {
                            return Err("寿司完美挑战需要清香米醋");
                        }
                        if !auto {
                            used.push(SpiceChoice {
                                at: station,
                                rack: at,
                                slot,
                                item: supply.item,
                            });
                        }
                        Stack::take_from(cell, 1);
                        imperfect |= food
                            .reading(supply)
                            .is_some_and(|reading| reading.stage != Stage::Fresh);
                        fresh_vinegar |=
                            crate::glass::flavor(supply.item) == Item::LightRiceVinegar;
                        let (portion, left, empty) =
                            crate::kitchen::split_measure(supply, &mut remaining);
                        if let Some(left) = left {
                            if contents[slot].is_none() {
                                contents[slot] = Some(left);
                            } else if crate::content::deposit_to(contents, left) != 0 {
                                return Err("调味架需要一格留出余料");
                            }
                        }
                        if empty {
                            let vessel = if crate::glass::seasoning(supply.item).is_some() {
                                Item::GlassBottle
                            } else {
                                Item::Cup
                            };
                            returns.push(Stack::new(vessel, 1));
                        }
                        tray.push(portion);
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
            if auto {
                pull_from(&mut storage, |s| s.item == item).ok_or("餐具栏缺少本单需要的盛器")?;
            } else {
                tray::pull(&mut row, food, |s| s.item == item).ok_or("请把所需盛器放到当前工位")?;
            }
        }
        let mut lighting = Vec::new();
        for at in ignite {
            let burn = |s: Stack| crate::kitchen::kitchen_burn_ticks(s.item).is_some();
            let piece = if auto {
                pull_from(&mut storage, burn)
            } else {
                tray::pull(&mut row, food, burn)
            }
            .ok_or("灶火不足，请加原木或木炭")?;
            lighting.push((at, piece.item));
        }
        if challenge
            && (!row.is_empty() || choices.iter().any(|c| c.at == station && !used.contains(c)))
        {
            return Err("挑战只收一份，请取回多余用料或取消多选的调料");
        }
        for (at, item) in lighting {
            self.fires.feed(at, item);
        }
        if let Some((slots, at)) = manual {
            slots.set(at, row);
            choices.retain(|c| !used.contains(c));
        }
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
        choices: &mut Vec<SpiceChoice>,
        manual: Option<(&mut tray::Inputs, BlockPosition)>,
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
        let ignite = pantry.fires.cold_sites(&self.run);
        let challenge = self.run.mode == Mode::Challenge;
        if challenge != manual.is_some() {
            return Err("挑战需要逐份备齐，用料来源不符");
        }
        let debit = pantry.draw(
            pantry.connection.owner().ok_or("厨台未接通")?,
            choices,
            manual,
            food,
            &due,
            Transfer {
                ignite,
                reserve: def.vessel,
                light_only: challenge && self.run.recipe() == Recipe::SushiPlatter,
                distinct_fruit: self.run.recipe() == Recipe::SeasonalFruitPlate,
                ..Default::default()
            },
            challenge,
        )?;
        self.run.observe_food(debit.imperfect, debit.fresh_vinegar);
        self.tray = debit.items;
        self.ingredients = debit.nutrients;
        self.vessel = debit.vessel;
        self.returns = debit.returns;
        // Secondary cookware stays locked until completion or cancellation.
        self.returns
            .extend(self.tray.iter().copied().filter(|s| super::vessel(s.item)));
        Ok(())
    }
    pub(super) fn set_board(&mut self, lane: usize) -> Result<(), &'static str> {
        let (tray_slot, _, batch_size) = self.next_cut(lane).ok_or("切配板缺少本步食材")?;
        self.board = Some(CutCell {
            lane,
            tray_slot,
            batch_size,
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bottled_vinegar_matches_the_same_dish_and_returns_glass_exactly_once() {
        let inv = Inventory::default();
        let owner = BlockPosition([0, 1, 0]);
        let rack = BlockPosition([1, 1, 0]);
        let mut bins = [crate::OutputBin::new_chef_storage(
            rack,
            crate::kitchen::Fixture::SpiceRack,
            crate::HorizontalFacing::North,
        )];
        bins[0].slots_mut()[0] =
            Some(Stack::new(Item::BottledLightVinegar, 1).with_seasoning_units(2));
        let mut pantry = Pantry {
            fires: &mut Fires::default(),
            connection: &Connection {
                centers: vec![owner],
                ..Default::default()
            },
            bins: &mut bins,
            staging: &StorageLinks::default(),
            spice: Some(rack),
        };
        let due = [Input::Stock(crate::kitchen::Need {
            origin: None,
            options: &[Item::LightRiceVinegar],
            count: 1,
            measure: Measure::Seasoning,
            optional: false,
        })];
        for last in [false, true] {
            let mut choices = vec![SpiceChoice {
                at: owner,
                rack,
                slot: 0,
                item: Item::BottledLightVinegar,
            }];
            let debit = pantry
                .draw(
                    owner,
                    &mut choices,
                    Some((&mut tray::Inputs::default(), owner)),
                    &inv.food,
                    &due,
                    Default::default(),
                    false,
                )
                .unwrap();
            assert!(debit.fresh_vinegar);
            assert_eq!(debit.items[0].item, Item::LightRiceVinegar);
            assert_eq!(debit.items[0].seasoning_units(), Some(1));
            if last {
                assert_eq!(debit.returns, [Stack::new(Item::GlassBottle, 1)]);
            } else {
                assert!(debit.returns.is_empty());
            }
            assert_eq!(pantry.bins[0].slots()[0].is_none(), last);
        }
    }

    #[test]
    fn a_usable_portion_is_rejected_before_challenge_but_works_in_daily_cooking() {
        let mut inv = Inventory::default();
        inv.food.enable(1122);
        inv.food
            .update_clock(1122, 0, 20, crate::AirHumidity::Normal);
        assert_eq!(inv.deposit(Stack::new(Item::Beef, 1)), 0);
        inv.food
            .update_clock(1122, crate::WORLD_DAY_TICKS, 20, crate::AirHumidity::Normal);
        assert_eq!(
            inv.food.reading(inv.held(0).unwrap()).unwrap().stage,
            Stage::Usable
        );
        let owner = BlockPosition([0, 1, 0]);
        let mut slots = tray::Inputs::default();
        slots
            .place_bag(
                owner,
                0,
                &mut inv,
                false,
                crate::kitchen::Inlet::Idle(Some(crate::kitchen::PrepRecipe::BeefMince.fixture())),
            )
            .unwrap();
        let links = StorageLinks::default();
        let connection = Connection {
            centers: vec![owner],
            ..Default::default()
        };
        let mut pantry = Pantry {
            fires: &mut Fires::default(),
            connection: &connection,
            bins: &mut [],
            staging: &links,
            spice: None,
        };
        let due = [Input::Stock(crate::kitchen::Need {
            origin: None,
            options: &[Item::Beef],
            count: 1,
            measure: Measure::Piece,
            optional: false,
        })];
        let take = |pantry: &mut Pantry, slots: &mut tray::Inputs, challenge| {
            pantry.draw(
                owner,
                &mut vec![],
                Some((slots, owner)),
                &inv.food,
                &due,
                Default::default(),
                challenge,
            )
        };
        assert!(matches!(
            take(&mut pantry, &mut slots, true),
            Err("完美挑战只接受新鲜食材")
        ));
        assert_eq!(slots.at(owner).len(), 1);
        assert_eq!(take(&mut pantry, &mut slots, false).unwrap().items.len(), 1);
        assert!(slots.at(owner).is_empty());
    }
}
