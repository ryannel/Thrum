//! What the person at the screen and the tools beside it point at.
//!
//! Every question is a pixel of the next picture. The renderer answers it a few pictures later, and
//! the host then says what the things there are to the game. Nothing here moves until somebody asks.

use std::collections::VecDeque;

use serde_json::{Value, json};
use thrum_render::pick::{PickAsk, Thing};

/// Pictures from one look under a still pointer to the next, since what is under it may move.
const LOOK_AGAIN: u32 = 6;
/// Pictures after which a question is lost: the device that had it is gone.
const LOST: u32 = 600;
/// The most questions that wait. An agent asks one at a time, and a person's pointer keeps one.
const MOST_WAITING: usize = 16;

/// How long a tool's words stay on the picture.
const WORDS: std::time::Duration = std::time::Duration::from_secs(5);

/// Who asks, and what for.
#[derive(Clone, Debug)]
pub(crate) enum Asker {
    /// A request of a tool.
    Tool {
        id: u64,
        /// Mark the thing for the person at the screen.
        show: bool,
        /// Explain the pixel's light as well, and with each part of the picture left out or not.
        light: Option<bool>,
    },
    /// The person's pointer, and whether it was pressed.
    Person { pressed: bool },
}

#[derive(Clone, Debug)]
pub(crate) struct Question {
    pub(crate) ask: PickAsk,
    pub(crate) by: Asker,
}

/// A thing with a frame round it in the window.
#[derive(Clone, Debug)]
pub(crate) struct Mark {
    /// Everything it is drawn as. Its frame goes round them all.
    pub(crate) things: Vec<Thing>,
    /// The entity it follows, however it is drawn.
    pub(crate) entity: Option<crate::Entity>,
    pub(crate) label: String,
    pub(crate) by: By,
    /// The pixel that was pointed at.
    pub(crate) at: Option<[u32; 2]>,
    /// Its frame on the last picture, in pixels: left, top, right and bottom.
    pub(crate) bounds: Option<[f32; 4]>,
    /// Whether a picture has been drawn since, so that its frame is where the thing is.
    pub(crate) placed: bool,
}

/// Whose mark it is. Each has one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum By {
    /// What the person's pointer is over.
    Hover,
    /// What the person chose.
    Person,
    /// What an agent shows the person.
    Agent,
    /// Words of a tool, which go by themselves.
    Notice,
}

#[derive(Default)]
pub(crate) struct Pointing {
    /// The subscription for which the person's pointer picks things and does not play.
    on: Option<u64>,
    /// When the words of a tool came up.
    said: Option<super::Instant>,
    pointer: Option<[u32; 2]>,
    pressed: bool,
    /// Pictures since the person's pointer was last asked about.
    waited: u32,
    waiting: VecDeque<Question>,
    /// Pictures for which a tool's question has waited for what they lacked.
    held: u32,
    /// The one that the renderer has.
    asked: Option<Question>,
    /// Pictures since that one was asked.
    out: u32,
    last: u64,
    /// What the person points at, and what the person chose.
    over: Option<Value>,
    chosen: Option<Value>,
    pub(crate) marks: Vec<Mark>,
}

impl Pointing {
    pub(crate) const fn on(&self) -> Option<u64> {
        self.on
    }

    /// Have the person's pointer pick, or play again. What was chosen stays known.
    pub(crate) fn turn(&mut self, on: Option<u64>) {
        self.on = on;
        self.pressed = false;
        self.pointer = None;
        self.over = None;
        self.marks.retain(|mark| mark.by != By::Hover);
        if on.is_none() {
            self.marks.retain(|mark| mark.by != By::Person);
        }
    }

    /// The person's pointer went to a place of the picture, in its pixels.
    pub(crate) fn moved(&mut self, to: [u32; 2]) {
        if self.pointer != Some(to) {
            self.pointer = Some(to);
            self.waited = LOOK_AGAIN;
        }
    }

    pub(crate) fn pressed(&mut self) {
        self.pressed = self.pointer.is_some();
    }

    /// Ask for a tool. It is refused while too many wait.
    pub(crate) fn ask(&mut self, pixel: [u32; 2], by: Asker) -> bool {
        if self.waiting.len() >= MOST_WAITING {
            return false;
        }
        let question = self.question(pixel, by);
        self.waiting.push_back(question);
        true
    }

    fn question(&mut self, pixel: [u32; 2], by: Asker) -> Question {
        self.last += 1;
        Question {
            ask: PickAsk {
                id: self.last,
                pixel,
                interface: None,
            },
            by,
        }
    }

    /// The question for the picture that was just drawn, if there is one and no other is out.
    ///
    /// A tool's waits for a picture that is `whole`, as a picture that it takes does: it cannot see
    /// that a model is still on its way. The person can.
    pub(crate) fn next(&mut self, whole: bool) -> Option<PickAsk> {
        self.waited = self.waited.saturating_add(1);
        self.out = self.out.saturating_add(1);
        if self.asked.is_some() && self.out < LOST {
            return None;
        }
        self.held = if whole || self.waiting.is_empty() {
            0
        } else {
            self.held.saturating_add(1)
        };
        let whole = whole || self.held > LOST;
        let question = if let Some(pixel) = self.pointer.filter(|_| self.pressed) {
            self.pressed = false;
            Some(self.question(pixel, Asker::Person { pressed: true }))
        } else if whole && let Some(waiting) = self.waiting.pop_front() {
            Some(waiting)
        } else {
            let pointer = self.pointer.filter(|_| self.waited > LOOK_AGAIN);
            pointer.map(|pixel| self.question(pixel, Asker::Person { pressed: false }))
        }?;
        if matches!(question.by, Asker::Person { .. }) {
            self.waited = 0;
        }
        let ask = question.ask;
        self.asked = Some(question);
        self.out = 0;
        Some(ask)
    }

    /// The question that an answer belongs to.
    pub(crate) fn answered(&mut self, id: u64) -> Option<Question> {
        self.asked.take_if(|question| question.ask.id == id)
    }

    /// Keep what the person's pointer found.
    pub(crate) fn found(&mut self, pressed: bool, answer: Value, mark: Option<Mark>) {
        if self.on.is_none() {
            return;
        }
        let by = if pressed { By::Person } else { By::Hover };
        self.marks.retain(|old| old.by != by);
        // One frame is enough round what is chosen.
        let known = |old: &Mark| {
            mark.as_ref()
                .is_some_and(|new| old.by == By::Person && old.things == new.things)
        };
        if pressed {
            self.marks.retain(|old| old.by != By::Hover);
            self.chosen = Some(answer);
            self.marks.extend(mark);
        } else {
            self.over = Some(answer);
            if !self.marks.iter().any(known) {
                self.marks.extend(mark);
            }
        }
    }

    /// Show words over the picture for a few seconds, in the place of any before them.
    pub(crate) fn say(&mut self, text: String) {
        self.marks.retain(|old| old.by != By::Notice);
        self.marks.push(Mark {
            things: Vec::new(),
            entity: None,
            label: text,
            by: By::Notice,
            at: Some([0, 0]),
            bounds: None,
            // Words have no thing to wait for.
            placed: true,
        });
        self.said = Some(super::Instant::now());
    }

    /// Take away words that have been read by now.
    pub(crate) fn forget_words(&mut self) {
        if self.said.is_some_and(|said| said.elapsed() > WORDS) {
            self.said = None;
            self.marks.retain(|old| old.by != By::Notice);
        }
    }

    /// Have an agent's thing marked, or nothing.
    pub(crate) fn show(&mut self, mark: Option<Mark>) {
        self.marks.retain(|old| old.by != By::Agent);
        self.marks.extend(mark);
    }

    /// Whether a mark waits for a picture that tells where it is.
    pub(crate) fn unplaced(&self) -> bool {
        self.marks.iter().any(|mark| !mark.placed)
    }

    /// What the person points at: what was chosen, and what is under the pointer now.
    pub(crate) fn read(&self) -> Value {
        json!({"pointing": self.on.is_some(), "chosen": self.chosen, "under_pointer": self.over})
    }

    pub(crate) fn has_pointed(&self) -> bool {
        self.chosen.is_some() || self.over.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(name: &str) -> (Value, Option<Mark>) {
        let mark = Mark {
            things: vec![Thing::System(name.into())],
            entity: None,
            label: name.to_owned(),
            by: By::Hover,
            at: None,
            bounds: None,
            placed: false,
        };
        (json!(name), Some(mark))
    }

    #[test]
    fn a_pointer_asks_only_while_it_picks_and_one_question_is_out_at_a_time() {
        let mut pointing = Pointing::default();
        assert!(pointing.next(true).is_none());
        pointing.turn(Some(1));
        pointing.moved([4, 5]);
        let first = pointing.next(true).expect("the pointer moved");
        assert_eq!(first.pixel, [4, 5]);
        assert!(pointing.next(true).is_none(), "one is out");
        pointing.pressed();
        let asked = pointing.answered(first.id).expect("the same question");
        assert!(matches!(asked.by, Asker::Person { pressed: false }));
        assert!(pointing.answered(first.id).is_none());

        // A press goes before what a tool asks, and a tool before another look at the same place.
        let tool = Asker::Tool {
            id: 9,
            show: false,
            light: None,
        };
        assert!(pointing.ask([1, 1], tool));
        let press = pointing.next(true).expect("the press");
        assert_eq!(press.pixel, [4, 5]);
        pointing.answered(press.id);
        assert!(pointing.next(false).is_none(), "its picture lacks a model");
        let tool = pointing.next(true).expect("the tool");
        assert_eq!(tool.pixel, [1, 1]);
        pointing.answered(tool.id);
        let looks = (0..=LOOK_AGAIN).filter_map(|_| pointing.next(true)).count();
        assert_eq!(looks, 1, "what is under a still pointer may move");
    }

    #[test]
    fn what_the_person_chose_stays_known_after_the_pointer_plays_again() {
        let mut pointing = Pointing::default();
        pointing.turn(Some(1));
        let (fox, mark) = found("fox");
        pointing.found(false, fox.clone(), mark.clone());
        assert_eq!(pointing.marks.len(), 1);
        let chosen = mark.map(|mark| Mark {
            by: By::Person,
            ..mark
        });
        pointing.found(true, fox, chosen.clone());
        assert_eq!(pointing.marks.len(), 1, "one frame round one thing");
        let shown = chosen.map(|mark| Mark {
            by: By::Agent,
            ..mark
        });
        pointing.show(shown);
        pointing.turn(None);
        assert_eq!(pointing.read()["chosen"], "fox");
        assert_eq!(pointing.marks.len(), 1, "the agent's stays");
        let (late, mark) = found("late");
        pointing.found(false, late, mark);
        assert!(pointing.read()["under_pointer"].is_null());
    }
}
