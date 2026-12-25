//! Running a search in the game's own worker program, and running it again where the game ends it.

use std::{
    io,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
};

use super::{Ask, Explored, Moment, Said, Skip};
use crate::{
    Runner, RunnerError,
    protocol::{FailureKind, MARK},
    runner::{last_words, lines},
};

/// How often a search is begun again to get past something that ends the program. A place that ends
/// it every time would otherwise be tried for ever.
const AGAIN: usize = 6;

impl Runner {
    /// Search the game as `ask` says. `heard` is told how far it is.
    ///
    /// A tick that never ends, or that ends the program, cannot be caught in it. The search is then
    /// played again up to that tick, which it repeats exactly, and goes on without it.
    ///
    /// # Errors
    /// The worker could not be started, the game ends it before there is anything to search, or the
    /// search cannot go on.
    pub fn search(&self, mut ask: Ask, heard: impl Fn(&Said)) -> Result<Explored, RunnerError> {
        loop {
            let mut searching = Searching::start(self, &ask)?;
            let (mut round, mut at) = ([0; 2], None::<Moment>);
            let (mut hung, mut hangs) = (None::<Moment>, None);
            for said in &searching.said {
                let said = said.map_err(RunnerError::Garbled)?;
                heard(&said);
                match said {
                    Said::Explored(mut explored) => {
                        explored.gave_up = ask.until.is_some();
                        return Ok(*explored);
                    }
                    Said::Round(attempts) => (round, at) = (attempts, None),
                    Said::At(moment) => at = Some(moment),
                    Said::Hung(moment) => hung = Some(moment),
                    // What the program itself gives up on, it would give up on again.
                    Said::Failed(why) => return Err(RunnerError::Failed(why)),
                    Said::Hangs(error) => hangs = Some(error),
                    Said::Far { .. } => {}
                }
            }
            let words = searching.end()?;
            let (how, broke, what) = match (hung, at) {
                (Some(hung), _) => {
                    let wait = ask.stuck_after;
                    let doing = if hung.drawing { "drawing" } else { "the tick" };
                    let late = format!("{doing} had not finished after {wait} seconds");
                    let what = match hangs {
                        Some(error) => format!("{error}\n{late}"),
                        None => late,
                    };
                    (FailureKind::Stuck, hung, what)
                }
                (None, Some(at)) => (FailureKind::Stopped, at, words),
                (None, None) if round[1] > round[0] && ask.slowly != Some(round) => {
                    // One of these ended the program. Which one shows when each is played alone.
                    ask.slowly = Some(round);
                    continue;
                }
                (None, None) => return Err(RunnerError::NoStart(words)),
            };
            let after = broke.after;
            let Some(attempt) = broke.attempt else {
                return Err(RunnerError::NoStart(format!("after {after} ticks: {what}")));
            };
            if ask.skip.len() >= 2 * AGAIN {
                return Err(RunnerError::NoStart(format!(
                    "it ended {} times. Mend this first: {what}",
                    ask.skip.len() + 1
                )));
            }
            ask.slowly = None;
            ask.skip.push(Skip {
                attempt,
                after,
                drawing: broke.drawing,
                how,
                what,
            });
            if ask.skip.len() >= AGAIN {
                // What was found up to here is still worth telling.
                ask.until = Some(ask.until.map_or(round[0], |until| until.min(round[0])));
            }
        }
    }
}

/// A worker program that searches.
struct Searching {
    child: Child,
    said: mpsc::Receiver<Result<Said, String>>,
    words: Option<thread::JoinHandle<std::collections::VecDeque<String>>>,
}

impl Searching {
    fn start(runner: &Runner, ask: &Ask) -> Result<Self, RunnerError> {
        let mut child = Command::new(&runner.program)
            .args([
                "explore",
                &serde_json::to_string(ask).map_err(io::Error::from)?,
            ])
            .envs(runner.environment.iter().map(|(name, value)| (name, value)))
            .current_dir(&runner.directory)
            // Open for as long as this program is there to hear the answer.
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let missing = || io::Error::other("a worker has no pipe");
        let output = child.stdout.take().ok_or_else(missing)?;
        let errors = child.stderr.take().ok_or_else(missing)?;
        let (say, said) = mpsc::channel();
        thread::spawn(move || {
            for line in lines(output) {
                if let Some(line) = line.strip_prefix(MARK) {
                    let read = serde_json::from_str(line).map_err(|_| line.to_owned());
                    if say.send(read).is_err() {
                        break;
                    }
                }
            }
        });
        Ok(Self {
            child,
            said,
            words: Some(thread::spawn(move || last_words(errors))),
        })
    }

    /// How the program ended, with the last it wrote.
    fn end(&mut self) -> io::Result<String> {
        let status = self.child.wait()?;
        let words = self.words.take().and_then(|words| words.join().ok());
        let words = words.map_or_else(String::new, |words| Vec::from(words).join("\n"));
        Ok(format!("the program ended with {status}\n{words}")
            .trim_end()
            .to_owned())
    }
}

impl Drop for Searching {
    fn drop(&mut self) {
        let _gone = self.child.kill();
        let _reaped = self.child.wait();
    }
}
