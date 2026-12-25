//! What one recording is like by itself, and what is wrong with it.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::{RATE, SILENCE, meter};

/// A recording by itself.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recording {
    /// How long it is.
    pub seconds: f32,
    /// The loudest 400 ms of it, in LUFS.
    pub loudness: f32,
    /// Its true peak in dBTP.
    pub peak: f32,
    /// Seconds of it that stand flat at full scale: it was recorded or made too loud, and no volume
    /// mends it.
    pub flat: f32,
    /// Seconds before anything is heard in it.
    pub late: f32,
    /// How many decibels louder its right side is than its left.
    pub right: f32,
}

/// A recording whose loudest moment is under this, in LUFS, is lost under anything else in a game,
/// whose volumes only turn a sound down.
const FAINT: f32 = -45.0;
/// How many samples have to stand at full scale one after another to be heard as a fault.
const FLAT: usize = 4;

/// Look at a recording at 48 kHz.
#[must_use]
pub fn look(frames: &[[f32; 2]]) -> Recording {
    let seconds = |frames: usize| frames as f32 / RATE as f32;
    let peak = frames
        .iter()
        .flatten()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    let mut flat = 0;
    let mut run = [0_usize; 2];
    for pair in frames.windows(2) {
        let mut here = false;
        for (ear, run) in run.iter_mut().enumerate() {
            let at_the_top = pair[1][ear].abs() >= 0.985;
            #[expect(
                clippy::float_cmp,
                reason = "samples cut off at one level are the same"
            )]
            let stands = at_the_top && pair[0][ear] == pair[1][ear];
            *run = if stands { *run + 1 } else { 0 };
            here |= *run + 1 >= FLAT;
        }
        flat += usize::from(here);
    }
    // What is 40 decibels under its peak is where it begins to be heard.
    let begins = frames
        .iter()
        .position(|frame| frame.iter().any(|sample| sample.abs() > peak * 0.01));
    let power = |ear: usize| {
        frames
            .iter()
            .map(|frame| f64::from(frame[ear]).powi(2))
            .sum::<f64>()
    };
    let loudness = meter::loudness(frames.iter());
    Recording {
        seconds: seconds(frames.len()),
        loudness: loudness.momentary.iter().copied().fold(SILENCE, f32::max),
        peak: meter::true_peak(frames.iter()),
        flat: seconds(flat),
        late: seconds(begins.unwrap_or(0)),
        right: crate::decibels(power(1) + 1e-9) - crate::decibels(power(0) + 1e-9),
    }
}

impl Recording {
    /// A recording whose true peak is under this, in dBTP, is silent.
    pub const SILENT: f32 = -60.0;

    /// What is wrong with it, in words that say what to do.
    #[must_use]
    pub fn faults(&self) -> Vec<String> {
        let mut faults = Vec::new();
        if self.peak < Self::SILENT {
            faults.push("the recording is silent".to_owned());
            return faults;
        }
        if self.loudness < FAINT {
            let mut fault = format!(
                "the recording is too quiet, {:.0} LUFS at its loudest, and a volume of 1 plays it no louder",
                self.loudness
            );
            // One decibel is left to the top.
            let room = -1.0 - self.peak;
            if room >= 1.0 {
                let _written = write!(
                    fault,
                    ": raise the file itself, which has room for {room:.0} dB"
                );
            }
            faults.push(fault);
        }
        // The top of a slow tone at exactly full scale stands still for a sample or two as well.
        if self.flat > 0.0005 && self.flat > self.seconds * 0.003 {
            faults.push(format!(
                "the recording itself clips, flat at full scale for {:.0} ms of it, and no volume mends that: make or record it again quieter",
                (self.flat * 1000.0).max(1.0)
            ));
        }
        if self.late >= 0.04 {
            faults.push(format!(
                "the recording begins with {:.2} s of nothing, so it is heard that much late: cut them off",
                self.late
            ));
        }
        if self.right.abs() > 12.0 {
            faults.push(format!(
                "the recording is on its {} side alone. Played at a place it comes from the place; played without one it comes from that side",
                if self.right > 0.0 { "right" } else { "left" }
            ));
        }
        faults
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(gain: f32, silent: usize) -> Vec<[f32; 2]> {
        (0..24_000)
            .map(|at| {
                let on = if at < silent { 0.0 } else { gain };
                [(on * (at as f32 * 0.05).sin()).clamp(-1.0, 1.0); 2]
            })
            .collect()
    }

    #[test]
    fn a_recording_says_what_is_wrong_with_it() {
        assert_eq!(look(&tone(0.5, 0)).faults(), Vec::<String>::new());
        let clips = look(&tone(3.0, 0));
        assert!(clips.flat > 0.2, "{clips:?}");
        assert!(clips.faults()[0].contains("itself clips"));
        let late = look(&tone(0.5, 9600));
        assert!((late.late - 0.2).abs() < 0.01, "{late:?}");
        assert_eq!(look(&tone(0.0, 0)).faults(), ["the recording is silent"]);
        let quiet = look(&tone(0.003, 0)).faults();
        assert_eq!(quiet.len(), 1, "{quiet:?}");
        assert!(
            quiet[0].contains("too quiet") && quiet[0].contains("room for 49 dB"),
            "{quiet:?}"
        );
        let left: Vec<_> = tone(0.5, 0).iter().map(|[l, _]| [*l, 0.0]).collect();
        assert!(look(&left).faults()[0].contains("left side alone"));
    }
}
