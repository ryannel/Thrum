//! `--web`: a folder any static host serves. Every address in it is relative, so it plays under
//! any path: the page, the bound game, the sound mix's module when the game has sound, and the
//! cooked store as static files.

use std::{fs, path::Path};

use serde_json::{Value, json};

use super::{Plan, store};
use crate::{Result, args::ExportTarget, launch, rules::text, source};

const PAGE: &str = include_str!("../../support/export.html");

pub(super) fn export(plan: &Plan<'_>, folder: &Path) -> Result<Value> {
    let cargo = plan.cargo;
    let binary = plan.binary()?.to_owned();
    let mut build = plan.cargo_build(ExportTarget::Web, Some("wasm32-unknown-unknown"));
    build
        .args(["-p", text(cargo.game, "name")?, "--bin", &binary])
        .env("THRUM_SDK_CONTENT_JSON", plan.content()?);
    let wasm = plan.built(&mut build, "bin", Some("wasm"))?;
    let version = source::wasm_bindgen_version(cargo.metadata, cargo.game)?;
    let status = cargo
        .web
        .as_ref()
        .ok_or("the web export needs wasm-bindgen")?
        .command(version)?
        .args([
            "--target",
            "web",
            "--no-typescript",
            "--remove-name-section",
            "--out-name",
            "game",
            "--out-dir",
        ])
        .arg(folder)
        .arg(&wasm)
        .status()?;
    if !status.success() {
        return Err("wasm-bindgen refused the game. See its error above".into());
    }
    let sound = launch::sound_mix(cargo, Some(&plan.remaps))?;
    if let Some(sound) = &sound {
        let target = folder.join("sound");
        fs::create_dir_all(&target)?;
        fs::copy(&sound.mix, target.join("mix.wasm"))?;
        for script in ["audio.mjs", "port.mjs", "worklet.mjs"] {
            fs::copy(sound.scripts.join(script), target.join(script))?;
        }
    }
    let store_bytes = match cargo.assets.cooked_store() {
        Some(cooked) => store::copy(cooked, &folder.join("store"), store::Layout::Static)?,
        None => 0,
    };
    let page = PAGE
        .replace(
            "__THRUM_EXPORTED_STORE__",
            if store_bytes > 0 { "true" } else { "false" },
        )
        .replace(
            "__THRUM_SOUND__",
            if sound.is_some() { "true" } else { "false" },
        )
        .replace(
            "__THRUM_TITLE__",
            &text(cargo.game, "name")?
                .replace('&', "&amp;")
                .replace('<', "&lt;"),
        );
    fs::write(folder.join("index.html"), page)?;
    let size = |name: &str| fs::metadata(folder.join(name)).map_or(0, |file| file.len());
    Ok(json!({
        "artifacts": {
            "game_bg.wasm": size("game_bg.wasm"),
            "game.js": size("game.js"),
            "sound/mix.wasm": size("sound/mix.wasm"),
            "store": store_bytes,
        },
        "sound": sound.is_some(),
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_players_page_has_nothing_of_the_makers() {
        for word in ["settings", "controls", "profile", "exchangeDev"] {
            assert!(!super::PAGE.contains(word), "{word}");
        }
    }
}
