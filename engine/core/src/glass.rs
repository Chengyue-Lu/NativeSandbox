//! A mold set is one physical inventory unit with four cavities. A glass
//! melt consumes exactly one set. Small kilns can only bisque the sets.
use crate::content::{Inventory, Item, Item::*, Stack};

pub const VESSELS: [Item; 5] = [
    GlassCup,
    GlassRawWater,
    GlassBoiledWater,
    GlassMilk,
    GlassBottle,
];
pub const BOTTLES: [(Item, Item); 6] = [
    (SoySauce, BottledSoySauce),
    (LightRiceVinegar, BottledLightVinegar),
    (AgedRiceVinegar, BottledAgedVinegar),
    (RiceWine, BottledRiceWine),
    (PeanutOil, BottledPeanutOil),
    (RenderedAnimalOil, BottledAnimalOil),
];
pub const BOTTLE_UNITS: u8 = 16;
pub fn low_fill(stack: Stack) -> bool {
    seasoning(stack.item).is_some()
        && stack
            .seasoning_units()
            .is_some_and(|units| units <= BOTTLE_UNITS / 2)
}
pub(crate) const CAVITIES: u8 = 4;
pub(crate) const DRY_SECONDS: u16 = 60;
pub(crate) const BISQUE_SECONDS: u16 = 30;
pub(crate) const CAST_SECONDS: u16 = 90;
pub(crate) const CAST_HEAT: u16 = 980;
pub(crate) const BISQUE_HEAT: u16 = 620;
pub(crate) const MOLDS: [(Item, Item, Item, Item); 2] = [
    (WetCupMold, DryCupMold, FiredCupMold, GlassCup),
    (WetBottleMold, DryBottleMold, FiredBottleMold, GlassBottle),
];
pub(crate) fn dry(wet: Item) -> Option<Item> {
    MOLDS.iter().find(|p| p.0 == wet).map(|p| p.1)
}
pub(crate) fn bisque(dry: Item) -> Option<Item> {
    MOLDS.iter().find(|p| p.1 == dry).map(|p| p.2)
}
pub(crate) fn casts(mold: Item) -> Option<Item> {
    MOLDS
        .iter()
        .find(|p| p.1 == mold || p.2 == mold)
        .map(|p| p.3)
}
pub fn seasoning(bottle: Item) -> Option<Item> {
    BOTTLES.iter().find(|p| p.1 == bottle).map(|p| p.0)
}
pub fn flavor(item: Item) -> Item {
    seasoning(item).unwrap_or(item)
}
pub(crate) fn water(item: Item) -> Item {
    match item {
        GlassRawWater => WaterCup,
        GlassBoiledWater => BoiledWaterCup,
        _ => item,
    }
}
pub(crate) fn in_cup(cup: Item, liquid: Item) -> Item {
    match (cup, liquid) {
        (GlassCup, WaterCup) => GlassRawWater,
        (GlassCup, BoiledWaterCup) => GlassBoiledWater,
        (GlassCup, MilkCup) => GlassMilk,
        _ => liquid,
    }
}
pub(crate) fn empty_cup(liquid: Item) -> Item {
    if matches!(liquid, GlassRawWater | GlassBoiledWater | GlassMilk) {
        GlassCup
    } else {
        Cup
    }
}

/// With a single bottle on the cursor, click a supply on the spice rack.
/// Check space for returned wooden cups before changing either physical slot.
pub(crate) fn decant(
    cursor: &mut Option<Stack>,
    slot: &mut Option<Stack>,
    bag: &mut Inventory,
) -> Result<bool, &'static str> {
    let (Some(held), Some(source)) = (*cursor, *slot) else {
        return Ok(false);
    };
    let Some(&(_, product)) = BOTTLES.iter().find(|p| p.0 == source.item) else {
        return Ok(false);
    };
    if held.item != GlassBottle && held.item != product {
        return Ok(false);
    }
    let current = held.seasoning_units().unwrap_or(0);
    if current >= BOTTLE_UNITS {
        return Ok(false);
    }
    if held.count != 1 {
        return Err("请拿起一个空瓶灌装");
    }
    let per = source.seasoning_units().ok_or("无法装瓶")?;
    let qty = source.count.min(u16::from((BOTTLE_UNITS - current) / per));
    if qty == 0 {
        return Err("瓶中空间不足，原料仍在架上");
    }
    if source.is_bottled_seasoning() && !bag.deposit_whole(Stack::new(Cup, qty)) {
        return Err("背包需要空位放回木杯");
    }
    Stack::take_from(slot, qty);
    *cursor = Some(Stack::new(product, 1).with_seasoning_units(current + per * qty as u8));
    Ok(true)
}

pub(crate) fn guide_entries(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method::*, Part, Phase, Role::*};
    let part = Part::one;
    let ignition = || Part::options(Tool, &[FireDrill, Igniter], 1);
    for (wet, dry, fired, product) in MOLDS {
        let mut oven = Entry::from_rule(
            Processing,
            "整副烘干陶模",
            "glass.rs",
            vec![
                part(Station, BrickDryerCore, 1),
                part(Input, wet, 1),
                part(Fuel, Log, 1),
                ignition(),
                Part::tinder(),
                part(Product, dry, 1),
            ],
        );
        oven.note = "放入一副带芯湿模，添柴引火。冷却后空手取回整副干模。";
        entries.push(oven);
        let mut fire = Entry::from_rule(
            Processing,
            "空模快烧",
            "glass.rs",
            vec![
                Part::options(Station, &[KilnCore, LargeKilnCore], 1),
                part(Input, dry, 1),
                part(Fuel, Charcoal, 1),
                ignition(),
                Part::tinder(),
                part(Product, fired, 1),
            ],
        );
        fire.phases = vec![
            Phase::Hold {
                seconds: BISQUE_SECONDS,
                min_celsius: BISQUE_HEAT,
            },
            Phase::Cool { max_celsius: 40 },
        ];
        fire.note = "每副四腔。小窑烧一副，大窑按窑室和风量同时烧两至四副。";
        entries.push(fire);
        for input in [dry, fired] {
            let mut cast = Entry::from_rule(
                Processing,
                if input == dry {
                    "陶模连烧灌注"
                } else {
                    "陶模灌注"
                },
                "glass.rs",
                vec![
                    part(Station, LargeKilnCore, 1),
                    part(Station, WoodenBellows, 1),
                    part(Station, ShortAxle, 1),
                    part(Station, WoodenWaterwheel, 1),
                    part(Input, input, 1),
                    part(Input, GlassCharge, 1),
                    part(Fuel, Charcoal, 1),
                    ignition(),
                    Part::tinder(),
                    part(Product, product, u16::from(CAVITIES)),
                    part(Returned, CastingCrucible, 1),
                ],
            );
            if input == dry {
                cast.phases.push(Phase::Hold {
                    seconds: BISQUE_SECONDS,
                    min_celsius: BISQUE_HEAT,
                });
            }
            cast.phases.extend([
                Phase::Hold {
                    seconds: CAST_SECONDS,
                    min_celsius: CAST_HEAT,
                },
                Phase::Cool { max_celsius: 40 },
            ]);
            cast.note = "原料格放一副模，坩埚格放玻璃料。传动轴带动木风箱持续供风。干模自动先快烧，成模直接灌注。取完四件返还空坩埚。";
            entries.push(cast);
        }
    }
    for (source, bottle) in BOTTLES {
        let mut fill = Entry::from_rule(
            Storage,
            "调料装瓶",
            "glass.rs",
            vec![
                part(Station, KitchenSpiceRack, 1),
                part(Input, GlassBottle, 1),
                part(Input, source, 1),
                part(Product, bottle, 1),
            ],
        );
        fill.note =
            "打开调料架，拿一个空瓶左击同种调料。可续装至 16 份，按实际份数扣料，原木杯返还背包。";
        entries.push(fill);
        let mut empty = Entry::from_rule(
            Storage,
            "瓶装调味",
            "glass.rs",
            vec![
                part(Station, KitchenSpiceRack, 1),
                part(Input, bottle, 1),
                part(Returned, GlassBottle, 1),
            ],
        );
        empty.note = "放回调料架，按菜谱取用。用完最后一份时返还空玻璃瓶。";
        entries.push(empty);
    }
    for (station, source, product, label) in [
        (None, None, GlassRawWater, "在水边取水"),
        (
            Some(CeramicPot),
            Some(GlassRawWater),
            GlassBoiledWater,
            "陶锅烧水取杯",
        ),
        (None, None, GlassMilk, "用玻璃杯挤奶"),
    ] {
        let mut parts = vec![
            part(Input, source.unwrap_or(GlassCup), 1),
            part(Product, product, 1),
        ];
        if let Some(s) = station {
            parts.push(part(Station, s, 1));
        }
        let mut rule = Entry::from_rule(Processing, label, "glass.rs", parts);
        rule.note = match product {
            GlassRawWater => "手持空玻璃杯对准水面取水。生水仍有感染风险。",
            GlassMilk => "手持空玻璃杯向可挤奶的母牛取奶。",
            _ => "营火陶锅两杯起煮，石灶陶锅一杯起煮。用空玻璃杯取熟水。",
        };
        entries.push(rule);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glass_bottles_preserve_real_measures_and_return_only_real_cups() {
        for (flavor, bottled) in BOTTLES {
            let mut bag = Inventory::default();
            let mut bottle = Some(Stack::new(GlassBottle, 1));
            let mut slot = Some(Stack::new(flavor, 4).as_loose_seasoning());
            assert_eq!(decant(&mut bottle, &mut slot, &mut bag), Ok(true));
            assert!(slot.is_none());
            assert_eq!(bottle.unwrap().seasoning_units(), Some(4));
            assert_eq!(bag.count(Cup), 0);
            slot = Some(Stack::new(flavor, 1));
            assert_eq!(decant(&mut bottle, &mut slot, &mut bag), Ok(true));
            assert_eq!(bag.count(Cup), 1);
            assert_eq!(bottle.unwrap().seasoning_units(), Some(12));
            slot = Some(Stack::new(flavor, 7).as_loose_seasoning());
            assert_eq!(decant(&mut bottle, &mut slot, &mut bag), Ok(true));
            assert_eq!(slot.unwrap().count, 3);
            assert_eq!(bottle.unwrap().item, bottled);
            assert_eq!(bottle.unwrap().seasoning_units(), Some(BOTTLE_UNITS));
            assert!(bottle.unwrap().valid());
        }
    }
}
