//! The program that a person installs, against a release that lies in a folder. The tool it brings is
//! a shell, which says how it was started.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    thread,
};

struct Release(PathBuf);

impl Drop for Release {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0);
    }
}

const TOOL: &str = "tool.tar.xz";
/// What the shell is told to say.
const SAYS: &str = "echo \"$THRUM_LAUNCHER: $*\"";

impl Release {
    /// Version 0.2.0, whose tool is in the folder `downloads`, and a game that is locked to it.
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("thrum-arrival-{name}-{}", std::process::id()));
        let _old = fs::remove_dir_all(&root);
        for folder in ["home/0.2.0", "downloads", "game", "packed"] {
            fs::create_dir_all(root.join(folder)).expect("make a folder");
        }
        let release = Self(root);
        let start = Path::new(env!("CARGO_MANIFEST_DIR")).join("../thrum-start/src/main.rs");
        let mut rustc = Command::new("rustc");
        rustc.args(["--edition", "2024", "-Copt-level=0", "-Cstrip=none"]);
        rustc.args(["-Dwarnings", "-o"]);
        run(rustc.arg(release.0.join("thrum")).arg(start));
        // A link, because macOS scans a program that is new to it before it starts.
        let mut link = Command::new("ln");
        run(link
            .args(["-s", "/bin/sh"])
            .arg(release.0.join("packed/thrum")));
        let archive = release.0.join("downloads").join(TOOL);
        let mut tar = Command::new("tar");
        tar.arg("-cJf").arg(&archive).arg("-C");
        run(tar.arg(release.0.join("packed")).arg("thrum"));
        release.write(
            "home/0.2.0/crate.txt",
            "source registry\nchecksum 0\npackage /nowhere\n",
        );
        release.sign();
        release.write(
            "game/Cargo.toml",
            "[package]\nname = \"game\"\n\n[dependencies]\nthrum = \"0.2\"\n",
        );
        release.write(
            "game/Cargo.lock",
            "[[package]]\nname = \"thrum\"\nversion = \"0.2.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n",
        );
        release
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).expect("write a file");
    }

    /// Have the release name its download as it is now.
    fn sign(&self) {
        let archive = self.0.join("downloads").join(TOOL);
        let mut sum = Command::new("shasum");
        let sum =
            String::from_utf8(run(sum.args(["-a", "256"]).arg(&archive)).stdout).expect("a sum");
        let sum = sum.split(' ').next().expect("a sum");
        let computer = if cfg!(target_os = "macos") {
            "apple-darwin"
        } else {
            std::env::consts::OS
        };
        let computer = format!("{}-{computer}", std::env::consts::ARCH);
        self.write(
            "home/0.2.0/release.txt",
            &format!("engine 0.2.0\npart tool-{computer} 200 {sum} {TOOL}\n"),
        );
    }

    fn thrum(&self) -> Command {
        let mut thrum = Command::new(self.0.join("thrum"));
        thrum
            .args(["-c", SAYS, "thrum", "check", "--strict"])
            .current_dir(self.0.join("game"))
            .env("THRUM_HOME", self.0.join("home"))
            .env("THRUM_DOWNLOADS", self.0.join("downloads"));
        thrum
    }

    /// A refusal, after which nothing of the tool is there.
    fn refused(&self) -> String {
        let said = self.thrum().output().expect("start thrum");
        assert!(!said.status.success());
        assert!(!self.0.join("home/0.2.0/tool").exists());
        let incoming = fs::read_dir(self.0.join("home/0.2.0/incoming")).expect("the folder");
        let left: Vec<_> = incoming.flatten().map(|entry| entry.file_name()).collect();
        assert!(
            left.iter()
                .all(|name| name.to_string_lossy().ends_with(".lock")),
            "{left:?}"
        );
        String::from_utf8(said.stderr).expect("text")
    }
}

fn run(command: &mut Command) -> Output {
    let done = command.output().expect("start a program");
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{command:?}: {said}");
    done
}

#[test]
fn a_game_brings_the_tool_of_its_version_once() {
    if cfg!(windows) {
        return;
    }
    let release = Release::new("once");
    // Two commands at once, as an editor and a person give them.
    let said = thread::scope(|scope| {
        let starts = [(); 2].map(|()| scope.spawn(|| run(&mut release.thrum())));
        starts.map(|start| start.join().expect("it ends"))
    });
    let own = fs::canonicalize(release.0.join("thrum")).expect("the program");
    for said in said {
        let out = String::from_utf8(said.stdout).expect("text");
        let (launcher, words) = out.trim().split_once(": ").expect("what the tool says");
        assert_eq!(fs::canonicalize(launcher).expect("the program"), own);
        assert_eq!(words, "check --strict");
    }
    // It is here now, and the download is not asked for again.
    fs::remove_dir_all(release.0.join("downloads")).expect("take the downloads away");
    let again = run(&mut release.thrum());
    assert_eq!(again.stderr, b"");
}

#[test]
fn a_download_that_is_damaged_or_missing_leaves_nothing() {
    if cfg!(windows) {
        return;
    }
    let release = Release::new("damaged");
    let archive = release.0.join("downloads").join(TOOL);
    let whole = fs::read(&archive).expect("the archive");
    let mut damaged = whole.clone();
    damaged[whole.len() / 2] ^= 1;
    fs::write(&archive, damaged).expect("damage it");
    let said = release.refused();
    assert!(
        said.contains("the download is not what 0.2.0 was released with"),
        "{said}"
    );
    // A release that names what cannot be unpacked is no better.
    fs::write(&archive, &whole[..whole.len() / 2]).expect("cut it");
    release.sign();
    let said = release.refused();
    assert!(said.contains("could not unpack the download"), "{said}");
    fs::remove_file(&archive).expect("take it away");
    let said = release.refused();
    assert!(said.contains("could not download file://"), "{said}");
    fs::write(&archive, &whole).expect("mend it");
    release.sign();
    run(&mut release.thrum());
}

#[test]
fn an_engine_from_git_or_a_checkout_has_a_tool_of_its_own() {
    if cfg!(windows) {
        return;
    }
    let release = Release::new("git");
    let lock = |source: &str| {
        let text = format!("[[package]]\nname = \"thrum\"\nversion = \"0.2.0\"\n{source}");
        release.write("game/Cargo.lock", &text);
        String::from_utf8(release.thrum().output().expect("start thrum").stderr).expect("text")
    };
    let said = lock("source = \"git+https://example.org/thrum?branch=main#0abc\"\n");
    let install =
        "cargo install --locked --force --git https://example.org/thrum --rev 0abc thrum-cli";
    assert!(said.contains(install), "{said}");
    let said = lock("");
    assert!(said.contains("--path <checkout>/tools/thrum-cli"), "{said}");
}

#[test]
fn a_game_that_no_version_was_chosen_for_asks_cargo() {
    if cfg!(windows) {
        return;
    }
    let release = Release::new("asks");
    // The crate as Cargo unpacks it, beside a game that has no lock file yet.
    for folder in ["crate/src", "game/src"] {
        fs::create_dir_all(release.0.join(folder)).expect("make a folder");
    }
    release.write("crate/src/lib.rs", "");
    release.write("game/src/lib.rs", "");
    release.write(
        "crate/Cargo.toml",
        "[package]\nname = \"thrum\"\nversion = \"0.2.0\"\n",
    );
    let known = release.0.join("home/0.2.0");
    fs::rename(
        known.join("release.txt"),
        release.0.join("crate/release.txt"),
    )
    .expect("pack it");
    fs::remove_dir_all(known).expect("know nothing");
    fs::remove_file(release.0.join("game/Cargo.lock")).expect("choose nothing");
    release.write(
        "game/Cargo.toml",
        "[package]\nname = \"game\"\n\n[workspace]\n\n[dependencies]\nthrum = { path = \"../crate\" }\n",
    );
    let said = String::from_utf8(run(&mut release.thrum()).stdout).expect("text");
    assert!(said.contains("check --strict"), "{said}");
    let from = fs::read_to_string(release.0.join("home/0.2.0/crate.txt")).expect("where it is");
    let package = from
        .lines()
        .find_map(|line| line.strip_prefix("package "))
        .expect("a folder");
    assert!(Path::new(package).join("release.txt").is_file(), "{from}");
}
