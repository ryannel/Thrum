use thrum_link::pulse::{Busy, GAME, Kind, Pulse};

#[test]
fn another_program_reads_what_one_is_at() {
    let file = std::env::temp_dir().join(format!("thrum-pulse-{}", std::process::id()));
    let pulse = Pulse::in_file(&file).unwrap();
    let read = || Busy::read(&std::fs::read(&file).unwrap());
    assert_eq!(read(), None);
    pulse.begin("marsh::rules::fall_in", 30, Kind::Rule);
    let first = read().unwrap();
    assert_eq!(
        (&*first.name, first.tick, first.kind),
        ("marsh::rules::fall_in", 30, Kind::Rule)
    );
    assert_eq!(
        read().unwrap().turn,
        first.turn,
        "it is still at the same call"
    );
    let mut last = Vec::new();
    pulse.last_words(&mut |words| last.extend(words));
    let last = String::from_utf8(last).unwrap();
    assert!(
        last.starts_with("T0307: rule marsh::rules::fall_in at tick 30: ended"),
        "{last}"
    );
    pulse.end();
    assert_eq!(read(), None);
    let long = format!("{}::draw", "a".repeat(400));
    pulse.begin(&long, 31, Kind::Frame);
    let second = read().unwrap();
    assert!(
        second.turn > first.turn && second.kind == Kind::Frame && second.name.ends_with("a::draw")
    );
    pulse.begin(GAME, 0, Kind::Game);
    let makes = read().unwrap();
    assert_eq!(makes.to_string(), "the game's own `game()`");
    for busy in [first, second, makes] {
        let told = Busy::told(&busy.fault()).unwrap();
        assert_eq!(Busy { turn: 0, ..busy }, told);
    }
    std::fs::remove_file(file).unwrap();
}
