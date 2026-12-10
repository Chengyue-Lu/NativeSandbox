use std::{
    collections::BTreeMap,
    f32::consts::{FRAC_PI_2, PI},
    fs::{File, OpenOptions},
    io::{self, BufWriter, Read, Write},
    num::NonZeroUsize,
    path::Path,
    time::{Duration, Instant},
};

use engine_core::{
    AIR, Action, BlockEdit, BlockPosition, ControlAction, Game, GameStep, Motion, Player,
    TICK_INTERVAL, TerrainEdit, block_state,
    content::{LAVA_SOURCE, SPRING},
};

use crate::{mesh::MeshWorker, render::Renderer};

pub const WARMUP: u64 = 15;
const EMPTY_FLUID_COLUMNS: &str = ",,,,,,,,,";

enum ReplayAction {
    Apply(ControlAction),
    RemoveSource(BlockPosition),
}

pub struct Profile {
    output: BufWriter<File>,
    start: Instant,
    last_present: Instant,
    pub through_tick: u64,
    pub fixed_camera: bool,
    terrain: BTreeMap<u64, Vec<ReplayAction>>,
}

impl Profile {
    pub fn open(
        path: &Path,
        seconds: u64,
        tick: u64,
        terrain: Option<&Path>,
        fixed_camera: bool,
    ) -> io::Result<Self> {
        let ticks = (WARMUP + seconds) * (1_000 / TICK_INTERVAL.as_millis() as u64);
        let through_tick = tick
            .checked_add(ticks)
            .ok_or_else(|| io::Error::other("profile would exceed the maximum world tick"))?;
        let terrain = terrain.map_or_else(
            || Ok(BTreeMap::new()),
            |path| read_terrain(path, tick..through_tick),
        )?;
        let mut output =
            BufWriter::new(OpenOptions::new().write(true).create_new(true).open(path)?);
        writeln!(
            output,
            "event,elapsed_us,tick,present_interval_us,tick_us,backlog,width,height,cached,visible,vertex_bytes,wanted,in_flight,queued,discarded,max_result_age_us,upload_us,hopper_moves,fluid_edits,blended_faces,redraw_us,acquire_us,submit_present_us,surface_misses,failed_acquire_us,terrain_placed,terrain_removed,water_edits,lava_edits,fluid_reactions,drops_spawned,drops_removed,drops_burned,drops_expired,bin_lids_opened,bin_lids_closed,fluid_pending,visible_bins,moving_lids,bin_upload_bytes,fires_spread,fires_extinguished,fires_expired,fluid_examined,fluid_unchanged,fluid_ready,fluid_missing_terrain,fluid_scheduled,fluid_due,fluid_max_ready_wait_ticks,fluid_max_overdue_ticks,fluid_skipped_notices"
        )?;
        let now = Instant::now();
        Ok(Self {
            output,
            start: now,
            last_present: now,
            through_tick,
            fixed_camera,
            terrain,
        })
    }

    pub fn start(&mut self, now: Instant) {
        self.start = now;
        self.last_present = now;
    }

    pub fn append_actions(&mut self, game: &Game, actions: &mut Vec<Action>) {
        if let Some(entries) = self.terrain.remove(&game.tick()) {
            actions.extend(entries.into_iter().filter_map(|entry| {
                let action = match entry {
                    ReplayAction::Apply(action) => action,
                    ReplayAction::RemoveSource(position) => {
                        if !matches!(game.world().block(position), Some(SPRING | LAVA_SOURCE)) {
                            return None;
                        }
                        ControlAction::EditTerrain(TerrainEdit::Set(BlockEdit {
                            position,
                            state: AIR,
                        }))
                    }
                };
                Some(Action::Control(action))
            }));
        }
    }

    pub fn tick(
        &mut self,
        tick: u64,
        elapsed_us: u64,
        backlog: u128,
        step: &GameStep,
    ) -> io::Result<()> {
        writeln!(
            self.output,
            "tick,{},{tick},,{elapsed_us},{backlog},,,,,,,,,,,,{},{},,,,,,,{},{},{},{},{},{},{},{},{},{},{},{},,,,{},{},{},{},{},{},{},{},{},{},{},{}",
            self.start.elapsed().as_micros(),
            step.hopper_moves,
            step.fluid_edits,
            step.terrain_placed,
            step.terrain_removed,
            step.fluids.water,
            step.fluids.lava,
            step.fluids.rock,
            step.drops_spawned,
            step.drops_removed,
            step.drops_burned,
            step.drops_expired,
            step.bin_lids_opened,
            step.bin_lids_closed,
            step.fluids.pending,
            step.fire.spread,
            step.fire.extinguished,
            step.fire.expired,
            step.fluids.examined,
            step.fluids.unchanged,
            step.fluids.ready,
            step.fluids.missing_terrain,
            step.fluids.scheduled,
            step.fluids.due,
            step.fluids.max_ready_wait,
            step.fluids.max_overdue_wait,
            step.fluids.skipped_notices,
        )
    }

    pub fn frame(
        &mut self,
        tick: u64,
        renderer: &Renderer,
        mesh: &MeshWorker,
        work: crate::mesh::PollStats,
        upload: Duration,
        redraw_started: Instant,
    ) -> io::Result<()> {
        let now = Instant::now();
        let interval = now - std::mem::replace(&mut self.last_present, now);
        let (width, height) = renderer.size();
        let (cached, visible, vertex_bytes) = renderer.view_stats();
        let (wanted, in_flight) = mesh.queue_sizes();
        let timing = renderer.present_timing();
        let (visible_bins, moving_lids, bin_upload_bytes) = renderer.bin_stats();
        writeln!(
            self.output,
            "frame,{},{tick},{},,,{width},{height},{cached},{visible},{vertex_bytes},{wanted},{in_flight},{},{},{},{},,,{},{},{},{},{},{},,,,,,,,,,,,,{visible_bins},{moving_lids},{bin_upload_bytes},,,{EMPTY_FLUID_COLUMNS}",
            (now - self.start).as_micros(),
            interval.as_micros(),
            work.queued,
            work.stale,
            work.max_result_age_us,
            upload.as_micros(),
            renderer.blended_faces(),
            (now - redraw_started).as_micros(),
            timing.acquire_us,
            timing.submit_present_us,
            timing.surface_misses,
            timing.failed_acquire_us,
        )
    }

    pub fn finish(&mut self) -> io::Result<()> {
        self.output.flush()
    }

    pub fn visibility(&mut self, event: &str, tick: u64, state: bool) -> io::Result<()> {
        writeln!(
            self.output,
            "{event},{},{tick},{}{}{EMPTY_FLUID_COLUMNS}",
            self.start.elapsed().as_micros(),
            u8::from(state),
            ",".repeat(39),
        )
    }
}

fn read_terrain(
    path: &Path,
    ticks: std::ops::Range<u64>,
) -> io::Result<BTreeMap<u64, Vec<ReplayAction>>> {
    const MAX_BYTES: usize = 4 * 1024 * 1024;
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES {
        return Err(io::Error::other("terrain replay exceeds 4 MiB"));
    }
    let records: Vec<(u64, Vec<i32>, String)> = serde_json::from_slice(&bytes)?;
    let mut replay = BTreeMap::<u64, Vec<ReplayAction>>::new();
    for (tick, coords, operation) in records {
        if !ticks.contains(&tick) {
            return Err(io::Error::other(
                "terrain replay Tick is outside the profile",
            ));
        }
        let action = if matches!(operation.as_str(), "bins-open" | "bins-close") {
            let [shard, shards] = coords.as_slice() else {
                return Err(io::Error::other("bin replay needs shard and shard count"));
            };
            let (Ok(shard), Some(shards)) = (
                usize::try_from(*shard),
                usize::try_from(*shards).ok().and_then(NonZeroUsize::new),
            ) else {
                return Err(io::Error::other("invalid bin replay shard"));
            };
            if shard >= shards.get() {
                return Err(io::Error::other("bin replay shard must precede its count"));
            }
            ReplayAction::Apply(ControlAction::SetBinLids {
                open: operation == "bins-open",
                shard,
                shards,
            })
        } else {
            let coords = coords
                .try_into()
                .map_err(|_| io::Error::other("terrain replay needs x/y/z"))?;
            let position = BlockPosition(coords);
            if operation == "remove-fluid-source" {
                replay
                    .entry(tick)
                    .or_default()
                    .push(ReplayAction::RemoveSource(position));
                continue;
            }
            if let Some(units) = operation.strip_prefix("lava-pour:") {
                let units = units
                    .parse::<u8>()
                    .ok()
                    .filter(|units| (1..=engine_core::WATER_CAPACITY).contains(units))
                    .ok_or_else(|| io::Error::other("invalid replay lava dose"))?;
                ReplayAction::Apply(ControlAction::PourFiniteLava { position, units })
            } else if let Some(units) = operation.strip_prefix("water-feed:") {
                let units = units
                    .parse::<u8>()
                    .ok()
                    .filter(|&units| units <= engine_core::MAX_WATER_FEED)
                    .ok_or_else(|| io::Error::other("invalid replay water feed"))?;
                ReplayAction::Apply(ControlAction::SetWaterFeed { position, units })
            } else if operation == "water-outlet-open" {
                ReplayAction::Apply(ControlAction::SetWaterOutlet {
                    position,
                    open: true,
                })
            } else if operation == "harvest" {
                ReplayAction::Apply(ControlAction::EditTerrain(TerrainEdit::Harvest(position)))
            } else {
                let state = block_state(&operation)
                    .ok_or_else(|| io::Error::other("unknown terrain replay block"))?;
                ReplayAction::Apply(ControlAction::EditTerrain(TerrainEdit::Set(BlockEdit {
                    position,
                    state,
                })))
            }
        };
        replay.entry(tick).or_default().push(action);
    }
    Ok(replay)
}

pub fn motion(tick: u64, player: Player, turns: bool) -> Motion {
    let leg = tick % 1152;
    let yaw = if leg < 576 { FRAC_PI_2 } else { PI + FRAC_PI_2 };
    let walk = f32::from(leg % 576 < 500);
    if turns {
        let phase = tick % 240;
        let turn = ((phase as f32 - 70.0) / 6.0).clamp(0.0, 1.0)
            - ((phase as f32 - 150.0) / 6.0).clamp(0.0, 1.0);
        let direction = if (tick / 240).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let heading = yaw + turn * PI * direction;
        let (sine, cosine) = (heading - yaw).sin_cos();
        return Motion {
            forward: walk * cosine,
            right: -walk * sine,
            look: [heading - player.yaw, -0.12 - player.pitch],
            ..Default::default()
        };
    }
    Motion {
        forward: walk,
        look: [yaw - player.yaw, -0.12 - player.pitch],
        ..Default::default()
    }
}
