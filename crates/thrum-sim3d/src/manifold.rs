//! Local-frame 3D contact manifolds with deterministic feature identities.
//!
//! Added under ruling 2 of track 15 for `DYNAMICS-3D` without modifying any existing
//! `SIM-3D` public item, query order or retained vector.

mod clip;
mod cuboid;
mod face;
mod solid;

use thrum_core::profile::{Number, StateEncode};

use crate::{
    QueryError, Shape, Vector3,
    hull::{closest_on_segment, perpendicular},
    n,
    pair::pair,
    tree::Bounds,
};

pub use self::face::face_contact_manifold;
use self::{
    clip::{clip_segment_against_plane, closest_segment_segment},
    cuboid::{LocalBox, cuboid_cuboid, cuboid_triangle},
    solid::{line_solid, solid_solid},
};

/// One contact point in a 3D [`ContactManifold`] between two shapes `A` and `B`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ManifoldPoint {
    /// World-space contact point on the interface between `A` and `B`.
    pub point: Vector3,
    /// Signed separation along [`ContactManifold::normal`]: negative when overlapping,
    /// positive when separated within the requested margin.
    pub separation: Number,
    /// Deterministic feature identity matching the same geometric contact across ticks.
    pub feature: u32,
}

/// Up to four contact points between two shapes `A` and `B`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ContactManifold {
    /// Outward unit normal pointing from `A` toward `B`, or zero when empty.
    pub normal: Vector3,
    /// Number of valid points in [`Self::points`], from `0` to `4`.
    pub count: u8,
    /// Contact points occupying `..usize::from(self.count)`.
    pub points: [ManifoldPoint; 4],
}

impl ContactManifold {
    /// Active contact points.
    #[must_use]
    pub fn points(&self) -> &[ManifoldPoint] {
        &self.points[..usize::from(self.count)]
    }

    /// The same contact with its two shapes named the other way round.
    #[must_use]
    pub fn flipped(self) -> Self {
        flip_manifold(self)
    }

    /// Whether no contact point lies within the requested margin.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

pub(super) fn pack_feature(tag: u8, feat_a: u16, feat_b: u16) -> u32 {
    (u32::from(tag & 0x0F) << 28) | (u32::from(feat_a & 0x3FFF) << 14) | u32::from(feat_b & 0x3FFF)
}

fn swap_feature(feature: u32) -> u32 {
    let tag = feature >> 28;
    let a = (feature >> 14) & 0x3FFF;
    let b = feature & 0x3FFF;
    (tag << 28) | (b << 14) | a
}

fn flip_manifold(mut m: ContactManifold) -> ContactManifold {
    if m.count == 0 {
        return m;
    }
    m.normal = -m.normal;
    for pt in &mut m.points[..usize::from(m.count)] {
        pt.feature = swap_feature(pt.feature);
    }
    m
}

fn shape_rank(shape: Shape) -> u8 {
    match shape {
        Shape::Sphere { .. } => 0,
        Shape::Capsule { .. } => 1,
        Shape::Cuboid { .. } => 2,
        Shape::Hull { .. } => 3,
        Shape::Triangle { .. } => 4,
    }
}

/// Compute a local-frame 3D contact manifold between `first` (`A`) and `second` (`B`)
/// within `margin >= 0`.
///
/// The returned normal points from `first` toward `second`. Shapes separated by more than
/// `margin` return an empty manifold.
///
/// # Errors
/// Returns [`QueryError`] when either shape is invalid or out of domain, when both shapes
/// are triangles, or when `margin` is negative or not finite.
pub fn contact_manifold(
    first: Shape,
    second: Shape,
    margin: Number,
) -> Result<ContactManifold, QueryError> {
    first.validate()?;
    second.validate()?;
    if !margin.is_finite() {
        return Err(QueryError::NonFinite);
    }
    if margin < Number::ZERO {
        return Err(QueryError::MoveDistanceNegative);
    }
    if matches!(
        (first, second),
        (Shape::Triangle { .. }, Shape::Triangle { .. })
    ) {
        return Err(QueryError::TriangleMover);
    }
    if !Bounds::shape(first)
        .widen(margin)
        .padded()
        .reaches(Bounds::shape(second))
    {
        return Ok(ContactManifold::default());
    }
    if shape_rank(first) > shape_rank(second) {
        return Ok(flip_manifold(compute_ordered(second, first, margin)));
    }
    if shape_rank(first) == shape_rank(second) && !leads(first, second) {
        return Ok(flip_manifold(compute_ordered(second, first, margin)));
    }
    Ok(compute_ordered(first, second, margin))
}

/// Which of two shapes of one kind the routines below take first, whatever order the caller
/// gave them in, so a tie between their faces or ends goes the same way both times.
///
/// The choice follows where the shapes lie along one fixed direction, which keeps a stacked or
/// side-by-side pair in the same order from tick to tick. The direction leans away from every
/// axis and face diagonal because pairs most often line up along those.
fn leads(first: Shape, second: Shape) -> bool {
    let lean = |v: Vector3| v.x * n(3) + v.y * n(7) + v.z * n(5);
    let middle = |shape: Shape| match shape {
        Shape::Capsule { ends, .. } => (ends[0] + ends[1]) * (Number::ONE / n(2)),
        _ => shape.reference(),
    };
    let along = lean(middle(second) - middle(first));
    if along != Number::ZERO {
        return along > Number::ZERO;
    }
    let key = |shape: Shape| match shape {
        Shape::Sphere { radius, .. } => [radius, Number::ZERO, Number::ZERO],
        Shape::Capsule { ends, radius } => [radius, lean(ends[1] - ends[0]), Number::ZERO],
        Shape::Cuboid { half_edges, .. } => half_edges.map(lean),
        Shape::Hull { axes, .. } => axes.map(lean),
        Shape::Triangle { .. } => [Number::ZERO; 3],
    };
    let (a, b) = (key(first), key(second));
    for (a, b) in a.into_iter().zip(b) {
        if a != b {
            return a < b;
        }
    }
    true
}

fn compute_ordered(first: Shape, second: Shape, margin: Number) -> ContactManifold {
    match (first, second) {
        (
            Shape::Sphere {
                center: ca,
                radius: ra,
            },
            Shape::Sphere {
                center: cb,
                radius: rb,
            },
        ) => sphere_sphere(ca, ra, cb, rb, margin),
        (
            Shape::Sphere {
                center: cs,
                radius: rs,
            },
            Shape::Capsule { ends, radius: rc },
        ) => sphere_capsule(cs, rs, ends, rc, margin),
        (
            Shape::Sphere {
                center: cs,
                radius: rs,
            },
            Shape::Cuboid { center, half_edges },
        ) => sphere_cuboid(cs, rs, center, half_edges, margin),
        (
            Shape::Sphere {
                center: cs,
                radius: rs,
            },
            Shape::Triangle { corners },
        ) => sphere_triangle(cs, rs, corners, margin),
        (
            Shape::Capsule {
                ends: ea,
                radius: ra,
            },
            Shape::Capsule {
                ends: eb,
                radius: rb,
            },
        ) => capsule_capsule(ea, ra, eb, rb, margin),
        (Shape::Capsule { ends, radius }, Shape::Cuboid { center, half_edges }) => {
            capsule_cuboid(first, second, ends, radius, center, half_edges, margin)
        }
        (Shape::Capsule { ends, radius }, Shape::Triangle { corners }) => {
            capsule_triangle(first, second, ends, radius, corners, margin)
        }
        (
            Shape::Cuboid {
                center: ca,
                half_edges: ea,
            },
            Shape::Cuboid {
                center: cb,
                half_edges: eb,
            },
        ) => cuboid_cuboid(ca, ea, cb, eb, margin),
        (Shape::Cuboid { center, half_edges }, Shape::Triangle { corners }) => {
            cuboid_triangle(center, half_edges, corners, margin)
        }
        (Shape::Sphere { .. } | Shape::Capsule { .. }, Shape::Hull { .. }) => {
            line_solid(first, second, margin)
        }
        (_, Shape::Hull { .. }) | (Shape::Hull { .. }, _) => solid_solid(first, second, margin),
        _ => ContactManifold::default(),
    }
}

fn single_point_manifold(
    normal: Vector3,
    point: Vector3,
    separation: Number,
    feature: u32,
) -> ContactManifold {
    let mut m = ContactManifold {
        normal,
        count: 1,
        points: [ManifoldPoint::default(); 4],
    };
    m.points[0] = ManifoldPoint {
        point,
        separation,
        feature,
    };
    m
}

fn sphere_sphere(
    ca: Vector3,
    ra: Number,
    cb: Vector3,
    rb: Number,
    margin: Number,
) -> ContactManifold {
    let half = Number::ONE / n(2);
    let origin = (ca + cb) * half;
    let la = ca - origin;
    let lb = cb - origin;
    let delta = lb - la;
    let dist = delta.length();
    let sep = dist - (ra + rb);
    if sep > margin {
        return ContactManifold::default();
    }
    let normal = if dist > Number::ZERO {
        delta / dist
    } else {
        Vector3::AXES[0]
    };
    let point = origin + (la + normal * (ra + sep * half));
    single_point_manifold(normal, point, sep, pack_feature(0, 0, 0))
}

fn sphere_capsule(
    cs: Vector3,
    rs: Number,
    ends: [Vector3; 2],
    rc: Number,
    margin: Number,
) -> ContactManifold {
    let half = Number::ONE / n(2);
    let cap_mid = (ends[0] + ends[1]) * half;
    let origin = (cs + cap_mid) * half;
    let ls = cs - origin;
    let l0 = ends[0] - origin;
    let l1 = ends[1] - origin;
    let closest = closest_on_segment([l0, l1], ls);
    let delta = closest - ls;
    let dist = delta.length();
    let sep = dist - (rs + rc);
    if sep > margin {
        return ContactManifold::default();
    }
    let normal = if dist > Number::ZERO {
        delta / dist
    } else {
        (l1 - l0).unit().map_or(Vector3::AXES[0], perpendicular)
    };
    let cap_feat = if closest == l0 {
        0
    } else if closest == l1 {
        1
    } else {
        2
    };
    let point = origin + (ls + normal * (rs + sep * half));
    single_point_manifold(normal, point, sep, pack_feature(0, 0, cap_feat))
}

fn sphere_cuboid(
    cs: Vector3,
    rs: Number,
    center: Vector3,
    half_edges: [Vector3; 3],
    margin: Number,
) -> ContactManifold {
    let half = Number::ONE / n(2);
    let origin = (cs + center) * half;
    let ls = cs - origin;
    let b = LocalBox::new(center, half_edges, origin);
    let rel = ls - b.center;

    let mut clamped = [Number::ZERO; 3];
    let mut local_coords = [Number::ZERO; 3];
    let mut inside = true;
    let mut feat_mask = 0_u16;
    for i in 0..3 {
        let proj = rel.dot(b.axes[i]);
        local_coords[i] = proj;
        let ext = b.extents[i];
        if proj < -ext {
            clamped[i] = -ext;
            inside = false;
            feat_mask |= 1 << (i * 2);
        } else if proj > ext {
            clamped[i] = ext;
            inside = false;
            feat_mask |= 1 << (i * 2 + 1);
        } else {
            clamped[i] = proj;
        }
    }

    if !inside {
        let closest =
            b.center + b.axes[0] * clamped[0] + b.axes[1] * clamped[1] + b.axes[2] * clamped[2];
        let delta = closest - ls;
        let dist = delta.length();
        let sep = dist - rs;
        if sep > margin {
            return ContactManifold::default();
        }
        let normal = if dist > Number::ZERO {
            delta / dist
        } else {
            Vector3::AXES[0]
        };
        let point = origin + (ls + normal * (rs + sep * half));
        return single_point_manifold(normal, point, sep, pack_feature(0, 0, feat_mask));
    }

    // Sphere centre is inside the cuboid: exit along the shallowest face.
    let mut best_axis = 0;
    let mut best_dist = b.extents[0] - local_coords[0].abs();
    for (i, (&ext, &coord)) in b.extents.iter().zip(&local_coords).enumerate().skip(1) {
        let d = ext - coord.abs();
        if d < best_dist {
            best_dist = d;
            best_axis = i;
        }
    }
    let sign = if local_coords[best_axis] >= Number::ZERO {
        Number::ONE
    } else {
        -Number::ONE
    };
    // Outward from cuboid face is `sign * axes[best_axis]`, so Sphere -> Cuboid is opposite.
    let normal = -(b.axes[best_axis] * sign);
    let sep = -(best_dist + rs);
    let point = origin + (ls + normal * (rs + sep * half));
    let fid = u16::try_from(best_axis).expect("axis") * 2 + u16::from(sign > Number::ZERO);
    single_point_manifold(normal, point, sep, pack_feature(0, 0, 64 + fid))
}

fn closest_point_on_tri(t: [Vector3; 3], p: Vector3) -> (Vector3, u16) {
    let ab = t[1] - t[0];
    let ac = t[2] - t[0];
    let ap = p - t[0];
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= Number::ZERO && d2 <= Number::ZERO {
        return (t[0], 0);
    }

    let bp = p - t[1];
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= Number::ZERO && d4 <= d3 {
        return (t[1], 1);
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= Number::ZERO && d1 >= Number::ZERO && d3 <= Number::ZERO {
        let v = d1 / (d1 - d3);
        return (t[0] + ab * v, 3);
    }

    let cp = p - t[2];
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= Number::ZERO && d5 <= d6 {
        return (t[2], 2);
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= Number::ZERO && d2 >= Number::ZERO && d6 <= Number::ZERO {
        let w = d2 / (d2 - d6);
        return (t[0] + ac * w, 5);
    }

    let va = d3 * d6 - d5 * d4;
    if va <= Number::ZERO && (d4 - d3) >= Number::ZERO && (d5 - d6) >= Number::ZERO {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (t[1] + (t[2] - t[1]) * w, 4);
    }

    let denom = va + vb + vc;
    if denom == Number::ZERO {
        return (t[0], 0);
    }
    let inv = Number::ONE / denom;
    let v = vb * inv;
    let w = vc * inv;
    (t[0] + ab * v + ac * w, 6)
}

fn sphere_triangle(
    cs: Vector3,
    rs: Number,
    corners: [Vector3; 3],
    margin: Number,
) -> ContactManifold {
    let half = Number::ONE / n(2);
    let tri_min = Vector3::new(
        corners[0].x.min(corners[1].x).min(corners[2].x),
        corners[0].y.min(corners[1].y).min(corners[2].y),
        corners[0].z.min(corners[1].z).min(corners[2].z),
    );
    let tri_max = Vector3::new(
        corners[0].x.max(corners[1].x).max(corners[2].x),
        corners[0].y.max(corners[1].y).max(corners[2].y),
        corners[0].z.max(corners[1].z).max(corners[2].z),
    );
    let origin = (cs + (tri_min + tri_max) * half) * half;
    let ls = cs - origin;
    let t = corners.map(|c| c - origin);

    let (closest, tri_feat) = closest_point_on_tri(t, ls);
    let delta = closest - ls;
    let dist = delta.length();
    let sep = dist - rs;
    if sep > margin {
        return ContactManifold::default();
    }
    let normal = if dist > Number::ZERO {
        delta / dist
    } else {
        (t[1] - t[0])
            .cross(t[2] - t[0])
            .unit()
            .map_or(Vector3::AXES[0], |n_tri| -n_tri)
    };
    let point = origin + (ls + normal * (rs + sep * half));
    single_point_manifold(normal, point, sep, pack_feature(0, 0, tri_feat))
}

fn capsule_capsule(
    ea: [Vector3; 2],
    ra: Number,
    eb: [Vector3; 2],
    rb: Number,
    margin: Number,
) -> ContactManifold {
    let half = Number::ONE / n(2);
    let mid_a = (ea[0] + ea[1]) * half;
    let mid_b = (eb[0] + eb[1]) * half;
    let origin = (mid_a + mid_b) * half;
    let a0 = ea[0] - origin;
    let a1 = ea[1] - origin;
    let b0 = eb[0] - origin;
    let b1 = eb[1] - origin;

    let (pa, pb, s, t) = closest_segment_segment(a0, a1, b0, b1);
    let delta = pb - pa;
    let dist = delta.length();
    let sep = dist - (ra + rb);
    if sep > margin {
        return ContactManifold::default();
    }
    let normal = if dist > Number::ZERO {
        delta / dist
    } else {
        (a1 - a0)
            .unit()
            .or_else(|| (b1 - b0).unit())
            .map_or(Vector3::AXES[0], perpendicular)
    };

    // Parallel capsules: emit two symmetric points along the projected overlap interval
    // so side-by-side impacts and rests do not apply an off-centre torque.
    let seg_a = a1 - a0;
    let seg_b = b1 - b0;
    let len_a = seg_a.length();
    let len_b = seg_b.length();
    if len_a > Number::literal(1.0e-4) && len_b > Number::literal(1.0e-4) {
        let dir_a = seg_a / len_a;
        let dir_b = seg_b / len_b;
        if dir_a.dot(dir_b).abs() > Number::literal(0.995) {
            let p_b0 = (b0 - a0).dot(dir_a);
            let p_b1 = (b1 - a0).dot(dir_a);
            let b_lo = p_b0.min(p_b1);
            let b_hi = p_b0.max(p_b1);
            let ov_lo = Number::ZERO.max(b_lo);
            let ov_hi = len_a.min(b_hi);
            if ov_hi - ov_lo > Number::literal(1.0e-4) {
                let mut m = ContactManifold {
                    normal,
                    count: 0,
                    points: [ManifoldPoint::default(); 4],
                };
                for (slot, along) in [ov_lo, ov_hi].into_iter().enumerate() {
                    let pt_a = a0 + dir_a * along;
                    let pt_b = closest_on_segment([b0, b1], pt_a);
                    let d_end = pt_b - pt_a;
                    let sep_end = d_end.length() - (ra + rb);
                    if sep_end <= margin {
                        let pt = origin + (pt_a + normal * (ra + sep_end * half));
                        let f = u16::try_from(slot).expect("slot");
                        m.points[usize::from(m.count)] = ManifoldPoint {
                            point: pt,
                            separation: sep_end,
                            feature: pack_feature(3, f, f),
                        };
                        m.count += 1;
                    }
                }
                if m.count > 0 {
                    return m;
                }
            }
        }
    }

    let feat_a = if s == Number::ZERO {
        0
    } else if s == Number::ONE {
        1
    } else {
        2
    };
    let feat_b = if t == Number::ZERO {
        0
    } else if t == Number::ONE {
        1
    } else {
        2
    };
    let point = origin + (pa + normal * (ra + sep * half));
    single_point_manifold(normal, point, sep, pack_feature(3, feat_a, feat_b))
}

fn capsule_cuboid(
    cap_shape: Shape,
    box_shape: Shape,
    ends: [Vector3; 2],
    radius: Number,
    center: Vector3,
    half_edges: [Vector3; 3],
    margin: Number,
) -> ContactManifold {
    let p = pair(cap_shape, box_shape);
    if p.gap > margin {
        return ContactManifold::default();
    }
    let half = Number::ONE / n(2);
    let normal = -p.normal;
    let signed_sep = if p.gap > Number::ZERO {
        p.gap
    } else {
        -p.depth
    };

    let cap_mid = (ends[0] + ends[1]) * half;
    let origin = (cap_mid + center) * half;
    let c0 = ends[0] - origin;
    let c1 = ends[1] - origin;
    let b = LocalBox::new(center, half_edges, origin);

    // Check for a capsule lying parallel on a cuboid face (yields 2 support points).
    if let Some(seg_dir) = (c1 - c0).unit()
        && seg_dir.dot(normal).abs() < Number::literal(0.05)
    {
        for axis_idx in 0..3 {
            let dot = normal.dot(b.axes[axis_idx]);
            if dot.abs() > Number::literal(0.98) {
                // Outward normal from cuboid face toward capsule is opposite to `normal`.
                let sign = if dot > Number::ZERO {
                    -Number::ONE
                } else {
                    Number::ONE
                };
                let ref_normal = b.axes[axis_idx] * sign;
                let face_center = b.center + b.half_edges[axis_idx] * sign;
                let fid =
                    u16::try_from(axis_idx).expect("axis") * 2 + u16::from(sign > Number::ZERO);
                let side_planes = b.face_side_planes(axis_idx, sign);
                let mut interval = (Number::ZERO, Number::ONE, 0_u16, 1_u16);
                let mut inside = true;
                for (side_idx, (plane_pt, plane_n)) in side_planes.into_iter().enumerate() {
                    if !clip_segment_against_plane(
                        c0,
                        c1,
                        plane_pt,
                        plane_n,
                        2 + u16::try_from(side_idx).expect("side"),
                        &mut interval,
                    ) {
                        inside = false;
                        break;
                    }
                }
                let (t_min, t_max, f_min, f_max) = interval;
                if inside && (t_max - t_min) > Number::literal(1.0e-4) {
                    let seg = c1 - c0;
                    let mut m = ContactManifold {
                        normal: -ref_normal,
                        count: 0,
                        points: [ManifoldPoint::default(); 4],
                    };
                    for (t_val, f_end) in [(t_min, f_min), (t_max, f_max)] {
                        let p_seg = c0 + seg * t_val;
                        let sep = (p_seg - face_center).dot(ref_normal) - radius;
                        if sep <= margin {
                            let pt = origin + (p_seg + m.normal * (radius + sep * half));
                            m.points[usize::from(m.count)] = ManifoldPoint {
                                point: pt,
                                separation: sep,
                                feature: pack_feature(4, f_end, fid),
                            };
                            m.count += 1;
                        }
                    }
                    if m.count > 0 {
                        return m;
                    }
                }
            }
        }
    }

    let surface_b = p.surface(cap_shape, box_shape);
    let point = surface_b - normal * (signed_sep * half);
    single_point_manifold(normal, point, signed_sep, pack_feature(4, 2, 0))
}

/// How the line through a capsule's middle stands to a triangle.
enum CoreGap {
    /// Further off than the reach that was asked about.
    Beyond,
    Apart {
        /// From the core's closest point to the triangle's.
        delta: Vector3,
        on_triangle: Vector3,
    },
    /// The core meets the triangle's plane, where only the exact test tells how deep.
    Crossing,
}

/// The closest points of a capsule's core and a triangle, by features.
///
/// Rough ground puts many triangles near a capsule and nearly all lie to one side of it, where
/// this is far cheaper than the exact distance.
fn core_to_triangle(core: [Vector3; 2], t: [Vector3; 3], reach: Number) -> CoreGap {
    let Some(face) = (t[1] - t[0]).cross(t[2] - t[0]).unit() else {
        return CoreGap::Crossing;
    };
    let [first, second] = core.map(|end| (end - t[0]).dot(face));
    if (first > reach && second > reach) || (first < -reach && second < -reach) {
        return CoreGap::Beyond;
    }
    let clear = reach / n(1 << 10);
    if first.abs().min(second.abs()) <= clear || (first > Number::ZERO) != (second > Number::ZERO) {
        return CoreGap::Crossing;
    }
    let mut best = core.map(|end| {
        let (on_triangle, _) = closest_point_on_tri(t, end);
        (on_triangle - end, on_triangle)
    });
    if best[1].0.dot(best[1].0) < best[0].0.dot(best[0].0) {
        best.swap(0, 1);
    }
    let (mut delta, mut on_triangle) = best[0];
    for edge in 0..3 {
        let (on_core, on_edge, _, _) =
            closest_segment_segment(core[0], core[1], t[edge], t[(edge + 1) % 3]);
        let across = on_edge - on_core;
        if across.dot(across) < delta.dot(delta) {
            (delta, on_triangle) = (across, on_edge);
        }
    }
    CoreGap::Apart { delta, on_triangle }
}

fn capsule_triangle(
    cap_shape: Shape,
    tri_shape: Shape,
    ends: [Vector3; 2],
    radius: Number,
    corners: [Vector3; 3],
    margin: Number,
) -> ContactManifold {
    let half = Number::ONE / n(2);
    let origin = ((ends[0] + ends[1]) * half + corners[0]) * half;
    let [c0, c1] = ends.map(|end| end - origin);
    let t = corners.map(|corner| corner - origin);
    let (normal, signed_sep, surface_b) = match core_to_triangle([c0, c1], t, radius + margin) {
        CoreGap::Beyond => return ContactManifold::default(),
        CoreGap::Apart { delta, on_triangle } => {
            let distance = delta.length();
            (delta / distance, distance - radius, origin + on_triangle)
        }
        CoreGap::Crossing => {
            let p = pair(cap_shape, tri_shape);
            let gap = if p.gap > Number::ZERO {
                p.gap
            } else {
                -p.depth
            };
            (-p.normal, gap, p.surface(cap_shape, tri_shape))
        }
    };
    if signed_sep > margin {
        return ContactManifold::default();
    }

    if let Some(seg_dir) = (c1 - c0).unit()
        && let Some(tri_n) = (t[1] - t[0]).cross(t[2] - t[0]).unit()
        && seg_dir.dot(normal).abs() < Number::literal(0.05)
        && normal.dot(tri_n).abs() > Number::literal(0.98)
    {
        let ref_normal = if normal.dot(tri_n) > Number::ZERO {
            -tri_n
        } else {
            tri_n
        };
        let winding_sign = if (t[1] - t[0]).cross(t[2] - t[0]).dot(ref_normal) >= Number::ZERO {
            Number::ONE
        } else {
            -Number::ONE
        };
        let mut interval = (Number::ZERO, Number::ONE, 0_u16, 1_u16);
        let mut inside = true;
        for e_idx in 0..3 {
            let start = t[e_idx];
            let end = t[(e_idx + 1) % 3];
            let Some(out_n) = ((end - start).cross(ref_normal) * winding_sign).unit() else {
                continue;
            };
            if !clip_segment_against_plane(
                c0,
                c1,
                start,
                out_n,
                2 + u16::try_from(e_idx).expect("edge"),
                &mut interval,
            ) {
                inside = false;
                break;
            }
        }
        let (t_min, t_max, f_min, f_max) = interval;
        if inside && (t_max - t_min) > Number::literal(1.0e-4) {
            let seg = c1 - c0;
            let mut m = ContactManifold {
                normal: -ref_normal,
                count: 0,
                points: [ManifoldPoint::default(); 4],
            };
            for (t_val, f_end) in [(t_min, f_min), (t_max, f_max)] {
                let p_seg = c0 + seg * t_val;
                let sep = (p_seg - t[0]).dot(ref_normal) - radius;
                if sep <= margin {
                    let pt = origin + (p_seg + m.normal * (radius + sep * half));
                    m.points[usize::from(m.count)] = ManifoldPoint {
                        point: pt,
                        separation: sep,
                        feature: pack_feature(4, f_end, 6),
                    };
                    m.count += 1;
                }
            }
            if m.count > 0 {
                return m;
            }
        }
    }

    let point = surface_b - normal * (signed_sep * half);
    single_point_manifold(normal, point, signed_sep, pack_feature(4, 2, 6))
}
