use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};

use serde_json::{Value, json};

use super::{
    ANY_GAME, Cargo, MARKER, Settings, Shared, profiles, relock, setting, shared_folder, unit,
};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("thrum-engine-{name}-{}", std::process::id()));
        let _old = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn shared(&self, name: &str) -> Shared {
        Shared {
            folder: self.0.join("cache").join(name),
            root: self.0.join("cache"),
            limit: 10_000,
            checkout: None,
        }
    }

    fn game(&self, name: &str) -> PathBuf {
        self.0.join(name).join("target")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

const ENGINE: &str = "00112233445566aa";
const SCRIPT: &str = "00112233445566bb";
const GAME: &str = "00112233445566cc";
/// A package beside the game, which only that game names.
const HELPER: &str = "00112233445566dd";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// What a build of one engine crate, its build script and the game leaves in each Cargo layout,
/// and the messages Cargo prints about it.
fn cargo(target: &Path, folders: bool, text: &str) -> Vec<Value> {
    let debug = target.join("debug");
    let out = |package: &str, hash: &str, file: &str| {
        let (folder, record) = if folders {
            let folder = debug.join("build").join(package).join(hash);
            (folder.join("out"), folder.join("fingerprint"))
        } else {
            (
                debug.join("deps"),
                debug.join(".fingerprint").join(format!("{package}-{hash}")),
            )
        };
        write(&folder.join(file), text);
        write(&record.join("done"), text);
        folder.join(file)
    };
    let library = out("engine", ENGINE, &format!("libengine-{ENGINE}.rlib"));
    let program = out("engine", ENGINE, &format!("libengine-{ENGINE}.dylib"));
    let shared = out("engine", ENGINE, &format!("libthrum-{ENGINE}.dylib"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        for file in [&program, &shared] {
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let generated = if folders {
        debug.join("build/engine").join(SCRIPT).join("out")
    } else {
        debug.join("build").join(format!("engine-{SCRIPT}/out"))
    };
    write(&generated.join("generated.rs"), text);
    let game = out("game", GAME, &format!("libgame-{GAME}.rlib"));
    let helper = out("helper", HELPER, &format!("libhelper-{HELPER}.rlib"));
    let own = target.parent().unwrap().join("Cargo.toml");
    vec![
        json!({"reason": "build-script-executed", "package_id": "registry+x#engine@1.0.0",
            "out_dir": generated}),
        json!({"reason": "compiler-artifact", "package_id": "registry+x#engine@1.0.0",
            "manifest_path": "/elsewhere/engine/Cargo.toml", "fresh": false,
            "filenames": [library, program, shared]}),
        json!({"reason": "compiler-artifact", "package_id": "path+file:///x#game@0.1.0",
            "manifest_path": own, "fresh": false, "filenames": [game]}),
        json!({"reason": "compiler-artifact", "package_id": "path+file:///beside/helper#0.1.0",
            "manifest_path": "/beside/helper/Cargo.toml", "fresh": false, "filenames": [helper]}),
    ]
}

fn build(shared: &Shared, target: &Path, folders: bool) -> bool {
    let first = shared.fill(target, || ()).unwrap();
    let compiled = !target.join("debug").exists();
    let artifacts = if compiled {
        cargo(target, folders, "built")
    } else {
        Vec::new()
    };
    shared
        .keep(target.parent().unwrap(), target, &artifacts, first)
        .unwrap();
    compiled
}

#[test]
fn a_second_game_starts_with_the_first_ones_engine_and_none_of_its_own_files() {
    for folders in [true, false] {
        let root = Folder::new(if folders { "folders" } else { "names" });
        let shared = root.shared("live");
        let (one, two) = (root.game("one"), root.game("two"));
        assert!(build(&shared, &one, folders));
        assert!(!build(&shared, &two, folders));
        let files = |target: &Path| {
            let mut found = BTreeSet::new();
            let mut folders = vec![target.to_owned()];
            while let Some(folder) = folders.pop() {
                for entry in fs::read_dir(folder).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        folders.push(path);
                    } else {
                        found.insert(path.strip_prefix(target).unwrap().to_owned());
                    }
                }
            }
            found
        };
        let mut expected = files(&one);
        expected.retain(|path| {
            let path = path.to_string_lossy();
            !path.contains(GAME) && !path.contains(HELPER)
        });
        assert_eq!(files(&two), expected);
        for path in &expected {
            let times =
                [&one, &two].map(|t| fs::metadata(t.join(path)).unwrap().modified().unwrap());
            assert!(path.ends_with(MARKER) || times[0] == times[1], "{path:?}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            let same = |end: &str| {
                let path = expected
                    .iter()
                    .find(|path| path.to_string_lossy().ends_with(end));
                let path = path.unwrap();
                let file = |target: &Path| fs::metadata(target.join(path)).unwrap().ino();
                file(&one) == file(&two)
            };
            // A scanned program stays the same file. Cargo's records must not, and the engine's
            // library would be read again after each new link.
            assert!(same(&format!("libengine-{ENGINE}.dylib")));
            assert!(!same(&format!("libthrum-{ENGINE}.dylib")) && !same(".rlib") && !same("done"));
        }
    }
}

#[test]
fn games_starting_at_once_wait_for_one_build() {
    let root = Folder::new("together");
    let compiled = AtomicU32::new(0);
    std::thread::scope(|scope| {
        for index in 0..4 {
            let (root, compiled) = (&root, &compiled);
            scope.spawn(move || {
                let target = root.game(&format!("game{index}"));
                if build(&root.shared("live"), &target, true) {
                    compiled.fetch_add(1, Ordering::Relaxed);
                }
                assert!(target.join("debug/build/engine").join(ENGINE).is_dir());
            });
        }
    });
    assert_eq!(compiled.load(Ordering::Relaxed), 1);
}

#[test]
fn a_game_says_at_once_that_it_waits_for_another_games_build() {
    let root = Folder::new("waiting");
    let shared = root.shared("live");
    let one = root.game("one");
    let lock = shared.fill(&one, || panic!("nobody else builds")).unwrap();
    let (heard, waits) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let two = scope.spawn(|| {
            let waiting = move || heard.send(()).unwrap();
            let first = root.shared("live").fill(&root.game("two"), waiting);
            first.unwrap().is_none()
        });
        // The first build still holds its lock here.
        waits.recv_timeout(Duration::from_secs(8)).unwrap();
        let artifacts = cargo(&one, true, "built");
        shared
            .keep(one.parent().unwrap(), &one, &artifacts, lock)
            .unwrap();
        assert!(two.join().unwrap());
    });
}

#[test]
fn only_an_engine_checkouts_own_packages_are_shared_by_path() {
    let root = Folder::new("shares");
    let shared = Shared {
        checkout: Some("/engine".into()),
        ..root.shared("live")
    };
    let shares = |shared: &Shared, path: &str| {
        let artifact = json!({"package_id": format!("path+file://{path}#0.1.0")});
        shared.shares(Path::new("/engine/tmp/game"), &artifact)
    };
    assert!(shares(&shared, "/engine/crates/thrum"));
    assert!(!shares(&shared, "/engine/tmp/game/rules"));
    assert!(!shares(&shared, "/beside/helper"));
    assert!(!shares(&root.shared("live"), "/engine/crates/thrum"));
}

#[test]
fn a_failed_first_build_leaves_the_next_game_to_build() {
    let root = Folder::new("failed");
    let shared = root.shared("live");
    let lock = shared.fill(&root.game("one"), || ()).unwrap();
    assert!(lock.is_some());
    drop(lock);
    assert!(build(&shared, &root.game("two"), true));
}

#[test]
fn a_checkouts_rebuilt_unit_replaces_the_kept_one() {
    let root = Folder::new("checkout");
    let shared = Shared {
        checkout: Some("/elsewhere".into()),
        ..root.shared("live")
    };
    let (one, two) = (root.game("one"), root.game("two"));
    build(&shared, &one, true);
    build(&shared, &two, true);
    let artifacts = cargo(&one, true, "edited");
    shared
        .keep(one.parent().unwrap(), &one, &artifacts, None)
        .unwrap();
    assert!(shared.fill(&two, || ()).unwrap().is_none());
    let library = format!("debug/build/engine/{ENGINE}/out/libengine-{ENGINE}.rlib");
    assert_eq!(fs::read_to_string(two.join(library)).unwrap(), "edited");
}

#[test]
fn old_and_oversized_builds_go_but_not_one_in_use() {
    let root = Folder::new("tidy");
    let kept = |name: &str, days: u64, size: &str| {
        let folder = root.0.join("cache").join(name);
        write(&folder.join("size"), size);
        write(&folder.join("units/one"), "");
        write(&folder.join("used"), "");
        let day = Duration::from_hours(24);
        let then = SystemTime::now() - day * u32::try_from(days).unwrap();
        let file = fs::File::options()
            .write(true)
            .open(folder.join("used"))
            .unwrap();
        file.set_modified(then).unwrap();
        folder
    };
    let forgotten = kept("live-forgotten", 30, "10");
    let running = kept("live-running", 40, "10");
    let older = kept("live-older", 3, "6000");
    let newer = kept("live-newer", 1, "6000");
    // The cache's folder may be one that a person also keeps other things in.
    let theirs = root.0.join("cache/photographs");
    write(&theirs.join("harbour.png"), "");
    let lock = fs::File::create(running.with_extension("lock")).unwrap();
    lock.lock_shared().unwrap();
    build(&root.shared("live"), &root.game("one"), true);
    assert_eq!(
        [forgotten, running, older, newer].map(|folder| folder.is_dir()),
        [false, true, false, true]
    );
    assert!(theirs.join("harbour.png").is_file());
}

#[test]
fn a_unit_is_named_by_its_hash_in_either_layout() {
    let name = |path: &str| unit(Path::new(path));
    let hash = Some(ENGINE.to_owned());
    assert_eq!(
        name(&format!("debug/build/engine/{ENGINE}/out/x.rlib")),
        hash
    );
    assert_eq!(name(&format!("debug/deps/libengine-{ENGINE}.rlib")), hash);
    assert_eq!(name(&format!("debug/build/engine-{ENGINE}/out")), hash);
    assert_eq!(name("debug/libgame.rlib"), None);
    assert_eq!(name("debug/deps/engine-0011223344556zzz.d"), None);
}

#[test]
fn a_new_game_takes_the_kept_versions_under_its_own_name() {
    let package = |name: &str, more: &str| {
        format!("[[package]]\nname = {name:?}\nversion = \"1.0.0\"\n{more}")
    };
    let file = |packages: &[String]| format!("# Cargo\nversion = 4\n\n{}", packages.join("\n"));
    let (adler, zeno) = (
        package("adler", "source = \"r\"\n"),
        package("zeno", "source = \"r\"\n"),
    );
    let deps = "dependencies = [\n \"adler\",\n]\n";
    let first = file(&[adler.clone(), package("berth", deps), zeno.clone()]);
    let kept = relock(&first, "berth", ANY_GAME).unwrap();
    assert_eq!(
        relock(&kept, ANY_GAME, "zz-top").unwrap(),
        file(&[adler.clone(), zeno.clone(), package("zz-top", deps)])
    );
    assert_eq!(relock(&kept, ANY_GAME, "berth").unwrap(), first);
    // Two packages of one name need names Cargo writes differently.
    assert_eq!(relock(&kept, ANY_GAME, "zeno"), None);
}

#[test]
fn the_persons_settings_are_read_as_cargo_reads_them() {
    let root = Folder::new("settings");
    let home = root.0.join("home");
    let game = root.0.join("work/game");
    write(
        &home.join(".cargo/config.toml"),
        "[build]\n# a cache\nrustc-wrapper = \"/opt/sccache\"\n",
    );
    fs::create_dir_all(&game).unwrap();
    let settings = |vars: &[(&str, &str)]| {
        let mut all = vec![("HOME".into(), home.clone().into_os_string())];
        all.extend(vars.iter().map(|&(key, value)| (key.into(), value.into())));
        Settings::from_vars(&all, Some(&home.join(".cargo")))
    };
    let own = |settings: Settings| settings.wrapper(&game).unwrap();
    assert_eq!(own(settings(&[])), "/opt/sccache");
    assert_eq!(own(settings(&[("RUSTC_WRAPPER", "ccache")])), "ccache");
    write(
        &root.0.join("work/.cargo/config.toml"),
        "build.rustc-wrapper = 'tools/wrap'\n",
    );
    assert_eq!(own(settings(&[])), root.0.join("work/tools/wrap"));
    assert_eq!(
        setting("[env]\nrustc-wrapper = \"x\"\n", "build", "rustc-wrapper"),
        None
    );

    let elsewhere = root.0.join("elsewhere");
    let moved = settings(&[("THRUM_ENGINE_CACHE", elsewhere.to_str().unwrap())]);
    assert_eq!(moved.folder.unwrap(), elsewhere);
    assert!(settings(&[]).folder.unwrap().starts_with(&home));
    assert!(settings(&[("THRUM_ENGINE_CACHE", "off")]).folder.is_none());

    // A setting that cannot be used is not ignored in silence.
    let right = settings(&[("THRUM_ENGINE_CACHE_GIB", "20")]);
    assert_eq!(right.ignored, Vec::<String>::new());
    let wrong = settings(&[
        ("THRUM_ENGINE_CACHE", "beside/me"),
        ("THRUM_ENGINE_CACHE_GIB", "20 GB"),
    ]);
    assert!(wrong.folder.is_none() && wrong.limit.is_none());
    assert!(wrong.ignored[0].starts_with("THRUM_ENGINE_CACHE is beside/me"));
    assert!(wrong.ignored[1].starts_with("THRUM_ENGINE_CACHE_GIB is 20 GB"));
}

#[test]
fn only_a_manifests_profiles_change_its_engine() {
    let manifest =
        "[package]\nname = \"a\"\n[profile.dev.package.png]\nopt-level = 1\n[features]\n";
    assert_eq!(
        profiles(manifest),
        "[profile.dev.package.png]\nopt-level = 1\n"
    );
}

#[test]
fn a_game_in_the_engines_own_workspace_keeps_the_workspaces_target_folder() {
    let root = Folder::new("workspace");
    let folder = root.0.join("checkout/examples/game");
    fs::create_dir_all(&folder).unwrap();
    let assets =
        crate::catalog::Assets::prepare(&folder, folder.join("target"), false, true, None, false)
            .unwrap();
    let vars = [(
        "THRUM_ENGINE_CACHE".into(),
        root.0.join("cache").into_os_string(),
    )];
    let shares = |workspace: &str, source: Value, target: &str| {
        let sdk = env!("THRUM_SDK_PACKAGE");
        let metadata = json!({
            "packages": [
                {"id": "game", "name": "game", "source": null, "dependencies":
                    [{"name": sdk, "rename": "thrum", "kind": null}]},
                {"id": "sdk", "name": sdk, "source": source,
                    "manifest_path": root.0.join("checkout/crates/thrum/Cargo.toml")},
            ],
            "resolve": {"nodes": [
                {"id": "game", "deps": [{"name": "thrum", "pkg": "sdk"}]},
                {"id": "sdk", "deps": [], "features": []},
            ]},
            "workspace_root": root.0.join(workspace),
            "target_directory": "/target",
            "build_directory": target,
        });
        let cargo = Cargo {
            directory: &folder,
            game: &metadata["packages"][0],
            metadata: &metadata,
            assets: &assets,
            legacy: None,
            structured_findings: false,
            launch_jobs: None,
            web: None,
            compiler: "rustc".into(),
            path: None,
            engine: Settings::from_vars(&vars, None),
        };
        shared_folder(&cargo).is_some()
    };
    let git = json!("git+https://example.test/thrum#0123456789");
    assert!(!shares("checkout", Value::Null, "/target"));
    assert!(shares("elsewhere", Value::Null, "/target"));
    assert!(shares("elsewhere", git.clone(), "/target"));
    // A person who told Cargo where units go keeps them there.
    assert!(!shares("elsewhere", git, "/units"));
}
