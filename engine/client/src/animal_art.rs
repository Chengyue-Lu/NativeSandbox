#[derive(Clone, Copy)]
pub(crate) struct SkinPart {
    pub texture: &'static str,
    pub origin: [usize; 2],
    pub size: [usize; 3],
    pub sideways: bool,
}

macro_rules! animal_parts {
    ($($name:ident => ($texture:literal, $u:literal, $v:literal, $w:literal, $h:literal, $d:literal, $sideways:literal),)+) => {
        #[derive(Clone, Copy)]
        pub(crate) enum AnimalPart { $($name,)+ }

        const PARTS: &[AnimalPart] = &[$(AnimalPart::$name,)+];

        pub(crate) const SKIN_PARTS: &[SkinPart] = &[$(SkinPart {
            texture: concat!("assets/minecraft/textures/entity/", $texture, ".png"),
            origin: [$u, $v],
            size: [$w, $h, $d],
            sideways: $sideways,
        },)+];
    };
}

animal_parts! {
    CowBody => ("cow/cow_temperate", 18, 4, 12, 18, 10, true),
    CowHead => ("cow/cow_temperate", 0, 0, 8, 8, 6, false),
    CowNose => ("cow/cow_temperate", 1, 33, 6, 3, 1, false),
    CowHorn => ("cow/cow_temperate", 22, 0, 1, 3, 1, false),
    CowLeg => ("cow/cow_temperate", 0, 16, 4, 12, 4, false),
    CalfBody => ("cow/cow_temperate_baby", 0, 0, 8, 6, 12, false),
    CalfHead => ("cow/cow_temperate_baby", 0, 18, 6, 6, 5, false),
    CalfNose => ("cow/cow_temperate_baby", 12, 29, 4, 3, 1, false),
    CalfHorn => ("cow/cow_temperate_baby", 8, 29, 1, 2, 1, false),
    CalfLeg => ("cow/cow_temperate_baby", 22, 18, 3, 6, 3, false),
    SheepBody => ("sheep/sheep", 28, 8, 8, 16, 6, true),
    SheepWool => ("sheep/sheep_wool", 28, 8, 8, 16, 6, true),
    SheepHead => ("sheep/sheep", 0, 0, 6, 6, 8, false),
    SheepLeg => ("sheep/sheep", 0, 16, 4, 12, 4, false),
    LambBody => ("sheep/sheep_baby", 0, 10, 6, 4, 9, false),
    LambWool => ("sheep/sheep_wool_baby", 0, 10, 6, 4, 9, false),
    LambHead => ("sheep/sheep_baby", 0, 0, 5, 5, 5, false),
    LambLeg => ("sheep/sheep_baby", 0, 23, 2, 5, 2, false),
    PigBody => ("pig/pig_temperate", 28, 8, 10, 16, 8, true),
    PigHead => ("pig/pig_temperate", 0, 0, 8, 8, 8, false),
    PigNose => ("pig/pig_temperate", 16, 16, 4, 3, 1, false),
    PigLeg => ("pig/pig_temperate", 0, 16, 4, 6, 4, false),
    PigletBody => ("pig/pig_temperate_baby", 0, 0, 7, 6, 9, false),
    PigletHead => ("pig/pig_temperate_baby", 0, 15, 7, 6, 6, false),
    PigletNose => ("pig/pig_temperate_baby", 6, 27, 3, 2, 1, false),
    PigletLeg => ("pig/pig_temperate_baby", 0, 0, 2, 2, 2, false),
    ChickenBody => ("chicken/chicken_temperate", 0, 9, 6, 8, 6, true),
    ChickenHead => ("chicken/chicken_temperate", 0, 0, 4, 6, 3, false),
    ChickenBill => ("chicken/chicken_temperate", 14, 0, 4, 2, 2, false),
    ChickenWattle => ("chicken/chicken_temperate", 14, 4, 2, 2, 2, false),
    ChickenWing => ("chicken/chicken_temperate", 24, 13, 1, 4, 6, false),
    ChickenLeg => ("chicken/chicken_temperate", 36, 3, 1, 5, 0, false),
    ChickenFoot => ("chicken/chicken_temperate", 32, 0, 3, 3, 0, false),
    ChickBody => ("chicken/chicken_temperate_baby", 0, 0, 4, 4, 4, false),
    ChickBill => ("chicken/chicken_temperate_baby", 10, 8, 2, 1, 1, false),
    ChickLeg => ("chicken/chicken_temperate_baby", 2, 2, 1, 2, 0, false),
    ChickFoot => ("chicken/chicken_temperate_baby", 0, 1, 1, 1, 0, false),
    FishBody => ("fish/salmon", 0, 0, 3, 5, 8, false),
    FishBack => ("fish/salmon", 0, 13, 3, 5, 8, false),
    FishHead => ("fish/salmon", 22, 0, 2, 4, 3, false),
    FishTail => ("fish/salmon", 20, 10, 0, 5, 6, false),
    FishFin => ("fish/salmon", 2, 1, 0, 2, 3, false),
}

pub(crate) fn minimap_portrait(kind: engine_core::AnimalKind) -> &'static [(AnimalPart, [f32; 4])] {
    use AnimalPart::*;
    use engine_core::AnimalKind::*;
    // Front faces of the same head parts and textures used by the world model.
    match kind {
        Cow => &[
            (CowHorn, [-4.0, -4.5, 1.5, 2.0]),
            (CowHorn, [2.5, -4.5, 1.5, 2.0]),
            (CowHead, [-3.5, -3.5, 7.0, 7.0]),
            (CowNose, [-2.5, 0.5, 5.0, 2.0]),
        ],
        Sheep => &[(SheepHead, [-3.0, -3.0, 6.0, 6.0])],
        Pig => &[
            (PigHead, [-3.5, -3.5, 7.0, 7.0]),
            (PigNose, [-2.5, 0.5, 5.0, 2.5]),
        ],
        Chicken => &[
            (ChickenHead, [-2.0, -4.0, 4.0, 6.0]),
            (ChickenWattle, [-1.0, 1.0, 2.0, 1.0]),
            (ChickenBill, [-2.0, -1.0, 4.0, 2.0]),
        ],
        Fish => &[],
    }
}

pub(crate) fn rectangles(part: SkinPart) -> [[usize; 4]; 6] {
    // Source net order follows up, down, east, north, west, south.
    // The native rig faces +X; the original sheets face -Z.
    let [u, v] = part.origin;
    let [w, h, d] = part.size;
    if d == 0 {
        return [[u, v, w, h]; 6];
    }
    let west = [u, v + d, d, h];
    let front = [u + d, v + d, w, h];
    let east = [u + d + w, v + d, d, h];
    let rear = [u + d + d + w, v + d, w, h];
    let top = [u + d, v, w, d];
    let bottom = [u + d + w, v, w, d];
    if part.sideways {
        [rear, front, east, top, west, bottom]
    } else {
        [top, bottom, east, front, west, rear]
    }
}

#[derive(Clone, Copy)]
enum Sheet {
    Cow,
    Sheep,
    Pig,
    Chicken,
    Fish,
}

impl AnimalPart {
    // Each source sheet uses row-major 16-pixel tiles. Box faces use up,
    // down, +Z, +X, -Z, -X, matching the entity mesh.
    fn fallback_faces(self) -> (Sheet, [usize; 6]) {
        use AnimalPart::*;
        match self {
            CowBody | CalfBody => (Sheet::Cow, [0, 8, 1, 8, 1, 1]),
            CowHead => (Sheet::Cow, [3, 3, 3, 2, 3, 8]),
            CalfHead => (Sheet::Cow, [3, 3, 3, 7, 3, 8]),
            CowNose | CalfNose => (Sheet::Cow, [9, 9, 9, 4, 9, 9]),
            CowLeg | CalfLeg => (Sheet::Cow, [8, 5, 5, 5, 5, 5]),
            CowHorn | CalfHorn => (Sheet::Cow, [6; 6]),
            SheepBody | LambBody => (Sheet::Sheep, [1; 6]),
            SheepWool | LambWool => (Sheet::Sheep, [0; 6]),
            SheepHead => (Sheet::Sheep, [0, 5, 5, 2, 5, 5]),
            LambHead => (Sheet::Sheep, [0, 5, 5, 3, 5, 5]),
            SheepLeg | LambLeg => (Sheet::Sheep, [4; 6]),
            PigBody => (Sheet::Pig, [1, 0, 0, 0, 0, 1]),
            PigletBody => (Sheet::Pig, [6; 6]),
            PigHead => (Sheet::Pig, [0, 0, 0, 2, 0, 0]),
            PigletHead => (Sheet::Pig, [6, 6, 6, 5, 6, 6]),
            PigNose | PigletNose => (Sheet::Pig, [6, 6, 6, 3, 6, 6]),
            PigLeg | PigletLeg => (Sheet::Pig, [4; 6]),
            ChickenBody => (Sheet::Chicken, [0; 6]),
            ChickenHead => (Sheet::Chicken, [0, 0, 2, 1, 2, 0]),
            ChickenBill | ChickBill => (Sheet::Chicken, [4; 6]),
            ChickenWattle => (Sheet::Chicken, [5; 6]),
            ChickenWing => (Sheet::Chicken, [3; 6]),
            ChickenLeg | ChickenFoot | ChickLeg | ChickFoot => (Sheet::Chicken, [6; 6]),
            ChickBody => (Sheet::Chicken, [9, 9, 8, 7, 8, 9]),
            FishBody | FishBack => (Sheet::Fish, [0, 5, 1, 1, 1, 1]),
            FishHead => (Sheet::Fish, [0, 5, 3, 2, 3, 1]),
            FishTail | FishFin => (Sheet::Fish, [4; 6]),
        }
    }
}

pub(crate) fn project_skin(texture: &str) -> Option<&'static [u8]> {
    match texture {
        "assets/minecraft/textures/entity/sheep/sheep_wool.png" => {
            Some(visual_bytes!("textures/wildlife/sheep_wool.png"))
        }
        "assets/minecraft/textures/entity/sheep/sheep_wool_baby.png" => {
            Some(visual_bytes!("textures/wildlife/sheep_wool_baby.png"))
        }
        _ => None,
    }
}

pub(crate) fn fallback_tiles() -> &'static [u8] {
    use std::sync::OnceLock;

    const SHEET_EDGE: usize = 64;
    const EDGE: usize = crate::materials::TILE_EDGE as usize;
    const TILES_PER_ROW: usize = SHEET_EDGE / EDGE;
    const SHEETS: [&[u8]; 5] = [
        visual_bytes!("textures/wildlife/cow.png"),
        visual_bytes!("textures/wildlife/sheep.png"),
        visual_bytes!("textures/wildlife/pig.png"),
        visual_bytes!("textures/wildlife/chicken.png"),
        visual_bytes!("textures/wildlife/fish.png"),
    ];
    static TILES: OnceLock<Vec<u8>> = OnceLock::new();
    TILES.get_or_init(|| {
        let sheets = SHEETS.map(|png| {
            crate::resource_pack::decode_png(png, |width, height| {
                if [width as usize, height as usize] == [SHEET_EDGE; 2] {
                    Ok(())
                } else {
                    Err("wildlife sheet must be 64 × 64 pixels")
                }
            })
            .expect("bundled wildlife sheet is valid")
        });
        let mut pixels = Vec::with_capacity(PARTS.len() * 6 * crate::materials::TILE_BYTES);
        for part in PARTS {
            let (sheet, faces) = part.fallback_faces();
            let source = &sheets[sheet as usize].pixels;
            for tile in faces {
                let left = (tile % TILES_PER_ROW) * EDGE;
                let top = (tile / TILES_PER_ROW) * EDGE;
                for row in top..top + EDGE {
                    let start = row * SHEET_EDGE + left;
                    pixels.extend(source[start..start + EDGE].iter().flatten().copied());
                }
            }
        }
        crate::resource_pack::bake_project_animals(&mut pixels);
        pixels
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::{ANIMAL_TILES, TILE_BYTES, animal_tile, default_pixels};

    #[test]
    fn default_atlas_contains_every_wildlife_part_and_distinguishes_sheared_wool() {
        let pixels = default_pixels();
        let start = ANIMAL_TILES as usize * TILE_BYTES;
        let end = start + SKIN_PARTS.len() * 6 * TILE_BYTES;
        assert_eq!(&pixels[start..end], fallback_tiles());
        for tile in pixels[start..end].chunks_exact(TILE_BYTES) {
            assert!(tile.chunks_exact(4).all(|pixel| pixel[3] == 255));
            assert!(tile.chunks_exact(4).any(|pixel| pixel != &tile[..4]));
        }
        let face = |part| {
            let start = animal_tile(part) as usize * TILE_BYTES;
            &pixels[start..start + TILE_BYTES]
        };
        assert_ne!(face(AnimalPart::SheepBody), face(AnimalPart::SheepWool));
        assert_ne!(face(AnimalPart::LambBody), face(AnimalPart::LambWool));
    }
}
