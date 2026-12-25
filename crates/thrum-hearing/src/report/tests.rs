use std::f64::consts::TAU;

use crate::{Fact, Kind, RATE, Recorder, Report, wav};

/// A sound for a test: what it is, and its sample at a second of the stretch.
struct Part {
    name: &'static str,
    kind: Kind,
    at: Box<dyn Fn(f64) -> [f64; 2]>,
}

fn part(name: &'static str, kind: Kind, at: impl Fn(f64) -> [f64; 2] + 'static) -> Part {
    Part {
        name,
        kind,
        at: Box::new(at),
    }
}

/// The sample at this frame, on both sides.
#[expect(clippy::cast_possible_truncation, reason = "a sample")]
fn both(own: &impl Fn(f64) -> f64, frame: u32) -> [f32; 2] {
    [own(f64::from(frame) / f64::from(RATE)) as f32; 2]
}

fn tone(hz: f64, gain: f64) -> impl Fn(f64) -> f64 {
    move |second| gain * (TAU * hz * second).sin()
}

/// Noise that is alike in every band of two octaves or so around its middle.
fn hiss(gain: f64) -> impl Fn(f64) -> f64 {
    move |second| {
        (0..60)
            .map(|nth| {
                let hz = 150.0 * 1.09_f64.powi(nth);
                (TAU * hz * second + f64::from(nth * nth)).sin()
            })
            .sum::<f64>()
            * gain
            / 30_f64.sqrt()
    }
}

fn fact(name: &str, kind: Kind) -> Fact {
    Fact {
        kind,
        name: name.to_owned(),
        line: None,
        on: None,
        at: None,
        tick: None,
        volume: 1.0,
        muffle: 0.0,
        held: false,
    }
}

/// Mix these for so long, as the engine's mix would hand them over.
fn heard(parts: &[Part], seconds: f64) -> (Recorder, Report) {
    let mut recorder = Recorder::new(60);
    for (key, part) in (0..).zip(parts) {
        recorder.tell(key, fact(part.name, part.kind));
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "samples"
    )]
    for frame in 0..(seconds * f64::from(RATE)) as u32 {
        let second = f64::from(frame) / f64::from(RATE);
        let mut whole = [0.0_f32; 2];
        for (key, part) in (0..).zip(parts) {
            let own = (part.at)(second).map(|sample| sample as f32);
            recorder.source(key, own);
            whole = [whole[0] + own[0], whole[1] + own[1]];
        }
        recorder.whole(whole);
        recorder.output(&[whole.map(|sample| sample.clamp(-1.0, 1.0))]);
    }
    let report = recorder.report(60.0);
    (recorder, report)
}

/// On between these seconds, and nothing else.
fn between(from: f64, to: f64, own: impl Fn(f64) -> f64) -> impl Fn(f64) -> f64 {
    move |second| {
        if (from..to).contains(&second) {
            own(second)
        } else {
            0.0
        }
    }
}

#[test]
fn a_voice_under_louder_music_is_hidden_by_it_and_one_beside_it_is_not() {
    let mixed = |voice: f64| {
        let voice = between(1.0, 2.0, tone(800.0, voice));
        let parts = [
            part("music/night: calm", Kind::Music, {
                let music = hiss(0.1);
                move |second| [music(second); 2]
            }),
            part("sounds/voice", Kind::Play, move |second| [voice(second); 2]),
        ];
        heard(&parts, 3.0).1
    };
    let quiet = mixed(0.02);
    let voice = quiet.sounds.iter().find(|own| own.name == "sounds/voice");
    let voice = voice.expect("the voice was measured");
    assert!(voice.through < 0.2, "{voice:?}");
    let hidden_by = voice.hidden_by.clone().expect("something hid it");
    // The music's layers are one thing to a listener.
    assert_eq!(hidden_by.0, "music/night");
    assert!((0.95..2.1).contains(&voice.plays[0].from) && voice.plays[0].to < 2.1);
    // As many decibels as the report says it is under, and half of it comes through.
    let raised = 0.02 * 10_f64.powf(f64::from(3.0 - voice.over) / 20.0);
    let raised = mixed(raised);
    let voice = raised.sounds.iter().find(|own| own.name == "sounds/voice");
    assert!(voice.expect("the voice").through >= 0.5, "{voice:?}");
}

#[test]
fn a_low_hum_does_not_hide_a_bell_but_the_quiet_of_a_room_hides_a_whisper() {
    let parts = [
        part("sounds/hum", Kind::Loop, |second| {
            [tone(110.0, 0.2)(second); 2]
        }),
        part("sounds/bell", Kind::Play, |second| {
            [0.0, tone(2500.0, 0.02)(second)]
        }),
        part("sounds/whisper", Kind::Play, |second| {
            [tone(1000.0, 0.0002)(second); 2]
        }),
    ];
    let (_, report) = heard(&parts, 1.0);
    let names: Vec<_> = report.sounds.iter().map(|own| own.name.as_str()).collect();
    assert_eq!(names, ["sounds/hum", "sounds/bell", "sounds/whisper"]);
    let [hum, bell, whisper] = &report.sounds[..] else {
        panic!("three sounds")
    };
    assert_eq!(hum.verdict(), "clear");
    assert_eq!(bell.verdict(), "clear");
    assert!(bell.side > 0.95 && hum.side.abs() < 0.01, "{bell:?}");
    assert!(whisper.verdict().starts_with("too quiet"), "{whisper:?}");
    // A tone at -34 dB in one ear, by the standard's own measure.
    assert!((bell.loudness + 34.6).abs() < 1.5, "{}", bell.loudness);
    assert!(report.words(true).unwrap().contains("on the right"));
}

#[test]
fn a_mix_that_is_too_loud_says_where_and_by_what() {
    let shriek = between(0.5, 0.8, tone(900.0, 1.4));
    let parts = [
        part("sounds/shriek", Kind::Play, move |second| {
            [shriek(second); 2]
        }),
        part("sounds/clock", Kind::Loop, |second| {
            [tone(500.0, 0.1)(second); 2]
        }),
    ];
    let (recorder, report) = heard(&parts, 2.0);
    let limited = report.limited.as_ref().expect("it is limited");
    assert_eq!(limited.by, ["sounds/shriek"]);
    assert_eq!(limited.spans.len(), 1);
    assert!((limited.spans[0].from - 0.5).abs() < 0.03 && (limited.over - 3.3).abs() < 0.5);
    // The file says it all again.
    let file = wav::write(&recorder.last(60.0), Some(&report));
    let read = wav::report(&file).expect("the report is in the file");
    assert_eq!(read.words(true), report.words(true));
}

#[test]
fn silence_is_told_and_so_is_the_last_stretch_alone() {
    let click = between(2.0, 2.05, tone(1000.0, 0.5));
    let (recorder, report) = heard(
        &[part("sounds/click", Kind::Play, move |s| [click(s); 2])],
        4.0,
    );
    assert_eq!(report.silent.len(), 2);
    assert!(
        (report.silent[0].to - 2.0).abs() < 0.11,
        "{:?}",
        report.silent
    );
    assert!(
        (report.silent[1].from - 2.1).abs() < 0.11,
        "{:?}",
        report.silent
    );
    let last = recorder.report(1.0);
    assert!((last.seconds - 1.0).abs() < 0.001 && last.sounds.is_empty());
    let told = last.to_string();
    assert!(
        told.starts_with("From second 3.0 to 4.0 of the run: 1.0 s of silence"),
        "{told}"
    );
}

/// A run that is longer than what is kept: its report says so first, and its seconds are the run's.
#[test]
fn a_stretch_that_lost_its_beginning_says_so() {
    let click = || between(2.7, 2.75, tone(1000.0, 0.5));
    let run = |whole: bool| {
        let mut recorder = Recorder::new(1);
        if whole {
            recorder.keep_all();
        }
        let click = click();
        for frame in 0..RATE * 3 {
            if frame == RATE * 5 / 2 {
                recorder.tell(0, fact("sounds/click", Kind::Play));
            }
            let own = both(&click, frame);
            recorder.source(0, own);
            recorder.whole(own);
            recorder.output(&[own]);
        }
        recorder.report(f64::INFINITY)
    };
    let (part, whole) = (run(false), run(true));
    assert!((whole.from, whole.left_out) == (0.0, 0.0) && (whole.seconds - 3.0).abs() < 0.001);
    assert!((part.from - 2.0).abs() < 0.03 && (part.left_out - part.from).abs() < 0.001);
    let told = part.to_string();
    let first = told.lines().next().expect("a first line");
    assert!(
        first.starts_with("From second 2.0 to 3.0 of the run, without the 2.0 s before that"),
        "{first}"
    );
    // The click, its silence and the loudest moment are where they were in the run.
    for (own, other) in [
        (part.sounds[0].plays[0].from, whole.sounds[0].plays[0].from),
        (part.sounds[0].when[0].from, whole.sounds[0].when[0].from),
        (part.silent[0].to, whole.silent[0].to),
        (part.loudest.at, whole.loudest.at),
    ] {
        assert!((own - other).abs() < 0.11, "{own} is not {other}");
    }
}

/// What was asked for and made no sound is told apart from what sounded, and from what ended before.
#[test]
fn a_source_without_a_sound_is_remembered() {
    let mut recorder = Recorder::new(1);
    recorder.tell(0, fact("sounds/lamp", Kind::Loop));
    recorder.tell(1, fact("sounds/gone", Kind::Loop));
    recorder.tell(2, fact("sounds/mute", Kind::Play));
    recorder.tell(3, fact("sounds/hum", Kind::Loop));
    recorder.tell(4, fact("sounds/refused", Kind::Play));
    recorder.refuse(4);
    let names = |recorder: &Recorder| {
        let all = recorder.soundless(1.0).into_iter();
        all.map(|own| own.fact.name).collect::<Vec<_>>()
    };
    assert_eq!(names(&recorder).len(), 4);
    let hum = tone(200.0, 0.2);
    for frame in 0..RATE * 3 {
        if frame == RATE / 2 {
            recorder.end(1);
        }
        let own = both(&hum, frame);
        recorder.source(3, own);
        recorder.whole(own);
        recorder.output(&[own]);
    }
    assert_eq!(names(&recorder), ["sounds/lamp"]);
    let lamp = &recorder.soundless(1.0)[0];
    assert!(lamp.at < 0.01 && lamp.since > 2.9, "{lamp:?}");
}

/// Only what goes over the top counts as clipping, however long the mix is near it.
#[test]
fn a_mix_that_is_near_the_top_for_long_clips_only_where_it_goes_over() {
    let over = between(0.5, 0.52, tone(900.0, 0.3));
    let parts = [
        part("sounds/organ", Kind::Loop, |second| {
            [tone(900.0, 0.85)(second); 2]
        }),
        part("sounds/tick", Kind::Play, move |second| [over(second); 2]),
    ];
    let limited = heard(&parts, 2.0).1.limited.expect("it is limited");
    assert!(limited.over > 0.0 && limited.seconds < 0.1, "{limited:?}");
}

/// The echo is as loud as what it answers, and comes after it.
#[test]
fn the_echo_is_told_last() {
    let parts = [
        part("the echo of the place", Kind::Echo, |second| {
            [tone(500.0, 0.4)(second); 2]
        }),
        part("sounds/knock", Kind::Play, |second| {
            [tone(500.0, 0.1)(second); 2]
        }),
    ];
    let (_, report) = heard(&parts, 1.0);
    assert_eq!(report.sounds[1].kind, Kind::Echo);
}
