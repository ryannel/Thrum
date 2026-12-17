//! Reproducible weather passages along the same trail on the page and in the window.
//! Only the forcing, initial weather age and observer are authored. Event times
//! and the precipitation at the observer follow from the cloud model.

use super::{Scene, Selection, front_contribution};
use crate::shore::Site;
use std::{error::Error, str::FromStr, sync::Arc};
use thrum_app::sky::{Camera, ContentStatus, Sky};
use thrum_cloud_model::{ColdPool, Front, Parameters, Sounding, State};
use thrum_clouds::Shade;

/// The window takes the same value as the page's `passage` parameter.
pub const VARIABLE: &str = "THRUM_WEATHER_PASSAGE";

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Tower,
    Squall,
}

/// A named passage, optionally followed by dot-separated replay options.
/// For example `squall.at1300.walk` follows a pedestrian at normal speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Passage {
    event: Event,
    seed: u32,
    start: u32,
    rate: u8,
    control: bool,
    walk: bool,
    solar: bool,
}

impl FromStr for Passage {
    type Err = &'static str;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        let mut parts = name.split('.');
        let event = match parts.next() {
            Some("tower") => Event::Tower,
            Some("squall") => Event::Squall,
            _ => return Err("unknown weather passage"),
        };
        let (mut seed, mut start, mut rate) = (None, None, None);
        let (mut control, mut walk, mut solar) = (false, false, false);
        for part in parts {
            match part {
                "control" if !control => control = true,
                "walk" if !walk => walk = true,
                "solar" if !solar => solar = true,
                _ if part.starts_with("seed") && seed.is_none() => {
                    seed = Some(part[4..].parse().map_err(|_| "invalid seed")?);
                }
                _ if part.starts_with("at") && start.is_none() => {
                    start = Some(part[2..].parse().map_err(|_| "invalid start")?);
                }
                _ if part.starts_with("rate") && rate.is_none() => {
                    rate = Some(part[4..].parse().map_err(|_| "invalid rate")?);
                }
                _ => return Err("unknown or repeated weather passage option"),
            }
        }
        let take = Self {
            event,
            control,
            walk,
            solar,
            seed: seed.unwrap_or(33),
            start: start.unwrap_or(0),
            rate: rate.unwrap_or(if walk { 1 } else { 60 }),
        };
        if !(1..=60).contains(&take.rate) || (walk && take.rate != 1) {
            return Err("rate must be 1 through 60 and walking requires 1");
        }
        if take.start > take.duration() {
            return Err("start lies beyond this passage");
        }
        Ok(take)
    }
}

/// Physical inputs for the selected weather, in world space. An observer
/// may use a nearby local coordinate system on the same stretch of coast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Forcing {
    /// Seed for the parcel realisation.
    pub seed: u32,
    /// Initial sounding of the incoming air.
    pub air: Sounding,
    /// Leading edge at time zero in absolute metres.
    pub pool: ColdPool,
    /// Trigger time in weather seconds relative to the start.
    pub trigger: f64,
    /// Transport, coverage and clock ratio.
    pub parameters: Parameters,
    /// World X/Z metres of the trail's local origin.
    pub station: [f64; 2],
}

impl Passage {
    /// Duration of the full comparison, in weather seconds.
    #[must_use]
    pub const fn duration(self) -> u32 {
        match self.event {
            Event::Tower => 3000,
            Event::Squall => 1800,
        }
    }

    pub(crate) fn site(self) -> Site {
        match self.event {
            Event::Tower => Site::Lake,
            Event::Squall => Site::Sea,
        }
    }

    pub(crate) fn walking(self) -> bool {
        self.walk
    }

    /// Weather seconds at the beginning of the take.
    #[must_use]
    pub const fn start(self) -> u32 {
        self.start
    }

    /// Prescribed inputs before translating into the observer's coordinates.
    #[must_use]
    pub fn forcing(self) -> Forcing {
        let tower = self.event == Event::Tower;
        // The inflow opposes the gust at the lake. On the coast the
        // current moves inland (-X) and upper air blows alongshore.
        let (normal, wind, shear) = if tower {
            ([-0.8, 0.6], [8.8, -6.6], [-1.6, 9.8])
        } else {
            ([-1.0, 0.0], [0.0, 0.0], [4.0, 13.0])
        };
        Forcing {
            seed: self.seed,
            air: Sounding {
                temperature: 25.0,
                dew_point: 19.0,
                lapse_rate: 7.6,
                cap: if tower && self.control {
                    2100.0
                } else {
                    10200.0
                },
                shear,
            },
            pool: ColdPool {
                origin: [-21000.0 * normal[0], 0.0, -21000.0 * normal[1]],
                direction: normal,
                depth: 1200.0,
                deficit: 7.0,
            },
            station: if !tower && self.control {
                [0.0, 2250.0]
            } else {
                [0.0; 2]
            },
            trigger: if tower { 0.0 } else { -300.0 },
            parameters: Parameters {
                wind,
                coverage: 0.9,
                kind: 1.0,
                time_scale: f64::from(self.rate),
            },
        }
    }

    /// The same local weather source for headless queries and the renderer.
    ///
    /// # Errors
    /// Reports an invalid sounding or an unsupported epoch.
    pub fn weather(self) -> Result<(Front, State), thrum_cloud_model::Error> {
        let Forcing {
            seed,
            air,
            mut pool,
            trigger,
            parameters,
            station,
        } = self.forcing();
        pool.origin[0] -= station[0];
        pool.origin[2] -= station[1];
        let source = match self.event {
            Event::Tower => Front::isolated(seed, air, pool)?,
            Event::Squall => Front::new(seed, air, pool)?
                .with_mixed_layer(1950.0, 0.004)?
                .with_cirrus(1600.0, 0.38)?,
        }
        .with_local_trigger(trigger)?;
        Ok((
            source,
            State::new(parameters, 2.0, 0)?.with_steady_history(f64::from(self.start))?,
        ))
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded view angles and solar orbit"
    )]
    pub(crate) fn view(self, eye: [f32; 3], elapsed: f64, tick: u64, sky: &mut Sky) {
        let (bearing, pitch, sun, azimuth, hour) = match self.event {
            Event::Tower => (57.0, 13.0, 31.0, 128.0, 15.0),
            Event::Squall => (53.0, 12.0, 23.0, 69.0, 17.65),
        };
        let (pan, tilt) = if self.walk {
            let ease = |at: f64, over: f64| {
                let t = ((elapsed - at) / over).clamp(0.0, 1.0) as f32;
                t * t * (3.0 - 2.0 * t)
            };
            let turn = ease(3.0, 5.5) - ease(11.0, 6.0);
            (-119.0 * turn, 13.0 * ease(0.0, 3.0) - 27.0 * turn)
        } else {
            (0.0, 0.0)
        };
        let (x, z) = (bearing + pan).to_radians().sin_cos();
        let y = (pitch + tilt).to_radians().tan();
        sky.camera = Camera::look_at(eye, [eye[0] + x, eye[1] + y, eye[2] - z], 59.0);
        sky.sun_elevation_degrees = sun;
        sky.sun_azimuth_degrees = azimuth;
        if self.solar {
            let seconds = f64::from(self.start) + tick as f64 * f64::from(self.rate) / 60.0;
            sky.sun_azimuth_degrees -= 90.0;
            crate::settings::place_sun(hour + (seconds / 3600.0) as f32, sky);
        }
    }

    /// Build the same route with or without the atmospheric contribution.
    ///
    /// # Errors
    /// Returns preparation failures from the trail, forcing or renderer.
    ///
    /// # Panics
    /// The fixed update expects a consecutive world clock and an available mailbox.
    pub fn build(self, enabled: bool) -> Result<Scene, Box<dyn Error>> {
        let shore = crate::shore::weather_walk(self)?;
        let mut scene = Scene {
            game: shore.game.with_nightglow(),
            report: shore.report,
            weather: None,
            ground: None,
        };
        if enabled {
            let (source, mut state) = self.weather()?;
            let (config, sky) = Selection::walk_quality();
            let shade = Shade::new(config)?.with_sky_following_extent(sky)?;
            let provider = shade.provider()?;
            let input = shade.input();
            let contribution = front_contribution(shade, source)?;
            let publish = input.publisher();
            scene.game = scene
                .game
                .with_overcast_adaptation()
                .with_shadowed_sky_overlay()
                .with_sun_optical_depth(provider)
                .and_fixed_update(move |tick, step| {
                    if tick != 0 {
                        state.step(tick, step.as_secs_f64()).expect("weather tick");
                    }
                    publish
                        .publish(Arc::new(state.clone()))
                        .expect("weather publication");
                })
                .with_contribution(contribution, || ContentStatus::Drawn(1));
            scene.weather = Some(input);
        }
        Ok(scene)
    }
}
