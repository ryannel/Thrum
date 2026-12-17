//! Scored choice: a character's options are scored from the world on its think cadence, it
//! commits to the winner, changes its mind for a reason, and keeps a record that says why.
//!
//! The current choice is plain data on the entity, [`Choice`], and is world state. The game
//! lists candidates with their considerations in a [`Scoring`]; [`think`] scores them when the
//! character's turn comes or it was marked to think now, and writes a [`Why`] when asked, which
//! is not world state.

use std::fmt::Write as _;

use thrum_core::profile::{
    Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader,
};
use thrum_sim3d::Vector3;

use crate::{
    NpcError, Tier, TierConfig, TierCounts, n,
    senses::{Memory, Percept, PerceptId},
    smart::{Entity, SpotRef, Spots},
};

/// One of the game's options, by its place in the game's list.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct OptionId(pub u16);

/// What a candidate is about, which says where its place is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum About {
    /// Nothing: an option with no target.
    #[default]
    Nothing,
    /// An entity, where it truly is each tick.
    Entity(Entity),
    /// A spot, which a step then claims.
    Spot(SpotRef),
    /// A point, told apart from the option's other points by the order it was scored in.
    Point {
        /// Its place among the option's points this scoring.
        order: u16,
        /// The point, read again at each scoring.
        place: Vector3,
    },
    /// A percept in the character's memory, making a known target.
    Percept {
        /// Identity of the percept within its character's memory.
        id: PerceptId,
        /// Last known place of the percept, kept if the percept is forgotten while held or dealt with.
        place: Vector3,
    },
}

impl About {
    /// Make a known target from a percept identity and its place.
    pub const fn percept(id: PerceptId, place: Vector3) -> Self {
        Self::Percept { id, place }
    }

    /// Make a known target from a [`Percept`].
    pub const fn from_percept(percept: &Percept) -> Self {
        Self::Percept {
            id: percept.id,
            place: percept.place,
        }
    }

    /// The percept identity if this target is a known target about a percept.
    pub const fn percept_id(self) -> Option<PerceptId> {
        match self {
            Self::Percept { id, .. } => Some(id),
            _ => None,
        }
    }

    /// Resolve this target's place on the current tick.
    ///
    /// For [`About::Percept`], reads the place from `memory` when present and falls back to the
    /// percept's last known place; never reads the subject entity's true place.
    pub fn place(
        self,
        memory: Option<&Memory>,
        spots: Option<&Spots>,
        entity_place: impl FnOnce(Entity) -> Option<Vector3>,
    ) -> Option<Vector3> {
        match self {
            Self::Nothing => None,
            Self::Entity(e) => entity_place(e),
            Self::Spot(s) => spots.and_then(|sp| sp.pose(s).map(|(p, _)| p)),
            Self::Point { place, .. } => Some(place),
            Self::Percept { id, place } => {
                Some(memory.and_then(|m| m.by_id(id)).map_or(place, |p| p.place))
            }
        }
    }

    /// Whether two targets make the same candidate: the same entity, spot, percept identity, or
    /// point order.
    pub fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Point { order: a, .. }, Self::Point { order: b, .. }) => a == b,
            (Self::Percept { id: a, .. }, Self::Percept { id: b, .. }) => a == b,
            _ => self == other,
        }
    }
}

/// The shape of a response curve between its two ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shape {
    /// t: one half at the middle.
    Linear,
    /// t squared: one quarter at the middle.
    Square,
    /// The square root of t: about 0.707 at the middle.
    Root,
    /// 3t² − 2t³, an S: one half at the middle, flat at both ends.
    Smooth,
    /// Zero below the middle and one from it.
    Step,
}

/// A response curve: maps a number read from the world to a value from 0 to 1.
///
/// The read is placed between the curve's two ends as t from 0 to 1, clamped. A rising curve
/// gives `shape(t)`: 0 at `from` and 1 at `to`. A falling curve gives `shape(1 − t)`: 1 at `from`
/// and 0 at `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    /// Where t is 0.
    pub from: Number,
    /// Where t is 1.
    pub to: Number,
    /// Whether the value falls from 1 to 0.
    pub falling: bool,
    /// The shape between the ends.
    pub shape: Shape,
}

impl Curve {
    /// 0 at `from`, rising in a straight line to 1 at `to`.
    pub fn rising(from: Number, to: Number) -> Self {
        Self {
            from,
            to,
            falling: false,
            shape: Shape::Linear,
        }
    }

    /// 1 at `from`, falling in a straight line to 0 at `to`.
    pub fn falling(from: Number, to: Number) -> Self {
        Self {
            falling: true,
            ..Self::rising(from, to)
        }
    }

    /// The number as it is, clamped to 0 to 1.
    pub fn plain() -> Self {
        Self::rising(Number::ZERO, Number::ONE)
    }

    /// The same ends with another shape.
    #[must_use]
    pub fn shaped(self, shape: Shape) -> Self {
        Self { shape, ..self }
    }

    /// The value for a number read.
    pub fn value(&self, read: Number) -> Number {
        let span = self.to - self.from;
        let t = if span == Number::ZERO || !span.is_finite() {
            if read >= self.to {
                Number::ONE
            } else {
                Number::ZERO
            }
        } else {
            ((read - self.from) / span).clamp(Number::ZERO, Number::ONE)
        };
        let t = if self.falling { Number::ONE - t } else { t };
        match self.shape {
            Shape::Linear => t,
            Shape::Square => t * t,
            Shape::Root => t.sqrt(),
            Shape::Smooth => t * t * (n(3) - n(2) * t),
            Shape::Step => {
                if t >= Number::ONE / n(2) {
                    Number::ONE
                } else {
                    Number::ZERO
                }
            }
        }
    }
}

/// A consideration's value counted for an option of `count` considerations:
/// v + (1 − v) × (1 − 1/n) × v, as in Dave Mark's infinite axis utility system.
pub fn compensate(value: Number, count: usize) -> Number {
    let count = n(i32::try_from(count.max(1)).unwrap_or(i32::MAX));
    let modification = Number::ONE - Number::ONE / count;
    value + (Number::ONE - value) * modification * value
}

/// One consideration of a candidate: what it read and what its curve made of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Consideration {
    /// The game's name for it, shown in the record.
    pub name: &'static str,
    /// The number read from the world.
    pub read: Number,
    /// What the curve made of it, from 0 to 1.
    pub value: Number,
    /// The value after compensating for the candidate's count of considerations.
    pub counted: Number,
}

/// One candidate: an option about one target, with its considerations and score.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// The option.
    pub option: OptionId,
    /// What it is about.
    pub about: About,
    /// The product of its counted considerations.
    pub score: Number,
    /// Its considerations, in the order the game gave them.
    pub considerations: Vec<Consideration>,
}

/// The candidates a character's think function lists, reused between scorings.
#[derive(Clone, Debug, Default)]
pub struct Scoring {
    candidates: Vec<Candidate>,
    points: Vec<(OptionId, u16)>,
}

/// One candidate being described: chain [`Scored::about`] and [`Scored::by`].
pub struct Scored<'a> {
    scoring: &'a mut Scoring,
}

impl Scoring {
    /// Start a candidate for an option, about nothing until [`Scored::about`] says otherwise.
    pub fn score(&mut self, option: OptionId) -> Scored<'_> {
        self.candidates.push(Candidate {
            option,
            about: About::Nothing,
            score: Number::ONE,
            considerations: Vec::new(),
        });
        Scored { scoring: self }
    }

    /// The candidates listed, in order.
    pub fn candidates(&self) -> &[Candidate] {
        &self.candidates
    }

    fn clear(&mut self) {
        self.candidates.clear();
        self.points.clear();
    }

    fn finish(&mut self) {
        for candidate in &mut self.candidates {
            let count = candidate.considerations.len();
            let mut score = Number::ONE;
            for consideration in &mut candidate.considerations {
                consideration.counted = compensate(consideration.value, count);
                score = score * consideration.counted;
            }
            candidate.score = score;
        }
    }
}

impl Scored<'_> {
    fn last(&mut self) -> &mut Candidate {
        self.scoring.candidates.last_mut().expect("a candidate")
    }

    /// The candidate is about an entity, a spot or a point. A point's order among the option's
    /// points is set here.
    #[must_use]
    pub fn about(mut self, about: About) -> Self {
        let option = self.last().option;
        let about = match about {
            About::Point { place, .. } => {
                let order = if let Some((_, count)) =
                    self.scoring.points.iter_mut().find(|(o, _)| *o == option)
                {
                    *count += 1;
                    *count
                } else {
                    self.scoring.points.push((option, 0));
                    0
                };
                About::Point { order, place }
            }
            other => other,
        };
        self.last().about = about;
        self
    }

    /// A consideration: a number read from the world, passed through a response curve.
    #[must_use]
    pub fn by(mut self, name: &'static str, read: Number, curve: Curve) -> Self {
        let value = curve.value(read);
        self.last().considerations.push(Consideration {
            name,
            read,
            value,
            counted: value,
        });
        self
    }
}

/// Why a character thinks out of its turn: world state, kept until its next think pass.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Wake {
    /// An event the game named, or a rule's mark, by the game's number for it.
    Event(u16),
    /// The game said the current option is done or failed: no bonus and no minimum stay.
    Done,
    /// The game let go of a hold.
    LetGo,
}

/// How a character commits: a bonus for its current candidate, and a minimum stay in ticks
/// within which the current candidate stays whatever the scores.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Commitment {
    /// Added to the current candidate's score when a challenger is weighed against it.
    pub bonus: Number,
    /// Ticks after a change within which the current candidate stays.
    pub stay: u32,
}

/// A character's current choice: plain data on the entity, and world state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Choice {
    /// The option chosen, if any.
    pub option: Option<OptionId>,
    /// What it is about.
    pub about: About,
    /// The tick it was chosen.
    pub since: u64,
    /// The option before it.
    pub previous: Option<OptionId>,
    /// Whether it changed this tick.
    pub changed: bool,
    /// The character's think number, given when it joined its group.
    pub number: u32,
    /// The tick it last scored, or joined.
    pub last: u64,
    /// Marked to think now, and why.
    pub wake: Option<Wake>,
    /// Held by the game: not scored until the game lets go.
    pub held: bool,
}

/// A group's counter of think numbers: world state.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ThinkCounter(pub u32);

impl ThinkCounter {
    /// A character joins the group at a tick: its choice, empty, with the next think number.
    pub fn join(&mut self, tick: u64) -> Choice {
        let number = self.0;
        self.0 = self.0.wrapping_add(1);
        Choice {
            number,
            last: tick,
            since: tick,
            ..Choice::default()
        }
    }
}

/// How often options are scored: once in every `every` ticks, on the ticks a character's think
/// number falls on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Cadence {
    every: u32,
}

impl Cadence {
    /// Score once in every `every` ticks.
    ///
    /// # Errors
    /// [`NpcError::Choice`] for zero.
    pub fn every(every: u32) -> Result<Self, NpcError> {
        if every == 0 {
            return Err(NpcError::Choice);
        }
        Ok(Self { every })
    }

    /// Ticks between a character's turns.
    pub fn ticks(self) -> u32 {
        self.every
    }

    /// Whether a think number's turn falls on a tick.
    pub fn turn(self, number: u32, tick: u64) -> bool {
        tick % u64::from(self.every) == u64::from(number % self.every)
    }
}

impl Choice {
    /// Mark the character to think at its next think pass, for an event the game names by number.
    pub fn think_now(&mut self, event: u16) {
        // Done and a let-go say more than an event: keep them.
        if self.wake.is_none() {
            self.wake = Some(Wake::Event(event));
        }
    }

    /// The current option is finished or has failed: its bonus and minimum stay end, and the
    /// character thinks at its next pass.
    pub fn done(&mut self) {
        self.wake = Some(Wake::Done);
    }

    /// Hold the character to an option and target until [`Choice::let_go`].
    pub fn hold(&mut self, option: OptionId, about: About, tick: u64) {
        self.set(option, about, tick);
        self.held = true;
        self.wake = None;
    }

    /// End the game's hold: the character thinks at its next pass, where the hold's option has
    /// no bonus and no minimum stay.
    pub fn let_go(&mut self) {
        if self.held {
            self.held = false;
            self.wake = Some(Wake::LetGo);
        }
    }

    /// Whether the think pass scores the character this tick.
    pub fn due(&self, cadence: Cadence, tick: u64) -> bool {
        self.wake.is_some() || cadence.turn(self.number, tick)
    }

    fn set(&mut self, option: OptionId, about: About, tick: u64) {
        let same = self.option == Some(option) && self.about.same(&about);
        if !same {
            self.previous = self.option;
            self.option = Some(option);
            self.since = tick;
            self.changed = true;
        }
        self.about = about;
    }
}

/// Why the current candidate is the one it is, after a scoring.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    /// It scored highest.
    Highest,
    /// It was current and the bonus kept it over a higher score.
    Bonus,
    /// It was current and the minimum stay held it whatever the scores.
    Stay,
    /// The character thought out of turn for an event, which the record names, with no minimum
    /// stay: it won as the highest, or was kept by the bonus, which `Why::kept_by_bonus` says.
    Event(&'static str),
    /// The game said the last option was done: the highest won, with no bonus or minimum stay.
    Done,
    /// The game holds the choice: nothing was scored.
    Held,
    /// A running routine step holds the choice until it ends: nothing was scored.
    HeldByStep,
    /// A crossing inside a step holds the choice until it ends: nothing was scored.
    HeldByCrossing,
    /// Another character holds this character's body: nothing was scored.
    HeldByHolder(Entity),
}

/// The record of one scoring of one character: every candidate, its considerations and score,
/// the winner and why. Not world state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Why {
    /// The character.
    pub character: Entity,
    /// The tick of the scoring.
    pub tick: u64,
    /// Ticks since it last scored.
    pub elapsed: u64,
    /// Every candidate, in the order the game listed them.
    pub candidates: Vec<Candidate>,
    /// The candidate that won, by its place in `candidates`.
    pub winner: Option<usize>,
    /// The candidate that scored highest, by its place in `candidates`.
    pub highest: Option<usize>,
    /// The option current before this scoring, and what it was about.
    pub before: Option<(OptionId, About)>,
    /// Why the winner won.
    pub reason: Option<Reason>,
    /// Ticks the current candidate had stood, and the minimum stay, when it was held by the stay.
    pub stood: Option<(u64, u32)>,
    /// Whether the bonus kept the current candidate over a higher score, which an event's
    /// scoring says beside its event.
    pub kept_by_bonus: bool,
    /// The bonus in force.
    pub bonus: Number,
}

/// Names a record is printed with: the game's options and events, and a label for a target.
pub struct Names<'a> {
    /// Option names, by `OptionId`.
    pub options: &'a [&'static str],
    /// Labels a target, such as "spot 2" or "deer 5".
    pub about: &'a dyn Fn(&About) -> String,
}

impl Names<'_> {
    fn option(&self, option: OptionId) -> &'static str {
        self.options
            .get(usize::from(option.0))
            .copied()
            .unwrap_or("?")
    }

    fn candidate(&self, option: OptionId, about: &About) -> String {
        match about {
            About::Nothing => self.option(option).to_owned(),
            other => format!("{} {}", self.option(option), (self.about)(other)),
        }
    }
}

/// A number to a fixed count of decimal places, rounded in the profile's arithmetic.
fn fixed(value: Number, places: u32) -> String {
    let scale = 10_i32.pow(places);
    let scaled = (value * n(scale)).round().to_i32();
    let sign = if scaled < 0 { "-" } else { "" };
    let whole = scaled.unsigned_abs();
    let scale = scale.unsigned_abs();
    let width = places as usize;
    format!("{sign}{}.{:0width$}", whole / scale, whole % scale)
}

fn three(value: Number) -> String {
    fixed(value, 3)
}

fn short(value: Number) -> String {
    if value.trunc() == value && value.abs() < n(1_000_000) {
        format!("{}", value.to_i32())
    } else {
        fixed(value, 2)
    }
}

impl Why {
    /// The record as lines of text: a heading that says what won and why, then one line for each
    /// candidate with its score and each consideration as `name read → value`.
    pub fn lines(&self, names: &Names<'_>) -> Vec<String> {
        let mut lines = Vec::with_capacity(self.candidates.len() + 1);
        let label = |i: usize| {
            let c = &self.candidates[i];
            names.candidate(c.option, &c.about)
        };
        let mut head = format!("#{} tick {}", self.character.0, self.tick);
        let plural = if self.elapsed == 1 { "" } else { "s" };
        let _ = write!(
            head,
            " ({} tick{plural} since its last scoring): ",
            self.elapsed
        );
        let winner = self.winner.map(label);
        let before = self.before.map(|(o, a)| names.candidate(o, &a));
        match (self.reason, &winner) {
            (Some(Reason::Held), _) => {
                let _ = write!(
                    head,
                    "{} - held by the game, nothing scored",
                    before.as_deref().unwrap_or("nothing")
                );
            }
            (Some(Reason::HeldByStep), _) => {
                let _ = write!(
                    head,
                    "{} - held by the running step, nothing scored",
                    before.as_deref().unwrap_or("nothing")
                );
            }
            (Some(Reason::HeldByCrossing), _) => {
                let _ = write!(
                    head,
                    "{} - held by crossing, nothing scored",
                    before.as_deref().unwrap_or("nothing")
                );
            }
            (Some(Reason::HeldByHolder(holder)), _) => {
                let _ = write!(
                    head,
                    "{} - held by holder #{}, nothing scored",
                    before.as_deref().unwrap_or("nothing"),
                    holder.0
                );
            }
            (_, None) => head.push_str("no candidates - chooses nothing"),
            (Some(reason), Some(winner)) => {
                let highest = self.highest.map_or_default(label);
                let why = match reason {
                    Reason::Highest => "highest score".to_owned(),
                    Reason::Bonus => {
                        format!("kept by the bonus of {} over {highest}", three(self.bonus))
                    }
                    Reason::Stay => {
                        let (stood, stay) = self.stood.unwrap_or_default();
                        format!("held by the minimum stay ({stood} of {stay} ticks) over {highest}")
                    }
                    Reason::Event(event) if self.kept_by_bonus => format!(
                        "event \"{event}\", then kept by the bonus of {} over {highest}",
                        three(self.bonus)
                    ),
                    Reason::Event(event) => format!("event \"{event}\", then highest score"),
                    Reason::Done => "the last option was done, then highest score".to_owned(),
                    Reason::Held
                    | Reason::HeldByStep
                    | Reason::HeldByCrossing
                    | Reason::HeldByHolder(_) => unreachable!("handled above"),
                };
                let change = match &before {
                    Some(before) if *before == *winner => "keeps".to_owned(),
                    Some(before) => format!("leaves {before} for"),
                    None => "starts".to_owned(),
                };
                let _ = write!(head, "{change} {winner} - {why}");
            }
            (None, Some(winner)) => head.push_str(winner),
        }
        lines.push(head);
        let width = (0..self.candidates.len())
            .map(|i| label(i).len())
            .max()
            .unwrap_or(0);
        for (i, c) in self.candidates.iter().enumerate() {
            let mark = if Some(i) == self.winner { '>' } else { ' ' };
            let mut line = format!("{mark} {:<width$}  {}", label(i), three(c.score));
            for (j, k) in c.considerations.iter().enumerate() {
                let join = if j == 0 { " = " } else { " x " };
                let _ = write!(
                    line,
                    "{join}{} {} -> {}",
                    k.name,
                    short(k.read),
                    three(k.value)
                );
                // With more than one consideration, each counts for more than its curve's value.
                if k.counted != k.value {
                    let _ = write!(line, " counts {}", three(k.counted));
                }
            }
            let was = self
                .before
                .is_some_and(|(o, a)| o == c.option && a.same(&c.about));
            if was && Some(i) != self.winner {
                line.push_str("  (was current)");
            }
            lines.push(line);
        }
        lines
    }
}

/// How a kind of character thinks: its cadence, its commitment, and the names of the events
/// that may mark it to think now, by number.
#[derive(Clone, Copy, Debug)]
pub struct Mind<'a> {
    /// How often its options are scored.
    pub cadence: Cadence,
    /// The bonus and minimum stay.
    pub commitment: Commitment,
    /// Event names, by the number [`Choice::think_now`] is given.
    pub events: &'a [&'static str],
}

/// What a think function is told: the character's current choice and the ticks since it last
/// scored, the same in every tier.
#[derive(Clone, Copy, Debug)]
pub struct ThinkView {
    /// The character.
    pub character: Entity,
    /// This tick.
    pub tick: u64,
    /// Ticks since it last scored.
    pub elapsed: u64,
    /// Its choice before this scoring.
    pub current: Choice,
    /// The last routine failure or time-out on this character, if any.
    pub last_failure: Option<crate::RoutineFailure>,
}

/// Run one character's turn of the think pass at a tick.
///
/// Clears last tick's change. When the character is due, by its cadence or a mark, the game's
/// `score` lists its candidates and the winner is committed: the highest score, with ties to the
/// earlier option and then the earlier target, unless the current candidate is kept by the bonus
/// or held by the minimum stay. A mark ends the minimum stay; done and a let-go end the bonus as
/// well. A held choice is not scored. Writes the record to `why` when given; whether it is given
/// changes nothing else. Returns whether the character was due.
pub fn think(
    character: Entity,
    choice: &mut Choice,
    tick: u64,
    mind: &Mind<'_>,
    scoring: &mut Scoring,
    score: impl FnOnce(&ThinkView, &mut Scoring),
    why: Option<&mut Why>,
) -> bool {
    let Mind {
        cadence,
        commitment,
        events,
    } = *mind;
    choice.changed = false;
    if !choice.due(cadence, tick) {
        return false;
    }
    let view = ThinkView {
        character,
        tick,
        elapsed: tick.saturating_sub(choice.last),
        current: *choice,
        last_failure: None,
    };
    let wake = choice.wake.take();
    choice.last = tick;
    scoring.clear();
    let before = choice.option.map(|option| (option, choice.about));
    if choice.held {
        if let Some(why) = why {
            *why = Why {
                character,
                tick,
                elapsed: view.elapsed,
                before,
                reason: Some(Reason::Held),
                bonus: commitment.bonus,
                ..Why::default()
            };
        }
        return true;
    }
    score(&view, scoring);
    scoring.finish();
    let candidates = &scoring.candidates;
    let mut highest: Option<usize> = None;
    for (i, c) in candidates.iter().enumerate() {
        // Earlier options win ties, then earlier targets: list order within an option.
        let better = highest.is_none_or(|h| {
            let b = &candidates[h];
            c.score > b.score || (c.score == b.score && c.option < b.option)
        });
        if better {
            highest = Some(i);
        }
    }
    let current = before.and_then(|(option, about)| {
        candidates
            .iter()
            .position(|c| c.option == option && c.about.same(&about))
    });
    let free = matches!(wake, Some(Wake::Done | Wake::LetGo));
    let event = match wake {
        Some(Wake::Event(e)) => Some(events.get(usize::from(e)).copied().unwrap_or("event")),
        _ => None,
    };
    let stood = tick.saturating_sub(choice.since);
    let (winner, reason) = match (highest, current) {
        (None, _) => (None, Reason::Highest),
        (Some(h), Some(c)) if !free && h != c => {
            let within = event.is_none() && stood < u64::from(commitment.stay);
            if within {
                (Some(c), Reason::Stay)
            } else if candidates[h].score <= candidates[c].score + commitment.bonus {
                (Some(c), event.map_or(Reason::Bonus, Reason::Event))
            } else {
                (Some(h), event.map_or(Reason::Highest, Reason::Event))
            }
        }
        (Some(h), _) => (
            Some(h),
            if free && wake == Some(Wake::Done) {
                Reason::Done
            } else {
                event.map_or(Reason::Highest, Reason::Event)
            },
        ),
    };
    match winner {
        Some(w) => choice.set(candidates[w].option, candidates[w].about, tick),
        None => {
            if choice.option.is_some() {
                choice.previous = choice.option;
                choice.option = None;
                choice.about = About::Nothing;
                choice.since = tick;
                choice.changed = true;
            }
        }
    }
    if let Some(why) = why {
        why.character = character;
        why.tick = tick;
        why.elapsed = view.elapsed;
        why.candidates.clone_from(&scoring.candidates);
        why.winner = winner;
        why.highest = highest;
        why.before = before;
        why.reason = Some(reason);
        why.stood = (reason == Reason::Stay).then_some((stood, commitment.stay));
        why.kept_by_bonus =
            reason != Reason::Stay && winner.is_some() && winner == current && winner != highest;
        why.bonus = commitment.bonus;
    }
    true
}

fn encode_option(option: Option<OptionId>, digest: &mut Digest<'_>) {
    match option {
        Some(OptionId(id)) => {
            true.encode(digest);
            id.encode(digest);
        }
        None => false.encode(digest),
    }
}

fn decode_option(reader: &mut StateReader<'_>) -> Result<Option<OptionId>, StateDecodeError> {
    Ok(if bool::decode(reader)? {
        Some(OptionId(u16::decode(reader)?))
    } else {
        None
    })
}

impl StateEncode for About {
    fn encode(&self, digest: &mut Digest<'_>) {
        match *self {
            Self::Nothing => 0_u8.encode(digest),
            Self::Entity(Entity(slot)) => {
                1_u8.encode(digest);
                slot.encode(digest);
            }
            Self::Spot(spot) => {
                2_u8.encode(digest);
                spot.encode(digest);
            }
            Self::Point { order, place } => {
                3_u8.encode(digest);
                order.encode(digest);
                [place.x, place.y, place.z].encode(digest);
            }
            Self::Percept { id, place } => {
                4_u8.encode(digest);
                id.encode(digest);
                [place.x, place.y, place.z].encode(digest);
            }
        }
    }

    fn is_finite(&self) -> bool {
        match *self {
            Self::Point { place, .. } | Self::Percept { place, .. } => {
                place.x.is_finite() && place.y.is_finite() && place.z.is_finite()
            }
            Self::Nothing | Self::Entity(_) | Self::Spot(_) => true,
        }
    }
}

impl StateDecode for About {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Nothing,
            1 => Self::Entity(Entity(u32::decode(reader)?)),
            2 => Self::Spot(SpotRef::decode(reader)?),
            3 => {
                let order = u16::decode(reader)?;
                let [x, y, z] = <[Number; 3]>::decode(reader)?;
                Self::Point {
                    order,
                    place: Vector3::new(x, y, z),
                }
            }
            4 => {
                let id = PerceptId::decode(reader)?;
                let [x, y, z] = <[Number; 3]>::decode(reader)?;
                Self::Percept {
                    id,
                    place: Vector3::new(x, y, z),
                }
            }
            _ => return Err(StateDecodeError::Invalid),
        })
    }
}

impl StateEncode for Choice {
    fn encode(&self, digest: &mut Digest<'_>) {
        encode_option(self.option, digest);
        self.about.encode(digest);
        self.since.encode(digest);
        encode_option(self.previous, digest);
        self.changed.encode(digest);
        self.number.encode(digest);
        self.last.encode(digest);
        match self.wake {
            None => 0_u8.encode(digest),
            Some(Wake::Event(e)) => {
                1_u8.encode(digest);
                e.encode(digest);
            }
            Some(Wake::Done) => 2_u8.encode(digest),
            Some(Wake::LetGo) => 3_u8.encode(digest),
        }
        self.held.encode(digest);
    }
}

impl StateDecode for Choice {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self {
            option: decode_option(reader)?,
            about: About::decode(reader)?,
            since: u64::decode(reader)?,
            previous: decode_option(reader)?,
            changed: bool::decode(reader)?,
            number: u32::decode(reader)?,
            last: u64::decode(reader)?,
            wake: match u8::decode(reader)? {
                0 => None,
                1 => Some(Wake::Event(u16::decode(reader)?)),
                2 => Some(Wake::Done),
                3 => Some(Wake::LetGo),
                _ => return Err(StateDecodeError::Invalid),
            },
            held: bool::decode(reader)?,
        })
    }
}

/// Run one character's turn of the think pass under simulation level of detail.
///
/// Dormant characters are never scored. Full, Reduced and Far characters are scored at their
/// tier's cadence (or immediately when marked to think now, such as on waking), and the scoring
/// function receives the exact ticks since the last scoring in [`ThinkView::elapsed`]. Records
/// the run in `tier_counts.think`.
pub fn think_tiered(
    character: Entity,
    choice: &mut Choice,
    tiered: (Tier, &TierConfig, &mut TierCounts),
    tick: u64,
    mind: &Mind<'_>,
    scoring: (&mut Scoring, Option<&mut Why>),
    score: impl FnOnce(&ThinkView, &mut Scoring),
) -> bool {
    let (tier, config, tier_counts) = tiered;
    let (scoring, why) = scoring;
    let Some(cadence) = config.think_cadence(tier, mind.cadence) else {
        choice.changed = false;
        return false;
    };
    let tiered_mind = Mind { cadence, ..*mind };
    let ran = think(character, choice, tick, &tiered_mind, scoring, score, why);
    if ran {
        tier_counts.think[tier.index()] += 1;
    }
    ran
}

impl StateEncode for ThinkCounter {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.0.encode(digest);
    }
    fn is_finite(&self) -> bool {
        true
    }
}

impl StateDecode for ThinkCounter {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        Ok(Self(u32::decode(reader)?))
    }
}
