@group(0) @binding(0) var<storage, read> energy: array<u32>;

struct Target {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) rung: u32,
}

@vertex
fn vertex(@builtin(vertex_index) i: u32, @builtin(instance_index) rung: u32) -> Target {
    return Target(vec4(vec2<f32>(vec2(i & 1u, i >> 1u)) * 4.0 - 1.0, 0.0, 1.0), rung);
}

@fragment
fn moment(v: Target) -> @location(0) f32 {
    let p = vec2<u32>(v.clip.xy);
    return min(128.0, f32(energy[(v.rung * 512u + p.y) * 512u + p.x]) / 4096.0);
}
