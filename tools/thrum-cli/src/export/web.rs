//! `--web`: a folder any static host serves. Every address in it is relative, so it plays under
//! any path: the page, the bound game, the sound mix's module when the game has sound, and the
//! cooked store as static files.

use crate::fs::{self, Run as _};
use std::{io::Write as _, path::Path};

use serde_json::{Value, json};

use super::{Plan, store};
use crate::{Result, args::ExportTarget, engine::PAGE as TARGET, launch, rules::text, source};

const PAGE: &str = include_str!("../../support/export.html");

pub(super) fn export(plan: &Plan<'_>, folder: &Path, face: &Value) -> Result<Value> {
    let cargo = plan.cargo;
    let binary = plan.binary()?.to_owned();
    let mut build = plan.cargo_build(ExportTarget::Web, Some(TARGET))?;
    build
        .args(["-p", text(cargo.game, "name")?, "--bin", &binary])
        .env("THRUM_SDK_CONTENT_JSON", plan.content()?);
    let _turn = plan.turn(ExportTarget::Web)?;
    let wasm = plan.built(&mut build, "bin", Some("wasm"))?;
    let version = source::wasm_bindgen_version(cargo.metadata, cargo.game)?;
    let status = cargo
        .web
        .as_ref()
        .ok_or("the web export needs wasm-bindgen")?
        .command(&version)?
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
        .run()?;
    if !status.success() {
        return Err("wasm-bindgen refused the game. See its error above".into());
    }
    let sound = launch::sound_module(cargo, plan.stage())?;
    if let Some(sound) = &sound {
        let target = folder.join("sound");
        fs::create_dir_all(&target)?;
        fs::copy(&sound.mix, target.join("mix.wasm"))?;
        for script in ["audio.mjs", "port.mjs", "worklet.mjs"] {
            fs::copy(sound.scripts.join(script), target.join(script))?;
        }
    }
    let store = match cargo.assets.cooked_store() {
        Some(cooked) => store::copy(cooked, &folder.join("store"), store::Layout::Static)?,
        None => 0,
    };
    let size = |name: &str| fs::metadata(folder.join(name)).map_or(0, |file| file.len());
    let files = json!({
        "game_bg.wasm": size("game_bg.wasm"),
        "sound/mix.wasm": size("sound/mix.wasm"),
        "store": store,
    });
    let page = page(face, &files)?;
    fs::write(folder.join("index.html"), page)?;
    let program = fs::read(folder.join("game_bg.wasm"))?;
    Ok(json!({
        "artifacts": {
            "game_bg.wasm": size("game_bg.wasm"),
            "game.js": size("game.js"),
            "sound/mix.wasm": size("sound/mix.wasm"),
            "store": store,
        },
        "sound": sound.is_some(),
        "advice": advice(program.len(), packed(&program)?),
    }))
}

/// The page, with the game's name and colours on what stands there until the game draws. `files`
/// holds the bytes it fetches of each part before the game starts, 0 for a part there is not.
fn page(face: &Value, files: &Value) -> Result<String> {
    let has = |part: &str| (files[part].as_u64() > Some(0)).to_string();
    let name = text(face, "name")?
        .replace('&', "&amp;")
        .replace('<', "&lt;");
    Ok(PAGE
        .replace("__THRUM_EXPORTED_STORE__", &has("store"))
        .replace("__THRUM_SOUND__", &has("sound/mix.wasm"))
        .replace("__THRUM_FILES__", &files.to_string())
        .replace("__THRUM_PANEL__", text(face, "panel")?)
        .replace("__THRUM_INK__", text(face, "ink")?)
        .replace("__THRUM_ACCENT__", text(face, "accent")?)
        .replace("__THRUM_TITLE__", &name))
}

/// The bytes a server sends of `program` when it packs it with gzip.
fn packed(program: &[u8]) -> Result<usize> {
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gzip.write_all(program)?;
    Ok(gzip.finish()?.len())
}

/// How to serve the folder so that players wait for as little as possible.
fn advice(program: usize, packed: usize) -> String {
    #[expect(clippy::cast_precision_loss, reason = "a size to read")]
    let megabytes = |bytes: usize| format!("{:.1} MB", bytes as f64 / 1e6);
    format!(
        "Serve it compressed: game_bg.wasm is {}, and {} with gzip or less with brotli. Many hosts do \
         so by themselves. Where yours does not, nginx takes `gzip on; gzip_types application/wasm \
         text/javascript;` and Caddy takes `encode`. `curl -sI -H 'Accept-Encoding: gzip, br' \
         https://<your address>/game_bg.wasm` then answers with a content-encoding.",
        megabytes(program),
        megabytes(packed),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_players_page_has_nothing_of_the_makers() {
        for word in ["settings", "controls", "profile", "exchangeDev"] {
            assert!(!PAGE.contains(word), "{word}");
        }
    }

    #[test]
    fn the_page_waits_in_the_games_name_and_colours_and_knows_its_files() {
        let face = json!({"name": "Salt & <Smoke>", "panel": "#102030", "ink": "#fff6e6", "accent": "#e08a2b"});
        let files = json!({"game_bg.wasm": 9_000_000, "sound/mix.wasm": 0, "store": 31_000_000});
        let page = page(&face, &files).expect("page");
        assert!(page.contains("<h1>Salt &amp; &lt;Smoke></h1>"));
        assert!(page.contains("<title>Salt &amp; &lt;Smoke></title>"));
        for said in [
            "background: #102030",
            "color: #fff6e6",
            "background: #e08a2b",
        ] {
            assert!(page.contains(said), "{said}");
        }
        assert!(page.contains(
            "const files = {\"game_bg.wasm\":9000000,\"sound/mix.wasm\":0,\"store\":31000000};"
        ));
        assert!(!page.contains("__THRUM_"), "every place is filled");
        // What is wrong is said in words before anything large is fetched.
        let refusal = page.find("await refusal()").expect("the browser is asked");
        assert!(refusal < page.find("take(\"game_bg.wasm\")").expect("the program"));
    }

    #[test]
    fn the_export_says_how_to_serve_it_compressed() {
        let program = vec![7; 2_000_000];
        let small = packed(&program).expect("gzip");
        assert!(small < 10_000);
        let advice = advice(program.len(), small);
        assert!(
            advice.contains("game_bg.wasm is 2.0 MB, and 0.0 MB with gzip"),
            "{advice}"
        );
    }
}
