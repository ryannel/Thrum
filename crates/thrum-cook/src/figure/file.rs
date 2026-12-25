//! `<model>.figure.ron`, beside a model: which clip is what when the names do not say, and the files
//! whose motion the model borrows.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::CookError;

/// What ends the name of the file that says it for `person.glb`.
const SUFFIX: &str = "figure.ron";

/// What a file says. Everything it leaves out is found by name.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename = "Figure", deny_unknown_fields, default)]
pub(crate) struct FigureFile {
    #[serde(deserialize_with = "present")]
    pub(crate) idle: Option<String>,
    pub(crate) gaits: Vec<String>,
    #[serde(deserialize_with = "present")]
    pub(crate) back: Option<String>,
    #[serde(deserialize_with = "present")]
    pub(crate) turns: Option<(String, String)>,
    #[serde(deserialize_with = "present")]
    pub(crate) jump: Option<String>,
    #[serde(deserialize_with = "present")]
    pub(crate) fall: Option<String>,
    #[serde(deserialize_with = "present")]
    pub(crate) land: Option<String>,
    #[serde(deserialize_with = "present")]
    pub(crate) climb: Option<String>,
    /// Files whose clips the model borrows, from the folder that this file is in.
    pub(crate) motion: Vec<String>,
    /// Clips of those files to ship besides the ones it walks with.
    pub(crate) clips: Vec<String>,
    /// Further ways to stand and go, by the names that a game's catalog has them by.
    pub(crate) stances: BTreeMap<String, StanceFile>,
    /// Joints that carry things, by the same.
    pub(crate) sockets: BTreeMap<String, String>,
}

/// One stance of a file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StanceFile {
    pub(crate) idle: String,
    pub(crate) gaits: Vec<String>,
    #[serde(default, deserialize_with = "present")]
    pub(crate) back: Option<String>,
}

/// A field written without `Some(..)`, as a game maker writes it.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// Where the file of the model at `model` is, when it has one.
pub(crate) fn path(model: &Path) -> PathBuf {
    model.with_extension(SUFFIX)
}

pub(crate) fn is_figure(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.ends_with(&format!(".{SUFFIX}")))
}

/// The figure in `text`, which came from `path`.
pub(crate) fn read(path: &Path, text: &str) -> Result<FigureFile, CookError> {
    ron::from_str(text).map_err(|error: ron::error::SpannedError| CookError::Figure {
        file: path.to_path_buf(),
        place: [error.span.start.line, error.span.start.col],
        reason: error.code.to_string(),
        remedy: "Correct the file; `thrum docs figures` lists its fields".to_owned(),
    })
}

/// Why `path` cannot be used, at the first place that `text` says `word`.
pub(crate) fn refuse(
    path: &Path,
    text: &str,
    word: &str,
    reason: String,
    remedy: &str,
) -> CookError {
    let quoted = format!("{word:?}");
    let place = text.find(&quoted).map_or([1, 1], |at| {
        let before = &text[..at];
        let line = before.matches('\n').count() + 1;
        let start = before.rfind('\n').map_or(0, |end| end + 1);
        [line, before[start..].chars().count() + 1]
    });
    CookError::Figure {
        file: path.to_path_buf(),
        place,
        reason,
        remedy: remedy.to_owned(),
    }
}

/// The files that figures of these borrow motion from. Each is that and no model of its own.
/// `sources` are paths under `root`, and so are the files.
pub(crate) fn motions<'p>(
    root: &Path,
    sources: impl Iterator<Item = &'p Path>,
) -> std::collections::BTreeSet<PathBuf> {
    let mut found = std::collections::BTreeSet::new();
    for path in sources.filter(|path| is_figure(path)) {
        let Ok(text) = crate::fs::read_to_string(root.join(path)) else {
            continue;
        };
        // A file that cannot be read is told of when its model is.
        let Ok(figure) = ron::from_str::<FigureFile>(&text) else {
            continue;
        };
        let folder = path.parent().unwrap_or(Path::new(""));
        let lent = figure.motion.iter();
        let lent = lent.filter_map(|motion| crate::material::beside(folder, motion));
        // A model that names itself is refused as it is read, and not left out.
        found.extend(lent.filter(|lent| self::path(lent) != path));
    }
    found
}
