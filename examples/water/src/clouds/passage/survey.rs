//! Reconstruct the camera, landmarks and illumination of a passage
//! for instrumented comparisons without preparing the renderer.
use super::{Camera, Error, Passage, Sky, pass};
use crate::floating::Landscape;

/// Fixed landmarks and the camera path on the same terrain.
pub struct Survey {
    passage: Passage,
    eye: Box<dyn Fn(f64) -> [f32; 3]>,
    /// Near landmark, shoulder and far landmark, in local world metres.
    pub landmarks: [[f32; 3]; 3],
}

impl Passage {
    pub(crate) fn elapsed(self, tick: u64, alpha: f32) -> f64 {
        if self.walking() {
            ((tick as f64 + f64::from(alpha) - 1.0) / 60.0).clamp(0., 20.)
        } else {
            0.
        }
    }

    /// Prepare a CPU survey of the positions used in the submitted frames.
    ///
    /// # Errors
    /// Returns terrain preparation failures.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a bounded twenty-second pass crossing"
    )]
    pub fn survey(self) -> Result<Survey, Box<dyn Error>> {
        if let Some(site) = self.site() {
            return Ok(Survey {
                passage: self,
                eye: Box::new(crate::shore::weather_eye(site, self)?),
                landmarks: Landscape::weather_landmarks(site),
            });
        }
        let [x, z] = pass::SUMMIT;
        let landmarks = [
            [x, z],
            [x, z + pass::HALF_WIDTH],
            [x + 6.5 * pass::HALF_WIDTH, z],
        ]
        .map(|[u, v]| [u, pass::elevation(u, v), v]);
        Ok(Survey {
            passage: self,
            eye: Box::new(|elapsed| pass::eye(elapsed as f32)),
            landmarks,
        })
    }
}

impl Survey {
    /// Hold the surveyed camera and Sun at the first instant. Install the
    /// production weather column over an empty site for receiver measurements.
    ///
    /// # Errors
    /// Returns weather or renderer preparation failures.
    pub fn column(&self) -> Result<super::Scene, Box<dyn Error>> {
        use thrum_app::sky::{Controls, SkyGame};

        if self.passage.crossing() {
            return Err("the crossing needs the shore and launch, use Passage::build".into());
        }
        let sky = self.sky(0, 0.);
        // The fixed clock publishes tick zero before the first frame.
        let game = SkyGame::new(Controls::new(), sky.camera, move |_, s| *s = sky)
            .with_ground(None)
            .with_temporal_sampling(true)
            .with_tick_duration(std::time::Duration::from_nanos(16_666_667))?;
        self.passage
            .install(game, crate::SharedReport::default(), true)
    }

    /// Camera and Sun at the presentation endpoint and interpolation fraction.
    #[must_use]
    pub fn sky(&self, tick: u64, alpha: f32) -> Sky {
        let elapsed = self.passage.elapsed(tick, alpha);
        let eye = (self.eye)(elapsed);
        let mut sky = Sky {
            temporal_inputs: true,
            exposure_compensation_ev: 0.0,
            camera_epoch: 0,
            camera: Camera::look_at(eye, [eye[0], eye[1], eye[2] - 1.], 60.),
            sun_elevation_degrees: 0.,
            sun_azimuth_degrees: 0.,
            exposure_zones: false,
        };
        self.passage.view(eye, elapsed, tick, &mut sky);
        sky
    }
}
