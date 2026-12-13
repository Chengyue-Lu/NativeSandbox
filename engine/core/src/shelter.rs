use crate::{
    AIR, BlockEdit, BlockPosition, BlockState, DenseSection, HorizontalFacing, World,
    content::{
        CORNER_SHELTER_LAST, CORNER_SHELTER_POST, CORNER_SHELTER_ROOF, Item, SHELTER_POST,
        SHELTER_ROOF, SHELTER_ROOF_LAST, WORKSHOP_SHELTER_LAST, WORKSHOP_SHELTER_POST,
        WORKSHOP_SHELTER_ROOF, is_solid, replaceable_vegetation, vertical_bounds,
    },
    guide::{Entry, Method, Part, Role},
};

pub const POST_BOUNDS: [[f32; 3]; 2] = [[0.375, 0.0, 0.375], [0.625, 1.0, 0.625]];
pub const ROOF_BOUNDS: [[f32; 3]; 2] = [[0.0, 0.75, 0.0], [1.0, 1.0, 1.0]];
const POST_CAP: [[f32; 3]; 2] = [POST_BOUNDS[0], [0.625, 0.75, 0.625]];
const BEAM_BOUNDS: [[f32; 3]; 2] = [[0.0, 0.0, 0.375], [1.0, 0.75, 0.625]];

#[derive(Clone, Copy)]
struct Layout {
    item: Item,
    post: BlockState,
    roof: BlockState,
    last: BlockState,
    side: i32,
    wall: i32,
}

const PORTABLE: Layout = Layout {
    item: Item::FoldingShelter,
    post: SHELTER_POST,
    roof: SHELTER_ROOF,
    last: SHELTER_ROOF_LAST,
    side: 4,
    wall: 2,
};

const CORNER: Layout = Layout {
    post: CORNER_SHELTER_POST,
    roof: CORNER_SHELTER_ROOF,
    last: CORNER_SHELTER_LAST,
    ..PORTABLE
};

const WORKSHOP: Layout = Layout {
    item: Item::WorkshopShelter,
    post: WORKSHOP_SHELTER_POST,
    roof: WORKSHOP_SHELTER_ROOF,
    last: WORKSHOP_SHELTER_LAST,
    side: 6,
    wall: 3,
};

impl Layout {
    const fn for_state(state: BlockState) -> Option<Self> {
        match state {
            SHELTER_POST..=SHELTER_ROOF_LAST => Some(PORTABLE),
            CORNER_SHELTER_POST..=CORNER_SHELTER_LAST => Some(CORNER),
            WORKSHOP_SHELTER_POST..=WORKSHOP_SHELTER_LAST => Some(WORKSHOP),
            _ => None,
        }
    }

    const fn for_item(item: Item) -> Option<Self> {
        match item {
            Item::FoldingShelter => Some(CORNER),
            Item::WorkshopShelter => Some(WORKSHOP),
            _ => None,
        }
    }

    const fn corners(self) -> [[i32; 2]; 4] {
        let last = self.side - 1;
        [[0, 0], [last, 0], [0, last], [last, last]]
    }

    const fn offset(self, state: BlockState) -> [i32; 3] {
        if state < self.roof {
            let index = (state - self.post) as usize;
            let [x, z] = self.corners()[index % 4];
            [x, (index / 4) as i32, z]
        } else {
            let index = (state - self.roof) as i32;
            [index % self.side, self.wall, index / self.side]
        }
    }
}

pub const fn is_post(state: BlockState) -> bool {
    match Layout::for_state(state) {
        Some(layout) => state < layout.roof,
        None => false,
    }
}

pub const fn is_part(state: BlockState) -> bool {
    Layout::for_state(state).is_some()
}

pub const fn item_for(state: BlockState) -> Option<Item> {
    match Layout::for_state(state) {
        Some(layout) => Some(layout.item),
        None => None,
    }
}

pub fn roof_corner(state: BlockState) -> bool {
    Layout::for_state(state).is_some_and(|layout| {
        let [x, _, z] = layout.offset(state);
        state >= layout.roof && layout.corners().contains(&[x, z])
    })
}

pub fn roof_beam(state: BlockState) -> bool {
    (WORKSHOP_SHELTER_ROOF..=WORKSHOP_SHELTER_LAST).contains(&state)
        && matches!(WORKSHOP.offset(state)[2], 1 | 4)
}

pub fn post_shift(state: BlockState) -> [f32; 2] {
    if (CORNER_SHELTER_POST..=CORNER_SHELTER_LAST).contains(&state) {
        let [x, _, z] = CORNER.offset(state);
        [x, z].map(|axis| if axis == 0 { -0.375 } else { 0.375 })
    } else {
        [0.0; 2]
    }
}

pub fn boxes(state: BlockState) -> impl Iterator<Item = [[f32; 3]; 2]> {
    let [dx, dz] = post_shift(state);
    let shift = |bounds: [[f32; 3]; 2]| bounds.map(|[x, y, z]| [x + dx, y, z + dz]);
    let body = if is_post(state) {
        shift(POST_BOUNDS)
    } else {
        ROOF_BOUNDS
    };
    [
        is_part(state).then_some(body),
        roof_corner(state).then(|| shift(POST_CAP)),
        roof_beam(state).then_some(BEAM_BOUNDS),
    ]
    .into_iter()
    .flatten()
}

#[derive(Clone, Copy)]
pub(crate) struct Shelter {
    origin: BlockPosition,
    layout: Layout,
}

impl Shelter {
    /// The portable shelter starts at the near-right corner.
    pub(crate) fn from_placement(
        base: BlockPosition,
        facing: HorizontalFacing,
        item: Item,
    ) -> Option<Self> {
        let layout = Layout::for_item(item)?;
        let (near, far) = if item == Item::FoldingShelter {
            ([0, 0, 0], [layout.side - 1, 0, layout.side - 1])
        } else {
            (
                [1 - layout.side / 2, 0, 0],
                [layout.side / 2, 0, layout.side - 1],
            )
        };
        let a = facing.rotate(near);
        let b = facing.rotate(far);
        let origin = base.checked_offset(std::array::from_fn(|axis| a[axis].min(b[axis])))?;
        Some(Self { origin, layout })
    }

    pub(crate) fn from_part(at: BlockPosition, state: BlockState) -> Option<Self> {
        let layout = Layout::for_state(state)?;
        let origin = at.checked_offset(layout.offset(state).map(|axis| -axis))?;
        Some(Self { origin, layout })
    }

    pub(crate) fn item(self) -> Item {
        self.layout.item
    }

    pub(crate) fn standing_on(world: &World<DenseSection>, at: BlockPosition) -> Option<Self> {
        let above = at.checked_offset([0, 1, 0])?;
        let state = world.block(above)?;
        let shelter = Self::from_part(above, state)?;
        (state < shelter.layout.post + 4).then_some(shelter)
    }

    fn edits(self) -> Option<Vec<BlockEdit>> {
        (self.layout.post..=self.layout.last)
            .map(|state| {
                Some(BlockEdit {
                    position: self.origin.checked_offset(self.layout.offset(state))?,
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
            self.origin
                .checked_offset([x, -1, z])
                .and_then(|pos| world.block(pos))
                .is_some_and(|state| {
                    is_solid(state) && !is_part(state) && vertical_bounds(state)[1] == 1.0
                })
        };
        if !self.layout.corners().into_iter().all(supported) {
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

#[cfg(test)]
#[test]
fn folding_shelter_uses_the_near_right_corner_and_posts_reach_the_outer_edges() {
    let anchor = BlockPosition([10, 2, 10]);
    for (facing, expected) in
        HorizontalFacing::ALL
            .into_iter()
            .zip([[10, 2, 10], [7, 2, 10], [7, 2, 7], [10, 2, 7]])
    {
        let shelter = Shelter::from_placement(anchor, facing, Item::FoldingShelter).unwrap();
        assert_eq!(shelter.origin, BlockPosition(expected));
        let edits = shelter.edits().unwrap();
        assert_eq!(edits.len(), 24);
        assert!(
            edits
                .iter()
                .any(|edit| edit.position == anchor && is_post(edit.state))
        );
    }

    for (post, roof, x, z) in [
        (0, 0, 0.0, 0.0),
        (1, 3, 0.75, 0.0),
        (2, 12, 0.0, 0.75),
        (3, 15, 0.75, 0.75),
    ] {
        let [[lo_x, _, lo_z], [hi_x, _, hi_z]] = boxes(CORNER_SHELTER_POST + post).next().unwrap();
        assert_eq!([lo_x, lo_z, hi_x, hi_z], [x, z, x + 0.25, z + 0.25]);
        let cap = boxes(CORNER_SHELTER_ROOF + roof).nth(1).unwrap();
        assert_eq!(cap, [[x, 0.0, z], [x + 0.25, 0.75, z + 0.25]]);
    }
    assert_eq!(boxes(SHELTER_POST).next(), Some(POST_BOUNDS));
}

pub(crate) fn guide(entries: &mut Vec<Entry>) {
    let mut portable = Entry::from_rule(
        Method::Processing,
        "展开折叠木棚",
        "shelter.rs",
        vec![Part::one(Role::Station, Item::FoldingShelter, 1)],
    );
    portable.note = "面朝要覆盖的地方，点近侧右角地面，棚从落点向前、向左各延伸三格。四角要有同高的实地，留出三格高的柱位和棚顶。空手对棚体使用可整件收起。";
    entries.push(portable);

    let mut entry = Entry::from_rule(
        Method::Processing,
        "架设高作业棚",
        "shelter.rs",
        vec![Part::one(Role::Station, Item::WorkshopShelter, 1)],
    );
    entry.note =
        "预留 6×6 地面和四格净高，四角需同高的实心支撑。右键前沿中部的地面铺开，用斧头整件拆回。";
    entries.push(entry);
}
