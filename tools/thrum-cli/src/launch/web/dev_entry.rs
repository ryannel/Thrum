//! For the generated launcher the only work in main is game().run().
//! Build that entry into the development wasm library. Cargo still builds a
//! custom binary (including its checks and initialisation) without alteration.
use crate::fs;
use crate::rules::{Cargo, has_kind};
use proc_macro2::TokenStream;
use serde_json::Value;

pub(in crate::launch) fn library<'a>(cargo: &Cargo<'a>, bin: &Value) -> Option<&'a Value> {
    let source = fs::read_to_string(bin["src_path"].as_str()?).ok()?;
    let lib = cargo.game["targets"]
        .as_array()?
        .iter()
        .find(|t| has_kind(t, "lib") || has_kind(t, "rlib"))?;
    let name = lib["name"].as_str()?;
    if !forwarder(&source, name) {
        return None;
    }
    // Building the library must not admit a game whose launcher Cargo
    // would refuse because one of its required features is disabled.
    if let Some(required) = bin["required-features"].as_array() {
        let own = cargo.metadata["resolve"]["nodes"]
            .as_array()?
            .iter()
            .find(|node| node["id"] == cargo.game["id"])?;
        let enabled = own["features"].as_array()?;
        if required.iter().any(|key| !enabled.contains(key)) {
            return None;
        }
    }
    let sdk = cargo.game["dependencies"]
        .as_array()?
        .iter()
        .find(|d| crate::source::is_sdk(&d["name"]) && d["kind"].is_null())?;
    if sdk["rename"].as_str().unwrap_or(sdk["name"].as_str()?) != "thrum" {
        return None;
    }
    Some(lib)
}

fn forwarder(source: &str, lib: &str) -> bool {
    let tokens = |text: &str| text.parse::<TokenStream>().map(|stream| stream.to_string());
    // What the file says about itself is no work.
    let code: Vec<_> = source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//!"))
        .collect();
    let Ok(actual) = tokens(&code.join("\n")) else {
        return false;
    };
    let expected = format!("fn main() -> thrum::Result {{ {lib}::game().run() }}");
    tokens(&expected).is_ok_and(|forward| actual == forward)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_plain_forwarder_can_use_the_single_library_build() {
        let source = "fn main() -> thrum::Result { starboard::game().run() }";
        assert!(forwarder(source, "starboard"));
        assert!(forwarder(
            "//! A game.\n\n// game\nfn main()->thrum::Result{starboard::game( ).run()}",
            "starboard"
        ));
        assert!(!forwarder(source, "other"));
        assert!(!forwarder(
            "fn main() -> thrum::Result {record();starboard::game().run()}",
            "starboard"
        ));
        assert!(!forwarder(
            "#[cfg(unix)] fn main() -> thrum::Result {starboard::game().run()}",
            "starboard"
        ));
        assert!(!forwarder(
            "fn main() -> thrum::Result {starboard::game().run(",
            "starboard"
        ));
    }
}
