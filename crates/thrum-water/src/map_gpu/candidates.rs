//! A broad phase for the exact point lookup. A supported centre can contribute
//! to any cell touching it. A chart also owns wet interpolated columns inside
//! its footprint. Keep both, and every row their join calculations can read.
//! These bits share the existing RGBA32Float bed layer. They never select a
//! winner or replace the interpolated bed, margin, rank or wetting test.
use super::{BODY_LIMIT, BodyKind, Map};

pub(super) struct Candidates {
    dependencies: [u16; BODY_LIMIT],
    footprint: Vec<u16>,
    masks: Vec<u16>,
    bed: Vec<[f32; 4]>,
    prepared: bool,
    pub(super) coverage: Coverage,
}

impl Candidates {
    pub(super) fn new(map: &Map) -> Self {
        let mut dependencies = [0_u16; BODY_LIMIT];
        let mut footprint = vec![0; map.bed().heights().len()];
        for id in 0..BODY_LIMIT {
            let Some(body) = map.body(id) else {
                break;
            };
            dependencies[id] = 1 << id;
            // A falling level can still cover centres of the preceding
            // tick. Include the whole connected range in the broad phase.
            if let Some(sills) = map.basin_sills(id) {
                for (bits, &sill) in footprint.iter_mut().zip(sills) {
                    *bits |= u16::from(sill.is_finite()) << id;
                }
            } else if matches!(body.kind, BodyKind::Sea) {
                for (bits, &bed) in footprint.iter_mut().zip(map.bed().heights()) {
                    *bits |= u16::from(bed < body.level + body.stage.max) << id;
                }
            }
            if let BodyKind::Chart(chart) = &body.kind {
                for end in chart.ends.iter().filter(|end| !end.is_brink()) {
                    dependencies[id] |= dependencies[end.body];
                }
                for (mask, inside) in footprint.iter_mut().zip(&chart.footprint) {
                    if *inside {
                        *mask |= 1 << id;
                    }
                }
            }
        }
        Self {
            dependencies,
            masks: footprint.clone(),
            footprint,
            bed: Vec::new(),
            prepared: false,
            coverage: Coverage::new(map),
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bed texels are GPU metres and masks fit sixteen bits"
    )]
    pub(super) fn update(&mut self, map: &Map) -> bool {
        self.masks.copy_from_slice(&self.footprint);
        for id in 0..BODY_LIMIT {
            if self.dependencies[id] == 0 {
                break;
            }
            for (mask, source) in self.masks.iter_mut().zip(map.support_origins(id)) {
                *mask |= u16::from(source.is_some()) << id;
            }
        }
        let mut dirty = !self.prepared;
        if !self.prepared {
            self.bed = map
                .bed()
                .heights()
                .iter()
                .map(|&h| [h as f32, 0.0, 0.0, 1.0])
                .collect();
            self.prepared = true;
        }
        for (&mask, pixel) in self.masks.iter().zip(&mut self.bed) {
            if pixel[1].to_bits() == f32::from(mask).to_bits() {
                continue;
            }
            dirty = true;
            let mut ids = mask;
            let mut reachable = 0;
            while ids != 0 {
                reachable |= self.dependencies[ids.trailing_zeros() as usize];
                ids &= ids - 1;
            }
            pixel[1] = f32::from(mask);
            pixel[2] = f32::from(reachable);
        }
        if dirty {
            self.coverage.refresh(&self.masks);
        }
        dirty
    }

    pub(super) fn bed(&self) -> &[[f32; 4]] {
        &self.bed
    }
}

// Each block ORs the possible owners of a four-by-four square of bed
// centres. A false bit excludes the whole block, including its dry margins.
// This is regenerated on a change of support, never on a camera move.
const TILE: usize = 4;
pub(in crate::map_gpu) struct Coverage {
    origin: [f32; 2],
    spacing: f32,
    size: [usize; 2],
    stride: usize,
    tiles: Vec<u16>,
}

impl Coverage {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "use the same rounded lattice as map_cell"
    )]
    fn new(map: &Map) -> Self {
        let (origin, step, size) = map.bed().lattice();
        let stride = size[0].div_ceil(TILE);
        Self {
            origin: origin.map(|x| x as f32),
            spacing: step as f32,
            size,
            stride,
            tiles: vec![0; stride * size[1].div_ceil(TILE)],
        }
    }
    fn refresh(&mut self, masks: &[u16]) {
        self.tiles.fill(0);
        for (z, row) in masks.chunks(self.size[0]).enumerate() {
            let first = (z / TILE) * self.stride;
            for (dest, span) in self.tiles[first..first + self.stride]
                .iter_mut()
                .zip(row.chunks(TILE))
            {
                *dest |= span.iter().fold(0, |bits, mask| bits | mask);
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "saturating tile indices clamped to the prepared lattice"
    )]
    pub(super) fn overlaps(&self, id: u32, lo: [f32; 2], hi: [f32; 2], sea: bool) -> bool {
        let mut min = [0; 2];
        let mut max = [0; 2];
        for i in 0..2 {
            // Interpolation reads either side of the projected point. Pad by
            // two centres for rounding, including river cell-origin correction.
            let low = (lo[i] - self.origin[i]) / self.spacing;
            let high = (hi[i] - self.origin[i]) / self.spacing;
            let last = (self.size[i] - 1) as f32;
            if !low.is_finite() || !high.is_finite() || low > high {
                return true;
            }
            if sea && (low < 2.0 || high > last - 2.0) {
                return true;
            }
            if low > last + 2.0 || high < -2.0 {
                return false;
            }
            min[i] = ((low - 2.0).floor() as usize).min(self.size[i] - 1) / TILE;
            max[i] = ((high + 2.0).ceil() as usize).min(self.size[i] - 1) / TILE;
        }
        let bit = 1_u16 << id;
        (min[1]..=max[1]).any(|z| {
            let first = z * self.stride;
            self.tiles[first + min[0]..=first + max[0]]
                .iter()
                .any(|bits| bits & bit != 0)
        })
    }
}
