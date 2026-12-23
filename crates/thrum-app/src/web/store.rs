//! The one read of an exported cooked store, whose files never change under their addresses.

use std::future::Future;

use thrum_asset::{AssetError, BrowserFetch, DevClient, Fetch, FetchReply};
use thrum_asset_gpu::RemoteFeed;

/// The origin the store client is given; each request it makes is moved beside the publication.
const ORIGIN: &str = "http://exported.store";

/// Read the cooked store of an exported page: its publication record at `publication`, a whole
/// address of any name and path, and its products at `cas/<hash>` beside that record. Everything
/// is read once and nothing is asked again, so any static host serves it.
///
/// A scene's own `create_game_scene` reads its store with this, as the kit's entry for a release
/// page does. A page that follows a cooker's watcher polls a [`DevClient`] instead.
/// # Errors
/// A file that does not arrive, or a record, manifest or product that fails its check.
pub async fn read_exported_store(publication: &str) -> Result<RemoteFeed, AssetError> {
    let store = ExportedStore {
        publication: publication.to_owned(),
    };
    DevClient::new(store, ORIGIN)?
        .poll()
        .await?
        .map(RemoteFeed::new)
        .ok_or(AssetError::Malformed("exported store has no publication"))
}

struct ExportedStore {
    publication: String,
}

impl Fetch for ExportedStore {
    fn get(&self, url: &str) -> impl Future<Output = Result<FetchReply, AssetError>> + use<> {
        let path = url.strip_prefix(ORIGIN).unwrap_or(url);
        let folder = self
            .publication
            .rfind('/')
            .map_or("", |end| &self.publication[..end]);
        if path == "/head" {
            BrowserFetch.get(&self.publication)
        } else {
            BrowserFetch.get(&format!("{folder}{path}"))
        }
    }
}
