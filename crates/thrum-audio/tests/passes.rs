use std::{
    f64::consts::TAU,
    io::Write,
    time::{Duration, Instant},
};

use thrum_audio::{
    Config, DEFAULT_FORWARD, EmitterId, HEADPHONE_HISTORY_FRAMES, HEADPHONE_TAPS_PER_EAR, Handle,
    HeadphoneFallback, HeadphoneSupport, HeadphoneUnavailable, Listener, MAX_ITD_FRAMES, Mix,
    PINNA_ALPHA, PINNA_CENTER_LAG, Place, SpatialConfig, SpatialMode, VoiceSettings,
    diagnostics::ReferenceRun,
};
use thrum_test_support::allocations::count;

use crate::support::{audio, close, config, exact, mono, pcm, pull};

const RADIUS: f32 = 12.0;
const SOUND_SPEED: f32 = 343.0;
const IMPULSE_LEVEL: i16 = 8192;

fn setup(
    spatial: Option<SpatialConfig>,
    samples: Vec<i16>,
    settings: VoiceSettings,
) -> (Handle, Mix, EmitterId) {
    let (mut h, m) = audio(Config {
        spatial,
        emitters: 1,
        one_shots: 1,
        ..config()
    });
    let sound = mono(&mut h, samples);
    let id = h.start_emitter(sound, settings).expect("pass emitter");
    (h, m, id)
}

fn checked_pull(m: &mut Mix, out: &mut [[f32; 2]]) {
    let (((), alloc), free) =
        crate::allocations::watch_free(0, || count(|| m.pull(out.as_flattened_mut())));
    assert_eq!((alloc.count, free), (0, 0));
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

// Independent prediction of the stereo pan.
#[expect(
    clippy::cast_possible_truncation,
    reason = "gains and pan scales fit in f32"
)]
fn predict_stereo(place: Place, listener: Listener, volume: f32) -> [f32; 2] {
    let o = std::array::from_fn(|i| f64::from(place.position[i]) - f64::from(listener.position[i]));
    let d2 = dot3(o, o);
    let d = d2.sqrt();
    if d >= f64::from(place.radius) {
        return [0.0; 2];
    }
    let rem = 1.0 - d / f64::from(place.radius);
    let atten = (rem * rem) as f32;
    let gain = volume * atten;
    let near = f64::from(listener.near);
    let pan = (dot3(o, listener.right.map(f64::from)) / (d2 + near * near).sqrt()).clamp(-1.0, 1.0);
    [
        gain * (1.0 - pan).sqrt() as f32,
        gain * (1.0 + pan).sqrt() as f32,
    ]
}

// Independent short-HRTF impulse response prediction from the documented model.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "model gains and nonnegative integer lags fit in f32 and usize"
)]
fn predict_headphone_ir(
    place: Place,
    listener: Listener,
    forward: [f32; 3],
    volume: f32,
    amp: f32,
) -> [[f32; HEADPHONE_HISTORY_FRAMES]; 2] {
    let mut ir = [[0.0; HEADPHONE_HISTORY_FRAMES]; 2];
    let o = std::array::from_fn(|i| f64::from(place.position[i]) - f64::from(listener.position[i]));
    let d = dot3(o, o).sqrt();
    if d >= f64::from(place.radius) {
        return ir;
    }
    let rem = 1.0 - d / f64::from(place.radius);
    let dist_gain = volume * (rem * rem) as f32;
    let (lat, fb) = if d == 0.0 {
        (0.0, 0.0)
    } else {
        let scale = (d / f64::from(listener.near)).min(1.0);
        let lat = (dot3(o, listener.right.map(f64::from)) / d * scale).clamp(-1.0, 1.0);
        let fb = (dot3(o, forward.map(f64::from)) / d * scale).clamp(-1.0, 1.0);
        (lat, fb)
    };
    let k = (PINNA_CENTER_LAG as f64 - fb).round() as usize;
    let w_dir = 1.0 / (1.0 + PINNA_ALPHA);
    let w_pin = PINNA_ALPHA / (1.0 + PINNA_ALPHA);
    for (ear, shadow) in [lat.max(0.0), (-lat).max(0.0)].into_iter().enumerate() {
        let itd = (shadow * MAX_ITD_FRAMES as f64).round() as usize;
        let ear_gain = (1.0 - 0.4 * shadow) as f32;
        let b = (0.45 * shadow) as f32;
        let taps = [
            (itd, ear_gain * (1.0 - b) * w_dir),
            (itd + 1, ear_gain * b * w_dir),
            (itd + k, ear_gain * (1.0 - b) * w_pin),
            (itd + k + 1, ear_gain * b * w_pin),
        ];
        for (lag, weight) in taps {
            ir[ear][lag] += amp * dist_gain * weight;
        }
    }
    ir
}

fn dft_magnitude(ir: &[f32], freq_hz: f64) -> f64 {
    let mut re = 0.0;
    let mut im = 0.0;
    for (n, &x) in ir.iter().enumerate() {
        let angle = TAU * freq_hz * n as f64 / f64::from(thrum_audio::SAMPLE_RATE);
        re += f64::from(x) * angle.cos();
        im -= f64::from(x) * angle.sin();
    }
    re.hypot(im)
}

fn settled_impulse(
    mode: SpatialMode,
    listener: Listener,
    forward: [f32; 3],
    pos: [f32; 3],
) -> Vec<[f32; 2]> {
    let mut samples = vec![0; 128];
    samples[64] = IMPULSE_LEVEL;
    let (mut h, mut m, id) = setup(
        Some(SpatialConfig {
            mode,
            headphones: HeadphoneSupport::Available,
            sound_speed: None,
        }),
        samples,
        VoiceSettings {
            place: Some(Place {
                position: pos,
                radius: RADIUS,
            }),
            ..VoiceSettings::default()
        },
    );
    h.set_listener_oriented(listener, forward);
    h.update();
    // Let emitter gain and directional ramp settle completely over first 64 zero frames.
    drop(pull(&mut m, 64));
    let _ = id;
    pull(&mut m, HEADPHONE_HISTORY_FRAMES)
}

fn first_nonzero(frames: &[[f32; 2]], ch: usize) -> Option<usize> {
    frames.iter().position(|f| f[ch].abs() > 1e-7)
}

fn high_freq_energy(ir: &[f32]) -> f64 {
    // Sum of squared DFT magnitudes in the upper half of the band (12 kHz..24 kHz).
    [12_000.0, 16_000.0, 20_000.0, 24_000.0]
        .into_iter()
        .map(|f| {
            let mag = dft_magnitude(ir, f);
            mag * mag
        })
        .sum()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "normalized f32 impulse fits in f32"
)]
fn normalize_no_delay(ir: &[f32]) -> Vec<f32> {
    let start = ir.iter().position(|&x| x.abs() > 1e-7).unwrap_or(0);
    let trimmed = &ir[start..];
    let norm = trimmed
        .iter()
        .map(|&x| f64::from(x) * f64::from(x))
        .sum::<f64>()
        .sqrt() as f32;
    trimmed
        .iter()
        .map(|&x| if norm > 0.0 { x / norm } else { 0.0 })
        .collect()
}

#[test]
fn direction_matched_front_and_rear_passes_and_half_turn() {
    let listener = Listener::default();
    let forward = DEFAULT_FORWARD; // [0, 0, -1]
    let amp = pcm(IMPULSE_LEVEL);

    let front_positions = [[-2.0, 0.0, -2.0], [0.0, 0.0, -2.0], [2.0, 0.0, -2.0]];
    let rear_positions = [[-2.0, 0.0, 2.0], [0.0, 0.0, 2.0], [2.0, 0.0, 2.0]];

    // 1. Stereo: matched front and rear passes both match the predicted stereo pan exactly.
    for (front_pos, rear_pos) in front_positions.into_iter().zip(rear_positions) {
        let front_ir = settled_impulse(SpatialMode::Stereo, listener, forward, front_pos);
        let rear_ir = settled_impulse(SpatialMode::Stereo, listener, forward, rear_pos);
        let expected = predict_stereo(
            Place {
                position: front_pos,
                radius: RADIUS,
            },
            listener,
            1.0,
        );
        exact(front_ir[0], [amp * expected[0], amp * expected[1]]);
        exact(rear_ir[0], [amp * expected[0], amp * expected[1]]);
        for frame in &front_ir[1..] {
            exact(*frame, [0.0; 2]);
        }
        for frame in &rear_ir[1..] {
            exact(*frame, [0.0; 2]);
        }
    }

    // 2. Headphones: exact match against independent short-HRTF prediction at all 6 stops.
    let mut front_irs = Vec::new();
    let mut rear_irs = Vec::new();
    for (positions, out) in [
        (front_positions, &mut front_irs),
        (rear_positions, &mut rear_irs),
    ] {
        for pos in positions {
            let got = settled_impulse(SpatialMode::Headphones, listener, forward, pos);
            let pred = predict_headphone_ir(
                Place {
                    position: pos,
                    radius: RADIUS,
                },
                listener,
                forward,
                1.0,
                amp,
            );
            for (lag, frame) in got.iter().enumerate() {
                close(frame[0], pred[0][lag], 1e-6);
                close(frame[1], pred[1][lag], 1e-6);
            }
            out.push(got);
        }
    }

    // 3. Near ear leads and has more high-frequency energy at either side; ears mirror across centre.
    for irs in [&front_irs, &rear_irs] {
        let left = &irs[0];
        let right = &irs[2];
        // Source on left: left ear (ch 0) leads right ear (ch 1) and has more HF energy.
        assert!(first_nonzero(left, 0).unwrap() < first_nonzero(left, 1).unwrap());
        let left_l: Vec<f32> = left.iter().map(|f| f[0]).collect();
        let left_r: Vec<f32> = left.iter().map(|f| f[1]).collect();
        assert!(high_freq_energy(&left_l) > high_freq_energy(&left_r));

        // Source on right: right ear (ch 1) leads left ear (ch 0) and has more HF energy.
        assert!(first_nonzero(right, 1).unwrap() < first_nonzero(right, 0).unwrap());
        let right_l: Vec<f32> = right.iter().map(|f| f[0]).collect();
        let right_r: Vec<f32> = right.iter().map(|f| f[1]).collect();
        assert!(high_freq_energy(&right_r) > high_freq_energy(&right_l));

        // Ears exchange roles across centre bit for bit.
        for (l_frame, r_frame) in left.iter().zip(right.iter()) {
            exact(*l_frame, [r_frame[1], r_frame[0]]);
        }
    }

    // 4. Centred front and rear responses differ in spectrum after level and delay are factored out.
    let fc: Vec<f32> = front_irs[1].iter().map(|f| f[0]).collect();
    let rc: Vec<f32> = rear_irs[1].iter().map(|f| f[0]).collect();
    let fc_norm = normalize_no_delay(&fc);
    let rc_norm = normalize_no_delay(&rc);
    let front_8k = dft_magnitude(&fc_norm, 8_000.0);
    let rear_8k = dft_magnitude(&rc_norm, 8_000.0);
    let front_4k8 = dft_magnitude(&fc_norm, 4_800.0);
    let rear_4k8 = dft_magnitude(&rc_norm, 4_800.0);
    assert!(
        front_8k + 0.15 < rear_8k,
        "front should notch near 8 kHz: front={front_8k}, rear={rear_8k}"
    );
    assert!(
        rear_4k8 + 0.15 < front_4k8,
        "rear should notch near 4.8 kHz: front={front_4k8}, rear={rear_4k8}"
    );

    // 5. Half turn (180 degrees) swaps left with right and front with rear.
    let turned_listener = Listener {
        right: [-1.0, 0.0, 0.0],
        ..listener
    };
    let turned_forward = [0.0, 0.0, 1.0];
    // Original front-left (-2, 0, -2) after half turn becomes rear-right!
    let turned_fl = settled_impulse(
        SpatialMode::Headphones,
        turned_listener,
        turned_forward,
        front_positions[0],
    );
    for (got, expected) in turned_fl.iter().zip(&rear_irs[2]) {
        exact(*got, *expected);
    }
    // Original front-centre (0, 0, -2) after half turn becomes rear-centre!
    let turned_fc = settled_impulse(
        SpatialMode::Headphones,
        turned_listener,
        turned_forward,
        front_positions[1],
    );
    for (got, expected) in turned_fc.iter().zip(&rear_irs[1]) {
        exact(*got, *expected);
    }

    // 6. Measure impulse spans and active filter cost for the record.
    let hard_right = settled_impulse(SpatialMode::Headphones, listener, forward, [4.0, 0.0, 0.0]);
    let max_nonzero_lag = hard_right
        .iter()
        .enumerate()
        .rev()
        .find_map(|(lag, f)| (f[0].abs() > 1e-7 || f[1].abs() > 1e-7).then_some(lag))
        .unwrap();
    let (mut h, mut m, _id) = setup(
        Some(SpatialConfig {
            mode: SpatialMode::Headphones,
            headphones: HeadphoneSupport::Available,
            sound_speed: None,
        }),
        vec![IMPULSE_LEVEL; 128],
        VoiceSettings {
            place: Some(Place {
                position: [2.0, 0.0, -2.0],
                radius: RADIUS,
            }),
            ..VoiceSettings::default()
        },
    );
    h.set_listener_oriented(listener, forward);
    h.update();
    let mut buf = [0.0; 256];
    m.pull(&mut buf);
    let t0 = Instant::now();
    for _ in 0..256 {
        m.pull(std::hint::black_box(&mut buf));
    }
    let mean_pull = t0.elapsed() / 256;
    writeln!(
        std::io::stdout(),
        "WP9.1 record: max_nonzero_lag={max_nonzero_lag} history_frames={HEADPHONE_HISTORY_FRAMES} taps_per_ear={HEADPHONE_TAPS_PER_EAR} front_8k={front_8k:.4} rear_8k={rear_8k:.4} front_4k8={front_4k8:.4} rear_4k8={rear_4k8:.4} mean_128f_pull={mean_pull:?}"
    )
    .unwrap();
}

#[test]
fn direction_distance_curve_in_both_modes() {
    let listener = Listener::default();
    let forward = DEFAULT_FORWARD;
    let amp = pcm(IMPULSE_LEVEL);
    // Fixed bearing (dead ahead along -Z, plus diagonal front-right) from inside radius to edge and beyond.
    let bearings = [[0.0_f32, 0.0, -1.0], [0.6, 0.0, -0.8]];
    let distances = [1.0_f32, 3.0, 6.0, 9.0, 12.0, 16.0];
    for mode in [SpatialMode::Stereo, SpatialMode::Headphones] {
        for dir in bearings {
            let mut ref_ir: Option<Vec<[f32; 2]>> = None;
            let mut ref_atten = 0.0_f32;
            for d in distances {
                let pos = [dir[0] * d, dir[1] * d, dir[2] * d];
                let got = settled_impulse(mode, listener, forward, pos);
                if d >= RADIUS {
                    for frame in &got {
                        exact(*frame, [0.0; 2]);
                    }
                    continue;
                }
                let atten = (1.0 - d / RADIUS).powi(2);
                if mode == SpatialMode::Stereo {
                    let pred = predict_stereo(
                        Place {
                            position: pos,
                            radius: RADIUS,
                        },
                        listener,
                        1.0,
                    );
                    exact(got[0], [amp * pred[0], amp * pred[1]]);
                    // Total stereo power follows (1 - d / radius)^2 exactly at every fixed bearing.
                    let power = got[0][0] * got[0][0] + got[0][1] * got[0][1];
                    let expected_power = 2.0 * (amp * atten) * (amp * atten);
                    close(power, expected_power, 1e-6);
                } else {
                    let pred = predict_headphone_ir(
                        Place {
                            position: pos,
                            radius: RADIUS,
                        },
                        listener,
                        forward,
                        1.0,
                        amp,
                    );
                    for (lag, frame) in got.iter().enumerate() {
                        close(frame[0], pred[0][lag], 1e-6);
                        close(frame[1], pred[1][lag], 1e-6);
                    }
                    if let Some(base) = &ref_ir {
                        let ratio = atten / ref_atten;
                        for (f, b) in got.iter().zip(base) {
                            close(f[0], b[0] * ratio, 1e-6);
                            close(f[1], b[1] * ratio, 1e-6);
                        }
                    } else {
                        ref_ir = Some(got);
                        ref_atten = atten;
                    }
                }
            }
        }
    }
}

// Measure instantaneous playback pitch from a linear ramp loop of 512 frames.
fn ramp_waveform() -> Vec<i16> {
    (0_i16..512).map(|i| i * 32).collect()
}

fn measure_pitch_from_frames(frames: &[[f32; 2]], expected_scale: f32) -> f32 {
    // Find a contiguous segment of 32 frames well away from the wrap discontinuity
    // (where consecutive differences are positive and steady).
    let step_amp = pcm(32) * expected_scale;
    let mut diffs = Vec::new();
    for pair in frames.windows(2) {
        let d = pair[1][0] - pair[0][0];
        if d > 0.25 * step_amp && d < 2.5 * step_amp {
            diffs.push(d / step_amp);
        } else {
            diffs.clear();
        }
        if diffs.len() >= 16 {
            let tail = &diffs[diffs.len() - 8..];
            let mean = tail.iter().sum::<f32>() / tail.len() as f32;
            if tail.iter().all(|&x| (x - mean).abs() < 1e-3) {
                return mean;
            }
        }
    }
    panic!("could not find settled ramp segment to measure pitch");
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped pitch ratio fits in f32"
)]
fn expected_doppler(authored: f32, v: f64) -> f32 {
    let c = f64::from(SOUND_SPEED);
    if v <= -c {
        2.0
    } else {
        (f64::from(authored) * c / (c + v)).clamp(0.5, 2.0) as f32
    }
}

fn channel0_scale(mode: SpatialMode, place: Place, listener: Listener, forward: [f32; 3]) -> f32 {
    if mode == SpatialMode::Stereo {
        predict_stereo(place, listener, 1.0)[0]
    } else {
        let ir = predict_headphone_ir(place, listener, forward, 1.0, 1.0);
        ir[0].iter().sum()
    }
}

#[test]
fn pitch_doppler_and_discontinuities_in_both_modes() {
    let authored = 1.125_f32;
    let dt = 0.05_f32; // 50 ms step
    let radius = 200.0_f32;

    for mode in [SpatialMode::Stereo, SpatialMode::Headphones] {
        let (mut h, mut m, id) = setup(
            Some(SpatialConfig {
                mode,
                headphones: HeadphoneSupport::Available,
                sound_speed: Some(SOUND_SPEED),
            }),
            ramp_waveform(),
            VoiceSettings {
                pitch: authored,
                place: Some(Place {
                    position: [0.0, 0.0, -40.0],
                    radius,
                }),
                ..VoiceSettings::default()
            },
        );
        let base_listener = Listener::default();
        h.select_listener(1, base_listener, DEFAULT_FORWARD);
        // First observation: zero radial speed -> authored pitch.
        h.update_with_dt(dt);
        let settled = pull(&mut m, 256);
        let scale = channel0_scale(
            mode,
            Place {
                position: [0.0, 0.0, -40.0],
                radius,
            },
            base_listener,
            DEFAULT_FORWARD,
        );
        close(measure_pitch_from_frames(&settled, scale), authored, 2e-3);

        // 1. Source approach & recession at two different unsaturated speeds (40 m/s and 120 m/s).
        for (speed, z_start, z_end) in [
            (-40.0_f64, -40.0_f32, -38.0_f32),  // approaching at 40 m/s
            (-120.0_f64, -38.0_f32, -32.0_f32), // approaching at 120 m/s
            (40.0_f64, -32.0_f32, -34.0_f32),   // receding at 40 m/s
            (120.0_f64, -34.0_f32, -40.0_f32),  // receding at 120 m/s
        ] {
            let _ = z_start;
            let place = Place {
                position: [0.0, 0.0, z_end],
                radius,
            };
            h.move_emitter(id, Some(place));
            h.update_with_dt(dt);
            // Pull enough frames for pitch glide to settle and ramp to show steady slope.
            let frames = pull(&mut m, 320);
            let scale = channel0_scale(mode, place, base_listener, DEFAULT_FORWARD);
            let got = measure_pitch_from_frames(&frames[64..], scale);
            close(got, expected_doppler(authored, speed), 3e-3);
        }

        // 2. Listener approach & recession at two unsaturated speeds (40 m/s and 120 m/s).
        // Source stays at [0, 0, -40].
        let fixed_source = Place {
            position: [0.0, 0.0, -40.0],
            radius,
        };
        for (speed, lz) in [
            (-40.0_f64, -2.0_f32),  // listener moves toward source at 40 m/s
            (-120.0_f64, -8.0_f32), // listener moves toward source at 120 m/s
            (40.0_f64, -6.0_f32),   // listener moves away at 40 m/s
            (120.0_f64, 0.0_f32),   // listener moves away at 120 m/s
        ] {
            let l = Listener {
                position: [0.0, 0.0, lz],
                ..base_listener
            };
            assert!(h.update_listener_view(1, l, DEFAULT_FORWARD));
            // A second view makes no update.
            assert!(!h.update_listener_view(
                2,
                Listener {
                    position: [90.0, 0.0, 0.0],
                    ..base_listener
                },
                DEFAULT_FORWARD,
            ));
            h.update_with_dt(dt);
            let frames = pull(&mut m, 320);
            let scale = channel0_scale(mode, fixed_source, l, DEFAULT_FORWARD);
            let got = measure_pitch_from_frames(&frames[64..], scale);
            close(got, expected_doppler(authored, speed), 3e-3);
        }

        // 3. Stationary retains authored pitch.
        h.update_with_dt(dt);
        let frames = pull(&mut m, 320);
        let scale = channel0_scale(mode, fixed_source, base_listener, DEFAULT_FORWARD);
        close(
            measure_pitch_from_frames(&frames[64..], scale),
            authored,
            2e-3,
        );

        // 4. Co-moving retains authored pitch.
        let co_source = Place {
            position: [0.0, 0.0, -45.0],
            radius,
        };
        let co_listener = Listener {
            position: [0.0, 0.0, -5.0],
            ..base_listener
        };
        h.move_emitter(id, Some(co_source));
        h.set_listener_oriented(co_listener, DEFAULT_FORWARD);
        h.update_with_dt(dt);
        let frames = pull(&mut m, 320);
        let scale = channel0_scale(mode, co_source, co_listener, DEFAULT_FORWARD);
        close(
            measure_pitch_from_frames(&frames[64..], scale),
            authored,
            2e-3,
        );

        // 5. Transverse motion (rel perpendicular to current offset o) retains authored pitch.
        // Move source to (-2, 0, -45) first, then to (0, 0, -45): current offset is (0, 0, -40),
        // displacement is (+2, 0, 0) which is exactly perpendicular to (0, 0, -40).
        h.teleport_emitter(
            id,
            Some(Place {
                position: [-2.0, 0.0, -45.0],
                radius,
            }),
        );
        h.update_with_dt(dt);
        drop(pull(&mut m, 64));
        h.move_emitter(id, Some(co_source));
        h.update_with_dt(dt);
        let frames = pull(&mut m, 320);
        let scale = channel0_scale(mode, co_source, co_listener, DEFAULT_FORWARD);
        close(
            measure_pitch_from_frames(&frames[64..], scale),
            authored,
            2e-3,
        );

        // 6. Coincident (source at listener position) retains authored pitch.
        let coinc_place = Place {
            position: co_listener.position,
            radius,
        };
        h.move_emitter(id, Some(coinc_place));
        h.update_with_dt(dt);
        let frames = pull(&mut m, 320);
        let scale = channel0_scale(mode, coinc_place, co_listener, DEFAULT_FORWARD);
        close(
            measure_pitch_from_frames(&frames[64..], scale),
            authored,
            2e-3,
        );

        // 7. Extreme approach (v <= -c) hits upper limit 2.0; extreme recession hits 0.5.
        h.teleport_emitter(
            id,
            Some(Place {
                position: [0.0, 0.0, -85.0],
                radius,
            }),
        );
        h.update_with_dt(dt);
        drop(pull(&mut m, 64));
        // Move +25 m in 0.05 s -> v = -500 m/s <= -343 m/s -> pitch = 2.0.
        let fast_in = Place {
            position: [0.0, 0.0, -60.0],
            radius,
        };
        h.move_emitter(id, Some(fast_in));
        h.update_with_dt(dt);
        let frames = pull(&mut m, 320);
        let scale = channel0_scale(mode, fast_in, co_listener, DEFAULT_FORWARD);
        close(measure_pitch_from_frames(&frames[64..], scale), 2.0, 3e-3);

        // Move -40 m in 0.05 s -> v = +800 m/s -> 1.125 * 343 / 1143 = 0.3376 -> clamped to 0.5.
        let fast_out = Place {
            position: [0.0, 0.0, -100.0],
            radius,
        };
        h.move_emitter(id, Some(fast_out));
        h.update_with_dt(dt);
        let frames = pull(&mut m, 320);
        let scale = channel0_scale(mode, fast_out, co_listener, DEFAULT_FORWARD);
        close(measure_pitch_from_frames(&frames[64..], scale), 0.5, 3e-3);

        // 8-10. Source teleport, listener teleport, and switching to a distant listener.
        verify_discontinuities(&mut h, &mut m, id, mode, authored, dt, radius, co_listener);
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "test helper for the three discontinuity checks"
)]
fn verify_discontinuities(
    h: &mut Handle,
    m: &mut Mix,
    id: EmitterId,
    mode: SpatialMode,
    authored: f32,
    dt: f32,
    radius: f32,
    co_listener: Listener,
) {
    let base_listener = Listener::default();

    // 8. Source teleport discards the jump on first update, then responds to next motion.
    let tele_s = Place {
        position: [0.0, 0.0, -25.0],
        radius,
    };
    h.teleport_emitter(id, Some(tele_s));
    h.update_with_dt(dt);
    let frames = pull(m, 320);
    let scale = channel0_scale(mode, tele_s, co_listener, DEFAULT_FORWARD);
    close(
        measure_pitch_from_frames(&frames[64..], scale),
        authored,
        2e-3,
    );
    let next_s = Place {
        position: [0.0, 0.0, -23.0],
        radius,
    };
    h.move_emitter(id, Some(next_s));
    h.update_with_dt(dt);
    let frames = pull(m, 320);
    let scale = channel0_scale(mode, next_s, co_listener, DEFAULT_FORWARD);
    close(
        measure_pitch_from_frames(&frames[64..], scale),
        expected_doppler(authored, -40.0),
        3e-3,
    );

    // 9. Listener teleport discards the jump on first update, then responds to next motion.
    let tele_l = Listener {
        position: [0.0, 0.0, 50.0],
        ..base_listener
    };
    h.teleport_listener(tele_l, DEFAULT_FORWARD);
    h.update_with_dt(dt);
    let frames = pull(m, 320);
    let scale = channel0_scale(mode, next_s, tele_l, DEFAULT_FORWARD);
    close(
        measure_pitch_from_frames(&frames[64..], scale),
        authored,
        2e-3,
    );
    let next_l = Listener {
        position: [0.0, 0.0, 52.0],
        ..base_listener
    };
    h.set_listener_oriented(next_l, DEFAULT_FORWARD);
    h.update_with_dt(dt);
    let frames = pull(m, 320);
    let scale = channel0_scale(mode, next_s, next_l, DEFAULT_FORWARD);
    close(
        measure_pitch_from_frames(&frames[64..], scale),
        expected_doppler(authored, 40.0),
        3e-3,
    );

    // 10. Switching to a distant listener discards the jump, then responds to next motion.
    let distant_l = Listener {
        position: [0.0, 0.0, 10.0],
        ..base_listener
    };
    h.select_listener(2, distant_l, DEFAULT_FORWARD);
    h.update_with_dt(dt);
    let frames = pull(m, 320);
    let scale = channel0_scale(mode, next_s, distant_l, DEFAULT_FORWARD);
    close(
        measure_pitch_from_frames(&frames[64..], scale),
        authored,
        2e-3,
    );
    let next_l2 = Listener {
        position: [0.0, 0.0, 8.0],
        ..base_listener
    };
    assert!(h.update_listener_view(2, next_l2, DEFAULT_FORWARD));
    h.update_with_dt(dt);
    let frames = pull(m, 320);
    let scale = channel0_scale(mode, next_s, next_l2, DEFAULT_FORWARD);
    close(
        measure_pitch_from_frames(&frames[64..], scale),
        expected_doppler(authored, -40.0),
        3e-3,
    );
}

#[test]
fn continuity_fallback_to_stereo_matches_bit_for_bit() {
    let run_pass = |cfg: SpatialConfig| {
        let (mut h, mut m, id) = setup(
            Some(cfg),
            ramp_waveform(),
            VoiceSettings {
                pitch: 1.05,
                place: Some(Place {
                    position: [-4.0, 0.0, -2.0],
                    radius: RADIUS,
                }),
                ..VoiceSettings::default()
            },
        );
        let mut out = Vec::new();
        for step in 0..8 {
            let x = -4.0 + step as f32 * 1.1;
            h.move_emitter(
                id,
                Some(Place {
                    position: [x, 0.0, -2.0],
                    radius: RADIUS,
                }),
            );
            h.update_with_dt(0.05);
            out.extend(pull(&mut m, 64));
        }
        (
            h.spatial_mode(),
            h.headphone_fallback(),
            m.headphone_retained_bytes(),
            out,
        )
    };

    let (fb_mode, fb_reason, fb_bytes, fb_frames) = run_pass(SpatialConfig {
        mode: SpatialMode::Headphones,
        headphones: HeadphoneSupport::Unavailable(HeadphoneUnavailable::NotHeadphones),
        sound_speed: Some(SOUND_SPEED),
    });
    assert_eq!(fb_mode, SpatialMode::Stereo);
    assert_eq!(
        fb_reason,
        Some(HeadphoneFallback::Unavailable(
            HeadphoneUnavailable::NotHeadphones
        ))
    );
    assert_eq!(fb_bytes, 0);

    let (st_mode, st_reason, _st_bytes, st_frames) = run_pass(SpatialConfig {
        mode: SpatialMode::Stereo,
        headphones: HeadphoneSupport::Available,
        sound_speed: Some(SOUND_SPEED),
    });
    assert_eq!(st_mode, SpatialMode::Stereo);
    assert_eq!(st_reason, None);
    assert_eq!(fb_frames.len(), st_frames.len());
    for (a, b) in fb_frames.iter().zip(&st_frames) {
        exact(*a, *b);
    }
}

#[test]
fn continuity_bypass_preserves_reference_digest() {
    let expected = u64::from_str_radix(include_str!("reference.digest").trim(), 16)
        .expect("hex reference digest");
    let mut run = ReferenceRun::default();
    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    let mut buf = [0.0; 256];
    let mut remaining = 16_385;
    while remaining > 0 {
        let n = remaining.min(128);
        run.pull(&mut buf[..n * 2]);
        for &sample in &buf[..n * 2] {
            for byte in sample.to_bits().to_le_bytes() {
                digest ^= u64::from(byte);
                digest = digest.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        remaining -= n;
    }
    assert_eq!(digest, expected);
}

#[test]
fn continuity_split_pulls_epoch_clear_and_zero_heap() {
    // 1. Split pulls across a directional fade and a loop wrap match unsplit pulls bit for bit.
    let run_hp = |splits: &[usize]| {
        let (mut h, mut m, id) = setup(
            Some(SpatialConfig {
                mode: SpatialMode::Headphones,
                headphones: HeadphoneSupport::Available,
                sound_speed: None,
            }),
            (0_i16..61).map(|i| (i - 30) * 200).collect(),
            VoiceSettings {
                place: Some(Place {
                    position: [-3.0, 0.0, -2.0],
                    radius: RADIUS,
                }),
                ..VoiceSettings::default()
            },
        );
        h.set_listener_oriented(Listener::default(), DEFAULT_FORWARD);
        h.update();
        let mut out = Vec::new();
        out.extend(pull(&mut m, 64));
        // Direction change across front-left -> rear-right, crossing loop wrap of 61 frames.
        h.move_emitter(
            id,
            Some(Place {
                position: [3.0, 0.0, 2.0],
                radius: RADIUS,
            }),
        );
        h.update();
        for &chunk in splits {
            let mut buf = vec![[0.0; 2]; chunk];
            checked_pull(&mut m, &mut buf);
            out.extend(buf);
        }
        out
    };
    let whole = run_hp(&[128]);
    let split = run_hp(&[1, 3, 5, 7, 11, 13, 19, 29, 40]);
    assert_eq!(whole.len(), split.len());
    for (a, b) in whole.iter().zip(&split) {
        exact(*a, *b);
    }

    // 2. Interrupt with a filter tail pending and end the emitter while stopped: no tail returns.
    let mut impulse = vec![0; 128];
    impulse[16] = IMPULSE_LEVEL;
    let (mut h, mut m, id) = setup(
        Some(SpatialConfig {
            mode: SpatialMode::Headphones,
            headphones: HeadphoneSupport::Available,
            sound_speed: None,
        }),
        impulse,
        VoiceSettings {
            place: Some(Place {
                position: [4.0, 0.0, 0.0],
                radius: RADIUS,
            }),
            ..VoiceSettings::default()
        },
    );
    h.update();
    // Pull 20 frames so the near ear played at frame 16 while the far ear's ITD tail (lag 24) is pending.
    let before = pull(&mut m, 20);
    assert!(before[16][1].abs() > 0.0);
    exact(before[16], [0.0, before[16][1]]);
    m.stop_pulling();
    h.end_emitter(id);
    h.update();
    m.start_pulling();
    let mut after = vec![[1.0; 2]; 128];
    checked_pull(&mut m, &mut after);
    for frame in after {
        exact(frame, [0.0; 2]);
    }
}

#[test]
fn continuity_warmed_pass_costs_and_zero_heap() {
    for (mode, support) in [
        (
            SpatialMode::Stereo,
            HeadphoneSupport::Unavailable(HeadphoneUnavailable::NotHeadphones),
        ),
        (SpatialMode::Headphones, HeadphoneSupport::Available),
    ] {
        let (mut h, mut m, id) = setup(
            Some(SpatialConfig {
                mode,
                headphones: support,
                sound_speed: Some(SOUND_SPEED),
            }),
            ramp_waveform(),
            VoiceSettings {
                place: Some(Place {
                    position: [-4.0, 0.0, -2.0],
                    radius: RADIUS,
                }),
                ..VoiceSettings::default()
            },
        );
        h.set_listener_oriented(Listener::default(), DEFAULT_FORWARD);
        let mut buf = [[0.0; 2]; 128];
        // Warm up.
        h.update_with_dt(0.016);
        m.pull(buf.as_flattened_mut());

        let mut pull_time = Duration::ZERO;
        for step in 0..256 {
            let x = -4.0 + (step % 64) as f32 * 0.125;
            h.move_emitter(
                id,
                Some(Place {
                    position: [x, 0.0, -2.0],
                    radius: RADIUS,
                }),
            );
            h.update_with_dt(0.016);
            let t0 = Instant::now();
            checked_pull(&mut m, &mut buf);
            pull_time += t0.elapsed();
        }
        let active_filters = i32::from(mode == SpatialMode::Headphones);
        writeln!(
            std::io::stdout(),
            "WP9.3 record: mode={mode:?} active_filters={active_filters} retained_bytes={} mean_128f_pull={:?}",
            m.headphone_retained_bytes(),
            pull_time / 256
        )
        .unwrap();
    }
}
