//! Crop the valley's heightfield, bank boulders and solved river depth round
//! the navigation selection's walk into the test data the selection's tests
//! read, `tests/fixtures/navigation/`.
//!
//! Run against a full forest binding (see `docs/provenance/NAVIGATION.md`):
//! `cargo run --release --locked -p v1-game --example nav_valley_fixture -- <binding> <out>`

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "lattice indices and metres of a bounded valley crop"
)]
#![expect(
    clippy::print_stdout,
    reason = "a command-line tool reports what it wrote"
)]

use std::path::PathBuf;

/// The crop, in whole metres on the valley's 2 m lattice: x and z from and to.
const CROP: [i32; 4] = [-48, 64, -40, 48];

fn word(bytes: &[u8], index: usize) -> [u8; 4] {
    let at = index * 4;
    bytes[at..at + 4].try_into().expect("a whole word")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().ok_or("binding folder")?);
    let out = PathBuf::from(args.next().ok_or("output folder")?);
    let manifest = std::fs::read_to_string(folder.join("valley.json"))?;
    let ground = std::fs::read(folder.join("ground.bin"))?;
    let surface = std::fs::read(folder.join("surface.bin")).ok();
    let river = std::fs::read(folder.join("river.bin")).ok();
    let valley = v1_game::ForestValley::open_with_extras(
        &manifest,
        &ground,
        surface.as_deref(),
        river.as_deref(),
    )?;

    // The heightfield packet: version, width, depth, cell size, origin, heights.
    let width = i32::from_le_bytes(word(&ground, 1));
    let cell = f32::from_le_bytes(word(&ground, 3));
    let origin = [
        f32::from_le_bytes(word(&ground, 4)),
        f32::from_le_bytes(word(&ground, 6)),
    ];
    let column = |x: i32| ((x as f32 - origin[0]) / cell).round() as i32;
    let row = |z: i32| ((z as f32 - origin[1]) / cell).round() as i32;
    let (x0, x1, z0, z1) = (column(CROP[0]), column(CROP[1]), row(CROP[2]), row(CROP[3]));
    let mut packet = Vec::new();
    packet.extend_from_slice(&word(&ground, 0));
    packet.extend_from_slice(&(x1 - x0 + 1).to_le_bytes());
    packet.extend_from_slice(&(z1 - z0 + 1).to_le_bytes());
    packet.extend_from_slice(&cell.to_le_bytes());
    packet.extend_from_slice(&(CROP[0] as f32).to_le_bytes());
    packet.extend_from_slice(&word(&ground, 5));
    packet.extend_from_slice(&(CROP[2] as f32).to_le_bytes());
    for z in z0..=z1 {
        for x in x0..=x1 {
            packet.extend_from_slice(&word(&ground, 7 + (z * width + x) as usize));
        }
    }
    std::fs::create_dir_all(&out)?;
    std::fs::write(out.join("ground.bin"), packet)?;

    let depths = valley
        .river_depths()?
        .ok_or("the binding has no solved river")?;
    let [nx, _] = depths.size;
    let node = |value: i32, axis: usize| {
        ((f64::from(value) - depths.origin[axis]) / depths.spacing)
            .round()
            .max(0.0) as usize
    };
    let (ix0, ix1) = (node(CROP[0], 0), node(CROP[1], 0).min(depths.size[0] - 1));
    let (iz0, iz1) = (node(CROP[2], 1), node(CROP[3], 1).min(depths.size[1] - 1));
    let mut water = Vec::new();
    for field in [&depths.depth, &depths.level] {
        for iz in iz0..=iz1 {
            for ix in ix0..=ix1 {
                water.extend_from_slice(&field[iz * nx + ix].to_le_bytes());
            }
        }
    }
    std::fs::write(out.join("river.bin"), water)?;

    let boulders: Vec<_> = valley
        .bank_boulders()
        .iter()
        .map(|b| {
            serde_json::json!({
                "translation": b.translation,
                "yaw_degrees": b.yaw_degrees,
                "scale": b.scale,
            })
        })
        .collect();
    let record = serde_json::json!({
        "about": "The navigation selection's crop of the forest valley; see docs/provenance/NAVIGATION.md.",
        "crop_m": CROP,
        "boulders": boulders,
        "river": {
            "origin": [
                depths.origin[0] + ix0 as f64 * depths.spacing,
                depths.origin[1] + iz0 as f64 * depths.spacing,
            ],
            "spacing": depths.spacing,
            "size": [ix1 - ix0 + 1, iz1 - iz0 + 1],
        },
    });
    std::fs::write(
        out.join("valley.json"),
        serde_json::to_string_pretty(&record)? + "\n",
    )?;
    println!("wrote {}", out.display());
    Ok(())
}
