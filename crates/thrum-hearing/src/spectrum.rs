//! What is in a sound: the ear's own 24 bands, and the columns of a spectrogram.

use std::{f64::consts::TAU, sync::LazyLock};

use crate::{RATE, meter};

/// The bands of the ear, narrow in the bass and wide in the treble: the Bark scale's.
pub(crate) const BANDS: usize = 24;
/// Where each band ends, in Hz.
const EDGES: [f64; BANDS] = [
    100.0, 200.0, 300.0, 400.0, 510.0, 630.0, 770.0, 920.0, 1080.0, 1270.0, 1480.0, 1720.0, 2000.0,
    2320.0, 2700.0, 3150.0, 3700.0, 4400.0, 5300.0, 6400.0, 7700.0, 9500.0, 12_000.0, 15_500.0,
];
/// The frames of one look, 21 ms.
const LOOK: usize = 1024;
/// The frames from one look to the next.
pub(crate) const HOP: usize = LOOK / 2;

/// What one ear hears in one look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Heard {
    /// The mean square in each band.
    pub(crate) bands: [f32; BANDS],
    /// The mean square of all of it, weighted for loudness.
    pub(crate) loud: f32,
}

struct Tables {
    window: [f32; LOOK],
    /// The cosine and sine of each step round the circle, for the transform.
    turns: [[f32; 2]; LOOK / 2],
    /// The band of each bin, past the last for one that is in none.
    band: [u8; LOOK / 2],
    weight: [f32; LOOK / 2],
}

#[expect(clippy::cast_possible_truncation, reason = "tables of f32")]
static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let hz = |bin: usize| bin as f64 * f64::from(RATE) / LOOK as f64;
    // Hann's window, which with a hop of half its length counts every frame alike. Its mean square
    // is 3/8, and a bin stands for its mirror too.
    let scale = (2.0 / (0.375 * (LOOK * LOOK) as f64)).sqrt();
    Tables {
        window: std::array::from_fn(|at| {
            ((0.5 - 0.5 * (TAU * at as f64 / LOOK as f64).cos()) * scale) as f32
        }),
        turns: std::array::from_fn(|at| {
            let turn = TAU * at as f64 / LOOK as f64;
            [turn.cos() as f32, -turn.sin() as f32]
        }),
        band: std::array::from_fn(|bin| {
            let band = EDGES.iter().position(|&edge| hz(bin) < edge);
            if bin == 0 {
                u8::MAX
            } else {
                band.map_or(u8::MAX, |band| band as u8)
            }
        }),
        weight: std::array::from_fn(|bin| meter::weight(hz(bin)) as f32),
    }
});

/// The middle of a band, in Hz.
pub(crate) fn middle(band: usize) -> f64 {
    let low = if band == 0 { 20.0 } else { EDGES[band - 1] };
    (low * EDGES[band]).sqrt()
}

/// The two ears' spectra from one transform: the left as its real part and the right as the other.
fn transform(first: &[[f32; 2]; HOP], second: &[[f32; 2]; HOP]) -> [[f32; 2]; LOOK] {
    let tables = &*TABLES;
    let mut z = [[0.0; 2]; LOOK];
    let shift = LOOK.leading_zeros() + 1;
    for (at, frame) in first.iter().chain(second).enumerate() {
        let gain = tables.window[at];
        z[at.reverse_bits() >> shift] = [frame[0] * gain, frame[1] * gain];
    }
    let mut half = 1;
    while half < LOOK {
        let step = LOOK / 2 / half;
        for start in (0..LOOK).step_by(half * 2) {
            let (low, high) = z[start..start + half * 2].split_at_mut(half);
            for (at, (a, b)) in low.iter_mut().zip(high).enumerate() {
                let [cos, sin] = tables.turns[at * step];
                let turned = [b[0] * cos - b[1] * sin, b[0] * sin + b[1] * cos];
                *b = [a[0] - turned[0], a[1] - turned[1]];
                *a = [a[0] + turned[0], a[1] + turned[1]];
            }
        }
        half *= 2;
    }
    z
}

/// The power of each ear in a bin.
fn power(z: &[[f32; 2]; LOOK], bin: usize) -> [f32; 2] {
    let (a, b) = (z[bin], z[LOOK - bin]);
    let left = [a[0] + b[0], a[1] - b[1]];
    let right = [a[1] + b[1], b[0] - a[0]];
    [left, right].map(|[re, im]| (re * re + im * im) * 0.25)
}

/// What both ears hear in the look over these two hops.
pub(crate) fn look(first: &[[f32; 2]; HOP], second: &[[f32; 2]; HOP]) -> [Heard; 2] {
    let tables = &*TABLES;
    let z = transform(first, second);
    let mut heard = [Heard::default(); 2];
    for bin in 1..HOP {
        for (heard, power) in heard.iter_mut().zip(power(&z, bin)) {
            heard.loud += power * tables.weight[bin];
            if let Some(band) = heard.bands.get_mut(usize::from(tables.band[bin])) {
                *band += power;
            }
        }
    }
    heard
}

/// A spectrogram: the level in decibels at each frequency, one column after another.
#[derive(Clone, Debug)]
pub struct Columns {
    /// The levels, each column from the lowest frequency to the highest.
    pub levels: Vec<Vec<f32>>,
}

/// Look at these frames `wide` times over, at `high` frequencies as far from each other as the ear
/// has them, from `low` to `top` Hz.
#[must_use]
pub fn columns(frames: &[[f32; 2]], wide: usize, high: usize, [low, top]: [f64; 2]) -> Columns {
    let hz = |row: usize| low * (top / low).powf(row as f64 / high.max(1) as f64);
    let bin = |hz: f64| hz * LOOK as f64 / f64::from(RATE);
    let mut levels = Vec::with_capacity(wide);
    for column in 0..wide {
        let middle = |column: usize| frames.len() * column / wide.max(1);
        let (from, to) = (middle(column), middle(column + 1));
        // The loudest of the looks that the column stands for, so that a click is not missed.
        let looks = (to - from).div_ceil(LOOK).clamp(1, 24);
        let mut column = vec![0.0_f32; high];
        for nth in 0..looks {
            let start = from + (to - from) * nth / looks;
            let mut parts = [[[0.0; 2]; HOP]; 2];
            for (at, slot) in parts.as_flattened_mut().iter_mut().enumerate() {
                *slot = frames.get(start + at).copied().unwrap_or_default();
            }
            let z = transform(&parts[0], &parts[1]);
            let both = |bin: usize| power(&z, bin.clamp(1, HOP - 1)).iter().sum::<f32>();
            for (row, level) in column.iter_mut().enumerate() {
                let (from, to) = (bin(hz(row)), bin(hz(row + 1)));
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a bin of the transform"
                )]
                let (first, last) = (from.floor() as usize, to.floor() as usize);
                let found = if last > first {
                    (first + 1..=last).map(both).fold(0.0, f32::max)
                } else {
                    // Several rows share a bin of the bass, so they go smoothly from one to the next.
                    #[expect(clippy::cast_possible_truncation, reason = "a share of one")]
                    let share = (from - from.floor()) as f32;
                    both(first) * (1.0 - share) + both(first + 1) * share
                };
                *level = level.max(found);
            }
        }
        let decibels = |power: &f32| crate::decibels(f64::from(*power));
        levels.push(column.iter().map(decibels).collect());
    }
    Columns { levels }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tones(left: [f64; 2], right: [f64; 2]) -> [[[f32; 2]; HOP]; 2] {
        #[expect(clippy::cast_possible_truncation, reason = "a test")]
        let at = |[hz, gain]: [f64; 2], frame: usize| {
            (gain * (TAU * hz * frame as f64 / f64::from(RATE)).sin()) as f32
        };
        std::array::from_fn(|hop| {
            std::array::from_fn(|frame| {
                let frame = hop * HOP + frame;
                [at(left, frame), at(right, frame)]
            })
        })
    }

    #[test]
    fn each_ear_hears_its_own_tone_in_its_band_at_its_level() {
        let [first, second] = tones([440.0, 0.5], [3000.0, 0.1]);
        let [left, right] = look(&first, &second);
        let loudest = |heard: &Heard| {
            let (band, power) = heard
                .bands
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .expect("bands");
            (band, crate::decibels(f64::from(*power)))
        };
        let (band, level) = loudest(&left);
        assert_eq!(band, 4);
        assert!((level + 9.03).abs() < 0.4, "{level}");
        let (band, level) = loudest(&right);
        assert_eq!(band, 15);
        assert!((level + 23.0).abs() < 0.4, "{level}");
        assert!(left.bands[15] < 1e-5, "the ears are kept apart");
    }

    #[test]
    fn a_spectrogram_shows_a_tone_where_it_is_and_when() {
        #[expect(clippy::cast_possible_truncation, reason = "a test")]
        let sound: Vec<[f32; 2]> = (0..48_000)
            .map(|at| {
                let on = if at < 24_000 { 0.5 } else { 0.0 };
                [(on * (TAU * 1000.0 * f64::from(at) / f64::from(RATE)).sin()) as f32; 2]
            })
            .collect();
        let shown = columns(&sound, 20, 100, [50.0, 16_000.0]);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a row of the picture"
        )]
        let row = |hz: f64| (100.0 * (hz / 50.0).ln() / 320_f64.ln()) as usize;
        assert!(shown.levels[4][row(1000.0)] > -12.0);
        assert!(shown.levels[4][row(200.0)] < -60.0);
        assert!(shown.levels[15][row(1000.0)] < -80.0);
    }
}
