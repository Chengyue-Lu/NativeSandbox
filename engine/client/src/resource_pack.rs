use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{BufReader, Cursor, Read, Seek},
    path::{Path, PathBuf},
};

use engine_core::{
    BlockState, CropKind, block_name,
    content::{
        ACACIA_SAPLING, ANDESITE, APPLE_SAPLING, BARREL, BIRCH_SAPLING, BUSH, CLAY, COAL_BLOCK,
        COARSE_DIRT, COBBLESTONE, COPPER_BLOCK, CORNFLOWER, CRAFTING_TABLE, CROP, DAISY, DANDELION,
        DEGRADED_FARMLAND, DIAMOND_BLOCK, DIRT, FARMLAND, FARMLAND_DAMP, FARMLAND_WET, FERN, FIRE,
        FOUNDATION, FURNACE, FluidKind, GENTIAN, GLASS, GLASS_PANE, GOLD_BLOCK, GRASS, GRAVEL,
        HOPPER, ICE, IRIS, IRON_BLOCK, IRON_ORE, KELP, LEAVES, LOG, MUD, OAK_SAPLING, OBSIDIAN,
        PLANKS, PODZOL, POPLAR_SAPLING, POPPY, RIPE_CROP, SAND, SEA_PICKLE, SEAGRASS, SNOW,
        SNOW_BLOCK, SPONGE, SPRUCE_SAPLING, STONE, TINTED_GLASS, TORCH, TUFF, WET_SPONGE,
        WILD_GRASS, WOOD_SLAB, YOUNG_CROP,
    },
};
use serde_json::Value;
use zip::{ZipArchive, result::ZipError};

use crate::materials::{
    ANIMAL_TILES, BIN_BODY_FACES, BIN_LATCH, BIN_LID_FACES, CRACK_STAGES, CRACK_START, CUBE_FACES,
    ITEM_TILES, LARGE_ICON_BYTES, LARGE_ICON_EDGE, LargeIcons, TILE_BYTES, TILE_EDGE,
    bin_tile_size, bound_icon_items, color_birch_leaves, default_large_icons, default_pixels,
    face_layer, flow_layer, is_item_icon_layer, item_tile, seed_layer, surface_layer, wheat_layer,
};

type PackResult<T> = Result<T, Box<dyn std::error::Error>>;
const MAX_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ENTRY_BYTES: u64 = 1024 * 1024;
const MAX_MODEL_DEPTH: usize = 16;
const MAX_PNG_EDGE: u32 = 256;

pub struct PackSource {
    pub path: PathBuf,
    pub base: Option<PathBuf>,
}

pub struct PackPixels {
    pub pixels: Vec<u8>,
    pub(crate) large_icons: LargeIcons,
    pub models: usize,
    pub surface_animations: Vec<(Vec<u32>, SurfaceAnimation)>,
}

pub struct SurfaceAnimation {
    frames: Vec<[u8; TILE_BYTES]>,
    timeline: Vec<(u64, usize)>,
    duration: u64,
}

impl SurfaceAnimation {
    pub fn at(&self, tick: u64) -> (usize, &[u8; TILE_BYTES]) {
        let offset = tick % self.duration;
        let step = self.timeline.partition_point(|&(end, _)| end <= offset);
        let index = self.timeline[step].1;
        (index, &self.frames[index])
    }
}

impl PackSource {
    pub fn load_default() -> PackResult<PackPixels> {
        let mut archives = [bundled_archive()?];
        bake_pack(&mut archives, 0)
    }

    pub fn load(&self) -> PackResult<PackPixels> {
        let mut archives = vec![open(&self.path)?];
        if let Some(base) = &self.base {
            archives.push(open(base)?);
        }
        let external_archives = archives.len();
        if self.base.is_none() {
            archives.push(bundled_archive()?);
        }
        bake_pack(&mut archives, external_archives)
    }
}

trait ArchiveReader: Read + Seek {}
impl<T: Read + Seek> ArchiveReader for T {}
type VisualArchive = ZipArchive<Box<dyn ArchiveReader>>;

fn bundled_archive() -> PackResult<VisualArchive> {
    let data = visual_bytes!("runtime/default.zip");
    let reader: Box<dyn ArchiveReader> = Box::new(Cursor::new(data.as_slice()));
    Ok(ZipArchive::new(reader)?)
}

fn open(path: &Path) -> PackResult<VisualArchive> {
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_ARCHIVE_BYTES {
        return Err("resource archive exceeds 256 MiB".into());
    }
    let reader: Box<dyn ArchiveReader> = Box::new(BufReader::new(file));
    Ok(ZipArchive::new(reader)?)
}

fn entry<R: Read + Seek>(
    archives: &mut [ZipArchive<R>],
    path: &str,
) -> PackResult<Option<Vec<u8>>> {
    for archive in archives {
        match archive.by_name(path) {
            Ok(file) if file.is_file() && file.size() <= MAX_ENTRY_BYTES => {
                let mut data = Vec::new();
                file.take(MAX_ENTRY_BYTES + 1).read_to_end(&mut data)?;
                if data.len() as u64 > MAX_ENTRY_BYTES {
                    return Err(format!("resource entry too large: {path}").into());
                }
                return Ok(Some(data));
            }
            Ok(_) => return Err(format!("unsupported resource entry: {path}").into()),
            Err(ZipError::FileNotFound) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(None)
}

fn required<R: Read + Seek>(archives: &mut [ZipArchive<R>], path: &str) -> PackResult<Vec<u8>> {
    entry(archives, path)?.ok_or_else(|| format!("missing resource: {path}").into())
}

fn asset_path(location: &str, kind: &str, default: &str, extension: &str) -> PackResult<String> {
    let (namespace, name) = location.split_once(':').unwrap_or(("minecraft", location));
    let valid = |part: &str| {
        !part.is_empty()
            && part != ".."
            && part != "."
            && part
                .bytes()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || b"._-".contains(&ch))
    };
    if !valid(namespace) || !name.split('/').all(valid) {
        return Err(format!("invalid resource location: {location}").into());
    }
    let prefix = if name.contains('/') { "" } else { default };
    Ok(format!(
        "assets/{namespace}/{kind}/{prefix}{name}.{extension}"
    ))
}

#[derive(Default)]
struct Model {
    textures: BTreeMap<String, String>,
    elements: Vec<Value>,
}

fn model<R: Read + Seek>(
    archives: &mut [ZipArchive<R>],
    location: &str,
    depth: usize,
) -> PackResult<Model> {
    if depth == MAX_MODEL_DEPTH {
        return Err("resource model inheritance exceeds 16 levels".into());
    }
    let path = asset_path(location, "models", "block/", "json")?;
    let json: Value = serde_json::from_slice(&required(archives, &path)?)?;
    let mut inherited = match json["parent"].as_str() {
        Some(parent) => model(archives, parent, depth + 1)?,
        None => Model::default(),
    };
    if let Some(textures) = json["textures"].as_object() {
        for (name, value) in textures {
            let name_value = value.as_str().ok_or("invalid model texture reference")?;
            inherited.textures.insert(name.clone(), name_value.into());
        }
    }
    if let Some(elements) = json["elements"].as_array() {
        inherited.elements.clone_from(elements);
    }
    Ok(inherited)
}

fn texture_name<'a>(mut location: &'a str, model: &'a Model) -> PackResult<&'a str> {
    for _ in 0..MAX_MODEL_DEPTH {
        let Some(name) = location.strip_prefix('#') else {
            return Ok(location);
        };
        location = model
            .textures
            .get(name)
            .ok_or_else(|| format!("undefined model texture {name}"))?;
    }
    Err("resource texture references exceed 16 levels".into())
}

pub(crate) struct Png {
    pub width: usize,
    pub pixels: Vec<[u8; 4]>,
    height: usize,
}

fn png(bytes: &[u8]) -> PackResult<Png> {
    decode_png(bytes, |width, height| {
        if width == 0
            || width > MAX_PNG_EDGE
            || height == 0
            || height > TILE_EDGE * 64
            || u64::from(width) * u64::from(height) > u64::from(MAX_PNG_EDGE).pow(2)
        {
            return Err("resource PNG exceeds the sample dimensions");
        }
        Ok(())
    })
}

pub(crate) fn decode_png(
    bytes: &[u8],
    validate_size: impl FnOnce(u32, u32) -> Result<(), &'static str>,
) -> PackResult<Png> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits {
        bytes: 4 * 1024 * 1024,
    });
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info()?;
    let size = reader.info().size();
    validate_size(size.0, size.1)?;
    let mut bytes = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or("PNG output size overflow")?
    ];
    let frame = reader.next_frame(&mut bytes)?;
    let pixels = bytes[..frame.buffer_size()]
        .chunks_exact(frame.color_type.samples())
        .map(|chunk| match *chunk {
            [r, g, b, a] => [r, g, b, a],
            [r, g, b] => [r, g, b, 255],
            [gray, a] => [gray, gray, gray, a],
            [gray] => [gray, gray, gray, 255],
            _ => unreachable!("PNG decoder expands indexed colors"),
        })
        .collect();
    Ok(Png {
        width: size.0 as usize,
        height: size.1 as usize,
        pixels,
    })
}

fn tint<R: Read + Seek>(archives: &mut [ZipArchive<R>], foliage: bool) -> PackResult<[u8; 4]> {
    let name = if foliage { "foliage" } else { "grass" };
    let path = format!("assets/minecraft/textures/colormap/{name}.png");
    let Some(bytes) = entry(archives, &path)? else {
        return Ok([255; 4]);
    };
    let colors = png(&bytes)?;
    // Fixed temperate sample. The simulation has no per-position climate lookup.
    let x = colors.width * 50 / 256;
    let y = colors.height * 173 / 256;
    Ok(colors.pixels[y * colors.width + x])
}

fn fluid_surface<R: Read + Seek>(
    archives: &mut [ZipArchive<R>],
    kind: FluidKind,
) -> PackResult<Option<SurfaceAnimation>> {
    let (path, tint) = match kind {
        FluidKind::Water => (
            "assets/minecraft/textures/block/water_still.png",
            [63, 118, 228],
        ),
        FluidKind::Lava => (
            "assets/minecraft/textures/block/lava_still.png",
            [255, 255, 255],
        ),
    };
    surface_animation(archives, path, tint)
}

fn surface_animation<R: Read + Seek>(
    archives: &mut [ZipArchive<R>],
    path: &str,
    tint: [u16; 3],
) -> PackResult<Option<SurfaceAnimation>> {
    let Some(bytes) = entry(archives, path)? else {
        return Ok(None);
    };
    let strip = png(&bytes)?;
    let edge = TILE_EDGE as usize;
    if !matches!(strip.width, 16 | 32) || !strip.height.is_multiple_of(strip.width) {
        return Err(format!(
            "animated texture requires a vertical strip of 16×16 or 32×32 frames: {path}"
        )
        .into());
    }
    let meta: Value = entry(archives, &format!("{path}.mcmeta"))?
        .map(|bytes| serde_json::from_slice(&bytes))
        .transpose()?
        .unwrap_or(Value::Null);
    let animation = &meta["animation"];
    if animation["interpolate"].as_bool() == Some(true) {
        return Err(
            format!("interpolated texture animation is outside this profile: {path}").into(),
        );
    }
    let default_time = animation["frametime"].as_u64().unwrap_or(1);
    let frames: Vec<[u8; TILE_BYTES]> = strip
        .pixels
        .chunks_exact(strip.width * strip.width)
        .map(|tile| {
            let mut bytes = [0; TILE_BYTES];
            for (pixel, out) in bytes.chunks_exact_mut(4).enumerate() {
                let x = pixel % edge * strip.width / edge;
                let y = pixel / edge * strip.width / edge;
                let [r, g, b, a] = tile[y * strip.width + x];
                for (dst, (channel, tint)) in out.iter_mut().zip([r, g, b].into_iter().zip(tint)) {
                    *dst = (u16::from(channel) * tint / 255) as u8;
                }
                out[3] = a;
            }
            bytes
        })
        .collect();
    let mut duration = 0;
    let mut timeline = Vec::new();
    let mut append = |index: u64, time: u64| -> PackResult<()> {
        if index >= frames.len() as u64 || !(1..=1_000).contains(&time) || timeline.len() >= 256 {
            return Err(format!(
                "invalid texture animation frame index, duration or count: {path}"
            )
            .into());
        }
        duration += time;
        timeline.push((duration, index as usize));
        Ok(())
    };
    if let Some(sequence) = animation["frames"].as_array() {
        for frame in sequence {
            let index = frame
                .as_u64()
                .or_else(|| frame["index"].as_u64())
                .ok_or("invalid animated fluid frame")?;
            append(index, frame["time"].as_u64().unwrap_or(default_time))?;
        }
    } else {
        for index in 0..frames.len() {
            append(index as u64, default_time)?;
        }
    }
    if timeline.is_empty() {
        return Err(format!("fluid animation has no frames: {path}").into());
    }
    Ok(Some(SurfaceAnimation {
        frames,
        timeline,
        duration,
    }))
}

fn composite(under: &mut [u8; 4], over: [u8; 4]) {
    let alpha = u32::from(over[3]) * 255;
    let behind = u32::from(under[3]) * (255 - u32::from(over[3]));
    let total = alpha + behind;
    for channel in 0..3 {
        under[channel] = ((u32::from(over[channel]) * alpha + u32::from(under[channel]) * behind)
            / total.max(1)) as u8;
    }
    under[3] = (total / 255) as u8;
}

fn cube<R: Read + Seek>(
    archives: &mut [ZipArchive<R>],
    model: &Model,
    foliage: bool,
) -> PackResult<[[[u8; 4]; TILE_BYTES / 4]; 6]> {
    let mut tiles = [[[0; 4]; TILE_BYTES / 4]; 6];
    let mut covered = [false; 6];
    let mut decoded = BTreeMap::new();
    let mut color = None;
    for element in &model.elements {
        if element["from"] != serde_json::json!([0, 0, 0])
            || element["to"] != serde_json::json!([16, 16, 16])
            || !element["rotation"].is_null()
        {
            return Err("resource model must use full cube elements in this profile".into());
        }
        for (index, &(name, _)) in CUBE_FACES.iter().enumerate() {
            let face = &element["faces"][name];
            if face.is_null() {
                continue;
            }
            if face["rotation"].as_u64().unwrap_or(0) != 0
                || (!face["uv"].is_null() && face["uv"] != serde_json::json!([0, 0, 16, 16]))
            {
                return Err("rotated or cropped model UV is outside this profile".into());
            }
            let reference = face["texture"]
                .as_str()
                .ok_or("missing cube face texture")?;
            let texture = texture_name(reference, model)?;
            if !decoded.contains_key(texture) {
                let path = asset_path(texture, "textures", "block/", "png")?;
                let image = png(&required(archives, &path)?)?;
                if image.width != TILE_EDGE as usize || image.height != TILE_EDGE as usize {
                    return Err(format!("profile needs a 16×16 static texture: {path}").into());
                }
                decoded.insert(texture, image.pixels);
            }
            let multiplier = if face["tintindex"].as_u64() == Some(0) {
                match color {
                    Some(color) => color,
                    None => *color.insert(tint(archives, foliage)?),
                }
            } else {
                [255; 4]
            };
            for (pixel, &texel) in tiles[index].iter_mut().zip(&decoded[texture]) {
                let mut texel = texel;
                for channel in 0..3 {
                    texel[channel] =
                        (u16::from(texel[channel]) * u16::from(multiplier[channel]) / 255) as u8;
                }
                composite(pixel, texel);
            }
            covered[index] = true;
        }
    }
    if covered.into_iter().all(std::convert::identity) {
        Ok(tiles)
    } else {
        Err("resource model must define all six cube faces".into())
    }
}

fn bake_bin_atlas<R: Read + Seek>(
    archives: &mut [ZipArchive<R>],
    pixels: &mut [u8],
) -> PackResult<()> {
    let path = "assets/minecraft/textures/entity/chest/normal.png";
    let Some(bytes) = entry(archives, path)? else {
        return Ok(());
    };
    let image = png(&bytes)?;
    if image.width != image.height || !image.width.is_multiple_of(64) {
        return Err(
            format!("chest texture requires a square multiple of 64 pixels: {path}").into(),
        );
    }
    let scale = image.width / 64;
    let faces = |top_y, side_y, side_height| {
        [
            ([14, top_y, 14, 14], false),
            ([28, top_y, 14, 14], false),
            ([42, side_y, 14, side_height], true),
            ([14, side_y, 14, side_height], true),
            ([28, side_y, 14, side_height], true),
            ([0, side_y, 14, side_height], true),
        ]
    };
    let regions = BIN_BODY_FACES
        .into_iter()
        .zip(faces(19, 33, 10))
        .chain(BIN_LID_FACES.into_iter().zip(faces(0, 14, 5)))
        .chain([(BIN_LATCH, ([4, 1, 2, 4], true))]);
    for (layer, ([u, v, width, height], flip_y)) in regions {
        let edge = TILE_EDGE as usize;
        debug_assert_eq!(bin_tile_size(layer), [width, height]);
        let offset = layer as usize * TILE_BYTES;
        for y in 0..height {
            let row = if flip_y { height - 1 - y } else { y };
            for x in 0..width {
                let sx = (u + x) * scale + scale / 2;
                let sy = (v + row) * scale + scale / 2;
                let target = offset + (y * edge + x) * 4;
                pixels[target..target + 4].copy_from_slice(&image.pixels[sy * image.width + sx]);
            }
        }
    }
    Ok(())
}

fn bake_pack<R: Read + Seek>(
    archives: &mut [ZipArchive<R>],
    external_archives: usize,
) -> PackResult<PackPixels> {
    let mut pixels = default_pixels();
    let mut large_icons = default_large_icons();
    let mut models = 0;
    for (state, name, variant, lit) in [
        (STONE, "stone", "", false),
        (ANDESITE, "andesite", "", false),
        (TUFF, "tuff", "", false),
        (COBBLESTONE, "cobblestone", "", false),
        (OBSIDIAN, "obsidian", "", false),
        (IRON_ORE, "iron_ore", "", false),
        (DIRT, "dirt", "", false),
        (GRASS, "grass_block", "snowy=false", false),
        (LOG, "oak_log", "axis=y", false),
        (LEAVES, "oak_leaves", "", false),
        (PLANKS, "oak_planks", "", false),
        (SAND, "sand", "", false),
        (FURNACE, "furnace", "facing=north,lit=false", false),
        (FURNACE, "furnace", "facing=north,lit=true", true),
    ] {
        let path = format!("assets/minecraft/blockstates/{name}.json");
        let Some(bytes) = entry(archives, &path)? else {
            continue;
        };
        let state_file: Value = serde_json::from_slice(&bytes)?;
        let variant = state_file["variants"]
            .get(variant)
            .ok_or_else(|| format!("missing blockstate variant in {path}: {variant:?}"))?;
        let variant = variant
            .as_array()
            .map_or(Some(variant), |variants| variants.first())
            .ok_or("empty blockstate variant list")?;
        if ["x", "y"]
            .into_iter()
            .any(|axis| variant[axis].as_i64().unwrap_or(0) != 0)
        {
            return Err(format!("rotated model in canonical resource sample: {path}").into());
        }
        let location = variant["model"]
            .as_str()
            .ok_or("missing blockstate model")?;
        let model = model(archives, location, 0)?;
        let tiles = cube(archives, &model, state == LEAVES)?;
        for (&(_, normal), tile) in CUBE_FACES.iter().zip(tiles) {
            if lit && normal != [0, 0, -1] {
                continue;
            }
            let start = surface_layer(state, normal, lit) as usize * TILE_BYTES;
            pixels[start..start + TILE_BYTES].copy_from_slice(tile.as_flattened());
        }
        models += 1;
    }
    if models == 0 {
        return Err("resource archive has no supported cube models; add a base archive for texture-only packs".into());
    }
    bake_bin_atlas(archives, &mut pixels)?;
    bake_direct_tiles(archives, external_archives, &mut pixels, &mut large_icons)?;
    color_birch_leaves(&mut pixels);
    bake_farmland_tones(&mut pixels);
    bake_animal_skins(
        archives,
        external_archives,
        &mut pixels[ANIMAL_TILES as usize * TILE_BYTES..],
    )?;
    let mut surface_animations = Vec::new();
    for kind in [FluidKind::Water, FluidKind::Lava] {
        if let Some(animation) = fluid_surface(archives, kind)? {
            let layers = kind
                .flow_states()
                .iter()
                .copied()
                .chain([kind.source()])
                .flat_map(|state| [0, 1, -1].map(|normal_y| face_layer(state, normal_y)))
                .collect();
            surface_animations.push((layers, animation));
        }
        let (path, tint) = match kind {
            FluidKind::Water => (
                "assets/minecraft/textures/block/water_flow.png",
                [63, 118, 228],
            ),
            FluidKind::Lava => ("assets/minecraft/textures/block/lava_flow.png", [255; 3]),
        };
        if let Some(animation) = surface_animation(archives, path, tint)? {
            surface_animations.push((vec![flow_layer(kind)], animation));
        }
    }
    if let Some(animation) = surface_animation(
        archives,
        "assets/minecraft/textures/block/fire_0.png",
        [255; 3],
    )? {
        surface_animations.push((vec![face_layer(FIRE, 0)], animation));
    }
    Ok(PackPixels {
        pixels,
        large_icons,
        models,
        surface_animations,
    })
}

fn bake_farmland_tones(pixels: &mut [u8]) {
    let top = |state| face_layer(state, 1) as usize * TILE_BYTES;
    let (dry, damp, wet) = (top(FARMLAND), top(FARMLAND_DAMP), top(FARMLAND_WET));
    for offset in 0..TILE_BYTES {
        let a = u16::from(pixels[dry + offset]);
        let b = u16::from(pixels[wet + offset]);
        pixels[damp + offset] = ((a + b) / 2) as u8;
    }
    for (source, level) in [(dry, 0), (damp, 1), (wet, 4)] {
        let target = top(DEGRADED_FARMLAND + level);
        for offset in (0..TILE_BYTES).step_by(4) {
            let tint = [207_u16, 199, 191];
            for channel in 0..3 {
                let base = u16::from(pixels[source + offset + channel]);
                pixels[target + offset + channel] = ((base * 3 + tint[channel]) / 4) as u8;
            }
            pixels[target + offset + 3] = pixels[source + offset + 3];
        }
    }
}

pub(crate) fn bake_project_animals(pixels: &mut [u8]) {
    bake_animal_skins::<Cursor<&[u8]>>(&mut [], 0, pixels)
        .expect("shared project animal textures match their face layouts");
}

fn bake_animal_skins<R: Read + Seek>(
    archives: &mut [ZipArchive<R>],
    external_archives: usize,
    pixels: &mut [u8],
) -> PackResult<()> {
    use crate::animal_art::{SKIN_PARTS, project_skin, rectangles};
    let mut sheets = BTreeMap::new();
    let edge = TILE_EDGE as usize;
    for (index, &part) in SKIN_PARTS.iter().enumerate() {
        let sheet = match sheets.entry(part.texture) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(slot) => {
                let (external, base) = archives.split_at_mut(external_archives);
                let sheet = if let Some(bytes) = entry(external, part.texture)? {
                    Some(png(&bytes)?)
                } else if let Some(bytes) = project_skin(part.texture) {
                    Some(png(bytes)?)
                } else {
                    entry(base, part.texture)?
                        .map(|bytes| png(&bytes))
                        .transpose()?
                };
                slot.insert(sheet)
            }
        };
        let Some(sheet) = sheet else {
            continue;
        };
        for (face, [u, v, width, height]) in rectangles(part).into_iter().enumerate() {
            let start = (index * 6 + face) * TILE_BYTES;
            let tile = &mut pixels[start..start + TILE_BYTES];
            if width == 0 || height == 0 {
                tile.fill(0);
                continue;
            }
            if u + width > sheet.width || v + height > sheet.height {
                return Err(format!(
                    "Animal texture is smaller than its face layout: {}",
                    part.texture
                )
                .into());
            }
            for (at, color) in tile.chunks_exact_mut(4).enumerate() {
                let (x, y) = (at % edge, at / edge);
                let (x, y) = if part.sideways && matches!(face, 0 | 1 | 2 | 4) {
                    (y, edge - 1 - x)
                } else {
                    (x, y)
                };
                let source = (v + y * height / edge) * sheet.width + u + x * width / edge;
                color.copy_from_slice(&sheet.pixels[source]);
            }
        }
    }
    Ok(())
}

fn bake_direct_tiles<R: Read + Seek>(
    archives: &mut [ZipArchive<R>],
    external_archives: usize,
    pixels: &mut [u8],
    large_icons: &mut LargeIcons,
) -> PackResult<()> {
    const TEXTURES: &[(BlockState, [&str; 3])] = &[
        (
            HOPPER,
            [
                "block/hopper_outside",
                "block/hopper_top",
                "block/hopper_inside",
            ],
        ),
        (
            FOUNDATION,
            ["block/bedrock", "block/bedrock", "block/bedrock"],
        ),
        (
            COARSE_DIRT,
            [
                "block/coarse_dirt",
                "block/coarse_dirt",
                "block/coarse_dirt",
            ],
        ),
        (
            PODZOL,
            ["block/podzol_side", "block/podzol_top", "block/dirt"],
        ),
        (MUD, ["block/mud", "block/mud", "block/mud"]),
        (GRAVEL, ["block/gravel", "block/gravel", "block/gravel"]),
        (
            WILD_GRASS,
            [
                "block/short_grass",
                "block/short_grass",
                "block/short_grass",
            ],
        ),
        (FERN, ["block/fern", "block/fern", "block/fern"]),
        (BUSH, ["block/bush", "block/bush", "block/bush"]),
        (
            WOOD_SLAB,
            ["block/oak_planks", "block/oak_planks", "block/oak_planks"],
        ),
        (
            COAL_BLOCK,
            ["block/coal_block", "block/coal_block", "block/coal_block"],
        ),
        (
            IRON_BLOCK,
            ["block/iron_block", "block/iron_block", "block/iron_block"],
        ),
        (
            COPPER_BLOCK,
            [
                "block/copper_block",
                "block/copper_block",
                "block/copper_block",
            ],
        ),
        (
            GOLD_BLOCK,
            ["block/gold_block", "block/gold_block", "block/gold_block"],
        ),
        (
            DIAMOND_BLOCK,
            [
                "block/diamond_block",
                "block/diamond_block",
                "block/diamond_block",
            ],
        ),
        (GLASS, ["block/glass", "block/glass", "block/glass"]),
        (
            TINTED_GLASS,
            [
                "block/tinted_glass",
                "block/tinted_glass",
                "block/tinted_glass",
            ],
        ),
        (CLAY, ["block/clay", "block/clay", "block/clay"]),
        (
            GLASS_PANE,
            [
                "block/glass",
                "block/glass_pane_top",
                "block/glass_pane_top",
            ],
        ),
        (
            BARREL,
            [
                "block/barrel_side",
                "block/barrel_top",
                "block/barrel_bottom",
            ],
        ),
        (SPONGE, ["block/sponge", "block/sponge", "block/sponge"]),
        (
            WET_SPONGE,
            ["block/wet_sponge", "block/wet_sponge", "block/wet_sponge"],
        ),
        (
            SEAGRASS,
            ["block/seagrass", "block/seagrass", "block/seagrass"],
        ),
        (
            SEA_PICKLE,
            ["item/sea_pickle", "item/sea_pickle", "item/sea_pickle"],
        ),
        (SNOW, ["block/snow", "block/snow", "block/snow"]),
        (SNOW_BLOCK, ["block/snow", "block/snow", "block/snow"]),
        (ICE, ["block/ice", "block/ice", "block/ice"]),
        (TORCH, ["block/torch", "block/torch", "block/torch"]),
        (FARMLAND, ["block/dirt", "block/farmland", "block/dirt"]),
        (
            FARMLAND_WET,
            ["block/dirt", "block/farmland_moist", "block/dirt"],
        ),
        (
            CROP,
            [
                "block/wheat_stage0",
                "block/wheat_stage0",
                "block/wheat_stage0",
            ],
        ),
        (
            YOUNG_CROP,
            [
                "block/wheat_stage4",
                "block/wheat_stage4",
                "block/wheat_stage4",
            ],
        ),
        (
            RIPE_CROP,
            [
                "block/wheat_stage7",
                "block/wheat_stage7",
                "block/wheat_stage7",
            ],
        ),
    ];
    let mut default_textures = BTreeMap::new();
    let mut explicit_textures = BTreeMap::new();
    let grass_tint = tint(archives, false)?;
    let bound_layers: BTreeSet<_> = bound_icon_items()
        .filter_map(item_tile)
        .chain(
            crate::visual_assets::SEED_ICONS
                .iter()
                .map(|&(crop, _)| seed_layer(crop)),
        )
        .chain(
            crate::visual_assets::WORLD_TEXTURES
                .iter()
                .filter_map(|&(state, _)| {
                    (state == APPLE_SAPLING || engine_core::crop_stage_for_block(state).is_some())
                        .then(|| face_layer(state, 0))
                }),
        )
        .collect();
    let mut bake = |layer: u32, name: &str, color: [u8; 4]| -> PackResult<()> {
        // The atlas already contains bound project art. Only explicit packs can replace it.
        let (cache, sources) = if bound_layers.contains(&layer) {
            (&mut explicit_textures, &mut archives[..external_archives])
        } else {
            (&mut default_textures, &mut *archives)
        };
        if !cache.contains_key(name) {
            let path = asset_path(name, "textures", "block/", "png")?;
            let image = entry(sources, &path)?
                .map(|bytes| png(&bytes))
                .transpose()?;
            cache.insert(name.to_owned(), image);
        }
        let Some(image) = &cache[name] else {
            return Ok(());
        };
        if image.height < image.width {
            return Err(format!("texture has no square frame: {name}").into());
        }
        if is_item_icon_layer(layer) {
            if image.width == LARGE_ICON_EDGE as usize && image.height == LARGE_ICON_EDGE as usize {
                let mut icon = Box::new([0; LARGE_ICON_BYTES]);
                for (target, rgba) in icon.chunks_exact_mut(4).zip(&image.pixels) {
                    target.copy_from_slice(rgba);
                }
                large_icons.insert(layer, icon);
                return Ok(());
            }
            large_icons.remove(&layer);
        }
        let edge = TILE_EDGE as usize;
        let start = layer as usize * TILE_BYTES;
        for (index, output) in pixels[start..start + TILE_BYTES]
            .chunks_exact_mut(4)
            .enumerate()
        {
            let x = (index % edge) * image.width / edge;
            let y = (index / edge) * image.width / edge;
            let rgba = image.pixels[y * image.width + x];
            for (channel, target) in output.iter_mut().enumerate() {
                *target = (u16::from(rgba[channel]) * u16::from(color[channel]) / 255) as u8;
            }
        }
        Ok(())
    };
    for stage in 0..CRACK_STAGES {
        bake(
            CRACK_START + stage,
            &format!("block/destroy_stage_{stage}"),
            [255; 4],
        )?;
    }
    for stage in 0..8 {
        bake(
            wheat_layer(stage),
            &format!("block/wheat_stage{stage}"),
            [255; 4],
        )?;
    }
    for &(state, textures) in TEXTURES {
        let color = if matches!(state, WILD_GRASS | FERN | BUSH | SEAGRASS) {
            grass_tint
        } else {
            [255; 4]
        };
        for (normal_y, texture) in [0, 1, -1].into_iter().zip(textures) {
            bake(face_layer(state, normal_y), texture, color)?;
        }
    }
    for (_, normal) in CUBE_FACES {
        let texture = match normal {
            [0, 1, 0] => "block/crafting_table_top",
            [0, -1, 0] => "block/oak_planks",
            [0, 0, -1] | [1, 0, 0] => "block/crafting_table_front",
            _ => "block/crafting_table_side",
        };
        bake(
            surface_layer(CRAFTING_TABLE, normal, false),
            texture,
            [255; 4],
        )?;
    }
    for &(item, name, _) in ITEM_TILES {
        let layer = item_tile(item).expect("listed items have a tile");
        bake(layer, &format!("item/{name}"), [255; 4])?;
        bake(layer, &format!("sandbox:item/{name}"), [255; 4])?;
    }
    for item in
        bound_icon_items().filter(|item| !ITEM_TILES.iter().any(|&(known, _, _)| known == *item))
    {
        let (namespace, name) = item.id().split_once(':').expect("registered item ID");
        bake(
            item_tile(item).expect("bound item layer"),
            &format!("{namespace}:item/{name}"),
            [255; 4],
        )?;
    }
    for (state, name) in [
        (DANDELION, Some("dandelion")),
        (POPPY, Some("poppy")),
        (DAISY, Some("oxeye_daisy")),
        (CORNFLOWER, Some("cornflower")),
        (IRIS, None),
        (GENTIAN, None),
        (OAK_SAPLING, Some("oak_sapling")),
        (BIRCH_SAPLING, Some("birch_sapling")),
        (SPRUCE_SAPLING, Some("spruce_sapling")),
        (POPLAR_SAPLING, Some("poplar_sapling")),
        (ACACIA_SAPLING, Some("acacia_sapling")),
        (APPLE_SAPLING, Some("oak_sapling")),
        (KELP, Some("kelp")),
    ] {
        let layer = face_layer(state, 0);
        if let Some(name) = name {
            bake(layer, &format!("block/{name}"), [255; 4])?;
        }
        let id = block_name(state).unwrap().split_once(':').unwrap().1;
        bake(layer, &format!("sandbox:block/{id}"), [255; 4])?;
    }
    for crop in CropKind::ALL {
        let states = crop.blocks();
        let name = block_name(states[0])
            .unwrap()
            .strip_prefix("sandbox:wild_")
            .unwrap();
        let vanilla = match crop {
            CropKind::Wheat => Some((
                [
                    "wheat_stage7",
                    "wheat_stage0",
                    "wheat_stage4",
                    "wheat_stage7",
                ],
                "wheat_seeds",
            )),
            CropKind::Potato => Some((
                [
                    "potatoes_stage3",
                    "potatoes_stage0",
                    "potatoes_stage1",
                    "potatoes_stage3",
                ],
                "potato",
            )),
            CropKind::Carrot => Some((
                [
                    "carrots_stage3",
                    "carrots_stage0",
                    "carrots_stage1",
                    "carrots_stage3",
                ],
                "carrot",
            )),
            CropKind::Watermelon => Some((
                [
                    "attached_melon_stem",
                    "melon_stem",
                    "melon_stem",
                    "attached_melon_stem",
                ],
                "melon_seeds",
            )),
            CropKind::WhiteMushroom => Some((["brown_mushroom"; 4], "")),
            _ => None,
        };
        if let Some((textures, seed)) = vanilla {
            let tint = if crop == CropKind::Watermelon {
                grass_tint
            } else {
                [255; 4]
            };
            for (state, texture) in states.into_iter().zip(textures) {
                bake(face_layer(state, 0), &format!("block/{texture}"), tint)?;
            }
            let seed_texture = if seed.is_empty() {
                "block/brown_mushroom".into()
            } else {
                format!("item/{seed}")
            };
            bake(seed_layer(crop), &seed_texture, [255; 4])?;
        }
        for state in states {
            let id = block_name(state).unwrap().split_once(':').unwrap().1;
            bake(
                face_layer(state, 0),
                &format!("sandbox:block/{id}"),
                [255; 4],
            )?;
        }
        bake(
            seed_layer(crop),
            &format!("sandbox:item/{name}_seeds"),
            [255; 4],
        )?;
    }
    let melon = CropKind::Watermelon.cultivated_block(7);
    let rind = [209, 227, 207, 255];
    bake(face_layer(melon, 1), "block/melon_top", rind)?;
    bake(face_layer(melon, -1), "block/melon_side", rind)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn archive(entries: &[(&str, &[u8])]) -> ZipArchive<Cursor<Vec<u8>>> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for &(path, bytes) in entries {
            writer
                .start_file(path, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        ZipArchive::new(writer.finish().unwrap()).unwrap()
    }

    fn image(color: [u8; 4]) -> Vec<u8> {
        square_image(TILE_EDGE, color)
    }

    fn square_image(edge: u32, color: [u8; 4]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, edge, edge);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&color.repeat((edge * edge) as usize))
            .unwrap();
        bytes
    }

    #[test]
    fn agriculture_tiles_keep_vanilla_flowers_and_use_distinct_seed_and_crop_overlays() {
        let flower = [210, 150, 30, 245];
        let seed = [164, 79, 55, 143];
        let wild = [31, 90, 44, 255];
        let mut sources = [archive(&[
            (
                "assets/minecraft/textures/block/dandelion.png",
                &image(flower),
            ),
            (
                "assets/sandbox/textures/item/tomato_seeds.png",
                &image(seed),
            ),
            (
                "assets/sandbox/textures/block/wild_tomato.png",
                &image(wild),
            ),
        ])];
        let mut pixels = default_pixels();
        bake_direct_tiles(&mut sources, 1, &mut pixels, &mut LargeIcons::new()).unwrap();
        let pixel = |layer| {
            let start = layer as usize * TILE_BYTES;
            &pixels[start..start + 4]
        };
        assert_eq!(pixel(face_layer(DANDELION, 0)), flower);
        assert_eq!(pixel(seed_layer(CropKind::Tomato)), seed);
        assert_ne!(pixel(seed_layer(CropKind::Wheat)), seed);
        assert_eq!(pixel(face_layer(CropKind::Tomato.blocks()[0], 0)), wild);
    }

    #[test]
    fn shared_seed_icons_follow_seed_lines_when_baking_the_default_pack() {
        use engine_core::{SeedLine, content::Stack};

        let atlas = PackSource::load_default().unwrap();
        let tile = |stack| {
            let start = crate::materials::stack_sprite(stack).unwrap() as usize * TILE_BYTES;
            &atlas.pixels[start..start + TILE_BYTES]
        };
        for &(state, rgba) in crate::visual_assets::WORLD_TEXTURES {
            if state == APPLE_SAPLING || engine_core::crop_stage_for_block(state).is_some() {
                let start = face_layer(state, 0) as usize * TILE_BYTES;
                assert_eq!(&atlas.pixels[start..start + TILE_BYTES], rgba);
            }
        }
        for &(crop, seed) in crate::visual_assets::SEED_ICONS {
            assert_eq!(tile(Stack::seeds(SeedLine::standard(crop), 1)), seed);
            assert_ne!(tile(Stack::new(crop.produce(), 1)), seed);
        }
    }

    #[test]
    fn model_inheritance_keeps_stone_cobblestone_and_iron_ore_distinct_after_an_override() {
        let base = image([11, 22, 33, 255]);
        let override_color = [79, 104, 39, 255];
        let overlay = image(override_color);
        let faces: serde_json::Map<_, _> = CUBE_FACES
            .iter()
            .map(|&(name, _)| (name.to_string(), serde_json::json!({"texture": "#face"})))
            .collect();
        let parent = serde_json::to_vec(&serde_json::json!({
            "elements": [{"from":[0,0,0], "to":[16,16,16], "faces":faces}]
        }))
        .unwrap();
        let state = br#"{"variants":{"":{"model":"minecraft:block/cube_color"}}}"#;
        let child = br#"{"parent":"block/cube_fixture","textures":{"face":"block/color"}}"#;
        let cobble_state = br#"{"variants":{"":{"model":"minecraft:block/cobble_fixture"}}}"#;
        let cobble_model =
            br#"{"parent":"block/cube_fixture","textures":{"face":"block/cobblestone"}}"#;
        let cobble_color = [82, 71, 54, 255];
        let cobble = image(cobble_color);
        let ore_state = br#"{"variants":{"":{"model":"minecraft:block/iron_fixture"}}}"#;
        let ore_model = br#"{"parent":"block/cube_fixture","textures":{"face":"block/iron_ore"}}"#;
        let ore_color = [154, 111, 93, 255];
        let ore = image(ore_color);
        let texture_path = "assets/minecraft/textures/block/color.png";
        let cow_color = [51, 112, 141, 255];
        let cow = square_image(64, cow_color);
        let mut sources = [
            archive(&[
                (texture_path, &overlay),
                (
                    "assets/minecraft/textures/entity/cow/cow_temperate.png",
                    &cow,
                ),
                (
                    "assets/minecraft/textures/block/destroy_stage_0.png",
                    &overlay,
                ),
            ]),
            archive(&[
                ("assets/minecraft/blockstates/stone.json", state),
                ("assets/minecraft/models/block/cube_color.json", child),
                ("assets/minecraft/models/block/cube_fixture.json", &parent),
                (texture_path, &base),
                (
                    "assets/minecraft/blockstates/cobblestone.json",
                    cobble_state,
                ),
                (
                    "assets/minecraft/models/block/cobble_fixture.json",
                    cobble_model,
                ),
                ("assets/minecraft/textures/block/cobblestone.png", &cobble),
                ("assets/minecraft/blockstates/iron_ore.json", ore_state),
                ("assets/minecraft/models/block/iron_fixture.json", ore_model),
                ("assets/minecraft/textures/block/iron_ore.png", &ore),
            ]),
        ];
        let baked = bake_pack(&mut sources, 2).unwrap();
        assert_eq!(baked.models, 3);
        let fallback = default_pixels();
        let wildlife_face = |part| crate::materials::animal_tile(part) as usize * TILE_BYTES;
        use crate::animal_art::AnimalPart::{CowBody, SheepHead};
        let cow_start = wildlife_face(CowBody);
        let sheep_start = wildlife_face(SheepHead);
        assert_eq!(&baked.pixels[cow_start..cow_start + 4], &cow_color);
        assert_ne!(&fallback[cow_start..cow_start + 4], &cow_color);
        assert_eq!(
            &fallback[sheep_start..sheep_start + TILE_BYTES],
            &baked.pixels[sheep_start..sheep_start + TILE_BYTES]
        );
        let crack = CRACK_START as usize * TILE_BYTES;
        assert_eq!(&baked.pixels[crack..crack + 4], &override_color);
        for &(_, normal) in &CUBE_FACES {
            let layer = surface_layer(STONE, normal, false) as usize;
            assert_eq!(
                &baked.pixels[layer * TILE_BYTES..layer * TILE_BYTES + 4],
                &override_color
            );
            let cobble_layer = surface_layer(COBBLESTONE, normal, false) as usize;
            assert_ne!(layer, cobble_layer);
            assert_eq!(
                &baked.pixels[cobble_layer * TILE_BYTES..cobble_layer * TILE_BYTES + 4],
                &cobble_color
            );
            let ore_layer = surface_layer(IRON_ORE, normal, false) as usize;
            assert_eq!(
                &baked.pixels[ore_layer * TILE_BYTES..ore_layer * TILE_BYTES + 4],
                &ore_color
            );
        }
    }

    #[test]
    fn item_overrides_keep_native_32_texels_and_can_return_to_16() {
        use engine_core::content::Item;

        let layer = item_tile(Item::Igniter).unwrap();
        let path = "assets/minecraft/textures/item/flint_and_steel.png";
        let mut rgba = [0u8; LARGE_ICON_BYTES];
        let odd_texel = (5 * LARGE_ICON_EDGE as usize + 3) * 4;
        rgba[odd_texel..odd_texel + 4].copy_from_slice(&[17, 127, 251, 255]);
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, LARGE_ICON_EDGE, LARGE_ICON_EDGE);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&rgba)
            .unwrap();

        let mut large = default_large_icons();
        let mut pixels = default_pixels();
        bake_direct_tiles(&mut [archive(&[(path, &png)])], 1, &mut pixels, &mut large).unwrap();
        assert_eq!(large[&layer].as_slice(), rgba);
        let replacement = [23, 111, 63, 255];
        bake_direct_tiles(
            &mut [archive(&[(path, &image(replacement))])],
            1,
            &mut pixels,
            &mut large,
        )
        .unwrap();
        assert!(!large.contains_key(&layer));
        let start = layer as usize * TILE_BYTES;
        assert_eq!(&pixels[start..start + 4], &replacement);
    }

    #[test]
    fn bundled_item_texture_yields_to_project_icon_and_explicit_pack() {
        use engine_core::content::Item;

        let layer = item_tile(Item::StonePick).unwrap() as usize * TILE_BYTES;
        let range = layer..layer + TILE_BYTES;
        let project = crate::visual_assets::ICONS
            .iter()
            .find_map(|&(item, pixels)| (item == Item::StonePick).then_some(pixels))
            .expect("shared stone pickaxe icon");
        let default = PackSource::load_default().unwrap();
        assert_eq!(&default.pixels[range.clone()], project);

        let external_color = [99, 40, 65, 255];
        let external = archive(&[(
            "assets/minecraft/textures/item/stone_pickaxe.png",
            &image(external_color),
        )]);
        let mut pixels = default.pixels;
        bake_direct_tiles(&mut [external], 1, &mut pixels, &mut LargeIcons::new()).unwrap();
        assert_eq!(
            &pixels[range],
            external_color.repeat(TILE_EDGE.pow(2) as usize)
        );
    }

    #[test]
    fn embedded_visual_bundle_loads_the_canonical_reference_with_fallback_tiles() {
        let mut archive = [bundled_archive().unwrap()];
        let source = entry(&mut archive, "native-visual-source.json")
            .unwrap()
            .unwrap();
        let profile: Value = serde_json::from_slice(&source).unwrap();
        assert_eq!(profile["version"], "26.3");
        let pack = PackSource::load_default().unwrap();
        assert!(pack.models > 0);
        let start = ANIMAL_TILES as usize * TILE_BYTES;
        assert_ne!(
            &pack.pixels[start..start + TILE_BYTES],
            &default_pixels()[start..start + TILE_BYTES]
        );
        let fallback = default_pixels();
        let tile = |layer: u32| {
            let offset = layer as usize * TILE_BYTES;
            offset..offset + TILE_BYTES
        };
        for state in [IRIS, GENTIAN] {
            let range = tile(face_layer(state, 0));
            assert_eq!(&pack.pixels[range.clone()], &fallback[range]);
        }
        for crop in [CropKind::Soybean, CropKind::Onion, CropKind::Strawberry] {
            let [wild, _, _, ripe] = crop.blocks();
            let wild = tile(face_layer(wild, 0));
            let ripe = tile(face_layer(ripe, 0));
            assert_eq!(&pack.pixels[wild.clone()], &fallback[wild.clone()]);
            assert_ne!(&pack.pixels[wild], &pack.pixels[ripe]);
        }
        let cup = tile(item_tile(engine_core::content::Item::Cup).unwrap());
        for item in [
            engine_core::content::Item::WaterCup,
            engine_core::content::Item::BoiledWaterCup,
            engine_core::content::Item::MilkCup,
        ] {
            let variant = tile(item_tile(item).unwrap());
            assert_eq!(&pack.pixels[variant.clone()], &fallback[variant.clone()]);
            assert_eq!(
                pack.pixels[cup.clone()]
                    .chunks_exact(4)
                    .zip(pack.pixels[variant].chunks_exact(4))
                    .filter(|(empty, filled)| empty != filled)
                    .count(),
                10
            );
        }
    }

    #[test]
    fn rejects_invalid_resource_names_and_unmapped_archives() {
        assert!(asset_path("../outside", "textures", "block/", "png").is_err());
        assert!(bake_pack(&mut [archive(&[])], 1).is_err());
    }

    #[test]
    fn chest_atlas_keeps_lid_top_underside_and_interior_separate() {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 64, 64);
        encoder.set_color(png::ColorType::Rgba);
        let coordinates: Vec<_> = (0_u8..64)
            .flat_map(|y| (0_u8..64).flat_map(move |x| [x, y, 0, 255]))
            .collect();
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&coordinates)
            .unwrap();
        let mut files = [archive(&[(
            "assets/minecraft/textures/entity/chest/normal.png",
            &bytes,
        )])];
        let mut baked = default_pixels();
        bake_bin_atlas(&mut files, &mut baked).unwrap();
        for (layer, x, y) in [
            (BIN_LID_FACES[0], 14, 0),
            (BIN_LID_FACES[1], 28, 0),
            (BIN_BODY_FACES[1], 28, 19),
            (BIN_LID_FACES[2], 42, 18),
            (BIN_BODY_FACES[2], 42, 42),
            (BIN_LATCH, 4, 4),
        ] {
            let offset = layer as usize * TILE_BYTES;
            assert_eq!(&baked[offset..offset + 4], &[x, y, 0, 255]);
            let [width, _] = bin_tile_size(layer);
            for column in 0..width {
                assert_eq!(baked[offset + column * 4], x + column as u8);
            }
        }
    }

    #[test]
    fn water_surface_uses_explicit_frames_and_tick_durations() {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, TILE_EDGE, 2 * TILE_EDGE);
        encoder.set_color(png::ColorType::Rgba);
        let mut pixels = [10, 20, 30, 190].repeat(TILE_BYTES / 4);
        pixels.extend([40, 50, 60, 170].repeat(TILE_BYTES / 4));
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
        let mut files = [archive(&[
            ("assets/minecraft/textures/block/water_still.png", &bytes),
            (
                "assets/minecraft/textures/block/water_still.png.mcmeta",
                br#"{"animation":{"frametime":2,"frames":[1,{"index":0,"time":3}]}}"#,
            ),
        ])];
        let animation = fluid_surface(&mut files, FluidKind::Water)
            .unwrap()
            .unwrap();
        assert_eq!(&animation.at(1).1[..4], &[9, 23, 53, 170]);
        assert_eq!(&animation.at(2).1[..4], &[2, 9, 26, 190]);
        assert_eq!(animation.at(5).0, 1);
    }
}
