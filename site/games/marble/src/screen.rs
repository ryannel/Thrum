//! What the player sees and hears. Nothing here changes the world.

use crate::art;
use crate::rules::*;
use thrum::prelude::*;

const PAPER: Color = Color::hex(0xfff6e6);

#[derive(LocalActions)]
pub struct Menu {
    #[bind(Key::Escape, Pad::START)]
    open: Button,
}

pub fn look(scene: &mut Scene) {
    scene.accepts::<()>();
    scene.sky(Sky::clear().sun(32.0, 215.0).haze(0.08).over_clouds(-30.0));
    scene.camera(
        Camera3d::orbiting_my_character().look(Roll::LOOK).distance(7.5).height(0.9).damping(seconds(0.1)),
    );
    scene.each_frame(view);
    scene.each_frame(dress);
    scene.each_frame(hear);
    scene.each_frame(hum);
    scene.each_frame(status);
    scene.each_frame(menu);
}

fn speed(body: &Body3d) -> f32 {
    body.velocity().length().f32()
}

/// Turn with the course, and open up a little with speed.
fn view(
    balls: Query<(&Ball, &Body3d)>,
    run: Res<Run>,
    mut camera: Screen<Camera3d>,
    mut eased: Screen<Eased>,
    frame: Frame,
) {
    for (ball, body) in &balls {
        let share = (frame.dt() * 8.0).min(1.0);
        let fast = (speed(body) / 16.0).min(1.0);
        eased.fast += (fast - eased.fast) * share * 0.4;
        let down = if ball.lost { -55.0 } else { -17.0 };
        eased.pitch += (down - eased.pitch) * share * 0.6;
        // After the finish the view walks round the ball.
        let round = if run.done { 14.0 * frame.in_phase() } else { 0.0 };
        camera.yaw = ball.heading.f32() + round;
        camera.pitch = eased.pitch;
        camera.fov = 52.0 + 14.0 * eased.fast;
    }
}

/// What this screen eases from picture to picture.
struct Eased {
    fast: f32,
    pitch: f32,
    roll: f32,
}

impl Default for Eased {
    fn default() -> Self {
        Self { fast: 0.0, pitch: -17.0, roll: 0.0 }
    }
}

fn dress(
    markers: Query<(Entity, &Marker)>,
    wires: Query<Entity, With<Wire>>,
    bumps: Events<Bump>,
    plates: Query<&Plate>,
    run: Res<Run>,
    mut shown: Shown<Model>,
    frame: Frame,
) {
    let pulse = 0.5 + 0.5 * (frame.seconds() * 4.0).sin();
    for (entity, marker) in &markers {
        let mut model = shown.of(entity);
        if marker.0 <= run.reached {
            model.material(Material::glowing(Color::hex(0x1fae5c)).glow(0.45));
        } else {
            model.material(Material::glowing(Color::hex(0xff9a1f)).glow(0.1 + 0.4 * pulse));
        }
    }
    for post in bumps.read().filter_map(|bump| bump.post) {
        shown.of(post).flash(seconds(0.12));
    }
    let on = plates.iter().any(|plate| plate.pressed);
    for wire in &wires {
        let color = if on { Color::hex(0x3ddc84) } else { Color::hex(0xd64545) };
        shown.of(wire).material(Material::glowing(color));
    }
}

fn hear(
    bumps: Events<Bump>,
    plates: Events<PlateMoved>,
    reached: Events<Reached>,
    finished: Events<Finished>,
    fell: Events<Fell>,
    mut audio: Audio,
) {
    for bump in bumps.read() {
        let loud = (bump.speed.f32() / 10.0).clamp(0.08, 1.0);
        let takes = match bump.what {
            Stuff::Stone => [art::sounds::BUMP_1, art::sounds::BUMP_2, art::sounds::BUMP_3],
            Stuff::Wood => [art::sounds::CRATE_1, art::sounds::CRATE_2, art::sounds::CRATE_3],
            Stuff::Iron => [art::sounds::IRON; 3],
            Stuff::Rubber => [art::sounds::RUBBER; 3],
        };
        audio.play_any(&takes).at(bump.at).radius(60.0).volume(loud).pitch_between(0.9, 1.12).limit(6);
    }
    for plate in plates.read() {
        audio.play(if plate.0 { art::sounds::PLATE_ON } else { art::sounds::PLATE_OFF }).volume(0.7);
        audio.play(art::sounds::GATE).volume(0.7);
    }
    for _ in reached.read() {
        audio.play(art::sounds::CHECKPOINT).volume(0.7);
    }
    for _ in finished.read() {
        audio.play(art::sounds::FINISH);
    }
    for _ in fell.read() {
        audio.play(art::sounds::FALL).volume(0.6);
    }
}

/// The ball's own rumble, and the music.
fn hum(
    balls: Query<(Entity, &Ball, &Body3d)>,
    winds: Query<Entity, With<Wind>>,
    mut shown: Shown<Sound>,
    mut music: Screen<Music>,
    mut eased: Screen<Eased>,
    frame: Frame,
) {
    music.track = art::music::DRIFT;
    for (entity, ball, body) in &balls {
        let speed = (body.velocity() - body.floor_velocity()).length().f32();
        let wanted = if ball.grounded { (speed / 12.0).min(1.0) } else { 0.0 };
        eased.roll += (wanted - eased.roll) * (frame.dt() * 14.0).min(1.0);
        shown.of(entity).volume(eased.roll * 0.9).pitch(0.7 + 0.7 * eased.roll);
    }
    for wind in &winds {
        shown.of(wind).volume(0.05 + 0.6 * eased.fast * eased.fast).pitch(0.8 + 0.5 * eased.fast);
    }
}

pub fn time(ticks: u32) -> String {
    let hundredths = u64::from(ticks) * 100 / 60;
    format!("{}:{:02}.{:02}", hundredths / 6000, hundredths / 100 % 60, hundredths % 100)
}

fn status(
    mut ui: Ui,
    run: Res<Run>,
    best: Res<Best>,
    balls: Query<(&Pose3d, &Ball)>,
    plates: Query<&Plate>,
) {
    if run.done {
        return;
    }
    let dark = Style::new().color(PAPER).panel(Panel::Color(Color::rgba(0.01, 0.02, 0.05, 0.55)));
    ui.top_left(|ui| {
        ui.title(time(run.ticks)).style(dark.tabular());
        if best.ticks > 0 {
            ui.text(format!("Best {}", time(best.ticks))).style(dark.tabular());
        }
    });
    ui.top_right(|ui| {
        ui.text(format!("Checkpoint {} of 3", run.reached)).style(dark);
    });
    if !run.started {
        ui.bottom_center(|ui| {
            ui.text("Roll to the chequered flag").style(dark.align(Align::Center));
            ui.prompt(Roll::PUSH).caption("Roll");
            ui.prompt(Roll::BACK).caption("Last checkpoint");
        });
        return;
    }
    let Some((at, ball)) = balls.iter().next() else { return };
    let gate_open = plates.iter().any(|plate| plate.pressed);
    let z = at.position[2];
    let hint = if ball.lost {
        "Back to the last checkpoint"
    } else if run.reached == 3 && z > -76.0 && !gate_open {
        "Push the weight onto the plate to open the gate"
    } else if run.reached == 3 && z > -76.0 {
        "The gate is open"
    } else {
        return;
    };
    ui.bottom_center(|ui| {
        ui.text(hint).style(dark.align(Align::Center));
    });
}

fn menu(
    mut ui: Ui,
    input: MyInput<Menu>,
    mut open: Screen<bool>,
    mut request: Request,
    run: Res<Run>,
    best: Res<Best>,
    frame: Frame,
) {
    if run.done {
        *open = false;
        if frame.in_phase() < 1.6 {
            return;
        }
        ui.modal(if run.record { "A new best time" } else { "You made it" }, |ui| {
            ui.title(time(run.ticks));
            ui.text(format!("Best {}", time(best.ticks)));
            ui.text(match run.falls {
                0 => "Not one fall".to_string(),
                1 => "1 fall".to_string(),
                falls => format!("{falls} falls"),
            });
            if ui.button("Roll again").clicked() {
                request.scene(());
            }
        });
        return;
    }
    if input.open.pressed {
        *open = !*open;
    }
    if *open {
        ui.modal("Paused", |ui| {
            if ui.button("Resume").clicked() {
                *open = false;
            }
            if ui.button("Start over").clicked() {
                *open = false;
                request.scene(());
            }
        })
        .pausing();
    }
}
