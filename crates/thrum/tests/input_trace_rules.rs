#[cfg(all(feature = "dev", feature = "ui"))]
use serde_json::Value;
use thrum::{RulesModule, prelude::*};
#[derive(Actions)]
struct Walk {
    #[bind(Keys::A_D)]
    x: Axis,
}
#[derive(Resource, Default)]
struct Total(u32);
#[cfg(all(feature = "dev", feature = "ui"))]
#[derive(Phase)]
enum PhaseId {
    A,
    B,
}
#[cfg(all(feature = "dev", feature = "ui"))]
#[derive(Resource, Default)]
struct Pair(Option<(Entity, Entity)>);
#[cfg(all(feature = "dev", feature = "ui"))]
#[derive(Event)]
struct Signal(u32);

#[cfg(all(feature = "dev", feature = "ui"))]
#[derive(Content)]
struct Room {
    tiles: Tilemap,
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[derive(Actions)]
struct Flare {
    #[bind(Key::F)]
    signal: Button,
}
#[cfg(all(feature = "dev", feature = "ui"))]
#[derive(Component)]
struct Frozen;
#[cfg(all(feature = "dev", feature = "ui"))]
#[derive(Component)]
struct Fuse {
    ticks: u32,
}
#[cfg(all(feature = "dev", feature = "ui"))]
#[derive(Save)]
struct Checkpoint(u32);
mod rules {
    use super::*;
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn passive(_: &Walk, _: Inputs<'_, Flare>) {}
    #[cfg(all(feature = "dev", feature = "ui"))]
    #[expect(clippy::needless_pass_by_value, reason = "rule parameter")]
    pub(super) fn check(_: &Walk, flare: Inputs<'_, Flare>, mut total: ResMut<'_, Total>) {
        if flare.of(Player::FIRST).signal.pressed {
            total.0 += 1;
        }
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    #[expect(clippy::needless_pass_by_value, reason = "rule parameter")]
    pub(super) fn twice(_: &Walk, all: Inputs<'_, Walk>) {
        let _walk = all.of(Player::FIRST);
    }

    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn build(
        room: Content<'_, Room>,
        mut level: LevelMut2d<'_>,
        mut entities: Entities<'_>,
        mut events: Emit<'_, Signal>,
    ) {
        level
            .add_tiles(&room.get(test_id("room")).tiles, vec2(0, 0))
            .drawn_with("board");
        entities.spawn((
            Transform2d::at(1, 1),
            Sprite::named("board/man"),
            Sound::looping(SoundAsset::new("loop")),
        ));
        events.send(Signal(1));
    }
    pub(super) fn player() -> impl Spawn {
        (Transform2d::at(0, 0), Shape2d::circle(1))
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn jump(tick: Tick, at: Single<'_, &mut Transform2d>) {
        let at = at.into_inner();
        if tick.number() == Tick::test(2).number() {
            at.teleport(vec2(12, 4));
        } else {
            at.position.x += num(1.0);
        }
    }
    pub(super) fn walk(at: &mut Transform2d, actions: &Walk) {
        at.position.x += *actions.x;
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn spawn(mut entities: Entities<'_>, mut pair: ResMut<'_, Pair>) {
        let a = entities.spawn((Transform2d::at(0, 0), Shape2d::circle(1)));
        let b = entities.spawn((Transform2d::at(3, 0),));
        pair.0 = Some((a, b));
    }
    #[expect(clippy::needless_pass_by_value, reason = "rule parameter")]
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn attach(
        mut entities: Entities<'_>,
        pair: Res<'_, Pair>,
        mut events: Emit<'_, Signal>,
    ) {
        let (a, b) = pair.0.expect("spawned pair");
        entities.attach(b).to(a).keep_world();
        entities.disable(b);
        events.send(Signal(17));
    }
    #[expect(clippy::needless_pass_by_value, reason = "rule parameter")]
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn enable(mut entities: Entities<'_>, pair: Res<'_, Pair>) {
        let (_, b) = pair.0.expect("spawned pair");
        entities.enable(b);
    }
    #[expect(clippy::needless_pass_by_value, reason = "rule parameter")]
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn remove(mut entities: Entities<'_>, pair: Res<'_, Pair>) {
        let (_, b) = pair.0.expect("spawned pair");
        entities.despawn(b);
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn solid(mut level: LevelMut2d<'_>) {
        level.add_rect(Rect::new(vec2(1, 2), vec2(4, 3)), Layer::new("walls"));
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn change(mut phase: PhaseMut<'_, PhaseId>) {
        phase.go_to(PhaseId::B);
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn no() -> bool {
        false
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn fast() {}
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn slow() {}
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn late() {}
    pub(super) fn count(mut total: ResMut<'_, Total>) {
        total.0 += 1;
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    #[expect(clippy::needless_pass_by_value, reason = "rule parameter")]
    pub(super) fn thaw(
        at: Query<'_, (&mut Transform2d, &Fuse), With<Frozen>>,
        heard: Events<'_, Signal>,
    ) {
        assert!(at.iter().next().is_none() && heard.read().next().is_none());
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    #[expect(clippy::needless_pass_by_value, reason = "rule parameter")]
    pub(super) fn look(at: Query<'_, &Transform2d, Without<Frozen>>) {
        assert_eq!(at.iter().count(), 2);
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn first(tick: Tick) -> bool {
        tick.number() == Tick::test(1).number()
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn furnish(mut entities: Entities<'_>) {
        entities.spawn((Frozen, Fuse { ticks: 3 }));
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn seat(mut players: PlayersMut<'_>) {
        if players.count() == 1 {
            players.add_bot().expect("free seat");
        }
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn drive(players: Players<'_>, mut input: BotInputs<'_, Walk>, tick: Tick) {
        if tick.number() == Tick::test(2).number() {
            let bot = players.iter().last().expect("the bot");
            input.set(
                bot,
                Walk {
                    x: Axis::of(num(1.0)),
                },
            );
        }
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn ask(mut offers: Offers<'_, u32>, tick: Tick) {
        if tick.number() == Tick::test(2).number() {
            offers.open(Offer::to(Player::FIRST).choices([7, 8]));
        }
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn bank(mut saving: Saving<'_>, tick: Tick) {
        if tick.number() == Tick::test(2).number() {
            saving.request::<Checkpoint>(Slot::AUTO);
        }
    }
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(super) fn checkpoint() -> Checkpoint {
        Checkpoint(1)
    }
}
fn base() -> thrum::NewGame {
    Game::new("Walk")
        .add(RulesModule::declared(
            module_path!(),
            "crate::input_trace_rules::rules",
            Some("walk"),
            None,
            (None, None, "it", None),
        ))
        .component::<Transform2d>()
        .component::<Shape2d>()
        .resource(Total::default())
}
fn description() -> Game {
    base().scene(|scene: &mut Scene| {
        scene.players().spawn(rules::player).control(rules::walk);
        scene.rules(rules::count);
    })
}
#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn only_selected_tick_reports_each_write_and_action_reader() -> Result {
    let mut game = description().test()?;
    game.start_recording()?;
    game.step_ticks(3)?;
    game.screen().key(Key::D, true);
    game.step()?;
    let report =
        description().trace_input(game.finish_recording().unwrap(), 4, None, [640, 480])?;
    let report: Value = serde_json::from_str(&report).unwrap();
    assert_eq!(report["digest"], format!("{:016x}", game.digest()));
    let moved = report["screen"]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["path"].as_str().unwrap().starts_with("shape/"))
        .unwrap();
    assert_ne!(moved["before"]["position"], moved["after"]["position"]);
    assert_eq!(
        moved["before"]["world_bounds"],
        serde_json::json!([-1.0, -1.0, 2.0, 2.0])
    );
    assert_eq!(
        moved["after"]["world_bounds"],
        serde_json::json!([0.0, -1.0, 2.0, 2.0])
    );
    assert_ne!(moved["before"]["bounds"], moved["after"]["bounds"]);
    assert!(
        report["routing"]["actions"][0]["after"]["x"].is_object()
            || report["routing"]["actions"][0]["after"]["x"].is_number(),
        "{report}"
    );
    let rows = report["rules"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{report}");
    assert_eq!(rows[0]["reads"][0]["kind"], "control", "{report}");
    assert_eq!(
        rows[0]["reads"][0]["bound_fields"],
        serde_json::json!(["x"])
    );
    assert!(
        rows[0]["changes"][0]["path"]
            .as_str()
            .unwrap()
            .ends_with("Transform2d")
    );
    assert!(
        rows[1]["changes"][0]["path"]
            .as_str()
            .unwrap()
            .ends_with("Total")
    );
    Ok(())
}
#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn probe_matches_an_ordinary_step_and_legacy_input_is_identified() -> Result {
    for probe in [None, Some("key:D")] {
        let mut game = description().test()?;
        game.start_recording()?;
        game.step()?;
        let report =
            description().trace_input(game.finish_recording().unwrap(), 1, probe, [640, 480])?;
        let report: Value = serde_json::from_str(&report).unwrap();
        let mut expected = description().test()?;
        if probe.is_some() {
            expected.screen().key(Key::D, true);
        }
        expected.step()?;
        assert_eq!(
            report["digest"],
            format!("{:016x}", expected.digest()),
            "{report}"
        );
        assert_eq!(
            report["routing"]["source"],
            if probe.is_some() {
                "probe"
            } else {
                "admitted_recording"
            }
        );
    }
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
fn structural() -> Game {
    base().resource(Pair::default()).scene(|scene: &mut Scene| {
        scene.phases(PhaseId::A);
        let _phase = scene.phase(PhaseId::B);
        scene.rules((
            rules::spawn,
            rules::attach,
            rules::enable,
            rules::remove,
            rules::solid,
            rules::change,
        ));
    })
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn post_barrier_attribution_covers_structural_edits_level_events_and_phase_change() -> Result {
    let mut game = structural().test()?;
    game.start_recording()?;
    game.step()?;
    let text = structural().trace_input(game.finish_recording().unwrap(), 1, None, [640, 480])?;
    let report: Value = serde_json::from_str(&text).unwrap();
    let rows = report["rules"].as_array().unwrap();
    for (i, kinds) in [
        (0, &["spawn", "insert", "write"][..]),
        (1, &["disable", "set_parent", "event"]),
        (2, &["enable"]),
        (3, &["despawn"]),
        (4, &["level"]),
        (5, &["transition"]),
    ] {
        for kind in kinds {
            assert!(
                rows[i]["changes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["kind"] == *kind),
                "missing {kind} in {report}"
            );
        }
    }
    assert_eq!(report["digest"], format!("{:016x}", game.digest()));
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn every_skip_reason_stays_in_written_order() -> Result {
    fn schedule() -> Game {
        base().scene(|scene: &mut Scene| {
            scene.phases(PhaseId::A);
            let _phase = scene.phase(PhaseId::B);
            scene.rules((
                rules::fast.when(rules::no),
                rules::slow.every(seconds(1)),
                rules::late.during(PhaseId::B),
            ));
        })
    }
    for paused in [true, false] {
        let mut game = schedule().test()?;
        game.start_recording()?;
        game.step_ticks(2)?;
        if paused {
            game.pause();
        }
        game.step()?;
        let text = schedule().trace_input(game.finish_recording().unwrap(), 3, None, [640, 480])?;
        let value: Value = serde_json::from_str(&text).unwrap();
        let rows = value["rules"].as_array().unwrap();
        for (row, reason) in rows
            .iter()
            .zip(["condition_false", "cadence", "inactive_phase"])
        {
            assert_eq!(
                row["skip"],
                if paused { "paused" } else { reason },
                "{value}"
            );
            assert_eq!(row["ran"], false);
        }
        assert_eq!(rows.len(), 3);
    }
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn a_rule_that_changed_nothing_says_what_it_was_given() -> Result {
    fn world() -> Game {
        base()
            .resource(Pair::default())
            .component::<Frozen>()
            .component::<Fuse>()
            .scene(|scene: &mut Scene| {
                scene.rules((
                    rules::spawn.when(rules::first),
                    rules::furnish.when(rules::first),
                    rules::thaw,
                    rules::look,
                ));
            })
    }
    let mut game = world().test()?;
    game.start_recording()?;
    game.step_ticks(2)?;
    let text = world().trace_input(game.finish_recording().unwrap(), 2, None, [640, 480])?;
    let report: Value = serde_json::from_str(&text).unwrap();
    let rows = report["rules"].as_array().unwrap();
    assert!(
        rows[0].get("queries").is_none(),
        "a skipped rule read nothing: {report}"
    );
    let thaw = &rows[2];
    assert_eq!(
        thaw["queries"],
        serde_json::json!([{
            "name": "parameter 1 (Query<(&mut Transform2d, &Fuse), With<Frozen>>)", "matched": 0, "of": 3,
            "needs": ["&mut Transform2d", "&Fuse", "With<Frozen>", "enabled"],
            "excluded_by": [
                {"needs": "&mut Transform2d", "excluded": 1, "alone": 1},
                {"needs": "&Fuse", "excluded": 2, "alone": 0},
                {"needs": "With<Frozen>", "excluded": 2, "alone": 0},
            ],
        }]),
        "{report}"
    );
    assert_eq!(thaw["events"][0]["waiting"], 0, "{report}");
    let why = thaw["why"].as_str().unwrap();
    assert!(
        why.contains("With<Frozen>>)` matched none of 3 entities"),
        "{why}"
    );
    assert!(why.contains("but &mut Transform2d."), "{why}");
    assert!(
        why.contains("(Events<Signal>)` had no Signal event"),
        "{why}"
    );
    assert_eq!(rows[3]["queries"][0]["matched"], 2, "{report}");
    assert!(
        rows[3]["why"]
            .as_str()
            .unwrap()
            .contains("Without<Frozen>>)` matched 2 entities")
    );
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn a_trace_names_the_character_and_every_request_a_rule_made() -> Result {
    fn world() -> Game {
        base().save(rules::checkpoint).scene(|scene: &mut Scene| {
            scene.players().spawn(rules::player).control(rules::walk);
            scene.rules((rules::seat, rules::drive, rules::ask, rules::bank));
        })
    }
    let traced = |tick: u64| -> Result<Vec<Value>> {
        let mut game = world().test()?;
        game.start_recording()?;
        game.step_ticks(tick)?;
        let text = world().trace_input(game.finish_recording().unwrap(), tick, None, [640, 480])?;
        let mut report: Value = serde_json::from_str(&text).unwrap();
        Ok(report["rules"].as_array_mut().unwrap().split_off(0))
    };
    let joined = &traced(1)?[1]["changes"];
    let row = joined
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["kind"] == "player");
    let row = row.unwrap_or_else(|| panic!("{joined}"));
    assert!(row["before"].is_null() && row["after"].is_object(), "{row}");

    let rows = traced(2)?;
    let walk = &rows[0];
    assert_eq!(walk["changes"], serde_json::json!([]), "{walk}");
    let given = &walk["characters"][0];
    assert_eq!(given["seat"], 0, "{walk}");
    assert_eq!(given["components"], serde_json::json!(["&mut Transform2d"]));
    let why = walk["why"].as_str().unwrap();
    assert!(why.contains("the character of seat 0"), "{why}");
    assert!(why.contains("(`&mut Transform2d`)"), "{why}");
    assert!(why.contains("(&Walk)`"), "{why}");
    for (row, kind) in rows[2..].iter().zip(["bot_input", "offer", "save"]) {
        assert_eq!(row["changes"].as_array().unwrap().len(), 1, "{row}");
        assert_eq!(row["changes"][0]["kind"], kind, "{row}");
        assert!(row["why"].is_null(), "{row}");
    }
    let offer = &rows[3]["changes"][0];
    assert!(offer["before"].is_null(), "{offer}");
    let hand = &offer["after"]["hands"][0];
    assert_eq!(hand["choices"], serde_json::json!([7, 8]), "{offer}");
    assert_eq!(rows[4]["changes"][0]["slot"], "auto");
    // Nothing was asked for in the next tick, so each rule says so.
    for row in &traced(3)?[1..] {
        assert_eq!(row["changes"], serde_json::json!([]), "{row}");
        let why = row["why"].as_str().unwrap();
        assert!(why.starts_with("The rule ran and wrote no value"), "{why}");
        assert!(why.contains("it takes `"), "{why}");
    }
    Ok(())
}

#[global_allocator]
static COUNT: thrum_test_support::CountingAllocator = thrum_test_support::CountingAllocator;

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn uninstrumented_prefix_adds_no_allocations_or_profile_work() -> Result {
    use thrum_test_support::allocations::count;
    // Difference out one fixed setup, one observed tick and serialization.
    // The remaining allocation count must be exactly D1's ordinary playback.
    fn cost(n: u64) -> Result<i128> {
        let run = || -> Result<thrum::Recording> {
            let mut game = description().test()?;
            game.start_recording()?;
            game.step_ticks(n)?;
            Ok(game.finish_recording().expect("recorded"))
        };
        let source = run()?;
        let (ordinary, base) = count(|| description().play_run(source));
        let source = run()?;
        let (trace, observed) = count(|| description().trace_input(source, n, None, [640, 480]));
        let trace: Value = serde_json::from_str(&trace?).expect("JSON trace");
        assert_eq!(trace["digest"], format!("{:016x}", ordinary?.digest()));
        assert_eq!(trace["profile_work"], 0);
        Ok(i128::from(observed.count) - i128::from(base.count))
    }
    let _warm = cost(8)?;
    assert_eq!(cost(193)?, cost(161)?);
    Ok(())
}

// The workspace and feature CPU runs execute this same fixture. An extra
// trace allocation (including a world copy) diverges from the ordinary build.
#[test]
fn warmed_ticks_have_the_same_cost_with_and_without_dev() -> Result {
    use thrum_test_support::allocations::count;
    let mut game = description().test()?;
    game.step_ticks(180)?;
    let (result, alloc) = count(|| game.step_ticks(16));
    result?;
    assert_eq!(
        alloc.count,
        16 * 15,
        "same 15 allocations per commit with or without dev"
    );
    Ok(())
}
#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn presentation_uses_camera_grid_pivot_tiles_and_sound_and_rumble_requests() -> Result {
    fn board() -> thrum::TestSetup {
        const SHEET: &str = r#"[{"sheet":"board","metrics":[[24,16],[12,16],8],"frames":["man"],"clips":{},"tiles":{},"cells":{}}]"#;
        Game::new("Board")
            .add(RulesModule::declared(
                module_path!(),
                "crate::input_trace_rules::rules",
                Some("board"),
                None,
                (Some(SHEET), None, "it", None),
            ))
            .component::<Sprite>()
            .component::<Sound>()
            .component::<Transform2d>()
            .scene(|scene: &mut Scene| {
                scene.tiles(
                    Tileset::new("board")
                        .solid('#', Layer::new("walls"))
                        .draws('#', "wall"),
                );
                scene.rules(rules::build);
                scene.each_frame(
                    |signals: Events<'_, Signal>,
                     mut camera: Screen<'_, Camera2d>,
                     mut draw: Draw2d<'_>,
                     mut audio: Audio<'_>,
                     mut rumble: Rumble<'_>,
                     mut ui: Ui<'_>| {
                        if signals.read().next().is_some() {
                            *camera = Camera2d::fit_height(12.0).centered_on(vec2(1, 1));
                            draw.burst(EffectAsset::new("glint"), vec2(1, 1));
                            audio.play(SoundAsset::new("coin"));
                            rumble.pulse(0.7, 0.2);
                            ui.modal("Found", |ui| {
                                let _pressed = ui.button("Next").clicked();
                            });
                        }
                    },
                );
            })
            .test_setup()
            .with_content(
                "room",
                Room {
                    tiles: Tilemap::from_rows(["##"]),
                },
            )
    }
    let mut game = board().start()?;
    game.start_recording()?;
    game.screen().touch_viewport([900.0, 720.0], [0.0; 4]);
    game.screen().pad_connected(true);
    game.step()?;
    let json = board().trace_input(game.finish_recording().unwrap(), 1, None, [640, 480])?;
    let value: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["screen"]["extent"], serde_json::json!([640, 480]));
    let changes = value["screen"]["changes"].as_array().unwrap();
    let ui = |path: &str| &changes.iter().find(|c| c["path"] == path).unwrap()["after"][0];
    assert!(ui("controls")["node"].is_number());
    assert_eq!(ui("controls")["node"], ui("layout")["node"]);
    assert!(ui("layout").get("key").is_none());
    let effect = ui("effects");
    assert_eq!(effect["effect"], "glint");
    assert_eq!(effect["position"], serde_json::json!([1.0, 1.0]));
    let projected = &effect["bounds"];
    for (i, pixel) in [314.4, 237.2, 11.2, 5.6].into_iter().enumerate() {
        assert!(
            (projected[i].as_f64().unwrap() - pixel).abs() < 0.001,
            "{effect}"
        );
    }
    for path in [
        "camera", "controls", "layout", "modal", "focus", "context", "sprite/", "sound/", "sounds",
        "rumble", "tile/",
    ] {
        assert!(
            changes
                .iter()
                .any(|c| c["path"].as_str().unwrap().starts_with(path)),
            "no {path}: {value}"
        );
    }
    let sprite = changes
        .iter()
        .find(|c| c["path"].as_str().unwrap().starts_with("sprite/"))
        .unwrap();
    assert_eq!(
        sprite["after"]["world_bounds"],
        serde_json::json!([-0.5, 1.0, 3.0, 2.0])
    );
    let tiles: Vec<_> = changes
        .iter()
        .filter(|c| c["path"].as_str().unwrap().starts_with("tile/"))
        .collect();
    assert_eq!(tiles.len(), 2);
    for tile in tiles {
        let footprint = &tile["after"]["world_bounds"];
        let screen = &tile["after"]["bounds"];
        assert_eq!(footprint[2], 1.0);
        assert_eq!(footprint[3], 1.0);
        assert_eq!(screen[2], 40.0);
        assert_eq!(screen[3], 40.0);
    }
    assert_eq!(
        sprite["after"]["bounds"],
        serde_json::json!([260.0, 160.0, 120.0, 80.0]),
        "{value}"
    );
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn the_camera_keeps_a_cut_until_the_first_submission_after_a_dropped_picture() -> Result {
    fn rig() -> Game {
        base().tick_rate(4).scene(|scene: &mut Scene| {
            scene.camera(
                Camera2d::fit_height(12.0)
                    .following_my_character()
                    .damping(seconds(0.8)),
            );
            scene.players().spawn(rules::player);
            scene.rules(rules::jump);
        })
    }
    let mut game = rig().test()?;
    game.start_recording()?;
    game.step()?;
    game.screen().picture(true)?;
    game.step()?;
    game.screen().picture(false)?;
    game.step()?;
    game.screen().advance(seconds(0.25))?;
    game.screen().picture(true)?;
    game.step()?;
    let report = rig().trace_input(game.finish_recording().unwrap(), 4, None, [640, 480])?;
    let report: Value = serde_json::from_str(&report).unwrap();
    let moved = report["screen"]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["path"].as_str().unwrap().starts_with("shape/"))
        .unwrap();
    // The undrawn teleport at x=12 snaps the camera at x=13 when submitted.
    assert_eq!(moved["before"]["position"], serde_json::json!([13.0, 4.0]));
    assert_eq!(
        moved["before"]["bounds"],
        serde_json::json!([280.0, 200.0, 80.0, 80.0]),
        "{report}"
    );
    assert_eq!(
        moved["after"]["bounds"],
        serde_json::json!([320.0, 200.0, 80.0, 80.0])
    );
    assert_eq!(report["digest"], format!("{:016x}", game.digest()));
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn the_prefix_and_unrelated_resources_are_never_copied_for_a_trace() -> Result {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use thrum::__derive::{DataReader, DataWriter, InvalidData};

    // A real resource outside the signatures of both rules. Even a shallow
    // per-field snapshot of the whole world would visit or copy this field.
    static COPIES: AtomicUsize = AtomicUsize::new(0);
    static READS: AtomicUsize = AtomicUsize::new(0);

    #[derive(Debug, PartialEq)]
    struct CargoHold(u32);

    impl Clone for CargoHold {
        fn clone(&self) -> Self {
            COPIES.fetch_add(1, Relaxed);
            Self(self.0)
        }
    }

    impl Data for CargoHold {
        const SCHEMA: &'static str = "CargoHold(u32)";
        const MAX_ENCODED_BYTES: usize = 4;
        fn same_encoding(&self, other: &Self) -> bool {
            self == other
        }
        fn write(&self, writer: &mut DataWriter<'_, '_>) {
            self.0.write(writer);
        }
        fn read(reader: &mut DataReader<'_, '_>) -> std::result::Result<Self, InvalidData> {
            u32::read(reader).map(Self)
        }
        fn dev_read(&self) -> Value {
            READS.fetch_add(1, Relaxed);
            self.0.into()
        }
    }
    impl Resource for CargoHold {}

    fn voyage() -> Game {
        base().resource(CargoHold(23)).scene(|scene: &mut Scene| {
            scene.players().spawn(rules::player).control(rules::walk);
            scene.rules(rules::count);
        })
    }

    for ticks in [1, 142] {
        let run = || -> Result<thrum::Recording> {
            let mut game = voyage().test()?;
            game.start_recording()?;
            game.step_ticks(ticks)?;
            Ok(game.finish_recording().expect("recorded"))
        };
        let ordinary = run()?;
        let observed = run()?;
        COPIES.store(0, Relaxed);
        READS.store(0, Relaxed);
        let reference = voyage().play_run(ordinary)?;
        let baseline = COPIES.swap(0, Relaxed);
        assert_eq!(READS.load(Relaxed), 0);
        let traced = voyage().trace_input(observed, ticks, None, [640, 480])?;
        assert_eq!(COPIES.load(Relaxed), baseline, "copies in {ticks} ticks");
        assert_eq!(READS.load(Relaxed), 0);
        let trace: Value = serde_json::from_str(&traced).expect("JSON trace");
        assert_eq!(trace["digest"], format!("{:016x}", reference.digest()));
        assert_eq!(trace["profile_work"], 0);
    }
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn control_does_not_claim_unread_inputs_or_hide_a_separate_read() -> Result {
    fn observe(setup: fn(&mut Scene)) -> Result<Value> {
        let course = || base().scene(setup);
        let mut game = course().test()?;
        game.start_recording()?;
        game.screen().key(Key::F, true);
        game.step()?;
        let run = game.finish_recording().unwrap();
        let report: Value =
            serde_json::from_str(&course().trace_input(run, 1, Some("key:F"), [640, 480])?)
                .unwrap();
        assert_eq!(report["digest"], format!("{:016x}", game.digest()));
        Ok(report)
    }
    fn reads(report: &Value) -> std::collections::BTreeSet<(&str, &str)> {
        report["rules"][0]["reads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|read| {
                let name = read["map"].as_str().unwrap().rsplit("::").next().unwrap();
                (read["kind"].as_str().unwrap(), name)
            })
            .collect::<std::collections::BTreeSet<_>>()
    }
    let passive = observe(|scene| {
        scene.players().spawn(rules::player).control(rules::passive);
    })?;
    assert_eq!(reads(&passive), [("control", "Walk")].into());
    let both = observe(|scene| {
        scene.players().spawn(rules::player).control(rules::check);
    })?;
    assert_eq!(
        reads(&both),
        [("control", "Walk"), ("Inputs", "Flare")].into()
    );
    assert_eq!(both["rules"][0]["changes"].as_array().unwrap().len(), 1);
    let same = observe(|scene| {
        scene.players().spawn(rules::player).control(rules::twice);
    })?;
    assert_eq!(
        reads(&same),
        [("control", "Walk"), ("Inputs", "Walk")].into()
    );
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn image_root_reconstructs_screen_and_admits_the_original_tick() -> Result {
    let mut game = description().test()?;
    game.step_ticks(11)?;
    let handoff = game.__take_reload_handoff()?;
    let (mut kept, restored, diagnostic, _, _) = description().__start_for_reload(&handoff)?;
    assert!(restored, "{diagnostic:?}");
    assert_eq!(kept.committed_tick(), 11);
    kept.start_recording()?;
    kept.step_ticks(3)?;
    kept.screen().key(Key::D, true);
    kept.step()?;
    let run = kept.finish_recording().unwrap();
    assert!(run.starts_from_image());
    let report: Value =
        serde_json::from_str(&description().trace_input(run, 15, Some("key:D"), [640, 480])?)
            .unwrap();
    assert_eq!(report["routing"]["source"], "screen_events");
    assert_eq!(
        report["rules"][0]["reads"][0]["bound_fields"],
        serde_json::json!(["x"])
    );
    assert_eq!(report["digest"], format!("{:016x}", kept.digest()));
    assert_eq!(report["digest"], report["recorded_digest"]);
    Ok(())
}
