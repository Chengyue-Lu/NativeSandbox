use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io,
    ops::RangeInclusive,
    sync::{Arc, Mutex, mpsc},
    thread,
};

use engine_core::{DenseSection, SectionPosition, TerrainColumn, TerrainPreview};

use crate::{
    view::Interest,
    worldgen_bench::{Timer, Work},
};

type Column = [i32; 2];

pub(crate) struct PreviewColumn {
    pub(crate) position: Column,
    pub(crate) surface: RangeInclusive<i32>,
    pub(crate) pages: Vec<(SectionPosition, DenseSection)>,
    pub(crate) work: Work,
}

pub(crate) struct PreviewQueue {
    request: mpsc::SyncSender<Request>,
    result: mpsc::Receiver<(u64, PreviewColumn)>,
    planned: VecDeque<Column>,
    inflight: BTreeSet<Column>,
    workers: usize,
}

struct Request {
    position: Column,
    source: TerrainColumn,
    revision: u64,
    benchmark: bool,
}

pub(crate) fn columns(view: Interest) -> impl Iterator<Item = Column> {
    let [x, z] = view.center;
    let radius = view.radius as i32;
    (x - radius..=x + radius).flat_map(move |x| (z - radius..=z + radius).map(move |z| [x, z]))
}

pub(crate) fn includes(view: Interest, [x, z]: Column) -> bool {
    x.abs_diff(view.center[0]).max(z.abs_diff(view.center[1])) <= view.radius
}

fn build(request: Request) -> PreviewColumn {
    let timer = Timer::start(request.benchmark);
    let [x, z] = request.position;
    let terrain = request.source.prepare();
    let surface = terrain.surface_mesh_sections();
    // Include the page below the surface meshes. Air above the envelope is implicit.
    let pages = (surface.start() - 1..=*surface.end())
        .filter_map(|y| {
            terrain
                .section(y)
                .map(|page| (SectionPosition::new([x, y, z]).unwrap(), page))
        })
        .collect();
    PreviewColumn {
        position: request.position,
        surface,
        pages,
        work: Timer::stop(timer),
    }
}

impl PreviewQueue {
    pub(crate) fn new() -> io::Result<Self> {
        let cpus = thread::available_parallelism().map_or(1, |count| count.get());
        let workers = (cpus / 2).clamp(1, 6);
        let (request, jobs) = mpsc::sync_channel::<Request>(workers * 3);
        let (done, result) = mpsc::channel();
        let jobs = Arc::new(Mutex::new(jobs));
        for index in 0..workers {
            let jobs = Arc::clone(&jobs);
            let done = done.clone();
            thread::Builder::new()
                .name(format!("terrain-preview-{index}"))
                .spawn(move || {
                    loop {
                        let Ok(request) = jobs.lock().expect("preview receiver").recv() else {
                            break;
                        };
                        let revision = request.revision;
                        if done.send((revision, build(request))).is_err() {
                            break;
                        }
                    }
                })?;
        }
        Ok(Self {
            request,
            result,
            planned: VecDeque::new(),
            inflight: BTreeSet::new(),
            workers,
        })
    }

    pub(crate) fn plan(
        &mut self,
        visible: Interest,
        warm: Option<Interest>,
        terrain: TerrainPreview<'_>,
        loaded: &BTreeMap<Column, RangeInclusive<i32>>,
    ) {
        let mut wanted: Vec<_> = columns(visible)
            .chain(
                warm.into_iter()
                    .flat_map(columns)
                    .filter(|&pos| !includes(visible, pos)),
            )
            .filter(|pos| !loaded.contains_key(pos) && terrain.column(*pos).is_some())
            .collect();
        wanted.sort_unstable_by_key(|&[x, z]| {
            let dx = x.abs_diff(visible.center[0]);
            let dz = z.abs_diff(visible.center[1]);
            (!includes(visible, [x, z]), dx.max(dz), dx + dz, x, z)
        });
        self.planned = wanted.into();
    }

    pub(crate) fn receive(&mut self) -> Option<(u64, PreviewColumn)> {
        let (revision, column) = self.result.try_recv().ok()?;
        self.inflight.remove(&column.position);
        Some((revision, column))
    }

    pub(crate) fn queue(
        &mut self,
        terrain: TerrainPreview<'_>,
        loaded: &BTreeMap<Column, RangeInclusive<i32>>,
        benchmark: bool,
        entering: bool,
    ) {
        let limit = self.workers * if entering { 4 } else { 3 };
        for _ in self.inflight.len()..limit {
            let Some(position) = self.planned.pop_front() else {
                break;
            };
            if loaded.contains_key(&position) {
                continue;
            }
            if self.inflight.contains(&position) {
                // A plan change may have re-requested an old revision. Retry after it returns.
                self.planned.push_back(position);
                continue;
            }
            let source = terrain
                .column(position)
                .expect("only valid columns are planned");
            let request = Request {
                position,
                source,
                revision: terrain.revision(),
                benchmark,
            };
            if self.request.try_send(request).is_err() {
                self.planned.push_front(position);
                break;
            }
            self.inflight.insert(position);
        }
    }

    pub(crate) fn has_work_in(&self, interest: Interest) -> bool {
        self.planned
            .iter()
            .chain(&self.inflight)
            .any(|&pos| includes(interest, pos))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_jobs_capture_the_rule_revision_instead_of_reading_mutable_state() {
        let mut game = engine_core::Game::stone_age_world(1122);
        let position = [21, 15];
        let before = game.terrain_preview().unwrap();
        let request = Request {
            position,
            source: before.column(position).unwrap(),
            revision: before.revision(),
            benchmark: false,
        };
        let before_revision = request.revision;
        let expected = before.column(position).unwrap().prepare();
        game.step(
            engine_core::Motion::default(),
            &[engine_core::Action::Control(
                engine_core::ControlAction::SetSparseTrees(true),
            )],
        );
        assert_ne!(game.terrain_preview().unwrap().revision(), before_revision);
        let result = build(request);
        for (position, page) in result.pages {
            assert_eq!(
                page.states(),
                expected
                    .section(position.coordinates()[1])
                    .unwrap()
                    .states()
            );
        }
    }
}
