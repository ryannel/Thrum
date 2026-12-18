//! Geometric-optics estimate for a coarse sample before erosion.
//! The CPU reference integrates through the continuous supports. The
//! GPU deposits and filters the same material on the lighting lattice.
use thrum_cloud_model::{Error, FrontFrame};

// At the dense end of the filtered cloud use 0.20 g/m³ and a 10 µm
// radius. Geometric-optics extinction 3 L / (2 rho r_eff), per metre.
const WATER_SIGMA: f64 = 3.0 * thrum_cloud_model::Front::CLOUD_WATER / (2.0 * 1000.0 * 10.0e-6);
// One period of the 20-cell octave that resolves the anvil strands.
pub(super) const ICE_PERIOD: f32 = 3900.0;
const ICE_SIGMA: f64 = 0.00405;
const LIQUID_EDGE: f64 = 0.112;
const LIQUID_CORE: f64 = 0.58;
const ICE_TAIL: f64 = 0.12;
const ICE_WEIGHT: f64 = 0.68;
// Concentration peaks at one. Its 4 f (1 - f) vertical envelope has
// mean 2/3. The optical depth is specified for the entire column.
const UPPER_NORMALIZATION: f64 = 1.5;

/// Coarse frontal extinction per metre at a world-space point. Includes
/// convective and outflow ice, the high veil and airborne rain. A reference
/// for light transport, with no visibility or water delivery authority.
///
/// # Errors
/// Returns the point query's error for a non-finite coordinate.
pub fn front_extinction(frame: &FrontFrame, point: [f64; 3]) -> Result<f64, Error> {
    let ([water, ice, rain], crystals) = frame.constituents(point)?;
    let t = ((water - LIQUID_EDGE) / (LIQUID_CORE - LIQUID_EDGE)).clamp(0., 1.);
    let frozen = frame.frozen_fraction(point[1])?;
    let cloud = (WATER_SIGMA + (ICE_SIGMA - WATER_SIGMA) * frozen) * t * t * (3. - 2. * t);
    let anvil = ICE_SIGMA * ice * (ICE_TAIL + (1. - ICE_TAIL) * ice);
    let drops = f64::from(super::shower::EXTINCTION) * rain * (1. - water.max(ice * ICE_WEIGHT));
    let high = frame.cirrus().map_or(0., |layer| {
        UPPER_NORMALIZATION * crystals * layer.optical_depth() / layer.depth()
    });
    Ok(cloud.max(anvil) + drops + high)
}

pub(super) fn shader() -> String {
    format!(
        "const WATER_SIGMA:f32={WATER_SIGMA};
const ICE_SIGMA:f32={ICE_SIGMA};
const ICE_PERIOD:f32={ICE_PERIOD};
const LIQUID_EDGE:f32={LIQUID_EDGE};
const LIQUID_CORE:f32={LIQUID_CORE};
const ICE_TAIL:f32={ICE_TAIL};
const ICE_WEIGHT:f32={ICE_WEIGHT};
const UPPER_NORMALIZATION:f32={UPPER_NORMALIZATION};
const PLANET_BEND:f32={};
const RAIN_SIGMA:f32={};
",
        0.5 / thrum_render::atmosphere::PLANET_RADIUS_METRES,
        super::shower::EXTINCTION
    )
}
