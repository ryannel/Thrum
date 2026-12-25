// The wind that a game's rules read, at a point along x and z: the mean times this. It is
// `Air::gust` of `grass/air.rs`, number for number.
fn grass_gust(at: vec2<f32>, air: GrassAir) -> f32 {
    let rides = (at - air.travel) / GRASS_TILE;
    var gust = 1.0;
    for (var wave = 0; wave < 3; wave++) {
        let one = grass.gusts[wave];
        gust += one.z * sin(GRASS_TURN * fract(dot(one.xy, rides)));
    }
    return gust;
}

fn grass_unit(cell: vec2<i32>, count: i32) -> f32 {
    let at = cell & vec2(count - 1);
    var m = (u32(at.x) * 198491317u) ^ (u32(at.y) * 6542989u) ^ 0x3C6EF372u;
    m = (m ^ (m >> 16u)) * 0x45D9F3Bu;
    m = (m ^ (m >> 16u)) * 0x45D9F3Bu;
    return f32((m ^ (m >> 16u)) & 65535u) / 65535.0;
}
// Smooth noise from -1 to 1 whose hills are a tile over `count` across, a power of two.
fn grass_waves(at: vec2<f32>, count: i32) -> f32 {
    let place = at * f32(count) / GRASS_TILE;
    let cell = vec2<i32>(floor(place));
    let part = fract(place);
    let share = part * part * (3.0 - 2.0 * part);
    let near = mix(grass_unit(cell, count), grass_unit(cell + vec2(1, 0), count), share.x);
    let next = mix(grass_unit(cell + vec2(0, 1), count), grass_unit(cell + vec2(1, 1), count), share.x);
    return mix(near, next, share.y) * 2.0 - 1.0;
}

// How far the wind leans a blade's tip, in radians along x and z. `own` is four numbers of its own.
fn grass_blown(at: vec2<f32>, air: GrassAir, own: vec4<f32>, limp: f32) -> vec2<f32> {
    let mean = length(air.wind);
    if mean < 1e-3 { return vec2(0.0); }
    let way = air.wind / mean;
    // Waves a few metres long ride on the gusts, as over ripe corn.
    let rides = at - air.travel;
    let waves = grass_waves(rides, 256) + 0.6 * grass_waves(rides, 512);
    let force = mean * grass_gust(at, air) * (1.0 + 0.42 * waves);
    let leans = 1.35 * force * sqrt(force) / (force * sqrt(force) + 34.0);
    // Each swings by itself too, faster where it blows harder.
    let swings = floor(mix(75.0, 150.0, own.x));
    let swing = sin(GRASS_TURN * fract(air.beat / GRASS_BEAT * swings + own.y));
    let sways = sin(GRASS_TURN * fract(air.beat / GRASS_BEAT * floor(swings * 0.61) + own.z));
    let loose = 0.17 * force / (force + 7.0);
    return (way * (leans + swing * loose) + vec2(-way.y, way.x) * sways * loose * 0.8) * limp;
}
