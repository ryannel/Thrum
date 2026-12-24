//! Work that a few threads share, where there are any.

/// Make `count` things on up to eight threads and wait for them. They come back in no order.
#[cfg(not(target_arch = "wasm32"))]
pub fn spread<T: Send>(count: usize, make: impl Fn(usize) -> T + Sync) -> Vec<T> {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
    let threads = threads.min(count).clamp(1, 8);
    let work = || {
        let mut made = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            if at >= count {
                return made;
            }
            made.push(make(at));
        }
    };
    std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
        let mut made = work();
        for other in others {
            match other.join() {
                Ok(more) => made.extend(more),
                // A game's own function of heights may panic. It does so here as it would in a rule.
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        made
    })
}

/// Make `count` things one after another.
#[cfg(target_arch = "wasm32")]
pub fn spread<T: Send>(count: usize, make: impl Fn(usize) -> T + Sync) -> Vec<T> {
    (0..count).map(make).collect()
}
