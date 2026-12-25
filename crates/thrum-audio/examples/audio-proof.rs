//! Silent native reference and Mac owner-loop proof driver.

use std::{
    error::Error,
    io::{self, Write},
};

use thrum_audio::diagnostics::{Digest, ReferenceRun, TurningRun};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().ok_or("missing mode")?;
    let mut output = io::BufWriter::new(io::stdout().lock());
    match mode.as_str() {
        "reference" | "reference-bits" | "turning" | "turning-bits" | "echoing"
        | "echoing-bits" => {
            let frames = args.next().ok_or("missing pull size")?.parse()?;
            let bits = mode.ends_with("-bits");
            if mode.starts_with("turning") {
                let mut turning = TurningRun::new()?;
                fold(frames, bits, &mut output, |samples| turning.pull(samples))?;
            } else if mode.starts_with("echoing") {
                let mut echoing = TurningRun::echoing()?;
                fold(frames, bits, &mut output, |samples| echoing.pull(samples))?;
            } else {
                let mut reference = ReferenceRun::default();
                fold(frames, bits, &mut output, |samples| reference.pull(samples))?;
            }
        }
        "owner" => {
            owner(&mut output)?;
        }
        _ => return Err("expected reference, turning or echoing, any with -bits, or owner".into()),
    }
    output.flush()?;
    Ok(())
}

fn fold(
    frames: usize,
    bits: bool,
    result: &mut impl Write,
    mut pull: impl FnMut(&mut [f32]) -> usize,
) -> io::Result<()> {
    if !(1..=4096).contains(&frames) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "pull size must be in 1 to 4096",
        ));
    }
    let mut output = vec![0.0; 8192];
    let mut digest = Digest::default();
    loop {
        let count = pull(&mut output[..frames * 2]);
        if count == 0 {
            break;
        }
        let samples = &output[..count * 2];
        if bits {
            for sample in samples {
                writeln!(result, "{:08x}", sample.to_bits())?;
            }
        } else {
            digest.write(samples);
        }
    }
    if !bits {
        writeln!(result, "{:016x}", digest.finish())?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn owner(result: &mut impl Write) -> Result<(), Box<dyn Error>> {
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    use thrum_audio::{
        Config, Fate, Handle, Play, SAMPLE_RATE,
        output::{AppleOutput, OutputMode, OutputState},
    };

    let (mut handle, mix) = Handle::new(Config::default())?;
    let mut pcm = Vec::with_capacity(64 * 2);
    for i in 0_i16..64 {
        pcm.push(1000 + i * 37);
        pcm.push(-(2000 + i * 29));
    }
    let expected: Vec<f32> = pcm.iter().map(|&s| f32::from(s) / 32_768.0).collect();
    let sound = handle.add_sound(Arc::from(pcm), 2)?;

    let mut output = AppleOutput::new(
        mix,
        OutputMode::Silenced {
            frames: SAMPLE_RATE as usize * 5,
        },
    );
    output.open()?;

    let mut running_throughout = output.state().0 == OutputState::Running;
    let mut epoch_stable = output.state().1 == 0;

    let play_number = handle.play(Play::new(sound, 1));
    handle.update();

    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(20));
        output.service()?;
        let (state, epoch) = output.state();
        running_throughout &= state == OutputState::Running;
        epoch_stable &= epoch == 0;
    }

    let (final_state, final_epoch) = output.state();
    let tries = output.open_attempts();
    let tap = output.tap().ok_or("silenced output missing tap")?;
    output.close();

    let mut play_started = false;
    handle.read_outcomes(|outcome| {
        if outcome.number == play_number && outcome.fate == Fate::Started {
            play_started = true;
        }
    });

    let tapped_frames = tap.samples.len() / 2;
    let expected_frames = expected.len() / 2;
    let mut occurrences = 0_usize;
    let mut first_offset = None;
    if tapped_frames >= expected_frames {
        for frame in 0..=(tapped_frames - expected_frames) {
            let slice = &tap.samples[frame * 2..(frame + expected_frames) * 2];
            if slice
                .iter()
                .zip(&expected)
                .all(|(a, b)| a.to_bits() == b.to_bits())
            {
                occurrences += 1;
                if first_offset.is_none() {
                    first_offset = Some(frame);
                }
            }
        }
    }
    let silence_around = first_offset.is_some_and(|offset| {
        let before = &tap.samples[..offset * 2];
        let after = &tap.samples[(offset + expected_frames) * 2..];
        before.iter().all(|s| s.to_bits() == 0) && after.iter().all(|s| s.to_bits() == 0)
    });
    let samples_match = play_started && occurrences == 1 && silence_around;

    writeln!(
        result,
        "state={final_state:?} running_throughout={running_throughout}"
    )?;
    writeln!(result, "epoch={final_epoch} epoch_stable={epoch_stable}")?;
    writeln!(result, "tries={tries}")?;
    writeln!(
        result,
        "comparison=match:{samples_match} play_started:{play_started} occurrences:{occurrences} silence_around:{silence_around} offset_frames:{first_offset:?} tapped_frames:{tapped_frames}"
    )?;

    if !(running_throughout && epoch_stable && tries == 1 && samples_match) {
        return Err("owner proof failed".into());
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn owner(_result: &mut impl Write) -> Result<(), Box<dyn Error>> {
    Err("owner mode requires macOS".into())
}
