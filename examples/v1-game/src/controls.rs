//! The V1 demo's typed controls. One declaration serves the macOS panel, the browser page
//! and parameter files, with the same keys, labels and units everywhere.
//!
//! The model only records what a person or file asked for. The game applies those edits
//! through its checked host setters ([`GameControls::take_edits`]) and writes back what the
//! host actually shows ([`GameControls::observe`]), so the clock advancing or a key press
//! never fights a pending panel edit.

use std::f32::consts::{PI, TAU};

use thrum_controls::{ControlError, ControlId, Controls, Display, Kind, Readout, Slider, Toggle};
use thrum_render::synthetic::DisplayOverlay;

use crate::environment::DayCycle;

mod clouds;
mod forest;
mod rain;
use clouds::CloudControls;
pub use clouds::CloudEdits;
use forest::ForestControls;
pub use forest::{
    ForestEdits, RATE_CHOICES, WEATHER_CHOICES, parse_rate, parse_weather, rate_name,
};
use rain::RainControls;
pub use rain::RainEdits;

/// Steepest camera pitch the demo offers, in whole degrees so every view's slider has
/// integer stops. The host itself admits up to ±0.6 rad.
const PITCH_LIMIT_DEGREES: f32 = 34.0;

/// Edits made since the game last applied the controls. `None` leaves that value alone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ControlEdits {
    /// Selected solar time as a day fraction (midnight 0, noon 0.5).
    pub time_of_day: Option<f32>,
    /// Camera pitch in radians.
    pub camera_pitch: Option<f32>,
    /// Camera yaw in radians.
    pub camera_yaw: Option<f32>,
    /// The person's pause preference.
    pub paused: Option<bool>,
    /// Whether exposure zones replace the tone-mapped scene.
    pub exposure_zones: Option<bool>,
    /// Whether motion replaces the tone-mapped scene.
    pub motion_view: Option<bool>,
    /// Changes to authoritative weather and its diagnostic view.
    pub clouds: CloudEdits,
    /// Changes to the selected rain and drying rates.
    pub rain: RainEdits,
    /// Changes to the forest weather, solar hour, hold and rate authority.
    pub forest: ForestEdits,
    /// Point grid and usable area reported by the platform shell.
    #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
    pub interface_output: Option<thrum_app::OutputMetrics>,
    /// Exercise every value in the status cost proof.
    #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
    pub status_cost: bool,
}

impl ControlEdits {
    /// Whether anything needs applying.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The display overlay the exposure-zones edit selects, if it changed.
    #[must_use]
    pub fn display_overlay(&self) -> Option<DisplayOverlay> {
        if self.motion_view == Some(true) {
            return Some(DisplayOverlay::Motion);
        }
        if self.motion_view == Some(false) && self.exposure_zones.is_none() {
            return Some(DisplayOverlay::Off);
        }
        self.exposure_zones.map(|on| {
            if on {
                DisplayOverlay::ExposureZones
            } else {
                DisplayOverlay::Off
            }
        })
    }
}

#[derive(Clone, Copy)]
struct Stops {
    min: f32,
    max: f32,
    step: f32,
    display: Display,
}

/// The demo's controls and the bookkeeping that keeps edits and observations apart.
pub struct GameControls {
    model: Controls,
    solar_time: Slider,
    yaw: Slider,
    pitch: Slider,
    paused: Toggle,
    exposure_zones: Toggle,
    motion_view: Toggle,
    sun_elevation: Readout,
    clouds: Option<CloudControls>,
    rain: Option<RainControls>,
    forest: Option<ForestControls>,
    /// Per input control: the model revision last applied to or observed from the game.
    /// A control whose revision is newer holds a pending edit.
    settled: [u64; 6],
    /// Solar time the Sun elevation readout was computed for.
    sun_for: f32,
}

impl GameControls {
    /// Declare the demo's controls at their defaults: noon, level camera, running world.
    ///
    /// # Errors
    /// Returns a declaration refusal; the keys and ranges here are fixed, so none is expected.
    pub fn new() -> Result<Self, ControlError> {
        Self::with_clouds(None, false)
    }

    /// Declare the same controls as the panel and page for the selected cloud capabilities.
    /// # Errors
    /// Returns a control declaration refusal, including an invalid starting value.
    pub fn with_clouds(
        weather: Option<thrum_cloud_model::Parameters>,
        sky: bool,
    ) -> Result<Self, ControlError> {
        Self::with_cloud_ground(weather, sky, None)
    }

    /// Declare controls for the interactive forest environment proving ground:
    /// weather preset, solar hour, hold and time-lapse rate bound to the single
    /// `ForestDay` world authority.
    ///
    /// # Errors
    /// Returns a control declaration refusal.
    pub fn for_forest() -> Result<Self, ControlError> {
        let mut model = Controls::new();
        let solar_time = model
            .slider("sky.solar_time", "Solar time", 0.0..=1.0)
            .default(16.0 / 24.0)
            // 0.01 h, matching the browser page stop.
            .step(1.0 / 2400.0)
            .display(Display::clock())
            .add()?;
        let sun_elevation =
            model.readout("sky.sun_elevation", "Sun elevation", Display::degrees())?;
        let forest = ForestControls::declare(&mut model)?;
        let one_degree = 1.0_f32.to_radians();
        let yaw = model
            .slider("camera.yaw", "Look around", -PI..=PI)
            .default(0.0)
            .step(0.05_f32.to_radians())
            .display(Display::degrees())
            .add()?;
        let pitch_limit = PITCH_LIMIT_DEGREES.to_radians();
        let pitch = model
            .slider("camera.pitch", "Look up/down", -pitch_limit..=pitch_limit)
            .default(0.0)
            .step(one_degree)
            .display(Display::degrees())
            .add()?;
        let paused = model.toggle("world.paused", "Pause world", false)?;
        let exposure_zones = model.toggle("display.exposure_zones", "Exposure zones", false)?;
        let motion_view = model.toggle("display.motion", "Motion view", false)?;
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        thrum_app::profile::declare(&mut model)?;
        let mut controls = Self {
            model,
            solar_time,
            yaw,
            pitch,
            paused,
            exposure_zones,
            motion_view,
            sun_elevation,
            clouds: None,
            rain: None,
            forest: Some(forest),
            settled: [0; 6],
            sun_for: f32::NAN,
        };
        controls.show_sun(16.0 / 24.0);
        controls.settle_all();
        Ok(controls)
    }

    /// Declare game controls with the targets of a Ground selection, when present.
    /// # Errors
    /// Refuses invalid initial control values.
    pub fn with_cloud_ground(
        weather: Option<thrum_cloud_model::Parameters>,
        sky: bool,
        ground: Option<crate::clouds::GroundTargets>,
    ) -> Result<Self, ControlError> {
        let mut model = Controls::new();
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        thrum_app::profile::declare(&mut model)?;
        let solar_time = model
            .slider("sky.solar_time", "Solar time", 0.0..=1.0)
            .default(0.5)
            // 0.01 h, the stop the browser page has always used.
            .step(1.0 / 2400.0)
            .display(Display::clock())
            .add()?;
        let one_degree = 1.0_f32.to_radians();
        let yaw = model
            .slider("camera.yaw", "Look around", -PI..=PI)
            .default(0.0)
            .step(0.05_f32.to_radians())
            .display(Display::degrees())
            .add()?;
        let pitch_limit = PITCH_LIMIT_DEGREES.to_radians();
        let pitch = model
            .slider("camera.pitch", "Look up/down", -pitch_limit..=pitch_limit)
            .default(0.0)
            .step(one_degree)
            .display(Display::degrees())
            .add()?;
        let paused = model.toggle("world.paused", "Pause world", false)?;
        let exposure_zones = model.toggle("display.exposure_zones", "Exposure zones", false)?;
        let motion_view = model.toggle("display.motion", "Motion view", false)?;
        let sun_elevation =
            model.readout("sky.sun_elevation", "Sun elevation", Display::degrees())?;
        let clouds = weather
            .map(|weather| CloudControls::declare(&mut model, weather, sky, ground))
            .transpose()?;
        let mut controls = Self {
            model,
            solar_time,
            yaw,
            pitch,
            paused,
            exposure_zones,
            motion_view,
            sun_elevation,
            clouds,
            rain: None,
            forest: None,
            settled: [0; 6],
            sun_for: f32::NAN,
        };
        controls.show_sun(0.5);
        controls.settle_all();
        Ok(controls)
    }

    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    pub(crate) fn with_rain(mut self, admitted: bool) -> Result<Self, ControlError> {
        if admitted {
            self.rain = Some(RainControls::declare(&mut self.model)?);
        }
        Ok(self)
    }

    /// The typed model that views build from and edit.
    #[must_use]
    pub fn model(&self) -> &Controls {
        &self.model
    }

    /// Mutable model for views applying a person's edits and for parameter files.
    pub fn model_mut(&mut self) -> &mut Controls {
        &mut self.model
    }

    /// Write back the camera orientation the game shows, as `[pitch, yaw]` radians, such
    /// as the one the scene authored. A pending edit is kept.
    pub fn observe_camera(&mut self, [pitch, yaw]: [f32; 2]) {
        self.observe_slider(1, self.yaw, yaw);
        self.observe_slider(2, self.pitch, pitch);
    }

    /// Write back the committed solar time and its Sun elevation. A pending edit is kept, and
    /// values within half a stop are ignored, so views update once per stop rather than
    /// once per tick.
    pub fn observe_time(&mut self, time_of_day: f32) {
        self.observe_slider(0, self.solar_time, time_of_day);
        self.show_sun(self.model.get(self.solar_time));
    }

    /// Write back the committed forest weather, hour, hold and rate from `ENVIRONMENT`'s
    /// published page once all submitted forest edits have committed and been extracted.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "normalized solar phase fits the f32 slider stop"
    )]
    pub fn observe_forest(&mut self, phase: thrum_cloud_model::DayPhase, ack_seq: u64) {
        if let Some(forest) = &mut self.forest {
            if !forest.can_observe(ack_seq) {
                return;
            }
            forest.observe(&mut self.model, phase);
        }
        self.observe_time(phase.sample(1.0) as f32);
    }

    /// Write back the pause preference the game holds. A pending edit is kept.
    pub fn observe_paused(&mut self, paused: bool) {
        if self.model.revision_of(self.paused.id()) <= self.settled[3] {
            self.model.set_flag(self.paused, paused);
            self.settled[3] = self.model.revision_of(self.paused.id());
        }
    }

    /// Edits a person or file made since the last call; each is reported once.
    pub fn take_edits(&mut self) -> ControlEdits {
        let mut edits = ControlEdits::default();
        let solar_edit = self
            .pending(0, self.solar_time.id())
            .then(|| self.model.get(self.solar_time));
        if self.forest.is_none() {
            edits.time_of_day = solar_edit;
        }
        if self.pending(1, self.yaw.id()) {
            edits.camera_yaw = Some(self.model.get(self.yaw));
        }
        if self.pending(2, self.pitch.id()) {
            edits.camera_pitch = Some(self.model.get(self.pitch));
        }
        if self.pending(3, self.paused.id()) {
            edits.paused = Some(self.model.is_on(self.paused));
        }
        let zones_changed = self.pending(4, self.exposure_zones.id());
        let motion_changed = self.pending(5, self.motion_view.id());
        if zones_changed || motion_changed {
            edits.exposure_zones = Some(self.model.is_on(self.exposure_zones));
            edits.motion_view = Some(self.model.is_on(self.motion_view));
        }
        if let Some(clouds) = &mut self.clouds {
            edits.clouds = clouds.take_edits(&self.model);
        }
        if let Some(rain) = &mut self.rain {
            edits.rain = rain.take_edits(&self.model);
        }
        if let Some(forest) = &mut self.forest {
            edits.forest = forest.take_edits(&self.model, solar_edit);
        }
        self.show_sun(self.model.get(self.solar_time));
        edits
    }

    /// Every current value as an edit, for replaying presentation state onto a
    /// replacement device.
    #[must_use]
    pub fn replay(&self) -> ControlEdits {
        ControlEdits {
            time_of_day: self
                .forest
                .is_none()
                .then(|| self.model.get(self.solar_time)),
            camera_pitch: Some(self.model.get(self.pitch)),
            camera_yaw: Some(self.model.get(self.yaw)),
            paused: None,
            exposure_zones: Some(self.model.is_on(self.exposure_zones)),
            motion_view: Some(self.model.is_on(self.motion_view)),
            clouds: self
                .clouds
                .as_ref()
                .map_or_else(CloudEdits::default, |clouds| clouds.replay),
            rain: self
                .rain
                .as_ref()
                .map_or_else(RainEdits::default, |rain| rain.replay(&self.model)),
            forest: ForestEdits::default(),
            #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
            interface_output: None,
            #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
            status_cost: false,
        }
    }

    /// Turn the camera by `radians`, wrapping around a full circle (the Q and E keys).
    pub fn turn(&mut self, radians: f32) {
        let yaw = (self.model.get(self.yaw) + radians + PI).rem_euclid(TAU) - PI;
        self.edit(self.yaw, yaw);
    }

    /// Tilt the camera by `radians`, stopping at the demo's pitch limit (the R and F keys).
    pub fn tilt(&mut self, radians: f32) {
        self.edit(self.pitch, self.model.get(self.pitch) + radians);
    }

    /// Move the selected solar time by `hours`, wrapping around midnight (the [ and ] keys).
    pub fn advance_hours(&mut self, hours: f32) {
        let time = (self.model.get(self.solar_time) + hours / 24.0).rem_euclid(1.0);
        self.edit(self.solar_time, time);
    }

    /// A key edit behaves like a panel edit: it lands on the slider's nearest stop, and a
    /// key held against a limit simply stays there.
    fn edit(&mut self, slider: Slider, engine: f32) {
        let Some(stops) = self.stops(slider) else {
            return;
        };
        let engine = engine.clamp(stops.min, stops.max);
        // `stops` only exists for a slider, so the edit always fits.
        drop(
            self.model
                .edit_display(slider.id(), stops.display.to_display(engine)),
        );
    }

    fn stops(&self, slider: Slider) -> Option<Stops> {
        match self.model.specs().get(slider.id().index())?.kind() {
            Kind::Slider {
                min,
                max,
                step,
                display,
            } => Some(Stops {
                min: *min,
                max: *max,
                step: *step,
                display: *display,
            }),
            _ => None,
        }
    }

    fn pending(&mut self, slot: usize, id: ControlId) -> bool {
        let revision = self.model.revision_of(id);
        if revision > self.settled[slot] {
            self.settled[slot] = revision;
            true
        } else {
            false
        }
    }

    /// Store an observed slider value unless an edit is pending. Values within half a stop
    /// of the model are left alone, so a running clock updates views once per stop, not
    /// once per tick. Returns whether the model changed.
    fn observe_slider(&mut self, slot: usize, slider: Slider, value: f32) -> bool {
        if self.model.revision_of(slider.id()) > self.settled[slot] {
            return false;
        }
        let Some(stops) = self.stops(slider) else {
            return false;
        };
        if !value.is_finite() || (value - self.model.get(slider)).abs() < stops.step * 0.5 {
            return false;
        }
        // The host can hold values just outside the demo's stops, such as a pitch the
        // scene authored; the model shows the nearest one it offers.
        let changed = self
            .model
            .set(slider, value.clamp(stops.min, stops.max))
            .unwrap_or(false);
        self.settled[slot] = self.model.revision_of(slider.id());
        changed
    }

    /// Publish the Sun elevation for the solar time the controls show, whether the clock or
    /// a person set it. Recomputed only when that time changes.
    fn show_sun(&mut self, time_of_day: f32) {
        if time_of_day.to_bits() == self.sun_for.to_bits() {
            return;
        }
        self.sun_for = time_of_day;
        let elevation = DayCycle::offset_for_time(0, time_of_day).map_or(0.0, |offset| {
            DayCycle::sample(0, 0.0, offset).toward_sun[1]
                .clamp(-1.0, 1.0)
                .asin()
        });
        self.model.show(self.sun_elevation, elevation);
    }

    fn settle_all(&mut self) {
        let ids = [
            self.solar_time.id(),
            self.yaw.id(),
            self.pitch.id(),
            self.paused.id(),
            self.exposure_zones.id(),
            self.motion_view.id(),
        ];
        for (slot, id) in ids.into_iter().enumerate() {
            self.settled[slot] = self.model.revision_of(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GameControls;

    #[test]
    fn edits_are_reported_once_and_observations_are_not_edits() {
        let mut controls = GameControls::new().expect("fixed declarations");
        assert!(controls.take_edits().is_empty());
        controls.observe_time(0.6);
        controls.observe_paused(false);
        assert!(controls.take_edits().is_empty(), "the clock is not an edit");
        let id = controls.model().find("sky.solar_time").expect("declared");
        controls.model_mut().edit_display(id, 18.48).unwrap();
        let edits = controls.take_edits();
        assert!((edits.time_of_day.expect("edited") - 18.48 / 24.0).abs() < 1e-6);
        assert!(controls.take_edits().is_empty());
    }

    #[test]
    fn yaw_slider_carries_subdegree_edits_and_keys_keep_their_turn() {
        let mut controls = GameControls::new().expect("fixed declarations");
        let id = controls.model().find("camera.yaw").expect("declared");
        controls
            .model_mut()
            .edit_display(id, 0.15)
            .expect("yaw slider edit");
        let yaw = controls.take_edits().camera_yaw.expect("slider edit");
        assert!((yaw.to_degrees() - 0.15).abs() < 0.001, "yaw={yaw}");

        controls.turn(5.0_f32.to_radians());
        let yaw = controls.take_edits().camera_yaw.expect("key edit");
        assert!((yaw.to_degrees() - 5.15).abs() < 0.001, "yaw={yaw}");
    }

    #[test]
    fn a_pending_edit_survives_an_observation() {
        let mut controls = GameControls::new().expect("fixed declarations");
        controls.turn(90.0_f32.to_radians());
        controls.observe_camera([0.0, 0.0]);
        let yaw = controls.take_edits().camera_yaw.expect("still pending");
        assert!((yaw - 90.0_f32.to_radians()).abs() < 1e-5);
    }

    #[test]
    fn keys_wrap_time_and_yaw_and_stop_pitch() {
        let mut controls = GameControls::new().expect("fixed declarations");
        controls.advance_hours(13.0);
        controls.turn(-190.0_f32.to_radians());
        for _ in 0..10 {
            controls.tilt(5.0_f32.to_radians());
        }
        let edits = controls.take_edits();
        assert!((edits.time_of_day.expect("time") - 1.0 / 24.0).abs() < 1e-5);
        assert!((edits.camera_yaw.expect("yaw") - 170.0_f32.to_radians()).abs() < 1e-4);
        assert!((edits.camera_pitch.expect("pitch") - 34.0_f32.to_radians()).abs() < 1e-5);
        assert_eq!(
            controls.model().clamped_edits(),
            0,
            "keys stay on the stops"
        );
    }

    #[test]
    fn sun_elevation_follows_the_observed_clock() {
        let mut controls = GameControls::new().expect("fixed declarations");
        let id = controls
            .model()
            .find("sky.sun_elevation")
            .expect("declared");
        assert_eq!(
            controls.model().formatted(id),
            "45°",
            "noon elevation at −45° latitude"
        );
        controls.observe_time(0.25);
        assert_eq!(controls.model().formatted(id), "0°", "sunrise");
        let time = controls.model().find("sky.solar_time").expect("declared");
        controls.model_mut().edit_display(time, 12.0).unwrap();
        let edits = controls.take_edits();
        assert_eq!(
            controls.model().formatted(id),
            "45°",
            "an edit updates it at once"
        );
        assert!(edits.time_of_day.is_some());
        controls.model_mut().edit_display(time, 12.0).unwrap();
        controls.observe_time(0.25);
        assert_eq!(
            controls.model().formatted(id),
            "45°",
            "a person's pending edit is what the readout describes"
        );
    }

    #[test]
    fn the_example_parameter_file_applies_cleanly_and_typos_are_explained() {
        let mut controls = GameControls::new().expect("fixed declarations");
        let example = include_str!("../params/sunset.params.json");
        let report = controls
            .model_mut()
            .apply_file(example)
            .expect("a JSON object");
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        let edits = controls.take_edits();
        assert!(edits.time_of_day.is_some() && edits.camera_yaw.is_some());
        let report = controls
            .model_mut()
            .apply_file(r#"{"camera.yw": 10, "camera.pitch": 80}"#)
            .expect("a JSON object");
        let messages: Vec<String> = report.problems.iter().map(ToString::to_string).collect();
        assert!(messages[0].contains("outside -34–34"), "{}", messages[0]);
        assert!(
            messages[1].contains("did you mean \"camera.yaw\""),
            "{}",
            messages[1]
        );
    }

    #[test]
    fn forest_controls_issue_typed_edits_without_local_clock_and_keep_hold_on_hour_reload() {
        let mut controls = GameControls::for_forest().expect("forest declarations");
        let weather_id = controls
            .model()
            .find("environment.weather")
            .expect("weather");
        let hold_id = controls
            .model()
            .find("environment.hold_time")
            .expect("hold");
        let rate_id = controls
            .model()
            .find("environment.time_rate")
            .expect("rate");
        let hour_id = controls.model().find("sky.solar_time").expect("solar time");

        assert_eq!(
            controls.model().specs()[weather_id.index()].choices(),
            Some(super::WEATHER_CHOICES)
        );
        assert_eq!(
            controls.model().specs()[rate_id.index()].choices(),
            Some(super::RATE_CHOICES)
        );

        // Select rain, hold sunset, and accelerate rate.
        controls
            .model_mut()
            .edit_value(weather_id, thrum_controls::Value::Text("rain".into()))
            .expect("rain");
        controls
            .model_mut()
            .edit_value(hold_id, thrum_controls::Value::Flag(true))
            .expect("hold");
        controls
            .model_mut()
            .edit_value(rate_id, thrum_controls::Value::Text("fastest".into()))
            .expect("fastest");
        controls
            .model_mut()
            .edit_display(hour_id, 18.0)
            .expect("sunset");
        let edits = controls.take_edits();
        assert!(
            edits.time_of_day.is_none(),
            "forest hour edits must not write a host-local day clock"
        );
        assert_eq!(
            edits.forest.weather,
            Some(thrum_cloud_model::WeatherSelection::Rain)
        );
        assert_eq!(edits.forest.hold, Some(true));
        assert_eq!(edits.forest.rate, Some(thrum_cloud_model::DayRate::Fastest));
        assert!((edits.forest.jump_hour.expect("jump") - 0.75).abs() < 1e-6);
        assert_eq!(edits.forest.seq, 1);

        // Reload a parameter file containing only the hour at 06:00: hold, weather and rate stay untouched.
        let report = controls
            .model_mut()
            .apply_file(r#"{"sky.solar_time": 6.0}"#)
            .expect("valid json");
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        let reload = controls.take_edits();
        assert!(reload.time_of_day.is_none());
        assert!((reload.forest.jump_hour.expect("dawn jump") - 0.25).abs() < 1e-6);
        assert!(reload.forest.hold.is_none(), "hour reload keeps time held");
        assert!(reload.forest.weather.is_none());
        assert!(reload.forest.rate.is_none());
        assert_eq!(reload.forest.seq, 2);

        // Coalesce rapid slider drags at the tick boundary.
        let mut merged = edits.forest;
        merged.merge(reload.forest);
        assert!((merged.jump_hour.expect("latest jump") - 0.25).abs() < 1e-6);
        assert_eq!(merged.hold, Some(true));
        assert_eq!(merged.seq, 2);
    }

    #[test]
    fn forest_readback_suppresses_stale_pages_and_syncs_after_commit() {
        use thrum_cloud_model::{
            DayChange, DayEdit, DayRate, ForestDay, Parameters, State, WeatherSelection,
        };

        let mut controls = GameControls::for_forest().expect("forest declarations");
        let initial_state = State::new(
            Parameters {
                coverage: 0.0,
                kind: 0.66,
                wind: [2.0, 0.0],
                time_scale: 1.0,
                tower: None,
            },
            0.7,
            0,
        )
        .expect("state");
        let mut day = ForestDay::new(initial_state, 16.0 / 24.0).expect("day");
        let stale_phase = day.phase();

        let weather_id = controls
            .model()
            .find("environment.weather")
            .expect("weather");
        let hold_id = controls
            .model()
            .find("environment.hold_time")
            .expect("hold");
        let rate_id = controls
            .model()
            .find("environment.time_rate")
            .expect("rate");
        let hour_id = controls.model().find("sky.solar_time").expect("solar time");

        controls
            .model_mut()
            .edit_value(weather_id, thrum_controls::Value::Text("overcast".into()))
            .expect("overcast");
        controls
            .model_mut()
            .edit_value(hold_id, thrum_controls::Value::Flag(true))
            .expect("hold");
        controls
            .model_mut()
            .edit_value(rate_id, thrum_controls::Value::Text("time-lapse".into()))
            .expect("time-lapse");
        controls
            .model_mut()
            .edit_display(hour_id, 6.0)
            .expect("dawn");
        let edits = controls.take_edits();
        assert_eq!(edits.forest.seq, 1);

        // Before the world tick commits, stale readback (ack_seq = 0) must not snap controls back.
        controls.observe_forest(stale_phase, 0);
        assert_eq!(controls.model().formatted(weather_id), "overcast");
        assert_eq!(controls.model().formatted(hour_id), "06:00");

        // Commit the exact typed edits on tick 1.
        let mut day_edits = Vec::new();
        if let Some(w) = edits.forest.weather {
            day_edits.push(DayEdit {
                tick: 1,
                change: DayChange::Weather(w),
            });
        }
        if let Some(h) = edits.forest.jump_hour {
            day_edits.push(DayEdit {
                tick: 1,
                change: DayChange::Jump(h),
            });
        }
        if let Some(held) = edits.forest.hold {
            day_edits.push(DayEdit {
                tick: 1,
                change: DayChange::Hold(held),
            });
        }
        if let Some(rate) = edits.forest.rate {
            day_edits.push(DayEdit {
                tick: 1,
                change: DayChange::Rate(rate),
            });
        }
        day.step(1, 1.0 / 60.0, &day_edits, None, |_| 0.0)
            .expect("step");
        let committed = day.phase();
        assert_eq!(committed.weather(), WeatherSelection::Overcast);
        assert!(committed.held());
        assert_eq!(committed.rate(), DayRate::TimeLapse);
        assert!((committed.sample(1.0) - 0.25).abs() < 1e-6);

        // Once ack_seq reaches 1, observe_forest syncs from the committed page.
        controls.observe_forest(committed, 1);
        assert_eq!(controls.model().formatted(weather_id), "overcast");
        assert_eq!(controls.model().formatted(hour_id), "06:00");
        assert!(controls.take_edits().is_empty());
    }
}
