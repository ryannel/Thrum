//! The one parse of the settings that choose the water scene.
//!
//! The window passes its `THRUM_WATER_*` environment variables to [`Settings::from_variables`], the page
//! its query to [`Settings::from_query`], and the proof tests their environment the same way, so a proof
//! builds the scene a person opens. The library reads no environment itself. The proof harness's own
//! variables, which say where a proof writes and what it records, are not parsed here.
use crate::floating::{WakeDemo, WakeView, WhitewaterDemo};
use crate::island::{DiveSite, Wind};
use thrum_app::sky::{Controls, Display, Sky};

/// Register the solar clock while retaining the direct lighting controls used
/// to match capture checkpoints. The most recently edited control sets the Sun.
pub(crate) fn solar_time(
    controls: &mut Controls,
) -> Result<impl Fn(&Controls, &mut Sky) + use<>, Box<dyn std::error::Error>> {
    let direct = ["sun.elevation", "sun.azimuth"].map(|key| controls.find(key));
    let time = controls
        .slider("sky.solar_time", "Solar time", 0.0..=24.0)
        .default(12.0)
        .step(0.05)
        .display(Display::plain(2, "h"))
        .add()?;
    Ok(move |controls: &Controls, sky: &mut Sky| {
        let last_direct_edit = direct
            .into_iter()
            .flatten()
            .map(|id| controls.revision_of(id))
            .max()
            .unwrap_or(0);
        if controls.revision_of(time.id()) > last_direct_edit {
            place_sun(controls.get(time), sky);
        }
    })
}

/// Noon elevation in degrees on the inspection's equinox orbit.
pub(crate) const NOON_ELEVATION: f32 = 60.0;

pub(crate) fn place_sun(hour: f32, sky: &mut Sky) {
    let (elevation, relative) = solar_angles(hour);
    sky.sun_elevation_degrees = elevation;
    sky.sun_azimuth_degrees = (sky.sun_azimuth_degrees + relative).rem_euclid(360.0);
}

pub(crate) fn solar_angles(hour: f32) -> (f32, f32) {
    // An equinox orbit with a 60-degree noon elevation, oriented along the
    // inspection's authored noon bearing. Positive hour angles are westward.
    let angle = (hour.rem_euclid(24.0) - 12.0) * (std::f32::consts::PI / 12.0);
    let (along, meridian) = angle.sin_cos();
    let (up, across) = NOON_ELEVATION.to_radians().sin_cos();
    (
        (up * meridian).asin().to_degrees(),
        along.atan2(across * meridian).to_degrees(),
    )
}

/// Each setting's page query name and environment variable.
const FOAM: (&str, &str) = ("foam", "THRUM_WATER_FOAM");
const LOCATION: (&str, &str) = ("location", "THRUM_WATER_LOCATION");
const WAKE: (&str, &str) = ("wake", "THRUM_WATER_WAKE");
const BODIES: (&str, &str) = ("bodies", "THRUM_WATER_BODIES");
const SPEED: (&str, &str) = ("speed", "THRUM_WATER_SPEED");
const HEADING: (&str, &str) = ("heading", "THRUM_WATER_HEADING");
const VIEW: (&str, &str) = ("view", "THRUM_WATER_VIEW");
const STONE: (&str, &str) = ("stone", "THRUM_WATER_STONE");
const WAKE_BODIES: (&str, &str) = ("wake-bodies", "THRUM_WATER_WAKE_BODIES");
const ISLAND: (&str, &str) = ("island", "THRUM_WATER_ISLAND");
const OPTICS: (&str, &str) = ("optics", "THRUM_WATER_OPTICS");
const SURF: (&str, &str) = ("surf", "THRUM_WATER_SURF");
const RAIN: (&str, &str) = ("rain", "THRUM_WATER_RAIN");
const QUALITY: (&str, &str) = ("quality", "THRUM_WATER_QUALITY");

/// A launch value that names neither a water quality preset nor `setting=level` pairs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownQuality(pub String);

impl std::fmt::Display for UnknownQuality {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "unknown water quality {:?}: name low, medium, high or ultra, or setting=level pairs",
            self.0
        )
    }
}

impl std::error::Error for UnknownQuality {}

/// The water quality named by `THRUM_WATER_QUALITY`: a preset (`low`, `medium`, `high`,
/// `ultra`) or `setting=level` pairs. None names High.
///
/// # Errors
/// Names a value that is neither.
pub fn quality_from_variables(
    variable: impl Fn(&str) -> Option<String>,
) -> Result<thrum_water::quality::Selection, UnknownQuality> {
    parse_quality(variable(QUALITY.1))
}

/// The water quality named by the page's `quality=` parameter.
///
/// # Errors
/// Names a value that is neither a preset nor `setting=level` pairs.
pub fn quality_from_query(query: &str) -> Result<thrum_water::quality::Selection, UnknownQuality> {
    parse_quality(query_value(query, QUALITY.0))
}

fn parse_quality(value: Option<String>) -> Result<thrum_water::quality::Selection, UnknownQuality> {
    value.map_or_else(
        || Ok(thrum_water::quality::Selection::default()),
        |value| {
            thrum_water::quality::Selection::parse(&value.replace("%3D", "=").replace("%2C", ","))
                .ok_or(UnknownQuality(value))
        },
    )
}

/// The optional caustic projection requested on this page.
#[must_use]
pub fn projection(query: &str) -> Option<String> {
    query_value(query, "projection")
}

pub(crate) fn query_value(query: &str, key: &str) -> Option<String> {
    query
        .trim_start_matches('?')
        .split('&')
        .filter_map(|parameter| parameter.split_once('='))
        .find_map(|(name, value)| (name == key).then(|| value.to_owned()))
}

/// The scene the settings choose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Settings {
    /// An eye-height crossing of a flowing reach, a sheltered lake or a beach.
    Walk {
        /// The shoreline and its water.
        site: crate::shore::Site,
        /// Use temporal reconstruction on this walk.
        temporal: bool,
    },
    /// Dockside barrel or flooded workboat.
    Dock {
        /// Select the workboat in place of the barrel.
        boat: bool,
    },
    /// The open trade sea, chosen when no other setting names a scene.
    OpenSea,
    /// The open sea with optics and selectable winds.
    OpticsSea(Wind),
    /// Open sea under the labelled stand-in cloud shade.
    OpticsShade(Wind),
    /// The island under a wind, with transported whitewater on its beach when `foam` is set.
    Island {
        /// Weather the island is loaded with.
        wind: Wind,
        /// Whitewater on the shore, chosen by `foam` with `location=beach`.
        foam: bool,
    },
    /// The island with secondary views for scenery reflections.
    Mirror(Wind),
    /// The island's rain yard, with a named wind.
    RainYard(Wind),
    /// Walk out of shelter under a wind-driven convective shower.
    SlantedShelter,
    /// A rain-yard inspection using only screen-space reflections.
    RainYardScreen(Wind),
    /// Island beach with the shore's damp band exposed.
    WetShore(Wind),
    /// A waterline inspection with wind, location and continuous camera depth control.
    Dive(Wind, DiveSite),
    /// The same dive under the authored cloud transmittance witness.
    DiveShade(Wind, DiveSite),
    /// Island beach with refraction of the long waves and the breaker section.
    Surf(Wind),
    /// Hand-authored outlet from the island's lake.
    Channel(Wind),
    /// The island with its solved spring stream and lake outlet.
    River(Wind),
    /// The falls and plunge pool of the solved spring stream.
    Fall(Wind),
    /// The craft and buoys, with or without the wake route.
    Floating(Floating),
}

/// The floating-body scene's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floating {
    /// Weather the bodies float in.
    pub wind: Wind,
    /// The inland lake rather than the sea, from `location=lake`.
    pub lake: bool,
    /// Initial craft speed in metres per second, 0 to 15.
    pub speed: f32,
    /// Initial craft heading in radians: beam (π/2) from `heading=beam`, otherwise π.
    pub heading: f32,
    /// The chase camera, from `view=chase`.
    pub chase: bool,
    /// The wake route, chosen by `wake` or by `foam` away from the beach.
    pub wake: Option<Wake>,
}

/// The wake route's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wake {
    /// Inspection camera, from `view`.
    pub view: WakeView,
    /// A stone dropped at one second, only when `stone=1`.
    pub stone: bool,
    /// Admitted body reactions for a capacity inspection, from `wake-bodies`.
    pub body_capacity: Option<u32>,
    /// Transported whitewater, on whenever `foam` is given.
    pub whitewater: bool,
}

impl Wake {
    /// The wake demonstration the window builds, with whitewater cooked when `cooked` is set.
    pub fn demo(self, cooked: bool) -> WakeDemo {
        WakeDemo {
            view: self.view,
            stone: self.stone,
            body_capacity: self.body_capacity,
            whitewater: match (self.whitewater, cooked) {
                (false, _) => WhitewaterDemo::Off,
                (true, false) => WhitewaterDemo::Procedural,
                (true, true) => WhitewaterDemo::Cooked,
            },
            ..WakeDemo::default()
        }
    }
}

impl Settings {
    /// The diver's wind and location, when a dive scene was selected.
    #[must_use]
    pub fn dive(self) -> Option<(Wind, DiveSite)> {
        match self {
            Self::Dive(wind, site) | Self::DiveShade(wind, site) => Some((wind, site)),
            _ => None,
        }
    }

    /// Parse the settings from `THRUM_WATER_*` variables, given a lookup of a variable's value by name,
    /// such as the process environment.
    pub fn from_variables(variable: impl Fn(&str) -> Option<String>) -> Self {
        Self::parse(|(_, name)| variable(name))
    }

    /// Read the settings from a page query such as `?wake=calm&view=overhead`.
    pub fn from_query(query: &str) -> Self {
        Self::parse(|(key, _)| query_value(query, key))
    }

    fn parse(get: impl Fn((&str, &str)) -> Option<String>) -> Self {
        if let Some(site) = get(("walk", "THRUM_WATER_WALK"))
            .as_deref()
            .and_then(crate::shore::Site::named)
        {
            let site = if site.reef() {
                crate::shore::Site::Reef(crate::shore::Reef::read(&get))
            } else {
                site
            };
            return Self::Walk {
                site,
                temporal: get(("sampling", "THRUM_WATER_SAMPLING")).as_deref() != Some("spatial"),
            };
        }
        if let Some(scene) = get(("dock", "THRUM_WATER_DOCK"))
            && matches!(scene.as_str(), "barrel" | "boat")
        {
            return Self::Dock {
                boat: scene == "boat",
            };
        }
        if let Some(wind) = get(("dive", "THRUM_WATER_DIVE"))
            .as_deref()
            .and_then(Wind::named)
        {
            let site = match get(LOCATION).as_deref() {
                Some("sea") => DiveSite::Sea,
                Some("deep-sea") => DiveSite::DeepSea,
                Some("swash") => DiveSite::Swash,
                Some("pond") => DiveSite::Pond,
                Some("lake-high-stage") => DiveSite::HighLake,
                _ => DiveSite::Lake,
            };
            return if get(("dive-shade", "THRUM_WATER_DIVE_SHADE")).as_deref() == Some("1") {
                Self::DiveShade(wind, site)
            } else {
                Self::Dive(wind, site)
            };
        }
        if let Some(wind) = get(("wet-shore", "THRUM_WATER_WET_SHORE"))
            .as_deref()
            .and_then(Wind::named)
        {
            return Self::WetShore(wind);
        }
        let rain = get(RAIN);
        if rain.as_deref() == Some("slanted-shelter") {
            return Self::SlantedShelter;
        }
        if let Some(wind) = rain.as_deref().and_then(Wind::named) {
            return if get(("rain-mirrors", "THRUM_WATER_RAIN_MIRRORS")).as_deref() == Some("off") {
                Self::RainYardScreen(wind)
            } else {
                Self::RainYard(wind)
            };
        }
        if let Some(wind) = get(("fall", "THRUM_WATER_FALL"))
            .as_deref()
            .and_then(Wind::named)
        {
            return Self::Fall(wind);
        }
        if let Some(wind) = get(("river", "THRUM_WATER_RIVER"))
            .as_deref()
            .and_then(Wind::named)
        {
            return Self::River(wind);
        }
        if let Some(wind) = get(("channel", "THRUM_WATER_CHANNEL"))
            .as_deref()
            .and_then(Wind::named)
        {
            return Self::Channel(wind);
        }
        if let Some(wind) = get(SURF).as_deref().and_then(Wind::named) {
            return Self::Surf(wind);
        }
        if let Some(wind) = get(OPTICS).as_deref().and_then(Wind::named) {
            return if get(("shade", "THRUM_WATER_SHADE")).as_deref() == Some("1") {
                Self::OpticsShade(wind)
            } else {
                Self::OpticsSea(wind)
            };
        }
        if let Some(wind) = get(("mirror", "THRUM_WATER_MIRROR"))
            .as_deref()
            .and_then(Wind::named)
        {
            return Self::Mirror(wind);
        }
        let foam = get(FOAM);
        let location = get(LOCATION);
        let beach = location.as_deref() == Some("beach");
        if beach && let Some(wind) = foam.as_deref().and_then(Wind::named) {
            return Self::Island { wind, foam: true };
        }
        let wake = get(WAKE).or_else(|| foam.clone().filter(|_| !beach));
        let floating = wake.clone().or_else(|| get(BODIES));
        if let Some(wind) = floating.as_deref().and_then(Wind::named) {
            let view = get(VIEW);
            return Self::Floating(Floating {
                wind,
                lake: location.as_deref() == Some("lake"),
                speed: get(SPEED)
                    .and_then(|value| value.parse::<f32>().ok())
                    .unwrap_or(0.0)
                    .clamp(0.0, 15.0),
                heading: if get(HEADING).as_deref() == Some("beam") {
                    std::f32::consts::FRAC_PI_2
                } else {
                    std::f32::consts::PI
                },
                chase: view.as_deref() == Some("chase"),
                wake: wake.map(|_| Wake {
                    view: WakeView::named(view.as_deref().unwrap_or_default()),
                    stone: get(STONE).as_deref() == Some("1"),
                    body_capacity: get(WAKE_BODIES).and_then(|value| value.parse().ok()),
                    whitewater: foam.is_some(),
                }),
            });
        }
        match get(ISLAND).as_deref().and_then(Wind::named) {
            Some(wind) => Self::Island { wind, foam: false },
            None => Self::OpenSea,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

    #[test]
    fn solar_time_file_advances_the_sun_and_direct_lighting_can_take_over() {
        let mut controls = Controls::new();
        let manual = controls
            .slider("sun.elevation", "Sun elevation", -25.0..=80.0)
            .default(45.0)
            .add()
            .expect("direct Sun control");
        let apply_solar_time = solar_time(&mut controls).expect("solar time control");
        let mut sky = Sky {
            camera_epoch: 0,
            exposure_compensation_ev: 0.0,
            temporal_inputs: false,
            sun_elevation_degrees: 45.0,
            sun_azimuth_degrees: 180.0,
            camera: thrum_app::sky::Camera::look_at([0.0, 2.0, 0.0], [1.0, 0.0, 0.0], 60.0),
            exposure_zones: false,
        };
        apply_solar_time(&controls, &mut sky);
        assert_eq!(sky.sun_elevation_degrees.to_bits(), 45.0_f32.to_bits());
        for (hour, expected) in [(0, -60.0), (6, 0.0), (12, 60.0), (18, 0.0), (24, -60.0)] {
            let report = controls
                .apply_file(&format!(r#"{{"sky.solar_time":{hour}}}"#))
                .expect("solar time parameter file");
            assert_eq!(report.problems, Vec::new());
            sky.sun_azimuth_degrees = 180.0;
            apply_solar_time(&controls, &mut sky);
            assert!((sky.sun_elevation_degrees - expected).abs() < 0.000_02);
            if hour == 6 {
                assert!((sky.sun_azimuth_degrees - 90.0).abs() < 0.000_02);
            } else if hour == 18 {
                assert!((sky.sun_azimuth_degrees - 270.0).abs() < 0.000_02);
            }
        }
        controls.set(manual, -5.0).expect("direct edit");
        sky.sun_elevation_degrees = controls.get(manual);
        apply_solar_time(&controls, &mut sky);
        assert_eq!(sky.sun_elevation_degrees.to_bits(), (-5.0_f32).to_bits());
    }

    #[test]
    fn quality_launch_value_names_a_preset_or_levels() {
        use thrum_water::quality::{Preset, Selection, Setting};
        assert_eq!(quality_from_query(""), Ok(Selection::default()));
        assert_eq!(
            quality_from_query("?quality=ultra"),
            Ok(Preset::Ultra.into())
        );
        assert_eq!(
            quality_from_variables(|name| (name == "THRUM_WATER_QUALITY").then(|| "Low".into())),
            Ok(Preset::Low.into())
        );
        let custom = quality_from_query("?quality=shafts%3D0%2Cfoam%3D1").expect("levels");
        assert_eq!(custom.level(Setting::Shafts), 0);
        assert_eq!(custom.level(Setting::Foam), 1);
        assert!(quality_from_query("?quality=extreme").is_err());
    }

    fn floating(query: &str) -> Floating {
        match Settings::from_query(query) {
            Settings::Floating(floating) => floating,
            other => panic!("{query} chose {other:?}"),
        }
    }

    #[test]
    fn no_setting_opens_the_sea() {
        assert_eq!(Settings::from_query(""), Settings::OpenSea);
        assert_eq!(Settings::from_query("?island=storm"), Settings::OpenSea);
    }

    #[test]
    fn dive_location_is_shared_by_window_and_browser() {
        assert_eq!(
            Settings::from_query("?dive=calm"),
            Settings::Dive(Wind::Calm, DiveSite::Lake)
        );
        assert_eq!(
            Settings::from_query("?dive=trade&location=sea"),
            Settings::Dive(Wind::Trade, DiveSite::Sea)
        );
        assert_eq!(
            Settings::from_variables(|name| match name {
                "THRUM_WATER_DIVE" => Some("trade".into()),
                "THRUM_WATER_LOCATION" => Some("sea".into()),
                _ => None,
            }),
            Settings::Dive(Wind::Trade, DiveSite::Sea)
        );
        assert_eq!(
            Settings::from_query("?dive=trade&location=swash"),
            Settings::Dive(Wind::Trade, DiveSite::Swash)
        );
        assert_eq!(
            Settings::from_query("?dive=calm&location=lake-high-stage"),
            Settings::Dive(Wind::Calm, DiveSite::HighLake)
        );
        assert_eq!(
            Settings::from_query("?dive=breeze&location=lake-high-stage"),
            Settings::Dive(Wind::Breeze, DiveSite::HighLake)
        );
    }

    #[test]
    fn rain_yard_is_opt_in_on_both_hosts() {
        let yard = Settings::RainYard(Wind::Calm);
        assert_eq!(Settings::from_query("?rain=calm"), yard);
        assert_eq!(
            Settings::from_query("?rain=slanted-shelter"),
            Settings::SlantedShelter
        );
        assert_eq!(
            Settings::from_variables(|name| (name == "THRUM_WATER_RAIN").then(|| "calm".into())),
            yard
        );
        assert_eq!(Settings::from_query("?rain=0"), Settings::OpenSea);
    }

    #[test]
    fn island_and_beach() {
        let island = Settings::Island {
            wind: Wind::Trade,
            foam: false,
        };
        assert_eq!(Settings::from_query("?island=trade"), island);
        // The beach without foam falls through to the island preset.
        assert_eq!(Settings::from_query("?island=trade&location=beach"), island);
        // The beach with foam comes before every other scene, the wake among them.
        assert_eq!(
            Settings::from_query("?foam=gale&location=beach&wake=calm&island=trade"),
            Settings::Island {
                wind: Wind::Gale,
                foam: true
            }
        );
    }

    #[test]
    fn floating_reads_speed_heading_view_and_lake() {
        let plain = floating("?bodies=gale");
        assert_eq!(plain.wind, Wind::Gale);
        assert_eq!((plain.speed, plain.heading), (0.0, PI));
        assert!(!plain.lake && !plain.chase && plain.wake.is_none());
        let set = floating("?bodies=trade&speed=40&heading=beam&view=chase&location=lake");
        assert_eq!((set.speed, set.heading), (15.0, FRAC_PI_2));
        assert!(set.lake && set.chase);
        // A chase view alone keeps the default heading.
        assert_eq!(floating("?bodies=trade&view=chase").heading, PI);
        assert_eq!(floating("?bodies=calm&speed=fast").speed, 0.0);
    }

    #[test]
    fn wake_reads_its_demonstration() {
        let wake = floating("?wake=calm&view=shore&stone=1&wake-bodies=0&heading=beam")
            .wake
            .expect("wake route");
        assert_eq!(
            wake,
            Wake {
                view: WakeView::Shore,
                stone: true,
                body_capacity: Some(0),
                whitewater: false,
            }
        );
        assert_eq!(floating("?wake=calm&heading=beam").heading, FRAC_PI_2);
        // The stone is on only when it is `1`.
        assert!(!floating("?wake=calm&stone=true").wake.expect("wake").stone);
        assert!(!floating("?wake=calm&stone=0").wake.expect("wake").stone);
    }

    #[test]
    fn foam_away_from_the_beach_is_the_wake_route_with_whitewater() {
        let sea = floating("?foam=gale&view=vista");
        assert_eq!(sea.wind, Wind::Gale);
        let wake = sea.wake.expect("wake route");
        assert!(wake.whitewater);
        assert_eq!(wake.view, WakeView::Vista);
        assert_eq!(wake.demo(true).whitewater, WhitewaterDemo::Cooked);
        assert_eq!(wake.demo(false).whitewater, WhitewaterDemo::Procedural);
        // An explicit wake wind comes before the foam's.
        let both = floating("?foam=gale&wake=calm");
        assert_eq!(both.wind, Wind::Calm);
        assert!(both.wake.expect("wake").whitewater);
        assert_eq!(
            floating("?wake=calm")
                .wake
                .expect("wake")
                .demo(true)
                .whitewater,
            WhitewaterDemo::Off
        );
    }

    #[test]
    fn an_unknown_wake_wind_shadows_the_bodies() {
        // The window took the first named route and only then interpreted it.
        assert_eq!(
            Settings::from_query("?wake=unknown&bodies=gale&island=calm"),
            Settings::Island {
                wind: Wind::Calm,
                foam: false
            }
        );
    }

    #[test]
    fn both_hosts_offer_five_winds_for_sea_and_lake_views() {
        for (name, wind) in [
            ("calm", Wind::Calm),
            ("breeze", Wind::Breeze),
            ("trade", Wind::Trade),
            ("strong", Wind::Strong),
            ("gale", Wind::Gale),
        ] {
            assert_eq!(
                Settings::from_query(&format!("?optics={name}")),
                Settings::OpticsSea(wind)
            );
            assert_eq!(
                Settings::from_query(&format!("?channel={name}")),
                Settings::Channel(wind)
            );
            assert_eq!(
                Settings::from_variables(|key| (key == "THRUM_WATER_OPTICS").then(|| name.into())),
                Settings::OpticsSea(wind)
            );
            assert_eq!(
                Settings::from_variables(|key| (key == "THRUM_WATER_CHANNEL").then(|| name.into())),
                Settings::Channel(wind)
            );
        }
    }
}
