#[test]
fn restored_coin_field_replaces_the_map_coins_but_not_its_other_glyphs_or_floor() {
    crate::fixture(
        env!("CARGO_BIN_EXE_sdk-fixture-placed-glyphs"),
        &["save-level"],
    );
}
