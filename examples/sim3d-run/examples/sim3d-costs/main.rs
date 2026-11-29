//! CPU-only release cost runner for the Mac and Chrome Wasm.

mod grounds;
mod index;

use std::hint::black_box;

use serde_json::{Value, json};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
use thrum_core::profile::Number as N;
use thrum_sim3d::Vector3 as V;
use thrum_test_support::{CountingAllocator, allocations};
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const ASKERS: usize = 2_000;

fn n(value: i32) -> N {
    N::from_i32(value)
}
fn v(x: i32, y: i32, z: i32) -> V {
    V::new(n(x), n(y), n(z))
}

fn timed<T>(work: impl FnOnce() -> T) -> (T, f64) {
    let start = Instant::now();
    let output = black_box(work());
    (output, start.elapsed().as_secs_f64() * 1000.0)
}

// Warmth comes from the timed call over the full input. Count allocations in a
// separate identical call so allocator instrumentation does not define the time.
fn warmed<T>(mut work: impl FnMut() -> T) -> (T, f64, u64) {
    let (output, ms) = timed(&mut work);
    let (checked, counted) = allocations::count(work);
    black_box(checked);
    (output, ms, counted.count)
}

fn costs(load: impl Fn(&str) -> Vec<u8>) -> String {
    let mut rows: Vec<Value> = vec![];
    index::measure(&mut rows);
    grounds::measure(&mut rows, &load);
    json!(rows).to_string()
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::io::Result<()> {
    use std::{io::Write, path::Path};

    let directory = std::env::args_os().nth(1).expect("cost asset directory");
    let output =
        costs(|name| std::fs::read(Path::new(&directory).join(name)).expect("staged cost asset"));
    writeln!(std::io::stdout().lock(), "{output}")
}

#[cfg(target_arch = "wasm32")]
fn main() {}

/// Execute the cost workload in Chrome with files staged by the host runner.
///
/// # Panics
/// If a staged asset is unavailable, corrupt or cannot supply a workload.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn browser_costs() -> String {
    costs(|name| {
        let request = web_sys::XmlHttpRequest::new().expect("cost asset request");
        // The reused browser driver calls synchronous exports. The host
        // transports each source byte as the same code point in UTF-8.
        request
            .open_with_async("GET", name, false)
            .expect("open cost asset request");
        request
            .override_mime_type("text/plain; charset=utf-8")
            .expect("cost asset encoding");
        request.send().expect("fetch cost asset");
        assert_eq!(
            request.status().expect("cost asset response status"),
            200,
            "{name}"
        );
        request
            .response_text()
            .expect("cost asset response")
            .expect("cost asset body")
            .chars()
            .map(|byte| u8::try_from(byte).expect("cost asset byte"))
            .collect()
    })
}
