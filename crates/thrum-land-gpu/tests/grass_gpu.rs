//! Pictures of grass: how it comes and goes with distance, and its colour from near and from far.
use std::sync::Arc;

use thrum_land::{Heights, Land, Number, Soil};
use thrum_land_gpu::{GrassLook, MadeSoil, Pictures, Shown, SoilLook};
use thrum_render::synthetic::{FrameLighting, PhotometricEnvironment};

use crate::drawn_gpu::{Stage, soil};

/// Level ground half a kilometre across, all of it a meadow.
fn meadow() -> Shown {
    let n = Number::literal;
    let level = Heights::Rule(Box::new(|_, _| Number::ZERO));
    let land = Land::new(
        [512; 2],
        n(1.0),
        [n(-256.0); 2],
        level,
        vec![Soil::default()],
    );
    let grass = SoilLook {
        far_colour: [0.093, 0.117, 0.042],
        grass: Some(GrassLook {
            height: 0.4,
            thick: 1.0,
            dry: 0.2,
            leaf: [0.105, 0.150, 0.036],
            flowers: 0.0,
            petals: [0.0; 3],
        }),
        ..soil(Pictures::Made(MadeSoil::Grass), [1.0; 3])
    };
    Shown {
        land: Arc::new(land.expect("land")),
        soils: [grass].into(),
    }
}

/// The Sun so many degrees high and so many round from straight ahead, which is north.
fn sun(high: f64, round: f64) -> FrameLighting {
    let ((up, flat), (east, north)) = (high.to_radians().sin_cos(), round.to_radians().sin_cos());
    FrameLighting::Photometric(PhotometricEnvironment {
        toward_sun: [flat * east, up, -flat * north],
        sun_lux: 70_000.0,
        sun_colour: [1.0; 3],
        ambient_lux: [11_000.0, 13_000.0, 17_000.0],
        background_radiance: [2_000.0; 3],
    })
}

/// The mean of a picture's pixels, as light and not as a screen's codes.
fn mean(picture: &[u8]) -> [f32; 3] {
    let pixels = picture.as_chunks::<4>().0;
    let mut sum = [0.0_f32; 3];
    for pixel in pixels {
        for (sum, code) in sum.iter_mut().zip(pixel) {
            *sum += (f32::from(*code) / 255.0).powf(2.2);
        }
    }
    #[expect(clippy::cast_precision_loss, reason = "a small picture")]
    let count = pixels.len() as f32;
    sum.map(|sum| sum / count)
}

/// How light each piece of a picture is, of sixteen by sixteen pixels.
fn pieces(picture: &[u8], wide: usize) -> Vec<f32> {
    let light: Vec<f32> = picture
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, _]| 0.3 * f32::from(r) + 0.6 * f32::from(g) + 0.1 * f32::from(b))
        .collect();
    let mut pieces = Vec::new();
    for rows in light.chunks_exact(16 * wide) {
        for across in (0..wide).step_by(16) {
            let rows = rows.chunks_exact(wide).map(|row| &row[across..across + 16]);
            pieces.push(rows.flatten().sum::<f32>() / 256.0);
        }
    }
    pieces
}

#[test]
fn no_blade_comes_or_goes_at_once() {
    let Some(mut stage) = Stage::of("grass that comes", [1_280, 720], meadow()) else {
        return;
    };
    stage.feed.wait(true);
    stage.light(sun(50.0, 120.0));
    let (eye, target) = ([0.0, 1.7, 0.0], [0.0, 0.6, -12.0]);
    // The camera stays, and the grass is chosen for somebody who walks away behind it.
    let mut runs = |stands: f32| {
        stage.feed.stand(Some([0.0, stands]));
        pieces(&stage.picture(eye, target), 1_280)
    };
    let most = |before: &[f32], after: &[f32]| {
        let apart = before.iter().zip(after).map(|(a, b)| (a - b).abs());
        apart.fold(0.0_f32, f32::max)
    };
    let first = runs(0.6);
    let mut before = first.clone();
    let mut worst = 0.0_f32;
    for step in 1_u8..=20 {
        let picture = runs(0.6 + 0.02 * f32::from(step));
        worst = worst.max(most(&before, &picture));
        before = picture;
    }
    // One blade that came whole would change some piece by ten.
    let whole = most(&first, &runs(4.6));
    println!("{worst} in a step and {whole} in four metres");
    assert!(whole > 15.0, "{whole}");
    assert!(worst < 5.0, "{worst}");
}

#[test]
fn a_meadow_has_one_colour_from_near_and_from_far() {
    let Some(mut stage) = Stage::of("grass from afar", [240, 135], meadow()) else {
        return;
    };
    stage.feed.wait(true);
    for (high, round) in [
        (55.0, 120.0),
        (25.0, 180.0),
        (25.0, 0.0),
        (9.0, 180.0),
        (9.0, 20.0),
    ] {
        stage.light(sun(high, round));
        for falls in [1.1_f32, 1.8] {
            // Level and even, so that many small pictures from near show what one from afar does.
            let mut from = |up: f32| {
                let places = if up < 10.0 { 24 } else { 3 };
                let mut sum = [0.0; 3];
                for place in 0_u8..places {
                    let turn = f32::from(place) * 2.4;
                    let far = 12.0 * f32::from(place).sqrt();
                    let at = [far * turn.cos(), up, far * turn.sin()];
                    let to = [at[0], up - 10.0 * falls, at[2] - 10.0];
                    let seen = mean(&stage.picture(at, to));
                    sum = [0, 1, 2].map(|c| sum[c] + seen[c] / f32::from(places));
                }
                sum
            };
            let (near, afar) = (from(1.7), from(70.0));
            let apart = [0, 1, 2].map(|c| afar[c] / near[c] - 1.0);
            println!(
                "Sun {high} high {round} round, down {falls}: near {near:.3?} far {afar:.3?} {apart:.2?}"
            );
            assert!(
                apart[..2].iter().all(|apart| apart.abs() < 0.2),
                "{apart:?}"
            );
        }
    }
}
