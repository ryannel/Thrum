// The scene as a lens shows it, in the place of plain.wgsl.
@group(0) @binding(3) var lens_filter: sampler;
// Vignette, grain, fringe and bend, each from 0 to 1, then the number of the picture.
@group(0) @binding(4) var<uniform> lens: array<vec4<f32>, 2>;

fn lens_read(from_middle: vec2<f32>, size: vec2<f32>) -> vec3<f32> {
    let uv = from_middle / size + 0.5;
    return picture_glow(textureSampleLevel(scene, lens_filter, uv, 0.0).rgb, uv);
}

// The scene's colour for a point of the picture, in pixels. A bent picture keeps its corners, so
// its middle is a little nearer.
fn picture_scene(at: vec2<f32>, pixel: vec2<i32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(scene));
    let away = at - size * 0.5;
    // One in a corner.
    let r2 = 4.0 * dot(away, away) / dot(size, size);
    let bend = lens[0].w * LENS_BEND;
    let bent = away * ((1.0 + bend * r2) / (1.0 + bend));
    let part = lens[0].z * LENS_FRINGE;
    var colour = lens_read(bent, size);
    if part > 0.0 {
        colour.r = lens_read(bent * (1.0 - part), size).r;
        colour.b = lens_read(bent * (1.0 + part), size).b;
    }
    return colour * (1.0 - lens[0].x * smoothstep(0.16, 1.05, r2));
}

fn lens_noise(cell: vec2<i32>, picture: u32) -> f32 {
    let noise = pcg2d(bitcast<vec2<u32>>(cell) ^ vec2(picture * 1664525u, picture + 1013904223u));
    return noise.x + noise.y - 1.0;
}

// Film grain on a finished colour, relative to display white. The grains keep their size on a
// picture of any height above 1,080 pixels, and black stays black.
fn picture_film(colour: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    if lens[0].y <= 0.0 { return colour; }
    let picture = bitcast<u32>(lens[1].x);
    let grain = max(LENS_GRAIN, LENS_GRAIN * f32(textureDimensions(scene).y) / 1080.0);
    // The grid moves with every picture, so that its beat against the pixels never shows.
    let place = at / grain + pcg2d(vec2(picture, 77u));
    let cell = vec2<i32>(floor(place));
    let across = place - floor(place);
    let noise = mix(
        mix(lens_noise(cell, picture), lens_noise(cell + vec2(1, 0), picture), across.x),
        mix(lens_noise(cell + vec2(0, 1), picture), lens_noise(cell + vec2(1, 1), picture), across.x),
        across.y);
    // As a print has it, by what the eye sees and not by the light.
    let seen = sqrt(max(colour, vec3(0.0)));
    let rough = max(seen + noise * lens[0].y * LENS_ROUGH * min(seen * 4.0, vec3(1.0)), vec3(0.0));
    return rough * rough;
}
