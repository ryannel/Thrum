use std::{path::Path, sync::LazyLock};

use serde_json::Value;

use crate::{engine::release::Release, refusal::Refusal};

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const REVISION: &str = env!("THRUM_TOOL_REVISION");
/// The Rust this engine is built and tested with, which every new game names too.
pub(crate) const COMPILER: &str = env!("THRUM_COMPILER");
pub(crate) const URL: &str = env!("THRUM_TOOL_SOURCE");

/// The one crate a game names. It holds no engine code and says where the compiled engine is.
pub(crate) const GAME_CRATE: &str = "thrum";
/// The engine's own crate, which this repository's examples name and compile with themselves.
pub(crate) const SDK: &str = env!("THRUM_SDK_PACKAGE");

pub(super) fn is_sdk(name: &Value) -> bool {
    name == GAME_CRATE || name == SDK
}

/// What this computer has of the release this tool came with. A tool from a checkout has none.
pub(crate) fn released() -> Option<&'static Release> {
    static RELEASE: LazyLock<Option<Release>> = LazyLock::new(|| {
        // It runs from `~/.thrum/<version>/tool`.
        let tool = std::env::current_exe().ok()?;
        Release::at(tool.ancestors().nth(2)?)
    });
    RELEASE.as_ref()
}

/// What a game writes to name this tool's engine, and the source Cargo then writes in its lock file.
pub(super) fn dependency() -> (String, String) {
    if let Some(release) = released() {
        let from = |word: &str| release.from(word).unwrap_or_default();
        let (source, checksum) = (from("source"), from("checksum"));
        return (
            format!("{GAME_CRATE} = \"={VERSION}\""),
            format!("source = {source:?}\nchecksum = {checksum:?}\n"),
        );
    }
    let checkout = Path::new(env!("THRUM_TOOL_CHECKOUT"));
    if checkout.is_dir() {
        return (in_checkout(checkout), String::new());
    }
    (
        format!("{GAME_CRATE} = {{ git = {URL:?}, rev = {REVISION:?} }}"),
        format!("source = \"git+{URL}?rev={REVISION}#{REVISION}\"\n"),
    )
}

/// What a game writes to name the engine in a checkout, where somebody may be changing it.
fn in_checkout(checkout: &Path) -> String {
    let path = checkout.join("crates/sdk").to_string_lossy().into_owned();
    format!("{GAME_CRATE} = {{ path = {path:?} }}")
}

/// The Cargo feature that puts the engine's development parts in one of this repository's
/// examples, by the name the example gives the engine. A game's compiled engine has them.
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
        .ok_or_else(|| Refusal::new("no-game", "the game must depend on thrum"))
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

/// The repository that holds the engine a game names, and the version of `wasm-bindgen` it is
/// compiled with, which a page's program has to be bound by.
pub(super) fn wasm_bindgen_version(info: &Value, game: &Value) -> Result<String, Refusal> {
    let engine = resolved_thrum(info, game)?;
    // `crates/sdk/Cargo.toml` in the repository.
    let manifest = Path::new(engine["manifest_path"].as_str().unwrap_or_default());
    let locked = manifest
        .ancestors()
        .nth(3)
        .and_then(|root| crate::fs::read_to_string(root.join("Cargo.lock")).ok());
    locked
        .as_deref()
        .and_then(|lock| lock.split_once("\nname = \"wasm-bindgen\"\nversion = \""))
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(version, _)| version.to_owned())
        .ok_or_else(|| {
            Refusal::new(
                "no-game",
                "the engine's Cargo.lock does not name the wasm-bindgen its pages need",
            )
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
    let path = Path::new(engine["manifest_path"].as_str().unwrap_or_default());
    let one_crate = engine["name"] == GAME_CRATE;
    let Some(source) = engine["source"].as_str() else {
        // A checkout of the engine, which somebody may be editing.
        let root = path.ancestors().nth(3).unwrap_or(path);
        if legacy.is_some_and(|legacy| root == legacy) || one_crate && version == VERSION {
            return Ok(());
        }
        return Err(mismatch(if one_crate {
            format!(
                "tool thrum {VERSION} does not match game thrum {version} in {0}. Install that checkout's tool with: cargo install --locked --path {0}/tools/thrum-cli",
                root.display()
            )
        } else {
            format!(
                "a game names the engine by its one crate. In [dependencies] write {}, with no features, and delete the [patch.crates-io] table",
                in_checkout(root)
            )
        }));
    };
    if let Some((git, revision)) = source
        .strip_prefix("git+")
        .and_then(|source| source.rsplit_once('#'))
    {
        if version != VERSION || revision != REVISION {
            let url = git.split_once('?').map_or(git, |(url, _)| url);
            return Err(mismatch(format!(
                "tool thrum {VERSION} at {REVISION} does not match game thrum {version} at {revision}. Install the matching tool with: cargo install --locked --git {url} --rev {revision} thrum-cli"
            )));
        }
        if one_crate {
            return Ok(());
        }
        return Err(mismatch(format!(
            "a game names the engine by its one crate. In [dependencies] write {}, with no features, and delete the [patch.crates-io] table",
            dependency().0
        )));
    }
    if released().is_some() && one_crate {
        return if version == VERSION {
            Ok(())
        } else {
            Err(mismatch(format!(
                "this game's Cargo.toml names thrum {version}, and its Cargo.lock still has {VERSION}. Run cargo update -p thrum, and then the same command again"
            )))
        };
    }
    Err(mismatch(format!(
        "tool thrum {VERSION} at {REVISION} does not know thrum {version} from {source}. In [dependencies] write {}",
        dependency().0
    )))
}
