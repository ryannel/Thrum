//! Lines for the maker of a game that runs.

/// Write a line where its maker reads it: the console of a page, or standard error.
#[cfg(all(feature = "play", target_arch = "wasm32"))]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = warn)]
    pub(crate) fn say(line: &str);
}

/// Write a line where its maker reads it: the console of a page, or standard error.
#[cfg(not(all(feature = "play", target_arch = "wasm32")))]
#[expect(
    clippy::print_stderr,
    reason = "a running game's maker reads standard error"
)]
pub(crate) fn say(line: &str) {
    #[cfg(all(feature = "dev", not(any(target_arch = "wasm32", target_os = "ios"))))]
    if crate::fault::said::notice(line) {
        return;
    }
    eprintln!("{line}");
}
