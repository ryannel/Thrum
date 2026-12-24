//! The handle a game updates and the contribution reads.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use thrum_nav::{OverlayGeometry, OverlayLink, OverlayPolygon, OverlayTile};
use thrum_sim3d::Vector3;

use crate::{OverlayLayers, OverlayMark, OverlaySolid, OverlayStyle, batch, mark, solid};

/// One part's newest bytes and how many times it has changed.
#[derive(Clone, Default)]
pub(crate) struct Part {
    pub(crate) revision: u64,
    pub(crate) payload: Arc<batch::Payload>,
}

/// The parts in upload order.
pub(crate) const MESH: usize = 0;
pub(crate) const TILES: usize = 1;
pub(crate) const PATH: usize = 2;
pub(crate) const SOLIDS: usize = 3;
pub(crate) const MARKS: usize = 4;
/// How many parts there are.
pub(crate) const PARTS: usize = 5;

/// Where the GPU has got to, as the contribution last committed it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OverlayStats {
    /// The revision of the mesh, tiles, path, solids and marks the pass draws from the next frame on:
    /// the feed's revision once every copy of that part has been submitted.
    pub drawn: [u64; 5],
    /// Bytes copied to the GPU in submitted frames.
    pub uploaded_bytes: u64,
    /// Parts not drawn because they were larger than the device's largest buffer.
    pub refused: u64,
}

struct Shared {
    style: OverlayStyle,
    visible: bool,
    layers: OverlayLayers,
    polygons: Vec<OverlayPolygon>,
    portals: Vec<[Vector3; 2]>,
    tiles: Vec<OverlayTile>,
    paths: Vec<Vec<Vector3>>,
    links: Vec<OverlayLink>,
    solids: Vec<OverlaySolid>,
    marks: Vec<OverlayMark>,
    parts: [Part; PARTS],
}

/// The overlay's input: a cheap clone the game keeps and updates each frame, from any thread.
///
/// Each setter compares the part it is given with the one it holds, and only a changed part is
/// rebuilt (on the caller's thread) and uploaded. A setter returns whether the part changed.
#[derive(Clone)]
pub struct OverlayFeed {
    shared: Arc<Mutex<Shared>>,
    // Apart from the geometry, so the render thread never waits on a rebuild to record progress.
    stats: Arc<Mutex<OverlayStats>>,
}

/// What the contribution reads at the start of a frame.
pub(crate) struct Snapshot {
    pub(crate) visible: bool,
    pub(crate) layers: OverlayLayers,
    pub(crate) parts: [Part; PARTS],
}

impl OverlayFeed {
    pub(crate) fn new(style: &OverlayStyle) -> Self {
        let style = *style;
        let empty = |payload: batch::Payload| Part {
            revision: 0,
            payload: Arc::new(payload),
        };
        let shared = Arc::new(Mutex::new(Shared {
            style,
            visible: true,
            layers: OverlayLayers::default(),
            polygons: Vec::new(),
            portals: Vec::new(),
            tiles: Vec::new(),
            paths: Vec::new(),
            links: Vec::new(),
            solids: Vec::new(),
            marks: Vec::new(),
            parts: [
                empty(batch::mesh(&[], &[], &[], &style)),
                empty(batch::tiles(&[])),
                empty(batch::paths(&[], &[], &style)),
                empty(solid::solids(&[])),
                empty(mark::marks(&[])),
            ],
        }));
        Self {
            shared,
            stats: Arc::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Show the whole geometry: its polygons and portals, its tiles and its path. Returns whether
    /// anything changed.
    pub fn set(&self, geometry: &OverlayGeometry) -> bool {
        let shown = {
            let mut shared = self.lock();
            Self::show(
                &mut shared,
                Some((&geometry.polygons, &geometry.portals)),
                Some(&geometry.tiles),
            )
        };
        let path = self.show_paths(Some(&[geometry.path.as_slice()]), Some(&geometry.links));
        shown || path
    }

    /// Show these polygons and portals. Returns whether they differ from the ones shown.
    pub fn set_mesh(&self, polygons: &[OverlayPolygon], portals: &[[Vector3; 2]]) -> bool {
        Self::show(&mut self.lock(), Some((polygons, portals)), None)
    }

    /// Show these tiles. Returns whether they differ from the ones shown.
    pub fn set_tiles(&self, tiles: &[OverlayTile]) -> bool {
        Self::show(&mut self.lock(), None, Some(tiles))
    }

    /// Replace the mesh, the tiles or both, rebuilding each part at most once. The mesh draws its tile
    /// edges along the tile grid's lines, so it is rebuilt when those lines move too.
    fn show(
        shared: &mut Shared,
        mesh: Option<(&[OverlayPolygon], &[[Vector3; 2]])>,
        tiles: Option<&[OverlayTile]>,
    ) -> bool {
        let new_tiles = tiles.filter(|tiles| shared.tiles != *tiles);
        let new_mesh = mesh.filter(|(polygons, portals)| {
            shared.polygons != *polygons || shared.portals != *portals
        });
        let regrid =
            new_tiles.is_some_and(|tiles| batch::grid_key(&shared.tiles) != batch::grid_key(tiles));
        if let Some(tiles) = new_tiles {
            shared.tiles = tiles.to_vec();
            Self::replace(&mut shared.parts[TILES], batch::tiles(tiles));
        }
        if let Some((polygons, portals)) = new_mesh {
            shared.polygons = polygons.to_vec();
            shared.portals = portals.to_vec();
        }
        if new_mesh.is_some() || regrid {
            let payload = batch::mesh(
                &shared.polygons,
                &shared.portals,
                &shared.tiles,
                &shared.style,
            );
            Self::replace(&mut shared.parts[MESH], payload);
        }
        new_tiles.is_some() || new_mesh.is_some()
    }

    /// Show a path through these corners, or none for an empty list. Returns whether it differs.
    pub fn set_path(&self, corners: &[Vector3]) -> bool {
        self.show_paths(Some(&[corners]), None)
    }

    /// Show several paths, each through its corners. Returns whether they differ.
    pub fn set_paths(&self, paths: &[Vec<Vector3>]) -> bool {
        let paths: Vec<&[Vector3]> = paths.iter().map(Vec::as_slice).collect();
        self.show_paths(Some(&paths), None)
    }

    /// Show these nav links, or none for an empty list. Returns whether they differ.
    pub fn set_links(&self, links: &[OverlayLink]) -> bool {
        self.show_paths(None, Some(links))
    }

    /// Replace the paths, the links or both, rebuilding the path part at most once.
    fn show_paths(&self, paths: Option<&[&[Vector3]]>, links: Option<&[OverlayLink]>) -> bool {
        let shared = &mut *self.lock();
        let paths = paths.map(|paths| {
            let paths = paths.iter().filter(|path| !path.is_empty());
            paths.map(|path| path.to_vec()).collect::<Vec<_>>()
        });
        let paths = paths.filter(|paths| shared.paths != *paths);
        let links = links.filter(|links| shared.links != *links);
        if paths.is_none() && links.is_none() {
            return false;
        }
        if let Some(paths) = paths {
            shared.paths = paths;
        }
        if let Some(links) = links {
            shared.links = links.to_vec();
        }
        let payload = batch::paths(&shared.paths, &shared.links, &shared.style);
        Self::replace(&mut shared.parts[PATH], payload);
        true
    }

    /// Show these solids, or none for an empty list. Returns whether they differ. They are their own
    /// part, so a capsule that moves every tick uploads only the solids.
    pub fn set_solids(&self, solids: &[OverlaySolid]) -> bool {
        let mut shared = self.lock();
        if shared.solids == solids {
            return false;
        }
        shared.solids = solids.to_vec();
        Self::replace(&mut shared.parts[SOLIDS], solid::solids(solids));
        true
    }

    /// Show these marks, or none for an empty list. Returns whether they differ.
    pub fn set_marks(&self, marks: &[OverlayMark]) -> bool {
        let mut shared = self.lock();
        if shared.marks == marks {
            return false;
        }
        shared.marks.clear();
        shared.marks.extend_from_slice(marks);
        Self::replace(&mut shared.parts[MARKS], mark::marks(marks));
        true
    }

    fn replace(part: &mut Part, payload: batch::Payload) {
        part.revision += 1;
        part.payload = Arc::new(payload);
    }

    /// Show nothing: no polygons, portals, tiles, path, solids or marks.
    pub fn clear(&self) {
        self.set(&OverlayGeometry::default());
        self.set_solids(&[]);
        self.set_marks(&[]);
    }

    /// Show or hide the whole overlay. A hidden overlay records no pass.
    pub fn set_visible(&self, visible: bool) {
        self.lock().visible = visible;
    }

    /// Whether the overlay is shown.
    #[must_use]
    pub fn visible(&self) -> bool {
        self.lock().visible
    }

    /// Choose the layers drawn.
    pub fn set_layers(&self, layers: OverlayLayers) {
        self.lock().layers = layers;
    }

    /// The layers drawn.
    #[must_use]
    pub fn layers(&self) -> OverlayLayers {
        self.lock().layers
    }

    /// The style the overlay was made with.
    #[must_use]
    pub fn style(&self) -> OverlayStyle {
        self.lock().style
    }

    /// The revisions of the mesh, tiles, path, solids and marks given so far: each starts at zero and
    /// rises by one each time a setter changes that part.
    #[must_use]
    pub fn revisions(&self) -> [u64; 5] {
        let shared = self.lock();
        std::array::from_fn(|part| shared.parts[part].revision)
    }

    /// What the GPU holds, as the contribution last committed it.
    #[must_use]
    pub fn stats(&self) -> OverlayStats {
        *self.stats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The parts to upload, without waiting: a frame never stalls on the game thread's rebuild.
    pub(crate) fn try_snapshot(&self) -> Option<Snapshot> {
        let shared = match self.shared.try_lock() {
            Ok(shared) => shared,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        Some(Snapshot {
            visible: shared.visible,
            layers: shared.layers,
            parts: shared.parts.clone(),
        })
    }

    pub(crate) fn record(&self, record: impl FnOnce(&mut OverlayStats)) {
        record(&mut self.stats.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

#[cfg(test)]
mod tests;
