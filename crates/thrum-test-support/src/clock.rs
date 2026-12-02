//! A shared monotonic observation for tests of a real resident worker.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

/// Time read by both the owner and its observer. Only the test advances it.
#[derive(Clone, Debug)]
pub struct ResidentClock(Arc<AtomicU64>);

impl ResidentClock {
    /// Start at the time used to prepare the world.
    ///
    /// # Panics
    /// Panics if the initial time does not fit in a 64-bit nanosecond count.
    #[must_use]
    pub fn new(initial: Duration) -> Self {
        Self(Arc::new(AtomicU64::new(nanos(initial))))
    }

    /// Read the current observation without advancing it.
    #[must_use]
    pub fn now(&self) -> Duration {
        Duration::from_nanos(self.0.load(Ordering::Acquire))
    }

    /// Advance the shared observation by an explicit interval.
    ///
    /// # Panics
    /// Panics if the interval or the resulting time does not fit in a 64-bit nanosecond count.
    pub fn advance(&self, interval: Duration) {
        let delta = nanos(interval);
        self.0
            .try_update(Ordering::AcqRel, Ordering::Acquire, |now| {
                now.checked_add(delta)
            })
            .expect("test clock overflow");
    }

    /// Admit one due tick and wait for the real owner to commit it.
    ///
    /// # Errors
    /// Propagates an error from the authority observation.
    ///
    /// # Panics
    /// Panics if time overflows or the owner commits more than the requested tick.
    pub fn step<E>(
        &self,
        interval: Duration,
        current: u64,
        mut authority_tick: impl FnMut() -> Result<u64, E>,
    ) -> Result<u64, E> {
        let next = current.checked_add(1).expect("next fixture tick");
        let pending = super::progress::Pending::new(
            "resident world commit",
            format_args!("tick {next} after {current}"),
        );
        self.advance(interval);
        let committed = pending.wait(|_| {
            let committed = authority_tick()?;
            Ok((committed >= next).then_some(committed))
        })?;
        assert_eq!(committed, next, "one due tick per controlled step");
        Ok(committed)
    }

    /// Make a clock callback to give the resident worker.
    pub fn reader(&self) -> impl Fn() -> Duration + Send + 'static {
        let clock = self.clone();
        move || clock.now()
    }
}

fn nanos(duration: Duration) -> u64 {
    duration.as_nanos().try_into().expect("test clock duration")
}
