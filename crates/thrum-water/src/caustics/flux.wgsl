// A regular quadrature of the incident sheet. Walk *incident* samples,
// so rays still add where the map folds. Split the same integer unit of
// energy between four neighbours for every sample. The entire largest
// rung, including its 16 coarse cells of border, fits in a u32 even if
// all 640 x 640 contributions land on just one pixel.
@group(0) @binding(0) var<storage, read> rays: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> energy: array<atomic<u32>>;

@compute @workgroup_size(8, 8)
fn clear(@builtin(global_invocation_id) id: vec3<u32>) {
    atomicStore(&energy[(id.z * 512u + id.y) * 512u + id.x], 0u);
}

fn deposit(p: vec2<i32>, rung: u32, amount: u32) {
    let u = vec2<u32>(p);
    if all(u < vec2(512u)) && amount != 0u {
        atomicAdd(&energy[(rung * 512u + u.y) * 512u + u.x], amount);
    }
}

@compute @workgroup_size(8, 8)
fn accumulate(@builtin(global_invocation_id) id: vec3<u32>) {
    let scale = caustic_grid_scale(id.z);
    let stride = 1u << scale;
    let width = caustic_width(scale);
    let margin = 16u * stride;
    if any(id.xy >= vec2(512u + 2u * margin)) { return; }
    let cell = id.xy / stride;
    let f = (vec2<f32>(id.xy % stride) + 0.5) / f32(stride);
    let i = CAUSTIC_RAY_OFFSETS[scale] + cell.x + cell.y * width;
    // Sample the projected bilinear patch within the source cell. One
    // quadrature point suffices once the physical blur spans many cells.
    let origin = vec2<f32>(id.xy) - f32(margin);
    let extent = 512.0 / caustic_draw.window.z;
    let depth = caustic_rung_depth(id.z);
    let a = rays[i];
    let b = rays[i + 1u];
    let c = rays[i + width];
    let d = rays[i + width + 1u];
    let q0 = (a.xy + a.zw * depth) * extent;
    let q1 = (b.xy + b.zw * depth) * extent;
    let q2 = (c.xy + c.zw * depth) * extent;
    let q3 = (d.xy + d.zw * depth) * extent;
    let count = select(1u, 2u, scale == 0u);
    let weight = 4096u / (count * count);
    for (var y = 0u; y < count; y++) {
        let v = (f32(y) + 0.5) / f32(count) - 0.5;
        let y0 = mix(q0, q2, f.y + v);
        let y1 = mix(q1, q3, f.y + v);
        for (var x = 0u; x < count; x++) {
            let u = (f32(x) + 0.5) / f32(count) - 0.5;
            let displaced = origin + vec2(u, v) + mix(y0, y1, f.x + u);
            let p = vec2<i32>(floor(displaced));
            let g = fract(displaced);
            let row = u32(round(f32(weight) * g.y));
            let bottom = u32(round(f32(row) * g.x));
            let top_right = u32(round(f32(weight - row) * g.x));
            deposit(p, id.z, weight - row - top_right);
            deposit(p + vec2(1, 0), id.z, top_right);
            deposit(p + vec2(0, 1), id.z, row - bottom);
            deposit(p + vec2(1, 1), id.z, bottom);
        }
    }
}
