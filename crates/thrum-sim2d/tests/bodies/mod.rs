//! The rigid-body step, judged by what bodies do. Each claim is WP11.1's numbered case.
mod motion;
mod world;

use thrum_core::{
    StableId,
    profile::{Number as N, Vector},
};
use thrum_sim2d::bodies::{
    Body, BodyEntry, BodyShape, BodyStep, ContactEvent, Contacts, Rotation, Settings, StepStats,
};

pub(crate) fn n(value: f32) -> N {
    N::literal(value)
}
pub(crate) fn v(x: f32, y: f32) -> Vector {
    Vector { x: n(x), y: n(y) }
}
pub(crate) fn circle(radius: f32) -> BodyShape {
    BodyShape::Circle { radius: n(radius) }
}
pub(crate) fn square(half_x: f32, half_y: f32) -> BodyShape {
    BodyShape::Box {
        half: v(half_x, half_y),
    }
}

/// A floor whose top is at y = 0, given the lowest identity so it is each pair's `a`.
pub(crate) fn floor() -> BodyEntry {
    BodyEntry {
        id: StableId(1),
        body: Body::fixed(square(100.0, 0.5)).at(v(0.0, -0.5)),
    }
}

/// A small world stepped tick by tick at 60 ticks a second.
pub(crate) struct Scene {
    pub(crate) settings: Settings,
    pub(crate) bodies: Vec<BodyEntry>,
    pub(crate) contacts: Contacts,
    pub(crate) events: Vec<ContactEvent>,
    step: BodyStep,
}

impl Scene {
    pub(crate) fn new(bodies: Vec<BodyEntry>) -> Self {
        Self {
            settings: Settings::new(N::ONE / N::from_i32(60)),
            bodies,
            contacts: Contacts::new(),
            events: Vec::new(),
            step: BodyStep::new(),
        }
    }
    pub(crate) fn tick(&mut self) {
        self.events.clear();
        self.step
            .step(
                &self.settings,
                &mut self.bodies,
                &mut self.contacts,
                &mut self.events,
            )
            .expect("valid step");
    }
    pub(crate) fn stats(&self) -> StepStats {
        self.step.stats()
    }
    pub(crate) fn body_mut(&mut self, id: u128) -> &mut Body {
        &mut self
            .bodies
            .iter_mut()
            .find(|entry| entry.id == StableId(id))
            .expect("body present")
            .body
    }
    pub(crate) fn body(&self, id: u128) -> &Body {
        &self
            .bodies
            .iter()
            .find(|entry| entry.id == StableId(id))
            .expect("body present")
            .body
    }
}

pub(crate) fn entry(id: u128, body: Body) -> BodyEntry {
    BodyEntry {
        id: StableId(id),
        body,
    }
}

pub(crate) fn turn(x: f32, y: f32) -> Rotation {
    Rotation::from_direction(v(x, y)).expect("direction")
}
