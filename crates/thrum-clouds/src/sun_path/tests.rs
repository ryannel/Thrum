use super::Uniform;
use crate::weather_volume::key_shader;

#[test]
fn sun_shader_and_uniform_layout_validate() {
    let plain = format!("{}\n{}", super::SHADER, include_str!("without_placed.wgsl"));
    let shaped = super::shaped_shader();
    for local_volumes in [false, true] {
        for source in [
            plain.as_str(),
            shaped.as_str(),
            super::GROUND_REFERENCE_SHADER,
        ] {
            validate_uniform_layout(&key_shader(source.to_owned(), local_volumes));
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
