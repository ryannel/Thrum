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

/// Note whether somebody is held up in this tick. `by` says where he goes and who is in his way.
pub(super) fn note(
    who: Entity,
    stuck: bool,
    tick: Tick,
    by: impl FnOnce() -> (Vec3, Option<Entity>),
) {
    let now = tick.number().0;
    let line = SAID.with_borrow_mut(|said| {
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
        if *told || now - *since < LONG.ticks(tick.rate) || said.pairs.len() >= LINES {
            return None;
        }
        *told = true;
        let since = *since;
        let (goal, by) = by();
        if said.pairs.contains(&(who, by)) {
            return None;
        }
        said.pairs.push((who, by));
        Some(line(who, since, goal, by))
    });
    if let Some(line) = line {
        crate::notice::say(&line);
    }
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
