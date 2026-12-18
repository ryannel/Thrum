use super::{Passage, State, Station};

fn setup(story: &str) -> (Passage, Station, State) {
    let take = story.parse::<Passage>().unwrap();
    let weather = State::new(take.forcing().parameters, 2., 0)
        .unwrap()
        .with_steady_history(f64::from(take.start))
        .unwrap();
    (take, Station::new(take).unwrap().unwrap(), weather)
}

#[test]
fn the_sun_and_thermal_window_match_after_a_late_join() {
    let (take, mut station, mut state) = setup("hollow.broken.at47411");
    let ground = take.mist_ground().unwrap();
    for tick in 1..=201 {
        station.step(&mut state, &ground, tick, 1. / 60.).unwrap();
    }
    let (_, join, _) = setup("hollow.broken.at47612");
    let a = station.radiation().unwrap();
    let b = join.radiation().unwrap();
    assert!((a.sky_loss - b.sky_loss).abs() < 1e-8);
    assert!((a.absorbed_sun - b.absorbed_sun).abs() < 1e-8);
    let (_, control, _) = setup("hollow.broken.at47612.control");
    let full = control.radiation().unwrap();
    assert_eq!(b.sky_loss, full.sky_loss);
    assert!(full.absorbed_sun - b.absorbed_sun > 30.);
}

#[test]
fn overhead_parcels_disperse_in_live_weather_and_the_sky_opens() {
    let (take, mut station, mut state) = setup("hollow.broken.at47412");
    let before = station.radiation().unwrap();
    let ground = take.mist_ground().unwrap();
    state
        .set_target(thrum_cloud_model::Parameters {
            coverage: 0.,
            ..state.parameters()
        })
        .unwrap();
    for tick in 1..=200 {
        station.step(&mut state, &ground, tick, 1. / 60.).unwrap();
    }
    let (_, control, _) = setup("hollow.broken.at47612.control");
    let after = station.radiation().unwrap();
    assert!(station.frame.mixed_layer().is_none());
    assert!(before.sky_loss < before.clear_loss - 0.1);
    assert!((after.sky_loss - after.clear_loss).abs() < 1e-9);
    assert_eq!(
        after.absorbed_sun,
        control.radiation().unwrap().absorbed_sun
    );
}
