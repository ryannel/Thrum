use super::*;
use thrum_asset::audio::MusicProduct;

fn wave(path: &Path, sample: i16) {
    let mut wav = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .expect("open fixture WAV");
    for _ in 0..96 {
        wav.write_sample(sample).expect("write sample");
    }
    wav.finalize().expect("close fixture WAV");
}

#[test]
fn music_layers_racing_saves_keep_the_last_good_binding_in_each_generation() {
    let root = thrum_test_support::Scratch::new("music-plan-races");
    let source = root.join("source");
    crate::fs::create_dir(&source).expect("source folder");
    let description = source.join("theme.music.json");
    let sibling = source.join("effect.wav");
    for (file, sample) in [("bed.wav", 100), ("lead.wav", 200), ("theme.wav", 300)] {
        wave(&source.join(file), sample);
    }
    wave(&sibling, 400);
    let original = br#"{"layers":["bed.wav","lead.wav"],"loop_seconds":0}"#;
    let edited = br#"{"layers":["bed.wav","lead.wav"],"loop_seconds":0.001}"#;
    crate::fs::write(&description, original).expect("initial description");
    let config = CookConfig {
        source: source.clone(),
        store: root.join("store"),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    };
    let mut cooker = Cooker::open(config).expect("cooker");
    let binding = |cooker: &Cooker, head: Head| {
        let store = cooker.store();
        assert_eq!(store.read_head().expect("read HEAD"), Some(head));
        let manifest = store.load_manifest(&head).expect("load published manifest");
        let theme = manifest
            .resolve("theme", &[Profile::Portable])
            .expect("every publication resolves the theme");
        assert_eq!(theme.kind, ProductKind::Music);
        let bytes = store.map(&theme.product).expect("map music");
        let layout = MusicProduct::open(&bytes).expect("read track").layout();
        assert_eq!(layout.layers(), 2);
        let effect = manifest.resolve("effect", &[Profile::Portable]).unwrap();
        (theme.product, layout.loop_point(), effect.product)
    };
    let initial = cooker.cook_all().unwrap().published.unwrap();
    let (old, point, effect) = binding(&cooker, initial);
    assert_eq!(point, Some(0));

    // Change a sibling before each scan, so retaining the track must work even when
    // another asset publishes a new generation during the race.
    wave(&sibling, 500);
    let scan = cooker.stat.scan_all(&source).unwrap();
    crate::fs::write(&description, edited).unwrap();
    let report = cooker.cycle(scan, Duration::ZERO).unwrap();
    assert_eq!(
        report.failed,
        [("theme".into(), CookError::SourceChanged.to_string())]
    );
    let during_save = report.published.unwrap();
    assert_eq!(during_save.generation, initial.generation + 1);
    let (still_old, point, new_effect) = binding(&cooker, during_save);
    assert_eq!((still_old, point), (old, Some(0)));
    assert_ne!(new_effect, effect);
    let changed = cooker.cook_all().unwrap();
    assert_eq!(changed.failed, []);
    let changed = changed.published.unwrap();
    assert_eq!(changed.generation, during_save.generation + 1);
    let (new, point, _) = binding(&cooker, changed);
    assert_ne!(new, old);
    assert_eq!(point, Some(48));

    wave(&sibling, 600);
    let scan = cooker.stat.scan_all(&source).unwrap();
    crate::fs::write(&description, br#"{"layers":[]}"#).unwrap();
    let report = cooker.cycle(scan, Duration::ZERO).unwrap();
    assert_eq!(
        report.failed,
        [("theme".into(), CookError::SourceChanged.to_string())]
    );
    let during_refusal = report.published.unwrap();
    assert_eq!(during_refusal.generation, changed.generation + 1);
    let (retained, point, effect) = binding(&cooker, during_refusal);
    assert_eq!((retained, point), (new, Some(48)));
    assert_ne!(effect, new_effect);
    let refused = cooker.cook_all().unwrap();
    assert_eq!(refused.failed.len(), 1);
    assert_eq!(refused.failed[0].0, "theme");
    assert!(refused.failed[0].1.contains("got 0"));
    assert!(refused.published.is_none());
    assert_eq!(binding(&cooker, during_refusal), (new, Some(48), effect));

    // Missing at read time is not removal until a scan sees it missing.
    let scan = cooker.stat.scan_all(&source).unwrap();
    crate::fs::remove_file(&description).unwrap();
    let race = cooker.cycle(scan, Duration::ZERO).unwrap();
    assert!(race.published.is_none());
    assert_eq!(binding(&cooker, during_refusal), (new, Some(48), effect));
    let removed = cooker.cook_all().unwrap().published.unwrap();
    assert_eq!(removed.generation, during_refusal.generation + 1);
    let manifest = cooker.store().load_manifest(&removed).unwrap();
    assert_eq!(
        manifest
            .resolve("theme", &[Profile::Portable])
            .unwrap()
            .kind,
        ProductKind::Sound
    );
}
