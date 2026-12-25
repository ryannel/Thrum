//! How a 3D game's scenes are drawn, beyond what is in them.
use crate::Light3d;

/// How a 3D game is drawn: its edges, its shade and what light does after it lands.
///
/// A 3D game has [`Look::standard`] with nothing set. Name a look with
/// [`Game::look`](crate::Game::look) to turn a part off or up. Each device draws what it can: the
/// `status` tool of `thrum mcp` says what was asked for, what was chosen and why.
///
/// Every part together costs about 9 to 14 milliseconds of an M3 Max's graphics time for each
/// picture at 1920 by 1080, and [`Look::plain`] 3 to 5. Each part below says its share of that.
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
    pub(crate) gives_way: [Option<GivesWay>; GivesWay::STANDARD.len()],
    pub(crate) contact: Contact,
    pub(crate) bounce: bool,
    pub(crate) reflections: bool,
    pub(crate) lamp_shadows: bool,
    pub(crate) lamps: u32,
    pub(crate) water: WaterDetail,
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
    /// Smooth edges, rebuilt from several pictures. The picture gives way when it must, to hold the
    /// display's rate: see [`Look::gives_way`].
    ///
    /// ```
    /// assert_eq!(thrum::Edges::default(), thrum::Edges::Smooth);
    /// ```
    #[default]
    Smooth,
    /// Smooth edges, always drawn at the window's own size and with everything on, however late the
    /// pictures come.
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

/// How much of its [water](crate::Water) a [`Look`] draws. Each means the same on every device.
///
/// ```
/// let _lake = thrum::Look::standard().water(thrum::WaterDetail::Fine);
/// ```
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WaterDetail {
    /// Waves, colour and foam. The water mirrors what the camera sees of the shore and the sky.
    ///
    /// ```
    /// let _pond = thrum::Look::standard().water(thrum::WaterDetail::Simple);
    /// ```
    Simple,
    /// It mirrors the land that stands round it, in the picture or not, and the Sun draws its net of
    /// light on the bed.
    ///
    /// ```
    /// assert_eq!(thrum::WaterDetail::default(), thrum::WaterDetail::Standard);
    /// ```
    #[default]
    Standard,
    /// Every ripple, a sharper mirror and a finer net of light, for a picture that looks across water
    /// from near by.
    ///
    /// ```
    /// let _cove = thrum::Look::standard().water(thrum::WaterDetail::Fine);
    /// ```
    Fine,
}

/// A part of the picture that can give way when a device cannot draw it in time: see
/// [`Look::gives_way`].
///
/// ```
/// use thrum::GivesWay;
/// assert_eq!(GivesWay::STANDARD[0], GivesWay::Size);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GivesWay {
    /// The size the picture is drawn at before it is rebuilt at the window's. It goes down in steps
    /// of 85, 75 and 67 parts of a hundred in each direction, and never lower.
    ///
    /// ```
    /// let _sharp = thrum::Look::standard().gives_way(&[thrum::GivesWay::Air]);
    /// ```
    Size,
    /// How often the clouds of the [`Weather`](crate::Weather) are worked out again, from a quarter
    /// of them for each picture to a sixteenth.
    ///
    /// ```
    /// let _drift = thrum::Look::standard().gives_way(&[thrum::GivesWay::Outdoors]);
    /// ```
    Outdoors,
    /// How finely [water](crate::Water) is worked out where nobody looks for it: the ripples that a
    /// current raises, the foam, the net of light on the bed and what the water shows of the shore.
    /// It keeps its waves, its colour and its mirror.
    ///
    /// ```
    /// let _lake = thrum::Look::standard().gives_way(&[thrum::GivesWay::Water]);
    /// ```
    Water,
    /// How often the sky's light and the haze are worked out again.
    ///
    /// ```
    /// let _haze = thrum::Look::standard().gives_way(&[thrum::GivesWay::Air]);
    /// ```
    Air,
    /// How many lamps have their shadows worked out again for each picture, so that the shadow of
    /// something quick lags a little.
    ///
    /// ```
    /// let _lag = thrum::Look::standard().gives_way(&[thrum::GivesWay::LampShadows]);
    /// ```
    LampShadows,
    /// How soon the light that bounces about a room follows a change, such as a door that opens. A
    /// place where nothing changes looks the same.
    ///
    /// ```
    /// let _slow = thrum::Look::standard().gives_way(&[thrum::GivesWay::BouncedLight]);
    /// ```
    BouncedLight,
    /// How finely contact shading is gathered.
    ///
    /// ```
    /// let _coarse = thrum::Look::standard().gives_way(&[thrum::GivesWay::Contact]);
    /// ```
    Contact,
    /// How many particles the bursts and streams of [`Draw3d`](crate::Draw3d) throw. Those in the
    /// air live out their lives.
    ///
    /// ```
    /// let _thin = thrum::Look::standard().gives_way(&[thrum::GivesWay::Particles]);
    /// ```
    Particles,
    /// Reflections of what the camera sees: first those in rough surfaces, then all of them. The
    /// mirror of a lake goes last of all, and the water then shows what the camera sees.
    ///
    /// ```
    /// let _dull = thrum::Look::standard().gives_way(&[thrum::GivesWay::Reflections]);
    /// ```
    Reflections,
}

impl GivesWay {
    /// The order of a look that names none. What a player notices least goes first.
    ///
    /// ```
    /// use thrum::GivesWay;
    /// assert_eq!(GivesWay::STANDARD.last(), Some(&GivesWay::Reflections));
    /// ```
    pub const STANDARD: [Self; 9] = [
        Self::Size,
        Self::Outdoors,
        Self::Water,
        Self::Air,
        Self::LampShadows,
        Self::BouncedLight,
        Self::Contact,
        Self::Particles,
        Self::Reflections,
    ];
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
            gives_way: order(&GivesWay::STANDARD),
            contact: Contact::Screen,
            bounce: true,
            reflections: true,
            lamp_shadows: true,
            lamps: Light3d::MOST,
            water: WaterDetail::Standard,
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
            gives_way: order(&GivesWay::STANDARD),
            contact: Contact::Off,
            bounce: false,
            reflections: false,
            lamp_shadows: false,
            lamps: Light3d::MOST,
            water: WaterDetail::Simple,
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

    /// Say what gives way, first to last, when a device cannot draw the picture in time. A part that
    /// is not named never does.
    ///
    /// Smooth edges hold the display's rate this way by themselves: up to 120 pictures a second on
    /// a Mac or an iPhone whose screen shows them, and the screen's rate in a browser. Each part
    /// goes as far as it can before the next one starts, and comes back when there is room. Only
    /// what the graphics chip is late with gives way, because a plainer picture does nothing for
    /// rules that take too long. When nothing is left to give, a fast screen shows every second
    /// picture, evenly. The `status` tool of `thrum mcp` says what gave way and why.
    ///
    /// ```
    /// use thrum::{GivesWay, Look};
    /// // A mirror maze: keep its reflections, whatever it takes.
    /// let _maze = Look::standard().gives_way(&[
    ///     GivesWay::Air,
    ///     GivesWay::Contact,
    ///     GivesWay::LampShadows,
    ///     GivesWay::Size,
    /// ]);
    /// ```
    #[must_use]
    pub const fn gives_way(mut self, parts: &[GivesWay]) -> Self {
        self.gives_way = order(parts);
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
    /// about 0.5 to 2.5 milliseconds, more where much of the floor is smooth.
    ///
    /// ```
    /// let _dull = thrum::Look::standard().reflections(false);
    /// ```
    #[must_use]
    pub const fn reflections(mut self, on: bool) -> Self {
        self.reflections = on;
        self
    }

    /// Let things cast shadows from a [`Light3d`]. In a street of 12 lamps it costs about 0.6
    /// milliseconds on a device with rays, and 1.3 on one that draws the shadows.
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

    /// Choose how much of its [water](crate::Water) the game draws. A scene without water pays
    /// nothing for it.
    ///
    /// ```
    /// use thrum::{Look, WaterDetail};
    /// let _far = Look::standard().water(WaterDetail::Simple);
    /// ```
    #[must_use]
    pub const fn water(mut self, detail: WaterDetail) -> Self {
        self.water = detail;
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

/// The parts in the order they are first named.
const fn order(parts: &[GivesWay]) -> [Option<GivesWay>; GivesWay::STANDARD.len()] {
    let mut order = [None; GivesWay::STANDARD.len()];
    let mut held = 0;
    let mut at = 0;
    while at < parts.len() {
        let mut before = 0;
        while before < at && parts[before] as u8 != parts[at] as u8 {
            before += 1;
        }
        if before == at {
            order[held] = Some(parts[at]);
            held += 1;
        }
        at += 1;
    }
    order
}
