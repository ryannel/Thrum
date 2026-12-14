//! The reference trek's world digest of every tick and its witnesses.

use serde_json::json;

fn report(result: &trek_3d::TraceResult, store: Option<serde_json::Value>) -> String {
    let timeline: Vec<String> = result
        .timeline()
        .into_iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    let w = result.witnesses;
    let mut out = json!({
        "timeline": timeline,
        "witnesses": {
            "built_on_demand": w.built_on_demand,
            "stale_replaced": w.stale_replaced,
            "incomplete_extended": w.incomplete_extended,
            "changed_rewinds": w.changed_rewinds,
            "abandoned_usable": w.abandoned_usable,
            "abandoned_generation": w.abandoned_generation,
        },
        "parallel_jobs": result.parallel_jobs,
    });
    if let Some(store) = store {
        out["store"] = store;
    }
    out.to_string()
}

/// Run the recorded trek, straight with corrected orders or with its
/// rewinds, serially or with the rules scheduled in parallel, and return
/// every tick's world digest and the witness counts as JSON.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn trek(straight: bool, parallel: bool) -> String {
    report(&trek_3d::run(straight, parallel), None)
}

fn stored(straight: bool, parallel: bool, tiles: crate::CookedTiles) -> String {
    let products = tiles.nav_tiles();
    let result = trek_3d::run_with_store(straight, parallel, Some(std::sync::Arc::new(tiles)));
    let counts = crate::store::counts(&result.store, products);
    report(&result, Some(counts))
}

/// [`trek`] with its tile store connected to the cooked store at `root`,
/// with the store's counts.
///
/// # Errors
/// The cooked store cannot be read.
#[cfg(not(target_arch = "wasm32"))]
pub fn trek_stored(
    straight: bool,
    parallel: bool,
    root: &std::path::Path,
) -> Result<String, crate::StoreError> {
    Ok(stored(straight, parallel, crate::CookedTiles::open(root)?))
}

/// [`trek`] in the browser, with its tile store connected to the manifest
/// and products of the store the Mac cooked, each given in hexadecimal.
///
/// # Panics
/// If the given store is refused.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn trek_stored(straight: bool, parallel: bool, manifest: &str, products: &str) -> String {
    let tiles = crate::CookedTiles::given(manifest, products).expect("the cooked store is read");
    stored(straight, parallel, tiles)
}
