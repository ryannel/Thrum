//! How a 3D game's scenes are drawn, beyond what is in them.
use crate::Light3d;

/// How a 3D game is drawn: its edges, its shade and what light does after it lands.
///
/// A 3D game has [`Look::standard`] with nothing set. Name a look with
/// [`Game::look`](crate::Game::look) to turn a part off or up. Each device draws what it can: the
/// `status` tool of `thrum mcp` says what was asked for, what was chosen and why.
///
/// Every part together costs about 10 to 16 milliseconds of an M3 Max's graphics time for each
/// picture at 1920 by 1080, and [`Look::plain`] 4 to 6. Each part below says its share of that.
///
/// ```
/// use thrum::prelude::*;
/// use thrum::Contact;
/// let look = Look::standard().reflections(false).contact(Contact::Traced);
/// let _game = Game::new("Yard").scene(|_: &mut Scene| {}).look(look);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub(crate) edges: Edges,
    pub(crate) contact: Contact,
    pub(crate) bounce: bool,
    pub(crate) reflections: bool,
    pub(crate) lamp_shadows: bool,
    pub(crate) lamps: u32,
    pub(crate) bloom: f32,
    pub(crate) exposure: f32,
}

/// How a [`Look`] draws edges and fine detail.
///
/// ```
/// let _still = thrum::Look::standard().edges(thrum::Edges::Full);
/// ```
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Edges {
    /// One sample a pixel: jagged edges, and nothing carried from one picture to the next.
    ///
    /// ```
    /// let _pixels = thrum::Look::standard().edges(thrum::Edges::Rough);
    /// ```
    Rough,
    /// Smooth edges, rebuilt from several pictures. On a Mac the picture is drawn smaller than the
    /// window when it must be, to hold the display's rate.
    ///
    /// ```
    /// assert_eq!(thrum::Edges::default(), thrum::Edges::Smooth);
    /// ```
    #[default]
    Smooth,
    /// Smooth edges, always drawn at the window's own size.
    ///
    /// ```
    /// let _sharp = thrum::Look::standard().edges(thrum::Edges::Full);
    /// ```
    Full,
}

/// How a [`Look`] darkens the places light cannot reach: corners, seams and the ground under a
/// thing that stands on it.
///
/// ```
/// let _traced = thrum::Look::standard().contact(thrum::Contact::Traced);
/// ```
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Contact {
    /// None. Things seem to float a little.
    ///
    /// ```
    /// let _flat = thrum::Look::standard().contact(thrum::Contact::Off);
    /// ```
    Off,
    /// From what the camera sees.
    ///
    /// ```
    /// assert_eq!(thrum::Contact::default(), thrum::Contact::Screen);
    /// ```
    #[default]
    Screen,
    /// By rays, which also find what is out of the picture. A device without rays uses
    /// [`Screen`](Self::Screen).
    ///
    /// ```
    /// let _exact = thrum::Look::standard().contact(thrum::Contact::Traced);
    /// ```
    Traced,
}

impl Default for Look {
    fn default() -> Self {
        Self::standard()
    }
}

impl Look {
    /// Everything on: smooth edges, contact shading, bounced light, reflections, lamps that cast
    /// shadows and a gentle bloom.
    ///
    /// ```
    /// assert_eq!(thrum::Look::standard(), thrum::Look::default());
    /// ```
    pub const fn standard() -> Self {
        Self {
            edges: Edges::Smooth,
            contact: Contact::Screen,
            bounce: true,
            reflections: true,
            lamp_shadows: true,
            lamps: Light3d::MOST,
            bloom: 1.0,
            exposure: 0.0,
        }
    }

    /// The Sun, its shadows, the sky's light and the lamps, with every other part off. It is the
    /// cheapest look, for a game that wants flat, hard-edged pictures.
    ///
    /// ```
    /// use thrum::{Edges, Look};
    /// let _toy = Look::plain().edges(Edges::Smooth);
    /// ```
    pub const fn plain() -> Self {
        Self {
            edges: Edges::Rough,
            contact: Contact::Off,
            bounce: false,
            reflections: false,
            lamp_shadows: false,
            lamps: Light3d::MOST,
            bloom: 0.0,
            exposure: 0.0,
        }
    }

    /// Choose how edges are drawn. Smooth ones cost about 1 to 2 milliseconds.
    ///
    /// ```
    /// let _pixels = thrum::Look::standard().edges(thrum::Edges::Rough);
    /// ```
    #[must_use]
    pub const fn edges(mut self, edges: Edges) -> Self {
        self.edges = edges;
        self
    }

    /// Choose how the places light cannot reach are darkened. From the screen it costs about 0.3
    /// milliseconds beside the bounce, and by rays several more.
    ///
    /// ```
    /// let _flat = thrum::Look::standard().contact(thrum::Contact::Off);
    /// ```
    #[must_use]
    pub const fn contact(mut self, contact: Contact) -> Self {
        self.contact = contact;
        self
    }

    /// Let lit surfaces light what is near them, as a red wall warms the floor at its foot. Without
    /// it a room is lit only by its lamps and the sky. It costs about 3 milliseconds, the most of
    /// any part.
    ///
    /// ```
    /// let _direct = thrum::Look::standard().bounce(false);
    /// ```
    #[must_use]
    pub const fn bounce(mut self, on: bool) -> Self {
        self.bounce = on;
        self
    }

    /// Show what the camera sees in smooth surfaces. Without it they show only the sky. It costs
    /// about 0.5 to 3 milliseconds, more where much of the floor is smooth.
    ///
    /// ```
    /// let _dull = thrum::Look::standard().reflections(false);
    /// ```
    #[must_use]
    pub const fn reflections(mut self, on: bool) -> Self {
        self.reflections = on;
        self
    }

    /// Let things cast shadows from a [`Light3d`]. It needs a device with rays; elsewhere a lamp
    /// shines through what is in its way. It costs about 1 millisecond in a
    /// street of 12 lamps.
    ///
    /// ```
    /// let _through = thrum::Look::standard().lamp_shadows(false);
    /// ```
    #[must_use]
    pub const fn lamp_shadows(mut self, on: bool) -> Self {
        self.lamp_shadows = on;
        self
    }

    /// The most lamps one picture shows, up to 256. When a scene holds more, the ones that matter
    /// least from the camera are left out, and the screen's diagnostics say so.
    ///
    /// ```
    /// let _city = thrum::Look::standard().lamps(200);
    /// ```
    #[must_use]
    pub const fn lamps(mut self, most: u32) -> Self {
        self.lamps = if most > 256 { 256 } else { most };
        self
    }

    /// Set how far the glow round something bright spreads its light: 0 not at all, 1 gently, and
    /// more for a dreamlike picture, up to 10. It costs about 0.5 milliseconds.
    ///
    /// ```
    /// let _dream = thrum::Look::standard().bloom(3.0);
    /// ```
    #[must_use]
    pub const fn bloom(mut self, amount: f32) -> Self {
        // A `const fn` has no `clamp`; a value that is not a number reads as none.
        self.bloom = if amount > 10.0 {
            10.0
        } else if amount > 0.0 {
            amount
        } else {
            0.0
        };
        self
    }

    /// Make every picture brighter or darker than the eye would have it, in stops, by at most 8
    /// either way. One stop up is twice the light.
    ///
    /// ```
    /// let _gloomy = thrum::Look::standard().exposure(-1.0);
    /// ```
    #[must_use]
    pub const fn exposure(mut self, stops: f32) -> Self {
        // A `const fn` has no `clamp`; a value that is not a number reads as none.
        self.exposure = if stops > 8.0 {
            8.0
        } else if stops < -8.0 {
            -8.0
        } else if stops.is_nan() {
            0.0
        } else {
            stops
        };
        self
    }
}
