//! A sound that is computed until it has a recording: cooked like any other, and gone when a
//! recording of its name is there.

use thrum_asset::{ProductKind, audio::SoundProduct};
use thrum_cook::Cooker;

use crate::music_layers::{config, recording, save};

#[test]
fn a_recording_takes_the_place_of_the_stand_in_with_its_name() {
    let root = thrum_test_support::Scratch::new("stand-in");
    let config = config(&root);
    save(&config, "knock.standin.ron", b"Knock(weight: 0.8)");
    let source = config.source.clone();
    let mut cooker = Cooker::open(config.clone()).expect("open the cooker");
    let mut frames = || {
        let report = cooker.cook_all().expect("cook the sound");
        assert_eq!(report.failed, []);
        let head = report.published.expect("a new generation");
        let store = cooker.store();
        let manifest = store.load_manifest(&head).expect("manifest");
        let found: Vec<_> = manifest.entries().collect();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].name, found[0].kind),
            ("knock", ProductKind::Sound)
        );
        let bytes = store.map(&found[0].product).expect("the cooked sound");
        SoundProduct::open(&bytes).expect("a sound").frames()
    };
    let listed = || {
        let (records, _) = thrum_cook::sdk_catalog(&source).expect("the catalog");
        serde_json::from_str::<serde_json::Value>(&records).expect("records")
    };
    assert!(frames() > 10_000);
    assert_eq!(
        listed(),
        serde_json::json!([{"sound": "knock", "stand_in": true}])
    );
    save(&config, "knock.wav", &recording(1, 48_000, 900, 300));
    assert_eq!(frames(), 900);
    assert_eq!(listed(), serde_json::json!([{"sound": "knock"}]));
}
