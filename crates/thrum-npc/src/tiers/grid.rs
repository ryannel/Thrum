//! Deterministic coarse spatial grid for Dormant characters.
//!
//! Queries return Dormant characters within a radius in ascending [`Entity`] order while examining
//! only the characters stored in the grid cells touched by the query radius.

use thrum_core::profile::{Number, StateEncode};
use thrum_sim3d::Vector3;

use crate::Entity;

/// Coarse spatial grid indexing Dormant characters by cell for fast radius queries.
#[derive(Clone, Debug, Default)]
pub struct DormantGrid {
    cell_size: Number,
    entries: Vec<((i32, i32, i32), Entity, Vector3)>,
}

impl DormantGrid {
    /// Empty grid.
    pub fn new(cell_size: Number) -> Self {
        Self {
            cell_size,
            entries: Vec::new(),
        }
    }

    /// Rebuild the grid from an iterator of `(entity, position)` for all currently Dormant
    /// characters.
    pub fn rebuild(
        &mut self,
        cell_size: Number,
        dormant: impl IntoIterator<Item = (Entity, Vector3)>,
    ) {
        self.cell_size = cell_size;
        self.entries.clear();
        if cell_size <= Number::ZERO || !cell_size.is_finite() {
            return;
        }
        for (entity, pos) in dormant {
            if !super::itinerary::vec3_is_finite(pos) {
                continue;
            }
            let cell = self.cell_of(pos);
            self.entries.push((cell, entity, pos));
        }
        self.entries
            .sort_unstable_by_key(|&(cell, entity, _)| (cell, entity));
    }

    /// Number of Dormant characters currently indexed.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no Dormant characters are indexed.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Cell size in world units.
    pub const fn cell_size(&self) -> Number {
        self.cell_size
    }

    /// Find all Dormant characters within inclusive `radius` of `center`, writing their entities
    /// into `out` in ascending [`Entity`] order.
    ///
    /// Returns the number of Dormant characters examined across the grid cells touched by the
    /// radius.
    pub fn within_radius(&self, center: Vector3, radius: Number, out: &mut Vec<Entity>) -> u64 {
        out.clear();
        if self.entries.is_empty()
            || !super::itinerary::vec3_is_finite(center)
            || !radius.is_finite()
            || radius < Number::ZERO
            || self.cell_size <= Number::ZERO
        {
            return 0;
        }

        let min_c = self.cell_of(Vector3::new(
            center.x - radius,
            center.y - radius,
            center.z - radius,
        ));
        let max_c = self.cell_of(Vector3::new(
            center.x + radius,
            center.y + radius,
            center.z + radius,
        ));
        let radius_sq = radius * radius;
        let mut examined: u64 = 0;

        for cx in min_c.0..=max_c.0 {
            for cy in min_c.1..=max_c.1 {
                // Binary search the contiguous range for (cx, cy, min_c.2 ..= max_c.2).
                let start = self
                    .entries
                    .partition_point(|&(cell, _, _)| cell < (cx, cy, min_c.2));
                for &(cell, entity, pos) in &self.entries[start..] {
                    if cell.0 != cx || cell.1 != cy || cell.2 > max_c.2 {
                        break;
                    }
                    examined += 1;
                    let delta = pos - center;
                    if delta.dot(delta) <= radius_sq {
                        out.push(entity);
                    }
                }
            }
        }

        out.sort_unstable();
        out.dedup();
        examined
    }

    fn cell_of(&self, pos: Vector3) -> (i32, i32, i32) {
        (
            (pos.x / self.cell_size).floor().to_i32(),
            (pos.y / self.cell_size).floor().to_i32(),
            (pos.z / self.cell_size).floor().to_i32(),
        )
    }
}
