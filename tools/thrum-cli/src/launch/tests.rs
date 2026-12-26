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

/// Agents play at the same time as each other and as the player.
#[test]
fn an_agents_game_has_slots_of_its_own_unless_it_names_some() {
    use super::{GameCommand, Mode, SLOTS, Session, slots_of};
    use serde_json::json;

    let scratch = thrum_test_support::Scratch::new("own-slots");
    let output = scratch.path();
    let package = json!("marble");
    let sessions = [(); 2].map(|()| Session::new(output).expect("a session"));
    let agent = |mode| GameCommand {
        mode,
        mcp: true,
        ..GameCommand::default()
    };
    for mode in [Mode::Offscreen, Mode::Mac] {
        let [first, second] = sessions
            .each_ref()
            .map(|session| slots_of(&agent(mode), &package, output, session).expect("slots"));
        assert_ne!(first, second);
        for slots in [first, second] {
            assert!(!slots.exists());
            assert!(sessions.iter().any(|session| slots.starts_with(&session.0)));
        }
    }
    let of = |command: &GameCommand| slots_of(command, &package, output, &sessions[0]);
    let players = GameCommand {
        saves: crate::args::Saves::Player,
        ..agent(Mode::Offscreen)
    };
    assert!(of(&players).is_some_and(|slots| slots.ends_with("Thrum/marble")));
    let named = GameCommand {
        game_args: vec![SLOTS.into(), "/saves".into()],
        ..agent(Mode::Mac)
    };
    assert_eq!(of(&named), Some("/saves".into()));
    // A person's run without a window goes on with what the last one saved, and a window's game,
    // a page and a replay find theirs without the tool.
    let person = |mode| GameCommand {
        mode,
        ..GameCommand::default()
    };
    assert_eq!(of(&person(Mode::Offscreen)), Some(output.join("slots")));
    assert_eq!(of(&person(Mode::Mac)), None);
    assert_eq!(of(&agent(Mode::Web)), None);
    let replay = GameCommand {
        replay: Some("play.run".into()),
        ..agent(Mode::Offscreen)
    };
    assert_eq!(of(&replay), None);
}
