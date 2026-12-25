//! What a place gives back of the placed sounds in it.

use thrum_audio::{
    Config, Echo, Handle, Listener, Mix, Place, Play, VoiceSettings,
    diagnostics::{Digest, TurningRun},
};
use thrum_test_support::allocations::count;

use crate::support::{audio, mono, pull, steps};

const VALLEY: Echo = Echo {
    size: 120.0,
    answers: 0.4,
    wash: 0.25,
    tail: 2.5,
    treble: 2_500.0,
    ragged: 0.8,
};
const HALL: Echo = Echo {
    size: 14.0,
    answers: 0.0,
    wash: 0.5,
    tail: 2.0,
    treble: 16_000.0,
    ragged: 0.4,
};

fn hall() -> (Handle, Mix) {
    audio(Config {
        echo: true,
        ..Config::default()
    })
}

fn near() -> VoiceSettings {
    VoiceSettings {
        place: Some(Place {
            position: [0.0, 0.0, -1.0],
            radius: 1_000.0,
        }),
        ..VoiceSettings::default()
    }
}

/// A click of 64 frames, heard once.
fn click(handle: &mut Handle, settings: VoiceSettings) {
    let sound = mono(handle, vec![24_000; 64]);
    handle.play(Play {
        settings,
        ..Play::new(sound, 1)
    });
    handle.update();
}

fn power(frames: &[[f32; 2]]) -> f32 {
    let sum: f32 = frames.iter().flatten().map(|sample| sample * sample).sum();
    sum / frames.len() as f32
}

#[test]
fn a_valleys_first_answer_comes_when_its_size_says() {
    let (mut handle, mut mix) = hall();
    handle.set_echo(Some(VALLEY));
    handle.update();
    drop(pull(&mut mix, 24_000));
    click(&mut handle, near());
    let heard = pull(&mut mix, 60_000);
    let start = heard.iter().position(|frame| frame[0] != 0.0).unwrap();
    let after = start + 1_000;
    let answer = heard[after..].iter().position(|frame| frame[0] != 0.0);
    let away = after + answer.expect("an answer") - start;
    // There and back at 343 metres a second: 0.6997 seconds.
    assert!(away.abs_diff(33_586) <= 1, "{away}");
}

#[test]
fn a_tail_falls_by_sixty_decibels_in_its_own_time() {
    let (mut handle, mut mix) = hall();
    handle.set_echo(Some(HALL));
    handle.update();
    drop(pull(&mut mix, 24_000));
    click(&mut handle, near());
    drop(pull(&mut mix, 24_000));
    let early = power(&pull(&mut mix, 9_600));
    drop(pull(&mut mix, 38_400));
    let late = power(&pull(&mut mix, 9_600));
    // One second later, in a tail of two.
    let fell = 10.0 * (early / late).log10();
    assert!((27.0..36.0).contains(&fell), "{fell} dB in half the tail");
}

#[test]
fn only_a_placed_sound_answers_and_only_where_there_is_an_echo() {
    let run = |echo: bool, said: Option<Echo>, settings: VoiceSettings| {
        let (mut handle, mut mix) = audio(Config {
            echo,
            ..Config::default()
        });
        handle.set_echo(said);
        click(&mut handle, settings);
        pull(&mut mix, 48_000)
    };
    let open = run(false, None, near());
    assert_eq!(run(true, None, near()), open);
    assert_eq!(run(false, Some(HALL), near()), open);
    assert_ne!(run(true, Some(HALL), near()), open);
    let flat = VoiceSettings::default();
    assert_eq!(run(true, Some(HALL), flat), run(false, None, flat));
}

#[test]
fn a_far_sound_is_mostly_echo() {
    let share = |away: f32| {
        let (mut handle, mut mix) = hall();
        handle.set_echo(Some(HALL));
        handle.update();
        drop(pull(&mut mix, 24_000));
        let mut settings = near();
        settings.place.as_mut().unwrap().position[2] = -away;
        click(&mut handle, settings);
        let direct = power(&pull(&mut mix, 1_200));
        power(&pull(&mut mix, 24_000)) / direct
    };
    assert!(share(700.0) > 8.0 * share(1.0));
}

#[test]
fn the_answers_stay_where_they_are_when_the_listener_turns() {
    let ears = |right: [f32; 3]| {
        let (mut handle, mut mix) = hall();
        handle.set_echo(Some(Echo {
            wash: 0.0,
            ..VALLEY
        }));
        handle.set_listener(Listener {
            right,
            ..Listener::default()
        });
        handle.update();
        drop(pull(&mut mix, 24_000));
        click(&mut handle, near());
        drop(pull(&mut mix, 33_000));
        let first = pull(&mut mix, 8_000);
        [0, 1].map(|ear| first.iter().map(|frame| frame[ear].powi(2)).sum::<f32>())
    };
    let [left, right] = ears([1.0, 0.0, 0.0]);
    let [turned_left, turned_right] = ears([-1.0, 0.0, 0.0]);
    assert!(right > 2.0 * left, "{left} {right}");
    assert!(turned_left > 2.0 * turned_right);
}

#[test]
fn a_place_becomes_another_without_a_step_or_an_allocation() {
    let (mut handle, mut mix) = hall();
    let wave = (0..4_800_i32).map(|frame| {
        let turn = f64::from(frame) / 4_800.0 * std::f64::consts::TAU * 11.0;
        #[expect(clippy::cast_possible_truncation, reason = "a quiet sine")]
        let sample = (turn.sin() * 6_000.0) as i16;
        sample
    });
    let sound = mono(&mut handle, wave.collect());
    handle.start_emitter(sound, near()).unwrap();
    handle.update();
    drop(pull(&mut mix, 24_000));
    let mut heard = vec![[0.0_f32; 2]; 24_000];
    let mut all = Vec::new();
    for place in [Some(VALLEY), Some(HALL), None, Some(HALL), Some(VALLEY)] {
        handle.set_echo(place);
        handle.update();
        let ((), allocations) = count(|| mix.pull(heard.as_flattened_mut()));
        assert_eq!(allocations.count, 0);
        all.extend_from_slice(&heard);
    }
    // The wave itself moves by 0.0027 a frame.
    steps(&all, 0.02);
}

#[test]
fn the_echo_of_a_turning_camera_is_the_same_everywhere() {
    for frames in [128, 512] {
        let mut run = TurningRun::echoing().expect("a run");
        let mut digest = Digest::default();
        let mut buffer = vec![0.0; frames * 2];
        loop {
            let count = run.pull(&mut buffer);
            if count == 0 {
                break;
            }
            digest.write(&buffer[..count * 2]);
        }
        assert_eq!(
            format!("{:016x}", digest.finish()),
            include_str!("echoing.digest").trim(),
            "the arithmetic changed; Chrome must agree with the new digest"
        );
    }
}
