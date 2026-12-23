use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use serde_json::json;

use super::{Cargo, Inputs, Kept, Memory, WRAPPER, engine, needs_cargo, run};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("thrum-direct-{name}-{}", std::process::id()));
        let _old = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("compiler-commands")).unwrap();
        Self(folder.canonicalize().unwrap())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

/// Run the wrapper as Cargo does, with `echo` for a compiler, and return what the compiler got.
fn wrap(folder: &Path, variables: &[(&str, &str)], arguments: &[&str]) -> String {
    let output = Command::new("/bin/sh")
        .args(["-c", WRAPPER, "wrapper", "/bin/echo"])
        .args(arguments)
        .current_dir(folder)
        .env("THRUM_KEEP_COMMANDS", folder.join("compiler-commands"))
        .envs(variables.iter().copied())
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

#[test]
#[cfg(unix)]
fn the_wrapper_keeps_the_games_own_command_and_no_secrets() {
    let root = Folder::new("kept");
    let out = root.0.join("out");
    let out = out.to_str().unwrap();
    let about = "Two lines\nand a \"quote\"";
    let own = [
        ("CARGO_PRIMARY_PACKAGE", "1"),
        ("CARGO_PKG_DESCRIPTION", about),
        ("CARGO_REGISTRY_TOKEN", "secret"),
    ];
    let arguments = [
        "--crate-name",
        "berth",
        "src/lib.rs",
        "--json=diagnostic-rendered-ansi,artifacts",
        "--emit=dep-info,metadata,link",
        "--cfg",
        "feature=\"a b\"",
        "-C",
        "debuginfo=2",
        "-C",
        "incremental=/cargo/state",
        "-C",
        "extra-filename=-00aa",
        "--out-dir",
        out,
        "--extern",
        "thrum=/engine/libthrum.rmeta",
    ];
    assert_eq!(wrap(&root.0, &own, &arguments), arguments.join(" "));
    // Another crate's command is passed on and not kept.
    wrap(
        &root.0,
        &[],
        &["--crate-name", "png", "-C", "extra-filename=-00bb"],
    );
    let names: Vec<_> = fs::read_dir(root.0.join("compiler-commands"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["berth-00aa"]);

    let file = format!("{out}/libberth-00aa.rmeta");
    let artifact = json!({"filenames": ["/target/debug/libberth.rlib", file]});
    let kept = Kept::read(&root.0, &artifact).unwrap();
    assert_eq!(kept.folder, root.0);
    assert!(
        kept.environment
            .contains(&("CARGO_PKG_DESCRIPTION".into(), about.into()))
    );
    assert!(!format!("{kept:?}").contains("secret"));
    assert_eq!(
        kept.dependency("thrum"),
        Some(OsStr::new("thrum=/engine/libthrum.rmeta"))
    );

    let again = kept.command(Path::new("/new"), &["-Cdebuginfo=0".as_ref()]);
    assert_eq!(again.get_program(), "/bin/echo");
    let given: Vec<_> = again
        .get_args()
        .map(|value| value.to_str().unwrap())
        .collect();
    assert_eq!(
        given,
        [
            "--crate-name",
            "berth",
            "src/lib.rs",
            "--json=artifacts,future-incompat,unused-externs-silent",
            "--emit=metadata,link",
            "--cfg",
            "feature=\"a b\"",
            "-C",
            "incremental=/cargo/state-direct",
            "-C",
            "extra-filename=-00aa",
            "--out-dir",
            "/new",
            "--extern",
            "thrum=/engine/libthrum.rmeta",
            "-Cdebuginfo=0",
        ]
    );
    // A game folder that moved has another output folder than the command says.
    let moved = json!({"filenames": ["/moved/libberth-00aa.rmeta"]});
    assert_eq!(Kept::read(&root.0, &moved), None);
}

#[test]
#[cfg(unix)]
fn the_wrapper_calls_the_persons_own_wrapper_first() {
    let root = Folder::new("chained");
    let chained = [("THRUM_NEXT_WRAPPER", "/bin/echo")];
    let arguments = ["--crate-name", "png"];
    assert_eq!(
        wrap(&root.0, &chained, &arguments),
        "/bin/echo --crate-name png"
    );
    // A cache cannot know source that has just changed.
    let own = [chained[0], ("CARGO_PRIMARY_PACKAGE", "1")];
    assert_eq!(wrap(&root.0, &own, &arguments), "--crate-name png");
}

#[test]
#[cfg(unix)]
fn only_the_live_build_makes_the_engine_a_shared_library() {
    let root = Folder::new("engine");
    let rmeta = root.0.join("libpng-1.rmeta");
    fs::write(&rmeta, "").unwrap();
    // Cargo starts the engine once the dependency's metadata is there, before its code is.
    let code = root.0.join("libpng-1.rlib");
    let late = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        fs::write(code, "").unwrap();
    });
    let png = format!("png={}", rmeta.display());
    let arguments = [
        "--crate-name",
        "thrum",
        "--crate-type",
        "lib",
        "-C",
        "extra-filename=-7f",
        "--extern",
        &png,
    ];
    let live = wrap(&root.0, &[("THRUM_ENGINE_LIBRARY", "1")], &arguments);
    late.join().unwrap();
    assert!(live.contains("libpng-1.rlib --crate-type dylib"), "{live}");
    // Every game links this file from a folder of its own.
    assert!(
        live.ends_with("-install_name,@rpath/libthrum-7f.dylib"),
        "{live}"
    );
    assert_eq!(wrap(&root.0, &[], &arguments), arguments.join(" "));
}

#[test]
#[cfg(unix)]
fn a_compilers_messages_are_told_apart_from_its_failures() {
    let mut written = Vec::new();
    let mut answer = |script: &str| {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        run(&mut command, |file| {
            written.push(file.to_owned());
            Ok(())
        })
        .unwrap()
    };
    let refused = answer(
        r#"printf '%s\n' '{"artifact":"/out/libberth.rmeta","emit":"metadata"}' >&2
        printf '%s\n' '{"level":"error","message":"no","rendered":"error: no\n","spans":[{}]}' >&2; exit 1"#,
    );
    assert!(refused.refused());
    assert_eq!(refused.rendered(), "error: no\n");
    assert_eq!(refused.messages[0]["reason"], "compiler-message");
    // Cargo may still build a game whose direct compilation crashed.
    let crashed = answer("echo 'internal error' >&2; exit 101");
    assert!(!crashed.success && !crashed.refused());
    assert_eq!(crashed.rendered(), "internal error\n");
    assert_eq!(written, [Path::new("/out/libberth.rmeta")]);
}

#[test]
fn a_kept_command_is_for_the_same_compiler_and_the_same_engine_sources() {
    let root = Folder::new("inputs");
    let (game, engine) = (root.0.join("game"), root.0.join("engine"));
    fs::create_dir_all(game.join("src")).unwrap();
    fs::create_dir_all(engine.join("src")).unwrap();
    fs::write(engine.join("src/lib.rs"), "").unwrap();
    fs::write(root.0.join("rustc"), "").unwrap();
    let package = |id: &str, folder: &Path| {
        json!({"id": id, "source": null, "manifest_path": folder.join("Cargo.toml"),
            "targets": [{"kind": ["lib"]}]})
    };
    let metadata = json!({
        "packages": [package("game", &game), package("engine", &engine)],
        "resolve": {"nodes": [{"id": "game", "deps": []}]},
    });
    let assets =
        crate::catalog::Assets::prepare(&game, game.join("target"), false, true, None, false)
            .unwrap();
    let cargo = Cargo {
        directory: &game,
        game: &metadata["packages"][0],
        metadata: &metadata,
        assets: &assets,
        legacy: None,
        structured_findings: false,
        launch_jobs: None,
        web: None,
        compiler: root.0.join("rustc").into(),
        path: None,
        engine: engine::Settings::default(),
    };
    let inputs = || Inputs::read(&cargo, &[b"manifest"]).unwrap();
    let kept = Memory::new();
    kept.keep(&game, inputs(), Some(7));
    let recall = |inputs: &Inputs| kept.recall(&game, inputs);

    // The game's own source is what a save changes.
    fs::write(game.join("src/lib.rs"), "pub fn game() {}").unwrap();
    assert_eq!(recall(&inputs()), Some(7));
    assert_eq!(kept.recall(&engine, &inputs()), None);
    assert_eq!(recall(&Inputs::read(&cargo, &[b"changed"]).unwrap()), None);
    fs::write(root.0.join("rustc"), "another").unwrap();
    assert_eq!(recall(&inputs()), None);
    fs::write(root.0.join("rustc"), "").unwrap();
    kept.keep(&game, inputs(), Some(8));
    fs::write(engine.join("src/lib.rs"), "pub fn draw() {}").unwrap();
    assert_eq!(recall(&inputs()), None);

    assert!(!needs_cargo(&cargo));
    fs::write(game.join("build.rs"), "fn main() {}").unwrap();
    assert!(needs_cargo(&cargo));
}
