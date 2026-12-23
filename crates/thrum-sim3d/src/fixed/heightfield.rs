use std::ops::Range;

use thrum_core::profile::{Number, StateDecode, StateEncode};

use crate::{
    QueryError, Shape, Vector3, n,
    shape::{validate_affine_coordinate, validate_point},
    tree::Bounds,
};

use super::source::{
    SourceError, WORD, check_size, read_vector, reader, write_vector, write_version, write_word,
};

/// A regular grid in the x and z directions. Heights are offsets from the origin's y.
#[derive(Debug, Clone)]
pub struct Heightfield {
    width: i32,
    depth: i32,
    cell_size: Number,
    origin: Vector3,
    heights: Vec<Number>,
    bounds: Bounds,
}

impl Heightfield {
    /// Validate a grid of at least two samples per axis, with x varying fastest.
    ///
    /// # Errors
    /// Reports an invalid dimension, sample count, spacing or grid corner.
    pub fn new(
        width: i32,
        depth: i32,
        cell_size: Number,
        origin: Vector3,
        heights: Vec<Number>,
    ) -> Result<Self, SourceError> {
        let samples = sample_count(width, depth)?;
        if usize::try_from(samples).ok() != Some(heights.len()) {
            return Err(SourceError::Layout);
        }
        validate_point(origin)?;
        if !cell_size.is_finite() {
            return Err(QueryError::NonFinite.into());
        }
        if cell_size <= Number::ZERO {
            return Err(SourceError::Layout);
        }
        let far_x = origin.x + cell_size * n(width - 1);
        let far_z = origin.z + cell_size * n(depth - 1);
        for (start, last, far) in [(origin.x, width - 1, far_x), (origin.z, depth - 1, far_z)] {
            // Both words of the integer sample index are representable even
            // when conversion of the whole index would round.
            let high = n(last >> 16) * n(1 << 16);
            let low = n(last & 0xffff);
            validate_affine_coordinate(start, [(cell_size, high), (cell_size, low)], far)?;
        }
        let mut low = heights[0];
        let mut high = low;
        for &height in &heights {
            if !height.is_finite() {
                return Err(QueryError::NonFinite.into());
            }
            low = low.min(height);
            high = high.max(height);
        }
        let near_y = origin.y + low;
        let far_y = origin.y + high;
        validate_affine_coordinate(origin.y, [(low, Number::ONE)], near_y)?;
        validate_affine_coordinate(origin.y, [(high, Number::ONE)], far_y)?;
        let near = Vector3::new(origin.x, near_y, origin.z);
        let far = Vector3::new(far_x, far_y, far_z);
        Ok(Self {
            width,
            depth,
            cell_size,
            origin,
            heights,
            bounds: Bounds::point(near).union(Bounds::point(far)),
        })
    }

    /// Encode version 1 as little-endian words. The header is version (u32),
    /// width and depth (i32), scalar cell size and origin x, y, z (binary32).
    /// Then come the binary32 heights, with x varying fastest.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        write_version(&mut bytes);
        bytes.extend_from_slice(&self.width.to_le_bytes());
        bytes.extend_from_slice(&self.depth.to_le_bytes());
        write_word(&mut bytes, self.cell_size.to_bits());
        write_vector(&mut bytes, self.origin);
        for height in &self.heights {
            write_word(&mut bytes, height.to_bits());
        }
        bytes
    }

    /// Decode and validate the complete grid source packet.
    ///
    /// # Errors
    /// Reports an unsupported version, malformed payload or invalid geometry.
    pub fn decode(bytes: &[u8]) -> Result<Self, SourceError> {
        let mut reader = reader(bytes)?;
        let width = i32::decode(&mut reader)?;
        let depth = i32::decode(&mut reader)?;
        let samples = sample_count(width, depth)?;
        let cell_size = Number::decode(&mut reader)?;
        let origin = read_vector(&mut reader)?;
        let payload = check_size(bytes, 7 * WORD, samples * 4)?;
        reader.charge_allocation(payload)?;
        let samples = payload / WORD;
        let mut heights = Vec::with_capacity(samples);
        for _ in 0..samples {
            heights.push(Number::decode(&mut reader)?);
        }
        Self::new(width, depth, cell_size, origin, heights)
    }

    /// Export world-space triangles in query ID order. Cells run along x first
    /// and then along z. Each cell emits (00, 01, 11) then (00, 11, 10), with
    /// digits denoting local (x, z) corners.
    pub fn triangles(&self) -> impl Iterator<Item = [Vector3; 3]> + '_ {
        (0..self.depth - 1)
            .flat_map(move |z| (0..self.width - 1).flat_map(move |x| self.cell(x, z)))
    }

    pub(super) fn bounds(&self) -> Bounds {
        self.bounds
    }

    pub(super) fn visit(&self, bounds: Bounds, mut visit: impl FnMut(usize, Shape)) {
        let query = bounds.padded();
        let x_cells = self.cells(self.width, self.origin.x, query.min.x, query.max.x);
        let z_cells = self.cells(self.depth, self.origin.z, query.min.z, query.max.z);
        for z in z_cells {
            for x in x_cells.clone() {
                let first = 2 * (index(z) * index(self.width - 1) + index(x));
                for (offset, corners) in self.cell(x, z).into_iter().enumerate() {
                    // The cells were chosen by x and z, so the height is still to be asked.
                    let heights = corners.map(|corner| corner.y);
                    if heights.iter().any(|&height| height >= query.min.y)
                        && heights.iter().any(|&height| height <= query.max.y)
                    {
                        visit(first + offset, Shape::Triangle { corners });
                    }
                }
            }
        }
    }

    /// Give each cell whose own bounds reach the query, with its first
    /// triangle's ID and corners (00, 01, 11, 10).
    pub(super) fn visit_cells(&self, query: Bounds, mut visit: impl FnMut(usize, [Vector3; 4])) {
        let padded = query.padded();
        let x_cells = self.cells(self.width, self.origin.x, padded.min.x, padded.max.x);
        let z_cells = self.cells(self.depth, self.origin.z, padded.min.z, padded.max.z);
        for z in z_cells {
            for x in x_cells.clone() {
                let corners = [
                    self.corner(x, z),
                    self.corner(x, z + 1),
                    self.corner(x + 1, z + 1),
                    self.corner(x + 1, z),
                ];
                let bounds = corners[1..]
                    .iter()
                    .fold(Bounds::point(corners[0]), |bounds, &corner| {
                        bounds.union(Bounds::point(corner))
                    });
                if bounds.reaches(query) {
                    visit(2 * (index(z) * index(self.width - 1) + index(x)), corners);
                }
            }
        }
    }

    fn cell(&self, x: i32, z: i32) -> [[Vector3; 3]; 2] {
        let a = self.corner(x, z);
        let b = self.corner(x, z + 1);
        let c = self.corner(x + 1, z + 1);
        let d = self.corner(x + 1, z);
        [[a, b, c], [a, c, d]]
    }

    fn corner(&self, x: i32, z: i32) -> Vector3 {
        let height = self.heights[index(z) * index(self.width) + index(x)];
        Vector3::new(
            self.coordinate(self.origin.x, x),
            self.origin.y + height,
            self.coordinate(self.origin.z, z),
        )
    }

    fn coordinate(&self, origin: Number, index: i32) -> Number {
        origin + self.cell_size * n(index)
    }

    fn cells(&self, samples: i32, origin: Number, min: Number, max: Number) -> Range<i32> {
        // Search the same rounded coordinates used for triangles. Strict and
        // inclusive bounds keep both cells sharing an edge in the candidate set.
        let count = samples - 1;
        first_cell(count, |cell| self.coordinate(origin, cell + 1) < min)
            ..first_cell(count, |cell| self.coordinate(origin, cell) <= max)
    }
}

fn sample_count(width: i32, depth: i32) -> Result<u64, SourceError> {
    if width < 2 || depth < 2 {
        return Err(SourceError::Layout);
    }
    let count = i64::from(width) * i64::from(depth);
    u64::try_from(count).map_err(|_| SourceError::Layout)
}

fn index(value: i32) -> usize {
    usize::try_from(value).unwrap_or_else(|_| unreachable!("nonnegative grid index"))
}

fn first_cell(count: i32, before: impl Fn(i32) -> bool) -> i32 {
    let mut start = 0;
    let mut end = count;
    while start < end {
        let mid = start + (end - start) / 2;
        if before(mid) {
            start = mid + 1;
        } else {
            end = mid;
        }
    }
    start
}
