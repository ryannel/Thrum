//! Await a named result without treating elapsed test time as progress.

use std::{
    fmt::Display,
    io::Write as _,
    sync::{
        Arc, Mutex,
        mpsc::{self, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const HANG_ALLOWANCE: Duration = Duration::from_secs(120);

/// A watchdog for one pending operation, independent of the thread doing the work.
/// Dropping it disarms that operation. Progress updates never extend its allowance.
pub struct Pending {
    operation: &'static str,
    identity: Arc<Mutex<String>>,
    disarm: mpsc::Sender<()>,
    watchdog: Option<JoinHandle<()>>,
}

impl Pending {
    /// Arm the direct-test hang guard and report the last known identity before blocking.
    ///
    /// # Panics
    /// Panics if the watchdog thread cannot start.
    pub fn new(operation: &'static str, identity: impl Display) -> Self {
        let started = Instant::now();
        Self::start(operation, identity, move |disarm| {
            matches!(
                disarm.recv_timeout(HANG_ALLOWANCE.saturating_sub(started.elapsed())),
                Err(RecvTimeoutError::Timeout)
            )
        })
    }

    fn start(
        operation: &'static str,
        identity: impl Display,
        expired: impl FnOnce(mpsc::Receiver<()>) -> bool + Send + 'static,
    ) -> Self {
        let identity = Arc::new(Mutex::new(identity.to_string()));
        let pending = Arc::clone(&identity);
        let (disarm, receive) = mpsc::channel();
        let watchdog = thread::Builder::new()
            .name("thrum-test-watchdog".into())
            .spawn(move || {
                if !expired(receive) {
                    return;
                }
                let identity = pending
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone();
                report("hang", operation, &identity);
                std::process::exit(1);
            })
            .expect("start test watchdog");
        let guard = Self {
            operation,
            identity,
            disarm,
            watchdog: Some(watchdog),
        };
        guard.announce();
        guard
    }

    fn announce(&self) {
        let identity = self.identity.lock().expect("pending identity").clone();
        report("pending", self.operation, &identity);
    }

    /// Update the diagnostic identity before attempting more work.
    ///
    /// # Panics
    /// Panics if the diagnostic state was poisoned.
    pub fn observe(&self, identity: impl Display) {
        let next = identity.to_string();
        {
            let mut identity = self.identity.lock().expect("pending identity");
            if *identity == next {
                return;
            }
            *identity = next;
        }
        self.announce();
    }

    /// Poll the original result, yielding between pending attempts. Errors return unchanged.
    ///
    /// # Errors
    /// Returns the first error reported by the producer or progress callback.
    pub fn wait<T, E>(self, attempt: impl FnMut(&Self) -> Result<Option<T>, E>) -> Result<T, E> {
        self.wait_within(attempt)
    }

    fn wait_within<T, E>(
        &self,
        mut attempt: impl FnMut(&Self) -> Result<Option<T>, E>,
    ) -> Result<T, E> {
        loop {
            if let Some(result) = attempt(self)? {
                return Ok(result);
            }
            thread::sleep(super::wait::INTERVAL);
        }
    }

    /// Wait for the map callback encoded with one submitted copy, driving native device callbacks.
    ///
    /// # Panics
    /// Panics on device or mapping failure, or if the producer disconnects.
    pub fn mapped(
        self,
        device: &wgpu::Device,
        receiver: mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>,
    ) {
        self.until(move |_| {
            device
                .poll(wgpu::PollType::Poll)
                .expect("progress submitted copy");
            match receiver.try_recv() {
                Ok(result) => {
                    result.expect("submitted copy map result");
                    Some(())
                }
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    panic!("submitted copy map callback disconnected")
                }
            }
        });
    }

    /// Collect both results of the same operation, retaining whichever arrives first.
    ///
    /// The first poll also services callbacks until both are ready. Each producer
    /// must refer to the sole outstanding submission.
    ///
    /// # Errors
    /// Returns the first error from either producer.
    ///
    /// # Panics
    /// Panics if the first producer returns more than one result.
    pub fn pair<S, A, B, E>(
        self,
        state: &mut S,
        first: impl FnMut(&mut S) -> Result<Option<A>, E>,
        second: impl FnMut(&mut S) -> Result<Option<B>, E>,
    ) -> Result<(A, B), E> {
        self.pair_within(state, first, second)
    }

    /// Collect a pair without disarming the enclosing operation or renewing its allowance.
    ///
    /// The caller retains the guard across intermediate pairs, updating the last
    /// known identity while waiting for the same final result.
    ///
    /// # Errors
    /// Returns the first error from either producer.
    ///
    /// # Panics
    /// Panics if the first producer returns more than one result.
    pub fn pair_within<S, A, B, E>(
        &self,
        state: &mut S,
        mut first: impl FnMut(&mut S) -> Result<Option<A>, E>,
        mut second: impl FnMut(&mut S) -> Result<Option<B>, E>,
    ) -> Result<(A, B), E> {
        let (mut a, mut b) = (None, None);
        self.wait_within(|_| {
            if let Some(result) = first(state)? {
                assert!(
                    a.replace(result).is_none(),
                    "multiple retirements for one submission"
                );
            }
            if b.is_none() {
                b = second(state)?;
            }
            Ok(if a.is_some() && b.is_some() {
                a.take().zip(b.take())
            } else {
                None
            })
        })
    }

    /// Poll an infallible condition, which must signal the same operation on each attempt.
    pub fn until<T>(self, mut attempt: impl FnMut(&Self) -> Option<T>) -> T {
        match self.wait(|pending| Ok::<_, std::convert::Infallible>(attempt(pending))) {
            Ok(value) => value,
            Err(never) => match never {},
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        let _ = self.disarm.send(());
        if let Some(watchdog) = self.watchdog.take() {
            drop(watchdog.join());
        }
    }
}

fn report(state: &str, operation: &str, identity: &str) {
    // The test harness captures print macros even if a process exits before reporting a test result.
    drop(writeln!(
        std::io::stderr(),
        "thrum-test-{state}: {operation}: {identity}"
    ));
}

#[cfg(test)]
mod tests;
