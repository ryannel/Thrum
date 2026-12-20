use std::sync::Arc;

use thrum_audio::{Config, Error, Handle, Mix, MusicId, Record, VoiceSettings, Volumes};
use thrum_audio_format::{
    MusicLayout, MusicProduct, music_header,
    qoa::{self, Cursor, FRAME_SAMPLES},
};
use thrum_test_support::allocations::count;

use crate::support::nonfinite_call;

const RATE: usize = 48_000;
const RAMP: usize = 128;
const TRACK: &[u8] = include_bytes!("fixtures/audio/track-a.music");
const QUIET: &[u8] = include_bytes!("fixtures/audio/quiet.music");
const TRACKS: [&[u8]; 5] = [
    include_bytes!("fixtures/audio/stream-0.music"),
    include_bytes!("fixtures/audio/stream-1.music"),
    include_bytes!("fixtures/audio/stream-2.music"),
    include_bytes!("fixtures/audio/stream-3.music"),
    include_bytes!("fixtures/audio/stream-4.music"),
];

struct Scene {
    handle: Handle,
    mix: Mix,
}

impl Scene {
    fn new() -> Self {
        let (handle, mut mix) = Handle::new(Config::default()).expect("audio");
        mix.start_pulling();
        Self { handle, mix }
    }

    fn say(&mut self, track: Option<MusicId>, frames: usize) {
        self.handle
            .say_music(track, frames as f64 / RATE as f64)
            .expect("music request");
    }

    fn frame(&mut self) -> [f32; 2] {
        let mut output = [0.0; 2];
        self.mix.pull(&mut output);
        output
    }

    fn advance(&mut self, frames: usize) {
        let mut output = [0.0; 2048];
        let mut remaining = frames;
        while remaining != 0 {
            let pull = remaining.min(output.len() / 2);
            self.mix.pull(&mut output[..2 * pull]);
            remaining -= pull;
        }
    }
}

pub(crate) fn decode(bytes: &[u8]) -> Vec<[f32; 2]> {
    let product = MusicProduct::open(bytes).expect("cooked fixture");
    let mut cursor = Cursor::default();
    std::iter::from_fn(|| cursor.next(product.layout(), bytes))
        .map(|frame| frame.map(|sample| f32::from(sample) / 32_768.0))
        .collect()
}

fn exact(left: [f32; 2], right: [f32; 2]) {
    assert_eq!(left.map(f32::to_bits), right.map(f32::to_bits));
}

fn close(observed: f32, expected: f32) {
    assert!(
        (observed - expected).abs() <= 0.01,
        "observed {observed}, expected {expected}"
    );
}

#[test]
fn nonfinite_fades_are_counted_and_leave_music_playing() {
    let mut scene = Scene::new();
    let track = scene.handle.add_music(TRACK).expect("proof track");
    scene.say(Some(track), RAMP);
    scene.advance(RAMP);
    let original = decode(TRACK);
    for (attempt, seconds) in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY]
        .into_iter()
        .enumerate()
    {
        if let Some(result) = nonfinite_call(|| scene.handle.say_music(None, seconds)) {
            assert!(matches!(result, Err(Error::FadeTime)));
        }
        assert_eq!(scene.handle.record().bad_values, (attempt + 1) as u64);
        exact(scene.frame(), original[RAMP + attempt]);
    }
}

// The reference run has all quiet witnesses. Each other run changes just one track's
// PCM. Subtracting its reference isolates that track even when three play together.
struct Probes {
    scenes: [Scene; 6],
    ids: [[MusicId; 5]; 6],
    original: [Vec<[f32; 2]>; 5],
    quiet: f32,
    track_start: [usize; 5],
    frame: usize,
}

impl Probes {
    fn new() -> Self {
        let mut scenes = std::array::from_fn(|_| Scene::new());
        let ids = std::array::from_fn(|probe| {
            std::array::from_fn(|track| {
                let bytes = if probe == track { TRACKS[track] } else { QUIET };
                scenes[probe].handle.add_music(bytes).expect("proof track")
            })
        });
        Self {
            scenes,
            ids,
            original: TRACKS.map(decode),
            quiet: decode(QUIET)[0][0],
            track_start: [0; 5],
            frame: 0,
        }
    }

    fn say(&mut self, track: Option<usize>, fade: usize) {
        for (scene, ids) in self.scenes.iter_mut().zip(self.ids) {
            scene.say(track.map(|i| ids[i]), fade);
        }
    }

    fn start_at(&mut self, track: usize, frame: usize) {
        self.track_start[track] = frame;
    }

    fn current(&self, track: Option<usize>, streams: usize) -> Record {
        let record = self.scenes[0].handle.record();
        assert_eq!(record.current_track, track.map(|i| self.ids[0][i]));
        assert_eq!(record.music_streams, streams);
        record
    }

    fn frame(&mut self) -> [f32; 5] {
        let reference = self.scenes[5].frame()[0];
        let gains = std::array::from_fn(|track| {
            let sample = self.scenes[track].frame()[0];
            let original = &self.original[track];
            let at = self.frame.saturating_sub(self.track_start[track]) % original.len();
            (sample - reference) / (original[at][0] - self.quiet)
        });
        self.frame += 1;
        gains
    }

    fn steady(&mut self) {
        self.say(Some(0), 0);
        for frame in 0..=RAMP {
            close(self.frame()[0], progress(frame, RAMP).sqrt());
        }
        self.current(Some(0), 1);
    }
}

fn progress(frame: usize, length: usize) -> f32 {
    frame as f32 / length as f32
}

#[test]
fn first_frame_minimum_ramp_and_exact_loops_at_any_track_position() {
    let samples = decode(TRACK);
    for point in [Some(0), Some(377), Some(samples.len() - 1), None] {
        let mut bytes = TRACK.to_vec();
        bytes[20..24].copy_from_slice(
            &point
                .map_or(u32::MAX, |point| {
                    u32::try_from(point).expect("short loop point")
                })
                .to_le_bytes(),
        );
        let mut scene = Scene::new();
        let track = scene.handle.add_music(&bytes).expect("track");
        scene.say(Some(track), 0);
        let mut position = 0;
        let total = samples.len() + 3 * (samples.len() - point.unwrap_or(0));
        for frame in 0..total {
            let observed = scene.frame();
            if let Some(sample) = samples.get(position) {
                let gain = progress(frame.min(RAMP), RAMP).sqrt();
                let expected = if frame >= RAMP {
                    *sample
                } else {
                    sample.map(|sample| sample * gain)
                };
                exact(observed, expected);
                position += 1;
                if position == samples.len() {
                    position = point.unwrap_or(position);
                }
            } else {
                exact(observed, [0.0; 2]);
            }
        }
        let record = scene.handle.record();
        assert_eq!(record.music_streams, usize::from(point.is_some()));
        assert_eq!(record.current_track, point.map(|_| track));
        assert_eq!(
            record.music_position,
            point.map(|_| u32::try_from(position).expect("short track"))
        );
    }
}

#[test]
fn saying_current_track_preserves_position_and_one_stream() {
    let samples = decode(TRACK);
    let mut scene = Scene::new();
    let track = scene.handle.add_music(TRACK).expect("track");
    scene.say(Some(track), 0);
    scene.advance(357);
    scene.say(Some(track), RATE);
    exact(scene.frame(), samples[357]);
    let record = scene.handle.record();
    assert_eq!(record.current_track, Some(track));
    assert_eq!(record.music_position, Some(358));
    assert_eq!(record.music_streams, 1);
}

#[test]
fn one_second_crossfade_is_equal_power_and_monotone() {
    let mut probes = Probes::new();
    probes.steady();
    probes.start_at(1, probes.frame);
    probes.say(Some(1), RATE);
    let mut previous = [1.0, 0.0];
    for frame in 0..=RATE {
        let gains = probes.frame();
        let t = progress(frame, RATE);
        close(gains[0], (1.0 - t).sqrt());
        close(gains[1], t.sqrt());
        assert!(gains[0] <= previous[0] + 0.000_001 && gains[1] >= previous[1] - 0.000_001);
        previous = [gains[0], gains[1]];
    }
    probes.current(Some(1), 1);
    let gains = probes.frame();
    close(gains[0], 0.0);
    close(gains[1], 1.0);
}

#[test]
fn interrupted_crossfade_keeps_power_and_both_outgoing_streams() {
    for interruption in [RATE / 20, RATE / 2] {
        let mut probes = Probes::new();
        probes.steady();
        probes.start_at(1, probes.frame);
        probes.say(Some(1), RATE);
        for frame in 0..interruption {
            let [a, b, c, _, _] = probes.frame();
            let t = progress(frame, RATE);
            close(a, (1.0 - t).sqrt());
            close(b, t.sqrt());
            assert!((a * a + b * b + c * c - 1.0).abs() <= 0.04);
        }
        probes.start_at(2, probes.frame);
        probes.say(Some(2), RATE);
        let s = progress(interruption, RATE);
        let mut previous = [(1.0 - s).sqrt(), s.sqrt(), 0.0];
        for frame in 0..=RATE {
            let [a, b, c, _, _] = probes.frame();
            let t = progress(frame, RATE);
            close(a, (1.0 - s).sqrt() * (1.0 - t).sqrt());
            close(b, s.sqrt() * (1.0 - t).sqrt());
            close(c, t.sqrt());
            assert!((a * a + b * b + c * c - 1.0).abs() <= 0.04);
            assert!(
                a <= previous[0] + 0.000_001
                    && b <= previous[1] + 0.000_001
                    && c >= previous[2] - 0.000_001
            );
            probes.current(Some(2), if frame + 1 < RATE { 3 } else { 1 });
            previous = [a, b, c];
        }
    }
}

#[test]
fn latest_waiting_music_wins_or_current_track_withdraws_it() {
    for withdraw in [false, true] {
        let mut probes = Probes::new();
        probes.steady();
        probes.start_at(1, probes.frame);
        probes.say(Some(1), RATE);
        for _ in 0..2000 {
            probes.frame();
        }
        probes.start_at(2, probes.frame);
        probes.say(Some(2), RATE);
        probes.frame();
        probes.current(Some(2), 3);
        probes.say(Some(3), RATE / 3);
        probes.frame();
        let next = if withdraw { 2 } else { 4 };
        probes.say(Some(next), RATE / 4);
        for _ in 2..RATE {
            let [_, _, _, fourth, fifth] = probes.frame();
            close(fourth, 0.0);
            close(fifth, 0.0);
            assert!(probes.scenes[0].handle.record().music_streams <= 3);
        }
        probes.current(Some(next), if withdraw { 1 } else { 2 });
        probes.start_at(4, probes.frame);
        for frame in 0..=RATE / 4 {
            let [a, b, c, d, e] = probes.frame();
            let t = if withdraw {
                0.0
            } else {
                progress(frame, RATE / 4)
            };
            close(a, 0.0);
            close(b, 0.0);
            close(c, (1.0 - t).sqrt());
            close(d, 0.0);
            close(e, t.sqrt());
        }
        probes.current(Some(next), 1);
    }
}

#[test]
fn silence_fades_all_streams_immediately_and_frees_the_slots() {
    for interrupt in [false, true] {
        let mut probes = Probes::new();
        probes.steady();
        let mut start = [1.0, 0.0, 0.0];
        if interrupt {
            probes.start_at(1, probes.frame);
            probes.say(Some(1), RATE);
            for _ in 0..RATE / 2 {
                probes.frame();
            }
            probes.start_at(2, probes.frame);
            probes.say(Some(2), RATE);
            for _ in 0..RATE / 2 {
                probes.frame();
            }
            probes.current(Some(2), 3);
            probes.say(Some(3), RATE);
            start = [0.5, 0.5, 0.5_f32.sqrt()];
        }
        probes.say(None, RATE);
        for frame in 0..=RATE {
            let gains = probes.frame();
            for (observed, start) in gains.into_iter().take(3).zip(start) {
                close(observed, start * (1.0 - progress(frame, RATE)).sqrt());
            }
            close(gains[3], 0.0);
        }
        probes.current(None, 0);
    }
}

#[test]
fn master_and_music_glide_but_effects_and_emitter_holds_leave_music_alone() {
    let mut scene = Scene::new();
    let track = scene.handle.add_music(TRACK).expect("track");
    let sample = decode(TRACK);
    let sound = scene
        .handle
        .add_sound(Arc::from([0_i16]), 1)
        .expect("emitter sample");
    let emitter = scene
        .handle
        .start_emitter(sound, VoiceSettings::default())
        .expect("emitter");
    scene.handle.update();
    scene.say(Some(track), 0);
    scene.advance(RAMP);
    scene.handle.set_volumes(Volumes {
        effects: 0.0,
        ..Volumes::default()
    });
    scene.handle.hold_emitter(emitter, true);
    scene.handle.update();
    for frame in 0..RAMP {
        exact(scene.frame(), sample[RAMP + frame]);
    }
    scene.handle.set_volumes(Volumes {
        master: 0.5,
        music: 0.75,
        effects: 0.0,
    });
    for frame in 0..RAMP {
        let stepped = progress(frame, RAMP);
        let gain = (1.0 - stepped).max(0.5) * (1.0 - stepped).max(0.75);
        exact(
            scene.frame(),
            sample[2 * RAMP + frame].map(|sample| sample * gain),
        );
    }
}

#[test]
fn incomplete_slices_underrun_and_resume_at_the_same_sample() {
    let layout = MusicLayout::open(TRACK).expect("track");
    let first_slice = MusicLayout::HEADER_BYTES + 8 + 16 + 8;
    let mut scene = Scene::new();
    let track = scene
        .handle
        .begin_music(&TRACK[..MusicLayout::HEADER_BYTES])
        .expect("first piece");
    let mut invalid = TRACK[MusicLayout::HEADER_BYTES..first_slice].to_vec();
    invalid[0] = 3;
    assert!(scene.handle.append_music(track, &invalid).is_err());
    scene
        .handle
        .append_music(track, &TRACK[MusicLayout::HEADER_BYTES..first_slice])
        .expect("valid retry");
    scene.say(Some(track), 0);
    scene.advance(20);
    for _ in 20..RAMP {
        exact(scene.frame(), [0.0; 2]);
    }
    assert_eq!(scene.handle.record().music_position, Some(20));
    assert_eq!(
        scene.handle.record().music_underrun_frames,
        (RAMP - 20) as u64
    );
    scene
        .handle
        .append_music(track, &TRACK[first_slice..first_slice + 3])
        .expect("partial slice");
    exact(scene.frame(), [0.0; 2]);
    assert_eq!(scene.handle.record().music_position, Some(20));
    scene
        .handle
        .append_music(track, &TRACK[first_slice + 3..layout.byte_len()])
        .expect("rest of track");
    exact(scene.frame(), decode(TRACK)[20]);
    assert_eq!(scene.handle.record().music_position, Some(21));
    assert_eq!(
        scene.handle.record().music_underrun_frames,
        (RAMP - 19) as u64
    );
}

#[test]
fn adding_music_costs_only_cooked_bytes_and_three_streams_pull_without_allocating() {
    let mut scene = Scene::new();
    let frame = {
        let mut frame = qoa::frame_header(FRAME_SAMPLES, 1).to_vec();
        frame.resize(8 + 16 + 256 * 8, 0);
        frame
    };
    let allocations = [1, 6].map(|count_frames| {
        let length = count_frames * FRAME_SAMPLES;
        let mut bytes = music_header(length, 1, None).to_vec();
        bytes.extend(b"qoaf");
        bytes.extend(length.to_be_bytes());
        for _ in 0..count_frames {
            bytes.extend(&frame);
        }
        let (_, allocated) = count(|| scene.handle.add_music(&bytes).expect("track"));
        (bytes.len(), allocated)
    });
    assert_eq!(allocations[1].1.count, allocations[0].1.count);
    assert_eq!(
        allocations[1].1.bytes - allocations[0].1.bytes,
        (allocations[1].0 - allocations[0].0) as u64
    );

    let ids = TRACKS[..3]
        .iter()
        .map(|bytes| scene.handle.add_music(bytes).expect("looping track"))
        .collect::<Vec<_>>();
    scene.say(Some(ids[0]), 0);
    scene.advance(RAMP);
    scene.say(Some(ids[1]), RATE);
    scene.advance(RAMP);
    scene.say(Some(ids[2]), RATE);
    scene.advance(RAMP);
    assert_eq!(scene.handle.record().music_streams, 3);
    let ((), allocated) = count(|| scene.advance(4000));
    assert_eq!(scene.handle.record().music_streams, 3);
    assert_eq!(allocated.bytes, 0);
    assert_eq!(allocated.count, 0);
}
