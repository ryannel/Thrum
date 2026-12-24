//! What a capture films: how many pictures, how many a second, and what a player does meanwhile.

use std::{collections::BTreeMap, path::PathBuf, time::Duration};

use serde::Deserialize;
use serde_json::{Value, json};
use thrum_app::PointerEvent;

use super::super::super::hosted::DeviceEvent;
use crate::Key;

/// How long a key or a button is down when a script doesn't say.
const TAP: f64 = 0.1;
/// Two moments of a script that are this near are one.
const SAME: f64 = 1e-6;
const BUTTONS: [&str; 3] = ["left", "right", "middle"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    /// Pictures a second. The same script plays the same way at any rate.
    #[serde(default = "sixty")]
    rate: u32,
    frames: Option<u32>,
    seconds: Option<f64>,
    #[serde(default)]
    script: Vec<Line>,
    #[serde(default)]
    cues: BTreeMap<u32, Vec<Cue>>,
    #[serde(default)]
    skipped_fixed_intervals: BTreeMap<u32, u32>,
}

fn sixty() -> u32 {
    60
}

/// One thing a player does, at a moment in seconds.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    at: f64,
    #[serde(rename = "for")]
    lasts: Option<f64>,
    key: Option<String>,
    button: Option<String>,
    #[serde(rename = "move")]
    moved: Option<[f32; 2]>,
    point: Option<[f32; 2]>,
}

/// What a proof does before one picture, which it counts from 0.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Cue {
    Key(String, bool),
    Rewind(usize),
    Edit {
        original: PathBuf,
        replacement: PathBuf,
        asset: String,
    },
    Discard,
}

enum What {
    Key(String, Key),
    Button(String, usize),
    Move([f32; 2]),
    Point([f32; 2]),
}

struct Act {
    from: f64,
    to: f64,
    what: What,
    /// How far it has come.
    stage: Stage,
}

#[derive(PartialEq)]
enum Stage {
    Waiting,
    Down,
    Over,
}

pub(super) struct CapturePlan {
    /// The time from one picture to the next.
    pub(super) interval: Duration,
    pub(super) rate: u32,
    pub(super) frames: u32,
    pub(super) cues: BTreeMap<u32, Vec<Cue>>,
    pub(super) skipped_fixed_intervals: BTreeMap<u32, u32>,
    acts: Vec<Act>,
}

impl Default for CapturePlan {
    fn default() -> Self {
        Self::read(b"{}").expect("an empty plan")
    }
}

impl CapturePlan {
    pub(super) fn read(text: &[u8]) -> Result<Self, String> {
        let plan: Written = serde_json::from_slice(text).map_err(|error| error.to_string())?;
        if !(1..=240).contains(&plan.rate) {
            return Err(format!(
                "rate is {}, and a film has 1 to 240 pictures a second",
                plan.rate
            ));
        }
        let acts = plan
            .script
            .into_iter()
            .enumerate()
            .map(|(nth, line)| line.act().map_err(|why| format!("script[{nth}]: {why}")))
            .collect::<Result<Vec<_>, _>>()?;
        let end = acts.iter().map(|act| act.to).fold(0.0, f64::max);
        let most = plan.rate * 60;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a count that is out of range is refused below"
        )]
        let lasting = |seconds: f64| (seconds * f64::from(plan.rate) - SAME).ceil().max(0.0) as u32;
        let frames = match (plan.frames, plan.seconds) {
            (Some(_), Some(_)) => {
                return Err("give the length as frames or as seconds, not both".into());
            }
            (Some(frames), None) => frames,
            (None, Some(seconds)) => lasting(seconds),
            // What the last act led to is on the film as well.
            (None, None) if !acts.is_empty() => lasting(end + 0.5),
            (None, None) => 128,
        };
        if !(1..=most).contains(&frames) {
            return Err(format!(
                "the film would have {frames} pictures, and at {} a second one has 1 to {most}, which is a minute",
                plan.rate
            ));
        }
        Ok(Self {
            interval: Duration::from_nanos(1_000_000_000_u64.div_ceil(plan.rate.into())),
            rate: plan.rate,
            frames,
            cues: plan.cues,
            skipped_fixed_intervals: plan.skipped_fixed_intervals,
            acts,
        })
    }

    /// Whether the player has a hand on the mouse, and so lets a game hold its pointer.
    pub(super) fn uses_mouse(&self) -> bool {
        self.acts
            .iter()
            .any(|act| matches!(act.what, What::Button(..) | What::Move(_)))
    }

    /// What the player does before a picture that covers this stretch of time, in seconds, and how
    /// the record says it.
    pub(super) fn between(&mut self, from: f64, to: f64) -> Vec<(DeviceEvent, Value)> {
        let mut now = Vec::new();
        // A button let go comes first and one pressed last, so that a shot goes where the mouse was
        // moved to.
        for act in &mut self.acts {
            if act.stage == Stage::Down && act.to <= from + SAME {
                act.stage = Stage::Over;
                now.extend(act.press(false));
            }
        }
        for act in &mut self.acts {
            if act.stage == Stage::Over {
                continue;
            }
            match act.what {
                What::Point(at) if act.from <= from + SAME => {
                    act.stage = Stage::Over;
                    now.push((
                        DeviceEvent::Pointer(PointerEvent::Position(at)),
                        json!({"point": at}),
                    ));
                }
                What::Move(whole) => {
                    let share = act.share(from, to);
                    if share > 0.0 {
                        #[expect(clippy::cast_possible_truncation, reason = "a share of one")]
                        let part = whole.map(|axis| axis * share as f32);
                        now.push((
                            DeviceEvent::Pointer(PointerEvent::Motion(part)),
                            json!({"move": part}),
                        ));
                    }
                }
                _ => {}
            }
        }
        for act in &mut self.acts {
            if act.stage == Stage::Waiting
                && act.from <= from + SAME
                && let Some(pressed) = act.press(true)
            {
                act.stage = Stage::Down;
                now.push(pressed);
            }
        }
        now
    }
}

impl Act {
    fn press(&self, down: bool) -> Option<(DeviceEvent, Value)> {
        match &self.what {
            What::Key(name, key) => Some((
                DeviceEvent::Key(*key, down),
                json!({"key": name, "down": down}),
            )),
            What::Button(name, button) => Some((
                DeviceEvent::Pointer(PointerEvent::Button(*button, down)),
                json!({"button": name, "down": down}),
            )),
            What::Move(_) | What::Point(_) => None,
        }
    }

    /// How much of the act falls in a stretch of time.
    fn share(&mut self, from: f64, to: f64) -> f64 {
        let whole = self.to - self.from;
        if whole <= SAME {
            if self.from > from + SAME {
                return 0.0;
            }
            self.stage = Stage::Over;
            return 1.0;
        }
        if self.to <= to {
            self.stage = Stage::Over;
        }
        ((self.to.min(to) - self.from.max(from)) / whole).max(0.0)
    }
}

impl Line {
    fn act(self) -> Result<Act, String> {
        let lasts = self.lasts;
        for (name, seconds) in [("at", Some(self.at)), ("for", lasts)] {
            if seconds.is_some_and(|seconds| !(0.0..=60.0).contains(&seconds)) {
                return Err(format!("{name} is in seconds, from 0 to 60"));
            }
        }
        let known: Vec<_> = Key::names().collect();
        let mut acts = Vec::new();
        if let Some(name) = self.key {
            let key = Key::named(&name).ok_or_else(|| {
                format!(
                    "{}. A key is named as the game binds it, such as W, Space or Left",
                    crate::content::missing(
                        "key",
                        &name,
                        crate::content::nearest(&name, known.iter().copied())
                    )
                )
            })?;
            acts.push((What::Key(name, key), lasts.unwrap_or(TAP)));
        }
        if let Some(name) = self.button {
            let button = BUTTONS
                .iter()
                .position(|known| *known == name)
                .ok_or_else(|| format!("unknown button {name:?}. It is left, right or middle"))?;
            acts.push((What::Button(name, button), lasts.unwrap_or(TAP)));
        }
        if let Some(moved) = self.moved {
            acts.push((What::Move(moved), lasts.unwrap_or(0.0)));
        }
        if let Some(point) = self.point {
            acts.push((What::Point(point), 0.0));
        }
        let (Some((what, lasts)), true) = (acts.pop(), acts.is_empty()) else {
            return Err("a line has one of key, button, move and point".into());
        };
        Ok(Act {
            from: self.at,
            to: self.at + lasts,
            what,
            stage: Stage::Waiting,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{CapturePlan, DeviceEvent, PointerEvent};

    const THROW: &str = r#"
        "script": [
            {"at": 0.0, "for": 0.5, "key": "W"},
            {"at": 0.2, "for": 0.5, "move": [120, -30]},
            {"at": 1.0, "button": "left"}
        ]"#;

    /// Each press and release with the moment it comes at, and the whole of what the mouse moved.
    fn played(rate: u32) -> (Vec<(String, f64)>, [f32; 2], u32) {
        let mut plan =
            CapturePlan::read(format!("{{\"rate\": {rate}, {THROW}}}").as_bytes()).unwrap();
        assert!(plan.uses_mouse());
        let (mut presses, mut moved) = (Vec::new(), [0.0; 2]);
        for frame in 0..plan.frames {
            let [from, to] = [frame, frame + 1].map(|at| f64::from(at) / f64::from(rate));
            for (event, record) in plan.between(from, to) {
                if let DeviceEvent::Pointer(PointerEvent::Motion([x, y])) = event {
                    moved = [moved[0] + x, moved[1] + y];
                } else {
                    presses.push((record.to_string(), from));
                }
            }
        }
        (presses, moved, plan.frames)
    }

    #[test]
    fn a_script_plays_the_same_at_every_rate() {
        for rate in [30, 60, 120] {
            let (presses, [x, y], frames) = played(rate);
            let expected = [
                (r#"{"down":true,"key":"W"}"#, 0.0),
                (r#"{"down":false,"key":"W"}"#, 0.5),
                (r#"{"button":"left","down":true}"#, 1.0),
                (r#"{"button":"left","down":false}"#, 1.1),
            ];
            assert_eq!(presses.len(), expected.len(), "{rate}: {presses:?}");
            for ((said, at), (what, when)) in presses.iter().zip(expected) {
                assert_eq!(said, what);
                assert!((at - when).abs() < 1e-6, "{rate}: {said} at {at}");
            }
            assert!(
                (x - 120.0).abs() < 1e-3 && (y + 30.0).abs() < 1e-3,
                "{rate}: {x}, {y}"
            );
            // The last act ends at 1.1 s, and half a second of what came of it follows.
            assert_eq!(frames, rate * 16 / 10);
        }
    }

    #[test]
    fn a_plan_says_what_it_did_not_understand() {
        for (plan, says) in [
            (
                r#"{"script": [{"at": 1, "key": "Spcae"}]}"#,
                "script[0]: unknown key \"Spcae\"; nearest name is \"Space\"",
            ),
            (
                r#"{"script": [{"at": 1, "button": "fire"}]}"#,
                "left, right or middle",
            ),
            (
                r#"{"script": [{"at": 1}]}"#,
                "one of key, button, move and point",
            ),
            (
                r#"{"script": [{"at": 1, "key": "W", "button": "left"}]}"#,
                "one of key",
            ),
            (r#"{"script": [{"at": -1, "key": "W"}]}"#, "in seconds"),
            (r#"{"fps": 120}"#, "unknown field `fps`"),
            (r#"{"rate": 0}"#, "1 to 240 pictures a second"),
            (r#"{"rate": 30, "frames": 1801}"#, "which is a minute"),
            (r#"{"seconds": 2, "frames": 10}"#, "not both"),
        ] {
            let refused = CapturePlan::read(plan.as_bytes()).err().expect(plan);
            assert!(refused.contains(says), "{plan}: {refused}");
        }
    }

    #[test]
    fn a_film_without_a_script_keeps_its_length_and_rate() {
        let plan = CapturePlan::default();
        assert_eq!((plan.frames, plan.interval.as_nanos()), (128, 16_666_667));
        assert!(!plan.uses_mouse());
    }
}
