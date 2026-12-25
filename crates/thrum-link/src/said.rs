//! What a game's own code says while it runs, and how much of it a terminal shows.

use std::{collections::BTreeMap, fmt, time::Duration};

use serde::{Deserialize, Serialize};

/// What stands before a line of a program's output that is one [`Said`], as JSON.
pub const MARK: &str = "\u{1}said ";

/// What stands before a line that the engine itself says to the game's maker, as a JSON string.
pub const NOTICE: &str = "\u{1}told ";

/// The environment variable that tells a program that its standard output is read for these.
pub const VARIABLE: &str = "THRUM_SAID";

/// How long a place that has just been shown stays quiet, however much it says.
const QUIET: Duration = Duration::from_secs(1);

/// One line from the game's own code.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// Where in the game's source it was said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// The tick, for a rule, or the last one before the picture, for a frame function.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tick: Option<u64>,
    /// The rule or the frame function that said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// The entity it is about, as the tools write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity: Option<String>,
    /// What was said.
    pub text: String,
    /// How many more came from the same place in the same tick, and were not kept.
    #[serde(default, skip_serializing_if = "is_none")]
    pub more: u32,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
const fn is_none(count: &u32) -> bool {
    *count == 0
}

/// The last part of a rule's name, which is the function's own.
#[must_use]
pub fn short(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

impl fmt::Display for Said {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(at) = &self.at {
            write!(out, "{at}: ")?;
        }
        if let Some(tick) = self.tick {
            write!(out, "tick {tick}, ")?;
        }
        if let Some(rule) = &self.rule {
            write!(out, "{}", short(rule))?;
            out.write_str(if self.entity.is_some() { ", " } else { ": " })?;
        }
        if let Some(entity) = &self.entity {
            write!(out, "entity {entity}: ")?;
        }
        out.write_str(&self.text)?;
        if self.more > 0 {
            write!(out, " (and {} more from here in this tick)", self.more)?;
        }
        Ok(())
    }
}

/// Keeps a terminal readable. A place is shown at once when it speaks, and then once a second with its
/// newest line and how many there were.
#[derive(Debug, Default)]
pub struct Quiet(BTreeMap<String, Place>);

#[derive(Debug)]
struct Place {
    shown: Duration,
    waiting: u32,
    newest: Said,
}

impl Quiet {
    /// Hear a line, and say what to show for it now. The time is since anything in common.
    pub fn hear(&mut self, said: &Said, now: Duration) -> Option<String> {
        let key = said.at.clone().unwrap_or_else(|| said.text.clone());
        let Some(place) = self.0.get_mut(&key) else {
            let place = Place {
                shown: now,
                waiting: 0,
                newest: said.clone(),
            };
            self.0.insert(key, place);
            return Some(said.to_string());
        };
        place.newest.clone_from(said);
        place.waiting += 1;
        place.due(now)
    }

    /// What has waited long enough to be shown although its place says nothing more.
    pub fn due(&mut self, now: Duration) -> Vec<String> {
        let places = self.0.values_mut();
        places.filter_map(|place| place.due(now)).collect()
    }
}

impl Place {
    fn due(&mut self, now: Duration) -> Option<String> {
        if self.waiting == 0 || now.saturating_sub(self.shown) < QUIET {
            return None;
        }
        let others = std::mem::take(&mut self.waiting) - 1;
        self.shown = now;
        Some(match others {
            0 => self.newest.to_string(),
            others => format!("{} (the newest of {})", self.newest, others + 1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_that_speaks_every_tick_is_shown_once_a_second() {
        let mut quiet = Quiet::default();
        let mut shown = Vec::new();
        for tick in 0..120 {
            let said = Said {
                at: Some("src/rules.rs:4:9".into()),
                tick: Some(tick),
                rule: Some("marsh::rules::walk".into()),
                entity: Some("c".into()),
                text: format!("at {tick}"),
                more: 0,
            };
            shown.extend(quiet.hear(&said, Duration::from_millis(tick * 1000 / 60)));
        }
        assert_eq!(
            shown,
            [
                "src/rules.rs:4:9: tick 0, walk, entity c: at 0",
                "src/rules.rs:4:9: tick 60, walk, entity c: at 60 (the newest of 60)",
            ]
        );
        let late = quiet.due(Duration::from_secs(3));
        assert_eq!(
            late,
            ["src/rules.rs:4:9: tick 119, walk, entity c: at 119 (the newest of 59)"]
        );
    }
}
