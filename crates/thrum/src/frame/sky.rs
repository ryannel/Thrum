//! What surrounds a 3D scene: the Sun and the air, and the ground.
use crate::{Color, SolidLayer, Terrain};

use super::model::Material;

/// The light and the air of a 3D scene, on this player's screen.
///
/// The Sun lights the scene and colours the air by where it stands: a low Sun is warm and its
/// shadows are long. Below the horizon the light falls through dusk to a night of stars, lit by a
/// full Moon that stands opposite the Sun. A frame function can change it through `Screen<Sky>`, for
/// example from a time of day the rules keep.
///
/// Pictures are exposed as an eye adapts, so dusk still reads as dusk, and a lit room and the street
/// outside it both read well.
///
/// ```
/// use thrum::prelude::*;
/// fn orchard(scene: &mut Scene) { scene.sky(Sky::clear().sun(22.0, 235.0).haze(0.4)); }
/// fn evening(mut sky: Screen<Sky>, frame: Frame) { sky.sun_height = 20.0 - frame.in_scene(); }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    /// The height of the Sun above the horizon in degrees, negative at night.
    ///
    /// ```
    /// fn dusk(mut sky: thrum::Screen<thrum::Sky>) { sky.sun_height = -4.0; }
    /// ```
    pub sun_height: f32,
    /// The bearing of the Sun in degrees, clockwise seen from above from the way a camera with no
    /// turn faces: 0 is along −z and 90 along +x.
    ///
    /// ```
    /// fn west(mut sky: thrum::Screen<thrum::Sky>) { sky.sun_bearing = 270.0; }
    /// ```
    pub sun_bearing: f32,
    /// How hazy the air is, from 0 to 1. At 0 hills stand clear 100 km away, at 0.15 it is a fair
    /// day, and at 1 they are all but lost within 5 km and the Sun is a pale disc.
    ///
    /// ```
    /// fn thicken(mut sky: thrum::Screen<thrum::Sky>) { sky.haze = 0.8; }
    /// ```
    pub haze: f32,
    /// How bright the Moon is at night, from 0 for none to 1 for a full one. It is all that lights
    /// the ground at night, beside the scene's lamps.
    ///
    /// ```
    /// fn new_moon(mut sky: thrum::Screen<thrum::Sky>) { sky.moon = 0.0; }
    /// ```
    pub moon: f32,
    /// The colour of the land out to the horizon, which lights the scene from below. `None` takes
    /// the colour of the scene's [`Ground`], or dry earth without one.
    ///
    /// ```
    /// fn snow(mut sky: thrum::Screen<thrum::Sky>) { sky.land = Some(thrum::Color::WHITE); }
    /// ```
    pub land: Option<Color>,
    /// What is below the horizon: the land, or nothing but air or cloud for a place that hangs in the
    /// sky.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn rises(mut sky: Screen<Sky>, frame: Frame) { sky.below = Below::Clouds(-40.0 + frame.in_scene()); }
    /// ```
    pub below: Below,
}

/// What a [`Sky`] has below the horizon.
///
/// ```
/// use thrum::prelude::*;
/// let floating = Sky::clear().over_clouds(-40.0);
/// assert_eq!(floating.below, Below::Clouds(-40.0));
/// assert_eq!(Sky::clear().open().below, Below::Air);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Below {
    /// Land of the sky's `land` colour, out to the horizon.
    ///
    /// ```
    /// assert_eq!(thrum::Sky::clear().below, thrum::Below::Land);
    /// ```
    #[default]
    Land,
    /// Air alone: the sky goes on below and pales with depth.
    ///
    /// ```
    /// assert_eq!(thrum::Sky::clear().open().below, thrum::Below::Air);
    /// ```
    Air,
    /// A sea of cloud whose highest billows stand at this height, in metres. What goes under them is
    /// lost in it.
    ///
    /// ```
    /// fn dive(mut sky: thrum::Screen<thrum::Sky>) { sky.below = thrum::Below::Clouds(12.0); }
    /// ```
    Clouds(f32),
}

/// The Sun's height at which the night begins: the Moon takes over from the last of the dusk.
const NIGHTFALL: f32 = -10.0;

impl Sky {
    /// A clear day with the Sun over the viewer's right shoulder.
    ///
    /// ```
    /// assert_eq!(thrum::Sky::clear(), thrum::Sky::default());
    /// ```
    pub const fn clear() -> Self {
        Self {
            sun_height: 35.0,
            sun_bearing: 140.0,
            haze: 0.15,
            moon: 1.0,
            land: None,
            below: Below::Land,
        }
    }

    /// The end of a day: the Sun has just set to the left of the way a camera with no turn faces,
    /// and lamps begin to tell.
    ///
    /// ```
    /// fn street(scene: &mut thrum::Scene) { scene.sky(thrum::Sky::dusk()); }
    /// ```
    pub const fn dusk() -> Self {
        Self::clear().sun(-6.0, 310.0).haze(0.3)
    }

    /// A clear night of stars under a full Moon, high over the viewer's right shoulder. With no
    /// Moon only the stars show: what no lamp lights is black.
    ///
    /// ```
    /// use thrum::Sky;
    /// fn camp(scene: &mut thrum::Scene) { scene.sky(Sky::night()); }
    /// fn moonless(scene: &mut thrum::Scene) { scene.sky(Sky { moon: 0.0, ..Sky::night() }); }
    /// ```
    pub const fn night() -> Self {
        Self::clear().sun(-40.0, 320.0)
    }

    /// Put the Sun at a height above the horizon and a bearing, in degrees.
    ///
    /// ```
    /// let _late_afternoon = thrum::Sky::clear().sun(22.0, 235.0);
    /// ```
    #[must_use]
    pub const fn sun(mut self, height: f32, bearing: f32) -> Self {
        self.sun_height = height;
        self.sun_bearing = bearing;
        self
    }

    /// Fill the air with haze, from clear at 0 to thick at 1.
    ///
    /// ```
    /// let _misty_morning = thrum::Sky::clear().sun(8.0, 90.0).haze(0.7);
    /// ```
    #[must_use]
    pub const fn haze(mut self, amount: f32) -> Self {
        self.haze = amount;
        self
    }

    /// Give the land out to the horizon a colour.
    ///
    /// ```
    /// use thrum::{Color, Sky};
    /// let _desert = Sky::clear().land(Color::hex(0xc9a26b));
    /// ```
    #[must_use]
    pub const fn land(mut self, color: Color) -> Self {
        self.land = Some(color);
        self
    }

    /// Let the sky go on below the horizon, with no land in it, for a place that hangs in the air. It
    /// pales toward the depth, and lights the scene from below as it looks.
    ///
    /// ```
    /// fn islands(scene: &mut thrum::Scene) { scene.sky(thrum::Sky::clear().open()); }
    /// ```
    #[must_use]
    pub const fn open(mut self) -> Self {
        self.below = Below::Air;
        self
    }

    /// Hang the scene over a sea of cloud whose highest billows stand at this height in metres. What
    /// falls into it is lost to sight, and what stands over it lays its shadow on it.
    ///
    /// ```
    /// fn summit(scene: &mut thrum::Scene) { scene.sky(thrum::Sky::dusk().over_clouds(-40.0)); }
    /// ```
    #[must_use]
    pub const fn over_clouds(mut self, height: f32) -> Self {
        self.below = Below::Clouds(height);
        self
    }

    /// Whether the Moon lights the scene rather than the Sun.
    pub(crate) fn is_night(self) -> bool {
        self.sun_height.is_finite() && self.toward_sun()[1] < NIGHTFALL.to_radians().sin()
    }

    /// How far a dark hill can be told from the sky behind it, in metres.
    pub(crate) fn visual_range(self) -> f32 {
        const CLEAR: f32 = 100_000.0;
        const THICK: f32 = 5_000.0;
        let haze = if self.haze.is_finite() {
            self.haze.clamp(0.0, 1.0)
        } else {
            0.0
        };
        CLEAR * (THICK / CLEAR).powf(haze)
    }

    /// The direction from the ground toward the Sun. An angle that is not finite reads as zero.
    pub(crate) fn toward_sun(self) -> [f32; 3] {
        let [height, bearing] = [self.sun_height, self.sun_bearing]
            .map(|angle| if angle.is_finite() { angle } else { 0.0 }.to_radians());
        let (up, level) = height.sin_cos();
        let (right, ahead) = bearing.sin_cos();
        [level * right, up, -level * ahead]
    }

    /// About how much light a clear sky with the Sun at this height lays on level ground, in lux.
    /// Between the table's rows it runs straight in the logarithm.
    pub(crate) fn daylight(self) -> f32 {
        // Clear-sky horizontal illuminance by the Sun's height in degrees.
        const LUX: [(f32, f32); 10] = [
            (NIGHTFALL, 0.5),
            (-6.0, 3.0),
            (-3.0, 60.0),
            (0.0, 600.0),
            (5.0, 6_000.0),
            (10.0, 14_000.0),
            (20.0, 34_000.0),
            (35.0, 64_000.0),
            (60.0, 100_000.0),
            (90.0, 120_000.0),
        ];
        let height = self.toward_sun()[1].clamp(-1.0, 1.0).asin().to_degrees();
        let after = LUX.partition_point(|(at, _)| *at < height);
        if after == 0 || after == LUX.len() {
            return LUX[after.min(LUX.len() - 1)].1;
        }
        let ((from, low), (to, high)) = (LUX[after - 1], LUX[after]);
        low * (high / low).powf((height - from) / (to - from))
    }
}

impl Default for Sky {
    fn default() -> Self {
        Self::clear()
    }
}

/// The ground of a 3D scene: level to the horizon, or a [`Terrain`].
///
/// ```
/// use thrum::prelude::*;
/// fn meadow(scene: &mut Scene) {
///     scene.ground(Ground::flat().material(Color::hex(0x6f8f4a)));
/// }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    pub(crate) shape: GroundShape,
    pub(crate) layer: Option<SolidLayer>,
    /// The line that gave it to the scene.
    pub(crate) made: crate::made::Made,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum GroundShape {
    Flat(Material),
    Land(Terrain),
}

impl Ground {
    /// Level ground at height zero, out to the horizon.
    ///
    /// ```
    /// let mut scene = thrum::Scene::<()>::default();
    /// scene.ground(thrum::Ground::flat());
    /// ```
    pub fn flat() -> Self {
        Self {
            shape: GroundShape::Flat(Self::plain()),
            layer: None,
            made: crate::made::Made::default(),
        }
    }

    /// What ground is made of until it is given a material.
    pub(crate) fn plain() -> Material {
        Material::matte(Color::GREY)
    }

    /// Make the ground of a material, or of a colour for a matte one.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _ice = Ground::flat().material(Material::matte(Color::hex(0xcfe3ee)).roughness(0.2));
    /// ```
    #[must_use]
    pub fn material(self, material: impl Into<Material>) -> Self {
        let material = material.into();
        Self {
            shape: match self.shape {
                GroundShape::Flat(_) => GroundShape::Flat(material),
                GroundShape::Land(land) => GroundShape::Land(land.material(material)),
            },
            layer: self.layer,
            made: self.made,
        }
    }

    /// Make the ground solid on this layer. Without a layer it is only drawn. The layer says how
    /// slippery it is, as `LAND.friction(0.02)`.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const LAND: Layer = Layer::new("land");
    /// let _solid = Ground::flat().on(LAND);
    /// ```
    #[must_use]
    pub fn on(mut self, layer: impl Into<SolidLayer>) -> Self {
        self.layer = Some(layer.into());
        self
    }

    /// The hills it is made of, or none for level ground.
    pub(crate) const fn land(&self) -> Option<&Terrain> {
        match &self.shape {
            GroundShape::Land(land) => Some(land),
            GroundShape::Flat(_) => None,
        }
    }

    /// Its colour from far off, which the air takes a little of.
    pub(crate) fn colour(&self) -> Color {
        match &self.shape {
            GroundShape::Flat(material) => material.color,
            GroundShape::Land(land) => land.colour(),
        }
    }

    /// What level ground is made of, or none for hills.
    pub(crate) const fn level(&self) -> Option<Material> {
        match self.shape {
            GroundShape::Flat(material) => Some(material),
            GroundShape::Land(_) => None,
        }
    }
}

impl From<Terrain> for Ground {
    fn from(land: Terrain) -> Self {
        Self {
            shape: GroundShape::Land(land),
            layer: None,
            made: crate::made::Made::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_stands_where_its_angles_say() {
        let near = |got: [f32; 3], want: [f32; 3]| {
            assert!(
                got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6),
                "{got:?}"
            );
        };
        near(Sky::clear().sun(0.0, 0.0).toward_sun(), [0.0, 0.0, -1.0]);
        near(Sky::clear().sun(0.0, 90.0).toward_sun(), [1.0, 0.0, 0.0]);
        near(Sky::clear().sun(90.0, 10.0).toward_sun(), [0.0, 1.0, 0.0]);
        near(
            Sky::clear().sun(f32::NAN, f32::INFINITY).toward_sun(),
            [0.0, 0.0, -1.0],
        );
    }

    #[test]
    fn daylight_grows_with_the_suns_height() {
        let lux = |height| Sky::clear().sun(height, 0.0).daylight();
        assert!((lux(20.0) - 34_000.0).abs() < 50.0);
        let rising: Vec<f32> = (-30..=90).map(|height| lux(height as f32)).collect();
        assert!(rising.windows(2).all(|pair| pair[0] <= pair[1] * 1.001));
        assert!(lux(-30.0) > 0.0);
    }

    #[test]
    fn haze_shortens_the_view_and_a_bad_number_leaves_the_air_clear() {
        let range = |haze| Sky::clear().haze(haze).visual_range();
        assert!((range(0.0) - 100_000.0).abs() < 1.0);
        assert!((range(1.0) - 5_000.0).abs() < 1.0);
        assert!((range(0.15) - 63_800.0).abs() < 100.0);
        assert!(range(7.0) >= 4_999.0 && (range(f32::NAN) - 100_000.0).abs() < 1.0);
    }

    #[test]
    fn night_begins_when_the_dusk_is_spent() {
        assert!(!Sky::clear().is_night() && !Sky::dusk().is_night());
        assert!(Sky::night().is_night());
        // Turned past the zenith, the Sun is up again.
        assert!(!Sky::clear().sun(170.0, 0.0).is_night());
    }
}
