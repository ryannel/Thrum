use std::{
    fs,
    path::{Component, Path},
};

use crate::source::{COMPILER, PACKAGED, REVISION, SDK, URL, VERSION, VERSIONS, patches};

type TemplateFile = (&'static str, &'static [u8]);

/// The templates `thrum new --template` makes, the default first.
pub(crate) const NAMES: [&str; 7] = [
    "2d",
    "platformer",
    "top-down",
    "3d",
    "3d-empty",
    "first-person",
    "multiplayer",
];

macro_rules! file {
    ($template:literal, $source:literal, $target:literal) => {
        (
            $target,
            include_bytes!(concat!("../templates/", $template, "/", $source)),
        )
    };
}

const TWO_D: &[TemplateFile] = &[
    file!("2d", "lib.rs.in", "src/lib.rs"),
    file!("2d", "rules.rs.in", "src/rules.rs"),
    file!(
        "2d",
        "assets/ship/ship.sheet.ron",
        "assets/ship/ship.sheet.ron"
    ),
    file!("2d", "assets/ship/ship.png", "assets/ship/ship.png"),
];

const PLATFORMER: &[TemplateFile] = &[
    file!("platformer", "lib.rs.in", "src/lib.rs"),
    file!("platformer", "rules.rs.in", "src/rules.rs"),
    file!("platformer", "playtests.rs.in", "src/playtests.rs"),
    file!("platformer", "screen.rs.in", "src/screen.rs"),
    file!(
        "platformer",
        "assets/content/levels/foundry.ron",
        "assets/content/levels/foundry.ron"
    ),
    file!(
        "platformer",
        "assets/content/levels/rooftops.ron",
        "assets/content/levels/rooftops.ron"
    ),
    file!("platformer", "assets/dusk/dusk.png", "assets/dusk/dusk.png"),
    file!(
        "platformer",
        "assets/dusk/dusk.sheet.ron",
        "assets/dusk/dusk.sheet.ron"
    ),
    file!("platformer", "assets/hero/hero.png", "assets/hero/hero.png"),
    file!(
        "platformer",
        "assets/hero/hero.sheet.ron",
        "assets/hero/hero.sheet.ron"
    ),
    file!(
        "platformer",
        "assets/roofs/roofs.png",
        "assets/roofs/roofs.png"
    ),
    file!(
        "platformer",
        "assets/roofs/roofs.sheet.ron",
        "assets/roofs/roofs.sheet.ron"
    ),
];

const TOP_DOWN: &[TemplateFile] = &[
    file!("top-down", "lib.rs.in", "src/lib.rs"),
    file!("top-down", "rules.rs.in", "src/rules.rs"),
];

const THREE_D: &[TemplateFile] = &[
    file!("3d", "src/lib.rs", "src/lib.rs"),
    file!("3d", "src/rules.rs", "src/rules.rs"),
    file!("3d", "src/playtests.rs", "src/playtests.rs"),
    file!("3d", "src/screen.rs", "src/screen.rs"),
    file!("3d", "assets/person.glb", "assets/person.glb"),
    file!("3d", "assets/person.py", "assets/person.py"),
    file!("3d", "assets/sounds/beacon.wav", "assets/sounds/beacon.wav"),
    file!("3d", "assets/sounds/ember.wav", "assets/sounds/ember.wav"),
    file!("3d", "assets/sounds/jump.wav", "assets/sounds/jump.wav"),
    file!("3d", "assets/sounds/splash.wav", "assets/sounds/splash.wav"),
];

const THREE_D_EMPTY: &[TemplateFile] = &[
    file!("3d-empty", "src/lib.rs", "src/lib.rs"),
    file!("3d-empty", "src/rules.rs", "src/rules.rs"),
];

const FIRST_PERSON: &[TemplateFile] = &[
    file!("first-person", "src/lib.rs", "src/lib.rs"),
    file!("first-person", "src/rules.rs", "src/rules.rs"),
    file!("first-person", "src/screen.rs", "src/screen.rs"),
    file!(
        "first-person",
        "assets/sounds/bounce.wav",
        "assets/sounds/bounce.wav"
    ),
    file!(
        "first-person",
        "assets/sounds/evening.wav",
        "assets/sounds/evening.wav"
    ),
    file!(
        "first-person",
        "assets/sounds/jump.wav",
        "assets/sounds/jump.wav"
    ),
    file!(
        "first-person",
        "assets/sounds/light.wav",
        "assets/sounds/light.wav"
    ),
    file!(
        "first-person",
        "assets/sounds/throw.wav",
        "assets/sounds/throw.wav"
    ),
];

const MULTIPLAYER: &[TemplateFile] = &[
    file!("multiplayer", "lib.rs.in", "src/lib.rs"),
    file!("multiplayer", "rules.rs.in", "src/rules.rs"),
    file!(
        "2d",
        "assets/ship/ship.sheet.ron",
        "assets/ship/ship.sheet.ron"
    ),
    file!("2d", "assets/ship/ship.png", "assets/ship/ship.png"),
];

pub(crate) fn create(
    folder: &Path,
    template: &str,
    registry: Option<&str>,
    engine: &crate::engine::Settings,
) -> Result<(), String> {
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
    let (alias, source) = if PACKAGED == "yes" {
        let registry = registry.map_or_else(String::new, |name| format!(", registry = {name:?}"));
        (SDK, format!("version = {VERSION:?}{registry}"))
    } else {
        (
            "thrum",
            format!("package = {SDK:?}, git = {URL:?}, rev = {REVISION:?}"),
        )
    };
    let patches = patches();
    let runtime = if template == "multiplayer" {
        "multiplayer"
    } else {
        "pinned-metal"
    };
    let play = if template == "multiplayer" {
        format!(", \"{alias}/pinned-metal\"")
    } else {
        String::new()
    };
    // The 3D templates can show weather: `scene.weather(Weather::fair())` needs nothing else.
    let play = match template {
        "3d" | "first-person" => format!(", \"{alias}/outdoors\""),
        _ => play,
    };
    let requires_play = if template == "multiplayer" {
        ""
    } else {
        "required-features = [\"play\"]\n"
    };
    let manifest = format!(
        "[package]\nname = {name:?}\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n\n[features]\ndefault = [\"play\"]\nplay = [\"{alias}/play\", \"{alias}/ui\", \"{alias}/sound\"{play}]\n\n[[bin]]\nname = {name:?}\npath = \"src/main.rs\"\n{requires_play}\n[dependencies]\n{alias} = {{ {source}, default-features = false, features = [{runtime:?}] }}\n\n{patches}"
    );
    let entry = format!("fn main() -> thrum::Result {{\n    {crate_name}::game().run()\n}}\n");
    let test = format!(
        "#[test]\nfn game_starts() {{\n    assert!({crate_name}::game().test().is_ok());\n}}\n"
    );
    fs::create_dir(folder)
        .map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    let result = (|| {
        let template_files = match template {
            "platformer" => PLATFORMER,
            "top-down" => TOP_DOWN,
            "3d" => THREE_D,
            "3d-empty" => THREE_D_EMPTY,
            "first-person" => FIRST_PERSON,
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
        let resolved = engine.lockfile(&manifest, name);
        let versions = resolved.as_deref().unwrap_or(VERSIONS);
        put(folder, "Cargo.lock", versions.as_bytes())?;
        put(folder, "src/main.rs", entry.as_bytes())?;
        put(folder, "tests/game.rs", test.as_bytes())?;
        let toolchain = format!(
            "# The Rust this version of Thrum is tested with. rustup downloads it if it is missing.\n\
             [toolchain]\nchannel = {COMPILER:?}\nprofile = \"minimal\"\n\
             components = [\"clippy\", \"rustfmt\"]\n"
        );
        put(folder, "rust-toolchain.toml", toolchain.as_bytes())?;
        put(folder, ".gitignore", b"/target/\n/export/\n")?;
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
        return Err(format!("cannot write {}: {error}", folder.display()));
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

fn put(folder: &Path, name: &str, data: &[u8]) -> std::io::Result<()> {
    let path = folder.join(name);
    fs::create_dir_all(path.parent().expect("template file has a parent"))?;
    fs::write(path, data)
}
