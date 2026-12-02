use thrum_audio::{
    Error,
    diagnostics::{LAYER_NAMES, layered_fixture},
};

use crate::layers::{GAINS, check, live, pull, sample};

#[test]
fn transfer_accepts_partial_frames_but_rejects_a_bad_fourth_header_transactionally() {
    let bytes = layered_fixture(10_240, None, false, &LAYER_NAMES);
    let block = 8 + 32 + 256 * 16;
    let header = bytes.len() - 8 * block;
    let split = header + 4 * block;
    let (mut h, mut m) = live();
    let id = h.begin_music(&bytes[..header]).unwrap();
    h.append_music(id, &bytes[header..header + block]).unwrap();
    // Extend into the interior of a chunk. Only a span present in every layer may play.
    h.append_music(id, &bytes[header + block..header + block + 47])
        .unwrap();
    h.say_music_layers(Some(id), &GAINS, 0.0).unwrap();
    assert!(pull(&mut m, 256).iter().all(|&v| v == 0.0));
    h.append_music(id, &bytes[header + block + 47..split])
        .unwrap();
    let mut corrupt = bytes[split..].to_vec();
    corrupt[3 * block] = 1;
    assert!(matches!(
        h.append_music(id, &corrupt),
        Err(Error::Product(_))
    ));
    assert_eq!(h.record().music_position, Some(0));
    let out = pull(&mut m, 5300);
    for (i, frame) in (0..5120_u32).zip(out.as_chunks::<2>().0) {
        check(frame, sample(i, GAINS, false), 1.0e-10, i);
    }
    assert!(out[10_240..].iter().all(|&v| v == 0.0));
    assert_eq!(h.record().music_underrun_frames, 436);
    h.append_music(id, &bytes[split..]).unwrap();
    check(&pull(&mut m, 1), sample(5120, GAINS, false), 1.0e-10, 5120);
}
