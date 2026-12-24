//! Sounds and music in a game's typed catalog, and a cooked store held to it.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use thrum_asset::{AssetStore, Profile, audio::MusicProduct};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "thrum-sound-catalog-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        drop(fs::remove_dir_all(&path));
        fs::create_dir_all(path.join("assets")).expect("scratch assets");
        Self(path)
    }

    fn assets(&self) -> PathBuf {
        self.0.join("assets")
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        let path = self.assets().join(name);
        fs::create_dir_all(path.parent().expect("an asset folder")).expect("asset folder");
        fs::write(path, bytes).expect("asset file");
    }

    fn cook(&self) -> AssetStore {
        let store = self.0.join("store");
        let mut cooker = Cooker::open(CookConfig {
            source: self.assets(),
            store: store.clone(),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("open the cooker");
        let report = cooker.cook_all().expect("cook the assets");
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        AssetStore::new(store)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

/// A mono 48 kHz WAV of a tone.
fn wav(hz: f32, seconds: f32) -> Vec<u8> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a short test tone"
    )]
    let frames = (48_000.0 * seconds) as u32;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + frames * 2).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes());
    bytes.extend_from_slice(&96_000_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(frames * 2).to_le_bytes());
    for frame in 0..frames {
        #[expect(clippy::cast_precision_loss, reason = "a short test tone")]
        let phase = std::f32::consts::TAU * hz * frame as f32 / 48_000.0;
        #[expect(clippy::cast_possible_truncation, reason = "a sample in range")]
        let sample = (phase.sin() * 12_000.0) as i16;
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

fn ogg() -> Vec<u8> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/thrum-cook/tests/fixtures/audio/tone-48000-1.ogg");
    fs::read(fixture).expect("the cooker's Ogg fixture")
}

fn layers(store: &AssetStore, track: &str) -> Vec<String> {
    let head = store.read_head().expect("HEAD").expect("a publication");
    let manifest = store.load_manifest(&head).expect("manifest");
    let entry = manifest
        .resolve(track, &[Profile::Portable])
        .unwrap_or_else(|| panic!("{track} is cooked"));
    let bytes = store.map(&entry.product).expect("product");
    MusicProduct::open(&bytes)
        .expect("a music product")
        .layout()
        .layer_names(&bytes)
        .expect("layer names")
        .map(str::to_owned)
        .collect()
}

fn catalog(scratch: &Scratch) -> String {
    thrum_cli::asset_catalog(&scratch.assets()).unwrap_or_else(|finding| panic!("{finding}"))
}

#[test]
fn wav_and_ogg_sounds_and_a_four_layer_track_are_typed_constants() {
    let scratch = Scratch::new();
    scratch.write("sounds/kick.wav", &wav(440.0, 0.1));
    scratch.write("sounds/rain.ogg", &ogg());
    for (layer, hz) in [
        ("calm", 300.0),
        ("hunt", 500.0),
        ("horde", 600.0),
        ("boss", 700.0),
    ] {
        scratch.write(&format!("music/{layer}.wav"), &wav(hz, 0.5));
    }
    scratch.write(
        "music/night.music.ron",
        br#"Music(loop_from: 0.25, layers: ["calm.wav", "hunt.wav", "horde.wav", "boss.wav"])"#,
    );
    let art = catalog(&scratch);
    // A long line is broken as rustfmt has it.
    let lines = art.split_whitespace().collect::<Vec<_>>().join(" ");
    for expected in [
        r#"pub const KICK: ::thrum::SoundAsset = ::thrum::SoundAsset::new("sounds/kick");"#,
        r#"pub const RAIN: ::thrum::SoundAsset = ::thrum::SoundAsset::new("sounds/rain");"#,
        r#"pub const NIGHT: ::thrum::MusicAsset = ::thrum::MusicAsset::new("music/night", &["calm", "hunt", "horde", "boss"]);"#,
        r#"pub const CALM: ::thrum::MusicLayer = ::thrum::MusicLayer::new("music/night", 0);"#,
        r#"pub const HUNT: ::thrum::MusicLayer = ::thrum::MusicLayer::new("music/night", 1);"#,
        r#"pub const HORDE: ::thrum::MusicLayer = ::thrum::MusicLayer::new("music/night", 2);"#,
        r#"pub const BOSS: ::thrum::MusicLayer = ::thrum::MusicLayer::new("music/night", 3);"#,
    ] {
        assert!(lines.contains(expected), "{expected}\n{art}");
    }
    assert!(art.contains("pub mod r#sounds"), "{art}");
    assert!(art.contains("pub mod r#night"), "{art}");
    // The layers' recordings belong to the track, and are not sounds of their own.
    assert!(!art.contains("SoundAsset::new(\"music/"), "{art}");

    let store = scratch.cook();
    assert_eq!(
        layers(&store, "music/night"),
        ["calm", "hunt", "horde", "boss"]
    );
    let head = store.read_head().unwrap().unwrap();
    let manifest = store.load_manifest(&head).unwrap();
    for sound in ["sounds/kick", "sounds/rain"] {
        assert!(
            manifest.resolve(sound, &[Profile::Portable]).is_some(),
            "{sound}"
        );
    }
}

fn refused(scratch: &Scratch) -> String {
    thrum_cli::asset_catalog(&scratch.assets()).expect_err("the catalog is refused")
}

#[test]
fn a_misnamed_recording_or_a_missing_layer_is_refused_with_the_nearest_name() {
    let scratch = Scratch::new();
    for layer in ["calm", "hunt"] {
        scratch.write(&format!("music/{layer}.wav"), &wav(300.0, 0.5));
    }
    scratch.write(
        "music/night.music.ron",
        br#"Music(layers: ["calm.wav", "hnut.wav"])"#,
    );
    let finding = refused(&scratch);
    assert!(finding.contains("T0616"), "{finding}");
    assert!(finding.contains("night.music.ron:1:"), "{finding}");
    assert!(finding.contains("\"hnut.wav\""), "{finding}");
    assert!(
        finding.contains("hunt.wav"),
        "the nearest recording: {finding}"
    );

    scratch.write(
        "music/night.music.ron",
        br#"Music(layers: ["calm.wav", "hunt.wav", "boss.wav"])"#,
    );
    let finding = refused(&scratch);
    assert!(
        finding.contains("T0616") && finding.contains("\"boss.wav\""),
        "{finding}"
    );

    // A track of one recording names it by the Music file's own name.
    fs::remove_file(scratch.assets().join("music/night.music.ron")).unwrap();
    scratch.write("music/dusk.music.ron", b"Music(loop_from: 1.0)");
    scratch.write("music/dusky.wav", &wav(300.0, 0.5));
    let finding = refused(&scratch);
    assert!(
        finding.contains("T0616") && finding.contains("dusky.wav"),
        "{finding}"
    );
}

#[test]
fn a_store_cooked_with_other_layers_refuses_startup() {
    let scratch = Scratch::new();
    for layer in ["calm", "hunt", "boss"] {
        scratch.write(&format!("music/{layer}.wav"), &wav(300.0, 0.5));
    }
    scratch.write(
        "music/night.music.ron",
        br#"Music(layers: ["calm.wav", "boss.wav"])"#,
    );
    let store = scratch.cook();
    assert_eq!(layers(&store, "music/night"), ["calm", "boss"]);
    // The game was rebuilt with a third layer the store has not been cooked with.
    let rebuilt =
        r#"[{"music": "music/night", "layers": ["calm", "hunt", "boss"], "loop_from": 0.0}]"#;
    let refusal = thrum::__verify_cooked_music(rebuilt, &scratch.0.join("store"))
        .expect_err("startup is refused")
        .to_string();
    for part in [
        "T0615",
        "music/night",
        r#"["calm", "hunt", "boss"]"#,
        r#"["calm", "boss"]"#,
        "thrum run",
    ] {
        assert!(refusal.contains(part), "{part}: {refusal}");
    }
    let agreed = r#"[{"music": "music/night", "layers": ["calm", "boss"], "loop_from": 0.0}]"#;
    thrum::__verify_cooked_music(agreed, &scratch.0.join("store")).expect("the same layers start");
}
