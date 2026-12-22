//! Liquid input to a receiver, before shelter. The front is sampled on the
//! world tick, independently of camera, visual detail and cloud erosion.
use super::{Condensate, Front, FrontFrame};

/// Point sample of incident liquid water. The source holds its value over
/// [tick, tick + 1). The receiver integrates its own true area and duration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Precipitation {
    /// kg per horizontal square metre per world second.
    pub flux: f64,
    /// World metres per second, y up. Falling drops have negative y velocity.
    pub velocity: [f64; 3],
}

impl Precipitation {
    /// Incident kg per true square metre per world second on a unit outward normal.
    pub fn incident(self, normal: [f64; 3]) -> f64 {
        let [u, down, v] = self.velocity;
        self.flux * (normal[1] + (normal[0] * u + normal[2] * v) / down).max(0.0)
    }
}

/// C09 availability for a point. Only a valid zero flux describes dry weather.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PrecipitationSample {
    /// Committed source at the requested tick.
    Valid(Precipitation),
    /// The point is outside the source domain.
    Outside,
    /// No source was delivered.
    Unavailable,
    /// The source belongs to a different world tick.
    Stale,
    /// The requested source or velocity cannot supply liquid rain.
    Unsupported,
}

impl FrontFrame {
    /// Point rate in the coarse committed field at a world position in metres.
    /// The convective front supports all finite points. Outside a shaft the
    /// valid flux is zero. The terminal speed runs on the world clock even
    /// when a game accelerates cloud evolution.
    pub fn precipitation(
        &self,
        world: [f64; 3],
        state: &crate::State,
        tick: u64,
    ) -> PrecipitationSample {
        if tick != state.tick()
            || self.weather_time.to_bits() != state.time().to_bits()
            || self.wind.map(f64::to_bits) != state.parameters().wind.map(f64::to_bits)
        {
            return PrecipitationSample::Stale;
        }
        let Ok([_, _, rain]) = self.concentrations(world) else {
            return PrecipitationSample::Outside;
        };
        let fall = Front::RAIN_FALL_SPEED;
        let [mut x, mut z] = self.wind;
        if rain > 0.0 {
            // The strongest parcel is the one selected by constituents().
            // Descent is relative to the advancing boundary. Undo the
            // boundary's travel before rotating the shear into world axes.
            let [nx, nz] = self.normal;
            let [px, y, pz] = std::array::from_fn(|i| world[i] - self.origin[i]);
            let p = [nz * px - nx * pz, y, nx * px + nz * pz];
            let mut weight = 0.0;
            let mut shear = [0.0; 2];
            for shaft in &self.parcels {
                if shaft.phase != Condensate::Rain || shaft.descent[1] >= 0.0 {
                    continue;
                }
                let density = shaft.at(p);
                if density > weight {
                    let [dx, dy, dz] = shaft.descent;
                    let inverse_time = -fall / dy;
                    shear = [dx * inverse_time, dz * inverse_time + self.advance];
                    weight = density;
                }
            }
            x += nz * shear[0] + nx * shear[1];
            z += -nx * shear[0] + nz * shear[1];
        }
        PrecipitationSample::Valid(Precipitation {
            flux: rain * Front::RAIN_WATER * fall,
            velocity: [x, -fall, z],
        })
    }
}
