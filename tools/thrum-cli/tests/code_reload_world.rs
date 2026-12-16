//! Merge-tier CPU tests for WP30.1: live code reload world handoff, per-library
//! declaration isolation, phase/scene/content/map/prefab/offer fallbacks, check-breaking
//! save preservation, and match reload refusal.

#![expect(
    clippy::needless_pass_by_value,
    clippy::items_after_statements,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::struct_field_names,
    reason = "SDK rule functions take system params by value and test fixtures keep helpers local"
)]

use std::sync::atomic::{AtomicU32, Ordering};

use thrum::{
    __derive::{Declaration, IdDeclaration},
    __library_load_scope,
    prelude::*,
};

#[derive(Component)]
struct Pos(Vec2);

#[derive(Component)]
struct Health(u32);

#[derive(Component)]
struct HealthV2 {
    hp: u32,
    armor: u32,
}

#[derive(Content)]
struct StageMaps {
    maps: Vec<Tilemap>,
}

#[derive(Resource)]
struct LoadedRefs {
    stage: Id<StageMaps>,
    enemy: Option<Prefab<()>>,
    steps: u32,
}

#[derive(Resource, Default)]
struct Counters {
    scene_enters: u32,
    phase1_enters: u32,
    phase2_enters: u32,
}

#[derive(Scene, Default)]
struct Play;

#[derive(Data)]
enum Award {
    Silver,
    Gold,
}

#[derive(Scene)]
struct Bonus(Award);

#[derive(Scene)]
struct RenamedBonus(Award);

#[derive(Phase)]
enum ThreePhase {
    One,
    Two,
    Three,
}

#[derive(Phase)]
enum FourPhase {
    One,
    Inserted,
    Two,
    Three,
}

#[derive(Scene)]
struct ResumeScene {
    phase: ThreePhase,
    clock: PhaseClock,
}

#[derive(Data)]
enum Reward {
    Sword,
    Axe,
    Buckler,
    Tower,
    HumanCard,
    BotCard,
}

#[derive(Resource, Default)]
struct DrawnLog {
    first_choice: Option<Reward>,
    second_choice: Option<Reward>,
    third_choice: Option<Reward>,
}

#[derive(Actions)]
struct TriggerBot {
    #[bind(Key::B)]
    add: Button,
}

fn two_map_tileset() -> Tileset {
    Tileset::new("stone").solid('#', Layer::new("wall"))
}

fn stage_maps_two() -> StageMaps {
    StageMaps {
        maps: vec![
            Tilemap::from_rows(["###", "# #", "###"]),
            Tilemap::from_rows(["###", "# #", "###"]),
        ],
    }
}

fn stage_maps_three() -> StageMaps {
    StageMaps {
        maps: vec![
            Tilemap::from_rows(["###", "# #", "###"]),
            Tilemap::from_rows(["###", "# #", "###"]),
            Tilemap::from_rows(["###", "# #", "###"]),
        ],
    }
}

fn load_all_maps(
    refs: Res<'_, LoadedRefs>,
    stages: Content<'_, StageMaps>,
    mut level: LevelMut2d<'_>,
) {
    let stage = stages.get(refs.stage);
    for (idx, map) in stage.maps.iter().enumerate() {
        let _ = level.add_tiles(map, vec2(idx as i32 * 10, 0));
    }
}

fn step_with_const<const STEP: i32>(
    mut query: Query<'_, &mut Pos>,
    mut refs: ResMut<'_, LoadedRefs>,
) {
    refs.steps += STEP as u32;
    for pos in &mut query {
        pos.0.x += num(STEP as f32);
    }
}

/// WP30.1(a): Changing a rule constant or frame function across per-library `prefabs!`
/// and `ids!` declarations installs the world image with no startup refusal and continues
/// from the same tick with entities, both maps' walls and resources intact.
#[test]
fn constant_and_frame_edit_keeps_world_with_per_library_decls_and_two_maps() -> Result {
    static FRAME_VERSION: AtomicU32 = AtomicU32::new(0);
    fn frame_v1(_: Frame) {
        FRAME_VERSION.store(1, Ordering::Relaxed);
    }
    fn frame_v2(_: Frame) {
        FRAME_VERSION.store(2, Ordering::Relaxed);
    }

    // Build 1 in library scope 1
    let (mut old_game, handoff) = __library_load_scope(|| -> Result<_> {
        static ENEMY_DECL_1: Declaration =
            Declaration::new("enemy", "build1", "ENEMY", Prefab::<()>::__requirement())
                .with_requirement_name(Prefab::<()>::__requirement_name());
        ENEMY_DECL_1.__register();
        static STAGE_ID_1: IdDeclaration =
            IdDeclaration::new::<StageMaps>("arena", "build1", "ARENA");
        STAGE_ID_1.register();

        let enemy: Prefab<()> = Prefab::__declared(&ENEMY_DECL_1);
        let stage_id: Id<StageMaps> = Id::__declared(&STAGE_ID_1);

        let mut game = Game::new("ReloadA")
            .scene(move |scene: &mut Scene<Play>| {
                scene.tiles(two_map_tileset());
                scene.on_enter(load_all_maps);
                scene.rules(step_with_const::<1>);
                scene.each_frame(frame_v1);
            })
            .prefab(enemy, (Pos(vec2(0, 0)), Health(10)))
            .resource(LoadedRefs {
                stage: stage_id,
                enemy: Some(enemy),
                steps: 0,
            })
            .test_setup()
            .with_content::<StageMaps>("arena", stage_maps_two())
            .start()?;
        let e = game.spawn(enemy.at(3, 4))?;
        assert!(game.alive(e));
        game.step()?;
        game.step()?;
        assert_eq!(game.committed_tick(), 2);
        let handoff = game.__take_reload_handoff()?;
        Ok((game, handoff))
    })?;

    // Build 2 in library scope 2: declares the SAME prefab "enemy" and SAME id "arena"
    // beside Build 1 (which stays registered in scope 1), with changed constant 5 and
    // changed frame function.
    let (mut new_game, kept, diagnostic, warning, clamps) =
        __library_load_scope(|| -> Result<_> {
            static ENEMY_DECL_2: Declaration =
                Declaration::new("enemy", "build2", "ENEMY", Prefab::<()>::__requirement())
                    .with_requirement_name(Prefab::<()>::__requirement_name());
            ENEMY_DECL_2.__register();
            static STAGE_ID_2: IdDeclaration =
                IdDeclaration::new::<StageMaps>("arena", "build2", "ARENA");
            STAGE_ID_2.register();

            let enemy: Prefab<()> = Prefab::__declared(&ENEMY_DECL_2);
            let stage_id: Id<StageMaps> = Id::__declared(&STAGE_ID_2);

            Game::new("ReloadA")
                .scene(move |scene: &mut Scene<Play>| {
                    scene.tiles(two_map_tileset());
                    scene.on_enter(load_all_maps);
                    scene.rules(step_with_const::<5>);
                    scene.each_frame(frame_v2);
                })
                .prefab(enemy, (Pos(vec2(0, 0)), Health(10)))
                .resource(LoadedRefs {
                    stage: stage_id,
                    enemy: Some(enemy),
                    steps: 0,
                })
                .test_setup()
                .with_content::<StageMaps>("arena", stage_maps_two())
                .__start_for_reload(&handoff)
        })?;

    assert!(
        kept,
        "expected world image kept, got diagnostic: {diagnostic:?}"
    );
    assert!(diagnostic.is_none());
    assert!(warning.is_none());
    assert_eq!(clamps, Vec::<String>::new());
    assert_eq!(new_game.committed_tick(), old_game.committed_tick());
    assert_eq!(new_game.resource::<LoadedRefs>()?.steps, 2);

    // Both maps' walls are intact in the rebuilt level collision index.
    let (wall_map0, wall_map1) = new_game.run(|level: Level2d<'_>| {
        (
            level.solid_at(vec2(0, 0)) == Some(Layer::new("wall")),
            level.solid_at(vec2(10, 0)) == Some(Layer::new("wall")),
        )
    })?;
    assert!(wall_map0, "first map wall must be intact");
    assert!(wall_map1, "second map wall must be intact");

    // Next tick runs with the new constant (5 instead of 1) and new frame function.
    new_game.step()?;
    assert_eq!(new_game.committed_tick(), 3);
    assert_eq!(new_game.resource::<LoadedRefs>()?.steps, 7);
    new_game.screen().picture(true)?;
    assert_eq!(FRAME_VERSION.load(Ordering::Relaxed), 2);
    old_game.step()?;
    Ok(())
}

/// WP30.1(b): Three-phase scene mid-phase 2:
/// - rule body edit continues in phase 2 with exact clock ticks-run/ticks-left delta;
/// - inserting a phase before phase 2 names the phase and re-enters phase 1 once;
/// - adding a component field in a scene whose enter calls `PhaseMut::resume` re-enters
///   into the carried phase and clock without running that phase's enter function.
#[test]
fn three_phase_clock_continuation_phase_insertion_and_resume_scene() -> Result {
    fn inc_scene(mut c: ResMut<'_, Counters>) {
        c.scene_enters += 1;
    }
    fn inc_p1(mut c: ResMut<'_, Counters>) {
        c.phase1_enters += 1;
    }
    fn inc_p2(mut c: ResMut<'_, Counters>) {
        c.phase2_enters += 1;
    }
    fn phase2_rule<const DELTA: u32>(mut q: Query<'_, &mut Health>) {
        for h in &mut q {
            h.0 += DELTA;
        }
    }

    let make_three = |delta: u32| -> Game {
        Game::new("Phases")
            .tick_rate(1)
            .component::<Health>()
            .resource(Counters::default())
            .scene(move |scene: &mut Scene<Play>| {
                scene.on_enter(inc_scene);
                scene.phases(ThreePhase::One);
                scene
                    .phase(ThreePhase::One)
                    .on_enter(inc_p1)
                    .lasts(seconds(2))
                    .then(ThreePhase::Two);
                let p2 = scene.phase(ThreePhase::Two).on_enter(inc_p2);
                if delta == 1 {
                    p2.rules(phase2_rule::<1>)
                        .lasts(seconds(10))
                        .then(ThreePhase::Three);
                } else {
                    p2.rules(phase2_rule::<7>)
                        .lasts(seconds(10))
                        .then(ThreePhase::Three);
                }
                scene.phase(ThreePhase::Three);
            })
    };

    let mut game = make_three(1).test()?;
    for _ in 0..5 {
        game.step()?;
    }
    assert_eq!(game.phase::<ThreePhase>()?, ThreePhase::Two);
    let clock_before = game.run(|p: Phase<'_, ThreePhase>| p.clock())?;
    let tick_before = game.committed_tick();
    let handoff = game.__take_reload_handoff()?;

    // (b1) Rule body edit in phase 2 keeps world and advances clock by exact game-tick delta.
    let (mut kept_game, kept, diag, _, _) = make_three(7).__start_for_reload(&handoff)?;
    assert!(kept, "expected kept world, diag={diag:?}");
    assert_eq!(kept_game.phase::<ThreePhase>()?, ThreePhase::Two);
    assert_eq!(kept_game.committed_tick(), tick_before);
    kept_game.step()?;
    kept_game.step()?;
    let tick_after = kept_game.committed_tick();
    let clock_after = kept_game.run(|p: Phase<'_, ThreePhase>| p.clock())?;
    let delta_ticks = tick_after - tick_before;
    assert_eq!(delta_ticks, 2);
    assert_eq!(
        clock_after.time(),
        clock_before.time() + seconds(delta_ticks as i32)
    );
    assert_eq!(
        clock_after.left().expect("left"),
        clock_before.left().expect("left") - seconds(delta_ticks as i32)
    );

    // (b2) Inserting a phase before phase 2 refuses image, names the phase, and re-enters phase 1 once.
    let four_phase = Game::new("Phases")
        .tick_rate(1)
        .component::<Health>()
        .resource(Counters::default())
        .scene(|scene: &mut Scene<Play>| {
            scene.on_enter(inc_scene);
            scene.phases(FourPhase::One);
            scene
                .phase(FourPhase::One)
                .on_enter(inc_p1)
                .lasts(seconds(2))
                .then(FourPhase::Inserted);
            scene
                .phase(FourPhase::Inserted)
                .lasts(seconds(2))
                .then(FourPhase::Two);
            scene
                .phase(FourPhase::Two)
                .on_enter(inc_p2)
                .lasts(seconds(10))
                .then(FourPhase::Three);
            scene.phase(FourPhase::Three);
        });
    let (reentered, kept, diag, _, _) = four_phase.__start_for_reload(&handoff)?;
    assert!(!kept);
    let diag = diag.expect("diagnostic naming phase");
    assert!(
        diag.contains("Inserted") || diag.contains("Two"),
        "expected phase name in diagnostic: {diag}"
    );
    assert_eq!(reentered.phase::<FourPhase>()?, FourPhase::One);
    assert_eq!(reentered.resource::<Counters>()?.scene_enters, 1);
    assert_eq!(reentered.resource::<Counters>()?.phase1_enters, 1);
    assert_eq!(reentered.resource::<Counters>()?.phase2_enters, 0);

    // (b3) Adding a component field in a scene whose enter calls PhaseMut::resume re-enters into
    // the carried phase and clock without running that phase's enter function.
    fn enter_resume(
        scene: Res<'_, ResumeScene>,
        mut phase: PhaseMut<'_, ThreePhase>,
        mut c: ResMut<'_, Counters>,
    ) {
        c.scene_enters += 1;
        let _ = phase.resume(scene.phase.clone(), scene.clock);
    }

    let carried_clock = PhaseClock::at(seconds(3)).ending_in(seconds(7));
    let mut old_resume = Game::new("Resume")
        .tick_rate(1)
        .component::<Health>()
        .resource(Counters::default())
        .scene(|scene: &mut Scene<Play>| {
            scene.rules(|mut scenes: Scenes<'_>| {
                scenes.go_to(ResumeScene {
                    phase: ThreePhase::Two,
                    clock: PhaseClock::at(seconds(3)).ending_in(seconds(7)),
                });
            });
        })
        .scene(|scene: &mut Scene<ResumeScene>| {
            scene.on_enter(enter_resume);
            scene.phases(ThreePhase::One);
            scene.phase(ThreePhase::One).on_enter(inc_p1);
            scene
                .phase(ThreePhase::Two)
                .on_enter(inc_p2)
                .lasts(seconds(10))
                .then(ThreePhase::Three);
            scene.phase(ThreePhase::Three);
        })
        .test()?;
    old_resume.step()?;
    assert!(old_resume.in_scene::<ResumeScene>());
    let resume_handoff = old_resume.__take_reload_handoff()?;

    // Rebuilt game replaces Health with HealthV2 (added field).
    let (mut rebuilt_resume, kept, diag, _, _) = Game::new("Resume")
        .tick_rate(1)
        .component::<HealthV2>()
        .resource(Counters::default())
        .scene(|_: &mut Scene<Play>| {})
        .scene(|scene: &mut Scene<ResumeScene>| {
            scene.on_enter(enter_resume);
            scene.phases(ThreePhase::One);
            scene.phase(ThreePhase::One).on_enter(inc_p1);
            scene
                .phase(ThreePhase::Two)
                .on_enter(inc_p2)
                .lasts(seconds(10))
                .then(ThreePhase::Three);
            scene.phase(ThreePhase::Three);
        })
        .__start_for_reload(&resume_handoff)?;
    assert!(!kept);
    assert!(diag.as_deref().unwrap_or("").contains("Health"));
    assert!(rebuilt_resume.in_scene::<ResumeScene>());
    assert_eq!(rebuilt_resume.phase::<ThreePhase>()?, ThreePhase::Two);
    let rebuilt_clock = rebuilt_resume.run(|p: Phase<'_, ThreePhase>| p.clock())?;
    assert_eq!(rebuilt_clock.time(), carried_clock.time());
    assert_eq!(rebuilt_clock.left(), carried_clock.left());
    assert_eq!(rebuilt_resume.resource::<Counters>()?.phase2_enters, 0);
    Ok(())
}

/// WP30.1(c): Adding a component field in a non-first scene carrying a `Data` enum
/// re-enters that scene preserving the enum value; renaming that scene falls back to
/// the first scene's Default naming both scenes.
#[test]
fn non_first_scene_data_enum_and_scene_rename_fallback() -> Result {
    let mut old = Game::new("Scenes")
        .component::<Health>()
        .scene(|scene: &mut Scene<Play>| {
            scene.rules(|mut scenes: Scenes<'_>| {
                scenes.go_to(Bonus(Award::Gold));
            });
        })
        .scene(|_: &mut Scene<Bonus>| {})
        .test()?;
    old.step()?;
    assert_eq!(old.scene::<Bonus>()?.0, Award::Gold);
    let handoff = old.__take_reload_handoff()?;

    // Component field added -> re-enters Bonus preserving Award::Gold
    let (rebuilt, kept, diag, warn, _) = Game::new("Scenes")
        .component::<HealthV2>()
        .scene(|_: &mut Scene<Play>| {})
        .scene(|_: &mut Scene<Bonus>| {})
        .__start_for_reload(&handoff)?;
    assert!(!kept);
    assert!(diag.is_some());
    assert!(warn.is_none());
    assert_eq!(rebuilt.scene::<Bonus>()?.0, Award::Gold);

    // Scene renamed -> falls back to Play::default(), naming both Bonus and Play
    let (fallback, kept, _diag, warn, _) = Game::new("Scenes")
        .component::<Health>()
        .scene(|_: &mut Scene<Play>| {})
        .scene(|_: &mut Scene<RenamedBonus>| {})
        .__start_for_reload(&handoff)?;
    assert!(!kept);
    assert!(fallback.in_scene::<Play>());
    let warn = warn.expect("fallback warning naming both scenes");
    assert!(
        warn.contains("Bonus") && warn.contains("Play"),
        "expected both scene names in warning: {warn}"
    );
    Ok(())
}

/// WP30.1(d): Missing content record, removed third map from a three-map level record,
/// and a `Prefab<()>` changed to require a component each install no image, print one
/// diagnostic naming the missing item and holding field/recipe, re-enter cleanly, and
/// step 100 ticks.
#[test]
fn missing_record_missing_map_and_changed_prefab_requirement_fallback() -> Result {
    // (d1) Renamed content record + ids! declaration held in a resource
    let handoff_d1 = __library_load_scope(|| -> Result<String> {
        static STAGE_OLD: IdDeclaration =
            IdDeclaration::new::<StageMaps>("old_arena", "d1_old", "OLD_ARENA");
        STAGE_OLD.register();
        let old_id: Id<StageMaps> = Id::__declared(&STAGE_OLD);

        let mut old = Game::new("MissingRecord")
            .scene(|scene: &mut Scene<Play>| {
                scene.tiles(two_map_tileset());
                scene.rules(
                    |refs: Res<'_, LoadedRefs>, stages: Content<'_, StageMaps>| {
                        let _ = stages.get(refs.stage);
                    },
                );
            })
            .resource(LoadedRefs {
                stage: old_id,
                enemy: None,
                steps: 0,
            })
            .test_setup()
            .with_content::<StageMaps>("old_arena", stage_maps_two())
            .start()?;
        old.step()?;
        old.__take_reload_handoff()
    })?;

    let (mut rebuilt_d1, kept_d1, diag_d1, _, _) = __library_load_scope(|| -> Result<_> {
        static STAGE_NEW: IdDeclaration =
            IdDeclaration::new::<StageMaps>("new_arena", "d1_new", "NEW_ARENA");
        STAGE_NEW.register();
        let new_id: Id<StageMaps> = Id::__declared(&STAGE_NEW);

        Game::new("MissingRecord")
            .scene(|scene: &mut Scene<Play>| {
                scene.tiles(two_map_tileset());
                scene.rules(
                    |refs: Res<'_, LoadedRefs>, stages: Content<'_, StageMaps>| {
                        let _ = stages.get(refs.stage);
                    },
                );
            })
            .resource(LoadedRefs {
                stage: new_id,
                enemy: None,
                steps: 0,
            })
            .test_setup()
            .with_content::<StageMaps>("new_arena", stage_maps_two())
            .__start_for_reload(&handoff_d1)
    })?;
    assert!(!kept_d1);
    let diag_d1 = diag_d1.expect("diagnostic for missing record");
    assert!(
        diag_d1.contains("old_arena")
            && diag_d1.contains("LoadedRefs")
            && diag_d1.contains("stage"),
        "expected missing record, resource, and field: {diag_d1}"
    );
    for _ in 0..100 {
        rebuilt_d1.step()?;
    }

    // (d2) Removing the third map from a three-map level record
    let handoff_d2 = __library_load_scope(|| -> Result<String> {
        static STAGE_3: IdDeclaration =
            IdDeclaration::new::<StageMaps>("three_stage", "d2_old", "THREE_STAGE");
        STAGE_3.register();
        let id: Id<StageMaps> = Id::__declared(&STAGE_3);
        let mut old = Game::new("MissingMap")
            .scene(|scene: &mut Scene<Play>| {
                scene.tiles(two_map_tileset());
                scene.on_enter(load_all_maps);
            })
            .resource(LoadedRefs {
                stage: id,
                enemy: None,
                steps: 0,
            })
            .test_setup()
            .with_content::<StageMaps>("three_stage", stage_maps_three())
            .start()?;
        old.step()?;
        old.__take_reload_handoff()
    })?;

    let (mut rebuilt_d2, kept_d2, diag_d2, _, _) = __library_load_scope(|| -> Result<_> {
        static STAGE_2: IdDeclaration =
            IdDeclaration::new::<StageMaps>("three_stage", "d2_new", "THREE_STAGE");
        STAGE_2.register();
        let id: Id<StageMaps> = Id::__declared(&STAGE_2);
        Game::new("MissingMap")
            .scene(|scene: &mut Scene<Play>| {
                scene.tiles(two_map_tileset());
                scene.on_enter(load_all_maps);
            })
            .resource(LoadedRefs {
                stage: id,
                enemy: None,
                steps: 0,
            })
            .test_setup()
            .with_content::<StageMaps>("three_stage", stage_maps_two())
            .__start_for_reload(&handoff_d2)
    })?;
    assert!(!kept_d2);
    let diag_d2 = diag_d2.expect("diagnostic for missing map");
    assert!(
        diag_d2.contains("three_stage")
            && diag_d2.contains("maps[2]")
            && diag_d2.contains("level recipe"),
        "expected map record/field and level recipe: {diag_d2}"
    );
    for _ in 0..100 {
        rebuilt_d2.step()?;
    }

    // (d3) Changing a Prefab<()> held in Option<Prefab<()>> to require Health
    let handoff_d3 = __library_load_scope(|| -> Result<String> {
        static BAT_OLD: Declaration =
            Declaration::new("bat", "d3_old", "BAT", Prefab::<()>::__requirement())
                .with_requirement_name(Prefab::<()>::__requirement_name());
        BAT_OLD.__register();
        static STAGE_D3: IdDeclaration =
            IdDeclaration::new::<StageMaps>("arena_d3", "d3_old", "ARENA_D3");
        STAGE_D3.register();
        let bat: Prefab<()> = Prefab::__declared(&BAT_OLD);
        let stage_id: Id<StageMaps> = Id::__declared(&STAGE_D3);
        let mut old = Game::new("ChangedPrefab")
            .component::<Health>()
            .scene(|scene: &mut Scene<Play>| {
                scene.tiles(two_map_tileset());
            })
            .prefab(bat, (Pos(vec2(0, 0)),))
            .resource(LoadedRefs {
                stage: stage_id,
                enemy: Some(bat),
                steps: 0,
            })
            .test_setup()
            .with_content::<StageMaps>("arena_d3", stage_maps_two())
            .start()?;
        old.step()?;
        old.__take_reload_handoff()
    })?;

    let (mut rebuilt_d3, kept_d3, diag_d3, _, _) = __library_load_scope(|| -> Result<_> {
        static BAT_NEW: Declaration =
            Declaration::new("bat", "d3_new", "BAT", Prefab::<Health>::__requirement())
                .with_requirement_name(Prefab::<Health>::__requirement_name());
        BAT_NEW.__register();
        static STAGE_D3_NEW: IdDeclaration =
            IdDeclaration::new::<StageMaps>("arena_d3", "d3_new", "ARENA_D3");
        STAGE_D3_NEW.register();
        let bat: Prefab<Health> = Prefab::__declared(&BAT_NEW);
        let stage_id: Id<StageMaps> = Id::__declared(&STAGE_D3_NEW);
        Game::new("ChangedPrefab")
            .component::<Health>()
            .scene(|scene: &mut Scene<Play>| {
                scene.tiles(two_map_tileset());
            })
            .prefab(bat, (Pos(vec2(0, 0)),))
            .resource(LoadedRefs {
                stage: stage_id,
                enemy: None,
                steps: 0,
            })
            .test_setup()
            .with_content::<StageMaps>("arena_d3", stage_maps_two())
            .__start_for_reload(&handoff_d3)
    })?;
    assert!(!kept_d3);
    let diag_d3 = diag_d3.expect("diagnostic for changed prefab requirement");
    assert!(
        diag_d3.contains("bat")
            && diag_d3.contains("Health")
            && diag_d3.contains("LoadedRefs")
            && diag_d3.contains("enemy"),
        "expected prefab, requirement, resource, and field: {diag_d3}"
    );
    for _ in 0..100 {
        rebuilt_d3.step()?;
    }
    Ok(())
}

/// WP30.1(e): Queued `.choices_with` offers (`weapon_hand` x2, `shield_hand` x1) and
/// all-players `.choices_with(hand_for)` bot deal across constant edits and deleted deal functions.
#[test]
fn queued_choices_with_offers_and_all_players_bot_offer_reload() -> Result {
    fn weapon_hand(log: Res<'_, DrawnLog>) -> Vec<Reward> {
        if log.first_choice == Some(Reward::Sword) {
            vec![Reward::Axe]
        } else {
            vec![Reward::Sword, Reward::Axe]
        }
    }
    fn shield_hand() -> [Reward; 2] {
        [Reward::Buckler, Reward::Tower]
    }
    fn open_three(mut offers: Offers<'_, Reward>, mut c: ResMut<'_, Counters>) {
        c.phase1_enters += 1;
        let _ = offers.open(Offer::to(Player::FIRST).choices_with(weapon_hand));
        let _ = offers.open(Offer::to(Player::FIRST).choices_with(weapon_hand));
        let _ = offers.open(Offer::to(Player::FIRST).choices_with(shield_hand));
    }
    fn accept_rewards<const TAG: u32>(
        mut offers: Offers<'_, Reward>,
        mut log: ResMut<'_, DrawnLog>,
    ) {
        let _ = TAG;
        for ans in offers.accept() {
            if log.first_choice.is_none() {
                log.first_choice = Some(ans.choice);
            } else if log.second_choice.is_none() {
                log.second_choice = Some(ans.choice);
            } else {
                log.third_choice = Some(ans.choice);
            }
        }
    }

    let make_queued = |tag: u32, with_shield: bool| -> Game {
        Game::new("QueuedOffers")
            .resource(Counters::default())
            .resource(DrawnLog::default())
            .scene(move |scene: &mut Scene<Play>| {
                scene.deals(weapon_hand);
                if with_shield {
                    scene.deals(shield_hand);
                }
                scene.phases(ThreePhase::One);
                if with_shield {
                    scene.phase(ThreePhase::One).on_enter(open_three);
                } else {
                    scene.phase(ThreePhase::One).on_enter(
                        |mut offers: Offers<'_, Reward>, mut c: ResMut<'_, Counters>| {
                            c.phase1_enters += 1;
                            let _ = offers.open(Offer::to(Player::FIRST).choices_with(weapon_hand));
                            let _ = offers.open(Offer::to(Player::FIRST).choices_with(weapon_hand));
                            let _ =
                                offers.open(Offer::to(Player::FIRST).choices([Reward::Buckler]));
                        },
                    );
                }
                if tag == 1 {
                    scene.rules(accept_rewards::<1>);
                } else {
                    scene.rules(accept_rewards::<2>);
                }
            })
    };

    let mut game = make_queued(1, true).test()?;
    game.step()?;
    assert_eq!(game.resource::<Counters>()?.phase1_enters, 1);
    let first_hand = game
        .run(|offers: Offers<'_, Reward>| offers.pending(Player::FIRST))?
        .expect("first hand drawn");
    assert_eq!(first_hand.choices(), &[Reward::Sword, Reward::Axe]);
    let handoff = game.__take_reload_handoff()?;

    // Constant edit keeps drawn first hand without re-running phase enter, then draws 2nd & 3rd.
    let (mut kept_game, kept, diag, _, _) = make_queued(2, true).__start_for_reload(&handoff)?;
    assert!(kept, "expected kept world, diag={diag:?}");
    assert_eq!(kept_game.resource::<Counters>()?.phase1_enters, 1);
    let kept_first = kept_game
        .run(|offers: Offers<'_, Reward>| offers.pending(Player::FIRST))?
        .expect("kept first hand");
    assert_eq!(kept_first.choices(), &[Reward::Sword, Reward::Axe]);

    // Answer first offer with Sword -> second hand drawn by weapon_hand leaving out Sword.
    let kept_first_id = kept_first.offer;
    kept_game.screen().reply(kept_first_id, Reward::Sword);
    kept_game.step()?;
    let second_hand = kept_game
        .run(|offers: Offers<'_, Reward>| offers.pending(Player::FIRST))?
        .expect("second hand drawn");
    assert_eq!(second_hand.choices(), &[Reward::Axe]);

    // Answer second offer with Axe -> third hand drawn by shield_hand.
    let second_hand_id = second_hand.offer;
    kept_game.screen().reply(second_hand_id, Reward::Axe);
    kept_game.step()?;
    let third_hand = kept_game
        .run(|offers: Offers<'_, Reward>| offers.pending(Player::FIRST))?
        .expect("third hand drawn");
    assert_eq!(third_hand.choices(), &[Reward::Buckler, Reward::Tower]);

    // Deleting shield_hand refuses image naming shield_hand and Reward, re-enters cleanly.
    let (mut rebuilt_no_shield, kept, diag, _, _) =
        make_queued(2, false).__start_for_reload(&handoff)?;
    assert!(!kept);
    let diag = diag.expect("diagnostic naming shield_hand");
    assert!(
        diag.contains("shield_hand") && diag.contains("Reward"),
        "expected shield_hand and offer type in diagnostic: {diag}"
    );
    for _ in 0..100 {
        rebuilt_no_shield.step()?;
    }

    // All-players .choices_with(hand_for) dealing a post-reload bot's hand once.
    fn hand_for(asked: Asked) -> [Reward; 1] {
        if asked.player == Player::FIRST {
            [Reward::HumanCard]
        } else {
            [Reward::BotCard]
        }
    }
    fn open_each(mut offers: Offers<'_, Reward>) {
        let _ = offers.open(Offer::to_each_player().choices_with(hand_for));
    }
    fn maybe_add_bot<const TAG: u32>(inputs: Inputs<'_, TriggerBot>, mut players: PlayersMut<'_>) {
        let _ = TAG;
        if inputs.of(Player::FIRST).add.pressed {
            players.add_bot();
        }
    }

    let make_all_players = |tag: u32, with_hand_for: bool| -> Game {
        Game::new("EachOffer").scene(move |scene: &mut Scene<Play>| {
            if with_hand_for {
                scene.deals(hand_for);
                scene.on_enter(open_each);
            } else {
                scene.on_enter(|mut offers: Offers<'_, Reward>| {
                    let _ = offers.open(Offer::to_each_player().choices([Reward::HumanCard]));
                });
            }
            if tag == 1 {
                scene.rules(maybe_add_bot::<1>);
            } else {
                scene.rules(maybe_add_bot::<2>);
            }
        })
    };

    let mut old_each = make_all_players(1, true).test()?;
    old_each.step()?;
    let human_before = old_each
        .run(|offers: Offers<'_, Reward>| offers.pending(Player::FIRST))?
        .expect("human hand");
    assert_eq!(human_before.choices(), &[Reward::HumanCard]);
    let each_handoff = old_each.__take_reload_handoff()?;

    let (mut kept_each, kept, diag, _, _) =
        make_all_players(2, true).__start_for_reload(&each_handoff)?;
    assert!(kept, "expected kept world, diag={diag:?}");
    kept_each.player(Player::FIRST).press(TriggerBot::ADD);
    kept_each.step()?;
    kept_each.step()?;
    let (human_after, bot_after) =
        kept_each.run(|offers: Offers<'_, Reward>, players: Players<'_>| {
            let bot = players
                .iter()
                .find(|&p| players.status(p) == PlayerStatus::Bot)
                .expect("bot added");
            (
                offers.pending(Player::FIRST).map(|p| p.choices().to_vec()),
                offers.pending(bot).map(|p| p.choices().to_vec()),
            )
        })?;
    assert_eq!(human_after, Some(vec![Reward::HumanCard]));
    assert_eq!(bot_after, Some(vec![Reward::BotCard]));

    // Deleting hand_for refuses image naming hand_for and Reward, re-enters cleanly.
    let (mut no_hand_for, kept, diag, _, _) =
        make_all_players(2, false).__start_for_reload(&each_handoff)?;
    assert!(!kept);
    let diag = diag.expect("diagnostic naming hand_for");
    assert!(
        diag.contains("hand_for") && diag.contains("Reward"),
        "expected hand_for and offer type in diagnostic: {diag}"
    );
    for _ in 0..100 {
        no_hand_for.step()?;
    }
    Ok(())
}

/// WP30.1(f): A check-breaking save leaves the old game running and prints the finding.
#[test]
fn check_breaking_save_leaves_old_game_running_and_prints_finding() -> Result {
    let mut running = Game::new("Running")
        .component::<Health>()
        .scene(|scene: &mut Scene<Play>| {
            scene.rules(|mut q: Query<'_, &mut Health>| {
                for h in &mut q {
                    h.0 += 1;
                }
            });
        })
        .test()?;
    let entity = running.spawn((Health(10),))?;
    running.step()?;
    assert_eq!(
        running.run(move |q: Query<'_, &Health>| q.get(entity).map(|h| h.0))?,
        Some(11)
    );
    let handoff = running.__take_reload_handoff()?;

    // A check-breaking rebuild (closure in a rules module -> T0207) is refused with the finding.
    let rules_mod = thrum::RulesModule::declared(
        module_path!(),
        "crate::code_reload_world",
        Some("bad-save"),
        None,
        (None, None, "it", None),
    );
    let broken = Game::new("Running")
        .add(rules_mod)
        .component::<Health>()
        .scene(|scene: &mut Scene<Play>| {
            scene.rules(|mut q: Query<'_, &mut Health>| {
                for h in &mut q {
                    h.0 += 99;
                }
            });
        })
        .__start_for_reload(&handoff);
    let err = broken
        .err()
        .expect("check-breaking rebuild must be refused")
        .to_string();
    assert!(
        err.contains("T0207") && err.contains("closure"),
        "expected refusal finding printed: {err}"
    );

    // Old game keeps running unaffected.
    running.step()?;
    assert_eq!(
        running.run(move |q: Query<'_, &Health>| q.get(entity).map(|h| h.0))?,
        Some(12)
    );
    Ok(())
}

/// WP30.1(g): Requesting a code reload in a match is refused with the reason.
#[test]
fn code_reload_in_a_match_is_refused_with_reason() {
    crate::match_rehearsal::rehearsal(
        "game::multiplayer::tests::dev_authority::code_reload_in_match_is_refused_with_reason",
        "code_reload_match_refused_verified",
    );
}
