use thrum_asset::audio::{
    AudioProductError as Error, MusicProduct,
    qoa::{Cursor, frame_header},
};
use thrum_cook::Cooker;

use crate::music_layers::{config, describe, recording, save, track};

fn cooked(frames: u32) -> Vec<u8> {
    let root = thrum_test_support::Scratch::new("layer-hostile");
    let config = config(&root);
    for name in ["bed.wav", "rhythm.wav", "harmony.wav", "lead.wav"] {
        save(&config, name, &recording(1, 48_000, frames, 440));
    }
    describe(
        &config,
        &["bed.wav", "rhythm.wav", "harmony.wav", "lead.wav"],
    );
    let mut cooker = Cooker::open(config).expect("open cooker");
    assert_eq!(cooker.cook_all().expect("cook fixture").failed, []);
    track(&cooker).1
}

#[test]
fn the_reader_rejects_all_truncations_and_wrong_headers_in_every_layer() {
    let bytes = cooked(10_291);
    for end in 0..bytes.len() {
        assert!(
            MusicProduct::open(&bytes[..end]).is_err(),
            "accepted prefix length {end}"
        );
    }
    let refuse = |offset, value, cause| {
        let mut corrupt = bytes.clone();
        corrupt[offset] = value;
        assert_eq!(
            MusicProduct::open(&corrupt).unwrap_err(),
            cause,
            "offset {offset}"
        );
    };
    refuse(32, 0, Error::Layers);
    refuse(32, 5, Error::Layers);
    refuse(32, 3, Error::LayerNames);
    refuse(24, bytes[24] ^ 1, Error::Length);
    let size = |samples| {
        let header = frame_header(samples, 1);
        usize::from(u16::from_be_bytes([header[6], header[7]]))
    };
    let codec = MusicProduct::open(&bytes).unwrap().qoa().len();
    let start = bytes.len() - codec;
    let block = size(5120);
    for layer in 0..4 {
        refuse(start + layer * block, 2, Error::Qoa);
    }
    refuse(start + 7 * block, 2, Error::Qoa);
    refuse(start + 8 * block + 3 * size(51), 2, Error::Qoa);
}

#[test]
fn ten_thousand_seeded_mutations_are_rejected_or_decoded_in_full() {
    let source = cooked(101);
    let mut seed = 0xacbd_2107_u32;
    let mut refused = 0;
    let mut decoded = 0;
    let mut bytes = source.clone();
    for _ in 0..10_000 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let offset = (seed >> 8) as usize % source.len();
        let change = u8::try_from((seed >> 24) % 255 + 1).unwrap();
        bytes[offset] ^= change;
        if let Ok(product) = MusicProduct::open(&bytes) {
            let layout = product.layout();
            for layer in 0..layout.layers() {
                let mut cursor = Cursor::default();
                while let Some(frame) = cursor.next_layer(layout, &bytes, layer) {
                    std::hint::black_box(frame);
                }
                assert_eq!(cursor.position(), layout.frames());
            }
            decoded += 1;
        } else {
            refused += 1;
        }
        bytes[offset] ^= change;
    }
    assert!(refused > 100 && decoded > 100);
}
