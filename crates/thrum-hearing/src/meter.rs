//! Loudness and true peak as ITU-R BS.1770-5 and EBU R 128 define them.

use crate::RATE;

/// Frames in a tenth of a second, the step between two readings.
const STEP: usize = RATE as usize / 10;
/// Steps in the standard's momentary reading, 400 ms.
const MOMENTARY: usize = 4;
/// Loudness below which a block counts for nothing.
const ABSOLUTE_GATE: f64 = -70.0;

/// A second-order filter over the two ears.
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    kept: [[f64; 2]; 2],
}

impl Biquad {
    /// The standard's shelf, for what a head does to the treble.
    fn shelf() -> Self {
        Self {
            b: SHELF.0,
            a: SHELF.1,
            kept: [[0.0; 2]; 2],
        }
    }

    /// The standard's high-pass, for how little of the bass is heard.
    fn high_pass() -> Self {
        Self {
            b: HIGH_PASS.0,
            a: HIGH_PASS.1,
            kept: [[0.0; 2]; 2],
        }
    }

    fn pass(&mut self, ear: usize, x: f64) -> f64 {
        let kept = &mut self.kept[ear];
        let y = self.b[0] * x + kept[0];
        kept[0] = self.b[1] * x - self.a[0] * y + kept[1];
        kept[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

type Filter = ([f64; 3], [f64; 2]);
const SHELF: Filter = (
    [
        1.535_124_859_586_97,
        -2.691_696_189_406_38,
        1.198_392_810_852_85,
    ],
    [-1.690_659_293_182_41, 0.732_480_774_215_85],
);
const HIGH_PASS: Filter = (
    [1.0, -2.0, 1.0],
    [-1.990_047_454_833_98, 0.990_072_250_366_21],
);

/// How much of the power at this frequency the standard counts.
pub(crate) fn weight(hz: f64) -> f64 {
    let turn = std::f64::consts::TAU * hz / f64::from(RATE);
    let power = |(b, a): Filter| {
        let at = |c: [f64; 3]| {
            let real = c[0] + c[1] * turn.cos() + c[2] * (2.0 * turn).cos();
            let imaginary = c[1] * turn.sin() + c[2] * (2.0 * turn).sin();
            real * real + imaginary * imaginary
        };
        at(b) / at([1.0, a[0], a[1]])
    };
    power(SHELF) * power(HIGH_PASS)
}

/// A mean square of both ears together, weighted as the standard says, as LUFS.
#[must_use]
pub fn lufs(power: f64) -> f64 {
    -0.691 + 10.0 * power.max(1e-12).log10()
}

/// The loudness of a stretch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loudness {
    /// Of the whole, with the standard's two gates, in LUFS. [`crate::SILENCE`] when nothing passes
    /// them.
    pub integrated: f32,
    /// The momentary loudness every tenth of a second, over the 400 ms that end there. The first
    /// ones have less behind them, which counts as silence.
    pub momentary: Vec<f32>,
}

/// Measure the loudness of these frames.
#[must_use]
pub fn loudness<'a>(frames: impl Iterator<Item = &'a [f32; 2]>) -> Loudness {
    let (mut shelf, mut high_pass) = (Biquad::shelf(), Biquad::high_pass());
    let mut steps = Vec::new();
    let (mut sum, mut count) = (0.0, 0);
    for frame in frames {
        for (ear, sample) in frame.iter().enumerate() {
            let heard = high_pass.pass(ear, shelf.pass(ear, f64::from(*sample)));
            sum += heard * heard;
        }
        count += 1;
        if count == STEP {
            steps.push(sum);
            (sum, count) = (0.0, 0);
        }
    }
    if count != 0 {
        steps.push(sum);
    }
    let power = |last: usize| {
        let from = (last + 1).saturating_sub(MOMENTARY);
        steps[from..=last].iter().sum::<f64>() / (MOMENTARY * STEP) as f64
    };
    let blocks: Vec<f64> = (0..steps.len()).map(power).collect();
    #[expect(clippy::cast_possible_truncation, reason = "a level in decibels")]
    let level = |power: f64| lufs(power).max(f64::from(crate::SILENCE)) as f32;
    // Only whole blocks are gated, but a stretch shorter than one is measured as it is.
    let whole = if blocks.len() < MOMENTARY {
        let frames = (steps.len().max(1) - 1) * STEP + if count == 0 { STEP } else { count };
        vec![steps.iter().sum::<f64>() / frames as f64]
    } else {
        blocks[MOMENTARY - 1..].to_vec()
    };
    Loudness {
        integrated: level(gated(&whole)),
        momentary: blocks.into_iter().map(level).collect(),
    }
}

/// The mean of the blocks that pass both gates.
fn gated(blocks: &[f64]) -> f64 {
    let mean = |gate: f64| {
        let passed = blocks.iter().filter(|&&power| lufs(power) > gate);
        let (sum, count) =
            passed.fold((0.0, 0_u32), |(sum, count), power| (sum + power, count + 1));
        if count == 0 {
            0.0
        } else {
            sum / f64::from(count)
        }
    };
    mean(lufs(mean(ABSOLUTE_GATE)) - 10.0)
}

/// The standard's interpolator: the samples between two samples, four for one.
const BETWEEN: [[f32; 12]; 4] = {
    const FIRST: [f32; 12] = [
        0.001_708_984_4,
        0.010_986_328,
        -0.019_653_32,
        0.033_203_125,
        -0.059_448_242,
        0.137_329_1,
        0.972_167_97,
        -0.102_294_92,
        0.047_607_42,
        -0.026_611_328,
        0.014_892_578,
        -0.008_300_781,
    ];
    const SECOND: [f32; 12] = [
        -0.029_174_805,
        0.029_296_875,
        -0.051_757_812,
        0.089_111_33,
        -0.166_503_9,
        0.465_087_9,
        0.779_785_16,
        -0.200_317_38,
        0.101_562_5,
        -0.058_227_54,
        0.033_081_055,
        -0.018_920_898,
    ];
    const fn turned(of: [f32; 12]) -> [f32; 12] {
        let mut out = [0.0; 12];
        let mut at = 0;
        while at < 12 {
            out[at] = of[11 - at];
            at += 1;
        }
        out
    }
    [FIRST, SECOND, turned(SECOND), turned(FIRST)]
};

/// The highest that the sound goes between its samples too, in decibels of full scale: dBTP.
#[must_use]
pub fn true_peak<'a>(frames: impl Iterator<Item = &'a [f32; 2]>) -> f32 {
    let mut last = [[0.0_f32; 12]; 2];
    let mut peak = 0.0_f32;
    let mut at = 0;
    let quiet = std::iter::repeat_n(&[0.0; 2], 12);
    for frame in frames.chain(quiet) {
        for (last, sample) in last.iter_mut().zip(frame) {
            last[at] = *sample;
            // Nothing between samples goes higher than the taps let it.
            if last.iter().map(|sample| sample.abs()).fold(0.0, f32::max) * 2.1 <= peak {
                continue;
            }
            for taps in &BETWEEN {
                let sum: f32 = taps
                    .iter()
                    .enumerate()
                    .map(|(tap, gain)| gain * last[(at + 12 - tap) % 12])
                    .sum();
                peak = peak.max(sum.abs());
            }
        }
        at = (at + 1) % 12;
    }
    20.0 * peak.max(1e-5).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, decibels: f64, seconds: f64, phase: f64) -> Vec<[f32; 2]> {
        let gain = 10_f64.powf(decibels / 20.0);
        let turn = std::f64::consts::TAU * hz / f64::from(RATE);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a test"
        )]
        (0..(seconds * f64::from(RATE)) as usize)
            .map(|frame| [(gain * (turn * frame as f64 + phase).sin()) as f32; 2])
            .collect()
    }

    /// The signals of EBU Tech 3341's table, each with the loudness it has to read, within 0.1 LU.
    #[test]
    fn the_broadcasters_test_signals_read_as_they_should() {
        let read = |parts: &[(f64, f64)]| {
            let sound: Vec<_> = parts
                .iter()
                .flat_map(|&(decibels, seconds)| tone(1000.0, decibels, seconds, 0.0))
                .collect();
            loudness(sound.iter()).integrated
        };
        let near = |read: f32, right: f32| assert!((read - right).abs() <= 0.1, "{read} {right}");
        near(read(&[(-23.0, 20.0)]), -23.0);
        near(read(&[(-33.0, 20.0)]), -33.0);
        near(read(&[(-36.0, 10.0), (-23.0, 60.0), (-36.0, 10.0)]), -23.0);
        near(
            read(&[
                (-72.0, 10.0),
                (-36.0, 10.0),
                (-23.0, 60.0),
                (-36.0, 10.0),
                (-72.0, 10.0),
            ]),
            -23.0,
        );
        near(read(&[(-26.0, 20.0), (-20.0, 20.1), (-26.0, 20.0)]), -23.0);
        assert!((loudness([].iter()).integrated - crate::SILENCE).abs() < 0.01);
    }

    /// A tone at a quarter of the rate whose samples all miss its top: 6 dB under full scale
    /// between them, and 9 dB at them.
    #[test]
    fn a_peak_between_samples_is_found() {
        let tone = tone(12_000.0, -6.0, 0.5, std::f64::consts::FRAC_PI_4);
        let highest = tone.iter().map(|frame| frame[0].abs()).fold(0.0, f32::max);
        assert!(20.0 * highest.log10() < -8.9);
        let peak = true_peak(tone.iter());
        assert!((-6.4..=-5.8).contains(&peak), "{peak}");
    }

    #[test]
    fn the_weight_is_the_filters() {
        assert!((10.0 * weight(1000.0).log10() - 0.691).abs() < 0.02);
        assert!(10.0 * weight(30.0).log10() < -5.0 && 10.0 * weight(8000.0).log10() > 3.5);
    }
}
