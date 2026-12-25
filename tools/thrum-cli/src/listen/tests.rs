use std::path::Path;

use thrum_hearing::{RATE, wav};

use super::{asked, tell};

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
    let nothing = tell(Path::new("shot.wav"), b"RIFF", false, None);
    assert!(nothing.is_err());
}
