//! Makes pages beside the picture: on a few threads, or a little in each frame where a page of the
//! web has one thread.
use std::sync::Arc;

use thrum_land::{Land, Page, PageKey};

/// A page to make: which, and how many texels a cell its picture has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Want {
    pub(crate) key: PageKey,
    pub(crate) density: i32,
}

/// Make pages and wait for them.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn make_all(land: &Land, wants: &[Want]) -> Vec<(Want, Page)> {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
    let threads = threads.min(wants.len()).clamp(1, 8);
    let work = || {
        let mut made = Vec::new();
        while let Some(&want) = wants.get(next.fetch_add(1, Ordering::Relaxed)) {
            made.push((want, land.page(want.key, want.density)));
        }
        made
    };
    std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
        let mut made = work();
        for other in others {
            match other.join() {
                Ok(pages) => made.extend(pages),
                // A game's own function of heights may panic. It does so here as it would in a rule.
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        made
    })
}

/// Make pages one after another.
#[cfg(target_arch = "wasm32")]
pub(crate) fn make_all(land: &Land, wants: &[Want]) -> Vec<(Want, Page)> {
    let made = |&want: &Want| (want, land.page(want.key, want.density));
    wants.iter().map(made).collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use threads::Maker;

#[cfg(not(target_arch = "wasm32"))]
mod threads {
    use std::{
        sync::{Condvar, Mutex, PoisonError, mpsc},
        thread::JoinHandle,
    };

    use super::{Arc, Land, Page, Want};

    #[derive(Default)]
    struct Orders {
        land: Option<Arc<Land>>,
        /// The last is made first.
        wants: Vec<Want>,
        busy: Vec<Want>,
        /// Goes up with each land, so that a page of the one before is not taken for its own.
        epoch: u64,
        closed: bool,
    }

    /// Threads that make the pages asked for last.
    pub(crate) struct Maker {
        orders: Arc<(Mutex<Orders>, Condvar)>,
        made: mpsc::Receiver<(u64, Want, Page)>,
        threads: Vec<JoinHandle<()>>,
    }

    /// Enough for a car, and few enough to leave the game its cores.
    const THREADS: usize = 3;

    impl Maker {
        pub(crate) fn new() -> Self {
            let orders: Arc<(Mutex<Orders>, Condvar)> = Arc::default();
            let (send, made) = mpsc::channel();
            let threads = (0..THREADS)
                .filter_map(|_| {
                    let (orders, send) = (Arc::clone(&orders), send.clone());
                    std::thread::Builder::new()
                        .name("thrum ground".into())
                        .spawn(move || work(&orders, &send))
                        .ok()
                })
                .collect();
            Self {
                orders,
                made,
                threads,
            }
        }

        /// Ask for these pages of a land, the first of them first, and for no others.
        pub(crate) fn ask(&mut self, land: &Arc<Land>, wants: &[Want]) {
            let (orders, bell) = &*self.orders;
            let mut orders = orders.lock().unwrap_or_else(PoisonError::into_inner);
            if !orders
                .land
                .as_ref()
                .is_some_and(|known| Arc::ptr_eq(known, land))
            {
                orders.land = Some(Arc::clone(land));
                orders.epoch += 1;
                orders.busy.clear();
            }
            let next = wants
                .iter()
                .rev()
                .filter(|want| !orders.busy.contains(want));
            orders.wants = next.copied().collect();
            if !orders.wants.is_empty() {
                bell.notify_all();
            }
        }

        /// The pages made since the last call.
        pub(crate) fn take(&mut self) -> Vec<(Want, Page)> {
            let (orders, _) = &*self.orders;
            let mut orders = orders.lock().unwrap_or_else(PoisonError::into_inner);
            let epoch = orders.epoch;
            let made = self.made.try_iter().filter(|(made, ..)| *made == epoch);
            let made: Vec<_> = made.map(|(_, want, page)| (want, page)).collect();
            orders
                .busy
                .retain(|busy| !made.iter().any(|(want, _)| want == busy));
            made
        }
    }

    impl Drop for Maker {
        fn drop(&mut self) {
            let (orders, bell) = &*self.orders;
            orders.lock().unwrap_or_else(PoisonError::into_inner).closed = true;
            bell.notify_all();
            for thread in self.threads.drain(..) {
                // A panic in a game's own function was told when it happened.
                let _ended = thread.join();
            }
        }
    }

    fn work((orders, bell): &(Mutex<Orders>, Condvar), send: &mpsc::Sender<(u64, Want, Page)>) {
        loop {
            let (land, want, epoch) = {
                let mut orders = orders.lock().unwrap_or_else(PoisonError::into_inner);
                loop {
                    if orders.closed {
                        return;
                    }
                    let next = orders.wants.pop();
                    if let (Some(want), Some(land)) = (next, orders.land.clone()) {
                        orders.busy.push(want);
                        break (land, want, orders.epoch);
                    }
                    orders = bell.wait(orders).unwrap_or_else(PoisonError::into_inner);
                }
            };
            let page = land.page(want.key, want.density);
            if send.send((epoch, want, page)).is_err() {
                return;
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) use inline::Maker;

#[cfg(target_arch = "wasm32")]
mod inline {
    use thrum_land::PageWork;
    use web_time::{Duration, Instant};

    use super::{Arc, Land, Page, Want};

    /// How long a frame may be held up for.
    const BUDGET: Duration = Duration::from_millis(3);

    /// Makes the pages asked for last, a little in each frame.
    #[derive(Default)]
    pub(crate) struct Maker {
        land: Option<Arc<Land>>,
        /// The last is made first.
        wants: Vec<Want>,
        begun: Option<(Want, PageWork)>,
    }

    impl Maker {
        pub(crate) fn new() -> Self {
            Self::default()
        }

        /// Ask for these pages of a land, the first of them first, and for no others.
        pub(crate) fn ask(&mut self, land: &Arc<Land>, wants: &[Want]) {
            if !self
                .land
                .as_ref()
                .is_some_and(|known| Arc::ptr_eq(known, land))
            {
                self.land = Some(Arc::clone(land));
                self.begun = None;
            }
            self.wants = wants.iter().rev().copied().collect();
        }

        /// The pages made in this frame's time.
        pub(crate) fn take(&mut self) -> Vec<(Want, Page)> {
            let mut made = Vec::new();
            let Some(land) = &self.land else {
                return made;
            };
            let start = Instant::now();
            while start.elapsed() < BUDGET {
                let (want, work) = match &mut self.begun {
                    Some(begun) => begun,
                    None => {
                        let done = |want: &Want| made.iter().any(|(known, _)| known == want);
                        let Some(want) = self.wants.pop() else { break };
                        if done(&want) {
                            continue;
                        }
                        self.begun
                            .insert((want, PageWork::new(land, want.key, want.density)))
                    }
                };
                if work.step(land) {
                    let want = *want;
                    if let Some((_, work)) = self.begun.take() {
                        made.push((want, work.finish(land)));
                    }
                }
            }
            made
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use thrum_land::{Heights, Number, Soil};

    use super::*;

    fn land() -> Arc<Land> {
        let rule = Box::new(|x: Number, z: Number| x * z);
        let cell = Number::ONE;
        let soils = vec![Soil::default()];
        Arc::new(Land::new([256; 2], cell, [cell; 2], Heights::Rule(rule), soils).expect("land"))
    }

    #[test]
    fn threads_make_what_was_asked_for_last() {
        let want = |x| Want {
            key: PageKey { level: 1, x, z: 0 },
            density: 1,
        };
        let (first, second) = (land(), land());
        let mut maker = Maker::new();
        maker.ask(&first, &[want(0), want(1)]);
        maker.ask(&second, &[want(1), want(0)]);
        let mut made = Vec::new();
        while made.len() < 2 {
            made.extend(maker.take());
            std::thread::yield_now();
        }
        made.sort_by_key(|(want, _)| want.key);
        assert_eq!(
            made.iter().map(|(want, _)| *want).collect::<Vec<_>>(),
            [want(0), want(1)]
        );
        let whole = make_all(&second, &[want(0), want(1)]);
        for ((_, a), (_, b)) in made.iter().zip(whole.iter().rev()) {
            let same = a.key == b.key && a.heights == b.heights;
            assert!(same || a.key != b.key);
        }
    }
}
