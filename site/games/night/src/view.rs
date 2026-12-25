//! What one player sees and hears. Nothing here changes the world.

use crate::art;
use crate::rules::house::{Flicker, Lock, meadow};
use crate::rules::thing::{Arm, Head, Lamp, Mood, Thing, Tread};
use crate::rules::*;
use thrum::prelude::*;

const CANDLE: Color = Color::hex(0xe0b060);
const FLAME: EffectAsset = EffectAsset::new("effects/flame");
const PALE: Color = Color::hex(0xb8b09e);

#[derive(Settings)]
#[label("Captions")]
pub struct Captions {
    #[toggle(default = true, label = "Describe sounds in words")]
    shown: bool,
}

// ---------------------------------------------------------------- the scenes

/// A moonlit night. The Moon stands opposite the Sun, so this one shines in from the west.
fn outside() -> Sky {
    Sky::night().sun(-32.0, 78.0)
}

pub fn title(scene: &mut Scene<Title>) {
    scene.sky(outside());
    scene.acoustics(Acoustics::hall().echo(0.35));
    scene.lens(Lens::clean().vignette(0.55).grain(0.25));
    scene.camera(Camera3d::looking_at([0.75, 1.15, -1.2], [-1.75, 1.5, -8.0]));
    scene.pause_menu(PauseMenu::new());
    scene.each_frame((flames, creature, creature_sounds, title_page, title_music));
    scene.each_frame(|mut lens: Screen<Lens>| lens.exposure = 0.7);
}

pub fn night(scene: &mut Scene<Night>) {
    scene.sky(outside());
    scene.acoustics(Acoustics::room().echo(0.6));
    scene.lens(Lens::clean().vignette(0.45).grain(0.2));
    scene.camera(Camera3d::eyes_of_my_character().look(Walk::LOOK).height(EYES.f32()));
    scene.pause_menu(PauseMenu::new().button("Give up the night", |mut request: Request| {
        request.scene(Title);
    }));
    scene.each_frame((eyes, lantern, flames, creature, locks));
    scene.each_frame((creature_sounds, house_sounds, night_music));
    scene.each_frame((hud, told, captions, caught, leaving));
}

pub fn morning(scene: &mut Scene<Morning>) {
    scene.sky(Sky::clear().sun(9.0, 128.0).haze(0.45));
    scene.ground(meadow());
    scene.camera(Camera3d::looking_at([1.2, 1.3, 11.5], [3.4, 2.4, 0.0]));
    scene.pause_menu(PauseMenu::new());
    scene.each_frame((flames, creature, morning_page));
    scene.each_frame(|mut music: Screen<Music>| {
        music.track = art::music::DAWN;
        music.fade = 2.0;
    });
}

// ------------------------------------------------------------------ the pages

fn title_page(mut ui: Ui, mut request: Request, mut options: Options) {
    ui.page("The Long Corridor", |ui| {
        ui.text("Three keys open the front door. Something else is walking the house tonight.");
        if ui.button("Light the lantern").clicked() {
            request.scene(Night { number: 1, before: Seconds::ZERO });
        }
        if ui.button("Options").clicked() {
            options.open();
        }
        ui.prompt(Walk::GO).caption("Walk");
        ui.prompt(Walk::RUN).caption("Run, and be heard");
        ui.prompt(Walk::REACH).caption("Use a door, take a key");
        ui.prompt(Walk::SHUTTER).caption("Shut the lantern, and be harder to see");
    });
}

fn morning_page(mut ui: Ui, morning: Res<Morning>, mut request: Request) {
    ui.page("Morning", |ui| {
        ui.text(match morning.nights {
            1 => "You were out before it found you.".into(),
            nights => format!("It took you {nights} nights."),
        });
        ui.time(morning.time.num().f32()).style(Style::new().size(Size::Banner).color(CANDLE));
        ui.text("It does not follow you into the light.");
        if ui.button("Go back in").clicked() {
            request.scene(Night { number: 1, before: Seconds::ZERO });
        }
        if ui.button("Title").clicked() {
            request.scene(Title);
        }
    });
}

// ---------------------------------------------------------------- the player

/// How this screen's player walks, for the bob of the view and the swing of the lantern.
#[derive(Default)]
struct Gait {
    /// Where you looked, in degrees, when you last could.
    looked: [f32; 2],
    last: Option<[f32; 3]>,
    phase: f32,
    pace: Spring,
    swing: Spring,
    lean: Spring,
    yaw: Option<f32>,
    raised: Spring,
}

fn eyes(
    me: Me,
    poses: Query<&Pose3d>,
    walk: MyInput<Walk>,
    hours: Phase<Hours>,
    mut gait: Screen<Gait>,
    mut camera: Screen<Camera3d>,
    frame: Frame,
) {
    let look = [degrees(walk.look.yaw), degrees(walk.look.pitch)];
    if !hours.is(Hours::Caught) {
        gait.looked = look;
    }
    // Caught, you cannot look away: what the hand turns since then is taken back, and the view lifts to its face.
    camera.yaw = FIRST_LOOK.f32() + gait.looked[0] - look[0];
    camera.pitch = if hours.is(Hours::Caught) { 6.0 - look[1] } else { 0.0 };
    camera.fov = 68.0;
    let Some(pose) = poses.get(me.character()) else { return };
    let last = gait.last.replace(pose.position).unwrap_or(pose.position);
    let far = (pose.position[0] - last[0]).hypot(pose.position[2] - last[2]);
    let speed = if frame.dt() > 0.0 && !pose.cut { (far / frame.dt()).min(5.0) } else { 0.0 };
    let pace = gait.pace.toward(speed, seconds(0.25), frame);
    // Half a turn is one step, so the bob comes twice as often as the sway.
    gait.phase += far * std::f32::consts::PI / if speed > 3.0 { 1.25 } else { 0.82 };
    let much = (pace / 2.1).min(1.5);
    let bob = (gait.phase * 2.0).cos() * 0.016 * much;
    let sway = gait.phase.sin() * 0.012 * much;
    camera.nudge(Kick::lift(bob).shift(sway).roll(-sway * 14.0));
}

/// The lantern hangs from its ring, so it swings behind a step and out of a turn.
fn lantern(
    me: Me,
    held: Query<(Entity, &Held)>,
    sleepers: Query<&Sleeper>,
    hours: Phase<Hours>,
    walk: MyInput<Walk>,
    mut gait: Screen<Gait>,
    mut shown: Shown<Model>,
    frame: Frame,
) {
    let yaw = degrees(walk.look.yaw).to_radians();
    let turned = yaw - gait.yaw.replace(yaw).unwrap_or(yaw);
    let turned = (turned + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    let rate = if frame.dt() > 0.0 { (turned / frame.dt()).clamp(-6.0, 6.0) } else { 0.0 };
    gait.swing.bounce = 0.55;
    gait.lean.bounce = 0.5;
    let much = (gait.pace.value() / 2.1).min(1.6);
    let side = gait.phase.sin() * 9.0 * much - rate * 7.0;
    let ahead = (gait.phase * 2.0).sin() * 5.0 * much - gait.pace.value() * 1.5;
    let roll = gait.swing.toward(side, seconds(0.35), frame);
    let pitch = gait.lean.toward(ahead, seconds(0.4), frame);
    let raised = gait.raised.toward(if hours.is(Hours::Walking) { 1.0 } else { 0.0 }, seconds(0.5), frame);
    let breath = (frame.seconds() * 1.3).sin() * 0.004;
    let place = [0.225 + gait.phase.sin() * 0.006 * much, -0.055 + breath - 0.35 * (1.0 - raised), -0.5];
    let lit = sleepers.get(me.character()).is_none_or(|sleeper| sleeper.lit);
    for (entity, held) in &held {
        let mut model = shown.of(entity);
        match held {
            Held::Lantern => {
                model.hold_at(place).turn([pitch, 0.0, roll]).sway(0.5);
            }
            Held::Hand => {
                let place = [place[0], place[1] + 0.04, place[2] + 0.012];
                model.hold_at(place).turn([pitch * 0.12, 0.0, roll * 0.12]).sway(0.5);
            }
            Held::Shutter if lit => model.hide(),
            Held::Shutter => {}
        }
    }
}

fn flames(
    small: Query<Entity, With<Flicker>>,
    mine: Query<(Entity, &Light3d, &Flame)>,
    mut shown: Shown<Light3d>,
    mut draw: Draw3d,
    frame: Frame,
) {
    let t = frame.seconds();
    let waver = |t: f32| (t * 7.3).sin() * 0.5 + (t * 12.7 + 1.0).sin() * 0.3 + (t * 23.1).sin() * 0.2;
    for (i, flame) in small.iter().enumerate() {
        shown.of(flame).strength(1.0 + 0.22 * waver(t + i as f32 * 5.0));
    }
    for (entity, light, flame) in &mine {
        shown.of(entity).strength(1.0 + 0.06 * waver(t * 0.8));
        if flame.burns && light.lumens > 100 {
            draw.emit(FLAME, Spot3d::on(entity, [0.0, -0.006, 0.0])).toward([0.0, 1.0, 0.0]);
        }
    }
}

/// A lock shines in the metal of its key once you have that key.
fn locks(locks: Query<(Entity, &Lock)>, found: Res<Found>, mut shown: Shown<Model>) {
    for (entity, Lock(kind)) in &locks {
        if found.has(*kind) {
            shown.of(entity).material(Material::glowing(kind.colour()).glow(0.6));
        }
    }
}

// ----------------------------------------------------------------- the thing

/// It sways over its feet, its arms hang and swing, and its head tips as it looks at you.
fn creature(
    things: Query<(Entity, &Thing, &Pose3d)>,
    arms: Query<(Entity, &Arm)>,
    heads: Query<Entity, With<Head>>,
    mut last: Screen<Option<([f32; 3], f32)>>,
    mut shown: Shown<Model>,
    frame: Frame,
) {
    let t = frame.seconds();
    for (entity, thing, pose) in &things {
        let (place, mut phase) = last.unwrap_or((pose.position, 0.0));
        let far = (pose.position[0] - place[0]).hypot(pose.position[2] - place[2]);
        phase += far.min(0.2) * std::f32::consts::PI / 0.85;
        *last = Some((pose.position, phase));
        let hunting = thing.mood.is_red();
        let mut body = shown.of(entity);
        body.turn_z(phase.sin() * 0.05 + (t * 0.7).sin() * 0.015);
        body.turn_x(if hunting { -0.13 } else { -0.03 });
        let bob = (phase * 2.0).cos().abs() * 0.03;
        body.offset([0.0, if thing.mood == Mood::Stooping { -0.24 } else { bob }, 0.0]);
        for (arm, Arm(side)) in &arms {
            let side = side.f32();
            let reach = if hunting { 1.15 + (t * 9.0 + side).sin() * 0.06 } else { 0.12 + side * phase.sin() * 0.22 };
            // The right hand holds the lamp out.
            shown.of(arm).turn_x(if side < 0.0 { 0.55 } else { reach });
        }
        for head in &heads {
            let mut head = shown.of(head);
            head.turn_z(if hunting { (t * 21.0).sin() * 0.07 } else { (t * 0.9).sin() * 0.16 });
        }
    }
}

fn creature_sounds(treads: Events<Tread>, lamps: Query<(Entity, &Light3d), With<Lamp>>, mut shown: Shown<Light3d>, mut audio: Audio, frame: Frame) {
    const HEAVY: [SoundAsset; 3] = [art::sounds::HEAVY_1, art::sounds::HEAVY_2, art::sounds::HEAVY_3];
    for tread in treads.read() {
        let volume = if tread.running { 2.0 } else { 1.6 };
        audio.play_any(&HEAVY).at(tread.at).radius(40.0).volume(volume).pitch_between(0.92, 1.06);
    }
    for (lamp, _) in &lamps {
        let t = frame.seconds();
        shown.of(lamp).strength(1.0 + 0.12 * (t * 5.1).sin() * (t * 1.7).sin());
    }
}

// ------------------------------------------------------------------- sounds

fn house_sounds(footfalls: Events<Footfall>, happened: Events<Happened>, mut audio: Audio, mut camera: Screen<Camera3d>, mut lens: Screen<Lens>, mut rumble: Rumble) {
    const STEPS: [SoundAsset; 4] = [art::sounds::STEP_1, art::sounds::STEP_2, art::sounds::STEP_3, art::sounds::STEP_4];
    for step in footfalls.read() {
        audio.play_any(&STEPS).volume(if step.running { 0.55 } else { 0.22 }).pitch_between(0.92, 1.08);
    }
    for thing in happened.read() {
        match thing {
            Happened::DoorOpened(at) => {
                audio.play(art::sounds::DOOR_OPEN).at(*at).radius(20.0).volume(0.8).pitch_between(0.9, 1.1);
            }
            Happened::DoorClosed(at) => {
                audio.play(art::sounds::DOOR_CLOSE).at(*at).radius(20.0).volume(0.8).pitch_between(0.95, 1.05);
            }
            Happened::DoorPounded(at) => {
                audio.play(art::sounds::POUND).at(*at).radius(30.0).muffled(0.1).pitch_between(0.9, 1.05);
                camera.shake(0.015);
            }
            Happened::Locked(at) => {
                audio.play(art::sounds::RATTLE).at(*at).radius(14.0);
            }
            Happened::Took(_) => {
                audio.play(art::sounds::KEY).volume(0.7);
                rumble.pulse(0.25, 0.12);
            }
            Happened::Unlocked(_) => {
                audio.play(art::sounds::UNLOCK);
            }
            Happened::Shutter(_) => {
                audio.play(art::sounds::SHUTTER).volume(0.5);
            }
            Happened::Noticed(at) => {
                audio.play(art::sounds::SHRIEK).at(*at).radius(60.0).muffled(0.0);
                camera.shake(0.03);
                rumble.pulse(0.6, 0.5);
            }
            Happened::LostYou(at) => {
                audio.play(art::sounds::GROWL).at(*at).radius(30.0);
            }
            Happened::Caught => {
                audio.play(art::sounds::CAUGHT);
                camera.shake(0.12);
                lens.flash(1.2, seconds(0.25));
                rumble.pulse(1.0, 0.9);
            }
            Happened::Read => {}
        }
    }
}

fn title_music(mut music: Screen<Music>) {
    music.track = art::music::NIGHT;
    music.layer(art::music::night::NEAR, 0.0);
    music.layer(art::music::night::HUNT, 0.0);
}

/// The heart beats louder the nearer it is, and the strings come in when it comes for you.
fn night_music(me: Me, poses: Query<&Pose3d>, things: Query<(&Thing, &Pose3d)>, hours: Phase<Hours>, mut music: Screen<Music>) {
    music.track = art::music::NIGHT;
    music.fade = 0.6;
    music.layer(art::music::night::CALM, 0.3);
    let (mut near, mut hunt) = (0.0_f32, 0.0_f32);
    if let Some(you) = poses.get(me.character())
        && hours.is(Hours::Walking)
    {
        for (thing, at) in &things {
            let away = (at.position[0] - you.position[0]).hypot(at.position[2] - you.position[2]);
            near = near.max(((9.0 - away) / 6.0).clamp(0.0, 1.0));
            if matches!(thing.mood, Mood::Rising | Mood::Hunting) {
                (near, hunt) = (1.0, 1.0);
            } else if thing.mood == Mood::Searching {
                hunt = hunt.max(0.35);
            }
        }
    }
    music.layer(art::music::night::NEAR, (near * 10.0).round() / 10.0);
    music.layer(art::music::night::HUNT, hunt);
}

// ----------------------------------------------------------------- the words

fn hud(
    mut ui: Ui,
    me: Me,
    sleepers: Query<&Sleeper>,
    usables: Query<&Usable>,
    doors: Query<&Door>,
    found: Res<Found>,
    hours: Phase<Hours>,
) {
    if !hours.is(Hours::Walking) {
        return;
    }
    let bare = Style::new().panel(Panel::None);
    ui.top_left(|ui| {
        for kind in KeyKind::ALL {
            let has = found.has(kind);
            let style = bare.color(if has { kind.colour() } else { PALE }).alpha(if has { 1.0 } else { 0.4 });
            ui.text(if has { kind.name().to_owned() } else { format!("No {}", kind.name().to_lowercase()) }).style(style);
        }
    });
    let Some(sleeper) = sleepers.get(me.character()) else { return };
    let sees = sleeper.sees.and_then(|entity| usables.get(entity).map(|usable| (entity, usable)));
    ui.center(|ui| ui.text("·").style(bare.alpha(if sees.is_some() { 1.0 } else { 0.35 }).size(Size::Title)));
    if let Some((entity, usable)) = sees {
        let words = match usable {
            Usable::Door if doors.get(entity).is_some_and(|door| door.wanted) => "Shut the door".to_owned(),
            Usable::Door => "Open the door".to_owned(),
            Usable::FrontDoor if found.count() == 3 => "Unlock the front door".to_owned(),
            Usable::FrontDoor => format!("Try the front door ({} of 3 keys)", found.count()),
            Usable::Key(kind) => format!("Take the {}", kind.name().to_lowercase()),
            Usable::Letter => "Read the letter".to_owned(),
        };
        ui.bottom_center(|ui| ui.prompt(Walk::REACH).caption(words));
    }
}

/// A line that stands for a while and fades.
#[derive(Default)]
struct Line {
    words: String,
    until: f32,
}

impl Line {
    fn say(&mut self, words: impl Into<String>, until: f32) {
        self.words = words.into();
        self.until = until;
    }

    fn alpha(&self, now: f32) -> f32 {
        ((self.until - now) / 0.6).clamp(0.0, 1.0)
    }
}

/// What the player is told: where to go, what they took, what a letter says.
#[derive(Default)]
struct Told(Line);

fn told(
    mut ui: Ui,
    night: Res<Night>,
    found: Res<Found>,
    hours: Phase<Hours>,
    happened: Events<Happened>,
    mut told: Screen<Told>,
    frame: Frame,
) {
    let now = frame.in_scene();
    let line = &mut told.0;
    if now < 0.4 {
        line.say(
            match night.number {
                1 => "You wake in the dark. The front door is at the end of the corridor.".to_owned(),
                number => format!("Night {number}. The doors are shut again, and your pocket is empty."),
            },
            6.0,
        );
    }
    for thing in happened.read() {
        match thing {
            Happened::Took(kind) => {
                let more = ["Now the front door.", "One more.", "Two more."][(3 - found.count()).clamp(0, 2) as usize];
                line.say(format!("The {}. {more}", kind.name().to_lowercase()), now + 3.5);
            }
            Happened::Locked(_) => line.say(format!("Three locks. You have {} of the keys.", found.count()), now + 3.5),
            Happened::Read => line.say(
                "\"It follows light. Shut the lantern when it comes, and shut the doors behind you: it has to stop for a door.\"",
                now + 9.0,
            ),
            _ => {}
        }
    }
    let alpha = line.alpha(now);
    if alpha > 0.0 && hours.is(Hours::Walking) {
        let style = Style::new().panel(Panel::None).size(Size::Large).alpha(alpha);
        ui.top_center(|ui| ui.text(&*line.words).style(style));
    }
}

/// Sounds in words, for a player who cannot hear them.
#[derive(Default)]
struct Caption(Line);

fn captions(
    mut ui: Ui,
    happened: Events<Happened>,
    treads: Events<Tread>,
    camera: Screen<Camera3d>,
    captions: Screen<Captions>,
    mut caption: Screen<Caption>,
    frame: Frame,
) {
    let now = frame.in_scene();
    let line = &mut caption.0;
    if now < 0.1 {
        line.until = 0.0;
    }
    for tread in treads.read() {
        let ([x, _, z], [tx, _, tz]) = (camera.eye(), tread.at.f32());
        let away = (tx - x).hypot(tz - z);
        if away < 11.0 && now > line.until - 1.2 {
            line.say(if away < 5.0 { "[heavy steps, close]" } else { "[heavy steps]" }, now + 1.6);
        }
    }
    for thing in happened.read() {
        match thing {
            Happened::Noticed(_) => line.say("[a shriek: it has seen you]", now + 2.5),
            Happened::LostYou(_) => line.say("[a growl: it has lost you]", now + 2.5),
            Happened::DoorPounded(_) => line.say("[something beats on a door]", now + 2.0),
            Happened::Caught => line.until = 0.0,
            _ => {}
        }
    }
    let alpha = line.alpha(now);
    if captions.shown && alpha > 0.0 {
        let style = Style::new().panel(Panel::None).color(PALE).alpha(alpha * 0.8);
        ui.bottom_right(|ui| ui.text(&*line.words).style(style));
    }
}

fn caught(mut ui: Ui, hours: Phase<Hours>, night: Res<Night>, mut lens: Screen<Lens>, mut camera: Screen<Camera3d>, frame: Frame) {
    if !hours.is(Hours::Caught) {
        lens.exposure = 0.0;
        return;
    }
    let t = frame.in_phase();
    camera.fov = 68.0 - 14.0 * (t * 2.0).min(1.0);
    lens.exposure = -14.0 * ((t - 0.9) / 0.5).clamp(0.0, 1.0);
    if t > 1.5 {
        let line = Style::new().alpha(((t - 1.5) * 2.0).min(1.0)).color(PALE);
        ui.center(|ui| {
            ui.banner(format!("Night {}", night.number + 1)).style(line);
            ui.text("It has carried you back to bed.").style(line.panel(Panel::None));
        });
    }
}

/// The front door lets the morning in.
fn leaving(
    hours: Phase<Hours>,
    walk: MyInput<Walk>,
    mut lens: Screen<Lens>,
    mut camera: Screen<Camera3d>,
    mut sky: Screen<Sky>,
    frame: Frame,
) {
    if !hours.is(Hours::Leaving) {
        return;
    }
    let t = frame.in_phase();
    // The look is the player's own, so the camera turns by what is missing from it to the door behind, at 180.
    let looks = degrees(walk.look.yaw) + FIRST_LOOK.f32();
    let missing = (180.0 - looks + 180.0).rem_euclid(360.0) - 180.0;
    let ease = (t / 0.8).clamp(0.0, 1.0);
    camera.yaw = FIRST_LOOK.f32() + missing * ease * ease * (3.0 - 2.0 * ease);
    camera.pitch = -degrees(walk.look.pitch) * ease;
    *sky = Sky::clear().sun(9.0, 150.0).haze(0.45);
    lens.exposure = 5.0 * ((t - 1.3) / 1.2).clamp(0.0, 1.0).powi(2);
}

/// An angle in degrees, from -180 to 180.
fn degrees(angle: Angle) -> f32 {
    f32::atan2(angle.sin().f32(), angle.cos().f32()).to_degrees()
}
