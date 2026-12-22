//! Compile the production intersection in isolation. Substitute only the scene
//! inputs and downstream material so this runs without an adapter.
use wgpu::naga;

fn validate(source: &str) {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("river fragment");
}

#[test]
fn registered_and_plain_intersections_validate_with_and_without_observation() {
    for flow in [false, true] {
        for measure in [false, true] {
            let mut source = concat!(
                include_str!("inputs.wgsl"),
                include_str!("../map_gpu/river_surface_depth.wgsl")
            )
            .to_owned();
            super::source(&mut source, flow, measure);
            validate(&source);
        }
    }
}

// Ask the WGSL frontend to evaluate the actual return expression. The
// operands are constants in this test, fragment inputs in the draw.
fn guard(name: &str, inputs: &[(&str, &str)], denied: &[(&str, &str)]) {
    let shader = include_str!("../map_gpu/flow_depth_guard.wgsl");
    check_predicate(shader, &format!("play_{name}"), inputs, denied);
}

fn check_predicate(shader: &str, name: &str, inputs: &[(&str, &str)], denied: &[(&str, &str)]) {
    use std::fmt::Write;
    let (_, body) = shader.split_once(&format!("fn {name}(")).unwrap();
    let expression = body
        .split_once("return ")
        .unwrap()
        .1
        .split_once(';')
        .unwrap()
        .0;
    for &(key, value) in std::iter::once(&("", "")).chain(denied) {
        let mut source = String::new();
        assert!(key.is_empty() || inputs.iter().any(|&(n, _)| n == key));
        for &(arg, default) in inputs {
            writeln!(
                &mut source,
                "const {arg} = {};",
                if arg == key { value } else { default }
            )
            .unwrap();
        }
        writeln!(
            &mut source,
            "const_assert (({expression}) == {});",
            key.is_empty()
        )
        .unwrap();
        validate(&source);
    }
}

#[test]
fn submerged_trials_stay_local_even_at_grazing_angles() {
    let shader = include_str!("../map_gpu/river_depth_refine.wgsl");
    let mut inputs = [
        ("height", "0.012f"),
        ("limit", "0.1f"),
        ("below", "true"),
        ("shift", "vec2f(0.5, 0.)"),
        ("spacing", "0.5f"),
    ];
    check_predicate(
        shader,
        "river_trial_in_bounds",
        &inputs,
        &[
            ("height", "-0.251f"),
            ("shift", "vec2f(0.4, -0.4)"),
            ("shift", "vec2f(-2.8, 0.)"),
            ("spacing", "0.25f"),
        ],
    );
    inputs[2].1 = "false";
    inputs[3].1 = "vec2f(-2.8, 0.)";
    check_predicate(
        shader,
        "river_trial_in_bounds",
        &inputs,
        &[("below", "true"), ("height", "0.251f")],
    );
}

#[test]
fn play_requires_a_short_owned_crossing_on_one_deep_unjoined_sheet() {
    guard(
        "ray",
        &[
            ("folded", "false"),
            ("below", "false"),
            ("eye", "1.5f"),
            ("level", "0.1f"),
            ("ray", "vec2f(3.,1.)"),
            ("layer", "1u"),
            ("joins", "0u"),
        ],
        &[
            ("folded", "true"),
            ("below", "true"),
            ("eye", "0.1f"),
            ("ray", "vec2f(8.,1.)"),
            ("layer", "0u"),
            ("joins", "1u"),
        ],
    );
    guard(
        "crossing",
        &[
            ("step", "2u"),
            ("best", "1u"),
            ("error", "0.002f"),
            ("prior", "-0.003f"),
        ],
        &[("step", "0u"), ("best", "0u"), ("prior", "0.001f")],
    );
    guard(
        "span",
        &[("span", "-0.004f"), ("delta", "vec2f(0.55,0.43)")],
        &[
            ("span", "0.0051f"),
            ("span", "-0.0051f"),
            ("delta", "vec2f(0.6,0.6)"),
        ],
    );
    guard(
        "cell",
        &[("here", "vec2f(1.05,3.8)"), ("there", "vec2f(1.07,3.81)")],
        &[("here", "vec2f(1.,3.8)"), ("there", "vec2f(0.999,3.81)")],
    );
    guard(
        "sheet",
        &[
            ("inside", "true"),
            ("candidates", "4u"),
            ("id", "2u"),
            ("heights", "vec4f(-0.2)"),
            ("level", "0.f"),
            ("swash", "0.03f"),
        ],
        &[
            ("inside", "false"),
            ("candidates", "5u"),
            ("candidates", "0u"),
            ("heights", "vec4f(-0.2,-0.2,-0.125,-0.2)"),
            ("swash", "0.13f"),
        ],
    );
}
