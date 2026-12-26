//! What a game writes that nothing in it uses: refused where that is never right, and told once
//! where it can be.

use thrum::prelude::*;

#[derive(Component)]
struct Tag;
#[derive(Command)]
struct Buy(u16);
#[derive(Event)]
struct Rang;
#[derive(Event)]
struct Knocked;
#[derive(Resource, Default)]
struct Score(u32);
#[derive(Settings)]
struct Feel {
    #[toggle]
    ready: bool,
}
#[derive(Settings)]
struct Glare {
    #[toggle]
    bright: bool,
}
#[derive(Scene, Default)]
struct Menu;
#[derive(Scene)]
struct Arena;
#[derive(Scene)]
struct Lost;
#[derive(Actions)]
struct Roll {
    #[bind(Key::Space)]
    push: Button,
}

fn flat() -> Camera2d {
    Camera2d::fit_height(10.0)
}

fn deep() -> Camera3d {
    Camera3d::looking_at([0.0, 5.0, 5.0], [0.0, 0.0, 0.0])
}

fn tagged(_: Query<'_, &Tag>) {}

/// Start the game and hold what refuses it against the sentences it has to say.
fn refused(code: &str, says: &[&str], scene: impl FnOnce(&mut Scene) + 'static) {
    let error = Game::new("Room")
        .scene(scene)
        .test()
        .err()
        .unwrap_or_else(|| panic!("{says:?} was not refused"));
    let text = error.to_string();
    assert_eq!(error.code(), code, "{text}");
    for part in says {
        assert!(text.contains(part), "{part:?} is not in: {text}");
    }
}

/// Everything a game's screen says in three pictures.
fn said(scene: impl FnOnce(&mut Scene) + 'static) -> Vec<String> {
    said_in_steps(10, 90, scene)
}

/// The same, with a picture every `step` of `ticks` ticks.
fn said_in_steps(step: u64, ticks: u64, scene: impl FnOnce(&mut Scene) + 'static) -> Vec<String> {
    let mut game = Game::new("Room").scene(scene).test().expect("game");
    for _ in 0..ticks / step {
        game.step_ticks(step).expect("step");
        game.screen().picture(true).expect("picture");
    }
    game.screen().diagnostics().to_vec()
}

/// Assert that one sentence was said, once.
fn told(parts: &[&str], scene: impl FnOnce(&mut Scene) + 'static) {
    let lines = said(scene);
    assert_eq!(lines.len(), 1, "{lines:?}");
    for part in parts {
        assert!(lines[0].contains(part), "{part:?} is not in: {}", lines[0]);
    }
}

#[test]
fn a_setting_of_the_other_kind_of_scene_is_refused_with_its_counterpart() {
    refused(
        "T0221",
        &["scene.background(..)", "scene.sky(..)"],
        |scene| {
            scene.camera(deep());
            scene.background(Color::NIGHT);
        },
    );
    refused("T0221", &["scene.lighting(..)", "Light3d"], |scene| {
        scene.camera(deep());
        scene.lighting(Lighting2d::ambient(Color::NIGHT));
    });
    refused("T0221", &["scene.shader(..)"], |scene| {
        scene.camera(deep());
        scene.shader(ShaderAsset::new("tint"));
    });
    let game = Game::new("Room").scene(|scene: &mut Scene| scene.camera(flat()));
    let error = game.look(Look::plain()).test().err().expect("refused");
    assert!(
        error.to_string().contains("no scene of the game is 3D"),
        "{error}"
    );
}

#[test]
fn a_frame_function_that_draws_in_the_other_kind_of_game_is_refused() {
    refused("T0221", &["Draw2d", "are 3D", "Model"], |scene| {
        scene.camera(deep());
        scene.each_frame(|_: Draw2d<'_>| {});
    });
    refused("T0221", &["Shown<Sprite>", "Shown<Model>"], |scene| {
        scene.camera(deep());
        scene.each_frame(|_: Shown<'_, Sprite>| {});
    });
    refused(
        "T0221",
        &["Shown<Model>", "are 2D", "Shown<Sprite>"],
        |scene| {
            scene.camera(flat());
            scene.each_frame(|_: Shown<'_, Model>| {});
        },
    );
    refused(
        "T0218",
        &["Screen<Camera3d>", "Screen<Camera2d>"],
        |scene| {
            scene.camera(flat());
            scene.each_frame(|_: Screen<'_, Camera3d>| {});
        },
    );
    refused(
        "T0218",
        &["Screen<Camera2d>", "Screen<Camera3d>"],
        |scene| {
            scene.camera(deep());
            scene.each_frame(|_: Screen<'_, Camera2d>| {});
        },
    );
    refused("T0218", &["Screen<Sky>", "scene.background(..)"], |scene| {
        scene.camera(flat());
        scene.each_frame(|_: Screen<'_, Sky>| {});
    });
    let lens = &["Screen<Lens>", "no lens", "scene.lens(Lens::clean())"];
    refused("T0218", lens, |scene| {
        scene.camera(deep());
        scene.each_frame(|_: Screen<'_, Lens>| {});
    });
}

#[test]
fn physics_settings_without_a_step_name_the_step() {
    refused(
        "T0221",
        &["scene.physics3d(..)", "physics3d::step"],
        |scene| {
            scene.physics3d(Physics3d::gravity(vec3(0, -2, 0)));
        },
    );
    refused(
        "T0221",
        &["scene.physics2d(..)", "physics::step"],
        |scene| {
            scene.physics2d(Physics2d::gravity(vec2(0, -2)));
        },
    );
}

#[test]
fn physics_settings_that_a_rule_or_a_picture_reads_need_no_step() {
    let start = |scene: fn(&mut Scene)| Game::new("Room").scene(scene).test().map(|_| ());
    start(|scene| {
        scene.camera(deep());
        scene.physics3d(Physics3d::gravity(vec3(0, -3, 0)));
        scene.rules(|physics: Res<'_, Physics3d>| assert_eq!(physics.gravity_now().y, -3));
    })
    .expect("a rule reads the gravity");
    start(|scene| {
        scene.physics2d(Physics2d::gravity(vec2(0, -3)));
        scene.each_frame(|physics: Res<'_, Physics2d>| assert_eq!(physics.gravity_now().y, -3));
    })
    .expect("a frame function reads the gravity");
}

#[test]
fn a_camera_or_a_control_line_without_a_character_asks_for_one() {
    refused(
        "T0222",
        &["the camera follows", "scene.players().spawn(..)"],
        |scene| {
            scene.camera(Camera3d::following_my_character());
        },
    );
    refused("T0222", &["the camera follows"], |scene| {
        scene.camera(flat().following_my_character());
    });
    refused("T0222", &["controls a player's character"], |scene| {
        scene.players().control(|_: &Tag, _: &Roll| {});
    });
    // A rule that hands characters over is as good as a spawn line.
    let given = Game::new("Room").scene(|scene: &mut Scene| {
        scene.camera(flat().following_my_character());
        scene.rules(|_: PlayersMut<'_>| {});
    });
    given.test().expect("a rule may hand over a character");
}

#[test]
fn a_scene_that_accepts_one_nobody_described_names_it() {
    let game = Game::new("Room").scene(|scene: &mut Scene<Menu>| scene.accepts::<Lost>());
    let error = game.test().err().expect("refused").to_string();
    assert!(
        error.contains("Menu") && error.contains("accepts Lost"),
        "{error}"
    );
}

#[test]
fn a_look_without_a_camera_to_show_it_asks_for_the_camera() {
    refused("T0301", &["Model", "scene.camera(Camera3d::"], |scene| {
        scene.camera(flat());
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn((Transform3d::at(0, 0, 0), Model::sphere(1)));
        });
    });
    refused("T0301", &["Shape2d", "scene.camera(Camera2d::"], |scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn((Transform2d::at(0, 0), Shape2d::circle(1)));
        });
    });
    refused("T0301", &["Body3d", "physics3d::step"], |scene| {
        scene.camera(deep());
        scene.on_enter(|mut entities: Entities<'_>| {
            entities.spawn((Transform3d::at(0, 0, 0), Body3d::dynamic()));
        });
    });
}

#[test]
fn an_entity_that_nothing_shows_is_told_of_once() {
    told(
        &["Shape2d: an entity with Tag has one", "Give it a Model"],
        |scene| {
            scene.camera(deep());
            scene.rules(tagged);
            scene.on_enter(|mut entities: Entities<'_>| {
                for x in 0..3 {
                    entities.spawn((Tag, Transform2d::at(x, 0), Shape2d::circle(1)));
                }
            });
        },
    );
    told(
        &["Model: an entity with Tag has one and no Transform3d"],
        |scene| {
            scene.camera(deep());
            scene.rules(tagged);
            scene.on_enter(|mut entities: Entities<'_>| {
                entities.spawn((Tag, Model::sphere(1)));
            });
        },
    );
    // One that comes while the game runs is found as well.
    told(
        &["Shape2d: an entity with Tag has one and no Transform2d"],
        |scene| {
            scene.camera(flat());
            scene.rules(tagged);
            scene.rules(|mut entities: Entities<'_>, tick: Tick| {
                if tick.every(seconds(1)) {
                    entities.spawn((Tag, Shape2d::circle(1)));
                }
            });
        },
    );
}

#[test]
fn a_model_or_a_lamp_in_a_flat_game_is_told_of_once() {
    fn spawns(scene: &mut Scene, what: impl Spawn + Copy) {
        scene.camera(flat());
        scene.rules((tagged, |_: Query<'_, (&mut Model, &mut Light3d)>| {}));
        scene.on_enter(move |mut entities: Entities<'_>| {
            entities.spawn(what);
            entities.spawn(what);
        });
    }
    let place = Transform3d::at(0, 0, 0);
    told(
        &["Model: an entity with Tag", "a Shape2d", "Camera3d::"],
        move |scene| spawns(scene, (Tag, place, Model::sphere(1))),
    );
    told(
        &["Light3d: an entity with Tag", "a Light2d", "Camera3d::"],
        move |scene| spawns(scene, (Tag, place, Light3d::point(Color::WHITE, 4))),
    );
}

#[cfg(feature = "play")]
#[test]
fn a_level_that_no_camera_shows_asks_for_the_camera() {
    fn build(mut level: LevelMut3d<'_>) {
        level.add(Model::cuboid(10, 1, 10), Vec3::ZERO, Layer::new("ground"));
        level.place(Model::sphere(1), Vec3::UP);
    }
    let line = [
        "LevelMut3d: the game's one scene builds a 3D level",
        "none of it is drawn",
        "scene.camera(Camera3d::looking_at(",
    ];
    told(&line, |scene| scene.on_enter(build));
    told(&line, |scene| {
        scene.camera(flat());
        scene.on_enter(build);
    });
    // A sky makes the scene 3D and points nothing at the level.
    let up = ["Camera3d:", "a 3D level to show and no camera"];
    told(&up, |scene| {
        scene.sky(Sky::clear());
        scene.on_enter(build);
    });
    told(&["Camera3d:", "a ground to show"], |scene| {
        scene.ground(Ground::flat());
    });
    let shown = |scene: fn(&mut Scene)| assert_eq!(said(scene), [""; 0]);
    shown(|scene| {
        scene.camera(deep());
        scene.on_enter(build);
    });
    shown(|scene| {
        scene.sky(Sky::clear());
        scene.on_enter(build);
        scene.each_frame(|mut camera: Screen<'_, Camera3d>| *camera = deep());
    });
    // A wall that is only solid was never meant to be seen.
    shown(|scene| {
        scene.on_enter(|mut level: LevelMut3d<'_>| {
            level.add_box(Vec3::ZERO, vec3(1, 1, 1), Layer::new("wall"));
        });
    });
}

#[test]
fn a_body_in_a_scene_that_never_steps_is_told_of_once() {
    let bodies = |scene: &mut Scene, body: Body3d| {
        scene.camera(deep());
        scene.rules((tagged, |_: Query<'_, &mut Body3d>, _: Space3d<'_>| {}));
        scene.on_enter(move |mut entities: Entities<'_>| {
            let place = Transform3d::at(0, 5, 0);
            entities.spawn((Tag, place, Collider3d::sphere(1), body));
        });
    };
    told(
        &["Body3d: an entity with Tag", "physics3d::step"],
        move |scene| bodies(scene, Body3d::dynamic()),
    );
    assert_eq!(said(move |scene| bodies(scene, Body3d::fixed())), [""; 0]);
    let stepped = said(move |scene| {
        bodies(scene, Body3d::dynamic());
        scene.rules(physics3d::step);
    });
    assert_eq!(stepped, [""; 0]);
}

#[test]
fn a_body_that_falls_through_a_ground_that_is_only_drawn_is_told_of_once() {
    let falls = |scene: &mut Scene, ground: Ground| {
        scene.camera(deep());
        scene.ground(ground);
        scene.rules((tagged, physics3d::step));
        scene.on_enter(|mut entities: Entities<'_>| {
            let (place, ball) = (Transform3d::at(0, 1, 0), Collider3d::sphere(1));
            entities.spawn((Tag, place, ball, Body3d::dynamic()));
        });
    };
    told(
        &[
            "Ground: an entity with Tag fell through",
            "Ground::flat().on(",
        ],
        move |scene| falls(scene, Ground::flat()),
    );
    let solid = said(move |scene| falls(scene, Ground::flat().on(Layer::new("ground"))));
    assert_eq!(solid, [""; 0]);
}

/// A sea is drawn as a ground without a layer, and things live in it.
#[test]
fn what_lives_dives_or_is_put_below_a_ground_that_is_only_drawn_did_not_fall() {
    fn sea(scene: &mut Scene, from: i32, step: Vec3) {
        scene.camera(deep());
        scene.ground(Ground::flat());
        scene.rules(
            move |mut swimmers: Query<'_, &mut Transform3d, With<Tag>>| {
                for swimmer in &mut swimmers {
                    swimmer.position += step;
                }
            },
        );
        scene.rules(physics3d::step);
        scene.on_enter(move |mut entities: Entities<'_>| {
            let (place, body) = (Transform3d::at(0, from, 0), Body3d::kinematic());
            entities.spawn((Tag, place, Collider3d::sphere(1), body));
        });
    }
    for (what, from, step) in [
        ("a fish", -5, vec3(num(0.01), 0, 0)),
        ("a fish on its way down", -1, vec3(0, num(-0.05), 0)),
        ("a diver", 1, vec3(0, num(-0.03), 0)),
        ("a thing that is put away", 1, vec3(0, -50, 0)),
    ] {
        let lines = said_in_steps(1, 180, move |scene| sea(scene, from, step));
        assert_eq!(lines, [""; 0], "{what}");
    }
    let falling = vec3(0, num(-0.1), 0);
    let lines = said_in_steps(1, 180, move |scene| sea(scene, 1, falling));
    assert!(
        lines.len() == 1 && lines[0].contains("fell through"),
        "{lines:?}"
    );
}

#[test]
fn a_dressing_on_something_that_is_not_shown_is_told_of_once() {
    fn room(scene: &mut Scene) {
        scene.camera(deep());
        scene.rules(tagged);
        scene.each_frame(
            |tags: Query<'_, Entity, With<Tag>>, mut shown: Shown<'_, Model>| {
                for tag in &tags {
                    shown.of(tag).turn_y(1.0);
                }
            },
        );
    }
    told(
        &["Shown<Model>: an entity with Tag has no Model"],
        |scene| {
            room(scene);
            scene.on_enter(|mut entities: Entities<'_>| {
                entities.spawn((Tag, Transform3d::at(0, 0, 0)));
            });
        },
    );
    // What the entity carries is shown where the dressing puts it.
    let carried = said(|scene| {
        room(scene);
        scene.on_enter(|mut entities: Entities<'_>| {
            let holder = entities.spawn((Tag, Transform3d::at(0, 0, 0)));
            let hat = entities.spawn((Transform3d::at(0, 1, 0), Model::sphere(1)));
            entities
                .attach(hat)
                .to(holder)
                .keep_local(Transform3d::at(0, 1, 0));
        });
    });
    assert_eq!(carried, [""; 0]);
}

#[test]
fn a_command_that_no_rule_reads_is_told_of_once() {
    fn sends(mut outbox: Outbox<'_>) {
        assert_eq!(outbox.send(Buy(3)), Delivery::Queued);
    }
    told(&["Buy:", "Commands<Buy>"], |scene| scene.each_frame(sends));
    let read = said(|scene| {
        scene.each_frame(sends);
        scene.rules(|mut commands: Commands<'_, Buy>| {
            assert!(commands.read().all(|(_, buy)| buy.0 == 3));
        });
    });
    assert_eq!(read, [""; 0]);
}

#[test]
fn the_check_says_what_nothing_reads() {
    let game = Game::new("Room")
        .scene(|scene: &mut Scene<Menu>| {
            scene.accepts::<Menu>();
            scene.resource(Score(0));
            scene.rules((
                |mut rang: Emit<'_, Rang>| rang.send(Rang),
                |knocks: Events<'_, Knocked>| assert_eq!(knocks.read().len(), 0),
                |contacts: Events<'_, Contact3d>| assert_eq!(contacts.read().len(), 0),
            ));
            scene.each_frame(|_: Screen<'_, Lighting2d>| {});
            scene.each_frame(|_: Screen<'_, ShaderInputs>| {});
        })
        .scene(|_: &mut Scene<Arena>| {})
        .settings::<Feel>()
        .local_settings::<Glare>();
    let lines = game.__unread();
    for part in [
        "event Rang is sent, and no rule or frame function reads it",
        "reads event Knocked, and no rule sends it. Send it with Emit<Knocked>",
        "reads Contact3d, and it::used_by_nothing::Menu never moves bodies",
        "resource Score is provided, and no rule or frame function reads it",
        "setting Feel is registered, and no rule or frame function reads it",
        "setting Glare is registered, and no frame function reads it",
        "scene Arena is never entered",
        "takes Screen<Lighting2d>, and no scene of the game is lit",
        "takes Screen<ShaderInputs>, and no scene of the game has a shader",
    ] {
        assert!(
            lines.iter().any(|line| line.contains(part)),
            "{part:?} is not in {lines:#?}"
        );
    }
    assert_eq!(lines.len(), 9, "{lines:#?}");
}

#[test]
fn the_check_says_nothing_of_a_game_whose_every_part_is_read() {
    let game = Game::new("Room")
        .scene(|scene: &mut Scene<Menu>| {
            scene.accepts::<Arena>();
            scene.rules((
                |mut rang: Emit<'_, Rang>, score: Res<'_, Score>| {
                    assert!(
                        score.0 == 0
                            || !{
                                rang.send(Rang);
                                true
                            }
                    );
                },
                |rings: Events<'_, Rang>, feel: Res<'_, Feel>| {
                    assert!(feel.ready || rings.read().len() < 2);
                },
            ));
            scene.each_frame(|glare: Screen<'_, Glare>| assert!(!glare.bright));
        })
        .scene(|_: &mut Scene<Arena>| {})
        .resource(Score(0))
        .settings::<Feel>()
        .local_settings::<Glare>();
    assert_eq!(game.__unread(), [""; 0]);
}

const SHOP: InputContext = InputContext::new("shop");

#[derive(Actions)]
#[context(SHOP)]
struct Shop {
    #[bind(Key::Space)]
    buy: Button,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "a screen or a rule takes its input whole"
)]
fn buys(shop: MyInput<'_, Shop>) {
    assert!(!shop.buy.held);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "a screen or a rule takes its input whole"
)]
fn trades(shop: Inputs<'_, Shop>) {
    assert!(shop.iter().all(|(_, shop)| !shop.buy.held));
}

fn unread(scene: impl FnOnce(&mut Scene) + 'static) -> Vec<String> {
    Game::new("Market").scene(scene).__unread()
}

#[test]
fn a_map_whose_input_context_nothing_enters_is_told_of() {
    for lines in [
        unread(|scene| scene.each_frame(buys)),
        unread(|scene| {
            scene.rules(trades);
        }),
    ] {
        assert_eq!(lines.len(), 1, "{lines:?}");
        for part in ["reads Shop", "\"shop\"", "scene.input_context(..)"] {
            assert!(lines[0].contains(part), "{part:?} is not in {}", lines[0]);
        }
    }
    let entered = unread(|scene| {
        scene.input_context(SHOP);
        scene.each_frame(buys);
    });
    assert_eq!(entered, [""; 0]);
    // A frame function may go there later, and a scene may want no controls at all.
    let later = unread(|scene| {
        scene.input_context(InputContext::new("cutscene"));
        scene.each_frame((buys, |mut context: Screen<'_, InputContext>| {
            *context = SHOP;
        }));
    });
    assert_eq!(later, [""; 0]);
}

#[test]
fn a_misspelt_input_context_is_told_of() {
    let lines = unread(|scene| {
        scene.input_context(InputContext::new("Shop"));
        scene.each_frame((buys, |_: Screen<'_, InputContext>| {}));
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("\"Shop\"") && lines[0].contains("\"shop\""));
    told(&["InputContext:", "\"shopp\"", "\"shop\""], |scene| {
        scene.each_frame((buys, |mut context: Screen<'_, InputContext>| {
            *context = InputContext::new("shopp");
        }));
    });
}

#[test]
fn a_prompt_for_a_key_that_nothing_reads_is_told_of_once() {
    fn hint(mut ui: Ui<'_>) {
        ui.center(|ui| {
            ui.prompt(Roll::PUSH);
        });
    }
    told(&["Roll:", "Inputs<Roll>", "MyInput<Roll>"], |scene| {
        scene.each_frame(hint);
    });
    let read = said(|scene| {
        scene.each_frame(hint);
        scene.rules(|rolls: Inputs<'_, Roll>| {
            assert!(rolls.iter().all(|(_, roll)| !roll.push.held));
        });
    });
    assert_eq!(read, [""; 0]);
}

#[test]
fn a_clip_that_the_model_does_not_have_is_told_of_once() {
    const FOX: ModelAsset = ModelAsset::new("fox", [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]);
    const BITE: ModelClip = ModelClip::new("fox", "Bite", 0.5);
    const WALK: ModelClip = ModelClip::new("person", "Walk", 0.5);
    fn stands(model: &Model) -> impl FnOnce(&mut Scene) + use<> {
        let model = *model;
        move |scene| {
            scene.camera(deep());
            scene.rules(tagged);
            scene.on_enter(move |mut entities: Entities<'_>| {
                entities.spawn((Tag, Transform3d::at(0, 0, 0), model));
            });
        }
    }
    told(
        &["T0614", "an entity with Tag", "model fox has no clip Walk"],
        stands(&Model::new(FOX).playing(WALK)),
    );
    told(
        &["plays the clip Bite on a plain shape"],
        stands(&Model::cuboid(1, 1, 1).playing(BITE)),
    );
    assert_eq!(said(stands(&Model::new(FOX).playing(BITE))), [""; 0]);
}

#[derive(Content)]
struct Fish {
    weight: u32,
}

#[test]
fn records_that_nothing_reads_are_told_of() {
    fn weigh(fish: Content<'_, Fish>) {
        assert!(fish.iter().all(|(_, fish)| fish.weight > 0));
    }
    let lines = Game::new("Pond")
        .content::<Fish>("fish")
        .scene(|_: &mut Scene| {})
        .__unread();
    assert_eq!(lines.len(), 1, "{lines:?}");
    for part in ["content Fish", "assets/content/fish", "Content<Fish>"] {
        assert!(lines[0].contains(part), "{part:?} is not in {}", lines[0]);
    }
    for screen in [false, true] {
        let read = Game::new("Pond")
            .content::<Fish>("fish")
            .scene(move |scene: &mut Scene| {
                if screen {
                    scene.each_frame(weigh);
                } else {
                    scene.rules(weigh);
                }
            })
            .__unread();
        assert_eq!(read, [""; 0]);
    }
}
