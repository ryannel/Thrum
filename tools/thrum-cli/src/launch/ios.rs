use crate::fs::{self, Run as _};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

use crate::{
    Result,
    args::GameCommand,
    catalog,
    engine::{Set, Stage},
    own::Turn,
    refusal::Refusal,
    rules::{Cargo, has_kind, probe::messages, text},
    source, tools_page,
};

use super::{Edits, Session};

const IOS_MAIN_SWIFT: &str = include_str!("../../support/ios-main.swift");
const MIN_IOS: &str = "18.0";

#[derive(Default)]
pub(crate) struct IosEnvironment {
    pub(crate) device: Option<String>,
    pub(crate) witness: Option<std::ffi::OsString>,
    pub(crate) touch_script: Option<std::ffi::OsString>,
    pub(crate) sound_tap: Vec<String>,
}

pub(crate) fn prerequisites(compiler: &OsStr) -> Result<()> {
    let target = Command::new(compiler)
        .args([
            "--print",
            "target-libdir",
            "--target",
            "aarch64-apple-ios-sim",
        ])
        .run_and_read()?;
    let library = String::from_utf8_lossy(&target.stdout);
    if !target.status.success() || !Path::new(library.trim()).is_dir() {
        return Err(Refusal::new(
            "missing-tool",
            "missing the aarch64-apple-ios-sim Rust target. Install it with rustup target add aarch64-apple-ios-sim",
        )
        .into());
    }
    let sdk = Command::new("xcrun")
        .args(["--sdk", "iphonesimulator", "--show-sdk-path"])
        .run_and_read()?;
    if !sdk.status.success() || String::from_utf8_lossy(&sdk.stdout).trim().is_empty() {
        return Err(Refusal::new(
            "missing-tool",
            "missing Xcode iOS Simulator SDK. Install Xcode and select it with xcode-select",
        )
        .into());
    }
    Ok(())
}

pub(super) fn build_app(
    cargo: &Cargo<'_>,
    digest: &str,
    work: &Path,
    dev: bool,
) -> Result<(PathBuf, String)> {
    let target = cargo.game["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|target| has_kind(target, "lib") || has_kind(target, "rlib"))
        .ok_or("the game must declare a library target (src/lib.rs with pub fn game() -> Game) to run on iOS")?;
    let lib_name = text(target, "name")?.replace('-', "_");
    let pkg_name = text(cargo.game, "name")?;

    let _turn = turn(cargo, &IosBuild::RUN)?;
    let (rlib, links) = build_ios_rlib(cargo, pkg_name, digest, dev, &IosBuild::RUN)?;
    fs::create_dir_all(work)?;
    let staticlib = link_ios_staticlib(cargo, &lib_name, &rlib, &links, work, &IosBuild::RUN)?;
    package_ios_app(pkg_name, &staticlib, work)
}

/// One iPhone build of the game's library: the simulator's for `thrum run --ios`, and each slice of
/// an export, built as a release with no path to this machine's store.
pub(crate) struct IosBuild<'a> {
    pub(crate) target: &'a str,
    pub(crate) export: Option<&'a [String]>,
}

impl IosBuild<'_> {
    const RUN: IosBuild<'static> = IosBuild {
        target: "aarch64-apple-ios-sim",
        export: None,
    };
}

/// Wait for the folder this build writes its library into, which the link after it reads.
fn turn(cargo: &Cargo<'_>, build: &IosBuild<'_>) -> Result<Turn> {
    let folder = Path::new(text(cargo.metadata, "target_directory")?);
    Turn::wait(&folder.join(build.target))
}

/// The game's library linked with its start function, as a static library for one iPhone target.
pub(crate) fn export_staticlib(
    cargo: &Cargo<'_>,
    digest: &str,
    work: &Path,
    build: &IosBuild<'_>,
) -> Result<PathBuf> {
    let target = cargo.game["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|target| has_kind(target, "lib") || has_kind(target, "rlib"))
        .ok_or("the game must declare a library target (src/lib.rs with pub fn game() -> Game) to export for the iPhone")?;
    let lib_name = text(target, "name")?.replace('-', "_");
    let _turn = turn(cargo, build)?;
    let (rlib, links) = build_ios_rlib(cargo, text(cargo.game, "name")?, digest, false, build)?;
    fs::create_dir_all(work)?;
    link_ios_staticlib(cargo, &lib_name, &rlib, &links, work, build)
}

/// The iPhone shell's Swift entry point, which an exported Xcode project compiles.
pub(crate) const MAIN_SWIFT: &str = IOS_MAIN_SWIFT;
/// The oldest iOS a game runs on.
pub(crate) const MINIMUM_IOS: &str = MIN_IOS;

/// The C compiler's form of an export's path remaps. A static library is not linked until Xcode
/// links the app, so C objects built with debugging records (ring's, in the transport, always are on
/// Apple targets) would otherwise carry this Mac's folders. Stripping the finished archive instead
/// is wrong: Apple's `strip` drops the `.llvm.` suffixes that keep LLVM's per-unit copies of a
/// function apart, and Xcode's link then binds calls to a copy with another calling convention.
fn c_remaps(remaps: &[String]) -> String {
    remaps
        .iter()
        .filter_map(|flag| flag.strip_prefix("--remap-path-prefix="))
        .map(|pair| format!("-ffile-prefix-map={pair}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn build_ios_rlib(
    cargo: &Cargo<'_>,
    pkg_name: &str,
    digest: &str,
    dev: bool,
    variant: &IosBuild<'_>,
) -> Result<(PathBuf, std::collections::BTreeSet<String>)> {
    let mut build = cargo.command("build");
    if let Some(remaps) = variant.export {
        cargo.assets.apply_export(&mut build);
        build
            .arg("--release")
            .env("CARGO_ENCODED_RUSTFLAGS", remaps.join("\x1f"))
            .env("CARGO_PROFILE_RELEASE_STRIP", "debuginfo")
            .env("CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_STRIP", "none")
            .env(
                format!("CFLAGS_{}", variant.target.replace('-', "_")),
                c_remaps(remaps),
            );
    } else {
        cargo.assets.apply(&mut build);
    }
    build
        .args([
            "--locked",
            "-p",
            pkg_name,
            "--lib",
            "--target",
            variant.target,
            "--message-format=json",
        ])
        .env("IPHONEOS_DEPLOYMENT_TARGET", MIN_IOS)
        .env("THRUM_CHECKED_RULES_DIGEST", digest);
    let stage = if variant.export.is_some() {
        Stage::Shipping
    } else {
        Stage::Making
    };
    let set = cargo.use_engine(&mut build, Some(variant.target), stage)?;
    if dev && set.is_none() {
        build.args(["--features", &source::dev_feature(cargo.game)?]);
    }
    let content: BTreeMap<_, _> = catalog::files(&cargo.directory.join("assets/content"))?
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "ron"))
        .map(|path| -> Result<_> {
            let relative = path
                .strip_prefix(cargo.directory)?
                .to_str()
                .ok_or("non-UTF-8 content path")?
                .replace(std::path::MAIN_SEPARATOR, "/");
            Ok((relative, fs::read_to_string(path)?))
        })
        .collect::<Result<_>>()?;
    build.env("THRUM_SDK_CONTENT_JSON", serde_json::to_string(&content)?);

    let artifacts = messages(&mut build)?;
    let mut links = std::collections::BTreeSet::new();
    links.extend(set.iter().flat_map(Set::searches));
    let mut rlib = None;
    for artifact in &artifacts {
        if artifact["reason"] == "build-script-executed" {
            for linked in artifact["linked_paths"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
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
            .filter_map(serde_json::Value::as_str)
        {
            let path = Path::new(file);
            if let Some(parent) = path.parent() {
                links.insert(format!("dependency={}", parent.display()));
            }
            if rlib.is_none()
                && artifact["package_id"] == cargo.game["id"]
                && (has_kind(&artifact["target"], "lib") || has_kind(&artifact["target"], "rlib"))
                && path.extension().is_some_and(|ext| ext == "rlib")
            {
                rlib = Some(path.to_owned());
            }
        }
    }
    let rlib = rlib.ok_or("Cargo did not emit an .rlib for the iOS simulator build")?;
    Ok((rlib, links))
}

fn link_ios_staticlib(
    cargo: &Cargo<'_>,
    lib_name: &str,
    rlib: &Path,
    links: &std::collections::BTreeSet<String>,
    work: &Path,
    variant: &IosBuild<'_>,
) -> Result<PathBuf> {
    let shim_rs = work.join("ios_shim.rs");
    fs::write(
        &shim_rs,
        format!(
            "#[unsafe(no_mangle)]\npub extern \"C\" fn thrum_mobile_start() {{\n    if let Err(error) = {lib_name}::game().run() {{\n        eprintln!(\"thrum iOS launch failed: {{error}}\");\n    }}\n}}\n"
        ),
    )?;
    let staticlib = work.join("libthrum_ios_game.a");
    let mut rustc = Command::new(&cargo.compiler);
    rustc
        .args([
            "--crate-name",
            "thrum_ios_game",
            "--crate-type",
            "staticlib",
            "--edition",
            "2024",
            "--target",
            variant.target,
            "--extern",
        ])
        .arg(format!("{lib_name}={}", rlib.display()));
    if let Some(remaps) = variant.export {
        rustc.args(["-C", "opt-level=3", "-C", "strip=debuginfo"]);
        rustc.args(remaps);
    }
    for link in links {
        rustc.args(["-L", link]);
    }
    rustc
        .arg("-o")
        .arg(&staticlib)
        .arg(&shim_rs)
        .env("IPHONEOS_DEPLOYMENT_TARGET", MIN_IOS);
    let output = rustc.run_and_read()?;
    if !output.status.success() {
        return Err(format!(
            "failed to link iOS simulator static library:\n{}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(staticlib)
}

fn package_ios_app(pkg_name: &str, staticlib: &Path, work: &Path) -> Result<(PathBuf, String)> {
    let sdk_out = Command::new("xcrun")
        .args(["--sdk", "iphonesimulator", "--show-sdk-path"])
        .run_and_read()?;
    let sdk = String::from_utf8_lossy(&sdk_out.stdout).trim().to_owned();
    if !sdk_out.status.success() || sdk.is_empty() {
        return Err("could not locate iphonesimulator SDK".into());
    }

    let sanitized: String = pkg_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let bundle_id = format!("org.thrum.sdk.{sanitized}");
    let app = work.join("ThrumGame.app");
    let cache = work.join("module-cache");
    fs::create_dir_all(&app)?;
    fs::create_dir_all(&cache)?;

    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleDisplayName</key><string>{pkg_name}</string>
    <key>CFBundleExecutable</key><string>ThrumGame</string>
    <key>CFBundleIdentifier</key><string>{bundle_id}</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleName</key><string>ThrumGame</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>0.1</string>
    <key>CFBundleVersion</key><string>1</string>
    <key>LSRequiresIPhoneOS</key><true/>
    <key>MinimumOSVersion</key><string>{MIN_IOS}</string>
    <key>CADisableMinimumFrameDurationOnPhone</key><true/>
    <key>UIApplicationSceneManifest</key>
    <dict>
        <key>UIApplicationSupportsMultipleScenes</key><false/>
        <key>UISceneConfigurations</key>
        <dict>
            <key>UIWindowSceneSessionRoleApplication</key>
            <array>
                <dict>
                    <key>UISceneConfigurationName</key><string>Thrum Game</string>
                    <key>UISceneDelegateClassName</key><string>ThrumSceneDelegate</string>
                </dict>
            </array>
        </dict>
    </dict>
    <key>UILaunchScreen</key><dict/>
    <key>UIDeviceFamily</key><array><integer>1</integer><integer>2</integer></array>
    <key>UISupportedInterfaceOrientations</key>
    <array>
        <string>UIInterfaceOrientationPortrait</string>
        <string>UIInterfaceOrientationLandscapeLeft</string>
        <string>UIInterfaceOrientationLandscapeRight</string>
    </array>
</dict>
</plist>
"#
    );
    fs::write(app.join("Info.plist"), plist)?;
    let swift_main = work.join("main.swift");
    fs::write(&swift_main, IOS_MAIN_SWIFT)?;

    let swift_out = Command::new("xcrun")
        .args([
            "swiftc",
            "-target",
            &format!("arm64-apple-ios{MIN_IOS}-simulator"),
            "-sdk",
            &sdk,
            "-module-cache-path",
        ])
        .arg(&cache)
        .arg(&swift_main)
        .arg(staticlib)
        .args([
            "-framework",
            "UIKit",
            "-framework",
            "Foundation",
            "-framework",
            "CoreFoundation",
            "-framework",
            "CoreGraphics",
            "-framework",
            "QuartzCore",
            "-framework",
            "Metal",
            // The sound output: AUDIO's Apple unit and the app's audio session.
            "-framework",
            "AudioToolbox",
            "-framework",
            "AVFAudio",
            "-lobjc",
            "-o",
        ])
        .arg(app.join("ThrumGame"))
        .env("SDKROOT", &sdk)
        .env("CLANG_MODULE_CACHE_PATH", &cache)
        .env("SWIFT_MODULE_CACHE_PATH", &cache)
        .run_and_read()?;
    if !swift_out.status.success() {
        return Err(format!(
            "swiftc failed to link iOS simulator app:\n{}",
            String::from_utf8_lossy(&swift_out.stderr)
        )
        .into());
    }

    Ok((app, bundle_id))
}

fn simulator_device(preferred: Option<&str>) -> Result<String> {
    if let Some(udid) = preferred
        && !udid.trim().is_empty()
    {
        return Ok(udid.trim().to_owned());
    }
    let out = Command::new("xcrun")
        .args(["simctl", "list", "devices", "booted", "-j"])
        .run_and_read()?;
    if !out.status.success() {
        return Err("failed to query booted iOS simulators via simctl".into());
    }
    let parsed: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    if let Some(devices) = parsed["devices"].as_object() {
        for list in devices.values() {
            if let Some(arr) = list.as_array() {
                for device in arr {
                    if device["state"] == "Booted"
                        && device["name"]
                            .as_str()
                            .is_some_and(|n| n.contains("iPhone"))
                        && let Some(udid) = device["udid"].as_str()
                    {
                        return Ok(udid.to_owned());
                    }
                }
            }
        }
    }
    Err("no booted iPhone simulator found. Boot one in Simulator.app or via `xcrun simctl boot <udid>`".into())
}

fn install_and_launch(
    udid: &str,
    app: &Path,
    bundle_id: &str,
    cargo: &Cargo<'_>,
    command: &GameCommand,
    entry_out: &Path,
    entry_in: Option<&Path>,
    reload_handoff: Option<&Path>,
    link: Option<&crate::dev_link::Listener>,
    ios_env: &IosEnvironment,
) -> Result<()> {
    drop(
        Command::new("xcrun")
            .args(["simctl", "terminate", udid, bundle_id])
            .run_and_read(),
    );
    let install = Command::new("xcrun")
        .args(["simctl", "install", udid])
        .arg(app)
        .run_and_read()?;
    if !install.status.success() {
        return Err(format!(
            "simctl install failed: {}",
            String::from_utf8_lossy(&install.stderr)
        )
        .into());
    }

    let mut launch = Command::new("xcrun");
    launch.args(["simctl", "launch", udid, bundle_id]);
    launch.arg("--thrum-entry-out").arg(entry_out);
    let warning = warning_path(entry_out);
    drop(fs::remove_file(&warning));
    launch.arg("--thrum-warning-out").arg(&warning);
    if let Some(resume) = entry_in {
        launch.arg("--thrum-entry-in").arg(resume);
    }
    if let Some(handoff) = reload_handoff {
        launch.arg("--thrum-reload-handoff").arg(handoff);
    }
    if let Some(scene) = &command.scene {
        launch.arg("--thrum-scene").arg(scene);
    }
    if let Some(join) = &command.join {
        launch.arg("--thrum-join").arg(join);
    }
    if let Some(log) = &command.log {
        launch.arg("--thrum-log").arg(log);
    }
    if let Some(link) = link {
        launch
            .arg("--thrum-dev-link")
            .arg(link.address()?.to_string());
    }
    if let Some(witness) = &ios_env.witness {
        launch.arg("--thrum-ios-witness").arg(witness);
    }
    if let Some(script) = &ios_env.touch_script {
        launch.arg("--thrum-ios-touch-script").arg(script);
    }
    launch.args(&ios_env.sound_tap);
    let _ = cargo;
    let status = launch.run_and_read()?;
    if !status.status.success() {
        // Retry once on freshly booted simulator.
        let retry = launch.run_and_read()?;
        if !retry.status.success() {
            return Err(format!(
                "simctl launch failed: {}",
                String::from_utf8_lossy(&retry.stderr)
            )
            .into());
        }
    }
    Ok(())
}

pub(super) fn run(
    cargo: &Cargo<'_>,
    command: &GameCommand,
    output: &Path,
    digest: &str,
    dev: bool,
    browser: &tools_page::Browser,
    ios_env: &IosEnvironment,
) -> Result<()> {
    let session = Session::new(output)?;
    let build_dir = session.0.join("ios-0");
    let (app, bundle_id) = build_app(cargo, digest, &build_dir, dev)?;
    let watch = cargo.assets.watch(cargo.directory, cargo.legacy, false)?;
    let tools = dev
        .then(|| tools_page::Server::start(cargo.directory, false, browser))
        .transpose()?;
    let link = tools.as_ref().and_then(|server| server.link.as_ref());
    let udid = simulator_device(ios_env.device.as_deref())?;
    let entry = session.0.join("entry");
    install_and_launch(
        &udid, &app, &bundle_id, cargo, command, &entry, None, None, link, ios_env,
    )?;

    {
        let mut out = io::stdout().lock();
        writeln!(out, "THRUM_IOS_DEVICE={udid}")?;
        writeln!(out, "THRUM_IOS_BUNDLE={bundle_id}")?;
        if let Some(tools) = &tools {
            writeln!(out, "THRUM_TOOLS_URL={}/", tools.address)?;
        }
        out.flush()?;
    }

    let mut edits = Edits::new(cargo)?;
    let mut generation: u64 = 0;
    loop {
        if let Some(edition) = edits.ready(cargo, output, command, &watch, &session)? {
            match edition {
                Ok((rebuilt_app, assets)) => {
                    let handoff_path = tools
                        .as_ref()
                        .filter(|tools| tools.bridge.ready())
                        .and_then(|tools| {
                            tools
                                .bridge
                                .reload_request(
                                    serde_json::json!({"request": "take_reload_handoff"}),
                                    Duration::from_secs(5),
                                )
                                .ok()
                        })
                        .and_then(|reply| {
                            reply
                                .get("result")
                                .and_then(|r| r.get("handoff"))
                                .and_then(|h| h.as_str().map(str::to_owned))
                        })
                        .and_then(|json| {
                            let path = session.0.join(format!("handoff-{generation}.json"));
                            fs::write(&path, json).ok().map(|()| path)
                        });
                    let resume = session.0.join("resume");
                    let resume = if fs::copy(&entry, &resume).is_ok() {
                        Some(resume.as_path())
                    } else {
                        None
                    };
                    let rebuilt_cargo = Cargo {
                        assets: &assets,
                        ..cargo.clone()
                    };
                    install_and_launch(
                        &udid,
                        &rebuilt_app,
                        &bundle_id,
                        &rebuilt_cargo,
                        command,
                        &entry,
                        resume,
                        handoff_path.as_deref(),
                        link,
                        ios_env,
                    )?;
                    generation += 1;
                    let mut out = io::stdout().lock();
                    let _reported = writeln!(out, "THRUM_IOS_RELAUNCH={generation}");
                    drop(out.flush());
                }
                Err(error) => {
                    let _reported = writeln!(io::stderr().lock(), "{error}");
                }
            }
        }
        report_warning(&entry)?;
        thread::sleep(Duration::from_millis(100));
    }
}

/// Where the simulator app writes a scene-restart warning (`T0311`), beside
/// its scene entry record. The app's own stderr never reaches this tool.
fn warning_path(entry_out: &Path) -> PathBuf {
    entry_out.with_file_name("restart-warning")
}

/// Print a warning the relaunched app reported, once, as `thrum run` does on
/// Mac and web.
fn report_warning(entry: &Path) -> Result<()> {
    let path = warning_path(entry);
    if let Ok(text) = fs::read_to_string(&path) {
        fs::remove_file(&path)?;
        for line in text.lines().filter(|line| !line.is_empty()) {
            writeln!(io::stderr().lock(), "{line}")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn c_objects_take_the_exports_path_remaps_in_order() {
        let remaps = [
            "--remap-path-prefix=/Users/me=home".to_owned(),
            "--remap-path-prefix=/Users/me/.cargo=cargo".to_owned(),
        ];
        assert_eq!(
            super::c_remaps(&remaps),
            "-ffile-prefix-map=/Users/me=home -ffile-prefix-map=/Users/me/.cargo=cargo"
        );
    }
}
