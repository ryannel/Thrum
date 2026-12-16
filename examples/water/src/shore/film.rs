//! A metre-spaced waterline for the wooded reach. Storage and wet cells
//! belong to the water map. This remembers only a drying trace on the land.
use thrum_water_model::Map;

const STATIONS: usize = 64;
const HEAD: f64 = -41.0;

#[derive(Clone, Copy)]
pub(crate) struct BankFilm([f64; STATIONS]);

pub(super) struct Banks(Vec<BankFilm>);

impl Banks {
    pub(super) fn new(map: &Map) -> Self {
        let Some(river) = map.river(0) else {
            return Self(Vec::new());
        };
        let bed = map.bed();
        let ([_, z0], dx, [width, _]) = bed.lattice();
        let profiles = river.charts[0]
            .samples
            .iter()
            .map(|sample| {
                BankFilm(std::array::from_fn(|k| {
                    let z = HEAD + f64::from(u32::try_from(k).expect("station"));
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "Alder stations are on the solved grid"
                    )]
                    let row = ((z - z0) / dx).round() as usize;
                    // Weight the free surface by wetted area. A dry boulder
                    // in the middle cannot lift the high-water mark.
                    let mut moment = 0.0;
                    let mut area = 0.0;
                    let cells = row * width..(row + 1) * width;
                    for (&level, &ground) in sample.levels[cells.clone()]
                        .iter()
                        .zip(&bed.heights()[cells])
                    {
                        let depth = (level - ground).max(0.0);
                        moment += depth * level;
                        area += depth;
                    }
                    if area > 0.0 {
                        moment / area
                    } else {
                        super::bed::datum(z)
                    }
                }))
            })
            .collect();
        Self(profiles)
    }

    pub(super) fn at(&self, map: &Map) -> BankFilm {
        if self.0.is_empty() {
            return BankFilm([0.0; STATIONS]);
        }
        let (lo, t) = map.gauge_interval(0);
        let a = self.0[lo];
        let b = self.0[(lo + 1).min(self.0.len() - 1)];
        BankFilm(std::array::from_fn(|i| a.0[i] + t * (b.0[i] - a.0[i])))
    }
}

impl BankFilm {
    pub(crate) fn horizontal(level: f64) -> Self {
        Self([level; STATIONS])
    }
    pub(super) fn valley(reach: super::Reach) -> Self {
        Self(std::array::from_fn(|i| {
            reach.level(-115. + 230. * f64::from(u32::try_from(i).expect("station")) / 63.)
        }))
    }
    pub(super) fn wet(&mut self, line: Self, dt: f64) {
        let dry = (-dt / 24.0).exp();
        for (height, level) in self.0.iter_mut().zip(line.0) {
            *height = level + (*height - level).max(0.0) * dry;
        }
    }

    /// Two signed millimetre readings per word. The whole instance is
    /// updated together with the history bit, once for all views.
    pub(crate) fn words(self) -> [u32; STATIONS / 2] {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "bounded bank elevations in millimetres"
        )]
        let pack = |v: f64| {
            u32::from(u16::from_ne_bytes(
                ((v * 1000.0).round() as i16).to_ne_bytes(),
            ))
        };
        std::array::from_fn(|i| pack(self.0[2 * i]) | (pack(self.0[2 * i + 1]) << 16))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn film_tracks_the_graded_reach_and_dries_on_fixed_time() {
        let grade = |h: f64| BankFilm(std::array::from_fn(|i| h - i as f64 * 0.013));
        let mut a = grade(0.0);
        a.wet(grade(0.51), 1.0 / 60.0);
        for (i, pair) in a.words().iter().enumerate() {
            for j in 0..2 {
                let bytes = pair.to_le_bytes();
                let level = i16::from_le_bytes([bytes[2 * j], bytes[2 * j + 1]]);
                assert_eq!(
                    i32::from(level),
                    510 - 13 * i32::try_from(2 * i + j).unwrap()
                );
            }
        }
        let mut b = a;
        for _ in 0..60 {
            a.wet(grade(-0.15), 1.0 / 60.0);
        }
        b.wet(grade(-0.15), 1.0);
        assert!(a.0[0] > 0.4 && a.0[0] < 0.51);
        for (x, y) in a.0.iter().zip(b.0) {
            assert!((x - y).abs() < 1e-12);
        }
        a.wet(grade(-0.15), 600.0);
        assert!((a.0[0] + 0.15).abs() < 1e-9);
    }
}
