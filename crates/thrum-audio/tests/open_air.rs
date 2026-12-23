//! What a 3D place does to a voice: treble lost with distance, and walls in between.

use thrum_audio::{Config, Handle, Listener, Mix, Place, SoundId, VoiceSettings};

use crate::support::{audio, exact, pull, steps};

const LISTENER: Listener = Listener {
    position: [0.0; 3],
    right: [1.0, 0.0, 0.0],
    near: 1.0,
    air: 40.0,
};

fn at(x: f32, z: f32) -> VoiceSettings {
    VoiceSettings {
        place: Some(Place {
            position: [x, 0.0, z],
            radius: f32::INFINITY,
        }),
        ..VoiceSettings::default()
    }
}

/// A square wave of `period` frames.
fn wave(handle: &mut Handle, period: usize) -> SoundId {
    let samples: Vec<i16> = (0..period * 200)
        .map(|frame| {
            if frame % period < period / 2 {
                8000
            } else {
                -8000
            }
        })
        .collect();
    handle.add_sound(samples.into(), 1).expect("valid sound")
}

fn level(frames: &[[f32; 2]], ear: usize) -> f32 {
    let sum: f32 = frames.iter().map(|frame| frame[ear] * frame[ear]).sum();
    (sum / frames.len() as f32).sqrt()
}

/// The level of a looped wave once it has settled.
fn settled(period: usize, settings: VoiceSettings) -> f32 {
    let (mut handle, mut mix) = audio(Config::default());
    let sound = wave(&mut handle, period);
    handle.set_listener(LISTENER);
    handle.start_emitter(sound, settings).expect("an emitter");
    handle.update();
    drop(pull(&mut mix, 1024));
    level(&pull(&mut mix, 2048), 0)
}

#[test]
fn distance_takes_treble_and_leaves_bass() {
    // 12 kHz and 187 Hz. An endless radius keeps the level, so only the air is heard.
    let [treble, bass] = [4, 256].map(|period| {
        let near = settled(period, at(0.0, -1.0));
        [40.0, 200.0].map(|away: f32| settled(period, at(0.0, -away)) / near)
    });
    assert!(treble[0] < 0.85 && treble[1] < 0.45, "{treble:?}");
    assert!(treble[1] < treble[0]);
    assert!(bass[0] > 0.98 && bass[1] > 0.93, "{bass:?}");
}

#[test]
fn a_wall_takes_level_and_most_of_the_treble() {
    let behind = VoiceSettings {
        muffle: 1.0,
        ..at(0.0, -5.0)
    };
    let bass = settled(1024, behind) / settled(1024, at(0.0, -5.0));
    let treble = settled(4, behind) / settled(4, at(0.0, -5.0));
    assert!((0.17..0.23).contains(&bass), "{bass}");
    assert!(treble < bass / 5.0, "{treble}");
    let half = VoiceSettings {
        muffle: 0.5,
        ..behind
    };
    let half = settled(4, half) / settled(4, at(0.0, -5.0));
    assert!(half > treble * 2.0 && half < 0.61, "{half}");
}

#[test]
fn a_wall_that_comes_between_closes_without_a_step() {
    let config = Config::default();
    let (mut handle, mut mix) = audio(config);
    let sound = handle
        .add_sound(vec![8192; 512].into(), 1)
        .expect("valid sound");
    handle.set_listener(LISTENER);
    let emitter = handle.start_emitter(sound, at(0.0, -2.0)).expect("emitter");
    handle.update();
    drop(pull(&mut mix, 1024));
    let mut frames = pull(&mut mix, 64);
    handle.set_emitter(
        emitter,
        VoiceSettings {
            muffle: 1.0,
            ..at(0.0, -2.0)
        },
    );
    handle.update();
    frames.extend(pull(&mut mix, 1024));
    steps(&frames, 0.25 * config.glide_step);
    assert!(frames[1000][0] < frames[0][0] * 0.23);
}

/// A sound with nothing to lose plays the bits it always has: a 2D listener sets no air.
#[test]
fn a_sound_without_air_or_wall_keeps_its_bits() {
    let hear = |listener: Listener, settings: VoiceSettings| {
        let (mut handle, mut mix): (Handle, Mix) = audio(Config::default());
        let sound = wave(&mut handle, 6);
        handle.set_listener(listener);
        handle.start_emitter(sound, settings).expect("emitter");
        handle.update();
        pull(&mut mix, 700)
    };
    let flat = Listener {
        air: 0.0,
        ..LISTENER
    };
    let unplaced = VoiceSettings::default();
    for (a, b) in hear(flat, unplaced).iter().zip(&hear(LISTENER, unplaced)) {
        exact(*a, *b);
    }
    let there = hear(flat, at(0.0, -3.0));
    for (a, b) in there.iter().zip(&hear(flat, unplaced)) {
        exact(*a, *b);
    }
}

#[test]
fn fewer_emitters_than_the_mix_holds_can_be_let_sound() {
    let (mut handle, mut mix) = audio(Config {
        emitters: 4,
        ..Config::default()
    });
    let sound = wave(&mut handle, 64);
    let emitters = [0.4, 0.3, 0.2, 0.1].map(|volume| {
        let settings = VoiceSettings {
            volume,
            ..VoiceSettings::default()
        };
        handle.start_emitter(sound, settings).expect("emitter")
    });
    for limit in [2, 9, 1, 0] {
        handle.set_emitter_limit(limit);
        handle.update();
        let voiced = emitters.map(|emitter| handle.emitter_voiced(emitter));
        assert_eq!(voiced, [0, 1, 2, 3].map(|index| index < limit));
        drop(pull(&mut mix, 256));
        assert_eq!(handle.record().voices, limit.min(4));
    }
}

/// The run that `scripts/audio.py module` also makes in Chrome's module: a sound ahead of a
/// camera that turns goes round from its left to its right, by the same samples on each target.
#[test]
fn a_turning_camera_takes_a_sound_from_left_to_right() {
    let mut run = thrum_audio::diagnostics::TurningRun::new().unwrap();
    let mut digest = thrum_audio::diagnostics::Digest::default();
    let mut share = Vec::new();
    let mut loudness = Vec::new();
    // Eight pictures at a time, in the browser's own buffer size.
    'run: loop {
        let mut sums = [0.0_f32; 2];
        for _ in 0..50 {
            let mut buffer = [0.0; 256];
            let count = run.pull(&mut buffer);
            if count == 0 {
                break 'run;
            }
            digest.write(&buffer[..count * 2]);
            for (index, sample) in buffer.iter().enumerate() {
                sums[index % 2] += sample.abs();
            }
        }
        share.push(sums[1] / (sums[0] + sums[1]));
        loudness.push(sums[0] + sums[1]);
    }
    assert_eq!(share.len(), 8);
    assert!(share[0] < 0.15 && share[7] > 0.85, "{share:?}");
    assert!(share.is_sorted(), "{share:?}");
    assert!(loudness[4] < 0.5 * loudness[3], "the wall: {loudness:?}");
    assert_eq!(
        format!("{:016x}", digest.finish()),
        include_str!("turning.digest").trim(),
        "the arithmetic changed; Chrome must agree with the new digest"
    );
}
