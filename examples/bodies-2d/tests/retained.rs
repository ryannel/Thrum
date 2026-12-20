//! The first 240 ticks of the retained timeline, stepped with rewinds, on the test host.
#[test]
fn the_bodies_match_the_retained_corrected_timeline() {
    let mut simulation = bodies_2d::Simulation::new(300, 1);
    let result = bodies_2d::run_trace(&mut simulation, 240, false);
    let mut compared = 0;
    for line in bodies_2d::RETAINED_BODIES_TRACE
        .lines()
        .filter(|line| line.starts_with("slice 300 "))
    {
        let fields: Vec<_> = line.split_whitespace().collect();
        let tick: usize = fields[2].parse().expect("tick");
        let expected = u64::from_str_radix(fields[3], 16).expect("digest");
        assert_eq!(result.timeline[tick - 1], expected, "tick {tick}");
        compared += 1;
    }
    assert_eq!(compared, 240);
    assert!(result.changed_rewinds > 0 && result.begins > 0 && result.presses > 0);
}

#[test]
fn the_piles_match_the_retained_corrected_timeline() {
    let mut simulation = bodies_2d::Simulation::piles(300, 1);
    let result = bodies_2d::run_trace(&mut simulation, 240, false);
    let mut compared = 0;
    for line in bodies_2d::RETAINED_PILES_TRACE
        .lines()
        .filter(|line| line.starts_with("slice 300 "))
    {
        let fields: Vec<_> = line.split_whitespace().collect();
        let tick: usize = fields[2].parse().expect("tick");
        let expected = u64::from_str_radix(fields[3], 16).expect("digest");
        assert_eq!(result.timeline[tick - 1], expected, "tick {tick}");
        compared += 1;
    }
    assert_eq!(compared, 240);
    assert!(
        result.changed_rewinds > 0 && result.polygon_contacts > 0 && result.capsule_contacts > 0
    );
}
