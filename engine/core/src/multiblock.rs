use crate::content::Item;
use crate::{AIR, BlockPosition, BlockState, DenseSection, RayHit, World};

/// Local coordinates are relative to the controller, with the front facing north (-Z).
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum HorizontalFacing {
    North,
    East,
    South,
    West,
}

impl HorizontalFacing {
    pub const ALL: [Self; 4] = [Self::North, Self::East, Self::South, Self::West];

    pub const fn rotate(self, [x, y, z]: [i32; 3]) -> [i32; 3] {
        match self {
            Self::North => [x, y, z],
            Self::East => [-z, y, x],
            Self::South => [-x, y, -z],
            Self::West => [z, y, -x],
        }
    }

    pub fn rotate_in_cell(self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        match self {
            Self::North => [x, y, z],
            Self::East => [1.0 - z, y, x],
            Self::South => [1.0 - x, y, 1.0 - z],
            Self::West => [z, y, 1.0 - x],
        }
    }

    pub const fn front(self) -> [i32; 3] {
        self.rotate([0, 0, -1])
    }

    pub const fn opposite(self) -> Self {
        Self::ALL[(self as usize + 2) % Self::ALL.len()]
    }

    pub fn from_front(front: [i32; 3]) -> Option<Self> {
        Self::ALL.into_iter().find(|facing| facing.front() == front)
    }

    pub fn facing_player([x, _, z]: [f32; 3]) -> Self {
        if x.abs() > z.abs() {
            if x > 0.0 { Self::West } else { Self::East }
        } else if z > 0.0 {
            Self::North
        } else {
            Self::South
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MultiblockPort {
    pub id: &'static str,
    pub offset: [i32; 3],
    pub face: [i32; 3],
    pub requires_air: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MultiblockBlueprint {
    pub id: &'static str,
    pub controller_block: BlockState,
    pub controller_item: Item,
    pub shell_block: BlockState,
    pub shell: &'static [[i32; 3]],
    pub overrides: &'static [([i32; 3], BlockState)],
    pub ports: &'static [MultiblockPort],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FormedPart {
    pub controller: BlockState,
    pub palette: BlockState,
    pub facing: HorizontalFacing,
    pub local: [i32; 3],
}

impl MultiblockBlueprint {
    pub fn formed_parts(
        self,
        at: BlockPosition,
        facing: HorizontalFacing,
        palette: BlockState,
    ) -> impl Iterator<Item = (BlockPosition, FormedPart)> {
        self.cells().filter_map(move |(local, _)| {
            let position = at.checked_offset(facing.rotate(local))?;
            Some((
                position,
                FormedPart {
                    controller: self.controller_block,
                    palette,
                    facing,
                    local,
                },
            ))
        })
    }

    pub fn cells(self) -> impl Iterator<Item = ([i32; 3], BlockState)> {
        std::iter::once(([0; 3], self.controller_block)).chain(self.shell.iter().map(move |&at| {
            let material = self
                .overrides
                .iter()
                .find(|&&(cell, _)| cell == at)
                .map_or(self.shell_block, |&(_, material)| material);
            (at, material)
        }))
    }

    pub fn axis_bounds(self, axis: usize) -> std::ops::RangeInclusive<i32> {
        self.shell.iter().fold(0, |min, at| min.min(at[axis]))
            ..=self.shell.iter().fold(0, |max, at| max.max(at[axis]))
    }
}

pub struct MultiblockDefinition<const N: usize> {
    pub id: &'static str,
    pub controller_block: BlockState,
    pub controller_item: Item,
    pub shell_block: BlockState,
    pub shell: [[i32; 3]; N],
    pub ports: &'static [MultiblockPort],
}

impl<const N: usize> MultiblockDefinition<N> {
    pub const fn blueprint(&'static self) -> MultiblockBlueprint {
        MultiblockBlueprint {
            id: self.id,
            controller_block: self.controller_block,
            controller_item: self.controller_item,
            shell_block: self.shell_block,
            shell: &self.shell,
            overrides: &[],
            ports: self.ports,
        }
    }

    pub fn matching_shell(
        &self,
        controller: BlockPosition,
        facing: HorizontalFacing,
        matches: impl Fn(BlockPosition) -> bool,
    ) -> u32 {
        self.shell
            .iter()
            .filter(|&&offset| {
                controller
                    .checked_offset(facing.rotate(offset))
                    .is_some_and(&matches)
            })
            .count() as u32
    }

    pub fn shell_cells(
        &self,
        controller: BlockPosition,
        facing: HorizontalFacing,
    ) -> Option<[BlockPosition; N]> {
        let mut cells = [controller; N];
        for (cell, &offset) in cells.iter_mut().zip(&self.shell) {
            *cell = controller.checked_offset(facing.rotate(offset))?;
        }
        Some(cells)
    }

    pub(crate) fn detect(
        &self,
        placed: BlockPosition,
        controller_matches: impl Fn(BlockPosition) -> bool,
        shell_matches: impl Fn(BlockPosition) -> bool,
    ) -> Option<(BlockPosition, HorizontalFacing)> {
        for facing in HorizontalFacing::ALL {
            for offset in std::iter::once([0; 3]).chain(self.shell) {
                let Some(controller) = placed
                    .checked_offset(facing.rotate(offset).map(|axis| -axis))
                    .filter(|&at| controller_matches(at))
                else {
                    continue;
                };
                if self
                    .shell_cells(controller, facing)
                    .is_some_and(|cells| cells.into_iter().all(&shell_matches))
                {
                    return Some((controller, facing));
                }
            }
        }
        None
    }

    pub fn clicked_port(
        &self,
        controller: BlockPosition,
        facing: HorizontalFacing,
        hit: RayHit,
    ) -> Option<&MultiblockPort> {
        self.ports.iter().find(|port| {
            controller.checked_offset(facing.rotate(port.offset)) == Some(hit.block)
                && facing.rotate(port.face) == hit.face
        })
    }

    pub(crate) fn ports_clear(
        &self,
        controller: BlockPosition,
        facing: HorizontalFacing,
        world: &World<DenseSection>,
    ) -> bool {
        self.ports
            .iter()
            .filter(|port| port.requires_air)
            .all(|port| {
                controller
                    .checked_offset(facing.rotate(port.offset))
                    .and_then(|at| at.checked_offset(facing.rotate(port.face)))
                    .and_then(|at| world.block(at))
                    == Some(AIR)
            })
    }
}
