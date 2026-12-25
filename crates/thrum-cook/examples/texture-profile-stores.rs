//! Write the cooked stores CONTENT-LOOP WP24's browser check serves: `full` holds a mesh and a
//! base colour in every profile, `astc` and `bc` hold that base colour in one compressed profile
//! only. Prints each store's `HEAD` generation and the base colour's hash per profile as JSON.
use std::{error::Error, io::Write, path::Path};

use thrum_asset::Profile;
use thrum_cook::{
    Cas, CookConfig, Cooker, Durability, Quality,
    demo::{self, ManifestEdit},
    fs,
};

const BASE: &str = "textures/base";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [output] = args.as_slice() else {
        return Err("usage: texture-profile-stores <new output folder>".into());
    };
    let output = Path::new(output);
    let source = output.join("source");
    fs::create_dir_all(source.join("meshes"))?;
    fs::create_dir_all(source.join("textures"))?;
    demo::write_grid_gltf(&source.join("meshes"), "rock", 4, 0.0)?;
    demo::write_checker_png(&source.join("textures/base.png"), 64, [220, 49, 25])?;
    let full = output.join("full");
    let mut cooker = Cooker::open(CookConfig {
        source,
        store: full.clone(),
        profiles: Profile::ALL.to_vec(),
        quality: Quality::Fast,
        durability: Durability::Process,
    })?;
    let report = cooker.cook_all()?;
    if !report.failed.is_empty() {
        return Err(format!("cook failed: {:?}", report.failed).into());
    }
    drop(cooker);
    let cas = Cas::open(&full, Durability::Process)?;
    let head = cas.store().read_head()?.ok_or("no publication")?;
    let manifest = cas.store().load_manifest(&head)?;
    let mut hashes = Vec::new();
    for profile in Profile::ALL {
        let entry = manifest
            .resolve(BASE, &[profile])
            .ok_or("missing variant")?;
        hashes.push(format!(
            "\"{}\":\"{}\"",
            profile.name(),
            entry.product.to_hex()
        ));
    }
    let mut stores = vec![format!("\"full\":{}", head.generation)];
    for (name, only) in [("astc", Profile::AppleAstc), ("bc", Profile::DesktopBc)] {
        let store = output.join(name);
        copy_store(&full, &store)?;
        let cas = Cas::open(&store, Durability::Process)?;
        let edited = demo::publish_edited(&cas, &head, head.generation + 1, |entry| {
            if entry.name == BASE && entry.profile != only {
                ManifestEdit::Drop
            } else {
                ManifestEdit::Keep
            }
        })?;
        stores.push(format!("\"{name}\":{}", edited.generation));
    }
    writeln!(
        std::io::stdout().lock(),
        "{{\"stores\":{{{}}},\"base\":{{{}}}}}",
        stores.join(","),
        hashes.join(",")
    )?;
    Ok(())
}

fn copy_store(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in walk(from)? {
        let target = to.join(entry.strip_prefix(from).map_err(std::io::Error::other)?);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&entry, &target)?;
    }
    Ok(())
}

fn walk(folder: &Path) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            files.extend(walk(&path)?);
        } else {
            files.push(path);
        }
    }
    Ok(files)
}
