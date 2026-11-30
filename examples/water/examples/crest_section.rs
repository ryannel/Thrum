//! Locate inspectable crest sections in the actual field; not an appearance proof.
use std::{error::Error, io};
use thrum_sea_model::{LongWaves, Spectrum};

#[expect(
    clippy::print_stdout,
    reason = "this field diagnostic emits its source section"
)]
fn main() -> Result<(), Box<dyn Error>> {
    if std::env::args().any(|arg| arg == "--gale-receipt") {
        return compare_gale_receipt();
    }
    let spectrum = Spectrum::build(&water_scene::forcing())?;
    let q = water_scene::profile(&spectrum).waves.choppiness;
    let field = LongWaves::new(spectrum.long, q)?;
    let time = 599.0 / 60.0;
    let mut sections = Vec::new();
    for z in -40..=40 {
        for x in -40..=40 {
            let p = [f64::from(x) * 4.0, f64::from(z) * 4.0];
            let centre = field.evaluate(p, time)?;
            if centre.height < 0.2 {
                continue;
            }
            let left = field.evaluate([p[0] - 0.5, p[1]], time)?.height;
            let right = field.evaluate([p[0] + 0.5, p[1]], time)?.height;
            let curvature = -(left - 2.0 * centre.height + right) / 0.25;
            sections.push((curvature, p, centre.height));
        }
    }
    sections.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("source display time={time}; q={q}");
    for (curvature, p, h) in sections.into_iter().take(8) {
        println!("point={p:?} height={h:.5} crest curvature={curvature:.5}");
        for dx in (-12..=12).step_by(2) {
            let at = [p[0] + f64::from(dx), p[1]];
            let s = field.evaluate(at, time)?;
            println!("  x={:.3} h={:.6} slope={:.6}", at[0], s.height, s.slope[0]);
        }
    }
    Ok(())
}

#[expect(
    clippy::print_stdout,
    reason = "the diagnostic emits its comparison and source identity"
)]
fn compare_gale_receipt() -> Result<(), Box<dyn Error>> {
    let receipt: serde_json::Value = serde_json::from_reader(io::stdin().lock())?;
    let shot = receipt["images"]
        .as_array()
        .ok_or("receipt has no images")?
        .iter()
        .find(|shot| shot["crest_section"].is_object())
        .ok_or("receipt has no depth-derived section")?;
    let section = &shot["crest_section"];
    let time = section["presentation_seconds"]
        .as_f64()
        .ok_or("missing presentation time")?;
    let camera: [f64; 3] = serde_json::from_value(shot["camera"].clone())?;
    let points: Vec<[f64; 3]> = serde_json::from_value(section["points_xyz_m"].clone())?;
    let forcing = water_scene::island::Wind::Gale.forcing();
    let spectrum = Spectrum::build(&forcing)?;
    let chop = water_scene::profile(&spectrum).waves.choppiness;
    let long = LongWaves::new(spectrum.long, chop)?;
    let mut comparison = Vec::with_capacity(points.len());
    for [x, drawn, z] in points {
        let point = [x, z];
        let closest = (x - camera[0].floor())
            .abs()
            .max((z - camera[2].floor()).abs());
        let spacing = 0.25 * (closest / 8.0).max(1.0).log2().ceil().exp2();
        let mut rest = point;
        for _ in 0..64 {
            let displacement = long.forward(rest, time)?.displacement;
            let next = [x - displacement[0], z - displacement[2]];
            let error = (rest[0] - next[0]).abs().max((rest[1] - next[1]).abs());
            rest = next;
            if error < 1e-10 {
                break;
            }
        }
        let long = long.forward(rest, time)?;
        let wind_heights: [f64; 3] = std::array::from_fn(|band| {
            let cascade = &spectrum.cascades[band];
            let fade = ((spacing / cascade.length() * 128.0 - 1.0) / 3.0).clamp(0.0, 1.0);
            if fade >= 1.0 {
                return 0.0;
            }
            (1.0 - fade * fade * (3.0 - 2.0 * fade)) * cascade.direct(rest, time).displacement[1]
        });
        comparison.push(serde_json::json!({
            "drawn_xyz_m": [x, drawn, z],
            "approximate_ring_spacing_m": spacing,
            "sample_rest_xz_m": rest,
            "long_height_m": long.displacement[1],
            "long_jacobian": long.jacobian,
            "wind_heights_m": wind_heights,
            "combined_height_m": long.displacement[1] + wind_heights.into_iter().sum::<f64>()
        }));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
        "source_commit": receipt["commit"],
        "shot": shot["name"],
        "camera_xyz_m": camera,
            "presentation_seconds": time,
            "scope": "Continuous analytic comparison. The rest label inverts long waves, with cascade heights sampled at that label. Ring spacing follows the nominal rest grids. GPU cache filtering, short-wave horizontal displacement and displaced triangle interpolation can change the drawn height.",
            "samples": comparison
        }))?
    );
    Ok(())
}
