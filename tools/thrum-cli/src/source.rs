use std::path::Path;

use serde_json::Value;

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const REVISION: &str = env!("THRUM_TOOL_REVISION");
pub(crate) const URL: &str = env!("THRUM_TOOL_SOURCE");

pub(super) fn resolved_thrum<'a>(info: &'a Value, game: &Value) -> Result<&'a Value, String> {
    let id = game["id"]
        .as_str()
        .ok_or("Cargo metadata omitted the game package ID")?;
    let node = info["resolve"]["nodes"]
        .as_array()
        .and_then(|nodes| nodes.iter().find(|node| node["id"] == id))
        .ok_or("Cargo metadata omitted the game's resolution")?;
    node["deps"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|dep| {
            info["packages"]
                .as_array()?
                .iter()
                .find(|package| package["id"] == dep["pkg"] && package["name"] == "thrum")
        })
        .ok_or_else(|| "the game must depend on thrum".into())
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
