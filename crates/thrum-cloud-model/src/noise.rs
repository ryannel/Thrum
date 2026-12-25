//! Mip-zero reference for the GPU's two repeat-sampled, unorm8 volumes.
use crate::Field;
use std::cell::Cell;

/// Period in metres of the shape volume.
pub const SHAPE_PERIOD: f64 = 6400.0;
/// Horizontal period in metres of the broad bank-shaping octave.
pub const BANK_NOISE_PERIOD: f64 = 22_400.0;
/// Period in metres of the detail volume.
pub const DETAIL_PERIOD: f64 = 800.0;
/// Shape volume extent on each axis.
pub const SHAPE_SIZE: u32 = 128;
/// Detail volume extent on each axis.
pub const DETAIL_SIZE: u32 = 64;

const SHAPE_CACHE_SIZE: usize = 1024;
thread_local! {
    // Rays repeatedly interpolate the same neighbouring texels. Cache only
    // immutable hash results, keyed by both seed and wrapped texel index.
    static SHAPE_TEXELS: [Cell<(u64, [f64; 4])>; SHAPE_CACHE_SIZE] =
        const { [const { Cell::new((u64::MAX, [0.0; 4])) }; SHAPE_CACHE_SIZE] };
}

impl Field {
    pub(crate) fn bank_shape(&self, point: [f64; 3], height: f64, deck: f64) -> f64 {
        let smoothstep = |low, high, value| crate::smooth((value - low) / (high - low));
        let weight = smoothstep(0.12, 0.45, deck) * (1.0 - smoothstep(0.73, 0.98, deck));
        if weight == 0.0 {
            return 1.0;
        }
        // Match the wrapped GPU phases before scaling either octave.
        let broad = |x: f64| x.rem_euclid(BANK_NOISE_PERIOD) / BANK_NOISE_PERIOD * SHAPE_PERIOD;
        let swell = self.shape_noise([broad(point[0]), 0.31 * SHAPE_PERIOD, broad(point[2])]);
        let bank_height = smoothstep(0.32, 0.68, swell);
        let octave = [2.0, 3.0, 2.0];
        let billow = self.shape_noise(std::array::from_fn(|axis| {
            point[axis].rem_euclid(SHAPE_PERIOD) * octave[axis]
        }));
        let bottom = 0.05 + 0.59 * bank_height + 0.08 * billow;
        let top = 0.55 + 0.45 * bank_height;
        let interval = smoothstep(0.78 * bottom, bottom + 0.12, height)
            * (1.0 - smoothstep(top - 0.18, top, height));
        let separation = smoothstep(0.20, 0.48, swell + 0.16 * billow);
        1.0 - weight + weight * interval * (0.28 + 0.72 * separation)
    }

    pub(crate) fn shape_noise(&self, point: [f64; 3]) -> f64 {
        self.shape_volume(point)[0]
    }

    /// The broad, the middle and the fine octave of the shape volume, each on its own.
    pub(crate) fn shape_octaves(&self, point: [f64; 3]) -> [f64; 3] {
        let [_, broad, middle, fine] = self.shape_volume(point);
        [broad, middle, fine]
    }

    /// The four channels of the shape volume: the sum of its octaves, then each octave.
    fn shape_volume(&self, point: [f64; 3]) -> [f64; 4] {
        SHAPE_TEXELS.with(|cache| {
            volume(point, SHAPE_PERIOD, SHAPE_SIZE, |texel, uv| {
                let width = u64::from(SHAPE_SIZE);
                let [x, y, z] = texel.map(u64::from);
                let index = (z * width + y) * width + x;
                let key = (u64::from(self.seed) << 32) | index;
                let hash = (key ^ (key >> 17)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let at = usize::try_from(hash >> (u64::BITS - SHAPE_CACHE_SIZE.ilog2()))
                    .expect("bounded cache slot");
                let (previous, value) = cache[at].get();
                if previous == key {
                    return value;
                }
                let octaves = [
                    self.billow(uv, 8, 50),
                    self.billow(uv, 20, 53),
                    self.billow(uv, 50, 56),
                ];
                let sum = 0.55 * octaves[0] + 0.30 * octaves[1] + 0.15 * octaves[2];
                let [broad, middle, fine] =
                    octaves.map(|octave| ((octave - 0.15) / 0.68).clamp(0.0, 1.0));
                let value = [((sum - 0.22) / 0.56).clamp(0.0, 1.0), broad, middle, fine];
                cache[at].set((key, value));
                value
            })
        })
    }

    pub(crate) fn detail_noise(&self, point: [f64; 3]) -> f64 {
        volume(point, DETAIL_PERIOD, DETAIL_SIZE, |_, uv| {
            let (site, f) = lattice(uv.map(|x| x * 32.0));
            let [value] = interpolate(f.map(crate::smooth), |offset| {
                let [x, y, z] = std::array::from_fn(|i| (site[i] + offset[i]).rem_euclid(32));
                [self.random(x, y, z, 41)]
            });
            [value]
        })[0]
    }

    fn billow(&self, uv: [f64; 3], period: i64, stream: u32) -> f64 {
        let (site, local) = lattice(uv.map(|x| x * period as f64));
        let mut nearest: f64 = 9.0;
        for z in -1..=1 {
            for y in -1..=1 {
                for x in -1..=1 {
                    let offset = [x, y, z];
                    let [i, j, k] =
                        std::array::from_fn(|axis| (site[axis] + offset[axis]).rem_euclid(period));
                    let mut distance = 0.0;
                    for axis in 0..3 {
                        let centre = self.random(i, j, k, stream + [0, 1, 2][axis]);
                        let delta = offset[axis] as f64 + centre - local[axis];
                        distance += delta * delta;
                    }
                    nearest = nearest.min(distance);
                }
            }
        }
        (1.0 - nearest.sqrt()).max(0.0)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "wrapped texel coordinates are below the u32 texture size"
)]
fn volume<const N: usize>(
    point: [f64; 3],
    period: f64,
    size: u32,
    texel: impl Fn([u32; 3], [f64; 3]) -> [f64; N],
) -> [f64; N] {
    let size_f = f64::from(size);
    let (site, local) = lattice(point.map(|x| (x.rem_euclid(period) / period) * size_f - 0.5));
    interpolate(local, |offset| {
        let wrapped =
            std::array::from_fn(|i| (site[i] + offset[i]).rem_euclid(i64::from(size)) as u32);
        let uv = wrapped.map(|x| (f64::from(x) + 0.5) / size_f);
        texel(wrapped, uv).map(|value| (value * 255.0).round() / 255.0)
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "coordinates are bounded lattice positions"
)]
fn lattice(position: [f64; 3]) -> ([i64; 3], [f64; 3]) {
    (
        position.map(|x| x.floor() as i64),
        position.map(|x| x - x.floor()),
    )
}

fn interpolate<const N: usize>(f: [f64; 3], texel: impl Fn([i64; 3]) -> [f64; N]) -> [f64; N] {
    let mut value = [0.0; N];
    for z in 0..=1 {
        for y in 0..=1 {
            for x in 0..=1 {
                let offset = [x, y, z];
                let weight = (0..3)
                    .map(|i| if offset[i] == 0 { 1.0 - f[i] } else { f[i] })
                    .product::<f64>();
                for (sum, sample) in value.iter_mut().zip(texel(offset)) {
                    *sum += weight * sample;
                }
            }
        }
    }
    value
}
