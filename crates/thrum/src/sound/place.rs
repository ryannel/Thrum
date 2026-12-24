//! Where a sound is, and who hears it.

use crate::{Camera2d, Spot3d, Vec2, Vec3, frame::camera3d::View, frame::spot::Spot as On, vec3};

/// Where the pan softens near the listener, in world units.
const NEAR: f32 = 1.0;

/// How far off the air of a 3D scene has taken half the treble, in metres.
const AIR: f32 = 40.0;

/// A place a sound comes from: a [`Vec2`] in a 2D scene, a [`Vec3`], `[f32; 3]` or [`Spot3d`] in a
/// 3D one. A sound on a [`Spot3d`] starts where the picture has the spot, and stays there.
///
/// ```
/// use thrum::prelude::*;
/// fn bang(audio: &mut Audio, place: impl Into<thrum::SoundSpot>) {
///     audio.play(SoundAsset::new("sounds/bang")).at(place);
/// }
/// fn both(mut audio: Audio) { bang(&mut audio, vec2(3, 0)); bang(&mut audio, vec3(0, 1, -4)); }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundSpot(pub(super) Spot);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Spot {
    Flat(Vec2),
    Deep(Vec3),
    /// A point of an entity's model, known once every frame function has run.
    On(Spot3d),
}

impl From<Vec2> for SoundSpot {
    fn from(place: Vec2) -> Self {
        Self(Spot::Flat(place))
    }
}

impl From<Vec3> for SoundSpot {
    fn from(place: Vec3) -> Self {
        Self(Spot::Deep(place))
    }
}

impl From<[f32; 3]> for SoundSpot {
    fn from([x, y, z]: [f32; 3]) -> Self {
        Self(Spot::Deep(vec3(x, y, z)))
    }
}

impl From<Spot3d> for SoundSpot {
    fn from(spot: Spot3d) -> Self {
        match spot.0 {
            On::At(place) => place.into(),
            On::On(..) => Self(Spot::On(spot)),
        }
    }
}

/// The listener: where it is, which way is right, and what distance does to what it hears.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Ear {
    pub(crate) at: [f32; 3],
    pub(crate) right: [f32; 3],
    pub(crate) near: f32,
    /// Where air has taken half the treble, or zero for a scene without depth.
    pub(crate) air: f32,
}

impl Ear {
    /// The ear a 2D camera gives: its centre, facing the screen.
    pub(crate) fn flat(camera: Camera2d) -> Self {
        let [x, y] = camera.centre;
        Self {
            at: [x, y, 0.0],
            right: [1.0, 0.0, 0.0],
            near: NEAR,
            air: 0.0,
        }
    }

    /// The ear a 3D camera gives: its eye, turned as it looks.
    pub(crate) fn deep(view: View) -> Self {
        Self {
            at: view.eye,
            right: view.right(),
            near: NEAR,
            air: AIR,
        }
    }

    pub(super) fn distance(self, place: [f32; 3]) -> f64 {
        let square = |axis: usize| (f64::from(place[axis]) - f64::from(self.at[axis])).powi(2);
        (square(0) + square(1) + square(2)).sqrt()
    }

    #[cfg(feature = "sound")]
    pub(super) fn is_finite(self) -> bool {
        self.at
            .iter()
            .chain(&self.right)
            .all(|part| part.is_finite())
    }

    #[cfg(feature = "sound")]
    pub(super) fn same_bits(self, other: Self) -> bool {
        let bits = |ear: Self| {
            let [x, y, z] = ear.at;
            let [a, b, c] = ear.right;
            [x, y, z, a, b, c, ear.near, ear.air].map(f32::to_bits)
        };
        bits(self) == bits(other)
    }
}
