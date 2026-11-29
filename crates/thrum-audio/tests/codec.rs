use thrum_audio_format::{
    MusicProduct, music_header,
    qoa::{Cursor, FRAME_SAMPLES},
};
use thrum_test_support::allocations::count;

#[test]
fn decoder_matches_pinned_reference_sample_for_sample_without_allocating() {
    const FRAMES: u32 = 5853;
    assert!(!FRAMES.is_multiple_of(FRAME_SAMPLES));
    for (channels, qoa, pcm) in [
        (
            1,
            include_bytes!("fixtures/audio/reference-1.qoa").as_slice(),
            include_bytes!("fixtures/audio/reference-1.s16le").as_slice(),
        ),
        (
            2,
            include_bytes!("fixtures/audio/reference-2.qoa").as_slice(),
            include_bytes!("fixtures/audio/reference-2.s16le").as_slice(),
        ),
    ] {
        let mut bytes = music_header(FRAMES, channels, None).to_vec();
        bytes.extend_from_slice(qoa);
        let product = MusicProduct::open(&bytes).expect("reference QOA");
        let layout = product.layout();
        let mut cursor = Cursor::default();
        let ((), allocations) = count(|| {
            for output in pcm.chunks_exact(2 * usize::from(channels)) {
                let frame = cursor.next(layout, product.bytes()).expect("one frame");
                for (sample, reference) in frame.iter().zip(output.as_chunks::<2>().0) {
                    assert_eq!(*sample, i16::from_le_bytes(*reference));
                }
            }
            assert_eq!(cursor.position(), FRAMES);
            assert!(cursor.next(layout, product.bytes()).is_none());
        });
        assert_eq!(allocations.count, 0);
        assert_eq!(allocations.bytes, 0);

        for position in [0, 1, 19, 20, FRAME_SAMPLES - 1, FRAME_SAMPLES, FRAMES - 1] {
            let mut restored =
                Cursor::seek(layout, product.bytes(), position).expect("valid cursor");
            let offset = position as usize * 2 * usize::from(channels);
            for output in pcm[offset..]
                .chunks_exact(2 * usize::from(channels))
                .take(40)
            {
                let frame = restored.next(layout, product.bytes()).expect("one frame");
                for (sample, reference) in frame.iter().zip(output.as_chunks::<2>().0) {
                    assert_eq!(*sample, i16::from_le_bytes(*reference));
                }
            }
        }
    }
}
