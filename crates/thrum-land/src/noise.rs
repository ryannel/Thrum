//! Hills and ridges out of numbers.

use thrum_core::profile::Number;

use crate::n;

/// Noise to make ground from. The same seed gives the same ground on every machine.
///
/// It is gradient noise on a square lattice, in five octaves: each is half as wide as the one before
/// it, two fifths as high and turned, so that the lattice never shows as a grid of hills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Noise(u32);

/// Octaves of a shape.
const OCTAVES: i32 = 5;
/// How high an octave is beside the one before it.
const GAIN: Number = Number::literal(0.4);
/// What five octaves add up to at most.
const WHOLE: Number = Number::literal(1.0 + 0.4 + 0.16 + 0.064 + 0.0256);
/// Gradient noise reaches half the diagonal of a square.
const REACH: Number = Number::literal(std::f32::consts::SQRT_2);

/// Sixteen directions, a sixteenth of a turn apart.
const DIRECTIONS: [[Number; 2]; 16] = {
    const A: f32 = 0.923_879_5;
    const B: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const C: f32 = 0.382_683_43;
    const fn d(x: f32, z: f32) -> [Number; 2] {
        [Number::literal(x), Number::literal(z)]
    }
    [
        d(1.0, 0.0),
        d(A, C),
        d(B, B),
        d(C, A),
        d(0.0, 1.0),
        d(-C, A),
        d(-B, B),
        d(-A, C),
        d(-1.0, 0.0),
        d(-A, -C),
        d(-B, -B),
        d(-C, -A),
        d(0.0, -1.0),
        d(C, -A),
        d(B, -B),
        d(A, -C),
    ]
};

impl Noise {
    /// Noise of one seed.
    pub const fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// Other noise, for a second use of one seed.
    #[must_use]
    pub const fn other(self, stream: u32) -> Self {
        Self(self.0 ^ stream.wrapping_mul(0x9E37_79B1).rotate_left(11))
    }

    /// Round hills some `wide` metres from one to the next, from -1 to 1.
    // Compiled here, where it is optimised: a game being written has its own crate unoptimised.
    #[inline(never)]
    pub fn hills(self, x: Number, z: Number, wide: Number) -> Number {
        let mut sum = Number::ZERO;
        self.octaves(x, z, wide, |high, value| sum = sum + high * value);
        // The octaves all but never reach their highest together. Bending the ends lets a hill be as
        // high as a maker says without a flat top.
        let most = sum.clamp(-Number::ONE, Number::ONE);
        most * (n(3) - most * most) / n(2)
    }

    /// Ridges with sharp crests some `wide` metres apart, from -1 in the valleys to 1 on a crest.
    #[inline(never)]
    pub fn ridges(self, x: Number, z: Number, wide: Number) -> Number {
        let mut sum = Number::ZERO;
        // Small crests stand on large ones and leave the valley floors smooth.
        let mut above = Number::ONE;
        self.octaves(x, z, wide, |high, value| {
            let crest = Number::ONE - value.abs();
            let crest = crest * crest;
            sum = sum + high * crest * above;
            above = crest;
        });
        sum / WHOLE * n(2) - Number::ONE
    }

    /// One octave alone, from -1 to 1.
    #[inline]
    pub fn plain(self, x: Number, z: Number) -> Number {
        lattice(self.0, x, z) * REACH
    }

    #[inline]
    fn octaves(self, x: Number, z: Number, wide: Number, mut each: impl FnMut(Number, Number)) {
        const TURN: [Number; 2] = [Number::literal(0.8), Number::literal(0.6)];
        // A width of nothing has no hills to put in it.
        if wide <= Number::ZERO {
            return;
        }
        let (mut x, mut z) = (x / wide, z / wide);
        let mut high = Number::ONE;
        for octave in 0..OCTAVES {
            let seed = self
                .0
                .wrapping_add(octave.unsigned_abs().wrapping_mul(0x5BD1_E995));
            // Noise is nothing at every corner of its lattice. So that no corner of one octave lies on
            // another's, the middle of the world included, each lattice stands where its seed says.
            let place = hash(seed, 0, 0);
            let [east, south] =
                [place, place >> 8].map(|bits| n((bits & 255).cast_signed()) / n(256));
            each(high, lattice(seed, x + east, z + south) * REACH);
            let [c, s] = TURN;
            (x, z) = ((x * c - z * s) * n(2), (x * s + z * c) * n(2));
            high = high * GAIN;
        }
    }
}

#[inline]
fn hash(seed: u32, x: i32, z: i32) -> u32 {
    let mut m = x.cast_unsigned().wrapping_mul(198_491_317)
        ^ z.cast_unsigned().wrapping_mul(6_542_989)
        ^ seed;
    m = (m ^ (m >> 16)).wrapping_mul(0x45D9_F3B5);
    m = (m ^ (m >> 15)).wrapping_mul(0x2C1B_3C6D);
    m ^ (m >> 14)
}

/// Gradient noise at a point of the unit lattice, with a second derivative that has no steps.
#[inline]
fn lattice(seed: u32, x: Number, z: Number) -> Number {
    let (fx, fz) = (x.floor(), z.floor());
    let (i, j) = (fx.to_i32(), fz.to_i32());
    let (u, v) = (x - fx, z - fz);
    let corner = |i: i32, j: i32, u: Number, v: Number| {
        let [gx, gz] = DIRECTIONS[(hash(seed, i, j) >> 28) as usize];
        gx * u + gz * v
    };
    let fade = |t: Number| t * t * t * (t * (t * n(6) - n(15)) + n(10));
    let mix = |a: Number, b: Number, t: Number| a + (b - a) * t;
    let (su, sv) = (fade(u), fade(v));
    let one = Number::ONE;
    let (east, south) = (i.wrapping_add(1), j.wrapping_add(1));
    mix(
        mix(corner(i, j, u, v), corner(east, j, u - one, v), su),
        mix(
            corner(i, south, u, v - one),
            corner(east, south, u - one, v - one),
            su,
        ),
        sv,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn each(count: i32, mut see: impl FnMut(Number, Number)) {
        for z in 0..count {
            for x in 0..count {
                see(n(x * 37 - 9_000) / n(7), n(z * 41 - 11_000) / n(7));
            }
        }
    }

    #[test]
    fn hills_and_ridges_stay_within_one_and_use_most_of_it() {
        let land = Noise::new(44);
        for shape in [Noise::hills, Noise::ridges] {
            let (mut low, mut high) = (n(9), n(-9));
            each(300, |x, z| {
                let height = shape(land, x, z, n(60));
                low = low.min(height);
                high = high.max(height);
            });
            assert!(low >= n(-1) && high <= n(1), "{low:?} {high:?}");
            assert!(high - low > Number::literal(1.1), "{low:?} {high:?}");
        }
    }

    #[test]
    fn no_place_is_the_same_in_every_country() {
        // Lattices that all stand on the middle of the world would meet there, and one beside it.
        for shape in [Noise::hills, Noise::ridges] {
            for [x, z] in [[0, 0], [300, 0], [0, -900], [-1_500, 600], [1_237, 455]] {
                let heights = (0..64).map(|seed| shape(Noise::new(seed), n(x), n(z), n(300)));
                let [low, high] = heights.fold([n(1), n(-1)], |[low, high], height| {
                    [low.min(height), high.max(height)]
                });
                let far = Number::literal(0.6);
                assert!(low < -far && high > far, "{x} {z}: {low:?} {high:?}");
            }
        }
    }

    #[test]
    fn a_seed_names_one_ground_and_a_width_scales_it() {
        let (a, b) = (Noise::new(1), Noise::new(2));
        let at = |noise: Noise, x: i32, wide: i32| noise.hills(n(x), n(3 * x), n(wide));
        assert_ne!(at(a, 41, 100).to_bits(), at(b, 41, 100).to_bits());
        assert_ne!(at(a, 41, 100).to_bits(), at(a.other(1), 41, 100).to_bits());
        assert_eq!(at(a, 41, 128).to_bits(), at(a, 82, 256).to_bits());
        // The bits every device must find.
        let bits =
            [(17, 100), (-3_000, 900), (4_095, 77)].map(|(x, wide)| at(a, x, wide).to_bits());
        assert_eq!(bits, [1_049_532_075, 1_049_942_550, 3_171_409_906]);
    }
}
