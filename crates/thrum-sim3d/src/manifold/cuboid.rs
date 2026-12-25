//! Cuboid-cuboid and cuboid-triangle 3D contact manifolds via local-frame SAT and clipping.
use thrum_core::profile::Number;

use super::clip::{
    CandidatePoint, ClipPoly, ClipVertex, MAX_CLIP_VERTS, clip_polygon_against_plane,
    closest_segment_segment, reduce_to_four,
};
use super::{ContactManifold, ManifoldPoint, pack_feature};
use crate::{Vector3, hull::box_axes, n};

#[derive(Clone, Copy)]
pub(super) struct LocalBox {
    pub(super) center: Vector3,
    pub(super) half_edges: [Vector3; 3],
    pub(super) axes: [Vector3; 3],
    pub(super) extents: [Number; 3],
}

impl LocalBox {
    pub(super) fn new(world_center: Vector3, half_edges: [Vector3; 3], origin: Vector3) -> Self {
        let ba = box_axes(half_edges);
        // Preserve original half-edge order for axes 0..3 when all three are non-zero.
        let mut axes = [Vector3::ZERO; 3];
        let mut extents = [Number::ZERO; 3];
        let mut valid_count = 0;
        for i in 0..3 {
            let len = half_edges[i].length();
            if len > Number::ZERO {
                axes[i] = half_edges[i] / len;
                extents[i] = len;
                valid_count += 1;
            }
        }
        if valid_count < 3 {
            for i in 0..3 {
                axes[i] = ba[i].direction;
                extents[i] = ba[i].edge.length();
            }
        }
        Self {
            center: world_center - origin,
            half_edges,
            axes,
            extents,
        }
    }

    pub(super) fn support_extent(&self, axis: Vector3) -> Number {
        self.half_edges[0].dot(axis).abs()
            + self.half_edges[1].dot(axis).abs()
            + self.half_edges[2].dot(axis).abs()
    }

    pub(super) fn face_area(&self, axis_idx: usize) -> Number {
        let a1 = (axis_idx + 1) % 3;
        let a2 = (axis_idx + 2) % 3;
        n(4) * self.extents[a1] * self.extents[a2]
    }

    /// Four CCW corners of face `(axis_idx, sign)` with their cuboid vertex IDs `0..8`.
    pub(super) fn face_quad(&self, axis_idx: usize, sign: Number) -> [(Vector3, u16); 4] {
        let a1 = (axis_idx + 1) % 3;
        let a2 = (axis_idx + 2) % 3;
        let fc = self.center + self.half_edges[axis_idx] * sign;
        let signs: [(Number, Number); 4] = if sign >= Number::ZERO {
            [
                (-Number::ONE, -Number::ONE),
                (Number::ONE, -Number::ONE),
                (Number::ONE, Number::ONE),
                (-Number::ONE, Number::ONE),
            ]
        } else {
            [
                (-Number::ONE, -Number::ONE),
                (-Number::ONE, Number::ONE),
                (Number::ONE, Number::ONE),
                (Number::ONE, -Number::ONE),
            ]
        };
        let mut out = [(Vector3::ZERO, 0_u16); 4];
        for (slot, (s1, s2)) in signs.into_iter().enumerate() {
            let pos = fc + self.half_edges[a1] * s1 + self.half_edges[a2] * s2;
            let mut vid = 0_u16;
            if sign > Number::ZERO {
                vid |= 1 << axis_idx;
            }
            if s1 > Number::ZERO {
                vid |= 1 << a1;
            }
            if s2 > Number::ZERO {
                vid |= 1 << a2;
            }
            out[slot] = (pos, vid);
        }
        out
    }

    /// Four outward side planes `(point, normal, side_idx)` of face `(axis_idx, sign)`.
    pub(super) fn face_side_planes(
        &self,
        axis_idx: usize,
        sign: Number,
    ) -> [(Vector3, Vector3); 4] {
        let a1 = (axis_idx + 1) % 3;
        let a2 = (axis_idx + 2) % 3;
        let fc = self.center + self.half_edges[axis_idx] * sign;
        [
            (fc + self.half_edges[a1], self.axes[a1]),
            (fc - self.half_edges[a1], -self.axes[a1]),
            (fc + self.half_edges[a2], self.axes[a2]),
            (fc - self.half_edges[a2], -self.axes[a2]),
        ]
    }

    /// Face `(axis_idx, sign)` whose outward normal is most anti-parallel to `ref_normal`.
    pub(super) fn incident_face(&self, ref_normal: Vector3) -> (usize, Number) {
        let mut best_axis = 0;
        let mut best_sign = Number::ONE;
        let mut best_dot = Number::literal(2.0);
        for (i, &axis) in self.axes.iter().enumerate() {
            let d = axis.dot(ref_normal);
            if d < best_dot {
                best_dot = d;
                best_axis = i;
                best_sign = Number::ONE;
            }
            if -d < best_dot {
                best_dot = -d;
                best_axis = i;
                best_sign = -Number::ONE;
            }
        }
        (best_axis, best_sign)
    }

    /// Support edge parallel to `axis_idx` in direction `dir`, returning `(p0, p1, edge_id)`.
    pub(super) fn support_edge(&self, axis_idx: usize, dir: Vector3) -> (Vector3, Vector3, u16) {
        let a1 = (axis_idx + 1) % 3;
        let a2 = (axis_idx + 2) % 3;
        let s1 = if dir.dot(self.axes[a1]) >= Number::ZERO {
            Number::ONE
        } else {
            -Number::ONE
        };
        let s2 = if dir.dot(self.axes[a2]) >= Number::ZERO {
            Number::ONE
        } else {
            -Number::ONE
        };
        let mid = self.center + self.half_edges[a1] * s1 + self.half_edges[a2] * s2;
        let b1 = u16::from(s1 > Number::ZERO);
        let b2 = u16::from(s2 > Number::ZERO);
        let edge_id = (u16::try_from(axis_idx).expect("axis") << 2) | b1 | (b2 << 1);
        (
            mid - self.half_edges[axis_idx],
            mid + self.half_edges[axis_idx],
            edge_id,
        )
    }
}

fn face_id(axis_idx: usize, sign: Number) -> u16 {
    u16::try_from(axis_idx).expect("axis") * 2 + u16::from(sign > Number::ZERO)
}

#[derive(Clone, Copy)]
enum BoxAxisWin {
    FaceA { axis: usize, sign: Number },
    FaceB { axis: usize, sign: Number },
    EdgeEdge { edge_a: usize, edge_b: usize },
}

pub(super) fn cuboid_cuboid(
    center_a: Vector3,
    half_edges_a: [Vector3; 3],
    center_b: Vector3,
    half_edges_b: [Vector3; 3],
    margin: Number,
) -> ContactManifold {
    let half = Number::ONE / n(2);
    let origin = (center_a + center_b) * half;
    let a = LocalBox::new(center_a, half_edges_a, origin);
    let b = LocalBox::new(center_b, half_edges_b, origin);
    let delta = b.center - a.center;

    let mut best_face_sep = -Number::literal(1.0e30);
    let mut best_face_area = -Number::ONE;
    let mut best_face_normal = Vector3::AXES[0];
    let mut best_face_win = BoxAxisWin::FaceA {
        axis: 0,
        sign: Number::ONE,
    };
    let tie_eps = Number::ONE / n(1 << 14);

    // 3 face axes of A.
    for i in 0..3 {
        let sign = if delta.dot(a.axes[i]) >= Number::ZERO {
            Number::ONE
        } else {
            -Number::ONE
        };
        let axis = a.axes[i] * sign;
        let sep = delta.dot(axis) - (a.extents[i] + b.support_extent(axis));
        if sep > margin {
            return ContactManifold::default();
        }
        let area = a.face_area(i);
        if sep > best_face_sep + tie_eps
            || ((sep - best_face_sep).abs() <= tie_eps && area > best_face_area)
        {
            best_face_sep = sep;
            best_face_area = area;
            best_face_normal = axis;
            best_face_win = BoxAxisWin::FaceA { axis: i, sign };
        }
    }

    // 3 face axes of B.
    for j in 0..3 {
        let sign = if delta.dot(b.axes[j]) >= Number::ZERO {
            Number::ONE
        } else {
            -Number::ONE
        };
        let axis = b.axes[j] * sign;
        let sep = delta.dot(axis) - (a.support_extent(axis) + b.extents[j]);
        if sep > margin {
            return ContactManifold::default();
        }
        let area = b.face_area(j);
        if sep > best_face_sep + tie_eps
            || ((sep - best_face_sep).abs() <= tie_eps && area > best_face_area)
        {
            best_face_sep = sep;
            best_face_area = area;
            best_face_normal = axis;
            best_face_win = BoxAxisWin::FaceB {
                axis: j,
                sign: -sign,
            };
        }
    }

    // 9 edge-edge cross axes.
    let mut best_edge_sep = -Number::literal(1.0e30);
    let mut best_edge_normal = Vector3::AXES[0];
    let mut best_edge_win = BoxAxisWin::EdgeEdge {
        edge_a: 0,
        edge_b: 0,
    };
    let parallel_eps = Number::ONE / n(1 << 10);

    for i in 0..3 {
        for j in 0..3 {
            let cross = a.axes[i].cross(b.axes[j]);
            let len = cross.length();
            if len <= parallel_eps {
                continue;
            }
            let mut axis = cross / len;
            if delta.dot(axis) < Number::ZERO {
                axis = -axis;
            }
            let sep = delta.dot(axis) - (a.support_extent(axis) + b.support_extent(axis));
            if sep > margin {
                return ContactManifold::default();
            }
            if sep > best_edge_sep {
                best_edge_sep = sep;
                best_edge_normal = axis;
                best_edge_win = BoxAxisWin::EdgeEdge {
                    edge_a: i,
                    edge_b: j,
                };
            }
        }
    }

    // Prefer face axes over edge-edge axes on near ties for stable flat/edge resting.
    let edge_bias = Number::literal(0.002);
    let (win, normal, win_sep) = if best_edge_sep > best_face_sep + edge_bias {
        (best_edge_win, best_edge_normal, best_edge_sep)
    } else {
        (best_face_win, best_face_normal, best_face_sep)
    };

    match win {
        BoxAxisWin::FaceA { axis, sign } => build_box_face_manifold(
            &a,
            &b,
            &FaceManifoldRef {
                ref_is_a: true,
                ref_axis: axis,
                ref_sign: sign,
                normal_a_to_b: normal,
                origin,
                margin,
            },
        ),
        BoxAxisWin::FaceB { axis, sign } => build_box_face_manifold(
            &b,
            &a,
            &FaceManifoldRef {
                ref_is_a: false,
                ref_axis: axis,
                ref_sign: sign,
                normal_a_to_b: normal,
                origin,
                margin,
            },
        ),
        BoxAxisWin::EdgeEdge { edge_a, edge_b } => {
            let (a0, a1, ea_id) = a.support_edge(edge_a, normal);
            let (b0, b1, eb_id) = b.support_edge(edge_b, -normal);
            let (pa, pb, _, _) = closest_segment_segment(a0, a1, b0, b1);
            let mid = (pa + pb) * half;
            let mut m = ContactManifold {
                normal,
                count: 1,
                points: [ManifoldPoint::default(); 4],
            };
            m.points[0] = ManifoldPoint {
                point: origin + mid,
                separation: win_sep,
                feature: pack_feature(2, ea_id, eb_id),
            };
            m
        }
    }
}

struct FaceManifoldRef {
    ref_is_a: bool,
    ref_axis: usize,
    ref_sign: Number,
    normal_a_to_b: Vector3,
    origin: Vector3,
    margin: Number,
}

fn build_box_face_manifold(
    ref_box: &LocalBox,
    inc_box: &LocalBox,
    ctx: &FaceManifoldRef,
) -> ContactManifold {
    let FaceManifoldRef {
        ref_is_a,
        ref_axis,
        ref_sign,
        normal_a_to_b,
        origin,
        margin,
    } = *ctx;
    let ref_normal = ref_box.axes[ref_axis] * ref_sign;
    let ref_face_center = ref_box.center + ref_box.half_edges[ref_axis] * ref_sign;
    let ref_fid = face_id(ref_axis, ref_sign);

    let (inc_axis, inc_sign) = inc_box.incident_face(ref_normal);
    let quad = inc_box.face_quad(inc_axis, inc_sign);
    let mut poly = ClipPoly::<MAX_CLIP_VERTS>::new();
    for (pos, vid) in quad {
        let (feat_a, feat_b) = if ref_is_a {
            (ref_fid, vid)
        } else {
            (vid, ref_fid)
        };
        poly.push(ClipVertex {
            pos,
            feat_a,
            feat_b,
        });
    }

    let side_planes = ref_box.face_side_planes(ref_axis, ref_sign);
    for (side_idx, (plane_pt, plane_n)) in side_planes.into_iter().enumerate() {
        let ref_edge_feat = 16 + ref_fid * 4 + u16::try_from(side_idx).expect("side");
        poly = clip_polygon_against_plane(&poly, plane_pt, plane_n, ref_is_a, ref_edge_feat);
        if poly.count == 0 {
            return ContactManifold::default();
        }
    }

    let half = Number::ONE / n(2);
    let mut candidates = [CandidatePoint::default(); MAX_CLIP_VERTS];
    let mut cand_count = 0;
    for &v in &poly.verts[..poly.count] {
        let sep = (v.pos - ref_face_center).dot(ref_normal);
        if sep <= margin {
            let mid = v.pos - ref_normal * (sep * half);
            candidates[cand_count] = CandidatePoint {
                pos: mid,
                separation: sep,
                feature: pack_feature(1, v.feat_a, v.feat_b),
            };
            cand_count += 1;
        }
    }
    if cand_count == 0 {
        return ContactManifold::default();
    }
    let (reduced, count) = reduce_to_four(&candidates[..cand_count], ref_normal);
    let mut manifold = ContactManifold {
        normal: normal_a_to_b,
        count: u8::try_from(count).expect("four"),
        points: [ManifoldPoint::default(); 4],
    };
    for (dst, src) in manifold.points[..count].iter_mut().zip(&reduced[..count]) {
        *dst = ManifoldPoint {
            point: origin + src.pos,
            separation: src.separation,
            feature: src.feature,
        };
    }
    manifold
}

#[derive(Clone, Copy)]
enum TriAxisWin {
    TriFace,
    BoxFace { axis: usize, sign: Number },
    EdgeEdge { box_axis: usize, tri_edge: usize },
}

fn project_triangle(corners: [Vector3; 3], axis: Vector3) -> (Number, Number) {
    let p0 = corners[0].dot(axis);
    let p1 = corners[1].dot(axis);
    let p2 = corners[2].dot(axis);
    (p0.min(p1).min(p2), p0.max(p1).max(p2))
}

fn orient_box_tri_axis(a: &LocalBox, corners: [Vector3; 3], axis: Vector3) -> (Vector3, Number) {
    let box_c = a.center.dot(axis);
    let box_e = a.support_extent(axis);
    let (box_min, box_max) = (box_c - box_e, box_c + box_e);
    let (tri_min, tri_max) = project_triangle(corners, axis);
    // +axis points from Cuboid toward Triangle -> separation = tri_min - box_max
    let sep_pos = tri_min - box_max;
    // -axis points from Cuboid toward Triangle -> separation = box_min - tri_max
    let sep_neg = box_min - tri_max;
    if sep_pos >= sep_neg {
        (axis, sep_pos)
    } else {
        (-axis, sep_neg)
    }
}

pub(super) fn cuboid_triangle(
    center_a: Vector3,
    half_edges_a: [Vector3; 3],
    world_corners: [Vector3; 3],
    margin: Number,
) -> ContactManifold {
    let half = Number::ONE / n(2);
    let tri_min = Vector3::new(
        world_corners[0]
            .x
            .min(world_corners[1].x)
            .min(world_corners[2].x),
        world_corners[0]
            .y
            .min(world_corners[1].y)
            .min(world_corners[2].y),
        world_corners[0]
            .z
            .min(world_corners[1].z)
            .min(world_corners[2].z),
    );
    let tri_max = Vector3::new(
        world_corners[0]
            .x
            .max(world_corners[1].x)
            .max(world_corners[2].x),
        world_corners[0]
            .y
            .max(world_corners[1].y)
            .max(world_corners[2].y),
        world_corners[0]
            .z
            .max(world_corners[1].z)
            .max(world_corners[2].z),
    );
    let tri_ref = (tri_min + tri_max) * half;
    let origin = (center_a + tri_ref) * half;

    let a = LocalBox::new(center_a, half_edges_a, origin);
    let t = world_corners.map(|c| c - origin);
    let tri_edges = [t[1] - t[0], t[2] - t[1], t[0] - t[2]];
    let Some(tri_n) = tri_edges[0].cross(t[2] - t[0]).unit() else {
        return ContactManifold::default();
    };

    let tie_eps = Number::ONE / n(1 << 14);

    // 1. Triangle face normal (preferred on tie with box faces).
    let (mut best_face_normal, mut best_face_sep) = orient_box_tri_axis(&a, t, tri_n);
    if best_face_sep > margin {
        return ContactManifold::default();
    }
    let mut best_face_win = TriAxisWin::TriFace;

    // 2. 3 cuboid face axes.
    for i in 0..3 {
        let (axis, sep) = orient_box_tri_axis(&a, t, a.axes[i]);
        if sep > margin {
            return ContactManifold::default();
        }
        if sep > best_face_sep + tie_eps {
            let sign = if axis.dot(a.axes[i]) >= Number::ZERO {
                Number::ONE
            } else {
                -Number::ONE
            };
            best_face_sep = sep;
            best_face_normal = axis;
            best_face_win = TriAxisWin::BoxFace { axis: i, sign };
        }
    }

    // 3. 9 edge-edge cross axes.
    let mut best_edge_sep = -Number::literal(1.0e30);
    let mut best_edge_normal = Vector3::AXES[0];
    let mut best_edge_win = TriAxisWin::EdgeEdge {
        box_axis: 0,
        tri_edge: 0,
    };
    let parallel_eps = Number::ONE / n(1 << 10);

    for i in 0..3 {
        for (j, &edge) in tri_edges.iter().enumerate() {
            let Some(edge_u) = edge.unit() else {
                continue;
            };
            let cross = a.axes[i].cross(edge_u);
            let len = cross.length();
            if len <= parallel_eps {
                continue;
            }
            let (axis, sep) = orient_box_tri_axis(&a, t, cross / len);
            if sep > margin {
                return ContactManifold::default();
            }
            if sep > best_edge_sep {
                best_edge_sep = sep;
                best_edge_normal = axis;
                best_edge_win = TriAxisWin::EdgeEdge {
                    box_axis: i,
                    tri_edge: j,
                };
            }
        }
    }

    let edge_bias = Number::literal(0.002);
    let (win, normal, win_sep) = if best_edge_sep > best_face_sep + edge_bias {
        (best_edge_win, best_edge_normal, best_edge_sep)
    } else {
        (best_face_win, best_face_normal, best_face_sep)
    };

    match win {
        TriAxisWin::TriFace => build_tri_ref_manifold(&a, t, normal, origin, margin),
        TriAxisWin::BoxFace { axis, sign } => {
            build_box_ref_tri_manifold(&a, t, axis, sign, normal, origin, margin)
        }
        TriAxisWin::EdgeEdge { box_axis, tri_edge } => {
            let (a0, a1, ea_id) = a.support_edge(box_axis, normal);
            let b0 = t[tri_edge];
            let b1 = t[(tri_edge + 1) % 3];
            let (pa, pb, _, _) = closest_segment_segment(a0, a1, b0, b1);
            let mid = (pa + pb) * half;
            let mut m = ContactManifold {
                normal,
                count: 1,
                points: [ManifoldPoint::default(); 4],
            };
            m.points[0] = ManifoldPoint {
                point: origin + mid,
                separation: win_sep,
                feature: pack_feature(2, ea_id, u16::try_from(tri_edge).expect("edge")),
            };
            m
        }
    }
}

fn build_tri_ref_manifold(
    a: &LocalBox,
    t: [Vector3; 3],
    normal_a_to_b: Vector3,
    origin: Vector3,
    margin: Number,
) -> ContactManifold {
    // Outward normal from triangle toward cuboid is -normal_a_to_b.
    let ref_normal = -normal_a_to_b;
    let (inc_axis, inc_sign) = a.incident_face(ref_normal);
    let quad = a.face_quad(inc_axis, inc_sign);
    let mut poly = ClipPoly::<MAX_CLIP_VERTS>::new();
    for (pos, vid) in quad {
        poly.push(ClipVertex {
            pos,
            feat_a: vid,
            feat_b: 6, // triangle face feature
        });
    }

    // Clip against the 3 triangle edge planes (outward normal = edge × ref_normal if CCW around ref_normal).
    let tri_winding = (t[1] - t[0]).cross(t[2] - t[0]).dot(ref_normal);
    let winding_sign = if tri_winding >= Number::ZERO {
        Number::ONE
    } else {
        -Number::ONE
    };
    for e_idx in 0..3 {
        let start = t[e_idx];
        let end = t[(e_idx + 1) % 3];
        let Some(out_n) = ((end - start).cross(ref_normal) * winding_sign).unit() else {
            continue;
        };
        let ref_edge_feat = 16 + u16::try_from(e_idx).expect("edge");
        poly = clip_polygon_against_plane(&poly, start, out_n, false, ref_edge_feat);
        if poly.count == 0 {
            return ContactManifold::default();
        }
    }

    let half = Number::ONE / n(2);
    let mut candidates = [CandidatePoint::default(); MAX_CLIP_VERTS];
    let mut cand_count = 0;
    for &v in &poly.verts[..poly.count] {
        let sep = (v.pos - t[0]).dot(ref_normal);
        if sep <= margin {
            let mid = v.pos - ref_normal * (sep * half);
            candidates[cand_count] = CandidatePoint {
                pos: mid,
                separation: sep,
                feature: pack_feature(1, v.feat_a, v.feat_b),
            };
            cand_count += 1;
        }
    }
    if cand_count == 0 {
        return ContactManifold::default();
    }
    let (reduced, count) = reduce_to_four(&candidates[..cand_count], ref_normal);
    let mut manifold = ContactManifold {
        normal: normal_a_to_b,
        count: u8::try_from(count).expect("four"),
        points: [ManifoldPoint::default(); 4],
    };
    for (dst, src) in manifold.points[..count].iter_mut().zip(&reduced[..count]) {
        *dst = ManifoldPoint {
            point: origin + src.pos,
            separation: src.separation,
            feature: src.feature,
        };
    }
    manifold
}

fn build_box_ref_tri_manifold(
    a: &LocalBox,
    t: [Vector3; 3],
    ref_axis: usize,
    ref_sign: Number,
    normal_a_to_b: Vector3,
    origin: Vector3,
    margin: Number,
) -> ContactManifold {
    let ref_normal = a.axes[ref_axis] * ref_sign;
    let ref_face_center = a.center + a.half_edges[ref_axis] * ref_sign;
    let ref_fid = face_id(ref_axis, ref_sign);

    let mut poly = ClipPoly::<MAX_CLIP_VERTS>::new();
    for (idx, &corner) in t.iter().enumerate() {
        poly.push(ClipVertex {
            pos: corner,
            feat_a: ref_fid,
            feat_b: u16::try_from(idx).expect("corner"),
        });
    }

    let side_planes = a.face_side_planes(ref_axis, ref_sign);
    for (side_idx, (plane_pt, plane_n)) in side_planes.into_iter().enumerate() {
        let ref_edge_feat = 16 + ref_fid * 4 + u16::try_from(side_idx).expect("side");
        poly = clip_polygon_against_plane(&poly, plane_pt, plane_n, true, ref_edge_feat);
        if poly.count == 0 {
            return ContactManifold::default();
        }
    }

    let half = Number::ONE / n(2);
    let mut candidates = [CandidatePoint::default(); MAX_CLIP_VERTS];
    let mut cand_count = 0;
    for &v in &poly.verts[..poly.count] {
        let sep = (v.pos - ref_face_center).dot(ref_normal);
        if sep <= margin {
            let mid = v.pos - ref_normal * (sep * half);
            candidates[cand_count] = CandidatePoint {
                pos: mid,
                separation: sep,
                feature: pack_feature(1, v.feat_a, v.feat_b),
            };
            cand_count += 1;
        }
    }
    if cand_count == 0 {
        return ContactManifold::default();
    }
    let (reduced, count) = reduce_to_four(&candidates[..cand_count], ref_normal);
    let mut manifold = ContactManifold {
        normal: normal_a_to_b,
        count: u8::try_from(count).expect("four"),
        points: [ManifoldPoint::default(); 4],
    };
    for (dst, src) in manifold.points[..count].iter_mut().zip(&reduced[..count]) {
        *dst = ManifoldPoint {
            point: origin + src.pos,
            separation: src.separation,
            feature: src.feature,
        };
    }
    manifold
}
