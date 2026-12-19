// The light pass of a lit 2D scene (RENDER-2D mechanism 10). The pass clears the
// light buffer to the picture's ambient colour, then adds every packed light as one
// instanced quad of its radius with additive blending.
struct SpriteLight {
    colour: vec4<f32>,
    centre: vec2<f32>,
    direction: vec2<f32>,
    radius: f32,
    inner: f32,
    cone: vec2<f32>,
}
struct LightVertex {
    @builtin(position) clip: vec4<f32>,
    // World units from the light's centre; affine across the quad, so exact per pixel.
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) index: u32,
}
@group(0) @binding(0) var<uniform> view: SpriteView;
@group(0) @binding(1) var<storage, read> lights: array<SpriteLight>;

@vertex fn vertex(@builtin(vertex_index) index: u32, @builtin(instance_index) instance: u32) -> LightVertex {
    let corners = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(1.0, 1.0));
    let light = lights[instance];
    let local = corners[index] * light.radius;
    return LightVertex(vec4((light.centre + local) * view.clip_per_world, 0.0, 1.0), local, instance);
}

// Full value up to `inner`, falling smoothly and never rising to exactly zero at
// `outer`, with a zero slope at both ends so the light shows no edge.
fn falloff(at: f32, inner: f32, outer: f32) -> f32 {
    let t = clamp((at - inner) / max(outer - inner, 1e-6), 0.0, 1.0);
    let s = 1.0 - t * t;
    return s * s;
}

@fragment fn fragment(input: LightVertex) -> @location(0) vec4<f32> {
    let light = lights[input.index];
    let distance = length(input.local);
    var value = falloff(distance, light.inner, light.radius);
    // A round light's cone starts beyond a half turn, so every angle is inside it.
    if distance > 0.0 {
        let angle = acos(clamp(dot(input.local / distance, light.direction), -1.0, 1.0));
        value *= falloff(angle, light.cone.x, light.cone.y);
    }
    return vec4(light.colour.rgb * value, 0.0);
}
