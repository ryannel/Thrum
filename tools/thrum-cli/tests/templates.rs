use std::{
    fs,
    path::PathBuf,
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

#[test]
fn each_template_writes_a_game_and_pins_the_tool_revision() {
    let path = std::env::temp_dir().join(format!(
        "thrum-templates-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).expect("template scratch");
    let scratch = Scratch(path);
    for name in ["2d", "platformer", "top-down"] {
        let output = Command::new(env!("CARGO_BIN_EXE_thrum"))
            .current_dir(&scratch.0)
            .args(["new", "game", "--template", name])
            .output()
            .expect("run the installed tool");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let game = scratch.0.join("game");
        let text = |file: &str| fs::read_to_string(game.join(file)).expect("template file");
        assert!(text("Cargo.toml").contains(env!("THRUM_TOOL_REVISION")));
        assert!(text("src/lib.rs").contains("pub fn game() -> Game"));
        assert!(text("tests/game.rs").contains("game().test()"));
        if name == "top-down" {
            assert!(text("src/lib.rs").contains("ui.bar"));
            assert!(text("src/rules.rs").contains("Follower"));
        }
        let agents = fs::read_to_string(game.join("AGENTS.md")).expect("template guidance");
        assert!(agents.contains("`thrum mcp`"), "{name}");
        fs::remove_dir_all(game).expect("remove one generated game");
    }
}
