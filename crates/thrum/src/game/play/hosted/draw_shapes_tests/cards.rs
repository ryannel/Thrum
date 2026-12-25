//! Grey cards under a deck of cloud, measured beside the light of that deck.
use std::time::Duration;

use thrum_app::offscreen::Offscreen;
use thrum_render::{
    capabilities::{DeviceRecipe, metal_instance},
    runtime::SubmittedImage,
};

use super::{
    super::{super::super::assets::Assets, Hosted, sprite_looks_tests::readback},
    Outcome,
};
use crate::prelude::*;

const SIDE: u32 = 160;

/// Pictures for each view, long enough for the bounced light to settle.
const FRAMES: u32 = 30;

/// The share of light that a card of `0xc0c0c0` returns.
const CARD: f32 = 0.527;

/// What each view measures, in candela a square metre.
struct Seen {
    /// The mean of the sky, by how much of it each part gives a lying card.
    sky: [f32; 3],
    /// Cards that lie and stand in the open, and one that lies under the middle of a wide roof.
    lying: [f32; 3],
    standing: [f32; 3],
    roofed: [f32; 3],
    /// How much brighter than the sky just above it the brightest line about the horizon is.
    line: f32,
}

/// How the light in a picture bounces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bounce {
    /// It does not, and the sky overlay lights the shade.
    Off,
    /// By this device's own rays.
    Hardware,
    /// By rays that a shader traces, as on a device that has none.
    Shader,
}

impl Bounce {
    fn look(self) -> Look {
        Look::standard().gives_way(&[]).bounce(self != Self::Off)
    }
}

fn luminance([red, green, blue]: [f32; 3]) -> f32 {
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

fn field(weather: Weather, sun: f32, bounce: Bounce) -> Game {
    let views = [
        Camera3d::looking_at([0.0, 2.0, 12.0], [0.0, 30.0, 11.0]).fov(130.0),
        Camera3d::looking_at([0.0, 3.0, 0.0], [0.0, 0.0, -4.0]).fov(40.0),
        Camera3d::looking_at([6.0, 1.2, 0.0], [6.0, 1.0, -5.0]).fov(30.0),
        Camera3d::looking_at([60.0, 1.6, 4.0], [60.0, 0.0, 0.0]).fov(40.0),
        Camera3d::looking_at([-20.0, 2.0, 0.0], [-20.0, 2.0, -5.0]).fov(3.0),
    ];
    Game::new("Cards")
        .look(bounce.look())
        .scene(move |scene: &mut Scene| {
            scene.sky(Sky::clear().sun(sun, 160.0));
            scene.ground(Ground::flat().material(Color::hex(0x006f_8f4a)));
            scene.camera(views[0]);
            scene.weather(weather);
            scene.on_enter(|mut world: Entities<'_>| {
                let card = Material::matte(Color::hex(0x00c0_c0c0)).roughness(1.0);
                let mut place = |size: [f32; 3], at: [f32; 3]| {
                    world.spawn((
                        Model::cuboid(size[0], size[1], size[2]).material(card),
                        Transform3d::at(at[0], at[1], at[2]),
                    ));
                };
                place([3.0, 0.05, 3.0], [0.0, 0.0, -4.0]);
                place([2.0, 2.0, 0.1], [6.0, 1.0, -5.0]);
                place([2.0, 0.05, 2.0], [60.0, 0.0, 0.0]);
                place([14.0, 0.3, 14.0], [60.0, 3.0, 0.0]);
            });
            scene.each_frame(move |mut camera: Screen<'_, Camera3d>, frame: Frame| {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_precision_loss,
                    clippy::cast_sign_loss,
                    reason = "a small index"
                )]
                let view = (frame.seconds() * 60.0 / FRAMES as f32) as usize;
                *camera = views[view.min(4)];
            });
        })
}

/// Draw this many pictures of a game, and look at each in the light that it holds.
fn pictures(
    game: Game,
    bounce: Bounce,
    count: u32,
    mut look: impl FnMut(u32, &SubmittedImage),
) -> Outcome {
    let hosted = Hosted::new(game.test()?, Assets::default(), None)?;
    let device = if bounce == Bounce::Shader {
        pollster::block_on(DeviceRecipe::default().open(&metal_instance(), None))?
    } else {
        pollster::block_on(thrum_app::offscreen::open_device(&hosted))?
    };
    let (caps, queue) = (&device.capabilities, &device.queue);
    let mut host = Offscreen::new(hosted, &device.device, caps, queue, [SIDE; 2])?;
    host.enable_capture_from(
        1,
        thrum_render::runtime::CaptureLimits::default(),
        thrum_render::synthetic::CaptureSource::SceneLinear,
    )?;
    for frame in 1..=count {
        let at = Duration::from_micros(u64::from(frame) * 16_667 - 200);
        assert!(host.step_at(at)?.submitted);
        look(frame, &readback(&mut host)?);
    }
    let drawn = host.host().resolved_look().to_string();
    let shader = drawn.contains("traced in a shader");
    assert_eq!(shader, bounce == Bounce::Shader, "{drawn}");
    Ok(())
}

fn seen(weather: Weather, sun: f32, bounce: Bounce) -> Outcome<Seen> {
    let mut seen = [[0.0; 3]; 5];
    let mut rows = [0.0; SIDE as usize];
    let game = field(weather, sun, bounce);
    pictures(game, bounce, 5 * FRAMES, |frame, image| {
        if frame % FRAMES != FRAMES - 1 {
            return;
        }
        let view = (frame / FRAMES) as usize;
        let (mut sum, mut weights) = ([0.0; 3], 0.0);
        for (y, x) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (y, x))) {
            #[expect(clippy::cast_precision_loss, reason = "a small picture")]
            let off = [x, y].map(|at| at as f32 - 79.5);
            // All the sky in the view, by its angle from straight up, or the middle of a card.
            let weight = if view == 0 {
                let far = off[0].hypot(off[1]) / 80.0 * 65_f32.to_radians().tan();
                (1.0 + far * far).powi(-2)
            } else {
                f32::from(u8::from(off.iter().all(|side| side.abs() < 6.0)))
            };
            let light = image.light_at([x, y]).expect("light in the picture");
            sum = std::array::from_fn(|channel| sum[channel] + weight * light[channel]);
            weights += weight;
            if view == 4 {
                rows[y as usize] += luminance(light);
            }
        }
        seen[view] = sum.map(|channel| channel / weights);
    })?;
    let [sky, lying, standing, roofed, _] = seen;
    // The horizon is in the middle. The sky six lines above it is well clear of the ground.
    let middle = SIDE as usize / 2;
    let line = rows[middle - 6..middle + 6]
        .iter()
        .fold(0.0_f32, |most, row| most.max(*row))
        / rows[middle - 6];
    Ok(Seen {
        sky,
        lying,
        standing,
        roofed,
        line,
    })
}

/// The clouds are drawn with the light of the Sun as it stands in each picture, so a deck that the Sun
/// sets behind loses its light evenly.
fn dusk_falls_evenly() -> Outcome {
    let game = Game::new("Dusk")
        .look(Bounce::Off.look())
        .scene(|scene: &mut Scene| {
            scene.sky(Sky::clear().sun(0.0, 160.0));
            scene.ground(Ground::flat());
            scene.camera(Camera3d::looking_at([0.0, 2.0, 0.0], [0.0, 30.0, -20.0]));
            scene.weather(Weather::overcast());
            scene.each_frame(|mut sky: Screen<'_, Sky>, frame: Frame| {
                sky.sun_height = -0.6 * frame.seconds();
            });
        });
    let mut before = 0.0_f32;
    let mut first = 0.0;
    pictures(game, Bounce::Off, 150, |frame, image| {
        let light: f32 = (0..SIDE * SIDE)
            .step_by(7)
            .map(|at| luminance(image.light_at([at % SIDE, at / SIDE]).expect("light")))
            .sum();
        // The clouds fill in over the first pictures.
        if frame > 40 {
            assert!(
                (0.95..1.01).contains(&(light / before)),
                "picture {frame} has {} of the light of the one before",
                light / before
            );
        }
        if frame == 40 {
            first = light;
        }
        before = light;
    })?;
    assert!(before < 0.8 * first, "the Sun set: {first} became {before}");
    Ok(())
}

/// The light on the ground follows a deck as it thickens. Without bounced light it comes from the sky
/// overlay, which does not wait for its next steady refresh, and with it from probes that follow the
/// overlay.
pub(super) fn check_a_turn() -> Outcome {
    closes_evenly(Bounce::Off)?;
    closes_evenly(Bounce::Shader)
}

fn closes_evenly(bounce: Bounce) -> Outcome {
    let game = Game::new("Closing")
        .look(bounce.look())
        .scene(|scene: &mut Scene| {
            scene.sky(Sky::clear().sun(35.0, 160.0));
            scene.ground(Ground::flat().material(Material::matte(Color::hex(0x00c0_c0c0))));
            scene.camera(Camera3d::looking_at([0.0, 3.0, 0.0], [0.0, 0.0, -4.0]).fov(20.0));
            scene.weather(Weather::overcast());
            scene.rules(|mut weather: ResMut<'_, Weather>| {
                weather.turn_to(Weather::storm(), seconds(3));
            });
        });
    let [mut first, mut before, mut least] = [0.0, 0.0, 1.0_f32];
    pictures(game, bounce, 190, |frame, image| {
        let light = luminance(image.light_at([SIDE / 2; 2]).expect("light"));
        // The light settles over the first pictures.
        if frame == 40 {
            first = light;
        } else if frame > 40 {
            least = least.min(light / before);
        }
        before = light;
    })?;
    assert!(
        before < 0.8 * first,
        "{bounce:?}: the sky closed: {first} became {before}"
    );
    assert!(
        least > 0.93,
        "{bounce:?}: picture after picture, one has {least} of the light of the one before"
    );
    Ok(())
}

/// A closed sky is one large lamp. A white card that lies under it is nearly as bright as the sky,
/// one that stands is about half as bright, and what the grass bounces is only what this sky gives it.
pub(super) fn check() -> Outcome {
    for (name, weather, sun, bounce) in [
        ("overcast", Weather::overcast(), 20.0, Bounce::Hardware),
        ("a storm", Weather::storm(), 50.0, Bounce::Off),
    ] {
        let seen = seen(weather, sun, bounce)?;
        let sky = luminance(seen.sky);
        let white = |card: [f32; 3]| luminance(card) / (CARD * sky);
        let [lying, standing, roofed] = [seen.lying, seen.standing, seen.roofed].map(white);
        assert!((0.8..1.15).contains(&lying), "{name}: lying {lying}");
        assert!(
            (0.4..0.65).contains(&standing),
            "{name}: standing {standing}"
        );
        // Only a ray finds the roof.
        let found = bounce != Bounce::Off;
        assert!(!found || roofed < 0.25, "{name}: roofed {roofed}");
        // The land goes into the haze under the deck, with no bright line between them.
        assert!(seen.line < 1.06, "{name}: a line of {}", seen.line);
        // Half of what a standing card sees is grass, which gives it a little green.
        for (card, most) in [(seen.lying, 1.25), (seen.standing, 1.4)] {
            let [red, green, blue] = card.map(|channel| channel / luminance(card));
            assert!(
                green < most * red && green < most * blue,
                "{name}: a grey card is {red}, {green}, {blue}"
            );
        }
    }
    dusk_falls_evenly()
}
