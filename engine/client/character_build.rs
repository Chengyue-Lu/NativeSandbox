use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Cursor,
    path::Path,
};

use super::{
    character_model::{CharacterFace, CharacterModel},
    read_asset,
};

#[derive(serde::Deserialize)]
struct Manifest {
    version: u32,
    characters: Vec<CharacterEntry>,
}

#[derive(serde::Deserialize)]
struct CharacterEntry {
    id: String,
    name: String,
    model: String,
    texture: String,
    body_height: f32,
    front: Front,
    rig: Rig,
    source: String,
    license: String,
}

#[derive(Clone, Copy, serde::Deserialize)]
enum Front {
    #[serde(rename = "-z")]
    NegativeZ,
    #[serde(rename = "+z")]
    PositiveZ,
}

#[derive(serde::Deserialize)]
struct Rig {
    head: String,
    body: String,
    right_arm: String,
    left_arm: String,
    right_leg: String,
    left_leg: String,
}

#[derive(serde::Deserialize)]
struct Model {
    texture_size: [u32; 2],
    groups: BTreeMap<String, Joint>,
    cubes: Vec<Cube>,
}

#[derive(serde::Deserialize)]
struct Joint {
    parent: Option<String>,
    pivot: [f32; 3],
}

#[derive(serde::Deserialize)]
struct Cube {
    name: String,
    group: String,
    lo: [f32; 3],
    hi: [f32; 3],
    uv: BTreeMap<String, [usize; 4]>,
}

fn texture(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    if (reader.info().width, reader.info().height) != (64, 64) {
        return Err("character texture must be 64×64".into());
    }
    let mut bytes = vec![0; 64 * 64 * 4];
    let frame = reader.next_frame(&mut bytes).map_err(|e| e.to_string())?;
    if frame.color_type != png::ColorType::Rgba {
        return Err("character texture must use RGBA".into());
    }
    Ok(bytes)
}

fn role_of<'a>(
    groups: &'a BTreeMap<String, Joint>,
    mut group: &'a str,
    rig: &[&str; 6],
) -> Result<usize, String> {
    let mut visited = BTreeSet::new();
    loop {
        if !visited.insert(group) {
            return Err(format!("joint parenting cycle at {group}"));
        }
        let joint = groups
            .get(group)
            .ok_or_else(|| format!("unknown joint {group}"))?;
        if let Some(role) = rig.iter().position(|&configured| group == configured) {
            return Ok(role);
        }
        let Some(parent) = &joint.parent else {
            return Ok(1); // Root-attached visual parts follow the body.
        };
        group = parent;
    }
}

fn face_shape(cube: &Cube, face: &str) -> Option<([[f32; 3]; 4], [f32; 3])> {
    let [x, y, z] = cube.lo;
    let [a, b, c] = cube.hi;
    // These corners are top-left, top-right, bottom-left, bottom-right in the authored UV.
    Some(match face {
        "north" => (
            [[a, b, z], [x, b, z], [a, y, z], [x, y, z]],
            [0.0, 0.0, -1.0],
        ),
        "south" => (
            [[x, b, c], [a, b, c], [x, y, c], [a, y, c]],
            [0.0, 0.0, 1.0],
        ),
        "east" => (
            [[a, b, c], [a, b, z], [a, y, c], [a, y, z]],
            [1.0, 0.0, 0.0],
        ),
        "west" => (
            [[x, b, z], [x, b, c], [x, y, z], [x, y, c]],
            [-1.0, 0.0, 0.0],
        ),
        "up" => (
            [[x, b, z], [a, b, z], [x, b, c], [a, b, c]],
            [0.0, 1.0, 0.0],
        ),
        "down" => (
            [[x, y, c], [a, y, c], [x, y, z], [a, y, z]],
            [0.0, -1.0, 0.0],
        ),
        _ => return None,
    })
}

fn copy_tile(source: &[u8], [x, y, right, bottom]: [usize; 4], atlas: &mut Vec<u8>) -> u32 {
    let layer = atlas.len() / 1024;
    atlas.resize((layer + 1) * 1024, 0);
    let width = (right - x) * 4;
    for row in 0..bottom - y {
        let input = ((y + row) * 64 + x) * 4;
        let output = layer * 1024 + row * 64;
        atlas[output..output + width].copy_from_slice(&source[input..input + width]);
    }
    layer as u32
}

fn compile(
    root: &Path,
    entry: CharacterEntry,
    atlas: &mut Vec<u8>,
) -> Result<CharacterModel, String> {
    if entry.id.is_empty()
        || !entry
            .id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        || entry.name.trim().is_empty()
        || entry.source.trim().is_empty()
        || entry.license.trim().is_empty()
        || !(1.0..=128.0).contains(&entry.body_height)
    {
        return Err("invalid character ID, title, source, license or height".into());
    }
    let model: Model =
        serde_json::from_slice(&read_asset(root, &entry.model)?).map_err(|e| e.to_string())?;
    if model.texture_size != [64, 64] || model.cubes.is_empty() {
        return Err("expected a nonempty character model with a 64×64 atlas".into());
    }
    let pixels = texture(&read_asset(root, &entry.texture)?)?;
    let rig = [
        entry.rig.head.as_str(),
        entry.rig.body.as_str(),
        entry.rig.right_arm.as_str(),
        entry.rig.left_arm.as_str(),
        entry.rig.right_leg.as_str(),
        entry.rig.left_leg.as_str(),
    ];
    if BTreeSet::from(rig).len() != rig.len() {
        return Err("each animation role needs a distinct joint".into());
    }
    let direction = if matches!(entry.front, Front::NegativeZ) {
        -1.0
    } else {
        1.0
    };
    let flip = |[x, y, z]: [f32; 3]| [x * direction, y, z * direction];
    let scale = 1.645 / entry.body_height;
    let mut pivots = [[0.0; 3]; 6];
    for (role, name) in rig.into_iter().enumerate() {
        let joint = model
            .groups
            .get(name)
            .ok_or_else(|| format!("unknown rig joint {name}"))?;
        if !joint.pivot.iter().all(|value| value.is_finite()) {
            return Err(format!("invalid pivot for {name}"));
        }
        if role != 1 {
            pivots[role] = flip(joint.pivot).map(|value| value * scale);
        }
    }
    let mut faces = Vec::new();
    let mut tiles = BTreeMap::new();
    for cube in &model.cubes {
        let joint = role_of(&model.groups, &cube.group, &rig)?;
        if cube.uv.is_empty() || cube.lo.iter().zip(cube.hi).any(|(&lo, hi)| !(lo < hi)) {
            return Err(format!("empty cube {}", cube.name));
        }
        for (side, &rect @ [left, top, right, bottom]) in &cube.uv {
            let Some((corners, normal)) = face_shape(cube, side) else {
                return Err(format!("unknown side {side}"));
            };
            if left >= right
                || top >= bottom
                || right > 64
                || bottom > 64
                || right - left > 16
                || bottom - top > 16
            {
                return Err(format!(
                    "invalid or oversized UV for {} / {side}",
                    cube.name
                ));
            }
            let tile = *tiles
                .entry(rect)
                .or_insert_with(|| copy_tile(&pixels, rect, atlas));
            let mut points = corners.map(|point| {
                let point = flip(point);
                std::array::from_fn(|axis| point[axis] * scale - pivots[joint][axis])
            });
            let normal = flip(normal);
            let u = (right - left) as f32 / 16.0 - 0.0001;
            let v = (bottom - top) as f32 / 16.0 - 0.0001;
            let mut uv = [[0.0, 0.0], [u, 0.0], [0.0, v], [u, v]];
            // The source provides outside-facing UV order. Adjust winding without mirroring pixels.
            let [a, b, c, _] = points;
            let [ax, ay, az] = std::array::from_fn(|axis| b[axis] - a[axis]);
            let [bx, by, bz] = std::array::from_fn(|axis| c[axis] - a[axis]);
            let dot = (ay * bz - az * by) * normal[0]
                + (az * bx - ax * bz) * normal[1]
                + (ax * by - ay * bx) * normal[2];
            if dot < 0.0 {
                points.swap(1, 2);
                uv.swap(1, 2);
            }
            faces.push(CharacterFace {
                joint,
                points,
                normal,
                uv,
                tile,
            });
        }
    }
    Ok(CharacterModel {
        id: entry.id,
        name: entry.name,
        pivots,
        faces,
    })
}

pub(super) fn build(root: &Path, out: &Path) -> Result<(), String> {
    // A project can ship the built-in player presets without a custom character manifest.
    let file = root.join("characters.json");
    println!("cargo:rerun-if-changed={}", file.display());
    let mut atlas = Vec::new();
    let mut models = Vec::new();
    if file.is_file() {
        let data = read_asset(root, "characters.json")?;
        let manifest: Manifest = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        if manifest.version != 1 {
            return Err("unsupported character manifest version".into());
        }
        let mut ids = BTreeSet::from([
            "explorer".to_owned(),
            "prospector".into(),
            "technician".into(),
            "steve".into(),
        ]);
        for entry in manifest.characters {
            let id = entry.id.clone();
            if !ids.insert(id.clone()) {
                return Err(format!("duplicate or reserved character ID {id}"));
            }
            models
                .push(compile(root, entry, &mut atlas).map_err(|error| format!("{id}: {error}"))?);
        }
    }
    if atlas.len() / 1024 > 4096 {
        return Err("character texture tiles exceed the build limit".into());
    }
    fs::write(out.join("character_atlas.rgba"), atlas).map_err(|e| e.to_string())?;
    fs::write(
        out.join("character_models.json"),
        serde_json::to_vec(&models).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
