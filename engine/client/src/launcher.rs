use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use winit::{
    application::ApplicationHandler,
    dpi::PhysicalPosition,
    event::{DeviceEvent, DeviceId, ElementState, Ime, MouseButton, WindowEvent},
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
const PLAY: usize = 0;
const NEXT_WORLD: usize = 6;
pub(crate) const SKIN_OPTION: usize = 7;
const CREATE: usize = 8;
const BACK: usize = 9;
const EXIT: usize = 10;

const DEMO_EMPTY: &[(usize, &str)] = &[
    (CREATE, "创建世界"),
    (SKIN_OPTION, "皮肤"),
    (EXIT, "退出游戏"),
];
const DEMO_WORLDS: &[(usize, &str)] = &[
    (PLAY, "进入所选世界"),
    (CREATE, "创建世界"),
    (NEXT_WORLD, "切换存档"),
    (SKIN_OPTION, "皮肤"),
    (EXIT, "退出游戏"),
];
const CREATE_ROWS: &[(usize, &str)] = &[(CREATE, "创建并进入"), (BACK, "返回")];
const DEVELOPER: &[(usize, &str)] = &[
    (0, "Play selected world"),
    (1, "Debug selected world"),
    (2, "Create survival world"),
    (3, "Open runtime lab"),
    (4, "Open courtyard"),
    (5, "Create geology world"),
    (NEXT_WORLD, "Next saved world"),
    (SKIN_OPTION, "Player skin"),
    (CREATE, "Create Stone Age world"),
    (EXIT, "Quit"),
];

fn physical_seed_digit(key: PhysicalKey) -> Option<char> {
    Some(match key {
        PhysicalKey::Code(KeyCode::Digit0) => '0',
        PhysicalKey::Code(KeyCode::Digit1) => '1',
        PhysicalKey::Code(KeyCode::Digit2) => '2',
        PhysicalKey::Code(KeyCode::Digit3) => '3',
        PhysicalKey::Code(KeyCode::Digit4) => '4',
        PhysicalKey::Code(KeyCode::Digit5) => '5',
        PhysicalKey::Code(KeyCode::Digit6) => '6',
        PhysicalKey::Code(KeyCode::Digit7) => '7',
        PhysicalKey::Code(KeyCode::Digit8) => '8',
        PhysicalKey::Code(KeyCode::Digit9) => '9',
        _ => return None,
    })
}

fn world_seed(text: &str, random: u64) -> u64 {
    let text = text.trim();
    if text.is_empty() {
        return random;
    }
    if let Ok(seed) = text.parse::<i64>() {
        return seed as u64;
    }
    if let Ok(seed) = text.parse::<u64>() {
        return seed;
    }
    text.encode_utf16().fold(0_i32, |hash, unit| {
        hash.wrapping_mul(31).wrapping_add(i32::from(unit))
    }) as i64 as u64
}

struct Launcher {
    window: Option<WindowState>,
    session: Option<App>,
    audio: Option<WorldAudio>,
    developer: bool,
    worlds: Vec<PathBuf>,
    active_world: Option<PathBuf>,
    seed_input: Option<String>,
    selected: usize,
    option: usize,
    skin: PlayerSkin,
    cursor: Option<PhysicalPosition<f64>>,
    notice: String,
    modifiers: ModifiersState,
    failure: Option<String>,
}

impl Launcher {
    fn new(developer: bool) -> Self {
        let worlds = world_paths(developer);
        let initial = if worlds.is_empty() { CREATE } else { PLAY };
        Self {
            window: None,
            session: None,
            audio: WorldAudio::open_reference(),
            developer,
            worlds,
            active_world: None,
            seed_input: None,
            selected: 0,
            option: initial,
            skin: PlayerSkin::Explorer,
            cursor: None,
            notice: String::new(),
            modifiers: ModifiersState::empty(),
            failure: None,
        }
    }

    fn rows(&self) -> &'static [(usize, &'static str)] {
        if self.seed_input.is_some() {
            CREATE_ROWS
        } else if self.developer {
            DEVELOPER
        } else if self.worlds.is_empty() {
            DEMO_EMPTY
        } else {
            DEMO_WORLDS
        }
    }

    fn edit_seed(&mut self, text: &str) {
        if let Some(seed) = &mut self.seed_input {
            let spare = 48_usize.saturating_sub(seed.chars().count());
            seed.extend(text.chars().filter(|ch| !ch.is_control()).take(spare));
        }
    }

    fn show_seed_form(&mut self, open: bool) {
        self.seed_input = open.then(String::new);
        self.option = CREATE;
        self.notice.clear();
        if let Some(loaded) = &self.window {
            loaded.window.set_ime_allowed(open);
        }
    }

    fn select_world(&mut self, forward: bool) {
        let count = self.worlds.len();
        if count == 0 {
            return;
        }
        self.selected = (self.selected + if forward { 1 } else { count - 1 }) % count;
        self.notice.clear();
    }

    fn choose(&mut self, option: usize, event_loop: &ActiveEventLoop) {
        if option == EXIT {
            event_loop.exit();
            return;
        }
        if let Some(audio) = &mut self.audio {
            audio.button();
        }
        if option == SKIN_OPTION {
            self.skin = self.skin.next(player_skin::steve_path().is_some(), false);
            self.notice.clear();
            return;
        }
        if option == BACK {
            self.show_seed_form(false);
            return;
        }
        if option == CREATE && self.seed_input.is_none() {
            self.show_seed_form(true);
            return;
        }
        if option == NEXT_WORLD {
            self.select_world(true);
            return;
        }
        let (world, seed, courtyard, runtime_lab, debug) = match option {
            0 | 1 => (
                self.worlds
                    .get(self.selected)
                    .expect("selected saved world")
                    .clone(),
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
                    "{}/{}-{}-{}.sqlite3",
                    world_root(self.developer),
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
                    Some(world_seed(
                        self.seed_input.as_deref().unwrap_or_default(),
                        id.as_nanos() as u64,
                    )),
                    false,
                    false,
                    option == 5,
                )
            }
            3 => (LAB_WORLD.into(), None, false, true, true),
            4 => ("worlds/courtyard.sqlite3".into(), None, true, false, false),
            _ => return,
        };
        let video = crate::pause::Video::load();
        if !self.developer
            && let Some(loaded) = &mut self.window
        {
            let overlay = hud::entering_world(loaded.renderer.size(), None);
            if let Err(error) = loaded.renderer.draw_menu(&overlay) {
                self.notice = error.to_string();
                return;
            }
        }
        let options = Options {
            world: world.clone(),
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
            render_radius: if self.developer {
                crate::view::DEFAULT_RADIUS
            } else {
                video.radius
            },
            view_radius: None,
            frame_interval: if self.developer {
                crate::FRAME_INTERVAL
            } else {
                video.interval()
            },
            vsync: false,
            flat_lighting: !self.developer && video.flat,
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
                loaded.window.set_ime_allowed(false);
                app.attach(loaded);
                app.return_to_launcher = true;
                if !self.developer {
                    app.enter_player_world(video);
                }
                app.audio = self.audio.take();
                if let Some(audio) = &mut app.audio {
                    audio.music_context(app.game.survival().is_some());
                }
                self.show_seed_form(false);
                self.active_world = Some(world);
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
                let rows = self.rows();
                let Some(loaded) = &mut self.window else {
                    return;
                };
                let world = self
                    .worlds
                    .get(self.selected)
                    .and_then(|path| path.file_stem())
                    .map(|name| name.to_string_lossy())
                    .unwrap_or_default();
                let overlay = hud::launcher(
                    loaded.renderer.size(),
                    &world,
                    rows,
                    self.seed_input.as_deref(),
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
                    && let Some(option) = hud::launcher_hit(
                        loaded.renderer.size(),
                        self.rows(),
                        self.seed_input.is_some(),
                        position.x,
                        position.y,
                    )
                {
                    self.option = option;
                    self.choose(option, event_loop);
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.edit_seed(&text),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed
                    && !event.repeat
                    && !system_modifier(self.modifiers) =>
            {
                let rows = self.rows();
                let row = rows
                    .iter()
                    .position(|&(id, _)| id == self.option)
                    .unwrap_or_default();
                match event.physical_key {
                    PhysicalKey::Code(KeyCode::Escape) if self.seed_input.is_some() => {
                        self.show_seed_form(false)
                    }
                    PhysicalKey::Code(KeyCode::Escape) => (),
                    PhysicalKey::Code(KeyCode::ArrowUp) => {
                        self.option = rows[(row + rows.len() - 1) % rows.len()].0
                    }
                    PhysicalKey::Code(KeyCode::ArrowDown) => {
                        self.option = rows[(row + 1) % rows.len()].0
                    }
                    PhysicalKey::Code(KeyCode::ArrowLeft) if self.seed_input.is_none() => {
                        self.select_world(false)
                    }
                    PhysicalKey::Code(KeyCode::ArrowRight) if self.seed_input.is_none() => {
                        self.select_world(true)
                    }
                    PhysicalKey::Code(KeyCode::Enter) => self.choose(self.option, event_loop),
                    PhysicalKey::Code(KeyCode::F12) if self.seed_input.is_none() => {
                        self.choose(SKIN_OPTION, event_loop)
                    }
                    PhysicalKey::Code(KeyCode::Backspace) if self.seed_input.is_some() => {
                        self.seed_input.as_mut().unwrap().pop();
                    }
                    _ => {
                        if let Some(digit) = physical_seed_digit(event.physical_key)
                            && !self.modifiers.shift_key()
                            && let Some(seed) = &mut self.seed_input
                        {
                            if seed.chars().count() < 48 {
                                seed.push(digit);
                            }
                        } else if let Some(text) = event.text.as_ref() {
                            self.edit_seed(text);
                        }
                    }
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
                let selected = self.active_world.take();
                self.worlds = world_paths(self.developer);
                self.selected = self
                    .worlds
                    .iter()
                    .position(|world| Some(world) == selected.as_ref())
                    .unwrap_or_default();
                self.option = if self.worlds.is_empty() { CREATE } else { PLAY };
                event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
            }
        }
    }
}

fn world_root(developer: bool) -> &'static str {
    if developer { "worlds" } else { "worlds/demo" }
}

fn world_paths(developer: bool) -> Vec<PathBuf> {
    saved_worlds(Path::new(world_root(developer)), developer)
}

fn saved_worlds(root: &Path, developer: bool) -> Vec<PathBuf> {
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
                .is_some_and(|ext| ext.eq_ignore_ascii_case("sqlite3"))
        })
        .filter(|path| !developer || path != &default)
        .collect();
    paths.sort();
    if developer {
        paths.insert(0, default);
    }
    paths
}

pub(crate) fn run(developer: bool) -> Result<(), Box<dyn std::error::Error>> {
    let mut launcher = Launcher::new(developer);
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
        assert_eq!(
            saved_worlds(&root, true),
            [root.join("survival-p2.sqlite3")]
        );
        assert!(saved_worlds(&root, false).is_empty());
    }

    #[test]
    fn demo_seeds_accept_numbers_text_and_random() {
        assert_eq!(world_seed(" 1122 ", 9), 1122);
        assert_eq!(world_seed("-1", 9), u64::MAX);
        assert_eq!(world_seed("  ", 123), 123);
        assert_eq!(world_seed("river", 1), world_seed("river", 2));
        assert_ne!(world_seed("river", 1), world_seed("forest", 1));
    }
}
