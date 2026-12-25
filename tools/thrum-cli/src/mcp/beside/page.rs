//! *Play beside* on the tools page's Review tab: a kept turn goes on under the rules as they are
//! now, beside itself.
//!
//! The page asks for the games and the steps, and reads what is there to show. A build may take
//! minutes, so the work has a thread of its own.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread::JoinHandle,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use super::super::Session;
use crate::{ProcessEnvironment, Result, command_table::CommandTable, review};

type Vars = Arc<[(OsString, OsString)]>;

/// The two games that the page started, or none yet.
pub(crate) struct Stage {
    game: PathBuf,
    vars: Vars,
    shown: Arc<Mutex<Shown>>,
    worker: Option<(mpsc::Sender<Value>, JoinHandle<()>)>,
}

#[derive(Default)]
struct Shown {
    /// Asks that are not done.
    waiting: usize,
    /// Changes with every picture, so that the page fetches each one once.
    picture: u64,
    png: Vec<u8>,
    answer: Value,
}

impl Drop for Stage {
    fn drop(&mut self) {
        if let Some((asks, worker)) = self.worker.take() {
            // The games end with the thread that holds them.
            drop(asks);
            drop(worker.join());
        }
    }
}

fn locked(shown: &Mutex<Shown>) -> std::sync::MutexGuard<'_, Shown> {
    shown.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Stage {
    pub(crate) fn new(game: &Path, vars: &Vars) -> Self {
        Self {
            game: game.to_owned(),
            vars: Arc::clone(vars),
            shown: Arc::default(),
            worker: None,
        }
    }

    pub(crate) fn game(&self) -> &Path {
        &self.game
    }

    /// Do one of `{"take": id}`, `{"step": ticks}`, `{"again": true}` and `{"stop": true}`, after
    /// what was asked before it.
    pub(crate) fn ask(&mut self, ask: Value) {
        let (asks, _) = self.worker.get_or_insert_with(|| {
            let (asks, asked) = mpsc::channel();
            let (game, vars) = (self.game.clone(), Arc::clone(&self.vars));
            let shown = Arc::clone(&self.shown);
            let worker = std::thread::spawn(move || work(&game, &vars, &asked, &shown));
            (asks, worker)
        });
        let mut shown = locked(&self.shown);
        shown.waiting += 1;
        if ask.get("take").is_some() {
            // Nothing of the games before it is this turn's.
            (shown.png, shown.answer) = Default::default();
        }
        drop(shown);
        if asks.send(ask).is_err() {
            locked(&self.shown).waiting -= 1;
        }
    }

    /// Answer a GET: what both games are doing, or their last joined picture.
    pub(crate) fn get(&self, path: &str) -> Option<(&'static str, Vec<u8>)> {
        let shown = locked(&self.shown);
        let path = path.strip_prefix("/review/beside")?;
        if path.is_empty() {
            let state = json!({
                "working": shown.waiting > 0,
                "picture": if shown.png.is_empty() { 0 } else { shown.picture },
                "answer": shown.answer,
            });
            return Some(("application/json", state.to_string().into_bytes()));
        }
        let number: u64 = path.strip_prefix("/picture/")?.parse().ok()?;
        (number == shown.picture && !shown.png.is_empty()).then(|| ("image/png", shown.png.clone()))
    }
}

fn work(game: &Path, vars: &Vars, asked: &mpsc::Receiver<Value>, shown: &Mutex<Shown>) {
    let environment = ProcessEnvironment::from_vars(vars.iter().cloned());
    let table = CommandTable::default_table().expect("the tool runs with this table");
    let mut session = Session::new(&table, game, &environment);
    // The game that the page belongs to keeps its files in the usual place.
    session.apart = Some("review");
    while let Ok(ask) = asked.recv() {
        let answer = run(&mut session, &ask)
            .and_then(|mut answer| {
                let png = answer["result"]
                    .as_object_mut()
                    .and_then(|picture| picture.remove("png"));
                let png = png.as_ref().and_then(Value::as_str).unwrap_or_default();
                Ok((STANDARD.decode(png)?, answer))
            })
            .and_then(|(png, answer)| match answer.get("error") {
                Some(error) => Err(super::said(error).into()),
                None => Ok((png, answer)),
            });
        let mut shown = locked(shown);
        shown.waiting -= 1;
        match answer {
            Ok((png, answer)) => {
                if !png.is_empty() {
                    shown.picture += 1;
                }
                shown.png = png;
                shown.answer = answer;
            }
            // What stood there still does.
            Err(why) => shown.answer["error"] = why.to_string().into(),
        }
    }
}

fn run(session: &mut Session<'_>, ask: &Value) -> Result<Value> {
    if let Some(id) = ask["take"].as_str() {
        session.close_running();
        let (_, take) = review::named_take(session.game, id)?;
        // What the turn was made to look at is what the two are compared by.
        let mut watch: Vec<Value> = Vec::new();
        for reading in &take.readings {
            if !watch.contains(&reading.query) && watch.len() < 4 {
                watch.push(reading.query.clone());
            }
        }
        let watch: Vec<_> = watch.iter().map(super::asked).collect();
        session.start(json!({"beside": {"take": id}, "watch": watch}))?;
    } else if ask["stop"] == true {
        session.close_running();
        return Ok(json!({}));
    } else if session.running.is_none() {
        return Err("choose *Play beside* on a turn first".into());
    } else if ask["again"] == true {
        let receipt = session.call_sides("reload", json!({}))?;
        if receipt.get("error").is_some() {
            return Ok(receipt);
        }
    }
    let ticks = ask["step"].as_u64().unwrap_or(0).min(60);
    session.call_sides("picture", json!({"step": ticks}))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn the_page_hears_why_a_turn_cannot_be_played() {
        let scratch = thrum_test_support::Scratch::new("review-beside");
        let mut stage = Stage::new(&scratch.join(""), &Vars::default());
        let state = |stage: &Stage| -> Value {
            let (_, body) = stage.get("/review/beside").expect("its state");
            serde_json::from_slice(&body).expect("JSON")
        };
        assert_eq!(state(&stage)["working"], false);
        for (ask, says) in [
            (json!({"step": 1}), "on a turn first"),
            (json!({"take": "ab".repeat(32)}), "abab"),
        ] {
            stage.ask(ask);
            let asked = Instant::now();
            while state(&stage)["working"] == true {
                assert!(asked.elapsed() < Duration::from_secs(5), "an answer");
                std::thread::sleep(Duration::from_millis(1));
            }
            let why = state(&stage)["answer"]["error"].to_string();
            assert!(why.contains(says), "{why}");
        }
        assert!(stage.get("/review/beside/picture/0").is_none());
        assert!(stage.get("/review/takes").is_none());
    }
}
