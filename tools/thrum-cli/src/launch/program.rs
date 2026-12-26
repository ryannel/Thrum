//! The running program of a Mac game, and what becomes of the session when a rule ends or hangs it.
//!
//! The program notes in a file what it is at ([`thrum_link::pulse`]), and keeps its run beside it.
//! A thread here reads the first. When a rule does not come back it tells every caller which one, and
//! after a while it ends the program and starts it again, which goes on from the last tick that worked
//! and waits there. A program that a rule ended starts again in the same way.

use std::{
    collections::VecDeque,
    io::{self, BufRead as _, BufReader, Read, Write as _},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use thrum_link::pulse::{self, Busy, HANGS, Kind};

use crate::{
    Result,
    fs::{self, Run as _},
    starts::{self, TOLD},
    tools_page::Bridge,
};

const LOOK: Duration = Duration::from_millis(40);
/// How long a rule takes before the program is started again without it.
const ENDS: Duration = Duration::from_secs(10);
/// The same for the first ticks, which make the world.
const MAKES: Duration = Duration::from_secs(60);
/// The most times that a program which ends by itself starts again within [`OFTEN`].
const AGAIN: usize = 4;
const OFTEN: Duration = Duration::from_secs(60);
/// The last lines of its standard error that a program's end is explained with.
const LAST_WORDS: usize = 12;

/// How a program ended.
#[derive(Clone, Debug)]
pub(crate) struct Ended {
    pub(crate) status: ExitStatus,
    /// What it was at, if that ended it.
    pub(crate) why: Option<String>,
}

impl std::fmt::Display for Ended {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.why {
            Some(why) => out.write_str(why),
            None => self.status.fmt(out),
        }
    }
}

/// The program of a game, for as long as its session lasts.
pub(super) struct Program {
    held: Arc<Mutex<Held>>,
    stop: Arc<AtomicBool>,
    watch: Option<thread::JoinHandle<()>>,
    bridge: Bridge,
}

struct Held {
    child: Child,
    /// Starts it again.
    command: Command,
    /// Where it keeps its run and the rule it is at.
    keep: PathBuf,
    /// Whether its run can go on in another program. One that plays a recording starts over.
    goes_on: bool,
    words: Arc<Mutex<VecDeque<String>>>,
    /// The rule it is at, and since when.
    at: Option<(Busy, Instant)>,
    /// When it started again since it last had new code or made a tick.
    again: VecDeque<Instant>,
    /// Whether it has stood at its last tick since it started. From then on its rules run only when
    /// somebody asks for a tick.
    stands: bool,
    /// The tick at which it ended last.
    ended_at: Option<u64>,
    /// How often it was started again.
    started: usize,
    /// It ended for good, and why.
    over: Option<Ended>,
}

impl Program {
    /// Start this program, and keep it going.
    pub(super) fn start(
        mut command: Command,
        keep: &Path,
        goes_on: bool,
        bridge: &Bridge,
    ) -> Result<Self> {
        fs::create_dir_all(keep)?;
        command
            .arg("--thrum-keep")
            .arg(keep)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let words = Arc::default();
        let child = started(&mut command, bridge, &words)?;
        let held = Arc::new(Mutex::new(Held {
            child,
            command,
            keep: keep.to_owned(),
            goes_on,
            words,
            at: None,
            again: VecDeque::new(),
            stands: false,
            ended_at: None,
            started: 0,
            over: None,
        }));
        bridge.watch_program(true);
        let stop = Arc::new(AtomicBool::new(false));
        let watch = thread::Builder::new().name("game watch".into()).spawn({
            let (held, stop, bridge) = (Arc::clone(&held), Arc::clone(&stop), bridge.clone());
            move || {
                while !stop.load(Ordering::Relaxed) {
                    lock(&held).look(&bridge);
                    bridge.show_waiting();
                    bridge.give_up();
                    thread::sleep(LOOK);
                }
            }
        })?;
        Ok(Self {
            held,
            stop,
            watch: Some(watch),
            bridge: bridge.clone(),
        })
    }

    /// How it ended, if it did for good, and why.
    pub(super) fn over(&self) -> Option<Ended> {
        lock(&self.held).over.clone()
    }

    /// How often it was started again.
    pub(super) fn started_again(&self) -> usize {
        lock(&self.held).started
    }

    /// The code that it runs from now on, should it start again.
    pub(super) fn runs(&self, library: &Path) {
        lock(&self.held)
            .command
            .env("THRUM_DEV_GAME_DYLIB", library);
    }

    /// Something was saved, which needs a program that listens. If a rule hangs it, start it again
    /// now, at the tick before that rule. How often it ended before the save counts no more.
    pub(super) fn free(&self) -> Result<bool> {
        let mut held = lock(&self.held);
        held.again.clear();
        let Some(fault) = self.bridge.hanging() else {
            return Ok(false);
        };
        held.end_and_go_on(&fault, &self.bridge)?;
        drop(held);
        self.connected()?;
        Ok(true)
    }

    /// Wait until it answers, or hear why it never will.
    pub(super) fn connected(&self) -> Result<()> {
        let start = Instant::now();
        while !self.bridge.ready() {
            if let Some(over) = self.over() {
                return Err(over.to_string().into());
            }
            if start.elapsed() > Duration::from_secs(30) {
                return Err("no dev link after the host restarted".into());
            }
            thread::sleep(Duration::from_millis(12));
        }
        Ok(())
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(watch) = self.watch.take() {
            let _ended = watch.join();
        }
        let held = &mut *lock(&self.held);
        let _stopped = held.child.kill();
        let _waited = held.child.wait();
        self.bridge.watch_program(false);
    }
}

fn lock(held: &Mutex<Held>) -> MutexGuard<'_, Held> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Start it, and hear what it writes.
fn started(
    command: &mut Command,
    bridge: &Bridge,
    words: &Arc<Mutex<VecDeque<String>>>,
) -> io::Result<Child> {
    let mut child = command.start()?;
    let output = child.stdout.take().map(|output| hear(output, bridge, None));
    let errors = child.stderr.take();
    let errors = errors.map(|errors| hear(errors, bridge, Some(Arc::clone(words))));
    output.transpose()?;
    errors.transpose()?;
    Ok(child)
}

/// Pass on each line until the program ends, which ends the thread.
fn hear(
    lines: impl Read + Send + 'static,
    bridge: &Bridge,
    words: Option<Arc<Mutex<VecDeque<String>>>>,
) -> io::Result<()> {
    let bridge = bridge.clone();
    let name = if words.is_some() {
        "game errors"
    } else {
        "game output"
    };
    let read = move || {
        let mut lines = BufReader::new(lines);
        let mut line = Vec::new();
        while lines
            .read_until(b'\n', &mut line)
            .is_ok_and(|read| read > 0)
        {
            let text = String::from_utf8_lossy(&line);
            let text = text.trim_end_matches(['\n', '\r']);
            if let Some(words) = &words {
                let mut words = words.lock().unwrap_or_else(PoisonError::into_inner);
                if words.len() == LAST_WORDS {
                    words.pop_front();
                }
                words.push_back(text.to_owned());
            }
            bridge.hear(text, words.is_none());
            line.clear();
        }
    };
    thread::Builder::new().name(name.into()).spawn(read)?;
    Ok(())
}

impl Held {
    fn look(&mut self, bridge: &Bridge) {
        if self.over.is_some() {
            return;
        }
        match self.child.try_wait() {
            Ok(None) => {
                self.stands |= bridge.ready();
                self.look_at_rule(bridge);
            }
            Ok(Some(status)) => self.ended(status, bridge),
            Err(_) => {}
        }
    }

    /// What it is at, or was when it ended.
    fn busy(&self) -> Option<Busy> {
        Busy::read(&fs::read(self.keep.join(pulse::FILE)).ok()?)
    }

    fn look_at_rule(&mut self, bridge: &Bridge) {
        let busy = self.busy();
        let now = busy.as_ref().map(|now| now.turn);
        if self.at.as_ref().is_none_or(|(at, _)| Some(at.turn) != now) {
            if let Some((busy, since)) = self.at.take()
                && since.elapsed() > TOLD
                && bridge.hanging().is_some()
            {
                let taken = since.elapsed().as_secs_f64();
                say(&format!("{busy}: came back after {taken:.1} s."));
                bridge.hangs(None);
            }
            self.at = busy.map(|busy| (busy, Instant::now()));
            return;
        }
        let Some((busy, since)) = self.at.clone() else {
            return;
        };
        let taking = since.elapsed();
        if taking < TOLD {
            return;
        }
        if bridge.hanging().is_none() {
            say(&busy.hangs(taking));
            bridge.hangs(Some((busy.clone(), since)));
        }
        let ends = if busy.tick < 3 { MAKES } else { ENDS };
        if taking > ends
            && let Some(fault) = bridge.hanging()
            && let Err(error) = self.end_and_go_on(&fault, bridge)
        {
            say(&format!("the game could not start again: {error}"));
        }
    }

    /// End a program that hangs, and go on from the tick before in another.
    fn end_and_go_on(&mut self, fault: &Value, bridge: &Bridge) -> Result<()> {
        self.child.kill()?;
        let status = self.child.wait()?;
        self.go_on(status, fault, bridge)
    }

    /// The program ended by itself.
    fn ended(&mut self, status: ExitStatus, bridge: &Bridge) {
        if status.success() {
            self.over = Some(Ended { status, why: None });
            return;
        }
        // What it wrote last may still be on its way through the pipe.
        thread::sleep(Duration::from_millis(30));
        let words = self.words.lock().unwrap_or_else(PoisonError::into_inner);
        let said = words.iter().map(String::as_str);
        let fault = match self.busy() {
            Some(busy) => {
                let error = starts::ended_in(&busy, status, said);
                json!({"error": error, "error_code": "T0307", "fault": busy.fault()})
            }
            None => json!({
                "error": format!(
                    "the game's program ended ({status}), and no rule was running. It said last: {}",
                    starts::last_said(said)
                ),
                "error_code": "no-answer",
            }),
        };
        drop(words);
        if let Err(error) = self.go_on(status, &fault, bridge) {
            say(&format!("the game could not start again: {error}"));
            let why = fault["error"].as_str().map(str::to_owned);
            self.over = Some(Ended { status, why });
        }
    }

    /// Start it again where its kept run ends, to wait there with this fault.
    fn go_on(&mut self, status: ExitStatus, fault: &Value, bridge: &Bridge) -> Result<()> {
        let why = fault["error"].as_str().unwrap_or_default().to_owned();
        self.at = None;
        let busy = self.busy();
        let tick = busy.as_ref().map(|busy| busy.tick);
        // It stood and waited, so somebody asked for the tick that ended it, or for one before the
        // picture that did.
        let asked = busy.is_some_and(|busy| busy.kind != Kind::Frame) || tick > self.ended_at;
        if std::mem::take(&mut self.stands) && asked {
            self.again.clear();
        }
        self.ended_at = tick;
        self.again.retain(|again| again.elapsed() < OFTEN);
        let run = self.keep.join("run.thrum-rec");
        let kept = self.goes_on && run.exists();
        if !kept || self.again.len() >= AGAIN {
            let mut fault = fault.clone();
            if kept {
                let times = self.again.len() + 1;
                fault["error"] = format!("{why} The program ended {times} times within a minute, so it was not started again. Correct this and start the game anew.").into();
            }
            bridge.failed(&fault);
            let why = fault["error"].as_str().map(str::to_owned);
            self.over = Some(Ended { status, why });
            return Ok(());
        }
        self.again.push_back(Instant::now());
        self.started += 1;
        let waits = if fault["error_code"] == HANGS {
            "Its program was ended and started again. The game waits at the tick before."
        } else {
            "Its program was started again. The game waits at the last tick that worked."
        };
        // A rule that hangs was named when it had hung for a moment.
        if fault["error_code"] != HANGS {
            say(&why);
        }
        say(&format!(
            "{waits} Save a correction, and it goes on from there."
        ));
        bridge.failed(fault);
        bridge.reset();
        fs::write(self.keep.join("stopped.json"), fault.to_string())?;
        let _gone = fs::remove_file(self.keep.join(pulse::FILE));
        self.words
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.child = started(&mut self.command, bridge, &self.words)?;
        Ok(())
    }
}

fn say(line: &str) {
    let _said = writeln!(io::stderr().lock(), "{line}");
}

#[cfg(test)]
mod tests {
    use thrum_link::pulse::Pulse;

    use super::*;

    /// A program in shell that first does this and then waits, which keeps a run of one line.
    fn program(name: &str, first: &str) -> (Program, Bridge, PathBuf) {
        let keep = std::env::temp_dir().join(format!("thrum-{name}-{}", std::process::id()));
        fs::create_dir_all(&keep).unwrap();
        fs::write(keep.join("run.thrum-rec"), "a run").unwrap();
        let mut command = Command::new("/bin/sh");
        command.args(["-c", &format!("{first}; exec sleep 60"), "game"]);
        let bridge = Bridge::default();
        (
            Program::start(command, &keep, true, &bridge).unwrap(),
            bridge,
            keep,
        )
    }

    fn until(what: impl Fn() -> bool) {
        let start = Instant::now();
        while !what() {
            assert!(start.elapsed() < Duration::from_secs(20), "it did not come");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_rule_that_hangs_is_told_to_everybody_and_its_program_starts_again() {
        let (program, bridge, keep) = program("hangs", "echo hello");
        let pulse = Pulse::in_file(&keep.join(pulse::FILE)).unwrap();
        pulse.begin("marsh::rules::fall_in", 30, Kind::Rule);
        let start = Instant::now();
        until(|| bridge.hanging().is_some());
        assert!(start.elapsed() >= TOLD);
        // It is told to a request, whether or not the game has a link.
        let ask = json!({"client": "mcp", "requests": [{"id": 4, "request": "status"}]});
        let told = bridge.poll(&ask).unwrap();
        assert_eq!(
            (&told[0]["id"], &told[0]["error_code"]),
            (&json!(4), &json!("T0318"))
        );
        assert_eq!(
            told[0]["fault"],
            json!({"rule": "marsh::rules::fall_in", "tick": 30})
        );
        let error = told[0]["error"].as_str().unwrap();
        assert!(
            error.starts_with(
                "T0318: rule marsh::rules::fall_in at tick 30: has not come back for 1."
            ),
            "{error}"
        );

        let before = lock(&program.held).child.id();
        let fault = bridge.hanging().unwrap();
        lock(&program.held).end_and_go_on(&fault, &bridge).unwrap();
        assert_ne!(lock(&program.held).child.id(), before);
        assert!(bridge.hanging().is_none() && program.over().is_none());
        let why = fs::read_to_string(keep.join("stopped.json")).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&why).unwrap()["fault"]["tick"],
            30
        );
        drop(program);
        fs::remove_dir_all(keep).unwrap();
    }

    #[test]
    fn a_program_that_a_rule_ends_starts_again_until_it_ends_too_often() {
        let falls = "echo 'thread main has overflowed its stack' >&2; exit 134";
        let (program, bridge, keep) = program("falls", falls);
        until(|| program.over().is_some());
        let ended = program.over().unwrap();
        assert_eq!(ended.status.code(), Some(134));
        assert_eq!(program.started_again(), AGAIN);
        assert!(
            ended
                .to_string()
                .contains("It said last: thread main has overflowed"),
            "{ended}"
        );
        assert!(ended.to_string().contains("ended 5 times within a minute"));
        // Nobody waits for a program that is over.
        let why = program.connected().unwrap_err().to_string();
        assert_eq!(why, ended.to_string());
        let log = json!({"client": "mcp", "requests": [{"id": 1, "request": "log"}]});
        let log = bridge.poll(&log).unwrap();
        let faults = log[0]["result"]["faults"].as_array().unwrap();
        assert_eq!(faults.len(), AGAIN + 1, "{faults:?}");
        drop(program);
        fs::remove_dir_all(keep).unwrap();
    }

    #[test]
    fn a_program_that_somebody_asked_for_the_tick_that_ends_it_starts_again_as_often_as_it_takes() {
        let (program, _, keep) = program("asked", "echo hello");
        let ends = |kind: Kind, tick: u64, stands: bool| {
            let mut held = lock(&program.held);
            let pulse = Pulse::in_file(&keep.join(pulse::FILE)).unwrap();
            pulse.begin("marsh::rules::fall_in", tick, kind);
            held.stands = stands;
            let fault = json!({"error": "T0318: it hangs", "error_code": HANGS});
            held.end_and_go_on(&fault, &program.bridge).unwrap();
            held.over.is_none()
        };
        // An agent steps into the same rule again and again, or draws after one tick more.
        assert!((0..2 * AGAIN).all(|_| ends(Kind::Rule, 31, true)));
        assert!((40..50).all(|tick| ends(Kind::Frame, tick, true)));
        // Every save begins anew, although no program ever came up in between.
        for _ in 0..2 * AGAIN {
            assert!(ends(Kind::Rule, 31, false));
            assert!(!program.free().unwrap());
        }
        // One that draws the same picture again ends by itself.
        assert!((0..AGAIN).all(|_| ends(Kind::Frame, 31, true)));
        assert!(!ends(Kind::Frame, 31, true));
        drop(program);
        fs::remove_dir_all(keep).unwrap();
    }
}
