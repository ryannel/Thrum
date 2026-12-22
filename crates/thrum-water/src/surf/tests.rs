use super::{ShoreBody, SurfFeatures, SurfGpu, SurfRecord, cache::CacheSettings};
use crate::map_gpu;
use thrum_test_support::{record, records};

impl records::Kind for ShoreBody {
    const KIND: Option<records::RecordScalar> = None;
}

const COMPONENT: &str = include_str!("../column/records.wgsl");

#[test]
fn surf_records_match_the_cache_and_query() {
    let source = map_gpu::declarations_at(0)
        + COMPONENT
        + &SurfGpu::source(0, 7, SurfFeatures::default())
        + "fn surf_component(_i: u32) -> Component { var c: Component; return c; }"
        + "fn inlet_modes() -> array<vec4<f32>,4> { var m: array<vec4<f32>,4>; return m; }";
    records::named(
        "prepared surf shader",
        &source,
        &[
            record!(ShoreBody, stages, base, count),
            record!(
                SurfRecord, controls, bounds, coarse, transect, carrier, reach, strike, jet, beach,
                strip, bodies, shoaling
            ),
        ],
    );
    let cache = super::cache::Cache::compute_source(
        false,
        map_gpu::declarations_at(0),
        SurfFeatures::default(),
    );
    records::named(
        "surf field cache",
        &cache,
        &[record!(
            CacheSettings,
            anchor,
            count,
            components,
            heights,
            chop_dt,
            shore_size,
            camera_planes,
            vertical_bounds,
            component_ends,
            shore_features,
            plunge_centre,
            inlet
        )],
    );
    validate(&cache);
    let supported = SurfFeatures {
        joins: true,
        runup: true,
    };
    validate(&super::cache::Cache::compute_source(
        true,
        map_gpu::declarations_at(0),
        supported,
    ));
    let query = map_gpu::declarations_at(1)
        + COMPONENT
        + &SurfGpu::query_source(1, 7, supported)
        + crate::column::source(true)
        + crate::flow::UNIFORM_CARRIAGE
        + &crate::interaction::Interaction::sample_source(0, 5, 6, true)
        + &crate::query::sampling_source(false, false, true);
    validate(&query);
}

fn validate(source: &str) {
    use wgpu::naga::{
        front::wgsl,
        valid::{Capabilities, ValidationFlags, Validator},
    };
    let module =
        wgsl::parse_str(source).unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
}
