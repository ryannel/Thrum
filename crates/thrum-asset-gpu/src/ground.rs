//! The drawn ground: the terrain faces a view selected, readable without a device.
//!
//! The cooked draw picks one placement for each selectable surface ([`crate::MeshLod`]) on every
//! recorded frame: a level by projected error and, at that level, a stitch for neighbours drawn
//! finer. [`GroundSelection`] is that choice, immutable and keyed per page, and the draw sets its
//! visible meshes from it. A client that must meet the ground the viewer sees, such as a twig on a
//! bank, pins the same selection against the [`GroundPages`] it holds and reads it with a
//! [`GroundReader`]: the covering face and interpolated point at an x/z position, or every face
//! a projected footprint crosses. Fine collision and gameplay ground stay with their owners; this
//! reader never falls back to them.
//!
//! A client replays the drawn ground in three steps: take the accepted selection from
//! [`crate::CookedStats::ground_selection`] (or make one with [`GroundSelection::from_levels`]),
//! admit the pages it names with [`GroundPages::admit`], and [`GroundReader::pin`] the two. The
//! reader answers [`Located::Missing`] and lists [`Footprint::pages`] with the required and
//! resident generation whenever a page is absent or at another generation, so a caller can defer
//! or count what it cannot place. The package's `tests/ground.rs` is a complete worked example on
//! a cooked four-tile fold.

mod pages;
mod reader;

use std::sync::Arc;

use thrum_render::contribution::ContributionFrame;

use crate::MeshLod;

pub use pages::{AdmitOutcome, GroundError, GroundPages, PageVariant, ResidentPage};
pub use reader::{
    FaceHit, FaceKey, Footprint, GroundHit, GroundReader, Located, MissingPage, PageGeneration,
    Visits,
};

/// The sides of a page, as indices into [`GroundLayout::neighbours`] and [`Stitch::edges`].
pub mod side {
    /// The side facing −x.
    pub const WEST: usize = 0;
    /// The side facing +x.
    pub const EAST: usize = 1;
    /// The side facing −z.
    pub const SOUTH: usize = 2;
    /// The side facing +z.
    pub const NORTH: usize = 3;
}

/// A placement that replaces a level's plain placement where neighbours are drawn finer.
///
/// At level `level`, the wanted edge level on each side is the finer of this page's level and the
/// neighbour's; a side with no neighbour keeps the page's level. The stitch whose `edges` equal
/// the wanted edges is drawn; with none, the plain level placement is drawn, which must then
/// already match every neighbour (as full fine edges do).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stitch {
    /// The level this stitch belongs to, zero the finest.
    pub level: usize,
    /// The level of the shared edge samples on each side, indexed by [`side`].
    pub edges: [usize; 4],
    /// Index of the stitched placement in [`crate::CookedConfig::meshes`].
    pub placement: usize,
}

/// The ground page of one entry of [`crate::CookedConfig::mesh_lods`]: its stable identity, the
/// surfaces sharing its edges and its stitches. [`crate::CookedConfig::ground_layout`] holds one
/// per surface, or none, in which case each surface is page `index` with no neighbours or stitches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroundLayout {
    /// Stable page identity, unique among the configured surfaces.
    pub page: u32,
    /// The surfaces sharing each side's edge, by index into [`crate::CookedConfig::mesh_lods`],
    /// in [`side`] order.
    pub neighbours: [Option<usize>; 4],
    /// Placements drawn instead of a level's plain placement where a neighbour is drawn finer.
    pub stitches: Vec<Stitch>,
}

/// The identity of one selected page's drawn surface. Two equal keys draw identical faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PageKey {
    /// Stable page identity, [`GroundLayout::page`].
    pub page: u32,
    /// Generation of the page's geometry the selection requires.
    pub generation: u64,
    /// The selected level, zero the finest.
    pub level: u16,
    /// Zero for the plain level placement, otherwise one plus the index into [`GroundLayout::stitches`].
    pub stitch: u16,
    /// Identity of any vertex displacement applied in this submission; zero for none.
    pub displacement: u64,
}

/// One page of a [`GroundSelection`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectedPage {
    /// What the view draws for this page.
    pub key: PageKey,
    /// Index of the drawn placement in [`crate::CookedConfig::meshes`].
    pub placement: usize,
    /// Whether the view's frustum admits the page. Hidden pages are still selected, so ground
    /// out of view keeps the faces a later view will draw.
    pub visible: bool,
    /// The page's x/z extent from its surface bounds: min x, min z, max x, max z.
    pub bounds: [f32; 4],
}

/// The faces one view selected on one recorded frame: an immutable value a client can keep, send
/// to another thread and read without a device.
#[derive(Clone, Debug, PartialEq)]
pub struct GroundSelection {
    publication: u64,
    pages: Vec<SelectedPage>,
}

impl GroundSelection {
    /// The publication the selection was made from.
    pub fn publication(&self) -> u64 {
        self.publication
    }

    /// Every selectable page, in the order of the configured surfaces.
    pub fn pages(&self) -> &[SelectedPage] {
        &self.pages
    }

    /// The selected page with this identity.
    pub fn page(&self, page: u32) -> Option<&SelectedPage> {
        self.pages.iter().find(|selected| selected.key.page == page)
    }

    /// Placements the cooked draw submits for this selection: one per visible page.
    pub fn drawn_placements(&self) -> impl Iterator<Item = usize> + '_ {
        self.pages
            .iter()
            .filter(|page| page.visible)
            .map(|page| page.placement)
    }

    /// Keys of pages whose drawn surface differs from `previous`, including a neighbour that was
    /// restitched without changing its level, a page `previous` lacked and a changed generation.
    pub fn changed<'a>(&'a self, previous: &'a Self) -> impl Iterator<Item = PageKey> + 'a {
        self.pages
            .iter()
            .filter(|page| {
                previous
                    .page(page.key.page)
                    .is_none_or(|old| old.key != page.key)
            })
            .map(|page| page.key)
    }

    /// Bytes of the live selection metadata this view holds: one record per page.
    pub fn metadata_bytes(&self) -> u64 {
        (size_of::<Self>() + self.pages.capacity() * size_of::<SelectedPage>()) as u64
    }

    /// Select for an explicit level per surface, with the same stitch rule the draw uses. Each
    /// entry of `levels` is the surface's level and whether it is visible. This replays a
    /// recorded choice, or forces one in a test, without a frame or device.
    ///
    /// # Panics
    /// When `levels` or `generations` do not have one entry per surface, or a level is out of range.
    pub fn from_levels(
        lods: &[MeshLod],
        layout: &[GroundLayout],
        publication: u64,
        generations: &[u64],
        levels: &[(usize, bool)],
    ) -> Self {
        let mut pages = Vec::with_capacity(lods.len());
        resolve(lods, layout, generations, levels, &mut pages);
        Self { publication, pages }
    }
}

/// Selects pages for each recorded frame, reusing the previous [`GroundSelection`] when nothing
/// changed, so a held view allocates nothing.
#[derive(Debug, Default)]
pub struct GroundSelector {
    levels: Vec<(usize, bool)>,
    scratch: Vec<SelectedPage>,
    current: Option<Arc<GroundSelection>>,
}

impl GroundSelector {
    /// Select levels by projected error for `frame`, then stitches, for the given publication and
    /// per-surface page generations.
    ///
    /// # Panics
    /// When `generations` does not have one entry per surface.
    pub fn select(
        &mut self,
        lods: &[MeshLod],
        layout: &[GroundLayout],
        frame: &ContributionFrame,
        publication: u64,
        generations: &[u64],
    ) -> &Arc<GroundSelection> {
        self.levels.clear();
        // The jitter-safe main view volume, shared with ungrouped rigid placements.
        let view = crate::lod::ViewVolume::new(frame);
        self.levels
            .extend(lods.iter().map(|lod| lod.select(frame, &view)));
        let mut levels = std::mem::take(&mut self.levels);
        self.resolve(lods, layout, publication, generations, &levels);
        std::mem::swap(&mut self.levels, &mut levels);
        self.current.as_ref().expect("resolved a selection")
    }

    /// Apply explicit levels with the draw's stitch rule, as [`GroundSelection::from_levels`].
    ///
    /// # Panics
    /// As [`GroundSelection::from_levels`].
    pub fn select_levels(
        &mut self,
        lods: &[MeshLod],
        layout: &[GroundLayout],
        publication: u64,
        generations: &[u64],
        levels: &[(usize, bool)],
    ) -> &Arc<GroundSelection> {
        self.resolve(lods, layout, publication, generations, levels);
        self.current.as_ref().expect("resolved a selection")
    }

    /// The most recent selection, if any.
    pub fn current(&self) -> Option<&Arc<GroundSelection>> {
        self.current.as_ref()
    }

    fn resolve(
        &mut self,
        lods: &[MeshLod],
        layout: &[GroundLayout],
        publication: u64,
        generations: &[u64],
        levels: &[(usize, bool)],
    ) {
        resolve(lods, layout, generations, levels, &mut self.scratch);
        let same = self.current.as_ref().is_some_and(|current| {
            current.publication == publication && current.pages == self.scratch
        });
        if !same {
            self.current = Some(Arc::new(GroundSelection {
                publication,
                pages: self.scratch.clone(),
            }));
        }
    }
}

/// The layout of surface `index`: its configured entry or the default page `index`.
fn page_layout(layout: &[GroundLayout], index: usize) -> (u32, [Option<usize>; 4], &[Stitch]) {
    layout.get(index).map_or_else(
        || (u32::try_from(index).unwrap_or(u32::MAX), [None; 4], &[][..]),
        |page| (page.page, page.neighbours, &page.stitches[..]),
    )
}

fn resolve(
    lods: &[MeshLod],
    layout: &[GroundLayout],
    generations: &[u64],
    levels: &[(usize, bool)],
    out: &mut Vec<SelectedPage>,
) {
    assert_eq!(levels.len(), lods.len(), "one level per surface");
    assert_eq!(generations.len(), lods.len(), "one generation per surface");
    out.clear();
    for (index, ((lod, &(level, visible)), &generation)) in
        lods.iter().zip(levels).zip(generations).enumerate()
    {
        let (page, neighbours, stitches) = page_layout(layout, index);
        let wanted: [usize; 4] = std::array::from_fn(|side| {
            neighbours[side]
                .and_then(|neighbour| levels.get(neighbour))
                .map_or(level, |&(other, _)| level.min(other))
        });
        let stitch = stitches
            .iter()
            .position(|stitch| stitch.level == level && stitch.edges == wanted);
        let placement = stitch.map_or(lod.levels[level].0, |index| stitches[index].placement);
        out.push(SelectedPage {
            key: PageKey {
                page,
                generation,
                level: u16::try_from(level).unwrap_or(u16::MAX),
                stitch: stitch.map_or(0, |index| u16::try_from(index + 1).unwrap_or(u16::MAX)),
                displacement: 0,
            },
            placement,
            visible,
            bounds: [lod.min[0], lod.min[2], lod.max[0], lod.max[2]],
        });
    }
}

/// The selections of one view across submissions: a recorded selection is accepted only when its
/// frame is submitted, and a discarded frame leaves the accepted selection where it was.
#[derive(Debug, Default)]
pub struct GroundHistory {
    accepted: Option<Arc<GroundSelection>>,
    recorded: Option<Arc<GroundSelection>>,
}

impl GroundHistory {
    /// The selection a frame now being recorded draws.
    pub fn record(&mut self, selection: Arc<GroundSelection>) {
        self.recorded = Some(selection);
    }

    /// The recorded frame was submitted: its selection becomes the accepted one.
    pub fn submitted(&mut self) {
        if let Some(recorded) = self.recorded.take() {
            self.accepted = Some(recorded);
        }
    }

    /// The recorded frame was discarded; the accepted selection is unchanged.
    pub fn discarded(&mut self) {
        self.recorded = None;
    }

    /// The selection of the last submitted frame.
    pub fn accepted(&self) -> Option<&Arc<GroundSelection>> {
        self.accepted.as_ref()
    }

    /// The selection recorded and not yet submitted or discarded.
    pub fn recorded(&self) -> Option<&Arc<GroundSelection>> {
        self.recorded.as_ref()
    }

    /// Whether the page drew the same surface on the accepted submission as in `selection`, so
    /// its rigid motion history may continue.
    pub fn continues(&self, key: &PageKey) -> bool {
        self.accepted
            .as_ref()
            .and_then(|accepted| accepted.page(key.page))
            .is_some_and(|accepted| accepted.key == *key)
    }
}

/// Whether the configured stitches and neighbours are usable: neighbours name other surfaces,
/// page identities are unique, and each stitch has an in-range level and edges no coarser than
/// its level.
pub(crate) fn valid_layout(lods: &[MeshLod], layout: &[GroundLayout]) -> bool {
    if !layout.is_empty() && layout.len() != lods.len() {
        return false;
    }
    let mut pages: Vec<u32> = (0..lods.len()).map(|i| page_layout(layout, i).0).collect();
    pages.sort_unstable();
    let unique = pages.windows(2).all(|pair| pair[0] != pair[1]);
    unique
        && lods.iter().enumerate().all(|(index, lod)| {
            let (_, neighbours, stitches) = page_layout(layout, index);
            neighbours
                .iter()
                .flatten()
                .all(|&other| other != index && other < lods.len())
                && stitches.iter().all(|stitch| {
                    stitch.level < lod.levels.len()
                        && stitch.edges.iter().all(|&edge| edge <= stitch.level)
                })
        })
}

#[cfg(test)]
mod tests;
