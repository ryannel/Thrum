@group(2) @binding(0) var source_colour: texture_2d<f32>;
@group(2) @binding(1) var source_depth: texture_depth_2d;
@group(2) @binding(2) var<uniform> source_view: SecondaryViewRecord;
@group(2) @binding(3) var base_colour: texture_storage_2d<rgba16float, write>;
@group(2) @binding(4) var base_depth: texture_storage_2d<r32float, write>;
@group(2) @binding(7) var<storage, read_write> mirror_output: WaterMirrors;
@group(2) @binding(8) var<uniform> output_layer: vec4<u32>;
@group(2) @binding(5) var mip_source: texture_2d<f32>;
@group(2) @binding(6) var mip_output: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn copy_mirror(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(base_colour)) { return; }
    if all(id.xy == vec2(0u)) { mirror_output.records[output_layer.x] = source_view; }
    var colour = vec4(0.0);
    var depth = 0.0;
    if all(id.xy < vec2<u32>(source_view.extent.xy)) {
        let source = textureLoad(source_colour, id.xy, 0);
        colour = vec4(source.rgb * source.a, source.a);
        depth = textureLoad(source_depth, id.xy, 0);
    }
    textureStore(base_colour, id.xy, colour);
    textureStore(base_depth, id.xy, vec4(depth));
}

@compute @workgroup_size(8, 8)
fn filter_mirror(@builtin(global_invocation_id) id: vec3<u32>) {
    let output_size = textureDimensions(mip_output);
    if any(id.xy >= output_size) { return; }
    let source_size = textureDimensions(mip_source);
    let start = id.xy * source_size / output_size;
    let end = (id.xy + 1u) * source_size / output_size;
    var sum = vec4(0.0);
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            sum += textureLoad(mip_source, vec2(x, y), 0);
        }
    }
    textureStore(mip_output, id.xy, sum / f32((end.x - start.x) * (end.y - start.y)));
}
