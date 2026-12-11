use crate::{
    AIR, BlockEdit, BlockPosition, BlockState, DenseSection, HorizontalFacing, World,
    content::{
        SHELTER_POST, SHELTER_ROOF, SHELTER_ROOF_LAST, is_solid, replaceable_vegetation,
        vertical_bounds,
    },
};

const CORNERS: [[i32; 2]; 4] = [[0, 0], [3, 0], [0, 3], [3, 3]];
pub const POST_BOUNDS: [[f32; 3]; 2] = [[0.375, 0.0, 0.375], [0.625, 1.0, 0.625]];
pub const ROOF_BOUNDS: [[f32; 3]; 2] = [[0.0, 0.75, 0.0], [1.0, 1.0, 1.0]];
const POST_CAP: [[f32; 3]; 2] = [POST_BOUNDS[0], [0.625, 0.75, 0.625]];

pub const fn is_post(state: BlockState) -> bool {
    state >= SHELTER_POST && state < SHELTER_ROOF
}

pub const fn is_part(state: BlockState) -> bool {
    state >= SHELTER_POST && state <= SHELTER_ROOF_LAST
}

const fn offset_for(state: BlockState) -> [i32; 3] {
    if is_post(state) {
        let part = (state - SHELTER_POST) as usize;
        let [x, z] = CORNERS[part % 4];
        [x, (part / 4) as i32, z]
    } else {
        let part = (state - SHELTER_ROOF) as i32;
        [part % 4, 2, part / 4]
    }
}

pub fn roof_corner(state: BlockState) -> bool {
    if !is_part(state) || is_post(state) {
        return false;
    }
    let [x, _, z] = offset_for(state);
    CORNERS.contains(&[x, z])
}

pub fn boxes(state: BlockState) -> impl Iterator<Item = [[f32; 3]; 2]> {
    let body = if is_post(state) {
        POST_BOUNDS
    } else {
        ROOF_BOUNDS
    };
    [
        is_part(state).then_some(body),
        roof_corner(state).then_some(POST_CAP),
    ]
    .into_iter()
    .flatten()
}

#[derive(Clone, Copy)]
pub(crate) struct Shelter(BlockPosition);

impl Shelter {
    /// The clicked support identifies one of the two middle cells of the near edge.
    pub(crate) fn from_placement(base: BlockPosition, facing: HorizontalFacing) -> Option<Self> {
        let a = facing.rotate([-1, 0, 0]);
        let b = facing.rotate([2, 0, 3]);
        Some(Self(base.checked_offset(std::array::from_fn(|axis| {
            a[axis].min(b[axis])
        }))?))
    }

    pub(crate) fn from_part(at: BlockPosition, state: BlockState) -> Option<Self> {
        if !is_part(state) {
            return None;
        }
        Some(Self(
            at.checked_offset(offset_for(state).map(|axis| -axis))?,
        ))
    }

    pub(crate) fn standing_on(world: &World<DenseSection>, at: BlockPosition) -> Option<Self> {
        let above = at.checked_offset([0, 1, 0])?;
        let state = world.block(above)?;
        if !(SHELTER_POST..SHELTER_POST + 4).contains(&state) {
            return None;
        }
        Self::from_part(above, state)
    }

    fn edits(self) -> Option<Vec<BlockEdit>> {
        (SHELTER_POST..=SHELTER_ROOF_LAST)
            .map(|state| {
                Some(BlockEdit {
                    position: self.0.checked_offset(offset_for(state))?,
                    state,
                })
            })
            .collect()
    }

    pub(crate) fn placement(
        self,
        world: &World<DenseSection>,
        mut occupied: impl FnMut(BlockPosition, BlockState) -> bool,
    ) -> Result<Vec<BlockEdit>, &'static str> {
        let supported = |[x, z]: [i32; 2]| {
            self.0
                .checked_offset([x, -1, z])
                .and_then(|pos| world.block(pos))
                .is_some_and(|state| {
                    is_solid(state) && !is_part(state) && vertical_bounds(state)[1] == 1.0
                })
        };
        if !CORNERS.into_iter().all(supported) {
            return Err("木棚四角需要同高的实心地面");
        }
        let edits = self.edits().ok_or("木棚超出建造范围")?;
        if edits.iter().any(|&edit| {
            !world
                .block(edit.position)
                .is_some_and(|state| state == AIR || replaceable_vegetation(state))
                || !world.accepts_terrain_edit(edit)
                || occupied(edit.position, edit.state)
        }) {
            return Err("木棚柱或顶盖的位置被占用");
        }
        Ok(edits)
    }

    pub(crate) fn removal(
        self,
        world: &World<DenseSection>,
    ) -> Result<Vec<BlockEdit>, &'static str> {
        let mut edits = self.edits().ok_or("木棚超出建造范围")?;
        if edits
            .iter()
            .any(|edit| world.block(edit.position).is_none())
        {
            return Err("等木棚所在区域加载后再收起");
        }
        edits.retain(|edit| world.block(edit.position) == Some(edit.state));
        for edit in &mut edits {
            edit.state = AIR;
        }
        Ok(edits)
    }
}
