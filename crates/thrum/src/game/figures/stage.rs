//! What the figures of a scene stand on: its level, and the colliders of its entities at one tick.
//!
//! A figure finds its own floor and its own ground under each foot. The level never moves. An
//! entity can, and one that bears a figure is its deck: the body goes in the deck's frame, so
//! neither a lift nor a turning platform counts as walking.
use std::sync::{Arc, PoisonError, RwLock};

use glam::{Mat4, Quat, Vec3};
use thrum_animation::{Ground, GroundHit, Support};
use thrum_core::Handle;
use thrum_sim3d::{Collider, ColliderIndex, Shape, Vector3};

use crate::{
    Angle, Collider3d, Entity, Figure, Layer, Layers, Num, Rot3, Transform3d, Underfoot,
    frame::standing::{Placed as _, Standing},
    level3d::Held,
    num,
    space3d::{from_point, point as sim},
    vec3,
};

/// A figure stands on what is this close under its collider, in metres.
const FLOOR: f32 = 0.05;
/// One that walks off something this low goes on walking, in metres.
const STEP_DOWN: f32 = 0.35;
/// One that rises faster than this has jumped, in metres a second.
pub(super) const RISING: f32 = 1.0;
/// The steepest thing a figure stands on, in degrees.
const STEEPEST: i32 = 60;
/// How far under a foot the ground is looked for, in metres.
const FOOT_RAY: f32 = 4.0;
/// How far over a foot that is down, and under it, what it is on is looked for, in metres.
const FOOT_ABOVE: f32 = 0.25;

/// An entity that a figure can stand on.
#[derive(PartialEq)]
struct Solid {
    /// The number that a body knows it by.
    id: u64,
    entity: Entity,
    layer: Layer,
    now: Transform3d,
    /// Where it was one tick ago.
    from: Transform3d,
    /// It went to another place at once.
    cut: bool,
}

/// All that figures stand on at one tick.
#[derive(Default)]
pub(super) struct Stage {
    level: Held,
    /// By their numbers.
    solids: Vec<Solid>,
    index: Arc<ColliderIndex>,
    /// The solid that each shape of the index belongs to.
    owners: Vec<u32>,
    /// Where those solids are that moved in the tick, and how far from there they reach.
    moving: Vec<(Vec3, f32)>,
}

/// How near a solid that moves has to come before a body asks how, in metres.
const BESIDE: f32 = 3.0;

/// A place on what a figure stands on.
struct Hit {
    /// How far down the ray it is, from zero to one.
    fraction: f32,
    at: Vec3,
    normal: Vec3,
    on: u64,
    layer: Layer,
}

/// What a body keys its own small differences by, and what it knows its deck by.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the low half tells entities apart as well"
)]
pub(super) fn identity(entity: Entity) -> u64 {
    entity.stable().0 as u64
}

/// A place and a turn, without the scale.
fn rigid(at: &Transform3d) -> Mat4 {
    Mat4::from_rotation_translation(turn(at.rotation), Vec3::from_array(at.position.f32()))
}

fn turn(rotation: Rot3) -> Quat {
    let axis = |x, y, z| Vec3::from_array(rotation.rotate(vec3(x, y, z)).f32());
    let axes = glam::Mat3::from_cols(axis(1, 0, 0), axis(0, 1, 0), axis(0, 0, 1));
    Quat::from_mat3(&axes).normalize()
}

fn point(at: Vec3) -> crate::Vec3 {
    let [x, y, z] = at.to_array().map(num);
    vec3(x, y, z)
}

fn on(layers: Option<&Layers>, layer: Layer) -> bool {
    layers.is_none_or(|layers| layers.contains(layer))
}

impl Stage {
    /// The level and the solid entities as the last commit left them. A sensor bears nobody, and
    /// neither does another figure or what it wears and holds. With `copied`, `last` is the same
    /// tick of the game that this one goes on from, and says what moved in it.
    pub(super) fn new(
        last: &Self,
        standing: Standing<'_>,
        colliders: &[(Handle, Entity, Collider3d)],
        figures: &[(Handle, Entity, Figure)],
        copied: bool,
    ) -> Self {
        let state = standing.state();
        let mut stage = Self {
            level: state.level3d.clone(),
            ..Self::default()
        };
        let walks = |entity: Entity| {
            figures
                .binary_search_by_key(&entity, |found| found.1)
                .is_ok()
        };
        let mut found: Vec<_> = colliders
            .iter()
            .filter(|(_, entity, collider)| {
                !collider.is_sensor()
                    && collider.fault().is_none()
                    && !state.tree.is_disabled(*entity)
                    && !walks(*entity)
                    && !state.tree.ancestors(*entity).any(walks)
            })
            .map(|(handle, entity, collider)| {
                let id = identity(*entity);
                let now = standing.ends::<Transform3d>(*handle, *entity).now;
                let last = last.solid(id);
                let cut = if copied {
                    last.is_some_and(|last| last.cut)
                } else {
                    standing.cut(*entity)
                };
                let solid = Solid {
                    id,
                    entity: *entity,
                    layer: collider.layer(),
                    now,
                    // The commit is over, so where it came from is known only here.
                    from: last
                        .filter(|_| !cut)
                        .map_or(now, |last| if copied { last.from } else { last.now }),
                    cut,
                };
                (solid, collider)
            })
            .collect();
        found.sort_by_key(|(solid, _)| solid.id);
        let mut shapes = Vec::new();
        for (solid, collider) in found {
            let owner = u32::try_from(stage.solids.len()).expect("fewer solids than entities");
            for part in collider.parts() {
                let slot = u32::try_from(shapes.len()).expect("eight parts an entity");
                let shape = part.placed(solid.now);
                shapes.push(Collider { slot, shape });
                stage.owners.push(owner);
            }
            if solid.now != solid.from {
                let reach = collider.parts().iter().map(|part| {
                    let away = part.centre(solid.now) - solid.now.position;
                    (away.length() + part.reach() * solid.now.scale.abs()).float()
                });
                let place = Vec3::from_array(solid.now.position.f32());
                stage.moving.push((place, reach.fold(0.0, f32::max)));
            }
            stage.solids.push(solid);
        }
        if last.index.colliders() == shapes {
            stage.index = Arc::clone(&last.index);
            return stage;
        }
        let mut index = ColliderIndex::default();
        // The rules' own space says which shape is refused.
        if index.build(&shapes).is_err() {
            stage.owners.clear();
        }
        stage.index = Arc::new(index);
        stage
    }

    /// Whether anything that moved in the tick is under or beside a figure at `at`.
    pub(super) fn moves(&self, at: Vec3) -> bool {
        let near = |(place, reach): &(Vec3, f32)| place.distance(at) < reach + BESIDE;
        self.moving.iter().any(near)
    }

    /// Where a solid is, without its scale.
    pub(super) fn frame(&self, id: u64) -> Mat4 {
        self.solid(id)
            .map_or(Mat4::IDENTITY, |solid| rigid(&solid.now))
    }

    fn solid(&self, id: u64) -> Option<&Solid> {
        let at = self.solids.binary_search_by_key(&id, |solid| solid.id);
        at.ok().map(|at| &self.solids[at])
    }

    /// How a solid has moved from where `before` has it.
    pub(super) fn moved(&self, id: u64, before: &Self) -> Mat4 {
        match (self.solid(id), before.solid(id)) {
            (Some(now), Some(then)) if !now.cut && now.now != then.now => {
                rigid(&now.now) * rigid(&then.now).inverse()
            }
            _ => Mat4::IDENTITY,
        }
    }

    /// From where a picture `alpha` of the way through the tick has a solid to where it is at the
    /// end of the tick.
    pub(super) fn still_to_go(&self, id: u64, alpha: f32) -> Mat4 {
        let Some(solid) = self.solid(id).filter(|solid| solid.now != solid.from) else {
            return Mat4::IDENTITY;
        };
        let drawn = Transform3d::sample(solid.now, solid.from, alpha);
        let place = Vec3::from_array(drawn.position);
        let drawn = Mat4::from_rotation_translation(turn(drawn.rotation), place);
        rigid(&solid.now) * drawn.inverse()
    }

    /// The first thing under `from`, at most `down` metres below it.
    fn ray(&self, layers: Option<&Layers>, from: crate::Vec3, down: Num) -> Option<Hit> {
        let level = self.level.view(None, Num::ZERO);
        let ray = level.ray(from, from - vec3(0, down, 0));
        let ray = match layers {
            Some(layers) => ray.on(layers.clone()),
            None => ray,
        };
        let mut first = ray.first_hit().map(|hit| Hit {
            fraction: ((from.y - hit.point.y) / down).float(),
            at: Vec3::from_array(hit.point.f32()),
            normal: Vec3::from_array(hit.normal.f32()),
            on: 0,
            layer: hit.layer,
        });
        if self.owners.is_empty() {
            return first;
        }
        let motion = sim(vec3(0, -down, 0));
        let _checked = self.index.each_ray(sim(from), motion, |slot, hit| {
            let fraction = Num(hit.fraction).float();
            let nearer = first.as_ref().is_none_or(|first| fraction < first.fraction);
            // What it starts inside is beside the foot and not under it.
            if Num(hit.depth) <= 0 && nearer {
                let solid = &self.solids[self.owners[slot as usize] as usize];
                if on(layers, solid.layer) {
                    first = Some(Hit {
                        fraction,
                        at: Vec3::from_array(from_point(hit.point).f32()),
                        normal: Vec3::from_array(from_point(hit.normal).f32()),
                        on: solid.id,
                        layer: solid.layer,
                    });
                }
            }
        });
        first
    }

    /// The way out of the ground under a foot that is down at `at`, and what it is on there.
    pub(super) fn under(&self, layers: Option<&Layers>, at: Vec3) -> (Vec3, Underfoot) {
        let from = point(at + Vec3::Y * FOOT_ABOVE);
        let Some(hit) = self.ray(layers, from, num(2.0 * FOOT_ABOVE)) else {
            return (Vec3::Y, Underfoot::default());
        };
        let soil = (hit.on == 0)
            .then(|| self.level.view(None, Num::ZERO).soil_at(point(hit.at)))
            .flatten();
        let under = Underfoot {
            layer: Some(hit.layer),
            entity: self.solid(hit.on).map(|solid| solid.entity),
            soil,
        };
        (hit.normal, under)
    }

    /// The solid that a shape rests on once it sinks by `down`.
    fn rests(&self, layers: Option<&Layers>, shape: Shape, down: Num) -> Option<u64> {
        let motion: Vector3 = sim(vec3(0, -down, 0));
        let mut first: Option<(f32, u64)> = None;
        let _checked = self.index.each_sweep(shape, motion, |slot, hit| {
            let fraction = Num(hit.fraction).float();
            let solid = &self.solids[self.owners[slot as usize] as usize];
            if from_point(hit.normal).y > num(0.5)
                && first.is_none_or(|(nearest, _)| fraction < nearest)
                && on(layers, solid.layer)
            {
                first = Some((fraction, solid.id));
            }
        });
        first.map(|(_, id)| id)
    }

    /// What is under a figure at `at` and the number of the entity it is, given whether it stood
    /// last and whether it rises.
    pub(super) fn support(
        &self,
        layers: Option<&Layers>,
        at: crate::Vec3,
        shape: Option<&Collider3d>,
        [last, rises]: [bool; 2],
    ) -> Option<u64> {
        let down = num(if last && !rises { STEP_DOWN } else { FLOOR });
        let above = num(0.25);
        let under = self.ray(layers, at + vec3(0, above, 0), above + down);
        if let Some(hit) = under.filter(|hit| hit.normal.y > 0.5) {
            return Some(hit.on);
        }
        // A sweep costs as much as all the rays under the feet, and is only needed where nothing is
        // under the middle of the collider: at an edge and on a slope.
        let shape = shape.filter(|shape| shape.parts().len() == 1)?;
        let level = self.level.view(None, Num::ZERO);
        let sweep = level
            .move_shape(at, shape, vec3(0, -down, 0))
            .max_slope(Angle::degrees(STEEPEST))
            .step_up(0)
            .snap_down(0);
        let moved = match layers {
            Some(layers) => sweep.on(layers.clone()),
            None => sweep.on_all(),
        };
        if moved.on_floor() {
            return Some(0);
        }
        if self.owners.is_empty() {
            return None;
        }
        let placed = Transform3d {
            position: at,
            ..Transform3d::ORIGIN
        };
        self.rests(layers, shape.parts()[0].placed(placed), down)
    }
}

/// What bears a figure, as its body is told.
pub(super) const fn borne(on: Option<u64>) -> Support {
    match on {
        Some(_) => Support::Ground,
        None => Support::Air,
    }
}

/// The stage of the tick that one body is walked through.
#[derive(Default)]
pub(super) struct Shown(RwLock<Arc<Stage>>);

impl Shown {
    pub(super) fn now(&self) -> Arc<Stage> {
        Arc::clone(&self.0.read().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn show(&self, stage: &Arc<Stage>) {
        self.0
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clone_from(stage);
    }
}

/// The ground under one figure's feet.
pub(super) struct Footing {
    pub(super) stage: Arc<Shown>,
    pub(super) on: Option<Layers>,
}

impl Footing {
    fn under(&self, x: f32, z: f32, top: f32) -> Option<Hit> {
        let from = point(Vec3::new(x, top, z));
        self.stage.now().ray(self.on.as_ref(), from, num(FOOT_RAY))
    }
}

impl Ground for Footing {
    fn probe(&self, x: f32, z: f32, top: f32) -> Option<GroundHit> {
        self.under(x, z, top).map(|hit| GroundHit {
            height: hit.at.y,
            normal: hit.normal,
        })
    }

    fn surface(&self, x: f32, z: f32, top: f32) -> u64 {
        // Nothing moves where no entity is solid.
        if self.stage.now().owners.is_empty() {
            return 0;
        }
        self.under(x, z, top).map_or(0, |hit| hit.on)
    }
}
