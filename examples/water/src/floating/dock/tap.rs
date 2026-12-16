//! A turbulent round jet in free fall. Material labels are times at
//! the nozzle. Tick and view sample the same trajectory independently.
use super::{GRAVITY, TAP, TAP_RADIUS, TAP_SPEED};
use std::f64::consts::PI;

// The first harmonic translates the jet. The higher ones deform it.
const N: usize = 6;
pub(in crate::floating) const SIDES: usize = 16;
pub(in crate::floating) type Ring = [[f64; 3]; SIDES];
// The angular basis is shared by the tap, round drain and slotted ports.
// Only dimensionless numbers are cached. No phase is advanced here.
struct Modes {
    harmonic: [[f64; 2]; N],
    basis: [[[f64; 2]; N]; SIDES],
}

static MODES: std::sync::LazyLock<Modes> = std::sync::LazyLock::new(|| {
    let mut harmonic = std::array::from_fn(|i| {
        let m = (i + 1) as f64;
        let k = (m * (m + 1.)).sqrt();
        [m.powf(-5. / 6.), if i % 2 == 0 { k } else { -k }]
    });
    let optical = 1.5 * (N as f64 + 0.5).powf(-2. / 3.);
    let norm = optical + harmonic.iter().map(|v| v[0] * v[0]).sum::<f64>();
    for v in &mut harmonic {
        v[0] *= (2. / norm).sqrt();
    }
    let basis = std::array::from_fn(|j| {
        std::array::from_fn(|i| {
            let (s, c) = (2. * PI * ((i + 1) * j) as f64 / SIDES as f64).sin_cos();
            [c, s]
        })
    });
    Modes { harmonic, basis }
});

pub(in crate::floating) struct Inlet {
    length: f64,
    pub(in crate::floating) rms: f64,
}

impl Inlet {
    // Smooth-pipe inlet estimates. For slots this is an equivalent
    // hydraulic diameter closure, not a reconstruction inside the port.
    fn new(radius: f64, speed: f64) -> Self {
        let diameter = 2. * radius;
        let reynolds = speed * diameter / 1e-6;
        let rms = if reynolds > 2300. {
            speed * 0.16 * reynolds.powf(-0.125)
        } else {
            0.
        };
        Self {
            length: 0.07 * diameter,
            rms,
        }
    }

    pub(in crate::floating) fn radius(area: f64, slotted: bool) -> f64 {
        if slotted {
            // Half the hydraulic diameter 4A/P.
            area / (super::PORT_WIDTH + area / super::PORT_WIDTH)
        } else {
            (area / PI).sqrt()
        }
    }

    pub(in crate::floating) fn port(area: f64, speed: f64, slotted: bool) -> Self {
        Self::new(Self::radius(area, slotted), speed)
    }

    fn elapsed(&self, age: f64) -> f64 {
        age * self.rms / self.length
    }

    // Integrated transverse displacement variance. Ballistic at first,
    // diffusive after an eddy turnover.
    fn spread(&self, age: f64) -> f64 {
        let u = self.elapsed(age);
        self.length * (2. * (u + (-u).exp_m1())).max(0.).sqrt()
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded dimensionless material inputs"
    )]
    pub(in crate::floating) fn spectrum(&self, age: f64) -> [f32; 2] {
        [
            (self.rms * self.rms * self.length / 0.000_072_8) as f32,
            self.elapsed(age) as f32,
        ]
    }

    pub(in crate::floating) fn section(
        &self,
        distance: f64,
        age: f64,
        radius: f64,
        slot: bool,
    ) -> [[f64; 2]; SIDES] {
        let width = self.spread(age);
        let amplitudes = MODES.harmonic.map(|[weight, k]| {
            let (s, c) = (k * distance).sin_cos();
            [width * weight * c, width * weight * s]
        });
        let (a, b) = if slot {
            let x = super::PORT_WIDTH * 0.5;
            (x, PI * radius * radius / (3.708_149_354_602_743_8 * x))
        } else {
            (radius, radius)
        };
        let mut points = MODES.basis.map(|basis| {
            let mut delta = 0.;
            for i in 1..N {
                delta += amplitudes[i][0] * basis[i][0] + amplitudes[i][1] * basis[i][1];
            }
            let [u, v] = basis[0].map(|v| if slot { v.signum() * v.abs().sqrt() } else { v });
            let (x, y) = (u * a, v * b);
            // The turbulent displacement is in metres along this radius.
            // Dividing by the minor radius everywhere would amplify it
            // along the width without bound as a slot dries.
            let scale = 1. + delta / (x * x + y * y + delta * delta).sqrt();
            [x * scale, y * scale]
        });
        // Correct both the mean-square radius and the actual polygonal
        // approximation. The volume flux is identical through every ring.
        let mut twice_area = 0.;
        let mut centroid = [0.; 2];
        for i in 0..SIDES {
            let a = points[i];
            let b = points[(i + 1) % SIDES];
            let area = a[0] * b[1] - a[1] * b[0];
            for j in 0..2 {
                centroid[j] += (a[j] + b[j]) * area;
            }
            twice_area += area;
        }
        let factor = radius * (2. * PI / twice_area).sqrt();
        for p in &mut points {
            for j in 0..2 {
                p[j] = (p[j] - centroid[j] / (3. * twice_area)) * factor;
            }
        }
        points
    }
}

pub(in crate::floating) struct Tap(Inlet);

impl Tap {
    pub(super) fn new() -> Self {
        Self(Inlet::new(TAP_RADIUS, TAP_SPEED))
    }

    pub(in crate::floating) fn spectrum(&self, age: f64) -> [f32; 2] {
        self.0.spectrum(age)
    }

    // Air fraction of the swept cross-section of an intact corrugated
    // vertical jet. A two-sigma annulus estimates the cavity width. Use
    // this share to limit the work available to sustain the surface film.
    pub(super) fn air_share(&self, age: f64, radius: f64) -> f64 {
        1. - (radius / (radius + 2. * self.0.spread(age))).powi(2)
    }

    pub(in crate::floating) fn trajectory(&self, birth: f64, age: f64) -> [f64; 3] {
        let [weight, k] = MODES.harmonic[0];
        let (s, c) = (k * TAP_SPEED * birth / TAP_RADIUS).sin_cos();
        let delta = weight * self.0.spread(age);
        [
            TAP[0] + delta * c,
            TAP[1] - age * (TAP_SPEED + 0.5 * GRAVITY * age),
            TAP[2] + delta * s,
        ]
    }

    pub(in crate::floating) fn ring(&self, birth: f64, age: f64) -> Ring {
        let centre = self.trajectory(birth, age);
        let radius = TAP_RADIUS * (TAP_SPEED / (TAP_SPEED + GRAVITY * age)).sqrt();
        self.0
            .section(birth * TAP_SPEED / TAP_RADIUS, age, radius, false)
            .map(|[x, z]| [centre[0] + x, centre[1], centre[2] + z])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draining_and_flooding_keep_their_accepted_area_and_centre() {
        for slot in [false, true] {
            for i in 1..81 {
                let t = f64::from(i) / 80.;
                let area = if slot {
                    super::super::PORT_WIDTH * super::super::PORT_HEIGHT * t.powi(3)
                } else {
                    super::super::OUTLET_AREA * t
                };
                let speed = 3. * t.sqrt();
                let inlet = Inlet::port(area, speed, slot);
                let age = 0.25 * t;
                let u = speed.hypot(age * GRAVITY);
                let r = (area * speed / (PI * u)).sqrt();
                for phase in [3. * t, 0., 0.71, 1.42, 3.55, 4.9, 5.6] {
                    let p = inlet.section(phase, age, r, slot);
                    let mut a = 0.;
                    let mut centre = [0.; 2];
                    for j in 0..SIDES {
                        let [x, y] = p[j];
                        let [v, w] = p[(j + 1) % SIDES];
                        let da = 0.5 * (x * w - y * v);
                        assert!(da > 0.);
                        a += da;
                        centre[0] += (x + v) * da / 3.;
                        centre[1] += (y + w) * da / 3.;
                    }
                    assert!((a * u - area * speed).abs() < area * 1e-12);
                    assert!(centre[0].hypot(centre[1]) < a * 1e-12);
                }
            }
        }
        let optical = 1.
            - MODES
                .harmonic
                .iter()
                .map(|q| q[0] * q[0] * 0.5)
                .sum::<f64>();
        assert!((optical - 0.203).abs() < 0.001);
    }

    #[test]
    fn falling_sections_carry_the_emitted_flow_at_the_projected_centre() {
        let tap = Tap::new();
        for i in 0..161 {
            let birth = f64::from(i) / 60.;
            let age = f64::from(i) / 1100.;
            let centre = tap.trajectory(birth, age);
            let section = tap.ring(birth, age);
            let mut area = 0.;
            let mut x = 0.;
            let mut z = 0.;
            for j in 0..SIDES {
                let a = section[j];
                let b = section[(j + 1) % SIDES];
                let w = 0.5
                    * ((a[0] - centre[0]) * (b[2] - centre[2])
                        - (b[0] - centre[0]) * (a[2] - centre[2]));
                assert!(w > 0.);
                x += w * (a[0] + b[0] + centre[0]) / 3.;
                z += w * (a[2] + b[2] + centre[2]) / 3.;
                area += w;
            }
            assert!((area * (TAP_SPEED + GRAVITY * age) - super::super::FILL_RATE).abs() < 2e-15);
            assert!((x / area - centre[0]).hypot(z / area - centre[2]) < 1e-14);
        }
    }
}
