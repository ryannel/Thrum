//! CPU integration tests of the HTTP service and its child process boundary.

mod bounds;
mod fixture;
#[cfg(unix)]
mod launcher;
mod service;
