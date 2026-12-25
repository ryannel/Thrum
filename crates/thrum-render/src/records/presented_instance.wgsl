// Where `instances[slot]` stands at the presentation alpha. Raster, culling,
// shadows and motion history all read it here, and `InstanceRecord::presented`
// is the same sum on the CPU, so they agree. The including shader declares
// `instances` and `serials`.
//
// A row whose basis does not blend (`normal[2].w` is zero) returns the stored
// columns untouched. One that blends keeps, in `previous`, its earlier shape in
// the current orientation and half the turn back to the earlier orientation, as
// axis times angle, in the three spare lanes.
fn presented_translation(slot: u32) -> vec3<f32> {
    return mix(instances[slot].previous[3].xyz, instances[slot].current[3].xyz, serials.presentation_alpha);
}

fn presented_basis(slot: u32) -> mat3x3<f32> {
    let current = mat3x3<f32>(instances[slot].current[0].xyz, instances[slot].current[1].xyz,
        instances[slot].current[2].xyz);
    if instances[slot].normal[2].w == 0.0 { return current; }
    let previous = instances[slot].previous;
    let back = 1.0 - serials.presentation_alpha;
    let half_turn = vec3(previous[0].w, previous[1].w, previous[2].w) * back;
    let angle = length(half_turn);
    let axis = half_turn * (sin(angle) / max(angle, 1.0e-6));
    let real = cos(angle);
    var presented: mat3x3<f32>;
    for (var column = 0; column < 3; column++) {
        let shape = current[column] + (previous[column].xyz - current[column]) * back;
        presented[column] = shape + 2.0 * cross(axis, cross(axis, shape) + real * shape);
    }
    return presented;
}

fn presented_model(slot: u32) -> mat4x4<f32> {
    let basis = presented_basis(slot);
    return mat4x4<f32>(vec4(basis[0], instances[slot].current[0].w), vec4(basis[1], instances[slot].current[1].w),
        vec4(basis[2], instances[slot].current[2].w), vec4(presented_translation(slot), instances[slot].current[3].w));
}

// The inverse transpose of the presented basis: right for uneven scale.
fn presented_normal(slot: u32, model: mat4x4<f32>) -> mat3x3<f32> {
    if instances[slot].normal[2].w == 0.0 {
        return mat3x3<f32>(instances[slot].normal[0].xyz, instances[slot].normal[1].xyz, instances[slot].normal[2].xyz);
    }
    let across = cross(model[1].xyz, model[2].xyz);
    let volume = dot(model[0].xyz, across);
    return mat3x3<f32>(across / volume, cross(model[2].xyz, model[0].xyz) / volume,
        cross(model[0].xyz, model[1].xyz) / volume);
}

// What a slot's depth is multiplied by. A post and the end of its wall often lie in one plane. Were they
// equally near, each would show in shreds that change with every picture. So an instance is a little further off
// than the one before it, by its own number and not by its row, which moves when others come and go: by a
// two-millionth part, and by a third of a millimetre at most from twenty metres off.
fn presented_nearer(slot: u32) -> f32 {
    return 1.0 - 5e-7*f32(instances[slot].ids.x & 31u);
}
