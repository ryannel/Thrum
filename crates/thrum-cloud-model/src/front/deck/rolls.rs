//! Circulation within the marine layer. Birth sites move with the air.
//! A turn of the wind rotates each eddy about its own centre.
use super::{SIDE, lattice_random, smooth};

// Normalised negative horizontal Laplacian of (1-q)^4, q the squared
// elliptical radius. The rising core and sinking flanks balance for
// every aspect ratio, before local heating and the inversion limit.
fn overturn(x: f64, z: f64, aspect: f64) -> f64 {
    let s = x * x;
    let t = z * z;
    let h = 1. - s - t;
    if h <= 0. {
        return 0.;
    }
    let a = aspect * aspect;
    h * h * (h - 6. * (s * a + t) / (a + 1.))
}

struct Eddies {
    radius: f64,
    aspect: f64,
    normal: [f64; 2],
    life: f64,
    stream: u32,
}

pub(super) fn circulation(
    seed: u32,
    depth: f64,
    orientation: Option<[f64; 2]>,
    travel: [f64; 2],
    turnovers: impl Fn(f64, f64) -> f64,
    xz: &[f64],
    columns: &mut [[f32; 4]],
) {
    // Use the unfilled columns themselves for the two contributions.
    // The short cells persist in calm air. Rolls require a wind axis.
    if let Some(normal) = orientation {
        Eddies {
            radius: depth * 2.7,
            aspect: 4.5,
            normal,
            life: 5.,
            stream: 191,
        }
        .deposit(seed, xz, travel, &turnovers, columns, 0);
    }
    Eddies {
        radius: depth * 1.6,
        aspect: 1.,
        normal: [1., 0.],
        life: 1.5,
        stream: 195,
    }
    .deposit(seed, xz, travel, turnovers, columns, 1);
}

impl Eddies {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "site indices wrap over the u32 hash period and bounded lift fits f32"
    )]
    fn deposit(
        &self,
        seed: u32,
        xz: &[f64],
        travel: [f64; 2],
        turnovers: impl Fn(f64, f64) -> f64,
        columns: &mut [[f32; 4]],
        channel: usize,
    ) {
        let [a, b] = self.normal;
        let minor = self.radius;
        let major = minor * self.aspect;
        // Give each site the same area regardless of orientation. One
        // hash supplies two 16-bit offsets inside the square. A second
        // gives the site's renewal phase, independent of its neighbours.
        let step = minor * self.aspect.sqrt();
        let [ox, oz] = travel.map(|d| (-d / step) % 4_294_967_296.);
        let span = xz[xz.len() - 1];
        let offset = (SIDE - xz.len()) / 2;
        let sites = |c: f64, r: f64| {
            ((c - (span + r) / step).floor() as i64)..=((c + (span + r) / step).floor() as i64)
        };
        // Only visit columns in the bounding rectangle of this ellipse.
        let dx = (a * minor).hypot(b * major);
        let dz = (b * minor).hypot(a * major);
        let rows = |start: f64, radius: f64| {
            xz.partition_point(|&v| v < start - radius)
                ..xz.partition_point(|&v| v <= start + radius)
        };
        for col in sites(ox, dx) {
            for row in sites(oz, dz) {
                let x = (col as f64 - ox) * step;
                let z = (row as f64 - oz) * step;
                let random = |k: u32| lattice_random(seed, col as u32, row as u32, k, self.stream);
                let count =
                    turnovers(x + 0.5 * step, z + 0.5 * step) / self.life + random(u32::MAX);
                let epoch = count.floor();
                let phase = smooth(count - epoch);
                for (id, amplitude) in [(epoch, 1. - phase), (epoch + 1., phase)] {
                    let p = random(id as i64 as u32) * 65536.;
                    let (u, v) = (x + step * p.fract(), z + step * (p.floor() / 65536.));
                    let range = rows(u, dx);
                    if range.is_empty() {
                        continue;
                    }
                    for j in rows(v, dz) {
                        let begin = (j + offset) * SIDE + offset;
                        let line = &mut columns[begin..begin + xz.len()];
                        let z = xz[j] - v;
                        for i in range.clone() {
                            let x = xz[i] - u;
                            let k = overturn(
                                (x * a + z * b) / minor,
                                (z * a - x * b) / major,
                                self.aspect,
                            );
                            line[i][channel] += (amplitude * k) as f32;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SIDE, circulation, overturn};

    #[test]
    fn a_rising_centre_returns_its_air_on_the_flanks() {
        for aspect in [1., 4.5] {
            let at = |i: i32| (f64::from(i) + 0.5) / 128. - 1.;
            let mut net = 0.;
            let mut rising = 0.;
            for i in 0..256 {
                for j in 0..256 {
                    let v = overturn(at(i), at(j), aspect);
                    net += v;
                    rising += v.max(0.);
                }
            }
            assert!(rising > 100.);
            assert!(
                net.abs() < 1e-5 * rising,
                "aspect {aspect} has net {net} of {rising}"
            );
            assert!(overturn(1., 0., aspect).abs() < f64::EPSILON);
        }
    }

    #[test]
    fn transported_rolls_turn_around_their_own_centres() {
        let xz: [f64; SIDE] = std::array::from_fn(|i| (i as f64 - 0.5 * (SIDE - 1) as f64) * 240.);
        let at = |angle: f64, dx: f64| {
            let mut cells = vec![[0.; 4]; SIDE * SIDE];
            let (s, c) = angle.sin_cos();
            circulation(
                39,
                720.,
                Some([c, s]),
                [80_000_000. + dx, -44_000_000.],
                |_, _| 4.5,
                &xz,
                &mut cells,
            );
            cells
        };
        let start = at(0., 0.);
        let turned = at(0.001, 0.);
        let moved = at(0., 240.);
        let mut energy = 0.;
        let mut change = 0.;
        for i in 0..SIDE * SIDE {
            energy += start[i][0].powi(2);
            change += (turned[i][0] - start[i][0]).powi(2);
            assert_eq!(start[i][1].to_bits(), turned[i][1].to_bits());
            if (i + 1) % SIDE != 0 {
                for k in 0..2 {
                    assert!((moved[i + 1][k] - start[i][k]).abs() < 1e-5);
                }
            }
        }
        assert!(energy > 10.);
        assert!(
            change > 0. && change < energy * 0.0001,
            "{change} of {energy}"
        );
    }
}
