use std::path::Path;

use thrum_hearing::{Fact, Kind, RATE, Recorder, wav};

use super::{Own, asked, of_its_own, picture, tell};

fn tone(gain: f32, seconds: u32) -> Vec<[f32; 2]> {
    (0..RATE * seconds)
        .map(|at| [(gain * (at as f32 * 0.06).sin()).clamp(-1.0, 1.0); 2])
        .collect()
}

#[test]
fn the_command_plays_a_game_or_tells_of_a_file_and_never_both() {
    let words = |line: &str| {
        line.split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let read = |line: &str| asked(&words(line));
    assert!(read("").is_ok_and(|own| own.file.is_none()));
    assert!(read("--for 30 --scene Cellar --out a.wav --all").is_ok());
    assert!(read("night.wav --all").is_ok_and(|own| own.all));
    for refused in [
        "--for 90",
        "--for 5 --plan a.json",
        "night.wav --for 5",
        "a.wav b.wav",
        "--loud",
    ] {
        assert!(read(refused).is_err(), "{refused}");
    }
}

#[test]
fn a_recording_is_told_of_with_what_is_wrong_with_it() {
    let clips = wav::write(&tone(4.0, 1), None);
    let told = tell(Path::new("shot.wav"), &clips, false, None).expect("a WAV file");
    assert!(
        told.text.contains("the recording itself clips"),
        "{}",
        told.text
    );
    let answer = told.answer().expect("a picture");
    assert!(
        answer["images"][0]
            .as_str()
            .is_some_and(|png| png.len() > 1000)
    );
    let fine = wav::write(&tone(0.3, 1), None);
    let told = tell(Path::new("shot.wav"), &fine, false, None).expect("a WAV file");
    assert!(!told.text.contains("clips"), "{}", told.text);
    let quiet = wav::write(&tone(0.003, 1), None);
    let told = tell(Path::new("shot.wav"), &quiet, false, None).expect("a WAV file");
    assert!(told.text.contains("too quiet"), "{}", told.text);
    let nothing = tell(Path::new("shot.wav"), b"RIFF", false, None);
    assert!(nothing.is_err());
}

#[test]
fn a_picture_never_takes_the_place_of_one_beside_the_recording() {
    let folder = Path::new("music");
    let picture = of_its_own(folder, &folder.join("cover.wav"));
    assert_eq!(picture, folder.join("cover.listen.png"));
}

/// Two runs at once have files of their own, and the name is free again when a run has ended.
#[test]
fn a_run_shares_its_files_with_no_other() {
    let scratch = thrum_test_support::Scratch::new("listen-own");
    let take = || Own::take(scratch.path(), "heard").expect("a name");
    let (first, second) = (take(), take());
    let folder = scratch.path().join("target/listen");
    assert_eq!(first.file("wav"), folder.join("heard.wav"));
    assert_eq!(second.file("plan.json"), folder.join("heard-2.plan.json"));
    drop(first);
    assert_eq!(take().file("wav"), folder.join("heard.wav"));
}

/// A name that is wider than the page, and a stretch from the end of a longer run.
#[test]
fn a_page_has_room_for_any_name_and_any_stretch() {
    let mut recorder = Recorder::new(1);
    let fact = Fact {
        kind: Kind::Loop,
        name: format!("sounds/{}", "w".repeat(300)),
        line: None,
        on: None,
        at: None,
        tick: None,
        volume: 1.0,
        muffle: 0.0,
        held: false,
    };
    recorder.tell(0, fact);
    for (at, frame) in tone(0.3, 3).into_iter().enumerate() {
        // It sounds in the last half second of three.
        let own = if at < RATE as usize * 5 / 2 {
            [0.0; 2]
        } else {
            frame
        };
        recorder.source(0, own);
        recorder.whole(own);
        recorder.output(&[own]);
    }
    let report = recorder.report(1.0);
    assert!((report.from - 2.0).abs() < 0.001, "{report}");
    let page = picture::draw("heard.wav", &recorder.last(1.0), &report);
    // Its bar begins in the middle of the plots, which are from 260 to 1220.
    let [before, after] = [500, 1000].map(|x| *page.get_pixel(x, 450));
    assert!(before != after, "{before:?}");
}
