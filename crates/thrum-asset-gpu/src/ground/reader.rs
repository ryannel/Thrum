//! Reading one pinned selection: the covering face at a point and the faces under a footprint.

use std::sync::Arc;

use super::pages::{GroundPages, ResidentPage, VariantIndex};
use super::{GroundSelection, PageKey};

/// Relative tolerance of the inclusive point-in-face test, so closed edges and shared vertices
/// count for every face that meets them.
const EDGE_TOLERANCE: f32 = 1e-5;

/// One face of a pinned selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FaceKey {
    /// The publication of the selection.
    pub publication: u64,
    /// The page and its drawn surface.
    pub page: PageKey,
    /// The face's position in the drawn index list, divided by three.
    pub face: u32,
}

/// The work one query did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Visits {
    /// Pages whose bounds the query tested.
    pub pages: u32,
    /// Cells the query read.
    pub cells: u32,
    /// Faces the query tested.
    pub faces: u32,
}

/// A selected page that is not resident at the generation the selection requires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingPage {
    /// The page identity.
    pub page: u32,
    /// The generation the selection requires.
    pub required: u64,
    /// The generation that is resident, if any. Never read in place of the required one.
    pub resident: Option<u64>,
}

/// The ground at one x/z position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundHit {
    /// The covering face.
    pub face: FaceKey,
    /// The point on that face at the queried x/z, in world metres.
    pub point: [f32; 3],
    /// The face's corners in world metres, in draw order.
    pub corners: [[f32; 3]; 3],
}

/// What [`GroundReader::locate`] found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Located {
    /// A drawn face covers the point.
    Hit(GroundHit),
    /// A page that may cover the point is not resident at its required generation.
    Missing(MissingPage),
    /// No selected page covers the point: it lies outside the drawn ground.
    Outside,
}

/// One face under a footprint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceHit {
    /// The face.
    pub face: FaceKey,
    /// Its corners in world metres, in draw order.
    pub corners: [[f32; 3]; 3],
}

/// The required and resident generation of a page a query touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageGeneration {
    /// The page identity.
    pub page: u32,
    /// The generation the selection requires.
    pub required: u64,
    /// The generation that is resident, if any.
    pub resident: Option<u64>,
}

/// Every face a projected footprint crosses. Reuse one across queries to avoid allocation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Footprint {
    /// Faces crossing the footprint, ordered by page identity then face.
    pub faces: Vec<FaceHit>,
    /// Every page the footprint overlaps, with its required and resident generations.
    pub pages: Vec<PageGeneration>,
    /// Part of the footprint lies beyond every selected page.
    pub outside: bool,
    /// The work the query did.
    pub visits: Visits,
}

impl Footprint {
    /// Whether every overlapped page was read at its required generation.
    pub fn complete(&self) -> bool {
        self.pages
            .iter()
            .all(|page| page.resident == Some(page.required))
    }

    /// Overlapped pages that were not read, with their generations.
    pub fn missing(&self) -> impl Iterator<Item = MissingPage> + '_ {
        self.pages
            .iter()
            .filter(|page| page.resident != Some(page.required))
            .map(|page| MissingPage {
                page: page.page,
                required: page.required,
                resident: page.resident,
            })
    }
}

#[derive(Debug)]
struct Pinned {
    key: PageKey,
    /// The page's x/z extent from the selection's layout, used even when it is missing.
    bounds: [f32; 4],
    resident: Option<u64>,
    page: Option<Arc<ResidentPage>>,
    variant: usize,
}

/// One selection pinned against resident pages. It holds every page it read, so a later
/// replacement or eviction cannot change its answers, and it never mixes generations.
#[derive(Debug)]
pub struct GroundReader {
    selection: Arc<GroundSelection>,
    pinned: Vec<Pinned>,
}

impl GroundReader {
    /// Pin `selection` against `pages`. A page resident at another generation, or without the
    /// selected variant, is pinned as missing and keeps the extent the selection gives it.
    pub fn pin(selection: Arc<GroundSelection>, pages: &GroundPages) -> Self {
        let mut pinned: Vec<Pinned> = selection
            .pages()
            .iter()
            .map(|selected| {
                let key = selected.key;
                let resident = pages.get(key.page);
                let generation = resident.map(|page| page.generation());
                let found = resident
                    .filter(|page| page.generation() == key.generation)
                    .and_then(|page| {
                        page.variants
                            .iter()
                            .position(|v| v.level == key.level && v.stitch == key.stitch)
                            .map(|variant| (Arc::clone(page), variant))
                    });
                match found {
                    Some((page, variant)) => Pinned {
                        key,
                        bounds: page.variants[variant].bounds,
                        resident: generation,
                        page: Some(page),
                        variant,
                    },
                    None => Pinned {
                        key,
                        bounds: selected.bounds,
                        resident: generation,
                        page: None,
                        variant: 0,
                    },
                }
            })
            .collect();
        // Stable tile order breaks shared-edge and vertex ties, whatever order the pages came in.
        pinned.sort_by_key(|pinned| pinned.key.page);
        Self { selection, pinned }
    }

    /// The pinned selection.
    pub fn selection(&self) -> &Arc<GroundSelection> {
        &self.selection
    }

    /// Whether every selected page was pinned at its required generation.
    pub fn complete(&self) -> bool {
        self.pinned.iter().all(|pinned| pinned.page.is_some())
    }

    /// Pages that were not pinned, with their required and resident generations.
    pub fn missing(&self) -> impl Iterator<Item = MissingPage> + '_ {
        self.pinned
            .iter()
            .filter(|pinned| pinned.page.is_none())
            .map(|pinned| MissingPage {
                page: pinned.key.page,
                required: pinned.key.generation,
                resident: pinned.resident,
            })
    }

    fn index(pinned: &Pinned) -> Option<&VariantIndex> {
        pinned
            .page
            .as_ref()
            .map(|page| &page.variants[pinned.variant])
    }

    /// The drawn face covering x/z and the point on it. Ties on shared edges and vertices go to
    /// the lowest page identity, then the lowest face. A page that might cover the point but is
    /// not resident at its required generation is reported rather than skipped.
    pub fn locate(&self, x: f32, z: f32, visits: &mut Visits) -> Located {
        for pinned in &self.pinned {
            visits.pages += 1;
            if !inside_bounds(pinned.bounds, x, z) {
                continue;
            }
            let Some(index) = Self::index(pinned) else {
                return Located::Missing(MissingPage {
                    page: pinned.key.page,
                    required: pinned.key.generation,
                    resident: pinned.resident,
                });
            };
            let [cx, cz, _, _] = index.cell_range([x, z, x, z]);
            visits.cells += 1;
            for &face in index.cell_faces(cx, cz) {
                visits.faces += 1;
                let corners = index.corners(face as usize);
                if let Some(y) = height_on(corners, x, z) {
                    return Located::Hit(GroundHit {
                        face: FaceKey {
                            publication: self.selection.publication(),
                            page: pinned.key,
                            face,
                        },
                        point: [x, y, z],
                        corners,
                    });
                }
            }
        }
        Located::Outside
    }

    /// Every drawn face a convex x/z footprint crosses, on both sides of any seam, into `out`.
    /// Pages the footprint overlaps but that are missing are listed with their generations and
    /// contribute no faces.
    pub fn footprint(&self, polygon: &[[f32; 2]], out: &mut Footprint) {
        out.faces.clear();
        out.pages.clear();
        out.outside = false;
        out.visits = Visits::default();
        if polygon.is_empty() {
            return;
        }
        let mut area = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for &[x, z] in polygon {
            area = [
                area[0].min(x),
                area[1].min(z),
                area[2].max(x),
                area[3].max(z),
            ];
        }
        out.outside = polygon.iter().any(|&[x, z]| {
            !self
                .pinned
                .iter()
                .any(|pinned| inside_bounds(pinned.bounds, x, z))
        });
        for pinned in &self.pinned {
            out.visits.pages += 1;
            if !overlaps(pinned.bounds, area) {
                continue;
            }
            out.pages.push(PageGeneration {
                page: pinned.key.page,
                required: pinned.key.generation,
                resident: pinned.resident,
            });
            let Some(index) = Self::index(pinned) else {
                continue;
            };
            let range = index.cell_range(area);
            for cz in range[1]..=range[3] {
                for cx in range[0]..=range[2] {
                    out.visits.cells += 1;
                    for &face in index.cell_faces(cx, cz) {
                        let bounds = index.face_bounds(face as usize);
                        let shared = [
                            bounds[0].max(area[0]),
                            bounds[1].max(area[1]),
                            bounds[2].min(area[2]),
                            bounds[3].min(area[3]),
                        ];
                        if shared[0] > shared[2] || shared[1] > shared[3] {
                            continue;
                        }
                        // Report each face once, from the first cell both boxes share.
                        let first = index.cell_range(shared);
                        if [first[0], first[1]] != [cx, cz] {
                            continue;
                        }
                        out.visits.faces += 1;
                        let corners = index.corners(face as usize);
                        if crosses(corners, polygon) {
                            out.faces.push(FaceHit {
                                face: FaceKey {
                                    publication: self.selection.publication(),
                                    page: pinned.key,
                                    face,
                                },
                                corners,
                            });
                        }
                    }
                }
            }
        }
        out.faces
            .sort_unstable_by_key(|hit| (hit.face.page.page, hit.face.face));
    }

    /// Every drawn face of every pinned page, the triangles the draw submits for this selection.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "cooked index lists are u32, so face positions fit u32"
    )]
    pub fn drawn_faces(&self) -> impl Iterator<Item = FaceHit> + '_ {
        self.pinned.iter().flat_map(move |pinned| {
            Self::index(pinned).into_iter().flat_map(move |index| {
                (0..index.triangles()).map(move |face| FaceHit {
                    face: FaceKey {
                        publication: self.selection.publication(),
                        page: pinned.key,
                        face: face as u32,
                    },
                    corners: index.corners(face),
                })
            })
        })
    }
}

fn inside_bounds(bounds: [f32; 4], x: f32, z: f32) -> bool {
    let slack = EDGE_TOLERANCE * (1.0 + bounds.iter().fold(0.0_f32, |m, v| m.max(v.abs())));
    x >= bounds[0] - slack
        && x <= bounds[2] + slack
        && z >= bounds[1] - slack
        && z <= bounds[3] + slack
}

fn overlaps(bounds: [f32; 4], area: [f32; 4]) -> bool {
    bounds[0] <= area[2] && area[0] <= bounds[2] && bounds[1] <= area[3] && area[1] <= bounds[3]
}

/// The height of a face at x/z, if its closed x/z projection contains the point.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the interpolated height lies between f32 corner heights"
)]
pub(crate) fn height_on(corners: [[f32; 3]; 3], x: f32, z: f32) -> Option<f32> {
    let [a, b, c] = corners.map(|p| [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]);
    let (x, z) = (f64::from(x), f64::from(z));
    let det = (b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2]);
    if det.abs() <= f64::EPSILON {
        return None;
    }
    let u = ((x - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (z - a[2])) / det;
    let v = ((b[0] - a[0]) * (z - a[2]) - (x - a[0]) * (b[2] - a[2])) / det;
    let w = 1.0 - u - v;
    let tolerance = f64::from(EDGE_TOLERANCE);
    (u >= -tolerance && v >= -tolerance && w >= -tolerance)
        .then(|| (w * a[1] + u * b[1] + v * c[1]) as f32)
}

/// Whether a triangle's x/z projection and a convex polygon share any point (closed sets).
pub(crate) fn crosses(corners: [[f32; 3]; 3], polygon: &[[f32; 2]]) -> bool {
    let triangle = corners.map(|p| [p[0], p[2]]);
    let separated = |shape: &[[f32; 2]], other: &[[f32; 2]]| {
        (0..shape.len()).any(|i| {
            let p = shape[i];
            let q = shape[(i + 1) % shape.len()];
            let axis = [q[1] - p[1], p[0] - q[0]];
            if axis == [0.0, 0.0] {
                return false;
            }
            let project = |v: &[f32; 2]| v[0] * axis[0] + v[1] * axis[1];
            let (mut a0, mut a1) = (f32::INFINITY, f32::NEG_INFINITY);
            for v in shape {
                a0 = a0.min(project(v));
                a1 = a1.max(project(v));
            }
            let (mut b0, mut b1) = (f32::INFINITY, f32::NEG_INFINITY);
            for v in other {
                b0 = b0.min(project(v));
                b1 = b1.max(project(v));
            }
            let slack = EDGE_TOLERANCE * (1.0 + a1.abs().max(b1.abs()));
            a1 < b0 - slack || b1 < a0 - slack
        })
    };
    !separated(&triangle, polygon) && !separated(polygon, &triangle)
}
