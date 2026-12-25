/// One of this repository's own examples compiles the engine with itself, and its saves still reach
/// the running game.
#[cfg(target_os = "macos")]
#[test]
fn an_example_of_the_repository_reloads_its_saves() {
    use super::{Cargo, GameCommand, Mode, development, editor, mac_reload, startup_jobs};
    use serde_json::json;

    let scratch = thrum_test_support::Scratch::new("example-reload");
    let root = scratch.path();
    let package = |id: &str, kind: &str| {
        json!({"id": id, "name": id, "source": null, "targets": [{"kind": [kind]}],
            "manifest_path": root.join(id).join("Cargo.toml")})
    };
    let metadata = json!({
        "packages": [package("skylark", "bin"), package("thrum-engine", "lib")],
        "resolve": {"nodes": [{"id": "skylark", "deps": [{"pkg": "thrum-engine"}]}]},
    });
    let example = Cargo {
        directory: root,
        game: &metadata["packages"][0],
        metadata: &metadata,
        assets: &crate::catalog::Assets::empty(root),
        legacy: Some(root),
        structured_findings: false,
        agent: false,
        launch_jobs: None,
        web: None,
        compiler: "rustc".into(),
        path: None,
        engine: crate::engine::Settings::default(),
    };
    let command = |mode| GameCommand {
        mode,
        ..GameCommand::default()
    };
    assert!(mac_reload::is_whole(&example));
    for mode in [Mode::Mac, Mode::Offscreen, Mode::Web] {
        let command = command(mode);
        assert!(development(&example, &command) && editor(&example, &command));
    }
    // It is one program, so there is no second build for the first to share the computer with.
    assert_eq!(startup_jobs(&example, &command(Mode::Mac)), None);
    assert!(!development(&example, &command(Mode::Ios)));
}
