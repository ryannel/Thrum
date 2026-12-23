//! Compile a game-only save without Cargo.
//!
//! Cargo spends most of a second deciding that nothing but the game changed, and several while
//! other builds run. The save already says so. During each Cargo build a wrapper keeps the exact
//! compiler command Cargo gave the game's own crate. While everything else that Cargo looks at
//! stays the same, a save runs that command again.
//!
//! The command's output goes to a folder of the tool's own. Cargo's files keep describing Cargo's
//! last build, so the next one still sees every save made in between.

use std::{
    ffi::{OsStr, OsString},
    fs,
    io::{BufRead as _, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{Result, engine, rules::Cargo, source};

/// Stands between Cargo and the compiler. See the script for its three jobs.
const WRAPPER: &str = include_str!("../support/compiler-wrapper.sh");

/// Give a Cargo command the wrapper, which keeps the game's compiler commands in `kept`.
pub(crate) fn capture(
    cargo: &Cargo<'_>,
    build: &mut Command,
    folder: &Path,
    engine_library: bool,
) -> Result<()> {
    if !cfg!(unix) {
        return Ok(());
    }
    // macOS scans a new script before it first runs, for seconds when the computer is busy. One
    // script serves every game.
    let shared = engine::shared_folder(cargo).and_then(|folder| wrapper(&folder).ok());
    let wrapper = shared.map_or_else(|| wrapper(folder), Ok)?;
    build
        .env("RUSTC_WRAPPER", &wrapper)
        .env("THRUM_KEEP_COMMANDS", commands(folder)?);
    match cargo.engine.wrapper(cargo.directory) {
        Some(own) => build.env("THRUM_NEXT_WRAPPER", own),
        None => build.env_remove("THRUM_NEXT_WRAPPER"),
    };
    if engine_library {
        build.env("THRUM_ENGINE_LIBRARY", "1");
    } else {
        build.env_remove("THRUM_ENGINE_LIBRARY");
    }
    Ok(())
}

/// Write the script in `folder`, unless it is there.
fn wrapper(folder: &Path) -> std::io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let version = format!("{:x}", Sha256::digest(WRAPPER));
    let wrapper = folder.join(format!("compiler-wrapper-{}.sh", &version[..12]));
    if fs::read_to_string(&wrapper).ok().as_deref() != Some(WRAPPER) {
        // Two commands can start together. Neither may run half a script.
        let staged = wrapper.with_extension(std::process::id().to_string());
        fs::write(&staged, WRAPPER)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
        }
        fs::rename(staged, &wrapper)?;
    }
    Ok(wrapper)
}

fn commands(folder: &Path) -> std::io::Result<PathBuf> {
    let commands = folder.join("compiler-commands");
    fs::create_dir_all(&commands)?;
    Ok(commands)
}

/// One compiler command as Cargo ran it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kept {
    /// The file it is kept in: the crate's name and Cargo's hash.
    name: String,
    folder: PathBuf,
    environment: Vec<(OsString, OsString)>,
    /// The compiler, or Clippy and the compiler it wraps, then the arguments.
    arguments: Vec<OsString>,
}

impl Kept {
    /// Read the command that made one of Cargo's artifacts, by the hash in its file name.
    pub(crate) fn read(folder: &Path, artifact: &Value) -> Option<Self> {
        let commands = commands(folder).ok()?;
        let files = artifact["filenames"].as_array()?;
        files.iter().filter_map(Value::as_str).find_map(|file| {
            let file = Path::new(file);
            let name = file.file_stem()?.to_str()?;
            let name = name.strip_prefix("lib").unwrap_or(name);
            let kept = Self::load(&commands, name)?;
            // A game folder that moved keeps commands about its old place.
            let output = kept.option("--out-dir")?;
            (file.parent() == Some(Path::new(output)) && kept.folder.is_dir()).then_some(kept)
        })
    }

    /// Read the commands Cargo has given for the package in `project` since `started`. A build that
    /// refused the source reports no artifacts to find them by.
    pub(crate) fn since(folder: &Path, project: &Path, started: SystemTime) -> Vec<Self> {
        let commands = folder.join("compiler-commands");
        let entries = fs::read_dir(&commands).into_iter().flatten().flatten();
        entries
            .filter(|entry| {
                let modified = entry.metadata().and_then(|data| data.modified());
                modified.is_ok_and(|modified| modified >= started)
            })
            .filter_map(|entry| Self::load(&commands, entry.file_name().to_str()?))
            .filter(|kept| kept.compiles(project))
            .collect()
    }

    fn load(commands: &Path, name: &str) -> Option<Self> {
        Self::parse(name, &fs::read(commands.join(name)).ok()?)
    }

    /// Whether this compiles the package in `project`, and not the one a folder was copied from.
    fn compiles(&self, project: &Path) -> bool {
        let same = |folder: &Path| folder.canonicalize().ok();
        same(project).is_some_and(|project| same(&self.folder) == Some(project))
    }

    /// Whether this compiles a library's tests rather than the library.
    pub(crate) fn tests(&self) -> bool {
        self.arguments.iter().any(|argument| argument == "--test")
    }

    fn parse(name: &str, bytes: &[u8]) -> Option<Self> {
        let mut parts = bytes.split(|&byte| byte == 0).map(os);
        let folder = PathBuf::from(parts.next()?);
        let mut environment = Vec::new();
        for part in parts.by_ref() {
            if part.is_empty() {
                break;
            }
            let bytes = part.as_encoded_bytes();
            let equals = bytes.iter().position(|&byte| byte == b'=')?;
            environment.push((os(&bytes[..equals]), os(&bytes[equals + 1..])));
        }
        let mut arguments: Vec<_> = parts.collect();
        // The last argument also ends with the separator.
        (arguments.pop()?.is_empty() && !arguments.is_empty()).then_some(Self {
            name: name.to_owned(),
            folder,
            environment,
            arguments,
        })
    }

    /// What the command calls `library`, as `name=path`.
    pub(crate) fn dependency(&self, library: &str) -> Option<&OsStr> {
        let given = self.arguments.windows(2);
        given
            .filter(|pair| pair[0] == "--extern")
            .map(|pair| pair[1].as_os_str())
            .find(|value| value.to_string_lossy().split('=').next() == Some(library))
    }

    /// The value of an option given as two arguments.
    fn option(&self, name: &str) -> Option<&OsStr> {
        let at = self
            .arguments
            .iter()
            .position(|argument| argument == name)?;
        self.arguments.get(at + 1).map(OsString::as_os_str)
    }

    /// The same compilation, with its files in `output` and its messages as plain JSON.
    pub(crate) fn command(&self, output: &Path, options: &[&OsStr]) -> Command {
        let mut command = Command::new(&self.arguments[0]);
        command.current_dir(&self.folder);
        command.envs(self.environment.iter().map(|(name, value)| (name, value)));
        let mut arguments = self.arguments[1..].iter().peekable();
        while let Some(argument) = arguments.next() {
            let text = argument.to_string_lossy();
            if argument == "--out-dir" {
                arguments.next();
                command.arg("--out-dir").arg(output);
            } else if argument == "-C"
                && let Some(value) = arguments.next_if(|value| {
                    let value = value.to_string_lossy();
                    value.starts_with("incremental=") || value.starts_with("debuginfo=")
                })
            {
                // The caller chooses about symbols: a library placed in memory has no file for a
                // debugger to read them from. Cargo's incremental state stays Cargo's.
                if value.as_encoded_bytes().starts_with(b"incremental=") {
                    let mut own = value.clone();
                    own.push("-direct");
                    command.arg("-C").arg(own);
                }
            } else if text.starts_with("--json=") {
                // Cargo asks for colours and removes them again.
                command.arg("--json=artifacts,future-incompat,unused-externs-silent");
            } else if text.starts_with("--emit=dep-info,") {
                command.arg(text.replacen("dep-info,", "", 1));
            } else {
                command.arg(argument);
            }
        }
        command.args(options);
        command
    }
}

#[cfg(unix)]
fn os(bytes: &[u8]) -> OsString {
    use std::os::unix::ffi::OsStrExt as _;
    OsStr::from_bytes(bytes).to_owned()
}

#[cfg(not(unix))]
fn os(bytes: &[u8]) -> OsString {
    String::from_utf8_lossy(bytes).into_owned().into()
}

/// The compiler's answer in the form Cargo gives its messages.
pub(crate) struct Answer {
    pub(crate) success: bool,
    pub(crate) messages: Vec<Value>,
    /// Anything the compiler said outside its messages, such as an internal error.
    pub(crate) text: String,
}

/// Run a compiler and collect its messages. `written` hears of each output file once it is whole,
/// which for a library's metadata is long before the compiler finishes.
pub(crate) fn run(
    command: &mut Command,
    mut written: impl FnMut(&Path) -> std::io::Result<()>,
) -> std::io::Result<Answer> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut answer = Answer {
        success: false,
        messages: Vec::new(),
        text: String::new(),
    };
    let mut heard = Ok(());
    let output = child.stderr.take().expect("a piped compiler");
    for line in BufReader::new(output).split(b'\n') {
        let line = line?;
        match serde_json::from_slice::<Value>(&line) {
            Ok(message) if message.get("level").is_some() => {
                answer
                    .messages
                    .push(json!({"reason": "compiler-message", "message": message}));
            }
            Ok(message) => {
                if let Some(file) = message["artifact"].as_str()
                    && heard.is_ok()
                {
                    heard = written(Path::new(file));
                }
            }
            Err(_) => {
                answer.text.push_str(&String::from_utf8_lossy(&line));
                answer.text.push('\n');
            }
        }
    }
    answer.success = child.wait()?.success();
    heard.map(|()| answer)
}

impl Answer {
    pub(crate) fn rendered(&self) -> String {
        let rendered: String = self
            .messages
            .iter()
            .filter_map(|message| message["message"]["rendered"].as_str())
            .collect();
        if rendered.is_empty() {
            self.text.clone()
        } else {
            rendered
        }
    }

    /// Whether the compiler refused the source, rather than failing at its own work or finding a
    /// library it cannot read. Only the first is worth showing at once: Cargo may still build a
    /// game after the others.
    pub(crate) fn refused(&self) -> bool {
        const UNREADABLE_LIBRARY: [&str; 6] =
            ["E0460", "E0461", "E0462", "E0463", "E0514", "E0786"];
        let mut refused = false;
        for message in self.messages.iter().map(|message| &message["message"]) {
            let code = message["code"]["code"].as_str();
            if code.is_some_and(|code| UNREADABLE_LIBRARY.contains(&code)) {
                return false;
            }
            refused |= message["spans"].as_array().is_some_and(|it| !it.is_empty());
        }
        !self.success && refused
    }
}

/// Everything besides a save's own source that a kept command depends on.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Inputs(String);

impl Inputs {
    /// `fixed` is what the caller knows must not change. To it this adds this tool, the compiler,
    /// the person's choices for a build in `directory`, and the sources of any package that is
    /// neither the game's nor pinned by a version or a revision, such as an engine checkout, whose
    /// edits nothing else reports.
    pub(crate) fn read(cargo: &Cargo<'_>, directory: &Path, fixed: &[&[u8]]) -> Result<Self> {
        let mut hash = Sha256::new();
        for part in fixed {
            hash.update(part.len().to_le_bytes());
            hash.update(part);
        }
        hash.update(source::REVISION);
        hash.update(WRAPPER);
        hash.update(engine::compiler_identity(cargo));
        hash.update(cargo.engine.choices(directory));
        let rules = cargo.rules_package()?.map(|(_, package)| &package["id"]);
        for package in cargo.metadata["packages"].as_array().into_iter().flatten() {
            if !package["source"].is_null()
                || package["id"] == cargo.game["id"]
                || Some(&package["id"]) == rules
            {
                continue;
            }
            let manifest = package["manifest_path"].as_str().map(Path::new);
            if let Some(folder) = manifest.and_then(Path::parent) {
                stamps(folder, &mut hash)?;
            }
        }
        Ok(Self(format!("{:x}", hash.finalize())))
    }
}

fn stamps(folder: &Path, hash: &mut Sha256) -> Result<()> {
    let mut entries = fs::read_dir(folder)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let (name, path) = (entry.file_name(), entry.path());
        if name.as_encoded_bytes().starts_with(b".") || name == "target" {
            continue;
        }
        let data = entry.metadata()?;
        hash.update(path.as_os_str().as_encoded_bytes());
        hash.update([0]);
        if data.is_dir() {
            stamps(&path, hash)?;
        } else {
            let modified = data.modified()?.duration_since(SystemTime::UNIX_EPOCH);
            hash.update(modified.unwrap_or_default().as_nanos().to_le_bytes());
            hash.update(data.len().to_le_bytes());
        }
    }
    Ok(())
}

/// Keep the names of `commands` in `project`, for the next process that finds the same inputs.
pub(crate) fn remember(project: &Path, inputs: &Inputs, commands: &[Kept]) -> std::io::Result<()> {
    let mut text = inputs.0.clone();
    for command in commands {
        text.push('\n');
        text.push_str(&command.name);
    }
    let staged = project.join(format!("{REMEMBERED}.{}", std::process::id()));
    fs::write(&staged, text)?;
    fs::rename(staged, project.join(REMEMBERED))
}

/// The commands kept in `folder` that `remember` named for these inputs, if they are all there.
pub(crate) fn recall(project: &Path, folder: &Path, inputs: &Inputs) -> Option<Vec<Kept>> {
    let text = fs::read_to_string(project.join(REMEMBERED)).ok()?;
    let mut lines = text.lines();
    if lines.next()? != inputs.0 {
        return None;
    }
    let commands = folder.join("compiler-commands");
    lines
        .map(|name| Kept::load(&commands, name).filter(|kept| kept.compiles(project)))
        .collect()
}

const REMEMBERED: &str = "kept-commands";

/// Whether Cargo might do more for this game than compile its library: a build script can read any
/// file, and only Cargo knows when to run it again.
pub(crate) fn needs_cargo(cargo: &Cargo<'_>) -> bool {
    // Cargo finds a new `build.rs` by itself, which leaves the graph this command read out of date.
    cargo.directory.join("build.rs").is_file()
        || cargo.game["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|target| crate::rules::has_kind(target, "custom-build"))
}

/// What a caller kept from its last Cargo build, for as long as this process runs. A process
/// serves one game, as the Cargo graph's own cache assumes.
pub(crate) struct Memory<T>(Mutex<Option<(PathBuf, Inputs, T)>>);

impl<T: Clone> Memory<T> {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(None))
    }

    pub(crate) fn recall(&self, folder: &Path, inputs: &Inputs) -> Option<T> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (place, known, value) = kept.as_ref()?;
        (place == folder && known == inputs).then(|| value.clone())
    }

    pub(crate) fn keep(&self, folder: &Path, inputs: Inputs, value: Option<T>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) =
            value.map(|value| (folder.to_owned(), inputs, value));
    }
}

#[cfg(test)]
mod tests;
