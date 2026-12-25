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

/// Mix these for so long, as the engine's mix would hand them over.
fn heard(parts: &[Part], seconds: f64) -> (Recorder, Report) {
    let mut recorder = Recorder::new(60);
    for (key, part) in (0..).zip(parts) {
        recorder.tell(
            key,
            Fact {
                kind: part.kind,
                name: part.name.to_owned(),
                line: None,
                on: None,
                at: None,
                tick: None,
                volume: 1.0,
                muffle: 0.0,
            },
        );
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
    assert!(last.to_string().contains("1.0 s of silence"), "{last}");
}
