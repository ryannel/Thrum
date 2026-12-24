// The scene's own light for a late draw, which lies on the finished picture or hangs before it: every
// lamp with its shadow, the Sun, the sky, the light that bounces and the air, by the same operations
// as the light step.

// What a mark of this colour sends to the eye from a surface that the scene drew, as the scene's
// colour is stored. `pixel` has the surface's own depth, and `dx` and `dy` are the steps from there to
// the next pixels on the same surface.
fn late_surface(base: vec3<f32>, roughness: f32, pixel: vec4<f32>, at: vec3<f32>, normal: vec3<f32>,
                dx: vec3<f32>, dy: vec3<f32>) -> vec3<f32> {
    var input: VertexOutput;
    input.position = pixel;
    input.world_position = at;
    input.normal = normal;
    // It is taken to stand still. One that moves finds no contact shade of its own from before.
    input.current_clip = view.unjittered_view_proj * vec4(at, 1.0);
    input.clip_delta = (view.previous_view_proj - view.unjittered_view_proj) * vec4(at, 1.0);
    input.history_valid = 1u;
    let v = normalize(view.camera_xyz_time.xyz - at);
    let l = light.direction_to_light.xyz;
    let h = normalize(l + v + vec3(0.0, 1e-6, 0.0));
    let fresnel_power = pow(clamp(1.0 - dot(v, h), 0.0, 1.0), 5.0);
    let receiver = ShadowReceiver(at, dx, dy, normal);
    var sun = vec3(0.0);
    if dot(normal, l) > 0.0 {
        let arrives = sun_irradiance(at) * (late_sun_seen(input, receiver) * late_cloud(at));
        sun = direct_brdf(base, 0.0, roughness, normal, l, v, arrives, h, fresnel_power);
    }
    return opaque_radiance(input, base, 0.0, roughness, normal, v, 1.0, sun, vec3(0.0), false).rgb;
}

// The light on a thing in the air that faces `normal`, but for the Sun and the lamps. `open` is how much
// of the sky it is under. A scene that knows its bounced light knows that better, and does not ask.
fn late_ambient(at: vec3<f32>, normal: vec3<f32>, open: f32) -> vec3<f32> {
    return late_far_light(at, normal, ambient_source(normal) * open);
}

// The Sun's light on a thing in the air that faces it.
fn late_sunlight(at: vec3<f32>) -> vec3<f32> {
    return sun_irradiance(at) * (late_point_seen(at) * late_cloud(at));
}

struct LateAir { transmission: vec3<f32>, scatter: vec3<f32> }

// What the air before a thing lets through, and the light that it adds.
fn late_air(at: vec3<f32>, pixel: vec4<f32>) -> LateAir {
    let sample = aerial_sample(length(at - aerial_frame.camera_altitude.xyz), aerial_uv(pixel));
    return LateAir(sample.transmission, aerial_radiance(sample.scatter.rgb) + vec3(sample.night));
}
