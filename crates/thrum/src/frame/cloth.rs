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
/// fn hangs_well(look: &thrum::ClothLook) -> bool { look.inside < 0.01 && look.stretch < 0.05 }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct ClothLook {
    /// How many points move it.
    ///
    /// ```
    /// fn swings(look: &thrum::ClothLook) -> bool { look.points > 0 }
    /// ```
    pub points: usize,
    /// How much longer its most stretched thread is than in the file, as a share of its length.
    ///
    /// ```
    /// fn looks_like_rubber(look: &thrum::ClothLook) -> bool { look.stretch > 0.1 }
    /// ```
    pub stretch: f32,
    /// How far its deepest vertex is inside a limb, in metres. One that the file has in the limb
    /// already counts from there.
    ///
    /// ```
    /// fn shows_a_leg(look: &thrum::ClothLook) -> bool { look.inside > 0.02 }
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
