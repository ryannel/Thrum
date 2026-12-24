// Depth-only synthetic caster. Uses the same instance ABI and arena vertex
// fetch as the forward pass: the draw's index range and base vertex select the
// mesh. Legacy scenes draw the arena cube over physical rows; scenes that
// select meshes fetch each bucket's members from the bucket route's list.
@group(0) @binding(0) var<uniform> shadow_view: ShadowView;
@group(1) @binding(0) var<storage, read> instances: array<InstanceRecord>;
@group(1) @binding(2) var<uniform> serials: Serials;
// `MeshVertex` in `mesh_arena.rs`: position and normal x, normal yz and uv,
// tangent. The caster reads only the position.
@group(1) @binding(3) var<storage, read> mesh_vertices: array<MeshVertex>;
@group(2) @binding(0) var<storage, read> members: array<u32>;

// A row that blends its basis is placed by its own function, chosen here. The
// two are kept apart on purpose: with the blend inside `caster_at`, the shader
// compiler rounds every standing caster's position differently too.
@vertex fn vertex(@builtin(vertex_index) vertex_index: u32,
                  @builtin(instance_index) instance_index: u32) -> @builtin(position) vec4<f32> {
    if instances[instance_index].normal[2].w != 0.0 { return turning_caster_at(vertex_index, instance_index); }
    return caster_at(vertex_index, instance_index);
}
// Bucket-ordered Direct and compacted casters must rasterize the same
// positions across independently prepared mesh pipelines.
@vertex fn member_vertex(@builtin(vertex_index) vertex_index: u32,
                         @builtin(instance_index) instance_index: u32) -> @builtin(position) @invariant vec4<f32> {
    let slot = members[instance_index];
    if instances[slot].normal[2].w != 0.0 { return turning_caster_at(vertex_index, slot); }
    return caster_at(vertex_index, slot);
}
fn caster_at(vertex_index: u32, slot: u32) -> vec4<f32> {
    let local = mesh_vertices[vertex_index].a.xyz;
    let instance = instances[slot];
    if instance.ids.w == 0u || shadow_rejects_width(shadow_cast_width(instance), shadow_view.minimum_cast_width.x) { return vec4(2.0, 2.0, 2.0, 1.0); }
    var model = instance.current;
    model[3] = vec4(presented_translation(slot), instance.current[3].w);
    var clip = shadow_view.light_view_proj * model * vec4(local, 1.0);
    // Where the pipeline cannot hold a fragment at the end of the range, hold
    // the vertices of upstream blockers there. That bends a triangle across the
    // end, so such a map spans every caster and only a rounding step is held.
    if shadow_view.minimum_cast_width.z == 0.0 {
        clip.z = clamp(clip.z, 0.0, clip.w);
    }
    return clip;
}
// `caster_at` for a row that turns or scales between ticks.
fn turning_caster_at(vertex_index: u32, slot: u32) -> vec4<f32> {
    let local = mesh_vertices[vertex_index].a.xyz;
    let instance = instances[slot];
    if instance.ids.w == 0u || shadow_rejects_width(shadow_cast_width(instance), shadow_view.minimum_cast_width.x) { return vec4(2.0, 2.0, 2.0, 1.0); }
    var clip = shadow_view.light_view_proj * presented_model(slot) * vec4(local, 1.0);
    if shadow_view.minimum_cast_width.z == 0.0 {
        clip.z = clamp(clip.z, 0.0, clip.w);
    }
    return clip;
}
// The far end of the range over the whole viewport. The scissor keeps the rest of the map.
@vertex fn blank(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
