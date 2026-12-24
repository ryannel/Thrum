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
        whole: reading(100.0),
        again: Some(reading(101.0)),
        parts,
        identity: "nobody wrote it down",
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
        // Within what the pixel moves by itself.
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
    assert_eq!(report["identity"]["reason"], "nobody wrote it down");
    assert_eq!(report["exposure"]["gain"], 0.125);
}

#[test]
fn bloom_is_judged_by_colour_and_its_light_reading_shows_how_far_the_pixel_moves() {
    let mut bloom = part(PicturePart::Bloom, 94.0);
    // Its light moved six percent with nothing changed, so four percent says nothing.
    let quiet = explained(vec![part(PicturePart::ContactShading, 96.0), bloom.clone()]);
    let report = quiet.report();
    assert_eq!(report["parts"][0]["effect"], "nothing");
    assert_eq!(report["parts"][1]["effect"], "nothing");
    assert_eq!(
        report["says"],
        "None of the parts that can be left out changes this pixel."
    );
    bloom.without.as_mut().unwrap().displayed = [20, 28, 190];
    let report = explained(vec![part(PicturePart::ContactShading, 96.0), bloom]).report();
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
