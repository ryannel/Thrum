//! Meshes that come and go with what a scene shows.
//!
//! The room for them is one part of the arena, of a size set before the scene is prepared. Whoever shelves a mesh
//! learns at once whether it fits, and every arena prepared for the same reader can hold what the last one did.

use super::{MeshRowError, MeshRowGeometry, MeshRows, live::Replacement, space::Space};
use crate::synthetic::mesh_arena::{MeshArena, MeshId};

/// The places and the room of a reader's shelf, and what stands there.
#[derive(Debug)]
pub(super) struct Shelf {
    places: Vec<Option<Shelved>>,
    /// Vertices and indices, from the shelf's own first of each.
    taken: [Space; 2],
    room: [u32; 2],
    /// Counts the meshes ever put here.
    put: u64,
}

#[derive(Debug)]
struct Shelved {
    /// Which one of all the meshes ever put here it is, from one.
    number: u64,
    geometry: MeshRowGeometry,
    at: [u32; 2],
}

impl Shelf {
    pub(super) fn places(&self) -> usize {
        self.places.len()
    }

    pub(super) fn room(&self) -> [u32; 2] {
        self.room
    }
}

impl MeshRows {
    /// Keep `places` for meshes that come and go while the scene runs, with
    /// room for this many vertices and indices in all of them together. The
    /// arena reserves that room beside the rest. Set before preparation, after
    /// [`Self::with_spare_meshes`].
    #[must_use]
    pub fn with_shelf(self, places: usize, vertices: u32, indices: u32) -> Self {
        if let Some(mut state) = self.state()
            && !state.prepared
        {
            state.shelf = Some(Shelf {
                places: std::iter::repeat_with(|| None).take(places).collect(),
                taken: Default::default(),
                room: [vertices, indices],
                put: 0,
            });
        }
        self
    }

    /// Put a mesh on the shelf, and return the index a row names it by. The
    /// next picture has all of it, however large it is. Unlike a mesh that is
    /// [added](Self::add), it makes room again when it is
    /// [taken off](Self::unshelve).
    ///
    /// ```
    /// use thrum_render::synthetic::{SyntheticMesh, SyntheticVertex};
    /// use thrum_render::synthetic::mesh_rows::{MeshRowError, MeshRowGeometry, MeshRows};
    ///
    /// let triangle = SyntheticMesh {
    ///     vertices: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
    ///         .map(|position| SyntheticVertex {
    ///             position,
    ///             normal: [0.0, 0.0, 1.0],
    ///             uv: [0.0; 2],
    ///             tangent: [1.0, 0.0, 0.0, 1.0],
    ///         })
    ///         .to_vec(),
    ///     indices: vec![0, 1, 2],
    /// };
    /// let meshes = MeshRows::new(vec![triangle.clone()]).with_shelf(8, 3, 3);
    /// let mesh = MeshRowGeometry::new(triangle, 1 << 20)?;
    /// let index = meshes.shelve(&mesh)?;
    /// assert_eq!(meshes.shelve(&mesh), Err(MeshRowError::Capacity));
    /// meshes.unshelve(index);
    /// assert_eq!(meshes.shelve(&mesh), Ok(index));
    /// # Ok::<(), MeshRowError>(())
    /// ```
    ///
    /// # Errors
    /// Refuses a mesh that no place or no room is left for, and changes nothing.
    pub fn shelve(&self, geometry: &MeshRowGeometry) -> Result<u32, MeshRowError> {
        let counts = geometry.counts()?;
        let mut state = self.state().ok_or(MeshRowError::Capacity)?;
        let first = state.before_shelf();
        let shelf = state.shelf.as_mut().ok_or(MeshRowError::Capacity)?;
        let place = shelf.places.iter().position(Option::is_none);
        let place = place.ok_or(MeshRowError::Capacity)?;
        let index = u32::try_from(first + place).map_err(|_| MeshRowError::Capacity)?;
        let vertex = shelf.taken[0].take(counts[0], shelf.room[0])?;
        let index_at = match shelf.taken[1].take(counts[1], shelf.room[1]) {
            Ok(at) => at,
            Err(error) => {
                shelf.taken[0].release(vertex, counts[0]);
                return Err(error);
            }
        };
        shelf.put += 1;
        shelf.places[place] = Some(Shelved {
            number: shelf.put,
            geometry: geometry.clone(),
            at: [vertex, index_at],
        });
        Ok(index)
    }

    /// Take a mesh off the shelf. No row of the next picture may name it, as
    /// another may stand there by then.
    pub fn unshelve(&self, index: u32) {
        let Some(mut state) = self.state() else {
            return;
        };
        let first = state.before_shelf();
        let place = (index as usize).checked_sub(first);
        if let Some((shelf, place)) = state.shelf.as_mut().zip(place)
            && let Some(gone) = shelf.places.get_mut(place).and_then(Option::take)
            && let Ok(counts) = gone.geometry.counts()
        {
            for ((taken, at), count) in shelf.taken.iter_mut().zip(gone.at).zip(counts) {
                taken.release(at, count);
            }
        }
    }
}

/// What one arena has of the shelf.
pub(super) struct LiveShelf {
    /// The shelf's first vertex and index in the arena.
    base: [u32; 2],
    room: [u32; 2],
    /// The number of the mesh that each place was last submitted with.
    shown: Vec<u64>,
    /// All that was put by the last submitted picture, and by this recording.
    followed: [u64; 2],
    /// What this recording wrote, with each one's place and number.
    written: Vec<(usize, u64, Replacement)>,
}

impl LiveShelf {
    /// The shelf behind the arena's own content.
    pub(super) fn new(updates: &MeshRows, base: [u32; 2]) -> Option<Self> {
        let state = updates.state()?;
        let shelf = state.shelf.as_ref()?;
        Some(Self {
            base,
            room: shelf.room,
            shown: vec![0; shelf.places.len()],
            followed: [0; 2],
            written: Vec::new(),
        })
    }

    /// The first vertex and index behind it.
    pub(super) fn end(&self) -> [u32; 2] {
        [0, 1].map(|side| self.base[side] + self.room[side])
    }

    pub(super) fn written(&self) -> impl Iterator<Item = &Replacement> {
        self.written.iter().map(|(_, _, row)| row)
    }

    /// Write whatever was put here since the last submitted picture. One that
    /// was recorded and not submitted is written again.
    pub(super) fn record(
        &mut self,
        updates: &MeshRows,
        arena: &mut MeshArena,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(), MeshRowError> {
        self.written.clear();
        let state = updates.state().ok_or(MeshRowError::UnknownMesh)?;
        let first = state.before_shelf();
        let Some(shelf) = &state.shelf else {
            return Ok(());
        };
        self.followed[1] = shelf.put;
        if self.followed[0] == shelf.put {
            return Ok(());
        }
        for (place, (stands, shown)) in shelf.places.iter().zip(&self.shown).enumerate() {
            let Some(stands) = stands.as_ref().filter(|stands| stands.number != *shown) else {
                continue;
            };
            let at = [0, 1].map(|side| self.base[side] + stands.at[side]);
            let id = MeshId::selected(first + place)?;
            let mut row = Replacement::new(id, stands.geometry.clone(), at)?;
            row.show(arena, device, queue)?;
            self.written.push((place, stands.number, row));
        }
        Ok(())
    }

    pub(super) fn submitted(&mut self) {
        for (place, number, _) in self.written.drain(..) {
            self.shown[place] = number;
        }
        self.followed[0] = self.followed[1];
    }
}
