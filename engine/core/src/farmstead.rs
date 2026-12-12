use std::collections::{BTreeMap, BTreeSet};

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
    matches!(state, WOODEN_WATERWHEEL..=WATERWHEEL_PART_Z)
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

    pub fn from_part(
        world: &World<DenseSection>,
        position: BlockPosition,
        state: BlockState,
    ) -> Option<Self> {
        if let Some(wheel) = Self::from_controller(position, state) {
            return wheel.intact(world).then_some(wheel);
        }
        let facing = match state {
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
                .all(|part| world.block(part.position) == Some(part.state))
        })
    }

    pub fn driven(self, world: &World<DenseSection>) -> bool {
        self.current_direction(world) != 0
    }

    fn current_direction(self, world: &World<DenseSection>) -> i8 {
        if !self.intact(world) {
            return 0;
        }
        let strength = |offset| {
            self.center
                .checked_offset(self.facing.rotate(offset))
                .and_then(|at| world.fluid_at(at))
                .filter(|fluid| fluid.kind() == FluidKind::Water)
        };
        // The wheel needs directed flow near its lower rim. Static water does not do work.
        for (y, sweep) in [(-2, -2..=2), (-1, -3..=-2), (-1, 2..=3)] {
            for z in sweep {
                let Some(flow) = strength([0, y, z]).filter(|water| !water.source()) else {
                    continue;
                };
                for step in [-1, 1] {
                    if let Some(neighbor) = strength([0, y, z + step]) {
                        match flow.level().cmp(&neighbor.level()) {
                            std::cmp::Ordering::Greater => return step as i8,
                            std::cmp::Ordering::Less => return -step as i8,
                            std::cmp::Ordering::Equal => {}
                        }
                    }
                }
            }
        }
        0
    }

    pub(crate) fn pipe_passage(
        world: &World<DenseSection>,
        inlet: BlockPosition,
        state: BlockState,
        direction: [i32; 3],
    ) -> Option<(Self, BlockPosition, i8)> {
        let wheel = Self::from_part(world, inlet, state)?;
        for sign in [-1, 1] {
            if direction == wheel.facing.rotate([0, 0, sign])
                && wheel
                    .center
                    .checked_offset(wheel.facing.rotate([0, -1, -sign]))
                    == Some(inlet)
            {
                let exit = wheel
                    .center
                    .checked_offset(wheel.facing.rotate([0, -1, sign]))?;
                return Some((wheel, exit, sign as i8));
            }
        }
        None
    }

    pub(crate) fn attached_load(self, world: &World<DenseSection>) -> Option<BlockPosition> {
        let axle = axle_for(self.facing);
        [-1, 1].into_iter().find_map(|side| {
            let join = self
                .center
                .checked_offset(self.facing.rotate([side, 0, 0]))?;
            let load = self
                .center
                .checked_offset(self.facing.rotate([2 * side, 0, 0]))?;
            let input = self.facing.rotate([-side, 0, 0]);
            (world.block(join) == Some(axle)
                && world.block(load).is_some_and(|state| {
                    load_axis(state) == Some(self.facing) && accepts_axle(state, input)
                }))
            .then_some(load)
        })
    }

    pub(crate) fn removal(self) -> Option<[BlockEdit; 9]> {
        self.edits()
            .map(|edits| edits.map(|edit| BlockEdit { state: AIR, ..edit }))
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
        let natural = self.wheel.current_direction(world);
        let rated = i16::from(RATED_WHEEL_FLOW);
        self.velocity = if natural != 0 {
            i16::from(natural) * rated
        } else {
            routed.map_or(0, |drive| {
                i16::from(drive.direction) * i16::from(drive.flow)
            })
        };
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

fn axle_for(facing: HorizontalFacing) -> BlockState {
    if facing == HorizontalFacing::North {
        crate::content::SHORT_AXLE
    } else {
        crate::content::SHORT_AXLE_Z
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

fn accepts_axle(state: BlockState, through: [i32; 3]) -> bool {
    crate::large_kiln::bellows_facing(state)
        .is_none_or(|facing| crate::large_kiln::bellows_shaft(facing) == through)
}

pub(crate) fn power_for_load(
    world: &World<DenseSection>,
    load: BlockPosition,
    reserved: &BTreeSet<BlockPosition>,
    routed: &BTreeMap<BlockPosition, RoutedWheel>,
) -> u8 {
    let Some(state) = world.block(load) else {
        return 0;
    };
    let Some(facing) = load_axis(state) else {
        return 0;
    };
    if timber::is_controller(state) && timber::controller_at(world, load) != Some(load) {
        return 0;
    }
    let mut available = 0;
    for step in [-1, 1] {
        if load
            .checked_offset(facing.rotate([step, 0, 0]))
            .and_then(|at| world.block(at))
            != Some(axle_for(facing))
        {
            continue;
        }
        let Some(center) = load.checked_offset(facing.rotate([2 * step, 0, 0])) else {
            continue;
        };
        let Some(wheel) = world
            .block(center)
            .and_then(|state| Waterwheel::from_controller(center, state))
        else {
            continue;
        };
        if wheel.facing != facing
            || reserved.contains(&center)
            || wheel.attached_load(world) != Some(load)
        {
            continue;
        }
        let flow = if wheel.driven(world) {
            RATED_WHEEL_FLOW
        } else {
            routed.get(&center).map_or(0, |drive| drive.flow)
        };
        available = available.max(flow);
    }
    available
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
        entry.note = "用一格同轴短轴连接木水轮与石磨。水轮转动时研磨，断力时暂停，装提水斗后改供提水。完成后从产物槽取出粗麦粉。";
    }
    let mut entry = Entry::from_rule(
        Method::Processing,
        "Install the wooden waterwheel",
        "farmstead.rs",
        vec![Part::one(Role::Station, Item::WoodenWaterwheel, 1)],
    );
    entry.note = "预留一面三格高、三格宽的轮面，对实心顶面放下木水轮。让流动的水经过下缘。轴心可接一格短轴，供同轴的一台机器使用。";
    entry.structure = Some(WATERWHEEL.blueprint());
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
    entry.note = "用同轴短轴把水轮接到高级台。木材、木棍、轮毂、短轴、水轮和石磨可获得助力，满速时工时减半。停轮后按手工速度继续。";
    entries.push(entry);
    timber::guide_structure(entries);
    dam::guide_entries(entries);
    heat::guide(entries);
    mixing::guide(entries);
    breeding::guide_structure(entries, has_research);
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

            let upstream = wheel
                .center
                .checked_offset(facing.rotate([0, -2, -2]))
                .unwrap();
            let downstream = wheel
                .center
                .checked_offset(facing.rotate([0, -2, -1]))
                .unwrap();
            let water = FluidKind::Water;
            world
                .apply(&[
                    BlockEdit {
                        position: upstream,
                        state: water.source(),
                    },
                    BlockEdit {
                        position: downstream,
                        state: water.source(),
                    },
                ])
                .unwrap();
            assert!(!wheel.driven(&world));
            world
                .apply(&[BlockEdit {
                    position: downstream,
                    state: water.flow_state(6),
                }])
                .unwrap();
            assert!(wheel.driven(&world));
            world.apply(&wheel.removal().unwrap()).unwrap();
            assert!(!wheel.driven(&world));
            for part in parts {
                assert_eq!(world.block(part.position), Some(AIR));
            }
        }
    }
}
