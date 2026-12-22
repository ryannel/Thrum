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

// The wake and its image have the same horizontal coordinates. Pair
// their vertical coordinates and evaluate the two curls together.
fn mist_kernel(d: vec3<f32>, image: f32, drag: vec3<f32>, across: vec2<f32>,
               down: f32, renewal: f32, turns: f32) -> vec4<f32> {
    let y = vec2(d.y,image);
    let r2 = dot(d.xz,d.xz) + y*y;
    let extent = MIST_SUPPORT*MIST_SUPPORT;
    let shape = max(vec2(0.0),1.0 - r2/extent);
    let cube = shape*shape*shape;
    let f = cube*shape;
    let df = (-4.0/extent)*cube;
    let along = dot(drag.xz,d.xz) + drag.y*y;
    let forward = f + df*r2;
    let radial = -df*along;
    let t = dot(across,d.xz);
    let axial = drag.xz*(forward.x+forward.y) + d.xz*(radial.x+radial.y);
    let horizontal = axial + across*(2.0*down*t*dot(df,y));
    let vertical = drag.y*forward + radial*y - down*(f + 2.0*t*t*df);
    let exchange = renewal*(f.x+f.y) - 2.0*turns*(df.x+df.y);
    return vec4(horizontal.x,vertical.x-vertical.y,horizontal.y,exchange);
}

fn mist_impulse(at: vec3<f32>, surface: f32) -> vec4<f32> {
    let grid = ground_frame.air.origin_scale;
    let tile = (at.xz - grid.xy) * grid.zw;
    if any(tile < vec2(0.0)) || any(tile >= vec2(f32(MIST_SIDE))) { return vec4(0.0); }
    let bits = ground_frame.air.masks[u32(tile.y)*MIST_SIDE + u32(tile.x)];
    var shift = vec4(0.0);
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
            let image = (surface - at.y - h) * inverse;
            let roll = mist_kernel(coord,image,wake.drag_inverse.xyz,
                                   wake.circulation.xy,down,wake.circulation.w,down*inverse);
            shift += roll * ground_cubic(1.0 + above);
        }
    }
    return shift;
}

// Fourth-order backtrace of the integrated curl. Use the same path for
// replacement by outside air. One kernel traversal per stage keeps the
// instruction count of the shared density function small.
fn mist_shift(at: vec3<f32>, surface: f32) -> vec4<f32> {
    var sum = vec4(0.0);
    var stage = vec3(0.0);
    var delta = vec4(0.0);
    for (var i=0u; i<8u; i++) {
        let q = i & 3u;
        let p = at - (sum.xyz + stage);
        let impulse = mist_impulse(vec3(p.x,max(surface,p.y),p.z),surface);
        if q == 0u && all(impulse == vec4(0.0)) { break; }
        delta += select(2.0,1.0,q==0u || q==3u)*impulse;
        stage = select(0.25,0.5,q==2u)*impulse.xyz;
        if q == 3u {
            sum += delta / 12.0;
            stage = vec3(0.0);
            delta = vec4(0.0);
        }
    }
    return sum;
}

// Diagonal split of the same cross-flow roll as the weather sampler.
fn mist_roll(x: f32, y: f32, phase: f32, strength: f32) -> vec2<f32> {
    var a = x + y + phase;
    var b = x - y + phase;
    // Consecutive differences in cos(iπ/7). Match ground::rolling::roll.
    const outer = 0.09903113209758085;
    const second = 0.27747906604368555;
    a += outer * strength * sin(3.14159265 * b);
    b += second * strength * sin(3.14159265 * a);
    a += (0.5 - outer) * strength * sin(3.14159265 * b);
    b += (1.0 - 2.0 * second) * strength * sin(3.14159265 * a);
    a += (0.5 - outer) * strength * sin(3.14159265 * b);
    b += second * strength * sin(3.14159265 * a);
    a += outer * strength * sin(3.14159265 * b);
    return vec2(0.5 * (a + b) - phase, 0.5 * (a - b));
}

fn mist_condensed(at: vec3<f32>, surface: f32, depth: f32, row: GroundRow, coarse: bool) -> f32 {
    let amount = row.optics.y;
    let v = (at.y - surface) / depth;
    let live = row.rolling.y == 2.0;
    let share = row.optics.z;
    if coarse || share == 0.0 {
        if live { return 1.0 - pow(v, 1.0 / 3.0); }
        return mix(1.0, ground_cubic(0.5 + 0.55 * amount - v), share);
    }
    var shift = vec4(0.0);
    if row.rolling.z > 0.0 { shift = mist_shift(at, surface); }
    // A roll repeats every two cells. Keep the integer offset for
    // noise addressing and do all the warping near the local origin.
    let turns = row.rolling.x;
    let scale = row.scale.xy;
    let pair = 2.0 * round(at.xz*scale*0.5);
    let dx = row.cells.xy + vec2(0,i32(pair.x));
    let dz = row.cells.zw + vec2(0,i32(pair.y));
    let dt = row.cycles;
    let zero = vec2<i32>(0);
    let y = max(0.0,v - shift.y / depth);
    let thermal = row.mixing.z;
    let local = fma(at.xz,scale,-pair) + at.xz*row.scale.zw + row.offset;
    let uv = local - (shift.xz+row.mixing.xy*(y-0.25))*scale;
    var s: f32;
    var t: f32;
    var level = y;
    if live {
        let strength = (sqrt(thermal) + row.mixing.xy / row.shape.x) * 0.31830989;
        let phase_x = 2.0 * mist_noise(65*dz,19*dt,zero,
            vec3(0.65*uv.y, 0.19*turns, 3.8)) - 1.0;
        let xh = mist_roll(uv.x,y,phase_x,strength.x);
        s = xh.x;
        let phase_z = 2.0 * mist_noise(zero,-23*dt,70*dx,
            vec3(3.1, -0.23*turns, 0.7*s)) - 1.0;
        let zh = mist_roll(uv.y,xh.y,phase_z,strength.y);
        t = zh.x;
        level = zh.y;
    } else {
        s = uv.x + 0.91 * (mist_noise(zero,-100*dt,18*dt+100*dz,
            vec3(1.7*y-turns, 0.18*turns, uv.y)) - 0.5);
        t = uv.y + 0.84 * (mist_noise(100*dx,-100*dt,-21*dt,
            vec3(s, 1.72*y-turns, -0.21*turns+5.0)) - 0.5);
    }
    let h = level - select(0.92,0.62,live) * (mist_noise(141*dx,46*dt,141*dz,
        vec3(s*1.41, 0.46*turns-19.0, t*1.41)) - 0.5);
    let lift = h*(1.0-0.7*thermal);
    let u = s + 0.39 * (mist_noise(270*dz,-100*dt,58*dt,
        vec3(t*2.7, lift*3.4-turns, 0.58*turns)) - 0.5);
    let a = mist_noise(260*dx,-100*dt,260*dz,
        vec3(u*2.6, lift*3.1-turns, t*2.6)) - 0.5;
    let b = mist_noise(670*dx,-240*dt,670*dz,
        vec3((u+0.12*a)*6.7, lift*7.1 - 2.4*turns, (t-0.18*a)*6.7)) - 0.5;
    if !live {
        let supply = mist_noise(51*dx,11*dt,51*dz,
        vec3(0.51*uv.x, 0.11*turns+12.0, 0.51*uv.y)) - 0.5;
        let excess = 0.55 * amount - h + 1.52 * supply + 0.84*a + 0.34*b;
        return mix(1.0,ground_cubic(0.5 + excess/0.55),share);
    }
    let broad = mist_noise(60*dx-45*dz,18*dt,45*dx+60*dz,
        vec3(0.6*u-0.45*t, 0.18*turns+12.0, 0.45*u+0.6*t)) - 0.5;
    let rank = ground_cubic(0.5 + broad + 0.70710678*a + 0.5*b);
    var wet = ground_cubic(0.5 + 4.0*(rank*rank*rank-level));
    if shift.w > 0.0 {
        let source = min(1.0,0.5*(v+y));
        let outside = (1.0-exp(-shift.w))*pow(source,1.0/3.0);
        let q = min(1.0,outside/row.rolling.z);
        let retained = (1.0-q)*(1.0+q*(row.rolling.w+q*row.mixing.w));
        wet *= clamp(retained,0.0,1.0);
    }
    if share == 1.0 { return wet; }
    return mix(1.0-pow(v,1.0/3.0), wet, share);
}
