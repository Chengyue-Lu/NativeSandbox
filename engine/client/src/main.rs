macro_rules! visual_bytes {
    ($path:literal) => {
        include_bytes!(concat!(env!("MC_PIXEL_ASSETS"), "/", $path))
    };
}

macro_rules! visual_str {
    ($path:literal) => {
        include_str!(concat!(env!("MC_PIXEL_ASSETS"), "/", $path))
    };
}

mod actor;
mod animal_art;
mod audio;
mod bindings;
mod block_model;
mod cartography;
mod catalog;
mod catalog_data;
mod character_assets;
mod character_model;
mod control;
mod font;
mod gpu_profile;
mod hud;
mod launcher;
mod light;
mod materials;
mod mesh;
mod pause;
mod player_skin;
mod profile;
mod render;
mod resource_pack;
mod terrain_queue;
mod view;
mod visual_assets;
mod worldgen_bench;

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use engine_core::{
    Action, BlockPosition, BlockState, CraftingStation, Game, HeldUse, HotbarPickup, InventorySlot,
    Motion, Outcome, Player, SECTION_MATERIALS, SectionPosition, SlotAction, SurvivalAction,
    TICK_INTERVAL, block_name,
    content::{
        CRAFTING_TABLE, FURNACE, HOPPER, Item, MODULE_SMELTER, SIGNAL_SWITCH, SIGNAL_SWITCH_ON,
        STONE_BOUND_CHEST, Stack, WOODEN_BOX, is_farmland,
    },
};
use engine_store::WorldStore;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, ModifiersState, PhysicalKey},
    window::{CursorGrabMode, Fullscreen, Window, WindowId},
};

use crate::{
    actor::{Animation, Gesture, Hand},
    cartography::{Cartography, MapView, Minimap},
    materials::PlayerSkin,
    mesh::MeshWorker,
    player_skin::LocalSkin,
    render::Renderer,
    resource_pack::{PackPixels, PackSource},
    view::Perspective,
    worldgen_bench::{EntryBenchmark, Timer},
};

const TITLE: &str = "Native Sandbox · Mineral Courtyard";
fn lookup_tab(key: KeyCode) -> Option<hud::lookup::Tab> {
    match key {
        KeyCode::KeyR => Some(hud::lookup::Tab::Obtain),
        KeyCode::KeyU => Some(hud::lookup::Tab::Uses),
        _ => None,
    }
}

const SURVIVAL_TITLE: &str = "Native Sandbox · Survival prototype";
const DEFAULT_SEED: u64 = 1122;
const FRAME_INTERVAL: Duration = Duration::from_millis(16);
const ENTRY_PLAY_RADIUS: u32 = 3;
const NEW_WORLD_PREVIEW_RADIUS: u32 = 32;

#[derive(Clone, Copy)]
enum EntryBenchmarkTarget {
    MeshRadius(u32),
    PlayerDefault,
}

struct Options {
    world: PathBuf,
    smoke: bool,
    courtyard: bool,
    seed: Option<u64>,
    runtime_lab: bool,
    streaming: bool,
    geology: bool,
    stone_age: bool,
    debug: bool,
    module_manifest: Option<PathBuf>,
    resource_pack: Option<PackSource>,
    render_radius: u32,
    view_radius: Option<u32>,
    frame_interval: Duration,
    vsync: bool,
    flat_lighting: bool,
    perspective: Perspective,
    skin: PlayerSkin,
    skin_path: Option<PathBuf>,
    capture_path: Option<PathBuf>,
    capture_water_panel: bool,
    capture_water_flow: bool,
    profile: Option<(PathBuf, u64)>,
    profile_actions: Option<PathBuf>,
    profile_route: profile::Route,
    profile_window: profile::WindowConfig,
    benchmark_entry: Option<EntryBenchmarkTarget>,
}

impl Options {
    fn parse() -> Result<Self, &'static str> {
        let mut arguments = std::env::args_os().skip(1);
        let mut world = None;
        let mut smoke = false;
        let mut courtyard = false;
        let mut seed = None;
        let mut runtime_lab = false;
        let mut streaming = false;
        let mut geology = false;
        let mut stone_age = false;
        let mut debug = false;
        let mut module_manifest = None;
        let mut resource_pack = None;
        let mut resource_base = None;
        let mut render_radius = view::DEFAULT_RADIUS;
        let mut view_radius = None;
        let mut frame_interval = FRAME_INTERVAL;
        let mut vsync = false;
        let mut flat_lighting = false;
        let mut perspective = Perspective::First;
        let mut skin = PlayerSkin::Explorer;
        let mut skin_path = None;
        let mut capture_path = None;
        let mut capture_water_panel = false;
        let mut capture_water_flow = false;
        let mut profile = None;
        let mut profile_actions = None;
        let mut profile_route = profile::Route::default();
        let mut profile_window = profile::WindowConfig::default();
        let mut benchmark_entry = None;
        while let Some(argument) = arguments.next() {
            match argument.to_str() {
                Some("--world") if world.is_none() => {
                    world = Some(PathBuf::from(
                        arguments.next().ok_or("--world needs a path")?,
                    ));
                }
                Some("--smoke") => smoke = true,
                Some("--perspective") => {
                    perspective = arguments
                        .next()
                        .and_then(|value| Perspective::parse(value.to_str()?))
                        .ok_or("--perspective needs first, rear, or front")?;
                }
                Some("--player-skin") => {
                    let value = arguments.next().ok_or(
                        "--player-skin needs explorer, prospector, technician, steve, or a PNG path",
                    )?;
                    if let Some(preset) = value.to_str().and_then(PlayerSkin::parse) {
                        skin = preset;
                        skin_path = None;
                    } else {
                        let path = PathBuf::from(value);
                        if !path
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
                        {
                            return Err(
                                "--player-skin needs explorer, prospector, technician, steve, or a PNG path",
                            );
                        }
                        skin = PlayerSkin::Local;
                        skin_path = Some(path);
                    }
                }
                Some("--capture-water-flow") => capture_water_flow = true,
                Some("--capture-water-panel") => capture_water_panel = true,
                Some("--capture-frame") if capture_path.is_none() => {
                    capture_path = Some(PathBuf::from(
                        arguments
                            .next()
                            .ok_or("--capture-frame needs an output PNG path")?,
                    ));
                }
                Some("--profile") if profile.is_none() => {
                    let path = arguments.next().ok_or("--profile needs a new CSV path")?;
                    let seconds = arguments
                        .next()
                        .and_then(|value| value.to_str()?.parse::<u64>().ok())
                        .filter(|seconds| (1..=600).contains(seconds))
                        .ok_or("--profile needs a CSV path and 1 to 600 measurement seconds")?;
                    profile = Some((PathBuf::from(path), seconds));
                }
                Some("--profile-actions") if profile_actions.is_none() => {
                    profile_actions = Some(PathBuf::from(
                        arguments
                            .next()
                            .ok_or("--profile-actions needs a terrain replay file")?,
                    ));
                }
                Some("--benchmark-entry") if benchmark_entry.is_none() => {
                    let edge = engine_core::SECTION_EDGE as u32;
                    let value = arguments
                        .next()
                        .ok_or("--benchmark-entry needs a block radius or default")?;
                    benchmark_entry = Some(if value == "default" {
                        EntryBenchmarkTarget::PlayerDefault
                    } else {
                        let radius = value.to_str().and_then(|value| value.parse::<u32>().ok())
                            .filter(|radius| (edge..=1024).contains(radius) && radius % edge == 0)
                            .ok_or("--benchmark-entry needs a block radius divisible by 16 (16..=1024)")?;
                        EntryBenchmarkTarget::MeshRadius(radius / edge)
                    });
                }
                Some("--profile-fixed-camera") => profile_route = profile::Route::Clean,
                Some("--profile-route") => {
                    profile_route =
                        match arguments.next().as_deref().and_then(|value| value.to_str()) {
                            Some("walk") => profile::Route::Walk,
                            Some("sprint") => profile::Route::Sprint,
                            Some("stationary") => profile::Route::Stationary,
                            _ => return Err("--profile-route needs walk, sprint or stationary"),
                        };
                }
                Some("--profile-gpu") => profile_window.gpu = true,
                Some("--profile-uncapped") => profile_window.uncapped = true,
                Some("--profile-size") if profile_window.size.is_none() => {
                    let mut dimension = || {
                        arguments
                            .next()
                            .and_then(|size| size.to_str()?.parse::<u32>().ok())
                            .filter(|&size| (1..=8192).contains(&size))
                            .ok_or("--profile-size needs physical WIDTH HEIGHT")
                    };
                    let size = PhysicalSize::new(dimension()?, dimension()?);
                    if bounded_window_size(size) != size {
                        return Err("--profile-size needs an aspect ratio between 4:3 and 21:9");
                    }
                    profile_window.size = Some(size);
                }
                Some("--courtyard") => courtyard = true,
                Some("--runtime-lab") => runtime_lab = true,
                Some("--streaming") => streaming = true,
                Some("--geology") => geology = true,
                Some("--stone-age") => stone_age = true,
                Some("--flat-lighting") => flat_lighting = true,
                Some("--debug") => debug = true,
                Some("--render-radius") => {
                    render_radius = arguments
                        .next()
                        .and_then(|value| view::parse_radius(value.to_str()?))
                        .ok_or("--render-radius needs a section radius from 0 to 32")?;
                }
                Some("--view-radius") if view_radius.is_none() => {
                    view_radius = Some(
                        arguments
                            .next()
                            .and_then(|value| view::parse_radius(value.to_str()?))
                            .ok_or("--view-radius needs a section radius from 0 to 32")?,
                    );
                }
                Some("--frame-limit") => {
                    let fps = arguments
                        .next()
                        .and_then(|value| value.to_str()?.parse::<u32>().ok())
                        .filter(|limit| *limit <= 1000)
                        .ok_or("--frame-limit needs a rate from 0 to 1000 FPS")?;
                    frame_interval = if fps == 0 {
                        Duration::ZERO
                    } else {
                        Duration::from_secs(1) / fps
                    };
                }
                Some("--vsync") => vsync = true,
                Some("--resource-pack") if resource_pack.is_none() => {
                    if arguments.next().as_deref() != Some(std::ffi::OsStr::new("26.3")) {
                        return Err("--resource-pack requires 26.3 followed by an archive path");
                    }
                    let path = PathBuf::from(
                        arguments
                            .next()
                            .ok_or("--resource-pack needs an archive path")?,
                    );
                    resource_pack = Some(PackSource { path, base: None });
                }
                Some("--resource-base") if resource_base.is_none() => {
                    resource_base = Some(PathBuf::from(
                        arguments
                            .next()
                            .ok_or("--resource-base needs an archive path")?,
                    ));
                }
                Some("--module") if module_manifest.is_none() => {
                    module_manifest = Some(PathBuf::from(
                        arguments.next().ok_or("--module needs a path")?,
                    ));
                }
                Some("--seed") if seed.is_none() => {
                    seed = Some(
                        arguments
                            .next()
                            .and_then(|value| value.to_str()?.parse().ok())
                            .ok_or("--seed needs an unsigned 64-bit number")?,
                    );
                }
                _ => {
                    return Err(
                        "usage: engine-client [--world FILE] [--seed N] [--courtyard | --runtime-lab | --streaming | --geology | --stone-age] [--debug] [--module FILE] [--resource-pack 26.3 ZIP [--resource-base ARCHIVE]] [--render-radius N] [--view-radius N] [--frame-limit FPS] [--vsync] [--flat-lighting] [--perspective first|rear|front] [--player-skin explorer|prospector|technician|steve|PNG] [--smoke | --capture-frame PNG [--capture-water-panel | --capture-water-flow] | --profile CSV SECONDS | --benchmark-entry BLOCKS|default] [--profile-actions JSON] [--profile-fixed-camera | --profile-route walk|sprint|stationary] [--profile-size WIDTH HEIGHT] [--profile-gpu] [--profile-uncapped]",
                    );
                }
            }
        }
        if smoke && world.is_none() {
            return Err("--smoke needs an explicit scratch --world path");
        }
        if view_radius.is_some_and(|radius| radius > render_radius) {
            return Err("--view-radius must not exceed --render-radius");
        }
        if (capture_water_panel || capture_water_flow) && capture_path.is_none() {
            return Err("water captures require --capture-frame");
        }
        if capture_path.is_some() && (world.is_none() || smoke) {
            return Err("--capture-frame requires --world and runs separately from --smoke");
        }
        if profile.is_some()
            && (world.as_ref().is_none_or(|path| !path.is_file())
                || smoke
                || capture_path.is_some()
                || debug
                || runtime_lab)
        {
            return Err(
                "--profile needs an existing scratch --world and runs separately from debug, smoke and frame capture",
            );
        }
        if profile_actions.is_some() && profile.is_none() {
            return Err("--profile-actions requires --profile");
        }
        if benchmark_entry.is_some()
            && (!stone_age
                || smoke
                || debug
                || capture_path.is_some()
                || profile.is_some()
                || world.as_ref().is_none_or(|path| path.exists()))
        {
            return Err("--benchmark-entry requires --stone-age and a new --world path");
        }
        if (profile_route != profile::Route::default()
            || profile_window != profile::WindowConfig::default())
            && profile.is_none()
        {
            return Err("profile options require --profile");
        }
        if profile_window.uncapped && (vsync || !frame_interval.is_zero()) {
            return Err("--profile-uncapped requires --frame-limit 0 and immediate presentation");
        }
        if courtyard && seed.is_some() {
            return Err("--seed is for survival worlds");
        }
        if runtime_lab && (courtyard || seed.is_some()) {
            return Err("--runtime-lab uses a dedicated scene");
        }
        if streaming && (courtyard || runtime_lab) {
            return Err("--streaming requires a survival world");
        }
        if geology && (courtyard || runtime_lab || streaming || stone_age) {
            return Err("--geology is a separate survival preset");
        }
        if stone_age && (courtyard || runtime_lab || streaming) {
            return Err("--stone-age is a separate survival preset");
        }
        if module_manifest.is_some() && !(runtime_lab || debug) {
            return Err("--module requires --runtime-lab or --debug");
        }
        if let Some(pack) = &mut resource_pack {
            pack.base = resource_base;
        } else if resource_base.is_some() {
            return Err("--resource-base requires --resource-pack");
        }
        Ok(Self {
            world: world.unwrap_or_else(|| {
                PathBuf::from(if courtyard {
                    "worlds/courtyard.sqlite3"
                } else if runtime_lab {
                    "worlds/runtime-lab.sqlite3"
                } else if stone_age {
                    "worlds/stone-age.sqlite3"
                } else if geology {
                    "worlds/geology.sqlite3"
                } else if streaming {
                    "worlds/streaming.sqlite3"
                } else {
                    "worlds/survival-p2.sqlite3"
                })
            }),
            smoke,
            courtyard,
            seed,
            runtime_lab,
            streaming,
            geology,
            stone_age,
            debug: debug || runtime_lab,
            module_manifest,
            resource_pack,
            render_radius,
            view_radius,
            frame_interval,
            vsync,
            flat_lighting,
            perspective,
            skin,
            skin_path,
            capture_water_panel,
            capture_water_flow,
            capture_path,
            profile,
            profile_actions,
            profile_route,
            profile_window,
            benchmark_entry,
        })
    }
}

use bindings::{Bindings, Button, Control};

#[derive(Default)]
struct Input {
    keys: std::collections::BTreeSet<KeyCode>,
    look: [f32; 2],
    actions: Vec<Action>,
    captured: bool,
    mine_held: bool,
    mine_tapped: bool,
    use_held: bool,
    forward_at: Option<Instant>,
    sprint: bool,
}

#[derive(Clone, Copy)]
struct PackClick {
    station: CraftingStation,
    slot: InventorySlot,
    quick: bool,
    source: Stack,
    at: Instant,
}

impl PackClick {
    fn matches(
        self,
        station: CraftingStation,
        slot: InventorySlot,
        quick: bool,
        now: Instant,
    ) -> bool {
        self.station == station
            && self.slot == slot
            && self.quick == quick
            && now.saturating_duration_since(self.at) < Duration::from_millis(250)
    }
}

struct PackPress {
    slot: Option<InventorySlot>,
    right: bool,
    quick: bool,
    dragging_stack: bool,
    moved: bool,
    source: Option<Stack>,
    double: Option<Stack>,
    bag: u64,
    grid: u16,
    container: u64,
    quick_drag_slots: Vec<InventorySlot>,
}

impl PackPress {
    fn visit_quick(&mut self, slot: InventorySlot) -> [Option<InventorySlot>; 2] {
        if self.quick_drag_slots.contains(&slot) {
            return [None, None];
        }
        let first = if self.quick_drag_slots.is_empty() {
            if Some(slot) == self.slot {
                return [None, None];
            }
            self.moved = true;
            self.quick_drag_slots.extend(self.slot);
            self.slot
        } else {
            None
        };
        self.quick_drag_slots.push(slot);
        [first, Some(slot)]
    }

    fn visit(&mut self, slot: InventorySlot, game: &Game, station: CraftingStation) {
        let Some(mode) = game.survival() else {
            return;
        };
        self.moved |= Some(slot) != self.slot;
        if !self.dragging_stack || (self.double.is_some() && !self.moved) {
            return;
        }
        if self.bag.count_ones() + self.grid.count_ones() + self.container.count_ones()
            >= mode
                .crafting()
                .cursor()
                .map_or(0, |stack| u32::from(stack.count))
        {
            return;
        }
        let previous = (self.bag, self.grid, self.container);
        match slot {
            InventorySlot::Bag(i) => self.bag |= 1_u64 << i,
            InventorySlot::Grid(i) => self.grid |= 1_u16 << i,
            InventorySlot::Container(i) => self.container |= 1_u64 << i,
            InventorySlot::Result
            | InventorySlot::Equipment(_)
            | InventorySlot::Offhand
            | InventorySlot::Backpack => return,
        }
        if previous != (self.bag, self.grid, self.container)
            && mode
                .pack_drag_preview(station, self.drag_action(), game.world())
                .is_none_or(|plan| !plan.slots.iter().any(|&(at, _, _)| at == slot))
        {
            (self.bag, self.grid, self.container) = previous;
        }
    }

    fn drag_action(&self) -> SlotAction {
        SlotAction::Drag {
            bag: self.bag,
            grid: self.grid,
            container: self.container,
            one_each: self.right,
        }
    }

    fn finish(&self) -> Option<SlotAction> {
        if !self.quick_drag_slots.is_empty() {
            return None;
        }
        let slot = self.slot?;
        if let Some(template) = self.double.filter(|_| !self.moved) {
            return Some(if self.quick {
                SlotAction::QuickMatching(slot, template)
            } else {
                SlotAction::Collect(template)
            });
        }
        Some(if self.quick {
            SlotAction::Quick(slot)
        } else if self.dragging_stack
            && self.moved
            && (self.bag != 0 || self.grid != 0 || self.container != 0)
        {
            self.drag_action()
        } else {
            SlotAction::Click(slot, self.right)
        })
    }
}

pub(crate) const BLOCKED_MINE_SECONDS: u16 = 999;

struct Mining {
    target: (BlockPosition, BlockState, usize, Option<Item>),
    total: u16,
    elapsed: u16,
    blocked: bool,
}

impl Mining {
    fn advance(&mut self) -> bool {
        self.elapsed = self.elapsed.saturating_add(1).min(self.total);
        !self.blocked && self.elapsed == self.total
    }

    fn stage(&self) -> Option<u32> {
        (!self.blocked && self.elapsed > 0 && self.elapsed < self.total)
            .then(|| u32::from(self.elapsed) * materials::CRACK_STAGES / u32::from(self.total))
    }

    fn fraction(&self, frame: f32) -> f32 {
        ((f32::from(self.elapsed) + frame) / f32::from(self.total)).min(1.0)
    }
}

#[derive(Clone, Copy)]
struct HotbarSlide {
    from: f32,
    started: Instant,
}

impl HotbarSlide {
    const DURATION: Duration = Duration::from_millis(130);

    fn position(self, slot: usize, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.started);
        if elapsed >= Self::DURATION {
            return slot as f32;
        }
        let t = elapsed.as_secs_f32() / Self::DURATION.as_secs_f32();
        self.from + (slot as f32 - self.from) * (1.0 - (1.0 - t).powi(3))
    }
}

#[derive(Clone, Copy)]
struct PickupPop {
    stack: Stack,
    kind: HotbarPickup,
    started: Instant,
}

impl PickupPop {
    const DURATION: Duration = Duration::from_millis(250);

    fn amount(self, now: Instant) -> Option<(HotbarPickup, f32)> {
        let phase = now.saturating_duration_since(self.started).as_secs_f32()
            / Self::DURATION.as_secs_f32();
        (phase < 1.0).then(|| (self.kind, (1.0 - phase).powi(2)))
    }
}

struct Consuming {
    hand: Hand,
    slot: usize,
    item: Item,
    drinking: bool,
    through: u64,
    held_button: bool,
}

impl Consuming {
    fn chewing(&self, tick: u64) -> bool {
        let remaining = self.through.saturating_sub(tick);
        !self.drinking && (1..=24).contains(&remaining) && remaining.is_multiple_of(4)
    }
}

impl Input {
    fn held(&self, bindings: Bindings, control: Control) -> bool {
        let Button::Key(key) = bindings.button(control) else {
            return false;
        };
        let second = match key {
            KeyCode::ControlLeft => Some(KeyCode::ControlRight),
            KeyCode::ShiftLeft => Some(KeyCode::ShiftRight),
            _ => None,
        };
        self.keys.contains(&key) || second.is_some_and(|key| self.keys.contains(&key))
    }

    fn motion(&mut self, bindings: Bindings) -> Motion {
        let axis = |positive, negative| {
            f32::from(
                i8::from(self.held(bindings, positive)) - i8::from(self.held(bindings, negative)),
            )
        };
        Motion {
            held_slot: None,
            use_held: self.use_held,
            forward: axis(Control::Forward, Control::Backward),
            right: axis(Control::Right, Control::Left),
            jump: self.held(bindings, Control::Jump),
            sprint: self.sprint || self.held(bindings, Control::Sprint),
            sneak: self.held(bindings, Control::Sneak),
            look: std::mem::take(&mut self.look),
        }
    }

    fn push(&mut self, action: Action) {
        if self.actions.len() < 64 {
            self.actions.push(action);
        }
    }
}

struct WindowState {
    window: Arc<Window>,
    renderer: Renderer,
    resize_due: Option<Instant>,
    buttons: hud::chrome::Pointer,
}

fn bounded_window_size(size: PhysicalSize<u32>) -> PhysicalSize<u32> {
    let (width, height) = (u64::from(size.width), u64::from(size.height));
    if width == 0 || height == 0 {
        return size;
    }
    // Keep restored windows in the 16:10 to 16:9 range.
    PhysicalSize::new(
        width.min(height * 16 / 9).max(1) as u32,
        height.min(width * 5 / 8).max(1) as u32,
    )
}

#[cfg(test)]
#[test]
fn restored_window_aspect_limits_keep_valid_and_minimized_sizes() {
    let size = PhysicalSize::new;
    assert_eq!(bounded_window_size(size(1280, 800)), size(1280, 800));
    assert_eq!(bounded_window_size(size(1280, 720)), size(1280, 720));
    assert_eq!(bounded_window_size(size(3200, 720)), size(1280, 720));
    assert_eq!(bounded_window_size(size(640, 1800)), size(640, 400));
    assert_eq!(bounded_window_size(size(0, 700)), size(0, 700));
}

impl WindowState {
    fn open(
        event_loop: &ActiveEventLoop,
        title: &str,
        vsync: bool,
        profile: profile::WindowConfig,
        fullscreen: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut attributes = Window::default_attributes()
            .with_title(title)
            .with_inner_size(LogicalSize::new(1088.0, 680.0))
            .with_min_inner_size(LogicalSize::new(480.0, 300.0))
            .with_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
        if let Some(size) = profile.size {
            attributes = attributes.with_inner_size(size);
        }
        let window = Arc::new(event_loop.create_window(attributes)?);
        let renderer = Renderer::new(window.clone(), vsync, profile)?;
        Ok(Self {
            window,
            renderer,
            resize_due: None,
            buttons: hud::chrome::Pointer::default(),
        })
    }

    fn sync_layout(&mut self) -> bool {
        if self.window.is_minimized().unwrap_or(false) {
            return self.renderer.resize(0, 0);
        }
        let size = self.window.inner_size();
        self.renderer.resize(size.width, size.height)
    }

    fn required_window_size(&self) -> Option<PhysicalSize<u32>> {
        if self.window.is_maximized()
            || self.window.fullscreen().is_some()
            || self.window.is_minimized().unwrap_or(false)
        {
            return None;
        }
        let size = self.window.inner_size();
        let bounded = bounded_window_size(size);
        (bounded != size).then_some(bounded)
    }

    fn window_resized(&mut self) {
        // Let the native sizing loop own the frame while the player is dragging it.
        self.resize_due = self
            .required_window_size()
            .map(|_| Instant::now() + Duration::from_millis(180));
    }

    fn settle_resize(&mut self, now: Instant) {
        if self.resize_due.is_some_and(|due| now >= due) {
            self.resize_due = None;
            if let Some(size) = self.required_window_size() {
                let _ = self.window.request_inner_size(size);
                self.window.request_redraw();
            }
        }
    }

    fn set_fullscreen(&mut self, enabled: bool) {
        self.resize_due = None;
        self.window
            .set_fullscreen(enabled.then_some(Fullscreen::Borderless(None)));
        self.window.request_redraw();
    }
}

struct MeshProbe {
    section: SectionPosition,
    edit_tick: u64,
    started: Instant,
}

#[derive(Clone, Copy)]
enum LookupReturn {
    Handbook,
    Research(engine_core::BlockPosition),
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum InventoryOverlay {
    Sort(SlotAction),
    KilnGuide,
    CancelKiln,
    LoadCart,
    TimberMode(Item),
    Lookup,
    Catalog,
}

struct App {
    perspective: Perspective,
    steve_skin: Option<LocalSkin>,
    local_skin: Option<LocalSkin>,
    game: Game,
    store: WorldStore,
    mesh: MeshWorker,
    resource_pack: Option<PackSource>,
    pending_pack: Option<PackPixels>,
    render_radius: u32,
    view_radius: Option<u32>,
    frame_interval: Duration,
    vsync: bool,
    flat_lighting: bool,
    capture: Option<(PathBuf, Instant)>,
    profile: Option<profile::Profile>,
    profile_window: profile::WindowConfig,
    window: Option<WindowState>,
    cursor: Option<PhysicalPosition<f64>>,
    modifiers: ModifiersState,
    return_to_launcher: bool,
    return_requested: bool,
    pause_menu: Option<pause::Menu>,
    slider_drag: Option<pause::Slider>,
    video: pause::Video,
    persist_video: bool,
    entry_capture: bool,
    entry_radius: u32,
    entry_benchmark: Option<EntryBenchmark>,
    input: Input,
    material: usize,
    hotbar_slide: Option<HotbarSlide>,
    pickup_pops: [Option<PickupPop>; 9],
    pickup_flights: Vec<mesh::PickupFlight>,
    completion_toasts: hud::handbook::CompletionToasts,
    audio: Option<audio::WorldAudio>,
    handbook: hud::handbook::View,
    chef: Option<hud::chef::Panel>,
    chef_filter: String,
    chef_search: bool,
    water_panel: Option<hud::water::Panel>,
    rest_menu: bool,
    rest_capture: Option<bool>,
    inventory: Option<CraftingStation>,
    station_help: bool,
    research_navigation: hud::research::Navigation,
    lookup_return: Option<LookupReturn>,
    catalog: catalog::Catalog,
    lookup: hud::lookup::Lookup,
    text_ime: bool,
    map: Cartography,
    map_view: Option<MapView>,
    minimap: Minimap,
    pack_press: Option<PackPress>,
    last_pack_click: Option<PackClick>,
    return_to_capture: bool,
    module_manifest: Option<PathBuf>,
    controller: Option<control::Control>,
    mesh_probe: Option<MeshProbe>,
    last_mesh_latency: Option<control::MeshLatency>,
    last_step_us: Option<u64>,
    show_debug: bool,
    last_present: Option<Instant>,
    frame_interval_ms: Option<f32>,
    paused: bool,
    single_step: bool,
    mining: Option<Mining>,
    mining_delay: u8,
    mining_particles: Vec<mesh::MiningParticle>,
    animation: Animation,
    damage_trail: hud::DamageTrail,
    consuming: Option<Consuming>,
    message: String,
    message_at: Instant,
    frame_due: Instant,
    last_update: Instant,
    previous_camera: (Player, Instant),
    step_camera: Option<view::StepCamera>,
    accumulated: Duration,
    save_requested: bool,
    close_requested: bool,
    smoke: Option<smoke::Check>,
    failure: Option<String>,
}

impl App {
    fn set_message(&mut self, message: impl Into<String>) {
        self.message = message.into();
        self.message_at = Instant::now();
    }

    fn hotbar_position(&self, now: Instant) -> f32 {
        self.hotbar_slide.map_or(self.material as f32, |slide| {
            slide.position(self.material, now)
        })
    }

    fn title(&self) -> &str {
        if self.module_manifest.is_some() {
            "Native Sandbox · Debug world"
        } else if self.game.is_stone_age() {
            "Native Sandbox · Survival Playtest"
        } else if self.game.survival().is_some() {
            SURVIVAL_TITLE
        } else {
            TITLE
        }
    }

    fn attach(&mut self, mut loaded: WindowState) {
        hud::set_gui_scale(self.video.gui_scale);
        loaded.window.set_title(self.title());
        loaded.renderer.set_render_radius(self.visible_radius());
        loaded.renderer.set_flat_lighting(self.flat_lighting);
        if let Some(pack) = self.pending_pack.take() {
            loaded.renderer.apply_pack(pack);
        }
        for (preset, texture) in [
            (PlayerSkin::Steve, &self.steve_skin),
            (PlayerSkin::Local, &self.local_skin),
        ] {
            if let Some(texture) = texture {
                loaded.renderer.set_imported_skin(preset, &texture.pixels);
            }
        }
        if self.profile.is_some() {
            loaded.renderer.measure_present();
        }
        self.window = Some(loaded);
        self.last_update = Instant::now();
        if self.capture.is_none() {
            self.previous_camera = (self.game.player(), self.last_update);
        }
        self.step_camera = None;
        self.frame_due = self.last_update;
        self.last_present = None;
        self.frame_interval_ms = None;
        if let Some(profile) = &mut self.profile {
            self.mesh.measure_timing();
            profile.start(self.last_update);
        }
        if let Some(check) = &mut self.smoke {
            check.deadline = self.last_update + Duration::from_secs(15);
        }
        if let Some((_, deadline)) = &mut self.capture {
            *deadline = self.last_update + Duration::from_secs(15);
        }
    }

    fn enter_player_world(&mut self, video: pause::Video, new_world: bool) {
        hud::set_gui_scale(video.gui_scale);
        self.video = video;
        self.persist_video = true;
        let plan = Timer::start(self.entry_benchmark.is_some());
        let view = view::Interest::around(self.game.player(), self.entry_radius);
        if self.entry_benchmark.is_some() {
            self.mesh.benchmark();
        }
        self.mesh.begin_entry(
            self.game.world(),
            self.game.terrain_preview(),
            view,
            ENTRY_PLAY_RADIUS,
        );
        let player_default = self
            .entry_benchmark
            .as_ref()
            .is_none_or(|bench| bench.player_default);
        if new_world && player_default && self.game.terrain_preview().is_some() {
            self.mesh.warm_surroundings(view::Interest::around(
                self.game.player(),
                NEW_WORLD_PREVIEW_RADIUS.max(video.radius),
            ));
        }
        if let Some(bench) = &mut self.entry_benchmark {
            bench.stage("entry_plan", plan);
        }
    }

    fn toggle_pause_menu(&mut self) {
        if let Some(menu) = self.pause_menu.take() {
            self.set_capture(menu.restore_capture);
        } else {
            let restore_capture = self.input.captured;
            self.set_capture(false);
            if !self.paused && !self.rest_menu && !self.input.actions.is_empty() {
                self.tick(None);
            }
            self.pause_menu = Some(pause::Menu {
                page: pause::Page::Pause,
                selected: 0,
                restore_capture,
            });
        }
        let now = Instant::now();
        if self
            .game
            .survival()
            .is_some_and(|mode| mode.sleep_session().is_some())
        {
            if self.pause_menu.is_some() && !self.paused {
                self.accumulated += now.saturating_duration_since(self.last_update);
            }
        } else {
            self.accumulated = Duration::ZERO;
        }
        self.last_update = now;
        self.frame_due = now;
    }

    fn pause_world_actions(&self) -> pause::WorldActions {
        pause::WorldActions {
            can_return: self.return_to_launcher,
            catalog_cheats: self
                .game
                .survival()
                .map(engine_core::Survival::catalog_cheats_enabled),
        }
    }

    fn pause_input(&mut self, key: KeyCode) {
        let Some(mut menu) = self.pause_menu else {
            return;
        };
        if key == KeyCode::Escape {
            self.finish_slider_drag();
            if menu.page == pause::Page::Pause {
                self.toggle_pause_menu();
            } else if let pause::Page::Bindings(mut keys) = menu.page {
                if keys.listening.take().is_some() {
                    keys.error = None;
                    menu.page = pause::Page::Bindings(keys);
                } else {
                    menu.page = pause::Page::Video;
                    menu.selected = pause::BINDINGS_ROW;
                }
                self.pause_menu = Some(menu);
            } else {
                menu.selected = if menu.page == pause::Page::Audio {
                    2
                } else {
                    1
                };
                menu.page = pause::Page::Pause;
                self.pause_menu = Some(menu);
            }
            return;
        }

        let count = menu.len(self.pause_world_actions());
        match key {
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                let step = if key == KeyCode::ArrowUp {
                    count - 1
                } else {
                    1
                };
                menu.selected = (menu.selected + step) % count;
                if let pause::Page::Bindings(keys) = &mut menu.page
                    && let Some(loaded) = &self.window
                {
                    hud::key_bindings::reveal(loaded.renderer.size(), keys, menu.selected);
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                self.pause_menu = Some(menu);
                self.pause_select(menu.selected);
                return;
            }
            KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                let step = if key == KeyCode::ArrowLeft { -1 } else { 1 };
                match menu.page {
                    pause::Page::Video if menu.selected < pause::BINDINGS_ROW => {
                        self.change_video(menu.selected, step)
                    }
                    pause::Page::Audio => {
                        if let Some(&channel) = audio::VolumeChannel::ALL.get(menu.selected) {
                            let current = i32::from(self.video.volumes.level(channel));
                            self.set_volume(channel, (current + step * 5).clamp(0, 100) as u8);
                            self.save_audio_settings();
                        }
                    }
                    _ => (),
                }
            }
            KeyCode::F5 => self.save_requested = true,
            _ => (),
        }
        self.pause_menu = Some(menu);
    }

    fn pause_select(&mut self, index: usize) {
        let Some(mut menu) = self.pause_menu else {
            return;
        };
        menu.selected = index;
        self.pause_menu = Some(menu);
        self.button_sound();
        let world = self.pause_world_actions();
        match menu.page {
            pause::Page::Bindings(mut keys) => {
                keys.error = None;
                if let Some(action) = Control::from_index(index) {
                    if let Some(loaded) = &self.window {
                        hud::key_bindings::reveal(loaded.renderer.size(), &mut keys, index);
                    }
                    keys.listening = Some(action);
                } else if index == pause::KeyMenu::RESET {
                    self.video.controls = Bindings::default();
                    self.save_controls();
                } else {
                    self.pause_input(KeyCode::Escape);
                    return;
                }
                menu.page = pause::Page::Bindings(keys);
                self.pause_menu = Some(menu);
            }
            pause::Page::Video if index == pause::BINDINGS_ROW => {
                menu.page = pause::Page::Bindings(pause::KeyMenu::default());
                menu.selected = 0;
                self.pause_menu = Some(menu);
            }
            pause::Page::Video if pause::Slider::at(menu.page, index).is_some() => (),
            pause::Page::Video if index < pause::BINDINGS_ROW => self.change_video(index, 1),
            pause::Page::Audio if index < audio::VolumeChannel::ALL.len() => (),
            pause::Page::Audio | pause::Page::Video => self.pause_input(KeyCode::Escape),
            pause::Page::Pause => match index {
                0 => self.toggle_pause_menu(),
                1 | 2 => {
                    menu.page = if index == 1 {
                        pause::Page::Video
                    } else {
                        pause::Page::Audio
                    };
                    menu.selected = 0;
                    self.pause_menu = Some(menu);
                }
                pause::CHEATS_ROW if let Some(enabled) = world.catalog_cheats => {
                    self.game.set_catalog_cheats_enabled(!enabled);
                    if self.save() {
                        let notice = if enabled {
                            "已关闭作弊模式"
                        } else {
                            "已开启作弊模式，可在物品图鉴领取"
                        };
                        self.set_message(notice);
                    } else {
                        self.game.set_catalog_cheats_enabled(enabled);
                    }
                }
                row if world.can_return && row == world.return_row() => {
                    self.return_requested = true
                }
                _ => (),
            },
        }
    }

    fn capture_binding(&mut self, button: Button) -> bool {
        let Some(mut menu) = self.pause_menu else {
            return false;
        };
        let pause::Page::Bindings(mut keys) = menu.page else {
            return false;
        };
        let Some(control) = keys.listening else {
            return false;
        };
        match self.video.controls.bind(control, button) {
            Ok(()) => {
                keys.listening = None;
                keys.error = None;
                self.save_controls();
            }
            Err(error) => keys.error = Some(error),
        }
        menu.page = pause::Page::Bindings(keys);
        self.pause_menu = Some(menu);
        true
    }

    fn save_controls(&mut self) {
        self.input.keys.clear();
        self.input.sprint = false;
        self.input.forward_at = None;
        let settings = if self.persist_video {
            self.video
        } else {
            pause::Video {
                controls: self.video.controls,
                ..pause::Video::load()
            }
        };
        if let Err(error) = settings.save() {
            self.set_message(format!("设置保存失败  {error}"));
        }
    }

    fn set_volume(&mut self, channel: audio::VolumeChannel, level: u8) {
        if self.video.volumes.level(channel) == level {
            return;
        }
        self.video.volumes.set(channel, level);
        if let Some(audio) = &self.audio {
            audio.set_volumes(self.video.volumes);
        }
    }

    fn save_audio_settings(&mut self) {
        let settings = if self.persist_video {
            self.video
        } else {
            pause::Video {
                volumes: self.video.volumes,
                ..pause::Video::load()
            }
        };
        if let Err(error) = settings.save() {
            self.set_message(format!("设置保存失败  {error}"));
        }
    }

    fn preview_slider(&mut self, slider: pause::Slider, step: u8) {
        match slider {
            pause::Slider::Volume(channel) => self.set_volume(channel, step),
            _ => slider.set(&mut self.video, step),
        }
    }

    fn finish_slider_drag(&mut self) {
        match self.slider_drag.take() {
            Some(pause::Slider::Volume(_)) => self.save_audio_settings(),
            Some(slider) => self.apply_video_setting(slider.row()),
            None => (),
        }
    }

    fn change_video(&mut self, row: usize, step: i32) {
        let previous = self.video;
        self.video.adjust(row, step);
        if self.video != previous {
            self.apply_video_setting(row);
        }
    }

    fn apply_video_setting(&mut self, row: usize) {
        match row {
            0 => {
                self.render_radius = self.video.radius;
                self.view_radius = None;
            }
            1 => {
                self.frame_interval = self.video.interval();
                self.frame_due = Instant::now();
            }
            2 => self.flat_lighting = self.video.flat,
            3 => (),
            pause::FULLSCREEN_ROW => {
                if let Some(loaded) = &mut self.window {
                    loaded.set_fullscreen(self.video.fullscreen);
                }
            }
            pause::GUI_SCALE_ROW => {
                let size = self.window.as_ref().map(|loaded| loaded.renderer.size());
                let before = size.map(hud::catalog_placement);
                hud::set_gui_scale(self.video.gui_scale);
                if let Some((before, after)) = before.zip(size.map(hud::catalog_placement)) {
                    self.catalog.reflow(before, after);
                }
                self.pack_press = None;
                self.sync_text_ime();
            }
            _ => return,
        }
        let visible = self.visible_radius();
        if let Some(loaded) = &mut self.window {
            loaded.renderer.set_render_radius(visible);
            loaded.renderer.set_flat_lighting(self.flat_lighting);
        }
        self.save_video_settings(row == pause::FULLSCREEN_ROW);
    }

    fn save_video_settings(&mut self, save_fullscreen: bool) {
        let settings = if self.persist_video {
            self.video
        } else if save_fullscreen {
            pause::Video {
                fullscreen: self.video.fullscreen,
                ..pause::Video::load()
            }
        } else {
            return;
        };
        if let Err(error) = settings.save() {
            self.set_message(format!("设置保存失败  {error}"));
        }
    }

    fn sync_window_layout(&mut self, dpi_changed: bool) {
        let Some(loaded) = &mut self.window else {
            return;
        };
        let before = loaded.renderer.size();
        let changed = loaded.sync_layout();
        let after = loaded.renderer.size();
        if before != after {
            self.catalog.reflow(
                hud::catalog_placement(before),
                hud::catalog_placement(after),
            );
        }
        if changed || dpi_changed {
            self.cursor = None;
            self.pack_press = None;
            self.last_pack_click = None;
            self.input.look = [0.0; 2];
            self.handbook.release_drag();
            if let Some(map) = &mut self.map_view {
                map.dragging = false;
            }
            self.sync_text_ime();
        }
    }

    fn active_research_desk(&self) -> Option<engine_core::BlockPosition> {
        if let Some(CraftingStation::BreedingTable(at)) = self.inventory
            && self
                .game
                .survival()
                .is_some_and(|mode| mode.research_enabled())
        {
            Some(at)
        } else {
            None
        }
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(p) = self.water_panel
            && !p.valid(&self.game)
        {
            self.water_panel = None;
            if self.game.survival().is_some_and(|m| m.is_alive()) {
                self.set_capture(true);
            }
        }
        if let Some(loaded) = &self.window {
            loaded.buttons.paint(Instant::now(), self.cursor);
        }
        let glyph_generation = font::begin_frame();
        let pause_world = self.pause_world_actions();
        if let Some(view) = &mut self.map_view {
            if let Some(loaded) = &mut self.window {
                let vertices = view.vertices(
                    loaded.renderer.size(),
                    &self.map,
                    &self.game,
                    glyph_generation,
                );
                loaded.renderer.draw_menu(vertices)?;
            }
            return Ok(());
        }
        if self.handbook.open
            && let Some(mode) = self.game.survival()
            && let Some(progress) = mode.stone_age_progress()
            && let Some(loaded) = &mut self.window
        {
            self.handbook.sync_tasks(mode, loaded.renderer.size());
            self.lookup.sync(&self.game);
            let screen = hud::handbook::screen(
                loaded.renderer.size(),
                &self.game,
                &self.handbook,
                progress,
                self.cursor,
                &self.lookup,
                self.video.controls,
            );
            loaded.renderer.draw_menu(&screen)?;
            return Ok(());
        }
        if self
            .game
            .survival()
            .is_some_and(|mode| mode.sleep_session().is_some())
            && !self.mesh.is_entering()
        {
            if let Some(loaded) = &mut self.window {
                let size = loaded.renderer.size();
                let pending = if self.paused || self.pause_menu.is_some() {
                    self.accumulated
                } else {
                    self.accumulated + Instant::now().saturating_duration_since(self.last_update)
                };
                let mut screen = hud::rest_panel(size, &self.game, false, pending, self.cursor);
                if let Some(menu) = self.pause_menu {
                    screen.extend(hud::pause_screen(
                        size,
                        menu,
                        self.video,
                        pause_world,
                        &self.message,
                        self.cursor,
                    ));
                }
                loaded.renderer.draw_menu(&screen)?;
            }
            return Ok(());
        }
        let now = Instant::now();
        let hotbar_position = self.hotbar_position(now);
        let blend = if self.paused || self.pause_menu.is_some() || self.capture.is_some() {
            1.0
        } else {
            ((self.accumulated + now.saturating_duration_since(self.last_update)).as_secs_f32()
                / self.game.tick_interval().as_secs_f32())
            .min(1.0)
        };
        let (actor, anchor) = self.render_pose(now, blend);
        let sleeping = self
            .game
            .survival()
            .is_some_and(|mode| mode.sleep_session().is_some());
        let camera = if sleeping {
            let mut resting = anchor;
            resting.feet[1] -= 1.15;
            resting
        } else {
            self.perspective.camera(anchor, self.game.world())
        };
        let debug = self.show_debug.then_some(hud::DebugView {
            frame_ms: self.frame_interval_ms,
            step_us: self.last_step_us,
            paused: self.paused,
        });
        let submerged = camera.submerged(self.game.world());
        let damage_trail = self
            .game
            .survival()
            .map_or(0.0, |mode| self.damage_trail.update(mode.health(), now));
        self.animation.look(anchor, now);
        let stacks = self.held_stacks();
        let held = stacks.map(|stack| stack.map(|s| s.item));
        self.animation.update_items(
            stacks,
            now,
            self.inventory.is_some() || self.capture.is_some(),
        );
        let catalog_grants = self.can_grant_catalog();
        if self.lookup.is_open() {
            self.lookup.sync(&self.game);
        }
        let Some(loaded) = &mut self.window else {
            return Ok(());
        };
        if self
            .capture
            .as_ref()
            .is_some_and(|(_, deadline)| now >= *deadline)
        {
            return Err("reference frame not ready before timeout".into());
        }
        let radius = self
            .render_radius
            .max(self.mesh.entry_radius().unwrap_or(0));
        let view = view::Interest::around(camera, radius);
        self.mesh.set_camera_focus(camera);
        let preview = self.game.terrain_preview();
        let plan = Timer::start(self.entry_benchmark.is_some());
        if let Some(preview) = preview {
            for section in self.mesh.update_preview(self.game.world(), preview, view) {
                loaded.renderer.unload_section(section);
            }
        }
        for section in self.mesh.set_view(view) {
            loaded.renderer.unload_section(section);
        }
        if let Some(bench) = &mut self.entry_benchmark {
            bench.stage("preview_plan", plan);
        }
        let mut accepted_probe = false;
        let mut measured_upload = worldgen_bench::Work::default();
        let benchmark = self.entry_benchmark.is_some();
        let mut upload = Duration::ZERO;
        let work = self.mesh.poll(
            self.game.world(),
            preview,
            self.game.survival(),
            &loaded.renderer.mounted_items_meshes(),
            |section, vertices, light| {
                let start = self.profile.as_ref().map(|_| Instant::now());
                let timer = Timer::start(benchmark);
                loaded.renderer.upload(section, vertices, light);
                measured_upload += Timer::stop(timer);
                if let Some(start) = start {
                    upload += start.elapsed();
                }
                accepted_probe |= self
                    .mesh_probe
                    .as_ref()
                    .is_some_and(|probe| probe.section == section);
            },
        );
        if let Some(bench) = &mut self.entry_benchmark {
            bench.mesh += work.benchmark;
            bench.upload += measured_upload;
        }
        if let Some((ready, total)) = self.mesh.entry_progress() {
            if ready < total {
                let progress = ready as f32 / total as f32;
                let screen = hud::entering_world(loaded.renderer.size(), progress);
                loaded.renderer.draw_menu(&screen)?;
                return Ok(());
            }
            println!(
                "Entry ready: {} sections at radius {} blocks",
                total,
                self.entry_radius.min(ENTRY_PLAY_RADIUS) * engine_core::SECTION_EDGE as u32
            );
            self.mesh.allow_play();
            let survey = Timer::start(benchmark);
            self.map
                .observe(&self.game, self.mesh.preview_pages(), true);
            if let Some(bench) = &mut self.entry_benchmark {
                bench.stage("first_map_survey", survey);
            } else {
                self.entry_capture = true;
            }
        }
        if let Some(total) = self.mesh.finish_entry()
            && let Some(bench) = &mut self.entry_benchmark
        {
            bench.entry(total);
        }
        let hit = self.game.target_hanging_apple().or_else(|| self.game.aim());
        let mining = self.mining.as_ref().filter(|work| {
            self.input.mine_held
                && hit.is_some_and(|hit| hit.block == work.target.0)
                && self.game.world().block(work.target.0) == Some(work.target.1)
                && self.material == work.target.2
                && held[0] == work.target.3
        });
        let target_progress = mining
            .map(|work| hud::MiningProgress {
                fraction: work.fraction(blend),
                blocked: work.blocked,
            })
            .or_else(|| {
                if !self.input.use_held {
                    return None;
                }
                let fraction = self
                    .game
                    .survival()?
                    .handwork_progress(hit?.block, self.game.tick())?;
                Some(hud::MiningProgress {
                    fraction,
                    blocked: false,
                })
            })
            .or_else(|| {
                let fraction =
                    self.game
                        .survival()?
                        .campfire_progress(hit?.block, self.game.tick(), blend)?;
                Some(hud::MiningProgress {
                    fraction,
                    blocked: false,
                })
            });
        let notice = if self.show_debug
            || self.paused
            || now.saturating_duration_since(self.message_at) < Duration::from_secs(2)
        {
            self.message.as_str()
        } else {
            ""
        };
        let drag = self
            .inventory
            .zip(self.pack_press.as_ref())
            .filter(|(_, press)| press.dragging_stack && (press.double.is_none() || press.moved))
            .and_then(|(station, press)| {
                self.game.survival()?.pack_drag_preview(
                    station,
                    press.drag_action(),
                    self.game.world(),
                )
            });
        let weather = self.game.weather();
        let mut overlay = hud::compose(
            loaded.renderer.size(),
            &self.game,
            weather,
            hit,
            self.video.expanded_probe || self.game.player().crouched,
            self.material,
            hotbar_position,
            self.pickup_pops
                .map(|pop| pop.and_then(|pop| pop.amount(now))),
            self.video.climate_panel,
            notice,
            self.module_manifest.is_some(),
            debug,
            self.return_to_launcher && !self.persist_video,
            self.inventory.map(|station| {
                (
                    station,
                    self.cursor,
                    self.animation.skin,
                    self.modifiers.shift_key(),
                    self.station_help,
                    self.research_navigation,
                )
            }),
            (&self.catalog, catalog_grants),
            &self.lookup,
            self.video.controls,
            drag.as_ref(),
            target_progress,
            damage_trail,
            self.animation.hurt_tint(now),
            submerged,
        );
        if let Some(chef) = self.chef {
            overlay.clear();
            overlay.extend(hud::chef::draw(
                loaded.renderer.size(),
                chef,
                &self.game,
                self.video.controls,
                &self.chef_filter,
                self.chef_search,
                self.cursor,
                self.modifiers.shift_key(),
                (!notice.is_empty()).then_some(notice),
            ));
        }
        let minimap_visible = self.game.is_geology()
            && !self.show_debug
            && self.inventory.is_none()
            && self.chef.is_none()
            && self.pause_menu.is_none()
            && !sleeping
            && !self.rest_menu;
        if minimap_visible {
            self.minimap.append(
                loaded.renderer.size(),
                &self.map,
                anchor,
                &self.game,
                blend,
                &mut overlay,
            );
        }
        if self.pause_menu.is_none()
            && !sleeping
            && !self.rest_menu
            && self.capture.is_none()
            && self.profile.is_none()
            && self.completion_toasts.draw(
                loaded.renderer.size(),
                now,
                minimap_visible,
                &mut overlay,
            )
            && let Some(audio) = &mut self.audio
        {
            audio.advancement();
        }
        if self.input.captured
            && self.inventory.is_none()
            && self.pause_menu.is_none()
            && self.profile.is_none()
            && self.capture.is_none()
            && let Some(preview) = self.game.research_observation(self.material)
        {
            let label = if preview.recorded {
                "已记录".into()
            } else {
                let use_key = self.video.controls.caption(Control::Use);
                format!("{use_key}  记录  {}", preview.observation.label())
            };
            overlay.extend(hud::research::hint(loaded.renderer.size(), &label));
        }
        if let Some(panel) = self.water_panel {
            overlay.clear();
            overlay.extend(panel.draw(loaded.renderer.size(), &self.game, self.cursor));
        }
        overlay.extend(hud::rest_panel(
            loaded.renderer.size(),
            &self.game,
            self.rest_menu,
            Duration::ZERO,
            self.cursor,
        ));
        let mut drops = self.game.survival().map_or_else(Vec::new, |mode| {
            let mut instances = mesh::entities(mode.drops(), mode.projectiles(), blend);
            instances.extend(mesh::moving_sand(
                mode.falling_sand(self.game.world()),
                self.game.player(),
                blend,
                |point| loaded.renderer.point_light(point).packed(),
            ));
            if let Some((at, material)) = mode.active_screening()
                && let Some(block) = material.block()
                && let Some(progress) = mode.handwork_progress(at, self.game.tick())
            {
                instances.extend(mesh::screening_particles(
                    at,
                    block,
                    self.game.tick(),
                    blend,
                    progress,
                    |point| loaded.renderer.point_light(point).packed(),
                ));
            }
            instances
        });
        drops.extend(
            self.mining_particles.iter().map(|particle| {
                particle.instance(blend, |point| loaded.renderer.point_light(point))
            }),
        );
        loaded.renderer.set_world_tick(self.game.tick(), blend);
        loaded.renderer.set_weather(weather);
        if let Some(menu) = self.pause_menu {
            overlay.extend(hud::pause_screen(
                loaded.renderer.size(),
                menu,
                self.video,
                pause_world,
                notice,
                self.cursor,
            ));
        }
        let capture_path = self
            .capture
            .as_ref()
            .filter(|_| self.mesh.view_ready() && loaded.renderer.has_geometry())
            .map(|(path, _)| path.as_path());
        let capture_ready = capture_path.is_some();
        let clean_view = self.capture.is_some()
            || self
                .profile
                .as_ref()
                .is_some_and(|p| p.route == profile::Route::Clean);
        let hands = if self.perspective == Perspective::First
            && !clean_view
            && !sleeping
            && self.inventory.is_none()
        {
            self.game
                .survival()
                .filter(|mode| mode.is_alive())
                .map_or_else(Vec::new, |mode| {
                    let (width, height) = loaded.renderer.size();
                    self.animation.view_mesh(
                        width as f32 / height.max(1) as f32,
                        now,
                        blend,
                        mode.crafting().equipment(),
                        loaded.renderer.hand_light(camera.eye()),
                        loaded.renderer.held_item_meshes(),
                    )
                })
        } else {
            Vec::new()
        };
        let (mut avatar, lead_hand) = self
            .game
            .survival()
            .filter(|mode| {
                !sleeping
                    && self.perspective != Perspective::First
                    && mode.is_alive()
                    && glam::Vec3::from_slice(&camera.eye())
                        .distance_squared(glam::Vec3::from_slice(&anchor.eye()))
                        > 0.14
            })
            .map_or_else(
                || (Vec::new(), None),
                |mode| {
                    let (vertices, hands) = self.animation.world_model(
                        actor,
                        now,
                        blend,
                        mode.crafting().equipment(),
                        loaded.renderer.hand_light(actor.eye()),
                    );
                    (vertices, Some(hands[Hand::Main as usize]))
                },
            );
        if !sleeping && let Some(mode) = self.game.survival() {
            for flight in &self.pickup_flights {
                let Some(pose) = flight.instance(self.game.tick(), blend, actor) else {
                    continue;
                };
                if let Some(model) = actor::dropped_block_model(flight.item) {
                    actor::append_dropped_block(
                        &mut avatar,
                        flight.item,
                        model,
                        pose,
                        loaded.renderer.hand_light(pose.position()),
                    );
                } else {
                    drops.push(pose);
                }
            }
            drops.extend(mesh::animal_entities(
                mode.animals(),
                actor,
                lead_hand,
                self.game.tick(),
                blend,
                |at| loaded.renderer.point_light(at),
            ));
            if !clean_view
                && self.inventory.is_none()
                && self.pause_menu.is_none()
                && self.perspective != Perspective::Front
                && self.input.held(self.video.controls, Control::Sneak)
                && let Some(hit) = hit
            {
                let cells = mode.scythe_selection(self.material, hit.block, self.game.world());
                mesh::mark_wheat_cut(&mut avatar, &cells);
            }
            let world = self.game.world();
            let eye = engine_core::BlockPosition(camera.eye().map(|axis| axis.floor() as i32));
            for site in world.nearby_fruit_sites(eye, 3) {
                if mode.apple_ripe(site, self.game.tick())
                    && engine_core::forestry::apple_can_hang(world, site)
                {
                    mesh::ripe_apple(&mut avatar, site, |at| loaded.renderer.hand_light(at));
                }
            }
            mesh::rotating_waterwheels(&mut avatar, mode, self.game.world(), camera, blend, |at| {
                loaded.renderer.hand_light(at)
            });
            mesh::moving_bellows(&mut avatar, mode, self.game.world(), camera, blend, |at| {
                loaded.renderer.hand_light(at)
            });
            mesh::wooden_carts(&mut avatar, mode, self.game.world(), camera, blend, |at| {
                loaded.renderer.hand_light(at)
            });
            mesh::farm_water(
                &mut avatar,
                mode,
                self.game.world(),
                camera,
                self.game.tick(),
                blend,
                |at| loaded.renderer.hand_light(at),
            );
            avatar.extend(actor::dropped_models(
                mode.drops(),
                camera.eye(),
                blend,
                |at| loaded.renderer.hand_light(at),
            ));
        }
        let vapor = self.game.survival().map_or_else(Vec::new, |mode| {
            mesh::campfire_vapor(
                mode.campfire_vapors(self.game.tick()),
                self.game.world(),
                camera,
                self.game.tick(),
                blend,
            )
        });
        let shown = loaded.renderer.draw(
            self.game.world(),
            camera,
            submerged,
            if hands.is_empty() {
                0.0
            } else {
                self.animation.sprint_fov(blend)
            },
            hit.filter(|_| {
                !clean_view
                    && !sleeping
                    && self.pause_menu.is_none()
                    && !self.rest_menu
                    && self.inventory.is_none()
                    && self.chef.is_none()
                    && self.perspective != Perspective::Front
            }),
            mining
                .filter(|_| {
                    !clean_view
                        && self.inventory.is_none()
                        && self.chef.is_none()
                        && self.perspective != Perspective::Front
                })
                .and_then(|work| work.stage().map(|stage| (work.target.0, stage))),
            if clean_view && self.water_panel.is_none() {
                &[]
            } else {
                &overlay
            },
            &hands,
            &avatar,
            &drops,
            self.game.survival().map_or(&[], |mode| mode.output_bins()),
            &vapor,
            capture_path,
            !sleeping
                && self.pause_menu.is_none()
                && !self.rest_menu
                && self.inventory.is_none()
                && self.chef.is_none()
                && self.perspective != Perspective::Front,
            self.profile.as_ref().and_then(|profile| {
                self.profile_window
                    .gpu
                    .then(|| profile.stamp(self.game.tick()))
            }),
        )?;
        if shown && self.show_debug {
            let presented = Instant::now();
            self.frame_interval_ms = self
                .last_present
                .replace(presented)
                .map(|previous| (presented - previous).as_secs_f32() * 1000.0);
        }
        if shown && let Some(profile) = &mut self.profile {
            profile.frame(
                self.game.tick(),
                &loaded.renderer,
                &self.mesh,
                work,
                upload,
                now,
            )?;
            loaded.renderer.collect_gpu(profile)?;
        }
        if shown && let Some(bench) = &mut self.entry_benchmark {
            let full = self.mesh.entry_radius().is_none()
                && (!bench.player_default || self.mesh.warm_ready() && self.mesh.view_ready());
            if bench.frame(full, self.mesh.prepared_columns())? {
                self.entry_benchmark = None;
                event_loop.exit();
                return Ok(());
            }
        }
        if shown && capture_ready {
            if let Some((path, _)) = self.capture.take() {
                println!(
                    "Captured reference frame at tick {} in {}",
                    self.game.tick(),
                    path.display()
                );
            }
            event_loop.exit();
            return Ok(());
        }
        if accepted_probe {
            // Scope the sample to an accepted upload submitted with this presented frame.
            let probe = self.mesh_probe.take().expect("accepted probe is tracked");
            if shown {
                self.last_mesh_latency = Some(control::MeshLatency {
                    section: probe.section.coordinates(),
                    edit_tick: probe.edit_tick,
                    elapsed_us: u64::try_from(probe.started.elapsed().as_micros())
                        .unwrap_or(u64::MAX),
                });
            }
        }
        if self.game.survival().is_none() {
            let selection = hit
                .and_then(|target| self.game.relay_count(target.block))
                .map_or(String::new(), |count| format!(" · relay {count}"));
            let state = if self.game.relay_enabled() {
                "on"
            } else {
                "off"
            };
            let material = block_name(SECTION_MATERIALS[self.material])
                .unwrap()
                .trim_start_matches("sandbox:");
            let controls = if self.input.captured {
                "WASD · Space · L/R edit · F relay · E/R inspect/pulse · F5 save"
            } else {
                "Click to capture · F relay · F5 save"
            };
            loaded.window.set_title(&format!(
                "{TITLE} | {material} | relay {state}{selection} | {} | {controls}",
                self.message
            ));
        }

        if let Some(check) = &mut self.smoke {
            if now >= check.deadline {
                return Err("window smoke did not present and resize before timeout".into());
            }
            if shown && loaded.renderer.has_geometry() && check.test(loaded) {
                let revision = self.store.save(&self.game)?;
                println!(
                    "Window smoke: geometry presented before and after resize; saved revision {revision}"
                );
                self.smoke = None;
                event_loop.exit();
            }
        }
        Ok(())
    }

    fn update(&mut self, now: Instant, event_loop: &ActiveEventLoop) {
        if self.mesh.is_entering() {
            self.last_update = now;
            if self.close_requested && self.save() {
                event_loop.exit();
            }
            return;
        }
        if std::mem::take(&mut self.entry_capture) {
            self.last_update = now;
            let sleeping = self
                .game
                .survival()
                .is_some_and(|mode| mode.sleep_session().is_some());
            if sleeping {
                self.rest_capture = Some(true);
            }
            self.set_capture(!sleeping);
        }
        if self.profile.is_none()
            && self.game.survival().is_some()
            && let Some(audio) = &mut self.audio
        {
            audio.advance_music(now);
        }
        if self.capture.is_some() {
            return;
        }
        let elapsed = now - self.last_update;
        self.last_update = now;
        let menu_paused = self.pause_menu.is_some() || self.rest_menu;
        let sleeping = self
            .game
            .survival()
            .is_some_and(|mode| mode.sleep_session().is_some());
        if menu_paused {
            if !sleeping {
                self.accumulated = Duration::ZERO;
            }
        } else if self.paused {
            if std::mem::take(&mut self.single_step) {
                self.step_paused();
            }
        } else {
            self.accumulated += elapsed;
        }
        let mut control_action =
            if !menu_paused && (self.paused || self.accumulated >= self.game.tick_interval()) {
                self.poll_control(now)
            } else {
                None
            };
        if !self.paused && !menu_paused {
            // The longest sleep needs 600 ticks per second. Allow roughly 200 ms of catch-up.
            let limit = if sleeping { 128 } else { 8 };
            for _ in 0..limit {
                let interval = self.game.tick_interval();
                if self.accumulated < interval {
                    break;
                }
                self.accumulated -= interval;
                self.tick(control_action.take());
                if let Some(profile) = &self.profile
                    && (self.game.tick() >= profile.through_tick || self.failure.is_some())
                {
                    if self.failure.is_none()
                        && self.save()
                        && let Err(error) = self.profile.take().expect("active profile").finish()
                    {
                        self.failure = Some(error.to_string());
                    }
                    event_loop.exit();
                    return;
                }
                let still_sleeping = self
                    .game
                    .survival()
                    .is_some_and(|mode| mode.sleep_session().is_some());
                if still_sleeping != sleeping {
                    if still_sleeping {
                        self.accumulated = Duration::ZERO;
                        self.last_update = Instant::now();
                    }
                    break;
                }
            }
        }
        if self.save_requested && self.input.actions.is_empty() {
            self.save_requested = false;
            let closing = std::mem::take(&mut self.close_requested);
            if self.save() && closing {
                event_loop.exit();
            }
        }
    }

    fn material_revision(&self) -> u64 {
        self.window
            .as_ref()
            .map_or(0, |window| window.renderer.material_revision())
    }

    fn render_pose(&self, now: Instant, fraction: f32) -> (Player, Player) {
        let mut player = self.game.player();
        if self.capture.is_some() {
            return (self.previous_camera.0, self.previous_camera.0);
        }
        let mut eye_offset = 0.0;
        let (previous, stepped) = self.previous_camera;
        let shift = std::array::from_fn::<_, 3, _>(|axis| player.feet[axis] - previous.feet[axis]);
        if shift.iter().all(|delta| delta.abs() < 1.0) {
            player.feet = std::array::from_fn(|axis| previous.feet[axis] + shift[axis] * fraction);
            if let Some(step) = self.step_camera {
                eye_offset += step.height_offset(now, stepped, fraction);
            }
            if previous.crouched != player.crouched || previous.swimming != player.swimming {
                let previous_height = previous.eye()[1] - previous.feet[1];
                let height = player.eye()[1] - player.feet[1];
                eye_offset += (previous_height - height) * (1.0 - fraction);
            }
        }
        if self.profile.is_some() {
            player.yaw = view::interpolate_yaw(previous.yaw, player.yaw, fraction);
            player.pitch = previous.pitch + (player.pitch - previous.pitch) * fraction;
        } else if !self.paused
            && !self.rest_menu
            && self
                .game
                .survival()
                .is_none_or(|mode| mode.sleep_session().is_none())
        {
            player.yaw += self.input.look[0];
            player.pitch = (player.pitch + self.input.look[1]).clamp(-1.55, 1.55);
        }
        let mut camera = player;
        camera.feet[1] += eye_offset;
        (player, camera)
    }

    fn visible_radius(&self) -> u32 {
        self.view_radius
            .unwrap_or(self.render_radius)
            .min(self.render_radius)
    }

    fn diagnostics(&self) -> control::Diagnostics {
        let (cached_mesh_sections, visible_mesh_sections, mesh_vertex_bytes) = self
            .window
            .as_ref()
            .map_or((0, 0, 0), |window| window.renderer.view_stats());
        control::Diagnostics {
            pending_ticks: u64::try_from(
                self.accumulated.as_nanos() / self.game.tick_interval().as_nanos(),
            )
            .unwrap_or(u64::MAX),
            last_mesh: self.last_mesh_latency,
            cached_mesh_sections,
            visible_mesh_sections,
            render_radius: self.render_radius,
            view_radius: self.visible_radius(),
            mesh_vertex_bytes,
            last_step_us: self.last_step_us,
            last_save: self.store.last_save(),
        }
    }

    fn complete_control(&mut self, result: Result<&str, &str>) {
        let revision = self.material_revision();
        let diagnostics = self.diagnostics();
        if let Some(controller) = &mut self.controller {
            controller.complete(&self.game, self.paused, revision, diagnostics, result);
        }
    }

    fn poll_control(&mut self, now: Instant) -> Option<Action> {
        use control::Command;

        let revision = self.material_revision();
        let diagnostics = self.diagnostics();
        let command = self.controller.as_mut()?.next_command(
            &self.game,
            self.paused,
            revision,
            diagnostics,
        )?;
        match command {
            Command::World(action) if !self.paused => return Some(Action::Control(action)),
            Command::World(_) => self.complete_control(Err("Simulation is paused")),
            Command::SetPaused(paused) => {
                let result = self.set_paused(paused, now);
                self.complete_control(result);
            }
            Command::Step if self.paused => {
                self.step_paused();
                self.complete_control(Ok("Stepped"));
            }
            Command::Step => self.complete_control(Err("Pause the simulation before stepping")),
            Command::ReloadMaterials(source) => {
                let result = self.reload_materials(Some(&source));
                self.complete_control(result.as_ref().copied().map_err(String::as_str));
            }
            Command::ReloadPack => {
                let result = self.reload_materials(None);
                self.complete_control(result.as_ref().copied().map_err(String::as_str));
            }
            Command::RenderRadius(radius) => {
                self.render_radius = radius;
                let visible_radius = self.visible_radius();
                if let Some(loaded) = &mut self.window {
                    loaded.renderer.set_render_radius(visible_radius);
                }
                self.complete_control(Ok("Client render radius applied"));
            }
            Command::Save => {
                if self.save() {
                    self.complete_control(Ok("World saved"));
                } else {
                    let message = self.message.clone();
                    self.complete_control(Err(&message));
                }
            }
        }
        None
    }

    fn set_paused(&mut self, paused: bool, now: Instant) -> Result<&'static str, &'static str> {
        if self.paused != paused {
            if paused && !self.input.actions.is_empty() {
                self.set_message("Apply pending input before pausing");
                return Err("Apply pending input before pausing");
            }
            self.paused = paused;
            self.accumulated = Duration::ZERO;
            self.last_update = now;
            self.single_step = false;
            self.input.mine_held = false;
            self.input.mine_tapped = false;
            self.input.use_held = false;
            self.mining = None;
            self.cancel_consuming();
        }
        let label = if paused { "Paused" } else { "Running" };
        self.set_message(label);
        Ok(label)
    }

    fn step_paused(&mut self) {
        self.tick(None);
        self.set_message(format!("Paused @ tick {}", self.game.tick()));
    }

    fn tick(&mut self, control_action: Option<Action>) {
        let mut actions = std::mem::take(&mut self.input.actions);
        let recipe_action =
            self.lookup
                .pending_recipe
                .take()
                .zip(self.inventory)
                .map(|(recipe, station)| {
                    let index = actions.len();
                    let action = match recipe {
                        hud::lookup::RecipeAction::Fill(id) => SurvivalAction::Inventory {
                            station,
                            action: SlotAction::FillRecipe(id),
                        },
                        hud::lookup::RecipeAction::Craft(id) => SurvivalAction::Craft(id),
                    };
                    actions.push(Action::Survival(action));
                    (index, recipe)
                });
        let catalog_start = actions.len();
        if !self.catalog.pending.is_empty() {
            if self.can_grant_catalog() {
                actions.extend(self.catalog.pending.drain(..).map(|grant| {
                    Action::Control(engine_core::ControlAction::GiveCatalogItem {
                        item: grant.item,
                        count: grant.count,
                        remaining_durability: grant.remaining,
                    })
                }));
            } else {
                self.catalog.pending.clear();
                self.catalog.finish(Err("Not authorized"));
            }
        }
        let catalog_actions = catalog_start..actions.len();
        let mut chewing = false;
        self.mining_particles
            .retain_mut(|particle| particle.tick(self.game.world()));
        if let Some(consuming) = &self.consuming {
            if self.material != consuming.slot
                || self.held_items()[consuming.hand as usize] != Some(consuming.item)
            {
                self.cancel_consuming();
            } else if self.game.tick() >= consuming.through {
                let consuming = self.consuming.take().expect("currently consuming");
                actions.push(Action::Survival(held_action(
                    consuming.hand,
                    consuming.slot,
                    HeldUse::Eat,
                )));
            } else {
                chewing = consuming.chewing(self.game.tick());
            }
        }
        let breaking = if let Some((hit, state, timed)) = self.advance_mining() {
            let action_index = actions.len();
            actions.push(Action::Survival(SurvivalAction::MineTarget {
                slot: self.material,
                position: hit.block,
                state,
            }));
            Some((hit, state, timed, action_index))
        } else if let Some(action_index) = actions.iter().position(|action| *action == Action::Mine)
        {
            self.game.aim().and_then(|hit| {
                self.game
                    .world()
                    .block(hit.block)
                    .map(|state| (hit, state, false, action_index))
            })
        } else {
            None
        };
        actions.extend(control_action);
        let profile_events = self.profile.as_mut().map_or_else(Vec::new, |profile| {
            profile.append_actions(&self.game, &mut actions)
        });
        if self.profile.is_some()
            && self.view_radius.is_some()
            && self.game.survival().is_some_and(|mode| {
                mode.food() < 12.0
                    && mode.inventory().slots()[0].is_some_and(|stack| stack.item == Item::Bread)
            })
        {
            actions.push(Action::Survival(SurvivalAction::Eat(0)));
        }
        let previous = self.game.player();
        let mut motion = if let Some(profile) = &self.profile {
            profile.motion(self.game.tick(), previous, self.view_radius.is_some())
        } else {
            if self.rest_menu || self.water_panel.is_some() {
                Motion::default()
            } else {
                self.input.motion(self.video.controls)
            }
        };
        let start = (self.show_debug || self.controller.is_some() || self.profile.is_some())
            .then(Instant::now);
        if self.inventory.is_none() && self.map_view.is_none() && !self.rest_menu {
            motion.held_slot = Some(self.material);
        }
        let step = if self.profile.is_some() {
            self.game.step_profiled(motion, &actions)
        } else {
            self.game.step(motion, &actions)
        };
        let tick = self.game.tick();
        self.pickup_flights.retain(|flight| flight.active(tick));
        let capacity = mesh::PickupFlight::LIMIT - self.pickup_flights.len();
        self.pickup_flights.extend(
            step.drop_pickups
                .iter()
                .filter_map(|drop| mesh::PickupFlight::new(drop, tick))
                .take(capacity),
        );
        if !step.completed_tasks.is_empty()
            && let Some(progress) = self
                .game
                .survival()
                .and_then(|mode| mode.stone_age_progress())
        {
            self.handbook.sync_stone(progress);
            self.completion_toasts.enqueue(
                step.completed_tasks
                    .iter()
                    .copied()
                    .filter(|&task| self.handbook.stone_task_revealed(task)),
            );
        }
        if !self.rest_menu
            && self
                .game
                .survival()
                .is_none_or(|mode| mode.sleep_session().is_none())
            && let Some(capture) = self.rest_capture.take()
        {
            self.set_capture(capture);
        }
        for index in catalog_actions {
            let result = match step.outcomes.get(index) {
                Some(Outcome::Control(result)) => result.map(|_| ()),
                _ => Err("Catalog grant not executed"),
            };
            self.catalog.finish(result);
        }
        if let Some((index, action)) = recipe_action {
            self.lookup.transfer_feedback = Some(match (action, step.outcomes.get(index)) {
                (hud::lookup::RecipeAction::Fill(_), Some(Outcome::SurvivalMessage(""))) => {
                    "材料已填入格子"
                }
                (_, Some(Outcome::SurvivalMessage(message))) => message,
                _ => "配方操作未完成",
            });
        }
        self.last_step_us =
            start.map(|instant| u64::try_from(instant.elapsed().as_micros()).unwrap_or(u64::MAX));
        if let Some(mode) = self.game.survival() {
            let now = Instant::now();
            for (slot, pop) in self.pickup_pops.iter_mut().enumerate() {
                let stack = mode.inventory().slots()[slot];
                if let (Some(stack), Some(kind)) = (stack, step.hotbar_pickups[slot]) {
                    *pop = Some(PickupPop {
                        stack,
                        kind,
                        started: now,
                    });
                } else if pop.is_some_and(|active| {
                    stack != Some(active.stack)
                        || now.saturating_duration_since(active.started) >= PickupPop::DURATION
                }) {
                    *pop = None;
                }
            }
        }
        if let Some((hit, state, timed, action_index)) = breaking
            && matches!(
                step.outcomes[action_index],
                Outcome::Edited
                    | Outcome::SurvivalMessage(
                        "Block mined" | "Block mined - move close to pick up" | "Fire extinguished"
                    )
            )
        {
            if let Some(audio) = &mut self.audio {
                if state == engine_core::content::FIRE {
                    audio.extinguish_fire();
                } else {
                    audio.block(audio::BlockCue::Break, state);
                }
            }
            mesh::MiningParticle::emit(
                &mut self.mining_particles,
                hit,
                state,
                self.game.tick(),
                true,
            );
            if timed {
                self.mining_delay = 5;
            }
        }
        if self.profile.is_none() && self.game.survival().is_some() {
            self.map.observe(
                &self.game,
                self.mesh.preview_pages(),
                !step.changed_sections.is_empty() || !step.added_sections.is_empty(),
            );
        }
        let player = self.game.player();
        let stepped_at = Instant::now();
        self.previous_camera = (previous, stepped_at);
        // Shore drinking remains an immediate action. Only lift empty hands when
        // the simulation has accepted a sip, never on a failed interaction.
        if step
            .sounds
            .iter()
            .any(|event| event.cue == engine_core::SoundCue::Drink)
            && self.held_items() == [None, None]
        {
            self.animation.play(Hand::Main, Gesture::Drink, stepped_at);
            self.animation.play(Hand::Off, Gesture::Drink, stepped_at);
        }
        let respawned = step
            .outcomes
            .contains(&Outcome::SurvivalMessage("Respawned"));
        let alive = self.game.survival().is_some_and(|mode| mode.is_alive());
        if respawned {
            self.animation.clear_hurt();
            self.damage_trail = hud::DamageTrail::default();
        } else if step.damage.is_some() {
            self.animation.hurt(stepped_at);
        }
        if let Some(audio) = &mut self.audio {
            if let Some(kind) = step.damage
                && !respawned
            {
                audio.damage(kind, !alive);
            }
            if chewing && alive {
                audio.chew();
            }
            if step.picked_up_item {
                audio.pickup();
            }
            audio.world_sounds(&step.sounds, player, stepped_at);
            for placed in &step.placed_blocks {
                audio.block(audio::BlockCue::Place, placed.state);
            }
            if !respawned && let Some(mode) = self.game.survival().filter(|_| alive) {
                audio.advance(previous, player, self.game.world(), mode);
            } else {
                audio.reset();
            }
        }
        if respawned {
            self.step_camera = None;
        } else if step.step_up > 0.0 && player.feet[1] > previous.feet[1] {
            let rise = player.feet[1] - previous.feet[1];
            self.step_camera = Some(view::StepCamera::start(stepped_at, rise, self.step_camera));
        }
        self.animation.travel(
            previous,
            player,
            player.feet_fluid(self.game.world()).is_some(),
            step.sprinting,
        );
        if let Some(profile) = &mut self.profile
            && let Some(elapsed) = self.last_step_us
            && let Err(error) = profile.tick(
                self.game.tick(),
                elapsed,
                self.accumulated.as_nanos() / TICK_INTERVAL.as_nanos(),
                &step,
            )
        {
            self.failure = Some(error.to_string());
        }
        for event in profile_events {
            self.apply_profile_event(event);
        }
        if self.controller.is_some() {
            if self
                .mesh_probe
                .as_ref()
                .is_some_and(|probe| step.removed_sections.contains(&probe.section))
            {
                self.mesh_probe = None;
            }
            if !step.changed_sections.is_empty() {
                self.mesh_probe = step
                    .changed_sections
                    .iter()
                    .copied()
                    .find(|section| self.game.world().section_states(*section).is_some())
                    .map(|section| MeshProbe {
                        section,
                        edit_tick: self.game.tick(),
                        started: Instant::now(),
                    });
            }
        }
        if self.game.survival().is_some_and(|mode| !mode.is_alive()) {
            self.handbook.open = false;
            self.chef = None;
            self.handbook.release_drag();
            self.cancel_consuming();
            if self
                .inventory
                .and_then(CraftingStation::storage_position)
                .is_some()
            {
                self.close_inventory();
            } else {
                self.inventory = None;
                self.station_help = false;
                self.catalog.close();
                self.sync_text_ime();
                self.pack_press = None;
            }
            if self.input.captured {
                self.set_capture(false);
            }
        } else if let Some(at) = self.inventory.and_then(CraftingStation::storage_position)
            && !self
                .game
                .survival()
                .and_then(|mode| mode.output_bin(at))
                .is_some_and(|bin| bin.lid_is_open())
        {
            self.close_inventory();
        } else if let Some(CraftingStation::Furnace(at)) = self.inventory
            && self
                .game
                .survival()
                .and_then(|mode| mode.furnace(at))
                .is_none()
        {
            self.close_inventory();
        } else if let Some(station) = self.inventory
            && match station {
                CraftingStation::SeedBag(id) => self
                    .game
                    .survival()
                    .and_then(|mode| mode.seed_bag_slots(id))
                    .is_none(),
                CraftingStation::MealBox(id) => self
                    .game
                    .survival()
                    .and_then(|mode| mode.meal_box_slots(id))
                    .is_none(),
                CraftingStation::CottonBackpack(id) => self
                    .game
                    .survival()
                    .and_then(|mode| mode.backpack_slots(id))
                    .is_none(),
                CraftingStation::GrainSack(id) => self
                    .game
                    .survival()
                    .and_then(|mode| mode.grain_sack_slots(id))
                    .is_none(),
                _ => false,
            }
        {
            self.close_inventory();
        }
        if control_action.is_some() {
            let result = match step.outcomes.last() {
                Some(Outcome::Control(result)) => *result,
                _ => Err("No control outcome returned by the game"),
            };
            self.complete_control(result);
        }
        self.mesh.update_residency(
            self.game.world(),
            &step.added_sections,
            &step.removed_sections,
        );
        if let Some(loaded) = &mut self.window {
            for section in step.removed_sections {
                if !self.mesh.keeps_preview(section) {
                    loaded.renderer.unload_section(section);
                }
            }
        }
        self.mesh.invalidate(step.changed_sections);
        self.sync_furnace_materials();
        // Rejected starts stay on the schedule with their exact inputs intact.
        if let Some(panel) = self.chef.as_mut()
            && panel.planning_challenge
            && actions.iter().any(|a| {
                matches!(
                    a,
                    Action::Survival(SurvivalAction::Chef {
                        action: engine_core::kitchen::Action::Begin { .. },
                        ..
                    })
                )
            })
            && self
                .game
                .survival()
                .and_then(|mode| mode.chef_room(panel.anchor))
                .is_some_and(|r| r.active_mode() == Some(engine_core::kitchen::Mode::Challenge))
        {
            panel.planning_challenge = false;
        }
        for outcome in step.outcomes {
            let portable = match outcome {
                Outcome::SeedBagOpened(id)
                    if self
                        .game
                        .survival()
                        .and_then(|mode| mode.seed_bag_slots(id))
                        .is_some() =>
                {
                    Some(CraftingStation::SeedBag(id))
                }
                Outcome::MealBoxOpened(id)
                    if self
                        .game
                        .survival()
                        .and_then(|mode| mode.meal_box_slots(id))
                        .is_some() =>
                {
                    Some(CraftingStation::MealBox(id))
                }
                Outcome::CottonBackpackOpened(id)
                    if self
                        .game
                        .survival()
                        .and_then(|mode| mode.backpack_slots(id))
                        .is_some() =>
                {
                    Some(CraftingStation::CottonBackpack(id))
                }
                Outcome::GrainSackOpened(id)
                    if self
                        .game
                        .survival()
                        .and_then(|mode| mode.grain_sack_slots(id))
                        .is_some() =>
                {
                    Some(CraftingStation::GrainSack(id))
                }
                _ => None,
            };
            if let Some(station) = portable {
                if self.inventory.is_none() {
                    self.open_inventory(station);
                } else if self.inventory == Some(CraftingStation::Player)
                    && matches!(station, CraftingStation::CottonBackpack(_))
                {
                    self.inventory = Some(station);
                    self.catalog.close();
                    self.lookup.close();
                    self.sync_text_ime();
                }
            }
            if let Outcome::WoodenCartOpened(id) = outcome
                && self.inventory.is_none()
                && self.game.survival().is_some_and(|mode| mode.is_alive())
            {
                self.open_inventory(CraftingStation::WoodenCart(id));
            }
            if let Outcome::ChestOpened(at) = outcome {
                if self.game.survival().is_some_and(|mode| mode.is_alive()) {
                    if self.inventory.is_none() {
                        if let Some(station) = self
                            .game
                            .world()
                            .block(at)
                            .and_then(|state| CraftingStation::storage(at, state))
                        {
                            self.open_inventory(station);
                        }
                    }
                } else {
                    self.input
                        .push(Action::Survival(SurvivalAction::CloseChest(at)));
                }
            }
            let mut text = message(outcome);
            if !text.is_empty() && self.module_manifest.is_some() {
                text = format!("{text} @ tick {}", self.game.tick());
            }
            self.set_message(text);
        }
    }

    fn advance_mining(&mut self) -> Option<(engine_core::RayHit, BlockState, bool)> {
        let tapped = std::mem::take(&mut self.input.mine_tapped);
        if self.rest_menu
            || self
                .game
                .survival()
                .is_some_and(|mode| mode.sleep_session().is_some())
        {
            self.mining = None;
            return None;
        }
        if (tapped || self.input.mine_held)
            && let Some(id) = self.game.target_wooden_cart()
        {
            if tapped && self.input.held(self.video.controls, Control::Sneak) {
                self.input
                    .push(Action::Survival(SurvivalAction::PackWoodenCart(id)));
            }
            self.mining = None;
            return None;
        }
        if tapped && let Some(animal) = self.game.target_animal() {
            self.input
                .push(Action::Survival(SurvivalAction::StrikeAnimalWith {
                    id: animal.id,
                    slot: self.material,
                }));
            self.animation.swing_if_ready(Instant::now());
            self.mining = None;
            return None;
        }
        let active = self.input.mine_held || tapped;
        let target = (|| {
            if !active {
                return None;
            }
            let survival = self.game.survival().filter(|mode| mode.is_alive())?;
            let hit = self.game.aim()?;
            let state = self.game.world().block(hit.block)?;
            let slot = self.material;
            let item = survival.inventory().slots()[slot].map(|stack| stack.item);
            Some((hit, (hit.block, state, slot, item)))
        })();
        let Some((hit, target)) = target else {
            self.mining = None;
            return None;
        };
        self.animation.swing_if_ready(Instant::now());
        if self.mining_delay > 0 {
            self.mining_delay -= 1;
            return None;
        }
        let mode = self.game.survival()?;
        let duration = mode.mining_duration(self.game.world(), target.0, target.1, target.2);
        let blocked = duration.is_err();
        let total = duration.unwrap_or_else(|_| {
            (u128::from(BLOCKED_MINE_SECONDS) * 1_000 / TICK_INTERVAL.as_millis()) as u16
        });
        if total == 1 {
            self.mining = None;
            return Some((hit, target.1, false));
        }
        if let Some(work) = self
            .mining
            .as_mut()
            .filter(|work| work.target == target && work.blocked == blocked && work.total == total)
        {
            if work.advance() {
                self.mining = None;
                return Some((hit, target.1, true));
            }
        } else {
            self.mining = Some(Mining {
                target,
                total,
                elapsed: 0,
                blocked,
            });
        }
        if blocked {
            return None;
        }
        if self
            .mining
            .as_ref()
            .is_some_and(|work| work.elapsed.is_multiple_of(4))
            && let Some(audio) = &mut self.audio
        {
            audio.block(audio::BlockCue::Hit, target.1);
        }
        mesh::MiningParticle::emit(
            &mut self.mining_particles,
            hit,
            target.1,
            self.game.tick(),
            false,
        );
        None
    }

    fn choose_rest(&mut self, hours: engine_core::SleepHours) {
        self.rest_menu = false;
        self.input
            .push(Action::Survival(SurvivalAction::Sleep(hours)));
    }

    fn world_button(&mut self, control: Control, state: ElementState) {
        if state == ElementState::Released {
            match control {
                Control::Mine => {
                    self.input.mine_held = false;
                    self.mining = None;
                }
                Control::Use => {
                    self.input.use_held = false;
                    if self
                        .consuming
                        .as_ref()
                        .is_some_and(|consuming| consuming.held_button)
                    {
                        self.cancel_consuming();
                    }
                }
                _ => (),
            }
            return;
        }
        if !self.input.captured || self.paused || self.mesh.is_entering() {
            return;
        }
        match control {
            Control::Mine if self.game.survival().is_some() => {
                if self.consuming.is_none() {
                    self.animation.swing_if_ready(Instant::now());
                    self.input.mine_held = true;
                    self.input.mine_tapped = true;
                }
            }
            Control::Use if self.game.survival().is_some_and(|mode| mode.is_alive()) => {
                self.input.use_held = true;
                self.use_held();
            }
            Control::Mine => self.input.push(Action::Mine),
            Control::Use => self
                .input
                .push(Action::Place(SECTION_MATERIALS[self.material])),
            _ => (),
        }
    }

    fn press(&mut self, key: KeyCode) {
        if self.mesh.is_entering() {
            return;
        }
        if self.pause_menu.is_some() {
            self.pause_input(key);
            return;
        }
        if self
            .game
            .survival()
            .is_some_and(|mode| mode.sleep_session().is_some())
        {
            match key {
                KeyCode::Escape => self.toggle_pause_menu(),
                KeyCode::Space => self.input.push(Action::Survival(SurvivalAction::Wake)),
                KeyCode::F5 => self.save_requested = true,
                _ => {}
            }
            return;
        }
        if self.rest_menu {
            let hours = match key {
                KeyCode::Digit1 | KeyCode::Enter => Some(engine_core::SleepHours::Two),
                KeyCode::Digit2 => Some(engine_core::SleepHours::Four),
                KeyCode::Digit3 => Some(engine_core::SleepHours::Six),
                KeyCode::F5 => {
                    self.save_requested = true;
                    None
                }
                KeyCode::Escape => {
                    self.toggle_pause_menu();
                    None
                }
                _ => None,
            };
            if let Some(hours) = hours {
                self.choose_rest(hours);
            }
            return;
        }
        if key == KeyCode::F12 && self.game.survival().is_some() {
            let skin = self
                .animation
                .skin
                .next(self.steve_skin.is_some(), self.local_skin.is_some());
            self.animation.skin = skin;
            let label = self
                .local_skin
                .as_ref()
                .filter(|_| skin == PlayerSkin::Local)
                .map_or_else(|| skin.label().into(), |local| local.label.clone());
            self.set_message(label);
            return;
        }
        if key == KeyCode::F1 && self.return_to_launcher {
            if self.persist_video {
                if self.inventory.is_none() && self.map_view.is_none() {
                    self.toggle_pause_menu();
                }
            } else {
                self.set_capture(false);
                self.return_requested = true;
            }
            return;
        }
        if key == KeyCode::F2 && self.controller.is_some() {
            let _ = self.set_paused(!self.paused, Instant::now());
            return;
        }
        if self.map_view.is_some() {
            self.map_key(key, None);
            return;
        }
        if self.handbook.open {
            self.handbook_key(key);
            return;
        }
        if key == KeyCode::KeyM
            && self.inventory.is_none()
            && self.game.survival().is_some_and(|mode| mode.is_alive())
        {
            self.open_map_at(None);
            return;
        }
        if self.paused
            && !matches!(
                key,
                KeyCode::Escape | KeyCode::F3 | KeyCode::F5 | KeyCode::F6 | KeyCode::F11
            )
        {
            return;
        }
        let number = match key {
            KeyCode::Digit1 => Some(0),
            KeyCode::Digit2 => Some(1),
            KeyCode::Digit3 => Some(2),
            KeyCode::Digit4 => Some(3),
            KeyCode::Digit5 => Some(4),
            KeyCode::Digit6 => Some(5),
            KeyCode::Digit7 => Some(6),
            KeyCode::Digit8 => Some(7),
            KeyCode::Digit9 => Some(8),
            _ => None,
        };
        let survival = self.game.survival().is_some();
        if key == KeyCode::KeyP && self.game.survival().is_some_and(|mode| !mode.is_alive()) {
            self.input.push(Action::Survival(SurvivalAction::Respawn));
            return;
        }
        if let Some(station) = self.inventory {
            match key {
                KeyCode::Escape if self.station_help => self.station_help = false,
                KeyCode::Escape | KeyCode::KeyE => self.close_inventory(),
                KeyCode::KeyB => self.open_quick_backpack(),
                KeyCode::F5 => self.save_requested = true,
                KeyCode::KeyQ => {
                    if let Some(target @ InventorySlot::Bag(slot)) = self.hovered_slot(station)
                        && self
                            .game
                            .survival()
                            .is_some_and(|mode| mode.pack_stack_at(station, target).is_some())
                    {
                        self.drop_slot(slot);
                    }
                }
                _ => {
                    if let (Some(number), Some(slot)) = (number, self.hovered_slot(station)) {
                        self.input.push(Action::Survival(SurvivalAction::Inventory {
                            station,
                            action: SlotAction::Swap(slot, number),
                        }));
                    }
                }
            }
            return;
        }
        if let Some(number) = number {
            if survival || number < SECTION_MATERIALS.len() {
                self.material = number;
                self.hotbar_slide = None;
            }
            return;
        }
        let slot = self.material;
        match key {
            KeyCode::Escape => self.toggle_pause_menu(),
            KeyCode::F3 if self.paused => self.single_step = true,
            KeyCode::F3 if survival => {
                self.show_debug = !self.show_debug;
                self.last_present = None;
                self.frame_interval_ms = None;
            }
            KeyCode::F5 => self.save_requested = true,
            KeyCode::F11 if survival => self.perspective = self.perspective.next(),
            KeyCode::F6 => {
                let _ = self.reload_materials(None);
            }
            KeyCode::F7 if self.module_manifest.is_some() => self
                .input
                .push(Action::Survival(SurvivalAction::ToggleFurnaceStrategy)),
            KeyCode::F8 if self.module_manifest.is_some() => self.load_module_manifest(),
            KeyCode::F9 if self.module_manifest.is_some() => self
                .input
                .push(Action::Survival(SurvivalAction::SetSmelterModule(None))),
            KeyCode::F10 if self.module_manifest.is_some() => self
                .input
                .push(Action::Survival(SurvivalAction::DeployModuleSmelter)),
            KeyCode::KeyL if self.game.is_stone_age() => self.open_handbook(),
            KeyCode::Tab if self.game.is_stone_age() => {
                self.video.climate_panel = !self.video.climate_panel;
                self.save_video_settings(false);
            }
            KeyCode::Tab if self.game.survival().is_some_and(|mode| mode.is_alive()) => {
                self.open_inventory(CraftingStation::Player);
            }
            KeyCode::F4 if self.game.survival().is_some_and(|mode| mode.is_alive()) => {
                if let Some(item) = self.held_items()[0] {
                    self.open_pack_lookup(item, hud::lookup::Tab::Uses);
                } else if self.game.is_stone_age() {
                    self.video.climate_panel = true;
                    self.save_video_settings(false);
                } else {
                    self.open_inventory(CraftingStation::Player);
                }
            }
            KeyCode::KeyB => self.open_quick_backpack(),
            KeyCode::KeyE if self.game.survival().is_some_and(|mode| mode.is_alive()) => {
                self.open_inventory(CraftingStation::Player)
            }
            KeyCode::KeyR if survival && !self.game.is_stone_age() => {
                self.animation
                    .play(Hand::Main, Gesture::Use, Instant::now());
                self.input.push(Action::Survival(SurvivalAction::Collect));
            }
            KeyCode::KeyH if survival => self.queue_held(Hand::Main, HeldUse::Till),
            KeyCode::KeyG if survival => {
                self.queue_held(Hand::Main, HeldUse::Sow);
            }
            KeyCode::KeyZ if survival => {
                self.begin_consuming(Hand::Main, false);
            }
            KeyCode::KeyQ if survival => self.drop_slot(slot),
            KeyCode::Delete if self.input.captured && self.game.is_stone_age() => {
                self.discard_water();
            }
            KeyCode::KeyX if survival => {
                self.animation
                    .play(Hand::Main, Gesture::Use, Instant::now());
                self.input
                    .push(Action::Survival(SurvivalAction::ThrowStone(slot)));
            }
            KeyCode::KeyF if !survival => self.input.push(Action::ToggleRelay),
            KeyCode::KeyF if survival => {
                self.cancel_consuming();
                self.input.push(Action::Survival(SurvivalAction::Inventory {
                    station: CraftingStation::Player,
                    action: SlotAction::Swap(InventorySlot::Offhand, slot),
                }))
            }
            KeyCode::KeyE if !survival => self.input.push(Action::Interact),
            KeyCode::KeyR if !survival => self.input.push(Action::Pulse),
            _ => {}
        }
    }

    fn discard_water(&mut self) {
        if self.consuming.is_some() || !self.game.survival().is_some_and(|mode| mode.is_alive()) {
            return;
        }
        let [main, off] = self.held_items();
        let held = main.or(off);
        if held.is_some_and(|item| item.is_water_cup() || item.is_waterskin()) {
            let hand = if main.is_some() {
                Hand::Main
            } else {
                Hand::Off
            };
            self.queue_held(hand, HeldUse::DiscardWater);
        } else if held.is_none()
            && self
                .game
                .aim()
                .and_then(|hit| self.game.world().block(hit.block))
                .and_then(engine_core::content::placed_cup_item)
                .is_some_and(Item::is_water_cup)
        {
            self.queue_held(Hand::Main, HeldUse::DiscardWater);
        }
    }

    fn drop_slot(&mut self, slot: usize) {
        let action = if self.modifiers.control_key() {
            SurvivalAction::DropStack(slot)
        } else {
            SurvivalAction::Drop(slot)
        };
        self.input.push(Action::Survival(action));
    }

    fn button_sound(&mut self) {
        if let Some(audio) = &mut self.audio {
            audio.button();
        }
    }

    fn hovered_slot(&self, station: CraftingStation) -> Option<InventorySlot> {
        if self.station_help || self.active_research_desk().is_some() {
            return None;
        }
        let (cursor, loaded) = self.cursor.zip(self.window.as_ref())?;
        let size = loaded.renderer.size();
        if hud::has_catalog(station) && hud::catalog_placement(size).contains(cursor)
            || self
                .lookup
                .panel(hud::catalog_placement(size))
                .is_some_and(|panel| catalog::contains(panel, cursor))
        {
            return None;
        }
        hud::pack_slot_at(size, station, cursor)
    }

    fn quick_drag_pack(
        &mut self,
        station: CraftingStation,
        previous: PhysicalPosition<f64>,
        current: PhysicalPosition<f64>,
    ) {
        if !self.modifiers.shift_key() || self.station_help {
            return;
        }
        let Some(size) = self.window.as_ref().map(|window| window.renderer.size()) else {
            return;
        };
        let Some(mode) = self.game.survival() else {
            return;
        };
        for (slot, cursor) in hud::pack_slots_crossed(size, station, previous, current) {
            if self.inventory_overlay_at(size, station, cursor).is_some() {
                continue;
            }
            let Some(press) = &mut self.pack_press else {
                return;
            };
            for slot in press.visit_quick(slot).into_iter().flatten() {
                let occupied = if slot == InventorySlot::Result {
                    // Taking finished output is a transfer. Recipe previews can place new orders.
                    mode.craft_order(station)
                        .is_some_and(|order| order.remaining == 0 && order.output.is_some())
                } else {
                    mode.pack_stack_at(station, slot).is_some()
                };
                if occupied {
                    self.input.push(Action::Survival(SurvivalAction::Inventory {
                        station,
                        action: SlotAction::Quick(slot),
                    }));
                }
            }
        }
    }

    fn inventory_overlay_at(
        &self,
        size: (u32, u32),
        station: CraftingStation,
        cursor: PhysicalPosition<f64>,
    ) -> Option<InventoryOverlay> {
        if matches!(station, CraftingStation::TimberMachine(_))
            && self
                .game
                .survival()
                .is_some_and(|mode| mode.craft_order(station).is_none())
            && let Some(item) = hud::timber_mode_at(size, station, cursor)
        {
            return Some(InventoryOverlay::TimberMode(item));
        }
        if let Some(action) = hud::sort_button_at(size, station, cursor) {
            return Some(InventoryOverlay::Sort(action));
        }
        if hud::cart_load_hit(size, station, cursor) {
            return Some(InventoryOverlay::LoadCart);
        }
        if matches!(station, CraftingStation::Kiln(_))
            && hud::kiln_guide_hit(size, station, cursor, self.station_help)
        {
            return Some(InventoryOverlay::KilnGuide);
        }
        if self.station_help {
            return None;
        }
        if let CraftingStation::Kiln(at) = station
            && self
                .game
                .survival()
                .and_then(|mode| mode.kiln_at(at, self.game.world()))
                .is_some_and(|kiln| kiln.can_cancel_firing)
            && hud::kiln_cancel_hit(size, station, cursor)
        {
            return Some(InventoryOverlay::CancelKiln);
        }
        if self
            .lookup
            .panel(hud::catalog_placement(size))
            .is_some_and(|panel| catalog::contains(panel, cursor))
        {
            Some(InventoryOverlay::Lookup)
        } else if hud::has_catalog(station) && hud::catalog_placement(size).contains(cursor) {
            Some(InventoryOverlay::Catalog)
        } else {
            None
        }
    }

    fn click_inventory_overlay(
        &mut self,
        overlay: InventoryOverlay,
        size: (u32, u32),
        station: CraftingStation,
        press: hud::chrome::PointerPress,
        cursor: PhysicalPosition<f64>,
        right: bool,
    ) {
        let origin = press.origin;
        match overlay {
            InventoryOverlay::TimberMode(item) => {
                if !right {
                    self.pack_press = None;
                    self.button_sound();
                    self.input.push(Action::Survival(SurvivalAction::Inventory {
                        station,
                        action: SlotAction::SelectTimber(item),
                    }));
                }
            }
            InventoryOverlay::Sort(action) => {
                if !right {
                    self.pack_press = None;
                    self.button_sound();
                    self.input.push(Action::Survival(SurvivalAction::Inventory {
                        station,
                        action,
                    }));
                }
            }
            InventoryOverlay::LoadCart => {
                if !right && let CraftingStation::WoodenCart(id) = station {
                    self.pack_press = None;
                    self.button_sound();
                    self.input
                        .push(Action::Survival(SurvivalAction::LoadWoodenCart(id)));
                }
            }
            InventoryOverlay::KilnGuide => {
                if !right {
                    self.station_help = !self.station_help;
                    self.pack_press = None;
                    self.button_sound();
                }
            }
            InventoryOverlay::CancelKiln => {
                if !right {
                    self.button_sound();
                    self.input.push(Action::Survival(SurvivalAction::Inventory {
                        station,
                        action: SlotAction::CancelOrder,
                    }));
                }
            }
            InventoryOverlay::Lookup => {
                self.catalog.blur();
                if self
                    .lookup
                    .click(hud::catalog_placement(size), station, origin, cursor, right)
                {
                    self.button_sound();
                }
                if self.lookup.back_to_parent
                    || (self.lookup_return.is_some() && !self.lookup.is_open())
                {
                    self.close_inventory();
                } else {
                    self.sync_text_ime();
                }
            }
            InventoryOverlay::Catalog => {
                let placement = hud::catalog_placement(size);
                let authorized = self.can_grant_catalog();
                if right {
                    if let Some(item) = self.catalog.item_at(placement, authorized, cursor) {
                        self.lookup.sync(&self.game);
                        self.lookup.open(item, hud::lookup::Tab::Uses);
                        self.button_sound();
                    }
                } else if self
                    .catalog
                    .click(placement, authorized, press.shift, origin, cursor)
                {
                    self.open_catalog_lookup();
                    self.button_sound();
                }
                self.sync_text_ime();
            }
        }
    }

    fn can_grant_catalog(&self) -> bool {
        !self.paused
            && self.pause_menu.is_none()
            && self.game.survival().is_some_and(|mode| {
                mode.is_alive() && (mode.catalog_cheats_enabled() || self.controller.is_some())
            })
    }

    fn map_key(&mut self, key: KeyCode, text: Option<&str>) {
        let Some(view) = &mut self.map_view else {
            return;
        };
        if self.modifiers.alt_key() || self.modifiers.super_key() {
            return;
        }
        if key == KeyCode::F5 && view.editor.is_none() {
            self.save_requested = true;
            return;
        }
        let rows = self
            .window
            .as_ref()
            .map_or(0, |loaded| hud::MapLayout::new(loaded.renderer.size()).rows);
        if view.key(
            &mut self.map,
            self.game.player(),
            rows,
            key,
            text,
            self.modifiers,
        ) {
            let capture = view.return_to_capture;
            self.map_view = None;
            self.set_capture(capture);
        }
        self.sync_text_ime();
    }

    fn open_map_at(&mut self, target: Option<BlockPosition>) {
        self.map
            .observe(&self.game, self.mesh.preview_pages(), false);
        let mut view = MapView::new(self.game.player(), self.input.captured);
        if let Some(BlockPosition([x, _, z])) = target {
            if let Some(position) = self.map.marker_near([x, z])
                && let Some(loaded) = &self.window
            {
                view.locate(
                    &mut self.map,
                    position,
                    hud::MapLayout::new(loaded.renderer.size()).rows,
                );
            } else {
                view.center = [x as f32 + 0.5, z as f32 + 0.5];
            }
        }
        self.map_view = Some(view);
        self.set_capture(false);
    }

    fn open_chef(&mut self, at: BlockPosition, part: Option<BlockPosition>) {
        let mut panel = hud::chef::Panel::new(at, part);
        panel.solo = engine_core::kitchen::Fixture::at(self.game.world(), at).is_some();
        if !panel.solo
            && let Some(request) = self
                .game
                .survival()
                .and_then(|player| player.chef_requested_recipe())
        {
            panel.pinned = true;
            panel.recipe = request.recipe;
            panel.portions = request.portions;
            panel.prepared = request.use_prepared;
        }
        self.chef = Some(panel);
        self.chef_filter.clear();
        self.chef_search = false;
        self.set_capture(false);
    }

    fn send_chef_action(&mut self, at: BlockPosition, mut action: engine_core::kitchen::Action) {
        use engine_core::kitchen::Action as Cook;
        let elapsed = self.accumulated + Instant::now().saturating_duration_since(self.last_update);
        let fraction = elapsed.as_millis().min(49) as u8;
        match &mut action {
            Cook::Begin { sub_tick_ms, .. }
            | Cook::BeginBatch { sub_tick_ms, .. }
            | Cook::Operate { sub_tick_ms, .. }
            | Cook::Practice { sub_tick_ms, .. } => *sub_tick_ms = fraction,
            _ => {}
        }
        self.input
            .push(Action::Survival(SurvivalAction::Chef { at, action }));
    }

    fn close_chef(&mut self) {
        if self
            .chef
            .as_mut()
            .is_some_and(hud::chef::Panel::return_from_book)
        {
            self.chef_search = false;
            return;
        }
        if let Some(panel) = self.chef
            && !panel.book
            && !panel.dining
        {
            self.send_chef_action(panel.anchor, engine_core::kitchen::Action::Settle);
        }
        if let Some(panel) = self.chef.take()
            && self
                .game
                .survival()
                .and_then(|mode| mode.chef_room(panel.anchor))
                .is_some_and(|room| {
                    room.active_mode() == Some(engine_core::kitchen::Mode::Challenge)
                        || room.lesson().is_some()
                })
        {
            self.send_chef_action(panel.anchor, engine_core::kitchen::Action::Cancel);
        }
        self.set_capture(true);
    }

    fn open_handbook(&mut self) {
        if !self.game.survival().is_some_and(|mode| mode.is_alive()) {
            return;
        }
        self.handbook.open = true;
        self.handbook.return_to_capture = self.input.captured;
        self.set_capture(false);
    }

    fn close_handbook(&mut self) {
        self.handbook.open = false;
        self.handbook.release_drag();
        let capture = std::mem::take(&mut self.handbook.return_to_capture);
        self.set_capture(capture);
    }

    fn handbook_action(&mut self) {
        use hud::handbook::Chapter;
        let Some(progress) = self
            .game
            .survival()
            .and_then(|mode| mode.stone_age_progress())
        else {
            return;
        };
        if self.handbook.chapter == Chapter::Farming {
            if let Some(field) = hud::handbook::farming_field(&self.game, progress) {
                self.open_map_at(Some(field));
            } else {
                self.handbook.select_chapter(Chapter::Crops, progress);
            }
        } else if self.handbook.viewing_cultivation() {
            if let Some(seed) = progress.seed_source(self.handbook.selected_crop()) {
                self.open_map_at(Some(seed.source));
            }
        } else if !self.handbook.detail {
            self.handbook.open_selected(progress);
        }
    }

    fn handbook_crop_pick(&mut self, pick: hud::handbook::crop_guide::Pick) {
        use hud::handbook::crop_guide::Pick;
        use hud::lookup::Tab;
        let crop = self.handbook.selected_crop();
        match pick {
            Pick::Panel(panel) => self.handbook.crop_panel(panel),
            Pick::Crop(crop) => self.handbook.select_crop(crop),
            Pick::Seed => {
                let item = if crop == engine_core::CropKind::Cotton {
                    Item::CottonBoll
                } else {
                    crop.planting_item()
                };
                self.open_pack_lookup(item, Tab::Obtain);
                self.lookup.focus_crop(crop, false);
            }
            Pick::Harvest => {
                self.open_pack_lookup(crop.produce(), Tab::Obtain);
                self.lookup.focus_crop(crop, true);
            }
            Pick::Uses => self.open_pack_lookup(crop.produce(), Tab::Uses),
            Pick::Source(at) => self.open_map_at(Some(at)),
            Pick::Route => {
                if let Some(progress) = self
                    .game
                    .survival()
                    .and_then(|mode| mode.stone_age_progress())
                {
                    self.handbook.open_crop_route(progress);
                }
            }
        }
    }

    fn handbook_key(&mut self, key: KeyCode) {
        if self.handbook.chapter == hud::handbook::Chapter::Farming
            && self.handbook.farming.modal_open()
            && let Some(tab) = lookup_tab(key)
        {
            self.open_farming_lookup(tab);
            return;
        }
        if self.handbook.viewing_cultivation()
            && let Some(tab) = lookup_tab(key)
        {
            use hud::handbook::crop_guide::Pick;
            self.handbook_crop_pick(match tab {
                hud::lookup::Tab::Obtain => Pick::Harvest,
                hud::lookup::Tab::Uses => Pick::Uses,
            });
            return;
        }
        if self.handbook.farming_key(key) {
            return;
        }
        if key == KeyCode::KeyL || (key == KeyCode::Escape && !self.handbook.detail) {
            self.close_handbook();
            return;
        }
        let Some(progress) = self
            .game
            .survival()
            .and_then(|mode| mode.stone_age_progress())
        else {
            return;
        };
        match key {
            KeyCode::Escape | KeyCode::Backspace => self.handbook.detail = false,
            KeyCode::BracketLeft | KeyCode::BracketRight if !self.handbook.detail => self
                .handbook
                .cycle_chapter(progress, key == KeyCode::BracketRight),
            KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::ArrowUp | KeyCode::ArrowDown
                if !self.handbook.detail =>
            {
                self.handbook.move_selection(
                    progress,
                    matches!(key, KeyCode::ArrowRight | KeyCode::ArrowDown),
                );
            }
            KeyCode::ArrowLeft | KeyCode::ArrowRight if self.handbook.detail => {
                self.handbook
                    .move_item_selection(key == KeyCode::ArrowRight);
            }
            KeyCode::KeyR | KeyCode::KeyU if self.handbook.detail => {
                if let Some(size) = self.window.as_ref().map(|window| window.renderer.size())
                    && let Some(item) = self.handbook.lookup_target(size, self.cursor)
                {
                    let tab = if key == KeyCode::KeyR {
                        hud::lookup::Tab::Obtain
                    } else {
                        hud::lookup::Tab::Uses
                    };
                    self.open_pack_lookup(item, tab);
                }
            }
            KeyCode::KeyV if !self.handbook.detail => self.handbook.toggle_filter(),
            KeyCode::KeyB => {
                if let Some(task) = self.handbook.current(progress) {
                    self.input
                        .push(Action::Survival(SurvivalAction::ToggleTaskFavorite(task)));
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if let Some(item) = self.handbook.focused_item() {
                    self.open_pack_lookup(item, hud::lookup::Tab::Obtain);
                } else {
                    self.handbook_action();
                }
            }
            KeyCode::KeyM
                if self.handbook.chapter == hud::handbook::Chapter::Farming
                    || self.handbook.viewing_cultivation() =>
            {
                self.handbook_action();
            }
            KeyCode::F5 => self.save_requested = true,
            _ => (),
        }
    }

    fn handbook_click(&mut self, state: ElementState, released_at: Option<PhysicalPosition<f64>>) {
        use hud::handbook::Click;
        if state == ElementState::Released && self.handbook.release_drag() {
            return;
        }
        let Some((cursor, window)) = self.cursor.zip(self.window.as_ref()) else {
            return;
        };
        let Some(mode) = self.game.survival() else {
            return;
        };
        let Some(progress) = mode.stone_age_progress() else {
            return;
        };
        let size = window.renderer.size();
        self.handbook.sync_tasks(mode, size);
        let target = hud::handbook::click_at(size, cursor, &self.handbook, progress);
        if state == ElementState::Pressed {
            if target == Click::Pan {
                self.handbook.start_drag(cursor);
            }
            return;
        }
        if !released_at.is_some_and(|origin| {
            hud::handbook::click_at(size, origin, &self.handbook, progress) == target
        }) {
            return;
        }
        match target {
            Click::Chapter(chapter) => self.handbook.select_chapter(chapter, progress),
            Click::Chef(pick) => {
                hud::handbook::chef::pick(&mut self.handbook, pick, mode, &self.game)
            }
            Click::Crops(pick) => self.handbook_crop_pick(pick),
            Click::Farming(hud::handbook::farming::Pick::Guide(tab)) => {
                if !self.open_farming_lookup(tab) {
                    return;
                }
            }
            Click::Farming(pick @ hud::handbook::farming::Pick::Item(_)) => {
                self.handbook.farming.apply(pick);
                if !self.open_farming_lookup(hud::lookup::Tab::Obtain) {
                    self.open_farming_lookup(hud::lookup::Tab::Uses);
                }
            }
            Click::Farming(hud::handbook::farming::Pick::Pass(task)) => {
                self.input
                    .push(Action::Survival(SurvivalAction::PassHandbookTask(
                        engine_core::HandbookTask::Farming(task),
                    )))
            }
            Click::Farming(hud::handbook::farming::Pick::ConfirmResearch) => self
                .input
                .push(Action::Survival(SurvivalAction::ConfirmFarmResearchGuide)),
            Click::Farming(pick) => self.handbook.farming.apply(pick),
            Click::Home => self.handbook.reset(),
            Click::LocateField => {
                if let Some(field) = hud::handbook::farming_field(&self.game, progress) {
                    self.open_map_at(Some(field));
                } else {
                    return;
                }
            }
            Click::Task(task) => self.handbook.select(task),
            Click::Read(topic) => self.handbook.intro_selected = topic,
            Click::ToggleStatusGuide => {
                self.handbook.show_status_guide = !self.handbook.show_status_guide;
                if !self.handbook.show_status_guide {
                    self.handbook.intro_selected = engine_core::IntroTopic::Basics;
                }
            }
            Click::ConfirmRead(topic) => self
                .input
                .push(Action::Survival(SurvivalAction::ReadIntro(topic))),
            Click::Filter => self.handbook.toggle_filter(),
            Click::Fit => self.handbook.fit(size, progress),
            Click::Favorite => self.handbook_key(KeyCode::KeyB),
            Click::Pass(task) => {
                self.input
                    .push(Action::Survival(SurvivalAction::PassHandbookTask(
                        engine_core::HandbookTask::Stone(task),
                    )))
            }
            Click::Lookup(item) => self.open_pack_lookup(item, hud::lookup::Tab::Obtain),
            Click::Back => self.handbook.detail = false,
            Click::Close => self.close_handbook(),
            Click::Pan | Click::None => return,
        }
        self.button_sound();
    }

    fn sync_text_ime(&mut self) {
        let Some(loaded) = &self.window else { return };
        let size = loaded.renderer.size();
        let rect = self
            .map_view
            .as_ref()
            .and_then(|view| view.editor.as_ref())
            .map(|editor| hud::MapLayout::new(size).editor_field(editor.focus))
            .or_else(|| {
                if self.inventory.is_some_and(hud::has_catalog) {
                    self.catalog
                        .editable_rect(hud::catalog_placement(size), self.can_grant_catalog())
                } else {
                    None
                }
            });
        if self.text_ime != rect.is_some() {
            self.text_ime = rect.is_some();
            loaded.window.set_ime_allowed(self.text_ime);
        }
        if let Some([x, y, w, h]) = rect {
            loaded.window.set_ime_cursor_area(
                PhysicalPosition::new(x.round() as i32, y.round() as i32),
                PhysicalSize::new(w.round() as u32, h.round() as u32),
            );
        }
    }

    fn aimed_lookup(&self) -> Option<hud::lookup::Topic> {
        use engine_core::content::*;
        use engine_core::guide::CampStation;
        if self.game.target_wooden_cart().is_some() {
            return Some(Item::WoodenCart.into());
        }
        let hit = self.game.aim()?;
        let state = self.game.world().block(hit.block)?;
        if is_stone_stove(state) {
            return Some(Item::StoneStove.into());
        }
        if engine_core::kitchen::is_kitchen(state) {
            return Some(Item::KitchenTable.into());
        }
        let camp = match state {
            CAMPFIRE_POT..=CAMPFIRE_POT_TWO_LIT => Some(CampStation::Pot),
            CAMPFIRE_RACK | CAMPFIRE_RACK_LIT => Some(CampStation::Rack),
            state if is_campfire(state) => Some(CampStation::Fire),
            _ => None,
        };
        if let Some(camp) = camp {
            return Some(hud::lookup::Topic::Camp(camp));
        }
        let item = match oriented_farm_model(state).unwrap_or(state) {
            state if kiln_core(state).is_some() => Item::KilnCore,
            state if large_kiln_core(state).is_some() => Item::LargeKilnCore,
            state if engine_core::oven::facing(state).is_some() => Item::BrickOven,
            state if is_brick_mold(state) => Item::BrickMold,
            state if brick_dryer_core(state).is_some() => Item::BrickDryerCore,
            state if brick_charcoal_pit(state).is_some() => Item::BrickCharcoalPit,
            state if engine_core::content::WoodSpecies::from_lumber_block(state).is_some() => {
                Item::Lumber
            }
            NATIVE_COPPER_ORE => Item::NativeCopper,
            LIMESTONE => Item::Limestone,
            COAL_ORE => Item::Coal,
            CRAFTING_TABLE => Item::CraftingTable,
            state if let Some(shelter) = engine_core::shelter::item_for(state) => shelter,
            state if engine_core::lamp::is_lamp(state) => Item::ClayOilLamp,
            GRAIN_CABINET => Item::GrainCabinet,
            state if is_large_grain_jar(state) => Item::LargeGrainJar,
            state if engine_core::large_kiln::bellows_facing(state).is_some() => {
                Item::WoodenBellows
            }
            WET_GRAIN_JAR => Item::WetLargeGrainJar,
            DRY_GRAIN_JAR => Item::DryLargeGrainJar,
            ADVANCED_WORKBENCH => Item::AdvancedWorkbench,
            state if engine_core::farmstead::is_waterwheel(state) => Item::WoodenWaterwheel,
            state if let Some(part) = engine_core::farmstead::transmission::part_item(state) => {
                part
            }
            state if engine_core::content::is_water_mill(state) => Item::WaterMill,
            state if engine_core::content::is_water_thresher(state) => Item::WaterThresher,
            state if engine_core::content::is_seed_winnower(state) => Item::SeedWinnower,
            state if engine_core::farmstead::breeding::is_part(state) => Item::BreedingTable,
            engine_core::content::WOODEN_LOOM => Item::WoodenLoom,
            engine_core::content::WOODEN_PRESS | engine_core::content::WOODEN_PRESS_FILTERED => {
                Item::WoodenPress
            }
            state if engine_core::farmstead::timber::is_part(state) => Item::WoodTimberMachine,
            WOODEN_WATER_TANK => Item::WoodenWaterTank,
            WOODEN_FLUME => Item::WoodenFlume,
            WOODEN_WATER_PIPE => Item::WoodenWaterPipe,
            WIDE_WATER_PIPE => Item::WideWoodenWaterPipe,
            WOODEN_WATER_JUNCTION => Item::WoodenWaterJunction,
            engine_core::content::DAM_OUTLET => Item::DamOutlet,
            engine_core::content::WOODEN_WATER_MERGER => Item::WoodenWaterMerger,
            WOODEN_DAM_GATE => Item::WoodenDamGate,
            engine_core::content::ROUGH_MASONRY => Item::RoughMasonry,
            COMPOST_BIN => Item::CompostBin,
            WATER_MIXER => Item::WaterMixer,
            state if engine_core::farmstead::mixing::is_vat(state) => Item::FertilizerVat,
            FIELD_HEATER | FIELD_HEATER_LIT => Item::FieldHeater,
            WOODEN_WATER_VALVE => Item::WoodenWaterValve,
            WOODEN_SPRINKLER => Item::WoodenSprinkler,
            IRRIGATION_BRICK => Item::IrrigationBrick,
            FURNACE => Item::Furnace,
            state if let Some(pile) = engine_core::brickwork::BrickPile::decode(state) => {
                if pile.wet > 0 {
                    Item::WetBrick
                } else {
                    Item::DryBrick
                }
            }
            state if is_cutting_board(state) => Item::CuttingBoard,
            state if engine_core::content::is_butcher_rack(state) => Item::ButcherRack,
            state if let Some(item) = trough_item(state) => item,
            state if is_chicken_nest(state) => Item::ChickenNest,
            DRYING_RACK => Item::DryingRack,
            state if is_manure_tray(state) => Item::ManureTray,
            TANNING_VAT => Item::TanningVat,
            state if engine_core::cellar::is_shelf(state) => Item::CellarShelf,
            state if let Some(item) = engine_core::content::carcass_item(state) => item,
            engine_core::content::SIEVE_FRAME | engine_core::content::SIEVE => Item::SieveFrame,
            CHARCOAL_LOGS | CHARCOAL_LIT | CHARCOAL_COVER | CHARCOAL_EXPOSED => Item::Charcoal,
            _ if self.game.is_stone_age() => hud::probe_item(state)?,
            _ => return None,
        };
        Some(item.into())
    }

    fn open_pack_lookup(&mut self, item: impl Into<hud::lookup::Topic>, tab: hud::lookup::Tab) {
        let topic = item.into();
        if topic.is_retired() {
            return;
        }
        let was_handbook = std::mem::take(&mut self.handbook.open);
        self.open_inventory(CraftingStation::Player);
        if was_handbook {
            self.lookup.return_to_parent = true;
            self.lookup_return = Some(LookupReturn::Handbook);
        }
        self.lookup.sync(&self.game);
        self.lookup.open(topic, tab);
    }

    fn open_research_lookup(
        &mut self,
        desk: engine_core::BlockPosition,
        unlock: engine_core::research::Unlock,
    ) {
        self.lookup.sync(&self.game);
        if self.lookup.open_research_result(unlock) {
            self.inventory = Some(CraftingStation::Player);
            self.lookup.return_to_parent = true;
            self.lookup_return = Some(LookupReturn::Research(desk));
            self.sync_text_ime();
            self.button_sound();
        }
    }

    fn open_farming_lookup(&mut self, tab: hud::lookup::Tab) -> bool {
        self.lookup.sync(&self.game);
        let hovered = self
            .cursor
            .zip(self.window.as_ref())
            .and_then(|(cursor, window)| {
                self.handbook
                    .farming
                    .cursor_item(window.renderer.size(), cursor)
            });
        let target = if let Some(item) = hovered {
            self.lookup.has_entries(item, tab).then_some(item)
        } else {
            self.handbook.farming.guide_target(&self.lookup, tab)
        };
        let Some(item) = target else {
            return false;
        };
        self.open_pack_lookup(item, tab);
        true
    }

    fn open_catalog_lookup(&mut self) {
        if let Some(item) = self.catalog.pending_lookup.take() {
            self.lookup.sync(&self.game);
            self.lookup.open(item, hud::lookup::Tab::Obtain);
        }
    }

    fn pointed_lookup_topic(&self, station: CraftingStation) -> Option<hud::lookup::Topic> {
        let (cursor, window) = self.cursor.zip(self.window.as_ref())?;
        let size = window.renderer.size();
        if let Some(item) = self
            .lookup
            .topic_at(hud::catalog_placement(size), station, cursor)
        {
            return Some(item);
        }
        if hud::has_catalog(station)
            && let Some(item) = self.catalog.item_at(
                hud::catalog_placement(size),
                self.can_grant_catalog(),
                cursor,
            )
        {
            return Some(item.into());
        }
        let mode = self.game.survival()?;
        let crafting = mode.crafting();
        let job = mode.craft_order(station);
        let item = match (self.hovered_slot(station)?, station) {
            (InventorySlot::Bag(slot), _) => mode.inventory().slots()[slot],
            (InventorySlot::Grid(slot), _) => {
                job.map_or_else(|| crafting.grid()[slot], |job| job.grid()[slot])
            }
            (InventorySlot::Result, _) => {
                job.map_or_else(|| crafting.result(station), |job| job.output)
            }
            (InventorySlot::Equipment(slot), _) => crafting.equipment()[slot],
            (InventorySlot::Offhand, _) => crafting.offhand(),
            (InventorySlot::Backpack, _) => crafting.backpack(),
            (slot @ InventorySlot::Container(_), station) => mode.pack_stack_at(station, slot),
        };
        item.map(|stack| stack.item.into())
    }

    fn lookup_key(&mut self, key: KeyCode) -> bool {
        if system_modifier(self.modifiers) || self.station_help || self.handbook.open {
            return false;
        }
        let Some(station) = self.inventory else {
            if !self.handbook.open
                && self.game.survival().is_some()
                && let Some(tab) = lookup_tab(key)
                && let Some(topic) = self.aimed_lookup()
            {
                self.open_pack_lookup(topic, tab);
                return true;
            }
            return false;
        };
        match key {
            KeyCode::Escape if self.lookup_return.is_some() => self.close_inventory(),
            KeyCode::Escape if self.lookup.is_open() => self.lookup.close(),
            KeyCode::Backspace if self.lookup.is_open() => {
                self.lookup.activate(hud::lookup::Action::Back, false);
                if self.lookup.back_to_parent {
                    self.close_inventory();
                }
            }
            KeyCode::KeyR | KeyCode::KeyU => {
                if let Some(item) = self.pointed_lookup_topic(station) {
                    self.lookup.sync(&self.game);
                    self.lookup
                        .open(item, lookup_tab(key).expect("lookup shortcut"));
                }
            }
            _ => return false,
        }
        true
    }

    fn open_quick_backpack(&mut self) {
        let Some(mode) = self.game.survival().filter(|mode| mode.is_alive()) else {
            return;
        };
        match self.inventory {
            None | Some(CraftingStation::Player) if mode.crafting().backpack().is_some() => {
                if mode.crafting().cursor().is_none() {
                    self.pack_press = None;
                    self.input
                        .push(Action::Survival(SurvivalAction::OpenCottonBackpack(
                            InventorySlot::Backpack,
                        )));
                }
            }
            None => self.open_inventory(CraftingStation::Player),
            Some(CraftingStation::Player | CraftingStation::CottonBackpack(_)) => {
                self.close_inventory()
            }
            _ => (),
        }
    }

    fn open_inventory(&mut self, station: CraftingStation) {
        self.return_to_capture = self.input.captured;
        self.set_capture(false);
        self.inventory = Some(station);
        self.research_navigation = Default::default();
        self.lookup_return = None;
        self.last_pack_click = None;
        self.station_help = false;
        self.lookup.close();
        self.lookup.return_to_parent = false;
        let worksite = match station {
            CraftingStation::Table(_) => Some(Item::CraftingTable),
            CraftingStation::AdvancedTable(_) => Some(Item::AdvancedWorkbench),
            CraftingStation::WaterMill(_) => Some(Item::WaterMill),
            CraftingStation::WaterThresher(_) => Some(Item::WaterThresher),
            CraftingStation::SeedWinnower(_) => Some(Item::SeedWinnower),
            CraftingStation::BreedingTable(_) => Some(Item::BreedingTable),
            CraftingStation::Loom(_) => Some(Item::WoodenLoom),
            CraftingStation::WoodenPress(_, _) => Some(Item::WoodenPress),
            CraftingStation::TimberMachine(_) => Some(Item::WoodTimberMachine),
            CraftingStation::Kitchen(_) => Some(Item::KitchenTable),
            _ => None,
        };
        if let Some(item) = worksite.filter(|_| self.active_research_desk().is_none()) {
            self.lookup.sync(&self.game);
            self.lookup.open_worksite(item);
        }
        self.sync_text_ime();
    }

    fn close_inventory(&mut self) {
        self.station_help = false;
        let action = match self.inventory.take() {
            Some(station) if station.storage_position().is_some() => {
                SurvivalAction::CloseChest(station.storage_position().unwrap())
            }
            _ => SurvivalAction::CloseInventory,
        };
        self.pack_press = None;
        self.last_pack_click = None;
        self.catalog.close();
        self.lookup.close();
        self.lookup.return_to_parent = false;
        self.input.push(Action::Survival(action));
        match self.lookup_return.take() {
            Some(LookupReturn::Handbook) => self.handbook.open = true,
            Some(LookupReturn::Research(desk))
                if engine_core::farmstead::breeding::controller_at(self.game.world(), desk)
                    == Some(desk) =>
            {
                self.inventory = Some(CraftingStation::BreedingTable(desk));
            }
            _ => {
                if std::mem::take(&mut self.return_to_capture) {
                    self.set_capture(true);
                }
            }
        }
        self.sync_text_ime();
    }

    fn held_stacks(&self) -> [Option<Stack>; 2] {
        self.game.survival().map_or([None; 2], |mode| {
            [
                mode.inventory().slots()[self.material],
                mode.crafting().offhand(),
            ]
        })
    }

    fn held_items(&self) -> [Option<Item>; 2] {
        self.held_stacks().map(|stack| stack.map(|s| s.item))
    }

    fn queue_held(&mut self, hand: Hand, kind: HeldUse) {
        let item = self.held_items()[hand as usize];
        let target = self.game.aim();
        if kind == HeldUse::Interact && matches!(item, Some(Item::Igniter | Item::FireDrill)) {
            if item == Some(Item::FireDrill) && target.is_some()
                || target
                    .and_then(|hit| hit.block.checked_offset(hit.face))
                    .is_some_and(|position| engine_core::can_ignite(self.game.world(), position))
            {
                self.animation.play(hand, Gesture::Swing, Instant::now());
            }
        } else if kind == HeldUse::DiscardWater
            || (target.is_some()
                && (kind != HeldUse::Place
                    || item == Some(Item::MasonryBundle)
                    || item.and_then(Item::block).is_some()
                    || (item == Some(Item::Stick) && self.game.is_stone_age())))
            || (kind == HeldUse::Interact
                && item.is_some_and(|item| {
                    matches!(item, Item::Cup | Item::GlassCup | Item::WoodenBucket)
                        || item.is_waterskin()
                })
                && self.game.water_target().is_some())
        {
            self.animation.play(hand, Gesture::Use, Instant::now());
        }
        self.input
            .push(Action::Survival(held_action(hand, self.material, kind)));
    }

    fn begin_consuming(&mut self, hand: Hand, held_button: bool) {
        let Some(stack) = self.held_stacks()[hand as usize]
            .filter(|stack| stack.item.is_food() || stack.is_drink())
        else {
            self.set_message("Select food");
            return;
        };
        if !self
            .game
            .survival()
            .is_some_and(|mode| mode.can_consume_stack(stack))
        {
            self.set_message("Food or water meter is full");
            return;
        }
        if self.consuming.is_none() {
            self.input.mine_held = false;
            self.input.mine_tapped = false;
            self.mining = None;
            let drinking = stack.is_sipped();
            let gesture = if drinking {
                Gesture::Drink
            } else {
                Gesture::Eat
            };
            self.animation.play(hand, gesture, Instant::now());
            self.consuming = Some(Consuming {
                hand,
                slot: self.material,
                item: stack.item,
                drinking,
                through: self.game.tick() + Gesture::CONSUME_TICKS,
                held_button,
            });
        }
    }

    fn cancel_consuming(&mut self) {
        if let Some(consuming) = self.consuming.take() {
            self.animation.cancel(consuming.hand, Instant::now());
        }
    }

    fn use_held(&mut self) {
        if self.rest_menu
            || self
                .game
                .survival()
                .is_some_and(|mode| mode.sleep_session().is_some())
        {
            return;
        }
        if self.consuming.is_some() {
            return;
        }
        let [main, off] = self.held_items();
        let aim = self.game.aim();
        let target = aim.and_then(|hit| {
            self.game
                .world()
                .block(hit.block)
                .map(|state| (hit.block, state))
        });
        let sneaking = self.input.held(self.video.controls, Control::Sneak);
        if sneaking
            && let Some((hit, _)) = target
            && let Some((at, item)) = self
                .game
                .survival()
                .and_then(|p| p.kitchen_tool_at(self.game.world(), hit))
        {
            self.input
                .push(Action::Survival(SurvivalAction::TakeKitchenTool {
                    at,
                    item,
                }));
            return;
        }
        let research_enabled = self
            .game
            .survival()
            .is_some_and(|mode| mode.research_enabled());
        if !sneaking
            && main.is_none()
            && off.is_none_or(|it| {
                it.block().is_none()
                    && !matches!(
                        it,
                        Item::WoodenBucket | Item::MasonryBundle | Item::PaperAndPen
                    )
            })
            && let Some((at, b)) = target
            && hud::water::accepts(b)
        {
            self.water_panel = Some(hud::water::Panel::new(at));
            self.set_capture(false);
            return;
        }
        if research_enabled
            && !sneaking
            && let Some(desk) = target.and_then(|(at, _)| {
                engine_core::farmstead::breeding::controller_at(self.game.world(), at)
            })
        {
            self.open_inventory(CraftingStation::BreedingTable(desk));
            return;
        }
        if let Some(preview) = self.game.research_observation(self.material) {
            if !preview.recorded {
                let hand = if preview.offhand {
                    Hand::Off
                } else {
                    Hand::Main
                };
                self.animation.play(hand, Gesture::Use, Instant::now());
                self.input
                    .push(Action::Survival(SurvivalAction::RecordResearch {
                        main_slot: self.material,
                    }));
            }
            return;
        }
        if !sneaking
            && self.game.target_hanging_apple().is_some()
            && main != Some(Item::PaperAndPen)
        {
            self.queue_held(Hand::Main, HeldUse::Interact);
            return;
        }
        if sneaking
            && (main == Some(Item::CookingRack) || (main.is_none() && off.is_none()))
            && let Some((_, state)) = target
            && engine_core::content::is_campfire(state)
        {
            self.input
                .push(Action::Survival(SurvivalAction::CampfireShortcut(
                    self.material,
                )));
            return;
        }
        if main.is_none()
            && off.is_none()
            && let Some(id) = self.game.target_wooden_cart()
        {
            self.input
                .push(Action::Survival(SurvivalAction::UseWoodenCart {
                    id,
                    hitch: sneaking,
                }));
            return;
        }
        let portable = match main {
            Some(Item::SeedBag) => Some(SurvivalAction::OpenSeedBag(self.material)),
            Some(Item::MealBox) => Some(SurvivalAction::OpenMealBox(self.material)),
            Some(Item::GrainSack) => Some(SurvivalAction::OpenGrainSack(self.material)),
            Some(Item::CottonBackpack) => Some(SurvivalAction::OpenCottonBackpack(
                InventorySlot::Bag(self.material),
            )),
            _ => None,
        };
        if let Some(open) = portable {
            self.input.push(Action::Survival(open));
            return;
        }
        if let Some(animal) = self.game.target_animal_for_use(self.material) {
            if matches!(main, Some(Item::StoneFishingSpear | Item::ButcherKnife))
                || (animal.kind == engine_core::AnimalKind::Sheep
                    && matches!(main, Some(Item::StoneKnife)))
            {
                self.animation.swing_if_ready(Instant::now());
            }
            self.input.push(Action::Survival(SurvivalAction::UseAnimal {
                id: animal.id,
                slot: self.material,
            }));
            return;
        }
        if !sneaking
            && target.is_some_and(|(_, state)| engine_core::content::straw_bed(state).is_some())
        {
            self.rest_menu = true;
            self.rest_capture = Some(self.input.captured);
            self.set_capture(false);
            return;
        }
        if !sneaking && target.is_some_and(|(_, state)| engine_core::kitchen::is_kitchen(state)) {
            match aim.and_then(|hit| engine_core::kitchen::Kitchen::station(self.game.world(), hit))
            {
                Some(CraftingStation::Kitchen(at)) => self.open_chef(at, None),
                Some(CraftingStation::KitchenDrawer(at)) => {
                    self.input
                        .push(Action::Survival(SurvivalAction::OpenChest(at)));
                }
                _ => {}
            }
            return;
        }
        if target.is_some_and(|(_, state)| {
            engine_core::kitchen::Fixture::decode(state)
                .is_some_and(|(kind, _)| kind == engine_core::kitchen::Fixture::DiningTable)
        }) && !sneaking
        {
            let at = target.unwrap().0;
            if main.is_some_and(engine_core::kitchen::table_food) {
                self.queue_held(Hand::Main, HeldUse::Interact);
            } else if main.is_none() && off.is_some_and(engine_core::kitchen::table_food) {
                self.queue_held(Hand::Off, HeldUse::Interact);
            } else {
                self.open_chef(at, Some(at));
                if let Some(panel) = self.chef.as_mut() {
                    panel.dining = true;
                    panel.drawer_page = usize::from(
                        self.game
                            .survival()
                            .is_some_and(|mode| mode.table_food_at(at).is_some()),
                    );
                }
            }
            return;
        }
        if target.is_some_and(|(_, state)| {
            engine_core::kitchen::Fixture::decode(state).is_some_and(|(fixture, _)| {
                matches!(
                    fixture,
                    engine_core::kitchen::Fixture::Grill | engine_core::kitchen::Fixture::Stew
                )
            })
        }) {
            if let Some(hand) = [main, off]
                .into_iter()
                .zip([Hand::Main, Hand::Off])
                .find_map(|(item, hand)| {
                    item.and_then(engine_core::kitchen::GrillMount::from_item)
                        .map(|_| hand)
                })
            {
                self.queue_held(hand, HeldUse::Interact);
                return;
            }
        }
        if let Some((_, state)) = target
            && aim.is_some_and(|hit| hit.face == [0, 1, 0])
            && main
                .and_then(Item::block)
                .and_then(engine_core::kitchen::Fixture::decode)
                .is_some_and(|(f, _)| f.can_rest_on(state))
        {
            self.queue_held(Hand::Main, HeldUse::Place);
            return;
        }
        if !sneaking
            && let Some((at, state)) = target
            && let Some((kind, facing)) = engine_core::kitchen::Fixture::decode(state)
            && kind.has_storage()
            && aim.is_some_and(|hit| hit.face == facing.front())
        {
            self.input
                .push(Action::Survival(SurvivalAction::OpenChest(at)));
            return;
        }
        if !sneaking
            && let Some((at, state)) = target
            && let Some((fixture, _)) = engine_core::kitchen::Fixture::decode(state)
            && (fixture.cooks() || fixture == engine_core::kitchen::Fixture::Steamer)
        {
            let address = if fixture == engine_core::kitchen::Fixture::Steamer {
                at.checked_offset([0, -1, 0]).unwrap_or(at)
            } else {
                at
            };
            if let Some(owner) = self
                .game
                .survival()
                .and_then(|p| p.kitchen_owner(self.game.world(), address))
            {
                self.open_chef(owner, Some(address));
            }
            return;
        }
        if !sneaking
            && main.is_none()
            && off.is_none()
            && target.is_some_and(|(_, state)| state == engine_core::content::YOUNG_BEAN)
        {
            self.queue_held(Hand::Main, HeldUse::Interact);
            return;
        }
        if !sneaking && off == Some(Item::KitchenCookbook) && (main.is_none() || target.is_none()) {
            let at = BlockPosition(self.game.player().feet.map(|value| value.floor() as i32));
            self.open_chef(at, None);
            self.chef.as_mut().unwrap().book = true;
            return;
        }
        let stone_age = self.game.is_stone_age();
        if !sneaking
            && let Some((at, engine_core::content::WOOD_FENCE)) = target
            && self
                .game
                .survival()
                .is_some_and(|mode| mode.can_use_lead_post(at, self.game.tick()))
        {
            self.queue_held(Hand::Main, HeldUse::Interact);
            return;
        }
        if !sneaking
            && main.is_none()
            && target.is_some_and(|(_, state)| {
                engine_core::content::placed_cup_item(state).is_some()
                    || engine_core::brickwork::BrickPile::decode(state).is_some()
            })
        {
            self.queue_held(Hand::Main, HeldUse::Interact);
            return;
        }
        if !sneaking
            && target.is_some_and(|(_, state)| {
                engine_core::content::is_campfire(state)
                    || engine_core::oven::facing(state).is_some()
                    || engine_core::content::is_cutting_board(state)
                    || engine_core::content::carcass_item(state).is_some()
                    || engine_core::content::is_butcher_rack(state)
                    || engine_core::content::livestock_fixture(state).is_some()
                    || engine_core::content::is_chicken_nest(state)
                    || matches!(
                        state,
                        engine_core::content::SIEVE_FRAME
                            | engine_core::content::SIEVE
                            | engine_core::content::DRYING_RACK
                            | engine_core::content::TANNING_VAT
                    )
                    || engine_core::fence::Gate::at(state).is_some()
                    || engine_core::content::is_charcoal_pit(state)
                    || engine_core::content::is_brick_mold(state)
                    || engine_core::content::brick_dryer_core(state).is_some()
            })
        {
            let hand = if main.is_none() && off.is_some() {
                Hand::Off
            } else {
                Hand::Main
            };
            self.queue_held(hand, HeldUse::Interact);
            return;
        }
        if !sneaking
            && let Some(hit) = aim
            && let Some(mode) = self.game.survival()
        {
            let hand = if main.is_some() {
                Hand::Main
            } else {
                Hand::Off
            };
            if [main, off][hand as usize]
                .is_some_and(|item| mode.can_start_charcoal(hit, item, self.game.world()))
            {
                self.queue_held(hand, HeldUse::Interact);
                return;
            }
        }
        if let Some(kiln) =
            aim.and_then(|hit| self.game.survival()?.kiln_position(hit, self.game.world()))
        {
            if let Some(hand) = kiln_hand(main, off, sneaking) {
                self.queue_held(hand, HeldUse::Interact);
                return;
            }
            if !sneaking {
                self.open_inventory(CraftingStation::Kiln(kiln));
                return;
            }
        }
        let block = target.map(|(_, state)| state);
        if block.is_some_and(engine_core::shelter::is_part) && main.is_none() && off.is_none() {
            self.queue_held(Hand::Main, HeldUse::Interact);
            return;
        }
        if stone_age
            && block
                .is_some_and(|state| is_farmland(state) || engine_core::is_cultivated_crop(state))
            && !sneaking
        {
            let hand = match (main, off) {
                (Some(Item::WaterCup), _) => Some(Hand::Main),
                (None, Some(Item::WaterCup)) => Some(Hand::Off),
                _ => None,
            };
            if let Some(hand) = hand {
                self.queue_held(hand, HeldUse::Interact);
                return;
            }
        }
        if stone_age
            && main == Some(Item::StoneScythe)
            && (sneaking || block.is_some_and(engine_core::is_cultivated_crop))
        {
            self.queue_held(Hand::Main, HeldUse::Interact);
            return;
        }
        if stone_age
            && !research_enabled
            && !sneaking
            && let Some((at, state)) = target
            && engine_core::farmstead::breeding::is_part(state)
        {
            match (main, off) {
                (Some(Item::PaperAndPen), _) => self.queue_held(Hand::Main, HeldUse::Interact),
                (None, Some(Item::PaperAndPen)) => self.queue_held(Hand::Off, HeldUse::Interact),
                _ => {
                    if let Some(controller) =
                        engine_core::farmstead::breeding::controller_at(self.game.world(), at)
                    {
                        self.open_inventory(CraftingStation::BreedingTable(controller));
                    }
                }
            }
            return;
        }
        if stone_age
            && let Some(filtered) = block.and_then(engine_core::content::wooden_press_filter)
        {
            let hand = match (main, off) {
                (None, _) if filtered && sneaking => Some(Hand::Main),
                (Some(Item::FilterCloth), _) => Some(Hand::Main),
                (None, Some(Item::FilterCloth)) => Some(Hand::Off),
                _ => None,
            };
            if let Some(hand) = hand {
                self.queue_held(hand, HeldUse::Interact);
                return;
            }
        }
        let usable = self.held_stacks().map(|stack| {
            let stack = stack?;
            let item = stack.item;
            ((sneaking && item.placed_cup().is_some())
                || (!item.is_food() && item.water_capacity().is_none())
                || self
                    .game
                    .survival()
                    .is_some_and(|mode| mode.can_consume_stack(stack)))
            .then_some(item)
        });
        let (hand, kind) = choose_use(block, sneaking, true, usable);
        if kind == HeldUse::Interact && (!sneaking || (main.is_none() && off.is_none())) {
            if let Some(station) = target.and_then(|(at, state)| {
                if engine_core::farmstead::timber::is_part(state) {
                    return engine_core::farmstead::timber::controller_at(self.game.world(), at)
                        .map(CraftingStation::TimberMachine);
                }
                CraftingStation::bench(at, state)
            }) {
                self.open_inventory(station);
                return;
            }
            match target {
                Some((at, state)) if CraftingStation::storage(at, state).is_some() => {
                    self.input
                        .push(Action::Survival(SurvivalAction::OpenChest(at)));
                    return;
                }
                Some((at, FURNACE | MODULE_SMELTER)) => {
                    self.open_inventory(CraftingStation::Furnace(at));
                    return;
                }
                _ => {}
            }
        }
        if sneaking
            && kind == HeldUse::Place
            && [main, off][hand as usize].is_some_and(|item| item.placed_cup().is_some())
        {
            self.queue_held(hand, HeldUse::Place);
            return;
        }
        if let Some(water_hand) = [Hand::Main, Hand::Off]
            .into_iter()
            .zip([main, off])
            .find_map(|(hand, item)| {
                (matches!(item, Some(Item::Cup | Item::GlassCup))
                    || (stone_age
                        && item
                            .is_some_and(|item| item == Item::WoodenBucket || item.is_waterskin())))
                .then_some(hand)
            })
            && !(kind == HeldUse::Place
                && hand == Hand::Main
                && main.is_some_and(|item| item.block().is_some()))
            && self.game.water_target().is_some()
        {
            self.queue_held(water_hand, HeldUse::Interact);
            return;
        }
        let is_cup = |item| {
            matches!(
                item,
                Some(
                    Item::Cup
                        | Item::GlassCup
                        | Item::GlassRawWater
                        | Item::GlassBoiledWater
                        | Item::WaterCup
                        | Item::BoiledWaterCup
                )
            )
        };
        if stone_age
            && !sneaking
            && ((main.is_some_and(|item| item.water_capacity().is_some()) && is_cup(off))
                || (off.is_some_and(|item| item.water_capacity().is_some()) && is_cup(main)))
        {
            self.animation
                .play(Hand::Main, Gesture::Use, Instant::now());
            self.input
                .push(Action::Survival(SurvivalAction::UseCarriedJar(
                    self.material,
                )));
            return;
        }
        if stone_age && main.is_none() && off.is_none() && self.game.water_target().is_some() {
            self.queue_held(Hand::Main, HeldUse::Interact);
            return;
        }
        if stone_age && kind == HeldUse::Place && target.is_some() {
            if main == Some(Item::Stick) || (main.is_none() && off == Some(Item::Stick)) {
                self.queue_held(
                    if main.is_some() {
                        Hand::Main
                    } else {
                        Hand::Off
                    },
                    HeldUse::Place,
                );
                return;
            }
        }
        if kind == HeldUse::Eat {
            self.begin_consuming(hand, true);
        } else if kind != HeldUse::Place
            || ![main, off][hand as usize].is_some_and(|item| item.placed_cup().is_some())
        {
            self.queue_held(hand, kind);
        }
    }

    fn sync_furnace_materials(&mut self) {
        self.mesh.set_lit_furnaces(
            self.game
                .survival()
                .into_iter()
                .flat_map(|mode| mode.lit_furnaces())
                .collect(),
        );
    }

    fn reload_materials(&mut self, source: Option<&[u8]>) -> Result<&'static str, String> {
        let Some(loaded) = &mut self.window else {
            return Err("No active renderer".into());
        };
        let result = match (source, &self.resource_pack) {
            (Some(_), Some(_)) => {
                Err("Palette overrides require the native materials session".into())
            }
            (None, Some(pack)) => pack
                .load()
                .map(|materials| loaded.renderer.apply_pack(materials)),
            (Some(source), None) => loaded.renderer.reload_material_json(source),
            (None, None) => PackSource::load_default().map(|pack| loaded.renderer.apply_pack(pack)),
        };
        match result {
            Ok(()) => {
                self.mesh.refresh_resources();
                self.set_message(format!("Materials reloaded @ tick {}", self.game.tick()));
                Ok("Materials reloaded")
            }
            Err(error) => {
                self.set_message(format!("Material reload failed: {error}"));
                eprintln!("{}", self.message);
                Err(self.message.clone())
            }
        }
    }

    fn load_module_manifest(&mut self) {
        let path = self.module_manifest.as_ref().expect("lab mode is active");
        let result = std::fs::read(path)
            .map_err(|error| error.to_string())
            .and_then(|contents| {
                serde_json::from_slice(&contents).map_err(|error| error.to_string())
            });
        match result {
            Ok(definition) => self
                .input
                .push(Action::Survival(SurvivalAction::SetSmelterModule(Some(
                    definition,
                )))),
            Err(error) => {
                let message = format!("Module file error: {error}");
                eprintln!("{}: {message}", path.display());
                self.set_message(message);
            }
        }
    }

    fn set_capture(&mut self, captured: bool) {
        if !captured {
            self.input.use_held = false;
            self.cancel_consuming();
        }
        if let Some(loaded) = &self.window {
            let window = &loaded.window;
            self.input.captured = if captured {
                window
                    .set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
                    .is_ok()
            } else {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                self.input.keys.clear();
                self.input.look = [0.0; 2];
                self.input.sprint = false;
                self.input.forward_at = None;
                self.input.mine_held = false;
                self.input.mine_tapped = false;
                self.mining = None;
                false
            };
            window.set_cursor_visible(!self.input.captured);
        }
    }

    fn apply_profile_event(&mut self, event: profile::ClientEvent) {
        let start = Instant::now();
        let tick = self.game.tick();
        let stamp = self.profile.as_ref().expect("active replay").stamp(tick);
        let name = match event {
            profile::ClientEvent::Save => {
                self.save_requested = true;
                return;
            }
            profile::ClientEvent::ReloadMaterials => {
                if let Err(error) = self.reload_materials(None) {
                    self.failure = Some(error);
                    return;
                }
                "reload"
            }
            profile::ClientEvent::Inventory(open) => {
                if open {
                    self.open_inventory(CraftingStation::Player);
                } else {
                    self.close_inventory();
                }
                if open {
                    "inventory_open"
                } else {
                    "inventory_close"
                }
            }
        };
        if let Err(error) = self
            .profile
            .as_mut()
            .expect("active replay")
            .duration_event(name, stamp, start.elapsed().as_secs_f64() * 1e6)
        {
            self.failure = Some(error.to_string());
        }
    }

    fn save(&mut self) -> bool {
        let timing = self
            .profile
            .as_ref()
            .map(|profile| (Instant::now(), profile.stamp(self.game.tick())));
        let result = self.store.save_with_map_markers(
            &self.game,
            self.map.dirty_tiles(),
            self.map.marker_update(),
        );
        if let Some((start, stamp)) = timing
            && let Some(profile) = &mut self.profile
        {
            let event = if result.is_ok() {
                "save"
            } else {
                "save_failed"
            };
            if let Err(error) =
                profile.duration_event(event, stamp, start.elapsed().as_secs_f64() * 1e6)
            {
                self.failure = Some(error.to_string());
                return false;
            }
        }
        match result {
            Ok(revision) => {
                self.map.mark_saved();
                self.set_message(format!("saved #{revision} at tick {}", self.game.tick()));
                println!("{}", self.message);
                true
            }
            Err(error) => {
                self.set_message(format!("save failed: {error}"));
                eprintln!("{}", self.message);
                false
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let timer = Timer::start(self.entry_benchmark.is_some());
        let fullscreen = self.video.fullscreen
            && self.profile.is_none()
            && self.entry_benchmark.is_none()
            && self.capture.is_none()
            && self.smoke.is_none();
        match WindowState::open(
            event_loop,
            self.title(),
            self.vsync,
            self.profile_window,
            fullscreen,
        ) {
            Ok(loaded) => {
                self.attach(loaded);
                if let Some(bench) = &mut self.entry_benchmark {
                    bench.stage("renderer_open", timer);
                }
            }
            Err(error) => {
                self.failure = Some(error.to_string());
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(profile) = &mut self.profile {
            let signal = match &event {
                WindowEvent::Focused(focused) => Some(("focus", *focused)),
                WindowEvent::Occluded(occluded) => Some(("occluded", *occluded)),
                _ => None,
            };
            if let Some((name, state)) = signal
                && let Err(error) = profile.visibility(name, self.game.tick(), state)
            {
                self.failure = Some(error.to_string());
                event_loop.exit();
                return;
            }
        }
        if (self.profile.is_some() || self.entry_benchmark.is_some())
            && !matches!(
                event,
                WindowEvent::CloseRequested
                    | WindowEvent::Resized(_)
                    | WindowEvent::ScaleFactorChanged { .. }
                    | WindowEvent::RedrawRequested
            )
        {
            return;
        }
        let released_press = self.window.as_mut().and_then(|loaded| {
            loaded
                .buttons
                .handle(&event, self.cursor, self.modifiers.shift_key())
        });
        let released_at = released_press.map(|press| press.origin);
        match event {
            WindowEvent::CloseRequested => {
                self.finish_slider_drag();
                if self.capture.is_some()
                    || self.profile.is_some()
                    || self.entry_benchmark.is_some()
                {
                    event_loop.exit();
                    return;
                }
                if matches!(
                    self.inventory,
                    Some(
                        CraftingStation::Chest(_)
                            | CraftingStation::WoodenBox(_)
                            | CraftingStation::CeramicJar(_)
                            | CraftingStation::ChefStorage(_, _)
                            | CraftingStation::GrainCabinet(_)
                            | CraftingStation::LargeGrainJar(_)
                            | CraftingStation::WoodenCart(_)
                            | CraftingStation::Furnace(_)
                            | CraftingStation::SeedBag(_)
                            | CraftingStation::MealBox(_)
                            | CraftingStation::GrainSack(_)
                            | CraftingStation::CottonBackpack(_)
                    )
                ) && !self.paused
                {
                    self.close_inventory();
                }
                self.set_capture(false);
                self.close_requested = true;
                self.save_requested = true;
            }
            WindowEvent::Focused(false) => {
                if let Some(panel) = self.chef.as_mut() {
                    panel.cancel_pointer();
                }
                self.finish_slider_drag();
                self.handbook.release_drag();
                self.modifiers = ModifiersState::empty();
                self.pack_press = None;
                self.catalog.blur();
                self.sync_text_ime();
                if let Some(view) = &mut self.map_view {
                    view.dragging = false;
                }
                self.set_capture(false);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
                if self.modifiers.alt_key()
                    || self.modifiers.super_key()
                    || (self.modifiers.control_key() && !self.input.captured)
                {
                    self.input.keys.clear();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(slider) = self.slider_drag
                    && let Some(window) = &self.window
                    && let Some(step) =
                        hud::pause_slider_at(window.renderer.size(), slider, position, true)
                {
                    self.preview_slider(slider, step);
                }
                if self.handbook.open
                    && self.map_view.is_none()
                    && let Some(loaded) = &self.window
                {
                    self.handbook.drag_to(loaded.renderer.size(), position);
                }
                if let Some(view) = &mut self.map_view
                    && view.dragging
                    && let Some(previous) = self.cursor
                {
                    view.pan(
                        (position.x - previous.x) as f32,
                        (position.y - previous.y) as f32,
                    );
                }
                let previous = self.cursor.replace(position).unwrap_or(position);
                if let Some(station) = self.inventory {
                    if self
                        .pack_press
                        .as_ref()
                        .is_some_and(|press| press.quick && !press.right)
                    {
                        self.quick_drag_pack(station, previous, position);
                    } else if let Some(slot) = self.hovered_slot(station)
                        && let Some(press) = &mut self.pack_press
                    {
                        press.visit(slot, &self.game, station);
                    }
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if let Some(panel) = self.chef.as_mut() {
                    panel.cancel_pointer();
                }
                self.cursor = None;
                if let Some(view) = &mut self.map_view {
                    view.dragging = false;
                }
            }
            WindowEvent::Resized(_) => {
                if let Some(loaded) = &mut self.window {
                    loaded.window_resized();
                    loaded.window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                self.sync_window_layout(true);
                if let Some(loaded) = &self.window {
                    loaded.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                self.sync_window_layout(false);
                if let Err(error) = self.redraw(event_loop) {
                    self.failure = Some(error.to_string());
                    event_loop.exit();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return;
                };
                let control = self.video.controls.control(Button::Key(key));
                if event.state == ElementState::Released {
                    self.input.keys.remove(&key);
                    if control == Some(Control::Forward) {
                        self.input.sprint = false;
                    }
                    if let Some(control) = control.filter(|action| action.is_world_button()) {
                        self.world_button(control, event.state);
                    }
                    return;
                }
                if self.water_panel.is_some() {
                    if !event.repeat
                        && (key == KeyCode::Escape || control == Some(Control::Inventory))
                    {
                        self.water_panel = None;
                        self.set_capture(true);
                    }
                    return;
                }
                if let Some(panel) = self.chef {
                    if self.chef_search {
                        self.chef.as_mut().unwrap().recipe_page = 0;
                        match key {
                            KeyCode::Escape | KeyCode::Enter => self.chef_search = false,
                            KeyCode::Backspace => {
                                self.chef_filter.pop();
                            }
                            _ => {
                                if let Some(chars) = &event.text {
                                    self.chef_filter
                                        .extend(chars.chars().filter(|c| !c.is_control()).take(24));
                                }
                            }
                        }
                        return;
                    }
                    if !event.repeat {
                        if key == KeyCode::Escape || control == Some(Control::Inventory) {
                            self.close_chef();
                        } else {
                            let beat = match control {
                                Some(Control::ChefCut) => Some(engine_core::kitchen::Beat::Cut),
                                Some(Control::ChefTurn) => Some(engine_core::kitchen::Beat::Turn),
                                Some(Control::ChefBrush) => Some(engine_core::kitchen::Beat::Brush),
                                _ => None,
                            };
                            if let Some(beat) = beat
                                && let Some(action) = hud::chef::keyboard(panel, &self.game, beat)
                            {
                                self.send_chef_action(panel.anchor, action);
                            }
                        }
                    }
                    return;
                }
                if self.pause_menu.is_some() {
                    if !event.repeat && !self.modifiers.alt_key() && !self.modifiers.super_key() {
                        if key == KeyCode::Escape || !self.capture_binding(Button::Key(key)) {
                            self.pause_input(key);
                        }
                    }
                    return;
                }
                if self.map_view.is_some() {
                    if !event.repeat
                        || !matches!(
                            key,
                            KeyCode::Escape
                                | KeyCode::Tab
                                | KeyCode::Enter
                                | KeyCode::NumpadEnter
                                | KeyCode::KeyM
                                | KeyCode::KeyE
                        )
                    {
                        let close = self
                            .map_view
                            .as_ref()
                            .is_some_and(|view| view.editor.is_none())
                            && control == Some(Control::Map)
                            && !system_modifier(self.modifiers);
                        self.map_key(
                            if close { KeyCode::Escape } else { key },
                            event.text.as_deref(),
                        );
                    }
                    return;
                }
                if self.active_research_desk().is_none()
                    && self.inventory.is_some_and(hud::has_catalog)
                    && !matches!(key, KeyCode::F1 | KeyCode::F2 | KeyCode::F5 | KeyCode::F12)
                    && let Some(loaded) = &self.window
                {
                    if event.repeat
                        && matches!(
                            key,
                            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape | KeyCode::Tab
                        )
                    {
                        return;
                    }
                    let placement = hud::catalog_placement(loaded.renderer.size());
                    let authorized = self.can_grant_catalog();
                    if self.catalog.key(
                        placement,
                        authorized,
                        key,
                        event.text.as_deref(),
                        self.modifiers,
                    ) {
                        self.open_catalog_lookup();
                        self.sync_text_ime();
                        return;
                    }
                }
                let shortcut = if self.handbook.open
                    && (key == KeyCode::KeyB || control == Some(Control::Backpack))
                {
                    (key == KeyCode::KeyB).then_some(key)
                } else {
                    self.video.controls.shortcut(key)
                };
                if self.active_research_desk().is_none()
                    && shortcut.is_some_and(|key| self.lookup_key(key))
                {
                    return;
                }
                let sprint_control = self.input.captured
                    && !self.modifiers.alt_key()
                    && !self.modifiers.super_key()
                    && control.is_some_and(|action| action.is_movement());
                let stack_drop = self.modifiers.control_key()
                    && !self.modifiers.alt_key()
                    && !self.modifiers.super_key()
                    && control == Some(Control::Drop);
                if system_modifier(self.modifiers) && !sprint_control && !stack_drop {
                    return;
                }
                if self.input.captured {
                    self.input.keys.insert(key);
                }
                if event.repeat {
                    return;
                }
                if control == Some(Control::Forward) && self.input.captured {
                    let now = Instant::now();
                    self.input.sprint = self
                        .input
                        .forward_at
                        .is_some_and(|previous| now - previous < Duration::from_millis(320));
                    self.input.forward_at = Some(now);
                }
                if let Some(action) = control.filter(|action| action.is_world_button()) {
                    if self.inventory.is_none() && !self.handbook.open {
                        self.world_button(action, event.state);
                    }
                } else if control == Some(Control::Jump)
                    && self
                        .game
                        .survival()
                        .is_some_and(|mode| mode.sleep_session().is_some())
                {
                    self.press(KeyCode::Space);
                } else if let Some(key) = shortcut.filter(|&key| key != KeyCode::Space) {
                    self.press(key);
                }
            }
            WindowEvent::Ime(event) if self.map_view.is_some() => {
                if let Some(view) = &mut self.map_view {
                    view.ime(event);
                }
            }
            WindowEvent::Ime(event) if self.inventory.is_some_and(hud::has_catalog) => {
                self.catalog.ime(event);
            }
            WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. }
                if self.mesh.is_entering() => {}
            WindowEvent::MouseInput { state, button, .. } if self.pause_menu.is_some() => {
                if state == ElementState::Pressed && self.capture_binding(Button::Mouse(button)) {
                    if let Some(loaded) = &mut self.window {
                        loaded.buttons.reset();
                    }
                    return;
                }
                if button != MouseButton::Left {
                    return;
                }
                if state == ElementState::Released && self.slider_drag.is_some() {
                    self.finish_slider_drag();
                    return;
                }
                if let Some((cursor, loaded)) = self.cursor.zip(self.window.as_ref())
                    && let Some(mut menu) = self.pause_menu
                    && let Some(index) = hud::pause_hit(
                        loaded.renderer.size(),
                        menu,
                        self.pause_world_actions(),
                        cursor,
                    )
                {
                    if state == ElementState::Pressed
                        && let Some(slider) = pause::Slider::at(menu.page, index)
                        && let Some(step) =
                            hud::pause_slider_at(loaded.renderer.size(), slider, cursor, false)
                    {
                        menu.selected = index;
                        self.pause_menu = Some(menu);
                        // Keep this track fixed while the interface-size thumb moves.
                        self.preview_slider(slider, step);
                        self.slider_drag = Some(slider);
                    } else if state == ElementState::Released
                        && released_at.is_some_and(|origin| {
                            hud::pause_hit(
                                loaded.renderer.size(),
                                menu,
                                self.pause_world_actions(),
                                origin,
                            ) == Some(index)
                        })
                    {
                        self.pause_select(index);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.pause_menu.is_some() => {
                if let Some((cursor, loaded)) = self.cursor.zip(self.window.as_ref())
                    && let Some(menu) = &mut self.pause_menu
                    && let pause::Page::Bindings(keys) = &mut menu.page
                {
                    hud::key_bindings::wheel(
                        loaded.renderer.size(),
                        keys,
                        &mut menu.selected,
                        cursor,
                        delta,
                    );
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.water_panel.is_some() => {
                let v = match delta {
                    MouseScrollDelta::LineDelta(_, v) => v,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if let Some(panel) = &mut self.water_panel {
                    panel.scroll(&self.game, v);
                }
            }
            WindowEvent::MouseInput { state, button, .. } if self.water_panel.is_some() => {
                if state == ElementState::Pressed
                    && (self.video.controls.control(Button::Mouse(button))
                        == Some(Control::Inventory)
                        || (button == MouseButton::Left
                            && self
                                .cursor
                                .zip(self.window.as_ref())
                                .is_some_and(|(p, w)| hud::water::close_at(w.renderer.size(), p))))
                {
                    self.water_panel = None;
                    self.set_capture(true);
                }
            }
            WindowEvent::MouseWheel { .. } if self.station_help => {}
            WindowEvent::MouseWheel { delta, .. } if self.inventory.is_some() => {
                if let Some((cursor, loaded)) = self.cursor.zip(self.window.as_ref()) {
                    let lines = match delta {
                        MouseScrollDelta::LineDelta(_, y) => -y,
                        MouseScrollDelta::PixelDelta(p) => (-p.y / 30.0) as f32,
                    };
                    let station = self.inventory.expect("inventory for mouse wheel");
                    let size = loaded.renderer.size();
                    if !self
                        .lookup
                        .scroll(hud::catalog_placement(size), station, cursor, lines)
                        && hud::has_catalog(station)
                    {
                        self.catalog
                            .scroll(hud::catalog_placement(size), cursor, lines);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.map_view.is_some() => {
                if let Some(view) = &mut self.map_view
                    && let Some(window) = &self.window
                {
                    if view.editor.is_some() {
                        return;
                    }
                    let layout = hud::MapLayout::new(window.renderer.size());
                    let viewport = layout.projection();
                    let steps = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(position) => position.y as f32 / 50.0,
                    };
                    if self
                        .cursor
                        .is_some_and(|cursor| layout.contains_sidebar(cursor))
                    {
                        view.marker_scroll(&self.map, layout.rows, steps);
                    } else {
                        let anchor = self
                            .cursor
                            .filter(|&cursor| layout.contains_map(cursor))
                            .map_or_else(
                                || viewport.map(|value| value * 0.5),
                                |cursor| [cursor.x as f32, cursor.y as f32],
                            );
                        view.zoom(steps, anchor, viewport);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.handbook.open => {
                if let Some((cursor, loaded)) = self.cursor.zip(self.window.as_ref()) {
                    let lines = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(pos) => (pos.y / 45.0) as f32,
                    };
                    self.handbook.zoom_at(loaded.renderer.size(), cursor, lines);
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.chef.is_some() => {
                if let Some((cursor, loaded)) = self.cursor.zip(self.window.as_ref()) {
                    let amount = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(position) => position.y as f32,
                    };
                    hud::chef::scroll(
                        loaded.renderer.size(),
                        self.chef.as_mut().unwrap(),
                        &self.game,
                        cursor,
                        amount,
                        &self.chef_filter,
                    );
                }
            }
            WindowEvent::MouseWheel { delta, .. }
                if self.game.survival().is_some() && self.inventory.is_none() =>
            {
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                    MouseScrollDelta::PixelDelta(position) => position.y,
                };
                if amount != 0.0 {
                    let now = Instant::now();
                    let from = self.hotbar_position(now);
                    let step = if amount > 0.0 { 8 } else { 1 };
                    self.material = (self.material + step) % 9;
                    self.hotbar_slide = Some(HotbarSlide { from, started: now });
                }
            }
            WindowEvent::MouseInput { state, button, .. }
                if self.rest_menu
                    || self
                        .game
                        .survival()
                        .is_some_and(|mode| mode.sleep_session().is_some()) =>
            {
                if state == ElementState::Released
                    && button == MouseButton::Left
                    && let Some(origin) = released_at
                    && let Some((cursor, loaded)) = self.cursor.zip(self.window.as_ref())
                {
                    let size = loaded.renderer.size();
                    let footer =
                        hud::rest_footer_at(size, cursor) && hud::rest_footer_at(size, origin);
                    if self.rest_menu {
                        if let Some(hours) = hud::rest_option(size, cursor)
                            && hud::rest_option(size, origin) == Some(hours)
                        {
                            self.button_sound();
                            self.choose_rest(hours);
                        } else if footer {
                            self.button_sound();
                            self.rest_menu = false;
                            let capture = self.rest_capture.take().unwrap_or(false);
                            self.set_capture(capture);
                        }
                    } else if footer {
                        self.button_sound();
                        self.press(KeyCode::Space);
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } if self.map_view.is_some() => {
                if state == ElementState::Pressed
                    && button == MouseButton::Left
                    && let Some((cursor, loaded)) = self.cursor.zip(self.window.as_ref())
                    && let Some(view) = &self.map_view
                    && let Some(key) = hud::MapLayout::new(loaded.renderer.size()).button_at(
                        cursor,
                        view.editor.is_some(),
                        self.map.pin.is_some(),
                    )
                {
                    self.button_sound();
                    self.map_key(key, None);
                    return;
                }
                if let Some(view) = &mut self.map_view
                    && let Some(window) = &self.window
                {
                    if button == MouseButton::Left && state == ElementState::Released {
                        view.dragging = false;
                    } else if matches!(button, MouseButton::Left | MouseButton::Right)
                        && state == ElementState::Pressed
                        && let Some(cursor) = self.cursor
                    {
                        let layout = hud::MapLayout::new(window.renderer.size());
                        view.mouse_down(
                            &mut self.map,
                            layout,
                            cursor,
                            button == MouseButton::Right,
                        );
                    }
                }
                self.sync_text_ime();
            }
            WindowEvent::MouseInput {
                state,
                button: button @ (MouseButton::Left | MouseButton::Right),
                ..
            } if self.chef.is_some() => {
                use hud::chef::Click;
                let panel = self.chef.as_mut().unwrap();
                let Some((point, loaded)) = self.cursor.zip(self.window.as_ref()) else {
                    panel.cancel_pointer();
                    return;
                };
                if state == ElementState::Pressed {
                    panel.pointer_down(button, point);
                    return;
                }
                let Some(press) = panel.pointer_up(button) else {
                    return;
                };
                let action = hud::chef::click(
                    loaded.renderer.size(),
                    *panel,
                    &self.game,
                    point,
                    Instant::now(),
                    &self.chef_filter,
                    self.modifiers.shift_key(),
                    press,
                );
                self.chef_search = false;
                panel.discard_part = None;
                panel.discard_job = None;
                match action {
                    Some(Click::ConfirmJob(at)) => panel.discard_job = Some(at),
                    Some(Click::ConfirmDiscard(part)) => panel.discard_part = Some(part),
                    Some(Click::Ingredient(i)) => {
                        panel.ingredient_pin = (panel.ingredient_pin != Some(i)).then_some(i);
                    }
                    Some(Click::Recipe(recipe)) => {
                        panel.ingredient_pin = None;
                        panel.recipe = recipe;
                        panel.prepared = false;
                        panel.ingredient_scroll = 0;
                        panel.reset_timeline();
                    }
                    Some(Click::WorkPage(p)) => panel.page = p,
                    Some(Click::Prep(at, action)) => {
                        self.input
                            .push(Action::Survival(SurvivalAction::ChefPrep { at, action }));
                    }
                    Some(Click::Unpin) => {
                        panel.pinned = false;
                        panel.ingredient_scroll = 0;
                        panel.reset_timeline();
                        let at = panel.anchor;
                        self.send_chef_action(at, engine_core::kitchen::Action::Pin(None));
                    }
                    Some(Click::Site(at)) => {
                        panel.page = 0;
                        panel.part = Some(at);
                        panel.practice_menu = false;
                        panel.planning_challenge = false;
                        panel.tab_scroll = None;
                    }
                    Some(Click::TabScroll(start)) => panel.tab_scroll = Some(start),
                    Some(Click::RecipePage(page)) => panel.recipe_page = page,
                    Some(Click::Chapter(ch)) => {
                        panel.open_chapter(ch);
                        self.chef_filter.clear();
                    }
                    Some(Click::Entry(i)) => panel.entry = i,
                    Some(Click::OpenBook) => {
                        panel.book = true;
                        panel.book_return = Some((panel.recipe, panel.prepared, panel.portions));
                    }
                    Some(Click::PracticeMenu) => {
                        panel.practice_menu = !panel.practice_menu;
                        panel.planning_challenge = false;
                    }
                    Some(Click::DrawerPage(page)) => panel.drawer_page = page,
                    Some(Click::SpiceFilter) => panel.spice_for_recipe = !panel.spice_for_recipe,
                    Some(Click::Search) => self.chef_search = true,
                    Some(Click::Portions(delta)) => {
                        panel.portions = panel.portions.saturating_add_signed(delta).clamp(1, 16);
                    }
                    Some(Click::PlanDrag { origin, end }) => {
                        panel.edit_timeline(loaded.renderer.size(), origin, end);
                    }
                    Some(Click::ChallengePlan) => {
                        panel.planning_challenge = !panel.planning_challenge;
                        if panel.planning_challenge {
                            panel.part = Some(panel.anchor);
                            panel.portions = 1;
                        }
                    }
                    Some(Click::Prepared) => {
                        panel.ingredient_pin = None;
                        panel.prepared = !panel.prepared;
                        panel.planning_challenge = false;
                    }
                    Some(Click::DiningTab(tab)) => {
                        panel.drawer_page = tab;
                        panel.page = 0;
                    }
                    Some(Click::Dining(command)) => {
                        self.input.push(Action::Survival(SurvivalAction::Dining {
                            at: panel.anchor,
                            command,
                        }));
                    }
                    Some(Click::Close) => self.close_chef(),
                    Some(Click::Send) if panel.book_return.is_some() => {
                        panel.book = false;
                        panel.book_return = None;
                        panel.practice_menu = false;
                        panel.planning_challenge = false;
                        panel.pinned = true;
                        let at = panel.anchor;
                        let note = engine_core::kitchen::CookbookRequest {
                            recipe: panel.recipe,
                            portions: panel.portions,
                            use_prepared: panel.prepared,
                        };
                        self.send_chef_action(at, engine_core::kitchen::Action::Pin(Some(note)));
                    }
                    Some(Click::Send) => {
                        let request = engine_core::kitchen::CookbookRequest {
                            recipe: panel.recipe,
                            portions: panel.portions,
                            use_prepared: panel.prepared,
                        };
                        self.input
                            .push(Action::Survival(SurvivalAction::ChefBookChoice(request)));
                        self.close_chef();
                    }
                    Some(Click::Bench) => {
                        let at = panel.anchor;
                        self.chef = None;
                        self.open_inventory(CraftingStation::Kitchen(at));
                    }
                    Some(Click::Action(action)) => {
                        let at = panel.anchor;
                        self.send_chef_action(at, action);
                    }
                    None => {}
                }
            }
            WindowEvent::MouseInput { state, button, .. } if self.handbook.open => {
                if button == MouseButton::Left {
                    self.handbook_click(state, released_at);
                }
            }
            WindowEvent::MouseInput { state, button, .. }
                if self.active_research_desk().is_some() =>
            {
                if state == ElementState::Released
                    && button == MouseButton::Left
                    && let Some(origin) = released_at
                    && let Some(desk) = self.active_research_desk()
                    && let Some(mode) = self.game.survival()
                    && let Some((cursor, window)) = self.cursor.zip(self.window.as_ref())
                {
                    let book = hud::research::Book::new(
                        window.renderer.size(),
                        mode,
                        desk,
                        self.game.tick(),
                        self.research_navigation,
                        self.station_help,
                    );
                    let Some(action) = book
                        .click(cursor)
                        .filter(|action| book.click(origin) == Some(*action))
                    else {
                        return;
                    };
                    match action {
                        hud::research::Pick::Close => self.close_inventory(),
                        hud::research::Pick::Help => {
                            self.station_help = !self.station_help;
                            self.button_sound();
                        }
                        hud::research::Pick::Select(project) => {
                            self.research_navigation.selected = Some(project);
                            self.button_sound();
                        }
                        hud::research::Pick::Page(page) => {
                            self.research_navigation.page = Some(page);
                            self.button_sound();
                        }
                        hud::research::Pick::Lookup(unlock) => {
                            self.open_research_lookup(desk, unlock)
                        }
                        hud::research::Pick::Start(project) => {
                            self.research_navigation.selected = Some(project);
                            self.button_sound();
                            self.input
                                .push(Action::Survival(SurvivalAction::StartResearch {
                                    desk,
                                    project,
                                }));
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } if self.inventory.is_some() => {
                if !matches!(button, MouseButton::Left | MouseButton::Right) {
                    return;
                }
                let station = self.inventory.unwrap();
                let right = button == MouseButton::Right;
                if station == CraftingStation::Player
                    && !right
                    && state == ElementState::Released
                    && let Some((cursor, loaded)) = self.cursor.zip(self.window.as_ref())
                    && let Some(origin) = released_press.map(|press| press.origin)
                    && let Some(kind) =
                        hud::backpack_status_at(loaded.renderer.size(), &self.game, cursor)
                    && hud::backpack_status_at(loaded.renderer.size(), &self.game, origin)
                        == Some(kind)
                    && let Some(topic) = hud::handbook::status_topic(kind)
                {
                    self.pack_press = None;
                    self.open_handbook();
                    self.handbook.chapter = hud::handbook::Chapter::Start;
                    self.handbook.intro_selected = topic;
                    self.handbook.show_status_guide = true;
                    return;
                }
                if let Some((cursor, loaded)) = self.cursor.zip(self.window.as_ref()) {
                    let size = loaded.renderer.size();
                    let overlay = self.inventory_overlay_at(size, station, cursor);
                    if state == ElementState::Pressed
                        && hud::has_catalog(station)
                        && self.catalog.leave_edit_on_click(
                            hud::catalog_placement(size),
                            self.can_grant_catalog(),
                            cursor,
                        )
                    {
                        self.sync_text_ime();
                    }
                    if state == ElementState::Pressed && overlay.is_some() && !right {
                        return;
                    }
                    let press = if right {
                        (state == ElementState::Pressed).then_some(hud::chrome::PointerPress {
                            origin: cursor,
                            shift: false,
                        })
                    } else {
                        released_press
                    };
                    if let Some(press) = press
                        && let Some(started) =
                            self.inventory_overlay_at(size, station, press.origin)
                    {
                        if overlay == Some(started) {
                            self.click_inventory_overlay(
                                started, size, station, press, cursor, right,
                            );
                        }
                        return;
                    }
                    if state == ElementState::Pressed && hud::has_catalog(station) {
                        self.catalog.blur();
                        self.sync_text_ime();
                    }
                }
                if self.paused || self.station_help {
                    return;
                }
                if state == ElementState::Pressed {
                    let recent = self.last_pack_click.take();
                    let slot = self.hovered_slot(station);
                    let quick = self.modifiers.shift_key();
                    if let Some(mode) = self.game.survival()
                        && (slot.is_some() || (quick && !right))
                    {
                        let held = mode.crafting().cursor();
                        if slot == Some(InventorySlot::Backpack)
                            && right
                            && !quick
                            && held.is_none()
                            && mode.crafting().backpack().is_some()
                        {
                            self.pack_press = None;
                            self.input
                                .push(Action::Survival(SurvivalAction::OpenCottonBackpack(
                                    InventorySlot::Backpack,
                                )));
                            return;
                        }
                        let source = if !right && (quick || held.is_none()) {
                            slot.and_then(|slot| mode.pack_stack_at(station, slot))
                        } else {
                            None
                        };
                        let double = recent
                            .filter(|click| {
                                !right
                                    && slot.is_some_and(|slot| {
                                        click.matches(station, slot, quick, Instant::now())
                                    })
                            })
                            .filter(|click| {
                                quick || held.is_none_or(|stack| stack.can_merge(click.source))
                            })
                            .map(|click| click.source);
                        let mut press = PackPress {
                            slot,
                            right,
                            quick,
                            source,
                            double,
                            moved: false,
                            dragging_stack: !quick
                                && slot.is_some_and(|slot| slot != InventorySlot::Result)
                                && held.is_some(),
                            bag: 0,
                            grid: 0,
                            container: 0,
                            quick_drag_slots: Vec::new(),
                        };
                        if let Some(slot) = slot {
                            press.visit(slot, &self.game, station);
                        }
                        self.pack_press = Some(press);
                    }
                } else if self
                    .pack_press
                    .as_ref()
                    .is_some_and(|press| press.right == right)
                {
                    let press = self.pack_press.take().unwrap();
                    let Some(action) = press.finish() else {
                        return;
                    };
                    if !press.moved
                        && matches!(action, SlotAction::Click(_, false) | SlotAction::Quick(_))
                        && let Some((slot, source)) = press.slot.zip(press.source)
                    {
                        self.last_pack_click = Some(PackClick {
                            station,
                            slot,
                            source,
                            quick: press.quick,
                            at: Instant::now(),
                        });
                    }
                    self.input.push(Action::Survival(SurvivalAction::Inventory {
                        station,
                        action,
                    }));
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button,
                ..
            } => {
                if let Some(control) = self.video.controls.control(Button::Mouse(button)) {
                    self.world_button(control, ElementState::Released);
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                if !self.input.captured && button == MouseButton::Left {
                    if self.game.survival().is_some_and(|mode| !mode.is_alive())
                        && let Some((cursor, loaded)) = self.cursor.zip(self.window.as_ref())
                        && hud::respawn_at(loaded.renderer.size(), cursor)
                    {
                        self.button_sound();
                        self.press(KeyCode::KeyP);
                        return;
                    }
                    let control =
                        self.cursor
                            .zip(self.window.as_ref())
                            .and_then(|(cursor, loaded)| {
                                hud::control_at(
                                    loaded.renderer.size(),
                                    cursor,
                                    self.return_to_launcher,
                                    self.show_debug && self.controller.is_some(),
                                    self.game.survival().is_some(),
                                    self.game.survival().is_some_and(|mode| {
                                        mode.is_alive()
                                            && mode
                                                .active_statuses(self.game.tick())
                                                .next()
                                                .is_some()
                                    }),
                                )
                            });
                    if let Some(key) = control {
                        self.button_sound();
                        self.press(key);
                    } else {
                        self.set_capture(true);
                    }
                } else if let Some(control) = self.video.controls.control(Button::Mouse(button)) {
                    self.world_button(control, ElementState::Pressed);
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if self.input.captured
            && !self.rest_menu
            && self
                .game
                .survival()
                .is_none_or(|mode| mode.sleep_session().is_none())
            && let DeviceEvent::MouseMotion { delta: (x, y) } = event
        {
            self.input.look[0] += (x * 0.0025) as f32;
            self.input.look[1] -= (y * 0.0025) as f32;
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if let Some(loaded) = &mut self.window {
            loaded.settle_resize(now);
            self.update(now, event_loop);
        }
        if now >= self.frame_due {
            if let Some(loaded) = &self.window {
                loaded.window.request_redraw();
            }
            let interval = if self.mesh.is_entering() {
                Duration::from_millis(4)
            } else {
                self.frame_interval
            };
            self.frame_due = now + interval;
        }
        event_loop.set_control_flow(
            if self.frame_interval.is_zero() && !self.mesh.is_entering() {
                ControlFlow::Poll
            } else {
                ControlFlow::WaitUntil(self.frame_due)
            },
        );
    }
}

fn system_modifier(state: ModifiersState) -> bool {
    state.alt_key() || state.control_key() || state.super_key()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_sweep_visits_crossed_slots_once_and_preserves_individual_clicks() {
        let origin = InventorySlot::Bag(0);
        let stack = Stack::new(Item::Stick, 2);
        let mut press = PackPress {
            slot: Some(origin),
            right: false,
            quick: true,
            dragging_stack: false,
            moved: false,
            source: Some(stack),
            double: None,
            bag: 0,
            grid: 0,
            container: 0,
            quick_drag_slots: Vec::new(),
        };
        assert_eq!(press.visit_quick(origin), [None, None]);
        assert_eq!(press.finish(), Some(SlotAction::Quick(origin)));
        press.double = Some(stack);
        assert_eq!(
            press.finish(),
            Some(SlotAction::QuickMatching(origin, stack))
        );

        let next = InventorySlot::Bag(1);
        assert_eq!(press.visit_quick(next), [Some(origin), Some(next)]);
        assert_eq!(press.visit_quick(origin), [None, None]);
        assert_eq!(press.visit_quick(next), [None, None]);
        assert_eq!(
            press.visit_quick(InventorySlot::Grid(0)),
            [None, Some(InventorySlot::Grid(0))]
        );
        assert_eq!(press.finish(), None);

        press.slot = None;
        press.quick_drag_slots.clear();
        assert_eq!(press.finish(), None);
        assert_eq!(press.visit_quick(origin), [None, Some(origin)]);
        assert_eq!(press.visit_quick(origin), [None, None]);
    }

    #[test]
    fn mining_crack_thresholds_follow_the_simulation_progress() {
        let mut work = Mining {
            target: (BlockPosition([0; 3]), engine_core::content::LOG, 0, None),
            total: 60,
            elapsed: 0,
            blocked: false,
        };
        for (elapsed, stage) in [
            (0, None),
            (1, Some(0)),
            (29, Some(4)),
            (30, Some(5)),
            (59, Some(9)),
            (60, None),
        ] {
            work.elapsed = elapsed;
            assert_eq!(work.stage(), stage);
            assert_eq!(work.fraction(0.0), f32::from(elapsed) / 60.0);
        }
    }

    #[test]
    fn blocked_mining_never_completes_or_cracks_the_block() {
        let total = (u128::from(BLOCKED_MINE_SECONDS) * 1_000 / TICK_INTERVAL.as_millis()) as u16;
        let mut work = Mining {
            target: (
                BlockPosition([0; 3]),
                engine_core::content::FOUNDATION,
                0,
                None,
            ),
            total,
            elapsed: total - 1,
            blocked: true,
        };
        assert!(!work.advance());
        assert_eq!(work.fraction(0.0), 1.0);
        assert_eq!(work.stage(), None);
        assert!(!work.advance());
    }

    #[test]
    fn hotbar_wheel_slide_continues_from_its_visible_position() {
        let start = Instant::now();
        let slide = HotbarSlide {
            from: 1.0,
            started: start,
        };
        let interrupt = start + HotbarSlide::DURATION / 2;
        let visible = slide.position(2, interrupt);
        assert!((1.0..2.0).contains(&visible));
        let next = HotbarSlide {
            from: visible,
            started: interrupt,
        };
        assert_eq!(next.position(3, interrupt), visible);
        assert_eq!(next.position(3, interrupt + HotbarSlide::DURATION), 3.0);
    }

    #[test]
    fn right_click_prefers_the_block_then_the_first_applicable_hand() {
        let stone = Some(Item::Stone);
        let pick = Some(Item::StonePick);
        let bread = Some(Item::Bread);
        let ground = Some(engine_core::content::STONE);
        assert_eq!(
            choose_use(Some(STONE_BOUND_CHEST), false, true, [bread, stone]),
            (Hand::Main, HeldUse::Interact)
        );
        assert_eq!(
            choose_use(Some(STONE_BOUND_CHEST), true, true, [stone, bread]),
            (Hand::Main, HeldUse::Place)
        );
        assert_eq!(
            choose_use(ground, false, true, [pick, stone]),
            (Hand::Off, HeldUse::Place)
        );
        assert_eq!(
            choose_use(ground, false, false, [bread, stone]),
            (Hand::Off, HeldUse::Place)
        );
        assert_eq!(
            choose_use(None, false, true, [pick, bread]),
            (Hand::Off, HeldUse::Eat)
        );
    }

    #[test]
    fn drinking_is_quiet_until_commit_and_jars_remain_placeable() {
        let mut serving = Consuming {
            hand: Hand::Main,
            slot: 0,
            item: Item::WaterCup,
            drinking: true,
            through: Gesture::CONSUME_TICKS,
            held_button: true,
        };
        assert!((0..=32).all(|tick| !serving.chewing(tick)));
        serving.drinking = false;
        serving.item = Item::Bread;
        assert_eq!((0..=32).filter(|&tick| serving.chewing(tick)).count(), 6);
        let jar = Some(Item::CeramicJar);
        assert_eq!(
            choose_use(None, false, true, [jar, None]),
            (Hand::Main, HeldUse::Place)
        );
        assert_eq!(
            choose_use(Some(STONE_BOUND_CHEST), true, true, [jar, None]),
            (Hand::Main, HeldUse::Place)
        );
        assert_eq!(
            choose_use(Some(STONE_BOUND_CHEST), false, true, [jar, None]),
            (Hand::Main, HeldUse::Interact)
        );
    }

    #[test]
    fn ceramic_jar_opens_instead_of_eating_or_placing_the_selected_item() {
        let jar = Some(engine_core::content::CERAMIC_JAR);
        for hands in [
            [None, None],
            [Some(Item::Bread), None],
            [None, Some(Item::Dirt)],
            [Some(Item::CeramicJar), None],
        ] {
            assert_eq!(
                choose_use(jar, false, true, hands),
                (Hand::Main, HeldUse::Interact)
            );
        }
        assert_eq!(
            choose_use(jar, true, true, [Some(Item::Dirt), None]),
            (Hand::Main, HeldUse::Place)
        );
    }

    #[test]
    fn wooden_bucket_uses_world_interaction_from_either_hand() {
        assert_eq!(
            choose_use(
                Some(engine_core::content::STONE),
                false,
                false,
                [Some(Item::WoodenBucket), None]
            ),
            (Hand::Main, HeldUse::Interact),
        );
        assert_eq!(
            choose_use(
                Some(engine_core::content::STONE),
                false,
                false,
                [None, Some(Item::WoodenBucket)]
            ),
            (Hand::Off, HeldUse::Interact),
        );
    }

    #[test]
    fn sneak_placement_with_a_hopper_bypasses_container_interaction() {
        for block in [STONE_BOUND_CHEST, HOPPER, FURNACE, MODULE_SMELTER] {
            let hopper = Some(Item::Hopper);
            assert_eq!(
                choose_use(Some(block), false, false, [hopper, None]),
                (Hand::Main, HeldUse::Interact)
            );
            assert_eq!(
                choose_use(Some(block), true, false, [hopper, None]),
                (Hand::Main, HeldUse::Place)
            );
            assert_eq!(
                choose_use(Some(block), true, false, [None, hopper]),
                (Hand::Off, HeldUse::Place)
            );
        }
    }

    #[test]
    fn shafts_attach_without_opening_workstations_or_using_buckets() {
        use engine_core::content::*;
        for state in [
            WOODEN_WATERWHEEL,
            WOODEN_WATERWHEEL_Z,
            ADVANCED_WORKBENCH,
            WATER_MILL,
            WATER_MIXER,
        ] {
            for (held, hand) in [
                ([Some(Item::ShortAxle), None], Hand::Main),
                ([None, Some(Item::ShortAxle)], Hand::Off),
            ] {
                assert_eq!(
                    choose_use(Some(state), false, true, held),
                    (hand, HeldUse::Place)
                );
            }
        }
        assert_eq!(
            choose_use(
                Some(WOODEN_WATERWHEEL),
                false,
                true,
                [Some(Item::WaterwheelBuckets), None]
            ),
            (Hand::Main, HeldUse::Interact)
        );
    }

    #[test]
    fn application_shortcuts_leave_system_modifier_combinations_alone() {
        assert!(system_modifier(ModifiersState::ALT | ModifiersState::SHIFT));
        assert!(system_modifier(ModifiersState::CONTROL));
        assert!(system_modifier(ModifiersState::SUPER));
        assert!(!system_modifier(ModifiersState::empty()));
    }
}

fn held_action(hand: Hand, slot: usize, kind: HeldUse) -> SurvivalAction {
    if hand == Hand::Off {
        return SurvivalAction::UseOffhand(kind);
    }
    match kind {
        HeldUse::Place => SurvivalAction::Place(slot),
        HeldUse::Interact => SurvivalAction::Load(slot),
        HeldUse::Till => SurvivalAction::Till(slot),
        HeldUse::Sow => SurvivalAction::Sow(slot),
        HeldUse::Eat => SurvivalAction::Eat(slot),
        HeldUse::DiscardWater => SurvivalAction::DiscardWater(slot),
    }
}

fn choose_use(
    block: Option<BlockState>,
    sneak: bool,
    hungry: bool,
    held: [Option<Item>; 2],
) -> (Hand, HeldUse) {
    // A shaft is an attachment, not a request to open the machine or
    // operate the bucket mount. Leave other uses of those blocks alone.
    if block.is_some_and(engine_core::farmstead::accepts_shaft_item) {
        if held[0].is_some_and(engine_core::farmstead::transmission::item) {
            return (Hand::Main, HeldUse::Place);
        }
        if held[0].is_none() && held[1].is_some_and(engine_core::farmstead::transmission::item) {
            return (Hand::Off, HeldUse::Place);
        }
    }
    if block.is_some_and(engine_core::farmstead::transmission::fitting) && held[0].is_none() {
        return (Hand::Main, HeldUse::Interact);
    }
    let bypass = sneak && held.iter().any(Option::is_some);
    if !bypass {
        match block {
            Some(
                CRAFTING_TABLE
                | engine_core::content::ADVANCED_WORKBENCH
                    ..=engine_core::content::ADVANCED_WORKBENCH_WEST
                | engine_core::content::WATER_MILL..=engine_core::content::WATER_MILL_Z
                | engine_core::content::WATER_THRESHER..=engine_core::content::WATER_THRESHER_Z
                | engine_core::content::SEED_WINNOWER..=engine_core::content::SEED_WINNOWER_Z
                | engine_core::content::WOODEN_LOOM
                    ..=engine_core::content::WOODEN_PRESS_FILTERED_WEST
                | engine_core::content::WOOD_TIMBER_MACHINE
                    ..=engine_core::content::WOOD_TIMBER_MACHINE_PART_WEST
                | STONE_BOUND_CHEST
                | WOODEN_BOX
                | engine_core::content::CERAMIC_JAR
                | engine_core::content::CELLAR_SHELF..=engine_core::content::CELLAR_SHELF_WEST
                | engine_core::content::GRAIN_CABINET..=engine_core::content::GRAIN_CABINET_WEST
                | engine_core::content::LARGE_GRAIN_JAR..=engine_core::content::LARGE_GRAIN_JAR_OPEN
                | FURNACE
                | MODULE_SMELTER
                | SIGNAL_SWITCH
                | engine_core::content::APPLE_LEAVES
                | SIGNAL_SWITCH_ON,
            ) => {
                return (Hand::Main, HeldUse::Interact);
            }
            Some(state)
                if engine_core::farmstead::is_waterwheel(state)
                    || engine_core::farmstead::heat::is_heater(state)
                    || engine_core::lamp::is_lamp(state)
                    || engine_core::farmstead::mixing::mixer_facing(state).is_some()
                    || state == engine_core::content::COMPOST_BIN
                    || matches!(
                        state,
                        engine_core::content::WOODEN_WATER_VALVE
                            ..=engine_core::content::WOODEN_WATER_VALVE_OPEN_Z
                    ) =>
            {
                let hand = if held[0].is_none() && held[1].is_some() {
                    Hand::Off
                } else {
                    Hand::Main
                };
                return (hand, HeldUse::Interact);
            }
            Some(HOPPER) => {
                let hand = if held[0].is_none() && held[1].is_some() {
                    Hand::Off
                } else {
                    Hand::Main
                };
                return (hand, HeldUse::Interact);
            }
            _ => {}
        }
    }
    for (hand, item) in [Hand::Main, Hand::Off].into_iter().zip(held) {
        let Some(item) = item else { continue };
        let kind = match (block, item) {
            (Some(_), cup) if sneak && cup.placed_cup().is_some() => HeldUse::Place,
            (Some(_), Item::Igniter) => HeldUse::Interact,
            (Some(state), Item::CrudeStoneTool | Item::StoneAxe)
                if engine_core::content::log_item(state).is_some() =>
            {
                HeldUse::Interact
            }
            (Some(_), Item::LavaBucket) => HeldUse::Place,
            (Some(_), Item::WoodenBucket) => HeldUse::Interact,
            (Some(engine_core::content::DIRT | engine_core::content::GRASS), Item::Hoe) => {
                HeldUse::Till
            }
            (Some(state), Item::Seeds)
                if is_farmland(state) || sneak && engine_core::is_cultivated_crop(state) =>
            {
                HeldUse::Sow
            }
            (Some(state), Item::SugarCane)
                if engine_core::CropKind::SugarCane.supports_soil(state) =>
            {
                HeldUse::Sow
            }
            (Some(state), Item::Hoe) if engine_core::is_ripe_crop(state) => HeldUse::Interact,
            (_, item) if hungry && (item.is_food() || item.is_waterskin()) => HeldUse::Eat,
            (Some(_), _)
                if item.block().is_some()
                    || matches!(item, Item::MasonryBundle | Item::WoodenCart) =>
            {
                HeldUse::Place
            }
            _ => continue,
        };
        return (hand, kind);
    }
    (Hand::Main, HeldUse::Place)
}

fn message(outcome: Outcome) -> String {
    match outcome {
        Outcome::Edited => "world edited".into(),
        Outcome::NoTarget => "no valid target".into(),
        Outcome::BlockedPlacement => "placement blocked".into(),
        Outcome::RelayDisabled => "specialized relay interaction disabled".into(),
        Outcome::RelayEnabled(enabled) => if enabled {
            "relay behavior resumed"
        } else {
            "relay behavior paused"
        }
        .into(),
        Outcome::RelayCount(count) => format!("relay count {count}"),
        Outcome::SurvivalMessage(label) => label.into(),
        Outcome::ChestOpened(_) => "Chest opened".into(),
        Outcome::SeedBagOpened(_)
        | Outcome::MealBoxOpened(_)
        | Outcome::GrainSackOpened(_)
        | Outcome::CottonBackpackOpened(_)
        | Outcome::WoodenCartOpened(_) => String::new(),
        Outcome::Control(Ok(label) | Err(label)) => label.into(),
        Outcome::BinLids { open, changed } => format!(
            "{changed} output bins {}",
            if open { "opening" } else { "closing" }
        ),
    }
}

mod smoke {
    use super::*;

    pub struct Check {
        pub deadline: Instant,
        requested_size: Option<(u32, u32)>,
    }

    impl Check {
        pub fn new() -> Self {
            Self {
                deadline: Instant::now(),
                requested_size: None,
            }
        }

        pub fn test(&mut self, loaded: &mut WindowState) -> bool {
            if let Some(size) = self.requested_size {
                return loaded.renderer.size() == size;
            }
            let (width, height) = loaded.renderer.size();
            let size = PhysicalSize::new(width * 3 / 4, height * 3 / 4);
            self.requested_size = Some((size.width, size.height));
            println!(
                "Window smoke: presented geometry at {width}x{height}; requesting {}x{}",
                size.width, size.height
            );
            if let Some(actual) = loaded.window.request_inner_size(size) {
                loaded.renderer.resize(actual.width, actual.height);
                self.requested_size = Some((actual.width, actual.height));
            }
            false
        }
    }
}

fn open_world(options: Options, standalone: bool) -> Result<App, Box<dyn std::error::Error>> {
    let mut entry_benchmark = options.benchmark_entry.map(|target| match target {
        EntryBenchmarkTarget::MeshRadius(radius) => EntryBenchmark::new(radius, false),
        EntryBenchmarkTarget::PlayerDefault => EntryBenchmark::new(NEW_WORLD_PREVIEW_RADIUS, true),
    });
    let benchmark = entry_benchmark.is_some();
    let setup = Timer::start(benchmark);
    let steve_skin = match player_skin::steve_path() {
        Some(path) => match LocalSkin::load(&path) {
            Ok(skin) => Some(skin),
            Err(error) if options.skin == PlayerSkin::Steve =>
                return Err(format!("Could not load Steve from {}: {error}", path.display()).into()),
            Err(error) => {
                eprintln!("Could not load Steve from {}: {error}", path.display());
                None
            }
        },
        None if options.skin == PlayerSkin::Steve => return Err(
            "Steve needs skins/steve.png in the game folder or in your NativeSandbox local data folder".into(),
        ),
        None => None,
    };
    let local_skin = options
        .skin_path
        .as_deref()
        .map(|path| {
            LocalSkin::load(path)
                .map_err(|error| format!("Could not load player skin {}: {error}", path.display()))
        })
        .transpose()?;
    let pending_pack = match &options.resource_pack {
        Some(pack) => Some(pack.load()?),
        None => match PackSource::load_default() {
            Ok(pack) => Some(pack),
            Err(error) => {
                eprintln!("Bundled visual assets unavailable: {error}");
                None
            }
        },
    };
    if let Some(parent) = options
        .world
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    if let Some(bench) = &mut entry_benchmark {
        bench.stage("asset_setup", setup);
    }
    let database = Timer::start(benchmark);
    let mut store = WorldStore::open(&options.world)?;
    let saved = store.load()?;
    if let Some(bench) = &mut entry_benchmark {
        bench.stage("sqlite_open_load", database);
    }
    let generation = Timer::start(benchmark);
    let mut game = match saved {
        Some(game) => {
            if let Some(selected) = options.seed
                && game.survival().map(|mode| mode.seed()) != Some(selected)
            {
                return Err("use an empty --world path for a new seed".into());
            }
            game
        }
        None if options.courtyard => Game::courtyard(),
        None if options.runtime_lab => Game::runtime_lab(),
        None if options.stone_age => Game::stone_age_world(options.seed.unwrap_or(DEFAULT_SEED)),
        None if options.geology => Game::geology_world(options.seed.unwrap_or(DEFAULT_SEED)),
        None if options.streaming => Game::streaming_world(options.seed.unwrap_or(DEFAULT_SEED)),
        None => Game::survival_world(options.seed.unwrap_or(DEFAULT_SEED)),
    };
    if let Some(bench) = &mut entry_benchmark {
        bench.stage("spawn_and_residents", generation);
        bench.residents(game.world().section_positions().count());
    }
    if options.debug && game.survival().is_none() && game.world().finite_water().is_none() {
        return Err("debug controls require a survival world or finite water lab".into());
    }
    // Capture reads the same post-pulse values as right-click. This path does not save.
    let initial_water = if options.capture_water_panel {
        let hit = game
            .aim()
            .filter(|h| game.world().block(h.block).is_some_and(hud::water::accepts))
            .ok_or("Aim at a dam core or tank to capture its panel")?;
        Some(hud::water::Panel::new(hit.block))
    } else {
        None
    };
    let capture_camera = game.player();
    if options.capture_water_flow || options.capture_water_panel {
        for _ in 0..(20 - game.tick() % 20) {
            game.step(Motion::default(), &[]);
        }
    }
    let saved_video = pause::Video::load();
    let audio =
        (standalone && !benchmark && options.capture_path.is_none() && game.survival().is_some())
            .then(|| audio::WorldAudio::open_reference(saved_video.volumes))
            .flatten();
    if options.streaming && !game.is_streaming() {
        return Err("use a new or existing streaming world for --streaming".into());
    }
    if options.geology && !game.is_geology() {
        return Err("use a new or existing geology world for --geology".into());
    }
    if options.stone_age && !game.is_stone_age() {
        return Err("use a new or existing Stone Age world for --stone-age".into());
    }
    if let Some(pack) = &pending_pack {
        println!("Resource profile 26.3: {} cube models", pack.models);
    }
    let mut mesh = MeshWorker::new(game.world().section_positions())?;
    if game.terrain_preview().is_some() {
        mesh.enable_preview()?;
    }
    mesh.set_lit_furnaces(
        game.survival()
            .into_iter()
            .flat_map(|mode| mode.lit_furnaces())
            .collect(),
    );
    let is_survival = game.survival().is_some();
    let previous_camera = (
        if options.capture_path.is_some() {
            capture_camera
        } else {
            game.player()
        },
        Instant::now(),
    );
    let profile = options
        .profile
        .map(|(path, seconds)| {
            profile::Profile::open(
                &path,
                seconds,
                game.tick(),
                options.profile_actions.as_deref(),
                options.profile_route,
            )
        })
        .transpose()?;
    if profile.is_some() {
        game.enable_fluid_profile();
    }
    Ok(App {
        perspective: options.perspective,
        steve_skin,
        local_skin,
        game,
        map: Cartography::new(store.load_map()?),
        map_view: None,
        minimap: Minimap::default(),
        store,
        mesh,
        resource_pack: options.resource_pack,
        pending_pack,
        render_radius: options.render_radius,
        view_radius: options.view_radius,
        frame_interval: options.frame_interval,
        profile_window: options.profile_window,
        vsync: options.vsync,
        flat_lighting: options.flat_lighting,
        window: None,
        cursor: None,
        modifiers: ModifiersState::empty(),
        return_to_launcher: false,
        return_requested: false,
        pause_menu: None,
        slider_drag: None,
        video: pause::Video {
            radius: options.render_radius,
            frame_limit: 60,
            flat: options.flat_lighting,
            ..saved_video
        },
        persist_video: false,
        entry_capture: false,
        entry_radius: match options.benchmark_entry {
            Some(EntryBenchmarkTarget::MeshRadius(radius)) => radius,
            _ => ENTRY_PLAY_RADIUS,
        },
        entry_benchmark,
        input: Input::default(),
        material: 0,
        hotbar_slide: None,
        pickup_pops: [None; 9],
        pickup_flights: Vec::new(),
        completion_toasts: hud::handbook::CompletionToasts::default(),
        audio,
        handbook: hud::handbook::View::default(),
        chef: None,
        chef_filter: String::new(),
        chef_search: false,
        water_panel: initial_water,
        rest_menu: false,
        rest_capture: None,
        inventory: None,
        station_help: false,
        research_navigation: Default::default(),
        lookup_return: None,
        catalog: catalog::Catalog::default(),
        lookup: hud::lookup::Lookup::default(),
        text_ime: false,
        pack_press: None,
        last_pack_click: None,
        return_to_capture: false,
        module_manifest: options.debug.then(|| {
            options
                .module_manifest
                .unwrap_or_else(|| PathBuf::from("fixtures/runtime-lab/smelter.json"))
        }),
        controller: if options.debug && options.capture_path.is_none() {
            Some(control::Control::open(&options.world)?)
        } else {
            None
        },
        mesh_probe: None,
        last_mesh_latency: None,
        last_step_us: None,
        show_debug: options.debug,
        last_present: None,
        frame_interval_ms: None,
        paused: false,
        single_step: false,
        mining: None,
        mining_delay: 0,
        mining_particles: Vec::new(),
        animation: Animation::with_skin(options.skin),
        damage_trail: hud::DamageTrail::default(),
        consuming: None,
        message: if is_survival {
            "Click to capture. Start with a log."
        } else {
            "ready"
        }
        .into(),
        message_at: Instant::now(),
        frame_due: Instant::now(),
        last_update: Instant::now(),
        previous_camera,
        step_camera: None,
        accumulated: Duration::ZERO,
        save_requested: false,
        close_requested: false,
        smoke: options.smoke.then(smoke::Check::new),
        capture: options.capture_path.map(|path| (path, Instant::now())),
        profile,
        failure: None,
    })
}

fn kiln_hand(main: Option<Item>, off: Option<Item>, sneaking: bool) -> Option<Hand> {
    if matches!(main, Some(Item::FireDrill | Item::Igniter)) {
        return Some(Hand::Main);
    }
    if matches!(off, Some(Item::FireDrill | Item::Igniter)) && (!sneaking || main.is_none()) {
        return Some(Hand::Off);
    }
    if !sneaking {
        return None;
    }
    match main.or(off) {
        Some(wood) if wood.is_raw_log() => Some(if main.is_some() {
            Hand::Main
        } else {
            Hand::Off
        }),
        Some(
            Item::Charcoal
            | Item::Bark
            | Item::T0Leaf
            | Item::DryJar
            | Item::DryPot
            | Item::DryLargeGrainJar
            | Item::DryCupMold
            | Item::DryBottleMold
            | Item::FiredCupMold
            | Item::FiredBottleMold
            | Item::GlassCharge
            | Item::DryBrick,
        )
        | None => Some(if main.is_none() && off.is_some() {
            Hand::Off
        } else {
            Hand::Main
        }),
        _ => None,
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == "control")
    {
        return control::run_cli(std::env::args_os().skip(2)).map_err(Into::into);
    }
    if std::env::args_os().len() == 2
        && std::env::args_os()
            .nth(1)
            .is_some_and(|arg| arg == "--check-item-visuals")
    {
        materials::validate_inventory_visuals()?;
        println!("Inventory visuals verified");
        return Ok(());
    }
    if std::env::args_os().len() == 1 {
        return launcher::run(false);
    }
    if std::env::args_os().len() == 2
        && std::env::args_os()
            .nth(1)
            .is_some_and(|arg| arg == "--developer-menu")
    {
        return launcher::run(true);
    }
    let mut app = open_world(Options::parse()?, true)?;
    if app.entry_benchmark.is_some() {
        let saving = Timer::start(true);
        app.store.set_display_name("World generation benchmark")?;
        app.store.save(&app.game)?;
        let bench = app.entry_benchmark.as_mut().unwrap();
        bench.stage("first_save", saving);
        app.enter_player_world(app.video, true);
    }
    EventLoop::new()?.run_app(&mut app)?;
    if let Some(error) = app.failure {
        return Err(error.into());
    }
    if app.smoke.is_some() {
        return Err("window closed before smoke completed".into());
    }
    if app.capture.is_some() {
        return Err("window closed before reference capture completed".into());
    }
    if app.profile.is_some() {
        return Err("profile did not finish or save its final state".into());
    }
    if app.entry_benchmark.is_some() {
        return Err("world generation benchmark did not finish".into());
    }
    Ok(())
}

#[cfg(test)]
mod kiln_input_tests {
    use super::*;

    #[test]
    fn the_fire_drill_consumes_right_click_before_the_kiln_screen_can_open() {
        assert!(matches!(
            kiln_hand(Some(Item::FireDrill), None, false),
            Some(Hand::Main)
        ));
        assert!(matches!(
            kiln_hand(Some(Item::Cup), Some(Item::FireDrill), false),
            Some(Hand::Off)
        ));
        for item in [
            Item::DryCupMold,
            Item::DryBottleMold,
            Item::FiredCupMold,
            Item::FiredBottleMold,
            Item::GlassCharge,
        ] {
            assert!(matches!(
                kiln_hand(Some(item), None, true),
                Some(Hand::Main)
            ));
            assert!(matches!(kiln_hand(None, Some(item), true), Some(Hand::Off)));
            assert!(kiln_hand(Some(item), None, false).is_none());
        }
        assert!(kiln_hand(None, None, false).is_none());
        assert!(kiln_hand(Some(Item::Log), None, false).is_none());
        assert!(kiln_hand(Some(Item::WetAdobe), Some(Item::FireDrill), true).is_none());
    }
}
