//! The paired timing exchange: the messages a program answers so its frames can be timed in turns
//! with another program's.
//!
//! One JSON object per line. The driver writes [`Request`]s to the program's standard input, and
//! the program answers each with one [`Reply`] on its standard output, after [`REPLY_PREFIX`].
//! Other output is the program's own and is ignored. [`serve`] is the program's side, and
//! [`Player`] the driver's. `docs/PAIRED-TIMING.md` describes the exchange for a program that does
//! not use this crate.

use std::{
    ffi::OsString,
    fmt,
    io::{self, BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::Frame;

/// Starts every reply, so a program may print anything else on other lines.
pub const REPLY_PREFIX: &str = "paired-timing ";

/// What the driver asks of a program.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Load everything the walk draws, settle on its first frame, and answer
    /// [`Reply::Prepared`]. Sent once, first.
    Prepare(Prepare),
    /// Draw this frame of the walk, wait until the GPU has finished with it, and answer
    /// [`Reply::Finished`]. Frames come in rising order from zero.
    Draw(u32),
    /// Exit successfully, without an answer.
    Stop,
}

/// How the walk is to be drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prepare {
    /// The walk's name.
    pub walk: String,
    /// Output size in pixels.
    pub output: [u32; 2],
    /// Drawn size as a percentage of the output on each axis.
    pub scale_percent: u32,
    /// The Sun's hour, 0 to 24, or the walk's own when absent.
    #[serde(default)]
    pub sun_hour: Option<f32>,
}

/// What a program answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    /// Ready to draw frame zero.
    Prepared(Prepared),
    /// The GPU has finished with this frame, and nothing else is in flight.
    Finished(Frame),
    /// The program cannot go on, and why.
    Failed(String),
}

/// What a prepared program says about itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prepared {
    /// Frames on the walk. The driver draws all of them in each launch.
    pub frames: u32,
    /// Settings in force, by the program's own names.
    #[serde(default)]
    pub settings: std::collections::BTreeMap<String, String>,
}

/// A program that can be timed in turns.
pub trait Program {
    /// Why it could not prepare or draw.
    type Error: fmt::Display;
    /// Load the walk and settle on its first frame.
    ///
    /// # Errors
    /// Anything that keeps the walk from being drawn as asked.
    fn prepare(&mut self, request: &Prepare) -> Result<Prepared, Self::Error>;
    /// Draw one frame and wait for the GPU to finish with it.
    ///
    /// # Errors
    /// A frame that was not drawn, or has no GPU time.
    fn draw(&mut self, frame: u32) -> Result<Frame, Self::Error>;
}

/// Answer the driver until it says stop or closes the pipe.
///
/// # Errors
/// A broken pipe or a message this version of the exchange does not know.
pub fn serve(
    program: &mut impl Program,
    input: impl BufRead,
    mut output: impl Write,
) -> io::Result<()> {
    for line in input.lines() {
        let request: Request = serde_json::from_str(&line?)?;
        let answer = match request {
            Request::Prepare(request) => program.prepare(&request).map(Reply::Prepared),
            Request::Draw(frame) => program.draw(frame).map(Reply::Finished),
            Request::Stop => return Ok(()),
        };
        let reply = answer.unwrap_or_else(|error| Reply::Failed(error.to_string()));
        let reply = serde_json::to_string(&reply)?;
        // One write, so a line another thread prints cannot land inside it.
        output.write_all(format!("{REPLY_PREFIX}{reply}\n").as_bytes())?;
        output.flush()?;
    }
    Ok(())
}

/// Why a program stopped being timed. Every message names the program.
#[derive(Debug)]
pub enum ExchangeError {
    /// The program could not be started or written to.
    Io {
        /// The program's name in the run.
        program: String,
        /// The failure.
        source: io::Error,
    },
    /// The program did not answer in time.
    Silent {
        /// The program's name in the run.
        program: String,
        /// What it was asked.
        asked: String,
        /// How long the driver waited.
        waited: Duration,
    },
    /// The program ended without answering.
    Ended {
        /// The program's name in the run.
        program: String,
        /// What it was asked.
        asked: String,
    },
    /// The program answered something other than what it was asked.
    WrongAnswer {
        /// The program's name in the run.
        program: String,
        /// What it was asked.
        asked: String,
        /// What it answered.
        answered: String,
    },
    /// The program said it could not go on.
    Failed {
        /// The program's name in the run.
        program: String,
        /// What it was asked.
        asked: String,
        /// The program's own reason.
        reason: String,
    },
}

impl fmt::Display for ExchangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { program, source } => write!(f, "`{program}` could not be run: {source}"),
            Self::Silent {
                program,
                asked,
                waited,
            } => write!(
                f,
                "`{program}` stopped answering: no reply to {asked} in {:.0} s",
                waited.as_secs_f64()
            ),
            Self::Ended { program, asked } => {
                write!(f, "`{program}` ended without answering {asked}")
            }
            Self::WrongAnswer {
                program,
                asked,
                answered,
            } => write!(f, "`{program}` answered {asked} with {answered}"),
            Self::Failed {
                program,
                asked,
                reason,
            } => write!(f, "`{program}` failed at {asked}: {reason}"),
        }
    }
}

impl std::error::Error for ExchangeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// A program to launch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Launcher {
    /// The version's name in the report.
    pub name: String,
    /// What the program was built from, for the report.
    pub build: String,
    /// The program and its arguments.
    pub command: Vec<OsString>,
    /// Folder it runs in.
    pub folder: PathBuf,
    /// Variables set on top of the driver's own.
    pub variables: std::collections::BTreeMap<String, String>,
}

/// A running program and the driver's end of its exchange. Dropping it ends the program.
pub struct Player {
    name: String,
    child: Child,
    requests: ChildStdin,
    replies: Receiver<String>,
    patience: Duration,
}

impl Player {
    /// Start the program. `name` is how errors name it, and `log` receives what it prints on
    /// standard error.
    ///
    /// # Errors
    /// The program cannot be started.
    pub fn launch(
        launcher: &Launcher,
        name: &str,
        log: Stdio,
        patience: Duration,
    ) -> Result<Self, ExchangeError> {
        let fault = |source| ExchangeError::Io {
            program: name.to_owned(),
            source,
        };
        let (program, arguments) = launcher
            .command
            .split_first()
            .ok_or_else(|| fault(io::Error::other("no command")))?;
        let mut child = Command::new(program)
            .args(arguments)
            .current_dir(&launcher.folder)
            .envs(&launcher.variables)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(log)
            .spawn()
            .map_err(fault)?;
        let missing = || fault(io::Error::other("no pipe to the program"));
        let requests = child.stdin.take().ok_or_else(missing)?;
        let output = child.stdout.take().ok_or_else(missing)?;
        let (send, replies) = channel();
        // Ends with the program, whose exit closes the pipe.
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some(reply) = line.strip_prefix(REPLY_PREFIX)
                    && send.send(reply.to_owned()).is_err()
                {
                    return;
                }
            }
        });
        Ok(Self {
            name: name.to_owned(),
            child,
            requests,
            replies,
            patience,
        })
    }

    /// The process, for reading its memory.
    #[must_use]
    pub fn process(&self) -> u32 {
        self.child.id()
    }

    /// Ask the program to prepare, without waiting, so two programs can load at once.
    ///
    /// # Errors
    /// The program has ended.
    pub fn ask_prepare(&mut self, request: &Prepare) -> Result<(), ExchangeError> {
        self.ask(&Request::Prepare(request.clone()))
    }

    /// Wait for the answer to [`Self::ask_prepare`].
    ///
    /// # Errors
    /// No answer in time, or the program's own failure.
    pub fn prepared(&mut self) -> Result<Prepared, ExchangeError> {
        match self.answer("prepare")? {
            Reply::Prepared(prepared) => Ok(prepared),
            other => Err(self.wrong("prepare", &other)),
        }
    }

    /// Change how long an answer may take, once the program has loaded.
    pub fn set_patience(&mut self, patience: Duration) {
        self.patience = patience;
    }

    /// Draw one frame. Returns once the program says the GPU has finished with it.
    ///
    /// # Errors
    /// No answer in time, the program's own failure, or an answer for another frame.
    pub fn draw(&mut self, frame: u32) -> Result<Frame, ExchangeError> {
        self.ask(&Request::Draw(frame))?;
        let asked = format!("frame {frame}");
        match self.answer(&asked)? {
            Reply::Finished(finished) if finished.frame == frame => Ok(finished),
            Reply::Finished(finished) => Err(ExchangeError::WrongAnswer {
                program: self.name.clone(),
                asked,
                answered: format!("frame {}", finished.frame),
            }),
            other => Err(self.wrong(&asked, &other)),
        }
    }

    /// Ask the program to stop and wait briefly for it to go. It is ended if it does not.
    pub fn stop(mut self) {
        if self.ask(&Request::Stop).is_ok() {
            // The reply channel closes when the program's output does.
            drop(self.replies.recv_timeout(Duration::from_secs(5)));
        }
    }

    fn ask(&mut self, request: &Request) -> Result<(), ExchangeError> {
        let fault = |source| ExchangeError::Io {
            program: self.name.clone(),
            source,
        };
        let line = serde_json::to_string(request).map_err(|error| fault(error.into()))?;
        writeln!(self.requests, "{line}")
            .and_then(|()| self.requests.flush())
            .map_err(fault)
    }

    fn answer(&self, asked: &str) -> Result<Reply, ExchangeError> {
        let program = || self.name.clone();
        let line = self
            .replies
            .recv_timeout(self.patience)
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => ExchangeError::Silent {
                    program: program(),
                    asked: asked.to_owned(),
                    waited: self.patience,
                },
                RecvTimeoutError::Disconnected => ExchangeError::Ended {
                    program: program(),
                    asked: asked.to_owned(),
                },
            })?;
        match serde_json::from_str(&line) {
            Ok(Reply::Failed(reason)) => Err(ExchangeError::Failed {
                program: program(),
                asked: asked.to_owned(),
                reason,
            }),
            Ok(reply) => Ok(reply),
            Err(error) => Err(ExchangeError::WrongAnswer {
                program: program(),
                asked: asked.to_owned(),
                answered: format!("a line the exchange does not know ({error}): {line}"),
            }),
        }
    }

    fn wrong(&self, asked: &str, reply: &Reply) -> ExchangeError {
        ExchangeError::WrongAnswer {
            program: self.name.clone(),
            asked: asked.to_owned(),
            answered: match reply {
                Reply::Prepared(_) => "prepared".to_owned(),
                Reply::Finished(finished) => format!("frame {}", finished.frame),
                Reply::Failed(reason) => reason.clone(),
            },
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Already gone after a clean stop; both calls then do nothing.
        drop(self.child.kill());
        drop(self.child.wait());
    }
}
