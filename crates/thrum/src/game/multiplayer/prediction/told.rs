//! What a screen has been told of ticks the match may still say otherwise about.
use std::any::TypeId;

/// A thing that happened, told once however often its tick is played again.
///
/// A world played ahead steps the same ticks many times, and each time its rules say that the ball bounced. The
/// bounce may come a tick sooner or later than was guessed, or a hand's breadth further on. So a telling is known by
/// what it is and who is in it, and by about when, and not by its numbers.
#[derive(Default)]
pub(crate) struct Told {
    entries: Vec<Entry>,
    /// Tellings that nothing in the match bore out.
    taken_back: u64,
}

#[derive(Clone, Copy)]
struct Entry {
    tick: u64,
    kind: TypeId,
    mark: u64,
    /// When the picture reaches it.
    moment: u64,
    /// The ticks as they were last played have it too.
    stands: bool,
}

/// How far apart, in ticks of a game at `rate`, two tellings of one thing can be.
pub(crate) fn near(rate: u32) -> u64 {
    u64::from(rate / 8).max(1)
}

impl Told {
    /// Every tick after this one is about to be played again. What the picture has not `reached` was told to nobody.
    pub(crate) fn play_again(&mut self, after: u64, reached: u64) {
        self.entries
            .retain(|entry| entry.tick <= after || entry.moment <= reached);
        for entry in self.entries.iter_mut().filter(|entry| entry.tick > after) {
            entry.stands = false;
        }
    }

    /// Whether the screen has yet to hear of this, which it then does at this moment.
    pub(crate) fn tell(
        &mut self,
        (tick, moment): (u64, u64),
        kind: TypeId,
        mark: u64,
        near: u64,
    ) -> bool {
        let known = self
            .entries
            .iter_mut()
            .filter(|entry| !entry.stands && entry.kind == kind && entry.mark == mark)
            .filter(|entry| entry.tick.abs_diff(tick) <= near)
            .min_by_key(|entry| entry.tick.abs_diff(tick));
        if let Some(entry) = known {
            entry.tick = tick;
            entry.stands = true;
            return false;
        }
        self.entries.push(Entry {
            tick,
            kind,
            mark,
            moment,
            stands: true,
        });
        true
    }

    /// The match has said all it will about the ticks up to this one.
    pub(crate) fn settle(&mut self, confirmed: u64, near: u64) {
        let before = confirmed.saturating_sub(near);
        self.entries.retain(|entry| {
            let kept = entry.tick >= before;
            self.taken_back += u64::from(!kept && !entry.stands);
            kept
        });
    }

    pub(crate) fn forget(&mut self) {
        self.entries.clear();
    }

    #[cfg_attr(
        not(any(test, feature = "dev")),
        expect(dead_code, reason = "only a maker is told")
    )]
    pub(crate) const fn taken_back(&self) -> u64 {
        self.taken_back
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNCE: TypeId = TypeId::of::<u8>();
    const SHOT: TypeId = TypeId::of::<u16>();

    /// A tick whose events the picture reaches as it counts the ticks.
    const fn at(tick: u64) -> (u64, u64) {
        (tick, tick)
    }

    #[test]
    fn a_thing_that_comes_a_little_later_than_guessed_is_told_once() {
        let mut told = Told::default();
        assert!(told.tell(at(10), BOUNCE, 1, 7));
        assert!(
            told.tell(at(14), BOUNCE, 1, 7),
            "the same ball bounces again"
        );
        told.play_again(8, 14);
        assert!(!told.tell(at(11), BOUNCE, 1, 7));
        assert!(!told.tell(at(15), BOUNCE, 1, 7));
        assert!(told.tell(at(19), BOUNCE, 1, 7), "a third bounce is news");
        told.settle(40, 7);
        assert_eq!(told.taken_back(), 0);
    }

    #[test]
    fn another_ball_another_kind_and_another_time_are_news() {
        let mut told = Told::default();
        assert!(told.tell(at(10), BOUNCE, 1, 7));
        told.play_again(8, 18);
        assert!(told.tell(at(10), BOUNCE, 2, 7));
        assert!(told.tell(at(10), SHOT, 1, 7));
        assert!(told.tell(at(18), BOUNCE, 1, 7));
        told.settle(40, 7);
        assert_eq!(told.taken_back(), 1, "the first bounce never came");
    }

    #[test]
    fn a_guess_that_no_picture_reached_was_told_to_nobody() {
        let mut told = Told::default();
        assert!(told.tell(at(10), BOUNCE, 1, 7));
        assert!(told.tell(at(12), SHOT, 1, 7));
        told.play_again(8, 11);
        assert!(!told.tell(at(10), BOUNCE, 1, 7));
        assert!(told.tell(at(12), SHOT, 1, 7), "the picture was at tick 11");
        told.settle(40, 7);
        assert_eq!(told.taken_back(), 0);
    }
}
