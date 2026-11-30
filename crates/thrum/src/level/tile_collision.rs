//! Cast against the recipe's exposed tile boundary. The indexed solid runs
//! provide occupancy and the nearest exit from initial penetration.
use smallvec::SmallVec;
use thrum_sim2d::{
    CONTACT_TOLERANCE, CircleContact, CircleMotion, QueryError, Shape, sweep_axis_face,
    sweep_circle_shape,
};

use crate::{
    Layer, Num, Rect, Vec2,
    space::{BodyPath, Filter, from_planar, planar},
    vec2,
};

use super::Built;

mod boundary;
pub(super) use boundary::Boundary;
use boundary::{Face, Feature};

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

fn rect_of(shape: Shape) -> Rect {
    let Shape::Box { minimum, maximum } = shape else {
        unreachable!("tile runs are boxes")
    };
    Rect::new(from_planar(minimum), from_planar(maximum))
}

fn quadrants() -> [Vec2; 4] {
    [vec2(1, 1), vec2(1, -1), vec2(-1, 1), vec2(-1, -1)]
}

fn face_contact(
    face: Face,
    motion: CircleMotion,
    half: Vec2,
) -> Result<Option<CircleContact>, QueryError> {
    let (start, end) = face.ends();
    sweep_axis_face(
        motion,
        planar(half),
        planar(start),
        planar(end),
        planar(face.direction.normal()),
    )
}

fn one_way_contact(shape: Shape, path: &BodyPath) -> Result<Option<CircleContact>, QueryError> {
    let rect = rect_of(shape);
    let y = rect.max.y;
    let face = Face::top(rect.min.x, rect.max.x, y);
    let (half, radius) = path.core();
    path.fixed_contact_with(|from, to| {
        if to.y > from.y {
            return Ok(None);
        }
        let motion = CircleMotion {
            from: planar(from),
            to: planar(to),
            radius: radius.0,
        };
        Ok(face_contact(face, motion, half)?.map(|mut hit| {
            if hit.fraction > Num::ZERO.0 {
                // Remove cancellation on the normal axis so the next query
                // starts on a supported face under its own initial tolerance.
                hit.mover_position.y = (y + half.y + radius).0;
                hit.remaining_motion.y = motion.to.y - hit.mover_position.y;
            }
            hit
        }))
    })
}

pub(super) fn contacts(
    built: &Built,
    path: &BodyPath,
    filter: &Filter,
    mut emit: impl FnMut(usize, Result<CircleContact, QueryError>),
) {
    let (half, radius) = path.core();
    let region = |source: usize| Region {
        built,
        layer: built.solids[source].layer,
        half,
        radius,
    };
    let at = path.start();
    let extent = half + vec2(radius, radius);
    let mut initial = SmallVec::<[(usize, CircleContact); 4]>::new();
    if !built.tile_bounds.is_empty() {
        built
            .index
            .visit(planar(at - extent), planar(at + extent), |index| {
                let fixed = built.solids[index];
                if fixed.is_solid_tile() && filter.includes_layer(fixed.layer) {
                    match path.initial_fixed_contact(fixed.shape) {
                        Ok(Some(hit)) => initial.push((index, hit)),
                        Ok(None) => {}
                        Err(error) => emit(index, Err(error)),
                    }
                }
            });
    }
    initial.sort_unstable_by_key(|(index, _)| (built.solids[*index].layer, *index));
    let mut penetrated = SmallVec::<[Layer; 4]>::new();
    for group in initial.chunk_by(|(a, _), (b, _)| built.solids[*a].layer == built.solids[*b].layer)
    {
        let &(source, hit) = group
            .iter()
            .max_by(|(a, hit_a), (b, hit_b)| {
                hit_a
                    .depth
                    .partial_cmp(&hit_b.depth)
                    .expect("finite depth")
                    .then(b.cmp(a))
            })
            .expect("nonempty layer");
        let region = region(source);
        if hit.depth > Num::ZERO.0 || region.covers_interior(at) {
            penetrated.push(region.layer);
            emit(source, Ok(region.penetration(path, hit)));
        }
    }

    let (lower, upper) = path.bounds();
    built
        .boundary
        .index
        .visit(planar(lower), planar(upper), |index| {
            let (source, feature) = built.boundary.features[index];
            let region = region(source);
            if !filter.includes_layer(region.layer) {
                return;
            }
            let fixed = built.solids[source];
            let result = match feature {
                Feature::Fixed if fixed.one_way => one_way_contact(fixed.shape, path),
                Feature::Fixed => path.fixed_contact(fixed.shape),
                _ => path.fixed_contact_with(|from, to| {
                    let motion = CircleMotion {
                        from: planar(from),
                        to: planar(to),
                        radius: radius.0,
                    };
                    region.feature_contact(feature, motion)
                }),
            };
            match result {
                Ok(Some(hit))
                    if !fixed.is_solid_tile()
                        || hit.fraction != Num::ZERO.0
                        || !penetrated.contains(&region.layer) =>
                {
                    emit(source, Ok(hit));
                }
                Ok(_) => {}
                Err(error) => emit(source, Err(error)),
            }
        });
}

impl Region<'_> {
    fn feature_contact(
        &self,
        feature: Feature,
        motion: CircleMotion,
    ) -> Result<Option<CircleContact>, QueryError> {
        let (hit, witness) = match feature {
            Feature::Fixed => unreachable!("authored shapes use their own sweep"),
            Feature::Face(face) => {
                let Some(hit) = face_contact(face, motion, self.half)? else {
                    return Ok(None);
                };
                let at = from_planar(hit.mover_position);
                let point = from_planar(hit.point);
                let normal = face.direction.normal();
                let support = self.half.dot(vec2(normal.x.abs(), normal.y.abs())) + self.radius;
                // Keep the tangent coordinate and snap the normal coordinate
                // to the exact offset face before checking occupancy.
                let witness = at + normal * (support - (at - point).dot(normal));
                let step = from_planar(motion.to) - from_planar(motion.from);
                if self.radius == 0
                    && hit.fraction > Num::ZERO.0
                    && face.glances_at_end(self.half, at, step)
                    && !self.enters_past_end(witness, step)
                {
                    return Ok(None);
                }
                (hit, witness)
            }
            Feature::Corner { point, outward } => {
                if self.radius == 0 {
                    return Ok(None);
                }
                let centre = point + vec2(outward.x * self.half.x, outward.y * self.half.y);
                let shape = Shape::Circle {
                    centre: planar(centre),
                    radius: Num::ZERO.0,
                };
                let Some(mut hit) = sweep_circle_shape(motion, shape, planar(Vec2::ZERO))? else {
                    return Ok(None);
                };
                let normal = from_planar(hit.normal);
                if normal.x * outward.x <= 0 || normal.y * outward.y <= 0 {
                    return Ok(None);
                }
                hit.point = planar(point);
                (hit, centre + normal * self.radius)
            }
        };
        Ok((!self.covers_interior(witness)).then_some(hit))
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

    fn enters_past_end(&self, at: Vec2, step: Vec2) -> bool {
        // A path can skim an exposed span and reach solid interior at its
        // endpoint. When travel is axial, require solid on both sides.
        let across = if step.x == 0 {
            vec2(1, 0)
        } else if step.y == 0 {
            vec2(0, 1)
        } else {
            Vec2::ZERO
        };
        let directions = [step + across, step - across];
        let mut covered = [false; 2];
        self.nearby(at, Vec2::ZERO, |core| {
            for (seen, toward) in covered.iter_mut().zip(directions) {
                *seen |= self.enters(core, at, toward);
            }
        });
        covered.into_iter().all(|seen| seen)
    }

    fn penetration(&self, path: &BodyPath, mut hit: CircleContact) -> CircleContact {
        let at = path.start();
        let normal = from_planar(hit.normal);
        // A run's depth is a lower bound on the union's depth. Its correction
        // is optimal when it already reaches the exterior.
        if hit.depth == Num::ZERO.0 || self.covers_interior(at + normal * Num(hit.depth)) {
            let (boundary, core) = self.nearest_exit(at);
            let delta = boundary - at;
            hit.normal = planar(delta.normalized_or_zero());
            hit.point = planar(boundary.clamp_to(core.solid));
            hit.depth = delta.length().0;
        }
        let (step, duration) = path.opening_step();
        hit.approach = (-step.dot(from_planar(hit.normal)) / duration).0;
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
