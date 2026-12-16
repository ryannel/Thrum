//! The standard order of the engine's NPC passes, as data, and the check that judges a list of
//! passes against it.

use std::fmt;

/// One of the engine's NPC passes, in standard order.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Pass {
    /// Simulation level of detail: cuts Reduced lists and skips the Dormant.
    Tiers,
    /// Gathers each group's neighbour lists.
    Neighbours,
    /// Renews percepts before anything decides on them.
    Senses,
    /// Scores options on this tick's percepts.
    Think,
    /// Runs the step of the choice made this tick.
    Act,
    /// Serves the goal a step or rule set this tick (NAVIGATION's and the host's).
    Routes,
    /// Walks toward this tick's corner.
    Steer,
    /// Corrects this tick's wanted velocity.
    Avoid,
    /// Moves the body by the final intent.
    Walk,
}

impl Pass {
    /// Plain name of the pass.
    pub const fn name(self) -> &'static str {
        STANDARD_ORDER[self.index()].name
    }

    /// Position in [`STANDARD_ORDER`].
    pub const fn index(self) -> usize {
        match self {
            Self::Tiers => 0,
            Self::Neighbours => 1,
            Self::Senses => 2,
            Self::Think => 3,
            Self::Act => 4,
            Self::Routes => 5,
            Self::Steer => 6,
            Self::Avoid => 7,
            Self::Walk => 8,
        }
    }

    /// Specification row in [`STANDARD_ORDER`].
    pub const fn spec(self) -> &'static PassSpec {
        &STANDARD_ORDER[self.index()]
    }
}

impl fmt::Display for Pass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Something a scene declares that requires a specific pass to be present.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum PassNeed {
    /// A neighbour group needs [`Pass::Neighbours`].
    Group,
    /// A group with local avoidance needs [`Pass::Avoid`].
    Avoidance,
    /// A character with senses needs [`Pass::Senses`].
    Senses,
    /// A scored choice needs [`Pass::Think`].
    Choice,
    /// A routine needs [`Pass::Act`].
    Routine,
}

impl PassNeed {
    /// Plain name of the declared thing.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Group => "a group",
            Self::Avoidance => "a group's avoidance",
            Self::Senses => "senses",
            Self::Choice => "a choice",
            Self::Routine => "a routine",
        }
    }

    /// The pass this declared thing requires.
    pub const fn pass(self) -> Pass {
        match self {
            Self::Group => Pass::Neighbours,
            Self::Avoidance => Pass::Avoid,
            Self::Senses => Pass::Senses,
            Self::Choice => Pass::Think,
            Self::Routine => Pass::Act,
        }
    }
}

impl fmt::Display for PassNeed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One row of [`STANDARD_ORDER`]: the pass, what it must follow, what declared thing needs it,
/// and one sentence saying what goes wrong when it is placed earlier.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PassSpec {
    /// The pass.
    pub pass: Pass,
    /// Its plain name.
    pub name: &'static str,
    /// The passes it must follow when those passes are present.
    pub after: &'static [Pass],
    /// The declared thing that requires this pass, if any.
    pub needed_by: Option<PassNeed>,
    /// One sentence explaining what goes wrong when this pass is placed earlier than what it
    /// follows.
    pub early_reason: &'static str,
}

/// The standard order of the nine NPC passes.
pub const STANDARD_ORDER: &[PassSpec] = &[
    PassSpec {
        pass: Pass::Tiers,
        name: "tiers",
        after: &[],
        needed_by: None,
        early_reason: "tiers is the first pass and has nothing before it",
    },
    PassSpec {
        pass: Pass::Neighbours,
        name: "neighbours",
        after: &[Pass::Tiers],
        needed_by: Some(PassNeed::Group),
        early_reason: "neighbours before tiers gathers lists before tiers have cut Reduced lists \
                       and removed the Dormant",
    },
    PassSpec {
        pass: Pass::Senses,
        name: "senses",
        after: &[Pass::Tiers, Pass::Neighbours],
        needed_by: Some(PassNeed::Senses),
        early_reason: "senses before neighbours read last tick's lists, so a character senses \
                       bodies where they were",
    },
    PassSpec {
        pass: Pass::Think,
        name: "think",
        after: &[Pass::Tiers, Pass::Neighbours, Pass::Senses],
        needed_by: Some(PassNeed::Choice),
        early_reason: "think before senses scores on last tick's percepts, so a character reacts a \
                       tick late",
    },
    PassSpec {
        pass: Pass::Act,
        name: "act",
        after: &[Pass::Tiers, Pass::Neighbours, Pass::Senses, Pass::Think],
        needed_by: Some(PassNeed::Routine),
        early_reason: "act before think runs last tick's choice, so a new choice waits a tick to \
                       begin",
    },
    PassSpec {
        pass: Pass::Routes,
        name: "routes",
        after: &[
            Pass::Tiers,
            Pass::Neighbours,
            Pass::Senses,
            Pass::Think,
            Pass::Act,
        ],
        needed_by: None,
        early_reason: "routes before act serves last tick's goal, so a step's route lags by a tick",
    },
    PassSpec {
        pass: Pass::Steer,
        name: "steer",
        after: &[
            Pass::Tiers,
            Pass::Neighbours,
            Pass::Senses,
            Pass::Think,
            Pass::Act,
            Pass::Routes,
        ],
        needed_by: None,
        early_reason: "steer before routes walks to last tick's corner instead of this tick's",
    },
    PassSpec {
        pass: Pass::Avoid,
        name: "avoid",
        after: &[
            Pass::Tiers,
            Pass::Neighbours,
            Pass::Senses,
            Pass::Think,
            Pass::Act,
            Pass::Routes,
            Pass::Steer,
        ],
        needed_by: Some(PassNeed::Avoidance),
        early_reason: "avoid before steer corrects last tick's wanted velocity, so every character \
                       lags its goal by a tick",
    },
    PassSpec {
        pass: Pass::Walk,
        name: "walk",
        after: &[
            Pass::Tiers,
            Pass::Neighbours,
            Pass::Senses,
            Pass::Think,
            Pass::Act,
            Pass::Routes,
            Pass::Steer,
            Pass::Avoid,
        ],
        needed_by: None,
        early_reason: "walk before avoid moves by the uncorrected velocity, so characters collide \
                       for a tick",
    },
];

/// One pass placed in a scene's pass list.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PassEntry {
    /// The pass.
    pub pass: Pass,
    /// Whether the game deliberately placed this pass out of the standard order.
    pub on_purpose: bool,
}

impl PassEntry {
    /// A pass placed normally.
    pub const fn new(pass: Pass) -> Self {
        Self {
            pass,
            on_purpose: false,
        }
    }

    /// A pass deliberately placed out of standard order.
    pub const fn on_purpose(pass: Pass) -> Self {
        Self {
            pass,
            on_purpose: true,
        }
    }
}

/// Which side of a pass a game's rule is tied to.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum PassTieSide {
    /// Directly before the pass.
    Before,
    /// Directly after the pass.
    After,
}

impl fmt::Display for PassTieSide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Before => f.write_str("before"),
            Self::After => f.write_str("after"),
        }
    }
}

/// A game's rule tied directly before or directly after one of the engine's passes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RuleTie {
    /// The game's name for the rule.
    pub rule: &'static str,
    /// The engine pass it is tied to.
    pub pass: Pass,
    /// Directly before or directly after `pass`.
    pub side: PassTieSide,
}

impl RuleTie {
    /// Tie `rule` directly before `pass`.
    pub const fn before(rule: &'static str, pass: Pass) -> Self {
        Self {
            rule,
            pass,
            side: PassTieSide::Before,
        }
    }

    /// Tie `rule` directly after `pass`.
    pub const fn after(rule: &'static str, pass: Pass) -> Self {
        Self {
            rule,
            pass,
            side: PassTieSide::After,
        }
    }
}

/// One item in a scene's full pass schedule: either an engine pass or a named game rule.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScheduleItem {
    /// One of the engine's passes.
    Pass(PassEntry),
    /// A named rule of the game's.
    Rule(&'static str),
}

impl ScheduleItem {
    /// An engine pass placed normally.
    pub const fn pass(pass: Pass) -> Self {
        Self::Pass(PassEntry::new(pass))
    }

    /// An engine pass deliberately placed out of standard order.
    pub const fn pass_on_purpose(pass: Pass) -> Self {
        Self::Pass(PassEntry::on_purpose(pass))
    }

    /// A named game rule.
    pub const fn rule(name: &'static str) -> Self {
        Self::Rule(name)
    }
}

/// Why a list of passes was refused against [`STANDARD_ORDER`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassOrderError {
    /// A pass was listed more than once.
    Duplicate {
        /// The repeated pass.
        pass: Pass,
    },
    /// A declared feature requires a pass that is absent from the list.
    Missing {
        /// The declared thing that needs the pass.
        need: PassNeed,
        /// The missing pass.
        pass: Pass,
    },
    /// A pass appears before an earlier pass it must follow, without being marked on purpose.
    OutOfOrder {
        /// The pass that belongs earlier in [`STANDARD_ORDER`].
        earlier: Pass,
        /// The pass that belongs later in [`STANDARD_ORDER`], placed before `earlier`.
        later: Pass,
        /// One sentence saying what goes wrong.
        reason: &'static str,
    },
    /// A rule is tied to a pass that is absent from the schedule.
    TiedPassMissing {
        /// The tied rule's name.
        rule: &'static str,
        /// The missing pass it was tied to.
        pass: Pass,
    },
    /// A tied rule does not stand directly beside its pass on the declared side.
    RuleNotBesidePass {
        /// The tied rule's name.
        rule: &'static str,
        /// The pass it is tied to.
        pass: Pass,
        /// Which side of `pass` it was tied to.
        side: PassTieSide,
    },
    /// A named rule was listed more than once.
    DuplicateRule {
        /// The repeated rule's name.
        rule: &'static str,
    },
}

impl fmt::Display for PassOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Duplicate { pass } => write!(f, "pass \"{pass}\" is listed more than once"),
            Self::Missing { need, pass } => {
                write!(f, "{need} requires the \"{pass}\" pass, which is missing")
            }
            Self::OutOfOrder {
                earlier,
                later,
                reason,
            } => write!(f, "\"{later}\" placed before \"{earlier}\": {reason}"),
            Self::TiedPassMissing { rule, pass } => {
                write!(
                    f,
                    "rule \"{rule}\" is tied to pass \"{pass}\", which is missing"
                )
            }
            Self::RuleNotBesidePass { rule, pass, side } => {
                write!(
                    f,
                    "rule \"{rule}\" must stand directly {side} pass \"{pass}\""
                )
            }
            Self::DuplicateRule { rule } => write!(f, "rule \"{rule}\" is listed more than once"),
        }
    }
}

impl std::error::Error for PassOrderError {}

/// Judge a list of passes against [`STANDARD_ORDER`] for a set of declared needs.
///
/// # Errors
/// Refuses duplicate passes, any missing pass required by `declared`, and any pass placed before a
/// pass it must follow unless that later pass is marked `on_purpose`.
pub fn check_pass_order(
    entries: &[PassEntry],
    declared: &[PassNeed],
) -> Result<(), PassOrderError> {
    let mut positions: [Option<usize>; 9] = [None; 9];
    let mut purposeful: [bool; 9] = [false; 9];
    for (idx, entry) in entries.iter().enumerate() {
        let slot = entry.pass.index();
        if positions[slot].is_some() {
            return Err(PassOrderError::Duplicate { pass: entry.pass });
        }
        positions[slot] = Some(idx);
        purposeful[slot] = entry.on_purpose;
    }
    for &need in declared {
        let pass = need.pass();
        if positions[pass.index()].is_none() {
            return Err(PassOrderError::Missing { need, pass });
        }
    }
    for spec in STANDARD_ORDER {
        let Some(later_pos) = positions[spec.pass.index()] else {
            continue;
        };
        if purposeful[spec.pass.index()] {
            continue;
        }
        for &earlier in spec.after {
            if let Some(earlier_pos) = positions[earlier.index()]
                && later_pos < earlier_pos
            {
                return Err(PassOrderError::OutOfOrder {
                    earlier,
                    later: spec.pass,
                    reason: spec.early_reason,
                });
            }
        }
    }
    Ok(())
}

/// Build a schedule in [`STANDARD_ORDER`] for the given subset of passes with game rules tied
/// directly before or after their target passes.
///
/// # Errors
/// Refuses duplicate passes, duplicate rule names, or a rule tied to a pass not in `passes`.
pub fn build_pass_schedule(
    passes: &[Pass],
    ties: &[RuleTie],
) -> Result<Vec<ScheduleItem>, PassOrderError> {
    let mut present = [false; 9];
    for &pass in passes {
        if present[pass.index()] {
            return Err(PassOrderError::Duplicate { pass });
        }
        present[pass.index()] = true;
    }
    for (i, tie) in ties.iter().enumerate() {
        if !present[tie.pass.index()] {
            return Err(PassOrderError::TiedPassMissing {
                rule: tie.rule,
                pass: tie.pass,
            });
        }
        if ties[..i].iter().any(|prev| prev.rule == tie.rule) {
            return Err(PassOrderError::DuplicateRule { rule: tie.rule });
        }
    }
    let mut out = Vec::with_capacity(passes.len() + ties.len());
    for spec in STANDARD_ORDER {
        if !present[spec.pass.index()] {
            continue;
        }
        for tie in ties {
            if tie.pass == spec.pass && tie.side == PassTieSide::Before {
                out.push(ScheduleItem::Rule(tie.rule));
            }
        }
        out.push(ScheduleItem::pass(spec.pass));
        for tie in ties {
            if tie.pass == spec.pass && tie.side == PassTieSide::After {
                out.push(ScheduleItem::Rule(tie.rule));
            }
        }
    }
    Ok(out)
}

/// Judge a schedule of engine passes and game rules against [`STANDARD_ORDER`], declared needs,
/// and declared rule ties.
///
/// # Errors
/// Refuses everything [`check_pass_order`] refuses, duplicate rule names, any rule tied to a pass
/// absent from `items`, and any tied rule not standing directly beside its pass on the declared
/// side.
pub fn check_pass_schedule(
    items: &[ScheduleItem],
    declared: &[PassNeed],
    ties: &[RuleTie],
) -> Result<(), PassOrderError> {
    let mut pass_entries = Vec::new();
    let mut pass_pos: [Option<usize>; 9] = [None; 9];
    let mut rule_positions: Vec<(&'static str, usize)> = Vec::new();

    for (idx, item) in items.iter().enumerate() {
        match *item {
            ScheduleItem::Pass(entry) => {
                if pass_pos[entry.pass.index()].is_some() {
                    return Err(PassOrderError::Duplicate { pass: entry.pass });
                }
                pass_pos[entry.pass.index()] = Some(idx);
                pass_entries.push(entry);
            }
            ScheduleItem::Rule(name) => {
                if rule_positions.iter().any(|&(r, _)| r == name) {
                    return Err(PassOrderError::DuplicateRule { rule: name });
                }
                rule_positions.push((name, idx));
            }
        }
    }

    check_pass_order(&pass_entries, declared)?;

    for tie in ties {
        let Some(p_idx) = pass_pos[tie.pass.index()] else {
            return Err(PassOrderError::TiedPassMissing {
                rule: tie.rule,
                pass: tie.pass,
            });
        };
        let Some(&(_, r_idx)) = rule_positions.iter().find(|&&(r, _)| r == tie.rule) else {
            return Err(PassOrderError::RuleNotBesidePass {
                rule: tie.rule,
                pass: tie.pass,
                side: tie.side,
            });
        };
        let beside = match tie.side {
            PassTieSide::Before => {
                r_idx < p_idx
                    && ((r_idx + 1)..p_idx).all(|mid| match items[mid] {
                        ScheduleItem::Rule(other) => ties.iter().any(|t| {
                            t.rule == other && t.pass == tie.pass && t.side == PassTieSide::Before
                        }),
                        ScheduleItem::Pass(_) => false,
                    })
            }
            PassTieSide::After => {
                r_idx > p_idx
                    && ((p_idx + 1)..r_idx).all(|mid| match items[mid] {
                        ScheduleItem::Rule(other) => ties.iter().any(|t| {
                            t.rule == other && t.pass == tie.pass && t.side == PassTieSide::After
                        }),
                        ScheduleItem::Pass(_) => false,
                    })
            }
        };
        if !beside {
            return Err(PassOrderError::RuleNotBesidePass {
                rule: tie.rule,
                pass: tie.pass,
                side: tie.side,
            });
        }
    }

    Ok(())
}
