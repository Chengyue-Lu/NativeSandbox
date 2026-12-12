use crate::{BlockPosition, BlockState, content::*};

pub(crate) const MAX_TRUNK_HEIGHT: u16 = 8;

#[derive(Clone, Copy)]
pub(crate) struct Tree {
    pub sapling: BlockState,
    pub leaves: BlockState,
    pub item: Item,
    pub log: BlockState,
    height: i32,
    crown: [i32; 4],
    fruit_sites: bool,
}

pub(crate) const OAK: Tree = Tree {
    sapling: OAK_SAPLING,
    leaves: LEAVES,
    item: Item::OakSapling,
    log: LOG,
    height: 4,
    crown: [1, 2, 3, 3],
    fruit_sites: false,
};
pub(crate) const BIRCH: Tree = Tree {
    sapling: BIRCH_SAPLING,
    leaves: BIRCH_LEAVES,
    item: Item::BirchSapling,
    log: BIRCH_LOG,
    height: 6,
    crown: [1, 2, 3, 2],
    fruit_sites: false,
};
pub(crate) const SPRUCE: Tree = Tree {
    sapling: SPRUCE_SAPLING,
    leaves: SPRUCE_LEAVES,
    item: Item::SpruceSapling,
    log: SPRUCE_LOG,
    height: 6,
    crown: [0, 1, 2, 3],
    ..OAK
};
pub(crate) const POPLAR: Tree = Tree {
    sapling: POPLAR_SAPLING,
    leaves: POPLAR_LEAVES,
    item: Item::PoplarSapling,
    log: POPLAR_LOG,
    height: 6,
    crown: [0, 1, 2, 1],
    ..OAK
};
pub(crate) const APPLE: Tree = Tree {
    sapling: APPLE_SAPLING,
    leaves: APPLE_LEAVES,
    item: Item::AppleSapling,
    height: 3,
    crown: [1, 3, 3, 1],
    ..OAK
};
pub(crate) const ACACIA: Tree = Tree {
    sapling: ACACIA_SAPLING,
    leaves: ACACIA_LEAVES,
    item: Item::AcaciaSapling,
    log: ACACIA_LOG,
    height: 3,
    crown: [3, 4, 2, 0],
    ..OAK
};

pub(crate) fn tree_for(state: BlockState) -> Option<Tree> {
    let trees = [OAK, BIRCH, SPRUCE, POPLAR, APPLE, ACACIA];
    trees.into_iter().find(|tree| {
        state == tree.sapling
            || state == tree.leaves
            || tree.leaves == APPLE_LEAVES && state == APPLE_FRUIT_SITE
            || tree.leaves == POPLAR_LEAVES
                && matches!(state, POPLAR_ORANGE_LEAVES | POPLAR_RED_LEAVES)
    })
}

impl Tree {
    pub(crate) fn canopy_variant(mut self, roll: u64) -> Self {
        self.fruit_sites = self.leaves == APPLE_LEAVES;
        if self.leaves == POPLAR_LEAVES {
            self.leaves =
                [POPLAR_LEAVES, POPLAR_ORANGE_LEAVES, POPLAR_RED_LEAVES][(roll % 3) as usize];
        }
        self
    }

    pub(crate) fn leaf_offsets(self) -> impl Iterator<Item = [i32; 3]> {
        self.crown
            .into_iter()
            .enumerate()
            .flat_map(|(layer, radius)| {
                (-2_i32..=2).flat_map(move |x| {
                    (-2_i32..=2).filter_map(move |z| {
                        let distance = x.abs() + z.abs();
                        (distance <= radius && (distance != 0 || layer == 0)).then_some([
                            x,
                            -(layer as i32),
                            z,
                        ])
                    })
                })
            })
    }

    pub(crate) fn cells(
        self,
        root: BlockPosition,
        roll: u64,
        mut put: impl FnMut(BlockPosition, BlockState),
    ) {
        let height = self.height + (roll % 3) as i32;
        if let Some(top) = root.checked_offset([0, height, 0]) {
            let fruit_layer = 2 - height;
            let fruit_span = if height <= 4 { 2 } else { 1 };
            for offset in self.leaf_offsets() {
                let fruit_column =
                    self.fruit_sites && offset[0].abs() == fruit_span && offset[2] == 0;
                if fruit_column && offset[1] < fruit_layer {
                    continue;
                }
                if let Some(position) = top.checked_offset(offset) {
                    let leaves = if fruit_column && offset[1] == fruit_layer {
                        APPLE_FRUIT_SITE
                    } else {
                        self.leaves
                    };
                    put(position, leaves);
                }
            }
        }
        for dy in 0..height {
            if let Some(pos) = root.checked_offset([0, dy, 0]) {
                put(pos, self.log);
            }
        }
    }
}
