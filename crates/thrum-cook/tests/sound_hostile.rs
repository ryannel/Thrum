use thrum_asset::audio::{AudioProductError as Error, MusicProduct, SoundProduct, qoa::Cursor};
use thrum_cook::AudioKind;

use crate::sound_support::{pcm_wav, product};

#[test]
fn products_refuse_structure_errors_and_every_truncation() {
    let source = pcm_wav(2, 41);
    let effects = product("effect.wav", &source, AudioKind::Sound);
    let music = product(
        "track.wav",
        &source,
        AudioKind::Music {
            loop_seconds: Some(0.0),
        },
    );
    assert_eq!(SoundProduct::open(&music).unwrap_err(), Error::Marker);
    assert_eq!(MusicProduct::open(&effects).unwrap_err(), Error::Marker);
    let sound: fn(&[u8]) -> Result<(), Error> = sound_result;
    for (valid, open) in [(effects.as_slice(), sound), (&music, music_result)] {
        for end in 0..valid.len() {
            assert_eq!(open(&valid[..end]), Err(Error::Length), "prefix {end}");
        }
        for (offset, value, expected) in [
            (10, 3, Error::Channels),
            (10, 0, Error::Channels),
            (11, 255, Error::Codec),
            (12, 0, Error::Rate),
            (16, 100, Error::Length),
            (20, 41, Error::LoopPoint),
            (20, 42, Error::LoopPoint),
        ] {
            let mut bad = valid.to_vec();
            if offset == 20 {
                bad[20..24].fill(0);
            }
            bad[offset] = value;
            assert_eq!(open(&bad), Err(expected), "offset {offset}");
        }
    }
}

fn sound_result(bytes: &[u8]) -> Result<(), Error> {
    let product = SoundProduct::open(bytes)?;
    assert_eq!(
        product.samples().count(),
        product.frames() as usize * usize::from(product.channels())
    );
    for sample in product.samples() {
        std::hint::black_box(sample);
    }
    Ok(())
}

fn music_result(bytes: &[u8]) -> Result<(), Error> {
    let product = MusicProduct::open(bytes)?;
    let layout = product.layout();
    let mut cursor = Cursor::default();
    for _ in 0..layout.frames() {
        std::hint::black_box(
            cursor
                .next(layout, product.bytes())
                .expect("each promised frame"),
        );
    }
    assert!(cursor.next(layout, product.bytes()).is_none());
    Ok(())
}

#[test]
fn seeded_single_byte_changes_refuse_or_read_every_frame() {
    let source = pcm_wav(2, 83);
    let sound: fn(&[u8]) -> Result<(), Error> = sound_result;
    for (kind, open) in [
        (AudioKind::Sound, sound),
        (
            AudioKind::Music {
                loop_seconds: Some(0.001),
            },
            music_result,
        ),
    ] {
        let mut bytes = product("mutation.wav", &source, kind);
        let mut seed = 0x6f68_622d_fa93_d187_u64;
        let mut accepted = 0;
        for _ in 0..10_000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let index = usize::try_from(seed % bytes.len() as u64).expect("in bounds");
            let change = u8::try_from((seed >> 32) % 255 + 1).expect("nonzero byte");
            bytes[index] ^= change;
            accepted += usize::from(open(&bytes).is_ok());
            bytes[index] ^= change;
        }
        assert!(
            (1..10_000).contains(&accepted),
            "{accepted} valid mutations"
        );
    }
}
