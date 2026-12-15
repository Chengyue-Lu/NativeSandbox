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

pub(super) fn has_model(item: Item) -> bool {
    KITCHEN_MODELS.iter().any(|&(id, _)| id == item)
}

fn seat(out: &mut Vec<Vertex>, model: &[Vertex], layer: u32, dx: f32, dy: f32) {
    out.extend(model.iter().map(|v| Vertex {
        position: [v.position[0] + dx, v.position[1] + dy, v.position[2]],
        layer,
        ..*v
    }));
}

// The whole-dish mesh is used when no player placement is recorded. For a
// hand-plated serving, move each pair as a unit, including its rice and topping.
fn sushi(out: &mut Vec<Vertex>, layer: u32, top: f32, zones: [u8; 3]) {
    static PARTS: OnceLock<[Vec<Vertex>; 4]> = OnceLock::new();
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
    let parts = PARTS.get_or_init(|| {
        [
            asset!("dinner_plate"),
            asset!("parts/sushi_fish_pair"),
            asset!("parts/sushi_egg_pair"),
            asset!("parts/sushi_cucumber_pair"),
        ]
    });
    seat(out, &parts[0], layer, 0., top);
    let mut levels = [0_u8; 3];
    for (pair, zone) in parts[1..].iter().zip(zones) {
        let zone = usize::from(zone.min(2));
        let height = 1.0 + f32::from(levels[zone]) * 3.;
        seat(
            out,
            pair,
            layer,
            (zone as f32 - 1.) * 4. / 16.,
            top + height / 16.,
        );
        levels[zone] += 1;
    }
}

pub(super) fn append(out: &mut Vec<Vertex>, stack: Stack, layer: u32, top: f32) -> bool {
    let Some(model) = mesh(stack.item) else {
        return false;
    };
    if stack.item == Item::SushiPlatter
        && let Some(layout) = stack.plate_layout()
    {
        sushi(out, layer, top, layout);
        return true;
    }
    let y = match stack.item {
        Item::KitchenFryingPan => 14. / 16.,
        Item::KitchenSkewers => 13. / 16.,
        _ => top,
    };
    seat(out, model, layer, 0., y);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::kitchen::Recipe;
    #[test]
    fn actual_servings_and_mounts_are_not_double_drawn() {
        for item in Recipe::ALL
            .iter()
            .map(|r| r.definition().product)
            .chain([Item::KitchenSkewers, Item::KitchenFryingPan])
        {
            let mut vertices = Vec::new();
            let dish = Stack::new(item, 1);
            assert!(append(&mut vertices, dish, 123, 1.), "{item:?}");
            assert!(vertices.len() > 36 && vertices.len() % 3 == 0);
            assert!(vertices.iter().all(|v| v.layer == 123));
            assert!(
                super::super::dining_display(engine_core::BlockPosition([1, 2, 3]), dish, 0)
                    .is_none()
            );
            let [min, max] = super::super::mesh_bounds(&vertices);
            assert!(min[1] >= 13. / 16. && max[1] <= 2. && min[1] < max[1]);
            if matches!(item, Item::KitchenFryingPan | Item::KitchenSkewers) {
                assert_eq!(max[1], 1.)
            } else {
                assert_eq!(min[1], 1.)
            }
        }
    }
    #[test]
    fn sushi_preserves_pair_order_and_stacks_shared_zones() {
        let mut a = vec![];
        let mut b = vec![];
        let mut c = vec![];
        sushi(&mut a, 12, 1., [0, 1, 2]);
        sushi(&mut b, 12, 1., [2, 1, 0]);
        sushi(&mut c, 12, 1., [1, 1, 1]);
        assert_eq!(a.len(), b.len());
        assert_eq!(a.len(), c.len());
        assert!(
            a.iter()
                .zip(&b)
                .any(|(x, y)| x.position[0] - y.position[0] == 0.5)
        );
        assert!(super::super::mesh_bounds(&c)[1][1] > super::super::mesh_bounds(&a)[1][1]);
    }
}
