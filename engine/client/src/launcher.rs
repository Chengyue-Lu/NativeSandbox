use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::{DeviceEvent, DeviceId, ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, ModifiersState, PhysicalKey},
    window::WindowId,
};

use engine_store::{WORLD_NAME_LIMIT, WorldStore};

use crate::{
    App, Options, WindowState,
    audio::WorldAudio,
    catalog::Edit,
    hud,
    hud::world_menu::{self, Dialog, Field, Layout, PAGE_SIZE, Target, View},
    materials::PlayerSkin,
    open_world, player_skin, system_modifier,
};

pub(crate) mod worlds;
use worlds::{WorldEntry, remove_world, scan, stamp};

const SEED_LIMIT: usize = 48;
const DOUBLE_CLICK: Duration = Duration::from_millis(350);

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Screen {
    #[default]
    List,
    Create,
    Rename,
    Delete,
}

const TITLE: &str = "Native Sandbox · Survival Playtest";
const LAB_WORLD: &str = "worlds/runtime-lab.sqlite3";
const PLAY: usize = 0;
const NEXT_WORLD: usize = 6;
pub(crate) const SKIN_OPTION: usize = 7;
const CREATE: usize = 8;
const EXIT: usize = 10;

const DEVELOPER: &[(usize, &str)] = &[
    (0, "Play selected world"),
    (1, "Debug selected world"),
    (2, "Create survival world"),
    (3, "Open runtime lab"),
    (4, "Open courtyard"),
    (5, "Create geology world"),
    (NEXT_WORLD, "Next saved world"),
    (SKIN_OPTION, "Player skin"),
    (CREATE, "Create playtest world"),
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
    worlds: Vec<WorldEntry>,
    active_world: Option<PathBuf>,
    screen: Screen,
    name: Edit,
    seed: Edit,
    field: Field,
    composition: String,
    confirm_delete: bool,
    last_click: Option<(usize, Instant)>,
    selected: usize,
    first: usize,
    option: usize,
    skin: PlayerSkin,
    cursor: Option<PhysicalPosition<f64>>,
    notice: String,
    modifiers: ModifiersState,
    failure: Option<String>,
}

impl Launcher {
    fn new(developer: bool) -> Self {
        let video = crate::pause::Video::load();
        hud::set_gui_scale(video.gui_scale);
        let (worlds, notice) = match scan(Path::new(world_root(developer)), developer) {
            Ok(worlds) => (worlds, String::new()),
            Err(error) => {
                eprintln!("Could not list worlds: {error}");
                (Vec::new(), "无法读取世界列表".into())
            }
        };
        Self {
            window: None,
            session: None,
            audio: WorldAudio::open_reference(video.volumes),
            developer,
            worlds,
            active_world: None,
            screen: Screen::List,
            name: Edit::default(),
            seed: Edit::default(),
            field: Field::Name,
            composition: String::new(),
            confirm_delete: false,
            last_click: None,
            selected: 0,
            first: 0,
            option: PLAY,
            skin: PlayerSkin::Explorer,
            cursor: None,
            notice,
            modifiers: ModifiersState::empty(),
            failure: None,
        }
    }

    fn view(&self) -> View<'_> {
        View {
            worlds: &self.worlds,
            selected: self.selected,
            first: self.first,
            skin: self.skin.label(),
            notice: &self.notice,
            dialog: match self.screen {
                Screen::List => Dialog::None,
                Screen::Create | Screen::Rename => Dialog::Edit {
                    name: &self.name,
                    seed: (self.screen == Screen::Create).then_some(&self.seed),
                    focus: self.field,
                    composition: &self.composition,
                },
                Screen::Delete => Dialog::Delete {
                    name: self
                        .worlds
                        .get(self.selected)
                        .map_or("", |world| world.name.as_str()),
                    confirm_focused: self.confirm_delete,
                },
            },
        }
    }

    fn selected_world(&self) -> Option<&WorldEntry> {
        self.worlds.get(self.selected)
    }

    fn select_world(&mut self, index: usize) {
        self.selected = index.min(self.worlds.len().saturating_sub(1));
        self.first = self.selected / PAGE_SIZE * PAGE_SIZE;
        self.notice.clear();
    }

    fn refresh_worlds(&mut self, preferred: Option<&Path>) {
        match scan(Path::new(world_root(self.developer)), self.developer) {
            Ok(worlds) => {
                self.worlds = worlds;
                let index = preferred
                    .and_then(|path| self.worlds.iter().position(|world| world.path == path))
                    .unwrap_or(self.selected);
                self.select_world(index);
            }
            Err(error) => self.fail("无法刷新世界列表", &error),
        }
    }

    fn fail(&mut self, notice: &str, error: &dyn std::fmt::Display) {
        eprintln!("{notice}: {error}");
        self.notice = notice.into();
    }

    fn ime_rect(&self) -> Option<crate::catalog::Rect> {
        let size = self.window.as_ref()?.renderer.size();
        matches!(self.screen, Screen::Create | Screen::Rename)
            .then(|| Layout::new(size).field(self.field))
    }

    fn sync_ime(&self) {
        let Some(loaded) = &self.window else { return };
        let rect = self.ime_rect();
        loaded.window.set_ime_allowed(rect.is_some());
        if let Some([x, y, w, h]) = rect {
            loaded.window.set_ime_cursor_area(
                PhysicalPosition::new(x.round() as i32, y.round() as i32),
                PhysicalSize::new(w.round() as u32, h.round() as u32),
            );
        }
    }

    fn show(&mut self, screen: Screen) {
        self.screen = screen;
        self.field = Field::Name;
        self.confirm_delete = false;
        self.composition.clear();
        self.notice.clear();
        self.last_click = None;
        self.sync_ime();
    }

    fn focused_edit(&mut self) -> &mut Edit {
        match self.field {
            Field::Name => &mut self.name,
            Field::Seed => &mut self.seed,
        }
    }

    fn insert_text(&mut self, text: &str) {
        let limit = match self.field {
            Field::Name => WORLD_NAME_LIMIT,
            Field::Seed => SEED_LIMIT,
        };
        if self.focused_edit().insert_text(text, limit) {
            self.notice.clear();
        }
    }

    fn name_available(&self, name: &str, skip: Option<&Path>) -> bool {
        let folded = name.to_lowercase();
        !self
            .worlds
            .iter()
            .any(|world| Some(world.path.as_path()) != skip && world.name.to_lowercase() == folded)
    }

    fn start_create(&mut self) {
        let name = if self.name_available("新世界", None) {
            "新世界".to_owned()
        } else {
            (2..)
                .map(|n| format!("新世界 {n}"))
                .find(|name| self.name_available(name, None))
                .expect("finite set of existing names")
        };
        self.show(Screen::Create);
        self.name.set(name);
        self.name.all_selected = true;
        self.seed.set(String::new());
    }

    fn confirm(&mut self) {
        if self.screen == Screen::Delete {
            let Some(path) = self.selected_world().map(|world| world.path.clone()) else {
                return;
            };
            match remove_world(&path) {
                Ok(()) => {
                    self.show(Screen::List);
                    self.refresh_worlds(None);
                    self.notice = "世界已永久删除".into();
                }
                Err(error) => self.fail("无法删除世界，请检查存档是否被占用及删除权限。", &error),
            }
            return;
        }
        let name = self.name.text.trim().to_owned();
        if name.is_empty() {
            self.notice = "请输入世界名称".into();
            return;
        }
        let rename = self.screen == Screen::Rename;
        let path = if rename {
            self.selected_world().map(|world| world.path.clone())
        } else {
            None
        };
        if !self.name_available(&name, path.as_deref()) {
            self.notice = "已有同名世界，请换一个名称".into();
            return;
        }
        if rename {
            let Some(path) = path else { return };
            match WorldStore::rename(&path, &name) {
                Ok(()) => {
                    self.show(Screen::List);
                    self.refresh_worlds(Some(&path));
                    self.notice = "已保存世界名称".into();
                }
                Err(error) => self.fail("无法保存世界名称", &error),
            }
        } else if self.screen == Screen::Create {
            self.open(CREATE, Some(&name));
        }
    }

    fn handle_target(&mut self, target: Target, event_loop: &ActiveEventLoop) {
        if let Some(audio) = &mut self.audio {
            audio.button();
        }
        match target {
            Target::World(index) => {
                let double = self
                    .last_click
                    .is_some_and(|(id, at)| id == index && at.elapsed() < DOUBLE_CLICK);
                self.select_world(index);
                self.last_click = (!double).then(|| (index, Instant::now()));
                if double {
                    self.open(PLAY, None);
                }
            }
            Target::Previous | Target::Next => {
                let index = if target == Target::Previous {
                    if self.first == 0 {
                        return;
                    }
                    self.first.saturating_sub(PAGE_SIZE)
                } else {
                    let next = self.first + PAGE_SIZE;
                    if next >= self.worlds.len() {
                        return;
                    }
                    next
                };
                self.last_click = None;
                self.select_world(index);
            }
            Target::Play => self.open(PLAY, None),
            Target::Create => self.start_create(),
            Target::Rename => {
                if let Some(name) = self.selected_world().map(|world| world.name.clone()) {
                    self.show(Screen::Rename);
                    self.name.set(name);
                    self.name.all_selected = true;
                }
            }
            Target::Delete => {
                if self.selected_world().is_some() {
                    self.show(Screen::Delete);
                }
            }
            Target::Skin => {
                self.skin = self.skin.next(player_skin::steve_path().is_some(), false);
                self.notice.clear();
            }
            Target::Quit => event_loop.exit(),
            Target::Field(field) => {
                if self.field != field {
                    self.field = field;
                    self.composition.clear();
                }
                self.focused_edit().all_selected = false;
                self.sync_ime();
            }
            Target::Back => self.show(Screen::List),
            Target::Confirm => self.confirm(),
        }
    }

    fn choose_developer(&mut self, option: usize, event_loop: &ActiveEventLoop) {
        match option {
            CREATE => self.handle_target(Target::Create, event_loop),
            SKIN_OPTION => self.handle_target(Target::Skin, event_loop),
            EXIT => self.handle_target(Target::Quit, event_loop),
            NEXT_WORLD => {
                if !self.worlds.is_empty() {
                    self.select_world((self.selected + 1) % self.worlds.len());
                }
            }
            _ => {
                if let Some(audio) = &mut self.audio {
                    audio.button();
                }
                self.open(option, None);
            }
        }
    }

    fn open(&mut self, option: usize, new_name: Option<&str>) {
        let (world, seed, courtyard, runtime_lab, debug) = match option {
            0 | 1 => {
                let Some(world) = self.selected_world() else {
                    return;
                };
                if !self.developer && !world.path.is_file() {
                    self.refresh_worlds(None);
                    self.notice = "存档已被移动或删除，请重新选择世界".into();
                    return;
                }
                (world.path.clone(), None, false, false, option == 1)
            }
            2 | 5 | 8 => {
                let id = stamp();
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
                        if option == CREATE {
                            &self.seed.text
                        } else {
                            ""
                        },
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
            crate::font::begin_frame();
            let overlay = hud::entering_world(loaded.renderer.size(), 0.0);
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
            capture_water_panel: false,
            capture_water_flow: false,
            profile: None,
            profile_actions: None,
            profile_route: Default::default(),
            profile_window: Default::default(),
            benchmark_entry: None,
        };
        match open_world(options, false) {
            Ok(mut app) => {
                if let Some(name) = new_name {
                    let initialized = app
                        .store
                        .set_display_name(name)
                        .and_then(|()| app.store.save(&app.game).map(|_| ()));
                    if let Err(error) = initialized {
                        self.fail("无法保存新世界", &error);
                        return;
                    }
                }
                self.show(Screen::List);
                let loaded = self.window.take().expect("launcher window is open");
                loaded.window.set_ime_allowed(false);
                app.attach(loaded);
                app.return_to_launcher = true;
                if !self.developer {
                    app.enter_player_world(video, new_name.is_some());
                }
                app.audio = self.audio.take();
                if let Some(audio) = &mut app.audio {
                    audio.set_volumes(app.video.volumes);
                    audio.music_context(app.game.survival().is_some());
                }
                self.active_world = Some(world);
                self.session = Some(app);
            }
            Err(error) => {
                self.fail(
                    if new_name.is_some() {
                        "无法创建世界"
                    } else {
                        "无法读取该世界，请检查存档或选择其他世界。"
                    },
                    &error,
                );
            }
        }
    }

    fn menu_key(&mut self, key: KeyCode, text: Option<&str>, event_loop: &ActiveEventLoop) {
        if self.modifiers.alt_key() || self.modifiers.super_key() {
            return;
        }
        if matches!(self.screen, Screen::Create | Screen::Rename) {
            if self.modifiers.control_key() {
                match key {
                    KeyCode::KeyA => self.focused_edit().all_selected = true,
                    KeyCode::KeyV => {
                        #[cfg(windows)]
                        if let Ok(text) = clipboard_win::get_clipboard::<String, _>(
                            clipboard_win::formats::Unicode,
                        ) {
                            self.insert_text(&text);
                        }
                    }
                    _ => (),
                }
                return;
            }
            if !self.composition.is_empty() {
                return;
            }
            match key {
                KeyCode::Escape => self.show(Screen::List),
                KeyCode::Tab if self.screen == Screen::Create => {
                    self.handle_target(
                        Target::Field(if self.field == Field::Name {
                            Field::Seed
                        } else {
                            Field::Name
                        }),
                        event_loop,
                    );
                }
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    self.handle_target(Target::Confirm, event_loop)
                }
                KeyCode::Backspace
                | KeyCode::Delete
                | KeyCode::ArrowLeft
                | KeyCode::ArrowRight
                | KeyCode::Home
                | KeyCode::End => {
                    if self.focused_edit().key(key) {
                        self.notice.clear();
                    }
                }
                _ => {
                    if let Some(text) = text {
                        self.insert_text(text);
                    } else if self.field == Field::Seed
                        && !self.modifiers.shift_key()
                        && let Some(digit) = physical_seed_digit(PhysicalKey::Code(key))
                    {
                        self.insert_text(digit.encode_utf8(&mut [0; 4]));
                    }
                }
            }
            return;
        }
        if system_modifier(self.modifiers) {
            return;
        }
        if self.screen == Screen::Delete {
            match key {
                KeyCode::Escape => self.show(Screen::List),
                KeyCode::Tab => self.confirm_delete = !self.confirm_delete,
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    self.handle_target(
                        if self.confirm_delete {
                            Target::Confirm
                        } else {
                            Target::Back
                        },
                        event_loop,
                    );
                }
                _ => (),
            }
            return;
        }
        if self.developer {
            let row = DEVELOPER
                .iter()
                .position(|&(id, _)| id == self.option)
                .unwrap_or_default();
            match key {
                KeyCode::ArrowUp => {
                    self.option = DEVELOPER[(row + DEVELOPER.len() - 1) % DEVELOPER.len()].0
                }
                KeyCode::ArrowDown => self.option = DEVELOPER[(row + 1) % DEVELOPER.len()].0,
                KeyCode::ArrowLeft => self.select_world(self.selected.saturating_sub(1)),
                KeyCode::ArrowRight => self.select_world(self.selected + 1),
                KeyCode::F12 => self.choose_developer(SKIN_OPTION, event_loop),
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    self.choose_developer(self.option, event_loop)
                }
                _ => (),
            }
        } else {
            self.last_click = None;
            match key {
                KeyCode::ArrowUp => self.select_world(self.selected.saturating_sub(1)),
                KeyCode::ArrowDown => self.select_world(self.selected + 1),
                KeyCode::PageUp => self.handle_target(Target::Previous, event_loop),
                KeyCode::PageDown => self.handle_target(Target::Next, event_loop),
                KeyCode::F2 => self.handle_target(Target::Rename, event_loop),
                KeyCode::Delete => self.handle_target(Target::Delete, event_loop),
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    self.handle_target(
                        if self.worlds.is_empty() {
                            Target::Create
                        } else {
                            Target::Play
                        },
                        event_loop,
                    );
                }
                _ => (),
            }
        }
    }

    fn menu_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        let released_at = self
            .window
            .as_mut()
            .and_then(|loaded| {
                loaded
                    .buttons
                    .handle(&event, self.cursor, self.modifiers.shift_key())
            })
            .map(|press| press.origin);
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::CursorMoved { position, .. } => self.cursor = Some(position),
            WindowEvent::CursorLeft { .. } => self.cursor = None,
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::Focused(false) => {
                self.modifiers = ModifiersState::empty();
                self.last_click = None;
                self.composition.clear();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(loaded) = &mut self.window {
                    loaded.window_resized();
                    loaded.window.request_redraw();
                }
                self.cursor = None;
                self.last_click = None;
                self.sync_ime();
            }
            WindowEvent::RedrawRequested => {
                if self.window.as_mut().is_some_and(WindowState::sync_layout) {
                    self.cursor = None;
                    self.last_click = None;
                    self.sync_ime();
                }
                let Some(size) = self.window.as_ref().map(|loaded| loaded.renderer.size()) else {
                    return;
                };
                let now = std::time::Instant::now();
                if let Some(loaded) = &self.window {
                    loaded.buttons.paint(now, self.cursor);
                }
                crate::font::begin_frame();
                let overlay = if self.developer && self.screen == Screen::List {
                    let name = self
                        .selected_world()
                        .map_or("", |world| world.name.as_str());
                    hud::launcher(size, name, DEVELOPER, self.option, &self.notice, self.skin)
                } else {
                    world_menu::draw(size, &self.view(), self.cursor)
                };
                if let Some(loaded) = &mut self.window
                    && let Err(error) = loaded.renderer.draw_menu(&overlay)
                {
                    self.failure = Some(error.to_string());
                    event_loop.exit();
                }
                return;
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                if let (Some(origin), Some(position), Some(loaded)) =
                    (released_at, self.cursor, &self.window)
                {
                    let size = loaded.renderer.size();
                    if self.developer && self.screen == Screen::List {
                        if let Some(option) =
                            hud::launcher_hit(size, DEVELOPER, position.x, position.y)
                            && hud::launcher_hit(size, DEVELOPER, origin.x, origin.y)
                                == Some(option)
                        {
                            self.option = option;
                            self.choose_developer(option, event_loop);
                        }
                    } else {
                        let layout = Layout::new(size);
                        let view = self.view();
                        if let Some(target) = layout.target_at(&view, position)
                            && layout.target_at(&view, origin) == Some(target)
                        {
                            self.handle_target(target, event_loop);
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. }
                if !self.developer && self.screen == Screen::List =>
            {
                if let (Some(position), Some(loaded)) = (self.cursor, &self.window)
                    && Layout::new(loaded.renderer.size()).over_list(position)
                {
                    let y = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => p.y as f32,
                    };
                    if y != 0.0 {
                        self.handle_target(
                            if y > 0.0 {
                                Target::Previous
                            } else {
                                Target::Next
                            },
                            event_loop,
                        );
                    }
                }
            }
            WindowEvent::Ime(ime) if matches!(self.screen, Screen::Create | Screen::Rename) => {
                match ime {
                    Ime::Preedit(text, _) => self.composition = text.chars().take(96).collect(),
                    Ime::Commit(text) => {
                        self.composition.clear();
                        self.insert_text(&text);
                    }
                    Ime::Disabled => self.composition.clear(),
                    Ime::Enabled => (),
                }
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                if let PhysicalKey::Code(key) = event.physical_key {
                    self.menu_key(key, event.text.as_deref(), event_loop);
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
    fn new_events(&mut self, _: &ActiveEventLoop, cause: winit::event::StartCause) {
        if self.session.is_none()
            && matches!(cause, winit::event::StartCause::ResumeTimeReached { .. })
            && let Some(loaded) = &self.window
        {
            loaded.window.request_redraw();
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() || self.session.is_some() {
            return;
        }
        match WindowState::open(
            event_loop,
            TITLE,
            false,
            Default::default(),
            crate::pause::Video::load().fullscreen,
        ) {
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
        let Some(app) = &mut self.session else {
            if let Some(loaded) = &mut self.window {
                let now = Instant::now();
                loaded.settle_resize(now);
                let wake = loaded
                    .resize_due
                    .into_iter()
                    .chain(loaded.buttons.animation_deadline(now))
                    .min();
                event_loop.set_control_flow(wake.map_or(
                    winit::event_loop::ControlFlow::Wait,
                    winit::event_loop::ControlFlow::WaitUntil,
                ));
            }
            return;
        };
        app.about_to_wait(event_loop);
        if app.return_requested && app.input.actions.is_empty() && !event_loop.exiting() {
            app.return_requested = false;
            if app.save() {
                self.skin = app.animation.skin;
                let mut loaded = app.window.take().expect("session window is open");
                loaded.buttons.reset();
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
                self.refresh_worlds(selected.as_deref());
                self.option = PLAY;
                self.cursor = None;
                event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
            }
        }
    }
}

fn world_root(developer: bool) -> &'static str {
    if developer { "worlds" } else { "worlds/demo" }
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
            scan(&root, true).unwrap()[0].path,
            root.join("survival-p2.sqlite3")
        );
        assert!(scan(&root, false).unwrap().is_empty());
    }

    #[test]
    fn rename_preserves_world_data_and_delete_only_removes_the_selected_closed_save() {
        let root = std::env::temp_dir().join(format!(
            "native-world-menu-{}-{}",
            std::process::id(),
            stamp().as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("cabin.sqlite3");
        let other = root.join("other.sqlite3");
        let mut store = WorldStore::open(&path).unwrap();
        let game = engine_core::Game::courtyard();
        store.set_display_name("河边营地").unwrap();
        store.save(&game).unwrap();
        WorldStore::open(&other).unwrap().save(&game).unwrap();
        assert!(remove_world(&path).is_err());
        assert!(path.exists());
        drop(store);

        assert!(WorldStore::rename(&path, "  ").is_err());
        WorldStore::rename(&path, "  林间营地  ").unwrap();
        assert_eq!(
            WorldStore::display_name(&path).unwrap().as_deref(),
            Some("林间营地")
        );
        let mut reopened = WorldStore::open(&path).unwrap();
        assert_eq!(
            reopened.load().unwrap().unwrap().snapshot(),
            game.snapshot()
        );
        drop(reopened);

        remove_world(&path).unwrap();
        assert!(!path.exists());
        let worlds = scan(&root, false).unwrap();
        assert_eq!(worlds.len(), 1);
        assert_eq!(worlds[0].path, other);
        remove_world(&other).unwrap();
        std::fs::remove_dir(root).unwrap();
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
