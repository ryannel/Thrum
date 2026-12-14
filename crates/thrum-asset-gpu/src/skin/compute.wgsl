// Compute-once skinning: deform each source vertex once per frame into a per-instance
// vertex buffer that every view and shadow pass draws without re-reading the palette.
struct SourceSkinVertex {
    px: f32,
    py: f32,
    pz: f32,
    nx: f32,
    ny: f32,
    nz: f32,
    uv: vec2<f32>,
    joints: vec4<u32>,
    weights: vec4<f32>,
}

struct DeformedVertex {
    px: f32,
    py: f32,
    pz: f32,
    old_x: f32,
    old_y: f32,
    old_z: f32,
    oct_normal: vec2<f32>,
    uv: vec2<f32>,
}

@group(0) @binding(0) var<storage, read> source_vertices: array<SourceSkinVertex>;
@group(0) @binding(1) var<storage, read> skin_instance: SkinInstance;
@group(0) @binding(2) var<storage, read_write> deformed_vertices: array<DeformedVertex>;

@compute @workgroup_size(64)
fn skin_compute(@builtin(global_invocation_id) id: vec3<u32>) {
    let index = id.x;
    if index >= arrayLength(&source_vertices) {
        return;
    }
    let input = source_vertices[index];
    let a = skin_instance.palette[input.joints.x];
    let b = skin_instance.palette[input.joints.y];
    let c = skin_instance.palette[input.joints.z];
    let d = skin_instance.palette[input.joints.w];
    let w = input.weights;
    let transform = a.current * w.x + b.current * w.y + c.current * w.z + d.current * w.w;
    let position = vec4(input.px, input.py, input.pz, 1.0);
    let deformed = (transform * position).xyz;
    let oct_normal = skin_octahedral(skin_normal(transform, vec3(input.nx, input.ny, input.nz)));
    var old_pos = deformed;
    if skin_instance.flags.x != 0u {
        let previous = a.previous * w.x + b.previous * w.y + c.previous * w.z + d.previous * w.w;
        old_pos = (previous * position).xyz;
    }
    deformed_vertices[index] = DeformedVertex(
        deformed.x,
        deformed.y,
        deformed.z,
        old_pos.x,
        old_pos.y,
        old_pos.z,
        oct_normal,
        input.uv,
    );
}
