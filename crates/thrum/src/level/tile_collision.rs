//! The horizontal runs stored in the fixed index are a tiling of one solid
//! region, not separate obstacles. Contacts belong to its exterior.
use thrum_sim2d::{CONTACT_TOLERANCE, CircleContact, Shape};

use crate::{
    Layer, Num, Rect, Vec2,
    space::{BodyPath, from_planar, planar},
    vec2,
};

use super::Built;

#[derive(Clone, Copy)]
struct BoxCore {
    rect: Rect,
    solid: Rect,
}

struct Region<'a> {
    built: &'a Built,
    layer: Layer,
    half: Vec2,
    radius: Num,
}

fn quadrants() -> [Vec2; 4] {
    [vec2(1, 1), vec2(1, -1), vec2(-1, 1), vec2(-1, -1)]
}

pub(super) fn contacts(
    built: &Built,
    path: &BodyPath,
    hits: &mut [(usize, CircleContact)],
    mut emit: impl FnMut(usize, CircleContact),
) {
    let (half, radius) = path.core();
    hits.sort_unstable_by_key(|(index, _)| (built.solids[*index].layer, *index));
    for group in hits.chunk_by(|(a, _), (b, _)| built.solids[*a].layer == built.solids[*b].layer) {
        let index = group[0].0;
        let region = Region {
            built,
            layer: built.solids[index].layer,
            half,
            radius,
        };
        let initial = group
            .iter()
            .filter(|(_, hit)| hit.fraction == Num::ZERO.0)
            .max_by(|(a_index, a), (b_index, b)| {
                a.depth
                    .partial_cmp(&b.depth)
                    .expect("finite depth")
                    .then(b_index.cmp(a_index))
            });
        let penetrating = initial.is_some_and(|(_, hit)| {
            hit.depth > Num::ZERO.0 || region.covers_interior(path.start())
        });
        if let Some(&(index, hit)) = initial.filter(|_| penetrating) {
            emit(index, region.penetration(path, hit));
        }
        for &(index, hit) in group {
            let at = from_planar(hit.mover_position);
            let normal = from_planar(hit.normal);
            let fraction = Num(hit.fraction);
            if fraction == 0 {
                if !penetrating && region.exposed(region.box_core(index), at, normal) {
                    emit(index, hit);
                }
            } else {
                let core = region.box_core(index);
                let witness = core.boundary_point(at, normal, radius);
                let step = path.step_at(fraction);
                if normal.dot(step) < 0
                    && !region.covers_interior(witness)
                    && region.enters(core, witness, step)
                {
                    emit(index, hit);
                }
            }
        }
    }
}

impl Region<'_> {
    fn includes(&self, index: usize) -> bool {
        let fixed = self.built.solids[index];
        fixed.layer == self.layer && fixed.is_solid_tile()
    }

    fn box_core(&self, index: usize) -> BoxCore {
        let Shape::Box { minimum, maximum } = self.built.solids[index].shape else {
            unreachable!("solid tile runs are boxes")
        };
        let solid = Rect::new(from_planar(minimum), from_planar(maximum));
        BoxCore {
            rect: Rect::new(solid.min - self.half, solid.max + self.half),
            solid,
        }
    }

    fn nearby(&self, at: Vec2, distance: Vec2, mut visit: impl FnMut(BoxCore)) {
        let extent = distance + self.half + vec2(self.radius, self.radius);
        self.built
            .index
            .visit(planar(at - extent), planar(at + extent), |index| {
                if self.includes(index) {
                    visit(self.box_core(index));
                }
            });
    }

    fn tolerance(&self, core: BoxCore, at: Vec2) -> Num {
        let scale =
            at.x.abs()
                .max(at.y.abs())
                .max(core.rect.min.x.abs())
                .max(core.rect.min.y.abs())
                .max(core.rect.max.x.abs())
                .max(core.rect.max.y.abs())
                .max(self.radius)
                .max(Num::ONE);
        Num(CONTACT_TOLERANCE) * scale
    }

    fn enters(&self, core: BoxCore, at: Vec2, toward: Vec2) -> bool {
        let tolerance = self.tolerance(core, at);
        if self.radius == 0 {
            let enters_axis = |p, v, lower, upper| {
                p >= lower - tolerance
                    && p <= upper + tolerance
                    && (p > lower + tolerance || v > 0)
                    && (p < upper - tolerance || v < 0)
            };
            return enters_axis(at.x, toward.x, core.rect.min.x, core.rect.max.x)
                && enters_axis(at.y, toward.y, core.rect.min.y, core.rect.max.y);
        }
        let offset = at - at.clamp_to(core.rect);
        let length = offset.length();
        length < self.radius - tolerance
            || (length <= self.radius + tolerance && offset.dot(toward) < 0)
    }

    fn covers_interior(&self, at: Vec2) -> bool {
        let mut covered = false;
        let mut covered_quadrants = [false; 4];
        self.nearby(at, Vec2::ZERO, |core| {
            if self.radius == 0 {
                for (seen, direction) in covered_quadrants.iter_mut().zip(quadrants()) {
                    *seen |= self.enters(core, at, direction);
                }
            } else {
                covered |= self.enters(core, at, Vec2::ZERO);
            }
        });
        covered || covered_quadrants.into_iter().all(|seen| seen)
    }

    fn exposed(&self, core: BoxCore, at: Vec2, normal: Vec2) -> bool {
        if self.radius != 0 {
            let mut covered = false;
            self.nearby(at, Vec2::ZERO, |other| {
                covered |= self.enters(other, at, normal);
            });
            return !covered;
        }

        // At a run endpoint, test the outward quadrants which share its face.
        // A seam has a neighbour covering every such quadrant.
        let tangent = vec2(-normal.y, normal.x);
        [-tangent, tangent].into_iter().any(|along| {
            if !self.enters(core, at, along - normal) {
                return false;
            }
            let mut covered = false;
            self.nearby(at, Vec2::ZERO, |other| {
                covered |= self.enters(other, at, along + normal);
            });
            !covered
        })
    }

    fn penetration(&self, path: &BodyPath, mut hit: CircleContact) -> CircleContact {
        let at = path.start();
        let normal = from_planar(hit.normal);
        // The greatest individual depth is a lower bound on the union's
        // depth. Its correction is optimal if it already reaches the exterior.
        if hit.depth > Num::ZERO.0 && !self.covers_interior(at + normal * Num(hit.depth)) {
            return hit;
        }
        let (boundary, core) = self.nearest_exit(at);
        let delta = boundary - at;
        let depth = delta.length();
        let normal = delta.normalized_or_zero();
        let (step, time) = path.opening_step();
        hit.normal = planar(normal);
        hit.point = planar(boundary.clamp_to(core.solid));
        hit.depth = depth.0;
        hit.approach = (-step.dot(normal) / time).0;
        hit.remaining_motion = planar(path.end() - at);
        hit
    }

    fn nearest_exit(&self, at: Vec2) -> (Vec2, BoxCore) {
        // An axis of the whole group's bounds gives an initial distance bound.
        let bounds = self.built.tile_bounds[&self.layer];
        let lower = at - (bounds.min - self.half);
        let upper = (bounds.max + self.half) - at;
        let reach = lower
            .x
            .min(upper.x)
            .min(lower.y)
            .min(upper.y)
            .max(Num::ZERO)
            + self.radius;
        let (point, index) = self
            .built
            .index
            .nearest_rounded_box_exit(
                planar(at),
                reach.0,
                planar(self.half),
                self.radius.0,
                |index| {
                    self.includes(index)
                        .then_some(self.built.solids[index].shape)
                },
                |point| self.covers_interior(from_planar(point)),
            )
            .expect("bounded rectangle union has an exterior");
        (from_planar(point), self.box_core(index))
    }
}

impl BoxCore {
    fn boundary_point(self, at: Vec2, normal: Vec2, radius: Num) -> Vec2 {
        let nearest = at.clamp_to(self.rect);
        let support = |position, direction, min, max| {
            if direction < 0 {
                min
            } else if direction > 0 {
                max
            } else {
                position
            }
        };
        // The rounded fraction may lie a few ulps off this run. Test the
        // union at the exact witness on the feature the solver reported.
        vec2(
            support(nearest.x, normal.x, self.rect.min.x, self.rect.max.x),
            support(nearest.y, normal.y, self.rect.min.y, self.rect.max.y),
        ) + normal * radius
    }
}
