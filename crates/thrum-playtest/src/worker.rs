use std::io::{self, BufRead as _, Write as _};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    FailureKind, InfrastructureFailure, PlaytestError, Scenario, TrialOutcome, TrialStatus,
};

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct WorkerRequest<S, P> {
    pub(crate) id: usize,
    pub(crate) scenario: Scenario<S, P>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct WorkerResponse<M> {
    pub(crate) id: usize,
    pub(crate) status: TrialStatus<M>,
}

/// Game-implemented runner executed inside a headless worker process.
///
/// Each call to [`TrialRunner::run_trial`] must start from a fresh game state so
/// scenarios run in any order and on any worker count produce identical results.
pub trait TrialRunner {
    /// Initial state carried by each scenario.
    type Start: Serialize + DeserializeOwned;
    /// Input plan or player specification carried by each scenario.
    type Input: Serialize + DeserializeOwned;
    /// Game-defined metrics returned for a completed trial.
    type Metrics: Serialize + DeserializeOwned;
    /// Error returned when a scenario cannot be initialized or stepped.
    type Error: std::fmt::Display;

    /// Execute one scenario to its stop condition or tick limit.
    ///
    /// # Errors
    /// Returns an error if the game refused to start, apply settings, or step.
    fn run_trial(
        &mut self,
        scenario: &Scenario<Self::Start, Self::Input>,
    ) -> Result<TrialOutcome<Self::Metrics>, Self::Error>;
}

/// Serve trial requests over standard input and output until standard input closes.
///
/// # Errors
/// Returns [`PlaytestError`] if reading stdin, writing stdout, or decoding a request fails.
pub fn run_worker_stdio<R: TrialRunner>(runner: &mut R) -> Result<(), PlaytestError> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = io::BufWriter::new(stdout.lock());
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line)?;
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let request: WorkerRequest<R::Start, R::Input> = serde_json::from_str(trimmed)?;
        let status = match runner.run_trial(&request.scenario) {
            Ok(outcome) => TrialStatus::Outcome(outcome),
            Err(error) => TrialStatus::InfrastructureFailure(InfrastructureFailure {
                kind: FailureKind::WorkerError,
                detail: error.to_string(),
            }),
        };
        let response = WorkerResponse {
            id: request.id,
            status,
        };
        serde_json::to_writer(&mut writer, &response)?;
        writer.write_all(b"\n")?;
        writer.flush()?;
    }

    Ok(())
}
