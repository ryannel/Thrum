//! Games beside an engine of a few lines, with the real `thrum` crate between them. Cargo and the
//! compiler are the real ones.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::SystemTime,
};

/// The engine's source, in the test's folder.
const LIBRARY: &str = "engine/crates/thrum/src/lib.rs";
/// That of its macros.
const MARKS: &str = "engine/crates/marks/src/lib.rs";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

impl Scratch {
    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().expect("a folder")).expect("make a folder");
        fs::write(path, text).expect("write a file");
    }

    fn command(&self, folder: &str, arguments: &[&str]) -> Command {
        let mut cargo = self.start("cargo", folder, arguments);
        cargo.arg("--offline");
        cargo
    }

    fn start(&self, program: &str, folder: &str, arguments: &[&str]) -> Command {
        let folder = self.0.join(folder);
        let mut command = Command::new(program);
        command
            .args(arguments)
            .current_dir(&folder)
            // As a shell does, and the programs of rustup that are scripts.
            .env("PWD", folder)
            .env("THRUM_HOME", self.0.join("home"))
            .env("CARGO_TARGET_DIR", self.0.join("target"))
            // Every other Cargo on this computer takes turns with the person's own.
            .env("CARGO_HOME", self.0.join("cargo"))
            .env("RUSTC_WRAPPER", "")
            // Nobody debugs these, and nothing is compiled a second time where it was.
            .env("CARGO_INCREMENTAL", "0")
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .env("CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_DEBUG", "0")
            .env_remove("CARGO_MAKEFLAGS");
        command
    }

    fn cargo(&self, folder: &str, arguments: &[&str]) -> String {
        let (done, said) = run(&mut self.command(folder, arguments));
        assert!(done, "{folder}: {said}");
        said
    }

    /// The compiled engines, each with all it holds and when it was made.
    fn engines(&self) -> BTreeMap<PathBuf, Vec<(PathBuf, Vec<u8>, SystemTime)>> {
        fn files(folder: &Path) -> Vec<PathBuf> {
            let entries = fs::read_dir(folder).into_iter().flatten().flatten();
            let paths = entries.map(|entry| entry.path());
            let mut files: Vec<_> = paths
                .flat_map(|path| {
                    if path.is_dir() {
                        files(&path)
                    } else {
                        vec![path]
                    }
                })
                .collect();
            files.sort();
            files
        }
        let made = files(&self.0.join("home"));
        let made = made.iter().filter(|file| file.ends_with("made"));
        let folders = made.filter_map(|file| file.parent());
        let contents = folders.map(|folder| {
            let read = files(folder).into_iter().map(|file| {
                let date = fs::metadata(&file).and_then(|file| file.modified());
                let bytes = fs::read(&file).expect("a file of the engine");
                (file, bytes, date.expect("its date"))
            });
            (folder.to_owned(), read.collect())
        });
        contents.collect()
    }
}

fn checkout() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().expect("this repository")
}

impl Scratch {
    /// A folder with an engine of a few lines, which nothing has compiled yet.
    fn with_an_engine(test: &str) -> Self {
        let root = std::env::temp_dir().join(format!("thrum-{test}-{}", std::process::id()));
        fs::create_dir_all(&root).expect("make the test's folder");
        let root = Self(root.canonicalize().expect("the test's folder"));
        // Something small that both the engine and a game use.
        root.write(
            "engine/knots/Cargo.toml",
            "[package]\nname = \"knots\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        root.write(
            "engine/knots/src/lib.rs",
            "pub fn count(number: u8) -> String {\n    number.to_string()\n}\n",
        );
        root.write(
            "engine/Cargo.toml",
            "[workspace]\nmembers = [\"crates/thrum\", \"crates/marks\"]\nresolver = \"3\"\n[profile.game-dev]\ninherits = \"dev\"\n[profile.game-ship]\ninherits = \"release\"\nstrip = \"none\"\n",
        );
        root.write(
            "engine/crates/thrum/Cargo.toml",
            "[package]\nname = \"thrum-engine\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[lib]\nname = \"thrum_engine\"\n[features]\nmultiplayer = []\nplay = []\nui = []\nsound = []\noutdoors = []\npinned-metal = []\ndev = []\n[dependencies]\nmarks = { path = \"../marks\" }\nknots = { path = \"../../knots\" }\n",
        );
        let library = "pub use marks::Mark;\npub trait Marked {\n    const NAME: &str;\n}\npub fn tide(metres: u8) -> String {\n    format!(\"high water at {}\", knots::count(metres))\n}\n// As in the engine's calls to a Mac, a panic may cross this one.\npub fn sound(horn: extern \"C-unwind\" fn()) {\n    horn();\n}\n";
        root.write(LIBRARY, library);
        root.write(
            "engine/crates/marks/Cargo.toml",
            "[package]\nname = \"marks\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[lib]\nproc-macro = true\n",
        );
        root.write(
            MARKS,
            "use proc_macro::TokenStream;\n#[proc_macro_derive(Mark)]\npub fn mark(item: TokenStream) -> TokenStream {\n    let name = item.into_iter().nth(1).unwrap();\n    format!(\"impl ::thrum::Marked for {name} {{ const NAME: &str = \\\"Small {name}\\\"; }}\").parse().unwrap()\n}\n",
        );
        for file in [
            "Cargo.toml",
            "README.md",
            "build.rs",
            "engine.rs",
            "objects.rs",
            "release.rs",
            "src/lib.rs",
        ] {
            let ours = checkout().join("crates/sdk");
            let text = fs::read_to_string(ours.join(file)).expect("a file of the thrum crate");
            root.write(&format!("engine/crates/sdk/{file}"), &text);
        }
        root.cargo("engine", &["generate-lockfile"]);
        root
    }

    /// A game beside it, with more for its manifest.
    fn game(&self, name: &str, metres: u8, profile: &str) {
        self.write(
            &format!("{name}/Cargo.toml"),
            &format!(
                "[package]\nname = {name:?}\nversion = \"0.1.0\"\nedition = \"2024\"\n[workspace]\n[dependencies]\nthrum = {{ path = \"../engine/crates/sdk\" }}\nknots = {{ path = \"../engine/knots\" }}\n{profile}"
            ),
        );
        self.write(
            &format!("{name}/src/main.rs"),
            &format!(
                "#[derive(thrum::Mark)]\nstruct Buoy;\nfn main() {{\n    println!(\"{{}} {{}} {{}}\", <Buoy as thrum::Marked>::NAME, thrum::tide({metres}), knots::count({metres}));\n}}\n"
            ),
        );
    }
}

/// Whether a command worked, and all it said.
fn run(command: &mut Command) -> (bool, String) {
    let output = command.output().expect("run Cargo");
    let [out, err] = [&output.stdout, &output.stderr].map(|said| String::from_utf8_lossy(said));
    (output.status.success(), format!("{out}{err}"))
}

#[test]
fn two_games_use_one_compiled_engine_and_both_see_an_edit_in_it() {
    if cfg!(windows) {
        return;
    }
    let root = Scratch::with_an_engine("one-engine");
    let game = |name, metres| root.game(name, metres, "[profile.release]\nstrip = \"none\"\n");
    // Built for a named target, as for a page or an iPhone, and with the settings the engine has, a
    // game's own copy of what the engine uses collides with the engine's but for the mark that the
    // engine's build puts on each.
    let mut compiler = Command::new("rustc");
    let host = compiler.args(["--print", "host-tuple"]).output();
    let host = host.expect("ask the compiler").stdout;
    let host = String::from_utf8(host).expect("the name of this computer");
    let target = host.trim();
    let build = ["build", "--release", "--target", target];
    // A program is read and not started: macOS scans each new one first, which can take a second.
    let says = |name: &str, words: [&str; 2]| {
        root.cargo(name, &build);
        let program = root.0.join(format!("target/{target}/release/{name}"));
        let program = fs::read(program).expect("the program Cargo made");
        for words in words.map(str::as_bytes) {
            assert!(program.windows(words.len()).any(|bytes| bytes == words));
        }
    };
    game("one", 3);
    says("one", ["Small Buoy", "high water at "]);
    let first = root.engines();
    assert_eq!(first.len(), 1);
    game("two", 4);
    says("two", ["Small Buoy", "high water at "]);
    assert!(root.engines() == first, "a second game compiled the engine");

    let library = fs::read_to_string(root.0.join(LIBRARY)).expect("the engine");
    root.write(LIBRARY, &library.replace("high water", "spring tide"));
    let marks = fs::read_to_string(root.0.join(MARKS)).expect("the macros");
    root.write(MARKS, &marks.replace("Small", "Large"));
    says("two", ["Large Buoy", "spring tide at "]);
    let both = root.engines();
    assert_eq!(both.len(), 2);
    // A program that is being linked with the first one meanwhile is not disturbed.
    for (folder, files) in first {
        assert!(both[&folder] == files, "{} changed", folder.display());
    }
    says("one", ["Large Buoy", "spring tide at "]);
    assert!(root.engines() == both, "the edit was compiled twice");
    // With nothing saved, Cargo does nothing.
    let said = root.cargo("one", &build);
    assert!(!said.contains("Compiling"), "{said}");
}

#[test]
fn a_game_that_ends_on_a_panic_links_with_plain_cargo() {
    if cfg!(windows) {
        return;
    }
    let root = Scratch::with_an_engine("panic");
    root.game("ends", 3, "[profile.dev]\npanic = \"abort\"\n");
    root.write(
        "ends/tests/tide.rs",
        "#[test]\nfn it_is_high() {\n    assert!(thrum::tide(3).starts_with(\"high\"));\n}\n",
    );
    // Started in another folder, Cargo shows the build script only where the game's files go.
    let from_elsewhere = |arguments: &[&str]| {
        let mut cargo = root.command("", arguments);
        cargo.args(["--manifest-path", "ends/Cargo.toml"]);
        cargo
    };
    // One build makes a program that a panic ends and tests that unwind.
    let (done, said) = run(from_elsewhere(&["test", "--no-run"]).env_remove("CARGO_TARGET_DIR"));
    assert!(done, "{said}");
    assert_eq!(root.engines().len(), 2);

    // With those elsewhere too the build stops, and names what does work.
    let (done, said) = run(&mut from_elsewhere(&["build"]));
    let sentence =
        "Start Cargo in the game's folder, or put CARGO_PROFILE_DEV_PANIC=abort in front";
    assert!(!done && said.contains(sentence), "{said}");
    assert!(!said.contains("requires panic strategy"), "{said}");
    root.cargo("ends", &["build"]);
}

#[test]
fn a_released_engine_is_compiled_here_only_when_somebody_asks() {
    if cfg!(windows) {
        return;
    }
    let root = Scratch::with_an_engine("released");
    // As a release packs it, for a compiler nobody has.
    for package in [
        "engine",
        "engine/crates/thrum",
        "engine/crates/marks",
        "engine/knots",
    ] {
        let manifest = root.0.join(package).join("Cargo.toml");
        fs::rename(&manifest, manifest.with_extension("toml.in")).expect("name it as packed");
    }
    let sdk = root.0.join("engine/crates/sdk");
    fs::rename(sdk, root.0.join("crate")).expect("take the crate out");
    fs::rename(root.0.join("engine"), root.0.join("crate/source")).expect("put the engine in it");
    root.write(
        "crate/release.txt",
        "engine 0.1.0\nrust 1.0.0\ncompiler rustc 1.0.0\npart aarch64-apple-darwin-dev 1 0 a\n",
    );
    root.write(
        "calm/Cargo.toml",
        "[package]\nname = \"calm\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[workspace]\n[dependencies]\nthrum = { path = \"../crate\" }\n",
    );
    root.write(
        "calm/src/main.rs",
        "#[derive(thrum::Mark)]\nstruct Buoy;\nfn main() {\n    println!(\"{} {}\", <Buoy as thrum::Marked>::NAME, thrum::tide(1));\n}\n",
    );
    let (done, said) = run(&mut root.command("calm", &["check"]));
    assert!(
        !done && said.contains("comes compiled for Rust 1.0.0"),
        "{said}"
    );
    assert!(said.contains("THRUM_BUILD=source in front"), "{said}");
    assert!(!root.0.join("home").exists());

    let (done, said) = run(root
        .command("calm", &["check"])
        .env("THRUM_BUILD", "source"));
    assert!(done, "{said}");
    // The source is there to be read, and the next command needs to be told nothing.
    assert!(
        root.0
            .join("home/0.1.0/source/crates/thrum/Cargo.toml")
            .is_file()
    );
    let first = root.engines();
    assert_eq!(first.len(), 1);
    root.cargo("calm", &["check"]);
    assert!(root.engines() == first, "the engine was compiled again");
}

/// Not every crate of a game uses the engine, and an editor names the one it saved a file of.
#[test]
fn a_save_in_any_crate_of_a_game_is_checked() {
    if cfg!(windows) {
        return;
    }
    let root = Scratch::with_an_engine("editor");
    root.game("coast", 3, "tables = { path = \"tables\" }\n");
    root.write(
        "coast/tables/Cargo.toml",
        "[package]\nname = \"tables\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    root.write(
        "coast/tables/src/lib.rs",
        "pub fn springs() -> u8 {\n    \"seven\"\n}\n",
    );
    root.cargo("coast", &["generate-lockfile"]);
    for (folder, words) in [
        ("coast", &["editor", "tables"][..]),
        ("coast/tables", &["editor"]),
    ] {
        let mut editor = root.start(env!("CARGO_BIN_EXE_thrum"), folder, words);
        // It starts this again behind itself, which would outlive the test.
        editor.env("THRUM_LAUNCHER", "/usr/bin/true");
        let (_, said) = run(&mut editor);
        assert!(said.contains("expected `u8`, found `&str`"), "{said}");
    }
}
