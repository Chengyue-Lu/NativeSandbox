mod benchmark;
mod fixture;
mod mesh;
mod rustcraft;

use std::{env, ffi::OsStr, fs, path::PathBuf};

use engine_core::{SectionStorage, TICK_INTERVAL, World};

fn worlds_match<A: SectionStorage, B: SectionStorage>(first: &World<A>, second: &World<B>) -> bool {
    first.section_positions().eq(second.section_positions())
        && first.section_positions().all(|section| {
            first
                .section_states(section)
                .unwrap()
                .eq(second.section_states(section).unwrap())
        })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = env::args_os().skip(1);
    let command = arguments.next();
    match command.as_deref().map(OsStr::to_str) {
        None | Some(Some("replay")) => {
            let fixture_path = arguments.next().map(PathBuf::from);
            if arguments.next().is_some() {
                return Err("usage: p0-lab replay [fixture.json]".into());
            }
            let loaded;
            let data = if let Some(path) = fixture_path {
                loaded = fs::read_to_string(path)?;
                &loaded
            } else {
                fixture::DEFAULT_FIXTURE
            };
            let frames = fixture::replay(data)?;
            println!(
                "replay: {} fixed steps of {} ms",
                frames.len(),
                TICK_INTERVAL.as_millis()
            );
            for frame in frames {
                println!(
                    "step {}: dirty={}, faces={}, greedy_quads={}",
                    frame.step, frame.dirty_sections, frame.visible_faces, frame.greedy_quads
                );
            }
            println!(
                "dense and Rustcraft states match at each step; both mesh algorithms match the reference coverage"
            );
        }
        Some(Some("benchmark")) if arguments.next().is_none() => benchmark::run()?,
        _ => return Err("usage: p0-lab replay [fixture.json] | benchmark".into()),
    }
    Ok(())
}
