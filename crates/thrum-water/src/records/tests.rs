use super::Parameters;
use thrum_test_support::{record, records};

impl records::Kind for crate::crest::Crests {
    const KIND: Option<records::RecordScalar> = None;
}

#[test]
fn holding_a_presentation_preserves_its_shutter_until_time_advances() {
    use super::{Presentation, ripples};
    use thrum_render::contribution::EffectTime;
    let sample = |tick, capture, previous| {
        let endpoint = EffectTime {
            epoch: 1,
            timeline: 0,
            tick,
            tick_duration: std::time::Duration::from_nanos(7_812_500),
            alpha: 1.,
            display_phase: 1.,
            capture,
        };
        Presentation::sample(thrum_sea::display_seconds(endpoint), endpoint, 0., previous)
    };
    let waves = |p: Presentation| ripples::frame(9., p.seconds, p.exposure);
    let cut = sample(256, false, None);
    let last = sample(260, false, Some(cut));
    assert_eq!(last.exposure.to_bits(), (1_f64 / 32.).to_bits());
    let capture = sample(261, true, Some(last));
    assert_ne!(waves(capture), waves(last));
    let held = sample(260, false, Some(last));
    assert_eq!(waves(held), waves(last));
    assert_eq!(held.exposure.to_bits(), last.exposure.to_bits());
    assert_eq!(waves(sample(260, true, Some(held))), waves(last));
    assert_eq!(waves(sample(261, false, Some(held))), waves(capture));
    assert_ne!(waves(sample(260, false, None)), waves(last));
    assert_eq!(waves(sample(256, false, Some(held))), waves(cut));
}

/// One struct declaration from a shader that does not parse alone.
fn declaration(shader: &str, name: &str) -> String {
    let body = shader
        .split_once(&format!("struct {name} "))
        .expect("record")
        .1
        .split_once('}')
        .expect("struct closes")
        .0;
    format!("struct {name} {body}}}")
}

#[test]
fn lent_wave_records_match_the_seas_host_layouts() {
    let layouts = thrum_sea::records::layouts();
    let field: Vec<_> = layouts.into_iter().filter(|l| l.name == "Field").collect();
    assert_eq!(field.len(), 1, "sea host record Field");
    records::named(
        "water surface Field",
        &declaration(include_str!("../surface/field_math.wgsl"), "Field"),
        &field,
    );
}
#[test]
fn gpu_parameter_size_and_member_offsets_match_the_actual_shader() {
    records::named(
        "water field parameters",
        include_str!("../field.wgsl"),
        &[
            crate::crest::tests::record_layout(),
            record!(
                Parameters,
                level_dt_reset,
                gains,
                lengths,
                cache,
                long_covariance,
                scatter,
                heights,
                carriage,
                overlay,
                crest_now,
                crest_before,
                recovery,
                cavity,
                ripples,
                inlet
            ),
        ],
    );
}
