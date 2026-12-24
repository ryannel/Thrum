//! An eye-height path through three shore types. The camera, contact and rendered
//! terrain all use the same metre grid as the water map.
pub(crate) mod bed;
mod reef;
mod stride;
pub(crate) mod turn;
pub mod valley;
pub use reef::Reef;
pub use valley::Reach;

use std::{
    error::Error,
    sync::{Arc, Mutex},
    time::Duration,
};
use thrum_app::sky::{Camera, ContentStatus, Controls, Look, SkyGame};
use thrum_water_model::{Bed, SurfProfile};

/// Shoreline to explore.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Site {
    /// A graded reach with a variable upstream discharge.
    River,
    /// A fixed surveyed reach with a public current chart.
    Valley(Reach),
    /// A sheltered basin.
    Lake,
    /// An exposed strand with a shoaling swell.
    Sea,
    /// An offshore take-off point over a sloping reef.
    Reef(Reef),
}

impl Site {
    pub(crate) fn named(s: &str) -> Option<Self> {
        match s {
            "river" => Some(Self::River),
            "bend" => Some(Self::Valley(Reach::Bend)),
            "gorge" => Some(Self::Valley(Reach::Gorge)),
            "lake" => Some(Self::Lake),
            "sea" => Some(Self::Sea),
            "reef" => Some(Self::Reef(Reef::default())),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::River => "Alder",
            Self::Valley(reach) => reach.name(),
            Self::Lake => "Tarn",
            Self::Sea => "Strand",
            Self::Reef(_) => "Point",
        }
    }

    pub(crate) fn reef(self) -> bool {
        matches!(self, Self::Reef(_))
    }

    pub(crate) fn ocean(self) -> bool {
        matches!(self, Self::Reef(_) | Self::Sea)
    }
    pub(crate) fn river(self) -> bool {
        matches!(self, Self::River | Self::Valley(_))
    }
    pub(crate) fn radius(self, z: f64) -> f64 {
        match self {
            Self::Valley(r) => r.radius(z),
            _ => bed::radius(z),
        }
    }
    pub(crate) fn datum(self, z: f64) -> f64 {
        match self {
            Self::Valley(r) => r.level(z),
            Self::River => bed::datum(z),
            _ => 0.,
        }
    }
    pub(crate) fn bank(self, z: f64) -> f64 {
        match self {
            Self::River => bed::centre(z) - bed::radius(z),
            Self::Valley(r) => r.bank(z),
            Self::Lake => bed::lake_edge(z),
            Self::Sea | Self::Reef(_) => bed::sea_edge(z),
        }
    }
}

mod film;
pub(crate) use film::BankFilm;

#[derive(Clone, Copy)]
enum Traverse {
    Overlook,
    Climb,
    Bluff,
    Channel,
    Inlet,
    Rim,
    Along,
    Across,
    Ride { exit: bool },
}

// The camera can follow the intersection of this incident crest with
// the reef. The prepared wave is independent of every camera control.
#[derive(Clone, Copy)]
struct RideLine {
    contact: f64,
    location: [f64; 3],
    axis: [f64; 2],
    speed: f64,
    span: f64,
}

impl RideLine {
    fn new(map: &thrum_water_model::Map) -> Option<Self> {
        let run = map.surf_profile()?.section.breaker()?;
        let [strike, at, elevation, _, _, span] = run.strike()?;
        let (origin, axis) = run.transect();
        let (wave, level) = run.incident();
        let (entry, _) = run.grid();
        let station = std::array::from_fn(|i| origin[i] + axis[i] * entry);
        let omega = wave.frequency();
        let contact = strike + wave.anchored_phase(station, 0.0) / omega;
        let [kx, kz] = wave.wave_vector;
        let across = kx * axis[1] - kz * axis[0];
        // At normal incidence the crest meets the reef at once. Stay
        // with the wide camera when a peeling front cannot be followed.
        if across.abs() < omega / 32.0 {
            return None;
        }
        Some(Self {
            contact,
            location: [
                origin[0] + axis[0] * at,
                level + elevation,
                origin[1] + axis[1] * at,
            ],
            axis,
            speed: omega / across,
            span,
        })
    }
}

#[derive(Clone, Copy, Default)]
struct Aim {
    pan: f32,
    tilt: f32,
    follow_sky: bool,
}

#[derive(Clone, Copy)]
struct Walk {
    line: Option<RideLine>,
    play: bool,
    contact: bool,
    route: Traverse,
    progress: f64,
    shoreward: f64,
    lead: f64,
    eye: f64,
    aim: Aim,
    flood: bool,
    supply: f64,
    seconds: f64,
}

impl Walk {
    fn follow(&mut self, pass: crate::clouds::passage::Passage) {
        self.play = pass.walking();
        self.route = if pass.inlet() && pass.walking() {
            Traverse::Along
        } else if pass.crossing() && pass.across() {
            Traverse::Channel
        } else if pass.inlet() && pass.across() {
            Traverse::Rim
        } else if pass.inlet() {
            Traverse::Inlet
        } else if pass.across() {
            Traverse::Bluff
        } else if pass.climb() {
            Traverse::Climb
        } else {
            Traverse::Overlook
        };
        self.contact = self.play;
    }

    fn inflow(self) -> f64 {
        if !self.flood {
            self.supply
        } else if self.seconds < 2.0 {
            4.0
        } else if self.seconds < 6.0 {
            116.0
        } else {
            0.0
        }
    }

    fn new() -> Self {
        Self {
            line: None,
            play: true,
            contact: true,
            route: Traverse::Along,
            progress: 0.0,
            shoreward: 0.0,
            lead: 0.0,
            eye: 1.52,
            aim: Aim::default(),
            flood: true,
            supply: 4.0,
            seconds: 0.0,
        }
    }

    fn fraction(self, site: Site) -> f64 {
        if self.play {
            let duration =
                if matches!(site, Site::Valley(_)) && matches!(self.route, Traverse::Along) {
                    56.
                } else {
                    18.
                };
            (self.seconds / duration).clamp(0.0, 1.0)
        } else {
            self.progress
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "unit interval for camera angles"
    )]
    fn look(self, site: Site) -> [f32; 2] {
        if !self.aim.follow_sky {
            return [self.aim.pan, self.aim.tilt];
        }
        // Follow the same walk and sight line at every weather speed.
        // Manual turn and tilt stay live as offsets from the moving aim.
        let progress = self.fraction(site) as f32;
        let turn = |from: f32, to: f32| {
            let t = ((progress - from) / (to - from)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let pan = 21.0 + 12.0 * turn(0.0, 0.32) - 74.0 * turn(0.4, 0.99);
        let tilt = 17.0 + 14.0 * turn(0.08, 0.47) - 20.0 * turn(0.57, 0.98);
        [
            self.aim.pan + pan,
            (self.aim.tilt + tilt).clamp(-70.0, 70.0),
        ]
    }

    fn point(self, site: Site) -> [f64; 2] {
        let p = self.fraction(site);
        if matches!(self.route, Traverse::Channel) {
            return [3.7, -9.6];
        }
        if matches!(self.route, Traverse::Rim) {
            return [33., 46.5];
        }
        if matches!(self.route, Traverse::Inlet) {
            let z = 18.;
            return [site.bank(z) + 1.4, z];
        }
        if matches!(self.route, Traverse::Bluff) {
            let z = 14.;
            return [site.bank(z) - 8., z];
        }
        if matches!(self.route, Traverse::Climb) {
            let t = 1.0 - (2.0 * p - 1.0).abs();
            let z = 1.2 + 4.9 * t;
            return [site.bank(z) - 2.4 - 12.4 * t, z];
        }
        if matches!(self.route, Traverse::Overlook) {
            // Start above the waterline and join the shore trail. Keep the
            // observer on the surveyed bed throughout the descent.
            let z = 9.0 - 20.0 * p;
            return [site.bank(z) - 0.6 - 13.0 * (1.0 - p).powi(2), z];
        }
        if matches!(self.route, Traverse::Across) {
            let z = 5.0 - 6.0 * p;
            let length = if site.river() {
                2.0 * site.radius(z) + 4.0
            } else {
                10.5
            };
            return [site.bank(z) - 2.0 + p * length, z];
        }
        if matches!(site, Site::Valley(_)) {
            let z = 44.0 - 88.0 * p;
            return [site.bank(z) - 0.58 + 0.38 * (z * 0.27).sin(), z];
        }
        let z = 14.0 - 26.0 * p;
        let x = 0.25 * site.bank(z - 2.0) + 0.5 * site.bank(z) + 0.25 * site.bank(z + 2.0);
        [x - 0.44 + 0.73 * (0.39 * z).sin(), z]
    }

    #[expect(clippy::cast_possible_truncation, reason = "metre-scale camera inputs")]
    fn reef_camera(self) -> Camera {
        let time = if self.play {
            self.seconds.min(12.0)
        } else {
            self.progress * 12.0
        };
        let ramp = |a: f64, b: f64| {
            let t = ((time - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let height = self.eye - 1.52;
        if let Traverse::Ride { exit } = self.route
            && let Some(line) = self.line
        {
            // Keep the eye slightly ahead of contact, inside the pocket.
            let dt = time - line.contact + 0.4 * line.span / line.speed.abs();
            let edge = dt.clamp(-0.88, 0.88);
            let lead = edge + 1.49 * ((dt - edge) / 1.49).tanh();
            let along = line.speed.abs() * lead
                + self.lead
                + 15.1 * (1.0 - ramp(3.75, 5.25))
                + 10.54 * f64::from(exit) * ramp(5.45, 6.84);
            let exit = f64::from(exit);
            let offshore = 0.82 * line.span
                - self.shoreward
                - 0.32 * lead
                - 13.75 * (1.0 - ramp(1.48, 4.7))
                - 7.6 * exit * ramp(6.14, 6.95)
                - 7.6 * ramp(7.7, 11.0);
            let [ax, az] = line.axis;
            let [fx, fz] = [az * line.speed.signum(), -ax * line.speed.signum()];
            let [x0, y0, z0] = line.location;
            let x = x0 + fx * along - ax * offshore;
            let z = z0 + fz * along - az * offshore;
            let y = y0
                + height
                + 0.36 * line.span
                + 3.1 * (1.0 - ramp(0.0, 4.1))
                + 3.0 * ramp(6.32, 8.52);
            let aim: f64 =
                6.2 - 3.65 * ramp(1.2, 5.08) - 1.85 * ramp(5.72, 7.8) - 6.25 * ramp(8.82, 11.0);
            let tilt = -1.60 + 2.3 * ramp(1.18, 5.0) - 1.25 * ramp(6.6, 8.2);
            let turn = ramp(2.0, 5.1) * (1.0 - ramp(5.8, 7.3));
            let angle = aim.atan2(9.0) + 14.0_f64.to_radians() * turn;
            let pitch = tilt / aim.hypot(9.0);
            Camera::look_at(
                [x, y, z].map(|v| v as f32),
                [
                    x + fx * angle.cos() - ax * angle.sin(),
                    y + pitch,
                    z + fz * angle.cos() - az * angle.sin(),
                ]
                .map(|v| v as f32),
                65.0,
            )
        } else {
            let drift = ramp(0.0, 5.64);
            let exit = ramp(5.57, 8.24);
            let x = 12.4 + 11.70 * drift - 5.6 * exit;
            let z = 24.5 - 6.7 * drift - 5.42 * exit;
            let y = height + 0.78 + 4.4 * (1.0 - drift) + 3.6 * exit;
            let aim = 29.0 - 28.6 * drift - 4.45 * exit;
            Camera::look_at(
                [x, y, z].map(|v| v as f32),
                [(x + aim) as f32, 1.07, (z - 21.0) as f32],
                46.0,
            )
        }
    }

    #[expect(clippy::cast_possible_truncation, reason = "metre-scale camera inputs")]
    fn camera(self, site: Site, bed: &Bed, clearance: &crate::floating::Clearance) -> Camera {
        if site.reef() {
            let mut eye = self.reef_camera();
            crate::island::pan_camera(&mut eye, self.aim.pan, self.aim.tilt);
            return eye;
        }
        let [x, z] = self.point(site);
        let y = |x, z| bed.height([x, z]).expect("walk inside terrain");
        let ground = 0.45 * y(x, z)
            + 0.15 * y(x, z - 0.66)
            + 0.15 * y(x, z + 0.66)
            + 0.125 * y(x - 0.55, z)
            + 0.125 * y(x + 0.55, z);
        let bob = if self.play {
            let end = if matches!(site, Site::Valley(_)) && matches!(self.route, Traverse::Along) {
                56.
            } else {
                18.
            };
            0.021 * (self.seconds.min(end) * 10.8).sin()
        } else {
            0.0
        };
        let eye = clearance.eye(
            x as f32,
            z as f32,
            (ground + self.eye + bob).max(y(x, z) + 0.23) as f32,
        );
        let (dx, dz) = if matches!(self.route, Traverse::Across) {
            (0.9, -0.5)
        } else {
            let turn = if matches!(site, Site::Valley(_)) {
                (site.bank(z - 4.) - site.bank(z + 4.)) * 0.125 + 0.16
            } else if site == Site::River {
                0.09 * (z * 0.23).sin()
            } else {
                0.23
            };
            (0.46 + turn as f32, -1.0)
        };
        let mut camera = Camera::look_at(
            [x as f32, eye, z as f32],
            [x as f32 + dx, eye - 0.204, z as f32 + dz],
            59.0,
        );
        let [pan, tilt] = self.look(site);
        crate::island::pan_camera(&mut camera, pan, tilt);
        camera
    }
}

fn incoming(
    forcing: &thrum_sea_model::Forcing,
) -> Result<thrum_sea_model::Spectrum, thrum_sea_model::SeaError> {
    // Resolve the swell as one incident component with the same variance.
    // The local wind spectrum remains independent of the incoming packet.
    let mut wind = forcing.clone();
    wind.swells.clear();
    let mut spectrum = thrum_water_model::wind_chop(&wind)?;
    let swell = forcing.swells[0];
    let (z, x) = swell.direction.sin_cos();
    let k = std::f64::consts::TAU / swell.wavelength;
    let wave_vector = [k * x, k * z];
    debug_assert!(spectrum.long[0].amplitude < f64::EPSILON);
    spectrum.long[0] = thrum_sea_model::Component {
        wave_vector,
        amplitude: swell.significant_height / 8.0_f64.sqrt(),
        phase: -82.0 * wave_vector[0],
    };
    Ok(spectrum)
}

fn reef_section(
    bed: &Bed,
    spectrum: &thrum_sea_model::Spectrum,
) -> Result<thrum_water_model::BreakerSection, Box<dyn Error>> {
    thrum_water_model::BreakerSection::from_swell(
        bed,
        0.0,
        [128.0, 0.0],
        [8.0, 0.0],
        spectrum.long[0],
    )
    .map_err(|e| format!("{e:?}").into())
}

fn water_profile(site: Site, spectrum: &thrum_sea_model::Spectrum) -> thrum_water::Profile {
    let mut profile = if site.ocean() {
        crate::island::surf_water_profile(spectrum)
    } else {
        crate::profile(spectrum)
    };
    let (extinction, scatter) = match site {
        Site::River | Site::Valley(_) => ([0.63, 0.30, 0.35], [0.012, 0.052, 0.043]),
        Site::Lake => ([0.53, 0.18, 0.20], [0.005, 0.042, 0.048]),
        Site::Reef(_) => ([0.36, 0.085, 0.043], [0.003, 0.062, 0.083]),
        Site::Sea => ([0.38, 0.11, 0.068], [0.003, 0.036, 0.057]),
    };
    profile.deep_scatter = scatter;
    profile.optics = Some(thrum_water::Optics {
        extinction,
        reflection_reach: if site.river() { 192.0 } else { 145.0 },
        ..Default::default()
    });
    profile.scene_mirror = true;
    profile.caustics = true;
    if !site.reef() {
        profile.query = Some(thrum_water::query::QueryLimits {
            points: 2,
            max_age: 3,
        });
    }
    profile.underwater = true;
    profile.interaction = Some(thrum_water::interaction::Limits::default());
    profile
}

/// Walk along a waterline or wade out across it.
///
/// # Errors
/// Returns invalid survey, spectrum, cloud or presentation settings.
///
/// # Panics
/// The running scene expects unpoisoned shared state and a validated gauge range.
pub fn build(
    site: Site,
    temporal: bool,
    store: Option<&std::path::Path>,
    clouds: Option<crate::clouds::Selection>,
) -> Result<(SkyGame, crate::SharedReport), Box<dyn Error>> {
    let scene = shore(site, temporal, None, store)?;
    let game = match clouds {
        Some(sky) if matches!(site, Site::Valley(_)) => {
            let mist = sky.weather != crate::clouds::Weather::Fair;
            sky.over_valley(scene.game, &scene.map, mist, None, None)?.0
        }
        Some(sky) => sky.over_walk(scene.game)?,
        None => scene.game,
    };
    Ok((game, scene.report))
}

/// Water and the matching survey for on-demand point inspection.
pub struct SurveyScene {
    /// Playable walk on the surveyed bed.
    pub game: SkyGame,
    /// Receipt of submitted field evaluations.
    pub report: crate::SharedReport,
    /// The chart passed to the renderer.
    pub map: Arc<Mutex<thrum_water_model::Map>>,
    /// Four wind height variances in square metres.
    pub wind: [f64; 4],
    /// Present only on an explicit instrumented replay.
    pub fragments: Option<thrum_water::RiverWorkTap>,
}

/// Run the same surveyed current with or without river registration.
/// # Errors
/// Returns survey, controls, wave or contribution preparation failures.
/// # Panics
/// The running scene expects unpoisoned shared state.
pub fn surveyed(registered: bool) -> Result<SurveyScene, Box<dyn Error>> {
    shore(Site::River, true, Some(registered), None)
}

fn shore(
    site: Site,
    temporal: bool,
    fixed: Option<bool>,
    store: Option<&std::path::Path>,
) -> Result<SurveyScene, Box<dyn Error>> {
    if let Site::Reef(condition) = site {
        condition.validate()?;
    }
    let (map, rating) = match fixed {
        None => bed::prepare(site, store),
        Some(_) => bed::prepare_reach(site, fixed, None),
    }
    .map_err(|e| format!("{e:?}"))?;
    from_map(
        site,
        temporal,
        map,
        rating,
        valley::Surface::Live,
        false,
        None,
    )
    .map(|built| built.survey)
}

fn prepare_waves(
    site: Site,
    map: &mut thrum_water_model::Map,
    forcing: &thrum_sea_model::Forcing,
) -> Result<thrum_sea_model::Spectrum, Box<dyn Error>> {
    let spectrum = if site.ocean() {
        incoming(forcing)?
    } else {
        thrum_water_model::wind_chop(forcing)?
    };
    if site.ocean() {
        map.enable_surf(SurfProfile {
            section: if site.reef() {
                reef_section(map.bed(), &spectrum)?
            } else {
                beach_section(map.bed(), spectrum.long[0])?
            },
            ..Default::default()
        })
        .map_err(|e| format!("{e:?}"))?;
    }
    Ok(spectrum)
}

/// The surf's run up the strand, which takes seconds to solve. Every weather over the same coast has the
/// same one, so the last answer is kept.
fn beach_section(
    bed: &Bed,
    wave: thrum_sea_model::Component,
) -> Result<thrum_water_model::BreakerSection, Box<dyn Error>> {
    type Solved = (
        Bed,
        thrum_sea_model::Component,
        thrum_water_model::BreakerSection,
    );
    static LAST: Mutex<Option<Solved>> = Mutex::new(None);

    let mut last = LAST.lock().map_err(|_| "surf solve")?;
    if let Some((strand, swell, section)) = &*last
        && strand == bed
        && *swell == wave
    {
        return Ok(section.clone());
    }
    let section = thrum_water_model::BreakerSection::from_beach(
        bed,
        0.0,
        [80.0, 0.0],
        [3.0, 0.0],
        wave,
        thrum_water_model::RunupProfile {
            inland: 16.,
            half_width: bed::HALF_COAST as f64,
            drag: 0.005,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    *last = Some((bed.clone(), wave, section.clone()));
    Ok(section)
}

fn walk_controls(
    panel: &mut Controls,
    site: Site,
    edit: Arc<Mutex<Walk>>,
    depth: Option<crate::quality::RiverControl>,
) -> Result<impl Fn(&Controls, &mut thrum_app::sky::Sky) + use<>, Box<dyn Error>> {
    let auto = panel.toggle("walk.auto", "Walk", true)?;
    let progress = panel
        .slider("walk.progress", "Position", 0.0..=1.0)
        .default(0.0)
        .add()?;
    let across = panel.toggle(
        "walk.across",
        if site.reef() {
            "Ride the barrel"
        } else {
            "Wade across"
        },
        false,
    )?;
    let exit = site
        .reef()
        .then(|| panel.toggle("walk.exit", "Ride out of the tube", true))
        .transpose()?;
    let rider = if site.reef() {
        Some((
            panel
                .slider("walk.shoreward", "Ride toward shore (m)", -4.0..=7.0)
                .default(0.0)
                .add()?,
            panel
                .slider("walk.lead", "Lead the break (m)", -5.0..=12.0)
                .default(0.0)
                .add()?,
        ))
    } else {
        None
    };
    let contact = (!site.reef())
        .then(|| panel.toggle("walk.contact", "Foot contact", true))
        .transpose()?;
    let height = panel
        .slider("walk.height", "Eye height (m)", 0.24..=2.2)
        .default(1.52)
        .add()?;
    let pan = panel
        .slider("walk.pan", "Turn", -180.0..=180.0)
        .default(0.0)
        .add()?;
    let tilt = panel
        .slider("walk.tilt", "Tilt", -70.0..=70.0)
        .default(0.0)
        .add()?;
    let flood = (site == Site::River)
        .then(|| panel.toggle("walk.flood", "Flood pulse", true))
        .transpose()?;
    let inflow = (site == Site::River)
        .then(|| {
            panel
                .slider("walk.inflow", "Inflow (m³/s)", 0.0..=140.0)
                .default(4.0)
                .add()
        })
        .transpose()?;
    let sun = panel
        .slider("sun.elevation", "Sun elevation", -12.0..=88.0)
        .default(match site {
            Site::Reef(_) => 27.,
            Site::Valley(Reach::Gorge) => 9.,
            _ => 29.,
        })
        .add()?;
    let azimuth = panel
        .slider("sun.azimuth", "Sun azimuth", 0.0..=360.0)
        .default(match site {
            Site::River | Site::Valley(Reach::Bend) => 332.0,
            Site::Valley(Reach::Gorge) => 81.,
            Site::Lake => 83.0,
            Site::Sea => 357.0,
            Site::Reef(_) => 201.0,
        })
        .add()?;
    let solar = crate::settings::solar_time(panel)?;
    let watch = matches!(site, Site::River | Site::Lake | Site::Sea)
        .then(|| panel.toggle("walk.watch", "Look up and follow the sky", false))
        .transpose()?;
    Ok(move |c: &Controls, sky: &mut thrum_app::sky::Sky| {
        if let Some(control) = &depth {
            control.apply(c);
        }
        let mut walk = edit.lock().expect("walk");
        walk.play = c.is_on(auto);
        walk.contact = contact.is_some_and(|id| c.is_on(id));
        walk.progress = f64::from(c.get(progress));
        walk.route = if !c.is_on(across) {
            Traverse::Along
        } else if let Some(id) = exit {
            Traverse::Ride { exit: c.is_on(id) }
        } else {
            Traverse::Across
        };
        walk.eye = f64::from(c.get(height));
        if let Some((shoreward, lead)) = rider {
            walk.shoreward = f64::from(c.get(shoreward));
            walk.lead = f64::from(c.get(lead));
        }
        walk.aim = Aim {
            pan: c.get(pan),
            tilt: c.get(tilt),
            follow_sky: watch.is_some_and(|id| c.is_on(id)),
        };
        walk.flood = flood.is_some_and(|id| c.is_on(id));
        walk.supply = inflow.map_or(0.0, |id| f64::from(c.get(id)));
        sky.sun_elevation_degrees = c.get(sun);
        sky.sun_azimuth_degrees = c.get(azimuth);
        solar(c, sky);
        sky.temporal_inputs = true;
        // One camera response across every walk. Follow the shared incident
        // meter through day and night, including a turn away from the Sun.
        sky.exposure_compensation_ev = 1.25;
    })
}

pub(crate) fn weather_eye(
    site: Site,
    pass: crate::clouds::passage::Passage,
) -> Result<impl Fn(f64) -> [f32; 3], Box<dyn Error>> {
    let (map, _) = bed::prepare(site, None).map_err(|e| format!("{e:?}"))?;
    let bed = map.bed().clone();
    let clearance = crate::floating::Landscape::weather_clearance(site, &bed);
    let mut observer = Walk::new();
    observer.follow(pass);
    Ok(move |seconds| {
        Walk {
            seconds,
            ..observer
        }
        .camera(site, &bed, &clearance)
        .position
    })
}

/// Use the same body's path as foot contact. Camera turns, head motion
/// and the display sampling phase do not move the body through the air.
pub(crate) fn weather_walker(
    pass: crate::clouds::passage::Passage,
    tick: u64,
    lake: &thrum_water_model::Map,
) -> thrum_cloud_model::AirMotion {
    let mut walk = Walk::new();
    walk.follow(pass);
    let mut position = |tick| {
        walk.seconds = pass.elapsed(tick, 1.);
        let [x, z] = walk.point(Site::Lake);
        let y = lake.bed().height([x, z]).expect("lake trail is on the bed");
        [x, y + 0.94, z]
    };
    thrum_cloud_model::AirMotion {
        id: 1,
        from: position(tick.saturating_sub(1)),
        to: position(tick),
        // Approximate blocked area of torso and limbs, in m².
        radius: (0.44 * 1.52 / std::f64::consts::PI).sqrt(),
    }
}

pub(crate) struct WeatherShore {
    pub survey: SurveyScene,
    pub launch: Option<crate::floating::Launch>,
    pub rain: Option<crate::floating::DeckRain>,
    pub local_wind: Option<turn::Turn>,
}

// The open-air storm has no local fog solver to consume hull sweeps. Drive the
// boat on the water's clock in both the playable view and the independent survey.
pub(crate) struct Ride {
    pub boat: crate::floating::Launch,
    map: crate::SharedMap,
}

impl Ride {
    pub(crate) fn step(&mut self, tick: u64, dt: f64) {
        self.boat
            .step(tick, dt, &self.map.lock().expect("launch lake"));
    }
}

impl WeatherShore {
    pub(crate) fn take_launch(&mut self) -> Option<Ride> {
        self.launch.take().map(|boat| Ride {
            boat,
            map: Arc::clone(&self.survey.map),
        })
    }
}

pub(crate) fn weather_walk(
    site: Site,
    pass: crate::clouds::passage::Passage,
) -> Result<WeatherShore, Box<dyn Error>> {
    weather_shore(site, pass, valley::Surface::Live, false)
}

pub(crate) fn weather_shore(
    site: Site,
    pass: crate::clouds::passage::Passage,
    surface: valley::Surface,
    rain: bool,
) -> Result<WeatherShore, Box<dyn Error>> {
    let (map, rating) = bed::prepare(site, None).map_err(|e| format!("{e:?}"))?;
    from_map(site, true, map, rating, surface, false, Some((pass, rain)))
}

fn passage_forcing(
    site: Site,
    passage: Option<crate::clouds::passage::Passage>,
) -> thrum_sea_model::Forcing {
    let mut forcing = bed::forcing(site);
    if let Some(take) = passage.filter(|p| p.local_mist() || p.crossing()) {
        // The same wind drives the air, the wave spectrum and floating foam.
        let [x, z] = take.forcing().parameters.wind;
        forcing.wind_speed = x.hypot(z);
        forcing.wind_direction = z.atan2(x);
    }
    forcing
}

fn from_map(
    site: Site,
    temporal: bool,
    mut map: thrum_water_model::Map,
    rating: Option<thrum_water_model::RiverRouting>,
    surface: valley::Surface,
    count_work: bool,
    weather: Option<(crate::clouds::passage::Passage, bool)>,
) -> Result<WeatherShore, Box<dyn Error>> {
    let passage = weather.map(|(take, _)| take);
    let forcing = passage_forcing(site, passage);
    let spectrum = prepare_waves(site, &mut map, &forcing)?;
    let step = Duration::from_nanos(16_666_667);
    let rain = weather
        .filter(|(_, wet)| *wet)
        .map(|_| crate::floating::DeckRain::new(&mut map, step.as_secs_f64()))
        .transpose()?;
    let start_stage = rating.as_ref().map_or(0.0, |_| map.gauge(0));
    let walk = Walk {
        line: RideLine::new(&map),
        ..Walk::new()
    };
    let bed = map.bed().clone();
    let banks = film::Banks::new(&map);
    let initial_film = if let Site::Valley(reach) = site {
        BankFilm::valley(reach)
    } else {
        banks.at(&map)
    };
    let film = Arc::new(Mutex::new(initial_film));
    let (mut landscape, clearance) =
        crate::floating::Landscape::new(site, bed.clone(), Arc::clone(&film));
    if passage.is_some() {
        landscape.weather_trail();
    }
    let map = Arc::new(Mutex::new(map));
    let mut profile = water_profile(site, &spectrum);
    let local_wind = passage
        .and_then(|take| {
            let air = take.forcing();
            air.change
                .map(|next| turn::Turn::prepare(&forcing, &spectrum, air.parameters.wind, next))
        })
        .transpose()?;
    if local_wind.is_some() {
        // Live ambient waves and an interaction patch are exclusive.
        // This fixed weather station has neither feet nor a hull.
        profile.interaction = None;
    }
    let field = crate::floating::fallback(&spectrum, profile.waves.choppiness)?;
    let wind = field.variances();
    let survey_map = Arc::clone(&map);
    let mut water = thrum_water::Water::mapped(Arc::clone(&map), spectrum, profile)?
        .with_quality(crate::quality::launch())
        .with_caustic_projection(crate::quality::projection());
    if let Some(deck) = &rain {
        water = water.with_spatial_rain(deck.field()?)?;
    }
    let fragments = count_work.then(|| water.tap_river_work()).transpose()?;
    if surface == valley::Surface::Raster {
        water.inspect_river(thrum_water::RiverInspection::Raster)?;
    } else if surface == valley::Surface::Rectangle {
        water.inspect_river(thrum_water::RiverInspection::Rectangle)?;
    }
    let air = glam::DVec2::from_angle(forcing.wind_direction) * forcing.wind_speed;
    landscape.plant_motion(
        site.river().then(|| Arc::clone(&map)),
        air.as_vec2(),
        local_wind.as_ref().map(|turn| Arc::clone(&turn.field)),
    );
    let foam = water.enable_foam(air.as_vec2().to_array())?;

    // The wind passage is a fixed observation with no body contact.
    let (mut wader, launch) = if let Some(turn) = &local_wind {
        water = water.with_live_waves(Arc::clone(&turn.field))?;
        (None, None)
    } else {
        let waves = water
            .interaction_mailbox()
            .ok_or("missing interaction waves")?;
        // One writer owns water contact in each take.
        if let Some(pass) = passage.filter(|p| p.crossing()) {
            (
                None,
                Some(crate::floating::Launch::new(
                    &water,
                    field,
                    waves,
                    foam,
                    pass.paired_launches(),
                )),
            )
        } else {
            (
                water
                    .query_mailbox()
                    .map(|feet| stride::Wader::new(site, feet, waves, foam, field)),
                None,
            )
        }
    };
    let report = water.report();
    let mut panel = Controls::new();
    let depth = site
        .river()
        .then(|| crate::quality::RiverControl::new(&mut panel, water.quality_control()))
        .transpose()?;
    let state = Arc::new(Mutex::new(walk));
    let edit = Arc::clone(&state);
    let path = Arc::clone(&state);
    let initial = walk.camera(site, &bed, &clearance);
    let game = if let Some(pass) = passage {
        // The fixed camera observes the real shore without a second, invisible
        // walker kicking up waves. The walking view follows the normal trail.
        state.lock().map_err(|_| "shore walk")?.follow(pass);
        let lookout = launch
            .as_ref()
            .filter(|_| pass.following())
            .map(|(craft, _)| craft.lookout(pass.quartering()));
        SkyGame::new(panel, initial, |_, sky| {
            sky.temporal_inputs = true;
            sky.exposure_compensation_ev = 0.0;
        })
        .with_look(Look::reference())
        .with_endpoint_sky(move |endpoint, alpha, sky| {
            let mut walk = *path.lock().expect("walk");
            walk.seconds = pass.elapsed(endpoint.tick, alpha);
            let eye = if let Some(camera) = &lookout {
                camera(alpha)
            } else {
                walk.camera(site, &bed, &clearance).position
            };
            pass.view(eye, walk.seconds, endpoint.tick, sky);
        })
    } else {
        let update = walk_controls(&mut panel, site, edit, depth)?;
        let game = SkyGame::new(panel, initial, update).with_look(Look::reference());
        let game = game.with_presentation_camera(move |alpha| {
            let mut walk = *path.lock().expect("walk");
            walk.seconds = (walk.seconds - (1.0 - f64::from(alpha)) / 60.0).max(0.0);
            walk.camera(site, &bed, &clearance)
        });
        crate::quality::light_scene(game, crate::quality::launch())?
    };
    let game = game
        .with_ground(None)
        .with_temporal_sampling(temporal)
        .with_tick_duration(step)?
        .with_fixed_update_endpoint(move |endpoint, step| {
            let tick = endpoint.tick;
            let dt = step.as_secs_f64();
            let mut walking = state.lock().expect("walk");
            if tick == 0 {
                if let Some(wader) = &mut wader {
                    wader.reset(endpoint);
                }
                walking.seconds = 0.0;
                *film.lock().expect("bank film") = initial_film;
                if rating.is_some() {
                    map.lock()
                        .expect("shore")
                        .set_gauge(0, start_stage)
                        .expect("initial stage");
                }
                return;
            }
            if let Some(take) = passage.filter(|p| p.local_mist()) {
                walking.seconds = take.elapsed(tick, 1.);
            } else {
                walking.seconds += dt;
            }
            let walk = *walking;
            drop(walking);
            let mut map_guard = map.lock().expect("shore");
            if let Some(rating) = &rating {
                let supply = walk.inflow();
                let next = rating
                    .route(map_guard.gauge(0), dt, supply * dt)
                    .expect("bounded reach");
                map_guard.set_gauge(0, next.gauge_m).expect("bounded gauge");
                film.lock()
                    .expect("bank film")
                    .wet(banks.at(&map_guard), dt);
            }
            drop(map_guard);
            if let Some(wader) = &mut wader {
                wader.advance(&map, endpoint, step, walk);
            }
        })
        .with_contribution(Box::new(landscape), || ContentStatus::Drawn(1));
    let (game, launch) = if let Some((boat, draw)) = launch {
        (
            game.with_contribution(draw, || ContentStatus::Drawn(1)),
            Some(boat),
        )
    } else {
        (game, None)
    };
    let game = if surface == valley::Surface::Off {
        game
    } else {
        game.with_sun_path(water.sun_path_provider())
            .with_contribution(Box::new(water), || ContentStatus::Drawn(1))
    };
    Ok(WeatherShore {
        launch,
        rain,
        local_wind,
        survey: SurveyScene {
            game,
            report,
            map: survey_map,
            wind,
            fragments,
        },
    })
}

#[cfg(test)]
mod tests;
