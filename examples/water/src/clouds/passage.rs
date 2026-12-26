//! Reproducible weather passages along the same trail on the page and in the window.
//! Only the forcing, initial weather age and observer are authored. Event times
//! and the precipitation at the observer follow from the cloud model.

use super::{Scene, Selection, front_contribution};
use crate::shore::Site;
mod haze;
mod mist;
mod night;
pub(crate) mod pass;
mod survey;
use std::{error::Error, str::FromStr, sync::Arc};
pub use survey::Survey;
use thrum_app::sky::{Camera, ContentStatus, Sky};
use thrum_cloud_model::{
    ColdPool, ElevatedLayer, Front, IceFeed, Inversion, Marine, Overrun, Parameters, Ridge,
    RidgeLayer, Sounding, State,
};
use thrum_clouds::Shade;

/// The window takes the same value as the page's `passage` parameter.
pub const VARIABLE: &str = "THRUM_WEATHER_PASSAGE";

use crate::quality::light_scene;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Tower,
    Squall,
    Veil { rough: bool },
    Winds,
    Closing,
    Lifting,
    Crossing { broken: bool },
    Drift,
    Mist,
    Hollow { broken: bool },
    Streets,
    Clear,
    Overcast,
    Ridge { layers: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Observer {
    Fixed,
    Trail,
    Across,
    Follow,
    Pair,
    Quarter,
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
    observer: Observer,
    solar: bool,
    damp: bool,
}

impl FromStr for Passage {
    type Err = &'static str;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        let mut parts = name.split('.');
        let mut event = match parts.next() {
            Some("tower") => Event::Tower,
            Some("squall") => Event::Squall,
            Some("veil") => Event::Veil { rough: false },
            Some("winds") => Event::Winds,
            Some("closing") => Event::Closing,
            Some("lifting") => Event::Lifting,
            Some("crossing") => Event::Crossing { broken: false },
            Some("drift") => Event::Drift,
            Some("mist") => Event::Mist,
            Some("hollow") => Event::Hollow { broken: false },
            Some("streets") => Event::Streets,
            Some("clear") => Event::Clear,
            Some("overcast") => Event::Overcast,
            Some("ridge") => Event::Ridge { layers: false },
            _ => return Err("unknown weather passage"),
        };
        let (mut seed, mut start, mut rate) = (None, None, None);
        let (mut control, mut solar, mut damp) = (false, false, false);
        let mut observer = Observer::Fixed;
        for part in parts {
            match part {
                "control" if !control => control = true,
                "walk" if observer == Observer::Fixed => observer = Observer::Trail,
                "follow"
                    if observer == Observer::Fixed && matches!(event, Event::Crossing { .. }) =>
                {
                    observer = Observer::Follow;
                }
                "pair"
                    if observer == Observer::Fixed
                        && matches!(event, Event::Crossing { .. } | Event::Tower) =>
                {
                    observer = Observer::Pair;
                }
                "quarter" if observer == Observer::Fixed && event == Event::Tower => {
                    observer = Observer::Quarter;
                }
                "solar" if !solar => solar = true,
                "broken" if matches!(event, Event::Hollow { broken: false }) => {
                    event = Event::Hollow { broken: true };
                }
                "broken" if matches!(event, Event::Crossing { broken: false }) => {
                    event = Event::Crossing { broken: true };
                }
                "damp" if matches!(event, Event::Hollow { .. }) && !damp => damp = true,
                "across"
                    if observer == Observer::Fixed
                        && matches!(
                            event,
                            Event::Hollow { .. } | Event::Crossing { .. } | Event::Drift
                        ) =>
                {
                    observer = Observer::Across;
                }
                "rough" if matches!(event, Event::Veil { rough: false }) => {
                    event = Event::Veil { rough: true };
                }
                "layers" if matches!(event, Event::Ridge { layers: false }) => {
                    event = Event::Ridge { layers: true };
                }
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
            observer,
            damp,
            solar: solar || matches!(event, Event::Hollow { .. }),
            seed: seed.unwrap_or(33),
            start: start.unwrap_or(0),
            rate: rate.unwrap_or(
                if matches!(
                    observer,
                    Observer::Trail | Observer::Pair | Observer::Quarter
                ) || matches!(event, Event::Crossing { .. } | Event::Drift)
                {
                    1
                } else if event == Event::Mist {
                    8
                } else {
                    60
                },
            ),
        };
        if !(1..=60).contains(&take.rate)
            || ((take.walking() || take.following()) && take.rate != 1)
        {
            return Err("rate must be 1 through 60 and a moving observer requires 1");
        }
        if matches!(event, Event::Crossing { .. } | Event::Drift)
            && (take.walking() || take.rate != 1 || take.start != 0)
        {
            return Err("follow a launch or a wind shift from release at real speed");
        }
        if take.start > take.duration() {
            return Err("start lies beyond this passage");
        }
        Ok(take)
    }
}

/// Conditions replacing the initial air at a moving boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindChange {
    /// Arrival at the station, in fixed ticks since release.
    pub tick: u64,
    /// Response time in world seconds.
    pub response: f64,
    /// New horizontal wind at ten metres in world XZ m/s.
    pub wind: [f64; 2],
    /// Inflow over the warm surface after the passage.
    pub inflow: Sounding,
}

/// Physical inputs for the selected weather, in world space. An observer
/// may use a nearby local coordinate system on the same stretch of coast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Forcing {
    /// Seed for the parcel realisation.
    pub seed: u32,
    /// Initial sounding of the incoming air.
    pub air: Sounding,
    /// A shared change of forcing over the lake, if present.
    pub change: Option<WindChange>,
    /// Surface boundary condition and upwind fetch in metres, when the
    /// local observer has a shallow contact layer.
    pub surface: Option<(thrum_cloud_model::MistSurface, f64)>,
    /// Leading edge at time zero in absolute metres.
    pub pool: Option<ColdPool>,
    /// Bounded upper supply. The squall has ambient cirrus.
    pub ice: Option<IceFeed>,
    /// Fraction of cirrus extinction from smooth hexagonal columns.
    pub smooth_columns: f64,
    /// Independently moving elevated convection.
    pub middle: Option<ElevatedLayer>,
    /// A shallow frontal inversion and the cool air underneath it.
    pub wedge: Option<Overrun>,
    /// A finite heat budget under a cool inversion.
    pub inversion: Option<Inversion>,
    /// Shallow convective layer crossing a coast.
    pub marine: Option<Marine>,
    /// A finite mountain barrier with a moist layer above it.
    pub ridge: Option<Ridge>,
    /// A second upstream moisture maximum in stable air.
    pub upper_ridge: Option<RidgeLayer>,
    /// Trigger time in weather seconds relative to the start.
    pub trigger: f64,
    /// Transport, coverage and clock ratio.
    pub parameters: Parameters,
    /// World X/Z metres of the trail's local origin.
    pub station: [f64; 2],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Atmosphere {
    Off,
    Live,
    DryFront,
}

impl Passage {
    /// Duration of the full comparison, in weather seconds.
    #[must_use]
    pub const fn duration(self) -> u32 {
        match self.event {
            Event::Tower => 3000,
            Event::Squall | Event::Mist => 1800,
            Event::Winds => 2400,
            Event::Closing => 21600,
            Event::Crossing { .. } => 16,
            Event::Drift => 46,
            Event::Hollow { .. } => 54000,
            Event::Lifting => 7200,
            Event::Ridge { .. } => 2700,
            // The moving Sun observation continues for an extra
            // hour to expose nightglow and stars behind cloud gaps.
            Event::Streets | Event::Clear | Event::Overcast if self.solar => 9000,
            Event::Veil { .. } | Event::Streets | Event::Clear | Event::Overcast => 5400,
        }
    }

    fn site(self) -> Option<Site> {
        match self.event {
            Event::Crossing { .. }
            | Event::Drift
            | Event::Mist
            | Event::Hollow { .. }
            | Event::Tower
            | Event::Lifting => Some(Site::Lake),
            Event::Squall
            | Event::Veil { .. }
            | Event::Closing
            | Event::Streets
            | Event::Clear
            | Event::Overcast => Some(Site::Sea),
            Event::Winds | Event::Ridge { .. } => None,
        }
    }

    pub(crate) fn climb(self) -> bool {
        self.local_mist() || matches!(self.event, Event::Lifting)
    }

    pub(crate) fn across(self) -> bool {
        self.observer == Observer::Across
    }

    pub(crate) fn following(self) -> bool {
        self.observer == Observer::Follow || self.paired_launches()
    }

    pub(crate) fn paired_launches(self) -> bool {
        matches!(self.observer, Observer::Pair | Observer::Quarter)
    }

    pub(crate) fn quartering(self) -> bool {
        self.observer == Observer::Quarter
    }

    pub(crate) fn crossing(self) -> bool {
        self.paired_launches() || matches!(self.event, Event::Crossing { .. })
    }

    pub(crate) fn walking(self) -> bool {
        self.observer == Observer::Trail
    }

    /// Weather seconds at the beginning of the take.
    #[must_use]
    pub const fn start(self) -> u32 {
        self.start
    }

    /// Prescribed inputs before translating into the observer's coordinates.
    #[must_use]
    pub fn forcing(self) -> Forcing {
        let mut forcing = Forcing {
            seed: self.seed,
            air: Sounding {
                temperature: 25.0,
                dew_point: 19.0,
                lapse_rate: 7.6,
                cap: 10200.0,
                shear: [0.0; 2],
            },
            change: None,
            surface: None,
            pool: None,
            station: [0.0; 2],
            trigger: 0.0,
            parameters: Parameters {
                wind: [0.0; 2],
                coverage: 0.9,
                kind: 1.0,
                time_scale: f64::from(self.rate),
                tower: None,
            },
            ice: None,
            smooth_columns: 0.,
            middle: None,
            wedge: None,
            inversion: None,
            marine: None,
            ridge: None,
            upper_ridge: None,
        };
        match self.event {
            Event::Tower | Event::Squall => {
                let tower = self.event == Event::Tower;
                // The inflow opposes the gust at the lake. On the coast the
                // current moves inland (-X) and upper air blows alongshore.
                let normal = if tower {
                    forcing.parameters.wind = [8.8, -6.6];
                    forcing.air.shear = [-17.2, -7.3];
                    // The trail looks through the saddle towards the shower.
                    // Put the boat crossing beneath the same storm's rain shaft.
                    forcing.station = if self.paired_launches() {
                        [11720., -10100.]
                    } else {
                        [-1680.0, -3150.0]
                    };
                    if self.control {
                        forcing.air.cap = 2100.0;
                    }
                    [-0.8, 0.6]
                } else {
                    forcing.air.shear = [4.0, 13.0];
                    forcing.trigger = -300.0;
                    if self.control {
                        forcing.station = [0.0, 2250.0];
                    }
                    [-1.0, 0.0]
                };
                forcing.pool = Some(ColdPool {
                    origin: [-21000.0 * normal[0], 0.0, -21000.0 * normal[1]],
                    direction: normal,
                    depth: 1200.0,
                    deficit: 7.0,
                });
            }
            Event::Veil { rough } => {
                // A cloud with the same moisture and geometry can lose
                // the halo when the scattering faces are rough.
                forcing.smooth_columns = if rough { 0. } else { 0.30 };
                forcing.air.shear = [-3.0, 17.0];
                forcing.ice = Some(IceFeed {
                    centre: [13300.0, -47000.0],
                    radius: 44800.0,
                    depth: 1420.0,
                    water_path: 19.0,
                    shear: if self.control { [0.0; 2] } else { [9.0, 4.0] },
                    buoyancy: 0.0,
                });
            }
            Event::Clear => {}
            Event::Ridge { layers } => {
                forcing.air.temperature = 9.;
                forcing.air.dew_point = 6.;
                forcing.air.lapse_rate = 4.2;
                forcing.parameters.wind = if self.control { [0., 14.] } else { [14., 0.] };
                if layers {
                    forcing.upper_ridge = Some(RidgeLayer {
                        level: 3900.,
                        deficit: 2.95,
                    });
                }
                forcing.ridge = Some(Ridge {
                    summit: pass::SUMMIT.map(f64::from),
                    across: [1., 0.],
                    elevation: f64::from(pass::FOOT),
                    height: f64::from(pass::RELIEF),
                    width: f64::from(pass::HALF_WIDTH),
                    length: 4100.,
                    level: 3000.,
                    supply: 29500.,
                });
            }
            Event::Crossing { .. } | Event::Drift | Event::Mist | Event::Hollow { .. } => {
                self.surface_forcing(&mut forcing);
            }
            Event::Lifting => {
                forcing.air.temperature = 8.;
                forcing.air.dew_point = 8.;
                forcing.parameters.wind = [0.35, -0.13];
                forcing.inversion = Some(Inversion {
                    depth: 44.,
                    cooling: 0.22,
                    sunrise: 900.,
                    heat: if self.control { 0. } else { 82. },
                });
            }
            Event::Streets | Event::Overcast => {
                let even = self.event == Event::Overcast;
                forcing.air.temperature = 14.;
                forcing.air.dew_point = if even { 9. } else { 9.42 };
                forcing.parameters.wind = if even { [0.; 2] } else { [-0.42, 6.6] };
                forcing.marine = Some(Marine {
                    depth: if even { 1520. } else { 720. },
                    inland: [-1., 0.],
                    coast: 0.,
                    heat: if even { 0. } else { 126. },
                    contrast: if even || self.control { 0. } else { 284. },
                    shear: if even { 0. } else { 6. },
                });
            }
            Event::Closing => {
                // A gentle warm conveyor crosses a 1 in 100 slope.
                // The leading edge starts 442 km offshore. The colder
                // air below it can absorb falling rain.
                forcing.air.temperature = 16.0;
                forcing.air.dew_point = 13.0;
                forcing.parameters.wind = [-29., 2.];
                forcing.air.shear = [-4., 4.];
                // The leading ice is already overhead. Start the moist
                // core one hour upstream on the wind at mid-layer.
                let centre = std::array::from_fn(|i| {
                    -3600. * (forcing.parameters.wind[i] + forcing.air.shear[i])
                });
                forcing.ice = Some(IceFeed {
                    centre,
                    radius: 219_000.,
                    depth: 1750.,
                    water_path: 24.,
                    shear: [4., 6.],
                    buoyancy: 0.,
                });
                forcing.wedge = Some(Overrun {
                    normal: [-1., 0.],
                    offset: -442_000.,
                    speed: 20.,
                    slope: 0.010,
                    ceiling: 3680.,
                    below: if self.control { 23. } else { 0.75 },
                });
            }
            Event::Winds => {
                forcing.air.shear = [-13.0, 2.0];
                forcing.ice = Some(IceFeed {
                    centre: [16400.0, -4000.0],
                    radius: 22500.0,
                    depth: 115.0,
                    water_path: 19.0,
                    shear: [0.38, 0.08],
                    buoyancy: 0.0075,
                });
                let direction = if self.control { -1.0 } else { 1.0 };
                forcing.middle = Some(ElevatedLayer {
                    altitude: 4200.0,
                    depth: 200.0,
                    deficit: 0.32,
                    buoyancy: 0.0032,
                    wind: [1.7 * direction, 8.0 * direction],
                });
            }
        }
        forcing
    }

    /// The same local weather source for headless queries and the renderer.
    ///
    /// # Errors
    /// Reports an invalid sounding or an unsupported epoch.
    pub fn weather(self) -> Result<(Front, State), thrum_cloud_model::Error> {
        self.weather_over(None)
    }

    fn front(self) -> Result<Front, thrum_cloud_model::Error> {
        let forcing = self.forcing();
        let mut source = if let Some(mut pool) = forcing.pool {
            pool.origin[0] -= forcing.station[0];
            pool.origin[2] -= forcing.station[1];
            let storm = if self.event == Event::Tower {
                Front::isolated(self.seed, forcing.air, pool)?
            } else {
                Front::new(self.seed, forcing.air, pool)?
                    .with_mixed_layer(1950.0, 0.004)?
                    .with_cirrus(1600.0, 0.38)?
            };
            storm.with_local_trigger(forcing.trigger)?
        } else {
            Front::stratified(self.seed, forcing.air)?
        };
        if let Some(ridge) = forcing.ridge {
            source = source.with_ridge(ridge)?;
            if let Some(band) = forcing.upper_ridge {
                source = source.with_upper_ridge_layer(band)?;
            }
        }
        if let Some(layer) = forcing.inversion {
            source = source.with_inversion(layer)?;
        }
        if let Some(layer) = forcing.marine {
            source = source.with_marine_layer(layer)?;
        }
        if let Some(front) = forcing.wedge {
            source = source.with_overrun(front)?;
        }
        if let Some(ice) = forcing.ice {
            source = source
                .with_ice_feed(ice)?
                .with_smooth_ice_columns(forcing.smooth_columns)?;
        }
        if let Some(layer) = forcing.middle {
            source = source.with_elevated_layer(layer)?;
        }
        Ok(source)
    }

    fn weather_over(
        self,
        surface: Option<&thrum_cloud_model::Surface>,
    ) -> Result<(Front, State), thrum_cloud_model::Error> {
        let forcing = self.forcing();
        let source = self.front()?;
        let age = if matches!(self.event, Event::Crossing { .. } | Event::Drift) {
            300.
        } else {
            f64::from(self.start)
        };
        let mut state = State::new(forcing.parameters, 2.0, 0)?.with_steady_history(age)?;
        state.set_ground(haze::initial(forcing.air)?);
        if self.local_mist() {
            self.start_air(&mut state, surface)?;
        }
        Ok((source, state))
    }

    const fn coastal_reference(self) -> bool {
        matches!(self.event, Event::Streets | Event::Clear | Event::Overcast)
    }

    // All three lighting references follow the same orbit and camera.
    const COAST_AZIMUTH: f32 = 82.;
    const NOON: f32 = Self::COAST_AZIMUTH - 90.;

    /// Local solar hour at the beginning of the weather clock, before
    /// any late join. Fixed lights have no time of day to advance.
    #[must_use]
    pub fn solar_epoch(self) -> Option<f32> {
        self.solar.then(|| self.lookout().4)
    }

    fn lookout(self) -> (f32, f32, f32, f32, f32) {
        match self.event {
            Event::Tower if self.quartering() => (128., -31., 31., 128., 15.),
            Event::Tower if self.paired_launches() => (-24., -8., 31., 128., 15.),
            Event::Tower => (51.0, 18.0, 31.0, 128.0, 15.0),
            Event::Squall => (53.0, 12.0, 23.0, 69.0, 17.65),
            Event::Veil { .. } => (55.0, 24.0, 15.0, 67.0, 16.9),
            Event::Winds => (23.0, 32.0, 32.0, 118.0, 15.3),
            Event::Closing => (55., 17., 23., 68., 9.2),
            Event::Ridge { .. } => (19., 17., 22., -18., 15.75),
            Event::Lifting => (60., 6., 11., 110., 5.75),
            Event::Crossing { .. } | Event::Drift | Event::Mist | Event::Hollow { .. } => {
                self.mist_view()
            }
            Event::Streets | Event::Overcast | Event::Clear => {
                (28., 18., 18., Self::COAST_AZIMUTH, 17.43)
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded view angles and solar orbit"
    )]
    pub(crate) fn view(self, eye: [f32; 3], elapsed: f64, tick: u64, sky: &mut Sky) {
        let (bearing, pitch, sun, azimuth, hour) = self.lookout();
        let ease = |at: f64, over: f64| {
            let t = ((elapsed - at) / over).clamp(0.0, 1.0) as f32;
            t * t * (3.0 - 2.0 * t)
        };
        let (pan, tilt) = if self.quartering() {
            (0., 0.)
        } else if self.paired_launches() && self.event == Event::Tower {
            // Check the approaching boat, follow it aft, then look up into the rain.
            let deck = ease(0.7, 1.4) - ease(2.2, 1.6);
            (
                177. * ease(3.2, 6.4),
                -15. * deck + 31. * (ease(10., 2.8) - ease(13., 2.5)),
            )
        } else if self.paired_launches() {
            // Look over the bow into the crossing, then astern along the
            // air trail once the second hull has passed through it.
            (180. * ease(3.2, 6.4), 0.)
        } else if self.walking() {
            let turn = ease(3.0, 5.5) - ease(11.0, 6.0);
            if matches!(self.event, Event::Veil { .. } | Event::Winds) {
                (-80.0 * turn, (78.0 - pitch) * turn)
            } else if matches!(self.event, Event::Ridge { .. }) {
                // Look across the cap to the downwind lens, then
                // put both sides of the ridge back in view.
                let cap = ease(0.5, 4.) - ease(6., 5.);
                let wave = ease(6., 5.) - ease(14., 5.);
                (-35. * cap + 32. * wave, -13. * cap + 11. * wave)
            } else if self.inlet() {
                (75. * turn, -7. * turn)
            } else if matches!(self.event, Event::Hollow { .. }) {
                // From above the bank, look down its length and back
                // into the sunlit hollow on the return to the water.
                (-55. * turn, -13. * turn)
            } else if self.climb() {
                (-131.0 * turn, -6.0 * turn)
            } else {
                (-119.0 * turn, 13.0 * ease(0.0, 3.0) - 27.0 * turn)
            }
        } else {
            (0.0, 0.0)
        };
        let (x, z) = (bearing + pan).to_radians().sin_cos();
        let y = (pitch + tilt).to_radians().tan();
        // Use a long sight line so that the angular precision is retained
        // at the pass, two kilometres above the datum.
        let [a, b, c] = eye;
        let fov = match self.event {
            Event::Winds => 78.0,
            Event::Tower => 55.0,
            Event::Crossing { .. } if self.paired_launches() => 60.,
            Event::Crossing { .. } | Event::Drift | Event::Mist => 54.0,
            Event::Veil { .. } | Event::Ridge { .. } => 71.0,
            _ => 59.0,
        };
        sky.camera = Camera::look_at(eye, [a + x * 128.0, b + y * 128.0, c - z * 128.0], fov);
        sky.sun_elevation_degrees = sun;
        sky.sun_azimuth_degrees = azimuth;
        if self.solar {
            let seconds = f64::from(self.start) + tick as f64 * f64::from(self.rate) / 60.0;
            sky.sun_azimuth_degrees += if self.climb() { 90.0 } else { -90.0 };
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
        if self.local_mist() {
            return self.mist_scene(enabled);
        }
        let mode = if enabled {
            Atmosphere::Live
        } else {
            Atmosphere::Off
        };
        self.outdoor_scene(mode, crate::shore::valley::Surface::Live)
    }

    /// Keep both hulls, the wave forcing, sky, camera and the complete
    /// cloud evolution while omitting precipitation on the surface.
    ///
    /// # Errors
    /// Returns an error outside a paired storm or if scene preparation fails.
    pub fn dry_launches(self) -> Result<Scene, Box<dyn Error>> {
        if self.event != Event::Tower || !self.paired_launches() {
            return Err("dry control needs both launches beneath a front".into());
        }
        self.outdoor_scene(Atmosphere::DryFront, crate::shore::valley::Surface::Live)
    }

    fn outdoor_scene(
        self,
        mode: Atmosphere,
        surface: crate::shore::valley::Surface,
    ) -> Result<Scene, Box<dyn Error>> {
        let mut setup = None;
        let (game, report) = if let Some(site) = self.site() {
            let wet =
                mode == Atmosphere::Live && self.paired_launches() && self.event == Event::Tower;
            let mut bank = crate::shore::weather_shore(site, self, surface, wet)?;
            let launch = bank.take_launch();
            let shore = bank.survey;
            let game = if let Some(mut ride) = launch {
                let game = if let Some(deck) = bank.rain {
                    let wet = deck.wet.provider();
                    setup = Some(deck.setup(ride.boat.rain_poses(), shore.map));
                    shore.game.with_wetness(wet)
                } else {
                    shore.game
                };
                game.and_fixed_update(move |tick, step| ride.step(tick, step.as_secs_f64()))
            } else {
                shore.game
            };
            (game, shore.report)
        } else {
            (pass::game(self)?, crate::SharedReport::default())
        };
        let game = if self.solar && self.coastal_reference() {
            night::with_stars(game, Self::NOON)
        } else {
            game
        };
        self.install(game, report, mode, setup)
    }

    fn install(
        self,
        game: thrum_app::sky::SkyGame,
        report: crate::SharedReport,
        mode: Atmosphere,
        setup: Option<crate::floating::RainSetup>,
    ) -> Result<Scene, Box<dyn Error>> {
        let mut scene = Scene {
            game: light_scene(game, crate::quality::launch())?,
            report,
            weather: None,
            ground: None,
        };
        if mode != Atmosphere::Off {
            let (source, state) = self.weather()?;
            let rain = match setup {
                Some(make) => FrontRain::Surface(make(source.clone(), &state)),
                None if mode == Atmosphere::DryFront => FrontRain::Off,
                None => FrontRain::Sky,
            };
            let (game, input) = install_front(scene.game, source, state, rain)?;
            scene.game = game;
            scene.weather = Some(input);
        }
        Ok(scene)
    }
}

// Receivers consume the committed interval before the next endpoint is published.
pub(crate) type SurfaceRain = Box<dyn FnMut(&mut State, u64, f64) + Send>;

pub(crate) enum FrontRain {
    Sky,
    Surface(SurfaceRain),
    Off,
}

pub(crate) fn install_front(
    game: thrum_app::sky::SkyGame,
    source: Front,
    mut state: State,
    rain: FrontRain,
) -> Result<(thrum_app::sky::SkyGame, thrum_clouds::WeatherInput), Box<dyn Error>> {
    let (config, sky) = Selection::walk_quality();
    let shade = Shade::new(config)?.with_sky_following_extent(sky)?;
    let (shade, mut receive) = match rain {
        FrontRain::Sky => (shade, None),
        FrontRain::Surface(update) => (shade.with_surface_rain(), Some(update)),
        FrontRain::Off => (shade.with_surface_rain(), None),
    };
    let provider = shade.provider()?;
    let input = shade.input();
    let contribution = front_contribution(shade, source)?;
    let publish = input.publisher();
    publish.publish(Arc::new(state.clone()))?;
    let air = publish.clone();
    let game = game
        .with_overcast_adaptation()
        .with_shadowed_sky_overlay()
        .with_endpoint_aerosol(move |_, _| air.aerosol(haze::GAS).expect("published clear air"))
        .with_sun_optical_depth(provider)
        .and_fixed_update(move |tick, step| {
            if tick != 0 {
                if let Some(update) = &mut receive {
                    update(&mut state, tick, step.as_secs_f64());
                }
                state.step(tick, step.as_secs_f64()).expect("weather tick");
            }
            publish
                .publish(Arc::new(state.clone()))
                .expect("weather publication");
        })
        .with_contribution(contribution, || ContentStatus::Drawn(1));
    Ok((game, input))
}
