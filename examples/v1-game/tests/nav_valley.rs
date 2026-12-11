//! NAVIGATION WP2.10: the proving ground's navigation selection over the
//! valley. The valley's crop round the walk is test data made from a full
//! forest binding by the `nav_valley_fixture` example.

#![expect(
    clippy::cast_possible_truncation,
    reason = "binary32 fixture numbers and node counts of a small crop"
)]

use sha2::{Digest, Sha256};
use thrum_core::profile::Number;
use thrum_nav::{NavMesh, NavPath, PathOutcome, TileBuilder};
use thrum_sim3d::{Heightfield, Piece, PieceBuilder, Vector3};
use v1_game::navigation::{NavValley, SolidBox, walker};
use v1_game::{BankBoulder, ForestValley, RiverDepths};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/navigation");

struct Crop {
    ground: Vec<u8>,
    boulders: Vec<BankBoulder>,
    depths: RiverDepths,
}

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| f32::from_le_bytes(*w))
        .collect()
}

fn crop() -> Crop {
    let ground = std::fs::read(format!("{FIXTURE}/ground.bin")).expect("ground crop");
    let record: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{FIXTURE}/valley.json")).expect("valley record"),
    )
    .expect("valley record json");
    let triple = |value: &serde_json::Value| -> [f32; 3] {
        let at = |i: usize| value[i].as_f64().expect("number") as f32;
        [at(0), at(1), at(2)]
    };
    let boulders = record["boulders"]
        .as_array()
        .expect("boulders")
        .iter()
        .map(|b| BankBoulder {
            translation: triple(&b["translation"]),
            yaw_degrees: b["yaw_degrees"].as_f64().expect("yaw") as f32,
            scale: triple(&b["scale"]),
        })
        .collect();
    let river = &record["river"];
    let size = [
        river["size"][0].as_u64().expect("nx") as usize,
        river["size"][1].as_u64().expect("nz") as usize,
    ];
    let water = floats(&std::fs::read(format!("{FIXTURE}/river.bin")).expect("river crop"));
    let count = size[0] * size[1];
    assert_eq!(water.len(), 2 * count, "depth then level for each node");
    let depths = RiverDepths {
        origin: [
            river["origin"][0].as_f64().expect("x"),
            river["origin"][1].as_f64().expect("z"),
        ],
        spacing: river["spacing"].as_f64().expect("spacing"),
        size,
        depth: water[..count].to_vec(),
        level: water[count..].to_vec(),
    };
    Crop {
        ground,
        boulders,
        depths,
    }
}

fn ground_piece(bytes: &[u8]) -> Piece {
    PieceBuilder::default()
        .heightfield(0, Heightfield::decode(bytes).expect("heightfield crop"))
        .expect("heightfield piece")
}

fn selection() -> (NavValley, RiverDepths) {
    let crop = crop();
    let valley = NavValley::assemble(
        &ground_piece(&crop.ground),
        &crop.boulders,
        Some(&crop.depths),
        &walker(),
    )
    .expect("navigation selection");
    (valley, crop.depths)
}

fn build(valley: &NavValley, gate_closed: bool) -> NavMesh {
    NavMesh::build_whole(
        valley.level(gate_closed),
        walker(),
        &mut TileBuilder::default(),
    )
}

fn polygons(mesh: &NavMesh) -> Vec<Vec<Vector3>> {
    let coords: Vec<[i32; 2]> = mesh.tiles().map(|t| t.coord).collect();
    let low = [
        coords.iter().map(|c| c[0]).min().expect("tiles"),
        coords.iter().map(|c| c[1]).min().expect("tiles"),
    ];
    let high = [
        coords.iter().map(|c| c[0]).max().expect("tiles"),
        coords.iter().map(|c| c[1]).max().expect("tiles"),
    ];
    mesh.overlay(low, high, None)
        .polygons
        .into_iter()
        .map(|p| p.corners)
        .collect()
}

/// Whether a convex polygon, seen from above, holds the point.
fn covers(corners: &[Vector3], x: Number, z: Number) -> bool {
    let mut sign = 0;
    for (i, a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        let cross = (b.x - a.x) * (z - a.z) - (b.z - a.z) * (x - a.x);
        let side = if cross > Number::ZERO {
            1
        } else if cross < Number::ZERO {
            -1
        } else {
            0
        };
        if side != 0 {
            if sign != 0 && side != sign {
                return false;
            }
            sign = side;
        }
    }
    true
}

fn covered(polygons: &[Vec<Vector3>], x: Number, z: Number) -> bool {
    polygons.iter().any(|p| covers(p, x, z))
}

/// Points across the log's footprint: along its length and across its width.
fn under(gate: &SolidBox) -> Vec<(Number, Number)> {
    let n = Number::from_i32;
    let mut out = Vec::new();
    for along in -8..=8 {
        for across in -1..=1 {
            let a = n(along) / n(8);
            let c = n(across) / n(2);
            let p = gate.center + gate.half_edges[0] * a + gate.half_edges[2] * c;
            out.push((p.x, p.z));
        }
    }
    out
}

fn crosses_gate(path: &NavPath, gate: &SolidBox) -> bool {
    let n = Number::from_i32;
    let (min, max) = gate.bounds();
    path.corners.windows(2).any(|pair| {
        (0..=64).any(|k| {
            let t = n(k) / n(64);
            let p = pair[0] + (pair[1] - pair[0]) * t;
            let local = p - gate.center;
            let inside = |edge: Vector3| {
                let length2 = edge.x * edge.x + edge.z * edge.z;
                (local.x * edge.x + local.z * edge.z).abs() <= length2
            };
            p.x >= min.x
                && p.x <= max.x
                && p.z >= min.z
                && p.z <= max.z
                && inside(gate.half_edges[0])
                && inside(gate.half_edges[2])
        })
    })
}

#[test]
fn the_selection_holds_twelve_boulders_fifty_posts_a_gate_and_deep_river() {
    let (valley, _) = selection();
    assert_eq!(
        valley.boulders().len(),
        12,
        "the valley's twelve bank boulders"
    );
    assert!(valley.posts().len() >= 50, "{} posts", valley.posts().len());
    assert!(
        valley.closed_to_walkers().len() > 12,
        "deep river and boulder tops closed to walkers"
    );
    assert_eq!(
        valley.fixed(false).pieces().len(),
        1 + 12 + valley.posts().len()
    );
    // The log lies clear of every boulder and post.
    let (low, high) = valley.gate().bounds();
    for solid in valley.boulders().iter().chain(valley.posts()) {
        let (min, max) = solid.bounds();
        assert!(
            max.x < low.x || min.x > high.x || max.z < low.z || min.z > high.z,
            "the log touches {:?}",
            solid.center
        );
    }
    assert_eq!(
        valley.fixed(true).pieces().len(),
        2 + 12 + valley.posts().len()
    );
}

#[test]
fn no_polygon_covers_a_boulder_a_post_or_deep_river() {
    let (valley, depths) = selection();
    let step = walker().step_height;
    for gate_closed in [false, true] {
        let mesh = build(&valley, gate_closed);
        let polygons = polygons(&mesh);
        assert!(polygons.len() > 100, "{} polygons", polygons.len());
        for (i, boulder) in valley.boulders().iter().enumerate() {
            assert!(
                !covered(&polygons, boulder.center.x, boulder.center.z),
                "boulder {i} at {:?}",
                boulder.center
            );
        }
        for (i, post) in valley.posts().iter().enumerate() {
            assert!(
                !covered(&polygons, post.center.x, post.center.z),
                "post {i} at {:?}",
                post.center
            );
        }
        let [nx, nz] = depths.size;
        let mut deep = 0;
        for iz in 0..nz {
            for ix in 0..nx {
                if Number::literal(depths.depth[iz * nx + ix]) <= step {
                    continue;
                }
                deep += 1;
                let x = Number::literal((depths.origin[0] + ix as f64 * depths.spacing) as f32);
                let z = Number::literal((depths.origin[1] + iz as f64 * depths.spacing) as f32);
                assert!(!covered(&polygons, x, z), "deep river at ({x:?}, {z:?})");
            }
        }
        assert!(deep > 500, "{deep} deep river nodes in the crop");
    }
}

#[test]
fn a_walker_finds_its_way_from_the_ridge_to_the_riverbank_and_round_the_closed_gate() {
    let (valley, _) = selection();
    let gate = valley.gate();
    let mut mesh = build(&valley, false);
    let open = mesh
        .long_path(valley.ridge(), valley.riverbank(), 200_000)
        .expect("ridge and riverbank on the mesh");
    assert_eq!(open.outcome, PathOutcome::Complete, "{:?}", open.corners);
    assert!(
        crosses_gate(&open, &gate),
        "the open way passes where the log falls: {:?}",
        open.corners
    );

    // The gate closes: the level changes under the log and its tiles rebuild.
    let (min, max) = gate.bounds();
    let changed = mesh.level_changed(min, max);
    assert!(!changed.is_empty(), "the log's tiles are rebuilt");
    mesh.build_pending(valley.level(true), &mut TileBuilder::default());
    let closed = mesh
        .long_path(valley.ridge(), valley.riverbank(), 200_000)
        .expect("ridge and riverbank on the mesh");
    assert_eq!(
        closed.outcome,
        PathOutcome::Complete,
        "{:?}",
        closed.corners
    );
    assert!(
        !crosses_gate(&closed, &gate),
        "the closed way goes round the log: {:?}",
        closed.corners
    );
    let polygons = polygons(&mesh);
    for (x, z) in under(&gate) {
        assert!(
            !covered(&polygons, x, z),
            "a polygon under the log at ({x:?}, {z:?})"
        );
    }
    for pair in closed.corners.windows(2) {
        assert!(
            mesh.straight_walk(pair[0], pair[1]),
            "{:?} to {:?}",
            pair[0],
            pair[1]
        );
    }

    // The same mesh as a whole build of the closed level.
    let whole = build(&valley, true);
    for tile in whole.tiles() {
        assert_eq!(
            mesh.tile(tile.coord).map(thrum_nav::NavTile::to_bytes),
            Some(tile.to_bytes()),
            "tile {:?}",
            tile.coord
        );
    }
}

fn collision_digest(valley: &ForestValley) -> String {
    let level = valley.collision();
    let mut hash = Sha256::new();
    hash.update((level.pieces().len() as u64).to_le_bytes());
    for piece in level.pieces() {
        let (min, max) = piece.world_bounds();
        for v in [min, max] {
            for c in [v.x, v.y, v.z] {
                hash.update(c.to_bits().to_le_bytes());
            }
        }
    }
    for x in (-48..=64).step_by(4) {
        for z in (-40..=48).step_by(4) {
            let h = valley.ground_height(x as f32, z as f32).expect("height");
            hash.update(h.map_or(u32::MAX, f32::to_bits).to_le_bytes());
        }
    }
    format!("{:x}", hash.finalize())
}

fn open_valley(ground: &[u8]) -> ForestValley {
    let manifest = serde_json::json!({
        "schema": 1,
        "ground_sha256": format!("{:x}", Sha256::digest(ground)),
        "cooked_root": "0".repeat(64),
        "cooked_epoch": 1,
        "cooked_generation": 1,
        "landmarks": {},
        "tiles": [{
            "texture": "stone-00-00",
            "min": [-48.0, 0.0, -40.0],
            "max": [64.0, 60.0, 48.0],
            "lods": [{"mesh": "ground-00-00-1", "error_m": 0.0}]
        }],
        "routes": {
            "open-bank": [{"position_m": [0.0, 20.0, 0.0], "target_m": [1.0, 10.0, 1.0]}]
        }
    })
    .to_string();
    ForestValley::open(&manifest, ground).expect("cropped valley")
}

#[test]
fn the_valley_collision_is_the_same_with_the_selection_on_and_off() {
    let crop = crop();
    let off = open_valley(&crop.ground);
    let before = collision_digest(&off);

    let on = open_valley(&crop.ground);
    let valley = NavValley::assemble(
        on.ground_piece(),
        &crop.boulders,
        Some(&crop.depths),
        &walker(),
    )
    .expect("navigation selection");
    assert!(valley.fixed(true).pieces().len() > on.collision().pieces().len());
    assert_eq!(on.collision().pieces().len(), 1);
    assert_eq!(collision_digest(&on), before);
    assert_eq!(collision_digest(&off), before);
}

#[test]
fn the_reference_walker_walks_from_the_ridge_to_the_riverbank_round_the_gate_that_closes() {
    use valley_walk_3d::{Ask, ValleyWalk, WalkLevels, WalkSettings};
    let (valley, _) = selection();
    let levels = WalkLevels {
        open: valley.level(false),
        closed: valley.level(true),
        gate: valley.gate().bounds(),
    };
    let agent = walker();
    let mut walk = ValleyWalk::new(
        agent,
        valley.ridge(),
        valley.riverbank(),
        WalkSettings::walking(&agent, 12_000),
    );
    let gate = valley.gate();
    let (mut closed_at, mut stale_after, mut waits) = (None, false, 0);
    let mut last = walk.foot();
    let mut travelled = Number::ZERO;
    for tick in 0..60 * 120 {
        let report = walk.tick(levels, |jobs, build| jobs.iter_mut().for_each(build));
        if report.gate_closed {
            closed_at = Some(tick);
        }
        stale_after |= closed_at.is_some() && report.asked == Some(Ask::Stale);
        waits += usize::from(report.waited);
        // The walker's body never enters the log.
        let foot = walk.foot();
        let local = foot - gate.center;
        let along = (local.x * gate.half_edges[0].x + local.z * gate.half_edges[0].z).abs()
            / gate.half_edges[0].length();
        let across = (local.x * gate.half_edges[2].x + local.z * gate.half_edges[2].z).abs()
            / gate.half_edges[2].length();
        assert!(
            along > gate.half_edges[0].length() + agent.radius / Number::from_i32(2)
                || across > gate.half_edges[2].length() + agent.radius / Number::from_i32(2)
                || closed_at.is_none(),
            "tick {tick}: the walker at {foot:?} is in the log"
        );
        let step = foot - last;
        travelled = travelled + (step.x * step.x + step.z * step.z).sqrt();
        last = foot;
        if report.arrived {
            break;
        }
    }
    assert!(
        walk.arrived(),
        "arrived at {:?} after {} ticks",
        walk.foot(),
        walk.ticks()
    );
    assert!(closed_at.is_some(), "the gate closed on the way");
    assert!(stale_after, "the held path went stale when the gate closed");
    let tiles = walk.mesh().state().usable();
    assert!(
        tiles < 80,
        "{tiles} tiles usable: the far valley stays unbuilt"
    );
    assert!(waits <= 5, "{waits} ticks waited for tiles");
    assert!(travelled < Number::from_i32(100), "travelled {travelled:?}");
}
