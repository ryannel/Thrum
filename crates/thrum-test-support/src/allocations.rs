//! Count heap allocations made on one thread.
//!
//! A `#[global_allocator]` cannot live in a package every test links, so a test binary that counts declares its
//! own: `#[global_allocator] static ALLOCATOR: CountingAllocator = CountingAllocator;`. Counting is off until a
//! thread calls [`count`], and only that thread's allocations are counted.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

static PROCESS_SCOPE: Mutex<()> = Mutex::new(());
static PROCESS_ENABLED: AtomicBool = AtomicBool::new(false);
static PROCESS_COUNT: AtomicU64 = AtomicU64::new(0);
static PROCESS_BYTES: AtomicU64 = AtomicU64::new(0);
static PROCESS_LARGEST: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static COUNT: Cell<u64> = const { Cell::new(0) };
    static BYTES: Cell<u64> = const { Cell::new(0) };
    static LARGEST: Cell<u64> = const { Cell::new(0) };
}

/// Allocations counted on one thread. A reallocation counts as one allocation of its new size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allocations {
    /// Calls to allocate, allocate zeroed or reallocate.
    pub count: u64,
    /// Bytes those calls asked for.
    pub bytes: u64,
    /// The most bytes one of those calls asked for.
    pub largest: u64,
}

/// The system allocator, counting allocations on a thread inside [`count`].
#[derive(Clone, Copy, Debug, Default)]
pub struct CountingAllocator;

fn record(size: usize) {
    if PROCESS_ENABLED.load(Ordering::Relaxed) {
        PROCESS_COUNT.fetch_add(1, Ordering::Relaxed);
        PROCESS_BYTES.fetch_add(size as u64, Ordering::Relaxed);
        PROCESS_LARGEST.fetch_max(size as u64, Ordering::Relaxed);
    }
    // `try_with` fails only while the thread's locals are torn down, when nothing is being counted.
    COUNTING
        .try_with(|counting| {
            if counting.get() {
                COUNT
                    .try_with(|count| count.set(count.get() + 1))
                    .unwrap_or_default();
                BYTES
                    .try_with(|bytes| bytes.set(bytes.get() + size as u64))
                    .unwrap_or_default();
                LARGEST
                    .try_with(|largest| largest.set(largest.get().max(size as u64)))
                    .unwrap_or_default();
            }
        })
        .unwrap_or_default();
}

#[expect(
    unsafe_code,
    reason = "a global allocator is an unsafe trait; this one only forwards to the system allocator"
)]
// SAFETY: Every operation and layout is forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        // SAFETY: The caller's layout is forwarded unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        // SAFETY: The caller's layout is forwarded unchanged.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record(new_size);
        // SAFETY: The pointer and layout came from the system allocator; the new size is forwarded unchanged.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: The pointer and layout came from the system allocator.
        unsafe { System.dealloc(ptr, layout) }
    }
}

/// Turns counting off when [`count`] returns or unwinds.
struct Stop;

impl Drop for Stop {
    fn drop(&mut self) {
        COUNTING.with(|counting| counting.set(false));
    }
}

/// Run `work` and return what it allocated on the calling thread. Counts nothing unless the test binary's global
/// allocator is a [`CountingAllocator`].
///
/// # Panics
/// Fails if called again inside `work`.
pub fn count<R>(work: impl FnOnce() -> R) -> (R, Allocations) {
    count_from_here();
    let stop = Stop;
    let result = work();
    drop(stop);
    (result, so_far())
}

/// Count the calling thread's allocations from here on, for a thread whose work another owner calls. Read them with
/// [`so_far`].
///
/// # Panics
/// Fails if the thread is already counting.
pub fn count_from_here() {
    assert!(!COUNTING.with(Cell::get), "allocation counts do not nest");
    COUNT.with(|count| count.set(0));
    BYTES.with(|bytes| bytes.set(0));
    LARGEST.with(|largest| largest.set(0));
    COUNTING.with(|counting| counting.set(true));
}

/// What the calling thread has allocated since its count began.
pub fn so_far() -> Allocations {
    Allocations {
        count: COUNT.with(Cell::get),
        bytes: BYTES.with(Cell::get),
        largest: LARGEST.with(Cell::get),
    }
}

/// Count the allocations made by the whole process during a standalone measurement.
///
/// Only use this in binaries that control the rest of their threads and join the scoped work
/// before it returns. To isolate a test that shares a process, use [`count`].
///
/// # Panics
/// Another process-wide measurement is active.
pub fn count_process<R>(work: impl FnOnce() -> R) -> (R, Allocations) {
    struct StopProcess;
    impl Drop for StopProcess {
        fn drop(&mut self) {
            PROCESS_ENABLED.store(false, Ordering::Release);
        }
    }
    let _scope = PROCESS_SCOPE
        .try_lock()
        .expect("only one process-wide count can run");
    PROCESS_COUNT.store(0, Ordering::Relaxed);
    PROCESS_BYTES.store(0, Ordering::Relaxed);
    PROCESS_LARGEST.store(0, Ordering::Relaxed);
    PROCESS_ENABLED.store(true, Ordering::Release);
    let stop = StopProcess;
    let output = work();
    drop(stop);
    (
        output,
        Allocations {
            count: PROCESS_COUNT.load(Ordering::Relaxed),
            bytes: PROCESS_BYTES.load(Ordering::Relaxed),
            largest: PROCESS_LARGEST.load(Ordering::Relaxed),
        },
    )
}
