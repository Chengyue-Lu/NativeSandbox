use std::sync::OnceLock;

use fontdue::{Font, FontSettings};

pub(crate) const ATLAS_EDGE: u32 = 1024;
pub(crate) const GLYPH_TILE: u32 = u32::MAX - 1;
const MIN_SIZE: usize = 7;
const MAX_SIZE: usize = 29;
const UI_SIZE: f32 = 11.0;

#[derive(Clone, Copy)]
pub(crate) struct Glyph {
    pub atlas: [f32; 2],
    pub size: [f32; 2],
    pub bearing: [f32; 2],
    pub advance: f32,
}

struct Atlas {
    pixels: Vec<u8>,
    interface: Vec<[Glyph; 95]>,
    digits: Vec<[Glyph; 10]>,
}

struct AtlasBuilder {
    pixels: Vec<u8>,
    x: usize,
    y: usize,
    row_height: usize,
}

impl AtlasBuilder {
    fn glyph(&mut self, face: &Font, letter: char, size: usize) -> Glyph {
        let (metrics, coverage) = face.rasterize(letter, size as f32);
        let edge = ATLAS_EDGE as usize;
        if metrics.width + self.x + 1 >= edge {
            self.x = 1;
            self.y += self.row_height + 1;
            self.row_height = 0;
        }
        let atlas = [self.x as f32, self.y as f32];
        if metrics.width != 0 && metrics.height != 0 {
            assert!(self.y + metrics.height < edge, "UI font atlas is too small");
            for (i, row) in coverage.chunks_exact(metrics.width).enumerate() {
                let start = (self.y + i) * edge + self.x;
                self.pixels[start..start + row.len()].copy_from_slice(row);
            }
            self.x += metrics.width + 1;
            self.row_height = self.row_height.max(metrics.height);
        }
        Glyph {
            atlas,
            size: [metrics.width as f32, metrics.height as f32],
            bearing: [
                metrics.xmin as f32,
                -(metrics.ymin as f32 + metrics.height as f32),
            ],
            advance: metrics.advance_width,
        }
    }
}

fn atlas() -> &'static Atlas {
    static FONTS: OnceLock<Atlas> = OnceLock::new();
    FONTS.get_or_init(|| {
        let regular = Font::from_bytes(
            include_bytes!("../assets/DejaVuSans.ttf").as_slice(),
            FontSettings::default(),
        )
        .expect("embedded interface font");
        let bold = Font::from_bytes(
            include_bytes!("../assets/DejaVuSans-Bold.ttf").as_slice(),
            FontSettings::default(),
        )
        .expect("embedded quantity font");
        let mut builder = AtlasBuilder {
            pixels: vec![0; (ATLAS_EDGE * ATLAS_EDGE) as usize],
            x: 1,
            y: 1,
            row_height: 0,
        };
        let interface = (MIN_SIZE..=MAX_SIZE)
            .map(|size| {
                std::array::from_fn(|i| builder.glyph(&regular, char::from(b' ' + i as u8), size))
            })
            .collect();
        let digits = (MIN_SIZE..=MAX_SIZE)
            .map(|size| {
                std::array::from_fn(|i| builder.glyph(&bold, char::from(b'0' + i as u8), size))
            })
            .collect();
        Atlas {
            pixels: builder.pixels,
            interface,
            digits,
        }
    })
}

fn size_index(pixels: f32) -> usize {
    (pixels.round() as usize).clamp(MIN_SIZE, MAX_SIZE) - MIN_SIZE
}

pub(crate) fn interface(scale: f32, letter: char) -> Glyph {
    let letter = if (' '..='~').contains(&letter) {
        letter
    } else {
        '?'
    };
    atlas().interface[size_index(UI_SIZE * scale)][letter as usize - b' ' as usize]
}

pub(crate) fn digit(pixels: f32, digit: u8) -> Glyph {
    atlas().digits[size_index(pixels)][usize::from(digit - b'0')]
}

pub(crate) fn pixels() -> &'static [u8] {
    &atlas().pixels
}
