//! Geometry seated on a kitchen fixture. The fixture owns the palette and rotation.
use super::{OnceLock, Vertex, block_model_geometry};
use crate::{block_model::BlockModel, visual_assets::KITCHEN_MODELS};
use engine_core::content::{Item, Stack};

type Baked = Vec<(Item, Vec<Vertex>)>;

fn bake(bytes: &[u8]) -> Vec<Vertex> {
    let model: BlockModel =
        serde_json::from_slice(bytes).expect("kitchen model checked by build.rs");
    assert!(model.is_drawable(), "invalid kitchen element");
    block_model_geometry(model)
}

fn mesh(item: Item) -> Option<&'static [Vertex]> {
    static CACHE: OnceLock<Baked> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            KITCHEN_MODELS
                .iter()
                .map(|&(id, model)| (id, bake(model)))
                .collect()
        })
        .iter()
        .find_map(|(id, vertices)| (*id == item).then_some(vertices.as_slice()))
}

use crate::visual_assets::KITCHEN_HALVES;
fn portion(item: Item, half: bool) -> Option<&'static [Vertex]> {
    static HALVES: OnceLock<Baked> = OnceLock::new();
    if !half {
        return mesh(item);
    }
    HALVES
        .get_or_init(|| {
            KITCHEN_HALVES
                .iter()
                .map(|&(item, bytes)| (item, bake(bytes)))
                .collect()
        })
        .iter()
        .find_map(|(id, vertices)| (*id == item).then_some(vertices.as_slice()))
        .or_else(|| mesh(item))
}
fn serving_layer(item: Item, normal: u32) -> u32 {
    if KITCHEN_HALVES.iter().any(|(id, _)| *id == item) {
        crate::materials::SERVING_PALETTE
    } else {
        normal
    }
}

pub(super) fn has_model(item: Item) -> bool {
    KITCHEN_MODELS.iter().any(|&(id, _)| id == item)
}

/// A carried fixture uses its own north-facing geometry, never the atlas as
/// a flat texture. Loose parts and food share the mounted stove / dining palette.
/// Return unseated geometry so the grip supplies the transform in either hand.
pub(crate) fn portable(
    item: Item,
    half: bool,
    layout: Option<[u8; 3]>,
) -> Option<(&'static [Vertex], u32)> {
    use engine_core::{HorizontalFacing, content::KITCHEN_TABLE, kitchen::Fixture};
    let table_layer = || crate::materials::face_layer(KITCHEN_TABLE, 0);
    if item == Item::KitchenTable {
        return Some((super::kitchen_model(false), table_layer()));
    }
    if let Some(state) = Fixture::item_state(item) {
        static FIXTURES: OnceLock<Baked> = OnceLock::new();
        let all = FIXTURES.get_or_init(|| {
            Fixture::ALL
                .iter()
                .copied()
                .filter_map(|fixture| {
                    let id = fixture.item();
                    let state = fixture.state(HorizontalFacing::North);
                    if Fixture::item_state(id) != Some(state) {
                        return None;
                    }
                    Some((id, bake(crate::visual_assets::world_model(state)?)))
                })
                .collect()
        });
        let (_, vertices) = all.iter().find(|(id, _)| *id == item)?;
        return Some((vertices, crate::materials::face_layer(state, 0)));
    }
    if !has_model(item) {
        return None;
    }
    let palette = Fixture::Grill.state(HorizontalFacing::North);
    let layer = crate::materials::face_layer(palette, 0);
    Some((
        serving_model(item, half, layout)?,
        serving_layer(item, layer),
    ))
}

macro_rules! asset {
    ($path:literal) => {
        bake(include_bytes!(concat!(
            env!("MC_PIXEL_ASSETS"),
            "/models/chef/redraw/",
            $path,
            ".json"
        )))
    };
}

fn seat(out: &mut Vec<Vertex>, model: &[Vertex], layer: u32, dx: f32, dy: f32) {
    out.extend(model.iter().map(|v| Vertex {
        position: [v.position[0] + dx, v.position[1] + dy, v.position[2]],
        layer,
        ..*v
    }));
}

// Every consumer resolves portions in the same order. A preserved layout
// changes the actual food geometry, including when picked up after a meal.
fn serving_model(item: Item, half: bool, layout: Option<[u8; 3]>) -> Option<&'static [Vertex]> {
    match (item, layout) {
        (Item::SushiPlatter, Some(zones)) => Some(sushi(half, zones)),
        (Item::FruitCake, layout) => Some(cake(half, layout)),
        _ => portion(item, half),
    }
}

fn layout_index(half: bool, zones: [u8; 3]) -> usize {
    zones
        .into_iter()
        .fold(usize::from(half), |key, z| key * 3 + usize::from(z.min(2)))
}

fn sushi(half: bool, zones: [u8; 3]) -> &'static [Vertex] {
    macro_rules! sushi_part {
        ($name:literal) => {
            bake(include_bytes!(concat!(
                env!("MC_PIXEL_ASSETS"),
                "/models/chef/serving_studies/sushi_platter/",
                $name,
                ".json"
            )))
        };
    }
    static TRAY: OnceLock<Vec<Vertex>> = OnceLock::new();
    static PAIRS: OnceLock<[[Vec<Vertex>; 3]; 2]> = OnceLock::new();
    static VARIANTS: [OnceLock<Vec<Vertex>>; 54] = [const { OnceLock::new() }; 54];
    VARIANTS[layout_index(half, zones)].get_or_init(|| {
        let layer = crate::materials::SERVING_PALETTE;
        let mut out = Vec::new();
        seat(
            &mut out,
            TRAY.get_or_init(|| sushi_part!("vessel")),
            layer,
            0.,
            0.,
        );
        let pairs = PAIRS.get_or_init(|| {
            [
                [
                    sushi_part!("fish_pair_full"),
                    sushi_part!("egg_pair_full"),
                    sushi_part!("cucumber_pair_full"),
                ],
                [
                    sushi_part!("fish_pair_half"),
                    sushi_part!("egg_pair_half"),
                    sushi_part!("cucumber_pair_half"),
                ],
            ]
        });
        let mut levels = [1.; 3];
        for (pair, zone) in pairs[usize::from(half)].iter().zip(zones) {
            let i = usize::from(zone.min(2));
            seat(
                &mut out,
                pair,
                layer,
                [-5., 0., 5.][i] / 16.,
                levels[i] / 16.,
            );
            levels[i] += 3.;
        }
        out
    })
}

// The middle zone is baked inside the filling. Only fruit above the
// remaining slice stays visible when the left half is taken.
fn cake(half: bool, layout: Option<[u8; 3]>) -> &'static [Vertex] {
    static PARTS: OnceLock<[Vec<Vertex>; 2]> = OnceLock::new();
    static VARIANTS: [OnceLock<Vec<Vertex>>; 54] = [const { OnceLock::new() }; 54];
    let zones = layout.unwrap_or([0, 2, 1]).map(|x| x.min(2));
    let key = layout_index(half, zones);
    VARIANTS[key].get_or_init(|| {
        let fruit_layer = crate::materials::face_layer(
            engine_core::kitchen::Fixture::Grill.state(engine_core::HorizontalFacing::North),
            0,
        );
        let parts =
            PARTS.get_or_init(|| [asset!("parts/cake_strawberry"), asset!("parts/cake_apple")]);
        let mut vertices = vec![];
        seat(
            &mut vertices,
            portion(Item::FruitCake, half).expect("cake mesh"),
            crate::materials::SERVING_PALETTE,
            0.,
            0.,
        );
        for (i, zone) in zones.into_iter().enumerate() {
            if zone == 1 || (half && zone == 0) {
                continue;
            }
            let dx = if zone == 0 { -2. } else { 2. };
            let dz = 2. * (i as f32 - 1.);
            vertices.extend(parts[usize::from(i == 1)].iter().map(|v| Vertex {
                position: [
                    v.position[0] + dx / 16.,
                    v.position[1] + 6. / 16.,
                    v.position[2] + dz / 16.,
                ],
                layer: fruit_layer,
                ..*v
            }));
        }
        vertices
    })
}

pub(super) fn exhibit(
    out: &mut Vec<Vertex>,
    slots: engine_core::kitchen::ExhibitSlots,
    layer: u32,
    top: f32,
) {
    for (i, slot) in slots.into_iter().enumerate() {
        let Some(item) = slot.map(|r| r.definition().product) else {
            continue;
        };
        let Some(model) = serving_model(item, false, None) else {
            continue;
        };
        let x = 0.25 + 0.5 * (i % 2) as f32;
        let z = 0.25 + 0.5 * (i / 2) as f32;
        out.extend(model.iter().map(|v| {
            let [u, y, w] = v.position;
            Vertex {
                position: [x + (u - 0.5) * 0.46, top + y * 0.46, z + (w - 0.5) * 0.46],
                layer: if item == Item::FruitCake {
                    v.layer
                } else {
                    serving_layer(item, layer)
                },
                ..*v
            }
        }));
    }
}
// Camp foods share the same bowl and soup surface as in the hand. A snack
// without dedicated geometry rests on the studio plate, with its actual
// opaque silhouette. Both belong to the chunk, just like a plated main dish.
fn simple_meal(
    out: &mut Vec<Vertex>,
    item: Item,
    layer: u32,
    top: f32,
    icons: &super::MountedItemMeshes,
) {
    if let Some(surface) = crate::materials::meal_surface_layer(item) {
        seat(
            out,
            super::wooden_bowl_model(),
            crate::materials::BOWL_WOOD,
            0.,
            top,
        );
        super::cuboid_with_uv(
            out,
            [3.8 / 16., top, 3.8 / 16.],
            [12.2 / 16., top + 3.25 / 16., 12.2 / 16.],
            |n| n[1] > 0,
            |_| surface,
            |_, _, uv| uv,
        );
        return;
    }
    static PLATE: OnceLock<Vec<Vertex>> = OnceLock::new();
    seat(
        out,
        PLATE.get_or_init(|| asset!("dinner_plate")),
        layer,
        0.,
        top,
    );
    let food = icons.get(item);
    if food.is_empty() {
        return;
    }
    let [lo, hi] = super::mesh_bounds(food);
    let [cx, cz] = [(lo[0] + hi[0]) / 2., (lo[2] + hi[2]) / 2.];
    out.extend(food.iter().map(|v| {
        let [x, y, z] = v.position;
        Vertex {
            position: [
                0.5 + x - cx,
                top + 1. / 16. + (y - lo[1]) * 1.5,
                0.5 + z - cz,
            ],
            ..*v
        }
    }));
}

pub(super) fn append(
    out: &mut Vec<Vertex>,
    stack: Stack,
    layer: u32,
    top: f32,
    icons: &super::MountedItemMeshes,
) {
    let item = stack.item;
    let Some(model) = serving_model(item, stack.half_serving(), stack.plate_layout()) else {
        simple_meal(out, item, layer, top, icons);
        return;
    };
    let y = match item {
        Item::KitchenFryingPan => 14. / 16.,
        Item::KitchenSkewers => 13. / 16.,
        _ => top,
    };
    let palette = serving_layer(item, layer);
    out.extend(model.iter().map(|v| Vertex {
        position: [v.position[0], y + v.position[1], v.position[2]],
        layer: if item == Item::FruitCake {
            v.layer
        } else {
            palette
        },
        ..*v
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::kitchen::Recipe;
    #[test]
    fn all_table_food_has_visible_geometry_attached_to_its_serving_surface() {
        use crate::materials::{
            default_large_icons, default_pixels, item_sprite, meal_surface_layer,
        };
        let icons =
            super::super::MountedItemMeshes::from_pixels(&default_pixels(), &default_large_icons());
        let mut count = 0;
        for item in engine_core::kitchen::chef_menu() {
            let mut v = vec![];
            append(&mut v, Stack::new(item, 1), 123, 0.875, &icons);
            let [lo, hi] = super::super::mesh_bounds(&v);
            assert_eq!(lo[1], 0.875, "{item:?}");
            assert!(hi[1] > lo[1] && v.len() > 36, "{item:?}");
            if !has_model(item) {
                let food = meal_surface_layer(item)
                    .or_else(|| item_sprite(item))
                    .unwrap();
                assert!(
                    v.iter().any(|p| p.layer == food && p.position[1] > 0.875),
                    "{item:?} missing food"
                );
                assert!(v.iter().any(|p| p.layer != food), "{item:?} missing dish");
            }
            count += 1;
        }
        assert_eq!(count, 69);
    }
    #[test]
    fn recipes_and_mounts_use_their_own_geometry() {
        for item in Recipe::ALL
            .iter()
            .map(|r| r.definition().product)
            .chain([Item::KitchenSkewers, Item::KitchenFryingPan])
        {
            let mut vertices = Vec::new();
            let dish = Stack::new(item, 1);
            append(
                &mut vertices,
                dish,
                123,
                1.,
                &super::super::MountedItemMeshes::default(),
            );
            assert!(vertices.len() > 36 && vertices.len() % 3 == 0);
            assert!(vertices.iter().all(|v| {
                v.layer == serving_layer(item, 123)
                    || (item == Item::FruitCake
                        && v.layer
                            == crate::materials::face_layer(
                                engine_core::kitchen::Fixture::Grill
                                    .state(engine_core::HorizontalFacing::North),
                                0,
                            ))
            }));
            let [min, max] = super::super::mesh_bounds(&vertices);
            assert!(min[1] >= 13. / 16. && max[1] <= 2. && min[1] < max[1]);
            match item {
                Item::KitchenFryingPan => {
                    assert_eq!(min, [1. / 16., 14. / 16., 0.]);
                    assert_eq!(max, [1., 18. / 16., 15. / 16.]);
                    // The cooking surface and lip are distinct, below the handle.
                    for y in [15., 17.] {
                        assert!(vertices.iter().any(|v| v.position[1] == y / 16.));
                    }
                }
                Item::KitchenSkewers => assert_eq!(max[1], 1.),
                _ => assert_eq!(min[1], 1.),
            }
        }
    }
    #[test]
    fn cake_shows_only_the_selected_top_fruit_and_spaces_same_side_drops() {
        let bare = cake(false, Some([1; 3]));
        let decorated = cake(false, Some([0, 2, 0]));
        assert!(bare.len() < decorated.len());
        assert_eq!(super::super::mesh_bounds(bare)[1][1], 6. / 16.);
        for v in &decorated[bare.len()..] {
            assert!((5. / 16. ..=11. / 16.).contains(&v.position[0]));
            assert!((5. / 16. ..=11. / 16.).contains(&v.position[2]));
            assert!(v.position[1] >= 6. / 16.);
        }
        assert_eq!(
            cake(true, Some([0; 3])).len(),
            cake(true, Some([1; 3])).len()
        );
        assert!(cake(true, Some([2; 3])).len() > cake(true, Some([1; 3])).len());
    }
    #[test]
    fn portion_models_keep_the_footprint_and_vessel_bottom() {
        assert_eq!(KITCHEN_HALVES.len(), 31);
        assert_eq!(
            KITCHEN_HALVES.len(),
            engine_core::kitchen::advanced().count()
        );
        for &(item, _) in KITCHEN_HALVES {
            let full = portion(item, false).unwrap();
            let half = portion(item, true).unwrap();
            assert!(
                full.len() != half.len()
                    || full
                        .iter()
                        .zip(half)
                        .any(|(a, b)| a.position != b.position || a.uv != b.uv),
                "{item:?}"
            );
            let [lo, hi] = super::super::mesh_bounds(full);
            let [a, b] = super::super::mesh_bounds(half);
            assert_eq!(lo, a, "{item:?}");
            assert_eq!([hi[0], hi[2]], [b[0], b[2]], "{item:?}");
            assert!(b[1] <= hi[1]);
        }
    }
    #[test]
    fn sushi_preserves_pair_order_and_stacks_shared_zones() {
        for half in [false, true] {
            let a = sushi(half, [0, 1, 2]);
            let b = sushi(half, [2, 1, 0]);
            let c = sushi(half, [1, 1, 1]);
            assert_eq!(a.len(), b.len());
            assert_eq!(a.len(), c.len());
            assert!(
                a.iter()
                    .zip(b)
                    .any(|(x, y)| (x.position[0] - y.position[0]).abs() == 10. / 16.)
            );
            assert_eq!(super::super::mesh_bounds(a)[1][1], 4. / 16.);
            assert_eq!(super::super::mesh_bounds(c)[1][1], 10. / 16.);
            assert!(
                a.iter()
                    .all(|v| v.layer == crate::materials::SERVING_PALETTE)
            );
            if half {
                assert!(
                    a.iter()
                        .filter(|v| v.position[1] > 2. / 16.)
                        .all(|v| v.position[2] >= 9. / 16.)
                );
            }
            let (hand, layer) = portable(Item::SushiPlatter, half, Some([2, 1, 0])).unwrap();
            assert_eq!(layer, crate::materials::SERVING_PALETTE);
            assert!(std::ptr::eq(hand, b));
        }
        assert!(sushi(true, [0, 1, 2]).len() < sushi(false, [0, 1, 2]).len());
    }
}

/// The empty wooden frame comes from the studio. Jars are snapped to its
/// two front ledges in local -Z coordinates and rotated with the frame.
pub(super) fn append_spices(out: &mut Vec<Vertex>, layer: u32, slots: &[Option<(Item, bool)>; 10]) {
    use Item::*;
    for (slot, &kind) in slots.iter().enumerate() {
        let Some((item, low)) = kind else { continue };
        // Model units are sixteenths. Uprights split a shelf into 3/4/3 wide
        // bays. Fit 2/1/2 jars behind the retaining lip, in UI order.
        let x = [13.22, 11.78, 8., 4.22, 2.78][slot % 5];
        let y = if slot < 5 { 6. } else { 2. };
        let z = 7.;
        let color = match engine_core::glass::flavor(item) {
            SpringOnion | SichuanPepper | ScallionOil => [5., 12.],
            Chili | DriedChili | TomatoSauce | ChiliOil => [1., 12.],
            SoySauce | AgedRiceVinegar | SoyBeanPaste | StarAnise => [9., 13.],
            FineSalt | Garlic | LightRiceVinegar | RiceWine => [11., 8.],
            _ => [14., 12.],
        };
        let mut piece = |half: f32, bottom: f32, top: f32, pixel: [f32; 2]| {
            let [u, v] = pixel;
            super::cuboid_with_uv(
                out,
                [(x - half) / 16., (y + bottom) / 16., (z - half) / 16.],
                [(x + half) / 16., (y + top) / 16., (z + half) / 16.],
                |_| true,
                |_| layer,
                |_, _, _| [(u + 0.5) / 16., (v + 0.5) / 16.],
            );
        };
        if engine_core::glass::seasoning(item).is_some() {
            piece(0.63, 0., 0.22, [11., 8.]);
            let height = if low { 0.87 } else { 1.52 };
            piece(0.63, 0.22, height, color);
            if low {
                piece(0.63, height, 1.52, [11., 8.]);
            }
            piece(0.54, 1.52, 1.76, [11., 8.]);
            piece(0.33, 1.76, 2.27, [11., 8.]);
            piece(0.38, 2.27, 2.68, [3., 4.]);
            continue;
        }
        piece(0.63, 0., 1.65, color);
        piece(0.43, 1.65, 2.08, [9., 9.]);
        piece(0.54, 2.08, 2.62, [3., 4.]);
        piece(0.65, 1.09, 1.42, [8., 8.]);
    }
}
#[cfg(test)]
mod spice_tests {
    use super::*;
    #[test]
    fn occupied_shelves_follow_actual_slot_order() {
        let mut model = vec![];
        let mut slots = [None; 10];
        append_spices(&mut model, 5, &slots);
        assert!(model.is_empty());
        let mut last_x = 16.;
        for i in 0..10 {
            if i == 5 {
                last_x = 16.;
            }
            slots.fill(None);
            slots[i] = Some((Item::Ginger, false));
            model.clear();
            append_spices(&mut model, 5, &slots);
            assert!(!model.is_empty());
            let [lo, hi] = super::super::mesh_bounds(&model).map(|v| v.map(|n| n * 16.));
            let (left, right) = match i % 5 {
                0 | 1 => (11., 14.),
                2 => (6., 10.),
                _ => (2., 5.),
            };
            let floor = if i < 5 { 6. } else { 2. };
            assert!(lo[0] > left && hi[0] < right && hi[0] < last_x);
            assert_eq!(lo[1], floor);
            assert!(hi[1] < floor + 3. && lo[2] > 6. && hi[2] < 11.);
            last_x = lo[0];
        }
        let single = model.len();
        model.clear();
        slots.fill(Some((Item::Ginger, false)));
        append_spices(&mut model, 5, &slots);
        assert_eq!(model.len(), single * 10);
    }
}
