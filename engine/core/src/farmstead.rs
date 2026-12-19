use crate::{
    AIR, BlockEdit, BlockPosition, BlockState, DenseSection, HorizontalFacing,
    MultiblockDefinition, MultiblockPort, Player, World,
    content::{
        FluidKind, Item, WATERWHEEL_PART, WATERWHEEL_PART_Z, WOODEN_WATERWHEEL, WOODEN_WATERWHEEL_Z,
    },
};

pub mod breeding;
pub mod dam;
pub mod heat;
mod hydraulics;
pub(crate) mod irrigation;
pub use irrigation::FlowReading;
pub mod mixing;
pub mod timber;
pub mod transmission;

pub static WATERWHEEL: MultiblockDefinition<8> = MultiblockDefinition {
    id: "sandbox:wooden_waterwheel",
    controller_block: WOODEN_WATERWHEEL,
    controller_item: Item::WoodenWaterwheel,
    shell_block: WATERWHEEL_PART,
    shell: [
        [0, -1, -1],
        [0, -1, 0],
        [0, -1, 1],
        [0, 0, -1],
        [0, 0, 1],
        [0, 1, -1],
        [0, 1, 0],
        [0, 1, 1],
    ],
    ports: &[
        MultiblockPort {
            id: "axle_west",
            offset: [0, 0, 0],
            face: [-1, 0, 0],
            requires_air: false,
        },
        MultiblockPort {
            id: "axle_east",
            offset: [0, 0, 0],
            face: [1, 0, 0],
            requires_air: false,
        },
        MultiblockPort {
            id: "lower_rim",
            offset: [0, -1, -1],
            face: [0, 0, -1],
            requires_air: false,
        },
        MultiblockPort {
            id: "discharge",
            offset: [0, 1, 1],
            face: [0, 0, 1],
            requires_air: false,
        },
    ],
};

pub const fn is_waterwheel(state: BlockState) -> bool {
    matches!(state, WOODEN_WATERWHEEL | WOODEN_WATERWHEEL_Z) || crate::content::is_wheel_rim(state)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Waterwheel {
    pub center: BlockPosition,
    pub facing: HorizontalFacing,
}

impl Waterwheel {
    pub(crate) fn from_placement(bottom: BlockPosition, player: Player) -> Option<Self> {
        let [x, _, z] = player.direction();
        let facing = if x.abs() > z.abs() {
            HorizontalFacing::North
        } else {
            HorizontalFacing::East
        };
        Some(Self {
            center: bottom.checked_offset([0, 1, 0])?,
            facing,
        })
    }

    pub fn from_controller(center: BlockPosition, state: BlockState) -> Option<Self> {
        let facing = match state {
            WOODEN_WATERWHEEL => HorizontalFacing::North,
            WOODEN_WATERWHEEL_Z => HorizontalFacing::East,
            _ => return None,
        };
        Some(Self { center, facing })
    }

    pub(crate) fn edits(self) -> Option<[BlockEdit; 9]> {
        let offset = u32::from(self.facing == HorizontalFacing::East);
        let shell = WATERWHEEL.shell_cells(self.center, self.facing)?;
        let mut edits = [BlockEdit {
            position: self.center,
            state: WOODEN_WATERWHEEL + offset,
        }; 9];
        for (edit, position) in edits[1..].iter_mut().zip(shell) {
            *edit = BlockEdit {
                position,
                state: WATERWHEEL_PART + offset,
            };
        }
        Some(edits)
    }

    pub(crate) fn placement(self, world: &World<DenseSection>) -> Option<[BlockEdit; 9]> {
        let mut edits = self.edits()?;
        for edit in &mut edits {
            let terrain = world.terrain_block(edit.position)?;
            if terrain != AIR && !crate::content::replaceable_vegetation(terrain) {
                return None;
            }
            if let Some(water) = world.fluid_at(edit.position) {
                if edit.position == self.center || water.kind() != FluidKind::Water {
                    return None;
                }
                edit.state = water.project(edit.state);
            }
            if !world.accepts_terrain_edit(*edit) {
                return None;
            }
        }
        Some(edits)
    }

    pub fn from_part(
        world: &World<DenseSection>,
        position: BlockPosition,
        state: BlockState,
    ) -> Option<Self> {
        if let Some(wheel) = Self::from_controller(position, state) {
            return wheel.intact(world).then_some(wheel);
        }
        if !crate::content::is_wheel_rim(state) {
            return None;
        }
        let facing = match world.terrain_block(position)? {
            WATERWHEEL_PART => HorizontalFacing::North,
            WATERWHEEL_PART_Z => HorizontalFacing::East,
            _ => return None,
        };
        WATERWHEEL.shell.iter().find_map(|&offset| {
            let center = position.checked_offset(facing.rotate(offset).map(|n| -n))?;
            let wheel = Self { center, facing };
            wheel.intact(world).then_some(wheel)
        })
    }

    fn intact(self, world: &World<DenseSection>) -> bool {
        self.edits().is_some_and(|edits| {
            edits
                .into_iter()
                .all(|part| world.terrain_block(part.position) == Some(part.state))
        })
    }

    pub fn driven(self, world: &World<DenseSection>) -> bool {
        self.current_direction(world) != 0
    }

    /// The two end faces of the bottom row, in local -Z / +Z order.
    pub fn race_ends(self, world: &World<DenseSection>) -> [bool; 2] {
        [-1, 1].map(|sign| {
            let offset = self.facing.rotate([0, -1, 2 * sign]);
            let face = self.facing.rotate([0, 0, -sign]);
            self.center
                .checked_offset(offset)
                .and_then(|p| world.block(p))
                .is_some_and(|s| irrigation::race_port(s, face))
        })
    }
    fn lower_rim(self) -> Option<[BlockPosition; 3]> {
        let at = |z| self.center.checked_offset(self.facing.rotate([0, -1, z]));
        Some([at(-1)?, at(0)?, at(1)?])
    }

    pub(crate) fn rim_flow(self, world: &World<DenseSection>) -> (u8, i8) {
        let Some(row) = self.lower_rim() else {
            return (0, 0);
        };
        let levels = row.map(|at| {
            world
                .fluid_at(at)
                .filter(|w| {
                    w.kind() == FluidKind::Water
                        && !w.source()
                        && u32::from(w.level()) < FluidKind::FULL
                })
                .map_or(0, |w| w.level())
        });
        let count = levels.iter().filter(|&&level| level != 0).count() as u8;
        let [a, b, c] = levels;
        let direction = if count != 3 {
            0
        } else if a > b && b > c {
            1
        } else if a < b && b < c {
            -1
        } else {
            0
        };
        (count, direction)
    }

    fn current_direction(self, world: &World<DenseSection>) -> i8 {
        if self.intact(world) {
            self.rim_flow(world).1
        } else {
            0
        }
    }

    pub(crate) fn pipe_passage(
        world: &World<DenseSection>,
        inlet: BlockPosition,
        state: BlockState,
        direction: [i32; 3],
    ) -> Option<(Self, [BlockPosition; 3], i8)> {
        let wheel = Self::from_part(world, inlet, state)?;
        let mut row = wheel.lower_rim()?;
        for sign in [-1, 1] {
            if direction == wheel.facing.rotate([0, 0, sign])
                && wheel
                    .center
                    .checked_offset(wheel.facing.rotate([0, -1, -sign]))
                    == Some(inlet)
            {
                if sign < 0 {
                    row.reverse();
                }
                return Some((wheel, row, sign as i8));
            }
        }
        None
    }

    pub(crate) fn attached_load(self, world: &World<DenseSection>) -> Option<BlockPosition> {
        world
            .drives
            .layout()
            .at(self.center)?
            .loads
            .first()
            .map(|&(at, _)| at)
    }

    pub(crate) fn removal(self, world: &World<DenseSection>) -> Option<[BlockEdit; 9]> {
        self.edits().map(|edits| {
            edits.map(|edit| BlockEdit {
                state: world
                    .fluid_at(edit.position)
                    .map_or(AIR, |fluid| fluid.project(AIR)),
                ..edit
            })
        })
    }
}

const TICKS_PER_TURN: i16 = 80;
pub(crate) const RATED_WHEEL_FLOW: u8 = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RoutedWheel {
    pub direction: i8,
    pub flow: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WheelRotation {
    pub wheel: Waterwheel,
    phase: i16,
    velocity: i16,
}

impl WheelRotation {
    pub(crate) fn new(wheel: Waterwheel) -> Self {
        Self {
            wheel,
            phase: 0,
            velocity: 0,
        }
    }

    pub(crate) fn advance(&mut self, world: &World<DenseSection>, routed: Option<RoutedWheel>) {
        let rated = i16::from(RATED_WHEEL_FLOW);
        self.velocity = routed.map_or_else(
            || i16::from(self.wheel.current_direction(world)) * rated,
            |drive| i16::from(drive.direction) * i16::from(drive.flow),
        );
        self.phase = (self.phase + self.velocity).rem_euclid(TICKS_PER_TURN * rated);
    }

    pub(crate) fn turning(self) -> bool {
        self.velocity != 0
    }

    pub fn angle(self, fraction: f32) -> f32 {
        let sub_tick = self.velocity as f32 * (fraction.clamp(0.0, 1.0) - 1.0);
        (self.phase as f32 + sub_tick) * std::f32::consts::TAU
            / (TICKS_PER_TURN * i16::from(RATED_WHEEL_FLOW)) as f32
    }
}

fn load_axis(state: BlockState) -> Option<HorizontalFacing> {
    use crate::content::{
        ADVANCED_WORKBENCH, SEED_WINNOWER, SEED_WINNOWER_Z, WATER_MILL, WATER_MILL_Z,
        WATER_THRESHER, WATER_THRESHER_Z, WOOD_TIMBER_MACHINE,
    };
    match state {
        WATER_MILL | WATER_THRESHER | SEED_WINNOWER => Some(HorizontalFacing::North),
        WATER_MILL_Z | WATER_THRESHER_Z | SEED_WINNOWER_Z => Some(HorizontalFacing::East),
        state if crate::content::is_advanced_workbench(state) => {
            Some(HorizontalFacing::ALL[((state - ADVANCED_WORKBENCH) % 2) as usize])
        }
        state if mixing::mixer_facing(state).is_some() => {
            let facing = mixing::mixer_facing(state).expect("mixer state has a facing");
            Some(HorizontalFacing::ALL[facing as usize % 2])
        }
        state if let Some(facing) = crate::large_kiln::bellows_facing(state) => {
            Some(if crate::large_kiln::bellows_shaft(facing)[0] == 0 {
                HorizontalFacing::East
            } else {
                HorizontalFacing::North
            })
        }
        state if timber::is_controller(state) => {
            Some(HorizontalFacing::ALL[((state - WOOD_TIMBER_MACHINE) % 2) as usize])
        }
        _ => None,
    }
}

pub fn accepts_shaft_item(state: BlockState) -> bool {
    is_waterwheel(state)
        || load_axis(state).is_some()
        || timber::is_part(state)
        || transmission::part(state)
}

pub(crate) fn shaft_port(state: BlockState, face: [i32; 3]) -> bool {
    transmission::connects(state, face)
}

fn accepts_axle(state: BlockState, through: [i32; 3]) -> bool {
    crate::large_kiln::bellows_facing(state)
        .is_none_or(|facing| crate::large_kiln::bellows_shaft(facing) == through)
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Drive {
    NoAxle,
    Misaligned,
    NoWheel,
    Incomplete,
    Disconnected,
    Waiting(u8),
    Lifting,
    Stopped(u8),
    Powered(u8),
}

impl Drive {
    fn power(self) -> u8 {
        if let Self::Powered(value) = self {
            value
        } else {
            0
        }
    }
}

pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>, has_research: bool) {
    use crate::{
        CraftingStation,
        guide::{Entry, Method, Part, Role},
    };
    let mill = CraftingStation::WaterMill(BlockPosition([0; 3]));
    let mill_index = entries
        .iter()
        .position(|entry| entry.transfer_for(mill).is_some());
    if let Some(index) = mill_index {
        let entry = &mut entries[index];
        entry.parts.extend([
            Part::one(Role::Station, Item::WoodenWaterwheel, 1),
            Part::one(Role::Station, Item::ShortAxle, 1),
        ]);
        entry.note = "用传动轴连接木水轮和水力石磨。停轮或装上提水斗后暂停研磨。";
    }
    let mut entry = Entry::from_rule(
        Method::Processing,
        "Install the wooden waterwheel",
        "farmstead.rs",
        vec![Part::one(Role::Station, Item::WoodenWaterwheel, 1)],
    );
    entry.note = "对准河床顶面放置木水轮。底排三格均须有同向流水，也可从底排一端接入工程供水。轴心沿轴向连接传动件。";
    entries.insert(mill_index.unwrap_or(entries.len()), entry);
    let mut entry = Entry::from_rule(
        Method::Processing,
        "Assist woodworking at the advanced bench",
        "farmstead.rs",
        [
            Item::AdvancedWorkbench,
            Item::ShortAxle,
            Item::WoodenWaterwheel,
        ]
        .map(|item| Part::one(Role::Station, item, 1))
        .to_vec(),
    );
    entry.note =
        "用传动轴连接木水轮和高级工作台。受助力的工单在水轮满速时工时减半，停轮后按手工速度继续。";
    entries.push(entry);
    timber::guide_placement(entries);
    dam::guide_entries(entries);
    heat::guide(entries);
    mixing::guide(entries);
    breeding::guide_entries(entries, has_research);
    irrigation::guide_entries(entries);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SectionPosition;

    #[test]
    fn nine_cell_wheels_resolve_from_any_part_and_require_directed_flow() {
        for facing in [HorizontalFacing::North, HorizontalFacing::East] {
            let wheel = Waterwheel {
                center: BlockPosition([7, 4, 7]),
                facing,
            };
            let mut world = World::new([SectionPosition::new([0; 3]).unwrap()]);
            let parts = wheel.edits().unwrap();
            world.apply(&parts).unwrap();
            for part in parts {
                assert_eq!(
                    Waterwheel::from_part(&world, part.position, part.state),
                    Some(wheel)
                );
            }

            let row = wheel.lower_rim().unwrap();
            let water = FluidKind::Water;
            let fill = |world: &mut World<DenseSection>, levels: [u32; 3]| {
                let mut edits = Vec::new();
                for (position, level) in row.into_iter().zip(levels) {
                    let rim = world.terrain_block(position).unwrap();
                    let state = match level {
                        0 => AIR,
                        9 => water.source(),
                        n => water.flow_state(n),
                    };
                    let fluid = crate::FluidState::split_block(state).1;
                    edits.push(BlockEdit {
                        position,
                        state: fluid.map_or(rim, |f| f.project(rim)),
                    });
                }
                world.apply(&edits).unwrap();
            };
            for part in parts {
                assert_eq!(
                    crate::content::is_solid(part.state),
                    part.position == wheel.center
                );
            }
            for z in -1..=1 {
                world
                    .apply(&[BlockEdit {
                        position: wheel
                            .center
                            .checked_offset(facing.rotate([0, -2, z]))
                            .unwrap(),
                        state: water.flow_state((6 - z) as u32),
                    }])
                    .unwrap();
            }
            assert!(!wheel.driven(&world));
            for levels in [
                [9, 9, 9],
                [9, 7, 6],
                [7, 6, 0],
                [7, 0, 5],
                [0, 6, 5],
                [7, 6, 7],
                [6, 6, 6],
                [8, 7, 6],
            ] {
                fill(&mut world, levels);
                assert!(!wheel.driven(&world));
            }
            for (levels, direction) in [([7, 6, 5], 1), ([4, 5, 6], -1)] {
                fill(&mut world, levels);
                assert_eq!(wheel.current_direction(&world), direction);
                for position in row {
                    let state = world.block(position).unwrap();
                    assert_eq!(Waterwheel::from_part(&world, position, state), Some(wheel));
                    assert!(!crate::content::is_solid(state));
                }
            }
            let saved = row.map(|at| world.fluid_at(at));
            world.apply(&wheel.removal(&world).unwrap()).unwrap();
            assert!(!wheel.driven(&world));
            assert_eq!(saved, row.map(|at| world.fluid_at(at)));
            world.apply(&wheel.placement(&world).unwrap()).unwrap();
            assert_eq!(wheel.current_direction(&world), -1);
        }
    }
}

#[cfg(test)]
mod water_tests;
