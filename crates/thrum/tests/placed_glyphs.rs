#[test]
fn typed_glyph_spawns_keep_placement_order_through_replay_and_check_the_rules_module() {
    let output = crate::prefabs::rustc(include_str!("fixtures/placed_glyphs.rs.in"), true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
