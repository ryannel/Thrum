//! Contact constraints between the shapes that come close enough to touch.
use thrum_core::profile::Number as N;
use thrum_sim3d::{ContactManifold, FixedPrimitive, Shape, Vector3};

use super::{
    BodyEntry, BodyStep, LevelInput, SPECULATIVE, Settings, StepError,
    fast::{meet, travel},
    seams::{Surface, SurfaceId, settle_on_surface},
    solver::{Constraint, ContactInput, Rates},
};
use crate::{
    Body, BodyKind,
    contacts::{ContactKey, Contacts},
};

/// Sentinel primitive ID for a `FixedPrimitive::Box`.
const BOX_PRIMITIVE_ID: u32 = u32::MAX;

fn roundness(shape: Shape) -> N {
    match shape {
        Shape::Sphere { radius, .. } | Shape::Capsule { radius, .. } => radius,
        Shape::Cuboid { .. } | Shape::Hull { .. } | Shape::Triangle { .. } => N::ZERO,
    }
}

/// What a tick's contacts are made from.
pub(super) struct Given<'a> {
    pub(super) settings: &'a Settings,
    pub(super) rates: &'a Rates,
    pub(super) bodies: &'a [BodyEntry],
    pub(super) level: Option<LevelInput<'a>>,
}

/// Two shapes that touch, `a` before `b`, as [`BodyStep::touch`] needs them.
struct Touch {
    key: ContactKey,
    ranks: (usize, usize),
    shapes: (Shape, Shape),
    /// The level's piece, in a contact with the level.
    piece: usize,
    /// Measured from where the tick starts, with its points where the two meet.
    manifold: ContactManifold,
    /// How far each side has moved when they meet, as the other sees it.
    shifts: (Vector3, Vector3),
}

impl BodyStep {
    /// Build this tick's contact constraints in canonical key order, each starting from the
    /// impulses its points kept.
    pub(super) fn find_contacts(
        &mut self,
        given: &Given<'_>,
        contacts: &Contacts,
    ) -> Result<(), StepError> {
        self.constraints.clear();
        for at in 0..self.pairs.len() {
            let (a, b) = self.pairs[at];
            let ranks = (self.placement.slot_ranks[a], self.placement.slot_ranks[b]);
            let shapes = (
                self.placement.colliders[a].shape,
                self.placement.colliders[b].shape,
            );
            let margin = SPECULATIVE + self.margins[ranks.0] + self.margins[ranks.1];
            self.stats.pairs += 1;
            self.stats.manifold_tests += 1;
            let motion = self.travel(given, ranks.0) - self.travel(given, ranks.1);
            if let Some(meeting) = meet(shapes.0, shapes.1, margin, motion, |found, _| found) {
                let touch = Touch {
                    key: self.slot_key(a, b),
                    ranks,
                    shapes,
                    piece: 0,
                    manifold: meeting.at_start(),
                    shifts: (meeting.shift, Vector3::ZERO),
                };
                self.touch(given, &touch);
            }
        }
        self.touch_surfaces(given);

        let count = u32::try_from(self.constraints.len()).expect("constraint count fits u32");
        if count > given.settings.max_contact_pairs {
            return Err(StepError::ContactPairCapacity {
                count,
                limit: given.settings.max_contact_pairs,
            });
        }
        self.constraints.sort_unstable_by_key(|c| c.key);
        self.carry_impulses(contacts);
        Ok(())
    }

    /// Contacts with what does not give way: level pieces, and static and kinematic bodies.
    ///
    /// Every surface near a body part is gathered before any is judged, so a part crosses the
    /// join between two of them as if they were one, whichever kinds they are.
    fn touch_surfaces(&mut self, given: &Given<'_>) {
        let mut near = std::mem::take(&mut self.near);
        let mut next_support = 0;
        for rank in 0..self.order.len() {
            let entry = &given.bodies[self.order[rank]];
            if self.waves[rank] == 0 || entry.body.kind() != BodyKind::Dynamic {
                continue;
            }
            for slot in self.part_range(rank) {
                let part = self.placement.colliders[slot].shape;
                near.clear();
                if let Some(level) = given.level.filter(|_| !entry.body.sensor) {
                    let search = Search::of(&entry.body, given.settings, self.travel(given, rank));
                    surfaces_along(&level, part, &search, &mut near);
                }
                while let Some(&(part_slot, support)) = self.supports.get(next_support)
                    && part_slot <= slot
                {
                    if part_slot == slot {
                        near.push(Surface {
                            id: SurfaceId::Body { slot: support },
                            shape: self.placement.colliders[support].shape,
                            piece: 0,
                        });
                    }
                    next_support += 1;
                }
                for at in 0..near.len() {
                    self.touch_surface(given, (slot, part), at, &near);
                }
            }
        }
        self.near = near;
    }

    fn touch_surface(
        &mut self,
        given: &Given<'_>,
        (slot, part): (usize, Shape),
        at: usize,
        near: &[Surface],
    ) {
        let rank = self.placement.slot_ranks[slot];
        let surface = near[at];
        self.stats.pairs += 1;
        self.stats.manifold_tests += 1;
        let mut margin = SPECULATIVE + self.margins[rank];
        let mut motion = self.travel(given, rank);
        if let SurfaceId::Body { slot } = surface.id {
            let support = self.placement.slot_ranks[slot];
            margin = margin + self.margins[support];
            motion = motion - self.travel(given, support);
        }
        let Some(meeting) = meet(part, surface.shape, margin, motion, |found, part| {
            settle_on_surface(found, part, at, near, margin)
        }) else {
            return;
        };
        let (manifold, shift) = (meeting.at_start(), meeting.shift);
        let touch = match surface.id {
            SurfaceId::Level { piece, primitive } => {
                let owner = self.placement.slots[slot];
                Touch {
                    key: ContactKey::level_primitive(
                        owner.body_id,
                        owner.part_id,
                        piece,
                        primitive,
                    ),
                    ranks: (rank, self.order.len()),
                    shapes: (part, surface.shape),
                    piece: surface.piece,
                    manifold,
                    shifts: (shift, Vector3::ZERO),
                }
            }
            SurfaceId::Body { slot: support } if slot < support => Touch {
                key: self.slot_key(slot, support),
                ranks: (rank, self.placement.slot_ranks[support]),
                shapes: (part, surface.shape),
                piece: 0,
                manifold,
                shifts: (shift, Vector3::ZERO),
            },
            SurfaceId::Body { slot: support } => Touch {
                key: self.slot_key(support, slot),
                ranks: (self.placement.slot_ranks[support], rank),
                shapes: (surface.shape, part),
                piece: 0,
                manifold: manifold.flipped(),
                shifts: (Vector3::ZERO, shift),
            },
        };
        self.touch(given, &touch);
    }

    /// How far a body would go this tick if it met nothing, and one sub-step past its end, since
    /// the solver leaves each contact ready for the sub-step that follows.
    fn travel(&self, given: &Given<'_>, rank: usize) -> Vector3 {
        if self.waves[rank] == 0 {
            return Vector3::ZERO;
        }
        travel(
            &given.bodies[self.order[rank]].body,
            given.settings,
            given.rates.h,
        )
    }

    fn slot_key(&self, a: usize, b: usize) -> ContactKey {
        let (a, b) = (self.placement.slots[a], self.placement.slots[b]);
        ContactKey::body_part(a.body_id, a.part_id, b.body_id, b.part_id)
    }

    fn touch(&mut self, given: &Given<'_>, touch: &Touch) {
        if touch.manifold.is_empty() {
            return;
        }
        // Centre, fall, friction and bounce of each side. The level is the rank past the last.
        let side = |rank: usize| {
            let Some(&index) = self.order.get(rank) else {
                let level = given.level.expect("a level contact comes from the level");
                let made = level.material(touch.piece);
                return (
                    Vector3::ZERO,
                    Vector3::ZERO,
                    made.friction,
                    made.restitution,
                );
            };
            let body = &given.bodies[index].body;
            let fall = if body.kind() == BodyKind::Dynamic {
                given.settings.gravity * body.gravity_scale
            } else {
                Vector3::ZERO
            };
            (body.centre(), fall, body.friction, body.restitution)
        };
        let (a, b) = (side(touch.ranks.0), side(touch.ranks.1));
        let input = ContactInput {
            key: touch.key,
            ranks: touch.ranks,
            centres: (a.0 + touch.shifts.0, b.0 + touch.shifts.1),
            falls: (a.1, b.1),
            skins: (roundness(touch.shapes.0), roundness(touch.shapes.1)),
            manifold: touch.manifold,
            friction: (a.2 * b.2).sqrt(),
            restitution: a.3.max(b.3),
        };
        self.constraints
            .push(Constraint::new(&input, &self.motions, given.rates));
    }

    /// Start each contact point from the impulses the same features ended the last tick with.
    fn carry_impulses(&mut self, contacts: &Contacts) {
        let mut kept = contacts.entries.iter().peekable();
        for contact in &mut self.constraints {
            while kept.next_if(|entry| entry.key < contact.key).is_some() {}
            let Some(entry) = kept.next_if(|entry| entry.key == contact.key) else {
                continue;
            };
            contact.carry(entry.kept());
        }
    }
}

/// Where a part looks for the level in a tick: along the ways it may go, and not as far on every
/// side. A blow in the middle of the tick can still send it elsewhere, and what it would then go
/// through stops it once the tick is solved.
pub(super) struct Search {
    /// Where the part may get to, from where it stands.
    pub(super) ends: [Vector3; 2],
    /// How far on every side of them it looks.
    pub(super) widen: N,
}

impl Search {
    /// The way of a body that goes by `travel` if it meets nothing. One that its forces slow down
    /// may first go as far as it was going, and its spin swings each part about its middle.
    fn of(body: &Body, settings: &Settings, travel: Vector3) -> Self {
        let reach = body.shape().max_reach_from(body.local_centre());
        Self {
            ends: [travel, body.linear * settings.tick],
            widen: SPECULATIVE + body.angular.length() * reach * settings.tick,
        }
    }
}

fn each(a: Vector3, b: Vector3, pick: fn(N, N) -> N) -> Vector3 {
    Vector3::new(pick(a.x, b.x), pick(a.y, b.y), pick(a.z, b.z))
}

/// Gather the level primitives near a part's way, in piece and primitive order.
pub(super) fn surfaces_along(
    level: &LevelInput<'_>,
    part: Shape,
    search: &Search,
    near: &mut Vec<Surface>,
) {
    let (mut min, mut max) = part.bounds();
    let (from, to) = (min, max);
    for &end in &search.ends {
        min = each(min, from + end, N::min);
        max = each(max, to + end, N::max);
    }
    let widen = Vector3::new(search.widen, search.widen, search.widen);
    level
        .level
        .visit_primitives(min - widen, max + widen, level.layers, |id, primitive| {
            let piece = level.piece_id(id.piece);
            let first = u32::try_from(id.triangle.unwrap_or(0)).expect("triangle id fits u32");
            let mut add = |primitive, shape| {
                near.push(Surface {
                    id: SurfaceId::Level { piece, primitive },
                    shape,
                    piece: id.piece,
                });
            };
            match primitive {
                FixedPrimitive::Box { center, half_edges } => {
                    add(BOX_PRIMITIVE_ID, Shape::Cuboid { center, half_edges });
                }
                FixedPrimitive::Triangle(corners) => add(first, Shape::Triangle { corners }),
                FixedPrimitive::TerrainCell([c00, c01, c11, c10]) => {
                    for (id, corners) in [(first, [c00, c01, c11]), (first + 1, [c00, c11, c10])] {
                        add(id, Shape::Triangle { corners });
                    }
                }
            }
        });
    near.sort_unstable_by_key(|surface| surface.id);
    near.dedup_by_key(|surface| surface.id);
}
