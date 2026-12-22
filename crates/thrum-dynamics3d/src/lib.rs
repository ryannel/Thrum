//! Rigid bodies in 3D, stepped in the portable rules profile so that every device that
//! steps the same bodies from the same inputs gets the same result, tick for tick.
//!
//! This is the kernel `DYNAMICS-3D` tried against Rapier and Jolt: a soft-constraint
//! solver with sub-steps after Box2D 3's soft step, written over `SIM-3D`'s shapes and
//! pair tests. Every operation on a body's state is one the profile allows (add,
//! subtract, multiply, divide and square root, each rounded once). A body's turn is a
//! unit quaternion, a [`Turn`], advanced by multiplication and renormalised with a square
//! root, so the step calls no sine or cosine.
//!
//! A body is world state, and so is a touching pair's contact: its points and the
//! impulses the solver left on them, held in [`Contacts`]. The index the step builds is
//! derived and rebuilt every tick, so the next tick depends on the bodies and the
//! contacts alone, and a game that keeps both in its world has the digest, the undo
//! journal and a baseline cover them.
//!
//! The first stretch steps spheres against spheres. Box contacts need `SIM-3D`'s contact
//! manifold, which a later work package adds, and the step refuses such a pair by name
//! rather than letting the boxes pass through each other.

mod body;
mod contacts;
mod inertia;
mod step;
mod turn;

pub use body::{Body, BodyError, BodyKind, BodyShape, Mass};
pub use contacts::{ContactPair, ContactPoint, Contacts};
pub use inertia::Inertia;
pub use step::{BodyEntry, BodyStep, Settings, StepError, StepStats};
pub use turn::Turn;

pub use thrum_sim3d::{
    CompoundShape, PartShape, PartSlot, PlacedPart, ShapePart, UnitTurn, Vector3,
};
