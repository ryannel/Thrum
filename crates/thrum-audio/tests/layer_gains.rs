use thrum_audio::{
    Error,
    diagnostics::{LAYER_NAMES, layered_fixture},
};

use crate::layers::{check, live, pull, sample};

fn ratio(frames: u32, length: u32) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "small exact fixture timeline")]
    let progress = frames.min(length) as f32 / length as f32;
    progress
}

fn moving(initial: [f32; 4], target: [f32; 4], progress: f32) -> [f32; 4] {
    std::array::from_fn(|i| initial[i] + (target[i] - initial[i]) * progress)
}

#[test]
fn layer_diagnostics_count_clamps_and_bad_values_without_losing_the_previous_request() {
    let (mut h, mut m) = live();
    let id = h
        .add_music(&layered_fixture(2_000, None, false, &LAYER_NAMES))
        .unwrap();
    let initial = [0.25, 0.75, 0.5, 0.5];
    let target = [0.0, 1.0, 0.5, 0.5];
    h.say_music_layers(Some(id), &initial, 0.0).unwrap();
    pull(&mut m, 256);
    let before = h.record();
    h.say_music_layers(Some(id), &[-0.1, 1.1, 0.5, 0.5], 0.02)
        .unwrap();
    assert_eq!(h.record().clamped, before.clamped + 2);
    pull(&mut m, 128);

    assert!(matches!(
        h.say_music_layers(Some(id), &[1.0], 0.0),
        Err(Error::MusicLayerGains)
    ));
    assert_eq!(h.record().bad_values, before.bad_values);
    let invalid = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        h.say_music_layers(Some(id), &[1.0, 0.0, f32::NAN, f32::INFINITY], 0.0)
    }));
    if cfg!(debug_assertions) {
        assert!(invalid.is_err(), "debug build asserts on nonfinite gains");
    } else {
        assert!(matches!(invalid, Ok(Err(Error::MusicLayerGains))));
    }
    assert_eq!(h.record().bad_values, before.bad_values + 1);
    assert_eq!(h.record().clamped, before.clamped + 2);
    for (i, frame) in (128..1_150).zip(pull(&mut m, 1_022).as_chunks::<2>().0) {
        check(
            frame,
            sample(256 + i, moving(initial, target, ratio(i, 960)), false),
            1.0e-10,
            i,
        );
    }
}

#[test]
fn all_four_change_in_equal_continuous_steps_without_restarting_the_recording() {
    let (mut h, mut m) = live();
    let id = h
        .add_music(&layered_fixture(51_000, None, false, &LAYER_NAMES))
        .unwrap();
    let initial = [0.0, 0.25, 1.0, 0.35];
    let target = [1.0, 0.8, 0.25, 0.0];
    h.say_music_layers(Some(id), &initial, 0.0).unwrap();
    pull(&mut m, 256);
    h.say_music_layers(Some(id), &target, 1.0).unwrap();
    for (i, frame) in (0..48_001).zip(pull(&mut m, 48_001).as_chunks::<2>().0) {
        check(
            frame,
            sample(i + 256, moving(initial, target, ratio(i, 48_000)), false),
            1.0e-10,
            i,
        );
    }
    assert_eq!(h.record().music_position, Some(48_257));
    h.say_music_layers(Some(id), &initial, 0.0).unwrap();
    for (i, frame) in (0..129).zip(pull(&mut m, 129).as_chunks::<2>().0) {
        check(
            frame,
            sample(i + 48_257, moving(target, initial, ratio(i, 128)), false),
            1.0e-10,
            i,
        );
    }
}

#[test]
fn the_sixty_hz_say_preserves_each_unchanged_target_even_with_a_different_fade() {
    let product = layered_fixture(51_000, None, false, &LAYER_NAMES);
    let run = |repeat: Option<f64>| {
        let (mut h, mut m) = live();
        let id = h.add_music(&product).unwrap();
        h.say_music_layers(Some(id), &[0.0; 4], 0.0).unwrap();
        pull(&mut m, 256);
        h.say_music_layers(Some(id), &[1.0, 0.0, 0.0, 0.0], 1.0)
            .unwrap();
        let mut output = Vec::new();
        for block in 0..61 {
            if block > 0
                && let Some(fade) = repeat
            {
                h.say_music_layers(Some(id), &[1.0, 0.0, 0.0, 0.0], fade)
                    .unwrap();
            }
            output.extend(pull(&mut m, 800));
        }
        output
    };
    let once = run(None);
    assert_eq!(run(Some(1.0)), once);
    assert_eq!(run(Some(3.0)), once);
    check(
        &once[96_000..96_002],
        sample(48_256, [1.0, 0.0, 0.0, 0.0], false),
        0.0,
        48_000,
    );
}

#[test]
fn changing_another_layer_is_independent_and_retargeting_uses_the_reached_gain() {
    let (mut h, mut m) = live();
    let id = h
        .add_music(&layered_fixture(56_000, None, false, &LAYER_NAMES))
        .unwrap();
    h.say_music_layers(Some(id), &[0.0; 4], 0.0).unwrap();
    pull(&mut m, 256);
    h.say_music_layers(Some(id), &[1.0, 0.0, 1.0, 0.0], 1.0)
        .unwrap();
    pull(&mut m, 24_000);
    h.say_music_layers(Some(id), &[1.0, 1.0, 0.0, 0.0], 0.5)
        .unwrap();
    for (i, frame) in (0..24_500).zip(pull(&mut m, 24_500).as_chunks::<2>().0) {
        let gains = [
            ratio(24_000 + i, 48_000),
            ratio(i, 24_000),
            0.5 * (1.0 - ratio(i, 24_000)),
            0.0,
        ];
        check(frame, sample(24_256 + i, gains, false), 1.0e-10, i);
    }
}

#[test]
fn changing_track_freezes_the_old_layer_move_and_keeps_equal_power() {
    let (mut h, mut m) = live();
    let old = h
        .add_music(&layered_fixture(70_000, None, false, &LAYER_NAMES))
        .unwrap();
    let new = h
        .add_music(&layered_fixture(70_000, None, true, &LAYER_NAMES))
        .unwrap();
    h.say_music_layers(Some(old), &[0.0, 1.0, 0.0, 1.0], 0.0)
        .unwrap();
    pull(&mut m, 256);
    h.say_music_layers(Some(old), &[1.0; 4], 1.0).unwrap();
    pull(&mut m, 12_000);
    let target = [0.5, 0.25, 0.0, 1.0];
    h.say_music_layers(Some(new), &target, 1.0).unwrap();
    for (i, frame) in (0..48_001).zip(pull(&mut m, 48_001).as_chunks::<2>().0) {
        let t = ratio(i, 48_000);
        let a = sample(12_256 + i, [0.25, 1.0, 0.25, 1.0], false);
        let b = sample(i, target, true);
        let expected =
            std::array::from_fn(|channel| a[channel] * (1.0 - t).sqrt() + b[channel] * t.sqrt());
        check(frame, expected, 2.0e-10, i);
    }
    assert_eq!(h.record().music_streams, 1);
}

#[test]
fn three_tracks_with_four_loud_layers_are_clipped_to_unit_magnitude() {
    let (mut h, mut m) = live();
    let mut loud = layered_fixture(80, Some(0), false, &LAYER_NAMES);
    let bytes_of_frame = 8 + 32 + 4 * 16;
    let header = loud.len() - bytes_of_frame * 4;
    for layer in 0..4 {
        for slice in 0..8 {
            let start = header + layer * bytes_of_frame + 40 + slice * 8;
            let word = (0..20).fold(15_u64 << 60, |word, i| word | (6 << (57 - 3 * i)));
            loud[start..start + 8].copy_from_slice(&word.to_be_bytes());
        }
    }
    for _ in 0..3 {
        let id = h.add_music(&loud).unwrap();
        h.say_music(Some(id), 1.0).unwrap();
        pull(&mut m, 12_000);
    }
    assert_eq!(h.record().music_streams, 3);
    let before = h.record().clipped_frames;
    assert!(pull(&mut m, 1024).iter().all(|v| v.abs() <= 1.0));
    assert!(h.record().clipped_frames > before);
}
