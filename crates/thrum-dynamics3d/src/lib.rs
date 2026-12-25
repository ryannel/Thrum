//! Rigid bodies in 3D, stepped in the portable rules profile so that every device that
//! steps the same bodies from the same inputs gets the same result, tick for tick.
//!
//! This is the kernel `DYNAMICS-3D` selected from WP1's solver trial: a soft-constraint
//! solver with sub-steps after Box2D 3's soft step, written over `SIM-3D`'s shapes,
//! local-frame contact manifolds and `FixedLevel` primitives. Every operation on a body's
//! state is one the profile allows (add, subtract, multiply, divide and square root, each
//! rounded once). A body's turn is a unit quaternion, a [`Turn`], advanced by
//! multiplication and renormalised with a square root, so the step calls no sine or cosine.
//!
//! Bodies, the joints between them, retained sub-shape contact manifolds and active sensor
//! overlaps are world state, the last two held in [`Contacts`]. The `ColliderIndex` the step
//! builds is derived and rebuilt every tick, so the next tick depends on the bodies, joints and
//! contacts alone.

mod body;
mod car;
mod contacts;
mod inertia;
mod joint;
pub mod limbs;
mod step;
mod turn;

pub use body::{Body, BodyError, BodyKind, BodyShape, BodyState, Mass, Riding};
pub use car::{Axle, Car, CarEntry, CarError, CarReading, Wheel, Wish};
pub use contacts::{
    ContactEntry, ContactEvent, ContactEventKind, ContactKey, ContactPartner, ContactPoint,
    ContactTarget, Contacts, Press, SensorOverlap, event_id,
};
pub use inertia::Inertia;
pub use joint::{
    Aim, Frame, Joint, JointEntry, JointError, JointId, JointKind, Motor, Reading, Spring,
};
pub use step::{
    BodyEntry, BodyStep, Joined, JointBreak, LevelInput, Material, Settings, StepError, StepStats,
};
pub use turn::Turn;

pub use thrum_sim3d::{
    CompoundShape, ContactManifold, FixedLevel, FixedPrimitive, Heightfield, ManifoldPoint,
    MeshPlacement, MeshSource, PartShape, PartSlot, Piece, PieceBuilder, PlacedPart, ShapePart,
    UnitTurn, Vector3, contact_manifold,
};

#[doc(hidden)]
pub const SIMULATION_BUILD: &str = env!("THRUM_SIMULATION_BUILD");
