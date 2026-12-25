//! Pictures of grass: how it comes and goes with distance, and its colour from near and from far.
use std::sync::Arc;

use thrum_land::{Heights, Land, Number, Soil};
use thrum_land_gpu::{GrassLook, MadeSoil, Pictures, Shown, SoilLook};
use thrum_render::synthetic::{FrameLighting, PhotometricEnvironment};

use crate::drawn_gpu::{Stage, changed, soil};

/// Half a kilometre of ground: level grass in the west, a face of it that climbs 24 metres as steeply
/// as 63 degrees when there is a `cliff`, and bare rock on top.
fn ground(cliff: bool) -> Arc<Land> {
    let n = Number::literal;
    let height = move |x: Number, _| {
        if cliff {
            (x + n(6.0)).clamp(Number::ZERO, n(12.0)) * n(2.0)
        } else {
            Number::ZERO
        }
    };
    let rock = Soil {
        above: Some([n(22.0), n(23.0)]),
        ..Soil::default()
    };
    let land = Land::new(
        [512; 2],
        n(1.0),
        [n(-256.0); 2],
        Heights::Rule(Box::new(height)),
        vec![Soil::default(), rock],
    );
    Arc::new(land.expect("land"))
}

/// The grass of a meadow of which nothing is said.
pub(crate) const MEADOW: GrassLook = GrassLook {
    height: 0.4,
    thick: 1.0,
    dry: 0.2,
    leaf: [0.105, 0.150, 0.036],
    flowers: 0.0,
    petals: [0.0; 3],
};

/// Level ground, all of it a meadow.
fn meadow() -> Shown {
    field(MEADOW)
}

/// Level ground with this grass on all of it.
pub(crate) fn field(grass: GrassLook) -> Shown {
    Shown {
        land: ground(false),
        soils: looks(grass),
    }
}

/// Grass and bare rock.
fn looks(grass: GrassLook) -> Arc<[SoilLook]> {
    let grass = SoilLook {
        far_colour: [0.093, 0.117, 0.042],
        grass: Some(grass),
        ..soil(Pictures::Made(MadeSoil::Grass), [1.0; 3])
    };
    let rock = soil(Pictures::Made(MadeSoil::Rock), [1.0; 3]);
    [grass, rock].into()
}

/// The Sun so many degrees high and so many round from straight ahead, which is north.
pub(crate) fn sun(high: f64, round: f64) -> FrameLighting {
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
pub(crate) fn mean(picture: &[u8]) -> [f32; 3] {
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

/// How light each pixel is, as a screen's codes.
fn light(picture: &[u8]) -> Vec<f32> {
    let pixels = picture.as_chunks::<4>().0.iter();
    pixels
        .map(|&[r, g, b, _]| 0.3 * f32::from(r) + 0.6 * f32::from(g) + 0.1 * f32::from(b))
        .collect()
}

/// How light each piece of a picture is, of sixteen by sixteen pixels.
fn pieces(picture: &[u8], wide: usize) -> Vec<f32> {
    let light = light(picture);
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
    assert!(whole > 15.0, "{whole}");
    assert!(worst < 5.0, "{worst}");
}

#[test]
fn a_meadow_that_gives_way_keeps_its_colour() {
    let Some(mut stage) = Stage::of("fewer blades", [480, 270], meadow()) else {
        return;
    };
    stage.feed.wait(true);
    stage.light(sun(45.0, 120.0));
    let mut runs = |share| {
        stage.blades(share);
        stage.picture([0.0, 1.7, 0.0], [0.0, 0.4, -9.0])
    };
    let [full, fewer, least] = [100, 60, 35].map(&mut runs);
    for (share, picture) in [(60, &fewer), (35, &least)] {
        let (whole, now) = (mean(&full), mean(picture));
        let apart = [0, 1, 2].map(|c| now[c] / whole[c] - 1.0);
        assert!(
            apart.iter().all(|apart| apart.abs() < 0.1),
            "{share}: {apart:?}"
        );
        assert!(
            changed(&full, picture, 12) > 480 * 270 / 20,
            "{share} changed nothing"
        );
    }
    assert_eq!(changed(&full, &runs(100), 12), 0, "what gave way is back");
}

#[test]
fn grass_stands_on_no_rock_and_no_steep_face() {
    let land = ground(true);
    let shown = |soils| Shown {
        land: Arc::clone(&land),
        soils,
    };
    let Some(mut stage) = Stage::of("grass and rock", [320, 180], shown(looks(MEADOW))) else {
        return;
    };
    stage.feed.wait(true);
    stage.light(sun(50.0, 270.0));
    // Down on the level grass, along the normal of the face and down on the rock.
    let views = [
        ([-14.0, 4.0, 0.0], [-14.0, 0.0, -0.1]),
        ([-4.0, 14.0, 0.0], [0.0, 12.0, -0.1]),
        ([16.0, 28.0, 0.0], [16.0, 24.0, -0.1]),
    ];
    let grown = views.map(|(eye, target)| stage.picture(eye, target));
    let mut bare = looks(MEADOW).to_vec();
    bare[0].grass = None;
    stage.feed.show(Some(shown(bare.into())));
    let bare = views.map(|(eye, target)| stage.picture(eye, target));
    let [level, face, rock] = [0, 1, 2].map(|view| changed(&grown[view], &bare[view], 3));
    assert!(level > 320 * 180 / 2, "{level} pixels of level ground");
    assert_eq!([face, rock], [0; 2], "pixels of the face and of the rock");
}

/// The size of pictures that compare a meadow from near and from far. A pixel of a smaller one is as
/// broad as several blades at one's feet, which closes the dark gaps between them.
const COMPARED: [u32; 2] = [640, 360];

/// The light of level and even ground from so high up, looking down by so much. Many pictures from near
/// show what one from afar does.
fn from(stage: &mut Stage, up: f32, falls: f32) -> [f32; 3] {
    let places = if up < 10.0 { 12 } else { 2 };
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
}

#[test]
fn a_meadow_has_one_colour_from_near_and_from_far() {
    let Some(mut stage) = Stage::of("grass from afar", COMPARED, meadow()) else {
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
            let near = from(&mut stage, 1.7, falls);
            for up in [25.0, 70.0] {
                let afar = from(&mut stage, up, falls);
                let apart = [0, 1, 2].map(|c| afar[c] / near[c] - 1.0);
                assert!(
                    apart[..2].iter().all(|apart| apart.abs() < 0.25),
                    "Sun {high} high {round} round, down {falls}: {near:.3?} near by, {afar:.3?} from {up} m"
                );
            }
        }
    }
}

#[test]
fn far_ground_has_as_much_of_its_flowers_colour_as_near_ground() {
    let Some(mut stage) = Stage::of("flowers from afar", COMPARED, meadow()) else {
        return;
    };
    stage.feed.wait(true);
    let flowering = |petals, flowers| GrassLook {
        petals,
        flowers,
        ..MEADOW
    };
    for (high, round) in [(55.0, 120.0), (25.0, 180.0)] {
        stage.light(sun(high, round));
        let mut seen = |grass| {
            stage.feed.show(Some(field(grass)));
            [1.7, 70.0].map(|up| from(&mut stage, up, 1.1))
        };
        let plain = seen(MEADOW);
        let white = seen(flowering([1.0; 3], 20.0));
        let magenta = seen(flowering([0.85, 0.02, 0.80], 60.0));
        for [near, afar] in [white, magenta] {
            let apart = [0, 1, 2].map(|c| (afar[c] / near[c] - 1.0).abs());
            assert!(
                apart.iter().all(|apart| *apart < 0.2),
                "Sun {high} high: {near:.3?} near by, {afar:.3?} from afar"
            );
        }
        // What the magenta ones add to the red and to the blue of the meadow.
        for c in [0, 2] {
            let [near, afar] = [0, 1].map(|up| magenta[up][c] - plain[up][c]);
            assert!(
                (0.6 * near..2.0 * near).contains(&afar),
                "Sun {high} high: {near} near by, {afar} from afar"
            );
        }
    }
}

#[test]
fn few_blades_stand_no_darker_than_the_meadow_round_them() {
    const WIDE: usize = 640;
    let Some(mut stage) = Stage::of("few blades from above", [640, 368], meadow()) else {
        return;
    };
    stage.feed.wait(true);
    stage.blades(35);
    for (high, round) in [(50.0, 0.0), (20.0, 20.0), (9.0, 180.0)] {
        stage.light(sun(high, round));
        for up in [6.0, 14.0] {
            let picture = stage.picture([0.0, up, 0.0], [0.0, up - 3.75, -10.0]);
            let (light, pieces) = (light(&picture), pieces(&picture, WIDE));
            // The first rows show the sky.
            let dark = light.iter().enumerate().filter(|&(at, light)| {
                let (x, y) = (at % WIDE, at / WIDE);
                y >= 128 && *light < 0.6 * pieces[y / 16 * (WIDE / 16) + x / 16]
            });
            let dark = dark.count();
            assert!(
                dark < 10,
                "{dark} dark pixels from {up} m, Sun {high} high {round} round"
            );
        }
    }
}
