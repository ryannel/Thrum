//! The release folder: one scene and its page as static files, ready for any host.
//!
//! `index.html` is the only file whose content can change under the same name. The Wasm and every
//! script share one folder named by their content, the scene's own data files share a second, and
//! the store's record, the size list and the page's pictures and words are each named by their own
//! content. The products come from the store client itself, run over the cooked files, so the
//! folder, the size list and the browser's requests are one selection.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Component, Path, PathBuf};
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::{fmt, fs, io};

use serde::{Deserialize, Serialize};
use thrum_asset::{
    AssetError, AssetStore, ContentHash, DevClient, Fetch, FetchReply, ProductBytes,
};

/// Origin the store client is given; the transport below reads files instead.
const ORIGIN: &str = "http://store";

/// What the owner of a scene writes about its release page, as JSON. Paths are relative to the
/// description, except the scripts and the Wasm, which are names in the scene's bound folder.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Description {
    title: String,
    poster: PathBuf,
    film: PathBuf,
    /// Launch parameters the scene reads from the page's address.
    #[serde(default)]
    launch: BTreeMap<String, String>,
    /// The script the page opens: the one `wasm-bindgen` wrote, or one in front of it.
    #[serde(default = "entry")]
    entry: String,
    #[serde(default = "wasm")]
    wasm: String,
    /// Scripts the entry imports or the scene loads for itself, such as a worker.
    #[serde(default)]
    scripts: Vec<String>,
    #[serde(default)]
    data: Data,
    quality: Option<Quality>,
    words: Option<Words>,
}

/// The scene's own data files, by their names inside `folder`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Data {
    folder: PathBuf,
    /// Files the first picture waits for.
    start: Vec<String>,
    /// Files the scene may fetch after that.
    later: Vec<String>,
}

/// The one control that holds the scene's quality presets.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Quality {
    control: String,
    recommended: String,
}

/// The scene's own words beneath the picture, and the script that goes with them.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Words {
    html: PathBuf,
    script: Option<PathBuf>,
}

fn entry() -> String {
    "scene.js".into()
}

fn wasm() -> String {
    "scene_bg.wasm".into()
}

/// The sizes of every file the scene can fetch once the visitor starts, by path in the folder.
#[derive(Debug, Default, Serialize)]
struct Sizes {
    start: BTreeMap<String, u64>,
    later: BTreeMap<String, u64>,
}

/// What `index.html` carries for the page's script.
#[derive(Serialize)]
struct Page<'a> {
    title: &'a str,
    film: String,
    sizes: String,
    entry: String,
    launch: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    store: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    files: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quality: Option<&'a Quality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    words: Option<PageWords>,
}

#[derive(Serialize)]
struct PageWords {
    html: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    script: Option<String>,
}

/// Where a release folder comes from and goes.
#[derive(Clone, Debug)]
pub struct ReleaseConfig {
    /// The scene's description, a JSON file.
    pub description: PathBuf,
    /// The folder with the scene's bound Wasm and scripts.
    pub scene: PathBuf,
    /// The scene's cooked store, if it has one.
    pub store: Option<PathBuf>,
    /// The folder to write. An earlier release folder there is replaced.
    pub output: PathBuf,
}

/// What a release folder's page states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReleaseReport {
    /// Bytes the first picture needs.
    pub start: u64,
    /// The most bytes that may follow it.
    pub later: u64,
}

/// A release folder that could not be made. Nothing at the output has changed.
#[derive(Debug)]
pub enum ReleaseError {
    /// The description is not the JSON this command reads.
    Description {
        /// The description's path.
        path: PathBuf,
        /// The parser's reason.
        source: serde_json::Error,
    },
    /// A file the description or the scene needs is not there.
    Missing {
        /// What the file is for, such as `poster`.
        what: &'static str,
        /// Where it was looked for.
        path: PathBuf,
    },
    /// A name that cannot be used inside the folder, and why.
    Name {
        /// The name as written.
        name: String,
        /// Why it is refused.
        reason: &'static str,
    },
    /// The store client could not read the cooked store.
    Store {
        /// The store's folder.
        path: PathBuf,
        /// The client's reason.
        source: AssetError,
    },
    /// The output holds something other than a release folder.
    Occupied(PathBuf),
    /// The release folder at the output holds a file this command didn't write.
    Added(PathBuf),
    /// A file could not be read or written.
    Io {
        /// The file or folder.
        path: PathBuf,
        /// The filesystem's reason.
        source: io::Error,
    },
}

impl fmt::Display for ReleaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Description { path, source } => {
                write!(f, "release description {}: {source}", path.display())
            }
            Self::Missing { what, path } => {
                write!(f, "the {what} is missing: {}", path.display())
            }
            Self::Name { name, reason } => write!(f, "{name:?} {reason}"),
            Self::Store { path, source } => {
                write!(f, "cooked store {}: {source}", path.display())
            }
            Self::Occupied(path) => write!(
                f,
                "{} holds files that are not a release folder; choose another folder",
                path.display()
            ),
            Self::Added(path) => write!(
                f,
                "{} isn't part of the release folder, and making the folder again would delete it; move it out first",
                path.display()
            ),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for ReleaseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Description { source, .. } => Some(source),
            Self::Store { source, .. } => Some(source),
            Self::Io { source, .. } => Some(source),
            Self::Missing { .. } | Self::Name { .. } | Self::Occupied(_) | Self::Added(_) => None,
        }
    }
}

/// Write the release folder `config` describes.
///
/// # Errors
/// A missing or refused input by name, an unreadable store, or a filesystem failure. The folder is
/// put in place only once it is whole.
pub fn release_folder(config: &ReleaseConfig) -> Result<ReleaseReport, ReleaseError> {
    let text = read("release description", &config.description)?;
    let description: Description =
        serde_json::from_slice(&text).map_err(|source| ReleaseError::Description {
            path: config.description.clone(),
            source,
        })?;
    refuse_occupied(&config.output)?;
    let folder = assemble(config, &description)?;
    let mut partial = config.output.clone().into_os_string();
    partial.push(format!(".partial-{}", std::process::id()));
    let partial = PathBuf::from(partial);
    let placed = folder
        .write(&partial)
        .and_then(|()| replace(&partial, &config.output));
    if placed.is_err() {
        // The failure is the one to report; a leftover partial folder is replaced next time.
        drop(fs::remove_dir_all(&partial));
    }
    placed.map(|()| folder.report)
}

/// The finished files by their paths in the folder.
struct Folder {
    files: Files,
    report: ReleaseReport,
}

fn assemble(config: &ReleaseConfig, description: &Description) -> Result<Folder, ReleaseError> {
    let owner = config.description.parent().unwrap_or(Path::new(""));
    let mut files = BTreeMap::new();
    let mut sizes = Sizes::default();

    let (scene, own) = scene_files(&config.scene, description)?;
    let base = format!("scene/{}", content_name(&scene));
    for (name, bytes) in scene {
        let path = format!("{base}/{name}");
        if own.contains(&name) {
            sizes.start.insert(path.clone(), bytes.len() as u64);
        }
        files.insert(path, bytes);
    }

    let data = data_files(&owner.join(&description.data.folder), &description.data)?;
    let data_folder = (!data.is_empty()).then(|| format!("data/{}/", content_name(&data)));
    for (name, bytes) in data {
        let path = format!("{}{name}", data_folder.as_deref().unwrap_or_default());
        let list = if description.data.start.contains(&name) {
            &mut sizes.start
        } else {
            &mut sizes.later
        };
        list.insert(path.clone(), bytes.len() as u64);
        files.insert(path, bytes);
    }

    let mut store = None;
    if let Some(root) = &config.store {
        for (path, bytes) in store_files(root)? {
            if path.starts_with("store/head-") {
                store = Some(path.clone());
            }
            sizes.start.insert(path.clone(), bytes.len() as u64);
            files.insert(path, bytes);
        }
    }

    let mut page_file = |what, name: &Path| -> Result<String, ReleaseError> {
        let bytes = read(what, &owner.join(name))?;
        let extension = name
            .extension()
            .and_then(|end| end.to_str())
            .unwrap_or("bin");
        Ok(place(&mut files, &bytes, extension))
    };
    let poster = page_file("poster", &description.poster)?;
    let film = page_file("film", &description.film)?;
    let words = match &description.words {
        Some(words) => Some(PageWords {
            html: page_file("words' HTML", &words.html)?,
            script: words
                .script
                .as_deref()
                .map(|script| page_file("words' script", script))
                .transpose()?,
        }),
        None => None,
    };
    let report = ReleaseReport {
        start: sizes.start.values().sum(),
        later: sizes.later.values().sum(),
    };
    let page = Page {
        title: &description.title,
        film,
        sizes: place(&mut files, json(&sizes).as_bytes(), "json"),
        entry: format!("{base}/{}", description.entry),
        launch: &description.launch,
        store,
        files: data_folder,
        quality: description.quality.as_ref(),
        words,
    };
    // `<` never appears raw, so no text in the description can close the script element.
    let release = json(&page).replace('<', "\\u003c");
    let index = thrum_app_web::INDEX_HTML
        .replace("%BASE%", &format!("{base}/"))
        .replace("%POSTER%", &format!("../../{poster}"))
        .replace("%CLASS%", if page.words.is_some() { "words" } else { "" })
        .replace("%TITLE%", &escape(&description.title))
        .replace("%RELEASE%", &release);
    files.insert("index.html".into(), index.into_bytes());
    Ok(Folder { files, report })
}

/// Files by their paths in the folder, or by their names inside one of its parts.
type Files = BTreeMap<String, Vec<u8>>;

/// The Wasm and every script by name, and the names among them that the scene brought.
fn scene_files(
    bound: &Path,
    description: &Description,
) -> Result<(Files, Vec<String>), ReleaseError> {
    let mut files = BTreeMap::new();
    let mut take = |what, name: &str| -> Result<(), ReleaseError> {
        check_name(name)?;
        files.insert(name.to_owned(), read(what, &bound.join(name))?);
        Ok(())
    };
    take("scene's Wasm", &description.wasm)?;
    take("scene's entry script", &description.entry)?;
    for script in &description.scripts {
        take("scene's script", script)?;
    }
    // Scripts a Rust dependency carries, which the bound script imports by these names.
    let mut snippets = Vec::new();
    walk(bound, "snippets", &mut snippets)?;
    for snippet in &snippets {
        take("scene's script", snippet)?;
    }
    let own = files.keys().cloned().collect();
    for (name, text) in thrum_app_web::SCRIPTS {
        if files.insert(name.into(), text.into()).is_some() {
            return Err(ReleaseError::Name {
                name: name.into(),
                reason: "is the name of one of the page's own scripts; rename the scene's",
            });
        }
    }
    Ok((files, own))
}

fn walk(root: &Path, inside: &str, found: &mut Vec<String>) -> Result<(), ReleaseError> {
    let folder = root.join(inside);
    let entries = match fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(source) => {
            return Err(ReleaseError::Io {
                path: folder,
                source,
            });
        }
    };
    for entry in entries {
        let entry = entry.map_err(|source| ReleaseError::Io {
            path: folder.clone(),
            source,
        })?;
        let name = format!("{inside}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            walk(root, &name, found)?;
        } else {
            found.push(name);
        }
    }
    Ok(())
}

fn data_files(root: &Path, data: &Data) -> Result<Files, ReleaseError> {
    let mut files = BTreeMap::new();
    for name in data.start.iter().chain(&data.later) {
        check_name(name)?;
        if files
            .insert(name.clone(), read("scene's data file", &root.join(name))?)
            .is_some()
        {
            return Err(ReleaseError::Name {
                name: name.clone(),
                reason: "is listed twice among the scene's data files",
            });
        }
    }
    Ok(files)
}

/// The store's files as the page's client asks for them, by their paths in the folder.
fn store_files(root: &Path) -> Result<Files, ReleaseError> {
    let refused = |source| ReleaseError::Store {
        path: root.to_owned(),
        source,
    };
    let files = StoreFiles {
        store: AssetStore::new(root),
        asked: RefCell::default(),
    };
    // The page's entries read their store with the client's own preferences, so this one does.
    let mut client = DevClient::new(&files, ORIGIN).map_err(refused)?;
    // The transport answers at once, so the client finishes in one step.
    let answer = {
        let mut poll = pin!(client.poll());
        poll.as_mut().poll(&mut Context::from_waker(Waker::noop()))
    };
    let publication = match answer {
        Poll::Ready(answer) => answer.map_err(refused)?,
        Poll::Pending => None,
    };
    if publication.is_none() {
        return Err(refused(AssetError::Malformed("store has no publication")));
    }
    Ok(files.asked.into_inner())
}

/// The store client's transport over the cooked files, keeping each one it hands out.
struct StoreFiles {
    store: AssetStore,
    asked: RefCell<Files>,
}

impl StoreFiles {
    fn read(&self, path: &str) -> Result<Vec<u8>, AssetError> {
        let (name, bytes) = if let Some(hex) = path.strip_prefix("/cas/") {
            let shard = hex.get(..2).unwrap_or_default();
            let file = self.store.root().join("cas").join(shard).join(hex);
            (format!("store/cas/{hex}"), crate::fs::read(file)?)
        } else {
            let head = crate::fs::read(self.store.head_path())?;
            (format!("store/head-{}", short_name(&head)), head)
        };
        self.asked.borrow_mut().insert(name, bytes.clone());
        Ok(bytes)
    }
}

impl<'a> Fetch for &'a StoreFiles {
    fn get(&self, url: &str) -> impl Future<Output = Result<FetchReply, AssetError>> + use<'a> {
        let path = url.strip_prefix(ORIGIN).unwrap_or(url);
        std::future::ready(self.read(path).map(|bytes| FetchReply {
            status: 200,
            body: ProductBytes::copy_from(&bytes),
        }))
    }
}

impl Folder {
    fn write(&self, root: &Path) -> Result<(), ReleaseError> {
        for (name, bytes) in &self.files {
            let path = root.join(name);
            path.parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::write(&path, bytes))
                .map_err(|source| ReleaseError::Io { path, source })?;
        }
        Ok(())
    }
}

/// Refuse to replace a folder this command did not write.
/// What stands at the top of a release folder. Finder's own file is nobody's work.
const WRITTEN: [&str; 6] = ["index.html", "page", "scene", "store", "data", ".DS_Store"];

fn refuse_occupied(output: &Path) -> Result<(), ReleaseError> {
    let empty = match fs::read_dir(output) {
        Ok(mut entries) => entries.next().is_none(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => true,
        Err(source) => {
            return Err(ReleaseError::Io {
                path: output.to_owned(),
                source,
            });
        }
    };
    let ours = || {
        fs::read_to_string(output.join("index.html"))
            .is_ok_and(|page| page.contains(r#"<script id="release" type="application/json">"#))
    };
    if empty {
        return Ok(());
    }
    if !ours() {
        return Err(ReleaseError::Occupied(output.to_owned()));
    }
    // The folder is replaced whole, so a file its owner added would go with it.
    let failed = |source| ReleaseError::Io {
        path: output.to_owned(),
        source,
    };
    for entry in fs::read_dir(output).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let name = entry.file_name();
        if !WRITTEN.iter().any(|written| name == *written) {
            return Err(ReleaseError::Added(entry.path()));
        }
    }
    Ok(())
}

fn replace(partial: &Path, output: &Path) -> Result<(), ReleaseError> {
    let failed = |source| ReleaseError::Io {
        path: output.to_owned(),
        source,
    };
    if output.exists() {
        fs::remove_dir_all(output).map_err(failed)?;
    }
    fs::rename(partial, output).map_err(failed)
}

fn read(what: &'static str, path: &Path) -> Result<Vec<u8>, ReleaseError> {
    if !path.is_file() {
        return Err(ReleaseError::Missing {
            what,
            path: path.to_owned(),
        });
    }
    fs::read(path).map_err(|source| ReleaseError::Io {
        path: path.to_owned(),
        source,
    })
}

/// A name must stay inside its folder and read the same as part of an address.
fn check_name(name: &str) -> Result<(), ReleaseError> {
    let inside = !name.is_empty()
        && Path::new(name)
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    if inside && !name.contains(['\\', '?', '#', '%', ':']) {
        Ok(())
    } else {
        Err(ReleaseError::Name {
            name: name.to_owned(),
            reason: "must be a relative path without \\ ? # % or :",
        })
    }
}

/// Put one of the page's own files beside the others under its content's name.
fn place(files: &mut Files, bytes: &[u8], extension: &str) -> String {
    let path = format!("page/{}.{extension}", short_name(bytes));
    files.insert(path.clone(), bytes.to_vec());
    path
}

fn short_name(bytes: &[u8]) -> String {
    ContentHash::of(bytes).to_hex()[..16].to_owned()
}

/// One name for a set of files: it changes when any name or content in it does.
fn content_name(files: &Files) -> String {
    let listing: String = files
        .iter()
        .flat_map(|(name, bytes)| [name.clone(), "\n".into(), ContentHash::of(bytes).to_hex()])
        .collect();
    short_name(listing.as_bytes())
}

fn json(value: &impl Serialize) -> String {
    serde_json::json!(value).to_string()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}
