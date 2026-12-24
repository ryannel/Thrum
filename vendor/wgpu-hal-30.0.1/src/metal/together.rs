//! Compile the pipelines of one piece of work side by side.
//!
//! Metal compiles in service processes, one for each caller that waits, so a thread that creates one
//! pipeline after another leaves every other processor idle. While a [`CompileTogether`] is open on a
//! thread, a pipeline that thread creates is returned as soon as its shaders are translated, and a
//! worker compiles it. The scope ends when all of them have finished, so a caller that finishes the
//! scope before it draws never waits for a compile in a frame.

use alloc::{
    boxed::Box,
    collections::VecDeque,
    string::{String, ToString},
    sync::Arc,
    vec::Vec,
};
use core::{cell::RefCell, fmt};
use std::{
    panic::{self, AssertUnwindSafe},
    sync::OnceLock,
    thread,
};

use parking_lot::{Condvar, Mutex};

std::thread_local! {
    static OPEN: RefCell<Vec<Arc<Batch>>> = const { RefCell::new(Vec::new()) };
}

type Job = Box<dyn FnOnce() + Send>;

/// A pipeline that Metal could not build after its shaders were translated.
#[derive(Clone, Debug)]
pub struct CompileFailure {
    /// The pipeline descriptor's label.
    pub label: Option<String>,
    /// What Metal said.
    pub message: String,
}

/// Compiles the pipelines this thread creates side by side until it ends.
///
/// Scopes nest: a pipeline belongs to the innermost scope of its thread. A pipeline created with a
/// pipeline cache compiles at once, because an archive takes one caller at a time.
#[must_use = "the pipelines compile side by side only while this is held"]
pub struct CompileTogether {
    batch: Arc<Batch>,
}

impl fmt::Debug for CompileTogether {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CompileTogether").finish_non_exhaustive()
    }
}

impl CompileTogether {
    /// Open a scope on the calling thread.
    pub fn begin() -> Self {
        let batch = Arc::new(Batch::default());
        OPEN.with_borrow_mut(|open| open.push(batch.clone()));
        Self { batch }
    }

    /// Wait for every pipeline of the scope and return those that failed. Drawing with one of them
    /// panics with Metal's message.
    pub fn finish(self) -> Vec<CompileFailure> {
        self.close()
    }

    fn close(&self) -> Vec<CompileFailure> {
        OPEN.with_borrow_mut(|open| open.retain(|batch| !Arc::ptr_eq(batch, &self.batch)));
        let mut state = self.batch.state.lock();
        state.closed = true;
        while state.workers > 0 {
            self.batch.idle.wait(&mut state);
        }
        core::mem::take(&mut state.failures)
    }
}

impl Drop for CompileTogether {
    fn drop(&mut self) {
        for failure in self.close() {
            log::error!(
                "Metal pipeline {}: {}",
                failure.label.as_deref().unwrap_or("without a label"),
                failure.message
            );
        }
    }
}

#[derive(Default)]
struct Batch {
    state: Mutex<State>,
    idle: Condvar,
}

#[derive(Default)]
struct State {
    /// Set when the scope ends, which may be on another thread than the one that opened it.
    closed: bool,
    jobs: VecDeque<Job>,
    workers: usize,
    failures: Vec<CompileFailure>,
}

impl Batch {
    fn push(self: &Arc<Self>, job: Job) {
        let mut state = self.state.lock();
        state.jobs.push_back(job);
        let limit = thread::available_parallelism().map_or(4, |width| width.get());
        if state.workers >= limit {
            return;
        }
        state.workers += 1;
        let batch = self.clone();
        let started = thread::Builder::new()
            .name("shader compile".to_string())
            .spawn(move || {
                somebody_waits();
                batch.work();
            });
        if started.is_err() {
            // No thread to be had: compile here, as without a scope.
            drop(state);
            self.work();
        }
    }

    fn work(&self) {
        loop {
            let mut state = self.state.lock();
            let Some(job) = state.jobs.pop_front() else {
                state.workers -= 1;
                if state.workers == 0 {
                    self.idle.notify_all();
                }
                return;
            };
            drop(state);
            job();
        }
    }
}

/// Give this thread the priority of work that a person waits for. A new thread has the default one,
/// and Metal's compiler takes its caller's, so on a busy Mac every other build came before the game.
fn somebody_waits() {
    const QOS_CLASS_USER_INITIATED: u32 = 0x19;
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
    }
    // SAFETY: it takes two values and changes only the calling thread. One that it refuses keeps
    // the priority that it has.
    let _ = unsafe { pthread_set_qos_class_self_np(QOS_CLASS_USER_INITIATED, 0) };
}

/// Work that moves to a worker with the native objects it owns.
struct Handoff<T>(T);

// SAFETY: `Compiled::build` is the only maker. It takes the whole of the work by value, so the
// Metal descriptor and functions in it have no other reference, and a Metal device compiles for any
// thread.
unsafe impl<T> Send for Handoff<T> {}

impl<T> Handoff<T> {
    fn take(self) -> T {
        self.0
    }
}

/// A pipeline state that is ready, or that a worker of a [`CompileTogether`] scope is compiling.
#[derive(Debug)]
pub(super) struct Compiled<T>(Arc<OnceLock<Result<T, String>>>);

impl<T: Send + Sync + 'static> Compiled<T> {
    pub(super) fn ready(state: T) -> Self {
        Self(Arc::new(OnceLock::from(Ok(state))))
    }

    /// Run `build` on a worker of the calling thread's scope, or here when it has none. Only a build
    /// that runs here can return an error; the scope reports the others.
    pub(super) fn build<E: ToString>(
        label: Option<&str>,
        build: impl FnOnce() -> Result<T, E> + 'static,
    ) -> Result<Self, E> {
        let batch = OPEN.with_borrow_mut(|open| {
            open.retain(|batch| !batch.state.lock().closed);
            open.last().cloned()
        });
        let Some(batch) = batch else {
            return build().map(Self::ready);
        };
        let build = Handoff(build);
        let label = label.map(ToString::to_string);
        let state = Arc::new(OnceLock::new());
        let (slot, owner) = (state.clone(), batch.clone());
        batch.push(Box::new(move || {
            let build = AssertUnwindSafe(move || build.take()().map_err(|error| error.to_string()));
            let result = panic::catch_unwind(build)
                .unwrap_or_else(|_| Err("the compile worker panicked".to_string()));
            if let Err(message) = &result {
                owner.state.lock().failures.push(CompileFailure {
                    label,
                    message: message.clone(),
                });
            }
            let _ = slot.set(result);
        }));
        Ok(Self(state))
    }

    /// The pipeline state, once it is compiled.
    pub(super) fn get(&self) -> &T {
        match self.0.wait() {
            Ok(state) => state,
            Err(message) => panic!("a pipeline that Metal could not build was used: {message}"),
        }
    }
}
