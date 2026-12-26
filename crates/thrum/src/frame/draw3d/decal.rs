//! Flat pictures on whatever is there: holes, scorches, blood.
use std::{cell::RefCell, collections::VecDeque, panic::Location};

use glam::{Quat, Vec3 as Point};

use crate::{Entity, Seconds, Spot3d, SpriteAsset, made::Made};

use super::{
    Caller, Draw3d, Drawings, Frame3d, Lasting, Looks, Settling, drawings, finite, length, unit,
};

/// The most decals that a screen keeps. The oldest gives way.
pub(crate) const MOST: usize = 256;

struct Decal {
    sprite: SpriteAsset,
    spot: Spot3d,
    normal: [f32; 3],
    size: f32,
    turn: f32,
    /// The way of its top, where a game says so.
    top: Option<Point>,
    lasting: Lasting,
    on: Option<Entity>,
    /// Where it is, once a picture has found that: in the frame of what it is on, or in the world.
    lies: Option<Lies>,
    caller: Caller,
}

#[derive(Clone, Copy)]
struct Lies {
    at: Point,
    normal: Point,
    right: Point,
}

#[derive(Default)]
pub(super) struct Decals(VecDeque<Decal>);

#[cfg(feature = "multiplayer")]
impl Decals {
    pub(super) fn renumber(
        &mut self,
        renumbered: &crate::game::multiplayer::prediction::births::Renumbered,
    ) {
        self.0.retain_mut(|decal| {
            let on = decal.on.map(|on| renumbered.of(on));
            decal.on = on.flatten();
            decal.spot.renumber(renumbered) && on != Some(None)
        });
    }
}

/// A decal of this picture, as its host draws it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shown {
    pub(crate) drawn: DrawnDecal,
    /// The way of its picture's right side, square to the normal.
    pub(crate) right: [f32; 3],
    #[cfg_attr(
        not(all(
            feature = "dev",
            feature = "play",
            any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
        )),
        expect(dead_code, reason = "only a tool beside a drawn game asks")
    )]
    pub(crate) made: Made,
}

/// A decal of the last 3D picture, returned by [`crate::TestScreen::decals`].
///
/// ```
/// fn place(decal: &thrum::DrawnDecal) -> [f32; 3] { decal.at }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct DrawnDecal {
    /// The frame it shows.
    ///
    /// ```
    /// fn sprite(decal: &thrum::DrawnDecal) -> thrum::SpriteAsset { decal.sprite }
    /// ```
    pub sprite: SpriteAsset,
    /// Its middle in the world, as this picture shows what it is on.
    ///
    /// ```
    /// fn low(decal: &thrum::DrawnDecal) -> bool { decal.at[1] < 0.5 }
    /// ```
    pub at: [f32; 3],
    /// The way out of the surface.
    ///
    /// ```
    /// fn on_the_floor(decal: &thrum::DrawnDecal) -> bool { decal.normal[1] > 0.9 }
    /// ```
    pub normal: [f32; 3],
    /// Its width in metres.
    ///
    /// ```
    /// fn size(decal: &thrum::DrawnDecal) -> f32 { decal.size }
    /// ```
    pub size: f32,
    /// How much of it is left, from 1 to 0 in its last second.
    ///
    /// ```
    /// fn fading(decal: &thrum::DrawnDecal) -> bool { decal.alpha < 1.0 }
    /// ```
    pub alpha: f32,
    /// What it is on, if that is an entity.
    ///
    /// ```
    /// fn on(decal: &thrum::DrawnDecal) -> Option<thrum::Entity> { decal.on }
    /// ```
    pub on: Option<Entity>,
}

impl Draw3d<'_> {
    /// Put a flat picture on whatever is at a place, with the surface's normal: a bullet hole, a
    /// scorch, blood. It is lit as the surface is. A frame the game has no sheet for shows as a
    /// soft dark spot.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const HOLE: SpriteAsset = SpriteAsset::new("marks/hole");
    /// #[derive(Event)] struct Hit { at: Vec3, wall: Vec3, on: Option<Entity> }
    /// fn holes(hits: Events<Hit>, mut draw: Draw3d) {
    ///     for hit in hits.read() { draw.decal(HOLE, hit.at, hit.wall).size(0.08).on(hit.on); }
    /// }
    /// ```
    #[track_caller]
    pub fn decal(
        &mut self,
        sprite: SpriteAsset,
        at: impl Into<Spot3d>,
        normal: impl Into<[f32; 3]>,
    ) -> DecalDraw<'_> {
        let mut all = drawings(self.looks);
        all.decals.0.push_back(Decal {
            sprite,
            spot: at.into(),
            normal: normal.into(),
            size: 0.2,
            turn: 0.0,
            top: None,
            lasting: Lasting {
                time: Some(60.0),
                since: None,
            },
            on: None,
            lies: None,
            caller: Location::caller(),
        });
        DecalDraw {
            back: all.decals.0.len() - 1,
            looks: self.looks,
        }
    }
}

/// A decal just put on a surface of a 3D scene.
///
/// ```
/// use thrum::prelude::*;
/// fn scorch(mut draw: Draw3d, at: Vec3) {
///     draw.decal(SpriteAsset::new("marks/scorch"), at, Vec3::UP).size(1.4).turn(0.8);
/// }
/// ```
pub struct DecalDraw<'a> {
    looks: &'a RefCell<Looks>,
    back: usize,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "the decal is there already, and each call only refines it"
)]
impl DecalDraw<'_> {
    fn edit(self, change: impl FnOnce(&mut Decal)) -> Self {
        change(&mut drawings(self.looks).decals.0[self.back]);
        self
    }

    /// Its width in metres: 0.2 unless set. A frame that is not square keeps its shape.
    ///
    /// ```
    /// fn small(decal: thrum::DecalDraw) { decal.size(0.08); }
    /// ```
    pub fn size(self, size: f32) -> Self {
        self.edit(|decal| decal.size = finite([size; 3])[0].max(0.0))
    }

    /// Turn it on the surface, counterclockwise in radians, so that no two look alike.
    ///
    /// ```
    /// fn turned(decal: thrum::DecalDraw) { decal.turn(1.2); }
    /// ```
    pub fn turn(self, radians: f32) -> Self {
        self.edit(|decal| decal.turn = finite([radians; 3])[0])
    }

    /// Lay its top the way of a direction of the world, along the surface: a footprint the way that
    /// the foot points, a skid the way that it went. [`turn`](Self::turn) turns it from there.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const PRINT: SpriteAsset = SpriteAsset::new("marks/shoe");
    /// fn prints(steps: Footsteps, mut draw: Draw3d) {
    ///     for step in steps.read() {
    ///         draw.decal(PRINT, step.place, step.normal).size(0.12).towards(step.facing);
    ///     }
    /// }
    /// ```
    pub fn towards(self, way: impl Into<[f32; 3]>) -> Self {
        let way = Point::from_array(finite(way.into()));
        self.edit(|decal| decal.top = Some(way))
    }

    /// How long it stays, a minute unless set. It fades in its last second.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn brief(decal: thrum::DecalDraw) { decal.lasting(seconds(5)); }
    /// ```
    pub fn lasting(self, time: Seconds) -> Self {
        self.edit(|decal| decal.lasting.time = Some(length(time)))
    }

    /// Let it move with the entity it hit, and go when that goes. It takes an entity or an
    /// `Option` of one, such as the `entity` of a ray's hit, which is `None` for the level.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn on_crate(decal: thrum::DecalDraw, hit: Option<Entity>) { decal.on(hit); }
    /// ```
    pub fn on(self, entity: impl Into<Option<Entity>>) -> Self {
        self.edit(|decal| decal.on = entity.into())
    }
}

impl Decal {
    /// Where it lies, from the place and the normal it was given in the world.
    fn lie(&self, at: [f32; 3], frame: Option<Frame3d>) -> Lies {
        let normal = unit(self.normal);
        // The picture's top is up on a wall, and away from +z on the ground.
        let up = if normal.y.abs() > 0.99 {
            Point::NEG_Z
        } else {
            Point::Y
        };
        let along = self.top.map(|top| top - normal * top.dot(normal));
        let up = along.filter(|top| top.length() > 1e-3).unwrap_or(up);
        let right = up.cross(normal).normalize_or(Point::X);
        let right = Quat::from_axis_angle(normal, self.turn) * right;
        frame.map_or(
            Lies {
                at: Point::from_array(at),
                normal,
                right,
            },
            |frame| Lies {
                at: frame.point_in(at),
                normal: frame.turn.conjugate() * normal,
                right: frame.turn.conjugate() * right,
            },
        )
    }

    fn shown(&mut self, picture: &Settling<'_>) -> Result<Option<Shown>, Lost> {
        if !self.lasting.shows(picture.now) {
            return Err(Lost::Ended);
        }
        let standing = picture.showing.standing;
        if self.on.is_some_and(|on| standing.handle(on).is_none()) {
            return Err(Lost::Ended);
        }
        // The hit was found in the world as the last tick left it, and the picture can be before
        // that, so it is the tick's place that the hole is put on.
        let lies = if let Some(lies) = self.lies {
            lies
        } else {
            let place = picture.place(self.spot).ok_or(Lost::Nowhere)?;
            let frame = self
                .on
                .and_then(|on| Frame3d::of(picture.showing, on, false));
            if frame.is_none() {
                self.on = None;
            }
            *self.lies.insert(self.lie(place.at, frame))
        };
        let mut shown = Shown {
            drawn: DrawnDecal {
                sprite: self.sprite,
                at: lies.at.to_array(),
                normal: lies.normal.to_array(),
                size: self.size,
                alpha: self.left(picture.now),
                on: self.on,
            },
            right: lies.right.to_array(),
            made: self.caller.into(),
        };
        if let Some(on) = self.on {
            // Hidden, it hides its decals too.
            let Some(frame) = Frame3d::of(picture.showing, on, true) else {
                return Ok(None);
            };
            shown.drawn.at = frame.point_out(lies.at).to_array();
            shown.drawn.normal = (frame.turn * lies.normal).to_array();
            shown.right = (frame.turn * lies.right).to_array();
        }
        Ok(Some(shown))
    }

    /// How much of it is left: it goes in its last second, or over all of a shorter time.
    fn left(&self, now: f64) -> f32 {
        let time = self.lasting.time.unwrap_or_default();
        let left = (time - self.lasting.age(now)) / time.clamp(1e-3, 1.0);
        #[expect(clippy::cast_possible_truncation, reason = "a share from 0 to 1")]
        let left = left.clamp(0.0, 1.0) as f32;
        left
    }
}

enum Lost {
    /// It has shown for as long as it lasts, or what it was on is gone.
    Ended,
    Nowhere,
}

impl Drawings {
    pub(super) fn settle_decals(&mut self, picture: &Settling<'_>) {
        self.shown_decals.clear();
        let mut all = std::mem::take(&mut self.decals);
        let spare = all.0.len().saturating_sub(MOST);
        all.0.drain(..spare);
        all.0.retain_mut(|decal| match decal.shown(picture) {
            Ok(shown) => {
                self.shown_decals.extend(shown);
                true
            }
            Err(Lost::Ended) => false,
            Err(Lost::Nowhere) => {
                self.lost("decal", decal.spot, decal.caller);
                false
            }
        });
        self.decals = all;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_top_lies_along_the_surface_the_way_it_is_told() {
        let decal = |normal: [f32; 3], top: Option<[f32; 3]>| Decal {
            sprite: SpriteAsset::new("marks/shoe"),
            spot: [0.0; 3].into(),
            normal,
            size: 0.2,
            turn: 0.0,
            top: top.map(Point::from_array),
            lasting: Lasting {
                time: None,
                since: None,
            },
            on: None,
            lies: None,
            caller: Location::caller(),
        };
        let right = |decal: &Decal| decal.lie([0.0; 3], None).right;
        let near = |a: Point, b: Point| assert!(a.distance(b) < 1e-5, "{a} and {b}");
        let flat = [0.0, 1.0, 0.0];
        near(right(&decal(flat, None)), Point::X);
        near(right(&decal(flat, Some([0.0, 0.0, -1.0]))), Point::X);
        near(right(&decal(flat, Some([1.0, 0.0, 0.0]))), Point::Z);
        // Up a slope that rises to the north, and where the way goes into the surface.
        let slope = [0.0, 0.8, 0.6];
        near(right(&decal(slope, Some([0.0, 0.0, -1.0]))), Point::X);
        near(right(&decal(flat, Some([0.0, 1.0, 0.0]))), Point::X);
    }
}
