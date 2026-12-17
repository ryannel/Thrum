use super::Passage;
use thrum_cloud_model::{Condensate, FrontFrame};

fn at(name: &str) -> FrontFrame {
    let (source, state) = name.parse::<Passage>().unwrap().weather().unwrap();
    source.frame(&state)
}

#[test]
fn the_passage_is_unambiguous_and_the_walk_runs_in_real_time() {
    for s in [
        "",
        "storm",
        "tower.at3001",
        "squall.walk.rate60",
        "tower.rate0",
        "squall.at300.at301",
        "tower.seed7.seed3",
        "tower.rate61",
        "tower.walk.walk",
    ] {
        assert!(s.parse::<Passage>().is_err(), "{s}");
    }
    let take = "tower.solar.seed1.walk.at901".parse::<Passage>().unwrap();
    assert_eq!(take.forcing().parameters.time_scale, 1.0);
    assert_eq!(take.forcing().seed, 1);
    assert_eq!(take.start(), 901);
    assert_eq!(at("squall.at1400"), at("squall.walk.solar.at1400"));
    assert_ne!(at("squall.at1400"), at("squall.seed39.at1400"));
}

#[test]
fn the_cap_alone_arrests_development_and_the_upper_ice_outlives_the_shower() {
    let take = |name: &str| name.parse::<Passage>().unwrap().forcing();
    let mut storm = take("tower");
    let low = take("tower.control");
    assert!(storm.air.cap > low.air.cap);
    storm.air.cap = low.air.cap;
    assert_eq!(storm, low);
    let phases = |name| {
        let frame = at(name);
        [Condensate::Cloud, Condensate::Rain, Condensate::Ice].map(|phase| {
            frame
                .parcels()
                .iter()
                .any(|p| p.phase == phase && p.concentration > 0.03)
        })
    };
    assert_eq!(phases("tower"), [false; 3]);
    assert_eq!(phases("tower.at450"), [true, false, false]);
    assert_eq!(phases("tower.at1200"), [true; 3]);
    assert_eq!(phases("tower.control.at1200"), [true, false, false]);
    assert_eq!(phases("tower.at2400"), [false, false, true]);
    assert_eq!(phases("tower.at3000"), [false; 3]);
}

#[test]
fn the_same_shower_reaches_only_one_station() {
    let take = "squall.control".parse::<Passage>().unwrap();
    let [x, z] = take.forcing().station;
    let (source, mut state) = take.weather().unwrap();
    let (line, _) = "squall".parse::<Passage>().unwrap().weather().unwrap();
    let mut dry = source.frame(&state);
    let mut wet = line.frame(&state);
    let mut peak = 0.0_f64;
    let rain = |f: &FrontFrame, x, z| f.concentrations([x, 3.0, z]).unwrap()[2];
    for tick in 1..=90 {
        state.step(tick, 1.0 / 3.0).unwrap();
        line.sample_into(&state, &mut wet);
        source.sample_into(&state, &mut dry);
        assert_eq!(wet.parcels(), dry.parcels());
        assert_eq!(rain(&dry, 0., 0.), 0.);
        assert_eq!(rain(&wet, x, z), 0.);
        let at_coast = rain(&wet, 0., 0.);
        assert!((rain(&dry, -x, -z) - at_coast).abs() < 1e-10);
        peak = peak.max(at_coast);
    }
    assert!(peak > 0.5);
    assert_eq!(rain(&wet, 0., 0.), 0.);
}
