//! WP24: textures chosen for the opened device, its replacement and named refusals, on Metal.
//!
//! One device case runs every part in turn, so the suite holds one slot of the device-test count.

// Test modules, so their reports print as a test's would.
#[cfg(test)]
mod errors;
#[cfg(test)]
mod recovery;
#[cfg(test)]
mod selection;
mod support;

/// Each part opens its own devices through the shared gate and skips without a GPU.
#[test]
fn texture_profiles_select_recover_and_refuse_on_metal() {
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
