use std::path::Path;

use serde_json::Value;

use crate::refusal::Refusal;

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const REVISION: &str = env!("THRUM_TOOL_REVISION");
pub(crate) const SDK: &str = env!("THRUM_SDK_PACKAGE");
/// The Rust this engine is built and tested with, which every new game names too.
pub(crate) const COMPILER: &str = env!("THRUM_COMPILER");
/// The outside crates this engine is built and tested with. A new game starts from these versions, so that it gets
/// the wasm-bindgen its web tool reads, and nothing newer that nobody here has built. Cargo drops what it does not use.
pub(crate) const VERSIONS: &str = include_str!(concat!(env!("OUT_DIR"), "/engine.lock"));
pub(crate) const PACKAGED: &str = env!("THRUM_TOOL_PACKAGED");
pub(crate) const URL: &str = env!("THRUM_TOOL_SOURCE");

const WGPU_PIN: &str = "30.0.1";

pub(super) fn is_sdk(name: &Value) -> bool {
    name == SDK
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

/// Check the actual pin edges of the game's renderer, not unrelated packages
/// that happen to have those names and sources in the workspace lockfile.
pub(super) fn has_wgpu_patches(info: &Value, engine: &Value) -> bool {
    resolved_dependency(info, engine, |p| p["name"] == "thrum-render").is_some_and(|render| {
        ["wgpu-core", "wgpu-hal"].into_iter().all(|name| {
            resolved_dependency(info, render, |p| p["name"] == name).is_some_and(|p| {
                p["version"] == WGPU_PIN
                    && p["source"].as_str().is_none_or(|s| s.starts_with("git+"))
            })
        })
    })
}

pub(super) fn patch_help() -> String {
    format!(
        "pinned-metal requires both wgpu patches. Add or restore:\n{}\nIf Cargo.lock was resolved on the portable backend, keep it and run \
         `cargo update -p wgpu-core --precise {WGPU_PIN}` after restoring the patches.",
        patches()
    )
}

/// Cargo can reject an existing portable lock before reporting the resolved SDK's features.
pub(super) fn backend_resolution_help(diagnostic: &str, web: bool) -> Option<String> {
    let package = ["wgpu-core", "wgpu-hal"].into_iter().find(|name| {
        diagnostic.contains(&format!("failed to select a version for `{name}`"))
            && diagnostic.contains(&format!("`{name} = \"={WGPU_PIN}\"`"))
    })?;
    if web {
        Some(format!(
            "The web build does not need Metal patches. To keep the feature and refresh its \
             lockfile, run `cargo update -p {package} --precise {WGPU_PIN}`."
        ))
    } else {
        Some(patch_help())
    }
}

/// The Cargo feature that puts the SDK's development parts in this game's build, by the name the
/// game gives the SDK.
pub(crate) fn dev_feature(game: &Value) -> crate::Result<String> {
    let sdk = game["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|dependency| is_sdk(&dependency["name"]) && dependency["kind"].is_null())
        .ok_or("the game must depend on thrum")?;
    let name = sdk["rename"].as_str().or(sdk["name"].as_str());
    Ok(format!(
        "{}/dev",
        name.ok_or("Cargo metadata omitted name")?
    ))
}

pub(super) fn resolved_thrum<'a>(info: &'a Value, game: &Value) -> Result<&'a Value, Refusal> {
    resolved_dependency(info, game, |package| is_sdk(&package["name"]))
        .or_else(|| {
            // Older checkout tools used this name. A registry crate with
            // that name does not identify Thrum.
            resolved_dependency(info, game, |package| {
                package["name"] == "thrum"
                    && package["source"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("git+"))
            })
        })
        .ok_or_else(|| Refusal::new("no-game", "the game must depend on thrum"))
}

pub(super) fn wasm_bindgen_version<'a>(info: &'a Value, game: &Value) -> Result<&'a str, Refusal> {
    let sdk = resolved_thrum(info, game)?;
    resolved_dependency(info, sdk, |p| p["name"] == "wasm-bindgen")
        .and_then(|binding| binding["version"].as_str())
        .ok_or_else(|| {
            Refusal::new(
                "no-game",
                "Cargo did not resolve wasm-bindgen for the SDK's web runner",
            )
        })
}

pub(super) fn resolved_dependency<'a>(
    info: &'a Value,
    parent: &Value,
    matches_package: impl Fn(&Value) -> bool,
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
            .find(|package| package["id"] == dep["pkg"] && matches_package(package))
    })
}

/// Check before any operation that can cook, generate a file or build the game.
pub(crate) fn require_match(
    info: &Value,
    game: &Value,
    legacy: Option<&Path>,
) -> Result<(), Refusal> {
    let mismatch = |message: String| Refusal::new("no-game", message);
    let engine = resolved_thrum(info, game)?;
    let version = engine["version"]
        .as_str()
        .ok_or_else(|| mismatch("Cargo metadata omitted the thrum version".to_owned()))?;
    let source = engine["source"].as_str();
    if let Some((git, revision)) = source
        .and_then(|s| s.strip_prefix("git+"))
        .and_then(|s| s.rsplit_once('#'))
    {
        if version == VERSION && revision == REVISION {
            return Ok(());
        }
        let url = git.split_once('?').map_or(git, |(url, _)| url);
        return Err(mismatch(format!(
            "tool thrum {VERSION} at {REVISION} does not match game thrum {version} at {revision}. Install the matching tool with: cargo install --locked --git {url} --rev {revision} thrum-cli"
        )));
    }
    if PACKAGED == "yes" && source.and_then(registry_index).is_some() {
        return if version == VERSION {
            Ok(())
        } else {
            Err(mismatch(format!(
                "tool thrum {VERSION} does not match game thrum {version}. Install the matching tool with: cargo install thrum-cli --version {version}"
            )))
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
    Err(mismatch(format!(
        "tool thrum {VERSION} at {REVISION} requires a matching git source, but the game resolved thrum {version} from {}. Install the tool for its declared revision with cargo install --locked --git {URL} --rev {REVISION} thrum-cli.",
        source.unwrap_or("a local path")
    )))
}
