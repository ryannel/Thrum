// Noise on a square that meets its own other side, for pictures that a shader makes.
fn hash(at: vec2<i32>, seed: u32) -> u32 {
    var m = (u32(at.x) * 198491317u) ^ (u32(at.y) * 6542989u) ^ (seed * 0x9E3779B1u + 0x7FC0A871u);
    m = (m ^ (m >> 16u)) * 0x45D9F3Bu;
    m = (m ^ (m >> 16u)) * 0x45D9F3Bu;
    return m ^ (m >> 16u);
}
fn unit(value: u32) -> f32 { return f32(value & 65535u) / 65535.0; }
fn pair(at: vec2<i32>, seed: u32) -> vec2<f32> {
    let value = hash(at, seed);
    return vec2(unit(value), unit(value >> 16u));
}
fn round_to(at: vec2<i32>, count: i32) -> vec2<i32> { return ((at % count) + count) % count; }

// Smooth noise from -1 to 1 with `count` hills across the square.
fn noise(uv: vec2<f32>, count: i32, seed: u32) -> f32 {
    let at = uv * f32(count);
    let i = vec2<i32>(floor(at));
    let f = fract(at);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var corner: array<f32, 4>;
    for (var index = 0; index < 4; index++) {
        let step = vec2(index & 1, index >> 1);
        let turn = unit(hash(round_to(i + step, count), seed)) * 6.2831853;
        corner[index] = dot(vec2(cos(turn), sin(turn)), f - vec2<f32>(step));
    }
    return 1.5 * mix(mix(corner[0], corner[1], u.x), mix(corner[2], corner[3], u.x), u.y);
}
fn fbm(uv: vec2<f32>, count: i32, octaves: i32, gain: f32, seed: u32) -> f32 {
    var sum = 0.0;
    var high = 1.0;
    var whole = 0.0;
    var across = count;
    for (var octave = 0; octave < octaves; octave++) {
        sum += high * noise(uv, across, seed + u32(octave) * 17u);
        whole += high;
        high *= gain;
        across *= 2;
    }
    return sum / whole;
}

struct Stone {
    // To the middle of the nearest stone and to the next one's, in stones.
    near: f32,
    next: f32,
    id: u32,
    away: vec2<f32>,
}
// Stones scattered `count` across the square, none on a grid.
fn stones(uv: vec2<f32>, count: i32, seed: u32) -> Stone {
    let at = uv * f32(count);
    let i = vec2<i32>(floor(at));
    var found = Stone(9.0, 9.0, 0u, vec2(0.0));
    for (var z = -1; z <= 1; z++) {
        for (var x = -1; x <= 1; x++) {
            let cell = i + vec2(x, z);
            let known = round_to(cell, count);
            let away = at - vec2<f32>(cell) - 0.1 - 0.8 * pair(known, seed);
            let far = length(away);
            if far < found.near {
                found = Stone(far, found.near, hash(known, seed + 5u), away);
            } else if far < found.next {
                found.next = far;
            }
        }
    }
    return found;
}
