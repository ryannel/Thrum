#[test]
fn defaults_variants_required_inputs_and_definition_children() {
    crate::fixture(env!("CARGO_BIN_EXE_sdk-fixture-prefab-game"), &[]);
}

#[test]
fn family_parameters_share_the_live_directory_without_allocating() {
    let output = crate::fixture(env!("CARGO_BIN_EXE_sdk-fixture-family-directory"), &[]);
    print!("{}", String::from_utf8_lossy(&output.stdout));
}
