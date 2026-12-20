@vertex fn caustic_columns_vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let point = vec2<f32>(vec2(index & 1u, index >> 1u)) * 4.0 - 1.0;
    return vec4(point, 0.0, 1.0);
}

// A caustic ray starts at a rest coordinate. The hull, unlike that ray,
// gives us a world column. Undo its horizontal drift with one Newton step.
// Fall back to the fixed-point step where the local map starts to fold.
fn caustic_rest_offset(wave: Field, drift: vec2<f32>) -> vec2<f32> {
    let a = 1.0 + wave.slope.z;
    let b = wave.slope.w;
    let c = 1.0 + wave.velocity.w;
    let det = a * c - b * b;
    if det < 0.25 { return -drift; }
    return (b * drift.yx - vec2(c, a) * drift) / det;
}

fn caustic_rise(clip: vec2<f32>) -> f32 {
    let window = caustic_draw.window;
    let side = f32(512u >> caustic_draw.quality.x);
    if window.w == 0.0 || any(clip >= vec2(side)) { return 0.0; }
    let spacing = window.z / side;
    let world = window.xy + clip * spacing;
    let row = surface_at(world);
    if !row.owned { return 0.0; }
    var wave = field_at(world, spacing, row);
    var shift = vec2(0.0);
    // A long swell can move short ripples across several cells. Evaluate
    // them at the new location before applying the tangent correction.
    if length(wave.displacement.xz) > spacing {
        shift = -wave.displacement.xz;
        wave = field_at(world + shift, spacing, row);
    }
    let offset = caustic_rest_offset(wave, shift + wave.displacement.xz);
    let rest = world + shift + offset;
    let height = wave.displacement.y + dot(wave.slope.xy, offset);
    return height + wake_at(rest, 0.0).x;
}

// Red and alpha address the entire map. Green addresses just the moving
// window, including on an unbounded sea with no map texture to look up.
@fragment fn caustic_columns_fragment(@builtin(position) clip: vec4<f32>) -> @location(0) vec4<f32> {
    let rise = caustic_rise(clip.xy);
    let bounds = caustic_draw.column_bounds;
    var column = caustic_draw.outside_column;
    if bounds.z > 0.0 {
        let point = bounds.xy + clip.xy * (bounds.zw / 512.0);
        let row = surface_at(point);
        column = vec4(row.level, 0.0, 0.0, select(0.0, 1.0, row.owned));
    }
    return vec4(column.x, rise, 0.0, column.w);
}
