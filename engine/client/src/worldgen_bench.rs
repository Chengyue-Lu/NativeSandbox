use std::{
    collections::BTreeMap,
    io,
    time::{Duration, Instant},
};

use cpu_time::{ProcessTime, ThreadTime};
use serde::Serialize;

#[derive(Clone, Copy, Default, Serialize)]
pub(crate) struct Work {
    pub(crate) wall_us: u64,
    cpu_us: u64,
    calls: u64,
}

impl std::ops::AddAssign for Work {
    fn add_assign(&mut self, other: Self) {
        self.wall_us += other.wall_us;
        self.cpu_us += other.cpu_us;
        self.calls += other.calls;
    }
}

pub(crate) struct Timer {
    wall: Instant,
    cpu: ThreadTime,
}

impl Timer {
    pub(crate) fn start(enabled: bool) -> Option<Self> {
        enabled.then(|| Self {
            wall: Instant::now(),
            cpu: ThreadTime::now(),
        })
    }

    pub(crate) fn stop(timer: Option<Self>) -> Work {
        timer.map_or_else(Work::default, |timer| Work {
            wall_us: timer.wall.elapsed().as_micros() as u64,
            cpu_us: timer.cpu.elapsed().as_micros() as u64,
            calls: 1,
        })
    }
}

#[derive(Clone, Copy, Default, Serialize)]
pub(crate) struct MeshWork {
    pub(crate) preview: Work,
    pub(crate) capture: Work,
    pub(crate) sky: Work,
    pub(crate) lighting: Work,
    pub(crate) mesh: Work,
}

impl std::ops::AddAssign for MeshWork {
    fn add_assign(&mut self, other: Self) {
        self.preview += other.preview;
        self.capture += other.capture;
        self.sky += other.sky;
        self.lighting += other.lighting;
        self.mesh += other.mesh;
    }
}

pub(crate) struct EntryBenchmark {
    pub(crate) radius: u32,
    pub(crate) player_default: bool,
    pub(crate) mesh: MeshWork,
    pub(crate) upload: Work,
    start: Instant,
    cpu: ProcessTime,
    stages: BTreeMap<&'static str, Work>,
    last_frame: Option<Instant>,
    playable: Option<(Duration, Duration)>,
    complete: Option<(Duration, Duration)>,
    background_frames_us: Vec<u64>,
    steady_frames_us: Vec<u64>,
    initial_sections: usize,
    entry_sections: Option<usize>,
    prepared_columns: Option<usize>,
}

impl EntryBenchmark {
    pub(crate) fn new(radius: u32, player_default: bool) -> Self {
        Self {
            radius,
            player_default,
            mesh: MeshWork::default(),
            upload: Work::default(),
            start: Instant::now(),
            cpu: ProcessTime::now(),
            stages: BTreeMap::new(),
            last_frame: None,
            playable: None,
            complete: None,
            background_frames_us: Vec::new(),
            steady_frames_us: Vec::new(),
            initial_sections: 0,
            entry_sections: None,
            prepared_columns: None,
        }
    }

    pub(crate) fn stage(&mut self, name: &'static str, timer: Option<Timer>) {
        *self.stages.entry(name).or_default() += Timer::stop(timer);
    }

    pub(crate) fn residents(&mut self, count: usize) {
        self.initial_sections = count;
    }

    pub(crate) fn entry(&mut self, sections: usize) {
        self.entry_sections = Some(sections);
    }

    pub(crate) fn frame(&mut self, full: bool, prepared_columns: usize) -> io::Result<bool> {
        let now = Instant::now();
        let since_start = now - self.start;
        self.playable
            .get_or_insert_with(|| (since_start, self.cpu.elapsed()));
        if full && self.complete.is_none() {
            self.complete = Some((since_start, self.cpu.elapsed()));
            self.prepared_columns = Some(prepared_columns);
        }
        if let Some(last) = self.last_frame.replace(now) {
            let frames = if self.complete.is_some() {
                &mut self.steady_frames_us
            } else {
                &mut self.background_frames_us
            };
            frames.push((now - last).as_micros() as u64);
        }
        let Some((complete, complete_cpu)) = self.complete else {
            return Ok(false);
        };
        if since_start - complete < Duration::from_secs(3) {
            return Ok(false);
        }
        let (playable, playable_cpu) = self.playable.expect("frame was presented");
        let report = serde_json::json!({
            "radius_blocks": self.radius * engine_core::SECTION_EDGE as u32,
            "player_default": self.player_default,
            "initial_sections": self.initial_sections,
            "prepared_columns_including_halo": self.prepared_columns,
            "entry_sections": self.entry_sections,
            "playable_ms": playable.as_secs_f64() * 1e3,
            "playable_process_cpu_ms": playable_cpu.as_secs_f64() * 1e3,
            "complete_ms": complete.as_secs_f64() * 1e3,
            "complete_process_cpu_ms": complete_cpu.as_secs_f64() * 1e3,
            "stages": self.stages,
            "mesh_stages": self.mesh,
            "upload": self.upload,
            "background_frames_us": self.background_frames_us,
            "steady_frames_us": self.steady_frames_us,
        });
        use io::Write;
        writeln!(io::stdout().lock(), "worldgen-bench {report}")?;
        Ok(true)
    }
}
