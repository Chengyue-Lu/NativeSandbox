use std::{env, fs, io, path::PathBuf};

use engine_core::{BlockPosition, Game, SECTION_EDGE, SectionStorage};

const HALF_WIDTH: i32 = 2048;
const MAP_STEP: usize = 8;
const BOTTOM: i32 = -48;
const TOP: i32 = 192;

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let output = PathBuf::from(args.next().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected output directory followed by seeds",
        )
    })?);
    fs::create_dir_all(&output)?;
    for seed in args {
        let seed = seed
            .to_str()
            .and_then(|text| text.parse::<u64>().ok())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid world seed"))?;
        let game = Game::geology_world(seed);
        let preview = game.terrain_preview().unwrap();
        let mut surface = Vec::new();
        for z in (-HALF_WIDTH..HALF_WIDTH).step_by(MAP_STEP) {
            for x in (-HALF_WIDTH..HALF_WIDTH).step_by(MAP_STEP) {
                let sample = preview.geology_surface(x, z).unwrap();
                surface.extend([
                    u8::try_from(sample.height).unwrap(),
                    u8::from(sample.wet),
                    sample.landform as u8,
                    sample.biome as u8,
                ]);
            }
        }
        fs::write(output.join(format!("{seed}-surface.bin")), surface)?;

        let height = (TOP - BOTTOM) as usize;
        let mut profile = vec![0; 2 * HALF_WIDTH as usize * height];
        for x0 in (-HALF_WIDTH..HALF_WIDTH).step_by(SECTION_EDGE as usize) {
            for y0 in (BOTTOM..TOP).step_by(SECTION_EDGE as usize) {
                let (position, _) = BlockPosition([x0, y0, 0]).split();
                let page = preview.section(position).unwrap();
                for x in x0..x0 + SECTION_EDGE {
                    for y in y0..(y0 + SECTION_EDGE).min(TOP) {
                        let (_, index) = BlockPosition([x, y, 0]).split();
                        let output_index =
                            (x + HALF_WIDTH) as usize * height + (y - BOTTOM) as usize;
                        profile[output_index] = u8::try_from(page.get(index)).unwrap();
                    }
                }
            }
        }
        fs::write(output.join(format!("{seed}-profile.bin")), profile)?;
    }
    Ok(())
}
