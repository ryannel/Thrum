use std::{path::Path, process::Command};

use thrum_test_support::Scratch;

use super::*;

const RULES: &str = "pub fn jump() -> i32 { 2 }\n";

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().expect("a folder")).expect("make a folder");
    fs::write(path, text).expect("write a file");
}

/// A game that names an engine beside it and keeps its rules in a package of their own.
fn game(root: &Path) {
    write(
        root,
        "Cargo.toml",
        "# A game.\n[package]\nname = \"climb\"\n[features]\nplay = []\n[lib]\npath = \"src/lib.rs\"\n\
         [dependencies]\nthrum = { package = \"thrum-engine\", path = \"../engine/crates/thrum\" }\n\
         helper = { path = \"helper\" }\n[patch.crates-io]\nwgpu-hal = { path = \"../engine/vendor/hal\" }\n",
    );
    write(
        root,
        "helper/Cargo.toml",
        "[package]\nname = \"helper\"\n[dependencies]\nother = { path = \"../../other\" }\n",
    );
    write(root, "helper/src/lib.rs", "");
    write(root, "Cargo.lock", "# now\n");
    write(root, "src/lib.rs", "pub mod rules;\n");
    write(root, "src/rules.rs", RULES);
    write(root, "assets/hero.png", "pixels");
    write(root, "assets/.hidden", "no");
    write(root, "target/debug/big", "no");
}

fn rule_set(root: &Path) -> String {
    rules::saved_identity(&root.join("src/lib.rs"), false).expect("an identity")
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|why| panic!("{}: {why}", path.display()))
}

#[test]
fn a_kept_edition_becomes_a_game_that_leads_to_the_same_engine_and_goes_away() {
    let scratch = Scratch::new("edition");
    let now = scratch.join("climb");
    game(&now);
    let now = fs::canonicalize(now).expect("a folder");
    let kept = as_built(&now, &rule_set(&now)).expect("its files");
    let names: Vec<_> = kept.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "Cargo.lock",
            "Cargo.toml",
            "assets/hero.png",
            "helper/Cargo.toml",
            "helper/src/lib.rs",
            "src/lib.rs",
            "src/rules.rs"
        ]
    );

    // The rules go on without the copy, which is the take's.
    write(&now, "src/rules.rs", "pub fn jump() -> i32 { 3 }\n");
    let refused = as_built(&now, &rule_set(&scratch.join("climb")).replace('0', "1"));
    assert!(
        refused.expect_err("other rules").contains("edited after"),
        "says why"
    );
    let copy = Copy::of_files(&now, &kept).expect("a copy");
    assert_eq!(text(&copy.game().join("src/rules.rs")), RULES);
    let manifest = text(&copy.game().join("Cargo.toml"));
    let beside = now.parent().expect("a folder");
    for kept in [
        "# A game.",
        "path = \"src/lib.rs\"",
        "path = \"helper\"",
        "[workspace]",
    ] {
        assert!(manifest.contains(kept), "{kept} in {manifest}");
    }
    for lead in ["engine/crates/thrum", "engine/vendor/hal"] {
        let whole = format!("{:?}", beside.join(lead));
        assert!(manifest.contains(&whole), "{whole} in {manifest}");
    }
    let helper = text(&copy.game().join("helper/Cargo.toml"));
    assert!(
        helper.contains(&format!("{:?}", beside.join("other"))),
        "{helper}"
    );

    // Another copy leaves one in use alone, and takes away what nobody holds.
    let folder = copy.folder.clone();
    let left = now.join("target/beside/1-0");
    write(&left, "in-use", "");
    let other = Copy::of_files(&now, &kept).expect("another copy");
    assert!(!left.exists() && folder.exists());
    drop((copy, other));
    assert!(!folder.exists());
    let outside = Files::from([("../out".to_owned(), Vec::new())]);
    assert!(Copy::of_files(&now, &outside).is_err());
}

#[test]
fn a_commit_becomes_a_game_with_the_engine_of_today() {
    let scratch = Scratch::new("edition-commit");
    let now = scratch.join("games/climb");
    game(&now);
    let git = |arguments: &[&str]| {
        let done = Command::new("git")
            .arg("-C")
            .arg(scratch.join("games"))
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(arguments)
            .run_and_read()
            .expect("git");
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&[
        "add",
        "climb/Cargo.toml",
        "climb/src",
        "climb/assets",
        "climb/helper",
    ]);
    git(&["commit", "-q", "-m", "Jump twice"]);
    write(&now, "src/rules.rs", "pub fn jump() -> i32 { 3 }\n");
    let moved = text(&now.join("Cargo.toml")).replace("../engine", "../../engine-2");
    write(&now, "Cargo.toml", &moved);

    let now = fs::canonicalize(now).expect("a folder");
    let (copy, named) = Copy::at_revision(&now, "HEAD").expect("the commit");
    assert!(named.ends_with(" Jump twice"), "{named}");
    assert_eq!(text(&copy.game().join("src/rules.rs")), RULES);
    let manifest = text(&copy.game().join("Cargo.toml"));
    let engine = now.ancestors().nth(2).expect("a folder").join("engine-2");
    assert!(
        manifest.contains(engine.to_str().expect("text")),
        "{manifest}"
    );
    assert!(!manifest.contains("engine/"), "{manifest}");
    // The commit had no lockfile, and the engine is today's.
    assert_eq!(text(&copy.game().join("Cargo.lock")), "# now\n");

    for bad in ["no-such-thing", "--output=x"] {
        let refused = Copy::at_revision(&now, bad)
            .err()
            .expect("a refusal")
            .to_string();
        assert!(refused.contains(bad), "{refused}");
    }
}

#[test]
fn a_member_of_a_workspace_is_copied_with_what_it_inherits() {
    let scratch = Scratch::new("edition-workspace");
    write(
        &scratch.join(""),
        "Cargo.toml",
        "[workspace]\nmembers = [\"games/*\"]\nexclude = [\"x\"]\n[workspace.dependencies]\n\
         thrum = { package = \"thrum-engine\", path = \"engine\" }\n[profile.dev]\nopt-level = 1\n",
    );
    write(&scratch.join(""), "Cargo.lock", "# shared\n");
    let now = scratch.join("games/climb");
    write(
        &now,
        "Cargo.toml",
        "[package]\nname = \"climb\"\n[dependencies]\nthrum = { workspace = true }\n",
    );
    write(&now, "src/lib.rs", "pub mod rules;\n");
    write(&now, "src/rules.rs", RULES);
    let now = fs::canonicalize(now).expect("a folder");
    let kept = as_built(&now, &rule_set(&now)).expect("its files");
    let copy = Copy::of_files(&now, &kept).expect("a copy");
    let workspace = text(&copy.folder.join("Cargo.toml"));
    let engine = now.ancestors().nth(2).expect("a folder").join("engine");
    assert!(workspace.contains(&format!("{engine:?}")), "{workspace}");
    assert!(workspace.contains("members = [\"game\"]") && !workspace.contains("exclude"));
    assert!(workspace.contains("opt-level = 1"));
    assert_eq!(text(&copy.folder.join("Cargo.lock")), "# shared\n");
    assert!(!text(&copy.game().join("Cargo.toml")).contains("[workspace]"));
}
