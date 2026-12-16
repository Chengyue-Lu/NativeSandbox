//! Regression gate for the natural supply chain. No creative inventory or
//! recipe grants. Traverse the active production registry from the bottom up.
//! The independent world and workstation replays check execution and amounts.
use Item::*;
use engine_core::{
    CropKind,
    content::Item,
    guide::{self, Method, Role},
    kitchen::{self, PrepRecipe, Recipe, Worksite},
};

fn reachable() -> Vec<Item> {
    // Harvested from generated terrain. Wheat is handled below via its sheaf.
    let mut got = vec![
        Log, Dirt, Sand, Gravel, Clay, Stick, Pebble, GrassFiber, DryGrass, T0Leaf,
    ];
    for c in CropKind::ALL {
        if c != CropKind::Wheat {
            got.push(c.produce());
        }
    }
    let entries = guide::entries_for_profile(true, None, true);
    loop {
        let start = got.len();
        for e in &entries {
            if matches!(e.method, Method::Storage | Method::Eating) {
                continue;
            }
            if e.method == Method::Gathering
                && e.parts
                    .iter()
                    .any(|p| p.role == Role::Product && p.items.contains(&Wheat))
            {
                // A generic harvest example may not bypass threshing and screening.
                continue;
            }
            let parts_ready = |role: Role| {
                e.parts
                    .iter()
                    .filter(|p| p.role == role)
                    .all(|p| p.items.iter().any(|i| got.contains(i)))
            };
            if ![Role::Tool, Role::Station, Role::Tinder, Role::Fuel]
                .into_iter()
                .all(parts_ready)
            {
                continue;
            }
            let mut outputs = vec![];
            if e.variants.is_empty() && parts_ready(Role::Input) {
                outputs.extend(
                    e.parts
                        .iter()
                        .filter(|p| p.role == Role::Product)
                        .flat_map(|p| p.items.iter().copied()),
                );
            } else {
                for variant in &e.variants {
                    if variant.input.iter().all(|i| got.contains(i)) {
                        outputs.push(variant.output.item);
                    }
                }
            }
            for i in outputs {
                if !got.contains(&i) {
                    got.push(i);
                }
            }
        }
        if got.len() == start {
            return got;
        }
    }
}

#[test]
fn every_specialty_has_a_non_circular_t1_supply_route() {
    let got = reachable();
    let recipes: Vec<_> = kitchen::advanced().collect();
    let mut missing = vec![];
    let mut check = |i| {
        if !got.contains(&i) && !missing.contains(&i) {
            missing.push(i);
        }
    };
    for item in [
        KitchenCounter,
        KitchenTable,
        KitchenStove,
        KitchenSpiceRack,
        WoodenWaterwheel,
        ShortAxle,
        WaterMill,
        FilterCloth,
        Charcoal,
        LargeKilnCore,
        SlakedLime,
    ] {
        check(item);
    }
    for &r in &recipes {
        let d = r.definition();
        check(d.product);
        if let Some(learn) = r.product_line() {
            check(learn);
        }
        if let Some(plate) = d.vessel {
            check(plate);
        }
        for lane in d.lanes {
            check(lane.site.item());
            if let Some(m) = lane.site.mount() {
                check(m.item());
            }
            if lane.site == Worksite::Steam {
                check(KitchenSteamer);
            }
        }
        for n in d.needs {
            for &i in n.options {
                check(i);
            }
            if let Some(raw) = n.origin {
                check(raw);
            }
        }
    }
    for p in PrepRecipe::all() {
        check(p.product());
        for (i, _) in p.ingredients() {
            check(i);
        }
        for &i in p.tools() {
            check(i);
        }
    }
    assert!(missing.is_empty(), "no reachable T1 source for {missing:?}");
    assert_eq!(
        recipes
            .iter()
            .filter(|r| !matches!(
                r,
                Recipe::HainanChickenRice | Recipe::SushiPlatter | Recipe::Burger
            ))
            .count(),
        28
    );
}
