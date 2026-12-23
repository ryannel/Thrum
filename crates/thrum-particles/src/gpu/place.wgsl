struct Clock {
    tick: vec2u,
    dt: f32,
    phase: f32,
}
struct Batch {
    origin: vec3f,
    level: f32,
    spread: vec3f,
    key: u32,
    velocity: vec3f,
    count: u32,
    variation: vec3f,
    slot: u32,
    wind: vec2f,
    tick: vec2u,
}
struct Kind {
    records: vec4u,
    output: vec4u,
    forces: vec4f,
    rates: vec4f,
    curve: vec4f,
    shape: vec4f,
}
@group(3) @binding(0) var<uniform> clock: Clock;
@group(3) @binding(1) var<storage, read> batches: array<Batch>;
@group(3) @binding(2) var<storage, read> kinds: array<Kind>;
@group(3) @binding(3) var<storage, read_write> placed: array<Lit>;

fn permute(word: u32) -> u32 {
    let a = (word ^ (word >> 16u)) * 0x7feb352du;
    let b = (a ^ (a >> 15u)) * 0x846ca68bu;
    return b ^ (b >> 16u);
}

fn signed_draw(seed: u32, n: u32) -> f32 {
    return f32(permute(seed + n * 0x9e3779b9u) >> 8u) * (1.0 / 8388608.0) - 1.0;
}

// A detached capture can be far from the live window. Subtract the
// integer pair first so even wrap at 2^32 keeps a fractional phase.
fn age_at(born: vec2u) -> f32 {
    let lo = clock.tick.x - born.x;
    let hi = clock.tick.y - born.y - select(0u, 1u, clock.tick.x < born.x);
    var ticks = f32(lo);
    if hi == 0xffffffffu && lo != 0u {
        ticks = -f32(0u - lo);
    } else if hi != 0u {
        return -1.0;
    }
    return (ticks - 1.0 + clock.phase) * clock.dt;
}

// Time integrals of the initial velocity and the constant forcing.
// The series also gives the zero-drag parabola without a division.
fn integrals(age: f32, drag: f32) -> vec2f {
    let z = age * drag;
    if z < 0.1 {
        let b = 0.5 - z * (1.0/6.0 - z * (1.0/24.0 - z * (1.0/120.0 - z/720.0)));
        return vec2f(age * (1.0 - z * b), age * age * b);
    }
    let a = (1.0 - exp(-z)) / drag;
    return vec2f(a, (age - a) / drag);
}

fn scatter(point: vec3f, uv: vec2f, forward_share: f32) -> vec3f {
    let direct = sun_irradiance(point) * point_sun_visibility(point) * cloud_factor(point);
    let diffuse = environment_diffuse(vec3f(0.0, 1.0, 0.0));
    // A normalized Henyey-Greenstein lobe plus isotropic scattering.
    let g = 0.73;
    let cosine = clamp(dot(normalize(point - view.camera_xyz_time.xyz),
        environment_sun_direction()), -1.0, 1.0);
    let d = 1.0 + g*g - 2.0*g*cosine;
    let phase = mix(1.0, (1.0 - g*g)/(d*sqrt(d)), forward_share);
    let radiance = (direct * phase + 2.0 * diffuse) * 0.07957747;
    let path = environment_aerial(point, uv);
    return (path.transmission * radiance + path.scatter) * environment_storage_scale();
}

fn flight(kind: Kind, b: Batch, seed: u32, age: f32) -> Lit {
    let lifetime = kind.rates.z + kind.rates.w * signed_draw(seed, 10u);
    if age < 0.0 || age >= lifetime { return Lit(); }
    let origin = b.origin + b.spread * vec3f(signed_draw(seed,1u), signed_draw(seed,2u), signed_draw(seed,3u));
    if origin.y < b.level { return Lit(); }
    let v0 = b.velocity + b.variation * vec3f(signed_draw(seed,4u), signed_draw(seed,5u), signed_draw(seed,6u));
    let drag = kind.forces.x + kind.forces.y * signed_draw(seed,7u);
    let gravity = kind.forces.z + kind.forces.w * signed_draw(seed,8u);
    let wind = vec3f(b.wind.x, 0.0, b.wind.y) * (kind.rates.x + kind.rates.y * signed_draw(seed,9u));
    let ab = integrals(age,drag);
    let force = wind * drag - vec3f(0.0,gravity,0.0);
    let point = origin + v0 * ab.x + force * ab.y;
    if point.y < b.level { return Lit(); }
    let clip = view.view_proj * vec4f(point,1.0);
    if clip.w <= 0.0 || clip.z < 0.0 || clip.z > clip.w { return Lit(); }

    let life = age / lifetime;
    // The eleventh draw belongs to the birth, so neither the display
    // phase nor a budget change can reroll a particle's size.
    let scale = 1.0 + kind.shape.w * signed_draw(seed,11u);
    let curve_radius = mix(kind.curve.x,kind.curve.y,life);
    let radius = scale * curve_radius;
    if radius <= 0.0 { return Lit(); }
    // The part that dissipates spreads over the growing cross-section.
    // Fading only at the centre would add spray as a puff expands. Keep
    // the authored residual, and never concentrate shrinking drops.
    let ratio = min(1.0, kind.curve.x / curve_radius);
    let residual = min(kind.curve.z,kind.curve.w);
    let start = residual + (kind.curve.z - residual) * ratio * ratio;
    let opacity = mix(start,kind.curve.w,life);
    if opacity <= 0.0 { return Lit(); }
    let v = v0 + (force - v0 * drag) * ab.x;
    let delta = view.view_proj * vec4f(v,0.0);
    let screen = view_aux.viewport_inv_viewport.xy * 0.5;
    let xy = clip.xy / clip.w;
    let trail = (delta.xy - xy * delta.w) * (0.5 * kind.shape.y / clip.w) * screen;
    let m = view.view_proj;
    let projected = radius * length(vec3f(m[0].y,m[1].y,m[2].y)) * screen.y / clip.w;
    // Keep the integrated coverage of subpixel spray as the camera recedes.
    let width = max(projected, 0.8);
    let length_px = length(trail);
    // Average the same drop over the shutter. Both stretching along
    // the trail and widening a subpixel disc redistribute its original
    // projected area. Speed alone must not brighten the spray.
    let energy = projected * projected / (width * (width + length_px));
    let direction = select(vec2f(0.0,1.0), trail / max(length_px,1e-5), length_px > 1e-5);
    let axis = direction * (width + length_px);
    if any((abs(xy)-1.0) * screen > abs(axis) + width) { return Lit(); }

    let rgb = scatter(point,clamp(xy * vec2f(0.5,-0.5)+0.5,vec2f(0.0),vec2f(1.0)),kind.shape.z);
    // Keep fine contact distances near zero without a float16 requirement.
    let edge = pack2x16unorm(vec2f(radius / (1.0 + radius),kind.shape.x));
    let across = vec2f(-direction.y,direction.x) * width;
    return Lit(vec3f(xy,clip.z/clip.w),edge,vec4f(across/screen,axis/screen),
               vec4f(rgb,opacity * energy));
}

@compute @workgroup_size(32)
fn place(@builtin(workgroup_id) id: vec3u, @builtin(num_workgroups) dims: vec3u,
         @builtin(local_invocation_index) lane: u32) {
    var record = id.y * dims.x + id.x;
    for (var k = 0u; k < arrayLength(&kinds); k++) {
        let kind = kinds[k];
        let r = kind.records;
        if record >= r.z { record -= r.z; continue; }
        let b = batches[r.x + (r.y + record) % r.w];
        let start = kind.output.y + ((b.slot + r.w - kind.output.x) % r.w);
        let pct = kind.output.z;
        let keep = b.count / 100u * pct + ((b.count % 100u)*pct + 99u)/100u;
        let age = age_at(b.tick);
        for (var i = lane; i < b.count; i += 32u) {
            var particle = Lit();
            if i < keep { particle = flight(kind,b,permute(b.key ^ i),age); }
            placed[start+i] = particle;
        }
        return;
    }
}
