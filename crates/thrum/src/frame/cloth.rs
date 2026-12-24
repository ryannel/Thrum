//! The parts of a model that swing as cloth, and how one hung in a picture.
//!
//! No rule sees cloth. Where it is belongs to the screen that draws it, in `game/figures/cloths.rs`,
//! and is never saved or sent.

/// A mesh of a [`Model`](crate::Model) that swings, by its name in the file. The game's asset
/// catalog writes one for each mesh called Cloak or Cape of a model that walks.
///
/// ```
/// const CLOAK: thrum::ClothPart = thrum::ClothPart::new("person", "Cloak");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClothPart {
    pub(crate) model: u128,
    pub(crate) name: &'static str,
}

impl ClothPart {
    /// Name a cloth of a model in the asset catalog. The catalog writes this.
    ///
    /// ```
    /// const CAPE: thrum::ClothPart = thrum::ClothPart::new("queen", "Cape");
    /// ```
    pub const fn new(model: &'static str, name: &'static str) -> Self {
        Self {
            model: crate::data::schema_id(model, &[]),
            name,
        }
    }
}

/// How a [`ClothPart`] hung at the tick of the last picture, as
/// [`TestScreen::cloth`](crate::TestScreen::cloth) reads it.
///
/// ```
/// fn hangs_well(look: &thrum::ClothLook) -> bool { look.inside < 0.03 && look.stretch < 0.3 }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct ClothLook {
    /// How many points move it.
    ///
    /// ```
    /// fn swings(look: &thrum::ClothLook) -> bool { look.points > 0 }
    /// ```
    pub points: usize,
    /// How much longer its threads are than in the file, as a share of their length: nineteen in
    /// twenty are stretched by no more than this. A single one over a shoulder that lifts goes
    /// further, where nobody sees it. The 3D template's cloak has 0.08 in a run, and 0.22 at most.
    ///
    /// ```
    /// fn looks_like_rubber(look: &thrum::ClothLook) -> bool { look.stretch > 0.3 }
    /// ```
    pub stretch: f32,
    /// How far its deepest vertex is inside a limb, in metres. One that the file has in the limb
    /// already counts from there, and the edge it is held by, which the bones carry, does not count.
    /// A limb is a little thicker than most of its skin, so at up to 2 cm next to none of the body
    /// shows.
    ///
    /// ```
    /// fn shows_a_leg(look: &thrum::ClothLook) -> bool { look.inside > 0.03 }
    /// ```
    pub inside: f32,
    /// The limb that vertex is in, by its joint's name, or nothing.
    ///
    /// ```
    /// fn cuts_an_arm(look: &thrum::ClothLook) -> bool { look.limb.starts_with("upperarm") }
    /// ```
    pub limb: String,
    /// Where its lowest vertex is, in the scene.
    ///
    /// ```
    /// fn drags_on_the_floor(look: &thrum::ClothLook) -> bool { look.lowest[1] < 0.02 }
    /// ```
    pub lowest: [f32; 3],
}
