//! The viewer: a game of the tool's own that is written and built once for each engine, and kept
//! with it. Every model has a folder there, with its files cooked beside a link to the program.

use std::{
    path::{Component, Path, PathBuf},
    process::Command,
};

use sha2::{Digest as _, Sha256};
use thrum_cook::Appraisal;

use crate::{
    Result,
    args::{GameCommand, Mode},
    fs::{self, File, Run as _},
    source, stages,
};

use super::Here;

/// The viewer's Cargo package.
const PACKAGE: &str = "model-view";
/// The model files that show what is solid, as the viewer names them.
const SHAPES: [&str; 2] = ["thrum-stands.glb", "thrum-moves.glb"];
/// How many models keep what was cooked of them.
const MOST: usize = 8;

/// The viewer's own files.
const FILES: [(&str, &str); 4] = [
    ("lib.rs", include_str!("../../templates/viewer/src/lib.rs")),
    (
        "rules.rs",
        include_str!("../../templates/viewer/src/rules.rs"),
    ),
    (
        "stage.rs",
        include_str!("../../templates/viewer/src/stage.rs"),
    ),
    (
        "subject.rs",
        include_str!("../../templates/viewer/src/subject.rs"),
    ),
];

/// The first characters of the hash of some words.
fn short_hash(words: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    for word in words {
        hash.update((word.len() as u64).to_le_bytes());
        hash.update(word);
    }
    let digest: [u8; 32] = hash.finalize().into();
    let [a, b, c, d, e, f, g, h, ..] = digest;
    format!("{:016x}", u64::from_be_bytes([a, b, c, d, e, f, g, h]))
}

/// Write `text` unless the file says it already, so that nothing is built again for nothing.
fn put(path: &Path, text: &[u8]) -> Result<()> {
    if fs::read(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let staged = path.with_extension("new");
    fs::write(&staged, text)?;
    fs::rename(staged, path)?;
    Ok(())
}

/// Where the viewers of this tool's engine are kept.
fn home(here: &Here<'_>) -> Result<PathBuf> {
    let (engine, _) = source::dependency();
    let home = here.environment.engine.home()?;
    Ok(home.join("view").join(short_hash(&[engine.as_bytes()])))
}

/// The viewer as a game in `folder`, which shows what `told` says.
fn write_game(folder: &Path, told: &str) -> Result<()> {
    if !folder.join("Cargo.toml").is_file() {
        // The files that every new game has. One that was left half made goes.
        if folder.is_dir() {
            fs::remove_dir_all(folder)?;
        }
        if let Some(above) = folder.parent() {
            fs::create_dir_all(above)?;
        }
        crate::template::create(folder, "3d-empty")?;
    }
    for (name, text) in FILES {
        put(&folder.join("src").join(name), text.as_bytes())?;
    }
    compile_in(folder, told)
}

/// What the viewer in `folder` shows. Its program reads the file, and a page has it compiled in.
pub(super) fn tell(folder: &Path, told: &str, page: bool) -> Result<()> {
    put(&folder.join("told.txt"), told.as_bytes())?;
    if page {
        compile_in(folder, told)
    } else {
        Ok(())
    }
}

fn compile_in(folder: &Path, told: &str) -> Result<()> {
    let mut fence = String::from("#");
    while told.contains(&format!("\"{fence}")) {
        fence.push('#');
    }
    let text = format!(
        "//! What the window shows. `thrum view` writes this file anew whenever the model is saved.\n\n\
         pub const TOLD: &str = r{fence}\"{told}\"{fence};\n"
    );
    put(&folder.join("src/told.rs"), text.as_bytes())
}

/// Holds a folder for itself until it is dropped.
fn hold(folder: &Path) -> Result<File> {
    fs::create_dir_all(folder)?;
    let lock = fs::create(folder.join("lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// The program that draws sheets, built if it is not there.
pub(super) fn program(here: &Here<'_>) -> Result<PathBuf> {
    let home = home(here)?;
    let _held = hold(&home)?;
    let folder = home.join(PACKAGE);
    // One empty picture, so that the program names no model when its rules are checked.
    write_game(&folder, "panel 0 1 5 0 0 0 40 45 0 0 0\n")?;
    let command = GameCommand {
        mode: Mode::Shot,
        json: here.json,
        ..GameCommand::default()
    };
    crate::prepared_game(
        &folder,
        &command,
        None,
        here.environment,
        crate::launch::program,
    )
}

/// A model with every file it needs, under one folder.
pub(super) struct Model {
    /// The file itself.
    pub(super) path: PathBuf,
    /// The folder that its name and its files are read from.
    root: PathBuf,
}

impl Model {
    pub(super) fn new(own: &Appraisal) -> Self {
        Self {
            path: own.path.clone(),
            root: own.root.clone(),
        }
    }

    fn within(&self, file: &Path) -> Option<PathBuf> {
        file.strip_prefix(&self.root).ok().map(Path::to_owned)
    }

    /// Its name as a game's catalog has it, such as `props/crate`.
    pub(super) fn name(&self) -> String {
        let within = self.path.strip_prefix(&self.root).unwrap_or(&self.path);
        let parts = as_model(within).with_extension("");
        let parts = parts.components().filter_map(|part| match part {
            Component::Normal(part) => part.to_str(),
            _ => None,
        });
        parts.collect::<Vec<_>>().join("/")
    }

    /// The model's own folder of the viewer.
    fn folder(&self, here: &Here<'_>, of: &str) -> Result<PathBuf> {
        let name = short_hash(&[self.path.as_os_str().as_encoded_bytes()]);
        Ok(home(here)?.join(of).join(name))
    }

    /// Every file it is read from.
    pub(super) fn files(&self, own: &Appraisal) -> Vec<PathBuf> {
        let mut files = vec![self.path.clone()];
        files.extend(own.files.iter().cloned());
        files
    }

    /// Copy its files into `assets`, and take out what no longer belongs to it.
    pub(super) fn copy_to(&self, assets: &Path, own: &Appraisal) -> Result<()> {
        let files = self.files(own);
        let wanted: Vec<_> = files.iter().filter_map(|file| self.within(file)).collect();
        fs::create_dir_all(assets)?;
        for old in crate::catalog::files(assets)? {
            let own = old.strip_prefix(assets).unwrap_or(&old);
            let shapes = SHAPES.iter().any(|file| Path::new(file) == own);
            if !shapes && !wanted.iter().any(|file| as_model(file) == own) {
                fs::remove_file(&old)?;
            }
        }
        // The model comes last: whoever watches finds its other files there.
        for file in wanted.iter().rev() {
            let (from, to) = (self.root.join(file), assets.join(as_model(file)));
            let same = |a: &fs::Metadata, b: &fs::Metadata| {
                a.len() == b.len() && a.modified().ok() == b.modified().ok()
            };
            if let (Ok(a), Ok(b)) = (fs::metadata(&from), fs::metadata(&to))
                && same(&a, &b)
            {
                continue;
            }
            if let Some(folder) = to.parent() {
                fs::create_dir_all(folder)?;
            }
            let staged = to.with_extension("thrum-new");
            fs::copy(&from, &staged)?;
            fs::open_as(&staged, File::options().write(true))?
                .set_modified(fs::metadata(&from)?.modified()?)?;
            fs::rename(staged, to)?;
        }
        Ok(())
    }

    /// Draw the pictures that `told` lists into a folder, which `with` then reads.
    pub(super) fn film<T>(
        &self,
        here: &Here<'_>,
        own: &Appraisal,
        told: &str,
        pictures: usize,
        with: impl FnOnce(&Path) -> Result<T>,
    ) -> Result<T> {
        let program = stages::time("viewer_ms", || program(here))?;
        let folder = self.folder(here, "models")?;
        let _held = hold(&folder)?;
        let assets = folder.join("assets");
        self.copy_to(&assets, own)?;
        for (name, shapes) in SHAPES.iter().zip(&own.shapes) {
            let file = assets.join(name);
            match shapes {
                Some(shapes) => put(&file, shapes)?,
                None if file.exists() => fs::remove_file(&file)?,
                None => {}
            }
        }
        stages::time("model_cook_ms", || {
            crate::catalog::cook_apart(&assets, &folder.join("sdk").join(PACKAGE), here.json)
        })?;
        let [wide, high] = super::panels::DRAWN;
        let ticks = super::panels::TICKS;
        fs::write(folder.join("told.txt"), told)?;
        let plan = serde_json::json!({
            "rate": 60, "frames": pictures * ticks, "every": ticks,
        });
        fs::write(folder.join("plan.json"), plan.to_string())?;
        // The program finds what was cooked beside itself.
        let linked = folder.join(format!("view{}", std::env::consts::EXE_SUFFIX));
        if !is_same_file(&program, &linked) {
            if linked.exists() {
                fs::remove_file(&linked)?;
            }
            if fs::hard_link(&program, &linked).is_err() {
                fs::copy(&program, &linked)?;
            }
        }
        let film = folder.join("film");
        let mut command = Command::new(&linked);
        command
            .current_dir(&folder)
            .arg("--thrum-fixed")
            .arg(&film)
            .arg("--thrum-capture-plan")
            .arg(folder.join("plan.json"))
            .args(["--thrum-shot-size", &format!("{wide}x{high}")]);
        let drawn = stages::time("draw_ms", || command.run_and_read())?;
        if !drawn.status.success() {
            let told = String::from_utf8_lossy(&drawn.stderr);
            return Err(
                format!("the viewer stopped with {}: {}", drawn.status, told.trim()).into(),
            );
        }
        // What the viewer lacked is no picture of the model.
        let said = String::from_utf8_lossy(&drawn.stderr);
        if !said.trim().is_empty() {
            use std::io::Write as _;
            let _told = std::io::stderr().lock().write_all(said.as_bytes());
        }
        let result = with(&film);
        fs::remove_dir_all(&film)?;
        tidy(&folder);
        result
    }

    /// The viewer as a game that shows this model in a window, with the model in its `assets`. The
    /// folder is held for as long as the file is.
    pub(super) fn stage(
        &self,
        here: &Here<'_>,
        own: &Appraisal,
        told: &str,
    ) -> Result<(PathBuf, File)> {
        let held = self.folder(here, "windows")?;
        fs::create_dir_all(&held)?;
        let lock = fs::create(held.join("lock"))?;
        lock.try_lock()
            .map_err(|_| format!("{} is open in a window already", self.path.display()))?;
        tidy(&held);
        let folder = held.join(PACKAGE);
        write_game(&folder, told)?;
        tell(&folder, told, false)?;
        self.copy_to(&folder.join("assets"), own)?;
        Ok((folder, lock))
    }
}

/// Where a file goes in the viewer, which draws a whole level as one model: `village.level.glb` is its
/// `village.glb`.
fn as_model(file: &Path) -> PathBuf {
    let stem = file.file_stem().map(Path::new);
    let level = stem.and_then(Path::extension);
    match (level, file.extension()) {
        (Some(level), Some(kind)) if level.eq_ignore_ascii_case("level") => {
            file.with_extension("").with_extension(kind)
        }
        _ => file.to_owned(),
    }
}

/// Whether two paths name one file. A new link costs a second when it is first run, as macOS looks
/// through it.
#[cfg(unix)]
pub(super) fn is_same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let of = |path| fs::metadata(path).map(|file| (file.dev(), file.ino())).ok();
    of(a).is_some_and(|a| of(b) == Some(a))
}

#[cfg(not(unix))]
pub(super) fn is_same_file(a: &Path, b: &Path) -> bool {
    let of = |path| fs::canonicalize(path).ok();
    of(a).is_some_and(|a| of(b) == Some(a))
}

/// Forget the models that were looked at longest ago, beside the one in `folder`.
fn tidy(folder: &Path) {
    let all = folder.parent().and_then(|all| fs::read_dir(all).ok());
    let mut old: Vec<_> = all
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let folder = entry.path();
            let mut told = [
                folder.join("told.txt"),
                folder.join(PACKAGE).join("told.txt"),
            ]
            .into_iter()
            .filter_map(|told| fs::metadata(told).ok()?.modified().ok());
            Some((told.next()?, folder))
        })
        .collect();
    old.sort_unstable();
    let many = old.len().saturating_sub(MOST);
    for (_, folder) in old.into_iter().take(many) {
        // One that is in use is left for another time.
        let lock = fs::open(folder.join("lock"));
        if lock.is_ok_and(|lock| lock.try_lock().is_ok()) {
            let _removed = fs::remove_dir_all(folder);
        }
    }
}
