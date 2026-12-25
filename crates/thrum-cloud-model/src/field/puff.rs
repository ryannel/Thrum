//! CPU puff geometry and point density. The column integral lives alongside them.
pub(super) mod column;
#[cfg(test)]
mod tests;

/// Scale of the coarse erosion noise band, shared by puffs and plumes.
pub const HEAPED_COARSE_SCALE: f64 = 1.45;
/// Isotropic fine erosion stretch for the puff recipe.
pub const PUFF_FINE_STRETCH: f64 = 4.3;
/// Fine erosion stretch in air-frame XYZ for the plume recipe.
pub const PLUME_FINE_STRETCH: [f64; 3] = [5.3, 3.6, 5.3];
/// Air-frame offset of the fine erosion octave before wrapping, in metres.
pub const HEAPED_FINE_OFFSET: [f64; 3] = [811.0, 243.0, 1601.0];
/// Profile range over which plume exposure increases.
pub const PLUME_EXPOSED_RANGE: [f64; 2] = [0.21, 0.44];
/// Profile range over which the sheltered plume interior takes over.
pub const PLUME_SHELTERED_RANGE: [f64; 2] = [0.30, 0.57];
/// Base exposure, transition gain, and interior shelter in the plume response.
pub const PLUME_EXPOSURE: [f64; 3] = [0.72, 0.32, 0.54];
/// Power of the ordinary, uneroded heaped profile.
pub const HEAPED_FIRM_POWER: f64 = 0.6;
/// Powers of the plume material left by erosion, in a thin wisp and in a thick core.
pub const PLUME_EDGE_POWER: [f64; 2] = [1.65, 0.77];
/// Profile range over which a plume's wisp becomes its core.
pub const PLUME_WISP_RANGE: [f64; 2] = [0.20, 0.66];
/// Weights of the broad and the fine erosion noise of a plume, and what is taken from their sum.
pub const PLUME_EDGE_NOISE: [f64; 3] = [0.56, 0.56, 0.08];
/// Mean of the two plume erosion bands before applying the weather strength.
pub const PLUME_THRESHOLD_MEAN: f64 = 0.46;
/// Profile-to-mean-threshold ratios that fade noise in across the coherent fringe.
pub const PLUME_COHERENCE_RANGE: [f64; 2] = [0.14, 0.36];

pub use column::ProceduralColumn;

mod shape;
pub use shape::{HeapedCell, HeapedShape, HeapedSphere};

use crate::{Density, Field, HeapedForm, State, Type, smooth};
use std::cell::RefCell;

/// One sphere of an evolved heaped cell, for presentation products.
#[derive(Clone, Copy, Debug)]
pub struct HeapedPuff {
    /// Air-frame centre in metres, with the cell's rise applied.
    pub centre: [f64; 3],
    /// Radius in metres.
    pub radius: f64,
    /// Strength of the cell that contributes this sphere.
    pub strength: f64,
    /// Normalized age of the cell that contributes this sphere.
    pub age: f64,
}

impl HeapedSphere {
    fn horizontal_distance_squared(self, air: [f64; 2]) -> f64 {
        (air[0] - self.centre[0]).powi(2) + (air[1] - self.centre[2]).powi(2)
    }
}

struct Cluster {
    cell: HeapedCell,
    shape: HeapedShape,
}

impl Cluster {
    fn contains_column(&self, air: [f64; 2]) -> bool {
        let centre = self.cell.cell.centre;
        (air[0] - centre[0]).powi(2) + (air[1] - centre[1]).powi(2) < self.shape.reach.powi(2)
    }

    /// Height of the cell's top at its present strength.
    fn top(&self) -> f64 {
        self.shape.top + self.cell.lift(&self.shape)
    }

    fn profile(&self, air: [f64; 2], height: f64, fade: f64) -> f64 {
        let lift = self.cell.lift(&self.shape);
        self.shape
            .spheres
            .iter()
            .map(|puff| {
                let centre = puff.centre[1] + lift;
                let distance_squared =
                    puff.horizontal_distance_squared(air) + (height - centre).powi(2);
                interior(puff.radius, distance_squared)
            })
            .fold(0.0, f64::max)
            .min(height)
            .min(fade)
            / fade
    }
}

fn interior(radius: f64, distance_squared: f64) -> f64 {
    let inside = radius.powi(2) - distance_squared;
    if inside > 0.0 {
        inside / (radius + distance_squared.sqrt())
    } else {
        0.0
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Key {
    seed: u32,
    pitch: f64,
    period: f64,
    depth: [f64; 2],
    fade: f64,
    site: [i64; 2],
    time: f64,
    coverage: f64,
    share: f64,
}

struct CachedClusters {
    key: Key,
    clusters: Vec<Cluster>,
}

// The coarsest game map crosses about ninety sites per row. Let the scan
// retain that row of neighbourhoods for the next row in the same sites.
const CACHE_SLOTS: u16 = 256;
thread_local! {
    // A ray or vertical integration repeatedly visits the same neighbourhood.
    // Only the immutable result of the weather function is cached.
    static CLUSTERS: RefCell<[Option<CachedClusters>; CACHE_SLOTS as usize]> =
        const { RefCell::new([const { None }; CACHE_SLOTS as usize]) };
}

impl Field {
    /// Visit every evolved puff of one air-frame lattice site.
    ///
    /// A consumer gathering spheres for a region visits the sites intersecting
    /// it and their immediate neighbours, exactly once each.
    pub fn visit_heaped_puffs(
        &self,
        site: [i64; 2],
        time: f64,
        parameters: crate::Parameters,
        share: f64,
        mut visit: impl FnMut(HeapedPuff),
    ) {
        self.visit_heaped_cells(site, time, parameters, share, |cell| {
            self.heaped_shape(&cell).puffs(&cell).for_each(&mut visit);
        });
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "site coordinates are floors"
    )]
    fn with_clusters<R>(
        &self,
        air: [f64; 2],
        time: f64,
        coverage: f64,
        share: f64,
        fade: f64,
        evaluate: impl FnOnce(&[Cluster]) -> R,
    ) -> R {
        if coverage <= 0.0 || share <= 0.0 {
            return evaluate(&[]);
        }
        // The heaped type supplies mature geometry. Type changes move the
        // same spheres vertically by changing the cell share.
        let depth = self.types[self.types.len() - 1].depth;
        let site = air.map(|axis| (axis / self.profile.pitch).floor() as i64);
        let key = Key {
            seed: self.seed,
            pitch: self.profile.pitch,
            period: self.profile.period,
            depth,
            fade,
            site,
            time,
            coverage,
            share,
        };
        let slot = usize::try_from(
            site[0]
                .wrapping_add(17_i64.wrapping_mul(site[1]))
                .rem_euclid(i64::from(CACHE_SLOTS)),
        )
        .expect("nonnegative cache slot");
        CLUSTERS.with_borrow_mut(|cache| {
            let entry = &mut cache[slot];
            if entry.as_ref().is_none_or(|cached| cached.key != key) {
                *entry = Some(CachedClusters {
                    key,
                    clusters: self.clusters(key),
                });
            }
            evaluate(&entry.as_ref().expect("populated cache entry").clusters)
        })
    }

    fn clusters(&self, key: Key) -> Vec<Cluster> {
        let mut clusters = Vec::new();
        for dx in -1..=1 {
            for dz in -1..=1 {
                let i = key.site[0].wrapping_add(dx);
                let j = key.site[1].wrapping_add(dz);
                self.visit_heaped_generations(
                    [i, j],
                    key.time,
                    key.coverage,
                    key.share,
                    |cell, age, strength| {
                        clusters.push(Cluster {
                            shape: self.shape(cell, key.depth, key.fade),
                            cell: HeapedCell {
                                cell,
                                age,
                                strength,
                                base: 0.0,
                            },
                        });
                    },
                );
            }
        }
        clusters
    }

    pub(super) fn puff_density(
        &self,
        point: [f64; 3],
        state: &State,
        kind: Type,
        fidelity: Density,
    ) -> f64 {
        let parameters = state.parameters();
        let height = point[1] - kind.base;
        if height <= 0.0 || parameters.coverage == 0.0 {
            return 0.0;
        }
        let air = [point[0], point[2]];
        let extinction = kind.extinction();
        let eroding = !matches!(fidelity, Density::Uneroded);
        let heaped = self.heaped_profile(point, state.time(), parameters, state.procedural_share());
        let heaped_density = if heaped > 0.0 && eroding && self.profile.puff_erosion > 0.0 {
            let threshold = self.heaped_threshold(point, fidelity);
            if self.heaped_form == HeapedForm::Plumes {
                let mean = self.profile.puff_erosion * PLUME_THRESHOLD_MEAN;
                plume_edge_density(heaped, coherent_plume_threshold(heaped, threshold, mean))
            } else {
                firm((heaped - threshold) / (1.0 - threshold))
            }
        } else {
            firm(heaped)
        };
        let deck = if kind.deck > 0.0 {
            let (coverage, depth) = self.deck(air, state.time(), parameters, kind);
            let sigma = extinction * column::Deck::new(coverage, depth, kind.profile).at(height);
            if eroding && self.profile.erosion > 0.0 && sigma > 0.0 {
                let detail = match fidelity {
                    Density::Full => self.detail_noise(point),
                    _ => self.profile.detail_mean,
                };
                self.erode(sigma, extinction, self.shape_noise(point), detail, false)
                    * self.bank_shape(point, height / depth, kind.deck)
            } else {
                sigma
            }
        } else {
            0.0
        };
        (extinction * heaped_density).max(deck)
    }

    /// Strength-weighted, uneroded puff profile at a point in the air frame.
    ///
    /// This is the value that a weather-volume voxel holds before the firm edge.
    pub fn heaped_profile(
        &self,
        point: [f64; 3],
        time: f64,
        parameters: crate::Parameters,
        share: f64,
    ) -> f64 {
        let kind = self.kind(parameters.kind);
        let height = point[1] - kind.base;
        if height <= 0.0 {
            return 0.0;
        }
        if self.heaped_form == HeapedForm::Plumes {
            return self.plume_profile(point, time, parameters, share);
        }
        let air = [point[0], point[2]];
        self.with_clusters(
            air,
            time,
            parameters.coverage,
            (1.0 - kind.deck) * share,
            self.profile.puff_fade,
            |clusters| {
                clusters
                    .iter()
                    .filter(|cluster| height < cluster.top() && cluster.contains_column(air))
                    .map(|cluster| {
                        cluster.cell.strength * cluster.profile(air, height, self.profile.puff_fade)
                    })
                    .fold(0.0, f64::max)
            },
        )
    }

    /// Noise threshold for heaped erosion at an air-frame point, before the
    /// plume's density-dependent fringe response.
    pub fn heaped_threshold(&self, point: [f64; 3], fidelity: Density) -> f64 {
        if matches!(fidelity, Density::Uneroded) || self.profile.puff_erosion == 0.0 {
            0.0
        } else if self.heaped_form == HeapedForm::Plumes {
            self.plume_threshold(point, fidelity)
        } else {
            self.puff_threshold(point, fidelity, self.profile.puff_erosion)
        }
    }

    fn plume_threshold(&self, point: [f64; 3], fidelity: Density) -> f64 {
        // The CPU evaluates the same two bands at its declared fidelity
        // without the projected window footprint of a GPU ray.
        let coarse = 1.0 - self.shape_noise(point.map(|axis| axis * HEAPED_COARSE_SCALE));
        let fine = if matches!(fidelity, Density::Full) {
            let stretched = std::array::from_fn(|i| {
                point[i] * HEAPED_COARSE_SCALE * PLUME_FINE_STRETCH[i] + HEAPED_FINE_OFFSET[i]
            });
            1.0 - self.shape_noise(stretched)
        } else {
            self.profile.detail_mean
        };
        let [broad, fray, less] = PLUME_EDGE_NOISE;
        self.profile.puff_erosion * (broad * coarse + fray * fine - less).clamp(0.0, 1.0)
    }

    fn puff_threshold(&self, point: [f64; 3], fidelity: Density, erosion: f64) -> f64 {
        let coarse = 1.0 - self.shape_noise(point.map(|axis| axis * HEAPED_COARSE_SCALE));
        let fine = if matches!(fidelity, Density::Full) {
            let fine_point = std::array::from_fn(|i| {
                point[i] * HEAPED_COARSE_SCALE * PUFF_FINE_STRETCH + HEAPED_FINE_OFFSET[i]
            });
            1.0 - self.shape_noise(fine_point)
        } else {
            self.profile.detail_mean
        };
        erosion * (0.72 * coarse + 0.28 * fine)
    }
}

fn coherent_plume_threshold(profile: f64, threshold: f64, mean: f64) -> f64 {
    if mean == 0.0 {
        return threshold;
    }
    let [low, high] = PLUME_COHERENCE_RANGE;
    let noise = smooth((profile - low * mean) / ((high - low) * mean));
    mean + noise * (threshold - mean)
}

/// Normalized density of a strength-weighted plume profile after an erosion threshold.
/// Both inputs are in 0..=1, with the threshold strictly less than one.
pub fn plume_edge_density(profile: f64, threshold: f64) -> f64 {
    if threshold == 0.0 {
        return firm(profile);
    }
    // The exposed transition erodes faster than the sheltered core or the thin fringe.
    let [base, exposed, sheltered] = PLUME_EXPOSURE;
    let ramp = |[lo, hi]: [f64; 2]| smooth((profile - lo) / (hi - lo));
    let edge = threshold
        * (base + exposed * ramp(PLUME_EXPOSED_RANGE) - sheltered * ramp(PLUME_SHELTERED_RANGE));
    let surviving = ((profile - edge) / (1.0 - edge)).clamp(0.0, 1.0);
    // Thin wisps fade into open sky, and thick cores keep the full weight of a heap.
    let [wisp, core] = PLUME_EDGE_POWER;
    surviving.powf(wisp + (core - wisp) * ramp(PLUME_WISP_RANGE))
}

pub(super) fn firm(profile: f64) -> f64 {
    profile.clamp(0.0, 1.0).powf(HEAPED_FIRM_POWER)
}
