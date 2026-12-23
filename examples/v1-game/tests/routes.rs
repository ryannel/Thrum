//! A valley route names the cooked content its pictures show, and a capture refuses any other. This
//! says so when a change to the cooker or to the valley's source leaves the routes behind, before an
//! hour of exact pictures does.

use std::path::Path;

use thrum_asset::{AssetStore, Profile};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};
use thrum_test_support::Scratch;

const VALLEY: [&str; 4] = [
    "culling-fast-yaw",
    "effect-after-opaque",
    "effect-state",
    "moving-v1",
];

#[test]
fn a_valley_route_names_what_the_cooker_makes_of_the_valley() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR"));
    let scratch = Scratch::new("valley-routes");
    // As `thrum-cook cook` makes it, which is how every capture does.
    let mut cooker = Cooker::open(CookConfig {
        source: example.join("assets/showcase"),
        store: scratch.join("store"),
        profiles: Profile::ALL.to_vec(),
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("open the valley's cooker");
    let report = cooker.cook_all().expect("cook the valley");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let store = AssetStore::new(scratch.join("store"));
    let head = store
        .read_head()
        .expect("read HEAD")
        .expect("a publication");
    let cooked = head.manifest.to_hex();
    for route in VALLEY {
        let path = example.join("routes").join(route).with_extension("json");
        let text = std::fs::read_to_string(&path).expect("read a route");
        let route: serde_json::Value = serde_json::from_str(&text).expect("a route is JSON");
        assert_eq!(
            route["cooked_root"],
            cooked,
            "the valley cooks to {cooked} now: write that as `cooked_root` in {}, then run \
             `./dev slow exact-images`, which says whether its pictures changed",
            path.display()
        );
    }
}
