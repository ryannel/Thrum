//! What a test's game sounded like, told without a loudspeaker.

use std::f32::consts::TAU;

use thrum::prelude::*;

const VOICE: SoundAsset = SoundAsset::new("sounds/voice");
const DOOR: SoundAsset = SoundAsset::new("sounds/door");
const BELL: SoundAsset = SoundAsset::new("sounds/bell");
const CRASH: SoundAsset = SoundAsset::new("sounds/crash");
const RAIN: SoundAsset = SoundAsset::new("sounds/rain");

/// A cooked mono sound of so many seconds, from its sample at each.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a test's own numbers"
)]
fn cooked(name: &str, long: f32, at: impl Fn(f32) -> f32) -> (String, Vec<u8>) {
    let frames = (long * 48_000.0) as u32;
    let mut bytes = b"THRSOUND".to_vec();
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend([1, 0]);
    bytes.extend(48_000_u32.to_le_bytes());
    bytes.extend(frames.to_le_bytes());
    bytes.extend(u32::MAX.to_le_bytes());
    bytes.extend((u64::from(frames) * 2).to_le_bytes());
    for frame in 0..frames {
        let sample = at(frame as f32 / 48_000.0).clamp(-1.0, 1.0) * 32_767.0;
        bytes.extend((sample as i16).to_le_bytes());
    }
    (name.to_owned(), bytes)
}

/// Forty tones over the middle of hearing, which is much like rain.
fn rain(at: f32) -> f32 {
    let tones = (0..40_u8).map(|nth| {
        let nth = f32::from(nth);
        (TAU * (200.0 + (nth * 137.0) % 5000.0).floor() * at + nth * nth).sin()
    });
    tones.sum::<f32>() / 40.0
}

fn tone(hz: f32) -> impl Fn(f32) -> f32 {
    move |at| 0.5 * (TAU * hz * at).sin()
}

#[derive(Component)]
struct Hinge;

/// A room with four things wrong in its sound, seen from 1.6 m up and looking along -z.
fn night(scene: &mut Scene) {
    scene.camera(Camera3d::looking_at([0.0, 1.6, 0.0], [0.0, 1.6, -1.0]));
    scene.on_enter(|mut entities: Entities<'_>| {
        entities.spawn((Transform3d::at(3, 1, -1), Hinge));
        entities.spawn((
            Transform3d::at(0, 3, -2),
            Sound::looping(RAIN).everywhere().volume(0.8),
        ));
    });
    let mut picture = 0;
    scene.each_frame(move |mut audio: Audio<'_>| {
        picture += 1;
        match picture {
            30 => {
                audio.play(VOICE).volume(0.03);
            }
            // The hinge is at x = 3.
            60 => {
                audio.play(DOOR).at(vec3(-3, 1, -1));
            }
            90 => {
                audio.play(BELL).at(vec3(0, 1, -40)).radius(12.0);
            }
            120 => {
                for _ in 0..3 {
                    audio.play(CRASH);
                }
            }
            _ => {}
        }
    });
}

fn products() -> Vec<(String, Vec<u8>)> {
    vec![
        cooked("sounds/voice", 0.4, tone(900.0)),
        cooked("sounds/door", 0.3, tone(500.0)),
        cooked("sounds/bell", 0.4, tone(2000.0)),
        cooked("sounds/crash", 0.3, tone(1500.0)),
        cooked("sounds/rain", 2.0, rain),
        cooked("sounds/step", 0.1, tone(300.0)),
    ]
}

/// A voice that the rain drowns, a door on the wrong side, a bell out of reach and a crash that
/// clips: the report names each, with the line that played it.
#[test]
fn a_report_finds_what_is_wrong_with_a_mix() -> Result {
    let mut game = Game::new("Night")
        .scene(night)
        .component::<Hinge>()
        .test()?;
    game.__listen_to(products())?;
    game.step_for(seconds(3))?;
    let heard = game.heard();
    let told = heard.to_string();

    let voice = heard.of(VOICE);
    assert!(voice.times() == 1 && voice.came_through() < 0.2, "{told}");
    assert_eq!(voice.hidden_by(), Some("sounds/rain"));
    assert!(told.contains("HIDDEN by sounds/rain"), "{told}");

    assert!(heard.of(DOOR).side() < -0.3, "{told}");
    let door = told.lines().find(|line| line.contains("sounds/door"));
    let door = door.expect("the door is told");
    assert!(
        door.contains("to the left") && door.contains("tests/listen.rs:"),
        "{door}"
    );

    assert_eq!(heard.of(BELL).times(), 0);
    assert!(told.contains("sounds/bell: it was out of range"), "{told}");
    assert!(told.contains("40 off, ahead, and it carries 12"), "{told}");

    assert!(
        heard.clipped() > seconds(0) && told.contains("CLIPS"),
        "{told}"
    );
    assert!(told.contains("Loudest there: sounds/crash"), "{told}");
    assert!(
        told.contains("since the game started: sounds/step"),
        "{told}"
    );
    Ok(())
}

const LAMP: SoundAsset = SoundAsset::new("sounds/lamp");
const SILENT: SoundAsset = SoundAsset::new("sounds/silent");
const FIGHT: MusicAsset = MusicAsset::new("music/fight", &["calm", "hunt", "boss", "drums"]);

/// What was asked for and made no sound: a silent recording, a volume of 0, lamps that are too far
/// off, a layer of the music that is at 0 and a sound that is still on its way.
fn hush(scene: &mut Scene) {
    scene.camera(Camera3d::looking_at([0.0, 1.6, 0.0], [0.0, 1.6, -1.0]));
    scene.on_enter(|mut entities: Entities<'_>| {
        for far in [90, 60] {
            entities.spawn((
                Transform3d::at(far, 1.6, 0),
                Sound::looping(LAMP).radius(8.0),
            ));
        }
    });
    let mut picture = 0;
    scene.each_frame(move |mut audio: Audio<'_>, mut music: Screen<'_, Music>| {
        music.track = FIGHT;
        music.layer(MusicLayer::new("music/fight", 1), 0.0);
        picture += 1;
        if picture == 30 {
            audio.play(SILENT);
            audio.play(DOOR).volume(0.0);
            audio
                .play(CRASH)
                .at(vec3(0, 1, -300))
                .radius(900.0)
                .travels();
        }
    });
}

#[test]
fn whatever_was_asked_for_is_told_of_with_why_it_was_not_heard() -> Result {
    let mut products = products();
    products.push(cooked("sounds/lamp", 1.0, tone(700.0)));
    products.push(cooked("sounds/silent", 0.4, |_| 0.0));
    let fight = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/sound/music-fight.music"
    );
    let fight = std::fs::read(fight).expect("a cooked fixture");
    products.push(("music/fight.music".to_owned(), fight));
    let mut game = Game::new("Hush").scene(hush).test()?;
    game.__listen_to(products)?;
    game.step_for(seconds(1))?;
    let told = game.heard().to_string();
    for (sound, why) in [
        ("sounds/silent", "the recording is silent  ["),
        ("sounds/door", "its volume was 0  ["),
        (
            "sounds/lamp x2",
            "it was out of range. The nearest was 60 off, to the right, and it carries 8.0",
        ),
        ("music/fight: hunt", "its volume was 0"),
        ("sounds/crash", "it was still on its way. It was 300 off"),
    ] {
        let line = format!("  {sound}: {why}");
        assert!(told.contains(&line), "no {line:?} in\n{told}");
    }
    assert!(!told.contains("sounds/silent,"), "{told}");
    // Asked again, it says the same.
    assert_eq!(game.heard().to_string(), told);
    Ok(())
}

/// A game that is listened to for longer than a running one keeps is heard from its beginning.
#[test]
fn a_long_play_is_heard_from_its_beginning() -> Result {
    let mut game = Game::new("Long")
        .tick_rate(10)
        .scene(|scene: &mut Scene| {
            let mut picture = 0;
            scene.each_frame(move |mut audio: Audio<'_>| {
                picture += 1;
                if picture == 5 {
                    audio.play(BELL);
                }
            });
        })
        .test()?;
    game.__listen_to(vec![cooked("sounds/bell", 0.4, tone(2000.0))])?;
    game.step_for(seconds(130))?;
    let heard = game.heard();
    assert_eq!(heard.of(BELL).times(), 1, "{heard}");
    assert!(heard.to_string().starts_with("130.0 s at"), "{heard}");
    Ok(())
}

/// The same play sounds the same to the last bit, and asking again starts afresh.
#[test]
fn listening_again_hears_the_same() -> Result {
    let wav = |name: &str| {
        let scratch = thrum_test_support::Scratch::new("listen");
        let mut game = Game::new("Night")
            .scene(night)
            .component::<Hinge>()
            .test()?;
        game.step_for(seconds(0.2))?;
        game.__listen_to(products())?;
        game.step_for(seconds(1.5))?;
        let file = scratch.path().join(name);
        game.heard().save(&file)?;
        let bytes = std::fs::read(file).expect("the file was written");
        game.__listen_to(products())?;
        assert!(game.heard().loudness() <= -70.0);
        Result::Ok(bytes)
    };
    let (first, second) = (wav("a.wav")?, wav("b.wav")?);
    assert!(first == second && first.len() > 48_000 * 4);
    Ok(())
}

#[test]
fn a_game_without_cooked_sounds_says_what_to_do() -> Result {
    let mut game = Game::new("Quiet").scene(|_: &mut Scene| {}).test()?;
    let refused = game.listen().expect_err("there is nothing to hear");
    assert!(
        refused.to_string().contains("thrum check --cook"),
        "{refused}"
    );
    Ok(())
}

/// A tool that pauses a game and steps it hears the loops that a pause holds.
#[cfg(feature = "dev")]
#[test]
fn a_game_that_is_stepped_keeps_its_loops() -> Result {
    let mut game = Game::new("Night")
        .scene(night)
        .component::<Hinge>()
        .test()?;
    game.__listen_to(products())?;
    let mut link = super::frame_costs::Link::to(game);
    link.request(serde_json::json!({"request": "pause"}));
    let stepped = link.request(serde_json::json!({"request": "step", "ticks": 30}));
    assert!(stepped["error"].is_null(), "{stepped}");
    let heard = link.game.heard();
    assert!(heard.of(RAIN).loudness() > -40.0, "{heard}");
    let told = link.request(serde_json::json!({"request": "listen", "ticks": 30}));
    assert!(told["result"]["wav"].is_string(), "{told}");
    Ok(())
}

#[derive(Event)]
struct Landed;
#[derive(Event)]
struct Opened;
#[derive(Event)]
struct Spilled;

/// Somebody lands twice, a door opens three times and a cup is spilled.
fn happenings(
    tick: Tick,
    mut landed: Emit<'_, Landed>,
    mut opened: Emit<'_, Opened>,
    mut spilled: Emit<'_, Spilled>,
) {
    let now = |ticks: &[u64]| {
        ticks
            .iter()
            .any(|&at| tick.number() == Tick::test(at).number())
    };
    if now(&[10, 20]) {
        landed.send(Landed);
    }
    if now(&[12, 24, 36]) {
        opened.send(Opened);
    }
    if now(&[15]) {
        spilled.send(Spilled);
    }
}

/// An event that a frame function reads and plays nothing for is named, and one that none reads.
#[test]
fn an_event_that_nothing_is_played_for_is_named() -> Result {
    let mut game = Game::new("Room")
        .scene(|scene: &mut Scene| {
            scene.rules(happenings);
            scene.each_frame(
                |landed: Events<'_, Landed>, opened: Events<'_, Opened>, mut audio: Audio<'_>| {
                    for _ in landed.read() {
                        audio.play(DOOR);
                    }
                    let _forgotten = opened.read().len();
                },
            );
        })
        .test()?;
    game.__listen_to(products())?;
    game.step_for(seconds(1))?;
    let told = game.heard().to_string();
    assert!(
        told.contains("no frame function played a sound for them: Opened x3, Spilled\n"),
        "{told}"
    );
    Ok(())
}

/// One sound by itself: nothing else is in the file, and what the distance, the volume and the wall
/// take of it is told.
#[cfg(feature = "dev")]
#[test]
fn one_sound_is_heard_by_itself_with_what_takes_from_it() -> Result {
    let mut game = Game::new("Lamps")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0, 1.6, 0.0], [0.0, 1.6, -1.0]));
            scene.on_enter(|mut entities: Entities<'_>| {
                entities.spawn((Transform3d::at(0, 3, -2), Sound::looping(RAIN).everywhere()));
            });
            let mut picture = 0;
            scene.each_frame(move |mut audio: Audio<'_>| {
                picture += 1;
                if picture == 40 {
                    let bell = audio.play(BELL).at(vec3(0, 1.6, -5)).radius(10.0);
                    bell.volume(0.5).muffled(0.5);
                }
            });
        })
        .test()?;
    game.__listen_to(products())?;
    let mut link = super::frame_costs::Link::to(game);
    link.request(serde_json::json!({"request": "pause"}));
    link.request(serde_json::json!({"request": "step", "ticks": 30}));
    let wrong = link.request(serde_json::json!({"request": "listen_to", "sound": "sounds/bel"}));
    let why = wrong["error"].to_string();
    assert!(why.contains("sounds/bell"), "{wrong}");
    link.request(serde_json::json!({"request": "listen_to", "sound": "sounds/bell"}));
    link.request(serde_json::json!({"request": "step", "ticks": 60}));
    let heard = link.game.heard();
    let told = heard.to_string();
    assert!(told.starts_with("sounds/bell by itself"), "{told}");
    assert!(!told.contains("sounds/rain all"), "{told}");
    // Half of its volume is 6 dB and half of its radius 12. Half a wall takes 4, and treble.
    assert!(
        told.contains("its volume takes 6 dB, its distance takes 12 dB, the walls between take"),
        "{told}"
    );
    assert!(
        told.contains("Silent from"),
        "the rain is not in it: {told}"
    );
    let answer = link.request(serde_json::json!({"request": "listen", "ticks": 60, "only": true}));
    assert!(answer["result"]["wav"].is_string(), "{answer}");
    // And after that all of them again, from the beginning.
    let all = link.game.heard().to_string();
    assert!(all.contains("sounds/rain all the time"), "{all}");
    Ok(())
}
