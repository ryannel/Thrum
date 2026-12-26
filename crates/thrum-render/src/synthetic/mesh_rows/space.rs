//! Which elements of an array are taken.

use super::MeshRowError;

#[derive(Debug, Default)]
pub(super) struct Space {
    pub(super) end: u32,
    free: Vec<std::ops::Range<u32>>,
}

impl Space {
    /// The first `end` elements are taken.
    pub(super) fn up_to(end: u32) -> Self {
        Self {
            end,
            free: Vec::new(),
        }
    }

    /// Room for `count` elements among the first `limit`, in the first gap that holds them.
    pub(super) fn take(&mut self, count: u32, limit: u32) -> Result<u32, MeshRowError> {
        if let Some(index) = self.free.iter().position(|r| r.end - r.start >= count) {
            let start = self.free[index].start;
            self.free[index].start += count;
            if self.free[index].is_empty() {
                self.free.remove(index);
            }
            return Ok(start);
        }
        // A free range at the end extends into the space no row has used yet.
        let tail = self.free.last().filter(|range| range.end == self.end);
        let start = tail.map_or(self.end, |range| range.start);
        let end = start
            .checked_add(count)
            .filter(|end| *end <= limit)
            .ok_or(MeshRowError::Capacity)?;
        if start < self.end {
            self.free.pop();
        }
        self.end = end;
        Ok(start)
    }

    pub(super) fn release(&mut self, start: u32, count: u32) {
        self.free.push(start..start + count);
        self.free.sort_unstable_by_key(|r| r.start);
        let mut merged: Vec<std::ops::Range<u32>> = Vec::new();
        for range in self.free.drain(..) {
            if let Some(last) = merged.last_mut()
                && last.end == range.start
            {
                last.end = range.end;
            } else {
                merged.push(range);
            }
        }
        self.free = merged;
    }
}
