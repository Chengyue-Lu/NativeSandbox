use crate::{
    BlockEdit, BlockPosition, BlockState, DenseSection, HorizontalFacing, MultiblockDefinition,
    MultiblockPort, World,
    content::{
        BIRCH_PLANKS, FluidKind, Item, PLANKS, ROUGH_MASONRY, WOODEN_DAM_GATE, WOODEN_DAM_GATE_WEST,
    },
    guide::{Entry, Method, Part, Role},
};

pub static DAM: MultiblockDefinition<5> = MultiblockDefinition {
    id: "sandbox:wooden_dam_gate",
    controller_block: WOODEN_DAM_GATE,
    controller_item: Item::WoodenDamGate,
    shell_block: ROUGH_MASONRY,
    shell: [[-1, 0, 0], [1, 0, 0], [-1, 1, 0], [0, 1, 0], [1, 1, 0]],
    ports: &[
        MultiblockPort {
            id: "intake",
            offset: [0; 3],
            face: [0, 0, -1],
            requires_air: false,
        },
        MultiblockPort {
            id: "downstream",
            offset: [0; 3],
            face: [0, 0, 1],
            requires_air: false,
        },
        MultiblockPort {
            id: "side_west",
            offset: [-1, 0, 0],
            face: [-1, 0, 0],
            requires_air: false,
        },
        MultiblockPort {
            id: "side_east",
            offset: [1, 0, 0],
            face: [1, 0, 0],
            requires_air: false,
        },
    ],
};

const MAX_HALF_WIDTH: i32 = 3;
const MAX_HEIGHT: i32 = 4;
const FULL_REFERENCE_FLOW: u32 = 24;

pub const fn is_gate(state: BlockState) -> bool {
    matches!(state, WOODEN_DAM_GATE..=WOODEN_DAM_GATE_WEST)
}

#[derive(Clone, Copy)]
pub(crate) struct Dam {
    pub gate: BlockPosition,
    pub facing: HorizontalFacing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DamReading {
    pub width: u8,
    pub height: u8,
    pub wetted: u8,
    pub supply: u32,
    pub outflow_elevation: i64,
}

impl Dam {
    pub(crate) fn from_gate(world: &World<DenseSection>, gate: BlockPosition) -> Option<Self> {
        let state = world.block(gate)?;
        is_gate(state).then(|| Self {
            gate,
            facing: HorizontalFacing::ALL[(state - WOODEN_DAM_GATE) as usize],
        })
    }

    pub(crate) fn edits(self) -> Option<[BlockEdit; 6]> {
        let mut parts = [BlockEdit {
            position: self.gate,
            state: WOODEN_DAM_GATE + self.facing as BlockState,
        }; 6];
        for (edit, position) in parts[1..]
            .iter_mut()
            .zip(DAM.shell_cells(self.gate, self.facing)?)
        {
            *edit = BlockEdit {
                position,
                state: DAM.shell_block,
            };
        }
        Some(parts)
    }

    fn position(self, offset: [i32; 3]) -> Option<BlockPosition> {
        self.gate.checked_offset(self.facing.rotate(offset))
    }

    pub(crate) fn read(self, world: &World<DenseSection>) -> Option<DamReading> {
        let state_at = |x, y| self.position([x, y, 0]).and_then(|at| world.block(at));
        let wood_wall = |state| matches!(state, PLANKS | BIRCH_PLANKS);
        // A wooden base can stay in service while its original boards are replaced.
        // A completed masonry base uses masonry alone for all its extensions.
        let legacy = DAM
            .shell
            .iter()
            .any(|&[x, y, _]| state_at(x, y).is_some_and(wood_wall));
        let wall = |x, y| {
            state_at(x, y)
                .is_some_and(|state| state == DAM.shell_block || (legacy && wood_wall(state)))
        };
        if DAM.shell.iter().any(|&[x, y, _]| !wall(x, y)) {
            return None;
        }
        let mut half_width = 1;
        for width in 2..=MAX_HALF_WIDTH {
            if ![0, 1]
                .into_iter()
                .all(|y| wall(-width, y) && wall(width, y))
            {
                break;
            }
            half_width = width;
        }
        let mut height = 2;
        for y in 2..MAX_HEIGHT {
            if !(-half_width..=half_width).all(|x| wall(x, y)) {
                break;
            }
            height += 1;
        }
        let width = 2 * half_width + 1;
        let wetted = (0..height)
            .flat_map(|y| (-half_width..=half_width).map(move |x| [x, y, -1]))
            .filter_map(|at| self.position(at))
            .filter(|&at| {
                world.fluid_at(at).is_some_and(|water| {
                    water.kind() == FluidKind::Water && u32::from(water.level()) == FluidKind::FULL
                })
            })
            .count() as u8;
        let full_area = (width * height) as f64;
        let supply = (f64::from(FULL_REFERENCE_FLOW)
            * (full_area / 6.0)
            * (f64::from(wetted) / full_area).sqrt())
        .round() as u32;
        Some(DamReading {
            width: width as u8,
            height: height as u8,
            wetted,
            supply,
            outflow_elevation: i64::from(self.gate.0[1]) + i64::from(height),
        })
    }

    pub(crate) fn ports(self, read: DamReading) -> impl Iterator<Item = (BlockPosition, [i32; 3])> {
        let half_width = i32::from(read.width / 2);
        let height = i32::from(read.height);
        let down = (0..height)
            .flat_map(move |y| (-half_width..=half_width).map(move |x| ([x, y, 0], [0, 0, 1])));
        let sides = (0..height).flat_map(move |y| {
            [
                ([-half_width, y, 0], [-1, 0, 0]),
                ([half_width, y, 0], [1, 0, 0]),
            ]
        });
        down.chain(sides).filter_map(move |(offset, face)| {
            Some((self.position(offset)?, self.facing.rotate(face)))
        })
    }
}

pub(super) fn guide_entries(entries: &mut Vec<Entry>) {
    let mut entry = Entry::from_rule(
        Method::Processing,
        "搭建木闸石坝",
        "farmstead/dam.rs",
        vec![
            Part::one(Role::Station, Item::WoodenDamGate, 1),
            Part::one(Role::Input, Item::RoughMasonry, DAM.shell.len() as u16),
            Part::one(Role::Station, Item::WoodenWaterValve, 1),
            Part::one(Role::Station, Item::WoodenWaterPipe, 1),
        ],
    );
    entry.structure = Some(DAM.blueprint());
    entry.note = "用木闸坝芯和粗砌石搭出三格宽、两格高的坝。正面朝来水，侧面或背面可接管。扩大完整坝面会提高受水量与可用高度。";
    entries.push(entry);

    let mut kit = Entry::from_rule(
        Method::Processing,
        "放置预制木闸石坝",
        "farmstead/dam.rs",
        vec![Part::one(Role::Station, Item::WoodenDamKit, 1)],
    );
    kit.note = "对实心河床顶面整件放下。预留三格宽、两格高，正面朝来水，侧面或背面可接管。";
    entries.push(kit);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SectionPosition;

    #[test]
    fn fixed_projection_and_hand_built_wall_measure_the_same_received_water() {
        let gate = BlockPosition([6, 3, 6]);
        let dam = Dam {
            gate,
            facing: HorizontalFacing::East,
        };
        let mut built = World::new([SectionPosition::new([0; 3]).unwrap()]);
        let mut manual = World::new([SectionPosition::new([0; 3]).unwrap()]);
        built.apply(&dam.edits().unwrap()).unwrap();
        for (local, state) in DAM.blueprint().cells() {
            manual
                .apply(&[BlockEdit {
                    position: dam.position(local).unwrap(),
                    state: if local == [0; 3] {
                        state + dam.facing as BlockState
                    } else {
                        BIRCH_PLANKS
                    },
                }])
                .unwrap();
        }
        let inlet = [-1, 0, 1].map(|x| BlockEdit {
            position: dam.position([x, 0, -1]).unwrap(),
            state: FluidKind::Water.source(),
        });
        built.apply(&inlet).unwrap();
        manual.apply(&inlet).unwrap();
        let size = built.section_positions().count();
        let measured = dam.read(&built).unwrap();
        assert_eq!(measured, dam.read(&manual).unwrap());
        assert_eq!(
            (
                measured.width,
                measured.height,
                measured.wetted,
                measured.outflow_elevation
            ),
            (3, 2, 3, 5)
        );
        assert_eq!(measured.supply, 17);
        assert_eq!(built.section_positions().count(), size);
    }

    #[test]
    fn masonry_ignores_natural_stone_and_legacy_dams_can_be_replaced_piece_by_piece() {
        let gate = BlockPosition([8, 3, 8]);
        let dam = Dam {
            gate,
            facing: HorizontalFacing::East,
        };
        let mut world = World::new([SectionPosition::new([0; 3]).unwrap()]);
        let place = |local, state| BlockEdit {
            position: dam.position(local).unwrap(),
            state,
        };
        world.apply(&dam.edits().unwrap()).unwrap();

        for y in 0..2 {
            world
                .apply(&[
                    place([-2, y, 0], crate::content::STONE),
                    place([2, y, 0], crate::content::COBBLESTONE),
                ])
                .unwrap();
        }
        assert_eq!(dam.read(&world).unwrap().width, 3);

        let mut edits = Vec::new();
        for y in 0..4 {
            for x in -3..=3 {
                if [x, y] != [0, 0] {
                    edits.push(place([x, y, 0], ROUGH_MASONRY));
                }
                edits.push(place([x, y, -1], FluidKind::Water.source()));
            }
        }
        world.apply(&edits).unwrap();
        let full = dam.read(&world).unwrap();
        assert_eq!(
            (
                full.width,
                full.height,
                full.wetted,
                full.supply,
                full.outflow_elevation
            ),
            (7, 4, 28, 112, 7)
        );
        assert!(dam.ports(full).any(|(at, face)| {
            at == dam.position([3, 3, 0]).unwrap() && face == dam.facing.rotate([1, 0, 0])
        }));

        for edit in &mut edits {
            if edit.state == ROUGH_MASONRY {
                edit.state = BIRCH_PLANKS;
            }
        }
        world.apply(&edits).unwrap();
        assert_eq!(dam.read(&world), Some(full));
        for local in DAM.shell {
            world.apply(&[place(local, ROUGH_MASONRY)]).unwrap();
            assert!(dam.read(&world).is_some());
        }
        let swapped = dam.read(&world).unwrap();
        assert_eq!((swapped.width, swapped.height), (3, 2));
    }
}
