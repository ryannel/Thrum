//! Reconstruct the camera, landmarks and illumination of a passage
//! for instrumented comparisons without preparing the renderer.
use super::{Camera, Error, Passage, Sky, pass};
use crate::floating::Landscape;

/// Fixed landmarks and the camera path on the same terrain.
pub struct Survey {
    passage: Passage,
    local: Option<super::mist::Local>,
    launch: Option<crate::shore::Ride>,
    eye: Box<dyn Fn(f64, f32) -> [f32; 3]>,
    /// Near landmark, shoulder and far landmark, in local world metres.
    pub landmarks: [[f32; 3]; 3],
}

impl Passage {
    /// Keep the surveyed coastline, moving sky, terrain and trees for
    /// silhouette tests. Omit the water draw below the horizon.
    ///
    /// # Errors
    /// Returns an error outside the coastal reference or if preparation fails.
    pub fn skyline(self) -> Result<super::Scene, Box<dyn Error>> {
        if !self.coastal_reference() {
            return Err("skyline measurements need the coastal reference".into());
        }
        self.outdoor_scene(super::Atmosphere::Live, crate::shore::valley::Surface::Off)
    }

    pub(crate) fn elapsed(self, tick: u64, alpha: f32) -> f64 {
        if self.walking() || self.paired_launches() {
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
            let local = self
                .local_mist()
                .then(|| super::mist::Local::new(self))
                .transpose()?;
            let mut launch = if self.following() && local.is_none() {
                crate::shore::weather_walk(site, self)?.take_launch()
            } else {
                None
            };
            if let Some(ride) = &mut launch {
                ride.step(0, 0.);
            }
            return Ok(Survey {
                passage: self,
                eye: if let Some(ride) = &launch {
                    let camera = ride.boat.lookout(self.quartering());
                    Box::new(move |_, alpha| camera(alpha))
                } else if self.following() {
                    let camera = local
                        .as_ref()
                        .and_then(super::mist::Local::lookout)
                        .ok_or("missing launch for observer")?;
                    Box::new(move |_, alpha| camera(alpha))
                } else {
                    let eye = crate::shore::weather_eye(site, self)?;
                    Box::new(move |elapsed, _| eye(elapsed))
                },
                local,
                launch,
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
            local: None,
            launch: None,
            eye: Box::new(|elapsed, _| pass::eye(elapsed as f32)),
            landmarks,
        })
    }
}

impl Survey {
    /// Commit the world between two survey readings, including ground
    /// cooling, contact and the air motion of a passing body.
    /// # Errors
    /// Returns an invalid clock, weather or air sweep.
    pub fn step(
        &mut self,
        state: &mut thrum_cloud_model::State,
        tick: u64,
        dt: f64,
    ) -> Result<(), thrum_cloud_model::Error> {
        if state.tick().checked_add(1) != Some(tick) {
            return Err(thrum_cloud_model::Error::Tick);
        }
        if !dt.is_finite() || dt <= 0. {
            return Err(thrum_cloud_model::Error::Invalid);
        }
        if let Some(ride) = &mut self.launch {
            ride.step(tick, dt);
        }
        if let Some(layer) = &mut self.local {
            layer.step(self.passage, state, tick, dt)
        } else {
            state.step(tick, dt)
        }
    }

    /// Last thermal input to the local station, independent of the camera.
    #[must_use]
    pub fn ground_radiation(&self) -> Option<thrum_cloud_model::GroundRadiation> {
        self.local.as_ref()?.radiation()
    }

    /// The local bank and its matching seeded density field, if any.
    #[must_use]
    pub fn mist(&self) -> Option<(&thrum_clouds::GroundConfig, &thrum_cloud_model::Field)> {
        self.local
            .as_ref()
            .map(|layer| (&layer.config, &layer.field))
    }

    /// Hold the surveyed camera and Sun at the first instant. Install the
    /// production weather column over an empty site for receiver measurements.
    ///
    /// # Errors
    /// Returns weather or renderer preparation failures.
    pub fn column(&self) -> Result<super::Scene, Box<dyn Error>> {
        use thrum_app::sky::{Controls, Look, SkyGame};

        if self.passage.local_mist() {
            return Err("local mist needs the shore, use Passage::build".into());
        }
        let sky = self.sky(0, 0.);
        // The fixed clock publishes tick zero before the first frame.
        let game = SkyGame::new(Controls::new(), sky.camera, move |_, s| *s = sky)
            .with_look(Look::reference())
            .with_ground(None)
            .with_temporal_sampling(true)
            .with_tick_duration(std::time::Duration::from_nanos(16_666_667))?;
        self.passage.install(
            game,
            crate::SharedReport::default(),
            super::Atmosphere::Live,
            None,
        )
    }

    /// Camera and Sun at the presentation endpoint and interpolation fraction.
    /// A launch observer follows the most recent pair of poses. Step
    /// the survey through this endpoint before sampling a moving hull.
    #[must_use]
    pub fn sky(&self, tick: u64, alpha: f32) -> Sky {
        let elapsed = self.passage.elapsed(tick, alpha);
        let eye = (self.eye)(elapsed, alpha);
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
