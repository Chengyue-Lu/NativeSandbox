use engine_core::{BlockEdit, BlockPosition, DenseSection, SectionPosition, Simulation, World};
use serde::Deserialize;

use crate::{mesh::MeshInput, rustcraft::RustcraftSection, worlds_match};

pub const DEFAULT_FIXTURE: &str = include_str!("../../../fixtures/p0/two_sections.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    sections: Vec<[i32; 3]>,
    steps: Vec<FixtureStep>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureStep {
    edits: Vec<FixtureEdit>,
    expected_faces: usize,
    expected_dirty_sections: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureEdit {
    position: [i32; 3],
    state: u32,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Frame {
    pub step: u64,
    pub dirty_sections: usize,
    pub visible_faces: usize,
    pub greedy_quads: usize,
}

pub fn replay(data: &str) -> Result<Vec<Frame>, Box<dyn std::error::Error>> {
    let fixture: Fixture = serde_json::from_str(data)?;
    let sections = fixture
        .sections
        .into_iter()
        .map(|coordinates| {
            SectionPosition::new(coordinates)
                .ok_or_else(|| format!("invalid section {coordinates:?}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if sections.is_empty() || fixture.steps.is_empty() {
        return Err("fixture needs at least one section and one step".into());
    }

    let mut dense = Simulation::<DenseSection>::new(World::new(sections.iter().copied()));
    let mut rustcraft = Simulation::<RustcraftSection>::new(World::new(sections.iter().copied()));
    let mut frames = Vec::new();
    for step in fixture.steps {
        let edits: Vec<_> = step
            .edits
            .into_iter()
            .map(|edit| BlockEdit {
                position: BlockPosition(edit.position),
                state: edit.state,
            })
            .collect();
        let reference = dense.step(&edits)?;
        let candidate = rustcraft.step(&edits)?;
        if reference != candidate || !worlds_match(dense.world(), rustcraft.world()) {
            return Err(format!("storage backends differ at step {}", reference.step).into());
        }

        let mut visible_faces = 0;
        let mut greedy_quads = 0;
        for section in dense.world().section_positions() {
            let mesh = MeshInput::collect(dense.world(), section).verify()?;
            visible_faces += mesh.unit_faces;
            greedy_quads += mesh.greedy_quads;
        }

        let dirty_sections = reference.dirty_sections.len();
        if visible_faces != step.expected_faces || dirty_sections != step.expected_dirty_sections {
            return Err(format!(
                "step {} expected {} faces and {} dirty sections, got {visible_faces} faces and {dirty_sections} dirty sections",
                reference.step, step.expected_faces, step.expected_dirty_sections,
            ).into());
        }
        frames.push(Frame {
            step: reference.step,
            dirty_sections,
            visible_faces,
            greedy_quads,
        });
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_boundary_replay_is_repeatable() {
        let first = replay(DEFAULT_FIXTURE).unwrap();
        assert_eq!(first, replay(DEFAULT_FIXTURE).unwrap());
        assert_eq!(
            first
                .iter()
                .map(|step| step.visible_faces)
                .collect::<Vec<_>>(),
            [6, 10, 6, 10, 10]
        );
        assert_eq!(first[3].greedy_quads, 6);
        assert_eq!(first[4].dirty_sections, 0);
    }
}
