//! WP24: textures chosen for the opened device, its replacement and named refusals, on Metal.
//!
//! COOKED-DRAW WP7.2 adds the submitted generation's sampled texture total, with `draw-probe`.
//!
//! One device case runs every part in turn, so the suite holds one slot of the device-test count.

// Test modules, so their reports print as a test's would.
#[cfg(test)]
mod errors;
#[cfg(test)]
mod recovery;
#[cfg(test)]
#[cfg(feature = "draw-probe")]
mod residency;
#[cfg(test)]
mod selection;
mod support;

/// Each part opens its own devices through the shared gate and skips without a GPU.
#[test]
fn texture_profiles_select_recover_and_refuse_on_metal() {
    // `THRUM_TEXTURE_PARTS=residency` runs only COOKED-DRAW WP7.2's part.
    let only = std::env::var("THRUM_TEXTURE_PARTS").ok();
    #[cfg(feature = "draw-probe")]
    {
        residency::draw_residency_matches_independent_sums_on_metal();
        println!("texture_profiles: residency passed");
    }
    if only.as_deref() == Some("residency") {
        #[cfg(not(feature = "draw-probe"))]
        panic!("the residency part needs draw-probe");
        #[cfg(feature = "draw-probe")]
        return;
    }
    selection::texture_profiles_selection_binds_the_fetched_variant_for_every_offer();
    println!("texture_profiles: selection passed");
    for scene in [
        recovery::Scene::Placement,
        recovery::Scene::Row,
        recovery::Scene::Skin,
    ] {
        recovery::texture_profiles_recovery_replaces_variants_at_a_fixed_head(scene);
        println!("texture_profiles: recovery passed with a {scene:?}");
    }
    errors::texture_profiles_errors_name_the_missing_product_from_a_local_store();
    errors::texture_profiles_errors_name_the_missing_product_from_a_remote_feed();
    errors::texture_profiles_errors_refuse_a_compressed_only_texture_on_a_portable_device();
    println!("texture_profiles: errors passed");
}
