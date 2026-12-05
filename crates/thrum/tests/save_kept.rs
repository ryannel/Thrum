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

#[test]
fn a_kept_type_must_list_the_required_spawn_component() {
    let output = crate::support::check_game(
        r#"
        use thrum::prelude::*;
        #[derive(Component)] struct Charge;
        prefabs! { const CELL: Prefab<Charge> = "cell"; }
        fn capture(keep: Keep<'_>) -> Kept<Transform2d> { keep.all(CELL) }
        fn main() {}
        "#,
    );
    assert!(!output.status.success());
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    for text in ["missing required spawn component `Charge`", "Kept type"] {
        assert!(
            diagnostic.contains(text),
            "missing {text:?} in {diagnostic}"
        );
    }
}
