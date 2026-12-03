use crate::{Entity, Seconds, Vec2};

#[derive(Clone, Copy, PartialEq)]
struct Fit {
    width: f32,
    height: f32,
    clip: f32,
}

impl Fit {
    fn between(self, to: Self, fraction: f32) -> Self {
        Self {
            width: interpolate(self.width, to.width, fraction),
            height: interpolate(self.height, to.height, fraction),
            clip: interpolate(self.clip, to.clip, fraction),
        }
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
    ease: Option<Ease>,
}

#[derive(Clone, Copy)]
struct Ease {
    from: [f32; 2],
    to: [f32; 2],
    from_fit: Fit,
    to_fit: Fit,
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
            fit: Fit {
                width,
                height,
                clip: 0.0,
            },
            centre: [0.0; 2],
            target: Target::Point,
            damping: Seconds::ZERO,
            ease: None,
        }
    }

    /// Show exactly this rectangle, with bars in the rest of the picture.
    ///
    /// ```
    /// let _camera = thrum::Camera2d::exactly(40.0, 22.5);
    /// ```
    pub const fn exactly(width: f32, height: f32) -> Self {
        Self {
            fit: Fit {
                width,
                height,
                clip: 1.0,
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
            fit: Fit {
                width: 0.0,
                height,
                clip: 0.0,
            },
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
        let to_fit = self.ease.map_or(self.fit, |ease| ease.to_fit);
        if to_fit == other.fit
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
        let from_fit = self.fit;
        *self = other;
        self.ease = None;
        let duration = duration.num().float();
        if duration > 0.0
            && (from.map(f32::to_bits) != other.centre.map(f32::to_bits) || from_fit != other.fit)
        {
            self.centre = from;
            self.fit = from_fit;
            self.ease = Some(Ease {
                from,
                to: other.centre,
                from_fit,
                to_fit: other.fit,
                duration,
                elapsed: 0.0,
            });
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
            self.fit = ease.to_fit;
            self.ease = None;
        } else {
            let t = ease.elapsed / ease.duration;
            let smooth = t * t * (3.0 - 2.0 * t);
            for (index, current) in self.centre.iter_mut().enumerate() {
                *current = interpolate(ease.from[index], ease.to[index], smooth);
            }
            self.fit = ease.from_fit.between(ease.to_fit, smooth);
            self.ease = Some(ease);
        }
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

    #[cfg(any(
        test,
        all(feature = "play", any(target_os = "macos", target_arch = "wasm32"))
    ))]
    pub(crate) fn follow_position(&mut self, position: [f32; 2], dt: f32, snap: bool) {
        let damping = self.damping.num().float();
        if snap || damping <= 0.0 {
            // A full interpolation step can round away from its endpoint.
            self.centre = position;
        } else {
            let follow = 1.0 - (-dt / damping).exp();
            for (centre, to) in self.centre.iter_mut().zip(position) {
                *centre += (to - *centre) * follow;
            }
        }
    }

    #[cfg(any(
        test,
        all(feature = "play", any(target_os = "macos", target_arch = "wasm32"))
    ))]
    pub(crate) fn bounds(self, extent: [f32; 2]) -> (f32, Option<[f32; 2]>) {
        let height_scale = extent[1] / self.fit.height;
        let scale = if self.fit.width != 0.0 {
            (extent[0] / self.fit.width).min(height_scale)
        } else {
            height_scale
        };
        let clip = if self.fit.clip == 0.0 {
            None
        } else if self.fit.clip >= 1.0 {
            Some([self.fit.width, self.fit.height])
        } else {
            let from = extent.map(|pixels| pixels / scale);
            Some([
                interpolate(from[0], self.fit.width, self.fit.clip),
                interpolate(from[1], self.fit.height, self.fit.clip),
            ])
        };
        (scale, clip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_new_target_uses_the_current_zoom_and_clip_as_its_start() {
        let extent = [640.0, 360.0];
        let mut camera = Camera2d::fit_height(10.0);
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
        camera.follow_position(destination, 1.0 / 60.0, true);
        assert_eq!(camera.centre, destination);

        camera.follow_position([2.5, -2.5], 1.0 / 60.0, false);
        assert!(camera.centre[0] > 1.5 && camera.centre[0] < 2.5);
        assert!(camera.centre[1] < -1.5 && camera.centre[1] > -2.5);
    }
}
