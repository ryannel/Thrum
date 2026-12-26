use wgpu::naga::front::wgsl;

use super::all_end;

fn ends(body: &str) -> bool {
    let source = format!(
        "var<private> bound: u32 = 7u;
        fn step(count: ptr<function, u32>) {{ *count += 1u; }}
        fn work(given: u32) -> u32 {{ var sum = 0u; {body} return sum; }}
        @compute @workgroup_size(1) fn main() {{ bound = work(bound); }}"
    );
    all_end(&wgsl::parse_str(&source).expect(&source))
}

#[test]
fn a_loop_that_counts_to_a_bound_ends() {
    for body in [
        "for (var i = 0u; i < given; i++) { sum += i; }",
        "for (var i = 0; i <= 1; i += 1) { sum += 1u; }",
        "for (var i = -1; i <= 1; i += 2) { sum += 1u; }",
        "for (var i = 9u; i > given; i--) { if sum > 4u { continue; } sum += i; }",
        "var i = 0u; for (; given > i; i++) { if i * i > given { break; } } sum = i;",
        "for (var y = 0u; y < 3u; y++) { for (var x = 0u; x < given; x++) { sum += x * y; } }",
    ] {
        assert!(ends(body), "{body}");
    }
}

#[test]
fn a_loop_whose_end_is_not_plain_does_not_count() {
    for body in [
        "while sum < given { sum += given; }",
        "loop { if sum > given { break; } sum += 1u; }",
        // The last whole number is no bound to pass.
        "for (var i = 0u; i <= given; i++) { sum += 1u; }",
        "for (var i = 0u; i < given; i += 2u) { sum += 1u; }",
        // It goes the other way, or stands.
        "for (var i = 9u; i < given; i--) { sum += 1u; }",
        "for (var i = 0u; i < given; i += 0u) { sum += 1u; }",
        // Something else moves it.
        "for (var i = 0u; i < given; i++) { if i == 5u { i = 1u; } }",
        "for (var i = 0u; i < given; i++) { step(&i); }",
        // It asks what it found before it began.
        "var i = 0u; let less = i < given; for (; less; i++) { sum += 1u; }",
        "for (var y = 0u; y < 3u; y++) { while sum < given { sum += y; } }",
    ] {
        assert!(!ends(body), "{body}");
    }
}

#[test]
fn a_ray_query_ends_with_its_scene() {
    let search = |inside: &str| {
        all_end(
            &wgsl::parse_str(&format!(
                "enable wgpu_ray_query;
                @group(0) @binding(0) var scene: acceleration_structure;
                @compute @workgroup_size(1) fn main() {{
                    var query: ray_query;
                    let ray = RayDesc(0u, 0xffu, 0.0, 9.0, vec3(0.0), vec3(0.0, 1.0, 0.0));
                    rayQueryInitialize(&query, scene, ray);
                    while rayQueryProceed(&query) {{ {inside} }}
                }}"
            ))
            .expect("a shader with a ray query"),
        )
    };
    assert!(search(""));
    assert!(!search("rayQueryInitialize(&query, scene, ray);"));
}
