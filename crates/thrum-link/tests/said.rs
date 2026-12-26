use std::time::Duration;

use thrum_link::said::{Quiet, Said};

#[test]
fn a_place_that_speaks_every_tick_is_shown_once_a_second() {
    let mut quiet = Quiet::default();
    let mut shown = Vec::new();
    for tick in 0..120 {
        let said = Said {
            at: Some("src/rules.rs:4:9".into()),
            tick: Some(tick),
            rule: Some("marsh::rules::walk".into()),
            entity: Some("c".into()),
            text: format!("at {tick}"),
            more: 0,
        };
        shown.extend(quiet.hear(&said, Duration::from_millis(tick * 1000 / 60)));
    }
    assert_eq!(
        shown,
        [
            "src/rules.rs:4:9: tick 0, walk, entity c: at 0",
            "src/rules.rs:4:9: tick 60, walk, entity c: at 60 (the newest of 60)",
        ]
    );
    let late = quiet.due(Duration::from_secs(3));
    assert_eq!(
        late,
        ["src/rules.rs:4:9: tick 119, walk, entity c: at 119 (the newest of 59)"]
    );
}
