use thrum_audio::{
    Error,
    diagnostics::{LAYER_NAMES, layer_fixture_sample, layered_fixture},
};

use crate::{
    allocations::watch_free,
    layers::{GAINS, check, live, pull, sample},
};

#[test]
fn replacing_a_playing_track_crossfades_from_frame_zero_and_retires_off_the_pull() {
    let (mut h, mut m) = live();
    let owned = layered_fixture(72_000, None, false, &LAYER_NAMES).into_boxed_slice();
    let start = owned.as_ptr().addr();
    let id = h.add_music_owned(owned).unwrap();
    assert!(h.music_layers(id).unwrap().eq(LAYER_NAMES));
    h.say_music_layers(Some(id), &GAINS, 0.0).unwrap();
    pull(&mut m, 256);
    let mut replacement = layered_fixture(72_000, None, false, &LAYER_NAMES);
    let alternative = layered_fixture(72_000, None, true, &LAYER_NAMES);
    let layout = thrum_audio_format::MusicLayout::open(&replacement).unwrap();
    let mut at = layout.header_bytes();
    for count in (0..layout.frames())
        .step_by(5120)
        .map(|start| (layout.frames() - start).min(5120))
    {
        let header = thrum_audio_format::qoa::frame_header(count, 2);
        let width = usize::from(u16::from_be_bytes([header[6], header[7]]));
        let changed = at + 3 * width..at + 4 * width;
        replacement[changed.clone()].copy_from_slice(&alternative[changed]);
        at += 4 * width;
    }
    let revised = |i| {
        let bed = sample(i, [GAINS[0], GAINS[1], GAINS[2], 0.0], false);
        std::array::from_fn(|ch| {
            bed[ch] + f32::from(layer_fixture_sample(i, 3, true)[ch]) * GAINS[3] / 32_768.0
        })
    };
    assert_eq!(
        watch_free(start, || h.replace_music(id, &replacement).unwrap()).1,
        0
    );
    let mut output = [0.0; 128];
    let ((), frees) = watch_free(start, || {
        for position in (0..48_000_u32).step_by(64) {
            m.pull(&mut output);
            for (i, frame) in (position..).zip(output.as_chunks::<2>().0) {
                #[expect(clippy::cast_precision_loss, reason = "exact small fixture positions")]
                let t = i as f32 / 48_000.0;
                let old = sample(i + 256, GAINS, false);
                let new = revised(i);
                check(
                    frame,
                    std::array::from_fn(|ch| old[ch] * (1.0 - t).sqrt() + new[ch] * t.sqrt()),
                    2.0e-10,
                    i,
                );
            }
        }
        let mut frame = [0.0; 2];
        for i in 48_000..49_000 {
            m.pull(&mut frame);
            check(&frame, revised(i), 1.0e-10, i);
        }
    });
    assert_eq!(frees, 0);
    assert_eq!(h.record().music_streams, 1);
    assert_eq!(watch_free(start, || h.update()).1, 1);
}

#[test]
fn an_idle_replacement_is_released_on_the_handle_and_played_on_the_next_say() {
    let (mut h, mut m) = live();
    let owned = layered_fixture(160, None, false, &LAYER_NAMES).into_boxed_slice();
    let pointer = owned.as_ptr().addr();
    let id = h.add_music_owned(owned).unwrap();
    assert_eq!(
        watch_free(pointer, || {
            h.replace_music(id, &layered_fixture(160, None, true, &LAYER_NAMES))
                .unwrap();
            h.update();
        })
        .1,
        1
    );
    h.say_music_layers(Some(id), &GAINS, 0.0).unwrap();
    let rendered = pull(&mut m, 192);
    check(&rendered[256..258], sample(128, GAINS, true), 1.0e-10, 128);
    assert_eq!(h.record().music_streams, 0);

    // Completing a finite piece leaves the last game-side say in place, but a save
    // must not use that stale desired state to restart it.
    h.replace_music(id, &layered_fixture(160, None, false, &LAYER_NAMES))
        .unwrap();
    assert!(pull(&mut m, 160).iter().all(|&pcm| pcm == 0.0));
    h.say_music_layers(Some(id), &GAINS, 0.0).unwrap();
    check(
        &pull(&mut m, 129)[256..],
        sample(128, GAINS, false),
        1.0e-10,
        128,
    );
}

#[test]
fn an_added_reordered_or_renamed_layer_leaves_registration_and_playback_untouched() {
    let product = layered_fixture(700, None, false, &LAYER_NAMES[..2]);
    let run = |invalid: bool| {
        let (mut h, mut m) = live();
        let id = h.add_music(&product).unwrap();
        let refuse = |h: &mut thrum_audio::Handle| {
            for names in [
                &["bed", "new", "rhythm"][..],
                &["rhythm", "bed"][..],
                &["bed", "renamed"][..],
            ] {
                let other = layered_fixture(700, None, true, names);
                assert_eq!(h.replace_music(id, &other), Err(Error::MusicLayerNames));
            }
        };
        if invalid {
            refuse(&mut h);
        }
        h.say_music_layers(Some(id), &[1.0, 0.0], 0.0).unwrap();
        let mut frames = pull(&mut m, 256);
        if invalid {
            refuse(&mut h);
        }
        frames.extend(pull(&mut m, 500));
        assert_eq!(h.record().music_streams, 0);
        h.say_music_layers(Some(id), &[1.0, 0.0], 0.0).unwrap();
        frames.extend(pull(&mut m, 300));
        frames
    };
    assert_eq!(run(true), run(false));
}
