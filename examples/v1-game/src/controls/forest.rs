use thrum_cloud_model::{DayPhase, DayRate, WeatherSelection};
use thrum_controls::{ControlError, Controls, Text, Toggle};

/// Public weather choices, matching [`WeatherSelection::name`].
pub const WEATHER_CHOICES: &[&str] = &["clear", "overcast", "low-mist", "fog", "rain"];

/// Public day-rate choices for the forest's solar day and cloud evolution.
pub const RATE_CHOICES: &[&str] = &["ordinary", "time-lapse", "fastest"];

/// Typed environment edits targeting the single `ForestDay` world authority.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForestEdits {
    /// Requested public weather preset.
    pub weather: Option<WeatherSelection>,
    /// Direct solar hour jump as a normalized day fraction in `[0, 1)`.
    pub jump_hour: Option<f64>,
    /// Hold or release the solar clock while world ticks continue.
    pub hold: Option<bool>,
    /// Requested solar and cloud evolution rate preset.
    pub rate: Option<DayRate>,
    /// Monotonic edit sequence number used to suppress stale readback before commit.
    pub seq: u64,
}

impl ForestEdits {
    /// Whether no environment edit is pending.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.weather.is_none()
            && self.jump_hour.is_none()
            && self.hold.is_none()
            && self.rate.is_none()
    }

    /// Coalesce a newer batch of edits onto this pending batch.
    pub fn merge(&mut self, newer: Self) {
        if newer.weather.is_some() {
            self.weather = newer.weather;
        }
        if newer.jump_hour.is_some() {
            self.jump_hour = newer.jump_hour;
        }
        if newer.hold.is_some() {
            self.hold = newer.hold;
        }
        if newer.rate.is_some() {
            self.rate = newer.rate;
        }
        self.seq = self.seq.max(newer.seq);
    }
}

pub(super) struct ForestControls {
    weather: Text,
    hold_time: Toggle,
    time_rate: Text,
    settled: [u64; 3],
    edit_seq: u64,
}

impl ForestControls {
    pub(super) fn declare(model: &mut Controls) -> Result<Self, ControlError> {
        let weather = model.text_choices(
            "environment.weather",
            "Weather",
            WeatherSelection::Clear.name(),
            WEATHER_CHOICES,
        )?;
        let hold_time = model.toggle("environment.hold_time", "Hold time", false)?;
        let time_rate = model.text_choices(
            "environment.time_rate",
            "Time rate",
            rate_name(DayRate::Ordinary),
            RATE_CHOICES,
        )?;
        let settled = [
            model.revision_of(weather.id()),
            model.revision_of(hold_time.id()),
            model.revision_of(time_rate.id()),
        ];
        Ok(Self {
            weather,
            hold_time,
            time_rate,
            settled,
            edit_seq: 0,
        })
    }

    pub(super) fn take_edits(&mut self, model: &Controls, jump_hour: Option<f32>) -> ForestEdits {
        let weather = if model.revision_of(self.weather.id()) > self.settled[0] {
            self.settled[0] = model.revision_of(self.weather.id());
            parse_weather(model.text_of(self.weather))
        } else {
            None
        };
        let hold = if model.revision_of(self.hold_time.id()) > self.settled[1] {
            self.settled[1] = model.revision_of(self.hold_time.id());
            Some(model.is_on(self.hold_time))
        } else {
            None
        };
        let rate = if model.revision_of(self.time_rate.id()) > self.settled[2] {
            self.settled[2] = model.revision_of(self.time_rate.id());
            parse_rate(model.text_of(self.time_rate))
        } else {
            None
        };
        let jump_hour = jump_hour.and_then(|value| {
            let phase = f64::from(value);
            phase.is_finite().then(|| phase.rem_euclid(1.0))
        });
        let mut edits = ForestEdits {
            weather,
            jump_hour,
            hold,
            rate,
            seq: 0,
        };
        if !edits.is_empty() {
            self.edit_seq = self.edit_seq.saturating_add(1);
            edits.seq = self.edit_seq;
        }
        edits
    }

    pub(super) fn can_observe(&self, ack_seq: u64) -> bool {
        ack_seq >= self.edit_seq
    }

    pub(super) fn observe(&mut self, model: &mut Controls, phase: DayPhase) {
        if model.revision_of(self.weather.id()) <= self.settled[0] {
            let name = phase.weather().name();
            if model.text_of(self.weather) != name {
                drop(model.set_text(self.weather, name));
            }
            self.settled[0] = model.revision_of(self.weather.id());
        }
        if model.revision_of(self.hold_time.id()) <= self.settled[1] {
            if model.is_on(self.hold_time) != phase.held() {
                model.set_flag(self.hold_time, phase.held());
            }
            self.settled[1] = model.revision_of(self.hold_time.id());
        }
        if model.revision_of(self.time_rate.id()) <= self.settled[2] {
            let name = rate_name(phase.rate());
            if model.text_of(self.time_rate) != name {
                drop(model.set_text(self.time_rate, name));
            }
            self.settled[2] = model.revision_of(self.time_rate.id());
        }
    }
}

/// Canonical display name for a [`DayRate`].
#[must_use]
pub fn rate_name(rate: DayRate) -> &'static str {
    match rate {
        DayRate::Ordinary => "ordinary",
        DayRate::TimeLapse => "time-lapse",
        DayRate::Fastest => "fastest",
    }
}

/// Parse a [`WeatherSelection`] from its canonical control choice.
#[must_use]
pub fn parse_weather(name: &str) -> Option<WeatherSelection> {
    match name {
        "clear" => Some(WeatherSelection::Clear),
        "overcast" => Some(WeatherSelection::Overcast),
        "low-mist" => Some(WeatherSelection::LowMist),
        "fog" => Some(WeatherSelection::Fog),
        "rain" => Some(WeatherSelection::Rain),
        _ => None,
    }
}

/// Parse a [`DayRate`] from its canonical control choice.
#[must_use]
pub fn parse_rate(name: &str) -> Option<DayRate> {
    match name {
        "ordinary" => Some(DayRate::Ordinary),
        "time-lapse" => Some(DayRate::TimeLapse),
        "fastest" => Some(DayRate::Fastest),
        _ => None,
    }
}
