use crate::{
    BlockEdit, BlockPosition, BlockState, DenseSection, Player, SECTION_EDGE, SectionPosition,
    SectionStorage, World, WorldBounds,
    content::{COAL_ORE, DIRT, FOUNDATION, GRASS, IRON_ORE, LEAVES, LOG, SAND, STONE, WILD_GRASS},
};

pub(crate) mod geology;
pub(crate) mod vegetation;

pub(crate) fn generate(seed: u64) -> (World<DenseSection>, Player) {
    let sections =
        (-2..2).flat_map(|x| (-2..2).map(move |z| SectionPosition::new([x, 0, z]).unwrap()));
    let mut world = World::new(sections);
    let mut edits = Vec::new();
    let mut put = |x, y, z, state| {
        edits.push(BlockEdit {
            position: BlockPosition([x, y, z]),
            state,
        })
    };
    for x in -32..32 {
        for z in -32..32 {
            ground_column(seed, x, z, &mut put);
        }
    }

    for x in (-27_i32..=27).step_by(5) {
        for z in (-27..=27).step_by(5) {
            if has_tree(seed, x, z) {
                tree(seed, x, z, &mut put);
            }
        }
    }
    starter_features(seed, &mut put);
    world
        .apply(&edits)
        .expect("terrain generator stays within its declared bounds");
    (world, spawn(seed))
}

pub(crate) fn stream_bounds() -> WorldBounds {
    WorldBounds::new(
        BlockPosition([-2048, 0, -2048]),
        BlockPosition([2047, 31, 2047]),
    )
    .unwrap()
}

pub(crate) fn legacy_stream_bounds() -> WorldBounds {
    WorldBounds::new(
        BlockPosition([-256, 0, -256]),
        BlockPosition([255, 31, 255]),
    )
    .unwrap()
}

pub(crate) fn stream_section(
    seed: u64,
    position: SectionPosition,
    sparse_trees: bool,
    bounds: WorldBounds,
) -> DenseSection {
    let [x0, y0, z0] = position.origin().0;
    let mut section = DenseSection::default();
    if y0 != 0 {
        return section;
    }
    let mut put = |x, y, z, state| {
        let (target, index) = BlockPosition([x, y, z]).split();
        if target == position {
            section.set(index, state);
        }
    };
    let x_end = x0 + SECTION_EDGE;
    let z_end = z0 + SECTION_EDGE;
    for x in x0..x_end {
        for z in z0..z_end {
            ground_column(seed, x, z, &mut put);
        }
    }
    // Sample tree anchors beyond the section so canopy placement is order-independent.
    for x in (x0 - 2..x_end + 2).filter(|x| x.rem_euclid(5) == 3) {
        for z in (z0 - 2..z_end + 2).filter(|z| z.rem_euclid(5) == 3) {
            if bounds.contains(BlockPosition([x, 0, z]))
                && has_tree(seed, x, z)
                && (!sparse_trees || allows_sparse_tree(seed, x, z))
            {
                tree(seed, x, z, &mut put);
            }
        }
    }
    if (-16..=0).contains(&x0) && (-16..=0).contains(&z0) {
        starter_features(seed, &mut put);
    }
    section
}

fn allows_sparse_tree(seed: u64, x: i32, z: i32) -> bool {
    // Preserve canopies spanning sections when adjacent sections use different profiles.
    let internal = |axis: i32| (2..SECTION_EDGE - 2).contains(&axis.rem_euclid(SECTION_EDGE));
    !internal(x) || !internal(z) || hash(seed.wrapping_add(1), x, z).is_multiple_of(3)
}

pub(crate) fn spawn(seed: u64) -> Player {
    Player {
        feet: [-0.5, (surface(seed, -1, 8) + 1) as f32, 8.5],
        yaw: 0.0,
        pitch: -0.11,
        vertical_speed: 0.0,
        horizontal_motion: [0.0; 2],
        ice_inertia: false,
        jump_cooldown: 0,
        crouched: false,
        swimming: false,
    }
}

fn ground_column(seed: u64, x: i32, z: i32, put: &mut impl FnMut(i32, i32, i32, BlockState)) {
    let height = surface(seed, x, z);
    let in_creek = creek(x, z);
    for y in 0..=height {
        let rock = hash(seed.wrapping_add(y as u64), x, z) % 59;
        let state = match y {
            0 => FOUNDATION,
            y if y == height && in_creek => SAND,
            y if y == height => GRASS,
            y if y >= height - 1 => DIRT,
            _ if rock == 0 => IRON_ORE,
            _ if rock <= 3 => COAL_ORE,
            _ => STONE,
        };
        put(x, y, z, state);
    }
    if !in_creek && hash(seed, x, z).is_multiple_of(13) {
        put(x, height + 1, z, WILD_GRASS);
    }
}

fn has_tree(seed: u64, x: i32, z: i32) -> bool {
    x.abs() > 10 && !creek(x, z) && !hash(seed, x, z).is_multiple_of(4)
}

fn starter_features(seed: u64, put: &mut impl FnMut(i32, i32, i32, BlockState)) {
    for (x, z) in [(-6, 1), (6, -2), (6, 12)] {
        tree(seed, x, z, put);
    }
    // Surface exposures near the start keep the prototype's short route repeatable.
    for (x, z, block) in [
        (-3, 2, STONE),
        (4, 2, COAL_ORE),
        (3, -2, IRON_ORE),
        (-6, -5, STONE),
    ] {
        for dx in -1..=1 {
            for dz in -1..=1 {
                let y = surface(seed, x + dx, z + dz) + 1;
                put(x + dx, y, z + dz, block);
                if dx == 0 {
                    put(x + dx, y + 1, z + dz, block);
                }
            }
        }
    }
    for (x, z) in [(-2, 5), (1, 5), (2, 6), (2, 8), (4, 7)] {
        put(x, surface(seed, x, z) + 1, z, WILD_GRASS);
    }
}

fn tree(seed: u64, x: i32, z: i32, put: &mut impl FnMut(i32, i32, i32, BlockState)) {
    tree_at(x, surface(seed, x, z) + 1, z, put);
}

fn tree_at(x: i32, base: i32, z: i32, put: &mut impl FnMut(i32, i32, i32, BlockState)) {
    let top = base + 4;
    for y in (top - 1)..=top {
        for dx in -2_i32..=2 {
            for dz in -2_i32..=2 {
                if dx.abs() + dz.abs() <= 3 {
                    put(x + dx, y, z + dz, LEAVES);
                }
            }
        }
    }
    put(x, top + 1, z, LEAVES);
    for y in base..=top {
        put(x, y, z, LOG);
    }
}

fn creek(x: i32, z: i32) -> bool {
    (x + 12 + z.div_euclid(6)).abs() <= 2
}

fn surface(seed: u64, x: i32, z: i32) -> i32 {
    if creek(x, z) {
        return 2;
    }
    if (-8..=8).contains(&x) && (-6..=12).contains(&z) {
        return 4;
    }
    let scale = 12;
    let (gx, gz) = (x.div_euclid(scale), z.div_euclid(scale));
    let (fx, fz) = (x.rem_euclid(scale), z.rem_euclid(scale));
    let sample = |x, z| (hash(seed, x, z) % 5) as i32;
    let near = sample(gx, gz) * (scale - fx) + sample(gx + 1, gz) * fx;
    let far = sample(gx, gz + 1) * (scale - fx) + sample(gx + 1, gz + 1) * fx;
    3 + (near * (scale - fz) + far * fz) / (scale * scale)
}

pub(crate) fn hash(seed: u64, x: i32, z: i32) -> u64 {
    let mut n = seed
        ^ (x as u64).wrapping_mul(0x9e3779b97f4a7c15)
        ^ (z as u64).wrapping_mul(0xbf58476d1ce4e5b9);
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
    n ^ (n >> 31)
}
