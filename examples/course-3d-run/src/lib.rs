//! Native and browser launchers for the scripted walk of the 3D course.

use course_3d::rehearsal;
use serde_json::{Map, json};

/// Run and serialize the course's trace.
///
/// # Panics
/// A tick was refused, a walker got inside something solid or over a barrier, or one stood still.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "common portable conformance runner ABI"
)]
pub fn trace(
    count: u32,
    ticks: u32,
    straight: bool,
    wire: bool,
    _control: bool,
    _mixed: bool,
    _parallel: bool,
) -> String {
    let trace = rehearsal::trace(count, ticks, straight).expect("course trace");
    assert!(
        trace.faults.iter().all(|&(_, count)| count == 0),
        "a walker went where it cannot or stopped on open ground: {:?} {:?}",
        trace.faults,
        trace.witnesses
    );
    let digest = |digest: &u64| format!("{digest:016x}");
    let mut row: Map<_, _> = trace
        .witnesses
        .iter()
        .map(|&(name, count)| (name.to_owned(), count.into()))
        .collect();
    row.extend([
        ("bodies".to_owned(), count.into()),
        ("ticks".to_owned(), ticks.into()),
        ("straight".to_owned(), straight.into()),
        ("wire".to_owned(), wire.into()),
        ("rewinds".to_owned(), trace.rewinds.into()),
        ("changed_rewinds".to_owned(), trace.changed_rewinds.into()),
        ("fold".to_owned(), digest(&trace.fold).into()),
        (
            "timeline".to_owned(),
            trace.timeline.iter().map(digest).collect(),
        ),
        (
            "checkpoints".to_owned(),
            trace
                .checkpoints
                .iter()
                .map(|(tick, word)| json!([tick, digest(word)]))
                .collect(),
        ),
    ]);
    serde_json::Value::Object(row).to_string()
}
