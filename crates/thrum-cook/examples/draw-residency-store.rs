//! Write the cooked store COOKED-DRAW WP7.3's browser check serves. Each texture is a generated
//! checker at its own authored size, cooked in every profile; the served publication keeps the
//! compressed variants of the placement colour only, so the other maps stay portable.
//!
//! Prints the served `HEAD` generation and, for each name and profile, the product hash, its
//! format and its mip bytes derived from the authored size and the format's blocks, as JSON.
use std::{error::Error, io::Write, path::Path};

use thrum_asset::{Ktx2, Profile};
use thrum_cook::{
    Cas, CookConfig, Cooker, Durability, Quality,
    demo::{self, ManifestEdit},
    fs,
};

/// Each texture's name, source file and authored square size. Odd sizes leave partial blocks.
const TEXTURES: [(&str, &str, u32); 7] = [
    ("textures/base", "base.png", 64),
    ("textures/detail", "detail.linear.png", 32),
    ("textures/leaf", "leaf.png", 32),
    ("textures/mask", "mask.linear.png", 20),
    ("textures/crown", "crown.png", 128),
    ("textures/crown_data", "crown_data.linear.png", 64),
    ("textures/unused", "unused.png", 40),
];
/// The only name whose compressed variants are served.
const COMPRESSED: &str = "textures/base";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [output] = args.as_slice() else {
        return Err("usage: draw-residency-store <new output folder>".into());
    };
    let output = Path::new(output);
    let source = output.join("source");
    fs::create_dir_all(source.join("meshes"))?;
    fs::create_dir_all(source.join("textures"))?;
    demo::write_grid_gltf(&source.join("meshes"), "rock", 2, 0.0)?;
    for (index, (_, file, size)) in TEXTURES.iter().enumerate() {
        let shade = u8::try_from(40 + index * 30).unwrap_or(255);
        demo::write_checker_png(
            &source.join("textures").join(file),
            *size,
            [shade, 255 - shade, 90],
        )?;
    }
    let store = output.join("store");
    let mut cooker = Cooker::open(CookConfig {
        source,
        store: store.clone(),
        profiles: Profile::ALL.to_vec(),
        quality: Quality::Fast,
        durability: Durability::Process,
    })?;
    let report = cooker.cook_all()?;
    if !report.failed.is_empty() {
        return Err(format!("cook failed: {:?}", report.failed).into());
    }
    drop(cooker);
    let cas = Cas::open(&store, Durability::Process)?;
    let cooked = cas.store().read_head()?.ok_or("no publication")?;
    let head = demo::publish_edited(&cas, &cooked, cooked.generation + 1, |entry| {
        let texture = TEXTURES.iter().any(|(name, ..)| *name == entry.name);
        if texture && entry.name != COMPRESSED && entry.profile != Profile::Portable {
            ManifestEdit::Drop
        } else {
            ManifestEdit::Keep
        }
    })?;
    let manifest = cas.store().load_manifest(&head)?;
    let mut names = Vec::new();
    for (name, _, size) in TEXTURES {
        let mut variants = Vec::new();
        for profile in Profile::ALL {
            let Some(entry) = manifest.resolve(name, &[profile]) else {
                continue;
            };
            if entry.profile != profile {
                continue;
            }
            let product = Ktx2::open(cas.store().map(&entry.product)?)?;
            let levels = u32::try_from(product.levels().len())?;
            if levels != 32 - size.leading_zeros()
                || product.levels()[0].width != size
                || product.levels()[0].height != size
                || product.is_3d()
                || product.array_layers() > 1
            {
                return Err(format!("{name}: not a full {size}² chain").into());
            }
            let format = product.format();
            let (block_width, block_height) = format.block_dimensions();
            let bytes: u64 = (0..levels)
                .map(|level| {
                    let side = (size >> level).max(1);
                    u64::from(side.div_ceil(block_width))
                        * u64::from(side.div_ceil(block_height))
                        * u64::from(format.block_bytes())
                })
                .sum();
            variants.push(format!(
                "\"{}\":{{\"hash\":\"{}\",\"format\":\"{format:?}\",\"bytes\":{bytes}}}",
                profile.name(),
                entry.product.to_hex()
            ));
        }
        names.push(format!(
            "\"{name}\":{{\"size\":{size},\"variants\":{{{}}}}}",
            variants.join(",")
        ));
    }
    writeln!(
        std::io::stdout().lock(),
        "{{\"head\":{},\"textures\":{{{}}}}}",
        head.generation,
        names.join(",")
    )?;
    Ok(())
}
