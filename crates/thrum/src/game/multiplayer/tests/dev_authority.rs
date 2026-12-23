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
        .use_settings(crate::save::file::KeptFile::at(storage_path.clone()).in_a_test())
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

#[test]
fn multiple_host_dev_edits_and_commit_time_refusal_are_not_dropped() {
    let mut table = TestMatch::setup(match_game).start_match().unwrap();
    table.host().start_recording().unwrap();
    let guest = table.join(Link::default()).unwrap();
    let mut host_dev = attach(table.host());

    table.step_for(seconds(0.25)).unwrap();
    assert!(table.digests_agree());

    // Find the first hero entity so we can edit it, despawn it, and then attempt an edit
    // against the despawned handle in the same burst.
    send(
        &mut host_dev,
        100,
        json!({"request": "entities", "group": {"by": "component", "name": "Hero"}, "limit": 8}),
    );
    table.step_for(seconds(0.05)).unwrap();
    let listed = recv(&mut host_dev);
    let hero_id = listed["result"][0]["entity"]
        .as_str()
        .expect("hero entity id")
        .to_owned();

    // Queue 4 dev edits before the next tick is staged:
    // 1) Set Score = 500
    // 2) Set Hero.health = 250
    // 3) Despawn Hero
    // 4) Set Hero.health = 999 (valid when queued, must fail at commit time after #3 despawns Hero!)
    send(
        &mut host_dev,
        1,
        json!({"request": "set_resource", "name": "Score", "field": ["0"], "value": 500}),
    );
    send(
        &mut host_dev,
        2,
        json!({"request": "set_component", "entity": hero_id, "name": "Hero", "field": ["health"], "value": 250}),
    );
    send(
        &mut host_dev,
        3,
        json!({"request": "despawn", "entity": hero_id}),
    );
    send(
        &mut host_dev,
        4,
        json!({"request": "set_component", "entity": hero_id, "name": "Hero", "field": ["health"], "value": 999}),
    );

    table.step_for(seconds(0.4)).unwrap();

    let r1 = recv(&mut host_dev);
    let r2 = recv(&mut host_dev);
    let r3 = recv(&mut host_dev);
    let r4 = recv(&mut host_dev);

    assert_eq!(r1["id"], 1);
    assert!(r1["error"].is_null(), "edit 1 must succeed: {r1}");
    assert_eq!(r2["id"], 2);
    assert!(r2["error"].is_null(), "edit 2 must succeed: {r2}");
    assert_eq!(r3["id"], 3);
    assert!(r3["error"].is_null(), "edit 3 must succeed: {r3}");
    assert_eq!(r4["id"], 4);
    assert!(
        r4["error"].is_string(),
        "edit 4 targeting despawned entity must return commit-time error: {r4}"
    );

    let t1 = r1["tick"].as_u64().unwrap();
    let t2 = r2["tick"].as_u64().unwrap();
    let t3 = r3["tick"].as_u64().unwrap();
    let t4 = r4["tick"].as_u64().unwrap();
    assert!(
        t1 < t2 && t2 < t3 && t3 < t4,
        "edits must commit on distinct strictly increasing ticks: {t1} {t2} {t3} {t4}"
    );

    // Score >= 500 on both host and guest (tick_score adds feel.speed each tick after Score=500).
    let host_score = table.host().resource::<Score>().unwrap().0;
    let guest_score = table.peer(guest).resource::<Score>().unwrap().0;
    assert!(
        host_score >= 500,
        "Score edit was lost on host: {host_score}"
    );
    assert!(
        guest_score >= 500,
        "Score edit was lost on guest: {guest_score}"
    );
    assert!(table.digests_agree());

    // Recording replays to the exact same digests and score.
    let recording = table.host().finish_recording().expect("recording");
    let replayed = match_game().play_run(recording).unwrap();
    assert_eq!(replayed.digest(), table.host().digest());
    assert_eq!(replayed.resource::<Score>().unwrap().0, host_score);
    println!(
        "multi_edit_batch_verified ticks=({t1},{t2},{t3},{t4}) score={host_score} digest={:016x}",
        replayed.digest()
    );
}

#[test]
fn delayed_windowless_shared_settings_reply_only_after_own_commit() {
    let mut table = TestMatch::setup(match_game)
        .start_match_with_no_window()
        .unwrap();
    table.host().start_recording().unwrap();
    let seat0 = table.join(Link::delayed(seconds(0.06))).unwrap();
    let _seat1 = table.join(Link::default()).unwrap();
    let mut seat0_dev = attach(table.peer(seat0));

    table.step_for(seconds(0.35)).unwrap();
    assert!(table.digests_agree());

    // Send setting #10, step 2 ticks (still in flight over 60ms delay), then send setting #11.
    send(
        &mut seat0_dev,
        10,
        json!({"request": "set_setting", "key": "feel.speed", "value": 6.0}),
    );
    table.step_for(seconds(0.04)).unwrap();
    send(
        &mut seat0_dev,
        11,
        json!({"request": "set_setting", "key": "feel.speed", "value": 9.0}),
    );

    // Step one tick at a time and check each reply at the exact moment it arrives.
    seat0_dev
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(5)))
        .unwrap();
    let mut got_10: Option<(u64, f32)> = None;
    let mut got_11: Option<(u64, f32)> = None;
    for _ in 0..40 {
        table.step_for(seconds(0.02)).unwrap();
        loop {
            let mut line = String::new();
            match seat0_dev.read_line(&mut line) {
                Ok(0) => panic!("dev link closed"),
                Ok(_) => {
                    let msg: Value = serde_json::from_str(&line).unwrap();
                    let speed = table.peer(seat0).resource::<Feel>().unwrap().speed.float();
                    let tick = msg["tick"].as_u64().unwrap();
                    assert!(msg["error"].is_null(), "{msg}");
                    match msg["id"].as_u64() {
                        Some(10) => {
                            assert!(got_11.is_none(), "id 11 replied before id 10: {msg}");
                            assert!(
                                (speed - 6.0).abs() < 0.01,
                                "at id 10 reply tick {tick}, expected feel.speed=6.0, got {speed}"
                            );
                            got_10 = Some((tick, speed));
                        }
                        Some(11) => {
                            assert!(got_10.is_some(), "id 11 replied before id 10: {msg}");
                            assert!(
                                (speed - 9.0).abs() < 0.01,
                                "at id 11 reply tick {tick}, expected feel.speed=9.0, got {speed}"
                            );
                            got_11 = Some((tick, speed));
                        }
                        other => panic!("unexpected reply id {other:?}: {msg}"),
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    break;
                }
                Err(e) => panic!("read error: {e}"),
            }
        }
        if got_10.is_some() && got_11.is_some() {
            break;
        }
    }

    let (t10, _) = got_10.expect("id 10 reply");
    let (t11, _) = got_11.expect("id 11 reply");
    assert!(
        t11 > t10,
        "id 11 must commit strictly after id 10 (t10={t10}, t11={t11})"
    );
    table.step_for(seconds(0.25)).unwrap();
    assert!(table.digests_agree());
    let recording = table.host().finish_recording().expect("recording");
    let replayed = match_game().play_run(recording).unwrap();
    assert_eq!(replayed.digest(), table.host().digest());
    assert_eq!(replayed.resource::<Feel>().unwrap().speed, 9);
    println!(
        "delayed_replies_correlated_verified t10={t10} t11={t11} digest={:016x}",
        replayed.digest()
    );
}

#[test]
fn host_setting_burst_respects_action_limit_and_guest_screen_panel_ignores_shared_edit() {
    let mut table = TestMatch::setup(match_game).start_match().unwrap();
    table.host().start_recording().unwrap();
    let guest = table.join(Link::default()).unwrap();
    let mut host_dev = attach(table.host());

    table.step_for(seconds(0.25)).unwrap();
    assert!(table.digests_agree());

    // 1. Guest in-game panel drag on a shared setting must not fail the frame or change world state,
    // while dev-link / TestScreen edits still refuse.
    #[cfg(feature = "play")]
    {
        table
            .peer(guest)
            .panel_edit_from_screen("feel.speed", &json!(9.0))
            .expect("guest in-game panel edit on shared setting must not fail the frame");
        assert_eq!(table.peer(guest).resource::<Feel>().unwrap().speed, 2);
    }
    assert!(
        table
            .peer(guest)
            .panel_edit("feel.speed", &json!(9.0))
            .is_err(),
        "direct panel_edit / TestScreen edit on guest must still return refusal"
    );

    // 2. Host burst of 10 shared setting edits + 1 dev edit in one turn (> MAX_ACTIONS = 8)
    // must stage across ticks without overflowing SessionError::Input.
    for i in 1_u64..=10 {
        let speed = 1.0 + (i as f64) * 0.8;
        send(
            &mut host_dev,
            i,
            json!({"request": "set_setting", "key": "feel.speed", "value": speed}),
        );
    }
    send(
        &mut host_dev,
        11,
        json!({"request": "set_resource", "name": "Score", "field": ["0"], "value": 777}),
    );

    table.step_for(seconds(0.4)).unwrap();

    let mut last_tick = 0_u64;
    for expected_id in 1_u64..=11 {
        let reply = recv(&mut host_dev);
        assert_eq!(reply["id"], expected_id, "unexpected reply order: {reply}");
        assert!(reply["error"].is_null(), "burst edit failed: {reply}");
        let tick = reply["tick"].as_u64().unwrap();
        assert!(
            tick >= last_tick,
            "ticks must be non-decreasing: {last_tick} -> {tick}"
        );
        last_tick = tick;
    }

    assert_eq!(table.host().resource::<Feel>().unwrap().speed, 9);
    assert!(table.host().resource::<Score>().unwrap().0 >= 777);
    assert!(table.digests_agree());

    let recording = table.host().finish_recording().expect("recording");
    let replayed = match_game().play_run(recording).unwrap();
    assert_eq!(replayed.digest(), table.host().digest());
    assert_eq!(replayed.resource::<Feel>().unwrap().speed, 9);
    println!(
        "burst_and_guest_panel_verified last_tick={last_tick} digest={:016x}",
        replayed.digest()
    );
}

#[test]
fn code_reload_in_match_is_refused_with_reason() {
    let mut table = TestMatch::new(match_game).unwrap();
    let _guest = table.join(Link::default()).unwrap();
    table.step_for(seconds(0.1)).unwrap();
    let mut host_dev = attach(table.host());
    send(&mut host_dev, 1, json!({"request": "take_reload_handoff"}));
    table.step_for(seconds(0.05)).unwrap();
    let reply = recv(&mut host_dev);
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["error_code"], "T0312", "expected T0312: {reply}");
    let error = reply["error"].as_str().unwrap_or("");
    assert!(
        error.contains("match") && error.contains("same rules"),
        "expected match refusal reason: {error}"
    );
    println!("code_reload_match_refused_verified");
}
