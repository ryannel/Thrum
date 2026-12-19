//! The cooked store an export carries: the current publication only, with nothing older.

use std::{fs, path::Path};

use thrum_asset::{AssetStore, ContentHash};

use crate::Result;

/// How the copied store is laid out.
#[derive(Clone, Copy)]
pub(super) enum Layout {
    /// As the engine maps it on a device: `HEAD` and `cas/<2>/<hash>`.
    Native,
    /// As a page fetches it from any static host: `head` and `cas/<hash>`, the addresses the
    /// store client asks for.
    Static,
}

/// Copy the current publication of `from` to the new folder `to`, returning the bytes written.
pub(super) fn copy(from: &Path, to: &Path, layout: Layout) -> Result<u64> {
    let source = AssetStore::new(from);
    let head = source
        .read_head()?
        .ok_or("the cooked store has no publication; run thrum run to cook the assets")?;
    let manifest = source.load_manifest(&head)?;
    let mut products: Vec<ContentHash> = manifest
        .entries()
        .map(|entry| entry.product)
        .chain([head.manifest])
        .collect();
    products.sort_unstable_by_key(|hash| hash.to_hex());
    products.dedup();
    let target = AssetStore::new(to);
    let (head_path, mut bytes) = match layout {
        Layout::Native => (target.head_path(), 0),
        Layout::Static => (to.join("head"), 0),
    };
    fs::create_dir_all(to)?;
    fs::write(&head_path, head.encode())?;
    bytes += head.encode().len() as u64;
    for product in products {
        let destination = match layout {
            Layout::Native => target.product_path(&product),
            Layout::Static => to.join("cas").join(product.to_hex()),
        };
        fs::create_dir_all(destination.parent().ok_or("a product folder")?)?;
        bytes += fs::copy(source.product_path(&product), &destination)?;
    }
    Ok(bytes)
}
