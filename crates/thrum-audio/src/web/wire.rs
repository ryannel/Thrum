//! Fixed, little-endian rows exchanged only between instances of the same compiled module.

use std::num::NonZeroUsize;

use crate::{
    Fate, Listener, MusicId, Outcome, Place, Play, PlayNumber, Record, SoundId, VoiceSettings,
    Volumes,
    mix::{
        Command, EmitterVoice, StateChange,
        music::{
            MusicChange, Request,
            checkpoint::{MusicCheckpoint, StreamCheckpoint},
        },
    },
    samples::Lease,
};

pub(super) const WORDS: usize = 19;
pub(super) type Row = [u64; WORDS];
pub(super) const MUSIC_CHECKPOINT_ROWS: usize = 4;

const PLAY: u64 = 1;
const STOP: u64 = 2;
const LISTENER: u64 = 3;
const VOLUMES: u64 = 4;
const MUSIC: u64 = 5;
const EMITTER: u64 = 6;

fn index(word: u64) -> usize {
    usize::try_from(word).expect("word originated as an index")
}

fn f32_from(word: u64) -> f32 {
    f32::from_bits(u32::try_from(word).expect("word originated as f32"))
}

pub(super) fn float(value: f32) -> u64 {
    u64::from(value.to_bits())
}

fn optional(value: Option<u64>) -> u64 {
    value.map_or(0, |value| value + 1)
}

pub(super) fn outcome(value: Outcome) -> Row {
    let mut row = [0; WORDS];
    row[..6].copy_from_slice(&[
        value.number.0,
        value.event,
        value.tick.unwrap_or_default(),
        u64::from(value.tick.is_some()),
        value.epoch,
        value.fate as u64,
    ]);
    row
}

pub(super) fn read_outcome(row: &[u64]) -> Outcome {
    Outcome {
        number: PlayNumber(row[0]),
        event: row[1],
        tick: (row[3] != 0).then_some(row[2]),
        epoch: row[4],
        fate: Fate::ALL[index(row[5])],
    }
}

fn settings(value: VoiceSettings) -> [u64; 7] {
    let mut words = [float(value.volume), float(value.pitch), 0, 0, 0, 0, 0];
    if let Some(place) = value.place {
        words[2] = 1;
        words[3..6].copy_from_slice(&place.position.map(float));
        words[6] = float(place.radius);
    }
    words
}

fn xyz(words: &[u64]) -> [f32; 3] {
    [f32_from(words[0]), f32_from(words[1]), f32_from(words[2])]
}

fn read_settings(words: &[u64]) -> VoiceSettings {
    VoiceSettings {
        volume: f32_from(words[0]),
        pitch: f32_from(words[1]),
        place: (words[2] != 0).then(|| Place {
            position: xyz(&words[3..]),
            radius: f32_from(words[6]),
        }),
    }
}

pub(super) fn command(value: &Command) -> Row {
    let mut row = [0; WORDS];
    match value {
        Command::Play(play, result, samples) => {
            row[..5].copy_from_slice(&[
                PLAY,
                play.sound.0,
                samples.index() as u64,
                play.limit.map_or(0, |limit| limit.get() as u64),
                0,
            ]);
            row[5..12].copy_from_slice(&settings(play.settings));
            row[12..18].copy_from_slice(&outcome(*result)[..6]);
        }
        Command::Stop(number) => {
            row[0] = STOP;
            row[1] = number.0;
        }
        Command::State(revision, change) => return state(*revision, change),
    }
    row
}

pub(super) fn state(revision: u64, change: &StateChange) -> Row {
    let mut row = [0; WORDS];
    row[1] = revision;
    match change {
        StateChange::Listener(listener) => {
            row[0] = LISTENER;
            row[2..5].copy_from_slice(&listener.position.map(float));
            row[5..8].copy_from_slice(&listener.right.map(float));
            row[8] = float(listener.near);
        }
        StateChange::Volumes(volumes) => {
            row[0] = VOLUMES;
            row[2..5].copy_from_slice(&[volumes.master, volumes.music, volumes.effects].map(float));
        }
        StateChange::Music(change) => {
            row[0] = MUSIC;
            row[2] = optional(change.request.track.map(|id| id.index() as u64));
            row[3] = u64::from(change.request.frames);
            row[4] = change.number;
        }
        StateChange::Emitter(slot, voice, range_exit) => {
            row[0] = EMITTER;
            row[2] = *slot as u64;
            row[3] = optional(*range_exit);
            if let Some(voice) = voice {
                snapshot_emitter(&mut row, revision, *slot, voice);
            }
        }
    }
    row
}

pub(super) fn snapshot_emitter(row: &mut Row, revision: u64, slot: usize, voice: &EmitterVoice) {
    row[..3].copy_from_slice(&[EMITTER, revision, slot as u64]);
    row[4..9].copy_from_slice(&[
        1,
        voice.identity,
        voice.sound.0,
        voice.samples.index() as u64,
        u64::from(voice.held),
    ]);
    row[9..16].copy_from_slice(&settings(voice.settings));
}

pub(super) fn read_command(row: &Row, lease: impl FnOnce(usize) -> Lease) -> Command {
    let change = match row[0] {
        PLAY => {
            let result = read_outcome(&row[12..]);
            return Command::Play(
                Play {
                    sound: SoundId(row[1]),
                    limit: NonZeroUsize::new(index(row[3])),
                    settings: read_settings(&row[5..]),
                    event: result.event,
                    tick: result.tick,
                },
                result,
                lease(index(row[2])),
            );
        }
        STOP => return Command::Stop(PlayNumber(row[1])),
        LISTENER => StateChange::Listener(Listener {
            position: xyz(&row[2..]),
            right: xyz(&row[5..]),
            near: f32_from(row[8]),
        }),
        VOLUMES => StateChange::Volumes(Volumes {
            master: f32_from(row[2]),
            music: f32_from(row[3]),
            effects: f32_from(row[4]),
        }),
        MUSIC => StateChange::Music(MusicChange {
            request: Request {
                track: row[2].checked_sub(1).map(|id| MusicId(index(id))),
                frames: u32::try_from(row[3]).expect("serialized frame count"),
            },
            number: row[4],
        }),
        EMITTER => StateChange::Emitter(
            index(row[2]),
            (row[4] != 0).then(|| EmitterVoice {
                identity: row[5],
                sound: SoundId(row[6]),
                settings: read_settings(&row[9..]),
                held: row[8] != 0,
                samples: lease(index(row[7])),
            }),
            row[3].checked_sub(1),
        ),
        _ => unreachable!("the page and worklet use the same wire format"),
    };
    Command::State(row[1], change)
}

pub(super) fn record(value: Record) -> Row {
    let mut row = [0; WORDS];
    row[..10].copy_from_slice(&[
        value.voices as u64,
        value.peak_voices as u64,
        value.displaced,
        value.interrupted_voices,
        value.clipped_frames,
        value.frames,
        value.music_streams as u64,
        optional(value.current_track.map(|id| id.index() as u64)),
        u64::from(value.music_position.unwrap_or_default()),
        value.music_underrun_frames,
    ]);
    row[10..18].copy_from_slice(&value.fates);
    row[18] = value.outcomes_lost;
    row
}

pub(super) fn read_record(row: Row) -> Record {
    Record {
        voices: index(row[0]),
        peak_voices: index(row[1]),
        displaced: row[2],
        interrupted_voices: row[3],
        clipped_frames: row[4],
        frames: row[5],
        music_streams: index(row[6]),
        current_track: row[7].checked_sub(1).map(|id| MusicId(index(id))),
        music_position: (row[7] != 0).then(|| u32::try_from(row[8]).expect("serialized position")),
        music_underrun_frames: row[9],
        fates: row[10..18].try_into().expect("one count per fate"),
        outcomes_lost: row[18],
        ..Record::default()
    }
}

pub(super) fn write_music_checkpoint(checkpoint: MusicCheckpoint, rows: &mut [Row]) {
    let [header, streams @ ..] = rows else {
        unreachable!("music checkpoint always includes a header");
    };
    let (elapsed, length) = checkpoint.fade.unwrap_or_default();
    let request = checkpoint.pending;
    header[..7].copy_from_slice(&[
        checkpoint.last_command,
        optional(checkpoint.current.map(|slot| slot as u64)),
        u64::from(elapsed),
        u64::from(length),
        optional(
            request
                .and_then(|req| req.track)
                .map(|id| id.index() as u64),
        ),
        request.map_or(0, |req| u64::from(req.frames)),
        u64::from(request.is_some()),
    ]);
    for (row, stream) in streams.iter_mut().zip(checkpoint.streams) {
        row[..3].copy_from_slice(&stream.map_or([0; 3], |stream| {
            [
                stream.id.index() as u64 + 1,
                u64::from(stream.position),
                float(stream.outgoing_gain),
            ]
        }));
    }
}

pub(super) fn read_music_checkpoint(rows: &[Row]) -> MusicCheckpoint {
    let [header, ref streams @ ..] = rows[..MUSIC_CHECKPOINT_ROWS] else {
        unreachable!("music checkpoint always includes three stream slots");
    };
    let frame = |word| u32::try_from(word).expect("serialized frame count");
    let track = |word: u64| word.checked_sub(1).map(|id| MusicId(index(id)));
    MusicCheckpoint {
        last_command: header[0],
        current: header[1].checked_sub(1).map(index),
        fade: (header[3] != 0).then(|| (frame(header[2]), frame(header[3]))),
        pending: (header[6] != 0).then(|| Request {
            track: track(header[4]),
            frames: frame(header[5]),
        }),
        streams: std::array::from_fn(|slot| {
            let row = &streams[slot];
            track(row[0]).map(|id| StreamCheckpoint {
                id,
                position: frame(row[1]),
                outgoing_gain: f32_from(row[2]),
            })
        }),
    }
}
