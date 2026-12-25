//! What is said once of whoever has been held up for some seconds.

use std::{cell::RefCell, collections::BTreeMap};

use crate::{Entity, Seconds, Tick, Vec3};

use super::walk::HELD;

/// How long somebody is held up before that is said.
const LONG: Seconds = Seconds::lit(5.0);
/// How many lines are said in one run of a game. By then its maker knows, and asks the tools.
const LINES: usize = 40;

thread_local! {
    /// Since which tick each one who is held up has been, and whether that was said. It is no part of
    /// the world, and a rewind only has something said a little later.
    static SAID: RefCell<Said> = RefCell::default();
}

#[derive(Default)]
struct Said {
    held: BTreeMap<Entity, (u64, bool)>,
    /// Who was held up by whom, and is not told of again.
    pairs: Vec<(Entity, Option<Entity>)>,
}

/// Note whether somebody is held up in this tick, and say it once he has been for long. `by` says where
/// he goes and who or what is in his way, or nothing when that has been told already.
pub(super) fn note(
    who: Entity,
    stuck: bool,
    tick: Tick,
    by: impl FnOnce() -> Option<(Vec3, Option<Entity>)>,
) {
    if let Some(line) = noted(who, stuck, (tick.number().0, tick.rate), by) {
        crate::notice::say(&line);
    }
}

fn noted(
    who: Entity,
    stuck: bool,
    (now, rate): (u64, u32),
    by: impl FnOnce() -> Option<(Vec3, Option<Entity>)>,
) -> Option<String> {
    SAID.with_borrow_mut(|said| {
        if !stuck {
            if !said.held.is_empty() {
                said.held.remove(&who);
            }
            return None;
        }
        let begun = now.saturating_sub(u64::from(HELD));
        let (since, told) = said.held.entry(who).or_insert((begun, false));
        // Another world's tick may be earlier.
        *since = (*since).min(begun);
        if *told || now - *since < LONG.ticks(rate) || said.pairs.len() >= LINES {
            return None;
        }
        *told = true;
        let since = *since;
        let (goal, by) = by()?;
        if said.pairs.contains(&(who, by)) {
            return None;
        }
        said.pairs.push((who, by));
        Some(line(who, since, goal, by))
    })
}

fn line(who: Entity, since: u64, goal: Vec3, by: Option<Entity>) -> String {
    let [x, y, z] = goal.f32().map(|axis| (axis * 100.0).round() / 100.0);
    let by = by.map_or_else(
        || "by nothing that has a collider".to_owned(),
        |by| format!("by {by:?}, which stands in its way"),
    );
    format!(
        "{who:?} has been held up on its way to ({x}, {y}, {z}) since tick {since} {by}. Ask thrum mcp's `minds` for the rest."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// He is told of once for each one who holds him up, and not for a moment's wait.
    #[test]
    fn who_is_held_up_is_told_of_once() {
        let [guard, player, crated] = [3, 7, 9].map(Entity);
        let mut said = Vec::new();
        let mut hold = |ticks: std::ops::Range<u64>, by: Option<Entity>| {
            for tick in ticks {
                let stuck = by.is_some();
                said.extend(noted(guard, stuck, (tick, 60), || Some((Vec3::X * 2, by))));
            }
        };
        hold(1_000..1_100, Some(player));
        hold(1_100..1_101, None);
        hold(1_200..2_000, Some(player));
        hold(2_000..2_001, None);
        hold(2_100..3_000, Some(player));
        hold(3_000..3_001, None);
        hold(3_100..4_000, Some(crated));
        let [first, second] = &said[..] else {
            panic!("{said:?}");
        };
        let since = |line: &str, tick: u64| line.contains(&format!("since tick {tick} "));
        assert!(
            since(first, 1_110) && first.contains("Entity(7)"),
            "{first}"
        );
        assert!(
            since(second, 3_010) && second.contains("Entity(9)"),
            "{second}"
        );
    }
}
