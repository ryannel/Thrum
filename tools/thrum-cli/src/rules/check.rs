//! Split the proof of rule isolation from game startup. The former is a
//! function of the lifted sources and toolchain. The latter must run on
//! each newly compiled game, even if a rules receipt already exists.
use super::{
    Cargo, CheckedBy, Result, check_isolated, check_syntax, digest, probe, read_local,
    read_sources, rules_manifest, source_identity, source_path, target, text, validate_package,
    write_changed,
};
use crate::engine::{self, Stage};
use crate::fs;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub(super) struct Selection {
    pub(super) expected: String,
    pub(super) digest: String,
    /// The source identity a game compiled from these files records in its runs.
    pub(super) source: String,
    root: PathBuf,
    sources: BTreeMap<String, String>,
    art: Option<String>,
    receipt: PathBuf,
}

fn receipts(cargo: &Cargo<'_>) -> Result<PathBuf> {
    Ok(Path::new(text(cargo.metadata, "target_directory")?).join("checked-rules"))
}

/// Wait until nobody else proves the rules of this game.
fn turn(output: &Path) -> Result<fs::File> {
    fs::create_dir_all(output)?;
    let lock = fs::open_as(
        output.join("rules.lock"),
        fs::File::options().create(true).truncate(false).write(true),
    )?;
    lock.lock()?;
    Ok(lock)
}

fn lifted_art(cargo: &Cargo<'_>, local: bool) -> Result<Option<String>> {
    if !local {
        return Ok(None);
    }
    match fs::read_to_string(cargo.directory.join("src/art.rs")) {
        Ok(art) => Ok(Some(art)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn proof(cargo: &Cargo<'_>, rules: &str, art: Option<&str>) -> Result<PathBuf> {
    let mut hash = Sha256::new();
    hash.update(b"thrum-isolated-rules-v1\0");
    hash.update(rules);
    hash.update(art.map_or_else(
        || String::from("absent"),
        |source| thrum_build_id::rules::lifted(source.as_bytes()),
    ));
    hash.update(rules_manifest(cargo)?);
    hash.update(env!("THRUM_TOOL_REVISION"));
    if let Some(set) = cargo.engine_set(None, Stage::Making)? {
        hash.update(set.mark);
    }
    hash.update(engine::compiler_identity(cargo));
    Ok(receipts(cargo)?
        .join("isolated")
        .join(format!("{:x}", hash.finalize())))
}

impl Selection {
    // The browser receives a copy of the isolated receipt. Check the
    // contents before exporting it, including on an initial launch.
    pub(super) fn verified(&self) -> Result<serde_json::Value> {
        if self.proved() {
            Ok(self.candidate())
        } else {
            Err("T0211: the successful isolated rules receipt is missing or stale. Check the game and retry.".into())
        }
    }

    fn proved(&self) -> bool {
        fs::read_to_string(&self.receipt).is_ok_and(|value| value == self.digest)
    }

    pub(super) fn candidate(&self) -> serde_json::Value {
        let proof = self
            .receipt
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .expect("hex fingerprint");
        serde_json::json!({"module":self.expected,"digest":self.digest,"proof":proof})
    }

    pub(super) fn read(cargo: &Cargo<'_>, output: &Path) -> Result<Self> {
        fs::create_dir_all(output)?;
        let entry = target(cargo.game)?;
        let root = Path::new(text(entry, "src_path")?);
        let external = cargo.rules_package()?;
        let expected = external
            .map_or(Ok("crate::rules"), |(edge, _)| text(edge, "name"))?
            .to_owned();
        let mut sources = BTreeMap::new();
        let (root, digest, source) = if let Some((_, package)) = external {
            let root = Path::new(text(target(package)?, "src_path")?);
            validate_package(package)?;
            let dir = root.parent().ok_or("rules target has no folder")?;
            read_sources(dir, dir, &mut sources)?;
            if let Some(name) = root.file_name().and_then(std::ffi::OsStr::to_str)
                && name != "lib.rs"
                && let Some(value) = sources.remove(name)
            {
                sources.insert("lib.rs".to_owned(), value);
            }
            (root, digest(&sources), source_identity(&sources))
        } else {
            let mut selected = BTreeMap::new();
            if read_local(
                root,
                &fs::read_to_string(root)?,
                &mut sources,
                &mut selected,
            )? {
                let folder = output.join("probe");
                fs::create_dir_all(&folder)?;
                probe::check_root_name(cargo, entry, root, &folder)?;
            }
            (root, digest(&selected), source_identity(&selected))
        };
        let art = lifted_art(cargo, external.is_none())?;
        let receipt = proof(cargo, &digest, art.as_deref())?;
        Ok(Self {
            root: root.to_owned(),
            expected,
            digest,
            source,
            sources,
            art,
            receipt,
        })
    }

    /// Prove the rules on their own, and say what ran Clippy, if anything had to.
    pub(super) fn isolate(mut self, cargo: &Cargo<'_>, output: &Path) -> Result<Option<CheckedBy>> {
        if self.proved() {
            return Ok(None);
        }
        // A game that runs and a command beside it see the same save. The second finds it proved.
        let _turn = turn(output)?;
        if self.proved() {
            return Ok(None);
        }
        for (name, source) in &self.sources {
            check_syntax(&source_path(&self.root, name), source)?;
        }
        if let Some(art) = self.art {
            let art = crate::catalog::ground::placed(&art, cargo.directory);
            self.sources.insert("art.rs".to_owned(), art);
            self.sources
                .get_mut("lib.rs")
                .ok_or("missing lifted rules root")?
                .push_str("\n#[doc(hidden)] pub mod art;\n");
        }
        let checked = check_isolated(cargo, output, &self.root, self.sources)?;
        fs::create_dir_all(self.receipt.parent().ok_or("receipt directory")?)?;
        write_changed(&self.receipt, self.digest.as_bytes())?;
        Ok(Some(checked))
    }
}

/// A valid isolation receipt alone does not grant play. Verify the
/// declaration and run startup checks before accepting a new program.
pub(super) fn publish(cargo: &Cargo<'_>, digest: &str) -> Result<()> {
    let dir = receipts(cargo)?;
    fs::create_dir_all(&dir)?;
    let temporary = dir.join(format!(".{digest}-{}", std::process::id()));
    fs::write(&temporary, format!("{digest}\n"))?;
    fs::rename(temporary, dir.join(digest))?;
    Ok(())
}
