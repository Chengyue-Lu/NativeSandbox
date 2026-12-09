use block_mesh::{
    GreedyQuadsBuffer, MergeVoxel, RIGHT_HANDED_Y_UP_CONFIG, UnitQuadBuffer, UnorientedQuad, Voxel,
    VoxelVisibility, greedy_quads,
    ndshape::{ConstShape, ConstShape3u32},
    visible_block_faces,
};

use engine_core::{AIR, BlockState, SectionPosition, SectionStorage, World};

type HaloShape = ConstShape3u32<18, 18, 18>;
const FACES: [block_mesh::OrientedBlockFace; 6] = RIGHT_HANDED_Y_UP_CONFIG.faces;

#[derive(Clone, Copy)]
struct MeshVoxel(BlockState);

impl Voxel for MeshVoxel {
    fn get_visibility(&self) -> VoxelVisibility {
        if self.0 == AIR {
            VoxelVisibility::Empty
        } else {
            VoxelVisibility::Opaque
        }
    }
}

impl MergeVoxel for MeshVoxel {
    type MergeValue = BlockState;

    fn merge_value(&self) -> Self::MergeValue {
        self.0
    }
}

pub struct MeshInput(Vec<MeshVoxel>);

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct UnitFace {
    position: [u32; 3],
    direction: usize,
    material: BlockState,
}

#[derive(Default)]
pub struct MeshCounts {
    pub unit_faces: usize,
    pub greedy_quads: usize,
}

impl MeshInput {
    pub fn collect<S: SectionStorage>(world: &World<S>, section: SectionPosition) -> Self {
        let origin = section.origin();
        let voxels = (0..HaloShape::SIZE)
            .map(|index| {
                let offset = HaloShape::delinearize(index).map(|value| value as i32 - 1);
                let state = origin
                    .checked_offset(offset)
                    .and_then(|position| world.block(position))
                    .unwrap_or(AIR);
                MeshVoxel(state)
            })
            .collect();
        Self(voxels)
    }

    pub fn visible_faces(&self, output: &mut UnitQuadBuffer) {
        output.reset();
        visible_block_faces(&self.0, &HaloShape {}, [0; 3], [17; 3], &FACES, output);
    }

    pub fn greedy_mesh(&self, output: &mut GreedyQuadsBuffer) {
        greedy_quads(&self.0, &HaloShape {}, [0; 3], [17; 3], &FACES, output);
    }

    pub fn greedy_buffer(&self) -> GreedyQuadsBuffer {
        GreedyQuadsBuffer::new(self.0.len())
    }

    pub fn verify(&self) -> Result<MeshCounts, &'static str> {
        let expected = self.reference_faces();

        let mut unit = UnitQuadBuffer::new();
        self.visible_faces(&mut unit);
        let mut visible = Vec::new();
        for (direction, quads) in unit.groups.iter().enumerate() {
            for quad in quads {
                visible.push(self.face(quad.minimum, direction));
            }
        }
        visible.sort_unstable();
        if visible != expected {
            return Err("visible_block_faces differs from the six-neighbor reference");
        }

        let mut greedy = self.greedy_buffer();
        self.greedy_mesh(&mut greedy);
        let mut covered = Vec::new();
        for (direction, (face, quads)) in FACES.iter().zip(&greedy.quads.groups).enumerate() {
            let [origin, u_corner, v_corner, _] = face.quad_corners(&UnorientedQuad {
                minimum: [0; 3],
                width: 1,
                height: 1,
            });
            let u = (u_corner - origin)
                .to_array()
                .iter()
                .position(|delta| *delta == 1)
                .unwrap();
            let v = (v_corner - origin)
                .to_array()
                .iter()
                .position(|delta| *delta == 1)
                .unwrap();
            for quad in quads {
                // Keep the starting material so the comparison also catches a bad merge.
                let material = self.block_at(quad.minimum);
                for width in 0..quad.width {
                    for height in 0..quad.height {
                        let mut position = quad.minimum;
                        position[u] += width;
                        position[v] += height;
                        covered.push(UnitFace {
                            position,
                            direction,
                            material,
                        });
                    }
                }
            }
        }
        covered.sort_unstable();
        if covered != expected {
            return Err("greedy mesh differs from the reference face coverage or material");
        }

        Ok(MeshCounts {
            unit_faces: unit.num_quads(),
            greedy_quads: greedy.quads.num_quads(),
        })
    }

    fn block_at(&self, position: [u32; 3]) -> BlockState {
        self.0[HaloShape::linearize(position) as usize].0
    }

    fn face(&self, position: [u32; 3], direction: usize) -> UnitFace {
        UnitFace {
            position,
            direction,
            material: self.block_at(position),
        }
    }

    fn reference_faces(&self) -> Vec<UnitFace> {
        let mut visible = Vec::new();
        for x in 1..=16 {
            for y in 1..=16 {
                for z in 1..=16 {
                    let position = [x, y, z];
                    if self.block_at(position) == AIR {
                        continue;
                    }
                    for (direction, face) in FACES.iter().enumerate() {
                        let normal = face.signed_normal().to_array();
                        let neighbor = std::array::from_fn(|axis| {
                            (position[axis] as i32 + normal[axis]) as u32
                        });
                        if self.block_at(neighbor) == AIR {
                            visible.push(self.face(position, direction));
                        }
                    }
                }
            }
        }
        visible.sort_unstable();
        visible
    }
}
