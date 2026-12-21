//! Signed distance to the travelling free boundary near first impact.
//! Generate this optical accelerator from the same material panels and
//! phases the surface draws. No second wave, animation clock or camera.
use glam::DVec2;
use std::f64::consts::TAU;
use thrum_sea_model::Component;
use thrum_water_model::BreakerRun;

const X: usize = 96;
const Y: usize = 48;
const T: usize = 64;
const BAND: f64 = 8.;
const COLS: usize = X + 1;
const PLANE: usize = COLS * (Y + 1);
const DISTANCE: usize = X * Y * T * 8;
// Each word is the two rest labels bracketing x. Share the pair
// between adjacent rows and phases. A ray only needs these at a hit.
const LABELS: usize = X * (Y + 1) * (T + 1) * 4;
const BYTES: usize = DISTANCE + LABELS;

// Six cells fit a 48-byte entry. The entries are immutable after upload.
pub(super) const NODES: usize = BYTES / 48;
pub(super) struct Chart {
    origin: [f32; 4],
    wave: Component,
    station: [f64; 2],
    phase: f64,
    delay: f64,
    rows: f64,
    reach: f64,
    delay_rows: usize,
}

impl Chart {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "metre-scale transform, sample count and phase in the surface uniform"
    )]
    pub(super) fn new(run: &BreakerRun) -> Option<Self> {
        let [strike, x, y, _, _, span] = run.strike()?;
        let (wave, level) = run.incident();
        let (start, axis) = run.transect();
        let (entry, dx) = run.grid();
        let axis = DVec2::from(axis);
        let hit = DVec2::from(start) + axis * x;
        let station = DVec2::from(start) + axis * entry;
        let cell = (span / 20.).max(dx * 0.25);
        let rows = (run.rows().len() - 1) as f64;
        let length = (run.rows().next()?.len() - 1) as f64 * dx;
        Some(Self {
            origin: [hit.x, y + level, hit.y, cell].map(|v| v as f32),
            wave,
            station: station.to_array(),
            phase: (strike * wave.frequency() * rows / TAU).round(),
            delay: -DVec2::from(wave.wave_vector).dot(axis.perp()) * rows / TAU,
            rows,
            reach: x.max(length - x),
            delay_rows: run.runup().map_or(0, |b| b.arrival_delays().len()),
        })
    }

    // One header pair and one pair per alongshore interval, six per
    // cache entry. Keep the existing distance and label offsets.
    pub(super) fn nodes(&self) -> usize {
        NODES + self.delay_rows.div_ceil(6)
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "phase reduced in f64 before upload"
    )]
    pub(super) fn parameters(&self, seconds: f64) -> [[f32; 4]; 2] {
        let phase = -self.wave.anchored_phase(self.station, seconds) * self.rows / TAU - self.phase;
        [
            self.origin,
            [
                phase as f32,
                self.delay as f32,
                self.rows as f32,
                self.reach as f32,
            ],
        ]
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "wrapped phase index and metre transformation of bounded panel indices"
    )]
    pub(super) fn pack(&self, run: &BreakerRun) -> Vec<u8> {
        let [_, x, y, ..] = run.strike().expect("chart around impact");
        let (_, dx) = run.grid();
        let rows: Vec<_> = run.rows().take(self.rows as usize).collect();
        let mut data = Vec::with_capacity(self.nodes() * 48);
        let mut previous = Vec::new();
        let mut labels = Vec::with_capacity(LABELS);
        let centre = DVec2::new(48., 16.);
        let scale = f64::from(self.origin[3]).recip();
        for t in 0..=T {
            let at = (self.phase + t as f64 - 32.).rem_euclid(self.rows) as usize;
            let nodes = rows[at]
                .iter()
                .enumerate()
                .map(|(i, p)| centre + scale * DVec2::new(i as f64 * dx + p[0] - x, p[1] - y))
                .collect::<Vec<_>>();
            let (current, rest) = raster(&nodes);
            let pack = |label: f64| {
                (((label * dx - x) / self.reach * 32767.).round() as i16).to_le_bytes()
            };
            for row in rest.as_chunks::<COLS>().0 {
                for pair in row.windows(2) {
                    labels.extend(pack(pair[0]));
                    labels.extend(pack(pair[1]));
                }
            }
            if t > 0 {
                for j in 0..Y {
                    for i in 0..X {
                        let k = j * COLS + i;
                        for plane in [&previous, &current] {
                            data.extend([
                                plane[k],
                                plane[k + 1],
                                plane[k + COLS],
                                plane[k + COLS + 1],
                            ]);
                        }
                    }
                }
            }
            previous = current;
        }
        debug_assert_eq!(data.len(), DISTANCE);
        debug_assert_eq!(labels.len(), LABELS);
        data.append(&mut labels);
        if let Some(b) = run.runup() {
            data.extend(((self.delay_rows - 1) as f32).to_le_bytes());
            data.extend((b.grid()[3] as f32).to_le_bytes());
            for pair in b.arrival_delays().windows(2) {
                data.extend((pair[0] as f32).to_le_bytes());
                data.extend((pair[1] as f32).to_le_bytes());
            }
            data.resize(self.nodes() * 48, 0);
        }
        data
    }
}

// Offset each segment by the distance band. Inside its box update the
// nearest point on the finite segment. Sign uses vertical crossing parity
// at half-open endpoints, so the hollow between two sheets stays air.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clipped raster bounds and signed distance quantized in cell units"
)]
fn raster(line: &[DVec2]) -> (Vec<u8>, Vec<f64>) {
    let mut labels = vec![0.; PLANE];
    let mut field = vec![BAND * BAND; PLANE];
    let mut liquid = vec![false; PLANE];
    for (panel, pair) in line.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let lo = a.min(b);
        let hi = a.max(b);
        let d = b - a;
        if lo.x > X as f64 + BAND || hi.x < -BAND {
            continue;
        }
        if d.x != 0.0 {
            for i in (lo.x.ceil() as usize)..(hi.x.ceil() as usize).min(COLS) {
                let top = (a.y + d.y * ((i as f64 - a.x) / d.x)).ceil() as usize;
                for j in 0..top.min(Y + 1) {
                    liquid[j * COLS + i] ^= true;
                }
            }
        }
        let length = d.length_squared().max(1e-20);
        for j in ((lo.y - BAND).ceil() as usize)..=((hi.y + BAND) as usize).min(Y) {
            for i in ((lo.x - BAND).ceil() as usize)..=((hi.x + BAND) as usize).min(X) {
                let delta = DVec2::new(i as f64, j as f64) - a;
                let t = (delta.dot(d) / length).clamp(0., 1.);
                let near = (delta - d * t).length_squared();
                let k = j * COLS + i;
                if near < field[k] {
                    field[k] = near;
                    labels[k] = panel as f64 + t;
                }
            }
        }
    }
    let distances = field
        .into_iter()
        .zip(liquid)
        .map(|(d, wet)| {
            let signed = if wet { -d.sqrt() } else { d.sqrt() };
            (signed * (126. / BAND)).round() as i8 as u8
        })
        .collect();
    (distances, labels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::dvec2;

    #[test]
    fn a_fold_keeps_air_beneath_the_lip_and_liquid_below_the_floor() {
        let line = [
            dvec2(-10., 16.),
            dvec2(15., 16.),
            dvec2(40., 36.),
            dvec2(70., 36.),
            dvec2(70., 30.),
            dvec2(48., 30.),
            dvec2(35., 16.),
            dvec2(106., 16.),
        ];
        let (distance, labels) = raster(&line);
        // At the same horizontal address the top and underside
        // travel in opposite directions and have distinct wind waves.
        for (row, want) in [
            (39, 2. + 20. / 30.),
            (27, 4. + 10. / 22.),
            (16, 6. + 25. / 71.),
        ] {
            assert!((labels[row * COLS + 60] - want).abs() < 1e-10);
        }
        let sample = |i: usize, j: usize| {
            let code = i8::from_ne_bytes([distance[j * COLS + i]]);
            f64::from(code) * BAND / 126.
        };
        // At x=60 a vertical line crosses three surfaces. Tests on
        // either side of the tip include its vertical end segment.
        for (x, y, d) in [
            (60, 39, 3.),
            (60, 33, -3.),
            (60, 27, 3.),
            (60, 18, 2.),
            (60, 12, -4.),
            (60, 16, 0.),
            (69, 32, -1.),
            (71, 32, 1.),
            (73, 40, 5.),
            (80, 0, -8.),
            (80, 48, 8.),
        ] {
            assert!(
                (sample(x, y) - d).abs() <= BAND / 252. + 1e-10,
                "{x} {y} {}",
                sample(x, y)
            );
        }
        let split = [&line[..3], &[dvec2(60., 36.)], &line[3..]].concat();
        assert_eq!(distance, raster(&split).0);
        let mut refined = vec![line[0]];
        for ab in line.windows(2) {
            refined.extend([ab[0].midpoint(ab[1]), ab[1]]);
        }
        let (dense, coords) = raster(&refined);
        assert_eq!(distance, dense);
        for (&a, b) in labels.iter().zip(coords) {
            assert!((a - 0.5 * b).abs() < 1e-10);
        }
    }
}
