//! What surrounds a 3D scene: the Sun and the air, and the ground.
use crate::{Color, Layer};

use super::model::Material;

/// The Sun and the air of a 3D scene, on this player's screen.
///
/// The Sun lights the scene and colours the air by where it stands: a low Sun is warm and its
/// shadows are long, and below the horizon the scene falls to night. A frame function can move it
/// through `Screen<Sky>`, for example from a time of day the rules keep.
///
/// ```
/// use thrum::prelude::*;
/// fn orchard(scene: &mut Scene) { scene.sky(Sky::clear().sun(22.0, 235.0)); }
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
}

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
        }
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
        const LUX: [(f32, f32); 9] = [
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

/// The ground of a 3D scene.
///
/// ```
/// use thrum::prelude::*;
/// fn meadow(scene: &mut Scene) {
///     scene.ground(Ground::flat().material(Color::hex(0x6f8f4a)));
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub(crate) material: Material,
    pub(crate) layer: Option<Layer>,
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
            material: Material::matte(Color::GREY),
            layer: None,
        }
    }

    /// Make the ground of a material, or of a colour for a matte one.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _ice = Ground::flat().material(Material::matte(Color::hex(0xcfe3ee)).roughness(0.2));
    /// ```
    #[must_use]
    pub fn material(mut self, material: impl Into<Material>) -> Self {
        self.material = material.into();
        self
    }

    /// Make the ground solid on this layer. Without a layer it is only drawn.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const LAND: Layer = Layer::new("land");
    /// let _solid = Ground::flat().on(LAND);
    /// ```
    #[must_use]
    pub const fn on(mut self, layer: Layer) -> Self {
        self.layer = Some(layer);
        self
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
}
