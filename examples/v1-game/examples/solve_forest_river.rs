//! Solve the steady mountain river on the pinned fine valley triangles and write `river.bin`.
use std::{error::Error, fmt::Write as _, fs, path::Path};

use serde_json::json;
use sha2::{Digest, Sha256};
use thrum_core::profile::Number;
use thrum_river_model::{Declaration, Grid, Manning, Profile, Receiver, Spring};
use thrum_sim3d::{FixedLevel, Heightfield, PieceBuilder};
use thrum_water_model::{Bed, Body, BodyKind, Gauge, Map, RiverFile, Stage};

const BED_ORIGIN: [f64; 2] = [-48.0, -112.0];
const BED_SPACING: f64 = 1.0;
const BED_SIZE: [usize; 2] = [65, 173]; // x in [-48, 16], z in [-112, 60]
const SPRING_POINT: [f64; 2] = [-12.0, -38.0];
const RECEIVER_NAME: &str = "Valley outlet";
const RECEIVER_SEED: [f64; 2] = [-33.5, 42.0];
const RECEIVER_EXTENT: [[f64; 2]; 2] = [[-48.0, 38.0], [16.0, 50.0]];
const RECEIVER_LEVEL: f64 = 6.96;
const RIVER_WIND_GAINS: [f64; 4] = [0.0, 0.0, 0.25, 0.65];

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn manning_grid() -> Manning {
    // Fast cobble-boulder roughness in the shallow riffle (z in -48..-22 m)
    // yields lively whitewater energy loss in the shallows, then tapers gently
    // through the transition (-24..-16 m) so flow decelerates subcritically into
    // the deep reflective pool without a hydraulic jump.
    let mut values = Vec::with_capacity(BED_SIZE[0] * BED_SIZE[1]);
    for iz in 0..BED_SIZE[1] {
        let z = BED_ORIGIN[1] + iz as f64 * BED_SPACING;
        let riffle = smoothstep(-52.0, -40.0, z) * (1.0 - smoothstep(-24.0, -16.0, z));
        let n = 0.028 + 0.072 * riffle;
        for _ix in 0..BED_SIZE[0] {
            values.push(n);
        }
    }
    Manning::Grid(values)
}

fn sample_bed_heights(level: &FixedLevel) -> Result<Vec<f64>, Box<dyn Error>> {
    let mut heights = Vec::with_capacity(BED_SIZE[0] * BED_SIZE[1]);
    for iz in 0..BED_SIZE[1] {
        let z = BED_ORIGIN[1] + iz as f64 * BED_SPACING;
        for ix in 0..BED_SIZE[0] {
            let x = BED_ORIGIN[0] + ix as f64 * BED_SPACING;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "aligned 1.0 m grid coordinates are exact in f32"
            )]
            let h = level
                .ground_height(Number::literal(x as f32), Number::literal(z as f32), 1)?
                .ok_or_else(|| format!("bed lattice point ({x}, {z}) outside valley"))?;
            heights.push(f64::from(f32::from_bits(h.to_bits())));
        }
    }
    Ok(heights)
}

fn hex_key(key: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for byte in key {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[expect(clippy::print_stdout, reason = "offline river preparation summary")]
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [folder] = args.as_slice() else {
        return Err("usage: solve_forest_river VALLEY_DIRECTORY".into());
    };
    let folder = Path::new(folder);
    let ground_bytes = fs::read(folder.join("ground.bin"))?;
    let field = Heightfield::decode(&ground_bytes)?;
    let piece = PieceBuilder::default().heightfield(0, field)?;
    let level = FixedLevel::assemble(&[piece]);

    let heights = sample_bed_heights(&level)?;
    let grid = Grid::new(BED_ORIGIN, BED_SPACING, BED_SIZE, heights.clone())?;
    let declaration = Declaration {
        name: "Forest bend".into(),
        springs: vec![Spring {
            name: "Upper spring".into(),
            point: SPRING_POINT,
            discharge: 3.5,
            radius: 3.0,
        }],
        sources: vec![],
        receivers: vec![Receiver {
            name: RECEIVER_NAME.into(),
            seed: RECEIVER_SEED,
            extent: RECEIVER_EXTENT,
            level: RECEIVER_LEVEL,
        }],
        manning: manning_grid(),
    };
    let profile = Profile {
        threads: 4,
        join_length: 4.0,
        margin_cells: 2,
        level_rate: 1e-4,
        imbalance: 0.02,
        step_budget: 80_000,
        ..Profile::default()
    };
    let flows = vec![vec![2.2], vec![2.8]];
    let key = thrum_river_model::key_for_samples(&grid, &declaration, &profile, &flows);
    let key_hex = hex_key(&key);
    let river_path = folder.join("river.bin");
    let bytes = if let Some(existing) = fs::read(&river_path)
        .ok()
        .filter(|b| RiverFile::read(b, &key).is_ok())
    {
        println!(
            "reusing existing river.bin ({} bytes, key {key_hex})",
            existing.len()
        );
        existing
    } else {
        let samples = thrum_river_model::solve_samples(&grid, &declaration, &profile, &flows)?;
        for (gauge, solution) in samples.gauges.iter().zip(&samples.solutions) {
            let r = &solution.report;
            println!(
                "solved sample gauge={gauge:.4} steps={} seconds={:.2} level_rate={:.6} imbalance={:.5}",
                r.steps, r.seconds, r.level_rate, r.imbalance
            );
        }
        let file = samples.file(key)?;
        let bytes = thrum_river_model::write(&file);
        fs::write(&river_path, &bytes)?;
        bytes
    };
    let sha256 = format!("{:x}", Sha256::digest(&bytes));

    let bed = Bed::new(BED_ORIGIN, BED_SPACING, BED_SIZE, heights).map_err(|e| format!("{e:?}"))?;
    let read_back = RiverFile::read(&bytes, &key).map_err(|e| format!("{e:?}"))?;
    let mut bodies = vec![Body {
        name: RECEIVER_NAME.into(),
        kind: BodyKind::Basin {
            seed: RECEIVER_SEED,
        },
        level: RECEIVER_LEVEL,
        stage: Stage {
            min: 0.0,
            max: 0.0,
            value: 0.0,
        },
        fetch: 40.0,
        gains: RIVER_WIND_GAINS,
    }];
    let mut reach_ids = Vec::new();
    for reach in &read_back.reaches {
        let chart = reach
            .chart(&bed, |name| (name == RECEIVER_NAME).then_some(0))
            .map_err(|e| format!("{e:?}"))?;
        reach_ids.push(bodies.len());
        bodies.push(Body {
            name: reach.name.clone(),
            kind: BodyKind::Chart(chart),
            level: 0.0,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 40.0,
            gains: RIVER_WIND_GAINS,
        });
    }
    let mut map = Map::prepare(
        bed.clone(),
        bodies,
        thrum_water_model::Profile {
            margin_height: 0.25,
            swash_ratio: 0.0,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    let [low, high] = read_back.gauge_range();
    let river = read_back
        .river(
            &bed,
            "Forest bend",
            &reach_ids,
            Gauge::Stage(Stage {
                min: low,
                max: high,
                value: high,
            }),
        )
        .map_err(|e| format!("{e:?}"))?;
    map.add_river(river).map_err(|e| format!("{e:?}"))?;

    for (label, pt) in [
        ("upper riffle (-12.5, -34)", [-12.5, -34.0]),
        ("mid riffle (-14.5, -28)", [-14.5, -28.0]),
        ("lower riffle (-16.5, -22)", [-16.5, -22.0]),
        ("riffle tail (-18.0, -16)", [-18.0, -16.0]),
        ("transition (-19.5, -10)", [-19.5, -10.0]),
        ("upper pool (-21.5, -4)", [-21.5, -4.0]),
        ("pool centre (-23.5, 2)", [-23.5, 2.0]),
        ("lower pool (-25.5, 10)", [-25.5, 10.0]),
        ("pool sill (-28.0, 20)", [-28.0, 20.0]),
        ("east bank dry (-13.0, 2)", [-13.0, 2.0]),
    ] {
        if let Some(s) = map.sample(pt).filter(|s| s.depth > 0.0) {
            let speed = s.row.current[0].hypot(s.row.current[1]);
            let fr = speed / (9.81 * s.depth).sqrt();
            let (_gains, loss) = map.flow(s.body, pt);
            println!(
                "  {label}: WET level={:.3} depth={:.3} speed={:.3} m/s Fr={:.2} loss={:.1} W/m2",
                s.row.level, s.depth, speed, fr, loss
            );
        } else {
            println!("  {label}: DRY");
        }
    }

    let meta = json!({
        "file": "river.bin",
        "sha256": sha256,
        "key": key_hex,
        "bed_origin": BED_ORIGIN,
        "bed_spacing": BED_SPACING,
        "bed_size": BED_SIZE,
        "receiver_name": RECEIVER_NAME,
        "receiver_level": RECEIVER_LEVEL,
        "gauge_range": [low, high],
        "default_gauge": high,
        "transect": {
            "z": 2.0,
            "wet_x": -23.5,
            "dry_x": -13.0,
        },
    });
    fs::write(
        folder.join("river.json"),
        serde_json::to_string_pretty(&meta)? + "\n",
    )?;
    println!("wrote river.bin ({} bytes, key {key_hex})", bytes.len());
    Ok(())
}
