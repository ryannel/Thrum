//! Physical inputs to the Point survey. All are fixed when the inlet
//! spectrum and bed are prepared. The camera has no way to change them.
use std::f64::consts::PI;

/// Reef environment. Slopes are rise over run, distances are metres.
/// Positive approach sends the swell toward increasing alongshore z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reef {
    pub(super) height: f64,
    pub(super) period: f64,
    pub(super) direction: f64,
    pub(super) depth: f64,
    pub(super) slope: f64,
    pub(super) wind: f64,
}

impl Default for Reef {
    fn default() -> Self {
        Self {
            height: 5.88,
            period: 8.6,
            direction: 2.4,
            depth: 3.5,
            slope: 0.22,
            wind: 5.4,
        }
    }
}

impl Reef {
    pub(crate) fn read(get: impl Fn((&str, &str)) -> Option<String>) -> Self {
        let field = |key| get(key).map(|s| s.parse::<f64>().unwrap_or(f64::NAN));
        let base = Self::default();
        Self {
            height: field(("swell-height", "THRUM_WATER_SWELL_HEIGHT")).unwrap_or(base.height),
            period: field(("swell-period", "THRUM_WATER_SWELL_PERIOD")).unwrap_or(base.period),
            direction: field(("swell-angle", "THRUM_WATER_SWELL_ANGLE"))
                .map_or(base.direction, |degrees| PI - degrees.to_radians()),
            depth: field(("shelf-depth", "THRUM_WATER_SHELF_DEPTH")).unwrap_or(base.depth),
            slope: field(("reef-slope", "THRUM_WATER_REEF_SLOPE")).unwrap_or(base.slope),
            wind: field(("wind-speed", "THRUM_WATER_WIND_SPEED")).unwrap_or(base.wind),
        }
    }

    pub(super) fn validate(self) -> Result<(), &'static str> {
        if !self.height.is_finite() || self.height <= 0.0 {
            return Err("positive significant swell height in metres required");
        }
        if !self.period.is_finite() || self.period <= 0.0 {
            return Err("positive swell period in seconds required");
        }
        if (self.direction - PI).abs() >= PI * 0.5 || !self.direction.is_finite() {
            return Err("swell angle must lie strictly between -90 and 90 degrees");
        }
        if !(0.0..=9.0).contains(&self.depth) || self.depth == 0.0 {
            return Err("submerged reef shelf must lie within the nine metre deep inlet");
        }
        if !self.slope.is_finite() || self.slope < 0.0 {
            return Err("nonnegative reef slope required");
        }
        if !self.wind.is_finite() || self.wind < 0.0 {
            return Err("nonnegative wind speed in metres per second required");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        settings::Settings,
        shore::{Site, bed, incoming, reef_section},
    };

    fn configured(query: &str) -> Site {
        let Settings::Walk { site, .. } = Settings::from_query(query) else {
            panic!("missing walk")
        };
        site
    }
    #[test]
    fn reef_inputs_use_physical_units_on_native_and_web() {
        let topic = "?walk=reef&swell-height=2.2&swell-angle=-35&swell-period=7.8&wind-speed=3&shelf-depth=5&reef-slope=0.16";
        let from_url = configured(topic);
        let from_env = Settings::from_variables(|key| {
            match key {
                "THRUM_WATER_WALK" => Some("reef"),
                "THRUM_WATER_SWELL_HEIGHT" => Some("2.2"),
                "THRUM_WATER_SWELL_ANGLE" => Some("-35"),
                "THRUM_WATER_SWELL_PERIOD" => Some("7.8"),
                "THRUM_WATER_WIND_SPEED" => Some("3"),
                "THRUM_WATER_SHELF_DEPTH" => Some("5"),
                "THRUM_WATER_REEF_SLOPE" => Some("0.16"),
                _ => None,
            }
            .map(str::to_owned)
        });
        assert_eq!(Settings::from_query(topic), from_env);
        let wind = bed::forcing(from_url);
        let packet = incoming(&wind).unwrap().long[0];
        assert!((packet.amplitude * 8.0_f64.sqrt() - 2.2).abs() < 1.0e-12);
        assert!(packet.wave_vector[1] < 0.0);
        let survey = bed::terrain(from_url).unwrap();
        assert_eq!(survey.height([34.0, 0.0]), Some(-5.0));
        assert_eq!(survey.height([62.0, 0.0]), Some(-6.4));
        let (_, _, [width, height]) = survey.lattice();
        let rows = survey.heights().chunks_exact(width);
        for (outer, inner) in [(0, 1), (height - 1, height - 2)] {
            let edge = rows.clone().nth(outer).unwrap();
            let next = rows.clone().nth(inner).unwrap();
            assert!(edge.iter().all(|&h| (h + 9.).abs() < 1e-10));
            assert!(next.iter().all(|&h| (h + 9.).abs() < 0.3));
        }
        assert!(survey.height([-10., 50.]).unwrap() > 0.);
        for query in [
            "?walk=reef&swell-angle=90",
            "?walk=reef&shelf-depth=NaN",
            "?walk=reef&swell-period=storm",
        ] {
            let Site::Reef(condition) = configured(query) else {
                panic!("missing reef")
            };
            assert!(condition.validate().is_err());
        }
    }

    #[test]
    fn only_a_contact_inside_the_survey_can_launch_a_jet() {
        // A deeper shelf and a smaller wave both reach the end of the
        // measured section without a strike. Neither should throw water
        // from the far absorber or overturn the observation camera.
        for (query, inside) in [
            ("", true),
            ("&swell-height=2.94", false),
            ("&shelf-depth=9", false),
        ] {
            let site = configured(&format!("?walk=reef{query}"));
            let spectrum = incoming(&bed::forcing(site)).unwrap();
            let survey = bed::terrain(site).unwrap();
            let section = reef_section(&survey, &spectrum).unwrap();
            let run = section.breaker().unwrap();
            assert_eq!(run.strike().is_some(), inside);
            assert_eq!(run.venting().any(|q| q[0] > 0.), inside);
        }
    }
}
