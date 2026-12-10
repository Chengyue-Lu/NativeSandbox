use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use winit::{
    application::ApplicationHandler,
    dpi::PhysicalPosition,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, ModifiersState, PhysicalKey},
    window::WindowId,
};

use crate::{
    App, Options, WindowState, audio::WorldAudio, hud, materials::PlayerSkin, open_world,
    player_skin, system_modifier,
};

const TITLE: &str = "Native Sandbox · Worlds";
const LAB_WORLD: &str = "worlds/runtime-lab.sqlite3";
const NEXT_WORLD_OPTION: usize = 6;

pub(crate) const SKIN_OPTION: usize = 7;
pub(crate) const LABELS: [&str; 9] = [
    "Play selected world",
    "Debug selected world",
    "Create survival world",
    "Open runtime lab",
    "Open courtyard",
    "Create geology world",
    "Next saved world",
    "Player skin",
    "Create Stone Age world",
];

struct Launcher {
    window: Option<WindowState>,
    session: Option<App>,
    audio: Option<WorldAudio>,
    worlds: Vec<PathBuf>,
    selected: usize,
    option: usize,
    skin: PlayerSkin,
    cursor: Option<PhysicalPosition<f64>>,
    notice: String,
    modifiers: ModifiersState,
    failure: Option<String>,
}

impl Launcher {
    fn new() -> Self {
        Self {
            window: None,
            session: None,
            audio: WorldAudio::open_reference(),
            worlds: world_paths(Path::new("worlds")),
            selected: 0,
            option: 0,
            skin: PlayerSkin::Explorer,
            cursor: None,
            notice: String::new(),
            modifiers: ModifiersState::empty(),
            failure: None,
        }
    }

    fn select_world(&mut self, forward: bool) {
        let count = self.worlds.len();
        self.selected = (self.selected + if forward { 1 } else { count - 1 }) % count;
        self.notice.clear();
    }

    fn choose(&mut self, option: usize) {
        if let Some(audio) = &mut self.audio {
            audio.button();
        }
        if option == SKIN_OPTION {
            self.skin = self.skin.next(player_skin::steve_path().is_some(), false);
            self.notice.clear();
            return;
        }
        if option == NEXT_WORLD_OPTION {
            self.select_world(true);
            return;
        }
        let (world, seed, courtyard, runtime_lab, debug) = match option {
            0 | 1 => (
                self.worlds[self.selected].clone(),
                None,
                false,
                false,
                option == 1,
            ),
            2 | 5 | 8 => {
                let id = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default();
                let world = format!(
                    "worlds/{}-{}-{}.sqlite3",
                    match option {
                        5 => "geology",
                        8 => "stone-age",
                        _ => "survival",
                    },
                    id.as_millis(),
                    std::process::id()
                );
                (
                    world.into(),
                    Some(id.as_nanos() as u64),
                    false,
                    false,
                    option == 5,
                )
            }
            3 => (LAB_WORLD.into(), None, false, true, true),
            4 => ("worlds/courtyard.sqlite3".into(), None, true, false, false),
            _ => return,
        };
        let options = Options {
            world,
            seed,
            courtyard,
            runtime_lab,
            streaming: option == 2,
            geology: option == 5,
            stone_age: option == 8,
            debug,
            smoke: false,
            module_manifest: None,
            resource_pack: None,
            render_radius: crate::view::DEFAULT_RADIUS,
            view_radius: None,
            frame_interval: crate::FRAME_INTERVAL,
            vsync: false,
            flat_lighting: false,
            perspective: crate::view::Perspective::First,
            skin: self.skin,
            skin_path: None,
            capture_path: None,
            profile: None,
            profile_actions: None,
            profile_fixed_camera: false,
        };
        match open_world(options, false) {
            Ok(mut app) => {
                let loaded = self.window.take().expect("launcher window is open");
                app.attach(loaded);
                app.return_to_launcher = true;
                app.audio = self.audio.take();
                if let Some(audio) = &mut app.audio {
                    audio.music_context(app.game.survival().is_some());
                }
                self.notice.clear();
                self.session = Some(app);
            }
            Err(error) => {
                eprintln!("Could not open world: {error}");
                self.notice = error.to_string();
            }
        }
    }

    fn menu_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::CursorMoved { position, .. } => self.cursor = Some(position),
            WindowEvent::CursorLeft { .. } => self.cursor = None,
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::Focused(false) => self.modifiers = ModifiersState::empty(),
            WindowEvent::Resized(size) => {
                if let Some(loaded) = &mut self.window {
                    loaded.renderer.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                let Some(loaded) = &mut self.window else {
                    return;
                };
                let selected = &self.worlds[self.selected];
                let world = selected
                    .file_stem()
                    .unwrap_or(selected.as_os_str())
                    .to_string_lossy();
                let overlay = hud::launcher(
                    loaded.renderer.size(),
                    &world,
                    self.option,
                    &self.notice,
                    self.skin,
                );
                if let Err(error) = loaded.renderer.draw_menu(&overlay) {
                    self.failure = Some(error.to_string());
                    event_loop.exit();
                }
                return;
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                if let (Some(position), Some(loaded)) = (self.cursor, &self.window)
                    && let Some(option) =
                        hud::launcher_hit(loaded.renderer.size(), position.x, position.y)
                {
                    self.option = option;
                    self.choose(option);
                }
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed
                    && !event.repeat
                    && !system_modifier(self.modifiers) =>
            {
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::Escape) => event_loop.exit(),
                    PhysicalKey::Code(KeyCode::ArrowUp) => {
                        self.option = (self.option + LABELS.len() - 1) % LABELS.len()
                    }
                    PhysicalKey::Code(KeyCode::ArrowDown) => {
                        self.option = (self.option + 1) % LABELS.len()
                    }
                    PhysicalKey::Code(KeyCode::ArrowLeft) => self.select_world(false),
                    PhysicalKey::Code(KeyCode::ArrowRight) => self.select_world(true),
                    PhysicalKey::Code(KeyCode::Enter) => self.choose(self.option),
                    PhysicalKey::Code(KeyCode::F12) => self.choose(SKIN_OPTION),
                    _ => {}
                }
            }
            _ => {}
        }
        if let Some(loaded) = &self.window
            && !event_loop.exiting()
        {
            loaded.window.request_redraw();
        }
    }
}

impl ApplicationHandler for Launcher {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() || self.session.is_some() {
            return;
        }
        match WindowState::open(event_loop, TITLE, false) {
            Ok(loaded) => {
                loaded.window.request_redraw();
                self.window = Some(loaded);
            }
            Err(error) => {
                self.failure = Some(error.to_string());
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(app) = &mut self.session {
            app.window_event(event_loop, id, event);
        } else {
            self.menu_event(event_loop, event);
        }
    }

    fn device_event(&mut self, event_loop: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        if let Some(app) = &mut self.session {
            app.device_event(event_loop, id, event);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(app) = &mut self.session else { return };
        app.about_to_wait(event_loop);
        if app.return_requested && app.input.actions.is_empty() && !event_loop.exiting() {
            app.return_requested = false;
            if app.save() {
                self.skin = app.animation.skin;
                let mut loaded = app.window.take().expect("session window is open");
                loaded.renderer.clear_world();
                loaded.window.set_title(TITLE);
                loaded.window.request_redraw();
                self.window = Some(loaded);
                self.audio = app.audio.take();
                if let Some(audio) = &mut self.audio {
                    audio.reset();
                    audio.music_context(false);
                }
                self.session = None;
                let selected = self.worlds[self.selected].clone();
                self.worlds = world_paths(Path::new("worlds"));
                self.selected = self
                    .worlds
                    .iter()
                    .position(|world| *world == selected)
                    .unwrap_or_default();
                event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
            }
        }
    }
}

fn world_paths(root: &Path) -> Vec<PathBuf> {
    let default = root.join("survival-p2.sqlite3");
    let mut paths: Vec<_> = root
        .read_dir()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("sqlite3"))
        })
        .filter(|path| path != &default)
        .collect();
    paths.sort();
    paths.insert(0, default);
    paths
}

pub(crate) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut launcher = Launcher::new();
    EventLoop::new()?.run_app(&mut launcher)?;
    if let Some(error) = launcher
        .failure
        .or_else(|| launcher.session.and_then(|app| app.failure))
    {
        return Err(error.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_world_directory_keeps_a_playable_default() {
        let root =
            std::env::temp_dir().join(format!("native-launcher-empty-{}", std::process::id()));
        assert_eq!(world_paths(&root), [root.join("survival-p2.sqlite3")]);
    }
}
