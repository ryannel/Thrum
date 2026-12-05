use super::*;
use thrum_sea_model::{Cascade, Component};

fn source(tick: u64, timeline: u64) -> SourceTick {
    SourceTick {
        epoch: 3,
        tick,
        timeline,
    }
}

fn target(amplitude: f64) -> PreparedForcing {
    let mut spectrum = Spectrum::still();
    spectrum.long.push(Component {
        wave_vector: [0.2, 0.0],
        amplitude,
        phase: 1.2,
    });
    spectrum.cascades[0] = Cascade::new(160.0, &[(12, 8, amplitude.powi(2), 0.2)]).unwrap();
    PreparedForcing::new(spectrum).unwrap()
}

#[test]
fn publication_retargets_reached_powers_by_time_and_keeps_phase() {
    let mut field = ForcingField::new(
        source(0, 0),
        0,
        target(0.5),
        Duration::from_millis(20),
        4,
        1.0,
    )
    .unwrap();
    let first = field.commit(source(1, 0), 10, target(2.0), 1.0).unwrap();
    assert_eq!(field.at(3, 0, 0.019).unwrap().revision(), 0);
    assert_eq!(field.at(3, 0, 0.02).unwrap().revision(), 10);

    let reached = first.transition().at(0.08).unwrap();
    let second = field.commit(source(4, 0), 15, target(4.0), 0.8).unwrap();
    assert_eq!(second.transition().start().long, reached.long);
    let short = second.transition().start().cascades[0].components();
    assert_eq!(short, reached.cascades[0].components());
    assert_eq!(field.at(3, 0, 0.079).unwrap().revision(), 10);
    assert_eq!(field.at(3, 0, 0.08).unwrap().revision(), 15);
    let time = 0.1;
    let full = second.transition().at(time).unwrap();
    assert_eq!(full.long, second.transition().long_at(time).unwrap());
    for (exact, cached) in full
        .band_variances()
        .into_iter()
        .zip(second.band_variances_at(time).unwrap())
    {
        assert!((exact - cached).abs() < 1.0e-12);
    }

    field.restore(source(3, 1)).unwrap();
    let restored = field.at(3, 1, 0.06).unwrap();
    assert_eq!(restored.revision(), 10);
    assert_eq!(
        restored.transition().long_at(0.06).unwrap(),
        first.transition().long_at(0.06).unwrap()
    );
    assert!(field.at(3, 0, 0.06).is_none());
    assert!(matches!(
        field.commit(source(5, 0), 16, target(1.0), 1.0),
        Err(ForcingError::PublicationOrder)
    ));
}

#[test]
fn history_keeps_the_response_covering_the_earliest_read() {
    let mut field = ForcingField::new(
        source(0, 0),
        0,
        target(0.5),
        Duration::from_millis(20),
        3,
        1.0,
    )
    .unwrap();
    field.commit(source(1, 0), 1, target(1.0), 1.0).unwrap();
    field.commit(source(2, 0), 2, target(2.0), 1.0).unwrap();
    field.commit(source(6, 0), 3, target(3.0), 1.0).unwrap();
    assert!(field.at(3, 0, 0.02).is_none());
    assert_eq!(field.at(3, 0, 0.06).unwrap().revision(), 2);
    assert_eq!(field.at(3, 0, 0.12).unwrap().revision(), 3);
}

#[test]
fn wind_uses_the_short_arc_without_losing_speed_and_retargets_from_the_reached_vector() {
    let wind = |speed: f64, degrees: f64| {
        let (z, x) = degrees.to_radians().sin_cos();
        [speed * x, speed * z]
    };
    let assert_wind = |actual: [f64; 2], expected: [f64; 2]| {
        assert!((actual[0] - expected[0]).hypot(actual[1] - expected[1]) < 1e-12);
    };
    for (from, to, halfway) in [(0.0, 90.0, 45.0), (355.0, 5.0, 0.0), (5.0, 355.0, 0.0)] {
        let prepared = |heading| target(1.0).with_wind(wind(19.0, heading)).unwrap();
        let mut field = ForcingField::new(
            source(0, 0),
            0,
            prepared(from),
            Duration::from_secs(1),
            8,
            1.0 / 2.0_f64.ln(),
        )
        .unwrap();
        let first = field
            .commit(source(1, 0), 1, prepared(to), 1.0 / 2.0_f64.ln())
            .unwrap();
        assert_wind(first.wind_at(2.0).unwrap(), wind(19.0, halfway));
        let second = field
            .commit(source(2, 0), 2, target(1.0), 1.0 / 2.0_f64.ln())
            .unwrap();
        assert_wind(second.wind_at(2.0).unwrap(), wind(19.0, halfway));
        assert_wind(second.wind_at(3.0).unwrap(), wind(9.5, halfway));
    }
    assert_wind(
        respond_wind([0.0; 2], wind(19.0, 90.0), 0.5),
        wind(9.5, 90.0),
    );
    assert_wind(
        respond_wind(wind(9.0, 0.0), wind(19.0, 90.0), 0.5),
        wind(14.0, 45.0),
    );
    assert_wind(
        respond_wind([19.0, 0.0], [-19.0, 0.0], 0.5),
        wind(19.0, -90.0),
    );
}
