use std::path::Path;

use thrum_asset::{
    ContentHash, ProductKind, Profile,
    audio::{MusicProduct, qoa::Cursor},
};
use thrum_cook::{AudioKind, CookConfig, Cooker, Durability, Quality, cook_audio};

use crate::sound_support::{tone, wav};

pub(crate) fn recording(channels: u16, rate: u32, frames: u32, frequency: u32) -> Vec<u8> {
    let hz = &[frequency, frequency + 223][..usize::from(channels)];
    wav(&tone(rate, frames, hz), channels, rate, 1, 16)
}

pub(crate) fn config(root: &thrum_test_support::Scratch) -> CookConfig {
    let source = root.join("source");
    std::fs::create_dir(&source).expect("create source folder");
    CookConfig {
        source,
        store: root.join("store"),
        profiles: Profile::ALL.to_vec(),
        quality: Quality::Fast,
        durability: Durability::Process,
    }
}

pub(crate) fn track(cooker: &Cooker) -> (ContentHash, Vec<u8>) {
    let store = cooker.store();
    let head = store
        .read_head()
        .expect("read HEAD")
        .expect("published generation");
    let manifest = store.load_manifest(&head).expect("load manifest");
    let item = manifest
        .resolve("theme", &Profile::ALL)
        .expect("theme binding");
    assert_eq!(item.kind, ProductKind::Music);
    assert_eq!(item.profile, Profile::Portable);
    (
        item.product,
        store
            .map(&item.product)
            .expect("map cooked product")
            .to_vec(),
    )
}

pub(crate) const NAMES: [&str; 4] = ["bed", "rhythm", "harmony", "lead"];

pub(crate) fn save(config: &CookConfig, file: &str, bytes: &[u8]) {
    std::fs::write(config.source.join(file), bytes).expect("save fixture");
}

pub(crate) fn describe(config: &CookConfig, layers: &[&str]) {
    save(
        config,
        "theme.music.json",
        &serde_json::to_vec(&serde_json::json!({
            "loop_seconds": 0.000_437_5,
            "layers": layers
        }))
        .expect("encode layer manifest"),
    );
}

fn four_layers(config: &CookConfig, frames: u32) {
    for (name, frequency) in NAMES.into_iter().zip([330, 440, 550, 660]) {
        save(
            config,
            &format!("{name}.wav"),
            &recording(2, 48_000, frames, frequency),
        );
    }
}

#[test]
fn the_manifest_muxes_two_three_and_four_recordings_in_time_order() {
    let root = thrum_test_support::Scratch::new("layer-order");
    let config = config(&root);
    four_layers(&config, 5217);
    let paths = NAMES.map(|name| format!("{name}.wav"));
    let chosen = [
        paths[2].as_str(),
        paths[0].as_str(),
        paths[3].as_str(),
        paths[1].as_str(),
    ];
    for count in 2..=4 {
        describe(&config, &chosen[..count]);
        let mut cooker = Cooker::open(config.clone()).unwrap();
        assert_eq!(cooker.cook_all().expect("cook fixture").failed, []);
        let (_, bytes) = track(&cooker);
        let product = MusicProduct::open(&bytes).unwrap();
        let layout = product.layout();
        assert_eq!(layout.loop_point(), Some(21));
        assert_eq!(layout.layers(), count);
        let names = chosen[..count]
            .iter()
            .map(|name| name.strip_suffix(".wav").unwrap());
        assert!(layout.layer_names(&bytes).unwrap().eq(names));

        let first = thrum_asset::audio::qoa::frame_header(5120, 2);
        let size = usize::from(u16::from_be_bytes([first[6], first[7]]));
        let codec = product.qoa();
        for (layer, source) in chosen[..count].iter().enumerate() {
            let pcm = std::fs::read(config.source.join(source)).unwrap();
            let solo = cook_audio(
                Path::new(source),
                &pcm,
                AudioKind::Music {
                    loop_seconds: Some(0.000_437_5),
                },
            )
            .unwrap();
            let standalone = MusicProduct::open(&solo).unwrap().qoa();
            assert_eq!(
                &codec[layer * size..(layer + 1) * size],
                &standalone[8..8 + size]
            );
            let tail = &standalone[8 + size..];
            let start = size * count + layer * tail.len();
            assert_eq!(&codec[start..start + tail.len()], tail);
        }
    }
}

#[test]
fn invalid_layer_counts_lengths_channels_and_names_keep_the_last_good_binding() {
    let root = thrum_test_support::Scratch::new("layer-refusal");
    let config = config(&root);
    let mut cooker = Cooker::open(config.clone()).unwrap();
    for (name, hz) in NAMES.into_iter().zip([330, 440, 550, 660]) {
        save(
            &config,
            &format!("{name}.wav"),
            &recording(2, 44_100, 4704, hz),
        );
    }
    describe(&config, &["bed.wav", "rhythm.wav"]);
    assert_eq!(cooker.cook_all().expect("cook fixture").failed, []);
    let good = track(&cooker).0;
    let refuse = |cooker: &mut Cooker, part: &str| {
        let report = cooker.cook_all().expect("cook fixture");
        let failure = &report
            .failed
            .iter()
            .find(|(name, _)| name == "theme")
            .unwrap()
            .1;
        assert!(failure.contains(part), "{failure}");
        assert_eq!(track(cooker).0, good);
        failure.clone()
    };
    save(&config, "rhythm.wav", &recording(2, 44_100, 4705, 440));
    assert!(refuse(&mut cooker, "5121 frames after resampling").contains("bed.wav"));
    save(&config, "rhythm.wav", &recording(1, 44_100, 4704, 440));
    assert!(refuse(&mut cooker, "1 channels").contains("rhythm.wav"));
    save(&config, "rhythm.wav", &recording(2, 44_100, 4704, 440));
    describe(&config, &[]);
    refuse(&mut cooker, "got 0");
    describe(
        &config,
        &[
            "bed.wav",
            "rhythm.wav",
            "harmony.wav",
            "lead.wav",
            "extras.wav",
        ],
    );
    assert!(refuse(&mut cooker, "got 5").contains("extras.wav"));
    describe(&config, &["bed.wav", "another/bed.ogg"]);
    assert!(refuse(&mut cooker, "duplicate layer name").contains("another/bed.ogg"));
}

#[test]
fn edits_to_the_second_and_fourth_sources_are_discovered_without_editing_the_manifest() {
    let root = thrum_test_support::Scratch::new("layer-incremental");
    let config = config(&root);
    four_layers(&config, 720);
    describe(
        &config,
        &["bed.wav", "rhythm.wav", "harmony.wav", "lead.wav"],
    );
    let mut cooker = Cooker::open(config.clone()).unwrap();
    let initial = cooker.cook_all().expect("cook fixture");
    assert_eq!(initial.failed, []);
    let mut generation = initial.published.unwrap().generation;
    let mut previous = track(&cooker);
    for (index, file) in ["rhythm.wav", "lead.wav"].into_iter().enumerate() {
        save(&config, file, &recording(2, 48_000, 720, 1400));
        let changed = cooker.cook_changed(&[file.into()]).unwrap();
        assert_eq!(changed.failed, []);
        generation += 1;
        assert_eq!(changed.published.unwrap().generation, generation);
        let new = track(&cooker);
        assert_ne!(new, previous);
        let mut fresh_config = config.clone();
        fresh_config.store = root.join(format!("fresh-{index}"));
        let mut fresh = Cooker::open(fresh_config).unwrap();
        assert_eq!(fresh.cook_all().expect("cook fixture").failed, []);
        assert_eq!(new, track(&fresh));
        previous = new;
    }
    let unchanged = cooker.cook_all().expect("cook fixture");
    assert_eq!(unchanged.cooked, 0);
    assert_eq!(previous, track(&cooker));
    save(&config, "lead.wav", &recording(2, 48_000, 719, 1400));
    let refused = cooker.cook_changed(&["lead.wav".into()]).unwrap();
    assert!(
        refused
            .failed
            .iter()
            .any(|(name, cause)| name == "theme" && cause.contains("719 frames"))
    );
    assert_eq!(previous, track(&cooker));
}

#[test]
fn a_legacy_sidecar_keeps_the_standalone_qoa_and_decoded_samples() {
    let root = thrum_test_support::Scratch::new("single-layer-recipe");
    let config = config(&root);
    let recording = recording(2, 48_000, 5123, 440);
    save(&config, "theme.wav", &recording);
    save(&config, "theme.music.json", br#"{"loop_seconds":0}"#);
    let mut cooker = Cooker::open(config).expect("open cooker");
    assert_eq!(cooker.cook_all().expect("cook fixture").failed, []);
    let (_, bytes) = track(&cooker);
    let layout = MusicProduct::open(&bytes).unwrap().layout();
    assert!(layout.layer_names(&bytes).unwrap().eq([""]));
    let legacy = cook_audio(
        Path::new("theme.wav"),
        &recording,
        AudioKind::Music {
            loop_seconds: Some(0.0),
        },
    )
    .unwrap();
    assert_eq!(bytes, legacy);
    // Digest pinned against this waveform cooked on the incoming pre-layer code (see LOG).
    let mut cursor = Cursor::default();
    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    while let Some(frame) = cursor.next(layout, &bytes) {
        for byte in frame.into_iter().flat_map(i16::to_le_bytes) {
            digest = (digest ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
    assert_eq!(digest, 0x7837_daa7_7243_627f);
}
