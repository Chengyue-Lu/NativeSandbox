use crate::{
    AIR, BlockEdit, BlockPosition, BlockState, DenseSection, HorizontalFacing, MultiblockBlueprint,
    World,
    content::{
        Item, SHELTER_POST, SHELTER_ROOF, SHELTER_ROOF_LAST, WORKSHOP_SHELTER_LAST,
        WORKSHOP_SHELTER_POST, WORKSHOP_SHELTER_ROOF, is_solid, replaceable_vegetation,
        vertical_bounds,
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
            WORKSHOP_SHELTER_POST..=WORKSHOP_SHELTER_LAST => Some(WORKSHOP),
            _ => None,
        }
    }

    const fn for_item(item: Item) -> Option<Self> {
        match item {
            Item::FoldingShelter => Some(PORTABLE),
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

pub fn boxes(state: BlockState) -> impl Iterator<Item = [[f32; 3]; 2]> {
    let body = if is_post(state) {
        POST_BOUNDS
    } else {
        ROOF_BOUNDS
    };
    [
        is_part(state).then_some(body),
        roof_corner(state).then_some(POST_CAP),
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
    /// The support is the near edge cell immediately to the right of the center line.
    pub(crate) fn from_placement(
        base: BlockPosition,
        facing: HorizontalFacing,
        item: Item,
    ) -> Option<Self> {
        let layout = Layout::for_item(item)?;
        let a = facing.rotate([1 - layout.side / 2, 0, 0]);
        let b = facing.rotate([layout.side / 2, 0, layout.side - 1]);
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

const WORKSHOP_PARTS: usize = (WORKSHOP_SHELTER_LAST - WORKSHOP_SHELTER_POST) as usize;
const fn workshop_parts() -> (
    [[i32; 3]; WORKSHOP_PARTS],
    [([i32; 3], BlockState); WORKSHOP_PARTS],
) {
    let mut positions = [[0; 3]; WORKSHOP_PARTS];
    let mut states = [([0; 3], AIR); WORKSHOP_PARTS];
    let mut index = 0;
    while index < WORKSHOP_PARTS {
        let state = WORKSHOP_SHELTER_POST + index as BlockState + 1;
        let at = WORKSHOP.offset(state);
        positions[index] = at;
        states[index] = (at, state);
        index += 1;
    }
    (positions, states)
}
const PARTS: (
    [[i32; 3]; WORKSHOP_PARTS],
    [([i32; 3], BlockState); WORKSHOP_PARTS],
) = workshop_parts();

pub(crate) fn guide(entries: &mut Vec<Entry>) {
    let mut entry = Entry::from_rule(
        Method::Processing,
        "架设高作业棚",
        "shelter.rs",
        vec![Part::one(Role::Station, Item::WorkshopShelter, 1)],
    );
    entry.structure = Some(MultiblockBlueprint {
        id: "sandbox:workshop_shelter",
        controller_block: WORKSHOP_SHELTER_POST,
        controller_item: Item::WorkshopShelter,
        shell_block: WORKSHOP_SHELTER_ROOF,
        shell: &PARTS.0,
        overrides: &PARTS.1,
        ports: &[],
    });
    entry.note = "找 6×6、外高 4 格的净空，先对齐四角的实心地面，再对前沿中部的地面右键铺开。用斧头拆下时整件回收。";
    entries.push(entry);
}
