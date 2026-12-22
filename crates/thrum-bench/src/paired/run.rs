//! Taking the turns: launches of two versions, mixed with launches of the first version against a
//! copy of itself, until the copy shows what the run can resolve or the time runs out.

use std::{
    fmt, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use super::{
    Finding, Launch, PairedError, Turns, compare,
    exchange::{ExchangeError, Launcher, Player, Prepare, Prepared},
};

/// What to time, and for how long.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// The first version, which the other is held against, and the second.
    pub versions: [Launcher; 2],
    /// The walk both draw.
    pub walk: Prepare,
    /// The run stops once it can resolve this gap, in milliseconds.
    pub resolve_ms: f64,
    /// The run starts no launch it does not expect to finish within this many seconds.
    pub seconds: f64,
    /// Longest wait for a program to load, in seconds.
    #[serde(default = "prepare_patience")]
    pub prepare_patience: f64,
    /// Longest wait for one frame, in seconds.
    #[serde(default = "frame_patience")]
    pub frame_patience: f64,
}

fn frame_patience() -> f64 {
    30.0
}

fn prepare_patience() -> f64 {
    240.0
}

/// One launch of two programs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LaunchRecord {
    /// True when the first version was timed against a copy of itself.
    pub copy: bool,
    /// Which side drew frame zero first. The lead then changes with every frame.
    pub leads: usize,
    /// Every frame, in the order drawn.
    pub launch: Launch,
    /// The Mac's one-minute load at the start and the end.
    pub load: [f64; 2],
    /// Peak memory footprint of each program in bytes, or none when it could not be read.
    pub memory_bytes: [Option<u64>; 2],
    /// Seconds from starting the programs to their end.
    pub seconds: f64,
}

/// Why the run took no more launches. It never depends on the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stopped {
    /// The copy's comparison reached the asked resolution.
    Resolved,
    /// The time ran out first.
    OutOfTime,
}

/// A finished run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// What was asked.
    pub plan: Plan,
    /// What each version said about itself.
    pub prepared: [Prepared; 2],
    /// Every launch, in the order run.
    pub launches: Vec<LaunchRecord>,
    /// Why the run stopped.
    pub stopped: Stopped,
    /// The answer.
    pub finding: Finding,
}

/// A run that ended without an answer.
#[derive(Debug)]
pub enum RunError {
    /// A program stopped taking its turns.
    Exchange(ExchangeError),
    /// The versions' frames cannot be compared.
    Paired(PairedError),
    /// A log or record could not be written.
    Io(std::io::Error),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exchange(error) => error.fmt(f),
            Self::Paired(error) => error.fmt(f),
            Self::Io(error) => write!(f, "paired timing record: {error}"),
        }
    }
}

impl std::error::Error for RunError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(match self {
            Self::Exchange(error) => error,
            Self::Paired(error) => error,
            Self::Io(error) => error,
        })
    }
}

impl From<ExchangeError> for RunError {
    fn from(error: ExchangeError) -> Self {
        Self::Exchange(error)
    }
}

impl From<PairedError> for RunError {
    fn from(error: PairedError) -> Self {
        Self::Paired(error)
    }
}

impl From<std::io::Error> for RunError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Rounds taken before the copy may end the run. Two copies of one build can lean one way in one
/// launch and the other way in the next, so a single launch never decides.
const FEWEST_ROUNDS: usize = 2;

/// Time the plan's two versions. `folder` receives each program's own output.
///
/// # Errors
/// A program that stops taking its turns, or versions that cannot be compared.
pub fn time(plan: &Plan, folder: &Path) -> Result<Record, RunError> {
    fs::create_dir_all(folder)?;
    let start = Instant::now();
    let mut launches: Vec<LaunchRecord> = Vec::new();
    let mut prepared = None;
    let mut longest_round = 0.0_f64;
    let mut round = 0;
    loop {
        let begun = start.elapsed().as_secs_f64();
        // Each round holds both kinds, and the kind that goes first changes, so load that rises
        // or falls through the run does not favour one kind.
        for copy in [round % 2 == 1, round % 2 == 0] {
            let (record, about) = launch(plan, copy, round, folder)?;
            launches.push(record);
            if !copy {
                prepared = Some(about);
            }
        }
        let used = start.elapsed().as_secs_f64();
        longest_round = longest_round.max(used - begun);
        round += 1;
        let Some(prepared) = prepared.clone().filter(|_| round >= FEWEST_ROUNDS) else {
            continue;
        };
        let resolved = turns(plan, &launches, true).gap()?.interval.reach() <= plan.resolve_ms;
        let stopped = if resolved {
            Stopped::Resolved
        } else if used + longest_round > plan.seconds {
            Stopped::OutOfTime
        } else {
            continue;
        };
        let finding = compare(
            &turns(plan, &launches, false),
            &turns(plan, &launches, true),
        )?;
        return Ok(Record {
            plan: plan.clone(),
            prepared,
            launches,
            stopped,
            finding,
        });
    }
}

/// The launches of one kind as named turns.
fn turns(plan: &Plan, launches: &[LaunchRecord], copy: bool) -> Turns {
    Turns {
        versions: names(plan, copy),
        launches: launches
            .iter()
            .filter(|record| record.copy == copy)
            .map(|record| record.launch.clone())
            .collect(),
    }
}

fn names(plan: &Plan, copy: bool) -> [String; 2] {
    let [first, second] = &plan.versions;
    if copy {
        [first.name.clone(), format!("{} (copy)", first.name)]
    } else {
        [first.name.clone(), second.name.clone()]
    }
}

fn launch(
    plan: &Plan,
    copy: bool,
    round: usize,
    folder: &Path,
) -> Result<(LaunchRecord, [Prepared; 2]), RunError> {
    let begun = Instant::now();
    let names = names(plan, copy);
    let launchers = [&plan.versions[0], &plan.versions[usize::from(!copy)]];
    let leads = round % 2;
    let load = machine_load();
    let kind = if copy { "copy" } else { "versions" };
    let log = |side: usize| -> Result<PathBuf, std::io::Error> {
        let path = folder.join(format!("{round:02}-{kind}-{side}.log"));
        fs::write(&path, "")?;
        Ok(path)
    };
    // The side that leads also starts first, so neither version is always the older process.
    let mut players = [None, None];
    for side in [leads, 1 - leads] {
        let log = Stdio::from(fs::File::create(log(side)?)?);
        let patience = Duration::from_secs_f64(plan.prepare_patience);
        let mut player = Player::launch(launchers[side], &names[side], log, patience)?;
        player.ask_prepare(&plan.walk)?;
        players[side] = Some(player);
    }
    let [Some(mut first), Some(mut second)] = players else {
        unreachable!("both sides were launched")
    };
    let about = [first.prepared()?, second.prepared()?];
    if about[0].frames != about[1].frames {
        return Err(PairedError::FrameCount {
            versions: names,
            frames: about.map(|about| about.frames as usize),
        }
        .into());
    }
    let patience = Duration::from_secs_f64(plan.frame_patience);
    first.set_patience(patience);
    second.set_patience(patience);
    let mut players = [first, second];
    let mut drawn = Launch::default();
    for frame in 0..about[0].frames {
        let lead = (leads + frame as usize) % 2;
        // One program at a time: the second is asked only after the first has said that the GPU
        // finished with its frame.
        for side in [lead, 1 - lead] {
            let finished = players[side].draw(frame)?;
            drawn.frames[side].push(finished);
        }
    }
    let memory_bytes = [0, 1].map(|side| footprint(players[side].process()));
    players.into_iter().for_each(Player::stop);
    Ok((
        LaunchRecord {
            copy,
            leads,
            launch: drawn,
            load: [load, machine_load()],
            memory_bytes,
            seconds: begun.elapsed().as_secs_f64(),
        },
        about,
    ))
}

/// The one-minute load average, or zero where the system does not say.
fn machine_load() -> f64 {
    let read = Command::new("/usr/sbin/sysctl")
        .args(["-n", "vm.loadavg"])
        .output();
    read.ok()
        .and_then(|read| String::from_utf8(read.stdout).ok())
        .and_then(|text| text.split_whitespace().nth(1)?.parse().ok())
        .unwrap_or(0.0)
}

/// A process's peak memory footprint, which on Apple silicon includes what its GPU work holds.
fn footprint(process: u32) -> Option<u64> {
    let read = Command::new("/usr/bin/footprint")
        .args(["--format", "bytes", "--pid", &process.to_string()])
        .output()
        .ok()?;
    let text = String::from_utf8(read.stdout).ok()?;
    let line = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("phys_footprint_peak:"))?;
    line.split_whitespace().next()?.parse().ok()
}
