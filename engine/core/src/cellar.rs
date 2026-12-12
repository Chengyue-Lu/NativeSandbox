use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet, VecDeque},
};

use crate::{
    AIR, BlockPosition, BlockSample, BlockState, SectionStorage, World,
    content::{self, CELLAR_SHELF, Item},
    fence::Gate,
};

const ROOM_LIMIT: usize = 180;
pub(crate) const ROOM_REACH: [u32; 3] = [6, 4, 6];
const SIDES: [[i32; 3]; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Survey {
    Formed { entrance: BlockPosition },
    MissingEntrance,
    MissingCover,
    Open,
    TooLarge,
    Unloaded,
}

impl Survey {
    pub fn label(self) -> &'static str {
        match self {
            Self::Formed { .. } => "覆土地窖已成型",
            Self::MissingEntrance => "缺窖门或窖门门框",
            Self::MissingCover => "顶部需要覆土",
            Self::Open => "窖室未封闭",
            Self::TooLarge => "窖室超出辨认范围",
            Self::Unloaded => "窖室边界尚未加载",
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Shell {
    Opening,
    GateX,
    GateZ,
    Earth,
    Stone,
    Built,
    Water,
}

impl Shell {
    fn blocks_air(self) -> bool {
        matches!(self, Self::Earth | Self::Stone | Self::Built)
    }

    fn insulates(self) -> bool {
        matches!(self, Self::Earth | Self::Stone)
    }
}

pub const fn is_shelf(state: BlockState) -> bool {
    matches!(state, CELLAR_SHELF..=content::CELLAR_SHELF_WEST)
}

pub fn shelf_bounds(state: BlockState) -> [[f32; 3]; 2] {
    crate::fence::rotate(
        [
            [1.0 / 16.0, 0.0, 2.0 / 16.0],
            [15.0 / 16.0, 1.0, 14.0 / 16.0],
        ],
        (state - CELLAR_SHELF) as usize,
    )
}

pub(crate) fn shell(state: BlockState) -> Shell {
    use content::*;
    if matches!(state, DIRT | GRASS | COARSE_DIRT | PODZOL | CLAY) {
        Shell::Earth
    } else if matches!(state, STONE | COBBLESTONE | ANDESITE | TUFF | FOUNDATION) {
        Shell::Stone
    } else if let Some(gate) = Gate::at(state) {
        if gate.along_z {
            Shell::GateZ
        } else {
            Shell::GateX
        }
    } else if FluidKind::at(state).is_some() {
        Shell::Water
    } else if (is_grain_cabinet(state)
        || is_shelf(state)
        || crate::kitchen::is_kitchen(state)
        || matches!(
            state,
            OUTPUT_BIN | WOODEN_BOX | CRAFTING_TABLE | DRYING_RACK
        ))
        || !is_solid(state)
        || vertical_bounds(state) != [0.0, 1.0]
        || matches!(state, GLASS | FROSTED_GLASS | GLASS_PANE)
    {
        Shell::Opening
    } else {
        Shell::Built
    }
}

#[derive(Default)]
pub(crate) struct SurveyCache(Cell<Option<(BlockPosition, Survey)>>);

impl SurveyCache {
    pub(crate) fn is_cached(&self) -> bool {
        self.0.get().is_some()
    }

    pub(crate) fn invalidate(&mut self) {
        self.0.set(None);
    }

    pub(crate) fn get<S: SectionStorage>(&self, world: &World<S>, shelf: BlockPosition) -> Survey {
        if let Some((old, survey)) = self.0.get()
            && old == shelf
        {
            return survey;
        }
        let survey = survey(world, shelf);
        self.0.set(Some((shelf, survey)));
        survey
    }
}

fn solid_at<S: SectionStorage>(world: &World<S>, at: BlockPosition, side: [i32; 3]) -> bool {
    at.checked_offset(side)
        .and_then(|neighbor| world.block(neighbor))
        .is_some_and(|state| shell(state).blocks_air())
}

fn doorway<S: SectionStorage>(
    world: &World<S>,
    at: BlockPosition,
    state: BlockState,
    direction: [i32; 3],
) -> Option<BlockPosition> {
    let base = if Gate::at(state).is_some() {
        at
    } else if state == AIR {
        at.checked_offset([0, -1, 0])?
    } else {
        return None;
    };
    let gate = Gate::at(world.block(base)?)?;
    let through = gate.normal();
    if direction != through && direction != through.map(|v| -v) {
        return None;
    }
    let head = base.checked_offset([0, 1, 0])?;
    if world.block(head) != Some(AIR)
        || !solid_at(world, base, [0, -1, 0])
        || !solid_at(world, head, [0, 1, 0])
    {
        return None;
    }
    let side = [through[2], 0, through[0]];
    [base, head]
        .into_iter()
        .all(|level| solid_at(world, level, side) && solid_at(world, level, side.map(|v| -v)))
        .then_some(base)
}

fn survey<S: SectionStorage>(world: &World<S>, shelf: BlockPosition) -> Survey {
    if !world.block(shelf).is_some_and(is_shelf) {
        return Survey::Open;
    }
    let mut pending = VecDeque::from([shelf]);
    let mut interior = BTreeSet::from([shelf]);
    let mut tops = BTreeMap::new();
    let mut entrances = BTreeSet::new();
    while let Some(at) = pending.pop_front() {
        let [x, y, z] = at.0;
        tops.entry([x, z])
            .and_modify(|top: &mut i32| *top = (*top).max(y))
            .or_insert(y);
        for side in SIDES {
            let Some(next) = at.checked_offset(side) else {
                return Survey::Open;
            };
            if interior.contains(&next) {
                continue;
            }
            let state = match world.sample(next) {
                BlockSample::Resident(state) => state,
                BlockSample::Unresident => return Survey::Unloaded,
                BlockSample::Outside => return Survey::Open,
            };
            let kind = shell(state);
            if kind.blocks_air() {
                continue;
            }
            if let Some(entrance) = doorway(world, next, state, side) {
                entrances.insert(entrance);
                continue;
            }
            if kind != Shell::Opening {
                return Survey::Open;
            }
            if (0..3).any(|axis| next.0[axis].abs_diff(shelf.0[axis]) > ROOM_REACH[axis])
                || interior.len() >= ROOM_LIMIT
            {
                return Survey::TooLarge;
            }
            interior.insert(next);
            pending.push_back(next);
        }
    }
    if entrances.is_empty() || interior.len() < 4 {
        return Survey::MissingEntrance;
    }
    if entrances.len() != 1 {
        return Survey::Open;
    }
    for ([x, z], y) in tops {
        let ceiling = BlockPosition([x, y, z]).checked_offset([0, 1, 0]);
        let Some(ceiling) = ceiling else {
            return Survey::MissingCover;
        };
        match world.block(ceiling).map(shell) {
            Some(Shell::Earth) => continue,
            Some(Shell::Built | Shell::Stone) => {}
            _ => return Survey::MissingCover,
        }
        let above = ceiling.checked_offset([0, 1, 0]);
        if !above
            .and_then(|at| world.block(at))
            .is_some_and(|state| shell(state).insulates())
        {
            return Survey::MissingCover;
        }
    }
    Survey::Formed {
        entrance: entrances.pop_first().expect("one cellar entrance"),
    }
}

pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method, Part, Role};
    let mut entry = Entry::from_rule(
        Method::Storage,
        "覆土窖藏",
        "cellar.rs",
        vec![Part::one(Role::Station, Item::CellarShelf, 1)],
    );
    entry.note =
        "窖架可存食物。窖室需封闭并覆土，做一处有门框的两格高门洞，下格安木栅栏门。右键打开窖架。";
    entries.push(entry);
}

pub(crate) fn stores(item: Item) -> bool {
    crate::nutrition::profile(item).is_some_and(|meal| meal.food > 0)
        || matches!(item, Item::Egg | Item::SoySlurry | Item::PotatoSlurry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BlockEdit, DenseSection,
        content::{DIRT, GATE_X, GATE_X_OPEN, PLANKS, STONE},
    };

    #[test]
    fn shelf_requires_a_small_enclosed_room_with_an_earth_roof_and_framed_gate() {
        let shelf = BlockPosition([6, 1, 6]);
        let gate = BlockPosition([7, 1, 4]);
        let mut world: World<DenseSection> = World::new([shelf.split().0]);
        let mut edits = Vec::new();
        for x in 4..=10 {
            for z in 4..=10 {
                for y in 0..=3 {
                    if [0, 3].contains(&y) || [4, 10].contains(&x) || [4, 10].contains(&z) {
                        let at = BlockPosition([x, y, z]);
                        let state = if at == gate {
                            GATE_X
                        } else if at == BlockPosition([7, 2, 4]) {
                            AIR
                        } else if y == 3 {
                            DIRT
                        } else {
                            STONE
                        };
                        edits.push(BlockEdit {
                            position: at,
                            state,
                        });
                    }
                }
            }
        }
        edits.push(BlockEdit {
            position: shelf,
            state: CELLAR_SHELF,
        });
        world.apply(&edits).unwrap();
        assert_eq!(
            world.cellar_survey(shelf),
            Survey::Formed { entrance: gate }
        );
        world
            .apply(&[BlockEdit {
                position: gate,
                state: GATE_X_OPEN,
            }])
            .unwrap();
        assert_eq!(
            world.cellar_survey(shelf),
            Survey::Formed { entrance: gate }
        );

        let ceiling = BlockPosition([6, 3, 6]);
        world
            .apply(&[BlockEdit {
                position: ceiling,
                state: PLANKS,
            }])
            .unwrap();
        assert_eq!(world.cellar_survey(shelf), Survey::MissingCover);
        world
            .apply(&[BlockEdit {
                position: ceiling.checked_offset([0, 1, 0]).unwrap(),
                state: DIRT,
            }])
            .unwrap();
        assert_eq!(
            world.cellar_survey(shelf),
            Survey::Formed { entrance: gate }
        );
        let gate_head = gate.checked_offset([0, 1, 0]).unwrap();
        world
            .apply(&[
                BlockEdit {
                    position: gate,
                    state: STONE,
                },
                BlockEdit {
                    position: gate_head,
                    state: STONE,
                },
            ])
            .unwrap();
        assert_eq!(world.cellar_survey(shelf), Survey::MissingEntrance);
        world
            .apply(&[
                BlockEdit {
                    position: gate,
                    state: GATE_X,
                },
                BlockEdit {
                    position: gate_head,
                    state: AIR,
                },
                BlockEdit {
                    position: BlockPosition([4, 2, 5]),
                    state: AIR,
                },
            ])
            .unwrap();
        assert!(matches!(
            world.cellar_survey(shelf),
            Survey::TooLarge | Survey::Open
        ));
    }
}
