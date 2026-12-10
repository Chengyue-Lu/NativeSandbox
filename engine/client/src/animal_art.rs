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
