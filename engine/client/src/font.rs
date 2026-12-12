use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use fontdue::{Font, FontSettings};

pub(crate) const ATLAS_EDGE: u32 = 2048;
pub(crate) const GLYPH_TILE: u32 = u32::MAX - 1;
const MIN_SIZE: usize = 7;
const MAX_SIZE: usize = 29;
const UI_SIZE: f32 = 11.0;
const FRAME_HEADROOM: usize = ATLAS_EDGE as usize / 4;

#[derive(Clone, Copy)]
pub(crate) struct Glyph {
    pub atlas: [f32; 2],
    pub size: [f32; 2],
    pub bearing: [f32; 2],
    pub advance: f32,
}

struct Atlas {
    interface: Vec<[Glyph; 95]>,
    digits: Vec<[Glyph; 10]>,
    cjk: Mutex<CjkAtlas>,
}

struct CjkAtlas {
    builder: AtlasBuilder,
    face: Font,
    fallback: Font,
    glyphs: HashMap<(char, usize), Option<Glyph>>,
    glyph_rows: Vec<(usize, usize)>,
    dynamic_start: AtlasCursor,
    generation: u64,
}

impl CjkAtlas {
    fn begin_frame(&mut self) -> u64 {
        // Reuse the dynamic area between frames so one frame can keep its glyph coordinates.
        if self.builder.cursor.y + self.builder.cursor.row_height
            >= ATLAS_EDGE as usize - FRAME_HEADROOM
        {
            self.builder.cursor = self.dynamic_start;
            self.glyphs.clear();
            self.glyph_rows.clear();
            self.generation = self.generation.wrapping_add(1);
        }
        self.generation
    }

    fn glyph(&mut self, letter: char, size: usize) -> Option<Glyph> {
        *self.glyphs.entry((letter, size)).or_insert_with(|| {
            let face = if self.face.lookup_glyph_index(letter) != 0 {
                &self.face
            } else if self.fallback.lookup_glyph_index(letter) != 0 {
                &self.fallback
            } else {
                return None;
            };
            let glyph = self.builder.glyph(face, letter, size)?;
            if glyph.size[1] > 0.0 && glyph.size[0] > 0.0 {
                let top = glyph.atlas[1] as usize;
                self.glyph_rows.push((top, top + glyph.size[1] as usize));
            }
            Some(glyph)
        })
    }
}

#[derive(Clone, Copy)]
struct AtlasCursor {
    x: usize,
    y: usize,
    row_height: usize,
}

struct AtlasBuilder {
    pixels: Vec<u8>,
    cursor: AtlasCursor,
}

impl AtlasBuilder {
    fn glyph(&mut self, face: &Font, letter: char, size: usize) -> Option<Glyph> {
        let (metrics, coverage) = face.rasterize(letter, size as f32);
        let edge = ATLAS_EDGE as usize;
        let mut slot = self.cursor;
        if metrics.width + slot.x + 1 >= edge {
            slot = AtlasCursor {
                x: 1,
                y: slot.y + slot.row_height + 1,
                row_height: 0,
            };
        }
        let AtlasCursor { x, y, row_height } = slot;
        let atlas = [x as f32, y as f32];
        if metrics.width != 0 && metrics.height != 0 {
            if y + metrics.height >= edge {
                return None;
            }
            for (i, row) in coverage.chunks_exact(metrics.width).enumerate() {
                let start = (y + i) * edge + x;
                self.pixels[start..start + row.len()].copy_from_slice(row);
            }
            self.cursor = AtlasCursor {
                x: x + metrics.width + 1,
                y,
                row_height: row_height.max(metrics.height),
            };
        }
        Some(Glyph {
            atlas,
            size: [metrics.width as f32, metrics.height as f32],
            bearing: [
                metrics.xmin as f32,
                -(metrics.ymin as f32 + metrics.height as f32),
            ],
            advance: metrics.advance_width,
        })
    }
}

fn atlas() -> &'static Atlas {
    static FONTS: OnceLock<Atlas> = OnceLock::new();
    FONTS.get_or_init(|| {
        let regular = Font::from_bytes(
            visual_bytes!("engine/DejaVuSans.ttf").as_slice(),
            FontSettings::default(),
        )
        .expect("embedded interface font");
        let bold = Font::from_bytes(
            visual_bytes!("engine/DejaVuSans-Bold.ttf").as_slice(),
            FontSettings::default(),
        )
        .expect("embedded quantity font");
        let mut builder = AtlasBuilder {
            pixels: vec![0; (ATLAS_EDGE * ATLAS_EDGE) as usize],
            cursor: AtlasCursor {
                x: 1,
                y: 1,
                row_height: 0,
            },
        };
        let interface = (MIN_SIZE..=MAX_SIZE)
            .map(|size| {
                std::array::from_fn(|i| {
                    builder
                        .glyph(&regular, char::from(b' ' + i as u8), size)
                        .expect("interface glyphs fit in the atlas")
                })
            })
            .collect();
        let digits = (MIN_SIZE..=MAX_SIZE)
            .map(|size| {
                std::array::from_fn(|i| {
                    builder
                        .glyph(&bold, char::from(b'0' + i as u8), size)
                        .expect("quantity glyphs fit in the atlas")
                })
            })
            .collect();
        let catalog_font = Font::from_bytes(
            visual_bytes!("engine/SandboxCatalogSans-Regular.ttf").as_slice(),
            FontSettings::default(),
        )
        .expect("embedded Chinese catalog font");
        Atlas {
            interface,
            digits,
            cjk: Mutex::new(CjkAtlas {
                dynamic_start: builder.cursor,
                generation: 0,
                builder,
                face: catalog_font,
                fallback: regular,
                glyphs: HashMap::new(),
                glyph_rows: Vec::new(),
            }),
        }
    })
}

fn size_index(pixels: f32) -> usize {
    (pixels.round() as usize).clamp(MIN_SIZE, MAX_SIZE) - MIN_SIZE
}

/// Relative size against the effective raster size, including the atlas size cap.
pub(crate) fn relative_interface_scale(scale: f32, factor: f32) -> f32 {
    let pixels = size_index(UI_SIZE * scale) + MIN_SIZE;
    pixels as f32 * factor / UI_SIZE
}

pub(crate) fn interface(scale: f32, letter: char) -> Glyph {
    let index = size_index(UI_SIZE * scale);
    if !letter.is_ascii()
        && let Some(glyph) = atlas().cjk.lock().unwrap().glyph(letter, index + MIN_SIZE)
    {
        return glyph;
    }
    let letter = if (' '..='~').contains(&letter) {
        letter
    } else {
        '?'
    };
    atlas().interface[index][letter as usize - b' ' as usize]
}

pub(crate) fn digit(pixels: f32, digit: u8) -> Glyph {
    atlas().digits[size_index(pixels)][usize::from(digit - b'0')]
}

pub(crate) fn begin_frame() -> u64 {
    atlas().cjk.lock().unwrap().begin_frame()
}

#[derive(Clone, Copy)]
pub(crate) struct Upload {
    generation: u64,
    rows: usize,
}

pub(crate) fn upload(queue: &wgpu::Queue, texture: &wgpu::Texture, uploaded: &mut Option<Upload>) {
    let atlas = atlas().cjk.lock().unwrap();
    let stamp = Upload {
        generation: atlas.generation,
        rows: atlas.glyph_rows.len(),
    };
    let (top, bottom) = if let Some(previous) = uploaded.replace(stamp) {
        let first = if previous.generation == stamp.generation {
            previous.rows
        } else {
            0
        };
        let rows = &atlas.glyph_rows[first..];
        if rows.is_empty() {
            return;
        }
        (
            rows.iter().map(|&(top, _)| top).min().unwrap(),
            rows.iter().map(|&(_, bottom)| bottom).max().unwrap(),
        )
    } else {
        (0, ATLAS_EDGE as usize)
    };
    let edge = ATLAS_EDGE as usize;
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            origin: wgpu::Origin3d {
                x: 0,
                y: top as u32,
                z: 0,
            },
            ..texture.as_image_copy()
        },
        &atlas.builder.pixels[top * edge..bottom * edge],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(ATLAS_EDGE),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: ATLAS_EDGE,
            height: (bottom - top) as u32,
            depth_or_array_layers: 1,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_language_hud_symbols_use_the_embedded_typefaces() {
        for scale in [0.8, 1.0, 2.0] {
            let missing = interface(scale, '?').atlas;
            for ch in "·°×–".chars() {
                let glyph = interface(scale, ch);
                assert_ne!(glyph.atlas, missing, "{ch}");
                assert!(glyph.size[0] > 0.0 && glyph.size[1] > 0.0);
                assert_eq!(interface(scale, ch).atlas, glyph.atlas);
            }
            assert_eq!(interface(scale, '\u{10ffff}').atlas, missing);
        }
    }

    #[test]
    fn exhausted_glyphs_are_retried_on_a_fresh_frame() {
        let face = Font::from_bytes(
            visual_bytes!("engine/SandboxCatalogSans-Regular.ttf").as_slice(),
            FontSettings::default(),
        )
        .unwrap();
        let fallback = Font::from_bytes(
            visual_bytes!("engine/DejaVuSans.ttf").as_slice(),
            FontSettings::default(),
        )
        .unwrap();
        let dynamic_start = AtlasCursor {
            x: 1,
            y: 256,
            row_height: 0,
        };
        let mut cache = CjkAtlas {
            builder: AtlasBuilder {
                pixels: vec![0; (ATLAS_EDGE * ATLAS_EDGE) as usize],
                cursor: dynamic_start,
            },
            face,
            fallback,
            glyphs: HashMap::new(),
            glyph_rows: Vec::new(),
            dynamic_start,
            generation: 0,
        };
        assert!(cache.glyph('眠', 29).is_some());
        assert_eq!(cache.begin_frame(), 0);
        cache.builder.cursor.y = ATLAS_EDGE as usize - 1;
        assert!(cache.glyph('疲', 29).is_none());
        assert_eq!(cache.begin_frame(), 1);
        assert!(cache.glyph_rows.is_empty());
        let glyph = cache
            .glyph('疲', 29)
            .expect("render after recycling the atlas");
        assert_eq!(glyph.atlas, [1.0, 256.0]);
        assert_eq!(cache.glyph_rows.len(), 1);
    }

    #[test]
    fn catalog_glyphs_are_rasterized_at_the_same_pixel_size_as_interface_text() {
        let small = interface(1.0, '镐');
        let large = interface(2.0, '镐');
        assert_ne!(small.atlas, large.atlas);
        assert!(large.size[1] > small.size[1]);
        assert_eq!(large.atlas, interface(2.0, '镐').atlas);
        assert_ne!(small.atlas, interface(1.0, '?').atlas);
    }
}
