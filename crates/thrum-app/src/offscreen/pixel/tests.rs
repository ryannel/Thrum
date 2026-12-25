use serde_json::json;
use thrum_render::runtime::{PicturePart, SubmittedExposure};

use super::{ExplainedPixel, Part, Reading, scaled};

fn reading(light: f32) -> Reading {
    Reading {
        displayed: [31, 40, 200],
        light: [light; 3],
        exposure: SubmittedExposure {
            storage_scale: 0.5,
            gain: 0.25,
            ev100: 14.0,
            illuminance: 90_000.0,
        },
        scene_pixel: [3, 4],
        scene_extent: [8, 8],
        surface: None,
    }
}

fn explained(parts: Vec<Part>) -> ExplainedPixel {
    ExplainedPixel {
        pixel: [6, 8],
        extent: [16, 16],
        whole: reading(101.0),
        again: Some(reading(100.0)),
        parts,
        identity: json!({"known": false}),
    }
}

fn part(part: PicturePart, light: f32) -> Part {
    Part {
        part,
        without: Ok(reading(light)),
    }
}

#[test]
fn a_shadowed_pixel_says_which_part_darkens_it() {
    let pixel = explained(vec![
        part(PicturePart::SunShadows, 700.0),
        part(PicturePart::ContactShading, 120.0),
        part(PicturePart::BouncedLight, 60.0),
        part(PicturePart::Reflections, 101.4),
        Part {
            part: PicturePart::Bloom,
            without: Err("the scene does not ask for it".into()),
        },
    ]);
    let report = pixel.report();
    assert_eq!(
        report["says"],
        "The largest effect here is Sun shadows: without it this pixel has 7.00 times the light."
    );
    let effects: Vec<_> = report["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["effect"].as_str())
        .collect();
    assert_eq!(
        effects,
        [
            Some("darkens"),
            Some("darkens"),
            Some("brightens"),
            Some("nothing"),
            None
        ]
    );
    assert_eq!(
        report["parts"][4]["reason"],
        "the scene does not ask for it"
    );
    assert_eq!(report["displayed"]["hex"], "#1f28c8");
    assert_eq!(report["surface"]["opaque"], false);
    assert_eq!(report["identity"]["known"], false);
    assert_eq!(report["exposure"]["gain"], 0.125);
}

#[test]
fn a_change_no_larger_than_the_pixel_makes_by_itself_is_uncertain_either_way() {
    let mut pixel = explained(vec![
        part(PicturePart::ContactShading, 103.0),
        part(PicturePart::Reflections, 96.0),
        part(PicturePart::LampShadows, 98.5),
    ]);
    // The picture asked about was not as settled as the readings that followed.
    pixel.whole = reading(98.0);
    let report = pixel.report();
    let effects = |report: &serde_json::Value| -> Vec<String> {
        let rows = report["parts"].as_array().unwrap().iter();
        rows.map(|row| row["effect"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(effects(&report), ["uncertain", "uncertain", "nothing"]);
    assert_eq!(
        report["says"],
        "No part clearly changes this pixel. What contact shading, reflections may do is no more \
         than it moves by itself."
    );
    // What is compared is the settled reading, so the same effects are found from a settled picture.
    pixel.whole = reading(100.1);
    let report = pixel.report();
    assert_eq!(effects(&report), ["darkens", "brightens", "nothing"]);
    assert!((report["parts"][0]["light_without"].as_f64().unwrap() - 1.03).abs() < 1e-4);
}

#[test]
fn bloom_is_judged_by_colour_and_its_light_reading_shows_how_far_the_pixel_moves() {
    let mut bloom = part(PicturePart::Bloom, 94.0);
    // Its light moved six percent with nothing changed, so four percent is not sure.
    let quiet = explained(vec![part(PicturePart::ContactShading, 96.0), bloom.clone()]);
    let report = quiet.report();
    assert_eq!(report["parts"][0]["effect"], "uncertain");
    assert_eq!(report["parts"][1]["effect"], "nothing");
    bloom.without.as_mut().unwrap().displayed = [20, 28, 190];
    let report = explained(vec![part(PicturePart::ContactShading, 99.0), bloom]).report();
    assert_eq!(report["parts"][1]["effect"], "brightens");
    assert_eq!(
        report["says"],
        "Only bloom changes this pixel: without it the pixel shows #141cbe."
    );
}

#[test]
fn a_pixel_with_no_light_says_what_took_it() {
    let mut pixel = explained(vec![part(PicturePart::SunShadows, 5.0)]);
    pixel.whole = reading(0.0);
    pixel.again = Some(reading(0.0));
    let report = pixel.report();
    assert_eq!(
        report["says"],
        "The largest effect here is Sun shadows: with it this pixel has no light."
    );
    assert!(report["parts"][0]["light_without"].is_null());
}

#[test]
fn a_pixel_keeps_its_place_at_another_size() {
    assert_eq!(scaled([0, 0], [1280, 720], [960, 540]), [0, 0]);
    assert_eq!(scaled([1279, 719], [1280, 720], [960, 540]), [959, 539]);
    assert_eq!(scaled([640, 360], [1280, 720], [640, 360]), [320, 180]);
    assert_eq!(scaled([5, 6], [7, 7], [7, 7]), [5, 6]);
}
