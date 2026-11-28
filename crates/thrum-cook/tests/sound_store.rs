use std::path::PathBuf;

use thrum_asset::{ContentHash, ProductKind, Profile, audio::MusicProduct};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};

use crate::sound_support::{OGG_MONO, pcm_wav, wav};

fn binding(cooker: &Cooker, name: &str) -> (ProductKind, ContentHash) {
    let store = cooker.store();
    let head = store.read_head().expect("read HEAD").expect("published");
    let manifest = store.load_manifest(&head).expect("manifest");
    let entry = manifest
        .resolve(name, &Profile::ALL)
        .expect("logical binding");
    assert_eq!(entry.profile, Profile::Portable);
    assert_eq!(manifest.entries().filter(|e| e.name == name).count(), 1);
    (entry.kind, entry.product)
}

#[test]
fn source_and_sidecar_edits_publish_their_kinds_and_keep_last_good_on_failure() {
    let root = thrum_test_support::Scratch::new("audio-store");
    let source = root.join("source");
    std::fs::create_dir_all(source.join("audio")).expect("create source");
    let save = |name: &str, bytes: &[u8]| std::fs::write(source.join(name), bytes).expect("save");
    save("audio/effect.wav", &pcm_wav(1, 720));
    save("audio/field.ogg", OGG_MONO);
    save("audio/theme.wav", &pcm_wav(2, 720));
    save("audio/theme.music.json", br#"{"loop_seconds":0.0025}"#);
    let config = CookConfig {
        source,
        store: root.join("store"),
        profiles: Profile::ALL.to_vec(),
        quality: Quality::Fast,
        durability: Durability::Process,
    };
    let mut cooker = Cooker::open(config.clone()).expect("open cooker");
    let first = cooker.cook_all().expect("initial cook");
    assert!(first.failed.is_empty(), "{:?}", first.failed);
    assert_eq!(first.cooked, 3);
    let generation = first.published.expect("publish").generation;
    let (kind, effect) = binding(&cooker, "audio/effect");
    assert_eq!(kind, ProductKind::Sound);
    assert_eq!(binding(&cooker, "audio/field").0, ProductKind::Sound);
    let (kind, track) = binding(&cooker, "audio/theme");
    assert_eq!(kind, ProductKind::Music);
    let map = cooker.store().map(&track).expect("track bytes");
    assert_eq!(
        MusicProduct::open(&map).unwrap().layout().loop_point(),
        Some(120)
    );

    let save =
        |name: &str, bytes: &[u8]| std::fs::write(config.source.join(name), bytes).expect("save");
    let update = |cooker: &mut Cooker, path: &str| {
        cooker
            .cook_changed(&[PathBuf::from(path)])
            .expect("incremental cook")
    };
    save("audio/effect.wav", &pcm_wav(1, 721));
    let second = update(&mut cooker, "audio/effect.wav");
    assert_eq!(
        second.published.expect("changed source").generation,
        generation + 1
    );
    assert_ne!(binding(&cooker, "audio/effect").1, effect);
    save("audio/effect.music.json", b"{}");
    let third = update(&mut cooker, "audio/effect.music.json");
    assert_eq!(
        third.published.expect("new sidecar").generation,
        generation + 2
    );
    let (kind, previous) = binding(&cooker, "audio/effect");
    assert_eq!(kind, ProductKind::Music);
    let map = cooker.store().map(&previous).expect("track bytes");
    assert_eq!(
        MusicProduct::open(&map).unwrap().layout().loop_point(),
        None
    );

    for seconds in [f64::from(721) / 48_000.0, 0.5] {
        save(
            "audio/effect.music.json",
            format!(r#"{{"loop_seconds":{seconds}}}"#).as_bytes(),
        );
        let refusal = update(&mut cooker, "audio/effect.music.json");
        assert!(refusal.published.is_none());
        assert_eq!(refusal.failed.len(), 1);
        assert!(
            refusal.failed[0].1.contains("audio/effect.wav")
                && refusal.failed[0].1.contains("loop point")
        );
        assert_eq!(
            binding(&cooker, "audio/effect"),
            (ProductKind::Music, previous)
        );
    }

    save("audio/effect.wav", b"broken WAV");
    let refusal = update(&mut cooker, "audio/effect.wav");
    assert!(refusal.published.is_none());
    assert_eq!(refusal.failed.len(), 1);
    assert!(
        refusal.failed[0].1.contains("audio/effect.wav")
            && refusal.failed[0].1.contains("RIFF WAV")
    );
    assert_eq!(
        binding(&cooker, "audio/effect"),
        (ProductKind::Music, previous)
    );

    save("audio/effect.wav", &pcm_wav(1, 721));
    save("audio/effect.music.json", b"{}");
    let second_store = CookConfig {
        store: root.join("fresh-store"),
        ..config
    };
    let mut fresh = Cooker::open(second_store).expect("new independent cook");
    assert_eq!(fresh.cook_all().expect("fresh cook").cooked, 3);
    assert_eq!(
        binding(&fresh, "audio/effect"),
        (ProductKind::Music, previous)
    );
    assert_eq!(binding(&fresh, "audio/theme"), (ProductKind::Music, track));
    assert_eq!(
        binding(&fresh, "audio/field"),
        binding(&cooker, "audio/field")
    );
}

#[test]
fn prior_audio_actions_are_recooked_to_the_same_products_as_a_fresh_store() {
    let root = thrum_test_support::Scratch::new("audio-store-upgrade");
    let source = root.join("source");
    std::fs::create_dir_all(&source).expect("create source");
    let mut samples = [0.0; 441];
    samples[220] = 12_000.0;
    let impulse = wav(&samples, 1, 44_100, 1, 16);
    std::fs::write(source.join("effect.wav"), &impulse).unwrap();
    std::fs::write(source.join("theme.wav"), &impulse).unwrap();
    std::fs::write(
        source.join("theme.music.json"),
        br#"{"loop_seconds":0.0025}"#,
    )
    .unwrap();
    let config = CookConfig {
        source,
        store: root.join("warm"),
        profiles: Profile::ALL.to_vec(),
        quality: Quality::Fast,
        durability: Durability::Process,
    };

    // These keys and products came from cooking the source above with 8e9bec4e18fe.
    let mut warm = Cooker::open(config.clone()).unwrap();
    let prior_actions: [(&str, &[u8]); 2] = [
        (
            "95124bda1ac8c1675b02cada05b9b7d23bf53fbce4ad907adc020719740661e9",
            include_bytes!("fixtures/audio/prior-resampler.sound"),
        ),
        (
            "13dcbb4e4d6755e3897dc7c8db1ad29bb1e46b234cb3c86714f47227841a4784",
            include_bytes!("fixtures/audio/prior-resampler.music"),
        ),
    ];
    for (key, bytes) in prior_actions {
        let hash = ContentHash::of(bytes);
        let path = warm.store().product_path(&hash);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
        let mut record = hash.as_bytes().to_vec();
        record.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        std::fs::write(config.store.join("actions").join(key), record).unwrap();
    }

    let upgrade = warm.cook_all().unwrap();
    assert!(upgrade.failed.is_empty(), "{:?}", upgrade.failed);
    assert_eq!((upgrade.cooked, upgrade.reused), (2, 0));
    assert!(upgrade.published.is_some());
    drop(warm);

    let mut fresh = Cooker::open(CookConfig {
        store: root.join("fresh"),
        ..config.clone()
    })
    .unwrap();
    assert_eq!(fresh.cook_all().unwrap().cooked, 2);

    let mut warm = Cooker::open(config).unwrap();
    let repeat = warm.cook_all().unwrap();
    assert!(repeat.failed.is_empty(), "{:?}", repeat.failed);
    assert_eq!((repeat.cooked, repeat.reused), (0, 2));
    assert!(repeat.published.is_none());
    for name in ["effect", "theme"] {
        assert_eq!(binding(&warm, name), binding(&fresh, name));
    }
}
