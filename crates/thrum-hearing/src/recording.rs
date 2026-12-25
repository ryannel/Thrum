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
    let begins = frames.iter().position(|frame| !is_still(*frame, peak));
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

/// How the end of a recording leads to what comes after it where it goes round.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Join {
    /// How sharply the wave breaks there, when that is heard as a click each time. 1 is full scale,
    /// and 0 is a join that nobody hears.
    pub click: f32,
    /// Seconds of nothing there, when they are more than any it has elsewhere and so are heard as a
    /// hole each time.
    pub hole: f32,
}

/// Look at how `end`, the last frames of a recording at 48 kHz, leads to `again`, those it goes on
/// with. Of a recording that begins again at its first frame both are the whole of it.
#[must_use]
pub fn join(end: &[[f32; 2]], again: &[[f32; 2]]) -> Join {
    /// Frames on each side of the join that it is compared with, 20 ms.
    const BESIDE: usize = 960;
    if end.len() < BESIDE || again.len() < BESIDE {
        return Join::default();
    }
    let near = [&end[end.len() - BESIDE..], &again[..BESIDE]].concat();
    let bend = |frames: &[[f32; 2]]| {
        let ear = |ear: usize| (frames[0][ear] - 2.0 * frames[1][ear] + frames[2][ear]).abs();
        ear(0).max(ear(1))
    };
    let (mut across, mut beside) = (0.0_f32, 0.0_f32);
    for (at, frames) in near.windows(3).enumerate() {
        // The two that hold frames of both sides.
        let most = if (BESIDE - 2..BESIDE).contains(&at) {
            &mut across
        } else {
            &mut beside
        };
        *most = most.max(bend(frames));
    }
    // What is sharper than all beside it, and no fainter than 46 decibels under full scale, stands out.
    let clicks = across > 0.005 && across > beside * 4.0;

    let highest = |frames: &[[f32; 2]]| {
        let samples = frames.as_flattened().iter();
        samples.fold(0.0_f32, |high, sample| high.max(sample.abs()))
    };
    let peak = highest(end).max(highest(again));
    // The frames at the front that are still, and the longest stretch of them further on.
    let stills = |frames: &mut dyn Iterator<Item = &[f32; 2]>| {
        let (mut first, mut inside, mut run, mut heard) = (0, 0, 0, false);
        for frame in frames {
            if is_still(*frame, peak) {
                run += 1;
                continue;
            }
            *(if heard { &mut inside } else { &mut first }) = run.max(inside);
            (run, heard) = (0, true);
        }
        (if heard { first } else { run }, inside)
    };
    let (last, before) = stills(&mut end.iter().rev());
    let (first, after) = stills(&mut again.iter());
    let hole = (last + first) as f32 / RATE as f32;
    let inside = before.max(after) as f32 / RATE as f32;
    Join {
        click: if clicks { across } else { 0.0 },
        hole: if hole > 0.1 && hole > inside * 1.5 {
            hole
        } else {
            0.0
        },
    }
}

impl Join {
    /// What is wrong with it, in words that say what to do.
    #[must_use]
    pub fn faults(self) -> Vec<String> {
        let mut faults = Vec::new();
        if self.click > 0.0 {
            faults.push(
                "clicks each time it goes round, because its end does not lead to its beginning: cut it where the wave does, or fade its end into its beginning"
                    .to_owned(),
            );
        }
        if self.hole > 0.0 {
            faults.push(format!(
                "is still for {:.2} s each time it goes round: cut the nothing off its ends",
                self.hole
            ));
        }
        faults
    }
}

/// Whether this frame is so far under the peak that nothing is heard in it.
fn is_still(frame: [f32; 2], peak: f32) -> bool {
    frame.iter().all(|sample| sample.abs() <= peak * 0.01)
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

    /// A second of a tone that comes to so many turns.
    fn turns(turns: f32) -> Vec<[f32; 2]> {
        (0..RATE)
            .map(|at| at as f32 / RATE as f32 * turns * std::f32::consts::TAU)
            .map(|turned| [0.4 * turned.cos(); 2])
            .collect()
    }

    #[test]
    fn a_loop_says_whether_its_end_leads_to_its_beginning() {
        let faults = |frames: &[[f32; 2]]| join(frames, frames).faults();
        assert_eq!(faults(&turns(220.0)), Vec::<String>::new());
        // A quarter of a turn too many.
        let clicks = turns(220.25);
        assert!(join(&clicks, &clicks).click > 0.3);
        assert!(faults(&clicks)[0].contains("clicks each time"));
        assert_eq!(look(&clicks).faults(), Vec::<String>::new());
        // Nothing at its end, as some programs leave it.
        let still = |frames: usize| vec![[0.0; 2]; frames];
        let late = [turns(220.0), still(9_600)].concat();
        let told = faults(&late);
        assert!(told.iter().any(|own| own.contains("0.20 s")), "{told:?}");
        // One that is still for longer inside is meant to be.
        let drips = [turns(220.0), still(30_000), late].concat();
        assert!(join(&drips, &drips).hole <= 0.0);
        assert!(join(&still(48_000), &still(48_000)).hole > 1.0);
        assert_eq!(join(&[], &[]), Join::default());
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
