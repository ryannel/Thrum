//! Polygon clipping and manifold reduction in the local frame of a contact pair.
use thrum_core::profile::Number;

use crate::{Vector3, n};

/// Maximum vertices produced when clipping a 4-vertex quad against 4 side planes.
pub(super) const MAX_CLIP_VERTS: usize = 16;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ClipVertex {
    pub(super) pos: Vector3,
    /// Feature identity on shape A (low 14 bits).
    pub(super) feat_a: u16,
    /// Feature identity on shape B (low 14 bits).
    pub(super) feat_b: u16,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ClipPoly<const N: usize = MAX_CLIP_VERTS> {
    pub(super) verts: [ClipVertex; N],
    pub(super) count: usize,
}

impl<const N: usize> ClipPoly<N> {
    pub(super) fn new() -> Self {
        Self {
            verts: [ClipVertex::default(); N],
            count: 0,
        }
    }

    pub(super) fn push(&mut self, v: ClipVertex) {
        if self.count < N {
            self.verts[self.count] = v;
            self.count += 1;
        }
    }
}

/// Clip `poly` against the half-space `(p - plane_point).dot(plane_normal) <= 0`.
///
/// `plane_normal` points outward from the reference face; points with `dist <= 0` are kept.
/// `ref_is_a` selects whether `clip_feat_in` / `clip_feat_out` replace `feat_a` or `feat_b`.
pub(super) fn clip_polygon_against_plane<const N: usize>(
    poly: &ClipPoly<N>,
    plane_point: Vector3,
    plane_normal: Vector3,
    ref_is_a: bool,
    ref_edge_feat: u16,
) -> ClipPoly<N> {
    let mut out = ClipPoly::new();
    if poly.count == 0 {
        return out;
    }
    let mut prev = poly.verts[poly.count - 1];
    let mut prev_dist = (prev.pos - plane_point).dot(plane_normal);

    for &curr in &poly.verts[..poly.count] {
        let curr_dist = (curr.pos - plane_point).dot(plane_normal);
        let prev_in = prev_dist <= Number::ZERO;
        let curr_in = curr_dist <= Number::ZERO;

        if prev_in != curr_in {
            let denom = prev_dist - curr_dist;
            let t = if denom == Number::ZERO {
                Number::ZERO
            } else {
                (prev_dist / denom).clamp(Number::ZERO, Number::ONE)
            };
            let pos = prev.pos + (curr.pos - prev.pos) * t;
            // Distinguish entering vs exiting clip on the same reference side plane.
            let clip_feat = (ref_edge_feat << 1) | u16::from(curr_in);
            let (feat_a, feat_b) = if ref_is_a {
                let inc = if curr_in { curr.feat_b } else { prev.feat_b };
                (clip_feat, inc)
            } else {
                let inc = if curr_in { curr.feat_a } else { prev.feat_a };
                (inc, clip_feat)
            };
            out.push(ClipVertex {
                pos,
                feat_a,
                feat_b,
            });
        }
        if curr_in {
            out.push(curr);
        }
        prev = curr;
        prev_dist = curr_dist;
    }
    out
}

/// Candidate contact point before manifold reduction.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct CandidatePoint {
    pub(super) pos: Vector3,
    pub(super) separation: Number,
    pub(super) feature: u32,
}

/// Reduce any number of candidates down to at most 4 points that maximize
/// contact patch area while always keeping the deepest point.
pub(super) fn reduce_to_four(
    candidates: &[CandidatePoint],
    normal: Vector3,
) -> ([CandidatePoint; 4], usize) {
    let mut out = [CandidatePoint::default(); 4];
    if candidates.len() <= 4 {
        for (slot, &c) in candidates.iter().enumerate() {
            out[slot] = c;
        }
        return (out, candidates.len());
    }

    // 1. Deepest point (minimum separation; break ties by feature ID).
    let mut i0 = 0;
    for (i, c) in candidates.iter().enumerate().skip(1) {
        if c.separation < candidates[i0].separation
            || (c.separation == candidates[i0].separation && c.feature < candidates[i0].feature)
        {
            i0 = i;
        }
    }
    let p0 = candidates[i0].pos;

    // 2. Point farthest from p0.
    let mut i1 = usize::from(i0 == 0);
    let mut best_d2 = -Number::ONE;
    for (i, c) in candidates.iter().enumerate() {
        if i == i0 {
            continue;
        }
        let d = c.pos - p0;
        let d2 = d.dot(d);
        if d2 > best_d2 {
            best_d2 = d2;
            i1 = i;
        }
    }
    let p1 = candidates[i1].pos;

    // 3. Point maximizing triangle area with (p0, p1) projected onto `normal`.
    let mut i2 = 0;
    let mut best_area = -Number::ONE;
    let e01 = p1 - p0;
    for (i, c) in candidates.iter().enumerate() {
        if i == i0 || i == i1 {
            continue;
        }
        let area = e01.cross(c.pos - p0).dot(normal).abs();
        if area > best_area {
            best_area = area;
            i2 = i;
        }
    }
    let p2 = candidates[i2].pos;

    // Order (p0, p1, p2) CCW around `normal` so signed area outside each edge is consistent.
    let (a, b, c_pt) = if (p1 - p0).cross(p2 - p0).dot(normal) < Number::ZERO {
        (p0, p2, p1)
    } else {
        (p0, p1, p2)
    };

    // 4. Point maximizing quad area outside triangle (a, b, c_pt).
    let mut i3 = 0;
    let mut best_quad = -Number::ONE;
    let edges = [(a, b), (b, c_pt), (c_pt, a)];
    for (i, cand) in candidates.iter().enumerate() {
        if i == i0 || i == i1 || i == i2 {
            continue;
        }
        let mut best_edge_area = Number::ZERO;
        for (start, end) in edges {
            let signed = (end - start).cross(cand.pos - start).dot(normal);
            if -signed > best_edge_area {
                best_edge_area = -signed;
            }
        }
        if best_edge_area > best_quad {
            best_quad = best_edge_area;
            i3 = i;
        }
    }

    let indices = [i0, i1, i2, i3];
    for (slot, &idx) in indices.iter().enumerate() {
        out[slot] = candidates[idx];
    }
    // Sort the 4 kept points by feature ID for deterministic order regardless of input rotation.
    for i in 0..4 {
        for j in (i + 1)..4 {
            if out[j].feature < out[i].feature {
                out.swap(i, j);
            }
        }
    }
    (out, 4)
}

/// Closest points between two segments `[a0, a1]` and `[b0, b1]` in local coordinates.
/// Returns `(point_a, point_b, s, t)` where `s, t in [0, 1]`.
pub(super) fn closest_segment_segment(
    a0: Vector3,
    a1: Vector3,
    b0: Vector3,
    b1: Vector3,
) -> (Vector3, Vector3, Number, Number) {
    let d1 = a1 - a0;
    let d2 = b1 - b0;
    let r = a0 - b0;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);
    let eps = Number::ONE / n(1 << 20);

    let (s, t) = if a <= eps && e <= eps {
        (Number::ZERO, Number::ZERO)
    } else if a <= eps {
        (Number::ZERO, (f / e).clamp(Number::ZERO, Number::ONE))
    } else {
        let c = d1.dot(r);
        if e <= eps {
            ((-c / a).clamp(Number::ZERO, Number::ONE), Number::ZERO)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom == Number::ZERO {
                Number::ZERO
            } else {
                ((b * f - c * e) / denom).clamp(Number::ZERO, Number::ONE)
            };
            let mut t = (b * s + f) / e;
            if t < Number::ZERO {
                t = Number::ZERO;
                s = (-c / a).clamp(Number::ZERO, Number::ONE);
            } else if t > Number::ONE {
                t = Number::ONE;
                s = ((b - c) / a).clamp(Number::ZERO, Number::ONE);
            }
            (s, t)
        }
    };
    (a0 + d1 * s, b0 + d2 * t, s, t)
}

/// Clip a 1D segment `[p0, p1]` against a half-space `(p - plane_point).dot(plane_normal) <= 0`.
/// Updates `(t_min, t_max, feat_min, feat_max)` and returns `false` if clipped completely out.
pub(super) fn clip_segment_against_plane(
    p0: Vector3,
    p1: Vector3,
    plane_point: Vector3,
    plane_normal: Vector3,
    side_feat: u16,
    interval: &mut (Number, Number, u16, u16),
) -> bool {
    let d0 = (p0 - plane_point).dot(plane_normal);
    let d1 = (p1 - plane_point).dot(plane_normal);
    let (mut t_min, mut t_max, mut f_min, mut f_max) = *interval;
    let d_min = d0 + (d1 - d0) * t_min;
    let d_max = d0 + (d1 - d0) * t_max;
    if d_min > Number::ZERO && d_max > Number::ZERO {
        return false;
    }
    if d_min <= Number::ZERO && d_max <= Number::ZERO {
        return true;
    }
    let denom = d0 - d1;
    if denom == Number::ZERO {
        return d_min <= Number::ZERO;
    }
    let t = (d0 / denom).clamp(t_min, t_max);
    if d_min > Number::ZERO {
        t_min = t;
        f_min = side_feat;
    } else {
        t_max = t;
        f_max = side_feat;
    }
    if t_min > t_max {
        return false;
    }
    *interval = (t_min, t_max, f_min, f_max);
    true
}
