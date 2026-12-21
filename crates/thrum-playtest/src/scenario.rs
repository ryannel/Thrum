use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

use crate::PlaytestError;

/// A game setting value carried by a scenario without rebuilding the game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ParameterValue {
    /// A numeric setting value.
    Number(f64),
    /// A boolean toggle setting value.
    Toggle(bool),
    /// A signed integer setting value.
    Integer(i64),
    /// A text setting value.
    Text(String),
}

impl fmt::Display for ParameterValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(value) => write!(f, "{value}"),
            Self::Toggle(value) => write!(f, "{value}"),
            Self::Integer(value) => write!(f, "{value}"),
            Self::Text(value) => write!(f, "{value}"),
        }
    }
}

impl From<f64> for ParameterValue {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl From<f32> for ParameterValue {
    fn from(value: f32) -> Self {
        Self::Number(f64::from(value))
    }
}

impl From<bool> for ParameterValue {
    fn from(value: bool) -> Self {
        Self::Toggle(value)
    }
}

impl From<i64> for ParameterValue {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}

impl From<String> for ParameterValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

/// When a trial ends: at the game's own stop condition, at a tick limit, or whichever comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopCondition {
    /// Maximum number of ticks a worker may step for this trial.
    pub max_ticks: u64,
    /// Whether the game's own stop condition may end the trial before `max_ticks`.
    pub stop_on_game_condition: bool,
}

impl StopCondition {
    /// Stop only when `max_ticks` ticks have been stepped.
    pub const fn ticks(max_ticks: u64) -> Self {
        Self {
            max_ticks,
            stop_on_game_condition: false,
        }
    }

    /// Stop at the game's own stop condition or `max_ticks`, whichever comes first.
    pub const fn until_game_stop_or(max_ticks: u64) -> Self {
        Self {
            max_ticks,
            stop_on_game_condition: true,
        }
    }
}

/// Everything that decides one headless trial of a game.
///
/// The scenario carries the game's rule-set identity, deterministic seed, start state,
/// input plan or player configuration, shared setting values and stop condition.
/// Results are keyed by the scenario so execution order and worker count cannot alter them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scenario<S, P> {
    /// Stable rule-set identity for the game build.
    pub rule_set: String,
    /// Deterministic seed supplied to the game's rules.
    pub seed: u64,
    /// Initial world or course state loaded before tick 1.
    pub start: S,
    /// Planned actions or player configuration for the trial.
    pub input: P,
    /// Shared setting values keyed by setting name.
    pub parameters: BTreeMap<String, ParameterValue>,
    /// Stop condition for the trial.
    pub stop: StopCondition,
}

impl<S, P> Scenario<S, P> {
    /// Construct a scenario with no parameter overrides.
    pub fn new(
        rule_set: impl Into<String>,
        seed: u64,
        start: S,
        input: P,
        stop: StopCondition,
    ) -> Self {
        Self {
            rule_set: rule_set.into(),
            seed,
            start,
            input,
            parameters: BTreeMap::new(),
            stop,
        }
    }

    /// Insert or replace a named parameter value.
    #[must_use]
    pub fn with_parameter(
        mut self,
        name: impl Into<String>,
        value: impl Into<ParameterValue>,
    ) -> Self {
        self.parameters.insert(name.into(), value.into());
        self
    }

    /// Look up a numeric parameter value by name.
    pub fn number_parameter(&self, name: &str) -> Option<f64> {
        match self.parameters.get(name) {
            Some(ParameterValue::Number(value)) => Some(*value),
            _ => None,
        }
    }

    /// Look up a boolean toggle parameter value by name.
    pub fn toggle_parameter(&self, name: &str) -> Option<bool> {
        match self.parameters.get(name) {
            Some(ParameterValue::Toggle(value)) => Some(*value),
            _ => None,
        }
    }

    /// Canonical serialized key that uniquely identifies this scenario.
    ///
    /// # Errors
    /// Returns [`PlaytestError::Codec`] if the scenario cannot be serialized.
    pub fn canonical_key(&self) -> Result<String, PlaytestError>
    where
        S: Serialize,
        P: Serialize,
    {
        Ok(serde_json::to_string(self)?)
    }
}
