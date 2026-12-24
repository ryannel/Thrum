//! Two-part macOS development build for live code reload inside a persistent AppKit process.
//!
//! Part 1 is the shared engine library (`libthrum-*.dylib`) and a cached host executable
//! (`host-<fingerprint>`) that opens the AppKit window and device once.
//! Part 2 is a small game dynamic library (`game-gen<N>.dylib`) linked against that shared
//! engine library on each save and loaded into the running host process.
//!
//! Every game with the same engine [shares part 1](crate::engine). A save that changes only the
//! game's own Rust [runs the compiler directly](crate::direct), and anything else runs Cargo.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

use crate::{
    Result, direct, engine,
    rules::{
        Cargo, compiler_findings, has_kind,
        probe::{messages, messages_or},
        text,
    },
    source,
};

use serde_json::Value;

use super::{Session, changes::Edition};

pub(super) struct MacParts {
    pub(super) host: PathBuf,
    pub(super) game_dylib: PathBuf,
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
    thrum_dylib: PathBuf,
    /// The folder of the same library in the shared engine build. Every game loads that one.
    shared: Option<PathBuf>,
    sysroot_libdir: PathBuf,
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
    cfg!(target_os = "macos")
        && cargo.game["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|target| has_kind(target, "lib") || has_kind(target, "rlib"))
}

fn nodes<'a>(cargo: &'a Cargo<'_>) -> BTreeMap<&'a str, &'a Value> {
    cargo.metadata["resolve"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|node| Some((node["id"].as_str()?, node)))
        .collect()
}

/// A package and everything it depends on.
fn closure<'a>(nodes: &BTreeMap<&'a str, &'a Value>, package: &'a str) -> BTreeSet<&'a str> {
    let mut visited = BTreeSet::new();
    let mut queue = vec![package];
    while let Some(id) = queue.pop() {
        if visited.insert(id)
            && let Some(node) = nodes.get(id)
        {
            let dependencies = node["dependencies"].as_array().into_iter().flatten();
            queue.extend(dependencies.filter_map(Value::as_str));
        }
    }
    visited
}

/// Whether the engine's shared library holds everything the game library links.
fn only_the_engine(cargo: &Cargo<'_>) -> bool {
    let nodes = nodes(cargo);
    let ids = |package: Option<&'_ Value>| Some(closure(&nodes, package?["id"].as_str()?).len());
    let sdk = source::resolved_thrum(cargo.metadata, cargo.game).ok();
    // The game itself is the one package more.
    ids(Some(cargo.game)) == ids(sdk).map(|engine| engine + 1)
}

/// The host is bound to the engine library Cargo actually selected, the
/// resolved graph, features and compiler. A change requires a new process.
/// `library` is relative to the host's folder, so games share a host.
fn engine_fingerprint(cargo: &Cargo<'_>, compiler: &[u8], library: &Path) -> Result<String> {
    let sdk = source::resolved_thrum(cargo.metadata, cargo.game)?;
    let sdk_id = text(sdk, "id")?;
    let nodes = nodes(cargo);
    let mut summary = String::new();
    summary.push_str(&String::from_utf8_lossy(compiler));
    summary.push('\n');
    summary.push_str(&library.to_string_lossy());
    summary.push('\n');
    for id in closure(&nodes, sdk_id) {
        summary.push_str(id);
        summary.push(':');
        if let Some(node) = nodes.get(id) {
            let mut features: Vec<&str> = node["features"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            features.sort_unstable();
            summary.push_str(&features.join(","));
        }
        summary.push('\n');
    }
    // Simple 128-bit FNV-1a hash for compact deterministic fingerprint.
    let mut hash: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for byte in summary.as_bytes() {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    Ok(format!("{hash:032x}"))
}

pub(super) fn build_parts(
    cargo: &Cargo<'_>,
    session: &Session,
    generation: u64,
    edition: &Edition,
) -> Result<MacParts> {
    super::profile::build(|tuned| compile(cargo, session, generation, edition, tuned))
}

pub(super) fn prebuild(cargo: &Cargo<'_>, edition: &Edition) -> Result<()> {
    super::profile::build(|tuned| {
        let mut build = library_build(cargo, edition, tuned)?;
        // Acknowledge the offer only on our own game build. The helper
        // still checks every first build inside the subsequent lease.
        build
            .command
            .env("THRUM_LEASE_BUILD_JOIN", std::process::id().to_string());
        engine::build(cargo, engine::Lane::Live, &build.target_dir, || {
            messages(&mut build.command)
        })?;
        Ok(())
    })
}

struct LibraryBuild {
    command: Command,
    target_dir: PathBuf,
    lib_name: String,
    // Keep a separate rules package locked from invalidation through
    // Cargo's build, including when a prebuild returns before linking.
    package: Option<fs::File>,
}

fn library_build(cargo: &Cargo<'_>, edition: &Edition, tuned: bool) -> Result<LibraryBuild> {
    let target_dir = Path::new(text(cargo.metadata, "target_directory")?).join("thrum-mac-reload");
    fs::create_dir_all(&target_dir)?;

    let lib_target = cargo.game["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|target| has_kind(target, "lib") || has_kind(target, "rlib"))
        .ok_or("the game must declare a library target for Mac live code reload")?;
    let lib_name = text(lib_target, "name")?.replace('-', "_");
    let pkg_name = text(cargo.game, "name")?;

    let sdk_dep = cargo.game["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|dependency| source::is_sdk(&dependency["name"]) && dependency["kind"].is_null())
        .ok_or("the game must depend on thrum")?;
    let sdk_alias = sdk_dep["rename"].as_str().unwrap_or(text(sdk_dep, "name")?);

    let mut build = cargo.command("build");
    if tuned {
        super::profile::configure(cargo, &mut build, false);
    }
    cargo.assets.apply(&mut build);
    build.args([
        "--locked",
        "-p",
        pkg_name,
        "--lib",
        "--features",
        &format!("{sdk_alias}/dev"),
        "--message-format=json",
    ]);
    direct::capture(cargo, &mut build, &target_dir, true)?;
    let package =
        super::package::Output::Mac.configure(cargo, Some(&edition.inputs), &mut build)?;
    crate::rules::warm::dev_inputs(cargo, &mut build, Some(&edition.inputs.game));
    Ok(LibraryBuild {
        command: build,
        target_dir,
        lib_name,
        package,
    })
}

fn compile(
    cargo: &Cargo<'_>,
    session: &Session,
    generation: u64,
    edition: &Edition,
    tuned: bool,
) -> Result<MacParts> {
    let inputs = direct::Inputs::read(
        cargo,
        cargo.directory,
        &[&edition.fixed, cargo.assets.inventory()],
    )?;
    let target_dir = Path::new(text(cargo.metadata, "target_directory")?).join("thrum-mac-reload");
    if let Some(engine) = ENGINE.recall(&target_dir, &inputs)
        && let Some(parts) = engine.save(cargo, session, generation, edition)?
    {
        return Ok(parts);
    }
    let LibraryBuild {
        command: mut build,
        target_dir,
        lib_name,
        package: _package,
    } = library_build(cargo, edition, tuned)?;
    // Both toolchain queries are independent of game compilation. Refresh
    // them on every save, outside the serial path to a loaded library.
    let (artifacts, compiler, sysroot_libdir, program) =
        std::thread::scope(|scope| -> Result<_> {
            let query = scope.spawn(|| {
                let version = Command::new(&cargo.compiler).arg("-vV").output()?;
                if !version.status.success() {
                    return Err(std::io::Error::other("could not query rustc version"));
                }
                Ok((version.stdout, target_libdir(&cargo.compiler)?))
            });
            let linker = scope.spawn(|| only_the_engine(cargo).then(system_linker).flatten());
            let artifacts = engine::build(cargo, engine::Lane::Live, &target_dir, || {
                messages_or(&mut build, |messages, text| refusal(cargo, messages, text))
            });
            let (version, sysroot) = query
                .join()
                .map_err(|_| "compiler query did not finish")??;
            let program = linker.join().ok().flatten();
            Ok((artifacts?, version, sysroot, program))
        })?;
    let units = crate::rules::warm::units(&artifacts);
    let sdk_pkg = source::resolved_thrum(cargo.metadata, cargo.game)?;
    let sdk_id = text(sdk_pkg, "id")?;

    let mut links = BTreeSet::new();
    let mut game_rlib: Option<PathBuf> = None;
    let mut game_command = None;
    let mut thrum_dylib: Option<PathBuf> = None;
    let mut thrum_rlib: Option<PathBuf> = None;

    for artifact in &artifacts {
        if artifact["reason"] == "build-script-executed" {
            for linked in artifact["linked_paths"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                links.insert(linked.to_owned());
            }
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
                links.insert(format!("dependency={}", parent.display()));
            }
            if artifact["package_id"] == sdk_id {
                if path.extension().is_some_and(|ext| ext == "dylib") {
                    thrum_dylib = Some(path.to_owned());
                } else if path.extension().is_some_and(|ext| ext == "rlib") {
                    thrum_rlib = Some(path.to_owned());
                }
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

    let thrum_dylib = thrum_dylib
        .or_else(|| {
            thrum_rlib
                .as_ref()
                .map(|rlib| rlib.with_extension("dylib"))
                .filter(|candidate| candidate.is_file())
        })
        .ok_or("Cargo did not emit libthrum.dylib for Mac two-part reload")?;
    let game_rlib = game_rlib.ok_or("Cargo did not emit an .rlib for the game library")?;

    // A person's Cargo configuration can put units in a build folder elsewhere.
    let place = thrum_dylib
        .strip_prefix(&target_dir)
        .unwrap_or(&thrum_dylib);
    let host = target_dir.join(format!(
        "host-{}",
        engine_fingerprint(cargo, &compiler, place)?
    ));
    let shared = engine::kept(cargo, engine::Lane::Live, place);
    let linker = Linker {
        compiler: cargo.compiler.clone(),
        shared: shared.and_then(|library| Some(library.parent()?.to_owned())),
        thrum_dylib,
        sysroot_libdir,
        links,
        program,
    };
    engine::program(cargo, engine::Lane::Live, &host, || {
        linker.host(&target_dir, &host)
    })?;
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
        game_dylib,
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
        let mut compile = self.game.command(&output, &["-Cdebuginfo=0".as_ref()]);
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
            game_dylib,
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
        fs::write(&source, entry_source(&self.library))?;
        let mut rustc = Command::new(&self.linker.compiler);
        rustc
            .args(["--crate-name", "thrum_reload_entry", "--crate-type", "lib"])
            .args(["--edition=2024", "-Cdebuginfo=0", "-Ccodegen-units=1"])
            .arg(format!("--emit=obj={}", output.display()))
            .arg(format!("--extern={}={}", self.library, metadata.display()));
        if let Some(engine) = self.game.dependency("thrum") {
            rustc.arg("--extern").arg(engine);
        }
        for link in &self.linker.links {
            rustc.args(["-L", link]);
        }
        rustc
            .arg(source)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    }
}

fn entry_source(library: &str) -> String {
    format!(
        "#[unsafe(no_mangle)]\npub extern \"C\" fn __thrum_dev_build_game() {{\n    thrum::__dev_deliver_game({library}::game());\n}}\n"
    )
}

fn system_linker() -> Option<PathBuf> {
    let found = Command::new("/usr/bin/xcrun")
        .args(["-f", "ld"])
        .output()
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
    Ok(link.output()?.status.success())
}

fn target_libdir(compiler: &std::ffi::OsStr) -> std::io::Result<PathBuf> {
    let output = Command::new(compiler)
        .args(["--print", "target-libdir"])
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::other("could not query rustc target-libdir"));
    }
    Ok(PathBuf::from(
        String::from_utf8_lossy(&output.stdout).trim(),
    ))
}

impl Linker {
    /// The system linker, while it can link this game without the compiler's help.
    fn alone(&self) -> Option<&Path> {
        self.program
            .as_deref()
            .filter(|_| !LINK_WITH_COMPILER.load(Ordering::Relaxed))
    }

    /// `beside` is the folder a program that several games share runs from.
    fn command(&self, name: &str, kind: &str, beside: Option<&Path>) -> Result<Command> {
        let engine = self
            .thrum_dylib
            .parent()
            .ok_or("libthrum.dylib has no parent directory")?;
        let mut rustc = Command::new(&self.compiler);
        rustc
            .args(["--crate-name", name, "--crate-type", kind])
            .args(["--edition", "2024", "-C", "prefer-dynamic", "--extern"])
            .arg(format!("thrum={}", self.thrum_dylib.display()));
        let own = beside.and_then(|folder| engine.strip_prefix(folder).ok());
        let own = own.map(|place| Path::new("@executable_path").join(place));
        // The host and a library it opens must find the same file, or two engines would load.
        let folders = [own.as_deref().unwrap_or(engine), &self.sysroot_libdir];
        for folder in self.shared.iter().map(PathBuf::as_path).chain(folders) {
            rustc.arg(format!("-Clink-arg=-Wl,-rpath,{}", folder.display()));
        }
        for link in &self.links {
            rustc.args(["-L", link]);
        }
        Ok(rustc)
    }

    fn run(mut rustc: Command, output: &Path, source: &Path, what: &str) -> Result<()> {
        let out = rustc.arg("-o").arg(output).arg(source).output()?;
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

    fn host(&self, work: &Path, output: &Path) -> Result<()> {
        let src = work.join("mac_host_main.rs");
        let source = "fn main() -> thrum::Result {\n    let path = std::env::var_os(\"THRUM_DEV_GAME_DYLIB\").ok_or_else(|| thrum::Error::invalid(\"mac dev host\", \"THRUM_DEV_GAME_DYLIB is not set\"))?;\n    thrum::__dev_run_mac_host(std::path::Path::new(&path))\n}\n";
        if fs::read_to_string(&src).ok().as_deref() != Some(source) {
            fs::write(&src, source)?;
        }
        // Every game with this engine has it in the same place beside the host.
        let rustc = self.command("thrum_mac_reload_host", "bin", output.parent())?;
        // Another command in this game may be linking the same program.
        let staged = output.with_extension(format!("tmp-{}", std::process::id()));
        Self::run(rustc, &staged, &src, "Mac reload host")?;
        Ok(fs::rename(&staged, output)?)
    }

    fn game(&self, work: &Path, generation: u64, library: &str, rlib: &Path) -> Result<PathBuf> {
        let output = work.join(format!("game-gen{generation}.dylib"));
        let src = work.join(format!("game_shim_{generation}.rs"));
        fs::write(&src, entry_source(library))?;
        // The host looks up one C entry point. Nothing links against
        // this generation as a Rust crate. Keep the engine dynamic but
        // leave Rust metadata and private exports out of the game image.
        let mut rustc = self.command(&format!("thrum_reload_game_{generation}"), "cdylib", None)?;
        rustc
            .arg("--extern")
            .arg(format!("{library}={}", rlib.display()))
            // The host places this format in memory itself.
            .arg("-Clink-arg=-Wl,-no_fixup_chains");
        Self::run(rustc, &output, &src, "rebuilt game dylib")?;
        Ok(output)
    }
}

// A changed engine needs its own host. Validate the candidate there with
// no device before retiring the running process.
pub(super) fn preflight(cargo: &Cargo<'_>, parts: &MacParts, pass: &Value) -> Result<()> {
    let mut check = Command::new(&parts.host);
    cargo.assets.apply(&mut check);
    let output = check
        .current_dir(cargo.directory)
        .env("THRUM_DEV_GAME_DYLIB", &parts.game_dylib)
        .arg("--thrum-check-candidate")
        .arg(pass.to_string())
        .output()?;
    if output.status.success() {
        crate::rules::tell(&crate::rules::probe::notes(&output.stderr));
        Ok(())
    } else {
        Err(format!(
            "startup refused: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}
