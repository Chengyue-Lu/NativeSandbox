use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use crate::{
    materials::{PLAYER_SKIN_TILES, TILE_BYTES, TILE_EDGE},
    resource_pack::{Png, decode_png},
};

const SKIN_EDGE: usize = 64;
const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;

pub(crate) fn steve_path() -> Option<PathBuf> {
    let local = PathBuf::from("skins/steve.png");
    if local.is_file() {
        return Some(local);
    }
    crate::control::local_data_root()
        .ok()
        .map(|root| root.join(local))
        .filter(|path| path.is_file())
}

pub(crate) struct LocalSkin {
    pub label: String,
    pub pixels: Vec<u8>,
}

impl LocalSkin {
    pub fn load(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err("skin PNG exceeds 5 MiB".into());
        }
        let image = decode_png(&bytes, validate_size)?;
        Ok(Self {
            label: path
                .file_stem()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            pixels: bake(&image),
        })
    }
}

fn validate_size(width: u32, height: u32) -> Result<(), &'static str> {
    if width != height || !(64..=1024).contains(&width) || !width.is_multiple_of(SKIN_EDGE as u32) {
        return Err("expected a 64x64 skin PNG or an integer enlargement up to 1024x1024");
    }
    Ok(())
}

fn bake(image: &Png) -> Vec<u8> {
    let scale = image.width / SKIN_EDGE;
    let edge = TILE_EDGE as usize;
    let mut pixels = Vec::with_capacity(PLAYER_SKIN_TILES as usize * TILE_BYTES);
    // Base rectangles in the same order as SkinPart, then front, back, left, right, top, bottom.
    for (x, y, width, height, depth) in [
        (0, 0, 8, 8, 8),
        (16, 16, 8, 12, 4),
        (40, 16, 4, 12, 4),
        (32, 48, 4, 12, 4),
        (0, 16, 4, 12, 4),
        (16, 48, 4, 12, 4),
    ] {
        for (face, (left, top, w, h)) in [
            (x + depth, y + depth, width, height),
            (x + 2 * depth + width, y + depth, width, height),
            (x + depth + width, y + depth, depth, height),
            (x, y + depth, depth, height),
            (x + depth, y, width, depth),
            (x + depth + width, y, width, depth),
        ]
        .into_iter()
        .enumerate()
        {
            for row in 0..edge {
                let row = (2 * row + 1) * h * scale / (2 * edge);
                // The source bottom runs toward the front as V increases, opposite the avatar UV.
                let row = if face == 5 { h * scale - 1 - row } else { row };
                let start = (top * scale + row) * image.width + left * scale;
                for col in 0..edge {
                    let col = (2 * col + 1) * w * scale / (2 * edge);
                    pixels.extend(image.pixels[start + col]);
                }
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::{PlayerSkin, TILE_LAYERS};

    fn coordinate_skin(size: u32) -> Vec<u8> {
        let scale = size / 64;
        let pixels: Vec<_> = (0..size)
            .flat_map(|y| {
                (0..size).flat_map(move |x| [(x / scale) as u8, (y / scale) as u8, 0, 255])
            })
            .collect();
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, size, size);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
        bytes
    }

    #[test]
    fn classic_base_faces_keep_their_orientation_and_pixel_art_scale() {
        let original = bake(&decode_png(&coordinate_skin(64), validate_size).unwrap());
        let enlarged = bake(&decode_png(&coordinate_skin(640), validate_size).unwrap());
        assert_eq!(enlarged, original);
        assert_eq!(original.len(), PLAYER_SKIN_TILES as usize * TILE_BYTES);
        let corner = |tile: usize| &original[tile * TILE_BYTES..tile * TILE_BYTES + 2];
        for (tile, expected) in [[8, 8], [24, 8], [16, 8], [0, 8], [8, 0], [16, 7]]
            .into_iter()
            .enumerate()
        {
            assert_eq!(corner(tile), expected);
        }
        assert_eq!(corner(12), [44, 20]);
        assert_eq!(corner(18), [36, 52]);
        assert_eq!(corner(24), [4, 20]);
        assert_eq!(corner(30), [20, 52]);
    }

    #[test]
    fn rejects_invalid_png_or_skin_dimensions() {
        assert!(decode_png(b"not a PNG", validate_size).is_err());
        assert!(decode_png(&coordinate_skin(65), validate_size).is_err());
        assert!(validate_size(64, 32).is_err());
        assert!(validate_size(2048, 2048).is_err());
    }

    #[test]
    fn steve_and_another_import_have_independent_slots_and_cycle_when_loaded() {
        assert_eq!(PlayerSkin::parse("steve"), Some(PlayerSkin::Steve));
        let after_models = |has_steve, has_local| {
            let mut skin = PlayerSkin::Technician.next(has_steve, has_local);
            for (index, model) in crate::character_assets::models().iter().enumerate() {
                assert_eq!(skin, PlayerSkin::Model(index));
                assert_eq!(PlayerSkin::parse(&model.id), Some(skin));
                skin = skin.next(has_steve, has_local);
            }
            skin
        };
        assert_eq!(after_models(false, false), PlayerSkin::Explorer);
        assert_eq!(after_models(false, true), PlayerSkin::Local);
        assert_eq!(after_models(true, true), PlayerSkin::Steve);
        assert_eq!(PlayerSkin::Steve.next(true, true), PlayerSkin::Local);
        assert_eq!(PlayerSkin::Steve.first_tile(), TILE_LAYERS);
        assert_eq!(
            PlayerSkin::Local.first_tile(),
            TILE_LAYERS + PLAYER_SKIN_TILES
        );
    }
}
