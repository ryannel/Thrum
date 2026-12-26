use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove generated test games");
    }
}

fn engine(file: &str) -> String {
    let path = format!("{}/../../{file}", env!("CARGO_MANIFEST_DIR"));
    fs::read_to_string(path).expect("the engine's own file")
}

fn channel(toolchain: &str) -> String {
    let named = toolchain
        .lines()
        .find(|line| line.starts_with("channel = "));
    named.expect("a named compiler").to_owned()
}

#[test]
fn each_template_writes_a_game_that_names_the_engine_in_one_line() {
    let path = std::env::temp_dir().join(format!(
        "thrum-templates-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).expect("template scratch");
    let scratch = Scratch(path);
    for name in [
        "2d",
        "platformer",
        "top-down",
        "3d",
        "3d-empty",
        "first-person",
        "stealth",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_thrum"))
            .current_dir(&scratch.0)
            .args(["new", "marble-run", "--template", name])
            .output()
            .expect("run the installed tool");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let game = scratch.0.join("marble-run");
        let text = |file: &str| fs::read_to_string(game.join(file)).expect("template file");
        assert!(engine("rust-toolchain.toml").contains(&channel(&text("rust-toolchain.toml"))));
        // This tool was built in a checkout, whose engine its games use.
        let root = fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).unwrap();
        let named = format!("thrum = {{ path = {:?} }}\n", root.join("crates/sdk"));
        let manifest = text("Cargo.toml");
        assert!(
            manifest.ends_with(&format!("\n[dependencies]\n{named}")),
            "{manifest}"
        );
        assert!(text("src/lib.rs").contains("pub fn game() -> Game"));
        assert!(
            text("src/lib.rs").contains("Game::new(\"Marble Run\")"),
            "{name}"
        );
        assert!(text("tests/game.rs").contains("game().test()"));
        if name == "platformer" {
            let screen = text("src/screen.rs");
            assert!(screen.contains(".inside_level()") && screen.contains("camera.shake("));
            assert!(
                text("src/lib.rs")
                    .contains("fn the_view_keeps_to_the_level_from_one_end_to_the_other")
            );
        }
        if name == "top-down" {
            assert!(text("src/lib.rs").contains("ui.bar"));
            assert!(text("src/rules.rs").contains("Follower"));
        }
        if game
            .join("assets")
            .read_dir()
            .is_ok_and(|mut files| files.next().is_some())
        {
            // The repository builds the template with a catalog of its own; a game gets this one.
            let own = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("templates")
                .join(name);
            let read = |of: &Path, file: &str| fs::read(of.join("src").join(file)).ok();
            for file in ["art.rs", "art.world"] {
                assert!(
                    read(&game, file) == read(&own, file),
                    "copy {file} into {name}"
                );
            }
            let world = text("src/art.rs").contains("art.world");
            assert_eq!(world, read(&game, "art.world").is_some(), "{name}");
        }
        let mut sources = text("src/lib.rs");
        if game.join("src/screen.rs").exists() {
            sources += &text("src/screen.rs");
        }
        let menu = "scene.pause_menu(PauseMenu::new());";
        assert!(sources.contains(menu), "{name} has its player's options");
        let agents = fs::read_to_string(game.join("AGENTS.md")).expect("template guidance");
        assert!(agents.contains("`thrum mcp`"), "{name}");
        fs::remove_dir_all(game).expect("remove one generated game");
    }
}

/// The first-person template's tests play this guard, so what the chapter tells a reader to type works.
#[test]
fn the_guard_of_the_book_is_the_one_that_is_tested() {
    let guard = engine("tools/thrum-cli/templates/guard.rs");
    let chapter = engine("docs/sdk/minds.md");
    assert!(chapter.contains(&format!("```rust\n{guard}```\n")));
}

#[test]
fn every_template_agents_opens_with_the_book_then_check_then_mcp() {
    let path = std::env::temp_dir().join(format!(
        "thrum-templates-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).expect("template scratch");
    let scratch = Scratch(path);
    for name in [
        "2d",
        "platformer",
        "top-down",
        "3d",
        "3d-empty",
        "first-person",
        "stealth",
        "multiplayer",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_thrum"))
            .current_dir(&scratch.0)
            .args(["new", &format!("game-{name}"), "--template", name])
            .output()
            .expect("run the installed tool");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let agents = fs::read_to_string(scratch.0.join(format!("game-{name}")).join("AGENTS.md"))
            .expect("template guidance");
        let opening = agents.split("\n\n").nth(1).expect("an opening paragraph");
        let at = |command: &str| {
            opening
                .find(command)
                .unwrap_or_else(|| panic!("{name}: {command} in {opening}"))
        };
        assert!(at("`thrum docs`") < at("`thrum check`"), "{name}");
        assert!(at("`thrum check`") < at("`thrum mcp`"), "{name}");
    }
}
