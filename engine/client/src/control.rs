use std::{
    env,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use engine_core::content::{catalog_items, direct_item};
use engine_core::{BlockPosition, BlockState, ControlAction, Game, SECTION_BLOCKS, SmelterModule};
use serde_json::{Value, json};

use crate::materials::MAX_FILE_BYTES;

const POLL: Duration = Duration::from_millis(30);
const APPLY_TIMEOUT: Duration = Duration::from_secs(2);
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
const DOCUMENT_LIMIT: u64 = 4096;
const WIRE_LIMIT: u64 = MAX_FILE_BYTES as u64 + DOCUMENT_LIMIT;
const USAGE: &str = "usage: engine-client control list | catalog | [--session ID] status | status-preview TICKS | locate ore iron | give ITEM [COUNT] | pause | resume | step | save | material-reload FILE | resource-reload | render-radius N | terrain-trees normal|sparse | furnace X Y Z | toggle-furnace X Y Z | deploy-smelter X Y Z | module-load FILE | module-unload | water-feed X Y Z UNITS | water-outlet X Y Z open|closed | lava-pour X Y Z UNITS";

pub(crate) enum Command {
    World(ControlAction),
    SetPaused(bool),
    Step,
    ReloadMaterials(Vec<u8>),
    ReloadPack,
    RenderRadius(u32),
    Save,
}

enum Request {
    Status,
    LocateIron,
    Furnace(BlockPosition),
    Command(Command),
}

impl Request {
    fn from_json(document: Value) -> io::Result<Self> {
        let fields = document.as_array().ok_or_else(|| io::Error::other(USAGE))?;
        let position = |x: &Value, y: &Value, z: &Value| {
            serde_json::from_value::<[i32; 3]>(json!([x, y, z])).map(BlockPosition)
        };
        Ok(match fields.as_slice() {
            [op] if op == "status" => Self::Status,
            [op, duration] if op == "status-preview" => {
                let ticks = duration
                    .as_str()
                    .and_then(|value| value.parse::<u16>().ok())
                    .ok_or_else(|| {
                        io::Error::other("Expected status duration in ticks (0 clears)")
                    })?;
                Self::Command(Command::World(ControlAction::SetStatusPreview(ticks)))
            }
            [op, category, material]
                if op == "locate" && category == "ore" && material == "iron" =>
            {
                Self::LocateIron
            }
            [op] if op == "pause" => Self::Command(Command::SetPaused(true)),
            [op] if op == "resume" => Self::Command(Command::SetPaused(false)),
            [op] if op == "step" => Self::Command(Command::Step),
            [op] if op == "resource-reload" => Self::Command(Command::ReloadPack),
            [op] if op == "save" => Self::Command(Command::Save),
            [op, id, count] if op == "give" => {
                let item = id
                    .as_str()
                    .and_then(direct_item)
                    .ok_or_else(|| io::Error::other("Item is outside the direct catalog"))?;
                let count = count
                    .as_str()
                    .and_then(|text| text.parse::<u16>().ok())
                    .filter(|count| (1..=64).contains(count))
                    .ok_or_else(|| io::Error::other("Expected a quantity from 1 to 64"))?;
                Self::Command(Command::World(ControlAction::GiveDirectItem {
                    item,
                    count,
                }))
            }
            [op, radius] if op == "render-radius" => {
                let radius = radius
                    .as_str()
                    .and_then(crate::view::parse_radius)
                    .ok_or_else(|| {
                        io::Error::other("render-radius needs a section radius from 0 to 32")
                    })?;
                Self::Command(Command::RenderRadius(radius))
            }
            [op, palette] if op == "material-reload" => {
                Self::Command(Command::ReloadMaterials(serde_json::to_vec(palette)?))
            }
            [op, mode] if op == "terrain-trees" => {
                let sparse = match mode.as_str() {
                    Some("normal") => false,
                    Some("sparse") => true,
                    _ => return Err(io::Error::other("Expected terrain-trees normal or sparse")),
                };
                Self::Command(Command::World(ControlAction::SetSparseTrees(sparse)))
            }
            [op, x, y, z] if op == "furnace" => Self::Furnace(position(x, y, z)?),
            [op, x, y, z] if op == "toggle-furnace" => Self::Command(Command::World(
                ControlAction::ToggleFurnaceStrategy(position(x, y, z)?),
            )),
            [op, x, y, z] if op == "deploy-smelter" => Self::Command(Command::World(
                ControlAction::DeployModuleSmelter(position(x, y, z)?),
            )),
            [op, x, y, z, units] if op == "water-feed" => {
                let units = units
                    .as_u64()
                    .and_then(|value| u8::try_from(value).ok())
                    .filter(|&value| value <= engine_core::MAX_WATER_FEED)
                    .ok_or_else(|| io::Error::other("Water feed needs 0 to 8 units per tick"))?;
                Self::Command(Command::World(ControlAction::SetWaterFeed {
                    position: position(x, y, z)?,
                    units,
                }))
            }
            [op, x, y, z, state] if op == "water-outlet" => {
                let open = match state.as_str() {
                    Some("open") => true,
                    Some("closed") => false,
                    _ => return Err(io::Error::other("Expected an open or closed outlet")),
                };
                Self::Command(Command::World(ControlAction::SetWaterOutlet {
                    position: position(x, y, z)?,
                    open,
                }))
            }
            [op, x, y, z, units] if op == "lava-pour" => {
                let units = units
                    .as_u64()
                    .and_then(|value| u8::try_from(value).ok())
                    .filter(|value| (1..=engine_core::WATER_CAPACITY).contains(value))
                    .ok_or_else(|| io::Error::other("Lava dose needs 1 to 128 units"))?;
                Self::Command(Command::World(ControlAction::PourFiniteLava {
                    position: position(x, y, z)?,
                    units,
                }))
            }
            [op, definition] if op == "module-load" => {
                Self::Command(Command::World(ControlAction::SetSmelterModule(Some(
                    serde_json::from_value::<SmelterModule>(definition.clone())?,
                ))))
            }
            [op] if op == "module-unload" => {
                Self::Command(Command::World(ControlAction::SetSmelterModule(None)))
            }
            _ => return Err(io::Error::other(USAGE)),
        })
    }

    fn position(&self) -> Option<BlockPosition> {
        match self {
            Self::Furnace(position)
            | Self::Command(Command::World(
                ControlAction::ToggleFurnaceStrategy(position)
                | ControlAction::DeployModuleSmelter(position),
            )) => Some(*position),
            _ => None,
        }
    }
}

struct Call {
    request: Request,
    deadline: Instant,
    reply: SyncSender<Value>,
}

struct Pending {
    position: Option<BlockPosition>,
    reply: SyncSender<Value>,
}

#[derive(Clone, Copy)]
pub(crate) struct MeshLatency {
    pub(crate) section: [i32; 3],
    pub(crate) edit_tick: u64,
    pub(crate) elapsed_us: u64,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Diagnostics {
    pub(crate) pending_ticks: u64,
    pub(crate) last_mesh: Option<MeshLatency>,
    pub(crate) cached_mesh_sections: usize,
    pub(crate) visible_mesh_sections: usize,
    pub(crate) render_radius: u32,
    pub(crate) view_radius: u32,
    pub(crate) mesh_vertex_bytes: u64,
    pub(crate) last_step_us: Option<u64>,
    pub(crate) last_save: Option<engine_store::SaveStats>,
}

pub(crate) struct Control {
    inbox: Option<Receiver<Call>>,
    pending: Option<Pending>,
    stopping: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Control {
    pub(crate) fn open(world: &Path) -> io::Result<Self> {
        Self::open_at(&session_root()?, world)
    }

    fn open_at(root: &Path, world: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        let id = unique_name();
        let session = root.join(&id);
        fs::create_dir(&session)?;
        let info = json!({
            "session": id,
            "world": fs::canonicalize(world).unwrap_or_else(|_| world.into()).display().to_string(),
        });
        let info_path = session.join("session.json");
        let (sender, inbox) = mpsc::sync_channel(1);
        let stopping = Arc::new(AtomicBool::new(false));
        let stops_worker = stopping.clone();
        let worker_dir = session.clone();
        let worker = (|| {
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&info_path)?;
            serde_json::to_writer(&mut file, &info)?;
            thread::Builder::new()
                .name("sandbox-control".into())
                .spawn(move || serve(&worker_dir, &file, &sender, &stops_worker))
        })();
        if worker.is_err() {
            let _ = fs::remove_file(info_path);
            let _ = fs::remove_dir(session);
        }
        Ok(Self {
            inbox: Some(inbox),
            pending: None,
            stopping,
            worker: Some(worker?),
        })
    }

    pub(crate) fn next_command(
        &mut self,
        game: &Game,
        paused: bool,
        material_revision: u64,
        diagnostics: Diagnostics,
    ) -> Option<Command> {
        if self.pending.is_some() {
            return None;
        }
        let call = self.inbox.as_ref()?.try_recv().ok()?;
        if Instant::now() >= call.deadline {
            let _ = call
                .reply
                .send(error("Request expired before reaching the session"));
            return None;
        }
        let position = call.request.position();
        match call.request {
            Request::LocateIron => {
                let reply = match game.locate_iron() {
                    Ok(Some(BlockPosition(position))) => {
                        let origin = game.player().feet.map(|axis| axis.floor() as i32);
                        let distance = (0..3)
                            .map(|axis| {
                                (f64::from(position[axis]) - f64::from(origin[axis])).powi(2)
                            })
                            .sum::<f64>()
                            .sqrt();
                        json!({"ok": true, "ore": "iron", "position": position, "distance": distance})
                    }
                    Ok(None) => error("No iron deposit in the search radius"),
                    Err(message) => error(message),
                };
                let _ = call.reply.send(reply);
                None
            }
            Request::Command(command) => {
                self.pending = Some(Pending {
                    position,
                    reply: call.reply,
                });
                Some(command)
            }
            Request::Status | Request::Furnace(_) => {
                let result = if position.is_some_and(|pos| furnace_at(game, pos).is_none()) {
                    Err("No furnace at this position")
                } else {
                    Ok("Read")
                };
                let _ = call.reply.send(response(
                    game,
                    position,
                    paused,
                    material_revision,
                    diagnostics,
                    result,
                ));
                None
            }
        }
    }

    pub(crate) fn complete(
        &mut self,
        game: &Game,
        paused: bool,
        material_revision: u64,
        diagnostics: Diagnostics,
        result: Result<&str, &str>,
    ) {
        if let Some(pending) = self.pending.take() {
            let _ = pending.reply.send(response(
                game,
                pending.position,
                paused,
                material_revision,
                diagnostics,
                result,
            ));
        }
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        self.inbox.take();
        self.pending.take();
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn serve(directory: &Path, info: &File, sender: &SyncSender<Call>, stopping: &AtomicBool) {
    let mut last_heartbeat = Instant::now();
    while !stopping.load(Ordering::Acquire) {
        if last_heartbeat.elapsed() >= Duration::from_secs(1) {
            if info.set_modified(SystemTime::now()).is_err() {
                break;
            }
            last_heartbeat = Instant::now();
        }
        if let Some(path) = child_directories(directory)
            .filter(|path| session_id(path.file_name()))
            .find(|path| {
                fs::rename(path.join("request.json"), path.join("processing.json")).is_ok()
            })
        {
            serve_request(&path, sender);
        } else {
            thread::park_timeout(POLL);
        }
    }
    let _ = fs::remove_file(directory.join("session.json"));
    let _ = fs::remove_dir(directory);
}

fn serve_request(path: &Path, sender: &SyncSender<Call>) {
    let result = (|| {
        let document = read_bounded(&path.join("processing.json"), WIRE_LIMIT)?;
        let request = Request::from_json(serde_json::from_slice(&document)?)?;
        if document.len() as u64 > DOCUMENT_LIMIT
            && !matches!(request, Request::Command(Command::ReloadMaterials(_)))
        {
            return Err(io::Error::other("Control document is too large"));
        }
        let (reply, wait) = mpsc::sync_channel(1);
        sender
            .try_send(Call {
                request,
                deadline: Instant::now() + APPLY_TIMEOUT,
                reply,
            })
            .map_err(|failure| io::Error::other(failure.to_string()))?;
        wait.recv_timeout(APPLY_TIMEOUT).map_err(|_| {
            io::Error::other("Game acknowledgement timed out. Query its state before retrying.")
        })
    })()
    .unwrap_or_else(|failure| error(&failure.to_string()));
    let _ = publish_document(path, "response", &result);
}

fn furnace_at(game: &Game, position: BlockPosition) -> Option<&engine_core::Furnace> {
    game.survival()?.furnace(position)
}

fn response(
    game: &Game,
    position: Option<BlockPosition>,
    paused: bool,
    material_revision: u64,
    diagnostics: Diagnostics,
    result: Result<&str, &str>,
) -> Value {
    let mode = game.survival();
    let module = mode.and_then(|survival| survival.smelter_module());
    let furnace = position.and_then(|position| {
        let furnace = furnace_at(game, position)?;
        let smelting = mode?.smelting_rules();
        Some(json!({
            "position": position.0,
            "module_owned": furnace.is_module_owned(),
            "input": furnace.input_count(),
            "output": furnace.output,
            "fuel": furnace.fuel,
            "heat_left": furnace.heat_left,
            "progress": furnace.progress,
            "batch_ticks": furnace.batch_ticks(),
            "next_cycle_ticks": furnace.next_cycle_ticks(smelting),
            "condition": furnace.condition(smelting),
        }))
    });
    let loaded_sections = game.world().section_positions().count();
    json!({
        "ok": result.is_ok(),
        "tick": game.tick(),
        "finite_water": game.world().finite_water().map(engine_core::FiniteWater::balance),
        "finite_lava": game.world().finite_water().map(engine_core::FiniteWater::lava_balance),
        "weather": game.weather(),
        "wildlife": mode.map(|mode| mode.animals()),
        "nutrition": mode.map(|mode| json!({
            "food": mode.food(), "hydration": mode.hydration(), "condition": mode.condition(),
            "protein_fat_vitamins_trace": mode.nutrition(),
        })),
        "player_statuses": mode.into_iter().flat_map(|mode| mode.active_statuses(game.tick())).collect::<Vec<_>>(),
        "terrain_trees": game.terrain_trees().map(|(sparse, revision)| json!({
            "sparse": sparse,
            "revision": revision,
        })),
        "paused": paused,
        "material_revision": material_revision,
        "diagnostics": {
            "loaded_sections": loaded_sections,
            "voxel_payload_bytes": loaded_sections * SECTION_BLOCKS * size_of::<BlockState>(),
            "section_fluid_payload_bytes": game.world().section_fluid_bytes(),
            "pending_ticks": diagnostics.pending_ticks,
            "cached_mesh_sections": diagnostics.cached_mesh_sections,
            "visible_mesh_sections": diagnostics.visible_mesh_sections,
            "render_radius": diagnostics.render_radius,
            "view_radius": diagnostics.view_radius,
            "mesh_vertex_bytes": diagnostics.mesh_vertex_bytes,
            "last_step_us": diagnostics.last_step_us,
            "last_save": diagnostics.last_save,
            "last_edit_to_presented_mesh": diagnostics.last_mesh.map(|sample| json!({
                "section": sample.section,
                "edit_tick": sample.edit_tick,
                "elapsed_us": sample.elapsed_us,
            })),
        },
        "message": match result { Ok(message) | Err(message) => message },
        "module": module,
        "furnace": furnace,
    })
}

fn error(message: &str) -> Value {
    json!({"ok": false, "message": message})
}

fn child_directories(root: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
}

fn session_root() -> io::Result<PathBuf> {
    Ok(local_data_root()?.join("control"))
}

pub(crate) fn local_data_root() -> io::Result<PathBuf> {
    let home = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .filter(|path| path.is_absolute())
        .ok_or_else(|| {
            io::Error::other("Could not find the current user's local data directory")
        })?;
    Ok(home.join("NativeSandbox"))
}

fn unique_name() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}-{}", std::process::id(), now.as_nanos())
}

fn session_id(name: Option<&std::ffi::OsStr>) -> bool {
    name.and_then(|name| name.to_str())
        .and_then(|name| name.split_once('-'))
        .is_some_and(|(pid, nanos)| pid.parse::<u32>().is_ok() && nanos.parse::<u128>().is_ok())
}

fn sessions(root: &Path) -> Vec<Value> {
    child_directories(root)
        .filter(|path| session_id(path.file_name()))
        .filter_map(|path| {
            let file = path.join("session.json");
            let age = fs::metadata(&file)
                .ok()?
                .modified()
                .ok()?
                .elapsed()
                .unwrap_or_default();
            if age >= REPLY_TIMEOUT {
                return None;
            }
            read_document(&file).ok().filter(|session| {
                session["session"].as_str() == path.file_name().and_then(|name| name.to_str())
            })
        })
        .collect()
}

fn read_bounded(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(io::Error::other("Control document must be a regular file"));
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::other("Control document is too large"));
    }
    Ok(bytes)
}

fn read_document(path: &Path) -> io::Result<Value> {
    Ok(serde_json::from_slice(&read_bounded(
        path,
        DOCUMENT_LIMIT,
    )?)?)
}

fn publish_document(directory: &Path, name: &str, document: &Value) -> io::Result<()> {
    let temporary = directory.join(format!("{name}.tmp"));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)?;
    file.write_all(&serde_json::to_vec(document)?)?;
    drop(file);
    fs::rename(temporary, directory.join(format!("{name}.json")))
}

fn send_request(session: &Path, document: &Value) -> io::Result<Value> {
    let directory = session.join(unique_name());
    fs::create_dir(&directory)?;
    let result = (|| {
        publish_document(&directory, "request", document)?;
        let response = directory.join("response.json");
        let start = Instant::now();
        loop {
            match read_document(&response) {
                Ok(result) => return Ok(result),
                Err(failure) if failure.kind() == io::ErrorKind::NotFound => {}
                Err(failure) => return Err(failure),
            }
            if !session.join("session.json").is_file() {
                return Err(io::Error::other("The session closed before responding"));
            }
            if start.elapsed() >= REPLY_TIMEOUT {
                return Err(io::Error::other(
                    "No response from the session. Query its state before retrying a change.",
                ));
            }
            thread::sleep(POLL);
        }
    })();
    for filename in [
        "request.tmp",
        "request.json",
        "processing.json",
        "response.tmp",
        "response.json",
    ] {
        let _ = fs::remove_file(directory.join(filename));
    }
    let _ = fs::remove_dir(directory);
    result
}

pub(crate) fn run_cli(arguments: impl Iterator<Item = OsString>) -> io::Result<()> {
    let arguments: Vec<_> = arguments.collect();
    if arguments.as_slice() == ["catalog"] {
        let items: Vec<_> = catalog_items()
            .map(|(id, item)| {
                json!({
                    "id": id,
                    "name": item.map_or("Air", |item| item.label()),
                    "limit": item.map(|item| item.capacity()),
                    "block": item.map_or(Some(engine_core::AIR), |item| item.block())
                        .and_then(engine_core::block_name),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&items)?);
        return Ok(());
    }
    let root = session_root()?;
    let mut available = sessions(&root);
    if arguments.as_slice() == ["list"] {
        println!("{}", serde_json::to_string_pretty(&available)?);
        return Ok(());
    }
    let command = if let [flag, id, rest @ ..] = arguments.as_slice()
        && flag == "--session"
    {
        if !session_id(Some(id)) {
            return Err(io::Error::other("Invalid session ID"));
        }
        available.retain(|session| session["session"].as_str() == id.to_str());
        rest
    } else {
        arguments.as_slice()
    };
    let [session] = available.as_slice() else {
        return Err(io::Error::other(if available.is_empty() {
            "No matching local debug session is running"
        } else {
            "More than one debug session is running. Use control list and --session ID."
        }));
    };
    let id = session["session"]
        .as_str()
        .expect("listed session has a validated ID");
    let coordinate = |value: &OsString| {
        value
            .to_str()
            .and_then(|value| value.parse::<i32>().ok())
            .ok_or_else(|| io::Error::other("Coordinates must be signed 32-bit integers"))
    };
    let document = match command {
        [op] if op == "status"
            || op == "module-unload"
            || op == "pause"
            || op == "resume"
            || op == "resource-reload"
            || op == "save"
            || op == "step" =>
        {
            json!([op.to_str()])
        }
        [op, x, y, z] if op == "furnace" || op == "toggle-furnace" || op == "deploy-smelter" => {
            json!([op.to_str(), coordinate(x)?, coordinate(y)?, coordinate(z)?])
        }
        [op, x, y, z, units] if op == "water-feed" || op == "lava-pour" => {
            json!([
                op.to_str(),
                coordinate(x)?,
                coordinate(y)?,
                coordinate(z)?,
                coordinate(units)?
            ])
        }
        [op, x, y, z, state] if op == "water-outlet" => {
            json!([
                "water-outlet",
                coordinate(x)?,
                coordinate(y)?,
                coordinate(z)?,
                state.to_str()
            ])
        }
        [op, category, material] if op == "locate" && category == "ore" && material == "iron" => {
            json!(["locate", "ore", "iron"])
        }
        [op, file] if op == "module-load" => {
            json!(["module-load", read_document(Path::new(file))?])
        }
        [op, file] if op == "material-reload" => {
            let palette = serde_json::from_slice::<Value>(&read_bounded(
                Path::new(file),
                MAX_FILE_BYTES as u64,
            )?)?;
            json!(["material-reload", palette])
        }
        [op, value] if op == "terrain-trees" || op == "render-radius" || op == "status-preview" => {
            json!([op.to_str(), value.to_str()])
        }
        [op, id] if op == "give" => json!(["give", id.to_str(), "1"]),
        [op, id, count] if op == "give" => json!(["give", id.to_str(), count.to_str()]),
        _ => return Err(io::Error::other(USAGE)),
    };
    let reply = send_request(&root.join(id), &document)?;
    println!("{}", serde_json::to_string_pretty(&reply)?);
    if reply["ok"] == true {
        Ok(())
    } else {
        Err(io::Error::other(
            reply["message"]
                .as_str()
                .unwrap_or("Control failed")
                .to_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use engine_core::{Action, Motion, Outcome};

    use super::*;

    #[test]
    fn requests_are_applied_by_game_steps_and_validation_keeps_active_state() {
        let root = env::temp_dir().join(format!("sandbox-control-test-{}", unique_name()));
        let mut control = Control::open_at(&root, Path::new("control-test.sqlite3")).unwrap();
        let list = sessions(&root);
        assert_eq!(list.len(), 1);
        let session = root.join(list[0]["session"].as_str().unwrap());
        let client = thread::spawn(move || {
            let send = |document| send_request(&session, &document).unwrap();
            let before = send(json!(["furnace", 5, 1, 5]));
            assert_eq!(before["furnace"]["next_cycle_ticks"], 200);
            assert_eq!(before["diagnostics"]["loaded_sections"], 1);
            assert_eq!(before["diagnostics"]["voxel_payload_bytes"], 16_384);
            assert!(before["diagnostics"]["last_edit_to_presented_mesh"].is_null());
            assert!(before["terrain_trees"].is_null());
            assert_eq!(send(json!(["give", "minecraft:paper", "3"]))["ok"], true);
            assert_eq!(send(json!(["give", "minecraft:pumpkin", "1"]))["ok"], false);
            assert_eq!(send(json!(["give", "minecraft:paper", "0"]))["ok"], false);
            assert_eq!(send(json!(["lava-pour", 3, 15, 3, 129]))["ok"], false);
            let wrong_world = send(json!(["lava-pour", 3, 15, 3, 64]));
            assert_eq!(wrong_world["message"], "Open a finite fluid lab");
            let fixed = send(json!(["terrain-trees", "sparse"]));
            assert_eq!(fixed["ok"], false);
            assert!(fixed["terrain_trees"].is_null());
            let updated = send(json!(["toggle-furnace", 5, 1, 5]));
            assert_eq!(updated["ok"], true);
            assert!(updated["tick"].as_u64() > before["tick"].as_u64());
            assert_eq!(updated["furnace"]["next_cycle_ticks"], 100);
            assert_eq!(
                send(json!(["furnace", 7, 1, 5]))["furnace"]["next_cycle_ticks"],
                200
            );
            assert_eq!(send(json!(["furnace", -1, 1, 5]))["ok"], false);
            let load = |revision, schema| {
                send(
                    json!(["module-load", {"revision": revision, "state_schema": schema, "cycle_ticks": 80}]),
                )
            };
            assert_eq!(load(2, 1)["module"]["revision"], 2);
            let deployed = send(json!(["deploy-smelter", 6, 1, 5]));
            assert_eq!(deployed["ok"], true);
            assert_eq!(deployed["furnace"]["next_cycle_ticks"], 80);
            assert_eq!(send(json!(["deploy-smelter", 6, 1, 5]))["ok"], false);
            let rejected = load(3, 9);
            assert_eq!(rejected["ok"], false);
            assert_eq!(rejected["module"]["revision"], 2);
            assert!(send(json!(["module-unload"]))["module"].is_null());
            assert!(send(json!(["furnace", 6, 1, 5]))["furnace"]["next_cycle_ticks"].is_null());
        });
        let mut game = Game::runtime_lab();
        while !client.is_finished() {
            let diagnostics = Diagnostics::default();
            if let Some(command) = control.next_command(&game, false, 0, diagnostics) {
                let Command::World(action) = command else {
                    panic!("test client sent an unexpected command")
                };
                let step = game.step(Motion::default(), &[Action::Control(action)]);
                let Outcome::Control(result) = step.outcomes[0] else {
                    panic!("game returned an unexpected outcome")
                };
                control.complete(&game, false, 0, diagnostics, result);
            }
            thread::sleep(POLL);
        }
        client.join().unwrap();
        assert_eq!(
            game.survival()
                .unwrap()
                .inventory()
                .count(engine_core::content::Item::Paper),
            3
        );
        drop(control);
        assert!(sessions(&root).is_empty());
        fs::remove_dir(root).unwrap();
    }
}
