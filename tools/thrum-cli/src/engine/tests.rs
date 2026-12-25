use crate::fs;
use std::{
    fs::File,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use super::{
    Checkout, Fit, Set, Settings, Stage, brings, parts,
    release::Release,
    remove_old_objects,
    set::{setting, tidy},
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

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn settings(&self, vars: &[(&str, &str)]) -> Settings {
        let home = self.0.join("home");
        let mut all = vec![("HOME".into(), home.clone().into_os_string())];
        all.extend(vars.iter().map(|&(key, value)| (key.into(), value.into())));
        Settings::from_vars(&all, Some(&home.join(".cargo")))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

/// An engine's checkout, whose Cargo is this package's fixture and compiles nothing.
struct Engine(Folder);

impl Engine {
    fn new(name: &str) -> Self {
        let root = Folder::new(name);
        for file in ["Cargo.toml", "Cargo.lock", "crates/sdk/build.rs"] {
            root.write(&format!("thrum/{file}"), "");
        }
        root.write("thrum/crates/thrum/Cargo.toml", "");
        root.write("thrum/crates/thrum/src/lib.rs", "pub fn tide() {}");
        Self(root)
    }

    fn set(&self, target: &str, stage: Stage) -> Set {
        self.set_by("1.0.0", target, stage)
    }

    fn set_by(&self, compiler: &str, target: &str, stage: Stage) -> Set {
        let cargo = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bin/cargo");
        let fit = Fit {
            target: target.to_owned(),
            stage,
            abort: false,
            compiler: "rustc".into(),
            identity: format!("rustc {compiler}\nrelease: {compiler}\n"),
            cargo: cargo.into(),
            wrapper: None,
            home: self.0.0.join("home"),
            shows: false,
            here: false,
        };
        let checkout = Checkout::around(&self.0.0.join("thrum/crates/sdk"), &fit.home).unwrap();
        checkout.set(&fit).unwrap()
    }
}

fn made(set: &Set) -> SystemTime {
    let made = fs::metadata(set.folder.join("made")).unwrap();
    made.modified().unwrap()
}

#[test]
#[cfg(unix)]
fn an_engine_is_compiled_once_and_again_after_an_edit() {
    let engine = Engine::new("once");
    let mac = || engine.set("aarch64-apple-darwin", Stage::Making);
    let first = mac();
    // The game's one dependency names the engine, and leads to it a second time.
    for folder in ["front", "deps"] {
        let files: Vec<_> = fs::read_dir(first.folder.join(folder)).unwrap().collect();
        let [Ok(file)] = &files[..] else {
            panic!("{files:?}")
        };
        assert_eq!(file.file_name(), "libthrum_engine-00aa.rlib");
    }
    // It says where an editor finds its source, and nothing of other people's crates.
    let about = "thrum_engine|2024|crates/thrum/src/lib.rs|dev,play|";
    assert_eq!(first.lines("crate"), [about]);
    let when = made(&first);
    assert_eq!((mac(), made(&mac())), (first.clone(), when));

    let source = "thrum/crates/thrum/src/lib.rs";
    engine.0.write(source, "pub fn tide() { /* higher */ }");
    let second = mac();
    assert_ne!(second.mark, first.mark);
    // A game may still be compiling with the first one.
    assert!(first.folder.is_dir());
    // A change of the date alone is compiled to the same engine.
    engine.0.write(source, "pub fn tide() { /* higher */ }");
    let when = made(&second);
    assert_eq!(mac(), second);
    assert!(made(&second) > when);
    engine.0.write(source, "pub fn tide() { /* lower */ }");
    let third = mac();
    assert!(third.folder.is_dir() && second.folder.is_dir() && !first.folder.is_dir());
}

#[test]
#[cfg(unix)]
fn each_kind_of_build_has_an_engine_of_its_own() {
    let engine = Engine::new("kinds");
    // What its page needs to mix sound comes from the checkout.
    for file in ["audio.mjs", "port.mjs", "worklet.mjs"] {
        engine
            .0
            .write(&format!("thrum/crates/thrum-audio/web/{file}"), file);
    }
    let page = engine.set("wasm32-unknown-unknown", Stage::Making);
    let sound = page.folder.join("sound");
    assert_eq!(fs::read_dir(&sound).unwrap().count(), 4);
    let making = engine.set("aarch64-apple-darwin", Stage::Making);
    let shipping = engine.set("aarch64-apple-darwin", Stage::Shipping);
    assert!(!making.folder.join("sound").exists());
    assert_ne!(making.folder, shipping.folder);
    let page = engine.set("wasm32-unknown-unknown", Stage::Shipping);
    let flat = engine.set("wasm32-unknown-unknown", Stage::ShippingFlat);
    assert_ne!(page.folder, flat.folder);
    // Cargo is not told what leaves the 3D renderer out, so it must not find the crates of the other.
    let own = page.folder.ancestors().nth(2).unwrap();
    for work in ["cargo", "cargo-flat"] {
        assert!(
            own.join(work).join("wasm32-unknown-unknown").is_dir(),
            "{work}"
        );
    }
}

#[test]
#[cfg(unix)]
fn the_engine_of_a_checkout_that_is_gone_is_deleted() {
    let (old, new) = (Engine::new("old"), Engine::new("new"));
    let gone = old.set("aarch64-apple-darwin", Stage::Making).folder;
    fs::rename(old.0.0.join("home"), new.0.0.join("home")).unwrap();
    let gone = new.0.0.join(gone.strip_prefix(&old.0.0).unwrap());
    assert!(gone.is_dir());
    fs::remove_dir_all(old.0.0.join("thrum")).unwrap();
    let kept = new.set("aarch64-apple-darwin", Stage::Making);
    assert!(kept.folder.is_dir() && !gone.exists());
}

#[test]
#[cfg(unix)]
fn the_engine_of_a_compiler_that_nobody_uses_is_deleted() {
    let engine = Engine::new("compilers");
    let mac = |compiler| {
        engine
            .set_by(compiler, "aarch64-apple-darwin", Stage::Making)
            .folder
    };
    let (first, second) = (mac("1.0.0"), mac("1.1.0"));
    assert!(first.is_dir() && second.is_dir());
    // It says of itself when a game last asked for it.
    let used = first.ancestors().nth(2).unwrap().join("source");
    let used = fs::open_as(used, File::options().append(true)).unwrap();
    let month = Duration::from_hours(30 * 24);
    used.set_modified(SystemTime::now() - month).unwrap();
    let third = mac("1.2.0");
    assert!(!first.exists() && second.is_dir() && third.is_dir());
}

/// Three checkouts in turn each kept their engine only until the next one compiled its own.
#[test]
#[cfg(unix)]
fn an_engine_used_lately_stays_and_a_short_disk_takes_the_oldest_of_the_others() {
    let engine = Engine::new("lately");
    let versions = ["1.0.0", "1.1.0", "1.2.0", "1.3.0"];
    let all =
        versions.map(|compiler| engine.set_by(compiler, "aarch64-apple-darwin", Stage::Making));
    let folder = |set: &Set| set.folder.ancestors().nth(2).unwrap().to_owned();
    for (set, hours) in all.iter().zip([72, 48, 2]) {
        let used = fs::open_as(folder(set).join("source"), File::options().append(true)).unwrap();
        used.set_modified(SystemTime::now() - Duration::from_hours(hours))
            .unwrap();
    }
    let last = &all[3];
    let own = folder(last);
    let checkouts = own.parent().unwrap();
    let here = || all.each_ref().map(|set| set.folder.is_dir());
    let tidy = |free: &dyn Fn(usize) -> u64| {
        let sets = last.folder.parent().unwrap();
        // What the disk has free grows as engines go.
        let left = |_: &Path| Some(free(here().iter().filter(|here| **here).count()) << 30);
        tidy(checkouts, &own, sets, last, left);
    };
    tidy(&|_| 200);
    assert_eq!(here(), [true; 4], "however much they add up to");
    tidy(&|kept| if kept == 4 { 18 } else { 22 });
    assert_eq!(here(), [false, true, true, true]);
    tidy(&|_| 1);
    assert_eq!(here(), [false, false, true, true], "one is in use");

    // Whoever comes back to it is told, once, why it compiles again.
    let mut said = folder(&all[0]).into_os_string();
    said.push(".removed");
    let why = fs::read_to_string(&said).unwrap();
    assert!(why.contains("only 18 GiB free"), "{why}");
    engine.set_by("1.0.0", "aarch64-apple-darwin", Stage::Making);
    assert!(!Path::new(&said).exists());
}

#[test]
fn the_persons_wrapper_is_found_as_cargo_finds_it() {
    let root = Folder::new("wrapper");
    root.write(
        "home/.cargo/config.toml",
        "[build]\nrustc-wrapper = \"/opt/sccache\"\n",
    );
    let game = root.0.join("work/game");
    let own = |vars| root.settings(vars).wrapper(&game).unwrap();
    assert_eq!(own(&[]), "/opt/sccache");
    assert_eq!(own(&[("RUSTC_WRAPPER", "ccache")]), "ccache");
    root.write(
        "work/.cargo/config.toml",
        "build.rustc-wrapper = 'tools/wrap'\n",
    );
    assert_eq!(own(&[]), root.0.join("work/tools/wrap"));
    assert_eq!(
        setting("[env]\nrustc-wrapper = \"x\"\n", "build", "rustc-wrapper"),
        None
    );
}

#[test]
fn the_games_own_crate_that_reaches_for_the_browser_is_named() {
    let tree = "0 wasm-bindgen v0.2.130\n1 js-sys v0.3.107\n2 web-sys v0.3.107\n3 wgpu v30.0.1\n4 six v0.1.0 (/six)\n3 wgpu-types v30.0.2\n4 wgpu v30.0.1 (*)\n";
    assert_eq!(brings(tree, "six").as_deref(), Some("wgpu"));
    assert_eq!(
        brings("0 wasm-bindgen v0.2.130\n1 six v0.1.0\n", "six").as_deref(),
        Some("wasm-bindgen")
    );
    assert_eq!(brings("", "six"), None);
}

#[test]
fn a_game_that_ends_on_a_panic_gets_an_engine_that_does() {
    let root = Folder::new("panic");
    root.write(
        "game/Cargo.toml",
        "[profile.release] # for players\npanic = \"abort\"\n[profile.dist]\ninherits = \"release\"\n[profile]\ntrial.inherits = \"dist\"\ntrial.panic = \"unwind\"\nlast = { lto = true, inherits = \"dist\" }\n",
    );
    let game = root.0.join("game");
    let aborts = |vars, profile| root.settings(vars).aborts(&game, profile);
    assert!(aborts(&[], "release") && !aborts(&[], "dev"));
    assert!(aborts(&[], "dist") && !aborts(&[], "trial") && aborts(&[], "last"));
    assert!(aborts(&[("CARGO_PROFILE_DEV_PANIC", "abort")], "dev"));
    // Cargo puts a person's configuration before the manifest.
    root.write(
        "home/.cargo/config.toml",
        "[profile.release]\npanic = \"unwind\"\n",
    );
    assert!(!aborts(&[], "release"));
}

#[test]
fn a_page_is_optimised_as_one_unless_its_maker_chose() {
    let root = Folder::new("one");
    let sets = |vars, manifest: &str| {
        root.write("game/Cargo.toml", manifest);
        let mut build = std::process::Command::new("cargo");
        root.settings(vars).as_one(&mut build, &root.0.join("game"));
        let said = |name: &str| {
            let mut all = build.get_envs();
            all.find(|(key, _)| *key == name)
                .and_then(|(_, value)| Some(value?.to_str()?.to_owned()))
        };
        [
            said("CARGO_PROFILE_RELEASE_LTO"),
            said("CARGO_PROFILE_RELEASE_CODEGEN_UNITS"),
        ]
    };
    let [fat, one] = ["fat", "1"].map(|value| Some(value.to_owned()));
    assert_eq!(sets(&[], "[package]\nname = \"six\"\n"), [fat, one.clone()]);
    let own = "[profile.release]\nlto = false # quick\n";
    assert_eq!(sets(&[], own), [None, one]);
    let own = "[profile]\nrelease = { codegen-units = 16, lto = \"thin\" }\n";
    assert_eq!(sets(&[], own), [None, None]);
}

#[test]
fn the_engine_is_kept_in_the_persons_folder_or_the_one_they_name() {
    let root = Folder::new("home");
    let home = |vars| root.settings(vars).home().map_err(|why| why.to_string());
    assert_eq!(home(&[]).unwrap(), root.0.join("home/.thrum"));
    assert_eq!(
        home(&[("THRUM_HOME", "/elsewhere")]).unwrap(),
        PathBuf::from("/elsewhere")
    );
    assert_eq!(
        home(&[("THRUM_HOME", "beside/me")]).unwrap_err(),
        "THRUM_HOME is beside/me, which is not a full path"
    );
}

/// A release in a folder, with one compiled engine to fetch out of the same folder. Its macro library
/// is a download of its own.
#[cfg(unix)]
struct Released {
    folder: Folder,
    archive: Vec<u8>,
}

#[cfg(unix)]
impl Released {
    fn new(name: &str) -> Self {
        let folder = Folder::new(name);
        folder.write("engine/0a/set.txt", "engine 0.2.0\n");
        folder.write("engine/0a/made", "");
        folder.write("engine/0a/deps/libthrum_engine-1.rlib", "");
        folder.write("macros/0a/deps/libmarks-1.dylib", "");
        let packed = |name: &str| {
            let mut tar = std::process::Command::new("tar");
            let tar = tar
                .args(["-cf", "-", "0a"])
                .current_dir(folder.0.join(name));
            zstd::encode_all(&fs::Run::run_and_read(tar).unwrap().stdout[..], 1).unwrap()
        };
        fs::write(folder.0.join("macros.tar.zst"), packed("macros")).unwrap();
        let archive = packed("engine");
        let released = Self { folder, archive };
        released.offers(&released.archive);
        released
    }

    /// Say that these bytes are what the release has.
    fn offers(&self, bytes: &[u8]) {
        self.sends(bytes);
        let from = self.folder.0.display();
        let mut says = format!(
            "engine 0.2.0\nrust 1.0.0\ncompiler rustc 1.0.0 (a)\ncompiler release: 1.0.0\ndownloads {from}\n"
        );
        for (name, file) in [
            ("computer-dev-macros", "macros.tar.zst"),
            ("computer-dev", "engine.tar.zst"),
        ] {
            use {
                sha2::{Digest as _, Sha256},
                std::fmt::Write as _,
            };
            let sum = Sha256::digest(fs::read(self.folder.0.join(file)).unwrap());
            writeln!(says, "part {name} 1 {sum:x} {file}").unwrap();
        }
        self.folder.write("crate/release.txt", &says);
    }

    fn sends(&self, bytes: &[u8]) {
        fs::write(self.folder.0.join("engine.tar.zst"), bytes).unwrap();
    }

    fn arrive(&self, compiler: &str) -> Result<Set, String> {
        self.arrive_or(false, compiler)
    }

    /// `here` is what `THRUM_BUILD=source` asks for.
    fn arrive_or(&self, here: bool, compiler: &str) -> Result<Set, String> {
        let fit = Fit {
            target: "computer".to_owned(),
            stage: Stage::Making,
            abort: false,
            compiler: "rustc".into(),
            identity: format!("rustc 1.0.0 ({compiler})\nrelease: 1.0.0\n"),
            cargo: "cargo".into(),
            wrapper: None,
            home: self.folder.0.join("home"),
            shows: false,
            here,
        };
        let checkout = Checkout::around(&self.folder.0.join("crate"), &fit.home)?;
        parts::arrive(&checkout, &fit).map_err(|why| why.to_string())?;
        checkout.set(&fit)
    }
}

#[test]
#[cfg(unix)]
fn a_released_engine_arrives_whole_or_not_at_all() {
    let release = Released::new("arrives");
    let nothing_is_here = || {
        let version = release.folder.0.join("home/0.2.0");
        assert!(!version.join("parts").exists());
        let mut coming = fs::read_dir(version.join("incoming")).unwrap().flatten();
        assert!(coming.all(|entry| !entry.path().is_dir()));
    };
    let mut damaged = release.archive.clone();
    damaged[0] ^= 1;
    release.sends(&damaged);
    let why = release.arrive("a").unwrap_err();
    assert!(why.contains("not what 0.2.0 was released with"), "{why}");
    nothing_is_here();
    // As if the disk had filled up in the middle.
    release.offers(&release.archive[..release.archive.len() / 2]);
    let why = release.arrive("a").unwrap_err();
    assert!(why.contains("could not unpack the engine"), "{why}");
    nothing_is_here();

    release.offers(&release.archive);
    let set = release.arrive("a").unwrap();
    assert_eq!(set.mark, "0a");
    let mut deps: Vec<_> = fs::read_dir(set.folder.join("deps")).unwrap().collect();
    deps.sort_by_key(|file| file.as_ref().unwrap().file_name());
    let deps: Vec<_> = deps
        .iter()
        .map(|file| file.as_ref().unwrap().file_name())
        .collect();
    assert_eq!(deps, ["libmarks-1.dylib", "libthrum_engine-1.rlib"]);
    let macros = release.folder.0.join("home/0.2.0/macros");
    assert_eq!(fs::read_dir(macros).unwrap().count(), 0);
    // The next build needs no download.
    fs::remove_file(release.folder.0.join("engine.tar.zst")).unwrap();
    assert_eq!(release.arrive("a").unwrap(), set);
    // Nor is it compiled for somebody who needs another one compiled.
    assert_eq!(release.arrive_or(true, "a").unwrap(), set);
    // The same number from another maker is another compiler.
    let why = release.arrive("b").unwrap_err();
    assert!(why.contains("0.2.0 needs Rust 1.0.0"), "{why}");
    assert!(why.contains("THRUM_BUILD=source"), "{why}");
}

#[test]
fn a_computer_the_release_was_not_compiled_for_fetches_nothing() {
    let sets =
        ["dev", "ship"].map(|kind| format!("{}-apple-darwin-{kind}", std::env::consts::ARCH));
    let release = |names: &[String]| {
        let lines: Vec<_> = names
            .iter()
            .map(|name| format!("part {name} 1 0 file"))
            .collect();
        Release {
            folder: PathBuf::new(),
            says: lines.join("\n"),
        }
    };
    let whole = parts::of_this_computer(&release(&sets));
    assert_eq!(whole, cfg!(target_os = "macos").then(|| sets.clone()));
    assert_eq!(parts::of_this_computer(&release(&sets[..1])), None);
    let elsewhere = sets.map(|name| name.replace("apple-darwin", "elsewhere"));
    assert_eq!(parts::of_this_computer(&release(&elsewhere)), None);
}

#[test]
#[cfg(target_os = "macos")]
fn only_the_last_builds_object_files_stay() {
    let root = Folder::new("objects");
    let out = "debug/build/game/0123/out";
    let object = |name: &str, made: u64| {
        root.write(&format!("{out}/{name}"), name);
        let file = fs::open(root.0.join(out).join(name)).unwrap();
        let made = SystemTime::UNIX_EPOCH + Duration::from_secs(made);
        file.set_modified(made).unwrap();
    };
    object("game-0123.one.first.rcgu.o", 1);
    object("game-0123.two.first.rcgu.o", 1);
    object("game-0123.one.second.rcgu.o", 2);
    // The second part did not change.
    let part = |build| root.0.join(format!("{out}/game-0123.two.{build}.rcgu.o"));
    fs::hard_link(part("first"), part("second")).unwrap();
    // From a build that was not incremental, and of another crate.
    object("game-0123.game.4567-cgu.0.rcgu.o", 0);
    object("other-89ab.one.first.rcgu.o", 0);
    object("game-0123", 0);

    remove_old_objects(&root.0.join("debug"));
    let left = fs::read_dir(root.0.join(out)).unwrap();
    let mut left: Vec<_> = left
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            "game-0123",
            "game-0123.one.second.rcgu.o",
            "game-0123.two.second.rcgu.o",
            "other-89ab.one.first.rcgu.o",
        ]
    );
}
