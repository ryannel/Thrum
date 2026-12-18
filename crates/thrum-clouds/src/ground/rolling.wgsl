// The wake and its reflection share one compact curl. See AirWake.
struct MistWake {
    centre_radius: vec4<f32>,
    drag_inverse: vec4<f32>,
    circulation: vec4<f32>,
}
struct MistGrid {
    origin_scale: vec4<f32>,
    masks: array<vec4<u32>, MIST_SIDE*MIST_SIDE>,
    wakes: array<MistWake, MIST_CAPACITY>,
}

fn mist_kernel(d: vec3<f32>, drag: vec3<f32>, across: vec2<f32>, down: f32) -> vec3<f32> {
    let r2 = dot(d,d);
    let extent = MIST_SUPPORT * MIST_SUPPORT;
    if r2 >= extent { return vec3(0.0); }
    let shape = 1.0 - r2 / extent;
    let cube = shape * shape * shape;
    let f = cube * shape;
    let df = (-4.0 / extent) * cube;
    let axial = drag * f + df * (r2 * drag - dot(drag,d) * d);
    let t = dot(across,d.xz);
    let side = down * 2.0 * df * t * d.y;
    return axial + vec3(across.x * side, -down * (f + 2.0*df*t*t), across.y * side);
}

fn mist_shift(at: vec3<f32>, surface: f32) -> vec3<f32> {
    let grid = ground_frame.air.origin_scale;
    let tile = (at.xz - grid.xy) * grid.zw;
    if any(tile < vec2(0.0)) || any(tile >= vec2(f32(MIST_SIDE))) { return vec3(0.0); }
    let bits = ground_frame.air.masks[u32(tile.y)*MIST_SIDE + u32(tile.x)];
    var shift = vec3(0.0);
    for (var lane=0u; lane<MIST_LANES; lane++) {
        var pending = bits[lane];
        while pending != 0u {
            let i = lane * 32u + firstTrailingBit(pending);
            pending &= pending - 1u;
            let wake = ground_frame.air.wakes[i];
            let h = wake.centre_radius.y - surface;
            let above = h / wake.centre_radius.w;
            if above <= -1.0 { continue; }
            let inverse = wake.drag_inverse.w;
            let coord = (at - wake.centre_radius.xyz) * inverse;
            let down = wake.circulation.z * (1.0 - ground_cubic(0.5*(h*inverse - 1.0)));
            var roll = mist_kernel(coord, wake.drag_inverse.xyz, wake.circulation.xy, down);
            let image = (surface - at.y - h) * inverse;
            if image > -MIST_SUPPORT {
                let mirror = vec3(coord.x, image, coord.z);
                roll += vec3(1.0,-1.0,1.0) * mist_kernel(mirror, wake.drag_inverse.xyz, wake.circulation.xy, down);
            }
            shift += roll * ground_cubic(1.0 + above);
        }
    }
    return shift;
}

// The same volume-preserving shears as the full CPU sample. At the
// Sun grid's scale the sub-cell motion is represented by its mean.
fn mist_condensed(at: vec3<f32>, surface: f32, depth: f32, row: GroundRow, coarse: bool) -> f32 {
    let amount = row.optics.y;
    let v = (at.y - surface) / depth;
    if coarse { return ground_cubic(0.5 + 0.55 * amount - v); }
    var shift = vec3(0.0);
    if row.rolling.z > 0.0 { shift = mist_shift(at, surface); }
    let turns = row.rolling.x;
    let y = max(0.0,v - shift.y / depth);
    let thermal = row.mixing.z;
    let uv = (at.xz-shift.xz-row.mixing.xy*(y-0.25)) * row.optics.w / row.noise_stretch;
    let up = y * (1.0-0.78*thermal);
    let supply = ground_noise(vec3(0.51*uv.x, 0.11*turns+12.0, 0.51*uv.y)) - 0.5;
    let s = uv.x + 0.91 * (ground_noise(vec3(1.7*up-turns, 0.18*turns, uv.y)) - 0.5);
    let t = uv.y + 0.84 * (ground_noise(vec3(s, 1.72*up-turns, -0.21*turns+5.0)) - 0.5);
    let h = y - 0.92 * (ground_noise(vec3(s*1.41, 0.46*turns-19.0, t*1.41)) - 0.5);
    let lift = h*(1.0-0.7*thermal);
    let u = s + 0.39 * (ground_noise(vec3(t*2.7, lift*3.4-turns, 0.58*turns)) - 0.5);
    let a = ground_noise(vec3(u*2.6, lift*3.1-turns, t*2.6)) - 0.5;
    let b = ground_noise(vec3((u+0.12*a)*6.7, lift*7.1 - 2.4*turns, (t-0.18*a)*6.7)) - 0.5;
    let excess = 0.55 * amount - h + 1.52 * supply + 0.84*a + 0.34*b;
    if row.mixing.w == 0.0 {return ground_cubic(0.5 + excess/0.55);}
    let moisture=excess-0.19-0.36*thermal+0.84*supply+0.12*a+0.13*b;
    return ground_cubic(0.5+moisture/0.29);
}
