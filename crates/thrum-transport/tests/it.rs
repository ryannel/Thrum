//! The package's integration tests, one module a file, built into one program. Declare a new test file here.

// Counts only inside `thrum_test_support::allocations::count`, on the thread that calls it.
#[global_allocator]
static ALLOCATOR: thrum_test_support::CountingAllocator = thrum_test_support::CountingAllocator;

#[cfg(feature = "native")]
mod link_life;
mod link_script;

#[cfg(feature = "native")]
mod ticket_address;
mod untrusted;
