#[test]
fn defaults_variants_required_inputs_and_definition_children() {
    crate::fixture("prefab_game", &[]);
}

#[test]
fn family_parameters_share_the_live_directory_without_allocating() {
    let output = crate::fixture("family_directory", &[]);
    print!("{}", String::from_utf8_lossy(&output.stdout));
}
