//! The sweep scene: a figure walks through a horde and swings a sweep about once a second. Its
//! effects are drawn with the SDK's sprite calls and keep no entity: the sweep is one picture
//! turned to the figure's heading and faded over its life, the figure squashes as it steps, a
//! burst of motes flies from each body the sweep removes, and a ring is drawn under the figure
//! and a mark over it.
//!
//! `--scene` picks another view of it: `Close` follows the figure from near, and `Plain`,
//! `Dressed` and `Drawn` are the three arms of the cost account, a packed crowd that bounces
//! inside the view with nothing dressed or drawn, every sprite dressed in every picture, and
//! every body drawn with no sprite of its own:
//!
//! ```sh
//! thrum run --scene 'Close(bodies: 2400)'
//! thrum run --scene 'Dressed(bodies: 10000)'
//! ```

/// The generated sprite catalog.
pub mod art;
pub mod rules;

use std::f32::consts::FRAC_PI_4;

use rules::{Body, Close, Drawn, Dressed, Fell, Figure, Plain, Sweep, Swung};
use thrum::prelude::*;

pub use art::{crowd::MARK, crowd::MOTE, ground::RING, sweep::ARC};

/// Seconds a sweep shows, from opaque to clear.
pub const SWEEP_LIFE: f32 = 0.4;
/// Seconds a mote flies.
pub const MOTE_LIFE: f32 = 0.55;
/// Motes in a burst.
pub const MOTES: usize = 12;
/// Seconds of one step, in which the figure squashes and recovers.
pub const STEP: f32 = 0.3;
/// Layers: the ring under the bodies (layer 0), the motes over them, the figure (layer 2)
/// over the motes, the sweep over the figure and the mark over all.
pub const UNDER: i32 = -1;
/// The layer of the motes, over the bodies and under the figure.
pub const AMONG: i32 = 1;
/// The layer of the sweep, over the bodies and the figure.
pub const OVER: i32 = 3;
/// The layer of the mark, over everything.
pub const TOP: i32 = 4;

/// The twelve directions a burst's motes fly, as unit vectors.
const SPREAD: [[f32; 2]; MOTES] = [
    [1.0, 0.0],
    [0.866, 0.5],
    [0.5, 0.866],
    [0.0, 1.0],
    [-0.5, 0.866],
    [-0.866, 0.5],
    [-1.0, 0.0],
    [-0.866, -0.5],
    [-0.5, -0.866],
    [0.0, -1.0],
    [0.5, -0.866],
    [0.866, -0.5],
];

/// Describe the game with every scene.
pub fn game() -> Game {
    Game::new("Sweep")
        .add(rules_module!(crate::rules))
        .tick_rate(30)
        .max_entities(10_240)
        .scene(sweep)
        .scene(close)
        .scene(plain)
        .scene(dressed)
        .scene(drawn)
}

fn play<T: thrum::SceneType>(scene: &mut Scene<T>) {
    scene.background(Color::rgb(0.05, 0.06, 0.045));
    scene.rules((rules::walk, rules::swing, rules::close_in, rules::replace));
    scene.each_frame(sweeps);
    scene.each_frame(bursts);
    scene.each_frame(squash);
    scene.each_frame(ring_and_mark);
}

fn sweep(scene: &mut Scene<Sweep>) {
    scene.camera(Camera2d::fit(42.0, 24.0));
    scene.on_enter(rules::populate_sweep);
    play(scene);
}

fn close(scene: &mut Scene<Close>) {
    scene.on_enter(rules::populate_close);
    scene.each_frame(follow);
    play(scene);
    scene.resource(rules::Hits::default());
    scene.rules(rules::tally);
    scene.each_frame(score);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn score(mut ui: Ui<'_>, hits: Res<'_, rules::Hits>) {
    ui.top_left(|ui| ui.text(format!("Hits {}", hits.0)));
}

fn packed<T: thrum::SceneType>(scene: &mut Scene<T>) {
    scene.background(Color::rgb(0.05, 0.06, 0.045));
    scene.camera(Camera2d::fit(80.0, 45.0));
    scene.rules(rules::drift);
}

fn plain(scene: &mut Scene<Plain>) {
    scene.on_enter(rules::populate_plain);
    packed(scene);
}

fn dressed(scene: &mut Scene<Dressed>) {
    scene.on_enter(rules::populate_dressed);
    scene.each_frame(dress_all);
    packed(scene);
}

fn drawn(scene: &mut Scene<Drawn>) {
    scene.on_enter(rules::populate_drawn);
    scene.each_frame(draw_all);
    packed(scene);
}

/// A sweep on screen: which heading, and when it began on the screen's clock.
#[derive(Clone, Copy)]
struct Swing {
    heading: u32,
    since: f32,
}

/// A burst of motes: where, and when it began.
#[derive(Clone, Copy)]
struct Burst {
    at: Vec2,
    since: f32,
}

/// The sweeps and bursts this screen is drawing.
#[derive(Default)]
struct Effects {
    sweeps: Vec<Swing>,
    bursts: Vec<Burst>,
}

/// The sweep follows the figure's shown pose, turned to the heading it was swung toward, and
/// grows see-through over its life.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn sweeps(
    frame: Frame,
    swung: Events<'_, Swung>,
    figures: Query<'_, &Pose2d, With<Figure>>,
    mut effects: Screen<'_, Effects>,
    mut draw: Draw2d<'_>,
) {
    let now = frame.seconds();
    for swing in swung.read() {
        effects.sweeps.push(Swing {
            heading: swing.heading,
            since: now,
        });
    }
    effects
        .sweeps
        .retain(|shown| now - shown.since < SWEEP_LIFE);
    let Some(figure) = figures.iter().next() else {
        return;
    };
    // The arc turns about the figure's middle, half a unit above its feet.
    let at = vec2(figure.position[0], figure.position[1] + 0.5);
    for shown in &effects.sweeps {
        #[expect(clippy::cast_precision_loss, reason = "a heading is below eight")]
        let turn = shown.heading as f32 * FRAC_PI_4;
        let life = ((now - shown.since) / SWEEP_LIFE).clamp(0.0, 1.0);
        let _ = draw
            .sprite(ARC, at)
            .turn(turn)
            .scale(0.9 + 0.2 * life)
            .alpha(1.0 - life)
            .layer(OVER);
    }
}

/// Twelve motes fly from each body the sweep removes, slow down and fade.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn bursts(
    frame: Frame,
    fell: Events<'_, Fell>,
    mut effects: Screen<'_, Effects>,
    mut draw: Draw2d<'_>,
) {
    let now = frame.seconds();
    for body in fell.read() {
        effects.bursts.push(Burst {
            at: body.at,
            since: now,
        });
    }
    effects.bursts.retain(|burst| now - burst.since < MOTE_LIFE);
    for burst in &effects.bursts {
        let life = ((now - burst.since) / MOTE_LIFE).clamp(0.0, 1.0);
        // Fast at first and easing out: the distance flown is 1.1 * (1 - (1 - life)^2).
        let flown = 1.1 * (1.0 - (1.0 - life) * (1.0 - life));
        for (index, [x, y]) in SPREAD.iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "a burst has twelve motes")]
            let wobble = 1.0 + 0.25 * ((index * 7) % 5) as f32 / 4.0;
            let place = burst.at + vec2(x * flown * wobble, y * flown * wobble);
            let _ = draw
                .sprite(MOTE, place)
                .scale(0.7 - 0.4 * life)
                .alpha(1.0 - life * life)
                .layer(AMONG);
        }
    }
}

/// The figure squashes wider and shorter about its feet as each step lands, then springs back.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn squash(frame: Frame, figures: Query<'_, (Entity, &Figure)>, mut shown: Shown<'_, Sprite>) {
    let phase = (frame.in_scene() % STEP) / STEP;
    // Down quickly in the first third of the step, back over the rest.
    let depth = if phase < 1.0 / 3.0 {
        phase * 3.0
    } else {
        (1.0 - phase) * 1.5
    };
    for (entity, figure) in &figures {
        let mut sprite = shown.of(entity);
        sprite.scale_xy(1.0 + 0.2 * depth, 1.0 - 0.2 * depth);
        sprite.flip_x(rules::HEADINGS[figure.heading as usize].x < Num::ZERO);
    }
}

/// A ring is drawn under the figure's feet and a mark over its head, at its shown pose.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn ring_and_mark(figures: Query<'_, &Pose2d, With<Figure>>, mut draw: Draw2d<'_>) {
    for pose in &figures {
        let [x, y] = pose.position;
        let _ = draw.sprite(RING, vec2(x, y)).layer(UNDER).alpha(0.9);
        let _ = draw.sprite(MARK, vec2(x, y + 1.8)).layer(TOP);
    }
}

/// The close view keeps the figure in the middle.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn follow(figures: Query<'_, Entity, With<Figure>>, mut camera: Screen<'_, Camera2d>) {
    if let Some(figure) = figures.iter().next() {
        *camera = Camera2d::fit(12.0, 6.75).following(figure);
    }
}

/// The dressed arm: every body's sprite is turned, mirrored on both axes, squashed and faded in
/// every picture.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn dress_all(frame: Frame, bodies: Query<'_, Entity, With<Body>>, mut shown: Shown<'_, Sprite>) {
    let turn = frame.seconds() * 0.5;
    for entity in &bodies {
        let mut sprite = shown.of(entity);
        sprite.turn(turn);
        sprite.flip_x(true);
        sprite.flip_y(true);
        sprite.scale_xy(1.25, 0.8);
        sprite.alpha(0.5);
    }
}

/// The drawn arm: a sprite at each body's shown pose, as the plain arm would draw it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn draw_all(bodies: Query<'_, &Pose2d, With<Body>>, mut draw: Draw2d<'_>) {
    for pose in &bodies {
        let [x, y] = pose.position;
        let _ = draw
            .sprite(art::crowd::SHAMBLER, vec2(x, y))
            .turn(pose.turn);
    }
}
