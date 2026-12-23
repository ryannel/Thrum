//! The light one frame of the scene is drawn under, checked and packed for the shaders.

use glam::Vec3;

use crate::atmosphere::AtmosphereFrame;
use crate::error::RenderError;
use crate::light::DirectionalLight;
use crate::render_config::PRE_EXPOSURE;

/// Bounded in-memory directional illumination, in linear working RGB. Direction
/// points from the receiver toward the source; irradiance is for a perpendicular
/// receiver, before cosine. No physical-world light registry is created here.
#[derive(Clone, Copy, Debug)]
pub struct SyntheticLight {
    /// Nonzero finite direction; normalized once during preparation.
    pub direction_to_light: [f32; 3],
    /// Finite nonnegative RGB illuminance, each at most 10,000 diagnostic units.
    pub irradiance: [f32; 3],
}
impl Default for SyntheticLight {
    fn default() -> Self {
        Self {
            direction_to_light: [0.4, -0.6, -1.0],
            irradiance: [4.0; 3],
        }
    }
}
impl SyntheticLight {
    pub(super) fn pack(self) -> Result<DirectionalLight, RenderError> {
        if !self
            .irradiance
            .iter()
            .all(|v| v.is_finite() && (0.0..=10_000.0).contains(v))
        {
            return Err(RenderError::InvalidLighting);
        }
        pack_directional(
            self.direction_to_light.map(f64::from),
            self.irradiance,
            [0.0; 3],
        )
    }
}

/// Photometric constant-light quantities from a checked cooked product.
/// The fields retain source units until one finite GPU preparation.
#[derive(Clone, Copy, Debug)]
pub struct PhotometricEnvironment {
    /// Geometric receiver-to-Sun world direction.
    pub toward_sun: [f64; 3],
    /// Perpendicular Sun illuminance in lux.
    pub sun_lux: f64,
    /// Nonnegative linear Rec.709 colour with photometric luminance one.
    pub sun_colour: [f64; 3],
    /// Isotropic hemispherical incident irradiance in lux.
    pub ambient_lux: [f64; 3],
    /// Independent terminal background radiance in cd/m².
    pub background_radiance: [f64; 3],
}

/// One frame's directional and background lighting in a declared unit system.
#[derive(Clone, Copy, Debug)]
pub enum FrameLighting {
    /// Finite diagnostic illumination for the synthetic game scene.
    Diagnostic(SyntheticLight),
    /// Photometric environment converted at the presentation boundary.
    Photometric(PhotometricEnvironment),
    /// Checked physical Earth atmosphere and its single directional Sun.
    Atmosphere(AtmosphereFrame),
}

pub(super) fn pack_frame_lighting(
    lighting: FrameLighting,
) -> Result<(DirectionalLight, wgpu::Color, usize), RenderError> {
    match lighting {
        FrameLighting::Diagnostic(light) => Ok((
            light.pack()?,
            wgpu::Color {
                r: 0.02 * f64::from(PRE_EXPOSURE),
                g: 0.03 * f64::from(PRE_EXPOSURE),
                b: 0.04 * f64::from(PRE_EXPOSURE),
                a: 1.0,
            },
            0,
        )),
        FrameLighting::Photometric(environment) => environment.pack(),
        FrameLighting::Atmosphere(frame) => {
            let (direction, illuminance) = frame.directional();
            // This packs light without clamping it. Disk pixels are clamped
            // later in the sky shader, with the submitted GPU exposure.
            Ok((
                pack_directional(direction.map(f64::from), illuminance, [0.0; 3])?,
                wgpu::Color::BLACK,
                0,
            ))
        }
    }
}

impl PhotometricEnvironment {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "validated and presentation-clamped f64 authored quantities round once to the f32 GPU ABI"
    )]
    pub(super) fn pack(self) -> Result<(DirectionalLight, wgpu::Color, usize), RenderError> {
        const MAX_PRESENTATION_LIGHT: f64 = 10_000_000.0;
        // Retain F3's exact accepted predicate at this boundary.
        let [r, g, b] = crate::shader_constants::REC709_LUMA;
        let luminance = r * self.sun_colour[0] + g * self.sun_colour[1] + b * self.sun_colour[2];
        if !self.sun_lux.is_finite()
            || self.sun_lux < 0.0
            || !self.sun_colour.iter().all(|x| x.is_finite() && *x >= 0.0)
            || (luminance - 1.0).abs() > 1e-9
            || !self.ambient_lux.iter().all(|x| x.is_finite() && *x >= 0.0)
            || !self
                .background_radiance
                .iter()
                .all(|x| x.is_finite() && *x >= 0.0)
        {
            return Err(RenderError::InvalidLighting);
        }
        let mut clamps = 0;
        let mut limit = |value: f64| {
            if value > MAX_PRESENTATION_LIGHT {
                clamps += 1;
                MAX_PRESENTATION_LIGHT as f32
            } else {
                value as f32
            }
        };
        let sun = self.sun_colour.map(|channel| limit(self.sun_lux * channel));
        let ambient = self.ambient_lux.map(&mut limit);
        let background = self.background_radiance.map(limit);
        let bytes = pack_directional(self.toward_sun, sun, ambient)?;
        Ok((
            bytes,
            wgpu::Color {
                r: f64::from(background[0]) * f64::from(PRE_EXPOSURE),
                g: f64::from(background[1]) * f64::from(PRE_EXPOSURE),
                b: f64::from(background[2]) * f64::from(PRE_EXPOSURE),
                a: 1.0,
            },
            clamps,
        ))
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "validated finite direction rounds once to the f32 shader ABI"
)]
fn pack_directional(
    toward_source: [f64; 3],
    irradiance: [f32; 3],
    ambient: [f32; 3],
) -> Result<DirectionalLight, RenderError> {
    let length = toward_source.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !length.is_finite() || length == 0.0 {
        return Err(RenderError::InvalidLighting);
    }
    let direction = toward_source.map(|value| value / length);
    // Orthographic receiver-to-camera direction is fixed at -Z, so this
    // precomputed half-vector is used only by the orthographic diagnostic.
    // f64 preparation avoids f32 squared-length underflow near opposition.
    let half = [direction[0], direction[1], direction[2] - 1.0];
    let half_length = half.iter().map(|v| v * v).sum::<f64>().sqrt();
    let half = if half_length > 0.0 {
        half.map(|v| v / half_length)
    } else {
        [0.0, 0.0, -1.0]
    };
    let angular_fresnel = (1.0 + half[2]).clamp(0.0, 1.0).powi(5) as f32;
    Ok(DirectionalLight {
        direction_to_light: Vec3::from_array(direction.map(|value| value as f32))
            .extend(0.0)
            .to_array(),
        irradiance: Vec3::from_array(irradiance).extend(0.0).to_array(),
        half_vector_fresnel: Vec3::from_array(half.map(|value| value as f32))
            .extend(angular_fresnel)
            .to_array(),
        ambient_irradiance: Vec3::from_array(ambient).extend(0.0).to_array(),
    })
}
