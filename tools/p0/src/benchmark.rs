use std::{hint::black_box, time::Instant};

use block_mesh::UnitQuadBuffer;
use engine_core::{
    BlockEdit, DenseSection, SectionIndex, SectionPosition, SectionStorage, Simulation, World,
};

use crate::{mesh::MeshInput, rustcraft::RustcraftSection, worlds_match};

const REPEATS: usize = 3;
const EDITS: usize = 16_384;
const MESH_REPEATS: usize = 50;
const EDIT_SEED: u64 = 1122;

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let sections = [
        SectionPosition::new([-1, 0, 0]).unwrap(),
        SectionPosition::new([0, 0, 0]).unwrap(),
    ];
    println!(
        "round,initial_states,batch_size,backend,initial_section_bytes,final_section_bytes,edits,edit_ns,meshes,halo_ns,unit_mesh_ns,greedy_mesh_ns,unit_faces,greedy_quads"
    );
    for repeat in 1..=REPEATS {
        for state_count in [1, 17, 257] {
            let initial = initial_edits(sections, state_count);
            let edits = generate_edits(sections, state_count);
            for batch_size in [1, 32] {
                let (dense, rustcraft) = if repeat % 2 == 1 {
                    let dense = measure::<DenseSection>(sections, &initial, &edits, batch_size)?;
                    let candidate =
                        measure::<RustcraftSection>(sections, &initial, &edits, batch_size)?;
                    (dense, candidate)
                } else {
                    let candidate =
                        measure::<RustcraftSection>(sections, &initial, &edits, batch_size)?;
                    let dense = measure::<DenseSection>(sections, &initial, &edits, batch_size)?;
                    (dense, candidate)
                };
                if !worlds_match(dense.simulation.world(), rustcraft.simulation.world()) {
                    return Err(format!(
                        "storage mismatch at {state_count} states and batch {batch_size}"
                    )
                    .into());
                }
                dense.print(repeat, state_count, batch_size, "dense");
                rustcraft.print(repeat, state_count, batch_size, "rustcraft");
            }
        }
    }
    Ok(())
}

fn initial_edits(sections: [SectionPosition; 2], state_count: u32) -> Vec<BlockEdit> {
    sections
        .into_iter()
        .flat_map(|section| {
            SectionIndex::all().map(move |index| BlockEdit {
                position: section
                    .origin()
                    .checked_offset(index.coordinates())
                    .unwrap(),
                state: 1 + index.offset() as u32 % state_count,
            })
        })
        .collect()
}

fn generate_edits(sections: [SectionPosition; 2], state_count: u32) -> Vec<BlockEdit> {
    let mut seed = EDIT_SEED;
    (0..EDITS)
        .map(|_| {
            let bits = next_bits(&mut seed);
            let section = sections[(bits & 1) as usize];
            let position = section
                .origin()
                .checked_offset([
                    ((bits >> 1) & 15) as i32,
                    ((bits >> 5) & 15) as i32,
                    ((bits >> 9) & 15) as i32,
                ])
                .unwrap();
            let state = ((bits >> 32) as u32) % (state_count + 1);
            BlockEdit { position, state }
        })
        .collect()
}

fn next_bits(seed: &mut u64) -> u64 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *seed ^ (*seed >> 29)
}

struct Sample<S> {
    simulation: Simulation<S>,
    initial_section_bytes: usize,
    final_section_bytes: usize,
    edit_ns: u128,
    halo_ns: u128,
    unit_mesh_ns: u128,
    greedy_mesh_ns: u128,
    unit_faces: usize,
    greedy_quads: usize,
}

impl<S> Sample<S> {
    fn print(&self, round: usize, initial_states: u32, batch_size: usize, backend: &str) {
        println!(
            "{round},{initial_states},{batch_size},{backend},{},{},{EDITS},{},{},{},{},{},{},{}",
            self.initial_section_bytes,
            self.final_section_bytes,
            self.edit_ns,
            2 * MESH_REPEATS,
            self.halo_ns,
            self.unit_mesh_ns,
            self.greedy_mesh_ns,
            self.unit_faces,
            self.greedy_quads,
        );
    }
}

fn measure<S: SectionStorage>(
    sections: [SectionPosition; 2],
    initial: &[BlockEdit],
    edits: &[BlockEdit],
    batch_size: usize,
) -> Result<Sample<S>, Box<dyn std::error::Error>> {
    let mut simulation = Simulation::<S>::new(World::new(sections));
    simulation.step(initial)?;
    let initial_section_bytes = simulation.world().storage_bytes() / sections.len();

    let start = Instant::now();
    for batch in edits.chunks(batch_size) {
        black_box(simulation.step(black_box(batch))?);
    }
    let edit_ns = start.elapsed().as_nanos();

    let world = simulation.world();
    let final_section_bytes = world.storage_bytes() / sections.len();
    let mut halo_ns = 0;
    let mut unit_mesh_ns = 0;
    let mut greedy_mesh_ns = 0;
    let mut unit_faces = 0;
    let mut greedy_quads = 0;
    for section in sections {
        let mesh = MeshInput::collect(world, section);
        let counts = mesh.verify()?;
        unit_faces += counts.unit_faces;
        greedy_quads += counts.greedy_quads;
        let mut units = UnitQuadBuffer::new();
        let mut quads = mesh.greedy_buffer();
        mesh.visible_faces(&mut units);
        mesh.greedy_mesh(&mut quads);

        let start = Instant::now();
        for _ in 0..MESH_REPEATS {
            black_box(MeshInput::collect(black_box(world), section));
        }
        halo_ns += start.elapsed().as_nanos();

        let start = Instant::now();
        for _ in 0..MESH_REPEATS {
            mesh.visible_faces(black_box(&mut units));
        }
        unit_mesh_ns += start.elapsed().as_nanos();

        let start = Instant::now();
        for _ in 0..MESH_REPEATS {
            mesh.greedy_mesh(black_box(&mut quads));
        }
        greedy_mesh_ns += start.elapsed().as_nanos();
    }

    Ok(Sample {
        simulation,
        initial_section_bytes,
        final_section_bytes,
        edit_ns,
        halo_ns,
        unit_mesh_ns,
        greedy_mesh_ns,
        unit_faces,
        greedy_quads,
    })
}
