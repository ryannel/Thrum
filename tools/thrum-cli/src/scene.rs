//! An engine scene: a package that draws through `thrum-app` without the game SDK, such as the
//! engine's own `examples/water`. `thrum mcp` lists, builds, starts and stops one as it does a game.
//!
//! A scene runs off-screen from the build `./dev scene` makes, with its assets cooked into the same
//! store, and answers over the link that the `dev-link` feature of `thrum-app` adds.

use std::{
    collections::VecDeque,
    fs,
    io::{BufRead as _, BufReader, Write as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use thrum_cook::{CookConfig, CookReport, Cooker, Durability, Quality};

use crate::{
    ProcessEnvironment, Result, prepared_path,
    refusal::Refusal,
    rules::{self, probe, text},
    stages,
    tools_page::{Browser, Server},
};

const SHELL: &str = "thrum-app";
/// How long a built scene may take to prepare its device and connect.
const ATTACH: Duration = Duration::from_secs(60);
/// Lines of a scene's own words kept for the message that says why it ended.
const LAST_WORDS: usize = 12;
/// The cooked store a scene reads. A caller may name one that was cooked elsewhere.
const STORE: &str = "THRUM_ASSET_STORE";

/// A workspace package that is an engine scene.
#[derive(Debug)]
pub(crate) struct Package {
    pub(crate) name: String,
    binary: String,
    folder: PathBuf,
    workspace: PathBuf,
    target: PathBuf,
}

/// Every engine scene of the workspace that holds `directory`.
pub(crate) fn all(directory: &Path) -> Result<Vec<Package>> {
    let mut manifest = directory.join("Cargo.toml");
    while !manifest.is_file() {
        let above = manifest
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| Refusal::new("no-game", "no Cargo workspace holds this folder"))?;
        manifest = above.join("Cargo.toml");
    }
    let output = Command::new("cargo")
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .arg("--manifest-path")
        .arg(&manifest)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()
            .into());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    scenes(&metadata)
}

/// The packages of `metadata` that are scenes: they use the engine's shell and not the SDK, build one
/// program and have a folder of assets.
fn scenes(metadata: &Value) -> Result<Vec<Package>> {
    let workspace = PathBuf::from(text(metadata, "workspace_root")?);
    let target = PathBuf::from(text(metadata, "target_directory")?);
    let mut found = Vec::new();
    for package in metadata["packages"].as_array().into_iter().flatten() {
        let uses = |name: &dyn Fn(&Value) -> bool| {
            package["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|dependency| dependency["kind"].is_null() && name(&dependency["name"]))
        };
        let programs: Vec<_> = package["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|target| {
                target["kind"]
                    .as_array()
                    .is_some_and(|kinds| kinds.iter().any(|kind| kind == "bin"))
            })
            .collect();
        let folder = Path::new(text(package, "manifest_path")?)
            .parent()
            .ok_or("Cargo gave a manifest without a folder")?
            .to_owned();
        if let [program] = programs.as_slice()
            && uses(&|name| name == SHELL)
            && !uses(&crate::source::is_sdk)
            && folder.join("assets").is_dir()
        {
            found.push(Package {
                name: text(package, "name")?.to_owned(),
                binary: text(program, "name")?.to_owned(),
                folder,
                workspace: workspace.clone(),
                target: target.clone(),
            });
        }
    }
    found.sort_by(|left, right| left.folder.cmp(&right.folder));
    Ok(found)
}

/// The scene to start: the one in `folder` under `directory`, or in `directory` itself. `None` when
/// no folder is named and `directory` holds a game.
pub(crate) fn chosen(directory: &Path, folder: Option<&str>) -> Result<Option<Package>> {
    let Some(folder) = folder else {
        // A game's own start asks Cargo about its dependencies. This only has to tell the two apart.
        let manifest = fs::read_to_string(directory.join("Cargo.toml")).unwrap_or_default();
        if !manifest.contains(SHELL) {
            return Ok(None);
        }
        let here = directory.canonicalize()?;
        return Ok(all(directory)?.into_iter().find(|scene| {
            scene
                .folder
                .canonicalize()
                .is_ok_and(|folder| folder == here)
        }));
    };
    let scenes = all(directory)?;
    let named = directory.join(folder).canonicalize().ok();
    let known: Vec<String> = scenes.iter().map(Package::path).collect();
    if let Some(scene) = scenes.into_iter().find(|scene| {
        scene.name == folder || scene.path() == folder || named == scene.folder.canonicalize().ok()
    }) {
        return Ok(Some(scene));
    }
    let near = crate::refusal::nearest(folder, known.iter().map(String::as_str), 5);
    let near: Vec<String> = if near.is_empty() {
        known.clone()
    } else {
        near.into_iter().map(str::to_owned).collect()
    };
    Err(Refusal::new(
        "unknown-name",
        format!(
            "there is no engine scene in `{folder}`. The nearest are {}",
            near.join(", ")
        ),
    )
    .with("nearest", near)
    .into())
}

impl Package {
    /// The scene's folder as `./dev scene` takes it.
    fn path(&self) -> String {
        self.folder
            .strip_prefix(&self.workspace)
            .unwrap_or(&self.folder)
            .display()
            .to_string()
    }

    pub(crate) fn listed(&self) -> Value {
        let readme = self.folder.join("README.md");
        json!({
            "scene": self.name,
            "folder": self.path(),
            "readme": readme.is_file().then(|| readme.display().to_string()),
        })
    }

    fn cargo(&self, subcommand: &str, environment: &ProcessEnvironment) -> Command {
        let compiler = rules::compiler(environment.rustc.clone());
        let path = prepared_path(&compiler, environment.path.as_ref());
        let beside = path
            .as_ref()
            .and_then(|path| std::env::split_paths(path).next())
            .map(|folder| folder.join("cargo"))
            .filter(|cargo| cargo.is_file());
        let mut cargo = Command::new(beside.unwrap_or_else(|| "cargo".into()));
        cargo
            .current_dir(&self.workspace)
            .env("RUSTC", &compiler)
            .args([subcommand, "--config", "build.incremental=true"])
            .args(["--locked", "--release", "--message-format=json"])
            .args(["--package", &self.name, "--bin", &self.binary])
            .args(["--features", "thrum-app/dev-link"]);
        if let Some(path) = path {
            cargo.env("PATH", path);
        }
        cargo
    }

    /// Run Cargo for its messages, and refuse a failed build with each error's file and line.
    fn messages(&self, subcommand: &str, environment: &ProcessEnvironment) -> Result<Vec<Value>> {
        probe::messages_or(
            &mut self.cargo(subcommand, environment),
            |messages, rendered| {
                let findings = rules::compiler_findings(messages, |name| {
                    Some(self.workspace.join(name)).filter(|file| file.is_file())
                });
                if findings.is_empty() {
                    return rendered.into();
                }
                json!({"success": false, "findings": findings, "rendered": rendered})
                    .to_string()
                    .into()
            },
        )
    }

    /// Check that the scene compiles, without starting it.
    pub(crate) fn check(&self, environment: &ProcessEnvironment) -> Result<Value> {
        self.messages("check", environment)?;
        Ok(json!({"success": true, "scene": self.name, "folder": self.path(), "findings": []}))
    }

    /// Build the scene, cook its assets, start it off-screen and wait until it connects.
    pub(crate) fn start(
        &self,
        options: Option<&Value>,
        environment: &ProcessEnvironment,
    ) -> Result<Scene> {
        let options = launch_options(options)?;
        let messages = stages::time("build_ms", || self.messages("build", environment))?;
        let program = messages
            .iter()
            .rev()
            .filter(|message| message["target"]["name"] == self.binary.as_str())
            .find_map(|message| message["executable"].as_str())
            .ok_or("Cargo did not name the scene's program")?;
        let output = self.target.join("scenes").join(&self.name);
        let cooked = options.iter().find(|(name, _)| name == STORE);
        let assets = match cooked {
            Some((_, store)) => Assets::cooked(self.workspace.join(store))?,
            None => stages::time("cook_ms", || Assets::cook(&self.folder, &output))?,
        };
        let tools = Server::start(
            &output,
            false,
            &Browser {
                unattended: true,
                ..Browser::default()
            },
        )?;
        let mut launch = Command::new(program);
        launch
            .current_dir(&self.workspace)
            .env("THRUM_BACKGROUND", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        // What `./dev scene` sets, unless the options name another.
        let name = self.folder.file_name().unwrap_or_default();
        let parameters = format!("{}.params.json", name.to_string_lossy());
        for (variable, file) in [
            ("THRUM_PARAMS", parameters.as_str()),
            ("THRUM_MATERIAL", "material.wgsl"),
        ] {
            let file = self.folder.join(file);
            if file.is_file() {
                launch.env(variable, file);
            }
        }
        launch.envs(options);
        launch.env(STORE, &assets.store);
        tools
            .link
            .as_ref()
            .ok_or("the tools have no link to offer")?
            .attach(&mut launch)?;
        let child = launch.spawn()?;
        let mut scene = Scene {
            program: Program::watched(child)?,
            tools,
            assets,
            name: self.name.clone(),
            folder: self.path(),
        };
        stages::time("prepare_ms", || scene.wait_for_link())?;
        Ok(scene)
    }
}

/// The launch options a call names, which are the scene's own environment variables.
fn launch_options(options: Option<&Value>) -> Result<Vec<(String, String)>> {
    let mut chosen = Vec::new();
    for (name, value) in options.and_then(Value::as_object).into_iter().flatten() {
        let refuse = |problem: &str| {
            Refusal::new(
                "invalid-arguments",
                format!("start: `options.{name}` {problem}"),
            )
            .with("tool", "start")
            .with("field", format!("options.{name}"))
        };
        if !name.starts_with("THRUM_") {
            return Err(refuse("is not a scene's option. Their names start with THRUM_").into());
        }
        if name == crate::dev_link::ADDRESS_VARIABLE {
            return Err(refuse("is set by this tool").into());
        }
        let value = match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            _ => return Err(refuse("must be text or a number").into()),
        };
        chosen.push((name.clone(), value));
    }
    Ok(chosen)
}

/// A scene this tool started. Dropping it stops the scene.
pub(crate) struct Scene {
    program: Program,
    pub(crate) tools: Server,
    assets: Assets,
    pub(crate) name: String,
    pub(crate) folder: String,
}

impl Scene {
    fn wait_for_link(&mut self) -> Result<()> {
        let started = Instant::now();
        while !self.tools.bridge.ready() {
            if let Some(why) = self.ended()? {
                return Err(why.into());
            }
            if started.elapsed() > ATTACH {
                return Err(Refusal::new("no-answer", "the scene did not connect").into());
            }
            thread::sleep(Duration::from_millis(12));
        }
        Ok(())
    }

    /// Why the scene is no longer running, in its own last words.
    pub(crate) fn ended(&mut self) -> std::io::Result<Option<Refusal>> {
        let Some(status) = self.program.child.try_wait()? else {
            return Ok(None);
        };
        let words = self.program.last_words();
        let told = words.last().cloned().unwrap_or_default();
        Ok(Some(
            Refusal::new(
                "no-answer",
                format!("the scene exited: {status}. {told}").trim_end(),
            )
            .with("output", words),
        ))
    }

    /// What went wrong with assets cooked since the last call.
    pub(crate) fn asset_errors(&self) -> Vec<String> {
        std::mem::take(
            &mut *self
                .assets
                .errors
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }
}

/// The scene's process, whose standard error is passed on and its end remembered.
struct Program {
    child: Child,
    words: Arc<Mutex<VecDeque<String>>>,
    reader: Option<JoinHandle<()>>,
}

impl Program {
    fn watched(mut child: Child) -> Result<Self> {
        let words = Arc::new(Mutex::new(VecDeque::new()));
        let errors = child
            .stderr
            .take()
            .ok_or("the scene has no standard error")?;
        let heard = Arc::clone(&words);
        let reader = thread::Builder::new()
            .name("scene messages".into())
            .spawn(move || {
                for line in BufReader::new(errors)
                    .lines()
                    .map_while(std::io::Result::ok)
                {
                    let _passed_on = writeln!(std::io::stderr().lock(), "{line}");
                    let mut words = heard.lock().unwrap_or_else(PoisonError::into_inner);
                    if words.len() == LAST_WORDS {
                        words.pop_front();
                    }
                    words.push_back(line);
                }
            })?;
        Ok(Self {
            child,
            words,
            reader: Some(reader),
        })
    }

    /// What an ended program said last.
    fn last_words(&mut self) -> Vec<String> {
        if let Some(reader) = self.reader.take() {
            drop(reader.join());
        }
        let words = self.words.lock().unwrap_or_else(PoisonError::into_inner);
        words.iter().cloned().collect()
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _stopped = self.child.kill();
        let _waited = self.child.wait();
    }
}

/// The scene's cooked store, kept up to date with its sources.
struct Assets {
    store: PathBuf,
    errors: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    watcher: Option<JoinHandle<()>>,
}

impl Assets {
    /// A store cooked elsewhere, which nothing here cooks again.
    fn cooked(store: PathBuf) -> Result<Self> {
        if !store.is_dir() {
            let message = format!("start: there is no cooked store at {}", store.display());
            return Err(Refusal::new("invalid-arguments", message)
                .with("field", format!("options.{STORE}"))
                .into());
        }
        Ok(Self {
            store,
            errors: Arc::default(),
            stop: Arc::default(),
            watcher: None,
        })
    }

    fn cook(folder: &Path, output: &Path) -> Result<Self> {
        let source = folder.join("assets");
        let store = output.join("store");
        fs::create_dir_all(output)?;
        let mut cooker = Cooker::open(CookConfig {
            source: source.clone(),
            store: store.clone(),
            profiles: thrum_asset::Profile::ALL.to_vec(),
            quality: Quality::Fast,
            durability: Durability::Process,
        })?;
        let failed = failures(&cooker.cook_all()?);
        if !failed.is_empty() {
            return Err(failed.join("\n").into());
        }
        let errors = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let watcher = thread::Builder::new().name("scene assets".into()).spawn({
            let errors = Arc::clone(&errors);
            let stop = Arc::clone(&stop);
            move || {
                let keep = |new: Vec<String>| {
                    let mut errors = errors.lock().unwrap_or_else(PoisonError::into_inner);
                    errors.extend(new);
                };
                let watched = thrum_cook::watch(&mut cooker, &source, &stop, |event| {
                    keep(match &event.report {
                        Ok(report) => failures(report),
                        Err(error) => vec![error.to_string()],
                    });
                });
                if let Err(error) = watched {
                    keep(vec![format!("saved assets are no longer cooked: {error}")]);
                }
            }
        })?;
        Ok(Self {
            store,
            errors,
            stop,
            watcher: Some(watcher),
        })
    }
}

fn failures(report: &CookReport) -> Vec<String> {
    let failed = report.failed.iter();
    failed
        .map(|(asset, reason)| format!("asset {asset}: {reason}"))
        .collect()
}

impl Drop for Assets {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(watcher) = self.watcher.take() {
            drop(watcher.join());
        }
    }
}

#[cfg(test)]
mod tests;
