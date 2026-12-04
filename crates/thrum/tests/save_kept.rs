#[test]
fn round_trip_the_kept_prefab_families_and_record_size() {
    let output = crate::fixture(
        env!("CARGO_BIN_EXE_sdk-fixture-prefab-game"),
        &["save-kept"],
    );
    let text = String::from_utf8(output.stdout).expect("fixture report");
    assert!(text.contains("1000 kept entities:"));
    print!("{text}");
}
