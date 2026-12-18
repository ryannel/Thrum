// Ground geometry is in world coordinates. Only extent and noise use air coordinates.
struct GroundFrame {
    origin: vec2<f32>,
    spacing: f32,
    shore_margin: f32,
    travel: vec2<f32>,
    time: f32,
    seed: u32,
    upper_heights: vec2<f32>,
    has_active_rows: u32,
    top_variation: f32,
    ground_heights: vec3<f32>,
    sun_angular_radius: f32,
    air: MistGrid,
}
struct GroundRow {
    shape: vec4<f32>,  // depth, depression, softness, pooling
    bank: vec4<f32>,   // air centre and radii
    optics: vec4<f32>, // peak extinction, depth fraction, noise share, inverse scale
    affinity: vec2<u32>,
    noise_stretch: vec2<f32>,
    rolling: vec4<f32>,  // turns, mode (0 still, 1 prescribed, 2 live), active clearing fraction, linear term
    mixing: vec4<f32>,   // shear XZ, convective share, quadratic term
    cells: vec4<i32>,    // hundreds and units in X then Z
    cycles: vec2<i32>,   // hundreds and units of turnover
    offset: vec2<f32>,   // fractional cells in XZ
    scale: vec4<f32>,    // inverse spatial scales, leading and trailing parts
}

struct GroundRecord {
    row: GroundRow,
    region: vec4<f32>,   // first cell centre, inverse spacing
    strength: vec4<f32>, // unscaled extinction in x
    samples: array<vec4<f32>, MIST_PATCH_SIDE*MIST_PATCH_SIDE>,
}

// Bilinear interpolation of supply and its premultiplied response.
// Continue to clear air one cell beyond the last centre.
fn ground_local(index: u32, point: vec2<f32>, region: vec4<f32>) -> vec4<f32> {
    let uv = (point-region.xy)*region.zw;
    let at = clamp(uv,vec2(0.0),vec2(f32(MIST_PATCH_SIDE-1u)));
    let inside = max(vec2(0.0), vec2(1.0)-abs(uv-at));
    let lo = vec2<u32>(at);
    let hi = min(lo+vec2(1u),vec2(MIST_PATCH_SIDE-1u));
    let a = ground_rows[index].samples[lo.x+lo.y*MIST_PATCH_SIDE];
    let b = ground_rows[index].samples[hi.x+lo.y*MIST_PATCH_SIDE];
    let c = ground_rows[index].samples[lo.x+hi.y*MIST_PATCH_SIDE];
    let d = ground_rows[index].samples[hi.x+hi.y*MIST_PATCH_SIDE];
    let f = fract(at);
    return inside.x * inside.y * mix(mix(a,b,f.x), mix(c,d,f.x), f.y);
}

fn ground_cubic(t: f32) -> f32 {
    let x = clamp(t, 0.0, 1.0);
    return x * x * (3.0 - 2.0 * x);
}

fn ground_surface(world: vec2<f32>) -> vec3<f32> {
    let last = vec2<i32>(textureDimensions(ground_surface_texture)) - 1;
    let at = clamp((world - ground_frame.origin) / ground_frame.spacing, vec2(0.0), vec2<f32>(last));
    let lo = vec2<i32>(floor(at));
    let hi = min(lo + 1, last);
    let f = fract(at);
    let a = textureLoad(ground_surface_texture, lo, 0).xyz;
    let b = textureLoad(ground_surface_texture, vec2(hi.x, lo.y), 0).xyz;
    let c = textureLoad(ground_surface_texture, vec2(lo.x, hi.y), 0).xyz;
    let d = textureLoad(ground_surface_texture, hi, 0).xyz;
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

fn ground_random(cell: vec3<i32>) -> f32 {
    let i = bitcast<vec3<u32>>(cell);
    var x = i.x * 0x9e3779b1u + i.y * 0x85ebca77u + i.z * 0xc2b2ae3du
        + (70u + 131u * ground_frame.seed) * 0x27d4eb2fu;
    x = (x ^ (x >> 15u)) * 0x2c1b3c6du;
    x = (x ^ (x >> 12u)) * 0x297a2d39u;
    return f32(x ^ (x >> 15u)) / 4294967296.0;
}

fn ground_noise(at:vec3<f32>) -> f32 {
    return ground_sample(at,vec3<i32>(0));
}

// Advected coordinates are (hundreds, units) of whole cells. Each
// frequency is a multiple of 1/100. Multiply the two parts by the
// integer numerator in the caller, carrying only the units into
// the local signal. The large part wraps like the CPU lattice hash.
fn mist_noise(x:vec2<i32>, y:vec2<i32>, z:vec2<i32>, offset:vec3<f32>)->f32 {
    let small = vec3(x.y,y.y,z.y);
    let carry = small / vec3<i32>(100);
    let frac = vec3<f32>(small - carry*100)*0.01;
    return ground_sample(frac + offset,vec3(x.x,y.x,z.x) + carry);
}

fn ground_sample(at: vec3<f32>, origin:vec3<i32>) -> f32 {
    let cell = vec3<i32>(floor(at))+origin;
    let f = smoothstep(vec3(0.0), vec3(1.0), fract(at));
    var value = 0.0;
    for (var x = 0; x <= 1; x++) {
        for (var y = 0; y <= 1; y++) {
            for (var z = 0; z <= 1; z++) {
                let offset = vec3(x, y, z);
                let w = select(1.0 - f, f, offset != vec3(0));
                value += w.x * w.y * w.z * ground_random(cell + offset);
            }
        }
    }
    return value;
}

// A broad horizontal slice leaves the column top coherent through depth.
fn ground_top_noise(at: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(at));
    let f = smoothstep(vec2(0.0), vec2(1.0), fract(at));
    let a = ground_random(vec3(cell.x, 0, cell.y));
    let b = ground_random(vec3(cell.x + 1, 0, cell.y));
    let c = ground_random(vec3(cell.x, 0, cell.y + 1));
    let d = ground_random(vec3(cell.x + 1, 0, cell.y + 1));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

// Coefficient and vertical optical depths of a row at the point.
fn ground_row(point: vec3<f32>, surface: vec3<f32>, index: u32, coarse: bool) -> vec3<f32> {
    var row = ground_rows[index].row;
    if row.optics.y == 0.0 || point.y < surface.x { return vec3(0.0); }
    let region = ground_rows[index].region;
    if region.z > 0.0 {
        let local = ground_local(index, point.xz, region);
        let r = local.x;
        if r <= 0.0 { return vec3(0.0); }
        let stable = sqrt(r);
        row.optics.y = stable + (1.0-stable)*row.mixing.z;
        row.optics.x = ground_rows[index].strength.x * r / row.optics.y;
        if row.rolling.z > 0.0 {
            row.rolling.z = local.y / r;
            row.rolling.w = local.z / r;
            row.mixing.w = local.w / r;
        }
    }
    let amount = row.optics.y;
    var top = surface.x + amount * row.shape.x
        + row.shape.w * (surface.y - surface.x - row.shape.y);
    if point.y >= top { return vec3(0.0); }
    let affinity = row.affinity.x;
    let shore = surface.z / ground_frame.shore_margin;
    let mask = select(select(1.0, ground_cubic(1.0 + shore), affinity == 1u),
                      ground_cubic(-shore), affinity == 2u);
    let air = point.xz - ground_frame.travel;
    let uv = 2.0 * abs(air - row.bank.xy) / row.bank.zw - 1.0;
    let extent = select(1.0, (1.0 - ground_cubic(uv.x)) * (1.0 - ground_cubic(uv.y)),
                        row.affinity.y != 0u);
    let peak = row.optics.x * mask * extent;
    if peak == 0.0 { return vec3(0.0); }
    if ground_frame.top_variation > 0.0 {
        var crest = 0.5;
        if !coarse {
            let at = (air / row.noise_stretch) * (0.625 * row.optics.w);
            crest = ground_top_noise(at + vec2(0.0, ground_frame.time / 1000.0));
        }
        top -= ground_frame.top_variation * (1.0 - crest);
        if point.y >= top { return vec3(0.0); }
    }
    var condensed = 1.0;
    if row.rolling.y > 0.0 && (row.optics.z > 0.0 || row.rolling.y == 2.0) {
        condensed = mist_condensed(point,surface.x,top-surface.x,row,coarse);
    } else {
        var noise = 0.5;
        if !coarse && row.optics.z > 0.0 {
            noise = ground_noise(vec3(air.x / row.noise_stretch.x, point.y, air.y / row.noise_stretch.y) * row.optics.w
                                 + vec3(0.0, 0.0, ground_frame.time / 1000.0));
        }
        condensed = mix(1.0, ground_cubic((noise - (1.0 - amount)) / 0.2), row.optics.z);
    }
    let eroded = peak * condensed;
    let above = top - point.y;
    let upper = ground_profile_integral(above, row.shape.z);
    let whole = ground_profile_integral(top - surface.x, row.shape.z);
    return eroded * vec3(ground_cubic(above / row.shape.z), upper, whole - upper);
}

fn ground_profile_integral(height: f32, softness: f32) -> f32 {
    let t = min(height / softness, 1.0);
    return softness * (t * t * t) * (1.0 - 0.5 * t) + max(height - softness, 0.0);
}

fn ground_extinction(point: vec3<f32>, surface: vec3<f32>, coarse: bool) -> f32 {
    var extinction = 0.0;
    for (var row = 0u; row < arrayLength(&ground_rows); row++) {
        extinction += ground_row(point, surface, row, coarse).x;
    }
    return extinction;
}
