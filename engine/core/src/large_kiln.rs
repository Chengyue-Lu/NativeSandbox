use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockPosition, BlockState, DenseSection, HorizontalFacing, MultiblockBlueprint,
    MultiblockDefinition, MultiblockPort, RayHit, World,
    content::{
        FIRED_BRICKS, Item, LARGE_KILN_CORE, REFRACTORY_BRICKS, WOODEN_BELLOWS, WOODEN_BELLOWS_WEST,
    },
};

const fn shell<const N: usize>(rooms: i32) -> [[i32; 3]; N] {
    let mut cells = [[0; 3]; N];
    let mut index = 0;
    let mut y = -1;
    while y <= 1 {
        let mut z = 0;
        while z <= rooms + 1 {
            let mut x = -1;
            while x <= 1 {
                let aperture = x == 0 && ((y == 0 && z <= rooms) || (y == 1 && z == rooms));
                if !aperture {
                    cells[index] = [x, y, z];
                    index += 1;
                }
                x += 1;
            }
            z += 1;
        }
        y += 1;
    }
    assert!(index == N);
    cells
}

const MOUTH: MultiblockPort = MultiblockPort {
    id: "mouth",
    offset: [0; 3],
    face: [0, 0, -1],
    requires_air: true,
};

const fn flue(depth: i32) -> MultiblockPort {
    MultiblockPort {
        id: "flue",
        offset: [0, 1, depth],
        face: [0, 1, 0],
        requires_air: true,
    }
}

pub const BELLOWS_PORTS: [MultiblockPort; 2] = [
    MultiblockPort {
        id: "bellows_left",
        offset: [-1, 0, 0],
        face: [-1, 0, 0],
        requires_air: false,
    },
    MultiblockPort {
        id: "bellows_right",
        offset: [1, 0, 0],
        face: [1, 0, 0],
        requires_air: false,
    },
];

pub fn bellows_facing(state: BlockState) -> Option<HorizontalFacing> {
    let offset = state.checked_sub(WOODEN_BELLOWS)?;
    (state <= WOODEN_BELLOWS_WEST).then(|| HorizontalFacing::ALL[offset as usize])
}

pub fn bellows_shaft(facing: HorizontalFacing) -> [i32; 3] {
    facing.rotate([0, 0, 1])
}

/// A windbox can drive either side of the opening. Both ports serve one firebox.
pub(crate) fn bellows_airflow(
    center: BlockPosition,
    facing: HorizontalFacing,
    world: &World<DenseSection>,
    irrigation: &crate::farmstead::irrigation::Irrigation,
) -> u8 {
    BELLOWS_PORTS
        .into_iter()
        .filter_map(|port| {
            let wall = center.checked_offset(facing.rotate(port.offset))?;
            let outside = facing.rotate(port.face);
            let fan = wall.checked_offset(outside)?;
            let direction = world.block(fan).and_then(bellows_facing)?;
            if bellows_shaft(direction) != outside {
                return None;
            }
            Some(crate::farmstead::power_for_load(
                world,
                fan,
                &irrigation.buckets,
                &irrigation.routed_wheels,
            ))
        })
        .max()
        .unwrap_or(0)
}

const SHELL_SMALL: MultiblockDefinition<24> = MultiblockDefinition {
    id: "sandbox:large_kiln",
    controller_block: LARGE_KILN_CORE,
    controller_item: Item::LargeKilnCore,
    shell_block: FIRED_BRICKS,
    shell: shell(1),
    ports: &[MOUTH, flue(1), BELLOWS_PORTS[0], BELLOWS_PORTS[1]],
};
const SHELL_LONG: MultiblockDefinition<32> = MultiblockDefinition {
    id: "sandbox:large_kiln_extended",
    controller_block: LARGE_KILN_CORE,
    controller_item: Item::LargeKilnCore,
    shell_block: FIRED_BRICKS,
    shell: shell(2),
    ports: &[MOUTH, flue(2), BELLOWS_PORTS[0], BELLOWS_PORTS[1]],
};
const LINING: [([i32; 3], crate::BlockState); 7] = [
    ([0, -1, 0], REFRACTORY_BRICKS),
    ([0, -1, 1], REFRACTORY_BRICKS),
    ([-1, 0, 1], REFRACTORY_BRICKS),
    ([1, 0, 1], REFRACTORY_BRICKS),
    ([0, -1, 2], REFRACTORY_BRICKS),
    ([-1, 0, 2], REFRACTORY_BRICKS),
    ([1, 0, 2], REFRACTORY_BRICKS),
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Chamber {
    One,
    Two,
}

impl Chamber {
    pub const ALL: [Self; 2] = [Self::One, Self::Two];

    pub fn blueprint(self) -> MultiblockBlueprint {
        let (base, overrides) = match self {
            Self::One => (SHELL_SMALL.blueprint(), &LINING[..4]),
            Self::Two => (SHELL_LONG.blueprint(), &LINING[..]),
        };
        MultiblockBlueprint { overrides, ..base }
    }

    const fn length(self) -> u8 {
        match self {
            Self::One => 1,
            Self::Two => 2,
        }
    }

    pub const fn volume_capacity(self) -> u8 {
        self.length() * 8
    }

    pub const fn firing_capacity(self) -> u8 {
        let volume = self.volume_capacity();
        if volume <= 12 { volume } else { 12 }
    }

    pub fn usable_capacity(self, airflow: u8) -> u8 {
        let natural = self.firing_capacity();
        let rated = crate::farmstead::RATED_WHEEL_FLOW;
        natural + (self.volume_capacity() - natural) * airflow.min(rated) / rated
    }

    pub(crate) fn at(
        center: BlockPosition,
        facing: HorizontalFacing,
        world: &World<DenseSection>,
    ) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|chamber| chamber.formed(center, facing, world))
    }

    pub(crate) fn matches_wall(
        self,
        center: BlockPosition,
        facing: HorizontalFacing,
        at: BlockPosition,
    ) -> bool {
        self.blueprint()
            .shell
            .iter()
            .any(|&local| center.checked_offset(facing.rotate(local)) == Some(at))
    }

    fn empty_cells(self) -> impl Iterator<Item = [i32; 3]> {
        let length = i32::from(self.length());
        let ports = self.blueprint().ports;
        (1..=length)
            .map(|z| [0, 0, z])
            .chain([flue(length).offset])
            .chain(
                ports
                    .iter()
                    .filter(|port| port.requires_air)
                    .map(|port| std::array::from_fn(|axis| port.offset[axis] + port.face[axis])),
            )
    }

    pub(crate) fn loaded(
        self,
        center: BlockPosition,
        facing: HorizontalFacing,
        world: &World<DenseSection>,
    ) -> bool {
        self.blueprint()
            .cells()
            .map(|(local, _)| local)
            .chain(self.empty_cells())
            .all(|local| {
                center
                    .checked_offset(facing.rotate(local))
                    .and_then(|at| world.block(at))
                    .is_some()
            })
    }

    pub(crate) fn wall_count(
        self,
        center: BlockPosition,
        facing: HorizontalFacing,
        world: &World<DenseSection>,
    ) -> u32 {
        self.blueprint()
            .cells()
            .skip(1)
            .filter(|&(local, state)| {
                center
                    .checked_offset(facing.rotate(local))
                    .and_then(|at| world.block(at))
                    .is_some_and(|actual| {
                        actual == state
                            || (state == FIRED_BRICKS && actual == crate::content::MORTARED_BRICKS)
                    })
            })
            .count() as u32
    }

    pub(crate) fn formed(
        self,
        center: BlockPosition,
        facing: HorizontalFacing,
        world: &World<DenseSection>,
    ) -> bool {
        self.wall_count(center, facing, world) as usize == self.blueprint().shell.len()
            && self.empty_cells().all(|local| {
                center
                    .checked_offset(facing.rotate(local))
                    .and_then(|at| world.block(at))
                    == Some(AIR)
            })
    }
}

pub(crate) fn mouth(center: BlockPosition, facing: HorizontalFacing, hit: RayHit) -> bool {
    hit.block == center && hit.face == facing.rotate(MOUTH.face)
}

pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method, Part, Role};
    for chamber in Chamber::ALL {
        let blueprint = chamber.blueprint();
        let refractory = blueprint.overrides.len() as u16;
        let body = blueprint.shell.len() as u16 - refractory;
        let title = match chamber {
            Chamber::One => "搭独立大陶窑",
            Chamber::Two => "接长大陶窑",
        };
        let mut entry = Entry::from_rule(
            Method::Processing,
            title,
            "large_kiln.rs",
            vec![
                Part::one(Role::Station, Item::LargeKilnCore, 1),
                Part::one(Role::Input, Item::FiredBrick, body),
                Part::one(Role::Input, Item::RefractoryBrick, refractory),
            ],
        );
        entry.structure = Some(blueprint);
        entry.note = match chamber {
            Chamber::One => {
                "普通砖作外围，高温砖作受热面，窑口和烟道保持净空。可用已有干器坯和干砖坯开第一炉。"
            }
            Chamber::Two => {
                "将冷却后的空窑加深一格，把烟道移到新的最内侧窑室。窑口查总装位与自然通风能烧成的数量。"
            }
        };
        entries.push(entry);
    }
    let mut assisted = Entry::from_rule(
        Method::Processing,
        "接风箱提高大陶窑装量",
        "large_kiln.rs",
        [
            Item::LargeKilnCore,
            Item::WoodenBellows,
            Item::ShortAxle,
            Item::WoodenWaterwheel,
        ]
        .map(|item| Part::one(Role::Station, item, 1))
        .to_vec(),
    );
    assisted.structure = Some(Chamber::Two.blueprint());
    assisted.note = "在窑芯一侧的外墙外放风箱，风嘴贴砖，后端接一格同轴短轴。长窑供风可用更多实装格。超过自然通风装量的批次需达到助燃温档，断力后跌出该温档即暂停。";
    entries.push(assisted);
    crate::kiln::large_firing_guide(entries);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockEdit, SectionPosition, content::DIRT, kiln::Kiln};

    #[test]
    fn a_cool_kiln_recounts_its_room_after_moving_the_open_flue() {
        let mut world = World::new([SectionPosition::new([0; 3]).unwrap()]);
        let center = BlockPosition([7, 4, 7]);
        let facing = HorizontalFacing::West;
        let at = |offset| center.checked_offset(facing.rotate(offset)).unwrap();
        let state = LARGE_KILN_CORE + facing as u32;
        let build = |world: &mut World<DenseSection>, size: Chamber| {
            let layout = size.blueprint();
            let mut plan: Vec<_> = layout
                .cells()
                .map(|(local, material)| BlockEdit {
                    position: at(local),
                    state: if local == [0; 3] { state } else { material },
                })
                .collect();
            plan.extend(size.empty_cells().map(|local| BlockEdit {
                position: at(local),
                state: AIR,
            }));
            world.apply(&plan).unwrap();
        };
        build(&mut world, Chamber::One);
        let mut kiln = Kiln::placed_large_core(center, state, &world).unwrap();
        assert!(kiln.intact(&world));
        assert_eq!(kiln.view(&world, 0).chamber_capacity, Some((8, 8)));
        build(&mut world, Chamber::Two);
        let cap = BlockEdit {
            position: at([0, 2, 2]),
            state: DIRT,
        };
        world.apply(&[cap]).unwrap();
        kiln.refresh_large_extent(&world);
        assert!(!kiln.intact(&world));
        world.apply(&[BlockEdit { state: AIR, ..cap }]).unwrap();
        kiln.refresh_large_extent(&world);
        assert!(kiln.intact(&world));
        assert_eq!(kiln.view(&world, 0).chamber_capacity, Some((16, 12)));
    }
}
