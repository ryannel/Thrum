//! Exercise the real Web launch through the Cargo fixture. Stop at binding,
//! before browser startup. The version check and the build must use one tool.
#[cfg(unix)]
#[test]
fn web_development_selects_the_locked_tool_and_builds_the_game_once() {
    use super::{Scratch, use_test_host};
    use serde_json::Value;
    use std::{fs, os::unix::fs::PermissionsExt as _, path::Path, process::Command};

    let game = Scratch::new(env!("CARGO_PKG_VERSION"), env!("THRUM_TOOL_REVISION"));
    let root = &game.0;
    use_test_host(root);
    fs::write(
        root.join("src/main.rs"),
        "fn main() -> thrum::Result { game::game().run() }",
    )
    .unwrap();
    let metadata = root.join("metadata.json");
    let mut graph: Value = serde_json::from_slice(&fs::read(&metadata).unwrap()).unwrap();
    graph["packages"][2]["version"] = "0.2.129".into();
    fs::write(&metadata, format!("{graph}\n")).unwrap();
    let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bin");
    let home = root.join("cargo home");
    let version = home.join("thrum/web/0.2.129/bin");
    let local = version.join("wasm-bindgen");
    let launch = |debug_names: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_thrum"));
        command
            .env_remove("CARGO_MAKEFLAGS")
            .env_remove("THRUM_LEASE_BUILD_MODE");
        if debug_names {
            command.env("CARGO_BUILD_JOBS", "1");
        } else {
            command.env_remove("CARGO_BUILD_JOBS");
        }
        let reply = command
            .args(["run", "--web"])
            .current_dir(root)
            .env("THRUM_FIXTURE", root)
            .env("THRUM_COUNT_CARGO", "1")
            .env("THRUM_BACKGROUND", "1")
            .env("THRUM_WEB_DEBUG_NAMES", if debug_names { "1" } else { "0" })
            .env("PATH", &bin)
            .env("CARGO_HOME", &home)
            .env("RUSTC", bin.join("rustc"))
            .env("THRUM_CHECKED_RULES_DIGEST", "must not reach the web build")
            .env("THRUM_SDK_CONTENT_JSON", "must not reach the web build")
            .output()
            .unwrap();
        assert!(!reply.status.success());
        String::from_utf8(reply.stderr).unwrap()
    };

    let first = launch(false);
    assert!(
        first.contains("0.2.129") && first.contains("0.2.130"),
        "{first}"
    );
    assert!(
        first.contains("--root") && first.contains("thrum/web/0.2.129"),
        "{first}"
    );
    assert!(!root.join("target/sdk").exists());
    fs::create_dir_all(&version).unwrap();
    fs::copy(bin.join("wasm-bindgen"), &local).unwrap();
    assert!(
        launch(false).contains("--root"),
        "check the version inside the folder"
    );
    assert!(!root.join("target/sdk").exists());
    fs::write(
        &local,
        br#"#!/bin/sh
if [ "$1" = --version ]; then echo "wasm-bindgen 0.2.129"; exit 0; fi
printf '%s\n' "$*" > "$THRUM_FIXTURE/bound"
exit 55
"#,
    )
    .unwrap();
    fs::set_permissions(&local, fs::Permissions::from_mode(0o755)).unwrap();
    let last = launch(false);
    assert!(last.contains("wasm-bindgen refused"), "{last}");
    let flags = fs::read_to_string(root.join("bound")).unwrap();
    assert!(flags.contains("--target web") && flags.contains("--remove-name-section"));
    let commands = fs::read_to_string(root.join("commands")).unwrap();
    let jobs = std::thread::available_parallelism().unwrap().get() / 3;
    if jobs >= 2 {
        let expected = format!("--jobs={jobs}");
        for build in ["clippy", "--crate-type rlib", "--crate-type=cdylib"] {
            assert!(
                commands
                    .lines()
                    .any(|line| line.contains(build) && line.contains(&expected)),
                "{build} did not share the launch budget: {commands}"
            );
        }
    }
    assert_eq!(
        commands
            .lines()
            .filter(|s| s.contains("--crate-type=cdylib"))
            .count(),
        1
    );
    // Both halves of a fresh launch must see the same saved revision.
    // A copy can change the accepted rules and preserve the original date.
    let revision = || fs::read_to_string(root.join("compiled-web")).unwrap();
    let initial = revision();
    assert_ne!(initial.trim(), "");
    assert_eq!(
        fs::read_to_string(root.join("compiled-probe")).unwrap(),
        initial
    );
    assert_eq!(
        fs::read_to_string(root.join("probe-entry")).unwrap().trim(),
        root.to_str().unwrap()
    );
    let compile = commands
        .lines()
        .find(|cmd| cmd.contains("--crate-type=cdylib"))
        .unwrap();
    assert!(
        compile.ends_with("-- -C debuginfo=none -C strip=debuginfo"),
        "skip DWARF without stripping WebAssembly target features: {compile}"
    );
    assert!(compile.contains("profile.dev.package.thrum-engine.opt-level"));
    fs::write(root.join("commands"), "").unwrap();
    let source = root.join("src/lib.rs");
    let time = fs::metadata(&source).unwrap().modified().unwrap();
    fs::write(&source, "mod rules {}\nfn paint() {}").unwrap();
    fs::File::options()
        .write(true)
        .open(source)
        .unwrap()
        .set_modified(time)
        .unwrap();
    let debug = launch(true);
    assert!(debug.contains("wasm-bindgen refused"), "{debug}");
    assert_ne!(revision(), initial);
    assert_eq!(
        fs::read_to_string(root.join("compiled-probe")).unwrap(),
        revision()
    );
    let commands = fs::read_to_string(root.join("commands")).unwrap();
    let compile = commands
        .lines()
        .find(|cmd| cmd.contains("--crate-type=cdylib"))
        .unwrap();
    assert!(!compile.contains("profile.dev.package.thrum-engine.opt-level"));
    assert!(!commands.contains("--jobs"), "{commands}");
    assert!(!compile.contains("debuginfo") && !compile.contains("strip="));
    let flags = fs::read_to_string(root.join("bound")).unwrap();
    assert!(!flags.contains("--remove-name-section"));
    assert_eq!(
        fs::read(root.join("Cargo.lock")).unwrap(),
        b"original lock contents"
    );
}
