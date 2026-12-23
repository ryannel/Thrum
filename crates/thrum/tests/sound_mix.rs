//! Sound on a screen, heard through AUDIO's mix rendered to a buffer with no device.

use std::sync::{Arc, Mutex};

use thrum::prelude::*;
use thrum_test_support::Scratch;

const BEEP: SoundAsset = SoundAsset::new("sounds/beep");
const TICK: SoundAsset = SoundAsset::new("sounds/tick");
const HUM: SoundAsset = SoundAsset::new("sounds/hum");
const NIGHT: MusicAsset = MusicAsset::new("music/night", &[]);
const FIGHT: MusicAsset = MusicAsset::new("music/fight", &["calm", "hunt", "boss", "drums"]);
const HUNT: MusicLayer = MusicLayer::new("music/fight", 1);

/// The fixtures are cooked from tones: beep 440 Hz for 1 s, tick 1 kHz for 10 ms, hum 220 Hz,
/// and 1.75 s tracks whose layers are calm 300, hunt 500, boss 700 and drums 900 Hz; night is 350 Hz.
pub(super) fn products() -> Vec<(String, Vec<u8>)> {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sound");
    [
        ("sounds/beep", "sounds-beep.sound"),
        ("sounds/tick", "sounds-tick.sound"),
        ("sounds/hum", "sounds-hum.sound"),
        ("music/fight.music", "music-fight.music"),
        ("music/night.music", "music-night.music"),
    ]
    .into_iter()
    .map(|(name, file)| {
        (
            name.to_owned(),
            std::fs::read(folder.join(file)).expect("a cooked sound fixture"),
        )
    })
    .collect()
}

const RATE: f32 = 48_000.0;

/// The amplitude of one frequency in a channel, by Goertzel's filter.
pub(super) fn tone(samples: &[[f32; 2]], channel: usize, hz: f32) -> f32 {
    let w = 2.0 * std::f32::consts::PI * hz / RATE;
    let coefficient = 2.0 * w.cos();
    let (mut previous, mut before) = (0.0_f32, 0.0_f32);
    for frame in samples {
        let next = frame[channel] + coefficient * previous - before;
        before = previous;
        previous = next;
    }
    let power = previous * previous + before * before - coefficient * previous * before;
    2.0 * power.max(0.0).sqrt() / samples.len() as f32
}

pub(super) fn both(samples: &[[f32; 2]], hz: f32) -> f32 {
    tone(samples, 0, hz).max(tone(samples, 1, hz))
}

/// Draw this many pictures, one every 1/60 s, and pull the frames that time holds.
pub(super) fn play_for(game: &mut thrum::TestGame, pictures: u32) -> thrum::__Heard {
    let mut samples = Vec::new();
    let mut heard = thrum::__Heard::default();
    for _ in 0..pictures {
        game.screen()
            .advance(seconds(1.0 / 60.0))
            .expect("a picture");
        heard = game.screen().__listen(800);
        samples.extend_from_slice(&heard.samples);
    }
    heard.samples = samples;
    heard
}

#[derive(Event)]
struct Hit;

#[derive(Resource, Default)]
struct HitAt(u32);

#[expect(
    clippy::needless_pass_by_value,
    reason = "typed SDK rule parameters are passed by value"
)]
fn hit_on_tick(tick: Tick, at: Res<'_, HitAt>, mut hits: Emit<'_, Hit>) {
    if tick.number() == Tick::test(u64::from(at.0)).number() {
        hits.send(Hit);
    }
}

#[test]
fn an_event_sound_is_heard_once() -> Result {
    let mut game = Game::new("Hit")
        .resource(HitAt(3))
        .scene(|scene: &mut Scene| {
            scene.rules(hit_on_tick);
            scene.each_frame(|hits: Events<'_, Hit>, mut audio: Audio<'_>| {
                for _ in hits.read() {
                    audio.play(BEEP);
                }
            });
        })
        .test()?;
    game.screen().__mix(products());
    game.step_ticks(5)?;
    game.screen().advance(seconds(0.02))?;
    let heard = game.screen().__listen(4_800);
    assert_eq!(game.screen().sounds().len(), 1);
    assert_eq!(heard.started, 1);
    assert!(both(&heard.samples, 440.0) > 0.1, "the beep is heard");
    for _ in 0..5 {
        game.screen().advance(seconds(0.02))?;
    }
    let heard = game.screen().__listen(4_800);
    assert_eq!(game.screen().sounds().len(), 0);
    assert_eq!(heard.started, 1, "no picture plays the event again");
    Ok(())
}

/// The multiplayer harness has the prediction: the SDK's lib tests run with matches compiled in.
#[test]
fn a_predicted_event_sound_is_not_played_again_on_host_confirmation() {
    let Ok(fixture) = std::env::var("THRUM_SDK_MATCH_DEV_FIXTURE") else {
        panic!("THRUM_SDK_MATCH_DEV_FIXTURE: the sdk-match-dev-fixture setup script builds it");
    };
    let output = std::process::Command::new(fixture)
        .args([
            "--exact",
            "game::multiplayer::harness::tests::sound::a_predicted_hit_sound_plays_once_through_confirmation",
            "--nocapture",
        ])
        .output()
        .expect("run the SDK's match rehearsal");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("predicted hit sound played once"),
        "{stdout}"
    );
}

fn burst(sound: SoundAsset, limit: Option<u16>) -> (thrum::TestGame, Arc<Mutex<u32>>) {
    let plays = Arc::new(Mutex::new(0_u32));
    let wanted = Arc::clone(&plays);
    let game = Game::new("Burst")
        .scene(move |scene: &mut Scene| {
            let wanted = Arc::clone(&wanted);
            scene.each_frame(move |mut audio: Audio<'_>| {
                let mut wanted = wanted.lock().expect("the plays wanted");
                while *wanted > 0 {
                    *wanted -= 1;
                    let play = audio.play(sound);
                    if let Some(limit) = limit {
                        play.limit(limit);
                    }
                }
            });
        })
        .test()
        .expect("a game");
    (game, plays)
}

#[test]
fn a_voice_limit_keeps_four_and_drops_the_rest_until_a_voice_ends() -> Result {
    let (mut game, plays) = burst(BEEP, Some(4));
    game.screen().__mix(products());
    let mut heard = thrum::__Heard::default();
    // Forty plays, one every 25 ms, across one second of a one-second sound.
    for _ in 0..40 {
        *plays.lock().unwrap() += 1;
        game.screen().advance(seconds(0.025))?;
        heard = game.screen().__listen(1_200);
    }
    assert_eq!((heard.started, heard.limited), (4, 36));
    assert_eq!(heard.peak_voices, 4);
    // The first voice started a second ago; let it end, then play once more.
    game.screen().advance(seconds(0.05))?;
    drop(game.screen().__listen(2_400));
    *plays.lock().unwrap() += 1;
    game.screen().advance(seconds(0.01))?;
    let heard = game.screen().__listen(480);
    assert_eq!((heard.started, heard.limited), (5, 36));
    assert!(heard.peak_voices <= 4);
    Ok(())
}

#[test]
fn forty_short_plays_are_all_heard_without_overlapping() -> Result {
    let (mut game, plays) = burst(TICK, Some(4));
    game.screen().__mix(products());
    let mut heard = thrum::__Heard::default();
    for _ in 0..40 {
        *plays.lock().unwrap() += 1;
        game.screen().advance(seconds(0.025))?;
        heard = game.screen().__listen(1_200);
    }
    assert_eq!((heard.started, heard.limited), (40, 0));
    assert_eq!(heard.peak_voices, 1, "no two 10 ms plays sound together");
    Ok(())
}

#[test]
fn a_placed_sound_is_louder_near_the_camera_and_panned_to_its_side() -> Result {
    let place = Arc::new(Mutex::new(None::<Vec2>));
    let wanted = Arc::clone(&place);
    let mut game = Game::new("Placed")
        .scene(move |scene: &mut Scene| {
            let wanted = Arc::clone(&wanted);
            scene.each_frame(move |mut audio: Audio<'_>| {
                if let Some(at) = wanted.lock().expect("the place wanted").take() {
                    audio.play(BEEP).at(at);
                }
            });
        })
        .test()?;
    game.screen().__mix(products());
    let mut level = |at: Vec2| {
        *place.lock().unwrap() = Some(at);
        game.screen().advance(seconds(0.01)).unwrap();
        let heard = game.screen().__listen(24_000);
        // Let the voice end before the next place.
        drop(game.screen().__listen(48_000));
        (
            tone(&heard.samples, 0, 440.0),
            tone(&heard.samples, 1, 440.0),
        )
    };
    let near = level(vec2(3, 0));
    let far = level(vec2(24, 0));
    let left = level(vec2(-6, 0));
    assert!(
        near.0 + near.1 > 1.5 * (far.0 + far.1),
        "near {near:?} far {far:?}"
    );
    assert!(
        near.1 > near.0,
        "a sound to the right is louder on the right: {near:?}"
    );
    assert!(
        left.0 > left.1,
        "a sound to the left is louder on the left: {left:?}"
    );
    Ok(())
}

#[derive(Resource, Default)]
struct Switch(Option<(Entity, bool)>);

fn switch(mut switch: ResMut<'_, Switch>, mut entities: Entities<'_>) {
    if let Some((entity, off)) = switch.0.take() {
        if off {
            entities.disable(entity);
        } else {
            entities.enable(entity);
        }
    }
}

#[test]
fn an_entity_sound_follows_spawn_despawn_disable_enable_shown_and_pause() -> Result {
    let quiet = Arc::new(Mutex::new(None::<Entity>));
    let shown_on = Arc::clone(&quiet);
    let mut game = Game::new("Hum")
        .resource(Switch::default())
        .scene(move |scene: &mut Scene| {
            scene.rules(switch.even_when_paused());
            let shown_on = Arc::clone(&shown_on);
            scene.each_frame(
                move |mut shown: Shown<'_, Sound>, mut music: Screen<'_, Music>| {
                    music.track = NIGHT;
                    if let Some(entity) = *shown_on.lock().unwrap() {
                        shown.of(entity).volume(0.1);
                    }
                },
            );
        })
        .test()?;
    game.screen().__mix(products());
    let heard = play_for(&mut game, 6);
    assert_eq!(heard.voiced_emitters, 0);
    let hum = game.spawn((Sound::looping(HUM), Transform2d::at(1, 0)))?;
    game.step()?;
    let heard = play_for(&mut game, 12);
    assert_eq!(game.screen().sounding().len(), 1);
    assert_eq!(heard.voiced_emitters, 1);
    let loud = both(&heard.samples[4_800..], 220.0);
    assert!(loud > 0.05, "the hum is heard: {loud}");

    *quiet.lock().unwrap() = Some(hum);
    let heard = play_for(&mut game, 12);
    let soft = both(&heard.samples[4_800..], 220.0);
    assert!(
        soft < loud * 0.3,
        "Shown<Sound> turns it down on this screen: {soft} {loud}"
    );
    assert!((game.screen().sounding()[0].volume - 0.1).abs() < 1e-6);
    *quiet.lock().unwrap() = None;

    game.pause();
    game.step()?;
    let heard = play_for(&mut game, 18);
    assert!(game.screen().sounding()[0].held);
    assert!(
        both(&heard.samples[9_600..], 220.0) < 0.01,
        "pause holds the hum"
    );
    assert!(
        both(&heard.samples[9_600..], 350.0) > 0.05,
        "music plays through pause"
    );
    game.unpause();
    game.step()?;

    game.set_resource(Switch(Some((hum, true))))?;
    game.step()?;
    let heard = play_for(&mut game, 6);
    assert_eq!(
        (game.screen().sounding().len(), heard.voiced_emitters),
        (0, 0)
    );
    game.set_resource(Switch(Some((hum, false))))?;
    game.step()?;
    let heard = play_for(&mut game, 6);
    assert_eq!(
        (game.screen().sounding().len(), heard.voiced_emitters),
        (1, 1)
    );
    assert!(game.despawn(hum)?);
    game.step()?;
    let heard = play_for(&mut game, 6);
    assert_eq!(
        (game.screen().sounding().len(), heard.voiced_emitters),
        (0, 0)
    );
    Ok(())
}

#[derive(Default)]
struct Score {
    track: Option<MusicAsset>,
    hunt: Option<f32>,
    fade: Option<f32>,
}

fn scored(score: Arc<Mutex<Score>>) -> thrum::TestGame {
    Game::new("Score")
        .scene(move |scene: &mut Scene| {
            let score = Arc::clone(&score);
            scene.each_frame(move |mut music: Screen<'_, Music>| {
                let score = score.lock().expect("the test game");
                if let Some(track) = score.track {
                    music.track = track;
                }
                if let Some(fade) = score.fade {
                    music.fade = fade;
                }
                if let Some(hunt) = score.hunt {
                    // A fight frame says its layer's target every frame.
                    music.layer(HUNT, hunt);
                }
            });
        })
        .test()
        .expect("the test game")
}

#[test]
fn music_cross_fades_and_the_same_track_again_does_not_restart() {
    let score = Arc::new(Mutex::new(Score {
        track: Some(NIGHT),
        fade: Some(0.5),
        ..Score::default()
    }));
    let mut game = scored(Arc::clone(&score));
    game.screen().__mix(products());
    let heard = play_for(&mut game, 60);
    let before = heard.music_position.unwrap();
    assert!(both(&heard.samples[36_000..], 350.0) > 0.1);
    // The same track again: the position runs on.
    let heard = play_for(&mut game, 15);
    assert_eq!(heard.music_position.unwrap(), (before + 12_000) % 84_000);

    score.lock().unwrap().track = Some(FIGHT);
    let heard = play_for(&mut game, 60);
    let early = &heard.samples[2_400..7_200];
    let late = &heard.samples[36_000..];
    assert!(
        both(early, 350.0) > 0.02 && both(early, 300.0) > 0.02,
        "both tracks sound during the fade"
    );
    assert!(both(late, 350.0) < 0.01, "the old track has faded out");
    assert!(both(late, 300.0) > 0.05, "the new track plays");
    assert_eq!(game.screen().music().track, FIGHT);
    assert_eq!(
        game.screen().__listen(0).layers,
        ["calm", "hunt", "boss", "drums"]
    );
}

#[test]
fn a_layer_comes_in_a_minute_after_the_start_from_the_minute_frame_and_fades_on_time() {
    let score = Arc::new(Mutex::new(Score {
        track: Some(FIGHT),
        hunt: Some(0.0),
        fade: Some(1.0),
    }));
    let mut game = scored(Arc::clone(&score));
    game.screen().__mix(products());
    let heard = play_for(&mut game, 3600);
    assert_eq!(heard.frames, 60 * 48_000);
    assert!(
        both(&heard.samples[..48_000], 300.0) > 0.1,
        "calm plays from the start"
    );
    assert!(
        both(&heard.samples[heard.samples.len() - 48_000..], 500.0) < 0.005,
        "hunt is silent"
    );
    // 60 s into a 1.75 s loop is 0.5 s in.
    assert_eq!(heard.music_position, Some((60 * 48_000) % 84_000));
    score.lock().unwrap().hunt = Some(1.0);
    let heard = play_for(&mut game, 90);
    assert_eq!(game.screen().music().layers, [1.0, 1.0, 1.0, 1.0]);
    // Every frame repeats the target, and the fade still takes its one second.
    let half = both(&heard.samples[21_600..26_400], 500.0);
    let full = both(&heard.samples[52_800..], 500.0);
    assert!(full > 0.2, "hunt is in: {full}");
    assert!(
        half > 0.2 * full && half < 0.8 * full,
        "half way through the fade: {half} of {full}"
    );
    assert_eq!(
        heard.music_position,
        Some((61 * 48_000 + 24_000) % 84_000),
        "the track played on from the minute frame"
    );
}

fn mixed(probe: Arc<Mutex<Option<f32>>>) -> Game {
    Game::new("Mixed").scene(move |scene: &mut Scene| {
        let probe = Arc::clone(&probe);
        scene.each_frame(
            move |mut mix: Screen<'_, Mix>, mut music: Screen<'_, Music>| {
                music.track = NIGHT;
                if let Some(level) = probe.lock().expect("the test game").take() {
                    mix.music = level;
                }
            },
        );
    })
}

fn level(game: &mut thrum::TestGame, key: &str) -> f32 {
    match game
        .screen()
        .settings_panel()
        .expect("the test game")
        .value(key)
    {
        Some(thrum::__derive::SettingValue::Number(value)) => value,
        value => panic!("{key}: {value:?}"),
    }
}

#[test]
fn mix_is_a_local_setting_that_reaches_the_mix_in_the_same_picture_and_persists() {
    let scratch = Scratch::new("sdk-sound-mix");
    let file = scratch.join("settings.json");
    let probe = Arc::new(Mutex::new(None));
    let mut game = mixed(Arc::clone(&probe))
        .test_setup()
        .settings_file(&file)
        .start()
        .unwrap();
    game.screen().__mix(products());
    let panel = game.screen().settings_panel().unwrap();
    for key in ["mix.master", "mix.music", "mix.effects"] {
        assert_eq!(
            panel.__local(key),
            Some(true),
            "{key} belongs to this screen"
        );
    }
    assert_eq!(
        (
            level(&mut game, "mix.master"),
            level(&mut game, "mix.music"),
            level(&mut game, "mix.effects")
        ),
        (1.0, 0.8, 1.0)
    );
    let heard = play_for(&mut game, 30);
    assert_eq!(heard.volumes, [1.0, 0.8, 1.0]);
    let loud = both(&heard.samples[12_000..], 350.0);
    let digest = game.digest();

    *probe.lock().unwrap() = Some(0.2);
    game.screen().advance(seconds(1.0 / 60.0)).unwrap();
    assert_eq!(
        game.screen().__listen(0).volumes,
        [1.0, 0.2, 1.0],
        "the same picture"
    );
    assert_eq!(level(&mut game, "mix.music"), 0.2);
    let heard = play_for(&mut game, 30);
    let soft = both(&heard.samples[12_000..], 350.0);
    assert!(soft < loud * 0.5, "{soft} {loud}");

    game.screen().edit_setting("mix.effects", 0.5).unwrap();
    game.screen().advance(seconds(1.0 / 60.0)).unwrap();
    assert_eq!(game.screen().__listen(0).volumes, [1.0, 0.2, 0.5]);
    assert_eq!(game.digest(), digest, "the mix is not the world's");

    let mut again = mixed(Arc::default())
        .test_setup()
        .settings_file(&file)
        .start()
        .unwrap();
    assert_eq!(level(&mut again, "mix.music"), 0.2);
    assert_eq!(level(&mut again, "mix.effects"), 0.5);
    assert_eq!(again.digest(), digest);
    again.step_ticks(5).unwrap();
    game.step_ticks(5).unwrap();
    assert_eq!(again.digest(), game.digest());
}

#[test]
fn mix_starts_at_its_defaults_with_empty_storage() {
    let scratch = Scratch::new("sdk-sound-mix-empty");
    let mut game = mixed(Arc::default())
        .test_setup()
        .settings_file(scratch.join("settings.json"))
        .start()
        .unwrap();
    assert_eq!(level(&mut game, "mix.master"), 1.0);
    assert_eq!(level(&mut game, "mix.music"), 0.8);
    assert_eq!(level(&mut game, "mix.effects"), 1.0);
}

#[test]
fn the_compiler_keeps_the_mix_out_of_rules() {
    let output = super::support::check_game(
        r#"
        use thrum::prelude::*;
        fn main() {
            let _ = Game::new("Room").scene(|scene: &mut Scene| {
                scene.rules(|_: Screen<'_, Mix>| {});
            });
        }
    "#,
    );
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(diagnostic.contains("Screen"), "{diagnostic}");
}

/// One frame function that says what a test puts here, once.
type Say = Arc<Mutex<Option<Box<dyn FnOnce(&mut Audio<'_>, &mut Camera2d) + Send>>>>;

fn stage(centre: impl Into<Vec2>) -> Result<(thrum::TestGame, Say)> {
    let say = Say::default();
    let said = Arc::clone(&say);
    let centre = centre.into();
    let mut game = Game::new("Stage")
        .scene(move |scene: &mut Scene| {
            scene.camera(Camera2d::fit(24.0, 18.0).centered_on(centre));
            let said = Arc::clone(&said);
            scene.each_frame(
                move |mut audio: Audio<'_>, mut camera: Screen<'_, Camera2d>| {
                    if let Some(say) = said.lock().expect("the line").take() {
                        say(&mut audio, &mut camera);
                    }
                },
            );
        })
        .test()?;
    game.screen().__mix(products());
    Ok((game, say))
}

/// The scene starts, or the camera cuts, a long way from where it was, and a sound beside the
/// camera in that same picture is heard.
#[test]
fn a_sound_beside_the_camera_after_a_cut_is_heard() -> Result {
    let (mut game, say) = stage(vec2(500, 0))?;
    *say.lock().unwrap() = Some(Box::new(|audio, _| {
        audio.play(BEEP).at(vec2(501, 0));
    }));
    let heard = play_for(&mut game, 1);
    assert_eq!(heard.started, 1, "in the first picture");
    *say.lock().unwrap() = Some(Box::new(|audio, camera| {
        *camera = camera.centered_on(vec2(-500, 0));
        audio.play(TICK).at(vec2(-501, 0));
        audio.play(TICK).at(vec2(500, 0));
    }));
    let heard = play_for(&mut game, 1);
    assert_eq!(heard.started, 2, "after a cut, and only what is near");
    assert_eq!(game.screen().sounds().len(), 2);
    let unheard = game.screen().unheard();
    assert_eq!((unheard.len(), unheard[0].why), (1, Unheard::OutOfRange));
    Ok(())
}

#[test]
fn a_radius_without_end_is_heard_from_anywhere() -> Result {
    let (mut game, say) = stage(Vec2::ZERO)?;
    *say.lock().unwrap() = Some(Box::new(|audio, _| {
        audio.play(BEEP).at(vec2(0, 9000)).radius(f32::INFINITY);
    }));
    let heard = play_for(&mut game, 4);
    assert_eq!(heard.started, 1);
    assert!(both(&heard.samples, 440.0) > 0.1);
    game.spawn((
        Sound::looping(HUM).radius(f32::INFINITY),
        Transform2d::at(0, 9000),
    ))?;
    game.step()?;
    assert_eq!(play_for(&mut game, 2).voiced_emitters, 1);
    Ok(())
}

/// A play that is not heard is not among the sounds, and is said once with its reason.
#[test]
fn a_sound_that_did_not_play_says_why_once() -> Result {
    const MISSING: SoundAsset = SoundAsset::new("sounds/missing");
    let (mut game, say) = stage(Vec2::ZERO)?;
    for _ in 0..3 {
        *say.lock().unwrap() = Some(Box::new(|audio, _| {
            audio.play(MISSING);
            audio.play(BEEP).limit(0);
            audio.play(HUM).limit(1);
            audio.play(HUM).limit(1);
            audio.play(TICK).at(vec2(40, 0));
            audio.play(TICK).at(vec2(1, 0)).radius(0.0);
        }));
        drop(play_for(&mut game, 1));
    }
    let sounds = game.screen().sounds();
    assert_eq!(
        sounds.iter().map(|play| play.sound).collect::<Vec<_>>(),
        [HUM],
        "one hum had a voice, and it sounds on"
    );
    let unheard = game.screen().unheard();
    let count = |sound, why| {
        let same = |play: &&thrum::UnheardSound| play.sound == sound && play.why == why;
        unheard.iter().filter(same).count()
    };
    assert_eq!(count(MISSING, Unheard::NotLoaded), 3);
    assert_eq!(count(BEEP, Unheard::TooMany), 3);
    assert_eq!(count(HUM, Unheard::TooMany), 5);
    assert_eq!(count(TICK, Unheard::OutOfRange), 6);
    let said = game.screen().diagnostics().to_vec();
    let mut lines: Vec<_> = said.iter().map(String::as_str).collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        [
            "sound sounds/beep did not play: too many were sounding at once",
            "sound sounds/hum did not play: too many were sounding at once",
            "sound sounds/missing did not play: its recording was not loaded yet",
            "sound sounds/tick did not play: it was out of range",
        ]
    );
    Ok(())
}

/// A place or a camera that arithmetic went wrong for is nowhere, and the game plays on.
#[test]
fn a_place_that_is_no_number_is_out_of_range_of_a_2d_camera() -> Result {
    let (mut game, say) = stage(Vec2::ZERO)?;
    *say.lock().unwrap() = Some(Box::new(|audio, _| {
        audio.play(BEEP).at(vec2(f32::NAN, 0));
    }));
    drop(play_for(&mut game, 1));
    assert_eq!(game.screen().unheard()[0].why, Unheard::OutOfRange);
    *say.lock().unwrap() = Some(Box::new(|audio, camera| {
        *camera = camera.centered_on(vec2(f32::NAN, 0));
        audio.play(TICK).at(vec2(1, 0));
    }));
    drop(play_for(&mut game, 1));
    assert_eq!(game.screen().unheard()[0].why, Unheard::OutOfRange);
    assert_eq!(game.screen().sounds(), []);
    Ok(())
}

/// A loop turned all the way down needs no voice, so it is no part of a crowd.
#[test]
fn only_loops_that_would_be_heard_make_a_crowd() -> Result {
    let audible = Arc::new(Mutex::new(2_usize));
    let wanted = Arc::clone(&audible);
    let mut game = Game::new("Crowd")
        .scene(move |scene: &mut Scene| {
            let wanted = Arc::clone(&wanted);
            scene.each_frame(
                move |hums: Query<'_, (Entity, &Sound)>, mut shown: Shown<'_, Sound>| {
                    let audible = *wanted.lock().expect("how many sound");
                    for (entity, _) in hums.iter().skip(audible) {
                        shown.of(entity).off();
                    }
                },
            );
        })
        .test()?;
    game.screen().__mix(products());
    for index in 0..20 {
        game.spawn((
            Sound::looping(HUM).volume(0.01),
            Transform2d::at(index % 10, 0),
        ))?;
    }
    game.step()?;
    assert_eq!(play_for(&mut game, 4).loops_in_range, 2);
    assert_eq!(game.screen().diagnostics(), [""; 0]);
    *audible.lock().unwrap() = 18;
    assert_eq!(play_for(&mut game, 4).loops_in_range, 18);
    let said = game.screen().diagnostics().to_vec();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("18 loops") && said[0].contains("16 loudest"),
        "{said:?}"
    );
    Ok(())
}

/// A loop waits for its recording, which takes a moment as a game starts, before it says so.
#[test]
fn a_loop_whose_recording_never_loads_says_so() -> Result {
    let (mut game, _) = stage(Vec2::ZERO)?;
    game.spawn((Sound::looping(SoundAsset::new("sounds/missing")),))?;
    game.step()?;
    drop(play_for(&mut game, 60));
    assert_eq!(game.screen().diagnostics(), [""; 0]);
    drop(play_for(&mut game, 120));
    let said = game.screen().diagnostics().to_vec();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("not loaded yet"), "{said:?}");
    Ok(())
}

#[test]
fn takes_never_repeat_twice_running_and_each_line_keeps_its_own() -> Result {
    const TAKES: [SoundAsset; 3] = [BEEP, TICK, HUM];
    let mut game = Game::new("Steps")
        .scene(|scene: &mut Scene| {
            scene.each_frame(|mut audio: Audio<'_>| {
                for _ in 0..60 {
                    audio.play_any(&TAKES);
                    audio.play_any(&TAKES[..2]);
                    audio.play_any(&[TICK]);
                }
            });
        })
        .test()?;
    game.screen().advance(seconds(0.1))?;
    let sounds = game.screen().sounds();
    // The three lines of a round, in order.
    let line = |first: usize| -> Vec<_> {
        let mine = sounds.iter().skip(first).step_by(3);
        mine.map(|play| play.sound).collect()
    };
    for (first, takes) in [(0, 3), (1, 2)] {
        let order = line(first);
        assert_eq!(order.len(), 60);
        assert!(order.windows(2).all(|pair| pair[0] != pair[1]), "{order:?}");
        assert!(TAKES[..takes].iter().all(|take| order.contains(take)));
    }
    assert_eq!(line(2), [TICK; 60]);
    Ok(())
}

/// `thrum mcp`'s status says what sounds, and how many plays did not and why.
#[cfg(feature = "dev")]
#[test]
fn status_counts_the_sounds_that_did_not_play() -> Result {
    let (mut game, say) = stage(Vec2::ZERO)?;
    for _ in 0..3 {
        *say.lock().unwrap() = Some(Box::new(|audio, _| {
            audio.play(BEEP);
            audio.play(TICK).limit(0);
        }));
        drop(play_for(&mut game, 1));
    }
    let mut link = super::frame_costs::Link::to(game);
    let status = link.request(serde_json::json!({"request": "status"}));
    assert_eq!(
        status["result"]["sound"],
        serde_json::json!({
            "output": "playing",
            "started": 3,
            "unheard": [{"sound": "sounds/tick", "why": "too many at once", "times": 3}],
            "music": null,
            "loops": {"in_range": 0, "sounding": 0},
        })
    );
    Ok(())
}
