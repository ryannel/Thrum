@group(0) @binding(0) var<uniform> record: SecondaryViewRecord;
@group(0) @binding(1) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> texels: array<vec2<i32>>;

@compute @workgroup_size(32)
fn project(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&points) { return; }
    texels[id.x] = mirror_texel(mirror_uv(record, points[id.x].xyz), record.extent.xy);
}
