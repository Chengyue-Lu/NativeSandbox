use std::{
    collections::BTreeMap,
    error::Error,
    fs::File,
    io::Cursor,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use engine_core::{
    AnimalKind, AnimalSound, BlockPosition, BlockState, DamageKind, DenseSection, Player, SoundCue,
    Survival, World, WorldSound,
    content::{FIRE, FluidKind, LAST_BLOCK, is_leaves, is_solid},
};
use rodio::{
    Decoder, DeviceSinkBuilder, MixerDeviceSink, Player as AudioPlayer, Source,
    buffer::SamplesBuffer,
    mixer::{Mixer, mixer},
    source::Zero,
};
use serde::{Deserialize, Serialize};

const DISTANCE_MULTIPLIER: f32 = 0.6;
const WATER_LOOP: &str = "ambient.underwater.loop";
const MUSIC_GAIN: f32 = 0.35;
const WORLD_SOUND_RADIUS: f32 = 16.0;
const COOKING_PLACE: &str = "sandbox.cooking_place";
const DRINK: &str = "entity.generic.drink";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum VolumeChannel {
    Master,
    Music,
    Ambience,
    Blocks,
    Player,
    Animals,
    Interface,
}

impl VolumeChannel {
    pub const ALL: [Self; 7] = [
        Self::Master,
        Self::Music,
        Self::Ambience,
        Self::Blocks,
        Self::Player,
        Self::Animals,
        Self::Interface,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Master => "主音量",
            Self::Music => "背景音乐",
            Self::Ambience => "环境音效",
            Self::Blocks => "方块与装置",
            Self::Player => "玩家音效",
            Self::Animals => "生物音效",
            Self::Interface => "界面提示",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Volumes {
    master: u8,
    music: u8,
    ambience: u8,
    blocks: u8,
    player: u8,
    animals: u8,
    interface: u8,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            master: 100,
            music: 100,
            ambience: 100,
            blocks: 100,
            player: 100,
            animals: 100,
            interface: 100,
        }
    }
}

impl Volumes {
    pub fn level(self, channel: VolumeChannel) -> u8 {
        match channel {
            VolumeChannel::Master => self.master,
            VolumeChannel::Music => self.music,
            VolumeChannel::Ambience => self.ambience,
            VolumeChannel::Blocks => self.blocks,
            VolumeChannel::Player => self.player,
            VolumeChannel::Animals => self.animals,
            VolumeChannel::Interface => self.interface,
        }
    }

    pub fn set(&mut self, channel: VolumeChannel, level: u8) {
        let level = level.min(100);
        match channel {
            VolumeChannel::Master => self.master = level,
            VolumeChannel::Music => self.music = level,
            VolumeChannel::Ambience => self.ambience = level,
            VolumeChannel::Blocks => self.blocks = level,
            VolumeChannel::Player => self.player = level,
            VolumeChannel::Animals => self.animals = level,
            VolumeChannel::Interface => self.interface = level,
        }
    }

    pub fn clamp(&mut self) {
        for channel in VolumeChannel::ALL {
            self.set(channel, self.level(channel));
        }
    }

    fn gain(self, channel: VolumeChannel) -> f32 {
        f32::from(self.master) * f32::from(self.level(channel)) / 10_000.0
    }
}

struct AudioBus {
    input: Mixer,
    volume: AudioPlayer,
}

impl AudioBus {
    fn connect(device: &Mixer, channels: rodio::ChannelCount, rate: rodio::SampleRate) -> Self {
        let (input, output) = mixer(channels, rate);
        // Keep the category source attached even between clips.
        input.add(Zero::new(channels, rate));
        let volume = AudioPlayer::connect_new(device);
        volume.append(output);
        Self { input, volume }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockCue {
    Step,
    Land,
    Hit,
    Break,
    Place,
}

#[derive(Deserialize)]
struct BlockSounds {
    volume: f32,
    pitch: f32,
    step: String,
    fall: String,
    hit: String,
    #[serde(rename = "break")]
    broken: String,
    place: String,
}

impl BlockSounds {
    fn cue(&self, cue: BlockCue) -> (&str, f32, f32) {
        match cue {
            BlockCue::Step => (&self.step, self.volume * 0.15, self.pitch),
            BlockCue::Land => (&self.fall, self.volume * 0.5, self.pitch * 0.75),
            BlockCue::Hit => (&self.hit, (self.volume + 1.0) / 8.0, self.pitch * 0.5),
            BlockCue::Break => (&self.broken, (self.volume + 1.0) / 2.0, self.pitch * 0.8),
            BlockCue::Place => (&self.place, (self.volume + 1.0) / 2.0, self.pitch * 0.8),
        }
    }
}

#[derive(Deserialize)]
struct Variant {
    sample: usize,
    weight: u32,
    volume: f32,
    pitch: f32,
}

#[derive(Default, Deserialize)]
struct Manifest {
    samples: Vec<String>,
    blocks: BTreeMap<String, BlockSounds>,
    events: BTreeMap<String, Vec<Variant>>,
    #[serde(default)]
    music: Vec<MusicTrack>,
}

#[derive(Deserialize)]
struct MusicTrack {
    file: String,
    weight: u32,
    volume: f32,
}

struct Music {
    directory: PathBuf,
    tracks: Vec<MusicTrack>,
    player: AudioPlayer,
    next: Option<Instant>,
    previous: Option<usize>,
}

fn sound_object_name(name: &str) -> bool {
    name.strip_suffix(".ogg")
        .is_some_and(|hash| hash.len() == 40 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn distance_squared(position: BlockPosition, listener: [f32; 3]) -> f32 {
    position
        .0
        .into_iter()
        .zip(listener)
        .map(|(cell, eye)| (cell as f32 + 0.5 - eye).powi(2))
        .sum()
}

fn animal_event_id(kind: AnimalKind, event: AnimalSound) -> String {
    let kind = match kind {
        AnimalKind::Cow => "cow",
        AnimalKind::Sheep => "sheep",
        AnimalKind::Pig => "pig",
        AnimalKind::Chicken => "chicken",
        AnimalKind::Fish => "salmon",
    };
    let event = match event {
        AnimalSound::Ambient => "ambient",
        AnimalSound::Step => "step",
        AnimalSound::Hurt => "hurt",
        AnimalSound::Death => "death",
        AnimalSound::Milk => "milk",
        AnimalSound::Shear => "shear",
        AnimalSound::Egg => "egg",
        AnimalSound::Flop => "flop",
        AnimalSound::Graze => return "block.grass.break".into(),
    };
    format!("entity.{kind}.{event}")
}

fn world_gain(distance_squared: f32) -> f32 {
    (1.0 - distance_squared.sqrt() / WORLD_SOUND_RADIUS).max(0.0)
}

#[derive(Default)]
struct Gait {
    distance: f32,
}

impl Gait {
    fn advance_distance(&mut self, horizontal: f32) -> bool {
        self.distance += horizontal * DISTANCE_MULTIPLIER;
        if self.distance >= 1.0 {
            self.distance %= 1.0;
            true
        } else {
            false
        }
    }

    fn advance(
        &mut self,
        previous: Player,
        player: Player,
        world: &World<DenseSection>,
    ) -> Option<(BlockCue, BlockState)> {
        if player.vertical_speed != 0.0 || player.feet_fluid(world).is_some() {
            return None;
        }
        let (_, state) = player.supporting_block(world)?;
        if previous.vertical_speed < 0.0 && player.feet[1] <= previous.feet[1] {
            self.distance = 0.0;
            return Some((BlockCue::Land, state));
        }
        let dx = player.feet[0] - previous.feet[0];
        let dz = player.feet[2] - previous.feet[2];
        self.advance_distance(dx.hypot(dz))
            .then_some((BlockCue::Step, state))
    }
}

pub struct WorldAudio {
    _device: MixerDeviceSink,
    buses: [AudioBus; VolumeChannel::ALL.len() - 1],
    samples: Vec<SamplesBuffer>,
    blocks: Vec<Option<BlockSounds>>,
    events: BTreeMap<String, Vec<Variant>>,
    gait: Gait,
    water_state: Option<(bool, bool)>,
    ambience: Option<AudioPlayer>,
    nearby_voices: [AudioPlayer; 3],
    nearby_wait: u8,
    last_reaction: [Option<Instant>; 2],
    music: Option<Music>,
    water_fade: u8,
    random: u64,
}

impl WorldAudio {
    pub fn open_reference(volumes: Volumes) -> Option<Self> {
        let local = [std::env::current_exe().ok(), std::env::current_dir().ok()]
            .into_iter()
            .flatten()
            .find_map(|root| {
                root.ancestors()
                    .map(|dir| dir.join("target/reference-assets/world-audio"))
                    .find(|dir| dir.join("manifest.json").is_file())
            });
        let path = local.or_else(|| {
            [std::env::current_exe().ok(), std::env::current_dir().ok()]
                .into_iter()
                .flatten()
                .find_map(|root| {
                    root.ancestors()
                        .map(|dir| dir.join("references/minecraft-26.3/assets/world-audio"))
                        .find(|dir| dir.join("manifest.json").is_file())
                })
        });
        if let Some(path) = &path {
            match Self::open(Some(path), volumes) {
                Ok(audio) => return Some(audio),
                Err(error) => eprintln!("Reference audio unavailable: {error}"),
            }
        }
        Self::open(None, volumes)
            .map_err(|error| eprintln!("World audio unavailable: {error}"))
            .ok()
    }

    fn open(path: Option<&Path>, volumes: Volumes) -> Result<Self, Box<dyn Error>> {
        let mut manifest: Manifest = match path {
            Some(path) => serde_json::from_reader(File::open(path.join("manifest.json"))?)?,
            None => Manifest::default(),
        };
        let directory = path.unwrap_or_else(|| Path::new(""));

        let mut samples = Vec::with_capacity(manifest.samples.len());
        for name in &manifest.samples {
            if !sound_object_name(name) {
                return Err("invalid local sound object name".into());
            }
            let file = File::open(directory.join(name))?;
            if file.metadata()?.len() > 1024 * 1024 {
                return Err("sound clip exceeds 1 MiB".into());
            }
            let source = Decoder::try_from(file)?;
            let channels = source.channels();
            let sample_rate = source.sample_rate();
            let pcm: Vec<_> = source.take_duration(Duration::from_secs(120)).collect();
            if pcm.is_empty() {
                return Err("sound clip contains no audio".into());
            }
            samples.push(SamplesBuffer::new(channels, sample_rate, pcm));
        }
        let mut register = |event: &str, bytes: &'static [u8]| -> Result<(), Box<dyn Error>> {
            if manifest.events.contains_key(event) {
                return Ok(());
            }
            let cue = Decoder::try_from(Cursor::new(bytes))?;
            let sample = samples.len();
            samples.push(SamplesBuffer::new(
                cue.channels(),
                cue.sample_rate(),
                cue.take_duration(Duration::from_secs(120))
                    .collect::<Vec<_>>(),
            ));
            manifest.events.insert(
                event.into(),
                vec![Variant {
                    sample,
                    weight: 1,
                    volume: 1.0,
                    pitch: 1.0,
                }],
            );
            Ok(())
        };
        register(
            COOKING_PLACE,
            visual_bytes!("engine/audio/cooking-place.ogg"),
        )?;
        #[cfg(has_drink_audio)]
        if let Err(error) = register(DRINK, include_bytes!(env!("DRINK_AUDIO"))) {
            eprintln!("Drinking sound unavailable: {error}");
        }
        let mut blocks: Vec<_> = (0..=LAST_BLOCK).map(|_| None).collect();
        for (name, sounds) in manifest.blocks {
            // The 26.3 reference pack predates the stone chest. Keep its
            // sound key local to the importer, outside the game registry.
            let state = match name.as_str() {
                "sandbox:output_bin" => engine_core::content::STONE_BOUND_CHEST,
                _ => engine_core::block_state(&name)
                    .ok_or_else(|| format!("unknown sound block {name}"))?,
            };
            blocks[state as usize] = Some(sounds);
        }
        let mut device = DeviceSinkBuilder::from_default_device()
            .and_then(|builder| {
                builder
                    .with_buffer_size(rodio::cpal::BufferSize::Fixed(1024))
                    .open_stream()
            })
            .or_else(|_| DeviceSinkBuilder::open_default_sink())?;
        device.log_on_drop(false);
        let buses: [_; VolumeChannel::ALL.len() - 1] = std::array::from_fn(|_| {
            AudioBus::connect(
                device.mixer(),
                device.config().channel_count(),
                device.config().sample_rate(),
            )
        });
        let tracks: Vec<_> = manifest
            .music
            .into_iter()
            .filter(|track| track.weight != 0 && sound_object_name(&track.file))
            .collect();
        let music = (!tracks.is_empty()).then(|| Music {
            directory: directory.to_owned(),
            tracks,
            player: AudioPlayer::connect_new(&buses[VolumeChannel::Music as usize - 1].input),
            next: Some(Instant::now() + Duration::from_secs(3)),
            previous: None,
        });
        let nearby_voices = std::array::from_fn(|_| {
            AudioPlayer::connect_new(&buses[VolumeChannel::Ambience as usize - 1].input)
        });
        let audio = Self {
            _device: device,
            buses,
            samples,
            blocks,
            events: manifest.events,
            gait: Gait::default(),
            water_state: None,
            ambience: None,
            nearby_voices,
            nearby_wait: 5,
            last_reaction: [None; 2],
            music,
            water_fade: 0,
            random: 1_122_263,
        };
        audio.set_volumes(volumes);
        Ok(audio)
    }

    fn bus(&self, channel: VolumeChannel) -> &Mixer {
        &self.buses[channel as usize - 1].input
    }

    pub(crate) fn set_volumes(&self, volumes: Volumes) {
        for (&channel, bus) in VolumeChannel::ALL[1..].iter().zip(&self.buses) {
            bus.volume.set_volume(volumes.gain(channel));
        }
    }

    fn draw(&mut self) -> u32 {
        self.random = self
            .random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.random >> 32) as u32
    }

    fn unit(&mut self) -> f32 {
        (self.draw() >> 8) as f32 / 16_777_216.0
    }

    fn clip(&self, event: &str, roll: u32) -> Option<(SamplesBuffer, f32, f32)> {
        let variants = self.events.get(event)?;
        let total: u64 = variants.iter().map(|v| u64::from(v.weight)).sum();
        let mut choice = u64::from(roll).checked_rem(total)?;
        for variant in variants {
            if choice < u64::from(variant.weight) {
                return Some((
                    self.samples.get(variant.sample)?.clone(),
                    variant.volume,
                    variant.pitch,
                ));
            }
            choice -= u64::from(variant.weight);
        }
        None
    }

    fn play(&self, channel: VolumeChannel, event: &str, roll: u32, volume: f32, pitch: f32) {
        if let Some((clip, gain, speed)) = self.clip(event, roll) {
            self.bus(channel).add(
                clip.speed((pitch * speed).clamp(0.5, 2.0))
                    .amplify((volume * gain).clamp(0.0, 1.0)),
            );
        }
    }

    pub fn block(&mut self, cue: BlockCue, state: BlockState) {
        let roll = self.draw();
        let state = if engine_core::content::is_farmland(state) {
            engine_core::content::FARMLAND
        } else {
            state
        };
        let sounds = |state: BlockState| self.blocks.get(state as usize).and_then(Option::as_ref);
        let block = sounds(state).filter(|block| self.events.contains_key(block.cue(cue).0));
        let block = block.or_else(|| {
            is_leaves(state)
                .then(|| sounds(engine_core::content::WILD_GRASS))
                .flatten()
        });
        if let Some(block) = block {
            let (event, volume, pitch) = block.cue(cue);
            let channel = match cue {
                BlockCue::Step | BlockCue::Land => VolumeChannel::Player,
                _ => VolumeChannel::Blocks,
            };
            self.play(channel, event, roll, volume, pitch);
        }
    }

    pub fn extinguish_fire(&mut self) {
        let pitch = 2.6 + (self.unit() - self.unit()) * 0.8;
        let roll = self.draw();
        self.play(
            VolumeChannel::Blocks,
            "block.fire.extinguish",
            roll,
            0.5,
            pitch,
        );
    }

    pub fn advancement(&mut self) {
        let roll = self.draw();
        self.play(VolumeChannel::Interface, "ui.toast.in", roll, 0.85, 1.0);
    }

    pub fn pickup(&mut self) {
        let pitch = (self.unit() - self.unit()) * 1.4 + 2.0;
        let roll = self.draw();
        self.play(
            VolumeChannel::Player,
            "entity.item.pickup",
            roll,
            0.2,
            pitch,
        );
    }

    pub fn chew(&mut self) {
        let volume = if self.draw().is_multiple_of(2) {
            0.5
        } else {
            1.0
        };
        let pitch = 0.8 + self.unit() * 0.4;
        let roll = self.draw();
        self.play(
            VolumeChannel::Player,
            "entity.generic.eat",
            roll,
            volume,
            pitch,
        );
    }

    pub fn button(&mut self) {
        let roll = self.draw();
        self.play(VolumeChannel::Interface, "ui.button.click", roll, 0.35, 1.0);
    }

    pub fn damage(&mut self, kind: DamageKind, dead: bool) {
        let event = if dead {
            "entity.player.death"
        } else {
            match kind {
                DamageKind::Fall { large: false } => "entity.player.small_fall",
                DamageKind::Fall { large: true } => "entity.player.big_fall",
                DamageKind::Burn => "entity.player.hurt_on_fire",
                DamageKind::Drown => "entity.player.hurt_drown",
                DamageKind::Starve | DamageKind::ColdIllness => "entity.player.hurt",
            }
        };
        let roll = self.draw();
        self.play(VolumeChannel::Player, event, roll, 1.0, 1.0);
    }

    pub fn world_sounds(&mut self, sounds: &[WorldSound], player: Player, now: Instant) {
        let eye = player.eye();
        let mut actuators = 0;
        let mut animals = 0;
        for sound in sounds {
            let gain = world_gain(distance_squared(sound.position, eye));
            if gain == 0.0 {
                continue;
            }
            let animal_event;
            let (event, volume, pitch) = match sound.cue {
                SoundCue::Animal(kind, event) => {
                    if matches!(
                        event,
                        AnimalSound::Ambient
                            | AnimalSound::Step
                            | AnimalSound::Flop
                            | AnimalSound::Graze
                    ) {
                        if animals >= 5 {
                            continue;
                        }
                        animals += 1;
                    }
                    animal_event = animal_event_id(kind, event);
                    let volume = match event {
                        AnimalSound::Step => 0.2,
                        AnimalSound::Graze => 0.32,
                        _ => 0.65,
                    };
                    (animal_event.as_str(), volume, 0.93 + self.unit() * 0.14)
                }
                SoundCue::Chest { open } => (
                    if open {
                        "block.chest.open"
                    } else {
                        "block.chest.close"
                    },
                    0.5,
                    0.9 + self.unit() * 0.1,
                ),
                SoundCue::Lever { powered } => {
                    ("block.lever.click", 0.3, if powered { 0.6 } else { 0.5 })
                }
                SoundCue::Actuator { extended } => {
                    if actuators >= 3 {
                        continue;
                    }
                    actuators += 1;
                    (
                        if extended {
                            "block.piston.extend"
                        } else {
                            "block.piston.contract"
                        },
                        0.5,
                        0.6 + self.unit() * 0.25,
                    )
                }
                SoundCue::Ignite => ("item.flintandsteel.use", 1.0, 0.8 + self.unit() * 0.4),
                SoundCue::CookingFoodPlaced => (COOKING_PLACE, 1.0, 1.0),
                SoundCue::Till => ("item.hoe.till", 1.0, 1.0),
                SoundCue::FillCup => ("item.bucket.fill", 0.7, 1.05),
                SoundCue::PourLava => ("item.bucket.empty_lava", 1.0, 1.0),
                SoundCue::Thunder => (
                    "entity.lightning_bolt.thunder",
                    0.73,
                    0.82 + self.unit() * 0.16,
                ),
                SoundCue::Drink => (DRINK, 0.70, 0.97 + self.unit() * 0.06),
                SoundCue::Burp => ("entity.player.burp", 0.5, 0.9 + self.unit() * 0.1),
                SoundCue::Fizz | SoundCue::Quench => {
                    let quench = sound.cue == SoundCue::Quench;
                    let last = &mut self.last_reaction[usize::from(quench)];
                    if last.is_some_and(|previous| {
                        now.saturating_duration_since(previous) < Duration::from_millis(300)
                    }) {
                        continue;
                    }
                    *last = Some(now);
                    (
                        if quench {
                            "block.fire.extinguish"
                        } else {
                            "block.lava.extinguish"
                        },
                        0.5,
                        2.6 + (self.unit() - self.unit()) * 0.8,
                    )
                }
            };
            let roll = self.draw();
            let channel = match sound.cue {
                SoundCue::Animal(..) => VolumeChannel::Animals,
                SoundCue::Thunder => VolumeChannel::Ambience,
                SoundCue::Drink | SoundCue::Burp => VolumeChannel::Player,
                _ => VolumeChannel::Blocks,
            };
            self.play(channel, event, roll, volume * gain, pitch);
        }
    }

    pub fn music_context(&mut self, active: bool) {
        if let Some(music) = &mut self.music {
            music.player.stop();
            music.next = active.then(|| Instant::now() + Duration::from_secs(3));
        }
    }

    pub fn advance_music(&mut self, now: Instant) {
        let Some(music) = &self.music else { return };
        if !music.player.empty() || music.next.is_some_and(|deadline| now < deadline) {
            return;
        }
        let roll = self.draw();
        let music = self.music.as_mut().expect("music available");
        if music.next.is_none() {
            music.next = Some(now + Duration::from_secs(600 + u64::from(roll % 601)));
            return;
        }
        let candidates = || {
            music
                .tracks
                .iter()
                .enumerate()
                .filter(|(index, _)| music.tracks.len() == 1 || music.previous != Some(*index))
        };
        let total: u64 = candidates().map(|(_, track)| u64::from(track.weight)).sum();
        let mut selection = u64::from(roll) % total;
        let (index, track) = candidates()
            .find(|(_, track)| {
                let weight = u64::from(track.weight);
                let selected = selection < weight;
                selection = selection.saturating_sub(weight);
                selected
            })
            .expect("music has a weighted candidate");
        let source = File::open(music.directory.join(&track.file))
            .map_err(|error| error.to_string())
            .and_then(|file| Decoder::try_from(file).map_err(|error| error.to_string()));
        music.previous = Some(index);
        match source {
            Ok(source) => {
                music
                    .player
                    .set_volume((track.volume * MUSIC_GAIN).min(1.0));
                music.player.append(source);
                music.next = None;
            }
            Err(error) => {
                eprintln!("Background music unavailable for {}: {error}", track.file);
                music.next = Some(now + Duration::from_secs(30));
            }
        }
    }

    pub fn advance(
        &mut self,
        previous: Player,
        player: Player,
        world: &World<DenseSection>,
        mode: &Survival,
    ) {
        let water_at_feet = |p: Player| p.feet_fluid(world) == Some(FluidKind::Water);
        let wet = water_at_feet(player);
        let submerged = player.submerged(world);
        let (was_wet, was_submerged) = self
            .water_state
            .replace((wet, submerged))
            .unwrap_or_else(|| (water_at_feet(previous), previous.submerged(world)));

        let [dx, dy, dz] = std::array::from_fn(|axis| player.feet[axis] - previous.feet[axis]);
        let horizontal = dx.hypot(dz);
        let water_speed = (horizontal * horizontal * 0.2 + dy * dy).sqrt();
        if wet && !was_wet {
            let volume = (water_speed * 0.2).min(1.0);
            let event = if volume < 0.25 {
                "entity.player.splash"
            } else {
                "entity.player.splash.high_speed"
            };
            let pitch = 1.0 + (self.unit() - self.unit()) * 0.4;
            let roll = self.draw();
            self.play(VolumeChannel::Player, event, roll, volume, pitch);
        }
        if wet {
            if self.gait.advance_distance(horizontal) {
                let pitch = 1.0 + (self.unit() - self.unit()) * 0.4;
                let roll = self.draw();
                self.play(
                    VolumeChannel::Player,
                    "entity.player.swim",
                    roll,
                    (water_speed * 0.35).min(1.0),
                    pitch,
                );
            }
        } else if let Some((cue, state)) = self.gait.advance(previous, player, world) {
            self.block(cue, state);
        }
        if submerged != was_submerged {
            let event = if submerged {
                "ambient.underwater.enter"
            } else {
                "ambient.underwater.exit"
            };
            let roll = self.draw();
            self.play(VolumeChannel::Ambience, event, roll, 1.0, 1.0);
        }
        self.underwater_loop(submerged);
        self.nearby_flow(player, world);
        self.nearby_blocks(player, world, mode);
    }

    pub fn reset(&mut self) {
        self.water_state = None;
        self.ambience = None;
        self.water_fade = 0;
        self.gait = Gait::default();
        for voice in &self.nearby_voices {
            voice.stop();
        }
        self.nearby_wait = 5;
        self.last_reaction = [None; 2];
    }

    fn nearby_blocks(&mut self, player: Player, world: &World<DenseSection>, mode: &Survival) {
        if self.nearby_wait != 0 {
            self.nearby_wait -= 1;
            return;
        }
        self.nearby_wait = 18 + (self.draw() % 16) as u8;
        let eye = player.eye();
        let origin = BlockPosition(player.feet.map(|axis| axis.floor() as i32));
        let mut nearest = [81.0_f32; 3];
        for position in mode.lit_furnaces() {
            nearest[0] = nearest[0].min(distance_squared(position, eye));
        }
        for x in -6..=6 {
            for y in -2..=3 {
                for z in -6..=6 {
                    let Some(position) = origin.checked_offset([x, y, z]) else {
                        continue;
                    };
                    let Some(state) = world.block(position) else {
                        continue;
                    };
                    let slot = if state == FIRE {
                        1
                    } else if FluidKind::at(state) == Some(FluidKind::Lava) {
                        2
                    } else {
                        continue;
                    };
                    nearest[slot] = nearest[slot].min(distance_squared(position, eye));
                }
            }
        }
        let lava = if self.draw().is_multiple_of(4) {
            "block.lava.pop"
        } else {
            "block.lava.ambient"
        };
        let sources = ["block.furnace.fire_crackle", "block.fire.ambient", lava];
        for (index, (distance, event)) in nearest.into_iter().zip(sources).enumerate() {
            if distance >= 9.0 * 9.0 || !self.nearby_voices[index].empty() {
                continue;
            }
            let roll = self.draw();
            if let Some((clip, gain, speed)) = self.clip(event, roll) {
                self.nearby_voices[index].append(
                    clip.speed(speed)
                        .amplify(0.32 * gain * (1.0 - distance.sqrt() / 9.0)),
                );
            }
        }
    }

    fn underwater_loop(&mut self, submerged: bool) {
        if submerged {
            self.water_fade = (self.water_fade + 1).min(40);
            if self.ambience.is_none()
                && let Some((clip, volume, speed)) = self.clip(WATER_LOOP, 0)
            {
                let ambience = AudioPlayer::connect_new(self.bus(VolumeChannel::Ambience));
                ambience.set_volume(0.0);
                ambience.append(clip.speed(speed).amplify(volume).repeat_infinite());
                self.ambience = Some(ambience);
            }
        } else {
            self.water_fade = self.water_fade.saturating_sub(2);
        }
        if let Some(ambience) = &self.ambience {
            ambience.set_volume(f32::from(self.water_fade) / 40.0);
        }
        if self.water_fade == 0 {
            self.ambience = None;
        }
    }

    fn nearby_flow(&mut self, player: Player, world: &World<DenseSection>) {
        let origin = BlockPosition(player.feet.map(|axis| axis.floor() as i32));
        for _ in 0..8 {
            if !self.draw().is_multiple_of(64) {
                continue;
            }
            let offset = [
                (self.draw() % 15) as i32 - 7,
                (self.draw() % 5) as i32 - 2,
                (self.draw() % 15) as i32 - 7,
            ];
            let Some(position) = origin.checked_offset(offset) else {
                continue;
            };
            if world.block(position).is_some_and(|state| {
                FluidKind::at(state) == Some(FluidKind::Water) && !FluidKind::Water.is_source(state)
            }) && position
                .checked_offset([0, -1, 0])
                .and_then(|below| world.block(below))
                .is_some_and(is_solid)
            {
                let distance = offset
                    .into_iter()
                    .map(|axis| (axis * axis) as f32)
                    .sum::<f32>()
                    .sqrt();
                let volume = (0.75 + self.unit() * 0.25) * (1.0 - distance / 16.0);
                let pitch = 0.5 + self.unit();
                let roll = self.draw();
                self.play(
                    VolumeChannel::Ambience,
                    "block.water.ambient",
                    roll,
                    volume,
                    pitch,
                );
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::{
        Game, Motion,
        content::{GRASS, PLANKS, STONE},
    };

    #[test]
    fn volume_buses_change_independently_during_playback() {
        use std::num::{NonZeroU16, NonZeroU32};
        let channels = NonZeroU16::new(1).unwrap();
        let rate = NonZeroU32::new(48_000).unwrap();
        let (device, mut out) = mixer(channels, rate);
        let music = AudioBus::connect(&device, channels, rate);
        let player = AudioBus::connect(&device, channels, rate);
        music
            .input
            .add(SamplesBuffer::new(channels, rate, vec![0.4; 48_000]));
        player
            .input
            .add(SamplesBuffer::new(channels, rate, vec![0.2; 48_000]));

        let mut volumes: Volumes = serde_json::from_str(r#"{"master": 50, "music": 25}"#).unwrap();
        let apply = |volumes: Volumes| {
            music.volume.set_volume(volumes.gain(VolumeChannel::Music));
            player
                .volume
                .set_volume(volumes.gain(VolumeChannel::Player));
        };
        apply(volumes);
        assert!((out.nth(2048).unwrap() - 0.15).abs() < 0.001);
        volumes.set(VolumeChannel::Music, 0);
        apply(volumes);
        assert!((out.nth(2048).unwrap() - 0.10).abs() < 0.001);
        volumes.set(VolumeChannel::Master, 0);
        apply(volumes);
        assert_eq!(out.nth(2048), Some(0.0));
    }

    #[test]
    fn gait_tracks_surface_distance_and_lands_once() {
        let mut fixture = Game::runtime_lab().snapshot();
        fixture.player.feet = [1.5, 1.0, 13.5];
        fixture.player.yaw = std::f32::consts::FRAC_PI_2;
        for x in 0..16 {
            let (section, index) = BlockPosition([x, 0, 13]).split();
            fixture.sections.get_mut(&section).unwrap()[index.offset()] = match x {
                0..=4 => STONE,
                5..=9 => PLANKS,
                _ => GRASS,
            };
        }
        let mut game = Game::restore(fixture).unwrap();
        let mut gait = Gait::default();
        let mut step = |motion| {
            let previous = game.player();
            game.step(motion, &[]);
            gait.advance(previous, game.player(), game.world())
        };
        let walking = Motion {
            forward: 1.0,
            ..Motion::default()
        };
        let sounds: Vec<_> = (0..62).filter_map(|_| step(walking)).collect();
        for state in [STONE, PLANKS, GRASS] {
            assert!(sounds.contains(&(BlockCue::Step, state)));
        }
        assert!((0..10).all(|_| step(Motion::default()).is_none()));
        assert_eq!(
            step(Motion {
                jump: true,
                ..Motion::default()
            }),
            None
        );
        let landing: Vec<_> = (0..18).filter_map(|_| step(Motion::default())).collect();
        assert_eq!(landing, [(BlockCue::Land, GRASS)]);
    }
}
