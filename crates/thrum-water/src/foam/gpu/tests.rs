use super::{Foam, Settings};
use thrum_test_support::{record, records};

// A hull is a nested record, so the reflection compares its size and holds no scalar kind for it.
impl records::Kind for super::HullRecord {
    const KIND: Option<records::RecordScalar> = None;
}

#[test]
fn foam_settings_match_the_shader_layout() {
    // The submitted-frame browser probe reads these without Rust reflection.
    // Keep the footer locatable as the two arrays of sources grow.
    assert_eq!(std::mem::offset_of!(Settings, banks), 64);
    assert_eq!(std::mem::offset_of!(Settings, time_wind), 80);
    assert_eq!(
        std::mem::offset_of!(Settings, window),
        size_of::<Settings>() - 32
    );
    let source = include_str!("../../field.wgsl").to_owned()
        + crate::flow::UNIFORM_CARRIAGE
        + &Foam::source(true, true);
    records::named(
        "foam sampling shader",
        &source,
        &[record!(
            Settings as "FoamSettings",
            origins,
            banks,
            time_wind,
            camera,
            jacobian_variance,
            long_bounds,
            hulls,
            components,
            strikes,
            release,
            window,
            hold,
        )],
    );
}

#[test]
fn held_contacts_survive_discard_and_keep_distinct_spray_slots() {
    use super::{IMPACT_LIMIT, impacts::Impacts};
    use bytemuck::Zeroable;
    let hit = |tick, id| thrum_water_model::Impulse {
        id,
        tick,
        place: [6.0, 2.0],
        vertical: 12.0,
        radius: 0.3,
    };
    let mut settings = Settings::zeroed();
    let mut a = Impacts::default();
    let mut b = Impacts::default();
    b.stage(&a, false, &[hit(5, 2), hit(5, 3)]);
    // Do not submit a first attempt that also included a tick-six impact.
    a.stage(&b, false, &[hit(6, 4)]);
    assert_eq!(a.release(&mut settings, 6, 1.5, 0.25), 3);
    let first = settings.release;
    a.stage(&b, false, &[hit(6, 4)]);
    assert_eq!(a.release(&mut settings, 6, 1.5, 0.25), 3);
    assert_eq!(settings.release, first);
    assert_eq!(
        settings.release[..3],
        [[1.25, 2., 0., 0.], [1.25, 3., 1., 0.], [1.5, 4., 2., 0.]]
    );
    b.stage(&a, false, &[hit(7, 5)]);
    assert_eq!(b.release(&mut settings, 7, 1.75, 0.25), 1);
    assert_eq!(settings.release[0], [1.75, 5., 3., 0.]);
    a.stage(&b, false, &[hit(8, 6); IMPACT_LIMIT - 1]);
    b.stage(&a, false, &[hit(9, 7), hit(9, 8)]);
    assert_eq!(b.release(&mut settings, 9, 2.25, 0.25), IMPACT_LIMIT);
    assert_eq!(b.dropped, 1);
    assert_eq!(settings.release[IMPACT_LIMIT - 1], [2.25, 7., 3., 0.]);
    a.stage(&b, false, &[hit(10, 9)]);
    b.stage(&a, true, &[]);
    assert_eq!(b.release(&mut settings, 1, 0.25, 0.25), 0);
    assert_eq!(settings.hold[3], 0.0);
}
