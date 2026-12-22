//! Snapshot-backed CPU path tracer with explicit source sampling, multi-bounce diffuse transport,
//! WP2 coverage gating, and low-order (L1) spherical harmonics irradiance accumulation.
//!
//! Emission is counted exclusively through explicit source samples (next-event estimation) by
//! source identity—never when a continuation ray happens to hit an emissive surface—so every
//! direct and bounced contribution is attributed to its source without double-counting. The
//! receiver's own diffuse reflectance is left to `LIGHTING`: this module computes incident
//! directional irradiance.

#![expect(
    clippy::cast_possible_truncation,
    reason = "path-tracing irradiance sums convert f64 accumulators to f32 SH/RGB outputs"
)]

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::coverage::{CoverageRecord, DiffuseTerm};
use crate::geometry::{BakeLampKind, BakeSceneSpec, HitFace, Ray, SnapshotGeometry, TraceScratch};

/// Real spherical harmonic basis constant $Y_0^0 = \frac{1}{2}\sqrt{\frac{1}{\pi}}$.
pub const SH_Y0: f64 = 0.282_094_791_773_878_14;
/// Real spherical harmonic basis constant $Y_1^m$ scale $= \frac{1}{2}\sqrt{\frac{3}{\pi}}$.
pub const SH_Y1: f64 = 0.488_602_511_902_919_9;
/// Cosine-lobe irradiance convolution factor for band 0 ($A_0 = \pi$).
pub const SH_A0: f64 = PI;
/// Cosine-lobe irradiance convolution factor for band 1 ($A_1 = \frac{2\pi}{3}$).
pub const SH_A1: f64 = 2.0 * PI / 3.0;

/// Low-order (L1) spherical harmonic radiance representation for one texel (4 RGB bands = 12 floats).
///
/// Band ordering:
/// - `c[0]`: $L_{0,0}$ (ambient / DC)
/// - `c[1]`: $L_{1,-1}$ (world $+Y$)
/// - `c[2]`: $L_{1,0}$ (world $+Z$)
/// - `c[3]`: $L_{1,1}$ (world $+X$)
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable, Serialize, Deserialize)]
pub struct ShL1 {
    /// Four real L1 spherical harmonic RGB coefficients.
    pub c: [[f32; 3]; 4],
}

impl ShL1 {
    /// All-zero SH coefficients.
    pub const ZERO: Self = Self { c: [[0.0; 3]; 4] };

    /// Accumulate incident directional flux `flux` (radiance integrated over solid angle) arriving
    /// from unit world direction `omega`.
    pub fn add_directional(&mut self, flux: [f64; 3], omega: DVec3) {
        let b0 = SH_Y0;
        let b1 = SH_Y1 * omega.y;
        let b2 = SH_Y1 * omega.z;
        let b3 = SH_Y1 * omega.x;
        for (ch, &f) in flux.iter().enumerate() {
            self.c[0][ch] += (f * b0) as f32;
            self.c[1][ch] += (f * b1) as f32;
            self.c[2][ch] += (f * b2) as f32;
            self.c[3][ch] += (f * b3) as f32;
        }
    }

    /// Add another [`ShL1`] into `self`.
    pub fn add_assign(&mut self, other: Self) {
        for (dst_band, src_band) in self.c.iter_mut().zip(&other.c) {
            for (dst, &src) in dst_band.iter_mut().zip(src_band) {
                *dst += src;
            }
        }
    }

    /// Scale all coefficients by `factor`.
    #[must_use]
    pub fn scale(mut self, factor: f32) -> Self {
        for band in &mut self.c {
            for ch in band {
                *ch *= factor;
            }
        }
        self
    }

    /// Evaluate non-negative diffuse irradiance (`W / m^2` linear RGB) for a unit shading normal.
    ///
    /// Multiplying the returned irradiance by `receiver_albedo / PI` yields the receiver's
    /// diffuse exitant radiance in `LIGHTING`.
    #[must_use]
    pub fn evaluate_irradiance(&self, normal: DVec3) -> [f32; 3] {
        let n = normal.normalize_or(DVec3::Y);
        let k0 = SH_A0 * SH_Y0;
        let k1 = SH_A1 * SH_Y1;
        let mut out = [0.0f32; 3];
        for (ch, dst) in out.iter_mut().enumerate() {
            let val = k0 * f64::from(self.c[0][ch])
                + k1 * (f64::from(self.c[1][ch]) * n.y
                    + f64::from(self.c[2][ch]) * n.z
                    + f64::from(self.c[3][ch]) * n.x);
            *dst = val.max(0.0) as f32;
        }
        out
    }

    /// Flatten into 12 `f32` channels (`band * 3 + rgb`).
    #[must_use]
    pub fn to_array(self) -> [f32; 12] {
        let mut out = [0.0f32; 12];
        for band in 0..4 {
            out[band * 3] = self.c[band][0];
            out[band * 3 + 1] = self.c[band][1];
            out[band * 3 + 2] = self.c[band][2];
        }
        out
    }

    /// Reconstruct from 12 `f32` channels (`band * 3 + rgb`).
    #[must_use]
    pub fn from_slice(slice: &[f32]) -> Self {
        let mut c = [[0.0f32; 3]; 4];
        for band in 0..4 {
            c[band][0] = slice[band * 3];
            c[band][1] = slice[band * 3 + 1];
            c[band][2] = slice[band * 3 + 2];
        }
        Self { c }
    }
}

/// Direct and indirect diffuse irradiance totals credited to one light source at a sample point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceContribution {
    /// Direct diffuse irradiance (`W / m^2`, linear RGB) at the receiver's geometric normal.
    pub direct_irradiance: [f32; 3],
    /// Indirect (bounced) diffuse irradiance (`W / m^2`, linear RGB) at the receiver's geometric normal.
    pub indirect_irradiance: [f32; 3],
    /// Directional L1 SH irradiance contribution (eligible terms only).
    pub sh: ShL1,
}

/// Complete path-tracing result at one receiver surface point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PointSampleResult {
    /// Combined directional L1 SH irradiance across all eligible sources and terms.
    pub total_sh: ShL1,
    /// Combined direct diffuse irradiance across eligible sources.
    pub direct_irradiance: [f32; 3],
    /// Combined indirect diffuse irradiance across eligible sources.
    pub indirect_irradiance: [f32; 3],
    /// Per-source breakdown of eligible contributions credited at this point.
    pub by_source: BTreeMap<String, SourceContribution>,
}

#[derive(Clone, Debug)]
struct EmissiveTriangle {
    v0: DVec3,
    v1: DVec3,
    v2: DVec3,
    normal: DVec3,
    radiance: [f64; 3],
    cdf_end: f64,
}

#[derive(Clone, Debug)]
enum PreparedSourceKind {
    Point {
        position: DVec3,
        intensity: [f64; 3],
        radius: f64,
    },
    EmissiveSurface {
        triangles: Vec<EmissiveTriangle>,
        total_area: f64,
    },
}

#[derive(Clone, Debug)]
struct PreparedSource {
    source_id: String,
    kind: PreparedSourceKind,
}

/// Preprocessed analytical lamps and emissive mesh surfaces ready for fast explicit source sampling.
#[derive(Clone, Debug)]
pub struct SnapshotLightSources {
    sources: Vec<PreparedSource>,
}

impl SnapshotLightSources {
    /// Build explicit light sources from `spec.lamps` and any emissive mesh instances in `geometry`.
    #[must_use]
    pub fn build(spec: &BakeSceneSpec, geometry: &SnapshotGeometry) -> Self {
        let mut sources = Vec::new();
        for lamp in &spec.lamps {
            match lamp.kind {
                BakeLampKind::Point {
                    position,
                    intensity,
                    radius,
                } => {
                    let intensity_f64 = [
                        f64::from(intensity[0]).max(0.0),
                        f64::from(intensity[1]).max(0.0),
                        f64::from(intensity[2]).max(0.0),
                    ];
                    if intensity_f64.iter().all(|&v| v <= 0.0) {
                        continue;
                    }
                    sources.push(PreparedSource {
                        source_id: lamp.source_id.clone(),
                        kind: PreparedSourceKind::Point {
                            position: DVec3::from_array(position),
                            intensity: intensity_f64,
                            radius: radius.max(0.0),
                        },
                    });
                }
            }
        }

        // Group emissive mesh triangles by `emissive_source_id`.
        let mut emissive_groups: BTreeMap<&str, Vec<EmissiveTriangle>> = BTreeMap::new();
        for inst in geometry.instances() {
            let Some(source_id) = inst.emissive_source_id.as_deref() else {
                continue;
            };
            let mat = &geometry.materials()[inst.material_index];
            let rad = [
                f64::from(mat.emissive[0]).max(0.0),
                f64::from(mat.emissive[1]).max(0.0),
                f64::from(mat.emissive[2]).max(0.0),
            ];
            if rad.iter().all(|&v| v <= 0.0) {
                continue;
            }
            let mesh = &geometry.meshes()[inst.mesh_index];
            let group = emissive_groups.entry(source_id).or_default();
            for tri_idx in 0..mesh.triangle_count() {
                let [p0, p1, p2] = mesh.triangle_positions(tri_idx);
                let v0 = inst.world_from_local.transform_point3(p0);
                let v1 = inst.world_from_local.transform_point3(p1);
                let v2 = inst.world_from_local.transform_point3(p2);
                let cross = (v1 - v0).cross(v2 - v0);
                let area = 0.5 * cross.length();
                if area <= 1e-12 {
                    continue;
                }
                let mut normal = cross / (2.0 * area);
                if inst.flips_winding {
                    normal = -normal;
                }
                group.push(EmissiveTriangle {
                    v0,
                    v1,
                    v2,
                    normal,
                    radiance: rad,
                    cdf_end: area,
                });
            }
        }

        for (source_id, mut triangles) in emissive_groups {
            let mut total_area = 0.0;
            for tri in &mut triangles {
                total_area += tri.cdf_end;
                tri.cdf_end = total_area;
            }
            if total_area > 1e-12 {
                sources.push(PreparedSource {
                    source_id: source_id.to_owned(),
                    kind: PreparedSourceKind::EmissiveSurface {
                        triangles,
                        total_area,
                    },
                });
            }
        }

        Self { sources }
    }

    /// Number of active explicit light sources in the snapshot.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sources.len()
    }

    /// Returns `true` when there are no active light sources.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }
}

/// Low-discrepancy sample points for the paths of one receiver.
///
/// Every decision along a path (a direction, a point on a source) draws its own 2D point from an
/// Owen-scrambled Sobol sequence, shuffled independently for each decision, so the first `n` paths
/// cover each decision evenly for every `n`. Built from the hash-based scrambling in Burley,
/// "Practical Hash-based Owen Scrambling", JCGT 9(4), 2020.
struct PathSampler {
    seed: u32,
    index: u32,
    decision: u32,
}

impl PathSampler {
    fn new(seed: u64) -> Self {
        Self {
            seed: (seed ^ (seed >> 32)) as u32,
            index: 0,
            decision: 0,
        }
    }

    fn start_path(&mut self, index: u32) {
        self.index = index;
        self.decision = 0;
    }

    /// Next 2D point in `[0, 1)^2` for this path.
    fn next_2d(&mut self) -> (f64, f64) {
        const SCALE: f64 = 1.0 / 4_294_967_296.0;
        let key = hash_u32(self.seed ^ hash_u32(self.decision.wrapping_add(0x9E37_79B9)));
        self.decision += 1;
        let index = owen_scramble(self.index, key);
        let x = owen_scramble(index.reverse_bits(), hash_u32(key ^ 0x5F35_6495));
        let y = owen_scramble(sobol_second_dimension(index), hash_u32(key ^ 0xC2B2_AE35));
        (f64::from(x) * SCALE, f64::from(y) * SCALE)
    }
}

fn hash_u32(mut v: u32) -> u32 {
    v = (v ^ (v >> 16)).wrapping_mul(0x85EB_CA6B);
    v = (v ^ (v >> 13)).wrapping_mul(0xC2B2_AE35);
    v ^ (v >> 16)
}

fn owen_scramble(v: u32, seed: u32) -> u32 {
    let mut x = v.reverse_bits();
    x = x.wrapping_add(seed);
    x ^= x.wrapping_mul(0x6C50_B47C);
    x ^= x.wrapping_mul(0xB82F_1E52);
    x ^= x.wrapping_mul(0xC7AF_E638);
    x ^= x.wrapping_mul(0x8D22_F6E6);
    x.reverse_bits()
}

fn sobol_second_dimension(mut index: u32) -> u32 {
    let mut direction = 1u32 << 31;
    let mut out = 0;
    while index != 0 {
        if index & 1 == 1 {
            out ^= direction;
        }
        index >>= 1;
        direction ^= direction >> 1;
    }
    out
}

/// True when every one of a small set of directions above the surface meets the back of a
/// triangle, which happens only to a point enclosed by solid geometry, such as floor under a prop.
/// One front face or one escaping ray is enough to answer `false`, and usually the first ray does.
pub(crate) fn is_enclosed_by_back_faces(
    geometry: &SnapshotGeometry,
    position: DVec3,
    geometric_normal: DVec3,
    scratch: &mut TraceScratch,
) -> bool {
    const DIRECTIONS: u32 = 32;
    let n = geometric_normal.normalize_or(DVec3::Y);
    let origin = position + n * 1e-4;
    let mut sampler = PathSampler::new(0);
    (0..DIRECTIONS).all(|index| {
        sampler.start_path(index);
        let (u1, u2) = sampler.next_2d();
        let ray = Ray::new(origin, sample_uniform_hemisphere(n, u1, u2), 1e-4, 1e9);
        geometry
            .closest_surface(ray, scratch)
            .is_some_and(|hit| hit.face == HitFace::Back)
    })
}

/// Trace `samples` diffuse paths from a receiver surface point `(position, geometric_normal)`,
/// crediting each explicit source's visible contribution as direct at bounce 0 and indirect after
/// 1..=`max_bounces` diffuse bounces.
///
/// If `coverage` is `Some`, only `(receiver_id, source_id, DirectDiffuse/IndirectDiffuse)` terms
/// covered by the WP2 record are accumulated. If `coverage` is `None`, all snapshot sources are
/// accumulated (used for unbaked direct snapshot diagnostic comparisons).
///
/// The receiver's own diffuse albedo is NOT applied here; the returned SH and irradiance represent
/// incident light so `LIGHTING` applies the receiver's material response.
#[must_use]
pub fn trace_surface_point(
    geometry: &SnapshotGeometry,
    sources: &SnapshotLightSources,
    coverage: Option<&CoverageRecord>,
    receiver_id: &str,
    position: DVec3,
    geometric_normal: DVec3,
    samples: u32,
    max_bounces: u32,
    seed: u64,
    scratch: &mut TraceScratch,
) -> PointSampleResult {
    trace_surface_paths(
        geometry,
        sources,
        coverage,
        receiver_id,
        position,
        geometric_normal,
        0..samples,
        max_bounces,
        seed,
        scratch,
    )
}

/// [`trace_surface_point`] for a range of the path sequence `seed` selects, so nearby points that
/// share one texel's budget continue one well-spread sequence instead of each starting a sparse one.
pub(crate) fn trace_surface_paths(
    geometry: &SnapshotGeometry,
    sources: &SnapshotLightSources,
    coverage: Option<&CoverageRecord>,
    receiver_id: &str,
    position: DVec3,
    geometric_normal: DVec3,
    paths: Range<u32>,
    max_bounces: u32,
    seed: u64,
    scratch: &mut TraceScratch,
) -> PointSampleResult {
    let mut result = PointSampleResult::default();
    if paths.is_empty() || sources.is_empty() {
        return result;
    }

    let n0 = geometric_normal.normalize_or(DVec3::Y);
    let origin0 = position + n0 * 1e-4;
    let inv_samples = 1.0 / f64::from(paths.end - paths.start);
    let mut sampler = PathSampler::new(seed);

    // Pre-filter which sources are eligible for direct and/or indirect on this receiver.
    let source_flags: Vec<(bool, bool)> = sources
        .sources
        .iter()
        .map(|src| match coverage {
            Some(cov) => (
                cov.covers(receiver_id, &src.source_id, DiffuseTerm::DirectDiffuse),
                cov.covers(receiver_id, &src.source_id, DiffuseTerm::IndirectDiffuse),
            ),
            None => (true, true),
        })
        .collect();
    let any_direct = source_flags.iter().any(|&(d, _)| d);
    let any_indirect = max_bounces > 0 && source_flags.iter().any(|&(_, i)| i);
    if !any_direct && !any_indirect {
        return result;
    }

    let mut acc_direct = [0.0f64; 3];
    let mut acc_indirect = [0.0f64; 3];
    let mut acc_sh = ShL1::ZERO;
    let mut per_source_direct: Vec<[f64; 3]> = vec![[0.0; 3]; sources.sources.len()];
    let mut per_source_indirect: Vec<[f64; 3]> = vec![[0.0; 3]; sources.sources.len()];
    let mut per_source_sh: Vec<ShL1> = vec![ShL1::ZERO; sources.sources.len()];

    for path in paths {
        sampler.start_path(path);
        // 1. Direct diffuse illumination (bounce 0): explicit source sampling (NEE).
        if any_direct {
            for (src_idx, src) in sources.sources.iter().enumerate() {
                if !source_flags[src_idx].0 {
                    continue;
                }
                if let Some((flux, omega)) =
                    sample_source_flux(geometry, src, origin0, n0, &mut sampler, scratch)
                {
                    let cos0 = omega.dot(n0).max(0.0);
                    if cos0 <= 0.0 {
                        continue;
                    }
                    let scaled_flux = [
                        flux[0] * inv_samples,
                        flux[1] * inv_samples,
                        flux[2] * inv_samples,
                    ];
                    let irr = [
                        scaled_flux[0] * cos0,
                        scaled_flux[1] * cos0,
                        scaled_flux[2] * cos0,
                    ];
                    acc_sh.add_directional(scaled_flux, omega);
                    per_source_sh[src_idx].add_directional(scaled_flux, omega);
                    for ch in 0..3 {
                        acc_direct[ch] += irr[ch];
                        per_source_direct[src_idx][ch] += irr[ch];
                    }
                }
            }
        }

        // 2. Indirect diffuse illumination (bounces 1..=max_bounces).
        if any_indirect {
            // A uniform hemisphere direction for bounce 1 gives an unbiased L1 SH projection
            // without grazing-angle division by cos(theta).
            let (u1, u2) = sampler.next_2d();
            let omega1 = sample_uniform_hemisphere(n0, u1, u2);
            let cos1 = omega1.dot(n0).max(0.0);
            let solid_angle_weight = 2.0 * PI * inv_samples;

            let mut cur_ray = Ray::new(origin0, omega1, 1e-4, 1e9);
            let mut throughput = [1.0f64; 3];

            for bounce in 1..=max_bounces {
                let Some(hit) = geometry.closest_surface(cur_ray, scratch) else {
                    break;
                };
                let hit_n = match hit.face {
                    HitFace::Front => hit.geometric_normal,
                    HitFace::Back => -hit.geometric_normal,
                };
                let hit_pos = hit.world_position + hit_n * 1e-4;
                let material_index = geometry.instances()[hit.instance_index].material_index;
                let mat = &geometry.materials()[material_index];
                let albedo = [
                    f64::from(mat.diffuse_albedo[0]).clamp(0.0, 1.0),
                    f64::from(mat.diffuse_albedo[1]).clamp(0.0, 1.0),
                    f64::from(mat.diffuse_albedo[2]).clamp(0.0, 1.0),
                ];

                // Note: hit emission is intentionally NOT added here; emission is counted once
                // through explicit source samples so every contribution keeps its source identity.
                if albedo.iter().all(|&a| a <= 1e-6) {
                    break;
                }

                // Sample every indirect-eligible source from the bounce hit point.
                for (src_idx, src) in sources.sources.iter().enumerate() {
                    if !source_flags[src_idx].1 {
                        continue;
                    }
                    if let Some((flux, to_light)) =
                        sample_source_flux(geometry, src, hit_pos, hit_n, &mut sampler, scratch)
                    {
                        let cos_hit = to_light.dot(hit_n).max(0.0);
                        if cos_hit <= 0.0 {
                            continue;
                        }
                        // Outgoing diffuse radiance at `hit_pos` toward the receiver:
                        // L_out = (albedo / PI) * flux * cos_hit
                        let mut incident_rad = [0.0f64; 3];
                        for ch in 0..3 {
                            incident_rad[ch] =
                                throughput[ch] * (albedo[ch] / PI) * flux[ch] * cos_hit;
                        }
                        let sh_flux = [
                            incident_rad[0] * solid_angle_weight,
                            incident_rad[1] * solid_angle_weight,
                            incident_rad[2] * solid_angle_weight,
                        ];
                        acc_sh.add_directional(sh_flux, omega1);
                        per_source_sh[src_idx].add_directional(sh_flux, omega1);
                        for ch in 0..3 {
                            let irr = sh_flux[ch] * cos1;
                            acc_indirect[ch] += irr;
                            per_source_indirect[src_idx][ch] += irr;
                        }
                    }
                }

                if bounce == max_bounces {
                    break;
                }

                // Continue along cosine-weighted hemisphere; BRDF * cos / PDF = albedo.
                for ch in 0..3 {
                    throughput[ch] *= albedo[ch];
                }
                if throughput[0].max(throughput[1]).max(throughput[2]) < 1e-5 {
                    break;
                }
                let (u1, u2) = sampler.next_2d();
                let next_dir = sample_cosine_hemisphere(hit_n, u1, u2);
                cur_ray = Ray::new(hit_pos, next_dir, 1e-4, 1e9);
            }
        }
    }

    result.total_sh = acc_sh;
    result.direct_irradiance = [
        acc_direct[0] as f32,
        acc_direct[1] as f32,
        acc_direct[2] as f32,
    ];
    result.indirect_irradiance = [
        acc_indirect[0] as f32,
        acc_indirect[1] as f32,
        acc_indirect[2] as f32,
    ];
    for (src_idx, src) in sources.sources.iter().enumerate() {
        let (allow_d, allow_i) = source_flags[src_idx];
        if allow_d || allow_i {
            result.by_source.insert(
                src.source_id.clone(),
                SourceContribution {
                    direct_irradiance: [
                        per_source_direct[src_idx][0] as f32,
                        per_source_direct[src_idx][1] as f32,
                        per_source_direct[src_idx][2] as f32,
                    ],
                    indirect_irradiance: [
                        per_source_indirect[src_idx][0] as f32,
                        per_source_indirect[src_idx][1] as f32,
                        per_source_indirect[src_idx][2] as f32,
                    ],
                    sh: per_source_sh[src_idx],
                },
            );
        }
    }
    result
}

/// Sample one point on `src`, test visibility from `origin`, and return `(flux, unit_dir_to_src)`.
fn sample_source_flux(
    geometry: &SnapshotGeometry,
    src: &PreparedSource,
    origin: DVec3,
    surface_normal: DVec3,
    sampler: &mut PathSampler,
    scratch: &mut TraceScratch,
) -> Option<([f64; 3], DVec3)> {
    match &src.kind {
        PreparedSourceKind::Point {
            position,
            intensity,
            radius,
        } => {
            let target = if *radius > 0.0 {
                let (u1, u2) = sampler.next_2d();
                let offset = sample_unit_sphere(u1, u2) * *radius;
                *position + offset
            } else {
                *position
            };
            let delta = target - origin;
            let dist_sq = delta.length_squared();
            if dist_sq <= 1e-8 {
                return None;
            }
            let dist = dist_sq.sqrt();
            let omega = delta / dist;
            if omega.dot(surface_normal) <= 0.0 {
                return None;
            }
            if !geometry.is_segment_visible(origin, target, scratch) {
                return None;
            }
            let inv_d2 = 1.0 / dist_sq.max(1e-4);
            Some((
                [
                    intensity[0] * inv_d2,
                    intensity[1] * inv_d2,
                    intensity[2] * inv_d2,
                ],
                omega,
            ))
        }
        PreparedSourceKind::EmissiveSurface {
            triangles,
            total_area,
        } => {
            // Reuse the position inside the chosen triangle's share of the area as the first
            // coordinate on that triangle, which keeps the 2D point set well spread.
            let (u1, u2) = sampler.next_2d();
            let u_tri = u1 * *total_area;
            let tri_idx = triangles
                .partition_point(|t| t.cdf_end < u_tri)
                .min(triangles.len() - 1);
            let tri = &triangles[tri_idx];
            let cdf_start = tri_idx.checked_sub(1).map_or(0.0, |i| triangles[i].cdf_end);
            let (b1, b2) = sample_triangle_barycentrics(
                ((u_tri - cdf_start) / (tri.cdf_end - cdf_start)).clamp(0.0, 1.0),
                u2,
            );
            let b0 = 1.0 - b1 - b2;
            let light_pos = tri.v0 * b0 + tri.v1 * b1 + tri.v2 * b2;

            let delta = light_pos - origin;
            let dist_sq = delta.length_squared();
            if dist_sq <= 1e-8 {
                return None;
            }
            let dist = dist_sq.sqrt();
            let omega = delta / dist;
            if omega.dot(surface_normal) <= 0.0 {
                return None;
            }
            let cos_light = tri.normal.dot(-omega);
            if cos_light <= 1e-6 {
                return None;
            }
            // Offset target slightly off the emitter's front face so the shadow ray never
            // self-intersects the emissive triangle itself.
            let vis_target = light_pos + tri.normal * 2e-4;
            if !geometry.is_segment_visible(origin, vis_target, scratch) {
                return None;
            }
            let geom = (*total_area * cos_light) / dist_sq.max(1e-4);
            Some((
                [
                    tri.radiance[0] * geom,
                    tri.radiance[1] * geom,
                    tri.radiance[2] * geom,
                ],
                omega,
            ))
        }
    }
}

fn orthonormal_basis(n: DVec3) -> (DVec3, DVec3) {
    let up = if n.y.abs() < 0.9 { DVec3::Y } else { DVec3::X };
    let tangent = up.cross(n).normalize();
    let bitangent = n.cross(tangent);
    (tangent, bitangent)
}

fn sample_uniform_hemisphere(n: DVec3, u1: f64, u2: f64) -> DVec3 {
    let z = u1.clamp(0.0, 1.0);
    let r = (1.0 - z * z).max(0.0).sqrt();
    let phi = 2.0 * PI * u2;
    let (t, b) = orthonormal_basis(n);
    (t * (r * phi.cos()) + b * (r * phi.sin()) + n * z).normalize()
}

fn sample_cosine_hemisphere(n: DVec3, u1: f64, u2: f64) -> DVec3 {
    let r = u1.clamp(0.0, 1.0).sqrt();
    let phi = 2.0 * PI * u2;
    let z = (1.0 - u1.clamp(0.0, 1.0)).max(0.0).sqrt();
    let (t, b) = orthonormal_basis(n);
    (t * (r * phi.cos()) + b * (r * phi.sin()) + n * z).normalize()
}

fn sample_unit_sphere(u1: f64, u2: f64) -> DVec3 {
    let z = 1.0 - 2.0 * u1.clamp(0.0, 1.0);
    let r = (1.0 - z * z).max(0.0).sqrt();
    let phi = 2.0 * PI * u2;
    DVec3::new(r * phi.cos(), r * phi.sin(), z)
}

fn sample_triangle_barycentrics(u1: f64, u2: f64) -> (f64, f64) {
    let su = u1.clamp(0.0, 1.0).sqrt();
    (1.0 - su, u2.clamp(0.0, 1.0) * su)
}
