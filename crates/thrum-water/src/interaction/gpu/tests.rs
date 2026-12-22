use super::{Cell, CellCarriage, Interaction, Patch, SampleSettings, Step, step_source};
use thrum_test_support::{record, records};

#[test]
fn interaction_records_match_the_shader_layout() {
    let step = step_source(false);
    let ladder = step_source(true);
    let sample = Interaction::sample_source(0, 0, 1, true);
    let validate = |source: &str| {
        let shader = wgpu::naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
        wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::empty(),
        )
        .validate(&shader)
        .expect("portable interaction shader");
    };
    // Each shader also validates as a portable module, beyond the record check.
    validate(&step);
    validate(&ladder);
    records::named("current ladder", &ladder, &[record!(CellCarriage, weights)]);
    validate(&sample);
    for enabled in [false, true] {
        validate(
            &(Interaction::sample_source(0, 0, 1, enabled) + Interaction::lens_source(enabled)),
        );
    }
    records::named(
        "interaction step",
        &step,
        &[
            record!(
                Step,
                shift,
                current,
                old_base,
                new_base,
                cell_base,
                region,
                source_first,
                source_count,
                depth_index,
                level,
                metres,
                depth,
                seconds,
                ticks,
                forcing,
            ),
            record!(Cell, region, low, high, blend, shore_loss),
            record!(Patch, place, axis, footprint, impulse, spread, age, couple),
        ],
    );
    records::named(
        "interaction sample",
        &sample,
        &[record!(
            SampleSettings as "WakeSettings",
            origins,
            clocks,
            bases,
            fine_origins,
            fine_clock,
            fine_bases
        )],
    );
}
