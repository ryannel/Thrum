//! What a figure wears: its cloths, moved by the ticks its body walks.
//!
//! The cloths step on the body's pose at each tick, so a cloak hangs the same however many pictures
//! are drawn, stands still in a pause and streams already when the camera cuts to somebody who runs.
//! A picture draws every point between its places at the last two ticks.
//!
//! The kernel is code that a game without cloth does not carry: the generated asset catalog names
//! [`install`] when a model has some, and a body reaches it through [`Clothes`].
use std::sync::{Arc, OnceLock};

use glam::{Mat4, Vec3};
use thrum_animation::cloth::{Garment, Stands, Worn, put, went};

use crate::ClothLook;

/// How a wearer stands at the end of a tick, and what it did in it.
#[derive(Clone, Copy)]
pub(super) struct Moment<'a> {
    pub(super) stands: Stands<'a>,
    /// How far it went.
    pub(super) by: Vec3,
    /// How far it turned about the up axis, in radians.
    pub(super) turned: f32,
    /// Seconds in a tick.
    pub(super) dt: f32,
}

/// The cloths of one body.
pub(super) trait Clothes: Send {
    /// The same cloths in the same folds.
    fn copy(&self) -> Box<dyn Clothes>;
    /// Whether they swing. Until they start they follow the bones.
    fn swing(&self) -> bool;
    /// Start them on a body in the clip `gait`, at this share of its pace, which stood as
    /// `before` says at the tick before.
    fn start(&mut self, gait: (&str, f32), before: Stands<'_>, moment: Moment<'_>);
    /// Bring them through a tick.
    fn step(&mut self, moment: Moment<'_>);
    /// Take them along whole with a body that was put elsewhere.
    fn put(&mut self, moment: Moment<'_>);
    /// Leave them to the bones.
    fn stop(&mut self);
    /// Add the frames of a picture `share` of the way through the last tick, about the place where
    /// the wearer stands, each before `to`. Says how far the furthest point is from that place.
    fn frames(&mut self, share: f32, to: Mat4, frames: &mut Vec<[[f32; 4]; 4]>) -> f32;
    /// How the one of this name hung at the last tick, its wearer standing at `at`.
    fn look(&mut self, name: &str, at: Vec3) -> Option<ClothLook>;
}

type Make = fn(&[Arc<Garment>], f32) -> Option<Box<dyn Clothes>>;
static TAILOR: OnceLock<Make> = OnceLock::new();

/// Have this program move its cloths. The generated catalog calls it when a model has one.
pub(in crate::game) fn install() {
    let _first = TAILOR.set(|garments, size| {
        let swinging = garments.iter().filter(|garment| garment.rig().swings());
        let worn = swinging.map(|garment| Worn::new(garment, size));
        let worn = worn.collect::<Result<Vec<_>, _>>().ok()?;
        if worn.is_empty() {
            return None;
        }
        Some(Box::new(Wardrobe(worn, Vec::new())))
    });
}

/// The cloths `garments` on a body whose model is drawn at `size` times its own, or `None` for a
/// body without.
pub(super) fn dress(garments: &[Arc<Garment>], size: f32) -> Option<Box<dyn Clothes>> {
    let make = TAILOR.get().filter(|_| !garments.is_empty())?;
    make(garments, size)
}

impl Clone for Box<dyn Clothes> {
    fn clone(&self) -> Self {
        self.as_ref().copy()
    }
}

/// The cloths, and room for the frames of one picture.
#[derive(Clone)]
struct Wardrobe(Vec<Worn>, Vec<Mat4>);

impl Clothes for Wardrobe {
    fn copy(&self) -> Box<dyn Clothes> {
        Box::new(self.clone())
    }

    fn swing(&self) -> bool {
        self.0.iter().all(Worn::swings)
    }

    fn start(&mut self, gait: (&str, f32), before: Stands<'_>, moment: Moment<'_>) {
        for worn in &mut self.0 {
            worn.start(gait, [before, moment.stands], moment.by, moment.dt);
        }
    }

    fn step(&mut self, moment: Moment<'_>) {
        let went = went(moment.by, moment.turned, moment.dt);
        for worn in &mut self.0 {
            worn.step(went, moment.stands, Vec3::ZERO, moment.dt);
        }
    }

    fn put(&mut self, moment: Moment<'_>) {
        for worn in &mut self.0 {
            worn.step(put(moment.turned), moment.stands, Vec3::ZERO, moment.dt);
        }
    }

    fn stop(&mut self) {
        self.0.iter_mut().for_each(Worn::stop);
    }

    fn frames(&mut self, share: f32, to: Mat4, frames: &mut Vec<[[f32; 4]; 4]>) -> f32 {
        let Self(cloths, room) = self;
        room.clear();
        let mut furthest = 0.0_f32;
        for worn in cloths {
            worn.frames(share, room);
            furthest = worn.places().map(Vec3::length).fold(furthest, f32::max);
        }
        frames.extend(room.iter().map(|frame| (to * *frame).to_cols_array_2d()));
        furthest
    }

    fn look(&mut self, name: &str, at: Vec3) -> Option<ClothLook> {
        let mut named = self.0.iter_mut();
        let hung = named.find(|worn| worn.of().rig().name() == name)?.hung()?;
        Some(ClothLook {
            points: hung.points,
            stretch: hung.stretch,
            inside: hung.inside,
            limb: hung.limb.to_owned(),
            lowest: (at + hung.lowest).to_array(),
        })
    }
}
