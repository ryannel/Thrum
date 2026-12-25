//! Sounds that are computed from a few numbers, to hear a game before its recordings are made.
//!
//! Each is a file beside the recordings, such as `knock.standin.ron`, and cooks into a sound like
//! any other. They are plain on purpose: a finished game replaces each with a recording of its name.

use std::{f64::consts::TAU, path::Path};

use thrum_asset::audio::SAMPLE_RATE;

const RATE: f64 = SAMPLE_RATE as f64;

/// How a stand-in's file name ends.
const ENDS: &str = ".standin.ron";

/// Whether a file describes a stand-in.
pub(crate) fn is_stand_in(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.len() > ENDS.len() && name.ends_with(ENDS))
}

fn half() -> f64 {
    0.5
}

fn a_second() -> f64 {
    1.0
}

/// One stand-in with its knobs. Those that go from 0 to 1 are in the middle when left out, and
/// `take` gives another one of the same kind, for a sound that is heard often.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
enum StandIn {
    /// Something struck once: a door, a crate, a table.
    Knock {
        /// From a tap on a box to a fist on a door.
        #[serde(default = "half")]
        weight: f64,
        /// From cloth to bare wood.
        #[serde(default = "half")]
        hardness: f64,
        #[serde(default)]
        take: u32,
    },
    /// A foot put down.
    Step {
        #[serde(default = "half")]
        weight: f64,
        /// From stone to grass.
        #[serde(default = "half")]
        softness: f64,
        #[serde(default)]
        take: u32,
    },
    /// Wood or a hinge that gives.
    Creak {
        #[serde(default = "a_second")]
        seconds: f64,
        /// From a floorboard to a small hinge.
        #[serde(default = "half")]
        pitch: f64,
        #[serde(default)]
        take: u32,
    },
    /// A switch, a button, a latch.
    Click {
        #[serde(default = "half")]
        pitch: f64,
        /// From a rubber key to a steel latch.
        #[serde(default = "half")]
        hardness: f64,
    },
    /// Something rung: a coin, a bell, a find.
    Chime {
        /// Its pitch in Hz.
        #[serde(default = "chime")]
        hz: f64,
        /// How long it rings.
        #[serde(default = "a_second")]
        seconds: f64,
    },
    /// A lamp, an engine, a machine. It loops without a seam.
    Hum {
        /// Its pitch in Hz.
        #[serde(default = "mains")]
        hz: f64,
        /// From a transformer to an engine.
        #[serde(default = "half")]
        roughness: f64,
    },
    /// Wind. It loops without a seam.
    Gust {
        /// How much it swells and falls.
        #[serde(default = "half")]
        gusts: f64,
        /// How much it whistles.
        #[serde(default = "half")]
        howl: f64,
        #[serde(default)]
        take: u32,
    },
}

fn chime() -> f64 {
    1320.0
}

fn mains() -> f64 {
    100.0
}

/// Compute the stand-in that a file describes: its samples, one ear for both.
pub(super) fn compute(text: &str) -> Result<Vec<i16>, String> {
    let read: StandIn = ron::from_str(text).map_err(|error| error.to_string())?;
    read.check()?;
    let samples = read.samples();
    let highest = samples
        .iter()
        .fold(1e-9_f64, |high, own| high.max(own.abs()));
    // A loop goes on under everything else, so it is quieter than what is heard once.
    let gain = if read.loops() { 0.22 } else { 0.6 } / highest;
    #[expect(clippy::cast_possible_truncation, reason = "a sample within 16 bits")]
    let quantized = |own: f64| (own * gain * 32_767.0).round() as i16;
    Ok(samples.into_iter().map(quantized).collect())
}

/// Chance that is the same wherever it is cooked.
struct Chance(u64);

impl Chance {
    /// From -1 to 1.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 / (1_u64 << 52) as f64 - 1.0
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "at most half a minute of samples"
)]
fn frames(seconds: f64) -> usize {
    (seconds * RATE) as usize
}

/// A place that rings at one pitch when it is struck.
struct Ring {
    back: [f64; 2],
    kept: [f64; 2],
    gain: f64,
}

impl Ring {
    /// Rings at `hz` and is 60 dB quieter after so many seconds.
    fn new(hz: f64, seconds: f64) -> Self {
        let fall = 0.001_f64.powf(1.0 / (seconds * RATE));
        let turn = TAU * hz.min(RATE * 0.45) / RATE;
        Self {
            back: [2.0 * fall * turn.cos(), -fall * fall],
            kept: [0.0; 2],
            gain: turn.sin(),
        }
    }

    fn pass(&mut self, struck: f64) -> f64 {
        let now = struck * self.gain + self.back[0] * self.kept[0] + self.back[1] * self.kept[1];
        self.kept = [now, self.kept[0]];
        now
    }
}

/// Takes the treble over a pitch away.
struct Dull {
    share: f64,
    kept: [f64; 2],
}

impl Dull {
    fn new(hz: f64) -> Self {
        Self {
            share: 1.0 - (-TAU * hz / RATE).exp(),
            kept: [0.0; 2],
        }
    }

    fn pass(&mut self, sound: f64) -> f64 {
        self.kept[0] += (sound - self.kept[0]) * self.share;
        self.kept[1] += (self.kept[0] - self.kept[1]) * self.share;
        self.kept[1]
    }
}

/// Something struck with a grain of noise that is over in so many seconds, whose parts ring.
fn struck(long: f64, contact: f64, dull: f64, rings: &[(f64, f64, f64)], take: u64) -> Vec<f64> {
    let mut chance = Chance(take);
    let mut dull = Dull::new(dull);
    let mut parts: Vec<_> = rings
        .iter()
        .map(|&(hz, seconds, loud)| {
            // No two strokes are quite the same.
            (
                Ring::new(hz * (1.0 + 0.04 * chance.next()), seconds),
                loud * (1.0 + 0.3 * chance.next()),
            )
        })
        .collect();
    let long = frames(long);
    (0..long)
        .map(|frame| {
            let at = frame as f64 / RATE;
            let grain = dull.pass(chance.next() * (-at / contact).exp());
            let ringing: f64 = parts
                .iter_mut()
                .map(|(ring, loud)| ring.pass(grain) * *loud)
                .sum();
            // It ends in silence, not in a click.
            let left = ((long - frame) as f64 / 480.0).min(1.0);
            (ringing * 14.0 + grain) * left
        })
        .collect()
}

impl StandIn {
    fn loops(self) -> bool {
        matches!(self, Self::Hum { .. } | Self::Gust { .. })
    }

    fn check(self) -> Result<(), String> {
        let share = |name: &str, value: f64| {
            let fine = (0.0..=1.0).contains(&value);
            (!fine).then(|| format!("{name} goes from 0 to 1, and is {value}"))
        };
        let seconds = |most: f64, value: f64| {
            let fine = (0.05..=most).contains(&value);
            (!fine).then(|| format!("seconds goes from 0.05 to {most}, and is {value}"))
        };
        let hz = |low: f64, high: f64, value: f64| {
            let fine = (low..=high).contains(&value);
            (!fine).then(|| format!("hz goes from {low} to {high}, and is {value}"))
        };
        let wrong = match self {
            Self::Knock {
                weight, hardness, ..
            } => share("weight", weight).or(share("hardness", hardness)),
            Self::Step {
                weight, softness, ..
            } => share("weight", weight).or(share("softness", softness)),
            Self::Creak {
                seconds: long,
                pitch,
                ..
            } => seconds(5.0, long).or(share("pitch", pitch)),
            Self::Click { pitch, hardness } => {
                share("pitch", pitch).or(share("hardness", hardness))
            }
            Self::Chime {
                hz: own,
                seconds: long,
            } => hz(100.0, 8000.0, own).or(seconds(8.0, long)),
            Self::Hum { hz: own, roughness } => {
                hz(30.0, 1000.0, own).or(share("roughness", roughness))
            }
            Self::Gust { gusts, howl, .. } => share("gusts", gusts).or(share("howl", howl)),
        };
        wrong.map_or(Ok(()), Err)
    }

    fn samples(self) -> Vec<f64> {
        match self {
            Self::Knock {
                weight,
                hardness,
                take,
            } => {
                let deep = 260.0 * 0.32_f64.powf(weight);
                let long = 0.12 + 0.25 * weight;
                let rings = [
                    (deep, long, 1.0),
                    (deep * 1.83, long * 0.6, 0.7),
                    (deep * 3.1, long * 0.4, 0.5 * hardness),
                    (deep * 6.7, long * 0.25, 0.8 * hardness),
                ];
                let dull = 600.0 * 20.0_f64.powf(hardness);
                struck(long + 0.15, 0.004, dull, &rings, 11 + u64::from(take))
            }
            Self::Step {
                weight,
                softness,
                take,
            } => {
                let heel = 130.0 * 0.5_f64.powf(weight);
                let rings = [
                    (heel, 0.09, 1.0),
                    (heel * 2.7, 0.05, 0.8 * (1.0 - softness)),
                    (1100.0, 0.03, 0.6 * (1.0 - softness)),
                ];
                let dull = 9000.0 * 0.15_f64.powf(softness);
                let contact = 0.006 + 0.02 * softness;
                let seed = 101 + u64::from(take);
                let heel = struck(0.28, contact, dull, &rings, seed);
                // The toe comes down after the heel.
                let toe = struck(0.2, contact * 1.6, dull * 1.4, &rings[1..], seed + 7000);
                let after = frames(0.07 + 0.02 * softness);
                let toe = |frame: usize| toe.get(frame.wrapping_sub(after)).copied();
                let both = heel.iter().enumerate();
                both.map(|(frame, own)| own + 0.45 * toe(frame).unwrap_or(0.0))
                    .collect()
            }
            Self::Creak {
                seconds,
                pitch,
                take,
            } => creak(seconds, pitch, 211 + u64::from(take)),
            Self::Click { pitch, hardness } => {
                let hz = 900.0 * 4.0_f64.powf(pitch);
                let long = 0.012 + 0.05 * hardness;
                let rings = [(hz, long, 1.0), (hz * 2.41, long * 0.7, 0.7 * hardness)];
                let dull = 1500.0 * 8.0_f64.powf(hardness);
                let down = struck(0.09, 0.0008, dull, &rings, 307);
                // A switch is heard twice: as it gives, and as it lands.
                let lands = frames(0.018);
                let second = |frame: usize| down.get(frame.wrapping_sub(lands)).copied();
                let both = down.iter().enumerate();
                both.map(|(frame, own)| own + 0.6 * second(frame).unwrap_or(0.0))
                    .collect()
            }
            Self::Chime { hz, seconds } => {
                // The parts of a small bar, the high ones over first.
                let parts = [(1.0, 1.0, 1.0), (2.76, 0.5, 0.45), (5.4, 0.25, 0.25)];
                let sounding = |at: f64, (times, long, loud): (f64, f64, f64)| {
                    let own = hz * times;
                    let heard = if own < RATE * 0.45 { loud } else { 0.0 };
                    heard * (TAU * own * at).sin() * 0.001_f64.powf(at / (seconds * long))
                };
                (0..frames(seconds))
                    .map(|frame| {
                        let at = frame as f64 / RATE;
                        let begins = (at / 0.002).min(1.0);
                        let ends = ((seconds - at) / 0.02).min(1.0);
                        begins * ends * parts.iter().map(|part| sounding(at, *part)).sum::<f64>()
                    })
                    .collect()
            }
            Self::Hum { hz, roughness } => hum(hz, roughness),
            Self::Gust { gusts, howl, take } => gust(gusts, howl, 503 + u64::from(take)),
        }
    }
}

/// Something that sticks and slips: many small knocks, faster and slower, in a body that rings.
fn creak(seconds: f64, pitch: f64, take: u64) -> Vec<f64> {
    let mut chance = Chance(take);
    let body = 220.0 * 5.0_f64.powf(pitch);
    let mut rings = [
        (Ring::new(body, 0.05), 1.0),
        (Ring::new(body * 2.3, 0.04), 0.8),
        (Ring::new(body * 4.1, 0.03), 0.5),
    ];
    let mut due = 0.0;
    let bends = [chance.next() * 0.4, chance.next() * 0.4];
    (0..frames(seconds))
        .map(|frame| {
            let at = frame as f64 / RATE;
            let share = at / seconds;
            let strain = (std::f64::consts::PI * share).sin().max(0.0).sqrt();
            let mut slip = 0.0;
            if at >= due {
                let bend =
                    1.0 + bends[0] * (TAU * share).sin() + bends[1] * (TAU * 2.3 * share).sin();
                let often = (38.0 + 90.0 * pitch) * bend.max(0.3) * (0.5 + strain);
                due = at + (1.0 + 0.25 * chance.next()) / often;
                slip = strain * (1.0 + 0.4 * chance.next());
            }
            rings
                .iter_mut()
                .map(|(ring, loud)| ring.pass(slip) * *loud)
                .sum::<f64>()
        })
        .collect()
}

/// Two seconds in which every part comes round whole, so that the end meets the beginning.
fn hum(hz: f64, roughness: f64) -> Vec<f64> {
    const LONG: f64 = 2.0;
    let whole = |hz: f64| (hz * LONG).round().max(1.0) / LONG;
    let base = whole(hz);
    let parts: Vec<(f64, f64)> = (1..=12_u32)
        .map(|nth| {
            let nth = f64::from(nth);
            (base * nth, nth.powf(-2.2 + 1.3 * roughness))
        })
        .filter(|(hz, _)| *hz < RATE * 0.4)
        .collect();
    let turns = whole((hz / 4.0).clamp(6.0, 24.0));
    let mut noise = Dull::new(300.0 + 900.0 * roughness);
    let long = frames(LONG);
    let grain = around(long, 401, |own| noise.pass(own));
    (0..long)
        .map(|frame| {
            let at = frame as f64 / RATE;
            let tones: f64 = parts
                .iter()
                .map(|(hz, loud)| (TAU * hz * at).sin() * loud)
                .sum();
            let turning = 1.0 - 0.45 * roughness * (0.5 + 0.5 * (TAU * turns * at).cos());
            (tones + 5.0 * roughness * grain[frame]) * turning
        })
        .collect()
}

/// Eight seconds of wind that end where they begin.
fn gust(gusts: f64, howl: f64, take: u64) -> Vec<f64> {
    const LONG: f64 = 8.0;
    let long = frames(LONG);
    let mut chance = Chance(take);
    let turns: Vec<(f64, f64, f64)> = (1..=5_u32)
        .map(|nth| {
            (
                f64::from(nth) / LONG,
                chance.next() * TAU,
                1.0 / f64::from(nth),
            )
        })
        .collect();
    let swell = move |at: f64| {
        let sum: f64 = turns
            .iter()
            .map(|(hz, from, loud)| (TAU * hz * at + from).sin() * loud)
            .sum();
        0.5 + 0.5 * (sum / 1.5).clamp(-1.0, 1.0)
    };
    let (mut low, mut dull) = (Dull::new(420.0), Dull::new(1600.0));
    let rush = around(long, take + 1, |own| {
        2.0 * low.pass(own) + 0.5 * dull.pass(own)
    });
    let [mut a, mut b] = [(430.0, 0.06), (780.0, 0.05)].map(|(hz, long)| Ring::new(hz, long));
    let whistle = around(long, take + 2, |own| a.pass(own) + 0.6 * b.pass(own));
    (0..long)
        .map(|frame| {
            let blows = swell(frame as f64 / RATE);
            let strength = 1.0 - gusts + gusts * blows * blows * 1.6;
            strength * (rush[frame] + howl * 0.35 * blows * whistle[frame])
        })
        .collect()
}

/// Noise through a filter that has already been round once, so that its end meets its beginning.
fn around(long: usize, take: u64, mut pass: impl FnMut(f64) -> f64) -> Vec<f64> {
    let mut chance = Chance(take);
    let noise: Vec<f64> = (0..long).map(|_| chance.next()).collect();
    for own in &noise {
        pass(*own);
    }
    noise.into_iter().map(pass).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&str; 7] = [
        "Knock()", "Step()", "Creak()", "Click()", "Chime()", "Hum()", "Gust()",
    ];

    #[test]
    fn each_is_heard_ends_in_silence_or_loops_and_has_knobs_that_change_it() {
        let turned = [
            "Knock(weight: 1.0, hardness: 0.1)",
            "Step(softness: 1.0, take: 3)",
            "Creak(seconds: 0.4, pitch: 0.9)",
            "Click(pitch: 0.0)",
            "Chime(hz: 660.0, seconds: 2.0)",
            "Hum(hz: 55.0, roughness: 1.0)",
            "Gust(gusts: 1.0, howl: 0.0)",
        ];
        for (plain, other) in ALL.iter().zip(turned) {
            let sound = compute(plain).expect("a stand-in");
            let highest = sound.iter().map(|own| own.unsigned_abs()).max();
            assert!(highest > Some(6000), "{plain} {highest:?}");
            assert_ne!(sound, compute(other).expect("a stand-in"), "{plain}");
            let (first, last) = (sound[0], sound[sound.len() - 1]);
            if ["Hum()", "Gust()"].contains(plain) {
                let steps = sound.windows(2).map(|pair| pair[0].abs_diff(pair[1])).max();
                assert!(Some(first.abs_diff(last)) <= steps, "{plain} has a seam");
            } else {
                assert!(last.unsigned_abs() < 250, "{plain} ends with {last}");
            }
        }
    }

    #[test]
    fn a_knob_out_of_its_range_or_of_another_name_is_refused_in_words() {
        let refused = |text: &str| compute(text).expect_err("it is wrong");
        assert!(refused("Knock(weight: 3.0)").contains("weight goes from 0 to 1"));
        assert!(refused("Chime(hz: 9.0)").contains("hz goes from 100 to 8000"));
        assert!(refused("Knock(wood: 1.0)").contains("wood"));
        assert!(refused("Bang()").contains("Bang"));
    }
}
