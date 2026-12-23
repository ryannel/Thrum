//! Showcase gameplay and simulation running with the proving ground compiled out.
//! That build holds this file, `exit_scene` and `simulation`; every other module needs `proving`.

#[test]
fn showcase_builds_its_authored_world() {
    let world = v1_game::exit_authority().expect("showcase world");
    assert_eq!(world.tick(), 0);
    assert!(v1_game::controls::GameControls::new().is_ok());
}
