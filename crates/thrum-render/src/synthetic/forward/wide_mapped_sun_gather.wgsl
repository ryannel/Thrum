// Depth gather reads the four original texels of an interior filter cell.
// Use explicit clamping on the fringe so material sampler addressing never
// changes the shadow footprint. The mapped Sun uses only mip zero.
fn caster_cell_gaps(layer: u32, receiver: CascadeReceiver, first: vec2<f32>, size: f32,
    phase: vec2<f32>) -> vec4<f32> {
    let extent = vec2(size - 1.0);
    var top_left = first;
    var top_right = first + vec2(1.0, 0.0);
    var bottom_left = first + vec2(0.0, 1.0);
    var bottom_right = first + vec2(1.0);
    var depths: vec4<f32>;
    if all(first >= vec2(0.0)) && all(bottom_right <= extent) {
        // WGSL gather order is bottom-left, bottom-right, top-right, top-left.
        depths = textureGather(shadow_maps, shadow_filter_sampler, (first + 1.0) / size, i32(layer)).wzxy;
    } else {
        top_left = clamp(top_left, vec2(0.0), extent);
        top_right = clamp(top_right, vec2(0.0), extent);
        bottom_left = clamp(bottom_left, vec2(0.0), extent);
        bottom_right = clamp(bottom_right, vec2(0.0), extent);
        depths = vec4(
            textureLoad(shadow_maps, vec2<i32>(top_left), i32(layer), 0),
            textureLoad(shadow_maps, vec2<i32>(top_right), i32(layer), 0),
            textureLoad(shadow_maps, vec2<i32>(bottom_left), i32(layer), 0),
            textureLoad(shadow_maps, vec2<i32>(bottom_right), i32(layer), 0));
    }
    if all(depths <= vec4(max(0.0, receiver.depth + receiver.epsilon))) { return vec4(0.0); }
    return vec4(
        receiver_gap(receiver, top_left, size, phase, depths.x),
        receiver_gap(receiver, top_right, size, phase, depths.y),
        receiver_gap(receiver, bottom_left, size, phase, depths.z),
        receiver_gap(receiver, bottom_right, size, phase, depths.w));
}

fn filter_cell(layer: u32, receiver: CascadeReceiver, first: vec2<f32>, size: f32,
    lower: f32, upper: f32, phase: vec2<f32>) -> vec4<f32> {
    let gaps = caster_cell_gaps(layer, receiver, first, size, phase);
    let lit = select(gaps > vec4(upper), vec4(true), gaps <= vec4(lower));
    return select(vec4(0.0), vec4(1.0), lit);
}
