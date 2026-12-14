//! WP3.3: the nav cook writes one nav tile product for each tile of each nav
//! agent into a cooked store beside the game's other products, and source
//! cooks carry them in every manifest they publish.

use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

use thrum_asset::{AssetStore, Manifest, ProductKind, Profile};
use thrum_cook::{CookConfig, Cooker, Durability, Quality, cook_nav, demo, watch};
use thrum_core::profile::Number;
use thrum_nav::{NavAgent, NavLevel, TileBuilder, TileId, level_tiles_within, tile_price};
use thrum_nav_fixtures::levels::{n, ratio, small, solid, v, vi, walker};
use thrum_sim3d::{FixedLevel, Heightfield, Piece, PieceBuilder, Vector3};

struct Fixture {
    root: thrum_test_support::Scratch,
}

impl Fixture {
    fn new() -> Self {
        let root = thrum_test_support::Scratch::new("nav-cook");
        std::fs::create_dir_all(root.join("source/meshes")).expect("create source");
        demo::write_grid_gltf(&root.join("source/meshes"), "rock", 8, 0.2).expect("write gltf");
        Self { root }
    }

    fn source(&self) -> PathBuf {
        self.root.join("source")
    }

    fn config(&self) -> CookConfig {
        CookConfig {
            source: self.source(),
            store: self.root.join("store"),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        }
    }

    fn store(&self) -> AssetStore {
        AssetStore::new(self.root.join("store"))
    }

    fn manifest(&self) -> Manifest {
        let store = self.store();
        store
            .load_manifest(&store.read_head().expect("head").expect("published"))
            .expect("manifest")
    }
}

fn agents() -> [NavAgent; 2] {
    [walker(), small()]
}

/// The gate's bounds, across a gap in the wall.
fn gate() -> (Vector3, Vector3) {
    (v(n(10), n(-1), n(6)), v(ratio(21, 2), n(3), n(9)))
}

/// A small level, about three tiles square for the walker: low hills, a
/// wall with a gap that a gate closes, and a box that can be moved.
fn level(box_x: i32, closed: bool) -> FixedLevel {
    let mut b = PieceBuilder::default();
    let side = 21;
    let heights = (0..side * side)
        .map(|i| ratio((i % side) * (i / side) % 5, 20))
        .collect();
    let mut pieces: Vec<Piece> = vec![
        b.heightfield(
            0,
            Heightfield::new(side, side, n(1), Vector3::ZERO, heights).expect("a grid"),
        )
        .expect("a layer"),
        solid(&mut b, v(n(10), n(-1), n(0)), v(ratio(21, 2), n(3), n(6))),
        solid(&mut b, v(n(10), n(-1), n(9)), v(ratio(21, 2), n(3), n(20))),
        solid(&mut b, vi(box_x, -1, 14), vi(box_x + 1, 2, 15)),
    ];
    if closed {
        let (min, max) = gate();
        pieces.push(solid(&mut b, min, max));
    }
    FixedLevel::assemble(&pieces)
}

/// Every tile of a level for each nav agent, with its identity and stored bytes.
fn tiles(fixed: &FixedLevel) -> Vec<(usize, [i32; 2], TileId, Vec<u8>)> {
    let nav = NavLevel::new(fixed);
    let mut out = Vec::new();
    for (index, agent) in agents().iter().enumerate() {
        for coord in level_tiles_within(nav, agent, Number::ZERO) {
            let identity = tile_price(nav, agent, coord).identity;
            let bytes = TileBuilder::default()
                .build(nav, agent, coord)
                .to_stored(identity);
            out.push((index, coord, identity, bytes));
        }
    }
    out
}

/// Every tile is bound in the published manifest as a nav tile product with
/// the bytes a build gives, read back through `thrum-asset`.
fn assert_held(fixture: &Fixture, expected: &[(usize, [i32; 2], TileId, Vec<u8>)], label: &str) {
    let manifest = fixture.manifest();
    let store = fixture.store();
    for (agent, coord, identity, bytes) in expected {
        let entry = manifest
            .nav_tile(identity.0)
            .unwrap_or_else(|| panic!("{label}: agent {agent} tile {coord:?} is bound"));
        assert_eq!(entry.kind, ProductKind::NavTile, "{label}");
        assert_eq!(entry.profile, Profile::Portable, "{label}");
        let product = store.map(&entry.product).expect("the product maps");
        entry
            .product
            .verify(&product)
            .expect("bytes match their name");
        assert_eq!(
            &product[..],
            &bytes[..],
            "{label}: agent {agent} tile {coord:?}"
        );
    }
}

fn nav_tile_count(manifest: &Manifest) -> usize {
    manifest
        .entries()
        .filter(|entry| entry.kind == ProductKind::NavTile)
        .count()
}

fn mesh_product(manifest: &Manifest) -> thrum_asset::ContentHash {
    let entry = manifest
        .resolve("meshes/rock", &[Profile::Portable])
        .expect("the mesh is bound");
    assert_eq!(entry.kind, ProductKind::Mesh);
    entry.product
}

/// Tiles of every nav agent whose padded bounds the bounds reach.
fn reached(fixed: &FixedLevel, bounds: &[(Vector3, Vector3)]) -> BTreeSet<(usize, [i32; 2])> {
    let nav = NavLevel::new(fixed);
    let mut out = BTreeSet::new();
    for (index, agent) in agents().iter().enumerate() {
        for coord in level_tiles_within(nav, agent, Number::ZERO) {
            let (low, high) = agent.padded_bounds(coord);
            if bounds.iter().any(|(min, max)| {
                min.x <= high[0] && max.x >= low[0] && min.z <= high[1] && max.z >= low[1]
            }) {
                out.insert((index, coord));
            }
        }
    }
    out
}

#[test]
fn the_nav_cook_writes_every_tile_beside_a_cooked_mesh_and_only_what_changed() {
    let fixture = Fixture::new();
    let mut cooker = Cooker::open(fixture.config()).expect("open");
    let first = cooker.cook_all().expect("source cook");
    assert!(first.published.is_some(), "the mesh is published");
    let mesh = mesh_product(&fixture.manifest());

    let open = level(3, false);
    let report = cook_nav(&mut cooker, &[NavLevel::new(&open)], &agents()).expect("nav cook");
    let expected = tiles(&open);
    assert!(expected.len() >= 8, "{} tiles", expected.len());
    assert_eq!(
        report.built,
        expected.len(),
        "one product for each tile of each agent"
    );
    assert_eq!(report.tiles, expected.len());
    assert!(report.published.is_some());
    assert_held(&fixture, &expected, "first nav cook");
    let manifest = fixture.manifest();
    assert_eq!(nav_tile_count(&manifest), expected.len());
    assert_eq!(
        mesh_product(&manifest),
        mesh,
        "the mesh product is unchanged"
    );

    let generation = cooker.generation();
    let again = cook_nav(&mut cooker, &[NavLevel::new(&open)], &agents()).expect("nav cook");
    assert_eq!(again.built, 0, "a second cook builds nothing");
    assert!(again.published.is_none(), "and writes nothing");
    assert_eq!(cooker.generation(), generation);

    let moved = level(5, false);
    let report = cook_nav(&mut cooker, &[NavLevel::new(&moved)], &agents()).expect("nav cook");
    let built: BTreeSet<(usize, [i32; 2])> = report
        .built_tiles
        .iter()
        .map(|(agent, coord, _)| (*agent, *coord))
        .collect();
    let expected_built = reached(
        &moved,
        &[(vi(3, -1, 14), vi(4, 2, 15)), (vi(5, -1, 14), vi(6, 2, 15))],
    );
    assert!(!expected_built.is_empty());
    assert_eq!(
        built, expected_built,
        "exactly the tiles the box's old or new bounds reach"
    );
    assert_eq!(built.len(), report.built);
    assert_held(&fixture, &tiles(&moved), "after the box moved");
    assert_held(&fixture, &expected, "the first cook's tiles stay");
}

#[test]
fn a_cook_of_both_gate_states_holds_the_tiles_of_both() {
    let fixture = Fixture::new();
    let mut cooker = Cooker::open(fixture.config()).expect("open");
    cooker.cook_all().expect("source cook");
    let (open, closed) = (level(3, false), level(3, true));
    let report = cook_nav(
        &mut cooker,
        &[NavLevel::new(&open), NavLevel::new(&closed)],
        &agents(),
    )
    .expect("nav cook");
    let (open_tiles, closed_tiles) = (tiles(&open), tiles(&closed));
    let distinct: BTreeSet<TileId> = open_tiles
        .iter()
        .chain(&closed_tiles)
        .map(|(_, _, identity, _)| *identity)
        .collect();
    assert!(
        distinct.len() > open_tiles.len(),
        "closing the gate changes tiles"
    );
    assert_eq!(report.built, distinct.len());
    assert_held(&fixture, &open_tiles, "gate open");
    assert_held(&fixture, &closed_tiles, "gate closed");
}

#[test]
fn source_cooks_carry_every_nav_tile_in_the_manifests_they_publish() {
    let fixture = Fixture::new();
    let open = level(3, false);
    let expected = tiles(&open);
    {
        let mut cooker = Cooker::open(fixture.config()).expect("open");
        cooker.cook_all().expect("source cook");
        cook_nav(&mut cooker, &[NavLevel::new(&open)], &agents()).expect("nav cook");

        let generation = cooker.generation();
        let unchanged = cooker.cook_all().expect("source cook");
        assert!(
            unchanged.published.is_none(),
            "nothing changed, nothing published"
        );
        assert_eq!(cooker.generation(), generation);

        let before = mesh_product(&fixture.manifest());
        demo::write_grid_gltf(&fixture.source().join("meshes"), "rock", 10, 0.4).expect("edit");
        let edited = cooker.cook_all().expect("source cook");
        assert!(edited.published.is_some(), "the edit is published");
        assert_ne!(
            mesh_product(&fixture.manifest()),
            before,
            "the changed mesh"
        );
        assert_held(&fixture, &expected, "a source cook after an edit");
    }
    {
        let mut cooker = Cooker::open(fixture.config()).expect("reopen");
        let before = mesh_product(&fixture.manifest());
        demo::write_grid_gltf(&fixture.source().join("meshes"), "rock", 12, 0.1).expect("edit");
        let edited = cooker.cook_all().expect("source cook");
        assert!(edited.published.is_some());
        assert_ne!(mesh_product(&fixture.manifest()), before);
        assert_held(&fixture, &expected, "a reopened cooker's source cook");
        assert_eq!(nav_tile_count(&fixture.manifest()), expected.len());
    }
    let before = mesh_product(&fixture.manifest());
    let generation = fixture.manifest().generation();
    demo::write_grid_gltf(&fixture.source().join("meshes"), "rock", 6, 0.3).expect("edit");
    let mut cooker = Cooker::open(fixture.config()).expect("reopen for the watch");
    let stop = AtomicBool::new(false);
    let mut published = None;
    watch(&mut cooker, &fixture.source(), &stop, |event| {
        if let Ok(report) = &event.report {
            published = published.or(report.published);
        }
        stop.store(true, Ordering::SeqCst);
    })
    .expect("watch");
    let head = published.expect("the watch's first cook publishes the edit");
    assert!(head.generation > generation);
    assert_ne!(mesh_product(&fixture.manifest()), before);
    assert_held(&fixture, &expected, "the cook a watch runs when it starts");
}
