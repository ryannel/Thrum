use crate::support::{audio, config, pcm, pull, stereo};
use thrum_audio::{
    Bus, Buses, Ducking, Handle, Mix, Play,
    diagnostics::{layered_fixture, single_layer_fixture},
};

const DUCK: Ducking = Ducking {
    floor: 0.25,
    attack: 0.125,
    release: 0.0625,
};
type Frame = [f32; 2];

fn start() -> (Handle, Mix) {
    let (mut h, mut m) = audio(config());
    track(&mut h, false);
    pull(&mut m, 8);
    (h, m)
}

fn track(h: &mut Handle, next: bool) {
    let id = h
        .add_music(&layered_fixture(23, Some(3), next, &["bass", "lead"]))
        .expect("two-layer loop");
    h.say_music_layers(Some(id), &[0.75, 0.5], 0.0)
        .expect("layer gains");
}

// Decode standalone, non-looping recordings. Apply loop, layer and fade laws here.
fn recording(next: bool) -> Vec<Frame> {
    let [a, b] = [0, 1].map(|i| crate::music::decode(&single_layer_fixture(23, None, next, i)));
    a.iter()
        .zip(b)
        .map(|(x, y)| std::array::from_fn(|c| x[c] * 0.75 + y[c] * 0.5))
        .collect()
}

fn at(track: &[Frame], n: usize) -> Frame {
    track[if n < 23 { n } else { 3 + (n - 23) % 20 }]
}

fn signal(seed: i16, len: i16, impulse: bool) -> Vec<[i16; 2]> {
    (0..len)
        .map(|i| {
            if impulse {
                if i == 0 { [4096, 0] } else { [0, 0] }
            } else {
                [seed + 17 * i, 11 * i - seed / 2]
            }
        })
        .collect()
}

fn play(h: &mut Handle, data: &[[i16; 2]], speech: bool, event: u64) {
    let id = stereo(h, data.as_flattened().to_vec());
    let play = Play::new(id, event);
    if speech {
        h.play_speech(play);
    } else {
        h.play(play);
    }
}

fn check(n: usize, got: Frame, want: Frame) {
    for (a, b) in got.into_iter().zip(want) {
        assert!((a - b).abs() < 3e-8, "frame {n}: {got:?} expected {want:?}");
    }
}

fn transition(dialogue: bool) {
    let (mut h, mut m) = start();
    let [a, b] = [false, true].map(recording);
    let effect = signal(1200, 52, false);
    let first = signal(500, 11, false);
    let second = signal(-850, 13, false);
    play(&mut h, &effect, false, 1);
    if dialogue {
        h.set_buses(Buses {
            ducking: DUCK,
            ..Buses::default()
        });
        play(&mut h, &first, true, 2);
    }
    let mut frames = pull(&mut m, 4);
    if dialogue {
        play(&mut h, &second, true, 3);
    }
    frames.extend(pull(&mut m, 2));
    track(&mut h, true);
    for count in [1, 9, 3, 14, 19] {
        frames.extend(pull(&mut m, count));
    }
    for (n, got) in frames.into_iter().enumerate() {
        let elapsed = n.saturating_sub(6);
        let t = elapsed.min(8) as f32 / 8.0;
        let duck = if !dialogue {
            1.0
        } else if n < 17 {
            (1.0 - (n + 1) as f32 / 8.0).max(0.25)
        } else {
            (0.25 + (n - 16) as f32 / 16.0).min(1.0)
        };
        check(
            n,
            got,
            std::array::from_fn(|c| {
                let music = at(&a, n + 8)[c] * (1.0 - t).sqrt() + at(&b, elapsed)[c] * t.sqrt();
                let speech = if dialogue {
                    pcm(first.get(n).copied().unwrap_or_default()[c])
                        + pcm(second.get(n.wrapping_sub(4)).copied().unwrap_or_default()[c])
                } else {
                    0.0
                };
                pcm(effect[n][c]) + speech + duck * music
            }),
        );
    }
}

fn isolated(selected: usize, filter: bool) {
    let (mut h, mut m) = start();
    let speech = signal(700, 32, filter && selected == 0);
    let effect = signal(-1200, 32, filter && selected == 1);
    let music = recording(false);
    let settings = |gain| {
        let mut buses = Buses {
            ducking: DUCK,
            ..Buses::default()
        };
        *[&mut buses.speech, &mut buses.effects, &mut buses.music][selected] = Bus {
            gain,
            low_pass: filter.then_some(0.5),
        };
        buses
    };
    h.set_buses(settings(if filter { 1.0 } else { 0.5 }));
    play(&mut h, &speech, true, 1);
    play(&mut h, &effect, false, 2);
    let mut frames = pull(&mut m, 9);
    if !filter {
        h.set_buses(settings(0.0));
    }
    frames.extend(pull(&mut m, 23));
    let mut history = [0.0; 2];
    for (n, got) in frames.into_iter().enumerate() {
        let gain = if filter {
            1.0
        } else {
            1.0 - (n.min(4) + n.saturating_sub(9).min(4)) as f32 / 8.0
        };
        let duck = if selected == 0 && !filter && n >= 13 {
            (0.25 + (n - 12) as f32 / 16.0).min(1.0)
        } else {
            (1.0 - (n + 1) as f32 / 8.0).max(0.25)
        };
        check(
            n,
            got,
            std::array::from_fn(|c| {
                let mut inputs = [pcm(speech[n][c]), pcm(effect[n][c]), at(&music, n + 8)[c]];
                history[c] = if filter {
                    f32::midpoint(history[c], inputs[selected])
                } else {
                    inputs[selected] * gain
                };
                inputs[selected] = history[c];
                inputs[0] + inputs[1] + duck * inputs[2]
            }),
        );
    }
}

mod reference {
    use super::*;
    #[test]
    fn stopped_speech_keeps_its_route_until_the_last_release_sample() {
        let (mut h, mut m) = start();
        h.set_buses(Buses {
            speech: Bus {
                gain: 0.5,
                low_pass: None,
            },
            ducking: DUCK,
            ..Buses::default()
        });
        let id = stereo(&mut h, vec![2048; 80]);
        let line = h.play_speech(Play::new(id, 1));
        pull(&mut m, 6);
        assert!(h.stop_play(line));
        let music = recording(false);
        for (n, got) in pull(&mut m, 22).into_iter().enumerate() {
            let speech = 0.03125 * (1.0 - n.min(8) as f32 / 8.0);
            let duck = (0.25 + n.saturating_sub(7) as f32 / 16.0).min(1.0);
            check(n, got, at(&music, n + 14).map(|x| speech + duck * x));
        }
    }

    #[test]
    fn overlapping_lines_span_layered_transition() {
        transition(true);
    }
    #[test]
    fn glide_hold_mute() {
        for i in 0..3 {
            isolated(i, false);
        }
    }
    #[test]
    fn stereo_low_pass() {
        for i in 0..3 {
            isolated(i, true);
        }
    }
}

mod continuity {
    use super::*;
    #[test]
    fn bypass() {
        crate::mix::reference_frames_are_bit_exact_across_pull_sizes_and_match_retained_digest();
        transition(false);
    }

    #[test]
    fn interruption() {
        let (mut h, mut m) = start();
        let bus = Bus {
            gain: 1.0,
            low_pass: Some(0.5),
        };
        h.set_buses(Buses {
            speech: bus,
            effects: bus,
            music: bus,
            ducking: DUCK,
        });
        play(&mut h, &signal(1700, 48, false), true, 1);
        play(&mut h, &signal(700, 48, false), false, 2);
        let before = pull(&mut m, 7);
        assert!(before[6][0] > 0.05);
        m.stop_pulling();
        m.start_pulling();
        let music = recording(false);
        let mut history = [0.0; 2];
        for (n, got) in pull(&mut m, 32).into_iter().enumerate() {
            check(
                n,
                got,
                std::array::from_fn(|c| {
                    history[c] = f32::midpoint(history[c], at(&music, n + 15)[c]);
                    history[c] * n.min(8) as f32 / 8.0
                }),
            );
        }
    }

    #[test]
    fn warmed_pull() {
        for enabled in [false, true] {
            let (mut h, mut m) = start();
            if enabled {
                let bus = Bus {
                    gain: 0.5,
                    low_pass: Some(0.5),
                };
                h.set_buses(Buses {
                    speech: bus,
                    effects: bus,
                    music: bus,
                    ducking: DUCK,
                });
            }
            play(&mut h, &signal(1700, 32, false), enabled, 1);
            play(&mut h, &signal(700, 80, false), false, 2);
            pull(&mut m, 8);
            let mut output = [0.0; 128];
            let (((), alloc), free) = crate::allocations::watch_free(0, || {
                thrum_test_support::allocations::count(|| m.pull(&mut output))
            });
            assert_eq!((alloc.count, alloc.bytes, free), (0, 0, 0));
            play(&mut h, &vec![[1700, -300]; 16384], enabled, 3);
            play(&mut h, &vec![[700, 400]; 16384], false, 4);
            m.pull(&mut output);
            let start = std::time::Instant::now();
            for _ in 0..250 {
                m.pull(&mut output);
                std::hint::black_box(&output);
            }
            eprintln!(
                "buses={enabled} 16000 frames in {:?}, allocations={}, frees={free}",
                start.elapsed(),
                alloc.count
            );
        }
    }
}
