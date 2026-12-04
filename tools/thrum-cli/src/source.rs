use std::path::Path;

use serde_json::Value;

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const REVISION: &str = env!("THRUM_TOOL_REVISION");
pub(crate) const SDK: &str = "thrum-engine";
pub(crate) const PACKAGED: &str = env!("THRUM_TOOL_PACKAGED");
pub(crate) const URL: &str = env!("THRUM_TOOL_SOURCE");

pub(super) fn is_sdk(name: &Value) -> bool {
    name == SDK || name == "thrum"
}

pub(super) fn registry_index(source: &str) -> Option<&str> {
    source
        .strip_prefix("registry+")
        .or_else(|| source.starts_with("sparse+").then_some(source))
}

pub(super) fn patches() -> String {
    format!(
        "[patch.crates-io]\nwgpu-core = {{ git = {URL:?}, rev = {REVISION:?} }}\nwgpu-hal = {{ git = {URL:?}, rev = {REVISION:?} }}\n"
    )
}

/// Read Cargo's resolution, not the mere presence of text in a manifest.
pub(super) fn backend(info: &Value, game: &Value) -> Result<&'static str, String> {
    let engine = resolved_thrum(info, game)?;
    let pinned = info["resolve"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|node| node["id"] == engine["id"])
        .and_then(|node| node["features"].as_array())
        .is_some_and(|features| features.iter().any(|f| f == "pinned-metal"));
    if !pinned {
        return Ok("portable");
    }
    let packages = info["packages"]
        .as_array()
        .ok_or("Cargo omitted packages")?;
    let patched = ["wgpu-core", "wgpu-hal"].into_iter().all(|name| {
        packages.iter().any(|p| {
            p["name"] == name
                && p["version"] == "30.0.1"
                && p["source"].as_str().is_none_or(|s| s.starts_with("git+"))
        })
    });
    if patched {
        Ok("pinned-metal")
    } else {
        Err(format!(
            "pinned-metal requires both wgpu patches. Add:\n{}",
            patches()
        ))
    }
}

pub(super) fn resolved_thrum<'a>(info: &'a Value, game: &Value) -> Result<&'a Value, String> {
    resolved_dependency(info, game, is_sdk).ok_or_else(|| "the game must depend on thrum".into())
}

pub(super) fn wasm_bindgen_version<'a>(info: &'a Value, game: &Value) -> Result<&'a str, String> {
    let sdk = resolved_thrum(info, game)?;
    resolved_dependency(info, sdk, |name| name == "wasm-bindgen")
        .and_then(|binding| binding["version"].as_str())
        .ok_or_else(|| "Cargo did not resolve wasm-bindgen for the SDK's web runner".into())
}

fn resolved_dependency<'a>(
    info: &'a Value,
    parent: &Value,
    matches_name: impl Fn(&Value) -> bool,
) -> Option<&'a Value> {
    let id = parent["id"].as_str()?;
    let node = info["resolve"]["nodes"]
        .as_array()?
        .iter()
        .find(|node| node["id"] == id)?;
    node["deps"].as_array()?.iter().find_map(|dep| {
        info["packages"]
            .as_array()?
            .iter()
            .find(|package| package["id"] == dep["pkg"] && matches_name(&package["name"]))
    })
}

/// Check before any operation that can cook, generate a file or build the game.
pub(crate) fn require_match(
    info: &Value,
    game: &Value,
    legacy: Option<&Path>,
) -> Result<(), String> {
    let engine = resolved_thrum(info, game)?;
    let version = engine["version"]
        .as_str()
        .ok_or("Cargo metadata omitted the thrum version")?;
    let source = engine["source"].as_str();
    if let Some((git, revision)) = source
        .and_then(|s| s.strip_prefix("git+"))
        .and_then(|s| s.rsplit_once('#'))
    {
        if version == VERSION && revision == REVISION {
            return Ok(());
        }
        let url = git.split_once('?').map_or(git, |(url, _)| url);
        return Err(format!(
            "tool thrum {VERSION} at {REVISION} does not match game thrum {version} at {revision}. Install the matching tool with: cargo install --locked --git {url} --rev {revision} thrum-cli"
        ));
    }
    if PACKAGED == "yes" && source.and_then(registry_index).is_some() {
        return if version == VERSION {
            Ok(())
        } else {
            Err(format!(
                "tool thrum {VERSION} does not match game thrum {version}. Install the matching tool with: cargo install thrum-cli --version {version}"
            ))
        };
    }
    let path = engine["manifest_path"].as_str().map(Path::new);
    if source.is_none()
        && version == VERSION
        && legacy.is_some_and(|root| {
            path.is_some_and(|manifest| manifest == root.join("crates/thrum/Cargo.toml"))
        })
    {
        return Ok(());
    }
    Err(format!(
        "tool thrum {VERSION} at {REVISION} requires a matching git source, but the game resolved thrum {version} from {}. Install the tool for its declared revision with cargo install --locked --git {URL} --rev {REVISION} thrum-cli.",
        source.unwrap_or("a local path")
    ))
}
