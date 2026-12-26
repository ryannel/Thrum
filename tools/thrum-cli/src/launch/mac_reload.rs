//! Two-part macOS development build for live code reload inside a persistent AppKit process.
//!
//! Part 1 is the engine as one shared library and a host program that opens the AppKit window and
//! device once. Both are linked from the [compiled engine](crate::engine), once for every game.
//! Part 2 is a small game dynamic library (`game-gen<N>.dylib`) linked against that shared
//! engine library on each save and loaded into the running host process.
//!
//! A save that changes only the game's own Rust [runs the compiler directly](crate::direct), and
//! anything else runs Cargo.
//!
//! One of the repository's own examples compiles the engine with itself, so it is a whole program and has no
//! part 2: [`whole`] builds it, and a save of its Rust opens it again.

use crate::fs::{self, Run as _};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

use crate::{
    Result, direct,
    engine::{self, Set, Stage},
    own::Turn,
    rules::{
        Cargo, compiler_findings, has_kind,
        probe::{messages, messages_or},
        text,
    },
    source,
};

use serde_json::Value;

use super::{PARTS, Session, changes::Edition};

pub(super) struct MacParts {
    /// The program to start.
    pub(super) host: PathBuf,
    /// The game library the host loads. None is a whole program, which holds its game.
    pub(super) game_dylib: Option<PathBuf>,
    pub(super) units: Vec<String>,
    /// How long the compiler and the linker took, when they ran directly rather than through
    /// Cargo.
    pub(super) direct: Option<[f64; 2]>,
}

/// What Cargo's last build left for the next game library to compile and link against.
#[derive(Clone)]
struct Engine {
    host: PathBuf,
    /// The game library's crate name.
    library: String,
    linker: Linker,
    /// The command Cargo gave the compiler for the game library.
    game: direct::Kept,
}

static ENGINE: direct::Memory<Engine> = direct::Memory::new();

#[derive(Clone)]
struct Linker {
    compiler: std::ffi::OsString,
    /// The folder of the engine's shared library and the host.
    live: PathBuf,
    sysroot_libdir: PathBuf,
    /// Where the engine's crates and the game's other ones are.
    links: BTreeSet<String>,
    /// The system linker, when the game links nothing but the engine.
    program: Option<PathBuf>,
}

/// Set once a library linked without the engine's own files could not be loaded.
static LINK_WITH_COMPILER: AtomicBool = AtomicBool::new(false);

/// Whether to build again because the host could not load a library linked without the compiler,
/// such as one that uses a system framework. From then on the compiler links.
pub(super) fn link_again(why: &dyn std::error::Error) -> bool {
    why.to_string()
        .contains("could not load rebuilt game library")
        && !LINK_WITH_COMPILER.swap(true, Ordering::Relaxed)
}

pub(super) fn supported(cargo: &Cargo<'_>) -> bool {
    let library = |target: &Value| has_kind(target, "lib") || has_kind(target, "rlib");
    let mut targets = cargo.game["targets"].as_array().into_iter().flatten();
    cfg!(target_os = "macos") && (targets.any(library) || is_whole(cargo))
}

/// Whether the engine compiles with the game, as with the repository's own examples.
pub(super) fn is_whole(cargo: &Cargo<'_>) -> bool {
    cargo.engine_source().is_ok_and(|engine| engine.is_none())
}

/// One of the repository's own examples as one program, under a name of its own for each save.
fn whole(cargo: &Cargo<'_>, session: &Session, edition: &Edition) -> Result<MacParts> {
    let (program, units) = super::game_binary(
        cargo,
        "",
        super::Mode::Mac,
        true,
        false,
        Some(edition),
        session,
    )?;
    Ok(MacParts {
        host: program,
        game_dylib: None,
        units,
        direct: None,
    })
}

/// Whether the engine's shared library holds everything the game library links.
fn only_the_engine(cargo: &Cargo<'_>) -> bool {
    let nodes = cargo.metadata["resolve"]["nodes"].as_array();
    let mut nodes = nodes.into_iter().flatten();
    let Some(game) = nodes.find(|node| node["id"] == cargo.game["id"]) else {
        return false;
    };
    let uses: Vec<_> = game["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    let engine = source::resolved_thrum(cargo.metadata, cargo.game);
    engine.is_ok_and(|engine| uses == [&engine["id"]])
}

pub(super) fn build_parts(
    cargo: &Cargo<'_>,
    session: &Session,
    generation: u64,
    edition: &Edition,
) -> Result<MacParts> {
    let Some(set) = cargo.engine_set(None, Stage::Making)? else {
        return whole(cargo, session, edition);
    };
    let inputs = direct::Inputs::read(
        cargo,
        cargo.directory,
        Some(&set),
        &[&edition.fixed, cargo.assets.inventory()],
    )?;
    let target_dir = Path::new(text(cargo.metadata, "target_directory")?).join(WORK);
    if let Some(engine) = ENGINE.recall(&target_dir, &inputs)
        && let Some(parts) = engine.save(cargo, session, generation, edition)?
    {
        return Ok(parts);
    }
    compile(cargo, session, generation, edition, (&set, inputs))
}

/// The game's folder for this build.
const WORK: &str = "thrum-mac-reload";

pub(super) fn prebuild(cargo: &Cargo<'_>, edition: &Edition) -> Result<()> {
    let mut build = library_build(cargo, edition)?;
    // Acknowledge the offer only on our own game build. The helper
    // still checks every first build inside the subsequent lease.
    build
        .command
        .env("THRUM_LEASE_BUILD_JOIN", std::process::id().to_string());
    messages(&mut build.command)?;
    Ok(())
}

struct LibraryBuild {
    command: Command,
    target_dir: PathBuf,
    lib_name: String,
    // Keep a separate rules package locked from invalidation through
    // Cargo's build, including when a prebuild returns before linking.
    package: Option<fs::File>,
    /// Until the game is linked from what this build made.
    turn: Turn,
}

fn library_build(cargo: &Cargo<'_>, edition: &Edition) -> Result<LibraryBuild> {
    let target_dir = Path::new(text(cargo.metadata, "target_directory")?).join(WORK);
    let turn = Turn::wait(&target_dir)?;

    let lib_target = cargo.game["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|target| has_kind(target, "lib") || has_kind(target, "rlib"))
        .ok_or("the game must declare a library target for Mac live code reload")?;
    let lib_name = text(lib_target, "name")?.replace('-', "_");
    let pkg_name = text(cargo.game, "name")?;

    let mut build = cargo.command("build");
    cargo.assets.apply(&mut build);
    build.args(["--locked", "-p", pkg_name, "--lib", "--message-format=json"]);
    cargo.use_engine(&mut build, None, Stage::Making)?;
    direct::capture(cargo, &mut build, &target_dir)?;
    let package =
        super::package::Output::Mac.configure(cargo, Some(&edition.inputs), &mut build)?;
    crate::rules::warm::dev_inputs(cargo, &mut build, Some(&edition.inputs.game));
    Ok(LibraryBuild {
        command: build,
        target_dir,
        lib_name,
        package,
        turn,
    })
}

fn compile(
    cargo: &Cargo<'_>,
    session: &Session,
    generation: u64,
    edition: &Edition,
    (set, inputs): (&Set, direct::Inputs),
) -> Result<MacParts> {
    let LibraryBuild {
        command: mut build,
        target_dir,
        lib_name,
        package: _package,
        turn: _turn,
    } = library_build(cargo, edition)?;
    // The toolchain query is independent of game compilation. Refresh it on
    // every save, outside the serial path to a loaded library.
    let (artifacts, linker) = std::thread::scope(|scope| -> Result<_> {
        let linker = scope.spawn(|| Linker::of(cargo, set).map_err(|why| why.to_string()));
        let artifacts = messages_or(&mut build, |messages, text| refusal(cargo, messages, text));
        let linker = linker
            .join()
            .map_err(|_| "the linker query did not finish")?;
        Ok((artifacts?, linker?))
    })?;
    crate::editor::learn(cargo, Some(set), &artifacts);
    let mut linker = linker;
    let units = crate::rules::warm::units(&artifacts);
    let mut game_rlib: Option<PathBuf> = None;
    let mut game_command = None;
    for artifact in &artifacts {
        if artifact["reason"] == "build-script-executed" {
            let linked = artifact["linked_paths"].as_array().into_iter().flatten();
            let linked = linked.filter_map(Value::as_str).map(str::to_owned);
            linker.links.extend(linked);
            continue;
        }
        if artifact["reason"] != "compiler-artifact" {
            continue;
        }
        for file in artifact["filenames"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let path = Path::new(file);
            if let Some(parent) = path.parent() {
                linker
                    .links
                    .insert(format!("dependency={}", parent.display()));
            }
            if game_rlib.is_none()
                && artifact["package_id"] == cargo.game["id"]
                && (has_kind(&artifact["target"], "lib") || has_kind(&artifact["target"], "rlib"))
                && path.extension().is_some_and(|ext| ext == "rlib")
            {
                game_rlib = Some(path.to_owned());
                game_command = direct::Kept::read(&target_dir, artifact);
            }
        }
    }
    let game_rlib = game_rlib.ok_or("Cargo did not emit an .rlib for the game library")?;
    let host = linker.host(&target_dir, &set.mark)?;
    let game_dylib = if let Some(game) = game_command {
        let engine = Engine {
            host: host.clone(),
            library: lib_name,
            linker,
            game,
        };
        let entry = session.0.join("entry.o");
        let ready =
            engine.linker.alone().is_some() && engine.entry(&game_rlib, &entry)?.wait()?.success();
        let library = engine.link(session, generation, &game_rlib, ready.then_some(&entry))?;
        ENGINE.keep(
            &target_dir,
            inputs,
            (!direct::needs_cargo(cargo)).then_some(engine),
        );
        library
    } else {
        linker.game(&session.0, generation, &lib_name, &game_rlib)?
    };
    Ok(MacParts {
        host,
        game_dylib: Some(game_dylib),
        units,
        direct: None,
    })
}

/// Name the code, file and line of each error in the game library, as the rules check does.
fn refusal(cargo: &Cargo<'_>, messages: &[Value], text: String) -> Box<dyn std::error::Error> {
    if cargo.structured_findings {
        // Cargo names a package's files from the workspace it belongs to.
        let workspace = Path::new(cargo.metadata["workspace_root"].as_str().unwrap_or("/"));
        let game = Path::new(cargo.game["manifest_path"].as_str().unwrap_or("/")).parent();
        let findings = compiler_findings(messages, |file| {
            let file = workspace.join(file);
            game.is_some_and(|game| file.starts_with(game))
                .then_some(file)
        });
        if !findings.is_empty() {
            return serde_json::json!({"success": false, "findings": findings, "rendered": text})
                .to_string()
                .into();
        }
    }
    text.into()
}

impl Engine {
    /// Compile and link a save of the game's own Rust. None means Cargo should try instead: the
    /// compiler failed at something other than the source.
    fn save(
        &self,
        cargo: &Cargo<'_>,
        session: &Session,
        generation: u64,
        edition: &Edition,
    ) -> Result<Option<MacParts>> {
        let output = session.0.join(format!("gen{generation}"));
        fs::create_dir_all(&output)?;
        let entry = output.join("entry.o");
        let mut compile = self
            .game
            .command(&output, &["-Cdebuginfo=0".as_ref(), PARTS.as_ref()]);
        cargo.assets.apply(&mut compile);
        crate::rules::warm::dev_inputs(cargo, &mut compile, Some(&edition.inputs.game));
        let started = Instant::now();
        let mut entry_compiler = None;
        let alone = self.linker.alone().is_some();
        let answer = direct::run(&mut compile, |file| {
            // The entry needs only the library's signatures, so it compiles beside the rest.
            if alone && file.extension().is_some_and(|ext| ext == "rmeta") {
                entry_compiler = Some(self.entry(file, &entry)?);
            }
            Ok(())
        });
        let entry_compiled = entry_compiler.map(Child::wait_with_output);
        let answer = answer?;
        if answer.refused() {
            return Err(refusal(cargo, &answer.messages, answer.rendered()));
        }
        let library = fs::read_dir(&output)?
            .filter_map(|file| Some(file.ok()?.path()))
            .find(|path| path.extension().is_some_and(|ext| ext == "rlib"));
        let Some(library) = library.filter(|_| answer.success) else {
            return Ok(None);
        };
        let compiled = started.elapsed();
        let ready = entry_compiled.is_some_and(|run| run.is_ok_and(|out| out.status.success()));
        let game_dylib = self.link(session, generation, &library, ready.then_some(&entry))?;
        let link = started.elapsed().saturating_sub(compiled);
        // The library in use is the linked one.
        let _removed = fs::remove_dir_all(output);
        Ok(Some(MacParts {
            host: self.host.clone(),
            game_dylib: Some(game_dylib),
            units: vec![self.library.clone()],
            direct: Some([compiled, link].map(|time| time.as_secs_f64() * 1000.0)),
        }))
    }

    /// Link a compiled game. Without an `entry` that fits it, linking the usual way says why.
    fn link(
        &self,
        session: &Session,
        generation: u64,
        library: &Path,
        entry: Option<&PathBuf>,
    ) -> Result<PathBuf> {
        let linked = session.0.join(format!("game-gen{generation}.dylib"));
        if let Some((linker, entry)) = self.linker.alone().zip(entry)
            && link_alone(linker, &session.0, &[entry, library], &linked)?
        {
            return Ok(linked);
        }
        self.linker
            .game(&session.0, generation, &self.library, library)
    }

    /// Compile the function the host calls, which hands it the game that `metadata` describes.
    fn entry(&self, metadata: &Path, output: &Path) -> std::io::Result<Child> {
        let source = output.with_extension("rs");
        fs::write(&source, entry_source(&self.library, "thrum_engine"))?;
        let mut rustc = Command::new(&self.linker.compiler);
        rustc
            .args(["--crate-name", "thrum_reload_entry", "--crate-type", "lib"])
            .args(["--edition=2024", "-Cdebuginfo=0", "-Ccodegen-units=1"])
            .arg(format!("--emit=obj={}", output.display()))
            .arg(format!("--extern={}={}", self.library, metadata.display()));
        for link in &self.linker.links {
            rustc.args(["-L", link]);
        }
        rustc
            .arg(source)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .start()
    }
}

/// The function the host calls. `engine` is the crate that reaches the engine, or its shared library.
fn entry_source(library: &str, engine: &str) -> String {
    format!(
        "extern crate {engine};\n#[unsafe(no_mangle)]\npub extern \"C\" fn __thrum_dev_build_game() {{\n    {engine}::__dev_deliver_game({library}::game);\n}}\n"
    )
}

fn system_linker() -> Option<PathBuf> {
    let found = Command::new("/usr/bin/xcrun")
        .args(["-f", "ld"])
        .run_and_read()
        .ok()?;
    let path = PathBuf::from(String::from_utf8(found.stdout).ok()?.trim());
    path.is_file().then_some(path)
}

/// Link a game's objects into a library that names no other. The host has the engine, the standard
/// library and the system open, and looks every symbol up there as it loads the game. Reading what
/// the engine's own library offers is nearly all of an ordinary link.
fn link_alone(linker: &Path, work: &Path, objects: &[&Path], output: &Path) -> Result<bool> {
    // The linker insists on a system library. This one promises nothing.
    let system = work.join("system.tbd");
    if !system.is_file() {
        fs::write(
            &system,
            "--- !tapi-tbd\ntbd-version: 4\ntargets: [ arm64-macos, x86_64-macos ]\n\
             install-name: /usr/lib/libSystem.B.dylib\n...\n",
        )?;
    }
    let architecture = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let mut link = Command::new(linker);
    link.args(["-dylib", "-arch", architecture])
        .args(["-platform_version", "macos", "11.0", "11.0"])
        .args(["-no_fixup_chains", "-undefined", "dynamic_lookup"])
        .args(["-exported_symbol", "___thrum_dev_build_game", "-o"])
        .arg(output)
        .arg(&system);
    for object in objects {
        // Nothing refers to the constructors that declare prefabs and IDs.
        link.arg("-force_load").arg(object);
    }
    Ok(link.run_and_read()?.status.success())
}

fn target_libdir(compiler: &std::ffi::OsStr) -> std::io::Result<PathBuf> {
    let output = Command::new(compiler)
        .args(["--print", "target-libdir"])
        .run_and_read()?;
    if !output.status.success() {
        return Err(std::io::Error::other("could not query rustc target-libdir"));
    }
    Ok(PathBuf::from(
        String::from_utf8_lossy(&output.stdout).trim(),
    ))
}

/// The engine's shared library, as a crate and as a file.
const SHARED: &str = "thrum_live";
const SHARED_FILE: &str = "libthrum_live.dylib";

impl Linker {
    /// Read the toolchain, and link the engine's shared library and the host if they are not there.
    fn of(cargo: &Cargo<'_>, set: &Set) -> Result<Self> {
        let linker = Self {
            compiler: cargo.compiler.clone(),
            live: set.folder.join("live"),
            sysroot_libdir: target_libdir(&cargo.compiler)?,
            links: set.searches().into(),
            program: only_the_engine(cargo).then(system_linker).flatten(),
        };
        engine::once(&linker.live.join(SHARED_FILE), |file| {
            // Its own name for itself is no path, so a set can move.
            let named = format!("-Clink-arg=-Wl,-install_name,@rpath/{SHARED_FILE}");
            let mut rustc = linker.command(SHARED, "dylib");
            rustc.args(["-Cprefer-dynamic", &named]);
            let source = "extern crate thrum_engine;\npub use thrum_engine::*;\n";
            Self::run(rustc, file, source, "the engine's shared library")
        })?;
        engine::once(&linker.live.join("host"), |file| {
            let source = format!(
                "extern crate {SHARED};\nfn main() -> {SHARED}::Result {{\n    let path = std::env::var_os(\"THRUM_DEV_GAME_DYLIB\").ok_or_else(|| {SHARED}::Error::invalid(\"mac dev host\", \"THRUM_DEV_GAME_DYLIB is not set\"))?;\n    {SHARED}::__dev_run_mac_host(std::path::Path::new(&path))\n}}\n"
            );
            Self::run(
                linker.beside("thrum_mac_reload_host", "bin"),
                file,
                &source,
                "Mac reload host",
            )
        })?;
        Ok(linker)
    }

    /// The host in the game's own folder, where a running program looks for the rules that passed
    /// their check. It is the same file for every game, so macOS scans it once.
    fn host(&self, folder: &Path, mark: &str) -> Result<PathBuf> {
        let host = folder.join(format!("host-{mark}"));
        if !host.is_file() {
            for old in fs::read_dir(folder)?.flatten() {
                if old.file_name().as_encoded_bytes().starts_with(b"host-") {
                    fs::remove_file(old.path())?;
                }
            }
            let shared = self.live.join("host");
            fs::hard_link(&shared, &host).or_else(|_| fs::copy(&shared, &host).map(drop))?;
        }
        Ok(host)
    }

    /// The system linker, while it can link this game without the compiler's help.
    fn alone(&self) -> Option<&Path> {
        self.program
            .as_deref()
            .filter(|_| !LINK_WITH_COMPILER.load(Ordering::Relaxed))
    }

    fn command(&self, name: &str, kind: &str) -> Command {
        let mut rustc = Command::new(&self.compiler);
        rustc
            .args(["--crate-name", name, "--crate-type", kind])
            .args(["--edition", "2024"]);
        for link in &self.links {
            rustc.args(["-L", link]);
        }
        rustc
    }

    /// Link beside the engine's shared library rather than the engine's crates.
    fn beside(&self, name: &str, kind: &str) -> Command {
        let mut rustc = self.command(name, kind);
        let shared = self.live.join(SHARED_FILE);
        rustc.arg("-Cprefer-dynamic");
        rustc.arg(format!("--extern={SHARED}={}", shared.display()));
        // The host and a library it opens must find the same file, or two engines would load.
        for folder in [&self.live, &self.sysroot_libdir] {
            // `-Wl` would split the folder's name at a comma.
            let folder = folder.display().to_string();
            for argument in ["-Xlinker", "-rpath", "-Xlinker", &folder] {
                rustc.arg(format!("-Clink-arg={argument}"));
            }
        }
        rustc
    }

    fn run(mut rustc: Command, output: &Path, source: &str, what: &str) -> Result<()> {
        let file = output.with_extension("rs");
        fs::write(&file, source)?;
        let out = rustc.arg("-o").arg(output).arg(file).run_and_read()?;
        if !out.status.success() {
            drop(fs::remove_file(output));
            return Err(format!(
                "failed to link {what}:\n{}",
                String::from_utf8_lossy(&out.stderr)
            )
            .into());
        }
        Ok(())
    }

    fn game(&self, work: &Path, generation: u64, library: &str, rlib: &Path) -> Result<PathBuf> {
        let output = work.join(format!("game-gen{generation}.dylib"));
        // The host looks up one C entry point. Nothing links against
        // this generation as a Rust crate. Keep the engine dynamic but
        // leave Rust metadata and private exports out of the game image.
        let mut rustc = self.beside(&format!("thrum_reload_game_{generation}"), "cdylib");
        rustc
            .arg("--extern")
            .arg(format!("{library}={}", rlib.display()))
            // The host places this format in memory itself.
            .arg("-Clink-arg=-Wl,-no_fixup_chains");
        Self::run(
            rustc,
            &output,
            &entry_source(library, SHARED),
            "rebuilt game dylib",
        )?;
        Ok(output)
    }
}

// A changed engine needs its own host. Validate the candidate there with
// no device before retiring the running process.
pub(super) fn preflight(
    cargo: &Cargo<'_>,
    session: &Session,
    parts: &MacParts,
    pass: &Value,
) -> Result<()> {
    let mut check = Command::new(&parts.host);
    cargo.assets.apply(&mut check);
    if let Some(library) = &parts.game_dylib {
        check.env("THRUM_DEV_GAME_DYLIB", library);
    }
    check
        .current_dir(cargo.directory)
        .arg("--thrum-check-candidate")
        .arg(pass.to_string())
        .arg("--thrum-keep")
        .arg(&session.0);
    let output = crate::starts::run(&mut check, cargo, &session.0)?;
    if output.status.success() {
        let mut notes = crate::rules::probe::notes(&output.stderr);
        notes.extend(crate::rules::layers::notes(cargo)?);
        crate::rules::tell(&notes);
        Ok(())
    } else {
        Err(format!(
            "startup refused: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}
