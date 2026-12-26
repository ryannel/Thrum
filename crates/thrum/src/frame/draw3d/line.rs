//! Tracers and lines, and the joints that every line of a picture is drawn from.
use std::{cell::RefCell, panic::Location};

use glam::Vec3 as Point;

use crate::{Color, Seconds, Spot3d, frame::sight::Sight, made::Made};

use super::{Caller, Draw3d, Drawings, Lasting, Looks, Settling, drawings, finite, length};

/// A tracer is a warm white.
const WARM: Color = Color::rgb(1.0, 0.72, 0.38);
/// How bright each kind is, in times the brightness of white paper in the same picture.
const TRACER_GLOW: f32 = 8.0;
const LINE_GLOW: f32 = 1.5;

/// Where a line has a corner or an end.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Joint {
    pub(crate) at: [f32; 3],
    /// The way out of the ground that a flat ribbon lies on. Any other faces the eye.
    pub(crate) up: Option<[f32; 3]>,
    /// How much of its colour is left, from 1 to 0.
    pub(crate) fade: f32,
}

/// One line of a picture, through some of its joints.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ribbon {
    pub(crate) kind: DrawnLineKind3d,
    pub(crate) first: usize,
    pub(crate) count: usize,
    pub(crate) width: f32,
    pub(crate) color: Color,
    /// In times the brightness of white paper. One that lies on the ground has none and is lit.
    pub(crate) glow: f32,
    pub(crate) flat: bool,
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

impl Ribbon {
    pub(crate) fn joints<'a>(&self, all: &'a [Joint]) -> &'a [Joint] {
        &all[self.first..self.first + self.count]
    }

    pub(crate) fn read(&self, all: &[Joint]) -> DrawnLine3d {
        DrawnLine3d {
            kind: self.kind,
            points: self.joints(all).iter().map(|joint| joint.at).collect(),
            width: self.width,
            color: self.color,
        }
    }

    pub(super) fn shows(&self, all: &[Joint], sight: &Sight) -> bool {
        self.joints(all)
            .windows(2)
            .any(|pair| sight.sees_line([pair[0].at, pair[1].at], self.width))
    }
}

/// What a line of a 3D picture was drawn with.
///
/// ```
/// fn flies(line: &thrum::DrawnLine3d) -> bool { line.kind == thrum::DrawnLineKind3d::Tracer }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DrawnLineKind3d {
    /// [`Draw3d::tracer`](crate::Draw3d::tracer).
    ///
    /// ```
    /// let _kind = thrum::DrawnLineKind3d::Tracer;
    /// ```
    Tracer,
    /// [`Draw3d::trail`](crate::Draw3d::trail).
    ///
    /// ```
    /// let _kind = thrum::DrawnLineKind3d::Trail;
    /// ```
    Trail,
    /// [`Draw3d::line`](crate::Draw3d::line).
    ///
    /// ```
    /// let _kind = thrum::DrawnLineKind3d::Line;
    /// ```
    Line,
}

/// A tracer, a trail or a line of the last 3D picture, returned by
/// [`crate::TestScreen::lines3d`].
///
/// ```
/// fn front(line: &thrum::DrawnLine3d) -> Option<&[f32; 3]> { line.points.last() }
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct DrawnLine3d {
    /// What drew it.
    ///
    /// ```
    /// fn kind(line: &thrum::DrawnLine3d) -> thrum::DrawnLineKind3d { line.kind }
    /// ```
    pub kind: DrawnLineKind3d,
    /// Its corners from the back to the front, as this picture has it.
    ///
    /// ```
    /// fn corners(line: &thrum::DrawnLine3d) -> usize { line.points.len() }
    /// ```
    pub points: Vec<[f32; 3]>,
    /// Its width in metres.
    ///
    /// ```
    /// fn wide(line: &thrum::DrawnLine3d) -> bool { line.width > 0.1 }
    /// ```
    pub width: f32,
    /// Its colour.
    ///
    /// ```
    /// fn color(line: &thrum::DrawnLine3d) -> thrum::Color { line.color }
    /// ```
    pub color: Color,
}

struct Tracer {
    from: Spot3d,
    to: Spot3d,
    /// Its two ends, once a picture found them. They stay when the gun moves on.
    ends: Option<[Point; 2]>,
    speed: f32,
    length: f32,
    width: f32,
    color: Color,
    flight: Lasting,
    caller: Caller,
}

struct Line3d {
    from: Spot3d,
    to: Spot3d,
    width: f32,
    color: Color,
    caller: Caller,
    lasting: Lasting,
}

#[derive(Default)]
pub(super) struct Lines {
    tracers: Vec<Tracer>,
    lines: Vec<Line3d>,
}

#[cfg(feature = "multiplayer")]
impl Lines {
    pub(super) fn renumber(
        &mut self,
        renumbered: &crate::game::multiplayer::prediction::births::Renumbered,
    ) {
        // One that no picture has found the ends of yet does not fly when one is gone.
        self.tracers.retain_mut(|tracer| {
            tracer.from.renumber(renumbered) & tracer.to.renumber(renumbered)
                || tracer.ends.is_some()
        });
        self.lines
            .retain_mut(|line| line.from.renumber(renumbered) & line.to.renumber(renumbered));
    }
}

impl Draw3d<'_> {
    /// Draw a bright streak that flies once from one place to another, as a tracer round does.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Event)] struct Shot { gun: Entity, to: Vec3 }
    /// fn tracers(shots: Events<Shot>, mut draw: Draw3d) {
    ///     for shot in shots.read() { draw.tracer(Spot3d::on(shot.gun, [0.0, 0.0, -0.4]), shot.to); }
    /// }
    /// ```
    #[track_caller]
    pub fn tracer(&mut self, from: impl Into<Spot3d>, to: impl Into<Spot3d>) -> TracerDraw<'_> {
        let mut all = drawings(self.looks);
        all.lines.tracers.push(Tracer {
            from: from.into(),
            to: to.into(),
            ends: None,
            speed: 300.0,
            length: 6.0,
            width: 0.02,
            color: WARM,
            flight: Lasting::default(),
            caller: Location::caller(),
        });
        TracerDraw {
            index: all.lines.tracers.len() - 1,
            looks: self.looks,
        }
    }

    /// Draw a straight line that glows, for this picture: a laser, a rope.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn sight(mut draw: Draw3d, gun: Entity, hit: Vec3) {
    ///     draw.line(Spot3d::on(gun, [0.0, 0.05, -0.3]), hit).color(Color::RED).width(0.004);
    /// }
    /// ```
    #[track_caller]
    pub fn line(&mut self, from: impl Into<Spot3d>, to: impl Into<Spot3d>) -> LineDraw3d<'_> {
        let mut all = drawings(self.looks);
        all.lines.lines.push(Line3d {
            from: from.into(),
            to: to.into(),
            width: 0.01,
            color: Color::WHITE,
            caller: Location::caller(),
            lasting: Lasting::default(),
        });
        LineDraw3d {
            index: all.lines.lines.len() - 1,
            looks: self.looks,
        }
    }
}

/// A tracer just fired in a 3D scene.
///
/// ```
/// use thrum::prelude::*;
/// fn bolt(mut draw: Draw3d, from: Vec3, to: Vec3) {
///     draw.tracer(from, to).speed(60.0).length(1.5).color(Color::GREEN);
/// }
/// ```
pub struct TracerDraw<'a> {
    looks: &'a RefCell<Looks>,
    index: usize,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "the tracer flies already, and each call only refines it"
)]
impl TracerDraw<'_> {
    fn edit(self, change: impl FnOnce(&mut Tracer)) -> Self {
        change(&mut drawings(self.looks).lines.tracers[self.index]);
        self
    }

    /// How fast it flies, in metres a second: 300 unless set.
    ///
    /// ```
    /// fn slow(tracer: thrum::TracerDraw) { tracer.speed(80.0); }
    /// ```
    pub fn speed(self, speed: f32) -> Self {
        self.edit(|tracer| tracer.speed = finite([speed; 3])[0].max(0.1))
    }

    /// How long the streak is, in metres: 6 unless set.
    ///
    /// ```
    /// fn short(tracer: thrum::TracerDraw) { tracer.length(1.0); }
    /// ```
    pub fn length(self, length: f32) -> Self {
        self.edit(|tracer| tracer.length = finite([length; 3])[0].max(0.0))
    }

    /// Its width in metres: 0.02 unless set.
    ///
    /// ```
    /// fn thick(tracer: thrum::TracerDraw) { tracer.width(0.05); }
    /// ```
    pub fn width(self, width: f32) -> Self {
        self.edit(|tracer| tracer.width = finite([width; 3])[0].max(0.0))
    }

    /// Its colour, a warm white unless set.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn green(tracer: thrum::TracerDraw) { tracer.color(Color::GREEN); }
    /// ```
    pub fn color(self, color: Color) -> Self {
        self.edit(|tracer| tracer.color = color)
    }
}

/// A line drawn in this picture of a 3D scene.
///
/// ```
/// use thrum::prelude::*;
/// fn rope(mut draw: Draw3d, hook: Entity, load: Entity) {
///     draw.line(Spot3d::on(hook, [0.0; 3]), Spot3d::on(load, [0.0, 0.5, 0.0])).width(0.03);
/// }
/// ```
pub struct LineDraw3d<'a> {
    looks: &'a RefCell<Looks>,
    index: usize,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "the line is drawn already, and each call only refines it"
)]
impl LineDraw3d<'_> {
    fn edit(self, change: impl FnOnce(&mut Line3d)) -> Self {
        change(&mut drawings(self.looks).lines.lines[self.index]);
        self
    }

    /// Its width in metres: 0.01 unless set.
    ///
    /// ```
    /// fn thick(line: thrum::LineDraw3d) { line.width(0.05); }
    /// ```
    pub fn width(self, width: f32) -> Self {
        self.edit(|line| line.width = finite([width; 3])[0].max(0.0))
    }

    /// Its colour, white unless set. It glows with it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn laser(line: thrum::LineDraw3d) { line.color(Color::RED); }
    /// ```
    pub fn color(self, color: Color) -> Self {
        self.edit(|line| line.color = color)
    }

    /// Keep it for this long on the screen's clock, between its two spots as they move.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn lightning(line: thrum::LineDraw3d) { line.lasting(seconds(0.1)); }
    /// ```
    pub fn lasting(self, time: Seconds) -> Self {
        self.edit(|line| line.lasting.time = Some(length(time)))
    }
}

impl Drawings {
    /// Add a line through `joints` to the picture.
    pub(super) fn add_ribbon(
        &mut self,
        kind: DrawnLineKind3d,
        joints: impl IntoIterator<Item = Joint>,
        width: f32,
        color: Color,
        flat: bool,
        caller: Caller,
    ) {
        let first = self.joints.len();
        self.joints.extend(joints);
        let count = self.joints.len() - first;
        // One that ends beyond all numbers has no way to go.
        let long = |pair: &[Joint]| {
            Point::from_array(pair[0].at)
                .distance_squared(pair[1].at.into())
                .is_finite()
        };
        if count < 2 || !self.joints[first..].windows(2).all(long) {
            self.joints.truncate(first);
            return;
        }
        self.ribbons.push(Ribbon {
            kind,
            first,
            count,
            width,
            color,
            glow: match kind {
                _ if flat => 0.0,
                DrawnLineKind3d::Tracer => TRACER_GLOW,
                DrawnLineKind3d::Trail | DrawnLineKind3d::Line => LINE_GLOW,
            },
            flat,
            made: caller.into(),
        });
    }

    pub(super) fn settle_lines(&mut self, picture: &Settling<'_>) {
        let mut lines = std::mem::take(&mut self.lines);
        lines.tracers.retain_mut(|tracer| {
            if tracer.ends.is_none() {
                for spot in [tracer.from, tracer.to] {
                    let Some(place) = picture.place(spot) else {
                        self.lost("tracer", spot, tracer.caller);
                        return false;
                    };
                    let at = Point::from_array(place.at);
                    tracer.ends = Some([tracer.ends.map_or(at, |[from, _]| from), at]);
                }
            }
            let Some([from, to]) = tracer.ends else {
                return false;
            };
            tracer.flight.shows(picture.now);
            #[expect(clippy::cast_possible_truncation, reason = "a flight of a few seconds")]
            let flown = tracer.flight.age(picture.now) as f32 * tracer.speed;
            let far = from.distance(to);
            if flown >= far || !far.is_finite() {
                return false;
            }
            let way = (to - from) / far;
            // It leaves whole, so that a shot across a room shows in its one picture.
            let ends = [flown, (flown + tracer.length).min(far)];
            self.add_ribbon(
                DrawnLineKind3d::Tracer,
                ends.map(|along| Joint {
                    at: (from + way * along).to_array(),
                    up: None,
                    fade: 1.0,
                }),
                tracer.width,
                tracer.color,
                false,
                tracer.caller,
            );
            true
        });
        lines.lines.retain_mut(|line| {
            if !line.lasting.shows(picture.now) {
                return false;
            }
            let mut ends = [[0.0; 3]; 2];
            for (end, spot) in ends.iter_mut().zip([line.from, line.to]) {
                let Some(place) = picture.place(spot) else {
                    // One that lasts ends with what it hangs on.
                    if line.lasting.age(picture.now) <= 0.0 {
                        self.lost("line", spot, line.caller);
                    }
                    return false;
                };
                *end = place.at;
            }
            let joints = ends.map(|at| Joint {
                at,
                up: None,
                fade: 1.0,
            });
            self.add_ribbon(
                DrawnLineKind3d::Line,
                joints,
                line.width,
                line.color,
                false,
                line.caller,
            );
            true
        });
        self.lines = lines;
    }
}
