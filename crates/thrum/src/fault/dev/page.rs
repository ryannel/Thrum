//! A page's own way to survive a rule that fails.
//!
//! In a page a panic, a stack that is full and a trap all end the call into the game's program, and no
//! code of the program runs on the way out. JavaScript can catch that. So a rule is called through a
//! JavaScript function, which puts the program's stack back where it was.
//!
//! A page also has one thread, so that nothing else runs while a rule does. `thrum` therefore counts the
//! rounds of every loop in the game's own code, and calls [`thrum_look`] now and then. That reads the
//! clock, tells the tool, and at last stops the rule.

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
/// The most rounds of loops between two readings of the clock.
const MOST: u32 = 1 << 12;
/// The most that one reading adds to how long a rule runs, in milliseconds. A page that a busy computer
/// leaves standing comes back to one long step, and a rule that hangs takes many short ones.
const LONGEST: f64 = 250.0;

/// How far the running rule is.
#[derive(Clone, Copy)]
struct Watch {
    /// The call that `taking` belongs to.
    call: u64,
    taking: f64,
    read: f64,
    rounds: u32,
    told: bool,
    stopped: bool,
}

thread_local! {
    static WATCH: Cell<Watch> = const {
        Cell::new(Watch {
            call: 0,
            taking: 0.0,
            read: 0.0,
            rounds: MOST,
            told: false,
            stopped: false,
        })
    };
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
    let mut watch = WATCH.get();
    let stopped = std::mem::take(&mut watch.stopped);
    WATCH.set(watch);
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

/// Read the clock, and say after how many rounds of the game's loops to do so again.
#[unsafe(no_mangle)]
#[expect(
    unsafe_code,
    unreachable_pub,
    reason = "`thrum` puts the calls into the finished program, by this name"
)]
pub extern "C" fn thrum_look() -> u32 {
    let time = now();
    let (at, call) = (AT.get(), CALL.get());
    let mut watch = WATCH.get();
    let Some(at) = at else {
        return MOST;
    };
    if watch.call != call {
        watch = Watch {
            call,
            taking: 0.0,
            read: time,
            rounds: watch.rounds,
            told: false,
            stopped: false,
        };
    }
    // A loop whose rounds take long is looked at more often.
    let step = time - watch.read;
    watch.read = time;
    if step > 50.0 {
        watch.rounds = (watch.rounds / 8).max(1);
    } else if step < 5.0 {
        watch.rounds = (watch.rounds * 2).min(MOST);
    }
    watch.taking += step.min(LONGEST);
    let taking = watch.taking;
    if taking > TOLD && !watch.told {
        watch.told = true;
        let busy = Busy {
            turn: call,
            name: at.name.to_owned(),
            tick: at.tick,
            kind: at.into(),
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
        core::arch::wasm32::unreachable();
    }
    watch.rounds
}
