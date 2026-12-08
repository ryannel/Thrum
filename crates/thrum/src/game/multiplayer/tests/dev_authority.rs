use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

use serde_json::{Value, json};

use crate::{Link, Multiplayer, TestGame, TestMatch, prelude::*};

#[derive(Settings)]
struct Feel {
    #[slider(1.0..=10.0, default = 2.0, label = "Speed")]
    speed: Num,
}

#[derive(Settings)]
struct Look {
    #[slider(0.0..=100.0, default = 10.0, label = "Tint")]
    tint: f32,
}

#[derive(Resource, Default)]
struct Score(u32);

#[derive(Component)]
struct Hero {
    health: i32,
}

#[derive(Scene, Default)]
struct Arena;

fn spawn_hero(_: Joined) -> impl Spawn {
    (Transform2d::at(0, 0), Hero { health: 80 })
}

#[expect(
    clippy::needless_pass_by_value,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "rule system parameter and bounded non-negative speed"
)]
fn tick_score(mut score: ResMut<'_, Score>, feel: Res<'_, Feel>) {
    score.0 = score
        .0
        .wrapping_add(feel.speed.float().round().max(0.0) as u32);
}

#[derive(Clone, Default)]
struct ShownTint(f32);

#[expect(clippy::needless_pass_by_value, reason = "frame rule parameter")]
fn draw_arena(look: Screen<'_, Look>, mut shown: Screen<'_, ShownTint>) {
    shown.0 = look.tint;
}

fn arena(scene: &mut Scene<Arena>) {
    scene.players().spawn(spawn_hero);
    scene.rules(tick_score);
    scene.each_frame(draw_arena);
}

fn match_game() -> Game {
    Game::new("Authority")
        .add(crate::RulesModule::declared(
            module_path!(),
            module_path!(),
            Some("dev-authority-rehearsal"),
            None,
            (None, None, "dev-authority", None),
        ))
        .multiplayer(Multiplayer::players(1..=4))
        .component::<Hero>()
        .settings::<Feel>()
        .local_settings::<Look>()
        .resource(Score(0))
        .scene(arena)
}

fn attach(game: &mut TestGame) -> BufReader<TcpStream> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    game.__dev_connect(listener.local_addr().unwrap()).unwrap();
    let (stream, _) = listener.accept().unwrap();
    stream.set_nodelay(true).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    BufReader::new(stream)
}

fn send(stream: &mut BufReader<TcpStream>, id: u64, mut request: Value) {
    request["id"] = Value::from(id);
    let mut line = request.to_string();
    line.push('\n');
    stream.get_mut().write_all(line.as_bytes()).unwrap();
}

fn recv(stream: &mut BufReader<TcpStream>) -> Value {
    let mut line = String::new();
    assert_ne!(stream.read_line(&mut line).unwrap(), 0, "dev link closed");
    serde_json::from_str(&line).unwrap()
}

#[test]
fn host_and_guest_authority_and_recording_replay() {
    let mut table = TestMatch::new(match_game).unwrap();
    table.host().start_recording().unwrap();
    let guest = table.join(Link::default()).unwrap();
    table.step_for(seconds(0.25)).unwrap();
    assert!(table.digests_agree());

    let mut host_dev = attach(table.host());
    let mut guest_dev = attach(table.peer(guest));

    // Guest dev edit and shared setting are both refused with clear reasons.
    send(
        &mut guest_dev,
        1,
        json!({"request": "set_setting", "key": "feel.speed", "value": 7.0}),
    );
    send(
        &mut guest_dev,
        2,
        json!({"request": "set_resource", "name": "Score", "field": ["0"], "value": 999}),
    );
    table.step_for(seconds(0.1)).unwrap();

    let r1 = recv(&mut guest_dev);
    assert_eq!(r1["id"], 1);
    assert!(
        r1["error"]
            .as_str()
            .is_some_and(|e| e.contains("only the host")),
        "expected guest shared-setting refusal: {r1}"
    );
    let r2 = recv(&mut guest_dev);
    assert_eq!(r2["id"], 2);
    assert!(
        r2["error"]
            .as_str()
            .is_some_and(|e| e.contains("only the host")),
        "expected guest dev-edit refusal: {r2}"
    );
    assert_eq!(table.host().resource::<Feel>().unwrap().speed, 2);
    assert_eq!(table.peer(guest).resource::<Feel>().unwrap().speed, 2);

    // Host shared setting and dev edit are admitted at a tick on every machine.
    let before_tick = table.host().committed_tick();
    send(
        &mut host_dev,
        10,
        json!({"request": "set_setting", "key": "feel.speed", "value": 6.0}),
    );
    send(
        &mut host_dev,
        11,
        json!({"request": "set_resource", "name": "Score", "field": ["0"], "value": 500}),
    );
    table.step_for(seconds(0.35)).unwrap();

    let h10 = recv(&mut host_dev);
    let h11 = recv(&mut host_dev);
    assert_eq!(h10["id"], 10);
    assert!(h10["error"].is_null(), "{h10}");
    assert!(h10["tick"].as_u64().unwrap() > before_tick, "{h10}");
    assert_eq!(h11["id"], 11);
    assert!(h11["error"].is_null(), "{h11}");
    assert!(h11["tick"].as_u64().unwrap() > before_tick, "{h11}");

    assert_eq!(table.host().resource::<Feel>().unwrap().speed, 6);
    assert_eq!(table.peer(guest).resource::<Feel>().unwrap().speed, 6);
    assert!(table.host().resource::<Score>().unwrap().0 >= 500);
    assert!(table.peer(guest).resource::<Score>().unwrap().0 >= 500);
    assert!(table.digests_agree());

    // The match recording holds both edits and replays to the same committed digests.
    let recording = table.host().finish_recording().expect("recording");
    let replayed = match_game().play_run(recording).unwrap();
    assert_eq!(replayed.digest(), table.host().digest());
    assert_eq!(replayed.resource::<Feel>().unwrap().speed, 6);
    println!(
        "authority_and_recording_verified host_digest={:016x} tick={}",
        replayed.digest(),
        replayed.committed_tick()
    );
}

#[test]
fn local_setting_changes_peer_screen_and_persists_without_stepping_or_recording() {
    let mut table = TestMatch::new(match_game).unwrap();
    table.host().start_recording().unwrap();
    let guest = table.join(Link::default()).unwrap();
    table.step_for(seconds(0.25)).unwrap();
    assert!(table.digests_agree());

    let storage_path =
        std::env::temp_dir().join(format!("thrum-wp31-local-{}.json", std::process::id()));
    drop(std::fs::remove_file(&storage_path));
    table
        .peer(guest)
        .use_settings_file(storage_path.clone())
        .unwrap();

    let mut guest_dev = attach(table.peer(guest));
    let tick_before = table.peer(guest).committed_tick();
    let digest_before = table.peer(guest).digest();
    let host_before = table
        .host()
        .screen()
        .settings_panel()
        .unwrap()
        .value("look.tint")
        .unwrap()
        .json();

    send(
        &mut guest_dev,
        1,
        json!({"request": "set_setting", "key": "look.tint", "value": 42.0}),
    );
    guest_dev
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(10)))
        .unwrap();
    let reply: Value =
        thrum_test_support::wait::until("local setting reply", Duration::from_secs(3), || {
            assert!(table.peer(guest).__dev_pump());
            let mut line = String::new();
            match guest_dev.read_line(&mut line) {
                Ok(0) => panic!("dev link closed"),
                Ok(_) => Some(serde_json::from_str(&line).unwrap()),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    None
                }
                Err(e) => panic!("dev link read error: {e}"),
            }
        });
    assert!(reply["error"].is_null(), "{reply}");
    assert_eq!(
        reply["tick"].as_u64(),
        Some(tick_before),
        "local setting must not step a tick"
    );
    assert_eq!(table.peer(guest).committed_tick(), tick_before);
    assert_eq!(table.peer(guest).digest(), digest_before);

    // Agrees with the peer's own panel.
    let panel_val = table
        .peer(guest)
        .screen()
        .settings_panel()
        .unwrap()
        .value("look.tint")
        .unwrap()
        .json();
    assert_eq!(panel_val.as_f64(), Some(42.0));

    // Changes the peer's screen in its next picture.
    table.peer(guest).screen().picture(true).unwrap();
    assert_eq!(
        table
            .peer(guest)
            .screen
            .setting_clone::<ShownTint>()
            .unwrap_or_default()
            .0,
        42.0
    );

    // Persists in that machine's storage.
    let stored = std::fs::read_to_string(&storage_path).unwrap();
    assert!(
        stored.contains("42"),
        "expected persisted tint=42: {stored}"
    );
    drop(std::fs::remove_file(&storage_path));

    // Leaves the host's value unchanged.
    let host_after = table
        .host()
        .screen()
        .settings_panel()
        .unwrap()
        .value("look.tint")
        .unwrap()
        .json();
    assert_eq!(host_after, host_before);

    // Absent from the match's recording, which replays to the exact same digest.
    let recording = table.host().finish_recording().expect("recording");
    let temp_rec = std::env::temp_dir().join(format!("thrum-wp31-rec-{}.run", std::process::id()));
    recording.write(&temp_rec).unwrap();
    let encoded = std::fs::read_to_string(&temp_rec).unwrap();
    drop(std::fs::remove_file(&temp_rec));
    assert!(
        !encoded.contains("Look"),
        "local setting must not appear in recording"
    );
    let replayed = match_game().play_run(recording).unwrap();
    assert_eq!(replayed.digest(), table.host().digest());
    println!(
        "local_setting_verified peer_tint=42.0 tick={tick_before} digest={digest_before:016x}"
    );
}

#[test]
fn windowless_match_admits_lowest_seat_shared_setting_and_refuses_others_and_dev_edits() {
    let mut table = TestMatch::setup(match_game)
        .start_match_with_no_window()
        .unwrap();
    table.host().start_recording().unwrap();
    let seat0 = table.join(Link::default()).unwrap();
    let seat1 = table.join(Link::default()).unwrap();
    table.step_for(seconds(0.3)).unwrap();
    assert!(table.digests_agree());

    let mut seat0_dev = attach(table.peer(seat0));
    let mut seat1_dev = attach(table.peer(seat1));

    // Non-lowest seat shared setting and any dev edit are refused with reasons.
    send(
        &mut seat1_dev,
        1,
        json!({"request": "set_setting", "key": "feel.speed", "value": 9.0}),
    );
    send(
        &mut seat1_dev,
        2,
        json!({"request": "set_resource", "name": "Score", "field": ["0"], "value": 123}),
    );
    send(
        &mut seat0_dev,
        3,
        json!({"request": "set_resource", "name": "Score", "field": ["0"], "value": 123}),
    );
    table.step_for(seconds(0.1)).unwrap();

    let s1_setting = recv(&mut seat1_dev);
    assert!(
        s1_setting["error"]
            .as_str()
            .is_some_and(|e| e.contains("lowest seat")),
        "expected non-lowest seat shared-setting refusal: {s1_setting}"
    );
    let s1_edit = recv(&mut seat1_dev);
    assert!(
        s1_edit["error"]
            .as_str()
            .is_some_and(|e| e.contains("windowless host")),
        "expected seat1 dev-edit refusal: {s1_edit}"
    );
    let s0_edit = recv(&mut seat0_dev);
    assert!(
        s0_edit["error"]
            .as_str()
            .is_some_and(|e| e.contains("windowless host")),
        "expected seat0 dev-edit refusal: {s0_edit}"
    );

    // Lowest seat's shared setting is admitted at one tick on every machine and held by recording.
    let before = table.host().committed_tick();
    send(
        &mut seat0_dev,
        4,
        json!({"request": "set_setting", "key": "feel.speed", "value": 8.0}),
    );
    table.step_for(seconds(0.35)).unwrap();

    let s0_setting = recv(&mut seat0_dev);
    assert_eq!(s0_setting["id"], 4);
    assert!(s0_setting["error"].is_null(), "{s0_setting}");
    assert!(
        s0_setting["tick"].as_u64().unwrap() > before,
        "{s0_setting}"
    );

    assert_eq!(table.host().resource::<Feel>().unwrap().speed, 8);
    assert_eq!(table.peer(seat0).resource::<Feel>().unwrap().speed, 8);
    assert_eq!(table.peer(seat1).resource::<Feel>().unwrap().speed, 8);
    assert!(table.digests_agree());

    let recording = table.host().finish_recording().expect("recording");
    let replayed = match_game().play_run(recording).unwrap();
    assert_eq!(replayed.digest(), table.host().digest());
    assert_eq!(replayed.resource::<Feel>().unwrap().speed, 8);
    println!(
        "windowless_match_authority_verified feel_speed=8 digest={:016x}",
        replayed.digest()
    );
}
