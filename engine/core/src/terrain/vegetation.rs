use crate::{BlockPosition, BlockState, content::*};

pub(crate) const MAX_TRUNK_HEIGHT: u16 = 8;

#[derive(Clone, Copy)]
pub(crate) struct Tree {
    pub sapling: BlockState,
    pub leaves: BlockState,
    pub item: Item,
    log: BlockState,
    height: i32,
    crown: [i32; 4],
}

pub(crate) const OAK: Tree = Tree {
    sapling: OAK_SAPLING,
    leaves: LEAVES,
    item: Item::OakSapling,
    log: LOG,
    height: 4,
    crown: [1, 2, 3, 3],
};
pub(crate) const BIRCH: Tree = Tree {
    sapling: BIRCH_SAPLING,
    leaves: BIRCH_LEAVES,
    item: Item::BirchSapling,
    log: BIRCH_LOG,
    height: 6,
    crown: [1, 2, 3, 2],
};
pub(crate) const SPRUCE: Tree = Tree {
    sapling: SPRUCE_SAPLING,
    leaves: SPRUCE_LEAVES,
    item: Item::SpruceSapling,
    height: 6,
    crown: [0, 1, 2, 3],
    ..OAK
};
pub(crate) const POPLAR: Tree = Tree {
    sapling: POPLAR_SAPLING,
    leaves: POPLAR_LEAVES,
    item: Item::PoplarSapling,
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
    height: 3,
    crown: [3, 4, 2, 0],
    ..OAK
};

pub(crate) fn tree_for(state: BlockState) -> Option<Tree> {
    [OAK, BIRCH, SPRUCE, POPLAR, APPLE, ACACIA]
        .into_iter()
        .find(|tree| state == tree.sapling || state == tree.leaves)
}

impl Tree {
    pub(crate) fn cells(
        self,
        root: BlockPosition,
        roll: u64,
        mut put: impl FnMut(BlockPosition, BlockState),
    ) {
        let height = self.height + (roll % 3) as i32;
        for (layer, radius) in self.crown.into_iter().enumerate() {
            for x in -2_i32..=2 {
                for z in -2_i32..=2 {
                    let distance = x.abs() + z.abs();
                    if distance <= radius
                        && (distance != 0 || layer == 0)
                        && let Some(pos) = root.checked_offset([x, height - layer as i32, z])
                    {
                        put(pos, self.leaves);
                    }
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
