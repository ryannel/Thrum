//! What a release brings already compiled: a set for each kind of build, fetched when it is first wanted.
//!
//! macOS scans every library and program that is new to it before it runs, one at a time for the whole
//! computer. A game's first build loads some fifteen macro libraries of the engine's, which is two
//! seconds of scans on a quiet Mac and half a minute beside other builds. So these are a small download of
//! their own that comes first, and the compiler loads each once while the rest is on its way.

use std::{
    ffi::{OsStr, OsString},
    fmt::Write as _,
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

use super::{
    release::{self, Release, say},
    set::{self, Checkout, Fit},
};
use crate::{Result, refusal::Refusal};

/// The sets of a release that a game on this computer uses: while it is being made, and for its
/// players. There are none for a computer the release was not compiled for.
pub(crate) fn of_this_computer(release: &Release) -> Option<[String; 2]> {
    let computer = format!("{}-apple-darwin", std::env::consts::ARCH);
    let sets = ["dev", "ship"].map(|kind| format!("{computer}-{kind}"));
    let come = sets.iter().all(|name| release.part(name).is_some());
    (cfg!(target_os = "macos") && come).then_some(sets)
}

/// Have the set for a build here, where a release brings one for it. An engine that is compiled on this
/// computer needs nothing brought.
pub(super) fn arrive(checkout: &Checkout, fit: &Fit) -> Result<()> {
    let Some(release) = checkout.release.as_ref().filter(|_| !fit.here) else {
        return Ok(());
    };
    if checkout.latest(fit).is_some() {
        return Ok(());
    }
    if !set::fits(release, fit) {
        return Err(another_rust(release).into());
    }
    let name = fit.name();
    if release.part(&name).is_some() {
        fetch(release, &name, || Some(fit.compiler.clone()))?;
    }
    Ok(())
}

/// Whether there is a rustup to bring the Rust that a release needs.
pub(crate) fn rustup() -> bool {
    let mut rustup = Command::new("rustup");
    rustup
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    rustup.status().is_ok_and(|ended| ended.success())
}

/// Why this computer's Rust does not do, when the tool has asked rustup for the right one.
fn another_rust(release: &Release) -> Refusal {
    let (version, needs) = (release.version(), release.line("rust"));
    let why = if rustup() {
        format!(
            "{version} needs Rust {needs}, and this game's rust-toolchain.toml or RUSTC names another. Name {needs} there"
        )
    } else {
        format!(
            "{version} needs Rust {needs} and there is no rustup. Install it from https://rustup.rs"
        )
    };
    Refusal::new(
        "missing-tool",
        format!(
            "{why}, or put THRUM_BUILD=source in front of the same command once, which compiles the engine for the Rust you have"
        ),
    )
}

/// Fetch a set. It is as if it had been compiled here. `compiler` answers which compiler is going to use
/// it, and may have to fetch that first.
pub(crate) fn fetch(
    release: &Release,
    name: &str,
    compiler: impl FnOnce() -> Option<OsString> + Send,
) -> release::Result<()> {
    let place = release.folder.join("parts").join(name);
    if place.is_dir() {
        return Ok(());
    }
    let macros = format!("{name}-macros");
    let both = [release.part(&macros), release.part(name)];
    let bytes: u64 = both.iter().flatten().map(|part| part.bytes).sum();
    let (version, size) = (release.version(), bytes.div_ceil(1_000_000));
    say(format_args!(
        "thrum: fetching the engine {version}, compiled for {name}, {size} MB"
    ));
    let first = release.folder.join("macros").join(name);
    thread::scope(|scope| {
        let compiler = scope.spawn(compiler);
        if release.part(&macros).is_some() {
            release.fetch(&macros, &first, unpack)?;
            let first = &first;
            scope.spawn(move || {
                if let Ok(Some(compiler)) = compiler.join() {
                    load(&compiler, first);
                }
            });
        }
        release.fetch(name, &place, |archive, folder| {
            unpack(archive, folder)?;
            // They stay the files that macOS has seen.
            let linked = libraries(&first)
                .into_iter()
                .try_for_each(|(library, place)| set::link(&library, &folder.join(place)));
            linked.map_err(|why| format!("could not put the engine's macros in place: {why}"))
        })
    })?;
    let _deleted = fs::remove_dir_all(first);
    Ok(())
}

/// The libraries of the sets in a folder, each with its place there.
fn libraries(folder: &Path) -> Vec<(PathBuf, PathBuf)> {
    let inside = |folder: &Path| fs::read_dir(folder).into_iter().flatten().flatten();
    let mut libraries = Vec::new();
    for set in inside(folder) {
        let deps = Path::new(&set.file_name()).join("deps");
        let files = inside(&folder.join(&deps));
        libraries.extend(files.map(|file| (file.path(), deps.join(file.file_name()))));
    }
    libraries
}

/// Have the compiler load the macro libraries of a set. What it says is of no use here, because the
/// game's own build loads them again.
fn load(compiler: &OsStr, folder: &Path) {
    let mut names = String::new();
    let mut rustc = Command::new(compiler);
    rustc.args(["--crate-type", "lib", "--emit", "dep-info=-"]);
    for (library, _) in libraries(folder) {
        let name = library.file_name().and_then(OsStr::to_str);
        let name = name.and_then(|name| name.strip_prefix("lib")?.rsplit_once('-'));
        if let Some((name, _)) = name {
            let _written = writeln!(names, "extern crate {name};");
            rustc
                .arg("--extern")
                .arg(format!("{name}={}", library.display()));
        }
    }
    let loading = rustc
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut loading) = loading {
        // It reads to the end, which comes when this is dropped.
        if let Some(mut to) = loading.stdin.take() {
            let _asked = to.write_all(names.as_bytes());
        }
        let _loaded = loading.wait();
    }
}

/// Unpack `zstd`, which the system's own `tar` cannot read.
fn unpack(archive: &Path, folder: &Path) -> release::Result<()> {
    let failed = |why: io::Error| format!("could not unpack the engine: {why}");
    let mut tar = Command::new("tar")
        .args(["-xf", "-", "-C"])
        .arg(folder)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    let read = File::open(archive).and_then(zstd::Decoder::new);
    let unpacked = read.and_then(|mut read| {
        let mut into = tar.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        io::copy(&mut read, &mut into)?;
        into.flush()
    });
    let done = tar.wait_with_output().map_err(failed)?;
    // It knows better why it stopped reading, a full disk above all.
    if !done.status.success() {
        let said = String::from_utf8_lossy(&done.stderr);
        // It goes on with the next file, and says the same of each.
        let why = said.lines().next().unwrap_or("tar stopped");
        return Err(format!("could not unpack the engine: {why}"));
    }
    unpacked.map(drop).map_err(failed)
}
