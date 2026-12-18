//! Resident ground pages: decoded draw positions and a cell index over the draw's own faces.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use thrum_asset::MeshProduct;

/// Why a page was not admitted. The resident pages are unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroundError {
    /// A variant's index list is not whole triangles or names a missing vertex.
    Indices {
        /// The page being admitted.
        page: u32,
    },
    /// A transformed position or the model matrix is not finite.
    NonFinite {
        /// The page being admitted.
        page: u32,
    },
    /// Two variants of one admission share a level and stitch.
    DuplicateVariant {
        /// The page being admitted.
        page: u32,
        /// The repeated level.
        level: u16,
        /// The repeated stitch.
        stitch: u16,
    },
    /// The admission has no variants.
    Empty {
        /// The page being admitted.
        page: u32,
    },
}

impl fmt::Display for GroundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Indices { page } => write!(f, "ground page {page} has invalid triangle indices"),
            Self::NonFinite { page } => {
                write!(
                    f,
                    "ground page {page} has a non-finite position or transform"
                )
            }
            Self::DuplicateVariant {
                page,
                level,
                stitch,
            } => write!(
                f,
                "ground page {page} repeats level {level} stitch {stitch}"
            ),
            Self::Empty { page } => write!(f, "ground page {page} has no variants"),
        }
    }
}

impl std::error::Error for GroundError {}

/// One drawable variant of a page: the cooked mesh of one level and stitch, and the placement
/// transform the draw applies to it.
#[derive(Clone, Debug)]
pub struct PageVariant {
    /// The level, zero the finest.
    pub level: u16,
    /// Zero for the plain level placement, otherwise one plus the stitch index.
    pub stitch: u16,
    /// The cooked mesh product the draw binds for this variant. Its indices are shared, not copied.
    pub mesh: Arc<MeshProduct>,
    /// Column-major object-to-world transform of the placement, in metres.
    pub model: [[f32; 4]; 4],
}

/// Whether [`GroundPages::admit`] indexed new geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdmitOutcome {
    /// The page was not resident; it took this slot.
    Inserted {
        /// The slot the page occupies.
        slot: usize,
    },
    /// The same page and generation was already resident and was kept unchanged.
    Reused {
        /// The slot the page occupies.
        slot: usize,
    },
    /// An older or newer generation was resident; the new one replaced it in the same slot.
    Replaced {
        /// The slot the page occupies.
        slot: usize,
        /// The generation that was replaced.
        previous: u64,
    },
}

/// The index of one variant: world positions and the faces incident to each occupied cell.
#[derive(Debug)]
pub(crate) struct VariantIndex {
    pub(crate) level: u16,
    pub(crate) stitch: u16,
    pub(crate) mesh: Arc<MeshProduct>,
    pub(crate) positions: Vec<[f32; 3]>,
    /// Inclusive x/z bounds of the faces: min x, min z, max x, max z.
    pub(crate) bounds: [f32; 4],
    pub(crate) cells: [u32; 2],
    pub(crate) cell_size: [f32; 2],
    /// Start of each cell's faces in `faces`, with one extra end entry.
    pub(crate) offsets: Vec<u32>,
    pub(crate) faces: Vec<u32>,
}

impl VariantIndex {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "cell counts come from a positive square root of a cooked face count, and face \
                  indices fit u32 because cooked index lists are u32"
    )]
    fn new(page: u32, variant: PageVariant) -> Result<Self, GroundError> {
        let model = glam::Mat4::from_cols_array_2d(&variant.model);
        if !model.is_finite() {
            return Err(GroundError::NonFinite { page });
        }
        let positions: Vec<[f32; 3]> = variant
            .mesh
            .positions()
            .iter()
            .map(|&point| {
                model
                    .transform_point3(glam::Vec3::from_array(point))
                    .to_array()
            })
            .collect();
        if positions.iter().flatten().any(|value| !value.is_finite()) {
            return Err(GroundError::NonFinite { page });
        }
        let indices = variant.mesh.indices();
        if !indices.len().is_multiple_of(3)
            || indices.iter().any(|&i| i as usize >= positions.len())
        {
            return Err(GroundError::Indices { page });
        }
        let triangles = indices.len() / 3;
        let mut bounds = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for &index in indices {
            let [x, _, z] = positions[index as usize];
            bounds = [
                bounds[0].min(x),
                bounds[1].min(z),
                bounds[2].max(x),
                bounds[3].max(z),
            ];
        }
        if triangles == 0 {
            bounds = [0.0; 4];
        }
        // About two faces per cell, as the draw's own regular grid has.
        let extent = [
            (bounds[2] - bounds[0]).max(0.0),
            (bounds[3] - bounds[1]).max(0.0),
        ];
        let side = ((triangles as f32 / 2.0).sqrt().ceil() as u32).max(1);
        let cells = [side, side];
        let cell_size = [
            (extent[0] / side as f32).max(f32::MIN_POSITIVE),
            (extent[1] / side as f32).max(f32::MIN_POSITIVE),
        ];
        let mut index = Self {
            level: variant.level,
            stitch: variant.stitch,
            mesh: variant.mesh,
            positions,
            bounds,
            cells,
            cell_size,
            offsets: Vec::new(),
            faces: Vec::new(),
        };
        let cell_count = (cells[0] * cells[1]) as usize;
        let mut counts = vec![0_u32; cell_count + 1];
        for face in 0..triangles {
            let range = index.cell_range(index.face_bounds(face));
            for cz in range[1]..=range[3] {
                for cx in range[0]..=range[2] {
                    counts[(cz * cells[0] + cx) as usize] += 1;
                }
            }
        }
        let mut total = 0;
        for count in &mut counts {
            let here = *count;
            *count = total;
            total += here;
        }
        let mut faces = vec![0_u32; total as usize];
        let mut cursor = counts.clone();
        for face in 0..triangles {
            let range = index.cell_range(index.face_bounds(face));
            for cz in range[1]..=range[3] {
                for cx in range[0]..=range[2] {
                    let cell = (cz * cells[0] + cx) as usize;
                    faces[cursor[cell] as usize] = face as u32;
                    cursor[cell] += 1;
                }
            }
        }
        index.offsets = counts;
        index.faces = faces;
        Ok(index)
    }

    pub(crate) fn corners(&self, face: usize) -> [[f32; 3]; 3] {
        let indices = &self.mesh.indices()[face * 3..face * 3 + 3];
        std::array::from_fn(|corner| self.positions[indices[corner] as usize])
    }

    pub(crate) fn face_bounds(&self, face: usize) -> [f32; 4] {
        let corners = self.corners(face);
        let mut bounds = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for [x, _, z] in corners {
            bounds = [
                bounds[0].min(x),
                bounds[1].min(z),
                bounds[2].max(x),
                bounds[3].max(z),
            ];
        }
        bounds
    }

    /// The inclusive cell range covering x/z bounds, clamped to the grid.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the offset is floored, clamped non-negative and then clamped to the grid"
    )]
    pub(crate) fn cell_range(&self, bounds: [f32; 4]) -> [u32; 4] {
        let cell = |value: f32, axis: usize| {
            let offset = (value - self.bounds[axis]) / self.cell_size[axis];
            (offset.floor().max(0.0) as u32).min(self.cells[axis] - 1)
        };
        [
            cell(bounds[0], 0),
            cell(bounds[1], 1),
            cell(bounds[2], 0),
            cell(bounds[3], 1),
        ]
    }

    pub(crate) fn cell_faces(&self, cx: u32, cz: u32) -> &[u32] {
        let cell = (cz * self.cells[0] + cx) as usize;
        &self.faces[self.offsets[cell] as usize..self.offsets[cell + 1] as usize]
    }

    pub(crate) fn triangles(&self) -> usize {
        self.mesh.indices().len() / 3
    }

    /// Bytes this index adds beside the shared mesh product: world positions and the cell lists.
    pub(crate) fn bytes(&self) -> u64 {
        (self.positions.capacity() * size_of::<[f32; 3]>()
            + (self.offsets.capacity() + self.faces.capacity()) * size_of::<u32>()
            + size_of::<Self>()) as u64
    }
}

/// One resident page: every variant the draw may select, indexed at admission.
#[derive(Debug)]
pub struct ResidentPage {
    page: u32,
    generation: u64,
    pub(crate) variants: Vec<VariantIndex>,
}

impl ResidentPage {
    /// The page identity.
    pub fn page(&self) -> u32 {
        self.page
    }

    /// The generation of the page's geometry.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Index bytes charged to each resident level, as (level, bytes), finest first.
    pub fn index_bytes_by_level(&self) -> Vec<(u16, u64)> {
        let mut levels: BTreeMap<u16, u64> = BTreeMap::new();
        for variant in &self.variants {
            *levels.entry(variant.level).or_default() += variant.bytes();
        }
        levels.into_iter().collect()
    }

    /// Faces indexed across every variant.
    pub fn faces(&self) -> usize {
        self.variants.iter().map(VariantIndex::triangles).sum()
    }
}

/// The ground pages a client holds, each in a stable slot that is reused after eviction.
#[derive(Debug, Default)]
pub struct GroundPages {
    slots: Vec<Option<Arc<ResidentPage>>>,
    free: Vec<usize>,
    by_page: BTreeMap<u32, usize>,
    indexed_faces: u64,
}

impl GroundPages {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Make a page generation resident, indexing each variant's faces by cell. The same page and
    /// generation is kept as it is. A new generation replaces the old in its slot; readers that
    /// pinned the old one keep it until they are dropped.
    ///
    /// # Errors
    /// Invalid geometry or repeated variants; the set is unchanged.
    pub fn admit(
        &mut self,
        page: u32,
        generation: u64,
        variants: impl IntoIterator<Item = PageVariant>,
    ) -> Result<AdmitOutcome, GroundError> {
        if let Some(&slot) = self.by_page.get(&page)
            && self.slots[slot]
                .as_ref()
                .is_some_and(|resident| resident.generation == generation)
        {
            return Ok(AdmitOutcome::Reused { slot });
        }
        let mut indexed: Vec<VariantIndex> = Vec::new();
        for variant in variants {
            if indexed
                .iter()
                .any(|other| other.level == variant.level && other.stitch == variant.stitch)
            {
                return Err(GroundError::DuplicateVariant {
                    page,
                    level: variant.level,
                    stitch: variant.stitch,
                });
            }
            indexed.push(VariantIndex::new(page, variant)?);
        }
        if indexed.is_empty() {
            return Err(GroundError::Empty { page });
        }
        let resident = Arc::new(ResidentPage {
            page,
            generation,
            variants: indexed,
        });
        self.indexed_faces += resident.faces() as u64;
        if let Some(&slot) = self.by_page.get(&page) {
            let previous = self.slots[slot]
                .replace(resident)
                .map_or(0, |old| old.generation);
            return Ok(AdmitOutcome::Replaced { slot, previous });
        }
        let slot = if let Some(slot) = self.free.pop() {
            self.slots[slot] = Some(resident);
            slot
        } else {
            self.slots.push(Some(resident));
            self.slots.len() - 1
        };
        self.by_page.insert(page, slot);
        Ok(AdmitOutcome::Inserted { slot })
    }

    /// Release a page; its slot is free for the next admission. Pinned readers keep it alive.
    pub fn evict(&mut self, page: u32) -> Option<usize> {
        let slot = self.by_page.remove(&page)?;
        self.slots[slot] = None;
        self.free.push(slot);
        Some(slot)
    }

    /// The resident page with this identity.
    pub fn get(&self, page: u32) -> Option<&Arc<ResidentPage>> {
        self.by_page
            .get(&page)
            .and_then(|&slot| self.slots[slot].as_ref())
    }

    /// The slot a resident page occupies.
    pub fn slot(&self, page: u32) -> Option<usize> {
        self.by_page.get(&page).copied()
    }

    /// Resident pages, in slot order.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<ResidentPage>> {
        self.slots.iter().flatten()
    }

    /// Index bytes of every resident page.
    pub fn index_bytes(&self) -> u64 {
        self.iter()
            .flat_map(|page| page.variants.iter())
            .map(VariantIndex::bytes)
            .sum()
    }

    /// Faces indexed by every admission so far, a measure of the work admissions did.
    pub fn indexed_faces(&self) -> u64 {
        self.indexed_faces
    }
}
