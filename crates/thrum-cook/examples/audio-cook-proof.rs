//! Silent audio cooker fixture and cost driver.
use std::{error::Error, io::Write, path::Path, time::Instant};

use thrum_cook::{AudioKind, cook_audio};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [mode] if mode == "costs" => costs(),
        [mode, pcm] if mode == "digest" => {
            writeln!(
                std::io::stdout().lock(),
                "{}",
                blake3::hash(&std::fs::read(pcm)?).to_hex()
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
            "expected costs, sound <source> <output>, or music <source> <output> <loop-seconds>"
                .into(),
        ),
    }
}

fn cook(source: &str, output: &str, kind: AudioKind) -> Result<(), Box<dyn Error>> {
    std::fs::write(
        output,
        cook_audio(Path::new(source), &std::fs::read(source)?, kind)?,
    )?;
    Ok(())
}

fn costs() -> Result<(), Box<dyn Error>> {
    let mut output = std::io::stdout().lock();
    write!(output, "{{")?;
    for channels in [1, 2] {
        let tone = one_second_wav(channels);
        let start = Instant::now();
        let sound = cook_audio(Path::new("one-second.wav"), &tone, AudioKind::Sound)?;
        let elapsed = start.elapsed().as_secs_f64();
        let music = cook_audio(
            Path::new("one-second.wav"),
            &tone,
            AudioKind::Music { loop_seconds: None },
        )?;
        let name = if channels == 1 { "mono" } else { "stereo" };
        write!(
            output,
            "\"{name}_sound_bytes\":{},\"{name}_music_bytes\":{},",
            sound.len(),
            music.len()
        )?;
        if channels == 1 {
            write!(output, "\"wav_seconds\":{elapsed},")?;
        }
    }
    let source = include_bytes!("../tests/fixtures/audio/tone-48000-1.ogg");
    let start = Instant::now();
    let sound = cook_audio(Path::new("tone-48000-1.ogg"), source, AudioKind::Sound)?;
    let elapsed = start.elapsed().as_secs_f64();
    assert_eq!(
        thrum_asset::audio::SoundProduct::open(&sound)?.frames(),
        48_000
    );
    writeln!(output, "\"ogg_seconds\":{elapsed}}}")?;
    Ok(())
}

fn one_second_wav(channels: u16) -> Vec<u8> {
    let align = 2 * channels;
    let size = 48_000 * u32::from(align);
    let mut bytes = Vec::with_capacity(size as usize + 44);
    bytes.extend(b"RIFF");
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(channels.to_le_bytes());
    bytes.extend(48_000_u32.to_le_bytes());
    bytes.extend(size.to_le_bytes());
    bytes.extend(align.to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    for frame in 0..48_000 {
        let sample = ((frame % 48) - 24) * 500;
        let sample = i16::try_from(sample).expect("bounded original PCM");
        for _ in 0..channels {
            bytes.extend(sample.to_le_bytes());
        }
    }
    bytes
}
