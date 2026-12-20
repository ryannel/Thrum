//! Sample the receiver in the ordinary forward pass, through the
//! producer's scene bindings and the same shader used for scenery.
use crate::support::optics::{EXTENT, Rig, camera};
use crate::support::receiver::receiver;
use thrum_render::synthetic::FrameLighting;

const BED: &str = r"
@fragment fn column_fragment() -> OpaqueFragmentOutput {
    let lower=sun_path(vec3f(0.,-1.,0.),light.direction_to_light.xyz);
    let upper=sun_path(vec3f(0.,0.5,0.),light.direction_to_light.xyz);
    let dark=vec3f(select(0.,lower.factor,lower.submerged),
        lower.exit.y+1.,select(upper.factor,0.,upper.submerged));
    let crest=sun_path(vec3f(0.,1.08,0.),light.direction_to_light.xyz);
    let trough=sun_path(vec3f(32.,0.92,0.),light.direction_to_light.xyz);
    let day=vec3f(crest.exit.y,trough.exit.y,
        select(0.,1.,crest.submerged)+select(0.,2.,trough.submerged));
    let result=select(dark,day,light.direction_to_light.y>0.);
    return OpaqueFragmentOutput(vec4f(result,1.),vec2f(0.),0.,0xffffffffu);
}";

pub(super) fn check_tide(rig: &mut Rig, light: impl Fn(f32) -> FrameLighting) {
    // The light can switch off without draining the water. Read the
    // producer through the actual forward shader above and below a tide.
    *rig.host.world_mut() =
        thrum_app::sky::StillWorld::with_tick_duration(std::time::Duration::from_millis(16))
            .expect("advance across tide changes");
    let (_, map) = water_scene::water().expect("moving sea");
    // With a 64 m wave the two probes are half a wavelength apart. Both
    // sample the same sea. Only one is inside the two-metre test bed.
    let mut spectrum = thrum_sea_model::Spectrum::still();
    spectrum.long.push(thrum_sea_model::Component {
        phase: 0.0,
        ..crate::support::component(0.20)
    });
    let profile = thrum_water::Profile {
        caustics: true,
        ..thrum_water::Profile::default()
    };
    let waves = water_scene::floating::fallback(&spectrum, profile.waves.choppiness)
        .expect("incident column");
    let tide = thrum_water::Water::mapped(std::sync::Arc::clone(&map), spectrum, profile)
        .expect("tidal surface");
    rig.host
        .set_scene_contribution(Box::new(
            thrum_render::contribution::SceneContributions::new(vec![
                Box::new(tide),
                receiver("bed below a sleeping caustic field", BED),
            ]),
        ))
        .expect("receiver in front of water");
    rig.host.continuous_source_mut().view = camera([0., 3., 0.], [0., 3., 1.], 0.7, 1.);
    let mut observe = |y| {
        rig.host.continuous_source_mut().light = light(y);
        let (sample, _, image) = rig.scene_colour_with_sample();
        let passes = sample.gpu_pass_ns.as_ref().expect("Metal timings").passes();
        let names = passes
            .iter()
            .filter(|p| p.name.contains("caustic"))
            .map(|p| p.name.to_string())
            .collect::<Vec<_>>();
        let at = (EXTENT[0] * (EXTENT[1] / 2) + EXTENT[0] / 2) as usize;
        (image[at], names, sample.presentation_alpha)
    };
    let (at_sunset, _, _) = observe(0.);
    assert_eq!(
        at_sunset,
        [1., 1., 1.],
        "submerged bed, one metre of water, dry bank"
    );
    let (steady, passes, _) = observe(-0.17);
    assert_eq!(steady, at_sunset);
    assert!(passes.is_empty(), "{passes:?}");
    map.lock()
        .expect("map")
        .set_stage(0, 1.)
        .expect("rising tide");

    // Interpolate across the two tick endpoints. No ray or rung should run.
    let (rising, first, fraction) = observe(-0.17);
    assert!((0.0..1.0).contains(&fraction) && fraction > 0.);
    assert!(
        (rising[1] - (1. + fraction)).abs() < 0.001,
        "{rising:?} at {fraction}"
    );
    let (arrived, second, _) = observe(-0.17);
    for passes in [first, second] {
        assert_eq!(passes.len(), 1, "{passes:?}");
        assert!(passes[0].contains("water caustic columns"), "{passes:?}");
    }
    assert_eq!(
        arrived,
        [1., 2., 0.],
        "two metres over the bed, bank now submerged"
    );
    let (high, passes, _) = observe(-0.17);
    assert_eq!(high, arrived);
    assert!(passes.is_empty(), "{passes:?}");

    check_wave(rig, light, &map, &waves, high);
}

fn check_wave(
    rig: &mut Rig,
    light: impl Fn(f32) -> FrameLighting,
    map: &water_scene::SharedMap,
    waves: &thrum_water_model::Field,
    high: [f32; 3],
) {
    // In daylight the crest wets a dry receiver and the trough exposes
    // a submerged one. The distant column keeps the map level. Switching
    // off direct light must not leave the last wave in sleeping columns.
    let mut at = |x, y| {
        let scene = rig.host.continuous_source_mut();
        scene.view = camera([x, 3., 0.], [x, 3., 1.], 0.7, 1.);
        scene.light = light(y);
        rig.host.invalidate_history();
        let (sample, _, image) = rig.scene_colour_with_sample();
        let tick = u32::try_from(sample.tick).expect("short take");
        let time = (f64::from(tick) - 1.0 + f64::from(sample.presentation_alpha)) * 0.016;
        let height = map
            .lock()
            .expect("map")
            .surface(waves, [f64::from(x), 0.], time)
            .expect("column")
            .sample
            .height;
        (
            image[(EXTENT[0] * (EXTENT[1] / 2) + EXTENT[0] / 2) as usize],
            height,
        )
    };
    let (crest, level) = at(0., 0.85);
    let (trough, low) = at(32., 0.85);
    let (night, _) = at(0., -0.3);
    assert!(
        (level - f64::from(crest[0])).abs() < 0.01,
        "crest exit {crest:?}, incident height {level}"
    );
    assert!(
        (crest[1] - 1.).abs() < 0.001 && (crest[2] - 3.).abs() < 0.001,
        "{crest:?}"
    );
    assert!((trough[0] - 1.08).abs() < 0.001, "{trough:?}");
    assert!(
        low < 0.92 && (trough[1] - 0.92).abs() < 0.001 && trough[2].abs() < 0.001,
        "{trough:?} {low}"
    );
    assert_eq!(night, high);
}
