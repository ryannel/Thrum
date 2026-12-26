use crate::fs;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use crate::{
    Result, catalog,
    rules::{self, Cargo},
};
use serde_json::Value;

const QUIET: Duration = Duration::from_millis(60);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Stamp {
    File {
        modified: Option<SystemTime>,
        bytes: u64,
        // A copy or atomic rename can preserve the modification time
        // and length. Observe the file change without reading every
        // source file on every idle scan.
        #[cfg(unix)]
        changed: (u64, i64, i64),
    },
    /// What the catalog lists of a file: a track's layers, or a model's box and clips.
    Listed(u64),
    /// What the rules read of a model's file from `src/art.world` while the game runs.
    World(u64),
}

impl Stamp {
    fn file(meta: &fs::Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt as _;
        Self::File {
            modified: meta.modified().ok(),
            bytes: meta.len(),
            #[cfg(unix)]
            changed: (meta.ino(), meta.ctime(), meta.ctime_nsec()),
        }
    }
}

type Files = BTreeMap<PathBuf, Stamp>;

/// Stable snapshots of build inputs; cooked outputs and generated catalog are not edit signals.
pub(super) struct Changes {
    base: PathBuf,
    workspace: PathBuf,
    rules: Option<(PathBuf, PathBuf)>,
    tried: Files,
    pending: Option<(Files, Instant)>,
    models: RefCell<Models>,
}

impl Changes {
    pub(super) fn new(cargo: &Cargo<'_>) -> Result<Self> {
        let base = cargo.directory;
        let workspace = workspace(cargo.metadata, base);
        let rules = local_rules(cargo)?;
        let models = RefCell::default();
        Ok(Self {
            base: base.to_owned(),
            tried: snapshot(base, &workspace, rules.as_ref(), &models)?,
            models,
            workspace,
            rules,
            pending: None,
        })
    }

    pub(super) fn retarget(&mut self, cargo: &Cargo<'_>) -> Result<()> {
        let workspace = workspace(cargo.metadata, &self.base);
        let rules = local_rules(cargo)?;
        if self.workspace != workspace || self.rules != rules {
            let mut tried = snapshot(&self.base, &workspace, rules.as_ref(), &self.models)?;
            for (file, stamp) in &mut tried {
                if let Some(previous) = self.tried.get(file) {
                    *stamp = *previous;
                }
            }
            self.tried = tried;
            self.workspace = workspace;
            self.rules = rules;
        }
        Ok(())
    }

    /// The files as they are, in one number.
    pub(super) fn digest(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.tried.hash(&mut hasher);
        hasher.finish()
    }

    pub(super) fn settling(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn quiet_remaining(&self) -> Option<Duration> {
        self.pending
            .as_ref()
            .map(|(_, since)| QUIET.saturating_sub(since.elapsed()))
    }

    pub(super) fn ready(&mut self) -> Result<bool> {
        let current = snapshot(
            &self.base,
            &self.workspace,
            self.rules.as_ref(),
            &self.models,
        )?;
        if current == self.tried {
            self.pending = None;
            return Ok(false);
        }
        if let Some((previous, since)) = &self.pending
            && *previous == current
        {
            // Require a second stable observation, including for atomic editor
            // renames. A short quiet period keeps multi-file saves together.
            if since.elapsed() >= QUIET {
                self.pending = None;
                self.tried = current;
                return Ok(true);
            }
            return Ok(false);
        }
        self.pending = Some((current, Instant::now()));
        Ok(false)
    }
}

fn workspace(metadata: &Value, base: &Path) -> PathBuf {
    metadata["workspace_root"]
        .as_str()
        .map_or_else(|| base.to_owned(), PathBuf::from)
}

fn local_rules(cargo: &Cargo<'_>) -> Result<Option<(PathBuf, PathBuf)>> {
    let Some((_, package)) = cargo.rules_package()? else {
        return Ok(None);
    };
    if !package["source"].is_null() {
        return Ok(None);
    }
    let manifest = PathBuf::from(rules::text(package, "manifest_path")?);
    let target = Path::new(rules::text(rules::target(package)?, "src_path")?);
    let source = target.parent().ok_or("rules target has no folder")?;
    Ok(Some((manifest, source.to_owned())))
}

fn snapshot(
    base: &Path,
    workspace: &Path,
    rules: Option<&(PathBuf, PathBuf)>,
    models: &RefCell<Models>,
) -> Result<Files> {
    let mut models = models.borrow_mut();
    let mut source = catalog::files(&base.join("src"))?;
    let content = catalog::files(&base.join("assets/content"))?;
    let mut manifests = vec![base.join("Cargo.toml"), workspace.join("Cargo.lock")];
    if base != workspace {
        manifests.push(workspace.join("Cargo.toml"));
    }
    if let Some((manifest, source_dir)) = rules {
        source.extend(catalog::files(source_dir)?);
        manifests.push(manifest.clone());
    }
    for ancestor in base.ancestors() {
        manifests.push(ancestor.join(".cargo/config.toml"));
        manifests.push(ancestor.join(".cargo/config"));
    }
    manifests.push(base.join("build.rs"));
    let mut files = Files::new();
    for path in source
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .chain(content)
        .chain(manifests)
    {
        match fs::metadata(&path) {
            Ok(meta) => {
                files.insert(path, Stamp::file(&meta));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
    }
    // A track's list of layers is part of the catalog: a save that changes it builds and restarts
    // the game. Any other save of a `Music(..)` file is cooked and heard in the running game.
    let assets = base.join("assets");
    for path in catalog::files(&assets)? {
        if catalog::is_shader(&path) || catalog::is_effect(&path) {
            let meta = fs::metadata(&path)?;
            files.insert(path, Stamp::file(&meta));
            continue;
        }
        // So are a model's box and clips. A save that keeps both, such as one of a texture, is
        // cooked and shown in the running game.
        if catalog::is_model(&path) {
            if let Some([program, world]) = models.stamp(&assets, &path)? {
                files.insert(path.join(WORLD), world);
                files.insert(path, program);
            }
            continue;
        }
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".music.ron"))
            && let Ok(text) = fs::read_to_string(&path)
        {
            files.insert(path, Stamp::Listed(layers_stamp(&text)));
        }
    }
    Ok(files)
}

/// What follows a model's path for what the rules read of it, beside what its program names.
const WORLD: &str = "world";

/// What the catalog lists of each model, read again only when a file of the model changes.
#[derive(Default)]
struct Models(BTreeMap<PathBuf, Listed>);

struct Listed {
    /// The model's file and its external buffers as they were read.
    files: Vec<(PathBuf, Option<Stamp>)>,
    /// What its program names, and what its rules read.
    stamp: Option<[Stamp; 2]>,
}

impl Models {
    /// A model that cannot be read keeps what it had, for the cooker to report.
    fn stamp(&mut self, assets: &Path, path: &Path) -> Result<Option<[Stamp; 2]>> {
        let now = |path: &Path| fs::metadata(path).ok().map(|meta| Stamp::file(&meta));
        let earlier = self.0.get(path);
        if let Some(listed) = earlier
            && listed.files.iter().all(|(path, then)| now(path) == *then)
        {
            return Ok(listed.stamp);
        }
        let mut stamp = earlier.and_then(|listed| listed.stamp);
        let mut files = vec![(path.to_owned(), now(path))];
        if let Some(listed) = thrum_cook::sdk_model(assets, path)? {
            files.extend(listed.files.into_iter().map(|path| {
                let stamp = now(&path);
                (path, stamp)
            }));
            let mut hasher = DefaultHasher::new();
            listed.program.hash(&mut hasher);
            stamp = Some([Stamp::Listed(hasher.finish()), Stamp::World(listed.world)]);
        }
        self.0.insert(path.to_owned(), Listed { files, stamp });
        Ok(stamp)
    }
}

fn layers_stamp(text: &str) -> u64 {
    let list = text
        .find("layers")
        .and_then(|at| text[at..].find(']').map(|end| &text[at..=at + end]))
        .unwrap_or_default();
    let mut hasher = DefaultHasher::new();
    list.split_whitespace()
        .for_each(|word| word.hash(&mut hasher));
    hasher.finish()
}

/// Compare saves with the last *accepted* edition. File times alone would
/// rebuild Rust after backing out a refused change or rewriting the same bytes.
pub(super) struct Edition {
    // The Mac host normally reads records at startup. The independent replay
    // must use the exact bytes admitted with this edition, even after a refusal.
    pub(super) records: Option<BTreeMap<String, String>>,
    code: [u8; 32],
    /// The part of `code` that is not the game's own hand-written Rust: manifests, the lockfile,
    /// Cargo's configuration, a build script, a rules package and the generated catalog.
    pub(super) fixed: [u8; 32],
    pub(super) inputs: rules::package::Inputs,
    content: [u8; 32],
    world: [u8; 32],
    shaders: [u8; 32],
    effects: [u8; 32],
}

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent reload lanes: code, content, shaders, effects"
)]
pub(super) struct Plan {
    pub(super) code: bool,
    /// Whether `content` is so because the rules read something else of a model or a level.
    pub(super) world: bool,
    pub(super) content: bool,
    pub(super) shaders: bool,
    pub(super) effects: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Check {
    Startup,
    Candidate,
    Published,
}

impl Edition {
    pub(super) fn since(&self, prior: &Self) -> Plan {
        Plan {
            code: self.code != prior.code,
            world: self.world != prior.world,
            content: self.content != prior.content || self.world != prior.world,
            shaders: self.shaders != prior.shaders,
            effects: self.effects != prior.effects,
        }
    }
}

impl Changes {
    pub(super) fn read(&mut self, keep_records: bool) -> Result<Edition> {
        let (files, edition) = self.sample(keep_records)?;
        self.tried = files;
        self.pending = None;
        Ok(edition)
    }

    // A client waiting to compare editions needs the bytes, even when
    // a save preserved the timestamp. Never consume a watcher change here.
    pub(super) fn verify(&self, accepted: &Edition, check: Check) -> Result<()> {
        let current = self.sample(false)?.1;
        let rewritten = current.inputs.game != accepted.inputs.game;
        // A data save during startup can still be handled by the watcher.
        // Never start from a library compiled across multiple Rust saves.
        if matches!(check, Check::Startup) {
            if rewritten {
                return Err("the game files changed while compiling the first build. Wait for the save to finish and start the game again".into());
            }
            return Ok(());
        }
        let changes = current.since(accepted);
        if changes.code
            || changes.content
            || changes.shaders
            || changes.effects
            || (matches!(check, Check::Candidate) && rewritten)
        {
            return Err("the game files changed before they could be confirmed. Wait for the save to finish and retry the experiment".into());
        }
        Ok(())
    }

    fn sample(&self, keep_records: bool) -> Result<(Files, Edition)> {
        use sha2::{Digest, Sha256};
        let files = snapshot(
            &self.base,
            &self.workspace,
            self.rules.as_ref(),
            &self.models,
        )?;
        let root = self.base.join("assets/content");
        let (source, catalog) = (self.base.join("src"), self.base.join("src/art.rs"));
        let mut fixed = Sha256::new();
        let mut records = keep_records.then(BTreeMap::new);
        let mut package = self.rules.as_ref().map(|_| Sha256::new());
        // Decide whether to build from bytes alone. Once compiling, also
        // distinguish separate writes of the same bytes. If B was replaced
        // with C during Cargo, restoring B must not reuse C under B's key.
        let mut writes = DefaultHasher::new();
        let (mut code, mut content, mut shaders, mut effects) =
            (Sha256::new(), Sha256::new(), Sha256::new(), Sha256::new());
        let mut world = Sha256::new();
        for (path, stamp) in &files {
            if let Stamp::World(stamp) = stamp {
                world.update(path.as_os_str().as_encoded_bytes());
                world.update(stamp.to_le_bytes());
                continue;
            }
            let digest = if catalog::is_shader(path) {
                &mut shaders
            } else if catalog::is_effect(path) {
                &mut effects
            } else if path.starts_with(&root) {
                &mut content
            } else {
                stamp.hash(&mut writes);
                &mut code
            };
            digest.update(path.as_os_str().as_encoded_bytes());
            digest.update([0]);
            if let Stamp::Listed(stamp) = stamp {
                digest.update(stamp.to_le_bytes());
                fixed.update(stamp.to_le_bytes());
            } else {
                let bytes = fs::read(path)?;
                let hash = Sha256::digest(&bytes);
                digest.update(hash);
                let data =
                    catalog::is_shader(path) || catalog::is_effect(path) || path.starts_with(&root);
                if !data && (*path == catalog || !path.starts_with(&source)) {
                    fixed.update(path.as_os_str().as_encoded_bytes());
                    fixed.update(hash);
                }
                if let (Some((manifest, source)), Some(package)) = (&self.rules, &mut package)
                    && (path == manifest || path.starts_with(source))
                {
                    package.update(path.as_os_str().as_encoded_bytes());
                    package.update([0]);
                    package.update(hash);
                    let mut revision = DefaultHasher::new();
                    stamp.hash(&mut revision);
                    package.update(revision.finish().to_le_bytes());
                }
                if let Some(records) = &mut records
                    && path.starts_with(&root)
                    && path.extension().is_some_and(|ext| ext == "ron")
                    // The game's loader owns validation, including malformed
                    // UTF-8. Only text records can reach an accepted catalog.
                    && let Ok(record) = String::from_utf8(bytes)
                {
                    let name = path
                        .strip_prefix(&self.base)?
                        .to_str()
                        .ok_or("non-UTF-8 content path")?;
                    records.insert(name.to_owned(), record);
                }
            }
        }
        let code = code.finalize();
        Ok((
            files,
            Edition {
                records,
                code: code.into(),
                fixed: fixed.finalize().into(),
                inputs: rules::package::Inputs {
                    game: format!("{code:x}-{:016x}", writes.finish()),
                    rules: package.map(|hash| hash.finalize().into()),
                },
                content: content.finalize().into(),
                world: world.finalize().into(),
                shaders: shaders.finalize().into(),
                effects: effects.finalize().into(),
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use thrum_cook::demo::{ModelWriter, Part};

    #[test]
    fn only_a_models_box_and_clips_ask_for_a_build() -> Result<()> {
        let root = thrum_test_support::Scratch::new("model-changes");
        let path = root.join("crate.glb");
        let save = |colour: u8, tall: f32| -> Result<()> {
            let mut model = ModelWriter::default();
            let paint = model.texture(4, 4, |_, _| [colour, 0, 0, 255])?;
            let paint = model.material(&format!(
                r#"{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":{paint}}}}}}}"#
            ))?;
            model.part(Part::cuboid([0.0; 3], [1.0, tall, 1.0]), Some(paint));
            Ok(model.write_glb(&path)?)
        };
        let mut models = Models::default();
        save(10, 1.0)?;
        let first = models.stamp(root.path(), &path)?;
        assert!(first.is_some());
        let level = root.join("yard.level.glb");
        let place = |at: f32, name: &str| -> Result<[Stamp; 2]> {
            let nodes = json!([
                {"name": "House", "mesh": 0, "translation": [at, 0, 0]},
                {"name": name},
            ]);
            let meshes = [("House", vec![Part::cuboid([0.0; 3], [1.0; 3])])];
            let bytes = thrum_cook::demo::level_glb(&meshes, &nodes, &json!({}));
            fs::write(&level, bytes)?;
            let stamp = Models::default().stamp(root.path(), &level)?;
            Ok(stamp.ok_or("an unreadable level")?)
        };
        let [program, world] = place(1.0, "Start")?;
        for (at, name) in [(2.0, "Start"), (1.0, "Goal")] {
            let [next, read] = place(at, name)?;
            assert!(
                next == program,
                "a moved house and a new mark are no program"
            );
            assert!(read != world, "and the rules read them");
        }
        save(200, 1.0)?;
        assert!(models.stamp(root.path(), &path)? == first, "a new image");
        fs::write(&path, b"glTF")?;
        assert!(models.stamp(root.path(), &path)? == first, "half a save");
        save(200, 2.0)?;
        assert!(models.stamp(root.path(), &path)? != first, "a taller box");
        Ok(())
    }
}
