//! How long each part of starting a game took, for the reply that reports it.
//!
//! Parts can overlap: the rules check and the game's build run together. The engine's part is
//! inside those two.

use std::{
    sync::{Mutex, PoisonError},
    time::Instant,
};

use serde_json::{Map, Value, json};

static TAKEN: Mutex<Vec<(&str, f64)>> = Mutex::new(Vec::new());

pub(crate) fn time<T>(stage: &'static str, run: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let result = run();
    let taken = started.elapsed().as_secs_f64() * 1000.0;
    let mut stages = TAKEN.lock().unwrap_or_else(PoisonError::into_inner);
    stages.push((stage, taken));
    result
}

/// The parts since the last call, in milliseconds. A part that ran more than once is added up.
pub(crate) fn taken() -> Value {
    let stages = std::mem::take(&mut *TAKEN.lock().unwrap_or_else(PoisonError::into_inner));
    let mut total = Map::new();
    for (stage, taken) in stages {
        let before = total.get(stage).and_then(Value::as_f64).unwrap_or(0.0);
        total.insert(stage.to_owned(), json!(before + taken));
    }
    total.into()
}
