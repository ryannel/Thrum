//! A model with legs that walks by itself, and what a picture showed of one.
//!
//! [`Figure`] is world state and says little: what the figure stands on. Where its feet are belongs
//! to the screen that draws it, in `game/figures.rs`, and is never saved or sent.
use crate::{Component, Layer, Layers};

/// The most layers a figure stands on by name.
const LAYERS: usize = 4;

/// Make a rigged [`Model`](crate::Model) walk, run, turn and stop as its entity moves.
///
/// The rules move the entity, and the figure works out the steps: which foot goes where, when to
/// break into a run and how to come to a stop. The model needs a clip named `Idle` and at least one
/// gait, such as `Walk` or `Run`. Nothing the figure does moves the entity.
///
/// ```
/// use thrum::prelude::*;
/// # const PERSON: ModelAsset = ModelAsset::new("person", [-0.4, 0.0, -0.2], [0.4, 1.8, 0.2]);
/// const PEOPLE: Layer = Layer::new("people");
/// fn arrive(mut entities: Entities) {
///     let body = Collider3d::capsule(0.35, 1.8).standing().on(PEOPLE);
///     entities.spawn((Transform3d::ORIGIN, body, Model::new(PERSON), Figure::new()));
/// }
/// ```
#[derive(Component, Default)]
pub struct Figure {
    /// The layers it stands on, or none for everything that bears it.
    on: [Option<Layer>; LAYERS],
    /// Whether it is on a ladder, a wall or a rope. It plays its climb at the pace that the entity
    /// goes up or down, and looks for no ground until this is `false` again.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # #[derive(Component)] struct Rung;
    /// const RUNGS: Layer = Layer::new("rungs");
    /// fn grab(hero: Single<(&Transform3d, &mut Figure)>, space: Space3d) {
    ///     let (at, mut figure) = hero.into_inner();
    ///     figure.climbing = space.within(at.position, 0.6).on(RUNGS).any();
    /// }
    /// ```
    pub climbing: bool,
}

impl Figure {
    /// A figure that stands on the level and on every entity's collider but a sensor's or another
    /// figure's.
    ///
    /// ```
    /// let _figure = thrum::Figure::new();
    /// ```
    pub const fn new() -> Self {
        Self {
            on: [None; LAYERS],
            climbing: false,
        }
    }

    /// Say what it stands on, when it passes through some of the level or the entities. It takes up
    /// to four layers. A lift that carries it is on one of them.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const GROUND: Layer = Layer::new("ground");
    /// const BRIDGE: Layer = Layer::new("bridge");
    /// let _figure = Figure::new().on((GROUND, BRIDGE));
    /// ```
    ///
    /// # Panics
    /// There are more than four layers.
    #[must_use]
    pub fn on(mut self, layers: impl Into<Layers>) -> Self {
        let layers = layers.into();
        assert!(
            layers.iter().count() <= LAYERS,
            "Figure::on: a figure names at most {LAYERS} layers to stand on"
        );
        self.on = [None; LAYERS];
        for (slot, layer) in self.on.iter_mut().zip(layers.iter()) {
            *slot = Some(layer);
        }
        self
    }

    /// The same figure, without what it does from tick to tick.
    #[cfg_attr(not(feature = "play"), expect(dead_code, reason = "a picture asks"))]
    pub(crate) const fn at_rest(mut self) -> Self {
        self.climbing = false;
        self
    }

    /// The layers it stands on, or `None` for all of them.
    #[cfg_attr(not(feature = "play"), expect(dead_code, reason = "a picture asks"))]
    pub(crate) fn layers(self) -> Option<Layers> {
        let mut named = self.on.into_iter().flatten();
        let first = Layers::of(named.next()?);
        Some(named.fold(first, Layers::with))
    }
}

/// How a [`Figure`] stood in the last picture, as
/// [`TestScreen::figure`](crate::TestScreen::figure) reads it.
///
/// ```
/// fn stands_firm(look: &thrum::FigureLook) -> bool {
///     look.planted().all(|foot| foot.slide < 0.01 && foot.gap.abs() < 0.02)
/// }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct FigureLook {
    /// The clip its legs play, as the model's file names it.
    ///
    /// ```
    /// fn runs(look: &thrum::FigureLook) -> bool { look.clip == "Run" }
    /// ```
    pub clip: String,
    /// How fast the body goes over the ground, in metres a second. On a lift or a deck, that is over
    /// the deck.
    ///
    /// ```
    /// fn stopped(look: &thrum::FigureLook) -> bool { look.speed < 0.05 }
    /// ```
    pub speed: f32,
    /// The way the picture has it facing, as a direction over the ground. It turns towards the
    /// way the rules face it as fast as a body could.
    ///
    /// ```
    /// fn faces_north(look: &thrum::FigureLook) -> bool { look.facing[2] < -0.9 }
    /// ```
    pub facing: [f32; 3],
    /// Whether it is off the ground.
    ///
    /// ```
    /// fn jumped(look: &thrum::FigureLook) -> bool { look.in_air }
    /// ```
    pub in_air: bool,
    /// Every foot, planted or not.
    ///
    /// ```
    /// fn on_two_legs(look: &thrum::FigureLook) -> bool { look.feet.len() == 2 }
    /// ```
    pub feet: Vec<FootLook>,
}

impl FigureLook {
    /// The feet that are down.
    ///
    /// ```
    /// fn carried_by(look: &thrum::FigureLook) -> usize { look.planted().count() }
    /// ```
    pub fn planted(&self) -> impl Iterator<Item = &FootLook> {
        self.feet.iter().filter(|foot| foot.planted)
    }
}

/// One foot of a [`FigureLook`].
///
/// ```
/// fn skates(foot: &thrum::FootLook) -> bool { foot.planted && foot.slide > 0.01 }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootLook {
    /// Whether it is down and carries the body.
    ///
    /// ```
    /// fn swings(foot: &thrum::FootLook) -> bool { !foot.planted }
    /// ```
    pub planted: bool,
    /// Where the picture has the ankle, in the world. It rises over a planted ball.
    ///
    /// ```
    /// fn height(foot: &thrum::FootLook) -> f32 { foot.place[1] }
    /// ```
    pub place: [f32; 3],
    /// How far the part of a planted foot that is down, its heel or its ball, has moved over the
    /// ground since it came down, in metres. On a deck it is over the deck.
    ///
    /// ```
    /// fn skates(foot: &thrum::FootLook) -> bool { foot.slide > 0.01 }
    /// ```
    pub slide: f32,
    /// How far a planted foot is over the ground, in metres, at its heel or its ball, whichever is
    /// lower. Under zero, it is in it.
    ///
    /// ```
    /// fn sinks(foot: &thrum::FootLook) -> bool { foot.gap < -0.02 }
    /// ```
    pub gap: f32,
}
