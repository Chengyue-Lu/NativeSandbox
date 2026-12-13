use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{Animal, AnimalKind, FeedResult, PenCheck, Wildlife, enclosed, pens_at, valid_home};
use crate::{
    BlockPosition, DenseSection, World,
    content::{CHICKEN_NEST, Stack},
    husbandry::{FeedFamily, HusbandryEvents, Troughs},
    terrain::hash,
};

const MINUTE: u64 = 1_200;
const FED_MINUTES_PER_EGG: u8 = 2;
pub(super) const GROW_TICKS: u64 = 6_000;
const PAIR_TICKS: u64 = 6_000;
const COOLDOWN: u64 = 6_000;
const BOOST: u64 = 600;
const SPECIES: [AnimalKind; 4] = [
    AnimalKind::Cow,
    AnimalKind::Sheep,
    AnimalKind::Pig,
    AnimalKind::Chicken,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Pair {
    parents: [u64; 2],
    fed_ticks: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct PenCursor {
    anchor: BlockPosition,
    next_species: u8,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct Husbandry {
    last_tick: u64,
    pairs: Vec<Pair>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    cursors: Vec<PenCursor>,
}

impl Husbandry {
    pub(super) fn is_empty(&self) -> bool {
        self.last_tick == 0 && self.pairs.is_empty() && self.cursors.is_empty()
    }

    pub(super) fn valid(&self, animals: &[Animal]) -> bool {
        let mut enrolled = BTreeSet::new();
        self.cursors
            .windows(2)
            .all(|pair| pair[0].anchor < pair[1].anchor)
            && self
                .cursors
                .iter()
                .all(|cursor| usize::from(cursor.next_species) < SPECIES.len())
            && self.pairs.iter().all(|pair| {
                let [first, second] = pair.parents;
                first < second
                    && u64::from(pair.fed_ticks) < PAIR_TICKS
                    && enrolled.insert(first)
                    && enrolled.insert(second)
                    && animals
                        .iter()
                        .find(|animal| animal.id == first)
                        .zip(animals.iter().find(|animal| animal.id == second))
                        .is_some_and(|(a, b)| {
                            a.kind == b.kind
                                && a.kind != AnimalKind::Fish
                                && [a, b]
                                    .into_iter()
                                    .all(|animal| animal.domesticated && !animal.young())
                        })
            })
    }

    pub(super) fn remove_parent(&mut self, id: u64) {
        self.pairs.retain(|pair| !pair.parents.contains(&id));
    }
}

pub(crate) struct PenStatus {
    pub needs: [u16; 3],
    pub stock: [u32; 4],
    pub supplied: [bool; 3],
    pub water_ready: bool,
    pub pairing_left: Option<u64>,
    pub waiting_for_space: bool,
}

pub(crate) enum GatePenInspection {
    Incomplete,
    Unloaded,
    Formed(Vec<GatePen>),
}

#[derive(Default)]
pub(crate) struct SpeciesCount {
    pub wild: u32,
    pub young: u32,
    pub adult: u32,
    pub raising: u32,
    pub cooldown: u32,
}

impl SpeciesCount {
    pub fn total(&self) -> u32 {
        self.wild + self.young + self.adult + self.raising + self.cooldown
    }
}

pub(crate) struct GatePen {
    pub direction: [i32; 3],
    pub closed: bool,
    pub animals: [(AnimalKind, SpeciesCount); 4],
    pub status: PenStatus,
}

struct Pen {
    cells: BTreeSet<BlockPosition>,
    residents: Vec<usize>,
}

impl Pen {
    fn needs(&self, animals: &[Animal]) -> [u16; 3] {
        let mut needs = [0_u16; 3];
        for &index in &self.residents {
            let Some(family) = FeedFamily::for_animal(animals[index].kind) else {
                continue;
            };
            needs[family as usize] = needs[family as usize].saturating_add(1);
        }
        needs
    }

    fn occupied_cell(
        &self,
        world: &World<DenseSection>,
        busy: &BTreeSet<BlockPosition>,
        kind: AnimalKind,
    ) -> Option<BlockPosition> {
        self.cells
            .iter()
            .copied()
            .find(|&at| !busy.contains(&at) && valid_home(world, at, kind))
    }
}

fn physically_enclosed(
    world: &World<DenseSection>,
    at: BlockPosition,
) -> Option<BTreeSet<BlockPosition>> {
    match enclosed(world, at) {
        PenCheck::Enclosed(cells) => Some(cells),
        PenCheck::OpenGate(_) | PenCheck::Open | PenCheck::Unloaded => None,
    }
}

impl Animal {
    pub(crate) fn growth_ticks(self) -> Option<(u64, u64)> {
        let mature_at = if self.domesticated {
            GROW_TICKS
        } else {
            crate::WORLD_DAY_TICKS
        };
        self.young().then_some((self.age, mature_at))
    }

    pub(crate) fn breeding_cooldown_ticks(self, now: u64) -> Option<u64> {
        self.breed_after
            .and_then(|until| until.checked_sub(now))
            .filter(|&left| left != 0)
    }
}

impl Wildlife {
    pub(crate) fn tick_husbandry(
        &mut self,
        world: &World<DenseSection>,
        now: u64,
        seed: u64,
        player_cell: BlockPosition,
        troughs: &mut Troughs,
    ) -> HusbandryEvents {
        self.husbandry_minute(world, now, seed, player_cell, |cells, needs| {
            troughs.consume(cells, needs)
        })
    }

    fn husbandry_minute(
        &mut self,
        world: &World<DenseSection>,
        now: u64,
        seed: u64,
        player_cell: BlockPosition,
        mut consume: impl FnMut(&BTreeSet<BlockPosition>, [u16; 3]) -> [bool; 3],
    ) -> HusbandryEvents {
        let mut events = HusbandryEvents::default();
        if !now.is_multiple_of(MINUTE) || now <= self.husbandry.last_tick {
            return events;
        }

        let mut cells_to_pen = BTreeMap::new();
        let mut pen_of_animal = BTreeMap::new();
        let mut pens = BTreeMap::<_, Pen>::new();
        for (index, animal) in self.animals.iter().enumerate() {
            if !animal.domesticated || animal.kind == AnimalKind::Fish {
                continue;
            }
            let at = animal.pen_cell_at(world, now);
            let key = if let Some(&key) = cells_to_pen.get(&at) {
                key
            } else {
                let Some(cells) = physically_enclosed(world, at) else {
                    continue;
                };
                let key = *cells.first().expect("closed pens have an interior");
                cells_to_pen.extend(cells.iter().map(|&cell| (cell, key)));
                pens.insert(
                    key,
                    Pen {
                        cells,
                        residents: Vec::new(),
                    },
                );
                key
            };
            pens.get_mut(&key)
                .expect("registered pen")
                .residents
                .push(index);
            pen_of_animal.insert(animal.id, key);
        }
        if !pens.is_empty() || !self.husbandry.pairs.is_empty() {
            self.husbandry.last_tick = now;
        }
        self.husbandry.pairs.retain(|pair| {
            let [first, second] = pair.parents;
            pen_of_animal
                .get(&first)
                .zip(pen_of_animal.get(&second))
                .is_none_or(|(a, b)| a == b)
        });
        if pens.is_empty() {
            return events;
        }
        let mut busy = self.occupied_cells(now);
        busy.insert(player_cell);

        for (&key, pen) in &mut pens {
            pen.residents
                .sort_unstable_by_key(|&index| self.animals[index].id);
            let needs = pen.needs(&self.animals);
            let fed = consume(&pen.cells, needs);
            let fed_animals = needs
                .into_iter()
                .zip(fed)
                .filter_map(|(count, supplied)| supplied.then_some(count))
                .sum::<u16>();
            events.supplied |= fed_animals != 0;
            if fed_animals != 0
                && let Some(&tray) = pen
                    .cells
                    .iter()
                    .find(|&&at| world.block(at).is_some_and(crate::content::is_manure_tray))
            {
                events.manure.push((tray, fed_animals));
            }
            let is_fed =
                |kind| FeedFamily::for_animal(kind).is_some_and(|family| fed[family as usize]);
            let mut empty_nests = pen
                .cells
                .iter()
                .copied()
                .filter(|&at| world.block(at) == Some(CHICKEN_NEST));
            for &index in &pen.residents {
                let animal = &mut self.animals[index];
                if !is_fed(animal.kind) {
                    continue;
                }
                if animal.young() {
                    animal.age = animal.age.saturating_add(MINUTE).min(GROW_TICKS);
                } else if animal.kind == AnimalKind::Chicken {
                    animal.fed_minutes_for_egg = animal
                        .fed_minutes_for_egg
                        .saturating_add(1)
                        .min(FED_MINUTES_PER_EGG);
                    if animal.fed_minutes_for_egg == FED_MINUTES_PER_EGG
                        && let Some(nest) = empty_nests.next()
                    {
                        animal.fed_minutes_for_egg = 0;
                        events.laid_eggs.push(nest);
                    }
                }
            }

            let active = self.husbandry.pairs.iter().position(|pair| {
                pair.parents
                    .into_iter()
                    .all(|id| pen_of_animal.get(&id) == Some(&key))
            });
            if let Some(index) = active {
                let pair = self.husbandry.pairs[index];
                let [first, second] = pair.parents.map(|id| {
                    pen.residents
                        .iter()
                        .copied()
                        .find(|&index| self.animals[index].id == id)
                        .expect("active parents are in the pen")
                });
                let parent = self.animals[first];
                if is_fed(parent.kind)
                    && let Some(at) = pen.occupied_cell(world, &busy, parent.kind)
                {
                    let raised = u64::from(pair.fed_ticks) + MINUTE;
                    if raised >= PAIR_TICKS {
                        self.husbandry.pairs.remove(index);
                        let ready = Some(now.saturating_add(COOLDOWN));
                        self.animals[first].breed_after = ready;
                        self.animals[second].breed_after = ready;
                        let young = self.spawn(parent.kind, at, now, true);
                        young.domesticated = true;
                        young.pen = parent.pen;
                        busy.insert(at);
                        events.bred = true;
                    } else {
                        self.husbandry.pairs[index].fed_ticks = raised as u16;
                    }
                }
                continue;
            }

            let find_cursor = self
                .husbandry
                .cursors
                .binary_search_by_key(&key, |cursor| cursor.anchor);
            let start = find_cursor.ok().map_or(0, |index| {
                usize::from(self.husbandry.cursors[index].next_species)
            });
            let eligible_parent = |animal: &Animal, kind| {
                animal.kind == kind
                    && !animal.young()
                    && animal.breed_after.is_none_or(|after| now >= after)
                    && !self
                        .husbandry
                        .pairs
                        .iter()
                        .any(|pair| pair.parents.contains(&animal.id))
            };
            let candidate = (0..SPECIES.len()).find_map(|offset| {
                let species = (start + offset) % SPECIES.len();
                let kind = SPECIES[species];
                if !is_fed(kind) {
                    return None;
                }
                let mut ids = pen
                    .residents
                    .iter()
                    .map(|&index| &self.animals[index])
                    .filter(|animal| eligible_parent(animal, kind))
                    .map(|animal| animal.id);
                let parents = [ids.next()?, ids.next()?];
                pen.occupied_cell(world, &busy, kind)?;
                Some((species, parents))
            });
            let Some((species, parents)) = candidate else {
                continue;
            };
            let cycle = now / MINUTE;
            let [x, y, z] = key.0;
            if hash(seed ^ cycle ^ (y as u64).wrapping_mul(0x3e37_79b9), x, z).is_multiple_of(5) {
                self.husbandry.pairs.push(Pair {
                    parents,
                    fed_ticks: 0,
                });
                let next_species = ((species + 1) % SPECIES.len()) as u8;
                match find_cursor {
                    Ok(index) => self.husbandry.cursors[index].next_species = next_species,
                    Err(index) => self.husbandry.cursors.insert(
                        index,
                        PenCursor {
                            anchor: key,
                            next_species,
                        },
                    ),
                }
            }
        }
        events
    }

    pub(crate) fn animal_pairing_left(&self, id: u64) -> Option<u64> {
        self.husbandry
            .pairs
            .iter()
            .find(|pair| pair.parents.contains(&id))
            .map(|pair| PAIR_TICKS - u64::from(pair.fed_ticks))
    }

    fn occupied_cells(&self, now: u64) -> BTreeSet<BlockPosition> {
        self.animals
            .iter()
            .flat_map(|animal| [animal.cell_at(now), animal.position])
            .collect()
    }

    pub(crate) fn husbandry_at(
        &self,
        world: &World<DenseSection>,
        at: BlockPosition,
        now: u64,
        troughs: &Troughs,
    ) -> Option<PenStatus> {
        let cells = physically_enclosed(world, at)?;
        let pen = self.husbandry_pen_with(world, cells, now, |animal| animal.domesticated);
        Some(self.pen_status(world, &pen, now, troughs))
    }

    pub(crate) fn gate_pen_at(
        &self,
        world: &World<DenseSection>,
        gate: BlockPosition,
        now: u64,
        troughs: &Troughs,
    ) -> GatePenInspection {
        let Some(gate_state) = world.block(gate).and_then(crate::fence::Gate::at) else {
            return GatePenInspection::Incomplete;
        };
        let normal = gate_state.normal();
        let mut plots = Vec::new();
        let mut seen = BTreeSet::new();
        let mut unloaded = false;
        for (direction, check) in [normal, normal.map(|axis| -axis)]
            .into_iter()
            .zip(pens_at(world, gate))
        {
            let closed = matches!(check, PenCheck::Enclosed(_));
            let cells = match check {
                PenCheck::Enclosed(cells) | PenCheck::OpenGate(cells) => cells,
                PenCheck::Unloaded => {
                    unloaded = true;
                    continue;
                }
                PenCheck::Open => continue,
            };
            if !seen.insert(cells.first().copied()) {
                continue;
            }

            let mut animals = SPECIES.map(|kind| (kind, SpeciesCount::default()));
            let pen = self.husbandry_pen_with(world, cells, now, |animal| {
                let Some((_, count)) = animals.iter_mut().find(|(kind, _)| *kind == animal.kind)
                else {
                    return false;
                };
                if !animal.domesticated {
                    count.wild += 1;
                } else if animal.young() {
                    count.young += 1;
                } else if self.animal_pairing_left(animal.id).is_some() {
                    count.raising += 1;
                } else if animal.breeding_cooldown_ticks(now).is_some() {
                    count.cooldown += 1;
                } else {
                    count.adult += 1;
                }
                animal.domesticated
            });
            plots.push(GatePen {
                direction,
                closed,
                animals,
                status: self.pen_status(world, &pen, now, troughs),
            });
        }
        if !plots.is_empty() {
            GatePenInspection::Formed(plots)
        } else if unloaded {
            GatePenInspection::Unloaded
        } else {
            GatePenInspection::Incomplete
        }
    }

    fn pen_status(
        &self,
        world: &World<DenseSection>,
        pen: &Pen,
        now: u64,
        troughs: &Troughs,
    ) -> PenStatus {
        let needs = pen.needs(&self.animals);
        let stock = troughs.stock_totals(&pen.cells);
        let (water_ready, supplied) = Troughs::evaluate_supply(stock, needs);
        let resident = |id| {
            pen.residents
                .iter()
                .copied()
                .find(|&index| self.animals[index].id == id)
        };
        let active = self
            .husbandry
            .pairs
            .iter()
            .find(|pair| pair.parents.into_iter().all(|id| resident(id).is_some()));
        let waiting_for_space = active.is_some_and(|pair| {
            let parent =
                &self.animals[resident(pair.parents[0]).expect("parents within inspected pen")];
            pen.occupied_cell(world, &self.occupied_cells(now), parent.kind)
                .is_none()
        });
        PenStatus {
            needs,
            stock,
            supplied,
            water_ready,
            pairing_left: active.map(|pair| PAIR_TICKS - u64::from(pair.fed_ticks)),
            waiting_for_space,
        }
    }

    fn husbandry_pen_with(
        &self,
        world: &World<DenseSection>,
        cells: BTreeSet<BlockPosition>,
        now: u64,
        mut resident: impl FnMut(&Animal) -> bool,
    ) -> Pen {
        let residents = self
            .animals
            .iter()
            .enumerate()
            .filter(|(_, animal)| {
                cells.contains(&animal.pen_cell_at(world, now)) && resident(animal)
            })
            .map(|(index, _)| index)
            .collect();
        Pen { cells, residents }
    }

    pub(crate) fn feed_livestock(
        &mut self,
        id: u64,
        bait: Stack,
        now: u64,
        world: &World<DenseSection>,
        troughs: &Troughs,
    ) -> Result<FeedResult, &'static str> {
        let index = self
            .animals
            .iter()
            .position(|animal| animal.id == id)
            .ok_or("动物已离开")?;
        let animal = self.animals[index];
        if !animal.domesticated {
            if animal.young() {
                return Err("动物尚未长成");
            }
            let at = animal.pen_cell_at(world, now);
            let cells = physically_enclosed(world, at).ok_or("先将动物引入完整圈舍并关门")?;
            let gates = cells.iter().flat_map(|&cell| {
                crate::fence::DIRECTIONS
                    .into_iter()
                    .filter_map(move |direction| cell.checked_offset(direction))
            });
            let gate = animal
                .pen
                .into_iter()
                .chain(gates)
                .find(|&position| {
                    world
                        .block(position)
                        .and_then(crate::fence::Gate::at)
                        .is_some_and(|gate| {
                            let normal = gate.normal();
                            !gate.open
                                && [normal, normal.map(|axis| -axis)]
                                    .into_iter()
                                    .filter_map(|direction| position.checked_offset(direction))
                                    .any(|inside| cells.contains(&inside))
                        })
                })
                .ok_or("圈舍需要一扇关闭的栅栏门")?;
            if !animal.can_tame_with(bait) {
                return Err("需要适合这种动物的驯养饲料");
            }
            let household = &mut self.animals[index];
            household.domesticated = true;
            household.herd = None;
            household.pen = Some(gate);
            household.home = at;
            household.roam_target = None;
            self.record_herd_departure(animal, now);
            return Ok(FeedResult::Tamed(gate));
        }
        if !animal.young() {
            return Err("成年家畜从食槽与水槽取食");
        }
        if !animal.can_boost_with(bait) {
            return Err("这份饲料不能加快该幼体的成长");
        }
        if animal
            .boost_at
            .is_some_and(|then| now.saturating_sub(then) < MINUTE)
        {
            return Err("幼体刚加过餐");
        }
        let provisioned = self
            .husbandry_at(world, animal.pen_cell_at(world, now), now, troughs)
            .is_some_and(|status| {
                FeedFamily::for_animal(animal.kind)
                    .is_some_and(|family| status.supplied[family as usize])
            });
        if !provisioned {
            return Err("先为圈舍补齐水和基础饲料");
        }
        let growing = &mut self.animals[index];
        growing.age = growing.age.saturating_add(BOOST).min(GROW_TICKS);
        growing.boost_at = Some(now);
        Ok(FeedResult::Boosted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::Item;
    use crate::{
        BlockEdit, BlockState,
        content::{DIRT, FEED_TROUGH, GATE_X, GATE_X_OPEN, WATER_TROUGH, WOOD_FENCE},
    };

    const FIRST_GATE: BlockPosition = BlockPosition([5, 1, 3]);
    const SECOND_GATE: BlockPosition = BlockPosition([6, 1, 8]);
    const FEED: BlockPosition = BlockPosition([4, 1, 4]);
    const WATER: BlockPosition = BlockPosition([4, 1, 5]);
    const PLAYER: BlockPosition = BlockPosition([3, 1, 2]);

    fn pen_world() -> World<DenseSection> {
        let mut world = World::new([FIRST_GATE.split().0]);
        let mut edits: Vec<_> = (0..16)
            .flat_map(|x| {
                (0..16).map(move |z| BlockEdit {
                    position: BlockPosition([x, 0, z]),
                    state: DIRT,
                })
            })
            .collect();
        for x in 3..=8 {
            for z in 3..=8 {
                if x == 3 || x == 8 || z == 3 || z == 8 {
                    let position = BlockPosition([x, 1, z]);
                    let state = if [FIRST_GATE, SECOND_GATE].contains(&position) {
                        GATE_X
                    } else {
                        WOOD_FENCE
                    };
                    edits.push(BlockEdit { position, state });
                }
            }
        }
        edits.push(BlockEdit {
            position: FEED,
            state: FEED_TROUGH,
        });
        edits.push(BlockEdit {
            position: WATER,
            state: WATER_TROUGH,
        });
        world.apply(&edits).unwrap();
        world
    }

    fn settled(
        wildlife: &mut Wildlife,
        kind: AnimalKind,
        at: [i32; 3],
        gate: BlockPosition,
        young: bool,
    ) {
        let animal = wildlife.spawn(kind, BlockPosition(at), 0, young);
        animal.pen = Some(gate);
        animal.domesticated = true;
    }

    fn set_gate(world: &mut World<DenseSection>, state: BlockState) {
        world
            .apply(&[BlockEdit {
                position: FIRST_GATE,
                state,
            }])
            .unwrap();
    }

    #[test]
    fn pigs_on_the_inner_edge_share_their_pens_supply_without_counting_the_outer_side() {
        use crate::husbandry::TroughContents;

        let mut world = pen_world();
        let mut wildlife = Wildlife::default();
        for (at, offset) in [
            ([5, 1, 8], [0, -330]),
            ([6, 1, 6], [0, 0]),
            ([3, 1, 8], [370, -370]),
            ([5, 1, 8], [0, 330]),
        ] {
            let animal = wildlife.spawn(AnimalKind::Pig, BlockPosition(at), 0, false);
            animal.domesticated = true;
            animal.offset = offset;
        }

        let mut troughs = Troughs::default();
        troughs.set(WATER, Some(TroughContents::Water(20)));
        troughs.set(
            FEED,
            Some(TroughContents::Feed {
                family: FeedFamily::Mash,
                points: 20,
            }),
        );
        let room_cells = [[5, 1, 7], [6, 1, 6], [4, 1, 7], [5, 1, 9]];
        for (index, (animal, cell)) in wildlife.animals().iter().zip(room_cells).enumerate() {
            let cell = BlockPosition(cell);
            assert_eq!(animal.pen_cell_at(&world, 0), cell);
            let status = wildlife.husbandry_at(&world, cell, 0, &troughs);
            if index == 3 {
                assert!(status.is_none());
            } else {
                let status = status.unwrap();
                assert_eq!(status.needs, [0, 0, 3]);
                assert!(status.supplied[FeedFamily::Mash as usize]);
            }
        }

        let GatePenInspection::Formed(pens) = wildlife.gate_pen_at(&world, FIRST_GATE, 0, &troughs)
        else {
            panic!("the enclosure should be closed");
        };
        let pigs = pens[0]
            .animals
            .iter()
            .find(|(kind, _)| *kind == AnimalKind::Pig)
            .unwrap();
        assert_eq!(pigs.1.adult, 3);

        wildlife.tick_husbandry(&world, MINUTE, 0, PLAYER, &mut troughs);
        assert_eq!(troughs.at(WATER), Some(TroughContents::Water(17)));
        assert_eq!(
            troughs.at(FEED),
            Some(TroughContents::Feed {
                family: FeedFamily::Mash,
                points: 17
            }),
        );
        set_gate(&mut world, GATE_X_OPEN);
        let events = wildlife.tick_husbandry(&world, 2 * MINUTE, 0, PLAYER, &mut troughs);
        assert!(!events.supplied);
        assert_eq!(troughs.at(WATER), Some(TroughContents::Water(17)));
    }

    #[test]
    fn two_gate_pen_charges_once_and_preserves_a_pair_through_shortage_and_opening() {
        let mut world = pen_world();
        let cells = physically_enclosed(&world, FEED).unwrap();
        assert!(cells.contains(&WATER));
        let [x, y, z] = cells.first().unwrap().0;
        let seed = (0..)
            .find(|seed| {
                hash(seed ^ 1 ^ (y as u64).wrapping_mul(0x3e37_79b9), x, z).is_multiple_of(5)
            })
            .unwrap();
        let mut wildlife = Wildlife::default();
        settled(&mut wildlife, AnimalKind::Cow, [5, 1, 5], FIRST_GATE, false);
        settled(
            &mut wildlife,
            AnimalKind::Cow,
            [6, 1, 6],
            SECOND_GATE,
            false,
        );
        settled(&mut wildlife, AnimalKind::Pig, [6, 1, 5], FIRST_GATE, true);

        let no_sample =
            |_: &BTreeSet<BlockPosition>, _: [u16; 3]| panic!("pen charged off-schedule");
        let before = wildlife.husbandry_minute(&world, MINUTE - 1, seed, PLAYER, no_sample);
        assert!(!before.supplied && !before.bred);

        let mut charged = 0;
        let first = wildlife.husbandry_minute(&world, MINUTE, seed, PLAYER, |pen_cells, needs| {
            charged += 1;
            assert_eq!(needs, [2, 0, 1]);
            assert_eq!(pen_cells, &cells);
            [true, false, false]
        });
        assert!(first.supplied && !first.bred);
        assert_eq!(charged, 1);
        assert_eq!(
            wildlife.husbandry.pairs,
            [Pair {
                parents: [1, 2],
                fed_ticks: 0
            }]
        );
        assert_eq!(wildlife.animals[2].age, 0);
        wildlife.husbandry_minute(&world, MINUTE, seed, PLAYER, no_sample);

        wildlife.husbandry_minute(&world, 2 * MINUTE, seed, PLAYER, |_, _| [false; 3]);
        assert_eq!(wildlife.husbandry.pairs[0].fed_ticks, 0);
        set_gate(&mut world, GATE_X_OPEN);
        wildlife.husbandry_minute(&world, 3 * MINUTE, seed, PLAYER, no_sample);
        assert_eq!(wildlife.husbandry.pairs[0].fed_ticks, 0);
        set_gate(&mut world, GATE_X);

        for minute in 4..=8 {
            let events =
                wildlife.husbandry_minute(&world, minute * MINUTE, seed, PLAYER, |_, needs| {
                    assert_eq!(needs, [2, 0, 1]);
                    [true, false, false]
                });
            assert_eq!(events.bred, minute == 8);
        }
        assert!(wildlife.husbandry.pairs.is_empty());
        assert_eq!(wildlife.animals.len(), 4);
        assert_eq!(wildlife.animals[0].breed_after, Some(8 * MINUTE + COOLDOWN));
        assert_eq!(wildlife.animals[1].breed_after, Some(8 * MINUTE + COOLDOWN));
        let young = wildlife.animals[3];
        assert!(young.domesticated && young.young());
        assert_eq!(young.age, 0);

        for minute in 9..=13 {
            wildlife.husbandry_minute(&world, minute * MINUTE, seed, PLAYER, |_, needs| {
                assert_eq!(needs, [3, 0, 1]);
                [true, false, false]
            });
            assert_eq!(wildlife.animals[3].young(), minute != 13);
        }
        assert_eq!(wildlife.animals[2].age, 0);
        assert!(wildlife.valid());
    }

    #[test]
    fn unloading_a_pen_pauses_its_pair_and_young_without_retroactive_feeding() {
        let mut world = pen_world();
        let mut wildlife = Wildlife::default();
        settled(&mut wildlife, AnimalKind::Cow, [5, 1, 5], FIRST_GATE, false);
        settled(
            &mut wildlife,
            AnimalKind::Cow,
            [6, 1, 6],
            SECOND_GATE,
            false,
        );
        settled(&mut wildlife, AnimalKind::Pig, [7, 1, 5], FIRST_GATE, true);
        wildlife.husbandry.pairs.push(Pair {
            parents: [1, 2],
            fed_ticks: 2_400,
        });

        let section = FIRST_GATE.split().0;

        world.remove_section(section);
        wildlife.husbandry_minute(&world, 4 * MINUTE, 0, PLAYER, |_, _| {
            panic!("unloaded pen charged")
        });
        assert_eq!(wildlife.husbandry.pairs[0].fed_ticks, 2_400);
        assert_eq!(wildlife.animals[2].age, 0);

        world = pen_world();
        wildlife.husbandry_minute(&world, 5 * MINUTE, 0, PLAYER, |_, needs| {
            assert_eq!(needs, [2, 0, 1]);
            [true; 3]
        });
        assert_eq!(wildlife.husbandry.pairs[0].fed_ticks, 3_600);
        assert_eq!(wildlife.animals[2].age, MINUTE);
    }

    #[test]
    fn a_young_animal_can_only_take_the_right_boost_with_base_supplies() {
        use crate::husbandry::TroughContents;

        let world = pen_world();
        let mut wildlife = Wildlife::default();
        settled(&mut wildlife, AnimalKind::Pig, [5, 1, 5], FIRST_GATE, true);
        let mut troughs = Troughs::default();
        let boost = Stack::new(Item::Soybean, 1);
        assert!(
            wildlife
                .feed_livestock(1, boost, 1, &world, &troughs)
                .is_err()
        );
        troughs.set(WATER, Some(TroughContents::Water(10)));
        troughs.set(
            FEED,
            Some(TroughContents::Feed {
                family: FeedFamily::Mash,
                points: 10,
            }),
        );
        assert!(
            wildlife
                .feed_livestock(1, Stack::new(Item::Wheat, 1), 1, &world, &troughs)
                .is_err()
        );
        assert!(matches!(
            wildlife.feed_livestock(1, boost, 1, &world, &troughs),
            Ok(FeedResult::Boosted)
        ));
        assert_eq!(wildlife.animals[0].age, BOOST);
        assert!(
            wildlife
                .feed_livestock(1, boost, MINUTE, &world, &troughs)
                .is_err()
        );
        assert!(
            wildlife
                .feed_livestock(1, boost, MINUTE + 1, &world, &troughs)
                .is_ok()
        );
        assert_eq!(wildlife.animals[0].age, 2 * BOOST);
        let status = wildlife
            .husbandry_at(&world, WATER, MINUTE + 1, &troughs)
            .unwrap();
        assert!(status.water_ready && status.supplied[FeedFamily::Mash as usize]);
        assert_eq!(status.needs, [0, 0, 1]);
        assert_eq!(troughs.at(WATER), Some(TroughContents::Water(10)));
    }

    #[test]
    fn removing_a_parent_cancels_the_pair_before_the_next_update() {
        let mut wildlife = Wildlife::default();
        settled(&mut wildlife, AnimalKind::Cow, [5, 1, 5], FIRST_GATE, false);
        settled(
            &mut wildlife,
            AnimalKind::Cow,
            [6, 1, 6],
            SECOND_GATE,
            false,
        );
        wildlife.husbandry.pairs.push(Pair {
            parents: [1, 2],
            fed_ticks: 4_800,
        });
        assert!(wildlife.valid());
        assert!(wildlife.slaughter(2).is_some());
        assert!(wildlife.husbandry.pairs.is_empty());
        assert!(wildlife.valid());
    }
}
