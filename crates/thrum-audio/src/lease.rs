//! Fixed slot storage with leases that retire on the producer, never during a pull.

use std::{
    cell::UnsafeCell,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

struct Slot<T> {
    value: UnsafeCell<Option<T>>,
    pins: AtomicUsize,
}

impl<T> Slot<T> {
    fn new() -> Self {
        Self {
            value: UnsafeCell::new(None),
            pins: AtomicUsize::new(0),
        }
    }
}

#[expect(
    unsafe_code,
    reason = "one producer publishes immutable data, which is retired off the mix thread"
)]
mod bank {
    use super::{Arc, Ordering, Slot};

    // SAFETY: Only the pool owner writes a slot. It publishes before minting a lease and never changes the
    // slot until all leases have been dropped. Release/Acquire on pins separates readers from reuse.
    unsafe impl<T: Send + Sync> Sync for Slot<T> {}

    pub(crate) struct Bank<T>(Box<[Slot<T>]>);

    pub(crate) struct Lease<T> {
        bank: Arc<Bank<T>>,
        index: usize,
    }

    impl<T> Lease<T> {
        #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
        pub(crate) fn index(&self) -> usize {
            self.index
        }

        pub(crate) fn get(&self) -> &T {
            let slot = &self.bank.0[self.index];
            // SAFETY: This lease pins the slot for the lifetime of the returned borrow. Its
            // publication preceded the lease and is visible through the command queue.
            unsafe { &*slot.value.get() }
                .as_ref()
                .expect("a pinned slot contains its data")
        }
    }

    impl<T> Clone for Lease<T> {
        fn clone(&self) -> Self {
            self.bank.0[self.index].pins.fetch_add(1, Ordering::Relaxed);
            Self {
                bank: Arc::clone(&self.bank),
                index: self.index,
            }
        }
    }

    impl<T> Drop for Lease<T> {
        fn drop(&mut self) {
            self.bank.0[self.index].pins.fetch_sub(1, Ordering::Release);
        }
    }

    pub(crate) struct Pool<T> {
        bank: Arc<Bank<T>>,
        free: Vec<usize>,
        retired: Vec<usize>,
    }

    impl<T> Pool<T> {
        pub(crate) fn new(capacity: usize) -> Self {
            Self {
                bank: Arc::new(Bank((0..capacity).map(|_| Slot::new()).collect())),
                free: (0..capacity).rev().collect(),
                retired: Vec::with_capacity(capacity),
            }
        }

        #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
        pub(crate) fn capacity(&self) -> usize {
            self.bank.0.len()
        }

        pub(crate) fn bank(&self) -> Arc<Bank<T>> {
            Arc::clone(&self.bank)
        }

        pub(crate) fn add(&mut self, value: T) -> usize {
            self.try_add(value)
                .expect("capacity covers every possible live lease")
        }

        pub(crate) fn try_add(&mut self, value: T) -> Option<usize> {
            self.collect();
            let index = self.free.pop()?;
            // SAFETY: The single producer owns all free slots. This one has no outstanding lease.
            unsafe { *self.bank.0[index].value.get() = Some(value) };
            Some(index)
        }

        pub(crate) fn get(&self, index: usize) -> &T {
            // SAFETY: Only this producer can replace or retire a slot. The borrow prevents
            // mutation through the pool while other threads can only read through leases.
            unsafe { &*self.bank.0[index].value.get() }
                .as_ref()
                .expect("a registered slot contains its data")
        }

        pub(crate) fn lease(&self, index: usize) -> Lease<T> {
            self.bank.0[index].pins.fetch_add(1, Ordering::Relaxed);
            Lease {
                bank: Arc::clone(&self.bank),
                index,
            }
        }

        pub(crate) fn retire(&mut self, index: usize) {
            self.retired.push(index);
            self.collect();
        }

        #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
        pub(crate) fn is_pinned(&self, index: usize) -> bool {
            self.bank.0[index].pins.load(Ordering::Acquire) != 0
        }

        pub(crate) fn collect(&mut self) {
            self.retired.retain(|&index| {
                let slot = &self.bank.0[index];
                if slot.pins.load(Ordering::Acquire) != 0 {
                    return true;
                }
                // SAFETY: A retired slot cannot be leased again. The Acquire load has observed
                // the end of every outstanding lease. Only this producer mutates the slot.
                unsafe { *slot.value.get() = None };
                self.free.push(index);
                false
            });
        }
    }
}

pub(crate) use bank::{Bank, Lease, Pool};
