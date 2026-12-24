//! The cooked store an export carries: the current publication only, with nothing older.

use std::{fs, path::Path};

use thrum_asset::{AssetStore, ContentHash, portable_download};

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

/// How large a copied store is.
#[derive(Default)]
pub(super) struct Copied {
    /// The bytes written.
    pub(super) bytes: u64,
    /// Those that a page fetches before its game starts. A store may hold a product in several
    /// forms, and a page takes the one that every device reads.
    pub(super) fetched: u64,
}

/// Copy the current publication of `from` to the new folder `to`.
pub(super) fn copy(from: &Path, to: &Path, layout: Layout) -> Result<Copied> {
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
    let record = head.encode();
    let mut fetched = record.len() as u64 + portable_download(&manifest);
    let target = AssetStore::new(to);
    let (head_path, mut bytes) = match layout {
        Layout::Native => (target.head_path(), 0),
        Layout::Static => (to.join("head"), 0),
    };
    fs::create_dir_all(to)?;
    fs::write(&head_path, record)?;
    bytes += record.len() as u64;
    for product in products {
        let destination = match layout {
            Layout::Native => target.product_path(&product),
            Layout::Static => to.join("cas").join(product.to_hex()),
        };
        fs::create_dir_all(destination.parent().ok_or("a product folder")?)?;
        let size = fs::copy(source.product_path(&product), &destination)?;
        bytes += size;
        if product == head.manifest {
            fetched += size;
        }
    }
    Ok(Copied { bytes, fetched })
}

#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        pin::pin,
        task::{Context, Poll, Waker},
    };

    use thrum_asset::{AssetError, DevClient, Fetch, FetchReply, ProductBytes, Profile};
    use thrum_cook::{CookConfig, Cooker, Durability, Quality};

    use super::*;

    /// A page's files on the disk, and the bytes that were asked of them.
    struct Folder<'a>(&'a Path, Cell<u64>);

    impl<'a> Fetch for &'a Folder<'a> {
        fn get(
            &self,
            url: &str,
        ) -> impl Future<Output = std::result::Result<FetchReply, AssetError>> + use<'a> {
            let path = url.trim_start_matches("http://page/");
            let file = fs::read(self.0.join(path)).expect("a file of the export");
            self.1.set(self.1.get() + file.len() as u64);
            let body = ProductBytes::copy_from(&file);
            std::future::ready(Ok(FetchReply { status: 200, body }))
        }
    }

    /// The page's bar stood still at nearly full while a game with more art than program fetched it,
    /// because the art was not in what the page expected.
    #[test]
    fn the_page_is_told_the_bytes_that_its_game_fetches() {
        let root = std::env::temp_dir().join(format!("thrum-export-store-{}", std::process::id()));
        let _stale = fs::remove_dir_all(&root);
        let source = root.join("assets");
        fs::create_dir_all(source.join("textures")).expect("sources");
        let speckled = image::RgbaImage::from_fn(64, 64, |x, y| {
            let [red, green, blue, _] = (x * 7919 + y * 104_729)
                .wrapping_mul(2_654_435_761)
                .to_le_bytes();
            image::Rgba([red, green, blue, 255])
        });
        speckled
            .save(source.join("textures/a.png"))
            .expect("a picture");
        let mut cooker = Cooker::open(CookConfig {
            source,
            store: root.join("cooked"),
            profiles: Profile::ALL.to_vec(),
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("a cooker");
        cooker.cook_all().expect("a store");

        let served = root.join("store");
        let copied = copy(&root.join("cooked"), &served, Layout::Static).expect("an export");
        let folder = Folder(&served, Cell::new(0));
        let mut client = DevClient::new(&folder, "http://page").expect("a client");
        let read = pin!(client.poll()).poll(&mut Context::from_waker(Waker::noop()));
        assert!(matches!(read, Poll::Ready(Ok(Some(_)))), "the game's store");
        assert_eq!(copied.fetched, folder.1.get());
        assert!(copied.fetched > 16_000, "the picture is in it");
        assert!(
            copied.fetched < copied.bytes,
            "other devices' forms are not"
        );
        fs::remove_dir_all(&root).expect("clean up");
    }
}
