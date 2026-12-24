// What stands round the lamps, drawn on to the six faces of a cube round each. A caster is drawn
// once for each face it may reach, whichever lamp the face belongs to.
@group(0) @binding(0) var<uniform> face: ShadowView;
@group(1) @binding(0) var<storage, read> instances: array<InstanceRecord>;
@group(1) @binding(2) var<uniform> serials: Serials;
@group(1) @binding(3) var<storage, read> mesh_vertices: array<MeshVertex>;
// Each entry is a caster's row, with the lamp's own row in the top bits.
@group(2) @binding(0) var<storage, read> casters: array<u32>;
@group(2) @binding(1) var<uniform> refresh: LampMapRefresh;

struct Drawn {
    @builtin(position) position: vec4<f32>,
    @location(0) offset: vec3<f32>,
    @location(1) @interpolate(flat) lamp: u32,
}

@vertex fn caster(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Drawn {
    let slot = casters[index] & LAMP_CASTER_SLOT;
    let lamp = casters[index] >> LAMP_CASTER_BITS;
    let world = presented_model(slot)*vec4(mesh_vertices[vertex].a.xyz,1.0);
    var drawn: Drawn;
    drawn.position = face.light_view_proj*world;
    drawn.offset = world.xyz-refresh.maps[lamp][0].xyz;
    drawn.lamp = lamp;
    return drawn;
}

// A lamp is not shaded by its own body, and what stands close beside a long body still shades it.
@fragment fn clear_of_the_lamp(drawn: Drawn) {
    let row = refresh.maps[drawn.lamp];
    let depth = lamp_body_depth(mat3x3<f32>(row[1].xyz,row[2].xyz,row[3].xyz),drawn.offset);
    if depth > 0.0 && depth <= 1.003 { discard; }
}
