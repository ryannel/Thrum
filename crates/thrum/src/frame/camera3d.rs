//! The view of a 3D scene: where a screen's camera stands, what it follows and how it moves.
//!
//! A camera settles once for every picture. It takes the point it follows from the world page the
//! picture shows and its turn from the look input of the same picture, and lands on one `View`.
//! `game/camera3d.rs` decides when.
use glam::{EulerRot, Quat, Vec3 as Point};

use crate::{Data, Entity, Level3d, Num, Seconds, Vec3, num, vec3};

mod chase;

use self::chase::Chase;
use super::{
    aim::LiveLook,
    camera::{DRAW_IN, Target, WELL_INSIDE, WIDEN, tremor},
    input::FirstLook,
    kick::{Kick, Kicks},
};

/// How the camera stands about the point it follows.
#[derive(Clone, Copy, PartialEq)]
enum Rig {
    /// At one place, looking at another.
    Fixed { eye: [f32; 3], target: [f32; 3] },
    /// At an offset in the world's axes, looking at the point.
    Beside,
    /// On a sphere about the point.
    Orbit,
    /// At the point.
    Eyes,
    /// Behind what it follows, in that thing's own frame.
    Chase,
}

/// The view of a 3D scene. A scene with one is a 3D scene.
///
/// A camera follows something, or stands still:
///
/// - [`looking_at`](Self::looking_at) stands at one point and looks at another.
/// - [`following_my_character`](Self::following_my_character) keeps an offset from the player's
///   character, for a game seen from above or from the side.
/// - [`orbiting_my_character`](Self::orbiting_my_character) stays behind the character and turns
///   about it with the player's look: a third-person view.
/// - [`eyes_of_my_character`](Self::eyes_of_my_character) looks out from the character: a
///   first-person view.
/// - [`chasing_my_character`](Self::chasing_my_character) keeps up behind a car.
///
/// A frame function changes the running camera through `Screen<Camera3d>`.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Actions)]
/// pub struct Walk { #[bind(Mouse::look_x())] pub look: Heading }
/// fn orchard(scene: &mut Scene) {
///     scene.camera(
///         Camera3d::orbiting_my_character()
///             .look(Walk::LOOK)
///             .distance(5.0)
///             .height(1.6)
///             .damping(seconds(0.12)),
///     );
/// }
/// fn aim_down_sights(mut camera: Screen<Camera3d>) { camera.fov = 25.0; }
/// ```
#[derive(Clone, Copy)]
pub struct Camera3d {
    rig: Rig,
    pub(crate) target: Target,
    pub(crate) look: Option<LiveLook>,
    /// Where the look starts: how far to the left and up, in degrees.
    first_look: Option<[f32; 2]>,
    /// The time the camera takes to close most of the gap to the point it follows, or for a
    /// chasing one to turn behind it. The player's look is never damped.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn tight(mut camera: Screen<Camera3d>) { camera.damping = Seconds::ZERO; }
    /// ```
    pub damping: Seconds,
    /// The vertical field of view in degrees, 50 unless set. A picture keeps it between 1 and 170,
    /// and a chasing camera widens it by up to 14 with its speed.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn sprint(mut camera: Screen<Camera3d>) { camera.fov = 60.0; }
    /// ```
    pub fov: f32,
    /// How close to the camera a surface can come and still show, in metres: 0.1 unless set, and
    /// 0.02 for a view from a character's eyes.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn holding_a_tool(mut camera: Screen<Camera3d>) { camera.near = 0.02; }
    /// ```
    pub near: f32,
    /// How far the view leans, in degrees: the scene turns clockwise for a positive angle.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn dizzy(mut camera: Screen<Camera3d>, frame: Frame) { camera.roll = 4.0 * frame.seconds().sin(); }
    /// ```
    pub roll: f32,
    /// How far behind the point it follows an orbiting or a chasing camera stays, in metres.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn step_back(mut camera: Screen<Camera3d>) { camera.distance = 8.0; }
    /// ```
    pub distance: f32,
    /// How far above the followed entity's transform the camera looks at, or looks from for a
    /// view from its eyes or a chase, in metres.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn crouch(mut camera: Screen<Camera3d>) { camera.height = 0.9; }
    /// ```
    pub height: f32,
    /// How far an orbiting camera, a chasing one or a view from the eyes looks up, in degrees, on
    /// top of the player's look: −15 unless set for an orbiting camera and −7 for a chasing one,
    /// which look a little down.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn look_down(mut view: Screen<Camera3d>) { view.pitch = -40.0; }
    /// ```
    pub pitch: f32,
    /// How far an orbiting camera or a view from the eyes turns to the left, in degrees, on top of
    /// the player's look or the character's own heading, as a recoil that moves the aim does. Rules
    /// that read the player's look add the same angle to it. For where a look starts, say
    /// [`first_look`](Self::first_look), and to show a place for a moment, [`look_at`](Self::look_at).
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn glance_behind(mut view: Screen<Camera3d>) { view.yaw = 180.0; }
    /// ```
    pub yaw: f32,
    /// Where the camera stands from the point it follows, in metres: along the world's axes for a
    /// camera made by `following_my_character` or `following`, and to the right, up and back of
    /// the view for the others, as for a camera over the shoulder.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn other_shoulder(mut camera: Screen<Camera3d>) { camera.offset[0] = -camera.offset[0]; }
    /// ```
    pub offset: [f32; 3],
    /// The time a shake takes to die away, 0.4 seconds unless set.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn long_shakes(mut camera: Screen<Camera3d>) { camera.shake_time = seconds(0.8); }
    /// ```
    pub shake_time: Seconds,
    /// The tracked point and turn, `None` until the camera has settled once.
    track: Option<Track>,
    /// The last look, in radians, which holds while a menu has the player's input.
    turn: [f32; 2],
    shake: Option<Shake>,
    kicks: Kicks,
    cut: bool,
    ease: Option<Ease>,
    lent: Option<Lent>,
    shown: View,
    /// How far it has lately moved and turned in a picture, as [`View::way_to`] gives it.
    pace: [f32; 2],
    viewport: Option<[f32; 2]>,
    /// The bend of the lens this picture is seen through.
    bend: f32,
}

/// What a damped camera follows, and where it has come to.
#[derive(Clone, Copy, PartialEq)]
struct Track {
    point: [f32; 3],
    /// The followed point of the last picture, which the point runs toward.
    wish: [f32; 3],
    /// The heading of a camera with no look, in unwrapped radians.
    yaw: f32,
    yaw_wish: f32,
    /// How many metres nearer than its rig says an orbiting camera stands, for what is behind it.
    drawn_in: f32,
    /// How many metres nearer it stands so that nothing low hides the character's legs.
    tucked: f32,
    /// The middle of the followed body, from its transform.
    middle: Option<[f32; 3]>,
    /// How far an orbiting camera's pivot is brought from its height toward the middle of the
    /// body, in metres, for what is over or under it.
    lowered: f32,
    chase: Option<Chase>,
    /// How far a camera that keeps several people in view stands from their middle.
    back: Option<f32>,
}

#[derive(Clone, Copy)]
struct Shake {
    amount: f32,
    start: Option<f32>,
}

#[derive(Clone, Copy)]
struct Ease {
    from: View,
    duration: f32,
    elapsed: f32,
}

/// Where a frame function has the camera look for as long as it says so.
#[derive(Clone, Copy, PartialEq)]
struct Lent {
    /// Where the camera stands meanwhile, or nothing to turn where it is.
    eye: Option<[f32; 3]>,
    place: [f32; 3],
    /// How long the view takes to go there, and to come back.
    over: f32,
    /// How far it is on the way, from 0 at the player's own view to 1.
    share: f32,
    /// Whether the picture that is being made says so.
    asked: bool,
}

/// Where a picture is seen from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    pub(crate) eye: [f32; 3],
    pub(crate) rotation: Quat,
    /// Vertical field of view in degrees.
    pub(crate) fov: f32,
    pub(crate) near: f32,
    /// How far the lens bows straight lines outward, as [`Lens::bend`](crate::Lens) has it.
    pub(crate) bend: f32,
}

impl View {
    pub(crate) fn forward(self) -> [f32; 3] {
        (self.rotation * Point::NEG_Z).to_array()
    }

    pub(crate) fn right(self) -> [f32; 3] {
        (self.rotation * Point::X).to_array()
    }

    #[cfg(any(feature = "play", test))]
    pub(crate) fn up(self) -> [f32; 3] {
        (self.rotation * Point::Y).to_array()
    }

    /// Where a world point shows, in pixels from the top left. `None` behind the view.
    pub(crate) fn pixel(self, point: [f32; 3], extent: [f32; 2]) -> Option<[f32; 2]> {
        let away = Point::from_array(point) - Point::from_array(self.eye);
        let seen = self.rotation.conjugate() * away;
        if -seen.z < self.near {
            return None;
        }
        let scale = 1.0 / (self.fov.to_radians() * 0.5).tan() / -seen.z;
        let wide = extent[0] / extent[1];
        let flat = [seen.x * scale, -seen.y * scale];
        let [across, down] = super::lens::bent(self.bend, flat, wide.hypot(1.0));
        Some([
            (across + wide) * extent[1] * 0.5,
            (down + 1.0) * extent[1] * 0.5,
        ])
    }

    /// The edge of the picture in the direction of a point that is off it, in shares of the picture
    /// from the top left. A point behind is to a side.
    pub(crate) fn way_off(self, point: [f32; 3]) -> [f32; 2] {
        let away = Point::from_array(point) - Point::from_array(self.eye);
        let seen = self.rotation.conjugate() * away;
        let [across, down] = [seen.x, -seen.y];
        // Straight behind there is no way to tell, and down is where a player looks for it.
        let far = across.abs().max(down.abs());
        if far <= 1e-6 {
            return [0.5, 1.0];
        }
        [across, down].map(|side| f32::midpoint(side / far, 1.0))
    }

    fn between(self, to: Self, fraction: f32) -> Self {
        let blend = |from: f32, to: f32| from + (to - from) * fraction;
        Self {
            eye: std::array::from_fn(|axis| blend(self.eye[axis], to.eye[axis])),
            rotation: self.rotation.slerp(to.rotation, fraction),
            fov: blend(self.fov, to.fov),
            near: blend(self.near, to.near),
            bend: to.bend,
        }
    }

    /// How far `to` is moved from here, in metres, and turned, in radians.
    fn way_to(self, to: Self) -> [f32; 2] {
        [
            Point::from_array(self.eye).distance(Point::from_array(to.eye)),
            self.rotation.angle_between(to.rotation),
        ]
    }
}

/// The followed entity in one picture.
#[derive(Clone, Copy)]
pub(crate) struct Followed {
    pub(crate) pose: crate::Pose3d,
    /// The middle of its collider, from its transform. Nothing solid is there.
    pub(crate) middle: Option<[f32; 3]>,
    /// How far from the point the furthest of several characters is, along each axis.
    pub(crate) reach: [f32; 3],
    /// Land on it with no ease: it was teleported, or it is a new character.
    pub(crate) snap: bool,
    /// Its velocity in the last tick, for a camera that lands behind it on its way.
    pub(crate) velocity: [f32; 3],
    /// How long it has moved since the last picture, in seconds: not at all while the world stands
    /// still, however many pictures show it. `None` when the last picture does not lead up to this.
    pub(crate) moved: Option<f32>,
}

/// What stands about a camera in the scene.
#[derive(Clone, Copy, Default)]
pub(crate) struct Room<'t> {
    /// The height of the scene's level ground.
    pub(crate) ground: Option<f32>,
    pub(crate) level: Option<Level3d<'t>>,
}

impl Room<'_> {
    /// How much of the way between two points a ball can go, from none to one.
    pub(crate) fn clear_way(&self, from: Point, to: Point, radius: f32) -> f32 {
        let floor = self
            .ground
            .map_or(f32::NEG_INFINITY, |ground| ground + radius);
        let over = if to.y >= floor {
            1.0
        } else if from.y > floor {
            (floor - from.y) / (to.y - from.y)
        } else {
            0.0
        };
        let in_level = |level: Level3d<'_>| {
            let [from, to] = [from, to].map(|at| vec3(at.x, at.y, at.z));
            level.clear_way(from, to, num(radius)).float()
        };
        self.level.map_or(1.0, in_level).min(over)
    }

    /// How far along `way` from a pivot the eye can go and see a point, up to `reach`. It gives the
    /// whole reach where standing half as far would not show the point either.
    fn sees_from(&self, point: Point, pivot: Point, way: Point, reach: f32) -> f32 {
        let sees = |far: f32| self.clear_way(point, pivot + way * far, SPARE) >= 1.0;
        if sees(reach) || !sees(reach * CLOSE) {
            return reach;
        }
        let (mut near, mut far) = (reach * CLOSE, reach);
        // To a millimetre or two from the usual few metres.
        for _ in 0..11 {
            let middle = near.midpoint(far);
            if sees(middle) {
                near = middle;
            } else {
                far = middle;
            }
        }
        near
    }

    /// Where a ball can stand at the middle of a body, and how large it can be. In a tight place it
    /// stands up from there by its radius, and is smaller where even that is not clear.
    fn stand(&self, middle: Point, radius: f32, corner: f32) -> (Point, f32) {
        let sizes = [radius, corner, corner / 2.0, corner / 4.0, corner / 8.0];
        for size in sizes {
            for at in [middle, middle + Point::Y * size] {
                if self.clear_way(at, at, size + 2.0 * SPARE) >= 1.0 {
                    return (at, size);
                }
            }
        }
        (middle, corner / 8.0)
    }
}

/// A camera moved or turned further than this in one picture, in metres and radians, has jumped,
/// unless it goes on as it did: a jump is also more than this many times its pace, of which each
/// picture leaves so much.
const JUMP: [f32; 2] = [2.0, 0.5];
const JUMP_PACE: f32 = 4.0;
const PACE_KEPT: f32 = 0.8;
/// An orbiting camera keeps at least this far from the ground and walls, in metres.
const CLEARANCE: f32 = 0.2;
/// How much wider the way to an orbiting camera's pivot is than the way back from it, in metres, so
/// that the way back does not start against what stopped the pivot.
const SPARE: f32 = 0.01;
/// An orbiting camera that a ceiling brings closer than this part of its distance looks at the
/// middle of the body instead of at its height, where there is more room. Nor does it come closer
/// than this to show the legs.
const CLOSE: f32 = 0.5;
/// How far up from the feet to the middle of the body an orbiting camera keeps in sight.
const SHINS: f32 = 0.4;
/// The time an orbiting camera takes to go most of the way to where it sees them.
const TUCK_IN: f32 = 0.5;
/// The time an orbiting camera takes to go most of the way back once nothing is behind it.
const BACK_OUT: f32 = 0.3;
/// The renderer places nothing further than this from the world's origin, in metres.
const FURTHEST: f32 = 1e6;
/// The degrees a shake of one metre turns the view, so that far things shake too.
const SHAKE_TURN: f32 = 4.0;
/// Short of straight up, where a view has no upright, and where an `Aim` stops too.
const STEEPEST: f32 = crate::input::aim::STEEPEST;
/// The window a picture is assumed to fill before any screen has reported one.
const DEFAULT_EXTENT: [f32; 2] = [1280.0, 720.0];

impl Default for Camera3d {
    fn default() -> Self {
        Self::looking_at([0.0, 3.0, 8.0], [0.0, 1.0, 0.0])
    }
}

impl Camera3d {
    const fn new(rig: Rig, target: Target) -> Self {
        Self {
            rig,
            target,
            look: None,
            first_look: None,
            damping: Seconds::ZERO,
            fov: 50.0,
            near: 0.1,
            roll: 0.0,
            distance: 5.0,
            height: 0.0,
            pitch: 0.0,
            yaw: 0.0,
            offset: [0.0; 3],
            shake_time: Seconds::lit(0.4),
            track: None,
            turn: [0.0; 2],
            shake: None,
            kicks: Kicks::NONE,
            cut: false,
            ease: None,
            lent: None,
            shown: View {
                eye: [0.0, 3.0, 8.0],
                rotation: Quat::IDENTITY,
                fov: 50.0,
                near: 0.1,
                bend: 0.0,
            },
            pace: [0.0; 2],
            viewport: None,
            bend: 0.0,
        }
    }

    /// Stand at one point and look at another.
    ///
    /// A frame function that moves the camera along a path of its own puts one of these in the
    /// screen for every picture. A move of more than two metres in one picture is a cut, unless the
    /// camera has been going about as fast.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _camera = Camera3d::looking_at([4.0, 3.0, 8.0], [0.0, 1.0, 0.0]);
    /// fn fly_by(mut camera: Screen<Camera3d>, frame: Frame) {
    ///     *camera = Camera3d::looking_at([frame.in_scene(), 3.0, 8.0], [0.0, 1.0, 0.0]);
    /// }
    /// ```
    pub fn looking_at(eye: [f32; 3], target: [f32; 3]) -> Self {
        let mut camera = Self::new(Rig::Fixed { eye, target }, Target::Point);
        camera.shown = camera.view_from(Point::ZERO, 0.0, None, 0.0);
        camera
    }

    /// Look at everybody who plays at this machine from the side that
    /// [`looking_at`](Self::looking_at) gave, and stand further back while they are far apart:
    /// until the view is this many metres across where they are. For a picture that several people
    /// share.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn arena(scene: &mut Scene) {
    ///     scene.camera(
    ///         Camera3d::looking_at([0.0, 9.0, 9.0], [0.0, 0.0, 0.0]).keeping_us_in_view(30.0),
    ///     );
    ///     scene.split(Split::shared());
    /// }
    /// ```
    #[must_use]
    pub const fn keeping_us_in_view(mut self, widest: f32) -> Self {
        self.target = Target::Us(super::camera::Us::until(widest));
        self
    }

    /// Follow this screen's character from a fixed side, and hold the view while it has none.
    /// [`offset`](Self::offset) says where the camera stands from it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _from_above = Camera3d::following_my_character().offset(0.0, 12.0, 7.0);
    /// ```
    pub const fn following_my_character() -> Self {
        Self {
            offset: [0.0, 2.0, 6.0],
            ..Self::new(Rig::Beside, Target::Character)
        }
    }

    /// Follow a particular entity from a fixed side, as
    /// [`following_my_character`](Self::following_my_character) follows the character.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn watch(ball: Entity) -> Camera3d { Camera3d::following(ball).offset(0.0, 3.0, 6.0) }
    /// ```
    pub const fn following(entity: Entity) -> Self {
        Self {
            target: Target::Entity(entity),
            ..Self::following_my_character()
        }
    }

    /// Stay behind this screen's character and turn about it: a third-person view.
    ///
    /// The player's look turns it, once [`look`](Self::look) names the action. Without one it
    /// stays behind the way the character faces, which suits a car or a plane.
    ///
    /// It never goes under the ground or into what the level both shows and makes solid: it stands
    /// nearer the character while something is behind it, looks at the middle of the character's
    /// [`Collider3d`](crate::Collider3d) under a low roof, and goes gently back. A piece from
    /// [`LevelMut3d::place`](crate::LevelMut3d::place) is not solid and a box from
    /// [`LevelMut3d::add_box`](crate::LevelMut3d::add_box) is not drawn, so neither stops it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)]
    /// pub struct Walk { #[bind(Mouse::look_x())] pub look: Heading }
    /// let _camera = Camera3d::orbiting_my_character().look(Walk::LOOK).distance(5.0).height(1.6);
    /// ```
    pub const fn orbiting_my_character() -> Self {
        Self {
            height: 1.6,
            pitch: -15.0,
            ..Self::new(Rig::Orbit, Target::Character)
        }
    }

    /// Keep up behind this screen's character as it drives: a view for a car.
    ///
    /// It stays at its [`distance`](Self::distance) and [`height`](Self::height) at any speed, and
    /// eases only its turn, in 0.16 seconds unless [`damping`](Self::damping) says. In a slide it
    /// looks part of the way to where the car goes, under the brakes the car comes nearer, and as it
    /// goes faster the view widens. Ground, walls and roofs bring it in, as they do an orbiting
    /// camera. The player's look does not turn it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _camera = Camera3d::chasing_my_character().distance(7.0).height(2.0);
    /// ```
    pub const fn chasing_my_character() -> Self {
        Self {
            damping: Seconds::lit(chase::TURNS as f64),
            distance: 7.0,
            height: 2.0,
            pitch: -7.0,
            ..Self::new(Rig::Chase, Target::Character)
        }
    }

    /// Look out from this screen's character: a first-person view. Without a
    /// [`look`](Self::look) it faces and leans as the character does, for a cockpit.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)]
    /// pub struct Walk { #[bind(Mouse::look_x())] pub look: Heading }
    /// let _camera = Camera3d::eyes_of_my_character().look(Walk::LOOK).height(1.7);
    /// ```
    pub const fn eyes_of_my_character() -> Self {
        Self {
            height: 1.6,
            near: 0.02,
            ..Self::new(Rig::Eyes, Target::Character)
        }
    }

    /// Turn the view with this action, which the rules read too. The view turns in the same
    /// picture as the player's hand, before the next tick. An [`Aim`](crate::Aim) looks up and
    /// down as well; a `Heading` only turns.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)]
    /// pub struct Walk { #[bind(Mouse::look(), Pad::RIGHT_STICK)] pub look: Aim }
    /// let _camera = Camera3d::eyes_of_my_character().look(Walk::LOOK);
    /// ```
    #[must_use]
    pub fn look<A: crate::__derive::ScreenActions, T: crate::__derive::Look>(
        mut self,
        action: crate::Action<A, T>,
    ) -> Self {
        self.look = Some(LiveLook::of(action));
        self
    }

    /// Have the player look this way whenever the scene begins: so far to the left and up, in
    /// degrees, as [`Aim`](crate::Aim) counts them. From there the player's own hand turns the look.
    ///
    /// It is the look itself that starts there, which the rules read too, so nothing else has to know
    /// of it. Without it a look goes on from the scene before. A camera with no [`look`](Self::look) to
    /// start is refused.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)]
    /// pub struct Walk { #[bind(Mouse::look(), Pad::RIGHT_STICK)] pub look: Aim }
    /// // The bed is behind you, and the door is to the right.
    /// let _camera = Camera3d::eyes_of_my_character().look(Walk::LOOK).first_look(-72.0, 0.0);
    /// ```
    #[must_use]
    pub fn first_look(mut self, left: f32, up: f32) -> Self {
        self.first_look = Some([finite(left, 0.0), finite(up, 0.0)]);
        self
    }

    /// Whether it says where a look starts and names none.
    pub(crate) const fn starts_no_look(self) -> bool {
        self.first_look.is_some() && self.look.is_none()
    }

    /// The look that a scene of this camera begins with, if it says one.
    pub(crate) fn begins(self) -> Option<FirstLook> {
        let (look, degrees) = self.look.zip(self.first_look)?;
        Some(FirstLook { look, degrees })
    }

    /// Stay this far behind the point the camera follows, in metres.
    ///
    /// ```
    /// let _camera = thrum::Camera3d::orbiting_my_character().distance(5.0);
    /// ```
    #[must_use]
    pub const fn distance(mut self, metres: f32) -> Self {
        self.distance = metres;
        self
    }

    /// Look at, or from, this far above the followed entity's transform, in metres.
    ///
    /// ```
    /// let _camera = thrum::Camera3d::eyes_of_my_character().height(1.7);
    /// ```
    #[must_use]
    pub const fn height(mut self, metres: f32) -> Self {
        self.height = metres;
        self
    }

    /// Look this far up on top of the player's look, in degrees, or down for a negative angle.
    ///
    /// ```
    /// let _camera = thrum::Camera3d::orbiting_my_character().pitch(-25.0);
    /// ```
    #[must_use]
    pub const fn pitch(mut self, degrees: f32) -> Self {
        self.pitch = degrees;
        self
    }

    /// Turn this far to the left on top of the player's look, in degrees, or to the right for a
    /// negative angle.
    ///
    /// ```
    /// let _camera = thrum::Camera3d::eyes_of_my_character().yaw(90.0);
    /// ```
    #[must_use]
    pub const fn yaw(mut self, degrees: f32) -> Self {
        self.yaw = degrees;
        self
    }

    /// Stand this far from the point the camera follows, in metres: along the world's axes when it
    /// follows from a fixed side, and to the right, up and back of the view for the others.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _from_above = Camera3d::following_my_character().offset(0.0, 12.0, 7.0);
    /// let _over_the_shoulder = Camera3d::orbiting_my_character().distance(2.5).offset(0.6, 0.0, 0.0);
    /// ```
    #[must_use]
    pub const fn offset(mut self, x: f32, y: f32, z: f32) -> Self {
        self.offset = [x, y, z];
        self
    }

    /// Start with the supplied follow damping. A view is the same at any picture rate.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _camera = Camera3d::following_my_character().damping(seconds(0.15));
    /// ```
    #[must_use]
    pub const fn damping(mut self, time: Seconds) -> Self {
        self.damping = time;
        self
    }

    /// Set the vertical field of view, in degrees.
    ///
    /// ```
    /// let _wide = thrum::Camera3d::eyes_of_my_character().fov(65.0);
    /// ```
    #[must_use]
    pub const fn fov(mut self, degrees: f32) -> Self {
        self.fov = degrees;
        self
    }

    /// Show surfaces as close to the camera as this, in metres.
    ///
    /// ```
    /// let _camera = thrum::Camera3d::orbiting_my_character().near(0.05);
    /// ```
    #[must_use]
    pub const fn near(mut self, metres: f32) -> Self {
        self.near = metres;
        self
    }

    /// Lean the view by an angle in degrees.
    ///
    /// ```
    /// let _tilted = thrum::Camera3d::default().roll(8.0);
    /// ```
    #[must_use]
    pub const fn roll(mut self, degrees: f32) -> Self {
        self.roll = degrees;
        self
    }

    /// Edit the same rig from a frame function.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn ease(mut camera: Screen<Camera3d>) { camera.rig().damping = seconds(0.2); }
    /// ```
    pub fn rig(&mut self) -> &mut Self {
        self
    }

    /// Follow this entity from now on, with the rig as it is: an orbiting camera orbits it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn spectate(mut camera: Screen<Camera3d>, other: Entity) { camera.rig().follow(other); }
    /// ```
    pub fn follow(&mut self, entity: Entity) {
        self.target = Target::Entity(entity);
    }

    /// Shake the view, dying away over the rig's `shake_time`. The camera moves by up to `amount`
    /// metres to each side and up and down, and turns a little with it. A shake asked for while
    /// one plays takes the larger amount and starts again.
    ///
    /// ```
    /// fn thunder(mut camera: thrum::Screen<thrum::Camera3d>) { camera.shake(0.2); }
    /// ```
    pub fn shake(&mut self, amount: impl Into<Num>) {
        let amount = amount.into().float().max(0.0);
        let playing = self.shake.map_or(0.0, |shake| shake.amount);
        self.shake = Some(Shake {
            amount: amount.max(playing),
            start: None,
        });
    }

    /// Kick the view: it jumps by the kick's parts and settles by itself. Kicks add up, and the last
    /// 16 are kept. A kick is only seen: [`ray`](Self::ray) and [`eye`](Self::eye) answer as if it
    /// were not there, so a shot goes where the player aims.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn recoil(mut camera: Screen<Camera3d>) { camera.kick(Kick::up(1.5).back(0.02)); }
    /// ```
    pub fn kick(&mut self, kick: Kick) {
        self.kicks.kick(&kick);
    }

    /// Move the view for this picture alone, by the parts of a kick at their peak: a step, a
    /// breath, a lean. What several frame functions say adds up. Like a kick, it is only seen.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn breathe(mut camera: Screen<Camera3d>, frame: Frame) {
    ///     camera.nudge(Kick::lift(0.004 * (frame.seconds() * 1.5).sin()));
    /// }
    /// ```
    pub fn nudge(&mut self, kick: Kick) {
        self.kicks.nudge(&kick);
    }

    /// Show the next picture at the followed point, with no damping carried over and nothing of
    /// the last view blended into it.
    ///
    /// ```
    /// fn new_room(mut camera: thrum::Screen<thrum::Camera3d>) { camera.cut(); }
    /// ```
    pub fn cut(&mut self) {
        self.cut = true;
    }

    /// Move to another camera over the given screen time, starting and stopping gently. The other
    /// camera runs meanwhile, so the view arrives on a moving target. Asking for the camera that
    /// is already running changes nothing.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn show_the_gate(mut camera: Screen<Camera3d>) {
    ///     camera.ease_to(Camera3d::looking_at([4.0, 3.0, 8.0], [0.0, 1.0, 0.0]), seconds(1.5));
    /// }
    /// ```
    pub fn ease_to(&mut self, other: Self, duration: Seconds) {
        if self.same_rig(&other) {
            return;
        }
        let duration = duration.num().float();
        let ease = (duration > 0.0).then_some(Ease {
            from: self.shown,
            duration,
            elapsed: 0.0,
        });
        *self = Self {
            turn: self.turn,
            shake: self.shake,
            kicks: self.kicks,
            shown: self.shown,
            pace: self.pace,
            viewport: self.viewport,
            bend: self.bend,
            cut: ease.is_none(),
            track: None,
            ease,
            lent: self.lent,
            ..other
        };
    }

    /// Take the view from the player and turn it to a place, for as long as a frame function says so
    /// in every picture. It turns there in the given time, and back to the player's own view in the
    /// same time once nothing asks for it.
    ///
    /// Meanwhile the player's hand turns no look, so the view comes back to where they left it, and
    /// the place may move. For a monster that has caught you, a door that opens, a last page.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Phase)] enum Hours { Walking, Caught }
    /// #[derive(Component)] struct Face;
    /// fn caught(hours: Phase<Hours>, face: Single<&Pose3d, With<Face>>, mut camera: Screen<Camera3d>) {
    ///     if hours.is(Hours::Caught) {
    ///         camera.look_at(face.position, seconds(0.3));
    ///     }
    /// }
    /// ```
    pub fn look_at(&mut self, place: impl Into<[f32; 3]>, over: Seconds) {
        self.lend(None, place.into(), over);
    }

    /// As [`look_at`](Self::look_at), from another place than the player's: the camera goes there,
    /// and comes back when nothing asks for it any more.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Phase)] enum Stage { Play, TheGateOpens }
    /// fn gate(stage: Phase<Stage>, mut camera: Screen<Camera3d>) {
    ///     if stage.is(Stage::TheGateOpens) {
    ///         camera.look_from([4.0, 3.0, 8.0], [0.0, 1.0, 0.0], seconds(1.5));
    ///     }
    /// }
    /// ```
    pub fn look_from(
        &mut self,
        eye: impl Into<[f32; 3]>,
        place: impl Into<[f32; 3]>,
        over: Seconds,
    ) {
        self.lend(Some(eye.into()), place.into(), over);
    }

    fn lend(&mut self, eye: Option<[f32; 3]>, place: [f32; 3], over: Seconds) {
        let over = over.num().float().max(0.0);
        let share = self.lent.map_or(0.0, |lent| lent.share);
        let at_once = over <= 0.0 && share < 1.0;
        self.cut |= at_once;
        self.lent = Some(Lent {
            eye,
            place,
            over,
            share: if at_once { 1.0 } else { share },
            asked: true,
        });
    }

    /// Whether a frame function has the view, which no hand turns until it is on its way back.
    pub(crate) fn is_lent(&self) -> bool {
        self.lent.is_some_and(|lent| lent.asked)
    }

    /// The player's own view, or what stands between it and the place a frame function shows.
    fn lent_view(&self, own: View) -> View {
        let Some(lent) = self.lent.filter(|lent| lent.share > 0.0) else {
            return own;
        };
        let eye = lent.eye.unwrap_or(own.eye);
        let away = Point::from_array(lent.place) - Point::from_array(eye);
        if !(Point::from_array(eye).is_finite() && away.is_finite()) {
            return own;
        }
        let shown = View {
            eye,
            rotation: facing(away),
            ..own
        };
        own.between(shown, eased(lent.share))
    }

    /// Where the last picture was seen from, in metres. Inside a frame function it is this
    /// picture's, before any kick or shake.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn near_water(camera: Screen<Camera3d>) -> bool { camera.eye()[1] < 1.0 }
    /// ```
    pub const fn eye(&self) -> [f32; 3] {
        self.shown.eye
    }

    /// The unit direction the last picture looked along. Inside a frame function it is this
    /// picture's, before any kick or shake.
    ///
    /// ```
    /// assert!(thrum::Camera3d::default().direction()[2] < 0.0);
    /// ```
    pub fn direction(&self) -> [f32; 3] {
        self.shown.forward()
    }

    /// The line from the camera through a point of the screen, for picking what is under the
    /// pointer. The point is in the pixels `Pointer::position` gives, from the top left. A lens that
    /// bends the picture bends the line with it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn under(camera: Screen<Camera3d>, pointer: Pointer, mut aimed: Screen<Option<Vec3>>) {
    ///     *aimed = camera.ray(pointer.position()).at_height(0);
    /// }
    /// ```
    pub fn ray(&self, point: [f32; 2]) -> Ray3d {
        let extent = self.viewport.unwrap_or(DEFAULT_EXTENT);
        let reach = (self.shown.fov.to_radians() * 0.5).tan();
        let wide = extent[0] / extent[1];
        let across = (point[0] / extent[0]).mul_add(2.0, -1.0) * wide;
        let up = (point[1] / extent[1]).mul_add(-2.0, 1.0);
        let flat = super::lens::unbent(self.bend, [across, up], wide.hypot(1.0));
        let [across, up] = flat.map(|axis| axis * reach);
        let along = (self.shown.rotation * Point::new(across, up, -1.0)).normalize_or(Point::NEG_Z);
        let to_vec = |[x, y, z]: [f32; 3]| vec3(x, y, z);
        Ray3d {
            origin: to_vec(self.shown.eye),
            direction: to_vec(along.to_array()),
        }
    }

    pub(crate) const fn view(&self) -> View {
        self.shown
    }

    pub(crate) const fn follows_my_character(self) -> bool {
        matches!(self.target, Target::Character | Target::Us(_))
    }

    pub(crate) const fn has_cut(&self) -> bool {
        self.cut
    }

    pub(crate) const fn has_track(&self) -> bool {
        self.track.is_some()
    }

    pub(crate) fn observe_viewport(&mut self, extent: [f32; 2]) {
        self.viewport = Some(extent);
    }

    /// See the next picture through a lens with this bend.
    pub(crate) fn see_through(&mut self, bend: f32) {
        self.bend = bend;
        self.shown.bend = bend;
    }

    /// Whether two cameras stand and move alike, whatever each is doing now.
    pub(crate) fn same_rig(&self, other: &Self) -> bool {
        let bits = |view: &Self| {
            let [x, y, z] = view.offset;
            [
                view.fov,
                view.near,
                view.roll,
                view.distance,
                view.height,
                view.pitch,
                view.yaw,
                x,
                y,
                z,
            ]
            .map(f32::to_bits)
        };
        self.rig == other.rig
            && self.target == other.target
            && self.look == other.look
            && self.damping == other.damping
            && self.shake_time == other.shake_time
            && bits(self) == bits(other)
    }

    /// Take back this camera's movement from before the picture, and keep its rig and shake.
    pub(crate) fn rewind(&mut self, before: &Self) {
        self.track = before.track;
        self.shown = before.shown;
        self.pace = before.pace;
    }

    /// Take the player's look, which holds while none is given.
    pub(crate) fn turn_to(&mut self, look: Option<[f32; 2]>) {
        self.turn = look.unwrap_or(self.turn);
    }

    /// Take over from the camera a frame function replaced: its look, the kicks and shake that
    /// play, and the view it last showed to tell a jump by.
    pub(crate) fn carry_view(&mut self, from: &Self) {
        self.turn = from.turn;
        self.shown = from.shown;
        self.lent = self.lent.or(from.lent);
        self.bend = from.bend;
        self.pace = from.pace;
        self.shake = self.shake.or(from.shake);
        self.kicks.carry(&from.kicks);
    }

    /// Forget every kick: the world went back to before them.
    pub(crate) fn still(&mut self) {
        self.kicks.clear();
    }

    /// Settle the unshaken view for one picture. Returns whether the picture cuts to it.
    ///
    /// `snap` lands on the followed point with no damping. A cut also tells the renderer that
    /// nothing of the last picture belongs in this one.
    pub(crate) fn settle(
        &mut self,
        followed: Option<Followed>,
        room: Room<'_>,
        snap: bool,
        dt: f32,
    ) -> bool {
        let before = self.shown;
        let asked = std::mem::take(&mut self.cut);
        if asked {
            self.ease = None;
        }
        let fresh = self.track.is_none();
        let jumped = asked || followed.is_some_and(|followed| followed.snap);
        let chase = self.track.and_then(|track| track.chase);
        let mut track = self.follow_on(followed, snap || jumped, dt);
        let body = followed.map(|followed| followed.pose.rotation);
        let point = Point::from_array(track.point);
        let mut view = self.view_from(point, track.yaw, body, 0.0);
        if self.rig == Rig::Orbit {
            let kept = |time: f32| {
                if fresh || snap || jumped {
                    0.0
                } else {
                    (-dt.max(0.0) / time).exp()
                }
            };
            view = self.view_in(&mut track, view, body, room, kept);
            self.track = Some(track);
        }
        if self.rig == Rig::Chase {
            let turns = self.damping.num().float();
            // What moves it is the world's own time, so a picture that shows a tick again keeps it.
            let last = chase.filter(|_| !jumped);
            let chase = match &followed {
                Some(followed) => Some(Chase::go_on(last, followed, turns)),
                None => last,
            };
            if let Some(mut chase) = chase {
                view = chase.view(self, track.middle.map(Point::from_array), room);
                track.chase = Some(chase);
                self.track = Some(track);
            }
        }
        if let (Rig::Fixed { eye, target }, Target::Us(us)) = (self.rig, self.target) {
            let arm = Point::from_array(eye) - Point::from_array(target);
            let reach = followed.map_or([0.0; 3], |followed| followed.reach);
            let wanted = self.far_enough(view, reach, arm.length(), us.widest);
            let last = track.back.filter(|_| !(snap || jumped));
            let back = last.map_or(wanted, |last| {
                // Somebody who runs off is kept in the picture, and nobody waits for it to draw in.
                let time = if wanted > last { WIDEN } else { DRAW_IN };
                last + (wanted - last) * (1.0 - (-dt.max(0.0) / time).exp())
            });
            track.back = Some(back);
            view.eye = (point + arm.normalize_or(Point::Z) * back).to_array();
            self.track = Some(track);
        }
        let own = self
            .ease
            .map_or(view, |ease| ease.from.between(view, ease.progress()));
        self.shown = self.lent_view(own);
        let way = before.way_to(view);
        let leapt = (0..2).any(|of| way[of] > JUMP[of].max(self.pace[of] * JUMP_PACE));
        self.pace = std::array::from_fn(|of| self.pace[of].max(way[of]));
        self.ease.is_none() && (jumped || (fresh && leapt))
    }

    /// How far from the middle of several people a view shows them all, with room about them: no
    /// nearer than it stands for one, and no further than where it is this wide.
    fn far_enough(&self, view: View, reach: [f32; 3], nearest: f32, widest: f32) -> f32 {
        let [wide, high] = self.viewport.unwrap_or(DEFAULT_EXTENT);
        let up = (view.fov.to_radians() * 0.5).tan();
        let across = up * wide / high;
        let furthest = (widest / 2.0 / across).max(nearest);
        let into = view.rotation.conjugate();
        let corner = |corner: u8| {
            let part = |axis: usize| if corner >> axis & 1 == 0 { -1.0 } else { 1.0 };
            let at = into * Point::from_array(std::array::from_fn(|a| reach[a] * part(a)));
            let sides = (at.x.abs() / across).max(at.y.abs() / up);
            sides / WELL_INSIDE + at.z
        };
        let wanted = (0..8).map(corner).fold(nearest, f32::max);
        wanted.min(furthest)
    }

    /// An orbiting camera's view with everything between it and its character clear.
    ///
    /// The one place known to be clear is the middle of the body, so the pivot goes from there to
    /// its height as far as it can, and the camera goes back from the pivot as far as it can. What
    /// is in the way stops either at once; `kept` is how much of the last picture's hold remains
    /// after it is gone, for the time that takes. What is only between the camera and the legs
    /// brings it nearer gently, so that running past a crate moves nothing.
    fn view_in(
        &self,
        track: &mut Track,
        free: View,
        body: Option<crate::Rot3>,
        room: Room<'_>,
        kept: impl Fn(f32) -> f32,
    ) -> View {
        let back_out = kept(BACK_OUT);
        let lift = Point::Y * finite(self.height, 0.0);
        let [wide, high] = self.viewport.unwrap_or(DEFAULT_EXTENT);
        let half = (free.fov.to_radians() * 0.5).tan();
        // No corner of the near plane is further from the eye than this.
        let corner = free.near * (1.0 + half * half * (1.0 + (wide / high).powi(2))).sqrt();
        let clearance = CLEARANCE.max(corner);
        let feet = Point::from_array(track.wish);
        let trailing = Point::from_array(track.point) + lift;
        let arm = Point::from_array(free.eye) - trailing;

        let middle = track.middle.map_or(Point::Y * clearance, Point::from_array);
        let (middle, radius) = room.stand(feet + middle, clearance, corner);
        let reach = |from: Point| arm.length() * room.clear_way(from, from + arm, radius);
        let rise = feet + lift - middle;
        let full = rise.length();
        let top = room.clear_way(middle, middle + rise, radius + 2.0 * SPARE);
        let mut lowered = full * (1.0 - top);
        // Right under a ceiling there is no way back and up. Lower, there may be.
        let short = CLOSE.mul_add(arm.length(), -reach(middle + rise * top));
        if short > 0.0 {
            let gain = reach(middle) - reach(middle + rise * top);
            if gain > 0.0 {
                lowered += (full - lowered) * (short / gain).min(gain / short);
            }
        }
        track.lowered = lowered.max(track.lowered * back_out).min(full);

        let own = feet + lift - rise.normalize_or_zero() * track.lowered;
        let shift = own - (feet + lift);
        // A pivot that trails through a wall is brought to this side of it.
        let trailing = trailing + shift;
        let pivot = own.lerp(trailing, room.clear_way(own, trailing, radius + SPARE));
        track.point = (pivot - lift - shift).to_array();
        track.drawn_in = (arm.length() - reach(pivot)).max(track.drawn_in * back_out);

        let away = arm.length() - track.drawn_in;
        let shins = feet + track.middle.map_or(Point::Y * clearance, Point::from_array) * SHINS;
        let nearer = away - room.sees_from(shins, pivot, arm.normalize_or_zero(), away);
        track.tucked = nearer + (track.tucked - nearer) * kept(TUCK_IN);
        let drawn_in = track.drawn_in + track.tucked.min(away);
        let view = self.view_from(pivot - lift, track.yaw, body, drawn_in);
        View {
            near: view.near * (radius / corner).min(1.0),
            ..view
        }
    }

    /// Move the tracked point and heading toward what the camera follows.
    ///
    /// The point trails by the exact answer for a target that runs in a straight line between two
    /// pictures, so it comes to the same place however many pictures the way is cut into.
    fn follow_on(&mut self, followed: Option<Followed>, snap: bool, dt: f32) -> Track {
        let Some(Followed { pose, middle, .. }) = followed else {
            let still = match self.rig {
                Rig::Fixed { target, .. } => target,
                _ => [0.0; 3],
            };
            let held = self.track.unwrap_or(Track {
                point: still,
                wish: [0.0; 3],
                yaw: 0.0,
                yaw_wish: 0.0,
                drawn_in: 0.0,
                tucked: 0.0,
                middle: None,
                lowered: 0.0,
                chase: None,
                back: None,
            });
            self.track = Some(held);
            return held;
        };
        let wish = pose.position;
        let heading = pose.rotation.heading().turns_f32() * std::f32::consts::TAU;
        let damping = self.damping.num().float();
        // What holds an orbiting camera is let go in its own time, with damping or without.
        let (drawn_in, tucked, lowered, back) = self.track.map_or((0.0, 0.0, 0.0, None), |last| {
            (last.drawn_in, last.tucked, last.lowered, last.back)
        });
        let track = match self.track.filter(|_| !snap && damping > 0.0) {
            None => Track {
                point: wish,
                wish,
                yaw: heading,
                yaw_wish: heading,
                drawn_in,
                tucked,
                middle,
                lowered,
                chase: None,
                back,
            },
            Some(last) => {
                let yaw_wish = last.yaw_wish + shortest(heading - last.yaw_wish);
                Track {
                    point: std::array::from_fn(|axis| {
                        trail(last.point[axis], last.wish[axis], wish[axis], damping, dt)
                    }),
                    wish,
                    yaw: trail(last.yaw, last.yaw_wish, yaw_wish, damping, dt),
                    yaw_wish,
                    drawn_in,
                    tucked,
                    middle,
                    lowered,
                    chase: None,
                    back,
                }
            }
        };
        self.track = Some(track);
        track
    }

    /// The view of a rig about a point. `drawn_in` stands an orbiting camera that much nearer.
    fn view_from(
        &self,
        point: Point,
        heading: f32,
        body: Option<crate::Rot3>,
        drawn_in: f32,
    ) -> View {
        let offset = Point::from_array(self.offset.map(|axis| finite(axis, 0.0)));
        let pivot = point + Point::Y * finite(self.height, 0.0);
        let aside = finite(self.yaw, 0.0).to_radians();
        let turned = |pitch: f32| {
            let [yaw, lift] = match self.look {
                Some(_) => self.turn,
                None => [heading, 0.0],
            };
            let limit = STEEPEST.to_radians();
            let pitch = (lift + finite(pitch, 0.0).to_radians()).clamp(-limit, limit);
            Quat::from_euler(EulerRot::YXZ, yaw + aside, pitch, 0.0)
        };
        let (eye, rotation) = match (self.rig, body) {
            (Rig::Fixed { eye, target }, _) => {
                let eye = Point::from_array(eye);
                (eye, facing(Point::from_array(target) - eye))
            }
            (Rig::Beside, _) => (point + offset, facing(pivot - (point + offset))),
            // Until there is something to chase, as an orbit has it.
            (Rig::Orbit | Rig::Chase, _) => {
                let rotation = turned(self.pitch);
                let arm = rotation * (offset + Point::Z * finite(self.distance, 0.0).max(0.0));
                let reach = (arm.length() - drawn_in).max(0.0);
                (pivot + arm.normalize_or_zero() * reach, rotation)
            }
            (Rig::Eyes, Some(body)) if self.look.is_none() => {
                let lift = finite(self.pitch, 0.0).to_radians();
                let turn = Quat::from_euler(EulerRot::YXZ, aside, lift, 0.0);
                let rotation = quaternion(body) * turn;
                (pivot + rotation * offset, rotation)
            }
            (Rig::Eyes, _) => {
                let rotation = turned(self.pitch);
                (pivot + rotation * offset, rotation)
            }
        };
        // A division by zero in a fly-by keeps the last place the camera had.
        let (eye, rotation) = if eye.is_finite() && rotation.is_finite() {
            let lean = Quat::from_rotation_z(finite(self.roll, 0.0).to_radians());
            (eye, rotation * lean)
        } else {
            (Point::from_array(self.shown.eye), self.shown.rotation)
        };
        View {
            eye: eye
                .clamp(Point::splat(-FURTHEST), Point::splat(FURTHEST))
                .to_array(),
            rotation,
            fov: finite(self.fov, 50.0).clamp(1.0, 170.0),
            near: finite(self.near, 0.1).clamp(0.001, 100.0),
            bend: self.bend,
        }
    }

    /// Lay this picture's nudges and any playing kick over the settled view.
    pub(crate) fn apply_kicks(&mut self, clock: f64) {
        if let Some(moved) = self.kicks.settle(clock) {
            let shift = self.shown.rotation * moved.shift();
            self.shown.eye = (Point::from_array(self.shown.eye) + shift).to_array();
            self.shown.rotation = (self.shown.rotation * moved.turn()).normalize();
        }
    }

    /// Lay any playing shake over the settled view, as much of it as the player wants.
    pub(crate) fn apply_shake(&mut self, clock: f32, strength: f32) {
        let Some(mut shake) = self.shake else { return };
        let start = *shake.start.get_or_insert(clock);
        let time = self.shake_time.num().float();
        let elapsed = clock - start;
        if time <= 0.0 || elapsed >= time {
            self.shake = None;
            return;
        }
        let fade = 1.0 - elapsed.max(0.0) / time;
        let reach = shake.amount * fade * fade * strength;
        let [across, up, lean] = [0, 1, 2].map(|axis| reach * tremor(clock, axis));
        let moved = self.shown.rotation * Point::new(across, up, 0.0);
        self.shown.eye = (Point::from_array(self.shown.eye) + moved).to_array();
        let turn = [up, -across, lean].map(|by| (by * SHAKE_TURN).to_radians());
        self.shown.rotation *= Quat::from_euler(EulerRot::XYZ, turn[0], turn[1], turn[2]);
        self.shake = Some(shake);
    }

    /// The picture was drawn: a playing ease goes on by its time.
    pub(crate) fn advance(&mut self, dt: f32) {
        self.pace = self.pace.map(|pace| pace * PACE_KEPT);
        if let Some(ease) = &mut self.ease {
            ease.elapsed += dt.max(0.0);
            if ease.elapsed >= ease.duration {
                self.ease = None;
            }
        }
        if let Some(lent) = &mut self.lent {
            let step = dt.max(0.0) / lent.over.max(1e-6);
            let asked = std::mem::take(&mut lent.asked);
            lent.share = if asked {
                (lent.share + step).min(1.0)
            } else {
                (lent.share - step).max(0.0)
            };
            if lent.share <= 0.0 && !asked {
                // Without a way back, the next picture is another shot.
                self.cut |= lent.over <= 0.0;
                self.lent = None;
            }
        }
    }

    /// Whether what a frame function shows has changed since the first settle of this picture.
    pub(crate) fn shows_as(&self, other: &Self) -> bool {
        let shown = |view: &Self| view.lent.map(|lent| (lent.eye, lent.place, lent.share));
        shown(self) == shown(other)
    }
}

pub(super) fn finite(value: f32, otherwise: f32) -> f32 {
    if value.is_finite() { value } else { otherwise }
}

impl Ease {
    fn progress(self) -> f32 {
        eased(self.elapsed / self.duration)
    }
}

/// A way of 0 to 1 that starts and stops gently.
fn eased(share: f32) -> f32 {
    let t = share.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Follow a value that ran straight from `from` to `to` during `dt`, trailing by `damping`.
fn trail(at: f32, from: f32, to: f32, damping: f32, dt: f32) -> f32 {
    let dt = dt.max(0.0);
    let steps = dt / damping;
    if steps < 1e-6 {
        return at;
    }
    // The trailing distance for a target at this speed.
    let lag = (to - from) / steps;
    to - lag + (at - from + lag) * (-steps).exp()
}

fn shortest(turn: f32) -> f32 {
    (turn + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// Upright, looking along a direction.
fn facing(direction: Point) -> Quat {
    let Some(along) = direction.try_normalize() else {
        return Quat::IDENTITY;
    };
    let limit = STEEPEST.to_radians();
    Quat::from_euler(
        EulerRot::YXZ,
        (-along.x).atan2(-along.z),
        along.y.clamp(-1.0, 1.0).asin().clamp(-limit, limit),
        0.0,
    )
}

fn quaternion(rotation: crate::Rot3) -> Quat {
    let [right, up, back] = rotation.axes().map(|axis| Point::from_array(axis.f32()));
    Quat::from_mat3(&glam::Mat3::from_cols(right, up, back)).normalize()
}

/// A line that starts at a point and runs on in one direction, as `Camera3d::ray` gives.
///
/// ```
/// use thrum::prelude::*;
/// let ray = Ray3d { origin: vec3(0, 2, 0), direction: vec3(0, -1, 0) };
/// assert_eq!(ray.at(1), vec3(0, 1, 0));
/// ```
#[derive(Data, Copy)]
pub struct Ray3d {
    /// Where the line starts.
    ///
    /// ```
    /// fn start(ray: thrum::Ray3d) -> thrum::Vec3 { ray.origin }
    /// ```
    pub origin: Vec3,
    /// The unit direction the line runs in.
    ///
    /// ```
    /// fn way(ray: thrum::Ray3d) -> thrum::Vec3 { ray.direction }
    /// ```
    pub direction: Vec3,
}

impl Ray3d {
    /// The point this far along the line, in metres.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn in_front(camera: Screen<Camera3d>, pointer: Pointer) -> Vec3 {
    ///     camera.ray(pointer.position()).at(3)
    /// }
    /// ```
    pub fn at(self, distance: impl Into<Num>) -> Vec3 {
        self.origin + self.direction * distance.into()
    }

    /// Where the line meets level ground at this height, or `None` when it runs level or away.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let ray = Ray3d { origin: vec3(0, 2, 0), direction: vec3(0, -1, 0) };
    /// assert_eq!(ray.at_height(0), Some(Vec3::ZERO));
    /// assert_eq!(ray.at_height(5), None);
    /// ```
    pub fn at_height(self, height: impl Into<Num>) -> Option<Vec3> {
        let height = height.into();
        let fall = height - self.origin.y;
        if self.direction.y == Num::ZERO {
            return None;
        }
        let distance = fall / self.direction.y;
        (distance >= Num::ZERO).then(|| {
            let mut point = self.at(distance);
            point.y = height;
            point
        })
    }
}

#[cfg(test)]
mod tests;
