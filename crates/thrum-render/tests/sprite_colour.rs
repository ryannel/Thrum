//! Submitted SDR and scene-linear checks for the display-referred output half.

#[expect(
    dead_code,
    reason = "each sprite proof uses a subset of the shared host fixture"
)]
mod support {
    pub(crate) mod sprite_fixture;
    pub(crate) mod sprite_lit_fixture;
}
use support::sprite_fixture as fixture;

use thrum_render::{
    sprite::{EmbeddedSheet, SpriteRect, SpriteRow, SpriteScene},
    synthetic::CaptureSource,
};

const BACK: [u8; 4] = [48, 60, 72, 255];
const FRONT: [u8; 4] = [222, 154, 91, 128];
const BRIGHT: [u8; 4] = [255, 128, 64, 255];

fn decode(code: u8) -> f64 {
    let value = f64::from(code) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}
fn encode(value: f64) -> f64 {
    255.0
        * if value <= 0.003_130_8 {
            value * 12.92
        } else {
            value.powf(1.0 / 2.4).mul_add(1.055, -0.055)
        }
}

const EXTENT: [u32; 2] = [40, 32];

fn colour_card() -> (Vec<u8>, [[u8; 4]; 7], EmbeddedSheet, Vec<SpriteRow>) {
    let mut art: Vec<_> = (0..=255_u8)
        .flat_map(|code| [code, code, code, 255])
        .collect();
    let saturated = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 0, 255],
        [0, 255, 255, 255],
        [255, 0, 255, 255],
        [21, 233, 111, 255],
    ];
    art.extend(saturated.into_iter().flatten());
    art.extend(BACK);
    art.extend(FRONT);
    art.extend(BRIGHT);
    art.resize(16 * 17 * 4, 255);
    let rect = |x| SpriteRect {
        origin: [x, 16],
        size: [1, 1],
    };
    let sheet = fixture::sheet(
        [16, 17],
        &art,
        &[
            SpriteRect {
                origin: [0, 0],
                size: [16, 16],
            },
            SpriteRect {
                origin: [0, 16],
                size: [7, 1],
            },
            rect(7),
            rect(8),
            rect(9),
        ],
    );
    let mut rows = vec![
        SpriteRow::new(0, [-19.0, 15.0]),
        SpriteRow::new(1, [-19.0, -1.0]),
        SpriteRow::new(2, [4.0, 12.0]),
        SpriteRow::new(3, [4.0, 12.0]),
        SpriteRow::new(4, [6.0, 12.0]),
    ];
    rows[4].tint[0] = 2.0;
    (art, saturated, sheet, rows)
}

#[test]
fn completes_the_srgb_round_trip_and_keeps_the_linear_checkpoint() {
    let (art, saturated, sheet, rows) = colour_card();
    let extent = EXTENT;
    for recipe in fixture::RECIPES {
        let Some(thrum_test_support::Opened {
            device,
            queue,
            capabilities: caps,
            ..
        }) = fixture::open("sprite colour", recipe)
        else {
            return;
        };
        let mut host = fixture::host(
            &caps,
            &queue,
            extent,
            fixture::Scene::new(rows.clone(), 1),
            sheet.clone(),
        );
        let sdr = fixture::capture(&mut host, &device, extent, CaptureSource::Sdr);
        for (i, pixel) in sdr.rgba.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (i % 40, i / 40);
            match (x, y) {
                (1..=16, 1..=16) => {
                    let index = ((y - 1) * 16 + x - 1) * 4;
                    assert_eq!(pixel, &art[index..index + 4], "{recipe} grey at {x},{y}");
                }
                (1..=7, 17) => {
                    assert_eq!(*pixel, saturated[x - 1], "{recipe} saturated at {x},{y}");
                }
                (24, 4) => {
                    let alpha = f64::from(FRONT[3]) / 255.0;
                    for channel in 0..3 {
                        let linear = decode(FRONT[channel])
                            .mul_add(alpha, decode(BACK[channel]) * (1.0 - alpha));
                        assert!((f64::from(pixel[channel]) - encode(linear).round()).abs() <= 1.0);
                    }
                    assert_eq!(pixel[3], 255);
                }
                (26, 4) => assert_eq!(*pixel, BRIGHT, "{recipe} channel-wise clip"),
                _ => assert_eq!(*pixel, [0, 0, 0, 255], "{recipe} clear at {x},{y}"),
            }
        }
        let checkpoint = fixture::capture(&mut host, &device, extent, CaptureSource::SceneLinear);
        assert!(checkpoint.exposure_gpu_words.is_none());
        let start = (4 * 40 + 26) * 8;
        let channel = |offset: usize| {
            f64::from(
                half::f16::from_le_bytes(
                    checkpoint.rgba[start + offset..start + offset + 2]
                        .try_into()
                        .expect("one half-float channel"),
                )
                .to_f32(),
            )
        };
        assert_eq!(channel(0).to_bits(), 2.0_f64.to_bits());
        assert!((channel(2) - decode(BRIGHT[1])).abs() < 0.000_2);
        assert!((channel(4) - decode(BRIGHT[2])).abs() < 0.000_2);
        assert_eq!(channel(6).to_bits(), 1.0_f64.to_bits());
        println!(
            "{recipe}: 256 exact grey codes, 7 exact saturated colours, one linear blend and 2.0 retained before SDR clip"
        );
    }
    #[cfg(target_os = "macos")]
    float_mode_preserves_authored_codes_and_clips_at_the_stored_ceiling();
}

#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stdout,
    reason = "test helper called from completes_the_srgb_round_trip_and_keeps_the_linear_checkpoint"
)]
fn float_mode_preserves_authored_codes_and_clips_at_the_stored_ceiling() {
    let (art, saturated, sheet, rows) = colour_card();
    let mut rows = rows;
    // Two exactly representable scene values also distinguish retained from clipped channels.
    let mut brighter = rows[4];
    brighter.position[0] = 8.0;
    brighter.tint[0] = 4.0;
    rows.push(brighter);
    let policy = fixture::Scene::new(rows, 1);
    for recipe in fixture::RECIPES {
        let Some(thrum_test_support::Opened {
            device,
            queue,
            capabilities,
            ..
        }) = fixture::open("float sprite colour", recipe)
        else {
            return;
        };
        let scene = SpriteScene::new(sheet.clone(), 32);
        let mut sdr = fixture::host_for_format(
            &capabilities,
            &queue,
            EXTENT,
            policy.clone(),
            scene.clone(),
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let surface =
            fixture::drawable_for_format(&device, EXTENT, wgpu::TextureFormat::Rgba8Unorm);
        fixture::submit(&mut sdr, &surface, EXTENT);
        let sdr = thrum_test_support::readback::texture(
            &device,
            &queue,
            surface.texture(),
            thrum_test_support::readback::Mip::level(0),
            ..,
        );
        let mut host = fixture::host_for_format(
            &capabilities,
            &queue,
            EXTENT,
            policy.clone(),
            scene,
            fixture::FLOAT,
        );
        for (headroom, stored_ceiling) in
            [(1.0, 1.0_f64), (1.7, 1.699_218_75), (2.0, 2.0), (8.0, 8.0)]
        {
            host.set_display_headroom(headroom);
            let image = fixture::capture(&mut host, &device, EXTENT, CaptureSource::Edr);
            assert!(image.exposure_gpu_words.is_none());
            assert_eq!(image.rgba.len(), 40 * 32 * 8);
            for (i, bytes) in image.rgba.as_chunks::<8>().0.iter().enumerate() {
                let (x, y) = (i % 40, i / 40);
                let pixel = half_pixel(*bytes);
                let codes = pixel.map(|value| encode(value).round());
                assert!(pixel.iter().all(|&value| value <= f64::from(headroom)));
                assert_eq!(pixel[3].to_bits(), 1.0_f64.to_bits());
                match (x, y) {
                    (1..=16, 1..=16) => {
                        let index = ((y - 1) * 16 + x - 1) * 4;
                        for channel in 0..3 {
                            assert_eq!(
                                codes[channel].to_bits(),
                                f64::from(art[index + channel]).to_bits()
                            );
                        }
                    }
                    (1..=7, 17) => {
                        assert_eq!(
                            codes.map(f64::to_bits),
                            saturated[x - 1].map(|code| f64::from(code).to_bits())
                        );
                    }
                    (24, 4) => {
                        let alpha = f64::from(FRONT[3]) / 255.0;
                        for channel in 0..3 {
                            let expected = decode(FRONT[channel])
                                .mul_add(alpha, decode(BACK[channel]) * (1.0 - alpha));
                            assert!((codes[channel] - encode(expected).round()).abs() <= 1.0);
                        }
                    }
                    (26 | 28, 4) => {
                        let scene = if x == 26 { 2.0 } else { 4.0 };
                        assert_eq!(pixel[0].to_bits(), stored_ceiling.min(scene).to_bits());
                        for channel in 1..3 {
                            assert_eq!(
                                codes[channel].to_bits(),
                                f64::from(BRIGHT[channel]).to_bits()
                            );
                        }
                    }
                    _ => assert_eq!(
                        pixel[..3].iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                        [0; 3]
                    ),
                }
                if stored_ceiling.to_bits() == 1.0_f64.to_bits() {
                    for channel in 0..4 {
                        assert!(
                            (codes[channel] - f64::from(sdr[i * 4 + channel])).abs() <= 1.0,
                            "{recipe} {x},{y} channel {channel}"
                        );
                    }
                }
            }
            println!(
                "{recipe} H={headroom}: float drawable verified at every pixel, ceiling={stored_ceiling}"
            );
        }
    }
}

#[cfg(target_os = "macos")]
fn half_pixel(bytes: [u8; 8]) -> [f64; 4] {
    std::array::from_fn(|channel| {
        let start = channel * 2;
        f64::from(half::f16::from_le_bytes([bytes[start], bytes[start + 1]]).to_f32())
    })
}

/// WP12.2: a lit 2D scene's submitted pixels against mechanism 10's CPU reference.
/// Each reading is the smallest scene that shows it: the light pass and the sprite
/// pass composed in a submitted frame on the Mac. The readings run as one device case.
#[cfg(test)]
mod lit {
    use crate::fixture;
    use crate::support::sprite_lit_fixture as lit;
    use lit::{
        AMBIENT, BACKGROUND, BLUE, BLUE_AT, CARD_AT, Codes, EXTENT, GLOW_AT, LIGHT_PIXEL, Lit, RED,
        RED_AT, UNLIT_AT, assert_within_a_code, expected, light_at, world,
    };
    use thrum_render::sprite::{SpriteCone, SpriteLight};

    const ORIGIN: [f64; 2] = [0.0; 2];

    fn centre([[x0, y0], [x1, y1]]: [[u32; 2]; 2]) -> [u32; 2] {
        [x0.midpoint(x1), y0.midpoint(y1)]
    }

    /// The output pixels of the card's aligned texels, with the texel's code.
    fn card_pixels() -> impl Iterator<Item = ([u32; 2], [u8; 4])> {
        (0..256_u32).flat_map(|i| {
            let [r, g, b] = lit::card_texel(i);
            let [x, y] = [CARD_AT[0][0] + 2 * (i % 16), CARD_AT[0][1] + 2 * (i / 16)];
            [[x, y], [x + 1, y], [x, y + 1], [x + 1, y + 1]].map(|pixel| (pixel, [r, g, b, 255]))
        })
    }

    fn open(test: &str) -> Vec<thrum_test_support::Opened> {
        fixture::RECIPES
            .into_iter()
            .filter_map(|recipe| fixture::open(test, recipe))
            .collect()
    }

    fn capture(
        opened: &thrum_test_support::Opened,
        sharp: bool,
        ambient: [f32; 3],
        lights: Vec<SpriteLight>,
    ) -> Codes {
        let mut host = lit::host(
            &opened.capabilities,
            &opened.queue,
            Lit::new(ambient, lights),
            lit::lighting(sharp),
            fixture::FORMAT,
        );
        lit::codes(&mut host, &opened.device)
    }

    /// Readings (1), (5) and their part of (7): the ambient colour darkens the
    /// background, the gap between sprites and each sprite, and unlit rows keep their
    /// own colours under no light, one light and two, at both buffer scales.
    fn lit_scene_on_metal_darkens_by_the_ambient_colour_and_leaves_unlit_rows() {
        for opened in open("lit scene ambient") {
            let mut by_scale = Vec::new();
            for sharp in [false, true] {
                let image = capture(&opened, sharp, AMBIENT, Vec::new());
                let reading = |label: &str, pixel: [u32; 2], colour| {
                    let at = world(pixel, ORIGIN, 1.0);
                    assert_within_a_code(
                        &format!("(1) {label} sharp={sharp}"),
                        image.at(pixel),
                        expected(colour, AMBIENT, &[], at),
                    );
                };
                reading("background", LIGHT_PIXEL, BACKGROUND);
                reading("gap between sprites", [18, 10], BACKGROUND);
                reading("red sprite", centre(RED_AT), RED);
                reading("blue sprite", centre(BLUE_AT), BLUE);
                for (pixel, colour) in card_pixels() {
                    reading("card texel", pixel, colour);
                }
                // (5) An unlit row reads its own colour with no light, under one and under two.
                let unlit = centre(UNLIT_AT);
                let glow = centre(GLOW_AT);
                let near = |pixel: [u32; 2], dx: u32| {
                    light_at([pixel[0] + dx, pixel[1]], [0.6, 0.5, 0.4], 12.0, 6.0)
                };
                for lights in [
                    Vec::new(),
                    vec![near(unlit, 0), near(glow, 0)],
                    vec![near(unlit, 0), near(unlit, 2), near(glow, 0), near(glow, 2)],
                ] {
                    let count = lights.len() / 2;
                    let image = capture(&opened, sharp, AMBIENT, lights);
                    assert_within_a_code(
                        &format!("(5) unlit row under {count} lights sharp={sharp}"),
                        image.at(unlit),
                        RED.map(f64::from)[..3].try_into().expect("rgb"),
                    );
                    // An additive unlit row adds its colour to the lit background under it.
                    let added: [f64; 3] = std::array::from_fn(|channel| {
                        let under = lit::decode(BACKGROUND[channel]) * f64::from(AMBIENT[channel]);
                        let lights_under: f64 = if count == 0 {
                            0.0
                        } else {
                            // The background under the glow is lit by the lights there.
                            let lights = (0..count)
                                .map(|index| near(glow, 2 * u32::try_from(index).expect("two")))
                                .collect::<Vec<_>>();
                            lights
                                .iter()
                                .map(|light| {
                                    lit::light_value(light, world(glow, ORIGIN, 1.0))[channel]
                                })
                                .sum::<f64>()
                                * lit::decode(BACKGROUND[channel])
                        };
                        lit::encode(under + lights_under + lit::decode(BLUE[channel]))
                    });
                    assert_within_a_code(
                        &format!("(5) additive unlit row under {count} lights sharp={sharp}"),
                        image.at(glow),
                        added,
                    );
                }
                by_scale.push(image);
            }
            // (7) Readings (1) and (5) agree between the two scales.
            let [half, own] = [&by_scale[0], &by_scale[1]];
            for (pixel, _) in card_pixels().chain([
                (LIGHT_PIXEL, BACKGROUND),
                ([18, 10], BACKGROUND),
                (centre(UNLIT_AT), RED),
                (centre(GLOW_AT), BLUE),
            ]) {
                let [a, b] = [half.at(pixel), own.at(pixel)];
                assert!(
                    a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 1),
                    "(7) {pixel:?}: half {a:?}, own {b:?}"
                );
            }
            println!("readings (1), (5) and (7) agree with mechanism 10 within one code");
        }
    }

    /// Reading (2) and its part of (7): white light leaves every opaque aligned texel
    /// as its authored code, through the light buffer, the multiplication and the dither.
    fn lit_scene_on_metal_leaves_authored_codes_under_white_light() {
        for opened in open("lit scene authored codes") {
            let mut images = Vec::new();
            for sharp in [false, true] {
                // Black ambient and one white light whose inner radius covers the card.
                let white = light_at(centre(CARD_AT), [1.0; 3], 40.0, 30.0);
                let under_light = capture(&opened, sharp, [0.0; 3], vec![white]);
                for (pixel, colour) in card_pixels() {
                    assert_eq!(
                        under_light.at(pixel),
                        [colour[0], colour[1], colour[2]],
                        "(2) white light sharp={sharp} {pixel:?}"
                    );
                }
                // A white ambient colour and no light: every opaque aligned texel of the sheet.
                let white_ambient = capture(&opened, sharp, [1.0; 3], Vec::new());
                for (pixel, colour) in card_pixels().chain([
                    (LIGHT_PIXEL, BACKGROUND),
                    (centre(RED_AT), RED),
                    (centre(BLUE_AT), BLUE),
                    (centre(UNLIT_AT), RED),
                ]) {
                    assert_eq!(
                        white_ambient.at(pixel),
                        [colour[0], colour[1], colour[2]],
                        "(2) white ambient sharp={sharp} {pixel:?}"
                    );
                }
                images.push(under_light);
            }
            for (pixel, _) in card_pixels() {
                assert_eq!(images[0].at(pixel), images[1].at(pixel), "(7) {pixel:?}");
            }
            println!("reading (2): every aligned texel leaves as its authored code at both scales");
        }
    }

    /// Readings (3) and (4): the fall round a light and a cone, and two lights adding.
    fn lit_scene_on_metal_falls_off_round_a_light_and_adds_overlapping_lights() {
        let [cx, cy] = LIGHT_PIXEL;
        let (radius, inner) = (16.0, 4.0);
        for opened in open("lit scene falloff") {
            for sharp in [false, true] {
                let ambient_only = capture(&opened, sharp, AMBIENT, Vec::new());
                let round = light_at(LIGHT_PIXEL, [1.5, 1.2, 0.9], radius, inner);
                let mut host = lit::host(
                    &opened.capabilities,
                    &opened.queue,
                    Lit::new(AMBIENT, vec![round]),
                    lit::lighting(sharp),
                    fixture::FORMAT,
                );
                let codes = lit::codes(&mut host, &opened.device);
                let linear = lit::linear(&mut host, &opened.device);
                let line: Vec<_> = (cx..EXTENT[0]).map(|x| [x, cy]).collect();
                let distance = |[x, _]: [u32; 2]| f64::from(x - cx);
                let value = |pixel: [u32; 2]| linear[(pixel[1] * EXTENT[0] + pixel[0]) as usize];
                // Equal inside the inner radius.
                let inside: Vec<_> = line
                    .iter()
                    .filter(|pixel| distance(**pixel) + 1.0 < f64::from(inner))
                    .collect();
                assert!(inside.len() >= 3);
                for pixel in &inside {
                    assert_eq!(
                        value(**pixel),
                        value(*inside[0]),
                        "(3) inside sharp={sharp}"
                    );
                    let [a, b] = [codes.at(**pixel), codes.at(*inside[0])];
                    assert!(a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 1));
                }
                // Never rising from the inner radius to the radius.
                for pair in line.windows(2) {
                    for channel in 0..3 {
                        assert!(
                            value(pair[1])[channel] <= value(pair[0])[channel],
                            "(3) rose at {:?} sharp={sharp}",
                            pair[1]
                        );
                        assert!(
                            codes.at(pair[1])[channel] <= codes.at(pair[0])[channel] + 1,
                            "(3) code rose at {:?} sharp={sharp}",
                            pair[1]
                        );
                    }
                }
                // From the radius outward, reading (1).
                for pixel in line
                    .iter()
                    .filter(|pixel| distance(**pixel) > f64::from(radius) + 1.5)
                {
                    let [a, b] = [codes.at(*pixel), ambient_only.at(*pixel)];
                    assert!(
                        a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 1),
                        "(3) outside {pixel:?} sharp={sharp}: {a:?} {b:?}"
                    );
                }
                if sharp {
                    for pixel in &line {
                        assert_within_a_code(
                            "(3) sharp falloff",
                            codes.at(*pixel),
                            expected(BACKGROUND, AMBIENT, &[round], world(*pixel, ORIGIN, 1.0)),
                        );
                    }
                }
                // A cone reads as the round light along its axis, and as reading (1) inside its
                // radius and outside its angle.
                let cone = SpriteLight {
                    cone: Some(SpriteCone {
                        direction: 0.0,
                        angle: 1.2,
                    }),
                    ..round
                };
                let coned = capture(&opened, sharp, AMBIENT, vec![cone]);
                // The half-scale buffer's texel centres lie up to one and a half pixels
                // off the axis, inside the cone's full angle from six pixels out.
                let start = if sharp { 0.0 } else { 6.0 };
                for pixel in line.iter().filter(|pixel| distance(**pixel) >= start) {
                    let [a, b] = [coned.at(*pixel), codes.at(*pixel)];
                    assert!(
                        a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 1),
                        "(3) cone axis {pixel:?} sharp={sharp}: {a:?} {b:?}"
                    );
                }
                for pixel in [[cx, cy - 10], [cx - 10, cy], [cx - 7, cy + 7]] {
                    let [a, b] = [coned.at(pixel), ambient_only.at(pixel)];
                    assert!(
                        a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 1),
                        "(3) outside the cone {pixel:?} sharp={sharp}: {a:?} {b:?}"
                    );
                    assert_ne!(codes.at(pixel), b, "the round light reaches {pixel:?}");
                }
            }
            // (4) Two overlapping lights: the pixel's colour times the ambient colour plus
            // both lights' values there, read where both fall off.
            // At the view's own extent each pixel reads the lights at its centre; at half
            // of it, read where both lights have their full colour.
            for sharp in [true, false] {
                let (first, second, places): (_, _, &[[u32; 2]]) = if sharp {
                    (
                        light_at([cx - 6, cy], [1.0, 0.6, 0.2], 16.0, 2.0),
                        light_at([cx + 6, cy - 3], [0.2, 0.5, 1.0], 14.0, 3.0),
                        &[
                            [cx, cy],
                            [cx + 1, cy - 2],
                            [cx - 2, cy + 3],
                            [cx + 3, cy + 1],
                        ],
                    )
                } else {
                    (
                        light_at([cx - 4, cy], [1.0, 0.6, 0.2], 16.0, 8.0),
                        light_at([cx + 4, cy], [0.2, 0.5, 1.0], 14.0, 8.0),
                        &[[cx, cy]],
                    )
                };
                let image = capture(&opened, sharp, AMBIENT, vec![first, second]);
                for &pixel in places {
                    let at = world(pixel, ORIGIN, 1.0);
                    assert!(lit::light_value(&first, at)[0] > 0.05);
                    assert!(lit::light_value(&second, at)[2] > 0.05);
                    assert_within_a_code(
                        &format!("(4) {pixel:?} sharp={sharp}"),
                        image.at(pixel),
                        expected(BACKGROUND, AMBIENT, &[first, second], at),
                    );
                }
            }
            println!("readings (3) and (4) agree with mechanism 10");
        }
    }

    /// Reading (6): a light stands in the world while the view moves.
    fn lit_scene_on_metal_keeps_a_light_in_the_world_as_the_view_moves() {
        let ppu = 2.0;
        for opened in open("lit scene light in the world") {
            for sharp in [false, true] {
                let light = SpriteLight::point([20.25, -2.25], [2.0, 2.0, 2.0], 8.0);
                let mut source = Lit::new([0.05; 3], vec![light]);
                // The background alone, so only the light's excess moves.
                source.base.rows.truncate(1);
                source.base.scale = ppu;
                let mut host = lit::host(
                    &opened.capabilities,
                    &opened.queue,
                    source,
                    lit::lighting(sharp),
                    fixture::FORMAT,
                );
                let mut peaks = Vec::new();
                for centre in [[0.0, 0.0], [3.0, 0.0], [3.0, 3.0]] {
                    host.source_mut().base.centre = centre;
                    let linear = lit::linear(&mut host, &opened.device);
                    let ambient = linear[0][0];
                    let (mut sum, mut moment) = (0.0, [0.0; 2]);
                    let mut brightest = (0.0, [0; 2]);
                    for (index, value) in (0_u32..).zip(&linear) {
                        let [x, y] = [index % EXTENT[0], index / EXTENT[0]];
                        let excess = (value[0] - ambient).max(0.0);
                        sum += excess;
                        moment[0] += excess * f64::from(x);
                        moment[1] += excess * f64::from(y);
                        if value[0] > brightest.0 {
                            brightest = (value[0], [x, y]);
                        }
                    }
                    peaks.push(([moment[0] / sum, moment[1] / sum], brightest.1));
                }
                // Three world units to the right moves the light six pixels left; three up, six down.
                let shift = |from: usize, to: usize| {
                    [
                        peaks[to].0[0] - peaks[from].0[0],
                        peaks[to].0[1] - peaks[from].0[1],
                    ]
                };
                let [dx, dy] = shift(0, 1);
                assert!((dx + 6.0).abs() < 0.05 && dy.abs() < 0.05, "(6) {dx} {dy}");
                let [dx, dy] = shift(1, 2);
                assert!(dx.abs() < 0.05 && (dy - 6.0).abs() < 0.05, "(6) {dx} {dy}");
                if sharp {
                    let [a, b, c] = [peaks[0].1, peaks[1].1, peaks[2].1];
                    assert_eq!([b[0] + 6, b[1]], a, "(6) brightest pixel");
                    assert_eq!([c[0], c[1] - 6], b, "(6) brightest pixel");
                }
                println!("(6) sharp={sharp}: brightest pixels {peaks:?}");
            }
        }
    }

    /// Reading (7): under a light a sprite's texel edges fall where they do unlit.
    fn lit_scene_on_metal_puts_texel_edges_where_they_fall_unlit() {
        for opened in open("lit scene texel edges") {
            let mut source = Lit::new([1.0; 3], Vec::new());
            // The card at a scale and place that put its texel edges inside output pixels.
            let card = &mut source.base.rows[3];
            card.scale = [2.5, 2.5];
            card.position[0] += 0.3;
            card.position[1] -= 0.45;
            let unlit = {
                let mut host = lit::host(
                    &opened.capabilities,
                    &opened.queue,
                    source.clone(),
                    None,
                    fixture::FORMAT,
                );
                lit::codes(&mut host, &opened.device)
            };
            for sharp in [false, true] {
                // Black ambient and a white light whose inner radius covers the card.
                let mut lit_source = source.clone();
                lit_source.ambient = [0.0; 3];
                lit_source.lights = vec![light_at([60, 24], [1.0; 3], 60.0, 40.0)];
                let mut host = lit::host(
                    &opened.capabilities,
                    &opened.queue,
                    lit_source,
                    lit::lighting(sharp),
                    fixture::FORMAT,
                );
                let lit_image = lit::codes(&mut host, &opened.device);
                let mut edges = 0;
                for y in 2..42 {
                    for x in 38..84 {
                        let [a, b] = [lit_image.at([x, y]), unlit.at([x, y])];
                        assert!(
                            a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 1),
                            "(7) sharp={sharp} {x},{y}: lit {a:?}, unlit {b:?}"
                        );
                        let left = unlit.at([x - 1, y]);
                        edges += usize::from(b.iter().zip(&left).any(|(b, l)| b.abs_diff(*l) > 8));
                    }
                }
                assert!(
                    edges > 200,
                    "the card's texel edges are in the compared region"
                );
            }
            println!("(7) texel edges fall on the same output pixels lit and unlit");
        }
    }

    /// Reading (8): in the float mode, twice-white light over a white sprite stays
    /// above 1 and at most the stored ceiling.
    #[cfg(target_os = "macos")]
    fn lit_scene_on_metal_keeps_light_above_white_in_the_float_mode() {
        for opened in open("lit scene float mode") {
            let mut source = Lit::new(
                [0.0; 3],
                vec![light_at(centre(RED_AT), [2.0; 3], 30.0, 20.0)],
            );
            source.base.rows[1].frame = lit::WHITE_FRAME;
            let mut host = lit::host(
                &opened.capabilities,
                &opened.queue,
                source,
                lit::lighting(false),
                fixture::FLOAT,
            );
            for (headroom, ceiling) in [(4.0_f32, None), (1.7, Some(1.699_218_75))] {
                host.set_display_headroom(headroom);
                let image = fixture::capture(
                    &mut host,
                    &opened.device,
                    EXTENT,
                    thrum_render::synthetic::CaptureSource::Edr,
                );
                let [x, y] = centre(RED_AT);
                let start = ((y * EXTENT[0] + x) * 8) as usize;
                let red = f64::from(
                    half::f16::from_le_bytes([image.rgba[start], image.rgba[start + 1]]).to_f32(),
                );
                assert!(red > 1.0, "(8) {red} at headroom {headroom}");
                assert!(red <= f64::from(headroom));
                match ceiling {
                    Some(ceiling) => assert_eq!(red.to_bits(), f64::to_bits(ceiling)),
                    None => assert!((red - 2.0).abs() < 0.01, "(8) {red}"),
                }
                println!("(8) headroom {headroom}: twice white over white leaves {red}");
            }
        }
    }

    /// Reading (9): after a resize and a replaced device, the frame equals a fresh lit scene's.
    fn lit_scene_on_metal_equals_a_fresh_scene_after_resize_and_device_replacement() {
        for recipe in fixture::RECIPES {
            let Some(thrum_test_support::Opened {
                gpu,
                device,
                queue,
                capabilities: caps,
            }) = fixture::open("lit scene lifecycle", recipe)
            else {
                return;
            };
            let lights = vec![
                light_at(LIGHT_PIXEL, [1.5, 1.2, 0.9], 20.0, 5.0),
                light_at(centre(CARD_AT), [0.8, 0.9, 1.4], 18.0, 2.0),
            ];
            let source = Lit::new(AMBIENT, lights);
            let mut extent = EXTENT;
            let mut host = lit::host_at(
                &caps,
                &queue,
                extent,
                source.clone(),
                lit::scene(lit::lighting(false)),
                fixture::FORMAT,
            );
            let compare = |label: &str,
                           live: &mut lit::LitHost,
                           device: &wgpu::Device,
                           queue: &wgpu::Queue,
                           caps: &thrum_render::capabilities::DeviceCapabilities,
                           (extent, format): ([u32; 2], wgpu::TextureFormat),
                           generation: u64| {
                let mut fresh = lit::host_at(
                    caps,
                    queue,
                    extent,
                    source.clone(),
                    lit::scene(lit::lighting(false)),
                    format,
                );
                let source = if format == fixture::FORMAT {
                    thrum_render::synthetic::CaptureSource::Sdr
                } else {
                    thrum_render::synthetic::CaptureSource::SceneLinear
                };
                let actual = fixture::capture(live, device, extent, source);
                let expected = fixture::capture(&mut fresh, device, extent, source);
                assert_eq!(actual.device_generation, generation, "{label}");
                let worst = actual
                    .rgba
                    .iter()
                    .zip(&expected.rgba)
                    .map(|(a, b)| a.abs_diff(*b))
                    .max();
                assert!(worst <= Some(1), "(9) {recipe} {label}: {worst:?}");
                println!("(9) {recipe}: {label} equals a fresh lit scene at {extent:?}");
            };
            drop(fixture::capture(
                &mut host,
                &device,
                extent,
                thrum_render::synthetic::CaptureSource::Sdr,
            ));
            extent = [150, 90];
            assert!(host.resize_scene_surface(extent).expect("admit the resize"));
            let sdr = |extent| (extent, fixture::FORMAT);
            compare("resize", &mut host, &device, &queue, &caps, sdr(extent), 1);
            // The app's window resize and display-mode switch build the new extent
            // detached, inside a validation scope, and publish it.
            let detached = |host: &mut lit::LitHost, extent, format| {
                let inputs = host
                    .extent_prepare_inputs_for_format(extent, format)
                    .expect("retain the extent inputs");
                let built = inputs
                    .build(&std::sync::atomic::AtomicBool::new(false))
                    .expect("a lit scene builds its new extent detached")
                    .expect("an extent candidate");
                assert!(host.publish_extent(built), "publish the detached extent");
            };
            extent = [120, 72];
            detached(&mut host, extent, fixture::FORMAT);
            compare(
                "detached resize",
                &mut host,
                &device,
                &queue,
                &caps,
                sdr(extent),
                1,
            );
            // The display-mode switch goes one way, to the float mode, so it has its own host.
            #[cfg(target_os = "macos")]
            {
                let mut edr = lit::host_at(
                    &caps,
                    &queue,
                    EXTENT,
                    source.clone(),
                    lit::scene(lit::lighting(false)),
                    fixture::FORMAT,
                );
                drop(fixture::capture(
                    &mut edr,
                    &device,
                    EXTENT,
                    thrum_render::synthetic::CaptureSource::Sdr,
                ));
                detached(&mut edr, extent, fixture::FLOAT);
                let float = (extent, fixture::FLOAT);
                compare(
                    "detached float switch",
                    &mut edr,
                    &device,
                    &queue,
                    &caps,
                    float,
                    1,
                );
            }
            extent = [150, 90];
            assert!(host.resize_scene_surface(extent).expect("admit the resize"));
            let inputs = host
                .device_prepare_inputs()
                .expect("retain scene inputs for recovery");
            let (replacement, replacement_queue, replacement_caps) =
                fixture::metal(&gpu.fresh_adapter(), recipe, 2);
            // Watched before the scene is prepared on it, which a recovering app does detached.
            lit::watch_device(&replacement);
            let mut candidate = pollster::block_on(inputs.prepare(
                &replacement_caps,
                &replacement_queue,
                Some(thrum_render::present::SurfaceProfile {
                    extent,
                    format: fixture::FORMAT,
                }),
            ))
            .expect("prepare a replacement GPU scene");
            device.destroy();
            host.publish_device(&mut candidate)
                .expect("publish the replacement generation");
            compare(
                "device replacement",
                &mut host,
                &replacement,
                &replacement_queue,
                &replacement_caps,
                sdr(extent),
                2,
            );
        }
    }

    #[test]
    fn lit_scene_on_metal_meets_every_reading() {
        // Each reading also leaves no uncaptured error on any device it drew with: an
        // invalid object would be logged and skipped, and the pixels could still pass.
        lit_scene_on_metal_darkens_by_the_ambient_colour_and_leaves_unlit_rows();
        lit::assert_no_device_error("readings (1), (5) and (7)");
        lit_scene_on_metal_leaves_authored_codes_under_white_light();
        lit::assert_no_device_error("reading (2)");
        lit_scene_on_metal_falls_off_round_a_light_and_adds_overlapping_lights();
        lit::assert_no_device_error("readings (3) and (4)");
        lit_scene_on_metal_keeps_a_light_in_the_world_as_the_view_moves();
        lit::assert_no_device_error("reading (6)");
        lit_scene_on_metal_puts_texel_edges_where_they_fall_unlit();
        lit::assert_no_device_error("reading (7)");
        #[cfg(target_os = "macos")]
        {
            lit_scene_on_metal_keeps_light_above_white_in_the_float_mode();
            lit::assert_no_device_error("reading (8)");
        }
        lit_scene_on_metal_equals_a_fresh_scene_after_resize_and_device_replacement();
        lit::assert_no_device_error("reading (9)");
    }
}
