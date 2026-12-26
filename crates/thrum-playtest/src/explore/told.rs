//! What the tool asks of a game's exploring player, and what that says when it is done.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Since, Temper};
use crate::protocol::{FailureKind, Settings};

/// What a game's exploring player is asked for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    /// What the tool tells this version of the game by: its rules and its content.
    pub version: String,
    /// The world's seed, and the seed of the player's own chances.
    pub seed: u64,
    /// Ticks to search for. Looking again at what seems wrong is extra.
    pub ticks: u64,
    /// Seconds after which to stop, however few ticks were played.
    pub seconds: f64,
    /// Settings that differ from the game's defaults.
    pub settings: Settings,
    /// The scenario whose scene, goals and numbers to go by. Every scenario's goals where none is
    /// named.
    pub scenario: Option<String>,
    /// A word of the game that counts as its end, such as `Climb.lit` or `phase=Cleared`.
    pub goal: Option<String>,
    /// Attempts at once.
    pub jobs: usize,
    /// How long a tick may take before the whole play is stopped as hung.
    pub stuck_after: f64,
    /// Attempts that ended the program in an earlier run of the same search, to stop short of it.
    #[serde(default)]
    pub skip: Vec<Skip>,
    /// Attempts to play one at a time and to tell every tick of, because one of them ends the
    /// program: the first and the one after the last.
    #[serde(default)]
    pub slowly: Option<[u64; 2]>,
    /// The first attempt of the round to stop in, because the game ends the program again and again.
    /// Of that round and after, only what is to be skipped is played, up to where it breaks.
    #[serde(default)]
    pub until: Option<u64>,
    /// Where to keep recordings, and what this search found for the next one to compare with.
    pub folder: PathBuf,
    /// What an earlier search of other rules kept.
    pub before: Option<PathBuf>,
}

/// An attempt that ended the program or would never have ended, and how many of its ticks went well.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skip {
    /// The attempt.
    pub attempt: u64,
    /// Ticks before the one that broke.
    pub after: u64,
    /// Whether it broke as the screen was drawn after them, before the next tick.
    #[serde(default)]
    pub drawing: bool,
    /// How it broke.
    pub how: FailureKind,
    /// The last words of the program.
    pub what: String,
}

/// Where in a play the game's own code runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moment {
    /// The attempt, if it is part of the search.
    pub attempt: Option<u64>,
    /// Ticks of it that are over.
    pub after: u64,
    /// Whether the screen is being drawn, and not the next tick played.
    pub drawing: bool,
}

/// What the exploring player says while it plays and when it is done.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Said {
    /// How far it is.
    Far {
        /// Ticks played.
        ticks: u64,
        /// Places found.
        places: usize,
    },
    /// These attempts begin now: the first and the one after the last.
    Round([u64; 2]),
    /// The game's code runs here now.
    At(Moment),
    /// The game's code did not come back from here. The program ends after saying so.
    Hung(Moment),
    /// Why the search cannot go on, which playing it again would not change. The program ends after
    /// saying so.
    Failed(String),
    /// A rule does not come back, in the words of its error.
    Hangs(String),
    /// What it found.
    Explored(Box<Explored>),
}

/// A control of the game, as its actions declare it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hands {
    /// The type that declares the action.
    pub map: String,
    /// Its field.
    pub field: String,
    /// What it is: `button`, `axis`, `pull`, `stick`, `heading`, `aim` or `zoom`.
    pub kind: String,
}

/// How a control is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Set {
    /// Let go.
    #[default]
    Rest,
    /// A button, pressed for one tick.
    Press,
    /// A button, held.
    Hold,
    /// Anything that steers, at this value. Angles are in turns.
    To([f32; 2]),
}

/// Something done on the game's screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shown {
    /// The control with this label.
    Click(String),
    /// One of the controls that are there, by this number.
    Any(u64),
    /// The primary button at this place of the picture, as shares of its width and height.
    Point([f32; 2]),
}

/// Some ticks with the controls held one way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stretch {
    /// How many.
    pub ticks: u32,
    /// Whether an attempt began here, with nothing known of what the hands did before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
    /// Whether it goes on with the stretch before it, so that nothing is pressed anew.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
    /// Every control in the order of the game's list. Empty for all at rest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<Set>,
    /// What is done on the screen before the first tick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<Shown>,
}

/// What a search of a game found.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Explored {
    /// The game's name.
    pub game: String,
    /// The version of the game, as it was asked about.
    pub version: String,
    /// The seed of the world and of the player's chances.
    pub seed: u64,
    /// The seeds of the worlds it searched. The next is begun when a rule breaks at one tick of
    /// every play, and all that is said of places is of the last.
    pub worlds: Vec<u64>,
    /// Ticks played.
    pub ticks: u64,
    /// Attempts made.
    pub attempts: u64,
    /// Whether nothing new was found for so long that the search ended before its ticks did.
    pub dry: bool,
    /// Whether the clock ended it. Such a search does not repeat on another machine.
    pub cut_short: bool,
    /// Whether the game ended the program so often that the search stopped there.
    #[serde(default)]
    pub gave_up: bool,
    /// The controls it worked.
    pub controls: Vec<String>,
    /// What it took for the player: `the player's character`, or a kind of thing the controls move.
    pub player: Option<String>,
    /// The game's own words it told states apart by, with every value each took.
    pub words: Vec<(String, Vec<String>)>,
    /// What counts as an end, the caller's first, and whether anybody got there.
    #[serde(default)]
    pub goals: Vec<Goal>,
    /// What changed in the game's words, in the order it was first seen.
    pub milestones: Vec<Milestone>,
    /// How wide a place is, in the game's units.
    pub cell: f32,
    /// States of the game's words.
    pub states: usize,
    /// What is wrong, or looks it. The gravest first.
    pub findings: Vec<Finding>,
    /// What is otherwise than an earlier search of other rules had it.
    pub since: Option<Since>,
    /// Why an earlier search is not compared with this one, where there is one that could not be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncompared: Option<String>,
    /// Every level the player was in, with where in it the player got to.
    pub levels: Vec<Level>,
}

/// An end that the caller or one of the game's scenarios named.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    /// As the caller wrote it, or the name a scenario gives it.
    pub name: String,
    /// The first time it was reached. None where no play of the search got there.
    pub reached: Option<Milestone>,
    /// What the game said instead, for a goal of the caller's that was not reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instead: Option<String>,
}

/// The first time one of the game's words took a value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Milestone {
    /// The word, such as `Climb.embers`.
    pub word: String,
    /// Its value.
    pub value: String,
    /// Whether the game or the caller calls it an end.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub goal: bool,
    /// The tick of the world on the shortest way found.
    pub tick: u64,
    /// How many attempts it took. None where only the way of an earlier search led there.
    pub attempts: Option<u64>,
    /// Whether a careful player got there.
    pub careful: bool,
    /// The play that got there, to open at `tick`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<PathBuf>,
}

/// A part of the level nobody got to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Never {
    /// Its middle.
    pub at: [f32; 3],
    /// How many places it is large.
    pub places: usize,
    /// Marks and things there that nobody got to.
    pub holds: Vec<String>,
    /// From the nearest place the player stood, how far it is across and up.
    pub off: [f32; 2],
    /// That nearest place.
    pub nearest: [f32; 3],
}

/// What kind of trouble a finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    /// A rule panicked, refused, or never came to an end.
    Broke(FailureKind),
    /// The same hands came to another world.
    Differs,
    /// Something stands at no number, or farther away than a world goes.
    Infinite,
    /// The player falls and nothing stops it.
    FellOut,
    /// The player gets in and never out, and the rest of the game is out of reach.
    ShutIn,
    /// The player is over the level's edge and stands or floats there.
    LeftLevel,
    /// A tick took longer than a tick lasts.
    Slow,
    /// The game came to an end that nothing leads on from.
    Ends,
}

impl Fault {
    /// The words a report uses.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Broke(kind) => kind.word(),
            Self::Differs => "does not repeat",
            Self::Infinite => "is nowhere",
            Self::FellOut => "falls out of the world",
            Self::ShutIn => "shut in",
            Self::Ends => "nothing goes on",
            Self::LeftLevel => "leaves the level",
            Self::Slow => "slow",
        }
    }
}

/// Something wrong, with the play that shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// What kind of trouble it is.
    pub fault: Fault,
    /// What happened, in words.
    pub what: String,
    /// The line of the game's code, where a panic named one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// Where the player was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f32; 3]>,
    /// The level it was in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub level: String,
    /// The tick to look at.
    pub tick: u64,
    /// The seed of the world it happened in.
    pub seed: u64,
    /// The least care with which it was found: a careful player's finding is everybody's.
    pub by: Temper,
    /// Attempts that found it.
    pub times: u64,
    /// The play, to open at `tick`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<PathBuf>,
    /// Why the play that shows it is not to be relied on, if it is not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Whether an earlier search of other rules did not find it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new: bool,
}

/// A thing of the level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thing {
    /// Its prefab or its component, or the name of a mark.
    pub name: String,
    /// Where it was at the start.
    pub at: [f32; 3],
    /// Whether the player got to it.
    pub reached: bool,
}

/// A place the game takes the player away from, back to where it was before.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Back {
    /// Where the player was.
    pub at: [f32; 3],
    /// How often.
    pub times: u64,
}

/// A level, and where in it the player got to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Level {
    /// What tells it from the others: how large it is.
    pub name: String,
    /// Whether it is seen from above: a 3D game is, and a 2D one whose player does not fall.
    pub above: bool,
    /// Its least and greatest corner.
    pub min: [f32; 3],
    /// See `min`.
    pub max: [f32; 3],
    /// What is solid in a 2D level: left, low, right and high.
    pub solid: Vec<[f32; 4]>,
    /// How high the ground is over a 3D level: columns, and then a height for each place of each
    /// row, the least x and z first. None where there is none.
    pub ground: Option<(usize, Vec<Option<f32>>)>,
    /// Every place the player was at, the tick it was first there, and whether it stood.
    pub places: Vec<([f32; 3], u64, bool)>,
    /// Of the places where the player's body would fit and stand, how many it was at, and how many
    /// there are. None where the player does not stand on a level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standing: Option<[usize; 2]>,
    /// Where it never was, though its body would stand there. What holds something comes first.
    pub never: Vec<Never>,
    /// How many more such parts there are.
    #[serde(default)]
    pub more: usize,
    /// Every such place, for the picture.
    pub unreached: Vec<[f32; 3]>,
    /// Where the game puts the player back, the most often first.
    pub back: Vec<Back>,
    /// What is in the level.
    pub things: Vec<Thing>,
    /// The picture of the level with all this drawn in, once the tool has drawn it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<PathBuf>,
}
