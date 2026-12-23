//! A windowless SDK game driven by the tool and a separate typed fixture oracle.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    io::{self, BufRead as _, Write as _},
    sync::{Arc, Mutex, mpsc},
};

use serde_json::{Value, json};
use thrum::{__derive::SliderField as _, prelude::*};

struct Allocator;

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;

thread_local! {
    static ALLOCATIONS: Cell<Option<usize>> = const { Cell::new(None) };
}

fn allocated() {
    let _observed = ALLOCATIONS.try_with(|count| {
        if let Some(value) = count.get() {
            count.set(Some(value + 1));
        }
    });
}

#[expect(
    unsafe_code,
    reason = "count allocations of a warmed tick without changing its allocator"
)]
// SAFETY: Each request is forwarded unchanged to the original allocator.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        allocated();
        // SAFETY: The caller provided this layout to GlobalAlloc.
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        allocated();
        // SAFETY: The pointer and layout go back to the original allocator.
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: The pointer and layout go back to the original allocator.
        unsafe {
            System.dealloc(ptr, layout);
        }
    }
}

prefabs! {
    pub(super) const ENEMY: Prefab = "enemy";
    pub(super) const CRATE: Prefab = "crate";
}

#[derive(Component)]
struct Health {
    points: u32,
}

#[derive(Component)]
struct Cooldown {
    left: u32,
    limit: u32,
}

#[derive(Settings)]
struct Feel {
    #[slider(0.0..=10.0, default = 1.0)]
    speed: Num,
}

#[derive(Settings)]
struct Sun {
    #[slider(0.0..=90.0, default = 25.0)]
    angle: f32,
}

#[derive(Resource)]
struct Clock {
    edited: u32,
    seen_edited: u32,
    ordinary: u32,
    marked: u32,
    speed: Num,
    timer: Timer,
    left: Seconds,
    held: bool,
    pressed: bool,
    fire: Button,
    axis: Num,
    aim: Angle,
    look: Aim,
}

#[derive(Data)]
struct Loot {
    count: u32,
}

#[derive(Data)]
enum Mode {
    Walk,
    Run { stride: Num },
}

#[derive(Data, Default)]
struct Score {
    points: u32,
}

#[derive(Resource)]
struct Pack {
    bonus: Option<u32>,
    loot: Option<Loot>,
    slots: List<u32, 4>,
    mode: Mode,
    waves: [u32; 2],
    wait: Option<Seconds>,
    pauses: List<Seconds, 4>,
    pair: (u32, Seconds),
    current: Prefab,
    other: Prefab,
    next: Option<Prefab>,
    queued: List<Prefab, 2>,
}

mod display {
    #[derive(thrum::Settings)]
    pub(super) struct Options {
        #[toggle]
        pub(super) labels: bool,
    }
}

mod difficulty {
    #[derive(thrum::Settings)]
    pub(super) struct Options {
        #[toggle]
        pub(super) assist: bool,
    }
}

#[derive(Content)]
struct Item {
    value: u32,
}

#[derive(Resource)]
struct Names {
    mark: Mark,
    part: Part,
    item: Id<Item>,
    other_mark: Mark,
    other_part: Part,
    other_item: Id<Item>,
}

const FRAME: SpriteAsset = SpriteAsset::new("actor/run");
const CLIP: ClipAsset = ClipAsset::new("actor/run-cycle");

#[derive(Resource, Default)]
struct AnimationSet {
    clips: List<ClipAsset, 2>,
}

#[derive(Scene)]
struct Room {
    number: u32,
}

impl Default for Room {
    fn default() -> Self {
        Self { number: 23 }
    }
}

#[derive(Scene)]
struct Shop {
    number: u32,
}

#[derive(Resource, Default)]
struct Travel {
    shopping: bool,
    exits: u32,
    entries: u32,
}

#[derive(Phase)]
enum Market {
    Open,
}

#[derive(Phase)]
enum Stage {
    Active,
}

#[derive(Actions)]
struct Pad {
    #[bind(Key::Space)]
    hold: Button,
    #[bind(Key::F, Key::J)]
    fire: Button,
    #[bind(Keys::A_D)]
    move_x: Axis,
    #[bind(Mouse::look_x())]
    aim: Heading,
    #[bind(Pad::RIGHT_STICK)]
    #[aim(pitch = -45.0..=45.0)]
    look: Aim,
}

fn cool(mut crowd: Query<'_, &mut Cooldown>) {
    for cooldown in &mut crowd {
        cooldown.left = cooldown.left.saturating_sub(1);
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "typed SDK rule parameters are passed by value"
)]
fn ordinary(
    input: Inputs<'_, Pad>,
    tick: Tick,
    mut clock: ResMut<'_, Clock>,
    mut scores: ResMut<'_, PerPlayer<Score>>,
    travel: Res<'_, Travel>,
    mut scenes: Scenes<'_>,
) {
    if travel.shopping {
        scenes.go_to(Shop { number: 91 });
    }
    scores[Player::FIRST].points += 1;
    clock.ordinary += 1;
    clock.left = clock.timer.left(tick);
    let sample = input.of(Player::FIRST);
    clock.held = sample.hold.held;
    clock.pressed = sample.fire.pressed;
    clock.fire = sample.fire;
    clock.axis = *sample.move_x;
    clock.aim = sample.aim.angle();
    clock.look = sample.look;
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "typed SDK rule parameters are passed by value"
)]
fn marked(feel: Res<'_, Feel>, tick: Tick, mut clock: ResMut<'_, Clock>) {
    clock.marked += 1;
    clock.seen_edited = clock.edited;
    clock.speed = feel.speed;
    clock.left = clock.timer.left(tick);
}

fn exit_room(mut travel: ResMut<'_, Travel>) {
    travel.exits += 1;
}

fn enter_shop(mut travel: ResMut<'_, Travel>) {
    travel.shopping = false;
    travel.entries += 1;
}

fn describe(picture: Arc<Mutex<f32>>) -> Game {
    Game::new("Dev link fixture")
        .max_entities(16)
        .tick_rate(10)
        .prefab(
            ENEMY,
            (
                Health { points: 10 },
                Cooldown {
                    left: 80,
                    limit: 150,
                },
                Sprite::named("actor/idle"),
            ),
        )
        .prefab(CRATE, ())
        .local_settings::<Sun>()
        .local_settings::<display::Options>()
        .settings::<difficulty::Options>()
        .settings::<Feel>()
        .resource(Pack {
            bonus: None,
            loot: None,
            slots: List::from([5, 9]),
            mode: Mode::Walk,
            waves: [1, 2],
            wait: None,
            pauses: List::default(),
            pair: (3, seconds(1)),
            current: ENEMY,
            other: CRATE,
            next: None,
            queued: List::default(),
        })
        .resource(PerPlayer::<Score>::default())
        .resource(Travel::default())
        .resource(AnimationSet::default())
        .resource(Names {
            mark: Mark::new("start"),
            part: Part::new("left"),
            item: test_id("old"),
            other_mark: Mark::new("finish"),
            other_part: Part::new("right"),
            other_item: test_id("new"),
        })
        .resource(Clock {
            edited: 0,
            seen_edited: 0,
            ordinary: 0,
            marked: 0,
            speed: Num::ZERO,
            timer: Timer::after(Tick::test(0), seconds(10)),
            left: seconds(10),
            held: false,
            pressed: false,
            fire: Button::default(),
            axis: Num::ZERO,
            aim: Angle::ZERO,
            look: Aim::default(),
        })
        .scene(move |scene: &mut Scene<Room>| {
            scene.on_enter(|mut entities: Entities<'_>| {
                for points in 10_i32..14 {
                    let sprite = if points == 11 {
                        Sprite::new(FRAME).looping(CLIP)
                    } else {
                        Sprite::named("actor/idle")
                    };
                    entities.spawn(ENEMY.at(points - 10, 0).with((
                        Health {
                            points: u32::try_from(points).expect("positive score"),
                        },
                        sprite,
                    )));
                }
            });
            scene.phases(Stage::Active);
            scene.rules((cool.during(Stage::Active), ordinary));
            scene.phase(Stage::Active).rules(marked.even_when_paused());
            scene.on_exit(exit_room);
            scene.each_frame(move |sun: Screen<'_, Sun>| {
                *picture.lock().expect("picture probe") = sun.angle;
            });
        })
        .scene(|scene: &mut Scene<Shop>| {
            scene.input_context(InputContext::new("shop"));
            scene.phases(Market::Open);
            scene.phase(Market::Open).on_enter(enter_shop);
            scene.rules(ordinary);
        })
}

fn prefab_name(prefab: Prefab) -> &'static str {
    if prefab == ENEMY {
        "enemy"
    } else {
        assert_eq!(prefab, CRATE);
        "crate"
    }
}

fn snapshot(game: &thrum::TestGame) -> Result<Value> {
    let entities: Vec<_> = game
        .find::<With<Health>>()
        .into_iter()
        .map(|entity| {
            Ok(json!({
                "points": game.get::<Health>(entity)?.points,
                "left": game.get::<Cooldown>(entity)?.left,
                "limit": game.get::<Cooldown>(entity)?.limit,
                "x": game.get::<Transform2d>(entity).ok().map(|pose| pose.position.x.to_float()),
            }))
        })
        .collect::<Result<_>>()?;
    let clock = game.resource::<Clock>()?;
    let feel = game.resource::<Feel>()?;
    let pack = game.resource::<Pack>()?;
    let look = clock.look.direction();
    let look = [look.x, look.y, look.z].map(|part| (part * 100).round().to_i32());
    let score = game
        .resource::<PerPlayer<Score>>()?
        .get(Player::FIRST)
        .map(|score| score.points);
    let stride = match pack.mode {
        Mode::Walk => None,
        Mode::Run { stride } => Some(stride.to_float()),
    };
    Ok(json!({
        "digest": format!("{:016x}", game.digest()),
        "entities": entities, "edited": clock.edited, "seen_edited": clock.seen_edited,
        "ordinary": clock.ordinary, "marked": clock.marked,
        "left": clock.left.num().to_float(), "seen_speed": clock.speed.to_float(),
        "speed": feel.speed.to_float(), "axis": clock.axis.to_float(),
        "facing": [clock.aim.cos().round().to_i32(), clock.aim.sin().round().to_i32()],
        "look": look,
        "held": clock.held, "pressed": clock.pressed, "fire_held": clock.fire.held,
        "fire_released": clock.fire.released,
        "fire_presses": clock.fire.presses, "bonus": pack.bonus,
        "loot": pack.loot.map(|loot| loot.count), "slots": pack.slots.iter().collect::<Vec<_>>(),
        "assist": game.resource::<difficulty::Options>()?.assist,
        "score": score, "stride": stride, "waves": pack.waves,
        "wait": pack.wait.map(|duration| duration.num().to_float()),
        "pauses": pack.pauses.iter().map(|duration| duration.num().to_float()).collect::<Vec<_>>(),
        "pair": [json!(pack.pair.0), json!(pack.pair.1.num().to_float())],
        "current": prefab_name(pack.current), "next": pack.next.map(prefab_name),
        "queued": pack.queued.iter().copied().map(prefab_name).collect::<Vec<_>>(),
    }))
}

fn fixture_command(
    code: &str,
    game: &mut thrum::TestGame,
    twin: &mut thrum::TestGame,
    picture: &Arc<Mutex<f32>>,
) -> Result<Value> {
    match code {
        "tick" => {
            game.step()?;
            twin.step()?;
        }
        "rewind" => game.rewind(1)?,
        "replay" => assert!(game.replay_next()?),
        "snapshot" => {}
        "picture" => {
            game.screen().picture(true)?;
            let panel = game.screen().settings_panel()?;
            let Some(thrum::__derive::SettingValue::Number(angle)) = panel.value("sun.angle")
            else {
                panic!("expected numeric control");
            };
            return Ok(json!({"angle": *picture.lock().expect("picture probe"), "panel": angle}));
        }
        "key" => {
            game.screen().key(Key::Space, true);
            game.screen().key(Key::F, true);
            game.screen().key(Key::D, true);
            game.step()?;
        }
        "pointer_right" => {
            game.screen().pointer_captured(true);
            game.screen().move_pointer(600.0, 0.0);
        }
        "pointer_left" => game.screen().move_pointer(-600.0, 0.0),
        "axis_down" => game.screen().key(Key::D, true),
        "axis_up" => game.screen().key(Key::D, false),
        "shop" => game.go_to(Shop { number: 91 })?,
        "room" => game.go_to(Room::default())?,
        "scene" => {
            return Ok(json!({
                "room": game.resource::<Room>().ok().map(|value| value.number),
                "shop": game.resource::<Shop>().ok().map(|value| value.number),
                "digest": format!("{:016x}", game.digest()),
            }));
        }
        "names" => {
            let names = game.resource::<Names>()?;
            return Ok(json!({
                "mark": names.mark == names.other_mark,
                "part": names.part == names.other_part,
                "item": game.content(names.item)?.value,
                "digest": format!("{:016x}", game.digest()),
            }));
        }
        "depart" => {
            let player = game.join()?;
            game.step()?;
            game.run(move |mut scores: ResMut<'_, PerPlayer<Score>>| scores[player].points = 31)?;
            game.leave(player);
            game.step()?;
            let score = game
                .resource::<PerPlayer<Score>>()?
                .departed(player)
                .map(|score| score.points);
            return Ok(json!({"seat": player.index(), "score": score}));
        }
        "animations" => {
            let first = game.find::<With<Sprite>>()[0];
            let sprite = game.get::<Sprite>(first)?;
            let clips = &game.resource::<AnimationSet>()?.clips;
            return Ok(json!({
                "frame": sprite.same_encoding(&Sprite::new(FRAME))
                    || sprite.same_encoding(&Sprite::new(FRAME).looping(CLIP)),
                "animated": sprite.same_encoding(&Sprite::new(FRAME).looping(CLIP)),
                "clips": clips.iter().map(|clip| *clip == CLIP).collect::<Vec<_>>(),
                "digest": format!("{:016x}", game.digest()),
            }));
        }
        "second_fire_down" => game.screen().key(Key::J, true),
        "second_fire_up" => game.screen().key(Key::J, false),
        "tap_second_fire" => {
            game.screen().key(Key::J, true);
            game.screen().key(Key::J, false);
        }
        "fire_down" => game.screen().key(Key::F, true),
        "fire_up" => game.screen().key(Key::F, false),
        "tap" | "double_tap" => {
            for _ in 0..if code == "tap" { 1 } else { 2 } {
                game.screen().key(Key::F, true);
                game.screen().key(Key::F, false);
            }
            game.step()?;
        }
        "twin_pause" => {
            twin.pause();
            twin.step()?;
        }
        "allocations" => {
            ALLOCATIONS.with(|count| count.set(Some(0)));
            let result = game.step();
            let allocations = ALLOCATIONS
                .with(|count| count.replace(None))
                .expect("counting");
            result?;
            return Ok(json!({"allocations": allocations}));
        }
        _ => return Err(Error::invalid(code, "unknown fixture command")),
    }
    Ok(json!({"game": snapshot(game)?, "twin": snapshot(twin)?}))
}

pub(super) fn run(
    connect: impl FnOnce(&mut thrum::TestGame) -> Result<bool>,
    mut service: impl FnMut(&mut thrum::TestGame),
) -> Result {
    let picture = Arc::default();
    let setup_game = |picture| {
        describe(picture)
            .test_setup()
            .with_content("old", Item { value: 5 })
            .with_content("new", Item { value: 7 })
    };
    let mut setup = setup_game(Arc::clone(&picture));
    if let Some(path) = std::env::args_os().nth(1) {
        setup = setup.settings_file(path);
    }
    let mut game = setup.start()?;
    let mut twin = setup_game(Arc::default()).start()?;
    let attached = connect(&mut game)?;
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin()
            .lock()
            .lines()
            .map_while(std::result::Result::ok)
        {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    writeln!(stdout, "{}", json!({"attached": attached})).expect("fixture handshake");
    stdout.flush().expect("send fixture handshake");
    loop {
        service(&mut game);
        match receiver.try_recv() {
            Ok(code) => {
                let answer = fixture_command(&code, &mut game, &mut twin, &picture)?;
                writeln!(stdout, "{answer}").expect("fixture answer");
                stdout.flush().expect("send fixture answer");
            }
            Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
            Err(mpsc::TryRecvError::Empty) => {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
    }
}
