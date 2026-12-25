//! The steps that figures took lately, for whoever looks for the one that went wrong.
use std::collections::{HashMap, VecDeque};

use crate::{Entity, FigureLook};

/// Steps are kept for so many ticks: eight seconds of the usual sixty.
const KEPT: u64 = 480;
/// The most of them, for a crowd.
const MOST: usize = 4_096;
/// The feet that a picture asks the ground about. A crowd takes turns.
pub(super) const ASKED: usize = 8;

/// The worst that something was while a foot was down, in metres, and at which tick.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::game) struct Worst {
    pub(in crate::game) by: f32,
    pub(in crate::game) at: u64,
}

impl Worst {
    fn note(&mut self, by: f32, at: u64) {
        if by.abs() > self.by.abs() {
            *self = Self { by, at };
        }
    }
}

/// One foot from when it came down until it was let go.
#[derive(Clone, Debug)]
pub(in crate::game) struct Step {
    pub(in crate::game) who: Entity,
    pub(in crate::game) foot: usize,
    /// The clips that it walked by and did something over it by.
    pub(in crate::game) clip: String,
    pub(in crate::game) act: Option<String>,
    /// The first tick and the last at which a picture had it down.
    pub(in crate::game) ticks: [u64; 2],
    /// How far it slid, and how far it was off the ground or, under zero, in it.
    pub(in crate::game) slide: Worst,
    pub(in crate::game) gap: Worst,
}

impl Step {
    /// How far off it was in the worse of the two.
    fn off(&self) -> f32 {
        self.slide.by.max(self.gap.by.abs())
    }
}

/// Every step of the last seconds, those that are over in the order in which they ended.
#[derive(Clone, Default)]
pub(super) struct Lately {
    over: VecDeque<Step>,
    down: HashMap<(Entity, usize), Step>,
    /// Whose turn it is to be asked about the ground.
    pub(super) turn: usize,
}

impl Lately {
    /// Take what a picture of `tick` had of one figure. The gap of a foot whose turn it was not is
    /// zero.
    pub(super) fn note(&mut self, who: Entity, look: &FigureLook, tick: u64) {
        for (foot, now) in look.feet.iter().enumerate() {
            let known = self.down.get(&(who, foot));
            // It came down anew if it was up, or where the world went back to an earlier tick.
            let same = known.is_some_and(|step| {
                now.planted && step.ticks[1] <= tick && (now.slide > 0.0 || step.slide.by < 0.005)
            });
            if !same && let Some(step) = self.down.remove(&(who, foot)) {
                self.over.push_back(step);
            }
            if !now.planted {
                continue;
            }
            let step = self.down.entry((who, foot)).or_insert_with(|| Step {
                who,
                foot,
                clip: look.clip.clone(),
                act: look.act.clone(),
                ticks: [tick; 2],
                slide: Worst::default(),
                gap: Worst::default(),
            });
            step.ticks[1] = tick;
            step.slide.note(now.slide, tick);
            step.gap.note(now.gap, tick);
        }
        let old = |step: &Step| step.ticks[1] + KEPT < tick;
        while self.over.len() > MOST || self.over.front().is_some_and(old) {
            self.over.pop_front();
        }
    }

    #[cfg(feature = "multiplayer")]
    pub(super) fn renumber(
        &mut self,
        renumbered: &crate::game::multiplayer::prediction::births::Renumbered,
    ) {
        let mut known = |step: &mut Step| {
            let now = renumbered.of(step.who);
            step.who = now.unwrap_or(step.who);
            now.is_some()
        };
        self.over.retain_mut(&mut known);
        let down = std::mem::take(&mut self.down).into_values();
        let down = down.filter_map(|mut step| known(&mut step).then_some(step));
        self.down = down.map(|step| ((step.who, step.foot), step)).collect();
    }

    /// Leave out who is gone.
    pub(super) fn keep(&mut self, lives: impl Fn(Entity) -> bool) {
        self.down.retain(|(who, _), _| lives(*who));
    }

    /// The `most` worst steps, the worst first, of one figure or of all.
    pub(super) fn worst(&self, who: Option<Entity>, most: usize) -> Vec<Step> {
        let own = |step: &&Step| who.is_none_or(|who| step.who == who);
        let mut all: Vec<&Step> = self
            .over
            .iter()
            .chain(self.down.values())
            .filter(own)
            .collect();
        all.sort_by(|a, b| {
            let first = b.off().total_cmp(&a.off());
            first.then_with(|| (a.ticks, a.who, a.foot).cmp(&(b.ticks, b.who, b.foot)))
        });
        all.into_iter().take(most).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FootLook;

    #[test]
    fn the_worst_steps_come_first_with_the_tick_at_which_they_were() {
        let who = Entity(1);
        let mut lately = Lately::default();
        // Three steps of ten ticks, of which the second slides and the third floats.
        for tick in 0..36_u64 {
            let (step, at) = (tick / 12, u8::try_from(tick % 12).expect("small"));
            let planted = at < 10;
            let slide = if step == 1 && planted {
                0.01 * f32::from(at)
            } else {
                0.0
            };
            let gap = if step == 2 && at == 4 { -0.05 } else { 0.0 };
            let foot = FootLook {
                planted,
                place: [0.0; 3],
                slide,
                gap,
            };
            let look = FigureLook {
                clip: "Walk".to_owned(),
                act: None,
                speed: 1.0,
                facing: [0.0, 0.0, -1.0],
                in_air: false,
                feet: vec![foot],
            };
            lately.note(who, &look, tick);
        }
        let worst = lately.worst(Some(who), 5);
        assert_eq!(worst.len(), 3);
        assert_eq!((worst[0].ticks, worst[0].slide.at), ([12, 21], 21));
        assert!((worst[0].slide.by - 0.09).abs() < 1e-6);
        assert_eq!((worst[1].ticks, worst[1].gap.at), ([24, 33], 28));
        assert!(worst[1].gap.by < 0.0);
        assert!(lately.worst(Some(Entity(2)), 5).is_empty());
        assert_eq!(lately.worst(None, 1).len(), 1);
    }
}
