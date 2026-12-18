//! CPU contract guards for TERRAIN WP2: folded-bank bed alignment, solved river waterline,
//! CLOUDS mist inputs and refresh, out-of-valley bounds, and planting/drainage queries.

use sha2::{Digest, Sha256};
use thrum_core::profile::Number;
use thrum_river_model::{Declaration, Grid, Manning, Profile, Receiver, Spring};
use thrum_sim3d::{RayMode, Vector3};
use thrum_water_model::{Body, BodyKind, Chart, Gauge, Map, Stage};
use v1_game::{ForestValley, GroundClass};

fn pack_ground(nx: i32, nz: i32, step: f32, x0: f32, z0: f32, heights: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(28 + heights.len() * 4);
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&nx.to_le_bytes());
    out.extend_from_slice(&nz.to_le_bytes());
    out.extend_from_slice(&step.to_le_bytes());
    out.extend_from_slice(&x0.to_le_bytes());
    out.extend_from_slice(&0.0_f32.to_le_bytes());
    out.extend_from_slice(&z0.to_le_bytes());
    for &h in heights {
        out.extend_from_slice(&h.to_le_bytes());
    }
    out
}

fn pack_surface(
    nx: i32,
    nz: i32,
    step: f32,
    x0: f32,
    z0: f32,
    entries: &[(u8, u8, u16)],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(28 + entries.len() * 4);
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&nx.to_le_bytes());
    out.extend_from_slice(&nz.to_le_bytes());
    out.extend_from_slice(&step.to_le_bytes());
    out.extend_from_slice(&x0.to_le_bytes());
    out.extend_from_slice(&0.0_f32.to_le_bytes());
    out.extend_from_slice(&z0.to_le_bytes());
    for &(cls, weight, relief_tenths_mm) in entries {
        let word = u32::from(cls) | (u32::from(weight) << 8) | (u32::from(relief_tenths_mm) << 16);
        out.extend_from_slice(&word.to_le_bytes());
    }
    out
}

fn valley_manifest(ground: &[u8], surface: Option<&[u8]>, landmarks: &serde_json::Value) -> String {
    let mut doc = serde_json::json!({
        "schema": 1,
        "ground_sha256": format!("{:x}", Sha256::digest(ground)),
        "cooked_root": "0".repeat(64),
        "cooked_epoch": 1,
        "cooked_generation": 1,
        "landmarks": landmarks,
        "tiles": [{
            "texture": "stone-00-00",
            "min": [0.0, 0.0, 0.0],
            "max": [2.0, 1.0, 2.0],
            "lods": [{"mesh": "ground-00-00-1", "error_m": 0.0}]
        }],
        "routes": {
            "open-bank": [{"position_m": [0.5, 2.0, 0.5], "target_m": [1.0, 0.5, 1.0]}]
        }
    });
    if let Some(surface) = surface {
        doc["surface_sha256"] = serde_json::json!(format!("{:x}", Sha256::digest(surface)));
    }
    doc.to_string()
}

/// Design fixture: 2 m × 2 m cell `[0, 2] × [0, 2]` with only corner (1, 1) at 1.0 m,
/// surrounded by a dry rim so WATERS can hold a bounded chart across the folded cell.
/// Fine triangle (00–11 diagonal) puts centre (1.0, 1.0) at 0.50 m, dry at chart 0.375 m.
/// Cross-section at z = 1.50 m: x = 0.50 wet (0.25 m), x = 0.75 waterline (0.375 m), x = 1.00 dry (0.50 m).
#[test]
fn folded_bank_cell_preserves_dry_centre_and_cross_section() {
    // 4×4 vertices at 2 m spacing covering [-2, 4] × [-2, 4].
    // Interior cell [0, 2] × [0, 2] has corners (0,0)=0, (2,0)=0, (0,2)=0, (2,2)=1;
    // outer ring at x=-2,4 or z=-2,4 sits at 2.0 m to bound the chart cleanly.
    let mut heights = Vec::with_capacity(16);
    for iz in 0..4 {
        let z = -2.0 + iz as f32 * 2.0;
        for ix in 0..4 {
            let x = -2.0 + ix as f32 * 2.0;
            let h = if x < 0.0 || x > 2.0 || z < 0.0 || z > 2.0 {
                2.0
            } else if (x - 2.0).abs() < 1e-6 && (z - 2.0).abs() < 1e-6 {
                1.0
            } else {
                0.0
            };
            heights.push(h);
        }
    }
    let ground = pack_ground(4, 4, 2.0, -2.0, -2.0, &heights);
    let manifest = valley_manifest(&ground, None, &serde_json::json!({}));
    let valley = ForestValley::open(&manifest, &ground).expect("folded cell valley");

    // 1. Fine triangle and SIM-3D ray contact agree at centre (1.0, 1.0) = 0.50 m.
    let centre_h = valley
        .ground_height(1.0, 1.0)
        .expect("query")
        .expect("inside");
    assert!(
        (centre_h - 0.50).abs() <= 1e-5,
        "fine centre height {centre_h}"
    );
    let mut hits = Vec::new();
    valley
        .collision()
        .ray(
            Vector3::new(
                Number::literal(1.0),
                Number::from_i32(10),
                Number::literal(1.0),
            ),
            Vector3::new(Number::ZERO, Number::from_i32(-20), Number::ZERO),
            1,
            RayMode::First,
            &mut hits,
        )
        .expect("ray");
    let ray_y = f32::from_bits(hits[0].hit.point.y.to_bits());
    assert!((ray_y - 0.50).abs() <= 1e-5, "SIM-3D ray contact {ray_y}");

    // Corner-only bed (2.0 m spacing) over [0, 2] × [0, 2] would misplace the centre at 0.25 m.
    let coarse_bed = valley
        .prepare_bed([0.0, 0.0], 2.0, [2, 2])
        .expect("coarse bed");
    assert!((coarse_bed.height([1.0, 1.0]).expect("coarse") - 0.25).abs() <= 1e-9);

    // 2. Aligned 0.25 m bed sampled from the fine triangles over [-1.0, 3.0] × [-1.0, 3.0]
    // preserves the 0.50 m centre and the z = 1.50 m cross-section.
    let fine_bed = valley
        .prepare_bed([-1.0, -1.0], 0.25, [17, 17])
        .expect("0.25 m bed");
    assert!((fine_bed.height([1.0, 1.0]).expect("centre") - 0.50).abs() <= 1e-9);
    assert!((fine_bed.height([0.50, 1.50]).expect("x=0.50") - 0.25).abs() <= 1e-9);
    assert!((fine_bed.height([0.75, 1.50]).expect("x=0.75") - 0.375).abs() <= 1e-9);
    assert!((fine_bed.height([1.00, 1.50]).expect("x=1.00") - 0.50).abs() <= 1e-9);

    // 3. Local chart at 0.375 m inside the interior footprint: centre is dry;
    // cross-section z = 1.50 gives wet, zero-depth, dry.
    let [nx, nz] = [17_usize, 17_usize];
    let n = nx * nz;
    let mut footprint = vec![false; n];
    for iz in 1..nz - 1 {
        for ix in 1..nx - 1 {
            footprint[iz * nx + ix] = true;
        }
    }
    let chart = Chart {
        levels: vec![0.375; n],
        currents: vec![[0.0, 0.0]; n],
        footprint,
        ends: vec![],
    };
    let map = Map::prepare(
        fine_bed,
        vec![Body {
            name: "folded-bank".into(),
            kind: BodyKind::Chart(chart),
            level: 0.0,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 10.0,
            gains: [0.0; 4],
        }],
        thrum_water_model::Profile {
            margin_height: 0.0,
            swash_ratio: 0.0,
        },
    )
    .expect("water map");

    // Physical water exists only where depth > 0.0; a chart's dry bank-margin row may
    // return a sample with depth <= 0.0 (or None outside support).
    let physical_water = |pt: [f64; 2]| map.sample(pt).filter(|s| s.depth > 0.0);
    assert!(
        physical_water([1.0, 1.0]).is_none(),
        "centre must be dry at 0.375 m"
    );
    if let Some(s) = map.sample([1.0, 1.0]) {
        assert!(
            (s.depth - (-0.125)).abs() <= 1e-9,
            "centre depth {}",
            s.depth
        );
    }
    let wet = physical_water([0.50, 1.50]).expect("x=0.50 must be wet");
    assert!((wet.depth - 0.125).abs() <= 1e-9, "wet depth {}", wet.depth);
    assert!(
        physical_water([0.75, 1.50]).is_none(),
        "x=0.75 is zero-depth waterline (not wet)"
    );
    if let Some(s) = map.sample([0.75, 1.50]) {
        assert!(s.depth.abs() <= 1e-9, "waterline depth {}", s.depth);
    }
    assert!(physical_water([1.00, 1.50]).is_none(), "x=1.00 must be dry");

    // 4. CLOUDS mist grid receives river level only on wet nodes, absent water on zero-depth and dry.
    let mist = valley
        .prepare_mist_surface(&map, [0.0, 0.0], [9, 9], 0.25, 1.0)
        .expect("mist surface");
    let [wet_h, _, wet_shore] = mist.sample([0.50, 1.50]);
    let [line_h, _, line_shore] = mist.sample([0.75, 1.50]);
    let [dry_h, _, dry_shore] = mist.sample([1.00, 1.50]);
    assert!((wet_h - 0.375).abs() <= 1e-9, "wet mist height {wet_h}");
    assert!(
        wet_shore > 0.0,
        "wet node must have positive shore distance"
    );
    assert!(
        (line_h - 0.375).abs() <= 1e-9,
        "waterline ground height {line_h}"
    );
    assert!(
        line_shore <= 0.0,
        "zero-depth waterline must receive absent water"
    );
    assert!((dry_h - 0.50).abs() <= 1e-9, "dry mist height {dry_h}");
    assert!(
        dry_shore < 0.0,
        "dry node must have negative shore distance"
    );
}

fn build_test_bend_valley() -> ForestValley {
    // 13×21 fine 2 m valley: x in [0, 24], z in [0, 40]. Channel centred at x = 8.0.
    let (nx, nz, step) = (13_usize, 21_usize, 2.0_f32);
    let mut heights = Vec::with_capacity(nx * nz);
    let mut surface_entries = Vec::with_capacity(nx * nz);
    for iz in 0..nz {
        let z = iz as f32 * step;
        for ix in 0..nx {
            let x = ix as f32 * step;
            let d = (x - 8.0).abs();
            // Smooth downhill channel with planar banks across the waterline,
            // ending in a bounded downstream basin before z = 40.
            let bed = 4.0 - 0.06 * z;
            let bank = if d <= 2.0 { 0.0 } else { (d - 2.0) * 0.28 };
            let head = if z < 4.0 { (4.0 - z) * 0.15 } else { 0.0 };
            let tail_rim = if z > 36.0 { (z - 36.0) * 1.5 } else { 0.0 };
            heights.push(bed + bank + head + tail_rim);
            if d < 5.5 {
                // Stony river margin: Rock class (3), planting weight 0, relief 2.4 mm.
                surface_entries.push((3_u8, 0_u8, 24_u16));
            } else {
                // Soil slope: Earth class (0), planting weight 1.0 (255), relief 0.8 mm.
                surface_entries.push((0_u8, 255_u8, 8_u16));
            }
        }
    }
    let ground = pack_ground(13, 21, step, 0.0, 0.0, &heights);
    let surface = pack_surface(13, 21, step, 0.0, 0.0, &surface_entries);
    let manifest = valley_manifest(
        &ground,
        Some(&surface),
        &serde_json::json!({
            "soil_slope": [18.0, 20.0],
            "stony_margin": [12.0, 20.0]
        }),
    );
    ForestValley::open_with_extras(&manifest, &ground, Some(&surface), None).expect("bend valley")
}

/// Small solved mountain-bend fixture: checks waterline against the fine bank, CLOUDS mist
/// inputs on wet vs dry transect nodes, mist refresh on river gauge change, and out-of-valley
/// bounds (collision/river absent while mist extends its edge).
#[test]
fn dressed_bend_transect_mist_refresh_and_bounds() {
    let valley = build_test_bend_valley();

    // Solve steady river on an aligned 1.0 m bed lattice (x in [0, 24], z in [0, 40]).
    let bed = valley.prepare_bed([0.0, 0.0], 1.0, [25, 41]).expect("bed");
    let grid = Grid::new([0.0, 0.0], 1.0, [25, 41], bed.heights().to_vec()).expect("grid");
    let decl = Declaration {
        name: "test bend".into(),
        springs: vec![Spring {
            name: "spring".into(),
            point: [8.0, 6.0],
            discharge: 2.0,
            radius: 2.0,
        }],
        sources: vec![],
        receivers: vec![Receiver {
            name: "outlet".into(),
            seed: [8.0, 34.0],
            extent: [[0.0, 30.0], [24.0, 38.0]],
            level: 2.35,
        }],
        manning: Manning::Uniform(0.045),
    };
    let profile = Profile {
        threads: 1,
        join_length: 4.0,
        margin_cells: 1,
        level_rate: 5e-4,
        imbalance: 0.03,
        step_budget: 30_000,
        ..Profile::default()
    };
    let flows = vec![vec![0.8], vec![2.5]];
    let key = thrum_river_model::key_for_samples(&grid, &decl, &profile, &flows);
    let solved = thrum_river_model::solve_samples(&grid, &decl, &profile, &flows).expect("solve");
    let file = solved.file(key).expect("river file");

    let mut bodies = vec![Body {
        name: "outlet".into(),
        kind: BodyKind::Basin { seed: [8.0, 34.0] },
        level: 2.35,
        stage: Stage {
            min: 0.0,
            max: 0.0,
            value: 0.0,
        },
        fetch: 20.0,
        gains: [0.0; 4],
    }];
    let reach = &file.reaches[0];
    let chart = reach
        .chart(&bed, |name| (name == "outlet").then_some(0))
        .expect("chart");
    bodies.push(Body {
        name: reach.name.clone(),
        kind: BodyKind::Chart(chart),
        level: 0.0,
        stage: Stage {
            min: 0.0,
            max: 0.0,
            value: 0.0,
        },
        fetch: 20.0,
        gains: [0.0; 4],
    });
    let mut map = Map::prepare(
        bed.clone(),
        bodies,
        thrum_water_model::Profile {
            margin_height: 0.25,
            swash_ratio: 0.0,
        },
    )
    .expect("map");
    let [low, high] = file.gauge_range();
    let river = file
        .river(
            &bed,
            "test bend",
            &[1],
            Gauge::Stage(Stage {
                min: low,
                max: high,
                value: high,
            }),
        )
        .expect("river");
    map.add_river(river).expect("add river");

    // Transect across z = 20.0: wet node at channel centre (8.0, 20.0), dry node on bank (16.0, 20.0).
    let wet_pt = [8.0, 20.0];
    let dry_pt = [16.0, 20.0];
    let wet_water = map
        .sample(wet_pt)
        .filter(|s| s.depth > 0.0)
        .expect("channel centre must be wet");
    assert!(wet_water.depth > 0.05);
    assert!(
        map.sample(dry_pt).is_none_or(|s| s.depth <= 0.0),
        "upper bank must be dry"
    );

    let wet_ground = f64::from(valley.ground_height(8.0, 20.0).expect("h").expect("in"));
    let dry_ground = f64::from(valley.ground_height(16.0, 20.0).expect("h").expect("in"));
    let mist_high = valley
        .prepare_mist_surface(&map, [0.0, 0.0], [13, 21], 2.0, 4.0)
        .expect("mist high");
    let [mh_wet, _, sh_wet] = mist_high.sample(wet_pt);
    let [mh_dry, _, sh_dry] = mist_high.sample(dry_pt);
    assert!(
        (mh_wet - wet_water.row.level).abs() <= 1e-6 && mh_wet > wet_ground,
        "wet mist node receives solved river level"
    );
    assert!(sh_wet > 0.0, "wet mist node has positive shore distance");
    assert!(
        (mh_dry - dry_ground).abs() <= 1e-6,
        "dry mist node receives fine ground alone"
    );
    assert!(sh_dry < 0.0, "dry mist node has negative shore distance");

    // Refresh mist surface after lowering the bound river gauge.
    map.set_gauge(0, low).expect("lower gauge");
    let wet_low = map.sample(wet_pt).expect("still wet at low gauge");
    assert!(wet_low.row.level < wet_water.row.level);
    let mist_low = valley
        .prepare_mist_surface(&map, [0.0, 0.0], [13, 21], 2.0, 4.0)
        .expect("mist low");
    let [ml_wet, _, _] = mist_low.sample(wet_pt);
    assert!(
        (ml_wet - wet_low.row.level).abs() <= 1e-6 && ml_wet < mh_wet,
        "refreshed mist tracks updated river state"
    );

    // Beyond the valley boundary (x = 24.5 > 24.0): collision, ground class and river return None,
    // while CLOUDS mist extends its nearest edge value.
    assert!(valley.ground_height(24.5, 20.0).expect("outside").is_none());
    assert!(valley.ground_sample(24.5, 20.0).expect("outside").is_none());
    let mut hits = Vec::new();
    valley
        .collision()
        .ray(
            Vector3::new(
                Number::literal(24.5),
                Number::from_i32(20),
                Number::literal(20.0),
            ),
            Vector3::new(Number::ZERO, Number::from_i32(-40), Number::ZERO),
            1,
            RayMode::First,
            &mut hits,
        )
        .expect("ray outside");
    assert!(hits.is_empty(), "SIM-3D ray must miss outside valley");
    assert!(
        map.sample([24.5, 20.0]).is_none(),
        "river must give no support outside valley"
    );
    let edge = mist_low.sample([24.0, 20.0]);
    let outside = mist_low.sample([26.0, 20.0]);
    assert_eq!(
        edge, outside,
        "CLOUDS mist grid must extend its nearest edge value"
    );

    // WP2.4: planting mask and PUDDLES drainage inputs at soil_slope and stony_margin.
    let [sx, sz] = valley.landmark("soil_slope").expect("soil_slope landmark");
    let [mx, mz] = valley
        .landmark("stony_margin")
        .expect("stony_margin landmark");
    let slope_sample = valley.ground_sample(sx, sz).expect("q").expect("in");
    let margin_sample = valley.ground_sample(mx, mz).expect("q").expect("in");
    assert_eq!(slope_sample.class, GroundClass::Earth);
    assert!(
        slope_sample.planting_weight > 0.5,
        "soil slope must be plantable"
    );
    assert_eq!(margin_sample.class, GroundClass::Rock);
    assert_eq!(
        margin_sample.planting_weight, 0.0,
        "stony margin must be excluded"
    );

    let slope_drain = valley
        .drainage_patch([f64::from(sx) - 0.5, f64::from(sz) - 0.5], 0.5, [2, 2])
        .expect("slope drainage");
    let margin_drain = valley
        .drainage_patch([f64::from(mx) - 0.5, f64::from(mz) - 0.5], 0.5, [2, 2])
        .expect("margin drainage");
    assert_eq!(slope_drain.ground.heights().len(), 4);
    assert!(
        slope_drain
            .slopes
            .iter()
            .all(|&s| s.is_finite() && s >= 0.0)
    );
    assert!(slope_drain.relief_m.iter().all(|&r| r > 0.0));
    assert!(slope_drain.classes.iter().all(|&c| c == GroundClass::Earth));
    assert!(margin_drain.classes.iter().all(|&c| c == GroundClass::Rock));
    assert!(margin_drain.relief_m[0] > slope_drain.relief_m[0]);
}

/// TERRAIN WP5: the WP1 tile binding becomes ground pages with their grid neighbours, which the
/// cooked draw's ground selection accepts, while fine ground queries stay on the fine triangles.
#[test]
fn tiled_valley_prepares_ground_pages_with_neighbours() {
    let heights = vec![0.0_f32; 9];
    let ground = pack_ground(3, 3, 2.0, 0.0, 0.0, &heights);
    let mut doc: serde_json::Value =
        serde_json::from_str(&valley_manifest(&ground, None, &serde_json::json!({})))
            .expect("manifest");
    doc["tiles"] = (0..4)
        .map(|tile| {
            let (col, row) = (tile % 2, tile / 2);
            serde_json::json!({
                "patch": [col, row],
                "texture": format!("stone-{col:02}-{row:02}"),
                "min": [col as f32 * 2.0, 0.0, row as f32 * 2.0],
                "max": [col as f32 * 2.0 + 2.0, 1.0, row as f32 * 2.0 + 2.0],
                "lods": [
                    {"mesh": format!("ground-{col:02}-{row:02}-1"), "error_m": 0.0},
                    {"mesh": format!("ground-{col:02}-{row:02}-2"), "error_m": 0.5}
                ]
            })
        })
        .collect();
    let valley = ForestValley::open(&doc.to_string(), &ground).expect("tiled valley");
    valley
        .prepare(std::path::PathBuf::from("unused-store").into())
        .expect("ground pages and neighbours pass the cooked draw's layout check");
    assert_eq!(valley.ground_height(1.0, 1.0).expect("query"), Some(0.0));
}
