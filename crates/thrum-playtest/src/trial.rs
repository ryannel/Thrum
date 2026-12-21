use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{PlaytestError, Scenario};

/// Which boundary ended a completed trial.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopReason {
    /// The game's own stop condition ended play first.
    GameStop,
    /// The scenario's tick limit ended play first.
    TickLimit,
}

/// Completed result of running one scenario through the game's rules.
///
/// A run that reaches the tick limit without meeting its goal is still an outcome,
/// distinct from an infrastructure failure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrialOutcome<M> {
    /// Authoritative world digest after the final stepped tick.
    pub digest: u64,
    /// Number of ticks stepped before the trial stopped.
    pub ticks_run: u64,
    /// Whether the game's stop condition or the tick limit ended the trial.
    pub stop_reason: StopReason,
    /// Game-defined metrics recorded at the end of the trial.
    pub metrics: M,
}

/// Category of an infrastructure failure that prevented a trial from producing an outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FailureKind {
    /// The worker process exited or was killed before returning a result.
    WorkerExited,
    /// The worker process exceeded the per-trial timeout.
    TimedOut,
    /// The worker emitted unreadable protocol output.
    ProtocolError,
    /// The worker reported a runtime or setup error for the scenario.
    WorkerError,
}

/// Infrastructure failure for a scenario. Supplies no digest or game metrics.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfrastructureFailure {
    /// Category of the failure.
    pub kind: FailureKind,
    /// Human-readable description of what happened.
    pub detail: String,
}

/// Outcome or infrastructure failure for a single trial, kept strictly apart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TrialStatus<M> {
    /// The trial ran to completion and produced game metrics.
    Outcome(TrialOutcome<M>),
    /// Infrastructure failed; no outcome or metrics exist for this trial.
    InfrastructureFailure(InfrastructureFailure),
}

impl<M> TrialStatus<M> {
    /// Borrow the outcome if the trial completed normally.
    pub const fn outcome(&self) -> Option<&TrialOutcome<M>> {
        match self {
            Self::Outcome(outcome) => Some(outcome),
            Self::InfrastructureFailure(_) => None,
        }
    }

    /// Borrow the infrastructure failure if the worker failed.
    pub const fn failure(&self) -> Option<&InfrastructureFailure> {
        match self {
            Self::Outcome(_) => None,
            Self::InfrastructureFailure(failure) => Some(failure),
        }
    }
}

/// Result of one scenario, pairing the scenario with either its outcome or its infrastructure failure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrialResult<S, P, M> {
    /// The scenario that was executed.
    pub scenario: Scenario<S, P>,
    /// Either a completed outcome or an infrastructure failure.
    pub status: TrialStatus<M>,
}

/// Results of a batch of scenarios, preserving each result keyed by its scenario.
#[derive(Clone, Debug, PartialEq)]
pub struct BatchResults<S, P, M> {
    results: Vec<TrialResult<S, P, M>>,
    by_key: BTreeMap<String, usize>,
}

impl<S, P, M> BatchResults<S, P, M> {
    /// Construct batch results from per-scenario entries.
    ///
    /// # Errors
    /// Returns [`PlaytestError::Codec`] if a scenario cannot be serialized for keying.
    pub(crate) fn from_results(results: Vec<TrialResult<S, P, M>>) -> Result<Self, PlaytestError>
    where
        S: Serialize,
        P: Serialize,
    {
        let mut by_key = BTreeMap::new();
        for (index, entry) in results.iter().enumerate() {
            by_key.insert(entry.scenario.canonical_key()?, index);
        }
        Ok(Self { results, by_key })
    }

    /// All trial results in the order the caller requested them.
    pub fn as_slice(&self) -> &[TrialResult<S, P, M>] {
        &self.results
    }

    /// Consume the batch and return all trial results in request order.
    pub fn into_results(self) -> Vec<TrialResult<S, P, M>> {
        self.results
    }

    /// Look up the result for a specific scenario regardless of execution order.
    ///
    /// # Errors
    /// Returns [`PlaytestError::Codec`] if `scenario` cannot be serialized for lookup.
    pub fn get(
        &self,
        scenario: &Scenario<S, P>,
    ) -> Result<Option<&TrialResult<S, P, M>>, PlaytestError>
    where
        S: Serialize,
        P: Serialize,
    {
        let key = scenario.canonical_key()?;
        Ok(self.by_key.get(&key).map(|&index| &self.results[index]))
    }

    /// Iterate over completed trial outcomes only.
    pub fn outcomes(&self) -> impl Iterator<Item = (&Scenario<S, P>, &TrialOutcome<M>)> {
        self.results.iter().filter_map(|entry| {
            entry
                .status
                .outcome()
                .map(|outcome| (&entry.scenario, outcome))
        })
    }

    /// Iterate over infrastructure failures only.
    pub fn failures(&self) -> impl Iterator<Item = (&Scenario<S, P>, &InfrastructureFailure)> {
        self.results.iter().filter_map(|entry| {
            entry
                .status
                .failure()
                .map(|failure| (&entry.scenario, failure))
        })
    }

    /// Number of completed trial outcomes.
    pub fn outcome_count(&self) -> usize {
        self.outcomes().count()
    }

    /// Number of infrastructure failures.
    pub fn failure_count(&self) -> usize {
        self.failures().count()
    }
}
