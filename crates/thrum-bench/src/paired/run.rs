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
    /// Further versions to hold against the first in the same run. They share its copy's launches,
    /// so each costs less than a run of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<Launcher>,
    /// The walk both draw.
    pub walk: Prepare,
    /// Launches that share out the walk's frames between them: with two, each launch draws every
    /// second frame and the next draws the rest, so two short launches cover what one long one
    /// would. One draws the whole walk in every launch.
    #[serde(default = "whole_walk")]
    pub shares: u32,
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

fn whole_walk() -> u32 {
    1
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
    /// Seconds from starting the programs until both were ready to draw.
    pub prepare_seconds: f64,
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

/// Time the plan's versions: one record for the second version, then one for each of the others,
/// all against the first. `folder` receives each program's own output.
///
/// # Errors
/// A program that stops taking its turns, or versions that cannot be compared.
pub fn time(plan: &Plan, folder: &Path) -> Result<Vec<Record>, RunError> {
    fs::create_dir_all(folder)?;
    let start = Instant::now();
    // One plan for each version held against the first, with the launches of its two.
    let mut runs: Vec<(Plan, Vec<LaunchRecord>, Option<[Prepared; 2]>)> = [&plan.versions[1]]
        .into_iter()
        .chain(&plan.others)
        .map(|second| {
            let versions = [plan.versions[0].clone(), second.clone()];
            let plan = Plan {
                versions,
                others: Vec::new(),
                ..plan.clone()
            };
            (plan, Vec::new(), None)
        })
        .collect();
    let kinds = runs.len() + 1;
    let mut longest_round = 0.0_f64;
    let mut round = 0;
    loop {
        let begun = start.elapsed().as_secs_f64();
        // Each round holds every kind, and the kind that goes first changes, so load that rises
        // or falls through the run does not favour one kind. Kind zero is the copy.
        for turn in 0..kinds {
            let kind = (round + 1 + turn) % kinds;
            if kind == 0 {
                let (record, _) = launch(plan, None, round, folder)?;
                for (_, launches, _) in &mut runs {
                    launches.push(record.clone());
                }
            } else {
                let (plan, launches, prepared) = &mut runs[kind - 1];
                let (record, about) = launch(plan, Some(kind), round, folder)?;
                launches.push(record);
                *prepared = Some(about);
            }
        }
        let used = start.elapsed().as_secs_f64();
        longest_round = longest_round.max(used - begun);
        round += 1;
        // A run ends only when every frame has been drawn as often as every other.
        let shares = plan.shares.max(1) as usize;
        if round < FEWEST_ROUNDS || round % shares != 0 {
            continue;
        }
        let copy = turns(plan, &runs[0].1, true);
        let stopped = if copy.gap()?.interval.reach() <= plan.resolve_ms {
            Stopped::Resolved
        } else if used + longest_round * f64::from(plan.shares.max(1)) > plan.seconds {
            Stopped::OutOfTime
        } else {
            continue;
        };
        let mut records = Vec::new();
        for (plan, launches, prepared) in runs {
            let finding = compare(&turns(&plan, &launches, false), &copy)?;
            records.push(Record {
                plan,
                prepared: prepared.unwrap_or_else(|| unreachable!("every kind was launched")),
                launches,
                stopped,
                finding,
            });
        }
        return Ok(records);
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

/// One launch of the first version against `second`, the place of that version in the plan, or
/// against a copy of itself.
fn launch(
    plan: &Plan,
    second: Option<usize>,
    round: usize,
    folder: &Path,
) -> Result<(LaunchRecord, [Prepared; 2]), RunError> {
    let begun = Instant::now();
    let copy = second.is_none();
    let names = names(plan, copy);
    let launchers = [&plan.versions[0], &plan.versions[usize::from(!copy)]];
    let leads = round % 2;
    let load = machine_load();
    let kind = second.map_or("copy".to_owned(), |second| format!("version-{second}"));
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
    let prepare_seconds = begun.elapsed().as_secs_f64();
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
    let shares = plan.shares.max(1);
    let share = (0..shares).cycle().nth(round).unwrap_or(0);
    for (turn, frame) in (share..about[0].frames)
        .step_by(shares as usize)
        .enumerate()
    {
        let lead = (leads + turn) % 2;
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
            prepare_seconds,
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
///
/// Apple's `footprint` tool gives the same number, but macOS can hold it until somebody at the Mac
/// allows it to look at another process, and a run with nobody there would wait for ever.
#[cfg(target_os = "macos")]
#[expect(
    unsafe_code,
    reason = "the standard library does not read another process's memory use"
)]
fn footprint(process: u32) -> Option<u64> {
    let process = libc::c_int::try_from(process).ok()?;
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v4>::zeroed();
    // SAFETY: the buffer is the structure this flavour fills, and it outlives the call.
    let read =
        unsafe { libc::proc_pid_rusage(process, libc::RUSAGE_INFO_V4, usage.as_mut_ptr().cast()) };
    // SAFETY: the structure holds integers alone, so even the zeros it began with are a value.
    let usage = unsafe { usage.assume_init() };
    (read == 0).then_some(usage.ri_lifetime_max_phys_footprint)
}

#[cfg(not(target_os = "macos"))]
fn footprint(_process: u32) -> Option<u64> {
    None
}
