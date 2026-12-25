//! A page's own way to survive a rule that fails.
//!
//! In a page a panic, a stack that is full and a trap all end the call into the game's program, and no
//! code of the program runs on the way out. JavaScript can catch that. So a rule is called through a
//! JavaScript function, which puts the program's stack back where it was.
//!
//! A page also has one thread, so that nothing else runs while a rule does. The compiler therefore puts
//! a call into every branch and loop of the game's own code, and [`__sanitizer_cov_trace_pc`] counts
//! them. It looks at the clock now and then, tells the tool, and at last stops the rule.

use std::{any::Any, cell::Cell, time::Duration};

use thrum_link::pulse::Busy;
use wasm_bindgen::prelude::*;

use super::{AT, CALL, PANIC};

#[wasm_bindgen(inline_js = r#"
export function thrumGuard(exports, run) {
    const stack = exports.__stack_pointer;
    const before = stack?.value;
    try {
        run();
    } catch (error) {
        if (stack) stack.value = before;
        return error instanceof RangeError ? "stack" : String(error?.message ?? error);
    }
}
export function thrumTell(line) {
    // Nothing that waits for its turn is sent while a rule runs, so this waits for its answer.
    const request = new XMLHttpRequest();
    const generation = window.thrumGeneration;
    if (generation === undefined) return;
    request.open("POST", "./__thrum/told?generation=" + generation, false);
    try { request.send(line); } catch { /* The tool went away. */ }
}
export function thrumNow() { return performance.now(); }
"#)]
extern "C" {
    #[wasm_bindgen(js_name = thrumGuard)]
    fn guarded(exports: &JsValue, run: &mut dyn FnMut()) -> Option<String>;
    #[wasm_bindgen(js_name = thrumTell)]
    fn tell(line: &str);
    #[wasm_bindgen(js_name = thrumNow)]
    fn now() -> f64;
}

/// How long a rule runs before the tool hears of it, in milliseconds.
const TOLD: f64 = 1000.0;
/// How long a rule runs before it is stopped, in milliseconds.
const STOPS: f64 = 5000.0;
/// The branches a rule takes before the clock is read for the first time.
const FIRST: u32 = 1 << 12;
/// The most branches between two readings of the clock.
const MOST: u32 = 1 << 20;

/// How far the running rule is.
#[derive(Clone, Copy)]
struct Watch {
    /// The call that `since` belongs to.
    call: u64,
    since: f64,
    read: f64,
    stride: u32,
    told: bool,
    stopped: bool,
}

thread_local! {
    static LEFT: Cell<u32> = const { Cell::new(FIRST) };
    static WATCH: Cell<Watch> = const {
        Cell::new(Watch {
            call: 0,
            since: 0.0,
            read: 0.0,
            stride: FIRST,
            told: false,
            stopped: false,
        })
    };
}

/// A rule begins, so the clock is read soon.
pub(super) fn begins() {
    LEFT.set(FIRST);
}

/// Call the game's own code, and come back whatever becomes of it.
pub(crate) fn guard<O>(run: impl FnOnce() -> O) -> Result<O, Box<dyn Any + Send>> {
    let (at, call) = (AT.get(), CALL.get());
    let mut run = Some(run);
    let mut out = None;
    let ended = guarded(&wasm_bindgen::exports(), &mut || {
        if let Some(run) = run.take() {
            out = Some(run());
        }
    });
    let Some(ended) = ended else {
        return Ok(out.expect("it ran"));
    };
    // Whatever was named inside the call has not been taken back.
    AT.set(at);
    CALL.set(call);
    let panicked = PANIC.with_borrow(|panic| panic.as_ref().map(|panic| panic.words.clone()));
    let stopped = WATCH.get().stopped;
    Err(Box::new(panicked.unwrap_or_else(|| {
        if stopped {
            super::super::HUNG.to_owned()
        } else if ended == "stack" || ended.contains("out of bounds") {
            super::super::STACK.to_owned()
        } else {
            format!("the program was stopped: {ended}")
        }
    })))
}

/// The game's code came to a branch.
#[unsafe(no_mangle)]
#[expect(
    unsafe_code,
    unreachable_pub,
    reason = "the compiler calls it by this name"
)]
pub extern "C" fn __sanitizer_cov_trace_pc() {
    match LEFT.get() {
        0 => look(),
        left => LEFT.set(left - 1),
    }
}

/// Read the clock.
#[cold]
fn look() {
    // What is called from here belongs to the engine, and is not counted.
    let time = now();
    let (at, call) = (AT.get(), CALL.get());
    let mut watch = WATCH.get();
    let Some(at) = at else {
        LEFT.set(MOST);
        return;
    };
    if watch.call != call {
        watch = Watch {
            call,
            since: time,
            read: time,
            stride: FIRST,
            told: false,
            stopped: false,
        };
    }
    let step = time - watch.read;
    watch.read = time;
    if step < 10.0 {
        watch.stride = (watch.stride * 2).min(MOST);
    } else if step > 100.0 {
        watch.stride = (watch.stride / 4).max(1);
    }
    LEFT.set(watch.stride);
    let taking = time - watch.since;
    if taking > TOLD && !watch.told {
        watch.told = true;
        let busy = Busy {
            turn: call,
            name: at.name.to_owned(),
            tick: at.tick,
            draws: at.draws,
        };
        let told = busy.hangs(Duration::from_secs_f64(taking / 1000.0));
        let line = serde_json::json!({
            "event": "hangs",
            "result": {"error": told, "error_code": thrum_link::pulse::HANGS, "fault": busy.fault()},
        });
        tell(&line.to_string());
    }
    watch.stopped = taking > STOPS;
    WATCH.set(watch);
    if watch.stopped {
        PANIC.replace(None);
        #[cfg(target_arch = "wasm32")]
        core::arch::wasm32::unreachable();
    }
}
