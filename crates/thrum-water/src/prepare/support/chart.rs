//! Immutable broad phase for the initial chart hit. A depth trial
//! cannot turn an unowned raster fragment into a river surface. Never
//! use this test for the *refined* point or another body's receiver.
use super::Geometry;
use thrum_water_model::{BodyKind, Map};

struct Envelope {
    origin: [f64; 2],
    spacing: f64,
    reach: f64,
    size: [usize; 2],
    sums: Vec<u32>,
}

impl Envelope {
    // All interpolants, including first wetting via the bed, lie between
    // sample levels. A connected bank can carry the level of a distant
    // origin, so use the maximum over the entire reach and every gauge.
    // A join may read a *different* reach. Keep that rectangle.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "use the same rounded lattice as map_cell"
    )]
    fn new(map: &Map, id: usize, reach: f32, quads: usize) -> Option<Self> {
        let declaration = map.body(id)?;
        let BodyKind::Chart(chart) = &declaration.kind else {
            return None;
        };
        if !reach.is_finite() || reach < 0. || chart.ends.iter().any(|e| !e.is_brink()) {
            return None;
        }
        let heights = map.bed().heights();
        // One temporary word per centre plus a zero row and column.
        // Do not scan a huge world for a small local pond.
        if heights.len() > quads.saturating_mul(16).min(1 << 24) {
            return None;
        }
        let mut hi = declaration.level;
        let mut magnitude = 1.0_f64;
        let mut include = |levels: &[f64]| {
            for &h in levels {
                hi = hi.max(h);
                magnitude = magnitude.max(h.abs());
            }
        };
        include(&chart.levels);
        let mut fixed = declaration.stage.min.to_bits() == declaration.stage.max.to_bits();
        if let Some((river, index)) = map.river_of(id) {
            let samples = &map.river(river)?.charts.get(index)?.samples;
            fixed &= samples.len() == 1;
            for sample in samples {
                include(&sample.levels);
            }
        }
        let stage = declaration.stage;
        let margin = map.profile().margin_height;
        magnitude += stage.min.abs().max(stage.max.abs()) + margin;
        for &h in heights {
            magnitude = magnitude.max(h.abs());
        }
        // Room for the rounded samples, wetting and bank interpolation,
        // stage offset, bilinear bed and final margin comparison.
        let tolerance = 128. * f64::from(f32::EPSILON) * magnitude;
        let ceiling = hi + stage.max + margin + tolerance;
        let (origin, step, size) = map.bed().lattice();
        let origin = origin.map(|x| f64::from(x as f32));
        let spacing = f64::from(step as f32);
        if !ceiling.is_finite()
            || magnitude > f64::from(f32::MAX) / 8.
            || !origin.iter().all(|v| v.is_finite())
            || spacing < f64::from(f32::MIN_POSITIVE)
            || !spacing.is_finite()
        {
            return None;
        }
        let [nx, nz] = size;
        let supports = map.support_origins(id);
        let stride = nx + 1;
        let mut sums = vec![0; stride * (nz + 1)];
        for (z, row) in heights.chunks_exact(nx).enumerate() {
            let mut count = 0;
            for (x, &h) in row.iter().enumerate() {
                let i = z * nx + x;
                // With one fixed datum only a footprint node or a
                // connected bank origin can supply the candidate bit.
                // Otherwise keep every possibly low bed corner, even
                // outside today's footprint or disconnected at both ends.
                let possible = if fixed {
                    chart.footprint[i] || supports[i].is_some()
                } else {
                    h <= ceiling
                };
                count += u32::from(possible);
                let before = z * stride + x + 1;
                sums[before + stride] = sums[before] + count;
            }
        }
        if sums.last().copied()? == u32::try_from(heights.len()).ok()? {
            return None;
        }
        Some(Self {
            origin,
            spacing,
            size,
            reach: f64::from(reach),
            sums,
        })
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "outward-rounded indices saturated to the summed area table"
    )]
    fn overlaps(&self, lo: [f32; 4], hi: [f32; 4]) -> bool {
        let mut bounds = [[0; 2]; 2];
        for i in 0..2 {
            let a = f64::from(lo[i]);
            let b = f64::from(hi[i]);
            if !a.is_finite() || !b.is_finite() || a > b {
                return true;
            }
            // Vertex displacement bounds every convex raster hit. Cover
            // all four interpolation neighbours plus map_cell's single
            // residual correction and GPU coordinate rounding.
            let round = 64.
                * f64::from(f32::EPSILON)
                * (a.abs() + b.abs() + self.origin[i].abs() + self.reach + 1.);
            let extent = self.reach + round;
            let left = ((a - self.origin[i] - extent) / self.spacing).floor() - 1.;
            let right = ((b - self.origin[i] + extent) / self.spacing).floor() + 3.;
            bounds[i] = [left, right].map(|v| (v as usize).min(self.size[i]));
        }
        let [[x0, x1], [z0, z1]] = bounds;
        let row = |z| z * (self.size[0] + 1);
        let width = |z| self.sums[row(z) + x1] - self.sums[row(z) + x0];
        width(z1) > width(z0)
    }
}

impl Geometry {
    pub(in crate::prepare) fn compact_chart(
        &mut self,
        map: &Map,
        id: usize,
        first: usize,
        reach: f32,
    ) {
        let Some(support) = Envelope::new(map, id, reach, (self.indices.len() - first) / 6) else {
            return;
        };
        let mut at = first;
        for next in (first..self.indices.len()).step_by(super::CHUNK) {
            let end = (next + super::CHUNK).min(self.indices.len());
            // Preserve primitive groups and the horizontal culling
            // footprint of every surviving draw span.
            let keep = self.indices[next..end]
                .as_chunks::<6>()
                .0
                .iter()
                .any(|indices| {
                    let a = self.vertices[indices[0] as usize];
                    let b = self.vertices[indices[2].max(indices[5]) as usize];
                    support.overlaps(a, b)
                });
            if keep {
                if next != at {
                    self.indices.copy_within(next..end, at);
                }
                at += end - next;
            }
        }
        self.indices.truncate(at);
    }
}

#[cfg(test)]
mod tests;
