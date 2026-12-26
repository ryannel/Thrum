use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("locate checkout")
}

#[test]
fn profiles_match() {
    let canonical = fs::read(checkout().join(".config/sim2d-profile/clippy.toml"))
        .expect("read canonical rules profile");
    assert_eq!(
        include_bytes!("../support/portable-profile.toml").as_slice(),
        canonical
    );
}

struct Game(PathBuf);
impl Drop for Game {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove test game");
    }
}

impl Game {
    fn new() -> Self {
        Self::named("rules-refusal")
    }

    fn named(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
        drop(fs::remove_dir_all(&path));
        fs::create_dir(&path).expect("create game directory");
        let game = Self(path);
        // The build cache can replace the original harness during a long run.
        fs::copy(
            std::env::current_exe().expect("locate checkout test executable"),
            game.checker(),
        )
        .expect("retain the same checker for every case");
        fs::create_dir(game.0.join("src")).expect("create source directory");
        let sdk = serde_json::to_string(&checkout().join("crates/thrum")).expect("quote SDK path");
        let package = env!("THRUM_SDK_PACKAGE");
        fs::write(
            game.0.join("Cargo.toml"),
            format!(
                r#"[workspace]
[package]
name = "checked-example"
version = "0.1.0"
edition = "2024"
[dependencies]
thrum = {{ package = "{package}", path = {sdk}, default-features = false }}
"#
            ),
        )
        .expect("write game manifest");
        fs::write(
            game.0.join("src/lib.rs"),
            r#"mod rules;
pub fn game() -> thrum::Game {
    thrum::Game::new("Checked").add(thrum::rules_module!(crate::rules))
        .scene(|scene: &mut thrum::Scene| scene.rules(rules::score))
}
"#,
        )
        .expect("write game entry point");
        assert!(
            game.command("cargo")
                .args(["generate-lockfile", "--offline"])
                .status()
                .expect("resolve offline game dependencies")
                .success()
        );
        game
    }

    fn checker(&self) -> PathBuf {
        self.0
            .join(format!("checker{}", std::env::consts::EXE_SUFFIX))
    }

    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut cmd = Command::new(program);
        cmd.current_dir(&self.0)
            .env("CARGO_TARGET_DIR", self.0.join("target"))
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .env(
                "CARGO_BUILD_BUILD_DIR",
                checkout().join("target/rules-refusal-build"),
            )
            .env("CARGO_INCREMENTAL", "0");
        cmd
    }

    fn checked(&self, rules: String) -> std::process::Output {
        fs::write(self.0.join("src/rules.rs"), rules).expect("write rules case");
        self.checking().output().expect("run checkout checker")
    }

    /// What `thrum check` with these words notes for the maker of the game.
    fn noted(&self, words: &str) -> [String; 2] {
        let mut check = self.checking();
        let output = check.env("THRUM_TEST_CHECK_GAME", words).output();
        let output = output.expect("run checkout checker");
        let said =
            [output.stdout, output.stderr].map(|own| String::from_utf8_lossy(&own).into_owned());
        assert!(output.status.success(), "{said:?}");
        said
    }

    /// `thrum check` in this game's folder.
    fn checking(&self) -> Command {
        let mut check = self.command(self.checker());
        check
            .args([
                "--ignored",
                "--exact",
                "rules_refusal::checked_game",
                "--nocapture",
            ])
            .env("THRUM_TEST_CHECK_GAME", "--check");
        check
    }

    fn check(&self, addition: &str, expected: Option<(&str, &str)>) {
        let output = self.checked(format!("pub fn score() {{}}\n{addition}\n"));
        let error = String::from_utf8_lossy(&output.stderr);
        if let Some((name, advice)) = expected {
            assert!(
                !output.status.success() && error.contains(name) && error.contains(advice),
                "{addition}: {error}"
            );
        } else {
            assert!(
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout).contains("Checked rules "),
                "{addition}: {error}"
            );
        }
    }
}

// Use the checkout entry point so the game links this worktree offline.
// A child process gives every check the game's cwd and captures default stderr.
#[test]
#[ignore = "long: build the real rules crate and game probe once for the table"]
fn checked_game() -> ExitCode {
    if let Ok(words) = std::env::var("THRUM_TEST_CHECK_GAME") {
        return thrum_cli::entry(
            words.split(' ').map(str::to_owned),
            Some(&checkout()),
            &thrum_cli::ProcessEnvironment::from_vars(std::env::vars_os()),
        );
    }
    let _alone = shared_build();
    let game = Game::new();
    game.check("", None);
    game.check("static DATA: [u32; 2] = [1,2];", None);
    game.check(
        "pub struct Once(pub u32); pub static BONUS: Once = Once(50);",
        None,
    );
    game.check(
        "mod rewards { pub struct AtomicU32(pub u32); }
         use rewards::AtomicU32 as OnceLock;
         static BONUS: Option<OnceLock> = Some(OnceLock(50));
         static EXTRA: rewards::AtomicU32 = rewards::AtomicU32(10);",
        None,
    );
    game.check(
        "mod std { pub mod sync { pub struct Mutex(pub u32); } }
         static BONUS: std::sync::Mutex = std::sync::Mutex(50);",
        None,
    );
    game.check(
        "pub fn tilt(x: thrum::Num) -> thrum::Num {
             thrum::num(5.0 / 7.0) * 2.0 - (4 - x) * (1.0 / 3.0) + 0.5 * x
         }",
        None,
    );
    // What nothing in the game uses is told, and stops nothing.
    let told = game.checked(
        "#[derive(thrum::Event)] pub struct Rang;
         pub fn score(mut rang: thrum::Emit<Rang>) { rang.send(Rang); }
         pub fn take(space: thrum::Space2d<'_>) -> bool {
             space.nearest(thrum::Vec2::ZERO).on(thrum::Layer::new(\"coin\")).any()
         }"
        .to_owned(),
    );
    let notes = String::from_utf8_lossy(&told.stderr);
    assert!(
        told.status.success()
            && notes.contains("note: event Rang is sent, and no rule")
            && notes.contains("note: layer \"coin\" is asked for at "),
        "{notes}"
    );
    for &(source, name, advice) in CASES {
        game.check(source, Some((name, advice)));
    }
    a_level_file_with_names_that_fit_nothing(&game);
    ExitCode::SUCCESS
}

/// Names of a scene that no object of its level file has, and a property that nobody takes.
fn a_level_file_with_names_that_fit_nothing(game: &Game) {
    let house = [(
        "House",
        vec![thrum_cook::demo::Part::cuboid([0.0, 1.0, 0.0], [1.0; 3])],
    )];
    let nodes = serde_json::json!([
        {"name": "House", "mesh": 0}, {"name": "Chest", "mesh": 0, "extras": {"gold": 3}},
    ]);
    let level = thrum_cook::demo::level_glb(&house, &nodes, &serde_json::json!({}));
    fs::create_dir(game.0.join("assets")).expect("create asset directory");
    fs::write(game.0.join("assets/yard.level.glb"), level).expect("write the level");
    fs::write(
        game.0.join("src/rules.rs"),
        r#"use thrum::prelude::*;
prefabs! { pub const CHEST: Prefab = "chest"; }
pub fn score() {}
pub fn yard(scene: &mut Scene) {
    let walls = Layer::new("walls");
    let level = scene.level(crate::art::YARD, walls);
    level.layer("Hosue*", walls).spawns("Chest", CHEST).spawns("Barrel*", CHEST);
}
"#,
    )
    .expect("write the rules");
    fs::write(
        game.0.join("src/lib.rs"),
        r#"mod art;
mod rules;
pub fn game() -> thrum::Game {
    thrum::Game::new("Checked").add(thrum::rules_module!(crate::rules))
        .prefab(rules::CHEST, ())
        .scene(rules::yard).add(|game: thrum::Game| game)
}
"#,
    )
    .expect("write game entry point");
    let lines = [
        r#"level "yard": no object is called "Hosue*"; the nearest is "House""#,
        r#"level "yard": no object is called "Barrel*""#,
        r#"object "Chest" of level "yard": its property "gold" is given to nothing"#,
    ];
    let [_, said] = game.noted("--check --cook");
    for line in lines {
        assert!(said.contains(&format!("note: {line}")), "{line} in {said}");
    }
    let [said, _] = game.noted("--check --message-format json");
    let told = said.lines().find_map(|line| {
        let told: serde_json::Value = serde_json::from_str(line).ok()?;
        told["notes"].as_array().cloned()
    });
    let told = told.expect("the notes of the answer");
    for line in lines {
        let found = |own: &serde_json::Value| own.as_str().is_some_and(|own| own.starts_with(line));
        assert!(told.iter().any(found), "{line} in {told:?}");
    }
}

/// Hold the build folder that the games of these tests share.
fn shared_build() -> fs::File {
    let build = checkout().join("target/rules-refusal-build");
    fs::create_dir_all(&build).expect("create shared build directory");
    let lease = fs::File::create(build.join("suite.lock")).expect("open suite lock");
    lease.lock().expect("lock shared build directory");
    lease
}

/// Every command links and runs a program of its own, however the builds of the others fall.
#[test]
#[ignore = "long: commands of the real tool that build one game together just after a save"]
fn commands_started_together_after_a_save_do_not_take_each_others_programs() {
    let _alone = shared_build();
    let game = Game::named("rules-refusal-together");
    for save in 0..5 {
        let rules = format!("pub fn score() {{}}\npub const SAVE: u32 = {save};\n");
        fs::write(game.0.join("src/rules.rs"), rules).expect("save the rules");
        let commands = [(); 3].map(|()| {
            game.checking()
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("start a command")
        });
        for command in commands {
            let ended = command.wait_with_output().expect("its end");
            let said = String::from_utf8_lossy(&ended.stderr);
            assert!(ended.status.success(), "save {save}: {said}");
        }
    }
}

const STATE: &str = "Keep changing state in game components";
const CASES: &[(&str, &str, &str)] = &[
    (
        "static X: std::sync::Once = std::sync::Once::new();",
        "Once",
        STATE,
    ),
    (
        "use std::sync::Condvar as Signal; static X: Signal = Signal::new();",
        "Condvar",
        STATE,
    ),
    (
        "use core::sync::atomic::AtomicU32 as Counter; static X: Counter = Counter::new(0);",
        "AtomicU32",
        STATE,
    ),
    (
        "pub fn seed() { let _ = std::hash::RandomState::new(); }",
        "RandomState",
        "Use a deterministic hash",
    ),
    (
        "pub fn hash<H: std::hash::BuildHasher>(h: H) -> u64 { h.hash_one(5) }",
        "hash_one",
        "Use a deterministic hash",
    ),
    (
        "static X: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);",
        "AtomicU32",
        STATE,
    ),
    (
        "type C = std::sync::atomic::AtomicU32; static X: C = C::new(0);",
        "AtomicU32",
        STATE,
    ),
    (
        "static X: std::sync::Mutex<u32> = std::sync::Mutex::new(0);",
        "Mutex",
        STATE,
    ),
    (
        "static X: std::sync::RwLock<u32> = std::sync::RwLock::new(0);",
        "RwLock",
        STATE,
    ),
    (
        "static X: std::sync::OnceLock<u32> = std::sync::OnceLock::new();",
        "OnceLock",
        STATE,
    ),
    (
        "static X: std::sync::LazyLock<u32> = std::sync::LazyLock::new(|| 0);",
        "LazyLock",
        STATE,
    ),
    (
        "std::thread_local! { static X: std::cell::Cell<u32> = std::cell::Cell::new(0); }",
        "thread_local!",
        STATE,
    ),
    ("static mut X: u32 = 0;", "static mut", STATE),
    (
        "pub fn read(p: *const u32) -> u32 { unsafe { *p } }",
        "unsafe block",
        "Use safe Rust",
    ),
    ("pub unsafe fn read() {}", "unsafe fn", "Use safe Rust"),
    (
        r#"pub const BUILD: &str = env!("CARGO_PKG_NAME");"#,
        "env!",
        "Pass the value as rule input",
    ),
    (
        "#[cfg(unix)] pub fn local() {}",
        "cfg",
        "Use the same rule source",
    ),
    (
        "pub fn clock() { let _ = std::time::Instant::now(); }",
        "Instant",
        "Use the simulation tick",
    ),
    (
        r#"pub fn load() { let _ = std::fs::read("data"); }"#,
        "std::fs::read",
        "file access is outside the tick",
    ),
    (
        "pub fn reach() { crate::draw(); }",
        "cannot find function",
        "draw",
    ),
    (
        "pub fn map() { let _ = std::collections::HashMap::<u32,u32>::new(); }",
        "HashMap",
        "Use BTreeMap",
    ),
    (
        "pub fn sum(x:f32) -> f32 { x + 1.0 }",
        "float_arithmetic",
        "Use thrum::Num",
    ),
    (
        "#[derive(thrum::Data, PartialEq)] pub struct Deck(u32);",
        "PartialEq",
        "Take that trait out of the derive",
    ),
    (
        "pub fn round(x:f32) -> f32 { x.floor() }",
        "floor",
        "Use thrum::Num",
    ),
    (
        "pub fn leak(x: thrum::Num) -> f32 { thrum::Num::f32(x) }",
        "Num::f32",
        "a rule keeps a Num",
    ),
];

#[test]
fn screen_float_is_refused_in_rules() {
    let game = Game::named("rules-refusal-screen-float");
    fs::write(
        game.0.join("src/rules.rs"),
        concat!(
            "pub fn score() {}\n",
            "pub fn leak_num(n: thrum::Num) -> f32 { n.f32() }\n",
            "pub fn leak_vec2(v: thrum::Vec2) -> [f32; 2] { v.f32() }\n",
            "pub fn leak_vec3(v: thrum::Vec3) -> [f32; 3] { v.f32() }\n",
        ),
    )
    .expect("write rules case");
    let output = game
        .command(game.checker())
        .args([
            "--ignored",
            "--exact",
            "rules_refusal::checked_game",
            "--nocapture",
        ])
        .env("THRUM_TEST_CHECK_GAME", "--check")
        .output()
        .expect("run checkout checker");
    assert!(
        !output.status.success(),
        "rules calling .f32() unexpectedly passed:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let error = String::from_utf8_lossy(&output.stderr);
    for line in ["rules.rs:2:", "rules.rs:3:", "rules.rs:4:"] {
        assert!(error.contains(line), "missing {line} in:\n{error}");
    }
    assert!(
        error.contains(".f32()") && error.contains("a rule keeps a Num"),
        "missing rule-keeps-Num message in:\n{error}"
    );
}
