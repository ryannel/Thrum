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
    const ENEMY: Prefab = "enemy";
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
    fire_held: bool,
    fire_presses: u8,
    axis: Num,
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

#[derive(Phase)]
enum Stage {
    Active,
}

#[derive(Actions)]
struct Pad {
    #[bind(Key::Space)]
    hold: Button,
    #[bind(Key::F)]
    fire: Button,
    #[bind(Keys::A_D)]
    move_x: Axis,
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
) {
    scores[Player::FIRST].points += 1;
    clock.ordinary += 1;
    clock.left = clock.timer.left(tick);
    let sample = input.of(Player::FIRST);
    clock.held = sample.hold.held;
    clock.pressed = sample.fire.pressed;
    clock.fire_held = sample.fire.held;
    clock.fire_presses = sample.fire.presses;
    clock.axis = *sample.move_x;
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
            ),
        )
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
        })
        .resource(PerPlayer::<Score>::default())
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
            fire_held: false,
            fire_presses: 0,
            axis: Num::ZERO,
        })
        .scene(move |scene: &mut Scene| {
            scene.on_enter(|mut entities: Entities<'_>| {
                for points in 10_i32..14 {
                    entities.spawn(ENEMY.at(points - 10, 0).with((Health {
                        points: u32::try_from(points).expect("positive score"),
                    },)));
                }
            });
            scene.phases(Stage::Active);
            scene.rules((cool.during(Stage::Active), ordinary));
            scene.phase(Stage::Active).rules(marked.even_when_paused());
            scene.each_frame(move |sun: Screen<'_, Sun>| {
                *picture.lock().expect("picture probe") = sun.angle;
            });
        })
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
        "held": clock.held, "pressed": clock.pressed, "fire_held": clock.fire_held,
        "fire_presses": clock.fire_presses, "bonus": pack.bonus,
        "loot": pack.loot.map(|loot| loot.count), "slots": pack.slots.iter().collect::<Vec<_>>(),
        "assist": game.resource::<difficulty::Options>()?.assist,
        "score": score, "stride": stride, "waves": pack.waves,
        "wait": pack.wait.map(|duration| duration.num().to_float()),
        "pauses": pack.pauses.iter().map(|duration| duration.num().to_float()).collect::<Vec<_>>(),
        "pair": [json!(pack.pair.0), json!(pack.pair.1.num().to_float())],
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
    let mut setup = describe(Arc::clone(&picture)).test_setup();
    if let Some(path) = std::env::args_os().nth(1) {
        setup = setup.settings_file(path);
    }
    let mut game = setup.start()?;
    let mut twin = describe(Arc::default()).test()?;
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
