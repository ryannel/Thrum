use crate::{Entity, Num, Rect, Seconds, Vec2};

#[derive(Clone, Copy, PartialEq)]
enum Fit {
    Rectangle {
        width: f32,
        height: f32,
        exact: bool,
    },
    Height(f32),
    // A changed target starts from the actual view of the interrupted ease.
    Observed(View),
}

#[derive(Clone, Copy, PartialEq)]
struct View {
    height: f32,
    visible: [f32; 2],
}

impl Fit {
    fn resolve(self, extent: [f32; 2]) -> View {
        match self {
            Self::Observed(view) => view,
            Self::Height(height) => View {
                height,
                visible: [1.0; 2],
            },
            fit @ Self::Rectangle { .. } => {
                let (density, clip) = fit.bounds(extent);
                let visible = clip.map_or([1.0; 2], |size| {
                    std::array::from_fn(|axis| (size[axis] / (extent[axis] / density)).min(1.0))
                });
                View {
                    height: extent[1] / density,
                    visible,
                }
            }
        }
    }

    fn bounds(self, extent: [f32; 2]) -> (f32, Option<[f32; 2]>) {
        match self {
            Self::Observed(view) => view.bounds(extent),
            Self::Height(height) => (extent[1] / height, None),
            Self::Rectangle {
                width,
                height,
                exact,
            } => (
                (extent[0] / width).min(extent[1] / height),
                exact.then_some([width, height]),
            ),
        }
    }
}

impl View {
    fn between(self, to: Self, fraction: f32) -> Self {
        Self {
            height: interpolate(self.height, to.height, fraction),
            visible: std::array::from_fn(|axis| {
                interpolate(self.visible[axis], to.visible[axis], fraction)
            }),
        }
    }

    fn bounds(self, extent: [f32; 2]) -> (f32, Option<[f32; 2]>) {
        let density = extent[1] / self.height;
        let clip = self
            .visible
            .iter()
            .any(|&axis| axis < 1.0)
            .then(|| std::array::from_fn(|axis| extent[axis] / density * self.visible[axis]));
        (density, clip)
    }
}

fn interpolate(from: f32, to: f32, fraction: f32) -> f32 {
    from + (to - from) * fraction
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Target {
    Point,
    Character,
    Entity(Entity),
    /// The characters of everybody who plays at this machine.
    Us(Us),
}

/// How a camera keeps several people in view. It stands with the target, so that a camera that
/// follows one is no larger.
#[derive(Clone, Copy)]
pub(crate) struct Us {
    /// The most of the world that the view shows across.
    pub(crate) widest: f32,
    /// How many times wider than its own view the camera shows now.
    spread: f32,
}

impl Us {
    pub(crate) const fn until(widest: f32) -> Self {
        Self {
            widest,
            spread: 1.0,
        }
    }
}

impl PartialEq for Us {
    fn eq(&self, other: &Self) -> bool {
        self.widest.to_bits() == other.widest.to_bits()
    }
}

/// A camera on the 2D world, with an optional following rig.
///
/// ```
/// let camera = thrum::Camera2d::fit(24.0, 18.0).following_my_character();
/// ```
#[derive(Clone, Copy)]
pub struct Camera2d {
    fit: Fit,
    pub(crate) centre: [f32; 2],
    pub(crate) target: Target,
    /// The time the following rig takes to close most of the remaining gap.
    ///
    /// ```
    /// let mut camera = thrum::Camera2d::fit_height(14.0);
    /// camera.rig().damping = thrum::seconds(0.15);
    /// ```
    pub damping: Seconds,
    /// The rectangle of the world no picture shows past, or `None` for no bounds.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn next_room(mut camera: Screen<Camera2d>) {
    ///     camera.rig().bounds = Some(Rect::new(vec2(40, 0), vec2(80, 20)));
    /// }
    /// ```
    pub bounds: Option<Rect>,
    /// The width and height of the dead zone, a rectangle of the world centred in the view
    /// inside which the followed point moves without moving the view.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn widen(mut camera: Screen<Camera2d>) { camera.rig().dead_zone = vec2(6, 3); }
    /// ```
    pub dead_zone: Vec2,
    /// How far ahead the view leads the followed entity: where it will be in this time at the
    /// speed it is running.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn calm(mut camera: Screen<Camera2d>) { camera.rig().look_ahead = Seconds::ZERO; }
    /// ```
    pub look_ahead: Seconds,
    /// The time a shake takes to die away, 0.4 seconds unless set.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn long_shakes(mut camera: Screen<Camera2d>) { camera.rig().shake_time = seconds(0.8); }
    /// ```
    pub shake_time: Seconds,
    /// Magnification about the view's centre: at 2 everything is drawn twice as large, showing
    /// half the width and half the height. Values outside `0.01..=100.0` or non-finite take the
    /// nearer end.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn close_up(mut camera: Screen<Camera2d>) { camera.rig().zoom = 2.0; }
    /// ```
    pub zoom: f32,
    /// World-unit displacement from where the follow, lead, dead zone and damping put the view,
    /// applied before bounds and shake.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn look_up(mut camera: Screen<Camera2d>) { camera.rig().offset = [0.0, 3.0]; }
    /// ```
    pub offset: [f32; 2],
    level: bool,
    level_seen: Option<Rect>,
    lead: f32,
    /// The rig's damped position before `offset` and `bounds` are applied.
    tracked: Option<[f32; 2]>,
    /// Where the damped view is heading; the dead zone is measured from here, so a view that
    /// stops does not come to rest past the zone by the damping's lag.
    aim: Option<[f32; 2]>,
    shake: Option<Shake>,
    cut: bool,
    shown: [f32; 2],
    view_half: Option<[f32; 2]>,
    ease: Option<Ease>,
    viewport: Option<[f32; 2]>,
}

#[derive(Clone, Copy)]
struct Shake {
    amount: f32,
    start: Option<f32>,
}

/// What the rig follows in one picture: the sampled point and the speed it shows.
#[derive(Clone, Copy)]
pub(crate) struct Followed {
    pub(crate) position: [f32; 2],
    pub(crate) velocity: [f32; 2],
    /// How far from the point the furthest of several characters is, across and up.
    pub(crate) reach: [f32; 2],
    pub(crate) snap: bool,
}

/// Pre-settle rig state saved before frame functions run so an edit to `rig()` can re-settle
/// the same picture cleanly.
#[derive(Clone, Copy)]
pub(crate) struct RigSnapshot {
    centre: [f32; 2],
    tracked: Option<[f32; 2]>,
    aim: Option<[f32; 2]>,
    lead: f32,
    spread: f32,
}

#[derive(Clone, Copy)]
struct Ease {
    from: [f32; 2],
    to: [f32; 2],
    from_fit: Fit,
    duration: f32,
    elapsed: f32,
}

impl Default for Camera2d {
    fn default() -> Self {
        Self::fit(24.0, 18.0)
    }
}

impl Camera2d {
    /// Show at least this width and height.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::fit(24.0, 18.0);
    /// ```
    pub const fn fit(width: f32, height: f32) -> Self {
        Self {
            fit: Fit::Rectangle {
                width,
                height,
                exact: false,
            },
            centre: [0.0; 2],
            target: Target::Point,
            damping: Seconds::ZERO,
            bounds: None,
            dead_zone: Vec2::ZERO,
            look_ahead: Seconds::ZERO,
            shake_time: Seconds::lit(0.4),
            zoom: 1.0,
            offset: [0.0; 2],
            level: false,
            level_seen: None,
            lead: 0.0,
            tracked: None,
            aim: None,
            shake: None,
            cut: false,
            shown: [0.0; 2],
            view_half: None,
            ease: None,
            viewport: None,
        }
    }

    /// Show exactly this rectangle, with bars in the rest of the picture.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::exactly(40.0, 22.5);
    /// ```
    pub const fn exactly(width: f32, height: f32) -> Self {
        Self {
            fit: Fit::Rectangle {
                width,
                height,
                exact: true,
            },
            ..Self::fit(width, height)
        }
    }

    /// Show this height and the width that fits the output.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::fit_height(14.0);
    /// ```
    pub const fn fit_height(height: f32) -> Self {
        Self {
            fit: Fit::Height(height),
            ..Self::fit(height, height)
        }
    }

    /// Start with the centre at the given world point.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::fit_height(14.0).centered_on(thrum::vec2(5, 1));
    /// ```
    #[must_use]
    pub fn centered_on(mut self, position: Vec2) -> Self {
        self.centre = [position.x.float(), position.y.float()];
        self.shown = self.centre;
        self.tracked = None;
        self.target = Target::Point;
        self
    }

    /// Follow this screen's character, holding the view while it has none.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::fit_height(14.0).following_my_character();
    /// ```
    #[must_use]
    pub const fn following_my_character(mut self) -> Self {
        self.target = Target::Character;
        self
    }

    /// Follow everybody who plays at this machine, and show more of the world while they are far
    /// apart: up to this many units across. For a picture that several people share. One person
    /// alone is followed as [`following_my_character`](Self::following_my_character) does.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn arena(scene: &mut Scene) {
    ///     scene.camera(Camera2d::fit(24.0, 14.0).keeping_us_in_view(40.0));
    ///     scene.split(Split::shared());
    /// }
    /// ```
    #[must_use]
    pub const fn keeping_us_in_view(mut self, widest: f32) -> Self {
        self.target = Target::Us(Us::until(widest));
        self
    }

    /// Follow a particular entity.
    ///
    /// ```
    /// fn camera(entity: thrum::Entity) -> thrum::Camera2d {
    ///     thrum::Camera2d::fit_height(14.0).following(entity)
    /// }
    /// ```
    #[must_use]
    pub const fn following(mut self, entity: Entity) -> Self {
        self.target = Target::Entity(entity);
        self
    }

    /// Start with the supplied follow damping.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::fit_height(14.0).damping(thrum::seconds(0.15));
    /// ```
    #[must_use]
    pub const fn damping(mut self, time: Seconds) -> Self {
        self.damping = time;
        self
    }

    /// Never show anything outside this rectangle of the world. Where it is narrower than the
    /// view on an axis, the view is centred on it on that axis.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _camera = Camera2d::fit_height(9.0).inside(Rect::new(vec2(0, 0), vec2(60, 20)));
    /// ```
    #[must_use]
    pub const fn inside(mut self, bounds: Rect) -> Self {
        self.bounds = Some(bounds);
        self.level = false;
        self
    }

    /// Never show anything outside the level's bounds, as `Level2d::bounds` gives them. A scene
    /// with no level that says this is refused at startup.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::fit_height(9.0).following_my_character().inside_level();
    /// ```
    #[must_use]
    pub const fn inside_level(mut self) -> Self {
        self.level = true;
        self
    }

    /// Let the followed point move inside a rectangle of this width and height, centred in the
    /// view, without moving the view. When it leaves, the view moves to keep it on the edge.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::fit_height(9.0).following_my_character().dead_zone(4, 2);
    /// ```
    #[must_use]
    pub fn dead_zone(mut self, width: impl Into<Num>, height: impl Into<Num>) -> Self {
        self.dead_zone = Vec2 {
            x: width.into(),
            y: height.into(),
        };
        self
    }

    /// Lead the followed entity along the way it runs by where it will be in this time. The lead
    /// allows for the rig's damping so a steady run is led by the whole time, eases in, across a
    /// turn and out over that time plus the damping, and returns to nothing when it stops.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::fit_height(9.0)
    ///     .following_my_character()
    ///     .look_ahead(thrum::seconds(0.3));
    /// ```
    #[must_use]
    pub const fn look_ahead(mut self, time: Seconds) -> Self {
        self.look_ahead = time;
        self
    }

    /// Magnify the view about its centre: at `2.0` everything is drawn twice as large, showing
    /// half the width and half the height. Values outside `0.01..=100.0`, or non-finite, take
    /// the nearer end.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::fit_height(14.0).zoom(2.0);
    /// ```
    #[must_use]
    pub const fn zoom(mut self, zoom: f32) -> Self {
        self.zoom = zoom;
        self
    }

    /// Centre the view this far, in world units, from where the follow, lead, dead zone and
    /// damping put it, before bounds and shake.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::fit_height(14.0).following_my_character().offset(0.0, 3.0);
    /// ```
    #[must_use]
    pub const fn offset(mut self, x: f32, y: f32) -> Self {
        self.offset = [x, y];
        self
    }

    /// Shake the view by up to `amount` world units on each axis, dying away over the rig's
    /// `shake_time`. A shake asked for while one plays takes the larger amount and starts again.
    /// The view stays inside the bounds, and when the shake ends it is where it would have been.
    ///
    /// ```
    /// fn thunder(mut camera: thrum::Screen<thrum::Camera2d>) { camera.shake(0.5); }
    /// ```
    pub fn shake(&mut self, amount: impl Into<Num>) {
        let amount = amount.into().float().max(0.0);
        let playing = self.shake.map_or(0.0, |shake| shake.amount);
        self.shake = Some(Shake {
            amount: amount.max(playing),
            start: None,
        });
    }

    /// Show the next picture at the followed point, inside the bounds, with no lead and no
    /// damping carried over.
    ///
    /// ```
    /// fn new_room(mut camera: thrum::Screen<thrum::Camera2d>) { camera.cut(); }
    /// ```
    pub fn cut(&mut self) {
        self.cut = true;
    }

    /// The rectangle of the world the last picture showed, shake included. Inside a frame
    /// function it is this picture's rectangle before any shake; before the first picture it is
    /// the rectangle the camera starts on.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn far_edge(camera: Screen<Camera2d>) -> Num { camera.view().max.x }
    /// ```
    pub fn view(&self) -> Rect {
        let half = self
            .view_half
            .unwrap_or_else(|| self.half_view(self.viewport.unwrap_or(DEFAULT_EXTENT)));
        rect_around(self.shown, half)
    }

    /// Edit the same rig from a frame function.
    ///
    /// ```
    /// fn ease(mut camera: thrum::Screen<thrum::Camera2d>) {
    ///     camera.rig().damping = thrum::seconds(0.2);
    /// }
    /// ```
    pub fn rig(&mut self) -> &mut Self {
        self
    }

    /// Move to a view over the given screen time. Repeating the same destination does not restart it.
    ///
    /// ```
    /// fn show(mut camera: thrum::Screen<thrum::Camera2d>) {
    ///     let view = thrum::Camera2d::fit_height(14.0).centered_on(thrum::vec2(2, 0));
    ///     camera.ease_to(view, thrum::seconds(1));
    /// }
    /// ```
    pub fn ease_to(&mut self, other: Self, duration: Seconds) {
        if self.fit == other.fit
            && self.target == other.target
            && self
                .ease
                .map_or(self.centre, |ease| ease.to)
                .map(f32::to_bits)
                == other.centre.map(f32::to_bits)
        {
            return;
        }
        let from = self.centre;
        let viewport = self.viewport;
        let (shake, shown, view_half, lead) = (self.shake, self.shown, self.view_half, self.lead);
        let from_fit = match (self.ease, viewport) {
            (Some(ease), _) if ease.elapsed <= 0.0 => ease.from_fit,
            (Some(_), Some(extent)) => Fit::Observed(self.view_at(extent)),
            _ => self.fit,
        };
        *self = other;
        self.viewport = viewport;
        (self.shake, self.shown, self.view_half, self.lead) = (shake, shown, view_half, lead);
        self.ease = None;
        let duration = duration.num().float();
        if duration > 0.0
            && (from.map(f32::to_bits) != other.centre.map(f32::to_bits) || from_fit != other.fit)
        {
            self.centre = from;
            self.tracked = Some(from);
            self.ease = Some(Ease {
                from,
                to: other.centre,
                from_fit,
                duration,
                elapsed: 0.0,
            });
        } else {
            self.tracked = None;
        }
    }

    /// The centre of this camera's current view in world units.
    ///
    /// ```
    /// assert_eq!(thrum::Camera2d::default().centre(), [0.0, 0.0]);
    /// ```
    pub const fn centre(self) -> [f32; 2] {
        self.centre
    }

    pub(crate) fn advance(&mut self, dt: f32) {
        let Some(mut ease) = self.ease else { return };
        ease.elapsed += dt.max(0.0);
        if ease.elapsed >= ease.duration {
            self.centre = ease.to;
            self.ease = None;
        } else {
            let smooth = ease.progress();
            for (index, current) in self.centre.iter_mut().enumerate() {
                *current = interpolate(ease.from[index], ease.to[index], smooth);
            }
            self.ease = Some(ease);
        }
        self.tracked = Some(self.centre);
    }

    /// Set a following target on the running rig.
    ///
    /// ```
    /// fn watch(mut camera: thrum::Screen<thrum::Camera2d>, entity: thrum::Entity) {
    ///     camera.rig().follow(entity);
    /// }
    /// ```
    pub fn follow(&mut self, entity: Entity) {
        self.target = Target::Entity(entity);
    }

    pub(crate) fn observe_viewport(&mut self, extent: [f32; 2]) -> bool {
        if self.viewport == Some(extent) {
            false
        } else {
            self.viewport = Some(extent);
            true
        }
    }

    fn view_at(self, extent: [f32; 2]) -> View {
        let to = self.fit.resolve(extent);
        self.ease.map_or(to, |ease| {
            ease.from_fit.resolve(extent).between(to, ease.progress())
        })
    }

    /// The centre of the view the picture shows, shake included.
    pub(crate) const fn shown(self) -> [f32; 2] {
        self.shown
    }

    pub(crate) const fn follows_my_character(self) -> bool {
        matches!(self.target, Target::Character | Target::Us(_))
    }

    pub(crate) const fn follows_level(self) -> bool {
        self.level
    }

    pub(crate) const fn has_cut(self) -> bool {
        self.cut
    }

    pub(crate) const fn snapshot_rig(self) -> RigSnapshot {
        RigSnapshot {
            centre: self.centre,
            tracked: self.tracked,
            aim: self.aim,
            lead: self.lead,
            spread: self.spread(),
        }
    }

    pub(crate) const fn restore_rig(&mut self, snapshot: RigSnapshot) {
        self.centre = snapshot.centre;
        self.tracked = snapshot.tracked;
        self.aim = snapshot.aim;
        self.lead = snapshot.lead;
        if let Target::Us(us) = &mut self.target {
            us.spread = snapshot.spread;
        }
    }

    pub(crate) fn rig_edited(before: Self, after: Self) -> bool {
        !same_rect(before.bounds, after.bounds)
            || before.dead_zone != after.dead_zone
            || before.look_ahead != after.look_ahead
            || before.damping != after.damping
            || before.zoom.to_bits() != after.zoom.to_bits()
            || before.offset.map(f32::to_bits) != after.offset.map(f32::to_bits)
            || before.level != after.level
    }

    pub(crate) fn replaced(before: Self, after: Self) -> bool {
        before.fit != after.fit
            || before.centre.map(f32::to_bits) != after.centre.map(f32::to_bits)
            || (before.ease.is_none() && after.ease.is_some())
    }

    fn half_view(self, extent: [f32; 2]) -> [f32; 2] {
        let (density, clip) = self.bounds(extent);
        let size = clip.unwrap_or([extent[0] / density, extent[1] / density]);
        size.map(|axis| axis / 2.0)
    }

    fn hold_centre(self, centre: [f32; 2], half: [f32; 2]) -> [f32; 2] {
        match self.bounds {
            None => centre,
            Some(area) => {
                let limits = [
                    [area.min.x.float(), area.max.x.float()],
                    [area.min.y.float(), area.max.y.float()],
                ];
                std::array::from_fn(|axis| {
                    let [low, high] = limits[axis];
                    if high - low <= 2.0 * half[axis] {
                        f32::midpoint(low, high)
                    } else {
                        centre[axis].clamp(low + half[axis], high - half[axis])
                    }
                })
            }
        }
    }

    fn finite_offset(self) -> [f32; 2] {
        self.offset
            .map(|axis| if axis.is_finite() { axis } else { 0.0 })
    }

    const fn spread(&self) -> f32 {
        match self.target {
            Target::Us(us) => us.spread,
            _ => 1.0,
        }
    }

    /// Widen the view, or draw it in again, until people this far from its middle are well inside.
    fn spread_to(&mut self, reach: [f32; 2], us: Us, extent: [f32; 2], dt: f32) {
        let (widest, last) = (us.widest, us.spread);
        self.target = Target::Us(Us::until(widest));
        let alone = self.half_view(extent);
        let most = (widest / (2.0 * alone[0])).max(1.0);
        let wanted = |axis: usize| reach[axis] / (alone[axis] * WELL_INSIDE);
        let wanted = wanted(0).max(wanted(1)).clamp(1.0, most);
        // Somebody who runs off is kept in the picture, and nobody waits for it to draw in.
        let time = if wanted > last { WIDEN } else { DRAW_IN };
        let next = last + (wanted - last) * (1.0 - (-dt.max(0.0) / time).exp());
        let settled = (wanted - next).abs() < 1e-4;
        let spread = if settled { wanted } else { next };
        self.target = Target::Us(Us { widest, spread });
    }

    /// Settle the unshaken rig for one picture in the rig's one order: the followed point, the
    /// lead, the dead zone, the damping, the offset and zoom, then the bounds.
    pub(crate) fn settle_rig(
        &mut self,
        extent: Option<[f32; 2]>,
        followed: Option<Followed>,
        level: Option<Rect>,
        dt: f32,
    ) {
        if self.level {
            let level = level.filter(|area| area.max.x > area.min.x && area.max.y > area.min.y);
            if level.is_some() && !same_rect(level, self.level_seen) {
                self.bounds = level;
                self.level_seen = level;
            }
        }
        let extent = extent.or(self.viewport).unwrap_or(DEFAULT_EXTENT);
        let offset = self.finite_offset();
        let snap = std::mem::take(&mut self.cut) || followed.is_some_and(|point| point.snap);
        if let Target::Us(us) = self.target {
            let reach = followed.map_or([0.0; 2], |point| point.reach);
            self.spread_to(reach, us, extent, if snap { f32::INFINITY } else { dt });
        }
        let half = self.half_view(extent);
        if let Some(point) = followed {
            let damping = self.damping.num().float();
            let follow = if damping > 0.0 {
                1.0 - (-dt.max(0.0) / damping).exp()
            } else {
                1.0
            };
            // The lead is along the run: a side-on view leads the way the figure runs and holds
            // still through a jump. A damped view trails a steady run by the damping time, so the
            // lead aims that much further on and the view settles the whole look-ahead in front.
            let look_ahead = self.look_ahead.num().float();
            let reach = if look_ahead > 0.0 {
                look_ahead + damping
            } else {
                0.0
            };
            // The lead eases over the same span, so a turn crosses it with no whip.
            let lead = point.velocity[0] * reach;
            if snap || !lead.is_finite() {
                self.lead = 0.0;
            } else if reach > 0.0 {
                self.lead += (lead - self.lead) * (1.0 - (-dt.max(0.0) / reach).exp());
                // Within a ten-thousandth of a unit the lead arrives, so a settled view is still.
                if (lead - self.lead).abs() < 1e-4 {
                    self.lead = lead;
                }
            } else {
                self.lead = 0.0;
            }
            let led = [point.position[0] + self.lead, point.position[1]];
            let zone = [self.dead_zone.x.float(), self.dead_zone.y.float()]
                .map(|size| size.max(0.0) / 2.0);
            let tracked = self.tracked.unwrap_or(self.centre);
            let aim = self.aim.unwrap_or(tracked);
            let desired = if snap {
                point.position
            } else {
                std::array::from_fn(|axis| {
                    let delta = led[axis] - aim[axis];
                    if delta > zone[axis] {
                        led[axis] - zone[axis]
                    } else if delta < -zone[axis] {
                        led[axis] + zone[axis]
                    } else {
                        aim[axis]
                    }
                })
            };
            // Damping approaches a target whose offset view is already inside the bounds, so the
            // view slows to a stop at a level's edge rather than meeting it at speed.
            let desired_view =
                self.hold_centre([desired[0] + offset[0], desired[1] + offset[1]], half);
            let desired = [desired_view[0] - offset[0], desired_view[1] - offset[1]];
            self.aim = Some(desired);
            let next = if snap || follow >= 1.0 {
                // A full interpolation step can round away from its endpoint.
                desired
            } else {
                std::array::from_fn(|axis| tracked[axis] + (desired[axis] - tracked[axis]) * follow)
            };
            self.tracked = Some(next);
            self.centre = self.hold_centre([next[0] + offset[0], next[1] + offset[1]], half);
        } else {
            self.aim = None;
            let tracked = self.tracked.unwrap_or(self.centre);
            self.tracked = Some(tracked);
            self.centre = self.hold_centre([tracked[0] + offset[0], tracked[1] + offset[1]], half);
        }
        self.shown = self.centre;
        self.view_half = Some(half);
    }

    /// Re-apply offset, zoom and bounds after a frame function replaced the camera or started an
    /// ease, without disturbing its ease state.
    pub(crate) fn apply_framing(&mut self, extent: Option<[f32; 2]>, level: Option<Rect>) {
        if self.level {
            let level = level.filter(|area| area.max.x > area.min.x && area.max.y > area.min.y);
            if level.is_some() && !same_rect(level, self.level_seen) {
                self.bounds = level;
                self.level_seen = level;
            }
        }
        let extent = extent.or(self.viewport).unwrap_or(DEFAULT_EXTENT);
        let half = self.half_view(extent);
        let offset = self.finite_offset();
        let tracked = self.tracked.unwrap_or(self.centre);
        self.tracked = Some(tracked);
        self.centre = self.hold_centre([tracked[0] + offset[0], tracked[1] + offset[1]], half);
        self.shown = self.centre;
        self.view_half = Some(half);
    }

    /// Apply any active shake on top of the settled view, held inside the bounds, and record the
    /// shown view rectangle for this picture. `strength` is how much of it the player wants.
    pub(crate) fn apply_shake(&mut self, extent: Option<[f32; 2]>, clock: f32, strength: f32) {
        let extent = extent.or(self.viewport).unwrap_or(DEFAULT_EXTENT);
        let half = self.half_view(extent);
        let mut shown = self.hold_centre(self.centre, half);
        if let Some(mut shake) = self.shake {
            let start = *shake.start.get_or_insert(clock);
            let time = self.shake_time.num().float();
            let elapsed = clock - start;
            if time <= 0.0 || elapsed >= time {
                self.shake = None;
            } else {
                let fade = 1.0 - elapsed.max(0.0) / time;
                let reach = shake.amount * fade * fade * strength;
                let offset: [f32; 2] = std::array::from_fn(|axis| {
                    reach * tremor(clock, u32::try_from(axis).unwrap_or(0))
                });
                // At an edge the bounds would cut a shake in half: an offset that would cross
                // them turns back into the level, so the shake keeps its size where there is room.
                let away = self.hold_centre([0, 1].map(|axis| shown[axis] + offset[axis]), half);
                for axis in 0..2 {
                    let crossed = (away[axis] - (shown[axis] + offset[axis])).abs() > 1e-6;
                    let sign = if crossed { -1.0 } else { 1.0 };
                    shown[axis] += sign * offset[axis];
                }
                shown = self.hold_centre(shown, half);
                self.shake = Some(shake);
            }
        }
        self.shown = shown;
        self.view_half = Some(half);
    }

    pub(crate) fn bounds(self, extent: [f32; 2]) -> (f32, Option<[f32; 2]>) {
        let (density, clip) = match self.ease {
            None => self.fit.bounds(extent),
            Some(ease) if ease.elapsed <= 0.0 => ease.from_fit.bounds(extent),
            Some(_) => self.view_at(extent).bounds(extent),
        };
        let zoom = clamped_zoom(self.zoom) / self.spread();
        (
            density * zoom,
            clip.map(|size| size.map(|axis| axis / zoom)),
        )
    }
}

/// The window a picture is assumed to fill before any screen has reported one.
const DEFAULT_EXTENT: [f32; 2] = [1280.0, 720.0];

/// The part of the view that keeps everybody: the rest is air between them and its edge.
pub(super) const WELL_INSIDE: f32 = 0.8;
/// The times a view takes to go most of the way out after people who part, and in again.
pub(super) const WIDEN: f32 = 0.12;
pub(super) const DRAW_IN: f32 = 0.6;

/// How many times a second a shake changes direction.
const TREMOR_RATE: f32 = 24.0;

const MIN_ZOOM: f32 = 0.01;
const MAX_ZOOM: f32 = 100.0;

fn clamped_zoom(zoom: f32) -> f32 {
    if zoom.is_finite() {
        zoom.clamp(MIN_ZOOM, MAX_ZOOM)
    } else if zoom.is_infinite() && zoom.is_sign_positive() {
        MAX_ZOOM
    } else {
        MIN_ZOOM
    }
}

fn same_rect(a: Option<Rect>, b: Option<Rect>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.min == b.min && a.max == b.max,
        (None, None) => true,
        _ => false,
    }
}

fn rect_around(centre: [f32; 2], half: [f32; 2]) -> Rect {
    let corner = |sign: f32| Vec2 {
        x: Num::from(centre[0] + sign * half[0]),
        y: Num::from(centre[1] + sign * half[1]),
    };
    Rect::new(corner(-1.0), corner(1.0))
}

/// A smooth, irregular value in -1 to 1 that depends only on the screen's clock and the axis:
/// value noise over hashed lattice points, so a replay at the same times shakes alike.
pub(super) fn tremor(clock: f32, axis: u32) -> f32 {
    let at = f64::from(clock) * f64::from(TREMOR_RATE);
    let cell = at.floor();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the fraction lies in 0 to 1 and lattice indices wrap by design"
    )]
    let (fraction, index) = ((at - cell) as f32, (cell as i64).cast_unsigned());
    let point = |index: u64| {
        let mut bits = index ^ (u64::from(axis) << 56) ^ 0x9e37_79b9_7f4a_7c15;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        bits ^= bits >> 31;
        #[expect(clippy::cast_precision_loss, reason = "24 bits fit a float exactly")]
        let unit = (bits >> 40) as f32 / (1_u64 << 24) as f32;
        unit * 2.0 - 1.0
    };
    let smooth = fraction * fraction * (3.0 - 2.0 * fraction);
    interpolate(point(index), point(index.wrapping_add(1)), smooth)
}

impl Ease {
    fn progress(self) -> f32 {
        let t = self.elapsed / self.duration;
        t * t * (3.0 - 2.0 * t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(
        camera: &mut Camera2d,
        extent: Option<[f32; 2]>,
        followed: Option<Followed>,
        level: Option<Rect>,
        dt: f32,
        clock: f32,
    ) {
        camera.settle_rig(extent, followed, level, dt);
        camera.apply_shake(extent, clock, 1.0);
    }

    #[test]
    fn easing_height_at_a_fixed_centre_visits_intermediate_views() {
        let extent = [640.0, 360.0];
        let mut camera = Camera2d::fit_height(10.0);
        let target = Camera2d::fit_height(5.0);
        for (elapsed, scale) in [(0.0, 36.0), (0.5, 48.0), (1.0, 72.0)] {
            camera.ease_to(target, crate::seconds(1));
            if elapsed > 0.0 {
                camera.advance(0.5);
            }
            assert_eq!(camera.bounds(extent), (scale, None));
            assert_eq!(camera.centre(), [0.0, 0.0]);
        }
    }

    #[test]
    fn easing_between_equal_visible_views_keeps_the_whole_playfield() {
        let extent = [640.0, 360.0];
        let exact = Camera2d::exactly(16.0, 9.0);
        let height = Camera2d::fit_height(9.0);
        let wide = Camera2d::fit(16.0, 8.0);
        for (mut camera, target) in [(exact, height), (height, exact), (wide, height)] {
            camera.observe_viewport(extent);
            for _ in 0..3 {
                camera.ease_to(target, crate::seconds(1));
                camera.advance(0.25);
                assert_eq!(camera.bounds(extent), (40.0, None));
            }
        }
    }

    #[test]
    fn real_side_bars_open_gradually_without_a_scale_change() {
        let extent = [800.0, 360.0];
        let mut camera = Camera2d::exactly(16.0, 9.0);
        camera.observe_viewport(extent);
        camera.ease_to(Camera2d::fit_height(9.0), crate::seconds(1));
        assert_eq!(camera.bounds(extent), (40.0, Some([16.0, 9.0])));
        camera.advance(0.5);
        assert_eq!(camera.bounds(extent), (40.0, Some([18.0, 9.0])));
        camera.advance(0.5);
        assert_eq!(camera.bounds(extent), (40.0, None));
    }

    #[test]
    fn a_new_target_uses_the_current_zoom_and_clip_as_its_start() {
        let extent = [640.0, 360.0];
        let mut camera = Camera2d::fit_height(10.0);
        camera.observe_viewport(extent);
        camera.ease_to(Camera2d::exactly(8.0, 5.0), crate::seconds(1));
        camera.advance(0.5);
        let midpoint = camera.bounds(extent);
        camera.ease_to(Camera2d::fit_height(6.0), crate::seconds(1));
        assert_eq!(camera.bounds(extent), midpoint);
        camera.advance(1.0);
        assert_eq!(camera.bounds(extent), (60.0, None));
    }

    #[test]
    fn following_camera_snaps_exactly_and_then_resumes_damping() {
        let mut camera = Camera2d::exactly(16.0, 9.0).damping(crate::seconds(0.15));
        camera.centre = [-0.9, 0.9];
        let destination = [1.5, -1.5];
        let follow = |position, snap| Followed {
            position,
            velocity: [0.0; 2],
            reach: [0.0; 2],
            snap,
        };
        settle(
            &mut camera,
            None,
            Some(follow(destination, true)),
            None,
            1.0 / 60.0,
            0.0,
        );
        assert_eq!(camera.centre, destination);

        settle(
            &mut camera,
            None,
            Some(follow([2.5, -2.5], false)),
            None,
            1.0 / 60.0,
            0.0,
        );
        assert!(camera.centre[0] > 1.5 && camera.centre[0] < 2.5);
        assert!(camera.centre[1] < -1.5 && camera.centre[1] > -2.5);
    }

    #[test]
    fn a_shake_at_an_edge_turns_back_into_the_level_rather_than_stopping() {
        let level = Rect::new(crate::vec2(0, 0), crate::vec2(32, 20));
        let mut camera = Camera2d::exactly(16.0, 9.0).inside(level);
        camera.shake_time = crate::seconds(10);
        let at_edge = Followed {
            position: [1.0, 10.0],
            velocity: [0.0; 2],
            reach: [0.0; 2],
            snap: true,
        };
        settle(&mut camera, None, Some(at_edge), None, 1.0 / 60.0, 0.0);
        let rest = camera.shown();
        camera.shake(0.5);
        let mut displaced = 0;
        for picture in 1..=60_u8 {
            let followed = Followed {
                snap: false,
                ..at_edge
            };
            let clock = f32::from(picture) / 60.0;
            settle(&mut camera, None, Some(followed), None, 1.0 / 60.0, clock);
            let shown = camera.shown();
            assert!(shown[0] >= rest[0], "the shake left the level: {shown:?}");
            if shown[0] - rest[0] > 1e-3 {
                displaced += 1;
            }
        }
        assert!(displaced >= 55, "only {displaced} of 60 pictures shook");
    }
}
