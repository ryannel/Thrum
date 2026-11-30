use std::path::PathBuf;

use thrum::prelude::*;

#[derive(Content)]
struct Cue {
    notes: [u16; 3],
    range: (Vec2, Num),
    side: Side,
    marker: Mark,
    layer: Layer,
    part: Part,
    label: Text<8>,
    when: TickNumber,
    facing: Rot3,
    clock: PhaseClock,
    timer: Timer,
    cooldown: Cooldown,
}

#[test]
fn authored_world_values_reach_a_rule() -> Result {
    let make_game = || Game::new("Cues").tick_rate(60).scene(|_: &mut Scene| {});
    let when = make_game()
        .test()?
        .run(|tick: Tick| tick.after(seconds(2)))?;
    let clock = PhaseClock::at(seconds(2.5)).ending_in(seconds(4.25));
    let fixture = Cue {
        notes: [3, 5, 8],
        range: (vec2(1, -2), num(0.625)),
        side: Side::Left,
        marker: Mark::new("gate"),
        layer: Layer::new("trigger"),
        part: Part::new("handle"),
        label: Text::from("Signal"),
        when,
        facing: Rot3::about_y(Angle::degrees(90)),
        clock,
        timer: Timer::IDLE,
        cooldown: Cooldown::READY,
    };
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/levels/cue");
    let mut game = make_game()
        .content::<Cue>(folder)
        .test_setup()
        .with_content("fixture", fixture)
        .start()?;
    game.run(move |cues: Content<'_, Cue>, tick: Tick| {
        for name in ["authored", "fixture"] {
            let cue = cues.get(test_id(name));
            assert_eq!(cue.notes, [3, 5, 8], "{name}");
            assert_eq!(cue.range, (vec2(1, -2), num(0.625)), "{name}");
            assert_eq!(cue.side, Side::Left, "{name}");
            assert_eq!(cue.marker, Mark::new("gate"), "{name}");
            assert_eq!(cue.layer, Layer::new("trigger"), "{name}");
            assert_eq!(cue.part, Part::new("handle"), "{name}");
            assert_eq!(cue.label.as_str(), "Signal", "{name}");
            assert_eq!(cue.when, when, "{name}");
            assert_eq!(cue.facing, Rot3::about_y(Angle::degrees(90)), "{name}");
            assert_eq!(cue.clock.time(), clock.time(), "{name}");
            assert_eq!(cue.clock.left(), clock.left(), "{name}");
            assert_eq!(cue.timer, Timer::IDLE, "{name}");
            assert!(
                !cue.timer.running(tick) && !cue.timer.finished(tick),
                "{name}"
            );
            assert_eq!(cue.cooldown, Cooldown::READY, "{name}");
            assert!(cue.cooldown.ready(tick), "{name}");
        }
        assert!(when > TickNumber::default());
    })
}
