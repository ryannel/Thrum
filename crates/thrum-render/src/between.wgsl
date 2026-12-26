// For pictures made up between two that were drawn (runtime/between.rs): the depth and the motion that
// MetalFX reads, and the picture that a surface shows.

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex fn vertex(@builtin(vertex_index) index: u32) -> VertexOut {
    let p = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0))[index];
    return VertexOut(vec4(p, 0.0, 1.0), vec2((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5));
}

@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var motion: texture_2d<f32>;
// The pixels drawn, which may be fewer than the textures hold.
@group(0) @binding(2) var<uniform> drawn: vec4<f32>;

struct Reduced {
    @location(0) depth: f32,
    @location(1) motion: vec2<f32>,
}

// The nearest of the four pixels round a place says how it moved, so that a thin thing is not lost. A pixel
// here is larger than a drawn one, and goes fewer of its own.
@fragment fn reduce(in: VertexOut) -> Reduced {
    let last = vec2<i32>(drawn.xy) - 1;
    let first = vec2<i32>(floor(in.uv * drawn.xy - 0.5));
    var nearest = clamp(first, vec2(0), last);
    var front = textureLoad(depth, nearest, 0);
    for (var i = 1; i < 4; i++) {
        let at = clamp(first + vec2(i & 1, i >> 1u), vec2(0), last);
        let z = textureLoad(depth, at, 0);
        if z > front { front = z; nearest = at; }
    }
    let moved = textureLoad(motion, nearest, 0).xy;
    // Something that has just come has no last place.
    let known = all(abs(moved) < vec2(60000.0));
    let size = in.position.xy / in.uv;
    return Reduced(front, select(vec2(0.0), moved * size / drawn.xy, known));
}

@group(0) @binding(0) var picture: texture_2d<f32>;

@fragment fn copy(in: VertexOut) -> @location(0) vec4<f32> {
    return textureLoad(picture, vec2<i32>(in.position.xy), 0);
}
