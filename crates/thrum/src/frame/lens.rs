//! The lens a 3D scene is seen through, on this player's screen.
use crate::Seconds;

use super::camera3d::finite;

/// The text the display draws a lens with, which only a scene that has one brings along.
#[cfg(all(
    feature = "play",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
pub(crate) type Glass = thrum_render::synthetic::LensShader;
#[cfg(not(all(
    feature = "play",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
)))]
pub(crate) type Glass = ();

/// The engine's own glass.
pub(crate) const fn glass() -> Glass {
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    return Glass::engine();
}

/// How much further out the scene is read in a corner than in the middle at full bend, as
/// `thrum-render` has it.
const BEND: f32 = 0.25;
/// The flashes a lens keeps. A new one takes the place of the oldest.
const MOST: usize = 8;
/// The most that a lens brightens or darkens a picture, in stops.
const STOPS: f32 = 12.0;

/// The lens a 3D scene is seen through: `scene.lens` puts it in front of the scene, and a frame
/// function changes it with `Screen<Lens>`.
///
/// Each part but `exposure` goes from 0 for none to 1. The interface lies in front of the lens and
/// stays as it is.
///
/// ```
/// use thrum::prelude::*;
/// fn bodycam(scene: &mut Scene) {
///     scene.lens(Lens::clean().vignette(0.4).grain(0.4).fringe(0.3).bend(0.4));
/// }
/// fn hurt(mut lens: Screen<Lens>) { lens.vignette = 0.8; }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// How far the picture darkens toward its edges. At 1 the corners are black.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn faint(mut lens: Screen<Lens>) { lens.vignette = 0.9; }
    /// ```
    pub vignette: f32,
    /// How much film grain lies on the picture, new in each one.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn old_film(mut lens: Screen<Lens>) { lens.grain = 0.7; }
    /// ```
    pub grain: f32,
    /// How far red and blue part toward the corners. At 1 they are a hundredth of the way from the
    /// middle apart from green.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn cheap_glass(mut lens: Screen<Lens>) { lens.fringe = 0.5; }
    /// ```
    pub fringe: f32,
    /// How far straight lines bow outward. At 1 it is the glass of a door viewer. A frame
    /// function's change shows from the next picture, so that [`Camera3d::ray`](crate::Camera3d::ray)
    /// and the picture agree.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn drunk(mut lens: Screen<Lens>, frame: Frame) { lens.bend = 0.3 + 0.2 * frame.seconds().sin(); }
    /// ```
    pub bend: f32,
    /// How much brighter the picture is, in stops: 1 is twice as bright and −1 half. It goes to 12
    /// either way, and at −12 a noon is black.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn blink(mut lens: Screen<Lens>) { lens.exposure = -4.0; }
    /// ```
    pub exposure: f32,
    flashes: [Option<Flash>; MOST],
    /// What the flashes added to the last picture, in stops.
    dazzle: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Flash {
    stops: f32,
    time: f32,
    /// The second of the screen's clock in which it first showed.
    start: Option<f64>,
}

impl Default for Lens {
    fn default() -> Self {
        Self::clean()
    }
}

impl Lens {
    /// A lens that changes nothing until something is asked of it.
    ///
    /// ```
    /// assert_eq!(thrum::Lens::clean(), thrum::Lens::default());
    /// ```
    pub const fn clean() -> Self {
        Self {
            vignette: 0.0,
            grain: 0.0,
            fringe: 0.0,
            bend: 0.0,
            exposure: 0.0,
            flashes: [None; MOST],
            dazzle: 0.0,
        }
    }

    /// Darken the picture toward its edges.
    ///
    /// ```
    /// let _tunnel = thrum::Lens::clean().vignette(0.8);
    /// ```
    #[must_use]
    pub const fn vignette(mut self, amount: f32) -> Self {
        self.vignette = amount;
        self
    }

    /// Lay film grain on the picture.
    ///
    /// ```
    /// let _film = thrum::Lens::clean().grain(0.5);
    /// ```
    #[must_use]
    pub const fn grain(mut self, amount: f32) -> Self {
        self.grain = amount;
        self
    }

    /// Part red and blue toward the corners.
    ///
    /// ```
    /// let _cheap = thrum::Lens::clean().fringe(0.4);
    /// ```
    #[must_use]
    pub const fn fringe(mut self, amount: f32) -> Self {
        self.fringe = amount;
        self
    }

    /// Bow straight lines outward.
    ///
    /// ```
    /// let _wide = thrum::Lens::clean().bend(0.4);
    /// ```
    #[must_use]
    pub const fn bend(mut self, amount: f32) -> Self {
        self.bend = amount;
        self
    }

    /// Brighten the picture by so many stops, or darken it for a negative number.
    ///
    /// ```
    /// let _gloom = thrum::Lens::clean().exposure(-1.0);
    /// ```
    #[must_use]
    pub const fn exposure(mut self, stops: f32) -> Self {
        self.exposure = stops;
        self
    }

    /// Dazzle: brighten the picture by so many stops at once, and let it fall back in this time.
    /// Flashes add up. A player can turn them down in the menu.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Event)] struct Blast;
    /// fn dazzle(blasts: Events<Blast>, mut lens: Screen<Lens>) {
    ///     for _ in blasts.read() { lens.flash(2.0, seconds(0.4)); }
    /// }
    /// ```
    pub fn flash(&mut self, stops: f32, time: Seconds) {
        let flash = Flash {
            stops: finite(stops, 0.0),
            time: time.num().float().max(0.0),
            start: None,
        };
        let slot = self.flashes.iter().position(Option::is_none);
        let slot = slot.unwrap_or_else(|| {
            self.flashes.rotate_left(1);
            MOST - 1
        });
        self.flashes[slot] = Some(flash);
    }

    /// How much brighter the last picture was, in stops, with every flash in it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Lens::clean().exposure(-1.0).stops(), -1.0);
    /// ```
    pub fn stops(&self) -> f32 {
        (finite(self.exposure, 0.0) + self.dazzle).clamp(-STOPS, STOPS)
    }

    /// Work out this picture's flashes, as much of them as the player wants, and forget the spent.
    pub(crate) fn settle(&mut self, clock: f64, wanted: f32) {
        let mut dazzle = 0.0;
        for slot in &mut self.flashes {
            let Some(flash) = slot else { continue };
            let age = clock - *flash.start.get_or_insert(clock);
            #[expect(clippy::cast_possible_truncation, reason = "a flash is short")]
            let age = age as f32;
            if age > 0.0 && age >= flash.time {
                *slot = None;
                continue;
            }
            let left = 1.0 - age / flash.time.max(f32::MIN_POSITIVE);
            dazzle += flash.stops * left;
        }
        self.dazzle = dazzle * finite(wanted, 1.0).clamp(0.0, 1.0);
    }

    /// Forget every flash: the world went back to before them.
    pub(crate) fn still(&mut self) {
        self.flashes = [None; MOST];
        self.dazzle = 0.0;
    }

    /// The bend a picture is drawn with.
    pub(crate) fn bow(&self) -> f32 {
        part(self.bend)
    }

    /// Its parts as a picture is drawn with them, seen by a view with this bend.
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn picture(&self, bend: f32, clock: f64) -> thrum_render::synthetic::LensPicture {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the low bits of a count of milliseconds"
        )]
        let picture = (clock * 1_000.0).round() as u64 as u32;
        thrum_render::synthetic::LensPicture {
            vignette: part(self.vignette),
            grain: part(self.grain),
            fringe: part(self.fringe),
            bend,
            // A picture shown or replayed again has the grain it had.
            picture,
        }
    }
}

fn part(amount: f32) -> f32 {
    finite(amount, 0.0).clamp(0.0, 1.0)
}

/// Where a bent picture shows the scene: the place in an unbent one of a point of the picture. Both
/// are from the middle, in halves of the height, and `corner` is a corner's distance.
pub(crate) fn unbent(bend: f32, at: [f32; 2], corner: f32) -> [f32; 2] {
    let r2 = (at[0] * at[0] + at[1] * at[1]) / (corner * corner);
    let bend = bend * BEND;
    let scale = (1.0 + bend * r2) / (1.0 + bend);
    at.map(|axis| axis * scale)
}

/// The other way: where a bent picture shows what an unbent one has at a point.
#[cfg(any(all(feature = "dev", feature = "play"), test))]
pub(crate) fn bent(bend: f32, at: [f32; 2], corner: f32) -> [f32; 2] {
    let bend = bend * BEND;
    let far = at[0].hypot(at[1]) / corner;
    if bend <= 0.0 || far <= 0.0 {
        return at;
    }
    // The answer of r + b·r³ = far·(1 + b), by Newton's steps.
    let mut r = far;
    for _ in 0..4 {
        r -= (r + bend * r * r * r - far * (1.0 + bend)) / (1.0 + 3.0 * bend * r * r);
    }
    at.map(|axis| axis * r / far)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seconds;

    #[test]
    fn a_grid_of_points_comes_back_through_the_bend() {
        for bend in [0.0, 0.1, 0.4, 1.0] {
            let corner = 1.6_f32.hypot(1.0);
            for x in -8..=8 {
                for y in -5..=5 {
                    let at = [x, y].map(|axis: i8| f32::from(axis) / 5.0);
                    let [u, v] = bent(bend, unbent(bend, at, corner), corner);
                    // A four-thousandth of a pixel at 1080 lines.
                    let far = (u - at[0]).hypot(v - at[1]);
                    assert!(far < 5e-7 * 540.0, "{at:?} came back as {u} {v} at {bend}");
                }
            }
            let edge = unbent(bend, [1.6, 1.0], corner);
            assert!((edge[0] - 1.6).abs() < 1e-6, "the corners stay");
        }
    }

    #[test]
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    fn the_picture_and_the_ray_bend_alike() {
        for (bend, r) in [(0.4_f32, 0.0_f32), (0.4, 0.5), (1.0, 0.7), (1.0, 1.0)] {
            let drawn = thrum_render::synthetic::LensPicture::bent(bend, r * r) * r;
            assert_eq!(unbent(bend, [r, 0.0], 1.0)[0].to_bits(), drawn.to_bits());
        }
    }

    #[test]
    fn flashes_add_up_and_die_in_their_own_time() {
        let mut lens = Lens::clean().exposure(-1.0);
        lens.flash(2.0, seconds(0.4));
        lens.settle(10.0, 1.0);
        assert!((lens.stops() - 1.0).abs() < 1e-6);
        lens.flash(1.0, seconds(1.0));
        lens.settle(10.2, 1.0);
        assert!((lens.stops() - 1.0).abs() < 1e-5, "half of two and one");
        lens.settle(10.7, 0.5);
        assert!((lens.stops() + 0.75).abs() < 1e-5, "half of one, as wanted");
        lens.settle(11.3, 1.0);
        assert_eq!(lens, Lens::clean().exposure(-1.0));
    }

    #[test]
    fn a_ninth_flash_takes_the_place_of_the_oldest() {
        let mut lens = Lens::clean();
        lens.flash(8.0, seconds(1.0));
        for _ in 0..8 {
            lens.flash(1.0, seconds(1.0));
        }
        lens.settle(0.0, 1.0);
        assert!((lens.stops() - 8.0).abs() < 1e-6);
    }
}
