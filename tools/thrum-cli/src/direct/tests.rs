use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::SystemTime,
};

use serde_json::json;

use super::{Cargo, Inputs, Kept, Memory, WRAPPER, engine, needs_cargo, recall, remember, run};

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

    // What a dependency depends on is linked too, and Cargo names only its folder.
    let deeper = root.0.join("deeper");
    fs::create_dir(&deeper).unwrap();
    fs::write(deeper.join("libzip-2.rmeta"), "").unwrap();
    let code = deeper.join("libzip-2.rlib");
    let late = std::thread::spawn({
        let code = code.clone();
        move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            fs::write(code, "").unwrap();
        }
    });
    let folder = format!("dependency={}", deeper.display());
    let arguments = [
        "--crate-name",
        "thrum",
        "--crate-type",
        "lib",
        "-L",
        &folder,
    ];
    let live = [("THRUM_ENGINE_LIBRARY", "1")];
    wrap(&root.0, &live, &arguments);
    assert!(
        code.is_file(),
        "the engine was linked before the code it needs was written"
    );
    late.join().unwrap();
    // A folder that every crate shares also holds metadata that never gets code.
    for name in ["libchecked-3.rmeta", "libchecked-4.rmeta"] {
        fs::write(deeper.join(name), "").unwrap();
    }
    wrap(&root.0, &live, &arguments);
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
    // An engine built by another compiler is Cargo's to rebuild, not the source's fault.
    let unreadable = answer(
        r#"printf '%s\n' '{"level":"error","message":"no","code":{"code":"E0514"},"spans":[{}]}' >&2; exit 1"#,
    );
    assert!(!unreadable.success && !unreadable.refused());
    assert_eq!(written, [Path::new("/out/libberth.rmeta")]);
}

/// Run `check` for a game in `root/game` whose engine is a checkout in `root/engine`, compiled by
/// `compiler` as `path` finds it.
fn with_game(root: &Path, compiler: &Path, path: &Path, check: impl FnOnce(&Cargo<'_>)) {
    let (game, engine) = (root.join("game"), root.join("engine"));
    fs::create_dir_all(game.join("src")).unwrap();
    fs::create_dir_all(engine.join("src")).unwrap();
    fs::write(engine.join("src/lib.rs"), "").unwrap();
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
    let vars = [("PATH".into(), path.as_os_str().to_owned())];
    check(&Cargo {
        directory: &game,
        game: &metadata["packages"][0],
        metadata: &metadata,
        assets: &assets,
        legacy: None,
        structured_findings: false,
        launch_jobs: None,
        web: None,
        compiler: compiler.into(),
        path: None,
        engine: engine::Settings::from_vars(&vars, None),
    });
}

#[test]
fn a_kept_command_is_for_the_same_compiler_and_the_same_engine_sources() {
    let root = Folder::new("inputs");
    let (game, engine) = (root.0.join("game"), root.0.join("engine"));
    let rustc = root.0.join("rustc");
    fs::write(&rustc, "").unwrap();
    with_game(&root.0, &rustc, &root.0, |cargo| {
        let inputs = || Inputs::read(cargo, &game, &[b"manifest"]).unwrap();
        let kept = Memory::new();
        kept.keep(&game, inputs(), Some(7));
        let recall = |inputs: &Inputs| kept.recall(&game, inputs);

        // The game's own source is what a save changes.
        fs::write(game.join("src/lib.rs"), "pub fn game() {}").unwrap();
        assert_eq!(recall(&inputs()), Some(7));
        assert_eq!(kept.recall(&engine, &inputs()), None);
        let changed = Inputs::read(cargo, &game, &[b"changed"]).unwrap();
        assert_eq!(recall(&changed), None);
        fs::write(&rustc, "another").unwrap();
        assert_eq!(recall(&inputs()), None);
        kept.keep(&game, inputs(), Some(8));
        fs::write(engine.join("src/lib.rs"), "pub fn draw() {}").unwrap();
        assert_eq!(recall(&inputs()), None);
        kept.keep(&game, inputs(), Some(9));
        fs::create_dir_all(game.join(".cargo")).unwrap();
        fs::write(game.join(".cargo/config.toml"), "[build]\n").unwrap();
        assert_eq!(recall(&inputs()), None);

        assert!(!needs_cargo(cargo));
        fs::write(game.join("build.rs"), "fn main() {}").unwrap();
        assert!(needs_cargo(cargo));
    });
}

/// Without rustup the compiler is only the name `rustc`.
#[test]
#[cfg(unix)]
fn a_new_toolchain_behind_the_same_name_is_noticed() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    let root = Folder::new("toolchain");
    for version in ["1", "2"] {
        let bin = root.0.join(version);
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("rustc"), "").unwrap();
    }
    let bin = root.0.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let rustc = bin.join("rustc");
    symlink(root.0.join("1/rustc"), &rustc).unwrap();
    let path = std::env::join_paths([&root.0.join("empty"), &bin]).unwrap();
    with_game(&root.0, Path::new("rustc"), Path::new(&path), |cargo| {
        let inputs = || Inputs::read(cargo, &root.0, &[]).unwrap();
        let first = inputs();
        assert!(first == inputs());
        // As `brew upgrade rust` does.
        fs::remove_file(&rustc).unwrap();
        symlink(root.0.join("2/rustc"), &rustc).unwrap();
        assert!(first != inputs());
    });

    // A version manager's own program answers for whichever compiler it now starts.
    let manager = root.0.join("manager");
    let answers = |version: &str| {
        fs::write(&manager, format!("#!/bin/sh\necho {version}\n")).unwrap();
        let data = fs::File::options().write(true).open(&manager).unwrap();
        data.set_modified(SystemTime::UNIX_EPOCH).unwrap();
        fs::set_permissions(&manager, fs::Permissions::from_mode(0o755)).unwrap();
    };
    answers("1.99.1");
    with_game(&root.0, &manager, &bin, |cargo| {
        let first = Inputs::read(cargo, &root.0, &[]).unwrap();
        answers("1.99.2");
        assert!(first != Inputs::read(cargo, &root.0, &[]).unwrap());
    });
}

#[test]
#[cfg(unix)]
fn a_game_opened_again_finds_the_commands_kept_for_the_same_inputs() {
    let root = Folder::new("again");
    let project = root.0.join("rules");
    fs::create_dir_all(&project).unwrap();
    let own = [("CARGO_PRIMARY_PACKAGE", "1")];
    let keep = |suffix: &str, tests: &str| {
        let kept = root.0.join("compiler-commands");
        let mut variables = own.to_vec();
        variables.push(("THRUM_KEEP_COMMANDS", kept.to_str().unwrap()));
        let suffix = format!("extra-filename=-{suffix}");
        wrap(
            &project,
            &variables,
            &["--crate-name", "rules", tests, "-C", &suffix],
        );
    };
    keep("old", "--test");
    let started = SystemTime::now();
    keep("aa", "--test");
    keep("bb", "--crate-type=lib");
    // A refused build names no artifacts, so its commands are found by when Cargo gave them.
    let mut commands = Kept::since(&root.0, &project, started);
    commands.sort_by_key(Kept::tests);
    let names: Vec<_> = commands.iter().map(|kept| kept.name.as_str()).collect();
    assert_eq!(names, ["rules-bb", "rules-aa"]);

    let (inputs, others) = (Inputs("1".into()), Inputs("2".into()));
    remember(&project, &inputs, &commands).unwrap();
    assert_eq!(recall(&project, &root.0, &inputs), Some(commands));
    assert_eq!(recall(&project, &root.0, &others), None);
    // A copy of the folder still names the first one's files.
    let copy = root.0.join("copy");
    fs::create_dir_all(&copy).unwrap();
    fs::copy(project.join("kept-commands"), copy.join("kept-commands")).unwrap();
    assert_eq!(recall(&copy, &root.0, &inputs), None);
    fs::remove_file(root.0.join("compiler-commands/rules-aa")).unwrap();
    assert_eq!(recall(&project, &root.0, &inputs), None);
}
