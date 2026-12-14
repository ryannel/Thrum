//! WP3.4: the reference trek with its tile store connected to a cooked store
//! that the nav cook wrote for the trek's level, gate open, reproduces every
//! retained digest, takes every tile from the store until the gate first
//! closes and afterwards builds only tiles the gate reaches.

// The nav cook runs on the Mac, where thrum-cook is built for this example.
#[cfg(target_os = "macos")]
#[test]
fn the_stored_trek_reproduces_every_digest_and_builds_only_what_the_gate_changed() {
    use nav_run::{CookedTiles, cook_trek};
    use std::sync::Arc;
    use trek_3d::{TraceResult, run, run_with_store};

    const RETAINED: &str = include_str!("fixtures/trek-digests.txt");

    fn rows(result: &TraceResult) -> Vec<String> {
        result
            .timeline()
            .iter()
            .enumerate()
            .map(|(i, digest)| format!("{} {digest:016x}", i + 1))
            .collect()
    }

    /// A folder of its own under the system's temporary folder, removed on drop.
    struct Folder(std::path::PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    let folder = Folder(std::env::temp_dir().join(format!(
        "thrum-stored-trek-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    )));
    let cook = cook_trek(&folder.0).expect("the nav cook writes the trek's store");
    println!("cook {cook}");
    let retained: Vec<&str> = RETAINED.lines().collect();
    for straight in [true, false] {
        let tiles = CookedTiles::open(&folder.0.join("store")).expect("the cooked store opens");
        assert!(tiles.nav_tiles() > 0);
        let result = run_with_store(straight, false, Some(Arc::new(tiles)));
        assert_eq!(
            rows(&result),
            retained,
            "straight {straight}: retained digests"
        );
        let store = &result.store;
        println!(
            "straight {straight}: stored {} built {} refused {} first close {:?} built before {} beyond gate {}",
            store.stored,
            store.built,
            store.refused,
            store.first_close,
            store.built_before_close,
            store.built_beyond_gate.len()
        );
        assert!(store.first_close.is_some(), "the gate closes");
        assert_eq!(
            store.built_before_close, 0,
            "no tile built before the gate closes"
        );
        assert!(
            store.built_beyond_gate.is_empty(),
            "built only tiles the gate reached: {:?}",
            store.built_beyond_gate
        );
        assert!(store.stored > 0 && store.built > 0, "{store:?}");
        assert_eq!(store.refused, 0);
    }
    // With no store every tile is built, and the digests are the same.
    let cold = run(true, false);
    assert_eq!(cold.store.stored, 0);
    assert!(cold.store.built_before_close > 0);
}
