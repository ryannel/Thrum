use super::cook_loop::Fixture;
use thrum_cook::Cooker;

#[test]
fn ordinary_products_keep_their_addresses() {
    let fixture = Fixture::new();
    let report = Cooker::open(fixture.config())
        .expect("ordinary store")
        .cook_all()
        .expect("ordinary store");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let manifest = fixture
        .store()
        .load_manifest(&report.published.expect("ordinary store"))
        .expect("ordinary store");
    for entry in manifest.entries() {
        let bytes = fixture.store().map(&entry.product).expect("stored product");
        entry.product.verify(&bytes).expect("product bytes");
    }
    let hashes: Vec<_> = manifest
        .entries()
        .map(|e| format!("{} {:?} {}", e.name, e.profile, e.product))
        .collect();
    assert_eq!(
        hashes,
        [
            "textures/checker Portable 17cb51edc96ddb40a749aede09624d5a23abd115102ec1b91b267234cd543033",
            "textures/checker DesktopBc 715c22e6c377b3c11c24fed1133e36d7f0e6ff470f54084f6598efc9829329f7",
            "textures/checker AppleAstc ffad9cee838f7262ccd64673847d010e0f07a9d8a1a4a5505e4b6e3303f41fc3",
            "meshes/terrain Portable 35b0bc081574017e6689c4960772199452cb2f4a2c7cf138bcc6a45f0392e9b1",
            "cloud Portable 949975e92a7173b4e769e6e94641fe8b5cfc64c11e04a1154190a2b7331ef3fc",
            "cloud DesktopBc c49b533997d1aaea00ec93fdbef699916a3f7c6e2bec84092b596b620d25b918",
            "cloud AppleAstc 949975e92a7173b4e769e6e94641fe8b5cfc64c11e04a1154190a2b7331ef3fc",
        ]
    );
}
