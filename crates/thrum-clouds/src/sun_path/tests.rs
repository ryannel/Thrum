use super::Uniform;
use crate::weather_volume::key_shader;

#[test]
fn batched_rows_respect_age_across_uneven_submissions_and_a_shorter_bound() {
    let stamp = |tick| crate::RowStamp {
        tick,
        time: f64::from(u32::try_from(tick).expect("short test")) / 60.0,
        parameters: thrum_cloud_model::Parameters {
            coverage: 0.5,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
        },
        procedural_share: 1.0,
    };
    let mut rows = [stamp(0); 96];
    let mut batches = 0;
    for tick in (1..96).filter(|tick| tick % 7 != 0 && tick % 11 != 0) {
        let next = stamp(tick);
        let age = if tick < 40 { 16.0 / 60.0 } else { 6.0 / 60.0 };
        let (_, count) = super::batch_sun_rows(&mut rows, next, age);
        batches += u32::from(count > 0);
        assert!(rows.iter().all(|row| next.time - row.time < age));
    }
    assert!((1..65).contains(&batches));
}

#[test]
fn sun_shader_and_uniform_layout_validate() {
    let plain = format!("{}\n{}", super::SHADER, include_str!("without_placed.wgsl"));
    let shaped = super::shaped_shader();
    validate_uniform_layout(super::COMPOSE_SHADER);
    for use_textures in [false, true] {
        let prefix = format!(
            "{}\n{}\n",
            crate::weather_volume::read_bindings(0, 11, 12, 14, use_textures),
            crate::weather_volume::read_impl(use_textures),
        );
        for local_volumes in [false, true] {
            for has_coarse in [false, true] {
                if has_coarse && !local_volumes {
                    continue;
                }
                for source in [
                    plain.as_str(),
                    shaped.as_str(),
                    super::GROUND_REFERENCE_SHADER,
                ] {
                    validate_uniform_layout(&key_shader(
                        format!("{prefix}{source}"),
                        local_volumes,
                        has_coarse,
                    ));
                }
            }
        }
    }
}

fn validate_uniform_layout(source: &str) {
    use wgpu::naga;
    let module = naga::front::wgsl::parse_str(source).expect("Sun path WGSL");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .expect("valid Sun compute entries");
    thrum_test_support::records::named(
        "Sun path shader",
        source,
        &[thrum_test_support::record!(
            Uniform as "Params",
            weather,
            origin,
            direction,
            physical,
            erosion,
            bank_noise,
            rows,
            volume,
            puff_noise
        )],
    );
}
