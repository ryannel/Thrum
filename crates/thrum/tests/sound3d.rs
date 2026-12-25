//! A 3D scene heard through AUDIO's mix, rendered to a buffer with no device.

use std::sync::{Arc, Mutex};

use thrum::{PlayedSound, TestGame, prelude::*};

use crate::sound_mix::{both, play_for, products, tone};

const HUM: SoundAsset = SoundAsset::new("sounds/hum");
const BEEP: SoundAsset = SoundAsset::new("sounds/beep");
const TICK: SoundAsset = SoundAsset::new("sounds/tick");
const ROCK: Layer = Layer::new("rock");
const GLASS: Layer = Layer::new("glass");

/// What the frame function does in the next picture.
type Said = Arc<Mutex<Option<Box<dyn FnOnce(&mut Audio<'_>) + Send>>>>;

struct Range {
    game: TestGame,
    said: Said,
    look: Arc<Mutex<([f32; 3], [f32; 3])>>,
}

impl Range {
    /// A scene seen from 1.6 m up, looking along -z.
    fn new(describe: impl Fn(&mut Scene) + 'static) -> Self {
        let said = Said::default();
        let look = Arc::new(Mutex::new(([0.0, 1.6, 0.0], [0.0, 1.6, -1.0])));
        let (to_say, looking) = (Arc::clone(&said), Arc::clone(&look));
        let mut game = Game::new("Range")
            .scene(move |scene: &mut Scene| {
                scene.camera(Camera3d::looking_at([0.0, 1.6, 0.0], [0.0, 1.6, -1.0]));
                describe(scene);
                let (to_say, looking) = (Arc::clone(&to_say), Arc::clone(&looking));
                scene.each_frame(
                    move |mut audio: Audio<'_>, mut camera: Screen<'_, Camera3d>| {
                        let (eye, target) = *looking.lock().expect("the camera");
                        *camera = Camera3d::looking_at(eye, target);
                        if let Some(say) = to_say.lock().expect("the line").take() {
                            say(&mut audio);
                        }
                    },
                );
            })
            .test()
            .expect("a 3D game");
        game.screen().__mix(products());
        Self { game, said, look }
    }

    fn say(&mut self, say: impl FnOnce(&mut Audio<'_>) + Send + 'static) {
        *self.said.lock().expect("the line") = Some(Box::new(say));
        self.game
            .screen()
            .advance(seconds(1.0 / 60.0))
            .expect("a picture");
    }

    fn played(&mut self, say: impl FnOnce(&mut Audio<'_>) + Send + 'static) -> Vec<PlayedSound> {
        self.say(say);
        self.game.screen().sounds()
    }

    fn look(&self, eye: [f32; 3], target: [f32; 3]) {
        *self.look.lock().expect("the camera") = (eye, target);
    }
}

/// A camera that turns on the spot hears a loop that stands still go round from its left to its
/// right, and the side that is away from it grows quiet.
#[test]
fn a_sound_moves_from_left_to_right_as_the_camera_turns() -> Result {
    let mut range = Range::new(|_| {});
    range
        .game
        .spawn((Sound::looping(HUM), Transform3d::at(0, 1.6, -4)))?;
    range.game.step()?;
    // Facing right of it by a quarter turn puts the hum on the left; then the camera turns left.
    let mut share = Vec::new();
    for step in 0..=8 {
        let turn = (90.0 - 22.5 * step as f32).to_radians();
        range.look([0.0, 1.6, 0.0], [turn.sin(), 1.6, -turn.cos()]);
        drop(play_for(&mut range.game, 6));
        let heard = play_for(&mut range.game, 6);
        let [left, right] = [0, 1].map(|ear| tone(&heard.samples, ear, 220.0));
        share.push(right / (left + right));
    }
    assert!(share[0] < 0.2, "it starts on the left: {share:?}");
    assert!((share[4] - 0.5).abs() < 0.01, "it is ahead: {share:?}");
    assert!(share[8] > 0.8, "it ends on the right: {share:?}");
    assert!(share.is_sorted(), "it moves one way: {share:?}");
    let sounding = &range.game.screen().sounding()[0];
    assert_eq!((sounding.at3d, sounding.at), (Some(vec3(0, 1.6, -4)), None));
    Ok(())
}

#[test]
fn distance_takes_the_treble_of_a_3d_sound() {
    let mut range = Range::new(|_| {});
    let mut level = |sound: SoundAsset, hz: f32, away: f32| {
        range.say(move |audio| {
            audio
                .play(sound)
                .at([0.0, 1.6, -away])
                .radius(f32::INFINITY);
        });
        let heard = range.game.screen().__listen(48_000);
        both(&heard.samples[..480], hz)
    };
    // Two kilometres off, the treble of a click has gone before the body of a hum has.
    let click = level(TICK, 1000.0, 2000.0) / level(TICK, 1000.0, 1.0);
    let hum = level(HUM, 220.0, 2000.0) / level(HUM, 220.0, 1.0);
    assert!(hum > 0.7 && click < 0.55 * hum, "{hum} {click}");
}

/// Ground with its top at zero, a wall of rock 4 m ahead of the camera on its left, and a pane
/// of glass on its right.
fn yard(mut level: LevelMut3d<'_>) {
    level.add_box(vec3(-4, 2, -4), vec3(6, 4, 0.5), ROCK);
    level.add_box(vec3(4, 2, -4), vec3(6, 4, 0.5), GLASS);
    level.add_box(vec3(0, 0.75, -14), vec3(1.5, 1.5, 1.5), ROCK);
}

const OPEN_STEP: [f32; 3] = [0.0, 0.0, -9.0];
/// A machine that stands on the ground inside its own box of rock.
const MACHINE: [f32; 3] = [0.0, 0.0, -14.0];
const HIDDEN_STEP: [f32; 3] = [-4.0, 0.0, -9.0];
/// The near face of the rock, where a shot from the camera lands.
const RICOCHET: [f32; 3] = [-3.0, 1.5, -3.75];
/// The far face.
const HIDDEN_RICOCHET: [f32; 3] = [-3.0, 1.5, -4.25];
const BEHIND_GLASS: [f32; 3] = [4.0, 1.0, -9.0];

fn muffles(range: &mut Range, places: &'static [[f32; 3]]) -> Vec<f32> {
    let played = range.played(move |audio| {
        for &place in places {
            audio.play(TICK).at(place);
        }
    });
    played.iter().map(|sound| sound.muffle).collect()
}

#[test]
fn a_wall_muffles_what_is_behind_it_and_nothing_in_plain_sight() -> Result {
    const PLACES: [[f32; 3]; 6] = [
        OPEN_STEP,
        MACHINE,
        RICOCHET,
        HIDDEN_STEP,
        HIDDEN_RICOCHET,
        BEHIND_GLASS,
    ];
    let ground = |scene: &mut Scene| {
        scene.ground(Ground::flat().on(Layer::new("ground")));
        scene.on_enter(yard);
    };
    let mut open = Range::new(ground);
    open.game.step()?;
    assert_eq!(muffles(&mut open, &PLACES), [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    let mut town = Range::new(move |scene| {
        ground(scene);
        scene.acoustics(Acoustics::open().walls(ROCK));
    });
    town.game.step()?;
    assert_eq!(
        muffles(&mut town, &PLACES),
        [0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
        "only rock muffles"
    );
    let played = town.played(|audio| {
        audio.play(TICK).at(HIDDEN_STEP).muffled(0.0);
        audio.play(TICK).at(OPEN_STEP).muffled(0.7);
        audio.play(TICK);
    });
    let muffles: Vec<_> = played.iter().map(|sound| sound.muffle).collect();
    assert_eq!(muffles, [0.0, 0.7, 0.0], "a play's own word counts");
    Ok(())
}

/// A shut leaf takes some of what sounds behind it and nothing of its own creak, and an open one takes
/// nothing.
#[test]
fn a_shut_door_muffles_what_is_behind_it() -> Result {
    const PLACES: [[f32; 3]; 2] = [[0.0, 1.6, -9.0], [0.0, 1.05, -4.0]];
    let mut range = Range::new(|scene| scene.rules(doors3d::step));
    let leaf = Collider3d::cuboid(0.9, 2.1, 0.05).standing();
    let front = range
        .game
        .spawn((Transform3d::at(0, 0, -4), leaf, Door3d::swings()))?;
    range.game.step()?;
    assert_eq!(muffles(&mut range, &PLACES), [0.7, 0.0]);
    let mut door: Door3d = range.game.get(front)?;
    door.open(Vec3::ZERO);
    range.game.set(front, door)?;
    range.game.step_ticks(16)?;
    let ajar = muffles(&mut range, &PLACES)[0];
    assert!(ajar > 0.0 && ajar < 0.7, "{ajar}");
    range.game.step_ticks(30)?;
    assert_eq!(muffles(&mut range, &PLACES), [0.0, 0.0]);
    Ok(())
}

/// A wall between a hum and the camera takes most of the hum's level, softly, and the box the
/// hum is inside does not count as one.
#[test]
fn a_loop_goes_quiet_behind_a_wall_and_comes_back() -> Result {
    let mut range = Range::new(|scene| {
        scene.on_enter(yard);
        scene.on_enter(|mut level: LevelMut3d<'_>| {
            level.add_box(vec3(-4, 1, -8), vec3(1, 1, 1), ROCK);
        });
    });
    range
        .game
        .spawn((Sound::looping(HUM), Transform3d::at(-4, 1, -8)))?;
    range.game.step()?;
    let mut hear = |eye: [f32; 3]| {
        range.look(eye, [-4.0, 1.0, -8.0]);
        let first = play_for(&mut range.game, 1);
        drop(first);
        let early = range.game.screen().sounding()[0].muffle;
        drop(play_for(&mut range.game, 18));
        let heard = play_for(&mut range.game, 6);
        let sounding = range.game.screen().sounding()[0].muffle;
        (early, sounding, both(&heard.samples, 220.0))
    };
    let behind = hear([-4.0, 1.6, 0.0]);
    assert_eq!((behind.0, behind.1), (1.0, 1.0), "judged as it starts");
    let clear = hear([-12.0, 1.6, -8.0]);
    assert!(clear.0 > 0.8 && clear.0 < 1.0, "it opens softly: {clear:?}");
    assert_eq!(clear.1, 0.0);
    let ratio = behind.2 / clear.2;
    assert!((0.17..0.23).contains(&ratio), "{ratio}");
    Ok(())
}

#[test]
fn a_sound_that_travels_arrives_when_it_would() -> Result {
    let mut range = Range::new(|_| {});
    let far = |audio: &mut Audio<'_>| {
        audio
            .play(BEEP)
            .at([0.0, 1.6, -34.3])
            .radius(900.0)
            .travels();
    };
    range.say(far);
    let mut arrived = Vec::new();
    for picture in 1..10 {
        range.game.screen().advance(seconds(1.0 / 60.0))?;
        if !range.game.screen().sounds().is_empty() {
            arrived.push(picture);
        }
    }
    assert_eq!(arrived, [6], "34.3 metres take a tenth of a second");

    // The 129th has no room, and the ones on their way are gone when the game goes back.
    range.say(move |audio| (0..129).for_each(|_| far(audio)));
    let unheard = range.game.screen().unheard();
    assert_eq!(unheard.len(), 1);
    assert_eq!(unheard[0].why, Unheard::TooMany);
    range.game.step()?;
    range.game.rewind(1)?;
    range.game.screen().advance(seconds(0.5))?;
    assert_eq!(range.game.screen().sounds(), []);
    Ok(())
}

/// Arithmetic that went wrong gives a place that is nowhere, and the game plays on.
#[test]
fn a_place_that_is_no_number_is_out_of_range() {
    let mut range = Range::new(|_| {});
    for place in [[f32::NAN, 0.0, 0.0], [0.0, f32::INFINITY, 0.0]] {
        for radius in [32.0, f32::INFINITY, f32::NAN] {
            for travels in [false, true] {
                range.say(move |audio| {
                    let play = audio.play(BEEP).at(place).radius(radius);
                    if travels {
                        play.travels();
                    }
                });
                let unheard = range.game.screen().unheard();
                let why: Vec<_> = unheard.iter().map(|play| play.why).collect();
                assert_eq!(why, [Unheard::OutOfRange], "{place:?} {radius} {travels}");
                assert_eq!(range.game.screen().sounds(), []);
            }
        }
    }
}

/// Sounds that could never be heard when they arrive do not keep out one that will be.
#[test]
fn a_sound_far_past_its_radius_takes_no_place_among_those_on_their_way() -> Result {
    let mut range = Range::new(|_| {});
    range.say(|audio| {
        for _ in 0..128 {
            let bang = audio.play(TICK).at([0.0, 0.0, -50_000.0]);
            bang.radius(10.0).travels();
        }
        audio.play(TICK).at([0.0, 1.6, -3.0]).travels();
    });
    let unheard = range.game.screen().unheard();
    assert_eq!(unheard.len(), 128);
    assert!(unheard.iter().all(|play| play.why == Unheard::OutOfRange));
    range.game.screen().advance(seconds(0.1))?;
    assert_eq!(range.game.screen().sounds().len(), 1);
    Ok(())
}

/// A foot that sinks a little into the ground is heard as far off as one on top of it, and so is
/// a lamp on a ceiling.
#[test]
fn a_sound_just_inside_the_ground_is_not_behind_it() -> Result {
    let mut range = Range::new(|scene| {
        scene.ground(Ground::flat().on(Layer::new("ground")));
        scene.on_enter(|mut level: LevelMut3d<'_>| {
            level.add_box(vec3(0, 3.5, -50), vec3(20, 1, 100), ROCK);
        });
    });
    range.game.step()?;
    let mut muffle = |y: f32, away: f32| {
        let play = move |audio: &mut Audio<'_>| {
            let step = audio.play(TICK).at([0.3, y, -away]);
            step.radius(f32::INFINITY);
        };
        range.played(play)[0].muffle
    };
    for away in [2.0, 10.0, 30.0, 90.0] {
        for y in [0.01, 0.0, -0.02, 2.99, 3.0] {
            assert_eq!(muffle(y, away), 0.0, "{y} m up, {away} m off");
        }
        assert_eq!(muffle(-1.0, away), 1.0, "under the ground, {away} m off");
    }
    Ok(())
}

#[test]
fn a_flat_place_in_a_3d_scene_is_said_once() {
    let mut range = Range::new(|_| {});
    for _ in 0..2 {
        range.say(|audio| {
            audio.play(TICK).at(vec2(1, 1));
        });
    }
    let said = range.game.screen().diagnostics().to_vec();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("a 3D scene"), "{said:?}");
}

#[test]
fn a_3d_scene_sounds_more_loops_than_a_flat_one() -> Result {
    let mut range = Range::new(|_| {});
    for index in 0..60 {
        let place = Transform3d::at(index % 10, 1, index / 10);
        range
            .game
            .spawn((Sound::looping(HUM).volume(0.01), place))?;
    }
    range.game.step()?;
    let heard = play_for(&mut range.game, 2);
    assert_eq!((heard.loops_in_range, heard.voiced_emitters), (60, 48));
    let said = range.game.screen().diagnostics().join("\n");
    assert!(said.contains("only the 48 loudest sound"), "{said}");

    let mut flat = Game::new("Flat")
        .scene(|scene: &mut Scene| scene.each_frame(|_: Audio<'_>| {}))
        .test()?;
    flat.screen().__mix(products());
    for index in 0..60 {
        flat.spawn((
            Sound::looping(HUM).volume(0.01),
            Transform2d::at(index % 10, 0),
        ))?;
    }
    flat.step()?;
    assert_eq!(play_for(&mut flat, 2).voiced_emitters, 16);
    Ok(())
}

#[test]
fn a_frame_function_cannot_change_acoustics_its_scene_never_said() {
    let game = |says: bool| {
        Game::new("Cave").scene(move |scene: &mut Scene| {
            if says {
                scene.acoustics(Acoustics::open());
            }
            scene.each_frame(|mut acoustics: Screen<'_, Acoustics>| {
                *acoustics = Acoustics::open().walls(ROCK);
            });
        })
    };
    let refused = game(false).test().err().expect("a refusal").to_string();
    assert!(refused.starts_with("T0218"), "{refused}");
    assert!(game(true).test().is_ok());
}

/// What is heard of one tick, a metre in front of the ear, from the frame it starts in.
fn a_tick_in(place: Acoustics) -> Vec<[f32; 2]> {
    let mut range = Range::new(move |scene| scene.acoustics(place.clone()));
    drop(play_for(&mut range.game, 40));
    range.say(|audio| {
        audio.play(TICK).at([0.0, 1.6, -1.0]).radius(100.0);
    });
    let heard = play_for(&mut range.game, 70).samples;
    let start = heard.iter().position(|frame| frame[0] != 0.0);
    heard[start.expect("a tick")..].to_vec()
}

#[test]
fn the_slopes_of_a_valley_answer_when_its_size_says() {
    let answer = |place: Acoustics| {
        let heard = a_tick_in(place);
        // The tick itself lasts 480 frames.
        heard[2_000..].iter().position(|frame| frame[0] != 0.0)
    };
    let near = |found: Option<usize>, frame: usize| {
        let found = found.expect("an answer") + 2_000;
        assert!(found.abs_diff(frame) <= 1, "{found} for {frame}");
    };
    // There and back at 343 metres a second.
    near(answer(Acoustics::valley()), 33_586);
    near(answer(Acoustics::valley().size(60)), 16_793);
    assert_eq!(answer(Acoustics::open()), None);
    assert_eq!(answer(Acoustics::valley().echo(0.0)), None);
}
