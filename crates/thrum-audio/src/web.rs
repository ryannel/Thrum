//! Import-free page handle and worklet adapters. Each instance owns its Rust memory.
#![expect(unsafe_code, reason = "the browser ABI uses fixed exported symbols")]

mod wire;

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    num::NonZeroUsize,
};

use crate::{
    BlockFeed, Config, CrowdConfig, EmitterId, Error, Handle, HeadphoneFallback, HeadphoneSupport,
    HeadphoneUnavailable, Listener, Mix, MusicId, Place, Play, PlayNumber, SoundId, SpatialConfig,
    SpatialMode, VoiceSettings, Volumes,
    mix::{Command, StateChange, music::Selection, snapshot::Snapshot},
    samples::{Clip, Samples},
    tracks::{Data, Progressive, Track, Tracks},
};
use wire::{MUSIC_CHECKPOINT_ROWS, Row, WORDS};

const MAX_PIECE: usize = 256 * 1024;

struct Connection {
    handle: Handle,
    mix: Mix,
    commands: usize,
    outcomes: usize,
    emitters: usize,
}

struct Receiver {
    samples: Samples,
    slots: BTreeMap<usize, usize>,
    sounds: BTreeMap<usize, Vec<u8>>,
    retired: Vec<(usize, usize)>,
    tracks: Tracks,
    music_layers: usize,
    music: BTreeMap<u32, (usize, u32)>,
    retired_music: Vec<(u32, usize)>,
    snapshot: Snapshot,
    phases: Vec<(u64, f64)>,
}

struct Web {
    connection: Connection,
    receiver: Option<Receiver>,
    rows: Vec<Row>,
    bytes: Vec<u8>,
    output: Box<[f32]>,
    settings: [f32; 7],
}

thread_local! {
    static WEB: RefCell<Option<Web>> = const { RefCell::new(None) };
}

fn with_web<T>(f: impl FnOnce(&mut Web) -> T) -> T {
    WEB.with_borrow_mut(|web| f(web.as_mut().expect("audio connection was initialized")))
}

impl Receiver {
    fn lease(&self, key: usize) -> crate::samples::Lease {
        self.samples.lease(
            *self
                .slots
                .get(&key)
                .expect("product was sent before referring to it"),
        )
    }

    fn music_selection(&self, key: u32, id: MusicId) -> Selection {
        let &(slot, _) = self
            .music
            .get(&key)
            .expect("music version was sent before use");
        Selection {
            id,
            track: self.tracks.lease(slot),
        }
    }

    fn release(&mut self, key: usize) {
        self.sounds.remove(&key);
        if let Some(slot) = self.slots.remove(&key) {
            self.retired.push((key, slot));
        }
    }

    fn restore(&mut self, mix: &mut Mix, epoch: u64, rows: &[Row]) {
        self.snapshot.revision = rows[0][1];
        self.snapshot.music = None;
        self.snapshot.emitters.fill_with(|| None);
        for row in rows {
            let Command::State(_, change) = wire::read_command(
                row,
                |slot| self.lease(slot),
                |key, id| self.music_selection(key, id),
            ) else {
                unreachable!("only desired state can be restored");
            };
            match change {
                StateChange::Listener(listener, forward, mode) => {
                    self.snapshot.listener = listener;
                    self.snapshot.forward = forward;
                    self.snapshot.spatial_mode = mode;
                }
                StateChange::Volumes(volumes, buses) => {
                    self.snapshot.volumes = volumes;
                    self.snapshot.buses = buses;
                }
                StateChange::Music(music) => self.snapshot.music = Some(music),
                StateChange::Emitter(index, voice, _) => self.snapshot.emitters[index] = voice,
            }
        }
        mix.web_start(epoch, &mut self.snapshot, &self.phases);
        self.phases.clear();
    }
}

impl Web {
    fn settings(&self) -> VoiceSettings {
        let [volume, pitch, x, y, z, radius, placed] = self.settings;
        VoiceSettings {
            volume,
            pitch,
            place: (placed != 0.0).then_some(Place {
                position: [x, y, z],
                radius,
            }),
        }
    }

    fn target(&mut self) -> &mut Receiver {
        self.receiver
            .as_mut()
            .expect("this instance belongs to the worklet")
    }
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_init(
    worklet: bool,
    one_shots: usize,
    emitters: usize,
    commands: usize,
    outcomes: usize,
    sounds: usize,
    ramp_frames: u32,
    glide_step: f32,
    knee: f32,
    emitter_margin: f32,
    music_layers: usize,
    rooms: bool,
    delay_frames: u32,
    speed: f32,
    send: f32,
    spatial: bool,
    headphones_requested: bool,
    headphones_support: u32,
    doppler_speed: f32,
    crowd: bool,
    default_priority: i32,
    speech_priority: i32,
) -> bool {
    let config = Config {
        rooms: rooms.then_some(crate::RoomConfig {
            speed,
            delay_frames,
            send,
            ..crate::RoomConfig::default()
        }),
        spatial: spatial.then_some(SpatialConfig {
            mode: if headphones_requested {
                SpatialMode::Headphones
            } else {
                SpatialMode::Stereo
            },
            headphones: match headphones_support {
                0 => HeadphoneSupport::Available,
                1 => HeadphoneSupport::Unavailable(HeadphoneUnavailable::NotHeadphones),
                _ => HeadphoneSupport::Unavailable(HeadphoneUnavailable::UnsupportedOutput),
            },
            sound_speed: (doppler_speed != 0.0).then_some(doppler_speed),
        }),
        crowd: crowd.then_some(CrowdConfig {
            default_priority,
            speech_priority,
        }),
        one_shots,
        emitters,
        commands,
        outcomes,
        sounds,
        music_layers,
        ramp_frames,
        glide_step,
        knee,
        emitter_margin,
    };
    let Ok((handle, mix)) = Handle::new(config) else {
        return false;
    };
    let slots = handle.web_sound_capacity();
    WEB.with_borrow_mut(|web| {
        *web = Some(Web {
            connection: Connection {
                handle,
                mix,
                commands,
                outcomes,
                emitters: config.emitters,
            },
            receiver: worklet.then(|| Receiver {
                samples: Samples::new(slots * 2),
                slots: BTreeMap::new(),
                sounds: BTreeMap::new(),
                retired: Vec::with_capacity(slots),
                tracks: Tracks::new(sounds + commands * 2 + 20),
                music_layers,
                music: BTreeMap::new(),
                retired_music: Vec::new(),
                snapshot: Snapshot::new(config.emitters),
                phases: Vec::with_capacity(config.emitters),
            }),
            rows: vec![
                [0; WORDS];
                (commands + config.emitters + 3)
                    .max(config.emitters + MUSIC_CHECKPOINT_ROWS)
                    .max(outcomes)
                    + 1
            ],
            bytes: vec![0; MAX_PIECE],
            output: vec![0.0; 8192].into_boxed_slice(),
            settings: [0.0; 7],
        });
    });
    true
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_row_words() -> usize {
    WORDS
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_rows() -> *mut Row {
    with_web(|web| web.rows.as_mut_ptr())
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_settings() -> *mut f32 {
    with_web(|web| web.settings.as_mut_ptr())
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_bytes() -> *mut u8 {
    with_web(|web| web.bytes.as_mut_ptr())
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_reserve(size: usize) -> bool {
    with_web(|web| {
        if size > web.bytes.len() {
            if web.bytes.try_reserve_exact(size - web.bytes.len()).is_err() {
                return false;
            }
            web.bytes.resize(size, 0);
        }
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_sound(size: usize, replace: u64) -> u64 {
    with_web(|web| {
        let bytes = &web.bytes[..size];
        let handle = &mut web.connection.handle;
        if replace == 0 {
            handle.add_cooked_sound(bytes).map_or(0, |id| id.0)
        } else {
            handle
                .replace_cooked_sound(SoundId(replace), bytes)
                .map_or(0, |()| replace)
        }
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_sound_slot(sound: u64) -> usize {
    with_web(|web| {
        web.connection
            .handle
            .web_sound_slot(SoundId(sound))
            .map_or(0, |slot| slot + 1)
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_remove(sound: u64) -> bool {
    with_web(|web| web.connection.handle.remove_sound(SoundId(sound)).is_ok())
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_music(size: usize) -> usize {
    with_web(|web| {
        web.connection
            .handle
            .add_music(&web.bytes[..size])
            .map_or(0, |id| id.index() + 1)
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_replace_music(track: usize, size: usize) -> u32 {
    with_web(|web| {
        let Some(id) = track.checked_sub(1).map(MusicId) else {
            return 1;
        };
        match web.connection.handle.replace_music(id, &web.bytes[..size]) {
            Ok(()) => 0,
            Err(Error::MusicLayerNames) => 2,
            Err(_) => 1,
        }
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_music_version(track: usize) -> u32 {
    with_web(|web| {
        let Some((id, (key, slot, header))) = track.checked_sub(1).map(MusicId).and_then(|id| {
            web.connection
                .handle
                .web_music_version(id)
                .map(|version| (id, version))
        }) else {
            return 0;
        };
        let names = web
            .connection
            .handle
            .music_layers(id)
            .expect("registered music");
        web.rows[0][..3].copy_from_slice(&[slot as u64, header as u64, names.len() as u64]);
        let mut start = 0;
        for (i, name) in names.enumerate() {
            web.rows[0][3 + i] = name.len() as u64;
            web.bytes[start..start + name.len()].copy_from_slice(name.as_bytes());
            start += name.len();
        }
        key
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_music_pinned(slot: usize, key: u32) -> bool {
    with_web(|web| web.connection.handle.web_music_pinned(slot, key))
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_open_progressive_music(
    header_len: usize,
    block_capacity: usize,
) -> usize {
    with_web(|web| {
        web.connection
            .handle
            .open_progressive_music(&web.bytes[..header_len], block_capacity)
            .map_or(0, |id| id.index() + 1)
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_feed_music_block(track: usize, length: usize) -> u32 {
    with_web(|web| {
        let Some(id) = track.checked_sub(1).map(MusicId) else {
            return 0;
        };
        let bytes = &web.bytes[..length];
        match web.connection.handle.feed_music_block_inner(id, bytes) {
            Ok((BlockFeed::Accepted, start_frame)) => {
                web.rows[0][0] = u64::from(start_frame);
                1
            }
            Ok((BlockFeed::Full, _)) => 2,
            Ok((BlockFeed::Complete, _)) => 3,
            Err(_) => 0,
        }
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_progressive_status(track: usize) -> bool {
    with_web(|web| {
        let Some(id) = track.checked_sub(1).map(MusicId) else {
            return false;
        };
        let Ok(status) = web.connection.handle.progressive_music_status(id) else {
            return false;
        };
        let (has_next, start, end) = status
            .next_range
            .map_or((0, 0, 0), |range| (1, range.start as u64, range.end as u64));
        web.rows[0][..7].copy_from_slice(&[
            status.capacity as u64,
            status.queued as u64,
            status.high_water as u64,
            status.retained_bytes as u64,
            has_next,
            start,
            end,
        ]);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_progressive_advance(track: usize, consumed: usize) {
    with_web(|web| {
        if let Some(id) = track.checked_sub(1).map(MusicId) {
            web.connection.handle.web_progressive_advance(id, consumed);
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_play(
    sound: u64,
    event: u64,
    tick: u64,
    has_tick: bool,
    limit: usize,
    speech: bool,
    priority: i32,
    has_priority: bool,
) -> u64 {
    with_web(|web| {
        let settings = web.settings();
        let play = Play {
            sound: SoundId(sound),
            settings,
            event,
            tick: has_tick.then_some(tick),
            limit: NonZeroUsize::new(limit),
        };
        match (speech, has_priority) {
            (false, false) => web.connection.handle.play(play).0,
            (false, true) => web.connection.handle.play_with_priority(play, priority).0,
            (true, false) => web.connection.handle.play_speech(play).0,
            (true, true) => {
                web.connection
                    .handle
                    .play_speech_with_priority(play, priority)
                    .0
            }
        }
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_stop_play(number: u64) -> bool {
    with_web(|web| web.connection.handle.stop_play(PlayNumber(number)))
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_emitter(sound: u64, priority: i32, has_priority: bool) -> u64 {
    with_web(|web| {
        let settings = web.settings();
        let result = if has_priority {
            web.connection
                .handle
                .start_emitter_with_priority(SoundId(sound), settings, priority)
        } else {
            web.connection
                .handle
                .start_emitter(SoundId(sound), settings)
        };
        result.map_or(0, |id| {
            web.rows[0][0] = id.0 as u64;
            id.1
        })
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_set_emitter_priority(slot: usize, id: u64, priority: i32) {
    with_web(|web| {
        web.connection
            .handle
            .set_emitter_priority(EmitterId(slot, id), priority);
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_set_emitter(slot: usize, id: u64) {
    with_web(|web| {
        let settings = web.settings();
        web.connection
            .handle
            .set_emitter(EmitterId(slot, id), settings);
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_room(slot: usize, id: u64, kind: u32, length: f64) {
    use crate::RoomPath;
    let path = match kind {
        1 => RoomPath::Direct(length),
        2 if length.is_finite() && length >= 0. => RoomPath::Opening(length),
        3 => RoomPath::Occluded(length),
        _ => RoomPath::Unknown,
    };
    with_web(|web| web.connection.handle.apply_room(EmitterId(slot, id), path));
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_hold_emitter(slot: usize, id: u64, held: bool) {
    with_web(|web| {
        web.connection
            .handle
            .hold_emitter(EmitterId(slot, id), held);
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_end_emitter(slot: usize, id: u64) {
    with_web(|web| web.connection.handle.end_emitter(EmitterId(slot, id)));
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_listener() {
    with_web(|web| {
        let [x, y, z, right_x, right_y, right_z, near] = web.settings;
        web.connection.handle.set_listener(Listener {
            position: [x, y, z],
            right: [right_x, right_y, right_z],
            near,
        });
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_listener_oriented(fx: f32, fy: f32, fz: f32, teleport: bool) {
    with_web(|web| {
        let [x, y, z, right_x, right_y, right_z, near] = web.settings;
        let listener = Listener {
            position: [x, y, z],
            right: [right_x, right_y, right_z],
            near,
        };
        if teleport {
            web.connection
                .handle
                .teleport_listener(listener, [fx, fy, fz]);
        } else {
            web.connection
                .handle
                .set_listener_oriented(listener, [fx, fy, fz]);
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_select_listener(
    id: u64,
    fx: f32,
    fy: f32,
    fz: f32,
    view_only: bool,
) -> bool {
    with_web(|web| {
        let [x, y, z, right_x, right_y, right_z, near] = web.settings;
        let listener = Listener {
            position: [x, y, z],
            right: [right_x, right_y, right_z],
            near,
        };
        if view_only {
            web.connection
                .handle
                .update_listener_view(id, listener, [fx, fy, fz])
        } else {
            web.connection
                .handle
                .select_listener(id, listener, [fx, fy, fz]);
            true
        }
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_teleport_emitter(slot: usize, id: u64) {
    with_web(|web| {
        let settings = web.settings();
        web.connection
            .handle
            .teleport_emitter(EmitterId(slot, id), settings.place);
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_spatial_mode(headphones: bool) -> u32 {
    with_web(|web| {
        let mode = web.connection.handle.set_spatial_mode(if headphones {
            SpatialMode::Headphones
        } else {
            SpatialMode::Stereo
        });
        match (mode, web.connection.handle.headphone_fallback()) {
            (SpatialMode::Headphones, _) => 1,
            (SpatialMode::Stereo, None) => 0,
            (SpatialMode::Stereo, Some(HeadphoneFallback::Disabled)) => 2,
            (
                SpatialMode::Stereo,
                Some(HeadphoneFallback::Unavailable(HeadphoneUnavailable::NotHeadphones)),
            ) => 3,
            (
                SpatialMode::Stereo,
                Some(HeadphoneFallback::Unavailable(HeadphoneUnavailable::UnsupportedOutput)),
            ) => 4,
        }
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_update_dt(dt: f32) {
    with_web(|web| web.connection.handle.update_with_dt(dt));
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_volumes() {
    with_web(|web| {
        let [master, music, effects, ..] = web.settings;
        web.connection.handle.set_volumes(Volumes {
            master,
            music,
            effects,
        });
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_buses(attack: f32, release: f32) {
    with_web(|web| {
        let [speech, s, effects, e, music, m, floor] = web.settings;
        let bus = |gain, a| crate::Bus {
            gain,
            low_pass: (a != 0.0).then_some(a),
        };
        web.connection.handle.set_buses(crate::Buses {
            speech: bus(speech, s),
            effects: bus(effects, e),
            music: bus(music, m),
            ducking: crate::Ducking {
                floor,
                attack,
                release,
            },
        });
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_say_music(track: usize, fade_seconds: f64, layers: usize) -> bool {
    with_web(|web| {
        web.connection
            .handle
            .say_music_layers(
                track.checked_sub(1).map(MusicId),
                &web.settings[..layers],
                fade_seconds,
            )
            .is_ok()
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_update() {
    with_web(|web| web.connection.handle.update());
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_obligations(count: usize) {
    with_web(|web| web.connection.handle.web_credit(count));
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_start(epoch: u64) {
    with_web(|web| {
        let connection = &mut web.connection;
        connection.handle.web_start(epoch);
        connection.mix.web_release_snapshot_music();
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_stop(epoch: u64) {
    with_web(|web| {
        let connection = &mut web.connection;
        connection.handle.web_stop(&mut connection.mix, epoch);
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_snapshot() -> usize {
    with_web(|web| {
        let requested = web.connection.mix.web_snapshot();
        let rows = &mut web.rows;
        let revision = requested.revision;
        rows[0] = wire::state(
            revision,
            &StateChange::Listener(
                requested.listener,
                requested.forward,
                requested.spatial_mode,
            ),
        );
        rows[1] = wire::state(
            revision,
            &StateChange::Volumes(requested.volumes, requested.buses),
        );
        let mut count = 2;
        if let Some(change) = &requested.music {
            rows[count] = wire::state(revision, &StateChange::Music(change.clone()));
            count += 1;
        }
        // An empty slot has no row. The receiver clears the previous desired state first.
        for (slot, voice) in requested.emitters.iter().enumerate() {
            if let Some(voice) = voice {
                let mut row = [0; WORDS];
                wire::snapshot_emitter(&mut row, revision, slot, voice);
                rows[count] = row;
                count += 1;
            }
        }
        count
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_sound_pinned(slot: usize) -> bool {
    with_web(|web| web.connection.handle.web_sound_pinned(slot))
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_peek() -> bool {
    with_web(|web| {
        let Some(command) = web.connection.mix.web_peek() else {
            return false;
        };
        web.rows[0] = wire::command(command);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_pop() {
    with_web(|web| {
        assert!(
            web.connection.mix.web_pop().is_some(),
            "the page consumed a visible command"
        );
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_receive(count: usize) {
    with_web(|web| {
        web.connection
            .handle
            .web_publish_record(&wire::read_record(web.rows[0]));
        for row in &web.rows[1..=count] {
            web.connection.handle.web_received(wire::read_outcome(row));
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_expire() {
    with_web(|web| {
        web.connection
            .handle
            .web_expire(wire::read_outcome(&web.rows[0][12..]));
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_page_record() {
    with_web(|web| {
        let record = web.connection.handle.record();
        web.rows[0] = wire::record(record);
        web.rows[1][..8].copy_from_slice(&[
            record.epoch,
            u64::from(record.pulling),
            record.queue_high_water as u64,
            record.emitters as u64,
            record.eligible_emitters as u64,
            record.voiced_emitters as u64,
            record.outcomes_lost,
            record.clamped,
        ]);
        web.rows[1][8] = record.bad_values;
        web.rows[1][9] = record.music_block_high_water as u64;
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_outcomes() -> usize {
    with_web(|web| {
        let mut count = 0;
        let rows = &mut web.rows;
        web.connection.handle.read_outcomes(|outcome| {
            rows[count] = wire::outcome(outcome);
            count += 1;
        });
        count
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_sound(
    key: usize,
    length: usize,
    total: usize,
    first: bool,
    last: bool,
) -> bool {
    with_web(|web| {
        let receiver = web.receiver.as_mut().expect("worklet instance");
        if first {
            let mut bytes = Vec::new();
            if bytes.try_reserve_exact(total).is_err() {
                return false;
            }
            receiver.sounds.insert(key, bytes);
        }
        let Some(bytes) = receiver.sounds.get_mut(&key) else {
            return false;
        };
        if bytes.len() + length > total {
            return false;
        }
        bytes.extend_from_slice(&web.bytes[..length]);
        if last {
            let data = receiver
                .sounds
                .remove(&key)
                .expect("the sound transfer exists");
            let Ok(clip) = Clip::cooked_owned(data, key) else {
                return false;
            };
            receiver.slots.insert(key, receiver.samples.add(clip));
        }
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_release(key: u32, music: bool) {
    with_web(|web| {
        let receiver = web.target();
        if music {
            if let Some((slot, _)) = receiver.music.remove(&key) {
                receiver.retired_music.push((key, slot));
            }
        } else {
            receiver.release(key as usize);
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_released() -> usize {
    with_web(|web| {
        let receiver = web.receiver.as_mut().expect("worklet instance");
        let keys = web.rows.as_flattened_mut();
        let mut released = 0;
        receiver.retired.retain(|&(key, slot)| {
            if released == keys.len() || receiver.samples.is_pinned(slot) {
                return true;
            }
            keys[released] = key as u64;
            released += 1;
            receiver.samples.retire(slot);
            false
        });
        receiver.retired_music.retain(|&(key, slot)| {
            if released == keys.len() || receiver.tracks.is_pinned(slot) {
                return true;
            }
            keys[released] = u64::from(key) | (1 << 32);
            released += 1;
            receiver.tracks.retire(slot);
            false
        });
        released
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_open_progressive_music(
    key: u32,
    header_len: usize,
    block_capacity: usize,
) -> bool {
    with_web(|web| {
        let bytes = &web.bytes[..header_len];
        let receiver = web.receiver.as_mut().expect("worklet instance");
        if receiver.music.contains_key(&key) {
            return false;
        }
        let Ok(layout) = thrum_audio_format::MusicLayout::open(bytes) else {
            return false;
        };
        if layout.layers() > receiver.music_layers {
            return false;
        }
        let Ok(queue) = Progressive::new(layout, bytes, block_capacity) else {
            return false;
        };
        let Some(slot) = receiver.tracks.try_add(Track {
            key,
            data: Data::Progressive(queue),
        }) else {
            return false;
        };
        receiver.music.insert(key, (slot, 0));
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_feed_music_block(
    key: u32,
    start_frame: u32,
    length: usize,
) -> bool {
    with_web(|web| {
        let bytes = &web.bytes[..length];
        let receiver = web.receiver.as_mut().expect("worklet instance");
        let Some(&(slot, _)) = receiver.music.get(&key) else {
            return false;
        };
        let Data::Progressive(queue) = &receiver.tracks.get(slot).data else {
            return false;
        };
        matches!(queue.push_at(start_frame, bytes), Ok(BlockFeed::Accepted))
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_progressive_consumed() -> usize {
    with_web(|web| {
        let receiver = web.receiver.as_mut().expect("worklet instance");
        let words = web.rows.as_flattened_mut();
        let mut count = 0;
        for (&key, &(slot, _)) in &receiver.music {
            if let Data::Progressive(queue) = &receiver.tracks.get(slot).data {
                if count * 2 + 1 >= words.len() {
                    break;
                }
                words[count * 2] = u64::from(key);
                words[count * 2 + 1] = queue.consumed() as u64;
                count += 1;
            }
        }
        count
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_music(key: u32, length: usize, first: bool) -> bool {
    with_web(|web| {
        let bytes = &web.bytes[..length];
        let receiver = web.receiver.as_mut().expect("worklet instance");
        if first {
            if receiver.music.contains_key(&key) {
                return false;
            }
            let Ok((data, next)) = Handle::music_transfer(bytes, receiver.music_layers) else {
                return false;
            };
            let Some(slot) = receiver.tracks.try_add(Track { key, data }) else {
                return false;
            };
            receiver.music.insert(key, (slot, next));
            true
        } else {
            let Some((slot, next)) = receiver.music.get_mut(&key) else {
                return false;
            };
            let Data::Arriving(transfer) = &receiver.tracks.get(*slot).data else {
                return false;
            };
            transfer.append(bytes, next).is_ok()
        }
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_frame(commands: usize, snapshot: usize, epoch: u64) {
    with_web(|web| {
        let receiver = web.receiver.as_mut().expect("worklet instance");
        let connection = &mut web.connection;
        assert!(commands <= connection.commands - connection.mix.web_pending());
        if snapshot > 0 {
            assert!(snapshot <= connection.emitters + 3);
            receiver.restore(
                &mut connection.mix,
                epoch,
                &web.rows[commands..commands + snapshot],
            );
        }
        for row in &web.rows[..commands] {
            connection.handle.web_enqueue(wire::read_command(
                row,
                |slot| receiver.lease(slot),
                |key, id| receiver.music_selection(key, id),
            ));
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_stop(epoch: u64) {
    with_web(|web| web.connection.mix.web_stop(epoch));
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_seed_record() {
    with_web(|web| {
        web.connection
            .mix
            .web_seed_record(wire::read_record(web.rows[0]));
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_checkpoint() -> usize {
    with_web(|web| {
        let mix = &web.connection.mix;
        wire::write_music_checkpoint(
            mix.web_music_checkpoint(),
            &mut web.rows[..MUSIC_CHECKPOINT_ROWS],
        );
        let mut count = MUSIC_CHECKPOINT_ROWS;
        let mut seen = BTreeSet::new();
        for (id, phase, key) in mix.web_emitter_sources() {
            // A partial reassignment can leave two slots naming one emitter. Keep
            // the first slot's phase and product together, as on native restore.
            if !seen.insert(id) {
                continue;
            }
            web.rows[count][..3].copy_from_slice(&[id, phase.to_bits(), key as u64]);
            count += 1;
        }
        count
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_restore(count: usize) {
    with_web(|web| {
        let receiver = web.receiver.as_mut().expect("worklet instance");
        assert!(
            count >= MUSIC_CHECKPOINT_ROWS
                && count <= MUSIC_CHECKPOINT_ROWS + web.connection.emitters
        );
        web.connection
            .mix
            .web_restore_music(wire::read_music_checkpoint(
                &web.rows[..count],
                |key, id| receiver.music_selection(key, id),
            ));
        receiver.phases.extend(
            web.rows[MUSIC_CHECKPOINT_ROWS..count]
                .iter()
                .map(|row| (row[0], f64::from_bits(row[1]))),
        );
        receiver.phases.sort_unstable_by_key(|&(id, _)| id);
    });
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_pending() -> usize {
    with_web(|web| web.connection.mix.web_pending())
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_reply() -> usize {
    with_web(|web| {
        let mut count = 0;
        let mut record = web.connection.mix.web_record();
        let rows = &mut web.rows[1..=web.connection.outcomes];
        web.connection.handle.read_outcomes(|outcome| {
            rows[count] = wire::outcome(outcome);
            count += 1;
        });
        record.outcomes_lost = web.connection.handle.record().outcomes_lost;
        web.rows[0] = wire::record(record);
        count
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_observe(play: u64) {
    with_web(|web| web.connection.mix.web_observe(PlayNumber(play)));
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_worklet_observed() -> bool {
    with_web(|web| {
        let Some((frame, pitch, limit)) = web.connection.mix.web_observed() else {
            return false;
        };
        web.rows[0][..3].copy_from_slice(&[
            frame,
            wire::float(pitch),
            limit.map_or(0, |value| value.get() as u64),
        ]);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_pull(frames: usize) -> usize {
    with_web(|web| {
        let written = frames.min(web.output.len() / 2);
        web.connection.mix.pull(&mut web.output[..written * 2]);
        written
    })
}

#[unsafe(no_mangle)]
extern "C" fn audio_web_samples() -> *const f32 {
    with_web(|web| web.output.as_ptr())
}
