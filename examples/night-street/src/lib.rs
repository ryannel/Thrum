//! The night street: a side-on street of tiles under a dark sky, lit only by its lamps. A
//! figure carrying an ember walks it from west to east; each lamp comes on as the figure
//! reaches it, with a halo that stays bright in the dark; a watchtower's beam sweeps across
//! the street; and lightning strikes once, lighting the whole street for a moment. Every
//! light is the SDK's: the scene's `lighting`, `Light2d` on entities, `Shown<Light2d>` for
//! the ember's flicker, `Screen<Lighting2d>` and `Draw2d::light` for the strike, and unlit
//! glowing sprites for the flames and halos.
//!
//! `--scene` picks another view of it: `Close` holds the camera on the second lamp, and `Lit`
//! and `Unlit` are the arms of RENDER-2D's light cost account, the street lit by a number of
//! lights spread over the view, and the same street not lit:
//!
//! ```sh
//! thrum run --scene 'Close(view: 0)'
//! thrum run --scene 'Lit(lights: 256)'
//! ```

/// The generated sprite catalog.
pub mod art;
pub mod rules;

use rules::{Close, Effects, Figure, LampLit, Lit, Storm, Street, Strike, Unlit};
use thrum::prelude::*;

pub use art::{
    figure::AIR, figure::REST, figure::WALK, glow::EMBER, glow::FLAME, halo::SOFT as HALO,
    tower::BOLT,
};

/// The sky between the houses, before the dark falls on it.
pub const SKY: Color = Color::rgb(0.2, 0.25, 0.42);
/// The night's ambient light, outside every lamp.
pub const NIGHT: Color = Color::NIGHT;
/// The ambient light at the height of a strike of lightning.
pub const FLASH: [f32; 3] = [0.5, 0.56, 0.78];
/// Seconds a strike takes to reach its height and then to fall back to the night.
pub const FLASH_RISE: f32 = 0.06;
/// Seconds a strike takes to fall back to the night.
pub const FLASH_FALL: f32 = 1.1;
/// The ember's light, before its flicker.
pub const EMBER_RADIUS: f32 = 2.6;
/// Where the ember is held, from the figure's middle.
pub const HAND: [f32; 2] = [0.36, -0.1];
/// The street's length, as the screen measures it.
pub const LENGTH: f32 = 54.0;
/// The street's camera height: the view's centre above the map's bottom.
pub const VIEW_MIDDLE: f32 = rules::VIEW[1] / 2.0;
/// The height of the cobbles' top, where rain splashes.
const STREET_TOP: f32 = 2.0;

/// Describe the game with every scene.
///
/// The SDK prepares a game's light pass once, when any of its scenes is lit, so a scene that
/// is not lit in a game that has a lit one still draws the light pass, with white light. The
/// cost account's arm that is not lit measures a game with no lighting at all: built with
/// `NIGHT_STREET_UNLIT` set, the game has only the `Unlit` scene.
pub fn game() -> Game {
    let game = Game::new("Night Street")
        .add(rules_module!(crate::rules))
        .tick_rate(30)
        .max_entities(1024)
        .content::<rules::StreetDef>("streets")
        .component::<rules::Flame>()
        .component::<rules::Spread>()
        .component::<rules::Lantern>();
    if option_env!("NIGHT_STREET_UNLIT").is_some() {
        game.scene(unlit)
    } else {
        game.scene(street)
            .scene(close)
            .scene(lit)
            .scene(unlit)
            .scene(effects)
    }
}

fn tiles<T: thrum::SceneType>(scene: &mut Scene<T>) {
    scene.background(SKY);
    scene.tiles(
        Tileset::new(art::STREET)
            .draws('#', art::street::COBBLES)
            .draws('B', art::street::BRICKS)
            .draws('w', art::street::WINDOW)
            .draws('s', art::street::SLATES),
    );
    scene.on_enter(rules::build_street);
    scene.rules(rules::walk);
    scene.each_frame(animate);
}

/// The night street as the figure walks it.
fn night<T: thrum::SceneType>(scene: &mut Scene<T>) {
    tiles(scene);
    scene.lighting(Lighting2d::ambient(NIGHT));
    scene.resource(Storm::default());
    scene.on_enter(rules::walk_lit);
    scene.rules((rules::light_lamps, rules::sweep, rules::storm));
    scene.each_frame(ember);
    scene.each_frame(lightning);
}

fn street(scene: &mut Scene<Street>) {
    night(scene);
    scene.each_frame(follow);
}

fn effects(scene: &mut Scene<Effects>) {
    night(scene);
    scene.each_frame(follow);
    scene.each_frame(weather_and_impacts);
}

/// Whether this screen's rain has begun.
#[derive(Default)]
struct Opened(bool);

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK frame hooks receive Screen and Events by value"
)]
fn weather_and_impacts(
    frame: Frame,
    camera: Screen<'_, Camera2d>,
    lit_events: Events<'_, LampLit>,
    mut opened: Screen<'_, Opened>,
    mut draw: Draw2d<'_>,
) {
    let t = frame.seconds();
    let [cx, cy] = camera.centre();
    let half = [rules::VIEW[0] / 2.0, VIEW_MIDDLE];
    // The scene opens in full rain: one burst fills the view, and the stream follows it down.
    if !opened.0 {
        opened.0 = true;
        draw.burst(art::effects::RAIN_FULL, vec2(cx, cy + 1.0));
    }
    // The wind swings the fall ten degrees east, then ten degrees west, easing in and out.
    let smooth = |x: f32| {
        let c = x.clamp(0.0, 1.0);
        c * c * (3.0 - 2.0 * c)
    };
    let east = smooth((t - 4.0) / 1.5) * (1.0 - smooth((t - 8.5) / 1.5));
    let west = smooth((t - 12.5) / 1.5) * (1.0 - smooth((t - 17.0) / 1.5));
    let slant = 10.0 * (east - west);
    // A streak is drawn turned, so new drops take the art nearest the wind's slant.
    let rain = if slant < -7.5 {
        art::effects::RAIN_W10
    } else if slant < -2.5 {
        art::effects::RAIN_W5
    } else if slant <= 2.5 {
        art::effects::RAIN_0
    } else if slant <= 7.5 {
        art::effects::RAIN_E5
    } else {
        art::effects::RAIN_E10
    };
    // Drops are born above the view's top edge, upwind by half of what they drift in falling.
    let slant = slant.to_radians();
    let above = half[1] + 2.7;
    let _ = draw
        .emit(rain, vec2(cx - slant.tan() * above, cy + above))
        .direction(slant - std::f32::consts::FRAC_PI_2)
        .key(1);
    let _ = draw.emit(art::effects::SPLASH, vec2(cx, STREET_TOP)).key(3);

    // Burst of glowing sparks on each of the three lamp hits.
    for event in lit_events.read() {
        draw.burst(art::effects::SPARKS, event.at);
    }

    // Fast mover crossing the view at 60 units a second with a continuous glowing tail.
    let cycle = 4.5_f32;
    let phase = t % cycle;
    let start = half[0] + 1.0;
    if phase < 2.0 * start / 60.0 {
        let x = cx - start + 60.0 * phase;
        let y = cy + 1.8;
        let _ = draw.emit(art::effects::TAIL, vec2(x, y)).key(2);
        let _ = draw
            .circle(vec2(x, y), 0.14)
            .color(Color::rgb(0.8, 0.98, 1.0))
            .glow(1.0)
            .unlit()
            .layer(6);
    }
}

fn close(scene: &mut Scene<Close>) {
    night(scene);
    scene.camera(Camera2d::exactly(10.0, 5.625).centered_on(vec2(rules::LAMPS[1], 4.3)));
}

fn cost_view<T: thrum::SceneType>(scene: &mut Scene<T>) {
    scene.camera(
        Camera2d::exactly(rules::VIEW[0], rules::VIEW[1]).centered_on(rules::cost_view_centre()),
    );
    scene.on_enter(rules::walk_plain);
}

fn lit(scene: &mut Scene<Lit>) {
    tiles(scene);
    cost_view(scene);
    scene.lighting(Lighting2d::ambient(NIGHT));
    scene.on_enter(rules::spread);
}

fn unlit(scene: &mut Scene<Unlit>) {
    tiles(scene);
    cost_view(scene);
}

/// The figure walks, hops and, at the street's end, stands.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn animate(figures: Query<'_, (Entity, &Figure)>, mut shown: Shown<'_, Sprite>) {
    for (entity, figure) in &figures {
        shown.of(entity).play(if !figure.on_street {
            AIR
        } else if figure.arrived {
            REST
        } else {
            WALK
        });
    }
}

/// The ember's flicker: a smooth wobble of its light's strength and reach, on the screen's
/// clock, and the ember itself, drawn in the figure's hand where this picture shows it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
pub fn ember(
    frame: Frame,
    figures: Query<'_, (Entity, &Pose2d), With<Figure>>,
    mut lights: Shown<'_, Light2d>,
    mut draw: Draw2d<'_>,
) {
    let flicker = flicker(frame.seconds());
    for (entity, pose) in &figures {
        let _ = lights
            .of(entity)
            .strength(flicker)
            .radius(EMBER_RADIUS * (0.94 + 0.06 * flicker));
        let [x, y] = pose.position;
        let _ = draw
            .sprite(EMBER, vec2(x + HAND[0], y + HAND[1]))
            .scale(0.85 + 0.15 * flicker)
            .unlit()
            .layer(3);
    }
}

/// The ember's strength at a moment of screen time: three slow waves, between about 0.8
/// and 1.2, with no step anywhere.
#[must_use]
pub fn flicker(seconds: f32) -> f32 {
    1.0 + 0.1 * (seconds * 11.0).sin()
        + 0.06 * (seconds * 23.7 + 1.3).sin()
        + 0.04 * (seconds * 41.3 + 0.4).sin()
}

/// How far a strike has raised the light, from 0 to 1, `since` seconds after it struck:
/// up smoothly in `FLASH_RISE`, then down smoothly to exactly nothing over `FLASH_FALL`.
#[must_use]
pub fn flash(since: f32) -> f32 {
    if since < 0.0 {
        0.0
    } else if since < FLASH_RISE {
        let t = since / FLASH_RISE;
        t * t * (3.0 - 2.0 * t)
    } else {
        let t = ((since - FLASH_RISE) / FLASH_FALL).min(1.0);
        let left = 1.0 - t;
        left * left * left
    }
}

/// The strike on this screen: when it began and where.
#[derive(Default)]
struct Lightning {
    since: Option<f32>,
    at: Vec2,
}

/// A strike raises this screen's ambient light to a pale blue and falls back to the night,
/// with one light at the bolt that belongs to no entity and the bolt itself, unlit.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn lightning(
    frame: Frame,
    strikes: Events<'_, Strike>,
    mut shown: Screen<'_, Lightning>,
    mut lighting: Screen<'_, Lighting2d>,
    mut draw: Draw2d<'_>,
) {
    let now = frame.seconds();
    for strike in strikes.read() {
        shown.since = Some(now);
        shown.at = strike.at;
    }
    let Some(since) = shown.since else {
        return;
    };
    let after = now - since;
    let height = flash(after);
    let night = [0.035, 0.055, 0.1];
    let [r, g, b] = [0, 1, 2].map(|c| night[c] + (FLASH[c] - night[c]) * height);
    lighting.ambient = Color::rgb(r, g, b);
    if after >= FLASH_RISE + FLASH_FALL {
        shown.since = None;
        lighting.ambient = NIGHT;
        return;
    }
    let at = shown.at;
    draw.light(
        Light2d::point(Color::rgb(0.7, 0.78, 1.0), 18).strength(num(2.0 * height)),
        at + vec2(0, 3),
    );
    let _ = draw
        .sprite(BOLT, at)
        .alpha((height * 1.6).min(1.0))
        .unlit()
        .layer(-1);
}

/// The street's camera follows the figure along the street, at a fixed height.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn follow(figures: Query<'_, &Pose2d, With<Figure>>, mut camera: Screen<'_, Camera2d>) {
    if let Some(pose) = figures.iter().next() {
        let half = rules::VIEW[0] / 2.0;
        let x = pose.position[0].clamp(half, LENGTH - half);
        *camera =
            Camera2d::exactly(rules::VIEW[0], rules::VIEW[1]).centered_on(vec2(x, VIEW_MIDDLE));
    }
}
