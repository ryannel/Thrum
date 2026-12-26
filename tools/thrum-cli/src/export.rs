//! `thrum export`: what a player or an operator is given (GAME-SDK design, "Export").
//!
//! Every export is a release build with the SDK's `dev` feature off. It is refused where the
//! game's generated catalog is stale, where its resolved dependencies would carry the dev link, or
//! where its rules check fails, each with the step to take. It carries its rules' recorded pass and
//! its cooked store inside it, and no path into the game's folder or an engine checkout, so it runs
//! wherever it is copied.

mod ios;
mod server;
mod store;
mod web;

use crate::fs::{self, Run as _};
use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::{
    ProcessEnvironment, Result,
    args::{ExportCommand, ExportTarget},
    catalog, editor,
    engine::Stage,
    metadata,
    own::Turn,
    rules::{self, Cargo, has_kind, probe::messages, text},
    source,
};

/// The record each export leaves beside what it made, which also marks the folder as one that a
/// later export of the same game may replace.
const RECORD: &str = ".thrum-export.json";

/// Build one target and return what was made with the folder that holds it.
pub(crate) fn run(
    directory: &Path,
    command: &ExportCommand,
    legacy: Option<&Path>,
    environment: &ProcessEnvironment,
) -> Result<(Value, PathBuf)> {
    let target = command.target;
    let metadata = metadata::matched(directory, legacy)?;
    let game = metadata::package(&metadata, directory)?;
    let compiler = rules::compiler(environment.rustc.clone(), directory)?;
    let path = crate::prepared_path(&compiler, environment.path.as_ref());
    let web = if target == ExportTarget::Web {
        Some(crate::web_tool::Tool::check(
            &compiler,
            &source::wasm_bindgen_version(&metadata, game)?,
            environment.cargo_home.as_deref(),
        )?)
    } else {
        None
    };
    if target == ExportTarget::Ios {
        crate::launch::ios::prerequisites(&compiler)?;
    }
    let name = text(game, "name")?;
    // A store of the export's own, so that nothing saved while it copies changes what ships.
    let output = Path::new(text(&metadata, "target_directory")?)
        .join("sdk")
        .join(name)
        .join("export");
    let assets = catalog::Assets::prepare(
        directory,
        output.clone(),
        true,
        false,
        legacy.and(environment.fixture.clone()),
    )
    .map_err(|error| -> Result<catalog::Assets> {
        let text = error.to_string();
        if text.contains("T0612") {
            Err(format!(
                "thrum export refused: {text}\nThe game's generated asset catalog, src/art.rs, is stale. Run `thrum check --cook` to write it, then export again."
            )
            .into())
        } else {
            Err(error)
        }
    });
    let assets = match assets {
        Ok(assets) => assets,
        Err(result) => result?,
    };
    let cargo = Cargo {
        directory,
        game,
        metadata: &metadata,
        assets: &assets,
        legacy,
        structured_findings: false,
        agent: false,
        launch_jobs: None,
        web,
        compiler,
        path,
        engine: environment.engine.clone(),
    };
    let closure = closure(&cargo, target)?;
    let digest = rules::check(&cargo, &output).map_err(|error| {
        format!(
            "thrum export refused: the game's rules check failed.\n{error}\nFix what it names and run `thrum check`, then export again."
        )
    })?;
    rules::tell(cargo.assets.stand_ins().as_slice());
    let out = command
        .out
        .clone()
        .unwrap_or_else(|| directory.join("export").join(target.name()));
    let out = if out.is_absolute() {
        out
    } else {
        std::env::current_dir()?.join(out)
    };
    let staging = Staging::new(&out)?;
    let face = match target {
        ExportTarget::Web => Some(rules::face(&cargo, &output)?),
        _ => None,
    };
    let plan = Plan {
        cargo: &cargo,
        digest: &digest,
        flat: face.as_ref().is_some_and(|face| face["is_3d"] == false),
        remaps: remaps(&cargo, environment)?,
        catalog: output.join("catalog.json"),
    };
    let mut record = match target {
        ExportTarget::Mac => mac(&plan, &staging.0)?,
        ExportTarget::Web => web::export(&plan, &staging.0, &face.expect("a page's face"))?,
        ExportTarget::Ios => ios::export(&plan, &staging.0)?,
        ExportTarget::Server => server::export(&plan, &staging.0, environment)?,
    };
    record["target"] = json!(target.name());
    record["game"] = json!(name);
    record["tool"] = json!({"version": source::VERSION, "revision": source::REVISION});
    record["release"] = json!(true);
    record["sdk_features"] = if let Some(features) = closure {
        json!(features)
    } else {
        let fit = cargo.fit(Some(triple(target)), plan.stage())?;
        fit.features().split(',').collect()
    };
    record["bytes"] = json!(folder_bytes(&staging.0)?);
    fs::write(
        staging.0.join(RECORD),
        serde_json::to_string_pretty(&record)? + "\n",
    )?;
    staging.publish(&out)?;
    Ok((record, out))
}

/// What every target's build shares.
pub(super) struct Plan<'a> {
    pub(super) cargo: &'a Cargo<'a>,
    pub(super) digest: &'a str,
    /// The game has 2D scenes alone and players fetch it, so its program leaves out what draws 3D
    /// ones (`thrum_render::solid`).
    pub(super) flat: bool,
    /// Compiler options that rewrite this machine's paths in what the build embeds.
    pub(super) remaps: Vec<String>,
    /// The catalog the engine finds beside its cooked store.
    pub(super) catalog: PathBuf,
}

impl Plan<'_> {
    /// Which compiled engine the export's builds use.
    pub(super) fn stage(&self) -> Stage {
        if self.flat {
            Stage::ShippingFlat
        } else {
            Stage::Shipping
        }
    }

    /// The game's binary target: its only one, or its `default-run`.
    pub(super) fn binary(&self) -> Result<&str> {
        let targets: Vec<_> = self.cargo.game["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|target| has_kind(target, "bin"))
            .collect();
        let target = match targets.as_slice() {
            [one] => *one,
            _ => targets
                .into_iter()
                .find(|target| target["name"] == self.cargo.game["default_run"])
                .ok_or("the game must declare one binary or set default-run")?,
        };
        text(target, "name")
    }

    /// A release build of the game for `target`, with its catalog, its content and its rules'
    /// recorded pass compiled in. `--no-default-features` for the windowless host.
    pub(super) fn cargo_build(
        &self,
        target: ExportTarget,
        triple: Option<&str>,
    ) -> Result<std::process::Command> {
        let cargo = self.cargo;
        let mut build = cargo.command("build");
        cargo.assets.apply_export(&mut build);
        let mut flags = self.remaps.clone();
        if target == ExportTarget::Web {
            flags.extend(["-C".into(), crate::launch::WEB_STACK.into()]);
            flags.push(crate::engine::PAGE_FLAG.into());
            let workspace = text(cargo.metadata, "workspace_root")?;
            cargo.engine.as_one(&mut build, Path::new(workspace));
        }
        build
            .args(["--locked", "--release", "--message-format=json"])
            .env("THRUM_CHECKED_RULES_DIGEST", self.digest)
            .env("CARGO_PROFILE_RELEASE_STRIP", strip(target))
            .env("CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_STRIP", "none")
            .env_remove("THRUM_DEV_WEB_LIBRARY");
        // This repository's examples compile the engine with themselves.
        // A container's own Cargo asks for the engine there.
        let here = target != ExportTarget::Server || cfg!(target_os = "linux");
        if cargo.engine_source()?.is_none() {
            build.args(build_features(target));
            if self.flat {
                flags.extend(["--cfg".into(), "thrum_flat".into()]);
            }
        } else if here {
            cargo.use_engine(&mut build, triple, self.stage())?;
        }
        build.env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"));
        if let Some(triple) = triple {
            build.args(["--target", triple]);
        }
        Ok(build)
    }

    /// The game's content files, compiled into its build as `thrum run` compiles them.
    pub(super) fn content(&self) -> Result<String> {
        content(self.cargo.directory)
    }

    /// The cooked store and its catalog, copied into `folder/sdk/<package>` where the engine
    /// looks beside its executable. Nothing when the game has nothing cooked.
    pub(super) fn native_store(&self, folder: &Path) -> Result<u64> {
        let Some(store) = self.cargo.assets.cooked_store() else {
            return Ok(0);
        };
        let destination = folder.join("sdk").join(text(self.cargo.game, "name")?);
        let copied = store::copy(store, &destination.join("store"), store::Layout::Native)?;
        fs::create_dir_all(&destination)?;
        Ok(copied + fs::copy(&self.catalog, destination.join("catalog.json"))?)
    }

    /// Wait for the folder this export's build writes into, until what it made has been copied.
    pub(super) fn turn(&self, target: ExportTarget) -> Result<Turn> {
        let folder = Path::new(text(self.cargo.metadata, "target_directory")?);
        Turn::wait(&folder.join(if target == ExportTarget::Web {
            triple(target)
        } else {
            "release"
        }))
    }

    /// The path of the one binary or library Cargo reported for the game's package.
    pub(super) fn built(
        &self,
        build: &mut std::process::Command,
        kind: &str,
        extension: Option<&str>,
    ) -> Result<PathBuf> {
        let artifacts = messages(build)?;
        let sdk = source::resolved_thrum(self.cargo.metadata, self.cargo.game)?;
        if !artifacts.iter().any(|artifact| {
            artifact["reason"] == "compiler-artifact" && artifact["package_id"] == sdk["id"]
        }) {
            return Err("Cargo did not build the game with the checked SDK; export again".into());
        }
        artifacts
            .iter()
            .filter(|artifact| {
                artifact["reason"] == "compiler-artifact"
                    && artifact["package_id"] == self.cargo.game["id"]
                    && has_kind(&artifact["target"], kind)
            })
            .find_map(|artifact| match extension {
                None => artifact["executable"].as_str().map(PathBuf::from),
                Some(extension) => artifact["filenames"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(PathBuf::from)
                    .find(|path| path.extension().is_some_and(|ext| ext == extension)),
            })
            .ok_or_else(|| "Cargo did not report the game's export build".into())
    }
}

fn build_features(target: ExportTarget) -> &'static [&'static str] {
    if target == ExportTarget::Server {
        &["--no-default-features"]
    } else {
        &[]
    }
}

/// The Rust target each export is built for.
fn triple(target: ExportTarget) -> &'static str {
    let arm = std::env::consts::ARCH == "aarch64";
    match target {
        ExportTarget::Mac if arm => "aarch64-apple-darwin",
        ExportTarget::Mac => "x86_64-apple-darwin",
        ExportTarget::Web => "wasm32-unknown-unknown",
        ExportTarget::Ios => "aarch64-apple-ios",
        ExportTarget::Server if arm => "aarch64-unknown-linux-gnu",
        ExportTarget::Server => "x86_64-unknown-linux-gnu",
    }
}

/// The SDK's features as the export resolves them for its target, refused when they would carry
/// the dev link: the `dev` feature, or the transport's network conditioner that only it uses. None
/// for a compiled engine, whose features are the tool's to choose: one to be shipped never has the link.
fn closure(cargo: &Cargo<'_>, target: ExportTarget) -> Result<Option<Vec<String>>> {
    if cargo.engine_source()?.is_some() {
        return Ok(None);
    }
    let resolved = resolved_features(cargo, target, &[])?;
    let sdk = resolved
        .iter()
        .find(|(package, _)| source::is_sdk(&Value::from(package.as_str())))
        .map(|(_, features)| features.clone())
        .ok_or("Cargo did not resolve the SDK for the export")?;
    let conditioner = resolved.iter().any(|(package, features)| {
        package == "thrum-transport" && features.iter().any(|f| f == "conditioner")
    });
    if sdk.iter().any(|feature| feature == "dev") || conditioner {
        return Err(format!(
            "thrum export refused: the game turns on the SDK's `dev` feature itself, so an export for {} would carry the dev link. Remove `dev` from the SDK's features in the game's Cargo.toml: `thrum run` turns it on for development and an export leaves it off.",
            target.name()
        )
        .into());
    }
    Ok(Some(sdk))
}

/// Each package's resolved features in the game's normal dependency tree, built for `target` with
/// the export's own feature arguments and `extra` ones.
pub(crate) fn resolved_features(
    cargo: &Cargo<'_>,
    target: ExportTarget,
    extra: &[String],
) -> Result<Vec<(String, Vec<String>)>> {
    let mut tree = cargo.command("tree");
    tree.args([
        "--locked",
        "-p",
        text(cargo.game, "id")?,
        "--edges",
        "normal",
        "--target",
        triple(target),
        "--prefix",
        "none",
        "--format",
        "{p}|{f}",
        "--color",
        "never",
    ])
    .args(build_features(target))
    .args(extra);
    let output = tree.run_and_read()?;
    if !output.status.success() {
        return Err(format!(
            "Cargo could not resolve the game's dependencies for {}: {}",
            target.name(),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    let mut packages: Vec<(String, Vec<String>)> = String::from_utf8(output.stdout)?
        .lines()
        .filter_map(|line| {
            let (package, features) = line.split_once('|')?;
            let name = package.split_whitespace().next()?.to_owned();
            let features = features
                .split(',')
                .filter(|feature| !feature.is_empty())
                .map(str::to_owned)
                .collect();
            Some((name, features))
        })
        .collect();
    packages.sort();
    packages.dedup();
    Ok(packages)
}

/// Rewrite this machine's folders in paths the compiler embeds, such as panic locations: the
/// game's folder, its build folder, the engine's checkout, Cargo's sources and Rust's own, and the home
/// folder beneath them all. Rustc applies the last that matches, so the most specific comes last.
fn remaps(cargo: &Cargo<'_>, environment: &ProcessEnvironment) -> Result<Vec<String>> {
    let mut folders: Vec<(PathBuf, &str)> = Vec::new();
    if let Some(home) = std::env::home_dir() {
        folders.push((home, "home"));
    }
    if let Some(cargo_home) = &environment.cargo_home {
        folders.push((cargo_home.clone(), "cargo"));
    }
    // With its source there, the compiler names that source by where it is.
    folders.push((editor::sysroot(&cargo.compiler)?, "rust"));
    let sdk = source::resolved_thrum(cargo.metadata, cargo.game)?;
    if let Some(checkout) = Path::new(text(sdk, "manifest_path")?).ancestors().nth(3) {
        folders.push((checkout.to_owned(), "thrum"));
    }
    folders.push((cargo.directory.to_owned(), "game"));
    folders.push((text(cargo.metadata, "target_directory")?.into(), "target"));
    folders.sort_by_key(|(folder, _)| folder.as_os_str().len());
    let mut remaps: Vec<String> = Vec::new();
    for (folder, name) in &folders {
        let mut spellings = vec![folder.clone()];
        if let Ok(real) = fs::canonicalize(folder)
            && real != *folder
        {
            spellings.insert(0, real);
        }
        for spelling in spellings {
            remaps.push(format!(
                "--remap-path-prefix={}={name}",
                spelling.to_str().ok_or("a non-UTF-8 folder")?
            ));
        }
    }
    Ok(remaps)
}

pub(super) fn content(directory: &Path) -> Result<String> {
    let content: std::collections::BTreeMap<_, _> =
        catalog::files(&directory.join("assets/content"))?
            .into_iter()
            .filter(|path| path.extension().is_some_and(|ext| ext == "ron"))
            .map(|path| -> Result<_> {
                let relative = path
                    .strip_prefix(directory)?
                    .to_str()
                    .ok_or("non-UTF-8 content path")?
                    .replace(std::path::MAIN_SEPARATOR, "/");
                Ok((relative, fs::read_to_string(path)?))
            })
            .collect::<Result<_>>()?;
    Ok(serde_json::to_string(&content)?)
}

/// What a release build takes out of its programs. Rust 1.99 and 1.100 for the Mac ship a strip tool that
/// cannot start and says so at length, so there `xcrun strip` does all of it, in `mac`.
fn strip(target: ExportTarget) -> &'static str {
    if target == ExportTarget::Mac {
        "none"
    } else {
        "debuginfo"
    }
}

/// `--mac`: an app bundle with the game and its cooked store inside. Not signed: signing and
/// notarising need the maker's own Apple developer identity.
fn mac(plan: &Plan<'_>, folder: &Path) -> Result<Value> {
    let binary = plan.binary()?.to_owned();
    let mut build = plan.cargo_build(ExportTarget::Mac, None)?;
    build
        .args(["-p", text(plan.cargo.game, "name")?, "--bin", &binary])
        .env("THRUM_SDK_CONTENT_JSON", plan.content()?);
    let turn = plan.turn(ExportTarget::Mac)?;
    let executable = plan.built(&mut build, "bin", None)?;
    let package = text(plan.cargo.game, "name")?;
    let app = folder.join(format!("{package}.app"));
    let contents = app.join("Contents");
    fs::create_dir_all(contents.join("MacOS"))?;
    let program = contents.join("MacOS").join(&binary);
    fs::copy(&executable, &program)?;
    drop(turn);
    let store_bytes = plan.native_store(&contents.join("Resources"))?;
    fs::write(
        contents.join("Info.plist"),
        info_plist(&[
            ("CFBundleExecutable", &binary),
            ("CFBundleIdentifier", &bundle_identifier(package)),
            ("CFBundleName", package),
            ("CFBundleDisplayName", package),
            ("CFBundlePackageType", "APPL"),
            (
                "CFBundleShortVersionString",
                text(plan.cargo.game, "version")?,
            ),
            ("CFBundleVersion", "1"),
            ("CFBundleInfoDictionaryVersion", "6.0"),
            ("LSMinimumSystemVersion", "14.0"),
            ("NSHighResolutionCapable", "true"),
            ("NSPrincipalClass", "NSApplication"),
        ]),
    )?;
    // This also takes out the linker's debug map, which names the object files the standard library
    // and C dependencies were linked from by their paths on this Mac.
    let stripped = std::process::Command::new("xcrun")
        .args(["strip", "-S"])
        .arg(&program)
        .run_and_read()?;
    if !stripped.status.success() {
        return Err(format!(
            "strip could not remove the program's debug map: {}",
            String::from_utf8_lossy(&stripped.stderr)
        )
        .into());
    }
    // An ad-hoc signature over the whole bundle, as the linker gives the program alone: the
    // bundle verifies and opens on this Mac. Signing for other Macs needs the maker's identity.
    let signed = std::process::Command::new("codesign")
        .args(["--force", "--sign", "-"])
        .arg(&app)
        .run_and_read()?;
    if !signed.status.success() {
        return Err(format!(
            "codesign could not seal the app bundle: {}",
            String::from_utf8_lossy(&signed.stderr)
        )
        .into());
    }
    // Measured as shipped: stripped and sealed.
    let program_bytes = fs::metadata(&program)?.len();
    Ok(json!({
        "app": format!("{package}.app"),
        "artifacts": {
            format!("{package}.app/Contents/MacOS/{binary}"): program_bytes,
            format!("{package}.app/Contents/Resources/sdk"): store_bytes,
        },
    }))
}

pub(super) fn bundle_identifier(package: &str) -> String {
    let sanitized: String = package
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("org.thrum.sdk.{sanitized}")
}

pub(super) fn info_plist(entries: &[(&str, &str)]) -> String {
    let mut plist = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n",
    );
    for (key, value) in entries {
        let value = match *value {
            "true" => "<true/>".to_owned(),
            "false" => "<false/>".to_owned(),
            text => format!(
                "<string>{}</string>",
                text.replace('&', "&amp;").replace('<', "&lt;")
            ),
        };
        let _written = writeln!(plist, "    <key>{key}</key>{value}");
    }
    plist.push_str("</dict>\n</plist>\n");
    plist
}

fn folder_bytes(folder: &Path) -> Result<u64> {
    let mut total = 0;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        total += if kind.is_dir() {
            folder_bytes(&entry.path())?
        } else {
            entry.metadata()?.len()
        };
    }
    Ok(total)
}

/// The export is written beside its destination and moved into place whole, replacing only an
/// earlier export: a folder that holds anything else is refused.
struct Staging(PathBuf, bool);

impl Staging {
    fn new(out: &Path) -> Result<Self> {
        if out.exists() {
            let empty = fs::read_dir(out)?.next().is_none();
            if !empty && !out.join(RECORD).is_file() {
                return Err(format!(
                    "thrum export refused: {} already holds something that is not an export. Choose another folder with --out, or empty it.",
                    out.display()
                )
                .into());
            }
        }
        let parent = out.parent().ok_or("the export folder has no parent")?;
        fs::create_dir_all(parent)?;
        let staging = parent.join(format!(
            ".{}.export-{}",
            out.file_name()
                .and_then(std::ffi::OsStr::to_str)
                .unwrap_or("export"),
            std::process::id()
        ));
        drop(fs::remove_dir_all(&staging));
        fs::create_dir(&staging)?;
        Ok(Self(staging, false))
    }

    fn publish(mut self, out: &Path) -> Result<()> {
        if out.exists() {
            fs::remove_dir_all(out)?;
        }
        fs::rename(&self.0, out)?;
        self.1 = true;
        Ok(())
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if !self.1 {
            drop(fs::remove_dir_all(&self.0));
        }
    }
}
