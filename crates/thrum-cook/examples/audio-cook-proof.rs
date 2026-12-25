//! Rebuild retained audio cooker regression fixtures.
use std::{error::Error, io::Write, path::Path};

use thrum_cook::{AudioKind, cook_audio};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [mode, pcm] if mode == "digest" => {
            writeln!(
                std::io::stdout().lock(),
                "{}",
                blake3::hash(&thrum_cook::fs::read(pcm)?).to_hex()
            )?;
            Ok(())
        }
        [mode, source, output] if mode == "sound" => cook(source, output, AudioKind::Sound),
        [mode, source, output, loop_seconds] if mode == "music" => cook(
            source,
            output,
            AudioKind::Music {
                loop_seconds: Some(loop_seconds.parse()?),
            },
        ),
        _ => Err(
            "expected sound <source> <output>, or music <source> <output> <loop-seconds>".into(),
        ),
    }
}

fn cook(source: &str, output: &str, kind: AudioKind) -> Result<(), Box<dyn Error>> {
    thrum_cook::fs::write(
        output,
        cook_audio(Path::new(source), &thrum_cook::fs::read(source)?, kind)?,
    )?;
    Ok(())
}
