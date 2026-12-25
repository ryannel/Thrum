//! `thrum`, as `cargo install thrum-cli` puts it on a computer.
//!
//! It starts the tool that belongs to the engine a game names, and fetches that tool first where it is
//! missing. It knows only where a lock file names the version, the lines of `release.txt` and how to
//! start a tool, so an old one starts any new engine. It compiles in a second.

mod fetch;
mod release;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
};

use fetch::CRATE;
use release::{RELEASE, Release, Result, say};

fn main() -> ExitCode {
    let started = tool().and_then(|tool| {
        let mut command = Command::new(&tool);
        command.args(env::args_os().skip(1));
        // What an editor should start at each save, whichever version the game then names.
        if let Ok(own) = env::current_exe() {
            command.env("THRUM_LAUNCHER", own);
        }
        run(command).map_err(|why| format!("could not start {}: {why}", tool.display()))
    });
    started.unwrap_or_else(|why| {
        say(format_args!("thrum: {why}"));
        ExitCode::FAILURE
    })
}

/// Become the tool, so that a signal to this program is one to it.
#[cfg(unix)]
fn run(mut command: Command) -> std::io::Result<ExitCode> {
    use std::os::unix::process::CommandExt as _;
    Err(command.exec())
}

#[cfg(not(unix))]
fn run(mut command: Command) -> std::io::Result<ExitCode> {
    let ended = command.status()?.code();
    Ok(ended
        .and_then(|code| u8::try_from(code).ok())
        .map_or(ExitCode::FAILURE, ExitCode::from))
}

/// The tool of the version that the game here names, or of the newest version.
fn tool() -> Result<PathBuf> {
    let home = release::home(|name| env::var_os(name))?;
    let directory = env::current_dir().map_err(|why| why.to_string())?;
    let release = match game(&directory) {
        Some(game) => match locked(&game)? {
            Some(version) => match Release::at(&home.join(version)) {
                Some(release) => release,
                None => ask(&game, &home, false)?,
            },
            None => ask(&game, &home, false)?,
        },
        None => newest(&home)?,
    };
    let place = release.folder.join("tool");
    if !place.is_dir() {
        fetch(&release, &place)?;
    }
    Ok(place.join(format!("thrum{}", env::consts::EXE_SUFFIX)))
}

fn fetch(release: &Release, place: &Path) -> Result<()> {
    let version = release.version();
    let computer = match env::consts::OS {
        "macos" => format!("{}-apple-darwin", env::consts::ARCH),
        system => format!("{}-{system}", env::consts::ARCH),
    };
    let name = format!("tool-{computer}");
    if let Some(part) = release.part(&name) {
        let size = part.bytes.div_ceil(1_000_000);
        say(format_args!(
            "thrum: fetching the tool of {version}, {size} MB"
        ));
        return release.fetch(&name, place, untar);
    }
    if env::var("THRUM_BUILD").as_deref() != Ok("source") {
        return Err(format!(
            "{version} does not come compiled for {computer}. Put THRUM_BUILD=source in front of the same command once, which compiles the tool from the source in the crate"
        ));
    }
    say(format_args!("thrum: compiling the tool of {version}, once"));
    let package = release.from("package").unwrap_or_default();
    let source = release.source(Path::new(&package))?;
    let built = release.folder.join("built/tool");
    let mut cargo = Command::new("cargo");
    cargo
        .args(["build", "--release", "--locked", "--package", "thrum-cli"])
        .arg("--target-dir")
        .arg(&built)
        .current_dir(source);
    let done = cargo.status();
    let done = done.map_err(|why| format!("could not start cargo: {why}"))?;
    if !done.success() {
        return Err(format!("the tool of {version} did not compile"));
    }
    let name = format!("thrum{}", env::consts::EXE_SUFFIX);
    release.bring("tool", place, |incoming| {
        let whole = incoming.join("whole");
        fs::create_dir(&whole)
            .and_then(|()| fs::copy(built.join("release").join(&name), whole.join(&name)))
            .map_err(|why| release.unwritten(&why))?;
        Ok(whole)
    })?;
    // It is large, and the tool is all that is wanted of it.
    let _deleted = fs::remove_dir_all(built);
    Ok(())
}

/// Unpack an archive that the system's `tar` can read.
fn untar(archive: &Path, folder: &Path) -> Result<()> {
    let mut tar = Command::new("tar");
    tar.arg("-xf").arg(archive).arg("-C").arg(folder);
    let done = tar.stdin(Stdio::null()).output();
    let done = done.map_err(|why| format!("could not start tar: {why}"))?;
    if done.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr);
    let why = said.lines().next().unwrap_or("tar stopped");
    Err(format!("could not unpack the download: {why}"))
}

/// The folder that says which engine the game around a directory uses: the one with its lock file, or
/// the game's own while it has none.
fn game(directory: &Path) -> Option<PathBuf> {
    let mut folders = directory.ancestors();
    let package = folders.find(|folder| folder.join("Cargo.toml").is_file())?;
    let locked = package.ancestors().find(|folder| entry(folder).is_some());
    let manifest = fs::read_to_string(package.join("Cargo.toml")).unwrap_or_default();
    let names_it = manifest.lines().any(|line| line.starts_with("thrum"));
    locked.or(names_it.then_some(package)).map(Path::to_owned)
}

/// What the lock file in a folder says of the engine: the lines of its entry.
fn entry(folder: &Path) -> Option<String> {
    let lock = fs::read_to_string(folder.join("Cargo.lock")).ok()?;
    let mut packages = lock.split("[[package]]");
    let engine = packages.find(|package| package.lines().any(|line| line == "name = \"thrum\""));
    engine.map(str::to_owned)
}

fn value<'a>(entry: &'a str, key: &str) -> Option<&'a str> {
    let mut lines = entry.lines();
    let value = lines.find_map(|line| line.strip_prefix(key)?.strip_prefix(" = \""))?;
    value.strip_suffix('"')
}

/// The version that a game's lock file names, which has to be a released one.
fn locked(game: &Path) -> Result<Option<String>> {
    let Some(entry) = entry(game) else {
        return Ok(None);
    };
    let source = value(&entry, "source").unwrap_or_default();
    if source.starts_with("registry+") || source.starts_with("sparse+") {
        return Ok(value(&entry, "version").map(str::to_owned));
    }
    Err(if let Some(git) = source.strip_prefix("git+") {
        let (from, revision) = git.split_once('#').unwrap_or((git, "REVISION"));
        let from = from.split('?').next().unwrap_or(from);
        format!(
            "this game takes the engine from a Git revision, which has a tool of its own. Install that with: cargo install --locked --force --git {from} --rev {revision} thrum-cli"
        )
    } else {
        "this game uses the engine in a checkout, which has a tool of its own. Install that with: cargo install --locked --force --path <checkout>/tools/thrum-cli".to_owned()
    })
}

/// Have Cargo find the engine that a package names, and keep what the crate says of it. Where there is
/// `another` to use instead, Cargo says nothing and does not try for ten seconds without a network.
fn ask(package: &Path, home: &Path, another: bool) -> Result<Release> {
    let mut cargo = Command::new("cargo");
    cargo
        .args(["metadata", "--format-version", "1"])
        .current_dir(package)
        .stdin(Stdio::null());
    if another {
        cargo.env("CARGO_NET_RETRY", "0");
    } else {
        // rustup may be bringing a missing Rust first, which takes a while.
        cargo.stderr(Stdio::inherit());
    }
    let said = cargo.output();
    let said = said.map_err(|why| format!("could not start cargo: {why}"))?;
    if !said.status.success() {
        return Err("Cargo did not say which engine to use".to_owned());
    }
    let said = String::from_utf8_lossy(&said.stdout);
    // The packages say their version next, and what uses this one says where it is from.
    let manifest = said
        .split_once("{\"name\":\"thrum\",\"version\":")
        .and_then(|(_, rest)| rest.split_once("\"manifest_path\":\""))
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(path, _)| PathBuf::from(path.replace("\\\\", "\\")));
    let crate_folder = manifest.as_deref().and_then(Path::parent);
    let crate_folder = crate_folder.ok_or("Cargo found no engine for this game")?;
    // The workspace of a package that had no lock file has one now.
    let entry = package.ancestors().find_map(entry);
    let entry = entry.unwrap_or_default();
    let release = Release::of(crate_folder, home);
    let release = release.ok_or_else(|| {
        let folder = crate_folder.display();
        format!("the engine in {folder} is no release")
    })?;
    let known = ["source", "checksum"].map(|key| {
        let value = value(&entry, key).unwrap_or_default();
        format!("{key} {value}\n")
    });
    let known = format!("{}package {}\n", known.concat(), crate_folder.display());
    // The release's own lines come last, because a folder that has them is known.
    fs::create_dir_all(&release.folder)
        .and_then(|()| fs::write(release.folder.join(CRATE), known))
        .and_then(|()| fs::write(release.folder.join(RELEASE), &release.says))
        .map_err(|why| release.unwritten(&why))?;
    Ok(release)
}

/// The newest version there is, for a new game. Without a network, or for a command that is about no
/// game, it is the newest on this computer.
fn newest(home: &Path) -> Result<Release> {
    let making = env::args().nth(1).is_some_and(|command| command == "new");
    let here = match on_this_computer(home) {
        Some(release) if !making => return Ok(release),
        here => here,
    };
    let folder = env::temp_dir().join(format!("thrum-newest-{}", std::process::id()));
    let manifest = "[package]\nname = \"newest\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[lib]\npath = \"lib.rs\"\n\n[workspace]\n\n[dependencies]\nthrum = \"*\"\n";
    let written = fs::create_dir_all(&folder)
        .and_then(|()| fs::write(folder.join("Cargo.toml"), manifest))
        .and_then(|()| fs::write(folder.join("lib.rs"), ""));
    let asked = written
        .map_err(|why| format!("could not write in {}: {why}", folder.display()))
        .and_then(|()| ask(&folder, home, here.is_some()));
    let _deleted = fs::remove_dir_all(folder);
    match (asked, here) {
        (Err(_), Some(release)) => Ok(release),
        (asked, _) => asked,
    }
}

/// The newest version whose tool is here.
fn on_this_computer(home: &Path) -> Option<Release> {
    let releases = fs::read_dir(home).ok()?.flatten();
    let releases = releases.filter_map(|folder| Release::at(&folder.path()));
    releases
        .filter(|release| release.folder.join("tool").is_dir())
        .max_by_key(|release| {
            let mut numbers = release
                .version()
                .split(['.', '-'])
                .map(|part| part.parse().ok());
            [(); 3].map(|()| numbers.next().flatten().unwrap_or(0_u32))
        })
}
