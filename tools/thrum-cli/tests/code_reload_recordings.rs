//! Merge-tier CPU tests for WP30.2: reload recordings proving both root kinds
//! (installed world image root and scene-entry fallback root with preserved world counts).

#![expect(
    clippy::needless_pass_by_value,
    clippy::items_after_statements,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    clippy::too_many_lines,
    clippy::struct_field_names,
    reason = "SDK rule functions take system params by value and test fixtures keep helpers local"
)]

use thrum::{
    __derive::{Declaration, IdDeclaration},
    __library_load_scope, Recording, RulesModule, TestGame,
    prelude::*,
};

#[derive(Component)]
struct Enemy {
    pos: Vec2,
    hp: u32,
}

#[derive(Component)]
struct EnemyV2 {
    pos: Vec2,
    hp: u32,
    shield: u32,
}

#[derive(Actions)]
struct HeroInput {
    #[bind(Key::Space)]
    strike: Button,
    #[bind(Key::B)]
    add_bot: Button,
}

#[derive(Scene, Default)]
struct First;

#[derive(Scene)]
struct CarriedScene {
    dead_entity: Entity,
    dead_piece: LevelPiece,
    dead_bot: Player,
}

#[derive(Resource, Default)]
struct SceneTrace {
    entered_once: bool,
    spawned: Option<Entity>,
    removed_carried_piece: Option<bool>,
    new_rect_solid: bool,
    carried_bot_status: Option<PlayerStatus>,
    new_bot: Option<Player>,
    human_status: Option<PlayerStatus>,
    phase_enters: u32,
}

#[derive(Phase)]
enum OfferPhase {
    One,
}

#[derive(Data)]
enum Card {
    WeaponA,
    WeaponB,
    ShieldA,
    ShieldB,
    HumanOnly,
    BotOnly,
}

#[derive(Content)]
struct MapsRecord {
    maps: Vec<Tilemap>,
}

#[derive(Resource)]
struct RefHolder {
    record: Id<MapsRecord>,
    prefab: Option<Prefab<()>>,
}

fn rules_mod(digest: &'static str) -> RulesModule {
    RulesModule::declared(
        module_path!(),
        "crate::code_reload_recordings",
        Some(digest),
        None,
        (None, None, "it", None),
    )
}

fn wall_tileset() -> Tileset {
    Tileset::new("stone").solid('#', Layer::new("wall"))
}

/// WP30.2(a): Pre-reload recording ends at reload and replays under old rules;
/// post-reload recording starts from the installed world image, records post-reload
/// input, replays standalone under rebuilt rules to every committed digest with
/// matching first-tick enemy places and damage, and is refused by a build whose
/// world shape differs.
#[test]
fn kept_world_reload_splits_recordings_and_replays_image_root_standalone() -> Result {
    fn move_and_hit<const STEP: i32, const DMG: u32>(
        inputs: Inputs<'_, HeroInput>,
        mut enemies: Query<'_, &mut Enemy>,
    ) {
        let hit = inputs.of(Player::FIRST).strike.pressed;
        for e in &mut enemies {
            e.pos.x += num(STEP as f32);
            if hit {
                e.hp = e.hp.saturating_sub(DMG);
            }
        }
    }

    fn spawn_enemies(mut entities: Entities<'_>) {
        let _ = entities.spawn((Enemy {
            pos: vec2(2, 3),
            hp: 20,
        },));
        let _ = entities.spawn((Enemy {
            pos: vec2(5, 1),
            hp: 15,
        },));
    }

    let make_v1 = || {
        Game::new("RecA")
            .add(rules_mod("digest-v1"))
            .component::<Enemy>()
            .scene(|scene: &mut Scene<First>| {
                scene.on_enter(spawn_enemies);
                scene.rules(move_and_hit::<1, 3>);
            })
    };
    let make_v2 = || {
        Game::new("RecA")
            .add(rules_mod("digest-v2"))
            .component::<Enemy>()
            .scene(|scene: &mut Scene<First>| {
                scene.on_enter(spawn_enemies);
                scene.rules(move_and_hit::<4, 5>);
            })
    };
    let make_different_shape = || {
        Game::new("RecA")
            .add(rules_mod("digest-v3"))
            .component::<EnemyV2>()
            .scene(|_: &mut Scene<First>| {})
    };

    let mut old = make_v1().test()?;
    old.start_recording()?;
    old.step()?;
    old.player(Player::FIRST).press(HeroInput::STRIKE);
    old.step()?;
    let old_digests_end = old.digest();
    let old_tick = old.committed_tick();
    assert_eq!(old_tick, 2);

    let handoff = old.__take_reload_handoff()?;
    let pre_rec = old
        .__finish_recording_at_reload()
        .expect("pre-reload recording");
    assert!(pre_rec.ended_at_reload());
    assert!(!pre_rec.starts_from_image());

    // Pre-reload recording replays under the old rules to every committed digest.
    let pre_replayed = make_v1().play_run(pre_rec)?;
    assert_eq!(pre_replayed.committed_tick(), old_tick);
    assert_eq!(pre_replayed.digest(), old_digests_end);

    // Reload into v2, record post-reload input.
    let (mut rebuilt, kept, diag, _, _) = make_v2().__start_for_reload(&handoff)?;
    assert!(kept, "expected kept world, diag={diag:?}");
    rebuilt.start_recording()?;
    let first_tick_enemies_live: Vec<(Vec2, u32)> =
        rebuilt.run(|q: Query<'_, &Enemy>| q.iter().map(|e| (e.pos, e.hp)).collect())?;
    assert_eq!(
        first_tick_enemies_live,
        vec![(vec2(4, 3), 17), (vec2(7, 1), 12)]
    );

    rebuilt.player(Player::FIRST).press(HeroInput::STRIKE);
    rebuilt.step()?;
    rebuilt.step()?;
    let live_final_digest = rebuilt.digest();
    let live_final_tick = rebuilt.committed_tick();
    assert_eq!(live_final_tick, 4);

    let post_rec = rebuilt.finish_recording().expect("post-reload recording");
    assert!(post_rec.starts_from_image());
    assert!(!post_rec.ended_at_reload());

    // Replay standalone under rebuilt rules: matches first-tick enemy places/damage and every digest.
    let loaded = {
        let path = std::env::temp_dir().join(format!("wp30-rec-a-{}.run", std::process::id()));
        post_rec.write(&path)?;
        let loaded = Recording::read(&path)?;
        drop(std::fs::remove_file(&path));
        loaded
    };
    let mut replayed = make_v2().play_run(loaded)?;
    assert_eq!(replayed.committed_tick(), live_final_tick);
    assert_eq!(replayed.digest(), live_final_digest);
    let replayed_enemies: Vec<(Vec2, u32)> =
        replayed.run(|q: Query<'_, &Enemy>| q.iter().map(|e| (e.pos, e.hp)).collect())?;
    assert_eq!(replayed_enemies, vec![(vec2(12, 3), 12), (vec2(15, 1), 7)]);

    // Refused with reason by a build whose world shape differs.
    let refused = make_different_shape().play_run(post_rec);
    assert!(
        refused.is_err(),
        "different shape build must refuse image-rooted recording"
    );
    let err = refused.err().unwrap().to_string();
    assert!(
        err.contains("Enemy"),
        "refusal should name the changed component: {err}"
    );
    Ok(())
}

/// WP30.2(b): Shared setting slider 4.0..=14.0 at 9 -> widened to 4.0..=20.0 -> moved to 20 ->
/// narrowed to 4.0..=12.0: post-reload recording holds the image at 20 plus the first-tick
/// command setting it to 12 (and no other edit) and replays standalone to 12 and every digest.
#[test]
fn shared_setting_slider_widen_move_and_narrow_clamp_recording() -> Result {
    fn make_slider(stage: u8) -> Game {
        match stage {
            14 => {
                #[derive(Settings)]
                struct Feel {
                    #[slider(4.0..=14.0, default = 9.0, label = "Run speed")]
                    speed: Num,
                }
                Game::new("Slider")
                    .add(rules_mod("slider-14"))
                    .settings::<Feel>()
                    .scene(|_: &mut Scene<First>| {})
            }
            20 => {
                #[derive(Settings)]
                struct Feel {
                    #[slider(4.0..=20.0, default = 9.0, label = "Sprint speed")]
                    speed: Num,
                }
                Game::new("Slider")
                    .add(rules_mod("slider-20"))
                    .settings::<Feel>()
                    .scene(|_: &mut Scene<First>| {})
            }
            _ => {
                #[derive(Settings)]
                struct Feel {
                    #[slider(4.0..=12.0, default = 9.0, label = "Sprint speed")]
                    speed: Num,
                }
                Game::new("Slider")
                    .add(rules_mod("slider-12"))
                    .settings::<Feel>()
                    .scene(|_: &mut Scene<First>| {})
            }
        }
    }

    let mut g14 = make_slider(14).test()?;
    g14.step()?;
    assert_eq!(
        g14.screen().settings_panel()?.value("feel.speed"),
        Some(thrum::__derive::SettingValue::Number(9.0))
    );
    let h14 = g14.__take_reload_handoff()?;

    // Widen 4..=14 -> 4..=20: keeps world at 9.
    let (mut g20, kept, diag, _, clamps) = make_slider(20).__start_for_reload(&h14)?;
    assert!(kept, "expected kept world on widen, diag={diag:?}");
    assert_eq!(clamps, Vec::<String>::new());
    assert_eq!(
        g20.screen().settings_panel()?.label("feel.speed"),
        Some("Sprint speed")
    );
    assert_eq!(
        g20.screen().settings_panel()?.value("feel.speed"),
        Some(thrum::__derive::SettingValue::Number(9.0))
    );

    // Move slider to 20 and commit.
    g20.screen().edit_setting("feel.speed", 20.0)?;
    g20.step()?;
    assert_eq!(
        g20.screen().settings_panel()?.value("feel.speed"),
        Some(thrum::__derive::SettingValue::Number(20.0))
    );
    let h20 = g20.__take_reload_handoff()?;

    // Narrow 4..=20 -> 4..=12: clamps 20 -> 12 via first-tick setting command.
    let (mut g12, kept, diag, _, clamps) = make_slider(12).__start_for_reload(&h20)?;
    assert!(kept, "expected kept world on narrow, diag={diag:?}");
    assert_eq!(clamps.len(), 1);
    assert!(
        clamps[0].contains("20") && clamps[0].contains("12"),
        "expected 20 and 12 in clamp diagnostic: {}",
        clamps[0]
    );
    g12.start_recording()?;
    g12.step()?;
    g12.step()?;
    assert_eq!(
        g12.screen().settings_panel()?.value("feel.speed"),
        Some(thrum::__derive::SettingValue::Number(12.0))
    );
    let final_digest = g12.digest();
    let final_tick = g12.committed_tick();
    let rec = g12.finish_recording().expect("post-narrow recording");
    assert!(rec.starts_from_image());

    // Standalone replay reaches 12 and every committed digest.
    let mut replayed = make_slider(12).play_run(rec)?;
    assert_eq!(replayed.committed_tick(), final_tick);
    assert_eq!(replayed.digest(), final_digest);
    assert_eq!(
        replayed.screen().settings_panel()?.value("feel.speed"),
        Some(thrum::__derive::SettingValue::Number(12.0))
    );
    Ok(())
}

/// WP30.2(c): Image-rooted recordings of kept queued hands (`weapon_hand`/`shield_hand`)
/// and bot-joined `hand_for` offer each replay standalone to every committed digest without
/// re-running phase enter, and are refused naming the missing function by builds without them.
#[test]
fn queued_hands_and_bot_hand_for_image_rooted_recordings() -> Result {
    fn weapon_hand() -> [Card; 2] {
        [Card::WeaponA, Card::WeaponB]
    }
    fn shield_hand() -> [Card; 2] {
        [Card::ShieldA, Card::ShieldB]
    }
    fn open_queued(mut offers: Offers<'_, Card>, mut trace: ResMut<'_, SceneTrace>) {
        trace.phase_enters += 1;
        let _ = offers.open(Offer::to(Player::FIRST).choices_with(weapon_hand));
        let _ = offers.open(Offer::to(Player::FIRST).choices_with(weapon_hand));
        let _ = offers.open(Offer::to(Player::FIRST).choices_with(shield_hand));
    }
    fn accept_cards(mut offers: Offers<'_, Card>) {
        let _ = offers.accept().count();
    }

    fn open_fallback_offer(mut offers: Offers<'_, Card>) {
        let _ = offers.open(Offer::to(Player::FIRST).choices([Card::ShieldA]));
    }

    let make_queued = |digest: &'static str, with_shield: bool| {
        Game::new("RecOffers")
            .add(rules_mod(digest))
            .resource(SceneTrace::default())
            .scene(move |scene: &mut Scene<First>| {
                scene.deals(weapon_hand);
                if with_shield {
                    scene.deals(shield_hand);
                }
                scene.phases(OfferPhase::One);
                if with_shield {
                    scene.phase(OfferPhase::One).on_enter(open_queued);
                } else {
                    scene.phase(OfferPhase::One).on_enter(open_fallback_offer);
                }
                scene.rules(accept_cards);
            })
    };

    let mut old = make_queued("offers-v1", true).test()?;
    old.step()?;
    let handoff = old.__take_reload_handoff()?;

    let (mut rebuilt, kept, _, _, _) =
        make_queued("offers-v2", true).__start_for_reload(&handoff)?;
    assert!(kept);
    rebuilt.start_recording()?;
    let h1 = rebuilt
        .run(|offers: Offers<'_, Card>| offers.pending(Player::FIRST))?
        .expect("hand 1");
    let h1_id = h1.offer;
    rebuilt.screen().reply(h1_id, Card::WeaponA);
    rebuilt.step()?;
    let h2 = rebuilt
        .run(|offers: Offers<'_, Card>| offers.pending(Player::FIRST))?
        .expect("hand 2");
    let h2_id = h2.offer;
    rebuilt.screen().reply(h2_id, Card::WeaponB);
    rebuilt.step()?;
    let final_digest = rebuilt.digest();
    let rec = rebuilt.finish_recording().expect("recording");
    assert!(rec.starts_from_image());

    let path = std::env::temp_dir().join(format!("wp30-rec-c1-{}.run", std::process::id()));
    rec.write(&path)?;
    let rec_copy = Recording::read(&path)?;
    drop(std::fs::remove_file(&path));

    let replayed = make_queued("offers-v2", true).play_run(rec)?;
    assert_eq!(replayed.digest(), final_digest);
    assert_eq!(replayed.resource::<SceneTrace>()?.phase_enters, 1);

    let refused = make_queued("offers-v2", false).play_run(rec_copy);
    assert!(refused.is_err());
    let err = refused.err().unwrap().to_string();
    assert!(
        err.contains("shield_hand"),
        "refusal should name shield_hand: {err}"
    );

    // Bot-joined hand_for offer recording
    fn hand_for(asked: Asked) -> [Card; 1] {
        if asked.player == Player::FIRST {
            [Card::HumanOnly]
        } else {
            [Card::BotOnly]
        }
    }
    fn open_each_bot(mut offers: Offers<'_, Card>) {
        let _ = offers.open(Offer::to_each_player().choices_with(hand_for));
    }
    fn open_each_fallback(mut offers: Offers<'_, Card>) {
        let _ = offers.open(Offer::to_each_player().choices([Card::HumanOnly]));
    }
    fn maybe_add_bot(inputs: Inputs<'_, HeroInput>, mut players: PlayersMut<'_>) {
        if inputs.of(Player::FIRST).add_bot.pressed {
            players.add_bot();
        }
    }

    let make_bot_offer = |digest: &'static str, with_hand_for: bool| {
        Game::new("RecBotOffer")
            .add(rules_mod(digest))
            .scene(move |scene: &mut Scene<First>| {
                if with_hand_for {
                    scene.deals(hand_for);
                    scene.on_enter(open_each_bot);
                } else {
                    scene.on_enter(open_each_fallback);
                }
                scene.rules(maybe_add_bot);
            })
    };

    let mut old_bot = make_bot_offer("bot-v1", true).test()?;
    old_bot.step()?;
    let bot_handoff = old_bot.__take_reload_handoff()?;
    let (mut rebuilt_bot, kept, _, _, _) =
        make_bot_offer("bot-v2", true).__start_for_reload(&bot_handoff)?;
    assert!(kept);
    rebuilt_bot.start_recording()?;
    rebuilt_bot.player(Player::FIRST).press(HeroInput::ADD_BOT);
    rebuilt_bot.step()?;
    let bot_digest = rebuilt_bot.digest();
    let bot_rec = rebuilt_bot.finish_recording().expect("bot recording");
    let path = std::env::temp_dir().join(format!("wp30-rec-c2-{}.run", std::process::id()));
    bot_rec.write(&path)?;
    let bot_rec_copy = Recording::read(&path)?;
    drop(std::fs::remove_file(&path));

    let replayed_bot = make_bot_offer("bot-v2", true).play_run(bot_rec)?;
    assert_eq!(replayed_bot.digest(), bot_digest);

    let refused_bot = make_bot_offer("bot-v2", false).play_run(bot_rec_copy);
    assert!(refused_bot.is_err());
    let err = refused_bot.err().unwrap().to_string();
    assert!(
        err.contains("hand_for"),
        "refusal should name hand_for: {err}"
    );
    Ok(())
}

/// WP30.2(d): Fallback recordings across adding a component field, missing record,
/// missing map, changed prefab requirement, capacity change, missing shield_hand, and
/// missing hand_for each hold no image, start from the carried scene entry and preserved
/// world counts, replay standalone to every committed digest, and leave dead Entity,
/// LevelPiece, and bot Player handles distinct from newly spawned/added ones.
#[test]
fn fallback_scene_reentry_recordings_preserve_dead_handles_and_counts() -> Result {
    fn first_tick_after_entry(
        carried: Res<'_, CarriedScene>,
        mut entities: Entities<'_>,
        mut level: LevelMut2d<'_>,
        mut players: PlayersMut<'_>,
        mut trace: ResMut<'_, SceneTrace>,
    ) {
        if trace.spawned.is_some() {
            return;
        }
        trace.spawned = Some(entities.spawn((Enemy {
            pos: vec2(1, 2),
            hp: 5,
        },)));
        trace.removed_carried_piece = Some(level.remove(carried.dead_piece));
        let _ = level.add_rect(Rect::new(vec2(40, 40), vec2(44, 44)), Layer::new("wall"));
        players.add_bot();
    }

    fn verify_after_first_tick(
        carried: Res<'_, CarriedScene>,
        level: Level2d<'_>,
        players: Players<'_>,
        mut trace: ResMut<'_, SceneTrace>,
    ) {
        trace.new_rect_solid = level.solid_at(vec2(41, 41)) == Some(Layer::new("wall"));
        trace.carried_bot_status = Some(players.status(carried.dead_bot));
        trace.human_status = Some(players.status(Player::FIRST));
        trace.new_bot = players
            .iter()
            .find(|&p| players.status(p) == PlayerStatus::Bot);
    }

    fn enter_carried_from_first(
        mut entities: Entities<'_>,
        mut level: LevelMut2d<'_>,
        mut players: PlayersMut<'_>,
        mut scenes: Scenes<'_>,
        mut trace: ResMut<'_, SceneTrace>,
    ) {
        if trace.entered_once {
            return;
        }
        trace.entered_once = true;
        let dead_entity = entities.spawn((Enemy {
            pos: vec2(0, 0),
            hp: 1,
        },));
        let dead_piece = level.add_rect(Rect::new(vec2(0, 0), vec2(2, 2)), Layer::new("wall"));
        let dead_bot = players.add_bot().expect("bot");
        players.remove_bot(dead_bot);
        scenes.go_to(CarriedScene {
            dead_entity,
            dead_piece,
            dead_bot,
        });
    }

    fn check_live_and_replay(live: &TestGame, replayed: &TestGame) -> Result {
        for game in [live, replayed] {
            let carried = game.scene::<CarriedScene>()?;
            assert!(
                !game.alive(carried.dead_entity),
                "carried Entity must stay dead"
            );
            let trace = game.resource::<SceneTrace>()?;
            assert_eq!(trace.removed_carried_piece, Some(false));
            assert!(trace.new_rect_solid, "new rectangle must be solid");
            assert_eq!(trace.carried_bot_status, Some(PlayerStatus::Gone));
            let new_bot = trace.new_bot.expect("new bot present");
            assert_ne!(
                new_bot, carried.dead_bot,
                "new bot must have a distinct Player"
            );
            assert_eq!(trace.human_status, Some(PlayerStatus::Here));
        }
        Ok(())
    }

    fn shield_hand() -> [Card; 1] {
        [Card::ShieldA]
    }
    fn hand_for(_: Asked) -> [Card; 1] {
        [Card::HumanOnly]
    }
    fn load_maps(
        holder: Res<'_, RefHolder>,
        records: Content<'_, MapsRecord>,
        mut level: LevelMut2d<'_>,
    ) {
        for (i, m) in records.get(holder.record).maps.iter().enumerate() {
            let _ = level.add_tiles(m, vec2(i as i32 * 8, 0));
        }
    }

    #[derive(Clone, Copy)]
    enum Fallback {
        ComponentField,
        Capacity,
        MissingRecord,
        MissingMap,
        ChangedPrefab,
        MissingShieldHand,
        MissingHandFor,
    }

    let cases = [
        Fallback::ComponentField,
        Fallback::Capacity,
        Fallback::MissingRecord,
        Fallback::MissingMap,
        Fallback::ChangedPrefab,
        Fallback::MissingShieldHand,
        Fallback::MissingHandFor,
    ];

    fn open_fallback_offers(mut offers: Offers<'_, Card>) {
        let _ = offers.open(Offer::to(Player::FIRST).choices_with(shield_hand));
        let _ = offers.open(Offer::to(Player::FIRST).choices_with(shield_hand));
        let _ = offers.open(Offer::to_each_player().choices_with(hand_for));
    }

    for case in cases {
        let handoff = __library_load_scope(|| -> Result<String> {
            let rec_old: &'static IdDeclaration =
                Box::leak(Box::new(IdDeclaration::new::<MapsRecord>(
                    "rec_old", "fb_old", "REC_OLD",
                )));
            rec_old.register();
            let prefab_old: &'static Declaration = Box::leak(Box::new(
                Declaration::new("unit", "fb_old", "UNIT", Prefab::<()>::__requirement())
                    .with_requirement_name(Prefab::<()>::__requirement_name()),
            ));
            prefab_old.__register();
            let rec_id: Id<MapsRecord> = Id::__declared(rec_old);
            let unit: Prefab<()> = Prefab::__declared(prefab_old);

            let mut old = Game::new("Fallback")
                .add(rules_mod("fb-v1"))
                .max_entities(128)
                .component::<Enemy>()
                .scene(|scene: &mut Scene<First>| {
                    scene.tiles(wall_tileset());
                    scene.rules(enter_carried_from_first);
                })
                .scene(|scene: &mut Scene<CarriedScene>| {
                    scene.tiles(wall_tileset());
                    scene.deals(shield_hand);
                    scene.deals(hand_for);
                    scene.on_enter(load_maps);
                    scene.on_enter(open_fallback_offers);
                    scene.rules(first_tick_after_entry);
                    scene.rules(verify_after_first_tick);
                })
                .prefab(
                    unit,
                    (Enemy {
                        pos: vec2(0, 0),
                        hp: 1,
                    },),
                )
                .resource(RefHolder {
                    record: rec_id,
                    prefab: Some(unit),
                })
                .resource(SceneTrace::default())
                .test_setup()
                .with_content(
                    "rec_old",
                    MapsRecord {
                        maps: vec![
                            Tilemap::from_rows(["###", "# #", "###"]),
                            Tilemap::from_rows(["###", "# #", "###"]),
                        ],
                    },
                )
                .start()?;
            old.step()?;
            assert!(old.in_scene::<CarriedScene>());
            old.step()?;
            old.__take_reload_handoff()
        })?;

        let build_rebuilt = || -> Result<thrum::TestSetup> {
            let rec_name = match case {
                Fallback::MissingRecord => "rec_renamed",
                _ => "rec_old",
            };
            let rec_decl: &'static IdDeclaration =
                Box::leak(Box::new(IdDeclaration::new::<MapsRecord>(
                    rec_name,
                    "fb_new",
                    if rec_name == "rec_old" {
                        "REC_OLD"
                    } else {
                        "REC_NEW"
                    },
                )));
            rec_decl.register();
            let rec_id: Id<MapsRecord> = Id::__declared(rec_decl);

            let prefab_same: &'static Declaration = Box::leak(Box::new(
                Declaration::new("unit", "fb_new", "UNIT", Prefab::<()>::__requirement())
                    .with_requirement_name(Prefab::<()>::__requirement_name()),
            ));
            let prefab_req: &'static Declaration = Box::leak(Box::new(
                Declaration::new("unit", "fb_new2", "UNIT", Prefab::<Enemy>::__requirement())
                    .with_requirement_name(Prefab::<Enemy>::__requirement_name()),
            ));

            let mut g = Game::new("Fallback")
                .add(rules_mod("fb-v2"))
                .max_entities(if matches!(case, Fallback::Capacity) {
                    256
                } else {
                    128
                })
                .component::<Enemy>();
            if matches!(case, Fallback::ComponentField) {
                g = g.component::<EnemyV2>();
            }
            let maps = if matches!(case, Fallback::MissingMap) {
                vec![Tilemap::from_rows(["###", "# #", "###"])]
            } else {
                vec![
                    Tilemap::from_rows(["###", "# #", "###"]),
                    Tilemap::from_rows(["###", "# #", "###"]),
                ]
            };
            let mut g = g
                .scene(|scene: &mut Scene<First>| {
                    scene.tiles(wall_tileset());
                    scene.rules(enter_carried_from_first);
                })
                .scene(move |scene: &mut Scene<CarriedScene>| {
                    scene.tiles(wall_tileset());
                    if !matches!(case, Fallback::MissingShieldHand) {
                        scene.deals(shield_hand);
                    }
                    if !matches!(case, Fallback::MissingHandFor) {
                        scene.deals(hand_for);
                    }
                    scene.on_enter(load_maps);
                    scene.rules(first_tick_after_entry);
                    scene.rules(verify_after_first_tick);
                })
                .resource(SceneTrace::default());
            if matches!(case, Fallback::ChangedPrefab) {
                prefab_req.__register();
                let unit: Prefab<Enemy> = Prefab::__declared(prefab_req);
                g = g.prefab(unit, ()).resource(RefHolder {
                    record: rec_id,
                    prefab: None,
                });
            } else {
                prefab_same.__register();
                let unit: Prefab<()> = Prefab::__declared(prefab_same);
                g = g
                    .prefab(
                        unit,
                        (Enemy {
                            pos: vec2(0, 0),
                            hp: 1,
                        },),
                    )
                    .resource(RefHolder {
                        record: rec_id,
                        prefab: Some(unit),
                    });
            }
            Ok(g.test_setup().with_content(rec_name, MapsRecord { maps }))
        };

        let (mut live, kept, diag, warn, _) = __library_load_scope(|| -> Result<_> {
            let rebuilt_game = build_rebuilt()?;
            rebuilt_game.__start_for_reload(&handoff)
        })?;
        assert!(!kept, "fallback case must refuse image");
        assert!(diag.is_some(), "fallback case must report diagnostic");
        assert!(
            warn.is_none(),
            "CarriedScene must be re-entered, got {warn:?}"
        );
        assert!(live.in_scene::<CarriedScene>());

        live.start_recording()?;
        live.step()?;
        live.step()?;
        let live_digest = live.digest();
        let rec = live.finish_recording().expect("fallback recording");
        assert!(
            !rec.starts_from_image(),
            "fallback recording must hold NO world image"
        );

        let replayed = __library_load_scope(|| -> Result<_> {
            let replay_game = build_rebuilt()?;
            replay_game.__play_run(rec)
        })?;
        assert_eq!(replayed.digest(), live_digest);
        check_live_and_replay(&live, &replayed)?;
    }
    Ok(())
}
