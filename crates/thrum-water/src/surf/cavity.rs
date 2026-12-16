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
const BYTES: usize = X * Y * T * 8;

// Six cells fit a 48-byte entry. The entries are immutable after upload.
pub(super) const NODES: usize = BYTES / 48;
pub(super) struct Chart {
    origin: [f32; 4],
    wave: Component,
    station: [f64; 2],
    phase: f64,
    delay: f64,
    rows: f64,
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
        Some(Self {
            origin: [hit.x, y + level, hit.y, cell].map(|v| v as f32),
            wave,
            station: station.to_array(),
            phase: (strike * wave.frequency() * rows / TAU).round(),
            delay: -DVec2::from(wave.wave_vector).dot(axis.perp()) * rows / TAU,
            rows,
        })
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "phase reduced in f64 before upload"
    )]
    pub(super) fn parameters(&self, seconds: f64) -> [[f32; 4]; 2] {
        let phase = -self.wave.anchored_phase(self.station, seconds) * self.rows / TAU - self.phase;
        [
            self.origin,
            [phase as f32, self.delay as f32, self.rows as f32, 0.],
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
        let mut data = Vec::with_capacity(BYTES);
        let mut previous = Vec::new();
        let centre = DVec2::new(48., 16.);
        let scale = f64::from(self.origin[3]).recip();
        for t in 0..=T {
            let at = (self.phase + t as f64 - 32.).rem_euclid(self.rows) as usize;
            let nodes = rows[at]
                .iter()
                .enumerate()
                .map(|(i, p)| centre + scale * DVec2::new(i as f64 * dx + p[0] - x, p[1] - y))
                .collect::<Vec<_>>();
            let current = raster(&nodes);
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
fn raster(line: &[DVec2]) -> Vec<u8> {
    let mut field = vec![BAND * BAND; PLANE];
    let mut liquid = vec![false; PLANE];
    for pair in line.windows(2) {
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
                let near = delta - d * (delta.dot(d) / length).clamp(0., 1.);
                let cell = &mut field[j * COLS + i];
                *cell = cell.min(near.length_squared());
            }
        }
    }
    field
        .into_iter()
        .zip(liquid)
        .map(|(d, wet)| {
            let signed = if wet { -d.sqrt() } else { d.sqrt() };
            (signed * (126. / BAND)).round() as i8 as u8
        })
        .collect()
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
        let distance = raster(&line);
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
        assert_eq!(distance, raster(&split));
    }
}
