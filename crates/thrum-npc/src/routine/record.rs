//! The record of what a character is doing (not world state), as plain data and as lines of text
//! beside [`Why`].

use std::fmt::Write as _;

use thrum_core::profile::Number;

use crate::{Entity, HostMoverReport, Names, SpotRef, Why, n};

use super::{
    types::{Ending, RoutineId},
    wants::ActivityId,
};

/// Maximum number of recent ended steps and routines kept in [`Doing`].
pub const MAX_RECENT: usize = 4;

/// One active step at a single nesting depth in [`Doing`].
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveStepRecord {
    /// Step name.
    pub name: &'static str,
    /// Ticks this step has run.
    pub elapsed_ticks: u64,
    /// Elapsed time in seconds.
    pub elapsed_seconds: Number,
    /// Time limit in ticks, if the step has one.
    pub limit_ticks: Option<u64>,
    /// Time limit in seconds, if the step has one.
    pub limit_seconds: Option<Number>,
    /// Whether this step holds the character's choice.
    pub holding_choice: bool,
    /// Optional repeat progress (`(done + 1, total)` for fixed-count repeats).
    pub repeat: Option<(u32, Option<u32>)>,
}

/// Active exit activity shown in [`Doing`].
#[derive(Clone, Debug, PartialEq)]
pub struct ExitRecord {
    /// Exit activity ID.
    pub activity: ActivityId,
    /// Ticks elapsed in the exit activity.
    pub elapsed_ticks: u32,
    /// Total ticks of the exit activity.
    pub total_ticks: u32,
    /// Name of the routine that will begin after the exit finishes, if known.
    pub next_routine: Option<&'static str>,
}

/// Snapshot of a character's currently running routine.
#[derive(Clone, Debug, PartialEq)]
pub struct RunningRecord {
    /// Running routine ID.
    pub routine: RoutineId,
    /// Running routine name.
    pub routine_name: &'static str,
    /// Active steps from outermost (index 0) to innermost (last).
    pub steps: Vec<ActiveStepRecord>,
    /// Active side step if an `Alongside` step is running.
    pub side: Option<ActiveStepRecord>,
    /// Active crossing name if a crossing or gate routine is running inside the current step.
    pub crossing_name: Option<&'static str>,
    /// Whether the active crossing currently holds the choice.
    pub crossing_holds_choice: bool,
    /// Spot held by the routine (or being walked to), if any.
    pub held_spot: Option<SpotRef>,
    /// Carried thing held by the routine, if any.
    pub carried: Option<Entity>,
    /// Body held by the routine, if any.
    pub held_body: Option<Entity>,
    /// Routine-wide time limit in seconds, if any.
    pub routine_elapsed_seconds: Number,
    /// Routine-wide time limit in seconds, if any.
    pub routine_limit_seconds: Option<Number>,
}

/// One recently ended step or routine.
#[derive(Clone, Debug, PartialEq)]
pub struct EndedRecord {
    /// Name of the step or routine that ended.
    pub name: &'static str,
    /// For a routine that failed or timed out, the step where it ended.
    pub at_step: Option<&'static str>,
    /// How it ended.
    pub ending: Ending,
    /// Tick on which it ended.
    pub tick: u64,
}

/// The record of what one character is doing after an act pass. Not world state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doing {
    /// The character.
    pub character: Entity,
    /// Tick of the act pass.
    pub tick: u64,
    /// Who moves this character's body on this tick, if reported.
    pub mover: Option<HostMoverReport>,
    /// Currently running routine, if any.
    pub running: Option<RunningRecord>,
    /// Active exit activity, if any.
    pub exit: Option<ExitRecord>,
    /// Last up to 4 steps that ended (most recent last).
    pub recent_steps: Vec<EndedRecord>,
    /// Last up to 4 routines that ended (most recent last).
    pub recent_routines: Vec<EndedRecord>,
}

impl Doing {
    /// Push a recently ended step, keeping at most [`MAX_RECENT`].
    pub(crate) fn push_step(&mut self, record: EndedRecord) {
        if self.recent_steps.len() >= MAX_RECENT {
            self.recent_steps.remove(0);
        }
        self.recent_steps.push(record);
    }

    /// Push a recently ended routine, keeping at most [`MAX_RECENT`].
    pub(crate) fn push_routine(&mut self, record: EndedRecord) {
        if self.recent_routines.len() >= MAX_RECENT {
            self.recent_routines.remove(0);
        }
        self.recent_routines.push(record);
    }

    /// Format this record as concise, human-readable lines of text.
    pub fn lines(&self, names: &RoutineNames<'_>) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(run) = &self.running {
            let mut line = format!("Routine: {}", run.routine_name);
            for step in &run.steps {
                let _ = write!(line, " -> {}", step.name);
                if let Some((current, total)) = step.repeat {
                    match total {
                        Some(total) => {
                            let _ = write!(line, " ({current} of {total})");
                        }
                        None => {
                            let _ = write!(line, " (pass {current})");
                        }
                    }
                }
            }
            if let Some(leaf) = run.steps.last() {
                match leaf.limit_seconds {
                    Some(limit) => {
                        let _ = write!(
                            line,
                            ", {} s of {} s",
                            one_decimal(leaf.elapsed_seconds),
                            one_decimal(limit)
                        );
                    }
                    None => {
                        let _ = write!(line, ", {} s", one_decimal(leaf.elapsed_seconds));
                    }
                }
                if leaf.holding_choice {
                    line.push_str(" [holds choice]");
                }
            }
            if let Some(limit) = run.routine_limit_seconds {
                let _ = write!(
                    line,
                    " (routine {} s of {} s)",
                    one_decimal(run.routine_elapsed_seconds),
                    one_decimal(limit)
                );
            }
            if let Some(spot) = run.held_spot {
                let _ = write!(line, ", holding {}", (names.spot)(spot));
            }
            if let Some(thing) = run.carried {
                let _ = write!(line, ", carrying {}", (names.entity)(thing));
            }
            if let Some(body) = run.held_body {
                let _ = write!(line, ", holding body {}", (names.entity)(body));
            }
            out.push(line);
            if let Some(cname) = run.crossing_name {
                let mut cline = format!("  crossing: {cname}");
                if run.crossing_holds_choice {
                    cline.push_str(" (crossing holds choice)");
                }
                out.push(cline);
            }
            if let Some(side) = &run.side {
                let mut sline = format!(
                    "  alongside: {}, {} s",
                    side.name,
                    one_decimal(side.elapsed_seconds)
                );
                if let Some(limit) = side.limit_seconds {
                    let _ = write!(sline, " of {} s", one_decimal(limit));
                }
                out.push(sline);
            }
        } else if let Some(exit) = &self.exit {
            let mut line = format!(
                "Routine: exiting {} ({} of {} ticks)",
                names.activity(exit.activity),
                exit.elapsed_ticks,
                exit.total_ticks
            );
            if let Some(next) = exit.next_routine {
                let _ = write!(line, ", next: {next}");
            }
            out.push(line);
        } else {
            out.push("Routine: idle".to_owned());
        }
        if let Some(mover) = self.mover {
            out.push(format!("Mover: {}", mover.label()));
        }

        if let Some(last) = self.recent_routines.last() {
            let mut line = format!("Last routine: {} ", last.name);
            format_ending(&mut line, last.ending, last.at_step, names.fail_reasons);
            let _ = write!(line, " (tick {})", last.tick);
            out.push(line);
        }
        if !self.recent_steps.is_empty() {
            let mut parts = Vec::with_capacity(self.recent_steps.len());
            for s in &self.recent_steps {
                let mut part = format!("{} ", s.name);
                format_ending(&mut part, s.ending, None, names.fail_reasons);
                parts.push(part);
            }
            out.push(format!("Recent steps: {}", parts.join("; ")));
        }
        out
    }
}

/// Names used to format [`Doing`] into plain English with no opaque IDs.
pub struct RoutineNames<'a> {
    /// Activity names indexed by `ActivityId`.
    pub activities: &'a [&'static str],
    /// Custom failure reason names indexed by `FailReason::Game`.
    pub fail_reasons: &'a [&'static str],
    /// Labels a spot, e.g. `"drinking spot 1"`.
    pub spot: &'a dyn Fn(SpotRef) -> String,
    /// Labels an entity (carried thing or held body), e.g. `"crate 1"`.
    pub entity: &'a dyn Fn(Entity) -> String,
}

/// Default entity label used when a scene has no custom entity labels.
pub fn default_entity_label(entity: Entity) -> String {
    format!("entity {}", entity.0)
}

impl RoutineNames<'_> {
    fn activity(&self, id: ActivityId) -> &'static str {
        self.activities
            .get(usize::from(id.0))
            .copied()
            .unwrap_or("activity")
    }
}

/// Format a character's choice record ([`Why`]) and routine record ([`Doing`]) together as one
/// readable account.
pub fn why_and_doing_lines(
    why: Option<&Why>,
    doing: Option<&Doing>,
    choice_names: &Names<'_>,
    routine_names: &RoutineNames<'_>,
) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(why) = why {
        lines.extend(why.lines(choice_names));
    }
    if let Some(doing) = doing {
        lines.extend(doing.lines(routine_names));
    }
    lines
}

/// Format a character's main choice and routine record with its overlay's scores and routine
/// printed underneath.
pub fn why_and_doing_with_overlay_lines(
    main: (Option<&Why>, Option<&Doing>, &Names<'_>, &RoutineNames<'_>),
    overlay: (Option<&Why>, Option<&Doing>, &Names<'_>, &RoutineNames<'_>),
) -> Vec<String> {
    let mut lines = why_and_doing_lines(main.0, main.1, main.2, main.3);
    let (ov_why, ov_doing, ov_names, ov_rnames) = overlay;
    if ov_why.is_some() || ov_doing.is_some() {
        lines.push("Overlay:".to_owned());
        if let Some(w) = ov_why {
            for line in w.lines(ov_names) {
                lines.push(format!("  {line}"));
            }
        }
        if let Some(d) = ov_doing {
            for line in d.lines(ov_rnames) {
                lines.push(format!("  {line}"));
            }
        }
    }
    lines
}

fn format_ending(
    out: &mut String,
    ending: Ending,
    at_step: Option<&'static str>,
    fail_reasons: &[&'static str],
) {
    match ending {
        Ending::Succeeded => out.push_str("succeeded"),
        Ending::Failed(reason) => {
            out.push_str("failed");
            if let Some(step) = at_step {
                let _ = write!(out, " at {step}");
            }
            let _ = write!(out, " ({})", reason.label(fail_reasons));
        }
        Ending::TimedOut => {
            out.push_str("timed out");
            if let Some(step) = at_step {
                let _ = write!(out, " at {step}");
            }
            out.push_str(" (time limit reached)");
        }
        Ending::Interrupted => {
            out.push_str("interrupted");
            if let Some(step) = at_step {
                let _ = write!(out, " at {step}");
            }
        }
    }
}

fn one_decimal(value: Number) -> String {
    let scaled = (value * n(10)).round().to_i32();
    let sign = if scaled < 0 { "-" } else { "" };
    let whole = scaled.unsigned_abs();
    format!("{sign}{}.{}", whole / 10, whole % 10)
}
