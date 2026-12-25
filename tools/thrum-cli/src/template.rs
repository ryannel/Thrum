use crate::fs;
use std::path::{Component, Path};

use crate::source::{COMPILER, GAME_CRATE, VERSION, dependency};

type TemplateFile = (&'static str, &'static [u8]);

/// The templates `thrum new --template` makes, the default first.
pub(crate) const NAMES: [&str; 8] = [
    "2d",
    "platformer",
    "top-down",
    "3d",
    "3d-empty",
    "first-person",
    "stealth",
    "multiplayer",
];

/// What a game from a template starts with, as the book's table says it.
pub(crate) fn about(name: &str) -> Option<&'static str> {
    let row = format!("--template {name}` |");
    let mut table = crate::book::chapter("new")?.lines();
    let (_, about) = table.find_map(|line| line.split_once(row.as_str()))?;
    Some(about.trim().trim_end_matches('|').trim_end())
}

/// The templates one below another, each with what it starts with.
pub(crate) fn list() -> String {
    let lines = NAMES.map(|name| format!("  {name:<14}{}", about(name).unwrap_or_default()));
    lines.join("\n")
}

/// A file of a template, which lies where a game has it.
macro_rules! file {
    ($template:literal, $path:literal) => {
        (
            $path,
            include_bytes!(concat!("../templates/", $template, "/", $path)),
        )
    };
}

const TWO_D: &[TemplateFile] = &[
    file!("2d", "src/lib.rs"),
    file!("2d", "src/rules.rs"),
    file!("2d", "assets/ship/ship.sheet.ron"),
    file!("2d", "assets/ship/ship.png"),
];

const PLATFORMER: &[TemplateFile] = &[
    file!("platformer", "src/lib.rs"),
    file!("platformer", "src/rules.rs"),
    file!("platformer", "src/playtests.rs"),
    file!("platformer", "src/screen.rs"),
    file!("platformer", "assets/content/levels/foundry.ron"),
    file!("platformer", "assets/content/levels/rooftops.ron"),
    file!("platformer", "assets/dusk/dusk.png"),
    file!("platformer", "assets/dusk/dusk.sheet.ron"),
    file!("platformer", "assets/hero/hero.png"),
    file!("platformer", "assets/hero/hero.sheet.ron"),
    file!("platformer", "assets/roofs/roofs.png"),
    file!("platformer", "assets/roofs/roofs.sheet.ron"),
];

const TOP_DOWN: &[TemplateFile] = &[
    file!("top-down", "src/lib.rs"),
    file!("top-down", "src/rules.rs"),
];

const THREE_D: &[TemplateFile] = &[
    file!("3d", "src/lib.rs"),
    file!("3d", "src/rules.rs"),
    file!("3d", "src/playtests.rs"),
    file!("3d", "src/screen.rs"),
    file!("3d", "assets/person.glb"),
    file!("3d", "assets/person.py"),
    file!("3d", "assets/sounds/beacon.wav"),
    file!("3d", "assets/sounds/ember.wav"),
    file!("3d", "assets/sounds/jump.wav"),
    file!("3d", "assets/sounds/splash.wav"),
];

const THREE_D_EMPTY: &[TemplateFile] = &[
    file!("3d-empty", "src/lib.rs"),
    file!("3d-empty", "src/rules.rs"),
];

const FIRST_PERSON: &[TemplateFile] = &[
    file!("first-person", "src/lib.rs"),
    file!("first-person", "src/rules.rs"),
    file!("first-person", "src/screen.rs"),
    file!("first-person", "assets/sounds/bounce.wav"),
    file!("first-person", "assets/sounds/evening.wav"),
    file!("first-person", "assets/sounds/jump.wav"),
    file!("first-person", "assets/sounds/light.wav"),
    file!("first-person", "assets/sounds/throw.wav"),
];

const STEALTH: &[TemplateFile] = &[
    file!("stealth", "src/lib.rs"),
    file!("stealth", "src/rules.rs"),
    file!("stealth", "src/screen.rs"),
    file!("3d", "assets/person.glb"),
    file!("3d", "assets/person.py"),
    file!("stealth", "assets/sounds/away.wav"),
    file!("stealth", "assets/sounds/bell.wav"),
    file!("stealth", "assets/sounds/caught.wav"),
    file!("stealth", "assets/sounds/clatter.wav"),
    file!("stealth", "assets/sounds/step.wav"),
    file!("stealth", "assets/sounds/throw.wav"),
];

const MULTIPLAYER: &[TemplateFile] = &[
    file!("multiplayer", "src/lib.rs"),
    file!("multiplayer", "src/rules.rs"),
    file!("2d", "assets/ship/ship.sheet.ron"),
    file!("2d", "assets/ship/ship.png"),
];

pub(crate) fn create(folder: &Path, template: &str) -> Result<(), String> {
    let Some(Component::Normal(name)) = folder.components().next_back() else {
        return Err("give the new game folder a Cargo package name".to_owned());
    };
    let name = name
        .to_str()
        .filter(|name| {
            name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
        .ok_or("give the new game folder a Cargo package name")?;
    let crate_name = name.replace('-', "_");
    let (engine, source) = dependency();
    let locked = lock_file(name, &source);
    let manifest = format!(
        "[package]\nname = {name:?}\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n\n[dependencies]\n{engine}\n"
    );
    let entry = format!("fn main() -> thrum::Result {{\n    {crate_name}::game().run()\n}}\n");
    let test = format!(
        "#[test]\nfn game_starts() {{\n    assert!({crate_name}::game().test().is_ok());\n}}\n"
    );
    fs::create_dir(folder).map_err(|error| error.to_string())?;
    let result = (|| {
        let template_files = match template {
            "platformer" => PLATFORMER,
            "top-down" => TOP_DOWN,
            "3d" => THREE_D,
            "3d-empty" => THREE_D_EMPTY,
            "first-person" => FIRST_PERSON,
            "stealth" => STEALTH,
            "multiplayer" => MULTIPLAYER,
            _ => TWO_D,
        };
        let title = title(name);
        for &(name, data) in template_files {
            if name == "src/lib.rs" {
                let source = std::str::from_utf8(data).expect("a template's source is text");
                put(folder, name, titled(source, &title).as_bytes())?;
            } else {
                put(folder, name, data)?;
            }
        }
        put(folder, "Cargo.toml", manifest.as_bytes())?;
        put(folder, "Cargo.lock", locked.as_bytes())?;
        put(folder, "src/main.rs", entry.as_bytes())?;
        put(folder, "tests/game.rs", test.as_bytes())?;
        let toolchain = format!(
            "# The Rust this version of Thrum is tested with. rustup downloads it if it is missing.\n\
             [toolchain]\nchannel = {COMPILER:?}\nprofile = \"minimal\"\n\
             components = [\"clippy\", \"rustfmt\", \"rust-src\"]\n"
        );
        put(folder, "rust-toolchain.toml", toolchain.as_bytes())?;
        put(
            folder,
            ".gitignore",
            b"/target/\n/export/\n/rust-project.json\n",
        )?;
        put(
            folder,
            "AGENTS.md",
            include_bytes!("../templates/AGENTS.md"),
        )?;
        fs::create_dir_all(folder.join("assets"))?;
        crate::catalog::write_initial(folder)
    })();
    if let Err(error) = result {
        let _cleanup = fs::remove_dir_all(folder);
        return Err(error.to_string());
    }
    Ok(())
}

/// The game's name as its folder says it: `marble-run` makes "Marble Run".
fn title(folder: &str) -> String {
    let words = folder.split(['-', '_']).filter(|word| !word.is_empty());
    let words = words.map(|word| {
        let (first, rest) = word.split_at(1);
        first.to_uppercase() + rest
    });
    words.collect::<Vec<_>>().join(" ")
}

/// A template's source with the new game's name in place of the template's own.
fn titled(source: &str, title: &str) -> String {
    const NEW: &str = "Game::new(\"";
    let start = source.find(NEW).expect("a template names its game") + NEW.len();
    let end = start + source[start..].find('"').expect("the name ends");
    format!("{}{title}{}", &source[..start], &source[end..])
}

/// The lock file Cargo would write for a new game. Without one, the first command runs Cargo three
/// more times to get it.
fn lock_file(game: &str, engine_source: &str) -> String {
    let mut packages = [
        format!("name = {game:?}\nversion = \"0.1.0\"\ndependencies = [\n {GAME_CRATE:?},\n]\n"),
        format!("name = {GAME_CRATE:?}\nversion = {VERSION:?}\n{engine_source}"),
    ];
    packages.sort();
    let [first, second] = packages;
    format!(
        "# This file is automatically @generated by Cargo.\n# It is not intended for manual editing.\nversion = 4\n\n[[package]]\n{first}\n[[package]]\n{second}"
    )
}

fn put(folder: &Path, name: &str, data: &[u8]) -> std::io::Result<()> {
    let path = folder.join(name);
    fs::create_dir_all(path.parent().expect("template file has a parent"))?;
    fs::write(path, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_book_says_what_each_template_starts_with() {
        for name in NAMES {
            let about = about(name).unwrap_or_default();
            assert!(about.ends_with('.') && about.len() > 20, "{name}: {about}");
        }
        assert!(about("first-person").unwrap().contains("through the eyes"));
    }
}
