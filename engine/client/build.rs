use engine_core::CropKind;
use engine_core::content::{
    APPLE_SAPLING, CAMPFIRE_RACK, CAMPFIRE_RACK_LIT, CUTTING_BOARD, DRY_ADOBE, Item, KILN_CORE,
    KILN_CORE_DRY, KILN_CORE_FIRED, KILN_CORE_LIT, PLACED_CUP, PLACED_MILK_CUP, SIEVE, SIEVE_FRAME,
    block_name, block_state, catalog_items,
};
use engine_core::crop_stage_for_block;
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fmt::Write,
    fs,
    io::Cursor,
    path::{Component, Path, PathBuf},
};

mod character_build;
#[path = "src/character_model.rs"]
mod character_model;

#[path = "src/block_model.rs"]
mod block_model;

const PROFILE_VAR: &str = "MC_PIXEL_CHECK_PROFILE";
const FORMED_PALETTES: &[u32] = &[KILN_CORE, KILN_CORE_DRY, KILN_CORE_FIRED, KILN_CORE_LIT];

fn formed_blueprint(state: u32) -> Option<engine_core::MultiblockBlueprint> {
    (state == KILN_CORE).then(|| engine_core::KILN_STRUCTURE.blueprint())
}
const T0_MODELED_STATES: &[u32] = &[
    KILN_CORE,
    KILN_CORE_DRY,
    KILN_CORE_FIRED,
    KILN_CORE_LIT,
    CAMPFIRE_RACK,
    CAMPFIRE_RACK_LIT,
    SIEVE_FRAME,
    SIEVE,
    engine_core::content::BUTCHER_RACK,
    engine_core::content::BUTCHER_RACK_HOOK,
    engine_core::content::FEED_TROUGH,
    engine_core::content::WATER_TROUGH,
    engine_core::content::CHICKEN_NEST,
    engine_core::content::SHELTER_POST,
    engine_core::content::SHELTER_ROOF,
    engine_core::content::GRAIN_CABINET,
    engine_core::content::STONE_BOUND_CHEST,
    engine_core::content::WET_CUP_MOLD,
    engine_core::content::DRY_CUP_MOLD,
    engine_core::content::WET_BOTTLE_MOLD,
    engine_core::content::DRY_BOTTLE_MOLD,
    engine_core::content::PLACED_GLASS,
    engine_core::content::PLACED_GLASS + 1,
    engine_core::content::PLACED_GLASS + 2,
    engine_core::content::PLACED_GLASS + 3,
    engine_core::content::PLACED_GLASS_LAST,
    engine_core::content::ADVANCED_WORKBENCH,
    engine_core::content::WOODEN_WATERWHEEL,
    engine_core::content::SHORT_AXLE,
    engine_core::content::WOODEN_ELBOW,
    engine_core::content::WOODEN_SPLITTER,
    engine_core::content::WOODEN_CLUTCH,
    engine_core::content::WATER_MILL,
    engine_core::content::WATER_THRESHER,
    engine_core::content::SEED_WINNOWER,
    engine_core::content::BREEDING_TABLE,
    engine_core::content::BREEDING_TABLE_RECORDING,
    engine_core::content::WOODEN_LOOM,
    engine_core::content::WOODEN_PRESS,
    engine_core::content::WOODEN_PRESS_FILTERED,
    engine_core::content::WOOD_TIMBER_MACHINE,
    engine_core::content::WOODEN_WATER_JUNCTION,
    engine_core::content::WIDE_WATER_PIPE,
    engine_core::content::DAM_OUTLET,
    engine_core::content::WOODEN_WATER_MERGER,
    engine_core::content::WOODEN_DAM_GATE,
    engine_core::content::WOODEN_WATER_TANK,
    engine_core::content::WOODEN_FLUME,
    engine_core::content::WOODEN_WATER_PIPE,
    engine_core::content::WOODEN_WATER_VALVE,
    engine_core::content::WOODEN_SPRINKLER,
    engine_core::content::BRICK_CHARCOAL_PIT,
    engine_core::content::BRICK_CHARCOAL_PIT_LIT,
    engine_core::content::BRICK_CHARCOAL_PIT_COVERED,
    engine_core::content::BRICK_CHARCOAL_PIT_COOLING,
    engine_core::content::BRICK_CHARCOAL_PIT_SEALED,
    engine_core::content::STONE_STOVE,
    engine_core::content::LARGE_KILN_CORE,
    engine_core::content::LARGE_KILN_CORE_LIT,
    engine_core::content::FIELD_HEATER,
    engine_core::content::FIELD_HEATER_LIT,
    engine_core::content::KITCHEN_TABLE,
    engine_core::content::CLAY_OIL_LAMP,
    engine_core::content::CLAY_OIL_LAMP_HANGING,
    engine_core::content::KITCHEN_DRAWER_OPEN,
    engine_core::content::COMPOST_BIN,
    engine_core::content::WATER_MIXER,
    engine_core::content::FERTILIZER_VAT,
    engine_core::content::DRYING_RACK,
    engine_core::content::MANURE_TRAY,
    engine_core::content::TANNING_VAT,
    engine_core::content::ROOT_WATER_OUTLET,
    engine_core::content::CELLAR_SHELF,
    engine_core::content::BRICK_MOLD,
    engine_core::content::BRICK_DRYER_CORE,
    engine_core::content::BRICK_DRYER_CORE_LIT,
    engine_core::content::LARGE_GRAIN_JAR,
    engine_core::content::WOODEN_BELLOWS,
    engine_core::content::BRICK_OVEN,
    engine_core::content::BRICK_OVEN_LIT,
];
const T0_ITEM_VISUALS: &[Item] = &[
    Item::TreeCutting,
    Item::KilnCore,
    Item::Cup,
    Item::WaterCup,
    Item::BoiledWaterCup,
    Item::MilkCup,
    Item::Fish,
    Item::BoneInMutton,
    Item::WetBrick,
    Item::DryBrick,
    Item::BrickMud,
    Item::FiredBrick,
    Item::CrushedCeramic,
    Item::RefractoryBrick,
    Item::GrassFiber,
    Item::GrassCord,
    Item::Pebble,
    Item::T0Leaf,
    Item::Bark,
    Item::DryGrass,
    Item::WoodenBucket,
    Item::HayBundle,
    Item::FeedTrough,
    Item::WaterTrough,
    Item::ChickenNest,
    Item::CrudeStoneTool,
    Item::StoneKnife,
    Item::ButcherKnife,
    Item::CompressedBiscuit,
    Item::WetJar,
    Item::WetPot,
    Item::DryJar,
    Item::DryPot,
    Item::WetLargeGrainJar,
    Item::WheatDough,
    Item::StrawberryPastryDough,
    Item::StrawberryPastry,
    Item::DryLargeGrainJar,
    Item::FireDrill,
    Item::Igniter,
    Item::LeatherStrip,
    Item::LeatherMesh,
    Item::SieveFrame,
    Item::SievedSand,
    Item::SievedClay,
    Item::CeramicJar,
    Item::CeramicPot,
    Item::CookingRack,
    Item::BakedPotato,
    Item::RoastedFish,
    Item::RoastedMeat,
    Item::MeatSoup,
    Item::FishSoup,
    Item::DriedFruit,
    Item::MixedBeanPrep,
    Item::RoastedEgg,
    Item::RawBeefSteak,
    Item::StrawBed,
    Item::FoldingShelter,
    Item::WorkshopShelter,
    Item::RawAnimalFat,
    Item::RenderedAnimalOil,
    Item::NativeCopper,
    Item::Quicklime,
    Item::SlakedLime,
    Item::LimeMortar,
    Item::CastingCrucible,
    Item::ChargedCrucible,
    Item::CopperToolTip,
    Item::CopperChisel,
    Item::CottonBoll,
    Item::CottonLint,
    Item::SugarCane,
    Item::StoneFishingSpear,
    Item::FishMeat,
    Item::BoneBlank,
    Item::StoneHammer,
    Item::StoneChisel,
    Item::CoarseFlour,
    Item::FlourScreen,
    Item::FineFlour,
    Item::WheatBran,
    Item::SoySlurry,
    Item::PotatoSlurry,
    Item::SoyPulp,
    Item::PotatoPulp,
    Item::Flatbread,
    Item::WaterwheelBuckets,
    Item::StoneScythe,
    Item::WheatSheaf,
    Item::MixedSeedBatch,
    Item::WheatChaff,
    Item::SeedWinnower,
    Item::LongStraw,
    Item::WaterThresher,
    Item::BreedingTable,
    Item::FiberPaper,
    Item::WritingStylus,
    Item::PaperAndPen,
    Item::HandSpindle,
    Item::CottonThread,
    Item::CottonCloth,
    Item::FilterCloth,
    Item::WoodenLoom,
    Item::WoodenPress,
    Item::CaneJuiceCup,
    Item::PeanutOil,
    Item::CottonseedOil,
    Item::ChaffedWheat,
    Item::PeanutOilCake,
    Item::CaneFiber,
    Item::RawSugar,
    Item::SugaredStrawberries,
    Item::WoodenWheelHub,
    Item::WoodenWheel,
    Item::WoodenCartFrame,
    Item::WoodenCart,
    Item::WoodTimberMachine,
    Item::WoodenWaterJunction,
    Item::WideWoodenWaterPipe,
    Item::DamOutlet,
    Item::WoodenWaterMerger,
    Item::WoodenDamGate,
    Item::MasonryBundle,
    Item::Waterskin,
    Item::MealBox,
    Item::FreshCheese,
    Item::GrainSack,
    Item::CottonBackpack,
    Item::RawCompost,
    Item::DriedVegetables,
    Item::Manure,
    Item::WoolYarn,
    Item::WoolCloth,
    Item::WoolCoat,
    Item::DriedHide,
    Item::WetTannedHide,
    Item::TannedLeather,
    Item::DurableWaterskin,
];

#[derive(Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    bindings: Vec<Binding>,
}

// New visual roles may be present in the shared registry before this checkout consumes them.
#[derive(serde::Deserialize)]
struct Binding {
    id: String,
    icon: Option<Asset>,
    seed_icon: Option<Asset>,
    meal_surface: Option<Asset>,
    kitchen_model: Option<Asset>,
    kitchen_half_model: Option<Asset>,
    world_model: Option<Asset>,
    world_texture: Option<Asset>,
    world_end_texture: Option<Asset>,
    formed_model: Option<Asset>,
    formed_texture: Option<Asset>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Asset {
    path: String,
    source: String,
    license: String,
    notice: Option<String>,
}

fn read_asset(root: &Path, relative: &str) -> Result<Vec<u8>, String> {
    let path = Path::new(relative);
    if relative.is_empty()
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(format!("expected a path relative to assets: {relative}"));
    }
    let full = root.join(path);
    println!("cargo:rerun-if-changed={}", full.display());
    let path = full
        .canonicalize()
        .map_err(|e| format!("{relative}: {e}"))?;
    if !path.starts_with(root) {
        return Err(format!("{relative} points outside the shared assets"));
    }
    fs::read(path).map_err(|e| format!("{relative}: {e}"))
}

fn asset_bytes(root: &Path, asset: &Asset) -> Result<Vec<u8>, String> {
    if asset.source.trim().is_empty() || asset.license.trim().is_empty() {
        return Err("source and license are required".into());
    }
    if let Some(notice) = &asset.notice {
        read_asset(root, notice)?;
    }
    read_asset(root, &asset.path)
}

fn texture_pixels(data: &[u8]) -> Result<[u8; 1024], String> {
    Ok(decode_rgba(data, &[16])?.try_into().expect("16×16 RGBA"))
}

fn decode_rgba(data: &[u8], sizes: &[u32]) -> Result<Vec<u8>, String> {
    decode_asset(data, sizes, None)
}

fn decode_asset(data: &[u8], sizes: &[u32], shape: Option<(u32, u32)>) -> Result<Vec<u8>, String> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let info = reader.info();
    let edge = info.width;
    if let Some(rect) = shape {
        if (edge, info.height) != rect {
            return Err(format!("expected a {}×{} kitchen panel", rect.0, rect.1));
        }
    } else if edge != info.height || !sizes.contains(&edge) {
        return Err(if sizes == [16] {
            "atlas textures must be 16×16 PNGs"
        } else {
            "item icons must be 16×16 or 32×32 PNGs"
        }
        .into());
    }
    let length = (edge * info.height * 4) as usize;
    let mut buffer = vec![0; length];
    let frame = reader.next_frame(&mut buffer).map_err(|e| e.to_string())?;
    let mut rgba = vec![0; length];
    let byte_count = frame.color_type.samples();
    for (src, dst) in buffer[..frame.buffer_size()]
        .chunks_exact(byte_count)
        .zip(rgba.chunks_exact_mut(4))
    {
        match src {
            [gray] => dst.copy_from_slice(&[*gray, *gray, *gray, 255]),
            [gray, alpha] => dst.copy_from_slice(&[*gray, *gray, *gray, *alpha]),
            [r, g, b] => dst.copy_from_slice(&[*r, *g, *b, 255]),
            [r, g, b, a] => dst.copy_from_slice(&[*r, *g, *b, *a]),
            _ => return Err("unsupported PNG color type".into()),
        }
    }
    if frame.color_type == png::ColorType::Indexed {
        return Err("PNG palette could not be expanded".into());
    }
    Ok(rgba)
}

// Compile the transparent backdrops to short, single-colour scan lines once.
// Runtime HUD drawing then uses ordinary, pixel-aligned rectangles.
fn kitchen_panels(root: &Path, out: &Path) -> Result<(), String> {
    for stem in [
        "board",
        "bowl",
        "rolling",
        "pot",
        "pan",
        "skewers",
        "oven",
        "fermenter",
        "brewery",
        "aging",
        "press",
        "table",
        "stove",
    ] {
        let path = format!("textures/chef/redraw/stations_v2/{stem}.png");
        let path = root.join(path);
        println!("cargo:rerun-if-changed={}", path.display());
        let pixels = decode_asset(
            &std::fs::read(path).map_err(|e| e.to_string())?,
            &[],
            Some((160, 112)),
        )?;
        let mut runs = Vec::new();
        for (y, row) in pixels.chunks_exact(160 * 4).enumerate() {
            let mut x = 0;
            while x < 160 {
                let rgba = &row[x * 4..x * 4 + 4];
                let mut end = x + 1;
                while end < 160 && &row[end * 4..end * 4 + 4] == rgba {
                    end += 1;
                }
                if rgba[3] != 0 {
                    runs.extend_from_slice(&[x as u8, y as u8, (end - x) as u8]);
                    runs.extend_from_slice(rgba);
                }
                x = end;
            }
        }
        std::fs::write(out.join(format!("chef_{stem}.runs")), runs).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn model_bytes(data: Vec<u8>) -> Result<Vec<u8>, String> {
    let model: block_model::BlockModel =
        serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    if !model.is_drawable() {
        return Err("invalid model elements, faces or rotation".into());
    }
    Ok(data)
}

fn formed_model_bytes(
    data: Vec<u8>,
    blueprint: engine_core::MultiblockBlueprint,
) -> Result<([i32; 3], Vec<u8>), String> {
    let model: block_model::BlockModel =
        serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    if !model.is_drawable() {
        return Err("invalid formed model elements or faces".into());
    }
    let origin = std::array::from_fn(|axis| *blueprint.axis_bounds(axis).start());
    let occupied: BTreeSet<_> = blueprint
        .cells()
        .map(|(at, _)| std::array::from_fn(|axis| at[axis] - origin[axis]))
        .collect();
    let cells: BTreeSet<_> = model
        .formed_cells()
        .ok_or("each formed face must be axis-aligned, use #main, and fit one structure cell")?
        .into_iter()
        .collect();
    if !cells.is_subset(&occupied) {
        return Err("formed model occupies a cell outside the structure".into());
    }
    Ok((origin, data))
}

fn build_bindings(root: &Path, out: &Path, strict: bool) -> Result<(), String> {
    let manifest = read_asset(root, "bindings.json")
        .and_then(|bytes| {
            serde_json::from_slice::<Manifest>(&bytes).map_err(|e| format!("bindings.json: {e}"))
        })
        .and_then(|manifest| {
            if manifest.version != 1 {
                return Err(format!(
                    "unsupported visual bindings version {}",
                    manifest.version
                ));
            }
            let mut ids = BTreeSet::new();
            for entry in &manifest.bindings {
                if !ids.insert(&entry.id) {
                    return Err(format!("duplicate visual binding ID: {}", entry.id));
                }
            }
            Ok(manifest)
        })
        .unwrap_or_else(|error| {
            println!("cargo:warning={error}");
            Manifest::default()
        });
    let items: BTreeMap<_, _> = catalog_items()
        .filter_map(|(id, item)| item.map(|item| (id, item)))
        .collect();
    let mut icons = Vec::new();
    let mut seed_icons = Vec::new();
    let mut kitchen_models = Vec::new();
    let mut half_models = Vec::new();
    let mut meal_surfaces = Vec::new();
    let mut models = Vec::new();
    let mut textures = Vec::new();
    let mut end_textures = Vec::new();
    let mut formed_models = Vec::new();
    let mut formed_textures = Vec::new();
    let mut valid = BTreeSet::new();
    let mut errors = Vec::new();

    for binding in &manifest.bindings {
        let id = binding.id.as_str();
        let item = items.get(id).copied();
        let block = block_state(id);
        if item.is_some_and(Item::is_retired) && block.is_none() {
            continue;
        }
        if item.is_none() && block.is_none() {
            println!("cargo:warning=Visual binding {id} is unused by this checkout");
            continue;
        }
        if let Some(icon) = &binding.icon {
            let checked = item
                .ok_or_else(|| "id does not name a registered item".to_owned())
                .and_then(|item| {
                    if icons.iter().any(|&(prior, _)| prior == item) {
                        return Err("multiple icon IDs refer to the same item".into());
                    }
                    let bytes = decode_rgba(&asset_bytes(root, icon)?, &[16, 32])?;
                    Ok((item, bytes))
                });
            record(id, "icon", checked, &mut icons, &mut valid, &mut errors);
        }
        for (role, asset, destination) in [
            ("kitchen_model", &binding.kitchen_model, &mut kitchen_models),
            (
                "kitchen_half_model",
                &binding.kitchen_half_model,
                &mut half_models,
            ),
        ] {
            let Some(model) = asset else { continue };
            let checked = item.ok_or_else(|| "expected a registered kitchen item".to_owned()).and_then(|item|{
                if engine_core::kitchen::specialty(item){
                    let directory=format!("models/chef/serving_studies/{}/",id.trim_start_matches("sandbox:"));
                    let expected=if role=="kitchen_model"{"full.json"}else{"half.json"};
                    if !model.path.starts_with(&directory) || !model.path.ends_with(expected) {
                        return Err(format!("expected a serving palette model under {directory} ending in {expected}"));
                    }
                } else if role=="kitchen_half_model" || !(matches!(item,Item::KitchenSkewers|Item::KitchenFryingPan)
                ||engine_core::kitchen::Recipe::for_product(item).is_some()){
                    return Err("expected a dish or grill attachment with an applicable model role".to_owned());
                }
                Ok((item,model_bytes(asset_bytes(root,model)?)?))
            });
            record(id, role, checked, destination, &mut valid, &mut errors);
        }
        if let Some(icon) = &binding.seed_icon {
            let checked = item
                .and_then(|produce| {
                    CropKind::ALL
                        .into_iter()
                        .find(|crop| crop.produce() == produce)
                })
                .ok_or_else(|| "id does not name a registered crop produce item".to_owned())
                .and_then(|crop| Ok((crop, texture_pixels(&asset_bytes(root, icon)?)?)));
            record(
                id,
                "seed_icon",
                checked,
                &mut seed_icons,
                &mut valid,
                &mut errors,
            );
        }
        if let Some(surface) = &binding.meal_surface {
            let checked = item
                .filter(|&candidate| engine_core::pot_surface_items().any(|item| item == candidate))
                .ok_or_else(|| "id does not name a pot content".to_owned())
                .and_then(|item| Ok((item, texture_pixels(&asset_bytes(root, surface)?)?)));
            record(
                id,
                "meal_surface",
                checked,
                &mut meal_surfaces,
                &mut valid,
                &mut errors,
            );
        }
        if let Some(model) = &binding.world_model {
            let checked = block
                .filter(|&state| {
                    matches!(state, CUTTING_BOARD | PLACED_CUP..=PLACED_MILK_CUP)
                        || T0_MODELED_STATES.contains(&state)
                        || engine_core::kitchen::Fixture::decode(state).is_some()
                        || engine_core::content::is_chef_ware(state)
                })
                .ok_or_else(|| "this checkout has no world_model slot for the ID".to_owned())
                .and_then(|state| Ok((state, model_bytes(asset_bytes(root, model)?)?)));
            record(
                id,
                "world_model",
                checked,
                &mut models,
                &mut valid,
                &mut errors,
            );
        }
        if let Some(texture) = &binding.world_texture {
            let checked = block
                .filter(|&state| {
                    matches!(
                        state,
                        APPLE_SAPLING
                            | DRY_ADOBE
                            | engine_core::content::PAVING_BRICKS
                            | engine_core::content::WOOD_FENCE
                            | PLACED_CUP..=PLACED_MILK_CUP
                    ) || T0_MODELED_STATES.contains(&state)
                        || engine_core::kitchen::Fixture::decode(state).is_some()
                        || engine_core::content::is_chef_ware(state)
                        || matches!(
                            state,
                            engine_core::content::LIMESTONE
                                | engine_core::content::NATIVE_COPPER_ORE
                                | engine_core::content::MORTARED_BRICKS
                                | engine_core::content::ROUGH_MASONRY
                                | engine_core::content::SALTY_SAND
                        )
                        || crop_stage_for_block(state).is_some()
                        || (engine_core::content::SPRUCE_LOG
                            ..=engine_core::content::POPLAR_RED_LEAVES)
                            .contains(&state)
                })
                .ok_or_else(|| "this checkout has no world_texture slot for the ID".to_owned())
                .and_then(|state| Ok((state, texture_pixels(&asset_bytes(root, texture)?)?)));
            record(
                id,
                "world_texture",
                checked,
                &mut textures,
                &mut valid,
                &mut errors,
            );
        }
        if let Some(texture) = &binding.world_end_texture {
            let checked = block
                .filter(|&state| engine_core::content::log_item(state).is_some())
                .ok_or_else(|| "only logs have a world_end_texture slot".to_owned())
                .and_then(|state| Ok((state, texture_pixels(&asset_bytes(root, texture)?)?)));
            record(
                id,
                "world_end_texture",
                checked,
                &mut end_textures,
                &mut valid,
                &mut errors,
            );
        }
        if let Some(model) = &binding.formed_model {
            let checked = block
                .and_then(|state| formed_blueprint(state).map(|blueprint| (state, blueprint)))
                .ok_or_else(|| "this block does not own a formed structure model".to_owned())
                .and_then(|(state, blueprint)| {
                    let (origin, bytes) = formed_model_bytes(asset_bytes(root, model)?, blueprint)?;
                    Ok((state, origin, bytes))
                });
            record(
                id,
                "formed_model",
                checked,
                &mut formed_models,
                &mut valid,
                &mut errors,
            );
        }
        if let Some(texture) = &binding.formed_texture {
            let checked = block
                .filter(|state| FORMED_PALETTES.contains(state))
                .ok_or_else(|| "this block has no formed palette slot".to_owned())
                .and_then(|state| Ok((state, texture_pixels(&asset_bytes(root, texture)?)?)));
            record(
                id,
                "formed_texture",
                checked,
                &mut formed_textures,
                &mut valid,
                &mut errors,
            );
        }
    }
    let mut missing = Vec::new();
    let placed_cups = (PLACED_CUP..=PLACED_MILK_CUP).flat_map(|state| {
        let id = block_name(state).expect("placed cup has a registry ID");
        [(id, "world_model"), (id, "world_texture")]
    });
    for &item in T0_ITEM_VISUALS {
        let id = item.id();
        let has_model = valid.contains(&(id, "world_model"))
            || item
                .block()
                .and_then(block_name)
                .is_some_and(|block| valid.contains(&(block, "world_model")));
        if !valid.contains(&(id, "icon")) && !has_model {
            let message = format!("Required T0 item {id} needs an icon or an inventory model");
            println!("cargo:warning={message}");
            missing.push(message);
        }
    }
    let cutting_board = [(
        block_name(CUTTING_BOARD).expect("cutting board has a block ID"),
        "world_model",
    )];
    let modeled = T0_MODELED_STATES.iter().flat_map(|&state| {
        let id = block_name(state).expect("modeled block has a registry ID");
        [(id, "world_model"), (id, "world_texture")]
    });
    let standalone_textures = [
        DRY_ADOBE,
        APPLE_SAPLING,
        engine_core::content::WOOD_FENCE,
        engine_core::content::PAVING_BRICKS,
        engine_core::content::LIMESTONE,
        engine_core::content::NATIVE_COPPER_ORE,
        engine_core::content::MORTARED_BRICKS,
        engine_core::content::ROUGH_MASONRY,
    ]
    .map(|state| {
        (
            block_name(state).expect("shared texture block ID"),
            "world_texture",
        )
    });
    let forestry_textures = (engine_core::content::SPRUCE_LOG
        ..=engine_core::content::POPLAR_RED_LEAVES)
        .flat_map(|state| {
            let id = block_name(state).expect("forest block ID");
            std::iter::once((id, "world_texture"))
                .chain(engine_core::content::log_item(state).map(|_| (id, "world_end_texture")))
        });
    let field_crops = [
        CropKind::Rice,
        CropKind::Cabbage,
        CropKind::Bean,
        CropKind::Tomato,
        CropKind::Cucumber,
        CropKind::Peanut,
        CropKind::WhiteMushroom,
        CropKind::Cotton,
        CropKind::SugarCane,
    ];
    let crop_textures = field_crops
        .into_iter()
        .flat_map(CropKind::blocks)
        .map(|state| (block_name(state).expect("crop block ID"), "world_texture"));
    let crop_seeds = field_crops
        .into_iter()
        .chain([CropKind::Potato, CropKind::Carrot])
        .filter(|crop| crop.planting_item() == Item::Seeds)
        .map(|crop| (crop.produce().id(), "seed_icon"));
    let meals = engine_core::pot_surface_items().map(|item| (item.id(), "meal_surface"));
    let formed = [(block_name(KILN_CORE).unwrap(), "formed_model")]
        .into_iter()
        .chain(
            FORMED_PALETTES
                .iter()
                .map(|&state| (block_name(state).unwrap(), "formed_texture")),
        );
    for (id, role) in cutting_board
        .into_iter()
        .chain(placed_cups)
        .chain(modeled)
        .chain(standalone_textures)
        .chain(forestry_textures)
        .chain(crop_textures)
        .chain(crop_seeds)
        .chain(meals)
        .chain(formed)
    {
        if !valid.contains(&(id, role)) {
            let message = format!("Required T0 visual {id}/{role} is missing or invalid");
            println!("cargo:warning={message}");
            missing.push(message);
        }
    }
    for dish in engine_core::kitchen::advanced() {
        let id = dish.definition().product.id();
        for role in ["kitchen_model", "kitchen_half_model"] {
            if !valid.contains(&(id, role)) {
                missing.push(format!("Missing serving model {id}/{role}"));
            }
        }
    }
    if strict && !missing.is_empty() {
        errors.extend(missing);
        return Err(errors.join("\n"));
    }

    let mut table = String::new();
    for (name, stem, models) in [
        ("KITCHEN_MODELS", "kitchen-model", kitchen_models),
        ("KITCHEN_HALVES", "kitchen-half", half_models),
    ] {
        writeln!(&mut table, "pub(crate) const {name}: &[(Item, &[u8])] = &[").unwrap();
        for (i, (item, bytes)) in models.into_iter().enumerate() {
            let file = format!("{stem}-{i}.json");
            fs::write(out.join(&file), bytes).map_err(|e| e.to_string())?;
            writeln!(
                &mut table,
                "    (Item::{item:?}, include_bytes!({file:?})),"
            )
            .unwrap();
        }
        table.push_str("];\n");
    }
    for (constant, size) in [("ICONS", 1024), ("LARGE_ICONS", 4096)] {
        writeln!(
            &mut table,
            "pub(crate) const {constant}: &[(Item, &[u8; {size}])] = &["
        )
        .unwrap();
        for (index, (item, bytes)) in icons
            .iter()
            .enumerate()
            .filter(|(_, (_, bytes))| bytes.len() == size)
        {
            let file = format!("visual-icon-{index}.rgba");
            fs::write(out.join(&file), bytes).map_err(|e| e.to_string())?;
            writeln!(
                &mut table,
                "    (Item::{item:?}, include_bytes!({file:?})),"
            )
            .unwrap();
        }
        if size == 1024 {
            table.push_str("];\n");
        }
    }
    table.push_str(
        "];\npub(crate) const SEED_ICONS: &[(engine_core::CropKind, &[u8; 1024])] = &[\n",
    );
    for (index, (crop, bytes)) in seed_icons.into_iter().enumerate() {
        let file = format!("visual-seed-icon-{index}.rgba");
        fs::write(out.join(&file), bytes).map_err(|e| e.to_string())?;
        writeln!(
            &mut table,
            "    (engine_core::CropKind::{crop:?}, include_bytes!({file:?})),",
        )
        .unwrap();
    }
    table.push_str("];\npub(crate) const MEAL_SURFACES: &[(Item, &[u8; 1024])] = &[\n");
    for (index, (item, bytes)) in meal_surfaces.into_iter().enumerate() {
        let file = format!("visual-meal-surface-{index}.rgba");
        fs::write(out.join(&file), bytes).map_err(|e| e.to_string())?;
        writeln!(
            &mut table,
            "    (Item::{item:?}, include_bytes!({file:?})),"
        )
        .unwrap();
    }
    table.push_str("];\nconst WORLD_MODELS: &[(BlockState, &[u8])] = &[\n");
    for (index, (state, bytes)) in models.into_iter().enumerate() {
        let file = format!("visual-model-{index}.json");
        fs::write(out.join(&file), bytes).map_err(|e| e.to_string())?;
        writeln!(&mut table, "    ({state}, include_bytes!({file:?})),").unwrap();
    }
    table.push_str("];\npub(crate) const WORLD_TEXTURES: &[(BlockState, &[u8; 1024])] = &[\n");
    for (index, (state, bytes)) in textures.into_iter().enumerate() {
        let file = format!("visual-world-texture-{index}.rgba");
        fs::write(out.join(&file), bytes).map_err(|e| e.to_string())?;
        writeln!(&mut table, "    ({state}, include_bytes!({file:?})),").unwrap();
    }
    table.push_str("];\npub(crate) const WORLD_END_TEXTURES: &[(BlockState, &[u8; 1024])] = &[\n");
    for (index, (state, bytes)) in end_textures.into_iter().enumerate() {
        let file = format!("visual-world-end-{index}.rgba");
        fs::write(out.join(&file), bytes).map_err(|e| e.to_string())?;
        writeln!(&mut table, "    ({state}, include_bytes!({file:?})),").unwrap();
    }
    table.push_str("];\n");
    table.push_str("pub(crate) const FORMED_MODELS: &[(BlockState, [i32; 3], &[u8])] = &[\n");
    for (index, (state, origin, bytes)) in formed_models.into_iter().enumerate() {
        let file = format!("visual-formed-model-{index}.json");
        fs::write(out.join(&file), bytes).map_err(|e| e.to_string())?;
        writeln!(
            &mut table,
            "    ({state}, {origin:?}, include_bytes!({file:?})),"
        )
        .unwrap();
    }
    table.push_str("];\npub(crate) const FORMED_TEXTURES: &[(BlockState, &[u8; 1024])] = &[\n");
    for (index, (state, bytes)) in formed_textures.into_iter().enumerate() {
        let file = format!("visual-formed-texture-{index}.rgba");
        fs::write(out.join(&file), bytes).map_err(|e| e.to_string())?;
        writeln!(&mut table, "    ({state}, include_bytes!({file:?})),").unwrap();
    }
    table.push_str("];\n");
    fs::write(out.join("visual_bindings.rs"), table).map_err(|e| e.to_string())
}

fn record<'a, T>(
    id: &'a str,
    role: &'static str,
    result: Result<T, String>,
    assets: &mut Vec<T>,
    valid: &mut BTreeSet<(&'a str, &'static str)>,
    errors: &mut Vec<String>,
) {
    match result {
        Ok(asset) => {
            assets.push(asset);
            valid.insert((id, role));
        }
        Err(error) => {
            let issue = format!("{id}/{role}: {error}");
            println!("cargo:warning={issue}");
            errors.push(issue);
        }
    }
}

// 26.3 assets/indexes/34.json: minecraft/sounds/random/drink.ogg. Builds are
// offline. The studio can also provide a project recording at engine/audio/drink.ogg.
fn drink_audio(project: &Path, assets: &Path) {
    const HASH: &str = "ed402bb1c240a70fa9eb05fe5eec436c248598f2";
    let cache = project.join("references/minecraft-26.3/assets");
    println!("cargo:rustc-check-cfg=cfg(has_drink_audio)");
    for (directory, name) in [
        (cache.join("world-audio"), format!("{HASH}.ogg")),
        (cache.join("objects"), format!("ed/{HASH}")),
        (assets.join("engine/audio"), "drink.ogg".to_owned()),
    ] {
        if !directory.is_dir() {
            continue;
        }
        println!("cargo:rerun-if-changed={}", directory.display());
        let file = directory.join(&name);
        if file.metadata().is_ok_and(|info| {
            info.is_file()
                && if name == "drink.ogg" {
                    (1..=1024 * 1024).contains(&info.len())
                } else {
                    info.len() == 9167
                }
        }) {
            println!("cargo:rustc-cfg=has_drink_audio");
            println!("cargo:rustc-env=DRINK_AUDIO={}", file.display());
            return;
        }
    }
    println!(
        "cargo:warning=No cached drinking sample. Only a world-audio manifest can supply entity.generic.drink."
    );
}

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest path"));
    let project = manifest
        .ancestors()
        .nth(3)
        .expect("engine checkout must sit beside MC_Pixel_Studio");
    let assets = project
        .join("MC_Pixel_Studio/assets")
        .canonicalize()
        .expect("shared MC_Pixel_Studio/assets is required");
    drink_audio(project, &assets);
    println!("cargo:rustc-env=MC_PIXEL_ASSETS={}", assets.display());
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/block_model.rs");
    println!("cargo:rerun-if-env-changed={PROFILE_VAR}");
    let strict = match env::var(PROFILE_VAR).as_deref().unwrap_or("dev") {
        "dev" => false,
        "playtest" | "t0" => true,
        other => panic!("unknown visual profile {other}"),
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output path"));
    println!("cargo:rerun-if-changed=character_build.rs");
    println!("cargo:rerun-if-changed=src/character_model.rs");
    kitchen_panels(&assets, &out).expect("kitchen panels");
    if let Err(error) = character_build::build(&assets, &out) {
        panic!("character asset check failed:\n{error}");
    }
    if let Err(error) = build_bindings(&assets, &out, strict) {
        panic!("visual asset check failed:\n{error}");
    }
}
