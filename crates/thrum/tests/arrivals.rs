#[test]
fn arriving_players_and_bots_land_with_their_children_and_events() {
    let result = crate::prefabs::rustc(include_str!("fixtures/player_arrivals.rs.in"), true);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
