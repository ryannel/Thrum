//! What a browser's animation callbacks say of the display and of the page's own work.

use std::time::Duration;

const STARTUP_INTERVALS: u8 = 20;
/// A faster rhythm is the display's own at once.
const FASTER_INTERVALS: u8 = 3;
/// A slower one is the display's only when nothing else explains it for this long. A heavy scene on
/// a 120 Hz display also comes on every second refresh, and must not talk itself into a 60 Hz one.
const SLOWER_INTERVALS: u8 = 40;

/// The longest a callback can have waited on this thread, in milliseconds. A page that steps the
/// game itself hands over a time of its own, which may be any distance away.
const LONGEST_WAIT_MS: f64 = 250.0;

/// How long the page worked on a callback, from the three times in milliseconds: the one it was
/// given, and the page clock's when it began and ended. What kept it waiting on this thread counts.
fn page_work(given: f64, began: f64, ended: f64) -> Duration {
    let waited = Some(began - given)
        .filter(|waited| (0.0..LONGEST_WAIT_MS).contains(waited))
        .unwrap_or_default();
    let worked = (ended - began + waited).max(0.0) / 1000.0;
    Duration::try_from_secs_f64(worked).unwrap_or_default()
}

/// Which callbacks draw, and how long the page has worked since the last of them began.
#[derive(Default)]
pub(crate) struct PageWork {
    pub(crate) since_picture: Duration,
    /// This callback showed no picture, because the last one stays for longer.
    held_back: bool,
    /// The callback that last drew.
    drew: Option<Duration>,
}

impl PageWork {
    /// Whether this callback leaves the last picture up, when each stays for so many refreshes. The
    /// time since the last one says so and not the count of callbacks: a page whose work takes
    /// longer than a refresh gets no callback for the next one.
    pub(crate) fn holds_back(
        &mut self,
        now: Duration,
        refresh: Option<Duration>,
        refreshes: u8,
    ) -> bool {
        let stayed = self.drew.and_then(|drew| now.checked_sub(drew));
        self.held_back = refreshes > 1
            && stayed.zip(refresh).is_some_and(|(stayed, refresh)| {
                stayed < refresh.mul_f64(f64::from(refreshes) - 0.5)
            });
        if !self.held_back {
            self.drew = Some(now);
        }
        self.held_back
    }

    /// Note a callback that is over, from the three times that [`page_work`] takes.
    pub(crate) fn note(&mut self, given: f64, began: f64, ended: f64) {
        if self.held_back {
            // What it waited for was the callback that drew, which has counted already.
            self.since_picture += page_work(began, began, ended);
        } else {
            self.since_picture = page_work(given, began, ended);
        }
    }
}

#[derive(Default)]
pub(crate) struct FrameCadence {
    previous: Option<Duration>,
    interval: Option<Duration>,
    warmup: u8,
    candidate: Option<(Duration, u8)>,
}

impl FrameCadence {
    pub(crate) fn interval(&self) -> Option<Duration> {
        self.interval.filter(|_| self.warmup >= STARTUP_INTERVALS)
    }

    /// Take one callback. `settled` says that the last pictures were made in time, so that a slower
    /// rhythm can only be the display's.
    pub(crate) fn observe(&mut self, now: Duration, settled: bool) -> Option<Duration> {
        let sample = self
            .previous
            .replace(now)
            .map(|previous| now.saturating_sub(previous))
            .filter(|sample| !sample.is_zero());
        if let Some(sample) = sample {
            if self.warmup < STARTUP_INTERVALS {
                self.interval = Some(self.interval.map_or(sample, |old| old.min(sample)));
                self.warmup += 1;
            } else if let Some(interval) = self.interval {
                self.track_change(interval, sample, settled);
            }
        }
        self.interval()
    }

    fn track_change(&mut self, interval: Duration, sample: Duration, settled: bool) {
        // Browser timestamps are quantized. Allow jitter within a cadence and
        // require consecutive evidence before changing the budget.
        if sample.abs_diff(interval) <= interval.mul_f64(0.12)
            || !(Duration::from_millis(4)..=Duration::from_millis(34)).contains(&sample)
            || (sample > interval && !settled)
        {
            self.candidate = None;
            return;
        }
        let (first, count) = self
            .candidate
            .filter(|(first, _)| sample.abs_diff(*first) <= first.mul_f64(0.06))
            .map_or((sample, 1), |(first, count)| (first.min(sample), count + 1));
        let enough = if first < interval {
            FASTER_INTERVALS
        } else {
            SLOWER_INTERVALS
        };
        if count >= enough {
            self.interval = Some(first);
            self.candidate = None;
        } else {
            self.candidate = Some((first, count));
        }
    }

    pub(crate) fn suspend(&mut self) {
        self.previous = None;
        self.candidate = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sustained_refresh_change_updates_the_budget_but_callback_stalls_do_not() {
        let mut cadence = FrameCadence::default();
        let fast = Duration::from_micros(8_333);
        let slow = Duration::from_micros(16_667);
        let mut now = Duration::ZERO;
        let mut observe = |cadence: &mut FrameCadence, gap| {
            now += gap;
            cadence.observe(now, true)
        };
        assert_eq!(observe(&mut cadence, Duration::ZERO), None);
        for _ in 0..19 {
            assert_eq!(observe(&mut cadence, fast), None);
        }
        assert_eq!(observe(&mut cadence, fast), Some(fast));
        for gap in [slow, fast * 3, Duration::from_millis(90), fast] {
            assert_eq!(observe(&mut cadence, gap), Some(fast));
        }
        for _ in 1..SLOWER_INTERVALS {
            assert_eq!(observe(&mut cadence, slow), Some(fast));
        }
        assert_eq!(observe(&mut cadence, slow), Some(slow));
        assert_eq!(observe(&mut cadence, fast), Some(slow));
        cadence.suspend();
        assert_eq!(observe(&mut cadence, Duration::from_secs(10)), Some(slow));
        for expected in [slow, slow, fast] {
            assert_eq!(observe(&mut cadence, fast), Some(expected));
        }
    }

    #[test]
    fn a_page_answers_for_its_own_work_and_not_for_another_clock() {
        let millis = Duration::from_millis;
        assert_eq!(page_work(1_000.0, 1_002.0, 1_005.0), millis(5));
        // A page that steps the game with a clock of its own, behind or ahead of the browser's.
        assert_eq!(page_work(8.0, 24_000.0, 24_003.0), millis(3));
        assert_eq!(page_work(90_000.0, 24_000.0, 24_003.0), millis(3));
        assert_eq!(page_work(f64::NAN, 24_000.0, 24_003.0), millis(3));
    }

    /// While every second refresh is shown, a callback that draws nothing still updates the world.
    /// It adds to the work of the one that drew and does not stand for it.
    #[test]
    fn a_callback_that_draws_nothing_adds_to_the_work_of_the_one_that_drew() {
        let millis = Duration::from_millis;
        let mut work = PageWork::default();
        let held = |work: &mut PageWork, at: f64, refreshes| {
            let at = Duration::from_secs_f64(at / 1e3);
            work.holds_back(at, Some(millis(8)), refreshes)
        };
        for start in [1_000.0, 1_016.0] {
            assert!(!held(&mut work, start, 2));
            work.note(start, start, start + 12.0);
            assert_eq!(work.since_picture, millis(12));
            assert!(held(&mut work, start + 8.0, 2));
            // It began late, behind the callback that drew.
            work.note(start + 8.0, start + 14.0, start + 15.0);
            assert_eq!(work.since_picture, millis(13));
        }
        assert!(!held(&mut work, 1_032.0, 1) && !held(&mut work, 1_040.0, 1));
        work.note(1_040.0, 1_040.0, 1_042.0);
        assert_eq!(work.since_picture, millis(2));
    }

    /// The browser calls a page at the first refresh after its last callback returned. Whether its
    /// work fits a refresh or takes longer, a picture that is meant to stay for two stays for two.
    #[test]
    fn a_picture_stays_for_two_refreshes_however_long_the_page_works() {
        let refresh = Duration::from_micros(8_333);
        for (drawing, updating) in [(3, 1), (10, 1), (12, 7), (15, 15)] {
            let mut work = PageWork::default();
            let (mut tick, mut drew) = (0_u32, Vec::new());
            for _ in 0..40 {
                let now = refresh * tick;
                let held = work.holds_back(now, Some(refresh), 2);
                if !held {
                    drew.push(tick);
                }
                let mut left = Duration::from_millis(if held { updating } else { drawing });
                // A callback asks for the next one, which comes at a refresh after it is over.
                tick += 1;
                while left > refresh {
                    left -= refresh;
                    tick += 1;
                }
            }
            assert!(
                drew.windows(2).all(|pair| pair[1] - pair[0] == 2),
                "a page that draws for {drawing} ms: {drew:?}"
            );
        }
    }

    /// Pictures that come on every second refresh because the scene is heavy leave the display's
    /// own rate as it was, however long that lasts.
    #[test]
    fn a_heavy_scene_does_not_pass_for_a_slower_display() {
        let mut cadence = FrameCadence::default();
        let fast = Duration::from_micros(8_333);
        let mut now = Duration::ZERO;
        for _ in 0..=STARTUP_INTERVALS {
            now += fast;
            cadence.observe(now, true);
        }
        for _ in 0..1_000 {
            now += fast * 2;
            assert_eq!(cadence.observe(now, false), Some(fast));
        }
    }
}
