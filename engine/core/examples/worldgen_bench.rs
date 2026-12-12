use std::{
    error::Error,
    hint::black_box,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::Instant,
};

use cpu_time::{ProcessTime, ThreadTime};
use engine_core::{Game, SECTION_EDGE, SectionPosition};

#[derive(Default)]
struct Work {
    bounds_us: u128,
    bounds_cpu_us: u128,
    pages_us: u128,
    pages_cpu_us: u128,
}

fn fold(hash: u64, value: u64) -> u64 {
    (hash ^ value).wrapping_mul(0x100_0000_01b3)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let radius: i32 = args
        .next()
        .ok_or("expected block radius, workers, seed and order")?
        .parse()?;
    let workers: usize = args.next().ok_or("expected worker count")?.parse()?;
    let seed: u64 = args.next().ok_or("expected seed")?.parse()?;
    let reverse = match args.next().as_deref() {
        Some("forward") => false,
        Some("reverse") => true,
        _ => return Err("expected forward or reverse order".into()),
    };
    if !(16..=1024).contains(&radius) || radius % SECTION_EDGE != 0 || !(1..=64).contains(&workers)
    {
        return Err("radius must be a multiple of 16 up to 1024, with 1 to 64 workers".into());
    }
    let initial = Instant::now();
    let initial_cpu = ProcessTime::now();
    let game = Game::stone_age_world(seed);
    let spawn_ms = initial.elapsed().as_secs_f64() * 1e3;
    let spawn_cpu_ms = initial_cpu.elapsed().as_secs_f64() * 1e3;
    let preview = game.terrain_preview().unwrap();
    let [x, _, z] = game
        .player()
        .feet
        .map(|value| (value.floor() as i32).div_euclid(SECTION_EDGE));
    let r = radius / SECTION_EDGE;
    let mut columns: Vec<_> = (x - r..=x + r)
        .flat_map(|x| (z - r..=z + r).map(move |z| [x, z]))
        .filter(|&[x, z]| preview.contains(SectionPosition::new([x, 1, z]).unwrap()))
        .collect();
    if reverse {
        columns.reverse();
    }
    let next = AtomicUsize::new(0);
    let wall = Instant::now();
    let cpu = ProcessTime::now();
    let worker_results = thread::scope(|scope| {
        let jobs: Vec<_> = (0..workers)
            .map(|_| {
                let columns = &columns;
                let next = &next;
                scope.spawn(move || {
                    let mut work = Work::default();
                    let mut pages = 0;
                    let mut result = Vec::new();
                    loop {
                        let start = next.fetch_add(8, Ordering::Relaxed);
                        let Some(batch) =
                            columns.get(start..start.saturating_add(8).min(columns.len()))
                        else {
                            break;
                        };
                        for &[x, z] in batch {
                            let wall = Instant::now();
                            let cpu = ThreadTime::now();
                            let heights = preview.surface_mesh_sections([x, z]);
                            work.bounds_cpu_us += cpu.elapsed().as_micros();
                            work.bounds_us += wall.elapsed().as_micros();
                            let wall = Instant::now();
                            let cpu = ThreadTime::now();
                            let data: Vec<_> = heights
                                .map(|y| {
                                    let pos = SectionPosition::new([x, y, z]).unwrap();
                                    (y, preview.section(pos).unwrap())
                                })
                                .collect();
                            work.pages_cpu_us += cpu.elapsed().as_micros();
                            work.pages_us += wall.elapsed().as_micros();
                            pages += data.len();
                            let mut hash = 0xcbf2_9ce4_8422_2325u64;
                            for (y, section) in data {
                                hash = fold(hash, y as u64);
                                for &state in black_box(section.states()) {
                                    hash = fold(hash, u64::from(state));
                                }
                            }
                            result.push(([x, z], hash));
                        }
                    }
                    (work, pages, result)
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| job.join().unwrap())
            .collect::<Vec<_>>()
    });
    let wall_ms = wall.elapsed().as_secs_f64() * 1e3;
    let cpu_ms = cpu.elapsed().as_secs_f64() * 1e3;
    let mut results = Vec::new();
    let mut work = Work::default();
    let mut sections = 0;
    for (sample, pages, mut result) in worker_results {
        work.bounds_us += sample.bounds_us;
        work.bounds_cpu_us += sample.bounds_cpu_us;
        work.pages_us += sample.pages_us;
        work.pages_cpu_us += sample.pages_cpu_us;
        sections += pages;
        results.append(&mut result);
    }
    results.sort_unstable();
    let fingerprint = results
        .into_iter()
        .fold(0xcbf2_9ce4_8422_2325, |hash, ([x, z], column)| {
            fold(fold(fold(hash, x as u64), z as u64), column)
        });
    println!(
        "{{\"seed\":{seed},\"radius_blocks\":{radius},\"workers\":{workers},\"reverse\":{reverse},\
          \"spawn\":[{x},{z}],\"columns\":{},\"sections\":{sections},\"wall_ms\":{wall_ms},\
          \"cpu_ms\":{cpu_ms},\"spawn_ms\":{spawn_ms},\"spawn_cpu_ms\":{spawn_cpu_ms},\
          \"bounds_wall_us\":{},\"bounds_cpu_us\":{},\"pages_wall_us\":{},\"pages_cpu_us\":{},\
          \"fingerprint\":\"{fingerprint:016x}\"}}",
        columns.len(),
        work.bounds_us,
        work.bounds_cpu_us,
        work.pages_us,
        work.pages_cpu_us,
    );
    Ok(())
}
