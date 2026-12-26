use std::{
    collections::VecDeque,
    fmt,
    io::{self, BufRead, BufReader, Read, Write as _},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::protocol::{Answer, Failure, FailureKind, MARK, Play, Trial};

/// Plays that hang before the rest are left unplayed. Each costs the whole wait.
const MOST_STUCK: usize = 5;
/// Lines of a worker's error output kept for the play that ended it.
const LAST_WORDS: usize = 12;
/// How often, and how many times, to look whether a worker that closed its output has ended.
const MOMENT: Duration = Duration::from_millis(10);
const ENDING: usize = 200;

/// Why a set of plays could not be run at all. A play that breaks is a [`Trial`], not this.
#[derive(Debug)]
pub enum RunnerError {
    /// A worker could not be started or spoken to.
    Io(io::Error),
    /// A worker answered with something else than the protocol.
    Garbled(String),
    /// A worker ended before it was ready to play.
    NoStart(String),
    /// A search could not go on, for a reason of its own that is no fault of a tick.
    Failed(String),
    /// A worker was built from other rules than the playtest asked about.
    OtherRules {
        /// The rules asked about.
        expected: String,
        /// The rules the worker holds.
        found: String,
    },
}

impl fmt::Display for RunnerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "a playtest worker could not be used: {error}"),
            Self::Garbled(line) => write!(f, "a playtest worker answered with `{line}`"),
            Self::NoStart(why) => write!(f, "a playtest worker ended before it could play: {why}"),
            Self::Failed(why) => write!(f, "the search could not go on: {why}"),
            Self::OtherRules { expected, found } => write!(
                f,
                "a playtest worker holds the rule set {found}, and these plays are of {expected}"
            ),
        }
    }
}

impl std::error::Error for RunnerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for RunnerError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// What came of the plays, in the order asked for.
#[derive(Debug)]
pub struct Plays {
    /// Each play's trial. `None` is a play left out once too many had hung.
    pub trials: Vec<Option<Trial>>,
    /// What the game printed while it played.
    pub printed: Printed,
}

/// What a game printed with `println!`, which a playtest leaves out of its report.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Printed {
    /// How many lines.
    pub lines: usize,
    /// The first of them.
    pub first: Vec<String>,
}

/// The printed lines that a report shows.
const SHOWN: usize = 3;

/// Runs plays over a set of worker programs, each playing one at a time.
#[derive(Clone, Debug)]
pub struct Runner {
    /// The worker program.
    pub program: PathBuf,
    /// Its arguments.
    pub arguments: Vec<String>,
    /// Its environment beside this process's own.
    pub environment: Vec<(String, String)>,
    /// The folder it runs in.
    pub directory: PathBuf,
    /// Programs at once.
    pub workers: usize,
    /// How long a tick may take before its play is stopped as stuck. A worker says its tick every
    /// [`BEAT`](crate::protocol::BEAT), so less than
    /// [`SHORTEST_WAIT`](crate::protocol::SHORTEST_WAIT) stops plays that are going well.
    pub stuck_after: Duration,
    /// The rule set every worker must hold.
    pub rules: String,
}

impl Runner {
    /// Play every one of `plays`. `done` hears how many have finished.
    ///
    /// # Errors
    /// A worker could not be started, answered with something else, or holds other rules.
    pub fn run(&self, plays: &[Play], done: impl Fn(usize) + Sync) -> Result<Plays, RunnerError> {
        let next = AtomicUsize::new(0);
        let (finished, stuck) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let trials: Mutex<Vec<Option<Trial>>> = Mutex::new(vec![None; plays.len()]);
        let fatal: Mutex<Option<RunnerError>> = Mutex::new(None);
        let printed = Arc::default();
        thread::scope(|scope| {
            for _ in 0..self.workers.clamp(1, plays.len().max(1)) {
                scope.spawn(|| {
                    let mut worker = None;
                    loop {
                        if stuck.load(Ordering::Relaxed) >= MOST_STUCK || held(&fatal).is_some() {
                            break;
                        }
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(play) = plays.get(index) else { break };
                        match self.play(&mut worker, &printed, index, play) {
                            Ok(trial) => {
                                if trial
                                    .failure()
                                    .is_some_and(|f| f.kind == FailureKind::Stuck)
                                {
                                    stuck.fetch_add(1, Ordering::Relaxed);
                                }
                                held(&trials)[index] = Some(trial);
                                done(finished.fetch_add(1, Ordering::Relaxed) + 1);
                            }
                            Err(error) => {
                                held(&fatal).get_or_insert(error);
                                break;
                            }
                        }
                    }
                });
            }
        });
        if let Some(error) = fatal.into_inner().unwrap_or_else(PoisonError::into_inner) {
            return Err(error);
        }
        let trials = trials.into_inner().unwrap_or_else(PoisonError::into_inner);
        let printed = held(&printed).clone();
        Ok(Plays { trials, printed })
    }

    /// Give one play to the thread's worker, starting one if the last play ended it.
    fn play(
        &self,
        worker: &mut Option<Worker>,
        printed: &Arc<Mutex<Printed>>,
        index: usize,
        play: &Play,
    ) -> Result<Trial, RunnerError> {
        let running = match worker.take() {
            Some(running) => worker.insert(running),
            None => worker.insert(Worker::start(self, printed)?),
        };
        let mut line = serde_json::to_vec(&Play {
            id: index,
            ..play.clone()
        })
        .map_err(io::Error::from)?;
        line.push(b'\n');
        // A worker that ended says so when it is read, with its last words.
        let _ended = running.input.write_all(&line);
        let mut tick = 0;
        let mut hangs = None;
        let broken = loop {
            match running.answers.recv_timeout(self.stuck_after) {
                Ok(Ok(Answer::Played { id, trial })) if id == index => return Ok(trial),
                Ok(Ok(Answer::Tick { id, tick: at })) => {
                    // A worker tells its tick from a second thread, so one can come after the play
                    // it was of.
                    if id == index {
                        tick = at;
                    }
                }
                Ok(Ok(Answer::Hangs { id, error })) => {
                    if id == index {
                        hangs = Some(error);
                    }
                }
                Ok(Ok(answer)) => return Err(RunnerError::Garbled(format!("{answer:?}"))),
                Ok(Err(line)) => return Err(RunnerError::Garbled(line)),
                Err(RecvTimeoutError::Timeout) => {
                    let wait = self.stuck_after.as_secs_f64();
                    let what = if tick == 0 {
                        "the play had not started".to_owned()
                    } else {
                        format!("tick {tick} had not finished")
                    };
                    let mut told = format!("{what} after {wait} seconds");
                    if let Some(hangs) = hangs {
                        told = format!("{hangs}\n{told}");
                    }
                    break (FailureKind::Stuck, told);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    break (FailureKind::Stopped, String::new());
                }
            }
        };
        let (kind, mut message) = broken;
        let ended = worker.take();
        if kind == FailureKind::Stopped {
            message = ended.map_or_default(Worker::end);
        }
        let failure = Failure {
            kind,
            message,
            at: None,
            tick,
        };
        // What the world came to went with the worker. The tick before is the last it surely finished.
        Ok(Trial::failed(
            failure,
            tick.saturating_sub(1),
            String::new(),
        ))
    }
}

fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One running worker program.
struct Worker {
    child: Child,
    input: ChildStdin,
    /// The worker's answers, or a marked line that is not one.
    answers: mpsc::Receiver<Result<Answer, String>>,
    /// The worker's last error lines, once it has ended.
    words: Option<thread::JoinHandle<VecDeque<String>>>,
}

impl Worker {
    fn start(runner: &Runner, printed: &Arc<Mutex<Printed>>) -> Result<Self, RunnerError> {
        let mut child = Command::new(&runner.program)
            .args(&runner.arguments)
            .envs(runner.environment.iter().map(|(name, value)| (name, value)))
            .current_dir(&runner.directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let missing = || io::Error::other("a worker has no pipe");
        let input = child.stdin.take().ok_or_else(missing)?;
        let output = child.stdout.take().ok_or_else(missing)?;
        let errors = child.stderr.take().ok_or_else(missing)?;
        let (said, answers) = mpsc::channel();
        let printed = Arc::clone(printed);
        thread::spawn(move || {
            for line in lines(output) {
                let Some(answer) = line.strip_prefix(MARK) else {
                    // An answer begins on a line of its own, and may leave an empty one before it.
                    if line.is_empty() {
                        continue;
                    }
                    let mut printed = held(&printed);
                    printed.lines += 1;
                    if printed.first.len() < SHOWN {
                        printed.first.push(line);
                    }
                    continue;
                };
                if said
                    .send(serde_json::from_str(answer).map_err(|_| answer.to_owned()))
                    .is_err()
                {
                    break;
                }
            }
        });
        let words = thread::spawn(move || last_words(errors));
        let worker = Self {
            child,
            input,
            answers,
            words: Some(words),
        };
        match worker
            .answers
            .recv_timeout(runner.stuck_after.max(Duration::from_secs(30)))
        {
            Ok(Ok(Answer::Ready { rules })) if rules == runner.rules => Ok(worker),
            Ok(Ok(Answer::Ready { rules })) => {
                worker.end();
                Err(RunnerError::OtherRules {
                    expected: runner.rules.clone(),
                    found: rules,
                })
            }
            Ok(Ok(answer)) => Err(RunnerError::Garbled(format!("{answer:?}"))),
            Ok(Err(line)) => Err(RunnerError::Garbled(line)),
            Err(_) => Err(RunnerError::NoStart(worker.end())),
        }
    }

    /// Say how a program that ended did so, with the last of what it wrote, and stop one that has
    /// not. What a stopped program was writing is not waited for.
    fn end(mut self) -> String {
        for _ in 0..ENDING {
            match self.child.try_wait() {
                Ok(None) => thread::sleep(MOMENT),
                Ok(Some(status)) => {
                    let mut told = format!("the program ended with {status}");
                    let words = self.words.take().and_then(|words| words.join().ok());
                    for line in words.unwrap_or_default() {
                        told.push('\n');
                        told.push_str(&line);
                    }
                    return told;
                }
                Err(error) => return error.to_string(),
            }
        }
        "the program stopped answering".to_owned()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Closed input asks a worker to leave. One that is still in a tick is stopped.
        let _gone = self.child.kill();
        let _reaped = self.child.wait();
    }
}

/// The last lines of a stream.
pub(crate) fn last_words(stream: impl Read) -> VecDeque<String> {
    let mut last = VecDeque::new();
    for line in lines(stream) {
        if last.len() == LAST_WORDS {
            last.pop_front();
        }
        last.push_back(line);
    }
    last
}

/// A stream's lines, whatever bytes the game printed.
pub(crate) fn lines(stream: impl Read) -> impl Iterator<Item = String> {
    let mut reader = BufReader::new(stream);
    std::iter::from_fn(move || {
        let mut line = Vec::new();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(String::from_utf8_lossy(&line).trim_end().to_owned()),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{End, Settings};

    /// A worker written in shell: it says it holds rule set `r`, then runs `script` for each play
    /// it reads, with the play's line in `$play` and its number in `$id`.
    fn runner(script: &str, workers: usize) -> Runner {
        let program = format!(
            "say() {{ echo '{MARK}'\"$1\"; }}; say '{{\"ready\":{{\"rules\":\"r\"}}}}'; \
             while read -r play; do id=${{play#*\\\"id\\\":}}; id=${{id%%,*}}; {script}; done"
        );
        Runner {
            program: "/bin/sh".into(),
            arguments: vec!["-c".into(), program],
            environment: Vec::new(),
            directory: "/".into(),
            workers,
            stuck_after: Duration::from_millis(400),
            rules: "r".into(),
        }
    }

    const PLAYED: &str = r#"say "{\"played\":{\"id\":$id,\"trial\":{\"ticks\":$id,\"digest\":\"d\",\"end\":\"ended\",\"measures\":[]}}}""#;

    fn plays(count: usize) -> Vec<Play> {
        let play = |seed| Play {
            id: 0,
            scenario: "s".into(),
            seed,
            settings: Settings::new(),
            record: None,
        };
        (0..count as u64).map(play).collect()
    }

    #[test]
    fn plays_come_back_in_order_and_the_games_own_printing_is_passed_over() {
        let runner = runner(&format!("echo hello; {PLAYED}"), 3);
        let most = AtomicUsize::new(0);
        let found = runner
            .run(&plays(20), |done| {
                most.fetch_max(done, Ordering::Relaxed);
            })
            .unwrap();
        let ticks: Vec<_> = found
            .trials
            .iter()
            .map(|t| t.as_ref().unwrap().ticks)
            .collect();
        assert_eq!(ticks, (0..20).collect::<Vec<_>>());
        assert!(
            found
                .trials
                .iter()
                .flatten()
                .all(|trial| trial.end == End::Ended)
        );
        assert_eq!(most.into_inner(), 20);
    }

    #[test]
    fn a_tick_told_after_its_play_is_over_is_passed_over() {
        let late = r#"say "{\"tick\":{\"id\":$id,\"tick\":9}}""#;
        let script = format!("{PLAYED}; {late}");
        let trials = runner(&script, 1).run(&plays(10), |_| {}).unwrap().trials;
        let ended = trials.iter().flatten().filter(|t| t.end == End::Ended);
        assert_eq!(ended.count(), 10);
    }

    #[test]
    fn a_program_that_ends_or_hangs_costs_only_its_own_play() {
        let script = format!(
            r#"case $id in 1) echo "the hull gave way" >&2; exit 7;;
               2) say "{{\"tick\":{{\"id\":2,\"tick\":41}}}}"; sleep 5;; *) {PLAYED};; esac"#
        );
        let trials = runner(&script, 1).run(&plays(5), |_| {}).unwrap().trials;
        let failure = |index: usize| trials[index].as_ref().unwrap().failure().cloned();
        let stopped = failure(1).unwrap();
        assert_eq!(stopped.kind, FailureKind::Stopped);
        assert!(
            stopped.message.contains("exit status: 7"),
            "{}",
            stopped.message
        );
        assert!(
            stopped.message.contains("the hull gave way"),
            "{}",
            stopped.message
        );
        let stuck = failure(2).unwrap();
        assert_eq!((stuck.kind, stuck.tick), (FailureKind::Stuck, 41));
        assert!([0, 3, 4].map(failure).iter().all(Option::is_none));
    }

    #[test]
    fn a_game_that_always_hangs_is_given_up_on() {
        let trials = runner("exec sleep 5", 5)
            .run(&plays(40), |_| {})
            .unwrap()
            .trials;
        // Each worker finishes the play it is in when the last one is given up on.
        let tried = trials.iter().flatten().count();
        assert!(
            (MOST_STUCK..MOST_STUCK + 5).contains(&tried),
            "{tried} plays were tried"
        );
    }

    #[test]
    fn a_worker_with_other_rules_or_none_is_refused() {
        let mut other = runner("true", 2);
        other.rules = "q".into();
        assert!(matches!(
            other.run(&plays(3), |_| {}).unwrap_err(),
            RunnerError::OtherRules { expected, found } if expected == "q" && found == "r"
        ));
        let mut absent = runner("true", 1);
        absent.arguments = vec!["-c".into(), "echo 'no such scenario' >&2; exit 2".into()];
        let why = absent.run(&plays(1), |_| {}).unwrap_err().to_string();
        assert!(
            why.contains("no such scenario") && why.contains("status: 2"),
            "{why}"
        );
    }
}
