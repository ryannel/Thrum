use thrum_audio::{
    Config, Handle, Mix,
    diagnostics::{
        Digest, LAYER_NAMES, ReferenceRun, layer_fixture_sample, layered_fixture,
        single_layer_fixture,
    },
};

pub(crate) const GAINS: [f32; 4] = [1.0, 0.5, 0.0, 0.25];

pub(crate) fn pull(mix: &mut Mix, frames: usize) -> Vec<f32> {
    let mut output = vec![0.0; frames * 2];
    mix.pull(&mut output);
    output
}

pub(crate) fn live() -> (Handle, Mix) {
    let (handle, mut mix) = Handle::new(Config::default()).expect("valid mix configuration");
    mix.start_pulling();
    (handle, mix)
}

pub(crate) fn sample(position: u32, gains: [f32; 4], version: bool) -> [f32; 2] {
    let mut sum = [0.0; 2];
    for (layer, gain) in gains.into_iter().enumerate() {
        for (out, pcm) in sum
            .iter_mut()
            .zip(layer_fixture_sample(position, layer, version))
        {
            *out += f32::from(pcm) * gain / 32_768.0;
        }
    }
    sum
}

pub(crate) fn check(actual: &[f32], expected: [f32; 2], tolerance: f32, frame: u32) {
    for (&a, b) in actual.iter().zip(expected) {
        assert!(
            (a - b).abs() <= tolerance,
            "frame {frame}: {actual:?} != {expected:?}"
        );
    }
}

#[test]
fn the_four_layers_match_a_sum_of_solo_tracks_over_split_pulls_and_subframe_loops() {
    let gains = [0.75, 0.5, 0.125, 1.0];
    let (frames, point) = (5247, 5017);
    let layered = layered_fixture(frames, Some(point), false, &LAYER_NAMES);
    let mut solo = std::array::from_fn::<_, 4, _>(|layer| {
        let (mut h, mut m) = live();
        let id = h
            .add_music(&single_layer_fixture(frames, Some(point), false, layer))
            .unwrap();
        h.say_music(Some(id), 0.0).unwrap();
        let out = pull(&mut m, 6200);
        out.into_iter()
    });
    let (mut handle, mut mix) = live();
    let track = handle.add_music(&layered).unwrap();
    handle.say_music_layers(Some(track), &gains, 0.0).unwrap();
    let mut complete = vec![0.0; 12_400];
    mix.pull(&mut complete);
    let (mut handle, mut mix) = live();
    let track = handle.add_music(&layered).unwrap();
    handle.say_music_layers(Some(track), &gains, 0.0).unwrap();
    let mut sample_index = 0;
    for chunk in complete.chunks(326) {
        let mut split = vec![0.0; chunk.len()];
        mix.pull(&mut split);
        assert_eq!(&split, chunk);
        for &actual in chunk {
            let expected: f32 = solo
                .iter_mut()
                .zip(gains)
                .map(|(pcm, gain)| pcm.next().unwrap() * gain)
                .sum();
            assert!(
                (actual - expected).abs() <= 1.0 / 32_768.0,
                "sample {sample_index}"
            );
            sample_index += 1;
        }
    }
}

#[test]
fn a_layer_muted_for_90000_frames_starts_at_the_running_position() {
    let (mut h, mut m) = live();
    let bytes = layered_fixture(92_000, None, false, &LAYER_NAMES);
    let id = h.add_music(&bytes).unwrap();
    h.say_music_layers(Some(id), &[0.0; 4], 0.0).unwrap();
    assert!(pull(&mut m, 90_000).into_iter().all(|v| v == 0.0));
    h.say_music_layers(Some(id), &[0.0, 0.0, 0.0, 1.0], 0.0)
        .unwrap();
    let out = pull(&mut m, 768);
    for (i, frame) in (0..768_u32).zip(out.as_chunks::<2>().0) {
        let gain = f32::from(u16::try_from(i.min(128)).unwrap()) / 128.0;
        check(
            frame,
            sample(90_000 + i, [0.0, 0.0, 0.0, gain], false),
            1.0e-10,
            i,
        );
    }
    assert_eq!(h.record().music_position, Some(90_768));
}

#[test]
fn a_partial_transfer_stalls_every_layer_and_continues_in_step() {
    let gains = [0.75, 0.5, 0.125, 1.0];
    let (mut h, mut m) = live();
    let bytes = layered_fixture(10_240, None, false, &LAYER_NAMES);
    let id = h.begin_music(&bytes[..bytes.len() / 2]).unwrap();
    h.say_music_layers(Some(id), &gains, 0.0).unwrap();
    let out = pull(&mut m, 5300);
    let incomplete_tail = (bytes.len() % (8 * (40 + 256 * 16))).div_ceil(2);
    let valid = 5120 - u32::try_from(incomplete_tail.div_ceil(16) * 20).unwrap();
    let boundary = valid as usize * 2;
    for (i, frame) in (128..valid).zip(out[256..boundary].as_chunks::<2>().0) {
        check(frame, sample(i, gains, false), 1.0e-10, i);
    }
    assert!(out[boundary..].iter().all(|&pcm| pcm == 0.0));
    assert_eq!(h.record().music_position, Some(valid));
    assert_eq!(h.record().music_underrun_frames, u64::from(5300 - valid));
    h.append_music(id, &bytes[bytes.len() / 2..]).unwrap();
    for (i, frame) in (valid..).zip(pull(&mut m, 200).as_chunks::<2>().0) {
        check(frame, sample(i, gains, false), 1.0e-10, i);
    }
}

#[test]
fn reference_keeps_every_prior_section_bit_for_bit() {
    let mut run = ReferenceRun::default();
    let mut samples = vec![0.0; 8193 * 2];
    assert_eq!(run.pull(&mut samples), 8193);
    let mut digest = Digest::default();
    digest.write(&samples);
    assert_eq!(digest.finish(), 0x7c8d_6013_1770_561f);
}

#[test]
fn one_named_layer_is_the_same_as_the_original_single_layer_format() {
    let run = |bytes: Vec<u8>| {
        let (mut h, mut m) = live();
        let id = h.add_music(&bytes).unwrap();
        h.say_music(Some(id), 0.0).unwrap();
        pull(&mut m, 6800)
    };
    assert_eq!(
        run(layered_fixture(5247, Some(5017), false, &LAYER_NAMES[..1])),
        run(single_layer_fixture(5247, Some(5017), false, 0))
    );
}

#[test]
fn the_handle_enforces_the_mix_layer_capacity_before_registering_bytes() {
    use thrum_audio::Error;
    let (mut h, _mix) = Handle::new(Config {
        music_layers: 2,
        ..Config::default()
    })
    .expect("two-layer mix");
    let bytes = layered_fixture(160, None, false, &LAYER_NAMES);
    assert_eq!(h.add_music(&bytes), Err(Error::MusicLayerCapacity));
    assert_eq!(h.begin_music(&bytes), Err(Error::MusicLayerCapacity));
    let bytes = layered_fixture(160, None, false, &LAYER_NAMES[..2]);
    assert!(h.add_music(&bytes).is_ok());
}
