//! Native listening-room controls over the public engine API.

use std::{
    error::Error,
    io::{self, BufRead, BufWriter, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Duration,
};

use thrum_audio::{
    BlockFeed, Config, CrowdConfig, DEFAULT_FORWARD, Echo, EmitterId, Handle, Listener, MusicId,
    Place, Play, SoundId, SpatialConfig, SpatialMode, VoiceSettings,
    output::{AppleOutput, OutputMode},
};

/// What a place of this name gives back, or nothing outside.
fn place(name: &str) -> Option<Echo> {
    let [size, answers, wash, tail, treble, ragged] = match name {
        "chamber" => [3.0, 0.35, 0.5, 0.5, 6_000.0, 0.3],
        "hall" => [14.0, 0.3, 0.5, 2.2, 5_000.0, 0.4],
        "cave" => [9.0, 0.45, 0.7, 3.5, 3_500.0, 0.6],
        "valley" => [120.0, 0.5, 0.1, 2.5, 2_500.0, 0.4],
        _ => return None,
    };
    Some(Echo {
        size,
        answers,
        wash,
        tail,
        treble,
        ragged,
    })
}

struct Room {
    handle: Handle,
    knock: SoundId,
    chime: SoundId,
    motor: SoundId,
    disco: MusicId,
    swamp: MusicId,
    layers: MusicId,
    progressive: Option<MusicId>,
    answer: bool,
    distant: bool,
    turned: bool,
    pass: Option<(f32, f32)>,
    emitter: Option<EmitterId>,
    event: u64,
}

impl Room {
    fn listener_frame(&self) -> (Listener, [f32; 3]) {
        if self.turned {
            (
                Listener {
                    right: [-1.0, 0.0, 0.0],
                    ..Listener::default()
                },
                [0.0, 0.0, 1.0],
            )
        } else {
            (Listener::default(), DEFAULT_FORWARD)
        }
    }

    fn advance_pass(&mut self, dt: f32) {
        let Some((z, mut x)) = self.pass else {
            return;
        };
        let Some(id) = self.emitter else {
            self.pass = None;
            return;
        };
        x += 4.0 * dt;
        if x > 4.0 {
            self.pass = None;
            return;
        }
        self.pass = Some((z, x));
        self.handle.move_emitter(
            id,
            Some(Place {
                position: [x, 0.0, z],
                radius: 12.0,
            }),
        );
        self.handle.update_with_dt(dt);
    }

    fn feed_progressive(&mut self) -> Result<(), Box<dyn Error>> {
        let Some(track) = self.progressive else {
            return Ok(());
        };
        let product = include_bytes!("assets/layers.music");
        while let Some(range) = self.handle.progressive_music_status(track)?.next_range {
            match self.handle.feed_music_block(track, &product[range])? {
                BlockFeed::Accepted => {}
                BlockFeed::Full | BlockFeed::Complete => break,
            }
        }
        Ok(())
    }

    fn control_crowd(&mut self, action: &str) -> Result<(), Box<dyn Error>> {
        match action {
            "crowd" => {
                for _ in 0..8 {
                    self.event += 1;
                    self.handle.play(Play {
                        settings: VoiceSettings {
                            volume: 0.9,
                            ..VoiceSettings::default()
                        },
                        ..Play::new(self.knock, self.event)
                    });
                }
                self.event += 1;
                let speech = self.handle.play_speech(Play {
                    settings: VoiceSettings {
                        volume: 0.45,
                        ..VoiceSettings::default()
                    },
                    ..Play::new(self.chime, self.event)
                });
                writeln!(
                    io::stdout().lock(),
                    "crowd burst=8 speech={} voices={}",
                    speech.0,
                    self.handle.record().voices
                )?;
            }
            "distant" => {
                self.pass = None;
                self.distant = !self.distant;
                let x = if self.distant { 20.0 } else { 0.0 };
                let place = Some(Place {
                    position: [x, 0.0, 0.0],
                    radius: 4.0,
                });
                let id = if let Some(id) = self.emitter {
                    self.handle.move_emitter(id, place);
                    id
                } else {
                    let id = self.handle.start_emitter(
                        self.motor,
                        VoiceSettings {
                            place,
                            ..VoiceSettings::default()
                        },
                    )?;
                    self.emitter = Some(id);
                    id
                };
                self.handle.update();
                writeln!(
                    io::stdout().lock(),
                    "distant={} voiced={}",
                    self.distant,
                    self.handle.emitter_voiced(id)
                )?;
            }
            "stream" => {
                let product = include_bytes!("assets/layers.music");
                let track = if let Some(track) = self.progressive {
                    track
                } else {
                    let track = self.handle.open_progressive_music(product, 2)?;
                    self.progressive = Some(track);
                    track
                };
                self.feed_progressive()?;
                let status = self.handle.progressive_music_status(track)?;
                self.handle
                    .say_music_layers(Some(track), &[1.0, 0.8], 0.5)?;
                writeln!(
                    io::stdout().lock(),
                    "stream queued={}/{} retained={}B",
                    status.queued,
                    status.capacity,
                    status.retained_bytes
                )?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn control(&mut self, action: &str) -> Result<(), Box<dyn Error>> {
        match action {
            "knock" | "chime" => {
                self.event += 1;
                let sound = if action == "knock" {
                    self.knock
                } else {
                    self.chime
                };
                let number = self.handle.play(Play::new(sound, self.event));
                writeln!(io::stdout().lock(), "play {action} {}", number.0)?;
            }
            "stereo" | "headphones" => {
                let requested = if action == "headphones" {
                    SpatialMode::Headphones
                } else {
                    SpatialMode::Stereo
                };
                let active = self.handle.set_spatial_mode(requested);
                writeln!(
                    io::stdout().lock(),
                    "spatial mode={active:?} fallback={:?}",
                    self.handle.headphone_fallback()
                )?;
            }
            "front" | "rear" => {
                let z = if action == "front" { -2.0 } else { 2.0 };
                let (listener, forward) = self.listener_frame();
                self.handle.teleport_listener(listener, forward);
                let place = Some(Place {
                    position: [-4.0, 0.0, z],
                    radius: 12.0,
                });
                if let Some(id) = self.emitter {
                    self.handle.teleport_emitter(id, place);
                } else {
                    let id = self.handle.start_emitter(
                        self.motor,
                        VoiceSettings {
                            place,
                            ..VoiceSettings::default()
                        },
                    )?;
                    self.emitter = Some(id);
                }
                self.pass = Some((z, -4.0));
                writeln!(
                    io::stdout().lock(),
                    "pass {action} z={z} mode={:?}",
                    self.handle.spatial_mode()
                )?;
            }
            "turn" => {
                self.turned = !self.turned;
                let (listener, forward) = self.listener_frame();
                self.handle.teleport_listener(listener, forward);
                writeln!(
                    io::stdout().lock(),
                    "listener right={:?} forward={forward:?}",
                    listener.right
                )?;
            }
            "left" | "center" | "right" => {
                self.pass = None;
                self.handle.set_listener(Listener::default());
                let x = match action {
                    "left" => -1.25,
                    "right" => 1.25,
                    _ => 0.0,
                };
                let place = Some(Place {
                    position: [x, 0.0, 0.0],
                    radius: 4.0,
                });
                if let Some(id) = self.emitter {
                    self.handle.move_emitter(id, place);
                } else {
                    self.emitter = Some(self.handle.start_emitter(
                        self.motor,
                        VoiceSettings {
                            place,
                            ..VoiceSettings::default()
                        },
                    )?);
                }
            }
            "outside" | "chamber" | "hall" | "cave" | "valley" => {
                self.handle.set_echo(place(action));
                self.event += 1;
                self.handle.play(Play {
                    settings: VoiceSettings {
                        place: Some(Place {
                            position: [0.0, 0.0, -1.0],
                            radius: 40.0,
                        }),
                        ..VoiceSettings::default()
                    },
                    ..Play::new(self.knock, self.event)
                });
            }
            "park" => {
                self.pass = None;
                if let Some(id) = self.emitter.take() {
                    self.handle.end_emitter(id);
                }
            }
            "disco" => self.handle.say_music(Some(self.disco), 0.5)?,
            "swamp" => self.handle.say_music(Some(self.swamp), 0.5)?,
            "layers" => {
                self.answer = false;
                self.handle
                    .say_music_layers(Some(self.layers), &[1.0, 0.0], 0.5)?;
            }
            "l" | "L" => {
                self.answer = !self.answer;
                let gain = if self.answer { 1.0 } else { 0.0 };
                self.handle
                    .say_music_layers(Some(self.layers), &[1.0, gain], 0.5)?;
            }
            "crowd" | "distant" | "stream" => self.control_crowd(action)?,
            "silence" => self.handle.say_music(None, 0.5)?,
            _ => writeln!(io::stderr().lock(), "Unknown control {action}")?,
        }
        self.handle.update();
        writeln!(
            io::stdout().lock(),
            "control {action} {}",
            self.handle.record().frames
        )?;
        Ok(())
    }
}

struct Args {
    mode: OutputMode,
    script: bool,
    tap: Option<PathBuf>,
}

impl Args {
    fn parse() -> Result<Self, Box<dyn Error>> {
        let mut args = Self {
            mode: OutputMode::Audible,
            script: false,
            tap: None,
        };
        let mut values = std::env::args_os().skip(1);
        while let Some(value) = values.next() {
            match value.to_str() {
                Some("--silenced") => args.mode = OutputMode::Silenced { frames: 240_000 },
                Some("--script") => args.script = true,
                Some("--tap") => args.tap = Some(values.next().ok_or("--tap needs a path")?.into()),
                _ => {
                    return Err("usage: listening-room [--silenced [--script] [--tap path]]".into());
                }
            }
        }
        if args.mode == OutputMode::Audible && (args.script || args.tap.is_some()) {
            return Err("a scripted run or tap needs --silenced".into());
        }
        Ok(args)
    }
}

const SCENE: &[(u64, &str)] = &[
    (4_800, "knock"),
    (24_000, "chime"),
    (57_600, "left"),
    (69_600, "center"),
    (81_600, "right"),
    (99_600, "park"),
    (110_400, "disco"),
    (150_000, "swamp"),
];

fn write_tap(output: &AppleOutput, path: &Path) -> Result<(), Box<dyn Error>> {
    let tap = output.tap().ok_or("silenced tap did not open")?;
    let mut file = BufWriter::new(std::fs::File::create(path)?);
    for sample in tap.samples {
        file.write_all(&sample.to_le_bytes())?;
    }
    file.flush()?;
    let mut stdout = io::stdout().lock();
    for pull in tap.pulls {
        writeln!(
            stdout,
            "pull {} {} {} {}",
            pull.first_frame, pull.frames, pull.epoch, pull.host_time
        )?;
    }
    Ok(())
}

pub(super) fn run() -> Result<(), Box<dyn Error>> {
    let args = Args::parse()?;
    let (mut handle, mix) = Handle::new(Config {
        echo: true,
        spatial: Some(SpatialConfig::default()),
        crowd: Some(CrowdConfig::default()),
        one_shots: 6,
        ..Config::default()
    })?;
    let knock = handle.add_cooked_sound(include_bytes!("assets/knock.sound"))?;
    let chime = handle.add_cooked_sound(include_bytes!("assets/chime.sound"))?;
    let motor = handle.add_cooked_sound(include_bytes!("assets/motor.sound"))?;
    let disco = handle.add_music(include_bytes!("assets/disco.music"))?;
    let swamp = handle.add_music(include_bytes!("assets/swamp.music"))?;
    let layers = handle.add_music(include_bytes!("assets/layers.music"))?;

    let mut room = Room {
        handle,
        knock,
        chime,
        motor,
        disco,
        swamp,
        layers,
        progressive: None,
        answer: false,
        distant: false,
        turned: false,
        pass: None,
        emitter: None,
        event: 0,
    };
    let mut output = AppleOutput::new(mix, args.mode);
    output.open()?;
    writeln!(
        io::stdout().lock(),
        "mode {:?}, format {:?}",
        args.mode,
        output.info()
    )?;

    let (send, input) = mpsc::channel();
    if !args.script {
        writeln!(
            io::stdout().lock(),
            "Enter knock, chime, crowd, distant, stream, left, center, right, stereo, headphones, front, rear, turn, outside, chamber, hall, cave, valley, park, disco, swamp, layers, L, silence, or quit."
        )?;
        thread::spawn(move || {
            for line in io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
    }
    let mut scene = SCENE.iter().peekable();
    loop {
        output.service()?;
        room.feed_progressive()?;
        if room.pass.is_some() {
            room.advance_pass(0.004);
        } else {
            room.handle.update();
        }
        let record = room.handle.record();
        if args.script {
            if let Some((_, action)) = scene.next_if(|(frame, _)| record.frames >= *frame) {
                room.control(action)?;
            }
            if record.frames >= 207_000 {
                break;
            }
        } else {
            match input.try_recv() {
                Ok(action) if action.trim() == "quit" => break,
                Ok(action) => room.control(action.trim())?,
                Err(mpsc::TryRecvError::Disconnected) => break,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut result = Ok(());
        room.handle.read_outcomes(|outcome| {
            if args.script && result.is_ok() {
                result = writeln!(
                    io::stdout().lock(),
                    "outcome {} {:?} {}",
                    outcome.number.0,
                    outcome.fate,
                    outcome.epoch
                );
            }
        });
        result?;
        thread::sleep(Duration::from_millis(4));
    }
    if let Some(path) = args.tap {
        write_tap(&output, &path)?;
    }
    output.close();
    Ok(())
}
