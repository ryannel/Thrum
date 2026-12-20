//! Hydrostatic displacement of an upright, watertight triangle hull.
use super::WaterError;
use std::collections::BTreeSet;

type Point = [f64; 3];
type Face = [Point; 3];
const INTERVALS: u16 = 256;
const BANDS: usize = INTERVALS as usize;

// Divergence theorem with vertical flux y - h. The waterplane cap has
// zero flux. Over one face the mean positive depth is a truncated cubic:
// between a and b the dipped triangle's area fraction is
// (h-a)^2 / ((b-a)(c-a)), its mean depth (h-a)/3. Above b, add the dry
// corner back to the signed depth. Equal heights never enter a zero divisor.
fn volume([p, q, r]: Face, level: f64) -> f64 {
    let area = 0.5 * ((q[0] - p[0]) * (r[2] - p[2]) - (q[2] - p[2]) * (r[0] - p[0]));
    let mut heights = [p[1], q[1], r[1]];
    heights.sort_unstable_by(f64::total_cmp);
    let [a, b, c] = heights;
    let depth = level - a;
    if depth <= 0.0 {
        return 0.0;
    }
    if level < b {
        return area * depth / 3.0 * (depth / (b - a)) * (depth / (c - a));
    }
    let mut mean = depth - ((b - a) + (c - a)) / 3.0;
    if level < c {
        let dry = c - level;
        mean += dry / 3.0 * (dry / (c - a)) * (dry / (c - b));
    }
    area * mean
}

fn bounds(faces: &[Face]) -> Result<(f64, f64), WaterError> {
    let key = |p: Point| p.map(|x| if x == 0.0 { 0 } else { x.to_bits() });
    let mut edges = BTreeSet::new();
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for face in faces {
        for i in 0..3 {
            let p = face[i];
            if !p.into_iter().all(f64::is_finite) {
                return Err(WaterError::new("hull", "vertices must be finite"));
            }
            low = low.min(p[1]);
            high = high.max(p[1]);
            let (a, b) = (key(p), key(face[(i + 1) % 3]));
            if a == b || !edges.insert((a, b)) {
                return Err(WaterError::new("hull", "repeated directed edge"));
            }
        }
    }
    if high <= low
        || !((high - low) / f64::from(INTERVALS)).is_normal()
        || edges.iter().any(|&(a, b)| !edges.contains(&(b, a)))
    {
        return Err(WaterError::new(
            "hull",
            "expected a closed hull of positive height",
        ));
    }
    Ok((low, high))
}

/// Displaced volume and its height integral at a body-local water level.
/// Multiplication by density and gravity gives force and potential energy.
#[derive(Clone, Copy, Debug, Default)]
pub struct Displacement {
    /// Immersed volume in cubic metres.
    pub volume: f64,
    /// Integral of immersed volume from the dry state in metres to the fourth.
    pub integral: f64,
}

/// One fixed-size curve per hull, prepared once. Each of the 256 bands
/// linearly interpolates clipped volume and integrates that same force law.
/// A tick needs two adjacent entries per buoyancy station and no mesh access.
#[derive(Debug)]
pub struct DisplacementCurve {
    bottom: f64,
    step: f64,
    knots: Box<[Displacement]>,
}

impl DisplacementCurve {
    /// Prepare a closed, consistently outward-wound shell, in metres with Y up.
    /// The caller supplies a single solid without self-intersections.
    ///
    /// # Errors
    /// Rejects nonfinite, open, misoriented or non-monotone geometry.
    pub fn new(faces: &[Face]) -> Result<Self, WaterError> {
        let (bottom, top) = bounds(faces)?;
        let step = (top - bottom) / f64::from(INTERVALS);
        let mut knots = vec![Displacement::default(); BANDS + 1];
        for band in 1..=INTERVALS {
            let i = usize::from(band);
            let level = bottom + f64::from(band) * step;
            let v: f64 = faces.iter().map(|&face| volume(face, level)).sum();
            let last = knots[i - 1];
            let integral = last.integral + last.volume.midpoint(v) * step;
            if !integral.is_finite() || v < last.volume {
                return Err(WaterError::new(
                    "hull",
                    "expected increasing displacement with height",
                ));
            }
            knots[i] = Displacement {
                volume: v,
                integral,
            };
        }
        if knots[BANDS].volume <= 0.0 {
            return Err(WaterError::new(
                "hull",
                "expected a positive enclosed volume",
            ));
        }
        Ok(Self {
            bottom,
            step,
            knots: knots.into_boxed_slice(),
        })
    }

    /// Height in local metres for an upright floating load and its
    /// waterplane area in square metres (the local heave stiffness factor).
    ///
    /// # Errors
    /// Refuses a nonpositive load, a sinking load or a nonfinite volume.
    pub fn waterline(&self, volume: f64) -> Result<(f64, f64), WaterError> {
        if !(volume > 0.0 && volume < self.knots[BANDS].volume) {
            return Err(WaterError::new(
                "load",
                "volume must be positive and below hull capacity",
            ));
        }
        let i = self.knots.partition_point(|k| k.volume < volume);
        let lower = self.knots[i - 1].volume;
        let area = (self.knots[i].volume - lower) / self.step;
        let index = (i - 1) as f64;
        Ok((
            self.bottom + index * self.step + (volume - lower) / area,
            area,
        ))
    }

    /// Sample at a local water level in metres. A fully submerged hull
    /// displaces its whole volume even as the pressure head keeps rising.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "nonnegative band, saturated at the last knot"
    )]
    pub fn at(&self, level: f64) -> Displacement {
        let distance = (level - self.bottom).max(0.0);
        let band = (distance / self.step).min(f64::from(INTERVALS));
        let i = band as usize;
        let a = self.knots[i];
        let b = self.knots[(i + 1).min(BANDS)];
        let volume = a.volume + (b.volume - a.volume) * band.fract();
        let delta = if i == BANDS {
            distance - f64::from(INTERVALS) * self.step
        } else {
            band.fract() * self.step
        };
        Displacement {
            volume,
            integral: a.integral + a.volume.midpoint(volume) * delta,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn wedge() -> [Face; 8] {
        let [a, b, c, d, e, f] = [
            [-1., 1., 0.],
            [1., 1., 0.],
            [0., 0., 0.],
            [-1., 1., 2.],
            [1., 1., 2.],
            [0., 0., 2.],
        ];
        [
            [a, b, c],
            [d, f, e],
            [a, c, f],
            [a, f, d],
            [b, e, f],
            [b, f, c],
            [a, d, e],
            [a, e, b],
        ]
    }

    #[test]
    fn v_bottom_load_and_work_follow_the_submerged_section() {
        let profile = DisplacementCurve::new(&wedge()).expect("admissible solid");
        let (height, area) = profile.waterline(0.5).expect("floating load");
        assert!((height - 0.5).abs() < 1e-12 && (area - 2.).abs() < 0.01);
        for h in [-0.5_f64, 0., 0.23, 0.5, 0.73, 1., 1.5] {
            let wet = h.clamp(0., 1.);
            let actual = profile.at(h);
            assert!((actual.volume - 2. * wet.powi(2)).abs() < 1e-5);
            let work = (2. / 3.) * wet.powi(3) + 2. * (h - 1.).max(0.);
            assert!((actual.integral - work).abs() < 1e-5);
            let slope = (profile.at(h + 1e-7).integral - profile.at(h - 1e-7).integral) / 2e-7;
            assert!((slope - actual.volume).abs() < 2e-7);
        }
    }

    #[test]
    fn sloping_tetrahedron_recovers_cubic_volume() {
        let [a, b, c, d] = [[0., -2., 0.], [-1., 1., 0.], [1., 1., 0.], [0., 1., 2.]];
        let faces = [[a, b, c], [a, d, b], [a, c, d], [b, d, c]];
        let profile = DisplacementCurve::new(&faces).expect("admissible solid");
        for h in [0.1_f64, 0.25, 0.5, 0.75, 0.9] {
            let v = 2. * h.powi(3);
            let y = h * 3. - 2.;
            assert!((profile.at(y).volume - v).abs() < 3e-5);
            assert!((profile.waterline(v).expect("floating load").0 - y).abs() < 2e-4);
        }
    }

    #[test]
    fn reject_invalid_loads_and_shells() {
        let mut faces = wedge();
        let curve = DisplacementCurve::new(&faces).expect("admissible solid");
        for load in [0., -1., 2.1, f64::NAN, f64::INFINITY] {
            assert!(curve.waterline(load).is_err());
        }
        assert!(DisplacementCurve::new(&[]).is_err());
        assert!(DisplacementCurve::new(&faces[1..]).is_err());
        for tri in &mut faces {
            tri.swap(0, 1);
        }
        assert!(DisplacementCurve::new(&faces).is_err());
        faces[1][1][0] = f64::NAN;
        assert!(DisplacementCurve::new(&faces).is_err());
    }
}
