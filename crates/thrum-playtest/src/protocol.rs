//! What a playtest and its worker programs say to each other: one JSON value on a line.

use std::{collections::BTreeMap, path::PathBuf, time::Duration};

use serde::{Deserialize, Serialize};

/// Opens every line a worker answers with, so what the game prints is never read as an answer.
pub const MARK: &str = "@thrum-playtest ";

/// How often a worker says which tick it is in.
pub const BEAT: Duration = Duration::from_millis(250);

/// The shortest wait that can tell a tick that hangs from a worker that has not spoken yet.
pub const SHORTEST_WAIT: Duration = Duration::from_secs(1);

/// Values of the game's own settings by key, such as `feel.jump_speed`.
pub type Settings = BTreeMap<String, serde_json::Value>;

/// One play a worker is asked for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Play {
    /// Names the play in the worker's answers.
    pub id: usize,
    /// The scenario to play.
    pub scenario: String,
    /// What the world and the bot draw their chances from.
    pub seed: u64,
    /// Settings that differ from the game's defaults.
    #[serde(default)]
    pub settings: Settings,
    /// Where to record the play, when it is worth keeping.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<Record>,
}

/// A recording to make of a play.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Where to write it.
    pub file: PathBuf,
    /// The tick it starts from. A recording from tick 0 holds the play whole.
    #[serde(default)]
    pub from: u64,
    /// The last tick it holds, when that is before the play's end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
}

impl Record {
    /// A recording of the whole play.
    #[must_use]
    pub const fn whole(file: PathBuf) -> Self {
        Self {
            file,
            from: 0,
            until: None,
        }
    }
}

/// What a worker says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// The worker is up, and these are the rules it was built from.
    Ready {
        /// The rule set's identity, as a recording holds it.
        rules: String,
    },
    /// The play reached this tick.
    Tick {
        /// The play.
        id: usize,
        /// The tick being played.
        tick: u64,
    },
    /// A rule of the play has not come back for a while. The tick still may.
    Hangs {
        /// The play.
        id: usize,
        /// Which rule, and since when.
        error: String,
    },
    /// The play is over.
    Played {
        /// The play.
        id: usize,
        /// What it came to.
        trial: Trial,
    },
}

/// What a game offers a playtest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offered {
    /// The game's name.
    pub game: String,
    /// The rule set's identity, as a recording holds it.
    pub rules: String,
    /// Ticks in a second of the game.
    pub tick_rate: u32,
    /// The scenarios the game registers, in order.
    pub scenarios: Vec<String>,
    /// Scenarios that cannot be played as things are, such as one whose recording is missing, and
    /// why.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unready: BTreeMap<String, String>,
    /// Every shared setting and its default.
    pub defaults: Settings,
    /// The settings asked about, as the game will hold them.
    pub settings: Vec<Settings>,
}

/// How one play went.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    /// Ticks the world finished.
    pub ticks: u64,
    /// The world's digest at the last finished tick, as 16 hexadecimal digits.
    pub digest: String,
    /// Why it ended.
    pub end: End,
    /// What the scenario measured, in its order. A failed play has none.
    pub measures: Vec<Measure>,
}

impl Trial {
    /// A play that ended in `failure` after the world had finished `ticks`. That includes the
    /// failure's own tick when what broke was the scenario's check of it.
    #[must_use]
    pub const fn failed(failure: Failure, ticks: u64, digest: String) -> Self {
        Self {
            ticks,
            digest,
            end: End::Failed(failure),
            measures: Vec::new(),
        }
    }

    /// What went wrong, if the play did not come to an end of its own.
    #[must_use]
    pub const fn failure(&self) -> Option<&Failure> {
        match &self.end {
            End::Failed(failure) => Some(failure),
            _ => None,
        }
    }
}

/// Why a play ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    /// This goal was reached.
    Goal(String),
    /// The scenario's own end came.
    Ended,
    /// The scenario's time ran out.
    TimeUp,
    /// The recorded input ran out.
    InputOver,
    /// The play broke.
    Failed(Failure),
}

/// A play that broke, and where.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    /// How it broke.
    pub kind: FailureKind,
    /// The game's own words, such as a panic's message.
    pub message: String,
    /// The source line, when the game named one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// The tick being played.
    pub tick: u64,
}

/// How a play broke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// A rule, the bot or a measure panicked.
    Panicked,
    /// A rule, the bot or a measure returned an error.
    Refused,
    /// A tick did not finish, and the play was stopped.
    Stuck,
    /// The program itself ended.
    Stopped,
}

impl FailureKind {
    /// The word a report uses.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Panicked => "panicked",
            Self::Refused => "refused",
            Self::Stuck => "stuck",
            Self::Stopped => "stopped",
        }
    }
}

/// One thing a scenario measured in a play.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    /// The scenario's name for it.
    pub name: String,
    /// Whether it is a goal, whose value is 1 when it was reached and 0 when it was not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub goal: bool,
    /// Which way is better, if the scenario says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub better: Option<Better>,
    /// The number, when the play had one.
    pub value: Option<f64>,
}

/// Which way a number is better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Better {
    /// A larger number is better.
    More,
    /// A smaller number is better.
    Less,
}
