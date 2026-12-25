//! The window: the model under a sky, turned with the mouse, with the time of day and the clip to
//! choose.

use crate::{
    CLAY, GROUND,
    rules::{Beside, Whole},
    subject,
};
use thrum::prelude::*;

/// How wide the list at the left is, in points.
const LIST: f32 = 300.0;

/// How the model is looked at, which only this screen knows.
struct View {
    /// Round the model from its front, up from the level, in degrees, and how many times its size
    /// away.
    round: f32,
    up: f32,
    away: f32,
    /// The hour of the day, from 0 to 24.
    hour: f32,
    lamp: bool,
    clay: bool,
    person: bool,
    /// The clip that plays, or none for the pose of the file.
    clip: Option<usize>,
    speed: f32,
    turns: bool,
    /// Where the pointer was in the last picture while it drags.
    held: Option<[f32; 2]>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            round: 35.0,
            up: 12.0,
            away: 2.2,
            hour: 12.0,
            lamp: false,
            clay: false,
            person: true,
            clip: None,
            speed: 1.0,
            turns: false,
            held: None,
        }
    }
}

#[derive(LocalActions)]
struct Hold {
    #[bind(Mouse::LEFT)]
    turn: Button,
    #[bind(Keys::ARROWS, Pad::RIGHT_STICK)]
    round: Stick,
    #[bind(Mouse::wheel(), Touch::pinch(), Keys::W_S, Pad::LEFT_STICK_Y)]
    #[zoom(0.1..=20.0)]
    nearer: Zoom,
}

pub fn screen(scene: &mut Scene) {
    scene.sky(Sky::clear().land(GROUND));
    scene.ground(Ground::flat().material(GROUND));
    scene.camera(Camera3d::default());
    scene.each_frame(look_round);
    scene.each_frame(choose);
    scene.each_frame(dress);
}

fn look_round(
    hold: MyInput<Hold>,
    pointer: Pointer,
    frame: Frame,
    mut view: Screen<View>,
    mut camera: Screen<Camera3d>,
) {
    let subject = subject();
    let at = pointer.position();
    if hold.turn.pressed && at[0] > LIST * 2.0 {
        view.held = Some(at);
    } else if !hold.turn.held {
        view.held = None;
    }
    if let Some(from) = view.held {
        view.round -= (at[0] - from[0]) * 0.3;
        view.up += (at[1] - from[1]) * 0.3;
        view.held = Some(at);
    }
    let push = hold.round;
    view.round += push.x.f32() * 90.0 * frame.dt();
    view.up += push.y.f32() * 60.0 * frame.dt();
    if view.turns {
        view.round += 30.0 * frame.dt();
    }
    view.up = view.up.clamp(-20.0, 89.0);
    let away = (view.away / hold.nearer.times().f32()).clamp(0.3, 60.0);
    let size: [f32; 3] = std::array::from_fn(|axis| subject.high[axis] - subject.low[axis]);
    let whole = size
        .iter()
        .map(|side| side * side)
        .sum::<f32>()
        .sqrt()
        .max(0.01);
    let middle = [
        0.0,
        (subject.low[1] + subject.high[1]) / 2.0 + subject.at[1],
        0.0,
    ];
    let (round, up) = (view.round.to_radians(), view.up.to_radians());
    // The front of the model is at -z once it is turned.
    let way = [round.sin() * up.cos(), up.sin(), -round.cos() * up.cos()];
    let mut eye: [f32; 3] =
        std::array::from_fn(|axis| middle[axis] + way[axis] * whole * away);
    eye[1] = eye[1].max(0.02);
    *camera = Camera3d::looking_at(eye, middle).fov(30.0);
    camera.near = (whole * 0.02).clamp(0.005, 0.1);
}

fn choose(mut ui: Ui, mut view: Screen<View>) {
    let subject = subject();
    ui.top_left(|ui| {
        ui.slider("Hour", &mut view.hour, 0.0..=24.0).step(0.25);
        ui.slider("Distance", &mut view.away, 0.5..=60.0).step(0.1);
        ui.toggle("Lamp", &mut view.lamp);
        ui.toggle("Clay", &mut view.clay);
        ui.toggle("Somebody beside it", &mut view.person);
        ui.toggle("Turn by itself", &mut view.turns);
        if !subject.clips.is_empty() {
            ui.slider("Speed", &mut view.speed, 0.0..=2.0).step(0.1);
            if ui.button("At rest").enabled(view.clip.is_some()).clicked() {
                view.clip = None;
            }
            for (index, (clip, _)) in subject.clips.iter().enumerate() {
                let other = view.clip != Some(index);
                if ui.button(*clip).key(index).enabled(other).clicked() {
                    view.clip = Some(index);
                }
            }
        }
    });
    ui.bottom_right(|ui| {
        for note in &subject.notes {
            ui.text(note.clone()).style(Style::new().size(Size::Small));
        }
    });
}

fn dress(
    model: Single<Entity, With<Whole>>,
    beside: Query<Entity, With<Beside>>,
    view: Screen<View>,
    mut shown: Shown<Model>,
    mut sky: Screen<Sky>,
    mut draw: Draw3d,
) {
    let subject = subject();
    // The Sun is highest at noon, when it stands before the model and a little to its side.
    let day = ((view.hour - 6.0) / 12.0 * std::f32::consts::PI).sin();
    sky.sun_height = day * 62.0;
    sky.sun_bearing = 40.0 + (view.hour - 12.0) * 15.0;
    let mut look = shown.of(*model);
    look.turn_y(subject.turn.to_radians());
    look.offset(subject.at);
    if view.clay {
        look.material(CLAY);
    }
    if let Some(clip) = view.clip.and_then(|clip| subject.clips.get(clip)) {
        look.play(clip.1.speed(num(view.speed)));
    }
    if !view.person {
        for part in &beside {
            shown.of(part).hide();
        }
    }
    if view.lamp {
        let size = (subject.high[1] - subject.low[1]).max(0.3);
        let warm = Color::rgb(1.0, 0.78, 0.5);
        let at = vec3(size * 0.7, size * 1.1, -size * 0.8);
        draw.light(
            Light3d::point(warm, size * 6.0).lumens(800.0 * size * size),
            at,
        );
    }
}
